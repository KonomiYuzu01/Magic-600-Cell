//! What the command-line tool and the product's host share ([`c600_migrate::import`]).

use std::cell::Cell;
use std::fs;
use std::io;
use std::path::Path;

use c600_kernel::Kernel;
use c600_migrate::import::{
    build_package, generation_id, imported_protection, model_check, origin, unlike, StagingFolder, Unlike,
};
use c600_migrate::package::{Options, Replay};
use c600_migrate::publish::publish;
use c600_migrate::replay::KernelReplay;
use c600_migrate::report::Report;
use c600_migrate::source::{stage, Barrier, Hooks, SourceRequest, Staged};
use c600_platform::legacy::{DirectoryWatch, WatchReport};
use c600_session::disk::MemDisk;
use c600_session::persist::codes::FORMAT;
use c600_session::persist::migrate::Publisher;
use c600_session::persist::Refusal;

const FRESH: &[u8] = include_bytes!("../fixtures/legacy/fresh.bin");
const LINEAR: &[u8] = include_bytes!("../fixtures/legacy/linear.bin");
const PREFERENCES: &[u8] = include_bytes!("../fixtures/legacy/preferences.bin");
const OTHER_MODEL: &[u8] = include_bytes!("../fixtures/legacy/model-mismatch.bin");

/// A sound database without 0.4's table `meta`: another program's.
fn other_program() -> Vec<u8> {
    let mut bytes = include_bytes!("../fixtures/sqlite/plain/main.bin").to_vec();
    for at in 0..bytes.len() - 4 {
        if &bytes[at..at + 4] == b"meta" {
            bytes[at..at + 4].copy_from_slice(b"zeta");
        }
    }
    bytes
}

fn replay() -> KernelReplay {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    KernelReplay::new(Kernel::load(&assets).unwrap())
}

#[test]
fn a_refused_database_is_told_apart() {
    let model = replay();
    let is = |bytes: &[u8]| {
        assert_eq!(model_check(bytes, None, model.model_id()).unwrap_err().code, FORMAT);
        unlike(bytes, None)
    };
    assert_eq!(is(OTHER_MODEL), Unlike::Model);
    assert_eq!(is(&other_program()), Unlike::Foreign);
    assert_eq!(is(b"no database"), Unlike::Foreign);
    assert_eq!(is(b""), Unlike::Foreign);
    assert_eq!(is(&FRESH[..FRESH.len() / 2]), Unlike::Damaged);
    model_check(FRESH, None, model.model_id()).unwrap();
}

/// The bytes as a stage leaves them.
fn staged(folder: &StagingFolder, database: &[u8]) -> Staged {
    fs::create_dir(&folder.0).unwrap();
    let path = folder.0.join("copy.sqlite3");
    fs::write(&path, database).unwrap();
    Staged { staging: folder.0.clone(), database: path, wal: None, source_files: vec![], logs: vec![] }
}

fn folder(name: &str) -> StagingFolder {
    StagingFolder(Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("import-{name}-{}", std::process::id())))
}

#[test]
fn a_publication_names_its_package_its_source_and_its_protection() {
    let model = replay();
    for (name, database, events, turns) in [("linear", LINEAR, 2, 61), ("preferences", PREFERENCES, 0, 0)] {
        let folder = folder(name);
        let mut report = Report::new(Options { raw_copy: true, include_logs: false });
        let created = "2026-12-31T00:00:00.000000001Z";
        let built = build_package(&staged(&folder, database), &model, created, &mut report).unwrap();
        let sha256 = c600_digest::sha256_hex(&built.bytes);
        let id = generation_id(created, &sha256);
        assert_eq!(id, format!("import-20261231T000000000000001Z-{}", &sha256[..12]));

        let mut publisher = Publisher::new(MemDisk::new());
        assert_eq!(origin(&mut publisher).unwrap(), None);
        publish(&mut publisher, &id, &built.bytes, &model).unwrap();
        let from = origin(&mut publisher).unwrap().unwrap();
        assert_eq!((&from.generation, &from.package_sha256), (&id, &sha256));
        assert_eq!(from.source_sha256, c600_digest::sha256_hex(database));
        assert_eq!(from.head, c600_digest::sha256_hex(&built.head_labels));

        let kernel = Kernel::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")).unwrap();
        let head = publisher.imported_head(&kernel, &|_| Ok(built.head_labels.clone())).unwrap().unwrap();
        assert_eq!(head.state.digest(), from.head);
        let orbits = imported_protection(&mut publisher, &head).unwrap();
        assert_eq!(orbits, if name == "linear" { vec![] } else { vec![0, 34] });
        assert_eq!(built.protected, orbits);
        assert_eq!((built.head_events, built.head_turns), (events, turns));
        assert!(!built.unmapped.is_empty());
        let at = folder.0.clone();
        drop(folder);
        assert!(!at.exists());
    }
}

#[test]
fn a_replay_ends_at_the_event_at_which_its_caller_says_so() {
    let model = replay();
    let events: [&[i32]; 3] = [&[1], &[2], &[3]];
    let asked = Cell::new(0);
    let stopped = Refusal::new("test:stopped");
    let end = model.replay_while(None, &events, &mut |done| {
        assert_eq!(done, asked.replace(done + 1));
        if done == 2 {
            Err(stopped.clone())
        } else {
            Ok(())
        }
    });
    assert_eq!(end.err(), Some(stopped));
    let whole = model.replay_while(None, &events, &mut |_| Ok(())).unwrap();
    assert_eq!(whole.labels, model.replay(&events).unwrap().labels);
}

struct Quiet;
impl DirectoryWatch for Quiet {
    fn arm(&mut self, _: &Path) -> io::Result<()> {
        Ok(())
    }
    fn stop_and_drain(&mut self) -> WatchReport {
        WatchReport { armed: true, ..WatchReport::default() }
    }
}

/// Puts a file where the staged copy goes, so that writing the copy fails.
struct Taken<'a>(&'a Path, Vec<io::ErrorKind>);
impl Hooks for Taken<'_> {
    fn at(&mut self, barrier: Barrier) {
        if barrier == Barrier::AfterLock {
            fs::write(self.0.join("copy.sqlite3"), b"").unwrap();
        }
    }
    fn unstaged(&mut self, error: &io::Error) {
        self.1.push(error.kind());
    }
}

#[test]
fn a_staged_copy_that_is_not_written_tells_the_systems_reason() {
    let root = folder("unstaged");
    let source = root.0.join("source");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("session.sqlite3"), FRESH).unwrap();
    fs::write(source.join("engine.lock"), b"").unwrap();
    let request = SourceRequest { folder: source, staging: root.0.join("staging"), logs: vec![] };
    let mut hooks = Taken(&request.staging, vec![]);
    stage(&request, &mut Quiet, &mut hooks, &mut |_, _| panic!("no copy, no check")).unwrap_err();
    assert_eq!(hooks.1, [io::ErrorKind::AlreadyExists]);
    assert!(!request.staging.exists());
}
