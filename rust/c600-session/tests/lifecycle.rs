#![forbid(unsafe_code)]
mod common;

use c600_command::{
    draft_args, CommandLayer, Direction, Error, HeadlessFrames, JobOutput, Overlay, RecordValue, Secret, Shell, Status,
    Table,
};
use c600_kernel::{
    json::{self, Value},
    ProtectedSet,
};
use c600_session::{
    command_store::SessionDisk,
    disk::{Disk, FsDisk},
    JournalStore,
};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
};

struct Folder(PathBuf);
impl Folder {
    fn new(name: &str) -> Self {
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("life-{name}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Folder(path)
    }
    fn disk(&self) -> FsDisk {
        FsDisk::new(&self.0).unwrap()
    }
    fn journal(&self) -> Vec<u8> {
        fs::read(self.0.join("journal")).unwrap()
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn text(s: &str) -> Value {
    Value::String(s.into())
}
struct ThemeReader;
impl c600_command::Provenance for ThemeReader {
    fn check(&self, block: &[u8]) -> Result<(), c600_command::Error> {
        assert_eq!(block, b"block");
        Ok(())
    }
    fn admit(&self, block: &[u8]) -> Result<(), c600_command::Error> {
        self.check(block)
    }
}
fn args(row: &str) -> Value {
    let mut v = json::object([("session", text("s")), ("confirm", Value::Bool(true))]);
    if let Value::Object(fields) = &mut v {
        if row == "session.practice" {
            fields.insert("fixture".into(), text("test"));
        }
    }
    v
}
fn start(disk: Box<dyn Disk>) -> (CommandLayer<JournalStore>, Shell) {
    let store = JournalStore::create(disk).unwrap();
    let k = common::kernel();
    let secret = Secret::launch();
    (
        CommandLayer::new(k.clone(), Table::h08(), secret.clone(), store, "s", k.solved(), ProtectedSet::none()),
        Shell::new(secret, "solver"),
    )
}

#[test]
fn recover_both_redo_stacks_layout_live_state_protection_and_no_old_permissions() {
    let folder = Folder::new("redo");
    let (mut layer, mut shell) = start(Box::new(folder.disk()));
    let row = "session.new";
    let r = shell.invoke(&mut layer, row, args(row)).unwrap();
    assert!(matches!(r.status, Status::Completed(_)), "{:?}", r.status);
    let recipe = json::parse(br#"[{"kind":"word","moves":[1,2,3]}]"#).unwrap();
    let job = shell.invoke(&mut layer, "operation.preview", draft_args(&recipe)).unwrap().job.unwrap();
    layer.run_jobs();
    HeadlessFrames::new().present(&mut shell, &mut layer, job).unwrap();
    let commit =
        shell.invoke(&mut layer, "operation.execute", json::object([("preview", Value::Int(job as i64))])).unwrap();
    assert!(matches!(commit.status, Status::Committed(_)));
    let overlay = Overlay { module: "tools/design".into(), entry: "theme".into() };
    layer.set_provenance(Box::new(ThemeReader));
    layer.serve_row("theme.select", overlay).unwrap();
    for value in ["dawn", "dusk"] {
        let r = shell.invoke(&mut layer, "theme.select", json::object([("family", text("dawn"))])).unwrap();
        let job = r.job.unwrap();
        layer.take_program_job().unwrap();
        let record = RecordValue { payload: text(value), provenance: "block".into() };
        let output = JobOutput {
            value: Value::Null,
            views: vec![],
            records: [("design/theme".to_owned(), record)].into_iter().collect(),
        };
        let status = layer.finish_program_job_with(job, Ok(output)).unwrap().status;
        assert!(matches!(status, Status::Completed(_)), "{status:?}");
    }
    let hint = layer.layout_hint(Direction::Undo).unwrap().to_json();
    shell.invoke(&mut layer, "layout.undo", json::object([("hint", hint)])).unwrap();
    let lock = json::object([("orbits", Value::Array(vec![Value::Int(1)]))]);
    shell.invoke(&mut layer, "protection.orbit.set", lock).unwrap();
    let note = [("payload", text("mine")), ("provenance", text("block")), ("record", text("note"))];
    let note = shell.invoke(&mut layer, "workspace.set", json::object(note)).unwrap();
    assert!(matches!(note.status, Status::Completed(_)), "{:?}", note.status);
    let hint = layer.desk_hint(Direction::Undo).unwrap().to_json();
    shell.invoke(&mut layer, "desk.undo", json::object([("hint", hint), ("confirm", Value::Bool(true))])).unwrap();
    let mut pos = layer.position();
    assert_eq!((pos.moves.redo, pos.layout.redo, pos.desk.redo), (0, 1, 1));
    let labels = layer.snapshot().labels().to_vec();
    let stale = shell.prepare(&layer, "session.reset", args("session.reset")).unwrap();
    shell.invoke(&mut layer, "operation.preview", draft_args(&recipe)).unwrap();
    assert!(!layer.live_jobs().is_empty());
    drop(layer);
    let locked = SessionDisk::existing(&folder.0).unwrap();
    let before = folder.journal();
    let gate = locked.prepare();
    let store = JournalStore::open(Box::new(gate.clone())).unwrap();
    let mut reopened = CommandLayer::open(common::kernel(), Table::h08(), Secret::launch(), store).unwrap();
    assert_eq!(before, folder.journal());
    assert_ne!(pos.revision.epoch, reopened.revision().epoch);
    pos.revision.epoch = reopened.revision().epoch;
    gate.accept(pos.revision.epoch).unwrap();
    assert_eq!(pos, reopened.position());
    assert_eq!(reopened.snapshot().labels(), labels);
    assert_eq!(reopened.record("design/theme").unwrap().payload, text("dawn"));
    assert_eq!(reopened.protected().orbits(), &[1]);
    assert!(reopened.live_jobs().is_empty() && reopened.preview().is_none());
    assert_eq!(shell.send(&mut reopened, stale).status.code(), Some(c600_command::code::EPOCH_CHANGED));
    for frame in c600_session::journal::scan(&folder.journal()).payloads {
        let value = json::parse(&frame).unwrap();
        for key in ["time", "timestamp", "clock", "secret", "token"] {
            assert!(value.get(key).is_none() && value.get("transaction").and_then(|t| t.get(key)).is_none());
        }
    }
}

// Fail the nth write on a real session, then allow the store's rollback and sync.
struct Interrupt(FsDisk, Arc<AtomicUsize>);
impl Interrupt {
    fn next(&self) -> io::Result<()> {
        if self.1.fetch_sub(1, Ordering::SeqCst) == 1 {
            return Err(io::Error::other("interrupted"));
        }
        Ok(())
    }
}
impl Disk for Interrupt {
    fn lock(&mut self) -> io::Result<()> {
        self.0.lock()
    }
    fn read(&mut self, n: &str) -> io::Result<Option<Vec<u8>>> {
        self.0.read(n)
    }
    fn create(&mut self, n: &str, b: &[u8]) -> io::Result<()> {
        self.next()?;
        self.0.create(n, b)
    }
    fn sync(&mut self, n: &str) -> io::Result<()> {
        self.next()?;
        self.0.sync(n)
    }
    fn truncate(&mut self, n: &str, len: u64) -> io::Result<()> {
        self.next()?;
        self.0.truncate(n, len)
    }
    fn append(&mut self, n: &str, b: &[u8]) -> io::Result<()> {
        if let Err(e) = self.next() {
            self.0.append(n, &b[..b.len() / 2])?;
            return Err(e);
        }
        self.0.append(n, b)
    }
}

/// W14: every failure of the storage has one code, so its sentence says which one it was, in the system's own words.
#[track_caller]
fn said_why(error: &Error, what: &str) {
    assert_eq!(error.code, c600_session::code::DISK_FULL, "{what}");
    assert!(error.detail.ends_with(": interrupted"), "{what}: {}", error.detail);
}

#[test]
fn interrupted_genesis_action_and_opening_epoch_never_publish_a_partial_action() {
    for n in 1..=4 {
        let folder = Folder::new("start");
        let disk = Interrupt(folder.disk(), Arc::new(AtomicUsize::new(n)));
        let (layer, _) = start(Box::new(disk));
        assert!(layer.recovery().is_some());
        drop(layer);
        assert!(JournalStore::inspect(Box::new(folder.disk())).is_err());
    }
    for row in ["session.new", "session.practice", "session.reset", "session.resume"] {
        for n in 1..=if matches!(row, "session.resume" | "session.reset") { 2 } else { 4 } {
            let folder = Folder::new("action");
            let count = Arc::new(AtomicUsize::new(usize::MAX));
            let disk = Interrupt(folder.disk(), count.clone());
            let lock = SessionDisk::lock_disk(Box::new(disk)).unwrap();
            let (mut layer, mut shell) = start(Box::new(lock.clone()));
            if row == "session.reset" {
                let word = json::parse(br#"[{"kind":"word","moves":[1]}]"#).unwrap();
                let job = shell.invoke(&mut layer, "operation.preview", draft_args(&word)).unwrap().job.unwrap();
                layer.run_jobs();
                HeadlessFrames::new().present(&mut shell, &mut layer, job).unwrap();
                let args = json::object([("preview", Value::Int(job as i64))]);
                assert!(matches!(
                    shell.invoke(&mut layer, "operation.execute", args).unwrap().status,
                    Status::Committed(_)
                ));
            }
            let before = folder.journal();
            count.store(n, Ordering::SeqCst);
            if row == "session.resume" {
                drop(layer);
                let gate = lock.prepare();
                let store = JournalStore::open(Box::new(gate.clone())).unwrap();
                let reopened = CommandLayer::open(common::kernel(), Table::h08(), Secret::launch(), store).unwrap();
                said_why(&gate.accept(reopened.revision().epoch).unwrap_err(), &format!("{row} {n}"));
            } else {
                let pos = layer.position();
                let r = shell.invoke(&mut layer, row, args(row)).unwrap();
                let Status::Failed(why) = &r.status else { panic!("{row} {n}: {:?}", r.status) };
                said_why(why, &format!("{row} {n}"));
                assert_eq!(layer.position(), pos);
            }
            assert_eq!(before, folder.journal());
            assert_eq!(lock.inspect().unwrap().transactions.len(), usize::from(row == "session.reset"));
        }
    }
}

#[test]
fn exclusive_even_across_processes_and_torn_tail_readable_without_repair() {
    const CHILD: &str = "C600_LIFECYCLE_LOCK_CHILD";
    if let Some(name) = std::env::var_os(CHILD) {
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        assert!(matches!(SessionDisk::existing(&path),Err(e) if e.code==c600_session::code::SESSION_LOCKED));
        return;
    }
    let folder = Folder::new("lock");
    let (layer, _) = start(Box::new(folder.disk()));
    let bytes = folder.journal();
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .env(CHILD, folder.0.file_name().unwrap())
        .args(["--exact", "exclusive_even_across_processes_and_torn_tail_readable_without_repair"])
        .output()
        .unwrap();
    assert!(child.status.success(), "{}", String::from_utf8_lossy(&child.stdout));
    assert_eq!(bytes, folder.journal());
    drop(layer);
    let mut disk = folder.disk();
    disk.append("journal", &bytes[..7]).unwrap();
    let torn = folder.journal();
    let history = JournalStore::inspect(Box::new(disk)).unwrap();
    assert!(history.damaged.is_some());
    assert_eq!(history.genesis.digest, common::kernel().solved().digest());
    assert_eq!(torn, folder.journal());
}

#[test]
fn reopen_drops_overlay_permissions_presented_preview_and_rotates_secret() {
    let folder = Folder::new("perms");
    let old_secret = Secret::fixed([42; 32]);
    let store = JournalStore::create(Box::new(folder.disk())).unwrap();
    let k = common::kernel();
    let mut layer =
        CommandLayer::new(k.clone(), Table::h08(), old_secret.clone(), store, "s", k.solved(), ProtectedSet::none());
    let mut shell = Shell::new(old_secret.clone(), "solver");

    // Register an overlay row and serve theme.select, plus build & present a preview.
    let overlay = Overlay { module: "tools/design".into(), entry: "theme".into() };
    layer.set_provenance(Box::new(ThemeReader));
    layer.serve_row("theme.select", overlay.clone()).unwrap();
    layer
        .register_overlay(
            "tool.m.go",
            c600_command::Kind::Query,
            &[],
            Overlay { module: "m".into(), entry: "go".into() },
        )
        .unwrap();
    use c600_command::{Grant, Kind, Registration};
    let file = Overlay { module: "m".into(), entry: "save".into() };
    layer
        .register_overlay_with(
            "tool.m.save",
            Kind::File,
            &[],
            file.clone(),
            Registration::default().granting(Grant::File),
        )
        .unwrap();
    assert!(layer.table().row("tool.m.save").unwrap().grants.contains(&Grant::File));
    let recipe = json::parse(br#"[{"kind":"word","moves":[1,2]}]"#).unwrap();
    let job = shell.invoke(&mut layer, "operation.preview", draft_args(&recipe)).unwrap().job.unwrap();
    layer.run_jobs();
    HeadlessFrames::new().present(&mut shell, &mut layer, job).unwrap();
    assert!(layer.preview().is_some(), "preview must be live before drop");
    drop(layer);

    // Reopen with a rotated secret.
    let locked = SessionDisk::existing(&folder.0).unwrap();
    let gate = locked.prepare();
    let store = JournalStore::open(Box::new(gate.clone())).unwrap();
    let new_secret = Secret::fixed([99; 32]);
    let mut reopened = CommandLayer::open(common::kernel(), Table::h08(), new_secret, store).unwrap();
    gate.accept(reopened.revision().epoch).unwrap();

    // Old preview is gone.
    assert!(reopened.preview().is_none(), "presented preview must not survive reopen");
    assert!(reopened.table().row("tool.m.save").is_none());
    assert_eq!(
        reopened.register_overlay("tool.m.save", Kind::File, &[], file).unwrap_err().code,
        c600_command::code::OVERLAY_ROW_KIND
    );
    // Old overlay permissions/rows are gone.
    let mut new_shell = Shell::new(Secret::fixed([99; 32]), "solver2");
    assert_eq!(
        new_shell.invoke(&mut reopened, "tool.m.go", json::object([])).unwrap_err().code,
        c600_command::code::UNKNOWN_ROW
    );
    reopened
        .register_overlay_with(
            "tool.m.save",
            Kind::Query,
            &[],
            Overlay { module: "m".into(), entry: "save".into() },
            Registration::default(),
        )
        .unwrap();
    assert!(reopened.table().row("tool.m.save").unwrap().grants.is_empty());
    assert_eq!(
        new_shell
            .invoke(&mut reopened, "theme.select", json::object([("family", text("dawn"))]))
            .unwrap()
            .status
            .code(),
        Some(c600_command::code::ROW_NOT_BUILT)
    );
    // A token minted with the NEW epoch under the OLD secret fails authentication (TOKEN_INVALID, not EPOCH_CHANGED).
    let mut old_shell = Shell::new(old_secret, "old");
    let forged = old_shell.prepare(&reopened, "session.reset", args("session.reset")).unwrap();
    assert_eq!(forged.epoch, reopened.revision().epoch);
    assert_eq!(
        reopened.invoke(&c600_command::Caller::Shell, forged).status.code(),
        Some(c600_command::code::TOKEN_INVALID)
    );
}

#[test]
fn partial_append_without_rollback_leaves_fate_unknown_and_crash_recovers_cleanly() {
    use c600_session::disk::{Fault, MemDisk};

    // Table over write indices where the failing write is a partial append AND rollback also fails (fail_from).
    for n in 0..4u64 {
        let disk = MemDisk::new();
        disk.fail_write(n, Fault::Partial(7));
        disk.fail_from(n + 1);
        let store = JournalStore::create(Box::new(disk.clone())).unwrap();
        let k = common::kernel();
        let secret = Secret::launch();
        let layer = CommandLayer::new(k.clone(), Table::h08(), secret, store, "s", k.solved(), ProtectedSet::none());
        assert!(layer.recovery().is_some(), "genesis write {n} failure must enter recovery");
        drop(layer);
        disk.crash();
        assert!(JournalStore::inspect(Box::new(disk.clone())).is_err());
    }

    for row in ["session.new", "session.reset", "session.practice"] {
        // Measure total writes for this action on a clean disk.
        let probe = MemDisk::new();
        let (mut layer, mut shell) = start(Box::new(probe.clone()));
        if row == "session.reset" {
            let word = json::parse(br#"[{"kind":"word","moves":[1]}]"#).unwrap();
            let job = shell.invoke(&mut layer, "operation.preview", draft_args(&word)).unwrap().job.unwrap();
            layer.run_jobs();
            HeadlessFrames::new().present(&mut shell, &mut layer, job).unwrap();
            shell.invoke(&mut layer, "operation.execute", json::object([("preview", Value::Int(job as i64))])).unwrap();
        }
        let base_writes = probe.writes();
        let r = shell.invoke(&mut layer, row, args(row)).unwrap();
        assert!(matches!(r.status, Status::Completed(_) | Status::Committed(_)));
        // The last write is the action's note, which decides nothing (tests/notes.rs).
        let action_writes = probe.writes() - base_writes - 1;
        drop(layer);

        for offset in 0..action_writes {
            let disk = MemDisk::new();
            let (mut layer, mut shell) = start(Box::new(disk.clone()));
            if row == "session.reset" {
                let word = json::parse(br#"[{"kind":"word","moves":[1]}]"#).unwrap();
                let job = shell.invoke(&mut layer, "operation.preview", draft_args(&word)).unwrap().job.unwrap();
                layer.run_jobs();
                HeadlessFrames::new().present(&mut shell, &mut layer, job).unwrap();
                shell
                    .invoke(&mut layer, "operation.execute", json::object([("preview", Value::Int(job as i64))]))
                    .unwrap();
            }
            let expected_txns = usize::from(row == "session.reset");
            let w = disk.writes() + offset;
            disk.fail_write(w, Fault::Partial(7));
            disk.fail_from(w + 1);
            let r = shell.invoke(&mut layer, row, args(row)).unwrap();
            if offset + 2 >= action_writes {
                assert!(matches!(r.status, Status::UnknownOutcome), "{row} offset {offset}: {:?}", r.status);
                assert_eq!(layer.recovery().unwrap().code, c600_command::code::COMMIT_FATE);
            } else {
                // The earlier writes are objects. They cannot have published a transaction.
                assert!(matches!(r.status, Status::Failed(_)), "{row} offset {offset}: {:?}", r.status);
                assert!(layer.recovery().is_none());
            }
            drop(layer);
            // Crash keeping partial bytes on journal (no rollback ran).
            disk.crash_keeping("journal", 7);
            let reopened = JournalStore::open(Box::new(disk.clone())).unwrap();
            let restored = CommandLayer::open(common::kernel(), Table::h08(), Secret::launch(), reopened).unwrap();
            assert!(restored.recovery().is_none(), "{row} offset {offset}: {:?}", restored.recovery());
            assert_eq!(restored.position().order, expected_txns as u64, "{row} offset {offset}");
        }
    }
}

#[test]
fn missing_lock_file_next_to_journal_is_reported_as_locked() {
    let folder = Folder::new("nolock");
    let (layer, _) = start(Box::new(folder.disk()));
    drop(layer);
    fs::remove_file(folder.0.join("lock")).unwrap();
    let err = SessionDisk::existing(&folder.0).err().expect("missing lock next to journal must refuse");
    assert_eq!(err.code, c600_session::code::SESSION_LOCKED, "expected SESSION_LOCKED, got: {err:?}");
}

/// W13: with Jumble on and after it, an exit writes the session's log as at any other time, with the unsaved draft in it.
#[test]
fn live_jumble_exit_writes_the_log_with_a_dirty_draft() {
    use c600_command::{DocumentKind, Documents};
    use c600_session::documents::{DocumentStore, MemFiles};
    for rows in [&["jumble.on"][..], &["jumble.on", "jumble.off"]] {
        let folder = Folder::new("jumble-docs");
        let (mut layer, mut shell) = start(Box::new(folder.disk()));
        let files = MemFiles::new();
        let mut docs = DocumentStore::new(
            common::kernel(),
            Table::h08(),
            layer.store().history_reader(),
            Box::new(files.clone()),
            "solve.c600log",
        );
        docs.set_preferences(Some(r#"{"theme":"mine"}"#.into()));
        let draft = docs.create(DocumentKind::Script).unwrap();
        docs.edit(draft.get("document").unwrap().as_str().unwrap(), b"// dirty draft").unwrap();
        layer.enable_journal_exit();
        layer.set_documents(Box::new(docs));
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let ctx = Arc::new(c600_jumble::Context::load(&repo.join("assets")).unwrap());
        let record = json::parse(&fs::read(repo.join("research/jumbling/fixtures/wj-I_a.json")).unwrap()).unwrap();
        let menu = c600_jumble::twist::Menu::from_record(&ctx, record.get("menu").unwrap()).unwrap();
        layer.pin_menu(ctx, menu).unwrap();
        for row in rows {
            let rev = layer.revision().to_json();
            let change = shell.invoke(&mut layer, row, json::object([("revision", rev)])).unwrap();
            assert!(matches!(change.status, Status::Committed(_)));
        }
        let exit = shell.invoke(&mut layer, "app.exit", json::object([])).unwrap();
        assert!(matches!(exit.status, Status::Completed(_)), "{rows:?}: {:?}", exit.status);
        let log = c600_log::read(&files.get("solve.c600log").expect("the log")).unwrap();
        let jumble = log.solve.jumble.expect("the steps with Jumble on");
        assert_eq!((jumble.steps.len(), jumble.saved.is_some()), (rows.len(), rows.len() == 1));
        let [draft] = &log.documents[..] else { panic!("{:?}", log.documents) };
        assert_eq!((draft.dirty, &draft.contents[..]), (true, &b"// dirty draft"[..]));
    }
}

/// K2 P3: a host that lets the journal keep a session without a log exits when nothing is unsaved, and writes no log. Such a
/// session is one whose log would be larger than any reader takes (W13).
#[test]
fn a_session_without_a_log_exits_by_the_journal_once_no_document_is_unsaved() {
    use c600_command::{DocumentKind, Documents};
    use c600_session::documents::{DocumentStore, MemFiles, SharedDocuments};
    let folder = Folder::new("jumble-journal-exit");
    let (mut layer, mut shell) = start(Box::new(folder.disk()));
    let files = MemFiles::new();
    let history = layer.store().history_reader();
    let mut docs =
        DocumentStore::new(common::kernel(), Table::h08(), history, Box::new(files.clone()), "solve.c600log");
    docs.exit_by_journal();
    docs.set_preferences(Some(Value::String("x".repeat(c600_log::wire::RECORD_DECODED)).canonical()));
    let draft = docs.create(DocumentKind::Script).unwrap().get("document").unwrap().as_str().unwrap().to_owned();
    docs.edit(&draft, b"// unsaved").unwrap();
    let docs = SharedDocuments::new(docs);
    layer.set_documents(Box::new(docs.clone()));
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let ctx = Arc::new(c600_jumble::Context::load(&repo.join("assets")).unwrap());
    let record = json::parse(&fs::read(repo.join("research/jumbling/fixtures/wj-I_a.json")).unwrap()).unwrap();
    let menu = c600_jumble::twist::Menu::from_record(&ctx, record.get("menu").unwrap()).unwrap();
    layer.pin_menu(ctx, menu).unwrap();
    let on = json::object([("revision", layer.revision().to_json())]);
    assert!(matches!(shell.invoke(&mut layer, "jumble.on", on).unwrap().status, Status::Committed(_)));
    let exit = shell.invoke(&mut layer, "app.exit", json::object([])).unwrap();
    let Status::Refused(error) = exit.status else { panic!("{:?}", exit.status) };
    assert_eq!(error.code, c600_command::code::CONFIRMATION_REQUIRED);
    assert!(error.detail.contains("unsaved documents (1)"), "{}", error.detail);
    docs.with(|store| store.close(&draft, true)).unwrap();
    let exit = shell.invoke(&mut layer, "app.exit", json::object([])).unwrap();
    assert!(matches!(exit.status, Status::Completed(_)), "{:?}", exit.status);
    assert!(files.get("solve.c600log").is_none());
}

#[test]
fn app_exit_works_after_live_jumble_on_without_session_resume() {
    let folder = Folder::new("jumble-exit");
    let (mut layer, mut shell) = start(Box::new(folder.disk()));
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let ctx = Arc::new(c600_jumble::Context::load(&repo.join("assets")).unwrap());
    let record = json::parse(&fs::read(repo.join("research/jumbling/fixtures/wj-I_a.json")).unwrap()).unwrap();
    let menu = c600_jumble::twist::Menu::from_record(&ctx, record.get("menu").unwrap()).unwrap();
    layer.pin_menu(ctx, menu).unwrap();
    let rev = layer.revision().to_json();
    let on = shell.invoke(&mut layer, "jumble.on", json::object([("revision", rev)])).unwrap();
    assert!(matches!(on.status, Status::Committed(_)));
    let missing = shell.invoke(&mut layer, "app.exit", json::object([])).unwrap();
    assert_eq!(missing.status.code(), Some(c600_command::code::ROW_NOT_BUILT));
    layer.enable_journal_exit();
    let exit = shell.invoke(&mut layer, "app.exit", json::object([])).unwrap();
    assert!(matches!(exit.status, Status::Completed(_)), "{:?}", exit.status);
}

#[test]
fn read_only_disk_reads_without_lock_and_forbids_writes() {
    let folder = Folder::new("readonly-disk");
    let (mut layer, mut shell) = start(Box::new(folder.disk()));
    shell.invoke(&mut layer, "session.new", args("session.new")).unwrap();
    // Keep the live lock held while reading through `SessionDisk::read_only`.
    let mut ro = SessionDisk::read_only(&folder.0).unwrap();
    let history = ro.inspect().unwrap();
    assert_eq!(history.transactions.len(), 1);
    assert!(ro.append("journal", b"x").is_err());
    assert!(ro.create("objects/test", b"x").is_err());
    assert!(ro.truncate("journal", 0).is_err());
    assert!(ro.sync("journal").is_err());
    drop(layer);
    fs::remove_file(folder.0.join("lock")).unwrap();
    assert_eq!(SessionDisk::read_only(&folder.0).unwrap().inspect().unwrap().transactions.len(), 1);
    assert!(!folder.0.join("lock").exists());
}
