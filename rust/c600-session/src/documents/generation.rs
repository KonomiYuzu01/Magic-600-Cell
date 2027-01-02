//! The only commit point for a solve's texts is replacement of recovery.json.
//! Its serial orders commits. The previous immutable file remains live until
//! the next replacement has crossed the directory barrier. Neither a newer
//! journal nor an unselected file is a reason to change the selection.
//!
//! Every selection of texts names the session's log that lay beside it, whoever wrote it: an exit the one that it just
//! wrote, all others the last one that this opening knows, and none where there was none. So a log that the selection does
//! not name came after it, from an exit that did not come to its selection, and is never written over unseen ([`look`]). An
//! archive names none, so there a log counts as newer unless one of the two selections before it names it. The name
//! alone does not say that the log has the selected texts: whoever takes them from it compares first ([`same_texts`],
//! [`recover`]).
use super::backup::{check_stop, stale};
use super::*;
use crate::command_store::{io as storage, object_name};
use crate::persist::{
    backup::{is_cutoff_texts, Backup, Fs, Snapshot as Tabs, Tab, NEWEST_TEXTS},
    codes::{DIGEST, FORMAT, IDENTITY, SIZE, VERSION},
};
use c600_kernel::IdentityBlock;
use c600_platform::legacy::{entry_metadata, EntryMetadata};
use std::hash::{BuildHasher, RandomState};
use std::sync::atomic::{AtomicBool, Ordering};

const SELECTED: &str = "recovery.json";
const STAGED: &str = "documents";
const NUMBERED: &str = "numbered";
/// How many selections of its own an opening knows again.
const KNOWN_HEADS: usize = 8;
type Stop = AtomicBool;
type Res<T> = Result<T, Error>;
#[derive(Clone, Default)]
pub(super) enum Opening {
    #[default]
    Pending,
    Unread(Error),
    Refused(Error),
    Ready(Head),
}
impl Opening {
    pub(super) fn error(&self) -> Option<&Error> {
        match self {
            Self::Unread(e) | Self::Refused(e) => Some(e),
            Self::Pending | Self::Ready(_) => None,
        }
    }
    pub(super) fn ready(&self) -> Res<&Head> {
        match self {
            Self::Pending => Err(Error::new(FORMAT, "read the document generation before saving")),
            Self::Unread(e) | Self::Refused(e) => Err(e.clone()),
            Self::Ready(head) => Ok(head),
        }
    }
}

fn bad() -> Error {
    Error::new(FORMAT, "unreadable document generation")
}
fn hex16(s: &str) -> bool {
    s.len() == 16 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}
fn is_gen_name(s: &str) -> bool {
    let zip = s.strip_prefix("recovery-").and_then(|x| x.strip_suffix(".zip")).is_some_and(hex16);
    s == STAGED || s.strip_prefix("texts-").is_some_and(hex16) || zip
}
fn saves_root(dir: &Path, make: bool) -> io::Result<Option<Root>> {
    FsFiles::inside(dir, "saves")?.root(make)
}
/// One rule for `saves/`: stop, I/O, link, newer version or missing pin refuses; only proven corruption is `Damaged`.
enum ReadOutcome<T> {
    Missing,
    Whole(T),
    Damaged(Vec<u8>),
}
fn read_raw(path: &Path, stop: &Stop) -> Res<Option<(EntryMetadata, Vec<u8>)>> {
    check_stop(stop)?;
    if let Err(e) = std::fs::symlink_metadata(path) {
        return if e.kind() == io::ErrorKind::NotFound { Ok(None) } else { Err(storage(e)) };
    }
    let mut file = place::open(path, crate::fresh::one_name).map_err(storage)?;
    let (before, mut bytes, mut buf) = (entry_metadata(path).map_err(storage)?, Vec::new(), [0u8; 64 * 1024]);
    loop {
        check_stop(stop)?;
        let n = file.read(&mut buf).map_err(storage)?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&buf[..n]);
    }
    (entry_metadata(path).map_err(storage)? == before).then_some(Some((before, bytes))).ok_or_else(stale)
}
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Artifact {
    pub(super) file: String,
    digest: String,
    manifest: Option<String>,
    /// The SHA-256 of the session's log that lay beside the texts when they were selected. An archive names none.
    native: Option<String>,
}
impl Artifact {
    fn value(&self) -> Value {
        let opt = |s: &Option<String>| s.as_deref().map_or(Value::Null, text);
        let (m, n) = (opt(&self.manifest), opt(&self.native));
        json::object([("file", text(&self.file)), ("sha256", text(&self.digest)), ("manifest", m), ("native", n)])
    }
    fn parse(v: &Value) -> Res<Self> {
        let f = |k| v.get(k).and_then(Value::as_str).map(str::to_owned);
        let (Some(file), Some(digest)) = (f("file"), f("sha256")) else { return Err(bad()) };
        let (manifest, native) = (f("manifest"), f("native"));
        let ser = |s: &str| s.len() == 16 && s.bytes().all(|b| b.is_ascii_hexdigit());
        let zip_ok = file.strip_prefix("recovery-").and_then(|s| s.strip_suffix(".zip")).is_some_and(ser);
        let txt = file == STAGED || file.strip_prefix("texts-").is_some_and(ser);
        let ok = manifest
            .as_ref()
            .map_or(txt && native.as_deref().is_none_or(object_name), |h| object_name(h) && native.is_none() && zip_ok);
        (ok && object_name(&digest)).then_some(Self { file, digest, manifest, native }).ok_or_else(bad)
    }
    fn retire(&self, root: &Root) {
        let Ok(p) = root.file(&self.file) else { return };
        let (Ok(b), true) = (entry_metadata(&p), fingerprint(&p, &Stop::new(false)).is_ok_and(|d| d == self.digest))
        else {
            return;
        };
        if root.file(&self.file).and_then(|x| entry_metadata(&x)).is_ok_and(|n| n == b)
            && std::fs::remove_file(&p).is_ok()
        {
            place::durable_step("retire", &p);
        }
    }
    pub(super) fn archive(name: &str, manifest: &str, root: &Root, stop: &Stop) -> Res<Self> {
        let digest = fingerprint(&root.file(name).map_err(storage)?, stop)?;
        Ok(Self { file: name.into(), digest, manifest: Some(manifest.into()), native: None })
    }
}
/// The folder, the places, who tells of a folder that confirms nothing (without one that is an error), whether to number
/// the solve, and the menu.
type CommitArg<'a> = (&'a Root, &'a Places, Option<&'a Notice>, bool, Option<&'a IdentityBlock>);
type Chk<'a> = &'a mut dyn FnMut(&Path) -> Res<()>;
#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct Head {
    serial: i64,
    current: Option<Artifact>,
    previous: Option<Artifact>,
    retiring: Option<Artifact>,
}
impl Head {
    pub(super) fn matches(&self, root: &Root) -> Res<bool> {
        Ok(self == &Self::read(root)?)
    }
    /// Whether the log `digest` is known to be older than the selection: an archive is selected, which names no log itself,
    /// and a selection before it names this one.
    fn older(&self, digest: &str) -> bool {
        let named = |item: &Artifact| item.native.as_deref() == Some(digest);
        self.current.as_ref().is_some_and(|item| item.manifest.is_some())
            && [&self.previous, &self.retiring].into_iter().flatten().any(named)
    }
    fn next(&self, item: Artifact) -> Res<Self> {
        let serial = self.serial.checked_add(1).ok_or_else(bad)?;
        Ok(Self { serial, current: Some(item), previous: self.current.clone(), retiring: self.previous.clone() })
    }
    fn bytes(&self) -> Vec<u8> {
        let Value::Object(mut f) = self.current.as_ref().unwrap().value() else { unreachable!() };
        f.insert("previous".into(), self.previous.as_ref().map_or(Value::Null, Artifact::value));
        f.insert("retiring".into(), self.retiring.as_ref().map_or(Value::Null, Artifact::value));
        f.insert("generation".into(), Value::Int(self.serial));
        f.insert("version".into(), Value::Int(2));
        Value::Object(f).canonical().into_bytes()
    }
    fn read_state(root: &Root, stop: &Stop) -> Res<ReadOutcome<Self>> {
        let Some((_, bytes)) = read_raw(&root.file(SELECTED).map_err(storage)?, stop)? else {
            let s = root.file(STAGED).and_then(|p| p.try_exists()).map_err(storage)?;
            let n = root.file(NUMBERED).and_then(|p| p.try_exists()).map_err(storage)?;
            return Ok(if s || n { ReadOutcome::Damaged(Vec::new()) } else { ReadOutcome::Missing });
        };
        if bytes.len() > 4 << 20 {
            return Err(Error::new(SIZE, "recovery selection exceeds limit"));
        }
        let Ok(v) = json::parse(&bytes) else { return Ok(ReadOutcome::Damaged(bytes)) };
        if v.get("version").and_then(Value::as_i64).is_some_and(|ver| ver > 2) {
            return Err(Error::new(VERSION, "document selection version"));
        }
        let parsed = (|| {
            let serial = v.get("generation")?.as_i64().filter(|&n| n > 0 && bytes.len() <= 1024)?;
            let old = |k| v.get(k).filter(|p| **p != Value::Null).map(Artifact::parse).transpose().ok();
            let (current, previous, retiring) = (Some(Artifact::parse(&v).ok()?), old("previous")?, old("retiring")?);
            let (h, mut seen) = (Self { serial, current, previous, retiring }, BTreeSet::new());
            let dup = [&h.current, &h.previous, &h.retiring].into_iter().flatten().any(|a| !seen.insert(&a.file));
            let shape = h.previous.is_some() == (serial >= 2) && h.retiring.is_some() == (serial >= 3);
            (h.bytes() == bytes && shape && !dup).then_some(h)
        })();
        Ok(parsed.map_or(ReadOutcome::Damaged(bytes), ReadOutcome::Whole))
    }
    fn read(root: &Root) -> Res<Self> {
        match Self::read_state(root, &Stop::new(false))? {
            ReadOutcome::Missing => Ok(Self::default()),
            ReadOutcome::Whole(h) => Ok(h),
            ReadOutcome::Damaged(_) => Err(bad()),
        }
    }
    fn commit(&self, h: &mut impl Held, c: CommitArg<'_>, p: &mut Pending, f: Chk<'_>, stop: &Stop) -> Res<()> {
        let (r, pl, notice, num, menu) = c;
        let Some(place) = pl.acquire(&FsFiles::of(r.clone()), SELECTED)? else { return Err(stale()) };
        let mut rej = None;
        let io_res = r.whole(&place, &self.bytes(), |temp, path| {
            if let Err(e) = p.check().map(drop).and_then(|()| f(path)) {
                return (rej = Some(e), Err(io::ErrorKind::Interrupted.into())).1;
            }
            (std::fs::rename(temp, path)?, place::durable_step("recovery_rename", path), p.retain());
            if !r.sync_confirmed()? {
                let whole = Self::read(r).map_err(|e| io::Error::other(e.detail))? == *self;
                tell(notice.filter(|_| whole))?;
            }
            num.then(|| ensure_numbered(r, notice)).transpose()?.map_or(Ok(()), Ok).and_then(|()| r.check())
        });
        if let Some(e) = rej {
            return Err(e);
        }
        let Err(e) = io_res else { return Ok(()) };
        if !p.keep {
            return Err(storage(e));
        }
        let (err, (good, unreadable)) = (
            Error::new(layer_code::COMMIT_FATE, "document selection durability is uncertain"),
            find_good(h, menu, stop),
        );
        h.with(|s| {
            menu.inspect(|m| s.drafts.menu = Some((*m).clone()));
            (s.drafts.opening, s.drafts.good, s.drafts.unreadable) = (Opening::Refused(err.clone()), good, unreadable);
            Err(err)
        })
    }
}

type ReadCtx<'a, 'b> = (&'a HistoryReader, &'a Backup<'b>, &'a Root);
type Exp<'a> = Option<(&'a str, Option<&'a str>)>;
fn read_art((r, b, root): ReadCtx<'_, '_>, name: &str, exp: Exp<'_>, stop: &Stop) -> Res<ReadOutcome<Tabs>> {
    let path = root.file(name).map_err(storage)?;
    let Some((before, bytes)) = read_raw(&path, stop)? else { return Ok(ReadOutcome::Missing) };
    let exp_man = exp.and_then(|(_, m)| m);
    let res = if exp_man.is_some() || name.ends_with(".zip") {
        if !bytes.starts_with(b"PK\x03\x04") {
            return Ok(ReadOutcome::Damaged(bytes));
        }
        let tabs = b.recover(r, &path, exp_man, stop);
        (entry_metadata(&path).map_err(storage)? == before).then_some(tabs).ok_or_else(stale)?
    } else {
        let n = u32::from_le_bytes(bytes.get(8..12).and_then(|s| s.try_into().ok()).unwrap_or([0; 4])) as usize;
        if bytes.len() < 12 || bytes[..8] != [0; 8] || 12usize.saturating_add(n) > bytes.len() {
            return Ok(ReadOutcome::Damaged(bytes));
        }
        // What has another digest than the one that the selection names is damaged, whatever it says of its version or of
        // the kind of a document.
        if exp.is_some_and(|(digest, _)| sha256_hex(&bytes) != digest) {
            return Ok(ReadOutcome::Damaged(bytes));
        }
        if json::parse(&bytes[12..12 + n])
            .ok()
            .and_then(|v| v.get("version")?.as_i64())
            .is_some_and(|v| v > NEWEST_TEXTS)
        {
            return Err(Error::new(VERSION, "document catalogue version"));
        }
        Tabs::read_stoppable(&mut io::Cursor::new(&bytes), stop)
    };
    let is_dmg = |c: &str| matches!(c, FORMAT | DIGEST) || (c == SIZE && bytes.len() <= 64 << 20);
    match res {
        Ok(tabs) if exp.is_none_or(|(d, _)| sha256_hex(&bytes) == d) => Ok(ReadOutcome::Whole(tabs)),
        Ok(_) => Ok(ReadOutcome::Damaged(bytes)),
        Err(e) if is_dmg(e.code) => Ok(ReadOutcome::Damaged(bytes)),
        Err(e) => Err(e),
    }
}
enum LogState {
    Seen,
    Own(String, bool),
    Parsed(String, Vec<u8>, Tabs, Option<Error>),
    Damaged(String, Vec<u8>),
}
fn inspect_log(held: &mut impl Held, stop: &Stop, make: bool) -> Res<LogState> {
    check_stop(stop)?;
    let Some(place) = claim(held, make)? else { return Ok(LogState::Seen) };
    let Some(bytes) = own_log(held, &place, make)? else { return Ok(LogState::Seen) };
    check_stop(stop)?;
    let d = sha256_hex(&bytes);
    let (seen, own) =
        held.with(|s| Ok((s.drafts.seen.as_ref() == Some(&d), s.drafts.written_logs.get(&d).copied())))?;
    if seen {
        return Ok(LogState::Seen);
    }
    if let Some(dirty) = own {
        return Ok(LogState::Own(d, dirty));
    }
    Ok(match read_log(&bytes)? {
        Some(log) => {
            let (tabs, unk) = Tabs::known(log);
            LogState::Parsed(d, bytes, tabs, unk)
        }
        None => LogState::Damaged(d, bytes),
    })
}
/// The log in `bytes`, or `None` when they are proven to be none. A later version's log is an error.
pub(crate) fn read_log(bytes: &[u8]) -> Res<Option<c600_log::Log>> {
    let p = match c600_log::read(bytes) {
        Ok(log) => return Ok(Some(log)),
        Err(p) => p,
    };
    let v = c600_log::wire::decode(bytes).ok().filter(|_| p.code == c600_log::code::PERSISTENCE_VERSION);
    let v = v.filter(|v| v.get("format").and_then(Value::as_str) == Some(c600_log::FORMAT));
    let newer = v.and_then(|v| v.get("version")?.as_i64()).is_some_and(|x| x > c600_log::VERSION);
    (!newer).then_some(None).ok_or_else(|| Error::new(VERSION, p.message))
}
pub(crate) fn staged(digest: String) -> Vec<u8> {
    Head::default().next(Artifact { file: STAGED.into(), digest, manifest: None, native: None }).unwrap().bytes()
}
fn fingerprint(path: &Path, stop: &Stop) -> Res<String> {
    let mut file = place::open(path, crate::fresh::one_name).map_err(storage)?;
    let (mut hash, mut buf) = (c600_digest::Sha256::new(), [0; 64 * 1024]);
    loop {
        check_stop(stop)?;
        let n = file.read(&mut buf).map_err(storage)?;
        if n == 0 {
            return Ok(c600_digest::hex(&hash.finish()));
        }
        hash.update(&buf[..n]);
    }
}
fn load(r: &HistoryReader, b: &Backup<'_>, folder: &Path, stop: &Stop) -> Res<(Head, Option<Tabs>)> {
    let Some(root) = saves_root(folder, false).map_err(storage)? else { return Ok((Head::default(), None)) };
    let head = Head::read(&root)?;
    let tabs = match &head.current {
        Some(i) => {
            let t = match read_art((r, b, &root), &i.file, Some((&i.digest, i.manifest.as_deref())), stop)? {
                ReadOutcome::Whole(t) => t,
                ReadOutcome::Missing => return Err(bad()),
                ReadOutcome::Damaged(_) => return Err(Error::new(DIGEST, "document generation changed")),
            };
            (head == Head::read(&root)?).then_some(Some(t)).ok_or_else(stale)?
        }
        None => None,
    };
    root.check().map_err(storage).map(|()| (head, tabs))
}
type FolderTabs = (Option<Tabs>, Option<String>, Option<String>);
pub(crate) fn folder_tabs(r: &HistoryReader, b: &Backup<'_>, folder: &Path, stop: &Stop) -> Res<FolderTabs> {
    let (head, tabs) = load(r, b, folder, stop)?;
    let sel = head.current.as_ref().map(|c| c.file.clone());
    let ok = tabs.as_ref().is_some_and(|s| s.tabs.iter().all(|t| t.dirty && t.name.is_none()));
    Ok((tabs, head.current.and_then(|i| i.native).filter(|_| ok), sel))
}
/// Whether the log in `bytes` has the very texts `tabs`, as the one has that an exit wrote with its selection.
pub(crate) fn same_texts(bytes: &[u8], tabs: &Tabs) -> bool {
    let log = c600_log::read(bytes).ok().map(Tabs::known);
    log.is_some_and(|(log, unknown)| unknown.is_none() && tabs_same(&log, tabs))
}
/// A folder confirmed nothing: an error where no one tells it.
fn tell(notice: Option<&Notice>) -> io::Result<()> {
    notice.map(Notice::set).ok_or_else(|| io::Error::other(place::UNCONFIRMED_BARRIER))
}
fn sync_saves(root: &Root, notice: Option<&Notice>) -> io::Result<()> {
    match root.sync_confirmed()? {
        true => Ok(()),
        false => tell(notice),
    }
}
fn ensure_numbered(root: &Root, notice: Option<&Notice>) -> io::Result<()> {
    let marker = root.file(NUMBERED)?;
    if !marker.try_exists()? {
        (std::fs::File::create_new(&marker)?.sync_all()?, place::durable_step("numbered", &marker));
        sync_saves(root, notice)?;
    }
    Ok(())
}
pub(super) fn restore(held: &mut impl Held, menu: Option<&IdentityBlock>, stop: &Stop, make: bool) -> Res<()> {
    if let Some(m) = menu {
        held.with(|s| Ok(s.drafts.menu = Some(m.clone())))?;
    }
    if held.with(|s| Ok(s.drafts.opening.ready().is_ok()))? {
        return (check_stop(stop)?, sweep_if_locked(held), look(held, stop, make)).2;
    }
    let eff_menu = held.with(|s| Ok(s.drafts.menu.clone()))?;
    let attempt = (|| {
        check_stop(stop)?;
        let (dir, history, kernel, places, _, _) = held.with(|s| Ok(store_ctx(s)))?;
        let place = claim(held, make)?;
        let Some(folder) = dir else { return standalone(held, place, stop, make) };
        links::know(held, &folder);
        let disk = Fs::new(places, crate::fresh::one_name);
        let (head, tabs) = load(&history, &Backup::new(&kernel, eff_menu.as_ref(), &disk), &folder, stop)?;
        let c = head.current.as_ref().zip(tabs.as_ref()).map(|(c, t)| (c.digest.clone(), t.tabs.clone()));
        let set = |d: &mut Drafts, c| {
            d.unreadable.clear();
            (d.selected_tabs, d.opening, d.good) = (c, Opening::Ready(head.clone()), vec![]);
            d.selected_paths.clear();
        };
        if held.with(|s| Ok(s.drafts.written_heads.contains(&head)))? {
            return held.with(|s| Ok(set(&mut s.drafts, c)));
        }
        let Some(t) = tabs else {
            return look(held, stop, make).and_then(|()| held.with(|s| Ok(set(&mut s.drafts, None))));
        };
        (join(held, t, stop, |s| set(&mut s.drafts, c))?, links::follow(held, &folder, stop));
        Ok(())
    })();
    if let Err(e) = &attempt {
        // A stop during the look at the other generations ends that look, and does not take the place of the error.
        let op = if stop.load(Ordering::Acquire) { Opening::Refused(e.clone()) } else { Opening::Unread(e.clone()) };
        let (good, unreadable) = find_good(held, eff_menu.as_ref(), stop);
        let found = held.with(|s| Ok((s.drafts.good, s.drafts.unreadable, s.drafts.opening) = (good, unreadable, op)));
        return found.and(attempt);
    }
    (sweep_if_locked(held), look(held, stop, make)).1
}
fn tabs_same(a: &Tabs, b: &Tabs) -> bool {
    a.tabs.len() == b.tabs.len() && a.tabs.iter().all(|t| b.tabs.contains(t))
}
fn tabs_covered(sub: &Tabs, sup: &[Tab]) -> bool {
    sub.tabs.iter().all(|t| sup.iter().any(|s| s.id == t.id && s.contents == t.contents))
}
type StoreCtx = (Option<PathBuf>, Arc<HistoryReader>, Arc<Kernel>, Places, String, Option<IdentityBlock>);
fn store_ctx(s: &DocumentStore) -> StoreCtx {
    let (p, h, k) = (s.private.clone(), s.history.clone(), s.model.kernel.clone());
    (p, h, k, s.places.clone(), s.session_file.clone(), s.drafts.menu.clone())
}
fn record_kept(s: &mut DocumentStore, name: String) {
    if !s.drafts.kept.contains(&name) {
        s.drafts.kept.push(name);
    }
}
fn generations(root: &Root, skip: Option<&str>, stop: &Stop) -> Res<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    for entry in std::fs::read_dir(&root.path).map_err(storage)? {
        check_stop(stop)?;
        if let Ok(n) = entry.map_err(storage)?.file_name().into_string() {
            if is_gen_name(&n) && Some(n.as_str()) != skip {
                names.insert(n);
            }
        }
    }
    Ok(names)
}
fn scan_saves(c: ReadCtx<'_, '_>, skip: Option<&str>, stop: &Stop) -> Res<(Vec<(String, Tabs)>, Vec<String>)> {
    let (mut whole, mut unpinned) = (Vec::new(), Vec::new());
    for name in &generations(c.2, skip, stop)? {
        match read_art(c, name, None, stop) {
            Ok(ReadOutcome::Whole(tabs)) => whole.push((name.clone(), tabs)),
            Ok(ReadOutcome::Missing | ReadOutcome::Damaged(_)) => {}
            Err(e) if e.code == IDENTITY => unpinned.push(name.clone()),
            Err(e) => return Err(e),
        }
    }
    Ok((whole, unpinned))
}
/// The generations and the log that read, for a person to choose from, alongside those that could not be read and why.
/// A stop ends the look without any.
fn find_good(held: &mut impl Held, menu: Option<&IdentityBlock>, stop: &Stop) -> (Vec<String>, Vec<(String, Error)>) {
    if stop.load(Ordering::Acquire) {
        return (vec![], vec![]);
    }
    let Ok((Some(dir), r, k, p, log, m)) = held.with(|s| Ok(store_ctx(s))) else { return (vec![], vec![]) };
    let Some(root) = saves_root(&dir, false).ok().flatten() else { return (vec![], vec![]) };
    let disk = Fs::new(p, crate::fresh::one_name);
    let b = Backup::new(&k, menu.or(m.as_ref()), &disk);
    let names = match generations(&root, None, stop) {
        Ok(names) => names,
        Err(_) if stop.load(Ordering::Acquire) => return (vec![], vec![]),
        Err(e) => return (vec![], vec![("saves".into(), e)]),
    };
    let (mut g, mut skipped) = (Vec::new(), Vec::new());
    for n in names {
        match read_art((&r, &b, &root), &n, None, stop) {
            Ok(ReadOutcome::Whole(_)) => g.push(n),
            Ok(ReadOutcome::Missing) => {}
            Ok(ReadOutcome::Damaged(_)) => skipped.push((n, bad())),
            Err(_) if stop.load(Ordering::Acquire) => return (vec![], vec![]),
            Err(e) => skipped.push((n, e)),
        }
    }
    if stop.load(Ordering::Acquire) {
        return (vec![], vec![]);
    }
    match root.file(&log).map_err(storage).and_then(|p| read_raw(&p, stop)) {
        Ok(None) => {}
        Ok(Some((_, bytes))) => match read_log(&bytes) {
            Ok(Some(l)) => match Tabs::known(l).1 {
                None => g.push(log),
                Some(e) => skipped.push((log, e)),
            },
            Ok(None) => skipped.push((log, Error::new(FORMAT, "unreadable session log"))),
            Err(e) => skipped.push((log, e)),
        },
        Err(_) if stop.load(Ordering::Acquire) => return (vec![], vec![]),
        Err(e) => skipped.push((log, e)),
    }
    (g, skipped)
}
pub(super) fn recover(held: &mut impl Held, pick: Option<&str>, menu: Option<&IdentityBlock>, stop: &Stop) -> Res<()> {
    // It has no answer to tell a notice in. What it writes and goes on with is read back whole all the same.
    let notice = Some(&Notice::default());
    check_stop(stop)?;
    if held.with(|s| Ok(s.drafts.opening.ready().is_ok()))? {
        return (sweep_if_locked(held), look(held, stop, false)).1;
    }
    let (private, history, kernel, places, log_name, stored_menu) = held.with(|s| Ok(store_ctx(s)))?;
    let eff_menu = menu.cloned().or(stored_menu);
    let Some(folder) = private else { return claim(held, false).and_then(|p| standalone(held, p, stop, false)) };
    let disk = Fs::new(places.clone(), crate::fresh::one_name);
    let b = Backup::new(&kernel, eff_menu.as_ref(), &disk);
    let root_opt = saves_root(&folder, false).map_err(storage)?;
    let head_out = root_opt.as_ref().map_or(Ok(ReadOutcome::Missing), |r| Head::read_state(r, stop))?;
    if matches!(head_out, ReadOutcome::Missing) {
        held.with(|s| Ok(s.drafts.opening = Opening::Pending))?;
        return restore(held, eff_menu.as_ref(), stop, false);
    }
    let mut damaged_sel = None;
    if let ReadOutcome::Whole(ref head) = head_out {
        let (root, cur) = (root_opt.as_ref().unwrap(), head.current.as_ref().unwrap());
        match read_art((&history, &b, root), &cur.file, Some((&cur.digest, cur.manifest.as_deref())), stop)? {
            ReadOutcome::Whole(_) if pick.is_some_and(|c| c != cur.file) => {
                return Err(Error::new(layer_code::ARGUMENT_FORM, "the selected generation is already whole"));
            }
            ReadOutcome::Whole(_) => {
                // The selection and its texts were read back just now, so a folder that confirms nothing is no obstacle.
                (inspect_log(held, stop, false)?, sync_saves(root, notice).map_err(storage)?);
                (head.serial <= 1).then(|| ensure_numbered(root, notice)).transpose().map_err(storage)?;
                held.with(|s| Ok(s.drafts.opening = Opening::Pending))?;
                return restore(held, eff_menu.as_ref(), stop, false);
            }
            ReadOutcome::Missing => {}
            ReadOutcome::Damaged(bytes) => damaged_sel = Some((cur.file.clone(), bytes)),
        }
    }

    let locked = history.recovery_folder()?;
    let root = saves_root(&locked, true).map_err(storage)?.unwrap();
    let (sel_path, log_out) = (root.file(SELECTED).map_err(storage)?, inspect_log(held, stop, false)?);
    // An empty selection holds as much as a missing one.
    let prior_rec = match &head_out {
        ReadOutcome::Whole(h) => h.bytes(),
        ReadOutcome::Damaged(b) => b.clone(),
        ReadOutcome::Missing => Vec::new(),
    };
    let skip = if let ReadOutcome::Whole(h) = &head_out { h.current.as_ref().map(|c| c.file.as_str()) } else { None };
    let (whole_files, unpinned) = scan_saves((&history, &b, &root), skip, stop)?;
    let id_err = || Error::new(IDENTITY, "missing menu pin");
    let bad_pin = !matches!(head_out, ReadOutcome::Whole(_)) || pick.is_some_and(|p| unpinned.iter().any(|u| u == p));
    if !unpinned.is_empty() && bad_pin {
        return Err(id_err());
    }
    let whole_log = if let LogState::Parsed(d, _, t, None) = &log_out { Some((d.as_str(), t)) } else { None };
    let mut proven = None;
    if let ReadOutcome::Whole(h) = &head_out {
        // From the newest to the oldest: its texts, and then the log that it names. Where the one before names the same log,
        // that log is older than the one before.
        let line: Vec<_> = [&h.current, &h.previous, &h.retiring].into_iter().flatten().collect();
        for (at, a) in line.iter().enumerate() {
            if proven.is_none() && at > 0 && unpinned.contains(&a.file) {
                return Err(id_err());
            }
            let came = line.get(at + 1).is_none_or(|before| before.native != a.native);
            let log = whole_log.filter(|(d, _)| came && a.native.as_deref() == Some(*d));
            proven = proven
                .or_else(|| whole_files.iter().find(|(n, _)| n == &a.file).cloned())
                .or_else(|| log.map(|(_, t)| (log_name.clone(), t.clone())));
        }
    }
    let chosen = if let Some(want) = pick {
        if want == log_name {
            if let LogState::Parsed(_, _, _, Some(err)) = &log_out {
                return Err(err.clone());
            }
        }
        let bad_p = || Error::new(layer_code::ARGUMENT_FORM, format!("`{want}` is not a readable recovery candidate"));
        let got = (want == log_name).then(|| whole_log.map(|(_, t)| (log_name.clone(), t.clone()))).flatten();
        Some(got.or_else(|| whole_files.iter().find(|(n, _)| n == want).cloned()).ok_or_else(bad_p)?)
    } else if proven.is_some() {
        proven
    } else {
        let mut cands = whole_files.clone();
        if let Some((_, lt)) = whole_log.filter(|(_, lt)| !lt.tabs.is_empty() || cands.is_empty()) {
            if !cands.iter().any(|(_, t)| tabs_same(t, lt)) {
                cands.push((log_name.clone(), lt.clone()));
            }
        }
        if cands.len() <= 1 || cands.iter().all(|(_, t)| tabs_same(t, &cands[0].1)) {
            cands.into_iter().next()
        } else {
            let msg = "multiple readable document generations exist; choose one to recover";
            held.with(|s| Ok(s.drafts.good = cands.into_iter().map(|(n, _)| n).collect()))?;
            return Err(Error::new(layer_code::CONFIRMATION_REQUIRED, msg));
        }
    };
    let (chosen_name, chosen_tabs) = chosen.map_or_else(|| (None, Tabs::default()), |(n, t)| (Some(n), t));
    let chosen_tabs = Hashed::of(chosen_tabs, stop)?;
    // What is written is a snapshot of the open documents with the chosen texts beside them. In this one step the store is
    // as it was again: the texts join it only once they are selected, beside whatever is open by then.
    let (mut input, taken) = held.with(|s| {
        let saved = (s.documents.clone(), s.active.clone(), s.numbers, s.inventory, s.drafts.clone());
        chosen_tabs.join(s);
        let input = Input::take(s).map(|input| {
            input.map(|mut input| {
                // The places are those of the chosen texts. They are not written here, since the chosen ones get their files
                // from them: a document that was opened meanwhile has another one's beside it.
                let astray = links::astray(s, &input.snapshot.tabs, true);
                links::part(&mut input.snapshot.tabs, &astray);
                input
            })
        });
        (s.documents, s.active, s.numbers, s.inventory, s.drafts) = saved;
        Ok((input?.unwrap(), s.inventory))
    })?;
    if let LogState::Own(d, _) | LogState::Parsed(d, ..) | LogState::Damaged(d, _) = &log_out {
        input.log = Some(d.clone());
    }
    let final_tabs = input.snapshot.tabs.clone();
    check_stop(stop)?;
    let mut prepared = input.prepare(None)?;
    check_stop(stop)?;
    let cur_rec = |p: &Path| match std::fs::read(p) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        read => read,
    };
    if cur_rec(&sel_path).map_err(storage)? != prior_rec {
        return Err(stale());
    }
    let mut new_kept = Vec::new();
    if let ReadOutcome::Damaged(ref raw_rec) = head_out {
        if !raw_rec.is_empty() {
            new_kept.push(keep_named(held, "recovery.unread", ".json", true, raw_rec)?);
        }
    }
    if let Some((ref sel_name, ref raw_sel)) = damaged_sel {
        let (pfx, sfx) = match sel_name.strip_suffix(".zip") {
            Some(s) => (format!("{s}.unread"), ".zip"),
            None => (format!("{sel_name}.unread"), ""),
        };
        new_kept.push(keep_named(held, &pfx, sfx, true, raw_sel)?);
        if let Some(old_place) = places.acquire(&FsFiles::of(root.clone()), sel_name)? {
            let p = root.file(sel_name).map_err(storage)?;
            old_place
                .naming(|| {
                    if p.try_exists()? && std::fs::read(&p)? == *raw_sel {
                        (place::remove_file(&p)?, place::durable_step("aside_remove", &p));
                    }
                    Ok(())
                })
                .map_err(storage)?;
            sync_saves(&root, notice).map_err(storage)?;
        }
    }
    let (mut new_seen, mut new_held) = (None, None);
    match log_out {
        LogState::Seen => {}
        LogState::Own(d, dirty) => (new_seen, new_held) = (Some(d), Some(dirty)),
        LogState::Damaged(d, bytes) => (new_seen = Some(d), new_kept.push(keep(held, "unread", &bytes)?)).0,
        LogState::Parsed(d, bytes, lt, unk) => {
            new_seen = Some(d);
            if unk.is_some() || (chosen_name.as_deref() != Some(log_name.as_str()) && !tabs_covered(&lt, &final_tabs)) {
                new_kept.push(keep(held, "unread", &bytes)?);
            }
        }
    }
    for (wname, wtabs) in &whole_files {
        let keep_it = !wname.starts_with("texts-") || !tabs_covered(wtabs, &final_tabs);
        if chosen_name.as_deref() != Some(wname.as_str()) && keep_it {
            new_kept.push(wname.clone());
        }
    }
    new_kept.extend(unpinned);
    let cp_pfx = format!("{}.checkpoint-", log_name.strip_suffix(LOG_SUFFIX).unwrap_or(&log_name));
    for e in std::fs::read_dir(&root.path).into_iter().flatten().flatten() {
        if let Ok(n) = e.file_name().into_string() {
            if n.starts_with(&cp_pfx) && n.ends_with(LOG_SUFFIX) {
                new_kept.push(n);
            }
        }
    }
    let next = Head::default().next(prepared.artifact)?;
    let next_digest = next.current.as_ref().unwrap().digest.clone();
    next.commit(
        held,
        (&root, &places, notice, true, eff_menu.as_ref()),
        &mut prepared.pending,
        &mut |p| (cur_rec(p).map_err(storage)? == prior_rec).then_some(()).ok_or_else(stale),
        stop,
    )?;
    held.with(|s| {
        s.drafts.menu = eff_menu.or_else(|| s.drafts.menu.take());
        // What was typed, made or closed since the snapshot stays, and is still to be saved.
        let since = s.inventory != taken;
        chosen_tabs.join(s);
        (s.drafts.saved_inventory, s.drafts.unseen) = (if since { taken } else { s.inventory }, None);
        s.drafts.seen = new_seen.or_else(|| s.drafts.seen.take());
        new_held.inspect(|&h| s.drafts.held = h);
        new_kept.into_iter().for_each(|k| record_kept(s, k));
        (s.drafts.selected_tabs, s.drafts.selected_paths) = (Some((next_digest, final_tabs)), BTreeMap::new());
        s.drafts.written_heads.push(next.clone());
        s.drafts.unreadable.clear();
        Ok((s.drafts.opening, s.drafts.good) = (Opening::Ready(next), vec![]))
    })?;
    (links::follow(held, &locked, &Stop::new(false)), sweep_if_locked(held));
    Ok(())
}
fn standalone(held: &mut impl Held, place: Option<Place>, stop: &Stop, make: bool) -> Res<()> {
    if let Some(bytes) = place.as_ref().map(|p| own_log(held, p, make)).transpose()?.flatten() {
        let d = sha256_hex(&bytes);
        if let Some(dirty) = held.with(|s| Ok(s.drafts.written_logs.get(&d).copied()))? {
            return held.with(|s| {
                check_stop(stop)?;
                Ok((s.drafts.held, s.drafts.seen, s.drafts.opening) = (dirty, Some(d), Opening::Ready(Head::default())))
            });
        }
    }
    let (drafts, kept) = place.map_or(Ok((vec![], None)), |place| drafts(held, &place, make))?;
    held.with(|s| {
        check_stop(stop)?;
        s.drafts.held = !drafts.is_empty();
        for (n, k, c) in drafts {
            let id = s.insert(&n, k, None, c, None);
            s.drafts.back.push(id);
        }
        (s.drafts.kept.extend(kept), s.drafts.opening = Opening::Ready(Head::default()));
        Ok(())
    })
}
fn look(held: &mut impl Held, stop: &Stop, make: bool) -> Res<()> {
    let Some(folder) = held.with(|s| Ok(s.private.clone()))? else { return Ok(()) };
    let looked = (|| {
        let head = held.with(|s| Ok(s.drafts.opening.ready().ok().cloned()))?.unwrap_or_default();
        let selected = head.current.clone();
        match inspect_log(held, stop, make)? {
            LogState::Seen => Ok(()),
            LogState::Own(d, dirty) => held.with(|s| Ok((s.drafts.held, s.drafts.seen) = (dirty, Some(d)))),
            LogState::Damaged(d, bytes) => {
                let k = keep(held, "unread", &bytes)?;
                held.with(|s| Ok((s.drafts.seen = Some(d), record_kept(s, k)).0))
            }
            LogState::Parsed(d, bytes, tabs, unk) => {
                let same = selected.as_ref().is_some_and(|item| item.native.as_ref() == Some(&d));
                // Every selection but an archive names the log that lay beside it, or that there was none. Another one is
                // newer, from a save that did not come to its selection, or not this program's: its texts are kept before
                // a save writes over it. An archive has no place for the name of a log, so beside one only a log that a
                // selection before it names is known as an older one.
                let other = !same && selected.is_some() && !head.older(&d);
                let covered = |s: &DocumentStore| {
                    s.drafts.selected_tabs.as_ref().is_some_and(|(_, texts)| tabs_covered(&tabs, texts))
                };
                let lost = !same && unk.is_some() || other && !held.with(|s| Ok(covered(s)))?;
                let kept = lost.then(|| keep(held, "unread", &bytes)).transpose()?;
                let rec = |s: &mut DocumentStore| {
                    (s.drafts.seen = Some(d), kept.into_iter().for_each(|k| record_kept(s, k))).0
                };
                if selected.is_none() && !same && !tabs.tabs.is_empty() {
                    join(held, tabs, stop, rec)?;
                    Ok(links::follow(held, &folder, stop))
                } else {
                    held.with(|s| Ok(rec(s)))
                }
            }
        }
    })();
    held.with(|s| Ok(s.drafts.unseen = looked.as_ref().err().cloned()))?;
    looked
}
fn join(held: &mut impl Held, snap: Tabs, stop: &Stop, record: impl FnOnce(&mut DocumentStore)) -> Res<()> {
    let texts = Hashed::of(snap, stop)?;
    held.with(|s| {
        check_stop(stop)?;
        texts.join(s);
        Ok(record(s))
    })
}
/// Texts that were read, with their digests, so that they join the open documents in one step under the store's lock.
struct Hashed(Option<String>, Vec<(Tab, String)>);
impl Hashed {
    fn of(snap: Tabs, stop: &Stop) -> Res<Self> {
        let mut texts = Vec::new();
        for tab in snap.tabs {
            let mut hash = c600_digest::Sha256::new();
            for piece in tab.contents.chunks(4 << 20) {
                (check_stop(stop)?, hash.update(piece));
            }
            texts.push((tab, c600_digest::hex(&hash.finish())));
        }
        Ok(Self(snap.active, texts))
    }
    fn join(&self, s: &mut DocumentStore) {
        let (alone, mut active) = (s.documents.is_empty(), self.0.clone());
        for (tab, digest) in self.1.iter().cloned() {
            let dup = s.documents.get(&tab.id).is_some_and(|d| {
                d.digest == digest && d.kind == tab.kind && d.detached == tab.name && (!tab.dirty || d.dirty())
            });
            if dup {
                continue;
            }
            let id = s.unused_id(&tab.id);
            if self.0.as_ref() == Some(&tab.id) {
                active = Some(id.clone());
            }
            let (number, sure) = (s.number(), !tab.dirty || tab.saved.as_ref() != Some(&digest));
            let (kind, detached, contents, saved) = (tab.kind, tab.name, tab.contents, tab.saved);
            let (edit, file, link, was, note) = (number, None, None, None, None);
            let d = Doc { number, edit, kind, file, detached, link, was, note, contents, saved, digest, sure };
            (s.drafts.back.push(id.clone()), s.documents.insert(id, d));
        }
        s.inventory += 1;
        if alone {
            (s.active, s.drafts.saved_inventory) = (active, s.inventory);
        } else if s.active.is_none() {
            s.active = active;
        }
    }
}

pub(super) fn require(held: &mut impl Held, own: bool) -> Res<()> {
    let go = Stop::new(false);
    let (private, retry) = held.with(|s| {
        Ok((s.private.clone(), matches!(s.drafts.opening, Opening::Unread(_)).then(|| s.drafts.menu.clone())))
    })?;
    let Some(folder) = private else { return restore(held, None, &go, true) };
    if let Some(menu) = retry {
        let _ = restore(held, menu.as_ref(), &go, own);
    }
    let head = held.with(|s| s.drafts.opening.ready().cloned())?;
    if saves_root(&folder, false).map_err(storage)?.as_ref().map(Head::read).transpose()?.unwrap_or_default() != head {
        return Err(stale());
    }
    if own || head.current.is_none() {
        look(held, &go, own)?;
    }
    Ok(sweep_if_locked(held))
}
fn sweep_if_locked(held: &mut impl Held) {
    let Ok(Some((folder, head, places, cached))) = held.with(|s| {
        if s.drafts.swept
            || s.history.recovery_folder().is_err()
            || s.history.prefix().is_err()
            || s.drafts.opening.ready().is_err()
        {
            return Ok(None);
        }
        s.drafts.swept = true;
        let (dir, h) = (s.history.recovery_folder()?, s.drafts.opening.ready()?.clone());
        Ok(Some((dir, h, s.places.clone(), s.drafts.selected_tabs.clone())))
    }) else {
        return;
    };
    // The store swept the solve's own files when it was opened or accepted; to list them again takes longer for a long solve.
    place::sweep_saves(&folder);
    let Some(root) = saves_root(&folder, false).ok().flatten() else { return };
    if Head::read(&root).ok().as_ref() != Some(&head) {
        return;
    }
    head.retiring.as_ref().inspect(|r| r.retire(&root));
    let sel_tabs = match &head.current {
        None => Some(Vec::new()),
        Some(c) => match cached {
            Some((d, tabs)) if d == c.digest => Some(tabs),
            _ if c.manifest.is_none() => {
                let f = root.file(&c.file).ok().and_then(|p| place::open(&p, crate::fresh::one_name).ok());
                f.and_then(|mut f| Tabs::read(&mut f).ok()).map(|t| t.tabs)
            }
            _ => None,
        },
    };
    let keep = [head.current.as_ref().map(|a| a.file.as_str()), head.previous.as_ref().map(|a| a.file.as_str())];
    let Ok(entries) = std::fs::read_dir(&root.path) else { return };
    let (files, mut removed, go) = (FsFiles::of(root.clone()), false, Stop::new(false));
    for name in entries.flatten().filter_map(|e| e.file_name().into_string().ok()) {
        if !name.strip_prefix("texts-").is_some_and(hex16) || keep.contains(&Some(name.as_str())) {
            continue;
        }
        let (Ok(Some(place)), Ok(path)) = (places.acquire(&files, &name), root.file(&name)) else { continue };
        let Ok(Some((before, bytes))) = read_raw(&path, &go) else { continue };
        let parsed = Tabs::read(&mut io::Cursor::new(&bytes)).ok();
        if is_cutoff_texts(&bytes) || sel_tabs.as_ref().zip(parsed).is_some_and(|(s, c)| tabs_covered(&c, s)) {
            let _ = place.naming(|| {
                let same = root.file(&name).and_then(|p| entry_metadata(&p)).is_ok_and(|now| now == before);
                if same && place::remove_file(&path).is_ok() {
                    (removed = true, place::durable_step("sweep_remove", &path));
                }
                Ok(())
            });
        }
    }
    if removed {
        let _ = root.sync_confirmed();
    }
    pictures::sweep(held, &root, |name| texts_in(&root, name));
}
/// The texts that the file `name` in `saves` holds, for the pictures that they name. `None` when it does not say, as one that
/// does not read, is a later version's or is none that this build knows.
fn texts_in(root: &Root, name: &str) -> Option<Vec<(DocumentKind, Arc<Vec<u8>>)>> {
    // The selection names texts by their file. What a stopped write left was never a text of the session.
    if matches!(name, SELECTED | NUMBERED | links::PLACES | pictures::STORE) || place::temporary_name(name) {
        return Some(Vec::new());
    }
    let (_, bytes) = read_raw(&root.file(name).ok()?, &Stop::new(false)).ok()??;
    if name.ends_with(LOG_SUFFIX) {
        let documents = read_log(&bytes).ok()??.documents.into_iter();
        return documents.map(|doc| Some((DocumentKind::named(&doc.kind)?, Arc::new(doc.contents)))).collect();
    }
    match name.strip_prefix("texts-").is_some_and(hex16) || name == STAGED {
        true if is_cutoff_texts(&bytes) => Some(Vec::new()),
        true => Some(
            Tabs::read(&mut io::Cursor::new(&bytes)).ok()?.tabs.into_iter().map(|t| (t.kind, t.contents)).collect(),
        ),
        false => None,
    }
}
pub(super) struct Pending {
    path: PathBuf,
    created: EntryMetadata,
    verified: Option<EntryMetadata>,
    keep: bool,
}
impl Pending {
    pub(super) fn new(path: PathBuf) -> Res<Self> {
        Ok(Self { created: entry_metadata(&path).map_err(storage)?, path, verified: None, keep: false })
    }
    pub(super) fn seal(&mut self) -> Res<()> {
        Ok(self.verified = Some(self.check()?))
    }
    fn check(&self) -> Res<EntryMetadata> {
        let now = entry_metadata(&self.path).map_err(storage)?;
        let ok = place::same_temp(&self.created, self.verified.as_ref(), &now);
        ok.then_some(now).ok_or_else(|| Error::new(DIGEST, "document generation changed"))
    }
    pub(super) fn retain(&mut self) {
        self.keep = true;
    }
}
impl Drop for Pending {
    fn drop(&mut self) {
        if !self.keep && self.check().is_ok() {
            let _ = place::remove_file(&self.path);
        }
    }
}
/// The texts of an artifact, with the whole paths of their documents' files ([`links::paths`]).
pub(super) type Texts = (Vec<Tab>, BTreeMap<String, String>);
type PubArg<'a> = ((Artifact, Texts), (u64, Option<&'a Notice>), Option<&'a IdentityBlock>);
type Val<'a> = &'a mut dyn FnMut() -> Res<()>;
/// Selects the texts of an artifact. The places were written before, or none of its texts is beside another file's
/// ([`links::astray`]).
pub(super) fn publish(h: &mut impl Held, r: &Root, a: PubArg<'_>, f: Val<'_>, p: &mut Pending, stop: &Stop) -> Res<()> {
    let ((artifact, (tabs, paths)), (inventory, notice), menu) = a;
    if let Some(m) = menu {
        h.with(|s| Ok(s.drafts.menu = Some(m.clone())))?;
    }
    let (places, old) = h.with(|s| Ok((s.places.clone(), s.drafts.opening.ready()?.clone())))?;
    if old.current.is_none() {
        look(h, stop, false)?;
    }
    let (next_digest, next) = (artifact.digest.clone(), old.next(artifact)?);
    h.with(|s| {
        // A selection that may not have lasted is the last one or the one before it: a long session forgets the others.
        let heads = &mut s.drafts.written_heads;
        heads.drain(..heads.len().saturating_sub(KNOWN_HEADS));
        Ok(heads.push(next.clone()))
    })?;
    next.commit(
        h,
        (r, &places, notice, old.serial <= 1, menu),
        p,
        &mut |_| (old == Head::read(r)?).then_some(()).ok_or_else(stale).and_then(|()| f()),
        stop,
    )?;
    h.with(|s| {
        (s.drafts.selected_tabs, s.drafts.selected_paths) = (Some((next_digest, tabs)), paths);
        Ok((s.drafts.opening, s.drafts.good, s.drafts.saved_inventory) = (Opening::Ready(next), vec![], inventory))
    })?;
    [old.previous, old.retiring].into_iter().flatten().for_each(|o| o.retire(r));
    // The places that could not stand beside the texts before. Without them a text has no file, and the keeper tries again.
    if !h.with(|s| Ok(links::stand(s)))? {
        let _ = links::keep(h, r);
    }
    Ok(())
}

pub(super) struct Input {
    pub(super) inventory: u64,
    folder: PathBuf,
    pub(super) snapshot: Tabs,
    /// The whole paths of the files that the documents have ([`links::paths`]).
    paths: BTreeMap<String, String>,
    /// The session's log that lies in the folder, as far as this opening knows ([`Drafts::seen`]).
    log: Option<String>,
}
/// Says between two steps of a writing whether it goes on. An error ends it, with nothing selected and nothing left behind.
type Go<'a> = &'a dyn Fn() -> Res<()>;
/// A file that is written only while the writing goes on.
struct While<'a>(&'a mut std::fs::File, Go<'a>);
impl io::Write for While<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        (self.1)().map_err(|e| io::Error::other(e.detail))?;
        self.0.write(bytes)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}
pub(super) struct Prepared {
    inventory: u64,
    root: Root,
    artifact: Artifact,
    texts: Tabs,
    paths: BTreeMap<String, String>,
    pending: Pending,
}
impl Prepared {
    pub(super) fn commit(self, held: &mut impl Held, notice: Option<&Notice>) -> Res<()> {
        self.commit_while(held, notice, &|| Ok(()))
    }
    /// Asks `go` last when nothing but the rename is left to do.
    pub(super) fn commit_while(self, held: &mut impl Held, notice: Option<&Notice>, go: Go<'_>) -> Res<()> {
        let Self { inventory, root, mut artifact, mut texts, paths, mut pending } = self;
        let stop = Stop::new(false);
        if links::keep(held, &root).is_err() {
            // No text waits for the places. One that has another file there than its own is written as one without a file.
            let astray = held.with(|s| Ok(links::astray(s, &texts.tabs, false)))?;
            if !astray.is_empty() {
                links::part(&mut texts.tabs, &astray);
                (artifact, pending) = written(&root, &texts, artifact.native, go)?;
            }
        }
        let args = ((artifact, (texts.tabs, paths)), (inventory, notice), None);
        publish(held, &root, args, &mut || go(), &mut pending, &stop)
    }
}
impl Input {
    pub(super) fn take(s: &DocumentStore) -> Res<Option<Self>> {
        let Some(folder) = &s.private else { return Ok(None) };
        let mut snapshot = s.snapshot()?;
        snapshot.preferences = None;
        let (inventory, log, paths) = (s.inventory, s.drafts.seen.clone(), links::paths(s));
        Ok(Some(Self { inventory, folder: folder.clone(), snapshot, paths, log }))
    }
    /// `native` is the log that is written with these texts, just before they are selected.
    pub(super) fn prepare(self, native: Option<&[u8]>) -> Res<Prepared> {
        self.prepare_while(native, &|| Ok(()))
    }
    pub(super) fn prepare_while(self, native: Option<&[u8]>, go: Go<'_>) -> Res<Prepared> {
        let Self { inventory, folder, snapshot, paths, log } = self;
        let root = saves_root(&folder, true).map_err(storage)?.unwrap();
        place::sync_dir(&folder, true).map_err(storage)?;
        let (artifact, pending) = written(&root, &snapshot, native.map(sha256_hex).or(log), go)?;
        Ok(Prepared { inventory, root, artifact, texts: snapshot, paths, pending })
    }
}
/// A new file in `root` that holds `texts`, beside which the log `native` lies.
fn written(root: &Root, texts: &Tabs, native: Option<String>, go: Go<'_>) -> Res<(Artifact, Pending)> {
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
    let digest = texts.write_framed(&mut While(&mut out, go))?;
    (place::durable_step("texts_write", &path), go()?);
    (out.sync_all().map_err(storage)?, place::durable_step("texts_sync", &path));
    (drop(out), go()?);
    (root.sync().map_err(storage)?, pending.seal()?, go()?);
    if fingerprint(&path, &Stop::new(false))? != digest {
        return Err(Error::new(DIGEST, "document generation readback"));
    }
    Ok((Artifact { file, digest, manifest: None, native }, pending))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{disk::FsDisk, JournalStore};

    /// A store whose stop is raised at its use of this number.
    struct Late<'a>(&'a mut DocumentStore, &'a Stop, usize, usize);
    impl Held for Late<'_> {
        fn with<T>(&mut self, f: impl FnOnce(&mut DocumentStore) -> Res<T>) -> Res<T> {
            self.3 += 1;
            if self.3 == self.2 {
                self.1.store(true, Ordering::Release);
            }
            f(self.0)
        }

        fn opened(&self) -> Vec<Opened> {
            Held::opened(self.0)
        }
    }

    /// The selection does not read, and the stop comes while the other generations are looked for: the answer and the
    /// store say what does not read, and not that somebody stopped it.
    #[test]
    fn a_stop_after_the_read_failed_hides_no_error() {
        let base = std::env::current_exe().unwrap().with_file_name(format!("late-stop-{}", std::process::id()));
        std::fs::create_dir_all(base.join("saves")).unwrap();
        std::fs::write(base.join("saves").join(SELECTED), b"damaged").unwrap();
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let kernel = Arc::new(Kernel::load(&assets).unwrap());
        let journal = JournalStore::create(Box::new(FsDisk::new(&base).unwrap())).unwrap();
        let restored = |at: usize| {
            let files = Box::new(MemFiles::new());
            let (table, history) = (Table::h08(), journal.history_reader());
            let mut store = DocumentStore::new(kernel.clone(), table, history, files, "session.c600log");
            store.set_session_files(Box::new(FsFiles::inside(&base, "saves").unwrap()));
            let stop = Stop::new(false);
            let mut held = Late(&mut store, &stop, at, 0);
            let error = restore(&mut held, None, &stop, false).unwrap_err();
            let uses = held.3;
            (uses, stop.load(Ordering::Acquire), error, store.drafts())
        };
        let (uses, _, plain, drafts) = restored(0);
        assert_eq!(plain.code, FORMAT);
        // The last use keeps what was found, and the one before it begins the look at the other generations.
        let (_, stopped, late, late_drafts) = restored(uses - 1);
        assert!(stopped);
        assert_eq!((late.code, late.detail, late_drafts), (plain.code, plain.detail, drafts));
        drop(journal);
        std::fs::remove_dir_all(&base).unwrap();
    }
}
