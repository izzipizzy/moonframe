//! The test client knows the protocol and requested change. All application
//! identity and display provenance must come from this one connection.
use serde_json::{Value, json};

pub(crate) fn request(prefix: Option<&str>, mut send: impl FnMut(Value) -> Value) -> Receipt {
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
            if request.get(key).is_some() {
                request[key] = pick[key].clone();
            }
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
    let ack = send(proposal);
    assert_eq!(ack["proposed"], true);
    assert_eq!(ack["revision"], pick["revision"]);
    assert!(ack["proposal"].is_string());
    let mut request = advertised("outcome").clone();
    for key in ["revision", "proposal"] {
        assert_eq!(request[key], "string");
        request[key] = ack[key].clone();
    }
    let receipt = Receipt {
        request,
        query: targeted("query"),
    };
    receipt.verify("queued", false, send);
    receipt
}

pub(crate) struct Receipt {
    request: Value,
    query: Value,
}

impl Receipt {
    pub(crate) fn verify(&self, state: &str, drawn: bool, mut send: impl FnMut(Value) -> Value) {
        let reply = send(self.request.clone());
        let loaded = &reply["loaded_revision"];
        if state == "loaded" {
            assert!(loaded.is_string(), "{reply}");
            assert_ne!(loaded, &self.request["revision"]);
            // Cross-check the host report against the current public projection.
            let live = send(self.query.clone());
            assert_eq!(&live["revision"], loaded, "{live}");
            assert_eq!(live["owner"], self.query["owner"]);
            for key in ["id", "action"] {
                assert_eq!(live["item"][key], self.query[key]);
            }
            assert_eq!(live["item"]["disabled"], true);
        } else {
            assert!(loaded.is_null(), "{reply}");
        }
        assert_eq!(
            reply,
            json!({
                "proposal":self.request["proposal"],"revision":self.request["revision"],
                "state":state,"written":matches!(state,"written"|"loaded"|"load_failed"),
                "loaded_revision":loaded,
                "draw":if drawn {"observed"} else {"unobserved"},
                "presentation":"unsupported"
            })
        );
    }
}
