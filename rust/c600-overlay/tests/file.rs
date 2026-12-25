//! The overlay file on the disk: content-addressed `versions/<digest>.json`, single-rename publication of
//! `overlay.json`, read-only opening, non-blocking locked set-aside, exact-byte undo, kept and pruned versions, safe
//! mode, and the full crash + concurrent second-program + restart table over every write step of save, undo and
//! setting aside.

mod common;

use std::collections::BTreeMap;
use std::io;
use std::path::Path;
use std::sync::{Arc, Barrier};

use c600_digest::sha256_hex;
use c600_overlay::{Found, Noted, Overlay, Reason, SetAsideStep, Store, WriteStep, FILE, LOCK, NOTES, VERSIONS};
use common::{folder, FULL};

fn full() -> Overlay {
    Overlay::parse(FULL.as_bytes()).unwrap()
}

fn with_scale(scale: f64) -> Overlay {
    let mut o = full();
    o.theme.scale = Some(scale);
    o
}

/// Every entry directly in `folder` with its bytes; a folder's bytes are empty.
fn entries(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    let Ok(dir) = std::fs::read_dir(folder) else { return BTreeMap::new() };
    dir.map(|entry| entry.unwrap())
        .map(|entry| (entry.file_name().into_string().unwrap(), std::fs::read(entry.path()).unwrap_or_default()))
        .collect()
}

fn version_names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = entries(&folder.join(VERSIONS)).into_keys().collect();
    names.sort();
    names
}

fn temp_files(folder: &Path) -> Vec<String> {
    let mut found: Vec<String> = entries(folder).into_keys().filter(|n| n.ends_with(".tmp")).collect();
    found.extend(entries(&folder.join(VERSIONS)).into_keys().filter(|n| n.ends_with(".tmp")));
    found
}

#[test]
fn a_preview_writes_nothing_and_a_commit_publishes_and_supports_undo() {
    let folder = folder("write").join("not there yet");
    let mut store = Store::open(&folder, false);
    assert_eq!((store.found(), store.found().line()), (&Found::None, None));
    let first = store.prepare(full()).unwrap();
    assert!(!folder.exists() && store.overlay() == &Overlay::default(), "a preview takes no effect");
    store.commit(first).unwrap();
    assert_eq!(store.overlay(), &full());
    let cur_digest = store.digest().unwrap().to_owned();
    let prev_digest = store.previous().unwrap().to_owned();
    let cur_bytes = std::fs::read(folder.join(FILE)).unwrap();
    assert_eq!(sha256_hex(&cur_bytes), cur_digest);
    assert_eq!(std::fs::read(folder.join(VERSIONS).join(format!("{cur_digest}.json"))).unwrap(), cur_bytes);
    assert_eq!(
        std::fs::read(folder.join(VERSIONS).join(format!("{prev_digest}.json"))).unwrap(),
        Overlay::default().text_with_previous(None).into_bytes()
    );
    assert!(temp_files(&folder).is_empty());

    // The next start uses it and reads without taking any lock or writing anything.
    let mut io_ops = Vec::new();
    let mut store = Store::open_with_io(&folder, false, &mut |op| io_ops.push(op.to_owned()));
    assert_eq!(io_ops, ["read"], "opening a healthy file only reads");
    assert_eq!((store.found(), store.overlay()), (&Found::Used, &full()));

    // Undo previews the exact previous version and publishes it as-is; a second undo has no earlier version.
    let back = store.undo().unwrap();
    assert_eq!((back.overlay(), store.overlay()), (&Overlay::default(), &full()));
    store.commit(back).unwrap();
    let reopened = Store::open(&folder, false);
    assert_eq!(reopened.overlay(), &Overlay::default());
    assert_eq!(reopened.previous(), None);
    assert_eq!(reopened.undo().unwrap_err(), "there is no earlier version of your customisations");
    assert!(temp_files(&folder).is_empty());
}

#[test]
fn opening_a_healthy_or_missing_folder_takes_no_lock_and_writes_nothing() {
    let missing = folder("open-missing").join("does-not-exist");
    let mut ops = Vec::new();
    let store = Store::open_with_io(&missing, false, &mut |op| ops.push(op.to_owned()));
    assert_eq!(ops, ["read"]);
    assert_eq!(store.found(), &Found::None);
    assert!(!missing.exists(), "opening a missing folder must create nothing");

    let healthy = folder("open-healthy");
    std::fs::write(healthy.join(FILE), FULL).unwrap();
    // Hold overlay.lock externally: opening a healthy file takes no lock and does not block.
    let lock_file = c600_platform::open_lock_file(&healthy.join(LOCK), true).unwrap();
    lock_file.try_lock().unwrap();
    let mut ops = Vec::new();
    let store = Store::open_with_io(&healthy, false, &mut |op| ops.push(op.to_owned()));
    drop(lock_file);
    assert_eq!(ops, ["read"]);
    assert_eq!((store.found(), store.overlay()), (&Found::Used, &full()));
    assert!(!healthy.join(VERSIONS).exists(), "opening must not create versions/");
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
        let before = entries(&folder);
        let mut io_calls = Vec::new();
        let store = Store::open_with_io(&folder, true, &mut |op| io_calls.push(op.to_owned()));
        assert!(io_calls.is_empty(), "safe mode performed filesystem I/O: {io_calls:?}");
        assert_eq!((store.found(), store.overlay()), (&Found::SafeMode, &Overlay::default()));
        assert_eq!(store.found().line(), None);
        assert!(store.prepare(full()).is_err() && store.undo().is_err());
        assert_eq!(entries(&folder), before, "safe mode left damaged/valid folder completely untouched");
        assert!(!folder.join(LOCK).exists() && !folder.join(VERSIONS).exists());
    }
    // Even when no overlay folder exists yet, safe mode refuses a prepared write and creates nothing.
    let empty = folder("safe-empty").join("uncreated");
    let prepared = Store::open(&empty, false).prepare(full()).unwrap();
    let mut safe = Store::open(&empty, true);
    assert!(safe.commit(prepared).is_err(), "safe mode refuses commit even when no overlay exists yet");
    assert!(!empty.exists());

    // The start after safe mode uses the overlay again.
    let folder = folder("safe-after");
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
fn versions_reuse_matching_digest_and_refuse_wrong_digest_and_a_save_deletes_none() {
    let folder = folder("c1-versions-rules");
    let mut store = Store::open(&folder, false);
    let a = with_scale(1.25);
    let b = with_scale(1.5);
    let c = with_scale(2.0);
    store.commit(store.prepare(a.clone()).unwrap()).unwrap();
    let d_a = store.digest().unwrap().to_owned();
    let d_empty = store.previous().unwrap().to_owned();

    // Place an unrelated file in versions/: a save must never touch it.
    std::fs::write(folder.join(VERSIONS).join("notes.txt"), b"keep me").unwrap();
    std::fs::write(folder.join(VERSIONS).join("short.json"), b"keep me too").unwrap();

    // Save B: versions/<d_a>.json already exists with right digest -> reused; d_empty stays.
    let mut prev_written = false;
    let prep_b = store.prepare(b.clone()).unwrap();
    store
        .commit_with_hook(prep_b, &mut |step| {
            if step == WriteStep::WritePrevVersionTemp {
                prev_written = true;
            }
            Ok(())
        })
        .unwrap();
    assert!(!prev_written, "existing versions/<digest>.json with right digest must be reused");
    let d_b = store.digest().unwrap().to_owned();
    assert!(folder.join(VERSIONS).join(format!("{d_empty}.json")).is_file(), "older version stays");
    assert!(folder.join(VERSIONS).join(format!("{d_a}.json")).is_file(), "previous version stays");
    assert!(folder.join(VERSIONS).join(format!("{d_b}.json")).is_file(), "current version stays");
    assert_eq!(std::fs::read(folder.join(VERSIONS).join("notes.txt")).unwrap(), b"keep me");
    assert_eq!(std::fs::read(folder.join(VERSIONS).join("short.json")).unwrap(), b"keep me too");

    // Tampering with the target new version path in versions/ causes save to be refused without touching overlay.json.
    let prep_c = store.prepare(c.clone()).unwrap();
    let d_c = sha256_hex(prep_c.bytes());
    std::fs::write(folder.join(VERSIONS).join(format!("{d_c}.json")), b"corrupted").unwrap();
    let err = store.commit_checked(prep_c.clone()).unwrap_err();
    assert!(!err.published && !err.changed);
    assert!(err.message.contains("does not match its digest"), "{}", err.message);
    assert_eq!(store.overlay(), &b);
    assert_eq!(Store::open(&folder, false).overlay(), &b);

    // Removing the corrupt file and failing the prune hook is NOT an error.
    std::fs::remove_file(folder.join(VERSIONS).join(format!("{d_c}.json"))).unwrap();
    store
        .commit_with_hook(prep_c, &mut |step| {
            if step == WriteStep::PruneOldVersions {
                Err(io::Error::new(io::ErrorKind::PermissionDenied, "prune failed"))
            } else {
                Ok(())
            }
        })
        .expect("a pruning failure must not fail the save");
    assert_eq!(store.overlay(), &c);
    assert_eq!(Store::open(&folder, false).overlay(), &c);
}

#[test]
fn missing_or_wrong_previous_version_refuses_undo_and_keeps_current() {
    let folder = folder("c1-undo-refused");
    let mut store = Store::open(&folder, false);
    let a = with_scale(1.5);
    let b = with_scale(2.0);
    store.commit(store.prepare(a).unwrap()).unwrap();
    store.commit(store.prepare(b.clone()).unwrap()).unwrap();
    let prev_path = folder.join(VERSIONS).join(format!("{}.json", store.previous().unwrap()));
    let good_bytes = std::fs::read(&prev_path).unwrap();

    // 1) Tampered version file is refused in words at preview, current stays.
    std::fs::write(&prev_path, b"wrong bytes").unwrap();
    let err = store.undo().unwrap_err();
    assert!(err.contains("does not match its digest"), "{err}");
    assert_eq!(store.overlay(), &b);

    // 2) Missing version file is refused in words at preview, current stays.
    std::fs::remove_file(&prev_path).unwrap();
    let err = store.undo().unwrap_err();
    assert!(err.contains("is missing"), "{err}");
    assert_eq!(store.overlay(), &b);

    // 3) Tampering between undo preview and commit is also refused under the lock, current stays.
    std::fs::write(&prev_path, &good_bytes).unwrap();
    let prep = store.undo().unwrap();
    std::fs::write(&prev_path, b"tampered after preview").unwrap();
    let err = store.commit_checked(prep).unwrap_err();
    assert!(!err.published);
    assert!(err.message.contains("does not match its digest"), "{}", err.message);
    assert_eq!(store.overlay(), &b);
    assert_eq!(Store::open(&folder, false).overlay(), &b);
}

#[test]
fn c1_19_compact_valid_overlay_can_be_undone_to_without_re_serialization() {
    let folder = folder("c1-19-compact-undo");
    let accented = "\u{00e9}".repeat(180);
    let mut base = full();
    let arr = base.layouts.remove(0).arrangement.canonical();
    let mut items = Vec::with_capacity(1000);
    for i in 0..1000 {
        items.push(format!("{{\"id\":\"x{i}\",\"name\":\"{accented}{i}\",\"arrangement\":{arr}}}"));
    }
    let compact = format!("{{\"format\":\"magic600-overlay\",\"version\":1,\"layouts\":[{}]}}", items.join(",")).into_bytes();
    assert!(compact.len() as u64 <= c600_overlay::file::MAX_BYTES, "compact len {}", compact.len());
    let parsed = Overlay::parse(&compact).unwrap();
    assert!(parsed.text().len() as u64 > c600_overlay::file::MAX_BYTES, "expanded len {}", parsed.text().len());
    std::fs::write(folder.join(FILE), &compact).unwrap();

    let mut store = Store::open(&folder, false);
    assert_eq!(store.found(), &Found::Used);
    let small = Overlay { theme: c600_overlay::Theme { scale: Some(1.5), ..Default::default() }, ..Overlay::default() };
    let prep = store.prepare(small).unwrap();
    store.commit(prep).unwrap();

    let back = store.undo().expect("undo to compact valid overlay must succeed without re-serializing");
    assert_eq!(back.bytes(), compact.as_slice());
    store.commit(back).unwrap();
    assert_eq!(std::fs::read(folder.join(FILE)).unwrap(), compact);
    assert_eq!(Store::open(&folder, false).overlay(), &parsed);
}

#[test]
fn c1_18_stale_or_foreign_commit_file_is_never_trusted_or_applied() {
    let folder = folder("c1-18-no-commit-record");
    let mut store = Store::open(&folder, false);
    let c = with_scale(2.0);
    let d = with_scale(2.5);
    store.commit(store.prepare(c).unwrap()).unwrap();
    store.commit(store.prepare(d.clone()).unwrap()).unwrap();
    // Drop a forged or leftover commit record in the folder; opening ignores it completely.
    std::fs::write(folder.join("overlay.commit.json"), b"{\"format\":\"magic600-overlay-commit\",\"version\":1}")
        .unwrap();
    let reopened = Store::open(&folder, false);
    assert_eq!(reopened.overlay(), &d);
    assert!(folder.join("overlay.commit.json").exists(), "open writes and deletes nothing");
}

#[test]
fn c1_07_open_does_not_block_or_rename_damaged_file_when_lock_is_held() {
    let folder = folder("c1-07-held-lock");
    std::fs::write(folder.join(FILE), b"{").unwrap();
    let lock_file = c600_platform::open_lock_file(&folder.join(LOCK), true).unwrap();
    lock_file.try_lock().unwrap();
    let folder_clone = folder.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    let handle = std::thread::spawn(move || {
        let mut store = Store::open(&folder_clone, false);
        let _ = tx.send((store.found().clone(), store.overlay().clone(), store.take_notice()));
    });
    let result = rx.recv_timeout(std::time::Duration::from_millis(500));
    drop(lock_file);
    let _ = handle.join();
    let (found, overlay, notice) = result.expect("open must not block on held lock when setting aside damaged file");
    assert_eq!(overlay, Overlay::default());
    assert!(matches!(found, Found::SetAside { name: None, .. }), "expected name: None while lock held, got {found:?}");
    assert!(notice.unwrap().contains("could not be renamed and is still overlay.json"));
    assert_eq!(std::fs::read(folder.join(FILE)).unwrap(), b"{", "damaged file stays where it is while locked");
}

#[test]
fn a_preexisting_partial_file_is_never_truncated_or_removed() {
    let folder = folder("c1-06-sentinel");
    let sentinel = folder.join("sentinel.txt");
    std::fs::write(&sentinel, b"sentinel-must-stay-intact").unwrap();
    let partial = folder.join(format!("{FILE}.partial"));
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
    let b = with_scale(1.5);
    let c = with_scale(2.0);
    let prep_b = store_b.prepare(b.clone()).unwrap();
    let prep_c = store_c.prepare(c).unwrap();

    let locked = Arc::new(Barrier::new(2));
    let locked_other = Arc::clone(&locked);
    let handle_b = std::thread::spawn(move || {
        store_b.commit_with_hook(prep_b, &mut |step| {
            if step == WriteStep::WriteNewVersionTemp {
                locked_other.wait();
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            Ok(())
        })
    });
    locked.wait();
    let result_c = store_c.commit_checked(prep_c);
    let result_b = handle_b.join().unwrap();

    assert!(result_b.is_ok(), "first writer should succeed: {result_b:?}");
    let err_c = result_c.expect_err("second writer on stale base must fail under the lock");
    assert!(!err_c.published && err_c.changed);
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

#[test]
fn c1_22_three_saves_and_three_undos_walk_back_and_keep_every_version() {
    let folder = folder("c1-22-walk-back");
    let mut store = Store::open(&folder, false);
    let saved = [Overlay::default(), with_scale(1.25), with_scale(1.5), with_scale(2.0)];
    let mut digests = Vec::new();
    for overlay in &saved[1..] {
        store.commit(store.prepare(overlay.clone()).unwrap()).unwrap();
        digests.push(format!("{}.json", store.digest().unwrap()));
    }
    for back in saved[..3].iter().rev() {
        store = Store::open(&folder, false);
        store.commit(store.undo().unwrap()).unwrap();
        assert_eq!(Store::open(&folder, false).overlay(), back);
    }
    let names = version_names(&folder);
    assert!(digests.iter().all(|d| names.contains(d)), "a version left behind stays: {names:?}");
}

#[test]
fn c1_23_a_failed_directory_sync_keeps_the_version_that_a_power_cut_would_need() {
    let folder = folder("c1-23-failed-sync");
    let mut store = Store::open(&folder, false);
    store.commit(store.prepare(with_scale(1.25)).unwrap()).unwrap();
    store.commit(store.prepare(with_scale(1.5)).unwrap()).unwrap();
    let before = std::fs::read(folder.join(FILE)).unwrap();
    let prepared = store.prepare(with_scale(2.0)).unwrap();
    let outcome = store.commit_with_hook(prepared, &mut |step| match step {
        WriteStep::SyncOverlayDir => Err(io::Error::other("sync failed")),
        _ => Ok(()),
    });
    assert!(outcome.unwrap_err().published);
    // The power cut loses the rename.
    std::fs::write(folder.join(FILE), before).unwrap();
    assert_eq!(Store::open(&folder, false).undo().unwrap().overlay(), &with_scale(1.25));
}

#[test]
fn c1_24_a_save_that_is_not_published_leaves_no_version_behind() {
    let folder = folder("c1-24-unpublished");
    let mut store = Store::open(&folder, false);
    store.commit(store.prepare(with_scale(1.25)).unwrap()).unwrap();
    store.commit(store.prepare(with_scale(1.5)).unwrap()).unwrap();
    let before = version_names(&folder);
    let steps = [WriteStep::SyncNewVersionDir, WriteStep::WriteOverlayTemp, WriteStep::PublishOverlay];
    for (i, step) in steps.into_iter().enumerate() {
        let prepared = store.prepare(with_scale(2.0 + i as f64 * 0.25)).unwrap();
        let outcome = store.commit_with_hook(prepared, &mut |at| match at == step {
            true => Err(io::Error::other("no space")),
            false => Ok(()),
        });
        assert!(!outcome.unwrap_err().published);
        assert_eq!(version_names(&folder), before, "{step:?}");
    }
}

#[test]
fn seventy_saves_keep_64_versions_and_a_whole_undo_chain_of_16() {
    let folder = folder("seventy");
    let mut store = Store::open(&folder, false);
    let overlay = |i: usize| with_scale(1.0 + i as f64 * 0.01);
    for i in 1..=70 {
        store.commit(store.prepare(overlay(i)).unwrap()).unwrap();
    }
    assert_eq!(version_names(&folder).len(), 64);

    // Neither a failed directory sync nor a run that found a damaged file removes anything.
    let prepared = store.prepare(overlay(71)).unwrap();
    let outcome = store.commit_with_hook(prepared, &mut |step| match step {
        WriteStep::SyncOverlayDir => Err(io::Error::other("sync failed")),
        _ => Ok(()),
    });
    assert!(outcome.unwrap_err().published);
    assert_eq!(version_names(&folder).len(), 65);
    for i in (55..=70).rev() {
        store.commit(store.undo().unwrap()).unwrap();
        assert_eq!(store.overlay(), &overlay(i));
    }
    std::fs::write(folder.join(FILE), b"{").unwrap();
    let mut damaged = Store::open(&folder, false);
    let held = version_names(&folder);
    damaged.commit(damaged.prepare(overlay(72)).unwrap()).unwrap();
    let after = version_names(&folder);
    assert!(after.len() > 64 && held.iter().all(|name| after.contains(name)));
}

/// Complete crash, concurrent second-program, and restart table for every single write step of SAVE.
#[test]
fn save_crash_second_program_and_restart_table_covers_every_write_step() {
    let a = with_scale(1.25);
    let b = with_scale(1.5);
    let c = with_scale(2.0);
    let d = with_scale(2.5);

    for step in WriteStep::SAVE {
        let folder = folder(&format!("table-save-{step:?}"));
        let mut store = Store::open(&folder, false);
        // For WritePrevVersionTemp/RenamePrevVersion/SyncPrevVersionDir, start from a raw overlay.json that is not yet
        // in versions/ so every single one of the 12 save steps genuinely executes!
        let (old_current, old_prev) = if matches!(
            step,
            WriteStep::WritePrevVersionTemp | WriteStep::RenamePrevVersion | WriteStep::SyncPrevVersionDir
        ) {
            std::fs::write(folder.join(FILE), b.text_with_previous(None)).unwrap();
            store = Store::open(&folder, false);
            (b.clone(), None)
        } else {
            store.commit(store.prepare(a.clone()).unwrap()).unwrap();
            store.commit(store.prepare(b.clone()).unwrap()).unwrap();
            (b.clone(), Some(a.clone()))
        };

        let mut hit = false;
        let prepared = store.prepare(c.clone()).unwrap();
        let outcome = store.commit_with_hook(prepared, &mut |at| {
            if at == step {
                hit = true;
                Err(io::Error::new(io::ErrorKind::Interrupted, format!("crash at {step:?}")))
            } else {
                Ok(())
            }
        });
        assert!(hit, "save step {step:?} was not exercised");

        let published = matches!(step, WriteStep::SyncOverlayDir | WriteStep::PruneOldVersions);
        match step {
            WriteStep::PruneOldVersions => {
                assert!(outcome.is_ok(), "prune failure must not return Err");
            }
            WriteStep::SyncOverlayDir => {
                let err = outcome.unwrap_err();
                assert!(err.published);
                assert!(err.message.contains("saved and are in use") && err.message.contains("power cut"), "{err}");
            }
            _ => {
                let err = outcome.unwrap_err();
                assert!(!err.published, "step {step:?} must not be published");
            }
        }
        assert!(temp_files(&folder).is_empty(), "step {step:?} leaked temp files");

        // New start right after the crash sees the exact old or new state, never a mixture.
        let after_crash = Store::open(&folder, false);
        if published {
            assert_eq!(after_crash.overlay(), &c, "save {step:?} reopen current");
            assert_eq!(after_crash.undo().unwrap().overlay(), &old_current, "save {step:?} reopen prev");
            assert_eq!(store.overlay(), &c, "save {step:?} live store");
        } else {
            assert_eq!(after_crash.overlay(), &old_current, "save {step:?} reopen current");
            assert_eq!(after_crash.undo().ok().map(|p| p.overlay().clone()), old_prev, "save {step:?} reopen prev");
            assert_eq!(store.overlay(), &old_current, "save {step:?} live store");
        }

        // A second program runs right after the crash point and saves D cleanly, followed by another fresh start.
        let mut second = Store::open(&folder, false);
        let expected_prev_for_d = second.overlay().clone();
        let prep_d = second.prepare(d.clone()).unwrap();
        second.commit(prep_d).unwrap_or_else(|e| panic!("second program after save {step:?} failed: {e}"));
        let final_open = Store::open(&folder, false);
        assert_eq!(final_open.overlay(), &d, "save {step:?} final start");
        assert_eq!(final_open.undo().unwrap().overlay(), &expected_prev_for_d, "save {step:?} final undo");
        // The failed save left nothing behind, and no version was removed.
        let versions = match step {
            WriteStep::WritePrevVersionTemp | WriteStep::RenamePrevVersion | WriteStep::SyncPrevVersionDir => 2,
            _ if published => 5,
            _ => 4,
        };
        assert_eq!(version_names(&folder).len(), versions, "save {step:?} versions");
    }
}

/// Complete crash, concurrent second-program, and restart table for every single write step of UNDO.
#[test]
fn undo_crash_second_program_and_restart_table_covers_every_write_step() {
    let a = with_scale(1.25);
    let b = with_scale(1.5);
    let d = with_scale(2.5);

    for step in WriteStep::UNDO {
        let folder = folder(&format!("table-undo-{step:?}"));
        let mut store = Store::open(&folder, false);
        store.commit(store.prepare(a.clone()).unwrap()).unwrap();
        store.commit(store.prepare(b.clone()).unwrap()).unwrap();

        let mut hit = false;
        let prep_undo = store.undo().unwrap();
        let outcome = store.commit_with_hook(prep_undo, &mut |at| {
            if at == step {
                hit = true;
                Err(io::Error::new(io::ErrorKind::Interrupted, format!("crash at undo {step:?}")))
            } else {
                Ok(())
            }
        });
        assert!(hit, "undo step {step:?} was not exercised");

        let published = matches!(step, WriteStep::SyncOverlayDir | WriteStep::PruneOldVersions);
        match step {
            WriteStep::PruneOldVersions => assert!(outcome.is_ok()),
            WriteStep::SyncOverlayDir => {
                let err = outcome.unwrap_err();
                assert!(err.published && err.message.contains("power cut"), "{err}");
            }
            _ => assert!(!outcome.unwrap_err().published),
        }
        assert!(temp_files(&folder).is_empty(), "undo {step:?} leaked temp files");

        let after_crash = Store::open(&folder, false);
        if published {
            assert_eq!(after_crash.overlay(), &a, "undo {step:?} reopen");
            assert_eq!(store.overlay(), &a, "undo {step:?} live store");
        } else {
            assert_eq!(after_crash.overlay(), &b, "undo {step:?} reopen");
            assert_eq!(after_crash.undo().unwrap().overlay(), &a, "undo {step:?} undo still intact");
            assert_eq!(store.overlay(), &b, "undo {step:?} live store");
        }

        // Second program runs cleanly after crash and a new start sees its save.
        let mut second = Store::open(&folder, false);
        let expected_prev = second.overlay().clone();
        second.commit(second.prepare(d.clone()).unwrap()).unwrap();
        let final_open = Store::open(&folder, false);
        assert_eq!(final_open.overlay(), &d);
        assert_eq!(final_open.undo().unwrap().overlay(), &expected_prev);
    }
}

/// No file binds a key twice in one context: neither a save nor a way back writes it, and a way back to a file by hand
/// that does is written with one entry, over the version's own link.
#[test]
fn no_file_is_written_that_binds_a_key_twice() {
    let folder = folder("twice");
    let mut hand = full();
    hand.keymap.push(hand.keymap[1].clone());
    std::fs::write(folder.join(FILE), hand.text_with_previous(None)).unwrap();
    let mut store = Store::open(&folder, false);
    assert_eq!(store.overlay(), &hand, "a file by hand is read as it is");
    let by_hand = store.digest().unwrap().to_owned();
    assert_eq!(store.prepare(hand.clone()).unwrap_err(), "F8 is bound twice in global");
    store.commit(store.prepare(with_scale(2.0)).unwrap()).unwrap();
    let before = entries(&folder);

    let back = store.undo().unwrap();
    assert_eq!(store.commit(back.clone()).unwrap_err(), "F8 is bound twice in global");
    assert_eq!(entries(&folder), before);
    store.commit(back.with(full())).unwrap();
    assert_eq!((store.overlay(), store.previous()), (&full(), None));
    assert_ne!(store.digest(), Some(by_hand.as_str()));
    assert!(version_names(&folder).contains(&format!("{by_hand}.json")), "the version by hand stays");
    assert_eq!(Store::open(&folder, false).overlay(), &full());
}

/// Which step of a session's history a file has had its turn with is written with the file, and lasts: a file that took
/// the step's place says so, a file that came from elsewhere does not, and a step that no file had is known as that. A
/// note that cannot be read makes nothing of it certain.
#[test]
fn a_note_tells_a_later_run_what_became_of_a_step() {
    let folder = folder("noted");
    let mut store = Store::open(&folder, false);
    let step = |n: u32| format!("{n:064}");
    let (one, two) = (step(1), step(2));
    store.commit(store.prepare(with_scale(1.25)).unwrap()).unwrap();
    let first = std::fs::read(folder.join(FILE)).unwrap();
    assert!(!folder.join(NOTES).exists(), "a write with nothing to note leaves no note");
    assert_eq!(store.noted("s", &one), Noted::Never);

    // The step is put in the file, and the file then goes back behind it.
    store.commit(store.prepare(with_scale(1.5)).unwrap().after("s", &one)).unwrap();
    store.commit(store.undo().unwrap().after("s", &one)).unwrap();
    for store in [&store, &Store::open(&folder, false)] {
        assert_eq!(store.noted("s", &one), Noted::Settled);
        assert_eq!((store.noted("s", &two), store.noted("other", &one)), (Noted::Never, Noted::Never));
    }
    // A later write of another session, or of none, carries it on.
    store.commit(store.prepare(with_scale(2.0)).unwrap().after("other", &two)).unwrap();
    store.commit(store.prepare(with_scale(1.25)).unwrap()).unwrap();
    let store = Store::open(&folder, false);
    assert_eq!((store.noted("s", &one), store.noted("other", &two)), (Noted::Settled, Noted::Settled));

    // The same settings from elsewhere have no note.
    std::fs::write(folder.join(FILE), with_scale(1.25).text()).unwrap();
    let store = Store::open(&folder, false);
    let since = "this change was in use, and the file of your customisations was replaced since";
    assert_eq!((store.noted("s", &one), store.noted("s", &two)), (Noted::Unclear(since), Noted::Never));
    std::fs::write(folder.join(FILE), first).unwrap();
    let store = Store::open(&folder, false);
    assert_eq!(store.noted("s", &one), Noted::Settled);
    let damaged = folder.join(NOTES).join(format!("{}.json", "0".repeat(64)));
    std::fs::write(&damaged, b"{").unwrap();
    assert_eq!(store.noted("s", &two), Noted::Unclear("the notes on your customisations cannot be read"));
    assert_eq!(Store::open(&folder, true).noted("s", &one), Noted::Never, "safe mode reads nothing");
}

/// The layout that a step shows is in no file, so what the window says of it is noted beside the version in force, also
/// when there is none, and goes on with every later version.
#[test]
fn a_shown_layout_is_noted_and_carried_on() {
    let folder = folder("shown").join("not there yet");
    let mut store = Store::open(&folder, false);
    let (one, two) = ("1".repeat(64), "2".repeat(64));
    assert!(!store.shown("s", &one) && !folder.exists());
    store.confirm_shown("s", &one).unwrap();
    assert!(store.shown("s", &one) && !store.shown("s", &two) && !store.shown("other", &one));
    assert!(!folder.join(FILE).exists());
    store.commit(store.prepare(full()).unwrap()).unwrap();
    assert!(Store::open(&folder, false).shown("s", &one));
    let safe = Store::open(&folder, true);
    assert!(!safe.shown("s", &one));
    assert_eq!(safe.confirm_shown("s", &two).unwrap_err(), "safe mode does not change your customisations");
}

/// The note stands and falls with its file: a write that stops at any step of the note, or after it, is not published,
/// and the notes are as they were.
#[test]
fn a_note_holds_only_with_its_file() {
    let step = |n: u32| format!("{n:064}");
    let stops = WriteStep::NOTE.into_iter().chain([WriteStep::WriteOverlayTemp, WriteStep::PublishOverlay]);
    for stop in stops {
        let folder = folder(&format!("note-{stop:?}"));
        let mut store = Store::open(&folder, false);
        store.commit(store.prepare(with_scale(1.25)).unwrap().after("s", &step(1))).unwrap();
        store.commit(store.prepare(with_scale(1.5)).unwrap().after("s", &step(2))).unwrap();
        let all = |folder: &Path| (entries(folder), entries(&folder.join(NOTES)), entries(&folder.join(VERSIONS)));
        let before = all(&folder);
        for back in [false, true] {
            let prepared = if back { store.undo().unwrap() } else { store.prepare(with_scale(2.0)).unwrap() };
            let mut hit = false;
            let outcome = store.commit_with_hook(prepared.after("s", &step(3)), &mut |at| {
                hit |= at == stop;
                match at == stop {
                    true => Err(io::Error::other("stop")),
                    false => Ok(()),
                }
            });
            assert!(hit && !outcome.unwrap_err().published, "{stop:?}");
            assert_eq!(all(&folder), before, "{stop:?}");
            assert_eq!(Store::open(&folder, false).noted("s", &step(3)), Noted::Never, "{stop:?}");
        }
        store.commit(store.undo().unwrap().after("s", &step(3))).unwrap();
        assert_eq!(Store::open(&folder, false).noted("s", &step(3)), Noted::Settled);
    }
}
/// Complete crash, concurrent second-program, and restart table for every single write step of SETTING ASIDE.
#[test]
fn set_aside_crash_second_program_and_restart_table_covers_every_step() {
    let damaged = b"{damaged-overlay";
    let fresh_valid = with_scale(1.75);

    let probe_dir = folder("table-aside-probe");
    std::fs::write(probe_dir.join("a"), b"x").unwrap();
    let hard_links_supported = std::fs::hard_link(probe_dir.join("a"), probe_dir.join("b")).is_ok();

    for step in SetAsideStep::ALL {
        if !hard_links_supported && matches!(step, SetAsideStep::SyncAfterLink | SetAsideStep::RemoveOriginal) {
            continue;
        }
        let folder = folder(&format!("table-aside-{step:?}"));
        std::fs::write(folder.join(FILE), damaged).unwrap();

        let mut hit = false;
        let store = Store::open_with_hook(&folder, false, &mut |at| {
            if at == step {
                hit = true;
                Err(io::Error::new(io::ErrorKind::Interrupted, format!("crash at set-aside {step:?}")))
            } else {
                Ok(())
            }
        });
        assert!(hit, "set-aside step {step:?} was not exercised");
        assert_eq!(store.overlay(), &Overlay::default());

        let moved = step == SetAsideStep::SyncAfterRemove;
        match store.found() {
            Found::SetAside { name: Some(kept), .. } => {
                assert!(moved, "step {step:?} unexpectedly reported set-aside name {kept}");
                assert_eq!(std::fs::read(folder.join(kept)).unwrap(), damaged);
                assert!(!folder.join(FILE).exists());
            }
            Found::SetAside { name: None, .. } => {
                assert!(!moved, "step {step:?} should report live set-aside name");
                assert_eq!(std::fs::read(folder.join(FILE)).unwrap(), damaged);
            }
            other => panic!("unexpected found at {step:?}: {other:?}"),
        }

        // A second program runs right after the crash: opens cleanly (setting aside if still present) and saves.
        let mut second = Store::open(&folder, false);
        assert_eq!(second.overlay(), &Overlay::default());
        assert!(!folder.join(FILE).exists());
        assert_eq!(std::fs::read(folder.join("overlay.set-aside-1.json")).unwrap(), damaged);
        second.commit(second.prepare(fresh_valid.clone()).unwrap()).unwrap();

        // New start afterwards sees the second program's save and keeps the set-aside bytes intact.
        let final_open = Store::open(&folder, false);
        assert_eq!(final_open.overlay(), &fresh_valid);
        assert_eq!(std::fs::read(folder.join("overlay.set-aside-1.json")).unwrap(), damaged);
    }

    // Hard-crash simulation between LinkAside and RemoveOriginal (both overlay.json and set-aside-1 exist):
    // next start does not overwrite set-aside-1, moves overlay.json to set-aside-2, and preserves exact bytes.
    let hard = folder("table-aside-hard-crash");
    std::fs::write(hard.join(FILE), damaged).unwrap();
    std::fs::write(hard.join("overlay.set-aside-1.json"), damaged).unwrap();
    let reopened = Store::open(&hard, false);
    assert!(matches!(reopened.found(), Found::SetAside { name: Some(n), .. } if n == "overlay.set-aside-2.json"));
    assert_eq!(std::fs::read(hard.join("overlay.set-aside-1.json")).unwrap(), damaged);
    assert_eq!(std::fs::read(hard.join("overlay.set-aside-2.json")).unwrap(), damaged);
    assert!(!hard.join(FILE).exists());

    // Second program replaces damaged overlay.json with a valid one between initial read and TryLock:
    // re-reading under the lock discovers the valid file and does NOT set it aside!
    let raced = folder("table-aside-raced-fix");
    std::fs::write(raced.join(FILE), damaged).unwrap();
    let valid_bytes = fresh_valid.text_with_previous(None);
    let raced_clone = raced.clone();
    let store = Store::open_with_hook(&raced, false, &mut |at| {
        if at == SetAsideStep::TryLock {
            std::fs::write(raced_clone.join(FILE), &valid_bytes).unwrap();
        }
        Ok(())
    });
    assert_eq!(store.found(), &Found::Used);
    assert_eq!(store.overlay(), &fresh_valid);
    assert!(!raced.join("overlay.set-aside-1.json").exists(), "valid replacement must not be set aside");
}
