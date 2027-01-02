//! K2, the solver's working orbit, the two buffers and the opening of one lock (draft). Each test is one case that must
//! never happen.

use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use c600_command::layer::roles::{self, Place, Roles};
use c600_command::layer::solving;
use c600_command::{
    code, Caller, CommandLayer, Direction, Error, Fate, HeadlessFrames, Invocation, MemoryStore, Overlay, Provenance,
    Receipt, RecordValue, RecordWrite, Secret, Shell, Status, Table, Transaction, TransactionKind, JUMBLE_ON_ROW,
    POLICY_ROW, RECORD_ROW,
};
use c600_jumble::completion::PieceIssue;
use c600_jumble::twist::Menu;
use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use c600_kernel::{Kernel, ProtectionMode, PIECES};
use c600_names::{Names, Object};

const SWITCH: &str = "orbit.switch";
const ASSIGN: &str = "buffer.assign";
const UNLOCK: &str = "protection.orbit.unlock";
const LOCK: &str = "protection.orbit.set";
const TARGET: &str = "target.current.set";
const FRAME: &str = "target.frame.set";

const ORBIT_RECORD: &str = "solving/orbit";
const A_RECORD: &str = "solving/buffer/a";
const B_RECORD: &str = "solving/buffer/b";
const TARGET_RECORD: &str = "solving/target";
const FRAME_RECORD: &str = "solving/frame";

/// Positions of O33, by their numbers. None is one of the certified buffers 2712 and 175618.
const O33: [i64; 4] = [115, 237, 364, 431];
/// Positions of O30.
const O30: [i64; 3] = [83, 91, 97];

/// The kernel, the engine's context and the record of the pinned menu.
fn model() -> &'static (Arc<Kernel>, Arc<Context>, Value) {
    static MODEL: OnceLock<(Arc<Kernel>, Arc<Context>, Value)> = OnceLock::new();
    MODEL.get_or_init(|| {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let context = Arc::new(Context::load(&repo.join("assets")).unwrap());
        let bytes = std::fs::read(repo.join("research/jumbling/fixtures/wj-I_a.json")).unwrap();
        let menu = json::parse(&bytes).unwrap().get("menu").unwrap().clone();
        (Arc::new(Kernel::load(&repo.join("assets")).unwrap()), context, menu)
    })
}

/// A place as a refusal writes it: the name of the model, `@O33.C7.d`.
fn at(position: i64) -> String {
    static NAMES: OnceLock<Names> = OnceLock::new();
    let names = NAMES.get_or_init(|| Names::new(model().0.clone(), model().1.clone()).unwrap());
    names.typed(Object::Position(position as usize)).unwrap()
}

fn secret() -> Secret {
    Secret::fixed([9; 32])
}

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn one(name: &str, value: Value) -> Value {
    json::object([(name, value)])
}

fn orbit(n: i64) -> Value {
    one("orbit", Value::Int(n))
}

fn assign(role: &str, position: i64) -> Value {
    json::object([("role", text(role)), ("position", Value::Int(position))])
}

fn unlock(n: i64) -> Value {
    json::object([("orbit", Value::Int(n)), ("confirm", Value::Bool(true))])
}

fn lock(orbits: &[i64]) -> Value {
    let orbits = Value::Array(orbits.iter().copied().map(Value::Int).collect());
    json::object([("orbits", orbits), ("confirm", Value::Bool(true))])
}

fn target(piece: i64, destination: i64) -> Value {
    json::object([("piece", Value::Int(piece)), ("destination", Value::Int(destination))])
}

struct Reader;

impl Provenance for Reader {
    fn check(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }

    fn admit(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }
}

struct Fixture {
    layer: CommandLayer,
    shell: Shell,
    frames: HeadlessFrames,
}

fn fixture() -> Fixture {
    begun(true)
}

/// A new solve, with or without the pinned menu and its exact model.
fn begun(pinned: bool) -> Fixture {
    let (kernel, context, menu) = model();
    let (start, free) = (kernel.solved(), kernel.protected_set(&[]).unwrap());
    let (table, store) = (Table::h08().with_drafts(), MemoryStore::default());
    let mut layer = CommandLayer::new(kernel.clone(), table, secret(), store, "solve", start, free);
    if pinned {
        layer.pin_menu(context.clone(), Menu::from_record(context, menu).unwrap()).unwrap();
    }
    layer.set_provenance(Box::new(Reader));
    layer.set_settle(Duration::ZERO);
    let mut f = Fixture { layer, shell: Shell::new(secret(), "shell"), frames: HeadlessFrames::new() };
    f.session("session.new");
    f
}

fn reopen(store: MemoryStore) -> CommandLayer {
    let (kernel, context, menu) = model();
    let (table, menu) = (Table::h08().with_drafts(), Menu::from_record(context, menu).unwrap());
    CommandLayer::open_with_menu(kernel.clone(), table, secret(), store, context.clone(), menu).unwrap()
}

/// All that the solver sees of the roles, the locks and the policy, with the puzzle that it belongs to.
type Seen = (Roles, Vec<usize>, ProtectionMode, String);

fn seen(layer: &CommandLayer) -> Seen {
    let digest = layer.snapshot().digest().to_owned();
    (layer.roles().unwrap(), layer.protected().orbits().to_vec(), layer.policy(), digest)
}

fn place(position: i64, occupant: i64) -> Option<Place> {
    Some(Place { position, occupant: Some(occupant) })
}

/// What `roles` answers when the solver named nothing in this solve.
fn nothing() -> Roles {
    Roles { orbit: None, target: None, buffers: [None, None], certified: None }
}

impl Fixture {
    fn call(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    /// Presses `row`, which must become one action, and gives its number.
    #[track_caller]
    fn done(&mut self, row: &str, args: Value) -> u64 {
        let actions = self.layer.store().log.len();
        let status = self.call(row, args).status;
        assert!(matches!(status, Status::Committed(_) | Status::Completed(_)), "{row}: {status:?}");
        assert_eq!(self.layer.store().log.len(), actions + 1, "{row} is one action");
        self.layer.position().order
    }

    /// Presses `row`, which must be refused with `code` and these words, and must write nothing.
    #[track_caller]
    fn refused(&mut self, row: &str, args: Value, code: &str, words: &str) {
        let stands = |f: &Fixture| (f.layer.store().log.len(), f.layer.records().clone(), seen(&f.layer));
        let before = stands(self);
        let status = self.call(row, args).status;
        let Status::Refused(error) = status else { panic!("{row} is not refused: {status:?}") };
        assert_eq!((error.code, error.detail.as_str()), (code, words), "{row}");
        assert_eq!(stands(self), before, "{row} left something");
    }

    fn session(&mut self, row: &str) -> u64 {
        self.done(row, json::object([("session", text("solve")), ("confirm", Value::Bool(true))]))
    }

    #[track_caller]
    fn commit(&mut self, draft: Value) -> Status {
        let status = self.call("operation.preview", one("draft", draft)).status;
        let Status::Running(id) = status else { panic!("{status:?}") };
        self.layer.run_jobs();
        if self.frames.present(&mut self.shell, &mut self.layer, id).is_err() {
            return self.layer.preview().map_or(Status::Accepted, |_| Status::Accepted);
        }
        self.call("operation.execute", one("preview", Value::Int(id as i64))).status
    }

    #[track_caller]
    fn turn(&mut self, letters: &[i64]) {
        let moves = Value::Array(letters.iter().copied().map(Value::Int).collect());
        let word = json::object([("kind", text("word")), ("moves", moves)]);
        let status = self.commit(one("recipe", Value::Array(vec![word])));
        assert!(matches!(status, Status::Committed(_)), "{status:?}");
    }

    /// Mixes the puzzle, which begins another solve.
    fn scramble(&mut self) {
        let args = json::object([("seed", Value::Int(7)), ("length", Value::Int(20)), ("phase", text("Core"))]);
        self.done("session.scramble", args);
        let status = self.commit(solving::draft_ref());
        assert!(matches!(status, Status::Committed(_)), "{status:?}");
    }

    /// A step of the history that the roles stand in.
    #[track_caller]
    fn step(&mut self, direction: Direction) {
        let hint = self.layer.desk_hint(direction).expect("a target");
        let row = if direction == Direction::Undo { "desk.undo" } else { "desk.redo" };
        self.done(row, json::object([("hint", hint.to_json()), ("confirm", Value::Bool(true))]));
    }

    /// A step back over a turn, a scramble or an opening.
    #[track_caller]
    fn back(&mut self) {
        let hint = self.layer.undo_hint(Direction::Undo).expect("a target");
        self.done("session.undo", json::object([("hint", hint.to_json()), ("confirm", Value::Bool(true))]));
    }

    #[track_caller]
    fn forward(&mut self) {
        let hint = self.layer.undo_hint(Direction::Redo).expect("a target");
        self.done("session.redo", json::object([("hint", hint.to_json()), ("confirm", Value::Bool(true))]));
    }

    fn undo(&mut self) {
        self.step(Direction::Undo);
    }

    fn redo(&mut self) {
        self.step(Direction::Redo);
    }

    /// O33 with a Target and two buffers that the solver chose, none of them certified.
    fn roles_of_o33(&mut self) {
        self.done(SWITCH, orbit(33));
        self.done(TARGET, target(O33[2], O33[3]));
        self.done(ASSIGN, assign("A", O33[0]));
        self.done(ASSIGN, assign("B", O33[1]));
    }

    /// The solve opened again from what its journal says as text, as one on a disk is read.
    fn reopened(&self) -> CommandLayer {
        let store = self.layer.store().clone();
        for transaction in &store.log {
            let written = json::parse(transaction.to_json().canonical().as_bytes()).unwrap();
            let read = Transaction::from_json(&written);
            assert_eq!(read.as_ref(), Some(transaction), "the journal does not read back");
        }
        let layer = reopen(store);
        assert!(layer.recovery().is_none(), "{:?}", layer.recovery());
        layer
    }
}

/// The piece in every position, counted from the labels alone.
fn occupants(layer: &CommandLayer) -> Vec<Option<i64>> {
    let (labels, slot_piece) = (layer.snapshot().labels(), &model().1.model.slot_piece);
    let mut found: Vec<Option<i64>> = vec![None; PIECES];
    for (slot, &position) in slot_piece.iter().enumerate() {
        let piece = i64::from(slot_piece[labels[slot] as usize]);
        let held = found[position as usize].get_or_insert(piece);
        assert_eq!(*held, piece, "a position with parts of two pieces");
    }
    found
}

/// The positions of `orbit` whose stickers are not all home, by their numbers, each with what is wrong.
fn unfinished(layer: &CommandLayer, orbit: i64) -> Vec<(i64, Option<i64>, PieceIssue)> {
    let (labels, model) = (layer.snapshot().labels(), &model().1.model);
    let mut wrong = std::collections::BTreeSet::new();
    for (slot, &position) in model.slot_piece.iter().enumerate() {
        if labels[slot] != slot as i32 && i64::from(model.orbit_id[position as usize]) == orbit {
            wrong.insert(position as usize);
        }
    }
    let occupants = occupants(layer);
    let issue = |position: usize| match occupants[position] {
        Some(piece) if piece == position as i64 => PieceIssue::TurnedInPlace,
        _ => PieceIssue::Moved,
    };
    wrong.into_iter().map(|position| (position as i64, occupants[position], issue(position))).collect()
}

// ----- 1 -----

/// Never: a role, a lock or the policy is another after closing and opening again, or after steps back and forward; a
/// role of an undone step is still shown. The locks and the policy stand in no history (ADR-D01.14), but in a solve of an
/// earlier build, whose moves held them with the roles.
#[test]
fn roles_locks_and_policy_open_again_as_they_were() {
    let mut f = fixture();
    let mut stood = vec![seen(&f.layer)];
    assert_eq!(stood[0].0, nothing());
    let acts: [(&str, Value); 8] = [
        (SWITCH, orbit(33)),
        (TARGET, target(O33[2], O33[3])),
        (ASSIGN, assign("A", O33[0])),
        (ASSIGN, assign("B", O33[1])),
        (ASSIGN, assign("B", 175618)),
        (LOCK, lock(&[2, 5, 30])),
        (UNLOCK, unlock(5)),
        (POLICY_ROW, json::object([("policy", text("strict")), ("confirm", Value::Bool(true))])),
    ];
    for (row, args) in acts {
        f.done(row, args);
        stood.push(seen(&f.layer));
        assert_eq!(seen(&f.reopened()), *stood.last().unwrap(), "{row}, opened again");
    }
    let (roles, locked, policy, _) = stood.last().unwrap();
    assert_eq!(roles.orbit, Some(33));
    assert_eq!(roles.buffers, [place(O33[0], O33[0]), place(175618, 175618)]);
    let named = roles.target.as_ref().unwrap();
    assert_eq!((&named.place, named.wanted, named.wanted_at), (&place(O33[3], O33[3]).unwrap(), O33[2], Some(O33[2])));
    assert!(named.current);
    assert_eq!((locked.as_slice(), *policy), (&[2, 30][..], ProtectionMode::Strict));

    let last = stood.len() - 1;
    let mut older = f.layer.store().clone();
    older.log.iter_mut().for_each(|action| action.history = None);
    let mut older =
        Fixture { layer: reopen(older), shell: Shell::new(secret(), "older"), frames: HeadlessFrames::new() };
    for at in (0..last).rev() {
        older.back();
        assert_eq!(seen(&older.layer), stood[at], "step {at} back");
        assert_eq!(seen(&older.reopened()), stood[at], "step {at} back, opened again");
    }
    for (at, then) in stood.iter().enumerate().skip(1) {
        older.forward();
        assert_eq!(seen(&older.layer), *then, "step {at} again");
    }
    assert_eq!(seen(&older.reopened()), stood[last]);

    // Of today's steps the five of the roles go back, under the locks and the policy as they stand.
    let under = |at: usize| (stood[at].0.clone(), stood[last].1.clone(), stood[last].2, stood[last].3.clone());
    for at in (0..5).rev() {
        f.undo();
        assert_eq!(seen(&f.layer), under(at), "role {at} back");
        assert_eq!(seen(&f.reopened()), under(at), "role {at} back, opened again");
    }
    assert_eq!(f.layer.desk_hint(Direction::Undo), None);
    for at in 1..=5 {
        f.redo();
        assert_eq!(seen(&f.layer), under(at), "role {at} again");
    }
    assert_eq!(seen(&f.reopened()), stood[last]);
}

/// Never: a role of one solve is shown for another. A scramble and a reset begin a solve in which nothing is named; a
/// step back over them gives the solve before, and the steps back over the names all that it had.
#[test]
fn another_solve_begins_without_roles_and_a_step_back_brings_them() {
    let reset = |f: &mut Fixture| {
        f.session("session.reset");
    };
    let begins: [fn(&mut Fixture); 2] = [Fixture::scramble, reset];
    for (which, begin) in begins.into_iter().enumerate() {
        let mut f = fixture();
        f.turn(&[1, 14]);
        f.roles_of_o33();
        let before = seen(&f.layer);
        begin(&mut f);
        assert_eq!(f.layer.roles().unwrap(), nothing(), "solve {which}");
        assert_eq!((roles::working_orbit(&f.layer), roles::buffers(&f.layer)), (None, [None, None]));
        assert_eq!(f.layer.working_orbit(), None, "the filter reads the orbit of the solve before");
        assert_eq!(f.reopened().roles().unwrap(), nothing(), "solve {which}, opened again");
        let words = "choose a working orbit first";
        f.refused(ASSIGN, assign("A", O33[0]), code::NAMED_OBJECT_INVALID, words);

        // The same orbit is named anew, and nothing of the solve before comes with it.
        f.done(SWITCH, orbit(33));
        let roles = f.layer.roles().unwrap();
        assert_eq!((roles.orbit, &roles.target, &roles.buffers), (Some(33), &None, &[None, None]), "solve {which}");
        f.done(ASSIGN, assign("B", O33[0]));
        assert_eq!(seen(&f.reopened()), seen(&f.layer));

        // The step back goes over the scramble or the opening alone. The names of the solve after it are not those of
        // this one, and the steps of their own history give this one's back.
        while f.layer.snapshot().digest() != before.3 {
            f.back();
        }
        assert_eq!(f.layer.roles().unwrap(), nothing(), "solve {which}, with the names of the solve after it");
        assert_eq!(seen(&f.reopened()), seen(&f.layer));
        f.undo();
        f.undo();
        assert_eq!(seen(&f.layer), before, "solve {which}");
        assert_eq!(seen(&f.reopened()), before, "solve {which}, opened again");
    }
}

// ----- 2 -----

/// Never: a switch loses the Target or a buffer without a way back, or one step brings back a part of them.
#[test]
fn a_switch_lets_all_three_go_and_one_undo_brings_all_three_back() {
    let mut f = fixture();
    f.roles_of_o33();
    let before =
        (seen(&f.layer), [ORBIT_RECORD, TARGET_RECORD, A_RECORD, B_RECORD].map(|r| f.layer.record(r).cloned()));
    f.done(SWITCH, orbit(30));
    let roles = f.layer.roles().unwrap();
    assert_eq!((roles.orbit, &roles.target, &roles.buffers), (Some(30), &None, &[None, None]));
    assert!(f.layer.current_target().is_none(), "the Target stays although the orbit changed");
    let after = seen(&f.layer);

    f.undo();
    let now = (seen(&f.layer), [ORBIT_RECORD, TARGET_RECORD, A_RECORD, B_RECORD].map(|r| f.layer.record(r).cloned()));
    assert_eq!(now, before);
    assert_eq!(seen(&f.reopened()), before.0);
    f.redo();
    assert_eq!(seen(&f.layer), after);
    assert_eq!(seen(&f.reopened()), after);
}

/// Never: an exchange of the buffers passes a state in which both stand at one place, takes two steps back, or is believed
/// from a journal with other places than the two that stood there.
#[test]
fn the_buffers_change_places_in_one_action() {
    let mut f = fixture();
    let swap = || assign("swap", O33[1]);
    f.done(SWITCH, orbit(33));
    f.done(ASSIGN, assign("A", O33[0]));
    f.refused(ASSIGN, swap(), code::NAMED_OBJECT_INVALID, "name both buffers first");
    f.done(ASSIGN, assign("B", O33[1]));
    f.refused(ASSIGN, assign("swap", O33[2]), code::NAMED_OBJECT_INVALID, "buffer B is not there any more");
    let before = seen(&f.layer);
    let order = f.done(ASSIGN, swap()) as usize;
    assert_eq!(roles::buffers(&f.layer), [Some(O33[1]), Some(O33[0])]);
    let after = seen(&f.layer);
    assert_eq!(seen(&f.reopened()), after);
    for change in [
        (|tx| tx.records[0].value.as_mut().unwrap().payload = one("position", Value::Int(O33[2])))
            as fn(&mut Transaction),
        |tx| tx.records.truncate(1),
        |tx| tx.caller = Caller::Runtime { run: "job-1".into() },
        |tx| tx.confirm = true,
    ] {
        let mut store = f.layer.store().clone();
        let at = store.log.iter().position(|tx| tx.records.len() == 2).unwrap();
        change(&mut store.log[at]);
        assert_eq!(reopen(store).recovery().unwrap().code, code::UNADMITTED_JOURNAL_ACTION);
    }
    f.undo();
    assert_eq!((seen(&f.layer), order > 0), (before, true));
    f.redo();
    assert_eq!(seen(&f.reopened()), after);
}

/// Never: letting the roles go costs the working orbit or a second step back, or is an action where none is named.
#[test]
fn the_roles_are_let_go_and_the_orbit_stays() {
    let mut f = fixture();
    f.roles_of_o33();
    let before = seen(&f.layer);
    f.done(SWITCH, orbit(33));
    let roles = f.layer.roles().unwrap();
    assert_eq!((roles.orbit, &roles.target, &roles.buffers), (Some(33), &None, &[None, None]));
    f.refused(SWITCH, orbit(33), code::NAMED_OBJECT_INVALID, "O33 is the working orbit already");
    let after = seen(&f.layer);
    assert_eq!(seen(&f.reopened()), after);
    f.undo();
    assert_eq!(seen(&f.layer), before);
}

/// Never: a write that did not land, or of which nobody knows whether it did, leaves half a switch.
#[test]
fn a_switch_lands_whole_or_not_at_all() {
    let lost = Error::new(code::COMMIT_FATE, "the disk is full");
    for (fate, writes) in [(Fate::RolledBack(lost), false), (Fate::Unknown, false), (Fate::Unknown, true)] {
        let mut f = fixture();
        f.roles_of_o33();
        let before = seen(&f.layer);
        let store = f.layer.store_mut();
        (store.unknown_writes, store.inject) = (writes, [fate].into());
        let status = f.call(SWITCH, orbit(30)).status;
        assert!(matches!(status, Status::Failed(_) | Status::UnknownOutcome), "{status:?}");
        assert_eq!(seen(&f.layer), before, "nothing is adopted before the write is known");
        let opened = seen(&f.reopened());
        let expected = match writes {
            false => before,
            true => {
                (Roles { orbit: Some(30), certified: opened.0.certified, ..nothing() }, before.1, before.2, before.3)
            }
        };
        assert_eq!(opened, expected, "written: {writes}");
    }
}

/// Never: a press that changes nothing takes an undo step, which would also throw away what a redo can bring back.
#[test]
fn naming_what_stands_already_writes_nothing() {
    let mut f = fixture();
    f.done(SWITCH, orbit(33));
    f.done(ASSIGN, assign("A", O33[0]));
    f.done(SWITCH, orbit(30));
    f.undo();
    f.refused(ASSIGN, assign("A", O33[0]), code::NAMED_OBJECT_INVALID, &format!("buffer A is at {} already", at(115)));
    f.undo();
    f.refused(SWITCH, orbit(33), code::NAMED_OBJECT_INVALID, "O33 is the working orbit already");
    f.redo();
    f.redo();
    assert_eq!(roles::working_orbit(&f.layer), Some(30));
}

/// Never: an orbit that is none, a position outside the working orbit, or two roles at one position.
#[test]
fn what_is_no_role_is_refused_in_words() {
    let mut f = fixture();
    let invalid = code::NAMED_OBJECT_INVALID;
    f.refused(ASSIGN, assign("A", O33[0]), invalid, "choose a working orbit first");
    for outside in [-1, 35] {
        f.refused(SWITCH, orbit(outside), invalid, &format!("orbit {outside} is out of range (0 to 34)"));
    }
    f.refused(SWITCH, json::object([]), code::ARGUMENT_FORM, r#"`orbit.switch` takes {"orbit": "OrbitId"}"#);
    for value in [Value::Null, text("O33")] {
        f.refused(SWITCH, one("orbit", value), code::ARGUMENT_FORM, "`orbit` is an orbit's number");
    }
    f.roles_of_o33();
    let three = "the Target and the buffers are three different positions";
    f.refused(ASSIGN, assign("A", O33[1]), invalid, &format!("buffer B is at {}: {three}", at(237)));
    f.refused(ASSIGN, assign("B", O33[0]), invalid, &format!("buffer A is at {}: {three}", at(115)));
    f.refused(ASSIGN, assign("B", O33[3]), invalid, &format!("the Target is at {}: {three}", at(431)));
    // The words name the place as the solver types it, and say its own orbit with that.
    assert!(at(O30[0]).starts_with("@O30.C"), "{}", at(O30[0]));
    for outside in [O30[0], 0] {
        f.refused(ASSIGN, assign("A", outside), invalid, &format!("{} is outside the working orbit O33", at(outside)));
    }
    f.refused(ASSIGN, assign("A", PIECES as i64), invalid, "Position must be an integer in 0..177119");
    let words = r#"`buffer.assign` takes {"position": "PositionId", "role": "A|B"}"#;
    f.refused(ASSIGN, json::object([("role", text("A"))]), code::ARGUMENT_FORM, words);
    for role in ["C", "a"] {
        f.refused(ASSIGN, assign(role, O33[0]), code::ARGUMENT_FORM, "`role` is A or B");
    }
}

// ----- 3 -----

/// Never: a lock is taken away without a confirmed press, or with it another lock; a lock that is on the list does not
/// refuse the next commit, or one that is not on it does.
#[test]
fn an_unlock_takes_the_named_lock_alone_and_only_confirmed() {
    let mut f = fixture();
    f.done(LOCK, lock(&[5, 30, 33]));
    let words = "releasing a protected orbit needs confirmation";
    for args in [orbit(30), json::object([("orbit", Value::Int(30)), ("confirm", Value::Bool(false))])] {
        f.refused(UNLOCK, args, code::CONFIRMATION_REQUIRED, words);
    }
    f.refused(UNLOCK, unlock(7), code::NAMED_OBJECT_INVALID, "O07 is not locked");
    f.refused(UNLOCK, unlock(35), code::NAMED_OBJECT_INVALID, "orbit 35 is out of range (0 to 34)");
    let protection = f.layer.revision().protection;
    f.done(UNLOCK, unlock(30));
    assert_eq!((f.layer.protected().orbits(), f.layer.revision().protection), (&[5, 33][..], protection + 1));
    let refused = |f: &mut Fixture| {
        let word = json::object([("kind", text("word")), ("moves", Value::Array(vec![Value::Int(1)]))]);
        !matches!(f.commit(one("recipe", Value::Array(vec![word]))), Status::Committed(_))
    };
    assert!(refused(&mut f), "every turn moves pieces of O05 and O33");
    f.done(UNLOCK, unlock(5));
    assert!(refused(&mut f), "every turn moves pieces of O33");
    f.done(UNLOCK, unlock(33));
    assert!(!refused(&mut f), "nothing is locked");
    // No step back closes a lock again: the solver does (ADR-D01.14). In a solve of an earlier build one does.
    let mut older = f.layer.store().clone();
    older.log.iter_mut().for_each(|action| action.history = None);
    let mut older =
        Fixture { layer: reopen(older), shell: Shell::new(secret(), "older"), frames: HeadlessFrames::new() };
    f.back();
    assert!([Direction::Undo, Direction::Redo].iter().all(|&way| f.layer.desk_hint(way).is_none()));
    // What is left to go back over is the opening alone.
    assert_eq!(f.layer.undo_hint(Direction::Undo).map(|hint| hint.target), Some(1));
    assert!(f.layer.protected().orbits().is_empty());
    f.done(LOCK, lock(&[33]));
    assert!(refused(&mut f), "the solver locked it again");
    assert_eq!(seen(&f.reopened()), seen(&f.layer));
    older.back();
    older.back();
    assert_eq!(older.layer.protected().orbits(), [33]);
    assert!(refused(&mut older), "the undo of the unlock locks again");
    assert_eq!(seen(&older.reopened()), seen(&older.layer));
}

// ----- 4 -----

/// Never: the program fills in a buffer, a Target or an orbit. The certified buffers are told as a fact beside them, for
/// each of the 35 orbits those of the star itself.
#[test]
fn nothing_is_chosen_for_the_solver() {
    let (kernel, context, _) = model();
    let mut f = fixture();
    for n in 0..35 {
        f.done(SWITCH, orbit(n));
        let roles = f.layer.roles().unwrap();
        assert_eq!((roles.orbit, &roles.target, &roles.buffers), (Some(n), &None, &[None, None]), "O{n:02}");
        let [a, b, third] = roles.certified.expect("every orbit has certified buffers");
        assert_eq!(kernel.orbit_buffers(n as usize), Some([a as usize, b as usize]));
        if [30, 33, 34].contains(&n) {
            // The three positions of the orbit that the star of the tree's root moves.
            let star =
                [("kind", text("star")), ("orbit", Value::Int(n)), ("node", Value::Int(0)), ("sign", Value::Int(1))];
            let star = kernel.recipe(&Value::Array(vec![json::object(star)])).unwrap();
            let effect = kernel.effect(&star).unwrap();
            let of = |slot: &i32| i64::from(context.model.slot_piece[*slot as usize]);
            let mut moved: Vec<i64> = effect.destination().iter().map(of).collect();
            moved.retain(|&p| i64::from(context.model.orbit_id[p as usize]) == n);
            moved.sort_unstable();
            moved.dedup();
            let mut told = vec![a, b, third];
            told.sort_unstable();
            assert_eq!(moved, told, "O{n:02}");
        }
    }
}

/// Never: the list of unfinished positions is ordered by anything but the number, leaves one out, or names a turned piece
/// as finished.
#[test]
fn the_unfinished_positions_come_by_number_and_none_is_missing() {
    let mut f = fixture();
    for n in [0, 33] {
        let none = f.layer.unfinished(n, None, 10).unwrap();
        assert_eq!((none.positions.len(), none.left, none.more), (0, Some(0), false), "O{n:02} of the solved puzzle");
    }
    f.scramble();
    let mut turned = 0;
    for n in 0..35 {
        let expected = unfinished(&f.layer, n);
        turned += expected.iter().filter(|(_, _, issue)| *issue == PieceIssue::TurnedInPlace).count();
        let (mut read, mut after) = (Vec::new(), None);
        loop {
            let page = f.layer.unfinished(n, after, 997).unwrap();
            assert_eq!(page.left, Some(expected.len()), "O{n:02}");
            read.extend(page.positions.iter().map(|at| (at.position, at.occupant, at.issue)));
            if !page.more {
                break;
            }
            assert_eq!(page.positions.len(), 997);
            after = page.positions.last().map(|at| at.position);
        }
        assert_eq!(read, expected, "O{n:02}");
        let row = &f.layer.completion().facts.unwrap().orbits[n as usize + 1];
        assert_eq!((row.orbit, row.pieces - row.home), (n as i32, expected.len()), "the same number as the facts");
    }
    assert!(turned > 0, "the mixed puzzle has no turned piece to tell");
    // A page behind the last position is empty and still says how many are left.
    let behind = f.layer.unfinished(33, Some(PIECES as i64), 5).unwrap();
    assert!(behind.positions.is_empty() && behind.left.unwrap() > 0);
    let refused = f.layer.unfinished(35, None, 5).unwrap_err();
    assert_eq!((refused.code, &*refused.detail), (code::NAMED_OBJECT_INVALID, "orbit 35 is out of range (0 to 34)"));
}

/// Never: a role tells another occupant than the one that sits there now, or a Target that was named before the last
/// commit passes for one that was named now.
#[test]
fn the_occupants_are_those_of_the_head() {
    let mut f = fixture();
    f.roles_of_o33();
    for letter in [3, 17, 400, 1100, 5, 88] {
        f.turn(&[letter]);
    }
    let (roles, occupants) = (f.layer.roles().unwrap(), occupants(&f.layer));
    let sits = |position: i64| Some(Place { position, occupant: occupants[position as usize] });
    assert_eq!(roles.buffers, [sits(O33[0]), sits(O33[1])]);
    let named = roles.target.unwrap();
    assert_eq!((Some(named.place), named.wanted, named.current), (sits(O33[3]), O33[2], false));
    assert_eq!(named.wanted_at, occupants.iter().position(|&piece| piece == Some(O33[2])).map(|p| p as i64));
}

// ----- 6 -----

/// Never: a journal without these records is refused, or one with a value that no press of the solver wrote is believed.
#[test]
fn a_journal_with_a_foreign_role_is_refused() {
    let mut plain = fixture();
    plain.turn(&[1]);
    plain.done(LOCK, lock(&[2]));
    assert_eq!(plain.reopened().roles().unwrap(), nothing(), "a journal from before the roles");

    let mut f = fixture();
    f.done(LOCK, lock(&[2, 5, 30]));
    f.roles_of_o33();
    f.done(SWITCH, orbit(30));
    f.done(UNLOCK, unlock(5));
    f.reopened();
    let value = |payload: Value, row: &str| Some(RecordValue { payload, provenance: row.into() });
    let at = |row: &str, nth: usize| {
        let log = f.layer.store().log.iter().enumerate();
        log.filter(|(_, tx)| tx.row == row).nth(nth).expect(row).0
    };
    let write = |tx: &mut Transaction, name: &str, to: Option<RecordValue>| {
        let mut writes = tx.record.iter_mut().chain(&mut tx.records);
        writes.find(|write| write.name == name).expect(name).value = to;
    };
    type Change<'a> = Box<dyn Fn(&mut Transaction) + 'a>;
    let (second, first, a, b, opened) = (at(SWITCH, 1), at(SWITCH, 0), at(ASSIGN, 0), at(ASSIGN, 1), at(UNLOCK, 0));
    let cases: Vec<(&str, usize, Change)> = vec![
        ("the Target stays", second, Box::new(|tx| tx.records.retain(|write| write.name != TARGET_RECORD))),
        ("buffer A stays", second, Box::new(|tx| tx.records.retain(|write| write.name != A_RECORD))),
        (
            "buffer B is another",
            second,
            Box::new(move |tx| write(tx, B_RECORD, value(one("position", Value::Int(O30[0])), ASSIGN))),
        ),
        ("the same orbit", second, Box::new(move |tx| write(tx, ORBIT_RECORD, value(orbit(33), SWITCH)))),
        ("no orbit", second, Box::new(move |tx| write(tx, ORBIT_RECORD, None))),
        ("an orbit that is none", first, Box::new(move |tx| write(tx, ORBIT_RECORD, value(orbit(35), SWITCH)))),
        (
            "more than an orbit",
            first,
            Box::new(move |tx| {
                let more = json::object([("orbit", Value::Int(33)), ("next", Value::Int(34))]);
                write(tx, ORBIT_RECORD, value(more, SWITCH));
            }),
        ),
        ("another maker", first, Box::new(move |tx| write(tx, ORBIT_RECORD, value(orbit(33), "a run")))),
        ("a record beside them", first, Box::new(|tx| tx.records.push(RecordWrite { name: "x".into(), value: None }))),
        ("another result", first, Box::new(|tx| tx.result = Some("0".repeat(64)))),
        ("a run switched", first, Box::new(|tx| tx.caller = Caller::Runtime { run: "job-1".into() })),
        ("another row switched", first, Box::new(|tx| tx.row = "filter.apply".into())),
        ("a set of the solver switched", first, Box::new(|tx| tx.row = "set.save".into())),
        (
            "one record alone",
            first,
            Box::new(|tx| {
                tx.kind = TransactionKind::Record;
                tx.record = tx.records.iter().find(|write| write.name == ORBIT_RECORD).cloned();
                (tx.records, tx.job, tx.result) = (Vec::new(), None, None);
            }),
        ),
        (
            "a buffer in another orbit",
            a,
            Box::new(move |tx| write(tx, A_RECORD, value(one("position", Value::Int(O30[0])), ASSIGN))),
        ),
        (
            "two buffers at one place",
            b,
            Box::new(move |tx| write(tx, B_RECORD, value(one("position", Value::Int(O33[0])), ASSIGN))),
        ),
        (
            "a buffer at the Target",
            b,
            Box::new(move |tx| write(tx, B_RECORD, value(one("position", Value::Int(O33[3])), ASSIGN))),
        ),
        ("a buffer under another row", a, Box::new(|tx| tx.row = RECORD_ROW.into())),
        ("a buffer as the Target", a, Box::new(|tx| tx.row = TARGET.into())),
        (
            "a buffer row that writes the orbit",
            a,
            Box::new(|tx| tx.record.as_mut().unwrap().name = ORBIT_RECORD.into()),
        ),
        (
            "a buffer row that writes the Target",
            a,
            Box::new(|tx| tx.record.as_mut().unwrap().name = TARGET_RECORD.into()),
        ),
        ("a run named a buffer", a, Box::new(|tx| tx.caller = Caller::Runtime { run: "job-1".into() })),
        ("an unlock of two", opened, Box::new(|tx| tx.orbits = vec![2])),
        ("an unlock of another", opened, Box::new(|tx| tx.orbits = vec![2, 5, 30, 33])),
        ("an unlock that locks", opened, Box::new(|tx| tx.orbits = vec![2, 31])),
        ("an unlock of none", opened, Box::new(|tx| tx.orbits = vec![2, 5, 30])),
        ("an unlock without its confirmation", opened, Box::new(|tx| tx.confirm = false)),
        ("a run unlocked", opened, Box::new(|tx| tx.caller = Caller::Runtime { run: "job-1".into() })),
        ("an unlock as a switch", opened, Box::new(|tx| tx.row = SWITCH.into())),
    ];
    for (what, order, change) in cases {
        let mut store = f.layer.store().clone();
        change(&mut store.log[order]);
        let opened = reopen(store);
        let why = opened.recovery().unwrap_or_else(|| panic!("{what} is believed"));
        assert_eq!(why.code, code::UNADMITTED_JOURNAL_ACTION, "{what}: {why:?}");
        assert_eq!(opened.position().order, order as u64, "{what}: what stood before it stands");
    }
}

/// Never: a language module takes the place of a row that decides a role.
#[test]
fn no_entry_serves_a_role_row() {
    let mut table = Table::h08().with_drafts();
    for row in [SWITCH, ASSIGN, UNLOCK] {
        let overlay = Overlay { module: "tools/own".into(), entry: "run".into() };
        assert_eq!(table.serve_row(row, overlay).unwrap_err().code, code::OVERLAY_ROW_CONFLICT, "{row}");
    }
}

/// Never: another row or a run writes the working orbit, a buffer or, as a switch, the Target.
#[test]
fn only_the_role_rows_write_the_roles() {
    let mut f = fixture();
    let words = "only the role rows write the working orbit and the buffers";
    for name in [ORBIT_RECORD, A_RECORD, B_RECORD] {
        let args = json::object([("payload", orbit(3)), ("provenance", text("ok")), ("record", text(name))]);
        f.refused(RECORD_ROW, args, code::ARGUMENT_FORM, words);
    }
    f.done(LOCK, lock(&[5]));
    for (row, args) in [(SWITCH, orbit(3)), (ASSIGN, assign("A", 7)), (UNLOCK, unlock(5))] {
        let before = (seen(&f.layer), f.layer.store().log.len());
        let command = format!("run/{row}");
        let epoch = f.layer.revision().epoch;
        let run = Invocation { command, row: row.into(), args, token: None, epoch, budget: None };
        let status = f.layer.invoke(&Caller::Runtime { run: "stray".into() }, run).status;
        assert!(!matches!(status, Status::Completed(_) | Status::Running(_)), "{row}: {status:?}");
        assert_eq!((seen(&f.layer), f.layer.store().log.len()), before, "{row}");
    }
}

// ----- 7 -----

/// Never: with Jumble on a role is named or read as if the labels of the retained puzzle were true. The names stay, what
/// sits there is not known, and a lock can still be opened.
#[test]
fn with_jumble_on_no_occupant_is_told_and_no_role_is_named() {
    let mut f = fixture();
    f.roles_of_o33();
    f.done(LOCK, lock(&[5, 30]));
    let named = f.layer.roles().unwrap();
    let revision = f.layer.revision().to_json();
    f.done(JUMBLE_ON_ROW, one("revision", revision));
    let words = "the retained workflow needs Jumble off";
    for (row, args) in [(SWITCH, orbit(30)), (ASSIGN, assign("A", O33[2]))] {
        assert_eq!(f.layer.availability(row).unwrap_err().code, code::RETAINED_TOOL_NEEDS_JUMBLE_OFF);
        f.refused(row, args, code::RETAINED_TOOL_NEEDS_JUMBLE_OFF, words);
    }
    assert_eq!(f.layer.unfinished(33, None, 5).unwrap_err().code, code::RETAINED_TOOL_NEEDS_JUMBLE_OFF);
    let roles = f.layer.roles().unwrap();
    let unknown = |position| Some(Place { position, occupant: None });
    assert_eq!((roles.orbit, roles.certified), (Some(33), named.certified));
    assert_eq!(roles.buffers, [unknown(O33[0]), unknown(O33[1])]);
    let target = roles.target.unwrap();
    assert_eq!((Some(target.place), target.wanted, target.wanted_at), (unknown(O33[3]), O33[2], None));
    assert!(!target.current);
    f.done(UNLOCK, unlock(5));
    assert_eq!(f.layer.protected().orbits(), [30]);
    assert_eq!(seen(&f.reopened()), seen(&f.layer));
}

// ----- 8 and the filter -----

/// Never: a filter reads another working orbit than the one of the solve, or keeps one that was undone.
#[test]
fn the_filter_and_the_short_names_read_the_same_orbit() {
    let mut f = fixture();
    f.roles_of_o33();
    let both = |layer: &CommandLayer| (layer.working_orbit(), roles::working_orbit(layer));
    assert_eq!(both(&f.layer), (Some(33), Some(33)));
    f.done(SWITCH, orbit(30));
    assert_eq!(both(&f.layer), (Some(30), Some(30)));
    assert_eq!(both(&f.reopened()), (Some(30), Some(30)));
    f.undo();
    assert_eq!(both(&f.layer), (Some(33), Some(33)));
}

/// Never: a reading for one orbit walks over the pieces of all, or holds up the thread that draws. The two that go to an
/// orbit's end are held to themselves: for the small O34 they take a part of the time that they take for the large O05,
/// and one that walked over all would take as long for either. No speed of a computer stands in that comparison. A short
/// page, which ends early in both, is held to one pass over the puzzle. It prints what they take.
#[test]
fn a_reading_for_one_orbit_reads_that_orbit_alone() {
    let mut f = fixture();
    f.scramble();
    let middle = |what: &str, read: &dyn Fn()| {
        read();
        let mut took: Vec<Duration> = (0..41).map(|_| (Instant::now(), read()).0.elapsed()).collect();
        took.sort_unstable();
        println!("{what}: middle {:?}, longest {:?}", took[20], took[40]);
        took[20]
    };
    let [small, large] = [34, 5].map(|n| {
        let orbit_id = &model().1.model.orbit_id;
        let own: Vec<i64> = (0..PIECES).filter(|&p| i64::from(orbit_id[p]) == n).map(|p| p as i64).collect();
        f.done(SWITCH, orbit(n));
        f.done(ASSIGN, assign("A", own[0]));
        f.done(ASSIGN, assign("B", own[1]));
        // The longest way to the wanted piece: it stands at the last position of its orbit.
        let last = *own.last().unwrap();
        f.done(TARGET, target(occupants(&f.layer)[last as usize].unwrap(), own[2]));
        assert_eq!(f.layer.roles().unwrap().target.unwrap().wanted_at, Some(last));
        let layer = &f.layer;
        let pass = middle("one pass over the labels", &|| drop(layer.positions(&[0]).unwrap()));
        let page = |limit| layer.unfinished(n, None, limit).unwrap();
        [
            middle(&format!("solve.roles, O{n:02}"), &|| drop(layer.roles().unwrap())),
            middle(&format!("solve.unfinished, 20 of O{n:02}"), &|| drop(page(20))),
            middle(&format!("solve.unfinished, 1000 of O{n:02}"), &|| drop(page(1000))),
            pass,
        ]
    });
    assert!(small[0] * 3 < large[0] && small[2] * 3 < large[2], "O34 {small:?}, O05 {large:?}");
    assert!(small[1] * 2 < small[3], "20 of O34 {:?}, and one pass takes {:?}", small[1], small[3]);
}

/// Never: a session without the exact model, as one whose menu is not pinned, knows other orbits than the rest.
#[test]
fn the_orbits_are_the_same_without_the_exact_model() {
    let mut f = begun(false);
    f.done(SWITCH, orbit(33));
    f.refused(ASSIGN, assign("A", O30[0]), code::NAMED_OBJECT_INVALID, "position 83 is outside the working orbit O33");
    f.done(ASSIGN, assign("A", O33[0]));
    f.turn(&[1, 14, 700]);
    for n in 0..35 {
        let read = f.layer.unfinished(n, None, PIECES).unwrap().positions;
        let read: Vec<_> = read.iter().map(|at| (at.position, at.occupant, at.issue)).collect();
        assert_eq!(read, unfinished(&f.layer, n), "O{n:02}");
    }
}

// ----- the frame of the Target (W12.25) -----

fn framed(position: i64, frame: &str) -> Value {
    json::object([("position", Value::Int(position)), ("frame", text(frame))])
}

/// A piece that the letter 1 takes to another place, with that place.
fn moved_by_one() -> (i64, i64) {
    let mut f = fixture();
    f.turn(&[1]);
    let at = occupants(&f.layer);
    let moved =
        |(place, piece): (usize, &Option<i64>)| piece.filter(|piece| *piece != place as i64).map(|p| (p, place as i64));
    at.iter().enumerate().find_map(moved).expect("a turn moves a piece")
}

impl Fixture {
    /// What the window reads of the frame: its name, and whether the piece stands in it.
    fn frame(&self) -> Option<(&'static str, Option<bool>)> {
        frame_of(&self.layer)
    }

    fn orbit_of(&self, piece: i64) -> i64 {
        model().1.model.orbit_id[piece as usize].into()
    }
}

fn frame_of(layer: &CommandLayer) -> Option<(&'static str, Option<bool>)> {
    layer.target_frame().unwrap().map(|frame| (frame.frame.name(), frame.stands))
}

/// Never: a Target has a frame that the solver did not set for it, a frame stays with another Target or another solve, or a
/// step back leaves one that was not there. A turn of the puzzle does not take it away.
#[test]
fn a_frame_is_the_solvers_and_of_its_target_alone() {
    let (piece, _) = moved_by_one();
    let mut f = fixture();
    let words = "Name a Target first.";
    assert_eq!(f.layer.availability(FRAME).unwrap_err().detail, words);
    f.refused(FRAME, framed(piece, "home"), code::NAMED_OBJECT_INVALID, words);
    f.done(SWITCH, orbit(f.orbit_of(piece)));
    f.done(TARGET, target(piece, piece));
    assert_eq!(f.frame(), None, "nobody set one");

    let digest = f.layer.snapshot().digest().to_owned();
    f.done(FRAME, framed(piece, "home"));
    assert_eq!(f.frame(), Some(("home", Some(true))));
    assert_eq!(
        (f.layer.snapshot().digest(), f.layer.protected().orbits().len()),
        (&*digest, 0),
        "it moves and locks nothing"
    );
    // The same pair named again before another turn is the same Target.
    let other = (0..PIECES as i64).find(|&at| at != piece && f.orbit_of(at) == f.orbit_of(piece)).unwrap();
    f.done(TARGET, target(other, other));
    f.done(TARGET, target(piece, piece));
    assert_eq!(f.frame(), Some(("home", Some(true))));
    f.undo();
    f.undo();
    f.turn(&[1]);
    assert_eq!(f.frame(), Some(("home", Some(false))), "the piece left");
    f.turn(&[-1]);
    assert_eq!(f.frame(), Some(("home", Some(true))));
    f.undo();
    assert_eq!(f.frame(), None);
    f.redo();
    assert_eq!(f.frame(), Some(("home", Some(true))));
    assert_eq!(frame_of(&f.reopened()), f.frame());

    // Another Target begins without one, and the step back brings the one of before.
    f.done(TARGET, target(other, other));
    assert_eq!(f.frame(), None, "the frame of another Target");
    f.undo();
    assert_eq!(f.frame(), Some(("home", Some(true))));
    // The same piece named again at another turn is named anew.
    f.turn(&[1]);
    f.done(TARGET, target(piece, piece));
    assert_eq!(f.frame(), None, "the frame of an earlier naming");
    f.undo();
    f.scramble();
    assert_eq!(f.frame(), None, "the frame of another solve");
    f.back();
    assert_eq!(f.frame(), Some(("home", Some(false))));
}

/// Never: a captured frame is another one than that in which the piece stood at its destination when the solver pressed, or
/// a piece that came there turned in another way passes for right.
#[test]
fn a_captured_frame_is_how_the_piece_stood() {
    let (piece, place) = moved_by_one();
    let mut f = fixture();
    f.turn(&[1]);
    f.done(SWITCH, orbit(f.orbit_of(piece)));
    f.done(TARGET, target(piece, place));
    let slots: Vec<Value> = {
        let (labels, of) = (f.layer.snapshot().labels(), &model().1.model.slot_piece);
        let homes = (0..of.len()).filter(|&slot| i64::from(of[slot]) == piece);
        homes.map(|home| Value::Int(labels.iter().position(|&label| label as usize == home).unwrap() as i64)).collect()
    };
    f.done(FRAME, framed(place, "captured"));
    let held = &f.layer.record(FRAME_RECORD).unwrap().payload;
    assert_eq!(held.get("slots"), Some(&Value::Array(slots)), "where each sticker of the piece stands");
    let at = f.layer.target_frame().unwrap().unwrap().state;
    assert_eq!(at, f.layer.revision().state as i64);
    assert_eq!(f.frame(), Some(("captured", Some(true))));
    f.turn(&[-1]);
    assert_eq!(f.frame(), Some(("captured", Some(false))));
    f.turn(&[1]);
    assert_eq!(f.frame(), Some(("captured", Some(true))));
    assert_eq!(f.layer.target_frame().unwrap().unwrap().state, at, "the turn at which it was set");
    assert_eq!(frame_of(&f.reopened()), f.frame());

    // A piece in its place, turned there: it is at its destination in both, and in the frame of home in one alone.
    let turned = (1..1_200).step_by(2).find_map(|letter| {
        let mut f = fixture();
        f.turn(&[letter]);
        let at = occupants(&f.layer);
        let wrong = f.layer.snapshot().labels().iter().enumerate().find(|(slot, label)| {
            let place = model().1.model.slot_piece[*slot] as usize;
            **label != *slot as i32 && at[place] == Some(place as i64) && model().1.model.orbit_id[place] >= 0
        });
        let piece = wrong.map(|(slot, _)| i64::from(model().1.model.slot_piece[slot]))?;
        Some((f, piece))
    });
    let (mut f, piece) = turned.expect("a turn about a piece");
    f.done(SWITCH, orbit(f.orbit_of(piece)));
    f.done(TARGET, target(piece, piece));
    f.done(FRAME, framed(piece, "home"));
    assert_eq!(f.frame(), Some(("home", Some(false))), "in its place, and not as at home");
    f.done(FRAME, framed(piece, "captured"));
    assert_eq!(f.frame(), Some(("captured", Some(true))));
}

/// Never: a frame is set for what is not there, for a Target that was shown earlier, twice, or with Jumble on.
#[test]
fn a_frame_that_cannot_be_is_refused_in_words() {
    let (piece, place) = moved_by_one();
    let mut f = fixture();
    f.done(SWITCH, orbit(f.orbit_of(piece)));
    f.done(TARGET, target(piece, place));
    let named = code::NAMED_OBJECT_INVALID;
    f.refused(FRAME, framed(piece, "home"), named, "The Target is not there any more.");
    let why = "This piece has another place than its home as its destination, so the turn at home is none there.";
    f.refused(FRAME, framed(place, "home"), named, why);
    let why = "The piece is not at its destination, so there is no turn of it there to keep.";
    f.refused(FRAME, framed(place, "captured"), named, why);
    f.turn(&[1]);
    f.done(FRAME, framed(place, "captured"));
    f.refused(FRAME, framed(place, "captured"), named, "The Target has this frame already.");
    for frame in ["Home", "", "level", "r 12"] {
        let status = f.call(FRAME, framed(place, frame)).status;
        assert!(matches!(&status, Status::Refused(error) if error.code == code::ARGUMENT_FORM), "{frame}: {status:?}");
    }
    let words = "a name under `solving/frame` is reserved; only `target.frame.set` writes it";
    let args = json::object([
        ("payload", one("frame", text("home"))),
        ("provenance", text("ok")),
        ("record", text(FRAME_RECORD)),
    ]);
    f.refused(RECORD_ROW, args, code::ARGUMENT_FORM, words);

    let before = (f.frame(), f.layer.store().log.len());
    let epoch = f.layer.revision().epoch;
    let args = framed(place, "captured");
    let run = Invocation { command: "run/frame".into(), row: FRAME.into(), args, token: None, epoch, budget: None };
    let status = f.layer.invoke(&Caller::Runtime { run: "stray".into() }, run).status;
    assert!(!matches!(status, Status::Completed(_) | Status::Running(_)), "{status:?}");
    assert_eq!((f.frame(), f.layer.store().log.len()), before, "a run set a frame");
    let overlay = Overlay { module: "tools/own".into(), entry: "run".into() };
    let refused = Table::h08().with_drafts().serve_row(FRAME, overlay).unwrap_err();
    assert_eq!(refused.code, code::OVERLAY_ROW_CONFLICT);

    let revision = f.layer.revision().to_json();
    f.done(JUMBLE_ON_ROW, one("revision", revision));
    assert_eq!(f.frame(), Some(("captured", None)), "what stands there is not known");
    f.refused(
        FRAME,
        framed(place, "captured"),
        code::RETAINED_TOOL_NEEDS_JUMBLE_OFF,
        "the retained workflow needs Jumble off",
    );
    assert_eq!(frame_of(&f.reopened()), f.frame());
}

/// Never: a journal with a frame that no press of the solver wrote is believed. What an earlier build wrote there is none.
#[test]
fn a_journal_with_a_foreign_frame_is_refused() {
    let (piece, place) = moved_by_one();
    let mut f = fixture();
    f.turn(&[1]);
    f.done(SWITCH, orbit(f.orbit_of(piece)));
    f.done(TARGET, target(piece, place));
    f.done(FRAME, framed(place, "captured"));
    f.undo();
    f.reopened();
    let at = f.layer.store().log.iter().position(|tx| tx.row == FRAME).unwrap();
    let payload = |tx: &mut Transaction, name: &str, to: Value| {
        let value = tx.records[0].value.as_mut().unwrap();
        let Value::Object(mut fields) = value.payload.clone() else { panic!("an object") };
        fields.insert(name.to_owned(), to);
        value.payload = Value::Object(fields);
    };
    type Change<'a> = Box<dyn Fn(&mut Transaction) + 'a>;
    let cases: Vec<(&str, Change)> = vec![
        ("the frame of home for a place that is not", Box::new(|tx| payload(tx, "frame", text("home")))),
        ("another turn", Box::new(|tx| payload(tx, "slots", Value::Array(vec![Value::Int(0)])))),
        ("another Target", Box::new(|tx| payload(tx, "target", text("0")))),
        ("another time", Box::new(|tx| payload(tx, "state", Value::Int(0)))),
        ("more than a frame", Box::new(|tx| payload(tx, "right", Value::Bool(true)))),
        ("a run set it", Box::new(|tx| tx.caller = Caller::Runtime { run: "job-1".into() })),
        ("another row", Box::new(|tx| tx.row = "set.save".into())),
        ("another maker", Box::new(|tx| tx.records[0].value.as_mut().unwrap().provenance = "a run".into())),
        ("a record beside it", Box::new(|tx| tx.records.push(RecordWrite { name: "x".into(), value: None }))),
        ("another result", Box::new(|tx| tx.result = Some("9".into()))),
    ];
    for (what, change) in cases {
        let mut store = f.layer.store().clone();
        change(&mut store.log[at]);
        let opened = reopen(store);
        let why = opened.recovery().unwrap_or_else(|| panic!("{what} is believed"));
        assert_eq!(why.code, code::UNADMITTED_JOURNAL_ACTION, "{what}: {why:?}");
    }
}
