//! Source/fixture evidence for the imported head as a live undo boundary (PS3.8, FP.28, CT-PS3-12, F19).

#[allow(dead_code)]
mod common;

use std::path::Path;
use std::sync::{Arc, OnceLock};

use c600_command::{
    code, draft_args, ActionHint, CommandLayer, Completion, CompletionKind, Direction, EntryKind, HeadlessFrames,
    Invocation, Receipt, Secret, Shell, Status, Table, PARTIAL_UNDO_ROW, ROLLBACK_ROW,
};
use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};
use c600_kernel::{Kernel, ProtectedSet, Snapshot};
use c600_migrate::{package, publish::publish};
use c600_session::disk::MemDisk;
use c600_session::persist::codec::{content_ref, read_canonical, sha_of, Json};
use c600_session::persist::codes::{DIGEST, FORMAT};
use c600_session::persist::migrate::{ImportedHead, PublishError, Publisher};
use c600_session::persist::Refusal;
use c600_session::JournalStore;

use common::{fixture, get, model, text};

const SECRET: [u8; 32] = [7; 32];

fn kernel() -> Arc<Kernel> {
    static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    Arc::clone(KERNEL.get_or_init(|| {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        Arc::new(Kernel::load(&assets).expect("the Full model loads"))
    }))
}

fn published() -> (MemDisk, Publisher<MemDisk>, Vec<u8>) {
    let bytes = fixture(&Json::object([("fixture", Json::text("abandoned-branch")), ("raw_copy", Json::Bool(false))]))
        .write()
        .expect("the archive fixture");
    let disk = MemDisk::new();
    let mut publisher = Publisher::new(disk.clone());
    publish(&mut publisher, "f19", &bytes, model()).expect("publish the archive");
    (disk, publisher, bytes)
}

fn read_head(publisher: &mut Publisher<MemDisk>) -> ImportedHead {
    let result = publisher
        .imported_head(&kernel(), &|source| Ok(package::read(source, model())?.checkpoints[0].labels.to_vec()));
    match result {
        Ok(Some(head)) => head,
        Ok(None) => panic!("expected an active publication"),
        Err(error) => panic!("the imported head does not read: {error:?}"),
    }
}

fn word(letters: &[i64]) -> Value {
    json::parse(format!(r#"[{{"kind": "word", "moves": {letters:?}}}]"#).as_bytes()).unwrap()
}

struct Fixture {
    layer: CommandLayer<JournalStore>,
    shell: Shell,
    frames: HeadlessFrames,
}

fn create(disk: &MemDisk, head: Snapshot) -> Fixture {
    let store = JournalStore::create(Box::new(disk.clone())).expect("an empty disk takes a session");
    let layer =
        CommandLayer::new(kernel(), Table::h08(), Secret::fixed(SECRET), store, "f19", head, ProtectedSet::none());
    assert!(layer.recovery().is_none(), "{:?}", layer.recovery());
    Fixture { layer, shell: Shell::new(Secret::fixed(SECRET), "shell"), frames: HeadlessFrames::new() }
}

fn reopen(disk: &MemDisk, secret: [u8; 32]) -> Fixture {
    disk.end_holder();
    let store = JournalStore::open(Box::new(disk.clone())).expect("the journal opens");
    let layer = match CommandLayer::open(kernel(), Table::h08(), Secret::fixed(secret), store) {
        Ok(layer) => layer,
        Err(error) => panic!("the session does not reopen: {error:?}"),
    };
    assert!(layer.recovery().is_none(), "{:?}", layer.recovery());
    Fixture { layer, shell: Shell::new(Secret::fixed(secret), "shell"), frames: HeadlessFrames::new() }
}

fn live_at_imported_head() -> (MemDisk, Fixture, Snapshot) {
    let (_, mut publisher, _) = published();
    let head = read_head(&mut publisher).state;
    drop(publisher);
    let disk = MemDisk::new();
    let live = create(&disk, head.clone());
    (disk, live, head)
}

fn assert_snapshot(actual: &Snapshot, expected: &Snapshot) {
    assert_eq!(actual.digest(), expected.digest());
    assert_eq!(actual.labels(), expected.labels());
}

impl Fixture {
    /// Previews `recipe`, runs the job and presents the preview; returns the preview receipt and its ID.
    fn preview(&mut self, recipe: &Value) -> (Receipt, u64) {
        let receipt = self.shell.invoke(&mut self.layer, "operation.preview", draft_args(recipe)).unwrap();
        let Status::Running(id) = receipt.status else { panic!("preview not admitted: {:?}", receipt.status) };
        assert_eq!(self.layer.run_jobs(), 1);
        let done = self.layer.outcome(&receipt.command, &receipt.request).unwrap();
        assert!(matches!(done.status, Status::Completed(Completion { kind: CompletionKind::PreviewReady, .. })));
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        (done, id)
    }

    /// Previews, presents and commits `recipe`; returns the commit's envelope and receipt.
    fn commit(&mut self, recipe: &Value) -> (Invocation, Receipt) {
        let (_, id) = self.preview(recipe);
        let args = json::object([("preview", Value::Int(id as i64))]);
        let press = self.shell.prepare(&self.layer, "operation.execute", args).unwrap();
        let receipt = self.shell.send(&mut self.layer, press.clone());
        assert!(matches!(receipt.status, Status::Committed(_)), "{:?}", receipt.status);
        (press, receipt)
    }

    fn step(&mut self, direction: Direction, confirm: bool) -> Receipt {
        let hint = self.layer.undo_hint(direction).expect("an eligible target");
        let row = if direction == Direction::Undo { "session.undo" } else { "session.redo" };
        let mut args = vec![("hint", hint.to_json())];
        if confirm {
            args.push(("confirm", Value::Bool(true)));
        }
        let args = Value::Object(args.into_iter().map(|(k, v)| (k.to_owned(), v)).collect());
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    fn assert_at_head(&self, head: &Snapshot) {
        assert_snapshot(self.layer.snapshot(), head);
        assert!(self.layer.undo_hint(Direction::Undo).is_none());
        assert_eq!(self.layer.availability("session.undo").unwrap_err().code, code::UNDO_SUPERSEDED);
    }

    fn undo_to_head(&mut self, head: &Snapshot) {
        let receipt = self.step(Direction::Undo, false);
        assert!(matches!(receipt.status, Status::Committed(_)), "{:?}", receipt.status);
        self.assert_at_head(head);
        assert!(self.layer.undo_hint(Direction::Redo).is_some());
    }

    fn commit_and_undo(&mut self, head: &Snapshot) {
        self.commit(&word(&[6]));
        assert_ne!(self.layer.snapshot().digest(), head.digest());
        self.undo_to_head(head);
    }
}

fn check_reopens(disk: &MemDisk, mut live: Fixture, head: &Snapshot) {
    live.commit(&word(&[5]));
    let moved = live.layer.snapshot().clone();
    assert_ne!(moved.digest(), head.digest());
    drop(live);

    let mut live = reopen(disk, [9; 32]);
    assert_snapshot(live.layer.snapshot(), &moved);
    live.undo_to_head(head);
    drop(live);

    let mut live = reopen(disk, [10; 32]);
    live.assert_at_head(head);
    assert!(live.layer.undo_hint(Direction::Redo).is_some());
    live.commit_and_undo(head);
}

#[test]
fn ps3_8_the_imported_head_is_the_published_checkpoint() {
    let (_, mut publisher, bytes) = published();
    let head = read_head(&mut publisher);
    let archive = package::read(&bytes, model()).unwrap();
    let state = get(get(&head.record, "payload"), "state");
    assert_eq!(Some(head.state.digest()), sha_of(get(state, "digest")));
    assert_eq!(head.state.digest(), text(&archive.manifest, "head_state_hash"));
    assert_eq!(head.state.digest(), sha256_hex(archive.checkpoints[0].labels));
    assert_eq!(get(&head.meta, "next"), &content_ref(&head.record));
    assert_eq!(publisher.active().unwrap(), Some(head.meta));
}

#[test]
fn ps3_8_labels_that_are_not_the_published_heads_are_refused() {
    let (disk, mut publisher, bytes) = published();
    let writes = disk.writes();
    let kernel = kernel();
    let wrong =
        publisher.imported_head(&kernel, &|source| Ok(package::read(source, model())?.checkpoints[1].labels.to_vec()));
    assert!(matches!(wrong, Err(PublishError::Refused(error)) if error.code == DIGEST));

    let refusal = Refusal::new(FORMAT);
    let refused = publisher.imported_head(&kernel, &|source| {
        assert_eq!(source, bytes);
        Err(refusal.clone())
    });
    assert!(matches!(refused, Err(PublishError::Refused(error)) if error == refusal));
    assert_eq!(disk.writes(), writes);
}

#[test]
fn ct_ps3_12_undo_is_unavailable_at_the_imported_head() {
    let (_, live, head) = live_at_imported_head();
    live.assert_at_head(&head);
    for row in [PARTIAL_UNDO_ROW, ROLLBACK_ROW] {
        assert_eq!(live.layer.availability(row).unwrap_err().code, code::UNDO_SUPERSEDED, "{row}");
    }
    let page = live.layer.journal(None, 10, None).unwrap();
    assert!(page.next.is_none());
    assert_eq!(page.entries.len(), 1);
    assert_eq!(page.entries[0].kind, EntryKind::Start);
    assert!(!page.entries[0].solved);
    assert_eq!(live.layer.revision().digest, head.digest());
}

#[test]
fn ct_ps3_12_one_move_undoes_exactly_to_the_imported_head_and_stops() {
    let (_, mut live, head) = live_at_imported_head();
    live.commit_and_undo(&head);
}

/// CT-PS3-12 (part: with the other `ct_ps3_12` tests here, once a host has made the imported head a live session's
/// root, undo is unavailable at it, one 1.0 move undoes exactly to it and stops, and both hold after reopening, in the
/// store and through the shell; not run: the product's import-to-live-session handoff, which does not exist yet: this
/// fixture builds the live session itself, on a separate empty journal with `ProtectedSet::none()`, so opening an
/// actual publication through a product session entry point, with its journal created and a nonempty protection set
/// restored, is not covered (LP6-15))
#[test]
fn ct_ps3_12_the_boundary_holds_after_reopening() {
    let (disk, live, head) = live_at_imported_head();
    check_reopens(&disk, live, &head);
}

#[test]
fn f19_live_edits_leave_the_publication_and_its_archive_unchanged() {
    let (publication, mut publisher, bytes) = published();
    let writes = publication.writes();
    let pointer = publication.durable("active");
    let ImportedHead { meta, state: head, .. } = read_head(&mut publisher);
    drop(publisher);

    let disk = MemDisk::new();
    let mut live = create(&disk, head.clone());
    live.commit_and_undo(&head);
    check_reopens(&disk, live, &head);

    let mut publisher = Publisher::new(publication.clone());
    assert_eq!(publication.durable("active"), pointer);
    assert_eq!(publisher.active().unwrap(), Some(meta));
    assert_eq!(publisher.object(&sha256_hex(&bytes)).unwrap(), bytes);
    assert_eq!(publication.writes(), writes);
}

fn assert_start_refuses_undo(live: &mut Fixture, head: &Snapshot) {
    let before = live.layer.snapshot().clone();
    assert_snapshot(&before, head);
    let hint = ActionHint { order: 0, target: 0 };
    let args = json::object([("hint", hint.to_json())]);
    let receipt = live.shell.invoke(&mut live.layer, "session.undo", args).unwrap();
    assert!(
        matches!(&receipt.status, Status::Refused(error) if error.code == code::UNDO_SUPERSEDED),
        "{:?}",
        receipt.status
    );
    assert_snapshot(live.layer.snapshot(), &before);
    let page = live.layer.journal(None, 10, None).unwrap();
    assert!(page.next.is_none());
    assert_eq!(page.entries.len(), 1);
    assert_eq!(page.entries[0].kind, EntryKind::Start);
}

#[test]
fn ct_ps3_12_the_shell_refuses_undo_at_the_imported_head_even_after_reopening() {
    let (_, mut publisher, bytes) = published();
    let archive = package::read(&bytes, model()).unwrap();
    assert!(archive.checkpoints.len() > 1);
    let head = read_head(&mut publisher).state;
    let disk = MemDisk::new();
    let mut live = create(&disk, head.clone());
    assert_start_refuses_undo(&mut live, &head);
    drop(live);

    let mut live = reopen(&disk, [9; 32]);
    assert_start_refuses_undo(&mut live, &head);
}

#[test]
fn ps3_8_reading_the_imported_head_leaves_every_publication_object_unchanged() {
    let (disk, mut publisher, _) = published();
    let pointer = disk.durable("active").expect("the durable pointer");
    let meta = publisher.active().unwrap().expect("the active publication");
    let meta_ref = content_ref(&meta);
    let meta_sha = sha_of(&meta_ref).unwrap();
    let archive_sha = sha_of(get(&meta, "archive")).unwrap();
    let archive = read_canonical(&publisher.object(archive_sha).unwrap()).unwrap();
    let Json::List(entries) = get(&archive, "objects") else { panic!("the archive object list") };
    // This fresh publication stores the metadata, archive index and every object in the index.
    let objects: Vec<_> = entries
        .iter()
        .map(|entry| sha_of(entry).unwrap())
        .chain([meta_sha, archive_sha])
        .map(|sha| {
            let name = format!("objects/{sha}");
            let bytes = disk.durable(&name).expect("a durable publication object");
            (name, bytes)
        })
        .collect();
    let writes = disk.writes();

    read_head(&mut publisher);

    assert_eq!(disk.writes(), writes);
    assert_eq!(disk.durable("active"), Some(pointer));
    for (name, bytes) in objects {
        assert_eq!(disk.durable(&name), Some(bytes), "{name}");
    }
}
