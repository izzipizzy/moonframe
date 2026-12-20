use crate::vault::*;

impl Vault {
    /// Everything the views show, as `app.vault`.
    pub(super) fn snapshot(&mut self) -> Result<Value, String> {
        let backend = self.backend()?;
        let sample = self.archive.as_ref().is_ok_and(|archive| archive.sample);
        let now = Local::now();
        let fail = |error: mv::Error| error.to_string();

        let mut clock = Clock {
            last: Some(Instant::now()),
            laps: Vec::new(),
        };
        if self.read.accounts.is_none() {
            let accounts = backend.accounts().map_err(fail)?;
            let stats = backend.stats().map_err(fail)?;
            self.read.accounts = Some((accounts, stats));
            clock.lap("accounts");
        }
        let (accounts, stats) = self.read.accounts.clone().unwrap_or_default();
        if !accounts
            .iter()
            .any(|account| account.id.0 == self.view.account)
        {
            self.view.account = 0;
        }
        let account = (self.view.account != 0).then_some(AccountId(self.view.account));
        let current = accounts.iter().find(|a| Some(a.id) == account);

        if self
            .read
            .sidebar
            .as_ref()
            .is_none_or(|(key, ..)| *key != account)
        {
            let counts = backend.mailbox_counts(account).map_err(fail)?;
            clock.lap("counts");
            let labels = backend.labels(account).map_err(fail)?;
            clock.lap("labels");
            self.read.sidebar = Some((account, counts, labels));
        }
        let (_, counts, labels) = self.read.sidebar.clone().unwrap_or_default();
        let colors: HashMap<&str, Option<&str>> = labels
            .iter()
            .map(|label| (label.name.as_str(), label.color.as_deref()))
            .collect();
        let mask = self.mask();
        self.real_labels = labels
            .iter()
            .filter(|label| mask.on && label.kind == LabelKind::User)
            .map(|label| (mask.label(&label.name), label.name.clone()))
            .collect();
        let entry = |label: &mv::Label| {
            let title = match label.kind {
                LabelKind::User => mask.label(&label.display_name()),
                _ => label.display_name(),
            };
            json!({
                "name": if label.kind == LabelKind::User { mask.label(&label.name) } else { label.name.clone() },
                "title": title, "count": label.count,
                "color": format::label_color(&label.name, label.color.as_deref()),
            })
        };
        let shown = |kind: LabelKind| {
            labels
                .iter()
                .filter(move |label| label.kind == kind && label.count > 0)
                .map(entry)
                .collect::<Vec<_>>()
        };
        let mut kinds: Vec<&(String, u64)> = counts
            .kinds
            .iter()
            .filter(|(kind, count)| !matches!(kind.as_str(), "" | "email") && *count > 0)
            .collect();
        kinds.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let mut archive: Vec<Value> = kinds
            .iter()
            .map(|(kind, count)| {
                json!({
                    "id": format!("kind:{kind}"), "title": mv::display_kind(kind),
                    "icon": format::kind_icon(kind), "count": count,
                })
            })
            .collect();
        if counts.removed_upstream > 0 {
            archive.push(json!({
                "id": "removed", "title": "Removed Upstream", "icon": "cloud-off",
                "count": counts.removed_upstream,
            }));
        }

        let header = match current {
            Some(account) => json!({
                "title": mask.name(account.title()),
                "subtitle": format!("{} · {}", account_kind(account), mask.address(&account.identifier)),
                "icon": format::account_icon(&account.kind),
            }),
            None => json!({
                "title": "All Accounts",
                "subtitle": format::plural(accounts.len() as u64, "source", "sources"),
                "icon": "archive",
            }),
        };

        let query = self.view.query.trim().to_owned();
        let list = match self.view.mailbox() {
            None if query.is_empty() => {
                json!({ "title": "All Attachments", "subtitle": "", "rows": [] })
            },
            mailbox => {
                let key = (self.view.mailbox.clone(), self.view.account, query.clone());
                let same_list = self.listed.as_ref() == Some(&key);
                if !same_list {
                    self.pages = 1;
                    self.fresh.clear();
                }
                if self
                    .read
                    .list
                    .as_ref()
                    .is_none_or(|(cached, ..)| *cached != key)
                {
                    let page = backend
                        .messages(&MessageQuery {
                            mailbox: mailbox.clone().unwrap_or_default(),
                            account,
                            search: (!query.is_empty()).then(|| query.clone()),
                            offset: 0,
                            limit: ROWS * self.pages,
                        })
                        .map_err(fail)?;
                    let rows = by_conversation(page.messages);
                    // Rows new to a list already shown came by a sync.
                    if same_list && !self.shown.is_empty() {
                        let arrived = Instant::now();
                        for row in rows.iter().filter(|row| !self.shown.contains(&row.id.0)) {
                            self.fresh.insert(row.id.0, arrived);
                        }
                    }
                    self.shown = rows.iter().map(|row| row.id.0).collect();
                    self.listed = Some(key.clone());
                    for message in &rows {
                        self.known.insert(message.id.0, message.clone());
                    }
                    self.read.list = Some((key.clone(), rows, page.has_more));
                    clock.lap("list");
                }
                let (_, rows, has_more) = self.read.list.clone().unwrap_or_default();
                let mut subtitle = if query.is_empty() {
                    format::plural(rows.len() as u64, "conversation", "conversations")
                } else {
                    format!(
                        "{} for “{}”",
                        format::plural(rows.len() as u64, "result", "results"),
                        mask.text(&query)
                    )
                };
                if let Some(account) = current {
                    subtitle = format!("{subtitle} · {}", mask.name(account.title()));
                }
                if has_more {
                    subtitle.push('+');
                }
                json!({
                    "title": if query.is_empty() {
                        match mailbox.unwrap_or_default() {
                            Mailbox::Label(name) if mv::Label::classify(&name, None) == LabelKind::User => {
                                mask.label(&mv::display_label(&name))
                            },
                            other => other.title(),
                        }
                    } else {
                        "Search".into()
                    },
                    "subtitle": subtitle,
                    "key": format!("{:x}", list_key(&key, mask.on)),
                    "more": has_more,
                    "rows": rows
                        .iter()
                        .map(|m| {
                            let mut row = row(m, now, &colors, mask);
                            if self.fresh.contains_key(&m.id.0) {
                                row["fresh"] = Value::Bool(true);
                            }
                            row
                        })
                        .collect::<Vec<_>>(),
                })
            },
        };
        clock.lap("rows");

        let open = self.view.open;
        if open != 0 && self.read.thread.as_ref().is_none_or(|(id, _)| *id != open) {
            self.read.thread = match self.known.get(&open).map(|summary| backend.thread(summary)) {
                Some(Ok(thread)) => Some((open, thread)),
                Some(Err(error)) => {
                    tracing::warn!(%error, "vault: cannot read the thread");
                    None
                },
                None => None,
            };
            clock.lap("thread");
        }
        let thread = match (self.read.thread.clone(), self.known.get(&open).cloned()) {
            (Some((id, thread)), Some(summary)) if id == open => {
                Some(self.thread(&thread, &summary, &accounts, &colors))
            },
            _ => None,
        };
        clock.lap("reader");
        let files =
            (self.view.mailbox == "files" && query.is_empty()).then(|| self.browser(&backend, now));
        if files.is_some() {
            clock.lap("files");
        }
        self.clock = clock;
        let info = backend.describe();
        Ok(json!({
            "available": true,
            "sample": sample,
            "scrambled": mask.on,
            "backend": if sample {
                "Sample"
            } else if info.kind == BackendKind::Daemon {
                "Daemon"
            } else {
                "SQLite"
            },
            "location": if sample {
                "demo archive".to_owned()
            } else if mask.on {
                String::new()
            } else {
                tilde(&info.location)
            },
            "stats": {
                "messages": format::plural(stats.total_messages, "message", "messages"),
                "threads": format::plural(stats.total_threads, "thread", "threads"),
                "attachments": format::plural(stats.total_attachments, "attachment", "attachments"),
                "size": format::bytes(stats.database_size_bytes),
            },
            "header": header,
            "accounts": accounts.iter().map(|account| json!({
                "id": account.id.0, "title": mask.name(account.title()), "kind": account_kind(account),
                "identifier": mask.address(&account.identifier), "icon": format::account_icon(&account.kind),
                "count": account.message_count,
            })).collect::<Vec<_>>(),
            "account": self.view.account,
            "counts": {
                "inbox": counts.inbox_unread, "starred": counts.starred, "drafts": counts.drafts,
                "all": counts.all_mail, "attachments": counts.attachments,
                "removed": counts.removed_upstream,
            },
            "labels": shown(LabelKind::User),
            "categories": shown(LabelKind::Category),
            "archive": archive,
            "mailbox": match self.view.mailbox.strip_prefix("label:") {
                Some(name) if mask.on && mv::Label::classify(name, None) == LabelKind::User => {
                    format!("label:{}", mask.label(name))
                },
                _ => self.view.mailbox.clone(),
            },
            "query": query,
            "list": list,
            "selected": self.view.open,
            "thread": thread,
            "total_files": stats.total_attachments,
            "files": files,
            "notice": self.notice,
        }))
    }

    /// The open conversation, oldest first.
    pub(super) fn thread(
        &mut self,
        thread: &mv::Thread,
        first: &MessageSummary,
        accounts: &[Account],
        colors: &HashMap<&str, Option<&str>>,
    ) -> Value {
        let mask = self.mask();
        let chat = thread.messages.iter().any(|m| !m.summary.is_email());
        let mut labels: Vec<Value> = Vec::new();
        let mut seen = HashSet::new();
        for message in &thread.messages {
            for chip in chips(&message.summary, usize::MAX, colors, mask) {
                if seen.insert(chip["title"].as_str().unwrap_or_default().to_owned()) {
                    labels.push(chip);
                }
            }
        }
        let mut meta = vec![format::plural(
            thread.total.max(thread.messages.len() as u64),
            "message",
            "messages",
        )];
        if chat {
            meta.insert(0, mv::display_kind(&first.message_type));
        }
        if let Some(account) = accounts.iter().find(|a| Some(a.id) == first.account_id) {
            let title = mask.name(account.title());
            if !meta.contains(&title) {
                meta.push(title);
            }
        }
        let subject = if thread.subject.trim().is_empty() {
            "(no subject)".to_owned()
        } else {
            mask.text(&thread.subject)
        };
        let messages: Vec<Value> = thread
            .messages
            .iter()
            .map(|message| self.message(message))
            .collect();
        json!({
            "id": first.id.0,
            "subject": subject,
            "chat": chat,
            "meta": meta.join(" · "),
            "labels": labels,
            "messages": messages,
        })
    }

    pub(super) fn message(&mut self, detail: &MessageDetail) -> Value {
        let summary = &detail.summary;
        self.known.insert(summary.id.0, summary.clone());
        let mask = self.mask();
        let sender = mask.name(&person(summary));
        let initials = format::initials(&sender);
        let body = detail
            .body_text
            .clone()
            .filter(|text| !text.trim().is_empty())
            .or_else(|| detail.body_html.as_deref().map(page::html_to_text))
            .unwrap_or_else(|| summary.snippet.clone());
        let names = |people: &[mv::Address]| {
            people
                .iter()
                .map(|person| mask.name(person.label()))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let files: Vec<Value> = detail
            .attachments
            .iter()
            .filter(|attachment| !attachment.inline)
            .map(|attachment| {
                let file = File {
                    attachment: attachment.clone(),
                    message: summary.clone(),
                };
                self.files.insert(file.id(), file.clone());
                self.card(&file, None)
            })
            .collect();
        let html = detail
            .body_html
            .as_deref()
            // Scrambled, mail shows as its made-up text: a page would be real.
            .filter(|_| summary.is_email() && !mask.on)
            .map(|html| self.html(summary.id.0, html));
        json!({
            "id": summary.id.0,
            "from": sender,
            "address": if person(summary) != summary.from.address { mask.address_of(&person(summary), &summary.from.address) } else { String::new() },
            "to": names(&detail.to),
            "cc": names(&detail.cc),
            "date": format::full_date(summary.sent_at),
            "time": summary.sent_at.map(format::clock).unwrap_or_default(),
            "snippet": mask.text(&page::clean(&summary.snippet)),
            "body": mask.text(body.trim_end()),
            "mine": detail.is_from_me,
            "starred": summary.starred,
            "attachments": summary.has_attachments,
            "initials": initials,
            "hue": format::hue(&initials),
            "files": files,
            "html": html,
        })
    }

    /// The rendered form of a message with an HTML part: a page for each
    /// look, with remote pictures only once the user let them load.
    pub(super) fn html(&self, id: i64, html: &str) -> Value {
        let remote = page::remote_content(html);
        let allowed = remote && self.view.remote.contains(&id);
        let dir = self.cache.join("html");
        let url = |dark| {
            page::write(&dir, id, html, dark, allowed)
                .map(|file| format!("file://{}", file.display()))
                .inspect_err(|error| tracing::warn!(%error, "vault: cannot write a page"))
                .ok()
        };
        json!({
            "light": url(false),
            "dark": url(true),
            "height": page::height(html),
            "remote": remote,
            "allowed": allowed,
        })
    }

    /// The attachments browser: every file, filtered by kind and a search.
    pub(super) fn browser(&mut self, backend: &Arc<dyn Backend>, now: DateTime<Local>) -> Value {
        if self.browser.is_none() {
            self.browser = Some(self.read_files(backend));
        }
        let account = self.view.account;
        let all: Vec<File> = self
            .browser
            .iter()
            .flatten()
            .filter_map(|id| self.files.get(id))
            .filter(|file| account == 0 || file.message.account_id == Some(AccountId(account)))
            .cloned()
            .collect();
        let mut kinds = vec![json!({ "id": "all", "title": "All", "count": all.len() })];
        for (id, title, _) in format::FILE_KINDS {
            let count = all.iter().filter(|file| file.kind() == id).count();
            if count > 0 {
                kinds.push(json!({ "id": id, "title": title, "count": count }));
            }
        }
        let mut kind = self.view.fkind.clone();
        if !kinds.iter().any(|entry| entry["id"] == kind.as_str()) {
            kind = "all".into();
        }
        let query = self.view.fquery.to_lowercase();
        let rows: Vec<&File> = all
            .iter()
            .filter(|file| kind == "all" || file.kind() == kind)
            .filter(|file| {
                query.is_empty()
                    || format!(
                        "{} {} {}",
                        file.attachment.filename,
                        person(&file.message),
                        file.message.subject
                    )
                    .to_lowercase()
                    .contains(&query)
            })
            .collect();
        let size: u64 = rows.iter().map(|file| file.attachment.size_bytes).sum();
        let more = rows.len() > ROWS as usize;
        let cards: Vec<Value> = rows
            .iter()
            .take(ROWS as usize)
            .map(|file| self.card(file, Some(now)))
            .collect();
        let selected = all.iter().find(|file| file.id() == self.view.file);
        json!({
            "title": "All Attachments",
            "subtitle": format!(
                "{}{} · {}",
                format::plural(cards.len() as u64, "file", "files"),
                if more { "+" } else { "" },
                format::bytes(size)
            ),
            "kinds": kinds,
            "kind": kind,
            "query": self.view.fquery,
            "rows": cards,
            "selected": selected.map(File::id).unwrap_or_default(),
            "file": selected.map(|file| self.card(file, None)),
        })
    }

    /// The newest messages with attachments, read thread by thread: the
    /// archive's files, newest first, by id.
    pub(super) fn read_files(&mut self, backend: &Arc<dyn Backend>) -> Vec<String> {
        let page = backend.messages(&MessageQuery {
            mailbox: Mailbox::Attachments,
            account: None,
            search: None,
            offset: 0,
            limit: FILE_MESSAGES,
        });
        let mut found: Vec<File> = Vec::new();
        let mut read = HashSet::new();
        for summary in page.map(|page| page.messages).unwrap_or_default() {
            let key = summary.conversation_id.map_or(-summary.id.0, |c| c.0);
            if !read.insert(key) {
                continue;
            }
            let Ok(thread) = backend.thread(&summary) else {
                continue;
            };
            for detail in thread.messages {
                self.known
                    .insert(detail.summary.id.0, detail.summary.clone());
                for attachment in detail.attachments.into_iter().filter(|a| !a.inline) {
                    found.push(File {
                        attachment,
                        message: detail.summary.clone(),
                    });
                }
            }
        }
        found.sort_by(|a, b| {
            b.message
                .sent_at
                .cmp(&a.message.sent_at)
                .then_with(|| a.attachment.filename.cmp(&b.attachment.filename))
        });
        found.dedup_by_key(|file| file.attachment.id);
        found
            .into_iter()
            .map(|file| {
                let id = file.id();
                self.files.insert(id.clone(), file);
                id
            })
            .collect()
    }

    /// A file as the reader and the browser show it; dated for a list row
    /// when given `now`, in full otherwise.
    pub(super) fn card(&mut self, file: &File, now: Option<DateTime<Local>>) -> Value {
        let kind = file.kind();
        let (_, title, icon) = format::FILE_KINDS
            .iter()
            .find(|(id, ..)| *id == kind)
            .copied()
            .unwrap_or(("other", "Other", "file"));
        let name = if file.attachment.filename.is_empty() {
            "attachment".to_owned()
        } else {
            file.attachment.filename.clone()
        };
        let mask = self.mask();
        json!({
            "id": file.id(),
            "name": mask.file(&name),
            "size": if file.attachment.remote_url().is_some() {
                "Remote file".to_owned()
            } else {
                format::bytes(file.attachment.size_bytes)
            },
            "kind": kind,
            "type": title.strip_suffix('s').unwrap_or(title),
            "icon": icon,
            "thumb": if mask.on { None } else { self.thumbnail(file) },
            "from": mask.name(&person(&file.message)),
            "subject": mask.text(&file.message.subject),
            "message": file.message.id.0,
            "date": match now {
                Some(now) => format::list_date(file.message.sent_at, now),
                None => format::full_date(file.message.sent_at),
            },
        })
    }

    /// A picture attachment as a file in the image cache, for `ui.image`.
    pub(super) fn thumbnail(&mut self, file: &File) -> Option<String> {
        let attachment = &file.attachment;
        if file.kind() != "image"
            || attachment.size_bytes > THUMB_LIMIT
            || attachment.remote_url().is_some()
        {
            return None;
        }
        let name = attachment.filename.to_ascii_lowercase();
        // Only a known picture extension, never text from the message: a
        // MIME type such as `image/../../x` must not choose the path.
        const PICTURES: [&str; 9] = [
            "png", "jpg", "jpeg", "gif", "webp", "bmp", "tif", "tiff", "heic",
        ];
        let mime = attachment.mime_type.to_ascii_lowercase();
        let ext = name
            .rsplit_once('.')
            .map(|(_, ext)| ext)
            .or_else(|| mime.strip_prefix("image/"))
            .and_then(|ext| PICTURES.iter().find(|known| **known == ext))
            .copied()
            .unwrap_or("png");
        let key: String = attachment
            .content_hash
            .clone()
            .unwrap_or_else(|| file.id())
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
            .collect();
        let path = self
            .cache
            .join("images")
            .join("msgvault")
            .join(format!("{key}.{ext}"));
        if path.is_file() {
            return Some(path.display().to_string());
        }
        if self.thumb_failed.contains(&key) {
            return None;
        }
        let written = self
            .backend()
            .ok()
            .and_then(|backend| backend.attachment(attachment).ok())
            .and_then(|bytes| {
                let partial = path.with_extension("tmp");
                path.parent()
                    .map_or(Ok(()), fs::create_dir_all)
                    .and_then(|()| fs::write(&partial, bytes))
                    .and_then(|()| fs::rename(&partial, &path))
                    .ok()
            });
        if written.is_none() {
            self.thumb_failed.insert(key);
            return None;
        }
        Some(path.display().to_string())
    }

    /// Opens (in the system's app for it) or saves (to Downloads, then
    /// shows it in the file manager) an attachment, on the user's click.
    pub(super) fn deliver(&mut self, id: &str, save: bool) {
        let Some(file) = self.files.get(id).cloned() else {
            return self.tell(false, "That attachment is no longer in the archive");
        };
        let name = format::safe_filename(&file.attachment.filename, "attachment");
        // What the notice says: scrambled, the file's made-up name.
        let mask = self.mask();
        let said = mask.file(&name);
        if let Some(url) = file.attachment.remote_url() {
            system_open(&[url]);
            return self.tell(true, format!("Opened {said} in the browser"));
        }
        let bytes = match self.backend().and_then(|backend| {
            backend
                .attachment(&file.attachment)
                .map_err(|error| error.to_string())
        }) {
            Ok(bytes) => bytes,
            Err(error) => {
                return self.tell(false, format!("Can't open {said}: {}", mask.text(&error)));
            },
        };
        let path = if save {
            let dir = std::env::var_os("MSGVAULT_DOWNLOADS")
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|home| Path::new(&home).join("Downloads")))
                .unwrap_or_else(std::env::temp_dir);
            unique(&dir, &name)
        } else {
            std::env::temp_dir()
                .join(crate::NAME)
                .join(file.id())
                .join(&name)
        };
        let written = path
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| fs::write(&path, bytes));
        if let Err(error) = written {
            return self.tell(
                false,
                if mask.on {
                    format!("Can't write {said}: {error}")
                } else {
                    format!(
                        "Can't write {}: {error}",
                        tilde(&path.display().to_string())
                    )
                },
            );
        }
        let shown = path.display().to_string();
        if save {
            if cfg!(target_os = "macos") {
                system_open(&["-R", &shown]);
            }
            let saved = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or(name);
            self.tell(true, format!("Saved {} to Downloads", mask.file(&saved)));
        } else {
            quarantine(&path);
            system_open(&[&shown]);
            self.tell(true, format!("Opened {said}"));
        }
    }
}
