//! Inert editor data. Part zero is a catalogue, followed by the tabs' raw bytes
//! in order. Each part carries its own ordinal and length, so identical chunks
//! have different object names. The same stream works in a fresh solve.
use super::*;
use c600_command::{DocumentKind, SESSION_DOCUMENT};
use c600_digest::Sha256;
use std::sync::Arc;

pub const ROLE: &str = "documents";
pub(crate) const FILE: &str = "saves/documents";
const HEADER: usize = 12;

/// The newest form of a catalogue. One with a notebook has it, so that a build that knows none says that the texts are of a
/// later version, and does not take them for damaged. Every other catalogue stays at 1.
pub(crate) const NEWEST: i64 = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tab {
    pub id: String,
    /// Display name only. Never passed to Files or resolved as a path.
    pub name: Option<String>,
    pub kind: DocumentKind,
    pub saved: Option<String>,
    pub dirty: bool,
    pub contents: Arc<Vec<u8>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub active: Option<String>,
    /// Recorded for reference. Never applied.
    pub preferences: Option<String>,
    pub tabs: Vec<Tab>,
}

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}
fn optional(s: &Option<String>) -> Value {
    s.as_deref().map_or(Value::Null, text)
}
fn string(v: &Value, k: &str) -> Result<Option<String>> {
    match v.get(k) {
        Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        _ => Err(bad("invalid document field")),
    }
}

impl Snapshot {
    /// The same bounded, framed representation as a restored document member.
    pub(crate) fn write_framed(&self, out: &mut impl Write) -> Result<String> {
        let stop = AtomicBool::new(false);
        let job = Job { progress: &mut |_| {}, stop: &stop };
        let catalogue = self.catalogue(&job, CHUNK)?;
        let mut hash = Sha256::new();
        let mut total = 0u128;
        self.parts(&catalogue, CHUNK, |i, _, _, data| {
            codec::charge("bundle_members", u128::from(i) + 1).map_err(refusal)?;
            let bytes = part(i, data);
            total += bytes.len() as u128;
            codec::charge("bundle_decoded", total).map_err(refusal)?;
            hash.update(&bytes);
            out.write_all(&bytes).map_err(storage)?;
            Ok(())
        })?;
        Ok(hex(&hash.finish()))
    }

    /// Refuses a document of a kind that this version does not know.
    pub(crate) fn from_log(log: c600_log::Log) -> Result<Self> {
        let (snapshot, unknown) = Self::known(log);
        unknown.map_or(Ok(snapshot), Err)
    }

    /// The names that the documents' files have among the files of the session whose log it is, by the ids that
    /// [`Snapshot::known`] gives the documents.
    pub(crate) fn names(log: &c600_log::Log) -> BTreeMap<String, String> {
        use c600_log::DocumentIdentity::*;
        let mut ids = BTreeSet::new();
        let named = log.documents.iter().filter_map(|doc| match &doc.identity {
            Path(s) => Some((inventory::key(s, &mut ids), s.clone())),
            Untitled(s) => {
                inventory::key(s, &mut ids);
                None
            }
        });
        named.collect()
    }

    /// The documents of a log without those of an unknown kind, and the error that names the last of these.
    pub(crate) fn known(log: c600_log::Log) -> (Self, Option<Error>) {
        use c600_log::DocumentIdentity::*;
        let mut ids = BTreeSet::new();
        let mut tabs = vec![];
        let mut unknown = None;
        for doc in log.documents {
            let (id, name) = match doc.identity {
                Path(s) => (inventory::key(&s, &mut ids), Some(inventory::leaf(&s).unwrap_or("document").to_owned())),
                Untitled(s) => (inventory::key(&s, &mut ids), None),
            };
            let Some(kind) = DocumentKind::named(&doc.kind) else {
                unknown =
                    Some(Error::new(VERSION, format!("document {id} has a kind from a newer version of this program")));
                continue;
            };
            tabs.push(Tab { id, name, kind, saved: doc.saved, dirty: doc.dirty, contents: Arc::new(doc.contents) });
        }
        (Self { tabs, active: None, preferences: log.preferences }, unknown)
    }

    pub(super) fn has_notebook(&self) -> bool {
        self.tabs.iter().any(|tab| tab.kind == DocumentKind::Notebook)
    }

    pub(super) fn filter_settings(&mut self) -> bool {
        if let Some(raw) = &self.preferences {
            // Old logs can hold opaque preference strings. They are optional
            // reference data and cannot make the solve itself unrestorable.
            match inventory::preferences(raw) {
                Ok(None) => return false,
                Ok(Some(filtered)) => self.preferences = Some(filtered),
                Err(_) => self.preferences = None,
            }
            return true;
        }
        false
    }

    pub(super) fn catalogue(&self, job: &Job<'_>, chunk: usize) -> Result<Vec<u8>> {
        let mut rows = Vec::new();
        let mut total = 0u64;
        for tab in &self.tabs {
            job.check()?;
            total += tab.contents.len() as u64;
            if total > codec::bounds("bundle_decoded").1 {
                return Err(Error::new(
                    SIZE,
                    format!("document {} exceeds the archive limit", inventory::leaf(&tab.id).unwrap_or("untitled")),
                ));
            }
            let mut hash = Sha256::new();
            for bytes in tab.contents.chunks(chunk) {
                job.check()?;
                hash.update(bytes);
            }
            rows.push(json::object([
                ("id", text(&tab.id)),
                ("name", optional(&tab.name)),
                ("kind", text(tab.kind.name())),
                ("saved", optional(&tab.saved)),
                ("dirty", Value::Bool(tab.dirty)),
                ("bytes", Value::Int(tab.contents.len() as i64)),
                ("sha256", text(&hex(&hash.finish()))),
            ]));
        }
        let raw = json::object([
            ("version", Value::Int(if self.has_notebook() { NEWEST } else { 1 })),
            ("active", optional(&self.active)),
            ("preferences", optional(&self.preferences)),
            ("tabs", Value::Array(rows)),
        ])
        .canonical()
        .into_bytes();
        codec::charge("record_decoded", (raw.len() + HEADER) as u128).map_err(refusal)?;
        Decoder::start(&raw)?;
        Ok(raw)
    }

    pub(super) fn parts(
        &self,
        catalogue: &[u8],
        chunk: usize,
        mut take: impl FnMut(u64, usize, usize, &[u8]) -> Result<()>,
    ) -> Result<()> {
        take(0, 0, 0, catalogue)?;
        let mut index = 1;
        for (tab, d) in self.tabs.iter().enumerate() {
            for (i, data) in d.contents.chunks(chunk).enumerate() {
                take(index, tab, i * chunk, data)
                    .map_err(|e| Error::new(e.code, format!("document {}: {}", d.id, e.detail)))?;
                index += 1;
            }
        }
        Ok(())
    }
    /// Read the exact framed file emitted by staging. No log compilation.
    pub fn read(input: &mut impl Read) -> Result<Self> {
        Self::read_stoppable(input, &AtomicBool::new(false))
    }
    pub(crate) fn read_stoppable(input: &mut impl Read, stop: &AtomicBool) -> Result<Self> {
        let job = Job { progress: &mut |_| {}, stop };
        let mut decoder = Decoder::default();
        let mut total = 0;
        loop {
            job.check()?;
            let mut header = [0; HEADER];
            if input.read(&mut header[..1]).map_err(storage)? == 0 {
                break;
            }
            exact(input, &mut header[1..], "document header")?;
            let size = u32::from_le_bytes(header[8..].try_into().unwrap()) as usize;
            codec::charge("record_decoded", (size + HEADER) as u128).map_err(refusal)?;
            total += size + HEADER;
            codec::charge("bundle_decoded", total as u128).map_err(refusal)?;
            let mut bytes = header.to_vec();
            bytes.resize(size + HEADER, 0);
            exact(input, &mut bytes[HEADER..], "document part")?;
            decoder.push(&bytes, true)?;
        }
        decoder.finish()?;
        Ok(decoder.snapshot)
    }
}

pub(super) fn part(index: u64, data: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(HEADER + data.len());
    bytes.extend_from_slice(&index.to_le_bytes());
    bytes.extend_from_slice(&(data.len() as u32).to_le_bytes());
    bytes.extend_from_slice(data);
    bytes
}

#[derive(Default)]
pub(super) struct Decoder {
    pub(super) snapshot: Snapshot,
    expected: Vec<(usize, String)>,
    index: u64,
    tab: usize,
    offset: usize,
    hash: Sha256,
}

impl Decoder {
    fn start(data: &[u8]) -> Result<Self> {
        let v = json::parse(data).map_err(|_| bad("document catalogue"))?;
        let invalid = || bad("invalid document catalogue");
        check(
            v.canonical().as_bytes() == data
                && v.as_object().is_some_and(|o| o.len() == 4)
                && matches!(v.get("version"), Some(Value::Int(1..=NEWEST))),
            "document catalogue version or form",
        )?;
        let active = string(&v, "active")?;
        let preferences = string(&v, "preferences")?;
        if let Some(p) = &preferences {
            check(inventory::preferences(p)?.is_none(), "nonportable preferences")?;
        }
        let mut ids = BTreeSet::new();
        let mut tabs = Vec::new();
        let mut expected = Vec::new();
        for row in v.get("tabs").and_then(Value::as_array).ok_or_else(invalid)? {
            let field = |k| row.get(k).and_then(Value::as_str).ok_or_else(invalid);
            let id = field("id")?;
            let name = string(row, "name")?;
            check(
                row.as_object().is_some_and(|o| o.len() == 7)
                    && id != SESSION_DOCUMENT
                    && inventory::leaf(id) == Some(id)
                    && ids.insert(id)
                    && name.as_deref().is_none_or(|n| inventory::leaf(n) == Some(n)),
                "nonportable or duplicate document",
            )?;
            let kind = DocumentKind::named(field("kind")?).ok_or_else(|| {
                Error::new(VERSION, format!("document {id} has a kind from a newer version of this program"))
            })?;
            let saved = string(row, "saved")?;
            let Some(Value::Bool(dirty)) = row.get("dirty") else { return Err(invalid()) };
            let Some(Value::Int(n)) = row.get("bytes") else { return Err(invalid()) };
            let hash = field("sha256")?;
            check(
                *n >= 0
                    && object_name(hash)
                    && saved.as_deref().is_none_or(object_name)
                    && (*dirty || saved.as_deref() == Some(hash)),
                &format!("invalid saved state of document {id}"),
            )?;
            expected.push((*n as usize, hash.to_owned()));
            tabs.push(Tab { id: id.to_owned(), name, kind, saved, dirty: *dirty, contents: Arc::default() });
        }
        check(
            active.as_deref().is_none_or(|id| id == SESSION_DOCUMENT || ids.contains(id)),
            "unknown active document",
        )?;
        Ok(Self { snapshot: Snapshot { active, preferences, tabs }, expected, ..Default::default() })
    }

    pub(super) fn push(&mut self, bytes: &[u8], keep: bool) -> Result<()> {
        check(
            bytes.len() > HEADER
                && bytes[..8] == self.index.to_le_bytes()
                && bytes[8..HEADER] == ((bytes.len() - HEADER) as u32).to_le_bytes(),
            "document part order or length",
        )?;
        let data = &bytes[HEADER..];
        if self.index == 0 {
            *self = Self::start(data)?;
        } else {
            let (n, _) = self.expected.get(self.tab).ok_or_else(|| bad("surplus document part"))?;
            self.offset += data.len();
            check(self.offset <= *n, "document part exceeds its tab")?;
            self.hash.update(data);
            // A notebook is kept for the pictures that it names ([`super::pictures`]).
            if keep || self.snapshot.tabs[self.tab].kind == DocumentKind::Notebook {
                Arc::make_mut(&mut self.snapshot.tabs[self.tab].contents).extend_from_slice(data);
            }
        }
        self.index += 1;
        codec::charge("bundle_members", self.index.into()).map_err(refusal)?;
        while let Some((_, hash)) = self.expected.get(self.tab).filter(|(n, _)| *n == self.offset) {
            digest(hex(&std::mem::take(&mut self.hash).finish()) == *hash, "document digest")?;
            self.tab += 1;
            self.offset = 0;
        }
        Ok(())
    }
    pub(super) fn finish(&self) -> Result<()> {
        check(self.index > 0 && self.tab == self.expected.len(), "missing document or part")
    }
}
