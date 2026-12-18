use std::{io, process::ExitCode, thread};

fn launch(example: &str, name: &'static str, title: &'static str) -> io::Result<ExitCode> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if !args.iter().any(|a| a == "--no-user")
        || args.iter().any(|a| a != "--no-user" && a != "--check")
    {
        eprintln!("usage: {example} --no-user [--check]");
        return Ok(ExitCode::FAILURE);
    }
    let dir = console::project()?;
    let app = Moonframe::new(name).title(title).app_dir(dir.path());
    if args.iter().any(|a| a == "--check") {
        return Ok(app.run());
    }
    let (agent, terminal) = console::attach(dir.path().canonicalize()?);
    thread::Builder::new().name(name.into()).spawn(move || {
        if let Err(error) = terminal.serve(io::stdin().lock(), io::stdout()) {
            eprintln!("Review console closed ({})", error.kind());
        }
    })?;
    Ok(app.window_agent(agent).run())
}
