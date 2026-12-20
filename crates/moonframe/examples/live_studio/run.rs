use std::{io, path::PathBuf, process::ExitCode};

fn main() -> io::Result<ExitCode> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let snapshot = env!("CARGO_PKG_NAME") == "moonframe-rune"
        && args.get(1).is_some_and(|v| v == "--snap")
        && args.len() >= 3
        && args[1..].chunks(2).all(|pair| {
            matches!(pair, [flag, value]
            if matches!(flag.to_str(), Some("--snap" | "--scale" | "--size" | "--at" | "--script"))
            && !value.to_string_lossy().starts_with('-'))
        });
    if args.first().is_none_or(|a| a != "--no-user")
        || (!snapshot && args[1..].iter().any(|a| a != "--check"))
    {
        eprintln!("usage: live_studio --no-user [--check]");
        return Ok(ExitCode::FAILURE);
    }
    let dir = project::stage()?;
    let (agent, reviewer) = review::connect(dir.path().canonicalize()?);
    let model = std::env::var_os("MOONFRAME_STUDIO_MODEL").map(PathBuf::from);
    let studio = host::Studio::new(reviewer, model);
    Ok(Moonframe::new("live-studio")
        .title("Moonframe Studio")
        .app_dir(dir.path())
        .native("studio", move || studio.clone())
        .window_agent(agent)
        .run())
}
