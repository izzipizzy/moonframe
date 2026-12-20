//! See model.md for the local adapter protocol. The executable is trusted
//! host configuration. Treat its output exactly like untrusted form input.
use {
    crate::edit::{Layout, MAX_GAP, MAX_WIDTH, MIN_WIDTH, Spec, Tone, Weight},
    serde_json::{Value, json},
    std::{path::Path, time::Duration},
};

#[cfg(unix)]
const LIMIT: usize = 4096;
const TIMEOUT: Duration = Duration::from_secs(30);
const INVALID: &str = "The adapter did not return a single valid layout proposal.";

fn input(current: &Spec, request: &str, width: u32) -> String {
    let instructions = format!(
        "Propose only a layout for a title and its detail (e.g. file size or message time). \
         Preserve unspecified properties. Weight and tone affect the detail. Gap is in points. \
         inline puts detail after title, before reverses them, below stacks them, hidden omits detail. \
         hide is inline from minimum points and omits detail below that width. \
         adaptive is inline from minimum points and stacks below that width. \
         Return null in spec for ambiguous or unsupported requests. \
         Current layout: {}. Width: {width} pt.",
        current.json()
    );
    let spec = json!({
        "type":"object", "additionalProperties":false, "required":Spec::FIELDS,
        "properties":{
            "layout":{"type":"string","enum":Layout::WORDS},
            "minimum":{"type":"integer","minimum":MIN_WIDTH,"maximum":MAX_WIDTH},
            "weight":{"type":"string","enum":Weight::WORDS},
            "tone":{"type":"string","enum":Tone::WORDS},
            "gap":{"type":"integer","minimum":0,"maximum":MAX_GAP}
        }
    });
    let body = json!({
        "messages":[{"role":"system","content":instructions},{"role":"user","content":request}],
        "response_format":{"type":"json_schema","json_schema":{
            "name":"detail_row","strict":true,"schema":{
                "type":"object","additionalProperties":false,"required":["spec"],
                "properties":{"spec":{"anyOf":[spec,{"type":"null"}]}}
            }
        }}
    });
    format!("{body}\n")
}

fn decode(bytes: &[u8]) -> Result<Spec, String> {
    let value: Value = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
    let Some(object) = value.as_object().filter(|o| o.len() == 1) else {
        return Err(INVALID.into());
    };
    let spec = object.get("spec").ok_or(INVALID)?;
    if spec.is_null() {
        return Err("No supported layout was proposed. Try the inspector.".into());
    }
    Spec::from_json(spec)
}

pub(super) fn propose(
    current: &Spec,
    request: &str,
    width: u32,
    path: &Path,
) -> Result<Spec, String> {
    if !path.is_absolute() {
        return Err("Configure the adapter with an absolute executable path.".into());
    }
    let response = exchange(path, input(current, request, width).as_bytes(), TIMEOUT)?;
    decode(&response)
}

#[cfg(not(unix))]
fn exchange(_: &Path, _: &[u8], _: Duration) -> Result<Vec<u8>, String> {
    Err("Local model adapters require a Unix host.".into())
}

// One socket pair gives stdin a real EOF and stdout a deadline even if a
// descendant holds the descriptor open. No unbounded pipe readers to join.
#[cfg(unix)]
fn exchange(path: &Path, input: &[u8], timeout: Duration) -> Result<Vec<u8>, String> {
    use std::{
        io::{ErrorKind, Write},
        net::Shutdown,
        os::{fd::OwnedFd, unix::net::UnixStream},
        process::{Command, Stdio},
        thread,
        time::Instant,
    };

    let io_error = |_| "Could not exchange data with the local model adapter.";
    let expired = "The local model adapter timed out.";
    let deadline = Instant::now() + timeout;
    let (mut host, adapter) = UnixStream::pair().map_err(io_error)?;
    host.set_write_timeout(Some(timeout)).map_err(io_error)?;
    host.write_all(input).map_err(io_error)?;
    host.shutdown(Shutdown::Write).map_err(io_error)?;
    let mut child = Command::new(path)
        .env_clear()
        .current_dir("/")
        .stdin(OwnedFd::from(adapter.try_clone().map_err(io_error)?))
        .stdout(OwnedFd::from(adapter))
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Could not start the local model adapter.")?;

    let result = (|| {
        let mut output = Vec::new();
        let mut buffer = [0; LIMIT + 1];
        loop {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .filter(|left| !left.is_zero())
                .ok_or(expired)?;
            let count = match read_chunk(&mut host, &mut buffer, remaining) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) => {
                    return Err(expired);
                },
                Err(e) => return Err(io_error(e)),
            };
            if output.len() + count > LIMIT {
                return Err("The adapter response exceeded 4096 bytes.");
            }
            output.extend_from_slice(&buffer[..count]);
        }
        loop {
            if let Some(status) = child.try_wait().map_err(io_error)? {
                return if status.success() {
                    Ok(output)
                } else {
                    Err("The local model adapter failed.")
                };
            }
            if Instant::now() >= deadline {
                return Err(expired);
            }
            thread::sleep(Duration::from_millis(5));
        }
    })();
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    result.map_err(String::from)
}

#[cfg(unix)]
fn read_chunk(
    host: &mut std::os::unix::net::UnixStream,
    buffer: &mut [u8],
    remaining: Duration,
) -> std::io::Result<usize> {
    use std::io::{ErrorKind, Read};

    if let Err(error) = host.set_read_timeout(Some(remaining)) {
        if error.kind() != ErrorKind::InvalidInput {
            return Err(error);
        }
        // macOS rejects SO_RCVTIMEO after the peer exits, even with data
        // queued. Drain only what is ready. A would-block still fails closed.
        host.set_nonblocking(true)?;
    }
    host.read(buffer)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use {
        crate::edit::{Spec, model},
        serde_json::{Value, json},
    };

    #[test]
    fn protocol_sends_only_the_request_and_layout_and_accepts_only_a_closed_spec() {
        let spec = Spec::default();
        let prompt = "Use the accent color for this detail.";
        let body: Value = serde_json::from_str(&model::input(&spec, prompt, 239)).unwrap();
        let messages = body["messages"].as_array().unwrap();
        assert!(matches!(messages.as_slice(), [system, user]
            if system["role"] == "system"
            && system["content"].as_str().unwrap().contains(&spec.json().to_string())
            && system["content"].as_str().unwrap().contains("239 pt")
            && user == &json!({"role":"user","content":prompt})));
        assert!(body.get("tools").is_none());
        assert!(
            body.as_object()
                .unwrap()
                .keys()
                .all(|k| matches!(k.as_str(), "messages" | "response_format"))
        );
        let schema = &body["response_format"]["json_schema"]["schema"];
        assert_eq!(schema["additionalProperties"], false);
        let row = &schema["properties"]["spec"]["anyOf"][0];
        assert_eq!(row["additionalProperties"], false);
        assert_eq!(row["required"], json!(Spec::FIELDS));
        let mut proposal = spec.json();
        proposal["tone"] = json!("accent");
        let decode = |value: Value| model::decode(value.to_string().as_bytes());
        let accepted = decode(json!({"spec":proposal})).unwrap();
        assert_eq!(accepted.json(), proposal);
        assert!(accepted.source().contains("tone = \"accent\""));
        for bad in [
            json!({"spec": null}),
            json!({"spec":proposal, "ticket":"42"}),
            json!({"msg":{"approve":true}}),
            json!({"spec":"return ui.text('code')"}),
            json!({"spec":{"gap":5}}),
            json!([proposal]),
        ] {
            assert!(decode(bad).is_err());
        }
        assert!(model::decode(b"{} {}").is_err());
        assert!(model::decode(&[255]).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn an_adapter_can_exit_before_the_host_reads_its_reply() {
        use std::{io::Write, net::Shutdown, os::unix::net::UnixStream, time::Duration};

        let (mut host, mut adapter) = UnixStream::pair().unwrap();
        host.shutdown(Shutdown::Write).unwrap();
        adapter.write_all(b"done").unwrap();
        drop(adapter);

        let mut byte = [0];
        for expected in b"done" {
            assert_eq!(
                model::read_chunk(&mut host, &mut byte, Duration::from_secs(1)).unwrap(),
                1
            );
            assert_eq!(byte[0], *expected);
        }
        assert_eq!(
            model::read_chunk(&mut host, &mut byte, Duration::from_secs(1)).unwrap(),
            0
        );
    }

    #[cfg(unix)]
    #[test]
    fn local_process_io_is_bounded_and_failures_do_not_fall_back_to_an_edit() {
        use std::{path::Path, time::Duration};
        let exchange = |path: &str, bytes: &[u8]| {
            model::exchange(Path::new(path), bytes, Duration::from_secs(2))
        };
        assert_eq!(exchange("/bin/cat", b"abc\n").unwrap(), b"abc\n");
        assert_eq!(
            exchange("/bin/cat", &[1; model::LIMIT]).unwrap().len(),
            model::LIMIT
        );
        assert!(
            exchange("/bin/cat", &[1; model::LIMIT + 1])
                .unwrap_err()
                .contains("4096")
        );
        assert!(exchange("/usr/bin/false", b"").is_err());
        assert!(
            model::exchange(Path::new("/bin/cat"), b"", Duration::from_nanos(1))
                .unwrap_err()
                .contains("timed out")
        );
        for path in ["cat", "/bin/cat", "/bin/cat --help"] {
            assert!(
                crate::edit::plan(&Spec::default(), "always show", 240, Some(Path::new(path)))
                    .is_err()
            );
        }
    }
}
