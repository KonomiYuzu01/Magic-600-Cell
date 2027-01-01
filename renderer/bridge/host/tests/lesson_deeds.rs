//! The check of a level in its practice copy, and the marks that last (W9, `docs/progress/1.0/wiring-2/W9.md`): what must
//! never happen.
//!
//! 1. A level is passed without its deed: by a wrong value, by half of the deed, by a deed of another copy or by words
//!    alone.
//! 2. A deed that was done is not seen, or is taken back by an undo.
//! 3. A check says what would be right, or changes the copy, its journal or the solve.
//! 4. A mark is kept for a level that was not passed, is lost at the end of the program, or lies in a solve.

#[path = "../../tests/common/mod.rs"]
mod common;
#[allow(dead_code)]
#[path = "stage3/stand.rs"]
mod stand;
/// What the stand asks for a row of a research session, once it is joined with the stage 3 player's. No level has one.
#[allow(dead_code)]
mod research {
    use super::{Broken, Stand, Value};

    pub fn is_research(_row: &str) -> bool {
        false
    }

    impl Stand {
        pub fn research_send(&self, row: &str, _args: &Value) -> Result<(Value, u64), Broken> {
            unreachable!("{row} is no row of a level")
        }

        pub fn research_ended(&self, _row: &str, _answer: &Value) -> Option<Value> {
            None
        }
    }
}

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use c600_kernel::json::{self, Value};
use c600_kernel::{Derivation, Kernel, ProtectedSet, Snapshot};
use c600_names::{turns, Names, Object};
use c600_shell_host::lessons::m6h_lesson;
use c600_shell_host::lessons::table::lessons;
use c600_shell_host::overlay::{m6h_overlay_commit, m6h_overlay_lay, m6h_overlay_open, m6h_overlay_preview};
use c600_shell_host::{M6H_E_INVALID_ARGUMENT, M6H_E_SESSION};
use stand::{at, checkout, path, text, word, Broken, Stand};

#[allow(dead_code)]
#[path = "../../../../rust/c600-overlay/tests/common/mod.rs"]
mod sample;
use sample::PRODUCT;

fn kernel() -> &'static Arc<Kernel> {
    static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    KERNEL.get_or_init(|| Arc::new(Kernel::load(&checkout().join("assets")).unwrap()))
}

fn folder(name: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let name = format!("lesson-{name}-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// The starts, made once by the maker.
fn starts() -> &'static Path {
    static MADE: OnceLock<PathBuf> = OnceLock::new();
    MADE.get_or_init(|| {
        let out = folder("starts").join("practice");
        let maker = Command::new(env!("CARGO_BIN_EXE_c600-k2-lessons"))
            .args([Path::new("--assets"), &checkout().join("assets"), Path::new("--out"), &out])
            .output()
            .unwrap();
        assert!(maker.status.success(), "{}", String::from_utf8_lossy(&maker.stderr));
        out
    })
}

fn ints(numbers: &[i64]) -> Value {
    Value::Array(numbers.iter().map(|&n| Value::Int(n)).collect())
}

fn letters(moves: &[i64]) -> Value {
    let step = json::object([("kind", text("word")), ("moves", ints(moves))]);
    json::object([("recipe", Value::Array(if moves.is_empty() { vec![] } else { vec![step] }))])
}

fn draft() -> Value {
    json::object([("draft", json::object([("record", text("solving/draft"))]))])
}

fn back(word: &[i64]) -> Vec<i64> {
    word.iter().rev().map(|letter| -letter).collect()
}

fn turned(state: &Snapshot, word: &[i64]) -> Snapshot {
    match kernel().derive(state, &kernel().word(word).unwrap(), &ProtectedSet::none()).unwrap() {
        Derivation::Derived(made) => made.state,
        refused => panic!("{refused:?}"),
    }
}

/// The start state of `level`.
fn start(level: &str) -> Snapshot {
    let record = starts().join(&lessons().level(level).unwrap().start).join("fixture.json");
    c600_shell_host::lessons::start::read(kernel(), &record).unwrap().state
}

/// One program with the settings in `user`, a solve, and the practice copy of a level.
struct Try {
    stand: Stand,
    home: PathBuf,
    level: &'static str,
}

impl Try {
    fn new(level: &'static str) -> Try {
        let run = Try::settings(level, folder(level));
        run.stand.create(&run.home.join("solve"), false);
        run.open(level);
        run
    }

    /// Before there is a solve.
    fn settings(level: &'static str, home: PathBuf) -> Try {
        let run = Try { stand: Stand::new(), home, level };
        let user = run.home.join("user");
        let user = user.to_str().unwrap();
        // SAFETY: a live handle and readable bytes.
        run.stand.must(unsafe { m6h_overlay_open(run.stand.host, user.as_ptr(), user.len(), 0) });
        run
    }

    fn open(&self, level: &str) {
        let record = starts().join(&lessons().level(level).unwrap().start).join("fixture.json");
        let args = [
            ("session", path(&self.home.join(level))),
            ("menu", path(&stand::menu())),
            ("fixture", path(&record)),
            ("confirm", Value::Bool(true)),
        ];
        self.stand.row("session.practice", json::object(args)).unwrap();
        self.stand.settle();
    }

    fn ask(&self, request: &Value) -> Result<Value, Broken> {
        let request = request.canonical();
        // SAFETY: a live handle and readable bytes.
        self.stand.ok(unsafe { m6h_lesson(self.stand.host, request.as_ptr(), request.len()) })?;
        Ok(self.stand.answer())
    }

    fn list(&self) -> Value {
        self.ask(&json::object([("read", text("list"))])).unwrap()
    }

    /// Checks the level with `answer`; the names of the points that are not done. The check changes nothing of the copy,
    /// and the mark is there when and only when the level is passed, or was before.
    fn missing(&self, answer: Value) -> Vec<String> {
        let asked = json::object([("check", text(self.level)), ("answer", answer)]);
        let (before, marked) = (self.stand.status(), self.marked(self.level));
        let told = loop {
            let told = self.ask(&asked).unwrap();
            if told.get("pending").is_none() {
                break told;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        assert_eq!(self.stand.status(), before, "a check changes nothing");
        let points = at(&told, "points").as_array().unwrap().to_vec();
        let missing: Vec<String> =
            points.iter().filter(|p| at(p, "done") != Value::Bool(true)).map(|p| word(p, "name")).collect();
        let passed = !points.is_empty() && missing.is_empty();
        assert_eq!(at(&told, "passed"), Value::Bool(passed));
        assert_eq!(at(&told, "marks/fault"), Value::Null);
        assert_eq!(self.marked(self.level), marked || passed, "the mark is that of the check");
        missing
    }

    /// The same without an answer.
    fn undone(&self) -> Vec<String> {
        self.missing(json::object([]))
    }

    fn marked(&self, level: &str) -> bool {
        let list = self.list();
        let parts = at(&list, "parts").as_array().unwrap().to_vec();
        let levels = parts.iter().flat_map(|part| at(part, "levels").as_array().unwrap().to_vec());
        levels.into_iter().any(|row| word(&row, "level") == level && at(&row, "passed") == Value::Bool(true))
    }

    fn done(&self, row: &str, args: Value) -> Value {
        self.stand.done(row, args).unwrap_or_else(|why| panic!("{why}"))
    }

    fn refused(&self, row: &str, args: Value, code: &str) {
        let why = self.stand.done(row, args).expect_err("the lock holds");
        assert!(why.contains(code), "{why}");
    }

    fn undo(&self) {
        let hint = at(&self.stand.status(), "mechanical/undo");
        self.done("session.undo", json::object([("hint", hint), ("confirm", Value::Bool(true))]));
    }

    fn phase(&self, phase: &str, moves: &[i64]) {
        self.done("operation.phase.edit", json::object([("phase", text(phase)), ("word", letters(moves))]));
    }

    fn preview(&self) {
        self.done("operation.preview", draft());
    }

    /// Previews and commits what stands in the draft.
    fn commit(&self) {
        self.preview();
        self.stand.present();
        let preview = at(&self.stand.preview_state(), "preview");
        self.done("operation.execute", json::object([("preview", preview)]));
    }

    /// Commits `moves` as one word.
    fn turn(&self, moves: &[i64]) {
        self.phase("Prepare", moves);
        self.phase("Core", &[]);
        self.phase("Cleanup", &[]);
        self.commit();
    }

    /// Drafts one turn as a twist key does.
    fn twist(&self, phase: &str, cap: i64, item: u32) {
        let Value::Object(mut args) = of_cap(cap, item) else { unreachable!() };
        args.insert("phase".to_owned(), text(phase));
        self.done("operation.phase.append_twist", Value::Object(args));
    }

    /// The macro `name` of `moves` as it comes from a file, which the solver wrote from a macro of their own.
    fn imported(&self, name: &str, moves: &[i64]) -> Value {
        let docs = self.home.join("docs");
        std::fs::create_dir_all(&docs).unwrap();
        self.stand.open_folder(&docs).unwrap();
        let file = format!("{}/mine.c600macros", word(&self.stand.answer(), "folder"));
        let mine = self.macro_of("mine", moves);
        let export = json::object([("destination", text(&file)), ("macros", Value::Array(vec![mine]))]);
        self.done("file.macro.export", export);
        let receipt = self.done("file.macro.check", json::object([("file", text(&file))]));
        let found = at(&receipt, "value");
        let checked = [("check", at(&found, "check")), ("file", text(&file)), ("sha256", at(&found, "sha256"))];
        let import = [
            ("checked", json::object(checked)),
            ("confirm", Value::Bool(true)),
            ("rename", json::object([("mine", text(name))])),
        ];
        self.done("file.macro.import", json::object(import));
        json::object([("record", text(&format!("macro/{name}"))), ("version", Value::Int(1))])
    }

    fn macro_of(&self, name: &str, moves: &[i64]) -> Value {
        let args = [("name", text(name)), ("word", letters(moves)), ("confirm", Value::Bool(true))];
        self.done("macro.save", json::object(args));
        json::object([("record", text(&format!("macro/{name}"))), ("version", Value::Int(1))])
    }

    fn add(&self, phase: &str, reference: &Value) {
        self.done("macro.add", json::object([("macro", reference.clone()), ("phase", text(phase))]));
    }

    fn core(&self, reference: &Value) {
        self.phase("Core", &[]);
        self.add("Core", reference);
    }

    fn target(&self, place: i64) {
        let orbit = kernel().position_orbits()[place as usize];
        self.done("orbit.switch", json::object([("orbit", Value::Int(orbit.into()))]));
        let args = json::object([("piece", Value::Int(place)), ("destination", Value::Int(place))]);
        self.done("target.current.set", args);
    }

    fn lock(&self, orbits: &[i64]) {
        let args = json::object([("orbits", ints(orbits)), ("confirm", Value::Bool(true))]);
        self.done("protection.orbit.set", args);
    }

    /// Closes the layer `name` over whole orbits and single places.
    fn layer(&self, name: &str, orbits: &[i64], places: &[i64]) {
        let none = || Value::Array(Vec::new());
        let holds = [("places", ints(places)), ("pieces", none()), ("groups", none()), ("orbits", ints(orbits))];
        let args = [("name", text(name)), ("holds", json::object(holds)), ("on", Value::Bool(true))];
        self.done("protection.layer.save", json::object(args));
    }

    fn head(&self) -> String {
        word(&self.stand.status(), "revision/digest")
    }
}

const NOTHING: [&str; 0] = [];

#[test]
fn lv1_asks_where_the_piece_stands_now() {
    let run = Try::new("LV1");
    let place = |place: Value| json::object([("place", place)]);
    let stands = kernel().positions(&start("LV1"), &[1372]).unwrap()[0].position.unwrap() as i64;
    assert_ne!(stands, 1372);
    assert_eq!(run.undone(), ["place"]);
    for wrong in [Value::Int(1372), Value::Int(-1), Value::Bool(true), text("nothing"), text("@C14")] {
        assert_eq!(run.missing(place(wrong)), ["place"]);
    }
    assert_eq!(run.missing(place(Value::Int(stands))), NOTHING);
    // The answer is that of the copy now, and what was passed stays passed.
    let away = (1..=1200).find(|&turn| {
        kernel().positions(&turned(&start("LV1"), &[turn]), &[1372]).unwrap()[0].position != Some(stands as usize)
    });
    run.turn(&[away.unwrap()]);
    assert_eq!(run.missing(place(Value::Int(stands))), ["place"]);
    assert!(run.marked("LV1"));
}

#[test]
fn lv2_takes_the_turn_back_with_undo_and_with_its_opposite() {
    let run = Try::new("LV2");
    assert_eq!(run.undone(), ["undo", "opposite"]);
    run.turn(&[2]);
    assert_eq!(run.undone(), ["undo", "opposite"]);
    run.undo();
    assert_eq!(run.undone(), ["opposite"]);
    // The opposite turn by itself, or after another turn, brings nothing back.
    run.turn(&[-2]);
    run.undo();
    run.turn(&[2]);
    run.turn(&[4]);
    run.turn(&[-2]);
    assert_eq!(run.undone(), ["opposite"]);
    run.undo();
    run.undo();
    run.turn(&[-2]);
    assert_eq!(run.undone(), NOTHING);
}

/// The same with the turns as the twist keys make them: the two third-turns of the first cell.
#[test]
fn lv2_takes_the_turns_of_the_twist_keys() {
    let run = Try::new("LV2");
    run.done("twist.apply", rotation(2));
    run.undo();
    assert_eq!(run.undone(), ["opposite"]);
    run.done("twist.apply", rotation(2));
    run.done("twist.apply", rotation(5));
    assert_eq!(run.undone(), NOTHING);
}

#[test]
fn lv3_reads_the_residual_of_the_working_orbit() {
    let run = Try::new("LV3");
    let orbits: Vec<i64> = (0..18).collect();
    let answer = |count: i64, orbits: &[i64]| json::object([("count", Value::Int(count)), ("solved", ints(orbits))]);
    assert_eq!(run.missing(answer(54, &orbits)), ["orbit"]);
    run.done("orbit.switch", json::object([("orbit", Value::Int(33))]));
    assert_eq!(run.undone(), ["count", "solved"]);
    assert_eq!(run.missing(answer(53, &orbits[1..])), ["count", "solved"]);
    let more: Vec<i64> = (0..19).collect();
    let twice: Vec<i64> = orbits.iter().copied().chain([0]).collect();
    assert_eq!(run.missing(answer(54, &more)), ["solved"]);
    assert_eq!(run.missing(answer(54, &twice)), ["solved"]);
    assert_eq!(run.missing(answer(54, &orbits)), NOTHING);
}

#[test]
fn lv4_meets_the_lock_on_the_solved_orbit() {
    // Any single turn moves pieces of the orbit: each is one of these two seen from another cell.
    for turn in [1, 2] {
        let effect = kernel().effect(&kernel().word(&[turn]).unwrap()).unwrap();
        assert!(effect.support.iter().any(|row| row.orbit == 12 && row.pieces > 0));
    }
    let run = Try::new("LV4");
    let held = "KN2:protection.orbit_would_move";
    assert_eq!(run.undone(), ["lock", "deed"]);
    run.lock(&[11]);
    run.refused("twist.apply", rotation(1), held);
    run.lock(&[11, 12]);
    assert_eq!(run.undone(), ["deed"], "the turn met another lock");
    run.stand.press("KeyJ");
    assert_eq!(run.undone(), NOTHING);
    run.lock(&[]);
    assert_eq!(run.undone(), ["lock"]);
}

/// A layer that holds the orbit is a lock as good as the orbit's own.
#[test]
fn lv4_takes_a_layer_for_the_lock() {
    let run = Try::new("LV4");
    run.layer("Other", &[11], &[]);
    run.stand.press("KeyJ");
    assert_eq!(run.undone(), ["lock", "deed"]);
    run.layer("Solved", &[12], &[]);
    assert_eq!(run.undone(), ["deed"], "the turn met another lock");
    run.stand.press("KeyJ");
    assert_eq!(run.undone(), NOTHING);
    let solved = json::object([("record", text("lock/2")), ("version", Value::Int(1))]);
    let open = json::object([("layer", solved), ("on", Value::Bool(false)), ("confirm", Value::Bool(true))]);
    run.done("protection.layer.switch", open);
    assert_eq!(run.undone(), ["lock"]);
}

#[test]
fn lv5_names_the_roles_and_reads_them() {
    let run = Try::new("LV5");
    let start = start("LV5");
    let wanted_at = kernel().positions(&start, &[3415]).unwrap()[0].position.unwrap() as i64;
    let held = kernel().occupants(&start, &[3415, 66]).unwrap();
    let answer = |at: i64, held: i64| json::object([("wanted_at", Value::Int(at)), ("held", Value::Int(held))]);
    let (in_target, in_b) = (held[0].unwrap() as i64, held[1].unwrap() as i64);
    assert_eq!(run.missing(answer(wanted_at, in_b)), ["target", "buffer", "wanted_at", "held"]);
    run.target(3415);
    let assign = |role: &str| {
        let args = json::object([("role", text(role)), ("position", Value::Int(66))]);
        run.done("buffer.assign", args);
    };
    assign("A");
    assert_eq!(run.missing(answer(wanted_at, in_b)), ["buffer", "held"]);
    run.done("desk.undo", json::object([("hint", at(&run.stand.status(), "desk/undo"))]));
    assign("B");
    assert_eq!(run.missing(answer(3415, in_target)), ["wanted_at", "held"]);
    assert_eq!(run.missing(answer(wanted_at, in_b)), NOTHING);
}

#[test]
fn lv6_commits_prepare_and_its_inverse_around_nothing() {
    let run = Try::new("LV6");
    run.phase("Prepare", &[5, -8]);
    run.phase("Cleanup", &[8, -5]);
    run.preview();
    assert_eq!(run.undone(), ["deed"], "a preview is no commit");
    run.phase("Core", &[3]);
    run.commit();
    run.undo();
    run.turn(&[5, -8, 8, -5]);
    run.phase("Prepare", &[5]);
    run.phase("Core", &[]);
    run.phase("Cleanup", &[-5]);
    run.commit();
    assert_eq!(run.undone(), ["deed"]);
    let before = run.head();
    run.phase("Prepare", &[5, -8]);
    run.phase("Core", &[]);
    run.done("operation.cleanup.from_prepare", draft());
    run.commit();
    assert_eq!((run.head(), run.undone()), (before, vec![]));
}

/// The turns as the twist keys draft them. Most turns of a cell take two recorded moves, and a half-turn is its own
/// opposite.
#[test]
fn lv6_counts_the_turns_and_not_their_moves() {
    for (turns, opposite, left) in [
        ([(0, 3), (1, 4)], vec![], vec![]),
        ([(0, 3), (0, 1)], vec![], vec![]),
        // The opposite turn by turn: a half-turn again, and the other third-turn.
        ([(0, 1), (1, 2)], vec![(1, 5), (0, 1)], vec![]),
        ([(0, 1), (1, 2)], vec![(1, 5)], vec!["deed"]),
    ] {
        let run = Try::new("LV6");
        // One turn of two moves, there and back.
        run.twist("Prepare", 0, 3);
        run.done("operation.cleanup.from_prepare", draft());
        run.commit();
        assert_eq!(run.undone(), ["deed"], "one turn is not two");
        for (cap, item) in turns {
            run.twist("Prepare", cap, item);
        }
        if opposite.is_empty() {
            run.done("operation.cleanup.from_prepare", draft());
        }
        for (cap, item) in opposite {
            run.twist("Cleanup", cap, item);
        }
        run.commit();
        assert_eq!(run.undone(), left, "{turns:?}");
    }
}

#[test]
fn lv7_says_what_the_own_macro_does() {
    let run = Try::new("LV7");
    let word = [1, 2, -1, -2];
    let reached = |word: &[i64]| -> Vec<i64> {
        let effect = kernel().effect(&kernel().word(word).unwrap()).unwrap();
        effect.support.iter().map(|row| i64::from(row.orbit)).filter(|orbit| *orbit >= 0).collect()
    };
    let answer = |reference: &Value, orbits: &[i64], cycle: bool| {
        let fields = [("macro", reference.clone()), ("orbits", ints(orbits)), ("three_cycle", Value::Bool(cycle))];
        json::object(fields)
    };
    let orbits = reached(&word);
    let none = json::object([("record", text("macro/mine")), ("version", Value::Int(1))]);
    assert_eq!(run.missing(answer(&none, &orbits, false)), ["macro", "orbits", "three_cycle"]);
    let mine = run.macro_of("mine", &word);
    assert_eq!(run.missing(answer(&mine, &orbits[1..], true)), ["orbits", "three_cycle"]);
    // One that turns nothing in the end is none.
    let idle = run.macro_of("idle", &[1, 2, -2, -1]);
    assert_eq!(run.missing(answer(&idle, &[], false)), ["macro", "orbits", "three_cycle"]);
    assert_eq!(run.missing(answer(&mine, &orbits, false)), NOTHING);
}

#[test]
fn lv8_brings_the_wanted_piece_home_with_an_own_macro() {
    let run = Try::new("LV8");
    // The whole way back: it brings the piece home and everything else with it.
    let word = back(&turns_of("LV8"));
    let other = run.macro_of("other", &[1, 2, -1, -2]);
    run.target(2561);
    run.core(&other);
    run.commit();
    assert_eq!(run.undone(), ["deed"], "the macro brought nothing home");
    run.undo();
    run.turn(&word);
    assert_eq!(run.undone(), ["deed"], "the macro has no part in it");
    run.undo();
    let mine = run.macro_of("mine", &word);
    run.target(3489);
    run.phase("Prepare", &[]);
    run.core(&mine);
    run.commit();
    assert_eq!(run.undone(), ["deed"], "another Target was named");
    run.undo();
    run.target(2561);
    run.core(&mine);
    run.commit();
    assert_eq!(run.undone(), NOTHING);
}

/// The macro that does it must be the solver's own, and must stand in Core: not one from a file beside an own one that turns
/// nothing, and not one in Prepare after a commit that had it in Core.
#[test]
fn lv8_is_no_other_macro_s_deed() {
    let run = Try::new("LV8");
    let word = back(&turns_of("LV8"));
    let theirs = run.imported("theirs", &word);
    let idle = run.macro_of("idle", &[1, -1]);
    run.target(2561);
    run.core(&theirs);
    run.add("Core", &idle);
    run.commit();
    assert_eq!(run.undone(), ["macro", "deed"]);
    run.undo();
    let mine = json::object([("record", text("macro/mine")), ("version", Value::Int(1))]);
    run.target(3489);
    run.core(&mine);
    run.commit();
    run.phase("Prepare", &back(&word));
    run.commit();
    run.target(2561);
    run.add("Prepare", &mine);
    run.commit();
    assert_eq!(run.undone(), ["deed"], "Core was empty");
}

/// The deed is seen when a phase holds a kept word, and after the macro was saved anew.
#[test]
fn lv8_sees_the_macro_as_it_was_at_the_commit() {
    let run = Try::new("LV8");
    let word = back(&turns_of("LV8"));
    let mine = run.macro_of("mine", &word[1..]);
    let kept = [
        ("record", text("kept")),
        ("payload", ints(&word[..1])),
        ("provenance", text(&String::from_utf8(c600_tools::tool::named_word_block()).unwrap())),
    ];
    run.done("workspace.set", json::object(kept));
    run.target(2561);
    run.done(
        "operation.phase.edit",
        json::object([("phase", text("Prepare")), ("word", json::object([("record", text("kept"))]))]),
    );
    run.core(&mine);
    run.commit();
    run.macro_of("mine", &[1, 2, -1, -2]);
    assert_eq!(run.undone(), NOTHING);
}

/// The turns that make the start of `level`, found here only to go back: the maker has them in its own file.
fn turns_of(level: &str) -> Vec<i64> {
    let source = include_str!("../src/bin/c600-k2-lessons/turns.rs");
    let at = source.find(&format!("\"{level}\"")).expect("the maker's turns");
    let list = source[at..].split_once('[').unwrap().1.split_once(']').unwrap().0;
    list.split(',').map(|turn| turn.trim().parse().unwrap()).collect()
}

/// The arguments of `twist.apply` for the turn `item` of cap 0.
fn rotation(item: u32) -> Value {
    of_cap(0, item)
}

/// The same for the turn `item` of `cap`.
fn of_cap(cap: i64, item: u32) -> Value {
    let order = "5a0429d2946fbf58b495d8f300e24a3fa164b1d9518ce4a5c3f4ef0a40625c3c";
    let set = "fddc8532b9184bd1b413c1032b5a7a305dd9fd1f10385d87ba6ec4fd06eb958c";
    let rotation = json::object([
        ("menu", json::object([("order", text(order)), ("set", text(set))])),
        ("operation", json::object([("kind", text("menu_direct"))])),
        ("request", text(&format!("LX9B1|M|{set}|{order}|{item}\n"))),
    ]);
    json::object([("cap", Value::Int(cap)), ("rotation", rotation)])
}

fn sheet(version: i64) -> Value {
    let reference = json::object([("record", text("sheet")), ("version", Value::Int(version))]);
    json::object([("worksheet", reference)])
}

#[test]
fn lv9_uses_a_sheet_again_against_what_is_protected() {
    let run = Try::new("LV9");
    let word = [1, 2, -1, -2];
    // A place that the sheet moves and that stays still once the Core stands between a turn and its inverse.
    let moved = |word: &[i64]| {
        let effect = kernel().effect(&kernel().word(word).unwrap()).unwrap();
        let places = kernel().slot_positions();
        effect.source().iter().map(|&slot| i64::from(places[slot as usize])).collect::<std::collections::BTreeSet<_>>()
    };
    let plain = moved(&word);
    let around = |turn: i64| [&[turn][..], &word, &[-turn]].concat();
    let (turn, place) = (1..=1200)
        .find_map(|turn| plain.difference(&moved(&around(turn))).next().map(|&place| (turn, place)))
        .expect("a turn that carries the Core elsewhere");

    // The rows take a sheet from a record. What the draft's own panel does with them is the window's.
    let own = format!(
        r#"{{"worksheet":{{"phases":{{"prepare":[],"macro":{word:?},"cleanup":[]}},"reference":null,"roles":[]}}}}"#
    );
    let own = [
        ("record", text("own")),
        ("payload", json::parse(own.as_bytes()).unwrap()),
        ("provenance", text(&String::from_utf8(c600_tools::tool::named_word_block()).unwrap())),
    ];
    run.done("workspace.set", json::object(own));
    let record = |name: &str| json::object([("draft", json::object([("record", text(name))]))]);
    let save = |name: &str| {
        let Value::Object(mut save) = record("own") else { panic!() };
        save.insert("name".to_owned(), text(name));
        run.done("worksheet.save", Value::Object(save));
    };
    // One from before the first Target: the first is no second one.
    save("early");
    run.target(2561);
    let early = json::object([("record", text("early")), ("version", Value::Int(1))]);
    run.done("worksheet.load", json::object([("worksheet", early)]));
    assert_eq!(run.undone(), ["sheet", "lock", "deed"]);
    save("sheet");
    let protect = json::object([("position", Value::Int(place)), ("mode", text("exact"))]);
    run.done("protection.position.protect", protect);
    run.done("operation.preview", record("sheet"));
    // The same Target, and a refusal from before the load.
    run.done("worksheet.load", sheet(1));
    assert_eq!(run.undone(), ["sheet", "lock", "deed"]);
    run.target(3415);
    run.done("worksheet.load", sheet(2));
    assert_eq!(run.undone(), ["lock", "deed"]);
    run.done("operation.preview", record("sheet"));
    assert_eq!(run.undone(), ["deed"]);
    // Without the protection it goes through as it is or with another Prepare, and that is not the deed.
    let free = [("position", Value::Int(place)), ("mode", text("exact")), ("confirm", Value::Bool(true))];
    run.done("protection.position.release", json::object(free));
    run.phase("Prepare", &[turn]);
    run.phase("Core", &word);
    run.phase("Cleanup", &[-turn]);
    run.commit();
    run.undo();
    assert_eq!(run.undone(), ["deed"]);
    run.done("protection.position.protect", json::object([("position", Value::Int(place)), ("mode", text("exact"))]));
    run.done("worksheet.load", sheet(3));
    run.done("operation.preview", record("sheet"));
    run.phase("Prepare", &[turn]);
    run.phase("Core", &word);
    run.phase("Cleanup", &[-turn]);
    run.commit();
    assert_eq!(run.undone(), NOTHING);
}

/// Places whose pieces are not home at the start of `level`.
fn off(level: &str, count: usize) -> Vec<i64> {
    let start = start(level);
    let all: Vec<i64> = (0..c600_kernel::PIECES as i64).collect();
    let pieces = kernel().positions(&start, &all).unwrap();
    pieces.iter().filter(|piece| !piece.position_correct()).map(|piece| piece.piece as i64).take(count).collect()
}

#[test]
fn lv10_grows_a_home_block_sets_it_right_and_protects_it() {
    let run = Try::new("LV10");
    let add = |places: &[i64]| {
        run.done("block.add_home", json::object([("positions", ints(places)), ("mode", text("position"))]));
    };
    let places = off("LV10", 2);
    assert_eq!(run.undone(), ["block", "deed", "lock"]);
    add(&places[..1]);
    assert_eq!(run.undone(), ["block", "deed", "lock"]);
    add(&places[1..]);
    assert_eq!(run.undone(), ["deed", "lock"]);
    run.turn(&back(&turns_of("LV10")));
    assert_eq!(run.undone(), ["lock"]);
    run.lock(&[i64::from(kernel().position_orbits()[places[0] as usize])]);
    let protect = |place: i64| {
        let args = json::object([("position", Value::Int(place)), ("mode", text("exact"))]);
        run.done("protection.position.protect", args);
    };
    run.lock(&[]);
    protect(places[0]);
    assert_eq!(run.undone(), ["lock"], "one place alone is protected");
    protect(places[1]);
    assert_eq!(run.undone(), NOTHING);
}

/// The block is protected when each of its places is, whatever lock holds which.
#[test]
fn lv10_takes_every_lock_that_holds_a_place_of_the_block() {
    let run = Try::new("LV10");
    let places = off("LV10", 2);
    for place in &places {
        run.done("block.add_home", json::object([("positions", ints(&[*place])), ("mode", text("position"))]));
    }
    run.turn(&back(&turns_of("LV10")));
    run.layer("One", &[], &places[..1]);
    assert_eq!(run.undone(), ["lock"]);
    run.layer("Two", &[], &places[1..]);
    assert_eq!(run.undone(), NOTHING);
}

/// A block that was right from the start, and one that was named whole, are not the deed.
#[test]
fn lv10_wants_a_block_that_was_brought_right() {
    let run = Try::new("LV10");
    let start = start("LV10");
    let all: Vec<i64> = (1000..3000).collect();
    let home: Vec<i64> =
        kernel().positions(&start, &all).unwrap().iter().filter(|p| p.solved()).map(|p| p.piece as i64).collect();
    let add = |places: &[i64]| {
        run.done("block.add_home", json::object([("positions", ints(places)), ("mode", text("position"))]));
    };
    add(&home[..2]);
    assert_eq!(run.undone(), ["block", "deed", "lock"]);
    // What an undo brings back is no extension.
    let out = json::object([("position", Value::Int(home[1])), ("block", text("home"))]);
    run.done("block.remove", json::object([("requirement", out)]));
    let hint = at(&run.stand.status(), "desk/undo");
    run.done("desk.undo", json::object([("hint", hint)]));
    assert_eq!(run.undone(), ["block", "deed", "lock"]);
    add(&home[2..3]);
    assert_eq!(run.undone(), ["deed", "lock"]);
}

#[test]
fn lv11_tells_a_set_of_pieces_from_a_set_of_places() {
    let run = Try::new("LV11");
    let changed = |said: &str| json::object([("changed", text(said))]);
    let pieces: Vec<i64> = vec![2561, 3415, 432];
    let found = kernel().positions(&start("LV11"), &pieces).unwrap();
    let places: Vec<i64> = found.iter().map(|piece| piece.position.unwrap() as i64).collect();
    let save = |name: &str, kind: &str, object: &str, members: &[i64]| {
        let members = members.iter().map(|&n| json::object([("kind", text(object)), ("id", Value::Int(n))])).collect();
        let args = [("members", Value::Array(members)), ("kind", text(kind)), ("name", text(name))];
        run.done("set.save", json::object(args));
    };
    save("the pieces", "identity", "piece", &pieces);
    save("two places", "position", "position", &places[..2]);
    assert_eq!(run.missing(changed("places")), ["sets", "deed", "changed"]);
    save("the places", "position", "position", &places);
    assert_eq!(run.missing(changed("places")), ["deed", "changed"]);
    let moves = (1..=1200).find(|&turn| {
        let now = kernel().positions(&turned(&start("LV11"), &[turn]), &pieces).unwrap();
        now.iter().any(|piece| !places.contains(&(piece.position.unwrap() as i64)))
    });
    run.turn(&[moves.unwrap()]);
    assert_eq!(run.undone(), ["changed"]);
    assert_eq!(run.missing(changed("pieces")), ["changed"]);
    assert_eq!(run.missing(changed("places")), NOTHING);
}

#[test]
fn lv12_gives_a_command_an_own_key() {
    let run = Try::settings("LV12", folder("LV12"));
    run.stand.create(&run.home.join("solve"), false);
    // SAFETY: a live handle and readable bytes.
    run.stand.must(unsafe { m6h_overlay_lay(run.stand.host, PRODUCT.as_ptr(), PRODUCT.len()) });
    let write = |parts: &str| {
        let overlay = format!(r#"{{"format": "magic600-overlay", "version": 1, {parts}}}"#);
        let mut id = 0;
        // SAFETY: a live handle, readable bytes and a writable id.
        run.stand.must(unsafe { m6h_overlay_preview(run.stand.host, overlay.as_ptr(), overlay.len(), &mut id) });
        // SAFETY: a live handle.
        run.stand.must(unsafe { m6h_overlay_commit(run.stand.host, id) });
    };
    let key = r#""keymap": [{"key": "F8", "context": "global", "command": "display.frame.toggle"}]"#;
    write(key);
    run.open("LV12");
    assert_eq!(run.undone(), ["deed"], "the key was there before");
    write(r#""keymap": []"#);
    assert_eq!(run.undone(), ["deed"], "a key was taken away");
    write(r#""theme": {"scale": 1.25}"#);
    assert_eq!(run.undone(), ["deed"], "no key came with it");
    write(key);
    assert_eq!(run.undone(), NOTHING);
}

#[test]
fn lv13_sets_a_turned_piece_right_with_an_own_macro() {
    let run = Try::new("LV13");
    let groups =
        |one: &str, other: &str| json::object([("groups", json::object([("432", text(one)), ("73021", text(other))]))]);
    let word = back(&turns_of("LV13"));
    assert_eq!(run.missing(groups("D5", "A5")), ["groups", "deed"]);
    run.turn(&word);
    assert_eq!(run.missing(groups("A5", "D5")), ["deed"], "the macro has no part in it");
    run.undo();
    let mine = run.macro_of("mine", &word);
    run.phase("Prepare", &[]);
    run.core(&mine);
    run.commit();
    assert_eq!(run.missing(groups("A5", "A5")), ["groups"]);
    assert_eq!(run.missing(groups("A5", "D5")), NOTHING);
}

#[test]
fn lv14_finishes_an_orbit_that_was_not_finished() {
    let run = Try::new("LV14");
    assert_eq!(run.undone(), ["deed"], "orbits are finished already at the start");
    run.turn(&back(&turns_of("LV14")));
    assert_eq!(run.undone(), NOTHING);
}

#[test]
fn lv15_solves_the_small_puzzle_that_is_left() {
    let run = Try::new("LV15");
    let word = back(&turns_of("LV15"));
    run.turn(&word[..word.len() - 1]);
    assert_eq!(run.undone(), ["deed"]);
    run.turn(&word[word.len() - 1..]);
    assert_eq!(run.undone(), NOTHING);
}

/// Never 1, 3 and 4: no copy, the copy of another level, a level that asks for nothing, and words that are no question.
#[test]
fn only_the_open_copy_of_the_level_is_checked() {
    let home = folder("closed");
    let run = Try::settings("LV1", home.clone());
    let refused = |request: Value, code: i32| {
        let Err(Broken(said, why)) = run.ask(&request) else { panic!("{} is answered", request.canonical()) };
        assert_eq!(said, code, "{why}");
    };
    let check = |level: &str| json::object([("check", text(level)), ("answer", json::object([]))]);
    let list = run.list();
    assert_eq!((at(&list, "open"), at(&list, "marks/lasting")), (Value::Null, Value::Bool(true)));
    refused(check("LV1"), M6H_E_SESSION);
    run.stand.create(&home.join("solve"), false);
    refused(check("LV1"), M6H_E_SESSION);
    run.open("LV0");
    assert_eq!(word(&run.list(), "open"), "LV0");
    let told = run.ask(&check("LV0")).unwrap();
    assert_eq!((at(&told, "passed"), at(&told, "points")), (Value::Bool(false), Value::Array(vec![])));
    refused(check("LV1"), M6H_E_SESSION);
    refused(check("LV99"), M6H_E_INVALID_ARGUMENT);
    let more = json::object([("check", text("LV0")), ("answer", json::object([("place", Value::Int(1))]))]);
    refused(more, M6H_E_INVALID_ARGUMENT);
    refused(json::object([("read", text("answers"))]), M6H_E_INVALID_ARGUMENT);
    assert!(!lessons().lessons.iter().any(|lesson| run.marked(&lesson.level)));
}

/// Never 1: a level's copy did not begin solved, so Jumble does not go on there, and no check meets its poses.
#[test]
fn jumble_stays_off_in_the_copy_of_a_level() {
    let run = Try::new("LV15");
    let on = || json::object([("revision", at(&run.stand.status(), "revision"))]);
    run.refused("jumble.on", on(), "KN5:input.jumble_on_labels_only");
    run.turn(&back(&turns_of("LV15")));
    run.refused("jumble.on", on(), "KN5:input.jumble_on_labels_only");
}

/// Never 4: the mark outlasts the copy and the program, lies with the settings alone, and two programs keep each other's.
#[test]
fn a_mark_lasts_in_the_settings_and_never_in_a_solve() {
    let run = Try::new("LV1");
    let other = Try::settings("LV1", run.home.clone());
    assert!(!other.marked("LV1"));
    let stands = kernel().positions(&start("LV1"), &[1372]).unwrap()[0].position.unwrap() as i64;
    assert_eq!(run.missing(json::object([("place", Value::Int(stands))])), NOTHING);
    assert!(other.marked("LV1"));
    let home = run.home.clone();
    run.stand.close().unwrap();
    drop((run, other));
    let again = Try::settings("LV1", home.clone());
    assert!(again.marked("LV1") && !again.marked("LV2"));
    let mut open = vec![home.join("solve"), home.join("LV1")];
    while let Some(folder) = open.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let at = entry.unwrap().path();
            assert!(!at.to_str().unwrap().contains("lesson-marks"));
            open.extend(at.is_dir().then_some(at));
        }
    }
    assert!(home.join("user/lesson-marks.json").is_file());
}

/// The names in the tasks are those of the exact model, and no task has one that the list does not give.
#[test]
fn the_tasks_call_everything_by_its_name() {
    let exact = c600_shell_host::preload::load_exact(&checkout().join("assets")).unwrap();
    let names = Names::new(kernel().clone(), exact).unwrap();
    let mut wanted = std::collections::BTreeMap::new();
    for lesson in &lessons().lessons {
        for piece in lesson.task.split('{').skip(1) {
            let token = piece.split_once('}').expect("a closed brace").0;
            let (kind, number) = token.split_once(' ').unwrap();
            let number: usize = number.parse().unwrap();
            let name = match kind {
                "piece" => names.typed(Object::Piece(number)).unwrap(),
                "place" => names.typed(Object::Position(number)).unwrap(),
                "orbit" => names.short(Object::Orbit(number)).unwrap(),
                "turn" => turns(&[number as i32]).unwrap()[0].to_string(),
                other => panic!("{other}"),
            };
            wanted.insert(token.to_owned(), name);
        }
    }
    assert_eq!(lessons().names, wanted);
}

/// Never 1: a macro that came from a file is not the solver's own work here, by whatever name it is called.
#[test]
fn a_macro_from_a_file_is_no_own_macro() {
    let run = Try::new("LV7");
    let word_of = [1, 2, -1, -2];
    let effect = kernel().effect(&kernel().word(&word_of).unwrap()).unwrap();
    let orbits: Vec<i64> = effect.support.iter().map(|row| i64::from(row.orbit)).filter(|orbit| *orbit >= 0).collect();
    let answer = |name: &str| {
        let reference = json::object([("record", text(&format!("macro/{name}"))), ("version", Value::Int(1))]);
        json::object([("macro", reference), ("orbits", ints(&orbits)), ("three_cycle", Value::Bool(false))])
    };
    run.imported("theirs", &word_of);
    assert_eq!(run.missing(answer("theirs")), ["macro", "orbits", "three_cycle"]);
    assert_eq!(run.missing(answer("mine")), NOTHING);
}

/// An answer may be a name as it is typed.
#[test]
fn a_place_is_answered_by_its_name() {
    let run = Try::new("LV1");
    let stands = kernel().positions(&start("LV1"), &[1372]).unwrap()[0].position.unwrap();
    let exact = c600_shell_host::preload::load_exact(&checkout().join("assets")).unwrap();
    let names = Names::new(kernel().clone(), exact).unwrap();
    let place = |name: Option<String>| json::object([("place", text(&name.unwrap()))]);
    assert_eq!(run.missing(place(names.typed(Object::Piece(1372)))), ["place"]);
    assert_eq!(run.missing(place(names.typed(Object::Position(1372)))), ["place"]);
    assert_eq!(run.missing(place(names.typed(Object::Position(stands)))), NOTHING);
}
