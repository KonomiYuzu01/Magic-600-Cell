//! K2, the ways to a place that the solver names (ADR-D01.68; draft), through the host's C interface, over the bridge's C
//! shim and the fake core: the press, the list that the window reads, and the way that it uses. The table is read here a
//! second time, from the file. Every picture is the fake core's: no GPU run and no input evidence.

#[path = "../../tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use c600_kernel::archive;
use c600_kernel::json::{self, Value};
use c600_render::FakeCore;
use c600_shell_host::lifecycle::m6h_lifecycle;
use c600_shell_host::preload::load_exact;
use c600_shell_host::readings::m6h_solve_read;
use c600_shell_host::results::*;
use c600_shell_host::turns::{Opening, Turns};
use c600_shell_host::*;
use c600_tools::tool::named_word_block;
use common::support::SIZE;
use common::{functions, Shim};

const CAMERA: [f32; 16] = [0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn path(path: PathBuf) -> String {
    path.to_str().expect("a UTF-8 path").to_owned()
}

fn int(value: i64) -> Value {
    Value::Int(value)
}

fn string(value: &str) -> Value {
    Value::String(value.to_owned())
}

fn list(numbers: &[i64]) -> Value {
    Value::Array(numbers.iter().copied().map(Value::Int).collect())
}

fn numbers(value: &Value, key: &str) -> Vec<i64> {
    field(value, key).as_array().expect("a list").iter().map(|n| n.as_i64().expect("a number")).collect()
}

/// The value at `at`, field names separated by `/`.
fn field(value: &Value, at: &str) -> Value {
    at.split('/').fold(value.clone(), |value, key| {
        value.get(key).cloned().unwrap_or_else(|| panic!("no `{key}` of `{at}` in {}", value.canonical()))
    })
}

fn word(value: &Value, at: &str) -> String {
    field(value, at).as_str().unwrap_or_else(|| panic!("`{at}` is no text in {}", value.canonical())).to_owned()
}

/// A JSON text a call sizes and writes as [`m6h_answer`] does.
fn read(call: impl Fn(*mut u8, u32, &mut u32) -> i32) -> String {
    let mut size = 0u32;
    assert_eq!(call(ptr::null_mut(), 0, &mut size), M6H_E_INVALID_ARGUMENT);
    let mut buffer = vec![0u8; size as usize];
    assert_eq!(call(buffer.as_mut_ptr(), size, &mut size), M6H_OK);
    assert_eq!(buffer.pop(), Some(0));
    String::from_utf8(buffer).expect("UTF-8")
}

/// The orbit's row of the file.
fn tree(orbit: usize) -> &'static Value {
    static TREES: OnceLock<Value> = OnceLock::new();
    let trees = TREES.get_or_init(|| {
        let packed = std::fs::read(checkout().join("assets/execution_trees.json.gz")).expect("the table");
        json::parse(&archive::gunzip(&packed, 1 << 28).expect("a gzip file")).expect("JSON")
    });
    &trees.as_array().expect("a list")[orbit]
}

/// The ways of the file to `position`, by their nodes, each walked from the tree's own columns.
fn filed(orbit: usize, position: i64) -> Vec<(i64, Vec<i64>)> {
    let (at, parent, moves) =
        (numbers(tree(orbit), "positions"), numbers(tree(orbit), "parent"), numbers(tree(orbit), "move"));
    let way = |mut node: usize| {
        let mut word = Vec::new();
        while parent[node] >= 0 {
            word.insert(0, moves[node]);
            node = parent[node] as usize;
        }
        word
    };
    (0..at.len()).filter(|&node| at[node] == position).map(|node| (node as i64, way(node))).collect()
}

struct Run {
    shim: *mut Shim,
    host: *mut ShellHost,
    session: PathBuf,
    root: PathBuf,
}

impl Run {
    /// A host that holds no solve yet.
    fn bare(name: &str) -> Run {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("setups-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("the test's folder");
        let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
        let assets = path(checkout().join("assets"));
        let mut host = ptr::null_mut();
        // SAFETY: the table is the shim's, the context a live shim, and the path's bytes are readable.
        let code = unsafe { m6h_create(&functions(), shim.cast(), assets.as_ptr(), assets.len(), &mut host) };
        assert_eq!(code, M6H_OK);
        let run = Run { shim, host, session: root.join("session"), root };
        // SAFETY: a live handle and 16 readable floats.
        unsafe {
            run.ok(m6h_set_viewport(host, SIZE.0, SIZE.1));
            run.ok(m6h_set_camera(host, CAMERA.as_ptr()));
        }
        run
    }

    fn open(name: &str) -> Run {
        let run = Run::bare(name);
        let (menu, folder) = (Self::menu(), path(run.session.clone()));
        // SAFETY: a live handle and readable bytes.
        unsafe {
            run.ok(m6h_open_session(
                run.host,
                M6H_PUZZLE_JUMBLE_OFF,
                folder.as_ptr(),
                folder.len(),
                menu.as_ptr(),
                menu.len(),
                ptr::null(),
                0,
                ptr::null_mut(),
            ));
        }
        run.settle();
        run
    }

    fn menu() -> String {
        path(checkout().join("research/jumbling/fixtures/wj-I_a.json"))
    }

    /// Closes the session and opens it again from its journal; `bind` gets the turns before the host does.
    fn reopen(&self, bind: impl FnOnce(&mut Turns)) {
        // SAFETY: a live handle, used on this thread only and between calls.
        let host = unsafe { &mut *self.host };
        host.retire_session().expect("the session ends");
        let (assets, menu) = (checkout().join("assets"), Self::menu());
        let gate = host.gate().expect("the kernel check");
        let opening = Opening {
            kernel: Arc::new(c600_kernel::Kernel::load(&assets).expect("the model")),
            exact: Box::new(|| load_exact(&assets)),
            folder: &self.session,
            menu_file: Path::new(&menu),
            overlay: None,
            gate: &gate,
            disk: None,
        };
        let mut turns = Turns::resume(opening).expect("the session opens again");
        bind(&mut turns);
        host.start_session(turns, &self.session).expect("the session is the handle's");
        self.settle();
    }

    fn answer(&self) -> Value {
        // SAFETY: a live handle; `read` gives the buffer its size.
        let text = read(|buffer, size, out| unsafe { m6h_answer(self.host, buffer, size, out) });
        json::parse(text.as_bytes()).expect("the answer is JSON")
    }

    fn ok(&self, code: i32) {
        // SAFETY: a live handle; `read` gives the buffer its size.
        assert_eq!(code, M6H_OK, "{}", read(|b, size, out| unsafe { m6h_last_error(self.host, b, size, out) }));
    }

    fn settle(&self) {
        for _ in 0..2 {
            // SAFETY: the host uses the shim only inside its calls, never at the same time as the test.
            unsafe { (*self.shim).fake.complete() };
            // SAFETY: a live handle.
            self.ok(unsafe { m6h_pump(self.host) });
        }
    }

    /// One key: a twist for `KeyJ`, an undo for `Ctrl+KeyZ`.
    fn press(&self, chord: &str) {
        let mut key = M6hKey::default();
        // SAFETY: a live handle, readable bytes and a writable row.
        unsafe {
            self.ok(m6h_key_down(self.host, chord.as_ptr(), chord.len(), 0, &mut key));
            self.ok(m6h_key_up(self.host, chord.as_ptr(), chord.len()));
        }
        assert_ne!(key.press, M6H_PRESS_REFUSED, "{chord}");
        self.settle();
    }

    /// The receipt of `row`, which ends at once.
    fn invoke(&self, row: &str, args: Value) -> Value {
        let (mut job, args) = (0, args.canonical());
        // SAFETY: a live handle, readable bytes and a writable job.
        self.ok(unsafe { m6h_invoke(self.host, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) });
        assert_eq!(job, 0, "{row}");
        let (command, mut latest) = (word(&self.answer(), "command"), 0);
        // SAFETY: a live handle and a writable number.
        self.ok(unsafe { m6h_receipts(self.host, 0, &mut latest) });
        let receipts = field(&self.answer(), "receipts").as_array().expect("a list").to_vec();
        receipts.into_iter().rfind(|receipt| field(receipt, "command") == string(&command)).expect("its receipt")
    }

    fn done(&self, row: &str, args: Value) {
        let receipt = self.invoke(row, args);
        assert!(["committed", "no_effect"].contains(&&*word(&receipt, "outcome")), "{}", receipt.canonical());
    }

    fn refused(&self, row: &str, args: Value) -> (String, String) {
        let receipt = self.invoke(row, args);
        assert_eq!(field(&receipt, "outcome"), string("refused"), "{}", receipt.canonical());
        (word(&receipt, "code"), word(&receipt, "message"))
    }

    fn reading(&self, request: &str) -> Value {
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_solve_read(self.host, request.as_ptr(), request.len()) });
        let answer = self.answer();
        assert_eq!(field(&answer, "refused"), Value::Null, "{}", answer.canonical());
        field(&answer, "value")
    }

    fn list(&self, named: &str) -> Value {
        self.reading(&format!(r#"{{"read":"setup.rows","for":"{named}"}}"#))
    }

    /// Why there is no list.
    fn why(&self, named: &str) -> String {
        let value = self.list(named);
        assert_eq!(value.as_object().expect("an object").len(), 1, "{}", value.canonical());
        word(&value, "why")
    }

    /// Names the two buffers of the orbit: by their row where package 2 is joined, else as the record that it writes.
    fn hold(&self, orbit: usize) -> Vec<i64> {
        let buffers = numbers(tree(orbit), "buffers");
        self.invoke("orbit.switch", json::object([("orbit", int(orbit as i64))]));
        for (role, record, &position) in
            [("A", "solving/buffer/a", &buffers[0]), ("B", "solving/buffer/b", &buffers[1])]
        {
            let args = json::object([("role", string(role)), ("position", int(position))]);
            let receipt = self.invoke("buffer.assign", args);
            if field(&receipt, "code") == string("KN5:input.row_not_built") {
                let payload = json::object([("position", int(position))]);
                let block = String::from_utf8(named_word_block()).expect("a block is text");
                let args = [("record", string(record)), ("payload", payload), ("provenance", string(&block))];
                self.done("workspace.set", json::object(args));
            }
        }
        buffers
    }

    fn name(&self, piece: i64, destination: i64) {
        let args = json::object([("piece", int(piece)), ("destination", int(destination))]);
        self.done("target.current.set", args);
    }

    fn core(&self, word: &str) {
        let word = json::object([("text", string(word))]);
        self.done("operation.phase.edit", json::object([("phase", string("Core")), ("word", word)]));
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        // SAFETY: the handle and the shim are this run's own, and nothing uses them afterwards.
        unsafe {
            m6h_destroy(self.host);
            drop(Box::from_raw(self.shim));
        }
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn search(named: &str) -> Value {
    json::object([("for", string(named))])
}

/// Never 1 and 3: a list without the solver's press, for another place than the named one, or for an old Target after a
/// commit; and a list that sorts, marks or leaves out a way. It is the file's, in the file's order.
#[test]
fn the_list_comes_with_the_press_and_goes_with_the_place() {
    let run = Run::open("list");
    assert_eq!(run.why("target"), "name a wanted piece and its Target first");
    for wrong in [r#"{"read":"setup.rows"}"#, r#"{"read":"setup.rows","for":"best"}"#] {
        // SAFETY: a live handle and readable bytes.
        run.ok(unsafe { m6h_solve_read(run.host, wrong.as_ptr(), wrong.len()) });
        assert_eq!(word(&run.answer(), "refused/code"), "KN5:input.argument_form", "{wrong}");
    }
    let place = numbers(tree(33), "positions")[100];
    assert_eq!(run.refused("setup.search", search("target")).1, "name a wanted piece and its Target first");
    let buffers = run.hold(33);
    run.name(place, place);
    let before = run.reading(r#"{"read":"draft.phases"}"#);
    for named in ["target", "wanted"] {
        assert_eq!(run.why(named), "press the search to see the ways");
        run.done("setup.search", search(named));
        let answer = run.list(named);
        println!("{}", answer.canonical());
        assert_eq!(field(&answer, "position"), int(place));
        let row = |node: i64, way: &[i64]| {
            let fields = [("for", string(named)), ("node", int(node)), ("orbit", int(33)), ("position", int(place))];
            json::object([("row", json::object(fields)), ("letters", int(way.len() as i64)), ("word", list(way))])
        };
        let ways = filed(33, place);
        let expected: Vec<Value> = ways.iter().map(|(node, way)| row(*node, way)).collect();
        assert_eq!(field(&answer, "count"), int(expected.len() as i64));
        assert_eq!(field(&answer, "rows"), Value::Array(expected));
        assert_eq!(field(&answer, "table/base"), int(numbers(tree(33), "positions")[0]));
        assert_eq!(field(&answer, "table/buffers"), list(&buffers));
        let deepest = |orbit| numbers(tree(orbit), "depth").into_iter().max().expect("a node");
        assert_eq!(field(&answer, "table/longest"), int((0..35).map(deepest).max().expect("an orbit")));
        assert!(!answer.canonical().contains("shortest"));
    }
    // One search is kept: the list of the other place needs its own press again.
    assert_eq!(run.why("target"), "press the search to see the ways");
    run.done("setup.search", search("target"));
    assert_eq!(run.reading(r#"{"read":"draft.phases"}"#), before, "a search writes nothing");
    run.name(place, numbers(tree(33), "positions")[7]);
    assert_eq!(run.why("target"), "you name another place or other buffers now, so press the search again");
    run.name(place, place);
    field(&run.list("target"), "rows");
    run.press("KeyJ");
    assert_eq!(run.why("target"), "the puzzle has turned since you named the Target, so name it again");
    run.press("Ctrl+KeyZ");
    field(&run.list("target"), "rows");
    run.reopen(|_| ());
    assert_eq!(run.why("target"), "press the search to see the ways", "a new opening has no search");
}

/// Never 4 and 5: the window's row fills Prepare and Cleanup around Core, and one undo of the desk brings back what
/// stood there.
#[test]
fn a_row_of_the_list_goes_around_core_in_one_step() {
    let run = Run::open("use");
    run.hold(33);
    let place = numbers(tree(33), "positions")[2397];
    run.name(place, place);
    run.done("setup.search", search("target"));
    let row = field(&run.list("target"), "rows").as_array().expect("a list").last().expect("a way").clone();
    let args = json::object([("row", field(&row, "row"))]);
    let (code, words) = run.refused("setup.row.use", args.clone());
    assert_eq!((&*code, &*words), ("KN2:input.named_object_invalid", "put your macro into Core first"));
    run.core("word[3,-4]");
    let phases = || {
        let phases = field(&run.reading(r#"{"read":"draft.phases"}"#), "phases");
        phases.as_array().expect("three").iter().map(|phase| numbers(phase, "letters")).collect::<Vec<_>>()
    };
    let before = phases();
    run.done("setup.row.use", args);
    let first = field(&run.reading(r#"{"read":"draft.phases"}"#), "phases").as_array().expect("three")[0].clone();
    let part = field(&first, "parts").as_array().expect("a list")[0].clone();
    for key in ["for", "node", "orbit", "position"] {
        assert_eq!(field(&part, &format!("way/{key}")), field(&row, &format!("row/{key}")), "the draft names the way");
    }
    let way = numbers(&row, "word");
    let undone: Vec<i64> = way.iter().rev().map(|letter| -letter).collect();
    assert_eq!(phases(), [undone.clone(), vec![3, -4], way]);
    run.press("Ctrl+Alt+KeyZ");
    assert_eq!(phases(), before);
    let word = json::object([("text", string("word[5,-8]"))]);
    run.done("operation.phase.edit", json::object([("phase", string("Prepare")), ("word", word)]));
    let draft = json::object([("draft", json::object([("record", string("solving/draft"))]))]);
    run.done("operation.cleanup.from_prepare", draft);
    assert_eq!(phases(), [vec![5, -8], vec![3, -4], vec![8, -5]]);
}

/// Never: a search of one solve gives a list in another one, or in the same one when it is opened again. Each solve here
/// names the same place and the same buffers, so nothing but the switch takes the list away.
#[test]
fn a_switch_of_the_solve_ends_the_last_search() {
    let run = Run::bare("switch");
    let place = numbers(tree(33), "positions")[100];
    let other = run.root.join("other");
    let switch = |row: &str, folder: &Path, more: (&str, Value)| {
        let args = [("session", string(&path(folder.to_path_buf()))), ("menu", string(&Run::menu())), more];
        let request = json::object([("row", string(row)), ("args", json::object(args))]).canonical();
        // SAFETY: a live handle and readable bytes.
        run.ok(unsafe { m6h_lifecycle(run.host, request.as_ptr(), request.len()) });
        run.settle();
    };
    let pressed = || {
        run.done("setup.search", search("target"));
        field(&run.list("target"), "rows");
    };
    switch("session.new", &run.session, ("confirm", Value::Bool(true)));
    run.hold(33);
    run.name(place, place);
    pressed();
    switch("session.new", &other, ("confirm", Value::Bool(true)));
    assert_eq!(run.why("target"), "name a wanted piece and its Target first");
    run.hold(33);
    run.name(place, place);
    assert_eq!(run.why("target"), "press the search to see the ways", "a new solve");
    pressed();
    switch("session.resume", &run.session, ("puzzle", string("jumble-off")));
    assert_eq!(run.why("target"), "press the search to see the ways", "the first solve again");
    pressed();
}

/// Never: a press that goes past the host, or that brings its own place, counts as a search whose list nobody shows.
#[test]
fn a_press_past_the_host_is_refused_in_words() {
    let run = Run::open("past");
    run.hold(33);
    let place = numbers(tree(33), "positions")[100];
    run.name(place, place);
    let own = json::object([("named", string("target")), ("position", int(place))]);
    let (code, words) = run.refused("setup.search", json::object([("for", own)]));
    assert_eq!((&*code, &*words), ("KN5:input.argument_form", "the ways are for the Target or for the wanted piece"));
    run.reopen(|turns| {
        let receipt = turns.invoke("setup.search", search("target")).expect("a receipt").to_json();
        let words = "press the search in the window: only it can show the list";
        assert!(receipt.canonical().contains(words), "{}", receipt.canonical());
    });
    assert_eq!(run.why("target"), "press the search to see the ways");
}

/// Never 8: a frame waits for the table or for a search. The largest list of the largest orbit, 60 ways, measured; a
/// release build says what the frame pays: `cargo test --release ... --test setups -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement"]
fn the_time_of_the_largest_list() {
    let run = Run::open("time");
    for (orbit, name) in [(33, "O33"), (0, "O00"), (34, "O34")] {
        run.hold(orbit);
        let at = numbers(tree(orbit), "positions");
        let mut counts = std::collections::BTreeMap::new();
        at.iter().for_each(|position| *counts.entry(*position).or_insert(0) += 1);
        let (&place, &most) = counts.iter().max_by_key(|(_, count)| **count).expect("a position");
        run.name(place, place);
        let time = |act: &dyn Fn()| {
            let mut times: Vec<f64> = (0..200)
                .map(|_| {
                    let start = Instant::now();
                    act();
                    start.elapsed().as_secs_f64() * 1000.0
                })
                .collect();
            times.sort_by(f64::total_cmp);
            (times[100], times[197], times[199])
        };
        let (row, args) = ("setup.search", search("target").canonical());
        let press = time(&|| {
            let mut job = 0;
            // SAFETY: a live handle, readable bytes and a writable job.
            run.ok(unsafe { m6h_invoke(run.host, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) });
        });
        let request = r#"{"read":"setup.rows","for":"target"}"#;
        // SAFETY: a live handle and readable bytes.
        let reading = time(&|| run.ok(unsafe { m6h_solve_read(run.host, request.as_ptr(), request.len()) }));
        let bytes = run.list("target").canonical().len();
        println!(
            "{name}: {most} ways, {bytes} bytes; ms (median, 99%, most): press {press:.3?}, reading {reading:.3?}"
        );
    }
}
