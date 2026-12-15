#![allow(clippy::unwrap_used, clippy::expect_used)]

#[cfg(unix)]
use crate::ops::{copy_into, unique_path};
use {
    crate::{
        Provider,
        dir::{MAX_ENTRIES, SortBy, expand_path, format_size, kind_label, read_directory},
        ops::trash_items,
        preview::read_preview,
    },
    serde_json::{Value, json},
    std::{fs, path::Path, time::Instant},
    tempfile::tempdir,
};

fn count_json_values(v: &Value) -> usize {
    match v {
        Value::Array(items) => 1 + items.iter().map(count_json_values).sum::<usize>(),
        Value::Object(map) => 1 + map.values().map(count_json_values).sum::<usize>(),
        _ => 1,
    }
}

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
fn untrusted_mod_cannot_access_paths_or_launch_apps() {
    let dir = tempdir().expect("tempdir");
    let file = dir.path().join("secret.txt");
    fs::write(&file, "top secret").unwrap();

    let mut provider = Provider {
        home: dir.path().to_path_buf(),
        active: dir.path().to_path_buf(),
        ..Provider::default()
    };

    for payload in [
        json!({ "open_dir": dir.path().to_string_lossy() }),
        json!({ "watch": [dir.path().to_string_lossy()] }),
        json!({ "preview": file.to_string_lossy() }),
        json!({ "open": file.to_string_lossy() }),
        json!({ "mkdir": { "name": "Nope" } }),
    ] {
        let err = provider.apply_message("untrusted", &payload).unwrap_err();
        assert!(
            err.contains("not permitted"),
            "expected refusal for {payload}"
        );
    }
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
    provider.writers.insert("browser".to_owned());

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
fn write_operations_and_trash_mutate_safely() {
    let dir = tempdir().expect("tempdir");
    let mut provider = Provider {
        home: dir.path().to_path_buf(),
        active: dir.path().to_path_buf(),
        ..Provider::default()
    };
    provider.writers.insert("browser".to_owned());

    provider
        .apply_message("browser", &json!({ "mkdir": { "name": "Docs" } }))
        .unwrap();
    provider
        .apply_message("browser", &json!({ "mkdir": { "name": "Docs" } }))
        .unwrap();
    assert!(dir.path().join("Docs").is_dir());
    assert!(dir.path().join("Docs 2").is_dir());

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

    // Test trash_items against an isolated temp Trash folder so tests never
    // depend on the host's OS or XDG_DATA_HOME.
    let trash_root = dir.path().join("Trash");
    let trash_files = trash_root.join("files");
    trash_items(std::slice::from_ref(&file), &trash_files).unwrap();
    assert!(!file.exists());
    assert!(trash_files.join("hello.txt").is_file());
    #[cfg(target_os = "linux")]
    assert!(trash_root.join("info/hello.txt.trashinfo").is_file());

    // Trashing an ancestor folder of Trash must be refused instead of copying
    // the folder into itself.
    let err = trash_items(std::slice::from_ref(&trash_root), &trash_files).unwrap_err();
    assert!(err.contains("contains Trash"));
}

#[cfg(unix)]
#[test]
fn copy_preserves_private_directory_and_file_permissions() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = tempdir().expect("tempdir");
    let src_dir = dir.path().join("private");
    let dst_root = dir.path().join("dst");
    fs::create_dir(&src_dir).unwrap();
    fs::create_dir(&dst_root).unwrap();
    let secret = src_dir.join("key.txt");
    fs::write(&secret, "secret").unwrap();
    fs::set_permissions(&secret, fs::Permissions::from_mode(0o600)).unwrap();
    fs::set_permissions(&src_dir, fs::Permissions::from_mode(0o700)).unwrap();

    copy_into(std::slice::from_ref(&src_dir), &dst_root).unwrap();
    let copied_dir = dst_root.join("private");
    let copied_file = copied_dir.join("key.txt");
    assert_eq!(
        fs::metadata(&copied_dir).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert_eq!(
        fs::metadata(&copied_file).unwrap().permissions().mode() & 0o777,
        0o600
    );
}

#[cfg(unix)]
#[test]
fn copy_avoids_dangling_symlinks_and_preserves_source_symlinks() {
    use std::os::unix::fs::symlink;

    let dir = tempdir().expect("tempdir");
    let src_dir = dir.path().join("src");
    let dst_dir = dir.path().join("dst");
    fs::create_dir(&src_dir).unwrap();
    fs::create_dir(&dst_dir).unwrap();

    // Plant a dangling symlink in destination; unique_path must NOT reuse its name.
    let escaped = dir.path().join("escaped.txt");
    let planted = dst_dir.join("report.txt");
    symlink(&escaped, &planted).unwrap();
    assert_eq!(
        unique_path(&dst_dir, "report.txt"),
        dst_dir.join("report 2.txt")
    );

    let src_file = src_dir.join("report.txt");
    fs::write(&src_file, "safe").unwrap();
    copy_into(std::slice::from_ref(&src_file), &dst_dir).unwrap();
    assert!(
        !escaped.exists(),
        "copy must never write through a planted symlink"
    );
    assert!(dst_dir.join("report 2.txt").is_file());

    // Copying a symlink must preserve it as a symlink rather than dereferencing.
    let src_link = src_dir.join("alias.txt");
    symlink(&src_file, &src_link).unwrap();
    copy_into(std::slice::from_ref(&src_link), &dst_dir).unwrap();
    let dst_link = dst_dir.join("alias.txt");
    assert!(
        fs::symlink_metadata(&dst_link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read_link(&dst_link).unwrap(), src_file);
}

#[test]
fn large_folder_stays_within_publish_budget_and_reports_timing() {
    let dir = tempdir().expect("tempdir");
    for i in 0..800 {
        fs::write(dir.path().join(format!("file-{i:04}.txt")), "x").unwrap();
    }

    let start = Instant::now();
    let listing = read_directory(dir.path(), false, SortBy::Name, false);
    let elapsed = start.elapsed();

    let entries = listing["entries"].as_array().unwrap();
    assert_eq!(entries.len(), MAX_ENTRIES);
    assert_eq!(listing["truncated"], true);
    let total_values = count_json_values(&listing);
    assert!(
        total_values < 6000,
        "directory payload ({total_values} values) must stay well under host 10,000-value cap"
    );
    eprintln!(
        "moonframe-fs large-folder benchmark (800 files -> {MAX_ENTRIES} entries, {total_values} JSON values): {:.2} ms",
        elapsed.as_secs_f64() * 1000.0
    );
}
