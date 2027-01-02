//! P4-05 and P4-06: a preview that was really shown, and the commit that needs it, through the host's C interface over
//! the fake core. The core's preview calls and its pane flags are captured here, so every result is a synthetic
//! fixture outcome, not a GPU run and not input evidence.
mod clock;
#[path = "../../tests/common/mod.rs"]
mod common;
mod references;

mod record_views {
    mod films;
}

use std::cell::RefCell;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use c600_command::{code, SETTLE_DRAFT};
use c600_jumble::levels;
use c600_jumble::twist::{Menu, Twist};
use c600_jumble::Context as Exact;
use c600_kernel::json::{self, Value};
use c600_kernel::request::{menu_request, Binding, MenuPin, Operation};
use c600_kernel::{Derivation, Effect, Kernel, Recipe};
use c600_render::abi::{Sa2FrameInput, Sa2Pane, Sa2ViewStyle, SLICE_INSIDE, STYLE_HIDE_MARKED, STYLE_HIDE_UNMARKED};
use c600_render::{CoreAbi, EngineImage, FakeCore};
use c600_shell_host::computing::{PreviewStep, SHORT_WORD};
use c600_shell_host::preload::load_exact;
use c600_shell_host::preview::effect::Rotations;
use c600_shell_host::preview::*;
use c600_shell_host::results::{m6h_job_cancel, m6h_job_result, m6h_jobs, m6h_receipts, M6H_JOB_SESSION};
use c600_shell_host::turns::{Head, Opening, Puzzle, Turns};
use c600_shell_host::*;
use common::support::SIZE;
use common::{functions, Shim};

fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn kernel() -> Arc<Kernel> {
    static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    KERNEL.get_or_init(|| Arc::new(Kernel::load(&checkout().join("assets")).expect("the model"))).clone()
}

fn exact() -> Arc<Exact> {
    static EXACT: OnceLock<Arc<Exact>> = OnceLock::new();
    EXACT.get_or_init(|| Arc::new(Exact::load(&checkout().join("assets")).expect("the exact model"))).clone()
}

/// A repeatable sequence of numbers; no result depends on which.
struct Numbers(u64);

impl Numbers {
    fn next(&mut self, below: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % below
    }

    /// `n` turns, each a generator or its inverse.
    fn word(&mut self, n: usize) -> Vec<i64> {
        (0..n)
            .map(|_| {
                let letter = self.next(1200) as i64 + 1;
                if self.next(2) == 0 {
                    letter
                } else {
                    -letter
                }
            })
            .collect()
    }
}

fn rotations(effect: &Effect) -> Rotations {
    Rotations::of(&exact(), effect.source(), effect.destination()).unwrap_or_else(|why| panic!("{why}"))
}

/// The labels after the drawn rotations: each position's stickers, carried by its rotation from `base`.
fn drawn(rotations: &Rotations, base: &[i32]) -> Vec<i32> {
    let exact = exact();
    let tables = levels::tables(&exact).unwrap();
    let mut labels = base.to_vec();
    for &(piece, turn) in rotations.moved() {
        let reached = tables.piece_slots(&exact, piece as usize, turn).unwrap();
        for (&from, to) in tables.slots(piece as usize).iter().zip(reached) {
            labels[to as usize] = base[from as usize];
        }
    }
    labels
}

/// Ruling 6. Each of the 1,200 turns, in both directions, carries every sticker as one rotation of K⁺ does, so a word,
/// a product of turns, carries each position's stickers by one rotation too: that is the proof for every legal word.
/// The builder finds a rotation with the same picture for every position an effect moves.
#[test]
fn every_turn_is_one_rotation_of_the_positions_it_moves() {
    let (kernel, exact) = (kernel(), exact());
    let tables = levels::tables(&exact).unwrap();
    for letter in (1..=1200i64).flat_map(|letter| [letter, -letter]) {
        let effect = kernel.effect(&kernel.word(&[letter]).unwrap()).unwrap();
        let turn = levels::primitive(&exact, letter).unwrap();
        let k = turn.kidx.expect("a turn of the group");
        let mut to: Vec<i32> = (0..exact.model.slot_piece.len() as i32).collect();
        for (&from, &dest) in effect.source().iter().zip(effect.destination()) {
            to[from as usize] = dest;
        }
        for &piece in exact.model.cap_members(turn.grip) {
            for &slot in tables.slots(piece as usize) {
                let reached = tables.slot_image(&exact, slot, k).unwrap();
                assert_eq!(reached as i32, std::mem::replace(&mut to[slot as usize], slot as i32), "turn {letter}");
            }
        }
        assert!(to.iter().enumerate().all(|(slot, &dest)| slot as i32 == dest), "turn {letter} moves its cap only");
        let found = rotations(&effect);
        assert_eq!(found.moved().len(), effect.moved_pieces as usize, "turn {letter}");
        for &(piece, own) in found.moved() {
            let (own, by) =
                (tables.piece_slots(&exact, piece as usize, own), tables.piece_slots(&exact, piece as usize, k));
            assert_eq!(own.unwrap(), by.unwrap(), "turn {letter}, position {piece}");
        }
    }
}

/// Ruling 6 for words, macros' base words (stars) and refused effects, from the solved state and from a scrambled one:
/// the labels that the drawn rotations give are the labels the engine derives.
#[test]
fn the_rotations_of_an_effect_give_the_engines_end() {
    let kernel = kernel();
    let mut numbers = Numbers(0x600C_E115);
    let solved = kernel.solved();
    let none = kernel.protected_set(&[]).unwrap();
    let derived = |base: &c600_kernel::Snapshot, recipe: &Recipe| match kernel.derive(base, recipe, &none).unwrap() {
        Derivation::Derived(derived) => derived,
        Derivation::Refused(refused) => panic!("{}", refused.refusal.message),
    };
    let scrambled = derived(&solved, &kernel.word(&numbers.word(300)).unwrap()).state;
    let mut recipes: Vec<Recipe> =
        [2, 3, 7, 40, 100, 500].iter().map(|&n| kernel.word(&numbers.word(n)).unwrap()).collect();
    for orbit in 0..35 {
        let node = numbers.next(kernel.star_nodes(orbit).unwrap() as u64);
        let star = format!(r#"[{{"kind": "star", "orbit": {orbit}, "node": {node}, "sign": -1}}]"#);
        recipes.push(kernel.recipe(&c600_kernel::json::parse(star.as_bytes()).unwrap()).unwrap());
    }
    for (i, recipe) in recipes.iter().enumerate() {
        for base in [&solved, &scrambled] {
            let end = derived(base, recipe);
            let found = rotations(&end.effect);
            assert_eq!(drawn(&found, base.labels()), end.state.labels(), "recipe {i}");
        }
    }
    // A word that would move a protected orbit has no end state, but its effect is the same and is drawn the same way.
    let recipe = &recipes[2];
    let effect = kernel.effect(recipe).unwrap();
    let guarded = kernel.protected_set(&[effect.support[0].orbit as i64]).unwrap();
    let Derivation::Refused(refused) = kernel.derive(&scrambled, recipe, &guarded).unwrap() else {
        panic!("the word moves a protected orbit")
    };
    assert_eq!(rotations(&refused.effect), rotations(&effect));
}

// ----- the host over the fake core

/// The pane flags of a state after and of a state before.
const AFTER: u32 = 2;
const BEFORE: u32 = 2 | 4;

/// One upload of a pose set: its revision, the pose of each piece, the pose rows, their lattice entries and the outlines.
#[derive(Clone, Debug, PartialEq)]
struct Uploaded {
    revision: u64,
    index: Vec<i32>,
    rows: Vec<f32>,
    lattice: Vec<i32>,
    outlined: Vec<u8>,
}

thread_local! {
    /// The pose set the core holds, how many were sent, and the last transform's phase and moving pieces.
    static POSES: RefCell<Option<Uploaded>> = const { RefCell::new(None) };
    static SENT: RefCell<u64> = const { RefCell::new(0) };
    static PHASE: RefCell<(f32, usize)> = const { RefCell::new((0.0, 0)) };
    /// The flags of the panes of every composite frame.
    static FLAGS: RefCell<Vec<Vec<u32>>> = const { RefCell::new(Vec::new()) };
    /// The views of the panes of every composite frame.
    static VIEWS: RefCell<Vec<Vec<u64>>> = const { RefCell::new(Vec::new()) };
    /// The core's preview call that fails and changes nothing: `poses`, `transform` or none.
    static FAILS: RefCell<&'static str> = const { RefCell::new("") };
}

fn fails(call: &str) -> bool {
    FAILS.with_borrow(|fails| *fails == call)
}

unsafe extern "C" fn poses(
    _: *mut c_void,
    revision: u64,
    index: *const i32,
    pieces: u32,
    rows: *const f32,
    lattice: *const i32,
    count: u32,
    outlined: *const u8,
) -> i32 {
    if fails("poses") {
        return M6H_E_CORE;
    }
    let set = (!index.is_null()).then(|| {
        SENT.with_borrow_mut(|sent| *sent += 1);
        // SAFETY: the host calls with full arrays, which live through this copy.
        unsafe {
            Uploaded {
                revision,
                index: std::slice::from_raw_parts(index, pieces as usize).to_vec(),
                rows: std::slice::from_raw_parts(rows, count as usize * 16).to_vec(),
                lattice: std::slice::from_raw_parts(lattice, count as usize).to_vec(),
                outlined: std::slice::from_raw_parts(outlined, pieces as usize).to_vec(),
            }
        }
    });
    POSES.with_borrow_mut(|held| *held = set);
    0
}

unsafe extern "C" fn transform(
    _: *mut c_void,
    _: u64,
    _: *const f32,
    _: *const f32,
    _: f32,
    mask: *const u8,
    count: u32,
    phase: f32,
) -> i32 {
    if fails("transform") {
        return M6H_E_CORE;
    }
    // SAFETY: the mask is null or holds `count` bytes.
    let moving = if mask.is_null() { &[] } else { unsafe { std::slice::from_raw_parts(mask, count as usize) } };
    PHASE.with_borrow_mut(|held| *held = (phase, moving.iter().filter(|&&byte| byte != 0).count()));
    0
}

/// The core's composite frame: the fake refuses the preview flags, so they are recorded here and the panes go on
/// without them.
unsafe extern "C" fn submit_panes(
    ctx: *mut c_void,
    input: *const Sa2FrameInput,
    panes: *const Sa2Pane,
    count: u32,
    out: *mut u64,
) -> i32 {
    // SAFETY: the host passes `count` readable panes.
    let mut panes = unsafe { std::slice::from_raw_parts(panes, count as usize) }.to_vec();
    FLAGS.with_borrow_mut(|frames| frames.push(panes.iter().map(|pane| pane.flags).collect()));
    VIEWS.with_borrow_mut(|frames| frames.push(panes.iter().map(|pane| pane.view).collect()));
    for pane in &mut panes {
        pane.flags &= !BEFORE;
    }
    // SAFETY: the shim's own function with the arguments it was given.
    unsafe { (functions().frame_submit_panes)(ctx, input, panes.as_ptr(), count, out) }
}

struct Run {
    shim: *mut Shim,
    host: *mut ShellHost,
    folder: PathBuf,
}

/// The receipt's status name and code, or the shell's own refusal of the call.
type Told = Result<(String, Option<String>), String>;

fn member<'a>(value: &'a Value, path: &[&str]) -> &'a Value {
    path.iter().fold(value, |at, key| at.get(key).unwrap_or_else(|| panic!("no `{key}` in {}", at.canonical())))
}

fn number(value: &Value, path: &[&str]) -> i64 {
    member(value, path).as_i64().unwrap_or_else(|| panic!("{path:?} is no number in {}", value.canonical()))
}

fn letters(moves: &[i64]) -> Value {
    let word = Value::Array(moves.iter().map(|&letter| Value::Int(letter)).collect());
    json::object([(
        "recipe",
        Value::Array(vec![json::object([("kind", Value::String("word".into())), ("moves", word)])]),
    )])
}

impl Run {
    /// A host with the preview functions bound, `puzzle`'s session open and Global installed.
    fn new(puzzle: u32) -> Run {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let name = format!("p4p-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = std::fs::remove_dir_all(&folder);
        let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
        let mut table = functions();
        table.frame_submit_panes = submit_panes;
        let text = |path: PathBuf| path.to_str().expect("a UTF-8 path").to_owned();
        let (assets, menu, at) = (
            text(checkout().join("assets")),
            text(checkout().join("research/jumbling/fixtures/wj-I_a.json")),
            text(folder.clone()),
        );
        let mut host = ptr::null_mut();
        // SAFETY: the shim outlives the host, and all bytes and outputs are live.
        unsafe {
            assert_eq!(m6h_create(&table, shim.cast(), assets.as_ptr(), assets.len(), &mut host), M6H_OK);
            let run = Run { shim, host, folder };
            run.ok(m6h_preview_bind(host, Some(poses), Some(transform)));
            run.ok(m6h_open_session(
                host,
                puzzle,
                at.as_ptr(),
                at.len(),
                menu.as_ptr(),
                menu.len(),
                ptr::null(),
                0,
                ptr::null_mut(),
            ));
            run.install();
            run.ok(m6h_set_viewport(host, SIZE.0, SIZE.1));
            run
        }
    }

    /// The window and its surface grow.
    fn larger(&self) {
        self.fake().target_size.0 += 64;
        self.window(SIZE.0 + 64);
    }

    /// Another solve takes the place of this one, with a preview of its own.
    fn another_solve(&self) {
        // SAFETY: a live handle, used on this thread only and between calls.
        unsafe { &mut *self.host }.retire_session().expect("the solve ends");
        self.next_session(Puzzle::JumbleOff);
        // SAFETY: a live handle.
        unsafe {
            // The own view ended with its solve.
            self.ok(c600_shell_host::own_stage::m6h_open_own_view(self.host));
            self.install();
            self.ok(m6h_set_pane(self.host, 2, OWN.0, (SIZE.0 / 3 * 2) as i32, 0, SIZE.0 / 3, SIZE.1, 0));
        }
        self.preview(letters(&[2]));
    }

    #[allow(clippy::mut_from_ref)]
    fn fake(&self) -> &mut FakeCore {
        // SAFETY: the host uses the shim only inside its calls, never at the same time as the test.
        unsafe { &mut (*self.shim).fake }
    }

    fn error(&self) -> String {
        self.text(m6h_last_error)
    }

    fn text(&self, read: unsafe extern "C" fn(*mut ShellHost, *mut u8, u32, *mut u32) -> i32) -> String {
        let mut size = 0;
        // SAFETY: a null buffer only asks for the size, and the buffer then holds it.
        unsafe {
            read(self.host, ptr::null_mut(), 0, &mut size);
            let mut buffer = vec![0u8; size as usize];
            assert_eq!(read(self.host, buffer.as_mut_ptr(), size, &mut size), M6H_OK);
            buffer.pop();
            String::from_utf8(buffer).expect("UTF-8")
        }
    }

    fn answer(&self) -> Value {
        json::parse(self.text(m6h_answer).as_bytes()).expect("the answer is JSON")
    }

    fn ok(&self, code: i32) {
        assert_eq!(code, M6H_OK, "{}", self.error());
    }

    /// Lets the core finish its work and the host install what waits for it.
    fn install(&self) {
        // SAFETY: a live handle.
        unsafe {
            self.ok(m6h_pump(self.host));
            self.fake().complete();
            self.ok(m6h_pump(self.host));
        }
    }

    /// Global in the whole surface as pane 0 with `flags`.
    fn pane(&self, flags: u32) {
        // SAFETY: a live handle.
        unsafe {
            self.ok(m6h_set_pane(self.host, 0, VIEW.0, 0, 0, SIZE.0, SIZE.1, 0));
            self.ok(m6h_set_pane_flags(self.host, 0, flags));
        }
    }

    fn frame(&self) -> M6hFrame {
        let mut frame = M6hFrame::default();
        // SAFETY: a live handle and a writable row.
        self.ok(unsafe { m6h_frame(self.host, &mut frame) });
        frame
    }

    /// Confirms every submitted frame and has the host read the confirmations.
    fn confirm(&self) {
        self.fake().complete();
        let last = self.fake().submitted.len() as u64;
        assert!(self.fake().show(last));
        let (mut rows, mut count) = (vec![M6hPresented::default(); 16], 0);
        // SAFETY: `rows` holds 16 rows.
        self.ok(unsafe { m6h_read_presented(self.host, rows.as_mut_ptr(), 16, &mut count) });
    }

    /// Invokes `row`; the receipt.
    fn invoke(&self, row: &str, args: &Value) -> Result<Value, String> {
        let (args, mut job) = (args.canonical(), 0);
        // SAFETY: readable bytes and a writable job.
        let code = unsafe { m6h_invoke(self.host, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) };
        if code == M6H_OK {
            Ok(self.answer())
        } else {
            Err(self.error())
        }
    }

    /// Invokes `row`; what became of it.
    fn told(&self, row: &str, args: &Value) -> Told {
        let receipt = self.invoke(row, args)?;
        let status = member(&receipt, &["status"]);
        let code = status.get("error").or(Some(status)).and_then(|at| at.get("code")).and_then(Value::as_str);
        Ok((member(status, &["name"]).as_str().unwrap().to_owned(), code.map(str::to_owned)))
    }

    /// Previews `draft`, however long its word is; the preview's number.
    fn preview(&self, draft: Value) -> u64 {
        number(&self.draft(draft), &["job"]) as u64
    }

    fn execute(&self, preview: u64) -> Told {
        self.told("operation.execute", &json::object([("preview", Value::Int(preview as i64))]))
    }

    /// The head's digest.
    fn head(&self) -> String {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_state_digest(self.host) });
        member(&self.answer(), &["digest"]).as_str().unwrap().to_owned()
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        // SAFETY: the handle is not used again; the shim outlives it.
        unsafe {
            m6h_destroy(self.host);
            drop(Box::from_raw(self.shim));
        }
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// Whether the call was refused with `code`, by the shell or by the layer.
#[track_caller]
fn refused(told: Told, code: &str) {
    assert!(is_refused(&told, code), "{told:?}, not refused with {code}");
}

fn is_refused(told: &Told, code: &str) -> bool {
    match told {
        Ok((status, given)) => (status.as_str(), given.as_deref()) == ("refused", Some(code)),
        Err(error) => error.contains(code),
    }
}

#[track_caller]
fn committed(told: Told) {
    assert_eq!(told.map(|(status, _)| status).as_deref(), Ok("committed"));
}

// ----- P4-05: a preview counts as shown only when a confirmed frame drew it

#[test]
fn only_a_confirmed_live_preview_beside_a_reference_permits_commit() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    let preview = run.preview(letters(&[1]));
    let half = SIZE.0 / 2;
    // SAFETY: the handle and its shim are live and exclusively used here.
    unsafe {
        let slot = references::install(&mut *run.host);
        run.ok(m6h_set_pane(run.host, 0, VIEW.0, 0, 0, half, SIZE.1, 0));
        run.ok(m6h_set_pane(run.host, 1, VIEW.0, half as i32, 0, half, SIZE.1, 0));
        run.ok(m6h_set_pane_flags(run.host, 0, AFTER));
        assert!((*run.host).set_pane_reference(0, slot).is_err());
        run.ok(m6h_set_pane_flags(run.host, 0, 0));
        (*run.host).set_pane_reference(0, slot).unwrap();
        assert_eq!(m6h_set_pane_flags(run.host, 0, AFTER), M6H_E_INVALID_ARGUMENT);
        assert_eq!(run.frame().panes, 2);
        run.confirm();
        run.ok(m6h_preview_report(run.host));
        let report = run.answer();
        assert_eq!(member(&report, &["drawn", "panes"]).as_array().unwrap().len(), 1);
        refused(run.execute(preview), code::NO_FRESH_PREVIEW);
        run.ok(m6h_set_pane_flags(run.host, 1, BEFORE));
        run.frame();
        // The newly configured live pane cannot turn the previous frame into an after image.
        run.ok(m6h_set_pane_flags(run.host, 1, AFTER));
        run.confirm();
        refused(run.execute(preview), code::NO_FRESH_PREVIEW);
        run.frame();
        refused(run.execute(preview), code::NO_FRESH_PREVIEW);
        run.confirm();
        committed(run.execute(preview));
    }
}

/// Neither the one-view frame nor a composite without a preview pane draws the effect, so neither lets it commit.
#[test]
fn a_frame_without_a_preview_pane_lets_nothing_commit() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    let before = run.head();
    let preview = run.preview(letters(&[1]));
    run.frame();
    run.confirm();
    refused(run.execute(preview), code::NO_FRESH_PREVIEW);
    run.pane(0);
    assert_eq!(run.frame().panes, 1);
    run.confirm();
    refused(run.execute(preview), code::NO_FRESH_PREVIEW);
    assert_eq!(run.head(), before);
}

/// A preview pane on a hidden Local is not drawn, and a pane of the state before shows no effect.
#[test]
fn a_hidden_preview_pane_lets_nothing_commit() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    let before = run.head();
    // SAFETY: a live handle.
    unsafe {
        run.ok(m6h_open_local(run.host));
        run.install();
        let half = SIZE.0 / 2;
        let preview = run.preview(letters(&[1]));
        run.ok(m6h_set_pane(run.host, 0, VIEW.0, 0, 0, half, SIZE.1, 0));
        run.ok(m6h_set_pane(run.host, 1, LOCAL.0, half as i32, 0, half, SIZE.1, 0));
        run.ok(m6h_set_pane_flags(run.host, 1, AFTER));
        run.ok(m6h_set_view_visible(run.host, LOCAL.0, 0));
        assert_eq!(run.frame().panes, 1, "the hidden pane is not drawn");
        run.confirm();
        refused(run.execute(preview), code::NO_FRESH_PREVIEW);
        run.ok(m6h_set_view_visible(run.host, LOCAL.0, 1));
        run.ok(m6h_set_pane_flags(run.host, 1, BEFORE));
        assert_eq!(run.frame().panes, 2);
        run.confirm();
        refused(run.execute(preview), code::NO_FRESH_PREVIEW);
        assert_eq!(run.head(), before);
        run.ok(m6h_set_pane_flags(run.host, 1, AFTER));
        run.frame();
        run.confirm();
        committed(run.execute(preview));
    }
}

/// RPI.74: the solver's own view, whose picture a stage of the solver may make, never shows the preview that a commit
/// needs, and a frame with it lets nothing commit.
#[test]
fn the_own_view_takes_no_preview_and_lets_nothing_commit() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    let before = run.head();
    // SAFETY: a live handle.
    unsafe {
        run.ok(c600_shell_host::own_stage::m6h_open_own_view(run.host));
        run.install();
        let half = SIZE.0 / 2;
        let preview = run.preview(letters(&[1]));
        run.ok(m6h_set_pane(run.host, 0, VIEW.0, 0, 0, half, SIZE.1, 0));
        run.ok(m6h_set_pane(run.host, 1, OWN.0, half as i32, 0, half, SIZE.1, 0));
        for flags in [AFTER, BEFORE] {
            assert_eq!(m6h_set_pane_flags(run.host, 1, flags), M6H_E_INVALID_ARGUMENT);
        }
        assert_eq!(run.frame().panes, 2);
        run.confirm();
        refused(run.execute(preview), code::NO_FRESH_PREVIEW);
        assert_eq!(run.head(), before);
        run.ok(m6h_set_pane_flags(run.host, 0, AFTER));
        run.frame();
        run.confirm();
        committed(run.execute(preview));
        // The own view goes on with the solve: the next picture shows the state after the turn in both panes.
        run.ok(m6h_set_pane_flags(run.host, 0, 0));
        run.install();
        let next = run.frame();
        assert_eq!((next.held, next.panes), (0, 2));
    }
}

/// The window lays its panes: two with `flags` for the pair, which stand for the views `pair`, and the solver's own view
/// beside them.
fn laid(run: &Run, pair: [(u64, u32); 2]) {
    let third = SIZE.0 / 3;
    let panes = [pair[0], pair[1], (OWN.0, 0)];
    for (at, (view, flags)) in (0u32..).zip(panes) {
        // SAFETY: a live handle.
        unsafe {
            run.ok(m6h_set_pane(run.host, at, view, (at * third) as i32, 0, third, SIZE.1, 0));
            run.ok(m6h_set_pane_flags(run.host, at, flags));
        }
    }
}

/// However a preview ends, no view of the pair loses its picture while another view goes on: until the window has laid its
/// panes anew, and the new state has its picture, every frame is the last one held. That is so for the two states of a word
/// in one view, for the same preview in Global and in Local, and for a preview in one of the two alone.
#[test]
fn no_view_goes_black_while_the_own_view_goes_on() {
    /// How a preview ends, and whether a preview stands again at the end.
    type Ends = (&'static str, fn(&Run, u64), bool);
    let ends: [Ends; 6] = [
        ("a commit", |run, preview| committed(run.execute(preview)), false),
        ("a cancel", |run, preview| drop(run.told("operation.preview.cancel", &named(preview)).unwrap()), false),
        // SAFETY: a live handle.
        ("a clear", |run, _| run.ok(unsafe { m6h_preview_clear(run.host) }), false),
        ("an undo", |run, _| assert_ne!(run.post("Ctrl+KeyZ"), 0), false),
        ("a turn by a key", |run, _| assert_ne!(run.post("KeyJ"), 0), false),
        ("a new preview", |run, _| drop(run.start(letters(&[3, -7]))), true),
    ];
    let pairs =
        [[(VIEW.0, BEFORE), (VIEW.0, AFTER)], [(VIEW.0, AFTER), (LOCAL.0, AFTER)], [(VIEW.0, AFTER), (LOCAL.0, 0)]];
    for pair in pairs {
        // The ends differ in what the session does, and the pairs in what a frame would leave out.
        for (how, end, again) in ends.iter().filter(|(how, ..)| pair == pairs[0] || *how == "a commit") {
            let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
            // SAFETY: a live handle.
            unsafe {
                run.ok(m6h_open_local(run.host));
                run.ok(c600_shell_host::own_stage::m6h_open_own_view(run.host));
            }
            run.local(1);
            committed(run.told("twist.apply", &json::object([("cap", Value::Int(58)), ("rotation", Value::Int(2))])));
            run.install();
            let plain = pair.map(|(view, _)| (view, 0));
            laid(&run, plain);
            let preview = run.preview(letters(&[1]));
            laid(&run, pair);
            run.shown();
            let last = std::cell::Cell::new((0, 0));
            let views = |run: &Run| {
                let frame = run.frame();
                // A picture that stays is named as what it is: the earlier frame of the earlier state.
                let named = (frame.sequence, frame.engine_revision);
                assert!(frame.held == 0 || named == last.get(), "{how}, {pair:?}: {frame:?} after {last:?}");
                last.set(named);
                let drawn = VIEWS.with_borrow(|frames| frames.last().cloned()).expect("a frame");
                for (view, _) in pair {
                    assert!(drawn.contains(&view), "{how}, {pair:?}: the view {view} is black in {drawn:?}, {frame:?}");
                }
                frame
            };
            let shown = views(&run);
            assert_eq!((shown.held, shown.panes), (0, 3), "{how}, {pair:?}");
            end(&run, preview);
            for _ in 0..3 {
                views(&run);
                run.fake().complete();
            }
            // The window takes the panes of the preview away, one call after another, or leaves them to the new one.
            if *again {
                run.computed();
            } else {
                laid(&run, plain);
            }
            views(&run);
            run.install();
            let next = views(&run);
            assert_eq!((next.held, next.panes), (0, 3), "{how}, {pair:?}: it goes on");
        }
    }
}

/// A picture that stays is of this solve, with every view where it was: when two views change their places, when a pane is
/// moved or the window has another size, and in another solve, a view without its preview is left out of the frame, and no
/// other picture stands in its place.
#[test]
fn a_picture_that_stays_stands_for_no_other_view() {
    /// What changes between the last frame that drew the preview and its end, and whether the picture stays.
    type Ends = (&'static str, fn(&Run), bool);
    let pair = [(VIEW.0, AFTER), (LOCAL.0, AFTER)];
    let ends: [Ends; 5] = [
        ("nothing", |_| (), true),
        ("the views change their places", |run| laid(run, [(LOCAL.0, AFTER), (VIEW.0, AFTER)]), false),
        // SAFETY: a live handle.
        (
            "a smaller pane",
            |run| run.ok(unsafe { m6h_set_pane(run.host, 0, VIEW.0, 0, 0, SIZE.0 / 4, SIZE.1, 0) }),
            false,
        ),
        ("a larger window", Run::larger, false),
        ("another solve", Run::another_solve, false),
    ];
    for (what, change, stays) in ends {
        let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
        // SAFETY: a live handle.
        unsafe {
            run.ok(m6h_open_local(run.host));
            run.ok(c600_shell_host::own_stage::m6h_open_own_view(run.host));
        }
        run.local(1);
        run.install();
        run.preview(letters(&[1]));
        laid(&run, pair);
        run.shown();
        change(&run);
        // A pane that is set anew shows no preview until it is told to.
        run.flags(AFTER);
        // SAFETY: a live handle.
        run.ok(unsafe { m6h_preview_clear(run.host) });
        run.install();
        let frame = run.frame();
        let drawn = VIEWS.with_borrow(|frames| frames.last().cloned()).expect("a frame");
        let expected = if stays { (1, vec![VIEW.0, LOCAL.0, OWN.0]) } else { (0, vec![OWN.0]) };
        assert_eq!((frame.held, drawn), expected, "{what}");
    }
}

/// The frame that drew the effect counts from its confirmation, not from its submission; then one press commits, once.
#[test]
fn a_drawn_preview_commits_once_after_its_confirmation() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    let before = run.head();
    let preview = run.preview(letters(&[1, -7]));
    run.pane(AFTER);
    run.frame();
    assert_eq!(FLAGS.with_borrow(|frames| frames.last().cloned()), Some(vec![AFTER]), "the core draws the pose set");
    refused(run.execute(preview), code::NO_FRESH_PREVIEW);
    assert_eq!(run.head(), before);
    run.confirm();
    committed(run.execute(preview));
    let after = run.head();
    assert_ne!(after, before);
    refused(run.execute(preview), code::NO_FRESH_PREVIEW);
    assert_eq!(run.head(), after);
}

/// How a preview pane goes, and how it comes back.
type Way = (&'static str, fn(&Run), fn(&Run));

/// Every way the host knows of in which the preview leaves the screen: the pane it stood in is hidden, gone, another
/// pane's, outside the window, or cut to a part of the puzzle. The presentation ends with it, whether a frame
/// was drawn since, a held or a failed one too, or none; and it needs a new confirmed frame once the pane is back.
#[test]
fn a_preview_that_leaves_the_screen_is_no_longer_presented() {
    // SAFETY: a live handle, where the pane is cleared.
    let ways: [Way; 9] = [
        ("Local is hidden", |run| run.local(0), |run| run.local(1)),
        ("the pane is cleared", |run| run.ok(unsafe { m6h_clear_pane(run.host, 0) }), |run| run.only_local(AFTER)),
        ("another layout", |run| run.pane(0), |run| run.only_local(AFTER)),
        ("the state before", |run| run.flags(BEFORE), |run| run.flags(AFTER)),
        ("no preview pane", |run| run.flags(0), |run| run.flags(AFTER)),
        ("a smaller window", |run| run.window(SIZE.0 / 2), |run| run.window(SIZE.0)),
        ("a slice", |run| run.style(|style| (style.slice_mode, style.slice_shrink) = (SLICE_INSIDE, 0.5)), Run::plain),
        ("one cell's cap", |run| run.focus(1, 150, 0.968), |run| run.focus(1, 150, -1.0)),
        ("one half's chart", |run| run.focus(2, 150, 0.0), |run| run.focus(0, u32::MAX, 0.968)),
    ];
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    // SAFETY: a live handle.
    run.ok(unsafe { m6h_open_local(run.host) });
    let mut open = Vec::new();
    for ((way, goes, comes), drawn) in ways.into_iter().flat_map(|way| [(way, true), (way, false)]) {
        run.install();
        run.window(SIZE.0);
        run.local(1);
        run.plain();
        let (before, preview) = (run.head(), run.preview(letters(&[1])));
        run.only_local(AFTER);
        run.shown();
        assert_eq!(member(&run.state(), &["presented"]), &Value::Bool(true), "{way}");
        let frames = run.fake().submitted.len();
        goes(&run);
        if drawn {
            let mut frame = M6hFrame::default();
            // SAFETY: a live handle and a writable row. A pane outside the window fails the frame.
            unsafe { m6h_frame(run.host, &mut frame) };
            assert!(way != "Local is hidden" || (frame.held, frame.panes) == (1, 1), "the frame that stays: {frame:?}");
        }
        let mut told = run.execute(preview);
        if is_refused(&told, code::NO_FRESH_PREVIEW) {
            comes(&run);
            // A frame drawn meanwhile is confirmed only now, and it did not show the word.
            if run.fake().submitted.len() > frames {
                run.confirm();
            }
            told = run.execute(preview);
        }
        if !is_refused(&told, code::NO_FRESH_PREVIEW) {
            open.push(format!("{way}, a frame since: {drawn}: {told:?}"));
            continue;
        }
        assert_eq!(run.head(), before, "{way}");
        run.shown();
        committed(run.execute(preview));
    }
    assert!(open.is_empty(), "{open:#?}");
}

/// Never: a key after a click in a preview turns another cap than the one that was clicked. A pick there names the sticker
/// and the slot where that picture has it: after the whole word, or after its first letter, where a commit of just that puts
/// it, and at Before where the state has it. Partway through a letter it is in no slot.
#[test]
fn a_pick_in_a_preview_says_where_the_sticker_is_seen() {
    let slots: Vec<u32> = (0..433).step_by(9).chain((433..259_800).step_by(2_111)).collect();
    for step in [1, 2] {
        let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
        run.install();
        let all = |flags: u32, slots: &[u32]| -> Vec<(u32, u32)> {
            run.pane(flags);
            run.frame();
            slots.iter().zip(2..).map(|(&slot, x)| run.picked(slot, x)).collect()
        };
        let before = all(0, &slots);
        assert!(before.iter().zip(&slots).all(|(&(_, at), &slot)| at == slot), "a pick in the state");
        let preview = run.preview(letters(&[1, -7]));
        run.pane(AFTER);
        run.scrub(preview, step, 0.0);
        let seen = all(AFTER, &slots);
        assert!(seen.iter().zip(&before).all(|(now, was)| now.0 == was.0), "another sticker is named");
        let other = |now: &(u32, u32), was: &(u32, u32)| now.1 / 433 != was.1 / 433;
        assert!(seen.iter().zip(&before).any(|(now, was)| other(now, was)), "no sticker went to another cell");
        assert_eq!(all(BEFORE, &slots), before, "a pick at Before gives another place than the state's");
        run.pane(AFTER);
        run.scrub(preview, 1, 0.5);
        assert!(all(AFTER, &slots).iter().all(|&(_, at)| at == M6H_NONE), "a place partway through a letter");
        // The commit of the letters up to that step.
        let only = run.preview(letters(&[1, -7][..step]));
        run.pane(AFTER);
        run.shown();
        committed(run.execute(only));
        run.install();
        let there: Vec<u32> = seen.iter().map(|&(_, slot)| slot).collect();
        assert_eq!(all(0, &there), seen, "after {step} letters a sticker is not where it was seen");
    }
}

/// Never: a solver who works with a filter cannot commit. What a filter hides in the one whole view bars no commit, whether it
/// hides before the word is drawn or after; the window tells how many moved pieces it leaves out. A confirmed frame is needed
/// as without one.
#[test]
fn a_filter_that_hides_pieces_bars_no_commit() {
    for mode in [STYLE_HIDE_MARKED, STYLE_HIDE_UNMARKED] {
        for before in [true, false] {
            let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
            // SAFETY: a live handle.
            run.ok(unsafe { m6h_open_local(run.host) });
            run.install();
            run.plain();
            let hide = || run.style(|style| style.dim_mode = mode);
            if before {
                hide();
            }
            let (head, preview) = (run.head(), run.preview(letters(&[1, -7])));
            run.only_local(AFTER);
            run.frame();
            refused(run.execute(preview.clone()), code::NO_FRESH_PREVIEW);
            run.confirm();
            if !before {
                hide();
                run.frame();
            }
            assert_eq!(
                member(&run.state(), &["presented"]),
                &Value::Bool(true),
                "mode {mode}, hidden before: {before}"
            );
            committed(run.execute(preview));
            assert_ne!(run.head(), head);
        }
    }
}

/// A frame that drew the word, confirmed only after its pane left, shows nothing any more, also when the pane is back.
#[test]
fn a_late_confirmation_does_not_bring_a_hidden_preview_back() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    // SAFETY: a live handle.
    run.ok(unsafe { m6h_open_local(run.host) });
    run.install();
    let preview = run.preview(letters(&[1]));
    run.only_local(AFTER);
    run.frame();
    run.local(0);
    assert_eq!(run.frame().held, 1);
    run.local(1);
    run.confirm();
    refused(run.execute(preview), code::NO_FRESH_PREVIEW);
    run.shown();
    committed(run.execute(preview));
}

// ----- P4-05: what is drawn, and what ends a presentation

fn held() -> Uploaded {
    POSES.with_borrow(Clone::clone).expect("the core holds a pose set")
}

fn sent() -> u64 {
    SENT.with_borrow(|sent| *sent)
}

fn bits(rows: &[f32]) -> Vec<u32> {
    rows.iter().map(|row| row.to_bits()).collect()
}

/// The core holds the rotations of the word `moves` over the adopted labels, with everything it moves outlined.
#[track_caller]
fn draws(moves: &[i64]) {
    let effect = kernel().effect(&kernel().word(moves).unwrap()).unwrap();
    let (posed, held) = (rotations(&effect).posed(&exact()).unwrap(), held());
    assert!(held.index == posed.pose_index.as_i32());
    assert!((bits(&held.rows), held.lattice) == (bits(&posed.poses.as_f32()), posed.pose_lattice.as_i32()));
    assert_eq!(held.outlined.iter().filter(|&&byte| byte != 0).count(), effect.moved_pieces as usize);
}

fn named(preview: u64) -> Value {
    json::object([("preview", Value::Int(preview as i64))])
}

impl Run {
    fn state(&self) -> Value {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_preview_state(self.host) });
        self.answer()
    }

    /// How the last preview ended: its number, its state and its code.
    fn end(&self) -> (u64, String, Option<String>) {
        let state = self.state();
        let end = member(&state, &["end"]);
        let code = member(end, &["code"]).as_str().map(str::to_owned);
        (number(end, &["preview"]) as u64, member(end, &["state"]).as_str().unwrap().to_owned(), code)
    }

    fn scrub(&self, preview: u64, step: usize, phase: f32) {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_preview_scrub(self.host, preview, step as u32, phase) });
    }

    /// Local in the whole surface as the only pane, with `flags` and style slot 2.
    fn only_local(&self, flags: u32) {
        // SAFETY: a live handle.
        unsafe {
            self.ok(m6h_set_pane(self.host, 0, LOCAL.0, 0, 0, SIZE.0, SIZE.1, 2));
            self.ok(m6h_set_pane_flags(self.host, 0, flags));
        }
    }

    fn flags(&self, flags: u32) {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_set_pane_flags(self.host, 0, flags) });
    }

    fn local(&self, visible: u32) {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_set_view_visible(self.host, LOCAL.0, visible) });
    }

    fn window(&self, width: u32) {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_set_viewport(self.host, width, SIZE.1) });
    }

    /// Style slot 2 as `with` changes the style that leaves nothing out.
    fn style(&self, with: impl FnOnce(&mut Sa2ViewStyle)) {
        let mut style = Sa2ViewStyle::new();
        with(&mut style);
        // SAFETY: a live handle and a readable style.
        self.ok(unsafe { m6h_set_view_style(self.host, 2, &style) });
    }

    /// The sticker under a point where the state has `slot`, and the slot that the pick gives it.
    fn picked(&self, slot: u32, x: u32) -> (u32, u32) {
        self.fake().place(x, 20, slot as usize);
        let (mut ticket, mut out) = (0, M6hPick::default());
        // SAFETY: a live handle and writable rows.
        unsafe {
            self.ok(m6h_pick_request(self.host, x, 20, &mut ticket));
            self.fake().complete();
            self.ok(m6h_pick_poll(self.host, ticket, &mut out));
        }
        assert_eq!((out.state, out.hit), (M6H_PICK_READY, 1), "slot {slot}");
        (out.sticker, out.slot)
    }

    fn plain(&self) {
        self.style(|_| ());
    }

    /// Local's projection, its pole and the least dot product with it of a sticker that is drawn.
    fn focus(&self, projection: u32, cell: u32, cos: f32) {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_set_view_focus(self.host, LOCAL.0, projection, cell, cos, 1.0) });
    }

    /// Posts a key-down of `chord`, whose batch is away until a call needs the session, however long the key takes; the
    /// ticket.
    fn post(&self, chord: &str) -> u64 {
        let mut ticket = 0;
        // SAFETY: a live handle, readable chord bytes and a writable ticket.
        self.ok(unsafe { m6h_key_post(self.host, chord.as_ptr(), chord.len(), 0, 0, 0, 0, &mut ticket) });
        ticket
    }

    /// The next posted key's answer: its ticket, its code and its press.
    fn answered(&self) -> (u64, i32, u32) {
        let mut answer = M6hKeyAnswer::default();
        // SAFETY: a live handle and a writable answer.
        self.ok(unsafe { m6h_key_poll(self.host, &mut answer) });
        (answer.ticket, answer.code, answer.press)
    }

    /// Draws a frame and confirms it.
    fn shown(&self) {
        self.frame();
        self.confirm();
    }

    /// Waits out the settle interval that the layer names.
    fn wait(&self) {
        let left = number(&self.state(), &["remaining_ms"]) as u64;
        std::thread::sleep(std::time::Duration::from_millis(left));
    }

    /// The receipt of a preview job for `draft`, whose preview is there.
    fn draft(&self, draft: Value) -> Value {
        let receipt = self.start(draft);
        self.computed();
        receipt
    }

    /// The receipt of a preview job for `draft`, which a worker may still compute.
    fn start(&self, draft: Value) -> Value {
        self.invoke("operation.preview", &json::object([("draft", draft)])).expect("a preview job")
    }

    /// The preview that is computed now and its letters.
    fn computing(&self) -> Option<(u64, usize)> {
        let state = self.state();
        let computing = member(&state, &["computing"]);
        (computing != &Value::Null)
            .then(|| (number(computing, &["preview"]) as u64, number(computing, &["letters"]) as usize))
    }

    /// Pumps until no preview is computed any more.
    fn computed(&self) {
        while self.computing().is_some() {
            std::thread::yield_now();
            // SAFETY: a live handle.
            self.ok(unsafe { m6h_pump(self.host) });
        }
    }

    /// The typed result of the command and the request that `receipt` names.
    fn result(&self, receipt: &Value) -> Value {
        let [command, request] = ["command", "request"].map(|key| member(receipt, &[key]).as_str().unwrap());
        let (at, len) = (command.as_ptr(), command.len());
        // SAFETY: readable bytes, and a null digest has no length.
        self.ok(unsafe { m6h_job_result(self.host, at, len, request.as_ptr(), request.len(), ptr::null(), 0) });
        self.answer()
    }

    /// The newest receipt.
    fn receipt(&self) -> Value {
        // SAFETY: a live handle; the newest number is not asked for.
        self.ok(unsafe { m6h_receipts(self.host, 0, ptr::null_mut()) });
        member(&self.answer(), &["receipts"]).as_array().and_then(<[Value]>::last).expect("a receipt").clone()
    }

    /// The engine revision of the head.
    fn revision(&self) -> i64 {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_preview_report(self.host) });
        number(&self.answer(), &["head_revision"])
    }

    /// Protects `orbits` and no other, with the word that releasing one takes.
    fn protect(&self, orbits: &[i64]) {
        let orbits = Value::Array(orbits.iter().map(|&orbit| Value::Int(orbit)).collect());
        let args = json::object([("confirm", Value::Bool(true)), ("orbits", orbits)]);
        self.invoke("protection.orbit.set", &args).expect("the orbits are protected");
    }
}

/// The core gets the word's own rotations over the adopted labels and everything it moves, once; a commit ends the
/// drawing.
#[test]
fn the_word_is_drawn_from_its_own_effect_and_sent_once() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    let word = Numbers(0x600C_D4A3).word(40);
    let preview = run.preview(letters(&word));
    draws(&word);
    let before = sent();
    run.pane(AFTER);
    run.shown();
    run.shown();
    assert_eq!(sent(), before, "a frame sends nothing again");
    committed(run.execute(preview));
    run.install();
    assert_eq!(held().revision, 1, "the set belongs to the state before, so no later frame draws it");
    // SAFETY: a live handle.
    let set = unsafe { m6h_set_pane_flags(run.host, 0, AFTER) };
    assert_eq!(set, M6H_E_INVALID_ARGUMENT, "{}", run.error());
}

/// Only the newest frame counts: one at a part of the word, or partway through a letter, ends the presentation.
#[test]
fn a_part_of_the_word_is_drawn_and_does_not_count_as_shown() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    let word = Numbers(0x600C_5C2B).word(6);
    let preview = run.preview(letters(&word));
    run.pane(AFTER);
    run.shown();
    assert_eq!(member(&run.state(), &["presented"]), &Value::Bool(true));
    for first in [0, 1, 4, 5] {
        run.scrub(preview, first, 0.0);
        let held = held();
        if first == 0 {
            assert!(held.index.iter().all(|&pose| pose == held.index[0]), "no piece has moved");
        } else {
            let part = rotations(&kernel().effect(&kernel().word(&word[..first]).unwrap()).unwrap());
            assert!(held.index == part.posed(&exact()).unwrap().pose_index.as_i32(), "the first {first} letters");
        }
    }
    let before = sent();
    run.scrub(preview, 5, 0.5);
    let cap = levels::primitive(&exact(), word[5]).unwrap().grip;
    assert_eq!(PHASE.with_borrow(|held| *held), (0.5, exact().model.cap_members(cap).len()));
    assert_eq!(sent(), before, "a phase sends no poses");
    run.shown();
    refused(run.execute(preview), code::NO_FRESH_PREVIEW);
    run.scrub(preview, 6, 0.0);
    draws(&word);
    refused(run.execute(preview), code::NO_FRESH_PREVIEW);
    run.shown();
    committed(run.execute(preview));
}

/// The three ends as the window reads them, and that no ended preview commits.
#[test]
fn a_preview_that_ended_never_commits() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    let before = run.head();
    assert_eq!(member(&run.state(), &["preview"]), &Value::Null);
    let dropped = run.preview(letters(&[1]));
    run.pane(AFTER);
    run.shown();
    let first = number(&run.state(), &["sequence"]);
    run.shown();
    assert_eq!(number(&run.state(), &["sequence"]), first, "the first frame that showed it");
    run.told("operation.preview.cancel", &named(dropped)).expect("the solver drops it");
    assert_eq!(run.end(), (dropped, "dropped".to_owned(), None));
    assert!(POSES.with_borrow(Option::is_none));
    refused(run.execute(dropped), code::NO_FRESH_PREVIEW);

    // A frame that was sent before the drop and confirmed after it shows nothing.
    let late = run.preview(letters(&[2]));
    run.frame();
    // SAFETY: a live handle.
    run.ok(unsafe { m6h_preview_clear(run.host) });
    run.confirm();
    assert_eq!(run.end(), (late, "dropped".to_owned(), None));

    // A replacement of a shown preview waits out the settle interval once it is shown itself.
    let old = run.preview(letters(&[1, 2]));
    run.shown();
    let new = run.preview(letters(&[3]));
    assert!(old < new);
    assert!(run.execute(old).map(|(status, _)| status).as_deref() != Ok("committed"));
    exact(); // `draws` loads it once, which must not count as time of the press
    let since = Instant::now();
    run.shown();
    draws(&[3]);
    let mut told = run.execute(new);
    // `since` lies before the frame that showed it. A slow machine can let the interval pass before the press, which then
    // commits by right; `c600-command/tests/settle.rs` holds the exact times with a clock of its own.
    if since.elapsed() < SETTLE_DRAFT || is_refused(&told, code::PREVIEW_SETTLING) {
        refused(told, code::PREVIEW_SETTLING);
        assert_eq!(run.head(), before);
        run.wait();
        told = run.execute(new);
    }
    committed(told);
    assert_eq!(run.end(), (new, "committed".to_owned(), None));
    assert!(member(&run.state(), &["end", "event"]).as_str().is_some());
}

/// A new protection outdates the shown preview: over the same state its picture stays, the typed answer says so, and
/// the commit is refused.
#[test]
fn a_new_protection_outdates_the_preview_and_leaves_its_picture() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    let before = run.head();
    let receipt = run.draft(letters(&[1]));
    run.pane(AFTER);
    let preview = number(&receipt, &["job"]) as u64;
    run.shown();
    let fresh = run.result(&receipt);
    assert_eq!(member(&fresh, &["stale"]), &Value::Bool(false));
    let moved = member(&fresh, &["effect", "moved", "orbits"]).as_array().unwrap();
    run.protect(&[number(&moved[0], &["orbit"])]);
    assert_eq!(run.end(), (preview, "stale".to_owned(), Some(code::REVISION_CHANGED.to_owned())));
    assert_eq!(member(&run.result(&receipt), &["stale"]), &Value::Bool(true));
    draws(&[1]);
    run.shown();
    refused(run.execute(preview), code::REVISION_CHANGED);
    assert_eq!(run.head(), before);

    // Built again, the same word would move a protected orbit: drawn, told, and never committed.
    let receipt = run.draft(letters(&[1]));
    let preview = number(&receipt, &["job"]) as u64;
    let answer = run.result(&receipt);
    let protected = member(&answer, &["effect", "protected"]);
    assert_eq!(member(&answer, &["effect", "conflicts"]), protected);
    assert_eq!(protected.as_array().map(<[Value]>::len), Some(1));
    draws(&[1]);
    run.shown();
    run.wait();
    refused(run.execute(preview), "KN2:protection.orbit_would_move");
    assert_eq!(run.head(), before);
}

/// The typed answer names the session, and its effect tells the whole collateral, also of stickers no filter shows.
#[test]
fn the_typed_answer_tells_the_whole_effect() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    let word = Numbers(0x600C_7E11).word(5);
    let receipt = run.draft(letters(&word));
    let answer = run.result(&receipt);
    let effect = kernel().effect(&kernel().word(&word).unwrap()).unwrap();
    assert_eq!(member(&answer, &["type"]).as_str(), Some("preview"));
    assert!(member(&answer, &["session"]).as_str().is_some_and(|session| !session.is_empty()));
    assert!(number(&answer, &["epoch"]) >= 0);
    assert_eq!(number(&answer, &["effect", "preview"]), number(&receipt, &["job"]));
    assert_eq!(number(&answer, &["effect", "moved", "stickers"]), effect.moved_stickers() as i64);
    assert_eq!(number(&answer, &["effect", "moved", "pieces"]), effect.moved_pieces as i64);
    let rows = member(&answer, &["effect", "moved", "orbits"]).as_array().unwrap();
    let told: Vec<_> = rows.iter().map(|row| ["orbit", "stickers", "pieces"].map(|key| number(row, &[key]))).collect();
    let wanted: Vec<_> =
        effect.support.iter().map(|row| [row.orbit as i64, row.stickers as i64, row.pieces as i64]).collect();
    assert_eq!(told, wanted);
    assert_eq!(member(&answer, &["effect", "policy"]).as_str(), Some("net"));
    assert_eq!(member(&answer, &["effect", "first_refused_prefix"]), &Value::Null);
    let digest = member(&answer, &["digest"]).as_str().unwrap();
    assert_eq!(digest, c600_command::digest(member(&answer, &["value"])), "the summary's own digest");
}

/// A lost device shows nothing: the press is refused until a frame of the new device drew the word again.
#[test]
fn a_lost_device_ends_the_presentation() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    let preview = run.preview(letters(&[5, 9]));
    run.pane(AFTER);
    run.shown();
    run.fake().remove_device();
    let mut frame = M6hFrame::default();
    // SAFETY: a live handle and a writable row.
    assert_eq!(unsafe { m6h_frame(run.host, &mut frame) }, M6H_E_UNAVAILABLE);
    assert_eq!(member(&run.state(), &["presented"]), &Value::Bool(false));
    refused(run.execute(preview), code::NO_FRESH_PREVIEW);
    POSES.with_borrow_mut(|held| *held = None);
    // SAFETY: a live handle.
    run.ok(unsafe { m6h_recover(run.host) });
    run.install();
    draws(&[5, 9]);
    refused(run.execute(preview), code::NO_FRESH_PREVIEW);
    run.shown();
    run.wait();
    committed(run.execute(preview));
}

/// The same when no frame is asked for: the poll, or the press itself, finds the device gone, and the frame from before
/// counts no more, also on the device that comes back.
#[test]
fn a_device_lost_between_two_frames_ends_the_presentation() {
    for polls in [1, 0] {
        let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
        let (before, preview) = (run.head(), run.preview(letters(&[5, 9])));
        run.pane(AFTER);
        run.shown();
        run.fake().remove_device();
        for _ in 0..polls {
            // SAFETY: a live handle.
            unsafe { m6h_pump(run.host) };
        }
        refused(run.execute(preview), code::NO_FRESH_PREVIEW);
        assert_eq!(run.head(), before);
        POSES.with_borrow_mut(|held| *held = None);
        // SAFETY: a live handle.
        run.ok(unsafe { m6h_recover(run.host) });
        run.install();
        draws(&[5, 9]);
        refused(run.execute(preview), code::NO_FRESH_PREVIEW);
        run.shown();
        run.wait();
        committed(run.execute(preview));
    }
}

/// The device goes while a posted key's batch holds the session: the layer hears of it when the batch lands, after the
/// frames confirmed before, so the recovered display has to show the word again.
#[test]
fn a_device_lost_under_a_key_batch_ends_the_presentation() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    let preview = run.preview(letters(&[5, 9]));
    run.pane(AFTER);
    run.shown();
    let ticket = run.post("F9");
    run.shown();
    run.fake().remove_device();
    let mut frame = M6hFrame::default();
    // SAFETY: a live handle and a writable row.
    unsafe {
        assert_eq!(m6h_frame(run.host, &mut frame), M6H_E_UNAVAILABLE);
        run.ok(m6h_recover(run.host));
    }
    run.install();
    refused(run.execute(preview), code::NO_FRESH_PREVIEW);
    assert_eq!(run.answered(), (ticket, M6H_OK, M6H_PRESS_NONE), "the key does nothing");
    draws(&[5, 9]);
    run.shown();
    run.wait();
    committed(run.execute(preview));
}

/// The same for a pane that is hidden and back before the batch lands, when the panes no longer tell of it: the frame
/// from before counts no more, and one drawn after the pane came back does.
#[test]
fn a_pane_hidden_under_a_key_batch_ends_the_presentation() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    // SAFETY: a live handle.
    run.ok(unsafe { m6h_open_local(run.host) });
    run.install();
    let preview = run.preview(letters(&[5, 9]));
    run.only_local(AFTER);
    let under_a_batch = |again: bool| {
        run.shown();
        let ticket = run.post("F9");
        run.local(0);
        assert_eq!(run.frame().held, 1);
        run.local(1);
        if again {
            run.shown();
        }
        let told = run.execute(preview);
        assert_eq!(run.answered(), (ticket, M6H_OK, M6H_PRESS_NONE));
        told
    };
    refused(under_a_batch(false), code::NO_FRESH_PREVIEW);
    committed(under_a_batch(true));
}

/// The picture of a committed preview fails: the commit stands, the recovery brings its picture without sending the
/// command again, and a second press finds no preview.
#[test]
fn a_failed_picture_of_a_commit_recovers_without_a_second_commit() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    let preview = run.preview(letters(&[11]));
    run.pane(AFTER);
    run.shown();
    let labels: Vec<u32> = (0..exact().model.slot_piece.len() as u32).collect();
    let image = EngineImage { revision: 2, labels: &labels, pose: None, digest: [0; 32] };
    assert_eq!(run.fake().engine_adopt(&image), Ok(2), "the core refuses the host's next picture");
    committed(run.execute(preview));
    let after = run.head();
    // SAFETY: a live handle.
    unsafe {
        assert_eq!(m6h_pump(run.host), M6H_E_UNAVAILABLE);
        refused(run.execute(preview), code::NO_FRESH_PREVIEW);
        run.ok(m6h_recover(run.host));
    }
    run.install();
    assert_eq!(run.head(), after);
    assert_eq!(run.end(), (preview, "committed".to_owned(), None));
    let next = run.preview(letters(&[-11]));
    draws(&[-11]);
    run.shown();
    committed(run.execute(next));
}

/// The cut by number and letter count: a new preview of the first letters, drawn and committed as any other.
#[test]
fn the_first_letters_of_the_shown_preview_become_their_own() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    let word = Numbers(0x600C_0C07).word(7);
    let whole = run.preview(letters(&word));
    run.pane(AFTER);
    run.shown();
    run.scrub(whole, 3, 0.0);
    let cut = json::object([("preview", Value::Int(whole as i64)), ("first", Value::Int(3))]);
    let part = run.preview(json::object([("part", cut)]));
    draws(&word[..3]);
    let state = run.state();
    let origin = member(&state, &["origin"]);
    assert_eq!(
        (member(origin, &["kind"]).as_str(), number(origin, &["first"]), number(origin, &["of"])),
        (Some("part"), 3, 7)
    );
    assert_eq!(member(origin, &["from", "kind"]).as_str(), Some("typed"));
    run.shown();
    run.wait();
    committed(run.execute(part));
    assert_ne!(whole, part);
}

// ----- P4-06: a menu word with Jumble on

fn pinned() -> &'static (Menu, MenuPin) {
    static MENU: OnceLock<(Menu, MenuPin)> = OnceLock::new();
    MENU.get_or_init(|| {
        let menu = Menu::from_record(&exact(), journal().get("menu").expect("a menu")).expect("the pinned menu");
        // The digests of the pinned I_a menu's set and order.
        let set = "fddc8532b9184bd1b413c1032b5a7a305dd9fd1f10385d87ba6ec4fd06eb958c".to_owned();
        let order = "5a0429d2946fbf58b495d8f300e24a3fa164b1d9518ce4a5c3f4ef0a40625c3c".to_owned();
        (menu, MenuPin { set, order })
    })
}

fn journal() -> &'static Value {
    static JOURNAL: OnceLock<Value> = OnceLock::new();
    JOURNAL.get_or_init(|| {
        let bytes = std::fs::read(checkout().join("research/jumbling/fixtures/wj-I_a.json")).expect("the fixture");
        json::parse(&bytes).expect("the fixture is JSON")
    })
}

/// The first `n` twists of the fixture's journal, which are admissible from solved and leave the lattice.
fn twists(n: usize) -> Vec<Twist> {
    let records = member(journal(), &["journal", "records"]).as_array().unwrap();
    records[..n].iter().map(|record| Twist::from_record(&exact(), record).unwrap()).collect()
}

/// The item of the pinned menu that `twist` is.
fn item(twist: &Twist) -> u64 {
    let items = pinned().0.for_cap(&exact(), twist.grip).unwrap();
    items.iter().position(|item| item.matrix == twist.matrix).expect("an item of the menu") as u64
}

/// `word` as `jumble.word.commit` takes its letters.
fn menu_letters(word: &[Twist]) -> Value {
    let pin = &pinned().1;
    let letter = |twist: &Twist| {
        let binding = Binding {
            request: menu_request(&pin.set, &pin.order, item(twist)),
            cap: twist.grip as u32,
            operation: Operation::MenuDirect,
            menu: Some(pin.clone()),
        };
        let Value::Object(mut fields) = binding.to_json() else { panic!("a binding is an object") };
        let cap = fields.remove("cap").unwrap();
        json::object([("cap", cap), ("letter", Value::Object(fields))])
    };
    json::object([("letters", Value::Array(word.iter().map(letter).collect()))])
}

/// The pending preview is read by its number alone, on both puzzles and as the job's typed result gives it; any other number
/// has nothing. The read commits nothing and shows nothing. `preview_answers.rs` reads a preview that no receipt names.
#[test]
fn the_pending_preview_is_read_by_its_number() {
    for (puzzle, word) in
        [(M6H_PUZZLE_JUMBLE_OFF, letters(&[1, -2, 3])), (M6H_PUZZLE_JUMBLE_ON, menu_letters(&twists(4)))]
    {
        let run = Run::new(puzzle);
        let read = |id: u64| {
            // SAFETY: a live handle.
            run.ok(unsafe { m6h_preview_result(run.host, id) });
            run.answer()
        };
        assert_eq!(read(0), Value::Null, "nothing is pending");
        let receipt = run.draft(word);
        let (id, head) = (number(&receipt, &["job"]) as u64, run.head());
        let (now, typed) = (read(id), run.result(&receipt));
        for field in ["type", "stale", "value", "effect"] {
            assert_eq!(member(&now, &[field]), member(&typed, &[field]), "{field}");
        }
        assert_eq!((number(&now, &["preview"]) as u64, member(&now, &["stale"])), (id, &Value::Bool(false)));
        assert_eq!([read(id - 1), read(id + 1)], [Value::Null, Value::Null], "another number");
        assert_eq!((run.head(), member(&run.state(), &["presented"])), (head, &Value::Bool(false)), "a read is no act");
        run.protect(&[3]);
        assert_eq!(member(&read(id), &["stale"]), &Value::Bool(true), "another protection");
        run.clear();
        assert_eq!(read(id), Value::Null, "a dropped preview");
    }
}

/// A word longer than a repair is drawn as the engine's poses and commits with exactly the arguments its answer gave,
/// and only once a frame showed it.
#[test]
fn a_menu_word_is_drawn_and_commits_with_its_own_arguments() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_ON);
    let receipt = run.draft(menu_letters(&twists(8)));
    run.pane(AFTER);
    let preview = number(&receipt, &["job"]) as u64;
    let answer = run.result(&receipt);
    let args = member(&answer, &["value", "commit_args"]).clone();
    assert_eq!(number(&args, &["preview"]) as u64, preview);
    let whole = held();
    let outlined = whole.outlined.iter().filter(|&&byte| byte != 0).count() as i64;
    assert_eq!(outlined, number(&answer, &["effect", "moved", "pieces"]));
    refused(run.told("jumble.word.commit", &args), code::NO_FRESH_PREVIEW);
    run.scrub(preview, 4, 0.0);
    assert!(held().index != whole.index);
    run.scrub(preview, 4, 0.25);
    assert_eq!(PHASE.with_borrow(|held| held.0), 0.25);
    assert!(PHASE.with_borrow(|held| held.1) > 0);
    run.shown();
    refused(run.told("jumble.word.commit", &args), code::NO_FRESH_PREVIEW);
    run.scrub(preview, 8, 0.0);
    assert!(held() == whole);
    run.shown();
    let post = member(&args, &["post"]).as_str().unwrap().to_owned();
    committed(run.told("jumble.word.commit", &args));
    assert_eq!(run.head(), post);
    let receipt = run.receipt();
    let text = |path: &[&str]| member(&receipt, path).as_str().map(str::to_owned);
    assert_eq!((text(&["row"]), text(&["source"])), (Some("jumble.word.commit".into()), Some("invoke".into())));
    assert_eq!((text(&["outcome"]), text(&["after", "digest"])), (Some("committed".into()), Some(post.clone())));
    let told = member(&receipt, &["letters"]).as_array().unwrap();
    let told: Vec<_> = told.iter().map(|letter| ["cap", "item"].map(|key| number(letter, &[key]))).collect();
    let word: Vec<_> = twists(8).iter().map(|twist| [twist.grip as i64, item(twist) as i64]).collect();
    assert_eq!(told, word, "the receipt names the word's own letters, in order");
    assert_eq!(number(&receipt, &["preview"]) as u64, preview);
    let cursor = |at| number(&receipt, &["history", "mechanical", at, "cursor"]);
    assert_eq!(cursor("after"), cursor("before") + 1, "the whole word is one step");
    refused(run.told("jumble.word.commit", &args), code::REVISION_CHANGED);
    assert_eq!(run.head(), post);
}

/// K2: a pane that the solver moves while a word is shown is an action of the solve. The word still commits with the
/// arguments its answer gave, and a turn in between still refuses it.
#[test]
fn a_shown_word_commits_after_a_change_of_the_layout() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_ON);
    let layout = json::parse(br#"{"layout":{"hand1":"YWJj"}}"#).unwrap();
    let receipt = run.draft(menu_letters(&twists(8)));
    run.pane(AFTER);
    let first = member(&run.result(&receipt), &["value", "commit_args"]).clone();
    run.shown();
    assert_eq!(run.told("work.layout.set", &layout).map(|(status, _)| status).as_deref(), Ok("completed"));
    committed(run.told("jumble.word.commit", &first));
    run.install();
    assert_eq!(Some(run.head().as_str()), member(&first, &["post"]).as_str());
    refused(run.told("jumble.word.commit", &first), code::REVISION_CHANGED);
}

/// B7: a letter whose cap is blocked gives only its typed reason, with the pieces in the way; the pending preview and
/// its picture stay.
#[test]
fn a_blocked_letter_answers_its_reason_and_draws_nothing() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_ON);
    let [blocked, open] = [3, 1].map(|letter| levels::primitive(&exact(), letter).unwrap());
    let receipt = run.draft(menu_letters(&twists(8)));
    run.pane(AFTER);
    let args = member(&run.result(&receipt), &["value", "commit_args"]).clone();
    run.shown();
    committed(run.told("jumble.word.commit", &args));
    run.install();
    let pending = run.preview(menu_letters(&[open.clone()]));
    let picture = held();
    let receipt = run.draft(menu_letters(&[open, blocked.clone()]));
    let answer = run.result(&receipt);
    assert_eq!(member(&answer, &["type"]).as_str(), Some("preview_refused"));
    assert_eq!(member(&answer, &["effect"]), &Value::Null);
    let reason = member(&answer, &["value"]);
    assert_eq!(member(reason, &["code"]).as_str(), Some("KN2:input.word_blocked_prefix"));
    assert_eq!((number(reason, &["first_refused_prefix"]), number(reason, &["cap"])), (2, blocked.grip as i64));
    assert!(!member(reason, &["blocked_by"]).as_array().unwrap().is_empty());
    assert_eq!(number(&run.state(), &["preview"]) as u64, pending);
    assert!(held() == picture);
}

/// One counter: a repair takes the layer's next number, the layer's own drop ends it, and it refuses the cut. D02-01:
/// each step carries its menu row's letter, as an independent session that commits the same turns one by one names it,
/// and the whole word, one engine revision, reaches that session's poses.
#[test]
fn a_repair_is_the_layers_preview_and_commits_only_whole() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_ON);
    let before = run.preview(menu_letters(&twists(1)));
    run.pane(AFTER);
    let turned = [[0u32, 1], [0, 2], [0, 3]];
    let (assets, menu) = (checkout().join("assets"), checkout().join("research/jumbling/fixtures/wj-I_a.json"));
    let mut control =
        Turns::open(kernel(), &assets, &run.folder.join("control"), &menu, Puzzle::JumbleOn).expect("the control");
    for [cap, item] in turned {
        control.twist_letter(cap, u64::from(item)).expect("the control's turn");
    }
    // SAFETY: a live handle and three readable letters.
    run.ok(unsafe { m6h_preview_build(run.host, turned.as_ptr(), 3) });
    let built = run.answer();
    let repair = number(&built, &["id"]) as u64;
    assert!(repair > before, "{repair} follows {before}");
    let state = run.state();
    assert_eq!(number(&state, &["preview"]) as u64, repair);
    // Three turns of one cap are no row of a repair list, so their origin is the solver's own word.
    assert_eq!(member(&state, &["origin", "kind"]).as_str(), Some("typed"));
    let cut = json::object([("preview", Value::Int(repair as i64)), ("first", Value::Int(2))]);
    let refusal = run.invoke("operation.preview", &json::object([("draft", json::object([("part", cut)]))]));
    let refused_cut = match &refusal {
        Ok(receipt) => member(receipt, &["status", "name"]).as_str() == Some("refused"),
        Err(_) => true,
    };
    assert!(refused_cut, "a repair commits only as a whole");
    assert_eq!(number(&run.state(), &["preview"]) as u64, repair);
    let args = member(&built, &["commit_args"]).clone();
    assert_eq!(number(&args, &["preview"]) as u64, repair);
    let steps = member(&built, &["steps"]).as_array().unwrap();
    let letters: Vec<_> = steps.iter().map(|step| ["cap", "letter"].map(|key| member(step, &[key]))).collect();
    let sent = member(&args, &["letters"]).as_array().unwrap();
    assert_eq!(sent.iter().map(|one| ["cap", "letter"].map(|key| member(one, &[key]))).collect::<Vec<_>>(), letters);
    let menu_rows = control.committed();
    let menu_rows: Vec<_> = menu_rows.iter().map(|row| ["cap", "letter"].map(|key| member(row, &[key]))).collect();
    assert_eq!((letters.len(), &letters), (turned.len(), &menu_rows), "a step's letter differs from the menu row's");
    refused(run.told("jumble.word.commit", &args), code::NO_FRESH_PREVIEW);
    run.shown();
    let revision = run.revision();
    committed(run.told("jumble.word.commit", &args));
    run.install();
    assert_eq!(Some(run.head().as_str()), member(&built, &["after"]).as_str());
    let Head::Jumbled(exact, state) = control.head().expect("the control's head") else { panic!("Jumble on") };
    assert_eq!(run.head(), state.digest(&exact), "the word reaches the poses of the turns one by one");
    assert_eq!(run.revision(), revision + 1, "one engine revision for the whole repair");
    refused(run.told("jumble.word.commit", &args), code::REVISION_CHANGED);
    assert_eq!(run.revision(), revision + 1);
}

/// A core call that fails while a repair is scrubbed leaves no letter that the core is known to hold: what is drawn
/// then does not count as the whole repair, and the way back to the end sends the poses again. The core's calls are
/// this file's own, so the failure is too.
#[test]
fn a_failed_call_of_a_repairs_drawing_leaves_no_letter_shown() {
    for call in ["transform", "poses"] {
        let run = Run::new(M6H_PUZZLE_JUMBLE_ON);
        let turned = [[0u32, 1], [0, 2], [0, 3]];
        // SAFETY: a live handle and three readable letters.
        run.ok(unsafe { m6h_preview_build(run.host, turned.as_ptr(), 3) });
        let built = run.answer();
        let (repair, args) = (number(&built, &["id"]) as u64, member(&built, &["commit_args"]).clone());
        run.pane(AFTER);
        run.shown();
        let whole = held();
        FAILS.with_borrow_mut(|fails| *fails = call);
        // SAFETY: a live handle.
        let scrubbed = unsafe { m6h_preview_scrub(run.host, repair, 1, 0.5) };
        FAILS.with_borrow_mut(|fails| *fails = "");
        assert_eq!(scrubbed, M6H_E_CORE, "{call}");
        run.shown();
        refused(run.told("jumble.word.commit", &args), code::NO_FRESH_PREVIEW);
        let before = sent();
        run.scrub(repair, 3, 0.0);
        assert_eq!(sent(), before + 1, "{call}: the end is sent again");
        assert!(held() == whole, "{call}");
        run.shown();
        committed(run.told("jumble.word.commit", &args));
    }
}

// ----- P4: the preview of a long word on its worker

/// The letters of a word that the worker computes, and the letter at which a test holds it in the middle.
const LONG: usize = 24;
const MIDDLE: usize = 9;

/// Tells its channel when its thread ends.
struct Leaves(Sender<()>);

impl Drop for Leaves {
    fn drop(&mut self) {
        let _ = self.0.send(());
    }
}

thread_local! {
    static LEAVES: RefCell<Option<Leaves>> = const { RefCell::new(None) };
}

/// The test's hold on the worker of a session's long previews. Once armed, the worker stops at the next step that
/// `holds` names, and does nothing until the test lets it go on, or until the session's end waits for it and has told
/// it to stop. So nothing here depends on how fast either side is: a call of the host's that waited for the worker
/// would never return.
struct Hand {
    armed: Arc<AtomicBool>,
    reached: Receiver<()>,
    go: Sender<()>,
    left: Receiver<()>,
    /// How many letters and pictures the worker has begun since it was held.
    more: Arc<AtomicUsize>,
    ran_out: Arc<AtomicBool>,
}

impl Drop for Hand {
    fn drop(&mut self) {
        clock::assert_held(&self.ran_out);
    }
}

impl Hand {
    fn on(run: &Run, holds: fn(PreviewStep) -> bool) -> Hand {
        Hand::with(run, holds, || ())
    }

    /// [`Hand::on`], where the worker does `then` once it goes on.
    fn with(run: &Run, holds: fn(PreviewStep) -> bool, then: fn()) -> Hand {
        let ((arrive, reached), (go, wait), (leave, left)) = (channel(), channel(), channel());
        let (armed, wait) = (Arc::new(AtomicBool::new(false)), Mutex::new(wait));
        let (arms, ran_out) = (Arc::clone(&armed), Arc::new(AtomicBool::new(false)));
        let (late, lets) = (Arc::clone(&ran_out), go.clone());
        let more = Arc::new(AtomicUsize::new(0));
        let begun = Arc::clone(&more);
        let watch = move |step: PreviewStep| {
            if step == PreviewStep::Ends {
                let _ = lets.send(());
                return;
            }
            LEAVES.with_borrow_mut(|leaves| _ = leaves.get_or_insert_with(|| Leaves(leave.clone())));
            if holds(step) && arms.swap(false, Ordering::SeqCst) {
                begun.store(0, Ordering::SeqCst);
                let _ = arrive.send(());
                let _ = wait.lock().map(|wait| clock::hold(&wait, &late));
                then();
            } else if !matches!(step, PreviewStep::Done(_)) {
                begun.fetch_add(1, Ordering::SeqCst);
            }
        };
        // SAFETY: a live handle between two calls.
        unsafe { &mut *run.host }.watch_previews(Arc::new(watch));
        Hand { armed, reached, go, left, more, ran_out }
    }

    /// Starts the preview of `draft`, whose word is long, and returns once the worker is held; the preview's number.
    fn hold(&self, run: &Run, draft: Value) -> u64 {
        self.armed.store(true, Ordering::SeqCst);
        let receipt = run.start(draft);
        let id = number(&receipt, &["job"]) as u64;
        assert_eq!(run.computing().map(|(id, _)| id), Some(id), "the call left the word to the worker");
        clock::recv_before(&self.reached, "the worker comes to the step");
        id
    }

    fn go(&self) {
        clock::assert_held(&self.ran_out);
        self.go.send(()).expect("the worker waits");
    }

    /// How many threads of the worker's have ended since the last call.
    fn left(&self) -> usize {
        self.left.try_iter().count()
    }

    /// The session has ended with the worker held: its thread is gone, and it did nothing of what was left of its job.
    #[track_caller]
    fn stopped(&self) {
        assert_eq!((self.left(), self.more.load(Ordering::SeqCst)), (1, 0), "a thread or a word goes on");
    }
}

/// `n` letters that turn from solved, and after any turn of cap 0.
fn long(jumble: bool, n: usize) -> Value {
    if !jumble {
        return letters(&Numbers(0x600C_10D6).word(n));
    }
    let items = pinned().0.for_cap(&exact(), 0).unwrap();
    menu_letters(&(0..n).map(|i| items[1 + i * 7 % (items.len() - 1)].clone()).collect::<Vec<_>>())
}

impl Run {
    /// Presses and releases `chord`; what the press did.
    fn press(&self, chord: &str) -> u32 {
        let mut key = M6hKey::default();
        // SAFETY: a live handle, readable chord bytes and a writable row.
        unsafe {
            self.ok(m6h_key_down(self.host, chord.as_ptr(), chord.len(), 0, &mut key));
            self.ok(m6h_key_up(self.host, chord.as_ptr(), chord.len()));
        }
        key.press
    }

    fn cross(&self, row: &str) {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_state_digest(self.host) });
        let revision = self.receipt();
        committed(self.told(row, &json::object([("revision", member(&revision, &["after"]).clone())])));
    }

    /// The receipt of the preview command whose job is `job`.
    fn receipt_of(&self, job: u64) -> Value {
        // SAFETY: a live handle; the newest number is not asked for.
        self.ok(unsafe { m6h_receipts(self.host, 0, ptr::null_mut()) });
        let answer = self.answer();
        let receipts = member(&answer, &["receipts"]).as_array().expect("receipts");
        let of = |receipt: &&Value| {
            member(receipt, &["row"]).as_str() == Some("operation.preview")
                && member(receipt, &["job"]).as_i64() == Some(job as i64)
        };
        receipts.iter().rev().find(of).expect("the preview's receipt").clone()
    }

    fn clear(&self) {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_preview_clear(self.host) });
    }

    /// Shows a first short preview in a pane of its own; its number.
    fn first(&self, jumble: bool) -> u64 {
        let id = self.preview(long(jumble, 1));
        self.pane(AFTER);
        self.shown();
        id
    }

    /// Shows preview `id` and commits it, with the commit key or, for a menu word, with its own arguments; then takes
    /// the word back.
    fn commits(&self, id: u64, jumble: bool, what: &str) {
        let head = self.head();
        self.shown();
        self.wait();
        if jumble {
            let args = member(&self.result(&self.receipt_of(id)), &["value", "commit_args"]).clone();
            committed(self.told("jumble.word.commit", &args));
        } else {
            assert_eq!(self.press("Ctrl+Enter"), M6H_PRESS_OTHER, "{what}: {}", self.receipt().canonical());
        }
        self.install();
        assert_ne!(self.head(), head, "{what}");
        assert_eq!(self.press("Ctrl+KeyZ"), M6H_PRESS_OTHER, "{what}");
        self.install();
        assert_eq!(self.head(), head, "{what}");
    }

    /// Nothing is left of what was computed: a short word is previewed in the call, and commits.
    fn goes_on(&self, jumble: bool, what: &str) {
        self.clear();
        assert_eq!(self.computing(), None, "{what}");
        let id = number(&self.start(long(jumble, SHORT_WORD)), &["job"]) as u64;
        assert_eq!(number(&self.state(), &["preview"]) as u64, id, "{what}: it is there in the call");
        self.commits(id, jumble, what);
    }
}
/// What happens in the window while a long word's preview is computed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    Nothing,
    /// The view turns, and frames are drawn and confirmed.
    Frames,
    /// The commit key, over the older preview that is still on the screen.
    CommitKey,
    TurnKey,
    PostedTurnKey,
    Undo,
    Cross,
    Protect,
    Shorter,
    Longer,
    CancelKey,
    Clear,
    Stop,
}

const ACTS: [Act; 13] = [
    Act::Nothing,
    Act::Frames,
    Act::CommitKey,
    Act::TurnKey,
    Act::PostedTurnKey,
    Act::Undo,
    Act::Cross,
    Act::Protect,
    Act::Shorter,
    Act::Longer,
    Act::CancelKey,
    Act::Clear,
    Act::Stop,
];

fn at_start(step: PreviewStep) -> bool {
    matches!(step, PreviewStep::Letter(_, 0))
}

fn at_middle(step: PreviewStep) -> bool {
    matches!(step, PreviewStep::Letter(_, MIDDLE))
}

fn at_drawing(step: PreviewStep) -> bool {
    matches!(step, PreviewStep::Drawing(_))
}

fn at_end(step: PreviewStep) -> bool {
    matches!(step, PreviewStep::Done(_))
}

/// Everything goes on while the worker is held at its first letter, between two letters, before the picture and before
/// it answers. A preview that nothing outdated arrives with its picture and commits once it was shown; one that was
/// ended never appears, whatever its worker still sends.
fn everything_goes_on_beside_a_computation(puzzle: u32, jumble: bool) {
    for (moment, holds) in [at_start, at_middle, at_drawing, at_end].into_iter().enumerate() {
        let run = Run::new(puzzle);
        let hand = Hand::on(&run, holds);
        run.first(jumble);
        let solved = run.head();
        for act in ACTS {
            let what = format!("Jumble {jumble}, {act:?} at moment {moment}");
            if act == Act::Undo {
                assert_eq!(run.press("KeyJ"), M6H_PRESS_COMMITTED, "{what}");
                run.install();
            }
            let old = run.preview(long(jumble, 1));
            run.shown();
            let (head, drawn) = (run.head(), held());
            let id = hand.hold(&run, long(jumble, LONG));
            assert_eq!(run.computing(), Some((id, LONG)), "{what}");
            assert_eq!(number(&run.state(), &["preview"]) as u64, old, "{what}: the older one stays");

            let newer = run.act(act, id, jumble, &what);
            let survives = matches!(act, Act::Nothing | Act::Frames | Act::CommitKey);
            assert_eq!(
                run.computing(),
                newer.or(survives.then_some((id, LONG))).filter(|&(_, n)| n > SHORT_WORD),
                "{what}"
            );
            let moves = matches!(act, Act::TurnKey | Act::PostedTurnKey | Act::Undo | Act::Cross);
            assert_eq!(run.head() != head, moves, "{what}");
            hand.go();
            run.computed();

            let receipt = run.receipt_of(id);
            let status = member(&receipt, &["status"]).as_str();
            if survives {
                assert_eq!(status, Some("completed"), "{what}");
                assert_eq!(number(&run.state(), &["preview"]) as u64, id, "{what}");
                assert!(held() != drawn, "{what}: the new word is drawn");
                if !jumble {
                    draws(&Numbers(0x600C_10D6).word(LONG));
                }
                let whole = held();
                run.scrub(id, 0, 0.0);
                run.scrub(id, LONG, 0.0);
                assert!(held() == whole, "{what}: the worker's picture is the frame thread's");
                if act == Act::Nothing {
                    run.commits(id, jumble, &what);
                }
            } else {
                assert_eq!(status, Some("cancelled"), "{what}: {}", receipt.canonical());
                // Its result comes back before the one of this next word, and changes nothing.
                let next = run.preview(long(jumble != (act == Act::Cross), LONG + 1));
                assert_eq!(number(&run.state(), &["preview"]) as u64, next, "{what}");
            }
            match act {
                Act::Protect => run.protect(&[]),
                Act::Cross if jumble => run.cross("jumble.on"),
                Act::Cross => run.cross("jumble.off"),
                Act::TurnKey | Act::PostedTurnKey => assert_eq!(run.press("Ctrl+KeyZ"), M6H_PRESS_OTHER),
                _ => {}
            }
            run.install();
            assert_eq!(run.head(), solved, "{what}");
            run.goes_on(jumble, &what);
        }
        assert_eq!(hand.left(), 0, "one thread computes them all");
        let mut pass = 0;
        // SAFETY: a live handle and a writable flag.
        run.ok(unsafe { m6h_close_session(run.host, 0, &mut pass) });
        assert_eq!(hand.left(), 1, "the close leaves no thread");
    }
}

#[test]
fn the_window_goes_on_while_a_long_word_is_computed() {
    everything_goes_on_beside_a_computation(M6H_PUZZLE_JUMBLE_OFF, false);
}

#[test]
fn the_window_goes_on_while_a_long_menu_word_is_computed() {
    everything_goes_on_beside_a_computation(M6H_PUZZLE_JUMBLE_ON, true);
}

impl Run {
    /// Does `act` while the worker is held with preview `id`; a newer preview and its letters.
    fn act(&self, act: Act, id: u64, jumble: bool, what: &str) -> Option<(u64, usize)> {
        match act {
            Act::Nothing => {}
            Act::Frames => {
                for turn in [[0., 1., 0., 0., -1., 0., 0., 0.], [1., 0., 0., 0., 0., 1., 0., 0.]] {
                    let mut camera = [0f32; 16];
                    camera[..8].copy_from_slice(&turn);
                    (camera[10], camera[15]) = (1., 1.);
                    // SAFETY: a live handle and 16 readable floats.
                    self.ok(unsafe { m6h_set_camera(self.host, camera.as_ptr()) });
                    self.shown();
                }
                assert_eq!(member(&self.state(), &["presented"]), &Value::Bool(true), "{what}: the older one is shown");
            }
            Act::CommitKey => {
                assert_eq!(self.press("Ctrl+Enter"), M6H_PRESS_NONE, "{what}");
                let receipt = self.receipt();
                let [code, message] = ["code", "message"].map(|key| member(&receipt, &[key]).as_str());
                assert_eq!(code, Some(code::NO_FRESH_PREVIEW), "{what}: {}", receipt.canonical());
                let why = format!("the preview of {LONG} turns is still being computed");
                assert!(message.is_some_and(|message| message.contains(&why)), "{what}: {message:?}");
            }
            Act::TurnKey => assert_eq!(self.press("KeyJ"), M6H_PRESS_COMMITTED, "{what}"),
            Act::PostedTurnKey => {
                let ticket = self.post("KeyJ");
                let answer = loop {
                    match self.answered() {
                        (0, ..) => std::thread::yield_now(),
                        answer => break answer,
                    }
                };
                assert_eq!(answer, (ticket, M6H_OK, M6H_PRESS_COMMITTED), "{what}");
                // SAFETY: a live handle and readable chord bytes.
                self.ok(unsafe { m6h_key_up(self.host, b"KeyJ".as_ptr(), 4) });
            }
            Act::Undo => assert_eq!(self.press("Ctrl+KeyZ"), M6H_PRESS_OTHER, "{what}"),
            Act::Cross => self.cross(if jumble { "jumble.off" } else { "jumble.on" }),
            Act::Protect => self.protect(&[3]),
            Act::Shorter => {
                let newer = number(&self.start(long(jumble, SHORT_WORD)), &["job"]) as u64;
                assert_eq!(number(&self.state(), &["preview"]) as u64, newer, "{what}: it is there in the call");
                return Some((newer, SHORT_WORD));
            }
            Act::Longer => {
                let newer = number(&self.start(long(jumble, LONG - 1)), &["job"]) as u64;
                return Some((newer, LONG - 1));
            }
            Act::CancelKey => assert_eq!(self.press("Ctrl+Shift+Backspace"), M6H_PRESS_NONE, "{what}"),
            Act::Clear => {
                self.clear();
                assert_eq!(member(&self.state(), &["preview"]), &Value::Null, "{what}: both are gone");
            }
            Act::Stop => {
                let args = json::object([("job", Value::Int(id as i64))]);
                assert_eq!(self.told("job.stop", &args).map(|told| told.0).as_deref(), Ok("completed"), "{what}");
            }
        }
        None
    }

    /// Opens a new session of `puzzle` in place of the one that has ended.
    fn next_session(&self, puzzle: Puzzle) {
        let folder = self.folder.join("next");
        let (assets, menu) = (checkout().join("assets"), checkout().join("research/jumbling/fixtures/wj-I_a.json"));
        // SAFETY: a live handle between two calls.
        let host = unsafe { &mut *self.host };
        let gate = host.gate().expect("the kernel check");
        let opening = Opening {
            kernel: kernel(),
            exact: Box::new(|| load_exact(&assets)),
            folder: &folder,
            menu_file: &menu,
            overlay: None,
            gate: &gate,
            disk: None,
        };
        let turns = Turns::create(opening, puzzle).expect("a new session");
        host.start_session(turns, &folder).expect("the new session is the host's");
        self.install();
    }
}

/// A session that ends, or makes way for another, while its long preview is computed takes the worker with it. The next
/// one starts with none, gives its previews the same numbers and gets nothing of the old one's.
#[test]
fn a_session_that_ends_takes_the_computation_with_it() {
    for (puzzle, jumble) in [(Puzzle::JumbleOff, false), (Puzzle::JumbleOn, true)] {
        for holds in [at_start, at_middle, at_drawing, at_end] {
            for closes in [true, false] {
                let run = Run::new(if jumble { M6H_PUZZLE_JUMBLE_ON } else { M6H_PUZZLE_JUMBLE_OFF });
                run.first(jumble);
                let hand = Hand::on(&run, holds);
                let id = hand.hold(&run, long(jumble, LONG));
                let head = run.head();
                assert_eq!(hand.left(), 0);
                if closes {
                    let mut pass = 0;
                    // SAFETY: a live handle and a writable flag.
                    run.ok(unsafe { m6h_close_session(run.host, 0, &mut pass) });
                    hand.stopped();
                    continue;
                }
                // SAFETY: a live handle between two calls.
                unsafe { &mut *run.host }.retire_session().expect("the session ends");
                hand.stopped();
                assert_eq!(member(&run.receipt_of(id), &["status"]).as_str(), Some("cancelled"));
                run.next_session(puzzle);
                assert_eq!((run.head(), run.computing()), (head, None));
                assert_eq!(member(&run.state(), &["preview"]), &Value::Null);
                run.first(jumble);
                assert_eq!(run.preview(long(jumble, LONG - 1)), id, "the numbers begin again");
                run.goes_on(jumble, "another session");
            }
        }
    }
}

/// A worker that panics fails that preview alone, with the reason; so does a thread that is lost, and the next long
/// word gets another one. A picture that panics leaves a preview that is not drawn, is told once and never commits.
#[test]
fn a_worker_that_panics_fails_one_preview() {
    for (holds, panicked) in [(at_middle as fn(PreviewStep) -> bool, true), (at_end, false)] {
        let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
        let old = run.first(false);
        let hand = Hand::with(&run, holds, || panic!("the test's own panic on the worker"));
        let id = hand.hold(&run, long(false, LONG));
        hand.go();
        run.computed();
        let receipt = run.receipt_of(id);
        let [status, code, message] = ["status", "code", "message"].map(|key| member(&receipt, &[key]).as_str());
        assert_eq!((status, code), (Some("failed"), Some(code::ENGINE_LOST)), "{}", receipt.canonical());
        let why = if panicked { "computation panicked" } else { "thread that computed the preview ended" };
        assert!(message.is_some_and(|message| message.contains(why)), "{message:?}");
        assert_eq!(hand.left(), usize::from(!panicked));
        assert_eq!(number(&run.state(), &["preview"]) as u64, old, "the older one stays");
        run.preview(long(false, LONG));
        draws(&Numbers(0x600C_10D6).word(LONG));
        run.goes_on(false, "after a panic");
    }

    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    run.first(false);
    let hand = Hand::with(&run, at_drawing, || panic!("the test's own panic on the worker"));
    let id = hand.hold(&run, long(false, LONG));
    hand.go();
    while run.computing().is_some() {
        std::thread::yield_now();
        // SAFETY: a live handle. The pump that takes the picture in tells of it.
        if unsafe { m6h_pump(run.host) } != M6H_OK {
            assert!(run.error().contains("the preview's drawing panicked"), "{}", run.error());
        }
    }
    assert_eq!(member(&run.receipt_of(id), &["status"]).as_str(), Some("completed"));
    assert_eq!(run.frame().held, 1, "there is nothing to show");
    refused(run.execute(id), code::NO_FRESH_PREVIEW);
    run.preview(long(false, LONG));
    draws(&Numbers(0x600C_10D6).word(LONG));
    run.goes_on(false, "after a panic");
}

/// Times in milliseconds of repeated calls of one kind.
#[derive(Default)]
struct Times(Vec<f64>);

impl Times {
    fn of<T>(&mut self, work: impl FnOnce() -> T) -> T {
        let start = std::time::Instant::now();
        let done = work();
        self.0.push(start.elapsed().as_secs_f64() * 1e3);
        done
    }

    /// The smallest and the middle one, since other programs run on the computer too.
    fn told(mut self) -> String {
        self.0.sort_by(f64::total_cmp);
        let Some(least) = self.0.first() else { return "-".to_owned() };
        format!("{least:.2}/{:.2}", self.0[self.0.len() / 2])
    }
}

/// A word whose letters turn many caps, as the pinned menu names them with Jumble on.
fn many_caps(numbers: &mut Numbers, jumble: bool, n: usize) -> Value {
    let word = numbers.word(n);
    if !jumble {
        return letters(&word);
    }
    menu_letters(&word.iter().map(|&letter| levels::primitive(&exact(), letter).unwrap()).collect::<Vec<_>>())
}

/// Not a check: how long the parts of one preview take, by letters. Run it alone in a release build. The hand-over is a
/// copy into the fake core, and `call` is the whole press until the preview is there.
#[test]
#[ignore = "a measurement"]
fn the_time_of_a_preview_by_letters() {
    let (kernel, exact) = (kernel(), exact());
    let (assets, menu) = (checkout().join("assets"), checkout().join("research/jumbling/fixtures/wj-I_a.json"));
    let mut numbers = Numbers(0x600C_71BE);
    let mut first = Times::default();
    let word = kernel.word(&numbers.word(500)).unwrap();
    first.of(|| rotations(&kernel.effect(&word).unwrap()).posed(&exact).unwrap());
    println!("the first long word: {:.2} ms; then the smallest and the middle of 15", first.0[0]);
    let (off, on) = ((M6H_PUZZLE_JUMBLE_OFF, Puzzle::JumbleOff), (M6H_PUZZLE_JUMBLE_ON, Puzzle::JumbleOn));
    for (mode, (puzzle, at)) in [("off", off), ("on, one cap", on), ("on, many caps", on)] {
        let run = Run::new(puzzle);
        let mut turns = Turns::open(kernel.clone(), &assets, &run.folder.join("layer"), &menu, at).unwrap();
        for n in [1usize, 2, 3, 4, 5, 6, 100, 500] {
            if (n, mode) == (500, "on, many caps") {
                break;
            }
            let mut times: [Times; 6] = Default::default();
            for _ in 0..15 {
                let draft = if mode == "off" {
                    let word = numbers.word(n);
                    let effect = times[2].of(|| kernel.effect(&kernel.word(&word).unwrap()).unwrap());
                    let found = times[3].of(|| rotations(&effect));
                    times[4].of(|| (found.mask(), found.posed(&exact).unwrap()));
                    letters(&word)
                } else if mode == "on, one cap" {
                    long(true, n)
                } else {
                    many_caps(&mut numbers, true, n)
                };
                let args = json::object([("draft", draft.clone())]);
                times[0].of(|| turns.invoke("operation.preview", args).unwrap());
                times[1].of(|| turns.run_jobs().unwrap());
                assert!(turns.pending().is_some());
                times[5].of(|| run.preview(draft));
            }
            let names = ["admission", "layer's job", "effect", "rotations", "poses", "call"];
            let parts: Vec<_> =
                names.iter().zip(times).map(|(name, times)| format!("{name} {}", times.told())).collect();
            println!("jumble {mode}, {n} letters, ms: {}", parts.join(", "));
        }
    }
}

/// Not a check: the frame thread's calls while the preview of 500 letters is computed, over another one that long, which
/// ends when the new one lands. Run it alone in a release build. A frame here is the host's part of it, over the fake
/// core; `longest frame` is the longest of one computation, the landing among them.
#[test]
#[ignore = "a measurement"]
fn the_frame_threads_longest_call_beside_a_long_preview() {
    let mut numbers = Numbers(0x600C_F4A3);
    for (mode, puzzle, jumble, caps) in [
        ("off", M6H_PUZZLE_JUMBLE_OFF, false, true),
        ("on, one cap", M6H_PUZZLE_JUMBLE_ON, true, false),
        ("on, many caps", M6H_PUZZLE_JUMBLE_ON, true, true),
    ] {
        let run = Run::new(puzzle);
        run.first(jumble);
        let mut word = || if caps { many_caps(&mut numbers, jumble, 500) } else { long(jumble, 500) };
        let names = [
            "press",
            "longest frame",
            "landing",
            "state",
            "typed answer",
            "arrives after",
            "turn",
            "turn beside",
            "jobs",
        ];
        let mut times: [Times; 9] = Default::default();
        for _ in 0..9 {
            times[6].of(|| run.press("KeyJ"));
            run.press("Ctrl+KeyZ");
            run.install();
            run.start(word());
            times[7].of(|| run.press("KeyJ"));
            assert_eq!(run.computing(), None, "the turn ended it");
            run.press("Ctrl+KeyZ");
            run.install();

            run.preview(word());
            run.shown();
            let (row, args) = ("operation.preview", json::object([("draft", word())]).canonical());
            let (start, mut job) = (std::time::Instant::now(), 0);
            // SAFETY: a live handle, readable bytes and a writable job.
            run.ok(times[0]
                .of(|| unsafe { m6h_invoke(run.host, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) }));
            let receipt = run.answer();
            let (mut frames, mut states) = (Times::default(), Times::default());
            while states.of(|| run.computing()).is_some() {
                std::thread::sleep(std::time::Duration::from_millis(2));
                frames.of(|| run.frame());
                run.confirm();
            }
            times[5].0.push(start.elapsed().as_secs_f64() * 1e3);
            times[2].0.push(*frames.0.last().expect("a frame took it in"));
            for (at, calls) in [(1, frames), (3, states)] {
                times[at].0.push(calls.0.into_iter().fold(0.0, f64::max));
            }
            let [command, request] = ["command", "request"].map(|key| member(&receipt, &[key]).as_str().unwrap());
            let (at, len, digest) = (command.as_ptr(), command.len(), ptr::null());
            // SAFETY: readable bytes, and a null digest has no length.
            run.ok(times[4]
                .of(|| unsafe { m6h_job_result(run.host, at, len, request.as_ptr(), request.len(), digest, 0) }));
            // SAFETY: a live handle.
            run.ok(times[8].of(|| unsafe { m6h_jobs(run.host) }));
        }
        let parts: Vec<_> = names.iter().zip(times).map(|(name, times)| format!("{name} {}", times.told())).collect();
        println!("jumble {mode}, 500 letters, ms: {}", parts.join(", "));
    }
}

// ----- K2, gap package 15: a check of the draft on its thread

/// The letters of a word that no frame may wait for.
const LONGEST: usize = 10_000;

fn at_the_last_letter(step: PreviewStep) -> bool {
    matches!(step, PreviewStep::Check(letter) if letter + 1 == LONGEST)
}

impl Run {
    /// The draft is a word of `n` letters.
    fn drafts(&self, n: usize) {
        let word = letters(&Numbers(0x600C_C8EC).word(n));
        let args = json::object([("phase", Value::String("Core".to_owned())), ("word", word)]);
        self.invoke("operation.phase.edit", &args).expect("the draft is edited");
    }

    /// Asks for a check of the draft; the receipt of its job.
    fn checks(&self) -> Value {
        let revision = member(&self.receipt(), &["after"]).clone();
        let draft = json::object([("record", Value::String("solving/draft".to_owned()))]);
        let fields = Value::Array(vec![Value::String("net".to_owned())]);
        let args = [("draft", draft), ("snapshot", revision), ("fields", fields), ("max_chunk", Value::Int(1_000))];
        let receipt = self.invoke("operation.check", &json::object(args)).expect("a check");
        assert_eq!(member(&receipt, &["status", "name"]).as_str(), Some("running"), "{}", receipt.canonical());
        assert!(self.checking().is_some(), "the call computed the check itself");
        receipt
    }

    /// The live check, as the window reads it: whether it runs, and its progress.
    fn checking(&self) -> Option<(String, i64, i64)> {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_jobs(self.host) });
        let answer = self.answer();
        let jobs = member(&answer, &["jobs"]).as_array().expect("jobs");
        let job = jobs.iter().find(|job| member(job, &["row"]).as_str() == Some("operation.check"))?;
        let state = member(job, &["state"]).as_str().expect("a state").to_owned();
        Some((state, number(job, &["progress", "done"]), number(job, &["progress", "total"])))
    }

    fn checked(&self) {
        while self.checking().is_some() {
            std::thread::yield_now();
            // SAFETY: a live handle.
            self.ok(unsafe { m6h_pump(self.host) });
        }
    }

    /// The last receipt of the command that `sent` started: its status, code and message.
    fn ended(&self, sent: &Value) -> [Option<String>; 3] {
        // SAFETY: a live handle; the newest number is not asked for.
        self.ok(unsafe { m6h_receipts(self.host, 0, ptr::null_mut()) });
        let answer = self.answer();
        let receipts = member(&answer, &["receipts"]).as_array().expect("receipts");
        let of = |receipt: &&Value| member(receipt, &["command"]) == member(sent, &["command"]);
        let receipt = receipts.iter().rev().find(of).expect("the check's receipt");
        ["status", "code", "message"].map(|key| member(receipt, &[key]).as_str().map(str::to_owned))
    }

    fn stale(&self, sent: &Value) -> bool {
        member(&self.result(sent), &["stale"]) == &Value::Bool(true)
    }
}

/// Never: a frame waits for a word of 10,000 letters. The worker stands before the last letter while the window draws,
/// reads the job and previews a word of its own, whose picture is there in the call.
#[test]
fn no_frame_waits_for_a_check_of_a_long_word() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    let shown = run.first(false);
    run.drafts(LONGEST);
    let hand = Hand::on(&run, at_the_last_letter);
    hand.armed.store(true, Ordering::SeqCst);
    let sent = run.checks();
    clock::recv_before(&hand.reached, "the worker comes to the last letter");
    let runs = Some(("running".to_owned(), 9_000, LONGEST as i64));
    for _ in 0..3 {
        run.frame();
        run.confirm();
        assert_eq!(run.checking(), runs);
    }
    assert_eq!(number(&run.state(), &["preview"]) as u64, shown, "a check ended the preview");
    let next = run.preview(long(false, SHORT_WORD));
    assert_ne!(next, shown);
    assert_eq!((run.checking(), run.computing()), (runs, None), "a preview ended the check");
    hand.go();
    run.checked();
    let result = run.result(&sent);
    assert_eq!(member(&result, &["type"]).as_str(), Some("check"), "{}", result.canonical());
    assert_eq!(member(&result, &["value", "verdict"]).as_str(), Some("clear"));
    assert_eq!((number(&result, &["value", "letters"]), run.stale(&sent)), (LONGEST as i64, false));
    assert_eq!(number(&run.state(), &["preview"]) as u64, next, "a check that landed took the preview's place");

    // Whatever it was made from: a lock and its release leave it stale, though all is as it was.
    run.protect(&[7]);
    assert!(run.stale(&sent), "a check outlived a lock");
    run.protect(&[]);
    assert!(run.stale(&sent), "a check came back with the lock's release");
}

/// A check that is stopped ends at its next letter, and a session that ends takes the thread with it.
#[test]
fn a_check_stops_and_ends_with_its_session() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    run.drafts(LONGEST);
    let hand = Hand::on(&run, |step| matches!(step, PreviewStep::Check(MIDDLE)));
    hand.armed.store(true, Ordering::SeqCst);
    let sent = run.checks();
    clock::recv_before(&hand.reached, "the worker comes to the letter");
    let mut ended = 0;
    // SAFETY: a live handle and a writable flag.
    run.ok(unsafe { m6h_job_cancel(run.host, M6H_JOB_SESSION, number(&sent, &["job"]) as u64, &mut ended) });
    assert_eq!((ended, run.checking()), (1, None));
    assert_eq!(run.ended(&sent)[0].as_deref(), Some("cancelled"));
    hand.go();
    hand.armed.store(true, Ordering::SeqCst);
    run.checks();
    clock::recv_before(&hand.reached, "the next check takes the worker over");
    assert_eq!(run.checking().map(|(state, ..)| state).as_deref(), Some("running"));
    assert_eq!(hand.left(), 0);
    let mut pass = 0;
    // SAFETY: a live handle and a writable flag.
    run.ok(unsafe { m6h_close_session(run.host, 0, &mut pass) });
    hand.stopped();
}

/// A worker that panics fails that check alone, with the reason, and the next one is computed.
#[test]
fn a_check_that_panics_fails_alone() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    run.drafts(LONG);
    let at = |step| matches!(step, PreviewStep::Check(MIDDLE));
    let hand = Hand::with(&run, at, || panic!("the test's own panic on the worker"));
    hand.armed.store(true, Ordering::SeqCst);
    let sent = run.checks();
    clock::recv_before(&hand.reached, "the worker comes to the letter");
    hand.go();
    run.checked();
    let [status, code, message] = run.ended(&sent);
    assert_eq!((status.as_deref(), code.as_deref()), (Some("failed"), Some(code::ENGINE_LOST)));
    assert!(message.is_some_and(|message| message.contains("check's computation panicked")));
    let sent = run.checks();
    run.checked();
    assert_eq!(number(&run.result(&sent), &["value", "letters"]), LONG as i64);
}

impl Run {
    /// Asks what a construction of the last buffer does, which the worker computes; the receipt of its job.
    fn asks_of_the_last_buffer(&self) -> Value {
        // The identity turns nothing.
        let args = r#"{"family": "transfer", "parameters": {"x": 4242, "q": [0, 1, 2, 3, 4]}}"#;
        let args = json::parse(args.as_bytes()).unwrap();
        let receipt = self.invoke("endgame.check", &args).expect("a check");
        assert_eq!(member(&receipt, &["status", "name"]).as_str(), Some("running"), "{}", receipt.canonical());
        receipt
    }

    /// Whether that check is still a live job.
    fn asking(&self) -> bool {
        self.waits_for("endgame.check")
    }

    /// Whether a job of `row` is still live.
    fn waits_for(&self, row: &str) -> bool {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_jobs(self.host) });
        let answer = self.answer();
        let jobs = member(&answer, &["jobs"]).as_array().expect("jobs");
        jobs.iter().any(|job| member(job, &["row"]).as_str() == Some(row))
    }

    fn until_it_ends(&self, sent: &Value) -> [Option<String>; 3] {
        self.until_no(&["endgame.check"]);
        self.ended(sent)
    }

    /// Pumps until no job of `rows` is live.
    fn until_no(&self, rows: &[&str]) {
        while rows.iter().any(|row| self.waits_for(row)) {
            std::thread::yield_now();
            // SAFETY: a live handle.
            self.ok(unsafe { m6h_pump(self.host) });
        }
    }

    /// Asks each question about the solver's macros, whose jobs the worker computes one after the other.
    fn asks_of_macros(&self) -> Vec<(&'static str, Value)> {
        let m = r#"{"record": "macro/m", "version": 1}"#;
        let back = r#"{"record": "macro/m inverse", "version": 1}"#;
        let ask = |row: &str, args: String| {
            let receipt = self.invoke(row, &json::parse(args.as_bytes()).unwrap()).expect("a question");
            assert_eq!(member(&receipt, &["status", "name"]).as_str(), Some("running"), "{}", receipt.canonical());
            receipt
        };
        vec![
            ("macro_comparison", ask("macro.compare", format!(r#"{{"macros": [{m}, {back}]}}"#))),
            ("macro_check", ask("macro.library.check", format!(r#"{{"macros": [{back}, {m}]}}"#))),
            (
                "reference_check",
                ask("macro.reference.check", format!(r#"{{"macro": {back}, "transform": "inverse"}}"#)),
            ),
        ]
    }
}

const ABOUT_MACROS: [&str; 3] = ["macro.compare", "macro.library.check", "macro.reference.check"];

/// Never: a frame waits for a comparison or a check of the solver's macros, or computes one. The worker stands before the first
/// while the window draws, previews and commits. A worker that panics fails that question alone.
#[test]
fn no_frame_waits_for_a_question_about_macros() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    for (row, args) in [
        ("macro.save", r#"{"confirm": true, "name": "m", "word": {"recipe": [{"kind": "word", "moves": [6, 7]}]}}"#),
        ("macro.variant.create", r#"{"macro": {"record": "macro/m", "version": 1}, "transform": "inverse"}"#),
    ] {
        let made = run.invoke(row, &json::parse(args.as_bytes()).unwrap()).expect("a macro");
        assert_eq!(member(&made, &["status", "name"]).as_str(), Some("completed"), "{}", made.canonical());
    }
    let at = |step| matches!(step, PreviewStep::Macros);
    let hand = Hand::on(&run, at);
    hand.armed.store(true, Ordering::SeqCst);
    let sent = run.asks_of_macros();
    clock::recv_before(&hand.reached, "the worker comes to the question");
    for _ in 0..3 {
        run.frame();
        assert!(ABOUT_MACROS.iter().all(|row| run.waits_for(row)), "a frame waited for the questions");
    }
    let shown = run.preview(long(false, SHORT_WORD));
    assert!(ABOUT_MACROS.iter().all(|row| run.waits_for(row)), "a preview waited for the questions, or ended one");
    hand.go();
    run.until_no(&ABOUT_MACROS);
    for (kind, sent) in &sent {
        assert_eq!(run.ended(sent)[0].as_deref(), Some("completed"), "{kind}");
        let result = run.result(sent);
        assert_eq!(member(&result, &["type"]).as_str(), Some(*kind), "{}", result.canonical());
    }
    assert_eq!(member(&run.result(&sent[0].1), &["value", "undoes"]), &Value::Bool(true));
    assert_eq!(number(&run.result(&sent[1].1), &["value", "passed"]), 2);
    assert_eq!(member(&run.result(&sent[2].1), &["value", "status"]).as_str(), Some("passed"));
    assert_eq!(number(&run.state(), &["preview"]) as u64, shown, "a question took the preview's place");

    let hand = Hand::with(&run, at, || panic!("the test's own panic on the worker"));
    hand.armed.store(true, Ordering::SeqCst);
    let sent = run.asks_of_macros();
    clock::recv_before(&hand.reached, "the worker comes to the question");
    hand.go();
    run.until_no(&ABOUT_MACROS);
    let [status, code, _] = run.ended(&sent[0].1);
    assert_eq!((status.as_deref(), code.as_deref()), (Some("failed"), Some(code::ENGINE_LOST)));
    for (kind, sent) in &sent[1..] {
        assert_eq!(run.ended(sent)[0].as_deref(), Some("completed"), "{kind}");
    }
}

/// Never: an answer about macros stands as current once one of them has another version, or reads as outdated because the puzzle
/// was turned, also while the worker was at it.
#[test]
fn an_answer_about_macros_is_stale_with_them_and_not_with_the_state() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    let save = |turns: &str| {
        let args = format!(
            r#"{{"confirm": true, "name": "m", "word": {{"recipe": [{{"kind": "word", "moves": {turns}}}]}}}}"#
        );
        let made = run.invoke("macro.save", &json::parse(args.as_bytes()).unwrap()).expect("a macro");
        assert_eq!(member(&made, &["status", "name"]).as_str(), Some("completed"), "{}", made.canonical());
    };
    save("[6, 7]");
    let inverse = r#"{"macro": {"record": "macro/m", "version": 1}, "transform": "inverse"}"#;
    run.invoke("macro.variant.create", &json::parse(inverse.as_bytes()).unwrap()).expect("a variant");
    let stale = |sent: &[(&'static str, Value)]| -> Vec<bool> {
        sent.iter().map(|(_, sent)| member(&run.result(sent), &["stale"]) == &Value::Bool(true)).collect()
    };

    let hand = Hand::on(&run, |step| matches!(step, PreviewStep::Macros));
    hand.armed.store(true, Ordering::SeqCst);
    let sent = run.asks_of_macros();
    clock::recv_before(&hand.reached, "the worker comes to the question");
    let turn = || {
        let head = run.head();
        run.first(false);
        run.wait();
        assert_eq!(run.press("Ctrl+Enter"), M6H_PRESS_OTHER, "{}", run.receipt().canonical());
        run.install();
        assert_ne!(run.head(), head);
    };
    turn();
    hand.go();
    run.until_no(&ABOUT_MACROS);
    assert_eq!(stale(&sent), [false; 3], "a turn came while they were computed");
    turn();
    assert_eq!(stale(&sent), [false; 3], "a turn came after them");
    save("[6, 8]");
    assert_eq!(stale(&sent), [true; 3], "the macro that they are about has other turns");
}

/// Never: a frame waits for the check of a construction. The worker stands before it while the window draws and previews.
/// A worker that panics fails that check alone, and the next one is computed.
#[test]
fn no_frame_waits_for_a_check_of_the_last_buffer() {
    let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
    let at = |step| matches!(step, PreviewStep::Endgame);
    let hand = Hand::on(&run, at);
    hand.armed.store(true, Ordering::SeqCst);
    let sent = run.asks_of_the_last_buffer();
    clock::recv_before(&hand.reached, "the worker comes to the check");
    for _ in 0..3 {
        run.frame();
        assert!(run.asking(), "a frame waited for the check");
    }
    let shown = run.preview(long(false, SHORT_WORD));
    assert!(run.asking(), "a preview waited for the check, or ended it");
    hand.go();
    assert_eq!(run.until_it_ends(&sent)[0].as_deref(), Some("completed"));
    let result = run.result(&sent);
    assert_eq!(member(&result, &["type"]).as_str(), Some("endgame_check"), "{}", result.canonical());
    assert_eq!(member(&result, &["value", "checks", "nothing_moves"]), &Value::Bool(true));
    assert_eq!(number(&run.state(), &["preview"]) as u64, shown, "the check took the preview's place");

    let hand = Hand::with(&run, at, || panic!("the test's own panic on the worker"));
    hand.armed.store(true, Ordering::SeqCst);
    let sent = run.asks_of_the_last_buffer();
    clock::recv_before(&hand.reached, "the worker comes to the check");
    hand.go();
    let [status, code, _] = run.until_it_ends(&sent);
    assert_eq!((status.as_deref(), code.as_deref()), (Some("failed"), Some(code::ENGINE_LOST)));
    let sent = run.asks_of_the_last_buffer();
    assert_eq!(run.until_it_ends(&sent)[0].as_deref(), Some("completed"));
}

/// Not a check: how long the check of a draft takes by letters, and the frame thread's part of it. Run it alone in a
/// release build.
#[test]
#[ignore = "a measurement"]
fn the_time_of_a_check_by_letters() {
    for n in [1, 500, LONGEST] {
        let run = Run::new(M6H_PUZZLE_JUMBLE_OFF);
        run.first(false);
        run.drafts(n);
        let [mut press, mut longest, mut after]: [Times; 3] = Default::default();
        for _ in 0..9 {
            let start = std::time::Instant::now();
            press.of(|| run.checks());
            let mut frames = Times::default();
            while run.checking().is_some() {
                std::thread::sleep(std::time::Duration::from_millis(1));
                frames.of(|| run.frame());
                run.confirm();
            }
            after.0.push(start.elapsed().as_secs_f64() * 1e3);
            longest.0.push(frames.0.into_iter().fold(0.0, f64::max));
        }
        println!(
            "{n} letters, ms: press {}, longest frame {}, the answer after {}",
            press.told(),
            longest.told(),
            after.told()
        );
    }
}
