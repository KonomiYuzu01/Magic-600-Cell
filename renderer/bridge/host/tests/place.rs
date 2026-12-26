//! K2: where a piece is now, through the host's C interface over the bridge's C shim and the fake core. The slots are
//! compared with the kernel's labels and with the pose projection. Headless evidence: nothing here speaks of a display.

#[path = "../../tests/common/mod.rs"]
mod common;

use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use c600_display::jumble;
use c600_display::pick::{Partial, Projection};
use c600_display::plan::{ObjectId, StateRef};
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;
use c600_render::abi::{PIECES, SLOTS};
use c600_render::FakeCore;
use c600_shell_host::filters::m6h_filter_context;
use c600_shell_host::place::{m6h_piece_places, PLACES_LIMIT};
use c600_shell_host::preload::load_exact;
use c600_shell_host::results::m6h_receipts;
use c600_shell_host::turns::{Head, Opening, Press, Puzzle, Turns};
use c600_shell_host::*;
use common::support::SIZE;
use common::{functions, Shim};

const CELL: i64 = 433;

fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn path(path: PathBuf) -> String {
    path.to_str().expect("a UTF-8 path").to_owned()
}

fn menu() -> PathBuf {
    checkout().join("research/jumbling/fixtures/wj-I_a.json")
}

fn model() -> &'static (Arc<Kernel>, Arc<c600_jumble::Context>) {
    static MODEL: OnceLock<(Arc<Kernel>, Arc<c600_jumble::Context>)> = OnceLock::new();
    MODEL.get_or_init(|| {
        let assets = checkout().join("assets");
        (Arc::new(Kernel::load(&assets).expect("the model")), load_exact(&assets).expect("the exact model"))
    })
}

fn truth(value: &Value, name: &str) -> Option<bool> {
    match field(value, name) {
        Value::Bool(so) => Some(so),
        _ => None,
    }
}

fn field(value: &Value, key: &str) -> Value {
    value.get(key).cloned().unwrap_or_else(|| panic!("no `{key}` in {}", value.canonical()))
}

fn numbers(value: &Value) -> Vec<i64> {
    value.as_array().expect("a list").iter().map(|n| n.as_i64().expect("a number")).collect()
}

struct Run {
    shim: *mut Shim,
    host: *mut ShellHost,
    folder: String,
}

impl Run {
    fn empty(name: &str) -> Run {
        let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
        let assets = path(checkout().join("assets"));
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("place-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let mut host = ptr::null_mut();
        // SAFETY: the table is the shim's, the context a live shim, and the path's bytes are readable.
        let code = unsafe { m6h_create(&functions(), shim.cast(), assets.as_ptr(), assets.len(), &mut host) };
        assert_eq!(code, M6H_OK);
        let run = Run { shim, host, folder: path(folder) };
        // SAFETY: a live handle.
        run.ok(unsafe { m6h_set_viewport(host, SIZE.0, SIZE.1) });
        run
    }

    /// A host with a new session of `puzzle` after `turned` turned it, and that session's head.
    fn begun(name: &str, puzzle: Puzzle, turned: impl FnOnce(&mut Turns)) -> (Run, Head) {
        let run = Run::empty(name);
        let head = run.begin(puzzle, turned);
        (run, head)
    }

    fn begin(&self, puzzle: Puzzle, turned: impl FnOnce(&mut Turns)) -> Head {
        let gate = self.shell().gate().expect("the kernel check");
        let (kernel, exact) = model();
        let menu = menu();
        // Each solve has a folder of its own, so that one can follow another in the same host.
        let folder = &Path::new(&self.folder).join(self.fake().adoptions.len().to_string());
        let opening = Opening {
            kernel: kernel.clone(),
            exact: Box::new(|| Ok(exact.clone())),
            folder,
            menu_file: &menu,
            overlay: None,
            gate: &gate,
            disk: None,
        };
        let mut session = Turns::create(opening, puzzle).expect("a session");
        turned(&mut session);
        let head = session.head().expect("a head");
        self.shell().start_session(session, folder).expect("the session starts");
        self.settle();
        head
    }

    #[allow(clippy::mut_from_ref)]
    fn shell(&self) -> &mut ShellHost {
        // SAFETY: a live handle, used on this thread only and between calls.
        unsafe { &mut *self.host }
    }

    #[allow(clippy::mut_from_ref)]
    fn fake(&self) -> &mut FakeCore {
        // SAFETY: the host uses the shim only inside its calls, never at the same time as the test.
        unsafe { &mut (*self.shim).fake }
    }

    fn text(&self, call: unsafe extern "C" fn(*mut ShellHost, *mut u8, u32, *mut u32) -> i32) -> String {
        let mut size = 0;
        // SAFETY: a live handle, and a buffer of the size that the first call names.
        unsafe {
            call(self.host, ptr::null_mut(), 0, &mut size);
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

    fn settle(&self) {
        for _ in 0..2 {
            self.fake().complete();
            // SAFETY: a live handle.
            self.ok(unsafe { m6h_pump(self.host) });
        }
    }

    /// The revision of the picture.
    fn adopted(&self) -> u64 {
        self.fake().adoptions.last().expect("a picture").0
    }

    fn asked(&self, revision: u64, pieces: &[u32]) -> i32 {
        // SAFETY: a live handle and readable numbers.
        unsafe { m6h_piece_places(self.host, revision, pieces.as_ptr(), pieces.len() as u32) }
    }

    fn answer(&self) -> Value {
        json::parse(self.text(m6h_answer).as_bytes()).expect("the answer is JSON")
    }

    /// Asks once a frame, as the window does, until the answer is there.
    #[track_caller]
    fn places(&self, pieces: &[u32]) -> Vec<Value> {
        let end = Instant::now() + Duration::from_secs(120);
        loop {
            self.ok(self.asked(self.adopted(), pieces));
            let answer = self.answer();
            assert_eq!(field(&answer, "version").as_i64(), Some(1));
            if field(&answer, "status").as_str() == Some("ready") {
                assert_eq!(field(&answer, "revision").as_i64(), Some(self.adopted() as i64), "it names its revision");
                let found = field(&answer, "pieces").as_array().expect("a list").to_vec();
                assert_eq!(field(&answer, "opening"), self.opening(), "and its solve");
                let named: Vec<i64> = found.iter().map(|at| field(at, "piece").as_i64().expect("a piece")).collect();
                assert_eq!(named, pieces.iter().map(|&p| i64::from(p)).collect::<Vec<_>>(), "in the question's order");
                return found;
            }
            assert_eq!(answer.as_object().expect("an object").len(), 2, "a pending answer says nothing of a piece");
            assert!(Instant::now() < end, "the answer never came");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Posts a key: its batch has the session until it is polled.
    fn post(&self, chord: &str) {
        let mut ticket = 0;
        // SAFETY: a live handle, readable bytes and a writable ticket.
        self.ok(unsafe { m6h_key_post(self.host, chord.as_ptr(), chord.len(), 0, 0, 0, 0, &mut ticket) });
    }

    fn land(&self) -> M6hKeyAnswer {
        let mut answer = M6hKeyAnswer::default();
        let end = Instant::now() + Duration::from_secs(60);
        while answer.ticket == 0 {
            // SAFETY: a live handle and a writable answer.
            self.ok(unsafe { m6h_key_poll(self.host, &mut answer) });
            assert!(Instant::now() < end, "the key was never answered");
        }
        answer
    }

    /// The opening that the newest receipt names.
    fn opening(&self) -> Value {
        // SAFETY: a live handle; the count is not wanted.
        self.ok(unsafe { m6h_receipts(self.host, 0, ptr::null_mut()) });
        field(field(&self.answer(), "receipts").as_array().expect("a list").last().expect("a receipt"), "opening")
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        // SAFETY: the handle and the shim are live, and nothing uses them afterwards.
        unsafe {
            m6h_destroy(self.host);
            drop(Box::from_raw(self.shim));
        }
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// The first `turns` turns of the visible start EJ4.
fn ej4(session: &mut Turns, turns: usize) {
    let words = std::fs::read(checkout().join("renderer/shell/k2_reference/ej_words.json")).expect("the words");
    let states = field(&json::parse(&words).expect("JSON"), "states");
    let start = states.as_array().expect("a list").iter().find(|s| field(s, "name").as_str() == Some("EJ4"));
    for letter in &field(start.expect("EJ4"), "word").as_array().expect("letters")[..turns] {
        let letter = numbers(letter);
        session.twist_letter(letter[0] as u32, letter[1] as u64).expect("the turn commits");
    }
}

/// The entry agrees with itself: its cells are its slots', and home is every sticker in its home slot.
fn agrees(at: &Value) {
    let stickers = numbers(&field(at, "stickers"));
    assert!(!stickers.is_empty() && stickers.is_sorted());
    if truth(at, "lattice") == Some(true) {
        let slots = numbers(&field(at, "slots"));
        assert_eq!(numbers(&field(at, "cells")), slots.iter().map(|slot| slot / CELL).collect::<Vec<_>>());
        assert_eq!(truth(at, "home"), Some(slots == stickers));
    } else {
        assert_eq!((field(at, "slots"), field(at, "cells")), (Value::Null, Value::Null), "no cell is made up");
        assert_eq!(truth(at, "home"), Some(false), "a piece off the lattice is not home");
    }
}

/// The slots of 600-cell-Full's pieces are where the kernel's labels have their stickers, before a turn and after it.
#[test]
fn a_pieces_place_is_where_the_labels_have_its_stickers() {
    let (run, _) = Run::begun("solved", Puzzle::JumbleOff, |_| ());
    let pieces: Vec<u32> = (0..PLACES_LIMIT).map(|n| n * (PIECES as u32 / PLACES_LIMIT)).collect();
    assert!(run.places(&pieces).iter().all(|at| truth(at, "home") == Some(true)), "a solved puzzle is home");
    drop(run);
    let turned = |session: &mut Turns| assert_eq!(session.key_down("KeyJ", false), Ok(Press::Committed));
    let (run, Head::Retained(state)) = Run::begun("labels", Puzzle::JumbleOff, turned) else { panic!("Jumble is off") };
    let mut now = vec![0i64; SLOTS];
    for (slot, &label) in state.labels().iter().enumerate() {
        now[label as usize] = slot as i64;
    }
    // The pieces of the turned cell, which moved, and the first ones, which mostly did not.
    let piece_of = &model().1.model.slot_piece;
    let moved = (0..SLOTS).filter(|&s| now[s] != s as i64).map(|s| piece_of[s]).step_by(37).take(40);
    let pieces: Vec<u32> = moved.chain(0..20).collect();
    let after = run.places(&pieces);
    after.iter().for_each(agrees);
    for (at, &piece) in after.iter().zip(&pieces) {
        let home: Vec<i64> = (0..SLOTS).filter(|&s| piece_of[s] == piece).map(|s| s as i64).collect();
        assert_eq!(numbers(&field(at, "stickers")), home);
        assert_eq!(numbers(&field(at, "slots")), home.iter().map(|&s| now[s as usize]).collect::<Vec<_>>());
    }
    assert!(after[..40].iter().all(|at| truth(at, "home") == Some(false)), "a turned piece is not home");
    assert!(after[40..].iter().any(|at| truth(at, "home") == Some(true)), "one that stayed is");
}

/// With Jumble on a piece on the lattice has the pose projection's slots, and one off it has no slot, no cell and no home.
#[test]
fn a_piece_off_the_lattice_has_no_cell_and_is_not_home() {
    let (run, head) = Run::begun("lattice", Puzzle::JumbleOn, |session| {
        // Item 5 of the menu is a turn of 600-cell-Full, so its pieces are turned and stay on the lattice.
        session.twist_letter(100, 5).expect("the turn commits");
        ej4(session, 2);
    });
    let Head::Jumbled(exact, state) = head else { panic!("Jumble is on") };
    let kind = |want: fn(Option<u16>) -> bool, take: usize| {
        let of = (0..PIECES).filter(|&p| want(state.pose_of(p).kidx())).map(|p| p as u32);
        let found: Vec<u32> = of.step_by(11).take(take).collect();
        assert!(!found.is_empty(), "the start has no such piece");
        found
    };
    let (off, turned, still) =
        (kind(|k| k.is_none(), 20), kind(|k| k.is_some_and(|k| k != 0), 20), kind(|k| k == Some(0), 20));
    let projection = jumble::PoseProjection::new(&exact, &state).expect("the pose projection");
    let subject = StateRef::Snapshot(jumble::revision(&exact, &state, 1));
    for (pieces, lattice) in [(&off, false), (&turned, true), (&still, true)] {
        for at in run.places(pieces) {
            agrees(&at);
            assert_eq!(truth(&at, "lattice"), Some(lattice), "{}", at.canonical());
            for (n, home) in numbers(&field(&at, "stickers")).into_iter().enumerate() {
                match projection.slot(&subject, &ObjectId::Sticker(home as u32)) {
                    Partial::Total(slot) => assert_eq!(numbers(&field(&at, "slots"))[n], i64::from(slot)),
                    _ => assert!(!lattice, "the projection has no slot for sticker {home}"),
                }
            }
        }
    }
    assert!(run.places(&still).iter().all(|at| truth(at, "home") == Some(true)));
}

/// An answer is only ever of the picture that is shown: not of the one before, not of one to come, and not while the
/// session's head is past the picture.
#[test]
fn another_revision_gets_no_place() {
    let run = Run::begun("revision", Puzzle::JumbleOff, |_| ()).0;
    let first = run.adopted();
    run.places(&[7]);
    for wrong in [0, first + 1] {
        assert_eq!(run.asked(wrong, &[7]), M6H_E_UNAVAILABLE, "{wrong}");
    }
    run.post("KeyJ");
    let next = run.land().engine_revision;
    assert_eq!(next, first + 1);
    if run.adopted() == first {
        assert_eq!(run.asked(first, &[7]), M6H_E_UNAVAILABLE, "the head is past the picture");
    }
    run.settle();
    assert_eq!(run.asked(first, &[7]), M6H_E_UNAVAILABLE, "the picture is gone");
    run.places(&[7]);
}

/// While a batch of keys has the session the question is not answered, and it does not wait for the batch.
#[test]
fn a_question_waits_for_no_key_and_for_no_table() {
    let run = Run::begun("waits", Puzzle::JumbleOn, |session| ej4(session, 2)).0;
    let asked = Instant::now();
    run.ok(run.asked(run.adopted(), &[7]));
    let took = asked.elapsed();
    let built = Instant::now();
    run.places(&[7]);
    println!("the first question took {took:?}, its answer came after {:?}", built.elapsed());
    let asked = Instant::now();
    run.places(&(0..PLACES_LIMIT).collect::<Vec<_>>());
    println!("a question of {PLACES_LIMIT} pieces took {:?}", asked.elapsed());
    run.post("F13");
    // The batch is only landed by a poll or a later question, so the first question finds it away or already back.
    run.ok(run.asked(run.adopted(), &[7]));
    let status = field(&run.answer(), "status");
    assert!(["pending", "ready"].contains(&status.as_str().expect("a word")));
    run.places(&[7]);
}

/// Another solve in the same host has its own places under its own opening, and no working orbit of the one before.
#[test]
fn another_solve_keeps_nothing_of_the_one_before() {
    let run = Run::begun("solves", Puzzle::JumbleOff, |_| ()).0;
    run.post("KeyJ");
    run.land();
    run.settle();
    let before = run.opening();
    let turned: Vec<u32> = (0..PIECES as u32)
        .step_by(97)
        .collect::<Vec<_>>()
        .chunks(PLACES_LIMIT as usize)
        .flat_map(|asked| run.places(asked))
        .filter(|at| truth(at, "home") == Some(false))
        .map(|at| field(&at, "piece").as_i64().expect("a piece") as u32)
        .collect();
    assert!(!turned.is_empty(), "the turn moved nothing that was asked for");
    let working = |value: &str| {
        let request = format!("{{\"working_orbit\":{value}}}");
        // SAFETY: a live handle and readable bytes.
        run.ok(unsafe { m6h_filter_context(run.host, request.as_ptr(), request.len()) });
        field(&field(&run.answer(), "context"), "working_orbit")
    };
    assert_eq!(working("12"), Value::Int(12));
    let mut pass = 0;
    // SAFETY: a live handle and a writable word.
    run.ok(unsafe { m6h_close_session(run.host, run.adopted(), &mut pass) });
    run.begin(Puzzle::JumbleOff, |_| ());
    assert_ne!(run.opening(), before, "it is another solve");
    for asked in turned.chunks(PLACES_LIMIT as usize) {
        assert!(run.places(asked).iter().all(|at| truth(at, "home") == Some(true)), "a place of the solve before");
    }
    // SAFETY: a live handle and readable bytes.
    run.ok(unsafe { m6h_filter_context(run.host, "{}".as_ptr(), 2) });
    assert_eq!(field(&field(&run.answer(), "context"), "working_orbit"), Value::Null, "the working orbit went over");
}

/// A question that names no piece, too many or one that does not exist is refused, and so is one without a session.
#[test]
fn a_question_names_pieces_of_the_open_solve() {
    let run = Run::empty("asks");
    assert_eq!(run.asked(run.adopted(), &[7]), M6H_E_SESSION, "{}", run.text(m6h_last_error));
    run.begin(Puzzle::JumbleOff, |_| ());
    let at = run.adopted();
    assert_eq!(run.asked(at, &[]), M6H_E_INVALID_ARGUMENT);
    assert_eq!(run.asked(at, &vec![0; PLACES_LIMIT as usize + 1]), M6H_E_INVALID_ARGUMENT);
    assert_eq!(run.asked(at, &[7, PIECES as u32]), M6H_E_INVALID_ARGUMENT);
    // SAFETY: a live handle; no list is read.
    assert_eq!(unsafe { m6h_piece_places(run.host, at, ptr::null(), 1) }, M6H_E_INVALID_ARGUMENT);
}
