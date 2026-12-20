//! Developer grants come from startup arguments only. One private snapshot
//! per process. Its original draw remains replayable after live dispatch.
use {
    crate::{OWNERS, failure},
    moonframe_core::{CaptureGrant, ComponentCapture, Workspace},
    moonframe_providers::to_json,
    serde_json::{Value, json},
};

#[derive(Default)]
pub(crate) struct Captures {
    pub enabled: bool,
    pub owner: Option<String>,
    pub inputs: Vec<String>,
    saved: Option<Box<ComponentCapture>>,
}

impl Captures {
    pub fn allows(&self, owner: &str) -> bool {
        match self.owner.as_deref() {
            Some(trusted) => owner == trusted,
            None => OWNERS.contains(&owner),
        }
    }

    pub fn owners(&self) -> Vec<&str> {
        self.owner
            .as_deref()
            .map_or_else(|| OWNERS.to_vec(), |owner| vec![owner])
    }

    pub fn request(
        &mut self,
        ws: &Workspace,
        owner: &str,
        method: &str,
        revision: Option<&str>,
        count: usize,
    ) -> Value {
        if !self.enabled {
            return failure("capture_disabled");
        }
        // Never authorize a client-supplied owner by echoing it into the grant.
        let inputs;
        let grant = match self.owner.as_deref() {
            Some(trusted) => {
                inputs = self.inputs.iter().map(String::as_str).collect::<Vec<_>>();
                CaptureGrant {
                    owner: trusted,
                    inputs: &inputs,
                }
            },
            None => match owner {
                "explorer" => CaptureGrant {
                    owner: "explorer",
                    inputs: &["files"],
                },
                "looks" => CaptureGrant {
                    owner: "looks",
                    inputs: &["looks"],
                },
                _ => return failure("unauthorized"),
            },
        };
        match (method, count, revision) {
            ("revision", 2, None) => match ws.component_revision(owner, grant) {
                Ok(token) => json!({"revision":token}),
                Err(error) => failure(error.code()),
            },
            ("capture", 3, Some(token)) => {
                let capture = match ws.capture_component(owner, token, grant) {
                    Ok(capture) => capture,
                    Err(error) => return failure(error.code()),
                };
                let summary = to_json(&capture.summary());
                self.saved = Some(Box::new(capture));
                json!({"captured":true,"revision":token,"summary":summary})
            },
            ("replay" | "release", 3, Some(token)) => {
                let Some(saved) = &self.saved else {
                    return failure("no_capture");
                };
                if saved.owner() != owner || saved.revision() != token {
                    return failure("stale");
                }
                if method == "release" {
                    self.saved = None;
                    return json!({"released":true});
                }
                match saved.replay() {
                    Ok(result) => json!({
                        "revision":token,
                        "matches":result.matches,
                        "current":ws.component_revision(owner, grant).as_deref() == Ok(token)
                    }),
                    Err(error) => failure(error.code()),
                }
            },
            _ => failure("invalid_request"),
        }
    }
}

/// A single reproducibility check for local scripts. No session or action
/// catalog, even for an owner that exposes thousands of controls.
pub(crate) fn once(ws: &Workspace, grant: CaptureGrant<'_>) -> std::io::Result<()> {
    let run = || {
        let revision = ws.component_revision(grant.owner, grant)?;
        let saved = ws.capture_component(grant.owner, &revision, grant)?;
        let matches = saved.replay()?.matches;
        Ok::<_, moonframe_core::CaptureError>((matches, to_json(&saved.summary())))
    };
    match run() {
        Ok((matches, summary)) => {
            println!("{}", json!({"matches":matches,"summary":summary}));
            if matches {
                Ok(())
            } else {
                Err(std::io::Error::other("replay mismatch"))
            }
        },
        Err(error) => {
            println!("{}", failure(error.code()));
            Err(std::io::Error::other(error))
        },
    }
}
