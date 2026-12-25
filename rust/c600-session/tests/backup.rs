//! P9. Only fresh sessions in the test target directory. Reopen through the strict pending epoch path.
mod common;
use c600_command::{
    code, draft_args, CommandLayer, Direction, Error, Fate, HeadlessFrames, JobOutput, Overlay, PlaybackState,
    Provenance, RecordValue, Recorder, Recording, Secret, Shell, Status, Store, Table, JUMBLE_OFF_ROW, JUMBLE_ON_ROW,
    MACRO_SAVE_ROW, PARTIAL_UNDO_ROW, ROLLBACK_ROW,
};
use c600_jumble::{twist::Menu, Context};
use c600_kernel::{
    json::{self, object, Value},
    ProtectedSet,
};
use c600_session::{
    command_store::SessionDisk,
    disk::FsDisk,
    journal,
    persist::{
        backup::{Backup, BackupDisk, Folder, Fs, Phase, Stream},
        codec::{self, Json},
        codes, zip,
    },
    JournalStore,
};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, OnceLock,
    },
};

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        static NUMBER: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::current_exe().unwrap().parent().unwrap().join(format!(
            "test-backup-{}-{}",
            std::process::id(),
            NUMBER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
    fn empty(&self, name: &str) -> PathBuf {
        let folder = self.file(name);
        fs::create_dir(&folder).unwrap();
        folder
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap()
    }
}
fn text(s: &str) -> Value {
    Value::String(s.into())
}
fn word(moves: &[i64]) -> Value {
    Value::Array(vec![object([
        ("kind", text("word")),
        ("moves", Value::Array(moves.iter().copied().map(Value::Int).collect())),
    ])])
}
fn secret() -> Secret {
    Secret::fixed([8; 32])
}
fn run() -> AtomicBool {
    AtomicBool::new(false)
}
fn ctx() -> Arc<Context> {
    static CTX: OnceLock<Arc<Context>> = OnceLock::new();
    CTX.get_or_init(|| Arc::new(Context::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")).unwrap()))
        .clone()
}
fn menu() -> Menu {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../research/jumbling/fixtures/wj-I_a.json");
    let record = json::parse(&fs::read(file).unwrap()).unwrap();
    Menu::from_record(&ctx(), record.get("menu").unwrap()).unwrap()
}

struct Reader;
impl Provenance for Reader {
    fn check(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }
    fn admit(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }
    fn assemble(&self, _: &str, _: Option<&str>, _: &[String]) -> Result<String, Error> {
        Ok("block".into())
    }
}
struct Solve {
    layer: CommandLayer<JournalStore>,
    shell: Shell,
    frames: HeadlessFrames,
    path: PathBuf,
}
impl Solve {
    fn new(tmp: &Temp) -> Self {
        let path = tmp.file("source");
        let k = common::kernel();
        let store = JournalStore::create(Box::new(FsDisk::new(&path).unwrap())).unwrap();
        let layer = CommandLayer::new(
            k.clone(),
            Table::h08().with_drafts(),
            secret(),
            store,
            "s1",
            k.solved(),
            ProtectedSet::none(),
        );
        Self::serve(layer, path, "first")
    }
    fn serve(mut layer: CommandLayer<JournalStore>, path: PathBuf, id: &str) -> Self {
        assert_eq!(layer.recovery(), None);
        layer.set_provenance(Box::new(Reader));
        layer.serve_row("theme.select", Overlay { module: "tools/design".into(), entry: "theme".into() }).unwrap();
        Self { layer, path, shell: Shell::new(secret(), id), frames: HeadlessFrames::new() }
    }
    fn act(&mut self, row: &str, args: Value) -> Status {
        let answer = self.shell.invoke(&mut self.layer, row, args).unwrap().status;
        assert_eq!(answer.code(), None, "{row} {answer:?}");
        answer
    }
    fn commit(&mut self, recipe: Value) {
        self.execute(draft_args(&recipe))
    }
    fn execute(&mut self, args: Value) {
        let Status::Running(id) = self.act("operation.preview", args) else { panic!() };
        assert_eq!(self.layer.run_jobs(), 1);
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        assert!(matches!(
            self.act("operation.execute", object([("preview", Value::Int(id as i64))])),
            Status::Committed(_)
        ));
    }
    fn layout(&mut self, name: &str) {
        let Status::Running(job) = self.act("theme.select", object([("family", text("dawn"))])) else { panic!() };
        assert_eq!(self.layer.take_program_job().unwrap().job, job);
        let record = RecordValue { payload: text("dawn"), provenance: "block".into() };
        let output = JobOutput { value: Value::Null, views: vec![], records: [(name.to_owned(), record)].into() };
        let receipt = self.layer.finish_program_job_with(job, Ok(output)).unwrap();
        assert!(matches!(receipt.status, Status::Completed(_)));
    }
    fn step(&mut self, row: &str) {
        let direction = if row.ends_with(".undo") { Direction::Undo } else { Direction::Redo };
        let hint =
            if row.starts_with("layout") { self.layer.layout_hint(direction) } else { self.layer.undo_hint(direction) };
        self.act(row, object([("hint", hint.unwrap().to_json())]));
    }
    fn save(&self, b: &Backup<'_>, path: &Path) -> Json {
        b.write(&self.layer.store().history_reader(), &self.path, path, &mut |_| {}, &run()).unwrap()
    }
    fn cycle(&mut self, tmp: &Temp, id: &str, pin: bool) -> Self {
        let k = common::kernel();
        let disk = Fs::default();
        let menu_id = pin.then(|| ctx().identity(Some(&menu())));
        // Even a single frame is larger than this target. Check both the boundary and reassembly.
        let b = Backup::new(&k, menu_id.as_ref(), &disk).chunks(1);
        let zip = tmp.file(&format!("{id}.zip"));
        let manifest = self.save(&b, &zip);
        let payload = manifest.get("payload").unwrap();
        let Json::List(members) = payload.get("members").unwrap() else { panic!() };
        let chunks = members.iter().filter(|m| m.get("role") == Some(&Json::text("journal"))).count();
        assert_eq!(codec::nat(payload.get("frames").unwrap()).unwrap(), chunks as u128);
        let folder = tmp.empty(id);
        assert_eq!(b.unpack(&zip, &folder, &mut |_| {}, &run()).unwrap(), manifest);
        assert_eq!(fs::read(folder.join("journal")).unwrap(), fs::read(self.path.join("journal")).unwrap());
        let disk = SessionDisk::existing(&folder).unwrap();
        let pending = disk.prepare();
        let mut store = JournalStore::open_pending(pending.clone()).unwrap();
        let before = self.layer.store().history_reader().history().unwrap();
        let after = store.history_reader().history().unwrap();
        assert_eq!(before, after, "genesis, epochs and every transaction, target, witness and digest");
        let notes = store.notes();
        assert_eq!(notes.len(), before.transactions.len());
        for line in fs::read_to_string(self.path.join("notes")).unwrap().lines().filter(|l| !l.is_empty()) {
            let (_, note) = c600_command::Note::read(line.as_bytes()).unwrap();
            assert_eq!(notes.get(&note.order), Some(&note));
        }
        assert_eq!(store.recorder().load().unwrap(), self.layer.store().recorder().load().unwrap());
        let table = Table::h08().with_drafts();
        let layer = if pin {
            CommandLayer::open_with_menu(k, table, secret(), store, ctx(), menu())
        } else {
            CommandLayer::open(k, table, secret(), store)
        }
        .unwrap();
        assert_eq!(layer.recovery(), None);
        let mut expected = self.layer.position();
        expected.revision.epoch = layer.revision().epoch;
        assert_eq!(expected, layer.position());
        assert_eq!(layer.protected().orbits(), self.layer.protected().orbits());
        assert_eq!(layer.records(), self.layer.records());
        let saved = manifest.get("payload").unwrap().get("saved").unwrap();
        for (key, pos) in [("moves", expected.moves), ("layout", expected.layout)] {
            let c = saved.get(key).unwrap();
            for (field, v) in [
                ("undo", Some(pos.undo)),
                ("redo", Some(pos.redo)),
                ("undo_target", pos.undo_target),
                ("redo_target", pos.redo_target),
            ] {
                assert_eq!(c.get(field), Some(&v.map_or(Json::Null, |n| codec::nat_text(n.into()))));
            }
        }
        pending.accept(layer.revision().epoch).unwrap();
        Self::serve(layer, folder, id)
    }
}

#[test]
fn mixed_branch_both_redo_stacks_marks_and_recorder_strictly_reopen() {
    let tmp = Temp::new();
    let mut s = Solve::new(&tmp);
    s.commit(word(&[1, 2, 3]));
    s.layout("theme");
    s.commit(word(&[8]));
    s.step("session.undo");
    s.commit(word(&[4, 5]));
    s.layout("density");
    s.act("protection.orbit.set", object([("orbits", Value::Array(vec![Value::Int(1)]))]));
    s.act(
        "workspace.set",
        object([("record", text("note")), ("payload", text("mine")), ("provenance", text("block"))]),
    );
    s.step("layout.undo");
    s.step("session.undo");
    let mut recorder = s.layer.store().recorder();
    let recording = Recording {
        name: "rec".into(),
        session: "s1".into(),
        identity: object([("model_id", text("m"))]),
        started: Value::Null,
        steps: vec![],
    };
    assert_eq!(recorder.save_recording(&recording), Fate::Durable);
    assert_eq!(recorder.save_playback("rec", &PlaybackState::new("rec#shell/2", "d", 0)), Fate::Durable);
    drop(recorder);
    let orphan = "f".repeat(64);
    for name in ["secret", "previous.zip", "private", "permissions", &format!("objects/{orphan}")] {
        fs::write(s.path.join(name), "never copied").unwrap();
    }
    let mut restored = s.cycle(&tmp, "second", false);
    assert_eq!(restored.layer.position().moves.redo, 1);
    assert_eq!(restored.layer.position().layout.redo, 1);
    assert!(!restored.path.join("secret").exists());
    assert!(!restored.path.join("objects").join(orphan).exists());
    restored.step("layout.redo");
    restored.step("session.redo");
    restored.cycle(&tmp, "third", false);
}

#[test]
fn random_words_recipes_partial_undo_rollback_jumble_exit_and_continue() {
    for mut seed in [0x27aac13u64, 0x32501, 0x10007] {
        let tmp = Temp::new();
        let mut s = Solve::new(&tmp);
        s.layer.pin_menu(ctx(), menu()).unwrap();
        let mut random = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for _ in 0..3 + random() % 5 {
            let moves: Vec<_> = (0..1 + random() % 6).map(|_| (random() % 1200 + 1) as i64).collect();
            s.commit(word(&moves));
            if random() % 2 == 0 {
                s.step("session.undo");
                s.step("session.redo");
            }
        }
        s.layout("theme");
        s.act(
            MACRO_SAVE_ROW,
            object([
                ("name", text("cycle")),
                ("confirm", Value::Bool(true)),
                ("word", object([("recipe", word(&[3, -7, 12]))])),
            ]),
        );
        s.act(
            "macro.add",
            object([
                ("phase", text("Core")),
                ("macro", object([("record", text("macro/cycle")), ("version", Value::Int(1))])),
            ]),
        );
        s.execute(object([("draft", c600_command::solving::draft_ref())]));
        s.commit(json::parse(br#"[{"kind":"word","moves":[1,2]},{"kind":"star","orbit":3,"node":5,"sign":1},{"kind":"word","moves":[3]}]"#).unwrap());
        let entry = s.layer.position().order;
        s.act(PARTIAL_UNDO_ROW, object([("entry", Value::Int(entry as i64)), ("move", Value::Int(3))]));
        s.commit(word(&[1]));
        let hint = s.layer.rollback_hint(entry).unwrap();
        s.act(ROLLBACK_ROW, object([("hint", hint.to_json())]));
        s.act(JUMBLE_ON_ROW, object([("revision", s.layer.revision().to_json())]));
        assert!(s.layer.jumbled().is_some());
        let mut again = s.cycle(&tmp, "on", true);
        again.act(JUMBLE_OFF_ROW, object([("revision", again.layer.revision().to_json())]));
        assert!(again.layer.jumbled().is_none());
        again.commit(word(&[5, -2]));
        again.cycle(&tmp, "off", true);
        let mut foreign = ctx().identity(Some(&menu()));
        foreign.menu_order = Some("b".repeat(64));
        let k = common::kernel();
        let disk = Fs::default();
        let b = Backup::new(&k, Some(&foreign), &disk);
        assert_eq!(
            b.unpack(&tmp.file("off.zip"), &tmp.empty("foreign"), &mut |_| {}, &run()).unwrap_err().code,
            codes::IDENTITY
        );
        assert!(!tmp.file("foreign").exists());
    }
}

#[test]
fn a_later_commit_and_replaced_inventory_do_not_enter_the_prefix() {
    let tmp = Temp::new();
    let mut s = Solve::new(&tmp);
    let k = common::kernel();
    let fs = Fs::default();
    let m = ctx().identity(Some(&menu()));
    let b = Backup::new(&k, Some(&m), &fs);
    s.commit(word(&[1]));
    let first = s.layer.store().history_reader().history().unwrap();
    let inventory = object([
        ("active", text("one")),
        (
            "tabs",
            Value::Array(vec![object([
                ("id", text("one")),
                ("file", Value::Null),
                ("saved", Value::Null),
                ("text", text("draft")),
                ("dirty", Value::Bool(true)),
            ])]),
        ),
        ("preferences", Value::Null),
        ("start_actions", Value::Array(vec![])),
    ]);
    let workspace = object([
        ("session", text("s1")),
        ("identity", text(&k.identity().model_id)),
        ("set", text(m.menu_id.as_ref().unwrap())),
        ("order", text(m.menu_order.as_ref().unwrap())),
        ("version", Value::Int(1)),
        ("sha256", text(&c600_digest::sha256_hex(inventory.canonical().as_bytes()))),
        ("inventory", inventory),
    ])
    .canonical();
    let inv = s.path.join("workspace.json");
    fs::write(&inv, &workspace).unwrap();
    let file = tmp.file("snapshot.zip");
    let reader = s.layer.store().history_reader();
    let source = s.path.clone();
    let mut advanced = false;
    b.write(
        &reader,
        &source,
        &file,
        &mut |p| {
            if p.phase == Phase::Capture && p.members == 1 {
                // A synchronous callback would deadlock if the capture still held the store.
                std::thread::scope(|scope| scope.spawn(|| s.commit(word(&[2]))).join().unwrap());
                fs::write(source.join("next"), "other version").unwrap();
                fs::rename(source.join("next"), &inv).unwrap();
                advanced = true;
            }
        },
        &run(),
    )
    .unwrap();
    assert!(advanced);
    let stage = tmp.empty("unpack");
    b.unpack(&file, &stage, &mut |_| {}, &run()).unwrap();
    assert_eq!(SessionDisk::existing(&stage).unwrap().inspect().unwrap(), first);
    assert_eq!(fs::read_to_string(stage.join("workspace.json")).unwrap(), workspace);
    assert_eq!(fs::read_to_string(stage.join("notes")).unwrap().lines().count(), 1);
}

#[test]
fn stop_at_each_phase_and_at_the_last_member_preserves_the_old_file() {
    let tmp = Temp::new();
    let s = Solve::new(&tmp);
    let k = common::kernel();
    let disk = Fs::default();
    let b = Backup::new(&k, None, &disk);
    let file = tmp.file("old.zip");
    let reader = s.layer.store().history_reader();
    for phase in [Phase::Capture, Phase::Write, Phase::Verify] {
        let stop = run();
        let mut callback = |p: c600_session::persist::backup::Progress| {
            if p.phase == phase && p.members == 1 {
                stop.store(true, Ordering::Release)
            }
        };
        let err = b.write(&reader, &s.path, &file, &mut callback, &stop).unwrap_err();
        assert_eq!(err.code, code::BY_USER);
        assert!(!file.exists());
        assert_eq!(fs::read_dir(&tmp.0).unwrap().count(), 1);
    }
    s.save(&b, &file);
    let bytes = fs::read(&file).unwrap();
    let members = zip::read(&bytes).unwrap().len();
    let stop = run();
    let mut callback = |p: c600_session::persist::backup::Progress| {
        if matches!(p.phase, Phase::Verify | Phase::Unpack) && p.members == members {
            stop.store(true, Ordering::Release)
        }
    };
    assert_eq!(b.write(&reader, &s.path, &file, &mut callback, &stop).unwrap_err().code, code::BY_USER);
    assert_eq!(fs::read(&file).unwrap(), bytes);
    stop.store(false, Ordering::Release);
    assert_eq!(b.unpack(&file, &tmp.empty("stopped"), &mut callback, &stop).unwrap_err().code, code::BY_USER);
    assert!(!tmp.file("stopped").exists());
    let occupied = tmp.empty("occupied");
    fs::write(occupied.join("mine"), "stay").unwrap();
    assert!(b.unpack(&file, &occupied, &mut |_| {}, &run()).is_err());
    assert_eq!(fs::read(occupied.join("mine")).unwrap(), b"stay");
    assert!(b.unpack(&file, &tmp.file("absent"), &mut |_| {}, &run()).is_err());
}

fn field<'a>(v: &'a mut Json, name: &str) -> &'a mut Json {
    let Json::Object(m) = v else { panic!() };
    m.get_mut(name).unwrap()
}

#[test]
fn fp9_inclusive_and_one_over_read_and_write_including_revisited_paths() {
    let tmp = Temp::new();
    let mut s = Solve::new(&tmp);
    s.commit(word(&[1, 2, 3]));
    s.step("session.undo");
    s.step("session.redo");
    let k = common::kernel();
    let disk = Fs::default();
    let file = tmp.file("base.zip");
    let manifest = s.save(&Backup::new(&k, None, &disk), &file);
    let bytes = fs::read(&file).unwrap();
    let archive = zip::read(&bytes).unwrap();
    let decoded = |bytes: &[u8]| {
        if bytes.starts_with(&codec::GZIP_HEADER) {
            codec::unpack_gzip(bytes).unwrap().len()
        } else {
            bytes.len()
        }
    };
    let mut inclusive = Backup::new(&k, None, &disk);
    let rows = [
        ("record_stored", archive.iter().map(|m| m.1.len()).max().unwrap()),
        ("record_decoded", archive.iter().map(|m| decoded(m.1)).max().unwrap()),
        ("bundle_members", archive.len() - 1),
        ("bundle_stored", bytes.len()),
        ("bundle_decoded", archive.iter().map(|m| decoded(m.1)).sum()),
        ("archive_events", 3),
        ("archive_replay", 9),
        ("json_depth", 6),
        ("integer_digits", 7),
    ];
    for (row, n) in rows {
        inclusive = inclusive.limited(row, n as u64);
        let b = Backup::new(&k, None, &disk).limited(row, n as u64 - 1);
        let out = tmp.file("must-not-exist.zip");
        let reader = s.layer.store().history_reader();
        for err in [
            b.write(&reader, &s.path, &out, &mut |_| {}, &run()).unwrap_err(),
            b.unpack(&file, &tmp.empty("failed"), &mut |_| {}, &run()).unwrap_err(),
        ] {
            assert_eq!(err.code, codes::SIZE, "{row}: {err:?}");
            assert!(err.detail.contains(row) && err.detail.contains(&n.to_string()), "{err:?}");
        }
        assert!(!out.exists() && !tmp.file("failed").exists());
    }
    assert_eq!(s.save(&inclusive, &file), manifest);
    assert_eq!(inclusive.unpack(&file, &tmp.empty("ok"), &mut |_| {}, &run()).unwrap(), manifest);
}

#[test]
fn malformed_archives_are_named_and_leave_no_staging_folder() {
    let tmp = Temp::new();
    let mut s = Solve::new(&tmp);
    s.commit(word(&[1, 2]));
    let k = common::kernel();
    let disk = Fs::default();
    let b = Backup::new(&k, None, &disk);
    let file = tmp.file("checked.zip");
    let manifest = s.save(&b, &file);
    let bytes = fs::read(&file).unwrap();
    let entries = zip::read(&bytes).unwrap();
    let refuse = |data: &[u8], why: &str| {
        fs::write(&file, data).unwrap();
        let err = b.unpack(&file, &tmp.empty("stage"), &mut |_| {}, &run()).unwrap_err();
        assert!(err.detail.contains(why) || err.code == why, "expected {why}: {err:?}");
        assert!(!tmp.file("stage").exists());
    };
    let raw = fs::read(s.path.join("journal")).unwrap();
    let index = entries.iter().position(|m| m.1 == raw).unwrap();
    let start = entries[index].1.as_ptr() as usize - bytes.as_ptr() as usize;
    let cut = journal::frame(&journal::scan(&raw).payloads[0]).len();
    for n in [cut - 1, cut] {
        refuse(&bytes[..start + n], "truncated");
        // Also present a complete ZIP with the shortened member's new CRC and BlobRef.
        // A torn last frame must never take the normal session open's repair path.
        let mut m = manifest.clone();
        let Json::List(rows) = field(field(&mut m, "payload"), "members") else { panic!() };
        let name = format!("objects/{}", c600_digest::sha256_hex(&raw[..n]));
        *field(&mut rows[index - 1], "name") = Json::text(&name);
        *field(&mut rows[index - 1], "blob") = codec::blob(&raw[..n]);
        rows.sort_by_key(|r| r.get("name").unwrap().as_text().unwrap().to_owned());
        let mut changed = entries.clone();
        changed[index] = (&name, &raw[..n]);
        changed[1..].sort_by_key(|e| e.0);
        let wire = codec::canonical(&m);
        changed[0].1 = &wire;
        refuse(&zip::write(&changed).unwrap(), if n == cut { "foreign action note" } else { "journal frame" });
    }
    refuse(&bytes[..bytes.len() - 12], "directory");
    let mut broken = bytes.clone();
    broken[start + cut - 1] ^= 1;
    refuse(&broken, "CRC");
    let mut changed = entries.clone();
    changed.swap(1, 2);
    refuse(&zip::write(&changed).unwrap(), "reordered");
    let mut changed = entries.clone();
    changed.pop();
    refuse(&zip::write(&changed).unwrap(), "missing");
    let mut changed = entries.clone();
    changed.push(("surplus", b"!"));
    refuse(&zip::write(&changed).unwrap(), "surplus");
    for (name, why) in [("other", "foreign"), (&"x".repeat(73), "over-long")] {
        let mut changed = entries.clone();
        changed[1].0 = name;
        refuse(&zip::write(&changed).unwrap(), why);
    }
    let mut doubled = bytes.clone();
    let at = entries[2].1.as_ptr() as usize - bytes.as_ptr() as usize;
    doubled[at - 72..at].copy_from_slice(entries[1].0.as_bytes());
    refuse(&doubled, "duplicate");
    let mut changed = entries.clone();
    changed[index].1 = &raw[..cut];
    refuse(&zip::write(&changed).unwrap(), "byte count");
    let mut broken = bytes.clone();
    broken[start - 72..start - 69].copy_from_slice(b"../");
    refuse(&broken, "foreign");
    assert!(!tmp.file("objects").exists());
    for (key, why) in [
        ("model_id", codes::IDENTITY),
        ("menu", codes::IDENTITY),
        ("frames", "frames"),
        ("actions", "actions"),
        ("end", "end"),
        ("replay", "replay"),
        ("journal_bytes", "journal_bytes"),
        ("saved", "saved"),
        ("sha256", codes::DIGEST),
    ] {
        let mut m = manifest.clone();
        let v = match key {
            "model_id" => field(field(&mut m, "identity"), key),
            "sha256" => {
                let Json::List(members) = field(field(&mut m, "payload"), "members") else { panic!() };
                field(field(field(&mut members[0], "blob"), "decoded"), "sha256")
            }
            _ => field(field(&mut m, "payload"), key),
        };
        *v = Json::text(&"0".repeat(64));
        let mut changed = entries.clone();
        let raw = codec::canonical(&m);
        changed[0].1 = &raw;
        refuse(&zip::write(&changed).unwrap(), why);
    }
}

// Faults are injected through the same seekable disk boundary as real saves.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fault {
    Create,
    Write,
    Sync,
    ReadBack,
    Replace,
    Barrier,
}
struct Failing(Fs, Fault);
struct Broken(Box<dyn Stream>, Fault);
fn fail() -> io::Error {
    io::Error::other("injected backup failure")
}
impl io::Read for Broken {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        let n = self.0.read(b)?;
        if self.1 == Fault::ReadBack && n > 0 {
            b[0] ^= 1;
        }
        Ok(n)
    }
}
impl io::Write for Broken {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        if self.1 == Fault::Write {
            return Err(fail());
        }
        self.0.write(b)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}
impl io::Seek for Broken {
    fn seek(&mut self, p: io::SeekFrom) -> io::Result<u64> {
        self.0.seek(p)
    }
}
impl Stream for Broken {
    fn sync(&self) -> io::Result<()> {
        if self.1 == Fault::Sync {
            return Err(fail());
        }
        self.0.sync()
    }
}
impl BackupDisk for Failing {
    fn hold(&self, p: &Path, empty: bool) -> io::Result<Box<dyn Folder>> {
        self.0.hold(p, empty)
    }
    fn reserve(&self, p: &Path) -> Result<Box<dyn Folder>, Error> {
        self.0.reserve(p)
    }
    fn open(&self, p: &Path) -> io::Result<Box<dyn Stream>> {
        self.0.open(p)
    }
    fn mkdir(&self, p: &Path) -> io::Result<()> {
        self.0.mkdir(p)
    }
    fn remove(&self, p: &Path, d: bool) -> io::Result<()> {
        self.0.remove(p, d)
    }
    fn create(&self, p: &Path) -> io::Result<Box<dyn Stream>> {
        if self.1 == Fault::Create {
            return Err(fail());
        }
        Ok(Box::new(Broken(self.0.create(p)?, self.1)))
    }
    fn replace(&self, p: &Path, d: &Path) -> io::Result<()> {
        if self.1 == Fault::Replace {
            return Err(fail());
        }
        self.0.replace(p, d)
    }
    fn barrier(&self, p: &Path) -> io::Result<()> {
        if self.1 == Fault::Barrier {
            return Err(fail());
        }
        self.0.barrier(p)
    }
}

#[test]
fn failure_before_or_after_verified_replacement_is_distinguishable() {
    let tmp = Temp::new();
    let s = Solve::new(&tmp);
    let k = common::kernel();
    let disk = Fs::default();
    let b = Backup::new(&k, None, &disk);
    let file = tmp.file("saved.zip");
    let original = tmp.file("source.zip");
    let manifest = s.save(&b, &original);
    let reader = s.layer.store().history_reader();
    for fault in [Fault::Create, Fault::Write, Fault::Sync, Fault::ReadBack, Fault::Replace, Fault::Barrier] {
        fs::write(&file, b"old").unwrap();
        let failing = Failing(Fs::default(), fault);
        let io = Backup::new(&k, None, &failing);
        let e = io.write(&reader, &s.path, &file, &mut |_| {}, &run()).unwrap_err();
        if fault == Fault::Barrier {
            assert!(e.detail.contains("replaced"));
            assert_eq!(b.verify(&file, &mut |_| {}, &run()).unwrap(), manifest);
        } else {
            assert_eq!(fs::read(&file).unwrap(), b"old", "{fault:?}");
        }
        assert_eq!(fs::read_dir(&tmp.0).unwrap().count(), 3);
        if matches!(fault, Fault::Create | Fault::Write | Fault::Sync | Fault::Barrier) {
            assert!(io.unpack(&original, &tmp.empty("out"), &mut |_| {}, &run()).is_err());
            assert!(!tmp.file("out").exists());
        }
    }
    let start = s.layer.snapshot().digest().to_owned();
    fs::remove_file(s.path.join("objects").join(start)).unwrap();
    assert!(b
        .write(&reader, &s.path, &file, &mut |_| {}, &run())
        .unwrap_err()
        .detail
        .contains("missing record object"));
}

#[test]
fn missing_doubled_and_foreign_notes_remain_unknown() {
    let tmp = Temp::new();
    let mut s = Solve::new(&tmp);
    s.commit(word(&[1]));
    s.commit(word(&[2]));
    s.commit(word(&[3]));
    let notes = s.path.join("notes");
    let raw = fs::read_to_string(&notes).unwrap();
    let lines: Vec<_> = raw.lines().collect();
    fs::write(notes, format!("{}\n{}\n{}\nforeign\n", lines[0], lines[0], lines[2])).unwrap();
    let k = common::kernel();
    let disk = Fs::default();
    let b = Backup::new(&k, None, &disk);
    let file = tmp.file("notes.zip");
    let m = s.save(&b, &file);
    println!("MANIFEST {}", String::from_utf8(codec::canonical(&m)).unwrap());
    assert_eq!(m.get("payload").unwrap().get("notes"), Some(&Json::text("1")));
    let stage = tmp.empty("restore");
    b.unpack(&file, &stage, &mut |_| {}, &run()).unwrap();
    assert_eq!(fs::read_to_string(stage.join("notes")).unwrap(), format!("{}\n", lines[2]));
}
