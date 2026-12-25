//! Product lifecycle over the C shim and fake core, with real isolated session folders.
mod answers;
#[path = "../../tests/common/mod.rs"]
mod common;
#[path = "../../../../rust/c600-session/tests/walk/mod.rs"]
mod walk;

use c600_kernel::json::{self, Value};
use c600_render::FakeCore;
use c600_shell_host::lifecycle::{m6h_lifecycle, m6h_session_inventory};
use c600_shell_host::*;
use common::{functions, support::SIZE, Shim};
use std::{
    fs,
    path::{Path, PathBuf},
    ptr,
    sync::Arc,
};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}
fn text(s: &str) -> Value {
    Value::String(s.into())
}
fn path(p: &Path) -> Value {
    text(p.to_str().unwrap())
}
fn menu() -> Value {
    path(&repo().join("research/jumbling/fixtures/wj-I_a.json"))
}
fn at<'a>(v: &'a Value, keys: &str) -> &'a Value {
    keys.split('/').fold(v, |v, k| v.get(k).unwrap_or_else(|| panic!("missing {k} in {v:?}")))
}
fn read(call: impl Fn(*mut u8, u32, &mut u32) -> i32) -> String {
    let mut size = 0;
    assert_eq!(call(ptr::null_mut(), 0, &mut size), M6H_E_INVALID_ARGUMENT);
    let mut bytes = vec![0; size as usize];
    assert_eq!(call(bytes.as_mut_ptr(), size, &mut size), M6H_OK);
    bytes.pop();
    String::from_utf8(bytes).unwrap()
}
struct Temp(PathBuf);
impl Temp {
    fn new(name: &str) -> Self {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("p2-{name}-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

struct Run(*mut ShellHost, *mut Shim);
impl Drop for Run {
    fn drop(&mut self) {
        unsafe {
            m6h_destroy(self.0);
            drop(Box::from_raw(self.1));
        }
    }
}
impl Run {
    fn new() -> Self {
        let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
        let assets = repo().join("assets");
        let assets = assets.to_str().unwrap();
        let mut host = ptr::null_mut();
        unsafe {
            assert_eq!(m6h_create(&functions(), shim.cast(), assets.as_ptr(), assets.len(), &mut host), M6H_OK);
            let run = Run(host, shim);
            run.ok(m6h_set_viewport(host, SIZE.0, SIZE.1));
            let camera = [0., 1., 0., 0., -1., 0., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];
            run.ok(m6h_set_camera(host, camera.as_ptr()));
            run
        }
    }
    fn error(&self) -> String {
        read(|b, n, s| unsafe { m6h_last_error(self.0, b, n, s) })
    }
    fn ok(&self, code: i32) {
        assert_eq!(code, M6H_OK, "{}", self.error());
    }
    fn answer(&self) -> Value {
        json::parse(read(|b, n, s| unsafe { m6h_answer(self.0, b, n, s) }).as_bytes()).unwrap()
    }
    fn send(&self, request: Value) -> i32 {
        let bytes = request.canonical();
        unsafe { m6h_lifecycle(self.0, bytes.as_ptr(), bytes.len()) }
    }
    fn request(&self, request: Value) -> Value {
        self.ok(self.send(request));
        self.answer()
    }
    fn status(&self) -> Value {
        self.request(json::object([]))
    }
    fn row(&self, row: &str, args: Value) -> Value {
        self.request(request(row, args))
    }
    fn create(&self, folder: &Path) -> Value {
        self.row("session.new", new_args(folder))
    }
    /// Opens a solve and closes it again: why it did not open, if it did not.
    fn shortly(&self, row: &str, args: Value) -> Result<(), String> {
        if self.send(request(row, args)) != M6H_OK {
            return Err(self.error());
        }
        self.close();
        Ok(())
    }
    fn jumble(&self, folder: &Path) -> Value {
        let Value::Object(mut args) = new_args(folder) else { unreachable!() };
        args.insert("puzzle".into(), text("jumble-on"));
        self.row("session.new", Value::Object(args))
    }
    fn resume(&self, folder: &Path) -> Value {
        self.row(
            "session.resume",
            json::object([("session", path(folder)), ("menu", menu()), ("puzzle", text("jumble-on"))]),
        )
    }
    fn invoke(&self, row: &str, args: Value) -> Value {
        let args = args.canonical();
        let mut job = 0;
        self.ok(unsafe { m6h_invoke(self.0, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) });
        let answer = self.answer();
        assert!(!matches!(at(&answer, "status/name").as_str(), Some("failed" | "refused")), "{answer:?}");
        answer
    }
    fn key(&self) {
        let key = "KeyJ";
        unsafe {
            self.ok(m6h_key_down(self.0, key.as_ptr(), key.len(), 0, ptr::null_mut()));
            self.ok(m6h_key_up(self.0, key.as_ptr(), key.len()));
        }
    }
    fn close(&self) {
        let mut pass = 0;
        self.ok(unsafe { m6h_close_session(self.0, 0, &mut pass) });
        assert_eq!(pass, 1);
    }
    fn start_job(&self) -> u64 {
        let mut job = 0;
        unsafe {
            self.ok(m6h_register_row(self.0, b"m".as_ptr(), 1, b"go".as_ptr(), 2, b"Go".as_ptr(), 2, ptr::null(), 0));
            self.invoke("tool.m.go", json::object([]));
            self.ok(m6h_take_job(self.0, &mut job));
        }
        assert_ne!(job, 0);
        job
    }
    fn finish(&self, job: u64) -> Value {
        self.ok(unsafe { m6h_finish_job(self.0, job, b"ok".as_ptr(), 2, ptr::null(), 0, ptr::null(), 0) });
        self.answer()
    }
}
fn request(row: &str, args: Value) -> Value {
    json::object([("row", text(row)), ("args", args)])
}
fn new_args(p: &Path) -> Value {
    json::object([("session", path(p)), ("menu", menu()), ("confirm", Value::Bool(true))])
}
fn step(status: &Value, how: &str) -> Value {
    json::object([("hint", at(status, &format!("mechanical/{how}")).clone()), ("confirm", Value::Bool(true))])
}
fn same_state(a: &Value, b: &Value) {
    for field in [
        "session",
        "mechanical",
        "workspace",
        "protection",
        "inventory",
        "revision/head",
        "revision/digest",
        "revision/mode",
    ] {
        assert_eq!(at(a, field), at(b, field), "{field}");
    }
}
/// The copies that resets and torn journals left in the solve `folder`.
fn copies(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap());
    entries.filter(|e| e.file_name().to_string_lossy().starts_with("recovery-")).map(|e| e.path()).collect()
}
/// The one copy in the solve `folder`, which `answer` must name.
fn named_copy(folder: &Path, answer: &str) -> PathBuf {
    let copies = copies(folder);
    assert_eq!(copies.len(), 1, "{copies:?}");
    assert!(answer.contains(copies[0].file_name().unwrap().to_str().unwrap()), "{answer}");
    copies[0].clone()
}
/// Runs `once` at the first step of a change to the file system of this thread at which `when` holds.
fn meanwhile(when: impl Fn() -> bool + 'static, once: impl FnOnce() -> std::io::Result<()> + 'static) {
    let mut once = Some(once);
    c600_session::fresh::watch(Some(Box::new(move |_, _| match once.take_if(|_| when()) {
        Some(once) => once(),
        None => Ok(()),
    })));
}
fn reset_args(status: &Value) -> Value {
    json::object([("session", at(status, "session").clone()), ("confirm", Value::Bool(true))])
}
fn same(a: &Value, b: &Value) {
    assert_eq!(at(a, "folder"), at(b, "folder"), "folder");
    same_state(a, b);
}

#[test]
fn durable_solve_reset_new_undo_and_conflicting_text() {
    let tmp = Temp::new("solve");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    assert_eq!(at(&run.status(), "session"), &Value::Null);
    let unconfirmed = json::object([("session", path(&folder)), ("menu", menu())]);
    assert_eq!(run.send(request("session.new", unconfirmed)), M6H_E_SESSION);
    assert!(!folder.exists());
    let start = run.create(&folder);
    run.key();
    let moved = run.status();
    assert_ne!(at(&start, "revision/digest"), at(&moved, "revision/digest"));
    let reset = json::object([("session", at(&start, "session").clone()), ("confirm", Value::Bool(true))]);
    let after = run.row("session.reset", reset);
    assert_eq!(at(&start, "revision/digest"), at(&after, "revision/digest"));
    assert!(fs::read_dir(&folder).unwrap().any(|p| p.unwrap().file_name().to_string_lossy().starts_with("recovery-")));
    run.invoke("session.undo", step(&after, "undo"));
    assert_eq!(at(&moved, "revision/digest"), at(&run.status(), "revision/digest"));
    run.invoke("protection.orbit.set", json::object([("orbits", Value::Array(vec![Value::Int(1)]))]));
    run.invoke("protection.orbit.set", json::object([("orbits", Value::Array(vec![Value::Int(1), Value::Int(2)]))]));
    run.invoke("session.undo", step(&run.status(), "undo"));
    let data = json::parse(br#"{"active":"a","tabs":[{"id":"a","text":"mine","file":"f","dirty":true,"saved":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"},{"id":"b","text":"untitled","file":null,"saved":null,"dirty":true}],"preferences":"dark","start_actions":[1,2]}"#).unwrap();
    let snapshot = json::object([("revision", at(&run.status(), "revision").clone()), ("inventory", data)]).canonical();
    run.ok(unsafe { m6h_session_inventory(run.0, snapshot.as_ptr(), snapshot.len()) });
    let before = run.status();
    assert_ne!(at(&before, "mechanical/redo"), &Value::Null);
    run.close();
    drop(run);
    let run = Run::new();
    let resumed = run.resume(&folder);
    same(&before, &resumed);
    assert_ne!(at(&before, "revision/epoch"), at(&resumed, "revision/epoch"));
    assert_eq!(unsafe { m6h_session_inventory(run.0, snapshot.as_ptr(), snapshot.len()) }, M6H_E_SESSION);
    let both = run.request(json::parse(br#"{"files":{"a":"theirs"}}"#).unwrap());
    assert_eq!(at(&both, "conflicts"), &json::parse(br#"[{"id":"a","disk":"theirs","session":"mine"}]"#).unwrap());
    let bytes = fs::read(folder.join("journal")).unwrap();
    assert_eq!(run.send(request("session.new", new_args(&folder))), M6H_E_SESSION);
    same(&before, &run.status());
    assert_eq!(fs::read(folder.join("journal")).unwrap(), bytes);
    let next = run.create(&tmp.0.join("next"));
    assert_ne!(at(&next, "session"), at(&before, "session"));
    assert_eq!(at(&next, "inventory/preferences"), &text("dark"));
    run.invoke("session.undo", step(&next, "undo"));
    same(&before, &run.status());
    run.create(&tmp.0.join("by-key"));
    let key = "Ctrl+KeyZ";
    let mut answer = M6hKey::default();
    run.ok(unsafe { m6h_key_down(run.0, key.as_ptr(), key.len(), 0, &mut answer) });
    assert_eq!(answer.press, M6H_PRESS_OTHER);
    same(&before, &run.status());
    run.close();
}

#[test]
fn reset_checkpoint_reopens_and_interrupted_publication_never_replaces_the_solve() {
    let tmp = Temp::new("checkpoint");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    let start = run.create(&folder);
    run.key();
    let moved = run.status();
    let reset = run.row(
        "session.reset",
        json::object([("session", at(&start, "session").clone()), ("confirm", Value::Bool(true))]),
    );
    let checkpoint = fs::read_dir(&folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|p| p.file_name().unwrap().to_string_lossy().starts_with("recovery-"))
        .unwrap();
    // Even a fully written journal is inadmissible until the last publication step.
    let marker = checkpoint.join("unfinished");
    fs::write(&marker, []).unwrap();
    let earlier = contents(&folder);
    let open = request("session.resume", json::object([("session", path(&checkpoint)), ("menu", menu())]));
    assert_eq!(run.send(open), M6H_E_SESSION);
    assert!(run.error().contains("unfinished"));
    assert!(earlier == contents(&folder));
    same(&reset, &run.status());
    fs::remove_file(marker).unwrap();
    // An interruption before the inventory rename must preserve the complete version.
    fs::write(checkpoint.join(".workspace-1-2"), b"{").unwrap();
    run.close();
    same_state(&moved, &run.resume(&checkpoint));
    run.close();
    same(&reset, &run.resume(&folder));
    run.close();
}

#[test]
fn practice_isolated_and_return_requires_confirmation() {
    let tmp = Temp::new("practice");
    let folder = tmp.0.join("solve");
    let fixture = tmp.0.join("fixture");
    let assets = repo().join("assets");
    let kernel = Arc::new(c600_kernel::Kernel::load(&assets).unwrap());
    fixture::write(kernel, &assets, Path::new(menu().as_str().unwrap()), &fixture, &["KeyK"]).unwrap();
    let run = Run::new();
    let Value::Object(mut start) = new_args(&folder) else { panic!() };
    let inventory =
        json::parse(br#"{"active":null,"tabs":[],"preferences":"night","start_actions":[{"cap":1,"item":5}]}"#)
            .unwrap();
    start.insert("inventory".into(), inventory);
    run.row("session.new", Value::Object(start));
    run.key();
    let before = run.status();
    let journal = fs::read(folder.join("journal")).unwrap();
    let practice = tmp.0.join("practice");
    let args = json::object([
        ("session", path(&practice)),
        ("fixture", path(&fixture.join("fixture.json"))),
        ("confirm", Value::Bool(true)),
    ]);
    // The on-disk fixture is genuine, but its advertised letters are wrong.
    // This fails after the practice journal has been created.
    let record = fixture.join("fixture.json");
    let saved = fs::read(&record).unwrap();
    let Value::Object(mut broken) = json::parse(&saved).unwrap() else { panic!() };
    broken.insert("committed".into(), Value::Array(vec![json::object([])]));
    fs::write(&record, Value::Object(broken).canonical()).unwrap();
    assert_eq!(run.send(request("session.practice", args.clone())), M6H_E_SESSION);
    assert!(!practice.exists());
    same(&before, &run.status());
    fs::write(record, saved).unwrap();
    let old_job = run.start_job();
    let copy = run.row("session.practice", args);
    let practice_job = run.start_job();
    assert_ne!(old_job, practice_job);
    assert_eq!(run.finish(old_job), Value::Null);
    assert_ne!(run.finish(practice_job), Value::Null);
    assert_ne!(at(&copy, "session"), at(&before, "session"));
    assert_eq!(at(&copy, "revision/digest"), at(&copy, "practice/fixture"));
    run.key();
    assert_eq!(fs::read(folder.join("journal")).unwrap(), journal);
    assert!(c600_session::command_store::SessionDisk::existing(&folder).is_err());
    let mut leave = at(&copy, "practice").clone();
    assert_eq!(run.send(request("session.practice", leave.clone())), M6H_E_SESSION);
    if let Value::Object(args) = &mut leave {
        args.insert("confirm".into(), Value::Bool(true));
    }
    let returned = run.row("session.practice", leave);
    same(&before, &returned);
    assert_ne!(at(&before, "revision/epoch"), at(&returned, "revision/epoch"));
    run.close();
    same(&before, &run.resume(&folder));
    run.close();
}

#[test]
fn jumble_journal_exits_and_reopens_in_its_own_mode() {
    let tmp = Temp::new("jumble");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    let start = run.create(&folder);
    run.invoke("jumble.on", json::object([("revision", at(&start, "revision").clone())]));
    let on = run.status();
    run.invoke("app.exit", json::object([]));
    run.close();
    let reopened = run.row(
        "session.resume",
        json::object([("session", path(&folder)), ("menu", menu()), ("puzzle", text("jumble-off"))]),
    );
    same(&on, &reopened);
    run.key();
    let moved = run.status();
    assert_ne!(at(&on, "revision/digest"), at(&moved, "revision/digest"));
    let reset = run.row(
        "session.reset",
        json::object([("session", at(&moved, "session").clone()), ("confirm", Value::Bool(true))]),
    );
    assert_eq!(at(&on, "revision/digest"), at(&reset, "revision/digest"));
    run.invoke("session.undo", step(&reset, "undo"));
    run.close();
    let again = run.resume(&folder);
    assert_eq!(at(&again, "revision/digest"), at(&moved, "revision/digest"));
    run.invoke("session.undo", step(&again, "undo"));
    run.invoke("session.undo", step(&run.status(), "undo"));
    assert_eq!(at(&run.status(), "revision/mode"), &text("jumble_off"));
    run.invoke("app.exit", json::object([]));
    run.close();
}

fn contents(path: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    let mut result = std::collections::BTreeMap::new();
    for e in fs::read_dir(path).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            result.extend(contents(&p));
        } else {
            // Windows denies even a read of the exclusively locked zero-length lock file.
            let bytes = if p.metadata().unwrap().len() == 0 { Vec::new() } else { fs::read(&p).unwrap() };
            result.insert(p, bytes);
        }
    }
    result
}

#[test]
fn refused_resume_keeps_every_byte_and_does_not_retire_the_live_solve() {
    use c600_session::journal::{frame, scan};
    let tmp = Temp::new("admission");
    let folder = tmp.0.join("candidate");
    let run = Run::new();
    run.create(&folder);
    run.key();
    run.close();
    let active = tmp.0.join("active");
    let before = run.create(&active);
    let open = request("session.resume", json::object([("session", path(&folder)), ("menu", menu())]));
    let refuse = || {
        let bytes = contents(&folder);
        assert_eq!(run.send(open.clone()), M6H_E_SESSION);
        let reason = run.error();
        assert!(!reason.is_empty());
        assert!(bytes == contents(&folder), "a refused session changed");
        same(&before, &run.status());
        reason
    };
    let lock = c600_session::command_store::SessionDisk::existing(&folder).unwrap();
    assert!(refuse().contains("locked"));
    drop(lock);
    let file = folder.join("journal");
    let bytes = fs::read(&file).unwrap();
    let mut damaged = bytes.clone();
    let interior = damaged.len() - 40;
    damaged[interior] ^= 1;
    fs::write(&file, damaged).unwrap();
    let reason = refuse();
    assert!(reason.contains("damaged"), "{reason}");
    let locked = c600_session::command_store::SessionDisk::existing(&folder).unwrap();
    let read = locked.inspect().unwrap();
    assert!(read.damaged.is_some() && !read.transactions.is_empty());
    drop(locked);
    let unchanged = contents(&folder);
    let summary = run.request(json::object([("inspect", path(&folder))]));
    assert!(at(&summary, "damage").as_str().unwrap().contains("damaged"));
    let records = at(&summary, "records").as_array().unwrap();
    assert_eq!(records.len(), read.transactions.len());
    assert_eq!(at(&records[0], "row"), &text("session.new"));
    assert!(unchanged == contents(&folder));
    same(&before, &run.status());
    for key in ["format", "profile", "model_id", "post"] {
        let mut payloads = scan(&bytes).payloads;
        let index = if key == "post" { payloads.len() - 1 } else { 0 };
        let Value::Object(mut record) = json::parse(&payloads[index]).unwrap() else { panic!() };
        match key {
            "format" => {
                record.insert(key.into(), text("future"));
            }
            "profile" => {
                record.insert(key.into(), text("research"));
            }
            other => {
                let part = if other == "post" { "transaction" } else { "identity" };
                let Value::Object(fields) = record.get_mut(part).unwrap() else { panic!() };
                fields.insert(key.into(), text(&"0".repeat(64)));
            }
        }
        payloads[index] = Value::Object(record).canonical().into_bytes();
        fs::write(&file, payloads.iter().flat_map(|p| frame(p)).collect::<Vec<_>>()).unwrap();
        let reason = refuse();
        if key == "format" {
            assert!(reason.contains("unsupported command session format"), "{reason}");
        }
        if key == "profile" {
            let unchanged = contents(&folder);
            assert_eq!(run.send(json::object([("inspect", path(&folder))])), M6H_E_SESSION);
            assert!(run.error().contains("profile"));
            assert!(unchanged == contents(&folder));
        }
    }
    fs::write(&file, bytes).unwrap();
    let inventory = folder.join("workspace.json");
    let original = fs::read(&inventory).unwrap();
    let Value::Object(mut record) = json::parse(&original).unwrap() else { panic!() };
    record.insert("order".into(), text(&"0".repeat(64)));
    fs::write(&inventory, Value::Object(record).canonical()).unwrap();
    assert!(refuse().contains("menu"));
    fs::write(&inventory, original).unwrap();
    run.key();
    assert_ne!(at(&before, "revision/digest"), at(&run.status(), "revision/digest"));
    run.close();
}

#[test]
fn refused_staging_removes_only_the_new_folder() {
    let tmp = Temp::new("stage");
    let run = Run::new();
    let live = tmp.0.join("live");
    run.create(&live);
    run.key();
    let before = run.status();
    let earlier = contents(&live);
    let target = tmp.0.join("candidate");
    let Value::Object(mut args) = new_args(&target) else { panic!() };
    args.insert("inventory".into(), json::object([]));
    assert_eq!(run.send(request("session.new", Value::Object(args))), M6H_E_SESSION);
    assert!(!target.exists());
    same(&before, &run.status());
    assert!(earlier == contents(&live));
    let foreign = tmp.0.join("foreign");
    fs::create_dir(&foreign).unwrap();
    fs::write(foreign.join("keep"), b"private").unwrap();
    assert_eq!(run.send(request("session.new", new_args(&foreign))), M6H_E_SESSION);
    assert_eq!(fs::read(foreign.join("keep")).unwrap(), b"private");
    assert!(!foreign.join("objects").exists());
    let reset = json::object([("session", at(&before, "session").clone())]);
    assert_eq!(run.send(request("session.reset", reset.clone())), M6H_E_SESSION);
    assert!(earlier == contents(&live));
    run.close();
}

fn menu_b() -> Value {
    path(&repo().join("research/jumbling/fixtures/wj-I_b.json"))
}

#[test]
fn a_reset_that_fails_keeps_and_names_its_copy() {
    let tmp = Temp::new("reset-fate");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    let start = run.create(&folder);
    run.key();
    let moved = run.status();
    let reset = request("session.reset", reset_args(&start));
    let clean = contents(&folder);
    c600_session::command_store::fail_journal_sync(1, false);
    assert_eq!(run.send(reset.clone()), M6H_E_SESSION);
    let first = named_copy(&folder, &run.error());
    fs::remove_dir_all(first).unwrap();
    assert!(contents(&folder) == clean);
    same(&moved, &run.status());
    c600_session::command_store::fail_journal_sync(1, true);
    assert_eq!(run.send(reset), M6H_E_SESSION);
    let reason = run.error();
    let backup = named_copy(&folder, &reason);
    assert!(reason.contains("unknown_outcome"), "{reason}");
    assert_eq!(at(&run.answer(), "recovery_folder"), &path(&backup));
    assert_eq!(fs::read(backup.join("journal")).unwrap(), clean[&folder.join("journal")]);
    drop(run);
    let run = Run::new();
    assert_eq!(at(&run.resume(&folder), "revision/digest"), at(&start, "revision/digest"));
    run.close();
    same_state(&moved, &run.resume(&backup));
    run.close();
}

/// P8-57: a reset goes on only when its copy opens as the solve that is open, with the texts of that solve.
#[test]
fn a_reset_needs_a_copy_that_opens_as_the_open_solve() {
    let tmp = Temp::new("reset-copy");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    let start = run.create(&folder);
    run.key();
    let file = folder.join("workspace.json");
    let earlier = fs::read(&file).unwrap();
    let texts = json::parse(br#"{"active":null,"tabs":[],"preferences":"dark","start_actions":[]}"#).unwrap();
    let texts = json::object([("revision", at(&run.status(), "revision").clone()), ("inventory", texts)]).canonical();
    run.ok(unsafe { m6h_session_inventory(run.0, texts.as_ptr(), texts.len()) });
    let whole = fs::read(&file).unwrap();
    let before = run.status();
    let other = Run::new();
    other.create(&tmp.0.join("other"));
    other.close();
    let foreign = fs::read(tmp.0.join("other/workspace.json")).unwrap();
    for (what, bytes) in [
        ("missing", None),
        ("cut", Some(whole[..whole.len() / 2].to_vec())),
        ("not an inventory", Some(b"{}".to_vec())),
        ("another solve's", Some(foreign)),
        ("an earlier one", Some(earlier)),
    ] {
        match bytes {
            None => fs::remove_file(&file).unwrap(),
            Some(bytes) => fs::write(&file, bytes).unwrap(),
        }
        let left = contents(&folder);
        assert_eq!(run.send(request("session.reset", reset_args(&start))), M6H_E_SESSION, "{what}");
        assert!(contents(&folder) == left, "{what}: {}", run.error());
        same(&before, &run.status());
    }
    fs::write(&file, &whole).unwrap();
    let copy = named_copy(&folder, &run.row("session.reset", reset_args(&start)).canonical());
    run.close();
    same_state(&before, &run.resume(&copy));
    run.close();
}

/// Rule 3, P8-60: the solve that waits behind a practice copy is looked at again before anybody returns to it. The
/// practice stays open until the folder may be a solve again.
#[test]
fn a_return_from_practice_looks_at_the_folder_again() {
    let tmp = Temp::new("return");
    let folder = tmp.0.join("above/solve");
    fs::create_dir(tmp.0.join("above")).unwrap();
    let fixture = tmp.0.join("fixture");
    let assets = repo().join("assets");
    let kernel = Arc::new(c600_kernel::Kernel::load(&assets).unwrap());
    fixture::write(kernel, &assets, Path::new(menu().as_str().unwrap()), &fixture, &["KeyK"]).unwrap();
    let run = Run::new();
    run.create(&folder);
    run.key();
    let before = run.status();
    let args = json::object([
        ("session", path(&tmp.0.join("practice"))),
        ("fixture", path(&fixture.join("fixture.json"))),
        ("confirm", Value::Bool(true)),
    ]);
    let copy = run.row("session.practice", args);
    let Value::Object(mut leave) = at(&copy, "practice").clone() else { panic!() };
    leave.insert("confirm".into(), Value::Bool(true));
    let leave = Value::Object(leave);
    for (put, why) in [
        ("above/solve/unfinished", "was not finished"),
        ("above/solve/creating", "was not finished"),
        ("above/solve/research/session", "LG3:capability.grant_mismatch"),
        ("above/solve/objects/theirs/research/session", "LG3:capability.grant_mismatch"),
        ("above/research/session", "LG3:capability.grant_mismatch"),
    ] {
        let put = tmp.0.join(put);
        fs::create_dir_all(put.parent().unwrap()).unwrap();
        fs::write(&put, b"").unwrap();
        let left = contents(&tmp.0.join("above"));
        assert_eq!(run.send(request("session.practice", leave.clone())), M6H_E_SESSION, "{put:?}");
        assert!(run.error().contains(why), "{put:?}: {}", run.error());
        assert!(contents(&tmp.0.join("above")) == left, "{put:?}");
        same(&copy, &run.status());
        fs::remove_file(&put).unwrap();
    }
    same(&before, &run.row("session.practice", leave));
    run.close();
}

#[test]
fn origin_epoch_and_failed_opening_undo_leave_the_new_session_retryable() {
    use c600_session::command_store::{fail_journal_sync, SessionDisk};
    let tmp = Temp::new("epoch");
    let a = tmp.0.join("a");
    let b = tmp.0.join("b");
    let run = Run::new();
    let earlier = run.create(&a);
    let next = run.jumble(&b);
    let undo = request("session.undo", step(&next, "undo"));
    let previous = contents(&b);
    let epoch = || SessionDisk::existing(&a).unwrap().inspect().unwrap().epochs.len();
    let initial = epoch();
    for fail_at in 1..=3 {
        fail_journal_sync(fail_at, false);
        assert_eq!(run.send(undo.clone()), M6H_E_SESSION, "append {fail_at}");
        same(&next, &run.status());
        assert!(previous == contents(&b), "append {fail_at} consumed B");
        assert_eq!(epoch(), initial + fail_at - 1, "accept A before B, then release its lock");
    }
    fail_journal_sync(1, true);
    assert_eq!(run.send(undo), M6H_E_SESSION);
    assert!(run.error().contains("opening epoch needs recovery"));
    assert_eq!(epoch(), initial + 3);
    same(&next, &run.status());
    assert!(previous == contents(&b));
    run.invoke("session.undo", step(&next, "undo"));
    same(&earlier, &run.status());
    run.close();
    assert_eq!(at(&run.resume(&b), "mechanical/cursor"), &Value::Int(0));
    run.close();
}

#[test]
fn editing_key_after_redo_of_first_action_never_undoes_it() {
    let tmp = Temp::new("edit-redo");
    let run = Run::new();
    let folder = tmp.0.join("b");
    let b = run.jumble(&folder);
    run.invoke("session.undo", step(&b, "undo"));
    run.invoke("session.redo", step(&run.status(), "redo"));
    let first = run.status();
    assert_eq!(at(&first, "mechanical/cursor"), &Value::Int(1));
    let before = contents(&folder);
    run.ok(unsafe { m6h_set_focus(run.0, M6H_FOCUS_TEXT) });
    run.key();
    assert!(contents(&folder) == before);
    same(&first, &run.status());
    run.close();
}

#[test]
fn posted_undo_finishes_both_steps_and_switches_before_the_next_ticket() {
    let tmp = Temp::new("posted-undo");
    let run = Run::new();
    let a = tmp.0.join("a");
    let b = tmp.0.join("b");
    let start = run.create(&a);
    run.jumble(&b);
    let post = |chord: &str| {
        let mut ticket = 0;
        run.ok(unsafe { m6h_key_post(run.0, chord.as_ptr(), chord.len(), 0, 0, 0, 0, &mut ticket) });
        ticket
    };
    // The first key holds the batch until the host lands it, leaving both later keys queued.
    let tickets = [post("Escape"), post("Ctrl+KeyZ"), post("KeyJ")];
    run.ok(unsafe { m6h_key_drain(run.0) });
    let mut last = 0;
    for (ticket, press) in tickets.into_iter().zip([M6H_PRESS_NONE, M6H_PRESS_OTHER, M6H_PRESS_COMMITTED]) {
        let mut answer = M6hKeyAnswer::default();
        run.ok(unsafe { m6h_key_poll(run.0, &mut answer) });
        assert_eq!(answer.ticket, ticket);
        run.ok(answer.code);
        assert_eq!(answer.press, press);
        assert!(answer.engine_revision > last);
        last = answer.engine_revision;
    }
    let moved = run.status();
    assert_eq!(at(&moved, "folder"), &path(&a));
    assert_ne!(at(&moved, "revision/digest"), at(&start, "revision/digest"));
    run.close();
    assert_eq!(at(&run.resume(&b), "mechanical/cursor"), &Value::Int(0));
    run.close();
}

#[test]
fn previous_is_inspectable_but_never_an_independent_solve() {
    let tmp = Temp::new("previous");
    let run = Run::new();
    let a = run.create(&tmp.0.join("a"));
    let b = tmp.0.join("b");
    run.create(&b);
    let copy = b.join("previous");
    let bytes = contents(&copy);
    let second = Run::new();
    let info = second.request(json::object([("inspect", path(&copy))]));
    assert_eq!(at(&info, "session"), at(&a, "session"));
    let resume = request("session.resume", json::object([("session", path(&copy)), ("menu", menu())]));
    assert_eq!(second.send(resume), M6H_E_SESSION);
    assert!(second.error().contains("recovery"));
    assert!(!copy.join("lock").exists());
    // Old copies with a lock are also protected.
    fs::write(copy.join("lock"), []).unwrap();
    let legacy = contents(&copy);
    let resume = request("session.resume", json::object([("session", path(&copy)), ("menu", menu())]));
    assert_eq!(second.send(resume), M6H_E_SESSION);
    assert!(legacy == contents(&copy));
    fs::remove_file(copy.join("lock")).unwrap();
    assert!(contents(&copy) == bytes);
    run.close();
}

#[test]
fn missing_previous_after_restart_refuses_local_undo() {
    let tmp = Temp::new("missing-previous");
    let run = Run::new();
    run.create(&tmp.0.join("a"));
    let b = tmp.0.join("b");
    run.create(&b);
    run.close();
    drop(run);
    fs::rename(b.join("previous"), tmp.0.join("gone")).unwrap();
    let run = Run::new();
    let next = run.resume(&b);
    let before = contents(&b);
    assert_eq!(run.send(request("session.undo", step(&next, "undo"))), M6H_E_SESSION);
    assert!(run.error().contains("recovery point"), "{}", run.error());
    assert!(contents(&b) == before);
    same(&next, &run.status());
    run.close();
}

#[test]
fn undo_restores_the_origins_own_twist_menu() {
    let tmp = Temp::new("origin-menu");
    let run = Run::new();
    run.create(&tmp.0.join("a"));
    run.key();
    let before = run.status();
    let Value::Object(mut args) = new_args(&tmp.0.join("b")) else { unreachable!() };
    args.insert("menu".into(), menu_b());
    let next = run.row("session.new", Value::Object(args));
    run.invoke("session.undo", step(&next, "undo"));
    same(&before, &run.status());
    run.close();
}

#[test]
fn resume_requires_an_absolute_folder_and_resolves_it_before_use() {
    let tmp = Temp::new("relative");
    let run = Run::new();
    let folder = tmp.0.join("solve");
    run.create(&folder);
    run.close();
    let cwd = std::env::current_dir().unwrap();
    let relative = cwd
        .ancestors()
        .enumerate()
        .find_map(|(levels, root)| {
            let tail = folder.strip_prefix(root).ok()?;
            Some((0..levels).fold(PathBuf::new(), |p, _| p.join("..")).join(tail))
        })
        .unwrap();
    assert_eq!(relative.canonicalize().unwrap(), folder.canonicalize().unwrap());
    let before = contents(&folder);
    let args = json::object([("session", path(&relative)), ("menu", menu())]);
    assert_eq!(run.send(request("session.resume", args)), M6H_E_SESSION);
    assert!(run.error().contains("absolute"));
    assert!(before == contents(&folder));
    let alias = folder.join("objects/..");
    assert_eq!(at(&run.resume(&alias), "folder"), &path(&folder));
    run.close();
}

#[test]
fn generic_resume_keeps_an_unread_notice_until_a_successful_answer_copy() {
    let tmp = Temp::new("unread");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    run.create(&folder);
    run.close();
    let file = folder.join("journal");
    let mut bytes = fs::read(&file).unwrap();
    bytes.extend_from_within(..5);
    fs::write(file, &bytes).unwrap();
    let args = json::object([("session", path(&folder)), ("menu", menu())]);
    let s = args.canonical();
    run.ok(unsafe { m6h_invoke(run.0, b"session.resume".as_ptr(), 14, s.as_ptr(), s.len(), &mut 0) });
    let mut size = 0;
    assert_eq!(unsafe { m6h_answer(run.0, ptr::null_mut(), 0, &mut size) }, M6H_E_INVALID_ARGUMENT);
    drop(run);
    let retry = Run::new();
    let answer = retry.invoke("session.resume", args);
    assert_eq!(at(&answer, "unfinished_step_dropped"), &Value::Bool(true));
    let backup = Path::new(at(&answer, "recovery_folder").as_str().unwrap());
    assert_eq!(fs::read(backup.join("journal")).unwrap(), bytes);
    retry.close();
    assert!(retry.resume(&folder).get("unfinished_step_dropped").is_none());
    retry.close();
}

#[test]
fn both_resume_routes_report_a_cut_even_when_epoch_acceptance_fails() {
    let tmp = Temp::new("cut");
    for generic in [false, true] {
        let run = Run::new();
        let folder = tmp.0.join(format!("solve-{generic}"));
        run.create(&folder);
        run.close();
        let file = folder.join("journal");
        let clean = fs::read(&file).unwrap();
        let mut torn = clean.clone();
        torn.extend_from_slice(&clean[..5]);
        fs::write(&file, &torn).unwrap();
        let args = json::object([("session", path(&folder)), ("menu", menu())]);
        let open = |run: &Run| {
            if generic {
                let s = args.canonical();
                unsafe { m6h_invoke(run.0, b"session.resume".as_ptr(), 14, s.as_ptr(), s.len(), &mut 0) }
            } else {
                run.send(request("session.resume", args.clone()))
            }
        };
        c600_session::command_store::fail_journal_sync(1, false);
        assert_eq!(open(&run), M6H_E_SESSION);
        assert_eq!(fs::read(&file).unwrap(), clean);
        assert!(run.error().contains("unfinished step was dropped"), "{}", run.error());
        let failure = run.answer();
        assert_eq!(at(&failure, "unfinished_step_dropped"), &Value::Bool(true));
        drop(run);
        let retry = Run::new();
        retry.ok(open(&retry));
        let success = retry.answer();
        assert_eq!(at(&success, "unfinished_step_dropped"), &Value::Bool(true));
        assert_eq!(at(&success, "recovery_folder"), at(&failure, "recovery_folder"));
        let backup = Path::new(at(&success, "recovery_folder").as_str().unwrap());
        assert_eq!(fs::read(backup.join("journal")).unwrap(), torn);
        retry.close();
        retry.ok(open(&retry));
        assert!(retry.answer().get("unfinished_step_dropped").is_none());
        retry.close();
    }
}

#[test]
fn undo_new_session_returns_to_original_folder_and_refuses_bad_origin() {
    let tmp = Temp::new("undo-origin");
    let a = tmp.0.join("a");
    let b = tmp.0.join("b");
    let run = Run::new();
    run.create(&a);
    run.key();
    let before = run.status();
    let next = run.create(&b);
    let prev_bytes = contents(&b.join("previous"));

    // Focus::Text Ctrl+KeyZ must not touch a, b, or b/previous even if a is locked.
    let a_lock = c600_session::command_store::SessionDisk::existing(&a).unwrap();
    let b_bytes = contents(&b);
    run.ok(unsafe { m6h_set_focus(run.0, M6H_FOCUS_TEXT) });
    let mut key_out = M6hKey::default();
    run.ok(unsafe { m6h_key_down(run.0, b"Ctrl+KeyZ".as_ptr(), 9, 0, &mut key_out) });
    assert_eq!(key_out.press, M6H_PRESS_NONE);
    assert_eq!(contents(&b), b_bytes);
    assert_eq!(contents(&b.join("previous")), prev_bytes);
    run.ok(unsafe { m6h_set_focus(run.0, M6H_FOCUS_PUZZLE) });

    // Locked earlier folder must refuse undo and change nothing.
    assert_eq!(run.send(request("session.undo", step(&next, "undo"))), M6H_E_SESSION);
    assert_eq!(contents(&b), b_bytes);
    assert_eq!(contents(&b.join("previous")), prev_bytes);
    same(&next, &run.status());
    drop(a_lock);

    // Modified earlier folder (different workspace.json) must refuse undo and change nothing.
    let a_ws = a.join("workspace.json");
    let orig_ws = fs::read(&a_ws).unwrap();
    fs::write(&a_ws, b"{}").unwrap();
    assert_eq!(run.send(request("session.undo", step(&next, "undo"))), M6H_E_SESSION);
    assert_eq!(contents(&b), b_bytes);
    assert_eq!(contents(&b.join("previous")), prev_bytes);
    fs::write(&a_ws, orig_ws).unwrap();

    // Missing earlier folder must refuse undo and change nothing.
    let a_moved = tmp.0.join("a-moved");
    fs::rename(&a, &a_moved).unwrap();
    assert_eq!(run.send(request("session.undo", step(&next, "undo"))), M6H_E_SESSION);
    assert_eq!(contents(&b), b_bytes);
    fs::rename(&a_moved, &a).unwrap();

    // Valid undo returns to a's OWN folder, never b/previous; further moves write to a/journal.
    run.invoke("session.undo", step(&next, "undo"));
    same(&before, &run.status());
    assert_eq!(at(&run.status(), "folder"), &path(&a));
    assert_eq!(contents(&b.join("previous")), prev_bytes);
    let a_journal_before = fs::read(a.join("journal")).unwrap();
    run.key();
    assert_ne!(fs::read(a.join("journal")).unwrap(), a_journal_before);
    assert_eq!(contents(&b.join("previous")), prev_bytes);

    // session.rollback targeting 0 also restores original folder.
    let after_a = run.status();
    let c = tmp.0.join("c");
    run.create(&c);
    run.key();
    let c_order = at(&run.status(), "mechanical/cursor").as_i64().unwrap();
    let rb = json::object([
        ("hint", json::object([("order", Value::Int(c_order)), ("target", Value::Int(0))])),
        ("confirm", Value::Bool(true)),
    ]);
    run.invoke("session.rollback", rb);
    same(&after_a, &run.status());
    assert_eq!(at(&run.status(), "folder"), &path(&a));
    run.close();
    drop(run);

    // After a restart (fresh host), undo of session.new must be refused and leave b untouched.
    let d = tmp.0.join("d");
    let run1 = Run::new();
    run1.resume(&a);
    let d_status = run1.create(&d);
    run1.close();
    drop(run1);
    let run2 = Run::new();
    let d_resumed = run2.resume(&d);
    let d_bytes = contents(&d);
    assert_eq!(run2.send(request("session.undo", step(&d_resumed, "undo"))), M6H_E_SESSION);
    assert_eq!(contents(&d), d_bytes);
    same(&d_status, &run2.status());
    run2.close();
}

#[test]
fn jumble_reset_at_solved_and_refused_reset_both_name_their_copy() {
    let tmp = Temp::new("jumble-reset");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    let start = run.create(&folder);
    run.invoke("jumble.on", json::object([("revision", at(&start, "revision").clone())]));
    let on = run.status();
    // Reset at solved poses must succeed.
    let reset_solved = run
        .row("session.reset", json::object([("session", at(&on, "session").clone()), ("confirm", Value::Bool(true))]));
    assert_eq!(at(&reset_solved, "revision/digest"), at(&on, "revision/digest"));
    let copy = named_copy(&folder, at(&reset_solved, "recovery_folder").as_str().unwrap());
    fs::remove_dir_all(copy).unwrap();
    run.close();
    let reopened = run.resume(&folder);
    run.key();
    // Protect orbit 0 so reset is refused by protection.
    run.invoke("protection.orbit.set", json::object([("orbits", Value::Array(vec![Value::Int(0)]))]));
    let before = run.status();
    assert_eq!(run.send(request("session.reset", reset_args(&reopened))), M6H_E_SESSION);
    // The copy was made before anything asked whether the reset is allowed, and it stays.
    let copy = named_copy(&folder, &run.error());
    assert_eq!(at(&run.answer(), "recovery_folder"), &path(&copy));
    same(&before, &run.status());
    // The other route in names it too.
    fs::remove_dir_all(copy).unwrap();
    let (row, args) = ("session.reset", reset_args(&reopened).canonical());
    let mut job = 0;
    let code = unsafe { m6h_invoke(run.0, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) };
    assert_eq!(code, M6H_E_SESSION);
    let copy = named_copy(&folder, &run.error());
    assert_eq!(at(&run.answer(), "recovery_folder"), &path(&copy));
    run.close();
}

/// P8-41: another host opens the copy of a reset as soon as it is there, plays on in it and closes it. Whatever comes
/// of the reset, what that host wrote stays, and the answer or the error names the copy.
#[test]
fn a_copy_that_another_host_took_up_outlives_every_end_of_the_reset() {
    use c600_session::command_store::fail_journal_sync;
    for end in ["success", "protected", "rolled back", "unknown", "not durable"] {
        let tmp = Temp::new(&format!("reset-{}", end.replace(' ', "-")));
        let folder = tmp.0.join("solve");
        let run = Run::new();
        let start = run.create(&folder);
        run.key();
        if end == "protected" {
            run.invoke("protection.orbit.set", json::object([("orbits", Value::Array(vec![Value::Int(0)]))]));
        }
        let before = run.status();
        let live = fs::read(folder.join("journal")).unwrap();
        let ready = |folder: &Path| {
            let whole = |copy: &PathBuf| copy.join("journal").exists() && !copy.join("unfinished").exists();
            copies(folder).into_iter().find(whole)
        };
        let theirs = std::rc::Rc::new(std::cell::RefCell::new(None));
        let (seen, inside, looked) = (theirs.clone(), folder.clone(), folder.clone());
        meanwhile(
            move || ready(&looked).is_some(),
            move || {
                let copy = ready(&inside).unwrap();
                let other = Run::new();
                other.resume(&copy);
                other.key();
                let played = other.status();
                other.close();
                *seen.borrow_mut() = Some((played, contents(&copy)));
                match end {
                    "rolled back" => fail_journal_sync(1, false),
                    "unknown" => fail_journal_sync(1, true),
                    "not durable" => return Err(std::io::Error::other("injected")),
                    _ => {}
                }
                Ok(())
            },
        );
        let code = run.send(request("session.reset", reset_args(&start)));
        c600_session::fresh::watch(None);
        assert_eq!(code == M6H_OK, end == "success", "{end}: {}", run.error());
        let named = if code == M6H_OK { run.answer().canonical() } else { run.error() };
        let copy = named_copy(&folder, &named);
        assert_eq!(at(&run.answer(), "recovery_folder"), &path(&copy), "{end}");
        let (played, bytes) = theirs.borrow_mut().take().expect("the other host was there");
        assert!(contents(&copy) == bytes, "{end}: the other host's solve changed");
        match end {
            "success" => assert_eq!(at(&run.answer(), "revision/digest"), at(&start, "revision/digest")),
            "unknown" => assert!(named.contains("unknown_outcome"), "{named}"),
            _ => {
                same(&before, &run.status());
                assert_eq!(fs::read(folder.join("journal")).unwrap(), live, "{end}");
            }
        }
        if end == "protected" {
            assert!(named.contains("protect"), "{named}");
        }
        drop(run);
        let again = Run::new();
        same(&played, &again.resume(&copy));
        again.close();
    }
}

#[test]
fn torn_tail_resume_saves_recovery_copy_cuts_tail_and_reports_drop() {
    let tmp = Temp::new("torn-resume");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    run.create(&folder);
    run.key();
    let before = run.status();
    run.close();

    let journal_path = folder.join("journal");
    let clean = fs::read(&journal_path).unwrap();
    let mut torn = clean.clone();
    torn.extend_from_slice(&clean[..5]);
    fs::write(&journal_path, &torn).unwrap();

    let resumed = run.resume(&folder);
    same(&before, &resumed);
    assert_eq!(at(&resumed, "unfinished_step_dropped"), &Value::Bool(true));
    // A recovery folder holds the exact pre-cut torn bytes.
    let recovery = named_copy(&folder, at(&resumed, "recovery_folder").as_str().unwrap());
    assert_eq!(fs::read(recovery.join("journal")).unwrap(), torn);
    // The live journal is clean (no torn tail).
    let after = fs::read(&journal_path).unwrap();
    assert_eq!(c600_session::journal::scan(&after).tail, c600_session::journal::Tail::Clean);
    run.close();
}

#[test]
fn practice_and_inspect_work_without_lock_file_and_with_layout_redo_and_jumble() {
    let tmp = Temp::new("readonly-practice");
    let folder = tmp.0.join("solve");
    let fixture_dir = tmp.0.join("fixture");
    let assets = repo().join("assets");
    let kernel = Arc::new(c600_kernel::Kernel::load(&assets).unwrap());
    fixture::write_for(
        c600_shell_host::turns::Puzzle::JumbleOn,
        kernel.clone(),
        &assets,
        Path::new(menu().as_str().unwrap()),
        &fixture_dir,
        &["KeyK"],
    )
    .unwrap();
    // Remove lock file from fixture session to prove practice reads without lock file or write.
    fs::remove_file(fixture_dir.join("session/lock")).unwrap();
    let fixture_before = contents(&fixture_dir.join("session"));

    // Create a solve with both mechanical redo AND layout history (undo + redo) before entering practice.
    let run = Run::new();
    run.create(&folder);
    run.key();
    run.key();
    run.invoke("session.undo", step(&run.status(), "undo"));
    run.close();
    {
        // Append two layout-history steps (`theme.select`) and one `layout.undo` to the journal so the
        // solve carries a non-empty layout history with redo into and back out of practice.
        struct AcceptBlock;
        impl c600_command::Provenance for AcceptBlock {
            fn check(&self, _: &[u8]) -> Result<(), c600_command::Error> {
                Ok(())
            }
            fn admit(&self, _: &[u8]) -> Result<(), c600_command::Error> {
                Ok(())
            }
        }
        let disk = c600_session::disk::FsDisk::new(&folder).unwrap();
        let store = c600_session::JournalStore::open(Box::new(disk)).unwrap();
        let sec = c600_command::Secret::launch();
        let mut layer =
            c600_command::CommandLayer::open(kernel.clone(), c600_command::Table::h08(), sec.clone(), store).unwrap();
        layer.set_provenance(Box::new(AcceptBlock));
        layer
            .serve_row("theme.select", c600_command::Overlay { module: "tools/design".into(), entry: "theme".into() })
            .unwrap();
        let mut shell = c600_command::Shell::new(sec, "layout");
        for theme in ["dawn", "dusk"] {
            let job =
                shell.invoke(&mut layer, "theme.select", json::object([("family", text(theme))])).unwrap().job.unwrap();
            layer.take_program_job().unwrap();
            let rec = c600_command::RecordValue { payload: text(theme), provenance: "b".into() };
            let out = c600_command::JobOutput {
                value: Value::Null,
                views: vec![],
                records: [("design/theme".to_owned(), rec)].into_iter().collect(),
            };
            layer.finish_program_job_with(job, Ok(out)).unwrap();
        }
        let lhint = layer.layout_hint(c600_command::Direction::Undo).unwrap().to_json();
        shell.invoke(&mut layer, "layout.undo", json::object([("hint", lhint)])).unwrap();
    }
    let before = run.resume(&folder);
    assert_ne!(at(&before, "mechanical/redo"), &Value::Null);
    assert_eq!(at(&before, "workspace/cursor"), &Value::Int(1));
    assert_ne!(at(&before, "workspace/redo"), &Value::Null);

    // Inspect works on a folder without a lock file, AND while another session is open/locked!
    let summary = run.request(json::object([("inspect", path(&fixture_dir.join("session")))]));
    assert_eq!(at(&summary, "damage"), &Value::Null);
    assert_eq!(contents(&fixture_dir.join("session")), fixture_before);
    assert!(!fixture_dir.join("session/lock").exists());

    // Practice opens the Jumble-on fixture without creating or locking fixture/session/lock.
    let practice = tmp.0.join("practice");
    let args = json::object([
        ("session", path(&practice)),
        ("fixture", path(&fixture_dir.join("fixture.json"))),
        ("confirm", Value::Bool(true)),
    ]);
    let copy = run.row("session.practice", args);
    assert_eq!(at(&copy, "revision/mode"), &text("jumble_on"));
    assert_eq!(contents(&fixture_dir.join("session")), fixture_before);
    assert!(!fixture_dir.join("session/lock").exists());

    // Return from practice restores move redo stack cleanly.
    let mut leave = at(&copy, "practice").clone();
    if let Value::Object(fields) = &mut leave {
        fields.insert("confirm".into(), Value::Bool(true));
    }
    let returned = run.row("session.practice", leave);
    same(&before, &returned);
    run.close();
}

#[test]
fn pane_preview_cleared_on_session_switch_even_when_core_clear_fails() {
    use std::ffi::c_void;
    unsafe extern "C" fn poses_fail_clear(
        _ctx: *mut c_void,
        _rev: u64,
        _idx: *const i32,
        idx_len: u32,
        _rows: *const f32,
        _lat: *const i32,
        _lat_len: u32,
        _mask: *const u8,
    ) -> i32 {
        if idx_len == 0 {
            -1
        } else {
            0
        }
    }
    unsafe extern "C" fn transform_ok(
        _ctx: *mut c_void,
        _rev: u64,
        _u: *const f32,
        _v: *const f32,
        _angle: f32,
        _mask: *const u8,
        _count: u32,
        _phase: f32,
    ) -> i32 {
        0
    }

    let tmp = Temp::new("preview-clear");
    let a = tmp.0.join("a");
    let b = tmp.0.join("b");
    let run = Run::new();
    run.ok(unsafe { preview::m6h_preview_bind(run.0, Some(poses_fail_clear), Some(transform_ok)) });
    let start = run.create(&a);
    run.invoke("jumble.on", json::object([("revision", at(&start, "revision").clone())]));
    for _ in 0..2 {
        unsafe { (*run.1).fake.complete() };
        run.ok(unsafe { m6h_pump(run.0) });
    }
    let letters: [[u32; 2]; 2] = [[0, 1], [0, 2]];
    run.ok(unsafe { preview::m6h_preview_build(run.0, letters.as_ptr(), 2) });
    run.close();
    run.resume(&a);
    // Settle the fake core so revision == assigned.
    for _ in 0..2 {
        unsafe { (*run.1).fake.complete() };
        run.ok(unsafe { m6h_pump(run.0) });
    }
    run.ok(unsafe { preview::m6h_preview_build(run.0, letters.as_ptr(), 2) });
    let id = at(&run.answer(), "id").as_i64().unwrap() as u64;

    // Switching sessions retires the old session; core clear fails, yet pending preview must still be cleared.
    run.create(&b);
    let mut moved = vec![0u8; c600_render::abi::PIECES];
    assert_eq!(
        unsafe { preview::m6h_preview_moved(run.0, id, moved.as_mut_ptr(), moved.len() as u32) },
        M6H_E_INVALID_ARGUMENT
    );
    run.close();
}

#[test]
fn c_interface_validation_close_out_pass_and_measured_run_guard() {
    let tmp = Temp::new("c-abi");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    run.create(&folder);
    run.close();

    // Closing again with no session open must write *out_pass = 0 and clear m6h_check.
    let mut pass = 99u32;
    assert_eq!(unsafe { m6h_close_session(run.0, 0, &mut pass) }, M6H_E_SESSION);
    assert_eq!(pass, 0, "out_pass must be zeroed on close error");
    assert_eq!(read(|b, n, s| unsafe { m6h_check(run.0, b, n, s) }), "");

    // Malformed m6h_lifecycle requests must fail with M6H_E_INVALID_ARGUMENT.
    for bad in [
        r#"{"row":""}"#,
        r#"{"row":123}"#,
        r#"{"unknown":1}"#,
        r#"{"files":123}"#,
        r#"{"args":{}}"#,
        r#"{"inspect":123}"#,
    ] {
        let code = unsafe { m6h_lifecycle(run.0, bad.as_ptr(), bad.len()) };
        assert_eq!(code, M6H_E_INVALID_ARGUMENT, "expected INVALID_ARGUMENT for {bad}");
    }

    // Malformed m6h_session_inventory JSON must return M6H_E_INVALID_ARGUMENT.
    let bad_json = b"{not-json";
    assert_eq!(unsafe { m6h_session_inventory(run.0, bad_json.as_ptr(), bad_json.len()) }, M6H_E_INVALID_ARGUMENT);

    // session.resume must refuse to replace a measured run opened by m6h_open_session.
    let measured_run = Run::new();
    let measured = tmp.0.join("measured");
    let menu_s = menu().as_str().unwrap().to_owned();
    let meas_s = measured.to_str().unwrap();
    measured_run.ok(unsafe {
        m6h_open_session(
            measured_run.0,
            M6H_PUZZLE_JUMBLE_OFF,
            meas_s.as_ptr(),
            meas_s.len(),
            menu_s.as_ptr(),
            menu_s.len(),
            ptr::null(),
            0,
            ptr::null_mut(),
        )
    });
    assert_eq!(
        measured_run.send(request("session.resume", json::object([("session", path(&folder)), ("menu", menu())]))),
        M6H_E_SESSION
    );
    let mut pass = 0;
    measured_run.ok(unsafe { m6h_close_session(measured_run.0, 0, &mut pass) });
}

#[test]
fn live_jumble_on_updates_twist_keymap_immediately() {
    let tmp = Temp::new("live-jumble");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    let start = run.create(&folder);
    run.invoke("jumble.on", json::object([("revision", at(&start, "revision").clone())]));
    let on = run.status();
    // Without closing and reopening, KeyJ must commit jumble.twist.menu and advance the pose digest.
    let mut key = M6hKey::default();
    run.ok(unsafe { m6h_key_down(run.0, b"KeyJ".as_ptr(), 4, 0, &mut key) });
    run.ok(unsafe { m6h_key_up(run.0, b"KeyJ".as_ptr(), 4) });
    assert_eq!(key.press, M6H_PRESS_COMMITTED);
    let after = run.status();
    assert_ne!(at(&on, "revision/digest"), at(&after, "revision/digest"));
    let transform = || {
        let mut moving = vec![0; c600_render::abi::PIECES];
        unsafe { m6h_twist_transform(run.0, 0, 6, [0.; 8].as_mut_ptr(), &mut 0., moving.as_mut_ptr(), &mut 0, &mut 0) }
    };
    run.ok(transform());
    run.invoke("session.undo", step(&after, "undo"));
    run.invoke("session.undo", step(&run.status(), "undo"));
    assert_eq!(transform(), M6H_E_SESSION);
    run.invoke("session.redo", step(&run.status(), "redo"));
    run.ok(transform());
    run.close();
}

#[test]
fn new_session_puzzle_option_jumble_on_undo_and_failed_entry() {
    let tmp = Temp::new("new-puzzle");
    let a = tmp.0.join("a");
    let b = tmp.0.join("b");
    let bad = tmp.0.join("bad");
    let run = Run::new();

    // Default puzzle is jumble-off.
    let a_start = run.create(&a);
    assert_eq!(at(&a_start, "revision/mode"), &text("jumble_off"));
    run.key();
    let a_moved = run.status();

    // Invalid puzzle value is refused and leaves no folder.
    let mut bad_args = new_args(&bad);
    if let Value::Object(fields) = &mut bad_args {
        fields.insert("puzzle".into(), text("bogus"));
    }
    assert_eq!(run.send(request("session.new", bad_args)), M6H_E_SESSION);
    assert!(!bad.exists());
    same(&a_moved, &run.status());

    // puzzle: "jumble-on" starts in jumble_on with session.new + jumble.on recorded.
    let mut b_args = new_args(&b);
    if let Value::Object(fields) = &mut b_args {
        fields.insert("puzzle".into(), text("jumble-on"));
    }
    let b_start = run.row("session.new", b_args);
    assert_eq!(at(&b_start, "revision/mode"), &text("jumble_on"));
    assert_eq!(at(&b_start, "mechanical/cursor"), &Value::Int(2));

    // Undoing session.new (jumble-on) goes back over BOTH jumble.on and session.new to a's folder!
    run.invoke("session.undo", step(&b_start, "undo"));
    same(&a_moved, &run.status());
    assert_eq!(at(&run.status(), "folder"), &path(&a));

    // Create another jumble-on session, twist, close, and reopen asking for jumble-off -> keeps jumble_on!
    let c = tmp.0.join("c");
    let mut c_args = new_args(&c);
    if let Value::Object(fields) = &mut c_args {
        fields.insert("puzzle".into(), text("jumble-on"));
    }
    let c_start = run.row("session.new", c_args);
    run.key();
    let c_moved = run.status();
    assert_ne!(at(&c_start, "revision/digest"), at(&c_moved, "revision/digest"));

    // Failed jumble.on (unreadable menu file) leaves no folder and keeps earlier solve open!
    let failed_dir = tmp.0.join("failed-jumble");
    let failed_args = json::object([
        ("session", path(&failed_dir)),
        ("menu", path(&tmp.0.join("no-such-menu.json"))),
        ("puzzle", text("jumble-on")),
        ("confirm", Value::Bool(true)),
    ]);
    assert_eq!(run.send(request("session.new", failed_args)), M6H_E_SESSION);
    assert!(!failed_dir.exists());
    same(&c_moved, &run.status());

    run.close();
    let c_reopened = run
        .row("session.resume", json::object([("session", path(&c)), ("menu", menu()), ("puzzle", text("jumble-off"))]));
    same(&c_moved, &c_reopened);
    assert_eq!(at(&c_reopened, "revision/mode"), &text("jumble_on"));
    run.close();

    // Undoing a standalone `session.new` (`jumble-on`, no earlier solve) also goes back over both steps.
    let solo = tmp.0.join("solo");
    let mut solo_args = new_args(&solo);
    if let Value::Object(fields) = &mut solo_args {
        fields.insert("puzzle".into(), text("jumble-on"));
    }
    let solo_start = run.row("session.new", solo_args);
    assert_eq!(at(&solo_start, "mechanical/cursor"), &Value::Int(2));
    run.invoke("session.undo", step(&solo_start, "undo"));
    let undone = run.status();
    assert_eq!(at(&undone, "mechanical/cursor"), &Value::Int(0));
    assert_eq!(at(&undone, "revision/mode"), &text("jumble_off"));
    run.close();
}

#[test]
fn resume_rejects_wrong_menu_even_without_workspace_json() {
    let tmp = Temp::new("menu-pin");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    run.create(&folder);
    run.key();
    run.close();
    fs::remove_file(folder.join("workspace.json")).unwrap();
    // Missing workspace.json on a session.new journal would fail missing inventory unless we test with a
    // plain journal or different menu. Check different menu is refused by the rotation pin loop before inventory!
    assert_eq!(
        run.send(request("session.resume", json::object([("session", path(&folder)), ("menu", menu_b())]))),
        M6H_E_SESSION
    );
    assert!(run.error().contains("different twist menu"), "{}", run.error());
}

#[test]
fn session_in_recovery_can_close_and_releases_lock() {
    let tmp = Temp::new("recovery-close");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    run.create(&folder);
    run.key();
    let journal = folder.join("journal");
    let mut perms = fs::metadata(&journal).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(&journal, perms.clone()).unwrap();
    // Twist fails both append and rollback truncate, putting CommandLayer into read-only recovery (COMMIT_FATE).
    run.key();
    // Even while in recovery, m6h_close_session succeeds, releases the session/lock, and reports not whole.
    let mut pass = 99u32;
    run.ok(unsafe { m6h_close_session(run.0, 0, &mut pass) });
    assert_eq!(pass, 0, "closing a session in recovery must report pass=0");
    let check = json::parse(read(|b, n, s| unsafe { m6h_check(run.0, b, n, s) }).as_bytes()).unwrap();
    assert_eq!(at(&check, "pass"), &Value::Bool(false));
    assert_eq!(at(&check, "whole"), &Value::Bool(false));
    assert!(at(&check, "reason").as_str().is_some_and(|s| !s.is_empty()));
    // Restore writable permission and verify the lock was released.
    perms.set_readonly(false);
    fs::set_permissions(&journal, perms).unwrap();
    let locked =
        c600_session::command_store::SessionDisk::existing(&folder).expect("lock must be released after close");
    drop(locked);
}

#[test]
fn os_random_source_is_fresh_and_failure_refuses_session() {
    let tmp = Temp::new("rand");
    let a = tmp.0.join("a");
    let b = tmp.0.join("b");
    let run = Run::new();
    let s1 = lifecycle::secret(&a).unwrap();
    let s2 = lifecycle::secret(&a).unwrap();
    let k = Arc::new(c600_kernel::Kernel::load(&repo().join("assets")).unwrap());
    let binding = c600_command::TokenBinding {
        nonce: 1,
        session: "s".into(),
        epoch: 1,
        command: "c".into(),
        row: "r".into(),
        args: "a".into(),
        identity: k.identity().model_id.clone(),
        preview: None,
        revision: Some((0, 0)),
        hint: None,
    };
    let tok = c600_command::Token::mint(&s1, binding);
    assert!(tok.verify(&s1) && !tok.verify(&s2), "OS random secrets must be fresh");

    run.create(&a);
    let before = run.status();
    lifecycle::set_random_fault(true);
    assert!(lifecycle::secret(&b).is_err());
    assert_eq!(run.send(request("session.new", new_args(&b))), M6H_E_SESSION);
    lifecycle::set_random_fault(false);
    assert!(!b.exists());
    same(&before, &run.status());
    run.close();
}

#[test]
fn host_write_failures_table_for_staging_checkpoint_save_and_torn_backup() {
    use c600_shell_host::lifecycle::reset_write_fault;
    struct ClearFault;
    impl Drop for ClearFault {
        fn drop(&mut self) {
            reset_write_fault(0);
        }
    }
    let _guard = ClearFault;

    let tmp = Temp::new("write-table");
    let run = Run::new();
    let live = tmp.0.join("live");
    run.create(&live);
    run.key();
    let live_status = run.status();

    // 1. Table over every write of staging (`session.new` for both jumble-off and jumble-on).
    for puzzle in ["jumble-off", "jumble-on"] {
        let probe = tmp.0.join(format!("probe-{puzzle}"));
        let mut probe_args = new_args(&probe);
        if let Value::Object(fields) = &mut probe_args {
            fields.insert("puzzle".into(), text(puzzle));
        }
        reset_write_fault(0);
        run.row("session.new", probe_args);
        let total = reset_write_fault(0);
        assert!(total > 0);
        // Return to `live` for the failure loop.
        run.close();
        run.resume(&live);
        let before = run.status();
        let mut before_bytes = contents(&live);
        for step in 1..=total {
            let dest = tmp.0.join(format!("stage-{puzzle}-{step}"));
            let mut args = new_args(&dest);
            if let Value::Object(fields) = &mut args {
                fields.insert("puzzle".into(), text(puzzle));
            }
            reset_write_fault(step);
            assert_eq!(run.send(request("session.new", args)), M6H_E_SESSION, "staging {puzzle} write {step}/{total}");
            assert_eq!(reset_write_fault(0), step);
            assert!(run.error().contains(&format!("injected host write failure at step {step}")));
            // The last two are the sync after the session began to exist, and its opening: it stays, and the error says so.
            let made = step + 1 >= total;
            assert_eq!(dest.exists(), made, "failed staging {puzzle} write {step}/{total}: destination folder");
            assert_eq!(run.error().contains("was made, but it is not open"), made, "{}", run.error());
            same(&before, &run.status());
            assert_eq!(contents(&live), before_bytes);
            if made {
                run.close();
                run.resume(&dest);
                run.close();
                run.resume(&live);
                before_bytes = contents(&live);
            }
        }
    }

    // 2. Table over every write of checkpoint (`session.reset`).
    let reset_probe_dir = tmp.0.join("reset-probe");
    run.close();
    run.create(&reset_probe_dir);
    run.key();
    let sid = at(&run.status(), "session").clone();
    reset_write_fault(0);
    run.row("session.reset", json::object([("session", sid.clone()), ("confirm", Value::Bool(true))]));
    let total_ckpt = reset_write_fault(0);
    assert!(total_ckpt > 0);
    run.close();

    run.resume(&live);
    let sid = at(&run.status(), "session").clone();
    let before = run.status();
    let before_bytes = contents(&live);
    for step in 1..=total_ckpt {
        reset_write_fault(step);
        assert_eq!(
            run.send(request(
                "session.reset",
                json::object([("session", sid.clone()), ("confirm", Value::Bool(true))])
            )),
            M6H_E_SESSION,
            "checkpoint write {step}/{total_ckpt}"
        );
        assert_eq!(reset_write_fault(0), step);
        assert!(run.error().contains(&format!("injected host write failure at step {step}")));
        // The last one is the sync after the copy began to exist: it stays, and nothing was reset.
        if step == total_ckpt {
            fs::remove_dir_all(named_copy(&live, &run.error())).unwrap();
        }
        same(&before, &run.status());
        assert_eq!(contents(&live), before_bytes);
    }

    // 3. Table over every write of `save()` (`m6h_session_inventory`), including post-rename `sync_directory`.
    let make_snap = |rev: &Value, pref: &str| {
        let inv = json::object([
            ("active", Value::Null),
            ("tabs", Value::Array(vec![])),
            ("preferences", text(pref)),
            ("start_actions", Value::Array(vec![])),
        ]);
        json::object([("revision", rev.clone()), ("inventory", inv)]).canonical()
    };
    let rev = at(&run.status(), "revision").clone();
    let snap_probe = make_snap(&rev, "probe");
    reset_write_fault(0);
    run.ok(unsafe { m6h_session_inventory(run.0, snap_probe.as_ptr(), snap_probe.len()) });
    let total_save = reset_write_fault(0);
    assert!(total_save >= 5, "expected create/write/sync/rename/sync_dir writes, got {total_save}");
    for step in 1..=total_save {
        let rev = at(&run.status(), "revision").clone();
        let snap = make_snap(&rev, &format!("step-{step}"));
        reset_write_fault(step);
        assert_eq!(
            unsafe { m6h_session_inventory(run.0, snap.as_ptr(), snap.len()) },
            M6H_E_SESSION,
            "save write {step}/{total_save}"
        );
        assert_eq!(reset_write_fault(0), step);
        assert!(run.error().contains(&format!("injected host write failure at step {step}")), "{}", run.error());
        let expected = if step == 5 { text("step-5") } else { text("probe") };
        assert_eq!(at(&run.status(), "inventory/preferences"), &expected);
        // No temp file left behind, and `close()` must still succeed (even after post-rename sync_directory fails!).
        assert!(
            !fs::read_dir(&live).unwrap().any(|e| e.unwrap().file_name().to_string_lossy().starts_with(".workspace-")),
            "leftover temp file at save write {step}"
        );
        run.close();
        assert_eq!(at(&run.resume(&live), "inventory/preferences"), &expected);
    }
    run.close();
    let _ = live_status;

    // 4. Table over every write of torn-tail backup during `session.resume`.
    let torn_dir = tmp.0.join("torn-table");
    run.create(&torn_dir);
    run.key();
    let expected = run.status();
    run.close();
    let journal_path = torn_dir.join("journal");
    let clean = fs::read(&journal_path).unwrap();
    let mut torn = clean.clone();
    torn.extend_from_slice(&clean[..5]);

    // Measure torn backup write count on a copy.
    let torn_probe = tmp.0.join("torn-probe");
    run.create(&torn_probe);
    run.key();
    run.close();
    let probe_j = torn_probe.join("journal");
    let probe_clean = fs::read(&probe_j).unwrap();
    let mut probe_torn = probe_clean.clone();
    probe_torn.extend_from_slice(&probe_clean[..5]);
    fs::write(&probe_j, &probe_torn).unwrap();
    reset_write_fault(0);
    run.resume(&torn_probe);
    let total_torn = reset_write_fault(0);
    assert!(total_torn > 0);
    run.close();

    fs::write(&journal_path, &torn).unwrap();
    // P8-51: a copy that an earlier try left changes nothing of this. Each try makes its own, and only that one counts.
    let mut earlier: Vec<PathBuf> = Vec::new();
    for _ in 0..2 {
        for step in 1..=total_torn {
            reset_write_fault(step);
            assert_eq!(
                run.send(request("session.resume", json::object([("session", path(&torn_dir)), ("menu", menu())]))),
                M6H_E_SESSION,
                "torn backup write {step}/{total_torn}"
            );
            assert_eq!(reset_write_fault(0), step);
            assert!(run.error().contains(&format!("injected host write failure at step {step}")));
            // Failed backup must NEVER cut the torn journal. Only one that was there already when a sync failed stays.
            assert_eq!(fs::read(&journal_path).unwrap(), torn, "journal mutated on failed torn backup write {step}");
            let new: Vec<PathBuf> = copies(&torn_dir).into_iter().filter(|copy| !earlier.contains(copy)).collect();
            assert_eq!(new.len(), usize::from(step == total_torn), "{}", run.error());
            for copy in new {
                assert!(run.error().contains(copy.to_str().unwrap()), "{}", run.error());
                // What somebody makes of it later is no matter.
                fs::remove_file(copy.join("lock")).unwrap();
                earlier.push(copy);
            }
        }
    }
    // Once healed, resume succeeds, cuts the tail, and names the newest copy, which is whole.
    let kept: Vec<_> = earlier.iter().map(|copy| contents(copy)).collect();
    let resumed = run.resume(&torn_dir);
    same(&expected, &resumed);
    assert_eq!(at(&resumed, "unfinished_step_dropped"), &Value::Bool(true));
    let named = PathBuf::from(at(&resumed, "recovery_folder").as_str().unwrap());
    assert!(!earlier.contains(&named) && copies(&torn_dir).contains(&named), "{named:?}");
    assert_eq!(fs::read(named.join("journal")).unwrap(), torn);
    assert!(named.join("lock").exists());
    assert_eq!(fs::read(&journal_path).unwrap()[..clean.len()], clean);
    for (copy, mut before) in earlier.iter().zip(kept) {
        before.remove(&copy.join("unfinished-step")).expect("nobody was told of it before");
        assert!(contents(copy) == before, "an earlier copy changed");
    }
    // The caller was told, and is not told of an earlier copy later.
    run.close();
    assert!(run.resume(&torn_dir).get("unfinished_step_dropped").is_none());
    run.close();
}

/// Takes away what earlier runs left of copies in the solve `folder`, those that were not finished included.
fn without_copies(folder: &Path) {
    for left in walk::unfinished(folder).into_iter().chain(copies(folder)) {
        // A note that somebody put in the stead of a copy is a file.
        let _ = if left.is_dir() { fs::remove_dir_all(left) } else { fs::remove_file(left) };
    }
}

/// Rules 1 to 4 and 7 for the copy before a reset: whatever happens at a step of its making, the solve is reset only
/// after the copy is whole and durable.
#[test]
fn every_step_of_the_copy_before_a_reset() {
    let tmp = Temp::new("reset-walk");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    let status = run.create(&folder);
    run.key();
    // The first reset adds an object, which every later copy has too.
    run.row("session.reset", reset_args(&status));
    let journal = std::cell::RefCell::new(Vec::new());
    let other = std::rc::Rc::new(Run::new());
    let rival = other.clone();
    walk::Walk {
        prepare: &|| {
            without_copies(&folder);
            *journal.borrow_mut() = fs::read(folder.join("journal")).unwrap();
        },
        make: &|| {
            if run.send(request("session.reset", reset_args(&status))) == M6H_OK {
                return Ok(());
            }
            assert_eq!(fs::read(folder.join("journal")).unwrap(), *journal.borrow());
            Err(run.error())
        },
        rival: std::rc::Rc::new(move |place| rival.shortly("session.new", new_args(place))),
        opens: &|place| {
            if place == folder {
                return Ok(());
            }
            other.shortly("session.resume", json::object([("session", path(place)), ("menu", menu())]))
        },
        still: &|what| assert_eq!(at(&run.status(), "folder"), &path(&folder), "{what}"),
        nested: true,
        steps: "Barrier 3, Check 4, File 5, Folder 3, Publish 1, Sync 5, Write 5",
        part: (0, 1),
    }
    .walk();
    run.close();
}

/// The same for the copy of a torn journal: the journal is cut only after its copy is whole and durable.
#[test]
fn every_step_of_the_copy_of_a_torn_journal() {
    let tmp = Temp::new("torn-walk");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    run.create(&folder);
    run.key();
    run.close();
    let mut torn = fs::read(folder.join("journal")).unwrap();
    torn.extend_from_slice(&torn[..5].to_vec());
    let bytes = torn.clone();
    walk::Walk {
        prepare: &|| {
            without_copies(&folder);
            fs::write(folder.join("journal"), &torn).unwrap();
        },
        make: &|| {
            let resume = json::object([("session", path(&folder)), ("menu", menu())]);
            if run.send(request("session.resume", resume)) == M6H_OK {
                run.close();
                assert!(fs::read(folder.join("journal")).unwrap().starts_with(&torn[..torn.len() - 5]));
                return Ok(());
            }
            assert!(fs::read(folder.join("journal")).unwrap() == torn);
            Err(run.error())
        },
        rival: std::rc::Rc::new(move |place| {
            use c600_session::{admission::SOLVE, Fresh};
            let fresh = Fresh::start(place, SOLVE).map_err(|e| e.to_string())?;
            fresh
                .file("journal", &bytes)
                .and_then(|()| fresh.file("unfinished-step", &[]))
                .map_err(|e| e.to_string())?;
            fresh.publish(|| Ok(())).map(drop).map_err(|e| e.to_string())
        }),
        opens: &|place| {
            c600_session::refuse_unfinished(place).map_err(|e| e.to_string())?;
            if place != folder {
                assert!(fs::read(place.join("journal")).unwrap() == torn);
                assert!(place.join("unfinished-step").exists() && place.join("lock").exists());
            }
            Ok(())
        },
        still: &|_| (),
        nested: true,
        steps: "Barrier 2, Check 4, File 3, Folder 2, Publish 1, Sync 3, Write 3",
        part: (0, 1),
    }
    .walk();
}

/// Rule 5: what somebody does with a new solve right after it was published stays, whatever it is. The creator says that
/// the solve is there and not open, and the solve that was open before still is.
#[test]
fn a_solve_that_somebody_took_first_stands_and_is_not_opened() {
    let tmp = Temp::new("taken");
    let menu_file = tmp.0.join("menu.json");
    let live = tmp.0.join("live");
    let run = Run::new();
    run.create(&live);
    for direct in [false, true] {
        for what in ["hold", "open", "key", "undo", "texts", "menu"] {
            fs::copy(menu().as_str().unwrap(), &menu_file).unwrap();
            let place = tmp.0.join(format!("{what}-{direct}"));
            let theirs = std::rc::Rc::new(std::cell::RefCell::new(None));
            let (seen, looked, folder, menu_at) = (theirs.clone(), place.clone(), place.clone(), menu_file.clone());
            meanwhile(
                move || looked.join("journal").exists(),
                move || {
                    if what == "menu" {
                        fs::copy(menu_b().as_str().unwrap(), menu_at)?;
                        *seen.borrow_mut() = Some((None, contents(&folder)));
                        return Ok(());
                    }
                    let other = Run::new();
                    let puzzle = text(if direct { "jumble-off" } else { "jumble-on" });
                    let args = [("session", path(&folder)), ("menu", menu()), ("puzzle", puzzle)];
                    other.row("session.resume", json::object(args));
                    if what == "key" || what == "undo" {
                        other.key();
                    }
                    if what == "undo" {
                        other.invoke("session.undo", step(&other.status(), "undo"));
                    }
                    if what == "texts" {
                        let texts =
                            json::parse(br#"{"active":null,"tabs":[],"preferences":"dark","start_actions":[]}"#);
                        let revision = at(&other.status(), "revision").clone();
                        let texts = json::object([("revision", revision), ("inventory", texts.unwrap())]).canonical();
                        other.ok(unsafe { m6h_session_inventory(other.0, texts.as_ptr(), texts.len()) });
                    }
                    if what != "hold" {
                        other.close();
                    }
                    *seen.borrow_mut() = Some((Some(other), contents(&folder)));
                    Ok(())
                },
            );
            let direct_run = Run::new();
            let before = run.status();
            let why = if direct {
                let (at, menu, none, mut revision) = (place.to_str().unwrap(), path(&menu_file), ptr::null(), 0);
                let menu = menu.as_str().unwrap();
                let code = unsafe {
                    let (at, at_len, menu, menu_len) = (at.as_ptr(), at.len(), menu.as_ptr(), menu.len());
                    m6h_open_session(
                        direct_run.0,
                        M6H_PUZZLE_JUMBLE_OFF,
                        at,
                        at_len,
                        menu,
                        menu_len,
                        none,
                        0,
                        &mut revision,
                    )
                };
                assert_ne!(code, M6H_OK, "{what}");
                direct_run.error()
            } else {
                let Value::Object(mut args) = new_args(&place) else { unreachable!() };
                args.insert("menu".into(), path(&menu_file));
                args.insert("puzzle".into(), text("jumble-on"));
                assert_eq!(run.send(request("session.new", Value::Object(args))), M6H_E_SESSION, "{what}");
                run.error()
            };
            c600_session::fresh::watch(None);
            let made = format!("the session in `{}` was made, but it is not open", place.display());
            assert!(why.contains(&made), "{direct}, {what}: {why}");
            same(&before, &run.status());
            let (other, bytes) = theirs.borrow_mut().take().expect("somebody was there");
            assert!(contents(&place) == bytes, "{direct}, {what}: the solve that somebody took changed");
            // It is a whole solve, and theirs if they still hold it.
            if what == "hold" {
                assert!(why.contains("session_locked"), "{why}");
                other.unwrap().close();
            } else {
                assert_eq!(why.contains("the twist menu file changed"), direct && what == "menu", "{why}");
                assert_eq!(why.contains("another program changed `journal`"), what != "menu", "{why}");
            }
            let puzzle = text(if direct { "jumble-off" } else { "jumble-on" });
            direct_run
                .shortly(
                    "session.resume",
                    json::object([("session", path(&place)), ("menu", menu()), ("puzzle", puzzle)]),
                )
                .unwrap();
        }
    }
    run.close();
}

/// An open solve writes in place into its journal alone, so one that has another name outside is not opened.
#[test]
fn a_solve_whose_journal_has_another_name_is_not_opened() {
    let tmp = Temp::new("names");
    let folder = tmp.0.join("solve");
    let run = Run::new();
    run.create(&folder);
    run.key();
    run.close();
    let (whole, outside) = (contents(&folder), tmp.0.join("outside"));
    fs::hard_link(folder.join("journal"), &outside).unwrap();
    let resume = json::object([("session", path(&folder)), ("menu", menu())]);
    assert_eq!(run.send(request("session.resume", resume)), M6H_E_SESSION);
    assert!(contents(&folder) == whole, "{}", run.error());
    fs::remove_file(outside).unwrap();
    run.resume(&folder);
    run.close();
}

/// Rule 5: every field that a caller gets is the one that it got when a session was still built in its own folder. What
/// is different is listed here.
#[test]
fn a_caller_gets_what_it_got_before() {
    type Fields<'a> = std::collections::BTreeMap<&'a str, &'a str>;
    const OVERLAY: &str = "d192cdb4035979d847a49c39e8f3ee06e0c60e08fdbf1fc1fcdd1e5060f06ae9";
    let now = answers::answers();
    let before: Fields = include_str!("answers/4b3f7f1f.txt").lines().map(|l| l.split_once(" = ").unwrap()).collect();
    let mut now: Fields = now.iter().map(|line| line.split_once(" = ").unwrap()).collect();
    assert_eq!(before.keys().find(|field| !now.contains_key(*field)), None);
    // A new session is opened as every other one, in an epoch of its own, which the names of its commands hold.
    let opened = [
        ("direct journal", "command_session command_epoch twist.apply command_epoch"),
        ("direct jumble journal", "command_session jumble.on command_epoch jumble.twist.menu command_epoch"),
        ("practice journal", "command_session session.practice twist.apply twist.apply command_epoch"),
        ("research journal", "command_session command_epoch"),
        ("research again journal", "command_session command_epoch command_epoch"),
        // Both indexes are there from the start.
        (
            "research files",
            "journal lock objects/<object> research/imports.json research/published.json research/session",
        ),
        (
            "research again files",
            "journal lock objects/<object> research/imports.json research/published.json research/session",
        ),
        // A reset names the copy that it made. A close gives no answer of its own, so the reset's is still there.
        ("reset/recovery_folder", "<varies>"),
        ("reset by a row/recovery_folder", "<varies>"),
        ("close/recovery_folder", "<varies>"),
        // The state of the customisations says more than it did (K2 C2).
        ("direct overlay", OVERLAY),
        ("direct jumble overlay", OVERLAY),
        ("new overlay", OVERLAY),
        ("new after another overlay", OVERLAY),
        ("practice overlay", OVERLAY),
    ];
    for (field, value) in opened {
        assert_eq!(now.remove(field), Some(value), "{field}");
        assert_ne!(before.get(field), Some(&value), "{field}");
    }
    for (field, value) in now {
        let ours = field.starts_with("direct ") || field.starts_with("research/");
        let epoch = ours && ["epoch", "command", "request"].iter().any(|end| field.ends_with(end));
        // A solve has a name of its own, where every one had the same.
        let name = ours && field.ends_with("/session") && before.get(field) == Some(&"\"c9-shell\"");
        let same = before.get(field) == Some(&value);
        assert!(same || (epoch || name) && value == "<varies>", "{field}: {:?}, now {value}", before.get(field));
    }
}

/// P8-25: a creation that fails removes what it made and nothing else.
#[test]
fn a_failed_creation_keeps_what_others_put_where_it_is_built() {
    let tmp = Temp::new("foreign");
    let fixture = tmp.0.join("fixture");
    let assets = repo().join("assets");
    let kernel = Arc::new(c600_kernel::Kernel::load(&assets).unwrap());
    fixture::write(kernel, &assets, Path::new(menu().as_str().unwrap()), &fixture, &["KeyK"]).unwrap();
    let run = Run::new();
    run.create(&tmp.0.join("solve"));
    // Its letters are wrong, which shows only after the practice journal was made.
    let record = fixture.join("fixture.json");
    let Value::Object(mut broken) = json::parse(&fs::read(&record).unwrap()).unwrap() else { panic!() };
    broken.insert("committed".into(), Value::Array(vec![json::object([])]));
    fs::write(&record, Value::Object(broken).canonical()).unwrap();
    let practice = tmp.0.join("practice");
    let built = {
        let root = tmp.0.clone();
        move || {
            let mut entries = fs::read_dir(&root).unwrap().map(|entry| entry.unwrap().path());
            entries.find(|at| at.extension().is_some_and(|end| end == "new"))
        }
    };
    // Another program puts its files there as soon as the journal is.
    let (looks, puts) = (built.clone(), built.clone());
    meanwhile(
        move || looks().is_some_and(|built| built.join("journal").exists()),
        move || {
            let built = puts().unwrap();
            fs::write(built.join("note.txt"), b"note").unwrap();
            fs::create_dir(built.join("objects/theirs")).unwrap();
            fs::write(built.join("objects/theirs/deep.txt"), b"deep")
        },
    );
    let args = json::object([("session", path(&practice)), ("fixture", path(&record)), ("confirm", Value::Bool(true))]);
    assert_eq!(run.send(request("session.practice", args)), M6H_E_SESSION);
    c600_session::fresh::watch(None);
    let built = built().expect("the folder with the other program's files stays");
    assert_eq!(fs::read(built.join("note.txt")).ok().as_deref(), Some(b"note".as_slice()), "{}", run.error());
    assert_eq!(fs::read(built.join("objects/theirs/deep.txt")).ok().as_deref(), Some(b"deep".as_slice()));
    // P8-50: it is not only what was made, so nothing of it goes.
    assert!(built.join("journal").exists() && built.join("lock").exists(), "{:?}", contents(&built).keys());
    assert!(!practice.exists());
    let why = run.error();
    assert!(why.contains("not taken back") && why.contains(built.to_str().unwrap()), "{why}");
    // The next creation there names the folder that stays.
    let next = run.create(&practice);
    assert_eq!(at(&next, "unfinished_folders"), &Value::Array(vec![path(&built)]));
    run.close();
}
