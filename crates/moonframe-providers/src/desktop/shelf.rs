//! Opt-in host bridge connecting [`AppDirectory`], [`Shelf`] and
//! [`ExportRegistry`] to a Moonframe [`Workspace`] via a native provider.
//!
//! No global service is installed: each host session constructs its own
//! [`DesktopShelfHost`], registers independent [`ShelfOwner`]s and eligible
//! apps, and exposes only display metadata and explicit user actions to one
//! approved UI owner mod. Never exposes paths, raw bytes or permits to Luau.
use {
    crate::native::{Handle, Native},
    moonframe_core::{Data, DesktopCommand, DesktopScope, Workspace},
    moonframe_desktop::{
        AppCandidate, AppDescriptor, AppDirectory, AppId, Choice, CommandId, CommandRef,
        CommandSpec, DesktopClient, Effect, Error, ExportRegistry, ExportedPayload, InputSpec,
        InstanceId, Invocation, Kind, MAX_BYTES, RequestId, Scope, Shelf, ShelfItem, ShelfItemId,
        ShelfState, State,
    },
    std::{
        sync::{Arc, Mutex},
        time::Duration,
    },
};

const PLAY_COMMAND: &str = "audio.play-object";
const DEFAULT_RELINK_TTL: Duration = Duration::from_secs(300);

/// Convert a loaded root mod's static `desktop.commands` table into a validated
/// [`AppDescriptor`]. The caller still pairs it with a host-verified
/// [`moonframe_desktop::AppIdentity`] and trusted handlers.
pub fn descriptor_from_workspace(
    app: AppId,
    title: impl Into<String>,
    ws: &Workspace,
) -> Result<AppDescriptor, Error> {
    let mut commands = Vec::with_capacity(ws.desktop_commands().len());
    for declared in ws.desktop_commands() {
        commands.push(spec_from_core(declared)?);
    }
    let descriptor = AppDescriptor {
        app,
        title: title.into(),
        commands,
    };
    descriptor.validate()?;
    Ok(descriptor)
}

fn spec_from_core(declared: &DesktopCommand) -> Result<CommandSpec, Error> {
    let scope = match declared.scope {
        DesktopScope::App => Scope::App,
        DesktopScope::Document => Scope::Document,
    };
    if declared.effect != "preview" {
        return Err(Error::Unsupported);
    }
    Ok(CommandSpec {
        id: CommandId::new(declared.id.clone())?,
        scope,
        title_key: declared.title_key.clone(),
        input: InputSpec::One {
            kind: Kind::new(declared.kind.clone())?,
            representation: declared.representation.clone(),
        },
        effect: Effect::Preview,
    })
}

/// Callback receiving deliberately exported standard payloads for unprivileged consumers.
pub type ForeignConsumer = Arc<dyn Fn(ExportedPayload) + Send + Sync>;

/// Host-scoped coordinator combining application discovery, typed shelf and foreign exports.
#[derive(Clone)]
pub struct DesktopShelfHost {
    directory: AppDirectory,
    shelf: Shelf,
    exports: Arc<ExportRegistry>,
    relink_ttl: Option<Duration>,
}

impl DesktopShelfHost {
    pub fn new(directory: AppDirectory, shelf: Shelf, exports: ExportRegistry) -> Self {
        Self {
            directory,
            shelf,
            exports: Arc::new(exports),
            relink_ttl: Some(DEFAULT_RELINK_TTL),
        }
    }

    pub fn with_relink_ttl(mut self, ttl: Option<Duration>) -> Self {
        self.relink_ttl = ttl;
        self
    }

    pub fn directory(&self) -> &AppDirectory {
        &self.directory
    }

    pub fn shelf(&self) -> &Shelf {
        &self.shelf
    }

    pub fn exports(&self) -> &ExportRegistry {
        &self.exports
    }

    /// Build a native provider bound to one approved UI owner mod and a
    /// foreign export sink. Never opens files from Luau messages.
    pub fn provider(
        &self,
        allowed_owner: impl Into<String>,
        foreign_sink: ForeignConsumer,
    ) -> ShelfProvider {
        ShelfProvider {
            host: self.clone(),
            allowed_owner: allowed_owner.into(),
            foreign_sink,
            client: self.directory.registry().client(),
            pending_grants: Mutex::new(Vec::new()),
        }
    }

    /// Build the public display snapshot published to `app.desktop_shelf`.
    /// Contains display references and candidate titles only — never paths or grants.
    pub fn snapshot(&self) -> Data {
        let page = self.shelf.list(None, 256).ok();
        let (items, total) = match page {
            Some(page) => (page.items, page.total),
            None => (Vec::new(), 0),
        };
        let audio = Kind::audio();
        let play_id = CommandId::new(PLAY_COMMAND).ok();
        let players = self
            .directory
            .eligible(&audio, "audio/wav", play_id.as_ref())
            .unwrap_or_default();
        let preference = play_id
            .as_ref()
            .and_then(|id| self.directory.preference(&audio, "audio/wav", id));

        let item_rows: Vec<Data> = items
            .iter()
            .map(|item| {
                let exports = self
                    .exports
                    .available(&item.object.kind, &item.representations);
                item_data(item, &exports)
            })
            .collect();
        let player_rows: Vec<Data> = players.iter().map(candidate_data).collect();
        Data::map([
            ("available", Data::Bool(true)),
            ("total", Data::Integer(total as i64)),
            ("items", Data::List(item_rows)),
            ("players", Data::List(player_rows)),
            (
                "preference",
                preference.map_or(Data::Nil, |app| Data::String(app.as_str().to_owned())),
            ),
        ])
    }
}

/// Native provider exposing host-scoped shelf operations to one approved mod.
pub struct ShelfProvider {
    host: DesktopShelfHost,
    allowed_owner: String,
    foreign_sink: ForeignConsumer,
    client: moonframe_desktop::Client,
    // Retain grants only while their active operation reads bytes; clear on drop.
    pending_grants: Mutex<Vec<moonframe_desktop::Grant>>,
}

impl Native for ShelfProvider {
    fn start(&mut self, host: &Handle) -> Result<(), String> {
        host.publish(self.host.snapshot());
        Ok(())
    }

    fn tick(&mut self, _host: &Handle) {}

    fn receive(&mut self, handle: &Handle, from: &str, message: Data) {
        let origin = handle.origin();
        let request = field_str(&message, "request").unwrap_or("req").to_owned();
        if from != self.allowed_owner {
            send_reply(
                handle,
                origin,
                from,
                reply_error(&request, "denied", Error::Denied),
            );
            return;
        }
        let Some(action) = field_str(&message, "action") else {
            send_reply(
                handle,
                origin,
                from,
                reply_error(&request, "invalid", Error::Invalid),
            );
            return;
        };
        let reply = match action {
            "refresh" => {
                handle.publish(self.host.snapshot());
                return;
            },
            "remove" => self.handle_remove(&request, &message),
            "revoke" => self.handle_revoke(&request, &message),
            "relink" => self.handle_relink(&request, &message),
            "set_preference" => self.handle_set_preference(&request, &message),
            "clear_preference" => self.handle_clear_preference(&request, &message),
            "choose_play" => self.handle_choose_play(&request, &message),
            "pick_player" => self.handle_pick_player(&request, &message),
            "export_foreign" => self.handle_export_foreign(&request, &message),
            _ => reply_error(&request, "invalid", Error::Invalid),
        };
        handle.publish(self.host.snapshot());
        send_reply(handle, origin, from, reply);
    }
}

impl ShelfProvider {
    fn handle_remove(&self, request: &str, msg: &Data) -> Data {
        let Ok(id) = parse_item_id(msg) else {
            return reply_error(request, "failed", Error::Invalid);
        };
        match self.host.shelf.remove(&id) {
            Ok(removed) => Data::map([
                ("request", request.into()),
                ("status", "removed".into()),
                ("item", removed.id.as_str().into()),
            ]),
            Err(err) => reply_error(request, "failed", err),
        }
    }

    fn handle_revoke(&self, request: &str, msg: &Data) -> Data {
        let Ok(id) = parse_item_id(msg) else {
            return reply_error(request, "failed", Error::Invalid);
        };
        match self.host.shelf.revoke(&id) {
            Ok(item) => Data::map([
                ("request", request.into()),
                ("status", "revoked".into()),
                ("item", item.id.as_str().into()),
            ]),
            Err(err) => reply_error(request, "failed", err),
        }
    }

    fn handle_relink(&self, request: &str, msg: &Data) -> Data {
        let Ok(id) = parse_item_id(msg) else {
            return reply_error(request, "failed", Error::Invalid);
        };
        match self.host.shelf.relink(&id, None, self.host.relink_ttl) {
            Ok(item) => Data::map([
                ("request", request.into()),
                ("status", "relinked".into()),
                ("item", item.id.as_str().into()),
                ("revision", item.object.revision.as_str().into()),
            ]),
            Err(err) => reply_error(request, "failed", err),
        }
    }

    fn handle_set_preference(&self, request: &str, msg: &Data) -> Data {
        let Some(app_str) = field_str(msg, "app") else {
            return reply_error(request, "failed", Error::Invalid);
        };
        let command_str = field_str(msg, "command").unwrap_or(PLAY_COMMAND);
        let rep = field_str(msg, "representation").unwrap_or("audio/wav");
        let kind_str = field_str(msg, "kind").unwrap_or("audio");
        let (Ok(app), Ok(command), Ok(kind)) = (
            AppId::new(app_str),
            CommandId::new(command_str),
            Kind::new(kind_str),
        ) else {
            return reply_error(request, "failed", Error::Invalid);
        };
        match self.host.directory.set_preference(kind, rep, command, app) {
            Ok(()) => Data::map([
                ("request", request.into()),
                ("status", "preference_saved".into()),
                ("app", app_str.into()),
            ]),
            Err(err) => reply_error(request, "failed", err),
        }
    }

    fn handle_clear_preference(&self, request: &str, msg: &Data) -> Data {
        let command_str = field_str(msg, "command").unwrap_or(PLAY_COMMAND);
        let rep = field_str(msg, "representation").unwrap_or("audio/wav");
        let kind_str = field_str(msg, "kind").unwrap_or("audio");
        let (Ok(command), Ok(kind)) = (CommandId::new(command_str), Kind::new(kind_str)) else {
            return reply_error(request, "failed", Error::Invalid);
        };
        self.host.directory.clear_preference(&kind, rep, &command);
        Data::map([
            ("request", request.into()),
            ("status", "preference_cleared".into()),
        ])
    }

    fn handle_choose_play(&self, request: &str, msg: &Data) -> Data {
        let Ok(id) = parse_item_id(msg) else {
            return reply_error(request, "failed", Error::Invalid);
        };
        let command_str = field_str(msg, "command").unwrap_or(PLAY_COMMAND);
        let Ok(command) = CommandId::new(command_str) else {
            return reply_error(request, "failed", Error::Invalid);
        };
        let item = match self.host.shelf.get(&id) {
            Ok(item) => item,
            Err(err) => return reply_error(request, "failed", err),
        };
        match item.state {
            ShelfState::Revoked => return reply_error(request, "failed", Error::Denied),
            ShelfState::Expired => return reply_error(request, "failed", Error::Stale),
            ShelfState::Offline => return reply_error(request, "failed", Error::Unavailable),
            ShelfState::Active => {},
        }
        let Some(representation) = item.representations.first() else {
            return reply_error(request, "failed", Error::Unsupported);
        };
        let choice = match self
            .host
            .directory
            .choose(&item.object.kind, representation, &command)
        {
            Ok(choice) => choice,
            Err(err) => return reply_error(request, "failed", err),
        };
        match choice {
            Choice::None => reply_error(request, "failed", Error::Unavailable),
            Choice::Ambiguous(candidates) => Data::map([
                ("request", request.into()),
                ("status", "choose".into()),
                ("item", item.id.as_str().into()),
                ("command", command.as_str().into()),
                (
                    "candidates",
                    Data::List(candidates.iter().map(candidate_data).collect()),
                ),
            ]),
            Choice::Single(chosen) | Choice::Preferred { chosen, .. } => {
                self.dispatch_to_candidate(request, &id, &chosen.app, &chosen.offer.target)
            },
        }
    }

    fn handle_pick_player(&self, request: &str, msg: &Data) -> Data {
        let Ok(id) = parse_item_id(msg) else {
            return reply_error(request, "failed", Error::Invalid);
        };
        let Some(instance_str) = field_str(msg, "instance") else {
            return reply_error(request, "failed", Error::Invalid);
        };
        let Some(app_str) = field_str(msg, "app") else {
            return reply_error(request, "failed", Error::Invalid);
        };
        let Some(gen_str) = field_str(msg, "generation") else {
            return reply_error(request, "failed", Error::Invalid);
        };
        let command_str = field_str(msg, "command").unwrap_or(PLAY_COMMAND);
        let (Ok(instance), Ok(app), Ok(command), Ok(generation)) = (
            InstanceId::new(instance_str),
            AppId::new(app_str),
            CommandId::new(command_str),
            gen_str.parse::<u64>(),
        ) else {
            return reply_error(request, "failed", Error::Invalid);
        };
        let target = CommandRef {
            instance,
            command,
            generation,
            document: None,
        };
        self.dispatch_to_candidate(request, &id, &app, &target)
    }

    fn dispatch_to_candidate(
        &self,
        request: &str,
        id: &ShelfItemId,
        app: &AppId,
        target: &CommandRef,
    ) -> Data {
        let Ok(req_id) = RequestId::new(request) else {
            return reply_error(request, "failed", Error::Invalid);
        };
        let resolved = match self.host.shelf.resolve(id) {
            Ok(resolved) => resolved,
            Err(err) => return reply_error(request, "failed", err),
        };
        let grant = match self.host.directory.offer_to(
            &self.client,
            target,
            resolved.object.clone(),
            resolved.source,
        ) {
            Ok(grant) => grant,
            Err(err) => return reply_error(request, "failed", err),
        };
        let op = match self.client.invoke(Invocation {
            request: req_id,
            target: target.clone(),
            object: Some(resolved.object),
        }) {
            Ok(op) => op,
            Err(err) => return reply_error(request, "failed", err),
        };
        if let Ok(mut grants) = self.pending_grants.lock() {
            // Keep only the latest grant if the handler runs asynchronously; drop finished ones.
            if grants.len() >= 16 {
                grants.remove(0);
            }
            grants.push(grant);
        }
        let snapshot = match self.client.status(op) {
            Ok(snap) => snap,
            Err(err) => return reply_error(request, "failed", err),
        };
        let state = match snapshot.state {
            State::Accepted => "accepted",
            State::Running => "running",
            State::Completed => "completed",
            State::Failed => "failed",
            State::Cancelled => "cancelled",
            State::Unknown => "unknown",
        };
        Data::map([
            ("request", request.into()),
            ("status", state.into()),
            ("item", id.as_str().into()),
            ("player", app.as_str().into()),
            ("op", op.to_string().into()),
            ("seq", snapshot.seq.to_string().into()),
            (
                "code",
                snapshot
                    .code
                    .map_or(Data::Nil, |code| Data::String(code.code().to_owned())),
            ),
        ])
    }

    fn handle_export_foreign(&self, request: &str, msg: &Data) -> Data {
        let Ok(id) = parse_item_id(msg) else {
            return reply_error(request, "failed", Error::Invalid);
        };
        let media_type = field_str(msg, "media_type").unwrap_or("audio/wav");
        match self
            .host
            .exports
            .export_from_shelf(&self.host.shelf, &id, media_type, MAX_BYTES)
        {
            Ok(payload) => {
                let len = payload.bytes.len() as i64;
                let media = payload.media_type.clone();
                let name = payload.suggested_name.clone();
                (self.foreign_sink)(payload);
                Data::map([
                    ("request", request.into()),
                    ("status", "exported".into()),
                    ("item", id.as_str().into()),
                    ("media_type", media.into()),
                    ("suggested_name", name.into()),
                    ("bytes", Data::Integer(len)),
                ])
            },
            Err(err) => reply_error(request, "failed", err),
        }
    }
}

fn parse_item_id(msg: &Data) -> Result<ShelfItemId, Error> {
    let raw = field_str(msg, "item").ok_or(Error::Invalid)?;
    ShelfItemId::new(raw)
}

fn field_str<'a>(data: &'a Data, key: &str) -> Option<&'a str> {
    data.get(key).and_then(Data::as_str)
}

fn send_reply(handle: &Handle, origin: crate::native::Origin, to: &str, reply: Data) {
    handle.send_to_origin(origin, to, Data::map([("shelf_reply", reply)]));
}

fn reply_error(request: &str, status: &str, error: Error) -> Data {
    Data::map([
        ("request", request.into()),
        ("status", status.into()),
        ("code", error.code().into()),
    ])
}

fn item_data(item: &ShelfItem, exports: &[String]) -> Data {
    let state = match item.state {
        ShelfState::Active => "active",
        ShelfState::Offline => "offline",
        ShelfState::Expired => "expired",
        ShelfState::Revoked => "revoked",
    };
    Data::map([
        ("id", item.id.as_str().into()),
        ("label", item.label.clone().into()),
        ("kind", item.object.kind.as_str().into()),
        ("origin", item.object.origin.as_str().into()),
        ("provider", item.object.provider.as_str().into()),
        ("revision", item.object.revision.as_str().into()),
        (
            "representations",
            Data::List(
                item.representations
                    .iter()
                    .map(|r| Data::String(r.clone()))
                    .collect(),
            ),
        ),
        (
            "exports",
            Data::List(exports.iter().map(|e| Data::String(e.clone())).collect()),
        ),
        ("state", state.into()),
        ("order", item.order.to_string().into()),
    ])
}

fn candidate_data(candidate: &AppCandidate) -> Data {
    Data::map([
        ("app", candidate.app.as_str().into()),
        ("title", candidate.app_title.clone().into()),
        ("instance", candidate.instance.as_str().into()),
        ("command", candidate.offer.spec.id.as_str().into()),
        (
            "generation",
            candidate.offer.target.generation.to_string().into(),
        ),
        ("enabled", Data::Bool(candidate.offer.enabled)),
    ])
}
