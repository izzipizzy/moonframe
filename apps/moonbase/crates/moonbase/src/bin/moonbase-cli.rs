//! Headless JSON CLI for Moonbase vaults (compiles without GPUI when built
//! with `--no-default-features`).

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    moonbase::cli::run(&args)
}
