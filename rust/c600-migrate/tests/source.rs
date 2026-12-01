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

fn accept_model(_: &[u8], _: Option<&[u8]>) -> Result<(), Refusal> {
    Ok(())
}

fn assert_lock_held(path: &Path) {
    let other = open_legacy_lock(path).unwrap();
    assert!(matches!(other.try_lock(), Err(TryLockError::WouldBlock)));
}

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
    let staged = stage(
        &fixture.request,
        &mut watch,
        &mut At(|barrier| {
            assert!(report.borrow().armed);
            barriers.push(barrier);
            if barrier == Barrier::AfterLock && cfg!(windows) {
                let error = File::options().write(true).open(fixture.source(DB)).unwrap_err();
                assert_eq!(error.raw_os_error(), Some(32));
            }
        }),
        &mut |database, wal| {
            assert_lock_held(&lock_path);
            assert_eq!(database, DB_BYTES);
            assert_eq!(wal, Some(WAL_BYTES));
            Ok(())
        },
    )
    .unwrap();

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
    let names = [LOCK, DB, SHM, WAL, "sub/extra"];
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
            if barrier == Barrier::AfterFirstSnapshot {
                let path = fixture.source(DB);
                File::options()
                    .write(true)
                    .open(&path)
                    .unwrap()
                    .set_modified(UNIX_EPOCH + Duration::from_secs(1_600_000_000))
                    .unwrap();
                expected.get_mut(Path::new(DB)).unwrap().0 = entry_metadata(&path).unwrap();
                report.borrow_mut().events.push("session.sqlite3 modified".into());
            }
        }),
        &mut accept_model,
    )
    .unwrap_err();
    assert_eq!(refusal.code, UNVERIFIED);
    assert!(refusal.reason.starts_with("event, snapshot-diff"));
    assert!(refusal.reason.contains("session.sqlite3:written"));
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
