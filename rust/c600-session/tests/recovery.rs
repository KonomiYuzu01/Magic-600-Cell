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

mod common;
use c600_command::{CommandLayer, DocumentKind, Documents, Secret, Shell, Table, JUMBLE_OFF_ROW, JUMBLE_ON_ROW};
use c600_jumble::{twist::Menu, Context};
use c600_kernel::{
    json::{self, object, Value},
    ProtectedSet,
};
use c600_session::{
    admission,
    command_store::SessionDisk,
    disk::FsDisk,
    documents::{on_points, DocumentStore, Folders, FsFiles, Places, Point, SharedDocuments},
    persist::backup::{Backup, Fs, Phase, Publication},
    Fresh, JournalStore,
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc,
    },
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
        fs::remove_dir_all(&self.0).unwrap();
    }
}
fn run() -> AtomicBool {
    AtomicBool::new(false)
}
fn text(s: &str) -> Value {
    Value::String(s.into())
}
fn docs(folder: &Path, store: &JournalStore) -> (SharedDocuments, Folders) {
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
    (SharedDocuments::new(d), files)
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

#[test]
fn admission_detects_changes_and_releases_edits() {
    let tmp = Temp::new();
    let mut layer = tmp.create();
    let (mut d, _) = docs(&tmp.solve(), layer.store());
    d.restore().unwrap();
    let id = add(&mut d, "old");
    assert!(d
        .capture(|| {
            d.with(|s| s.edit(&id, b"new")).unwrap();
            None
        })
        .is_err());
    assert!(d
        .capture(|| {
            layer.run_handed_out(vec!["1".repeat(64)], "{}\n", None);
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

#[test]
fn backup_without_a_native_session_log() {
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
        assert!(d.session().is_err());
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
        assert_eq!(back.with(|s| s.unsaved()), 1);
        assert_eq!(read(&back, &id).get("contents"), Some(&text("// never run")));
        assert_eq!(back.with(|s| s.preferences().unwrap().to_owned()), "{}");
        let tabs = back.capture(|| None).unwrap();
        let mut clean: Vec<_> = tabs.snapshot().tabs.iter().filter(|t| !t.dirty).collect();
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
