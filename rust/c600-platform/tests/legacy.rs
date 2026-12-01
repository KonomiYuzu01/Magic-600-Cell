use std::fs::{self, File};
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use c600_platform::legacy::{directory_watch, entry_metadata, is_sharing_violation, open_guarded, open_legacy_lock};

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!("c600-platform-legacy-{}-{now}-{id}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn legacy_handles_open_existing_files_read_only() {
    let fixture = Fixture::new();
    let path = fixture.0.join("engine.lock");
    let empty = entry_metadata(&fixture.0).unwrap();
    for open in [open_legacy_lock, open_guarded] {
        assert_eq!(open(&path).unwrap_err().kind(), io::ErrorKind::NotFound);
        assert!(!path.exists());
    }
    assert_eq!(entry_metadata(&fixture.0).unwrap(), empty);
    fs::write(&path, b"0").unwrap();
    let parent = entry_metadata(&fixture.0).unwrap();
    let before = entry_metadata(&path).unwrap();
    for open in [open_legacy_lock, open_guarded] {
        let mut file = open(&path).unwrap();
        assert!(file.write_all(b"1").is_err());
    }
    assert_eq!(entry_metadata(&path).unwrap(), before);
    assert_eq!(entry_metadata(&fixture.0).unwrap(), parent);
    assert_eq!(fs::read(&path).unwrap(), b"0");
}

#[test]
fn legacy_guard_blocks_writable_opens_on_windows() {
    let fixture = Fixture::new();
    let path = fixture.0.join("session.sqlite3");
    fs::write(&path, b"synthetic").unwrap();
    let parent = entry_metadata(&fixture.0).unwrap();
    let before = entry_metadata(&path).unwrap();
    let writer = File::options().write(true).open(&path).unwrap();
    let guard = open_guarded(&path);
    if cfg!(windows) {
        let error = guard.unwrap_err();
        assert_eq!(error.raw_os_error(), Some(32));
        assert!(is_sharing_violation(&error));
    } else {
        guard.unwrap();
    }
    drop(writer);

    let guard = open_guarded(&path).unwrap();
    let writer = File::options().write(true).open(&path);
    if cfg!(windows) {
        let error = writer.unwrap_err();
        assert_eq!(error.raw_os_error(), Some(32));
        assert!(is_sharing_violation(&error));
    } else {
        writer.unwrap();
    }
    drop(guard);
    File::options().write(true).open(&path).unwrap();
    assert_eq!(entry_metadata(&path).unwrap(), before);
    assert_eq!(entry_metadata(&fixture.0).unwrap(), parent);
    assert_eq!(fs::read(&path).unwrap(), b"synthetic");
}

#[test]
fn legacy_directory_watch_is_available_on_windows() {
    assert_eq!(directory_watch().is_some(), cfg!(windows));
}
