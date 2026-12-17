use {
    crate::{
        Data, Error,
        data::proxy::DataProxy,
        read::{Cx, MAX_ITEMS, Read, position, slotted_to, within},
    },
    mlua::{AnyUserData, ObjectLike, Table, Value},
    std::{borrow::Cow, ops::RangeInclusive},
};

/// A table's named keys, checked against the keys its reader takes, and its
/// list part.
pub(crate) struct Fields<'p> {
    cx: Cx<'p>,
    /// By name, sorted: a handful of keys, so a search beats a map.
    named: Vec<(&'static str, Value)>,
    /// Skip searches for optional keys whose first byte never appeared.
    initials: u64,
    items: Vec<Value>,
    /// Where each of `items` stands in the table, one-based.
    slots: Cow<'static, [usize]>,
    line: Option<u32>,
}

/// The key `ui` functions stamp on each element: the line that called them.
/// Every table may have it, whatever keys its reader takes.
pub(crate) const SOURCE_LINE: &str = "__line";

/// Short, consecutive children can share their one-based positions.
static POSITIONS: [usize; 32] = {
    let mut slots = [0; 32];
    let mut i = 0;
    while i < slots.len() {
        slots[i] = i + 1;
        i += 1;
    }
    slots
};

impl<'p> Fields<'p> {
    /// Reads `value` as a table whose names all appear in `keys`, which come
    /// in groups so readers can share them.
    pub(crate) fn read(
        value: &Value,
        cx: &Cx<'p>,
        keys: &[&[&'static str]],
    ) -> Result<Self, Error> {
        match value {
            Value::Table(table) => Self::table(table, cx, keys),
            Value::UserData(ud) if ud.is::<DataProxy>() => Self::proxy(ud, cx, keys),
            _ => Err(cx.fail("expected a table")),
        }
    }

    fn proxy(ud: &AnyUserData, cx: &Cx<'p>, keys: &[&[&'static str]]) -> Result<Self, Error> {
        enum Plan {
            Map {
                matched: Vec<(&'static str, Value)>,
                unknown: Option<String>,
                line: Option<u32>,
            },
            List {
                slots: Vec<usize>,
            },
        }
        let plan = {
            let proxy = ud.borrow::<DataProxy>()?;
            match proxy.data() {
                Some(Data::Map(entries)) => {
                    let mut matched = Vec::new();
                    let mut unknown_key = None;
                    let mut line = None;
                    for (key, value) in entries {
                        if matches!(value, Data::Nil) {
                            continue;
                        }
                        if key == SOURCE_LINE {
                            if let Data::Integer(number) = value {
                                line = u32::try_from(*number).ok();
                            }
                            continue;
                        }
                        if let Some(known) = known_key(keys, key.as_bytes()) {
                            matched.push((known, Value::Nil));
                        } else if unknown_key.is_none() {
                            unknown_key = Some(key.clone());
                        }
                    }
                    Plan::Map {
                        matched,
                        unknown: unknown_key,
                        line,
                    }
                },
                Some(Data::List(items)) => {
                    if items.len() > MAX_ITEMS {
                        return Err(Error::new(format!("more than {MAX_ITEMS} list positions")));
                    }
                    let slots = items
                        .iter()
                        .enumerate()
                        .filter(|(_, item)| !matches!(item, Data::Nil | Data::Bool(false)))
                        .map(|(index, _)| index + 1)
                        .collect();
                    Plan::List { slots }
                },
                _ => return Err(cx.fail("expected a table")),
            }
        };
        match plan {
            Plan::Map {
                unknown: Some(key),
                line,
                ..
            } => {
                let value = ud.get::<Value>(key.as_str())?;
                Err(unknown(cx, keys, key, &value, line))
            },
            Plan::Map {
                matched: mut named,
                unknown: None,
                line,
            } => {
                // The proxy's BTreeMap already supplies names in sorted order.
                let mut initials = 0;
                for (known, value) in &mut named {
                    initials |= initial(known);
                    *value = ud.get::<Value>(*known)?;
                }
                Ok(Self {
                    cx: cx.clone(),
                    named,
                    initials,
                    items: Vec::new(),
                    slots: Cow::Borrowed(&[]),
                    line,
                })
            },
            Plan::List { slots } => {
                let mut items = Vec::with_capacity(slots.len());
                for &slot in &slots {
                    items.push(ud.get::<Value>(slot)?);
                }
                Ok(Self {
                    cx: cx.clone(),
                    named: Vec::new(),
                    initials: 0,
                    items,
                    slots: Cow::Owned(slots),
                    line: None,
                })
            },
        }
    }

    fn table(table: &Table, cx: &Cx<'p>, keys: &[&[&'static str]]) -> Result<Self, Error> {
        let mut named = Vec::new();
        let mut items = Vec::new();
        let (mut line, mut last) = (None, 0);
        let mut initials = 0;
        // Luau's raw iterator can keep the table on the stack for the
        // whole scan. Stop at the first rejected entry, retaining its
        // structured diagnostic across mlua's callback boundary.
        let mut problem = None;
        let mut reject = |error| {
            problem = Some(error);
            mlua::Error::runtime("invalid field")
        };
        let scan = table.for_each::<Value, Value>(|key, value| {
            match key {
                Value::String(key) => {
                    // Borrow once: mlua pins the string on each as_bytes call.
                    let bytes = key.as_bytes();
                    if bytes == SOURCE_LINE.as_bytes() {
                        line = match value {
                            Value::Integer(number) => u32::try_from(number).ok(),
                            _ => None,
                        };
                        return Ok(());
                    }
                    if let Some(known) = known_key(keys, &bytes) {
                        initials |= initial(known);
                        named.push((known, value));
                        return Ok(());
                    }
                    let key = String::from_utf8_lossy(&bytes).into_owned();
                    // The line may come after the refused key.
                    let stamped = match table.raw_get::<Value>(SOURCE_LINE) {
                        Ok(Value::Integer(number)) => u32::try_from(number).ok(),
                        _ => None,
                    };
                    return Err(reject(unknown(cx, keys, key, &value, stamped)));
                },
                Value::Integer(index) => {
                    let slot = position(index);
                    last = last.max(slot);
                    // pairs need not be ordered. Keep only a consecutive prefix,
                    // bounded even if a later position exceeds MAX_ITEMS.
                    if slot == items.len() + 1
                        && slot <= POSITIONS.len()
                        && !matches!(value, Value::Nil | Value::Boolean(false))
                    {
                        items.push(value);
                    }
                },
                _ => return Err(reject(cx.fail("keys are names or list positions"))),
            }
            Ok(())
        });
        scan.map_err(|error| problem.unwrap_or_else(|| error.into()))?;
        named.sort_unstable_by_key(|(key, _)| *key);
        let slots = if items.len() == last {
            Cow::Borrowed(&POSITIONS[..last])
        } else {
            let (values, slots) = slotted_to(table, last)?;
            items = values;
            Cow::Owned(slots)
        };
        Ok(Self {
            cx: cx.clone(),
            named,
            initials,
            items,
            slots,
            line,
        })
    }

    /// Where the element was built, when `ui` stamped it.
    pub(crate) fn line(&self) -> Option<u32> {
        self.line
    }

    pub(crate) fn cx(&self) -> &Cx<'p> {
        &self.cx
    }

    pub(crate) fn items(&self) -> &[Value] {
        &self.items
    }

    /// Where each of [`items`](Self::items) stands in the table, one-based.
    pub(crate) fn slots(&self) -> &[usize] {
        &self.slots
    }

    /// Its named keys.
    pub(crate) fn keys(&self) -> impl Iterator<Item = &str> {
        self.named.iter().map(|(key, _)| *key)
    }

    pub(crate) fn raw(&self, key: &str) -> Option<&Value> {
        self.find(key).map(|(_, value)| value)
    }

    fn find(&self, key: &str) -> Option<&(&'static str, Value)> {
        if self.initials & initial(key) == 0 {
            return None;
        }
        self.named
            .binary_search_by_key(&key, |(name, _)| name)
            .ok()
            .map(|at| &self.named[at])
    }

    /// The key as a `T`, or `None` when it is absent.
    pub(crate) fn get<T: Read>(&self, key: &str) -> Result<Option<T>, Error> {
        self.find(key)
            .map(|(name, value)| {
                T::read(value, &self.cx.field(name)).map_err(|error| {
                    error.with(|detail| {
                        if detail.value.is_none() {
                            detail.value = Some(crate::diagnostic::short(value));
                        }
                        if detail.line.is_none() {
                            detail.line = self.line;
                        }
                    })
                })
            })
            .transpose()
    }

    /// The key as a `T`, which must be present.
    pub(crate) fn need<T: Read>(&self, key: &str) -> Result<T, Error> {
        self.get(key)?
            .ok_or_else(|| self.cx.key(key).fail("missing"))
    }

    /// A number key that must fall in `range`.
    pub(crate) fn number(
        &self,
        key: &str,
        range: RangeInclusive<f32>,
    ) -> Result<Option<f32>, Error> {
        self.get::<f32>(key)?
            .map(|number| {
                if range.contains(&number) {
                    Ok(number)
                } else {
                    within(number, range, &self.cx.key(key))
                }
            })
            .transpose()
    }
}

// Collisions only cost a search. The full name always decides a match.
fn initial(key: &str) -> u64 {
    1_u64.wrapping_shl(u32::from(
        key.as_bytes().first().copied().unwrap_or_default(),
    ))
}

fn known_key(keys: &[&[&'static str]], bytes: &[u8]) -> Option<&'static str> {
    keys.iter()
        .flat_map(|group| group.iter().copied())
        .find(|known| known.as_bytes() == bytes)
}

#[cold]
fn unknown(cx: &Cx, keys: &[&[&str]], key: String, value: &Value, line: Option<u32>) -> Error {
    // `type` tags elements; it is never a key a script chooses.
    let takes: Vec<_> = keys
        .iter()
        .flat_map(|group| group.iter().copied())
        .filter(|key| *key != "type")
        .collect();
    cx.fail(format!(
        "unknown key `{key}`; it takes {}",
        takes.join(", ")
    ))
    .with(|detail| {
        detail.suggestion = crate::diagnostic::unknown_key(cx.kind(), &key, &takes);
        detail.key = Some(key);
        detail.value = Some(crate::diagnostic::short(value));
        detail.line = line;
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use {
        crate::{
            Data, Error,
            data::{SharedData, proxy::DataProxy},
            read::{
                Cx, Document, Fields, MAX_DOCUMENT, MAX_ITEMS, MAX_TEXT, NO_NAMES, Read,
                fields::POSITIONS, list_to,
            },
        },
        mlua::{Lua, Value},
        std::borrow::Cow,
    };

    fn table_and_proxy(lua: &Lua, source: &str) -> Result<[Value; 2], Error> {
        let table = lua.load(source).eval::<Value>()?;
        let proxy = DataProxy::new(lua, SharedData::new(Data::read(&table)?))?;
        Ok([table, Value::UserData(lua.create_userdata(proxy)?)])
    }

    #[test]
    fn raw_scan_ignores_metatables_and_observes_every_mutation() -> Result<(), Error> {
        let lua = Lua::new();
        let cx = Cx::root(&NO_NAMES)
            .element("column")
            .index(2)
            .element("row");
        let table = lua
            .load(
                r#"
            local function trap() error("metamethod executed") end
            return setmetatable({1, false, 3, gap=7, __line=19}, {
                __index=trap, __iter=trap, __len=trap, __pairs=trap
            })
        "#,
            )
            .eval::<mlua::Table>()?;
        let value = Value::Table(table.clone());
        let read = || Fields::read(&value, &cx, &[&["gap", "width"]]);
        let first = read()?;
        assert_eq!(first.slots(), [1, 3]);
        assert_eq!(first.need::<i64>("gap")?, 7);
        assert!(first.raw("width").is_none());
        table.raw_set("gapp", 12)?;
        let error = read().err().unwrap();
        let detail = error.detail().unwrap();
        assert_eq!(detail.at, "column[2].row");
        assert_eq!(detail.line, Some(19));
        assert_eq!(detail.key.as_deref(), Some("gapp"));
        assert_eq!(detail.value.as_deref(), Some("12"));
        table.raw_set("gapp", Value::Nil)?;
        table.raw_set(2, 4)?;
        table.raw_set("gap", 5)?;
        let second = read()?;
        assert_eq!(second.slots(), [1, 2, 3]);
        assert_eq!(second.need::<i64>("gap")?, 5);
        assert_eq!(first.need::<i64>("gap")?, 7);
        Ok(())
    }

    #[test]
    fn raw_scan_stops_at_the_first_invalid_key_and_recovers() -> Result<(), Error> {
        let lua = Lua::new();
        let cx = Cx::root(&NO_NAMES).element("row");
        let table = lua.create_table()?;
        let value = Value::Table(table.clone());
        let invalid = [
            Value::Boolean(true),
            Value::Table(table.clone()),
            Value::Number(2.5),
            Value::String(lua.create_string("bad")?),
        ];
        for key in &invalid {
            table.raw_set(key.clone(), 1)?;
        }
        for _ in &invalid {
            let (first, _) = table.pairs::<Value, Value>().next().unwrap()?;
            let error = Fields::read(&value, &cx, &[]).err().unwrap();
            let detail = error.detail().unwrap();
            assert_eq!(detail.at, "row");
            if first.is_string() {
                assert_eq!(detail.key.as_deref(), Some("bad"));
            } else {
                assert_eq!(detail.problem, "keys are names or list positions");
            }
            table.raw_set(first, Value::Nil)?;
        }
        assert!(Fields::read(&value, &cx, &[])?.items().is_empty());
        Ok(())
    }

    #[test]
    fn grouped_names_stay_sorted_and_require_exact_matches() -> Result<(), Error> {
        let lua = Lua::new();
        let cx = Cx::root(&NO_NAMES).element("row");
        let keys: &[&[&str]] = &[&["type"], &["width", "wrap", "window", "gap"], &[""]];
        for value in table_and_proxy(
            &lua,
            r#"return {width=7, wrap=false, type="row", [""]=1, __line=9}"#,
        )? {
            let fields = Fields::read(&value, &cx, keys)?;
            assert!(fields.keys().eq(["", "type", "width", "wrap"]));
            assert_eq!(fields.line(), Some(9));
            assert_eq!(fields.need::<i64>("")?, 1);
            assert_eq!(fields.number("width", 1.0..=7.0)?, Some(7.0));
            assert_eq!(fields.get::<bool>("wrap")?, Some(false));
            assert!(fields.raw("window").is_none());
            assert!(fields.get::<i64>("gap")?.is_none());
            assert_eq!(
                fields.need::<i64>("window").unwrap_err().to_string(),
                "row.window: missing"
            );
            assert_eq!(
                fields.number("width", 0.0..=6.0).unwrap_err().to_string(),
                "row.width: expected 0 to 6"
            );
        }
        Ok(())
    }

    #[test]
    fn unknown_field_keeps_stamp_and_nearest_element_hint() -> Result<(), Error> {
        let lua = Lua::new();
        let cx = Cx::root(&NO_NAMES)
            .element("column")
            .index(2)
            .element("button");
        for value in table_and_proxy(&lua, r#"return {text="ok", __line=42}"#)? {
            let Err(error) = Fields::read(&value, &cx, &[&["type"], &["label", "msg"]]) else {
                panic!("unknown field accepted")
            };
            let detail = error.detail().unwrap();
            assert_eq!(detail.problem, "unknown key `text`; it takes label, msg");
            assert_eq!(detail.element, Some(("column[2].button".into(), "button")));
            assert_eq!(detail.line, Some(42));
            assert_eq!(detail.key.as_deref(), Some("text"));
            assert_eq!(detail.value.as_deref(), Some("\"ok\""));
            assert!(detail.suggestion.as_deref().unwrap().contains("ui.button"));
        }
        Ok(())
    }

    #[test]
    fn saved_field_paths_survive_nested_reads_and_sibling_errors() -> Result<(), Error> {
        let lua = Lua::new();
        let saved = Cx::root(&NO_NAMES).element("list").field("row").save();
        let cx = saved
            .with_names(&NO_NAMES)
            .index(3)
            .element("text")
            .field("style");
        let value = lua
            .load("return {points={1,true}, weight=false, __line=5}")
            .eval()?;
        let fields = Fields::read(&value, &cx, &[&["points", "weight"]])?;
        let error = fields.get::<Vec<f32>>("points").unwrap_err();
        let detail = error.detail().unwrap();
        assert_eq!(detail.at, "list.row[3].text.style.points[2]");
        assert_eq!(detail.element, Some(("list.row[3].text".into(), "text")));
        assert_eq!(detail.line, Some(5));
        assert_eq!(detail.value.as_deref(), Some("{…}"));
        let other = fields.get::<String>("weight").unwrap_err();
        assert_eq!(other.detail().unwrap().at, "list.row[3].text.style.weight");
        let child = cx.quoted(".card").nested("content");
        assert_eq!(child.depth(), 2);
        assert_eq!(
            child.fail("bad").to_string(),
            r#"list.row[3].text.style[".card"].content: bad"#
        );
        Ok(())
    }

    #[test]
    fn invalid_utf8_is_not_matched_by_its_lossy_spelling() -> Result<(), Error> {
        let lua = Lua::new();
        let cx = Cx::root(&NO_NAMES).element("text");
        let table = lua.create_table()?;
        table.raw_set(lua.create_string([0xff])?, true)?;
        let Err(error) = Fields::read(&Value::Table(table), &cx, &[&["�"]]) else {
            panic!("matched a lossy key")
        };
        assert_eq!(error.detail().unwrap().key.as_deref(), Some("�"));
        Ok(())
    }

    #[test]
    fn ordered_children_share_slots_up_to_the_prefix_boundary() -> Result<(), Error> {
        let lua = Lua::new();
        let cx = Cx::root(&NO_NAMES).element("row");
        for len in [0, 1, POSITIONS.len(), POSITIONS.len() + 1] {
            let table = lua.create_sequence_from(1..=len)?;
            table.raw_set("gap", 7)?;
            table.raw_set(0, "ignored")?;
            table.raw_set(-1, "ignored")?;
            let fields = Fields::read(&Value::Table(table), &cx, &[&["gap"]])?;
            assert_eq!(fields.need::<i64>("gap")?, 7);
            assert_eq!(
                matches!(fields.slots, Cow::Borrowed(_)),
                len <= POSITIONS.len()
            );
            assert!(fields.slots().iter().copied().eq(1..=len));
            let expected: Vec<_> = (1..=len as i64).map(Value::Integer).collect();
            assert_eq!(fields.items(), expected);
        }
        Ok(())
    }

    #[test]
    fn rereading_children_observes_replaced_closures_and_skipped_slots() -> Result<(), Error> {
        let lua = Lua::new();
        let cx = Cx::root(&NO_NAMES).element("row");
        let (value, replace): (Value, mlua::Function) = lua
            .load(
                r#"
            local function child(n)
                return {label = function() return n end}
            end
            local row = {child(1), child(2), child(3)}
            return row, function()
                row[1], row[2] = child(4), false
            end
        "#,
            )
            .eval()?;
        let original = Fields::read(&value, &cx, &[])?;
        replace.call::<()>(())?;
        let updated = Fields::read(&value, &cx, &[])?;
        let labels = |fields: &Fields| {
            fields
                .items()
                .iter()
                .map(|child| {
                    let label: mlua::Function = child.as_table().unwrap().raw_get("label")?;
                    label.call::<i64>(())
                })
                .collect::<mlua::Result<Vec<_>>>()
        };
        assert_eq!(original.slots(), [1, 2, 3]);
        assert_eq!(labels(&original)?, [1, 2, 3]);
        assert_eq!(updated.slots(), [1, 3]);
        assert_eq!(labels(&updated)?, [4, 3]);
        Ok(())
    }

    #[test]
    fn gaps_after_a_dense_prefix_keep_original_slots_and_enforce_the_limit() -> Result<(), Error> {
        let lua = Lua::new();
        let cx = Cx::root(&NO_NAMES).element("column");
        let table = lua.create_table()?;
        table.raw_set(MAX_ITEMS, 4)?;
        table.raw_set(5, 3)?;
        table.raw_set(3, false)?;
        table.raw_set(2, 2)?;
        table.raw_set(1, 1)?;
        let value = Value::Table(table.clone());
        let fields = Fields::read(&value, &cx, &[])?;
        assert_eq!(fields.slots(), [1, 2, 5, MAX_ITEMS]);
        assert_eq!(fields.items(), [1, 2, 3, 4].map(Value::Integer));
        assert_eq!(list_to(&table, MAX_ITEMS)?, fields.items());
        table.raw_set(MAX_ITEMS + 1, false)?;
        let Err(error) = Fields::read(&value, &cx, &[]) else {
            panic!("oversized list accepted")
        };
        assert_eq!(
            error.to_string(),
            list_to(&table, MAX_ITEMS + 1).unwrap_err().to_string()
        );
        Ok(())
    }

    #[test]
    fn saving_an_index_preserves_depth_and_nearest_element_on_error() -> Result<(), Error> {
        let lua = Lua::new();
        let cx = Cx::root(&NO_NAMES)
            .element("column")
            .index(2)
            .element("row")
            .index(4);
        let saved = cx.save();
        let restored = saved.with_names(&NO_NAMES);
        let bad = lua.load("return {true, [false]=2}").eval()?;
        for at in [&cx, &restored] {
            assert_eq!(at.depth(), 2);
            let Err(error) = Fields::read(&bad, at, &[]) else {
                panic!("boolean key accepted")
            };
            let detail = error.detail().unwrap();
            assert_eq!(detail.at, "column[2].row[4]");
            assert_eq!(detail.element, Some(("column[2].row".into(), "row")));
            let child = at.element("text").field("points").index(1).index(2);
            assert_eq!(child.depth(), 4);
            let error = f32::read(&Value::Boolean(true), &child).unwrap_err();
            let detail = error.detail().unwrap();
            assert_eq!(detail.at, "column[2].row[4].text.points[1][2]");
            assert_eq!(
                detail.element,
                Some(("column[2].row[4].text".into(), "text"))
            );
        }
        Ok(())
    }

    #[test]
    fn sparse_slots_and_byte_limits_are_preserved() -> Result<(), Error> {
        let lua = Lua::new();
        let cx = Cx::root(&NO_NAMES).element("column");
        let value = lua.load("return {false, 2, nil, [7]=3}").eval()?;
        let fields = Fields::read(&value, &cx, &[])?;
        assert_eq!(fields.slots(), [2, 7]);
        assert_eq!(fields.items(), [Value::Integer(2), Value::Integer(3)]);
        let table = lua.create_table()?;
        table.raw_set(MAX_ITEMS + 1, false)?;
        let Err(error) = Fields::read(&Value::Table(table), &cx, &[]) else {
            panic!("oversized list accepted")
        };
        assert_eq!(
            error.to_string(),
            format!("more than {MAX_ITEMS} list positions")
        );
        let invalid = Value::String(lua.create_string(vec![0xff; MAX_TEXT])?);
        assert!(String::read(&invalid, &cx).is_err());
        assert_eq!(Document::read(&invalid, &cx)?.0, "�".repeat(MAX_TEXT));
        let long = Value::String(lua.create_string(vec![b'x'; MAX_DOCUMENT + 1])?);
        assert!(Document::read(&long, &cx).is_err());
        Ok(())
    }
}
