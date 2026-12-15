//! Freeze the input files before evaluating them. A recording names only
//! components actually used in the two VMs, never paths to load as code.
use {
    crate::{OWNERS, Result},
    moonframe_core::Workspace,
    serde_json::{Value, json},
    std::{collections::BTreeMap, fs, path::Path},
};

const SHELL: &str = r#"return mod {
    view = function() return ui.row { ui.mount "left", ui.mount "right" } end
}"#;

fn identity(bytes: &[u8]) -> String {
    let hash = bytes.iter().fold(0xcbf29ce484222325_u64, |acc, byte| {
        (acc ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
    });
    format!("fnv1a64-{hash:016x}")
}

pub(crate) struct Sources {
    dir: tempfile::TempDir,
    mounts: BTreeMap<String, String>,
    components: BTreeMap<String, String>,
}

impl Sources {
    pub(crate) fn prepare(root: &Path, manifest: Option<&Value>, full: bool) -> Result<Self> {
        let dir = tempfile::tempdir()?;
        let mut mounts = BTreeMap::new();
        fs::write(dir.path().join("main.luau"), SHELL)?;
        mounts.insert("shell".into(), identity(SHELL.as_bytes()));
        for owner in OWNERS {
            let source = include_str!("owner.luau")
                .replace("\r\n", "\n")
                .replace("TOPIC", owner);
            let folder = dir.path().join("mods").join(owner);
            fs::create_dir_all(&folder)?;
            fs::write(folder.join("main.luau"), &source)?;
            mounts.insert(owner.into(), identity(source.as_bytes()));
        }
        let folder = dir.path().join("components");
        fs::create_dir(&folder)?;
        let mut components = BTreeMap::new();
        let copy = |name: &str, components: &mut BTreeMap<String, String>| -> Result<()> {
            if name.is_empty()
                || name.len() > 64
                || !name.bytes().all(|b| {
                    b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_')
                })
            {
                return Err("invalid component name".into());
            }
            let file = format!("{name}.luau");
            // Hash and execute the same source even on a CRLF checkout.
            let source = fs::read_to_string(root.join(&file))?.replace("\r\n", "\n");
            fs::write(folder.join(file), &source)?;
            components.insert(name.to_owned(), identity(source.as_bytes()));
            Ok(())
        };
        if full {
            for entry in fs::read_dir(root)? {
                let path = entry?.path();
                if path.extension().is_some_and(|ext| ext == "luau") {
                    copy(
                        path.file_stem()
                            .and_then(|s| s.to_str())
                            .ok_or("bad name")?,
                        &mut components,
                    )?;
                }
            }
        }
        if let Some(recorded) = manifest {
            let expected = recorded["components"]
                .as_object()
                .ok_or("missing components")?;
            if expected.is_empty() || expected.len() > 32 || recorded["mounts"] != json!(mounts) {
                return Err("invalid component set or mount drift".into());
            }
            for (name, digest) in expected {
                if !full {
                    copy(name, &mut components)?;
                }
                if digest.as_str() != Some(components.get(name).ok_or("missing source")?) {
                    return Err(format!("source drift for {name}").into());
                }
            }
        }
        Ok(Self {
            dir,
            mounts,
            components,
        })
    }

    #[cfg(test)]
    pub(crate) fn enable_row_reuse(&self) -> Result<()> {
        for owner in OWNERS {
            let path = self.dir.path().join("mods").join(owner).join("main.luau");
            let source = fs::read_to_string(&path)?;
            let (before, after) = source.split_once("list_id =").ok_or("missing inbox list")?;
            fs::write(path, format!("{before}reuse_rows = true, list_id ={after}"))?;
        }
        Ok(())
    }

    pub(crate) fn open(&self) -> Workspace {
        Workspace::open_for_window(
            self.dir.path(),
            false,
            None,
            [("messaging".to_owned(), true)].into(),
        )
    }

    pub(crate) fn manifest(&self, ws: &Workspace) -> Result<Value> {
        let mut components = BTreeMap::new();
        let mut loaded = BTreeMap::new();
        for owner in OWNERS {
            let names = ws.slot(owner).ok_or("missing inbox")?.loaded_components()?;
            for name in &names {
                components.insert(
                    name.clone(),
                    self.components.get(name).ok_or("unknown component")?,
                );
            }
            loaded.insert(owner, names);
        }
        Ok(json!({"mounts":self.mounts,"components":components,"loaded":loaded}))
    }
}
