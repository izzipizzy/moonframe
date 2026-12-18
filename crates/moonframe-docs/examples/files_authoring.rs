//! Matched Files projects for fresh authors and separate mechanical controls.
#[path = "files_authoring/behavior.rs"]
mod behavior;

use {
    crate::behavior::{Mode, Trial},
    serde_json::{Value, json},
    std::{env, fs, path::Path, process::ExitCode},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const PIN: &str = "ed2b3f440b322996361c68288cad52667211eb6e";
const TASK: &str = include_str!("../../../scripts/explorer/authoring/task.md");
const START: &str = include_str!("../../../scripts/explorer/authoring/starter.luau");
const FILE: &str = "mods/explorer/main.luau";
const SUPPORT: &[(&str, &str)] = &[
    (".luaurc", include_str!("../../../app/.luaurc")),
    (
        "main.luau",
        r#"return mod {
    view = function()
        return ui.mount { "explorer", id = "files", props = { framed = true, id = "files" } }
    end,
}
"#,
    ),
    ("style.luau", include_str!("../../../app/style.luau")),
    (
        "components/file-icon.luau",
        include_str!("../../../app/components/file-icon.luau"),
    ),
];

#[derive(Clone, Copy)]
enum Arm {
    Ordinary,
    Declarative,
}

impl Arm {
    fn parse(name: &str) -> Result<Self> {
        match name {
            "ordinary" => Ok(Self::Ordinary),
            "declarative" => Ok(Self::Declarative),
            _ => Err("expected ordinary or declarative".into()),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Ordinary => "ordinary",
            Self::Declarative => "declarative",
        }
    }

    fn starter(self) -> String {
        match self {
            Self::Ordinary => START.to_owned(),
            // Fill a blank line so the real ui calls keep their line numbers.
            Self::Declarative => START
                .replace("\n\nlocal function line(", "\nlocal sizeColumn = table.freeze({ minWidth = 0, format = sizeLabel })\nlocal function line(")
                .replace(">= 0 and entry.size then sizeLabel(", ">= sizeColumn.minWidth and entry.size then sizeColumn.format("),
        }
    }

    // Mechanical edits stay outside the directory handed to an author.
    fn control(self, threshold: u32) -> String {
        let key = match self {
            Self::Ordinary => "(state.paneWidth or 0) >= ",
            Self::Declarative => "minWidth = ",
        };
        self.starter()
            .replace(&format!("{key}0"), &format!("{key}{threshold}"))
    }
}

fn populate(dir: &Path, source: &str) -> Result<()> {
    fs::create_dir_all(dir.join("mods/explorer"))?;
    fs::create_dir(dir.join("components"))?;
    for (file, text) in SUPPORT {
        fs::write(dir.join(file), text)?;
    }
    fs::write(dir.join(FILE), source)?;
    Ok(())
}

fn prepare(arm: Arm, dir: &Path) -> Result<Value> {
    fs::create_dir(dir)?;
    populate(dir, &arm.starter())?;
    fs::write(dir.join("TASK.md"), TASK)?;
    fs::write(dir.join(".arm"), arm.name())?;
    Ok(json!({"task":"TASK.md","directory":dir}))
}

// Never run a submitted project in place. Only the submitted component
// enters the private workspace, with known dependencies and no provider.
fn submitted(dir: &Path) -> Result<(Arm, String)> {
    let arm = Arm::parse(&fs::read_to_string(dir.join(".arm"))?)?;
    for (file, text) in SUPPORT {
        if fs::read_to_string(dir.join(file))? != *text {
            return Err(format!("unexpected support edit: {file}").into());
        }
    }
    let path = dir.join(FILE);
    let meta = path.symlink_metadata()?;
    if !meta.is_file() || meta.len() > moonframe_core::MAX_SOURCE as u64 {
        return Err("expected a regular component within the source limit".into());
    }
    Ok((arm, fs::read_to_string(path)?))
}

// Minimal contiguous replacement after removing the common byte prefix
// and suffix. This is not an editor keystroke or tokenizer measurement.
fn edits(before: &str, after: &str) -> Value {
    let prefix = before
        .bytes()
        .zip(after.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    let suffix = before.as_bytes()[prefix..]
        .iter()
        .rev()
        .zip(after.as_bytes()[prefix..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    json!({"starter_bytes":before.len(),"candidate_bytes":after.len(),
        "replaced_bytes":before.len()-prefix-suffix,"inserted_bytes":after.len()-prefix-suffix})
}

fn check(dir: &Path) -> Result<Value> {
    let (arm, source) = submitted(dir)?;
    let starter = arm.starter();
    // Compare what the user can operate and read. A valid solution may
    // move code, so its source locations need not match the control.
    let reference = Trial::run(&starter, &arm.control(240), Mode::Edited)?;
    let mut result = json!({"version":1,"kind":"candidate_check","arm":arm.name(),
        "explorer_revision":PIN,"source":edits(&starter,&source),
        "explanation_submitted":dir.join("EXPLANATION.md").is_file(),"human_review":null});
    let trial = Trial::run(&starter, &source, Mode::Edited).and_then(|trial| {
        trial.same_views(&reference)?;
        Ok(trial)
    });
    match trial {
        Ok(trial) => {
            result["behavior"] = json!("pass");
            result["observations"] = trial.observations;
            result["timing"] = trial.timing;
        },
        Err(error) => {
            result["behavior"] = json!("fail");
            result["diagnostic"] = json!(error.to_string());
        },
    }
    Ok(result)
}

fn controls(pairs: usize) -> Result<Value> {
    if !(1..=1000).contains(&pairs) {
        return Err("pairs must be in 1..=1000".into());
    }
    let arms = [Arm::Ordinary, Arm::Declarative];
    let mut programs = json!({});
    let mut initial = None;
    for arm in arms {
        let starter = arm.starter();
        let control = arm.control(240);
        let trial = Trial::run(&starter, &starter, Mode::Original)?;
        if let Some(first) = &initial {
            trial.equivalent(first)?;
        }
        let mut rejected = vec![];
        for limit in [0, 239, 241] {
            let Err(error) = Trial::run(&starter, &arm.control(limit), Mode::Edited) else {
                return Err(format!("negative control {limit} unexpectedly passed").into());
            };
            if !error.to_string().contains("expected size visibility") {
                return Err(error);
            }
            rejected.push(json!({"threshold":limit,"diagnostic":error.to_string()}));
        }
        programs[arm.name()] =
            json!({"source":edits(&starter,&control),"negative_controls":rejected});
        initial = Some(trial);
    }
    let mut samples = vec![];
    let mut accepted = None;
    for i in 0..pairs + 2 {
        let mut order = arms;
        if i % 2 != 0 {
            order.reverse();
        }
        let mut pair = vec![];
        for arm in order {
            let trial = Trial::run(&arm.starter(), &arm.control(240), Mode::Edited)?;
            if let Some(first) = &accepted {
                trial.equivalent(first)?;
            }
            pair.push(json!({"arm":arm.name(),"timing":trial.timing}));
            accepted = Some(trial);
        }
        if i >= 2 {
            samples.push(pair);
        }
    }
    Ok(
        json!({"version":1,"kind":"mechanical_controls","explorer_revision":PIN,
        "task_bytes":TASK.len(),"programs":programs,"initial":initial.ok_or("no initial")?.observations,
        "accepted":accepted.ok_or("no control")?.observations,
        "warmup_pairs":2,"pairs":samples,"independent_attempts":[]}),
    )
}

fn run(args: &[String]) -> Result<Value> {
    match args {
        [cmd, arm, dir] if cmd == "prepare" => prepare(Arm::parse(arm)?, Path::new(dir)),
        [cmd, dir] if cmd == "inspect" => behavior::inspect(&submitted(Path::new(dir))?.1),
        [cmd, dir] if cmd == "check" => check(Path::new(dir)),
        [cmd] if cmd == "controls" => controls(12),
        [cmd, count] if cmd == "controls" => controls(count.parse()?),
        _ => Err("usage: files_authoring prepare ordinary|declarative NEW_DIR | inspect DIR | check DIR | controls [PAIRS]".into()),
    }
}

fn main() -> ExitCode {
    match run(&env::args().skip(1).collect::<Vec<_>>()) {
        Ok(report) => {
            println!("{report:#}");
            if report["behavior"] == "fail" {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            }
        },
        Err(error) => {
            println!("{}", json!({"error":error.to_string()}));
            ExitCode::FAILURE
        },
    }
}

#[cfg(test)]
mod tests {
    use {
        crate::{Arm, FILE, Mode, Result, TASK, Trial, check, controls, prepare, submitted},
        std::fs,
    };

    #[test]
    fn matched_controls_and_wrong_boundaries() -> Result<()> {
        let results = controls(1)?;
        assert_eq!(
            results["initial"]["sizes"],
            serde_json::json!([true, true, true, true, true, true, true])
        );
        assert_eq!(
            results["accepted"]["sizes"],
            serde_json::json!([true, false, true, false, false, true, true])
        );
        Ok(())
    }

    #[test]
    fn fresh_projects_reject_noops_and_accept_shifted_source_lines() -> Result<()> {
        let root = tempfile::tempdir()?;
        for arm in [Arm::Ordinary, Arm::Declarative] {
            let dir = root.path().join(arm.name());
            prepare(arm, &dir)?;
            assert_eq!(fs::read_to_string(dir.join("TASK.md"))?, TASK);
            let noop = check(&dir)?;
            assert_eq!(noop["behavior"], "fail");
            assert_eq!(noop["source"]["inserted_bytes"], 0);
            let answer = format!("-- extra source line\n{}", arm.control(240));
            fs::write(dir.join(FILE), &answer)?;
            assert!(prepare(arm, &dir).is_err());
            assert_eq!(submitted(&dir)?.1, answer);
            assert_eq!(check(&dir)?["behavior"], "pass");
            fs::write(dir.join("style.luau"), "return style {}")?;
            assert!(check(&dir).is_err());
        }
        Ok(())
    }

    #[test]
    fn a_correct_threshold_alone_is_insufficient() -> Result<()> {
        for arm in [Arm::Ordinary, Arm::Declarative] {
            let control = arm.control(240);
            for (from, to, reason) in [
                (
                    "selected = previous and previous.selected,",
                    "selected = nil,",
                    "selection",
                ),
                (
                    "cursor = previous and previous.cursor,",
                    "cursor = nil,",
                    "cursor",
                ),
                (
                    "sizes = props and props.framed or false,",
                    "sizes = false,",
                    "effects",
                ),
                ("down = following", "down = previous", "cursor"),
                (
                    "local size = if framed and (state.paneWidth or 0)",
                    "local size = if (state.paneWidth or 320)",
                    "sidebar",
                ),
            ] {
                let candidate = control.replace(from, to);
                assert_ne!(control, candidate);
                let Err(error) = Trial::run(&arm.starter(), &candidate, Mode::Edited) else {
                    return Err(format!("missed regression in {from}").into());
                };
                assert!(
                    error.to_string().contains(reason),
                    "{from} produced {error}"
                );
            }
        }
        Ok(())
    }
}
