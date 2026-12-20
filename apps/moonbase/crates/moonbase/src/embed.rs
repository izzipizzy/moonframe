//! Embedding Moonbase inside another Moonframe host app (for example, as an
//! activity-bar view in Moonmail).

use {
    moonframe::{Data, EmbeddedEntries as _, Entries, Handle, Moonframe, Native, RootPolicy},
    std::path::PathBuf,
};

/// Namespace registered for the embedded Moonbase entry.
pub const ENTRY_NAMESPACE: &str = "moonbase";

/// Entry id registered under [`ENTRY_NAMESPACE`].
pub const ENTRY_ID: &str = "app";

/// Full entry name to mount from Luau: `ui.mount "moonbase:app"`.
pub const ENTRY_NAME: &str = "moonbase:app";

/// Moonbase's self-contained Moonframe entry (`main.luau`, scoped `style.luau`,
/// private `components/`, and `provider/provider.toml`), compiled into the
/// library so any host binary ships it without extra files on disk.
#[derive(moonframe::rust_embed::RustEmbed)]
#[crate_path = "moonframe::rust_embed"]
#[folder = "embed"]
#[exclude = ".DS_Store"]
#[exclude = "*/.DS_Store"]
#[exclude = ".luaurc"]
pub struct EmbedFiles;

/// Configuration for [`install_with`] and [`install_into`].
#[derive(Clone, Debug, Default)]
pub struct EmbedOptions {
    vault: Option<PathBuf>,
    source_dir: Option<PathBuf>,
    root_dir: Option<PathBuf>,
}

impl EmbedOptions {
    pub fn new() -> Self {
        Self::default()
    }

    /// Opens `path` as the vault instead of the last opened or default vault.
    /// Useful for isolated demo modes, tests, or a vault stored beside a host
    /// app's own data directory.
    #[must_use]
    pub fn vault(mut self, path: impl Into<PathBuf>) -> Self {
        self.vault = Some(path.into());
        self
    }

    /// Loads the entry from an on-disk `embed/` directory instead of the
    /// compiled-in [`EmbedFiles`], so Luau edits hot-reload while developing
    /// Moonbase alongside a host app.
    #[must_use]
    pub fn source_dir(mut self, path: impl Into<PathBuf>) -> Self {
        self.source_dir = Some(path.into());
        self
    }

    /// Overrides the policy root directory registered for [`ENTRY_NAMESPACE`].
    #[must_use]
    pub fn root_dir(mut self, path: impl Into<PathBuf>) -> Self {
        self.root_dir = Some(path.into());
        self
    }

    fn effective_root(&self) -> PathBuf {
        self.root_dir
            .clone()
            .unwrap_or_else(|| std::env::temp_dir().join("moonbase-entries"))
    }
}

/// Native provider backing the embedded `moonbase:app` entry, delegating to
/// `moonframe_notes::native()`.
pub struct NotesProvider {
    inner: Box<dyn Native>,
    vault: Option<PathBuf>,
}

impl NotesProvider {
    /// Creates a provider using the default / last-opened vault, or `vault`
    /// when explicitly configured.
    pub fn new(vault: Option<PathBuf>) -> Self {
        Self {
            inner: moonframe_notes::native(),
            vault,
        }
    }
}

impl Native for NotesProvider {
    fn start(&mut self, host: &Handle) -> Result<(), String> {
        self.inner.start(host)?;
        if let Some(vault) = &self.vault {
            std::fs::create_dir_all(vault)
                .map_err(|error| format!("cannot create vault {}: {error}", vault.display()))?;
            let path = vault.display().to_string();
            self.inner
                .receive(host, ENTRY_NAME, Data::map([("open_vault", path.into())]));
        }
        Ok(())
    }

    fn tick(&mut self, host: &Handle) {
        self.inner.tick(host);
    }

    fn receive(&mut self, host: &Handle, from: &str, message: Data) {
        self.inner.receive(host, from, message);
    }
}

/// Registers the embedded Moonbase entry (`moonbase:app`) and its on-demand
/// native `notes` provider on `app`.
///
/// After calling `moonbase::install(app)`, mount the second brain anywhere in
/// your host app's Luau with `ui.mount "moonbase:app"`.
pub fn install(app: Moonframe) -> Moonframe {
    install_with(app, EmbedOptions::default())
}

/// Registers Moonbase on `app` with custom [`EmbedOptions`].
pub fn install_with(app: Moonframe, options: EmbedOptions) -> Moonframe {
    let root = options.effective_root();
    let vault = options.vault;
    let app = app.root(ENTRY_NAMESPACE, root, RootPolicy::default());
    let app = match options.source_dir {
        Some(dir) => app.entry(ENTRY_NAMESPACE, ENTRY_ID, dir),
        None => app.entry_embedded::<EmbedFiles>(ENTRY_NAMESPACE, ENTRY_ID),
    };
    app.native(ENTRY_NAME, move || NotesProvider::new(vault.clone()))
}

/// Registers the Moonbase entry on an existing [`Entries`] handle (for hosts
/// that add or remove entries dynamically at runtime). The host must still
/// register `.native(moonbase::ENTRY_NAME, ...)` before calling `run`.
pub fn install_into(entries: &Entries, options: &EmbedOptions) -> Result<(), String> {
    entries.add_root(
        ENTRY_NAMESPACE,
        options.effective_root(),
        RootPolicy::default(),
    )?;
    match &options.source_dir {
        Some(dir) => entries.add_entry(ENTRY_NAMESPACE, ENTRY_ID, dir),
        None => entries.add_entry_embedded::<EmbedFiles>(ENTRY_NAMESPACE, ENTRY_ID),
    }
}
