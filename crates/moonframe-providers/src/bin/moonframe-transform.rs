//! One JSON request per process. The parent imposes a wall-clock deadline.

use std::io::{self, Read};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut bytes = Vec::new();
    io::stdin().take(1_048_577).read_to_end(&mut bytes)?;
    if bytes.len() > 1_048_576 {
        return Err("Connector input exceeds 1 MiB".into());
    }
    let request: serde_json::Value = serde_json::from_slice(&bytes)?;
    let source = request
        .get("source")
        .and_then(serde_json::Value::as_str)
        .ok_or("Missing connector")?;
    let data = moonframe_providers::from_json(request.get("input").ok_or("Missing input")?)?;
    let output = moonframe_core::transform::run(source, &data)?;
    serde_json::to_writer(io::stdout(), &moonframe_providers::to_json(&output))?;
    Ok(())
}
