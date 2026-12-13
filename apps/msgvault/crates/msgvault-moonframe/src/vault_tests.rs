use {crate::vault::*, moonframe::moonframe_core::Data as D};

/// A vault on the demo archive, its cache in a temporary folder.
fn demo() -> (tempfile::TempDir, Vault) {
    let dir = tempfile::tempdir().unwrap();
    let mut vault = Vault::new();
    vault.cache = dir.path().to_path_buf();
    vault.view = View::default();
    let data = dir.path().join("demo");
    mv::fixture::generate(&data, Utc::now()).unwrap();
    let location = ArchiveLocation::load(&data).unwrap();
    vault.archive = Ok(Archive {
        backend: mv::open(&location, &BackendChoice::Sqlite).unwrap(),
        sample: true,
        database: Some(data.join("msgvault.db")),
    });
    vault.seen = vault.signature();
    (dir, vault)
}

#[test]
fn publishes_the_inbox_and_opens_a_thread() {
    let (_dir, mut vault) = demo();
    let snapshot = vault.snapshot().unwrap();
    assert_eq!(snapshot["available"], true);
    assert_eq!(snapshot["backend"], "Sample");
    let rows = snapshot["list"]["rows"].as_array().unwrap();
    assert!(!rows.is_empty(), "the demo inbox has mail");
    let id = rows[0]["id"].as_i64().unwrap();

    vault.handle("list", &D::map([("open", D::from(id))]));
    let snapshot = vault.snapshot().unwrap();
    let thread = &snapshot["thread"];
    assert_eq!(thread["id"], id);
    assert!(!thread["messages"].as_array().unwrap().is_empty());
}

#[test]
fn searches_and_lists_every_attachment() {
    let (_dir, mut vault) = demo();
    vault.handle("titlebar", &D::map([("query", D::from("has:attachment"))]));
    let snapshot = vault.snapshot().unwrap();
    assert_eq!(snapshot["list"]["title"], "Search");

    vault.handle("sidebar", &D::map([("mailbox", D::from("files"))]));
    let snapshot = vault.snapshot().unwrap();
    let files = &snapshot["files"];
    assert!(
        !files["rows"].as_array().unwrap().is_empty(),
        "the demo archive has files"
    );
    assert_eq!(files["kinds"][0]["id"], "all");
}

#[test]
fn only_the_reader_and_list_may_open_files() {
    let (dir, mut vault) = demo();
    vault.handle("sidebar", &D::map([("mailbox", D::from("files"))]));
    let snapshot = vault.snapshot().unwrap();
    let id = snapshot["files"]["rows"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    vault.handle("sidebar", &D::map([("save_file", D::from(id.as_str()))]));
    assert!(
        vault.notice.is_none(),
        "a mod other than reader or list was obeyed"
    );
    let _ = dir;
}

#[test]
fn scrambled_nothing_real_reaches_the_views() {
    let (_dir, mut vault) = demo();
    let plain = vault.snapshot().unwrap();
    let id = plain["list"]["rows"][0]["id"].as_i64().unwrap();
    vault.handle("list", &D::map([("open", D::from(id))]));
    let real = vault.snapshot().unwrap().to_string();
    for known in [
        "Priya",
        "Raman",
        "migration",
        "lumen.dev",
        "Atlas",
        "atlas-roadmap",
    ] {
        assert!(real.contains(known), "the demo archive has {known}");
    }

    vault.handle("titlebar", &D::map([("scramble", D::from("toggle"))]));
    let scrambled = vault.snapshot().unwrap();
    assert_eq!(scrambled["scrambled"], true);
    assert!(scrambled["thread"]["messages"][0]["html"].is_null());
    let text = scrambled.to_string();
    for known in [
        "Priya",
        "Raman",
        "migration",
        "lumen.dev",
        "Atlas",
        "atlas-roadmap",
    ] {
        assert!(!text.contains(known), "{known} shown while scrambled");
    }
    // The same people, scrambled the same way, and kept across launches.
    assert_eq!(text, vault.snapshot().unwrap().to_string());
    assert!(View::read(&vault.cache.join("view.json")).scramble);

    // A made-up label opens the real one.
    let label = scrambled["labels"][0]["name"].as_str().unwrap().to_owned();
    vault.handle(
        "sidebar",
        &D::map([("mailbox", D::from(format!("label:{label}")))]),
    );
    assert!(
        vault
            .real_labels
            .values()
            .any(|real| vault.view.mailbox == format!("label:{real}"))
    );
    let listed = vault.snapshot().unwrap();
    assert_eq!(listed["mailbox"], format!("label:{label}"));
    assert!(!listed["list"]["rows"].as_array().unwrap().is_empty());
}

/// The words of everything the archive's people wrote or are called,
/// as published: who, subjects, text, files, labels and accounts.
fn content_words(snapshot: &Value, into: &mut BTreeSet<String>) {
    let mut texts: Vec<String> = Vec::new();
    let strings = |value: &Value, keys: &[&str], texts: &mut Vec<String>| {
        for key in keys {
            if let Some(text) = value[*key].as_str() {
                texts.push(text.to_owned());
            }
        }
    };
    let each = |value: &Value| value.as_array().cloned().unwrap_or_default();
    let rows = each(&snapshot["list"]["rows"]);
    let labels = each(&snapshot["labels"]);
    let accounts = each(&snapshot["accounts"]);
    let messages = each(&snapshot["thread"]["messages"]);
    let files: Vec<Value> = messages.iter().flat_map(|m| each(&m["files"])).collect();
    for row in &rows {
        strings(row, &["title", "subject", "snippet"], &mut texts);
    }
    for label in &labels {
        strings(label, &["name", "title"], &mut texts);
    }
    for account in &accounts {
        strings(account, &["title", "identifier"], &mut texts);
    }
    for message in &messages {
        strings(
            message,
            &["from", "address", "to", "cc", "snippet", "body"],
            &mut texts,
        );
    }
    for file in &files {
        strings(file, &["name", "from", "subject"], &mut texts);
    }
    strings(&snapshot["thread"], &["subject"], &mut texts);
    strings(&snapshot["header"], &["title", "subtitle"], &mut texts);
    for text in texts {
        into.extend(
            text.split(|c: char| !c.is_alphanumeric())
                // Random replacement digits can coincide with numbers
                // elsewhere in the archive. Compare words here; numeric
                // scrambling is covered by scramble's keyed text tests.
                .filter(|word| {
                    word.chars().count() >= 3 && word.chars().any(char::is_alphabetic)
                })
                .map(str::to_lowercase),
        );
    }
}

#[test]
fn a_scrambled_screen_shows_no_word_of_the_archive() {
    let (_dir, mut vault) = demo();
    // Compare the whole archive with a reproducible mask. With a random
    // key, "19th" can turn into "24a" and match the unrelated seat "24A".
    vault.key = [7; 32];
    vault.handle("sidebar", &D::map([("mailbox", D::from("all"))]));
    let ids: Vec<i64> = vault.snapshot().unwrap()["list"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|row| row["id"].as_i64())
        .collect();
    assert!(ids.len() > 20, "the demo archive has mail");
    let (mut real, mut shown) = (BTreeSet::new(), BTreeSet::new());
    for scramble in [false, true] {
        if scramble {
            vault.handle("titlebar", &D::map([("scramble", D::from("toggle"))]));
        }
        for id in &ids {
            vault.handle("list", &D::map([("open", D::from(*id))]));
            let snapshot = vault.snapshot().unwrap();
            content_words(
                &snapshot,
                if scramble {
                    &mut shown
                } else {
                    &mut real
                },
            );
        }
    }
    // What may show: the made-up words, the app's own (a source's
    // kind, "no subject", "All Accounts"), and a file's extension,
    // kept so it still reads as its type.
    let allowed: BTreeSet<String> = crate::scramble::vocabulary()
        .chain(
            [
                "all", "accounts", "sources", "subject", "gmail", "imap", "whatsapp", "slack",
                "calendar", "imessage", "email", "unknown", "fwd", "pdf", "png", "jpg", "jpeg",
                "csv", "ics", "txt", "zip", "doc", "docx",
            ]
            .map(str::to_owned),
        )
        .collect();
    let leaked: Vec<&String> = real
        .intersection(&shown)
        .filter(|word| !allowed.contains(*word))
        .collect();
    assert!(
        real.len() > 200,
        "the demo archive has {} words",
        real.len()
    );
    assert!(leaked.is_empty(), "shown while scrambled: {leaked:?}");
}

/// Writes a copy of the newest inbox message, dated now, as a sync
/// would; returns its id.
fn sync_one(vault: &Vault) -> i64 {
    let database = vault.archive.as_ref().unwrap().database.clone().unwrap();
    let db = rusqlite::Connection::open(database).unwrap();
    let newest: i64 = db
        .query_row(
            "SELECT m.id FROM messages m JOIN message_labels ml ON ml.message_id = m.id
             JOIN labels l ON l.id = ml.label_id WHERE l.name = 'INBOX'
             ORDER BY m.sent_at DESC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let columns: Vec<String> = db
        .prepare("SELECT name FROM pragma_table_info('messages')")
        .unwrap()
        .query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .map(Result::unwrap)
        .filter(|name| !matches!(name.as_str(), "id" | "sent_at" | "source_message_id"))
        .map(|name| format!("\"{name}\""))
        .collect();
    let columns = columns.join(", ");
    let id = 9_000_001;
    db.execute_batch(&format!(
        "INSERT INTO messages (id, sent_at, source_message_id, {columns})
           SELECT {id}, datetime('now', '+1 minute'), 'synced', {columns} FROM messages WHERE id = {newest};
         INSERT INTO message_labels (message_id, label_id)
           SELECT {id}, label_id FROM message_labels WHERE message_id = {newest};"
    ))
    .unwrap();
    id
}

#[test]
fn a_sync_is_seen_and_its_rows_come_in_fresh() {
    let (_dir, mut vault) = demo();
    let before = vault.snapshot().unwrap();
    assert!(!vault.synced(), "nothing was written yet");
    let id = sync_one(&vault);
    assert!(vault.synced(), "the write was not seen");
    vault.read = Cache::default();
    let after = vault.snapshot().unwrap();
    let first = &after["list"]["rows"][0];
    assert_eq!(first["id"], id, "the synced message leads the inbox");
    assert_eq!(first["fresh"], true);
    assert_eq!(after["list"]["key"], before["list"]["key"], "the same list");
    // Rows already shown are not fresh, and a new list has none.
    assert!(after["list"]["rows"][1]["fresh"].is_null());
    vault.handle("sidebar", &D::map([("mailbox", D::from("all"))]));
    let other = vault.snapshot().unwrap();
    assert!(
        other["list"]["rows"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["fresh"].is_null())
    );
}

#[test]
fn show_more_reads_the_next_page() {
    let (_dir, mut vault) = demo();
    vault.handle("sidebar", &D::map([("mailbox", D::from("all"))]));
    let first = vault.snapshot().unwrap()["list"]["rows"]
        .as_array()
        .unwrap()
        .len();
    assert!(first <= ROWS as usize);
    vault.handle("list", &D::map([("more", D::from(true))]));
    let more = vault.snapshot().unwrap()["list"]["rows"]
        .as_array()
        .unwrap()
        .len();
    assert!(more >= first);
    assert_eq!(vault.pages, 2);
}

#[test]
fn folds_a_conversation_into_its_newest_row() {
    let message = |id, conversation, unread| MessageSummary {
        id: mv::MessageId(id),
        conversation_id: Some(mv::ConversationId(conversation)),
        account_id: None,
        subject: String::new(),
        snippet: String::new(),
        from: mv::Address::default(),
        sent_at: None,
        labels: Vec::new(),
        has_attachments: false,
        unread,
        starred: false,
        message_type: String::new(),
        thread_count: None,
        size_bytes: 0,
        removed_upstream: false,
    };
    let rows = by_conversation(vec![
        message(3, 1, false),
        message(2, 1, true),
        message(1, 2, false),
    ]);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].id.0, 3);
    assert!(rows[0].unread);
}
