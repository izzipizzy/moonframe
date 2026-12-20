//! Opt-in native provider that keeps one window's session and documents.
//!
//! The host chooses the file, the policy, the owners and the one mod that may
//! use it. Luau names entries by ID. It cannot name an object, a path or a
//! provider, and gets document text only in a private reply. Everything runs
//! on the provider's own thread.
use {
    crate::native::{Handle, Native, Origin},
    moonframe_core::Data,
    moonframe_desktop::{
        Availability, Checkpoint, ComponentId, ConflictChoice, Document, DocumentEntry,
        DocumentState, Documents, EntryId, Error, HostId, ObjectId, ObjectRef, Placement,
        ProviderEntry, ProviderId, RestoreHost, RestoredSession, SessionFile, ViewEntry, ViewValue,
    },
    std::{
        collections::{BTreeMap, BTreeSet},
        sync::Arc,
    },
};

/// How often a save meeting another window's tries again.
const SAVE_ATTEMPTS: usize = 8;

/// The owner of references this host does not edit, such as recordings.
pub trait SessionSource: Send + Sync {
    /// Look a reference up with access that already exists: `Denied` when
    /// that takes the person, `Stale` when it is gone, `Unavailable` when the
    /// owner is not running. `asked` is true right after the person chose to
    /// authorize it. Never start anything here.
    fn reopen(&self, object: &ObjectRef, asked: bool) -> Result<ObjectRef, Error>;
}

/// Picks where Save As writes, such as with a save panel. `None` cancels.
pub type SaveTarget = Arc<dyn Fn(&ObjectId) -> Option<ObjectId> + Send + Sync>;
/// Places a detached view's window, without activating it.
pub type Place = Arc<dyn Fn(&Placement) -> Result<(), Error> + Send + Sync>;

#[derive(Clone)]
pub struct DesktopSessionHost {
    file: Arc<SessionFile>,
    objects: BTreeMap<EntryId, ObjectRef>,
    documents: BTreeMap<(HostId, ProviderId), Documents>,
    sources: BTreeMap<(HostId, ProviderId), Arc<dyn SessionSource>>,
    save_target: Option<SaveTarget>,
    place: Option<Place>,
}

impl DesktopSessionHost {
    pub fn new(file: SessionFile) -> Self {
        Self {
            file: Arc::new(file),
            objects: BTreeMap::new(),
            documents: BTreeMap::new(),
            sources: BTreeMap::new(),
            save_target: None,
            place: None,
        }
    }

    /// Give a new session this object as entry `id`. A restored session keeps
    /// its own reference.
    #[must_use]
    pub fn with_object(mut self, id: EntryId, object: ObjectRef) -> Self {
        self.objects.insert(id, object);
        self
    }

    /// Edit the documents of this owner.
    #[must_use]
    pub fn with_documents(
        mut self,
        origin: HostId,
        provider: ProviderId,
        documents: Documents,
    ) -> Self {
        self.documents.insert((origin, provider), documents);
        self
    }

    /// Show the objects of this owner.
    #[must_use]
    pub fn with_source(
        mut self,
        origin: HostId,
        provider: ProviderId,
        source: Arc<dyn SessionSource>,
    ) -> Self {
        self.sources.insert((origin, provider), source);
        self
    }

    #[must_use]
    pub fn with_save_target(mut self, pick: SaveTarget) -> Self {
        self.save_target = Some(pick);
        self
    }

    #[must_use]
    pub fn with_place(mut self, place: Place) -> Self {
        self.place = Some(place);
        self
    }

    /// The provider, usable by the mod `owner` alone.
    pub fn provider(&self, owner: impl Into<String>) -> SessionProvider {
        SessionProvider {
            owner: owner.into(),
            window: None,
            epoch: ObjectId::random(),
            restored: None,
            blocked: None,
            current: Checkpoint::new(),
            desk: Desk {
                host: self.clone(),
                open: BTreeMap::new(),
                undrafted: BTreeSet::new(),
            },
        }
    }
}

/// The documents open now, and the host side of a restore.
struct Desk {
    host: DesktopSessionHost,
    open: BTreeMap<EntryId, Document>,
    /// Edited since the draft was last kept.
    undrafted: BTreeSet<EntryId>,
}

fn owner_of(object: &ObjectRef) -> (HostId, ProviderId) {
    (object.origin.clone(), object.provider.clone())
}

impl Desk {
    fn find(&mut self, id: &EntryId, object: &ObjectRef, asked: bool) -> Result<ObjectRef, Error> {
        let owner = owner_of(object);
        if let Some(source) = self.host.sources.get(&owner) {
            return source.reopen(object, asked);
        }
        let documents = self.host.documents.get(&owner).ok_or(Error::Unavailable)?;
        let document = match self.open.get(id) {
            Some(document) => document.clone(),
            None => {
                let document = match documents.recover(&object.id)? {
                    Some(document) => document,
                    None => documents.open(object)?,
                };
                self.open.insert(id.clone(), document.clone());
                document
            },
        };
        // A recovered draft whose file is gone keeps its old reference.
        Ok(document.reference().unwrap_or_else(|| object.clone()))
    }

    fn keep_drafts(&mut self) {
        let open = &self.open;
        self.undrafted.retain(|id| {
            open.get(id)
                .is_some_and(|document| document.keep_draft().is_err())
        });
    }
}

impl RestoreHost for Desk {
    fn provider(&mut self, entry: &ProviderEntry) -> Result<(), Error> {
        let owner = (entry.origin.clone(), entry.provider.clone());
        if self.host.sources.contains_key(&owner) || self.host.documents.contains_key(&owner) {
            Ok(())
        } else {
            Err(Error::Unavailable)
        }
    }

    fn document(&mut self, entry: &DocumentEntry, asked: bool) -> Result<ObjectRef, Error> {
        self.find(&entry.id, &entry.object, asked)
    }

    fn view(
        &mut self,
        _: &ViewEntry,
        _: Option<(Availability, Option<&ObjectRef>)>,
    ) -> Result<(), Error> {
        // The owner mod draws it from the private reply.
        Ok(())
    }

    fn place(&mut self, placement: &Placement) -> Result<(), Error> {
        match &self.host.place {
            Some(place) => place(placement),
            None => Err(Error::Unsupported),
        }
    }
}

pub struct SessionProvider {
    owner: String,
    /// The window whose session this is: the first one to ask.
    window: Option<Origin>,
    /// New at every start, so a mod can make IDs no earlier run used.
    epoch: ObjectId,
    restored: Option<RestoredSession>,
    /// Why the file is left alone: it is damaged, or newer than this build.
    blocked: Option<Error>,
    /// What the file held when this window last read or wrote it.
    current: Checkpoint,
    desk: Desk,
}

impl Drop for SessionProvider {
    fn drop(&mut self) {
        self.desk.keep_drafts();
    }
}

impl Native for SessionProvider {
    fn start(&mut self, handle: &Handle) -> Result<(), String> {
        match self.desk.host.file.load() {
            Ok(found) => self.current = found.unwrap_or_default(),
            Err(error) => self.blocked = Some(error),
        }
        let mut session = self.current.clone();
        for (id, object) in self.desk.host.objects.clone() {
            if !session.documents.iter().any(|entry| entry.id == id) {
                session.add_document(id, object);
            }
        }
        let policy = self.desk.host.file.policy().clone();
        self.restored = Some(RestoredSession::restore(session, &policy, &mut self.desk));
        handle.publish(Data::map([
            ("available", true.into()),
            ("epoch", self.epoch.as_str().into()),
            (
                "problem",
                self.blocked.map_or(Data::Nil, |error| error.code().into()),
            ),
        ]));
        Ok(())
    }

    /// Ticks only while typing has not reached its draft yet.
    fn needs_tick(&self) -> bool {
        !self.desk.undrafted.is_empty()
    }

    fn tick(&mut self, _: &Handle) {
        self.desk.keep_drafts();
    }

    fn receive(&mut self, handle: &Handle, from: &str, message: Data) {
        let origin = handle.origin();
        let answer = if from != self.owner {
            Err(Error::Denied)
        } else if *self.window.get_or_insert(origin) != origin {
            Err(Error::Busy)
        } else {
            self.answer(&message)
        };
        let action = word(&message, "action").unwrap_or_default();
        let mut reply = vec![
            (
                "request",
                word(&message, "request").unwrap_or_default().into(),
            ),
            ("action", action.into()),
        ];
        if let Some(id) = word(&message, "document") {
            reply.push(("document", id.into()));
        }
        match answer {
            Ok(fields) => {
                reply.push(("ok", true.into()));
                reply.extend(fields);
            },
            Err(error) => {
                reply.push(("ok", false.into()));
                reply.push(("code", error.code().into()));
                // A refused save has a new state to show, such as a conflict.
                if from == self.owner
                    && let Ok(id) = entry(&message, "document")
                {
                    reply.extend(self.document_fields(&id, false));
                }
            },
        }
        handle.send_to_origin(
            origin,
            from,
            Data::map([("desktop_session", Data::map(reply))]),
        );
    }
}

type Fields = Vec<(&'static str, Data)>;

impl SessionProvider {
    fn answer(&mut self, message: &Data) -> Result<Fields, Error> {
        match word(message, "action").ok_or(Error::Invalid)? {
            "restore" => {
                if self.blocked.is_none() {
                    self.current = self.desk.host.file.load()?.unwrap_or_default();
                }
                Ok(self.restored_fields())
            },
            "checkpoint" => {
                let revision = self.checkpoint(message)?;
                Ok(vec![("revision", revision.to_string().into())])
            },
            "authorize" => {
                let id = entry(message, "document")?;
                let restored = self.restored.as_mut().ok_or(Error::Unavailable)?;
                restored.authorize(&id, &mut self.desk)?;
                Ok(self.document_fields(&id, true))
            },
            "open" => {
                let id = entry(message, "document")?;
                self.open(&id)?;
                Ok(self.document_fields(&id, true))
            },
            action => {
                let id = entry(message, "document")?;
                let text = self.change(action, &id, message)?;
                Ok(self.document_fields(&id, text))
            },
        }
    }

    fn open(&self, id: &EntryId) -> Result<&Document, Error> {
        self.desk.open.get(id).ok_or(Error::Unavailable)
    }

    /// Returns whether the text changed under the view.
    fn change(&mut self, action: &str, id: &EntryId, message: &Data) -> Result<bool, Error> {
        let document = self.open(id)?.clone();
        let before = document.snapshot();
        match action {
            "edit" => {
                let expected = word(message, "edit")
                    .and_then(|edit| edit.parse().ok())
                    .ok_or(Error::Invalid)?;
                let text = word(message, "text").ok_or(Error::Invalid)?;
                document.edit(expected, text.into())?;
                self.desk.undrafted.insert(id.clone());
                return Ok(false);
            },
            "save" => {
                document.save(before.saved.as_ref())?;
            },
            "save_as" => {
                let pick = self
                    .desk
                    .host
                    .save_target
                    .as_ref()
                    .ok_or(Error::Unsupported)?;
                let target = pick(&before.document).ok_or(Error::Disabled)?;
                document.save_as(target)?;
            },
            "refresh" => {
                document.refresh()?;
            },
            "keep_mine" => {
                document.resolve(ConflictChoice::KeepMine {
                    external: before.external.clone(),
                })?;
            },
            "take_theirs" => {
                let external = before.external.clone().ok_or(Error::Stale)?;
                document.resolve(ConflictChoice::TakeTheirs { external })?;
            },
            _ => return Err(Error::Invalid),
        }
        let after = document.snapshot();
        if after.saved != before.saved || after.document != before.document {
            // The checkpoint names the revision it would reopen.
            let _ = self.save(&[]);
        }
        Ok(after.edit != before.edit)
    }

    fn document_fields(&self, id: &EntryId, text: bool) -> Fields {
        let mut fields = Vec::new();
        if let Some(available) = self.availability(id) {
            fields.push(("status", available.as_str().into()));
        }
        let Some(document) = self.desk.open.get(id) else {
            return fields;
        };
        let now = document.snapshot();
        fields.push(("state", state_name(now.state).into()));
        fields.push(("edit", now.edit.to_string().into()));
        fields.push((
            "gone",
            (now.state == DocumentState::Conflict && now.external.is_none()).into(),
        ));
        if text {
            // The store may hold any bytes. Only text can be edited here.
            match std::str::from_utf8(&document.content().1) {
                Ok(content) => fields.push(("text", content.into())),
                Err(_) => fields.push(("status", Availability::Unsupported.as_str().into())),
            }
        }
        fields
    }

    fn availability(&self, id: &EntryId) -> Option<Availability> {
        self.restored
            .as_ref()
            .and_then(|session| session.document(id))
            .map(|(available, _)| available)
    }

    fn restored_fields(&self) -> Fields {
        let views = self.current.views.iter().map(|view| {
            let available = self
                .restored
                .as_ref()
                .and_then(|session| session.view(&view.id))
                .unwrap_or(Availability::Ready);
            let mut fields = vec![
                ("component", view.component.as_str().into()),
                ("version", i64::from(view.version).into()),
                ("status", available.as_str().into()),
            ];
            if let Some(id) = &view.document {
                fields.push(("document", id.as_str().into()));
            }
            // A view this build does not know is named, not interpreted.
            if available != Availability::Unsupported {
                fields.extend(view_fields(view));
            }
            (view.id.as_str().to_owned(), Data::map(fields))
        });
        let mut documents = BTreeMap::new();
        if let Some(session) = &self.restored {
            for entry in &session.checkpoint().documents {
                documents.insert(
                    entry.id.as_str().to_owned(),
                    Data::map(self.document_fields(&entry.id, false)),
                );
            }
        }
        vec![
            ("views", Data::Map(views.collect())),
            ("documents", Data::Map(documents)),
        ]
    }

    fn checkpoint(&mut self, message: &Data) -> Result<u64, Error> {
        let Some(Data::Map(views)) = message.get("views") else {
            return Err(Error::Invalid);
        };
        let views = views
            .iter()
            .map(|(id, view)| parse_view(id, view))
            .collect::<Result<Vec<_>, _>>()?;
        self.save(&views)
    }

    /// Put `changed` views into the newest checkpoint, beside what other
    /// windows keep there. One of these views changed elsewhere since this
    /// window saw it is a conflict, and the newer one stays.
    fn save(&mut self, changed: &[ViewEntry]) -> Result<u64, Error> {
        if let Some(problem) = self.blocked {
            return Err(problem);
        }
        for _ in 0..SAVE_ATTEMPTS {
            let latest = self.desk.host.file.load()?.unwrap_or_default();
            let held = |session: &Checkpoint, id: &EntryId| {
                session.views.iter().find(|view| &view.id == id).cloned()
            };
            if changed
                .iter()
                .any(|view| held(&latest, &view.id) != held(&self.current, &view.id))
            {
                // Still a conflict next time, until the mod asks to restore
                // and so sees what the other window kept.
                return Err(Error::Conflict);
            }
            let mut next = latest.clone();
            for view in changed {
                match next.views.iter_mut().find(|known| known.id == view.id) {
                    Some(known) => *known = view.clone(),
                    None => next.views.push(view.clone()),
                }
            }
            self.reference_documents(&mut next)?;
            if next == latest {
                self.current = latest;
                return Ok(self.current.revision());
            }
            match self.desk.host.file.save(latest.revision(), next) {
                Err(Error::Conflict) => {},
                Err(error) => return Err(error),
                Ok(revision) => {
                    self.current = self.desk.host.file.load()?.unwrap_or_default();
                    return Ok(revision);
                },
            }
        }
        Err(Error::Busy)
    }

    /// Only documents a view shows are kept: at their current revision when
    /// open here, else as they were, so an offline one comes back later.
    fn reference_documents(&self, session: &mut Checkpoint) -> Result<(), Error> {
        let before = std::mem::take(&mut session.documents);
        session.providers.clear();
        let shown: BTreeSet<EntryId> = session
            .views
            .iter()
            .filter_map(|view| view.document.clone())
            .collect();
        for id in shown {
            let open = self.desk.open.get(&id).and_then(Document::reference);
            let found = open.or_else(|| {
                let (_, object) = self.restored.as_ref()?.document(&id)?;
                object.cloned()
            });
            let known = || {
                before
                    .iter()
                    .chain(&self.restored.as_ref()?.checkpoint().documents)
                    .find(|entry| entry.id == id)
                    .map(|entry| entry.object.clone())
            };
            let object = found.or_else(known).ok_or(Error::Invalid)?;
            session.add_document(id, object);
        }
        Ok(())
    }
}

fn state_name(state: DocumentState) -> &'static str {
    match state {
        DocumentState::Clean => "clean",
        DocumentState::Dirty => "dirty",
        DocumentState::Saving => "saving",
        DocumentState::Conflict => "conflict",
    }
}

fn word<'a>(message: &'a Data, key: &str) -> Option<&'a str> {
    message.get(key).and_then(Data::as_str)
}

fn entry(message: &Data, key: &str) -> Result<EntryId, Error> {
    EntryId::new(word(message, key).ok_or(Error::Invalid)?)
}

fn view_fields(view: &ViewEntry) -> Fields {
    let anchors = view.anchors.iter().map(|id| id.as_str().into()).collect();
    let state = view.state.iter().map(|(name, value)| {
        let value = match value {
            ViewValue::Choice(word) => word.as_str().into(),
            ViewValue::Flag(flag) => (*flag).into(),
            ViewValue::Number(number) => Data::Number(*number as f64),
        };
        (name.clone(), value)
    });
    let mut fields = vec![
        ("anchors", Data::List(anchors)),
        ("state", Data::Map(state.collect())),
    ];
    if let Some(id) = &view.selected {
        fields.push(("selected", id.as_str().into()));
    }
    fields
}

/// The largest whole number Luau counts exactly.
const MAX_WHOLE: f64 = 9_007_199_254_740_992.;

fn parse_view(id: &str, view: &Data) -> Result<ViewEntry, Error> {
    let anchors = match view.get("anchors") {
        None | Some(Data::Nil) => Vec::new(),
        Some(Data::List(ids)) => ids
            .iter()
            .map(|id| ObjectId::new(id.as_str().ok_or(Error::Invalid)?))
            .collect::<Result<_, _>>()?,
        // An empty Luau table is either.
        Some(Data::Map(ids)) if ids.is_empty() => Vec::new(),
        Some(_) => return Err(Error::Invalid),
    };
    let state = match view.get("state") {
        Some(Data::Map(fields)) => fields
            .iter()
            .map(|(name, value)| {
                let value = match value {
                    Data::Bool(flag) => ViewValue::Flag(*flag),
                    Data::String(word) => ViewValue::Choice(word.clone()),
                    Data::Integer(number) => {
                        ViewValue::Number(u64::try_from(*number).map_err(|_| Error::Invalid)?)
                    },
                    Data::Number(number)
                        if (0. ..=MAX_WHOLE).contains(number) && number.fract() == 0. =>
                    {
                        ViewValue::Number(*number as u64)
                    },
                    _ => return Err(Error::Invalid),
                };
                Ok((name.clone(), value))
            })
            .collect::<Result<_, _>>()?,
        _ => BTreeMap::new(),
    };
    Ok(ViewEntry {
        id: EntryId::new(id)?,
        component: ComponentId::new(word(view, "component").ok_or(Error::Invalid)?)?,
        version: match view.get("version").and_then(Data::as_f64) {
            None => 1,
            Some(version) if version.fract() == 0. && (1. ..=65535.).contains(&version) => {
                version as u16
            },
            Some(_) => return Err(Error::Invalid),
        },
        document: word(view, "document").map(EntryId::new).transpose()?,
        anchors,
        position: None,
        selected: word(view, "selected").map(ObjectId::new).transpose()?,
        state,
    })
}
