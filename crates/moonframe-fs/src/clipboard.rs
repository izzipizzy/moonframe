//! Optional host clipboard, used on the filesystem coordinator. File URLs
//! never enter a provider snapshot. A paste goes straight to the job queue.
use {
    crate::{Provider, workers::Transfer},
    serde_json::Value,
    std::path::{Path, PathBuf},
};

/// The host supplies native file URL support. Reads return a change count
/// paired with the exact files represented by that pasteboard generation.
pub trait FileClipboard: Send {
    fn write(&self, paths: &[PathBuf], as_text: bool) -> Result<(), String>;
    fn read(&self) -> Result<(isize, Vec<PathBuf>), String>;
}

#[derive(Default)]
pub(crate) struct Exchange {
    pub(crate) owner: Option<String>,
    pub(crate) board: Option<Box<dyn FileClipboard>>,
    moved: Option<isize>,
}

impl Provider {
    pub(crate) fn clipboard_message(
        &mut self,
        from: &str,
        request: &Value,
    ) -> Result<bool, String> {
        if self.exchange.owner.as_deref() != Some(from) {
            return Err("File clipboard access is not enabled for this module".into());
        }
        let board = self
            .exchange
            .board
            .as_ref()
            .ok_or("No system file clipboard")?;
        let operation = request["action"]
            .as_str()
            .ok_or("Missing clipboard action")?;
        match operation {
            "copy" | "pathnames" => {
                let paths = request["paths"].as_array().ok_or("Select files to copy")?;
                if paths.is_empty() {
                    return Err("Select files to copy".into());
                }
                let paths = paths
                    .iter()
                    .map(|item| {
                        let path = item.as_str().map(Path::new).ok_or("Invalid file path")?;
                        if !path.is_absolute() || path.parent() != Some(&self.active) {
                            return Err("Selection changed before copying".to_owned());
                        }
                        std::fs::symlink_metadata(path)
                            .map_err(|e| format!("{}: {e}", path.display()))?;
                        Ok(path.to_owned())
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                board.write(&paths, operation == "pathnames")?;
            },
            "paste" | "move" => {
                if request["destination"].as_str().map(Path::new) != Some(&self.active) {
                    return Err("Destination changed before pasting".into());
                }
                let (generation, paths) = board.read()?;
                if self.exchange.moved == Some(generation) {
                    return Err(
                        "A move was already requested. Copy the files again to paste.".into(),
                    );
                }
                if paths.is_empty() {
                    return Ok(false);
                }
                let dest = self.active.clone();
                if operation == "move" {
                    self.enqueue(Transfer::Move(paths, dest, None))?;
                    // Never move a replacement subsequently created at an old path.
                    self.exchange.moved = Some(generation);
                } else {
                    self.enqueue(Transfer::Copy(paths, dest))?;
                }
                return Ok(true);
            },
            _ => return Err("Unknown file clipboard action".into()),
        }
        Ok(false)
    }
}
