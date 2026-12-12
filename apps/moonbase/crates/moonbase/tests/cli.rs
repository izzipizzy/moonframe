#![allow(clippy::unwrap_used, clippy::expect_used)]

use {serde_json::Value, std::fs};

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn recognizes_vault_cli_commands_and_leaves_gui_flags_alone() {
    assert!(moonbase::cli::is_command(&args(&["scan"])));
    assert!(moonbase::cli::is_command(&args(&[
        "--vault", "/tmp/v", "search", "memory",
    ])));
    assert!(moonbase::cli::is_command(&args(&["cli", "tags"])));
    assert!(!moonbase::cli::is_command(&args(&[])));
    assert!(!moonbase::cli::is_command(&args(&["--check", "--no-user"])));
    assert!(!moonbase::cli::is_command(&args(&["bundle", "dist"])));
}

#[test]
fn cli_scans_searches_and_reads_a_vault() {
    let dir = tempfile::tempdir().unwrap();
    let notes = dir.path().join("notes");
    fs::create_dir_all(&notes).unwrap();
    fs::write(
        notes.join("Spaced repetition.md"),
        "---\ntags: [learning]\n---\nPairs well with [[Forgetting curve]].\n",
    )
    .unwrap();
    fs::write(
        notes.join("Forgetting curve.md"),
        "Recall decays until [[Spaced repetition]] interrupts it.\n",
    )
    .unwrap();

    let vault = dir.path().to_str().unwrap();

    let scan: Value =
        serde_json::from_str(&moonbase::cli::run_json(&args(&["--vault", vault, "scan"])).unwrap())
            .unwrap();
    assert_eq!(scan.get("files").and_then(Value::as_u64), Some(2));
    assert_eq!(scan.get("parsed").and_then(Value::as_u64), Some(2));

    let search: Value = serde_json::from_str(
        &moonbase::cli::run_json(&args(&["--vault", vault, "search", "tag:learning"])).unwrap(),
    )
    .unwrap();
    assert_eq!(search.as_array().unwrap().len(), 1);
    assert_eq!(
        search[0]["path"].as_str(),
        Some("notes/Spaced repetition.md")
    );

    let backlinks: Value = serde_json::from_str(
        &moonbase::cli::run_json(&args(&[
            "--vault",
            vault,
            "backlinks",
            "notes/Spaced repetition.md",
        ]))
        .unwrap(),
    )
    .unwrap();
    assert_eq!(backlinks.as_array().unwrap().len(), 1);
    assert_eq!(
        backlinks[0]["path"].as_str(),
        Some("notes/Forgetting curve.md")
    );

    let read: Value = serde_json::from_str(
        &moonbase::cli::run_json(&args(&[
            "--vault",
            vault,
            "read",
            "notes/Spaced repetition.md",
        ]))
        .unwrap(),
    )
    .unwrap();
    assert!(
        read["text"]
            .as_str()
            .unwrap()
            .contains("[[Forgetting curve]]")
    );
}
