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
        collections::HashMap,
        rc::Rc,
        sync::Arc,
        time::{Duration, Instant},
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
    open_with_log(name, meter, library, memory, Some(name))
}

/// Replay runs the same sandbox without a channel for logging private data.
pub(crate) fn open_with_log(
    name: &str,
    meter: &Meter,
    library: &Library,
    memory: usize,
    log_name: Option<&str>,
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
    if log_name.is_none() {
        globals.raw_set("warn", Value::Nil)?;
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

    // Give element constructors the native checks for ordinary tables.
    // Only the trusted prelude gets them. Mods see the proxy-aware library.
    let raw_type = globals.get::<mlua::Function>("type")?;
    let table = globals.get::<mlua::Table>("table")?;
    let raw_isfrozen = table.get::<mlua::Function>("isfrozen")?;
    let raw_clone = table.get::<mlua::Function>("clone")?;
    crate::data::proxy::install(&lua, memory)?;

    let (ui, define, style, component, send): (Value, Value, Value, Value, Value) =
        text(&lua, PRELUDE, "prelude").call((
            caller_line(&lua, name)?,
            raw_type,
            raw_isfrozen,
            raw_clone,
            record_guard(&lua, name)?,
            crate::WidthDecision::recorder(&lua)?,
        ))?;
    globals.raw_set("ui", ui)?;
    globals.raw_set("mod", define)?;
    globals.raw_set("style", style)?;
    globals.raw_set("component", component)?;
    globals.raw_set("send", send)?;
    library.install(&lua)?;
    let log = if let Some(log_name) = log_name {
        logger(&lua, log_name)?
    } else {
        lua.create_function(|_, ()| Ok(()))?
    };
    globals.raw_set("log", log)?;
    meter.reset();
    lua.sandbox(true)?;
    Ok(lua)
}

fn logger(lua: &Lua, name: &str) -> mlua::Result<mlua::Function> {
    let prefix = format!("[{name}]");
    lua.create_function(move |_, values: Variadic<Value>| {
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
    })
}

// Keep the evidence out of mutable Luau fields. A handmade declaration
// or a clone cannot supply its own line. Weak keys let the VM collect a
// discarded declaration. Only explicit opt-ins carry a named boolean and
// its original target. Never retain a callback or an arbitrary state table.
const GUARDS: &str = "moonframe.availability_lines";

fn record_guard(lua: &Lua, name: &str) -> mlua::Result<mlua::Function> {
    let chunk = format!("={name}");
    type Guard = (mlua::Table, Value, Option<mlua::Table>);
    lua.create_function(move |lua, (declaration, guard, input): Guard| {
        let Value::Function(function) = guard else {
            return Ok(());
        };
        let info = function.info();
        let Some(line) = info.line_defined.filter(|&line| line > 0) else {
            return Ok(());
        };
        if info.source.as_deref() != Some(chunk.as_str()) {
            return Ok(());
        }
        let sites = match lua.named_registry_value::<Option<mlua::Table>>(GUARDS)? {
            Some(sites) => sites,
            None => {
                let sites = lua.create_table()?;
                let meta = lua.create_table()?;
                meta.raw_set("__mode", "k")?;
                sites.set_metatable(Some(meta))?;
                lua.set_named_registry_value(GUARDS, &sites)?;
                sites
            },
        };
        if let Some(input) = input {
            input.raw_set("line", line)?;
            sites.raw_set(declaration, input)
        } else {
            sites.raw_set(declaration, line)
        }
    })
}

pub(crate) fn guard_site(value: &Value) -> Option<Value> {
    let Value::Table(declaration) = value else {
        return None;
    };
    let lua = declaration.weak_lua().try_upgrade()?;
    let sites = lua.named_registry_value::<mlua::Table>(GUARDS).ok()?;
    sites.raw_get(declaration).ok()
}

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

/// Sources whose bytecode is kept; past it, the cache starts over.
pub(crate) const MAX_COMPILED: usize = 512;

type BytecodeCache = HashMap<Rc<str>, Arc<[u8]>>;

thread_local! {
    /// Bytecode by the source text it was compiled from, with [`compiler`]:
    /// every state compiles the prelude, and every instance of a mod its
    /// file, so a tab switch would compile both again.
    static COMPILED: RefCell<BytecodeCache> = RefCell::new(HashMap::new());
    static COMPILE_TIME: Cell<Duration> = const { Cell::new(Duration::ZERO) };
}

/// Time spent compiling cache misses on this thread, not running chunks.
pub(crate) fn compile_time() -> Duration {
    COMPILE_TIME.get()
}

/// Only this module can pair compiler output with its exact source.
/// Catalogue workers move bytecode between caches, never a Lua state.
pub(crate) struct CachedChunk<'a> {
    source: &'a str,
    bytecode: Arc<[u8]>,
}

impl<'a> CachedChunk<'a> {
    pub(crate) fn get(source: &'a str) -> Option<Self> {
        COMPILED.with_borrow(|cache| {
            Some(Self {
                source,
                bytecode: cache.get(source)?.clone(),
            })
        })
    }

    pub(crate) fn install(self) {
        COMPILED.with_borrow_mut(|cache| {
            if !cache.contains_key(self.source) {
                remember(cache, self.source.into(), self.bytecode);
            }
        });
    }
}

fn remember(cache: &mut BytecodeCache, source: Rc<str>, bytecode: Arc<[u8]>) {
    if cache.len() >= MAX_COMPILED {
        cache.clear();
    }
    cache.insert(source, bytecode);
}

/// Live instances and captures retain the same source allocation as the
/// cache key, even when a later load clears the cache.
struct Compiled {
    source: Rc<str>,
    bytecode: Arc<[u8]>,
}

fn compiled(source: &str) -> Option<Compiled> {
    COMPILED.with_borrow_mut(|cache| {
        if let Some((source, bytecode)) = cache.get_key_value(source) {
            return Some(Compiled {
                source: source.clone(),
                bytecode: bytecode.clone(),
            });
        }
        let started = Instant::now();
        let result = compiler().compile(source);
        COMPILE_TIME.set(compile_time() + started.elapsed());
        let bytecode: Arc<[u8]> = result.ok()?.into();
        let source: Rc<str> = source.into();
        remember(cache, source.clone(), bytecode.clone());
        Some(Compiled { source, bytecode })
    })
}

/// A watcher can seed a fresh worker from code compiled at registration.
/// Keep the exact source and compiler output together, sharing allocations.
/// Changed text cannot hit these keys. Never carry a Lua value across threads.
#[derive(Clone, Default)]
pub(crate) struct PreviewCache(Arc<HashMap<Arc<str>, Arc<[u8]>>>);

impl PreviewCache {
    pub(crate) fn capture<'a>(sources: impl Iterator<Item = &'a Arc<str>>) -> Self {
        COMPILED.with_borrow(|cache| {
            let entries = sources
                .filter_map(|source| Some((source.clone(), cache.get(source.as_ref())?.clone())))
                .collect();
            Self(Arc::new(entries))
        })
    }

    pub(crate) fn install(&self) {
        for (source, bytecode) in self.0.iter() {
            CachedChunk {
                source,
                bytecode: bytecode.clone(),
            }
            .install();
        }
    }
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
    text_with_source(lua, source, name).0
}

pub(crate) fn text_with_source<'a>(lua: &Lua, source: &'a str, name: &str) -> (Chunk<'a>, Rc<str>) {
    let (chunk, source) = match compiled(source) {
        Some(compiled) => (
            lua.load(compiled.bytecode.to_vec())
                .set_mode(ChunkMode::Binary),
            compiled.source,
        ),
        None => (lua.load(source).set_mode(ChunkMode::Text), source.into()),
    };
    (chunk.set_name(format!("={name}")), source)
}

#[cfg(test)]
mod tests {
    use crate::{
        Data,
        component::Library,
        data::{SharedData, proxy::DataProxy},
        vm::{self, Meter},
    };

    #[test]
    fn constructors_preserve_identity_and_source_lines_without_mutating_readonly_props()
    -> mlua::Result<()> {
        let lua = vm::open("props", &Meter::default(), &Library::default(), vm::MEMORY)?;
        let props = DataProxy::new(
            &lua,
            SharedData::new(Data::map([("text", Data::from("proxy"))])),
        )?;
        let source = r#"local proxy = ...
local plain = { "plain" }
local first = ui.text(plain)
local frozen = table.freeze({ "frozen" })
local second = ui.text(frozen)
local third = ui.text(proxy)
assert(first == plain and first.text == "plain" and first.__line == 3)
assert(second ~= frozen and second.text == "frozen" and second.__line == 5)
assert(frozen[1] == "frozen" and frozen.type == nil and frozen.__line == nil)
assert(third ~= proxy and third.text == "proxy" and third.__line == 6)
assert(type(proxy) == "table" and table.isfrozen(proxy))
local kind, freeze = type, table.freeze
assert(kind(nil) == "nil" and kind(false, proxy) == "boolean")
assert(kind(proxy, plain) == "table" and freeze(proxy, plain) == proxy)
assert(select('#', freeze(proxy, plain)) == 1)
assert(not table.isfrozen(plain) and freeze(plain) == plain and table.isfrozen(plain))
assert(not pcall(freeze, plain) and not pcall(freeze, nil) and not pcall(freeze))
assert(not pcall(kind) and not pcall(function() proxy.text = "changed" end))
assert(proxy.type == nil and proxy.__line == nil)
assert(ui.spacer().type == "spacer" and ui.text("label").text == "label")
assert(not pcall(ui.row, "no primary") and not pcall(ui.text, 42))
assert(__caller_line == nil and raw_type == nil and raw_isfrozen == nil and raw_clone == nil)
"#;
        vm::text(&lua, source, "props").call(props)
    }

    #[test]
    fn discarded_disabled_guards_leave_no_registry_entries() -> mlua::Result<()> {
        let lua = vm::open(
            "actions",
            &Meter::default(),
            &Library::default(),
            vm::MEMORY,
        )?;
        let source = r#"local pick = ui.declare_action {
            action = "pick", id = "one", effects = { "send" },
            available = function() return false, "unavailable" end,
        }
        return pick.row({}, ui.row {}).declaration"#;
        let declaration = vm::text(&lua, source, "actions").eval::<mlua::Value>()?;
        lua.gc_collect()?;
        assert_eq!(vm::guard_site(&declaration), Some(mlua::Value::Integer(3)));
        drop(declaration);
        lua.gc_collect()?;
        let sites = lua.named_registry_value::<mlua::Table>(vm::GUARDS)?;
        assert!(sites.is_empty());

        let opted = source
            .replace("effects =", "guard_input = \"pinned\", effects =")
            .replace("pick.row({},", "pick.row(true,");
        let declaration = vm::text(&lua, &opted, "actions").eval::<mlua::Value>()?;
        lua.gc_collect()?;
        assert!(matches!(
            vm::guard_site(&declaration),
            Some(mlua::Value::Table(_))
        ));
        drop(declaration);
        lua.gc_collect()?;
        assert!(sites.is_empty());
        Ok(())
    }

    #[test]
    fn named_click_leaves_shared_controls_alone_and_rejects_conflicts() -> mlua::Result<()> {
        let lua = vm::open(
            "actions",
            &Meter::default(),
            &Library::default(),
            vm::MEMORY,
        )?;
        let source = r#"local shared = table.freeze(ui.button { "Save" })
local first = ui.action("doc.save", "one", shared)
local second = ui.action("doc.save", "two", shared)
assert(first.__line == 1 and first.label == "Save" and first.msg == first.semantic)
assert(first.msg.id == "one" and second.msg.id == "two" and shared.msg == nil)
assert(not pcall(function() first.msg.id = "three" end))
for _, key in { "msg", "semantic", "to", "command", "browser", "window", "copy" } do
    assert(not pcall(ui.action, "doc.save", "id", ui.button { [key] = false }))
end
assert(not pcall(ui.action, "doc.save", "id", ui.text("Save")))
assert(not pcall(ui.action, "doc.save", 42, shared))
"#;
        vm::text(&lua, source, "actions").call(())
    }
}
