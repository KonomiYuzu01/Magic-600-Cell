//! The desk's history in a journal on a disk (ADR-D01.14 as amended; owner, 31 December 2026): edits of the draft, macros
//! and records are steps of their own beside the moves, and a lock or a change of the arrangement is a step of none. What
//! must never happen: an undo or a redo that a reopen loses, a step that both histories hold, a redo of moves that an edit
//! throws away, an undo that opens or closes a lock, or a torn append that leaves half a step.

mod common;

use std::collections::BTreeMap;
use std::time::Duration;

use c600_command::customisation::{Change, Origin};
use c600_command::documents::CheckedFile;
use c600_command::solving::draft_ref;
use c600_command::{
    draft_args, CommandLayer, Direction, Error, HeadlessFrames, HistoryPosition, JobOutput, Kind, Overlay, Profile,
    Provenance, Receipt, RecordValue, Secret, Shell, Status, Table,
};
use c600_kernel::json::{self, object, Value};
use c600_kernel::ProtectedSet;
use c600_session::disk::MemDisk;
use c600_session::journal::{self, Tail};
use c600_session::JournalStore;

const SECRET: [u8; 32] = [7; 32];

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn number(n: u64) -> Value {
    Value::Int(n as i64)
}

fn letters(moves: &[i64]) -> Value {
    Value::Array(moves.iter().copied().map(Value::Int).collect())
}

fn recipe(moves: &[i64]) -> Value {
    Value::Array(vec![object([("kind", text("word")), ("moves", letters(moves))])])
}

struct Reader;

impl Provenance for Reader {
    fn check(&self, _block: &[u8]) -> Result<(), Error> {
        Ok(())
    }

    fn admit(&self, _block: &[u8]) -> Result<(), Error> {
        Ok(())
    }
}

struct Solve {
    disk: MemDisk,
    layer: CommandLayer<JournalStore>,
    shell: Shell,
    frames: HeadlessFrames,
}

fn serve(layer: &mut CommandLayer<JournalStore>) {
    layer.set_provenance(Box::new(Reader));
    let overlay = Overlay { module: "tools/design".into(), entry: "keep".into() };
    layer.register_overlay("tool.m.keep", Kind::Workspace, &[], overlay).unwrap();
}

fn begin() -> Solve {
    let disk = MemDisk::new();
    let (k, store) = (common::kernel(), JournalStore::create(Box::new(disk.clone())).unwrap());
    let (table, secret) = (Table::h08().with_drafts(), Secret::fixed(SECRET));
    let (start, profile) = (k.solved(), Profile::Solving);
    let none = ProtectedSet::none();
    let mut layer = CommandLayer::new_with_profile(k.clone(), table, secret, store, "solve", start, none, profile);
    serve(&mut layer);
    Solve { disk, layer, shell: Shell::new(Secret::fixed(SECRET), "shell"), frames: HeadlessFrames::new() }
}

/// The session as the program opens it from `disk`.
fn open(disk: &MemDisk) -> Solve {
    disk.end_holder();
    let store = JournalStore::open(Box::new(disk.clone())).expect("the journal opens");
    let table = Table::h08().with_drafts();
    let mut layer = match CommandLayer::open(common::kernel(), table, Secret::fixed(SECRET), store) {
        Ok(layer) => layer,
        Err(error) => panic!("the session does not reopen: {error:?}"),
    };
    assert_eq!(layer.recovery(), None, "it opens read-only");
    serve(&mut layer);
    let prefix = format!("epoch-{}", layer.revision().epoch);
    Solve {
        disk: disk.clone(),
        layer,
        shell: Shell::new(Secret::fixed(SECRET), &prefix),
        frames: HeadlessFrames::new(),
    }
}

/// A disk with the journal `bytes` and the objects of `disk` that it cites.
fn disk_with(disk: &MemDisk, bytes: &[u8]) -> MemDisk {
    let other = MemDisk::new();
    let mut names = vec![common::kernel().solved().digest().to_owned()];
    for payload in journal::scan(bytes).payloads {
        cited(&json::parse(&payload).unwrap(), &mut names);
    }
    for name in names.iter().map(|name| format!("objects/{name}")) {
        other.overwrite(&name, &disk.durable(&name).unwrap());
    }
    other.overwrite("journal", bytes);
    other
}

/// The objects that a frame cites.
fn cited(value: &Value, names: &mut Vec<String>) {
    match value {
        Value::Object(fields) if fields.len() == 1 && fields.contains_key("object") => {
            names.push(fields["object"].as_str().unwrap().to_owned());
        }
        Value::Object(fields) => fields.values().for_each(|value| cited(value, names)),
        Value::Array(items) => items.iter().for_each(|value| cited(value, names)),
        _ => {}
    }
}

impl Solve {
    /// The program ends and starts again.
    fn again(&mut self) {
        *self = open(&self.disk);
    }

    fn press(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    #[track_caller]
    fn ok(&mut self, row: &str, args: Value) {
        let receipt = self.press(row, args);
        assert!(matches!(receipt.status, Status::Committed(_) | Status::Completed(_)), "{row}: {:?}", receipt.status);
    }

    fn hint(&self, row: &str) -> Option<c600_command::ActionHint> {
        let direction = if row.ends_with(".undo") { Direction::Undo } else { Direction::Redo };
        match row.split('.').next() {
            Some("layout") => self.layer.layout_hint(direction),
            Some("desk") => self.layer.desk_hint(direction),
            _ => self.layer.undo_hint(direction),
        }
    }

    /// Steps the history of `row` once.
    #[track_caller]
    fn step(&mut self, row: &str) {
        let hint = self.hint(row).unwrap_or_else(|| panic!("{row} has no target"));
        self.ok(row, object([("confirm", Value::Bool(true)), ("hint", hint.to_json())]));
    }

    fn commit(&mut self, moves: &[i64]) {
        let Status::Running(id) = self.press("operation.preview", draft_args(&recipe(moves))).status else {
            panic!("no preview")
        };
        assert_eq!(self.layer.run_jobs(), 1);
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        self.ok("operation.execute", object([("preview", number(id))]));
    }

    /// Writes a word in a phase of the operation's draft.
    #[track_caller]
    fn edit(&mut self, phase: &str, moves: &[i64]) {
        let word = object([("recipe", recipe(moves))]);
        self.ok("operation.phase.edit", object([("phase", text(phase)), ("word", word)]));
    }

    fn save(&mut self, name: &str, moves: &[i64]) {
        let word = object([("recipe", recipe(moves))]);
        self.ok("macro.save", object([("confirm", Value::Bool(true)), ("name", text(name)), ("word", word)]));
    }

    fn write(&mut self, name: &str, moves: &[i64]) {
        let block = text("{\"author\":\"unknown\"}\n");
        self.ok("workspace.set", object([("payload", letters(moves)), ("provenance", block), ("record", text(name))]));
    }

    fn lock(&mut self, orbits: &[i64]) {
        self.ok("protection.orbit.set", object([("confirm", Value::Bool(true)), ("orbits", letters(orbits))]));
    }

    fn unlock(&mut self, orbit: i64) {
        self.ok("protection.orbit.unlock", object([("confirm", Value::Bool(true)), ("orbit", Value::Int(orbit))]));
    }

    /// Keeps a layer of locks that holds `place`, and gives its record.
    fn layer(&mut self, name: &str, place: u64, on: bool) -> String {
        let holds = object([
            ("places", Value::Array(vec![number(place)])),
            ("pieces", Value::Array(Vec::new())),
            ("groups", Value::Array(Vec::new())),
            ("orbits", Value::Array(Vec::new())),
        ]);
        let kept = self.locks().len() as u64;
        self.ok("protection.layer.save", object([("name", text(name)), ("holds", holds), ("on", Value::Bool(on))]));
        format!("lock/{}", kept + 1)
    }

    fn layer_ref(&self, record: &str) -> Value {
        object([("record", text(record)), ("version", number(self.layer.records()[record].version))])
    }

    fn switch(&mut self, record: &str, on: bool) {
        let args = [("layer", self.layer_ref(record)), ("on", Value::Bool(on)), ("confirm", Value::Bool(true))];
        self.ok("protection.layer.switch", object(args));
    }

    fn remove(&mut self, record: &str) {
        let args = [("layer", self.layer_ref(record)), ("confirm", Value::Bool(true))];
        self.ok("protection.layer.remove", object(args));
    }

    /// The layers of locks as the window reads them.
    fn locks(&self) -> Vec<Value> {
        self.layer.solve_locks(&object([])).unwrap().get("layers").and_then(Value::as_array).unwrap().to_vec()
    }

    /// The window writes how the solver's hand left its panes.
    fn arrange(&mut self, data: &str) {
        self.ok("work.layout.set", object([("layout", object([("hand1", text(&format!("AAAA{data}")))]))]));
    }

    fn policy(&mut self, policy: &str) {
        self.ok("protection.policy.set", object([("confirm", Value::Bool(true)), ("policy", text(policy))]));
    }

    /// Reads a set of keys in, over the overlay `base`: the host stages the change, and the solver's press confirms it.
    fn read_keys(&mut self, base: &str, next: &str, row: &str) {
        let content = |name: &str| c600_digest::sha256_hex(name.as_bytes());
        let keys = |row: &str| {
            let one = object([("command", text(row)), ("context", text("global")), ("key", text("F7"))]);
            [("keymap".to_owned(), Value::Array(vec![one]))].into()
        };
        let checked = CheckedFile { file: "keys/mine.c600keys".into(), sha256: content(row) };
        let change = Change {
            base: content(base),
            next: content(next),
            before: keys("view.reset"),
            after: keys(row),
            left_out: Vec::new(),
            origin: Origin::Keys { name: "Mine".into(), sha256: checked.sha256.clone() },
        };
        self.layer.set_overlay(Some(content(base)), false);
        let staged = self.layer.stage_key_set(&checked, change).unwrap();
        self.layer.approve_customisation(&staged.reference).unwrap();
        self.ok(staged.row, staged.args);
        self.publish(next);
    }

    /// The host puts the last step of the customisations in force: the overlay is `name` then.
    fn publish(&mut self, name: &str) {
        self.layer.take_overlay_step().expect("a step waits");
        self.layer.set_overlay(Some(c600_digest::sha256_hex(name.as_bytes())), false);
    }

    /// Runs the solver's own tool, whose job writes the record `name`.
    fn tool(&mut self, name: &str, payload: &str) {
        let Status::Running(job) = self.press("tool.m.keep", object([])).status else { panic!("no job") };
        assert_eq!(self.layer.take_program_job().unwrap().job, job);
        let record = RecordValue { payload: text(payload), provenance: "{\"author\":\"unknown\"}\n".into() };
        let output = JobOutput { value: Value::Null, views: Vec::new(), records: [(name.into(), record)].into() };
        let done = self.layer.finish_program_job_with(job, Ok(output)).unwrap();
        assert!(matches!(done.status, Status::Completed(_)), "{:?}", done.status);
    }

    /// The payload of the operation's draft.
    fn draft(&self) -> Option<Value> {
        self.layer.record(draft_ref().get("record")?.as_str()?).map(|value| value.payload.clone())
    }

    /// Shows the draft `args` whole and commits it, or, with `take`, says that its first turns are the beginning and commits
    /// those.
    #[track_caller]
    fn play(&mut self, take: Option<u64>) {
        self.layer.set_settle(Duration::ZERO);
        let show = |f: &mut Self, draft: Value| {
            let Status::Running(id) = f.press("operation.preview", object([("draft", draft)])).status else {
                panic!("no preview")
            };
            assert_eq!(f.layer.run_jobs(), 1);
            f.frames.present(&mut f.shell, &mut f.layer, id).unwrap();
            id
        };
        let mut shown = show(self, draft_ref());
        if let Some(take) = take {
            shown = show(self, object([("part", object([("first", number(take)), ("preview", number(shown))]))]));
            let word =
                object([("making", object([("take", number(take))])), ("of", number(self.layer.revision().workspace))]);
            self.ok("operation.phase.edit", object([("phase", text("Core")), ("word", word)]));
        }
        self.ok("operation.execute", object([("preview", number(shown))]));
    }

    /// Names both buffers of orbit 34 and a Target with several ways, and puts the way `at` of the table's list around Core.
    #[track_caller]
    fn way(&mut self, at: usize) {
        let (kernel, orbit) = (common::kernel(), 34);
        let held = kernel.orbit_buffers(orbit).unwrap();
        let ways = |place: i64| kernel.setup_nodes(orbit as i64, place).map_or(0, |ways| ways.len());
        let place = (0..).find(|&place| !held.contains(&(place as _)) && ways(place) > 1).unwrap() as u64;
        if self.layer.roles().unwrap().orbit != Some(orbit as i64) {
            self.ok("orbit.switch", object([("orbit", number(orbit as u64))]));
            for (role, position) in ["A", "B"].into_iter().zip(held) {
                self.ok("buffer.assign", object([("role", text(role)), ("position", number(position as u64))]));
            }
        }
        self.ok("target.current.set", object([("piece", number(place)), ("destination", number(place))]));
        let named = self.layer.setup_place("target").unwrap();
        let node = self.layer.setup_ways(&named).unwrap()[at].node;
        let row = [
            ("for", text("target")),
            ("orbit", number(orbit as u64)),
            ("position", number(place)),
            ("node", Value::Int(node)),
        ];
        self.ok("setup.row.use", object([("row", object(row))]));
    }

    /// The parts of the draft's three phases.
    fn phases(&self) -> Vec<Vec<Value>> {
        self.layer.draft_phases().map(|phase| phase.parts).to_vec()
    }

    /// Where the session stands: its state, its locks, every record's value and where the three histories stand.
    fn stands(&self) -> Value {
        let layer = &self.layer;
        let target = |of: Option<u64>| of.map_or(Value::Null, number);
        let side = |at: HistoryPosition| {
            Value::Array(vec![number(at.undo), number(at.redo), target(at.undo_target), target(at.redo_target)])
        };
        let at = layer.position();
        let records: BTreeMap<String, Value> = layer
            .records()
            .iter()
            .map(|(name, held)| (name.clone(), held.value.as_deref().map_or(Value::Null, RecordValue::to_json)))
            .collect();
        object([
            ("state", text(&at.revision.digest)),
            ("head", text(&at.revision.head)),
            ("order", number(at.order)),
            ("moves", side(at.moves)),
            ("desk", side(at.desk)),
            ("layout", side(at.layout)),
            ("orbits", Value::Array(layer.protected().orbits().iter().map(|&orbit| number(orbit as u64)).collect())),
            ("policy", text(c600_command::policy_name(layer.policy()))),
            ("records", Value::Object(records)),
            ("locks", Value::Array(self.locks())),
        ])
    }

    /// The numbers of the actions that a history's list says can be undone or redone.
    fn listed(&self, history: &str) -> Vec<i64> {
        let request = format!(r#"{{"at": null, "before": null, "history": "{history}", "limit": 200}}"#);
        let page = self.layer.history_page(&json::parse(request.as_bytes()).unwrap()).unwrap();
        let entries = page.get("entries").and_then(Value::as_array).unwrap();
        let state = |e: &Value| e.get("state").and_then(Value::as_str).map(str::to_owned);
        let live = entries.iter().filter(|e| matches!(state(e).as_deref(), Some("applied" | "undone")));
        live.map(|e| e.get("entry").and_then(Value::as_i64).unwrap()).collect()
    }

    /// No action stands in two histories, and a reopen of what is on the disk now is this session.
    #[track_caller]
    fn holds(&self, what: &str) {
        let (moves, desk) = (self.listed("moves"), self.listed("desk"));
        assert!(moves.iter().all(|entry| !desk.contains(entry)), "{what}: in both histories: {moves:?} {desk:?}");
        let again = open(&disk_with(&self.disk, &self.disk.durable("journal").unwrap()));
        assert_eq!(again.stands(), self.stands(), "{what}: after a reopen");
        assert_eq!((again.listed("moves"), again.listed("desk")), (moves, desk), "{what}: the lists after a reopen");
    }
}

/// Never: an undo of the moves that takes the edits of the draft with it, or an undo of an edit that moves the puzzle or
/// takes the moves' redo away. Ten edits stand between two commits: the undo of the moves takes the second commit back
/// and leaves the draft, and the desk's takes the edits back one by one. The same after a restart before every step.
#[test]
fn ten_edits_between_two_commits_are_steps_of_their_own() {
    for restarts in [false, true] {
        let mut f = begin();
        let again = |f: &mut Solve| {
            f.holds("before the step");
            if restarts {
                f.again();
            }
        };
        f.commit(&[1, 2]);
        let first = f.layer.revision().digest.clone();
        let mut drafts = vec![f.draft()];
        for (n, phase) in (1..=10).zip(["Prepare", "Core", "Cleanup"].into_iter().cycle()) {
            f.edit(phase, &[n, 3]);
            drafts.push(f.draft());
        }
        f.commit(&[5]);
        let second = f.layer.revision().digest.clone();
        assert_eq!((f.layer.position().moves.undo, f.layer.position().desk.undo), (2, 10));

        again(&mut f);
        f.step("session.undo");
        assert_eq!((&f.layer.revision().digest, f.draft()), (&first, drafts[10].clone()), "the commit alone");
        for n in (0..10).rev() {
            again(&mut f);
            f.step("desk.undo");
            assert_eq!((&f.layer.revision().digest, f.draft()), (&first, drafts[n].clone()), "edit {n}");
        }
        assert!(f.hint("desk.undo").is_none(), "the desk's undo ends at the first edit");
        assert!(f.press("desk.undo", object([("hint", number(1))])).status.code().is_some());
        // The redo of the moves is there still, after ten steps of the desk.
        again(&mut f);
        f.step("session.redo");
        assert_eq!((&f.layer.revision().digest, f.draft()), (&second, drafts[0].clone()));
        for draft in &drafts[1..] {
            again(&mut f);
            f.step("desk.redo");
            assert_eq!((&f.layer.revision().digest, &f.draft()), (&second, draft));
        }
        // A new edit while a commit is taken back leaves its redo too, and drops the redo of the edits alone.
        f.step("session.undo");
        f.step("desk.undo");
        again(&mut f);
        f.edit("Core", &[9]);
        assert!(f.hint("desk.redo").is_none());
        again(&mut f);
        f.step("session.redo");
        assert_eq!(f.layer.revision().digest, second);
        f.holds("at the end");
    }
}

/// Never: a solve that begins in the journal of an earlier one takes its steps with it, or steps of one that count in the
/// other after a restart. The reset is a step of the moves, and what the solver wrote stays through it.
#[test]
fn a_second_solve_in_one_journal_keeps_both_histories() {
    let mut f = begin();
    let whole = object([("confirm", Value::Bool(true)), ("session", text("solve"))]);
    f.ok("session.new", whole.clone());
    f.edit("Core", &[3]);
    f.commit(&[1, 2]);
    f.save("cycle", &[3, -7, 12]);
    f.holds("the first solve");
    let first = (f.layer.revision().digest.clone(), f.draft(), f.layer.position().desk.undo);
    f.ok("session.reset", whole);
    f.holds("the second solve begins");
    assert_eq!(f.layer.revision().digest, common::kernel().solved().digest());
    let moves = f.layer.position().moves.undo;
    f.edit("Core", &[8]);
    f.save("other", &[10, -10, 11]);
    f.commit(&[6]);
    f.lock(&[4]);
    f.holds("the second solve");
    f.again();
    let (back, on) = walk(&mut f, "desk");
    assert_eq!(on, back, "the desk");
    assert_eq!(f.layer.protected().orbits(), [4], "no step of the desk opened the lock");
    f.unlock(4);
    let (back, on) = walk(&mut f, "session");
    assert_eq!(on, back, "the moves");
    // Two steps back, over the second solve's turn and its beginning, is the first solve again, with what the solver wrote
    // since.
    f.step("session.undo");
    assert_eq!(f.layer.position().moves.undo, moves);
    let written = f.draft();
    f.step("session.undo");
    assert_eq!((&f.layer.revision().digest, f.draft()), (&first.0, written));
    // The two steps of the desk since then taken back too, it is the first solve as it was.
    (0..2).for_each(|_| f.step("desk.undo"));
    assert_eq!((f.layer.revision().digest.clone(), f.draft(), f.layer.position().desk.undo), first);
    f.holds("the first solve again");
}

/// Never: an undo or a redo that opens or closes a lock (the integrator, 31 December 2026). A lock leaves both histories
/// as they were, and so does its end; a step of the moves is judged against the lock that stands and is refused, with
/// everything left alone. The same after a restart before every step.
#[test]
fn a_lock_is_a_step_of_no_history() {
    for restarts in [false, true] {
        let mut f = begin();
        let again = |f: &mut Solve| {
            f.holds("before the step");
            if restarts {
                f.again();
            }
        };
        let places = |f: &Solve| {
            let at = f.layer.position();
            [at.moves, at.desk, at.layout].map(|at| (at.undo, at.redo, at.undo_target, at.redo_target))
        };
        f.commit(&[1]);
        f.commit(&[2]);
        f.edit("Core", &[3]);
        f.step("session.undo");
        let stood = places(&f);
        let all: Vec<i64> = (0..c600_kernel::ORBITS as i64).collect();
        f.lock(&all);
        f.policy("strict");
        f.arrange("YWJj");
        assert_eq!(places(&f), stood, "a lock, the policy and the arrangement");
        let state = f.layer.revision().digest.clone();
        for row in ["session.undo", "session.redo"] {
            again(&mut f);
            let hint = object([("hint", f.hint(row).unwrap().to_json())]);
            let refused = f.press(row, hint).status;
            assert!(
                matches!(&refused, Status::Refused(error) if error.code.ends_with("would_move")),
                "{row}: {refused:?}"
            );
            assert_eq!((places(&f), &f.layer.revision().digest), (stood, &state), "{row}");
        }
        f.step("desk.undo");
        f.step("desk.redo");
        again(&mut f);
        assert_eq!(
            (f.layer.protected().orbits().len(), c600_command::policy_name(f.layer.policy())),
            (all.len(), "strict")
        );
        f.lock(&all[..0]);
        assert_eq!(places(&f), stood, "the end of the lock");
        again(&mut f);
        f.step("session.redo");
        f.step("session.undo");
        f.step("session.undo");
        f.holds("at the end");
    }
}

/// Never: an undo or a redo of either history that opens or closes a layer of locks, makes one or takes one away. A step of
/// the moves that would move what a closed layer holds is refused, with everything left alone. The same after a restart
/// before every step.
#[test]
fn a_layer_of_locks_is_a_step_of_no_history() {
    let k = common::kernel();
    let moved = |letter: i32| -> Vec<u64> {
        let (from, to) = k.letter_pairs(letter).unwrap();
        let at = |slot: i32| k.slot_positions()[slot as usize];
        from.iter().zip(to).filter(|(from, to)| at(**from) != at(**to)).map(|(from, _)| at(*from) as u64).collect()
    };
    let first = moved(1);
    let held = moved(2).into_iter().find(|place| !first.contains(place)).expect("a place that only letter 2 moves");
    for restarts in [false, true] {
        let mut f = begin();
        let again = |f: &mut Solve| {
            f.holds("before the step");
            if restarts {
                f.again();
            }
        };
        let histories = |f: &Solve| {
            let at = f.layer.position();
            [at.moves, at.desk, at.layout].map(|at| (at.undo, at.redo, at.undo_target, at.redo_target))
        };
        f.commit(&[1]);
        f.commit(&[2]);
        f.edit("Core", &[3]);
        f.step("session.undo");
        let stood = histories(&f);
        // The place that the undone turn moves is held, and one that it does not is held by a layer that is open.
        f.layer("Closed", held, true);
        let open = f.layer("Open", first[0], false);
        let gone = f.layer("Gone", first[0], true);
        f.switch(&open, true);
        f.switch(&open, false);
        f.remove(&gone);
        assert_eq!(histories(&f), stood, "a layer that is kept, switched and taken away");
        let locks = f.locks();
        again(&mut f);
        let (state, hint) = (f.layer.revision().digest.clone(), f.hint("session.redo").unwrap().to_json());
        let Status::Refused(error) = f.press("session.redo", object([("hint", hint)])).status else {
            panic!("the redo moves what the layer holds")
        };
        assert!(error.detail.contains("Closed"), "{error:?}");
        assert_eq!((histories(&f), &f.layer.revision().digest), (stood, &state));
        for row in ["session.undo", "session.redo", "desk.undo", "desk.redo"] {
            f.step(row);
            again(&mut f);
        }
        assert_eq!(f.locks(), locks);
        assert_eq!(histories(&f), stood);
        f.holds("at the end");
    }
}

/// A change of the layers of locks stands in the journal under a kind of its own, so that a program from before the layers
/// stops at it, and is not lost in a revision that it cannot replay. This program does the same at whatever it does not
/// know: it opens what stands before, writes nothing, and says that a newer version wrote the solve. The first journals
/// with layers called the change `workspace`, and they open as they did.
#[test]
fn a_change_of_the_locks_stops_a_program_that_does_not_know_it() {
    let mut f = begin();
    f.commit(&[1]);
    let before = f.layer.revision().digest.clone();
    f.edit("Core", &[3]);
    let layer = f.layer("Far", 177_119, true);
    f.switch(&layer, false);
    f.commit(&[2]);
    let stands = f.stands();
    let journal = f.disk.durable("journal").unwrap();
    // The journal with what `change` makes of each of its records.
    let with = |change: &dyn Fn(&str) -> String| -> Vec<u8> {
        let records = journal::scan(&journal).payloads;
        records.iter().flat_map(|one| journal::frame(change(std::str::from_utf8(one).unwrap()).as_bytes())).collect()
    };
    let locks = |one: &str| one.contains(r#""kind":"lock""#);
    let kinds = |bytes: &[u8]| -> Vec<(String, String)> {
        let records = journal::scan(bytes).payloads.into_iter().map(|one| json::parse(&one).unwrap());
        let text = |t: &Value, key: &str| t.get(key).and_then(Value::as_str).unwrap().to_owned();
        records.filter_map(|r| r.get("transaction").map(|t| (text(t, "kind"), text(t, "row")))).collect()
    };
    let expected = [
        ("commit", "operation.execute"),
        ("record", "operation.phase.edit"),
        ("lock", "protection.layer.save"),
        ("lock", "protection.layer.switch"),
        ("commit", "operation.execute"),
    ];
    assert_eq!(kinds(&journal), expected.map(|(kind, row)| (kind.to_owned(), row.to_owned())));

    let first = with(&|one| one.replace(r#""kind":"lock""#, r#""kind":"workspace""#));
    assert!(kinds(&first).iter().all(|(kind, _)| kind != "lock"));
    assert_eq!(open(&disk_with(&f.disk, &first)).stands(), stands, "a journal of the first days");

    // What a later version may write in the place of the first change of the locks.
    type Writes<'a> = &'a dyn Fn(&str) -> String;
    let later: [(&str, Writes); 3] = [
        ("`later`", &|one| one.replace(r#""kind":"lock""#, r#""kind":"later""#)),
        ("`protection.layer.later`", &|one| match locks(one) {
            true => one.replace("protection.layer.save", "protection.layer.later"),
            false => one.to_owned(),
        }),
        ("`command_later`", &|one| match locks(one) {
            true => one.replace("command_action", "command_later"),
            false => one.to_owned(),
        }),
    ];
    for (named, change) in later {
        let bytes = with(change);
        let disk = disk_with(&f.disk, &bytes);
        let store = JournalStore::open(Box::new(disk.clone())).expect("the journal opens");
        let table = Table::h08().with_drafts();
        let layer = CommandLayer::open(common::kernel(), table, Secret::fixed(SECRET), store).expect("the solve opens");
        let why = layer.recovery().expect("it opens read-only");
        assert_eq!(why.code, c600_command::code::READ_ONLY_RECOVERY);
        assert!(
            why.detail.contains(named) && why.detail.contains("a newer version of the program wrote it"),
            "{why:?}"
        );
        assert_eq!(layer.revision().digest, before, "{named}: what stands before it");
        assert_eq!(disk.durable("journal").unwrap(), bytes, "{named}: nothing is written");
    }
}

/// Undoes one history to its start and redoes it to its end, with a restart after every step: where the session stood
/// before each undo, the last first, and after each redo, in the same order.
fn walk(f: &mut Solve, history: &str) -> (Vec<Value>, Vec<Value>) {
    let place = |f: &Solve| {
        let Value::Object(mut at) = f.stands() else { unreachable!() };
        at.remove("order");
        Value::Object(at)
    };
    let (undo, redo) = (format!("{history}.undo"), format!("{history}.redo"));
    let (mut back, mut on) = (vec![place(f)], Vec::new());
    while f.hint(&undo).is_some() {
        f.step(&undo);
        f.holds(&undo);
        f.again();
        back.push(place(f));
    }
    on.push(place(f));
    while f.hint(&redo).is_some() {
        f.step(&redo);
        f.holds(&redo);
        f.again();
        on.push(place(f));
    }
    on.reverse();
    (back, on)
}

/// What each new kind of record is after: the steps before it, and its own.
struct Step {
    name: &'static str,
    setup: fn(&mut Solve),
    act: fn(&mut Solve),
}

/// Every action that says where it stands, in the desk's history or in none, and the undo and redo of the desk; and a set
/// of keys that is read in, a step of the layout history with a record of another form.
fn steps() -> [Step; 20] {
    let nothing: fn(&mut Solve) = |_| {};
    [
        Step { name: "an edit of the draft", setup: nothing, act: |f| f.edit("Core", &[3, 4]) },
        Step { name: "a macro", setup: nothing, act: |f| f.save("cycle", &[3, -7, 12]) },
        Step { name: "a record", setup: nothing, act: |f| f.write("words/mine", &[8]) },
        Step { name: "a lock", setup: nothing, act: |f| f.lock(&[4, 30]) },
        Step { name: "the policy", setup: nothing, act: |f| f.policy("strict") },
        Step { name: "the end of a lock", setup: |f| f.lock(&[4, 30]), act: |f| f.unlock(30) },
        Step {
            name: "a layer",
            setup: nothing,
            act: |f| {
                f.layer("Cross", 812, true);
            },
        },
        Step {
            name: "a layer that closes",
            setup: |f| {
                f.layer("Cross", 812, false);
            },
            act: |f| f.switch("lock/1", true),
        },
        Step {
            name: "a layer that opens",
            setup: |f| {
                f.layer("Cross", 812, true);
            },
            act: |f| f.switch("lock/1", false),
        },
        Step {
            name: "a layer that goes",
            setup: |f| {
                f.layer("Cross", 812, true);
            },
            act: |f| f.remove("lock/1"),
        },
        Step {
            name: "the lock of a place",
            setup: |f| {
                f.ok("protection.position.protect", object([("mode", text("exact")), ("position", number(812))]));
            },
            act: |f| {
                let args = [("confirm", Value::Bool(true)), ("mode", text("both")), ("position", number(812))];
                f.ok("protection.position.release", object(args));
            },
        },
        Step {
            name: "a block",
            setup: nothing,
            act: |f| {
                f.ok("block.add_home", object([("mode", text("exact")), ("positions", letters(&[812, 7]))]));
            },
        },
        Step {
            name: "a set that the solver saves",
            setup: nothing,
            act: |f| {
                let args = [("kind", text("position")), ("members", letters(&[812, 7])), ("name", text("ring"))];
                f.ok("set.save", object(args));
            },
        },
        Step { name: "an arrangement", setup: |f| f.arrange("YWJj"), act: |f| f.arrange("ZGVm") },
        Step { name: "a tool's record", setup: nothing, act: |f| f.tool("words/kept", "one") },
        Step { name: "an undo", setup: |f| f.edit("Core", &[3, 4]), act: |f| f.step("desk.undo") },
        Step {
            name: "a redo",
            setup: |f| {
                f.edit("Core", &[3, 4]);
                f.step("desk.undo");
            },
            act: |f| f.step("desk.redo"),
        },
        Step { name: "a set of keys", setup: nothing, act: |f| f.read_keys("a", "b", "help.open") },
        Step {
            name: "the undo of a set of keys",
            setup: |f| f.read_keys("a", "b", "help.open"),
            act: |f| f.step("layout.undo"),
        },
        Step {
            name: "the redo of a set of keys",
            setup: |f| {
                f.read_keys("a", "b", "help.open");
                f.step("layout.undo");
                f.publish("a");
            },
            act: |f| f.step("layout.redo"),
        },
    ]
}

/// An append of a step of the desk that is cut off at any byte, or cut off and followed by zero bytes, is a torn append:
/// the session is wholly before the step, with both histories as they were, and takes the next one. A whole frame is
/// wholly after it. Every length is scanned; sessions are opened at the edges of each part of the frame.
#[test]
fn a_torn_step_of_the_desk_is_wholly_there_or_not() {
    for Step { name, setup, act } in steps() {
        let mut f = begin();
        f.commit(&[1, 2]);
        f.edit("Prepare", &[7]);
        f.commit(&[5]);
        f.step("session.undo");
        setup(&mut f);
        let (before, stood) = (f.disk.durable("journal").unwrap(), f.stands());
        act(&mut f);
        let (after, stands) = (f.disk.durable("journal").unwrap(), f.stands());
        assert!(after.starts_with(&before) && stands != stood, "{name}");
        let frame = &after[before.len()..];
        let (len, frames) = (frame.len(), journal::scan(&before).payloads.len());
        assert_eq!(journal::scan(&after).payloads.len(), frames + 1, "{name}: one frame");

        let tail = |k: usize, zeros: usize| {
            let mut bytes = [&before[..], &frame[..k]].concat();
            bytes.resize(bytes.len() + zeros, 0);
            (bytes, k == len || (zeros >= len - k && frame[k..].iter().all(|&b| b == 0)))
        };
        for k in 0..=len {
            for zeros in [0, len - k, len - k + 4096] {
                let (bytes, whole) = tail(k, zeros);
                let scan = journal::scan(&bytes);
                let clean = if whole { k + zeros == len } else { k + zeros == 0 };
                let expected = (frames + usize::from(whole), if clean { Tail::Clean } else { Tail::Torn });
                assert_eq!((scan.payloads.len(), scan.tail), expected, "{name}, byte {k}, {zeros} zeros");
            }
        }
        for (k, zeros) in [(0, 0), (1, 0), (9, 0), (len - 32, 32), (len - 1, 0), (0, 4096), (len, 0), (len, 4096)] {
            let case = format!("{name}, byte {k}, {zeros} zeros");
            let (bytes, whole) = tail(k, zeros);
            let mut again = open(&disk_with(&f.disk, &bytes));
            assert_eq!(&again.stands(), if whole { &stands } else { &stood }, "{case}");
            // The next step of each history lands, and the moves' redo is there still, once no lock stands in its way.
            again.edit("Cleanup", &[2]);
            again.step("desk.undo");
            if !again.layer.protected().orbits().is_empty() {
                again.lock(&[]);
            }
            for lock in again.locks().iter().filter(|lock| lock.get("on") == Some(&Value::Bool(true))) {
                let layer = lock.get("layer").and_then(|layer| layer.get("record")).and_then(Value::as_str).unwrap();
                again.switch(layer, false);
            }
            again.step("session.redo");
            again.holds(&case);
        }
    }
}

/// Never: a solve that opens read-only, and so takes no more work, because a way of the table was put around what the
/// commit of a beginning had left of the row. Wherever the row stood, after a first beginning and after a second, the
/// session opens with the same draft, goes on from there, and opens again after the next way, its undo and the commit.
#[test]
fn a_way_around_what_a_beginning_left_opens_again() {
    let bracket = [("Prepare", &[3, -4][..]), ("Core", &[5, 6]), ("Cleanup", &[4, -3])];
    let rows = [
        ("Prepare", vec![("Prepare", &[3, -4, 5, 6][..])], 1),
        ("a bracket", bracket.to_vec(), 1),
        ("a bracket, inside Core", bracket.to_vec(), 2),
        ("Core", vec![("Core", &[3, -4, 5, 6][..])], 1),
    ];
    for (what, row, take) in rows {
        for second in [false, true] {
            let what = format!("{what}, {}", if second { "after a second beginning" } else { "after the first" });
            let mut f = begin();
            row.iter().for_each(|(phase, moves)| f.edit(phase, moves));
            f.play(Some(take));
            if second {
                f.play(Some(1));
            }
            let core = f.phases()[1].clone();
            let same = |f: &mut Solve, step: &str| {
                let before = (f.stands(), f.phases());
                f.holds(&format!("{what}: {step}"));
                f.again();
                assert_eq!((f.stands(), f.phases()), before, "{what}: {step}");
                assert_eq!(f.phases()[1], core, "{what}: {step}: a way never writes Core");
            };
            same(&mut f, "the beginning");
            f.way(0);
            same(&mut f, "the way");
            f.way(1);
            same(&mut f, "another way");
            f.step("desk.undo");
            same(&mut f, "its undo");
            f.play(None);
            f.holds(&format!("{what}: the commit"));
            f.again();
            assert!(f.phases().iter().all(Vec::is_empty), "{what}: every turn is on the puzzle");
        }
    }
}
