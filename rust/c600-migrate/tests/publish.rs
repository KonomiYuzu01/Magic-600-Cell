//! Source/fixture evidence for Path B publication (PS3.8, PS3.9 and FP.28).

#[allow(dead_code)]
mod common;

use std::cell::Cell;
use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use c600_kernel::codes::UNKNOWN_MODEL;
use c600_migrate::package::{self, Replay, ReplayedPath, CHECKPOINT_REPLAY};
use c600_migrate::publish::{publish, reconcile, PublishError, UNKNOWN_OUTCOME};
use c600_migrate::replay::KernelReplay;
use c600_session::disk::{Disk, MemDisk};
use c600_session::persist::codec::{canonical, content_ref, digest_ref, sha_of, Json};
use c600_session::persist::migrate::{records_of, Publisher};
use c600_session::persist::Refusal;

use common::{fixture, get, model, ref_sha, text, vectors};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Fault {
    BeforeSwitch,
    Switch { written: bool },
    UnreadablePointer,
}

/// In-memory disk for one publisher. Successful writes take effect immediately.
#[derive(Default)]
struct MemoryDisk {
    files: BTreeMap<String, Vec<u8>>,
    writes: usize,
    fault: Option<Fault>,
}

impl Disk for MemoryDisk {
    fn read(&mut self, name: &str) -> io::Result<Option<Vec<u8>>> {
        if name == "active" && self.fault == Some(Fault::UnreadablePointer) {
            return Err(io::Error::other("pointer unreadable"));
        }
        Ok(self.files.get(name).cloned())
    }

    fn append(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        self.writes += 1;
        let written = match self.fault {
            Some(Fault::Switch { written }) if name == "active" => Some(written),
            _ => None,
        };
        if written != Some(false) {
            self.files.entry(name.to_owned()).or_default().extend_from_slice(bytes);
        }
        if written.is_some() {
            self.fault = Some(Fault::UnreadablePointer);
            return Err(io::Error::other("switch did not report its outcome"));
        }
        Ok(())
    }

    fn create(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        self.writes += 1;
        if self.fault == Some(Fault::BeforeSwitch) {
            self.fault = None;
            return Err(io::Error::other("object write failed"));
        }
        self.files.insert(name.to_owned(), bytes.to_vec());
        Ok(())
    }

    fn truncate(&mut self, name: &str, len: u64) -> io::Result<()> {
        self.writes += 1;
        self.files.get_mut(name).ok_or(io::ErrorKind::NotFound)?.truncate(len as usize);
        Ok(())
    }

    fn sync(&mut self, _name: &str) -> io::Result<()> {
        self.writes += 1;
        Ok(())
    }

    fn lock(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn archive(name: &str) -> Vec<u8> {
    fixture(&Json::object([("fixture", Json::text(name)), ("raw_copy", Json::Bool(false))])).write().unwrap()
}

fn first_generation() -> (Publisher<MemoryDisk>, Json) {
    let mut publisher = Publisher::new(MemoryDisk::default());
    let first = publish(&mut publisher, "first", &archive("fresh-session"), model()).unwrap();
    (publisher, first)
}

#[test]
fn fp28_first_import_activates_records_and_retains_the_archive() {
    let bytes = archive("abandoned-branch");
    let validated = package::read(&bytes, model()).unwrap();
    let conversion_ref = get(&validated.manifest, "conversion");
    let conversion = &validated.records[ref_sha(conversion_ref)];
    let session_ref = get(get(conversion, "payload"), "target");
    let mut expected = validated.records.clone();
    let session = expected.remove(ref_sha(session_ref)).unwrap();

    let mut publisher = Publisher::new(MemoryDisk::default());
    let meta = publish(&mut publisher, "first", &bytes, model()).unwrap();
    assert_eq!(publisher.active().unwrap().as_ref(), Some(&meta));
    assert_eq!(text(&meta, "id"), "first");
    assert_eq!(get(&meta, "previous"), &Json::Null);
    assert_eq!(get(&meta, "next"), get(get(&session, "head"), "content"));

    let mut records = records_of(&mut publisher, &meta).unwrap();
    let validation = records.remove(ref_sha(get(&meta, "validation"))).unwrap();
    let payload = get(&validation, "payload");
    assert_eq!(text(&validation, "format"), "c600-migration");
    assert_eq!(get(payload, "target"), get(&session, "head"));
    assert_eq!(get(payload, "inputs"), &Json::List(vec![get(conversion_ref, "content").clone()]));
    let source = get(get(payload, "source"), "bytes");
    assert_eq!(*source, digest_ref("bytes", &bytes));
    assert_eq!(publisher.object(sha_of(source).unwrap()).unwrap(), bytes);
    assert_eq!(publisher.object(ref_sha(session_ref)).unwrap(), canonical(&session));
    assert_eq!(records, expected);
}

#[test]
fn ps3_8_refuses_tampered_labels_before_writing() {
    let vector = vectors().iter().find(|v| text(v, "id") == "path-b-exchanged-labels").unwrap();
    let tampered = fixture(get(vector, "given")).write().unwrap();
    let (publisher, first) = first_generation();
    let disk = publisher.into_disk();
    let writes = disk.writes;
    let mut publisher = Publisher::new(disk);

    let result = publish(&mut publisher, "tampered", &tampered, model());
    assert!(matches!(result, Err(PublishError::Refused(refusal)) if refusal.code == CHECKPOINT_REPLAY));
    assert_eq!(publisher.active().unwrap(), Some(first));
    assert_eq!(publisher.into_disk().writes, writes);
}

#[test]
fn fp28_revalidates_package_before_writing() {
    #[derive(Default)]
    struct RefuseSecondReplay(Cell<usize>);

    impl Replay for RefuseSecondReplay {
        fn model_id(&self) -> &str {
            model().model_id()
        }

        fn expand_recipe(&self, steps: &Json) -> Result<Vec<i32>, Refusal> {
            model().expand_recipe(steps)
        }

        fn replay_from(&self, labels: Option<&[i32]>, events: &[&[i32]]) -> Result<ReplayedPath, Refusal> {
            let calls = self.0.get() + 1;
            self.0.set(calls);
            if calls == 2 {
                return Err(Refusal::new(CHECKPOINT_REPLAY));
            }
            model().replay_from(labels, events)
        }
    }

    // The fresh session has one checkpoint, so each validation calls replay once.
    let bytes = archive("fresh-session");
    let replay = RefuseSecondReplay::default();
    let mut publisher = Publisher::new(MemoryDisk::default());
    let result = publish(&mut publisher, "first", &bytes, &replay);
    assert!(matches!(result, Err(PublishError::Refused(refusal)) if refusal.code == CHECKPOINT_REPLAY));
    assert_eq!(replay.0.get(), 2);
    let disk = publisher.into_disk();
    assert_eq!(disk.writes, 0);
    assert!(disk.files.is_empty());
}

#[test]
fn f17_object_write_failure_keeps_previous_generation_and_allows_retry() {
    let bytes = archive("abandoned-branch");
    let (publisher, first) = first_generation();
    let mut disk = publisher.into_disk();
    disk.fault = Some(Fault::BeforeSwitch);
    let mut publisher = Publisher::new(disk);

    let failed = publish(&mut publisher, "second", &bytes, model());
    assert!(matches!(failed, Err(PublishError::NotPublished(_))));
    assert_eq!(publisher.active().unwrap(), Some(first));
    let retried = publish(&mut publisher, "second", &bytes, model()).unwrap();
    assert_eq!(publisher.active().unwrap(), Some(retried));
}

/// CT-PS3-11 (part: for a path B package, an object write failure keeps the previous generation and allows a retry, an
/// uncertain pointer switch is read back and reconciled before a retry, and a reused id for other bytes is refused; the
/// buffered-write-loss crash over `Publisher` runs in `c600-session/tests/persist_ps2.rs` with a migrated word; not run:
/// the buffered-write-loss crash on a path B package)
#[test]
fn f17_uncertain_switch_requires_readback_before_retry() {
    let bytes = archive("abandoned-branch");
    assert_eq!(UNKNOWN_OUTCOME, "PS3:unknown_outcome.import_publication");
    for written in [false, true] {
        let (publisher, first) = first_generation();
        let mut disk = publisher.into_disk();
        disk.fault = Some(Fault::Switch { written });
        let mut publisher = Publisher::new(disk);

        let failed = publish(&mut publisher, "second", &bytes, model());
        assert!(matches!(failed, Err(PublishError::UnknownOutcome)));
        assert!(matches!(reconcile(&mut publisher, "second", &bytes), Err(PublishError::UnknownOutcome)));

        let mut disk = publisher.into_disk();
        disk.fault = None;
        let mut publisher = Publisher::new(disk);
        assert_eq!(reconcile(&mut publisher, "second", &bytes).unwrap(), written);
        if !written {
            assert_eq!(publisher.active().unwrap(), Some(first));
            let retried = publish(&mut publisher, "second", &bytes, model()).unwrap();
            assert_eq!(publisher.active().unwrap(), Some(retried));
        }
    }
}

/// LP6-01: the switch's line is readable but no barrier on the pointer ever returns, so a crash can still discard it.
/// The CLI's readback after `UnknownOutcome` (`reconcile`) keeps the outcome unknown until a barrier returns; after
/// the crash the previous generation is the one that survived.
#[test]
fn f17_a_readable_pointer_that_never_synced_stays_unknown_until_a_barrier_returns() {
    let bytes = archive("abandoned-branch");
    for crash in [true, false] {
        let disk = MemDisk::new();
        let mut publisher = Publisher::new(disk.clone());
        let first = publish(&mut publisher, "first", &archive("fresh-session"), model()).unwrap();
        // A clean publication of the same package measures its writes; its last two are the append and its sync.
        let probe = MemDisk::new();
        let mut measured = Publisher::new(probe.clone());
        publish(&mut measured, "first", &archive("fresh-session"), model()).unwrap();
        let before = probe.writes();
        publish(&mut measured, "second", &bytes, model()).unwrap();
        let sync = disk.writes() + (probe.writes() - before) - 1;
        disk.fail_from(sync);

        let failed = publish(&mut publisher, "second", &bytes, model());
        assert!(matches!(failed, Err(PublishError::UnknownOutcome)));
        let pointer = disk.durable("active").unwrap();
        assert_ne!(Disk::read(&mut disk.clone(), "active").unwrap().unwrap(), pointer, "the new line is visible");
        assert!(matches!(reconcile(&mut publisher, "second", &bytes), Err(PublishError::UnknownOutcome)));

        if crash {
            disk.crash();
            disk.heal();
            let mut publisher = Publisher::new(disk.clone());
            assert!(!reconcile(&mut publisher, "second", &bytes).unwrap());
            assert_eq!(publisher.active().unwrap(), Some(first));
        } else {
            disk.heal();
            assert!(reconcile(&mut publisher, "second", &bytes).unwrap());
            assert_ne!(disk.durable("active").unwrap(), pointer, "the barrier made the switch durable");
        }
    }
}

#[test]
fn f17_reconcile_refuses_reused_id_for_different_bytes() {
    let bytes = archive("abandoned-branch");
    let (publisher, first) = first_generation();
    let mut disk = publisher.into_disk();
    disk.fault = Some(Fault::Switch { written: false });
    let mut publisher = Publisher::new(disk);
    assert!(matches!(publish(&mut publisher, "first", &bytes, model()), Err(PublishError::UnknownOutcome)));

    let mut disk = publisher.into_disk();
    disk.fault = None;
    let mut publisher = Publisher::new(disk);
    assert_eq!(publisher.active().unwrap(), Some(first));
    assert!(!reconcile(&mut publisher, "first", &bytes).unwrap());
}

#[test]
fn p1_reconcile_checks_package_digest_when_the_active_id_matches() {
    let original = archive("fresh-session");
    let different = archive("abandoned-branch");
    let mut publisher = Publisher::new(MemoryDisk::default());
    publish(&mut publisher, "x", &original, model()).unwrap();
    assert!(reconcile(&mut publisher, "x", &original).unwrap());
    assert!(!reconcile(&mut publisher, "x", &different).unwrap());
}

#[test]
fn ps3_9_second_import_keeps_the_previous_generation_available() {
    let (mut publisher, first) = first_generation();
    let records = records_of(&mut publisher, &first).unwrap();
    let second = publish(&mut publisher, "second", &archive("abandoned-branch"), model()).unwrap();

    assert_ne!(get(&first, "next"), get(&second, "next"));
    assert_eq!(publisher.active().unwrap().as_ref(), Some(&second));
    let previous = get(&second, "previous");
    assert_eq!(*previous, content_ref(&first));
    assert_eq!(publisher.object(sha_of(previous).unwrap()).unwrap(), canonical(&first));
    assert_eq!(records_of(&mut publisher, &first).unwrap(), records);
}

#[test]
fn kernel_replay_refuses_missing_assets() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/missing-model-assets");
    assert!(!path.exists());
    assert!(matches!(KernelReplay::load(&path), Err(refusal) if refusal.code == UNKNOWN_MODEL));
}
