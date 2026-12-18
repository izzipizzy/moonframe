//! Closed, same-build reproductions. Only the receipt travels. Both trusted
//! hosts independently approve identical inputs, code and digest function.
use {
    crate::{
        CaptureError, CaptureGrant, ComponentCapture, Data, Node, Stylesheet, Workspace,
        component::Library,
        module::{Module, Program, Reads},
        workspace::capture::collect::check_view_budget,
    },
    std::{collections::BTreeMap, path::PathBuf},
};

const VERSION: &str = "mfpr1";
const MAX_SOURCE: usize = 512 * 1024;
const MAX_INPUT: usize = 64 * 1024;
type Digest = fn(&[u8]) -> Result<[u8; 32], CaptureError>;

/// Host-local approval. The receipt cannot supply a path, name, value or program.
pub struct PortableComponent<'a> {
    grant: CaptureGrant<'a>,
    name: &'a str,
    library: Library,
    names: Vec<String>,
    state: Data,
    props: Data,
    digest: Digest,
    pin: String,
}

impl<'a> CaptureGrant<'a> {
    /// Explicitly approve a closed component and plain, non-sensitive fixture.
    /// Use only private, bounded, regular files from an independent trusted
    /// snapshot and a local cryptographic digest such as SHA-256. This reads
    /// files and runs the host digest. Keep it off the window thread.
    ///
    /// A receipt checks consistency, not authenticity or confidentiality.
    /// Use a trusted channel. Never accept these arguments from a client.
    pub fn portable_component(
        self,
        name: &'a str,
        sources: BTreeMap<String, PathBuf>,
        state: Data,
        props: Data,
        digest: Digest,
    ) -> Result<PortableComponent<'a>, CaptureError> {
        if !self.inputs.is_empty() || !sources.contains_key(name) {
            return Err(CaptureError::Denied);
        }
        if self.owner.len() > 1024 || sources.len() > 16 {
            return Err(CaptureError::Limit);
        }
        let mut remaining = MAX_INPUT;
        plain(&state, 0, &mut remaining)?;
        plain(&props, 0, &mut remaining)?;

        let mut bytes = MAX_SOURCE as u64;
        for (key, path) in &sources {
            let file = path.symlink_metadata().map_err(|_| CaptureError::Missing)?;
            if !file.is_file() {
                return Err(CaptureError::Unsupported);
            }
            if key.len() > 128 {
                return Err(CaptureError::Limit);
            }
            bytes = bytes.checked_sub(file.len()).ok_or(CaptureError::Limit)?;
        }
        let names: Vec<_> = sources.keys().cloned().collect();
        let library = Library::read(sources);
        // Hash the exact in-memory copies the VM will load. No paths survive
        // in the receipt and nothing is reopened after verification.
        let mut manifest = Vec::new();
        for field in [
            VERSION,
            self.owner,
            name,
            include_str!("../../prelude.luau"),
            &format!("{state:?}"),
            &format!("{props:?}"),
        ] {
            frame(&mut manifest, field);
        }
        let mut remaining = MAX_SOURCE;
        for key in &names {
            let (_, source) = library.loaded_source(key).ok_or(CaptureError::Missing)?;
            remaining = remaining
                .checked_sub(source.len())
                .ok_or(CaptureError::Limit)?;
            frame(&mut manifest, key);
            frame(&mut manifest, source);
        }
        let pin = hex(digest(&manifest)?);
        Ok(PortableComponent {
            grant: self,
            name,
            library,
            names,
            state,
            props,
            digest,
            pin,
        })
    }
}

fn frame(buf: &mut Vec<u8>, text: &str) {
    buf.extend_from_slice(&(text.len() as u64).to_be_bytes());
    buf.extend_from_slice(text.as_bytes());
}

fn hex(bytes: [u8; 32]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

// Data::read converts malformed UTF-8 lossily. Don't allow a replacement
// character to stand in for an unknown value. Keep numbers exact in Luau.
fn plain(value: &Data, depth: usize, remaining: &mut usize) -> Result<(), CaptureError> {
    if depth > 12 {
        return Err(CaptureError::Limit);
    }
    *remaining = remaining
        .checked_sub(size_of::<Data>())
        .ok_or(CaptureError::Limit)?;
    let mut text = |s: &str| {
        if s.contains(char::REPLACEMENT_CHARACTER) {
            return Err(CaptureError::Unsupported);
        }
        *remaining = remaining.checked_sub(s.len()).ok_or(CaptureError::Limit)?;
        Ok(())
    };
    match value {
        Data::Nil if depth == 0 => {},
        Data::Bool(_) => {},
        Data::Integer(i) if i32::try_from(*i).is_ok() => {},
        Data::String(s) => text(s)?,
        Data::List(values) if !values.is_empty() => {
            for item in values {
                plain(item, depth + 1, remaining)?;
            }
        },
        Data::Map(values) => {
            for key in values.keys() {
                text(key)?;
            }
            for item in values.values() {
                plain(item, depth + 1, remaining)?;
            }
        },
        _ => return Err(CaptureError::Unsupported),
    }
    Ok(())
}

impl PortableComponent<'_> {
    /// Headless origin only. Recheck the picked draw and compare the full
    /// checked node against an independent fresh VM before issuing anything.
    pub fn receipt(
        &self,
        ws: &Workspace,
        capture: &ComponentCapture,
    ) -> Result<String, CaptureError> {
        let (slot, keys) = ws.capture_slot(capture.owner(), self.grant, Some(capture.lifetime))?;
        if slot.action_revision(capture.owner()) != capture.revision {
            return Err(CaptureError::Stale);
        }
        if capture.component.as_deref() != Some(self.name)
            || capture.state != self.state
            || capture.props != self.props
        {
            return Err(CaptureError::Denied);
        }
        if capture.strict
            || !capture.lists.is_empty()
            || !keys.is_empty()
            || !matches!(&capture.reads, Reads::Keys(reads) if reads.is_empty())
            || slot
                .loaded_components()
                .map_err(|_| CaptureError::Unsupported)?
                != self.names
        {
            return Err(CaptureError::Unsupported);
        }
        for key in &self.names {
            let (_, approved) = self
                .library
                .loaded_source(key)
                .ok_or(CaptureError::Missing)?;
            if capture.library.loaded_source(key).map(|(_, text)| text) != Some(approved) {
                return Err(CaptureError::Stale);
            }
        }
        let replay = self.draw()?;
        if replay.view != *capture.expected || slot.view() != Some(&capture.expected) {
            return Err(CaptureError::Replay);
        }
        self.seal(capture.revision(), &replay.view)
    }

    /// Reconstruct using only this host's approved snapshot. No Workspace,
    /// mount, init, provider, renderer or live message routing is involved.
    pub fn replay(&self, receipt: &str) -> Result<PortableDraw, CaptureError> {
        if receipt.len() != VERSION.len() + 3 + 16 + 64 + 64 {
            return Err(CaptureError::Unsupported);
        }
        let mut fields = receipt.split('.');
        let version = fields.next();
        let revision = fields.next().ok_or(CaptureError::Unsupported)?;
        let pin = fields.next();
        let proof = fields.next().ok_or(CaptureError::Unsupported)?;
        if version != Some(VERSION)
            || fields.next().is_some()
            || revision.len() != 16
            || proof.len() != 64
            || !revision
                .bytes()
                .chain(proof.bytes())
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        {
            return Err(CaptureError::Unsupported);
        }
        if pin != Some(&self.pin) {
            return Err(CaptureError::Stale);
        }
        let replay = self.draw()?;
        if self.seal(revision, &replay.view)? != receipt {
            return Err(CaptureError::Replay);
        }
        Ok(replay)
    }

    // Debug is deliberately build-local. A representation change should
    // invalidate the receipt. No debug string crosses the host boundary.
    fn seal(&self, revision: &str, view: &Node) -> Result<String, CaptureError> {
        let prefix = format!("{VERSION}.{revision}.{}", self.pin);
        let proof = (self.digest)(format!("{prefix}.{view:?}").as_bytes())?;
        Ok(format!("{prefix}.{}", hex(proof)))
    }

    fn draw(&self) -> Result<PortableDraw, CaptureError> {
        let mut module = Module::replay(
            self.grant.owner,
            Program::Component(self.name),
            &self.state,
            &self.props,
            &self.library,
        )
        .map_err(|_| CaptureError::Replay)?;
        let sheet = Stylesheet::default();
        module.rules(&sheet).map_err(|_| CaptureError::Replay)?;
        let (view, problems, reads) = module
            .render_view(&Default::default(), &sheet, &BTreeMap::new(), false, None)
            .map_err(|_| CaptureError::Replay)?;
        if !problems.is_empty()
            || !matches!(reads, Reads::Keys(keys) if keys.is_empty())
            || module
                .loaded_components()
                .map_err(|_| CaptureError::Unsupported)?
                != self.names
            || module.state().map_err(|_| CaptureError::Unsupported)? != self.state
            || module.props().map_err(|_| CaptureError::Unsupported)? != self.props
            || !supported(&view)
        {
            return Err(CaptureError::Unsupported);
        }
        check_view_budget(&view)?;
        Ok(PortableDraw { module, view })
    }
}

fn supported(node: &Node) -> bool {
    match node {
        Node::Overlay(overlay) => supported(&overlay.content),
        Node::Stack(stack) => stack.children.iter().all(supported),
        Node::Text(_)
        | Node::Button(_)
        | Node::Badge(_)
        | Node::Icon(_)
        | Node::Input(_)
        | Node::Divider
        | Node::Spacer => true,
        _ => false,
    }
}

/// Verified isolated draw. Its tree stays with the trusted host.
pub struct PortableDraw {
    module: Module,
    view: Node,
}

impl PortableDraw {
    pub fn view(&self) -> &Node {
        &self.view
    }

    /// Simulate one host-approved local message and compare every would-be
    /// send in order. Drop the VM and sends without delivering any of them.
    pub fn check_sends(
        mut self,
        message: &Data,
        expected: &[(&str, Data)],
    ) -> Result<(), CaptureError> {
        let mut remaining = MAX_INPUT;
        plain(message, 0, &mut remaining)?;
        let sends = self
            .module
            .update(message)
            .map_err(|_| CaptureError::Replay)?;
        if sends.len() != expected.len()
            || sends
                .iter()
                .zip(expected)
                .any(|(send, (to, msg))| send.to != *to || send.msg != *msg)
        {
            return Err(CaptureError::Replay);
        }
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
