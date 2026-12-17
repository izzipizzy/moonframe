//! Only the private project watched by this example can be changed.
use {
    crate::edit::Spec,
    std::{fs, io, path::Path},
    tempfile::TempDir,
};

pub fn stage() -> io::Result<TempDir> {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/live-studio");
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let components = root.join("components");
    fs::create_dir(&components)?;
    fs::create_dir_all(root.join("providers/studio"))?;
    fs::write(
        root.join("providers/studio/provider.toml"),
        "kind = \"native\"\ninterval = 3600\n",
    )?;
    fs::copy(source.join("main.luau"), root.join("main.luau"))?;
    fs::write(
        root.join("style.luau"),
        include_str!("../../../../app/style.luau"),
    )?;
    for item in fs::read_dir(source.join("components"))? {
        let item = item?;
        if item.file_type()?.is_file() && item.path().extension().is_some_and(|ext| ext == "luau") {
            fs::copy(item.path(), components.join(item.file_name()))?;
        }
    }
    for name in ["file-line", "message-line"] {
        fs::write(
            components.join(format!("{name}.luau")),
            Spec::default().source(),
        )?;
    }
    Ok(dir)
}
