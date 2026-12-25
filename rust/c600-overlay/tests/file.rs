//! The overlay file on the disk: writes behind a preview, the kept version, safe mode and a start that nothing stops.

mod common;

use std::collections::BTreeMap;
use std::path::Path;

use c600_overlay::{Found, Overlay, Reason, Store, FILE, LAST};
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
    assert_eq!(files(&folder).keys().collect::<Vec<_>>(), [FILE, LAST].map(String::from).iter().collect::<Vec<_>>());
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
    assert_eq!(files(&folder).len(), 2, "no partial file is left");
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
fn safe_mode_reads_nothing_and_changes_nothing() {
    for bytes in [FULL.as_bytes(), b"damaged"] {
        let folder = folder("safe");
        std::fs::write(folder.join(FILE), bytes).unwrap();
        let before = files(&folder);
        let store = Store::open(&folder, true);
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
    let line = Store::open(&folder, false).found().line().unwrap();
    assert_eq!(
        line,
        "Your customisations are not in use: overlay.json is newer (line 1, column 43, version: version 7; this \
         program reads up to version 1). It was kept as overlay.set-aside-1.json."
    );
    assert!(!line.contains("said") && !line.contains('\\') && !line.contains('/'));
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
