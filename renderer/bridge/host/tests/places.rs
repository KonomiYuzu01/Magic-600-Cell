//! ADR-D01.68, revision 7 (the ADR round, P6-H, draft): where a macro can lie, over the C interface. Each test is one case
//! that must never happen. The kernel says what the turns of a copy do, so no test takes the answer's own word for it.
//! Source evidence, headless.
#[path = "../../tests/common/mod.rs"]
mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use std::{fs, ptr};

use c600_jumble::model::NP;
use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;
use c600_render::FakeCore;
use c600_shell_host::lifecycle::m6h_lifecycle;
use c600_shell_host::preview::m6h_preview_bind;
use c600_shell_host::readings::m6h_solve_read;
use c600_shell_host::*;
use common::{functions, previews, support::SIZE, Shim};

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
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("places-{name}-{}", std::process::id()));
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

    /// The folder of the solve is another after this.
    fn close(&self) {
        let mut pass = 0;
        // SAFETY: a live handle and a writable answer.
        self.ok(unsafe { m6h_close_session(self.0, 0, &mut pass) });
        assert_eq!(pass, 1);
    }

    fn status(&self) -> Value {
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_lifecycle(self.0, b"{}".as_ptr(), 2) });
        self.answer()
    }

    /// Presses `row`, which must become one action.
    #[track_caller]
    fn done(&self, row: &str, args: Value) -> Value {
        let (args, mut job) = (args.canonical(), 0);
        // SAFETY: a live handle, readable bytes and a writable job.
        self.ok(unsafe { m6h_invoke(self.0, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) });
        let receipt = self.answer();
        let status = at(&receipt, "status/name").as_str().unwrap();
        assert!(["completed", "committed"].contains(&status), "{row}: {receipt:?}");
        receipt
    }

    fn pressed(&self, row: &str, args: &str) {
        self.done(row, json::parse(args.as_bytes()).unwrap());
    }

    /// Saves `letters` as the macro `name`.
    fn save(&self, name: &str, letters: &[i64]) {
        let word = json::object([("recipe", recipe(letters))]);
        self.done("macro.save", json::object([("confirm", Value::Bool(true)), ("name", text(name)), ("word", word)]));
    }

    /// A whole answer of a reading.
    fn answered(&self, request: &Value) -> Value {
        let request = request.canonical();
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_solve_read(self.0, request.as_ptr(), request.len()) });
        self.answer()
    }

    #[track_caller]
    fn read(&self, request: &Value) -> Value {
        let answer = self.answered(request);
        assert_eq!(at(&answer, "refused"), &Value::Null, "{}", request.canonical());
        let value = at(&answer, "value").clone();
        if waits(&value) {
            assert!([PLACES, PLACED].contains(&value.canonical().as_str()), "{value:?} while it is worked out");
        }
        value
    }

    /// The answer, once it is worked out.
    #[track_caller]
    fn settled(&self, request: &Value) -> Value {
        let start = Instant::now();
        loop {
            let value = self.read(request);
            if !waits(&value) {
                return value;
            }
            assert!(start.elapsed() < Duration::from_secs(120), "{} never came", request.canonical());
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// The letters of a copy, in parts of `limit`.
    fn copied(&self, of: &Value, rotation: i64, limit: i64) -> Vec<i64> {
        let (mut letters, mut after) = (Vec::new(), Some(0));
        while let Some(from) = after {
            assert_eq!(from as usize, letters.len());
            let part = self.settled(&part(of, rotation, limit, from));
            assert_eq!(at(&part, "notice"), &Value::Null);
            letters.extend(listed(at(&part, "letters")));
            after = at(&part, "next").as_i64();
            assert!(after.is_none_or(|next| next == from + limit));
        }
        letters
    }

    /// What the turns of a macro are refused for comes once the thread has read them.
    #[track_caller]
    fn refused(&self, request: &Value, code: &str) {
        let start = Instant::now();
        let answer = loop {
            let answer = self.answered(request);
            if at(&answer, "value").get("pending") != Some(&Value::Bool(true)) {
                break answer;
            }
            assert!(start.elapsed() < Duration::from_secs(120), "{} never came", request.canonical());
            std::thread::sleep(Duration::from_millis(1));
        };
        assert_eq!(at(&answer, "value"), &Value::Null, "{}", request.canonical());
        assert_eq!(at(&answer, "refused/code"), &text(code), "{}", request.canonical());
        let message = at(&answer, "refused/message").as_str().unwrap();
        assert!(message.len() > 20 && !message.contains("  "), "{message}");
    }
}

/// The two answers while the thread works.
const PLACES: &str = r#"{"next":null,"pending":true,"places":[]}"#;
const PLACED: &str =
    r#"{"effect":null,"letters":null,"next":null,"notice":null,"pending":true,"source":null,"turns":null}"#;

fn waits(value: &Value) -> bool {
    at(value, "pending") == &Value::Bool(true)
}

/// `letters` in steps as long as the kernel takes them.
fn recipe(letters: &[i64]) -> Value {
    let step = |letters: &[i64]| json::object([("kind", text("word")), ("moves", numbers(letters))]);
    Value::Array(letters.chunks(100_000).map(step).collect())
}

fn numbers(of: &[i64]) -> Value {
    Value::Array(of.iter().copied().map(Value::Int).collect())
}

fn listed(value: &Value) -> Vec<i64> {
    value.as_array().unwrap().iter().map(|number| number.as_i64().unwrap()).collect()
}

fn macro_(name: &str, version: i64) -> Value {
    json::object([("record", text(&format!("macro/{name}"))), ("version", Value::Int(version))])
}

fn places(of: Value, position: i64, limit: i64, after: Option<i64>) -> Value {
    json::object([
        ("read", text("macro.places")),
        ("macro", of),
        ("at", json::object([("position", Value::Int(position))])),
        ("limit", Value::Int(limit)),
        ("after", after.map_or(Value::Null, Value::Int)),
    ])
}

fn placed(of: Value, rotation: i64) -> Value {
    json::object([("read", text("macro.placed")), ("macro", of), ("rotation", Value::Int(rotation))])
}

/// Some of the turns of a copy.
fn part(of: &Value, rotation: i64, limit: i64, after: i64) -> Value {
    let Value::Object(mut fields) = placed(of.clone(), rotation) else { panic!("a request is an object") };
    fields.extend([("limit".to_owned(), Value::Int(limit)), ("after".to_owned(), Value::Int(after))]);
    Value::Object(fields)
}

fn rows(page: &Value) -> Vec<Value> {
    at(page, "places").as_array().unwrap().to_vec()
}

fn rotations(page: &Value) -> Vec<i64> {
    rows(page).iter().map(|row| at(row, "rotation").as_i64().unwrap()).collect()
}

fn model() -> &'static (Kernel, Context) {
    static MODEL: OnceLock<(Kernel, Context)> = OnceLock::new();
    MODEL.get_or_init(|| {
        let assets = repo().join("assets");
        (Kernel::load(&assets).unwrap(), Context::load(&assets).unwrap())
    })
}

/// Where `letters` take each piece that they move, and what they move in each orbit.
fn does(letters: &[i64]) -> (BTreeMap<i64, i64>, Value) {
    let (kernel, exact) = model();
    let effect = kernel.effect(&kernel.recipe(&recipe(letters)).expect("legal turns")).unwrap();
    let piece = |slot: &i32| i64::from(exact.model.slot_piece[*slot as usize]);
    let moved = effect.source().iter().zip(effect.destination()).map(|(from, to)| (piece(from), piece(to))).collect();
    let row = |row: &c600_kernel::SupportRow| numbers(&[row.orbit.into(), row.pieces as i64, row.stickers as i64]);
    (moved, Value::Array(effect.support.iter().map(row).collect()))
}

/// The same moves carried by `rotation`.
fn carried(moved: &BTreeMap<i64, i64>, rotation: u16) -> BTreeMap<i64, i64> {
    let exact = &model().1;
    let tables = c600_jumble::levels::tables(exact).unwrap();
    let image = |piece: i64| i64::from(tables.image(exact, piece as usize, rotation));
    moved.iter().map(|(&from, &to)| (image(from), image(to))).collect()
}

/// The word of a star of `orbit`: of its first hundred, the shortest one.
fn star(orbit: i64) -> Vec<i64> {
    let kernel = &model().0;
    let star = |node: i64| {
        let step =
            [("kind", text("star")), ("orbit", Value::Int(orbit)), ("node", Value::Int(node)), ("sign", Value::Int(1))];
        let recipe = kernel.recipe(&Value::Array(vec![json::object(step)])).ok()?;
        Some(kernel.letters(&recipe).ok()?.into_iter().map(i64::from).collect::<Vec<i64>>())
    };
    (0..100).filter_map(star).min_by_key(Vec::len).unwrap()
}

/// Every file of a folder with what it holds.
fn contents(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut held = BTreeMap::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            held.extend(contents(&path));
        } else {
            held.insert(path.clone(), fs::read(path).unwrap_or_default());
        }
    }
    held
}

/// Never: a place is told with moves, a length or a role that its copy does not have, the places are in another order than
/// that of the rotations, or a field says more of a place than that. Every copy of a star of O33 through buffer A, by the
/// kernel's word for the letters that `macro.placed` gives.
#[test]
fn a_place_says_what_its_copy_moves_and_which_roles_it_holds() {
    let folder = Temp::new("roles");
    let run = Run::new();
    run.open("session.new", &folder.0.join("solve"));
    let word = star(33);
    run.save("star", &word);
    let asked = places(macro_("star", 1), 115, 200, None);
    let page = run.settled(&asked);
    assert_eq!(at(&page, "next"), &Value::Null);
    let unnamed = rows(&page);
    assert!(!unnamed.is_empty() && rotations(&page).is_sorted_by(|a, b| a < b));
    assert!(unnamed.iter().all(|row| at(row, "holds") == &Value::Array(Vec::new())), "a role that nobody named");

    // The solver names the three positions of the first place, one of them the Target, and other places have fewer.
    let at_place = |row: &Value| -> Vec<Vec<i64>> { at(row, "moves").as_array().unwrap().iter().map(listed).collect() };
    let others: Vec<i64> = at_place(&unnamed[0]).iter().map(|pair| pair[0]).filter(|&from| from != 115).collect();
    let [target, b] = others[..] else { panic!("a cycle of three: {others:?}") };
    run.pressed("orbit.switch", r#"{"orbit":33}"#);
    run.pressed("buffer.assign", r#"{"role":"A","position":115}"#);
    run.pressed("buffer.assign", &format!(r#"{{"role":"B","position":{b}}}"#));
    run.pressed("target.current.set", &format!(r#"{{"piece":{b},"destination":{target}}}"#));
    let page = run.read(&asked);
    assert!(!waits(&page), "the roles are read each time, and the places are known");
    let roles = [("target", target), ("buffer_a", 115), ("buffer_b", b)];
    let mut held = BTreeSet::new();
    for (row, before) in rows(&page).iter().zip(&unnamed) {
        let fields: Vec<&str> = row.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(fields, ["holds", "moves", "rotation", "turns"]);
        assert_eq!(
            ["moves", "rotation", "turns"].map(|key| at(row, key)),
            ["moves", "rotation", "turns"].map(|key| at(before, key))
        );
        let copy = run.settled(&placed(macro_("star", 1), at(row, "rotation").as_i64().unwrap()));
        let letters = listed(at(&copy, "letters"));
        let (moved, support) = does(&letters);
        let pairs: Vec<Vec<i64>> = moved.iter().map(|(&from, &to)| vec![from, to]).collect();
        assert_eq!(at_place(row), pairs, "a star moves pieces of one orbit alone");
        let holds: Vec<Value> =
            roles.iter().filter(|(_, at)| moved.contains_key(at)).map(|(role, _)| text(role)).collect();
        assert_eq!(at(row, "holds"), &Value::Array(holds.clone()));
        held.insert(holds.len());
        assert_eq!([at(row, "turns"), at(&copy, "turns")], [&Value::Int(letters.len() as i64); 2]);
        assert_eq!(at(&copy, "effect"), &support);
    }
    assert!(held.contains(&3) && held.len() > 1, "places that hold all of the roles and places that do not: {held:?}");
    run.close();
}

/// Never: a page leaves a place out, gives one twice, or is longer than it was asked for or than a page may be; and a
/// list of moves that is cut does not say so. A word of 14 turns that moves most of the puzzle.
#[test]
fn the_places_come_in_pages() {
    let folder = Temp::new("pages");
    let run = Run::new();
    run.open("session.new", &folder.0.join("solve"));
    run.save("star", &star(33));
    run.save("wide", &[1, 500, -900, 44, 1111, 7, 300, -301, 620, 88, -89, 1000, 13, 2]);
    let whole = rotations(&run.settled(&places(macro_("star", 1), 115, 200, None)));
    let (mut read, mut after) = (Vec::new(), None);
    loop {
        let page = run.read(&places(macro_("star", 1), 115, 2, after));
        assert!(!waits(&page), "a further page is there at once");
        read.extend(rotations(&page));
        assert!(rows(&page).len() == 2 || at(&page, "next") == &Value::Null);
        after = at(&page, "next").as_i64();
        assert!(after.is_none() || after == read.last().copied());
        if after.is_none() {
            break;
        }
    }
    assert_eq!(read, whole);
    let beyond = run.read(&places(macro_("star", 1), 115, 2, Some(7199)));
    assert_eq!(beyond.canonical(), r#"{"next":null,"pending":false,"places":[]}"#);

    let position = *does(&[1]).0.keys().last().unwrap();
    let (mut read, mut after, mut pages, mut cut) = (Vec::new(), None, 0, 0);
    loop {
        let page = run.settled(&places(macro_("wide", 1), position, 200, after));
        assert!(page.canonical().len() < 32 << 10 && !rows(&page).is_empty());
        for row in rows(&page) {
            let count = at(&row, "moves").as_array().unwrap().len();
            assert!(row.get("more").is_none_or(|more| *more == Value::Bool(true) && count == 200));
            cut += usize::from(row.get("more").is_some());
        }
        read.extend(rotations(&page));
        pages += 1;
        after = at(&page, "next").as_i64();
        if after.is_none() {
            break;
        }
    }
    assert!(pages > 2 && read.is_sorted_by(|a, b| a < b), "{pages} pages");
    println!("{} places on {pages} pages, {cut} with a list that is cut", read.len());
    run.close();
}

/// Never: an answer for the turns that the macro had before. After each change the old version is refused, and the new
/// one is answered with its own turns, also when it is the old word again.
#[test]
fn an_old_version_is_refused_and_never_answers_for_the_new_one() {
    let folder = Temp::new("versions");
    let run = Run::new();
    run.open("session.new", &folder.0.join("solve"));
    let stale = "KN5:stale.revision_changed";
    let words = [vec![3, -88], vec![5, 7, 9], vec![3, -88]];
    for (word, version) in words.iter().zip(1..) {
        run.save("one", word);
        for other in [version - 1, version + 1].into_iter().filter(|&other| other > 0) {
            run.refused(&placed(macro_("one", other), 0), stale);
            run.refused(&places(macro_("one", other), 115, 5, None), stale);
        }
        let copy = run.settled(&placed(macro_("one", version), 0));
        assert_eq!(listed(at(&copy, "letters")), *word, "version {version}");
        let (moved, _) = does(word);
        let position = *moved.keys().next().unwrap();
        let page = run.settled(&places(macro_("one", version), position, 200, None));
        let first = &rows(&page)[0];
        assert_eq!(at(first, "rotation"), &Value::Int(0), "the macro lies where it is");
        assert_eq!(at(first, "turns"), &Value::Int(word.len() as i64));
        let pair = |pair: &Value| listed(pair);
        let pairs: Vec<Vec<i64>> = at(first, "moves").as_array().unwrap().iter().map(pair).collect();
        assert!(pairs.iter().all(|pair| moved.get(&pair[0]) == Some(&pair[1])), "version {version}");
    }
    run.close();
}

/// Never: a question that cannot be answered gets a list, or a refusal without a plain sentence.
#[test]
fn what_has_no_place_is_refused_in_a_plain_sentence() {
    let folder = Temp::new("refused");
    let run = Run::new();
    run.open("session.new", &folder.0.join("solve"));
    run.save("one", &[3, -88]);
    let one = || macro_("one", 1);
    let (form, named) = ("KN5:input.argument_form", "KN2:input.named_object_invalid");
    let menu = json::parse(br#"{"confirm":true,"name":"menu","word":{"menu":[[17,12]]}}"#).unwrap();
    run.done("macro.save", menu);
    run.refused(&places(macro_("none", 1), 115, 5, None), named);
    run.refused(&placed(macro_("menu", 1), 5), named);
    run.refused(&places(macro_("menu", 1), 115, 5, None), named);
    for position in [NP as i64, -1, i64::MAX] {
        run.refused(&places(one(), position, 5, None), named);
    }
    for rotation in [7200, -1, 65_536 + 5] {
        run.refused(&placed(one(), rotation), named);
    }
    for wrong in [places(one(), 115, 0, None), places(one(), 115, 201, None), places(one(), 115, 5, Some(7200))] {
        run.refused(&wrong, form);
    }
    for wrong in [
        r#"{"read":"macro.places","macro":{"record":"macro/one","version":1},"at":{"position":115},"limit":5}"#,
        r#"{"read":"macro.places","macro":{"record":"macro/one","version":1},"at":115,"limit":5,"after":null}"#,
        r#"{"read":"macro.places","macro":"macro/one","at":{"position":115},"limit":5,"after":null}"#,
        r#"{"read":"macro.placed","macro":{"record":"macro/one","version":1}}"#,
        r#"{"read":"macro.placed","macro":{"record":"macro/one","version":1},"rotation":"5"}"#,
        r#"{"read":"macro.placed","macro":{"record":"solving/draft","version":1},"rotation":5}"#,
    ] {
        run.refused(&json::parse(wrong.as_bytes()).unwrap(), form);
    }
    // A centre is a position of the puzzle, and no macro moves it.
    let centre = (0..NP).find(|&piece| model().1.model.orbit_id[piece] == -1).unwrap() as i64;
    assert_eq!(rows(&run.settled(&places(one(), centre, 5, None))), []);
    // A macro whose turns undo each other moves nothing anywhere, and its copy is still a word.
    run.save("nothing", &[7, -7]);
    assert_eq!(rows(&run.settled(&places(macro_("nothing", 1), 115, 5, None))), []);
    let copy = run.settled(&placed(macro_("nothing", 1), 5));
    assert_eq!((at(&copy, "turns"), at(&copy, "effect")), (&Value::Int(2), &Value::Array(Vec::new())));

    // With Jumble on, also for what is known already.
    let known = [places(one(), centre, 5, None), placed(one(), 5)];
    known.iter().for_each(|request| drop(run.settled(request)));
    let revision = at(&run.answered(&json::object([("read", text("solve.roles"))])), "revision").clone();
    run.done("jumble.on", json::object([("revision", revision)]));
    for request in &known {
        run.refused(request, "KN5:input.retained_tool_needs_jumble_off");
    }
    run.close();
}

/// Never: a reading waits for the thread, the answer to one question is given to another, or a question is lost because
/// others came. Many are asked while the first, of the longest word, is worked out.
#[test]
fn a_second_question_waits_for_nobody() {
    let folder = Temp::new("beside");
    let run = Run::new();
    run.open("session.new", &folder.0.join("solve"));
    let (long, short) = (star(34).repeat(3), vec![3, -88]);
    run.save("long", &long);
    run.save("short", &short);
    let first = placed(macro_("long", 1), 512);
    assert!(waits(&run.read(&first)));
    let positions: Vec<i64> = does(&short).0.keys().copied().step_by(97).take(20).collect();
    let page = |position: i64| places(macro_("short", 1), position, 200, None);
    let start = Instant::now();
    for &position in &positions {
        assert!(waits(&run.read(&page(position))), "a question is never answered in the frame that asks it first");
    }
    println!("{} questions beside a word of {} turns: {:?}", positions.len(), long.len(), start.elapsed());
    for &position in &positions {
        let read = rows(&run.settled(&page(position)));
        assert!(!read.is_empty());
        let through = |row: &Value| at(row, "moves").as_array().unwrap().iter().any(|pair| listed(pair)[0] == position);
        assert!(read.iter().all(through), "the places through another position than {position}");
    }
    run.settled(&first);
    let copied = run.copied(&macro_("long", 1), 512, 8_000);
    assert_eq!(does(&copied).0, carried(&does(&long).0, 512));
    run.close();
}

/// Never: a copy that is too long for one answer is cut without saying so, or its parts together are other turns than the
/// copy's.
#[test]
fn a_long_copy_comes_in_parts() {
    let folder = Temp::new("parts");
    let run = Run::new();
    run.open("session.new", &folder.0.join("solve"));
    for (name, word, limit) in [("long", star(34), 8_000), ("short", vec![3, -88, 17], 2)] {
        run.save(name, &word);
        let of = macro_(name, 1);
        let whole = run.settled(&placed(of.clone(), 512));
        let letters = run.copied(&of, 512, limit);
        assert_eq!(does(&letters).0, carried(&does(&word).0, 512));
        assert_eq!(at(&whole, "effect"), &does(&letters).1);
        assert_eq!(at(&whole, "turns"), &Value::Int(letters.len() as i64));
        assert_eq!(at(&whole, "next"), &Value::Null);
        if name == "short" {
            assert_eq!((listed(at(&whole, "letters")), at(&whole, "notice")), (letters, &Value::Null));
            continue;
        }
        assert!(letters.len() > 8_000);
        assert_eq!([at(&whole, "letters"), at(&whole, "source")], [&Value::Null; 2]);
        assert!(at(&whole, "notice").as_str().unwrap().contains(&letters.len().to_string()));
        for (limit, after) in [(0, 0), (8_001, 0), (5, -1), (5, letters.len() as i64), (5, i64::MAX)] {
            run.refused(&part(&of, 512, limit, after), "KN5:input.argument_form");
        }
    }
    run.close();
}

/// Never: a reading changes the solve. The revision, the histories and every file of the solve's folder are as before.
#[test]
fn a_reading_changes_nothing() {
    let folder = Temp::new("still");
    let run = Run::new();
    let solve = folder.0.join("solve");
    run.open("session.new", &solve);
    run.save("one", &[3, -88]);
    let (status, files) = (run.status(), contents(&solve));
    let before = run.answered(&json::object([("read", text("solve.roles"))]));
    let position = *does(&[3, -88]).0.keys().next().unwrap();
    run.settled(&places(macro_("one", 1), position, 200, None));
    for rotation in [0, 1, 512, 7199] {
        run.settled(&placed(macro_("one", 1), rotation));
    }
    assert_eq!(run.answered(&json::object([("read", text("solve.roles"))])), before);
    assert_eq!(run.status(), status);
    assert!(contents(&solve) == files, "a reading wrote a file");
    run.close();
}

/// Never: the program of a copy proposes other turns than the copy's, or is one that the language refuses.
#[test]
fn the_source_of_a_copy_is_a_program_that_proposes_it() {
    let folder = Temp::new("source");
    let run = Run::new();
    run.open("session.new", &folder.0.join("solve"));
    run.save("one", &[3, -88, 17]);
    for rotation in [0, 512] {
        let copy = run.settled(&placed(macro_("one", 1), rotation));
        let source = at(&copy, "source").as_str().unwrap();
        let letters: Vec<String> = listed(at(&copy, "letters")).iter().map(i64::to_string).collect();
        assert!(
            source.contains(&format!("propose(word[{}], target(\"operation.preview\"))", letters.join(", "))),
            "{source}"
        );
        let named = format!("# The copy of `macro/one`, version 1, under the rotation {rotation} of the puzzle.\n");
        assert!(source.contains(&named) && !source.contains("recording"), "{source}");
        let program = c600_syntax::lower(&[c600_syntax::parse(source.as_bytes())]).expect("it reads").program;
        assert!(c600_check::check(&program).expect("it is judged").is_admitted(), "{source}");
    }
    run.close();
}

/// The times that the package reports: `cargo test --release -p c600-shell-host --test places -- --ignored --nocapture`.
/// The middle and the longest call of the frame thread, each without the copy of its answer: the one that asks first, the
/// ones after it while the thread works and the one that has the answer; and the time from the first call to the answer.
#[test]
#[ignore = "a measurement, for a release build"]
fn measured() {
    let folder = Temp::new("measured");
    let run = Run::new();
    run.open("session.new", &folder.0.join("solve"));
    run.pressed("orbit.switch", r#"{"orbit":33}"#);
    run.pressed("buffer.assign", r#"{"role":"A","position":115}"#);
    run.pressed("buffer.assign", r#"{"role":"B","position":237}"#);
    let nested = vec![404, -88, 1, 4, -1, -4, 7, 4, 1, -4, -1, -7, 88, -404];
    let wide = vec![1, 500, -900, 44, 1111, 7, 300, -301, 620, 88, -89, 1000, 13, 2];
    let [star, half, long] = [1, 8, 11].map(|times| star(34).repeat(times));
    for (name, word) in [("nested", nested), ("wide", wide), ("star", star), ("half", half), ("long", long)] {
        run.save(name, &word);
        let positions: Vec<i64> = does(&word).0.keys().copied().collect();
        println!("{name}: {} turns, {} pieces", word.len(), positions.len());
        let questions = |at: i64| {
            let position = positions[at as usize * 7 % positions.len()];
            [places(macro_(name, 1), position, 200, None), part(&macro_(name, 1), 1 + at * 331, 8_000, 0)]
        };
        for (reading, kind) in [("macro.places", 0), ("macro.placed", 1)] {
            let [mut first, mut waiting, mut last, mut whole] = [const { Vec::new() }; 4];
            for at in 0..if word.len() > 20_000 { 7 } else { 21 } {
                let request = &questions(at)[kind].canonical();
                let start = Instant::now();
                let mut times = &mut first;
                loop {
                    let call = Instant::now();
                    // SAFETY: a live handle and readable bytes.
                    run.ok(unsafe { m6h_solve_read(run.0, request.as_ptr(), request.len()) });
                    let took = call.elapsed();
                    if !waits(self::at(&run.answer(), "value")) {
                        last.push(took);
                        whole.push(start.elapsed());
                        break;
                    }
                    times.push(took);
                    times = &mut waiting;
                    std::thread::sleep(Duration::from_micros(200));
                }
            }
            let told = |times: &mut Vec<Duration>| {
                times.sort_unstable();
                (times[times.len() / 2], *times.last().unwrap())
            };
            println!("  {reading}: asked {:?}, pending {:?}", told(&mut first), told(&mut waiting));
            println!("    answer {:?}, from the question to the answer {:?}", told(&mut last), told(&mut whole));
        }
    }
    run.close();
}
