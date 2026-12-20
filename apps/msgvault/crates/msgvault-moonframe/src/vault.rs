//! `vault`, the native provider every view reads: the archive through
//! msgvault-core, shared as `app.vault`, shaped for the Luau views in
//! `app/`.
//!
//! It opens the archive the way msgvault-gpui does: a running `msgvault
//! serve` daemon first, else `msgvault.db` read-only, at `$MSGVAULT_HOME`
//! (else `~/.msgvault`). Without one (or with `MSGVAULT_DEMO=1`) it opens
//! msgvault-core's generated demo archive, and the title bar says "Sample".
//!
//! Mods change what is shown by message: `{ mailbox = "inbox" |
//! "label:Work" | "kind:whatsapp" | "files" | ... }`, `{ account = id }` (0
//! for all), `{ query = "text" }` (msgvault's search syntax), `{ open =
//! message id }`, `{ remote = message id }` (load its remote pictures),
//! `{ refresh = true }`, and in the attachments browser `{ file = id }`,
//! `{ kind = "image" | ... }`, `{ fquery = true, value = "text" }` and
//! `{ show = message id }`. Only the reader and the list may ask for
//! `{ open_file = id }` (a temporary copy, opened in the system's app) and
//! `{ save_file = id }` (into Downloads), each on a click. What is shown is
//! kept in `~/.cache/msgvault-moonframe/view.json`.

#[path = "vault_view.rs"]
mod view;
use {
    crate::{format, page, scramble::Mask},
    chrono::{DateTime, Local, Utc},
    moonframe::{Data, Handle, Native},
    msgvault_core::{
        self as mv, Account, AccountId, ArchiveLocation, Attachment, Backend, BackendChoice,
        BackendKind, LabelKind, Mailbox, MessageDetail, MessageQuery, MessageSummary,
    },
    serde_json::{Value, json},
    std::{
        collections::{BTreeSet, HashMap, HashSet},
        fs,
        path::{Path, PathBuf},
        process::{Command, Stdio},
        sync::Arc,
        time::{Duration, Instant},
    },
};

/// Rows published for one list.
const ROWS: u64 = 100;
/// How long a row that arrived by a sync is marked `fresh`.
const FRESH: Duration = Duration::from_secs(4);
/// Ticks between reads of an archive whose changes can't be seen on disk
/// (a daemon's): with a 2 s interval, every 30 s.
const DAEMON_TICKS: u32 = 15;
/// Messages with attachments read for the attachments browser.
const FILE_MESSAGES: u64 = 200;
/// The largest picture shown inline.
const THUMB_LIMIT: u64 = 8 * 1024 * 1024;

/// What the user looks at, kept across launches.
#[derive(Clone, Debug, PartialEq)]
struct View {
    mailbox: String,
    account: i64,
    query: String,
    open: i64,
    fkind: String,
    fquery: String,
    file: String,
    /// Messages whose remote pictures the user let load.
    remote: BTreeSet<i64>,
    /// Made-up names and text in place of the archive's, for screenshots.
    scramble: bool,
}

impl Default for View {
    fn default() -> Self {
        Self {
            mailbox: "inbox".into(),
            account: 0,
            query: String::new(),
            open: 0,
            fkind: "all".into(),
            fquery: String::new(),
            file: String::new(),
            remote: BTreeSet::new(),
            scramble: false,
        }
    }
}

impl View {
    fn read(path: &Path) -> Self {
        let Some(saved) = fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        else {
            return Self::default();
        };
        let text = |key: &str, default: &str| {
            saved
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or(default)
                .to_owned()
        };
        let number = |key: &str| saved.get(key).and_then(Value::as_i64).unwrap_or(0);
        Self {
            mailbox: text("mailbox", "inbox"),
            account: number("account"),
            query: text("query", ""),
            open: number("open"),
            fkind: text("fkind", "all"),
            fquery: text("fquery", ""),
            file: text("file", ""),
            remote: saved
                .get("remote")
                .and_then(Value::as_array)
                .map(|ids| ids.iter().filter_map(Value::as_i64).collect())
                .unwrap_or_default(),
            scramble: saved
                .get("scramble")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        }
    }

    fn save(&self, path: &Path) {
        let value = json!({
            "mailbox": self.mailbox, "account": self.account, "query": self.query,
            "open": self.open, "fkind": self.fkind, "fquery": self.fquery,
            "file": self.file, "remote": self.remote, "scramble": self.scramble,
        });
        let partial = path.with_extension("json.tmp");
        let written = path
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| fs::write(&partial, value.to_string()))
            .and_then(|()| fs::rename(&partial, path));
        if let Err(error) = written {
            tracing::warn!(%error, "vault: cannot keep the view");
        }
    }

    /// The mailbox to list; `None` for the attachments browser.
    fn mailbox(&self) -> Option<Mailbox> {
        Some(match self.mailbox.as_str() {
            "inbox" => Mailbox::Inbox,
            "starred" => Mailbox::Starred,
            "unread" => Mailbox::Unread,
            "important" => Mailbox::Important,
            "sent" => Mailbox::Sent,
            "drafts" => Mailbox::Drafts,
            "attachments" => Mailbox::Attachments,
            "spam" => Mailbox::Spam,
            "trash" => Mailbox::Trash,
            "removed" => Mailbox::RemovedUpstream,
            "files" => return None,
            other => match (other.strip_prefix("label:"), other.strip_prefix("kind:")) {
                (Some(label), _) => Mailbox::Label(label.to_owned()),
                (_, Some(kind)) => Mailbox::Kind(kind.to_owned()),
                _ => Mailbox::AllMail,
            },
        })
    }
}

/// An attachment and the message it came in.
#[derive(Clone, Debug)]
struct File {
    attachment: Attachment,
    message: MessageSummary,
}

impl File {
    fn id(&self) -> String {
        format!("a{}", self.attachment.id.0)
    }

    fn kind(&self) -> &'static str {
        format::file_kind(&self.attachment.mime_type, &self.attachment.filename)
    }
}

/// The archive, once opened.
struct Archive {
    backend: Arc<dyn Backend>,
    sample: bool,
    /// The database, when read directly: its files change as msgvault
    /// syncs, which is cheap to watch.
    database: Option<PathBuf>,
}

pub(crate) struct Vault {
    archive: Result<Archive, String>,
    view: View,
    /// Where the view, the HTML pages and the pictures go.
    cache: PathBuf,
    /// Messages seen in a list or a thread, by id: what `open` needs.
    known: HashMap<i64, MessageSummary>,
    /// Attachments seen, by id: what open, save and the browser need.
    files: HashMap<String, File>,
    /// The attachments browser's files, newest first, once read.
    browser: Option<Vec<String>>,
    thumb_failed: HashSet<String>,
    /// While scrambled, labels go out under made-up names: the real one
    /// for each, to read the views' messages.
    real_labels: HashMap<String, String>,
    /// This install's secret for scrambling.
    key: crate::scramble::Key,
    /// What was read, kept until what it depends on changes, so a click
    /// runs only the queries it needs.
    read: Cache,
    /// How long the last snapshot's parts took.
    clock: Clock,
    /// The database's files as last read (see `signature`).
    seen: Option<Vec<(u64, std::time::SystemTime)>>,
    ticks: u32,
    /// Rows that arrived by a sync, and when: the list shows them `fresh`
    /// for a moment.
    fresh: HashMap<i64, Instant>,
    /// Pages of the list shown: "Show more" adds one.
    pages: u64,
    /// The list last shown, and its rows: what a sync's new rows are new to.
    listed: Option<(String, i64, String)>,
    shown: HashSet<i64>,
    notice: Option<Value>,
    notices: i64,
}

impl Vault {
    pub(crate) fn new() -> Self {
        let cache = std::env::var_os("XDG_CACHE_HOME")
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| Path::new(&home).join(".cache")))
            .unwrap_or_else(std::env::temp_dir)
            .join(crate::NAME);
        // Beside the cache, never in the views: what scrambling is keyed by.
        let key = crate::scramble::key(&cache.join("scramble.key"));
        Self {
            archive: Err("Not opened yet".into()),
            view: View::read(&cache.join("view.json")),
            cache,
            known: HashMap::new(),
            files: HashMap::new(),
            browser: None,
            thumb_failed: HashSet::new(),
            real_labels: HashMap::new(),
            key,
            read: Cache::default(),
            clock: Clock::default(),
            seen: None,
            ticks: 0,
            fresh: HashMap::new(),
            pages: 1,
            listed: None,
            shown: HashSet::new(),
            notice: None,
            notices: 0,
        }
    }

    fn open(&mut self) {
        self.read = Cache::default();
        self.known.clear();
        self.files.clear();
        self.browser = None;
        let demo = std::env::var("MSGVAULT_DEMO").is_ok_and(|value| value == "1");
        let real = (!demo)
            .then(|| {
                ArchiveLocation::load(ArchiveLocation::default_home()).and_then(|location| {
                    let backend = mv::open(&location, &BackendChoice::Auto)?;
                    let database = (backend.describe().kind == BackendKind::Sqlite)
                        .then(|| location.database_path());
                    Ok((backend, database))
                })
            })
            .and_then(|opened| {
                opened
                    .inspect_err(|error| tracing::info!(%error, "vault: no archive; sample data"))
                    .ok()
            });
        self.archive = match real {
            Some((backend, database)) => Ok(Archive {
                backend,
                sample: false,
                database,
            }),
            None => {
                let dir = self.cache.join("demo");
                mv::fixture::generate(&dir, Utc::now())
                    .and_then(|_| ArchiveLocation::load(&dir))
                    .and_then(|location| mv::open(&location, &BackendChoice::Sqlite))
                    .map(|backend| Archive {
                        backend,
                        sample: true,
                        database: Some(dir.join("msgvault.db")),
                    })
                    .map_err(|error| format!("No msgvault archive, and no demo one: {error}"))
            },
        };
        self.seen = self.signature();
    }

    /// What the database's files look like (sizes and times), to tell
    /// cheaply, without a query, that msgvault wrote to it.
    fn signature(&self) -> Option<Vec<(u64, std::time::SystemTime)>> {
        let database = self.archive.as_ref().ok()?.database.as_ref()?;
        let files = [database.clone(), database.with_extension("db-wal")];
        Some(
            files
                .iter()
                .filter_map(|file| fs::metadata(file).ok())
                .map(|meta| (meta.len(), meta.modified().unwrap_or(std::time::UNIX_EPOCH)))
                .collect(),
        )
    }

    /// Whether the archive changed since it was last read: its files on
    /// disk, or for a daemon, every so often.
    fn synced(&mut self) -> bool {
        self.ticks += 1;
        match self.signature() {
            Some(now) => {
                let changed = self.seen.as_ref() != Some(&now);
                self.seen = Some(now);
                changed
            },
            None => self.ticks.is_multiple_of(DAEMON_TICKS),
        }
    }

    fn mask(&self) -> Mask {
        Mask {
            on: self.view.scramble,
            key: self.key,
        }
    }

    fn tell(&mut self, ok: bool, text: impl Into<String>) {
        self.notices += 1;
        self.notice = Some(json!({ "seq": self.notices, "ok": ok, "text": text.into() }));
    }

    /// Publishes what the views show, and logs how long each part took:
    /// one line per click, without any of the archive's content.
    fn publish(&mut self, host: &Handle, why: &str) {
        let started = Instant::now();
        let value = self
            .snapshot()
            .unwrap_or_else(|reason| json!({ "available": false, "reason": reason }));
        let built = started.elapsed();
        host.publish_json(&value);
        let rows = value["list"]["rows"].as_array().map_or(0, Vec::len);
        tracing::info!(
            "vault: {why} in {} ms ({}; publish {} ms, {rows} rows)",
            started.elapsed().as_millis(),
            self.clock.report(built),
            (started.elapsed() - built).as_millis(),
        );
    }

    fn backend(&self) -> Result<Arc<dyn Backend>, String> {
        self.archive
            .as_ref()
            .map(|archive| Arc::clone(&archive.backend))
            .map_err(Clone::clone)
    }

    fn handle(&mut self, from: &str, message: &Data) {
        let text = |key: &str| message.get(key).and_then(Data::as_str).map(str::to_owned);
        let number = |key: &str| message.get(key).and_then(Data::as_i64);
        let flag = |key: &str| message.get(key).and_then(Data::as_bool) == Some(true);
        if let Some(mailbox) = text("mailbox") {
            // A made-up label name, while scrambled, stands for a real one.
            self.view.mailbox = match mailbox.strip_prefix("label:") {
                Some(name) => self
                    .real_labels
                    .get(name)
                    .map_or(mailbox.clone(), |real| format!("label:{real}")),
                None => mailbox,
            };
            self.view.query.clear();
        }
        if let Some(account) = number("account") {
            self.view.account = account;
        }
        if let Some(query) = text("query") {
            // A search is over messages: it leaves the attachments browser.
            if !query.trim().is_empty() && self.view.mailbox == "files" {
                self.view.mailbox = "all".into();
            }
            self.view.query = query;
        }
        if let Some(open) = number("open") {
            self.view.open = open;
        }
        if let Some(kind) = text("kind") {
            self.view.fkind = kind;
        }
        if message.get("fquery").is_some() {
            // The browser's search field sends its text as `value`.
            self.view.fquery = text("value").unwrap_or_default();
        }
        if flag("fquery_clear") {
            self.view.fquery.clear();
        }
        if let Some(file) = text("file") {
            self.view.file = file;
        }
        if let Some(show) = number("show") {
            // From the attachments browser to the message a file came in.
            self.view.mailbox = "all".into();
            self.view.query.clear();
            self.view.open = show;
        }
        if let Some(remote) = number("remote").filter(|id| *id != 0) {
            self.view.remote.insert(remote);
        }
        if matches!(from, "reader" | "list") {
            if let Some(id) = text("open_file") {
                self.deliver(&id, false);
            }
            if let Some(id) = text("save_file") {
                self.deliver(&id, true);
            }
        }
        if text("scramble").as_deref() == Some("toggle") {
            self.view.scramble = !self.view.scramble;
        }
        if flag("more") {
            self.pages += 1;
            self.read.list = None;
        }
        if flag("refresh") {
            self.open();
        }
        self.view.save(&self.cache.join("view.json"));
    }
}

impl Native for Vault {
    fn start(&mut self, host: &Handle) -> Result<(), String> {
        let started = Instant::now();
        self.open();
        tracing::info!(
            "vault: opened the archive in {} ms",
            started.elapsed().as_millis()
        );
        self.publish(host, "start");
        Ok(())
    }

    /// Every `interval` of provider.toml: the archive may have synced.
    /// Every 2 s: when msgvault wrote to the archive, read it again (new
    /// rows come in marked `fresh`); when a fresh mark ran out, say so.
    fn tick(&mut self, host: &Handle) {
        if self.synced() {
            self.read = Cache::default();
            self.browser = None;
            self.publish(host, "sync");
            return;
        }
        let before = self.fresh.len();
        self.fresh.retain(|_, arrived| arrived.elapsed() < FRESH);
        if self.fresh.len() != before {
            self.publish(host, "fresh");
        }
    }

    fn receive(&mut self, host: &Handle, from: &str, message: Data) {
        let why = message_name(&message);
        self.handle(from, &message);
        self.publish(host, &why);
    }
}

/// A short name for a list (mailbox, account, search, scrambled), for the
/// views to key it by: a new list appears whole, rows of the same list
/// arrive one by one.
fn list_key(key: &(String, i64, String), scrambled: bool) -> u64 {
    format!("{}\u{1f}{}\u{1f}{}\u{1f}{scrambled}", key.0, key.1, key.2)
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        })
}

/// What was read from the archive, by what it depends on.
#[derive(Default)]
struct Cache {
    /// Every account, and the archive's totals.
    accounts: Option<(Vec<Account>, mv::Stats)>,
    /// The sidebar's counts and labels, for an account (or all).
    sidebar: Option<(Option<AccountId>, mv::MailboxCounts, Vec<mv::Label>)>,
    /// The list's rows, for a mailbox, an account and a search.
    list: Option<((String, i64, String), Vec<MessageSummary>, bool)>,
    /// The open thread, by the message opened.
    thread: Option<(i64, mv::Thread)>,
}

/// How long each part of a snapshot took, for the log.
#[derive(Default)]
struct Clock {
    last: Option<Instant>,
    laps: Vec<(&'static str, Duration)>,
}

impl Clock {
    fn lap(&mut self, part: &'static str) {
        let now = Instant::now();
        let since = self.last.map_or(Duration::ZERO, |last| now - last);
        self.laps.push((part, since));
        self.last = Some(now);
    }

    /// `list 12 ms, thread 3 ms`: the archive's reads and the work, with
    /// what was taken from the cache left out.
    fn report(&self, total: Duration) -> String {
        let parts: Vec<String> = self
            .laps
            .iter()
            .map(|(part, took)| format!("{part} {} ms", took.as_millis()))
            .collect();
        if parts.is_empty() {
            format!("{} ms, all cached", total.as_millis())
        } else {
            parts.join(", ")
        }
    }
}

/// A message's name for the log: its keys, never its values.
fn message_name(message: &Data) -> String {
    match message {
        Data::Map(entries) => entries.keys().cloned().collect::<Vec<_>>().join("+"),
        Data::String(text) => text.clone(),
        _ => "message".into(),
    }
}

/// One row per conversation: its newest message, with the older ones'
/// unread, starred and attachment state folded in, as msgvault-gpui lists.
fn by_conversation(messages: Vec<MessageSummary>) -> Vec<MessageSummary> {
    let mut rows: Vec<MessageSummary> = Vec::new();
    let mut row_of: HashMap<i64, usize> = HashMap::new();
    for message in messages {
        let Some(conversation) = message.conversation_id else {
            rows.push(message);
            continue;
        };
        if let Some(&index) = row_of.get(&conversation.0) {
            let row = &mut rows[index];
            row.unread |= message.unread;
            row.starred |= message.starred;
            row.has_attachments |= message.has_attachments;
            continue;
        }
        row_of.insert(conversation.0, rows.len());
        rows.push(message);
    }
    rows
}

fn person(message: &MessageSummary) -> String {
    match message.from.label().trim() {
        "" => "Unknown".into(),
        name => name.to_owned(),
    }
}

fn account_kind(account: &Account) -> String {
    mv::display_kind(&account.kind)
}

/// Up to `most` label chips: the labels not shown as state.
fn chips(
    message: &MessageSummary,
    most: usize,
    colors: &HashMap<&str, Option<&str>>,
    mask: Mask,
) -> Vec<Value> {
    message
        .visible_labels()
        .take(most)
        .map(|name| {
            let title = mv::display_label(name);
            json!({
                "title": match mv::Label::classify(name, None) {
                    LabelKind::User => mask.label(&title),
                    _ => title,
                },
                "color": format::label_color(name, colors.get(name).copied().flatten()),
            })
        })
        .collect()
}

fn row(
    message: &MessageSummary,
    now: DateTime<Local>,
    colors: &HashMap<&str, Option<&str>>,
    mask: Mask,
) -> Value {
    let sender = mask.name(&person(message));
    let subject = mask.text(message.subject.trim());
    let subject = subject.as_str();
    let (title, subject) = if message.is_email() {
        (
            sender,
            if subject.is_empty() {
                "(no subject)".to_owned()
            } else {
                subject.to_owned()
            },
        )
    } else {
        (
            if subject.is_empty() {
                mv::display_kind(&message.message_type)
            } else {
                subject.to_owned()
            },
            sender,
        )
    };
    let initials = format::initials(&title);
    json!({
        "id": message.id.0,
        "title": title,
        "subject": subject,
        "snippet": mask.text(&page::clean(&message.snippet)),
        "date": format::list_date(message.sent_at, now),
        "unread": message.unread,
        "starred": message.starred,
        "attachments": message.has_attachments,
        "removed": message.removed_upstream,
        "count": match message.thread_count {
            Some(count) if message.is_email() && count > 1 => count,
            _ => 0,
        },
        "chips": chips(message, 2, colors, mask),
        "hue": format::hue(&initials),
        "initials": initials,
    })
}

/// `~/...` for a path under the home folder.
fn tilde(path: &str) -> String {
    match std::env::var("HOME") {
        Ok(home) if !home.is_empty() && path.starts_with(&home) => {
            format!("~{}", &path[home.len()..])
        },
        _ => path.to_owned(),
    }
}

/// `dir/name`, or `dir/stem (n).ext` when that is taken.
fn unique(dir: &Path, name: &str) -> PathBuf {
    let (stem, ext) = match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => (stem, format!(".{ext}")),
        _ => (name, String::new()),
    };
    let mut path = dir.join(name);
    let mut n = 1;
    while path.exists() {
        path = dir.join(format!("{stem} ({n}){ext}"));
        n += 1;
    }
    path
}

/// Marks a file written from an attachment as downloaded (macOS), so the
/// system asks before running anything executable in it.
fn quarantine(path: &Path) {
    if !cfg!(target_os = "macos") {
        return;
    }
    let stamp = format!("0081;{:x};{};", Utc::now().timestamp(), crate::NAME);
    let marked = Command::new("xattr")
        .args(["-w", "com.apple.quarantine", &stamp])
        .arg(path)
        .status();
    if !marked.is_ok_and(|status| status.success()) {
        tracing::warn!(path = %path.display(), "vault: cannot mark the file as downloaded");
    }
}

/// The system's opener (`open` on macOS, `xdg-open` elsewhere), unless
/// `MSGVAULT_NO_OPEN` is set (tests, screenshots).
fn system_open(args: &[&str]) {
    if std::env::var_os("MSGVAULT_NO_OPEN").is_some() {
        return;
    }
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let spawned = Command::new(opener)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status();
    if let Err(error) = spawned {
        tracing::warn!(%error, "vault: cannot run {opener}");
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
#[path = "vault_tests.rs"]
mod tests;
