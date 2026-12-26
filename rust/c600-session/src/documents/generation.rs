//! The only commit point for a solve's texts is replacement of recovery.json.
//! Its serial orders commits. The previous immutable file remains live until
//! the next replacement has crossed the directory barrier. Neither a newer
//! journal nor an unselected file is a reason to change the selection.
use super::backup::{check_stop, stale};
use super::*;
use crate::command_store::{io as storage, object_name};
use crate::persist::{
    backup::{Backup, Fs, Snapshot as Tabs},
    codes::{DIGEST, FORMAT},
};
use c600_kernel::IdentityBlock;
use c600_platform::legacy::{entry_metadata, EntryMetadata};
use std::hash::{BuildHasher, RandomState};
use std::sync::atomic::{AtomicBool, Ordering};

const SELECTED: &str = "recovery.json";
const STAGED: &str = "documents";
// Once the first selection lasts, its absence is damage, even after a discard.
const NUMBERED: &str = "numbered";

#[derive(Default)]
pub(super) enum Opening {
    #[default]
    Pending,
    /// It failed, with this menu. The next save or exit reads again.
    Unread(Error, Option<IdentityBlock>),
    /// It was stopped, or a selection is uncertain. Only an explicit restore goes on.
    Refused(Error),
    Ready(Head),
}
impl Opening {
    pub(super) fn error(&self) -> Option<&Error> {
        match self {
            Self::Unread(e, _) | Self::Refused(e) => Some(e),
            Self::Pending | Self::Ready(_) => None,
        }
    }
    pub(super) fn ready(&self) -> Result<&Head, Error> {
        match self {
            Self::Pending => Err(Error::new(FORMAT, "read the document generation before saving")),
            Self::Unread(e, _) | Self::Refused(e) => Err(e.clone()),
            Self::Ready(head) => Ok(head),
        }
    }
}

fn bad() -> Error {
    Error::new(FORMAT, "unreadable document generation")
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Artifact {
    file: String,
    digest: String,
    manifest: Option<String>,
    native: Option<String>,
}
impl Artifact {
    fn value(&self) -> Value {
        let optional = |s: &Option<String>| s.as_deref().map_or(Value::Null, text);
        json::object([
            ("file", text(&self.file)),
            ("sha256", text(&self.digest)),
            ("manifest", optional(&self.manifest)),
            ("native", optional(&self.native)),
        ])
    }

    fn parse(v: &Value) -> Result<Self, Error> {
        let field = |key| v.get(key).and_then(Value::as_str).map(str::to_owned);
        let file = field("file").ok_or_else(bad)?;
        let digest = field("sha256").ok_or_else(bad)?;
        let manifest = field("manifest");
        let native = field("native");
        let serial = |s: &str| s.len() == 16 && s.bytes().all(|b| b.is_ascii_hexdigit());
        let valid = if let Some(hash) = &manifest {
            object_name(hash)
                && native.is_none()
                && file.strip_prefix("recovery-").and_then(|s| s.strip_suffix(".zip")).is_some_and(serial)
        } else {
            (file == STAGED || file.strip_prefix("texts-").is_some_and(serial))
                && native.as_deref().is_none_or(object_name)
        };
        if !valid || !object_name(&digest) {
            return Err(bad());
        }
        Ok(Self { file, digest, manifest, native })
    }

    // A name, an extension or a timestamp is never evidence of ownership.
    fn retire(&self, root: &Root) {
        let Ok(path) = root.file(&self.file) else { return };
        let Ok(before) = entry_metadata(&path) else { return };
        if fingerprint(&path, &AtomicBool::new(false)).is_ok_and(|d| d == self.digest)
            && root.file(&self.file).and_then(|p| entry_metadata(&p)).is_ok_and(|now| now == before)
        {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct Head {
    serial: i64,
    current: Option<Artifact>,
    previous: Option<Artifact>,
    /// Persist the deletion receipt through the next commit, in case the
    /// process exits between the selection barrier and retirement.
    retiring: Option<Artifact>,
}
impl Head {
    pub(super) fn matches(&self, root: &Root) -> Result<bool, Error> {
        Ok(self == &Self::read(root)?)
    }
    fn next(&self, item: Artifact) -> Result<Self, Error> {
        let serial = self.serial.checked_add(1).ok_or_else(bad)?;
        Ok(Self { serial, current: Some(item), previous: self.current.clone(), retiring: self.previous.clone() })
    }

    fn bytes(&self) -> Vec<u8> {
        let Value::Object(mut fields) = self.current.as_ref().unwrap().value() else { unreachable!() };
        fields.insert("previous".into(), self.previous.as_ref().map_or(Value::Null, Artifact::value));
        fields.insert("retiring".into(), self.retiring.as_ref().map_or(Value::Null, Artifact::value));
        fields.insert("generation".into(), Value::Int(self.serial));
        fields.insert("version".into(), Value::Int(2));
        Value::Object(fields).canonical().into_bytes()
    }

    fn read(root: &Root) -> Result<Self, Error> {
        let path = root.file(SELECTED).map_err(storage)?;
        if !path.try_exists().map_err(storage)? {
            // A native-only opening predates numbered selections. New stages
            // always install a selector before publishing the solve.
            if root.file(STAGED).and_then(|p| p.try_exists()).map_err(storage)?
                || root.file(NUMBERED).and_then(|p| p.try_exists()).map_err(storage)?
            {
                return Err(bad());
            }
            return Ok(Self::default());
        }
        let mut bytes = Vec::new();
        place::open(&path, crate::fresh::one_name)
            .map_err(storage)?
            .take(1025)
            .read_to_end(&mut bytes)
            .map_err(storage)?;
        let v = json::parse(&bytes).map_err(|_| bad())?;
        let serial = v.get("generation").and_then(Value::as_i64).filter(|n| *n > 0).ok_or_else(bad)?;
        let current = Some(Artifact::parse(&v)?);
        let older = |key| v.get(key).filter(|p| **p != Value::Null).map(Artifact::parse).transpose();
        let head = Self { serial, current, previous: older("previous")?, retiring: older("retiring")? };
        let mut names = std::collections::BTreeSet::new();
        if head.bytes() != bytes
            || head.previous.is_some() != (serial >= 2)
            || head.retiring.is_some() != (serial >= 3)
            || [&head.current, &head.previous, &head.retiring].into_iter().flatten().any(|a| !names.insert(&a.file))
        {
            return Err(bad());
        }
        Ok(head)
    }
}

pub(crate) fn staged(digest: String) -> Vec<u8> {
    let first = Artifact { file: STAGED.into(), digest, manifest: None, native: None };
    Head::default().next(first).unwrap().bytes()
}

fn fingerprint(path: &Path, stop: &AtomicBool) -> Result<String, Error> {
    let mut file = place::open(path, crate::fresh::one_name).map_err(storage)?;
    let mut hash = c600_digest::Sha256::new();
    let mut buf = [0; 64 * 1024];
    loop {
        check_stop(stop)?;
        let n = file.read(&mut buf).map_err(storage)?;
        if n == 0 {
            return Ok(c600_digest::hex(&hash.finish()));
        }
        hash.update(&buf[..n]);
    }
}

struct Loaded {
    head: Head,
    tabs: Option<Tabs>,
}

fn load(reader: &HistoryReader, b: &Backup<'_>, folder: &Path, stop: &AtomicBool) -> Result<Loaded, Error> {
    let saves = FsFiles::inside(folder, "saves").map_err(storage)?;
    let Some(root) = saves.root(false).map_err(storage)? else {
        return Ok(Loaded { head: Head::default(), tabs: None });
    };
    let head = Head::read(&root)?;
    let tabs = if let Some(item) = &head.current {
        let path = root.file(&item.file).map_err(storage)?;
        let before = entry_metadata(&path).map_err(storage)?;
        let tabs = if let Some(manifest) = &item.manifest {
            b.recover(reader, &path, manifest, stop)?
        } else {
            if fingerprint(&path, stop)? != item.digest {
                return Err(Error::new(DIGEST, "document generation changed"));
            }
            Tabs::read_stoppable(&mut place::open(&path, crate::fresh::one_name).map_err(storage)?, stop)?
        };
        if before != entry_metadata(&path).map_err(storage)? || head != Head::read(&root)? {
            return Err(stale());
        }
        Some(tabs)
    } else {
        None
    };
    root.check().map_err(storage)?;
    Ok(Loaded { head, tabs })
}

/// A folder backup takes the same selection. Reuse native bytes only when the
/// selection explicitly binds them and every tab fits the native draft rule.
pub(crate) fn folder_tabs(
    reader: &HistoryReader,
    b: &Backup<'_>,
    folder: &Path,
    stop: &AtomicBool,
) -> Result<(Option<Tabs>, Option<String>), Error> {
    let Loaded { head, tabs } = load(reader, b, folder, stop)?;
    let raw = head
        .current
        .and_then(|item| item.native)
        .filter(|_| tabs.as_ref().is_some_and(|s| s.tabs.iter().all(|t| t.dirty && t.name.is_none())));
    Ok((tabs, raw))
}

/// Reads the session's texts: those of the selection, and without one those of the native log. The place of that log is
/// claimed first, so that no earlier opening still writes a generation. A read that failed is not one without texts.
pub(super) fn restore(
    held: &mut impl Held,
    menu: Option<&IdentityBlock>,
    stop: &AtomicBool,
    make: bool,
) -> Result<(), Error> {
    if held.with(|s| Ok(s.drafts.opening.ready().is_ok()))? {
        check_stop(stop)?;
        return look(held, stop, make);
    }
    let attempt = (|| {
        check_stop(stop)?;
        let (private, history, kernel, places) =
            held.with(|s| Ok((s.private.clone(), s.history.clone(), s.model.kernel.clone(), s.places.clone())))?;
        let place = claim(held, make)?;
        let Some(folder) = private else { return standalone(held, place, stop, make) };
        let disk = Fs::new(places, crate::fresh::one_name);
        let Loaded { head, tabs } = load(&history, &Backup::new(&kernel, menu, &disk), &folder, stop)?;
        let Some(tabs) = tabs else {
            look(held, stop, make)?;
            return held.with(|s| {
                s.drafts.opening = Opening::Ready(head);
                Ok(())
            });
        };
        join(held, tabs, stop, |s| s.drafts.opening = Opening::Ready(head))?;
        links::follow(held, &folder, stop);
        Ok(())
    })();
    if let Err(error) = &attempt {
        held.with(|s| {
            s.drafts.opening = match stop.load(Ordering::Acquire) {
                true => Opening::Refused(error.clone()),
                false => Opening::Unread(error.clone(), menu.cloned()),
            };
            Ok(())
        })?;
        return attempt;
    }
    // The selected texts are back by now, whatever becomes of the log.
    look(held, stop, make)
}

/// Files adapters without a solve folder have the native log alone, and no selection.
fn standalone(held: &mut impl Held, place: Option<Place>, stop: &AtomicBool, make: bool) -> Result<(), Error> {
    let (drafts, kept) = place.map_or(Ok((vec![], None)), |place| drafts(held, &place, make))?;
    held.with(|s| {
        check_stop(stop)?;
        s.drafts.held = !drafts.is_empty();
        for (name, kind, contents) in drafts {
            let id = s.insert(&name, kind, None, contents, None);
            s.drafts.back.push(id);
        }
        s.drafts.kept.extend(kept);
        s.drafts.opening = Opening::Ready(Head::default());
        Ok(())
    })
}

/// Looks at the native log of a solve folder. A save writes over it and the first selection hides it, so each of them
/// comes after a look that found the bytes which this opening read, kept or wrote itself. Until there is a selection the
/// log's texts are the session's, and they join the open ones. A log that does not read whole is kept in a file beside it.
/// An error says nothing about the log: it stays, and the next look reads it.
fn look(held: &mut impl Held, stop: &AtomicBool, make: bool) -> Result<(), Error> {
    if held.with(|s| Ok(s.private.is_none()))? {
        return Ok(());
    }
    let looked = (|| {
        let Some(place) = claim(held, make)? else { return Ok(()) };
        let Some(bytes) = own_log(held, &place, make)? else { return Ok(()) };
        let (seen, selected) = held.with(|s| {
            let selected = s.drafts.opening.ready().ok().and_then(|head| head.current.clone());
            Ok((s.drafts.seen.clone(), selected))
        })?;
        let digest = sha256_hex(&bytes);
        if seen.as_ref() == Some(&digest) {
            return Ok(());
        }
        let (tabs, whole) = if selected.as_ref().is_some_and(|item| item.native.as_ref() == Some(&digest)) {
            // The save that made the selection wrote these bytes.
            (Tabs::default(), true)
        } else if let Ok(log) = c600_log::read(&bytes) {
            let (tabs, unknown) = Tabs::known(log);
            (tabs, unknown.is_none())
        } else {
            (Tabs::default(), false)
        };
        let kept = if whole { None } else { Some(keep(held, "unread", &bytes)?) };
        let record = |s: &mut DocumentStore| {
            s.drafts.seen = Some(digest);
            s.drafts.kept.extend(kept);
        };
        if selected.is_none() && !tabs.tabs.is_empty() {
            return join(held, tabs, stop, record);
        }
        held.with(|s| {
            record(s);
            Ok(())
        })
    })();
    held.with(|s| {
        s.drafts.unseen = looked.as_ref().err().cloned();
        Ok(())
    })?;
    looked
}

/// Puts texts that were read beside the documents that are open by then, all or none, with `record`. An open document
/// keeps its id and its text. One that came back under the same id gets another, unless it is the same text.
fn join(
    held: &mut impl Held,
    snapshot: Tabs,
    stop: &AtomicBool,
    record: impl FnOnce(&mut DocumentStore),
) -> Result<(), Error> {
    let mut prepared = Vec::new();
    for tab in snapshot.tabs {
        let mut hash = c600_digest::Sha256::new();
        for piece in tab.contents.chunks(4 << 20) {
            check_stop(stop)?;
            hash.update(piece);
        }
        prepared.push((tab, c600_digest::hex(&hash.finish())));
    }
    held.with(|s| {
        check_stop(stop)?;
        let alone = s.documents.is_empty();
        let mut active = snapshot.active.clone();
        for (tab, digest) in prepared {
            if s.documents.get(&tab.id).is_some_and(|doc| doc.digest == digest) {
                continue;
            }
            let id = s.unused_id(&tab.id);
            if snapshot.active.as_ref() == Some(&tab.id) {
                active = Some(id.clone());
            }
            let number = s.number();
            let sure = !tab.dirty || tab.saved.as_ref() != Some(&digest);
            s.drafts.back.push(id.clone());
            s.documents.insert(
                id,
                Doc {
                    number,
                    edit: number,
                    kind: tab.kind,
                    file: None,
                    detached: tab.name,
                    link: None,
                    note: None,
                    contents: tab.contents,
                    saved: tab.saved,
                    digest,
                    sure,
                },
            );
        }
        s.inventory += 1;
        if alone {
            s.active = active;
            s.drafts.saved_inventory = s.inventory;
        } else if s.active.is_none() {
            s.active = active;
        }
        record(s);
        Ok(())
    })
}

/// Before anything is saved: the texts of the session are read, and so is its log when the save writes over it (`own`) or
/// when no selection has its texts yet. What failed is tried again here. A stopped read, one that nobody tried and an
/// uncertain selection wait for [`restore`].
pub(super) fn require(held: &mut impl Held, own: bool) -> Result<(), Error> {
    let go = AtomicBool::new(false);
    let (private, failed) = held.with(|s| {
        let failed = match &s.drafts.opening {
            Opening::Unread(_, menu) => Some(menu.clone()),
            _ => None,
        };
        Ok((s.private.clone(), failed))
    })?;
    let Some(folder) = private else { return restore(held, None, &go, true) };
    if let Some(menu) = failed {
        // Its error is in the opening, or in the look when only the log does not read.
        let _ = restore(held, menu.as_ref(), &go, own);
    }
    let head = held.with(|s| s.drafts.opening.ready().cloned())?;
    let root = FsFiles::inside(&folder, "saves").map_err(storage)?.root(false).map_err(storage)?;
    if root.as_ref().map(Head::read).transpose()?.unwrap_or_default() != head {
        return Err(stale());
    }
    if own || head.current.is_none() {
        look(held, &go, own)?;
    }
    Ok(())
}

/// Proof of the create_new operation, held through verification and naming.
/// A replacement at this name is never a temporary file of ours.
pub(super) struct Pending {
    path: PathBuf,
    created: EntryMetadata,
    verified: Option<EntryMetadata>,
    keep: bool,
}
impl Pending {
    pub(super) fn new(path: PathBuf) -> Result<Self, Error> {
        let created = entry_metadata(&path).map_err(storage)?;
        Ok(Self { path, created, verified: None, keep: false })
    }
    pub(super) fn seal(&mut self) -> Result<(), Error> {
        self.verified = Some(self.check()?);
        Ok(())
    }
    fn check(&self) -> Result<EntryMetadata, Error> {
        let now = entry_metadata(&self.path).map_err(storage)?;
        if !now.regular
            || now.link
            || now.id != self.created.id
            || now.created != self.created.created
            || self.verified.as_ref().is_some_and(|v| *v != now)
        {
            return Err(Error::new(DIGEST, "document generation changed"));
        }
        Ok(now)
    }
    pub(super) fn retain(&mut self) {
        self.keep = true;
    }
}
impl Drop for Pending {
    fn drop(&mut self) {
        if !self.keep && self.check().is_ok() {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

pub(super) fn publish(
    held: &mut impl Held,
    root: &Root,
    artifact: Artifact,
    inventory: u64,
    mut validate: impl FnMut() -> Result<(), Error>,
    pending: &mut Pending,
) -> Result<(), Error> {
    let (places, old) = held.with(|s| Ok((s.places.clone(), s.drafts.opening.ready()?.clone())))?;
    if old.current.is_none() {
        look(held, &AtomicBool::new(false), false)?;
    }
    // Where a text has its file is only a hint: a place that cannot be written holds no text back.
    let _ = links::keep(held, root);
    let files = FsFiles::of(root.clone());
    let place = places.acquire(&files, SELECTED)?.ok_or_else(stale)?;
    let next = old.next(artifact)?;
    let mut rejected = None;
    let done = root.whole(&place, &next.bytes(), |temp, path| {
        let check = (|| {
            if old != Head::read(root)? {
                return Err(stale());
            }
            pending.check()?;
            validate()
        })();
        if let Err(e) = check {
            rejected = Some(e);
            return Err(io::ErrorKind::Interrupted.into());
        }
        std::fs::rename(temp, path)?;
        pending.retain();
        root.sync()?;
        if old.serial <= 1 {
            let marker = root.file(NUMBERED)?;
            if !marker.try_exists()? {
                std::fs::File::create_new(marker)?.sync_all()?;
                crate::sync_directory(&root.path)?;
            }
        }
        root.check()
    });
    if let Some(e) = rejected {
        return Err(e);
    }
    if let Err(e) = done {
        if !pending.keep {
            return Err(storage(e));
        }
        let error = Error::new(layer_code::COMMIT_FATE, "document selection durability is uncertain");
        return held.with(|s| {
            s.drafts.opening = Opening::Refused(error.clone());
            Err(error)
        });
    }
    held.with(|s| {
        s.drafts.opening = Opening::Ready(next);
        s.drafts.saved_inventory = inventory;
        Ok(())
    })?;
    for obsolete in [old.previous, old.retiring].into_iter().flatten() {
        obsolete.retire(root);
    }
    Ok(())
}

pub(super) struct Input {
    inventory: u64,
    folder: PathBuf,
    snapshot: Tabs,
}

pub(super) struct Prepared {
    inventory: u64,
    root: Root,
    artifact: Artifact,
    pending: Pending,
}
impl Prepared {
    pub(super) fn commit(mut self, held: &mut impl Held) -> Result<(), Error> {
        publish(held, &self.root, self.artifact, self.inventory, || Ok(()), &mut self.pending)
    }
}
impl Input {
    pub(super) fn take(s: &DocumentStore) -> Result<Option<Self>, Error> {
        let Some(folder) = &s.private else { return Ok(None) };
        let mut snapshot = s.snapshot()?;
        // The native log already records the opening's reference preferences.
        snapshot.preferences = None;
        Ok(Some(Self { inventory: s.inventory, folder: folder.clone(), snapshot }))
    }

    pub(super) fn prepare(self, native: Option<&[u8]>) -> Result<Prepared, Error> {
        let Self { inventory, folder, snapshot } = self;
        let root = FsFiles::inside(&folder, "saves").and_then(|s| s.root(true)).map_err(storage)?.unwrap();
        crate::sync_directory(&folder).map_err(storage)?;
        let (file, path, mut out) = loop {
            let file = format!("texts-{:016x}", RandomState::new().hash_one(()));
            let path = root.file(&file).map_err(storage)?;
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(out) => break (file, path, out),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(storage(e)),
            }
        };
        let mut pending = Pending::new(path.clone())?;
        let digest = snapshot.write_framed(&mut out)?;
        out.sync_all().map_err(storage)?;
        drop(out);
        root.sync().map_err(storage)?;
        pending.seal()?;
        if fingerprint(&path, &AtomicBool::new(false))? != digest {
            return Err(Error::new(DIGEST, "document generation readback"));
        }
        let item = Artifact { file, digest, manifest: None, native: native.map(sha256_hex) };
        Ok(Prepared { inventory, root, artifact: item, pending })
    }
}

impl Artifact {
    pub(super) fn archive(name: &str, manifest: &str, root: &Root, stop: &AtomicBool) -> Result<Self, Error> {
        let digest = fingerprint(&root.file(name).map_err(storage)?, stop)?;
        Ok(Self { file: name.into(), digest, manifest: Some(manifest.into()), native: None })
    }
}
