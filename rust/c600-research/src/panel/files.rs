//! The research host's file grant (PS3.17, LB5.18): the files the session's user granted to the host, by name. A row
//! reads a granted file's bytes as the grant captured them and writes only a file granted for writing; a name the
//! grant does not hold is refused with `LG3:capability.not_granted`. The grant is the host's own: nothing here opens a
//! file dialog or reaches a path the grant does not name.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use c600_session::admission::session_storage;
use c600_session::fresh::{barrier, refuse_unfinished, step, there, Own, Step};

use crate::Cancel;

fn denied() -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, "file is in session storage, linked or changed since the grant")
}

pub use saved::first as first_indexes;

fn token() -> u64 {
    c600_command::token::fresh_epoch(&Default::default())
}

/// What one job puts on disk. Until [`Made::keep`] all of it can be taken back: [`Made::fail`] says what stays, and
/// dropping it takes back what goes.
#[derive(Debug, Default)]
pub(super) struct Made {
    /// The job's temporary files.
    temporary: Own,
    /// The names that nothing had before.
    taken: Own,
    /// The files that were replaced, oldest first, each with the copy of its earlier bytes.
    replaced: Vec<(PathBuf, PathBuf)>,
}

impl Made {
    /// Writes and syncs `bytes` in the temporary file `at`.
    fn stage(&mut self, at: &Path, bytes: &[u8], cancel: &Cancel, failed: fn(io::Error) -> Error) -> Result<(), Error> {
        let mut file = self.temporary.create(at).map_err(failed)?;
        for block in bytes.chunks(64 * 1024) {
            checkpoint(cancel)?;
            step(Step::Write, at).and_then(|()| file.write_all(block)).map_err(failed)?;
        }
        step(Step::Sync, at).and_then(|()| file.sync_all()).map_err(failed)
    }

    /// Keeps `bytes`, which the file `at` holds, in a temporary file beside it.
    fn copy(&mut self, at: &Path, mut bytes: impl Read) -> io::Result<PathBuf> {
        let copy = at.with_file_name(format!(".{:x}.replaced", token()));
        let mut file = self.temporary.create(&copy)?;
        step(Step::Write, &copy)?;
        io::copy(&mut bytes, &mut file)?;
        step(Step::Sync, &copy)?;
        file.sync_all()?;
        Ok(copy)
    }

    /// Gives the temporary file `from` the name `to`, which nothing may have. Only a hard link does that and never
    /// replaces a file, so a drive without them is refused.
    fn take(&mut self, from: &Path, to: &Path) -> io::Result<()> {
        step(Step::Link, to).and_then(|()| fs::hard_link(from, to)).map_err(|e| match e.kind() {
            io::ErrorKind::AlreadyExists => e,
            kind => io::Error::new(kind, format!("this drive made no hard link for `{}`: {e}", to.display())),
        })?;
        self.taken.took(to);
        self.temporary.retire(from);
        Ok(())
    }

    /// Gives the temporary file `from` the name `to`. The file that has it is replaced, and `copy` has its bytes.
    fn replace(&mut self, from: &Path, to: &Path, copy: Option<PathBuf>) -> io::Result<()> {
        step(Step::Replace, to)?;
        fs::rename(from, to)?;
        self.temporary.forget(from);
        match copy {
            Some(copy) => {
                self.temporary.forget(&copy);
                self.replaced.push((to.to_owned(), copy));
            }
            None => self.taken.took(to),
        }
        Ok(())
    }

    /// Takes everything back: whether each replaced file has its earlier bytes again, and what stays.
    fn undo(&mut self) -> (bool, Vec<String>) {
        let mut stays = Vec::new();
        for (at, copy) in std::mem::take(&mut self.replaced).into_iter().rev() {
            if let Err(e) = step(Step::Undo, &at).and_then(|()| fs::rename(&copy, &at)) {
                let (at, copy) = (at.display(), copy.display());
                stays.push(format!("`{at}` was not put back ({e}), and its earlier bytes are in `{copy}`"));
            }
        }
        let restored = stays.is_empty();
        if !restored {
            // The files that stand may name the new ones.
            self.taken.keep();
            stays.push("what the job made stays with it".to_owned());
        }
        stays.extend(self.temporary.undo());
        stays.extend(self.taken.undo());
        (restored, stays)
    }

    /// Takes everything back: `error`, and what stays. When a replaced file did not get its earlier bytes again, nobody
    /// can say which of the two states counts, and the error is that.
    pub(super) fn fail(&mut self, mut error: Error) -> Error {
        let (restored, stays) = self.undo();
        if !restored {
            error = Error::new(code::COMMIT_FATE, format!("{}: {}", error.code, error.detail));
        }
        for stay in stays {
            error.detail = format!("{}; {stay}", error.detail);
        }
        error
    }

    /// The job succeeded: only the copies and the temporary files go.
    pub(super) fn keep(&mut self) {
        for (_, copy) in self.replaced.drain(..) {
            self.temporary.took(&copy);
        }
        self.taken.keep();
        self.temporary.undo();
    }
}

impl Drop for Made {
    fn drop(&mut self) {
        self.undo();
    }
}

/// The solver's own claims have pictures: each is granted for reading under this and its SHA-256.
const PICTURE: &str = "picture/";
/// The most bytes of such a picture.
pub const PICTURE_BYTES: usize = 16 << 20;

/// Whether `bytes` are one whole PNG: the signature, a header with a size and a colour that a PNG has, chunks that fill
/// the file to its last byte, image data among them, and the end. Its pixels are not read: whoever draws it finds out.
fn png(bytes: &[u8]) -> bool {
    let Some(mut rest) = bytes.strip_prefix(b"\x89PNG\r\n\x1a\n") else { return false };
    let (mut first, mut image) = (true, false);
    while let Some((head, after)) = rest.split_first_chunk::<8>() {
        let length = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        // A chunk's data is followed by its four check bytes.
        let Some((data, next)) = after.split_at_checked(length).and_then(|(data, next)| Some((data, next.get(4..)?)))
        else {
            return false;
        };
        match &head[4..] {
            b"IHDR" if first && png_header(data) => {}
            b"IDAT" if !first => image |= !data.is_empty(),
            b"IEND" => return image && data.is_empty() && next.is_empty(),
            kind if first || kind == b"IHDR" => return false,
            _ => {}
        }
        (first, rest) = (false, next);
    }
    false
}

fn png_header(data: &[u8]) -> bool {
    let &[a, b, c, d, e, f, g, h, depth, colour, 0, 0, 0 | 1] = data else { return false };
    let side = |side: [u8; 4]| (1..1 << 31).contains(&u32::from_be_bytes(side));
    let colours = matches!((colour, depth), (0, 1 | 2 | 4 | 8 | 16) | (3, 1 | 2 | 4 | 8) | (2 | 4 | 6, 8 | 16));
    side([a, b, c, d]) && side([e, f, g, h]) && colours
}

/// Resolve the enclosing directory once. Never follow a final link or allow an alternate stream.
fn destination(path: &Path) -> io::Result<PathBuf> {
    let leaf = path.file_name().and_then(|s| s.to_str()).ok_or_else(denied)?;
    if leaf.contains(':') || leaf.ends_with([' ', '.']) {
        return Err(denied());
    }
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")).canonicalize()?;
    refuse_unfinished(&parent)?;
    for dir in parent.ancestors() {
        if session_storage(dir)? {
            return Err(denied());
        }
    }
    let target = parent.join(leaf);
    match target.symlink_metadata() {
        Ok(m) if !m.is_file() || target.canonicalize()? != target => return Err(denied()),
        Ok(_) => (),
        Err(e) if e.kind() == io::ErrorKind::NotFound => (),
        Err(e) => return Err(e),
    }
    Ok(target)
}

/// The native bridge supplies its handle check here. A read checks the handle it consumes.
pub type CheckFile = fn(&File) -> io::Result<()>;
fn regular(file: &File) -> io::Result<()> {
    let meta = file.metadata()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.nlink() != 1 {
            return Err(denied());
        }
    }
    if meta.is_file() {
        Ok(())
    } else {
        Err(denied())
    }
}

#[derive(Clone, Debug)]
struct Destination {
    target: PathBuf,
    created: Option<std::time::SystemTime>,
    check: CheckFile,
    // A native directory handle can prevent the directory moving during the grant.
    _guard: Option<Arc<File>>,
}

impl Destination {
    fn validate(&self) -> io::Result<()> {
        let parent = self.target.parent().ok_or_else(denied)?;
        if destination(&self.target)? != self.target || parent.metadata()?.created().ok() != self.created {
            return Err(denied());
        }
        if self.target.try_exists()? {
            let file = File::open(&self.target)?;
            regular(&file)?;
            (self.check)(&file)?;
        }
        Ok(())
    }
}

pub(super) struct Staged {
    temp: PathBuf,
    destination: Destination,
}

impl Staged {
    pub(super) fn publish(self, made: &mut Made) -> Result<(), Error> {
        let to = &self.destination.target;
        let copy = |made: &mut Made| match there(to)? {
            true => made.copy(to, File::open(to)?).map(Some),
            false => Ok(None),
        };
        self.destination
            .validate()
            .and_then(|()| copy(made))
            .and_then(|copy| made.replace(&self.temp, to, copy))
            .map_err(|e| Error::new(code::NOT_GRANTED, format!("the granted file was not replaced: {e}")))
    }
}

pub(super) fn checkpoint(cancel: &Cancel) -> Result<(), Error> {
    if cancel.is_cancelled() {
        Err(Error::new(code::BY_USER, "research job stopped"))
    } else {
        Ok(())
    }
}

/// Reads `file` to its end. A claim's picture is read to one byte more than it may have: a larger one is then known, and
/// nobody holds the rest of it.
fn capture(file: File, picture: bool, cancel: &Cancel) -> io::Result<Held> {
    let mut file = file.take(if picture { PICTURE_BYTES as u64 + 1 } else { u64::MAX });
    let mut bytes = Vec::new();
    let mut hash = c600_digest::Sha256::new();
    let mut buf = vec![0; 64 * 1024];
    loop {
        if cancel.is_cancelled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&buf[..n]);
        hash.update(&buf[..n]);
    }
    Ok(Held { sha256: c600_digest::hex(&hash.finish()), bytes })
}

static GENERATION: AtomicU64 = AtomicU64::new(1);

use c600_command::{code, Error};
use c600_session::persist::codec::Json;

/// A file granted for reading: its bytes as the grant captured them, with their SHA-256.
#[derive(Clone, Debug)]
struct Held {
    sha256: String,
    bytes: Vec<u8>,
}

/// The files granted to the research host. A name is the file's name in the archive it belongs to, as the corpus
/// manifest and the claim bindings name it (a repository-relative path for the restoration corpus); the grant maps it
/// to a file on disk.
#[derive(Clone, Debug, Default)]
pub struct Grant {
    reads: BTreeMap<String, Held>,
    writes: BTreeMap<String, Destination>,
    generation: u64,
}

impl Grant {
    pub fn new() -> Grant {
        Grant::default()
    }

    /// Grants the file at `path` for reading under `name`. Its bytes are read once, here: a later change on disk is
    /// not seen until the file is granted again.
    pub fn read(self, name: &str, path: &Path) -> std::io::Result<Grant> {
        self.read_checked(name, path, &Cancel::new(), regular)
    }
    pub(super) fn generation(&self) -> u64 {
        self.generation
    }

    pub fn read_checked(mut self, name: &str, path: &Path, cancel: &Cancel, check: CheckFile) -> io::Result<Grant> {
        let path = destination(path)?;
        let file = File::open(&path)?;
        regular(&file)?;
        check(&file)?;
        if destination(&path)? != path {
            return Err(denied());
        }
        self.reads.insert(name.to_owned(), capture(file, name.starts_with(PICTURE), cancel)?);
        self.generation = GENERATION.fetch_add(1, Ordering::Relaxed);
        Ok(self)
    }

    /// Grants only an admissible destination. A failed replacement revokes the old name.
    pub fn write(mut self, name: &str, path: &Path) -> Grant {
        self.writes.remove(name);
        self.generation = GENERATION.fetch_add(1, Ordering::Relaxed);
        if let Ok(grant) = Grant::new().write_checked(name, path, regular, |_| Ok(None)) {
            self.add(grant);
        }
        self
    }

    pub fn write_checked(
        mut self,
        name: &str,
        path: &Path,
        check: CheckFile,
        guard: fn(&Path) -> io::Result<Option<File>>,
    ) -> io::Result<Grant> {
        let target = destination(path)?;
        let parent = target.parent().ok_or_else(denied)?;
        let hold = guard(parent)?.map(Arc::new);
        let created = parent.metadata()?.created().ok();
        let dest = Destination { target, created, check, _guard: hold };
        dest.validate()?;
        self.writes.insert(name.to_owned(), dest);
        self.generation = GENERATION.fetch_add(1, Ordering::Relaxed);
        Ok(self)
    }

    /// Adds the files of `granted` to the grant of a host that is open ([`Host::grant_mut`](super::Host::grant_mut)); a
    /// file granted again under its name replaces the earlier one.
    pub fn add(&mut self, granted: Grant) {
        self.reads.extend(granted.reads);
        self.writes.extend(granted.writes);
        self.generation = GENERATION.fetch_add(1, Ordering::Relaxed);
    }

    /// The bytes of the file granted for reading under `name`.
    pub fn bytes(&self, name: &str) -> Result<&[u8], Error> {
        self.reads.get(name).map(|held| held.bytes.as_slice()).ok_or_else(|| {
            Error::new(code::NOT_GRANTED, format!("`{name}` is not a file granted to the research host for reading"))
        })
    }

    /// The SHA-256 of the file granted for reading under `name`.
    pub fn digest(&self, name: &str) -> Option<&str> {
        self.reads.get(name).map(|held| held.sha256.as_str())
    }

    /// Whether a file with this SHA-256 is granted for reading whose own name, without its folders, is `file`.
    pub(super) fn has(&self, file: &str, sha256: &str) -> bool {
        self.reads.iter().any(|(name, held)| name.rsplit('/').next() == Some(file) && held.sha256 == sha256)
    }

    /// Whether a file is granted for reading as the picture `sha256` of a claim.
    pub(super) fn has_picture(&self, sha256: &str) -> bool {
        self.digest(&format!("{PICTURE}{sha256}")).is_some()
    }

    /// The bytes of the picture `sha256` of a claim. What is granted under its name must be that picture: a PNG with this
    /// digest, no larger than a picture may be.
    pub(super) fn picture(&self, sha256: &str) -> Result<&[u8], Error> {
        let name = format!("{PICTURE}{sha256}");
        let bytes = self.bytes(&name)?;
        if bytes.len() > PICTURE_BYTES {
            let detail = format!("`{name}` has more than {PICTURE_BYTES} bytes, the most of a claim's picture");
            return Err(Error::new(c600_archive::SIZE_LIMIT, detail));
        }
        if self.digest(&name) != Some(sha256) {
            let detail = format!("the file granted as `{name}` has another digest than its name says");
            return Err(Error::new(c600_archive::DIGEST_MISMATCH, detail));
        }
        if !png(bytes) {
            return Err(Error::new(code::ARGUMENT_FORM, format!("the file granted as `{name}` is no whole PNG")));
        }
        Ok(bytes)
    }

    /// The names that the file granted under `name` lists, when it is a corpus manifest: the names that the members of
    /// its import are granted under.
    pub fn lists(&self, name: &str) -> Option<Vec<String>> {
        c600_archive::import::listed_names(&self.reads.get(name)?.bytes)
    }

    /// The bytes of a granted file with this SHA-256, if the grant holds one.
    pub fn by_digest(&self, sha256: &str) -> Option<&[u8]> {
        self.reads.values().find(|held| held.sha256 == sha256).map(|held| held.bytes.as_slice())
    }

    /// Whether `name` is granted for writing.
    pub fn writable(&self, name: &str) -> Result<(), Error> {
        if self.writes.get(name).is_some_and(|d| d.validate().is_ok()) {
            Ok(())
        } else {
            Err(Error::new(
                code::NOT_GRANTED,
                format!("`{name}` is not a file granted to the research host for writing"),
            ))
        }
    }

    /// Staging is reversible. Only finish may publish the sibling by an in-place rename.
    pub(super) fn stage(&self, name: &str, bytes: &[u8], cancel: &Cancel, made: &mut Made) -> Result<Staged, Error> {
        self.writable(name)?;
        let destination = self.writes[name].clone();
        let temp = destination.target.with_file_name(format!(".m6-export-{:x}.partial", token()));
        let failed = |e| Error::new(code::NOT_GRANTED, format!("the granted file was not staged: {e}"));
        made.stage(&temp, bytes, cancel, failed)?;
        Ok(Staged { temp, destination })
    }

    /// The grant as research data: each read's name and digest, and each write's name (never a path).
    pub fn json(&self) -> Json {
        let reads = self.reads.iter().map(|(name, held)| (name.clone(), Json::text(&held.sha256))).collect();
        let writes = self.writes.keys().map(|name| Json::text(name)).collect();
        Json::object([
            ("reads", Json::Object(reads)),
            ("writes", Json::List(writes)),
            ("generation", Json::Int(self.generation as i64)),
        ])
    }
}

/// What a research session keeps in its own folder beside its journal, so that a reopen finds its evidence again: the
/// bytes of every published import and of every check's certificate and inputs, by SHA-256, the list of the imports,
/// and the pictures of the solver's own claims. Every byte read back is checked against its digest; bytes that are gone
/// or changed are never used. A saved file that is there but damaged, or that does not read, is never replaced: a job
/// that needs its place is refused.
///
/// | File | What it holds |
/// | --- | --- |
/// | `files/<sha256>` | The bytes with that SHA-256, whole. |
/// | `imports.json` | FP.5 JSON: `{format, imports}`, each import `{manifest, members}` with a name and a SHA-256 per file, in the order they were published. |
/// | `published.json` | Independent published list. A mismatch disables replacement until recovery. |
/// | `occurrences/<sha256>` | Ordered occurrences of a run, selected by its journal wrapper. |
/// | `pictures/<sha256>.png` | A picture that a claim's record names by this digest. No claim's edit removes one. |
///
/// Each file is written and synced under a temporary name and named only when its job is published. The name of a
/// saved file is a hard link, which never replaces anything: a file that has the name by then is read at that moment,
/// and used as it is when it is whole. Every name is durable before an index or the journal refers to it. A session has
/// both indexes from its start ([`saved::first`]), so one that is missing always means a loss, and nothing completes it.
/// While the indexes are replaced their earlier bytes stay beside them, so a crash between the two leaves both
/// generations for recovery. A job that does not succeed takes every name back ([`Made`]).
pub(super) mod saved {
    use super::{barrier, capture, checkpoint, token, Cancel, File, Made};
    use std::collections::BTreeSet;
    use std::io::{self, ErrorKind};
    use std::path::{Path, PathBuf};

    use c600_archive::import::{GrantedFile, GrantedFiles};
    use c600_command::{code, Error};
    use c600_session::persist::codec::{canonical, read_canonical, Json};

    use super::super::wire::{list, object};

    /// The format of `imports.json` (draft).
    const FORMAT: &str = "c600-research-imports-draft-1";
    const IMPORTS: &str = "imports.json";

    const PICTURES: &str = "pictures";

    /// The name of the saved file `sha256` in its `folder`.
    fn leaf(folder: &str, sha256: &str) -> String {
        if folder == PICTURES {
            format!("{sha256}.png")
        } else {
            sha256.to_owned()
        }
    }

    /// A research session's saved files.
    pub(crate) struct Saved {
        folder: PathBuf,
        writable: bool,
        cancel: Cancel,
        /// The listed imports, those that did not restore among them: their bytes may come back.
        imports: Vec<Json>,
    }

    /// The files of one job: what it made so far, and the saved files that it needs.
    #[derive(Default)]
    pub(crate) struct Parts {
        pub(crate) made: Made,
        members: Vec<Member>,
    }

    /// A saved file that a job needs.
    struct Member {
        folder: &'static str,
        sha256: String,
        /// The temporary file of a new one; none for one that was there, whole.
        new: Option<PathBuf>,
    }

    fn unsaved(e: io::Error) -> Error {
        Error::new(c600_session::code::DISK_FULL, format!("research data was not saved: {e}"))
    }

    /// The refusal of a job that needs the place of a saved file which is there and not whole, or is gone.
    fn unusable(folder: &str, sha256: &str, why: impl std::fmt::Display) -> Error {
        let what =
            format!("the saved file `{folder}/{}` is damaged, gone or does not read ({why})", leaf(folder, sha256));
        let rest = "it stays as it is and nothing was saved; move a damaged one away to save it anew";
        Error::new(code::PERSISTENCE_FORMAT, format!("{what}; {rest}"))
    }

    /// Why a listed import was not restored: the names whose bytes are gone or changed, or the code of its refusal.
    pub(crate) struct Lost {
        pub(crate) code: &'static str,
        pub(crate) missing: Vec<String>,
    }

    /// A list entry of the granted files of an import.
    pub(crate) fn entry(files: &GrantedFiles, cancel: &Cancel) -> Result<Json, Error> {
        let file = |file: &GrantedFile| {
            checkpoint(cancel)?;
            let mut hash = c600_digest::Sha256::new();
            for block in file.bytes.chunks(65536) {
                checkpoint(cancel)?;
                hash.update(block);
            }
            Ok(object(vec![
                ("name", Json::text(&file.name)),
                ("sha256", Json::text(&c600_digest::hex(&hash.finish()))),
            ]))
        };
        let manifest = file(&files.manifest)?;
        let members = files.members.iter().map(file).collect::<Result<Vec<_>, Error>>()?;
        Ok(object(vec![("manifest", manifest), ("members", list(members))]))
    }

    const PUBLISHED: &str = "published.json";

    fn unread() -> Error {
        Error::new(code::PERSISTENCE_FORMAT, "the research import indexes are missing, damaged or inconsistent")
    }

    /// The indexes of no import, by their names in the research folder: a session has both from its start.
    pub fn first() -> [(&'static str, Vec<u8>); 2] {
        [IMPORTS, PUBLISHED].map(|name| (name, index(&[])))
    }

    fn index(imports: &[Json]) -> Vec<u8> {
        canonical(&object(vec![("format", Json::text(FORMAT)), ("imports", list(imports.iter().cloned()))]))
    }

    fn checked(value: &Json) -> bool {
        let file = |v: &Json| {
            matches!(v,Json::Object(m) if m.len()==2)
                && v.get("name").and_then(Json::as_text).is_some()
                && v.get("sha256").and_then(Json::as_text).is_some_and(valid_hash)
        };
        matches!(value,Json::Object(m) if m.len()==2)
            && value.get("manifest").is_some_and(file)
            && matches!(value.get("members"),Some(Json::List(items)) if items.iter().all(file))
    }

    fn valid_hash(sha: &str) -> bool {
        sha.len() == 64 && sha.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    }

    impl Saved {
        /// The two index copies as they are, `None` for one that is not there.
        fn copies(&self) -> Result<[Option<Vec<u8>>; 2], Error> {
            let copy = |name: &str| {
                let path = self.folder.join(name);
                match path.symlink_metadata() {
                    Ok(m) if m.is_file() => std::fs::read(path).map(Some).map_err(|_| unread()),
                    Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
                    _ => Err(unread()),
                }
            };
            Ok([copy(IMPORTS)?, copy(PUBLISHED)?])
        }

        // Keep two independent copies. A crash between renames leaves both generations
        // available for recovery. Never repair either copy by guessing which won.
        fn load(&self) -> Result<Vec<Json>, Error> {
            let [Some(a), Some(b)] = self.copies()? else { return Err(unread()) };
            if a != b {
                return Err(unread());
            }
            let value = read_canonical(&a).map_err(|_| unread())?;
            let Some(Json::List(imports)) = value.get("imports") else { return Err(unread()) };
            if index(imports) != a || !imports.iter().all(checked) {
                return Err(unread());
            }
            Ok(imports.clone())
        }

        pub(crate) fn open(folder: &Path, cancel: &Cancel) -> (Saved, Option<Error>) {
            let mut saved =
                Saved { folder: folder.to_owned(), imports: Vec::new(), writable: false, cancel: cancel.clone() };
            match saved.load() {
                Ok(imports) => {
                    saved.imports = imports;
                    saved.writable = true;
                    (saved, None)
                }
                Err(error) => (saved, Some(error)),
            }
        }

        pub(crate) fn set_stopper(&mut self, cancel: &Cancel) {
            self.cancel = cancel.clone();
        }

        pub(crate) fn imports(&self) -> &[Json] {
            &self.imports
        }

        /// Writes and syncs `bytes` in a temporary file.
        fn write(&self, made: &mut Made, bytes: &[u8]) -> Result<PathBuf, Error> {
            made.taken.folders(&self.folder).map_err(unsaved)?;
            let at = self.folder.join(format!(".{:x}.partial", token()));
            made.stage(&at, bytes, &self.cancel, unsaved)?;
            Ok(at)
        }

        /// Gives the new files their names, and makes the names of all durable. A file that has a new one's name by now
        /// is never replaced: it is read, as are those that were there before, and used only if it is whole.
        fn place(&self, parts: &mut Parts) -> Result<(), Error> {
            let mut folders = BTreeSet::new();
            for Member { folder, sha256, new } in std::mem::take(&mut parts.members) {
                let dir = self.folder.join(folder);
                let named = match new {
                    None => false,
                    Some(new) => {
                        parts.made.taken.folders(&dir).map_err(unsaved)?;
                        match parts.made.take(&new, &dir.join(leaf(folder, &sha256))) {
                            Err(e) if e.kind() == ErrorKind::AlreadyExists => false,
                            named => named.map(|()| true).map_err(unsaved)?,
                        }
                    }
                };
                if !named && !self.holds(folder, &sha256)? {
                    return Err(unusable(folder, &sha256, "it was there before"));
                }
                folders.insert(dir);
            }
            folders.iter().try_for_each(|folder| barrier(folder)).map_err(unsaved)
        }

        /// Adds `bytes` to `parts` as `folder`'s file of their SHA-256, which may be there already.
        fn stage(&self, parts: &mut Parts, folder: &'static str, bytes: &[u8]) -> Result<String, Error> {
            let mut hash = c600_digest::Sha256::new();
            for block in bytes.chunks(65536) {
                checkpoint(&self.cancel)?;
                hash.update(block);
            }
            let sha256 = c600_digest::hex(&hash.finish());
            if parts.members.iter().all(|member| member.folder != folder || member.sha256 != sha256) {
                let there = self.holds(folder, &sha256)?;
                let new = if there { None } else { Some(self.write(&mut parts.made, bytes)?) };
                parts.members.push(Member { folder, sha256: sha256.clone(), new });
            }
            Ok(sha256)
        }

        /// Prepares `bytes`, an input to keep.
        pub(crate) fn input(&self, parts: &mut Parts, bytes: &[u8]) -> Result<(), Error> {
            self.stage(parts, "files", bytes).map(drop)
        }

        /// Prepares `bytes`, a claim's picture.
        pub(crate) fn picture(&self, parts: &mut Parts, bytes: &[u8]) -> Result<(), Error> {
            self.stage(parts, PICTURES, bytes).map(drop)
        }

        /// Adds the picture `sha256`, which another claim has, to what the job needs: whether it is there.
        pub(crate) fn known_picture(&self, parts: &mut Parts, sha256: &str) -> Result<bool, Error> {
            let there = self.holds(PICTURES, sha256)?;
            if there && parts.members.iter().all(|member| member.folder != PICTURES || member.sha256 != sha256) {
                parts.members.push(Member { folder: PICTURES, sha256: sha256.to_owned(), new: None });
            }
            Ok(there)
        }

        /// Whether the picture `sha256` is there, whole and unchanged, or none when something else has its place.
        pub(crate) fn has_picture(&self, sha256: &str) -> Option<bool> {
            self.whole(PICTURES, sha256).ok().map(|bytes| bytes.is_some())
        }

        /// Gives the prepared files their names, and lists `import`, whose bytes are among them, as the newest one. The
        /// caller says with [`Saved::keep`] that the job succeeded; until then all of it can be taken back.
        pub(crate) fn publish(&self, parts: &mut Parts, import: Option<&Json>) -> Result<(), Error> {
            if import.is_some() && (!self.writable || self.load()? != self.imports) {
                return Err(unread());
            }
            self.place(parts)?;
            import.map_or(Ok(()), |entry| self.list(&mut parts.made, &self.with(entry)))
        }

        pub(crate) fn keep(&mut self, parts: &mut Parts, import: Option<&Json>) {
            parts.made.keep();
            if let Some(entry) = import {
                self.imports = self.with(entry);
            }
        }

        /// The listed imports with `entry` as the newest one, which replaces an earlier one that is the same.
        fn with(&self, entry: &Json) -> Vec<Json> {
            self.imports.iter().filter(|listed| *listed != entry).chain([entry]).cloned().collect()
        }

        /// Makes both index copies list `imports`. They are read once more: only the indexes that this session knows
        /// are replaced, once both new ones and the copies of the earlier ones are durable.
        fn list(&self, made: &mut Made, imports: &[Json]) -> Result<(), Error> {
            let (known, listed) = (index(&self.imports), index(imports));
            let mut ready = Vec::new();
            for (name, held) in [IMPORTS, PUBLISHED].into_iter().zip(self.copies()?) {
                let at = self.folder.join(name);
                match held {
                    Some(held) if held == listed => {}
                    Some(held) if held == known => {
                        let copy = made.copy(&at, held.as_slice()).map_err(unsaved)?;
                        ready.push((self.write(made, &listed)?, at, copy));
                    }
                    _ => return Err(unread()),
                }
            }
            barrier(&self.folder).map_err(unsaved)?;
            for (new, at, copy) in ready {
                made.replace(&new, &at, Some(copy)).map_err(unsaved)?;
            }
            barrier(&self.folder).map_err(unsaved)
        }

        /// Whether a saved file is there, whole. One that is there and not whole stays as it is: the job is refused.
        fn holds(&self, folder: &str, sha256: &str) -> Result<bool, Error> {
            self.whole(folder, sha256).map(|bytes| bytes.is_some()).or_else(|e| {
                checkpoint(&self.cancel)?;
                Err(unusable(folder, sha256, e))
            })
        }

        /// The bytes of a saved file, none when it is not there. One whose bytes are not the ones its name states is an
        /// error, as one that does not read and what is no plain file.
        fn whole(&self, folder: &str, sha256: &str) -> io::Result<Option<Vec<u8>>> {
            if !valid_hash(sha256) {
                return Err(ErrorKind::InvalidInput.into());
            }
            let at = self.folder.join(folder).join(leaf(folder, sha256));
            let file = match at.symlink_metadata().and_then(|meta| match meta.is_file() {
                true => File::open(&at),
                false => Err(io::Error::new(ErrorKind::InvalidData, "it is no plain file")),
            }) {
                Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
                file => file?,
            };
            let held = capture(file, folder == PICTURES, &self.cancel)?;
            if held.sha256 != sha256 {
                return Err(io::Error::new(ErrorKind::InvalidData, "its bytes changed"));
            }
            Ok(Some(held.bytes))
        }

        /// The bytes of a kept input, whole and unchanged.
        pub(crate) fn bytes(&self, sha256: &str) -> Option<Vec<u8>> {
            self.whole("files", sha256).ok()?
        }

        /// Prepares a run's list of occurrences. Only a journal wrapper that names it publishes it.
        pub(crate) fn occurrences(&self, parts: &mut Parts, entries: &Json) -> Result<String, Error> {
            self.stage(parts, "occurrences", &canonical(entries))
        }

        pub(crate) fn history(&self, sha: &str) -> Option<Vec<Json>> {
            let Json::List(entries) = read_canonical(&self.whole("occurrences", sha).ok()??).ok()? else { return None };
            Some(entries)
        }

        /// The files of the listed import `entry`, whole and unchanged.
        pub(crate) fn files(&self, entry: &Json) -> Result<GrantedFiles, Lost> {
            let malformed = || Lost { code: code::PERSISTENCE_FORMAT, missing: Vec::new() };
            let mut missing = Vec::new();
            let mut file = |value: &Json| {
                if self.cancel.is_cancelled() {
                    return Err(Lost { code: code::BY_USER, missing: Vec::new() });
                }
                let text = |key: &str| value.get(key).and_then(Json::as_text).map(str::to_owned);
                let (Some(name), Some(sha256)) = (text("name"), text("sha256")) else { return Err(malformed()) };
                let bytes = self.bytes(&sha256).unwrap_or_else(|| {
                    missing.push(name.clone());
                    Vec::new()
                });
                Ok(GrantedFile { name, bytes })
            };
            let manifest = file(entry.get("manifest").ok_or_else(malformed)?)?;
            let Some(Json::List(members)) = entry.get("members") else { return Err(malformed()) };
            let members = members.iter().map(&mut file).collect::<Result<Vec<_>, _>>()?;
            if missing.is_empty() {
                Ok(GrantedFiles { manifest, members })
            } else {
                Err(Lost { code: c600_session::persist::run::codes::INPUT_MISSING, missing })
            }
        }
    }
}
