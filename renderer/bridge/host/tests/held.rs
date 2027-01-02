//! K2, P2.21 and P2.22: what the host says of a turn that has no picture, and of the locks that a preview would touch,
//! through its C interface over the fake core. Headless evidence: nothing here speaks of a display.

#[path = "../../tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;
use c600_render::abi::PIECES;
use c600_render::FakeCore;
use c600_shell_host::held::m6h_turn_held;
use c600_shell_host::preview::{m6h_preview_result, m6h_preview_state};
use c600_shell_host::results::m6h_receipts;
use c600_shell_host::*;
use common::support::SIZE;
use common::{functions, Shim};

fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn list(members: &[u32]) -> Value {
    Value::Array(members.iter().map(|&n| Value::Int(n.into())).collect())
}

fn field(value: &Value, key: &str) -> Value {
    value.get(key).cloned().unwrap_or_else(|| panic!("no `{key}` in {}", value.canonical()))
}

/// Each lock of a list of touched ones, as (its name, the turn, its pieces).
fn locks(touched: &Value) -> Vec<(String, Option<i64>, Value)> {
    let row = |row: &Value| {
        let name = field(row, "name").as_str().expect("a name").to_owned();
        (name, field(row, "step").as_i64(), field(row, "pieces"))
    };
    touched.as_array().expect("a list").iter().map(row).collect()
}

struct Run {
    host: *mut ShellHost,
    shim: Box<Shim>,
    folder: PathBuf,
}

impl Run {
    fn new(name: &str, puzzle: u32) -> Run {
        let mut shim = Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 });
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("held-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let path = |path: &Path| path.to_str().expect("a UTF-8 path").to_owned();
        let (assets, menu) =
            (path(&checkout().join("assets")), checkout().join("research/jumbling/fixtures/wj-I_a.json"));
        let (menu, at) = (path(&menu), path(&folder));
        let (mut host, mut revision) = (null_mut(), 0);
        let core = (&mut *shim as *mut Shim).cast();
        // SAFETY: the shim lives until the host is destroyed, and every text and output is live.
        unsafe {
            assert_eq!(m6h_create(&functions(), core, assets.as_ptr(), assets.len(), &mut host), M6H_OK);
            let run = Run { host, shim, folder };
            let (at, menu) = (at.as_bytes(), menu.as_bytes());
            let (folder, size, file, long) = (at.as_ptr(), at.len(), menu.as_ptr(), menu.len());
            run.ok(m6h_open_session(host, puzzle, folder, size, file, long, null(), 0, &mut revision));
            run
        }
    }

    fn text(&self, call: unsafe extern "C" fn(*mut ShellHost, *mut u8, u32, *mut u32) -> i32) -> String {
        let mut size = 0;
        // SAFETY: a live handle, and a buffer of the size that the first call names.
        unsafe {
            call(self.host, null_mut(), 0, &mut size);
            let mut buffer = vec![0u8; size as usize];
            assert_eq!(call(self.host, buffer.as_mut_ptr(), size, &mut size), M6H_OK);
            buffer.pop();
            String::from_utf8(buffer).expect("UTF-8")
        }
    }

    #[track_caller]
    fn ok(&self, code: i32) {
        assert_eq!(code, M6H_OK, "{}", self.text(m6h_last_error));
    }

    fn answer(&self) -> Value {
        json::parse(self.text(m6h_answer).as_bytes()).expect("the answer is JSON")
    }

    fn head(&self) -> Value {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_state_digest(self.host) });
        self.answer()
    }

    /// The newest picture is adopted.
    fn settle(&mut self) {
        for _ in 0..2 {
            self.shim.fake.complete();
            // SAFETY: a live handle.
            self.ok(unsafe { m6h_pump(self.host) });
        }
    }

    /// The receipt's status after `row`.
    #[track_caller]
    fn invoke(&self, row: &str, args: Value) -> Value {
        let (args, mut job) = (args.canonical(), 0);
        // SAFETY: readable bytes and a writable job.
        self.ok(unsafe { m6h_invoke(self.host, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) });
        self.answer()
    }

    #[track_caller]
    fn done(&self, row: &str, args: Value, name: &str) -> Value {
        let receipt = self.invoke(row, args);
        let status = field(&receipt, "status");
        assert_eq!(field(&status, "name").as_str(), Some(name), "{}", receipt.canonical());
        receipt
    }

    fn close(&self, name: &str, pieces: &[u32]) {
        let none = || list(&[]);
        let holds =
            json::object([("places", none()), ("pieces", list(pieces)), ("groups", none()), ("orbits", none())]);
        let args = json::object([("name", text(name)), ("holds", holds), ("on", Value::Bool(true))]);
        self.done("protection.layer.save", args, "completed");
    }

    fn policy(&self, policy: &str) {
        let args = json::object([("policy", text(policy)), ("confirm", Value::Bool(true))]);
        self.done("protection.policy.set", args, "completed");
    }

    /// What the row of the draft says: the pieces of the turn, or none.
    fn moving(&self, cap: u32, item: u64) -> Option<Vec<u32>> {
        let (mut plane, mut angle, mut moving) = ([0f32; 8], 0f32, vec![0u8; PIECES]);
        let (mut status, mut revision) = (0, 0);
        // SAFETY: a live handle, and each output has the size that the contract names.
        self.ok(unsafe {
            let (plane, moving) = (plane.as_mut_ptr(), moving.as_mut_ptr());
            m6h_turn_transform(self.host, cap, item, plane, &mut angle, moving, &mut status, &mut revision)
        });
        (status == 1).then(|| (0..PIECES as u32).filter(|&piece| moving[piece as usize] != 0).collect())
    }

    #[track_caller]
    fn held(&self, cap: u32, item: u64) -> Value {
        let before = self.head();
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_turn_held(self.host, cap, item) });
        let answer = self.answer();
        assert_eq!(field(&answer, "version").as_i64(), Some(1));
        assert_eq!(self.head(), before, "the question turns nothing");
        answer
    }

    /// What the preview of `word` says of the locks.
    fn previewed(&mut self, word: &[i64]) -> Value {
        let job = self.preview(word);
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_preview_result(self.host, job) });
        field(&field(&self.answer(), "effect"), "touched")
    }

    /// The number of the preview of `word`, once it is worked out.
    fn preview(&mut self, word: &[i64]) -> u64 {
        let moves = Value::Array(word.iter().map(|&letter| Value::Int(letter)).collect());
        let recipe = Value::Array(vec![json::object([("kind", text("word")), ("moves", moves)])]);
        let args = json::object([("draft", json::object([("recipe", recipe)]))]);
        let job = field(&self.done("operation.preview", args, "running"), "job").as_i64().expect("a job") as u64;
        let end = Instant::now() + Duration::from_secs(60);
        loop {
            // SAFETY: a live handle.
            self.ok(unsafe { m6h_preview_state(self.host) });
            if field(&self.answer(), "computing") == Value::Null {
                break;
            }
            assert!(Instant::now() < end, "the preview never came");
            self.settle();
            std::thread::sleep(Duration::from_millis(1));
        }
        job
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        // SAFETY: the handle is live, its shim outlives it, and nothing uses it afterwards.
        unsafe { m6h_destroy(self.host) };
        let _ = (&self.shim, std::fs::remove_dir_all(&self.folder));
    }
}

/// The turn of the menu that a commit refuses, and the one that it makes.
const TURN: (u32, u64) = (57, 2);
const FAR: (u32, u64) = (500, 2);

fn twist((cap, item): (u32, u64)) -> Value {
    json::object([("cap", Value::Int(cap.into())), ("rotation", Value::Int(item as i64))])
}

fn menu_twist((cap, item): (u32, u64)) -> Value {
    json::object([("cap", Value::Int(cap.into())), ("letter", Value::Int(item as i64))])
}

impl Run {
    /// Asks the session to make the turn from the revision that the newest receipt leaves.
    fn turn(&self, row: &str, args: Value, name: &str) -> Value {
        // SAFETY: a live handle and no place for the newest number.
        self.ok(unsafe { m6h_receipts(self.host, 0, null_mut()) });
        let receipts = field(&self.answer(), "receipts");
        let revision = field(receipts.as_array().expect("a list").last().expect("the opening's receipt"), "after");
        let Value::Object(mut args) = args else { panic!("arguments") };
        if row == "jumble.twist.menu" {
            args.insert("revision".to_owned(), revision);
        }
        self.done(row, Value::Object(args), name)
    }
}

/// P2.21: a turn that touches two closed layers has no picture, and the host names both of them, each with its piece, as the
/// refusal of the commit does. A turn that touches none names none.
#[test]
fn a_turn_without_a_picture_names_every_lock_it_would_touch() {
    for (name, puzzle, row, args) in [
        ("off", M6H_PUZZLE_JUMBLE_OFF, "twist.apply", twist as fn((u32, u64)) -> Value),
        ("on", M6H_PUZZLE_JUMBLE_ON, "jumble.twist.menu", menu_twist),
    ] {
        let mut run = Run::new(name, puzzle);
        run.settle();
        let moving = run.moving(TURN.0, TURN.1).expect("the turn has a picture");
        // A piece that the turn leaves as it is would be held by no lock under Net.
        let free = run.held(TURN.0, TURN.1);
        assert_eq!((field(&free, "touched"), field(&free, "cap")), (list(&[]), Value::Null));
        assert_eq!((field(&free, "blocked_by"), field(&free, "message")), (list(&[]), Value::Null));
        run.close("Cross", &moving[..1]);
        run.close("Layer 2", &moving[1..3]);
        for (policy, step) in [("net", None), ("strict", Some(1))] {
            run.policy(policy);
            assert!(run.moving(TURN.0, TURN.1).is_none(), "{name}, {policy}: what is locked has no picture");
            let held = run.held(TURN.0, TURN.1);
            let told = locks(&field(&held, "touched"));
            let expected =
                [("Cross".to_owned(), step, list(&moving[..1])), ("Layer 2".to_owned(), step, list(&moving[1..3]))];
            assert_eq!(told, expected, "{name}, {policy}");
            assert_eq!((field(&held, "cap"), field(&held, "message")), (Value::Null, Value::Null), "no cut is crossed");
            let refused = run.turn(row, args(TURN), "refused");
            let error = field(&field(&refused, "status"), "error");
            assert_eq!(field(&error, "touched"), field(&held, "touched"), "the commit gives the same answer");
            assert_eq!(field(&run.held(FAR.0, FAR.1), "touched"), list(&[]), "{name}, {policy}: a turn far from both");
        }
    }
}

/// P2.21: with Jumble on a turn whose cut is crossed has no picture either. The host names the cap as it counts it, and every
/// piece that crosses the cut, as the check of the release does.
#[test]
fn a_blocked_turn_names_the_cut_and_what_crosses_it() {
    let mut run = Run::new("cut", M6H_PUZZLE_JUMBLE_ON);
    run.settle();
    // A turn that only the jumbled puzzle has leaves pieces across the cuts beside it.
    let blocked = |run: &Run| (0..600).find(|&cap| run.moving(cap, 2).is_none());
    assert_eq!(blocked(&run), None, "the solved puzzle turns everywhere");
    // The first of the visible starts has a turn after which another cap is blocked.
    let words = std::fs::read(checkout().join("renderer/shell/k2_reference/ej_words.json")).expect("the words");
    let states = field(&json::parse(&words).expect("JSON"), "states");
    let word = field(&states.as_array().expect("a list")[0], "word");
    let cap = word.as_array().expect("letters").iter().find_map(|letter| {
        let [cap, item] = [0, 1].map(|at| letter.as_array().expect("a letter")[at].as_i64().expect("a number") as u64);
        run.turn("jumble.twist.menu", menu_twist((cap as u32, item)), "committed");
        blocked(&run)
    });
    let cap = cap.expect("a turn that blocks another");
    run.settle();
    let held = run.held(cap, 2);
    let crossing = field(&held, "blocked_by");
    let many = crossing.as_array().expect("a list").len();
    assert!(many > 0 && field(&held, "cap").as_i64() == Some(cap.into()), "{}", held.canonical());
    assert_eq!(field(&held, "touched"), list(&[]), "no lock is closed");
    let message = field(&held, "message").as_str().expect("words").to_owned();
    assert!(message.contains(&format!("cap {cap}'s cut")) && message.contains(&format!(" {many} piece")), "{message}");
    let revision = field(&held, "revision").as_i64().expect("a revision") as u64;
    let end = Instant::now() + Duration::from_secs(60);
    let check = loop {
        // SAFETY: a live handle.
        run.ok(unsafe { m6h_slice_check(run.host, revision, cap, 2) });
        let check = run.answer();
        if check.get("status").and_then(Value::as_str) != Some("pending") {
            break check;
        }
        assert!(Instant::now() < end, "the check never came");
        std::thread::sleep(Duration::from_millis(1));
    };
    assert_eq!(field(&check, "admissible"), Value::Bool(false));
    assert_eq!(field(&check, "blocked_by"), crossing, "the same pieces");
}

/// P2.22: the closed layers that a preview would touch are in what the host says of the pending preview, each with the turn
/// and its pieces, so the window can light them up before a commit is tried.
#[test]
fn a_previews_answer_names_the_layers_it_would_touch() {
    let mut run = Run::new("preview", M6H_PUZZLE_JUMBLE_OFF);
    run.settle();
    assert_eq!(run.previewed(&[1, 2]), list(&[]), "nothing is closed");
    let kernel = Kernel::load(&checkout().join("assets")).expect("the model");
    let moves = |letter: i64| -> Vec<u32> {
        let effect = kernel.effect(&kernel.word(&[letter]).expect("a word")).expect("its effect");
        effect.source().iter().map(|&slot| kernel.slot_positions()[slot as usize] as u32).collect()
    };
    let (near, other) = (moves(1), moves(1001));
    let far: Vec<u32> = other.into_iter().filter(|piece| !near.contains(piece)).take(1).collect();
    run.close("Cross", &near[..1]);
    run.close("Layer 2", &far);
    let named = |touched: &Value| locks(touched).into_iter().map(|(name, step, _)| (name, step)).collect::<Vec<_>>();
    let is = |rows: &[(&str, Option<i64>)]| rows.iter().map(|&(n, s)| (n.to_owned(), s)).collect::<Vec<_>>();
    assert_eq!(named(&run.previewed(&[1, 1001])), is(&[("Cross", None), ("Layer 2", None)]), "Net names no turn");
    assert_eq!(run.previewed(&[1, -1]), list(&[]), "Net lets pass what comes back");
    run.policy("strict");
    let touched = run.previewed(&[1, 1001]);
    assert_eq!(named(&touched), is(&[("Cross", Some(1)), ("Layer 2", Some(2))]), "Strict names the turn");
    assert_eq!(locks(&touched)[0].2, list(&near[..1]), "with the pieces");
    assert_eq!(named(&run.previewed(&[1, -1])), is(&[("Cross", Some(1))]));
}
