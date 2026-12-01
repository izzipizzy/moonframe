#![cfg(feature = "embed")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use {
    moonframe::{CheckOptions, Moonframe, RootPolicy, Severity, check_entry},
    std::path::Path,
};

#[test]
fn embedded_entry_passes_moonframe_check_without_errors() {
    let entry_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("embed");
    let options = CheckOptions {
        name: Some(moonbase::ENTRY_NAME.to_owned()),
        ..CheckOptions::default()
    };
    let diagnostics = check_entry(&entry_dir, &RootPolicy::default(), &options);
    let errors: Vec<_> = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(
        errors.is_empty(),
        "embedded entry reported errors:\n{}",
        errors
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[test]
fn install_registers_and_materializes_embedded_entry() {
    let dir = tempfile::tempdir().unwrap();
    let app = moonbase::install_with(
        Moonframe::new("test-host"),
        moonbase::EmbedOptions::new().vault(dir.path().join("vault")),
    );
    let entries = app.entry_handle();
    let cache = dir.path().join("cache");
    let errors = entries.set_files_dir(&cache);
    assert!(errors.is_empty(), "materialize errors: {errors:?}");
    let snapshot = entries.snapshot();
    let entry = snapshot
        .get(moonbase::ENTRY_NAME)
        .expect("moonbase:app entry should be registered");
    assert!(entry.mod_file().is_file());
    assert!(entry.style_file().is_file());
    assert!(entry.provider_dir().join("provider.toml").is_file());
    let components = entry.components();
    for required in [
        "journal-day",
        "journal-view",
        "library-view",
        "note-page",
        "outline-blocks",
        "workspace-view",
    ] {
        assert!(
            components.contains_key(required),
            "missing embedded component {required}"
        );
    }
}
