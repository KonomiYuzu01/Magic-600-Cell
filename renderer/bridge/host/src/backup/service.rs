//! The document service of a session's layer with the backup of its solve ([`Documents::reserve_backup`]). Everything else
//! is the service's own.
//!
//! - The layer's handle takes the request on the window's thread, where it pins the moment of the solve. It takes no step in
//!   the solver's folder, which may lie on a drive that sleeps or on a share that is gone.
//! - The worker looks at the folder, takes the backup's place there, and writes. It has nothing but the reservation, so a copy
//!   that a slow drive holds keeps no more of the session than its journal's reader.

use std::fs::File;
use std::io::{BufReader, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use c600_command::code::{BY_USER, LANE_FULL, NOT_GRANTED};
use c600_command::customisation::KeysInForce;
use c600_command::documents::{
    Along, BackupEnd, CheckedFile, DocumentKind, Documents, ImportPlan, JobEnd, LogFormat, MacroExport,
    MacroImportPlan, MacroSnap, Made, Opened, Reserved, SolveMoment, TextsMoment,
};
use c600_command::{Certificate, Error};
use c600_kernel::json::{self, Value};
use c600_platform::legacy::{entry_metadata, EntryMetadata};
use c600_session::code::DISK_FULL;
use c600_session::command_store::HistoryReader;
use c600_session::documents::backup::Capture;
use c600_session::documents::{DocumentWorker, SharedDocuments};
use c600_session::persist::backup::{Folder, Phase, Progress, Publication};
use c600_session::persist::codec::Json;
use c600_session::persist::codes::SIZE;
use c600_session::JournalStore;

use super::book::{lost, of_documents, of_workspace, relation, Book, Not, Relation, Text};
use super::carrier::{self, Act, Carrier, Seen};
use super::{held, text, Course, Desk, Goes, Here, Why, FILE};
use crate::turns::Puzzle;

/// A document service that also backs the solve up. The worker's handle has no `front`.
struct Keeper<D> {
    docs: D,
    front: Option<Front>,
}

/// What the layer's handle has beside its documents.
struct Front {
    shared: SharedDocuments,
    desk: Desk,
    history: Arc<HistoryReader>,
}

/// Everything that a backup was admitted with. It is given back with the reservation.
struct Admitted {
    capture: Capture,
    history: Arc<HistoryReader>,
    here: Here,
    /// The folder as the solver named it.
    folder: PathBuf,
    /// Whether an earlier backup goes with the texts that only it has.
    replace: bool,
    course: Arc<Course>,
    moment: SolveMoment,
}

/// The folder that the solver chose, as it was then.
struct Chosen(PathBuf, Option<EntryMetadata>);

impl Chosen {
    fn of(folder: &Path) -> Chosen {
        Chosen(folder.to_owned(), entry_metadata(folder).ok())
    }

    /// Whether it is still that folder, or `None` when nothing is there.
    fn stands(&self) -> Option<bool> {
        let now = entry_metadata(&self.0).ok()?;
        Some(self.1.as_ref().is_none_or(|then| (then.id, then.created) == (now.id, now.created)))
    }
}

/// The two handles of the document service, for the layer and for its worker, whose jobs `end` ends.
pub(crate) fn keep(
    desk: &Desk,
    store: &JournalStore,
    documents: &SharedDocuments,
    end: &Arc<JobEnd>,
) -> (Box<dyn Documents>, Box<dyn Documents>) {
    let (shared, history) = (documents.clone(), Arc::new(store.history_reader()));
    let front = Front { shared, desk: desk.clone(), history };
    let worker: Keeper<DocumentWorker> = Keeper { docs: documents.worker(end.clone()), front: None };
    (Box::new(Keeper { docs: documents.clone(), front: Some(front) }), Box::new(worker))
}

fn refuse<T>(code: &'static str, why: impl Into<String>) -> Result<T, Error> {
    Err(Error::new(code, why.into()))
}

fn texts(capture: &Capture, here: &Here) -> TextsMoment {
    TextsMoment {
        journal: capture.journal(),
        workspace: Some(c600_digest::sha256_hex(&here.workspace)),
        documents: capture.generation(),
    }
}

impl Front {
    fn here(&self) -> Result<Here, Error> {
        match self.desk.solve() {
            Some(here) => Ok(here),
            None => refuse(NOT_GRANTED, "only a solve has a backup, and this session is a measured run"),
        }
    }

    /// The moment that a backup holds: the texts as they are now, with the workspace that was saved last.
    fn capture(&self) -> Result<Capture, Error> {
        let desk = self.desk.clone();
        self.shared.capture(move || desk.solve().map(|here| here.workspace))
    }

    /// Where the solver sent the backup that the row calls `destination`.
    fn chosen(&self, destination: &str) -> Result<Goes, Error> {
        let chosen = held(&self.desk.0).chosen.clone();
        match chosen.filter(|goes| destination.strip_prefix(goes.name.as_str()) == Some(&format!("/{FILE}"))) {
            Some(goes) => Ok(goes),
            None => refuse(NOT_GRANTED, "a backup goes into a folder that the solver chose for it"),
        }
    }
}

/// The place of a backup in `folder`, which nobody looked at before.
fn place(here: &Here, folder: &Path) -> Result<(PathBuf, Box<dyn Folder>), Error> {
    let folder = match carrier::reaches(folder).and_then(|()| folder.canonicalize()) {
        Ok(found) if found.is_dir() => found,
        _ => return refuse(super::FOLDER, "the folder is not there or does not open"),
    };
    let solve = here.folder.canonicalize().unwrap_or_else(|_| here.folder.clone());
    if folder.starts_with(solve) || folder.ancestors().any(session) {
        return refuse(super::FOLDER, "the folder belongs to a solve: choose a folder outside the solves");
    }
    let file = folder.join(FILE);
    match entry_metadata(&file) {
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return refuse(super::UNREADABLE, format!("the file {FILE} in the folder does not open: {e}")),
        Ok(entry) if entry.link => return refuse(super::LINK, linked()),
        Ok(entry) if !entry.regular => return refuse(super::OTHER_FILE, other()),
        Ok(_) => match File::open(&file) {
            Err(e) => return refuse(super::UNREADABLE, format!("the file {FILE} in the folder does not open: {e}")),
            Ok(file) if !carrier::one_name(&file) => return refuse(super::LINK, linked()),
            Ok(_) => {}
        },
    }
    let place = carrier::reserve(&file).map_err(|e| match e.code {
        LANE_FULL => Error::new(super::IN_USE, IN_USE),
        _ => Error::new(super::FOLDER, format!("the folder takes no backup: {}", e.detail)),
    })?;
    let file = place.path().join(FILE);
    Ok((file, place))
}

/// Whether `folder` is a session's. The one that nobody may read is none of this program's.
fn session(folder: &Path) -> bool {
    c600_session::admission::session_storage(folder).unwrap_or(false) && folder.join("journal").is_file()
}

/// How a refusal ends: the solver can count on what was there before.
const NOTHING: &str = "no backup was written";
const STOPPED: &str = "the backup was stopped, and none was written";
const IN_USE: &str = "another save, or a copy that was just stopped, still has this file: start again in a moment";

fn linked() -> String {
    format!(
        "this folder can not be used, because its file {FILE} is a link or has a second name: choose another folder"
    )
}

fn other() -> String {
    format!("the folder has another file with the name {FILE}: move it away or choose another folder")
}

/// How many texts a refusal names.
const NAMED: usize = 3;

fn only_there(names: &str) -> String {
    format!(
        "the backup in the folder has texts that the solve here has not ({names}): let it go with them, or choose another folder"
    )
}

impl<D: Documents> Documents for Keeper<D> {
    fn create(&mut self, kind: DocumentKind) -> Result<Value, Error> {
        self.docs.create(kind)
    }
    fn open(&mut self, file: &str) -> Result<Value, Error> {
        self.docs.open(file)
    }
    fn opened(&self) -> Vec<Opened> {
        self.docs.opened()
    }
    fn save(&mut self, document: &str) -> Result<Value, Error> {
        self.docs.save(document)
    }
    fn save_as(&mut self, document: &str, destination: &str) -> Result<Value, Error> {
        self.docs.save_as(document, destination)
    }
    fn compile(&mut self, document: &str) -> Result<Value, Error> {
        self.docs.compile(document)
    }
    fn close(&mut self, document: &str, discard: bool) -> Result<Value, Error> {
        self.docs.close(document, discard)
    }
    fn check(&mut self, file: &str) -> Result<Value, Error> {
        self.docs.check(file)
    }
    fn summary(&mut self, file: &str) -> Result<Value, Error> {
        self.docs.summary(file)
    }
    fn export(&mut self, format: LogFormat, destination: &str) -> Result<Value, Error> {
        self.docs.export(format, destination)
    }
    fn reserve(&mut self, format: LogFormat, destination: &str) -> Result<Reserved, Error> {
        self.docs.reserve(format, destination)
    }
    fn reserve_along(&mut self, format: LogFormat, destination: &str, along: Along) -> Result<Reserved, Error> {
        self.docs.reserve_along(format, destination, along)
    }
    fn reserve_made(&mut self, made: Made, destination: &str) -> Result<Reserved, Error> {
        self.docs.reserve_made(made, destination)
    }
    fn reserve_certificate(&mut self, certificate: Certificate, destination: &str) -> Result<Reserved, Error> {
        self.docs.reserve_certificate(certificate, destination)
    }
    fn reserve_macro_export(&mut self, export: MacroExport, destination: &str) -> Result<Reserved, Error> {
        self.docs.reserve_macro_export(export, destination)
    }
    fn check_macros(&mut self, file: &str, snap: &MacroSnap) -> Result<Value, Error> {
        self.docs.check_macros(file, snap)
    }
    fn check_keys(&mut self, file: &str, keys: &dyn KeysInForce) -> Result<Value, Error> {
        self.docs.check_keys(file, keys)
    }
    fn macro_import_plan(&mut self, checked: &CheckedFile, check: &str) -> Result<MacroImportPlan, Error> {
        self.docs.macro_import_plan(checked, check)
    }
    fn export_reserved(&mut self, reserved: &Reserved) -> Result<Value, Error> {
        self.docs.export_reserved(reserved)
    }
    fn import_plan(&mut self, checked: &CheckedFile) -> Result<ImportPlan, Error> {
        self.docs.import_plan(checked)
    }
    fn take_notebooks(&mut self, checked: &CheckedFile) -> Value {
        self.docs.take_notebooks(checked)
    }
    fn checkpoint(&mut self) -> Result<String, Error> {
        self.docs.checkpoint()
    }
    fn exit(&mut self) -> Result<Value, Error> {
        self.docs.exit()
    }

    fn backup_ready(&self) -> Result<(), Error> {
        self.front.as_ref().map_or(Ok(()), |front| front.here().map(drop))
    }

    fn backup_moment(&self) -> Result<TextsMoment, Error> {
        let Some(front) = &self.front else { return refuse(NOT_GRANTED, "the worker admits no backup") };
        let here = front.here()?;
        front.capture().map(|capture| texts(&capture, &here))
    }

    fn reserve_backup(&mut self, solve: &SolveMoment, destination: &str) -> Result<(TextsMoment, Reserved), Error> {
        let Some(front) = &self.front else { return refuse(NOT_GRANTED, "the worker admits no backup") };
        let here = front.here()?;
        let Goes { folder, replace, .. } = front.chosen(destination)?;
        let capture = front.capture()?;
        let texts = texts(&capture, &here);
        let course = Arc::<Course>::default();
        held(&front.desk.0).course = course.clone();
        let (history, moment) = (front.history.clone(), solve.clone());
        Ok((texts, Reserved::new(Admitted { capture, history, here, folder, replace, course, moment })))
    }

    fn backup_reserved(
        &mut self,
        reserved: &Reserved,
        stop: &AtomicBool,
        decide: &mut dyn FnMut() -> bool,
    ) -> BackupEnd {
        match reserved.take().map(|held| held.downcast::<Admitted>()) {
            Some(Ok(admitted)) => admitted.write(stop, decide),
            _ => BackupEnd::NotPublished(Error::new(BY_USER, STOPPED)),
        }
    }
}

/// The step that a copy came to.
struct Reached {
    phase: Phase,
    /// The files of the backup, without its table of contents.
    parts: usize,
}

impl Admitted {
    fn write(self, stop: &AtomicBool, decide: &mut dyn FnMut() -> bool) -> BackupEnd {
        let Admitted { capture, history, here, folder, replace, course, moment } = self;
        let (file, place) = match place(&here, &folder) {
            Ok(placed) => placed,
            Err(e) => return BackupEnd::NotPublished(Error::new(e.code, format!("{}: {NOTHING}", e.detail))),
        };
        let chosen = Chosen::of(place.path());
        let texts = || (!replace).then(|| [of_documents(capture.snapshot()), of_workspace(&here.workspace)].concat());
        let may_go = |file: &Path| may_go(file, &moment.revision.session, &here.folder, texts(), stop);
        let disk = Carrier::copy(place, &file, &may_go);
        let mut at = Reached { phase: Phase::Capture, parts: 0 };
        let progress = &mut |now: Progress| {
            at.phase = now.phase;
            let whole = 2 * (at.parts + 1);
            match now.phase {
                Phase::Capture => at.parts = now.members,
                Phase::Write => course.set(now.members, whole),
                // The last piece is told as done with its receipt alone.
                _ => course.set((at.parts + 1 + now.members).min(whole - 1), whole),
            }
        };
        let backup = capture.backup(Some(&here.identity), &disk);
        let end = backup.write_deciding(&history, &here.folder, &file, progress, stop, || decide());
        let told = |manifest: &Json| {
            let number = |n: u64| Value::Int(n as i64);
            let puzzle = if moment.revision.mode == c600_command::layer::JUMBLE_ON_MODE {
                Puzzle::JumbleOn
            } else {
                Puzzle::JumbleOff
            };
            let all = [
                ("session", text(&moment.revision.session)),
                ("puzzle", text(puzzle.name())),
                ("step", number(moment.order)),
                ("turns", number(moment.moves.undo)),
                ("bytes", number(disk.seen().bytes.load(Ordering::Relaxed))),
                ("replaced", Value::Bool(disk.seen().replaced.load(Ordering::Relaxed))),
            ];
            let all = all.into_iter().chain(capture.pictures_left(manifest));
            Value::Object(all.map(|(name, value)| (name.to_owned(), value)).collect())
        };
        match end {
            Publication::Published(manifest) => BackupEnd::Published(told(&manifest)),
            Publication::DurabilityUncertain(manifest, e) => BackupEnd::Uncertain(told(&manifest), uncertain(&e)),
            Publication::Unknown(e) => BackupEnd::Unknown(Error::new(
                e.code,
                "the folder went away while the backup got its name: look at the folder before you rely on it",
            )),
            Publication::NotPublished(e) => {
                let refused = disk.refusal().unwrap_or_else(|| why(e, &at, &chosen, disk.seen(), stop));
                BackupEnd::NotPublished(left(refused, disk.seen()))
            }
        }
    }
}

/// What is known of a backup that got its name in a folder which then did not confirm it.
fn uncertain(e: &Error) -> Error {
    let (code, why) = if e.detail == c600_session::UNCONFIRMED_BARRIER {
        let why =
            "the backup is written and reads back whole, but the folder can not confirm that it outlasts a power cut";
        (super::UNCONFIRMED, why)
    } else {
        let why = "the copy was whole before it got the backup's name, but the folder did not answer as it should after that: \
                   look at the backup before you rely on it";
        (super::UNCHECKED, why)
    };
    Error::new(code, why)
}

/// Why the copy that came as far as `at` was not written, in words that the solver can act on.
fn why(e: Error, at: &Reached, chosen: &Chosen, seen: &Seen, stop: &AtomicBool) -> Error {
    if e.code == BY_USER || stop.load(Ordering::SeqCst) {
        return Error::new(BY_USER, STOPPED);
    }
    let gone = || (super::FOLDER, "the folder is not there any more".to_owned());
    let (code, why) = match chosen.stands() {
        Some(true) => refused(e, at, seen, gone),
        Some(false) => (super::CHANGED, "another folder is in the place of the one that you chose".to_owned()),
        None => gone(),
    };
    Error::new(code, format!("{why}: {NOTHING}"))
}

type Words = (&'static str, String);

/// [`why`], while the folder is the one that was chosen.
fn refused(e: Error, at: &Reached, seen: &Seen, gone: impl Fn() -> Words) -> Words {
    if let Some((act, refused)) = seen.take_refused() {
        return match refused.kind() {
            ErrorKind::StorageFull | ErrorKind::QuotaExceeded => {
                (DISK_FULL, "there is no room for the backup in the folder".to_owned())
            }
            ErrorKind::NotFound => gone(),
            _ if act == Act::Place => {
                (super::CHANGED, format!("the file {FILE} in the folder was changed while the copy was written"))
            }
            // Everything was written and read back, so it is the earlier backup that does not let its name go: on Windows
            // another program that has it open is enough for that, and the kind of the refusal is one of several.
            _ if act == Act::Replace && seen.replaced.load(Ordering::Relaxed) => (
                super::NOT_WRITABLE,
                format!("the earlier backup can not be replaced, as when another program has it open ({refused})"),
            ),
            ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => {
                (super::NOT_WRITABLE, "the folder can not be written to".to_owned())
            }
            _ => (super::NOT_WRITTEN, format!("the system refused to write the backup ({refused})")),
        };
    }
    match e.code {
        LANE_FULL => (LANE_FULL, "the solve changed as the backup began: start it again".to_owned()),
        SIZE => (SIZE, format!("the solve is too large for a backup ({})", e.detail)),
        _ if at.phase == Phase::Verify => {
            (super::NOT_READ_BACK, "the copy does not read back as it was written".to_owned())
        }
        _ => (super::SOLVE_DAMAGED, format!("the solve's own files do not read whole ({})", e.detail)),
    }
}

/// Names the copy's own file, where it could not be taken away again.
fn left(mut e: Error, seen: &Seen) -> Error {
    if let Some(name) = seen.left() {
        e.detail.push_str(&format!(", but the unfinished file {name} is still in the folder and can be removed"));
    }
    e
}

/// Whether the backup in `file` may give way to one of the solve `session` in `solve`: it is of the same solve, and has no
/// step that the solve has not, and no text that is not among `texts`, if there are any to compare. What does not read may
/// hold anything, so it stays.
fn may_go(file: &Path, session: &str, solve: &Path, texts: Option<Vec<Text>>, stop: &AtomicBool) -> Result<(), Error> {
    let stays = |code, why: &str| Err(Error::new(code, format!("{why}: {NOTHING}")));
    let unread = |unfit: super::Unfit| {
        let why =
            format!("the file {FILE} in the folder stays ({}): move it away or choose another folder", unfit.message());
        stays(super::UNREADABLE, &why)
    };
    let open = || -> Result<Book, super::Unfit> {
        let (_, file) = carrier::open(file.parent().ok_or(Why::Folder)?)?;
        Ok(Book::open(file)?)
    };
    let mut book = match open() {
        Ok(book) => book,
        Err(unfit) if unfit.why == Why::Other => return stays(super::OTHER_FILE, &other()),
        Err(unfit) if unfit.why == Why::Link => return stays(super::LINK, &linked()),
        Err(unfit) => return unread(unfit),
    };
    match book.session() {
        Err(why) => return unread(why.into()),
        Ok(theirs) if theirs != session => {
            return stays(super::OTHER_SOLVE, "the folder has the backup of another solve: choose another folder");
        }
        Ok(_) => {}
    }
    let stopped = || stop.load(Ordering::SeqCst);
    // What the solver turns meanwhile stands behind the moment of the copy, and says nothing against the backup.
    let damaged = || stays(super::SOLVE_DAMAGED, "the solve's own files do not read whole");
    let Ok(present) = File::open(solve.join("journal")) else { return damaged() };
    let relation = relation(&mut book.journal(), &mut BufReader::new(present), &stopped);
    match relation {
        Ok(Relation::Same | Relation::Older) => {}
        Ok(Relation::Newer | Relation::Apart) => {
            return stays(
                super::HOLDS_MORE,
                "the backup in the folder has steps of this solve that the solve here has not: choose another folder",
            );
        }
        Err(Not::Stopped) => return Err(Error::new(BY_USER, STOPPED)),
        Err(Not::Backup) => return unread(Why::Damaged.into()),
        Err(Not::Solve) => return damaged(),
    }
    let Some(texts) = texts else { return Ok(()) };
    let theirs = match book.texts() {
        Ok(Some(theirs)) => theirs,
        Ok(None) => return stays(super::HOLDS_TEXTS, &only_there("an earlier program's, which can not be compared")),
        Err(why) => return unread(why.into()),
    };
    let lost = lost(&theirs, &texts);
    if lost.is_empty() {
        return Ok(());
    }
    let more = lost.len().saturating_sub(NAMED);
    let mut names = lost[..lost.len() - more].join(", ");
    if more > 0 {
        names.push_str(&format!(" and {more} more"));
    }
    stays(super::HOLDS_TEXTS, &only_there(&names))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    /// The functions of the block of `source` that begins with `head`.
    fn functions<'a>(source: &'a str, head: &str) -> BTreeSet<&'a str> {
        let (_, block) = source.split_once(head).unwrap_or_else(|| panic!("no `{head}`"));
        let block = block.split_once("\n}\n").expect("the end of the block").0;
        let names = block.lines().filter_map(|line| line.strip_prefix("    fn "));
        names.map(|line| line.split(['(', '<']).next().unwrap()).collect()
    }

    /// Never: a row answers that it is not built because [`super::Keeper`] keeps a call to itself. The trait has answers of
    /// its own for a service without a call, so the compiler says nothing of one that is not passed on.
    #[test]
    fn every_call_of_the_document_service_is_passed_on() {
        let calls = include_str!("../../../../../rust/c600-command/src/documents.rs");
        let calls = functions(calls, "pub trait Documents: Send {");
        assert!(calls.len() > 20 && calls.contains("reserve_backup"), "{calls:?}");
        assert_eq!(functions(include_str!("service.rs"), "impl<D: Documents> Documents for Keeper<D> {"), calls);
    }
}
