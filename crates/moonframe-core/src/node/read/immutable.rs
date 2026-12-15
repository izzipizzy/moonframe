use {
    mlua::{Table, Value},
    std::{ffi::c_void, ptr},
};

// These only limit the cost of proving a row reusable. Larger trees still
// go through the ordinary reader with its own validation and budgets.
const MAX_DEPTH: usize = 16;
const MAX_TABLES: usize = 64;
const MAX_ENTRIES: usize = 512;

/// Luau freezes shallowly. Check every reachable entry, including fields
/// the node reader might skip. The host must never thaw retained tables.
pub(super) fn eligible(value: &Value) -> bool {
    let Value::Table(root) = value else {
        return false;
    };
    if !root.is_readonly() {
        return false;
    }
    let mut scan = Scan {
        seen: [ptr::null(); MAX_TABLES],
        remaining: MAX_ENTRIES,
    };
    scan.frozen(root, MAX_DEPTH).is_ok()
}

struct Scan {
    seen: [*const c_void; MAX_TABLES],
    remaining: usize,
}

impl Scan {
    // Reject aliases as well as cycles. Even a table with few live entries
    // can have a large sparse backing array for Luau's raw iterator to scan.
    fn first_visit(&mut self, table: &Table) -> bool {
        let id = table.to_pointer();
        for slot in &mut self.seen {
            if *slot == id {
                return false;
            }
            if slot.is_null() {
                *slot = id;
                return true;
            }
        }
        false
    }

    fn frozen(&mut self, table: &Table, depth: usize) -> mlua::Result<()> {
        if depth == 0 || table.has_metatable() || !self.first_visit(table) {
            return Err(mlua::Error::runtime("not a plain frozen tree"));
        }
        table.for_each::<Value, Value>(|key, value| {
            if self.remaining == 0 || !matches!(key, Value::String(_) | Value::Integer(_)) {
                return Err(mlua::Error::runtime("unsupported row entry"));
            }
            self.remaining -= 1;
            match value {
                Value::Boolean(_) | Value::Integer(_) | Value::Number(_) | Value::String(_) => {
                    Ok(())
                },
                Value::Table(child) if child.is_readonly() => self.frozen(&child, depth - 1),
                _ => Err(mlua::Error::runtime("unsupported row value")),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use {
        crate::{
            Data,
            data::{SharedData, proxy::DataProxy},
            node::read::immutable::{MAX_DEPTH, MAX_ENTRIES, MAX_TABLES, eligible},
        },
        mlua::{Lua, Table, Value},
    };

    #[test]
    fn a_row_with_frozen_children_still_needs_a_frozen_root() -> mlua::Result<()> {
        let lua = Lua::new();
        let row = lua
            .load(
                r#"
                local row = {type = "row", msg = table.freeze({select = "id"})}
                for i = 1, 13 do
                    row[i] = table.freeze({
                        type = "text", __line = i, truncate = true,
                        class = table.freeze({"name", "unread"}), "text",
                    })
                end
                return row
                "#,
            )
            .eval::<Table>()?;
        assert!(!eligible(&Value::Table(row.clone())));
        row.set_readonly(true);
        assert!(eligible(&Value::Table(row)));
        Ok(())
    }

    #[test]
    fn every_layer_must_be_frozen() -> mlua::Result<()> {
        let lua = Lua::new();
        let (row, style): (Table, Table) = lua
            .load(
                r#"
                local style = {opacity = 0.5}
                local text = table.freeze({type = "text", "name", style = style})
                return {type = "row", __line = 1, false, text}, style
                "#,
            )
            .eval()?;
        let value = Value::Table(row.clone());
        assert!(!eligible(&value));
        row.raw_set("selected", true)?;
        row.set_readonly(true);
        assert!(!eligible(&value));
        style.raw_set("opacity", 0.25)?;
        assert!(!eligible(&value));
        style.set_readonly(true);
        assert!(eligible(&value));
        assert!(style.raw_set("opacity", 1).is_err());
        assert!(row.raw_set("selected", false).is_err());
        assert!(eligible(&value));
        Ok(())
    }

    #[test]
    fn rejects_metatables_and_non_scalar_leaves_even_in_nested_fields() -> mlua::Result<()> {
        let lua = Lua::new();
        for expression in [
            "table.freeze(setmetatable({}, {}))",
            "table.freeze(setmetatable({}, {__mode = 'kv'}))",
            "table.freeze(setmetatable({}, {__index = function() error('called') end}))",
            "function() end",
            "buffer.create(1)",
            "coroutine.create(function() end)",
            "vector.create(1, 2, 3)",
            "table.freeze({[{}] = true})",
            "table.freeze({[function() end] = true})",
        ] {
            let row = lua
                .load(format!(
                    "return table.freeze({{msg = table.freeze({{x = {expression}}})}})"
                ))
                .eval::<Value>()?;
            assert!(!eligible(&row), "{expression}");
        }
        Ok(())
    }

    #[test]
    fn rejects_data_proxies_and_non_table_roots() -> mlua::Result<()> {
        let lua = Lua::new();
        let proxy = DataProxy::new(&lua, SharedData::new(Data::List(vec![])))?;
        let proxy = Value::UserData(lua.create_userdata(proxy)?);
        assert!(!eligible(&proxy));
        assert!(!eligible(&Value::Integer(1)));
        for value in [proxy, Value::NULL] {
            let row = lua.create_table()?;
            row.raw_set("msg", value)?;
            row.set_readonly(true);
            assert!(!eligible(&Value::Table(row)));
        }
        Ok(())
    }

    #[test]
    fn rejects_cycles_and_repeated_tables() -> mlua::Result<()> {
        let lua = Lua::new();
        for source in [
            "local t = {} t.self = t return table.freeze(t)",
            "local a = {} a.b = table.freeze({a}) return table.freeze(a)",
            "local t = table.freeze(table.create(10000)) return table.freeze({t, t})",
        ] {
            assert!(!eligible(&lua.load(source).eval()?), "{source}");
        }
        Ok(())
    }

    #[test]
    fn limits_apply_across_the_whole_tree() -> mlua::Result<()> {
        let lua = Lua::new();
        for (limit, build) in [
            (MAX_DEPTH, "for i = 2, n do t = {table.freeze(t)} end"),
            (MAX_TABLES, "for i = 2, n do t[i] = table.freeze({}) end"),
            (
                MAX_ENTRIES,
                "t[1] = table.freeze(table.create(n - 1, false))",
            ),
        ] {
            let make = lua
                .load(format!(
                    "local n = ... local t = {{}} {build} return table.freeze(t)"
                ))
                .into_function()?;
            assert!(eligible(&make.call(limit)?), "{build}");
            assert!(!eligible(&make.call(limit + 1)?), "{build}");
        }
        Ok(())
    }
}
