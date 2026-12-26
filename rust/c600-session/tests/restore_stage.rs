//! In event order
//! - A checked backup must never enter a reused builder or expose intermediate files to another opener.
//! - A failed read or stop must never leave an owned partial solve. A foreign entry must never be deleted.
//! - A failed decision must never rename. A winning decision must never publish twice or replace another solve.
//! - A lost rename reply or failed parent sync must never invite a retry.
//! - After a hard exit a new opener must never confuse an unfinished, refused, uncertain or published folder.

mod common;

use c600_command::{code, draft_args, CommandLayer, HeadlessFrames, Secret, Shell, Status, Table};
use c600_kernel::{
    json::{object, Value},
    ProtectedSet,
};
use c600_session::{
    admission,
    command_store::SessionDisk,
    disk::FsDisk,
    fresh::{restore_state, watch, RestoreState, Step},
    persist::backup::{Backup, BackupDisk, Fs},
    Fresh, JournalStore, NotOpen,
};
use std::{
    cell::Cell,
    fs, io,
    path::{Path, PathBuf},
    process::{self, Command},
    rc::Rc,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};

struct Root(PathBuf);
impl Drop for Root {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
impl Root {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "restore-{}-{}",
            process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        let root = Self(path);
        let source = root.0.join("source");
        let k = common::kernel();
        let store = JournalStore::create(Box::new(FsDisk::new(&source).unwrap())).unwrap();
        let key = || Secret::fixed([8; 32]);
        let mut layer = CommandLayer::new(
            k.clone(),
            Table::h08().with_drafts(),
            key(),
            store,
            "one",
            k.solved(),
            ProtectedSet::none(),
        );
        let mut shell = Shell::new(key(), "first");
        let word = Value::Array(vec![object([
            ("kind", Value::String("word".into())),
            ("moves", Value::Array(vec![Value::Int(1)])),
        ])]);
        let Status::Running(id) = shell.invoke(&mut layer, "operation.preview", draft_args(&word)).unwrap().status
        else {
            panic!()
        };
        layer.run_jobs();
        HeadlessFrames::new().present(&mut shell, &mut layer, id).unwrap();
        let args = object([("preview", Value::Int(id as i64))]);
        assert!(matches!(shell.invoke(&mut layer, "operation.execute", args).unwrap().status, Status::Committed(_)));
        Backup::new(&k, None, &Fs::default())
            .chunks(1)
            .write(&layer.store().history_reader(), &source, &root.zip(), &mut |_| {}, &run())
            .unwrap();
        root
    }
    fn zip(&self) -> PathBuf {
        self.0.join("copy.zip")
    }
    fn place(&self) -> PathBuf {
        self.0.join("restored")
    }
    fn fresh(&self) -> Fresh {
        Fresh::start(&self.place(), admission::SOLVE).unwrap()
    }
}
fn run() -> AtomicBool {
    AtomicBool::new(false)
}

fn private(path: &Path) {
    assert_eq!(restore_state(path).unwrap(), RestoreState::Unfinished);
    assert!(SessionDisk::existing(path).is_err());
    assert!(SessionDisk::read_only(path).is_err());
    assert!(Fresh::start(&path.join("nested"), admission::SOLVE).is_err());
    assert!(Fs::default().reserve(&path.join("other.zip")).is_err());
}

#[test]
fn fresh_accepts_only_its_own_unpack() {
    let root = Root::new();
    let disk = Fs::default();
    let k = common::kernel();
    let b = Backup::new(&k, None, &disk);
    let used = root.fresh();
    used.file("extra", b"not from this backup").unwrap();
    assert!(b.stage(&root.zip(), used, &mut |_| {}, &run()).is_err());
    let fresh = root.fresh();
    let path = fresh.path();
    private(&path);
    assert!(b.unpack(&root.zip(), &path, &mut |_| {}, &run()).is_err());
    let mut seen = 0;
    let staged = b
        .stage(
            &root.zip(),
            fresh,
            &mut |_| {
                private(&path);
                seen += 1;
            },
            &run(),
        )
        .unwrap();
    assert!(seen > 4);
    assert_eq!(staged.manifest(), &b.verify(&root.zip(), &mut |_| {}, &run()).unwrap());
    private(&path);
    let history = staged.view().inspect().unwrap();
    assert_eq!(history.transactions.len(), 1);
    let replay = |disk: SessionDisk| {
        let pending = disk.prepare();
        let store = JournalStore::open_pending(pending.clone()).unwrap();
        let layer = CommandLayer::open(k.clone(), Table::h08().with_drafts(), Secret::fixed([9; 32]), store).unwrap();
        assert_eq!(layer.recovery(), None);
        (layer.position(), pending)
    };
    let (mut checked, pending) = replay(staged.view());
    drop(pending);
    assert_eq!(fs::read(path.join("journal")).unwrap(), fs::read(root.0.join("source/journal")).unwrap());
    let mut calls = 0;
    let built = staged
        .publish(|| {
            calls += 1;
            true
        })
        .unwrap();
    assert_eq!(calls, 1);
    assert!(!path.exists());
    assert_eq!(restore_state(&root.place()).unwrap(), RestoreState::Published);
    let locked = built.open().unwrap();
    assert_eq!(locked.inspect().unwrap(), history);
    assert!(SessionDisk::existing(&root.place()).is_err());
    let (opened, pending) = replay(locked);
    // Each opening chooses its own epoch. Only the locked opening commits one.
    checked.revision.epoch = opened.revision.epoch;
    assert_eq!(opened, checked);
    pending.accept(opened.revision.epoch).unwrap();
    assert!(matches!(built.open(), Err(NotOpen::Published(_))));
}

#[test]
fn raw_unpack_also_excludes_other_openers() {
    let root = Root::new();
    let path = root.place();
    fs::create_dir(&path).unwrap();
    let b = Fs::default();
    Backup::new(&common::kernel(), None, &b).unpack(&root.zip(), &path, &mut |_| private(&path), &run()).unwrap();
    assert!(SessionDisk::existing(&path).is_ok());
}

#[test]
fn partial_and_foreign_entries() {
    let root = Root::new();
    let disk = Fs::default();
    let k = common::kernel();
    let b = Backup::new(&k, None, &disk);
    for foreign in [false, true] {
        let fresh = root.fresh();
        let path = fresh.path();
        let stop = run();
        let failed = b
            .stage(
                &root.zip(),
                fresh,
                &mut |_| {
                    if path.join("journal").exists() {
                        if foreign {
                            fs::write(path.join("other"), b"mine").unwrap();
                        }
                        stop.store(true, Ordering::Release);
                    }
                },
                &stop,
            )
            .err()
            .unwrap();
        assert_eq!(failed.code, code::BY_USER);
        if foreign {
            assert_eq!(fs::read(path.join("other")).unwrap(), b"mine");
            private(&path);
        } else {
            assert!(!path.exists());
        }
    }
    let fresh = root.fresh();
    let path = fresh.path();
    let staged = b.stage(&root.zip(), fresh, &mut |_| {}, &run()).unwrap();
    fs::write(path.join("objects/foreign"), b"new").unwrap();
    assert!(matches!(staged.publish(|| panic!()), Err(NotOpen::Refused(_))));
    assert_eq!(fs::read(path.join("objects/foreign")).unwrap(), b"new");
    let fresh = root.fresh();
    let path = fresh.path();
    let mut bytes = fs::read(root.zip()).unwrap();
    bytes.pop();
    fs::write(root.zip(), bytes).unwrap();
    assert!(b.stage(&root.zip(), fresh, &mut |_| {}, &run()).is_err());
    assert!(!path.exists());
}

#[test]
fn publish_once_or_leave_the_winner() {
    let root = Root::new();
    let disk = Fs::default();
    let k = common::kernel();
    let b = Backup::new(&k, None, &disk);
    let stage = || b.stage(&root.zip(), root.fresh(), &mut |_| {}, &run()).unwrap();
    assert!(matches!(stage().publish(|| false), Err(NotOpen::Refused(_))));
    assert_eq!(restore_state(&root.place()).unwrap(), RestoreState::Refused);
    let first = stage();
    let second = stage();
    first.publish(|| true).unwrap();
    fs::write(root.place().join("other"), b"kept").unwrap();
    assert!(matches!(second.publish(|| true), Err(NotOpen::Refused(_))));
    assert_eq!(fs::read(root.place().join("other")).unwrap(), b"kept");
}

#[test]
fn lost_rename_and_barrier() {
    for lost in [true, false] {
        let root = Root::new();
        let fresh = root.fresh();
        let path = fresh.path();
        let staged = Backup::new(&common::kernel(), None, &Fs::default())
            .stage(&root.zip(), fresh, &mut |_| {}, &run())
            .unwrap();
        let parent = root.0.clone();
        watch(Some(Box::new(move |step, at| {
            if lost && step == Step::Publish {
                fs::rename(&path, at)?;
                return Err(io::ErrorKind::Other.into());
            }
            if !lost && step == Step::Barrier && at == parent {
                return Err(io::ErrorKind::Other.into());
            }
            Ok(())
        })));
        let result = staged.publish(|| true);
        watch(None);
        if lost {
            assert!(matches!(result, Err(NotOpen::Uncertain(_))));
        } else {
            assert!(matches!(result, Err(NotOpen::Published(_))));
        }
        assert_eq!(restore_state(&root.place()).unwrap(), RestoreState::Uncertain);
        assert!(root.place().join("journal").is_file());
        assert!(Fresh::start(&root.place(), admission::SOLVE).is_err());
    }
}

// The parent starts a fresh process per boundary. Exit without running destructors.
#[test]
fn restore_child() {
    let Some(name) = std::env::var_os("C600_RESTORE_CHILD") else { return };
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let limit: usize = std::env::var("C600_RESTORE_LIMIT").unwrap().parse().unwrap();
    let k = common::kernel();
    let count = Rc::new(Cell::new(0));
    let steps = count.clone();
    watch(Some(Box::new(move |_, _| {
        if steps.get() == limit {
            process::exit(77);
        }
        steps.set(steps.get() + 1);
        Ok(())
    })));
    let fresh = Fresh::start(&path.join("final"), admission::SOLVE).unwrap();
    Backup::new(&k, None, &Fs::default())
        .stage(&path.join("../copy.zip"), fresh, &mut |_| {}, &run())
        .unwrap()
        .publish(|| true)
        .unwrap();
    process::exit(78);
}

#[test]
fn restart_at_each_boundary() {
    let root = Root::new();
    let mut seen = [false; 4];
    for limit in 0..100 {
        let path = root.0.join(limit.to_string());
        fs::create_dir(&path).unwrap();
        let result = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "restore_child"])
            .env("C600_RESTORE_CHILD", path.strip_prefix(env!("CARGO_TARGET_TMPDIR")).unwrap())
            .env("C600_RESTORE_LIMIT", limit.to_string())
            .output()
            .unwrap();
        assert!(matches!(result.status.code(), Some(77 | 78)), "{limit} {:?}", result.status);
        let final_path = path.join("final");
        let state = restore_state(&final_path).unwrap();
        match state {
            RestoreState::Refused => {
                seen[0] = true;
                assert!(!final_path.join("journal").exists());
            }
            RestoreState::Unfinished => panic!(),
            RestoreState::Uncertain | RestoreState::Published => {
                seen[if state == RestoreState::Published { 3 } else { 2 }] = true;
                assert_eq!(
                    fs::read(final_path.join("journal")).unwrap(),
                    fs::read(root.0.join("source/journal")).unwrap()
                );
            }
        }
        for entry in fs::read_dir(&path).unwrap() {
            let entry = entry.unwrap().path();
            if entry != final_path {
                private(&entry);
                seen[1] = true;
            }
        }
        if result.status.code() == Some(78) {
            assert_eq!(state, RestoreState::Published);
            assert!(SessionDisk::existing(&final_path).is_ok());
            assert_eq!(seen, [true; 4]);
            return;
        }
    }
    panic!("no completion");
}
