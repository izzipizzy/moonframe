//! The sandboxed Luau state each module runs in: only the safe standard
//! libraries, a memory limit, an instruction budget per call, and globals
//! frozen once `ui`, `mod`, `style`, `component`, `use`, and `log` are in
//! place.

use {
    crate::component::Library,
    mlua::{
        Lua, LuaOptions, StdLib, Value, Variadic, VmState,
        chunk::{Chunk, ChunkMode, Compiler},
    },
    std::{
        cell::{Cell, RefCell},
        collections::{HashMap, VecDeque},
        rc::Rc,
    },
};

const PRELUDE: &str = include_str!("prelude.luau");

/// Luau's interrupt checks per call: one per loop iteration and call, roughly.
pub(crate) const INTERRUPTS: u64 = 10_000_000;
/// The memory a mod's state may use.
pub(crate) const MEMORY: usize = 64 * 1024 * 1024;

/// The memory a component instance, preview, or stylesheet may use. A view
/// may hold up to 256 instances, each a state of its own; at a mod's limit
/// they could take 16 GiB between them before any one ran out.
pub(crate) const SMALL_MEMORY: usize = 8 * 1024 * 1024;

/// Globals a module never gets: code loading, environments, and the
/// collector. `print` is replaced by `log`.
const REMOVED: &[&str] = &[
    "collectgarbage",
    "gcinfo",
    "getfenv",
    "loadstring",
    "newproxy",
    "print",
    "require",
    "setfenv",
];

#[derive(Debug, thiserror::Error)]
#[error("ran out of instructions; is there an endless loop?")]
struct OutOfInstructions;

/// Counts interrupt checks; reset before each call so each gets the whole
/// budget.
#[derive(Clone, Debug, Default)]
pub(crate) struct Meter(Rc<Cell<u64>>);

impl Meter {
    pub(crate) fn reset(&self) {
        self.0.set(0);
    }

    /// The checks used since the last [`reset`](Self::reset).
    pub(crate) fn used(&self) -> u64 {
        self.0.get()
    }
}

/// A sealed state for the module `name`, ready to load its source, with
/// `library`'s components to `use`, and `memory` bytes to use.
pub(crate) fn open(
    name: &str,
    meter: &Meter,
    library: &Library,
    memory: usize,
) -> mlua::Result<Lua> {
    let libs =
        StdLib::STRING | StdLib::TABLE | StdLib::MATH | StdLib::UTF8 | StdLib::BIT | StdLib::BUFFER;
    let lua = Lua::new_with(libs, LuaOptions::new())?;
    // Disable Luau fastcalls that handle userdata inline without bailing out
    // to our wrapped globals (`DataProxy` masquerades as a read-only table).
    lua.set_compiler(compiler());
    let globals = lua.globals();
    for removed in REMOVED {
        globals.raw_set(*removed, Value::Nil)?;
    }
    lua.set_memory_limit(memory)?;
    let count = meter.0.clone();
    lua.set_interrupt(move |_| {
        let used = count.get().saturating_add(1);
        count.set(used);
        if used > INTERRUPTS {
            return Err(mlua::Error::external(OutOfInstructions));
        }
        Ok(VmState::Continue)
    });

    // Install proxy-aware stdlib wrappers before evaluating `PRELUDE` so
    // `prelude.luau` helpers (`ui.memo`, `ui.diagram`, `element`) see them.
    crate::data::proxy::install(&lua, memory)?;

    // The prelude keeps this for itself and the global goes: `ui` stamps
    // each element with the line that built it, for the inspector.
    globals.raw_set(CALLER_LINE, caller_line(&lua, name)?)?;
    let (ui, define, style, component, send): (Value, Value, Value, Value, Value) =
        text(&lua, PRELUDE, "prelude").eval()?;
    globals.raw_set(CALLER_LINE, Value::Nil)?;
    globals.raw_set("ui", ui)?;
    globals.raw_set("mod", define)?;
    globals.raw_set("style", style)?;
    globals.raw_set("component", component)?;
    globals.raw_set("send", send)?;
    library.install(&lua)?;
    let prefix = format!("[{name}]");
    let log = lua.create_function(move |_, values: Variadic<Value>| {
        let line = values
            .iter()
            .map(|value| match value {
                // No more is copied out of Luau than a line can show.
                Value::String(text) => {
                    let bytes = text.as_bytes();
                    String::from_utf8_lossy(&bytes[..bytes.len().min(MAX_LOG * 4)]).into_owned()
                },
                Value::Integer(value) => value.to_string(),
                Value::Number(value) => value.to_string(),
                Value::Boolean(value) => value.to_string(),
                Value::Nil => "nil".to_owned(),
                Value::UserData(ud) if ud.is::<crate::data::proxy::DataProxy>() => {
                    "table".to_owned()
                },
                other => other.type_name().to_owned(),
            })
            .collect::<Vec<_>>()
            .join(" ");
        eprintln!("{prefix} {}", printable(&line));
        Ok(())
    })?;
    globals.raw_set("log", log)?;
    meter.reset();
    lua.sandbox(true)?;
    Ok(lua)
}

const CALLER_LINE: &str = "__caller_line";
/// Frames looked through for the module's own code.
const MAX_FRAMES: usize = 64;

/// A function giving the line of the module `name`'s source that is running
/// further up the stack: where a `ui` call was made, or, from inside a
/// component, where the module used the component.
fn caller_line(lua: &Lua, name: &str) -> mlua::Result<mlua::Function> {
    let chunk = format!("={name}");
    lua.create_function(move |lua, ()| {
        for level in 1..MAX_FRAMES {
            let frame = lua.inspect_stack(level, |debug| {
                let ours = debug.source().source.as_deref() == Some(chunk.as_str());
                ours.then(|| debug.current_line()).flatten()
            });
            match frame {
                // Past the bottom of the stack.
                None => return Ok(None),
                Some(Some(line)) => return Ok(i64::try_from(line).ok()),
                Some(None) => {},
            }
        }
        Ok(None)
    })
}

/// Longer log lines are cut.
const MAX_LOG: usize = 4096;

/// A log line safe for a terminal: control characters, which could move the
/// cursor or rewrite earlier output, become `?`, and the line is capped.
pub fn printable(line: &str) -> String {
    line.chars()
        .take(MAX_LOG)
        .map(|char| match char {
            '\t' => char,
            char if char.is_control() => '?',
            char => char,
        })
        .collect()
}

/// The compiler every state uses. It leaves out the Luau fastcalls that
/// handle userdata inline without bailing out to our wrapped globals
/// (`DataProxy` masquerades as a read-only table).
fn compiler() -> Compiler {
    Compiler::new().set_disabled_builtins(vec![
        "getmetatable".to_owned(),
        "rawequal".to_owned(),
        "type".to_owned(),
        "typeof".to_owned(),
    ])
}

/// Sources whose bytecode is kept in the per-thread LRU cache.
const MAX_COMPILED_ENTRIES: usize = 2048;

/// Maximum combined source and bytecode bytes kept in the per-thread cache.
const MAX_COMPILED_BYTES: usize = 32 * 1024 * 1024;

struct CachedBytecode {
    key: Rc<str>,
    bytecode: Rc<[u8]>,
    bytes: usize,
    stamp: u64,
}

/// Bounded LRU cache of compiled Luau bytecode keyed by source text.
/// Evicts least-recently-used entries individually when either the entry count
/// or byte budget is exceeded, rather than clearing the whole cache at once.
struct CompiledCache {
    entries: HashMap<Rc<str>, CachedBytecode>,
    order: VecDeque<(Rc<str>, u64)>,
    bytes: usize,
    tick: u64,
    max_entries: usize,
    max_bytes: usize,
}

impl CompiledCache {
    fn new(max_entries: usize, max_bytes: usize) -> Self {
        Self {
            entries: HashMap::new(),
            order: VecDeque::new(),
            bytes: 0,
            tick: 0,
            max_entries,
            max_bytes,
        }
    }

    fn get(&mut self, source: &str) -> Option<Rc<[u8]>> {
        let entry = self.entries.get_mut(source)?;
        let bytecode = entry.bytecode.clone();
        let already_newest = self
            .order
            .back()
            .is_some_and(|(last, stamp)| Rc::ptr_eq(last, &entry.key) && *stamp == entry.stamp);
        if !already_newest {
            self.tick = self.tick.wrapping_add(1);
            let stamp = self.tick;
            entry.stamp = stamp;
            let key = entry.key.clone();
            self.order.push_back((key, stamp));
            self.compact_order();
        }
        Some(bytecode)
    }

    fn insert(&mut self, source: &str, bytecode: Rc<[u8]>) {
        let entry_bytes = source.len().saturating_add(bytecode.len());
        if self.max_entries == 0 || entry_bytes > self.max_bytes {
            return;
        }
        if let Some(old) = self.entries.remove(source) {
            self.bytes = self.bytes.saturating_sub(old.bytes);
        }
        while self.entries.len() >= self.max_entries
            || self.bytes.saturating_add(entry_bytes) > self.max_bytes
        {
            if !self.evict_one() {
                break;
            }
        }
        self.tick = self.tick.wrapping_add(1);
        let stamp = self.tick;
        let key: Rc<str> = Rc::from(source);
        self.bytes = self.bytes.saturating_add(entry_bytes);
        self.entries.insert(key.clone(), CachedBytecode {
            key: key.clone(),
            bytecode,
            bytes: entry_bytes,
            stamp,
        });
        self.order.push_back((key, stamp));
        self.compact_order();
    }

    fn evict_one(&mut self) -> bool {
        while let Some((old_key, old_stamp)) = self.order.pop_front() {
            if self
                .entries
                .get(&old_key)
                .is_some_and(|current| current.stamp == old_stamp)
                && let Some(removed) = self.entries.remove(&old_key)
            {
                self.bytes = self.bytes.saturating_sub(removed.bytes);
                return true;
            }
        }
        false
    }

    fn compact_order(&mut self) {
        let limit = self.entries.len().max(64).saturating_mul(4);
        if self.order.len() <= limit {
            return;
        }
        let entries = &self.entries;
        self.order.retain(|(key, stamp)| {
            entries
                .get(key)
                .is_some_and(|current| current.stamp == *stamp)
        });
    }
}

thread_local! {
    /// Bytecode by the source text it was compiled from, with [`compiler`]:
    /// every state compiles the prelude, and every instance of a mod its
    /// file, so a tab switch would compile both again.
    static COMPILED: RefCell<CompiledCache> =
        RefCell::new(CompiledCache::new(MAX_COMPILED_ENTRIES, MAX_COMPILED_BYTES));
}

/// `source`'s bytecode, compiled once; `None` when it does not compile, so
/// the error comes from loading the text as before.
fn compiled(source: &str) -> Option<Rc<[u8]>> {
    if let Some(bytecode) = COMPILED.with_borrow_mut(|cache| cache.get(source)) {
        return Some(bytecode);
    }
    let bytecode: Rc<[u8]> = compiler().compile(source).ok()?.into();
    COMPILED.with_borrow_mut(|cache| cache.insert(source, bytecode.clone()));
    Some(bytecode)
}

#[cfg(test)]
pub(crate) fn clear_compiled_cache() {
    COMPILED.with_borrow_mut(|cache| {
        *cache = CompiledCache::new(MAX_COMPILED_ENTRIES, MAX_COMPILED_BYTES);
    });
}

#[cfg(test)]
pub(crate) fn compiled_cache_stats() -> (usize, usize) {
    COMPILED.with_borrow(|cache| (cache.entries.len(), cache.bytes))
}

#[cfg(test)]
pub(crate) fn compile_only(source: &str) -> Option<usize> {
    compiler().compile(source).ok().map(|bytes| bytes.len())
}

/// A table of globals for one chunk: it reads the shared ones, and what it
/// assigns stays its own.
pub(crate) fn own_globals(lua: &Lua) -> mlua::Result<mlua::Table> {
    let globals = lua.create_table()?;
    let meta = lua.create_table()?;
    meta.raw_set("__index", lua.globals())?;
    globals.set_metatable(Some(meta))?;
    Ok(globals)
}

/// A script's source as a chunk named `name` in errors. Never bytecode
/// from a file: Luau bytecode is not verified when loaded, so a file that
/// looks like bytecode could escape the sandbox; in text mode it is a
/// syntax error. What loads as bytecode is what this process compiled from
/// that text, kept so the same text is compiled once ([`compiled`]).
pub(crate) fn text<'a>(lua: &Lua, source: &'a str, name: &str) -> Chunk<'a> {
    let chunk = match compiled(source) {
        Some(bytecode) => lua.load(bytecode.to_vec()).set_mode(ChunkMode::Binary),
        None => lua.load(source).set_mode(ChunkMode::Text),
    };
    chunk.set_name(format!("={name}"))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn bytes(data: &[u8]) -> Rc<[u8]> {
        Rc::from(data)
    }

    #[test]
    fn lru_evicts_coldest_entry_and_preserves_hot_entries() {
        let mut cache = CompiledCache::new(3, 1024);
        let a = bytes(b"aa");
        let b = bytes(b"bb");
        let c = bytes(b"cc");
        let d = bytes(b"dd");

        cache.insert("a", a.clone());
        cache.insert("b", b.clone());
        cache.insert("c", c.clone());
        // Touch `a` so `b` becomes the least-recently-used entry.
        let hit = cache.get("a").unwrap();
        assert!(Rc::ptr_eq(&hit, &a));

        cache.insert("d", d.clone());
        assert_eq!(cache.entries.len(), 3);
        assert!(cache.get("b").is_none(), "coldest entry must be evicted");
        assert!(Rc::ptr_eq(&cache.get("a").unwrap(), &a));
        assert!(Rc::ptr_eq(&cache.get("c").unwrap(), &c));
        assert!(Rc::ptr_eq(&cache.get("d").unwrap(), &d));
    }

    #[test]
    fn byte_budget_evicts_lru_and_skips_oversized_entries() {
        // Each entry is 1 byte key + 4 bytes value = 5 bytes; budget fits two.
        let mut cache = CompiledCache::new(16, 10);
        cache.insert("a", bytes(b"1111"));
        cache.insert("b", bytes(b"2222"));
        assert_eq!(cache.bytes, 10);

        // Touch `a` so `b` is evicted when `c` arrives.
        assert!(cache.get("a").is_some());
        cache.insert("c", bytes(b"3333"));
        assert_eq!(cache.entries.len(), 2);
        assert_eq!(cache.bytes, 10);
        assert!(cache.get("b").is_none());
        assert!(cache.get("a").is_some());
        assert!(cache.get("c").is_some());

        // An oversized entry must not evict existing cached entries.
        cache.insert("huge", bytes(&[0u8; 32]));
        assert_eq!(cache.entries.len(), 2);
        assert_eq!(cache.bytes, 10);
        assert!(cache.get("huge").is_none());
        assert!(cache.get("a").is_some());
        assert!(cache.get("c").is_some());

        // Replacing an existing key updates tracked bytes without leaking.
        cache.insert("a", bytes(b"99"));
        assert_eq!(cache.bytes, 8);
    }

    #[test]
    fn repeated_hits_compact_order_queue() {
        let mut cache = CompiledCache::new(4, 1024);
        cache.insert("a", bytes(b"1"));
        cache.insert("b", bytes(b"2"));
        cache.insert("c", bytes(b"3"));
        for _ in 0..1000 {
            assert!(cache.get("a").is_some());
            assert!(cache.get("b").is_some());
        }
        assert!(cache.order.len() <= 256, "order len {}", cache.order.len());
        // `c` was never touched, so inserting two more evicts `c` first.
        cache.insert("d", bytes(b"4"));
        cache.insert("e", bytes(b"5"));
        assert!(cache.get("c").is_none());
        assert!(cache.get("a").is_some());
        assert!(cache.get("b").is_some());
    }

    #[test]
    fn compiled_keeps_past_512_sources_hot_and_leaves_errors_to_text_mode() {
        let hot = "return 42 -- hot_cache_test";
        let first = compiled(hot).unwrap();
        for i in 0..600 {
            let src = format!("return {i} -- cache_pressure_test");
            assert!(compiled(&src).is_some());
        }
        let second = compiled(hot).unwrap();
        assert!(
            Rc::ptr_eq(&first, &second),
            "hot entry should survive 600 distinct sources without a cache wipe"
        );
        assert!(compiled("return (").is_none());

        // Raw bytecode disguised as source text must never be accepted.
        let lua = Lua::new();
        let raw_bytecode = String::from_utf8_lossy(&first);
        assert!(
            text(&lua, &raw_bytecode, "untrusted")
                .eval::<Value>()
                .is_err()
        );
    }
}
