//! Real shared list, synthetic consumers. The deterministic rows stay in the
//! Luau module. The only persistent consumer state is the selected thread.
use {
    crate::review_controller::{self, Policy},
    moonframe_core::{CaptureError, CaptureGrant, Data, Node, Workspace},
    moonframe_providers::window_agent::WindowAgent,
    serde_json::json,
    std::{
        fs,
        io::{BufRead, BufReader, Write},
        os::unix::net::UnixStream,
        path::Path,
        thread,
        time::Instant,
    },
    tempfile::TempDir,
};

pub const FILE: &str = "components/conversation-list.luau";
const SOURCE: &str = include_str!("../../../../app/components/conversation-list.luau");
const GRANTS: [CaptureGrant<'static>; 4] = [
    CaptureGrant {
        owner: "first",
        inputs: &[],
    },
    CaptureGrant {
        owner: "second",
        inputs: &[],
    },
    CaptureGrant {
        owner: "third",
        inputs: &[],
    },
    CaptureGrant {
        owner: "fourth",
        inputs: &[],
    },
];
const ONE: Policy = Policy {
    file: FILE,
    source: SOURCE,
    name: "conversation-list",
    from: "Draft: ",
    to: "Unsent draft: ",
    inputs: &[GRANTS[0]],
    greeting: "scale",
    scope: "all drafts | ",
    unavailable: "capture unavailable",
    rejected: "tree mismatch",
    eligible: |_| Some(()),
    transform: |_, node, from, to| rewrite(node, from, to) == 1,
};
const FOUR: Policy = Policy {
    inputs: &GRANTS,
    ..ONE
};

fn rewrite(node: &mut Node, from: &str, to: &str) -> usize {
    let children = match node {
        Node::List(list) => &mut list.rows,
        Node::Stack(stack) => &mut stack.children,
        Node::Text(text) if text.text == format!("{from}Review") => {
            text.text = format!("{to}Review");
            return 1;
        },
        _ => return 0,
    };
    children
        .iter_mut()
        .map(|child| rewrite(child, from, to))
        .sum()
}

const OWNER: &str = r#"
local conversations = use "conversation-list"
local rows = {}
for n = 1, ROW_COUNT do
    rows[n] = { id = tostring(n), name = "PANE " .. n, preview = "Review",
        draft = n == 2, time = "11:25", online = n % 3 == 0, unread = n % 4 }
end
return mod {
    init = function(previous) return previous or {selected = "1"} end,
    update = function(state, msg)
        if type(msg) == "table" and msg.select then state.selected = msg.select end
    end,
    view = function(state)
        return ui.column { grow=true, scroll=SCROLL,
            conversations { LIST_ID action="inbox.open", conversations=rows, selected=state.selected },
        }
    end,
}
"#;

pub struct Case {
    layout: String,
    rows: usize,
    policy: &'static Policy,
}

impl Case {
    pub fn current() -> Self {
        let name = std::env::var("MF_REVIEW_SCALE").unwrap_or_else(|_| "dense-8-1".into());
        let mut parts = name.split('-');
        let layout = parts.next().unwrap().to_owned();
        assert!(matches!(layout.as_str(), "dense" | "virtual"));
        let rows = parts.next().unwrap().parse::<usize>().unwrap();
        assert!((4..=4096).contains(&rows));
        let policy = match parts.next().unwrap() {
            "1" => &ONE,
            "4" => &FOUR,
            _ => panic!("invalid consumer count"),
        };
        assert!(parts.next().is_none());
        Self {
            layout,
            rows,
            policy,
        }
    }

    pub fn project(&self) -> TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("components")).unwrap();
        for (file, source) in [
            (FILE, SOURCE),
            ("style.luau", include_str!("../../../../app/style.luau")),
            (
                "components/avatar.luau",
                include_str!("../../../../app/components/avatar.luau"),
            ),
            (
                "components/count-bubble.luau",
                include_str!("../../../../app/components/count-bubble.luau"),
            ),
        ] {
            fs::write(root.join(file), source).unwrap();
        }
        let mut mounts = String::new();
        let dense = self.layout == "dense";
        for grant in self.policy.inputs {
            let owner = grant.owner;
            let folder = root.join("mods").join(owner);
            fs::create_dir_all(&folder).unwrap();
            let code = OWNER
                .replace("PANE", owner)
                .replace("ROW_COUNT", &self.rows.to_string())
                .replace(
                    "SCROLL",
                    if dense {
                        "true"
                    } else {
                        "false"
                    },
                )
                .replace(
                    "LIST_ID",
                    if dense {
                        ""
                    } else {
                        "list_id=\"threads\","
                    },
                );
            fs::write(folder.join("main.luau"), code).unwrap();
            mounts.push_str(&format!("ui.mount \"{owner}\","));
        }
        let shell =
            format!("return mod {{view=function() return ui.row {{ grow=true, {mounts} }} end}}");
        fs::write(root.join("main.luau"), shell).unwrap();
        dir
    }

    pub fn connect(
        &self,
        root: &Path,
        output: impl Fn(String) + Send + 'static,
    ) -> (WindowAgent, UnixStream) {
        let (agent, terminal) =
            review_controller::attach(root.canonicalize().unwrap(), self.policy);
        let (host, driver) = UnixStream::pair().unwrap();
        let reader = BufReader::new(host.try_clone().unwrap());
        thread::spawn(move || terminal.serve(reader, host).unwrap());
        let responses = BufReader::new(driver.try_clone().unwrap());
        thread::spawn(move || {
            for line in responses.lines() {
                output(line.unwrap());
            }
        });
        (agent, driver)
    }

    pub fn check(&self, ws: &Workspace, selection: &str, prefix: &str) -> usize {
        assert!(ws.problems().is_empty(), "{:?}", ws.problems());
        let grants = self.policy.inputs;
        let first = grants[0];
        let revision = ws.component_revision(first.owner, first).unwrap();
        if grants.len() > 1 {
            assert!(matches!(
                ws.component_consumers(self.policy.name, first.owner, &revision, &grants[..1]),
                Err(CaptureError::Denied)
            ));
        }
        let peer = grants.last().unwrap().owner;
        let mut total = 0;
        for grant in grants {
            let slot = ws.slot(grant.owner).unwrap();
            let state = slot.state().unwrap().unwrap();
            let expected = if grant.owner == peer {
                selection
            } else {
                "1"
            };
            assert_eq!(state.get("selected").and_then(Data::as_str), Some(expected));
            let mut facts = Facts::default();
            inspect(slot.view().unwrap(), &mut facts);
            assert_eq!(facts.drafts, [format!("{prefix}Review")]);
            assert_eq!(facts.selected, [expected]);
            if self.layout == "dense" {
                assert_eq!(facts.count, self.rows)
            } else {
                let list = ws.list(grant.owner, "threads").unwrap();
                assert_eq!(list.count, self.rows);
                assert_eq!(facts.count, list.rows.len());
            }
            total += facts.count;
        }
        total
    }

    pub fn journey<W>(
        &self,
        w: &mut W,
        resources: (&Path, UnixStream),
        mut receive: impl FnMut(&mut W, usize) -> String,
        mut click: impl FnMut(&mut W, &str),
        mut reload: impl FnMut(&mut W),
        mut check: impl FnMut(&mut W, &str, &str) -> usize,
    ) {
        let (path, mut pipe) = resources;
        let before = fs::read_to_string(path).unwrap();
        let after = before.replace("\"Draft: \"", "\"Unsent draft: \"");
        let mut ask = |w: &mut W, command: &str, expected: &str, wakes| {
            let start = Instant::now();
            if !command.is_empty() {
                writeln!(pipe, "{command}").unwrap();
            }
            let answer = receive(w, wakes);
            let elapsed = start.elapsed();
            eprintln!(
                "scale_reply {}",
                json!({"command":command,"answer":answer,"elapsed_ns":elapsed.as_nanos()})
            );
            assert!(
                answer.starts_with(&format!("review {expected}")),
                "{answer}"
            );
        };
        let peer = self.policy.inputs.last().unwrap().owner;
        ask(w, "", "connected", 0);
        let initial = check(w, "1", ONE.from);
        ask(w, "preview", "ready 1 apply", 2);
        click(w, &format!("{peer} 3"));
        ask(w, "approve 1", "stale 1", 1);
        ask(w, "approve 1", "error wrong review id", 0);
        assert_eq!(fs::read_to_string(path).unwrap(), before);
        let retry = check(w, "3", ONE.from);
        ask(w, "preview", "ready 2 apply", 2);
        ask(w, "approve 2", "written 2", 1);
        assert_eq!(fs::read_to_string(path).unwrap(), after);
        reload(w);
        ask(w, "status", "loaded applied", 1);
        check(w, "3", ONE.to);
        click(w, &format!("{peer} 4"));
        let undo = check(w, "4", ONE.to);
        ask(w, "undo", "ready 3 undo", 2);
        ask(w, "approve 2", "error wrong review id", 0);
        assert_eq!(fs::read_to_string(path).unwrap(), after);
        ask(w, "approve 3", "written 3", 1);
        reload(w);
        ask(w, "status", "loaded original", 1);
        assert_eq!(fs::read_to_string(path).unwrap(), before);
        check(w, "4", ONE.from);
        pipe.shutdown(std::net::Shutdown::Write).unwrap();
        eprintln!(
            "scale_case {}",
            json!({"layout":self.layout,"rows":self.rows,"consumers":self.policy.inputs.len(),
            "materialized":[initial,retry,undo],"selected":["1","3","3","4","4"]})
        );
    }
}

#[derive(Default)]
struct Facts {
    count: usize,
    selected: Vec<String>,
    drafts: Vec<String>,
}

fn inspect(node: &Node, facts: &mut Facts) {
    match node {
        Node::Stack(stack) => {
            if let Some(action) = node.semantic_action() {
                assert_eq!(action.action, "inbox.open");
                facts.count += 1;
                if stack.selected {
                    facts.selected.push(action.id.clone());
                }
            }
            for child in &stack.children {
                inspect(child, facts);
            }
        },
        Node::List(list) => {
            for child in &list.rows {
                inspect(child, facts);
            }
        },
        Node::Text(text)
            if text
                .look
                .class
                .iter()
                .any(|name| name == "conversation-list-draft") =>
        {
            facts.drafts.push(text.text.clone());
        },
        _ => {},
    }
}
