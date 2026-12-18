//! A developer starts this example as a child with private stdin and stdout.
//! Both backends expose the same host API. Only the inbox can be picked.
#[cfg(not(feature = "rune"))]
use moonframe as host;
#[cfg(feature = "rune")]
use moonframe_rune as host;

use {
    host::{
        EditPermission, Moonframe, WindowAgent,
        moonframe_core::{ActionPermission, CaptureGrant},
    },
    std::{io, process::ExitCode, thread},
};

// The trusted launcher chooses one reviewed change. Refuse to apply it
// if the developer has edited the on-disk module since this build.
const INBOX: &str = include_str!("window_agent/mods/inbox/main.luau");

fn main() -> ExitCode {
    let (permission, title) = match std::env::var("MOONFRAME_INBOX_EDIT").as_deref() {
        Err(std::env::VarError::NotPresent) => (None, "Moonframe Inbox"),
        Ok("preview") => (
            Some(EditPermission::Preview),
            "Moonframe Inbox · Preview only",
        ),
        Ok("reversible") => (
            Some(EditPermission::ApplyAndUndo),
            "Moonframe Inbox · Reversible edit",
        ),
        Ok("presentation") => (
            Some(EditPermission::ApplyUndoAndRecover),
            "Moonframe Inbox · Recoverable presentation",
        ),
        _ => {
            eprintln!("MOONFRAME_INBOX_EDIT must be preview, reversible or presentation");
            return ExitCode::FAILURE;
        },
    };
    let (actions, inspect) = match std::env::var("MOONFRAME_INBOX_ACTIONS").as_deref() {
        Err(std::env::VarError::NotPresent) => (None, false),
        Ok("read") => (Some(ActionPermission::Read), false),
        Ok("operate") => (Some(ActionPermission::Operate), false),
        Ok("inspect" | "read,inspect" | "inspect,read") => (Some(ActionPermission::Read), true),
        Ok("operate,inspect" | "inspect,operate") => (Some(ActionPermission::Operate), true),
        _ => {
            eprintln!(
                "MOONFRAME_INBOX_ACTIONS must be read, operate, inspect, read,inspect or operate,inspect"
            );
            return ExitCode::FAILURE;
        },
    };
    let mut title = title.to_owned();
    if let Some(access) = actions {
        title.push_str(" · Actions ");
        title.push_str(access.as_str());
    }
    if inspect {
        title.push_str(" + inspect");
    }
    let app = Moonframe::new("window-agent")
        .title(&title)
        .app_dir(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/examples/window_agent"
        ));
    if std::env::args().any(|arg| arg == "--check") {
        return app.run();
    }
    let (agent, client) = WindowAgent::new(CaptureGrant {
        owner: "inbox",
        inputs: &[],
    });
    let agent = match actions {
        Some(access) => agent.with_actions(access),
        None => agent,
    };
    let agent = if inspect {
        agent.with_inspection()
    } else {
        agent
    };
    let agent = match permission {
        Some(permission @ EditPermission::ApplyUndoAndRecover) => agent.with_presentation_edit(
            INBOX,
            INBOX
                .replace(r#"gap = "small""#, r#"gap = "large""#)
                .replace(r#"tone = "muted""#, r#"tone = "accent", weight = "bold""#),
            permission,
        ),
        Some(permission) => agent.with_edit(
            INBOX,
            INBOX.replace("Can we move our call to 2?", "Unsent message"),
            permission,
        ),
        None => agent,
    };
    let worker = thread::Builder::new()
        .name("inbox-session".into())
        .spawn(move || {
            if let Err(error) = client.serve(io::stdin().lock(), io::stdout()) {
                eprintln!("Session closed ({})", error.kind());
            }
        });
    if worker.is_err() {
        eprintln!("Could not start the inbox session");
        return ExitCode::FAILURE;
    }
    // The window owns the lifetime. Never wait for more input on shutdown.
    app.window_agent(agent).run()
}
