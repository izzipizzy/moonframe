//! Headless, fixed fixtures only. See plans/seven-4.md and scripts/explorer/portable_replay.py.
use {
    moonframe_core::{CaptureError, CaptureGrant, CapturePicker, Data, Input, Node, Workspace},
    std::{
        cell::RefCell,
        collections::BTreeMap,
        fs,
        io::{self, Read as _, Write as _},
        path::{Path, PathBuf},
        process::{Command, ExitCode, Stdio},
        rc::Rc,
    },
};

const OWNER: &str = "shell/command-palette#demo";
const GRANT: CaptureGrant<'static> = CaptureGrant {
    owner: OWNER,
    inputs: &[],
};
const SOURCES: &[(&str, &str)] = &[
    (
        "command-palette",
        include_str!("../../../app/components/command-palette.luau"),
    ),
    ("kbd", include_str!("../../../app/components/kbd.luau")),
    (
        "key-hints",
        include_str!("../../../app/components/key-hints.luau"),
    ),
];

// Only the origin has this parent. It resolves locale and theme into props.
// Opening the command would trigger an error if a probe escaped isolation.
const SHELL: &str = r#"
local palette = use "command-palette"
return mod {
    update = function(_, msg) error("unexpected delivery") end,
    view = function(_, app)
        return palette {
            id = "demo", open = true, look = "spotlight", width = WIDTH,
            prefix = if app.dark then "Dark" else "Light",
            placeholder = ui.t("prompt"),
            commands = {
                { id = "reload", action = "demo.choose", label = "Go A", disabled = true, disabled_reason = ui.t("reason") },
                { id = "theme", action = "demo.choose", label = "Go B" },
                { id = "private", label = "Unlisted" },
            },
        }
    end,
}
"#;

type Result<T> = std::result::Result<T, CaptureError>;

fn io_error(_: io::Error) -> CaptureError {
    CaptureError::Missing
}

// Local OS utility. No shell, file arguments, logging or environment configuration.
fn sha256(bytes: &[u8]) -> Result<[u8; 32]> {
    let mut child = Command::new("/usr/bin/openssl")
        .env_clear()
        .args(["dgst", "-sha256", "-binary"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(io_error)?;
    let write = child
        .stdin
        .take()
        .ok_or(CaptureError::Missing)
        .and_then(|mut pipe| pipe.write_all(bytes).map_err(io_error));
    let result = child.wait_with_output().map_err(io_error)?;
    write?;
    if !result.status.success() {
        return Err(CaptureError::Replay);
    }
    result.stdout.try_into().map_err(|_| CaptureError::Replay)
}

fn snapshot(root: &Path) -> Result<BTreeMap<String, PathBuf>> {
    let folder = root.join("components");
    fs::create_dir(&folder).map_err(io_error)?;
    let mut files = BTreeMap::new();
    for &(key, source) in SOURCES {
        let path = folder.join(format!("{key}.luau"));
        fs::write(&path, source).map_err(io_error)?;
        files.insert(key.to_owned(), path);
    }
    Ok(files)
}

struct Case {
    width: i32,
    dark: bool,
    locale: &'static str,
    enabled: bool,
}

impl Case {
    fn cursor(&self) -> &'static str {
        if self.enabled {
            "theme"
        } else {
            "reload"
        }
    }

    fn state(&self) -> Data {
        Data::map([
            ("query", Data::from("go")),
            ("highlighted", Data::Integer(1 + i64::from(self.enabled))),
            ("cursor", Data::from(self.cursor())),
            ("cursor_action", Data::from("demo.choose")),
        ])
    }

    fn labels(&self) -> (&'static str, &'static str) {
        if self.locale == "fr" {
            ("Rechercher", "Enregistrez les modifications")
        } else {
            ("Search", "Save changes first")
        }
    }

    fn props(&self) -> Data {
        let (prompt, reason) = self.labels();
        Data::map([
            ("id", Data::from("demo")),
            ("open", Data::Bool(true)),
            ("look", Data::from("spotlight")),
            ("width", Data::Integer(self.width.into())),
            (
                "prefix",
                Data::from(if self.dark {
                    "Dark"
                } else {
                    "Light"
                }),
            ),
            ("placeholder", Data::from(prompt)),
            (
                "commands",
                Data::List(vec![
                    Data::map([
                        ("id", Data::from("reload")),
                        ("action", Data::from("demo.choose")),
                        ("label", Data::from("Go A")),
                        ("disabled", Data::Bool(true)),
                        ("disabled_reason", Data::from(reason)),
                    ]),
                    Data::map([
                        ("id", Data::from("theme")),
                        ("action", Data::from("demo.choose")),
                        ("label", Data::from("Go B")),
                    ]),
                    Data::map([
                        ("id", Data::from("private")),
                        ("label", Data::from("Unlisted")),
                    ]),
                ]),
            ),
        ])
    }

    fn origin(&self, root: &Path) -> Result<Workspace> {
        fs::write(
            root.join("main.luau"),
            SHELL.replace("WIDTH", &self.width.to_string()),
        )
        .map_err(io_error)?;
        for (locale, messages) in [
            ("en-US", "prompt = Search\nreason = Save changes first\n"),
            (
                "fr",
                "prompt = Rechercher\nreason = Enregistrez les modifications\n",
            ),
        ] {
            let dir = root.join("locales").join(locale);
            fs::create_dir_all(&dir).map_err(io_error)?;
            fs::write(dir.join("palette.ftl"), messages).map_err(io_error)?;
        }
        let mut ws = Workspace::open(root, self.dark);
        ws.set_languages(&[self.locale]);
        if ws.locale() != self.locale {
            return Err(CaptureError::Replay);
        }
        ws.send(OWNER, OWNER, Input::message(&Data::from("query"), "go"));
        if self.enabled {
            ws.send(OWNER, OWNER, Data::map([("msg", Data::from("next"))]));
        }
        Ok(ws)
    }

    fn run(&self, receipt: Option<&str>) -> Result<String> {
        let dir = tempfile::tempdir().map_err(io_error)?;
        let approved = GRANT.portable_component(
            "command-palette",
            snapshot(dir.path())?,
            self.state(),
            self.props(),
            sha256,
        )?;
        if let Some(receipt) = receipt {
            dir.close().map_err(io_error)?;
            let draw = approved.replay(receipt)?;
            let Node::Overlay(overlay) = draw.view() else {
                return Err(CaptureError::Replay);
            };
            if !overlay.open || overlay.width != Some(self.width as f32) {
                return Err(CaptureError::Replay);
            }
            let input = query(&overlay.content).ok_or(CaptureError::Replay)?;
            let (prompt, reason) = self.labels();
            if !input.focus
                || input.value.as_deref() != Some("go")
                || input.placeholder.as_deref() != Some(prompt)
                || !shows(&overlay.content, reason)
                || !shows(
                    &overlay.content,
                    if self.dark {
                        "Dark"
                    } else {
                        "Light"
                    },
                )
                || shows(&overlay.content, "Unlisted")
            {
                return Err(CaptureError::Replay);
            }
            let submit = Input::message(input.submit.as_ref().ok_or(CaptureError::Replay)?, "go");
            if submit
                != Data::map([
                    ("msg", Data::from("run")),
                    ("action", Data::from("demo.choose")),
                    ("id", Data::from(self.cursor())),
                    ("value", Data::from("go")),
                ])
            {
                return Err(CaptureError::Replay);
            }
            let expected = [("parent", Data::map([("run", Data::from("theme"))]))];
            draw.check_sends(
                &submit,
                if self.enabled {
                    &expected
                } else {
                    &[]
                },
            )?;
            return Ok(format!(
                "{} {} {} sends={}",
                self.width,
                if self.dark {
                    "dark"
                } else {
                    "light"
                },
                self.locale,
                u8::from(self.enabled)
            ));
        }
        let mut ws = self.origin(dir.path())?;
        let picked = Rc::new(RefCell::new(None));
        let result = picked.clone();
        ws.arm_capture(CapturePicker::new(GRANT, move |capture| {
            *result.borrow_mut() = Some(capture)
        }));
        ws.finish_capture_pick(|_| Some(OWNER.to_owned()));
        let capture = picked.take().ok_or(CaptureError::Missing)??;
        let receipt = approved.receipt(&ws, &capture)?;
        drop(ws);
        dir.close().map_err(io_error)?;
        Ok(receipt)
    }
}

fn shows(node: &Node, value: &str) -> bool {
    match node {
        Node::Text(text) => text.text == value,
        Node::Stack(stack) => stack.children.iter().any(|child| shows(child, value)),
        _ => false,
    }
}

fn query(node: &Node) -> Option<&Input> {
    match node {
        Node::Input(input) if input.id.as_deref() == Some("query") => Some(input),
        Node::Stack(stack) => stack.children.iter().find_map(query),
        _ => None,
    }
}

fn run() -> Result<String> {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some("--trusted-fixture".as_ref()) {
        return Err(CaptureError::Denied);
    }
    let replay = match args.next().as_deref().and_then(|s| s.to_str()) {
        Some("capture") => false,
        Some("replay") => true,
        _ => return Err(CaptureError::Denied),
    };
    if args.next().is_some() {
        return Err(CaptureError::Denied);
    }
    let mut input = String::new();
    if replay {
        io::stdin()
            .take(4097)
            .read_to_string(&mut input)
            .map_err(|_| CaptureError::Unsupported)?;
        if input.len() > 4096 {
            return Err(CaptureError::Limit);
        }
    }
    let mut lines = input.split_terminator('\n');
    let mut output = String::new();
    for width in [360, 640] {
        for dark in [false, true] {
            for locale in ["en-US", "fr"] {
                for enabled in [false, true] {
                    let case = Case {
                        width,
                        dark,
                        locale,
                        enabled,
                    };
                    let receipt = if replay {
                        Some(lines.next().ok_or(CaptureError::Missing)?)
                    } else {
                        None
                    };
                    output.push_str(&case.run(receipt)?);
                    output.push('\n');
                }
            }
        }
    }
    if lines.next().is_some() {
        return Err(CaptureError::Unsupported);
    }
    Ok(output)
}

fn main() -> ExitCode {
    match run() {
        Ok(output) => {
            print!("{output}");
            ExitCode::SUCCESS
        },
        Err(error) => {
            eprintln!("{}", error.code());
            ExitCode::FAILURE
        },
    }
}

#[cfg(unix)]
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use {
        crate::{Case, GRANT, OWNER, sha256, snapshot},
        moonframe_core::{CaptureError, CaptureGrant, Data},
        std::fs,
    };

    fn example() -> Case {
        Case {
            width: 360,
            dark: false,
            locale: "fr",
            enabled: true,
        }
    }

    #[test]
    fn exact_live_draw_and_approved_inputs_are_required() {
        let case = example();
        let dir = tempfile::tempdir().unwrap();
        let files = snapshot(dir.path()).unwrap();
        let mut ws = case.origin(dir.path()).unwrap();
        let revision = ws.component_revision(OWNER, GRANT).unwrap();
        let capture = ws.capture_component(OWNER, &revision, GRANT).unwrap();
        let approve = |grant: CaptureGrant<'static>, state, props| {
            grant
                .portable_component("command-palette", files.clone(), state, props, sha256)
                .unwrap()
        };
        let baseline = approve(GRANT, case.state(), case.props());
        let receipt = baseline.receipt(&ws, &capture).unwrap();
        let other = CaptureGrant {
            owner: "shell/command-palette#other",
            inputs: &[],
        };
        let mut changed_props = case.props();
        if let Data::Map(props) = &mut changed_props {
            // Even an unused input that cannot change this view is pinned.
            props.insert("event".into(), Data::from("different"));
        }
        for wrong in [
            approve(other, case.state(), case.props()),
            approve(GRANT, Data::Nil, case.props()),
            approve(GRANT, case.state(), changed_props),
        ] {
            assert_eq!(wrong.receipt(&ws, &capture), Err(CaptureError::Denied));
            assert_eq!(wrong.replay(&receipt).err(), Some(CaptureError::Stale));
        }
        ws.send(OWNER, OWNER, Data::map([("msg", Data::from("previous"))]));
        assert_eq!(baseline.receipt(&ws, &capture), Err(CaptureError::Stale));
    }

    #[test]
    fn helper_changes_fail_before_evaluation_and_approved_bytes_survive_deletion() {
        let case = example();
        let dir = tempfile::tempdir().unwrap();
        let mut files = snapshot(dir.path()).unwrap();
        let ws = case.origin(dir.path()).unwrap();
        let revision = ws.component_revision(OWNER, GRANT).unwrap();
        let capture = ws.capture_component(OWNER, &revision, GRANT).unwrap();
        let approve = |files| {
            GRANT
                .portable_component("command-palette", files, case.state(), case.props(), sha256)
                .unwrap()
        };
        let initial = approve(files.clone());
        let receipt = initial.receipt(&ws, &capture).unwrap();
        let kbd = files.remove("kbd").unwrap();
        let missing = approve(files.clone());
        assert_eq!(
            missing.receipt(&ws, &capture),
            Err(CaptureError::Unsupported)
        );
        assert_eq!(missing.replay(&receipt).err(), Some(CaptureError::Stale));
        fs::write(&kbd, "error('would run before drawing')").unwrap();
        files.insert("kbd".into(), kbd);
        let changed = approve(files);
        assert_eq!(changed.receipt(&ws, &capture), Err(CaptureError::Stale));
        assert_eq!(changed.replay(&receipt).err(), Some(CaptureError::Stale));
        drop(ws);
        dir.close().unwrap();
        let draw = initial.replay(&receipt).unwrap();
        let msg = Data::map([("msg", Data::from("close"))]);
        assert_eq!(
            draw.check_sends(&msg, &[("parent", Data::from("unexpected"))]),
            Err(CaptureError::Replay)
        );
    }

    #[test]
    fn implicit_app_reads_cannot_be_omitted_from_a_reproduction() {
        let case = example();
        let dir = tempfile::tempdir().unwrap();
        let files = snapshot(dir.path()).unwrap();
        let path = &files["command-palette"];
        let text = fs::read_to_string(path).unwrap();
        let modified = text.replace(
            "local state: State = kept",
            "local state: State = kept\n        local _dark = app.dark",
        );
        assert_ne!(text, modified);
        fs::write(path, modified).unwrap();
        let ws = case.origin(dir.path()).unwrap();
        let revision = ws.component_revision(OWNER, GRANT).unwrap();
        let capture = ws.capture_component(OWNER, &revision, GRANT).unwrap();
        let approved = GRANT
            .portable_component("command-palette", files, case.state(), case.props(), sha256)
            .unwrap();
        assert_eq!(
            approved.receipt(&ws, &capture),
            Err(CaptureError::Unsupported)
        );
    }
}
