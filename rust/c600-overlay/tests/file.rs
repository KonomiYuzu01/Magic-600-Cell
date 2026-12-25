//! The overlay file on the disk: writes behind a preview, the kept version, safe mode, crash recovery over every
//! write step, per-folder locking, and a start that nothing stops.

mod common;

use std::collections::BTreeMap;
use std::io;
use std::path::Path;
use std::sync::{Arc, Barrier};

use c600_overlay::{Found, Overlay, Reason, Store, WriteStep, FILE, LAST, LOCK};
use common::{folder, FULL};

fn full() -> Overlay {
    Overlay::parse(FULL.as_bytes()).unwrap()
}

/// Every file of `folder` with its bytes; a folder's bytes are empty.
fn files(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    let entries = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap());
    entries
        .map(|entry| (entry.file_name().into_string().unwrap(), std::fs::read(entry.path()).unwrap_or_default()))
        .collect()
}

#[test]
fn a_preview_writes_nothing_and_a_commit_writes_the_overlay_and_keeps_the_one_before() {
    let folder = folder("write").join("not there yet");
    let mut store = Store::open(&folder, false);
    assert_eq!((store.found(), store.found().line()), (&Found::None, None));
    let first = store.prepare(full()).unwrap();
    assert!(!folder.exists() && store.overlay() == &Overlay::default(), "a preview takes no effect");
    store.commit(first).unwrap();
    assert_eq!(store.overlay(), &full());
    assert_eq!(
        files(&folder).keys().collect::<Vec<_>>(),
        [FILE, LAST, LOCK].map(String::from).iter().collect::<Vec<_>>()
    );
    assert_eq!(files(&folder)[FILE], full().text().into_bytes());

    // The next start uses it.
    let mut store = Store::open(&folder, false);
    assert_eq!((store.found(), store.overlay()), (&Found::Used, &full()));

    // Undo is a preview of the version before, and undoing twice is a redo.
    let back = store.undo().unwrap();
    assert_eq!((back.overlay(), store.overlay()), (&Overlay::default(), &full()));
    store.commit(back).unwrap();
    assert_eq!(Store::open(&folder, false).overlay(), &Overlay::default());
    store.commit(store.undo().unwrap()).unwrap();
    assert_eq!(Store::open(&folder, false).overlay(), &full());
    assert_eq!(
        files(&folder).keys().collect::<Vec<_>>(),
        [FILE, LAST, LOCK].map(String::from).iter().collect::<Vec<_>>(),
        "no partial or commit file is left"
    );
}

#[test]
fn a_file_that_changed_since_the_preview_is_not_overwritten() {
    let folder = folder("changed");
    let mut store = Store::open(&folder, false);
    let prepared = store.prepare(full()).unwrap();
    std::fs::write(folder.join(FILE), "another program's").unwrap();
    let refused = store.commit(prepared.clone()).unwrap_err();
    assert_eq!(refused, "overlay.json changed after this preview was made");
    assert_eq!(std::fs::read(folder.join(FILE)).unwrap(), b"another program's");
    std::fs::remove_file(folder.join(FILE)).unwrap();
    store.commit(prepared.clone()).unwrap();
    // A preview is over the overlay that it was made from, so it is used once.
    assert_eq!(store.commit(prepared).unwrap_err(), refused);
}

#[test]
fn safe_mode_attempts_no_filesystem_io_and_changes_nothing() {
    for bytes in [FULL.as_bytes(), b"damaged"] {
        let folder = folder("safe");
        std::fs::write(folder.join(FILE), bytes).unwrap();
        let before = files(&folder);
        let mut io_calls = Vec::new();
        let store = Store::open_with_io(&folder, true, &mut |op| io_calls.push(op.to_owned()));
        assert!(io_calls.is_empty(), "safe mode performed filesystem I/O: {io_calls:?}");
        assert_eq!((store.found(), store.overlay()), (&Found::SafeMode, &Overlay::default()));
        assert_eq!(store.found().line(), None);
        assert!(store.prepare(full()).is_err() && store.undo().is_err());
        assert_eq!(files(&folder), before);
    }
    // Even when no overlay file exists yet, safe mode refuses a prepared write and creates nothing.
    let empty = folder("safe-empty");
    let prepared = Store::open(&empty, false).prepare(full()).unwrap();
    let mut safe = Store::open(&empty, true);
    assert!(safe.commit(prepared).is_err(), "safe mode refuses commit even when no overlay exists yet");
    assert!(files(&empty).is_empty());

    // The start after it uses the overlay again.
    let folder = folder("safe");
    std::fs::write(folder.join(FILE), FULL).unwrap();
    Store::open(&folder, true);
    assert_eq!(Store::open(&folder, false).overlay(), &full());
}

#[test]
fn an_overlay_that_the_system_does_not_give_or_that_is_too_large_is_set_aside() {
    // A folder in the file's place cannot be read on any system.
    let folder = folder("unreadable");
    std::fs::create_dir(folder.join(FILE)).unwrap();
    let store = Store::open(&folder, false);
    let Found::SetAside { fault, name: Some(name) } = store.found() else { panic!("{:?}", store.found()) };
    assert_eq!((fault.reason, name.as_str()), (Reason::Unreadable, "overlay.set-aside-1.json"));
    assert!(folder.join(name).is_dir() && !folder.join(FILE).exists());

    let large = vec![b' '; (1 << 20) + 1];
    std::fs::write(folder.join(FILE), &large).unwrap();
    let store = Store::open(&folder, false);
    let Found::SetAside { fault, name: Some(name) } = store.found() else { panic!("{:?}", store.found()) };
    // The first name is taken, and no file is written over.
    assert_eq!((fault.reason, name.as_str()), (Reason::Damaged, "overlay.set-aside-2.json"));
    assert_eq!(std::fs::read(folder.join(name)).unwrap(), large);
}

#[test]
fn the_line_that_is_said_names_the_reason_the_place_and_the_file_but_no_folder() {
    let folder = folder("said");
    std::fs::write(folder.join(FILE), "{\"format\": \"magic600-overlay\", \"version\": 7}").unwrap();
    let mut store = Store::open(&folder, false);
    let line = store.take_notice().unwrap();
    assert_eq!(
        line,
        "Your customisations are not in use: overlay.json is newer (line 1, column 43, version: version 7; this \
         program reads up to version 1). It was kept as overlay.set-aside-1.json."
    );
    assert!(!line.contains("said") && !line.contains('\\') && !line.contains('/'));
    assert_eq!(store.take_notice(), None, "the notice is delivered once");
}

#[test]
fn damage_does_not_lose_the_kept_version() {
    let folder = folder("kept");
    let mut store = Store::open(&folder, false);
    store.commit(store.prepare(full()).unwrap()).unwrap();
    store.commit(store.prepare(Overlay::default()).unwrap()).unwrap();
    std::fs::write(folder.join(FILE), "{").unwrap();
    // After the damage the version before it is one undo away.
    let mut store = Store::open(&folder, false);
    assert_eq!(store.undo().unwrap().overlay(), &full());
    // A new write starts from no overlay, so undoing it goes back to none; the older version keeps a name of its own.
    store.commit(store.prepare(full()).unwrap()).unwrap();
    assert_eq!(store.undo().unwrap().overlay(), &Overlay::default());
    assert_eq!(files(&folder)["overlay.set-aside-2.json"], full().text().into_bytes());
    // A kept version that is damaged is refused with its place, and the overlay in force stays.
    std::fs::write(folder.join(LAST), "{\n]").unwrap();
    assert_eq!(store.undo().unwrap_err(), "overlay.last.json cannot be used: line 2, column 1, expected a field name");
    assert_eq!(store.overlay(), &full());
}

#[test]
fn a_failed_commit_does_not_overwrite_the_kept_undo_version() {
    let folder = folder("c1-05-undo-preserved");
    let mut store = Store::open(&folder, false);
    let a = Overlay::default();
    let mut b = full();
    b.theme.scale = Some(1.5);
    let mut c = full();
    c.theme.scale = Some(2.0);
    store.commit(store.prepare(a.clone()).unwrap()).unwrap();
    store.commit(store.prepare(b.clone()).unwrap()).unwrap();
    // A directory at the old fixed partial name is ignored because commits use unique exclusive temporary files.
    std::fs::create_dir(folder.join(format!("{FILE}.partial"))).unwrap();
    let prepared = store.prepare(c.clone()).unwrap();
    store.commit(prepared).unwrap();
    assert!(folder.join(format!("{FILE}.partial")).is_dir());
    let reopened = Store::open(&folder, false);
    assert_eq!(reopened.overlay(), &c);
    assert_eq!(reopened.undo().unwrap().overlay(), &b);
}

#[test]
fn every_single_write_step_failure_leaves_the_old_or_new_pair_never_a_mixture() {
    let a = Overlay::default();
    let mut b = full();
    b.theme.scale = Some(1.5);
    let mut c = full();
    c.theme.scale = Some(2.0);

    for step in WriteStep::ALL {
        let folder = folder(&format!("c1-05-step-{step:?}"));
        let mut store = Store::open(&folder, false);
        let (old_current, old_last) = if step == WriteStep::SetAsideUnrelatedLast {
            // Exercise the set-aside-unrelated-LAST branch: FILE absent, LAST present with `b`.
            std::fs::write(folder.join(LAST), b.text()).unwrap();
            (Overlay::default(), b.clone())
        } else {
            store.commit(store.prepare(a.clone()).unwrap()).unwrap();
            store.commit(store.prepare(b.clone()).unwrap()).unwrap();
            (b.clone(), a.clone())
        };

        let prepared = store.prepare(c.clone()).unwrap();
        let err = store
            .commit_with_hook(prepared, &mut |at| {
                if at == step {
                    Err(io::Error::new(io::ErrorKind::Interrupted, format!("injected crash at {step:?}")))
                } else {
                    Ok(())
                }
            })
            .unwrap_err();

        let published_step = matches!(
            step,
            WriteStep::SyncCommitDir
                | WriteStep::SetAsideUnrelatedLast
                | WriteStep::WriteLastTemp
                | WriteStep::RenameLast
                | WriteStep::SyncLastDir
                | WriteStep::WriteFileTemp
                | WriteStep::RenameFile
                | WriteStep::SyncFileDir
                | WriteStep::RemoveCommit
                | WriteStep::SyncFinalDir
        );
        assert_eq!(err.published, published_step, "step {step:?}: {err}");

        // No temporary file created by the failed write may remain.
        let leftover_temps: Vec<String> = files(&folder)
            .into_keys()
            .filter(|name| name.ends_with(".tmp"))
            .collect();
        assert!(leftover_temps.is_empty(), "step {step:?} leaked temp files: {leftover_temps:?}");

        let reopened = Store::open(&folder, false);
        let reopened_last = reopened.undo().unwrap().overlay().clone();
        if published_step {
            let expected_last = if step == WriteStep::SetAsideUnrelatedLast { Overlay::default() } else { b.clone() };
            assert_eq!(reopened.overlay(), &c, "step {step:?} reopen current");
            assert_eq!(reopened_last, expected_last, "step {step:?} reopen last");
            assert_eq!(store.overlay(), &c, "step {step:?} live store agrees with disk");
        } else {
            assert_eq!(reopened.overlay(), &old_current, "step {step:?} reopen current");
            assert_eq!(reopened_last, old_last, "step {step:?} reopen last");
            assert_eq!(store.overlay(), &old_current, "step {step:?} live store agrees with disk");
        }
    }
}

#[test]
fn a_preexisting_partial_file_is_never_truncated_or_removed() {
    let folder = folder("c1-06-sentinel");
    let sentinel = folder.join("sentinel.txt");
    std::fs::write(&sentinel, b"sentinel-must-stay-intact").unwrap();
    let partial = folder.join(format!("{FILE}.partial"));
    // Use a hard link where the host allows it; fall back to an independent preexisting file when restricted.
    if std::fs::hard_link(&sentinel, &partial).is_err() {
        std::fs::write(&partial, b"sentinel-must-stay-intact").unwrap();
    }
    let mut store = Store::open(&folder, false);
    let prepared = store.prepare(full()).unwrap();
    store.commit(prepared).unwrap();
    assert_eq!(std::fs::read(&sentinel).unwrap(), b"sentinel-must-stay-intact", "sentinel was modified");
    assert_eq!(std::fs::read(&partial).unwrap(), b"sentinel-must-stay-intact", "unrelated partial file was modified");
}

#[test]
fn two_concurrent_stores_serialize_under_the_folder_lock_and_lose_no_save() {
    let folder = folder("c1-07-concurrent");
    let mut seed = Store::open(&folder, false);
    seed.commit(seed.prepare(Overlay::default()).unwrap()).unwrap();

    let mut store_b = Store::open(&folder, false);
    let mut store_c = Store::open(&folder, false);
    let mut b = full();
    b.theme.scale = Some(1.5);
    let mut c = full();
    c.theme.scale = Some(2.0);
    let prep_b = store_b.prepare(b.clone()).unwrap();
    let prep_c = store_c.prepare(c).unwrap();

    let locked = Arc::new(Barrier::new(2));
    let locked_other = Arc::clone(&locked);
    let handle_b = std::thread::spawn(move || {
        store_b.commit_with_hook(prep_b, &mut |step| {
            if step == WriteStep::WriteCommitTemp {
                // Signal store_c only after store_b holds the folder lock.
                locked_other.wait();
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            Ok(())
        })
    });
    // Wait until store_b holds the folder lock, then attempt store_c's commit concurrently.
    locked.wait();
    let result_c = store_c.commit_checked(prep_c);
    let result_b = handle_b.join().unwrap();

    assert!(result_b.is_ok(), "first writer should succeed: {result_b:?}");
    let err_c = result_c.expect_err("second writer on stale base must fail under the lock");
    assert!(!err_c.published);
    assert!(err_c.message.contains("changed after this preview was made"), "{}", err_c.message);

    let reopened = Store::open(&folder, false);
    assert_eq!(reopened.overlay(), &b, "first writer's save B must not be lost");
    assert_eq!(reopened.undo().unwrap().overlay(), &Overlay::default());
}

#[test]
fn an_overlay_whose_written_bytes_exceed_the_limit_is_refused_before_preview() {
    let folder = folder("c1-08-oversize");
    let store = Store::open(&folder, false);
    let mut layouts = Vec::new();
    let accented = "\u{00e9}".repeat(180);
    let mut base = full();
    let arr = base.layouts.remove(0).arrangement;
    for i in 0..1000 {
        layouts.push(c600_overlay::Layout {
            id: format!("x{i}"),
            name: format!("{accented}{i}"),
            arrangement: arr.clone(),
        });
    }
    let big = Overlay { layouts, ..Overlay::default() };
    assert!(big.text().len() as u64 > c600_overlay::file::MAX_BYTES);
    let err = store.prepare(big).unwrap_err();
    assert!(err.contains("larger than"), "{err}");
}
