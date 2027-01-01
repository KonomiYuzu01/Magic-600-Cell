use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs::{self, File, TryLockError};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use c600_digest::sha256_hex;
use c600_migrate::source::{stage, Barrier, Hooks, Refusal, SourceRequest};
use c600_platform::legacy::{entry_metadata, open_legacy_lock, DirectoryWatch, EntryMetadata, WatchReport};
use c600_session::persist::codes::FORMAT;

const DB: &str = "session.sqlite3";
const WAL: &str = "session.sqlite3-wal";
const SHM: &str = "session.sqlite3-shm";
const LOCK: &str = "engine.lock";
const BUSY: &str = "PS3:busy.legacy_session_locked";
const UNVERIFIED: &str = "PS3:input.source_preservation_unverified";
const DB_BYTES: &[u8] = b"synthetic 0.4 database pages";
const WAL_BYTES: &[u8] = b"synthetic WAL-only pages";

type SourceState = BTreeMap<PathBuf, (EntryMetadata, Option<String>)>;

struct Fixture {
    root: PathBuf,
    request: SourceRequest,
}

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("c600-lp6-i1-{}-{now}-{id}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let folder = root.join("legacy");
        fs::create_dir(&folder).unwrap();
        let fixture = Self { request: SourceRequest { folder, staging: root.join("stage"), logs: vec![] }, root };
        fs::write(fixture.source(DB), DB_BYTES).unwrap();
        fs::write(fixture.source(LOCK), b"0").unwrap();
        fixture
    }

    fn source(&self, relative: &str) -> PathBuf {
        self.request.folder.join(relative)
    }

    fn state(&self) -> SourceState {
        fn capture(root: &Path, relative: &Path, entries: &mut SourceState) {
            let path = if relative.as_os_str().is_empty() { root.to_path_buf() } else { root.join(relative) };
            let metadata = entry_metadata(&path).unwrap();
            if metadata.directory {
                for child in fs::read_dir(&path).unwrap() {
                    capture(root, &relative.join(child.unwrap().file_name()), entries);
                }
            }
            let digest = metadata.regular.then(|| sha256_hex(&fs::read(&path).unwrap()));
            let name = if relative.as_os_str().is_empty() { Path::new(".") } else { relative };
            entries.insert(name.to_path_buf(), (metadata, digest));
        }

        let mut entries = BTreeMap::new();
        capture(&self.request.folder, Path::new(""), &mut entries);
        entries
    }

    fn assert_refused(&self, expected: &SourceState) {
        assert!(!self.request.staging.exists());
        assert_eq!(&self.state(), expected);
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).unwrap();
    }
}

#[derive(Default)]
struct TestWatch {
    folder: Option<PathBuf>,
    arm_fails: bool,
    report: Rc<RefCell<WatchReport>>,
    drains: usize,
    on_drain: Option<Box<dyn FnOnce()>>,
}

impl DirectoryWatch for TestWatch {
    fn arm(&mut self, dir: &Path) -> io::Result<()> {
        self.folder = Some(dir.to_path_buf());
        if self.arm_fails {
            return Err(io::Error::other(dir.display().to_string()));
        }
        self.report.borrow_mut().armed = true;
        Ok(())
    }

    fn stop_and_drain(&mut self) -> WatchReport {
        self.drains += 1;
        if let Some(check) = self.on_drain.take() {
            check();
        }
        self.report.take()
    }
}

struct At<F>(F);

impl<F: FnMut(Barrier)> Hooks for At<F> {
    fn at(&mut self, barrier: Barrier) {
        (self.0)(barrier);
    }
}

/// Records each source file the stage opens, alongside the barriers.
struct Opened<F> {
    at: F,
    opened: Vec<String>,
}

impl<F: FnMut(Barrier)> Hooks for Opened<F> {
    fn at(&mut self, barrier: Barrier) {
        (self.at)(barrier);
    }

    fn opening(&mut self, name: &std::ffi::OsStr) {
        self.opened.push(name.to_str().unwrap().to_owned());
    }
}

fn accept_model(_: &[u8], _: Option<&[u8]>) -> Result<(), Refusal> {
    Ok(())
}

fn assert_lock_held(path: &Path) {
    let other = open_legacy_lock(path).unwrap();
    assert!(matches!(other.try_lock(), Err(TryLockError::WouldBlock)));
}

/// CT-PS3-01 (part: the source stage with the watch test double on every platform: the database and WAL bytes copied
/// under the read-only lock, the snapshot and guard refusals of F15, F16, F18, F20 and F21 in this file, the WAL-only
/// commit read from the staged copy in `convert.rs`, and the source never opened as a database, since the reader reads
/// only the staged bytes; not run: the Windows lock, write guard and directory watch on a real 0.4 session folder, which
/// `tests/test_path_b_import.py` runs on Windows only)
#[test]
fn ct_ps3_01_f4_copies_database_and_wal_bytes_under_the_lock() {
    let mut fixture = Fixture::new();
    fs::write(fixture.source(WAL), WAL_BYTES).unwrap();
    fs::write(fixture.source(SHM), b"shm stays in the source").unwrap();
    fs::create_dir(fixture.source("sub")).unwrap();
    fs::write(fixture.source("sub/extra"), b"nested source entry").unwrap();
    let log = fixture.root.join("selected.log");
    let log_bytes = vec![42; 70_000];
    fs::write(&log, &log_bytes).unwrap();
    fixture.request.logs.push(log.clone());
    let before = fixture.state();

    let lock_path = fixture.source(LOCK);
    let drain_lock = lock_path.clone();
    let drain_database = fixture.source(DB);
    let mut watch = TestWatch {
        on_drain: Some(Box::new(move || {
            open_legacy_lock(&drain_lock).unwrap().try_lock().expect("lock released before drain");
            File::options().write(true).open(drain_database).expect("guard released before drain");
        })),
        ..TestWatch::default()
    };
    let report = Rc::clone(&watch.report);
    let mut barriers = vec![];
    let mut hooks = Opened {
        at: |barrier| {
            assert!(report.borrow().armed);
            barriers.push(barrier);
            if barrier == Barrier::AfterLock && cfg!(windows) {
                let error = File::options().write(true).open(fixture.source(DB)).unwrap_err();
                assert_eq!(error.raw_os_error(), Some(32));
            }
        },
        opened: Vec::new(),
    };
    let staged = stage(&fixture.request, &mut watch, &mut hooks, &mut |database, wal| {
        assert_lock_held(&lock_path);
        assert_eq!(database, DB_BYTES);
        assert_eq!(wal, Some(WAL_BYTES));
        Ok(())
    })
    .unwrap();
    // LP6-06: the stage opens the database, the WAL, the nested file and the lock, and never the -shm sidecar.
    let mut opened = std::mem::take(&mut hooks.opened);
    drop(hooks);
    opened.sort();
    assert_eq!(opened, [LOCK, DB, WAL, "sub/extra"]);

    assert_eq!(
        barriers,
        [
            Barrier::AfterFirstSnapshot,
            Barrier::AfterLock,
            Barrier::AfterCopy,
            Barrier::AfterFinalLockDigest,
            Barrier::BeforeRelease,
        ]
    );
    assert_eq!(watch.folder, Some(fs::canonicalize(&fixture.request.folder).unwrap()));
    assert_eq!(watch.drains, 1);
    assert_eq!(staged.staging, fs::canonicalize(&fixture.request.staging).unwrap());
    assert_eq!(staged.database, staged.staging.join("copy.sqlite3"));
    assert_eq!(staged.wal, Some(staged.staging.join("copy.sqlite3-wal")));
    assert_eq!(fs::read(staged.database).unwrap(), DB_BYTES);
    assert_eq!(fs::read(staged.wal.unwrap()).unwrap(), WAL_BYTES);
    assert!(!staged.staging.join("copy.sqlite3-shm").exists());
    let names = [LOCK, DB, WAL, "sub/extra"];
    assert!(!staged.source_files.iter().any(|source| source.name == SHM), "the -shm is never digested");
    assert_eq!(staged.source_files.len(), names.len());
    for name in names {
        let source = staged.source_files.iter().find(|source| source.name == name).unwrap();
        let (metadata, digest) = &before[Path::new(name)];
        assert_eq!(source.size, metadata.size);
        assert_eq!(Some(&source.sha256), digest.as_ref());
    }
    assert_eq!(staged.logs.len(), 1);
    assert_eq!(staged.logs[0].name, "selected.log");
    assert_eq!(staged.logs[0].path, staged.staging.join("logs/selected.log"));
    assert_eq!(fs::read(&staged.logs[0].path).unwrap(), log_bytes);
    assert_eq!(staged.logs[0].sha256, sha256_hex(&log_bytes));
    assert_eq!(fs::read(log).unwrap(), log_bytes);
    assert_eq!(fixture.state(), before);
}

#[test]
fn ct_ps3_01_f15_refuses_a_write_time_difference() {
    let fixture = Fixture::new();
    let mut expected = fixture.state();
    let mut watch = TestWatch::default();
    let report = Rc::clone(&watch.report);
    let refusal = stage(
        &fixture.request,
        &mut watch,
        &mut At(|barrier| {
            if barrier == Barrier::AfterLock {
                let path = fixture.source(LOCK);
                File::options()
                    .write(true)
                    .open(&path)
                    .unwrap()
                    .set_modified(UNIX_EPOCH + Duration::from_secs(1_600_000_000))
                    .unwrap();
                expected.get_mut(Path::new(LOCK)).unwrap().0 = entry_metadata(&path).unwrap();
                report.borrow_mut().events.push("engine.lock modified".into());
            }
        }),
        &mut accept_model,
    )
    .unwrap_err();
    assert_eq!(refusal.code, UNVERIFIED);
    assert!(refusal.reason.starts_with("event, snapshot-diff"));
    assert!(refusal.reason.contains("engine.lock:written"));
    assert!(!refusal.reason.contains("digest-diff"));
    fixture.assert_refused(&expected);
}

#[test]
fn ct_ps3_01_f16_returns_the_model_refusal_and_removes_staging() {
    let fixture = Fixture::new();
    let before = fixture.state();
    let mut watch = TestWatch::default();
    let refusal = stage(&fixture.request, &mut watch, &mut (), &mut |bytes, wal| {
        assert_lock_held(&fixture.source(LOCK));
        assert_eq!(bytes, DB_BYTES);
        assert!(wal.is_none());
        assert!(fixture.request.staging.join("copy.sqlite3").is_file());
        Err(Refusal { code: "KN1:input.identity_mismatch", reason: "The legacy model differs.".into() })
    })
    .unwrap_err();
    assert_eq!(refusal, Refusal { code: "KN1:input.identity_mismatch", reason: "The legacy model differs.".into() });
    assert_eq!(watch.drains, 1);
    open_legacy_lock(&fixture.source(LOCK)).unwrap().try_lock().unwrap();
    fixture.assert_refused(&before);
}

#[test]
fn ct_ps3_01_f18_refuses_a_transient_sidecar_before_release() {
    let fixture = Fixture::new();
    let mut expected = fixture.state();
    let mut watch = TestWatch::default();
    let report = Rc::clone(&watch.report);
    let refusal = stage(
        &fixture.request,
        &mut watch,
        &mut At(|barrier| {
            if barrier == Barrier::BeforeRelease {
                assert_lock_held(&fixture.source(LOCK));
                let path = fixture.source(SHM);
                File::create_new(&path).unwrap();
                fs::remove_file(&path).unwrap();
                expected.get_mut(Path::new(".")).unwrap().0 = entry_metadata(&fixture.request.folder).unwrap();
                report.borrow_mut().events.extend(["shm added".into(), "shm removed".into()]);
            }
        }),
        &mut accept_model,
    )
    .unwrap_err();
    assert_eq!(refusal.code, UNVERIFIED);
    assert_eq!(refusal.reason, "event");
    fixture.assert_refused(&expected);
}

/// LP6-06: the -shm is never opened, but an existing sidecar that grows while the lock is held still refuses through
/// the snapshot difference, with no watch event.
#[test]
fn ct_ps3_01_a_changed_shm_refuses_without_being_opened() {
    let fixture = Fixture::new();
    fs::write(fixture.source(SHM), b"shm").unwrap();
    let mut watch = TestWatch::default();
    let refusal = stage(
        &fixture.request,
        &mut watch,
        &mut At(|barrier| {
            if barrier == Barrier::AfterCopy {
                fs::write(fixture.source(SHM), b"shm grown while held").unwrap();
            }
        }),
        &mut accept_model,
    )
    .unwrap_err();
    assert_eq!(refusal.code, UNVERIFIED);
    assert!(refusal.reason.contains("session.sqlite3-shm:size"), "{}", refusal.reason);
    assert!(!fixture.request.staging.exists());
}

#[test]
fn ct_ps3_01_p3_refuses_an_existing_legacy_lock() {
    let fixture = Fixture::new();
    let before = fixture.state();
    let existing = File::options().read(true).write(true).open(fixture.source(LOCK)).unwrap();
    existing.try_lock().unwrap();
    let mut watch = TestWatch::default();
    let refusal = stage(&fixture.request, &mut watch, &mut (), &mut |_, _| panic!("model check ran")).unwrap_err();
    assert_eq!(refusal.code, BUSY);
    assert!(refusal.reason.contains("Close Magic 600 Cell 0.4 first"));
    assert_eq!(watch.drains, 1);
    drop(existing);
    fixture.assert_refused(&before);
}

#[test]
fn ct_ps3_01_refuses_a_missing_lock_without_creating_it() {
    let fixture = Fixture::new();
    fs::remove_file(fixture.source(LOCK)).unwrap();
    let before = fixture.state();
    let mut watch = TestWatch::default();
    let refusal = stage(&fixture.request, &mut watch, &mut (), &mut accept_model).unwrap_err();
    assert_eq!(refusal.code, BUSY);
    assert!(watch.folder.is_none());
    assert!(!fixture.source(LOCK).exists());
    fixture.assert_refused(&before);
}

#[test]
fn ct_ps3_01_f20_legacy_start_at_each_lock_barrier() {
    for target in [Barrier::AfterLock, Barrier::AfterCopy, Barrier::AfterFinalLockDigest] {
        let fixture = Fixture::new();
        let mut expected = fixture.state();
        let mut watch = TestWatch::default();
        let report = Rc::clone(&watch.report);
        let mut attempts = 0;
        let result = stage(
            &fixture.request,
            &mut watch,
            &mut At(|barrier| {
                if barrier == target {
                    attempts += 1;
                    let path = fixture.source(LOCK);
                    let mut legacy = File::options().append(true).open(&path).expect("the append open succeeds");
                    let append = legacy.write_all(b"0");
                    if cfg!(windows) {
                        assert_eq!(append.unwrap_err().raw_os_error(), Some(33), "{target:?}");
                    } else {
                        append.unwrap();
                        assert!(matches!(legacy.try_lock(), Err(TryLockError::WouldBlock)));
                        drop(legacy);
                        expected.insert(LOCK.into(), (entry_metadata(&path).unwrap(), Some(sha256_hex(b"00"))));
                        report.borrow_mut().events.push("engine.lock modified".into());
                    }
                }
            }),
            &mut accept_model,
        );
        assert_eq!(attempts, 1, "{target:?}");
        if cfg!(windows) {
            result.unwrap();
            assert_eq!(fixture.state(), expected);
        } else {
            let refusal = result.unwrap_err();
            assert_eq!(refusal.code, UNVERIFIED);
            assert!(refusal.reason.starts_with("event, snapshot-diff"));
            if target == Barrier::AfterCopy {
                assert!(refusal.reason.contains("digest-diff [engine.lock]"));
            }
            fixture.assert_refused(&expected);
        }
    }
}

#[test]
fn ct_ps3_01_f21_refuses_overflow_or_error_with_equal_snapshots() {
    for reason in ["overflow", "watch-error"] {
        let fixture = Fixture::new();
        let before = fixture.state();
        let mut watch = TestWatch::default();
        let report = Rc::clone(&watch.report);
        let refusal = stage(
            &fixture.request,
            &mut watch,
            &mut At(|barrier| {
                if barrier == Barrier::AfterCopy {
                    let mut report = report.borrow_mut();
                    if reason == "overflow" {
                        report.overflows = 1;
                    } else {
                        report.errors.push(fixture.request.folder.display().to_string());
                    }
                }
            }),
            &mut accept_model,
        )
        .unwrap_err();
        assert_eq!(refusal.code, UNVERIFIED);
        assert_eq!(refusal.reason, reason);
        fixture.assert_refused(&before);
    }
}

#[test]
fn ct_ps3_01_refuses_failed_arm_or_missing_watch_coverage() {
    for arm_fails in [true, false] {
        let fixture = Fixture::new();
        let before = fixture.state();
        let mut watch = TestWatch { arm_fails, ..TestWatch::default() };
        let report = Rc::clone(&watch.report);
        let refusal = stage(
            &fixture.request,
            &mut watch,
            &mut At(|barrier| {
                assert!(!arm_fails, "a snapshot was taken without a watch");
                if barrier == Barrier::BeforeRelease {
                    report.borrow_mut().armed = false;
                }
            }),
            &mut accept_model,
        )
        .unwrap_err();
        assert_eq!(refusal.code, UNVERIFIED);
        assert_eq!(refusal.reason, if arm_fails { "watch-error, watch-not-armed" } else { "watch-not-armed" });
        fixture.assert_refused(&before);
    }
}

#[test]
fn ct_ps3_01_refuses_a_source_file_open_for_writing_on_windows() {
    if !cfg!(windows) {
        return;
    }
    let fixture = Fixture::new();
    let before = fixture.state();
    let writer = File::options().write(true).open(fixture.source(DB)).unwrap();
    let mut watch = TestWatch::default();
    let refusal = stage(&fixture.request, &mut watch, &mut (), &mut |_, _| panic!("model check ran")).unwrap_err();
    assert_eq!(refusal.code, BUSY);
    assert_eq!(watch.drains, 1);
    drop(writer);
    fixture.assert_refused(&before);
}

#[test]
fn ct_ps3_01_rejects_an_inner_staging_path_or_a_missing_database() {
    let mut fixture = Fixture::new();
    fs::create_dir(fixture.source("sub")).unwrap();
    fixture.request.staging = fixture.source("sub/../stage");
    let before = fixture.state();
    let mut watch = TestWatch::default();
    let refusal = stage(&fixture.request, &mut watch, &mut (), &mut accept_model).unwrap_err();
    assert_eq!(refusal.code, UNVERIFIED);
    assert!(watch.folder.is_none());
    fixture.assert_refused(&before);

    fs::remove_file(fixture.source(DB)).unwrap();
    let before = fixture.state();
    let refusal = stage(&fixture.request, &mut watch, &mut (), &mut accept_model).unwrap_err();
    assert_eq!(refusal.code, "PS1:input.persistence_format");
    fixture.assert_refused(&before);
}

#[test]
fn ct_ps3_01_rejects_a_staged_byte_change_and_duplicate_logs() {
    let mut fixture = Fixture::new();
    let before = fixture.state();
    let refusal = stage(
        &fixture.request,
        &mut TestWatch::default(),
        &mut At(|barrier| {
            if barrier == Barrier::AfterCopy {
                fs::write(fixture.request.staging.join("copy.sqlite3"), b"altered staged bytes").unwrap();
            }
        }),
        &mut |_, _| panic!("model check ran"),
    )
    .unwrap_err();
    assert_eq!(refusal.code, UNVERIFIED);
    assert!(refusal.reason.contains("copy digest differs"));
    fixture.assert_refused(&before);

    let log = fixture.root.join("duplicate.log");
    fs::write(&log, b"log").unwrap();
    fixture.request.logs = vec![log.clone(), log];
    let refusal = stage(&fixture.request, &mut TestWatch::default(), &mut (), &mut accept_model).unwrap_err();
    assert_eq!(refusal.code, UNVERIFIED);
    assert!(refusal.reason.contains("duplicate file names"));
    fixture.assert_refused(&before);
}

/// Holds `copy` for `time` as a scanner does on Windows; elsewhere nobody may read it meanwhile, which root may.
fn hold(copy: &Path, time: Duration) -> std::thread::JoinHandle<()> {
    #[cfg(windows)]
    let held = {
        use std::os::windows::fs::OpenOptionsExt;
        fs::OpenOptions::new().read(true).share_mode(0).open(copy).unwrap()
    };
    #[cfg(unix)]
    let (held, copy) = {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(copy, fs::Permissions::from_mode(0)).unwrap();
        (fs::Permissions::from_mode(0o600), copy.to_owned())
    };
    std::thread::spawn(move || {
        std::thread::sleep(time);
        #[cfg(windows)]
        drop(held);
        // The stage may have given up and removed it.
        #[cfg(unix)]
        let _ = fs::set_permissions(copy, held);
    })
}

/// A scanner that holds the temporary copy for a moment costs that moment. One that does not let go is told as what stood
/// in the way of the copy, and not as a fault of the source.
#[test]
fn a_staged_copy_that_another_program_holds_is_tried_again() {
    struct Held {
        copy: PathBuf,
        time: Duration,
        holds: Option<std::thread::JoinHandle<()>>,
        told: Vec<io::ErrorKind>,
    }
    impl Hooks for Held {
        fn at(&mut self, barrier: Barrier) {
            if barrier == Barrier::AfterCopy {
                self.holds = Some(hold(&self.copy, self.time));
            }
        }
        fn unstaged(&mut self, error: &io::Error) {
            self.told.push(c600_platform::fault::kind(error));
        }
    }
    let fixture = Fixture::new();
    let before = fixture.state();
    let held = |time| {
        let copy = fixture.request.staging.join("copy.sqlite3");
        let mut held = Held { copy, time: Duration::from_millis(time), holds: None, told: Vec::new() };
        let staged = stage(&fixture.request, &mut TestWatch::default(), &mut held, &mut accept_model);
        held.holds.unwrap().join().unwrap();
        (staged, held.told)
    };
    let (staged, told) = held(300);
    assert_eq!((staged.unwrap().database_bytes, told), (DB_BYTES.to_vec(), vec![]));
    fs::remove_dir_all(&fixture.request.staging).unwrap();

    let (staged, told) = held(6000);
    if let Err(refusal) = staged {
        assert_eq!(refusal.code, UNVERIFIED);
        assert_eq!(told, [if cfg!(windows) { io::ErrorKind::ResourceBusy } else { io::ErrorKind::PermissionDenied }]);
        // Windows removes no file that is held.
        assert_eq!(refusal.reason.contains("Staging cleanup failed"), cfg!(windows));
        assert_eq!(fixture.state(), before);
    } else {
        assert!(cfg!(unix), "only root reads it");
    }
}

fn prepare_nonregular_entry(fixture: &Fixture, name: &str) -> PathBuf {
    let path = fixture.source(name);
    if matches!(name, DB | LOCK) {
        fs::remove_file(&path).unwrap();
    } else if name == "sub/extra" {
        fs::create_dir(path.parent().unwrap()).unwrap();
    }
    path
}

fn assert_nonregular_entry_refused(fixture: &Fixture, name: &str) {
    let before = fixture.state();
    let refusal =
        stage(&fixture.request, &mut TestWatch::default(), &mut (), &mut |_, _| panic!("model check ran")).unwrap_err();
    let expected = match name {
        DB => FORMAT,
        LOCK => BUSY,
        _ => UNVERIFIED,
    };
    assert_eq!(refusal.code, expected, "{name}");
    fixture.assert_refused(&before);
}

#[cfg(any(unix, windows))]
fn make_file_link(target: &Path, link: &Path) -> bool {
    #[cfg(unix)]
    let result = std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    let result = std::os::windows::fs::symlink_file(target, link);
    if cfg!(windows) && result.as_ref().err().and_then(io::Error::raw_os_error) == Some(1314) {
        eprintln!("Skipping link case because this Windows process lacks symlink privilege (1314).");
        return false;
    }
    result.unwrap();
    true
}

#[cfg(any(unix, windows))]
#[test]
fn i1_refuses_links_at_the_database_wal_lock_and_nested_entry() {
    for name in [DB, WAL, LOCK, "sub/extra"] {
        let fixture = Fixture::new();
        let target = fixture.root.join("target");
        fs::write(&target, b"synthetic target").unwrap();
        let path = prepare_nonregular_entry(&fixture, name);
        if !make_file_link(&target, &path) {
            return;
        }
        assert_nonregular_entry_refused(&fixture, name);
    }
}

#[cfg(unix)]
#[test]
fn i1_refuses_special_files_at_the_database_wal_lock_and_nested_entry() {
    for name in [DB, WAL, LOCK, "sub/extra"] {
        let fixture = Fixture::new();
        let path = prepare_nonregular_entry(&fixture, name);
        let _socket = std::os::unix::net::UnixListener::bind(&path).unwrap();
        assert_nonregular_entry_refused(&fixture, name);
    }
}

#[test]
fn i1_snapshot_allows_4096_entries_and_refuses_one_more() {
    let fixture = Fixture::new();
    for index in 0..4093 {
        File::create_new(fixture.source(&format!("entry-{index}"))).unwrap();
    }
    stage(&fixture.request, &mut TestWatch::default(), &mut (), &mut accept_model).unwrap();
    fs::remove_file(fixture.request.staging.join("copy.sqlite3")).unwrap();
    fs::remove_dir(&fixture.request.staging).unwrap();

    File::create_new(fixture.source("one-too-many")).unwrap();
    let refusal =
        stage(&fixture.request, &mut TestWatch::default(), &mut (), &mut |_, _| panic!("model check ran")).unwrap_err();
    assert_eq!(refusal.code, UNVERIFIED);
    assert!(refusal.reason.contains("entry or depth limit"));
    assert!(!fixture.request.staging.exists());
}

#[test]
fn i1_snapshot_allows_depth_sixteen_and_refuses_one_more() {
    let fixture = Fixture::new();
    let mut parent = fixture.request.folder.clone();
    for _ in 0..16 {
        parent.push("d");
        fs::create_dir(&parent).unwrap();
    }
    stage(&fixture.request, &mut TestWatch::default(), &mut (), &mut accept_model).unwrap();
    fs::remove_file(fixture.request.staging.join("copy.sqlite3")).unwrap();
    fs::remove_dir(&fixture.request.staging).unwrap();

    File::create_new(parent.join("too-deep")).unwrap();
    let refusal =
        stage(&fixture.request, &mut TestWatch::default(), &mut (), &mut |_, _| panic!("model check ran")).unwrap_err();
    assert_eq!(refusal.code, UNVERIFIED);
    assert!(refusal.reason.contains("entry or depth limit"));
    assert!(!fixture.request.staging.exists());
}

#[test]
fn i1_existing_staging_is_refused_and_preserved() {
    let fixture = Fixture::new();
    fs::create_dir(&fixture.request.staging).unwrap();
    let sentinel = fixture.request.staging.join("keep");
    fs::write(&sentinel, b"another staging attempt owns this file").unwrap();
    let before = fixture.state();
    let mut watch = TestWatch::default();
    let refusal = stage(&fixture.request, &mut watch, &mut (), &mut |_, _| panic!("model check ran")).unwrap_err();
    assert_eq!(refusal.code, UNVERIFIED);
    assert_eq!(refusal.reason, "A new staging folder could not be created.");
    assert!(watch.folder.is_none());
    assert_eq!(fs::read(sentinel).unwrap(), b"another staging attempt owns this file");
    assert_eq!(fixture.state(), before);
}

#[test]
fn i1_missing_staging_parent_is_refused() {
    let mut fixture = Fixture::new();
    let parent = fixture.root.join("missing");
    fixture.request.staging = parent.join("stage");
    let before = fixture.state();
    let mut watch = TestWatch::default();
    let refusal = stage(&fixture.request, &mut watch, &mut (), &mut |_, _| panic!("model check ran")).unwrap_err();
    assert_eq!(refusal.code, UNVERIFIED);
    assert_eq!(refusal.reason, "The staging parent could not be opened.");
    assert!(watch.folder.is_none());
    assert!(!parent.exists());
    fixture.assert_refused(&before);
}

#[test]
fn i1_staged_wal_digest_mismatch_is_refused() {
    let fixture = Fixture::new();
    fs::write(fixture.source(WAL), WAL_BYTES).unwrap();
    let before = fixture.state();
    let refusal = stage(
        &fixture.request,
        &mut TestWatch::default(),
        &mut At(|barrier| {
            if barrier == Barrier::AfterCopy {
                fs::write(fixture.request.staging.join("copy.sqlite3-wal"), b"altered staged WAL bytes").unwrap();
            }
        }),
        &mut |_, _| panic!("model check ran"),
    )
    .unwrap_err();
    assert_eq!(refusal.code, UNVERIFIED);
    assert!(refusal.reason.contains("copy digest differs"));
    fixture.assert_refused(&before);
}

#[test]
fn i1_missing_invalid_and_directory_log_paths_are_refused() {
    let mut fixture = Fixture::new();
    let directory = fixture.root.join("logs-folder");
    fs::create_dir(&directory).unwrap();
    let before = fixture.state();
    for (log, reason) in [
        (fixture.root.join("absent.log"), "A selected log is not a regular file with a usable name."),
        (PathBuf::new(), "A selected log has no file name."),
        (directory, "A selected log is not a regular file with a usable name."),
    ] {
        fixture.request.logs = vec![log];
        let refusal =
            stage(&fixture.request, &mut TestWatch::default(), &mut (), &mut |_, _| panic!("model check ran"))
                .unwrap_err();
        assert_eq!(refusal.code, UNVERIFIED);
        assert_eq!(refusal.reason, reason);
        fixture.assert_refused(&before);
    }
}

fn assert_open_refused_after_snapshot(fixture: &Fixture, change: impl FnOnce()) {
    let mut change = Some(change);
    let staging = fixture.request.staging.clone();
    let mut watch = TestWatch {
        on_drain: Some(Box::new(move || {
            assert!(staging.is_dir());
            assert!(!staging.join("copy.sqlite3").exists());
        })),
        ..TestWatch::default()
    };
    let refusal = stage(
        &fixture.request,
        &mut watch,
        &mut At(|barrier| {
            assert_eq!(barrier, Barrier::AfterFirstSnapshot);
            change.take().unwrap()();
        }),
        &mut |_, _| panic!("model check ran"),
    )
    .unwrap_err();
    assert!(change.is_none(), "the change ran after the snapshot");
    assert_eq!(refusal.code, UNVERIFIED);
    assert!(refusal.reason.contains("opened source file does not match"));
    assert_eq!(watch.drains, 1);
    assert!(!fixture.request.staging.exists());
}

#[test]
fn i1_refuses_last_write_changes_after_the_first_snapshot() {
    for name in [DB, LOCK] {
        let fixture = Fixture::new();
        assert_open_refused_after_snapshot(&fixture, || {
            File::options()
                .write(true)
                .open(fixture.source(name))
                .unwrap()
                .set_modified(UNIX_EPOCH + Duration::from_secs(1_600_000_000))
                .unwrap();
        });
    }
}

#[cfg(windows)]
#[test]
fn s1_refuses_creation_time_changes_after_the_first_snapshot() {
    use std::fs::FileTimes;
    use std::os::windows::fs::FileTimesExt;

    for name in [DB, LOCK] {
        let fixture = Fixture::new();
        let path = fixture.source(name);
        let before = entry_metadata(&path).unwrap();
        assert_open_refused_after_snapshot(&fixture, || {
            File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_times(FileTimes::new().set_created(UNIX_EPOCH + Duration::from_secs(1_600_000_000)))
                .unwrap();
            let mut after = entry_metadata(&path).unwrap();
            assert_ne!(after.created, before.created);
            after.created = before.created;
            assert_eq!(after, before);
        });
    }
}

#[test]
fn i1_refuses_same_size_replacements_after_the_first_snapshot() {
    for (name, bytes) in [(DB, DB_BYTES), (WAL, WAL_BYTES), (LOCK, b"0"), ("sub/extra", b"extra")] {
        let fixture = Fixture::new();
        let path = fixture.source(name);
        if name == "sub/extra" {
            fs::create_dir(path.parent().unwrap()).unwrap();
        }
        if matches!(name, WAL | "sub/extra") {
            fs::write(&path, bytes).unwrap();
        }
        let replacement = fixture.root.join("replacement");
        fs::write(&replacement, vec![b'x'; bytes.len()]).unwrap();
        let modified = if cfg!(unix) {
            fs::metadata(&path).unwrap().modified().unwrap()
        } else {
            UNIX_EPOCH + Duration::from_secs(1_600_000_000)
        };
        File::options().write(true).open(&replacement).unwrap().set_modified(modified).unwrap();
        assert_open_refused_after_snapshot(&fixture, || {
            fs::rename(&path, fixture.root.join("original")).unwrap();
            fs::rename(&replacement, &path).unwrap();
        });
    }
}

#[cfg(any(unix, windows))]
#[test]
fn i1_refuses_link_swaps_after_the_first_snapshot() {
    for name in [DB, LOCK] {
        let fixture = Fixture::new();
        let backup = fixture.root.join("original");
        let link = fixture.root.join("link");
        if !make_file_link(&backup, &link) {
            return;
        }
        assert_open_refused_after_snapshot(&fixture, || {
            let path = fixture.source(name);
            fs::rename(&path, &backup).unwrap();
            fs::rename(&link, &path).unwrap();
        });
    }
}

#[cfg(any(unix, windows))]
#[test]
fn x6_refuses_non_utf8_source_entries_and_selected_logs_at_staging() {
    #[cfg(unix)]
    let name = {
        use std::os::unix::ffi::OsStringExt;
        std::ffi::OsString::from_vec(vec![b'x', 0xff])
    };
    #[cfg(windows)]
    let name = {
        use std::os::windows::ffi::OsStringExt;
        std::ffi::OsString::from_wide(&[b'x' as u16, 0xd800])
    };
    assert!(name.to_str().is_none());

    let mut fixture = Fixture::new();
    let entry = fixture.request.folder.join(&name);
    fs::write(&entry, b"source with non-UTF-8 name").unwrap();
    let before = fixture.state();
    let refusal =
        stage(&fixture.request, &mut TestWatch::default(), &mut (), &mut |_, _| panic!("model check ran")).unwrap_err();
    assert_eq!(refusal.code, UNVERIFIED);
    assert_eq!(refusal.reason, "A source entry name is not valid UTF-8.");
    fixture.assert_refused(&before);

    let log = fixture.root.join(name);
    fs::rename(entry, &log).unwrap();
    fixture.request.logs = vec![log];
    let before = fixture.state();
    let refusal =
        stage(&fixture.request, &mut TestWatch::default(), &mut (), &mut |_, _| panic!("model check ran")).unwrap_err();
    assert_eq!(refusal.code, UNVERIFIED);
    assert_eq!(refusal.reason, "A selected log basename is not valid UTF-8.");
    fixture.assert_refused(&before);
}
