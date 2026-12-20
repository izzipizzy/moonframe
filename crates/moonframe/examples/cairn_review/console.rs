use {
    crate::review_controller as controller,
    moonframe_core::{CaptureGrant, Data, Node},
    moonframe_providers::window_agent::WindowAgent,
    std::{fs, io, path::PathBuf},
    tempfile::TempDir,
};

pub const FILE: &str = "components/command-palette.luau";
const SOURCE: &str = include_str!("../../../../app/components/command-palette.luau");
const NAME: &str = "command-palette";
const CHILD: &str = "palette/command-palette#main";
const OLD: &str = "No matching commands";
const NEW: &str = "No commands found";
const INPUTS: [CaptureGrant<'static>; 2] = [
    CaptureGrant {
        owner: "palette",
        inputs: &["acp"],
    },
    CaptureGrant {
        owner: CHILD,
        inputs: &["looks"],
    },
];

pub fn project() -> io::Result<TempDir> {
    let dir = tempfile::tempdir()?;
    fs::create_dir_all(dir.path().join("mods/palette"))?;
    fs::create_dir(dir.path().join("components"))?;
    for (file, text) in [
        ("main.luau", include_str!("main.luau")),
        (
            "style.luau",
            include_str!("../../../../examples/cairn/style.luau"),
        ),
        (
            "mods/palette/main.luau",
            include_str!("../../../../examples/cairn/mods/palette/main.luau"),
        ),
        (FILE, SOURCE),
    ] {
        fs::write(dir.path().join(file), text)?;
    }
    macro_rules! parts {
        ($($part:literal),+) => {$(fs::write(dir.path().join(concat!("components/",$part,".luau")),
            include_str!(concat!("../../../../app/components/",$part,".luau")))?;)+};
    }
    parts!(
        "icon-button",
        "kbd",
        "key-hints",
        "nav-buttons",
        "status-bar",
        "tabs",
        "title-bar"
    );
    Ok(dir)
}

fn replace(node: &mut Node, from: &str, to: &str) -> usize {
    match node {
        Node::Overlay(layer) => replace(&mut layer.content, from, to),
        Node::Stack(stack) => stack
            .children
            .iter_mut()
            .map(|n| replace(n, from, to))
            .sum(),
        Node::Text(t) if t.text == from => {
            t.text = to.into();
            1
        },
        _ => 0,
    }
}

pub fn attach(root: PathBuf) -> (WindowAgent, controller::Console) {
    controller::attach(root, &controller::Policy {
        file: FILE,
        source: SOURCE,
        name: NAME,
        from: OLD,
        to: NEW,
        inputs: &INPUTS,
        greeting: "disposable Cairn | open Commands, type zzq, then enter preview",
        scope: "",
        unavailable: "open the palette with a nonmatching query or wait for reload",
        rejected: "no eligible empty label",
        eligible: |ws| {
            let open = ws.slot("palette")?.state()?.ok()?;
            (open.get("open") == Some(&Data::from(true))).then_some(())
        },
        transform: |index, old, from, to| index == 0 || replace(old, from, to) == 1,
    })
}
