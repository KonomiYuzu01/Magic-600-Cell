//! What the recorded program does: the scenes, over the C interface that the shell calls.

use super::common::support::SIZE;
use super::common::{functions, Shim};
use super::*;
use c600_command::digest;
use c600_render::FakeCore;
use c600_session::disk::{Disk, FsDisk};
use c600_shell_host::acts::{m6h_act, ActStep};
use c600_shell_host::filters::m6h_filter_prepare;
use c600_shell_host::lifecycle::{m6h_lifecycle, m6h_lifecycle_start, m6h_lifecycle_take, OpeningStep};
use c600_shell_host::preload::load_exact;
use c600_shell_host::research::{
    m6h_research_close, m6h_research_grant_read, m6h_research_invoke, m6h_research_open, m6h_research_palette,
    m6h_research_read, m6h_research_status,
};
use c600_shell_host::results::*;
use c600_shell_host::services::{m6h_documents, m6h_invoke_on, m6h_open_folder};
use c600_shell_host::turns::{Opening, Puzzle, Turns};
use c600_shell_host::*;
use c600_tools::tool::named_word_block;
use std::ffi::OsStr;
use std::os::windows::io::AsRawHandle;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::Arc;
use std::{io, ptr};

const VARIABLE: &str = "M600_EVIDENCE";
mod customised;
mod m2;

pub fn play(name: &str, root: &Path) {
    let input = io::stdin().as_raw_handle() as usize;
    // Only a recorded scene has a pipe there; the name says so to the program alone, as a driver does.
    if std::env::var_os(RECORDED).is_some() {
        std::env::set_var(VARIABLE, format!("7 {input}"));
    }
    match name {
        "commands" => commands(root),
        "pictures" => pictures(root),
        "still" => still(root),
        "preview" => preview(root),
        "m1" => m1(root),
        "m2-start" => m2::start(root),
        "rollback" => rollback(root),
        "act" => act(root),
        "playback" => playback(root),
        "openings" => openings(root),
        "panics" => panics(root),
        "views" => views(),
        "research" => research(root),
        "made" => made(root),
        "left" => left(root),
        "silent" => silent(root),
        "turns" => turns(root),
        "customised" => customised::play(root),
        "found" => found(root),
        "arranged" => arranged(root),
        "back" => back(root),
        "again" => again(root),
        "damaged" => damaged(),
        other => panic!("no scene {other}"),
    }
}

fn say(value: &Value) {
    println!("\n{SAYS}{}", value.canonical());
}

fn text(text: &str) -> Value {
    Value::String(text.to_owned())
}

fn path(path: &Path) -> String {
    path.to_str().expect("a UTF-8 path").to_owned()
}

fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn menu() -> String {
    path(&checkout().join("research/jumbling/fixtures/wj-I_a.json"))
}

fn args<const N: usize>(fields: [(&str, &str); N]) -> Value {
    json::object(fields.map(|(name, value)| (name, text(value))))
}

fn hint(order: i64, target: i64) -> Value {
    json::object([("hint", json::object([("order", Value::Int(order)), ("target", Value::Int(target))]))])
}

struct Run {
    host: *mut ShellHost,
    shim: *mut Shim,
}

impl Run {
    fn new() -> Run {
        Self::with_table(functions())
    }

    fn with_table(table: CoreFunctions) -> Run {
        let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
        let (assets, mut host) = (path(&checkout().join("assets")), ptr::null_mut());
        // SAFETY: the table is the shim's, the context a live shim, and the path's bytes are readable.
        let code = unsafe { m6h_create(&table, shim.cast(), assets.as_ptr(), assets.len(), &mut host) };
        assert_eq!(code, M6H_OK);
        assert!(std::env::var_os(VARIABLE).is_none(), "a child would inherit the variable");
        let camera = [0., 1., 0., 0., -1., 0., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];
        let run = Run { host, shim };
        // SAFETY: a live handle and 16 readable floats.
        unsafe {
            run.ok(m6h_set_viewport(host, SIZE.0, SIZE.1));
            run.ok(m6h_set_camera(host, camera.as_ptr()));
        }
        run
    }

    fn open(&self, folder: &Path, puzzle: u32) {
        let (folder, menu) = (path(folder), menu());
        let (at, none) = ((folder.as_ptr(), folder.len()), ptr::null());
        // SAFETY: a live handle and readable bytes.
        let open = unsafe {
            m6h_open_session(self.host, puzzle, at.0, at.1, menu.as_ptr(), menu.len(), none, 0, ptr::null_mut())
        };
        self.ok(open);
        self.settle();
    }

    fn read(&self, call: impl Fn(*mut u8, u32, &mut u32) -> i32) -> String {
        let mut size = 0;
        call(ptr::null_mut(), 0, &mut size);
        let mut bytes = vec![0; size as usize];
        assert_eq!(call(bytes.as_mut_ptr(), size, &mut size), M6H_OK);
        bytes.pop();
        String::from_utf8(bytes).expect("UTF-8")
    }

    fn error(&self) -> String {
        // SAFETY: a live handle; `read` gives the buffer its size.
        self.read(|buffer, size, out| unsafe { m6h_last_error(self.host, buffer, size, out) })
    }

    fn answer(&self) -> Value {
        // SAFETY: a live handle; `read` gives the buffer its size.
        let answer = self.read(|buffer, size, out| unsafe { m6h_answer(self.host, buffer, size, out) });
        json::parse(answer.as_bytes()).expect("the answer is JSON")
    }

    fn ok(&self, code: i32) {
        assert_eq!(code, M6H_OK, "{}", self.error());
    }

    fn pump(&self) {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_pump(self.host) });
    }

    fn settle(&self) {
        for _ in 0..2 {
            // SAFETY: the host uses the shim only inside its calls.
            unsafe { &mut *self.shim }.fake.complete();
            self.pump();
        }
    }

    fn key(&self, chord: &str) {
        // SAFETY: a live handle and readable bytes.
        unsafe {
            self.ok(m6h_key_down(self.host, chord.as_ptr(), chord.len(), 0, ptr::null_mut()));
            self.ok(m6h_key_up(self.host, chord.as_ptr(), chord.len()));
        }
    }

    /// Sends a row; the job that it started, or 0.
    fn invoke(&self, row: &str, args: Value) -> u64 {
        let (args, mut job) = (args.canonical(), 0);
        // SAFETY: a live handle, readable bytes and a writable job.
        let sent = unsafe { m6h_invoke(self.host, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) };
        say(&if sent == M6H_OK { self.answer() } else { text(&self.error()) });
        job
    }

    fn tool(&self) {
        let (none, m, go, label) = (ptr::null(), "m", "go", "Private label");
        let (m, go, label) = ((m.as_ptr(), m.len()), (go.as_ptr(), go.len()), (label.as_ptr(), label.len()));
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_register_row(self.host, m.0, m.1, go.0, go.1, label.0, label.1, none, 0) });
    }

    fn start(&self) -> u64 {
        let (job, mut taken) = (self.invoke("tool.m.go", json::object([])), 0);
        // SAFETY: a live handle and a writable job.
        self.ok(unsafe { m6h_take_job(self.host, &mut taken) });
        assert!(job != 0 && taken == job);
        job
    }

    fn finish(&self, job: u64, value: &str) {
        let none = ptr::null();
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_finish_job(self.host, job, value.as_ptr(), value.len(), none, 0, none, 0) });
        say(&self.answer());
    }

    fn cancel(&self, owner: u32, job: u64) {
        let mut cancelled = 9;
        // SAFETY: a live handle and a writable flag.
        self.ok(unsafe { m6h_job_cancel(self.host, owner, job, &mut cancelled) });
        assert_eq!(cancelled, 1);
    }

    /// Reads the receipts twice, as a caller that lost an answer does, and says them once.
    fn receipts(&self) -> Vec<Value> {
        let all = || {
            // SAFETY: a live handle; the number is not asked for.
            self.ok(unsafe { m6h_receipts(self.host, 0, ptr::null_mut()) });
            at(&self.answer(), "receipts").as_array().expect("a list").to_vec()
        };
        assert_eq!(all(), all());
        all()
    }

    fn say_receipts(&self) {
        self.receipts().iter().for_each(say);
    }

    fn close(&self) {
        let mut pass = 0;
        // SAFETY: a live handle and a writable flag.
        self.ok(unsafe { m6h_close_session(self.host, 0, &mut pass) });
        // SAFETY: a live handle; `read` gives the buffer its size.
        let check = self.read(|buffer, size, out| unsafe { m6h_check(self.host, buffer, size, out) });
        say(&json::parse(check.as_bytes()).expect("the check is JSON"));
    }

    /// A row of the lifecycle by the direct call.
    fn row(&self, row: &str, args: Value) {
        let request = json::object([("row", text(row)), ("args", args)]).canonical();
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_lifecycle(self.host, request.as_ptr(), request.len()) });
    }

    /// A further host, which is there before the one `before` it ends.
    fn after(before: Run) -> Run {
        let run = Run::new();
        drop(before);
        run
    }

    fn resume(&self, folder: &Path) {
        self.row("session.resume", args([("session", &path(folder)), ("menu", &menu())]));
        self.settle();
    }

    /// Opens the solve in `folder` on the worker; the opening's number.
    fn beside(&self, folder: &Path) -> i64 {
        let args = args([("session", &path(folder)), ("menu", &menu())]);
        let (request, mut job) = (json::object([("row", text("session.resume")), ("args", args)]).canonical(), 0);
        // SAFETY: a live handle, readable bytes and a writable number.
        self.ok(unsafe { m6h_lifecycle_start(self.host, request.as_ptr(), request.len(), &mut job) });
        say(&json::object([("opening", Value::Int(job as i64))]));
        job as i64
    }

    /// Waits until the opening `job` stands, or is gone.
    fn stands(&self, job: i64) {
        loop {
            // SAFETY: a live handle.
            self.ok(unsafe { m6h_jobs(self.host) });
            let jobs = self.answer();
            let jobs = at(&jobs, "jobs").as_array().expect("a list");
            let mine = jobs.iter().find(|row| at(row, "job") == &Value::Int(job));
            if mine.is_none_or(|row| word(row, "state") == "waiting") {
                return;
            }
            self.pump();
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Whether the opening `job` has its receipt.
    fn ended(&self, job: i64) -> bool {
        self.receipts().iter().any(|receipt| at(receipt, "job") == &Value::Int(job))
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        let begun = Instant::now();
        // SAFETY: the handle is not used again; the shim outlives it.
        unsafe {
            m6h_destroy(self.host);
            drop(Box::from_raw(self.shim));
        }
        if std::env::var(SCENE).as_deref() == Ok("silent") {
            say(&json::object([("destroy", Value::Int(begun.elapsed().as_millis() as i64))]));
        }
    }
}

impl Run {
    fn show(&self) {
        let run = self;
        let (mut frame, mut rows, mut count) = (M6hFrame::default(), [M6hPresented::default(); 8], 0);
        // SAFETY: live handle, shim and writable rows, as in preview_commit.
        unsafe {
            run.ok(m6h_frame(run.host, &mut frame));
            let fake = &mut (*run.shim).fake;
            fake.complete();
            assert!(fake.show(fake.submitted.len() as u64));
            run.ok(m6h_read_presented(run.host, rows.as_mut_ptr(), 8, &mut count));
        }
        assert!(count > 0);
    }
}

fn preview_host() -> Run {
    use c600_render::abi::{Sa2FrameInput, Sa2Pane};
    use c600_shell_host::preview::m6h_preview_bind;
    use std::ffi::c_void;
    // As in preview_commit, a stub acknowledges the uploads and removes the flags the fake cannot draw.
    unsafe extern "C" fn poses(_: *mut c_void, _: u64, _: *const i32, _: u32, _: *const f32, _: *const i32,
                               _: u32, _: *const u8) -> i32 { 0 }
    unsafe extern "C" fn transform(_: *mut c_void, _: u64, _: *const f32, _: *const f32, _: f32, _: *const u8,
                                   _: u32, _: f32) -> i32 { 0 }
    unsafe extern "C" fn submit(ctx: *mut c_void, input: *const Sa2FrameInput, pane: *const Sa2Pane, n: u32,
                                out: *mut u64) -> i32 {
        // SAFETY: one readable pane and the shim's own context and buffers.
        assert_eq!(n, 1);
        let mut drawn = unsafe { *pane };
        drawn.flags = 0;
        unsafe { (functions().frame_submit_panes)(ctx, input, &drawn, n, out) }
    }
    let mut table = functions();
    table.frame_submit_panes = submit;
    let run = Run::with_table(table);
    // SAFETY: the handle is live and bound for this whole scene.
    unsafe { run.ok(m6h_preview_bind(run.host, Some(poses), Some(transform))) };
    run
}

fn preview(root: &Path) {
    let run = preview_host();
    use c600_render::abi::PANE_PREVIEW;
    use c600_shell_host::preview::m6h_preview_scrub;
    run.open(&root.join("a"), M6H_PUZZLE_JUMBLE_OFF);
    run.invoke("input.destination.set", args([("destination","draft")]));
    m6h_evidence(1, 101, 0);
    run.key("KeyJ");
    let id = run.invoke("operation.preview", json::object([("draft", c600_command::solving::draft_ref())]));
    assert!(id > 0);
    run.settle();
    // SAFETY: one full pane in the live host.
    unsafe {
        run.ok(m6h_set_pane(run.host, 0, VIEW.0, 0, 0, SIZE.0, SIZE.1, 0));
        run.ok(m6h_set_pane_flags(run.host, 0, PANE_PREVIEW));
        run.show();
        run.ok(m6h_preview_scrub(run.host, id, 0, 0.0));
        run.show();
    }
}

// A driver step over the real inherited evidence pipe. The other pipe synchronizes the fake window only.
fn signal(what: &str) {
    use std::io::Write;
    println!("\n>> {what}");
    std::io::stdout().flush().unwrap();
    assert_ne!(io::stdin().read_line(&mut String::new()).unwrap(), 0);
}

fn m1(root: &Path) {
    use c600_render::abi::{PANE_PREVIEW, SLOTS};
    use c600_render::{CoreAbi, EngineImage};
    let twin = std::env::var("J4_CASE").unwrap();
    let run = preview_host();
    let shim = run.shim;
    let task = if twin.starts_with('M') { twin.split('_').next().unwrap() } else { "M1" };
    if task=="M2" { m2::resume(&run,root); }
    else { run.resume(&root.join(task).join("session")); }
    let mut event = 100;
    let mut press = || {
        signal("press");
        event += 1;
        m6h_evidence(1, event, 0);
    };
    let show = || {
        run.settle();
        run.show();
        signal("look");
    };
    let away = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];
    let home = [0., 1., 0., 0., -1., 0., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];
    let camera = |turned| {
        // SAFETY: the handle and the two matrices live throughout the scene.
        unsafe {
            if twin == "resize" {
                run.ok(m6h_set_view_pan(run.host, VIEW.0, if turned { 12 } else { 0 }, 0));
            } else {
                run.ok(m6h_set_camera(run.host, if turned { away.as_ptr() } else { home.as_ptr() }));
            }
        }
        show();
    };
    show();
    if task == "M2" { return m2::play(&run,&twin,press,show); }
    if matches!(task, "M3" | "M4") {
        return library(&run, root, task, press, show);
    }
    if task != "M1" {
        return jumble(&run, &twin, press, show);
    }
    if twin == "early" || twin == "pending" {
        press();
        camera(true);
        press();
        camera(false);
    }
    press();
    run.invoke("input.destination.set", args([("destination","draft")]));
    show();
    press();
    run.key("KeyJ");
    show();
    press();
    let id = run.invoke("operation.preview", json::object([("draft", c600_command::solving::draft_ref())]));
    assert!(id > 0);
    // SAFETY: one pane occupying the whole fake device.
    unsafe {
        run.ok(m6h_set_pane(run.host, 0, VIEW.0, 0, 0, SIZE.0, SIZE.1, 0));
        run.ok(m6h_set_pane_flags(run.host, 0, PANE_PREVIEW));
    }
    show();
    m6h_evidence(3, id, 0);
    press();
    if twin == "zero" { m6h_evidence(1, 0, 0); }
    if twin.starts_with("retry") {
        // As in results.rs, occupy the first turn's revision so the deferred adoption fails.
        let labels: Vec<_> = (0..SLOTS as u32).collect();
        let image = EngineImage { revision: 3, labels: &labels, pose: None, digest: [0; 32] };
        // SAFETY: no host call is using the shim.
        assert_eq!(unsafe { &mut *shim }.fake.engine_adopt(&image), Ok(3));
    }
    run.invoke("operation.execute", json::object([("preview", Value::Int(id as i64))]));
    assert_eq!(word(&run.answer(), "status/name"), "committed");
    // SAFETY: same live handle and pane.
    unsafe {
        if twin.starts_with("retry") {
            assert_eq!(m6h_pump(run.host), M6H_E_UNAVAILABLE);
            if twin == "retry_draft" {
                signal("held"); // Still seeing the preview while the committed head awaits recovery.
                press();
                run.key("KeyJ");
            }
            run.ok(m6h_recover(run.host));
        }
        run.ok(m6h_set_pane_flags(run.host, 0, 0));
    }
    show();
    if twin == "retry_draft" {
        press();
        run.invoke("desk.undo", hint(3, 3));
        assert_eq!(word(&run.answer(), "status/name"), "committed");
        show();
    }
    for row in ["session.undo", "session.redo"] {
        press();
        let order = if row == "session.undo" { 2 } else { 3 };
        let order = if twin == "retry_draft" { order + 2 } else { order };
        run.invoke(row, hint(order, 2));
        assert_eq!(word(&run.answer(), "status/name"), "committed");
        if twin == "pending" && row == "session.redo" {
            run.settle();
            // SAFETY: a writable submission, with its confirmation withheld.
            run.ok(unsafe { m6h_frame(run.host, &mut M6hFrame::default()) });
            signal("held");
            return;
        }
        show();
    }
    if twin != "early" {
        press();
        camera(true);
        if twin == "draft" {
            press();
            run.key("KeyJ");
            show();
        }
        press();
        camera(false);
    }
    if twin == "away" {
        press();
        camera(true);
    }
    if twin == "second" {
        run.resume(&root.join("M4/session"));
        press();
        run.key("KeyJ");
        show();
    }
}

fn library(run: &Run, root: &Path, task: &str, mut press: impl FnMut(), show: impl Fn()) {
    let case = std::env::var("J4_CASE").unwrap();
    let send = |press: &mut dyn FnMut(), row: &str, args| {
        press();
        if row.starts_with("Key") {
            run.key(row);
        } else {
            run.invoke(row, args);
            let receipt = run.answer();
            assert_ne!(word(&receipt,"status/name"), "refused", "{row} {}", receipt.canonical());
        }
        show();
    };
    let send_job = |press: &mut dyn FnMut(), row: &str, args| -> Value {
        press();
        let job = run.invoke(row, args);
        assert!(job > 0, "{row} {}", run.answer().canonical());
        let command = word(&run.answer(), "command").to_owned();
        let start = Instant::now();
        while !run.ended(job as i64) {
            assert!(start.elapsed() < Duration::from_secs(300));
            run.pump();
            std::thread::sleep(Duration::from_millis(5));
        }
        let receipt = run.receipts().into_iter().find(|r| word(r, "command") == command).unwrap();
        let digest = word(&receipt, "result/digest").to_owned();
        // SAFETY: live handle and readable bytes.
        run.ok(unsafe {
            m6h_job_result(run.host, command.as_ptr(), command.len(), ptr::null(), 0, digest.as_ptr(), digest.len())
        });
        let value = at(&run.answer(), "value").clone();
        show();
        value
    };
    let open_docs = |run: &Run, dir: &Path| -> String {
        std::fs::create_dir_all(dir).unwrap();
        let p = path(dir);
        // SAFETY: live handle and readable bytes.
        run.ok(unsafe { m6h_open_folder(run.host, p.as_ptr(), p.len()) });
        word(&run.answer(), "folder").to_owned()
    };
    // The turns and what was made beside them have a history each. The last thing stands on top of its own, and what was
    // undone last is the earliest of what can come back.
    let last_of = |run: &Run, way: &str| -> (bool, Value) {
        let last = run.receipts().pop().unwrap();
        let of = |history| last.get("history")?.get(history)?.get(way).filter(|hint| **hint != Value::Null).cloned();
        let target = |hint: &Option<Value>| hint.as_ref().map(|hint| number(hint, "target"));
        let (turns, desk) = (of("mechanical"), of("desk"));
        let on_desk = match (target(&turns), target(&desk)) {
            (Some(turn), Some(own)) => (own > turn) == (way == "undo"),
            (_, own) => own.is_some(),
        };
        (on_desk, if on_desk { desk } else { turns }.unwrap())
    };
    let undo_last = |run: &Run, auto: bool, press: &mut dyn FnMut()| {
        let (desk, hint) = last_of(run, "undo");
        if auto {
            m6h_evidence(1, 0, 0);
        } else {
            press();
        }
        run.invoke(if desk { "desk.undo" } else { "session.undo" }, json::object([("hint", hint)]));
        assert_eq!(word(&run.answer(), "status/name"), "committed", "{}", run.answer().canonical());
        show();
    };
    let redo_last = |run: &Run, press: &mut dyn FnMut()| {
        let (desk, hint) = last_of(run, "redo");
        send(press, if desk { "desk.redo" } else { "session.redo" }, json::object([("hint", hint)]));
    };
    let fixture = json::parse(std::env::var("J5_OPERANDS").unwrap().as_bytes()).unwrap();
    let mut m3_macro: Option<String> = None;
    if case == "M3_import" {
        let docs = root.parent().unwrap().join("docs");
        let folder = open_docs(run, &docs);
        let file = format!("{folder}/pack.c600macros");
        let s_name = word(&fixture, "S");
        let s_short = s_name.strip_prefix("macro/").unwrap();
        let s_ref = json::object([("record", text(s_name)), ("version", Value::Int(1))]);
        send_job(&mut press, "file.macro.export", json::object([("destination", text(&file)), ("macros", Value::Array(vec![s_ref]))]));
        let ans = send_job(&mut press, "file.macro.check", args([("file", &file)]));
        let checked = json::object([
            ("check", at(&ans, "check").clone()),
            ("file", text(&file)),
            ("sha256", at(&ans, "sha256").clone()),
        ]);
        send(&mut press, "file.macro.import", json::object([
            ("checked", checked),
            ("confirm", Value::Bool(true)),
            ("rename", json::object([(s_short, text("brought"))])),
        ]));
        let brought = json::object([("record", text("macro/brought")), ("version", Value::Int(1))]);
        send(&mut press, "macro.select", json::object([("macro", brought.clone())]));
        send(&mut press, "macro.add", json::object([("macro", brought), ("phase", text("Core"))]));
        play_draft(run, &mut press, &show);
        let committed = run.receipts().pop().unwrap();
        let entry = at(&committed, "history/mechanical/undo/target").clone();
        undo_last(run, false, &mut press);
        let hist = json::object([("history", json::object([("first", entry.clone()), ("last", entry)]))]);
        send(&mut press, "macro.save", json::object([("name", text("laundered")), ("word", hist), ("confirm", Value::Bool(true))]));
        m3_macro = Some("macro/laundered".into());
    }
    if task == "M3" {
        send(&mut press, "orbit.switch", json::object([("orbit", Value::Int(33))]));
        for role in ["A", "B"] {
            send(&mut press, "buffer.assign", json::object([("role",text(role)), ("position",at(&fixture,role).clone())]));
        }
        let x = at(&fixture,"X").clone();
        send(&mut press, "target.current.set", json::object([("piece",x.clone()), ("destination",x)]));
        send(&mut press, "setup.search", args([("for","target")]));
    } else if std::env::var("J5_PHASE").unwrap() == "save" {
        if case == "M4_import" {
            let docs = root.parent().unwrap().join("docs");
            let folder = open_docs(run, &docs);
            let file = format!("{folder}/pack.c600macros");
            let recipe = Value::Array(vec![json::object([
                ("kind", text("word")),
                ("moves", Value::Array(vec![Value::Int(1), Value::Int(2)])),
            ])]);
            send(&mut press, "macro.save", json::object([
                ("name", text("brought")),
                ("word", json::object([("recipe", recipe)])),
                ("confirm", Value::Bool(true)),
            ]));
            let mref = json::object([("record", text("macro/brought")), ("version", Value::Int(1))]);
            send_job(&mut press, "file.macro.export", json::object([
                ("destination", text(&file)),
                ("macros", Value::Array(vec![mref])),
            ]));
            undo_last(run, false, &mut press);
            let ans = send_job(&mut press, "file.macro.check", args([("file", &file)]));
            let checked = json::object([
                ("check", at(&ans, "check").clone()),
                ("file", text(&file)),
                ("sha256", at(&ans, "sha256").clone()),
            ]);
            send(&mut press, "file.macro.import", json::object([("checked", checked), ("confirm", Value::Bool(true))]));
            send(&mut press, "recording.start", args([("name", "take")]));
            let brought = json::object([("record", text("macro/brought")), ("version", Value::Int(3))]);
            send(&mut press, "macro.select", json::object([("macro", brought.clone())]));
            send(&mut press, "macro.add", json::object([("macro", brought), ("phase", text("Core"))]));
            play_draft(run, &mut press, &show);
            send(&mut press, "recording.stop", args([("recording", "take")]));
        } else {
            send(&mut press, "recording.start", args([("name","take")]));
            send(&mut press, "KeyK", Value::Null);
            send(&mut press, "KeyL", Value::Null);
            send(&mut press, "recording.stop", args([("recording","take")]));
        }
        send(&mut press, "recording.convert", args([("recording","take"), ("target","draft")]));
        let word = args([("record","draft/recording/take")]);
        send(&mut press, "macro.save", json::object([("name",text("mine")), ("word",word), ("confirm",Value::Bool(true))]));
        if case == "M4_reopen" {
            run.close();
            run.resume(&root.join(task).join("session"));
            show();
        } else if case != "M4_unbroken" {
            return;
        }
    }
    let name = m3_macro.as_deref().unwrap_or(if task == "M3" { word(&fixture,"S") } else { "macro/mine" });
    let mut reference = json::object([("record",text(name)), ("version",Value::Int(1))]);
    send(&mut press, "macro.select", json::object([("macro",reference.clone())]));
    let rollback = |press: &mut dyn FnMut(), target| {
        let order = number(&run.receipts().pop().unwrap(),"history/mechanical/undo/order");
        send(press,"session.rollback",hint(order,target));
    };
    if case == "M4_turns" {
        let target = number(&run.receipts().pop().unwrap(),"history/mechanical/undo/target");
        for _ in 0..2 { send(&mut press,"KeyK",Value::Null); }
        rollback(&mut press,target);
    }
    if case == "M4_rollback" {
        // Only the turns have a way back to an earlier step in one press.
        for _ in 0..2 { send(&mut press,"macro.add",json::object([("macro",reference.clone()),("phase",text("Prepare"))])); }
        for _ in 0..2 { undo_last(run, false, &mut press); }
    }
    if matches!(case.as_str(), "M4_undo" | "M4_undo_auto") {
        send(&mut press, "macro.add", json::object([("macro", reference.clone()), ("phase", text("Prepare"))]));
        undo_last(run, case == "M4_undo_auto", &mut press);
    }
    let add_row = if matches!(case.as_str(), "M3_import" | "M4_import") { "macro.replace" } else { "macro.add" };
    send(&mut press, add_row, json::object([("macro",reference.clone()), ("phase",text("Core"))]));
    if matches!(case.as_str(), "M3_undo" | "M3_undo_auto" | "M4_undo") {
        send(&mut press, "macro.add", json::object([("macro", reference), ("phase", text("Core"))]));
        undo_last(run, case == "M3_undo_auto", &mut press);
    }
    if task == "M3" {
        let setup = json::parse(word(&fixture,"K").as_bytes()).unwrap();
        let row = json::object([("for",text("target")), ("orbit",Value::Int(33)),
            ("node",at(&setup,"node").clone()), ("position",at(&fixture,"X").clone())]);
        send(&mut press, "setup.row.use", json::object([("row",row)]));
        if case == "M3_undo" {
            undo_last(run, false, &mut press);
            redo_last(run, &mut press);
            send(&mut press, "operation.phase.edit", json::object([("phase", text("Prepare")), ("word", args([("text", "word[+1]")]))]));
            undo_last(run, false, &mut press);
        }
    }
    play_draft(run, &mut press, &show);
    if case == "M4_twice" {
        // The commit emptied the draft; the solver takes its steps back into it.
        let back = json::object([("phase", text("Prepare")), ("word", c600_command::solving::draft_ref())]);
        send(&mut press, "operation.phase.edit", back);
        play_draft(run, &mut press, &show);
    }
    if case == "M4_again" {
        for _ in 0..3 { undo_last(run,false,&mut press); }
        redo_last(run, &mut press);
        reference = json::object([("record",text(name)), ("version",Value::Int(3))]);
        send(&mut press,"macro.select",json::object([("macro",reference.clone())]));
        send(&mut press,"macro.add",json::object([("macro",reference),("phase",text("Core"))]));
        play_draft(run, &mut press, &show);
    }
    if task == "M3" {
        press();
        let z = at(&fixture,"Z").clone();
        run.invoke("target.current.set",json::object([("piece",z.clone()),("destination",z)]));
        assert_ne!(word(&run.answer(),"status/name"),"refused");
        show();
    }
}

fn play_draft(run: &Run, press: &mut impl FnMut(), show: &impl Fn()) {
    use c600_render::abi::PANE_PREVIEW;
    press();
    let id = run.invoke("operation.preview", json::object([("draft",c600_command::solving::draft_ref())]));
    assert!(id > 0, "{}", run.answer().canonical());
    let start = Instant::now();
    while !run.ended(id as i64) {
        assert!(start.elapsed() < Duration::from_secs(300));
        run.pump();
        std::thread::sleep(Duration::from_millis(5));
    }
    run.settle();
    // SAFETY: same live handle and fake pane throughout the scene.
    unsafe {
        run.ok(m6h_set_pane(run.host, 0, VIEW.0, 0, 0, SIZE.0, SIZE.1, 0));
        run.ok(m6h_set_pane_flags(run.host, 0, PANE_PREVIEW));
    }
    show();
    m6h_evidence(3,id,0);
    press();
    run.invoke("operation.execute", json::object([("preview",Value::Int(id as i64))]));
    assert_eq!(word(&run.answer(),"status/name"), "committed", "{}",run.answer().canonical());
    // SAFETY: restore the live pane on the same handle.
    run.ok(unsafe { m6h_set_pane_flags(run.host, 0, 0) });
    show();
}

fn jumble(run: &Run, task: &str, mut press: impl FnMut(), show: impl Fn()) {
    use c600_kernel::request::{menu_request, Binding, MenuPin, Operation};
    use c600_render::abi::PANE_PREVIEW;
    use c600_shell_host::preview::m6h_preview_build;
    let base = || at(run.receipts().last().unwrap(), "after").clone();
    let revision = || json::object([("revision", base())]);
    if task.starts_with("M7") {
        let again = task == "M7_again";
        if again {
            for row in ["jumble.on", "jumble.off"] {
                press();
                run.invoke(row, revision());
                assert_eq!(word(&run.answer(),"status/name"), "committed");
                show();
            }
        }
        press();
        run.invoke("jumble.on", revision());
        assert_eq!(word(&run.answer(),"status/name"), "committed");
        show();
        press();
        let set = "fddc8532b9184bd1b413c1032b5a7a305dd9fd1f10385d87ba6ec4fd06eb958c".to_owned();
        let order = "5a0429d2946fbf58b495d8f300e24a3fa164b1d9518ce4a5c3f4ef0a40625c3c".to_owned();
        let letter = Binding { request: menu_request(&set, &order, 17), cap: 57, operation: Operation::MenuDirect,
            menu: Some(MenuPin { set, order }) };
        let Value::Object(mut fields) = letter.to_json() else { unreachable!() };
        let cap = fields.remove("cap").unwrap();
        run.invoke("jumble.twist.menu", json::object([("cap", cap), ("letter", Value::Object(fields)), ("revision", base())]));
        assert_eq!(word(&run.answer(),"status/name"), "committed");
        show();
        press();
        run.invoke("jumble.off", revision());
        assert_eq!(word(&run.answer(),"status/name"), "refused");
        show();
        press();
        let turn = if again { 4 } else { 2 };
        run.invoke("session.undo", hint(turn,turn));
        assert_eq!(word(&run.answer(),"status/name"), "committed");
        show();
        press();
        run.invoke("jumble.off", revision());
        assert_eq!(word(&run.answer(),"status/name"), "committed");
        return show()
    }
    let ask = |cap, cancel| {
        let job = run.invoke("jumble.repair.list", json::object([
            ("snapshot", base()), ("cap", Value::Int(cap)), ("max_chunk", Value::Int(8))]));
        assert_ne!(job,0);
        let command = word(&run.answer(),"command").to_owned();
        if cancel { run.cancel(M6H_JOB_SESSION, job); }
        let start = Instant::now();
        while !run.ended(job as i64) {
            assert!(start.elapsed().as_secs() < 300);
            run.pump();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        (job, command)
    };
    let read = |command: &str| {
        // SAFETY: live handle, readable command and empty optional digests.
        run.ok(unsafe { m6h_job_result(run.host,command.as_ptr(),command.len(),ptr::null(),0,ptr::null(),0) });
        run.answer()
    };
    let mut late = None;
    if matches!(task, "M8_other" | "M8_uncommitted" | "M8_cancel") {
        let cancel = task == "M8_cancel";
        let cap = if cancel { 57 } else { 56 };
        press();
        m6h_evidence(9,cap,0);
        show();
        press();
        let (_, command) = ask(cap as i64, cancel);
        if cancel { read(&command); } else { late = Some(command); }
        show();
    }
    press();
    m6h_evidence(9,57,0);
    show();
    press();
    let (job, command) = ask(57, false);
    let answer = read(&command);
    let list = at(&answer,"value/rows");
    let rows = list.as_array().unwrap();
    let index = rows.len() as u64;
    let row = rows.last().unwrap().as_array().unwrap();
    let [x,d,y,z] = [0,1,2,3].map(|i| row[i].as_i64().unwrap() as u64);
    let tag = u64::from_str_radix(&sha256_hex(list.canonical().as_bytes())[..15],16).unwrap();
    m6h_evidence(10,job,tag);
    show();
    if let Some(other) = late { assert_eq!(at(&read(&other),"value/parameters/cap"), &Value::Int(56)); }
    if task == "M8_uncommitted" { return }
    if task == "M8_twice" { assert_eq!(read(&command), answer); }
    press();
    m6h_evidence(11,job,((-row[4].as_i64().unwrap() as u64)<<44)|(index<<28)|(x<<22)|(d<<12)|(y<<6)|z);
    show();
    press();
    let word = [[57,x as u32],[d as u32,y as u32],[57,z as u32]];
    // SAFETY: the word and the single fake pane live through these calls.
    unsafe {
        run.ok(m6h_preview_build(run.host, word.as_ptr(), if z == 0 { 2 } else { 3 }));
        let built = run.answer();
        let id = at(&built,"id").as_i64().unwrap();
        run.ok(m6h_set_pane(run.host, 0, VIEW.0, 0, 0, SIZE.0, SIZE.1, 0));
        run.ok(m6h_set_pane_flags(run.host, 0, PANE_PREVIEW));
        show();
        m6h_evidence(3,id as u64,0);
        press();
        run.invoke("jumble.word.commit", at(&built,"commit_args").clone());
        assert_eq!(at(&run.answer(),"status/name").as_str(),Some("committed"));
        run.ok(m6h_set_pane_flags(run.host, 0, 0));
    }
    show();
    if task == "M8_again" {
        press();
        let (later, command) = ask(57, false);
        let checked = read(&command);
        let rows = at(&checked,"value/rows");
        if !rows.as_array().unwrap().is_empty() {
            m6h_evidence(10,later,u64::from_str_radix(&sha256_hex(rows.canonical().as_bytes())[..15],16).unwrap());
        }
        show();
    }
    for (order, row) in [(4,"session.undo"),(5,"session.redo")] {
        press();
        run.invoke(row,hint(order,4));
        assert_eq!(at(&run.answer(),"status/name").as_str(),Some("committed"));
        show();
    }
}

fn pictures(root: &Path) {
    let run = Run::new();
    run.open(&root.join("a"), M6H_PUZZLE_JUMBLE_OFF);
    run.show();
    let camera = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];
    // SAFETY: the handle is live and the matrix holds 16 floats.
    unsafe { run.ok(m6h_set_camera(run.host, camera.as_ptr())) };
    run.show();
    for (event, chord) in [(101, "KeyJ"), (102, "KeyK")] {
        m6h_evidence(1, event, 0);
        run.key(chord);
    }
    run.settle();
    run.show();
}

/// A window that stands draws on, and only what changes is told.
fn still(root: &Path) {
    let run = Run::new();
    run.open(&root.join("a"), M6H_PUZZLE_JUMBLE_OFF);
    (0..40).for_each(|_| run.show());
    m6h_evidence(1, 101, 0);
    (0..40).for_each(|_| run.show());
    let other = [1., 0., 0., 0., 0., 0., 1., 0., 0., -1., 0., 0., 0., 0., 0., 1.];
    // SAFETY: the handle is live and the matrix holds 16 floats.
    unsafe { run.ok(m6h_set_camera(run.host, other.as_ptr())) };
    (0..40).for_each(|_| run.show());
}

fn commands(root: &Path) {
    let (run, other) = (Run::new(), Run::new());
    other.open(&root.join("b"), M6H_PUZZLE_JUMBLE_OFF);
    run.open(&root.join("a"), M6H_PUZZLE_JUMBLE_ON);
    other.key("KeyJ");
    // Two turns before one draw.
    run.key("KeyJ");
    run.key("KeyK");
    run.settle();
    run.invoke("session.undo", hint(3, 3));
    run.invoke("session.undo", hint(9, 9));
    run.invoke("no.such.row", args([("name", "private words")]));
    let orbits = Value::Array(vec![Value::Int(0)]);
    run.invoke("protection.orbit.set", json::object([("orbits", orbits)]));
    run.key("KeyJ");
    let slot = json::object([("cap", Value::Int(3)), ("frame", text("f0"))]);
    let expected = text(&digest(&Value::Null));
    let map = [("anchor", Value::Int(17)), ("expected_map", expected), ("map", Value::Array(vec![slot]))];
    run.invoke("grip.rebind", json::object(map));
    run.tool();
    run.finish(run.start(), "42");
    run.cancel(M6H_JOB_SESSION, run.start());
    // The close ends this one.
    run.start();
    run.close();
    other.close();
    drop(other);
    run.say_receipts();
    // One host has both solves, one after the other.
    let run = Run::after(run);
    run.resume(&root.join("a"));
    run.key("KeyJ");
    run.resume(&root.join("b"));
    for chord in ["KeyJ", "KeyK"] {
        let mut ticket = 0;
        // SAFETY: a live handle, readable bytes and a writable ticket.
        run.ok(unsafe { m6h_key_post(run.host, chord.as_ptr(), chord.len(), 0, 0, 0, 0, &mut ticket) });
        // SAFETY: a live handle and readable bytes.
        run.ok(unsafe { m6h_key_up(run.host, chord.as_ptr(), chord.len()) });
    }
    run.key("KeyJ");
    run.tool();
    run.say_receipts();
    // The destroy finds this one.
    run.start();
}

/// A disk that takes `left` more appends, and that then can not cut what it wrote of one if it is `torn`.
struct Flaky {
    inner: FsDisk,
    left: Arc<AtomicI64>,
    torn: Arc<AtomicBool>,
}

impl Disk for Flaky {
    fn read(&mut self, name: &str) -> io::Result<Option<Vec<u8>>> {
        self.inner.read(name)
    }
    fn append(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        if self.left.fetch_sub(1, Ordering::SeqCst) <= 0 {
            return Err(io::Error::other("the disk is full"));
        }
        self.inner.append(name, bytes)
    }
    fn create(&mut self, name: &str, bytes: &[u8]) -> io::Result<()> {
        self.inner.create(name, bytes)
    }
    fn truncate(&mut self, name: &str, len: u64) -> io::Result<()> {
        if self.torn.load(Ordering::SeqCst) {
            return Err(io::Error::other("the disk is gone"));
        }
        self.inner.truncate(name, len)
    }
    fn sync(&mut self, name: &str) -> io::Result<()> {
        self.inner.sync(name)
    }
    fn lock(&mut self) -> io::Result<()> {
        self.inner.lock()
    }
}

fn rollback(root: &Path) {
    let run = Run::new();
    let (folder, menu, assets) = (root.join("a"), menu(), checkout().join("assets"));
    let (left, torn) = (Arc::new(AtomicI64::new(i64::MAX)), Arc::new(AtomicBool::new(false)));
    // SAFETY: a live handle, used on this thread only and between calls.
    let host = unsafe { &mut *run.host };
    let gate = host.gate().expect("the kernel check");
    let inner = FsDisk::new(&folder).expect("the folder");
    let opening = Opening {
        kernel: Arc::new(c600_kernel::Kernel::load(&assets).expect("the model")),
        exact: Box::new(|| load_exact(&assets)),
        folder: &folder,
        menu_file: Path::new(&menu),
        overlay: None,
        gate: &gate,
        disk: Some(Box::new(Flaky { inner, left: left.clone(), torn: torn.clone() })),
    };
    let turns = Turns::create(opening, Puzzle::JumbleOff).expect("the new session");
    host.start_session(turns, &folder).expect("it opens");
    run.settle();
    (0..3).for_each(|_| run.key("KeyJ"));
    left.store(1, Ordering::SeqCst);
    run.invoke("session.rollback", hint(3, 0));
    left.store(0, Ordering::SeqCst);
    torn.store(true, Ordering::SeqCst);
    run.key("KeyJ");
    left.store(i64::MAX, Ordering::SeqCst);
    run.key("KeyJ");
    run.say_receipts();
}

/// A return over many entries that the press 101 begins, and the press 102 while it runs; that one's own undo comes after.
fn act(root: &Path) {
    let run = Run::new();
    run.open(&root.join("a"), M6H_PUZZLE_JUMBLE_ON);
    let last = || run.receipts().pop().expect("a receipt");
    for turn in 0..14 {
        let revision = at(&last(), "after").clone();
        let letter = [("cap", Value::Int(turn % 2 * 5)), ("letter", Value::Int(1)), ("revision", revision)];
        run.invoke("jumble.twist.menu", json::object(letter));
    }
    let (goes, waits) = std::sync::mpsc::channel::<()>();
    let waits = std::sync::Mutex::new(waits);
    let watch = move |step| {
        if step == ActStep::Turned(0) {
            // It is told more than once; the end of the channel lets each go on.
            let _ = waits.lock().expect("one worker").recv();
        }
    };
    let expect = json::object([("opening", at(&last(), "opening").clone())]).canonical();
    let order = number(&last(), "history/mechanical/undo/order");
    let (row, args, mut job, mut ticket) = ("session.rollback", hint(order, 3).canonical(), 0, 0);
    let (e, r, a) = (expect.as_bytes(), row.as_bytes(), args.as_bytes());
    // SAFETY: a live handle, readable bytes and writable numbers.
    unsafe {
        (*run.host).watch_acts(Arc::new(watch));
        m6h_evidence(1, 101, 0);
        let act = m6h_act(run.host, e.as_ptr(), e.len(), r.as_ptr(), r.len(), a.as_ptr(), a.len(), &mut job, &mut ticket);
        run.ok(act);
        assert_ne!(ticket, 0, "it runs on");
        m6h_evidence(1, 102, 0);
        drop(goes);
        let mut answer = M6hKeyAnswer::default();
        while answer.ticket != ticket {
            run.ok(m6h_key_poll(run.host, &mut answer));
        }
    }
    let undo = at(&last(), "history/mechanical/undo").clone();
    run.invoke("session.undo", json::object([("hint", undo)]));
    run.say_receipts();
}

fn playback(root: &Path) {
    let run = Run::new();
    run.open(&root.join("a"), M6H_PUZZLE_JUMBLE_OFF);
    run.close();
    // A recording of an older build has steps that a playback takes without a press.
    let block = String::from_utf8(named_word_block()).expect("a block is text");
    let steps = [1, 2].map(|letter| {
        let payload = Value::Array(vec![Value::Int(letter)]);
        let record = [("payload", payload), ("provenance", text(&block)), ("record", text("private record"))];
        older::step("workspace.set", json::object(record), None)
    });
    older::keep(&root.join("a"), "private name", steps.into());
    run.resume(&root.join("a"));
    run.invoke("recording.play", args([("recording", "private name")]));
    let mut waits = 0;
    while !run.receipts().iter().any(|receipt| at(receipt, "row").as_str() == Some("recording.play")) {
        run.settle();
        waits += 1;
        assert!(waits < 10_000, "the playback does not end");
        std::thread::sleep(Duration::from_millis(1));
    }
    run.say_receipts();
    run.close();
}

fn until(flag: &AtomicBool) {
    while !flag.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn openings(root: &Path) {
    let run = Run::new();
    let [a, b] = ["a", "b"].map(|name| root.join(name));
    for folder in [&a, &b] {
        let maker = Run::new();
        maker.open(folder, M6H_PUZZLE_JUMBLE_OFF);
        maker.key("KeyJ");
    }
    run.resume(&b);
    // Taken over.
    let job = run.beside(&a);
    run.stands(job);
    // SAFETY: a live handle.
    run.ok(unsafe { m6h_lifecycle_take(run.host, job as u64) });
    run.key("KeyJ");
    // Stopped, once it stands.
    let job = run.beside(&b);
    run.stands(job);
    run.cancel(M6H_JOB_OPENING, job as u64);
    assert!(run.ended(job));
    // Its thread is lost, or it stands still until the host ends.
    let (lost, stopped) = (AtomicBool::new(true), AtomicBool::new(false));
    // SAFETY: a live handle between two calls.
    unsafe { &mut *run.host }.watch_openings(Arc::new(move |step| match step {
        OpeningStep::Done if lost.swap(false, Ordering::SeqCst) => panic!("on purpose"),
        OpeningStep::Stopping => stopped.store(true, Ordering::SeqCst),
        OpeningStep::Reading if !lost.load(Ordering::SeqCst) => until(&stopped),
        _ => {}
    }));
    let job = run.beside(&b);
    run.stands(job);
    assert!(run.ended(job));
    run.say_receipts();
    run.beside(&b);
}

fn panics(root: &Path) {
    let (run, stopped) = (Run::new(), AtomicBool::new(false));
    // SAFETY: a live handle between two calls.
    unsafe { &mut *run.host }.watch_openings(Arc::new(move |step| match step {
        OpeningStep::Stopping if !stopped.swap(true, Ordering::SeqCst) => panic!("on purpose"),
        OpeningStep::Reading => until(&stopped),
        _ => {}
    }));
    let job = run.beside(&root.join("nowhere"));
    // SAFETY: a live handle and a writable flag.
    let code = unsafe { m6h_job_cancel(run.host, M6H_JOB_OPENING, job as u64, &mut 0) };
    say(&json::object([("code", Value::Int(i64::from(code)))]));
    assert_eq!(code, M6H_E_POISONED);
}

fn views() {
    let run = Run::new();
    let program = env!("CARGO_BIN_EXE_c600-shell-runtime");
    // SAFETY: a live handle and readable bytes.
    run.ok(unsafe { m6h_load_runtime(run.host, program.as_ptr(), program.len()) });
    let runs = |entry: &str| {
        let source = "edition \"6cs-1\";\nmodule m requires [];\n\nfn spin(n: Nat, top: Nat) -> Nat effects [] {\n    \
                      return match exact_less(n, top) {\n        true => exact_add(spin(exact_add(n, 1), top), \
                      spin(exact_add(n, 1), top));\n        _ => 0;\n    };\n}\n\nexport fn forever() -> Nat \
                      effects [] {\n    return spin(0, 64);\n}\n\nexport fn one() -> Nat effects [] {\n    \
                      return 1;\n}\n";
        let mut ticket = 0;
        // SAFETY: a live handle, readable bytes and a writable ticket.
        run.ok(unsafe {
            m6h_run_view(run.host, source.as_ptr(), source.len(), entry.as_ptr(), entry.len(), &mut ticket)
        });
        ticket
    };
    let ends = || loop {
        run.settle();
        // SAFETY: a live handle.
        run.ok(unsafe { m6h_jobs(run.host) });
        if at(&run.answer(), "jobs").as_array().expect("a list").is_empty() {
            return;
        }
        std::thread::sleep(Duration::from_millis(2));
    };
    runs("one");
    ends();
    run.cancel(M6H_JOB_VIEW, runs("forever"));
    ends();
    runs("forever");
    runs("one");
    ends();
    runs("forever");
}

/// The window stores arrangements of its own, and tells of each what it changed and which press did it. Of the third it tells nothing,
/// and what it told before the fourth was of one that never went out.
fn arranged(root: &Path) {
    let run = Run::new();
    run.open(&root.join("a"), M6H_PUZZLE_JUMBLE_OFF);
    let stored = |hand: &str| run.invoke("work.layout.set", json::object([("layout", args([("hand1", hand)]))]));
    m6h_evidence(1, 502, 0);
    m6h_evidence(1, 0, 0);
    m6h_evidence(17, 502, 4);
    run.invoke("timer.pause", args([("reason", "user")]));
    stored("AAAAYWJj");
    m6h_evidence(17, 502, 36);
    stored("AAAAZGVm");
    stored("AAAAZ2hp");
    m6h_evidence(17, 502, 36);
    m6h_evidence(17, 0, 0);
    stored("AAAAYWJj");
}

/// A full M9 research flow beside a live solve: refused import, valid import, claims, R01 check + report + read +
/// reproduce, second failed check, synchronously refused call, close, and solve untouched.
/// The rows that say what was counted, checked and saved, and what only the window knows: an object that it showed, a help card, the
/// layouts and a density.
fn found(root: &Path) {
    let run = Run::new();
    run.open(&root.join("a"), M6H_PUZZLE_JUMBLE_OFF);
    // Sends a row, over what stands of the document that it names, and gives its receipt.
    let done = |row: &str, args: Value| {
        if let Some(id) = args.get("document") {
            // SAFETY: a live handle.
            run.ok(unsafe { m6h_documents(run.host) });
            let view = run.answer();
            let mark = at(&view, "documents").as_array().unwrap().iter().find(|one| at(one, "document") == id).unwrap();
            let mark = ["document", "number", "edit", "sha256", "file"].map(|key| (key, at(mark, key).clone()));
            let expect = json::object([("opening", at(&view, "opening").clone()), ("document", json::object(mark))]).canonical();
            let (args, mut job) = (args.canonical(), 0);
            // SAFETY: a live handle, readable bytes and a writable job.
            run.ok(unsafe {
                m6h_invoke_on(run.host, expect.as_ptr(), expect.len(), row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job)
            });
        } else {
            run.invoke(row, args);
        }
        let command = at(&run.answer(), "command").clone();
        loop {
            if let Some(receipt) = run.receipts().into_iter().find(|one| at(one, "command") == &command) {
                return receipt;
            }
            run.pump();
            std::thread::sleep(Duration::from_millis(1));
        }
    };
    let request = r#"{"text":"layer(C1, L2)"}"#;
    // SAFETY: a live handle and readable bytes.
    run.ok(unsafe { m6h_filter_prepare(run.host, request.as_ptr(), request.len()) });
    let asked = run.answer();
    done("filter.preview", json::object([("predicate", at(&asked, "candidate/predicate").clone()), ("revision", at(&asked, "revision").clone())]));
    let files = root.join("files");
    std::fs::create_dir(&files).expect("a folder");
    std::fs::write(files.join("bad.c600log"), "no log").expect("a file");
    let folder = path(&files);
    // SAFETY: a live handle and readable bytes.
    run.ok(unsafe { m6h_open_folder(run.host, folder.as_ptr(), folder.len()) });
    done("file.log.check", args([("file", "files/bad.c600log")]));
    let made = done("file.document.new", args([("kind", "script")]));
    let id = word(at(&made, "document"), "document").to_owned();
    done("file.document.save_as", args([("document", &id), ("destination", "files/plan.6cs")]));
    done("file.document.save", args([("document", &id)]));
    std::fs::write(files.join("rings.6cs"), "// rings\n").expect("a file");
    done("file.document.open", args([("file", "files/rings.6cs")]));
    // The press that asked is over when the views have turned to what was found.
    let mut frame = M6hFrame::default();
    // SAFETY: a live handle and a writable frame.
    run.ok(unsafe { m6h_frame(run.host, &mut frame) });
    let revision = frame.engine_revision;
    m6h_evidence(1, 501, 0);
    m6h_evidence(13, 0, 0);
    m6h_evidence(1, 0, 0);
    m6h_evidence(14, revision + 1, 0);
    m6h_evidence(14, revision, 177_119 | 7_415 << 20 | 3 << 40);
    m6h_evidence(1, 502, 0);
    let named = |kind, value, name: &str| {
        // SAFETY: readable bytes.
        unsafe { m6h_evidence_named(kind, value, name.as_ptr(), name.len()) }
    };
    named(1, 0, "protection.orbit.unlock");
    named(2, 1, "analyse");
    named(2, 0, "solve");
    m6h_evidence(15, 1, 0);
    m6h_evidence(1, 0, 0);
    run.close();
}

fn research(root: &Path) {
    let run = Run::new();
    run.open(&root.join("a"), M6H_PUZZLE_JUMBLE_OFF);
    run.key("KeyJ");
    let folder = path(&root.join("research"));
    // SAFETY: live handle and readable UTF-8 path.
    run.ok(unsafe { m6h_research_open(run.host, folder.as_ptr(), folder.len(), 0) });
    // SAFETY: live handle.
    while unsafe { m6h_research_palette(run.host) } != M6H_OK {
        run.pump();
        std::thread::sleep(Duration::from_millis(2));
    }
    let grant = |name: &str, file: &Path, expect_ready: bool| {
        let p = path(file);
        // SAFETY: live handle and readable bytes.
        run.ok(unsafe { m6h_research_grant_read(run.host, name.as_ptr(), name.len(), p.as_ptr(), p.len()) });
        loop {
            run.pump();
            // SAFETY: live handle.
            run.ok(unsafe { m6h_research_status(run.host) });
            let ans = run.answer();
            let st = word(at(&ans, "grants").get(name).unwrap(), "state");
            if st != "loading" {
                assert_eq!(st == "ready", expect_ready, "{name}: {st}");
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    const MANIFEST: &str = "work/experiments/language-lx/envelope-facts/MANIFEST.json";
    const R01: &str = "research/jumbling/restoration/15-lowering-machine/results/certificates/R01.json";
    const R01_CHECK: &str = "research/jumbling/restoration/15-lowering-machine/results/certificates/R01-check.json";
    const STOP: &str = "research/jumbling/restoration/15-lowering-machine/results/runs/s7305-pstar.json";
    const JAMS: &str = "research/jumbling/restoration/16-six-jams/jams.json";
    const TABLE: &str = "research/jumbling/restoration/13-tutorial-runner/runs/dev/d2-s7302/component-checkpoint/tables/00021.json";
    const MENU: &str = "fixtures/wj-I_a.menu.json";
    const R01_GROUP: &str = "15/macro:research/jumbling/restoration/15-lowering-machine/results/certificates/R01.json#";
    const R01_DIGEST: &str = "2430f4cc99ea121a6d3476ec21b66fc401e277d13809ad5e1c979e6e0abe1472";
    // Build a valid ps1.38-git-manifest/1 for the 4 real corpus members plus the menu file in root. It names the table too, which
    // no import is given.
    let members = [R01, R01_CHECK, STOP, JAMS];
    let mut records = Vec::new();
    let mut entries_for_hash: Vec<(String, String)> = Vec::new();
    for m in members.into_iter().chain([TABLE]) {
        let bytes = std::fs::read(checkout().join(m)).expect(m);
        let sha = sha256_hex(&bytes);
        let canon = json::parse(&bytes).expect("json").canonical();
        let csha = sha256_hex(canon.as_bytes());
        let blob = "0".repeat(40);
        entries_for_hash.push((m.to_owned(), blob.clone()));
        records.push(json::object([
            ("path", text(m)),
            ("git_blob", text(&blob)),
            ("stored_sha256", text(&sha)),
            ("stored_bytes", Value::Int(bytes.len() as i64)),
            ("decoded_sha256", text(&sha)),
            ("decoded_bytes", Value::Int(bytes.len() as i64)),
            ("canonical_sha256", text(&csha)),
            ("canonical_bytes", Value::Int(canon.len() as i64)),
        ]));
    }
    entries_for_hash.sort();
    let full: String = entries_for_hash.iter().map(|(p, b)| format!("{p}\0{b}\n")).collect();
    let rec_sha = sha256_hex(Value::Array(records.clone()).canonical().as_bytes());
    let full_sha = sha256_hex(full.as_bytes());
    let manifest_val = json::object([
        ("format", text("ps1.38-git-manifest/1")),
        ("records", Value::Array(records)),
        ("auxiliary_corpus", Value::Array(vec![])),
        ("record_manifest_sha256", text(&rec_sha)),
        ("full_corpus_manifest_sha256", text(&full_sha)),
        ("full_corpus_entries", Value::Int(members.len() as i64 + 1)),
    ]);
    let manifest_path = root.join("manifest.json");
    std::fs::write(&manifest_path, manifest_val.canonical()).unwrap();
    let fixture = std::fs::read(checkout().join("research/jumbling/fixtures/wj-I_a.json")).unwrap();
    let menu_bytes = at(&json::parse(&fixture).unwrap(), "menu").canonical();
    let menu_path = root.join("menu.json");
    std::fs::write(&menu_path, menu_bytes).unwrap();

    grant(MANIFEST, &manifest_path, true);
    grant(R01, &checkout().join(R01), true);
    grant(R01_CHECK, &checkout().join(R01_CHECK), true);
    grant(STOP, &checkout().join(STOP), true);
    grant(TABLE, &checkout().join(TABLE), true);
    grant(MENU, &menu_path, true);
    // Refused grant (missing file).
    grant("missing.json", &root.join("does-not-exist.json"), false);

    let r_invoke = |row: &str, args: Value| -> (String, String, u64) {
        let s = args.canonical();
        let mut job = 0;
        // SAFETY: live handle and readable bytes.
        run.ok(unsafe { m6h_research_invoke(run.host, row.as_ptr(), row.len(), s.as_ptr(), s.len(), &mut job) });
        let ans = run.answer();
        (word(&ans, "command").to_owned(), word(&ans, "request").to_owned(), job)
    };
    let r_wait_read = |cmd: &str, req: &str| -> Value {
        loop {
            run.pump();
            // SAFETY: live handle and readable bytes.
            run.ok(unsafe { m6h_research_read(run.host, cmd.as_ptr(), cmd.len(), req.as_ptr(), req.len()) });
            let ans = run.answer();
            if word(&ans, "state") != "loading" {
                return ans;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    // Refused import (jams.json not yet granted).
    let import_args = json::object([
        ("manifest", text(MANIFEST)),
        ("members", Value::Array(members.iter().map(|m| text(m)).collect())),
    ]);
    let (c, q, _) = r_invoke("research.archive.import", import_args.clone());
    assert_eq!(word(&r_wait_read(&c, &q), "state"), "error");
    // Grant jams.json and import cleanly.
    grant(JAMS, &checkout().join(JAMS), true);
    let (c, q, _) = r_invoke("research.archive.import", import_args);
    let imp = r_wait_read(&c, &q);
    assert_eq!(word(&imp, "state"), "current", "{}", imp.canonical());
    let missing = at(&imp, "answer/answer/totals/missing").clone();
    // Claims read.
    let (c, q, _) = r_invoke("research.claims", args([("group", R01_GROUP)]));
    assert_eq!(word(&r_wait_read(&c, &q), "state"), "current");
    // Passing check run of R01.
    let check_args = json::object([
        ("checker", text("s15.macro")),
        ("certificate", text(R01)),
        ("inputs", args([("table", TABLE), ("menu", MENU), ("jams", JAMS)])),
        ("level", text("poses")),
        ("digest", text(R01_DIGEST)),
        ("puzzle", text("jumbling")),
    ]);
    let (c, q, _) = r_invoke("research.check.run", check_args.clone());
    let run_ans = r_wait_read(&c, &q);
    assert_eq!(word(&run_ans, "state"), "current", "{}", run_ans.canonical());
    let run_sha = word(&run_ans, "answer/answer/run").to_owned();
    // Report read.
    let (c, q, _) = r_invoke("research.check.report", json::object([("run", text(&run_sha)), ("check", Value::Int(0))]));
    assert_eq!(word(&r_wait_read(&c, &q), "state"), "current");
    // Reproduce.
    let (c, q, _) = r_invoke("research.run.reproduce", args([("run", &run_sha)]));
    let repro_ans = r_wait_read(&c, &q);
    assert_eq!(word(&repro_ans, "answer/answer/answer/kind"), "same");
    // Second check run that fails (unknown checker) — must never report the earlier run's verdict.
    let bad_check = json::object([
        ("checker", text("no.such.checker")),
        ("certificate", text(R01)),
        ("inputs", args([("table", TABLE), ("menu", MENU), ("jams", JAMS)])),
        ("level", text("poses")),
        ("digest", text(R01_DIGEST)),
        ("puzzle", text("jumbling")),
    ]);
    let (c, q, _) = r_invoke("research.check.run", bad_check);
    assert_eq!(word(&r_wait_read(&c, &q), "state"), "error");
    // Synchronously refused solving row in research session.
    let bad_row = "twist.apply";
    let mut job = 0;
    // SAFETY: live handle and readable bytes.
    let code = unsafe { m6h_research_invoke(run.host, bad_row.as_ptr(), bad_row.len(), ptr::null(), 0, &mut job) };
    assert_ne!(code, M6H_OK);
    // Close research session cleanly.
    // SAFETY: live handle.
    run.ok(unsafe { m6h_research_close(run.host) });
    say(&json::object([("run", text(&run_sha)), ("missing", missing)]));
}

/// Two solves by the row that makes one, the second beside the first, a practice copy with the macro of that one, and a
/// practice copy of a fixture after one that fails.
fn made(root: &Path) {
    let run = Run::new();
    for (folder, puzzle) in [("a", "jumble-on"), ("b", "jumble-off")] {
        let session = [("session", text(&path(&root.join(folder)))), ("menu", text(&menu()))];
        let [session, menu] = session;
        run.row("session.new", json::object([session, menu, ("puzzle", text(puzzle)), ("confirm", Value::Bool(true))]));
        run.settle();
        run.key("KeyJ");
    }
    let word = json::object([("kind", text("word")), ("moves", Value::Array(vec![Value::Int(3)]))]);
    let word = json::object([("recipe", Value::Array(vec![word]))]);
    run.invoke("macro.save", json::object([("name", text("m")), ("word", word), ("confirm", Value::Bool(true))]));
    run.settle();
    let [session, beside] = [("session", text(&path(&root.join("d")))), ("open", Value::Bool(false))];
    run.row("session.practice", json::object([session, beside, ("confirm", Value::Bool(true))]));
    let (fixture, menu, assets) = (root.join("fixture"), menu(), checkout().join("assets"));
    let kernel = Arc::new(c600_kernel::Kernel::load(&assets).expect("the model"));
    c600_shell_host::fixture::write_word(kernel, &assets, Path::new(&menu), &fixture, &[[0, 1]]).expect("a fixture");
    for (folder, file) in [("none", "no.json"), ("c", "fixture.json")] {
        let [session, file] = [root.join(folder), fixture.join(file)].map(|file| text(&path(&file)));
        let args = [("session", session), ("fixture", file), ("confirm", Value::Bool(true))];
        let request = json::object([("row", text("session.practice")), ("args", json::object(args))]).canonical();
        // SAFETY: a live handle and readable bytes.
        let code = unsafe { m6h_lifecycle(run.host, request.as_ptr(), request.len()) };
        assert_eq!(code == M6H_OK, folder == "c", "{}", run.error());
    }
    run.settle();
    run.key("KeyJ");
    run.say_receipts();
}

/// Leaves a solve with its time running, and opens it again in each way that there is: by the check of a close, directly,
/// and by the row.
fn left(root: &Path) {
    let a = root.join("a");
    let starts = |run: &Run| run.invoke("session.timer.start", json::object([]));
    let run = Run::new();
    run.open(&a, M6H_PUZZLE_JUMBLE_OFF);
    starts(&run);
    run.close();
    run.resume(&a);
    starts(&run);
    let run = Run::after(run);
    let (menu, assets) = (menu(), checkout().join("assets"));
    // SAFETY: a live handle, used on this thread only and between calls.
    let host = unsafe { &mut *run.host };
    let gate = host.gate().expect("the kernel check");
    let opening = Opening {
        kernel: Arc::new(c600_kernel::Kernel::load(&assets).expect("the model")),
        exact: Box::new(|| load_exact(&assets)),
        folder: &a,
        menu_file: Path::new(&menu),
        overlay: None,
        gate: &gate,
        disk: None,
    };
    let turns = Turns::resume(opening).expect("the reopened session");
    host.start_session(turns, &a).expect("it opens");
    run.settle();
    run.key("KeyJ");
    starts(&run);
    let run = Run::after(run);
    run.resume(&a);
}

/// Makes a second solve, and takes its start back while the disk refuses its journal: the first one has its opening by then.
fn back(root: &Path) {
    let run = Run::new();
    for folder in ["a", "b"] {
        let [session, menu] = [path(&root.join(folder)), menu()].map(|file| text(&file));
        let args = [("session", session), ("menu", menu), ("puzzle", text("jumble-off")), ("confirm", Value::Bool(true))];
        run.row("session.new", json::object(args));
        run.settle();
    }
    let journal = root.join("b/journal");
    let writable = |may: bool| {
        let mut access = std::fs::metadata(&journal).expect("the journal").permissions();
        access.set_readonly(!may);
        std::fs::set_permissions(&journal, access).expect("its access");
    };
    let undo = at(&run.receipts().pop().expect("a receipt"), "history/mechanical/undo").clone();
    writable(false);
    run.invoke("session.undo", json::object([("hint", undo), ("confirm", Value::Bool(true))]));
    writable(true);
}

/// The answer to one more host, which is not used.
fn one_more() -> Value {
    let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
    let (table, assets, mut host) = (functions(), path(&checkout().join("assets")), ptr::null_mut());
    // SAFETY: the table is the shim's, the context a live shim, and the path's bytes are readable.
    let code = unsafe { m6h_create(&table, shim.cast(), assets.as_ptr(), assets.len(), &mut host) };
    assert_eq!(host.is_null(), code != M6H_OK);
    Value::Int(i64::from(code))
}

/// A host after the last one of the program ended, and the record with it.
fn again(root: &Path) {
    let run = Run::new();
    run.open(&root.join("a"), M6H_PUZZLE_JUMBLE_OFF);
    drop(run);
    say(&json::object([("code", one_more())]));
}

/// A program that was told to keep a record over a pipe that is not there.
fn damaged() {
    std::env::set_var(VARIABLE, format!("7 {}", u32::MAX - 3));
    say(&json::object([("code", one_more())]));
}

fn silent(root: &Path) {
    let run = Run::new();
    run.open(&root.join("a"), M6H_PUZZLE_JUMBLE_OFF);
    // The rows of these fill the pipe, and then the queue.
    for _ in 0..9000 {
        let mut job = 0;
        let row = "no.such.row";
        // SAFETY: a live handle, readable bytes and a writable job.
        unsafe { m6h_invoke(run.host, row.as_ptr(), row.len(), ptr::null(), 0, &mut job) };
    }
}

/// How long a turn takes, for the measurement: the median and the slowest of the calls, in microseconds.
fn turns(root: &Path) {
    let run = Run::new();
    run.open(&root.join("a"), M6H_PUZZLE_JUMBLE_OFF);
    let mut times: Vec<_> = (0..400)
        .map(|_| {
            let begun = Instant::now();
            run.key("KeyJ");
            let time = begun.elapsed().as_nanos() as i64;
            run.settle();
            time
        })
        .collect();
    times.sort_unstable();
    let of = |part: usize| Value::Int(times[times.len() * part / 100]);
    say(&json::object([("median", of(50)), ("p95", of(95)), ("p99", of(99))]));
}

/// What a scene said, without what differs from one run to the next: every digest and the epochs, which are drawn at
/// random. The folder of the scene is its own too.
pub fn plain(said: &Value, root: &Path) -> String {
    let root = Value::String(path(root)).canonical();
    let said = said.canonical().replace(root.trim_matches('"'), "ROOT");
    let hex = |c: char| c.is_ascii_digit() || ('a'..='f').contains(&c);
    let mut plain = String::new();
    for part in said.split_inclusive(|c| !hex(c)) {
        let digits = part.trim_end_matches(|c| !hex(c));
        plain += if digits.len() >= 16 { "DIGEST" } else { digits };
        plain += &part[digits.len()..];
    }
    plain
}

/// The files below `root`, by their names; the drawn ones without them.
pub fn files(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut folders = vec![root.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).expect("a folder") {
            let entry = entry.expect("an entry").path();
            found.push(plain(&text(&path(entry.strip_prefix(root).expect("below"))), root));
            if entry.is_dir() {
                folders.push(entry);
            }
        }
    }
    found.sort_unstable();
    found
}

/// Runs the judge over the record `lines` as a driver would write it down, and the closed journals of `folders`:
/// whether it confirms, and its words.
pub fn judged(judge: &OsStr, lines: &[Value], root: &Path, folders: &[&str]) -> (bool, String) {
    let (last, rows) = lines.split_last().expect("a record");
    let nonce = text(&sha256_hex(b"nonce"));
    let digest = |name: &str| text(&sha256_hex(name.as_bytes()));
    let names = ["attempt", "build", "fixture"].map(|name| (name, digest(name)));
    let [attempt, build, fixture] = names;
    let header = json::object([attempt, build, fixture, ("format", text("c600-k2-evidence-1")), ("unit", text("M4"))]);
    let clock = |row: Option<&Value>| at(row.expect("a row"), "at").clone();
    let own = |kind: &str, seq: i64, clock: Value, name: &str, value: Value| {
        let place = [("from", text("driver")), ("kind", text(kind)), ("launch", Value::Int(1))];
        let [from, kind, launch] = place;
        json::object([from, kind, launch, ("seq", Value::Int(seq)), ("at", clock), (name, value)])
    };
    let mut bodies = vec![own("launch", 1, clock(rows.first()), "nonce", nonce.clone())];
    let mut host = Vec::new();
    for row in rows {
        let mut fields = row.as_object().expect("a body").clone();
        fields.insert("launch".to_owned(), Value::Int(1));
        host.push(Value::Object(fields));
    }
    let last_of = |body: &Value| text(&sha256_hex(body.canonical().as_bytes()));
    let exit = own("exit", 2, clock(rows.last()), "code", Value::Int(0));
    let kept = |rows: usize, last: &Value| json::object([("rows", Value::Int(rows as i64)), ("last", last_of(last))]);
    let producers = json::object([("driver", kept(2, &exit)), ("host", kept(host.len(), host.last().expect("a row")))]);
    bodies.extend(host);
    bodies.push(exit);
    let (mut stream, mut before) = (header.canonical() + "\n", sha256_hex(header.canonical().as_bytes()));
    for (n, body) in bodies.iter().enumerate() {
        let line = [("body", body.clone()), ("n", Value::Int(n as i64 + 1)), ("prev", text(&before))];
        let line = json::object(line).canonical();
        before = sha256_hex(line.as_bytes());
        stream += &(line + "\n");
    }
    let launch = json::object([
        ("nonce", nonce),
        ("exit", Value::Int(0)),
        ("rows", Value::Int(bodies.len() as i64)),
        ("last", text(&before)),
        ("producers", producers),
        ("works", at(last, "works").clone()),
    ]);
    let seals = folders.iter().map(|folder| {
        let bytes = std::fs::read(root.join(folder).join("journal")).expect("a journal");
        let frames = frames(&bytes);
        let txs: Vec<_> = frames.iter().filter_map(|(_, frame)| frame.get("transaction")).collect();
        let start = at(&frames[0].1, "start");
        json::object([
            ("last", txs.last().map_or(start, |tx| at(tx, "post")).clone()),
            ("length", Value::Int(txs.len() as i64)),
            ("frames", Value::Int(frames.len() as i64)),
            ("genesis", text(&frames[0].0)),
            ("journal", text(&sha256_hex(&bytes))),
            ("start", Value::Int(0)),
        ])
    });
    let ends = json::object([
        ("format", text("c600-k2-ends-1")),
        ("header", header),
        ("launches", Value::Array(vec![launch])),
        ("solves", Value::Array(seals.collect())),
    ]);
    let (one, two) = (root.join("stream"), root.join("ends"));
    std::fs::write(&one, stream).expect("the stream");
    std::fs::write(&two, ends.canonical()).expect("the ends");
    let mut program = Command::new(judge);
    program.arg("evidence").arg(&one).arg("--ends").arg(&two);
    program.args(folders.iter().map(|folder| root.join(folder)));
    let answer = program.output().expect("the judge runs");
    let words = [answer.stdout, answer.stderr].concat();
    (answer.status.success(), String::from_utf8_lossy(&words).into_owned())
}
