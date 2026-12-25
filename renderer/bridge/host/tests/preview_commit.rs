//! P4-05 and P4-06: a preview that was really shown, and the commit that needs it, through the host's C interface over
//! the fake core. The core's preview calls and its pane flags are captured here, so every result is a synthetic
//! fixture outcome, not a GPU run and not input evidence.
#[path = "../../tests/common/mod.rs"]
mod common;

use std::cell::RefCell;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use c600_command::code;
use c600_jumble::levels;
use c600_jumble::twist::{Menu, Twist};
use c600_jumble::Context as Exact;
use c600_kernel::json::{self, Value};
use c600_kernel::request::{menu_request, Binding, MenuPin, Operation};
use c600_kernel::{Derivation, Effect, Kernel, Recipe};
use c600_render::abi::{Sa2FrameInput, Sa2Pane, Sa2ViewStyle, SLICE_INSIDE, STYLE_HIDE_MARKED, STYLE_HIDE_UNMARKED};
use c600_render::{CoreAbi, EngineImage, FakeCore};
use c600_shell_host::preview::effect::Rotations;
use c600_shell_host::preview::*;
use c600_shell_host::results::{m6h_job_result, m6h_receipts};
use c600_shell_host::turns::{Head, Puzzle, Turns};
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

    /// Previews `draft`; the preview's number.
    fn preview(&self, draft: Value) -> u64 {
        let receipt = self.invoke("operation.preview", &json::object([("draft", draft)])).expect("a preview");
        number(&receipt, &["job"]) as u64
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
/// pane's, outside the window, or styled so that it leaves pieces out. The presentation ends with it, whether a frame
/// was drawn since, a held or a failed one too, or none; and it needs a new confirmed frame once the pane is back.
#[test]
fn a_preview_that_leaves_the_screen_is_no_longer_presented() {
    // SAFETY: a live handle, where the pane is cleared.
    let ways: [Way; 11] = [
        ("Local is hidden", |run| run.local(0), |run| run.local(1)),
        ("the pane is cleared", |run| run.ok(unsafe { m6h_clear_pane(run.host, 0) }), |run| run.only_local(AFTER)),
        ("another layout", |run| run.pane(0), |run| run.only_local(AFTER)),
        ("the state before", |run| run.flags(BEFORE), |run| run.flags(AFTER)),
        ("no preview pane", |run| run.flags(0), |run| run.flags(AFTER)),
        ("a smaller window", |run| run.window(SIZE.0 / 2), |run| run.window(SIZE.0)),
        ("a slice", |run| run.style(|style| (style.slice_mode, style.slice_shrink) = (SLICE_INSIDE, 0.5)), Run::plain),
        ("the marked pieces hidden", |run| run.style(|style| style.dim_mode = STYLE_HIDE_MARKED), Run::plain),
        ("the others hidden", |run| run.style(|style| style.dim_mode = STYLE_HIDE_UNMARKED), Run::plain),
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
            assert!(way != "Local is hidden" || (frame.held, frame.panes) == (1, 0), "{frame:?}");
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

    /// The receipt of a preview job for `draft`.
    fn draft(&self, draft: Value) -> Value {
        self.invoke("operation.preview", &json::object([("draft", draft)])).expect("a preview job")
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
    fn protect(&self, orbits: &[i64]) {
        let orbits = Value::Array(orbits.iter().map(|&orbit| Value::Int(orbit)).collect());
        self.invoke("protection.orbit.set", &json::object([("orbits", orbits)])).expect("the orbits are protected");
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
    run.shown();
    draws(&[3]);
    refused(run.execute(new), code::PREVIEW_SETTLING);
    assert_eq!(run.head(), before);
    run.wait();
    committed(run.execute(new));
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

/// Not a check: how long one preview takes from the call to its pose set, by letters, and which part takes it. Run it
/// alone in a release build. The hand-over is a copy into the fake core.
#[test]
#[ignore = "a measurement"]
fn the_time_of_a_preview_by_letters() {
    use std::time::Instant;
    fn timed<T>(times: &mut Vec<f64>, work: impl FnOnce() -> T) -> T {
        let start = Instant::now();
        let done = work();
        times.push(start.elapsed().as_secs_f64() * 1e3);
        done
    }
    let median = |mut times: Vec<f64>| {
        times.sort_by(f64::total_cmp);
        times[times.len() / 2]
    };
    let (kernel, exact) = (kernel(), exact());
    let (assets, menu) = (checkout().join("assets"), checkout().join("research/jumbling/fixtures/wj-I_a.json"));
    let items = pinned().0.for_cap(&exact, 0).unwrap();
    let mut numbers = Numbers(0x600C_71BE);
    let mut first = Vec::new();
    let word = kernel.word(&numbers.word(500)).unwrap();
    timed(&mut first, || rotations(&kernel.effect(&word).unwrap()).posed(&exact).unwrap());
    println!("the first long word: {:.2} ms", first[0]);
    for (mode, puzzle, at) in
        [("off", M6H_PUZZLE_JUMBLE_OFF, Puzzle::JumbleOff), ("on", M6H_PUZZLE_JUMBLE_ON, Puzzle::JumbleOn)]
    {
        let run = Run::new(puzzle);
        let mut turns = Turns::open(kernel.clone(), &assets, &run.folder.join("layer"), &menu, at).unwrap();
        for n in [1usize, 100, 500] {
            let mut times = [const { Vec::new() }; 8];
            for _ in 0..9 {
                let word = numbers.word(n);
                let draft = if mode == "off" {
                    let effect = timed(&mut times[2], || kernel.effect(&kernel.word(&word).unwrap()).unwrap());
                    let found = timed(&mut times[3], || rotations(&effect));
                    timed(&mut times[4], || (found.mask(), found.posed(&exact).unwrap()));
                    letters(&word)
                } else {
                    let turn = |i: usize| items[1 + (i + word[0].unsigned_abs() as usize) % (items.len() - 1)].clone();
                    menu_letters(&(0..n).map(turn).collect::<Vec<_>>())
                };
                let args = json::object([("draft", draft.clone())]);
                timed(&mut times[0], || turns.invoke("operation.preview", args).unwrap());
                timed(&mut times[1], || turns.run_jobs().unwrap());
                assert!(turns.pending().is_some());
                let preview = timed(&mut times[5], || run.preview(draft));
                timed(&mut times[6], || run.scrub(preview, n - 1, 0.0));
                timed(&mut times[7], || run.scrub(preview, n - 1, 0.5));
            }
            let names = ["admission", "layer's job", "effect", "rotations", "poses", "call", "scrub", "phase"];
            let parts = names.iter().zip(times).filter(|(_, times)| !times.is_empty());
            let parts: Vec<_> = parts.map(|(name, times)| format!("{name} {:.2}", median(times))).collect();
            println!("jumble {mode}, {n} letters, ms: {}", parts.join(", "));
        }
    }
}
