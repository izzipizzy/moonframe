use {
    crate::window_agent::transport::{Endpoint, MAX_LINE, channel},
    serde_json::{Value, json},
    std::{
        io::{self, BufRead, BufReader, BufWriter, Write},
        sync::{
            Arc, Barrier,
            atomic::Ordering,
            mpsc::{self, Receiver, TryRecvError},
        },
        thread,
        time::Duration,
    },
};

const WAIT: Duration = Duration::from_secs(5);

fn bind(endpoint: &mut Endpoint) -> Receiver<bool> {
    let (wake, events) = mpsc::channel();
    let connected = endpoint.connected_flag();
    endpoint.bind(Arc::new(move || {
        let _ = wake.send(connected.load(Ordering::Acquire));
    }));
    events
}

fn status() -> Value {
    json!({"method": "status"})
}

#[test]
fn one_wake_per_request_and_no_second_request_while_answering() {
    let (mut endpoint, client) = channel();
    assert_eq!(client.submit(status()).unwrap_err(), "unbound");
    let events = bind(&mut endpoint);
    endpoint.drain(|_| panic!("idle"));
    assert_eq!(events.try_recv(), Err(TryRecvError::Empty));

    let reply = client.submit(status()).unwrap();
    assert!(events.try_recv().unwrap());
    assert_eq!(reply.try_recv(), Err(TryRecvError::Empty));
    assert_eq!(client.submit(status()).unwrap_err(), "busy");
    endpoint.drain(|input| {
        assert_eq!(input, status());
        assert_eq!(client.submit(status()).unwrap_err(), "busy");
        json!({"state":"waiting"})
    });
    assert_eq!(reply.try_recv().unwrap(), json!({"state":"waiting"}));
    assert_eq!(reply.try_recv(), Err(TryRecvError::Disconnected));
    endpoint.drain(|_| panic!("answered twice"));
    assert_eq!(events.try_recv(), Err(TryRecvError::Empty));

    drop(client.submit(status()).unwrap());
    assert!(events.try_recv().unwrap());
    endpoint.drain(|_| Value::Null);
    let next = client.submit(status()).unwrap();
    assert!(events.try_recv().unwrap());
    drop(client);
    assert!(!events.try_recv().unwrap());
    assert!(endpoint.disconnected());
    endpoint.drain(|_| panic!("late request"));
    assert_eq!(next.try_recv(), Err(TryRecvError::Disconnected));
    assert_eq!(events.try_recv(), Err(TryRecvError::Empty));
}

#[test]
fn closing_window_disconnects_reply_and_releases_waker_even_with_live_client() {
    let (mut endpoint, client) = channel();
    let events = bind(&mut endpoint);
    let reply = client.submit(status()).unwrap();
    assert!(events.try_recv().unwrap());
    drop(endpoint);
    assert_eq!(events.try_recv(), Err(TryRecvError::Disconnected));
    assert_eq!(reply.try_recv(), Err(TryRecvError::Disconnected));
    assert_eq!(client.submit(status()).unwrap_err(), "disconnected");

    let (endpoint, client) = channel();
    drop(endpoint);
    assert_eq!(client.submit(status()).unwrap_err(), "disconnected");
}

#[test]
fn early_eof_disarms_picker_before_install() {
    let (mut endpoint, client) = channel();
    let flag = endpoint.connected_flag();
    assert!(flag.load(Ordering::Acquire));
    let mut output = Vec::new();
    client.serve(io::empty(), &mut output).unwrap();
    assert!(output.is_empty());
    assert!(!flag.load(Ordering::Acquire));
    assert!(!bind(&mut endpoint).try_recv().unwrap());
}

#[test]
fn install_racing_close_delivers_exactly_one_cleanup_wake() {
    let (mut endpoint, client) = channel();
    let start = Arc::new(Barrier::new(2));
    let other = start.clone();
    let worker = thread::spawn(move || {
        other.wait();
        drop(client);
    });
    start.wait();
    let events = bind(&mut endpoint);
    worker.join().unwrap();
    assert!(!events.try_recv().unwrap());
    assert_eq!(events.try_recv(), Err(TryRecvError::Empty));
}

#[test]
fn direct_requests_are_bounded_before_handoff() {
    let (mut endpoint, client) = channel();
    let events = bind(&mut endpoint);
    for invalid in [
        Value::Null,
        json!([]),
        json!({}),
        json!({"method": ["status"]}),
        json!({"method":"verify", "revision":{"token":"secret"}}),
        json!({"a":"", "b":"", "c":""}),
        json!({"é".repeat(33): "status"}),
        json!({"method":"verify", "revision":"é".repeat(513)}),
    ] {
        assert_eq!(client.submit(invalid).unwrap_err(), "invalid_request");
    }
    assert_eq!(events.try_recv(), Err(TryRecvError::Empty));
    let limit = json!({"é".repeat(32): "é".repeat(512), "b":""});
    let reply = client.submit(limit.clone()).unwrap();
    endpoint.drain(|request| {
        assert_eq!(request, limit);
        Value::Null
    });
    assert_eq!(reply.try_recv().unwrap(), Value::Null);
}

#[test]
fn piped_request_waits_for_install_and_flushes_while_input_is_open() {
    let (mut endpoint, client) = channel();
    let (input, mut commands) = io::pipe().unwrap();
    let (responses, output) = io::pipe().unwrap();
    writeln!(commands, "invalid\n{}", status()).unwrap();
    let worker = thread::spawn(move || client.serve(BufReader::new(input), BufWriter::new(output)));
    let (tx, rx) = mpsc::channel();
    let reader = thread::spawn(move || {
        for line in BufReader::new(responses).lines() {
            tx.send(line.unwrap()).unwrap();
        }
    });

    // Ensure the worker is already serving before installing the window.
    assert_eq!(
        rx.recv_timeout(WAIT).unwrap(),
        r#"{"error":{"code":"invalid_request"}}"#
    );
    let events = bind(&mut endpoint);
    for state in ["waiting", "ready"] {
        assert!(events.recv_timeout(WAIT).unwrap());
        endpoint.drain(|input| {
            assert_eq!(input, status());
            json!({"state": state})
        });
        assert_eq!(
            rx.recv_timeout(WAIT).unwrap(),
            json!({"state": state}).to_string()
        );
        if state == "waiting" {
            writeln!(commands, "{}\r", status()).unwrap();
        }
    }
    drop(commands);
    assert!(!events.recv_timeout(WAIT).unwrap());
    worker.join().unwrap().unwrap();
    reader.join().unwrap();
    assert_eq!(rx.try_recv(), Err(TryRecvError::Disconnected));
    assert_eq!(events.try_recv(), Err(TryRecvError::Empty));
}

#[test]
fn malformed_lines_never_wake_or_echo_and_oversize_tails_cannot_run() {
    let (mut endpoint, client) = channel();
    let events = bind(&mut endpoint);
    let mut input = Vec::new();
    let mut expected = Vec::new();
    for bad in [
        "",
        "not JSON with secret data",
        "[]",
        "{}",
        r#"{"method":null}"#,
        r#"{"method":"secret","method":"status"}"#,
        r#"{"method":"secret","m\u0065thod":"status"}"#,
        r#"{"method":"status"} {"method":"secret"}"#,
        r#"{"method":"verify","revision":["secret"]}"#,
        r#"{"method":"status","b":"secret","c":"secret"}"#,
    ] {
        writeln!(input, "{bad}").unwrap();
        expected.push(json!({"error":{"code":"invalid_request"}}));
    }
    input.extend_from_slice(b"{\"method\":\"\xff\"}\n");
    expected.push(json!({"error":{"code":"invalid_request"}}));
    for size in [MAX_LINE + 1, MAX_LINE * 16] {
        let line = format!("{}\n", status());
        input.extend(std::iter::repeat_n(b' ', size as usize - line.len()));
        input.extend_from_slice(line.as_bytes());
        expected.push(json!({"error":{"code":"line_too_long"}}));
    }
    let line = format!("{}\n", status());
    input.extend(std::iter::repeat_n(b' ', MAX_LINE as usize - line.len()));
    input.extend_from_slice(line.as_bytes());
    input.extend_from_slice(status().to_string().as_bytes());
    let worker = thread::spawn(move || {
        let mut output = Vec::new();
        client
            .serve(BufReader::with_capacity(3, input.as_slice()), &mut output)
            .unwrap();
        output
    });
    for state in ["first", "last"] {
        assert!(events.recv_timeout(WAIT).unwrap());
        let answer = json!({"state": state});
        expected.push(answer.clone());
        endpoint.drain(|input| {
            assert_eq!(input, status());
            answer
        });
    }
    assert!(!events.recv_timeout(WAIT).unwrap());
    let output = worker.join().unwrap();
    assert!(output.ends_with(b"\n"));
    let replies: Vec<Value> = output
        .lines()
        .map(|line| serde_json::from_str(&line.unwrap()).unwrap())
        .collect();
    assert_eq!(replies, expected);
}

#[test]
fn window_close_ends_serve_during_startup_or_while_awaiting_a_reply() {
    for installed in [false, true] {
        let (mut endpoint, client) = channel();
        let worker = thread::spawn(move || {
            let mut output = Vec::new();
            let input = format!("{}\n{}\n", status(), status());
            client.serve(input.as_bytes(), &mut output).unwrap();
            output
        });
        if installed {
            assert!(bind(&mut endpoint).recv_timeout(WAIT).unwrap());
        }
        drop(endpoint);
        assert_eq!(
            worker.join().unwrap(),
            b"{\"error\":{\"code\":\"disconnected\"}}\n"
        );
    }
}

#[test]
fn output_failure_propagates_and_wakes_cleanup() {
    let (mut endpoint, client) = channel();
    let events = bind(&mut endpoint);
    let (responses, output) = io::pipe().unwrap();
    drop(responses);
    let error = client
        .serve(&b"invalid\n"[..], BufWriter::new(output))
        .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
    assert!(!events.try_recv().unwrap());
    assert!(endpoint.disconnected());
}

#[test]
fn input_failure_propagates_and_wakes_cleanup() {
    let (mut endpoint, client) = channel();
    let events = bind(&mut endpoint);
    let temp = tempfile::tempdir().unwrap();
    let write_only = std::fs::File::create(temp.path().join("write-only")).unwrap();
    let mut output = Vec::new();
    assert!(
        client
            .serve(BufReader::new(write_only), &mut output)
            .is_err()
    );
    assert!(output.is_empty());
    assert!(!events.try_recv().unwrap());
    assert!(endpoint.disconnected());
}

#[test]
fn targeted_requests_allow_escaped_ids_but_no_extra_arguments() {
    let (mut endpoint, client) = channel();
    let events = bind(&mut endpoint);
    let query =
        json!({"method":"query","owner":"inbox","action":"inbox.open","id":"\u{1}".repeat(4096)});
    for (key, field) in [
        ("id", "a".repeat(4097)),
        ("msg", "untrusted".into()),
        ("source", "untrusted".into()),
        ("method", "apply".into()),
        ("method", "invoke".into()),
        ("revision", "untrusted".into()),
    ] {
        let mut invalid = query.clone();
        invalid[key] = json!(field);
        assert_eq!(client.submit(invalid).unwrap_err(), "invalid_request");
    }
    assert_eq!(events.try_recv(), Err(TryRecvError::Empty));
    let input = format!("{query}\n");
    assert!(input.len() as u64 > MAX_LINE);
    let worker = thread::spawn(move || {
        let mut output = Vec::new();
        client.serve(input.as_bytes(), &mut output).unwrap();
        output
    });
    assert!(events.recv_timeout(WAIT).unwrap());
    endpoint.drain(|request| {
        assert_eq!(request, query);
        json!({"accepted":true})
    });
    assert_eq!(worker.join().unwrap(), b"{\"accepted\":true}\n");
}
