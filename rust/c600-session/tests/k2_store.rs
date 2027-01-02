//! Failing-first regression and step-by-step interruption tests for k2-store.
mod common;

use c600_command::{
    code, draft_args, CommandLayer, DocumentKind, Documents, Error as CmdError, Fate, HeadlessFrames, LogFormat,
    Provenance, RecordValue, RecordWrite, Secret, Shell, Status, Store, Table, Transaction, SESSION_DOCUMENT,
};
use c600_digest::sha256_hex;
use c600_jumble::{twist::Menu, Context};
use c600_kernel::{
    json::{self, object, Value},
    ProtectedSet,
};
use c600_session::{
    admission,
    command_store::SessionDisk,
    disk::{Disk, FsDisk},
    documents::{
        keeper::{Keeping, Kept},
        on_durable_step, on_points, on_sync_directory, DocumentStore, Folders, FsFiles, Places, Point, SharedDocuments,
    },
    fresh::{one_name, watch, Fresh, Rules, Step},
    persist::{
        backup::{Backup, BackupDisk, Capacity, Drafts, Folder, Fs, Meter, Publication, Snapshot, Stream, Tab},
        codec::Json,
    },
    JournalStore, NotOpen,
};
use std::{
    fs::{self, File},
    io::{self, Read, Seek, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::channel,
        Arc, Mutex,
    },
    time::Duration,
};

static SERIAL: Mutex<()> = Mutex::new(());

struct Temp(PathBuf);
impl Temp {
    fn new(tag: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let base = std::env::current_exe().unwrap().parent().unwrap().to_path_buf();
        let path = base.join(format!("k2-store-{tag}-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
    fn empty(&self, name: &str) -> PathBuf {
        let dir = self.file(name);
        fs::create_dir_all(&dir).unwrap();
        dir
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let res = fs::remove_dir_all(&self.0);
        assert!(res.is_ok() || std::thread::panicking(), "{res:?}");
    }
}

fn run() -> AtomicBool {
    AtomicBool::new(false)
}
fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}
fn secret() -> Secret {
    Secret::fixed([7; 32])
}
fn word(moves: &[i64]) -> Value {
    Value::Array(vec![object([
        ("kind", text("word")),
        ("moves", Value::Array(moves.iter().copied().map(Value::Int).collect())),
    ])])
}

struct Reader;
impl Provenance for Reader {
    fn check(&self, _: &[u8]) -> Result<(), CmdError> {
        Ok(())
    }
    fn admit(&self, _: &[u8]) -> Result<(), CmdError> {
        Ok(())
    }
    fn assemble(&self, _: &str, _: Option<&str>, _: &[String]) -> Result<String, CmdError> {
        Ok("block".into())
    }
}

struct Solve {
    layer: CommandLayer<JournalStore>,
    shell: Shell,
    frames: HeadlessFrames,
    path: PathBuf,
}
impl Solve {
    fn new(tmp: &Temp) -> Self {
        Self::at(&tmp.file("solve"))
    }
    fn at(path: &Path) -> Self {
        let k = common::kernel();
        let store = JournalStore::create(Box::new(FsDisk::new(path).unwrap())).unwrap();
        let mut layer = CommandLayer::new(
            k.clone(),
            Table::h08().with_drafts(),
            secret(),
            store,
            "s1",
            k.solved(),
            ProtectedSet::none(),
        );
        layer.set_provenance(Box::new(Reader));
        Self { layer, path: path.to_path_buf(), shell: Shell::new(secret(), "s"), frames: HeadlessFrames::new() }
    }
    fn commit(&mut self, moves: &[i64]) {
        let args = draft_args(&word(moves));
        let Status::Running(id) = self.shell.invoke(&mut self.layer, "operation.preview", args).unwrap().status else {
            panic!("preview failed");
        };
        assert_eq!(self.layer.run_jobs(), 1);
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        let status = self
            .shell
            .invoke(&mut self.layer, "operation.execute", object([("preview", Value::Int(id as i64))]))
            .unwrap()
            .status;
        assert!(matches!(status, Status::Committed(_)), "{status:?}");
    }
    fn set_record(&mut self, name: &str, val: &str) {
        let _ = RecordValue { payload: text(val), provenance: "block".into() };
        let args = object([("record", text(name)), ("payload", text(val)), ("provenance", text("block"))]);
        let status = self.shell.invoke(&mut self.layer, "workspace.set", args).unwrap().status;
        assert_eq!(status.code(), None, "{status:?}");
    }
}

fn docs_with_places(folder: &Path, store: &JournalStore, places: Places) -> (SharedDocuments, Folders) {
    let (d, files) = service(folder, store, places);
    (SharedDocuments::new(d), files)
}

fn service(folder: &Path, store: &JournalStore, places: Places) -> (DocumentStore, Folders) {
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
    d.set_places(places);
    (d, files)
}

fn docs(folder: &Path, store: &JournalStore) -> (SharedDocuments, Folders) {
    docs_with_places(folder, store, Places::default())
}

fn add_doc(d: &mut SharedDocuments, body: &str) -> String {
    let id = d.create(DocumentKind::Script).unwrap().get("document").unwrap().as_str().unwrap().to_owned();
    d.with(|s| s.edit(&id, body.as_bytes())).unwrap();
    id
}

fn select(d: &SharedDocuments) {
    d.capture(|| None).unwrap().checkpoint(None, &mut |_| {}, &run()).unwrap().select(&run()).unwrap();
}

// ----- D-001 (already repaired: verify clock with no note time never blocks backup) -----

#[test]
fn d001_clock_without_note_time_allows_backup_and_marks_missing_note() {
    let tmp = Temp::new("d001");
    let mut s = Solve::new(&tmp);
    s.layer.set_wall_clock(|| std::time::UNIX_EPOCH - Duration::from_secs(1));
    s.commit(&[1, 2]);
    let k = common::kernel();
    let disk = Fs::default();
    let b = Backup::new(&k, None, &disk);
    let out = tmp.file("d001.zip");
    let manifest = b.write(&s.layer.store().history_reader(), &s.path, &out, &mut |_| {}, &run()).unwrap();
    assert_eq!(manifest.get("payload").unwrap().get("missing_notes"), Some(&Json::List(vec![Json::text("1")])));
}

// ----- D-002 -----

#[test]
fn d002_note_wait_counts_from_when_action_note_begins_waiting() {
    struct SlowCaptureDisk {
        inner: Fs,
        fired: AtomicBool,
        trigger: Box<dyn Fn() + Send + Sync>,
    }
    impl BackupDisk for SlowCaptureDisk {
        fn single(&self) -> fn(&File) -> io::Result<()> {
            self.inner.single()
        }
        fn hold(&self, path: &Path, empty: bool) -> io::Result<Box<dyn Folder>> {
            let res = self.inner.hold(path, empty)?;
            if path.file_name().is_some_and(|n| n == "saves") && !self.fired.swap(true, Ordering::AcqRel) {
                // Capture runs for 1.9s before any action has a pending note.
                std::thread::sleep(Duration::from_millis(1900));
                (self.trigger)();
            }
            Ok(res)
        }
        fn reserve(&self, path: &Path) -> Result<Box<dyn Folder>, c600_command::Error> {
            self.inner.reserve(path)
        }
        fn open(&self, path: &Path) -> io::Result<Box<dyn Stream>> {
            self.inner.open(path)
        }
        fn create(&self, path: &Path) -> io::Result<Box<dyn Stream>> {
            self.inner.create(path)
        }
        fn mkdir(&self, path: &Path) -> io::Result<()> {
            self.inner.mkdir(path)
        }
        fn remove(&self, path: &Path, directory: bool) -> io::Result<()> {
            self.inner.remove(path, directory)
        }
        fn replace(&self, temporary: &Path, destination: &Path) -> io::Result<()> {
            self.inner.replace(temporary, destination)
        }
        fn barrier(&self, path: &Path) -> io::Result<()> {
            self.inner.barrier(path)
        }
    }

    let tmp = Temp::new("d002");
    let mut template = Solve::new(&tmp);
    template.commit(&[1]);
    let hist = template.layer.store().history_reader().history().unwrap();
    drop(template);

    let live_dir = tmp.file("live");
    fs::create_dir_all(live_dir.join("saves")).unwrap();
    let store = Arc::new(Mutex::new(JournalStore::create(Box::new(FsDisk::new(&live_dir).unwrap())).unwrap()));
    assert_eq!(store.lock().unwrap().begin(&hist.genesis), Fate::Durable);
    let reader = store.lock().unwrap().history_reader();
    let tx = hist.transactions[0].clone();
    let store_for_trigger = store.clone();
    let disk = SlowCaptureDisk {
        inner: Fs::default(),
        fired: AtomicBool::new(false),
        trigger: Box::new(move || {
            assert_eq!(store_for_trigger.lock().unwrap().transact(&tx), Fate::Durable);
            let s2 = store_for_trigger.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(250));
                s2.lock().unwrap().no_note(1);
            });
        }),
    };
    let k = common::kernel();
    let b = Backup::new(&k, None, &disk);
    let out = tmp.file("d002.zip");
    let manifest = b
        .write(&reader, &live_dir, &out, &mut |_| {}, &run())
        .expect("D-002: 2s wait must start when pending_note appears, not at capture start");
    assert_eq!(manifest.get("payload").unwrap().get("actions"), Some(&Json::text("1")));
}

// ----- D-005, D-008, D-010 -----

struct UnreadableGuard(PathBuf);
impl UnreadableGuard {
    fn deny(path: &Path) -> Self {
        #[cfg(windows)]
        {
            let out = std::process::Command::new("icacls")
                .arg(path)
                .args(["/deny", "*S-1-1-0:(RD,RA,REA)"])
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(path, fs::Permissions::from_mode(0o111)).unwrap();
        }
        Self(path.to_path_buf())
    }
    fn deny_all(path: &Path) -> Self {
        #[cfg(windows)]
        {
            let out = std::process::Command::new("icacls")
                .arg(path)
                .args(["/deny", "*S-1-1-0:(RD,RA,REA,X)"])
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(path, fs::Permissions::from_mode(0o000)).unwrap();
        }
        Self(path.to_path_buf())
    }
}
impl Drop for UnreadableGuard {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            let _ = std::process::Command::new("icacls").arg(&self.0).args(["/remove:d", "*S-1-1-0"]).output();
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
        }
    }
}

#[test]
fn d005_d008_d010_unreadable_or_junction_on_way_accepted_and_escaping_links_refused() {
    let tmp = Temp::new("d005");
    let k = common::kernel();
    let disk = Fs::default();
    let b = Backup::new(&k, None, &disk);

    // 1. Unreadable folder/entry on the way: FsDisk opens the solve, and both SessionDisk::existing and Backup::write accept it.
    let gate = tmp.empty("restricted_gate");
    // Windows can hide that the entry is there. Elsewhere a folder that lets one through also shows what it holds, and one
    // with a file called "journal" is a solve's: there the entry has another name, and only the folder's list is closed.
    let blocked_entry = gate.join(if cfg!(windows) { "journal" } else { "entry" });
    fs::write(&blocked_entry, b"unreadable ancestor entry").unwrap();
    let inner = gate.join("child");
    fs::create_dir_all(&inner).unwrap();
    let mut gated_solve = Solve::at(&inner.join("solve"));
    gated_solve.commit(&[2]);
    drop(gated_solve);
    let out_dir = inner.join("backups");
    fs::create_dir_all(&out_dir).unwrap();
    {
        let _guard_entry = UnreadableGuard::deny_all(&blocked_entry);
        let _guard_gate = UnreadableGuard::deny(&gate);
        let raw_open = JournalStore::open(Box::new(FsDisk::existing(&inner.join("solve")))).unwrap();
        b.write(&raw_open.history_reader(), &inner.join("solve"), &out_dir.join("gated_raw.zip"), &mut |_| {}, &run())
            .expect("D-005: backup accepts unreadable folder on the way when FsDisk opened solve");
        drop(raw_open);
        let sd = SessionDisk::existing(&inner.join("solve"))
            .expect("D-005: SessionDisk::existing accepts unreadable folder on the way");
        let st = JournalStore::open_pending(sd.prepare()).unwrap();
        b.write(&st.history_reader(), &inner.join("solve"), &out_dir.join("gated.zip"), &mut |_| {}, &run())
            .expect("D-005: backup accepts unreadable folder on the way");
    }

    // 2. Junction on the way and junction to the solve itself, including `j_solve/../out.zip`.
    let real_parent = tmp.empty("real");
    let mut s = Solve::at(&real_parent.join("solve"));
    s.commit(&[1]);
    fs::create_dir_all(s.path.join("saves")).unwrap();
    drop(s);

    let way = tmp.empty("way");
    let j_parent = way.join("j_parent");
    let j_solve = way.join("j_solve");
    common::link_folder(&j_parent, &real_parent);
    common::link_folder(&j_solve, &real_parent.join("solve"));

    let opened = SessionDisk::existing(&j_solve).expect("open via junction to solve");
    let store = JournalStore::open_pending(opened.prepare()).unwrap();
    let rel_dest = j_solve.join("..").join("beside_junction.zip");
    b.write(&store.history_reader(), &j_solve, &rel_dest, &mut |_| {}, &run())
        .expect("D-008/D-010: backup via junction with .. destination outside solve");
    drop((store, opened));

    let raw_store = JournalStore::open(Box::new(FsDisk::existing(&j_solve))).unwrap();
    b.write(&raw_store.history_reader(), &j_parent.join("solve"), &way.join("via_parent.zip"), &mut |_| {}, &run())
        .expect("D-008/D-010: backup when FsDisk opened via junction");
    drop(raw_store);

    // 3. Opening accepts what it accepted before (refusing top-level owned links like `objects`,
    // while accepting deeper or non-owned links); backup refuses any link inside the solve leading outside.
    let outside = tmp.empty("outside_target");
    fs::write(outside.join("keep.txt"), b"untouched").unwrap();
    let live_store = JournalStore::open(Box::new(FsDisk::existing(&real_parent.join("solve")))).unwrap();
    for rel in ["escape_link", "saves", "objects/escape_inner"] {
        let link_at = real_parent.join("solve").join(rel);
        let had_dir = link_at.exists();
        let aside = tmp.file("aside_saves");
        if had_dir {
            fs::rename(&link_at, &aside).unwrap();
        }
        common::link_folder(&link_at, &outside);
        assert!(
            b.write(
                &live_store.history_reader(),
                &real_parent.join("solve"),
                &tmp.file("refused.zip"),
                &mut |_| {},
                &run()
            )
            .is_err(),
            "backup must refuse link `{rel}` inside solve leading outside"
        );
        let _ = fs::remove_dir(&link_at).or_else(|_| fs::remove_file(&link_at));
        if had_dir {
            fs::rename(&aside, &link_at).unwrap();
        }
    }
    assert_eq!(fs::read(outside.join("keep.txt")).unwrap(), b"untouched");
}

// ----- D-006 -----

#[test]
fn d006_dropped_files_listed_once_and_clean_v2_solve_has_no_false_entry() {
    let tmp = Temp::new("d006");
    let mut s = Solve::new(&tmp);
    s.commit(&[1]);
    let (mut d, _) = docs(&s.path, s.layer.store());
    d.restore().unwrap();
    let id = add_doc(&mut d, "draft body");
    d.with(|st| st.edit(&id, b"updated body")).unwrap();
    d.exit().unwrap();

    let k = common::kernel();
    let disk = Fs::default();
    let b = Backup::new(&k, None, &disk);
    let clean_zip = tmp.file("clean.zip");
    let clean_manifest = b.write(&s.layer.store().history_reader(), &s.path, &clean_zip, &mut |_| {}, &run()).unwrap();
    let Json::List(clean_excl) = clean_manifest.get("payload").unwrap().get("excluded").unwrap() else {
        panic!("excluded list");
    };
    assert!(
        !clean_excl.contains(&Json::text("unrelated session entries")),
        "D-006: carried saves/* files must not be listed as unrelated session entries: {clean_excl:?}"
    );

    // Start prime meter before dropping a file into objects/ to ensure meter rescans objects/ past frame 0.
    let reader = s.layer.store().history_reader();
    let mut meter = b.meter(&reader, &s.path);
    assert_eq!(meter.room().unwrap()["bundle_stored"].used, clean_zip.metadata().unwrap().len());

    // Drop a file in start/objects/ alone first.
    fs::create_dir_all(s.path.join("start/objects")).unwrap();
    fs::write(s.path.join("start/objects/dropped_in_start.txt"), b"x").unwrap();
    let start_zip = tmp.file("start_drop.zip");
    let start_manifest = b.write(&s.layer.store().history_reader(), &s.path, &start_zip, &mut |_| {}, &run()).unwrap();
    let Json::List(start_excl) = start_manifest.get("payload").unwrap().get("excluded").unwrap() else { panic!() };
    assert_eq!(
        start_excl.iter().filter(|e| *e == &Json::text("unrelated session entries")).count(),
        1,
        "D-006: file dropped in start/objects/ must be listed once"
    );

    // Drop multiple files across root, saves/, and objects/ (after meter already passed frame 0).
    fs::remove_file(s.path.join("start/objects/dropped_in_start.txt")).unwrap();
    fs::write(s.path.join("objects/dropped_after_frame0.txt"), b"a").unwrap();
    let room_after_obj = meter.room().unwrap();
    let obj_zip = tmp.file("obj_drop.zip");
    let obj_manifest = b.write(&s.layer.store().history_reader(), &s.path, &obj_zip, &mut |_| {}, &run()).unwrap();
    assert_eq!(room_after_obj["bundle_stored"].used, obj_zip.metadata().unwrap().len());
    fs::write(s.path.join("person-one.txt"), b"b").unwrap();
    fs::write(s.path.join("person-two.txt"), b"c").unwrap();
    fs::write(s.path.join("saves/person-three.txt"), b"d").unwrap();
    let multi_zip = tmp.file("multi_drop.zip");
    let multi_manifest = b.write(&s.layer.store().history_reader(), &s.path, &multi_zip, &mut |_| {}, &run()).unwrap();
    let Json::List(multi_excl) = multi_manifest.get("payload").unwrap().get("excluded").unwrap() else { panic!() };
    assert_eq!(
        multi_excl.iter().filter(|e| *e == &Json::text("unrelated session entries")).count(),
        1,
        "D-006: multiple dropped files must list 'unrelated session entries' once"
    );
    let raw = fs::read(&multi_zip).unwrap();
    assert!(!raw.windows(10).any(|w| w == b"person-one"));
    let _ = obj_manifest;
}

// ----- D-011 -----

#[test]
fn d011_share_barrier_errors_accepted_by_one_rule_and_told_once() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = Temp::new("d011");
    let mut s = Solve::new(&tmp);
    s.commit(&[1]);
    let share = tmp.empty("share");
    let canonical_share = fs::canonicalize(&share).unwrap();

    let codes: &[i32] = if cfg!(windows) { &[1, 50] } else { &[22] };
    for &os_code in codes {
        let share_for_hook = canonical_share.clone();
        let raw_share = share.clone();
        on_sync_directory(Some(Box::new(move |p| {
            let matches = p == raw_share || fs::canonicalize(p).is_ok_and(|c| c == share_for_hook);
            matches.then(|| Err(io::Error::from_raw_os_error(os_code)))
        })));

        let places = Places::default();
        let disk = Fs::new(places.clone(), one_name);
        let k = common::kernel();
        let b = Backup::new(&k, None, &disk);

        // Backup via write_deciding (CommandLayer path) reads back archive and carries notice in DurabilityUncertain.
        let z1 = share.join(format!("b1-{os_code}.zip"));
        match b.write_deciding(&s.layer.store().history_reader(), &s.path, &z1, &mut |_| {}, &run(), || true) {
            Publication::DurabilityUncertain(manifest, err) => {
                assert_eq!(b.verify(&z1, &mut |_| {}, &run()).unwrap(), manifest);
                assert!(
                    err.detail.contains("written and read back, but this place can not confirm that it is durable"),
                    "unexpected detail: {}",
                    err.detail
                );
            }
            other => panic!("D-011: expected DurabilityUncertain carrying readback notice, got {other:?}"),
        }

        // DocumentStore carries the notice in the returned Value answer.
        let mut doc_store = DocumentStore::new(
            common::kernel(),
            Table::h08(),
            s.layer.store().history_reader(),
            Box::new(FsFiles::new(&share).unwrap()),
            "session.c600log",
        );
        let doc_id =
            doc_store.create(DocumentKind::Script).unwrap().get("document").unwrap().as_str().unwrap().to_owned();
        doc_store.edit(&doc_id, b"first").unwrap();
        let saved1 = doc_store.save_as(&doc_id, &format!("s-{os_code}.6cs")).unwrap();
        assert_eq!(
            saved1.get("unconfirmed").and_then(Value::as_str),
            Some("written and read back, but this place can not confirm that it is durable")
        );
        doc_store.edit(&doc_id, b"second").unwrap();
        let saved2 = doc_store.save(&doc_id).unwrap();
        assert_eq!(
            saved2.get("unconfirmed").and_then(Value::as_str),
            Some("written and read back, but this place can not confirm that it is durable")
        );

        on_sync_directory(None);
    }

    // Real barrier I/O failure still refuses with DurabilityUncertain / DISK_FULL.
    let fail_dir = tmp.empty("real_fail");
    let canonical_fail = fs::canonicalize(&fail_dir).unwrap();
    on_sync_directory(Some(Box::new(move |p| {
        let matches = fs::canonicalize(p).is_ok_and(|c| c == canonical_fail);
        matches.then(|| Err(io::Error::other("hardware barrier failure")))
    })));
    let disk = Fs::default();
    let k = common::kernel();
    let b = Backup::new(&k, None, &disk);
    let outcome = b.write_deciding(
        &s.layer.store().history_reader(),
        &s.path,
        &fail_dir.join("f.zip"),
        &mut |_| {},
        &run(),
        || true,
    );
    on_sync_directory(None);
    assert!(matches!(outcome, Publication::DurabilityUncertain(..)), "{outcome:?}");
}

// ----- D-013 (6 items) -----

#[test]
fn d013_1_restore_marker_handle_dropped_before_remove_file() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    static MARKER_PATH: Mutex<Option<PathBuf>> = Mutex::new(None);
    static PROBE_HANDLE: Mutex<Option<File>> = Mutex::new(None);
    fn locking_single(file: &File) -> io::Result<()> {
        one_name(file)?;
        if let Some(marker_path) = MARKER_PATH.lock().unwrap().as_ref() {
            if marker_path.exists() && file.metadata().map(|m| m.len()).ok() == Some(8) {
                // Open an independent handle (separate OS file object, with FILE_SHARE_DELETE)
                // and lock `file` (`marker`). The OS releases `marker`'s lock only when `marker` is dropped!
                if let Ok(probe) = fs::OpenOptions::new().read(true).write(true).open(marker_path) {
                    if file.try_lock().is_ok() {
                        *PROBE_HANDLE.lock().unwrap() = Some(probe);
                    }
                }
            }
        }
        Ok(())
    }

    let tmp = Temp::new("d013_1");
    let mut s = Solve::new(&tmp);
    s.commit(&[1]);
    let k = common::kernel();
    let disk = Fs::default();
    let b = Backup::new(&k, None, &disk);
    let zip = tmp.file("src.zip");
    b.write(&s.layer.store().history_reader(), &s.path, &zip, &mut |_| {}, &run()).unwrap();

    let place = tmp.file("restored");
    *MARKER_PATH.lock().unwrap() = Some(place.join("restore.pending"));
    *PROBE_HANDLE.lock().unwrap() = None;
    let rules = Rules { admit: admission::solve, single: locking_single };
    let fresh = Fresh::start(&place, rules).unwrap();
    let staged = b.stage(&zip, fresh, &mut |_| {}, &run()).unwrap();
    let target = place.clone();
    let closed_before_barrier = Arc::new(Mutex::new(None));
    let closed_clone = closed_before_barrier.clone();
    watch(Some(Box::new(move |step, at| {
        if step == Step::Barrier && at == target {
            if let Some(probe) = PROBE_HANDLE.lock().unwrap().take() {
                let lock_free = probe.try_lock().is_ok();
                let _ = probe.unlock();
                *closed_clone.lock().unwrap() = Some(lock_free);
            }
        }
        Ok(())
    })));
    let built = staged.publish(|| true);
    watch(None);
    *MARKER_PATH.lock().unwrap() = None;
    built.unwrap();
    assert_eq!(
        *closed_before_barrier.lock().unwrap(),
        Some(true),
        "D-013(1): restore.pending read handle remained open over remove_file and into directory barrier"
    );
}

#[test]
fn d013_2_early_stamp_failure_cleans_up_empty_tmp_file() {
    struct VirtualFolder(PathBuf);
    impl Folder for VirtualFolder {
        fn path(&self) -> &Path {
            &self.0
        }
        fn check(&self) -> io::Result<()> {
            Ok(())
        }
        fn naming(&self, publish: &mut dyn FnMut() -> Result<(), CmdError>) -> Result<(), CmdError> {
            publish()
        }
    }
    struct VirtualTmpDisk {
        inner: Fs,
        ghost_dir: PathBuf,
        real_dir: PathBuf,
    }
    impl BackupDisk for VirtualTmpDisk {
        fn single(&self) -> fn(&File) -> io::Result<()> {
            self.inner.single()
        }
        fn hold(&self, p: &Path, empty: bool) -> io::Result<Box<dyn Folder>> {
            self.inner.hold(p, empty)
        }
        fn reserve(&self, _: &Path) -> Result<Box<dyn Folder>, CmdError> {
            Ok(Box::new(VirtualFolder(self.ghost_dir.clone())))
        }
        fn open(&self, p: &Path) -> io::Result<Box<dyn Stream>> {
            self.inner.open(p)
        }
        fn create(&self, p: &Path) -> io::Result<Box<dyn Stream>> {
            self.inner.create(&self.real_dir.join(p.file_name().unwrap()))
        }
        fn mkdir(&self, p: &Path) -> io::Result<()> {
            self.inner.mkdir(p)
        }
        fn remove(&self, p: &Path, dir: bool) -> io::Result<()> {
            self.inner.remove(&self.real_dir.join(p.file_name().unwrap()), dir)
        }
        fn replace(&self, t: &Path, d: &Path) -> io::Result<()> {
            self.inner.replace(t, d)
        }
        fn barrier(&self, p: &Path) -> io::Result<()> {
            self.inner.barrier(p)
        }
    }

    let tmp = Temp::new("d013_2");
    let s = Solve::new(&tmp);
    let real_dir = tmp.empty("real_out");
    let ghost_dir = tmp.file("missing_ghost_dir");
    let disk = VirtualTmpDisk { inner: Fs::default(), ghost_dir: ghost_dir.clone(), real_dir: real_dir.clone() };
    let k = common::kernel();
    let b = Backup::new(&k, None, &disk);
    assert!(b
        .write(&s.layer.store().history_reader(), &s.path, &ghost_dir.join("b.zip"), &mut |_| {}, &run())
        .is_err());

    let leftover: Vec<PathBuf> = fs::read_dir(&real_dir).unwrap().map(|e| e.unwrap().path()).collect();
    assert!(leftover.is_empty(), "D-013(2): early stamp error left empty c600-*.tmp behind: {leftover:?}");
}

#[cfg(windows)]
#[test]
fn d013_3_attribute_change_meanwhile_does_not_refuse_or_leave_temp() {
    let tmp = Temp::new("d013_3");
    let mut s = Solve::new(&tmp);
    s.commit(&[1]);
    let out_dir = tmp.empty("out");
    let k = common::kernel();
    let disk = Fs::default();
    let b = Backup::new(&k, None, &disk);

    // 1. Attribute change (`attrib -A`) right before naming turn during Backup::write must succeed.
    let dir_for_hook = out_dir.clone();
    on_points(Some(Box::new(move |p| {
        if p == Point::Names {
            for entry in fs::read_dir(&dir_for_hook).unwrap().flatten() {
                if entry.file_name().to_string_lossy().ends_with(".tmp") {
                    let st = std::process::Command::new("attrib").arg("-A").arg(entry.path()).status().unwrap();
                    assert!(st.success());
                }
            }
        }
        true
    })));
    let dest = out_dir.join("ok.zip");
    let res = b.write(&s.layer.store().history_reader(), &s.path, &dest, &mut |_| {}, &run());
    on_points(None);
    res.expect("D-013(3): clearing FILE_ATTRIBUTE_ARCHIVE on temp file must not refuse backup");
    let temps: Vec<_> = fs::read_dir(&out_dir)
        .unwrap()
        .filter_map(|e| {
            let p = e.unwrap().path();
            (p != dest).then_some(p)
        })
        .collect();
    assert!(temps.is_empty(), "D-013(3): temp file left behind: {temps:?}");

    // 2. User cancel (`decide() -> false`) even after `attrib +R -A` still removes our temp file.
    let dir_for_cancel = out_dir.clone();
    on_points(Some(Box::new(move |p| {
        if p == Point::Names {
            for entry in fs::read_dir(&dir_for_cancel).unwrap().flatten() {
                if entry.file_name().to_string_lossy().ends_with(".tmp") {
                    let st =
                        std::process::Command::new("attrib").args(["-A", "+R"]).arg(entry.path()).status().unwrap();
                    assert!(st.success());
                }
            }
        }
        true
    })));
    let outcome = b.write_deciding(
        &s.layer.store().history_reader(),
        &s.path,
        &out_dir.join("cancel.zip"),
        &mut |_| {},
        &run(),
        || false,
    );
    on_points(None);
    assert!(matches!(outcome, Publication::NotPublished(_)));
    let after_cancel: Vec<_> = fs::read_dir(&out_dir)
        .unwrap()
        .filter_map(|e| {
            let p = e.unwrap().path();
            if p != dest {
                let mut perms = fs::metadata(&p).unwrap().permissions();
                perms.set_readonly(false);
                let _ = fs::set_permissions(&p, perms);
                Some(p)
            } else {
                None
            }
        })
        .collect();
    assert!(
        after_cancel.is_empty(),
        "D-013(3): temp file left behind on cancel after attribute change: {after_cancel:?}"
    );

    // 3. Attribute change on saves/texts-* before recovery.json naming turn in DocumentStore::exit.
    let (mut d, _) = docs(&s.path, s.layer.store());
    d.restore().unwrap();
    add_doc(&mut d, "hello");
    let saves_dir = s.path.join("saves");
    on_points(Some(Box::new(move |p| {
        if p == Point::Names {
            if let Ok(entries) = fs::read_dir(&saves_dir) {
                for entry in entries.flatten() {
                    if entry.file_name().to_string_lossy().starts_with("texts-") {
                        let _ = std::process::Command::new("attrib").arg("-A").arg(entry.path()).status();
                    }
                }
            }
        }
        true
    })));
    let exit_res = d.exit();
    on_points(None);
    exit_res.expect("D-013(3): attribute change on pending texts-* must not refuse exit");
}

#[test]
fn d013_4_barrier_runs_after_removing_creating_in_unpack() {
    struct TraceDisk {
        inner: Fs,
        ops: Mutex<Vec<(&'static str, PathBuf)>>,
        fail_post_creating_barrier: bool,
    }
    impl BackupDisk for TraceDisk {
        fn single(&self) -> fn(&File) -> io::Result<()> {
            self.inner.single()
        }
        fn hold(&self, p: &Path, empty: bool) -> io::Result<Box<dyn Folder>> {
            self.inner.hold(p, empty)
        }
        fn reserve(&self, p: &Path) -> Result<Box<dyn Folder>, c600_command::Error> {
            self.inner.reserve(p)
        }
        fn open(&self, p: &Path) -> io::Result<Box<dyn Stream>> {
            self.inner.open(p)
        }
        fn create(&self, p: &Path) -> io::Result<Box<dyn Stream>> {
            self.inner.create(p)
        }
        fn mkdir(&self, p: &Path) -> io::Result<()> {
            self.inner.mkdir(p)
        }
        fn remove(&self, p: &Path, dir: bool) -> io::Result<()> {
            self.ops.lock().unwrap().push(("remove", p.to_path_buf()));
            self.inner.remove(p, dir)
        }
        fn replace(&self, t: &Path, d: &Path) -> io::Result<()> {
            self.inner.replace(t, d)
        }
        fn barrier(&self, p: &Path) -> io::Result<()> {
            let removed_creating = self
                .ops
                .lock()
                .unwrap()
                .iter()
                .any(|(op, path)| *op == "remove" && path.file_name().is_some_and(|n| n == "creating"));
            self.ops.lock().unwrap().push(("barrier", p.to_path_buf()));
            if self.fail_post_creating_barrier && removed_creating {
                return Err(io::Error::other("post-creating barrier failed"));
            }
            self.inner.barrier(p)
        }
    }

    let tmp = Temp::new("d013_4");
    let mut s = Solve::new(&tmp);
    s.commit(&[1]);
    let k = common::kernel();
    let base = Fs::default();
    let zip = tmp.file("u.zip");
    Backup::new(&k, None, &base).write(&s.layer.store().history_reader(), &s.path, &zip, &mut |_| {}, &run()).unwrap();

    let trace = TraceDisk { inner: Fs::default(), ops: Mutex::new(Vec::new()), fail_post_creating_barrier: false };
    let empty = tmp.empty("unpacked");
    let canonical_empty = fs::canonicalize(&empty).unwrap();
    Backup::new(&k, None, &trace).unpack(&zip, &empty, &mut |_| {}, &run()).unwrap();
    let ops = trace.ops.lock().unwrap().clone();
    let rm_pos = ops
        .iter()
        .position(|(op, p)| *op == "remove" && p.file_name().is_some_and(|n| n == "creating"))
        .expect("creating removed");
    assert!(
        ops[rm_pos + 1..].iter().any(|(op, p)| *op == "barrier" && *p == canonical_empty),
        "D-013(4): missing directory barrier on stage root after removing `creating`: {ops:?}"
    );

    // Failing that barrier fails unpack and cleans up stage cleanly.
    let fail_trace = TraceDisk { inner: Fs::default(), ops: Mutex::new(Vec::new()), fail_post_creating_barrier: true };
    let empty2 = tmp.empty("unpacked_fail");
    let err = Backup::new(&k, None, &fail_trace).unpack(&zip, &empty2, &mut |_| {}, &run()).unwrap_err();
    assert!(
        !err.detail.contains("staging cleanup failed"),
        "cleanup failed after post-creating barrier error: {err:?}"
    );
    assert!(!empty2.exists());
}

#[test]
fn d013_5_stop_in_read_notes_preserves_previously_indexed_notes() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    static TRIGGER_STOP: Mutex<Option<(usize, Arc<AtomicBool>)>> = Mutex::new(None);
    fn single_sets_stop(file: &File) -> io::Result<()> {
        one_name(file)?;
        let mut guard = TRIGGER_STOP.lock().unwrap();
        if let Some((skip, flag)) = guard.as_mut() {
            if *skip > 0 {
                *skip -= 1;
            } else {
                flag.store(true, Ordering::Release);
                *guard = None;
            }
        }
        Ok(())
    }

    let tmp = Temp::new("d013_5");
    let mut s = Solve::new(&tmp);
    s.commit(&[1]);
    s.commit(&[2]);
    s.commit(&[3]);

    let k = common::kernel();
    let disk = Fs::new(Places::default(), single_sets_stop);
    let b = Backup::new(&k, None, &disk);
    let mut meter = Meter::new(s.layer.store().history_reader(), &s.path);

    let r1 = meter.refresh(&b, 1, &run(), &mut |_| {});
    let Capacity::Known(u1) = r1.capacity else { panic!("{r1:?}") };
    assert_eq!(u1["archive_events"].used, 3);

    // Add action 4 with a new record object, and corrupt already-indexed line 1 in-place (same byte length)
    // so re-reading from offset 0 would lose note 1 while resuming from offset_after_3 preserves it.
    s.set_record("r_d013_5", "hello");
    let notes_path = s.path.join("notes");
    let mut raw_notes = fs::read(&notes_path).unwrap();
    raw_notes[0] = b' ';
    fs::write(&notes_path, &raw_notes).unwrap();

    let stop = Arc::new(AtomicBool::new(false));
    // Skip `journal` and `notes` opens in `Source::open`, firing on the new object open in `Index::advance`
    // right before `Source::read_notes`.
    *TRIGGER_STOP.lock().unwrap() = Some((2, stop.clone()));
    let r2 = meter.refresh(&b, 2, &stop, &mut |_| {});
    assert!(matches!(r2.capacity, Capacity::Stopped), "{r2:?}");

    // Compare against a fresh archive where all 4 notes were valid (compute expected noted manifest size).
    let r3 = meter.refresh(&b, 3, &run(), &mut |_| {});
    let Capacity::Known(u3) = r3.capacity else { panic!("{r3:?}") };
    assert_eq!(u3["archive_events"].used, 4);

    // Build an identical 4-action solve with intact notes to verify `manifest_bytes` has 0 missing notes.
    let tmp_ref = Temp::new("d013_5_ref");
    let mut s_ref = Solve::new(&tmp_ref);
    s_ref.commit(&[1]);
    s_ref.commit(&[2]);
    s_ref.commit(&[3]);
    s_ref.set_record("r_d013_5", "hello");
    let mut ref_meter = Meter::new(s_ref.layer.store().history_reader(), &s_ref.path);
    let Capacity::Known(u_ref) = ref_meter.refresh(&b, 1, &run(), &mut |_| {}).capacity else { panic!() };
    assert_eq!(
        u3["bundle_decoded"].used, u_ref["bundle_decoded"].used,
        "D-013(5): stop in read_notes reset notes and lost previously indexed notes"
    );
    assert_eq!(
        u3["manifest_bytes"].used, u_ref["manifest_bytes"].used,
        "D-013(5): stop in read_notes restarted notes from 0 instead of resuming"
    );
}

#[cfg(windows)]
#[test]
fn d013_6_stage_not_rehashed_on_each_rename_retry() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    static SINGLE_CALLS: AtomicUsize = AtomicUsize::new(0);
    fn counting_single(file: &File) -> io::Result<()> {
        SINGLE_CALLS.fetch_add(1, Ordering::Relaxed);
        one_name(file)
    }

    let tmp = Temp::new("d013_6");
    let mut s = Solve::new(&tmp);
    s.commit(&[1]);
    s.set_record("rec1", "v1");
    let k = common::kernel();
    let disk = Fs::default();
    let b = Backup::new(&k, None, &disk);
    let zip = tmp.file("stage.zip");
    b.write(&s.layer.store().history_reader(), &s.path, &zip, &mut |_| {}, &run()).unwrap();

    let place = tmp.file("restored");
    let rules = Rules { admit: admission::solve, single: counting_single };
    let fresh = Fresh::start(&place, rules).unwrap();
    let stage_dir = fresh.path();
    let staged = b.stage(&zip, fresh, &mut |_| {}, &run()).unwrap();

    let held_handle: Arc<Mutex<Option<File>>> = Arc::new(Mutex::new(None));
    let held_for_watch = held_handle.clone();
    let retries = Arc::new(AtomicUsize::new(0));
    let retries_for_watch = retries.clone();
    let calls_during_rename = Arc::new(AtomicUsize::new(0));
    let calls_for_watch = calls_during_rename.clone();
    let target = place.clone();

    watch(Some(Box::new(move |step, at| {
        if step == Step::Publish && at == target {
            SINGLE_CALLS.store(0, Ordering::SeqCst);
            // Hold a handle inside stage_dir so fs::rename fails with sharing violation for 2 retries.
            *held_for_watch.lock().unwrap() = Some(File::open(stage_dir.join("journal")).unwrap());
        } else if step == Step::Retry && at == target {
            let n = retries_for_watch.fetch_add(1, Ordering::SeqCst) + 1;
            if n >= 2 {
                *held_for_watch.lock().unwrap() = None;
            }
        } else if step == Step::Barrier && at == target.parent().unwrap() {
            calls_for_watch.store(SINGLE_CALLS.load(Ordering::SeqCst), Ordering::SeqCst);
        }
        Ok(())
    })));
    let res = staged.publish(|| true);
    watch(None);
    res.unwrap();
    assert!(retries.load(Ordering::SeqCst) >= 2, "expected at least 2 rename retries");
    assert_eq!(
        calls_during_rename.load(Ordering::SeqCst),
        0,
        "D-013(6): stage files were hashed again inside State::rename retry loop"
    );
}

// ----- D-014, D-018 -----

#[test]
fn d014_d018_good_files_listed_and_one_recover_call_keeps_damaged_copy_and_continues() {
    // 1. D-014: Damaged `saves/recovery.json` with a good `texts-*` and good `session.c600log`.
    let tmp = Temp::new("d014");
    let mut s = Solve::new(&tmp);
    s.commit(&[1]);
    let (mut d, _) = docs(&s.path, s.layer.store());
    d.restore().unwrap();
    let id = add_doc(&mut d, "precious draft");
    d.exit().unwrap();
    let head_json = json::parse(&fs::read(s.path.join("saves/recovery.json")).unwrap()).unwrap();
    let good_texts = head_json.get("file").unwrap().as_str().unwrap().to_owned();
    drop((d, s));

    let solve_dir = tmp.file("solve");
    fs::write(solve_dir.join("saves/recovery.json"), b"damaged-recovery-bytes").unwrap();

    let store = JournalStore::open(Box::new(FsDisk::new(&solve_dir).unwrap())).unwrap();
    let (mut reopened, _) = docs(&solve_dir, &store);
    assert!(reopened.restore().is_err(), "restore must refuse damaged recovery.json");
    assert!(reopened.save(SESSION_DOCUMENT).is_err(), "save stays refused before recover");
    assert!(reopened.exit().is_err(), "exit stays refused before recover");

    let drafts_state = reopened.with(|st| st.drafts());
    let good_list: Vec<&str> = drafts_state
        .get("good")
        .expect("D-014: drafts() state must list `good` files")
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(good_list.contains(&good_texts.as_str()), "good list must include valid texts-*: {good_list:?}");
    assert!(!good_list.contains(&"recovery.json"), "damaged recovery.json must not be listed as good");

    reopened.recover().expect("D-014: recover() takes the good files and goes on");
    assert_eq!(reopened.with(|st| st.document(&id)).unwrap().get("contents"), Some(&text("precious draft")));
    // Original damaged recovery.json was preserved as a copy before replacement!
    let kept_copy = fs::read_dir(solve_dir.join("saves"))
        .unwrap()
        .filter_map(|e| {
            let p = e.unwrap().path();
            p.file_name().unwrap().to_string_lossy().starts_with("recovery.unread-").then_some(p)
        })
        .next()
        .expect("D-014: damaged recovery.json must be copied before overwrite");
    assert_eq!(fs::read(kept_copy).unwrap(), b"damaged-recovery-bytes");
    reopened.with(|st| st.edit(&id, b"after recover")).unwrap();
    reopened.exit().expect("exit works after recover()");
    drop((reopened, store));

    // Clean reopen succeeds normally now.
    let store2 = JournalStore::open(Box::new(FsDisk::new(&solve_dir).unwrap())).unwrap();
    let (after, _) = docs(&solve_dir, &store2);
    after.restore().unwrap();
    assert_eq!(after.with(|st| st.document(&id)).unwrap().get("contents"), Some(&text("after recover")));

    // 2. D-018: Selection written (`rename` succeeded) but could not be confirmed (`COMMIT_FATE`).
    let tmp18 = Temp::new("d018");
    let s18 = Solve::new(&tmp18);
    let (mut d18, _) = docs(&s18.path, s18.layer.store());
    d18.restore().unwrap();
    let id18 = add_doc(&mut d18, "unconfirmed text");
    let cp = d18.capture(|| None).unwrap().checkpoint(None, &mut |_| {}, &run()).unwrap();
    let cp_name = cp.name().to_owned();
    on_points(Some(Box::new(|p| p != Point::Syncs)));
    let err = cp.select(&run()).unwrap_err();
    on_points(None);
    assert_eq!(err.code, code::COMMIT_FATE);
    assert!(d18.save(SESSION_DOCUMENT).is_err(), "save refused while selection unconfirmed");
    assert!(d18.exit().is_err(), "exit refused while selection unconfirmed");

    let good18: Vec<String> = d18
        .with(|st| st.drafts())
        .get("good")
        .expect("D-018: drafts() state must list `good` files")
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect();
    assert!(good18.contains(&cp_name), "D-018: good list must name the written selection: {good18:?}");

    d18.recover().expect("D-018: recover() confirms written selection and continues");
    assert_eq!(d18.with(|st| st.open_documents().len()), 1, "recover must not duplicate open tab");
    assert_eq!(d18.with(|st| st.document(&id18)).unwrap().get("contents"), Some(&text("unconfirmed text")));
    d18.exit().expect("D-018: exit succeeds after recover()");
}

// ----- D-017 -----

#[test]
fn d017_locked_open_removes_only_unselected_program_texts() {
    let tmp = Temp::new("d017");
    let s = Solve::new(&tmp);
    let (mut d, _) = docs(&s.path, s.layer.store());
    d.restore().unwrap();
    let id = add_doc(&mut d, "gen1");
    d.exit().unwrap();
    d.with(|st| st.edit(&id, b"gen2")).unwrap();
    d.exit().unwrap();

    let saves = s.path.join("saves");
    let head = json::parse(&fs::read(saves.join("recovery.json")).unwrap()).unwrap();
    let current_file = head.get("file").unwrap().as_str().unwrap().to_owned();
    let prev_file = head.get("previous").unwrap().get("file").unwrap().as_str().unwrap().to_owned();
    let valid_framed = fs::read(saves.join(&current_file)).unwrap();

    // Crash leftovers written by the program (whole unselected, torn prefix, and 0-byte create_new).
    let crash_whole = "texts-1111111111111111";
    let crash_torn = "texts-2222222222222222";
    let crash_empty = "texts-3333333333333333";
    fs::write(saves.join(crash_whole), &valid_framed).unwrap();
    fs::write(saves.join(crash_torn), &valid_framed[..20]).unwrap();
    fs::write(saves.join(crash_empty), b"").unwrap();

    // Files that must NEVER be removed: non-texts, non-hex texts-*, and user file with hex name!
    let foreign_hex = "texts-4444444444444444";
    let foreign_name = "texts-user-notes";
    let other_file = "person.txt";
    fs::write(saves.join(foreign_hex), b"user text that program did not write").unwrap();
    fs::write(saves.join(foreign_name), b"mine").unwrap();
    fs::write(saves.join(other_file), b"mine").unwrap();
    drop((d, s));

    // Unaccepted pending open dropped without accept must NOT remove anything.
    let pending = SessionDisk::existing(&tmp.file("solve")).unwrap().prepare();
    let pending_store = JournalStore::open_pending(pending.clone()).unwrap();
    let (pending_docs, _) = docs(&tmp.file("solve"), &pending_store);
    pending_docs.restore().unwrap();
    assert!(saves.join(crash_whole).exists(), "unaccepted PendingOpen must not touch disk");
    drop((pending_docs, pending_store, pending));

    // Accepted opening holding the lock removes unselected program texts-* and nothing else.
    let locked_store = JournalStore::open(Box::new(FsDisk::new(&tmp.file("solve")).unwrap())).unwrap();
    let (locked_docs, _) = docs(&tmp.file("solve"), &locked_store);
    locked_docs.restore().unwrap();

    assert!(!saves.join(crash_whole).exists(), "D-017: unselected crash texts-* must be removed");
    assert!(!saves.join(crash_torn).exists(), "D-017: torn crash texts-* must be removed");
    assert!(!saves.join(crash_empty).exists(), "D-017: empty crash texts-* must be removed");
    assert!(saves.join(&current_file).exists(), "current selection must stay");
    assert!(saves.join(&prev_file).exists(), "previous selection must stay");
    assert_eq!(fs::read(saves.join(foreign_hex)).unwrap(), b"user text that program did not write");
    assert_eq!(fs::read(saves.join(foreign_name)).unwrap(), b"mine");
    assert_eq!(fs::read(saves.join(other_file)).unwrap(), b"mine");
}

// ----- D-020 -----

#[test]
fn d020_unconfirmed_log_no_duplicate_and_returning_doc_keeps_detached_and_dirty() {
    // Part 1: A write of the log that landed (`rename` succeeded) but could not be confirmed (`Syncs` failed,
    // and immediate post-error readback could not confirm) must not bring an edited document back a second time.
    struct FlakyReadAfterSyncFail {
        inner: FsFiles,
        hide_next_read: AtomicBool,
    }
    impl c600_session::documents::Files for FlakyReadAfterSyncFail {
        fn read(&self, file: &str) -> Result<Vec<u8>, c600_command::Error> {
            self.inner.read(file)
        }
        fn exists(&self, file: &str) -> Result<bool, c600_command::Error> {
            self.inner.exists(file)
        }
        fn existing(&self, file: &str) -> Result<Option<c600_session::documents::FilePlace>, c600_command::Error> {
            self.inner.existing(file)
        }
        fn place(&self, file: &str, make: bool) -> Result<c600_session::documents::FilePlace, c600_command::Error> {
            self.inner.place(file, make)
        }
        fn read_at(
            &self,
            file: &str,
            place: &c600_session::documents::FilePlace,
        ) -> Result<Vec<u8>, c600_command::Error> {
            if self.hide_next_read.swap(false, Ordering::AcqRel) {
                return Err(c600_command::Error::new(c600_session::code::DISK_FULL, "transient read error"));
            }
            self.inner.read_at(file, place)
        }
        fn digest_at(
            &self,
            file: &str,
            place: &c600_session::documents::FilePlace,
        ) -> Result<String, c600_command::Error> {
            self.read_at(file, place).map(|bytes| c600_digest::sha256_hex(&bytes))
        }
    }

    let tmp = Temp::new("d020");
    let s = Solve::new(&tmp);
    let saves_dir = tmp.empty("standalone_saves");
    let flaky = Arc::new(FlakyReadAfterSyncFail {
        inner: FsFiles::new(&saves_dir).unwrap(),
        hide_next_read: AtomicBool::new(false),
    });
    struct ArcFiles(Arc<FlakyReadAfterSyncFail>);
    impl c600_session::documents::Files for ArcFiles {
        fn read(&self, f: &str) -> Result<Vec<u8>, c600_command::Error> {
            self.0.read(f)
        }
        fn exists(&self, f: &str) -> Result<bool, c600_command::Error> {
            self.0.exists(f)
        }
        fn existing(&self, f: &str) -> Result<Option<c600_session::documents::FilePlace>, c600_command::Error> {
            self.0.existing(f)
        }
        fn place(&self, f: &str, m: bool) -> Result<c600_session::documents::FilePlace, c600_command::Error> {
            self.0.place(f, m)
        }
        fn read_at(&self, f: &str, p: &c600_session::documents::FilePlace) -> Result<Vec<u8>, c600_command::Error> {
            self.0.read_at(f, p)
        }
        fn digest_at(&self, f: &str, p: &c600_session::documents::FilePlace) -> Result<String, c600_command::Error> {
            self.0.digest_at(f, p)
        }
    }

    // Native-only solve folder before any recovery.json selection exists:
    let files = Folders::new(&s.path).unwrap();
    let mut store = DocumentStore::new(
        common::kernel(),
        Table::h08(),
        s.layer.store().history_reader(),
        Box::new(files.clone()),
        "session.c600log",
    );
    fs::create_dir_all(s.path.join("saves")).unwrap();
    let solve_flaky = Arc::new(FlakyReadAfterSyncFail {
        inner: FsFiles::inside(&s.path, "saves").unwrap(),
        hide_next_read: AtomicBool::new(false),
    });
    store.set_session_files(Box::new(ArcFiles(solve_flaky.clone())));
    // Note: without `private` (or even with `private` before `recovery.json` is written!):
    let mut d = SharedDocuments::new(store);
    d.restore().unwrap();
    let id = add_doc(&mut d, "first edit");

    // Fail the folder sync on `session.c600log` (after `texts-*` sync succeeded!) and hide the immediate post-error readback.
    let sync_count = Arc::new(AtomicUsize::new(0));
    let sync_count_hook = sync_count.clone();
    let flaky_hook = solve_flaky.clone();
    on_points(Some(Box::new(move |p| {
        if p == Point::Syncs {
            let n = sync_count_hook.fetch_add(1, Ordering::AcqRel);
            if n == 1 {
                flaky_hook.hide_next_read.store(true, Ordering::Release);
                return false;
            }
        }
        true
    })));
    assert!(d.save(SESSION_DOCUMENT).is_err());
    on_points(None);

    // User edits the open document further, then retries save!
    d.with(|st| st.edit(&id, b"second edit")).unwrap();
    d.save(SESSION_DOCUMENT).unwrap();
    assert_eq!(
        d.with(|st| st.open_documents().len()),
        1,
        "D-020: unconfirmed log write that landed must not bring edited document back a second time under a new id"
    );
    drop(flaky);

    // Part 2: Returning document equal in id and text to an open document must not drop its detached name or unsaved mark.
    let tmp2 = Temp::new("d020_join");
    let s2 = Solve::new(&tmp2);
    let scripts = tmp2.empty("scripts");
    fs::write(scripts.join("other.6cs"), b"same text").unwrap();

    // Write a selection containing detached, dirty tab `id = "untitled-1", name = Some("detached.6cs"), dirty = true`.
    let snap = Snapshot {
        active: Some("untitled-1".into()),
        preferences: None,
        tabs: vec![Tab {
            id: "untitled-1".into(),
            name: Some("detached.6cs".into()),
            kind: DocumentKind::Script,
            saved: Some(sha256_hex(b"earlier saved")),
            dirty: true,
            contents: Arc::new(b"same text".to_vec()),
        }],
    };
    fs::create_dir_all(s2.path.join("saves")).unwrap();
    {
        let k = common::kernel();
        let basis = s2.layer.store().history_reader().basis().unwrap();
        let disk = Fs::default();
        let b = Backup::new(&k, None, &disk).documents(&snap, &basis);
        let z = tmp2.file("snap.zip");
        b.write(&s2.layer.store().history_reader(), &s2.path, &z, &mut |_| {}, &run()).unwrap();
        let unpacked = tmp2.empty("unpacked");
        b.unpack(&z, &unpacked, &mut |_| {}, &run()).unwrap();
        fs::copy(unpacked.join("saves/documents"), s2.path.join("saves/documents")).unwrap();
        fs::copy(unpacked.join("saves/recovery.json"), s2.path.join("saves/recovery.json")).unwrap();
    }

    // Open store; before restore completes (stopped first), user creates `untitled-1` with `"same text"` (no detached name!).
    let (mut d2, _) = docs(&s2.path, s2.layer.store());
    assert!(d2.restore_stoppable(None, &AtomicBool::new(true)).is_err());
    let local_id = add_doc(&mut d2, "same text");
    assert_eq!(local_id, "untitled-1");
    d2.restore().unwrap();

    // Either `untitled-1-2` came back with detached="detached.6cs" and dirty=true, or detached name & dirty mark are preserved!
    let all_ids: Vec<String> = d2.with(|st| st.open_documents().into_iter().map(str::to_owned).collect());
    let has_detached_dirty = all_ids.iter().any(|doc_id| {
        let listed = d2.with(|st| st.listed(doc_id)).unwrap();
        listed.get("detached") == Some(&text("detached.6cs")) && listed.get("dirty") == Some(&Value::Bool(true))
    });
    assert!(
        has_detached_dirty,
        "D-020: returning document equal in id and text dropped its detached name or unsaved mark: {all_ids:?}"
    );
}

// ----- Step-by-step interruption walks ("How to work" #2 & "What must never happen") -----

struct StepStream {
    inner: Box<dyn Stream>,
    steps: Arc<AtomicUsize>,
    fail_at: usize,
}
impl StepStream {
    fn tick(&self) -> io::Result<()> {
        let n = self.steps.fetch_add(1, Ordering::SeqCst) + 1;
        if self.fail_at != 0 && n == self.fail_at {
            Err(io::Error::other(format!("injected backup stream stop at step {n}")))
        } else {
            Ok(())
        }
    }
}
impl Read for StepStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.tick()?;
        self.inner.read(buf)
    }
}
impl Write for StepStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.tick()?;
        self.inner.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}
impl Seek for StepStream {
    fn seek(&mut self, pos: io::SeekFrom) -> io::Result<u64> {
        self.inner.seek(pos)
    }
}
impl Stream for StepStream {
    fn sync(&self) -> io::Result<()> {
        self.tick()?;
        self.inner.sync()
    }
}

struct StepBackupDisk {
    inner: Fs,
    steps: Arc<AtomicUsize>,
    fail_at: usize,
}
impl StepBackupDisk {
    fn tick(&self) -> io::Result<()> {
        let n = self.steps.fetch_add(1, Ordering::SeqCst) + 1;
        if self.fail_at != 0 && n == self.fail_at {
            Err(io::Error::other(format!("injected backup disk stop at step {n}")))
        } else {
            Ok(())
        }
    }
}
impl BackupDisk for StepBackupDisk {
    fn single(&self) -> fn(&File) -> io::Result<()> {
        self.inner.single()
    }
    fn hold(&self, path: &Path, empty: bool) -> io::Result<Box<dyn Folder>> {
        self.tick()?;
        self.inner.hold(path, empty)
    }
    fn reserve(&self, path: &Path) -> Result<Box<dyn Folder>, c600_command::Error> {
        self.tick().map_err(|e| c600_command::Error::new(c600_session::code::DISK_FULL, e.to_string()))?;
        self.inner.reserve(path)
    }
    fn open(&self, path: &Path) -> io::Result<Box<dyn Stream>> {
        self.tick()?;
        Ok(Box::new(StepStream { inner: self.inner.open(path)?, steps: self.steps.clone(), fail_at: self.fail_at }))
    }
    fn create(&self, path: &Path) -> io::Result<Box<dyn Stream>> {
        self.tick()?;
        Ok(Box::new(StepStream { inner: self.inner.create(path)?, steps: self.steps.clone(), fail_at: self.fail_at }))
    }
    fn mkdir(&self, path: &Path) -> io::Result<()> {
        self.tick()?;
        self.inner.mkdir(path)
    }
    fn remove(&self, path: &Path, directory: bool) -> io::Result<()> {
        // Allow cleanup after the injected failure to remove our temp file cleanly.
        self.inner.remove(path, directory)
    }
    fn replace(&self, temporary: &Path, destination: &Path) -> io::Result<()> {
        self.tick()?;
        self.inner.replace(temporary, destination)
    }
    fn barrier(&self, path: &Path) -> io::Result<()> {
        self.tick()?;
        self.inner.barrier(path)
    }
}

#[test]
fn step_walk_backup_stops_at_every_step_and_holds_invariants() {
    let tmp = Temp::new("walk_backup");
    let mut prior = Solve::at(&tmp.file("prior_solve"));
    prior.commit(&[2]);
    let k = common::kernel();
    let base_disk = Fs::default();
    let base_backup = Backup::new(&k, None, &base_disk);
    let dest = tmp.file("out/archive.zip");
    fs::create_dir_all(dest.parent().unwrap()).unwrap();
    let prior_manifest =
        base_backup.write(&prior.layer.store().history_reader(), &prior.path, &dest, &mut |_| {}, &run()).unwrap();
    let prior_bytes = fs::read(&dest).unwrap();
    drop(prior);

    let mut live = Solve::new(&tmp);
    live.commit(&[1, 2]);
    live.set_record("rec", "val");
    let (mut d, _) = docs(&live.path, live.layer.store());
    d.restore().unwrap();
    let doc_id = add_doc(&mut d, "tab text");
    d.exit().unwrap();
    let expected_journal = fs::read(live.path.join("journal")).unwrap();

    // Dry run to count total steps.
    let count_steps = Arc::new(AtomicUsize::new(0));
    let dry_dest = tmp.file("out/dry.zip");
    let dry_disk = StepBackupDisk { inner: Fs::default(), steps: count_steps.clone(), fail_at: 0 };
    let expected_manifest = Backup::new(&k, None, &dry_disk)
        .write(&live.layer.store().history_reader(), &live.path, &dry_dest, &mut |_| {}, &run())
        .unwrap();
    let total = count_steps.load(Ordering::SeqCst);
    assert!(total >= 10, "expected granular backup steps, got {total}");
    fs::remove_file(&dry_dest).unwrap();

    for fail_at in 1..=total {
        fs::write(&dest, &prior_bytes).unwrap();
        let disk = StepBackupDisk { inner: Fs::default(), steps: Arc::new(AtomicUsize::new(0)), fail_at };
        let outcome = Backup::new(&k, None, &disk).write_deciding(
            &live.layer.store().history_reader(),
            &live.path,
            &dest,
            &mut |_| {},
            &run(),
            || true,
        );
        // No temporary files left behind in out/.
        let names: Vec<String> = fs::read_dir(dest.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["archive.zip"], "step {fail_at}: unexpected files in destination dir: {names:?}");
        assert_eq!(fs::read(live.path.join("journal")).unwrap(), expected_journal, "step {fail_at}: journal changed");

        match outcome {
            Publication::NotPublished(_) => {
                // Existing backup must be untouched and still openable!
                assert_eq!(fs::read(&dest).unwrap(), prior_bytes, "step {fail_at}: prior backup altered");
                assert_eq!(base_backup.verify(&dest, &mut |_| {}, &run()).unwrap(), prior_manifest);
            }
            Publication::DurabilityUncertain(m, _) => {
                // Never said "Published" when barrier failed; replaced archive is whole and openable.
                assert_eq!(m, expected_manifest);
                assert_eq!(base_backup.verify(&dest, &mut |_| {}, &run()).unwrap(), expected_manifest);
            }
            Publication::Published(m) => {
                panic!("step {fail_at}/{total} failed yet reported Published({m:?})");
            }
            Publication::Unknown(e) => {
                panic!("step {fail_at}/{total} unexpectedly reported Unknown({e:?})");
            }
        }
    }

    // Source solve and its lock release cleanly and reopen with all history and texts intact.
    drop((d, live));
    let reopened_disk = SessionDisk::existing(&tmp.file("solve")).unwrap();
    let pending = reopened_disk.prepare();
    let store = JournalStore::open_pending(pending.clone()).unwrap();
    let layer = CommandLayer::open(k.clone(), Table::h08().with_drafts(), secret(), store).unwrap();
    pending.accept(layer.revision().epoch).unwrap();
    let (back, _) = docs(&tmp.file("solve"), layer.store());
    back.restore().unwrap();
    assert_eq!(back.with(|st| st.document(&doc_id)).unwrap().get("contents"), Some(&text("tab text")));
}

#[test]
fn step_walk_save_of_texts_folder_copies_at_every_durable_step() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = Temp::new("walk_texts_copies");
    let dir = tmp.file("solve");
    let ext_dir = tmp.empty("ext");
    fs::write(ext_dir.join("linked.6cs"), b"linked-v1").unwrap();
    fs::write(ext_dir.join("bystander.txt"), b"untouched-bystander").unwrap();

    let mut s = Solve::at(&dir);
    s.commit(&[1]);
    let (mut d, folders) = docs(&dir, s.layer.store());
    let grant = folders.grant(&ext_dir).unwrap();
    d.restore().unwrap();
    let _ = d.open(&format!("{grant}/linked.6cs")).unwrap();
    let linked_id = "linked.6cs".to_owned();
    let draft_id = add_doc(&mut d, "v1");

    // Plant foreign files in solve root and saves/ before any save of texts!
    fs::create_dir_all(dir.join("saves")).unwrap();
    fs::write(dir.join("person-root.txt"), b"root-untouched").unwrap();
    fs::write(dir.join("saves/user-note.txt"), b"keep-me").unwrap();
    fs::write(dir.join("saves/texts-4444444444444444"), b"user-hex-file").unwrap();
    let damaged_bytes = b"corrupt-prior-log-bytes";
    fs::write(dir.join("saves/session.c600log"), damaged_bytes).unwrap();

    let snaps_root = tmp.empty("snaps");
    let counter = Arc::new(AtomicUsize::new(0));
    let phase = Arc::new(Mutex::new("gen1"));
    let take_snap = {
        let src = dir.clone();
        let dst_root = snaps_root.clone();
        let counter = counter.clone();
        let phase = phase.clone();
        Arc::new(move |tag: &str| {
            let n = counter.fetch_add(1, Ordering::SeqCst) + 1;
            let ph = *phase.lock().unwrap();
            let dst = dst_root.join(format!("step_{n:03}_{ph}_{tag}"));
            copy_tree(&src, &dst);
        })
    };
    let snap_durable = take_snap.clone();
    on_durable_step(Some(Box::new(move |tag, _| {
        snap_durable(tag);
    })));

    // Run gen 1 (creates numbered, copies damaged log aside, writes texts-*, log, places.json, recovery.json),
    // gen 2 (advances previous), and gen 3 (retires gen 1)!
    d.exit().unwrap();
    *phase.lock().unwrap() = "gen2";
    d.with(|st| st.edit(&draft_id, b"v2")).unwrap();
    d.exit().unwrap();
    *phase.lock().unwrap() = "gen3";
    d.with(|st| st.edit(&draft_id, b"v3")).unwrap();
    d.exit().unwrap();

    on_durable_step(None);
    drop((d, s));
    take_snap("final");

    let mut copies: Vec<PathBuf> = fs::read_dir(&snaps_root).unwrap().map(|e| e.unwrap().path()).collect();
    copies.sort();
    assert!(copies.len() >= 12, "expected folder copies across gen1..gen3 durable steps, got {}", copies.len());

    let mut saw_v1 = false;
    let mut saw_v2 = false;
    let mut saw_v3 = false;
    for copy_dir in copies {
        let label = copy_dir.file_name().unwrap().to_string_lossy().into_owned();
        let c_saves = copy_dir.join("saves");

        // Foreign files that the program did not write must NEVER change at any step.
        assert_eq!(fs::read(copy_dir.join("person-root.txt")).unwrap(), b"root-untouched", "{label}");
        assert_eq!(fs::read(c_saves.join("user-note.txt")).unwrap(), b"keep-me", "{label}");
        assert_eq!(fs::read(c_saves.join("texts-4444444444444444")).unwrap(), b"user-hex-file", "{label}");
        assert_eq!(fs::read(ext_dir.join("bystander.txt")).unwrap(), b"untouched-bystander", "{label}");

        // Prior damaged log bytes must never be overwritten without a copy!
        if let Ok(cur_log) = fs::read(c_saves.join("session.c600log")) {
            if cur_log != damaged_bytes {
                assert_eq!(
                    fs::read(c_saves.join("session.unread-1.c600log"))
                        .unwrap_or_else(|_| panic!("{label}: damaged log overwritten without copy")),
                    damaged_bytes
                );
            }
        }

        // Record every whole `texts-*` present in the copy before opening, so we verify sweep keeps any unique text!
        let mut whole_before = Vec::new();
        if let Ok(rd) = fs::read_dir(&c_saves) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.starts_with("texts-") {
                    if let Ok(mut f) = File::open(e.path()) {
                        if let Ok(snap) = Snapshot::read(&mut f) {
                            whole_before.push((name, snap));
                        }
                    }
                }
            }
        }

        // Open the copied folder under lock (as after a real power cut where Drop never ran!).
        let st = JournalStore::open(Box::new(FsDisk::new(&copy_dir).unwrap())).unwrap();
        let (reopened, rf) = docs(&copy_dir, &st);
        let _ = rf.grant(&ext_dir).unwrap();
        let retiring_file = fs::read(c_saves.join("recovery.json"))
            .ok()
            .and_then(|b| json::parse(&b).ok())
            .and_then(|v| v.get("retiring")?.get("file")?.as_str().map(str::to_owned));
        let had_selection = c_saves.join("recovery.json").exists();
        reopened.restore().unwrap_or_else(|e| panic!("{label}: restore failed on copied folder: {e:?}"));

        for (wname, wsnap) in &whole_before {
            if retiring_file.as_deref() == Some(wname.as_str()) {
                continue;
            }
            let all_in_open = had_selection
                && wsnap.tabs.iter().all(|t| {
                    reopened
                        .with(|s| s.document(&t.id).ok())
                        .and_then(|v| v.get("contents").and_then(Value::as_str).map(|c| c.as_bytes() == *t.contents))
                        .unwrap_or(false)
                });
            if !all_in_open && !wsnap.tabs.is_empty() {
                assert!(
                    c_saves.join(wname).exists(),
                    "{label}: sweep removed whole `{wname}` holding text not in confirmed selection!"
                );
            }
        }

        let mut ids: Vec<String> = reopened.with(|s| s.open_documents().into_iter().map(str::to_owned).collect());
        ids.sort();
        // Nothing is ever under a second id (-2, -3).
        assert!(!ids.iter().any(|x| x.ends_with("-2") || x.ends_with("-3")), "{label}: second id in {ids:?}");

        let mut expected_ids = vec![linked_id.clone(), draft_id.clone()];
        expected_ids.sort();
        if !had_selection {
            // Before gen1's `recovery.json` rename: either pre-`write_log` (0 confirmed tabs, damaged prior log put aside)
            // or between `write_log` and `recovery.json` rename (`session.c600log` already holds gen1's open tabs!).
            if !ids.is_empty() {
                assert_eq!(ids, expected_ids, "{label}: every text from native log must stand once: {ids:?}");
                assert_eq!(
                    reopened.with(|s| s.document(&linked_id)).unwrap().get("contents"),
                    Some(&text("linked-v1"))
                );
                assert_eq!(reopened.with(|s| s.document(&draft_id)).unwrap().get("contents"), Some(&text("v1")));
                saw_v1 = true;
            }
        } else {
            // Every text stands exactly once, and its newest saved or newest confirmed version is there!
            assert_eq!(ids, expected_ids, "{label}: every text must stand once: {ids:?}");
            assert_eq!(reopened.with(|s| s.document(&linked_id)).unwrap().get("contents"), Some(&text("linked-v1")));
            let body = reopened
                .with(|s| s.document(&draft_id))
                .unwrap()
                .get("contents")
                .and_then(Value::as_str)
                .unwrap()
                .to_owned();
            if label.contains("_gen1_") {
                assert_eq!(body, "v1", "{label}");
                saw_v1 = true;
            } else if label.contains("_gen2_") {
                assert!(matches!(body.as_str(), "v1" | "v2"), "{label}: got {body}");
                saw_v2 |= body == "v2";
            } else {
                assert!(matches!(body.as_str(), "v2" | "v3"), "{label}: got {body}");
                saw_v3 |= body == "v3";
            }

            // If a pre-commit newer whole `texts-*` (e.g. "v2" written before recovery.json advanced from "v1")
            // stood in the copied folder, Point 5's sweep MUST NOT have deleted it when recovery.json still named "v1"!
        }
    }
    assert!(saw_v1 && saw_v2 && saw_v3, "walk must observe v1, v2, and v3 commits ({saw_v1}, {saw_v2}, {saw_v3})");
}

// ----- Round 2: Points 1..9 and Real-Crash Folder-Copy Walks -----

fn jumble_menu() -> c600_kernel::IdentityBlock {
    static MENU: std::sync::OnceLock<c600_kernel::IdentityBlock> = std::sync::OnceLock::new();
    MENU.get_or_init(|| {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let ctx = Context::load(&root.join("assets")).unwrap();
        let rec = json::parse(&fs::read(root.join("research/jumbling/fixtures/wj-I_a.json")).unwrap()).unwrap();
        let m = Menu::from_record(&ctx, rec.get("menu").unwrap()).unwrap();
        ctx.identity(Some(&m))
    })
    .clone()
}

fn copy_tree(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let ty = entry.file_type().unwrap();
        let to = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_tree(&entry.path(), &to);
        } else if ty.is_file() {
            fs::copy(entry.path(), &to).unwrap();
        }
    }
}

fn saves_snapshot(saves: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Ok(rd) = fs::read_dir(saves) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let digest = fs::read(e.path()).map(|b| sha256_hex(&b)).unwrap_or_else(|e| format!("err:{}", e.kind()));
            out.push((name, digest));
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// The saved texts are read, nothing is made or typed, and the solve is left again, as for a practice copy of it: nothing in
/// its `saves` is written anew. A text that came since is kept as ever.
#[test]
fn a_solve_that_was_only_looked_at_keeps_its_saves_by_a_byte() {
    let tmp = Temp::new("looked");
    let mut s = Solve::new(&tmp);
    s.commit(&[1]);
    let saves = s.path.join("saves");
    let (mut d, _) = docs(&s.path, s.layer.store());
    d.restore().unwrap();
    d.exit().unwrap();
    for body in [None, Some("kept")] {
        let before = saves_snapshot(&saves);
        assert!(before.iter().any(|(name, _)| name == "recovery.json"), "{before:?}");
        let (mut d, _) = docs(&s.path, s.layer.store());
        d.restore().unwrap();
        d.forget().unwrap();
        assert_eq!(saves_snapshot(&saves), before);
        if let Some(body) = body {
            add_doc(&mut d, body);
        }
        d.exit().unwrap();
        assert_ne!(saves_snapshot(&saves), before);
    }
    let (mut d, _) = docs(&s.path, s.layer.store());
    d.restore().unwrap();
    assert_eq!(d.with(|s| s.open_documents().len()), 1);
}

#[test]
fn r2_1_recover_refuses_io_or_newer_version_and_renames_damaged_selected_texts() {
    // 1. Newer version in `recovery.json` must refuse with `VERSION` and leave files untouched.
    let tmp = Temp::new("r2_1");
    let mut s = Solve::new(&tmp);
    s.commit(&[1]);
    let (mut d, _) = docs(&s.path, s.layer.store());
    d.restore().unwrap();
    let id = add_doc(&mut d, "precious v1");
    d.exit().unwrap();
    let saves = s.path.join("saves");
    let rec_v2 = fs::read(saves.join("recovery.json")).unwrap();
    let mut parsed = json::parse(&rec_v2).unwrap();
    let sel_name = parsed.get("file").unwrap().as_str().unwrap().to_owned();
    if let Value::Object(ref mut map) = parsed {
        map.insert("version".into(), Value::Int(3));
    }
    let rec_v3 = parsed.canonical().into_bytes();
    fs::write(saves.join("recovery.json"), &rec_v3).unwrap();
    drop((d, s));

    let solve_dir = tmp.file("solve");
    let store = JournalStore::open(Box::new(FsDisk::new(&solve_dir).unwrap())).unwrap();
    let (reopened, _) = docs(&solve_dir, &store);
    assert!(reopened.restore().is_err());
    let err_ver = reopened.recover().expect_err("R2-1: newer recovery.json version must refuse recover()");
    assert_eq!(err_ver.code, c600_session::persist::codes::VERSION, "expected VERSION refusal, got {err_ver:?}");
    assert_eq!(fs::read(saves.join("recovery.json")).unwrap(), rec_v3, "newer recovery.json must not be overwritten");
    drop((reopened, store));

    // 2. I/O error (e.g. antivirus/ACL lock) on selected `texts-*` must refuse with reason and change nothing.
    fs::write(saves.join("recovery.json"), &rec_v2).unwrap();
    let before_io = saves_snapshot(&saves);
    {
        let _locked = UnreadableGuard::deny_all(&saves.join(&sel_name));
        let store = JournalStore::open(Box::new(FsDisk::new(&solve_dir).unwrap())).unwrap();
        let (reopened, _) = docs(&solve_dir, &store);
        assert!(reopened.restore().is_err());
        let err_io = reopened.recover().expect_err("R2-1: I/O error on selected texts-* must refuse recover()");
        assert_eq!(err_io.code, c600_session::code::DISK_FULL, "expected I/O refusal, got {err_io:?}");
    }
    assert_eq!(saves_snapshot(&saves), before_io, "R2-1: refused I/O recover must change nothing on disk");

    // 3. One flipped byte in selected `texts-*` puts it aside under a non-sweepable name BEFORE writing new selection,
    // so even the NEXT locked opening's sweep keeps the damaged bytes intact!
    let mut damaged_sel = fs::read(saves.join(&sel_name)).unwrap();
    let last = damaged_sel.len() - 1;
    damaged_sel[last] ^= 0x01;
    fs::write(saves.join(&sel_name), &damaged_sel).unwrap();

    let store3 = JournalStore::open(Box::new(FsDisk::new(&solve_dir).unwrap())).unwrap();
    let (reopened3, _) = docs(&solve_dir, &store3);
    assert!(reopened3.restore().is_err());
    reopened3.recover().expect("R2-1: proven-damaged selected texts-* recovers");
    assert_eq!(reopened3.with(|st| st.document(&id)).unwrap().get("contents"), Some(&text("precious v1")));
    assert!(
        !saves.join(&sel_name).exists(),
        "R2-1: damaged selected file must no longer wear a sweepable texts-* name"
    );
    drop((reopened3, store3));

    // Next locked opening runs sweep_if_locked: the put-aside bytes MUST still stand on disk!
    let store4 = JournalStore::open(Box::new(FsDisk::new(&solve_dir).unwrap())).unwrap();
    let (reopened4, _) = docs(&solve_dir, &store4);
    reopened4.restore().unwrap();
    assert_eq!(reopened4.with(|st| st.document(&id)).unwrap().get("contents"), Some(&text("precious v1")));
    let kept_damaged = fs::read_dir(&saves)
        .unwrap()
        .flatten()
        .find(|e| e.file_name().to_string_lossy().starts_with(&format!("{sel_name}.unread-")))
        .expect("R2-1: damaged selected texts-* must remain under <file>.unread-<n> across next opening's sweep");
    assert_eq!(fs::read(kept_damaged.path()).unwrap(), damaged_sel);
}

/// Never: one flipped byte makes the kept texts look like those of a later version, so that nobody can have them back. Their
/// digest stands in the selection, so it is asked before anything that they say of their version or of a document's kind.
#[test]
fn a_flipped_byte_is_damage_and_no_later_version() {
    for (case, say, by) in [("version", "\"version\":1", 2), ("kind", "\"kind\":\"script\"", 1)] {
        let tmp = Temp::new(&format!("flipped-{case}"));
        let mut s = Solve::new(&tmp);
        s.commit(&[1]);
        let (mut d, _) = docs(&s.path, s.layer.store());
        d.restore().unwrap();
        let id = add_doc(&mut d, "precious");
        d.exit().unwrap();
        drop((d, s));
        let (solve, saves) = (tmp.file("solve"), tmp.file("solve").join("saves"));
        let selection = json::parse(&fs::read(saves.join("recovery.json")).unwrap()).unwrap();
        let selected = saves.join(selection.get("file").and_then(Value::as_str).unwrap());
        let mut bytes = fs::read(&selected).unwrap();
        let at = bytes.windows(say.len()).position(|part| part == say.as_bytes()).unwrap() + say.len() - 1;
        bytes[at - usize::from(case == "kind")] ^= by;
        fs::write(&selected, &bytes).unwrap();

        let store = JournalStore::open(Box::new(FsDisk::new(&solve).unwrap())).unwrap();
        let (again, _) = docs(&solve, &store);
        assert_ne!(again.restore().unwrap_err().code, c600_session::persist::codes::VERSION, "{case}");
        again.recover().unwrap_or_else(|e| panic!("{case}: {e:?}"));
        assert_eq!(again.with(|st| st.document(&id)).unwrap().get("contents"), Some(&text("precious")), "{case}");
    }
}

#[test]
fn r2_2_stop_during_recover_changes_nothing() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = Temp::new("r2_2");
    let mut s = Solve::new(&tmp);
    s.commit(&[1]);
    let (mut d, _) = docs(&s.path, s.layer.store());
    d.restore().unwrap();
    let big = "x".repeat(5 * 1024 * 1024);
    let _id = add_doc(&mut d, &big);
    d.exit().unwrap();
    let saves = s.path.join("saves");
    fs::write(saves.join("recovery.json"), b"damaged-recovery").unwrap();
    let before_disk = saves_snapshot(&saves);
    drop((d, s));

    // Trigger stop mid-recover when sync_directory runs during prepare (after reading has already started!).
    let solve_dir = tmp.file("solve");
    let store = JournalStore::open(Box::new(FsDisk::new(&solve_dir).unwrap())).unwrap();
    let (reopened, _) = docs(&solve_dir, &store);
    assert!(reopened.restore().is_err());
    let before_drafts = reopened.with(|st| st.drafts());

    let stop = Arc::new(AtomicBool::new(false));
    let stop_for_hook = stop.clone();
    on_sync_directory(Some(Box::new(move |_| {
        stop_for_hook.store(true, Ordering::Release);
        None
    })));
    let res = reopened.recover_stoppable(None, &stop);
    on_sync_directory(None);

    let err = res.expect_err("R2-2: stop in the middle of recover must return BY_USER");
    assert_eq!(err.code, code::BY_USER, "expected BY_USER, got {err:?}");
    assert_eq!(saves_snapshot(&saves), before_disk, "R2-2: stopped recover must leave disk completely unchanged");
    assert!(reopened.with(|st| st.open_documents().is_empty()), "R2-2: stopped recover must not mutate open documents");
    assert_eq!(reopened.with(|st| st.drafts()), before_drafts, "R2-2: stopped recover must not mutate drafts state");
}

#[test]
fn r2_3_recover_refuses_unreadable_log_instead_of_ignoring_it() {
    let tmp = Temp::new("r2_3");
    let mut s = Solve::new(&tmp);
    s.commit(&[1]);
    let (mut d, _) = docs(&s.path, s.layer.store());
    d.restore().unwrap();
    add_doc(&mut d, "draft");
    d.exit().unwrap();
    let saves = s.path.join("saves");
    fs::write(saves.join("recovery.json"), b"damaged-rec").unwrap();
    let before_disk = saves_snapshot(&saves);
    drop((d, s));

    let solve_dir = tmp.file("solve");
    {
        let _deny_log = UnreadableGuard::deny_all(&saves.join("session.c600log"));
        let store = JournalStore::open(Box::new(FsDisk::new(&solve_dir).unwrap())).unwrap();
        let (reopened, _) = docs(&solve_dir, &store);
        assert!(reopened.restore().is_err());
        let err = reopened.recover().expect_err("R2-3: unreadable session.c600log must refuse recover()");
        assert!(
            err.detail.contains("session.c600log") && err.detail.contains("does not read"),
            "expected I/O refusal on unreadable log, got {err:?}"
        );
    }
    assert_eq!(saves_snapshot(&saves), before_disk, "R2-3: refused recover must not write over or alter anything");
}

#[test]
fn r2_4_recover_picks_one_newest_whole_source_or_asks_choice() {
    // Part A: `recovery.json` is whole (`head.current` damaged, `head.previous` whole):
    // closed/discarded texts from older generations and stale `session.c600log` must NOT come back as -2/-3!
    let tmp = Temp::new("r2_4a");
    let mut s = Solve::new(&tmp);
    s.commit(&[1]);
    let (mut d, _) = docs(&s.path, s.layer.store());
    d.restore().unwrap();
    let closed_id = add_doc(&mut d, "throwaway closed tab");
    let kept_id = add_doc(&mut d, "v1 old text");
    d.exit().unwrap(); // writes texts-1 AND session.c600log containing BOTH closed_id and kept_id("v1 old text")

    d.close(&closed_id, true).unwrap();
    d.with(|st| st.edit(&kept_id, b"v2 newest whole")).unwrap();
    select(&d); // gen 2: recovery-<zip1>.zip (ONLY kept_id = "v2 newest whole"); session.c600log still has v1 + closed_id!

    d.with(|st| st.edit(&kept_id, b"v3 damaged")).unwrap();
    select(&d); // gen 3: current = recovery-<zip2>.zip, previous = recovery-<zip1>.zip, retiring = texts-1
    let saves = s.path.join("saves");
    let rec = json::parse(&fs::read(saves.join("recovery.json")).unwrap()).unwrap();
    let cur_zip = rec.get("file").unwrap().as_str().unwrap().to_owned();
    let mut zip_bytes = fs::read(saves.join(&cur_zip)).unwrap();
    let mid = zip_bytes.len() / 2;
    zip_bytes[mid] ^= 0xff;
    fs::write(saves.join(&cur_zip), &zip_bytes).unwrap();
    drop((d, s));

    let solve_dir = tmp.file("solve");
    let store = JournalStore::open(Box::new(FsDisk::new(&solve_dir).unwrap())).unwrap();
    let (reopened, _) = docs(&solve_dir, &store);
    assert!(reopened.restore().is_err());
    reopened.recover().expect("R2-4A: recover picks proven-newest whole previous generation");
    let open_ids: Vec<String> = reopened.with(|st| st.open_documents().into_iter().map(str::to_owned).collect());
    assert_eq!(open_ids, vec![kept_id.clone()], "R2-4A: closed tab or -2 duplicate came back: {open_ids:?}");
    assert_eq!(reopened.with(|st| st.document(&kept_id)).unwrap().get("contents"), Some(&text("v2 newest whole")));
    drop((reopened, store));

    // Part B: Damaged `recovery.json` with two distinct whole `texts-*` files whose order cannot be proven:
    // state lists candidates in `good` and `recover()` without a choice refuses with CONFIRMATION_REQUIRED!
    let tmp_b = Temp::new("r2_4b");
    let mut sb = Solve::new(&tmp_b);
    sb.commit(&[1]);
    let (mut db, _) = docs(&sb.path, sb.layer.store());
    db.restore().unwrap();
    let id_b = add_doc(&mut db, "older text");
    db.exit().unwrap();
    let saves_b = sb.path.join("saves");
    let older_file = json::parse(&fs::read(saves_b.join("recovery.json")).unwrap())
        .unwrap()
        .get("file")
        .unwrap()
        .as_str()
        .unwrap()
        .to_owned();
    db.with(|st| st.edit(&id_b, b"newer text")).unwrap();
    db.exit().unwrap(); // saves/ now has two distinct whole texts-* files (`current` and `previous`)!
    let newer_file = json::parse(&fs::read(saves_b.join("recovery.json")).unwrap())
        .unwrap()
        .get("file")
        .unwrap()
        .as_str()
        .unwrap()
        .to_owned();
    fs::write(saves_b.join("recovery.json"), b"corrupt-recovery-json").unwrap();
    let before_b = saves_snapshot(&saves_b);
    drop((db, sb));

    let dir_b = tmp_b.file("solve");
    let store_b = JournalStore::open(Box::new(FsDisk::new(&dir_b).unwrap())).unwrap();
    let (reopened_b, _) = docs(&dir_b, &store_b);
    assert!(reopened_b.restore().is_err());
    let good_b = reopened_b
        .with(|st| st.drafts())
        .get("good")
        .and_then(Value::as_array)
        .map(<[Value]>::to_vec)
        .unwrap_or_default();
    assert!(good_b.len() >= 2, "R2-4B: drafts.good must list the candidate whole sources: {good_b:?}");
    let err_b = reopened_b
        .recover()
        .expect_err("R2-4B: unrankable distinct generations must require user choice instead of joining all");
    assert_eq!(err_b.code, code::CONFIRMATION_REQUIRED, "expected CONFIRMATION_REQUIRED, got {err_b:?}");
    assert_eq!(saves_snapshot(&saves_b), before_b, "R2-4B: refused recover must change nothing on disk");

    // Once the person chooses `newer_file`, only `newer_file` is joined; `older_file` stays on disk and is named!
    reopened_b.recover_from(Some(&newer_file), None, &run()).expect("R2-4B: recover_from chosen candidate succeeds");
    assert_eq!(reopened_b.with(|st| st.open_documents().len()), 1);
    assert_eq!(reopened_b.with(|st| st.document(&id_b)).unwrap().get("contents"), Some(&text("newer text")));
    assert!(saves_b.join(&older_file).exists(), "R2-4B: unchosen older generation must stay on disk");
    let kept_b: Vec<String> = reopened_b
        .with(|st| st.drafts())
        .get("kept")
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect();
    assert!(kept_b.contains(&older_file), "R2-4B: unchosen file must be named in kept: {kept_b:?}");
}

#[test]
fn r2_5_sweep_keeps_whole_unselected_texts_with_unique_content_or_flipped_byte() {
    let tmp = Temp::new("r2_5");
    let s = Solve::new(&tmp);
    let (mut d, _) = docs(&s.path, s.layer.store());
    d.restore().unwrap();
    let id1 = add_doc(&mut d, "v1");
    d.exit().unwrap();
    let saves = s.path.join("saves");
    let rec_v1 = fs::read(saves.join("recovery.json")).unwrap();
    let file_v1 = json::parse(&rec_v1).unwrap().get("file").unwrap().as_str().unwrap().to_owned();
    let bytes_v1 = fs::read(saves.join(&file_v1)).unwrap();

    // Advance to v2 + add second doc, then roll recovery.json back to v1 (cloud rollback!).
    d.with(|st| st.edit(&id1, b"v2-cloud-ahead")).unwrap();
    let _id2 = add_doc(&mut d, "only-in-v2");
    d.exit().unwrap();
    let rec_v2 = fs::read(saves.join("recovery.json")).unwrap();
    let file_v2 = json::parse(&rec_v2).unwrap().get("file").unwrap().as_str().unwrap().to_owned();
    let bytes_v2 = fs::read(saves.join(&file_v2)).unwrap();

    // Also plant a damaged `texts-*` (1 flipped byte in tab payload, NOT cut off), plus true remainders.
    let damaged_name = "texts-ffffffffffffffff";
    let mut damaged_bytes = bytes_v1.clone();
    let end = damaged_bytes.len() - 1;
    damaged_bytes[end] ^= 0x01;
    fs::write(saves.join(damaged_name), &damaged_bytes).unwrap();

    let empty_rem = "texts-0000000000000000";
    let cutoff_rem = "texts-1111111111111111";
    let subset_rem = "texts-2222222222222222";
    fs::write(saves.join(empty_rem), b"").unwrap();
    fs::write(saves.join(cutoff_rem), &bytes_v1[..25]).unwrap();
    fs::write(saves.join(subset_rem), &bytes_v1).unwrap();

    // Roll recovery.json back to rec_v1!
    fs::write(saves.join("recovery.json"), &rec_v1).unwrap();
    drop((d, s));

    let solve_dir = tmp.file("solve");
    let store = JournalStore::open(Box::new(FsDisk::new(&solve_dir).unwrap())).unwrap();
    let (reopened, _) = docs(&solve_dir, &store);
    reopened.restore().unwrap();

    assert!(!saves.join(empty_rem).exists(), "R2-5: empty remainder should be swept");
    assert!(!saves.join(cutoff_rem).exists(), "R2-5: cut-off remainder should be swept");
    assert!(!saves.join(subset_rem).exists(), "R2-5: equal-in-selection remainder should be swept");
    assert_eq!(
        fs::read(saves.join(&file_v2)).expect("R2-5: rolled-back whole texts-* with unique text must NOT be swept!"),
        bytes_v2
    );
    assert_eq!(
        fs::read(saves.join(damaged_name)).expect("R2-5: damaged texts-* with flipped byte must NOT be swept!"),
        damaged_bytes
    );
}

#[test]
fn r2_6_opening_accepts_deep_link_outside_while_backup_refuses_it() {
    let tmp = Temp::new("r2_6");
    let mut s = Solve::new(&tmp);
    s.commit(&[1]);
    drop(s);

    let solve_dir = tmp.file("solve");
    let outside = tmp.empty("outside");
    fs::write(outside.join("secret.txt"), b"outside").unwrap();
    fs::create_dir_all(solve_dir.join("nested")).unwrap();
    common::link_folder(&solve_dir.join("nested/deep_escape"), &outside);

    // Opening MUST still accept existing solves with a deeper link leading outside.
    admission::solve(&solve_dir).expect("R2-6: admission::solve must accept solve that opened before");
    let sd = SessionDisk::existing(&solve_dir).expect("R2-6: SessionDisk::existing must open solve with deep link");
    let st = JournalStore::open_pending(sd.prepare()).unwrap();

    // Only backup refuses such a link.
    let k = common::kernel();
    let disk = Fs::default();
    let b = Backup::new(&k, None, &disk);
    assert!(
        b.write(&st.history_reader(), &solve_dir, &tmp.file("out.zip"), &mut |_| {}, &run()).is_err(),
        "R2-6: backup must refuse deep link inside solve leading outside"
    );
}

#[test]
fn r2_7_backup_discloses_checkpoints_and_uncarried_saves_files() {
    let tmp = Temp::new("r2_7");
    let mut s = Solve::new(&tmp);
    s.commit(&[1]);
    let (mut d, _) = docs(&s.path, s.layer.store());
    d.restore().unwrap();
    add_doc(&mut d, "carried text");
    d.exit().unwrap();

    let k = common::kernel();
    let disk = Fs::default();
    let b = Backup::new(&k, None, &disk);
    let saves = s.path.join("saves");

    for (tag, rel, body) in [
        ("ckpt", "session.checkpoint-1.c600log", &b"checkpoint log"[..]),
        ("user_doc", "documents", &b"person own documents file"[..]),
        ("user_texts", "texts-0123456789abcdef", &b"person own texts file"[..]),
        ("unselected_zip", "recovery-0123456789abcdef.zip", &b"old checkpoint"[..]),
    ] {
        let p = saves.join(rel);
        fs::write(&p, body).unwrap();
        let zip = tmp.file(&format!("{tag}.zip"));
        let m = b.write(&s.layer.store().history_reader(), &s.path, &zip, &mut |_| {}, &run()).unwrap();
        fs::remove_file(&p).unwrap();
        let Json::List(excl) = m.get("payload").unwrap().get("excluded").unwrap() else { panic!() };
        assert!(
            excl.contains(&Json::text("unrelated session entries")),
            "R2-7: uncarried `saves/{rel}` was left out of backup without saying so: {excl:?}"
        );
    }

    // Also test a person's non-empty file at `saves/numbered`!
    fs::write(saves.join("numbered"), b"person notes in numbered").unwrap();
    let zip_num = tmp.file("numbered.zip");
    let m_num = b.write(&s.layer.store().history_reader(), &s.path, &zip_num, &mut |_| {}, &run()).unwrap();
    fs::write(saves.join("numbered"), b"").unwrap();
    let Json::List(excl_num) = m_num.get("payload").unwrap().get("excluded").unwrap() else { panic!() };
    assert!(
        excl_num.contains(&Json::text("unrelated session entries")),
        "R2-7: non-empty `saves/numbered` was left out without saying so: {excl_num:?}"
    );
}

#[test]
fn r2_8_unconfirmed_folder_carries_readback_notice_or_keeps_prior_refusal() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = Temp::new("r2_8");
    let mut s = Solve::new(&tmp);
    s.commit(&[1]);
    let k = common::kernel();
    let disk = Fs::default();
    let b = Backup::new(&k, None, &disk);
    let src_zip = tmp.file("src.zip");
    b.write(&s.layer.store().history_reader(), &s.path, &src_zip, &mut |_| {}, &run()).unwrap();

    let share = tmp.empty("share_r2_8");
    let canonical_share = fs::canonicalize(&share).unwrap();
    let os_code: i32 = if cfg!(windows) { 50 } else { 22 };
    let share_hook = canonical_share.clone();
    let raw_share = share.clone();
    on_sync_directory(Some(Box::new(move |p| {
        let under = p == raw_share
            || p.starts_with(&raw_share)
            || fs::canonicalize(p).is_ok_and(|c| c == share_hook || c.starts_with(&share_hook));
        under.then(|| Err(io::Error::from_raw_os_error(os_code)))
    })));

    // 1. Fresh::publish (new solve) cannot carry a notice in Ok(Built) -> must keep NotOpen refusal!
    let new_place = share.join("new_solve");
    let fresh = Fresh::start(&new_place, admission::SOLVE).unwrap();
    let _ = JournalStore::fresh(&fresh).unwrap();
    let fresh_res = fresh.publish(|| Ok(()));
    assert!(
        matches!(fresh_res, Err(NotOpen::Refused(_) | NotOpen::Published(_))),
        "R2-8: Fresh::publish on unconfirmed folder must keep NotOpen refusal"
    );

    // 2. Staged::publish (restore) cannot carry a notice in Ok(Built) -> must keep NotOpen refusal!
    let rest_place = share.join("restored_solve");
    let fresh_r = Fresh::start(&rest_place, admission::SOLVE).unwrap();
    let staged = b.stage(&src_zip, fresh_r, &mut |_| {}, &run()).unwrap();
    let rest_res = staged.publish(|| true);
    assert!(
        matches!(rest_res, Err(NotOpen::Refused(_) | NotOpen::Published(_))),
        "R2-8: restore publish on unconfirmed folder must keep NotOpen refusal"
    );

    // 3. Backup::write_deciding returns DurabilityUncertain with readback notice on EVERY backup to share.
    for i in [1, 2] {
        let out_z = share.join(format!("out-{i}.zip"));
        match b.write_deciding(&s.layer.store().history_reader(), &s.path, &out_z, &mut |_| {}, &run(), || true) {
            Publication::DurabilityUncertain(_, err) => assert!(
                err.detail.contains("written and read back, but this place can not confirm that it is durable"),
                "backup #{i} missing readback notice: {}",
                err.detail
            ),
            other => panic!("R2-8: backup #{i} must not end as Published on unconfirmed share: {other:?}"),
        }
    }

    // 4. DocumentStore export_reserved also carries the readback notice in its Value answer!
    let mut ds = DocumentStore::new(
        k.clone(),
        Table::h08(),
        s.layer.store().history_reader(),
        Box::new(FsFiles::new(&share).unwrap()),
        "session.c600log",
    );
    let res_exp = ds.reserve(LogFormat::Log, "exp.c600log").unwrap();
    let exp_ans = ds.export_reserved(&res_exp).unwrap();
    on_sync_directory(None);
    assert_eq!(
        exp_ans.get("unconfirmed").and_then(Value::as_str),
        Some("written and read back, but this place can not confirm that it is durable"),
        "R2-8: export_reserved answer must carry unconfirmed readback notice: {exp_ans:?}"
    );
}

#[test]
fn r2_9_publish_stores_menu_so_recover_reads_jumbling_zip() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = Temp::new("r2_9");
    let s = Solve::new(&tmp);
    let (mut d, _) = docs(&s.path, s.layer.store());
    d.restore().unwrap();
    let id = add_doc(&mut d, "jumble text");
    let m = jumble_menu();
    let cp = d.capture(|| None).unwrap().checkpoint(Some(&m), &mut |_| {}, &run()).unwrap();
    let cp_name = cp.name().to_owned();

    on_points(Some(Box::new(|p| p != Point::Syncs)));
    let err = cp.select(&run()).unwrap_err();
    on_points(None);
    assert_eq!(err.code, code::COMMIT_FATE);

    // `d.recover()` WITHOUT passing `menu` must use the menu stored by `publish` and confirm `cp_name`,
    // NOT fall into Point 1 recovery rewrite!
    d.recover().expect("R2-9: recover() must use menu stored by publish");
    let head = json::parse(&fs::read(s.path.join("saves/recovery.json")).unwrap()).unwrap();
    assert_eq!(
        head.get("file").and_then(Value::as_str),
        Some(cp_name.as_str()),
        "R2-9: recover() fell into Point 1 and replaced jumbling zip selection instead of confirming it!"
    );
    assert_eq!(d.with(|st| st.document(&id)).unwrap().get("contents"), Some(&text("jumble text")));
}

#[test]
fn r2_walk_recover_damaged_recovery_json_and_damaged_selected_texts() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    for damaged_kind in ["recovery_json", "selected_texts"] {
        let tmp = Temp::new(&format!("r2_walk_{damaged_kind}"));
        let src_dir = tmp.file("solve");
        let mut s = Solve::at(&src_dir);
        s.commit(&[1]);
        let (mut d, _) = docs(&src_dir, s.layer.store());
        d.restore().unwrap();
        let closed = add_doc(&mut d, "closed-in-v2");
        let id1 = add_doc(&mut d, "alpha-v1");
        let id2 = add_doc(&mut d, "beta-v1");
        d.exit().unwrap();

        let saves = src_dir.join("saves");
        let damaged_bytes: Vec<u8>;
        let expected_alpha: &'static str;
        if damaged_kind == "recovery_json" {
            // Single whole generation on disk + damaged recovery.json + foreign files.
            fs::write(saves.join("foreign.txt"), b"untouched-foreign").unwrap();
            fs::write(saves.join("texts-4444444444444444"), b"user-owned-texts-file").unwrap();
            damaged_bytes = b"damaged-recovery-json-payload".to_vec();
            fs::write(saves.join("recovery.json"), &damaged_bytes).unwrap();
            expected_alpha = "alpha-v1";
            let _ = closed;
        } else {
            // Advance to generation 2 (closing `closed`, updating id1 & id2 to v2), then flip 1 byte in selected texts-*!
            d.close(&closed, true).unwrap();
            d.with(|st| st.edit(&id1, b"alpha-v2")).unwrap();
            d.with(|st| st.edit(&id2, b"beta-v2")).unwrap();
            d.exit().unwrap();
            fs::write(saves.join("foreign.txt"), b"untouched-foreign").unwrap();
            fs::write(saves.join("texts-4444444444444444"), b"user-owned-texts-file").unwrap();
            let rec = json::parse(&fs::read(saves.join("recovery.json")).unwrap()).unwrap();
            let sel = rec.get("file").unwrap().as_str().unwrap().to_owned();
            let mut raw = fs::read(saves.join(&sel)).unwrap();
            let last = raw.len() - 1;
            raw[last] ^= 0x01;
            fs::write(saves.join(&sel), &raw).unwrap();
            damaged_bytes = raw;
            expected_alpha = "alpha-v2";
        }
        drop((d, s));

        // Copy the solve folder at every durable step of `recover()` (zero unwinding panics!).
        let snaps_root = tmp.empty("snaps");
        let counter = Arc::new(AtomicUsize::new(0));
        let take_snap = {
            let src = src_dir.clone();
            let dst_root = snaps_root.clone();
            let counter = counter.clone();
            Arc::new(move |tag: &str| {
                let n = counter.fetch_add(1, Ordering::SeqCst) + 1;
                let dst = dst_root.join(format!("step_{n:03}_{tag}"));
                copy_tree(&src, &dst);
                dst
            })
        };
        let snap_durable = take_snap.clone();
        on_durable_step(Some(Box::new(move |tag, _| {
            snap_durable(tag);
        })));

        let live_store = JournalStore::open(Box::new(FsDisk::new(&src_dir).unwrap())).unwrap();
        let (live_docs, _) = docs(&src_dir, &live_store);
        assert!(live_docs.restore().is_err());
        live_docs.recover().expect("walk recover succeeds");
        on_durable_step(None);
        drop((live_docs, live_store));
        take_snap("final");

        let mut copies: Vec<PathBuf> = fs::read_dir(&snaps_root).unwrap().map(|e| e.unwrap().path()).collect();
        copies.sort();
        assert!(copies.len() >= 4, "expected multiple folder copies in {damaged_kind} walk");

        for copy_dir in copies {
            // Open the copied folder as after a sudden power cut, and complete restore or recover.
            let st1 = JournalStore::open(Box::new(FsDisk::new(&copy_dir).unwrap())).unwrap();
            let (d1, _) = docs(&copy_dir, &st1);
            if d1.restore().is_err() {
                d1.recover().unwrap_or_else(|e| panic!("{damaged_kind} copy {:?} recover failed: {e:?}", copy_dir));
            }
            drop((d1, st1));

            // Reopen a SECOND time under lock (running sweep_if_locked!) and check every invariant!
            let st2 = JournalStore::open(Box::new(FsDisk::new(&copy_dir).unwrap())).unwrap();
            let (d2, _) = docs(&copy_dir, &st2);
            d2.restore().unwrap_or_else(|e| panic!("{damaged_kind} copy {:?} second restore failed: {e:?}", copy_dir));
            let mut ids: Vec<String> = d2.with(|st| st.open_documents().into_iter().map(str::to_owned).collect());
            ids.sort();
            if damaged_kind == "recovery_json" {
                assert_eq!(ids.len(), 3, "every text must stand once in {:?}: {ids:?}", copy_dir);
            } else {
                assert_eq!(
                    ids,
                    vec![id1.clone(), id2.clone()],
                    "closed text returned or duplicate id in {:?}: {ids:?}",
                    copy_dir
                );
            }
            assert!(!ids.iter().any(|x| x.matches('-').count() >= 2), "second id in {:?}: {ids:?}", copy_dir);
            assert_eq!(d2.with(|st| st.document(&id1)).unwrap().get("contents"), Some(&text(expected_alpha)));

            // Foreign files untouched, and damaged bytes preserved on disk even after 2nd opening's sweep!
            let c_saves = copy_dir.join("saves");
            assert_eq!(fs::read(c_saves.join("foreign.txt")).unwrap(), b"untouched-foreign");
            assert_eq!(fs::read(c_saves.join("texts-4444444444444444")).unwrap(), b"user-owned-texts-file");
            let has_damaged_bytes = fs::read_dir(&c_saves)
                .unwrap()
                .flatten()
                .any(|e| fs::read(e.path()).ok().as_ref() == Some(&damaged_bytes));
            assert!(
                has_damaged_bytes,
                "{damaged_kind}: original damaged bytes lost/swept in {:?}",
                copy_dir.file_name()
            );
        }
    }
}

// ----- Round 3 -----

const UNCONFIRMED: &str = "written and read back, but this place can not confirm that it is durable";
const LIMIT: Duration = Duration::from_secs(30);

fn unconfirmed(answer: &Value) -> bool {
    answer.get("unconfirmed") == Some(&text(UNCONFIRMED))
}
fn share_error() -> io::Error {
    io::Error::from_raw_os_error(if cfg!(windows) { 50 } else { 22 })
}

/// Until it is dropped, `dir` and the folders in it answer this thread's syncs as `answer` does; it runs between the
/// rename and the look back.
struct Syncs;
impl Syncs {
    fn of(dir: &Path, answer: impl Fn() -> io::Error + 'static) -> Self {
        let dir = fs::canonicalize(dir).unwrap();
        on_sync_directory(Some(Box::new(move |p| {
            fs::canonicalize(p).is_ok_and(|p| p.starts_with(&dir)).then(|| Err(answer()))
        })));
        Syncs
    }
}
impl Drop for Syncs {
    fn drop(&mut self) {
        on_sync_directory(None);
    }
}

fn reopen(dir: &Path) -> (JournalStore, SharedDocuments) {
    let store = JournalStore::open(Box::new(FsDisk::new(dir).unwrap())).unwrap();
    let (d, _) = docs(dir, &store);
    (store, d)
}
/// The open documents' contents, in order.
fn contents(d: &SharedDocuments) -> Vec<String> {
    d.with(|st| {
        let of = |id: &str| st.document(id).unwrap().get("contents").unwrap().as_str().unwrap().to_owned();
        let mut all: Vec<String> = st.open_documents().into_iter().map(of).collect();
        all.sort();
        all
    })
}
fn strings(of: &[&str]) -> Vec<String> {
    of.iter().map(|text| (*text).to_owned()).collect()
}
fn names_in(d: &SharedDocuments, key: &str) -> Vec<String> {
    let state = d.with(|st| st.drafts());
    state.get(key).unwrap().as_array().unwrap().iter().map(|n| n.as_str().unwrap().to_owned()).collect()
}
/// A session's log with these unsaved texts, `(id, kind, contents)`.
fn log_of(d: &SharedDocuments, texts: &[(&str, &str, &str)]) -> Vec<u8> {
    let mut log = d.session().unwrap();
    let document = |(id, kind, contents): &(&str, &str, &str)| c600_log::OpenDocument {
        identity: c600_log::DocumentIdentity::Untitled((*id).into()),
        kind: (*kind).into(),
        contents: contents.as_bytes().to_vec(),
        dirty: true,
        saved: None,
    };
    log.documents = texts.iter().map(document).collect();
    c600_log::write(&log).unwrap()
}

/// A save to a file that the person chose, on a folder that can not confirm, was told as failed for ever.
#[test]
fn r3_1_a_chosen_file_on_a_share_is_saved_in_each_of_the_four_ways() {
    let tmp = Temp::new("r3_1");
    let mut s = Solve::new(&tmp);
    s.commit(&[1]);
    let (mut d, files) = docs(&s.path, s.layer.store());
    d.restore().unwrap();
    let dir = tmp.empty("share");
    let grant = files.grant(&dir).unwrap();
    let on_disk = |name: &str| fs::read(dir.join(name)).unwrap();
    let old = add_doc(&mut d, "v1");
    d.save_as(&old, &format!("{grant}/deep/old.6cs")).unwrap();
    let new = add_doc(&mut d, "new");

    let share = Syncs::of(&dir, share_error);
    d.with(|st| st.edit(&old, b"v2")).unwrap();
    let mut failed = Vec::new();
    let mut see = |way: &str, answer: Result<Value, CmdError>| {
        if !answer.as_ref().is_ok_and(unconfirmed) {
            failed.push(format!("{way}: {answer:?}"));
        }
    };
    see("save", d.save(&old));
    see("save_as", d.save_as(&new, &format!("{grant}/deep/new.6cs")));
    let export = d.reserve(LogFormat::Log, &format!("{grant}/deep/export.c600log")).unwrap();
    see("export", d.export_reserved(&export));
    see("save_as of the session", d.save_as(SESSION_DOCUMENT, &format!("{grant}/deep/session.c600log")));
    see("save of the session", d.save(SESSION_DOCUMENT));
    let exit = d.exit();
    assert_eq!(exit.as_ref().ok().and_then(|a| a.get("unwritten")), Some(&Value::Null), "{exit:?}");
    see("exit", exit);
    assert!(failed.is_empty(), "{failed:#?}");
    assert_eq!((on_disk("deep/old.6cs"), on_disk("deep/new.6cs")), (b"v2".to_vec(), b"new".to_vec()));
    for log in ["deep/export.c600log", "deep/session.c600log"] {
        assert!(c600_log::read(&on_disk(log)).is_ok(), "{log}");
    }
    assert_eq!(d.with(|st| st.unsaved()), 0, "what was read back is saved");
    drop(share);

    // Nothing is told as saved that does not read back as it was written.
    let file = dir.join("deep/old.6cs");
    let _other = Syncs::of(&dir, move || {
        fs::write(&file, b"another program's").unwrap();
        share_error()
    });
    d.with(|st| st.edit(&old, b"v3")).unwrap();
    assert!(d.save(&old).is_err());
    assert_eq!(d.with(|st| st.unsaved()), 1);
    assert_eq!(on_disk("deep/old.6cs"), b"another program's");
}

/// An export that runs beside a save neither takes nor clears what the save has to say.
#[test]
fn r3_2_what_a_call_could_not_confirm_is_told_by_that_call_alone() {
    let tmp = Temp::new("r3_2");
    let mut s = Solve::new(&tmp);
    s.commit(&[1]);
    let (mut d, files) = docs(&s.path, s.layer.store());
    d.restore().unwrap();
    let (share, local) = (tmp.empty("share"), tmp.empty("local"));
    let (on_share, on_local) = (files.grant(&share).unwrap(), files.grant(&local).unwrap());
    let id = add_doc(&mut d, "text");
    let export = d.reserve(LogFormat::Log, &format!("{on_local}/export.c600log")).unwrap();

    let (naming, names) = channel();
    let (written, save_is_written) = channel();
    let (told, export_is_told) = channel();
    let mut beside = d.clone();
    let (saved, exported) = std::thread::scope(|scope| {
        let exporting = scope.spawn(move || {
            // It has begun, and ends while the save has its file and no answer yet.
            on_points(Some(Box::new(move |p| {
                if p == Point::Names {
                    naming.send(()).unwrap();
                    save_is_written.recv_timeout(LIMIT).unwrap();
                }
                true
            })));
            let answer = beside.export_reserved(&export);
            on_points(None);
            told.send(()).unwrap();
            answer
        });
        names.recv_timeout(LIMIT).unwrap();
        on_points(Some(Box::new(move |p| {
            if p == Point::Named {
                written.send(()).unwrap();
                export_is_told.recv_timeout(LIMIT).unwrap();
            }
            true
        })));
        let _share = Syncs::of(&share, share_error);
        let saved = d.save_as(&id, &format!("{on_share}/text.6cs"));
        on_points(None);
        (saved, exporting.join().unwrap())
    });
    let (saved, exported) = (saved.unwrap(), exported.unwrap());
    assert_eq!((unconfirmed(&saved), unconfirmed(&exported)), (true, false), "{saved:?} {exported:?}");
}

/// What is typed, made or closed while `recover` writes is not taken back, and is there after the next opening too.
#[test]
fn r3_3_what_is_typed_while_recover_writes_stays() {
    for at in ["texts_sync", "recovery_rename"] {
        let tmp = Temp::new("r3_3");
        let s = Solve::new(&tmp);
        let (mut d, _) = docs(&s.path, s.layer.store());
        d.restore().unwrap();
        add_doc(&mut d, "from before");
        d.exit().unwrap();
        fs::write(s.path.join("saves/recovery.json"), b"damaged").unwrap();
        drop((d, s));

        let dir = tmp.file("solve");
        let (store, mut d) = reopen(&dir);
        assert!(d.restore().is_err());
        let (open, closed) = (add_doc(&mut d, "typed first"), add_doc(&mut d, "closed meanwhile"));
        let (other, once) = (d.clone(), std::cell::Cell::new(false));
        on_durable_step(Some(Box::new(move |tag, _| {
            if tag == at && !once.replace(true) {
                let mut other = other.clone();
                other.with(|st| st.edit(&open, b"typed meanwhile")).unwrap();
                other.close(&closed, true).unwrap();
                add_doc(&mut other, "made meanwhile");
            }
        })));
        let recovered = d.recover();
        on_durable_step(None);
        recovered.unwrap();
        let all = ["from before", "made meanwhile", "typed meanwhile"];
        assert_eq!(contents(&d), all, "{at}");
        let numbers: std::collections::BTreeSet<i64> = d.with(|st| {
            let number = |id: &str| st.listed(id).unwrap().get("number").unwrap().as_i64().unwrap();
            st.open_documents().into_iter().map(number).collect()
        });
        assert_eq!(numbers.len(), 3, "{at}: no two openings have one number");
        d.exit().unwrap();
        drop((d, store));
        let (_store, d) = reopen(&dir);
        d.restore().unwrap();
        assert_eq!(contents(&d), all, "{at}: after the next opening");
    }
}

/// An empty `recovery.json` holds nothing, like a missing one, and was refused as changed each time.
#[test]
fn r3_4_an_empty_recovery_json_does_not_stop_recover() {
    for empty in [true, false] {
        let tmp = Temp::new("r3_4");
        let s = Solve::new(&tmp);
        let (mut d, _) = docs(&s.path, s.layer.store());
        d.restore().unwrap();
        add_doc(&mut d, "text");
        d.exit().unwrap();
        let selected = s.path.join("saves/recovery.json");
        match empty {
            true => fs::write(&selected, b"").unwrap(),
            false => fs::remove_file(&selected).unwrap(),
        }
        drop((d, s));
        let (store, d) = reopen(&tmp.file("solve"));
        assert!(d.restore().is_err());
        d.recover().unwrap_or_else(|e| panic!("empty {empty}: {e:?}"));
        assert_eq!(contents(&d), ["text"], "empty {empty}");
        drop((d, store));
        let (_store, mut d) = reopen(&tmp.file("solve"));
        d.restore().unwrap();
        assert_eq!(contents(&d), ["text"], "empty {empty}");
        d.exit().unwrap();
    }
}

/// D-003, D-019 (5): the solve is worth more than its damaged log. What reads is carried, the rest is named as left out
/// and stays where it is. A later version's log, and one that the caller gives, are still refused.
#[test]
fn r3_5_a_damaged_log_does_not_stop_a_backup_that_says_so() {
    let tmp = Temp::new("r3_5");
    let mut s = Solve::new(&tmp);
    s.commit(&[1]);
    let (d, _) = docs(&s.path, s.layer.store());
    let partly = log_of(&d, &[("untitled-1", "script", "reads"), ("untitled-2", "sketch", "of no known kind")]);
    let whole = log_of(&d, &[("untitled-1", "script", "reads")]);
    let mut newer = c600_log::wire::decode(&whole).unwrap();
    let Value::Object(fields) = &mut newer else { panic!() };
    fields.insert("version".into(), Value::Int(c600_log::VERSION + 1));
    let newer = c600_log::wire::encode(&newer).unwrap();

    let (k, disk) = (common::kernel(), Fs::default());
    let reader = s.layer.store().history_reader();
    let log = s.path.join("saves/session.c600log");
    fs::create_dir_all(s.path.join("saves")).unwrap();
    for (what, bytes, texts) in [("cut", &b"cut"[..], vec![]), ("partly", &partly[..], vec!["reads"])] {
        fs::write(&log, bytes).unwrap();
        let zip = tmp.file(&format!("{what}.zip"));
        let b = Backup::new(&k, None, &disk);
        let made = b.write(&reader, &s.path, &zip, &mut |_| {}, &run()).unwrap_or_else(|e| panic!("{what}: {e:?}"));
        let Some(Json::List(left_out)) = made.get("payload").unwrap().get("excluded") else { panic!() };
        assert!(left_out.contains(&Json::text("unrelated session entries")), "{what}: {left_out:?}");
        assert_eq!(b.verify(&zip, &mut |_| {}, &run()).unwrap(), made, "{what}");
        assert_eq!(fs::read(&log).unwrap(), bytes, "{what}: the log stays as it is");

        let back = tmp.empty(&format!("{what}-back"));
        b.unpack(&zip, &back, &mut |_| {}, &run()).unwrap();
        let (_store, d) = reopen(&back);
        d.restore().unwrap();
        assert_eq!(contents(&d), texts, "{what}");

        let given = Backup::new(&k, None, &disk).drafts(Drafts::Given(bytes), true);
        let refused = given.write(&reader, &s.path, &tmp.file("given.zip"), &mut |_| {}, &run());
        assert!(refused.is_err(), "{what}: the caller's own texts are not left out");
    }
    fs::write(&log, &newer).unwrap();
    let b = Backup::new(&k, None, &disk);
    let refused = b.write(&reader, &s.path, &tmp.file("newer.zip"), &mut |_| {}, &run()).unwrap_err();
    assert_eq!(refused.code, c600_session::persist::codes::VERSION);

    // The open session's backup takes its texts from memory, whatever its log is.
    fs::write(&log, b"cut").unwrap();
    let (mut d, _) = docs(&s.path, s.layer.store());
    d.restore().unwrap();
    add_doc(&mut d, "open");
    let writer = d.capture(|| None).unwrap().reserve(&tmp.file("open.zip"), one_name).unwrap();
    let made = writer.write(None, &mut |_| {}, &run(), || true);
    assert!(matches!(made, Publication::Published(_)), "{made:?}");
}

/// D-016: the program stopped after the log and the places of the files were written, and before the first selection. The
/// places have the folder since the first opening, and the files from the exit on.
#[test]
fn r3_6_a_saved_document_of_an_exit_log_has_its_file_again() {
    let tmp = Temp::new("r3_6");
    let s = Solve::new(&tmp);
    let (mut d, files) = docs(&s.path, s.layer.store());
    d.restore().unwrap();
    let scripts = tmp.empty("scripts");
    for name in ["same.6cs", "changed.6cs"] {
        fs::write(scripts.join(name), name.as_bytes()).unwrap();
        d.open(&format!("{}/{name}", files.grant(&scripts).unwrap())).unwrap();
    }
    add_doc(&mut d, "draft");
    let (solve, copy) = (s.path.clone(), tmp.file("stopped"));
    let to = copy.clone();
    on_durable_step(Some(Box::new(move |_, _| {
        let saves = solve.join("saves");
        let placed = fs::read_to_string(saves.join("places.json")).is_ok_and(|places| places.contains("same.6cs"));
        if placed && !saves.join("recovery.json").exists() && !to.exists() {
            copy_tree(&solve, &to);
        }
    })));
    d.exit().unwrap();
    on_durable_step(None);
    assert!(copy.join("saves/session.c600log").exists() && !copy.join("saves/recovery.json").exists());
    fs::write(scripts.join("changed.6cs"), b"another program's").unwrap();

    let (_store, d) = reopen(&copy);
    d.restore().unwrap();
    assert_eq!(contents(&d), ["changed.6cs", "draft", "same.6cs"]);
    let told = |id: &str| d.with(|st| st.listed(id)).unwrap();
    let (same, changed) = (told("same.6cs"), told("changed.6cs"));
    assert_eq!(same.get("dirty"), Some(&Value::Bool(false)), "{same:?}");
    assert_ne!(same.get("file"), Some(&Value::Null), "{same:?}");
    // The file's other text is not taken for the document's.
    assert_eq!(changed.get("dirty"), Some(&Value::Bool(true)), "{changed:?}");
    assert_eq!(fs::read(scripts.join("changed.6cs")).unwrap(), b"another program's");
}

/// D-019 (6): a save wrote its log and not its selection, and the session ended so. That log is newer than the selection.
#[test]
fn r3_7_a_log_that_is_newer_than_the_selection_is_kept_before_it_is_written_over() {
    let tmp = Temp::new("r3_7");
    let s = Solve::new(&tmp);
    let places = Places::default();
    let (mut d, _) = docs_with_places(&s.path, s.layer.store(), places.clone());
    d.restore().unwrap();
    let id = add_doc(&mut d, "selected");
    d.exit().unwrap();
    d.with(|st| st.edit(&id, b"only in the log")).unwrap();
    let busy = places.acquire(&FsFiles::new(&s.path.join("saves")).unwrap(), "recovery.json").unwrap().unwrap();
    assert!(d.exit().is_err());
    drop((busy, d, s));

    let dir = tmp.file("solve");
    let newer = fs::read(dir.join("saves/session.c600log")).unwrap();
    let kept = "session.unread-1.c600log";
    for opening in 0..2 {
        let (_store, mut d) = reopen(&dir);
        d.restore().unwrap();
        assert_eq!(contents(&d), ["selected"]);
        let told = names_in(&d, "kept");
        assert_eq!(told, if opening == 0 { vec![kept] } else { vec![] }, "opening {opening}");
        d.exit().unwrap();
        assert_eq!(fs::read(dir.join("saves").join(kept)).unwrap(), newer, "opening {opening}");
        assert!(!dir.join("saves/session.unread-2.c600log").exists(), "opening {opening}");
    }
}

/// A writing of the open texts while the program runs.
fn keep_now(keeping: &mut Keeping, d: &SharedDocuments) {
    assert!(matches!(keeping.keep(d, &|| false), Ok(Kept::Written(_))));
}

/// D-019 again, with everybody else who selects texts and writes no log having done so last: the writing while the program
/// runs, a save under a name that the solver chose, and the end of a session without unsaved texts.
#[test]
fn r3_7_a_log_that_is_newer_is_kept_whoever_selected_the_texts_before_it() {
    let edit = |d: &SharedDocuments, id: &str, text: &str| d.with(|st| st.edit(id, text.as_bytes())).unwrap();
    for way in ["keeper", "exit, keeper", "exit, keeper twice", "exit, save as", "exit, end"] {
        let tmp = Temp::new("r3_7_keeper");
        let s = Solve::new(&tmp);
        let places = Places::default();
        let (mut d, files) = docs_with_places(&s.path, s.layer.store(), places.clone());
        d.restore().unwrap();
        let mut keeping = Keeping::of(&d);
        let mut id = add_doc(&mut d, "first");
        if way.starts_with("exit") {
            d.exit().unwrap();
        }
        edit(&d, &id, "selected");
        match way {
            "exit, save as" => {
                let grant = files.grant(&tmp.empty("chosen")).unwrap();
                d.save_as(SESSION_DOCUMENT, &format!("{grant}/mine.c600log")).unwrap();
            }
            "exit, end" => {
                d.close(&id, true).unwrap();
                d.forget().unwrap();
                id = add_doc(&mut d, "");
            }
            _ => keep_now(&mut keeping, &d),
        }
        if way == "exit, keeper twice" {
            edit(&d, &id, "selected again");
            keep_now(&mut keeping, &d);
            edit(&d, &id, "selected");
            keep_now(&mut keeping, &d);
        }
        let selected: &[&str] = if way == "exit, end" { &[] } else { &["selected"] };
        // Killed here, the log of the earlier exit is no newer one.
        copy_tree(&s.path, &tmp.file("killed"));
        {
            let (_store, d) = reopen(&tmp.file("killed"));
            d.restore().unwrap();
            assert_eq!((contents(&d), names_in(&d, "kept")), (strings(selected), vec![]), "{way}: killed");
        }
        edit(&d, &id, "only in the log");
        let busy = places.acquire(&FsFiles::new(&s.path.join("saves")).unwrap(), "recovery.json").unwrap().unwrap();
        assert!(d.exit().is_err());
        drop(busy);
        let newer = fs::read(s.path.join("saves/session.c600log")).unwrap();
        copy_tree(&s.path, &tmp.file("exit-failed"));
        // The program goes on after the exit that failed, and its next writing has what that log has, and more.
        edit(&d, &id, "typed on");
        keep_now(&mut keeping, &d);
        drop((d, s));

        let dir = tmp.file("exit-failed");
        let kept = "session.unread-1.c600log";
        for opening in 0..2 {
            let (_store, mut d) = reopen(&dir);
            d.restore().unwrap();
            assert_eq!(contents(&d), selected, "{way}");
            let told = names_in(&d, "kept");
            assert_eq!(told, if opening == 0 { vec![kept] } else { vec![] }, "{way}: opening {opening}");
            d.exit().unwrap();
            assert_eq!(fs::read(dir.join("saves").join(kept)).unwrap(), newer, "{way}: opening {opening}");
            assert!(!dir.join("saves/session.unread-2.c600log").exists(), "{way}: opening {opening}");
        }
        let (_store, d) = reopen(&tmp.file("solve"));
        d.restore().unwrap();
        assert_eq!((contents(&d), names_in(&d, "kept")), (strings(&["typed on"]), vec![]), "{way}: went on");
    }
}

/// D-019 once more, where the texts that were selected last are an archive, which has no place for the name of a log: an exit
/// that was cut before its selection is told and kept all the same, and the log of an earlier exit is not.
#[test]
fn r3_7_a_log_that_is_newer_is_kept_where_an_archive_was_selected_before_it() {
    let edit = |d: &SharedDocuments, id: &str, text: &str| d.with(|st| st.edit(id, text.as_bytes())).unwrap();
    for way in ["archive", "exit, archive", "exit, keeper, archive", "exit, archive, archive"] {
        let tmp = Temp::new("r3_7_archive");
        let s = Solve::new(&tmp);
        let places = Places::default();
        let (mut d, _) = docs_with_places(&s.path, s.layer.store(), places.clone());
        d.restore().unwrap();
        let mut keeping = Keeping::of(&d);
        let id = add_doc(&mut d, "");
        for (number, step) in way.split(", ").enumerate() {
            edit(&d, &id, &format!("selected {number}"));
            match step {
                "exit" => drop(d.exit().unwrap()),
                "keeper" => keep_now(&mut keeping, &d),
                _ => select(&d),
            }
        }
        let selected = contents(&d);
        // Killed here, the log of the earlier exit is no newer one.
        copy_tree(&s.path, &tmp.file("killed"));
        {
            let (_store, d) = reopen(&tmp.file("killed"));
            d.restore().unwrap();
            assert_eq!((contents(&d), names_in(&d, "kept")), (selected.clone(), vec![]), "{way}: killed");
        }
        edit(&d, &id, "only in the log");
        let busy = places.acquire(&FsFiles::new(&s.path.join("saves")).unwrap(), "recovery.json").unwrap().unwrap();
        assert!(d.exit().is_err());
        drop((busy, d));
        let newer = fs::read(s.path.join("saves/session.c600log")).unwrap();
        drop(s);

        let dir = tmp.file("solve");
        let kept = "session.unread-1.c600log";
        for opening in 0..2 {
            let (_store, mut d) = reopen(&dir);
            d.restore().unwrap();
            assert_eq!(contents(&d), selected, "{way}");
            let told = names_in(&d, "kept");
            assert_eq!(told, if opening == 0 { vec![kept] } else { vec![] }, "{way}: opening {opening}");
            d.exit().unwrap();
            assert_eq!(fs::read(dir.join("saves").join(kept)).unwrap(), newer, "{way}: opening {opening}");
            assert!(!dir.join("saves/session.unread-2.c600log").exists(), "{way}: opening {opening}");
        }
    }
}

/// The log that stands beside a writing of the running program is of an earlier exit: neither a backup nor a recovery takes
/// its texts for the selected ones, as both do with the log that an exit wrote with its selection.
#[test]
fn r3_7_an_older_log_never_stands_for_the_texts_that_were_selected_since() {
    let edit = |d: &SharedDocuments, id: &str, text: &str| d.with(|st| st.edit(id, text.as_bytes())).unwrap();
    for (ways, last, before) in [
        (["exit", "keeper", "keeper"], "3", "2"),
        (["exit", "keeper", "exit"], "3", "3"),
        (["exit", "exit", "keeper"], "3", "2"),
        (["keeper", "exit", "keeper"], "3", "2"),
    ] {
        let tmp = Temp::new("r3_7_older");
        let s = Solve::new(&tmp);
        let (mut d, _) = docs(&s.path, s.layer.store());
        d.restore().unwrap();
        let mut keeping = Keeping::of(&d);
        let id = add_doc(&mut d, "");
        for (number, way) in ways.iter().enumerate() {
            edit(&d, &id, &(number + 1).to_string());
            match *way {
                "exit" => drop(d.exit().unwrap()),
                _ => keep_now(&mut keeping, &d),
            }
        }
        let (k, disk) = (common::kernel(), Fs::default());
        let b = Backup::new(&k, None, &disk);
        let (zip, unpacked) = (tmp.file("solve.zip"), tmp.empty("unpacked"));
        b.write(&s.layer.store().history_reader(), &s.path, &zip, &mut |_| {}, &run()).unwrap();
        b.unpack(&zip, &unpacked, &mut |_| {}, &run()).unwrap();
        let (_store, from_backup) = reopen(&unpacked);
        from_backup.restore().unwrap();
        assert_eq!(contents(&from_backup), [last], "{ways:?}: the backup");
        drop((d, s));

        // The selected texts do not read: what is the newest beside them comes back.
        let saves = tmp.file("solve").join("saves");
        let selection = json::parse(&fs::read(saves.join("recovery.json")).unwrap()).unwrap();
        let file = saves.join(selection.get("file").unwrap().as_str().unwrap());
        let mut bytes = fs::read(&file).unwrap();
        *bytes.last_mut().unwrap() ^= 1;
        fs::write(&file, bytes).unwrap();
        let (_store, d) = reopen(&tmp.file("solve"));
        assert!(d.restore().is_err(), "{ways:?}");
        d.recover().unwrap_or_else(|e| panic!("{ways:?}: {e:?}"));
        assert_eq!(contents(&d), [before], "{ways:?}: the recovery");
        drop((d, _store));
        let (_store, d) = reopen(&tmp.file("solve"));
        d.restore().unwrap();
        assert_eq!((contents(&d), names_in(&d, "kept")), (strings(&[before]), vec![]), "{ways:?}: after the recovery");
    }
}

/// D-015: after a folder that did not sync, with documents open and changed since, one more call goes on in the same
/// opening. A share, which can never confirm, does not keep `recover` from it.
#[test]
fn r3_8_an_uncertain_selection_ends_in_the_same_opening() {
    for (way, share) in [("restore", false), ("recover", false), ("recover", true)] {
        let what = format!("{way}, share {share}");
        let tmp = Temp::new("r3_8");
        let s = Solve::new(&tmp);
        let (mut d, _) = docs(&s.path, s.layer.store());
        d.restore().unwrap();
        let id = add_doc(&mut d, "first");
        let selected = s.path.join("saves/recovery.json");
        let failing = {
            let selected = selected.clone();
            // Only the sync of the selection fails: the one that comes after its name.
            let hook =
                move |p: &Path| (selected.exists() && p.ends_with("saves")).then(|| Err(io::Error::other("lost")));
            on_sync_directory(Some(Box::new(hook)));
            Syncs
        };
        assert_eq!(d.exit().unwrap_err().code, code::COMMIT_FATE, "{what}");
        drop(failing);
        d.with(|st| st.edit(&id, b"typed since")).unwrap();
        assert!(d.exit().is_err(), "{what}: nothing is written before that call");
        let on_share = share.then(|| Syncs::of(&s.path.join("saves"), share_error));
        match way {
            "restore" => d.restore(),
            _ => d.recover(),
        }
        .unwrap_or_else(|e| panic!("{what}: {e:?}"));
        assert_eq!(contents(&d), ["typed since"], "{what}");
        assert_eq!(unconfirmed(&d.exit().unwrap()), share, "{what}");
        drop(on_share);
        drop((d, s));
        let (_store, d) = reopen(&tmp.file("solve"));
        d.restore().unwrap();
        assert_eq!(contents(&d), ["typed since"], "{what}");
    }
}

/// D-047: a file beside the journal, or an object, is replaced. Whenever the program stops, the old or the new content
/// stands whole, and nothing else in the folder is touched.
#[test]
fn r3_9_a_replaced_file_of_a_solve_is_the_old_or_the_new_one_at_every_moment() {
    let tmp = Temp::new("r3_9");
    let dir = tmp.file("solve");
    let mut disk = FsDisk::new(&dir).unwrap();
    let (old, new) = (vec![b'o'; 1 << 20], vec![b'n'; (1 << 20) + 1]);
    // An earlier stop's file, and one that only looks like it.
    let others = [dir.join("c600-0123456789abcdef.tmp"), dir.join("objects/c600-mine.tmp")];
    others.iter().for_each(|at| fs::write(at, b"not this one's").unwrap());
    for name in ["handed", "timer", "objects/aa"] {
        let at = dir.join(name);
        disk.create(name, &old).unwrap();
        // What another look finds at any moment is what a stop at that moment leaves.
        let done = AtomicBool::new(false);
        std::thread::scope(|scope| {
            let look = scope.spawn(|| {
                while !done.load(Ordering::Acquire) {
                    match fs::metadata(&at) {
                        Ok(found) if [old.len(), new.len()].contains(&(found.len() as usize)) => {}
                        Ok(found) => return Err(format!("{name}: {} bytes of it", found.len())),
                        Err(e) if e.kind() == io::ErrorKind::NotFound => {
                            return Err(format!("{name}: neither is there"))
                        }
                        Err(_) => {}
                    }
                }
                Ok(())
            });
            for turn in 0..40 {
                disk.create(name, if turn % 2 == 0 { &new } else { &old }).unwrap();
            }
            done.store(true, Ordering::Release);
            look.join().unwrap().unwrap();
        });

        // The new content is synced before it gets the name.
        let steps = Arc::new(Mutex::new(Vec::new()));
        let (seen, file, before) = (steps.clone(), at.clone(), old.clone());
        on_durable_step(Some(Box::new(move |tag, _| {
            seen.lock().unwrap().push((tag.to_owned(), fs::read(&file).unwrap() == before));
        })));
        disk.create(name, &new).unwrap();
        on_durable_step(None);
        let expected = [("temp_sync".to_owned(), true), ("replaced".to_owned(), false)];
        assert_eq!(*steps.lock().unwrap(), expected, "{name}");

        // A new content that never gets the name leaves the old one, and the same content is not written again.
        on_durable_step(Some(Box::new(|tag, new| {
            assert_eq!(tag, "temp_sync");
            fs::remove_file(new).unwrap();
        })));
        assert!(disk.create(name, &old).is_err(), "{name}");
        disk.create(name, &new).unwrap();
        on_durable_step(None);
        assert_eq!(fs::read(&at).unwrap(), new, "{name}");
    }
    let mut left: Vec<_> = fs::read_dir(&dir).unwrap().chain(fs::read_dir(dir.join("objects")).unwrap()).collect();
    left.retain(|entry| entry.as_ref().unwrap().path().is_file());
    assert_eq!(left.len(), 3 + others.len(), "{left:?}");
    assert!(others.iter().all(|at| fs::read(at).unwrap() == b"not this one's"));
}

// ----- k2-store2: Points 1..5 -----

fn pin_and_jumble_on(s: &mut Solve) -> c600_kernel::IdentityBlock {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let ctx = Arc::new(Context::load(&root.join("assets")).unwrap());
    let rec = json::parse(&fs::read(root.join("research/jumbling/fixtures/wj-I_a.json")).unwrap()).unwrap();
    let m = Menu::from_record(&ctx, rec.get("menu").unwrap()).unwrap();
    let pin = ctx.identity(Some(&m));
    s.layer.pin_menu(ctx, m).unwrap();
    let args = object([("revision", s.layer.revision().to_json())]);
    let status = s.shell.invoke(&mut s.layer, c600_command::JUMBLE_ON_ROW, args).unwrap().status;
    assert!(matches!(status, Status::Committed(_)), "{status:?}");
    pin
}

/// Preferences with which the session has no log, since the log would be larger than any reader takes (W13).
fn beyond_any_log() -> Option<String> {
    Some(text(&"x".repeat(c600_log::wire::RECORD_DECODED)).canonical())
}

fn backdate(path: &Path, secs: u64) {
    let old = std::time::SystemTime::now() - Duration::from_secs(secs);
    fs::OpenOptions::new().write(true).open(path).unwrap().set_modified(old).unwrap();
}

#[test]
fn k2_2_1_journal_only_solve_keeps_unsaved_scripts_across_exit_reopen_and_backup() {
    let tmp = Temp::new("k2_2_1");
    let mut s = Solve::new(&tmp);
    let pin = pin_and_jumble_on(&mut s);
    let scripts = tmp.empty("scripts");
    fs::write(scripts.join("linked.6cs"), b"linked-v1").unwrap();

    let files = Folders::new(&s.path).unwrap();
    let grant = files.grant(&scripts).unwrap();
    let mut store = DocumentStore::new(
        common::kernel(),
        Table::h08(),
        s.layer.store().history_reader(),
        Box::new(files.clone()),
        "session.c600log",
    );
    store.set_session_files(Box::new(FsFiles::inside(&s.path, "saves").unwrap()));
    store.set_preferences(beyond_any_log());
    store.exit_by_journal();
    let mut d = SharedDocuments::new(store);
    d.restore().unwrap();

    let linked = d.open(&format!("{grant}/linked.6cs")).unwrap().get("document").unwrap().as_str().unwrap().to_owned();
    d.with(|st| st.edit(&linked, b"linked-v2")).unwrap();
    let untitled = add_doc(&mut d, "unsaved-jumble-script");

    // Explicit save_as to a .c600log is refused: that file would have no log.
    let err_as = d.save_as(SESSION_DOCUMENT, &format!("{grant}/out.c600log")).unwrap_err();
    assert_eq!(err_as.code, c600_log::code::PERSISTENCE_SIZE);

    // Exit keeps unsaved scripts in saves/ via the existing texts generation format.
    let exited = d.exit().expect("point 1: journal-only solve exit must keep unsaved scripts");
    assert_eq!(exited.get("file"), Some(&Value::Null));
    assert_eq!(exited.get("documents"), Some(&Value::Int(2)));
    assert_eq!(exited.get("unwritten"), Some(&Value::Null));
    let why = exited.get("no_log").expect("the exit says why there is no log");
    assert_eq!(why.get("code"), Some(&text(c600_log::code::PERSISTENCE_SIZE)));
    assert!(s.path.join("saves/recovery.json").is_file());
    assert!(!s.path.join("saves/session.c600log").exists());

    // Mid-solve save(SESSION_DOCUMENT) also keeps newer edits on disk.
    d.with(|st| st.edit(&untitled, b"unsaved-jumble-script-v2")).unwrap();
    let saved = d.save(SESSION_DOCUMENT).expect("point 1: journal-only solve save must keep unsaved scripts");
    assert_eq!(saved.get("file"), Some(&Value::Null));
    assert_eq!(saved.get("no_log").and_then(|why| why.get("code")), why.get("code"));

    // Backup of the solve carries the unsaved scripts from saves/texts-*.
    let k = common::kernel();
    let disk = Fs::default();
    let b = Backup::new(&k, Some(&pin), &disk);
    let zip = tmp.file("jumble-drafts.zip");
    b.write(&s.layer.store().history_reader(), &s.path, &zip, &mut |_| {}, &run()).unwrap();
    let unpacked = tmp.empty("unpacked");
    b.unpack(&zip, &unpacked, &mut |_| {}, &run()).unwrap();
    drop((d, s));

    // Reopening the solve brings both scripts back with exact bytes and file link.
    let (st1, d1) = reopen(&tmp.file("solve"));
    d1.restore().unwrap();
    assert_eq!(d1.with(|st| st.unsaved()), 2);
    assert_eq!(d1.with(|st| st.document(&untitled)).unwrap().get("contents"), Some(&text("unsaved-jumble-script-v2")));
    let linked_doc = d1.with(|st| st.document("linked.6cs")).unwrap();
    assert_eq!(linked_doc.get("contents"), Some(&text("linked-v2")));
    assert_eq!(linked_doc.get("dirty"), Some(&Value::Bool(true)));
    assert_eq!(linked_doc.get("file"), Some(&text("scripts/linked.6cs")));

    // Discarding both and exiting clears them so they never come back.
    d1.with(|st| {
        st.close(&untitled, true).unwrap();
        st.close("linked.6cs", true).unwrap();
    });
    let mut d1_store = DocumentStore::new(
        common::kernel(),
        Table::h08(),
        st1.history_reader(),
        Box::new(Folders::new(&tmp.file("solve")).unwrap()),
        "session.c600log",
    );
    d1_store.set_session_files(Box::new(FsFiles::inside(&tmp.file("solve"), "saves").unwrap()));
    d1_store.exit_by_journal();
    drop(d1);
    let mut d1_exit = SharedDocuments::new(d1_store);
    d1_exit.restore().unwrap();
    d1_exit.close(&untitled, true).unwrap();
    d1_exit.close("linked.6cs", true).unwrap();
    d1_exit.exit().unwrap();
    drop((d1_exit, st1));

    let (_st2, d2) = reopen(&tmp.file("solve"));
    d2.restore().unwrap();
    assert!(d2.with(|st| st.open_documents().is_empty()), "discarded scripts must not come back");

    // Unpacked backup also restores both scripts.
    let (_st_b, d_b) = reopen(&unpacked);
    d_b.restore().unwrap();
    assert_eq!(contents(&d_b), ["linked-v2", "unsaved-jumble-script-v2"]);
}

/// Never: a solver cannot leave, or is told nothing, because no log can say their solve, as one with more layers of locks
/// than a log has room for. The journal has the whole solve and its folder the texts, and the answer says why there is no
/// log. A log that they asked for by name is refused.
#[test]
fn a_solve_that_no_log_can_say_is_saved_and_left_by_its_journal() {
    let tmp = Temp::new("no_log");
    let mut s = Solve::new(&tmp);
    let list = || Value::Array(vec![]);
    let holds = object([("groups", list()), ("orbits", list()), ("pieces", list()), ("places", list())]);
    let layer = object([("holds", holds), ("name", text("Cross")), ("on", Value::Bool(true))]);
    let kept = s.shell.invoke(&mut s.layer, "protection.layer.save", layer.clone()).unwrap().status;
    assert!(matches!(kept, Status::Completed(_)), "{kept:?}");
    let last = s.layer.store().history_reader().history().unwrap().transactions.last().unwrap().clone();
    let value = Some(RecordValue { payload: layer, provenance: "protection.layer.save".into() });
    let names = (2..=65).map(|n| format!("lock/{n}")).collect::<std::collections::BTreeSet<_>>();
    let records = names.into_iter().map(|name| RecordWrite { name, value: value.clone() }).collect();
    let next = Transaction { order: last.order + 1, event: format!("{}-2", last.event), records, ..last };
    assert!(matches!(s.layer.store_mut().transact(&next), Fate::Durable));

    let scripts = tmp.empty("scripts");
    let (mut d, files) = service(&s.path, s.layer.store(), Places::default());
    d.exit_by_journal();
    let mut d = SharedDocuments::new(d);
    d.restore().unwrap();
    let grant = files.grant(&scripts).unwrap();
    let script = add_doc(&mut d, "// one");
    let refused = d.save_as(SESSION_DOCUMENT, &format!("{grant}/out.c600log")).unwrap_err();
    assert!(refused.detail.contains("at most 64 layers"), "{refused:?}");
    for (exit, words) in [(false, "// two"), (true, "// three")] {
        d.with(|store| store.edit(&script, words.as_bytes())).unwrap();
        let answer = if exit { d.exit() } else { d.save(SESSION_DOCUMENT) }.unwrap();
        assert_eq!(answer.get("file"), Some(&Value::Null), "{words}");
        let why = answer.get("no_log").unwrap();
        // They chose no file for the log, so none is named as behind.
        assert_eq!((why.get("code"), why.get("file")), (Some(&text(refused.code)), Some(&Value::Null)));
        assert_eq!(why.get("message"), Some(&text(&refused.detail)));
        let (next, _) = docs(&s.path, s.layer.store());
        next.restore().unwrap();
        assert_eq!((contents(&next), next.with(|store| store.unsaved())), (vec![words.to_owned()], 1));
    }
    assert!(!s.path.join("saves/session.c600log").exists() && fs::read_dir(scripts).unwrap().next().is_none());
}

#[test]
fn k2_2_2_old_unheld_temp_leftovers_removed_and_others_or_links_kept() {
    let tmp = Temp::new("k2_2_2");
    let mut s = Solve::new(&tmp);
    s.commit(&[1]);
    let (mut d, _) = docs(&s.path, s.layer.store());
    d.restore().unwrap();
    add_doc(&mut d, "tab");
    d.exit().unwrap();
    drop((d, s));

    let solve = tmp.file("solve");
    let objects = solve.join("objects");
    let saves = solve.join("saves");
    let outside = tmp.empty("outside");
    let out_dir = tmp.empty("ext_out");

    // Old unheld leftovers matching `c600-<16 lowercase hex>.tmp`: MUST be removed.
    let old_root = solve.join("c600-0123456789abcdef.tmp");
    let old_obj = objects.join("c600-fedcba9876543210.tmp");
    let old_saves = saves.join("c600-aabbccddeeff0011.tmp");
    let old_ext = out_dir.join("c600-1122334455667788.tmp");
    for p in [&old_root, &old_obj, &old_saves, &old_ext] {
        fs::write(p, b"crash leftover").unwrap();
        backdate(p, 120);
    }

    // Files that MUST NEVER be removed:
    // 1. Fresh temp file (created after program start).
    let fresh_saves = saves.join("c600-0000111122223333.tmp");
    fs::write(&fresh_saves, b"fresh temp").unwrap();
    // 2. Old temp files held open (one open for writing, one locked).
    let held_saves = saves.join("c600-4444555566667777.tmp");
    fs::write(&held_saves, b"held open").unwrap();
    backdate(&held_saves, 120);
    let held_handle = fs::OpenOptions::new().read(true).write(true).open(&held_saves).unwrap();
    held_handle.try_lock().unwrap();
    let held_write = saves.join("c600-5555666677778888.tmp");
    fs::write(&held_write, b"held write").unwrap();
    backdate(&held_write, 120);
    let write_handle = fs::OpenOptions::new().write(true).open(&held_write).unwrap();
    // As the store's own writer holds it: the open file is enough on Windows, elsewhere it takes the lock as well.
    if !cfg!(windows) {
        write_handle.try_lock().unwrap();
    }
    // 3. Other filenames: non-hex, uppercase hex, unrelated .tmp, .workspace-*.
    let non_hex = solve.join("c600-mine.tmp");
    let upper_hex = saves.join("c600-0123456789ABCDEF.tmp");
    let other_tmp = saves.join("person.tmp");
    let ws_tmp = saves.join(".workspace-123-1");
    for p in [&non_hex, &upper_hex, &other_tmp, &ws_tmp] {
        fs::write(p, b"not ours").unwrap();
        backdate(p, 120);
    }
    // 4. Directory with temp name.
    let dir_tmp = saves.join("c600-dddddddddddddddd.tmp");
    fs::create_dir(&dir_tmp).unwrap();
    // 5. Link/junction with temp name leading outside, and old temp file in outside folder
    // (created when the environment allows reparse points / symlinks).
    let outside_tmp = outside.join("c600-ffffffffffffffff.tmp");
    fs::write(&outside_tmp, b"outside target").unwrap();
    backdate(&outside_tmp, 120);
    let link_tmp = saves.join("c600-9999888877776666.tmp");
    let has_link = {
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&outside, &link_tmp).is_ok()
        }
        #[cfg(windows)]
        {
            let [l, t] = [&link_tmp, &outside].map(|p| p.components().collect::<PathBuf>());
            std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(l)
                .arg(t)
                .output()
                .is_ok_and(|o| o.status.success())
        }
    };

    // Unaccepted PendingOpen must NOT remove any file.
    let pending = SessionDisk::existing(&solve).unwrap().prepare();
    let pending_store = JournalStore::open_pending(pending.clone()).unwrap();
    let (pending_docs, _) = docs(&solve, &pending_store);
    pending_docs.restore().unwrap();
    assert!(old_root.exists() && old_obj.exists() && old_saves.exists(), "pending open must not touch disk");
    drop((pending_docs, pending_store, pending));

    // Accepted locked opening removes ONLY old unheld leftovers in solve/, objects/, saves/.
    let locked = JournalStore::open(Box::new(FsDisk::new(&solve).unwrap())).unwrap();
    let (mut locked_docs, folders) = docs(&solve, &locked);
    locked_docs.restore().unwrap();
    assert!(!old_root.exists(), "point 2: old leftover in solve root must be removed");
    assert!(!old_obj.exists(), "point 2: old leftover in objects/ must be removed");
    assert!(!old_saves.exists(), "point 2: old leftover in saves/ must be removed");

    // A folder of the solver's own is never cleaned: a file there may have such a name and be theirs.
    let grant = folders.grant(&out_dir).unwrap();
    let script_id = add_doc(&mut locked_docs, "hello");
    locked_docs.save_as(&script_id, &format!("{grant}/a.6cs")).unwrap();
    assert_eq!(fs::read(&old_ext).unwrap(), b"crash leftover", "a save must not remove another file of its folder");

    // Every protected file/dir/link remains untouched.
    assert_eq!(fs::read(&fresh_saves).unwrap(), b"fresh temp");
    assert!(held_saves.is_file() && held_write.is_file());
    drop((held_handle, write_handle));
    assert_eq!(fs::read(&held_saves).unwrap(), b"held open");
    assert_eq!(fs::read(&held_write).unwrap(), b"held write");
    assert_eq!(fs::read(&non_hex).unwrap(), b"not ours");
    assert_eq!(fs::read(&upper_hex).unwrap(), b"not ours");
    assert_eq!(fs::read(&other_tmp).unwrap(), b"not ours");
    assert_eq!(fs::read(&ws_tmp).unwrap(), b"not ours");
    assert!(dir_tmp.is_dir());
    if has_link {
        assert!(fs::symlink_metadata(&link_tmp).is_ok());
    }
    assert_eq!(fs::read(&outside_tmp).unwrap(), b"outside target");

    if has_link {
        let _ = fs::remove_dir(&link_tmp).or_else(|_| fs::remove_file(&link_tmp));
    }
}

#[test]
fn k2_2_3_find_good_hears_stop_without_scanning_all_generations() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = Temp::new("k2_2_3");
    let s = Solve::new(&tmp);
    let (mut d, _) = docs(&s.path, s.layer.store());
    d.restore().unwrap();
    add_doc(&mut d, "generation payload");
    d.exit().unwrap();

    let saves = s.path.join("saves");
    let head = json::parse(&fs::read(saves.join("recovery.json")).unwrap()).unwrap();
    let orig_texts = fs::read(saves.join(head.get("file").unwrap().as_str().unwrap())).unwrap();
    for i in 0..12u64 {
        fs::write(saves.join(format!("texts-{i:016x}")), &orig_texts).unwrap();
    }

    // Part A: Stop raised during Checkpoint::select barrier failure -> COMMIT_FATE is kept and find_good hears Stop.
    let cp = d.capture(|| None).unwrap().checkpoint(None, &mut |_| {}, &run()).unwrap();
    let stop_sel = Arc::new(AtomicBool::new(false));
    let stop_hook = stop_sel.clone();
    on_points(Some(Box::new(move |p| {
        if p == Point::Syncs {
            stop_hook.store(true, Ordering::Release);
            return false;
        }
        true
    })));
    let sel_err = cp.select(&stop_sel).unwrap_err();
    on_points(None);
    assert_eq!(sel_err.code, code::COMMIT_FATE, "COMMIT_FATE must never be hidden by Stop");
    assert!(
        names_in(&d, "good").is_empty(),
        "point 3: find_good must stop immediately when Stop is raised during select"
    );
    drop((d, s));

    // Part B: Stop already raised on restore_stoppable with damaged recovery.json and many generations.
    fs::write(saves.join("recovery.json"), b"damaged").unwrap();
    let (_st, reopened) = reopen(&tmp.file("solve"));
    let err = reopened.restore_stoppable(None, &AtomicBool::new(true)).unwrap_err();
    assert_eq!(err.code, code::BY_USER);
    assert!(
        names_in(&reopened, "good").is_empty(),
        "point 3: find_good must not scan generations after Stop was raised: {:?}",
        names_in(&reopened, "good")
    );
}

#[test]
fn k2_2_4_a_damaged_log_is_left_out_of_a_backup_that_every_version_2_reader_takes() {
    let tmp = Temp::new("k2_2_4");
    let mut s = Solve::new(&tmp);
    s.commit(&[1]);
    let (d, _) = docs(&s.path, s.layer.store());
    let partly = log_of(&d, &[("untitled-1", "script", "reads"), ("untitled-2", "sketch", "unknown kind")]);
    let clean = log_of(&d, &[("untitled-1", "script", "reads")]);
    let (k, disk) = (common::kernel(), Fs::default());
    let reader = s.layer.store().history_reader();
    let log = s.path.join("saves/session.c600log");
    fs::create_dir_all(s.path.join("saves")).unwrap();

    // What a manifest of version 2 leaves out has one of these names. Its readers refuse every other one.
    const NAMES: [&str; 5] = [
        "external document links detached",
        "local metadata omitted",
        "unknown handed evidence",
        "possible interrupted temporary file",
        "unrelated session entries",
    ];
    // The first nine are said of every backup, the next one of a backup of a folder, and then one where the log's texts
    // are carried apart from it.
    let named = |left_out: &[Json]| {
        assert_eq!(left_out[9], Json::text("other unsaved documents in memory (not confirmed)"), "{left_out:?}");
        let apart = left_out.get(10) == Some(&Json::text("saves/session.c600log (replaced by supplied drafts)"));
        left_out[10 + usize::from(apart)..].iter().all(|e| NAMES.iter().any(|name| e == &Json::text(name)))
    };
    for (what, bytes, texts) in [("cut", &b"cut"[..], vec![]), ("partly", &partly[..], vec!["reads"])] {
        fs::write(&log, bytes).unwrap();
        let b = Backup::new(&k, None, &disk);
        let room = b.meter(&reader, &s.path).room().unwrap();
        let zip = tmp.file(&format!("{what}.zip"));
        let made = b.write(&reader, &s.path, &zip, &mut |_| {}, &run()).unwrap();
        assert_eq!(room["bundle_stored"].used, zip.metadata().unwrap().len(), "{what}: meter must match archive");
        let Some(Json::List(left_out)) = made.get("payload").unwrap().get("excluded") else { panic!() };
        assert!(named(left_out), "{what}: a name that a version 2 reader refuses: {left_out:?}");
        assert!(left_out.contains(&Json::text("unrelated session entries")), "{what}: {left_out:?}");
        assert_eq!(b.verify(&zip, &mut |_| {}, &run()).unwrap(), made, "{what}");
        let back = tmp.empty(&format!("{what}-back"));
        b.unpack(&zip, &back, &mut |_| {}, &run()).unwrap();
        let (_st, d_back) = reopen(&back);
        d_back.restore().unwrap();
        assert_eq!(contents(&d_back), texts, "{what}");
    }

    // A log that reads is carried, and nothing is left out for it.
    fs::write(&log, &clean).unwrap();
    let b = Backup::new(&k, None, &disk);
    let clean_m = b.write(&reader, &s.path, &tmp.file("clean.zip"), &mut |_| {}, &run()).unwrap();
    let Some(Json::List(clean_excl)) = clean_m.get("payload").unwrap().get("excluded") else { panic!() };
    assert!(!clean_excl.contains(&Json::text("unrelated session entries")), "{clean_excl:?}");
}

#[test]
fn k2_2_5_uncertain_save_of_previously_saved_script_stays_unsaved_and_recovers() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = Temp::new("k2_2_5");
    let s = Solve::new(&tmp);
    let scripts = tmp.empty("scripts");
    let (mut d, files) = docs(&s.path, s.layer.store());
    let grant = files.grant(&scripts).unwrap();
    d.restore().unwrap();

    // Create and save script to file first ("v1").
    let id = add_doc(&mut d, "v1");
    let target = format!("{grant}/a.6cs");
    d.save_as(&id, &target).unwrap();
    assert_eq!(d.with(|st| st.document(&id)).unwrap().get("dirty"), Some(&Value::Bool(false)));

    // Edit to "v2", then fail folder sync after rename (uncertain end).
    d.with(|st| st.edit(&id, b"v2")).unwrap();
    on_points(Some(Box::new(|p| p != Point::Syncs)));
    let err = d.save(&id).unwrap_err();
    on_points(None);
    assert_eq!(err.code, c600_session::code::DISK_FULL);
    assert!(err.detail.contains("not synced"), "{}", err.detail);
    assert_eq!(fs::read(scripts.join("a.6cs")).unwrap(), b"v2");
    assert_eq!(d.with(|st| st.document(&id)).unwrap().get("dirty"), Some(&Value::Bool(true)));
    assert_eq!(d.with(|st| st.document(&id)).unwrap().get("file"), Some(&text(&target)));
    assert_eq!(d.close(&id, false).unwrap_err().code, code::CONFIRMATION_REQUIRED);

    // Inspecting on_disk must NOT falsely clear `dirty` when folder durability was never confirmed.
    let looked = d.on_disk(&id).unwrap();
    assert_eq!(
        looked.get("dirty"),
        Some(&Value::Bool(true)),
        "point 5: on_disk readback must not mark an unconfirmed save clean"
    );

    // Reverting editor text to "v1" still stays dirty because "v1" is no longer on disk.
    d.with(|st| st.edit(&id, b"v1")).unwrap();
    assert_eq!(d.with(|st| st.document(&id)).unwrap().get("dirty"), Some(&Value::Bool(true)));

    // Restore "v2", exit, simulate power cut rolling a.6cs back to "v1", and reopen: both versions survive.
    d.with(|st| st.edit(&id, b"v2")).unwrap();
    d.exit().unwrap();
    drop((d, s));
    fs::write(scripts.join("a.6cs"), b"v1").unwrap();
    let (st1, d1) = reopen(&tmp.file("solve"));
    d1.restore().unwrap();
    let listed = d1.with(|st| st.listed(&id)).unwrap();
    assert_eq!(d1.with(|st| st.document(&id)).unwrap().get("contents"), Some(&text("v2")));
    assert_eq!(listed.get("dirty"), Some(&Value::Bool(true)));
    assert_eq!(listed.get("place").and_then(|p| p.get("state")), Some(&text("changed")));
    assert_eq!(fs::read(scripts.join("a.6cs")).unwrap(), b"v1");
    drop((d1, st1));

    // Retry after disk heals (both same text and further edit) succeeds without false conflict;
    // external edit after uncertain save is still caught as changed.
    let tmp2 = Temp::new("k2_2_5_retry");
    let s2 = Solve::new(&tmp2);
    let scripts2 = tmp2.empty("scripts");
    let (mut d2, files2) = docs(&s2.path, s2.layer.store());
    let g2 = files2.grant(&scripts2).unwrap();
    d2.restore().unwrap();
    let id2 = add_doc(&mut d2, "v1");
    d2.save_as(&id2, &format!("{g2}/a.6cs")).unwrap();
    d2.with(|st| st.edit(&id2, b"v2")).unwrap();
    on_points(Some(Box::new(|p| p != Point::Syncs)));
    assert_eq!(d2.save(&id2).unwrap_err().code, c600_session::code::DISK_FULL);
    on_points(None);
    d2.with(|st| st.edit(&id2, b"v3")).unwrap();
    d2.save(&id2).unwrap();
    assert_eq!(d2.with(|st| st.document(&id2)).unwrap().get("dirty"), Some(&Value::Bool(false)));
    assert_eq!(fs::read(scripts2.join("a.6cs")).unwrap(), b"v3");

    // Uncertain save followed by external edit -> refused, external bytes preserved.
    d2.with(|st| st.edit(&id2, b"v4")).unwrap();
    on_points(Some(Box::new(|p| p != Point::Syncs)));
    assert_eq!(d2.save(&id2).unwrap_err().code, c600_session::code::DISK_FULL);
    on_points(None);
    fs::write(scripts2.join("a.6cs"), b"theirs").unwrap();
    assert_eq!(d2.save(&id2).unwrap_err().code, code::CONFIRMATION_REQUIRED);
    assert_eq!(fs::read(scripts2.join("a.6cs")).unwrap(), b"theirs");

    // Uncertain save_as to a second file leaves the original saved file as source of truth.
    let id3 = add_doc(&mut d2, "orig");
    d2.save_as(&id3, &format!("{g2}/orig.6cs")).unwrap();
    d2.with(|st| st.edit(&id3, b"moved")).unwrap();
    on_points(Some(Box::new(|p| p != Point::Syncs)));
    assert_eq!(d2.save_as(&id3, &format!("{g2}/other.6cs")).unwrap_err().code, c600_session::code::DISK_FULL);
    on_points(None);
    assert_eq!(d2.with(|st| st.document(&id3)).unwrap().get("file"), Some(&text(&format!("{g2}/orig.6cs"))));
    assert_eq!(d2.with(|st| st.document(&id3)).unwrap().get("dirty"), Some(&Value::Bool(true)));
    d2.with(|st| st.edit(&id3, b"orig")).unwrap();
    assert_eq!(d2.with(|st| st.document(&id3)).unwrap().get("dirty"), Some(&Value::Bool(false)));
}

/// Another program's save in `out`, which ends with its sweep of that folder. A file that is here counts as one from before
/// that program's start once its time is set back.
fn another_program(tmp: &Temp, out: &Path) -> impl Fn() + Clone + 'static {
    let theirs = Solve::at(&tmp.file("theirs"));
    let (mut d, files) = docs(&theirs.path, theirs.layer.store());
    d.restore().unwrap();
    let (id, to) = (add_doc(&mut d, "theirs"), format!("{}/theirs.6cs", files.grant(out).unwrap()));
    move || drop(d.clone().save_as(&id, &to).unwrap())
}
fn names_of(folder: &Path) -> Vec<String> {
    let mut names: Vec<_> =
        fs::read_dir(folder).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

#[test]
fn k2_2_6_a_sweep_leaves_the_file_that_a_save_still_writes() {
    let tmp = Temp::new("k2_2_6");
    let (out, s) = (tmp.empty("out"), Solve::new(&tmp));
    let (mut d, files) = docs(&s.path, s.layer.store());
    d.restore().unwrap();
    let (mine, sweeps) = (add_doc(&mut d, "mine"), another_program(&tmp, &out));
    let swept = Arc::new(AtomicUsize::new(0));
    let count = swept.clone();
    on_durable_step(Some(Box::new(move |step, new| {
        if step == "temp_sync" && new.parent().is_some_and(|p| p.ends_with("out")) {
            backdate(new, 120);
            sweeps();
            assert!(new.is_file(), "a sweep took the file that is still being written");
            count.fetch_add(1, Ordering::SeqCst);
        }
    })));
    let saved = d.save_as(&mine, &format!("{}/mine.6cs", files.grant(&out).unwrap()));
    on_durable_step(None);
    saved.unwrap();
    assert_eq!((swept.load(Ordering::SeqCst), fs::read(out.join("mine.6cs")).unwrap()), (1, b"mine".to_vec()));
    assert_eq!(names_of(&out), ["mine.6cs", "theirs.6cs"]);
}

#[test]
fn k2_2_10_a_sweep_leaves_the_file_that_a_backup_still_writes() {
    /// The disk, and what happens just before the backup's file gets its name.
    struct Before<F>(Fs, F);
    struct Named<F>(Box<dyn Folder>, F);
    impl<F: Fn() + Send> Folder for Named<F> {
        fn path(&self) -> &Path {
            self.0.path()
        }
        fn check(&self) -> io::Result<()> {
            self.0.check()
        }
        fn naming(
            &self,
            publish: &mut dyn FnMut() -> Result<(), c600_command::Error>,
        ) -> Result<(), c600_command::Error> {
            (self.1)();
            self.0.naming(publish)
        }
    }
    impl<F: Fn() + Clone + Send + 'static> BackupDisk for Before<F> {
        fn single(&self) -> fn(&File) -> io::Result<()> {
            self.0.single()
        }
        fn hold(&self, path: &Path, empty: bool) -> io::Result<Box<dyn Folder>> {
            self.0.hold(path, empty)
        }
        fn reserve(&self, path: &Path) -> Result<Box<dyn Folder>, c600_command::Error> {
            Ok(Box::new(Named(self.0.reserve(path)?, self.1.clone())))
        }
        fn open(&self, path: &Path) -> io::Result<Box<dyn Stream>> {
            self.0.open(path)
        }
        fn create(&self, path: &Path) -> io::Result<Box<dyn Stream>> {
            self.0.create(path)
        }
        fn mkdir(&self, path: &Path) -> io::Result<()> {
            self.0.mkdir(path)
        }
        fn remove(&self, path: &Path, directory: bool) -> io::Result<()> {
            self.0.remove(path, directory)
        }
        fn replace(&self, temporary: &Path, destination: &Path) -> io::Result<()> {
            self.0.replace(temporary, destination)
        }
        fn barrier(&self, path: &Path) -> io::Result<()> {
            self.0.barrier(path)
        }
    }
    let tmp = Temp::new("k2_2_10");
    let (out, mut s) = (tmp.empty("out"), Solve::new(&tmp));
    s.commit(&[1]);
    let (k, zip) = (common::kernel(), out.join("solve.zip"));
    let disk = Before(Fs::default(), another_program(&tmp, &out));
    let b = Backup::new(&k, None, &disk);
    // The file is whole and is read back when its time is set back, so the backup finds it unchanged.
    let mut set_back = 0;
    let mut progress = |p: c600_session::persist::backup::Progress| {
        if p.phase == c600_session::persist::backup::Phase::Verify {
            for name in names_of(&out).iter().filter(|name| name.ends_with(".tmp")) {
                backdate(&out.join(name), 120);
                set_back += 1;
            }
        }
    };
    let made = b.write(&s.layer.store().history_reader(), &s.path, &zip, &mut progress, &run()).unwrap();
    assert!(set_back > 0);
    assert_eq!(b.verify(&zip, &mut |_| {}, &run()).unwrap(), made);
    assert_eq!(names_of(&out), ["solve.zip", "theirs.6cs"]);
}

/// Each removal changes the folder's own time, which is no reason to leave the next leftover.
#[test]
fn k2_2_7_one_sweep_takes_every_leftover_of_a_folder() {
    let tmp = Temp::new("k2_2_7");
    drop(Solve::new(&tmp));
    let (solve, saves) = (tmp.file("solve"), tmp.empty("solve/saves"));
    let left: Vec<PathBuf> = (1..=3).map(|n| saves.join(format!("c600-{n:016x}.tmp"))).collect();
    for at in &left {
        fs::write(at, b"crash leftover").unwrap();
        backdate(at, 120);
    }
    let (_store, d) = reopen(&solve);
    d.restore().unwrap();
    let there: Vec<_> = left.iter().filter(|at| at.exists()).collect();
    assert!(there.is_empty(), "one opening left {there:?}");
}

/// A generation that does not read, here one of a later program and a folder of such a name, hides no other one and not
/// the log.
#[test]
fn k2_2_8_a_generation_that_does_not_read_hides_no_other() {
    let tmp = Temp::new("k2_2_8");
    let s = Solve::new(&tmp);
    let (mut d, _) = docs(&s.path, s.layer.store());
    d.restore().unwrap();
    add_doc(&mut d, "kept");
    d.exit().unwrap();
    drop((d, s));
    let (solve, saves) = (tmp.file("solve"), tmp.file("solve/saves"));
    let head = json::parse(&fs::read(saves.join("recovery.json")).unwrap()).unwrap();
    let whole = head.get("file").unwrap().as_str().unwrap().to_owned();
    let catalogue = br#"{"version":3}"#;
    let later = [&[0; 8][..], &(catalogue.len() as u32).to_le_bytes(), catalogue].concat();
    fs::write(saves.join("texts-0000000000000000"), later).unwrap();
    fs::create_dir(saves.join("texts-0000000000000001")).unwrap();
    fs::write(saves.join("recovery.json"), b"damaged").unwrap();

    let (_store, d) = reopen(&solve);
    d.restore().unwrap_err();
    assert_eq!(names_in(&d, "good"), [whole.as_str(), "session.c600log"]);
}

/// The window takes an exit without a log for one that kept every text, so an exit that cannot keep them is refused: the
/// texts stay open and unsaved, and the next exit that can keep them does.
#[test]
fn k2_2_9_a_journal_only_exit_that_cannot_keep_the_texts_is_refused() {
    let tmp = Temp::new("k2_2_9");
    let mut s = Solve::new(&tmp);
    pin_and_jumble_on(&mut s);
    let files = Folders::new(&s.path).unwrap();
    let history = s.layer.store().history_reader();
    let mut store = DocumentStore::new(common::kernel(), Table::h08(), history, Box::new(files), "session.c600log");
    store.set_session_files(Box::new(FsFiles::inside(&s.path, "saves").unwrap()));
    store.set_preferences(beyond_any_log());
    store.exit_by_journal();
    let mut d = SharedDocuments::new(store);
    d.restore().unwrap();
    for body in ["first", "second"] {
        add_doc(&mut d, body);
    }
    // The first sync of the folder is the one before the selection; the later ones are of the selection itself.
    for good in 0..2 {
        for save in [true, false] {
            let seen = std::cell::Cell::new(0);
            on_points(Some(Box::new(move |p| p != Point::Syncs || seen.replace(seen.get() + 1) < good)));
            let refused = if save { d.save(SESSION_DOCUMENT) } else { d.exit() };
            on_points(None);
            assert!(refused.is_err(), "sync {good} failed, and yet: {refused:?}");
            assert_eq!((d.with(|st| st.unsaved()), contents(&d)), (2, vec!["first".to_owned(), "second".to_owned()]));
        }
        if good == 0 {
            let kept = d.exit().unwrap();
            assert_eq!((kept.get("file"), kept.get("documents")), (Some(&Value::Null), Some(&Value::Int(2))));
            d.with(|st| st.edit("untitled-1", b"first")).unwrap();
        }
    }
    drop((d, s));
    let (_store, d) = reopen(&tmp.file("solve"));
    d.restore().unwrap();
    assert_eq!(contents(&d), ["first", "second"]);
}

// ----- k2-f-store: regression tests -----

#[test]
fn k2_f_1_damaged_solve_removes_nothing_on_sweep() {
    let tmp = Temp::new("k2_f_1");
    let mut s = Solve::new(&tmp);
    s.commit(&[1]);
    let (mut d, _) = docs(&s.path, s.layer.store());
    d.restore().unwrap();
    let solve = s.path.clone();
    let saves = solve.join("saves");
    add_doc(&mut d, "g1");
    d.exit().unwrap();
    let head1 = json::parse(&fs::read(saves.join("recovery.json")).unwrap()).unwrap();
    let gen1_file = head1.get("file").unwrap().as_str().unwrap().to_owned();
    let gen1_bytes = fs::read(saves.join(&gen1_file)).unwrap();
    for label in ["g2", "g3"] {
        add_doc(&mut d, label);
        d.exit().unwrap();
    }
    let head = json::parse(&fs::read(saves.join("recovery.json")).unwrap()).unwrap();
    let current_file = head.get("file").unwrap().as_str().unwrap().to_owned();
    let retiring_file = head.get("retiring").unwrap().get("file").unwrap().as_str().unwrap().to_owned();
    assert_eq!(retiring_file, gen1_file);
    // Simulate a crash before the 3rd exit retired gen1 so retiring_file is still on disk.
    fs::write(saves.join(&retiring_file), &gen1_bytes).unwrap();
    assert!(saves.join(&retiring_file).is_file(), "retiring generation must exist before reopen");
    let extra_texts = saves.join("texts-00000000000000aa");
    fs::copy(saves.join(&current_file), &extra_texts).unwrap();
    let solve_tmp = solve.join("c600-0000000000000001.tmp");
    let saves_tmp = saves.join("c600-0000000000000002.tmp");
    fs::write(&solve_tmp, b"leftover root").unwrap();
    fs::write(&saves_tmp, b"leftover saves").unwrap();
    backdate(&solve_tmp, 120);
    backdate(&saves_tmp, 120);
    drop((d, s));

    // Append a valid frame holding an invalid record so the solve opens as damaged without truncation.
    let bad_frame = c600_session::journal::frame(b"{\"record\":\"bad\"}");
    fs::OpenOptions::new().append(true).open(solve.join("journal")).unwrap().write_all(&bad_frame).unwrap();

    let store = JournalStore::open(Box::new(FsDisk::new(&solve).unwrap())).unwrap();
    assert!(store.history_reader().history().unwrap().damaged.is_some(), "journal must be damaged");
    let (reopened, _) = docs(&solve, &store);
    reopened.restore().unwrap();

    assert!(solve_tmp.is_file(), "point 1: damaged solve must not remove solve temp file");
    assert!(saves_tmp.is_file(), "point 1: damaged solve must not remove saves temp file");
    assert!(saves.join(&retiring_file).is_file(), "point 1: damaged solve must not remove retiring generation");
    assert!(extra_texts.is_file(), "point 1: damaged solve must not remove unselected texts file");
}

#[test]
fn k2_f_2_unknown_document_kind_reports_newer_program_not_damaged() {
    let tmp = Temp::new("k2_f_2");
    let mut s = Solve::new(&tmp);
    s.commit(&[1]);
    let (d, _) = docs(&s.path, s.layer.store());
    let partly = log_of(&d, &[("untitled-1", "script", "reads"), ("untitled-2", "sketch", "from newer")]);
    let (k, disk) = (common::kernel(), Fs::default());
    let reader = s.layer.store().history_reader();

    let err = Backup::new(&k, None, &disk)
        .drafts(Drafts::Given(&partly), true)
        .write(&reader, &s.path, &tmp.file("given.zip"), &mut |_| {}, &run())
        .unwrap_err();
    assert_eq!(err.code, c600_session::persist::codes::VERSION, "unknown kind must report PS2 version: {err:?}");
    assert!(err.detail.contains("newer"), "unknown kind must say newer program: {}", err.detail);

    // Framed document catalogue holding an unknown document kind.
    let body = b"hello";
    let catalogue = object([
        ("active", Value::Null),
        ("preferences", Value::Null),
        (
            "tabs",
            Value::Array(vec![object([
                ("bytes", Value::Int(body.len() as i64)),
                ("dirty", Value::Bool(true)),
                ("id", text("untitled-1")),
                ("kind", text("sketch")),
                ("name", Value::Null),
                ("saved", Value::Null),
                ("sha256", text(&sha256_hex(body))),
            ])]),
        ),
        ("version", Value::Int(1)),
    ])
    .canonical()
    .into_bytes();
    let mut framed = Vec::new();
    framed.extend_from_slice(&0u64.to_le_bytes());
    framed.extend_from_slice(&(catalogue.len() as u32).to_le_bytes());
    framed.extend_from_slice(&catalogue);
    framed.extend_from_slice(&1u64.to_le_bytes());
    framed.extend_from_slice(&(body.len() as u32).to_le_bytes());
    framed.extend_from_slice(body);

    let cat_err = Snapshot::read(&mut io::Cursor::new(&framed)).unwrap_err();
    assert_eq!(cat_err.code, c600_session::persist::codes::VERSION, "catalogue unknown kind must be PS2: {cat_err:?}");
    assert!(cat_err.detail.contains("newer"), "catalogue message must say newer program: {}", cat_err.detail);

    // Selected generation holding an unknown document kind must refuse with PS2 version, not damaged.
    let saves = s.path.join("saves");
    fs::create_dir_all(&saves).unwrap();
    fs::write(saves.join("texts-0000000000000001"), &framed).unwrap();
    let sel = object([
        ("file", text("texts-0000000000000001")),
        ("generation", Value::Int(1)),
        ("manifest", Value::Null),
        ("native", Value::Null),
        ("previous", Value::Null),
        ("retiring", Value::Null),
        ("sha256", text(&sha256_hex(&framed))),
        ("version", Value::Int(2)),
    ])
    .canonical();
    fs::write(saves.join("recovery.json"), sel).unwrap();
    drop((reader, d, s));

    let (_store, reopened) = reopen(&tmp.file("solve"));
    let restore_err = reopened.restore().unwrap_err();
    assert_eq!(
        restore_err.code,
        c600_session::persist::codes::VERSION,
        "restore of unknown-kind generation must be PS2 version: {restore_err:?}"
    );
    assert!(restore_err.detail.contains("newer"), "restore message must say newer program: {}", restore_err.detail);
}

#[test]
fn k2_f_3_find_good_reports_unreadable_generations_and_log() {
    let tmp = Temp::new("k2_f_3");
    let s = Solve::new(&tmp);
    let (mut d, _) = docs(&s.path, s.layer.store());
    d.restore().unwrap();
    add_doc(&mut d, "kept");
    d.exit().unwrap();
    drop((d, s));

    let (solve, saves) = (tmp.file("solve"), tmp.file("solve/saves"));
    let head = json::parse(&fs::read(saves.join("recovery.json")).unwrap()).unwrap();
    let whole = head.get("file").unwrap().as_str().unwrap().to_owned();
    // Version 2 is that of a catalogue with a notebook.
    let catalogue = br#"{"version":1000}"#;
    let later = [&[0; 8][..], &(catalogue.len() as u32).to_le_bytes(), catalogue].concat();
    fs::write(saves.join("texts-0000000000000000"), later).unwrap();
    fs::write(saves.join("texts-0000000000000001"), b"cut").unwrap();
    fs::write(saves.join("session.c600log"), b"cut").unwrap();
    fs::write(saves.join("recovery.json"), b"damaged").unwrap();

    let (_store, d) = reopen(&solve);
    d.restore().unwrap_err();
    assert_eq!(names_in(&d, "good"), [whole.as_str()]);

    let state = d.with(|st| st.drafts());
    let unreadable = state
        .get("unreadable")
        .and_then(Value::as_array)
        .expect("point 3: drafts() must report unreadable generations and log");
    let mut found: Vec<(String, String)> = Vec::new();
    for entry in unreadable {
        let file = entry.get("file").and_then(Value::as_str).unwrap().to_owned();
        let code = entry.get("code").and_then(Value::as_str).unwrap().to_owned();
        let message = entry.get("message").and_then(Value::as_str).unwrap();
        assert!(!message.is_empty(), "unreadable entry for {file} must carry a message");
        found.push((file, code));
    }
    assert!(
        found.contains(&("texts-0000000000000000".into(), c600_session::persist::codes::VERSION.into())),
        "missing newer generation: {found:?}"
    );
    assert!(
        found.contains(&("texts-0000000000000001".into(), c600_session::persist::codes::FORMAT.into())),
        "missing damaged generation: {found:?}"
    );
    assert!(
        found.contains(&("session.c600log".into(), c600_session::persist::codes::FORMAT.into())),
        "missing damaged log: {found:?}"
    );

    // Once the newer-version generation is moved aside, recover succeeds and clears `unreadable`.
    fs::remove_file(saves.join("texts-0000000000000000")).unwrap();
    d.recover().unwrap();
    assert!(d.with(|st| st.drafts()).get("unreadable").is_none(), "unreadable clears after recovery");
}
