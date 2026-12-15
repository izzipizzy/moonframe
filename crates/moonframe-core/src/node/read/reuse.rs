//! A checked row belongs to the last good view of one module. Keep only
//! its Luau identity and coordinates. The actual node lives in that view.
use {
    crate::{
        List, Node,
        module::find_list,
        node::read::{MAX_NODES, immutable},
    },
    mlua::{Table, Value},
    std::collections::{BTreeMap, HashMap},
};

const MAX_ROWS: usize = 128;

struct Stamp {
    // Keeps the pointer unique until the next view finishes comparing it.
    _table: Table,
    index: usize,
    nodes: usize,
}

#[derive(Default)]
struct Window {
    depth: usize,
    rows: HashMap<usize, Stamp>,
}

#[derive(Default)]
pub(crate) struct CheckedRows {
    windows: BTreeMap<String, Window>,
    count: usize,
}

impl CheckedRows {
    /// A later scroll can rebuild the same index with another value. Only
    /// rows continuously present since the full draw retain their proof.
    pub(crate) fn scrolled(&mut self, list: &List) {
        if let Some(window) = self.windows.get_mut(&list.id) {
            let range = list.start..list.start + list.rows.len();
            window.rows.retain(|_, stamp| range.contains(&stamp.index));
        }
    }
}

#[derive(Default)]
pub(super) struct Pass<'a> {
    previous: Option<(&'a Node, CheckedRows)>,
    pub(super) next: CheckedRows,
}

impl<'a> Pass<'a> {
    pub(super) fn new(previous: Option<(&'a Node, CheckedRows)>) -> Self {
        Self {
            previous,
            next: CheckedRows::default(),
        }
    }

    pub(super) fn begin(&mut self, id: &str, depth: usize) -> Batch<'a> {
        let previous = self.previous.as_mut().and_then(|(view, known)| {
            let window = known.windows.remove(id)?;
            if depth != window.depth || window.rows.is_empty() {
                return None;
            }
            Some((find_list(view, id)?, window))
        });
        Batch {
            previous,
            next: Window {
                depth,
                ..Window::default()
            },
            limit: MAX_ROWS.saturating_sub(self.next.count),
        }
    }

    pub(super) fn finish(&mut self, id: &str, batch: Batch<'_>) {
        if !batch.next.rows.is_empty() {
            self.next.count += batch.next.rows.len();
            self.next.windows.insert(id.to_owned(), batch.next);
        }
    }
}

pub(super) struct Batch<'a> {
    previous: Option<(&'a List, Window)>,
    next: Window,
    limit: usize,
}

impl Batch<'_> {
    pub(super) fn hit(&mut self, value: &Value, index: usize, nodes: &mut usize) -> Option<Node> {
        let (list, previous) = self.previous.as_mut()?;
        let key = value.as_table()?.to_pointer() as usize;
        let stamp = previous.rows.get(&key)?;
        // Fall back to the reader to report the precise offending child.
        let after = nodes.checked_add(stamp.nodes)?;
        if after > MAX_NODES || self.next.rows.len() >= self.limit {
            return None;
        }
        let node = list.rows.get(stamp.index.checked_sub(list.start)?)?;
        let mut stamp = previous.rows.remove(&key)?;
        stamp.index = index;
        self.next.rows.insert(key, stamp);
        *nodes = after;
        Some(node.clone())
    }

    pub(super) fn candidate(&self, value: &Value) -> bool {
        self.next.rows.len() < self.limit && immutable::eligible(value)
    }

    pub(super) fn remember(&mut self, value: &Value, index: usize, nodes: usize) {
        if let Value::Table(table) = value {
            self.next.rows.insert(table.to_pointer() as usize, Stamp {
                _table: table.clone(),
                index,
                nodes,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use {
        crate::{
            Node, Stylesheet,
            module::find_list,
            node::read::{
                MAX_NODES, read_view,
                reuse::{MAX_ROWS, Pass},
            },
        },
        mlua::{Lua, Value},
        std::collections::BTreeMap,
    };

    #[test]
    fn hit_follows_identity_charges_nodes_and_respects_depth_and_scroll() -> Result<(), crate::Error>
    {
        let lua = Lua::new();
        let (root, a, b): (Value, Value, Value) = lua
            .load(
                r#"
            local a = table.freeze({type="row", "a", "b"})
            local b = table.freeze({type="row", "c"})
            local rows = {a, b}
            return {type="list", row_height=20, count=2, row=function(i) return rows[i] end}, a, b
        "#,
            )
            .eval()?;
        let read = || {
            read_view(
                &root,
                &Stylesheet::default(),
                &BTreeMap::new(),
                false,
                false,
                None,
            )
        };
        let view = read()?;
        assert_eq!(view.checked.count, 2);
        let Some(list) = find_list(&view.node, "list") else {
            panic!("missing list")
        };
        let mut pass = Pass::new(Some((&view.node, view.checked)));
        let mut batch = pass.begin("list", 0);
        let mut nodes = MAX_NODES - 2;
        assert!(batch.hit(&a, 1, &mut nodes).is_none());
        assert_eq!(nodes, MAX_NODES - 2);
        let mut nodes = 1;
        assert_eq!(batch.hit(&b, 0, &mut nodes).as_ref(), Some(&list.rows[1]));
        assert_eq!(batch.hit(&a, 1, &mut nodes).as_ref(), Some(&list.rows[0]));
        assert_eq!(nodes, view.total_nodes);

        let mut deeper = Pass::new(Some((&view.node, read()?.checked)));
        assert!(deeper.begin("list", 1).hit(&a, 0, &mut nodes).is_none());
        let mut scrolled = read()?;
        let Node::List(list) = &mut scrolled.node else {
            panic!()
        };
        list.start = 1;
        list.rows.remove(0);
        scrolled.checked.scrolled(list);
        let mut pass = Pass::new(Some((&scrolled.node, scrolled.checked)));
        let mut batch = pass.begin("list", 0);
        assert!(batch.hit(&a, 0, &mut nodes).is_none());
        assert!(batch.hit(&b, 1, &mut nodes).is_some());
        Ok(())
    }

    #[test]
    fn diagnostics_mutable_children_and_strict_views_are_reread() -> Result<(), crate::Error> {
        let lua = Lua::new();
        let (root, advance): (Value, mlua::Function) = lua
            .load(
                r#"
            local inside = { type="text", text="before" }
            local mutable = table.freeze({type="row", inside})
            local bad = table.freeze({type="text", typo=true, __line=7})
            local good = table.freeze({type="text", text="ok", class="unknown"})
            local calls, order = 0, {bad, mutable, good}
            return {type="list", count=3, row_height=20, row=function(i)
                calls += 1
                return order[i]
            end}, function()
                inside.text="after"
                order={good, bad, mutable}
                return calls
            end
        "#,
            )
            .eval()?;
        let sheet = Stylesheet::default();
        let windows = BTreeMap::new();
        let first = read_view(&root, &sheet, &windows, false, false, None)?;
        assert_eq!(first.checked.count, 1);
        assert_eq!(advance.call::<i32>(())?, 3);
        let next = read_view(
            &root,
            &sheet,
            &windows,
            false,
            false,
            Some((&first.node, first.checked)),
        )?;
        assert_eq!(advance.call::<i32>(())?, 6);
        let fresh = read_view(&root, &sheet, &windows, false, false, None)?;
        assert_eq!(next.node, fresh.node);
        assert_eq!(next.total_nodes, fresh.total_nodes);
        let Some(problem) = next.lists["list"].row_problems[&1][0].detail() else {
            panic!("missing detail")
        };
        assert_eq!(problem.line, Some(7));
        assert!(problem.at.contains("row[2]"));
        let strict = read_view(
            &root,
            &sheet,
            &windows,
            true,
            false,
            Some((&next.node, next.checked)),
        )?;
        assert!(strict.lists["list"].row_problems.contains_key(&0));
        assert_eq!(strict.checked.count, 0);
        Ok(())
    }

    #[test]
    fn bound_is_shared_by_lists_in_one_view() -> Result<(), crate::Error> {
        let lua = Lua::new();
        let root: Value = lua
            .load(
                r#"
            local function list(id)
                return {type="list", id=id, count=64, row_height=20, row=function()
                    return table.freeze({type="spacer"})
                end}
            end
            return {type="row", list("a"), list("b"), list("c")}
        "#,
            )
            .eval()?;
        let view = read_view(
            &root,
            &Stylesheet::default(),
            &BTreeMap::new(),
            false,
            false,
            None,
        )?;
        assert!(view.total_nodes > MAX_ROWS);
        assert_eq!(view.checked.count, MAX_ROWS);
        assert!(view.base_problems.is_empty());
        Ok(())
    }
}
