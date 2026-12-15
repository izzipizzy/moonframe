use {
    crate::{
        Data, Error,
        data::proxy::DataProxy,
        read::{Cx, MAX_ITEMS, Read, position, slotted_to, within},
    },
    mlua::{AnyUserData, ObjectLike, Table, Value},
    std::ops::RangeInclusive,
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
    slots: Vec<usize>,
    line: Option<u32>,
}

/// The key `ui` functions stamp on each element: the line that called them.
/// Every table may have it, whatever keys its reader takes.
pub(crate) const SOURCE_LINE: &str = "__line";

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
                    slots: Vec::new(),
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
                    slots,
                    line: None,
                })
            },
        }
    }

    fn table(table: &Table, cx: &Cx<'p>, keys: &[&[&'static str]]) -> Result<Self, Error> {
        let mut named = Vec::new();
        let (mut line, mut last) = (None, 0);
        let mut initials = 0;
        for pair in table.pairs::<Value, Value>() {
            match pair? {
                (Value::String(key), value) => {
                    // Borrow once: mlua pins the string on each as_bytes call.
                    let bytes = key.as_bytes();
                    if bytes == SOURCE_LINE.as_bytes() {
                        line = match value {
                            Value::Integer(number) => u32::try_from(number).ok(),
                            _ => None,
                        };
                        continue;
                    }
                    if let Some(known) = known_key(keys, &bytes) {
                        initials |= initial(known);
                        named.push((known, value));
                        continue;
                    }
                    let key = String::from_utf8_lossy(&bytes).into_owned();
                    // The line may come after the refused key.
                    let stamped = match table.raw_get::<Value>(SOURCE_LINE) {
                        Ok(Value::Integer(number)) => u32::try_from(number).ok(),
                        _ => None,
                    };
                    return Err(unknown(cx, keys, key, &value, stamped));
                },
                (Value::Integer(index), _) => last = last.max(position(index)),
                _ => return Err(cx.fail("keys are names or list positions")),
            }
        }
        named.sort_unstable_by_key(|(key, _)| *key);
        let (items, slots) = slotted_to(table, last)?;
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
            read::{Cx, Document, Fields, MAX_DOCUMENT, MAX_ITEMS, MAX_TEXT, NO_NAMES, Read},
        },
        mlua::{Lua, Value},
    };

    fn table_and_proxy(lua: &Lua, source: &str) -> Result<[Value; 2], Error> {
        let table = lua.load(source).eval::<Value>()?;
        let proxy = DataProxy::new(lua, SharedData::new(Data::read(&table)?))?;
        Ok([table, Value::UserData(lua.create_userdata(proxy)?)])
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
