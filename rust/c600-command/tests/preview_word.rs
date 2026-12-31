//! The pending preview of K2's package P4 in the command layer (draft): a menu word's preview under
//! `operation.preview`, the commit that names it (rule 2 of the package's rulings), the cut at a letter with its origin
//! and label (rule 4), and the three ends that the window reads (rule 5). The menu word is judged as
//! `jumble.word.commit` judges it, whose own checks are in `jumble_word_commit.rs`.
//!
//! Headless evidence: the frames are [`HeadlessFrames`]; nothing here speaks of a real display.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use c600_command::{
    code, Binding as Bound, Caller, Clock, CommandLayer, Dependency, Direction, Error, HeadlessFrames, Invocation,
    MemoryRecorder, MemoryStore, Metadata, Origin, Overlay, Provenance, Receipt, Secret, Shell, Status, Table,
    JUMBLE_ON_ROW, JUMBLE_WORD_ROW, POLICY_ROW, RECORDING_PLAY_ROW, RECORDING_START_ROW, RECORDING_STOP_ROW,
    RECORD_ROW,
};
use c600_jumble::codes::{MENU_WORD_NEEDS_JUMBLE_ON, PIECE_WOULD_MOVE, WORD_BLOCKED_PREFIX};
use c600_jumble::levels::{self, Base};
use c600_jumble::q5::transpose;
use c600_jumble::twist::{Menu, Twist};
use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use c600_kernel::request::{self as wire, Binding, MenuPin, Operation};
use c600_kernel::{Kernel, ProtectionMode};

const SECRET: [u8; 32] = [7; 32];
const PREVIEW: &str = "operation.preview";
const CANCEL: &str = "operation.preview.cancel";
const EXECUTE: &str = "operation.execute";
/// A tool's query row, which the solver invokes to run the tool.
const TOOL: &str = "tool.propose";
/// The pinned I_a menu's set and order digests.
const SET: &str = "fddc8532b9184bd1b413c1032b5a7a305dd9fd1f10385d87ba6ec4fd06eb958c";
const ORDER: &str = "5a0429d2946fbf58b495d8f300e24a3fa164b1d9518ce4a5c3f4ef0a40625c3c";
// Each block has the form that a commit's journal record keeps: canonical JSON with its line feed.
const MANUAL: &str = "{\"author\":\"own\",\"producer\":{\"kind\":\"manual\"}}\n";
const IMPORTED: &str = "{\"author\":\"imported\",\"producer\":{\"kind\":\"import\"}}\n";
const UNSAID: &str = "{\"author\":\"unknown\"}\n";
const PROGRAM: &str = concat!(
    r#"{"author":"imported","declassified":[],"parts":[],"producer":{"entry":"run","kind":"program","module":{"sha256":""#,
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    r#""}},"profile":"solving"}"#,
    "\n"
);
/// The digest of the source that [`PROGRAM`] names.
const SOURCE: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn kernel() -> Arc<Kernel> {
    static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    Arc::clone(KERNEL.get_or_init(|| Arc::new(Kernel::load(&root().join("assets")).expect("the model loads"))))
}

fn ctx() -> Arc<Context> {
    static CTX: OnceLock<Arc<Context>> = OnceLock::new();
    Arc::clone(CTX.get_or_init(|| Arc::new(Context::load(&root().join("assets")).expect("the model loads"))))
}

fn fixture_json() -> &'static Value {
    static FIXTURE: OnceLock<Value> = OnceLock::new();
    FIXTURE.get_or_init(|| {
        let path = root().join("research/jumbling/fixtures/wj-I_a.json");
        json::parse(&std::fs::read(path).expect("the I_a fixture")).expect("the I_a fixture is JSON")
    })
}

fn pinned() -> Menu {
    Menu::from_record(&ctx(), fixture_json().get("menu").expect("a menu")).expect("the pinned I_a menu")
}

/// The first `n` twists of the I_a fixture's journal: admissible from solved, and they leave the lattice.
fn journal(n: usize) -> Vec<Twist> {
    let records = fixture_json().get("journal").and_then(|journal| journal.get("records")).and_then(Value::as_array);
    let records = &records.expect("the fixture's journal")[..n];
    records.iter().map(|record| Twist::from_record(&ctx(), record).expect("a journal twist")).collect()
}

/// Items `indices` of the menu at cap 0, which never block one another.
fn items(indices: impl IntoIterator<Item = usize>) -> Vec<Twist> {
    let menu = pinned().for_cap(&ctx(), 0).expect("the menu at cap 0");
    indices.into_iter().map(|index| menu[index].clone()).collect()
}

fn inverse(twist: &Twist) -> Twist {
    Twist::new(&ctx(), twist.grip, transpose(&twist.matrix)).expect("the exact inverse")
}

/// The letters of `word` as `jumble.word.commit` takes them.
fn letters(word: &[Twist]) -> Value {
    let letter = |twist: &Twist| {
        let items = pinned().for_cap(&ctx(), twist.grip).expect("the menu at the grip");
        let index = items.iter().position(|item| item.matrix == twist.matrix).expect("an item of the pinned menu");
        let binding = Binding {
            request: wire::menu_request(SET, ORDER, index as u64),
            cap: twist.grip as u32,
            operation: Operation::MenuDirect,
            menu: Some(MenuPin { set: SET.to_owned(), order: ORDER.to_owned() }),
        };
        let Value::Object(mut fields) = binding.to_json() else { panic!("a binding is an object") };
        let cap = fields.remove("cap").expect("a binding has a cap");
        json::object([("cap", cap), ("letter", Value::Object(fields))])
    };
    Value::Array(word.iter().map(letter).collect())
}

/// The pose digest of `word` replayed from solved by the jumbling engine alone.
fn poses(word: &[Twist]) -> String {
    let ctx = ctx();
    let menu = Arc::new(pinned());
    let (identity, solved) = (ctx.identity(Some(&menu)), levels::Snapshot::solved(&ctx, Some(menu)));
    match levels::derive(&ctx, Base::Snapshot(&solved), &identity, word, ProtectionMode::Net, &[]).unwrap() {
        Ok(levels::Derivation::Derived(derived)) => derived.digest(&ctx),
        _ => panic!("the word does not replay from solved"),
    }
}

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn int(n: impl TryInto<i64>) -> Value {
    Value::Int(n.try_into().ok().expect("a small number"))
}

fn recipe(moves: &[i64]) -> Value {
    let moves = Value::Array(moves.iter().map(|&letter| Value::Int(letter)).collect());
    json::object([("recipe", Value::Array(vec![json::object([("kind", text("word")), ("moves", moves)])]))])
}

fn part(preview: u64, first: i64) -> Value {
    json::object([("part", json::object([("preview", int(preview)), ("first", Value::Int(first))]))])
}

fn at<'a>(value: &'a Value, path: &[&str]) -> &'a Value {
    path.iter().fold(value, |at, key| at.get(key).unwrap_or_else(|| panic!("no `{key}` in {}", at.canonical())))
}

/// A clock the test moves by hand, in milliseconds.
#[derive(Clone, Default)]
struct Manual(Arc<AtomicU64>);

impl Clock for Manual {
    fn now(&self) -> Duration {
        Duration::from_millis(self.0.load(Ordering::SeqCst))
    }
}

struct Reader;

impl Provenance for Reader {
    fn check(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }

    fn admit(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }

    fn admit_kept(&self, _: &[u8], _: &BTreeMap<String, String>) -> Result<(), Error> {
        Ok(())
    }
}

struct Fixture {
    layer: CommandLayer,
    shell: Shell,
    clock: Manual,
}

/// A solved session with Jumble off that protects `orbits`, with the I_a menu, a provenance reader, a tool row and the
/// manual clock at zero.
fn off(orbits: &[i64]) -> Fixture {
    let k = kernel();
    let (start, protected) = (k.solved(), k.protected_set(orbits).unwrap());
    let table = Table::h08().with_drafts();
    let mut layer = CommandLayer::new(k, table, Secret::fixed(SECRET), MemoryStore::default(), "s1", start, protected);
    layer.pin_menu(ctx(), pinned()).unwrap();
    layer.set_provenance(Box::new(Reader));
    let overlay = Overlay { module: "tools/propose".into(), entry: "run".into() };
    layer.register_overlay(TOOL, c600_command::Kind::Query, &[], overlay).unwrap();
    layer.set_recorder(Box::new(MemoryRecorder::new())).unwrap();
    let clock = Manual::default();
    layer.set_clock(Box::new(clock.clone()));
    Fixture { layer, shell: Shell::new(Secret::fixed(SECRET), "shell"), clock }
}

/// [`off`] with Jumble on.
fn on(orbits: &[i64]) -> Fixture {
    let mut f = off(orbits);
    let revision = f.layer.revision().to_json();
    assert!(committed(&f.call(JUMBLE_ON_ROW, json::object([("revision", revision)]))));
    f
}

impl Fixture {
    fn call(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    fn draft(&mut self, draft: Value) -> Receipt {
        self.call(PREVIEW, json::object([("draft", draft)]))
    }

    /// Previews `draft`, which builds; the preview's number.
    fn preview(&mut self, draft: Value) -> u64 {
        let receipt = self.draft(draft);
        let Status::Running(id) = receipt.status else { panic!("not admitted: {:?}", receipt.status) };
        assert_eq!(self.layer.run_jobs(), 1);
        assert_eq!(self.layer.pending_preview().map(|preview| preview.id), Some(id), "{:?}", self.receipt(&receipt));
        id
    }

    fn preview_word(&mut self, word: &[Twist]) -> u64 {
        self.preview(json::object([("letters", letters(word))]))
    }

    fn receipt(&self, receipt: &Receipt) -> Receipt {
        self.layer.outcome(&receipt.command, &receipt.request).expect("a receipt")
    }

    fn show(&mut self, id: u64) {
        HeadlessFrames::after(&self.layer).present(&mut self.shell, &mut self.layer, id).unwrap();
    }

    fn wait(&self, ms: u64) {
        self.clock.0.fetch_add(ms, Ordering::SeqCst);
    }

    /// The exact arguments the pending word's typed result gives.
    fn commit_args(&self) -> Value {
        self.layer.word_preview().expect("a word preview").commit_args()
    }

    fn summary(&self) -> Value {
        self.layer.word_preview().expect("a word preview").summary()
    }

    /// Sends `args` as `jumble.word.commit`, which must be refused with `code` and change nothing.
    fn refuses(&mut self, args: Value, code: &str, what: &str) {
        let press = self.shell.prepare(&self.layer, JUMBLE_WORD_ROW, args).unwrap();
        self.refuses_press(press, code, what);
    }

    fn refuses_press(&mut self, press: Invocation, code: &str, what: &str) {
        let before = (self.layer.revision().clone(), self.layer.store().log.len());
        let receipt = self.shell.send(&mut self.layer, press);
        assert_eq!(receipt.status.code(), Some(code), "{what}: {:?}", receipt.status);
        assert!(matches!(receipt.status, Status::Refused(_)), "{what}: {:?}", receipt.status);
        assert_eq!((self.layer.revision().clone(), self.layer.store().log.len()), before, "{what}");
    }

    fn end(&self) -> Value {
        at(&self.layer.preview_status(), &["end"]).clone()
    }

    fn policy(&mut self, policy: &str) {
        let args = json::object([("confirm", Value::Bool(true)), ("policy", text(policy))]);
        assert!(matches!(self.call(POLICY_ROW, args).status, Status::Completed(_)));
    }

    /// Keeps `moves` as record `name` with the provenance block `block`.
    fn keep(&mut self, name: &str, moves: &[i64], block: &str) {
        let payload = Value::Array(moves.iter().map(|&letter| Value::Int(letter)).collect());
        let args = json::object([("payload", payload), ("provenance", text(block)), ("record", text(name))]);
        let receipt = self.call(RECORD_ROW, args);
        assert!(matches!(receipt.status, Status::Completed(_)), "{:?}", receipt.status);
    }
}

fn committed(receipt: &Receipt) -> bool {
    matches!(receipt.status, Status::Committed(_))
}

fn by(preview: u64, state: &str, code: Value, event: Value) -> Value {
    json::object([("preview", int(preview)), ("state", text(state)), ("code", code), ("event", event)])
}

/// P4-06: one letter and a word longer than a repair's three are previewed, and what the preview names (letters,
/// revision, final poses, protected orbits, number) is exactly what commits it, once.
#[test]
fn a_menu_word_is_previewed_and_committed_with_the_arguments_it_showed() {
    for word in [journal(1), journal(5)] {
        let mut f = on(&[]);
        let id = f.preview_word(&word);
        let summary = f.summary();
        assert_eq!(at(&summary, &["letters"]), &letters(&word));
        assert_eq!(at(&summary, &["steps"]), &int(word.len()));
        assert_eq!(at(&summary, &["post"]), &text(&poses(&word)));
        assert_eq!(at(&summary, &["base"]), &text(&poses(&[])));
        assert_eq!(at(&summary, &["literal"]), &text(&levels::word_digest(&word)));
        assert_eq!(at(&summary, &["verdict"]), &text("clear"));
        assert_eq!(at(&summary, &["origin", "kind"]), &text(if word.len() == 1 { "turn" } else { "typed" }));
        let args = at(&summary, &["commit_args"]).clone();
        for field in ["letters", "revision", "post", "orbits"] {
            assert_eq!(at(&args, &[field]), at(&summary, &[field]), "{field}");
        }
        assert_eq!(at(&args, &["preview"]), &int(id));
        // The support counts every piece of an orbit whose pose the word changes; a centre only turns in place.
        let end = f.layer.word_preview().unwrap().end().clone();
        let orbit = &ctx().model.orbit_id;
        let moved = (0..orbit.len()).filter(|&piece| orbit[piece] >= 0 && end.pose_ids()[piece] != 0).count();
        let pieces: i64 =
            at(&summary, &["support"]).as_array().unwrap().iter().map(|r| at(r, &["pieces"]).as_i64().unwrap()).sum();
        assert_eq!(pieces, moved as i64);

        f.show(id);
        let receipt = f.call(JUMBLE_WORD_ROW, args.clone());
        let Status::Committed(done) = &receipt.status else { panic!("{:?}", receipt.status) };
        assert_eq!(done.post, poses(&word));
        assert_eq!(f.layer.store().log.len(), 2, "the crossing and one event");
        assert_eq!(f.end(), by(id, "committed", Value::Null, text(&done.event)));
        f.refuses(args, code::REVISION_CHANGED, "the same press again");
    }
}

/// The preview row is available in both modes, and a binding of it answers for the mode that its draft needs, with the
/// code of the invocation itself. A tool that needs the row waits for Jumble off, since a run previews no menu word.
/// What the pending preview says of each orbit and of `pieces` before its commit is what the puzzle is after it, counted
/// from the poses or the labels alone.
#[track_caller]
fn looks_like_its_commit(f: &mut Fixture, draft: Value, pieces: &[i64]) {
    let stands = |f: &Fixture| pieces.iter().map(|&piece| f.layer.preview_goes(piece).unwrap().unwrap()).collect::<Vec<_>>();
    let before = f.layer.completion().facts.unwrap();
    assert_eq!(f.layer.preview_homes(), Ok(None), "without a preview nothing is told");
    let id = f.preview(draft);
    f.show(id);
    f.wait(2000);
    let (homes, goes) = (f.layer.preview_homes().unwrap().unwrap(), stands(f));
    let args = if f.layer.word_preview().is_some() { f.commit_args() } else { json::object([("preview", int(id))]) };
    let row = if f.layer.word_preview().is_some() { JUMBLE_WORD_ROW } else { EXECUTE };
    assert!(committed(&f.call(row, args)));
    let after = f.layer.completion().facts.unwrap();
    assert_eq!(f.layer.preview_goes(pieces[0]), Ok(None), "a committed preview tells no more");
    let row = |facts: &c600_jumble::completion::CompletionFacts, orbit: usize| facts.orbits[orbit + 1];
    for orbit in 0..35 {
        let (was, is) = (row(&before, orbit), row(&after, orbit));
        match homes.iter().find(|home| home.orbit == orbit) {
            Some(home) => assert_eq!((home.pieces, home.before, home.after), (was.pieces, was.home, is.home), "O{orbit}"),
            None => assert_eq!(was, is, "O{orbit} changes and is not told"),
        }
    }
    let (left, _) = f.layer.completion_left(None, 177_120).unwrap();
    for goes in goes {
        let stands = left.iter().find(|left| left.piece as i64 == goes.piece).map_or(Some(goes.piece as usize), |left| left.stands);
        assert_eq!(goes.to, stands.map(|at| at as i64), "piece {}", goes.piece);
    }
}

/// Never: the last look says another count or another place than the commit leaves, whichever puzzle it is.
#[test]
fn the_last_look_says_what_the_commit_leaves() {
    let pieces: Vec<i64> = (0..177_120).step_by(997).collect();
    let mut f = off(&[]);
    for moves in [&[2, 5, 9][..], &[4, 9, 2], &[-2]] {
        looks_like_its_commit(&mut f, recipe(moves), &pieces);
    }
    let mut f = on(&[]);
    looks_like_its_commit(&mut f, json::object([("letters", letters(&journal(3)))]), &pieces);
    let left = f.layer.completion_left(None, 177_120).unwrap().0;
    let away: Vec<i64> = left.iter().filter(|left| left.stands.is_none()).map(|left| left.piece as i64).take(3).collect();
    assert_eq!(away.len(), 3, "no piece is off the lattice");
    looks_like_its_commit(&mut f, json::object([("letters", letters(&items([1])))]), &away);
}

#[test]
fn the_preview_row_is_available_where_its_draft_works() {
    let menu = letters(&journal(2));
    let menu_drafts = ["letters", "repair"].map(|kind| json::object([(kind, menu.clone())]));
    let retained = [recipe(&[1]), json::object([("record", text("w"))])];
    let (needs_on, needs_off) = (MENU_WORD_NEEDS_JUMBLE_ON, code::RETAINED_TOOL_NEEDS_JUMBLE_OFF);
    let needs = Dependency { row: PREVIEW.into(), binding: Bound::Computed, optional: false };
    let modes = [(off(&[]), &retained, &menu_drafts, needs_on), (on(&[]), &menu_drafts, &retained, needs_off)];
    for (mut f, works, refused, code) in modes {
        assert_eq!(f.layer.availability(PREVIEW), Ok(()), "{code}");
        let answer = |f: &Fixture, draft: &Value| {
            f.layer.availability_for(PREVIEW, &json::object([("draft", draft.clone())])).map_err(|error| error.code)
        };
        for draft in works {
            assert_eq!(answer(&f, draft), Ok(()), "{}", draft.canonical());
        }
        for draft in refused {
            assert_eq!(answer(&f, draft), Err(code), "{}", draft.canonical());
            let Status::Refused(error) = f.draft(draft.clone()).status else { panic!("a draft of the other mode") };
            assert_eq!(error.code, code);
        }
        f.layer.declare_overlay(TOOL, Metadata { requires: vec![needs.clone()], ..Default::default() }).unwrap();
        let tool = f.layer.availability(TOOL).map_err(|error| error.code);
        assert_eq!(tool, if code == needs_off { Err(needs_off) } else { Ok(()) });
    }
}

/// Rule 2: the word commits only as the preview that the newest frame shows, by its number, with the codes of
/// `operation.execute`.
#[test]
fn a_word_commits_only_as_the_preview_that_is_shown() {
    let mut f = on(&[]);
    let (first, second) = (journal(2), journal(3));
    let old = f.preview_word(&first);
    let args = f.commit_args();
    let Value::Object(mut bare) = args.clone() else { unreachable!() };
    bare.remove("preview");
    f.refuses(Value::Object(bare), code::ARGUMENT_FORM, "no number");
    f.refuses(args.clone(), code::NO_FRESH_PREVIEW, "no frame showed it");
    assert_eq!(f.layer.availability(JUMBLE_WORD_ROW).unwrap_err().code, code::NO_FRESH_PREVIEW);
    f.show(old);
    assert_eq!(f.layer.availability(JUMBLE_WORD_ROW), Ok(()));
    let late = f.shell.prepare(&f.layer, JUMBLE_WORD_ROW, args.clone()).unwrap();

    // A replacement: the old one's press, the old number, and the new one inside its interval.
    let new = f.preview_word(&second);
    f.refuses_press(late, code::PREVIEW_REPLACED, "a press for the replaced preview");
    f.show(new);
    f.wait(249);
    let next = f.commit_args();
    f.refuses(next.clone(), code::PREVIEW_SETTLING, "inside the settle interval");
    f.wait(1);
    f.refuses(args.clone(), code::TOKEN_MISMATCH, "the older number");
    let Value::Object(mut other) = next.clone() else { unreachable!() };
    other.insert("letters".to_owned(), letters(&first));
    other.insert("post".to_owned(), text(&poses(&first)));
    f.refuses(Value::Object(other), code::TOKEN_MISMATCH, "another word under the shown number");
    // The frame that shows nothing ends the presentation, and so does an adapter that cannot confirm.
    let blank = HeadlessFrames::after(&f.layer).other(None, c600_command::FrameChain::BuiltIn);
    assert!(f.shell.present(&mut f.layer, new, &blank).is_err());
    f.refuses(next.clone(), code::NO_FRESH_PREVIEW, "the newest frame does not show it");
    f.show(new);
    f.shell.presentation_unavailable(&mut f.layer);
    f.wait(500);
    f.refuses(next.clone(), code::NO_FRESH_PREVIEW, "a lost device");
    f.show(new);
    f.wait(250);
    assert!(committed(&f.call(JUMBLE_WORD_ROW, next)));
}

/// P4-06: Net judges the word's end and Strict every letter, for the preview as for the commit; a word that protection
/// refuses is still shown, with what it would move and without arguments to commit it.
#[test]
fn a_word_is_judged_under_the_policy_in_force() {
    let mut f = on(&[3]);
    let there = items([12]);
    let back = vec![there[0].clone(), inverse(&there[0])];
    let id = f.preview_word(&back);
    let summary = f.summary();
    assert_eq!((at(&summary, &["policy"]), at(&summary, &["verdict"])), (&text("net"), &text("clear")));
    assert_eq!(at(&summary, &["support"]), &Value::Array(Vec::new()), "the word moves nothing on balance");
    f.show(id);

    let net = f.preview_word(&there);
    let summary = f.summary();
    assert_eq!((at(&summary, &["verdict"]), at(&summary, &["commit_args"])), (&text("moves"), &Value::Null));
    assert_eq!(at(&summary, &["first_refused_prefix"]), &Value::Null);
    let conflicts = at(&summary, &["conflicts"]).as_array().unwrap();
    assert_eq!(conflicts.iter().map(|row| at(row, &["orbit"])).collect::<Vec<_>>(), [&Value::Int(3)]);
    let effect = f.layer.word_preview().unwrap().effect_json();
    assert_eq!(at(&effect, &["conflicts"]), &Value::Array(vec![Value::Int(3)]));
    assert_eq!(at(&effect, &["protected"]), &Value::Array(vec![Value::Int(3)]));
    f.show(net);
    f.wait(250);
    assert_eq!(f.layer.availability(JUMBLE_WORD_ROW).unwrap_err().code, PIECE_WOULD_MOVE);
    let args = f.commit_args();
    f.refuses(args, PIECE_WOULD_MOVE, "Net refuses its end");

    f.policy("strict");
    assert_eq!(f.end(), by(net, "stale", text(code::REVISION_CHANGED), Value::Null), "the policy changed under it");
    let strict = f.preview_word(&back);
    let summary = f.summary();
    assert_eq!((at(&summary, &["policy"]), at(&summary, &["verdict"])), (&text("strict"), &text("moves")));
    assert_eq!(at(&summary, &["first_refused_prefix"]), &Value::Int(1));
    assert_eq!(at(&summary, &["post"]), &text(&poses(&[])), "it still has an end to show");
    f.show(strict);
    f.wait(250);
    let args = f.commit_args();
    f.refuses(args, PIECE_WOULD_MOVE, "Strict refuses its first letter");
    f.policy("net");
    let id = f.preview_word(&back);
    f.show(id);
    f.wait(250);
    let args = f.commit_args();
    assert!(committed(&f.call(JUMBLE_WORD_ROW, args)));
}

/// P4-06 and H4: a letter whose cap is blocked gives no preview, only the typed reason with the pieces that cross the
/// cut. The pending preview, the state and an undone action stay (B7).
#[test]
fn a_blocked_letter_gives_only_its_reason_and_the_pieces_in_the_way() {
    let mut f = on(&[]);
    let word = journal(8);
    let [blocked, open] = [3, 1].map(|letter| levels::primitive(&ctx(), letter).expect("a letter"));
    for word in [&word[..], std::slice::from_ref(&open)] {
        let id = f.preview_word(word);
        f.show(id);
        f.wait(250);
        let args = f.commit_args();
        assert!(committed(&f.call(JUMBLE_WORD_ROW, args)));
    }
    let hint = f.layer.undo_hint(Direction::Undo).unwrap();
    assert!(committed(&f.call("session.undo", json::object([("hint", hint.to_json())]))));
    let redo = f.layer.undo_hint(Direction::Redo).expect("the undone turn waits for its redo");
    let before = f.layer.revision().clone();
    let pending = f.preview_word(std::slice::from_ref(&open));

    let mut state = f.layer.jumbled().unwrap().state().clone();
    let crossing = state.straddler_set(&ctx(), blocked.grip, None).unwrap().pieces;
    assert!(!crossing.is_empty());
    for (word, prefix) in [(vec![blocked.clone()], 1), (vec![open.clone(), blocked.clone()], 2)] {
        let receipt = f.draft(json::object([("letters", letters(&word))]));
        let Status::Running(job) = receipt.status else { panic!("{:?}", receipt.status) };
        f.layer.run_jobs();
        let Status::Failed(error) = f.receipt(&receipt).status else { panic!("the word builds") };
        assert_eq!(error.code, WORD_BLOCKED_PREFIX);
        let reason = f.layer.refused_preview(job).expect("the typed reason").clone();
        assert_eq!(at(&reason, &["code"]), &text(WORD_BLOCKED_PREFIX));
        assert_eq!(at(&reason, &["first_refused_prefix"]), &Value::Int(prefix));
        assert_eq!((at(&reason, &["cap"]), at(&reason, &["commit_args"])), (&int(blocked.grip), &Value::Null));
        let pieces = at(&reason, &["blocked_by"]).as_array().unwrap();
        assert!(!pieces.is_empty());
        if prefix == 1 {
            assert_eq!(pieces, &crossing.iter().map(|&piece| int(piece)).collect::<Vec<_>>());
        }
        assert_eq!(f.layer.pending_preview().map(|preview| preview.id), Some(pending), "the pending one stays");
        assert_eq!((f.layer.revision(), f.layer.undo_hint(Direction::Redo)), (&before, Some(redo)));
    }
}

/// Rule 4 with Jumble on: the layer cuts the first letters of the preview it holds. A cut names its whole, a cut of a
/// cut too, and a repair is refused with its reason.
#[test]
fn the_layer_cuts_the_first_letters_of_a_menu_word() {
    let mut f = on(&[]);
    let word = journal(6);
    let whole = f.preview_word(&word);
    f.show(whole);
    for first in [-1, 0, 6, 7] {
        assert_eq!(f.draft(part(whole, first)).status.code(), Some(code::ARGUMENT_FORM), "the first {first} of 6");
    }
    assert_eq!(f.draft(part(whole + 9, 2)).status.code(), Some(code::NO_FRESH_PREVIEW));
    let cut = f.preview(part(whole, 4));
    let summary = f.summary();
    assert_eq!(at(&summary, &["letters"]), &letters(&word[..4]));
    assert_eq!(at(&summary, &["post"]), &text(&poses(&word[..4])));
    assert_eq!(at(&summary, &["replaced"]), &int(whole));
    let origin = r#"{"first":4,"from":{"kind":"typed"},"kind":"part","of":6}"#;
    assert_eq!(at(&summary, &["origin"]).canonical(), origin);
    assert_eq!(f.draft(part(whole, 2)).status.code(), Some(code::PREVIEW_REPLACED), "the whole is gone");
    f.preview(part(cut, 1));
    // A cut of a cut is the first letters of the whole word, whose origin is no part.
    let origin = r#"{"first":1,"from":{"kind":"typed"},"kind":"part","of":6}"#;
    assert_eq!(at(&f.summary(), &["origin"]).canonical(), origin);
    let id = f.layer.pending_preview().unwrap().id;
    f.show(id);
    f.wait(250);
    let args = f.commit_args();
    let receipt = f.call(JUMBLE_WORD_ROW, args);
    assert!(matches!(&receipt.status, Status::Committed(done) if done.post == poses(&word[..1])));

    let mut f = on(&[]);
    let repair = f.preview(json::object([("repair", letters(&word[..3]))]));
    // No list was asked for, so the word is the solver's own, and it is still not cut.
    assert_eq!(at(&f.summary(), &["origin", "kind"]), &text("typed"));
    let Status::Refused(error) = f.draft(part(repair, 2)).status else { panic!("a repair was cut") };
    assert_eq!(error.code, code::ARGUMENT_FORM);
    assert!(error.detail.contains("only as a whole"), "{}", error.detail);
    let long = json::object([("repair", letters(&word[..4]))]);
    assert_eq!(f.draft(long).status.code(), Some(code::ARGUMENT_FORM), "a repair has two or three turns");
}

/// Rule 4 with Jumble off: the part is the word of the first letters, it keeps the whole's label and it reads the
/// whole's records, so a write of one makes it stale too.
#[test]
fn a_part_of_a_programs_word_keeps_its_label_and_its_records() {
    let mut f = off(&[]);
    let moves = [1, -7, 20, 33, -41, 1];
    f.keep("tool/word", &moves, PROGRAM);
    let record = json::object([("record", text("tool/word"))]);
    let whole = f.preview(record.clone());
    let label = f.layer.preview().unwrap().source.clone().expect("the program's label");
    // The script is the program that the record's block names. No host said which document holds it.
    let origin = format!(r#"{{"document":null,"kind":"script","source":"{SOURCE}"}}"#);
    assert_eq!(f.layer.preview().unwrap().origin.as_ref().unwrap().to_json().canonical(), origin);
    let first = f.preview(part(whole, 4));
    let part_of = f.layer.preview().unwrap().clone();
    assert_eq!(part_of.source.as_ref(), Some(&label));
    let cut_origin = part_of.origin.as_ref().unwrap().to_json().canonical();
    assert_eq!(cut_origin, format!(r#"{{"first":4,"from":{origin},"kind":"part","of":6}}"#));
    assert_eq!(at(&part_of.effect_json(), &["source"]), &label);
    f.preview(recipe(&moves[..4]));
    let inline = f.layer.preview().unwrap();
    assert_eq!((&part_of.literal, &part_of.effect.net_sha256), (&inline.literal, &inline.effect.net_sha256));
    assert_eq!(part_of.end.as_ref().map(|end| end.digest()), inline.end.as_ref().map(|end| end.digest()));
    assert_eq!(f.draft(part(first, 2)).status.code(), Some(code::PREVIEW_REPLACED));

    // A record written after the cut makes the part stale, and a stale preview is not cut.
    let whole = f.preview(record);
    let cut = f.preview(part(whole, 3));
    f.show(cut);
    f.wait(250);
    f.keep("tool/word", &[5], PROGRAM);
    assert_eq!(f.end(), by(cut, "stale", text(code::REVISION_CHANGED), Value::Null));
    assert_eq!(f.draft(part(cut, 1)).status.code(), Some(code::REVISION_CHANGED));
    let receipt = f.call(EXECUTE, json::object([("preview", int(cut))]));
    assert_eq!(receipt.status.code(), Some(code::REVISION_CHANGED));

    // The solver's own words, by their kind, and one shown part commits.
    f.keep("mine", &[2, 3], MANUAL);
    f.keep("old", &[2, 3], IMPORTED);
    f.keep("some", &[2, 3], r#"{"author":"own"}"#);
    for (draft, origin) in [
        (json::object([("record", text("mine"))]), Some(Origin::Typed)),
        (json::object([("record", text("old"))]), Some(Origin::Import)),
        (json::object([("record", text("some"))]), None),
        (recipe(&[2]), Some(Origin::Turn)),
        (recipe(&[2, 3]), Some(Origin::Typed)),
    ] {
        f.preview(draft);
        assert_eq!(f.layer.pending_preview().unwrap().origin, origin);
    }
    let whole = f.layer.pending_preview().unwrap().id;
    let cut = f.preview(part(whole, 1));
    f.show(cut);
    f.wait(250);
    assert!(committed(&f.call(EXECUTE, json::object([("preview", int(cut))]))));
    assert_eq!(f.layer.revision().state, 1);
}

/// ADR-D01.9: a word that a run prepared commits only after the settle interval, and so does a part that the solver cuts
/// from it, and a part of that part, though the solver saw no preview before it. A part of the solver's own word, which
/// was not shown either, commits on its first frame.
#[test]
fn a_part_of_a_runs_word_settles_like_the_whole() {
    let press = |f: &mut Fixture, id: u64| f.call(EXECUTE, json::object([("preview", int(id))]));
    for cuts in 0..3 {
        let mut f = off(&[]);
        assert!(matches!(f.call(TOOL, json::object([])).status, Status::Running(_)));
        let run = f.layer.take_program_job().expect("the tool's job").run();
        let invocation = Invocation {
            command: format!("{run}/1"),
            row: PREVIEW.into(),
            args: json::object([("draft", recipe(&[1, -7, 20, 33]))]),
            token: None,
            epoch: f.layer.revision().epoch,
            budget: None,
        };
        let receipt = f.layer.invoke(&Caller::Runtime { run }, invocation);
        let Status::Running(mut id) = receipt.status else { panic!("{:?}", receipt.status) };
        assert_eq!(f.layer.run_jobs(), 1);
        for cut in 0..cuts {
            id = f.preview(part(id, 3 - cut));
        }
        assert_eq!(f.layer.pending_preview().map(|preview| (preview.id, preview.replaced)), Some((id, None)));
        f.show(id);
        let receipt = press(&mut f, id);
        assert_eq!(receipt.status.code(), Some(code::PREVIEW_SETTLING), "{cuts} cuts: {:?}", receipt.status);
        f.wait(249);
        assert_eq!(press(&mut f, id).status.code(), Some(code::PREVIEW_SETTLING), "{cuts} cuts");
        f.wait(1);
        assert!(committed(&press(&mut f, id)), "{cuts} cuts");
    }

    let mut f = off(&[]);
    let whole = f.preview(recipe(&[1, -7, 20, 33]));
    let cut = f.preview(part(whole, 3));
    f.show(cut);
    assert!(committed(&press(&mut f, cut)));
}

/// Rule 5: a preview ends as dropped, stale or committed, which is readable until the next one; and the status names the
/// frame that first showed it and what is left of the interval.
#[test]
fn the_three_ends_stay_readable_until_the_next_preview() {
    let mut f = off(&[]);
    let none = f.layer.preview_status();
    assert_eq!((at(&none, &["preview"]), at(&none, &["end"])), (&Value::Null, &Value::Null));
    assert_eq!(at(&none, &["interval_ms"]), &Value::Int(250));

    let first = f.preview(recipe(&[1]));
    assert_eq!(at(&f.layer.preview_status(), &["presented"]), &Value::Bool(false));
    f.show(first);
    let shown = f.layer.preview_status();
    assert_eq!((at(&shown, &["preview"]), at(&shown, &["presented"])), (&int(first), &Value::Bool(true)));
    assert_eq!((at(&shown, &["sequence"]), at(&shown, &["remaining_ms"])), (&Value::Int(1), &Value::Int(0)));
    let second = f.preview(recipe(&[2]));
    assert_eq!(at(&f.layer.preview_status(), &["remaining_ms"]), &Value::Int(250), "it replaced a shown one");
    f.show(second);
    f.show(second);
    f.wait(160);
    let shown = f.layer.preview_status();
    assert_eq!((at(&shown, &["sequence"]), at(&shown, &["remaining_ms"])), (&Value::Int(2), &Value::Int(90)));
    assert_eq!(at(&shown, &["end"]), &Value::Null);

    assert!(matches!(f.call(CANCEL, json::object([("preview", int(second))])).status, Status::Completed(_)));
    assert_eq!(f.end(), by(second, "dropped", Value::Null, Value::Null));
    assert_eq!(at(&f.layer.preview_status(), &["preview"]), &Value::Null);

    // A preview the protection leaves behind is stale in its slot, and one whose state moved is gone but still named.
    let third = f.preview(recipe(&[3]));
    assert_eq!(f.end(), Value::Null, "the next preview clears it");
    f.policy("strict");
    let status = f.layer.preview_status();
    assert_eq!(at(&status, &["preview"]), &int(third));
    assert_eq!(at(&status, &["end"]), &by(third, "stale", text(code::REVISION_CHANGED), Value::Null));
    let fourth = f.preview(recipe(&[4]));
    let revision = f.layer.revision().to_json();
    assert!(committed(&f.call(JUMBLE_ON_ROW, json::object([("revision", revision)]))));
    assert_eq!(f.end(), by(fourth, "stale", text(code::REVISION_CHANGED), Value::Null));

    let mut f = off(&[]);
    let fifth = f.preview(recipe(&[1, 2]));
    f.show(fifth);
    let receipt = f.call(EXECUTE, json::object([("preview", int(fifth))]));
    let Status::Committed(done) = &receipt.status else { panic!("{:?}", receipt.status) };
    assert_eq!(f.end(), by(fifth, "committed", Value::Null, text(&done.event)));
}

/// The note of a committed word says where the word came from, as its preview did, and says the same in the next opening.
/// The kind follows from what the word is and not from the row that commits it.
#[test]
fn the_note_of_each_word_says_the_origin_that_its_preview_said() {
    let mut f = off(&[]);
    f.keep("mine", &[2, 3], MANUAL); // 1
    f.keep("old", &[4, 5, 6], IMPORTED); // 2
    f.keep("tool/word", &[7, 8], PROGRAM); // 3
    f.keep("some", &[9, 10], UNSAID); // 4
    let record = |name: &str| json::object([("record", text(name))]);
    let script = || Origin::Script { document: None, source: Some(SOURCE.to_owned()) };
    let mut expected = Vec::new();
    let commit = |f: &mut Fixture, row: &str, draft: Value, cut: Option<i64>, origin: Option<Origin>| {
        let mut id = f.preview(draft);
        if let Some(first) = cut {
            id = f.preview(part(id, first));
        }
        f.show(id);
        f.wait(250);
        let said = f.layer.pending_preview().unwrap().origin.clone();
        assert_eq!(said, origin);
        let status = f.layer.preview_status();
        assert_eq!(at(&status, &["origin"]), &origin.as_ref().map_or(Value::Null, Origin::to_json));
        let args = if row == JUMBLE_WORD_ROW { f.commit_args() } else { json::object([("preview", int(id))]) };
        let receipt = f.call(row, args);
        assert!(committed(&receipt), "{:?}", receipt.status);
        assert_eq!(f.layer.store().notes.last_key_value().unwrap().1.origin, origin);
        origin
    };
    for (draft, cut, origin) in [
        (recipe(&[1]), None, Some(Origin::Turn)),
        (recipe(&[1, -7]), None, Some(Origin::Typed)),
        (record("mine"), None, Some(Origin::Typed)),
        (record("old"), None, Some(Origin::Import)),
        (record("old"), Some(2), Some(Origin::Import.part(2, 3))),
        (record("tool/word"), None, Some(script())),
        (record("tool/word"), Some(1), Some(script().part(1, 2))),
        (record("some"), None, None),
        (record("some"), Some(1), None),
    ] {
        expected.push(commit(&mut f, EXECUTE, draft, cut, origin));
    }
    let revision = f.layer.revision().to_json();
    assert!(committed(&f.call(JUMBLE_ON_ROW, json::object([("revision", revision)]))));
    expected.push(Some(Origin::Workspace));
    let word = |kind: &str, word: &[Twist]| json::object([(kind, letters(word))]);
    let back = |word: &[Twist]| word.iter().rev().map(inverse).collect::<Vec<_>>();
    for (draft, cut, origin) in [
        (word("letters", &items([12])), None, Some(Origin::Turn)),
        (word("letters", &back(&items([12]))), None, Some(Origin::Turn)),
        (word("letters", &items([12, 30, 45])), None, Some(Origin::Typed)),
        (word("letters", &back(&items([12, 30, 45]))), None, Some(Origin::Typed)),
        (word("letters", &items([12, 30, 45])), Some(2), Some(Origin::Typed.part(2, 3))),
        (word("letters", &back(&items([12, 30]))), None, Some(Origin::Typed)),
        (word("repair", &journal(3)), None, Some(Origin::Typed)),
    ] {
        expected.push(commit(&mut f, JUMBLE_WORD_ROW, draft, cut, origin));
    }

    let check = |layer: &CommandLayer| {
        let said = |history: &str| {
            let page = json::object([
                ("history", text(history)),
                ("limit", int(200)),
                ("before", Value::Null),
                ("at", Value::Null),
            ]);
            let page = layer.history_page(&page).unwrap();
            let entries = at(&page, &["entries"]).as_array().unwrap().iter().rev();
            entries.map(|entry| at(entry, &["origin"]).clone()).collect::<Vec<_>>()
        };
        let expected: Vec<_> =
            expected.iter().map(|origin| origin.as_ref().map_or(Value::Null, Origin::to_json)).collect();
        assert_eq!(said("moves"), expected);
        // The four records stand in the desk's history (ADR-D01.14).
        assert_eq!(said("desk"), vec![Origin::Workspace.to_json(); 4]);
    };
    check(&f.layer);
    let (table, store) = (Table::h08().with_drafts(), f.layer.store().clone());
    let again = CommandLayer::open_with_menu(kernel(), table, Secret::fixed(SECRET), store, ctx(), pinned()).unwrap();
    assert_eq!(again.recovery(), None);
    check(&again);
}

/// The drafts of a menu word and of a part are the solver's; a run prepares neither. A menu word needs Jumble on.
#[test]
fn only_the_solver_previews_a_menu_word_or_cuts_one() {
    let mut f = off(&[]);
    let word = json::object([("letters", letters(&journal(1)))]);
    assert_eq!(f.draft(word.clone()).status.code(), Some(MENU_WORD_NEEDS_JUMBLE_ON));
    let mut f = on(&[]);
    for bad in [Value::Array(Vec::new()), Value::Int(1)] {
        assert_eq!(f.draft(json::object([("letters", bad)])).status.code(), Some(code::ARGUMENT_FORM));
    }
    let pending = f.preview_word(&journal(3));
    let receipt = f.call(TOOL, json::object([]));
    assert!(matches!(receipt.status, Status::Running(_)), "{:?}", receipt.status);
    let run = f.layer.take_program_job().expect("the tool's job").run();
    let repair = json::object([("repair", letters(&journal(2)))]);
    for (n, draft) in [word, repair, part(pending, 1)].into_iter().enumerate() {
        let invocation = Invocation {
            command: format!("{run}/{n}"),
            row: PREVIEW.into(),
            args: json::object([("draft", draft)]),
            token: None,
            epoch: f.layer.revision().epoch,
            budget: None,
        };
        let receipt = f.layer.invoke(&Caller::Runtime { run: run.clone() }, invocation);
        assert_eq!(receipt.status.code(), Some(code::NOT_GRANTED));
    }
    assert_eq!(f.layer.pending_preview().map(|preview| preview.id), Some(pending));
}

/// A long word's preview gives the poses after any of its letters, from the states it keeps on its way.
#[test]
fn a_long_words_prefixes_are_its_own_replay() {
    let mut f = on(&[]);
    let word = items((0..70).map(|i| 12 + i % 48));
    f.preview_word(&word);
    let preview = f.layer.word_preview().unwrap();
    for first in [0, 1, 2, 3, 35, 68, 69, 70] {
        assert_eq!(preview.prefix(&ctx(), first).unwrap().digest(&ctx()), poses(&word[..first]), "the first {first}");
    }
}

/// EV4.18 and rule 2: a recorded word commit stores no preview number, waits for a fresh preview of its letters, and
/// commits it; another word shown at the step is refused.
#[test]
fn a_recorded_word_plays_again_through_a_fresh_preview() {
    let mut f = on(&[]);
    let word = journal(2);
    assert!(matches!(f.call(RECORDING_START_ROW, json::object([("name", text("w"))])).status, Status::Completed(_)));
    let id = f.preview_word(&word);
    f.show(id);
    let args = f.commit_args();
    assert!(committed(&f.call(JUMBLE_WORD_ROW, args)));
    f.call(RECORDING_STOP_ROW, json::object([("recording", text("w"))]));
    let steps = &f.layer.recording("w").expect("the recording").steps;
    let step = steps.iter().find(|step| step.row == JUMBLE_WORD_ROW).expect("the word's step");
    assert_eq!(step.arguments.get("preview"), None, "{}", step.arguments.canonical());
    let at_word = steps.iter().position(|step| step.row == JUMBLE_WORD_ROW).unwrap();
    let hint = f.layer.undo_hint(Direction::Undo).unwrap();
    assert!(committed(&f.call("session.undo", json::object([("hint", hint.to_json())]))));

    let from = json::object([("recording", text("w")), ("from", int(at_word))]);
    assert!(matches!(f.call(RECORDING_PLAY_ROW, from).status, Status::Running(_)));
    f.layer.run_jobs();
    let other = f.preview_word(&journal(1));
    f.show(other);
    f.wait(250);
    let refused = f.shell.step(&mut f.layer, "w", false).unwrap_err();
    assert_eq!(refused.code, code::STALE_RECORDING_STEP);
    let fresh = f.shell.step_preview(&mut f.layer, "w").unwrap();
    let Status::Running(id) = fresh.status else { panic!("{:?}", fresh.status) };
    f.layer.run_jobs();
    f.show(id);
    f.wait(250);
    let receipt = f.shell.step(&mut f.layer, "w", false).unwrap();
    assert!(matches!(&receipt.status, Status::Committed(done) if done.post == poses(&word)), "{:?}", receipt.status);
    // The recording proposed the word, so nobody is known to have entered it.
    assert_eq!(f.layer.store().notes.last_key_value().unwrap().1.origin, None);
}
