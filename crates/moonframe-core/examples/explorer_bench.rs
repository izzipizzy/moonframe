//! Time the built-in tree independently of directory I/O and GPU presentation.
//! cargo run --release -p moonframe-core --example explorer_bench
use {
    moonframe_core::{Data, ListWindow, Workspace},
    std::{
        env, fs,
        path::{Path, PathBuf},
        time::Instant,
    },
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app = env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app"));
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fs::create_dir_all(root.join("mods/explorer"))?;
    fs::create_dir_all(root.join("components"))?;
    for file in ["mods/explorer/main.luau", "components/file-icon.luau"] {
        fs::copy(app.join(file), root.join(file))?;
    }
    fs::write(
        root.join("main.luau"),
        r#"return mod { view = function() return ui.mount "explorer" end }"#,
    )?;
    for count in [500, 2000] {
        let mut ws = Workspace::open(root, false);
        let files = Data::List(
            (0..count)
                .map(|i| {
                    Data::map([
                        ("name", Data::String(format!("file{i}.rs"))),
                        ("dir", Data::Bool(false)),
                        ("ignored", Data::Bool(false)),
                        ("size", Data::Integer(1250)),
                    ])
                })
                .collect(),
        );
        ws.set_host(
            "files",
            Data::map([
                ("dirs", Data::map([("", files)])),
                ("path", Data::from("/project")),
                ("root", Data::from("project")),
                ("available", Data::Bool(true)),
            ]),
        );
        for scroll in [false, true] {
            let mut samples = Vec::new();
            for i in 0..110 {
                let start = Instant::now();
                if scroll {
                    ws.set_list_window("explorer", "tree", ListWindow {
                        start: (i * 32) % (count - 64),
                        len: 64,
                    });
                } else {
                    // Force a full view evaluation without launching an editor.
                    ws.send("explorer", "explorer", Data::Nil);
                }
                let elapsed = start.elapsed();
                if i >= 10 {
                    samples.push(elapsed);
                }
            }
            if !ws.problems().is_empty() {
                return Err(format!("{:?}", ws.problems()).into());
            }
            samples.sort_unstable();
            let label = if scroll {
                "scroll"
            } else {
                "evaluate"
            };
            println!(
                "{count} rows {label} median {:?} p95 {:?}",
                samples[50], samples[94]
            );
        }
    }
    Ok(())
}
