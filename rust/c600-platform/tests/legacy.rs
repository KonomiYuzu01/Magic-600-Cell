use std::fs::{self, File};
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use c600_platform::legacy::{
    directory_watch, entry_metadata, handle_metadata, is_sharing_violation, listed_metadata, open_guarded,
    open_legacy_lock,
};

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
fn legacy_handle_metadata_matches_path_metadata() {
    let fixture = Fixture::new();
    let path = fixture.0.join("engine.lock");
    fs::write(&path, b"0").unwrap();
    let expected = entry_metadata(&path).unwrap();
    for open in [open_legacy_lock, open_guarded] {
        let file = open(&path).unwrap();
        assert_eq!(handle_metadata(&file).unwrap(), expected);
    }
}

#[cfg(windows)]
#[test]
fn legacy_guard_metadata_reports_a_reparse_point() {
    use std::os::windows::fs::symlink_file;

    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    let fixture = Fixture::new();
    let target = fixture.0.join("target");
    fs::write(&target, b"synthetic").unwrap();
    let path = fixture.0.join("link");
    let result = symlink_file(&target, &path);
    if result.as_ref().err().and_then(io::Error::raw_os_error) == Some(1314) {
        eprintln!("Skipping reparse point case because this Windows process lacks symlink privilege (1314).");
        return;
    }
    result.unwrap();

    let file = open_guarded(&path).unwrap();
    let metadata = handle_metadata(&file).unwrap();
    assert!(metadata.link);
    assert!(!metadata.regular);
    assert_ne!(metadata.attributes.unwrap() & FILE_ATTRIBUTE_REPARSE_POINT, 0);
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

/// LP6-06: a listed entry's metadata, read from the enumeration without opening the file, describes a closed file's kind
/// and size as the entry's own metadata does, and on Unix (both `lstat`) every field.
#[test]
fn listed_metadata_matches_entry_metadata_for_a_closed_file() {
    let fixture = Fixture::new();
    fs::write(fixture.0.join("session.sqlite3-shm"), b"shared memory").unwrap();
    let entry = fs::read_dir(&fixture.0)
        .unwrap()
        .map(Result::unwrap)
        .find(|entry| entry.file_name() == "session.sqlite3-shm")
        .unwrap();
    let listed = listed_metadata(&entry).unwrap();
    assert!(listed.regular && !listed.link && !listed.directory);
    assert_eq!(listed.size, 13);
    let named = entry_metadata(&entry.path()).unwrap();
    assert_eq!((named.regular, named.link, named.directory, named.size), (true, false, false, 13));
    if cfg!(unix) {
        // Both are `lstat`; on Windows the directory entry's times may be updated lazily, so only the kind and size
        // are compared there.
        assert_eq!(listed, named);
    }
}
