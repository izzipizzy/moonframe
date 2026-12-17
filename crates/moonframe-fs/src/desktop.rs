//! Desktop integration is optional. The application list lives on the
//! coordinator. A chooser response names a request and an index, never
//! an executable supplied by a mod.
use {
    crate::{Provider, ops::history::Identity, preview::open_default},
    moonframe_core::Data,
    serde_json::Value,
    std::{
        path::{Path, PathBuf},
        process::Command,
    },
};

/// System functions run on the listing, transfer or coordinator thread.
#[derive(Clone, Copy)]
pub struct FileServices {
    pub package: fn(&Path) -> bool,
    pub resolve: fn(&Path) -> Result<PathBuf, String>,
    pub applications: fn(&Path) -> Result<Vec<PathBuf>, String>,
    pub trash: fn(&Path) -> Result<PathBuf, String>,
}

#[derive(Default)]
pub(crate) struct Desktop {
    pub services: Option<FileServices>,
    generation: i64,
    choice: Option<(PathBuf, Identity, Vec<PathBuf>)>,
    pub reveal: Option<Data>,
}

impl Desktop {
    pub fn chooser(&self) -> Data {
        let Some((path, _, apps)) = &self.choice else {
            return Data::Nil;
        };
        Data::map([
            ("id", self.generation.into()),
            (
                "name",
                path.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
                    .into(),
            ),
            (
                "apps",
                Data::List(
                    apps.iter()
                        .map(|app| {
                            Data::map([
                                (
                                    "name",
                                    app.file_stem()
                                        .unwrap_or_default()
                                        .to_string_lossy()
                                        .into_owned()
                                        .into(),
                                ),
                                ("path", app.to_string_lossy().into_owned().into()),
                            ])
                        })
                        .collect(),
                ),
            ),
        ])
    }

    pub fn close(&mut self) {
        self.choice = None;
        self.reveal = None;
    }
}

impl Provider {
    pub(crate) fn desktop_message(&mut self, request: &Value) -> Result<bool, String> {
        let visible = request["path"]
            .as_str()
            .is_some_and(|p| self.visible_source(Path::new(p)));
        let desktop = &mut self.desktop;
        let services = desktop.services.ok_or("System file services unavailable")?;
        if let Some(id) = request["id"].as_i64() {
            if id != desktop.generation {
                return Ok(false);
            }
            let Some((file, identity, apps)) = desktop.choice.take() else {
                return Ok(false);
            };
            let Some(number) = request["index"].as_u64() else {
                return Ok(true);
            };
            let app = usize::try_from(number)
                .ok()
                .and_then(|i| i.checked_sub(1))
                .and_then(|i| apps.get(i))
                .ok_or("Invalid application choice")?;
            if Identity::read(&file) != Some(identity) {
                return Err("The file changed while Open With was open".into());
            }
            let output = Command::new("/usr/bin/open")
                .arg("-a")
                .arg(app)
                .arg("--")
                .arg(file)
                .output()
                .map_err(|e| e.to_string())?;
            if !output.status.success() {
                return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
            }
            return Ok(true);
        }
        let source = request["path"]
            .as_str()
            .map(Path::new)
            .ok_or("Missing path")?;
        if !visible {
            return Err("The selected folder changed".into());
        }
        desktop.close();
        desktop.generation += 1;
        let target = (services.resolve)(source)?;
        match request["action"].as_str() {
            Some("choose") => {
                let identity = Identity::read(&target).ok_or("Cannot verify selected file")?;
                let apps = (services.applications)(&target)?;
                if apps.is_empty() {
                    return Err("No applications found for this item".into());
                }
                desktop.choice = Some((target, identity, apps));
            },
            Some("original") if source == target => {
                return Err("This item is not an alias or symbolic link".into());
            },
            Some("original") | Some("open")
                if request["action"] == "original"
                    || (target.is_dir() && !(services.package)(&target)) =>
            {
                desktop.reveal = Some(Data::map([
                    ("id", desktop.generation.into()),
                    ("source", source.to_string_lossy().into_owned().into()),
                    ("path", target.to_string_lossy().into_owned().into()),
                    ("select", (request["action"] == "original").into()),
                ]));
            },
            Some("open") => open_default(&target)?,
            _ => return Err("Unknown file action".into()),
        }
        Ok(true)
    }
}
