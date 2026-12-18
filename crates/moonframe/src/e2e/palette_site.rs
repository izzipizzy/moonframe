//! A separate stateful Luau app for both renderer journeys and provider tests.
use {moonframe_core::SemanticAction, std::fs, tempfile::TempDir};

pub(crate) const OWNER: &str = "shell/job-card#build";
pub(crate) const NAME: &str = "job-card";
pub(crate) const FILE: &str = "components/job-card.luau";
pub(crate) const LINE: &str = r#"ui.text { "Queue task" },"#;
pub(crate) const SOURCE: &str = r#"local submit = ui.declare_action {
    action = "jobs.submit", id = "build", effects = { "send" },
    available = function() return true, "available" end,
}
return component {
    init = function(previous) return previous or { count = 0 } end,
    update = function(state, msg)
        if submit.matches(msg) then state.count += 1 end
    end,
    build = function(props, state)
        return ui.column {
            ui.text { "Pending " .. state.count, weight = "normal" },
            submit.row(state, ui.row {
                ui.text { "Queue task" },
            }),
            ui.text "Private project",
        }
    end,
}"#;

pub(crate) fn target() -> SemanticAction {
    SemanticAction {
        action: "jobs.submit".into(),
        id: "build".into(),
    }
}

pub(crate) fn project(source: &str) -> TempDir {
    let stage = tempfile::tempdir().unwrap();
    fs::create_dir(stage.path().join("components")).unwrap();
    fs::write(stage.path().join(FILE), source).unwrap();
    fs::write(
        stage.path().join("main.luau"),
        r#"local card = use "job-card"
        return mod { view = function()
            return ui.column { card { id = "build" } }
        end }"#,
    )
    .unwrap();
    let root = tempfile::tempdir().unwrap();
    fs::rename(stage.path(), root.path()).unwrap();
    root
}
