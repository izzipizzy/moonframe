//! Run with no arguments to inspect the demo's public offer. Pass a complete
//! description as one argument to exercise approved apply and a fresh undo.
//! Only the disposable headless host knows the application or touches files.

#[path = "window_client/host.rs"]
mod host;

use {
    moonframe_providers::window_agent::client::{self, Proposal},
    serde_json::json,
    std::{env, error::Error},
};

fn main() -> Result<(), Box<dyn Error>> {
    let mut host = host::Demo::open()?;
    let mut args = env::args().skip(1);
    let Some(intent) = args.next() else {
        let info = client::inspect(host.connection())?;
        println!(
            "{}",
            json!({
                "picked": info.picked, "explanation": info.explanation,
                "offer": info.description["edit_site"]
            })
        );
        return Ok(());
    };
    if args.next().is_some() {
        return Err("quote the complete public description as one argument".into());
    }

    let apply = client::propose(&intent, host.connection())?;
    review(&mut host, apply)?;
    host.submit_and_pick_again()?;
    let undo = client::undo(host.connection())?;
    review(&mut host, undo)?;
    host.check_restored()
}

fn review(host: &mut host::Demo, proposal: Proposal) -> Result<(), Box<dyn Error>> {
    println!(
        "{}",
        json!({
            "picked": proposal.picked, "explanation": proposal.explanation,
            "ack": proposal.ack, "receipt": proposal.outcome(host.connection())?
        })
    );
    let written = host.review_and_publish()?;
    println!("{}", proposal.outcome(host.connection())?);
    host.reload(written)?;
    let loaded = proposal.outcome(host.connection())?;
    println!("{loaded}");
    if loaded["state"] != "loaded" {
        return Err("load unverified".into());
    }
    Ok(())
}
