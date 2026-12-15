#![allow(clippy::unwrap_used, clippy::expect_used)]

use {
    crate::{
        Provider,
        dir::{SortBy, expand_path, format_size, kind_label, read_directory},
        preview::read_preview,
    },
    serde_json::json,
    std::{fs, path::Path},
    tempfile::tempdir,
};

#[test]
fn lists_folders_first_and_filters_hidden_entries() {
    let dir = tempdir().expect("tempdir");
    fs::create_dir(dir.path().join("Beta")).unwrap();
    fs::create_dir(dir.path().join("Alpha")).unwrap();
    fs::write(dir.path().join("zeta.txt"), "hello").unwrap();
    fs::write(dir.path().join(".secret"), "shh").unwrap();

    let visible = read_directory(dir.path(), false, SortBy::Name, false);
    let names: Vec<&str> = visible["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, vec!["Alpha", "Beta", "zeta.txt"]);

    let with_hidden = read_directory(dir.path(), true, SortBy::Name, false);
    let hidden_names: Vec<&str> = with_hidden["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap())
        .collect();
    assert_eq!(hidden_names, vec!["Alpha", "Beta", ".secret", "zeta.txt"]);
}

#[test]
fn sorts_by_size_and_descending() {
    let dir = tempdir().expect("tempdir");
    fs::write(dir.path().join("small.txt"), "a").unwrap();
    fs::write(dir.path().join("large.txt"), "a".repeat(2048)).unwrap();
    fs::write(dir.path().join("medium.txt"), "a".repeat(128)).unwrap();

    let asc = read_directory(dir.path(), false, SortBy::Size, false);
    let asc_names: Vec<&str> = asc["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap())
        .collect();
    assert_eq!(asc_names, vec!["small.txt", "medium.txt", "large.txt"]);

    let desc = read_directory(dir.path(), false, SortBy::Size, true);
    let desc_names: Vec<&str> = desc["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap())
        .collect();
    assert_eq!(desc_names, vec!["large.txt", "medium.txt", "small.txt"]);
}

#[test]
fn formats_sizes_and_kinds() {
    assert_eq!(format_size(512), "512 B");
    assert_eq!(format_size(2400), "2.4 KB");
    assert_eq!(format_size(1_500_000), "1.5 MB");
    assert_eq!(kind_label(true, false, None), "Folder");
    assert_eq!(kind_label(false, true, Some("txt")), "Alias");
    assert_eq!(kind_label(false, false, Some("luau")), "Luau Script");
}

#[test]
fn reads_text_and_binary_previews() {
    let dir = tempdir().expect("tempdir");
    let text_file = dir.path().join("note.md");
    fs::write(&text_file, "# Hello\nworld").unwrap();
    let preview = read_preview(&text_file);
    assert_eq!(preview["preview_kind"], "text");
    assert_eq!(preview["text"], "# Hello\nworld");

    let bin_file = dir.path().join("blob.bin");
    fs::write(&bin_file, [0u8, 1, 2, 3]).unwrap();
    let bin_preview = read_preview(&bin_file);
    assert_eq!(bin_preview["preview_kind"], "binary");
    assert!(bin_preview["text"].is_null());
}

#[test]
fn expands_tilde_paths() {
    let home = Path::new("/Users/tester");
    assert_eq!(expand_path("~", home), home);
    assert_eq!(
        expand_path("~/Documents", home),
        Path::new("/Users/tester/Documents")
    );
    assert_eq!(expand_path("/tmp", home), Path::new("/tmp"));
}

#[test]
fn provider_message_updates_state() {
    let dir = tempdir().expect("tempdir");
    let sub = dir.path().join("sub");
    fs::create_dir(&sub).unwrap();
    fs::write(sub.join("a.txt"), "hi").unwrap();

    let mut provider = Provider {
        home: dir.path().to_path_buf(),
        active: dir.path().to_path_buf(),
        ..Provider::default()
    };

    assert!(
        provider
            .apply_message(
                "browser",
                &json!({
                    "open_dir": sub.to_string_lossy(),
                    "show_hidden": true,
                    "sort": "size",
                    "descending": true,
                }),
            )
            .unwrap()
    );
    assert_eq!(provider.active, sub);
    assert!(provider.show_hidden);
    assert_eq!(provider.sort, SortBy::Size);
    assert!(provider.descending);

    let err = provider
        .apply_message(
            "browser",
            &json!({ "open_dir": sub.join("missing").to_string_lossy() }),
        )
        .unwrap_err();
    assert!(err.contains("not a folder"));
}

#[test]
fn write_operations_require_writer_and_mutate_safely() {
    let dir = tempdir().expect("tempdir");
    let trash = dir.path().join(".Trash");
    let mut provider = Provider {
        home: dir.path().to_path_buf(),
        active: dir.path().to_path_buf(),
        ..Provider::default()
    };

    // Unlisted sender is refused.
    let err = provider
        .apply_message("untrusted", &json!({ "mkdir": { "name": "Nope" } }))
        .unwrap_err();
    assert!(err.contains("not permitted"));

    provider.writers.insert("browser".to_owned());

    // mkdir creates unique folder names.
    provider
        .apply_message("browser", &json!({ "mkdir": { "name": "Docs" } }))
        .unwrap();
    provider
        .apply_message("browser", &json!({ "mkdir": { "name": "Docs" } }))
        .unwrap();
    assert!(dir.path().join("Docs").is_dir());
    assert!(dir.path().join("Docs 2").is_dir());

    // rename
    provider
        .apply_message(
            "browser",
            &json!({
                "rename": {
                    "path": dir.path().join("Docs 2").to_string_lossy(),
                    "name": "Notes",
                }
            }),
        )
        .unwrap();
    assert!(dir.path().join("Notes").is_dir());

    // duplicate + move + trash
    let file = dir.path().join("hello.txt");
    fs::write(&file, "hello").unwrap();
    provider
        .apply_message("browser", &json!({ "duplicate": file.to_string_lossy() }))
        .unwrap();
    let copy_file = dir.path().join("hello copy.txt");
    assert!(copy_file.is_file());

    provider
        .apply_message(
            "browser",
            &json!({
                "move": {
                    "sources": [copy_file.to_string_lossy()],
                    "dest_dir": dir.path().join("Docs").to_string_lossy(),
                }
            }),
        )
        .unwrap();
    assert!(dir.path().join("Docs/hello copy.txt").is_file());
    assert!(!copy_file.exists());

    provider
        .apply_message("browser", &json!({ "trash": [file.to_string_lossy()] }))
        .unwrap();
    assert!(!file.exists());
    assert!(trash.join("hello.txt").is_file());
}
