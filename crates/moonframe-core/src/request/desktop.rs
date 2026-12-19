//! Static command contracts and the two local desktop requests.
//! The sender supplies no origin, credentials, handler, path or launch target.

use {
    crate::{
        Data, Error,
        read::{Cx, Read},
    },
    std::collections::{BTreeMap, BTreeSet},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesktopScope {
    App,
    Document,
}

/// A root declaration. Only the host can bind this to an installed handler.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesktopCommand {
    pub id: String,
    pub title_key: String,
    pub scope: DesktopScope,
    pub kind: String,
    pub representation: String,
    pub effect: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Desktop(pub Vec<DesktopCommand>);

impl Read for Desktop {
    fn read(value: &mlua::Value, cx: &Cx) -> Result<Self, Error> {
        // Also rejects mixed array/map tables and applies the VM data budget.
        let data = <Data as Read>::read(value, cx)?;
        let fields = record(&data, &["commands"]).map_err(|e| cx.fail(e))?;
        let items = match fields.get("commands") {
            Some(Data::List(items)) if items.len() <= 64 => items,
            Some(Data::Map(empty)) if empty.is_empty() => return Ok(Self(Vec::new())),
            _ => return Err(cx.fail("desktop.commands must be a list of up to 64 commands")),
        };
        let mut ids = BTreeSet::new();
        let mut commands = Vec::with_capacity(items.len());
        for (offset, item) in items.iter().enumerate() {
            let at = cx.key("commands").index(offset + 1);
            let command = DesktopCommand::parse(item).map_err(|e| at.fail(e))?;
            if !ids.insert(command.id.clone()) {
                return Err(at.fail(format!("duplicate command id `{}`", command.id)));
            }
            commands.push(command);
        }
        Ok(Self(commands))
    }
}

impl DesktopCommand {
    fn parse(data: &Data) -> Result<Self, Error> {
        let fields = record(data, &["id", "title_key", "scope", "accepts", "effect"])?;
        let accepts = record(
            fields
                .get("accepts")
                .ok_or_else(|| Error::new("needs `accepts`"))?,
            &["kind", "representation"],
        )?;
        let scope = match token(fields, "scope")?.as_str() {
            "app" => DesktopScope::App,
            "document" => DesktopScope::Document,
            _ => return Err(Error::new("scope must be app or document")),
        };
        let effect = token(fields, "effect")?;
        if effect != "preview" {
            return Err(Error::new("only the preview effect is supported"));
        }
        let Some(Data::String(representation)) = accepts.get("representation") else {
            return Err(Error::new("needs a representation"));
        };
        let valid_part = |part: &str| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-+._".contains(&b))
        };
        if representation.len() > 128
            || !representation
                .split_once('/')
                .is_some_and(|(a, b)| valid_part(a) && valid_part(b))
        {
            return Err(Error::new(
                "representation must be a media type such as audio/wav",
            ));
        }
        Ok(Self {
            id: token(fields, "id")?,
            title_key: token(fields, "title_key")?,
            scope,
            kind: token(accepts, "kind")?,
            representation: representation.clone(),
            effect,
        })
    }
}

/// The workspace supplies the sender's generation before queueing. A request
/// parsed outside the workspace carries no valid origin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DesktopRequest {
    Choose {
        request: String,
        ticket: String,
        command: String,
        generation: u64,
    },
    Cancel {
        request: String,
        op: String,
        generation: u64,
    },
}

impl DesktopRequest {
    pub(crate) fn bind(&mut self, owner_generation: u64) {
        match self {
            Self::Choose { generation, .. } | Self::Cancel { generation, .. } => {
                *generation = owner_generation
            },
        }
    }
}

pub(super) fn parse(msg: &Data) -> Result<DesktopRequest, Error> {
    match msg.get("method") {
        Some(Data::String(method)) if method == "choose" => {
            let fields = record(msg, &["method", "request", "ticket", "command"])?;
            Ok(DesktopRequest::Choose {
                request: token(fields, "request")?,
                ticket: token(fields, "ticket")?,
                command: token(fields, "command")?,
                generation: 0,
            })
        },
        Some(Data::String(method)) if method == "cancel" => {
            let fields = record(msg, &["method", "request", "op"])?;
            Ok(DesktopRequest::Cancel {
                request: token(fields, "request")?,
                op: token(fields, "op")?,
                generation: 0,
            })
        },
        _ => Err(Error::new("app:desktop needs method choose or cancel")),
    }
}

type Record = BTreeMap<String, Data>;

fn record<'a>(data: &'a Data, allowed: &[&str]) -> Result<&'a Record, Error> {
    let Data::Map(fields) = data else {
        return Err(Error::new("desktop expects a record"));
    };
    if let Some(key) = fields.keys().find(|key| !allowed.contains(&key.as_str())) {
        return Err(Error::new(format!("desktop: unknown key `{key}`")));
    }
    Ok(fields)
}

fn token(fields: &Record, key: &str) -> Result<String, Error> {
    match fields.get(key) {
        Some(Data::String(value))
            if (1..=128).contains(&value.len())
                && value
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.:".contains(&b)) =>
        {
            Ok(value.clone())
        },
        _ => Err(Error::new(format!(
            "desktop needs a 1–128 byte identifier in `{key}`"
        ))),
    }
}
