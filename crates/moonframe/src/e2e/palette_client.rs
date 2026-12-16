//! The test client knows the protocol and requested change. All application
//! identity and display provenance must come from this one connection.
use serde_json::{Value, json};

pub(crate) fn request(prefix: Option<&str>, mut send: impl FnMut(Value) -> Value) {
    let schema = send(json!({"method":"describe"}));
    let advertised = |method: &str| {
        schema["requests"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["method"] == method)
            .unwrap_or_else(|| panic!("unadvertised request {method}"))
    };
    let status = send(advertised("status").clone());
    assert_eq!(status["state"], "ready", "{status}");
    assert_eq!(status["current"], true);
    let pick = send(advertised("picked").clone());
    assert_eq!(pick["revision"], status["revision"], "{pick}");
    assert_eq!(pick["item"]["disabled"], true);
    let targeted = |method: &str| {
        let mut request = advertised(method).clone();
        for key in ["owner", "revision"] {
            assert!(pick[key].is_string());
            request[key] = pick[key].clone();
        }
        for key in ["action", "id"] {
            assert!(pick["item"][key].is_string());
            request[key] = pick["item"][key].clone();
        }
        request
    };
    let explanation = send(targeted("explain"));
    let declared = &explanation["declared"];
    assert_eq!(declared["action"]["reason"], "unavailable", "{explanation}");
    let display = &declared["reason_display"];
    assert!(
        display["source_line"].as_u64().is_some_and(|line| line > 0),
        "{explanation}"
    );
    let rule = &schema[display["key"].as_str().unwrap()];
    let mode = if prefix.is_some() {
        "apply"
    } else {
        "undo"
    };
    assert_eq!(rule["mode"], mode);
    let mut proposal = targeted(rule["method"].as_str().unwrap());
    if let Some(prefix) = prefix {
        assert_eq!(proposal["prefix"], "string");
        proposal["prefix"] = json!(prefix);
    }
    assert_eq!(send(proposal), json!({"proposed":true}));
}
