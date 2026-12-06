#![cfg(windows)]

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use c600_platform::legacy::{directory_watch, WatchReport};

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("c600-platform-watch-{}-{id}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn assert_covered(report: &WatchReport) {
    assert!(report.armed, "{report:?}");
    assert_eq!(report.overflows, 0, "{report:?}");
    assert!(report.errors.is_empty(), "{report:?}");
}

fn assert_default(report: &WatchReport) {
    assert!(!report.armed, "{report:?}");
    assert_eq!(report.overflows, 0, "{report:?}");
    assert!(report.events.is_empty(), "{report:?}");
    assert!(report.errors.is_empty(), "{report:?}");
}

#[test]
fn a_quiet_watch_covers_the_directory() {
    let fixture = Fixture::new();
    let mut watch = directory_watch().unwrap();
    watch.arm(&fixture.0).unwrap();
    let report = watch.stop_and_drain();
    assert_covered(&report);
    assert!(report.events.is_empty(), "{report:?}");
}

#[test]
fn additions_writes_subfolders_and_attributes_are_reported() {
    let fixture = Fixture::new();
    let append = fixture.0.join("append.txt");
    let attributes = fixture.0.join("attributes.txt");
    let subfolder = fixture.0.join("subfolder");
    fs::write(&append, b"old").unwrap();
    fs::write(&attributes, b"unchanged").unwrap();
    fs::create_dir(&subfolder).unwrap();
    let original = fs::metadata(&attributes).unwrap().permissions();
    let mut readonly = original.clone();
    readonly.set_readonly(true);

    let mut watch = directory_watch().unwrap();
    watch.arm(&fixture.0).unwrap();
    fs::write(fixture.0.join("added.txt"), b"new").unwrap();
    OpenOptions::new().append(true).open(&append).unwrap().write_all(b"more").unwrap();
    fs::write(subfolder.join("nested.txt"), b"nested").unwrap();
    fs::set_permissions(&attributes, readonly).unwrap();
    let report = watch.stop_and_drain();
    fs::set_permissions(&attributes, original).unwrap();

    assert_covered(&report);
    for event in ["added added.txt", "modified append.txt", r"added subfolder\nested.txt", "modified attributes.txt"] {
        assert!(report.events.iter().any(|found| found == event), "missing {event}: {report:?}");
    }
}

#[test]
fn opening_and_reading_a_file_produces_no_event() {
    let fixture = Fixture::new();
    let path = fixture.0.join("read-me.txt");
    fs::write(&path, b"contents").unwrap();
    let mut watch = directory_watch().unwrap();
    watch.arm(&fixture.0).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"contents");
    let report = watch.stop_and_drain();
    assert_covered(&report);
    assert!(report.events.is_empty(), "{report:?}");
}

#[test]
fn a_change_just_before_stop_is_drained() {
    let fixture = Fixture::new();
    let mut watch = directory_watch().unwrap();
    watch.arm(&fixture.0).unwrap();
    fs::write(fixture.0.join("last.txt"), b"last").unwrap();
    let report = watch.stop_and_drain();
    assert_covered(&report);
    assert!(report.events.iter().any(|e| e == "added last.txt"), "{report:?}");
}

#[test]
fn a_missing_directory_leaves_the_watch_unarmed() {
    let fixture = Fixture::new();
    let mut watch = directory_watch().unwrap();
    assert!(watch.arm(&fixture.0.join("missing")).is_err());
    assert_default(&watch.stop_and_drain());
}

#[test]
fn stopping_before_arming_returns_the_default_report() {
    let mut watch = directory_watch().unwrap();
    assert_default(&watch.stop_and_drain());
}

#[test]
fn arming_twice_is_an_error() {
    let fixture = Fixture::new();
    let mut watch = directory_watch().unwrap();
    watch.arm(&fixture.0).unwrap();
    assert!(watch.arm(&fixture.0).is_err());
    assert_covered(&watch.stop_and_drain());
    assert!(watch.arm(&fixture.0).is_err());
}
