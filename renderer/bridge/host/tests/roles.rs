//! K2, the solver's working orbit, the buffers and one lock over the C interface (draft): the two readings, and the working
//! orbit that a filter names. Each test is one case that must never happen.
#[path = "../../tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use std::{fs, ptr};

use c600_kernel::json::{self, Value};
use c600_render::FakeCore;
use c600_shell_host::filters::m6h_filter_context;
use c600_shell_host::lifecycle::m6h_lifecycle;
use c600_shell_host::preview::{m6h_preview_bind, m6h_preview_look, m6h_preview_state};
use c600_shell_host::readings::m6h_solve_read;
use c600_shell_host::*;
use common::{functions, previews, support::SIZE, Shim};

/// The flag of a pane that draws the puzzle as it is after the preview.
const AFTER: u32 = 2;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn text(s: &str) -> Value {
    Value::String(s.into())
}

fn at<'a>(value: &'a Value, keys: &str) -> &'a Value {
    keys.split('/').fold(value, |value, key| value.get(key).unwrap_or_else(|| panic!("no {key} in {value:?}")))
}

fn read(call: impl Fn(*mut u8, u32, &mut u32) -> i32) -> String {
    let mut size = 0;
    assert_eq!(call(ptr::null_mut(), 0, &mut size), M6H_E_INVALID_ARGUMENT);
    let mut bytes = vec![0; size as usize];
    assert_eq!(call(bytes.as_mut_ptr(), size, &mut size), M6H_OK);
    bytes.pop();
    String::from_utf8(bytes).unwrap()
}

/// An empty folder of the test's own.
struct Temp(PathBuf);

impl Temp {
    fn new(name: &str) -> Temp {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("roles-{name}-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        Temp(root)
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
        // SAFETY: the host and the shim that `new` made, each ended once.
        unsafe {
            m6h_destroy(self.0);
            drop(Box::from_raw(self.1));
        }
    }
}

impl Run {
    fn new() -> Run {
        let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
        let assets = repo().join("assets");
        let assets = assets.to_str().unwrap();
        let (mut host, mut table) = (ptr::null_mut(), functions());
        table.frame_submit_panes = previews::submit_panes;
        // SAFETY: a table and a shim that outlive the host, readable bytes and a writable handle.
        unsafe {
            assert_eq!(m6h_create(&table, shim.cast(), assets.as_ptr(), assets.len(), &mut host), M6H_OK);
            let run = Run(host, shim);
            run.ok(m6h_set_viewport(host, SIZE.0, SIZE.1));
            let camera = [0., 1., 0., 0., -1., 0., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];
            run.ok(m6h_set_camera(host, camera.as_ptr()));
            run.ok(m6h_preview_bind(host, Some(previews::poses), Some(previews::transform)));
            run
        }
    }

    #[track_caller]
    fn ok(&self, code: i32) {
        // SAFETY: a live handle and a buffer of the length that is given.
        assert_eq!(code, M6H_OK, "{}", read(|b, n, s| unsafe { m6h_last_error(self.0, b, n, s) }));
    }

    fn answer(&self) -> Value {
        // SAFETY: as in `ok`.
        json::parse(read(|b, n, s| unsafe { m6h_answer(self.0, b, n, s) }).as_bytes()).unwrap()
    }

    /// Opens the solve in `folder`, or makes it there.
    fn open(&self, row: &str, folder: &Path) -> Value {
        let menu = repo().join("research/jumbling/fixtures/wj-I_a.json");
        let mut args = vec![("session", text(folder.to_str().unwrap())), ("menu", text(menu.to_str().unwrap()))];
        args.extend((row == "session.new").then_some(("confirm", Value::Bool(true))));
        args.extend((row == "session.resume").then_some(("puzzle", text("jumble-on"))));
        let args = Value::Object(args.into_iter().map(|(name, value)| (name.to_owned(), value)).collect());
        let request = json::object([("row", text(row)), ("args", args)]).canonical();
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_lifecycle(self.0, request.as_ptr(), request.len()) });
        let answer = self.answer();
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_set_pane(self.0, 0, VIEW.0, 0, 0, SIZE.0, SIZE.1, 0) });
        self.install();
        answer
    }

    /// Lets the core finish its work and the host install what waits for it.
    fn install(&self) {
        for _ in 0..2 {
            // SAFETY: a live handle, and the shim, which the host uses only inside its calls.
            unsafe {
                (*self.1).fake.complete();
                self.ok(m6h_pump(self.0));
            }
        }
    }

    /// Draws the pane as the puzzle is, or as it is after the preview.
    fn after(&self, preview: bool) {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_set_pane_flags(self.0, 0, if preview { AFTER } else { 0 }) });
    }

    fn status(&self) -> Value {
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_lifecycle(self.0, b"{}".as_ptr(), 2) });
        self.answer()
    }

    fn close(&self) {
        let mut pass = 0;
        // SAFETY: a live handle and a writable answer.
        self.ok(unsafe { m6h_close_session(self.0, 0, &mut pass) });
        assert_eq!(pass, 1);
    }

    fn invoke(&self, row: &str, args: Value) -> Value {
        let (args, mut job) = (args.canonical(), 0);
        // SAFETY: a live handle, readable bytes and a writable job.
        self.ok(unsafe { m6h_invoke(self.0, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) });
        self.answer()
    }

    /// Presses `row`, which must become one action.
    #[track_caller]
    fn done(&self, row: &str, args: &str) -> Value {
        let receipt = self.invoke(row, json::parse(args.as_bytes()).unwrap());
        let status = at(&receipt, "status/name").as_str().unwrap();
        assert!(["completed", "committed"].contains(&status), "{row}: {receipt:?}");
        receipt
    }

    /// A whole answer of a reading.
    fn answered(&self, request: &str) -> Value {
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_solve_read(self.0, request.as_ptr(), request.len()) });
        self.answer()
    }

    fn read(&self, request: &str) -> Value {
        let answer = self.answered(request);
        assert_eq!(at(&answer, "refused"), &Value::Null, "{request}");
        at(&answer, "value").clone()
    }

    fn roles(&self) -> Value {
        self.read(r#"{"read":"solve.roles"}"#)
    }

    /// The roles without the revision, which a reopen changes.
    fn named(&self) -> [Value; 6] {
        let roles = self.roles();
        ["orbit", "target", "buffers", "certified", "locked", "policy"].map(|key| at(&roles, key).clone())
    }

    /// Says what the solver's press on the filter panel says.
    fn context(&self, request: &str) -> Value {
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_filter_context(self.0, request.as_ptr(), request.len()) });
        self.answer()
    }

    /// Takes the last role back, which is a step of the desk.
    fn undo(&self) {
        let hint = at(&self.status(), "desk/undo").clone();
        let undone = self.invoke("desk.undo", json::object([("confirm", Value::Bool(true)), ("hint", hint)]));
        assert_eq!(at(&undone, "status/name"), &text("committed"), "{undone:?}");
    }

    /// Mixes the puzzle, which begins another solve.
    fn scramble(&self) {
        self.done("session.scramble", r#"{"seed":7,"length":1000,"phase":"Core"}"#);
        let draft = json::object([("record", text("solving/draft"))]);
        let preview = self.preview(json::object([("draft", draft)]));
        self.execute(preview);
    }

    /// The preview of a draft, once it is there.
    fn preview(&self, draft: Value) -> Value {
        let receipt = self.invoke("operation.preview", draft);
        loop {
            // SAFETY: a live handle.
            self.ok(unsafe { m6h_preview_state(self.0) });
            if at(&self.answer(), "computing") == &Value::Null {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
            self.frame();
        }
        self.install();
        at(&receipt, "job").clone()
    }

    /// Shows the preview and commits it.
    fn execute(&self, preview: Value) {
        self.after(true);
        self.frame();
        std::thread::sleep(Duration::from_millis(250));
        self.done("operation.execute", &json::object([("preview", preview)]).canonical());
        self.after(false);
    }

    /// One frame, shown.
    fn frame(&self) {
        let (mut rows, mut count) = (vec![M6hPresented::default(); 16], 0);
        // SAFETY: a live handle, writable rows of the count that is given, and the shim, which the host uses only inside
        // its calls.
        unsafe {
            self.ok(m6h_frame(self.0, &mut M6hFrame::default()));
            let fake = &mut (*self.1).fake;
            fake.complete();
            let last = fake.submitted.len() as u64;
            assert!(fake.show(last));
            self.ok(m6h_read_presented(self.0, rows.as_mut_ptr(), 16, &mut count));
        }
    }
}

const NOTHING: &str = r#"[null,null,{"a":null,"b":null},null,[],"net"]"#;

/// O33 with a Target and two buffers.
fn of_o33(run: &Run) {
    run.done("orbit.switch", r#"{"orbit":33}"#);
    run.done("target.current.set", r#"{"piece":364,"destination":431}"#);
    run.done("buffer.assign", r#"{"role":"A","position":115}"#);
    run.done("buffer.assign", r#"{"role":"B","position":237}"#);
}

fn list(named: &[Value; 6]) -> String {
    Value::Array(named.to_vec()).canonical()
}

/// Never: a role that the solver did not name is told, a role of one solve stands in another, or one is another after the
/// solve was closed and opened again.
#[test]
fn the_roles_are_those_of_the_open_solve() {
    let folder = Temp::new("open");
    let run = Run::new();
    run.open("session.new", &folder.0.join("solve"));
    assert_eq!(list(&run.named()), NOTHING);
    of_o33(&run);
    run.done("protection.orbit.set", r#"{"orbits":[2,5,30]}"#);
    run.done("protection.orbit.unlock", r#"{"orbit":5,"confirm":true}"#);
    let told = r#"[33,{"current":true,"frame":null,"occupant":431,"position":431,"wanted":364,"wanted_at":364},"#
        .to_owned()
        + r#"{"a":{"occupant":115,"position":115},"b":{"occupant":237,"position":237}},[2712,175618,35778],[2,30],"net"]"#;
    assert_eq!(list(&run.named()), told);
    let asked = run.answered(r#"{"read":"solve.roles"}"#);
    assert_eq!(at(&asked, "value/revision"), at(&asked, "revision"));

    run.close();
    run.open("session.new", &folder.0.join("other"));
    assert_eq!(list(&run.named()), NOTHING, "the roles of the solve before");
    run.close();
    run.open("session.resume", &folder.0.join("solve"));
    assert_eq!(list(&run.named()), told, "opened again");
    run.close();
}

/// Never: the last look before a commit is of another preview, leaves out an orbit that moves or a piece that the solver
/// named, or says another place than the commit leaves.
#[test]
fn the_last_look_names_what_the_solver_named() {
    let folder = Temp::new("look");
    let run = Run::new();
    run.open("session.new", &folder.0.join("solve"));
    of_o33(&run);
    let look = |id: u64, piece: i64| {
        // SAFETY: a live handle.
        run.ok(unsafe { m6h_preview_look(run.0, id, piece) });
        run.answer()
    };
    let word = json::parse(br#"{"draft":{"recipe":[{"kind":"word","moves":[5,-7]}]}}"#).unwrap();
    run.done("protection.orbit.set", r#"{"orbits":[6]}"#);
    let against = run.preview(word.clone());
    let told = look(against.as_i64().unwrap() as u64, -1);
    assert_eq!([at(&told, "locked"), at(&told, "against")], [&Value::Array(vec![Value::Int(6)]); 2]);
    run.done("protection.orbit.unlock", r#"{"orbit":6,"confirm":true}"#);
    let preview = run.preview(word);
    let id = preview.as_i64().unwrap() as u64;
    assert_eq!(
        (look(id + 1, 364), look(id, -1).get("goes").and_then(Value::as_array).unwrap().len()),
        (Value::Null, 3)
    );
    // How many the solver chose is told on its own, so that a window can say that some of them are not known.
    assert_eq!([at(&look(id, -1), "named"), at(&look(id, 512), "named")], [&Value::Int(3), &Value::Int(4)]);
    let (told, before) = (look(id, 512), run.read(r#"{"read":"solve.completion","limit":1,"after":null,"at":null}"#));
    run.execute(preview);
    let (roles, after) = (run.roles(), run.read(r#"{"read":"solve.completion","limit":1,"after":null,"at":null}"#));
    let goes = at(&told, "goes").as_array().unwrap();
    let names: Vec<_> = goes.iter().map(|one| at(one, "role").as_str().unwrap().to_owned()).collect();
    assert_eq!(names, ["target", "buffer_a", "buffer_b", "piece"]);
    assert_eq!((at(&goes[0], "piece"), at(&goes[0], "from")), (&Value::Int(364), &Value::Int(364)));
    assert_eq!(at(&goes[0], "to"), at(&roles, "target/wanted_at"));
    let home = |progress: &Value| {
        let rows =
            at(progress, "facts/orbits").as_array().unwrap().iter().filter(|row| at(row, "orbit") != &Value::Int(-1));
        rows.map(|row| [at(row, "orbit").clone(), at(row, "pieces").clone(), at(row, "home").clone()])
            .collect::<Vec<_>>()
    };
    let homes = at(&told, "homes").as_array().unwrap();
    assert!(!homes.is_empty());
    for (was, is) in home(&before).into_iter().zip(home(&after)) {
        match homes.iter().find(|row| at(row, "orbit") == &was[0]) {
            Some(row) => assert_eq!(
                ["pieces", "before", "after"].map(|key| at(row, key).clone()),
                [is[1].clone(), was[2].clone(), is[2].clone()]
            ),
            None => assert_eq!(was, is),
        }
    }
    run.close();
}

/// Never: the orbit that a filter names is another than the solver's; a press lets the Target and the buffers go without
/// saying so; the number that stands already becomes an action; or a refused press changes another field. What stands at a
/// position is told with Jumble on.
#[test]
fn the_filter_s_working_orbit_is_the_solver_s_record() {
    let folder = Temp::new("filter");
    let run = Run::new();
    run.open("session.new", &folder.0.join("solve"));
    let none = run.roles();
    let answer = run.context(r#"{"working_orbit":null}"#);
    assert_eq!((at(&answer, "refused"), at(&answer, "let_go")), (&Value::Null, &Value::Null));
    assert_eq!(run.roles(), none, "no orbit stands, and none was named");
    let answer = run.context(r#"{"working_orbit":33}"#);
    assert_eq!((at(&answer, "context/working_orbit"), at(&answer, "let_go")), (&Value::Int(33), &Value::Null));
    run.done("buffer.assign", r#"{"role":"B","position":237}"#);
    assert_eq!(at(&run.context(r#"{"working_orbit":30}"#), "let_go"), &text("Let go: buffer B. Undo brings it back."));
    run.undo();
    run.done("target.current.set", r#"{"piece":364,"destination":431}"#);
    run.done("buffer.assign", r#"{"role":"A","position":115}"#);

    let before = run.roles();
    for request in [r#"{"working_orbit":33}"#, r#"{"selected_piece":5}"#, r#"{"reference_buffers":true}"#, "{}"] {
        let answer = run.context(request);
        assert_eq!((at(&answer, "refused"), at(&answer, "let_go")), (&Value::Null, &Value::Null), "{request}");
        assert_eq!(run.roles(), before, "{request} is no action");
    }
    let refused = run.context(r#"{"working_orbit":null,"selected_piece":6}"#);
    assert_eq!(at(&refused, "refused/message"), &text("the working orbit is left by a switch to another orbit"));
    assert_eq!(run.roles(), before);
    let answer = run.context("{}");
    assert_eq!(at(&answer, "context/selected_piece"), &Value::Int(5), "a refused press changed the selection");

    let answer = run.context(r#"{"working_orbit":30}"#);
    let words = "Let go: the Target, buffer A and buffer B. Undo brings them back.";
    assert_eq!((at(&answer, "context/working_orbit"), at(&answer, "let_go")), (&Value::Int(30), &text(words)));
    let [orbit, target, buffers, ..] = run.named();
    assert_eq!((orbit, target), (Value::Int(30), Value::Null));
    assert_eq!(buffers.canonical(), r#"{"a":null,"b":null}"#);
    run.undo();
    assert_eq!(run.named()[..4], ["orbit", "target", "buffers", "certified"].map(|key| at(&before, key).clone()));
    assert_eq!(at(&run.context("{}"), "context/working_orbit"), &Value::Int(33));

    // With Jumble on the row is refused, and so is the press; what stands at a position is not known.
    run.done("jumble.on", &json::object([("revision", at(&run.roles(), "revision").clone())]).canonical());
    let before = run.roles();
    assert_eq!(at(&before, "buffers/a").canonical(), r#"{"occupant":null,"position":115}"#);
    let unknown = [at(&before, "target/occupant"), at(&before, "target/wanted_at"), at(&before, "target/current")];
    assert_eq!(unknown, [&Value::Null, &Value::Null, &Value::Bool(false)]);
    let answer = run.answered(r#"{"read":"solve.unfinished","orbit":33,"after":null,"limit":5,"at":null}"#);
    assert_eq!(at(&answer, "refused/code"), &text("KN5:input.retained_tool_needs_jumble_off"));
    let refused = run.context(r#"{"working_orbit":30,"selected_piece":6}"#);
    assert_eq!(at(&refused, "refused/message"), &text("the retained workflow needs Jumble off"));
    assert_eq!((run.roles(), at(&run.context("{}"), "context/selected_piece")), (before, &Value::Int(5)));
    run.close();
}

/// Never: a page is ordered by anything but the number, goes on over a change, or passes for a finished orbit when it is
/// empty.
#[test]
fn the_unfinished_positions_come_in_pages() {
    let folder = Temp::new("pages");
    let run = Run::new();
    run.open("session.new", &folder.0.join("solve"));
    let first = |orbit: i64, limit: i64| {
        format!(r#"{{"read":"solve.unfinished","orbit":{orbit},"after":null,"limit":{limit},"at":null}}"#)
    };
    assert_eq!(run.read(&first(33, 20)).canonical(), r#"{"left":0,"next":null,"positions":[]}"#, "the solved puzzle");
    run.scramble();
    let (mut request, mut read, mut left) = (first(5, 1000), Vec::new(), None);
    let mut second = None;
    loop {
        let answer = run.answered(&request);
        let page = at(&answer, "value");
        let count = at(page, "left").as_i64().unwrap();
        assert_eq!(*left.get_or_insert(count), count);
        for row in at(page, "positions").as_array().unwrap() {
            let numbers = ["position", "occupant"].map(|key| at(row, key).as_i64().expect("a number"));
            let issue = if numbers[0] == numbers[1] { "turned" } else { "moved" };
            assert_eq!(at(row, "issue"), &text(issue));
            read.push(numbers[0]);
        }
        let Some(next) = at(page, "next").as_i64() else { break };
        assert_eq!(Some(&next), read.last());
        let after = [("after", Value::Int(next)), ("at", at(&answer, "reading").clone())];
        let fixed = [("read", text("solve.unfinished")), ("orbit", Value::Int(5)), ("limit", Value::Int(1000))];
        let fields = fixed.into_iter().chain(after).map(|(name, value)| (name.to_owned(), value));
        request = Value::Object(fields.collect()).canonical();
        second.get_or_insert(request.clone());
    }
    assert!(read.is_sorted_by(|a, b| a < b), "by their numbers, each once");
    assert_eq!(Some(read.len() as i64), left);
    let facts = run.read(r#"{"after":null,"at":null,"limit":0,"read":"solve.completion"}"#);
    let row = &at(&facts, "facts/orbits").as_array().unwrap()[5];
    assert_eq!(at(row, "pieces").as_i64().unwrap() - at(row, "home").as_i64().unwrap(), read.len() as i64);

    let refused = |request: &str| {
        let answer = run.answered(request);
        assert_eq!(at(&answer, "value"), &Value::Null, "{request}");
        at(&answer, "refused/code").as_str().unwrap().to_owned()
    };
    for wrong in [first(5, 0), first(5, 1001), first(-1, 5), r#"{"read":"solve.unfinished","orbit":5}"#.to_owned()] {
        assert_eq!(refused(&wrong), "KN5:input.argument_form", "{wrong}");
    }
    assert_eq!(refused(&first(35, 5)), "KN2:input.named_object_invalid");
    run.done("orbit.switch", r#"{"orbit":5}"#);
    assert_eq!(refused(&second.expect("O05 has more than one page")), "KN5:stale.revision_changed");
    let after: Vec<Duration> = [r#"{"read":"solve.roles"}"#.to_owned(), first(5, 1000), first(5, 20)]
        .iter()
        .map(|request| {
            let mut times: Vec<Duration> =
                (0..21).map(|_| (Instant::now(), run.answered(request)).0.elapsed()).collect();
            times.sort_unstable();
            times[10]
        })
        .collect();
    println!("solve.roles, a page of 1000 and one of 20 in O05, middle of 21: {after:?}");
    run.close();
}

/// Never: the window reads a frame that the solver did not set, a page of a block without the version that its row takes, or
/// a block that goes on over a change. A solve that was closed and opened again has both as they were.
#[test]
fn the_frame_and_the_blocks_are_read_as_they_were_set() {
    let folder = Temp::new("frame");
    let run = Run::new();
    run.open("session.new", &folder.0.join("solve"));
    let first = r#"{"read":"solve.block","block":"home","limit":2,"after":null,"at":null}"#;
    let empty = r#"{"block":null,"count":0,"members":[],"next":null,"reference":null,"right":false}"#;
    assert_eq!(run.read(first).canonical(), empty);
    run.done("orbit.switch", r#"{"orbit":33}"#);
    run.done("target.current.set", r#"{"piece":431,"destination":431}"#);
    assert_eq!(at(&run.roles(), "target/frame"), &Value::Null);
    run.done("target.frame.set", r#"{"position":431,"frame":"home"}"#);
    run.done("block.add_home", r#"{"positions":[431,115,364],"mode":"exact"}"#);
    let answer = run.answered(first);
    let member =
        |place: i64| format!(r#"{{"at":{place},"mode":"exact","piece":{place},"place":{place},"right":true}}"#);
    let told = format!(
        r#"{{"block":{{"record":"block/home","version":1}},"count":3,"members":[{},{}],"next":364,"reference":null,"right":true}}"#,
        member(115),
        member(364)
    );
    assert_eq!(at(&answer, "value").canonical(), told);
    let more = |answer: &Value| {
        let reading = at(answer, "reading").canonical();
        format!(r#"{{"read":"solve.block","block":"home","limit":2,"after":364,"at":{reading}}}"#)
    };
    assert_eq!(at(&run.read(&more(&answer)), "members").canonical(), format!("[{}]", member(431)));
    let block = at(&answer, "value/block").canonical();
    let word = r#"{"recipe":[{"kind":"word","moves":[5,-7]}]}"#;
    let args = format!(r#"{{"block":{block},"reference":{word}}}"#);
    run.done("block.reference.set", &args);
    let stale = run.answered(&more(&answer));
    assert_eq!(at(&stale, "refused/code"), &text("KN5:stale.revision_changed"));
    let carried = run.read(first);
    let of = ["block/version", "count", "right", "reference"].map(|key| at(&carried, key).canonical());
    assert_eq!(of, ["2", "3", "false", r#"{"letters":[5,-7],"turns":2}"#]);

    let set = r#"{"frame":"home","stands":true,"state":0}"#;
    assert_eq!(at(&run.roles(), "target/frame").canonical(), set);
    let told = |run: &Run| (at(&run.roles(), "target").clone(), run.read(first));
    let before = told(&run);
    run.close();
    run.open("session.resume", &folder.0.join("solve"));
    assert_eq!(told(&run), before, "opened again");
    run.close();
}
