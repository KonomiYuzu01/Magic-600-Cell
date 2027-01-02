//! Package 07, in event order
//! - Admission must never pair one edit or workspace with another journal or evidence generation.
//! - A reserved destination must never be taken twice or bypass public destination exclusions.
//! - A failed restore must never touch live texts, preferences or any file of the old solve.
//! - Jumble, missing source files and duplicate leaf names must never lose a tab or grant access.
//! - Pending or foreign openings must never write or select a private checkpoint.
//! - A stop during restart must never install half a generation or silently select older data.
//! - A stopped, stale, corrupt or unsynced checkpoint must never displace a verified selection.
//! - Restart must never choose by time, roll back later moves, resurrect discarded texts,
//!   or fall through to stale drafts when the selected generation is unreadable.
//! - An exit or save after an archive must never revive a discard or lose a clean detached tab.
//! - An unread, stopped or unattempted opening must never publish, even after a local edit.
//! - Cleanup must never discard either of the last two selections or an unrelated file.
//! - An edit must never wait behind a capture blocked on the journal.
//!
//! The native log, which each save writes over
//! 1. A text that reads must never stay away because another part of the log, or the log beside a selection, does not.
//! 2. A log that does not read must never be written over or lost: a file beside it keeps it, and `kept` names that.
//! 3. A session must never be unable to save or close because its log is damaged, or once the cause of a failed read is gone.
//! 4. A read that failed must never pass for a log without texts: nothing is written over the log or selected in its place
//!    before a read succeeds, and what that finds joins the documents that are open by then, each under a name of its own.
//! 5. A damaged selection must never pass for a session without one, nor a damaged log for a damaged selection.
//! 6. A crash between the copy, the new log and the first selection must never leave neither the old bytes nor the new texts.

mod common;
use c600_command::{
    code, BackupEnd, Caller, CancelReason, CheckedFile, CommandLayer, DocumentKind, Documents, Error, ImportPlan,
    JobEnd, LogFormat, Receipt, Reserved, Secret, Shell, SolveMoment, Status, Table, TextsMoment, BACKUP_ROW,
    JUMBLE_OFF_ROW, JUMBLE_ON_ROW, SESSION_DOCUMENT,
};
use c600_jumble::{twist::Menu, Context};
use c600_kernel::{
    json::{self, object, Value},
    ProtectedSet,
};
use c600_session::{
    admission,
    command_store::SessionDisk,
    disk::FsDisk,
    documents::{
        backup::{Capture, Writer},
        on_points, DocumentStore, Folders, FsFiles, Places, Point, SharedDocuments, Version,
    },
    persist::backup::{Backup, Fs, Phase, Publication},
    Fresh, JournalStore,
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{channel, Receiver, Sender},
        Arc, Mutex,
    },
    time::{Duration, Instant, UNIX_EPOCH},
};

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "recovery-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn solve(&self) -> PathBuf {
        self.0.join("source")
    }
    fn saves(&self) -> PathBuf {
        self.solve().join("saves")
    }
    fn create(&self) -> CommandLayer<JournalStore> {
        let kernel = common::kernel();
        let store = JournalStore::create(Box::new(FsDisk::new(&self.solve()).unwrap())).unwrap();
        CommandLayer::new(
            kernel.clone(),
            Table::h08(),
            Secret::fixed([7; 32]),
            store,
            "here",
            kernel.solved(),
            ProtectedSet::none(),
        )
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        // While a test fails, something may hold a folder still; a second panic would hide which one failed.
        let gone = fs::remove_dir_all(&self.0);
        assert!(gone.is_ok() || std::thread::panicking(), "{gone:?}");
    }
}
fn run() -> AtomicBool {
    AtomicBool::new(false)
}
fn text(s: &str) -> Value {
    Value::String(s.into())
}
fn docs(folder: &Path, store: &JournalStore) -> (SharedDocuments, Folders) {
    let (d, files) = unshared(folder, store);
    (SharedDocuments::new(d), files)
}
fn unshared(folder: &Path, store: &JournalStore) -> (DocumentStore, Folders) {
    let files = Folders::new(folder).unwrap();
    let mut d = DocumentStore::new(
        common::kernel(),
        Table::h08(),
        store.history_reader(),
        Box::new(files.clone()),
        "session.c600log",
    );
    d.set_session_files(Box::new(FsFiles::inside(folder, "saves").unwrap()));
    d.set_preferences(Some("{}".into()));
    d.set_places(Places::default());
    (d, files)
}
fn add(d: &mut SharedDocuments, body: &str) -> String {
    let name = d.create(DocumentKind::Script).unwrap().get("document").unwrap().as_str().unwrap().to_owned();
    d.with(|s| s.edit(&name, body.as_bytes())).unwrap();
    name
}
fn read(d: &SharedDocuments, id: &str) -> Value {
    d.with(|s| s.document(id)).unwrap()
}
fn select(d: &SharedDocuments) {
    d.capture(|| None).unwrap().checkpoint(None, &mut |_| {}, &run()).unwrap().select(&run()).unwrap();
}

fn latest_after(action: &str) {
    let tmp = Temp::new();
    let layer = tmp.create();
    let (mut d, files) = docs(&tmp.solve(), layer.store());
    d.restore().unwrap();
    let root = tmp.0.join("scripts");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("clean.6cs"), b"clean").unwrap();
    let grant = files.grant(&root).unwrap();
    d.open(&format!("{grant}/clean.6cs")).unwrap();
    let id = add(&mut d, "original");
    let discard = add(&mut d, "discard");
    select(&d);
    drop(d);
    let (mut d, _) = docs(&tmp.solve(), layer.store());
    d.restore().unwrap();
    d.with(|s| s.edit(&id, b"saved")).unwrap();
    d.close(&discard, true).unwrap();
    if action == "exit" {
        d.exit().unwrap();
    } else {
        d.save(SESSION_DOCUMENT).unwrap();
        if action != "save" {
            let cp = d.capture(|| None).unwrap().checkpoint(None, &mut |_| {}, &run()).unwrap();
            if action == "failed" {
                fs::write(tmp.saves().join(cp.name()), b"broken").unwrap();
            }
            assert!(cp.select(&AtomicBool::new(action == "stopped")).is_err());
        }
    }
    drop((d, layer));
    let store = JournalStore::open(Box::new(FsDisk::new(&tmp.solve()).unwrap())).unwrap();
    let (back, _) = docs(&tmp.solve(), &store);
    back.restore().unwrap();
    assert_eq!(read(&back, &id).get("contents"), Some(&text("saved")));
    assert!(back.with(|s| s.document(&discard)).is_err());
    assert_eq!(read(&back, "clean.6cs").get("contents"), Some(&text("clean")));
    assert_eq!(back.with(|s| s.unsaved()), 1);
}

#[test]
fn selected_exit() {
    latest_after("exit");
}
#[test]
fn selected_save_and_crash() {
    latest_after("save");
}
#[test]
fn saved_before_stopped_select() {
    latest_after("stopped");
}
#[test]
fn saved_before_failed_select() {
    latest_after("failed");
}

#[test]
fn fresh_v2_exit_and_reopen() {
    let tmp = Temp::new();
    let layer = tmp.create();
    let (mut d, _) = docs(&tmp.solve(), layer.store());
    d.restore().unwrap();
    let id = add(&mut d, "first");
    let discard = add(&mut d, "discard");
    let cp = d.capture(|| None).unwrap().checkpoint(None, &mut |_| {}, &run()).unwrap();
    let dir = tmp.0.join("restored");
    let zip = tmp.saves().join(cp.name());
    let fresh = Fresh::start(&dir, admission::SOLVE).unwrap();
    let new = Backup::new(&common::kernel(), None, &Fs::default())
        .stage(&zip, fresh, &mut |_| {}, &run())
        .unwrap()
        .publish(|| true)
        .unwrap()
        .open()
        .unwrap();
    let store = JournalStore::open_pending(new.prepare()).unwrap();
    let (mut opened, _) = docs(&dir, &store);
    opened.restore().unwrap();
    opened.with(|s| s.edit(&id, b"second")).unwrap();
    opened.close(&discard, true).unwrap();
    opened.exit().unwrap();
    drop(opened);
    let (mut back, _) = docs(&dir, &store);
    back.restore().unwrap();
    assert_eq!(read(&back, &id).get("contents"), Some(&text("second")));
    assert!(back.with(|s| s.document(&discard)).is_err());
    back.close(&id, true).unwrap();
    back.exit().unwrap();
    let (last, _) = docs(&dir, &store);
    last.restore().unwrap();
    assert!(last.with(|s| s.open_documents().is_empty()));
}

fn refuses(load: &str, operation: &str) {
    let tmp = Temp::new();
    let layer = tmp.create();
    let (mut d, _) = docs(&tmp.solve(), layer.store());
    d.restore().unwrap();
    let id = add(&mut d, "stale");
    d.exit().unwrap();
    d.with(|s| s.edit(&id, b"selected")).unwrap();
    select(&d);
    let selection = tmp.saves().join("recovery.json");
    let log = tmp.saves().join("session.c600log");
    let (mut next, _) = docs(&tmp.solve(), layer.store());
    match load {
        "bad" => {
            fs::write(&selection, b"cut").unwrap();
            assert!(next.restore().is_err());
        }
        "stop" => assert!(next.restore_stoppable(None, &AtomicBool::new(true)).is_err()),
        _ => (),
    }
    let before = (fs::read(&selection).unwrap(), fs::read(&log).unwrap());
    let local = add(&mut next, "only here");
    let refused = match operation {
        "save" => next.save(SESSION_DOCUMENT).is_err(),
        "exit" => next.exit().is_err(),
        "checkpoint" => next.checkpoint().is_err(),
        _ => next.capture(|| None).is_err(),
    };
    assert!(refused, "{load} {operation}");
    assert_eq!(before, (fs::read(&selection).unwrap(), fs::read(&log).unwrap()));
    assert_eq!(next.with(|s| s.open_documents().len()), 1);
    assert_eq!(read(&next, &local).get("contents"), Some(&text("only here")));
}

#[test]
fn damaged_save() {
    refuses("bad", "save");
}
#[test]
fn damaged_exit() {
    refuses("bad", "exit");
}
#[test]
fn stopped_exit() {
    refuses("stop", "exit");
}
#[test]
fn stopped_capture() {
    refuses("stop", "capture");
}
#[test]
fn stopped_checkpoint() {
    refuses("stop", "checkpoint");
}
#[test]
fn unopened_capture() {
    refuses("none", "capture");
}
#[test]
fn unopened_save() {
    refuses("none", "save");
}

#[test]
fn workspace_alone_invalidates_capture() {
    let tmp = Temp::new();
    let layer = tmp.create();
    let (d, _) = docs(&tmp.solve(), layer.store());
    d.restore().unwrap();
    let slot = Arc::new(std::sync::Mutex::new(None));
    let view = slot.clone();
    let capture = d.capture(move || view.lock().unwrap().clone()).unwrap();
    let cp = capture.checkpoint(None, &mut |_| {}, &run()).unwrap();
    *slot.lock().unwrap() = Some(Arc::new(b"changed".to_vec()));
    assert!(!capture.is_current());
    assert!(cp.select(&run()).is_err());
}

#[test]
fn bounded_selection_only_retires_ours() {
    let tmp = Temp::new();
    let layer = tmp.create();
    let (mut d, _) = docs(&tmp.solve(), layer.store());
    d.restore().unwrap();
    let id = add(&mut d, "version");
    let mut paths = vec![];
    for body in ["0", "1", "2", "3", "4"] {
        d.with(|s| s.edit(&id, body.as_bytes())).unwrap();
        let cp = d.capture(|| None).unwrap().checkpoint(None, &mut |_| {}, &run()).unwrap();
        paths.push(tmp.saves().join(cp.name()));
        cp.select(&run()).unwrap();
        if body == "1" {
            fs::write(&paths[0], b"another file").unwrap();
            fs::write(tmp.saves().join("recovery-aaaaaaaaaaaaaaaa.zip"), b"other").unwrap();
        }
    }
    assert_eq!(fs::read(&paths[0]).unwrap(), b"another file");
    assert_eq!(fs::read(tmp.saves().join("recovery-aaaaaaaaaaaaaaaa.zip")).unwrap(), b"other");
    assert!(paths[3].is_file() && paths[4].is_file());
    assert!(!paths[1].exists() && !paths[2].exists());
}

#[test]
fn journal_wait_releases_editor() {
    use c600_command::Store;
    use c600_session::{disk::MemDisk, documents::MemFiles};
    use std::{sync::mpsc, thread, time::Duration};
    let disk = MemDisk::new();
    let k = common::kernel();
    let store = JournalStore::create(Box::new(disk.clone())).unwrap();
    let mut layer = CommandLayer::new(
        k.clone(),
        Table::h08(),
        Secret::fixed([1; 32]),
        store,
        "test",
        k.solved(),
        ProtectedSet::none(),
    );
    let mut d = SharedDocuments::new(DocumentStore::new(
        k,
        Table::h08(),
        layer.store().history_reader(),
        Box::new(MemFiles::new()),
        "session.c600log",
    ));
    d.restore().unwrap();
    let id = add(&mut d, "edit");
    let capture = d.capture(|| None).unwrap();
    disk.hold_write(disk.writes());
    let worker = thread::spawn(move || layer.store_mut().hand_out(b"\n", false));
    disk.wait_held();
    let (start, ready) = mpsc::channel();
    let check = thread::spawn(move || {
        start.send(()).unwrap();
        capture.is_current()
    });
    ready.recv().unwrap();
    thread::sleep(Duration::from_millis(50));
    let (send, recv) = mpsc::channel();
    let editor = thread::spawn(move || send.send(d.with(|s| s.edit(&id, b"changed"))).unwrap());
    let edit = recv.recv_timeout(Duration::from_secs(1));
    disk.release();
    assert!(worker.join().unwrap());
    assert!(!check.join().unwrap());
    editor.join().unwrap();
    edit.unwrap().unwrap();
}

#[test]
fn failed_selection_does_not_leak_an_archive() {
    let tmp = Temp::new();
    let layer = tmp.create();
    let (d, _) = docs(&tmp.solve(), layer.store());
    d.restore().unwrap();
    select(&d);
    let p = d.capture(|| None).unwrap().checkpoint(None, &mut |_| {}, &run()).unwrap();
    let path = tmp.saves().join(p.name());
    assert!(p.select(&AtomicBool::new(true)).is_err());
    assert!(!path.exists());
}

#[test]
fn old_opening_cannot_overwrite_a_new_selection() {
    let tmp = Temp::new();
    let layer = tmp.create();
    let (mut first, _) = docs(&tmp.solve(), layer.store());
    first.restore().unwrap();
    let stale = first.capture(|| None).unwrap().checkpoint(None, &mut |_| {}, &run()).unwrap();
    let (mut later, _) = docs(&tmp.solve(), layer.store());
    later.restore().unwrap();
    add(&mut later, "latest");
    select(&later);
    assert!(stale.select(&run()).is_err());
    assert!(first.exit().is_err());
}

/// A native log with these unsaved documents, `(id, kind, contents)`, as a session without a selection has it.
fn native(d: &SharedDocuments, texts: &[(&str, &str, &str)]) -> Vec<u8> {
    let mut log = d.session().unwrap();
    log.documents = texts
        .iter()
        .map(|(id, kind, contents)| c600_log::OpenDocument {
            identity: c600_log::DocumentIdentity::Untitled((*id).into()),
            kind: (*kind).into(),
            contents: contents.as_bytes().to_vec(),
            dirty: true,
            saved: None,
        })
        .collect();
    c600_log::write(&log).unwrap()
}
fn state(d: &SharedDocuments, key: &str) -> Value {
    d.with(|s| s.drafts()).get(key).unwrap().clone()
}
fn names(names: &[&str]) -> Value {
    Value::Array(names.iter().map(|n| text(n)).collect())
}
/// The open documents' contents by their ids.
fn texts(d: &SharedDocuments) -> Vec<(String, String)> {
    let ids: Vec<String> = d.with(|s| s.open_documents().iter().map(|id| (*id).to_owned()).collect());
    ids.into_iter().map(|id| (id.clone(), read(d, &id).get("contents").unwrap().as_str().unwrap().to_owned())).collect()
}
fn pairs(texts: &[(&str, &str)]) -> Vec<(String, String)> {
    texts.iter().map(|(id, contents)| ((*id).to_owned(), (*contents).to_owned())).collect()
}
const LOG: &str = "session.c600log";
const KEPT: &str = "session.unread-1.c600log";
const SECOND: &str = "session.unread-2.c600log";

fn save(d: &mut SharedDocuments, operation: &str) -> Result<(), c600_command::Error> {
    match operation {
        "save" => d.save(SESSION_DOCUMENT).map(drop),
        "exit" => d.exit().map(drop),
        "checkpoint" => d.checkpoint().map(drop),
        _ => {
            let archive = d.capture(|| None)?.checkpoint(None, &mut |_| {}, &run())?;
            archive.select(&run())
        }
    }
}

/// Rules 2, 3 and 5: a damaged log is no empty one, and no damaged selection either.
#[test]
fn broken_native_is_not_an_empty_generation() {
    for operation in ["save", "exit", "checkpoint", "select"] {
        let tmp = Temp::new();
        let layer = tmp.create();
        fs::create_dir(tmp.saves()).unwrap();
        let (log, kept) = (tmp.saves().join(LOG), tmp.saves().join(KEPT));
        fs::write(&log, b"cut").unwrap();
        for _ in 0..2 {
            let (d, _) = docs(&tmp.solve(), layer.store());
            d.restore().unwrap();
            assert_eq!((state(&d, "kept"), state(&d, "unread")), (names(&[KEPT]), Value::Null), "{operation}");
            assert_eq!((fs::read(&log).unwrap(), fs::read(&kept).unwrap()), (b"cut".to_vec(), b"cut".to_vec()));
        }
        let (mut d, _) = docs(&tmp.solve(), layer.store());
        d.restore().unwrap();
        let id = add(&mut d, "new");
        save(&mut d, operation).unwrap();
        assert_eq!(fs::read(&kept).unwrap(), b"cut", "{operation}");
        d.exit().unwrap();
        assert!(c600_log::read(&fs::read(&log).unwrap()).is_ok(), "{operation}");
        let (back, _) = docs(&tmp.solve(), layer.store());
        back.restore().unwrap();
        assert_eq!(texts(&back), pairs(&[(&id, "new")]), "{operation}");
        assert_eq!(fs::read(&kept).unwrap(), b"cut", "{operation}");
        assert!(!tmp.saves().join(SECOND).exists(), "one copy keeps it");
    }
}

/// Rule 1, without a selection and beside one.
#[test]
fn a_text_that_reads_comes_back_without_the_part_that_does_not() {
    let tmp = Temp::new();
    let layer = tmp.create();
    fs::create_dir(tmp.saves()).unwrap();
    let (first, _) = docs(&tmp.solve(), layer.store());
    let bytes = native(&first, &[("untitled-1", "script", "reads"), ("untitled-2", "sketch", "unknown")]);
    fs::write(tmp.saves().join(LOG), &bytes).unwrap();
    for _ in 0..2 {
        let (mut d, _) = docs(&tmp.solve(), layer.store());
        d.restore().unwrap();
        assert_eq!(texts(&d), pairs(&[("untitled-1", "reads")]));
        assert_eq!(state(&d, "back"), names(&["untitled-1"]));
        assert_eq!(fs::read(tmp.saves().join(KEPT)).unwrap(), bytes);
        d.exit().unwrap();
    }

    // The selection has the texts by now, whatever became of the log.
    fs::write(tmp.saves().join(LOG), b"a later version's log").unwrap();
    let (d, _) = docs(&tmp.solve(), layer.store());
    d.restore().unwrap();
    assert_eq!(texts(&d), pairs(&[("untitled-1", "reads")]));
    assert_eq!(state(&d, "kept"), names(&[SECOND]));
    assert_eq!(fs::read(tmp.saves().join(SECOND)).unwrap(), b"a later version's log");
    drop(d);
    fs::remove_file(tmp.saves().join(LOG)).unwrap();
    fs::create_dir_all(tmp.saves().join(LOG).join("held")).unwrap();
    let (mut d, files) = docs(&tmp.solve(), layer.store());
    assert!(d.restore().is_err());
    assert_eq!(texts(&d), pairs(&[("untitled-1", "reads")]), "only the log does not read");
    assert_ne!(state(&d, "unread"), Value::Null);
    d.with(|s| s.edit("untitled-1", b"edited")).unwrap();
    assert!(d.save(SESSION_DOCUMENT).is_err() && d.exit().is_err());
    // What does not write over that log goes on.
    d.checkpoint().unwrap();
    let chosen = tmp.0.join("logs");
    fs::create_dir(&chosen).unwrap();
    let grant = files.grant(&chosen).unwrap();
    d.save_as(SESSION_DOCUMENT, &format!("{grant}/chosen.c600log")).unwrap();
    assert!(d.exit().is_err() && tmp.saves().join(LOG).is_dir());
    fs::remove_dir_all(tmp.saves().join(LOG)).unwrap();
    d.exit().unwrap();
    assert_eq!(state(&d, "unread"), Value::Null);
    let (back, _) = docs(&tmp.solve(), layer.store());
    back.restore().unwrap();
    assert_eq!(texts(&back), pairs(&[("untitled-1", "edited")]));
}

/// What keeps a session from its log for a while. Dropping it ends that.
struct Cause(Option<Box<dyn FnOnce()>>);
impl Drop for Cause {
    fn drop(&mut self) {
        self.0.take().unwrap()();
    }
}
fn cause(name: &str, tmp: &Temp, places: &Places) -> Cause {
    let (saves, log, aside) = (tmp.saves(), tmp.saves().join(LOG), tmp.0.join("aside"));
    Cause(Some(match name {
        // A folder has the log's name.
        "in the way" => {
            fs::rename(&log, &aside).unwrap();
            fs::create_dir(&log).unwrap();
            Box::new(move || {
                fs::remove_dir(&log).unwrap();
                fs::rename(aside, log).unwrap();
            })
        }
        "claimed" => {
            let held = places.acquire(&FsFiles::new(&saves).unwrap(), LOG).unwrap().unwrap();
            Box::new(move || drop(held))
        }
        "away" => {
            fs::rename(&saves, &aside).unwrap();
            Box::new(move || {
                let _ = fs::remove_dir(&saves);
                fs::rename(aside, saves).unwrap();
            })
        }
        #[cfg(windows)]
        "locked" => {
            use std::os::windows::fs::OpenOptionsExt;
            let held = fs::OpenOptions::new().read(true).share_mode(0).open(log).unwrap();
            Box::new(move || drop(held))
        }
        _ => unreachable!(),
    }))
}

/// Rules 3 and 4: the log that could not be read stays while the cause lasts. The next save, exit or checkpoint reads it,
/// and its texts join those that were written meanwhile.
#[test]
fn a_failed_read_is_tried_again_and_joins() {
    for name in ["in the way", "claimed", "away", if cfg!(windows) { "locked" } else { "claimed" }] {
        for operation in ["save", "exit", "checkpoint"] {
            let what = format!("{name}, {operation}");
            let tmp = Temp::new();
            let layer = tmp.create();
            fs::create_dir(tmp.saves()).unwrap();
            let places = Places::default();
            let open = || {
                let (mut d, _) = unshared(&tmp.solve(), layer.store());
                d.set_places(places.clone());
                SharedDocuments::new(d)
            };
            let bytes = native(&open(), &[("untitled-1", "script", "old"), ("untitled-2", "script", "same")]);
            fs::write(tmp.saves().join(LOG), &bytes).unwrap();

            let lasting = cause(name, &tmp, &places);
            let mut d = open();
            // A folder that is not there says nothing yet.
            assert_eq!(d.restore().is_err(), name != "away", "{what}");
            assert!(texts(&d).is_empty(), "{what}");
            assert_eq!(add(&mut d, "new"), "untitled-1");
            assert_eq!(add(&mut d, "same"), "untitled-2");
            if name != "away" {
                assert_ne!(state(&d, "unread"), Value::Null, "{what}");
                assert!(save(&mut d, operation).is_err(), "{what}");
                assert!(d.capture(|| None).is_err(), "{what}");
                assert!(!tmp.saves().join("recovery.json").exists(), "{what}");
                assert_eq!(texts(&d).len(), 2, "{what}");
            }
            drop(lasting);
            assert_eq!(fs::read(tmp.saves().join(LOG)).unwrap(), bytes, "{what}");

            save(&mut d, operation).unwrap();
            let all = pairs(&[("untitled-1", "new"), ("untitled-1-2", "old"), ("untitled-2", "same")]);
            assert_eq!(texts(&d), all, "{what}");
            assert_eq!(state(&d, "back"), names(&["untitled-1-2"]), "{what}");
            assert_eq!(state(&d, "unread"), Value::Null, "{what}");
            if operation == "checkpoint" {
                d.exit().unwrap();
            }
            drop(d);
            let back = open();
            back.restore().unwrap();
            assert_eq!(texts(&back), all, "{what}");
        }
    }
}

/// Rules 2 and 3: the read that follows can find the log damaged.
#[test]
fn a_failed_read_can_turn_out_to_be_damage() {
    let tmp = Temp::new();
    let layer = tmp.create();
    fs::create_dir(tmp.saves()).unwrap();
    fs::write(tmp.saves().join(LOG), b"cut").unwrap();
    let lasting = cause("in the way", &tmp, &Places::default());
    let (mut d, _) = docs(&tmp.solve(), layer.store());
    assert!(d.restore().is_err());
    let id = add(&mut d, "new");
    assert!(d.exit().is_err());
    drop(lasting);
    d.exit().unwrap();
    assert_eq!(state(&d, "kept"), names(&[KEPT]));
    assert_eq!(fs::read(tmp.saves().join(KEPT)).unwrap(), b"cut");
    let (back, _) = docs(&tmp.solve(), layer.store());
    back.restore().unwrap();
    assert_eq!(texts(&back), pairs(&[(&id, "new")]));
}

/// Rule 4: a selection takes the place of the log, so it looks at the log that is there by then.
#[test]
fn a_first_selection_never_hides_a_log_that_came_back() {
    let tmp = Temp::new();
    let layer = tmp.create();
    fs::create_dir(tmp.saves()).unwrap();
    let (first, _) = docs(&tmp.solve(), layer.store());
    fs::write(tmp.saves().join(LOG), native(&first, &[("untitled-1", "script", "old")])).unwrap();
    drop(first);
    let away = cause("away", &tmp, &Places::default());
    let (mut d, _) = docs(&tmp.solve(), layer.store());
    d.restore().unwrap();
    add(&mut d, "new");
    drop(away);
    assert!(save(&mut d, "select").is_err());
    assert!(!tmp.saves().join("recovery.json").exists());
    let all = pairs(&[("untitled-1", "new"), ("untitled-1-2", "old")]);
    assert_eq!(texts(&d), all);
    save(&mut d, "select").unwrap();
    let (back, _) = docs(&tmp.solve(), layer.store());
    back.restore().unwrap();
    assert_eq!(texts(&back), all);
}

/// Rule 5: beside a damaged selection no log is read, kept or written, and one that reads again ends that.
#[test]
fn a_damaged_selection_is_not_a_session_without_one() {
    for damaged in ["recovery.json", "texts"] {
        let tmp = Temp::new();
        let layer = tmp.create();
        let (mut d, _) = docs(&tmp.solve(), layer.store());
        d.restore().unwrap();
        add(&mut d, "selected");
        d.exit().unwrap();
        drop(d);
        let selection = json::parse(&fs::read(tmp.saves().join("recovery.json")).unwrap()).unwrap();
        let file = match damaged {
            "texts" => selection.get("file").unwrap().as_str().unwrap(),
            name => name,
        };
        let whole = fs::read(tmp.saves().join(file)).unwrap();
        fs::write(tmp.saves().join(file), b"cut").unwrap();
        let old = fs::read(tmp.saves().join(LOG)).unwrap();
        for log in [&old[..], b"cut"] {
            fs::write(tmp.saves().join(LOG), log).unwrap();
            let (mut d, _) = docs(&tmp.solve(), layer.store());
            assert!(d.restore().is_err());
            assert!(texts(&d).is_empty());
            add(&mut d, "new");
            for operation in ["save", "exit", "checkpoint", "select"] {
                assert!(save(&mut d, operation).is_err(), "{damaged} {operation}");
            }
            assert_eq!(fs::read(tmp.saves().join(LOG)).unwrap(), log);
            assert_eq!(fs::read(tmp.saves().join(file)).unwrap(), b"cut");
            assert!(!tmp.saves().join(KEPT).exists());
            assert_eq!(texts(&d), pairs(&[("untitled-1", "new")]));
        }
        let (mut d, _) = docs(&tmp.solve(), layer.store());
        assert!(d.restore().is_err());
        add(&mut d, "new");
        fs::write(tmp.saves().join(file), whole).unwrap();
        d.exit().unwrap();
        let (back, _) = docs(&tmp.solve(), layer.store());
        back.restore().unwrap();
        assert_eq!(texts(&back), pairs(&[("untitled-1", "new"), ("untitled-1-2", "selected")]));
    }
}

#[test]
fn kept_child() {
    let Some(name) = std::env::var_os("C600_KEPT_CHILD") else { return };
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let index: usize = std::env::var("C600_TEXT_STOP").unwrap().parse().unwrap();
    let store = JournalStore::open(Box::new(FsDisk::new(&dir).unwrap())).unwrap();
    let steps = AtomicUsize::new(0);
    on_points(Some(Box::new(move |p| {
        if [Point::Syncs, Point::Names].contains(&p) && steps.fetch_add(1, Ordering::Relaxed) == index {
            std::process::exit(77);
        }
        true
    })));
    let (mut d, _) = docs(&dir, &store);
    d.restore().unwrap();
    add(&mut d, "new");
    d.save(SESSION_DOCUMENT).unwrap();
    std::process::exit(78);
}

/// Rule 6, at each name and each folder barrier from the opening to the end of the first save.
#[test]
fn a_crash_leaves_the_damaged_log_or_its_copy_and_whole_texts() {
    for selected in [false, true] {
        for cut in 0.. {
            let tmp = Temp::new();
            let layer = tmp.create();
            let (mut d, _) = docs(&tmp.solve(), layer.store());
            d.restore().unwrap();
            if selected {
                add(&mut d, "selected");
                d.exit().unwrap();
            }
            drop((layer, d));
            fs::create_dir_all(tmp.saves()).unwrap();
            let log = tmp.saves().join(LOG);
            fs::write(&log, b"cut").unwrap();
            let serial = || fs::read(tmp.saves().join("recovery.json")).ok();
            let before = serial();
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "kept_child"])
                .env("C600_KEPT_CHILD", tmp.solve().strip_prefix(env!("CARGO_TARGET_TMPDIR")).unwrap())
                .env("C600_TEXT_STOP", cut.to_string())
                .output()
                .unwrap()
                .status
                .code();
            let what = format!("selected {selected}, cut {cut}");
            assert!([Some(77), Some(78)].contains(&status), "{what}: {status:?}");
            let old = |file: &str| fs::read(tmp.saves().join(file)).is_ok_and(|bytes| bytes == b"cut");
            assert!(old(LOG) || old(KEPT), "{what}: the old bytes are gone");
            let newer = serial() != before || (!selected && !old(LOG));
            // The save's log got its name, and the selection from before it stands: the log's text is kept in a copy.
            let ahead = !newer && !old(LOG);
            assert!(newer || status == Some(77), "{what}");
            let store = JournalStore::open(Box::new(FsDisk::new(&tmp.solve()).unwrap())).unwrap();
            for _ in 0..2 {
                let (mut back, _) = docs(&tmp.solve(), &store);
                back.restore().unwrap();
                let found: Vec<String> = texts(&back).into_iter().map(|(_, contents)| contents).collect();
                let expected = [("selected", selected), ("new", newer)];
                assert_eq!(found, expected.iter().filter(|e| e.1).map(|e| e.0).collect::<Vec<_>>(), "{what}");
                back.exit().unwrap();
                assert!(old(KEPT) && !old(SECOND), "{what}");
                assert_eq!(tmp.saves().join(SECOND).exists(), ahead, "{what}");
            }
            if status == Some(78) {
                assert!(cut >= 6, "{what}: the copy, the log and the selection each have a name and a barrier");
                break;
            }
        }
    }
}

/// After an uncertain selection an explicit restore reads what is selected, and doubles no text that is open.
#[test]
fn an_explicit_restore_ends_an_uncertain_selection() {
    let tmp = Temp::new();
    let layer = tmp.create();
    let (mut d, _) = docs(&tmp.solve(), layer.store());
    d.restore().unwrap();
    let id = add(&mut d, "text");
    let archive = d.capture(|| None).unwrap().checkpoint(None, &mut |_| {}, &run()).unwrap();
    on_points(Some(Box::new(|p| p != Point::Syncs)));
    let result = archive.select(&run());
    on_points(None);
    assert_eq!(result.unwrap_err().code, c600_command::code::COMMIT_FATE);
    assert!(d.exit().is_err());
    d.restore().unwrap();
    assert_eq!(texts(&d), pairs(&[(&id, "text")]));
    d.exit().unwrap();
}

#[test]
fn missing_selector_cannot_revive_native() {
    let tmp = Temp::new();
    let layer = tmp.create();
    let (mut d, _) = docs(&tmp.solve(), layer.store());
    d.restore().unwrap();
    let id = add(&mut d, "old");
    d.exit().unwrap();
    d.close(&id, true).unwrap();
    select(&d);
    fs::remove_file(tmp.saves().join("recovery.json")).unwrap();
    let (mut back, _) = docs(&tmp.solve(), layer.store());
    assert!(back.restore().is_err());
    assert!(back.exit().is_err());
    assert!(back.with(|s| s.open_documents().is_empty()));
}

#[test]
fn chosen_log_and_forget_advance_the_same_generation() {
    let tmp = Temp::new();
    let layer = tmp.create();
    let (mut d, files) = docs(&tmp.solve(), layer.store());
    d.restore().unwrap();
    let id = add(&mut d, "original");
    select(&d);
    let external = tmp.0.join("logs");
    fs::create_dir(&external).unwrap();
    let grant = files.grant(&external).unwrap();
    d.save_as(SESSION_DOCUMENT, &format!("{grant}/chosen.c600log")).unwrap();
    d.with(|s| s.edit(&id, b"chosen")).unwrap();
    d.save(SESSION_DOCUMENT).unwrap();
    let selection = tmp.saves().join("recovery.json");
    let serial = || json::parse(&fs::read(&selection).unwrap()).unwrap().get("generation").unwrap().as_i64().unwrap();
    assert_eq!(serial(), 3);
    assert_eq!(fs::read(external.join("chosen.c600log")).unwrap(), c600_log::write(&d.session().unwrap()).unwrap());
    let (mut back, _) = docs(&tmp.solve(), layer.store());
    back.restore().unwrap();
    assert_eq!(read(&back, &id).get("contents"), Some(&text("chosen")));
    back.close(&id, true).unwrap();
    back.forget().unwrap();
    back.forget().unwrap();
    assert_eq!(serial(), 4);
    let (last, _) = docs(&tmp.solve(), layer.store());
    last.restore().unwrap();
    assert!(last.with(|s| s.open_documents().is_empty()));
}

/// A solve that was only opened is as it was kept: its end, and a practice copy of it, write nothing.
#[test]
fn an_opening_is_no_change_of_what_is_kept() {
    for texts in ["none", "a text", "a text with its file"] {
        let tmp = Temp::new();
        let layer = tmp.create();
        let logs = tmp.0.join("logs");
        fs::create_dir(&logs).unwrap();
        let (mut d, files) = docs(&tmp.solve(), layer.store());
        d.restore().unwrap();
        let id = add(&mut d, "kept");
        let name = format!("{}/a.6cs", files.grant(&logs).unwrap());
        d.save_as(&id, &name).unwrap();
        match texts {
            "none" => drop(d.close(&id, false).unwrap()),
            "a text" => drop(fs::remove_file(logs.join("a.6cs")).unwrap()),
            _ => {}
        }
        select(&d);
        let kept = || {
            let names = fs::read_dir(tmp.saves()).unwrap().map(|entry| entry.unwrap().path());
            names.map(|path| (path.clone(), fs::read(path).unwrap())).collect::<std::collections::BTreeMap<_, _>>()
        };
        let before = kept();
        for _ in 0..2 {
            let (back, _) = docs(&tmp.solve(), layer.store());
            back.restore().unwrap();
            let open = back.with(|s| s.open_documents().len());
            assert_eq!(open, usize::from(texts != "none"), "{texts}");
            back.forget().unwrap();
            assert!(kept() == before, "{texts}: the opening was written down as a change");
        }
    }
}

#[test]
fn uncertain_selection_retains_both_generations() {
    let tmp = Temp::new();
    let layer = tmp.create();
    let (mut d, _) = docs(&tmp.solve(), layer.store());
    d.restore().unwrap();
    let id = add(&mut d, "old");
    let point = || d.capture(|| None).unwrap().checkpoint(None, &mut |_| {}, &run()).unwrap();
    let before = point();
    let old = tmp.saves().join(before.name());
    before.select(&run()).unwrap();
    d.with(|s| s.edit(&id, b"new")).unwrap();
    let after = point();
    let new = tmp.saves().join(after.name());
    on_points(Some(Box::new(|p| p != Point::Syncs)));
    let result = after.select(&run());
    on_points(None);
    assert_eq!(result.unwrap_err().code, c600_command::code::COMMIT_FATE);
    assert!(old.is_file() && new.is_file());
    assert!(d.capture(|| None).is_err());
    assert!(d.exit().is_err());
    assert_eq!(read(&d, &id).get("contents"), Some(&text("new")));
    let (again, _) = docs(&tmp.solve(), layer.store());
    again.restore().unwrap();
    assert_eq!(read(&again, &id).get("contents"), Some(&text("new")));
}

#[test]
fn generation_child() {
    let Some(name) = std::env::var_os("C600_TEXT_CHILD") else { return };
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let index: usize = std::env::var("C600_TEXT_STOP").unwrap().parse().unwrap();
    let store = JournalStore::open(Box::new(FsDisk::new(&dir).unwrap())).unwrap();
    let (mut d, _) = docs(&dir, &store);
    d.restore().unwrap();
    d.with(|s| s.edit("untitled-1", b"new")).unwrap();
    d.close("untitled-2", true).unwrap();
    let steps = AtomicUsize::new(0);
    on_points(Some(Box::new(move |p| {
        if p == Point::Syncs && steps.fetch_add(1, Ordering::Relaxed) == index {
            std::process::exit(77);
        }
        true
    })));
    if std::env::var_os("C600_TEXT_ARCHIVE").is_some() {
        select(&d);
    } else {
        d.save(SESSION_DOCUMENT).unwrap();
    }
    std::process::exit(78);
}

#[test]
fn interrupted_generation_is_whole() {
    for archive in [false, true] {
        let barriers = if archive { 2 } else { 3 };
        for cut in 0..=barriers {
            let tmp = Temp::new();
            let layer = tmp.create();
            let (mut d, _) = docs(&tmp.solve(), layer.store());
            d.restore().unwrap();
            let edit = add(&mut d, "old");
            let removed = add(&mut d, "discard");
            select(&d);
            drop((layer, d));
            let mut child = std::process::Command::new(std::env::current_exe().unwrap());
            child
                .args(["--exact", "generation_child"])
                .env("C600_TEXT_CHILD", tmp.solve().strip_prefix(env!("CARGO_TARGET_TMPDIR")).unwrap())
                .env("C600_TEXT_STOP", cut.to_string());
            if archive {
                child.env("C600_TEXT_ARCHIVE", "1");
            }
            let status = child.output().unwrap().status;
            assert_eq!(status.code(), Some(if cut < barriers { 77 } else { 78 }));
            let store = JournalStore::open(Box::new(FsDisk::new(&tmp.solve()).unwrap())).unwrap();
            let (back, _) = docs(&tmp.solve(), &store);
            back.restore().unwrap();
            let newer = cut + 1 >= barriers;
            assert_eq!(read(&back, &edit).get("contents"), Some(&text(if newer { "new" } else { "old" })));
            assert_eq!(back.with(|s| s.document(&removed)).is_err(), newer);
        }
    }
}

#[test]
fn admission_detects_changes_and_releases_edits() {
    let tmp = Temp::new();
    let layer = tmp.create();
    let (mut d, _) = docs(&tmp.solve(), layer.store());
    d.restore().unwrap();
    let id = add(&mut d, "old");
    let editor = d.clone();
    let editing = id.clone();
    assert!(d
        .capture(move || {
            editor.with(|s| s.edit(&editing, b"new")).unwrap();
            None
        })
        .is_err());
    let journal = std::sync::Mutex::new(layer);
    assert!(d
        .capture(move || {
            journal.lock().unwrap().run_handed_out(vec!["1".repeat(64)], "{}\n", None);
            None
        })
        .is_err());
    let captured = d.capture(|| None).unwrap();
    d.with(|s| s.edit(&id, b"now")).unwrap();
    assert!(!captured.is_current());
    assert_eq!(captured.snapshot().tabs[0].contents.as_slice(), b"new");
    let target = tmp.0.join("export");
    let writer = captured.reserve(&target, admission::SOLVE.single).unwrap();
    assert!(captured.reserve(&target, admission::SOLVE.single).is_err());
    let publish = std::thread::spawn(move || writer.write(None, &mut |_| {}, &run(), || true)).join().unwrap();
    assert!(matches!(publish, Publication::Published(_)));
    let dir = tmp.0.join("copy");
    let k = common::kernel();
    let stage = Backup::new(&k, None, &Fs::default())
        .stage(&target, Fresh::start(&dir, admission::SOLVE).unwrap(), &mut |_| {}, &run())
        .unwrap();
    let new = stage.publish(|| true).unwrap().open().unwrap();
    let store = JournalStore::open_pending(new.prepare()).unwrap();
    let (back, _) = docs(&dir, &store);
    back.restore().unwrap();
    assert_eq!(read(&back, &id).get("contents"), Some(&text("new")));
    assert_eq!(read(&d, &id).get("contents"), Some(&text("now")));
    assert_eq!(d.with(|s| s.unsaved()), 1);
}

/// A backup reads the journal and the open texts, never the session's log, so it is the same with Jumble on and after it.
#[test]
fn backup_of_a_session_that_had_jumble_on() {
    let tmp = Temp::new();
    let mut layer = tmp.create();
    let k = common::kernel();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let ctx = Arc::new(Context::load(&root.join("assets")).unwrap());
    let data = json::parse(&fs::read(root.join("research/jumbling/fixtures/wj-I_a.json")).unwrap()).unwrap();
    let menu = Menu::from_record(&ctx, data.get("menu").unwrap()).unwrap();
    let pin = ctx.identity(Some(&menu));
    layer.pin_menu(ctx, menu).unwrap();
    let mut shell = Shell::new(Secret::fixed([7; 32]), "here");
    let (mut d, files) = docs(&tmp.solve(), layer.store());
    d.restore().unwrap();
    for dir in ["private-one", "private-two"] {
        let root = tmp.0.join(dir);
        fs::create_dir(&root).unwrap();
        fs::write(root.join("same.6cs"), dir.as_bytes()).unwrap();
        let grant = files.grant(&root).unwrap();
        d.open(&format!("{grant}/same.6cs")).unwrap();
    }
    let id = add(&mut d, "yesterday");
    d.exit().unwrap();
    d.with(|s| s.edit(&id, b"// never run")).unwrap();
    for (i, row) in [JUMBLE_ON_ROW, JUMBLE_OFF_ROW].into_iter().enumerate() {
        let args = object([("revision", layer.revision().to_json())]);
        assert_eq!(shell.invoke(&mut layer, row, args).unwrap().status.code(), None);
        assert_eq!(d.session().unwrap().solve.jumble.map(|jumble| jumble.steps.len()), Some(i + 1));
        let path = tmp.0.join(format!("backup-{i}"));
        let capture = d.capture(|| None).unwrap();
        let writer = capture.reserve(&path, admission::SOLVE.single).unwrap();
        assert!(matches!(writer.write(Some(&pin), &mut |_| {}, &run(), || true), Publication::Published(_)));
    }
    drop((layer, d, files));
    for dir in ["private-one", "private-two", "source"] {
        fs::remove_dir_all(tmp.0.join(dir)).unwrap();
    }
    for i in 0..2 {
        let dir = tmp.0.join(format!("new-{i}"));
        fs::create_dir(&dir).unwrap();
        Backup::new(&k, Some(&pin), &Fs::default())
            .unpack(&tmp.0.join(format!("backup-{i}")), &dir, &mut |_| {}, &run())
            .unwrap();
        let store = JournalStore::open_pending(SessionDisk::existing(&dir).unwrap().prepare()).unwrap();
        let (mut back, grants) = docs(&dir, &store);
        back.restore().unwrap();
        back.restore().unwrap();
        assert!(grants.names().is_empty());
        assert_eq!(back.with(|s| s.open_documents().len()), 3);
        assert_eq!(back.with(|s| s.active().unwrap().to_owned()), id);
        assert_eq!(back.with(|s| s.unsaved()), 3, "no file that this solve reaches has any of them");
        assert_eq!(read(&back, &id).get("contents"), Some(&text("// never run")));
        assert_eq!(back.with(|s| s.preferences().unwrap().to_owned()), "{}");
        let tabs = back.capture(|| None).unwrap();
        let mut clean: Vec<_> = tabs.snapshot().tabs.iter().filter(|t| t.name.is_some()).collect();
        clean.sort_by_key(|t| t.contents.clone());
        assert_eq!(clean.len(), 2);
        for (t, body) in clean.iter().zip(["private-one", "private-two"]) {
            assert_eq!(t.name.as_deref(), Some("same.6cs"));
            assert_eq!(t.contents.as_slice(), body.as_bytes());
            assert_eq!(read(&back, &t.id).get("file"), Some(&Value::Null));
            assert!(back.save(&t.id).is_err());
        }
    }
}

#[test]
fn private_recovery_is_not_an_external_grant() {
    let tmp = Temp::new();
    let layer = tmp.create();
    let (mut d, _) = docs(&tmp.solve(), layer.store());
    d.restore().unwrap();
    add(&mut d, "one");
    select(&d);
    let snap = d.capture(|| None).unwrap();
    assert!(snap.reserve(&tmp.saves().join("another"), admission::SOLVE.single).is_err());
    let a = snap.checkpoint(None, &mut |_| {}, &run()).unwrap();
    let b = snap.checkpoint(None, &mut |_| {}, &run()).unwrap();
    assert_ne!(a.name(), b.name());
    assert!(tmp.saves().join(a.name()).is_file());
    assert!(a.verify(&run()).is_ok());
    fs::write(tmp.saves().join(a.name()), b"cut").unwrap();
    assert!(a.verify(&run()).is_err());
    assert!(a.select(&run()).is_err());
    assert!(b.verify(&run()).is_ok());
}

#[test]
fn failed_or_late_selection_keeps_the_previous_generation() {
    let tmp = Temp::new();
    let layer = tmp.create();
    let (mut d, _) = docs(&tmp.solve(), layer.store());
    d.restore().unwrap();
    let id = add(&mut d, "first");
    select(&d);
    let path = tmp.saves().join("recovery.json");
    let first = fs::read(&path).unwrap();
    d.with(|s| s.edit(&id, b"second")).unwrap();
    let captured = d.capture(|| None).unwrap();
    let mut stopped = run();
    assert!(captured
        .checkpoint(
            None,
            &mut |p| if p.phase == Phase::Verify {
                stopped.store(true, Ordering::Release)
            },
            &stopped
        )
        .is_err());
    stopped = run();
    on_points(Some(Box::new(|p| p != Point::Syncs)));
    let failed = captured.checkpoint(None, &mut |_| {}, &stopped);
    on_points(None);
    assert!(failed.is_err());
    let later = captured.checkpoint(None, &mut |_| {}, &stopped).unwrap();
    d.with(|s| s.edit(&id, b"third")).unwrap();
    assert!(later.select(&run()).is_err());
    assert_eq!(fs::read(&path).unwrap(), first);
    let (again, _) = docs(&tmp.solve(), layer.store());
    again.restore().unwrap();
    assert_eq!(read(&again, &id).get("contents"), Some(&text("first")));
    assert_eq!(read(&d, &id).get("contents"), Some(&text("third")));
}

#[test]
fn restart_selects_once_and_empty_retires_stale_native_drafts() {
    let tmp = Temp::new();
    let layer = tmp.create();
    let (mut d, _) = docs(&tmp.solve(), layer.store());
    d.restore().unwrap();
    let id = add(&mut d, "old log");
    d.exit().unwrap();
    d.with(|s| s.edit(&id, b"current")).unwrap();
    select(&d);
    d.with(|s| s.edit(&id, b"newer unselected")).unwrap();
    d.capture(|| None).unwrap().checkpoint(None, &mut |_| {}, &run()).unwrap();
    drop((d, layer));
    let store = JournalStore::open(Box::new(FsDisk::new(&tmp.solve()).unwrap())).unwrap();
    let layer = CommandLayer::open(common::kernel(), Table::h08(), Secret::fixed([9; 32]), store).unwrap();
    let journal = fs::read(tmp.solve().join("journal")).unwrap();
    let (mut again, _) = docs(&tmp.solve(), layer.store());
    again.restore().unwrap();
    again.restore().unwrap();
    assert_eq!(again.with(|s| s.open_documents().len()), 1);
    assert_eq!(read(&again, &id).get("contents"), Some(&text("current")));
    assert_eq!(fs::read(tmp.solve().join("journal")).unwrap(), journal);
    again.close(&id, true).unwrap();
    select(&again);
    let (back, _) = docs(&tmp.solve(), layer.store());
    back.restore().unwrap();
    assert!(back.with(|s| s.open_documents().is_empty()));
    fs::write(tmp.saves().join("recovery.json"), b"cut").unwrap();
    let (bad, _) = docs(&tmp.solve(), layer.store());
    assert!(bad.restore().is_err());
    assert!(bad.with(|s| s.open_documents().is_empty()));
    assert_eq!(fs::read(tmp.saves().join("recovery.json")).unwrap(), b"cut");
}

#[test]
fn pending_and_foreign_openings() {
    let tmp = Temp::new();
    drop(tmp.create());
    let pending = SessionDisk::existing(&tmp.solve()).unwrap().prepare();
    let pending_store = JournalStore::open_pending(pending.clone()).unwrap();
    let (d, _) = docs(&tmp.solve(), &pending_store);
    d.restore().unwrap();
    assert!(d.capture(|| None).unwrap().checkpoint(None, &mut |_| {}, &run()).is_err());
    assert!(!tmp.saves().exists());
    drop((d, pending_store, pending));
    let second = Temp::new();
    let k = common::kernel();
    let store = JournalStore::create(Box::new(FsDisk::new(&second.solve()).unwrap())).unwrap();
    let mut layer = CommandLayer::new(
        k.clone(),
        Table::h08(),
        Secret::fixed([8; 32]),
        store,
        "another",
        k.solved(),
        ProtectedSet::none(),
    );
    layer.run_handed_out(vec!["0".repeat(64)], "{}\n", None);
    let (mut docs2, _) = docs(&second.solve(), layer.store());
    docs2.restore().unwrap();
    add(&mut docs2, "foreign");
    select(&docs2);
    fs::create_dir(tmp.saves()).unwrap();
    for file in fs::read_dir(second.saves()).unwrap().flatten() {
        fs::copy(file.path(), tmp.saves().join(file.file_name())).unwrap();
    }
    let store = JournalStore::open(Box::new(FsDisk::new(&tmp.solve()).unwrap())).unwrap();
    let (back, _) = docs(&tmp.solve(), &store);
    assert!(back.restore().is_err());
    assert!(back.with(|s| s.open_documents().is_empty()));
}

#[test]
fn stopped_restart_and_native_transition() {
    let tmp = Temp::new();
    let layer = tmp.create();
    let (mut d, _) = docs(&tmp.solve(), layer.store());
    d.restore().unwrap();
    let id = add(&mut d, "first");
    select(&d);
    let (mut next, _) = docs(&tmp.solve(), layer.store());
    let stop = AtomicBool::new(true);
    assert!(next.restore_stoppable(None, &stop).is_err());
    assert!(next.with(|s| s.open_documents().is_empty()));
    next.restore().unwrap();
    next.with(|s| s.edit(&id, b"native")).unwrap();
    next.exit().unwrap();
    // The same verified selection is made by the exit coordinator even
    // when a native log fits again.
    select(&next);
    let (back, _) = docs(&tmp.solve(), layer.store());
    back.restore().unwrap();
    assert_eq!(read(&back, &id).get("contents"), Some(&text("native")));
    let selected = json::parse(&fs::read(tmp.saves().join("recovery.json")).unwrap()).unwrap();
    let selected = tmp.saves().join(selected.get("file").unwrap().as_str().unwrap());
    fs::write(selected, b"cut").unwrap();
    let (bad, _) = docs(&tmp.solve(), layer.store());
    assert!(bad.restore().is_err());
    assert!(bad.with(|s| s.open_documents().is_empty()));
}

#[test]
fn selection_rechecks_in_the_naming_turn() {
    let tmp = Temp::new();
    let layer = tmp.create();
    let (mut d, _) = docs(&tmp.solve(), layer.store());
    d.restore().unwrap();
    let id = add(&mut d, "initial");
    select(&d);
    let old = fs::read(tmp.saves().join("recovery.json")).unwrap();
    let point = d.capture(|| None).unwrap().checkpoint(None, &mut |_| {}, &run()).unwrap();
    on_points(Some(Box::new(move |p| {
        if p == Point::Names {
            d.with(|s| s.edit(&id, b"changed")).unwrap();
        }
        true
    })));
    let done = point.select(&run());
    on_points(None);
    assert!(done.is_err());
    assert_eq!(fs::read(tmp.saves().join("recovery.json")).unwrap(), old);
}

// ----- file.session.backup over the real capture, places and writer -----

/// The document service as a host gives it to the layer: its handle of the documents, and the backup over one capture.
struct Host<D> {
    docs: D,
    shared: SharedDocuments,
    /// The one folder that the solver opened, by the name of its grant.
    folder: (String, PathBuf),
    /// Says that the writer reads its file back, and waits for a word.
    turn: Option<(Sender<()>, Receiver<()>)>,
}

fn texts_of(capture: &Capture) -> TextsMoment {
    TextsMoment { journal: capture.journal(), workspace: None, documents: capture.generation() }
}

impl<D: Documents> Documents for Host<D> {
    fn create(&mut self, kind: DocumentKind) -> Result<Value, Error> {
        self.docs.create(kind)
    }
    fn open(&mut self, file: &str) -> Result<Value, Error> {
        self.docs.open(file)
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
    fn reserve(&mut self, format: LogFormat, destination: &str) -> Result<Reserved, Error> {
        self.docs.reserve(format, destination)
    }
    fn export_reserved(&mut self, reserved: &Reserved) -> Result<Value, Error> {
        self.docs.export_reserved(reserved)
    }
    fn import_plan(&mut self, checked: &CheckedFile) -> Result<ImportPlan, Error> {
        self.docs.import_plan(checked)
    }
    fn checkpoint(&mut self) -> Result<String, Error> {
        self.docs.checkpoint()
    }
    fn exit(&mut self) -> Result<Value, Error> {
        self.docs.exit()
    }
    fn backup_ready(&self) -> Result<(), Error> {
        Ok(())
    }
    fn backup_moment(&self) -> Result<TextsMoment, Error> {
        self.shared.capture(|| None).map(|capture| texts_of(&capture))
    }
    fn reserve_backup(&mut self, _solve: &SolveMoment, destination: &str) -> Result<(TextsMoment, Reserved), Error> {
        let (folder, name) = destination.split_once('/').unwrap();
        if folder != self.folder.0 {
            return Err(Error::new(code::NOT_GRANTED, "the folder is not open"));
        }
        let capture = self.shared.capture(|| None)?;
        let writer = capture.reserve(&self.folder.1.join(name), admission::SOLVE.single)?;
        Ok((texts_of(&capture), Reserved::new(writer)))
    }
    fn backup_reserved(
        &mut self,
        reserved: &Reserved,
        stop: &AtomicBool,
        decide: &mut dyn FnMut() -> bool,
    ) -> BackupEnd {
        let Some(writer) = reserved.take().and_then(|held| held.downcast::<Writer>().ok()) else {
            return BackupEnd::NotPublished(Error::new(code::BY_USER, "stopped before it began"));
        };
        let mut told = false;
        let progress = &mut |p: c600_session::persist::backup::Progress| {
            if let Some((says, word)) = self.turn.as_ref().filter(|_| p.phase == Phase::Verify && !told) {
                told = true;
                let _ = says.send(());
                let _ = word.recv();
            }
        };
        let value = |m| json::parse(&c600_session::persist::codec::canonical(&m)).unwrap();
        match writer.write(None, progress, stop, || decide()) {
            Publication::NotPublished(error) => BackupEnd::NotPublished(error),
            Publication::Published(manifest) => BackupEnd::Published(value(manifest)),
            Publication::DurabilityUncertain(manifest, error) => BackupEnd::Uncertain(value(manifest), error),
            Publication::Unknown(error) => BackupEnd::Unknown(error),
        }
    }
}

/// The row's own contract over the real parts: the reservation of its admission is the only one and is never in its own
/// way; the file holds the moment of the admission while the solver goes on; a stop leaves the file that was there; and an
/// action that got no note is named as one without, and stops no backup.
#[test]
fn the_row_backs_up_the_moment_of_its_admission_to_its_one_place() {
    let tmp = Temp::new();
    let mut layer = tmp.create();
    let mut shell = Shell::new(Secret::fixed([7; 32]), "solver");
    let (mut d, files) = docs(&tmp.solve(), layer.store());
    d.restore().unwrap();
    let out = tmp.0.join("out");
    fs::create_dir(&out).unwrap();
    let folder = (files.grant(&out).unwrap(), out.clone());
    let ((says, said), (go, word)) = (channel(), channel());
    let end = Arc::new(JobEnd::default());
    let worker = d.worker(end.clone());
    let host = Host { docs: d.clone(), shared: d.clone(), folder: folder.clone(), turn: None };
    layer.set_documents(Box::new(host));
    layer
        .set_document_worker(Box::new(Host { docs: worker, shared: d.clone(), folder, turn: Some((says, word)) }), end);
    let id = add(&mut d, "old");
    // A script's name, so that a Save As may ask for the same place.
    let target = format!("{}/a.6cs", files.names()[0]);
    let args = object([("session", text("here")), ("destination", text(&target))]);
    let protect =
        |orbit: i64| object([("orbits", Value::Array(vec![Value::Int(orbit)])), ("confirm", Value::Bool(true))]);
    let mut press = |layer: &mut CommandLayer<JournalStore>, row: &str, args: Value| -> Receipt {
        shell.invoke(layer, row, args).unwrap()
    };
    let layer = Mutex::new(layer);
    let wait = |started: &Receipt| -> Status {
        let end = Instant::now() + Duration::from_secs(60);
        loop {
            let mut layer = layer.lock().unwrap();
            layer.run_jobs();
            let status = layer.kernel_outcome(&Caller::Shell, &started.command, &started.request).status;
            if !matches!(status, Status::Running(_)) {
                return status;
            }
            drop(layer);
            assert!(Instant::now() < end, "the backup does not end");
            std::thread::sleep(Duration::from_millis(1));
        }
    };
    let act = |status: Status| assert!(matches!(status, Status::Completed(_)), "{status:?}");
    act(press(&mut layer.lock().unwrap(), "protection.orbit.set", protect(1)).status);
    layer.lock().unwrap().set_wall_clock(|| UNIX_EPOCH - Duration::from_secs(1));
    act(press(&mut layer.lock().unwrap(), "protection.orbit.set", protect(2)).status);

    let started = press(&mut layer.lock().unwrap(), BACKUP_ROW, args.clone());
    let Status::Running(job) = started.status else { panic!("{:?}", started.status) };
    layer.lock().unwrap().run_jobs();
    said.recv_timeout(Duration::from_secs(60)).unwrap();
    // It has its place, so nothing else gets it, and the solver goes on.
    let refused = d.save_as(&id, &target).unwrap_err();
    assert!(refused.detail.contains("in use by another"), "{refused:?}");
    let second = press(&mut layer.lock().unwrap(), BACKUP_ROW, args.clone()).status;
    assert_eq!(second.code(), Some(code::LANE_FULL), "one at a time");
    d.with(|s| s.edit(&id, b"new")).unwrap();
    act(press(&mut layer.lock().unwrap(), "protection.orbit.set", protect(3)).status);
    go.send(()).unwrap();
    act(wait(&started));
    let result = layer.lock().unwrap().backup_result(job).unwrap().clone();
    assert_eq!(result.get("publication"), Some(&text("published")));
    assert!(!layer.lock().unwrap().backup_is_current(job), "the solver went on");
    assert_eq!(d.with(|s| s.unsaved()), 1, "a backup saves no document");
    let (basis, manifest) = (result.get("basis").unwrap(), result.get("manifest").unwrap().get("payload").unwrap());
    let saved = manifest.get("saved").unwrap();
    assert_eq!((basis.get("order"), saved.get("order")), (Some(&Value::Int(2)), Some(&text("2"))));
    assert_eq!(saved.get("protected"), Some(&Value::Array(vec![text("2")])));
    assert_eq!(manifest.get("missing_notes"), Some(&Value::Array(vec![text("2")])));
    let first = fs::read(out.join("a.6cs")).unwrap();
    let (dir, k) = (tmp.0.join("back"), common::kernel());
    fs::create_dir(&dir).unwrap();
    Backup::new(&k, None, &Fs::default()).unpack(&out.join("a.6cs"), &dir, &mut |_| {}, &run()).unwrap();
    let store = JournalStore::open_pending(SessionDisk::existing(&dir).unwrap().prepare()).unwrap();
    let (back, _) = docs(&dir, &store);
    back.restore().unwrap();
    assert_eq!(read(&back, &id).get("contents"), Some(&text("old")));

    // The place is free again. A stop leaves the file that is there, and nothing beside it.
    let started = press(&mut layer.lock().unwrap(), BACKUP_ROW, args.clone());
    let Status::Running(job) = started.status else { panic!("{:?}", started.status) };
    layer.lock().unwrap().run_jobs();
    said.recv_timeout(Duration::from_secs(60)).unwrap();
    act(press(&mut layer.lock().unwrap(), "job.stop", object([("job", Value::Int(job as i64))])).status);
    assert_eq!(wait(&started), Status::Cancelled(CancelReason::ByUser));
    go.send(()).unwrap();

    // The next one waits for the thread of the stopped one, and nothing follows it.
    let started = loop {
        let started = press(&mut layer.lock().unwrap(), BACKUP_ROW, args.clone());
        match started.status.code() {
            Some(code::LANE_FULL) => std::thread::sleep(Duration::from_millis(1)),
            _ => break started,
        }
    };
    let Status::Running(job) = started.status else { panic!("{:?}", started.status) };
    assert_eq!(fs::read(out.join("a.6cs")).unwrap(), first);
    while said.try_recv().is_err() {
        layer.lock().unwrap().run_jobs();
        std::thread::sleep(Duration::from_millis(1));
    }
    go.send(()).unwrap();
    act(wait(&started));
    assert!(layer.lock().unwrap().backup_is_current(job));
    assert_ne!(fs::read(out.join("a.6cs")).unwrap(), first);
    assert_eq!(fs::read_dir(&out).unwrap().count(), 1, "no part of the stopped one stays");

    // An action before the writer began: the backup is of its admission all the same, and not of the solve as it is now.
    let last = fs::read(out.join("a.6cs")).unwrap();
    let started = press(&mut layer.lock().unwrap(), BACKUP_ROW, args.clone());
    let Status::Running(job) = started.status else { panic!("{:?}", started.status) };
    act(press(&mut layer.lock().unwrap(), "protection.orbit.set", protect(1)).status);
    while said.try_recv().is_err() {
        layer.lock().unwrap().run_jobs();
        std::thread::sleep(Duration::from_millis(1));
    }
    go.send(()).unwrap();
    act(wait(&started));
    assert!(!layer.lock().unwrap().backup_is_current(job), "the solver went on");
    assert_eq!(fs::read(out.join("a.6cs")).unwrap(), last, "nothing was done between the two admissions");
}

// ----- where the documents' files are, over a restart -----
//
// 1. A text of the solver must never be lost or written over because its folder is gone, its file was changed by another
//    program or another window, or the program stopped between the save of a file and the exit.
// 2. The path of a folder must never stand anywhere but in `saves/places.json`: in no log, no backup and no texts.
// 3. A place that does not read, or that is of other texts, must never keep a text away or give it a file of another name.
// 4. "Saved" must never stand at a text that is in no file which the session reaches.

/// A solve and a folder of documents, `secret-place/scripts`, beside it.
struct Desk {
    layer: CommandLayer<JournalStore>,
    tmp: Temp,
}
impl Desk {
    fn new() -> Self {
        let tmp = Temp::new();
        let layer = tmp.create();
        fs::create_dir_all(tmp.0.join("secret-place/scripts")).unwrap();
        Self { layer, tmp }
    }
    fn folder(&self) -> PathBuf {
        self.tmp.0.join("secret-place/scripts")
    }
    fn file(&self) -> PathBuf {
        self.folder().join("a.6cs")
    }
    fn on_disk(&self) -> String {
        fs::read_to_string(self.file()).unwrap()
    }
    /// The session's documents as a start of the program finds them.
    fn start(&self) -> (SharedDocuments, Folders) {
        let (docs, folders) = docs(&self.tmp.solve(), self.layer.store());
        docs.restore().unwrap();
        (docs, folders)
    }
    /// A session that opened `a.6cs` with the text `one` and ended with `text` in its tab.
    fn left(&self, text: &str) {
        fs::write(self.file(), b"one").unwrap();
        let (mut docs, folders) = self.start();
        let grant = folders.grant(&self.folder()).unwrap();
        docs.open(&format!("{grant}/a.6cs")).unwrap();
        docs.with(|s| s.edit("scripts/a.6cs", text.as_bytes())).unwrap();
        docs.exit().unwrap();
    }
}

/// The contents, the file, whether it is unsaved, and what is told of its place.
fn stands(d: &SharedDocuments, id: &str) -> (String, Option<String>, bool, Option<String>) {
    let doc = read(d, id);
    let word = |key: &str| doc.get(key).and_then(Value::as_str).map(str::to_owned);
    let place = doc.get("place").and_then(|p| p.get("state")).and_then(Value::as_str).map(str::to_owned);
    (word("contents").unwrap(), word("file"), doc.get("dirty") == Some(&Value::Bool(true)), place)
}
fn stand(
    contents: &str,
    file: Option<&str>,
    dirty: bool,
    place: Option<&str>,
) -> (String, Option<String>, bool, Option<String>) {
    (contents.to_owned(), file.map(str::to_owned), dirty, place.map(str::to_owned))
}
const FILE: Option<&str> = Some("scripts/a.6cs");

#[test]
fn a_document_has_its_file_again_after_a_restart() {
    let desk = Desk::new();
    desk.left("one");
    let (mut docs, folders) = desk.start();
    assert_eq!(folders.names(), ["scripts"], "the folder is open again");
    assert_eq!(stands(&docs, "a.6cs"), stand("one", FILE, false, None));
    // The same file goes to its tab, and a save writes the file.
    let again = docs.open("scripts/a.6cs").unwrap();
    assert_eq!((again.get("document"), again.get("made")), (Some(&text("a.6cs")), Some(&Value::Bool(false))));
    docs.with(|s| s.edit("a.6cs", b"two")).unwrap();
    docs.save("a.6cs").unwrap();
    assert_eq!(desk.on_disk(), "two");
    // An unsaved text comes back unsaved, with the file that it is not in.
    docs.with(|s| s.edit("a.6cs", b"three")).unwrap();
    docs.exit().unwrap();
    drop((docs, folders));
    let (mut docs, _) = desk.start();
    assert_eq!(stands(&docs, "a.6cs"), stand("three", FILE, true, None));
    assert_eq!(desk.on_disk(), "two");
    docs.save("a.6cs").unwrap();
    assert_eq!(desk.on_disk(), "three");
}

#[test]
fn a_folder_that_is_gone_keeps_the_text_and_is_found_again() {
    let desk = Desk::new();
    desk.left("two");
    let away = desk.tmp.0.join("away");
    fs::rename(desk.folder(), &away).unwrap();
    for _ in 0..2 {
        let (mut docs, folders) = desk.start();
        assert_eq!(folders.names(), Vec::<String>::new());
        assert_eq!(stands(&docs, "a.6cs"), stand("two", None, true, Some("folder")));
        let told = read(&docs, "a.6cs").get("place").unwrap().canonical();
        assert!(told.contains("secret-place") && told.contains("scripts"), "the folder is named: {told}");
        assert!(docs.save("a.6cs").is_err());
        assert!(docs.close("a.6cs", false).is_err(), "it does not close as if it were saved");
        docs.exit().unwrap();
    }
    // It comes back while the program runs: the file goes to its tab and not into a second one.
    let (mut docs, folders) = desk.start();
    fs::rename(&away, desk.folder()).unwrap();
    let grant = folders.grant(&desk.folder()).unwrap();
    let opened = docs.open(&format!("{grant}/a.6cs")).unwrap();
    assert_eq!((opened.get("document"), opened.get("made")), (Some(&text("a.6cs")), Some(&Value::Bool(false))));
    assert_eq!(stands(&docs, "a.6cs"), stand("two", FILE, true, None));
    drop((docs, folders));
    // And so it does at the next start.
    let (docs, _) = desk.start();
    assert_eq!(stands(&docs, "a.6cs"), stand("two", FILE, true, None));
}

#[test]
fn a_file_that_changed_or_went_keeps_both_texts() {
    for (left, there) in [("one", Some("another's")), ("two", Some("another's")), ("two", None)] {
        let desk = Desk::new();
        desk.left(left);
        match there {
            Some(other) => fs::write(desk.file(), other).unwrap(),
            None => fs::remove_file(desk.file()).unwrap(),
        }
        let (mut docs, _) = desk.start();
        let note = if there.is_some() { "changed" } else { "file" };
        assert_eq!(stands(&docs, "a.6cs"), stand(left, FILE, true, Some(note)));
        if let Some(other) = there {
            unwritten(&desk, &mut docs, left, other);
        } else {
            docs.save("a.6cs").unwrap();
            assert_eq!((desk.on_disk().as_str(), stands(&docs, "a.6cs")), (left, stand(left, FILE, false, None)));
        }
    }
    // The text that the session holds may be what the other program wrote.
    let desk = Desk::new();
    desk.left("two");
    fs::write(desk.file(), "two").unwrap();
    assert_eq!(stands(&desk.start().0, "a.6cs"), stand("two", FILE, false, None));
}

/// Two windows are two programs, each with places of its own.
#[test]
fn a_save_never_writes_over_what_another_window_saved() {
    let desk = Desk::new();
    fs::write(desk.file(), b"one").unwrap();
    let mut windows = [(); 2].map(|()| {
        let (mut docs, folders) = desk.start();
        folders.grant(&desk.folder()).unwrap();
        docs.open("scripts/a.6cs").unwrap();
        docs
    });
    for (docs, body) in windows.iter_mut().zip(["first", "second"]) {
        docs.with(|s| s.edit("scripts/a.6cs", body.as_bytes())).unwrap();
    }
    windows[0].save("scripts/a.6cs").unwrap();
    assert_eq!(windows[1].save("scripts/a.6cs").unwrap_err().code, code::CONFIRMATION_REQUIRED);
    assert_eq!(desk.on_disk(), "first");
    assert_eq!(stands(&windows[1], "scripts/a.6cs"), stand("second", FILE, true, Some("changed")));
    // The same text in the file is no change.
    windows[1].with(|s| s.edit("scripts/a.6cs", b"first")).unwrap();
    windows[1].save("scripts/a.6cs").unwrap();
    assert_eq!(stands(&windows[1], "scripts/a.6cs"), stand("first", FILE, false, None));
}

/// The program stops after a save of the file and before the next selection of the texts, or between the places and it.
#[test]
fn a_crash_between_the_file_and_the_texts_loses_neither() {
    let desk = Desk::new();
    desk.left("two");
    {
        let (mut docs, _) = desk.start();
        docs.with(|s| s.edit("a.6cs", b"three")).unwrap();
        docs.save("a.6cs").unwrap();
    }
    let (mut docs, _) = desk.start();
    assert_eq!(stands(&docs, "a.6cs"), stand("two", FILE, true, Some("changed")));
    assert!(docs.save("a.6cs").is_err());
    assert_eq!(desk.on_disk(), "three");
    drop(docs);

    // Places that do not read, are of other texts, or name another file, give no file and keep no text away.
    let places = desk.tmp.saves().join("places.json");
    let kept = fs::read_to_string(&places).unwrap();
    for (what, body) in [
        ("cut", kept[..kept.len() / 2].to_owned()),
        ("empty", String::new()),
        ("other", kept.replace("a.6cs", "b.6cs")),
        ("none", "{}".to_owned()),
    ] {
        fs::write(&places, body).unwrap();
        let (docs, folders) = desk.start();
        assert_eq!(folders.names(), Vec::<String>::new(), "{what}");
        assert_eq!(stands(&docs, "a.6cs"), stand("two", None, true, Some("unknown")), "{what}");
    }
    fs::remove_file(&places).unwrap();
    assert_eq!(stands(&desk.start().0, "a.6cs"), stand("two", None, true, Some("unknown")));
}

/// The places are only a hint: where their file cannot be written, the texts are kept all the same.
#[test]
fn places_that_cannot_be_written_hold_no_text_back() {
    let desk = Desk::new();
    desk.left("two");
    let (docs, _) = desk.start();
    let places = desk.tmp.saves().join("places.json");
    fs::remove_file(&places).unwrap();
    fs::create_dir(&places).unwrap();
    docs.with(|s| s.edit("a.6cs", b"three")).unwrap();
    select(&docs);
    drop(docs);
    assert_eq!(stands(&desk.start().0, "a.6cs"), stand("three", None, true, Some("unknown")));
}

/// The selection does not read, and the solver opens another file of the same name before the texts are recovered. The places
/// beside them are those of the texts: what was opened does not get the file that one of these had.
#[test]
fn a_document_that_was_open_at_a_recovery_gets_no_file_of_a_recovered_one() {
    let desk = Desk::new();
    desk.left("two");
    let other = desk.tmp.0.join("secret-place/other");
    fs::create_dir_all(&other).unwrap();
    fs::write(other.join("a.6cs"), b"one").unwrap();
    fs::write(desk.tmp.saves().join("recovery.json"), b"cut").unwrap();
    let (mut docs, folders) = docs(&desk.tmp.solve(), desk.layer.store());
    assert!(docs.restore().is_err());
    let grant = folders.grant(&other).unwrap();
    docs.open(&format!("{grant}/a.6cs")).unwrap();
    docs.recover().unwrap();
    assert_eq!(texts(&docs).len(), 2);
    drop((docs, folders));
    let (docs, _) = desk.start();
    let ids: Vec<_> = docs.with(|s| s.open_documents().into_iter().map(str::to_owned).collect());
    let shown: Vec<_> = ids.iter().map(|id| stands(&docs, id)).collect();
    assert!(shown.contains(&stand("one", None, true, Some("unknown"))), "{shown:?}");
}

#[test]
fn a_file_that_another_solve_has_open_stays_there() {
    let desk = Desk::new();
    desk.left("two");
    let other = Temp::new();
    let theirs = other.create();
    let places = Places::default();
    let (mut first, folders) = unshared(&other.solve(), theirs.store());
    first.set_places(places.clone());
    let mut first = SharedDocuments::new(first);
    first.restore().unwrap();
    folders.grant(&desk.folder()).unwrap();
    first.open("scripts/a.6cs").unwrap();
    let (mut second, _) = unshared(&desk.tmp.solve(), desk.layer.store());
    second.set_places(places);
    let second = SharedDocuments::new(second);
    second.restore().unwrap();
    assert_eq!(stands(&second, "a.6cs"), stand("two", None, true, Some("held")));
    assert_eq!(stands(&first, "scripts/a.6cs"), stand("one", FILE, false, None));
}

/// Every file below `folder` whose bytes hold `word`, by its name.
fn naming(folder: &Path, word: &str) -> Vec<String> {
    let mut found = vec![];
    for entry in fs::read_dir(folder).unwrap().map(Result::unwrap) {
        if entry.path().is_dir() {
            found.extend(naming(&entry.path(), word));
        } else if entry.file_name() == "lock" {
            // A running session's lock does not read, and has nothing in it.
        } else if fs::read(entry.path()).unwrap().windows(word.len()).any(|w| w == word.as_bytes()) {
            found.push(entry.file_name().into_string().unwrap());
        }
    }
    found
}

#[test]
fn the_path_of_a_folder_stands_in_no_log_and_no_backup() {
    let desk = Desk::new();
    desk.left("two");
    let (mut docs, _) = desk.start();
    docs.save(SESSION_DOCUMENT).unwrap();
    docs.export(LogFormat::Log, "scripts/out.c600log").unwrap();
    select(&docs);
    assert_eq!(naming(&desk.tmp.solve(), "secret-place"), ["places.json"]);
    assert_eq!(naming(&desk.folder(), "secret-place"), Vec::<String>::new());
    // A backup of the running session and one of its folder, each unpacked.
    let kernel = common::kernel();
    let target = desk.tmp.0.join("backup");
    let capture = docs.capture(|| None).unwrap();
    let writer = capture.reserve(&target, admission::SOLVE.single).unwrap();
    assert!(matches!(writer.write(None, &mut |_| {}, &run(), || true), Publication::Published(_)));
    let dir = desk.tmp.0.join("unpacked");
    fs::create_dir(&dir).unwrap();
    Backup::new(&kernel, None, &Fs::default()).unpack(&target, &dir, &mut |_| {}, &run()).unwrap();
    assert_eq!(naming(&dir, "secret-place"), Vec::<String>::new());
    assert!(!naming(&dir, "two").is_empty(), "the text is in it");
    drop(docs);
    // The solve that a backup makes has the text, and no file and no folder of this machine.
    let store = JournalStore::open_pending(SessionDisk::existing(&dir).unwrap().prepare()).unwrap();
    let (back, folders) = self::docs(&dir, &store);
    back.restore().unwrap();
    assert_eq!(folders.names(), Vec::<String>::new());
    assert_eq!(stands(&back, "a.6cs"), stand("two", None, true, Some("unknown")));
}

// ----- the choice between a document's text and its file's -----
//
// 1. A newer file must never be written over by a Save, or by a Save As onto the document's own file however that is asked,
//    before the solver had its text beside the tab's and kept the tab's.
// 2. No text must be gone when the program stops between the choice and the write: the choice writes no file, and what the
//    session keeps changes only with its next selection of the texts.
// 3. A choice must never reach another document, another opening of the same one, or another text than it was made for.
// 4. A file that changed again since it was shown must never be taken, or written over, as the one that was shown.
// 5. A file that is no text, or that does not read, must never be taken as a text or given up unseen.

/// No save writes over the file, which has the text `other`, and the tab keeps `left`.
fn unwritten(desk: &Desk, docs: &mut SharedDocuments, left: &str, other: &str) {
    let saves: [(&str, fn(&mut SharedDocuments) -> Result<Value, Error>); 3] = [
        ("a save", |docs| docs.save("a.6cs")),
        ("a save as that asks", |docs| docs.asking(|| docs.clone().save_as("a.6cs", "scripts/a.6cs"))),
        ("a save as that replaces", |docs| docs.save_as("a.6cs", "scripts/a.6cs")),
    ];
    for (what, save) in saves {
        assert_eq!(save(docs).unwrap_err().code, code::CONFIRMATION_REQUIRED, "{what}");
        assert_eq!(desk.on_disk(), other, "{what}");
        assert_eq!(stands(docs, "a.6cs"), stand(left, FILE, true, Some("changed")), "{what}");
    }
}

/// The document as the solver is shown it: its mark, and the digest and the text of its file.
fn shown(docs: &SharedDocuments, id: &str) -> (Value, String, Option<String>) {
    let answer = docs.on_disk(id).unwrap();
    let disk = answer.get("disk").unwrap();
    let contents = disk.get("contents").unwrap().as_str().map(str::to_owned);
    let sha256 = disk.get("sha256").unwrap().as_str().unwrap().to_owned();
    (docs.with(|s| s.mark(id)).unwrap(), sha256, contents)
}

/// The session has `two`, and another program wrote `theirs` into the file since.
fn parted() -> (Desk, SharedDocuments) {
    let desk = Desk::new();
    desk.left("two");
    fs::write(desk.file(), "theirs").unwrap();
    let (docs, _) = desk.start();
    (desk, docs)
}

#[test]
fn the_solver_has_both_texts_and_keeps_one_or_takes_the_other() {
    // The tab's: the file is written by the save, and not by the choice.
    let (desk, mut docs) = parted();
    let (mark, sha256, contents) = shown(&docs, "a.6cs");
    assert_eq!(contents.as_deref(), Some("theirs"));
    assert_eq!(stands(&docs, "a.6cs"), stand("two", FILE, true, Some("changed")), "a look decides nothing");
    unwritten(&desk, &mut docs, "two", "theirs");
    docs.choose(&mark, &sha256, Version::Text).unwrap();
    assert_eq!((desk.on_disk().as_str(), stands(&docs, "a.6cs")), ("theirs", stand("two", FILE, true, None)));
    docs.save("a.6cs").unwrap();
    assert_eq!((desk.on_disk().as_str(), stands(&docs, "a.6cs")), ("two", stand("two", FILE, false, None)));

    // The file's: it is another text of the document, and nothing is left to be saved.
    let (desk, mut docs) = parted();
    let (mark, sha256, _) = shown(&docs, "a.6cs");
    docs.choose(&mark, &sha256, Version::File).unwrap();
    assert_eq!((desk.on_disk().as_str(), stands(&docs, "a.6cs")), ("theirs", stand("theirs", FILE, false, None)));
    let now = docs.with(|s| s.mark("a.6cs")).unwrap();
    assert_eq!(now.get("number"), mark.get("number"));
    assert_ne!(now.get("edit"), mark.get("edit"));
    docs.with(|s| s.edit("a.6cs", b"three")).unwrap();
    docs.save("a.6cs").unwrap();
    assert_eq!(desk.on_disk(), "three");
}

#[test]
fn a_stop_between_the_choice_and_the_write_loses_neither_text() {
    for version in [Version::Text, Version::File] {
        // The program stops at once: the texts are the ones before the choice, and it is made again.
        let (desk, docs) = parted();
        let (mark, sha256, _) = shown(&docs, "a.6cs");
        docs.choose(&mark, &sha256, version).unwrap();
        drop(docs);
        let (mut docs, _) = desk.start();
        unwritten(&desk, &mut docs, "two", "theirs");
        assert_eq!(shown(&docs, "a.6cs").2.as_deref(), Some("theirs"));

        // The session kept the texts after the choice: it stands, for the file that was shown and no other.
        let (mark, sha256, _) = shown(&docs, "a.6cs");
        docs.choose(&mark, &sha256, version).unwrap();
        docs.exit().unwrap();
        drop(docs);
        let (docs, _) = desk.start();
        let (text, dirty) = if version == Version::Text { ("two", true) } else { ("theirs", false) };
        assert_eq!((desk.on_disk().as_str(), stands(&docs, "a.6cs")), ("theirs", stand(text, FILE, dirty, None)));
        drop(docs);
        fs::write(desk.file(), "newest").unwrap();
        let (mut docs, _) = desk.start();
        unwritten(&desk, &mut docs, text, "newest");
    }
}

#[test]
fn a_choice_is_for_one_text_of_one_document() {
    for version in [Version::Text, Version::File] {
        let (desk, mut docs) = parted();
        fs::write(desk.folder().join("b.6cs"), "b").unwrap();
        docs.open("scripts/b.6cs").unwrap();
        docs.with(|s| s.edit("scripts/b.6cs", b"b's own")).unwrap();
        let (mark, sha256, _) = shown(&docs, "a.6cs");
        let refused = |docs: &SharedDocuments, mark: &Value, what: &str| {
            assert_eq!(docs.choose(mark, &sha256, version).unwrap_err().code, code::REVISION_CHANGED, "{what}");
        };
        // Another document, whose file nobody changed.
        let other = docs.with(|s| s.mark("scripts/b.6cs")).unwrap();
        refused(&docs, &other, "another document");
        assert_eq!(stands(&docs, "scripts/b.6cs"), stand("b's own", Some("scripts/b.6cs"), true, None));
        // The text was changed since.
        docs.with(|s| s.edit("a.6cs", b"three")).unwrap();
        refused(&docs, &mark, "another text");
        assert_eq!(stands(&docs, "a.6cs"), stand("three", FILE, true, Some("changed")));
        // It is another opening of the same name.
        let (mark, ..) = shown(&docs, "a.6cs");
        docs.close("a.6cs", true).unwrap();
        refused(&docs, &mark, "a closed one");
        let id = "scripts/a.6cs";
        docs.open(id).unwrap();
        let (mark, ..) = shown(&docs, id);
        docs.close(id, true).unwrap();
        docs.open(id).unwrap();
        refused(&docs, &mark, "another opening");
        assert_eq!(stands(&docs, id), stand("theirs", FILE, false, None));
        assert_eq!(desk.on_disk(), "theirs");
    }
}

#[test]
fn a_file_that_changed_again_is_shown_again() {
    for version in [Version::Text, Version::File] {
        let (desk, mut docs) = parted();
        let (mark, sha256, _) = shown(&docs, "a.6cs");
        fs::write(desk.file(), "newest").unwrap();
        assert_eq!(docs.choose(&mark, &sha256, version).unwrap_err().code, code::REVISION_CHANGED);
        unwritten(&desk, &mut docs, "two", "newest");
        // Between the choice and the save.
        let (mark, sha256, contents) = shown(&docs, "a.6cs");
        assert_eq!(contents.as_deref(), Some("newest"));
        docs.choose(&mark, &sha256, version).unwrap();
        docs.with(|s| s.edit("a.6cs", b"mine")).unwrap();
        fs::write(desk.file(), "newer still").unwrap();
        unwritten(&desk, &mut docs, "mine", "newer still");
        // It went after it was shown: there is nothing to choose, and nothing to write over.
        let (mark, sha256, _) = shown(&docs, "a.6cs");
        fs::remove_file(desk.file()).unwrap();
        assert_eq!(docs.choose(&mark, &sha256, version).unwrap_err().code, code::REVISION_CHANGED);
        assert_eq!(stands(&docs, "a.6cs"), stand("mine", FILE, true, Some("file")));
        assert_eq!(docs.on_disk("a.6cs").unwrap().get("disk"), Some(&Value::Null));
        docs.save("a.6cs").unwrap();
        assert_eq!(desk.on_disk(), "mine");
    }
    // Another program put the tab's own text there: nothing is left to choose.
    let (desk, docs) = parted();
    fs::write(desk.file(), "two").unwrap();
    docs.on_disk("a.6cs").unwrap();
    assert_eq!(stands(&docs, "a.6cs"), stand("two", FILE, false, None));
}

#[test]
fn a_file_that_is_no_text_is_neither_taken_nor_given_up() {
    let (desk, mut docs) = parted();
    fs::write(desk.file(), [0xff, 0xfe]).unwrap();
    let (mark, sha256, contents) = shown(&docs, "a.6cs");
    assert_eq!(contents, None);
    for version in [Version::Text, Version::File] {
        assert_eq!(docs.choose(&mark, &sha256, version).unwrap_err().code, code::ARGUMENT_FORM);
    }
    assert_eq!(docs.save_as("a.6cs", "scripts/a.6cs").unwrap_err().code, code::CONFIRMATION_REQUIRED);
    assert_eq!(stands(&docs, "a.6cs"), stand("two", FILE, true, Some("changed")));
    docs.save_as("a.6cs", "scripts/mine.6cs").unwrap();
    assert_eq!(stands(&docs, "a.6cs"), stand("two", Some("scripts/mine.6cs"), false, None));
    assert_eq!(fs::read(desk.file()).unwrap(), [0xff, 0xfe]);
}

/// The folder was gone at the start and is open again: a Save As onto the file that the document had is no new file.
#[test]
fn a_file_that_is_found_again_by_a_save_as_is_looked_at_first() {
    for there in ["one", "theirs"] {
        for asks in [true, false] {
            let desk = Desk::new();
            desk.left("two");
            let away = desk.tmp.0.join("away");
            fs::rename(desk.folder(), &away).unwrap();
            let (mut docs, folders) = desk.start();
            assert_eq!(stands(&docs, "a.6cs"), stand("two", None, true, Some("folder")));
            fs::rename(&away, desk.folder()).unwrap();
            fs::write(desk.file(), there).unwrap();
            folders.grant(&desk.folder()).unwrap();
            let mut save = docs.clone();
            let mut save = || save.save_as("a.6cs", "scripts/a.6cs");
            let answer = if asks { docs.asking(save) } else { save() };
            if there == "one" {
                answer.unwrap();
                assert_eq!((desk.on_disk().as_str(), stands(&docs, "a.6cs")), ("two", stand("two", FILE, false, None)));
            } else {
                assert_eq!(answer.unwrap_err().code, code::CONFIRMATION_REQUIRED);
                unwritten(&desk, &mut docs, "two", "theirs");
            }
        }
    }
}
