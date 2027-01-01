//! The files of a backup, as the store reads and writes them ([`BackupDisk`]): the store's own way ([`Fs`]) with three
//! things more. It remembers why the system refused a step, which the store's errors do not keep. A copy asks before it
//! makes its first file, and right before it gives it the backup's name, whether the file that has the name may go. And a
//! reading that somebody waits for can be left alone with a drive that does not answer any more.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use c600_command::Error;
use c600_platform::legacy::{entry_metadata, EntryMetadata};
use c600_session::persist::backup::{BackupDisk, Folder, Fs, Stream};

use super::{held, Unfit, Why};
use crate::research;
use crate::services::PLACES;

/// A step of a copy, a look or a way back in a backup's folder, for a test that holds it there or makes it fail ([`watch`]).
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// Before the first look at a folder that the solver named, for a backup or for a solve that comes back. The watch is
    /// found by the name that they gave.
    Folder,
    /// Before the copy looks at the file that has the backup's name.
    Look,
    Open,
    Read,
    Create,
    Write,
    Sync,
    /// Before the last look at the file that has the name, and the renaming.
    Replace,
    Remove,
    Barrier,
    /// The store's own look whether the folder is still the one that was chosen. No test is asked here.
    Place,
}

/// What a test does at each [`Act`].
#[doc(hidden)]
pub type Watch = Arc<dyn Fn(Act, &Path) -> io::Result<()> + Send + Sync>;

static WATCHES: Mutex<BTreeMap<PathBuf, Watch>> = Mutex::new(BTreeMap::new());

/// Test hook: `watch` sees each step of what begins in `folder` from now on, on its thread, and can fail it. The folder is
/// spelled as the system resolves it.
#[doc(hidden)]
pub fn watch(folder: &Path, watch: Option<Watch>) {
    match watch {
        Some(watch) => held(&WATCHES).insert(folder.to_owned(), watch),
        None => held(&WATCHES).remove(folder),
    };
}

/// The watch of a file's folder.
fn watched(file: &Path) -> Option<Watch> {
    held(&WATCHES).get(file.parent()?).cloned()
}

/// Tells the watch of `folder` that it is looked at for the first time.
pub(crate) fn reaches(folder: &Path) -> io::Result<()> {
    let watch = held(&WATCHES).get(folder).cloned();
    watch.map_or(Ok(()), |watch| watch(Act::Folder, folder))
}

/// What the carrier saw, for the words of a refusal.
#[derive(Default)]
pub(super) struct Seen {
    /// The last step that the system refused, and why.
    pub(super) refused: Mutex<Option<(Act, io::Error)>>,
    /// The file that is written, until it has the backup's name.
    pub(super) temporary: Mutex<Option<PathBuf>>,
    pub(super) bytes: AtomicU64,
    /// Whether an earlier backup has the name that the copy gets last.
    pub(super) replaced: AtomicBool,
}

impl Seen {
    fn note<T>(&self, act: Act, done: io::Result<T>) -> io::Result<T> {
        if let Err(e) = &done {
            if !matches!(e.kind(), ErrorKind::Interrupted | ErrorKind::AlreadyExists) {
                let kept = e
                    .raw_os_error()
                    .map_or_else(|| io::Error::new(e.kind(), e.to_string()), io::Error::from_raw_os_error);
                *held(&self.refused) = Some((act, kept));
            }
        }
        done
    }

    pub(super) fn take_refused(&self) -> Option<(Act, io::Error)> {
        held(&self.refused).take()
    }

    /// The name of the copy's own file, if it is still there.
    pub(super) fn left(&self) -> Option<String> {
        let file = held(&self.temporary).clone().filter(|file| entry_metadata(file).is_ok())?;
        Some(file.file_name()?.to_string_lossy().into_owned())
    }
}

/// The steps of one file.
#[derive(Clone)]
struct Told {
    watch: Option<Watch>,
    seen: Arc<Seen>,
    at: PathBuf,
}

impl Told {
    fn step<T>(&self, act: Act, step: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
        let may = self.watch.as_ref().map_or(Ok(()), |watch| watch(act, &self.at));
        self.seen.note(act, may.and_then(|()| step()))
    }

    fn at(&self, path: &Path) -> Told {
        Told { at: path.to_owned(), ..self.clone() }
    }
}

struct Carried {
    file: Box<dyn Stream>,
    told: Told,
}

impl Read for Carried {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.told.step(Act::Read, || self.file.read(buf))
    }
}

impl Write for Carried {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.told.step(Act::Write, || self.file.write(buf))
    }
    fn flush(&mut self) -> io::Result<()> {
        self.told.step(Act::Write, || self.file.flush())
    }
}

impl Seek for Carried {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.told.seen.note(Act::Read, self.file.seek(to))
    }
}

impl Stream for Carried {
    fn sync(&self) -> io::Result<()> {
        self.told.step(Act::Sync, || self.file.sync())
    }
}

/// One open file for all who read the same backup: what is told of it is what was verified, whatever gets its name
/// meanwhile.
#[derive(Clone)]
pub(super) struct Shared {
    file: Rc<RefCell<Box<dyn Stream>>>,
    seen: Rc<Seen>,
}

impl Shared {
    fn new(file: Box<dyn Stream>) -> Shared {
        Shared { file: Rc::new(RefCell::new(file)), seen: Rc::default() }
    }

    /// Why the system did not let the backup be read, if it did not.
    pub(super) fn take_refused(&self) -> Option<io::Error> {
        self.seen.take_refused().map(|(_, e)| e)
    }
}

impl Read for Shared {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.seen.note(Act::Read, self.file.borrow_mut().read(buf))
    }
}

impl Write for Shared {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(ErrorKind::Unsupported.into())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Seek for Shared {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.seen.note(Act::Read, self.file.borrow_mut().seek(to))
    }
}

impl Stream for Shared {
    fn sync(&self) -> io::Result<()> {
        Ok(())
    }
}

/// Whether the file at a path may give its name to the new backup.
type Guard<'a> = &'a dyn Fn(&Path) -> Result<(), Error>;

enum Work<'a> {
    Copy {
        /// The backup's place, which its admission holds.
        place: RefCell<Option<Box<dyn Folder>>>,
        file: &'a Path,
        may_go: Guard<'a>,
        /// The file that had the name when the guard looked.
        stood: RefCell<Option<EntryMetadata>>,
        refusal: RefCell<Option<Error>>,
    },
    Read(Shared),
}

pub(super) struct Carrier<'a> {
    fs: Fs,
    told: Told,
    work: Work<'a>,
}

/// The folder of a copy, which remembers that it is not the one any more that was chosen.
struct Placed {
    folder: Box<dyn Folder>,
    seen: Arc<Seen>,
}

impl Folder for Placed {
    fn path(&self) -> &Path {
        self.folder.path()
    }
    fn check(&self) -> io::Result<()> {
        self.seen.note(Act::Place, self.folder.check())
    }
    fn naming(&self, publish: &mut dyn FnMut() -> Result<(), Error>) -> Result<(), Error> {
        self.folder.naming(publish)
    }
}

/// The entry at `file`, if there is one.
fn entry(file: &Path) -> io::Result<Option<EntryMetadata>> {
    match entry_metadata(file) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        entry => entry.map(Some),
    }
}

/// Whether `now` is the file that was looked at as `then`, with the contents of that time. Its marks do not count: a
/// synchronising program changes them when it fetches a file or sends one off.
fn same(now: Option<&EntryMetadata>, then: Option<&EntryMetadata>) -> bool {
    let unmarked = |entry: &EntryMetadata| EntryMetadata { attributes: None, changed: None, ..*entry };
    now.map(unmarked) == then.map(unmarked)
}

fn plain_files() -> Fs {
    Fs::new(PLACES.clone(), research::SOLVE.single)
}

/// Takes the place of the backup `file` in the table that every save and export of the program uses.
pub(super) fn reserve(file: &Path) -> Result<Box<dyn Folder>, Error> {
    plain_files().reserve(file)
}

/// Whether a file has one name only.
pub(super) fn one_name(file: &File) -> bool {
    (research::SOLVE.single)(file).is_ok()
}

/// Finds the backup in `folder` and opens it for reading: its path and the file. The folder may lie behind a link, as the
/// solver chose it. In it nothing leads elsewhere.
pub(super) fn open(folder: &Path) -> Result<(PathBuf, Shared), Unfit> {
    let folder = folder.canonicalize().map_err(|_| Why::Folder)?;
    let file = folder.join(super::FILE);
    let told = Told { watch: watched(&file), seen: Arc::default(), at: file.clone() };
    let unread = |e: io::Error| Unfit::unread(&e);
    match told.step(Act::Open, || entry(&file)).map_err(unread)? {
        Some(entry) if entry.link => return Err(Why::Link.into()),
        Some(entry) if !entry.regular => return Err(Why::Other.into()),
        Some(_) => {}
        None => {
            let names = folder.read_dir().map_err(|_| Why::Folder)?;
            let begun = |name: io::Result<std::fs::DirEntry>| name.is_ok_and(|name| temporary(&name.file_name()));
            return Err(if { names }.any(begun) { Why::Unfinished } else { Why::Missing }.into());
        }
    }
    if !one_name(&File::open(&file).map_err(unread)?) {
        return Err(Why::Link.into());
    }
    let opened = plain_files().open(&file).map_err(unread)?;
    Ok((file, Shared::new(Box::new(Carried { file: opened, told }))))
}

/// Whether the store gives a file this name until it has its own.
fn temporary(name: &std::ffi::OsStr) -> bool {
    let number = name.to_str().and_then(|name| name.strip_prefix("c600-")?.strip_suffix(".tmp"));
    number.is_some_and(|n| n.len() == 16 && n.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
}

impl<'a> Carrier<'a> {
    /// For the copy that gets the name `file` in `place`, as long as `may_go` lets what has it go.
    pub(super) fn copy(place: Box<dyn Folder>, file: &'a Path, may_go: Guard<'a>) -> Carrier<'a> {
        let (stood, refusal, place) = (RefCell::default(), RefCell::default(), RefCell::new(Some(place)));
        Carrier::of(file, Work::Copy { place, file, may_go, stood, refusal })
    }

    /// For what reads the backup `file`, which is open as `shared`.
    pub(super) fn read(file: &Path, shared: Shared) -> Carrier<'a> {
        Carrier::of(file, Work::Read(shared))
    }

    fn of(file: &Path, work: Work<'a>) -> Carrier<'a> {
        let told = Told { watch: watched(file), seen: Arc::default(), at: file.to_owned() };
        Carrier { fs: plain_files(), told, work }
    }

    pub(super) fn seen(&self) -> &Seen {
        &self.told.seen
    }

    /// Why the copy does not get its name, where that is not for the system to say.
    pub(super) fn refusal(&self) -> Option<Error> {
        match &self.work {
            Work::Copy { refusal, .. } => refusal.take(),
            Work::Read(_) => None,
        }
    }
}

impl BackupDisk for Carrier<'_> {
    fn single(&self) -> fn(&File) -> io::Result<()> {
        self.fs.single()
    }

    fn hold(&self, path: &Path, empty: bool) -> io::Result<Box<dyn Folder>> {
        self.fs.hold(path, empty)
    }

    fn reserve(&self, path: &Path) -> Result<Box<dyn Folder>, Error> {
        let held = match &self.work {
            Work::Copy { place, .. } => place.take(),
            Work::Read(_) => None,
        };
        let folder = held.map_or_else(|| self.fs.reserve(path), Ok)?;
        Ok(Box::new(Placed { folder, seen: self.told.seen.clone() }))
    }

    fn open(&self, path: &Path) -> io::Result<Box<dyn Stream>> {
        if let Work::Read(shared) = &self.work {
            return Ok(Box::new(shared.clone()));
        }
        let told = self.told.at(path);
        let file = told.step(Act::Open, || self.fs.open(path))?;
        Ok(Box::new(Carried { file, told }))
    }

    /// The copy's own file. What has the backup's name is looked at first: nothing is written for a copy that may not have it.
    fn create(&self, path: &Path) -> io::Result<Box<dyn Stream>> {
        let Work::Copy { file, may_go, stood, refusal, .. } = &self.work else { return self.fs.create(path) };
        let looked = self.told.step(Act::Look, || entry(file))?;
        if looked.is_some() {
            if let Err(why) = may_go(file) {
                refusal.replace(Some(why));
                return Err(io::Error::other("the file that is there stays"));
            }
        }
        stood.replace(looked);
        let told = self.told.at(path);
        let file = told.step(Act::Create, || self.fs.create(path))?;
        *held(&self.told.seen.temporary) = Some(path.to_owned());
        Ok(Box::new(Carried { file, told }))
    }

    fn mkdir(&self, path: &Path) -> io::Result<()> {
        self.fs.mkdir(path)
    }

    fn remove(&self, path: &Path, directory: bool) -> io::Result<()> {
        if let (Work::Copy { .. }, Some(watch)) = (&self.work, &self.told.watch) {
            // Its failure is not noted: the refusal that led here is the one to tell.
            watch(Act::Remove, path)?;
        }
        self.fs.remove(path, directory)
    }

    /// Only the file that was looked at gives its name away. Between this look and the renaming another program could still
    /// put a file there; that needs a renaming which replaces nothing, and the store has none.
    fn replace(&self, temporary: &Path, destination: &Path) -> io::Result<()> {
        let Work::Copy { stood, refusal, .. } = &self.work else { return self.fs.replace(temporary, destination) };
        let seen = &self.told.seen;
        seen.replaced.store(stood.borrow().is_some(), Ordering::Relaxed);
        self.told.step(Act::Replace, || {
            if !same(entry(destination)?.as_ref(), stood.borrow().as_ref()) {
                refusal.replace(Some(super::changed()));
                return Err(io::Error::other("another file is there"));
            }
            seen.bytes.store(entry_metadata(temporary)?.size, Ordering::Relaxed);
            self.fs.replace(temporary, destination)
        })?;
        *held(&seen.temporary) = None;
        Ok(())
    }

    fn barrier(&self, path: &Path) -> io::Result<()> {
        match &self.work {
            Work::Copy { .. } => self.told.step(Act::Barrier, || self.fs.barrier(path)),
            Work::Read(_) => self.fs.barrier(path),
        }
    }
}

/// How often a reading that waits for its drive looks whether it was stopped.
const POLL: Duration = Duration::from_millis(20);
/// The least that is read ahead at a time.
const AHEAD: usize = 1 << 18;
/// And the most.
const PIECE: usize = 1 << 22;

/// A backup that a thread of its own reads: whoever waits for a piece goes on at a stop, and the thread ends by itself, once
/// its drive answers.
struct Patient {
    ask: Sender<(u64, usize)>,
    got: Receiver<io::Result<Vec<u8>>>,
    stop: Arc<AtomicBool>,
    size: u64,
    at: u64,
    /// What was read last, and where it begins.
    piece: (u64, Vec<u8>),
}

/// The next answer of the thread that reads, or an error once `stop` is set.
fn wait<T>(got: &Receiver<io::Result<T>>, stop: &AtomicBool) -> io::Result<T> {
    loop {
        // No `Interrupted`: whoever reads would ask again.
        if stop.load(Ordering::SeqCst) {
            return Err(io::Error::other("the reading of the backup was stopped"));
        }
        match got.recv_timeout(POLL) {
            Ok(answer) => return answer,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                return Err(io::Error::other("the thread that read the backup ended"));
            }
        }
    }
}

/// [`open`] for a caller who does not wait for the drive once `stop` is set.
pub(super) fn open_patiently(folder: &Path, stop: &Arc<AtomicBool>) -> Result<(PathBuf, Shared), Unfit> {
    let ((ask, asked), (opened, open_as), (give, got)) = (channel::<(u64, usize)>(), channel(), channel());
    let folder = folder.to_owned();
    let read = move || {
        let sized = |(path, mut file): (PathBuf, Shared)| match file.seek(SeekFrom::End(0)) {
            Ok(size) => Ok((path, file, size)),
            Err(e) => Err(Unfit::unread(&e)),
        };
        let mut file = match open(&folder).and_then(sized) {
            Ok((path, file, size)) => {
                let _ = opened.send(Ok(Ok((path, size))));
                file
            }
            Err(why) => return drop(opened.send(Ok(Err(why)))),
        };
        while let Ok((at, most)) = asked.recv() {
            let mut piece = Vec::new();
            let done =
                file.seek(SeekFrom::Start(at)).and_then(|_| (&mut file).take(most as u64).read_to_end(&mut piece));
            if give.send(done.map(|_| piece)).is_err() {
                return;
            }
        }
    };
    let begun = std::thread::Builder::new().name("c600-shell-backup-read".to_owned()).spawn(read);
    let (path, size) = begun.and_then(|_| wait(&open_as, stop)).map_err(|e| Unfit::unread(&e))??;
    let file = Patient { ask, got, stop: stop.clone(), size, at: 0, piece: (0, Vec::new()) };
    Ok((path, Shared::new(Box::new(file))))
}

impl Read for Patient {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let within = |(from, piece): &(u64, Vec<u8>), at: u64| (*from..from + piece.len() as u64).contains(&at);
        if buf.is_empty() || self.at >= self.size {
            return Ok(0);
        }
        if !within(&self.piece, self.at) {
            let ended = |_| io::Error::other("the thread that read the backup ended");
            self.ask.send((self.at, buf.len().clamp(AHEAD, PIECE))).map_err(ended)?;
            self.piece = (self.at, wait(&self.got, &self.stop)?);
            if self.piece.1.is_empty() {
                return Ok(0);
            }
        }
        let rest = &self.piece.1[(self.at - self.piece.0) as usize..];
        let count = rest.len().min(buf.len());
        buf[..count].copy_from_slice(&rest[..count]);
        self.at += count as u64;
        Ok(count)
    }
}

impl Seek for Patient {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let at = match to {
            SeekFrom::Start(at) => Some(at),
            SeekFrom::End(by) => self.size.checked_add_signed(by),
            SeekFrom::Current(by) => self.at.checked_add_signed(by),
        };
        self.at = at.ok_or(ErrorKind::InvalidInput)?;
        Ok(self.at)
    }
}

impl Write for Patient {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(ErrorKind::Unsupported.into())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Stream for Patient {
    fn sync(&self) -> io::Result<()> {
        Ok(())
    }
}
