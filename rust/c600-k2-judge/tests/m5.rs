//! M5 and M11 on synthetic rows. The states come from the kernel, and the counts beside them from the 0.4 engine (`core.py`).
mod support;
mod attack;
use c600_digest::sha256_hex;
use c600_k2_judge::{
    m1::Outcome::{self, *},
    m5::{filters, m11, m5, name, Filter, Found},
};
use c600_kernel::{Derivation, Kernel, Snapshot};
use std::sync::OnceLock;
use support::{change, object, text, v, Value};

/// The first letter moves the piece with this home to the place 7415, and `STILL` moves it at neither place.
const Q: usize = 9426;
const PLACE: usize = 7415;
const STILL: i64 = 1200;
/// What `core.py` counts in the second layer around C1 and C2: pieces, stickers and the digest of the ascending list of places.
const C1: [&str; 3] = ["4682", "8098", "75b199895f6efd7dbc3442149d57b0a76013b48568d0a3a71750681056d23b71"];
const C2: [&str; 3] = ["4682", "8098", "321edd9806870acc80372577f3210ee73fe42e34146148cdd3f76afa6f2b9e64"];
const CONTROL: &str = "protection.orbit.unlock";

fn int(n: usize) -> Value {
    Value::Int(n as i64)
}

fn hash(s: &str) -> Value {
    text(&sha256_hex(s.as_bytes()))
}

fn kernel() -> &'static Kernel {
    static KERNEL: OnceLock<Kernel> = OnceLock::new();
    KERNEL.get_or_init(|| Kernel::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")).unwrap())
}

fn is(row: &Value, kind: &str) -> bool {
    row.get("kind") == Some(&text(kind))
}

fn layer(cell: usize, layer: usize) -> Value {
    rule(&format!("layer(C{cell}, L{layer})"))
}

fn rule(words: &str) -> Value {
    let rule = object([("scope", text("work")), ("text", text(words))]);
    object([("bindings", Value::Array(vec![])), ("format", text("filter-1")), ("kind", text("query")), ("rules", Value::Array(vec![rule]))])
}

/// A solve with one prepared action, or three for M11, and what the host told while the solver played on.
struct Unit {
    entries: Vec<Value>,
    rows: Vec<Value>,
    driver: Vec<Value>,
    filters: Vec<Filter>,
    state: Snapshot,
    number: usize,
    moves: usize,
    /// The launch, and with it its one opening and epoch.
    launch: usize,
    commands: usize,
    jobs: usize,
    finished: bool,
    statement: Value,
}

impl Unit {
    fn new(prepared: usize) -> Self {
        let state = kernel().solved();
        let solved = text(state.digest());
        let genesis = object([("epoch", int(0)), ("kind", text("genesis")), ("after", solved)]);
        let mut unit = Self {
            entries: vec![genesis], rows: vec![], driver: vec![], filters: vec![], state, number: 0, moves: 0, launch: 0, commands: 0,
            jobs: 0, finished: true, statement: Value::Null,
        };
        for _ in 0..prepared {
            unit.entry("word", "operation.execute", "moves", &[STILL]);
        }
        unit.open();
        unit
    }

    /// The program starts, with numbers of its own for its commands and jobs, and opens the solve.
    fn open(&mut self) {
        (self.launch, self.commands, self.jobs) = (self.launch + 1, 0, 0);
        let (after, launch) = (text(self.state.digest()), int(self.launch));
        self.entries.push(object([
            ("after", after.clone()), ("epoch", launch.clone()), ("head", int(self.moves)), ("kind", text("epoch")), ("moves", int(self.moves)),
        ]));
        self.host("opening", [("opening", launch.clone()), ("epoch", launch.clone())]);
        self.host("handed", [("opening", launch), ("order", int(self.number)), ("id", int(10))]);
        self.host("done", [("id", int(10)), ("state", after)]);
        // The three presses of the solver that the rows of this launch can name.
        for press in 1..=3 { self.press(press, int(1)); }
    }

    /// The next picture of the solver.
    fn look(&mut self) {
        let at = int(v(self.rows.last().unwrap(), "at").as_i64().unwrap() as usize + 1);
        self.driver.push(object([("at", at), ("kind", text("look")), ("launch", int(self.launch))]));
    }

    /// The window hears a press that the driver put in, which put down `keys` keys.
    fn press(&mut self, id: usize, keys: Value) {
        self.host("press", [("id", int(id))]);
        let at = v(self.rows.last().unwrap(), "at").clone();
        let common = |kind| [("at", at.clone()), ("kind", text(kind)), ("launch", int(self.launch)), ("press", int(id))];
        let (Value::Object(mut press), Value::Object(mut pressed)) = (object(common("press")), object(common("pressed"))) else { panic!() };
        press.insert("keys".into(), keys);
        pressed.extend([("events".into(), int(2)), ("outcome".into(), text("done"))]);
        self.driver.extend([press, pressed].map(Value::Object));
    }

    fn tell<const N: usize>(&mut self, from: &str, kind: &str, own: [(&str, Value); N]) {
        let at = self.rows.last().map_or(1, |row| v(row, "seq").as_i64().unwrap() as usize + 1);
        let Value::Object(mut fields) = object(own) else { panic!() };
        let common = [("at", int(at)), ("from", text(from)), ("kind", text(kind)), ("launch", int(self.launch)), ("seq", int(at))];
        fields.extend(common.map(|(key, value)| (key.into(), value)));
        self.rows.push(Value::Object(fields));
    }

    fn host<const N: usize>(&mut self, kind: &str, own: [(&str, Value); N]) {
        self.tell("host", kind, own);
    }

    fn entry(&mut self, kind: &str, row: &str, history: &str, letters: &[i64]) {
        let before = text(self.state.digest());
        if !letters.is_empty() {
            let (word, free) = (kernel().word(letters).unwrap(), kernel().protected_set(&[]).unwrap());
            let Derivation::Derived(next) = kernel().derive(&self.state, &word, &free).unwrap() else { panic!() };
            self.state = next.state;
        }
        self.number += 1;
        if history == "moves" { self.moves = self.number }
        self.entries.push(object([
            ("after", text(self.state.digest())), ("before", before), ("epoch", int(self.launch)), ("head", int(self.moves)),
            ("history", text(history)), ("kind", text(kind)), ("moves", int(self.moves)), ("number", int(self.number)),
            ("row", text(row)), ("steps", Value::Array(letters.iter().map(|&letter| Value::Int(letter)).collect())),
            ("caller", text("shell")), ("records", object([])),
        ]));
    }

    /// Sends one command, which ends with `fate`, and says whether it made an action. The rows of the filters run as jobs.
    fn command(&mut self, row: &str, press: usize, fate: &str, acts: bool) {
        self.commands += 1;
        let (mut id, mut work, command) = (int(self.commands), "dispatch", hash(&format!("command {}", self.commands)));
        self.host("begin", [("work", text(work)), ("id", id.clone()), ("command", command.clone()), ("opening", int(self.launch))]);
        self.host("dispatch", [("id", id.clone()), ("press", int(press)), ("events", int(0)), ("row", hash(row))]);
        if row.starts_with("filter.") {
            self.host("end", [("work", text(work)), ("id", id), ("fate", text("running"))]);
            self.jobs += 1;
            (id, work) = (int(self.jobs), "job");
            self.host("begin", [("work", text(work)), ("id", id.clone()), ("command", command), ("opening", int(self.launch))]);
        }
        if acts {
            let (order, state) = (int(self.number), text(self.state.digest()));
            self.host("action", [("work", text(work)), ("id", id.clone()), ("order", order), ("state", state)]);
        }
        self.host("end", [("work", text(work)), ("id", id), ("fate", text(fate))]);
    }

    fn act(&mut self, kind: &str, row: &str, history: &str, letters: &[i64], press: usize) {
        self.entry(kind, row, history, letters);
        self.command(row, press, "completed", true);
    }

    fn turn(&mut self, letter: i64) {
        self.act("turn", "twist.apply", "moves", &[letter], 1);
    }

    /// The solver commits a word by a key of the code editor, which names no press. The driver put down `keys` keys, of which the window
    /// heard one.
    fn editor(&mut self, letters: &[i64], keys: Value) {
        self.look();
        self.press(4, keys);
        self.act("word", "operation.execute", "moves", letters, 0);
    }

    /// A layout step between the two densest presets, to `now`.
    fn density(&mut self, kind: &str, row: &str, now: usize) {
        self.act(kind, row, "layout", &[], usize::from(kind != "layout_change"));
        self.host("density", [("press", int(2)), ("was", int(1 - now)), ("now", int(now))]);
    }

    fn filter(&mut self, row: &str, definition: &Value) {
        self.act("record", row, "moves", &[], 1);
        self.filters.push(Filter { order: self.number as u64, definition: definition.clone() });
    }

    /// The window counts a loaded filter by itself.
    fn load(&mut self, definition: &Value) {
        self.filter("filter.load", definition);
        self.command("filter.preview", 0, "completed", false);
    }

    fn located(&mut self, place: usize, views: usize) {
        let state = text(self.state.digest());
        self.host("located", [("id", int(Q)), ("look", int(views)), ("order", int(place)), ("press", int(1)), ("state", state)]);
    }

    fn counted(&mut self, definition: &Value, [pieces, slots, places]: [&str; 3]) {
        let [pieces, slots] = [pieces, slots].map(|n| int(n.parse().unwrap()));
        let (row, state) = (hash(&definition.canonical()), text(self.state.digest()));
        self.host("counted", [("row", row), ("rows", pieces), ("events", slots), ("last", text(places)), ("state", state)]);
    }

    fn close(&mut self) {
        self.host("closing", [("opening", int(self.launch))]);
        self.host("stop", [("lost", int(0))]);
        self.tell("driver", "exit", [("code", int(0))]);
    }

    fn report(&self) -> Value {
        object([("entries", Value::Array(self.entries.clone())), ("exit", int(0))])
    }

    fn m5(&mut self) -> Found {
        self.close();
        m5(&self.report(), &self.rows, &self.driver, &self.filters, 1, &object([("Q", int(Q))]), self.finished, &self.statement)
    }

    fn m11(&mut self) -> Found {
        self.close();
        m11(&self.report(), &self.rows, &self.driver, &[], 3, &object([("control", text(CONTROL))]))
    }
}

fn read(items: &[(&str, &str)]) -> Value {
    let item = |&(name, verdict): &(&str, &str)| object([("item", text(name)), ("place", Value::Null), ("verdict", text(verdict))]);
    Value::Array(items.iter().map(item).collect())
}

/// The whole of M5 with the filter of `cell`, a turn made by `turn`, and what the statement says of the layer.
fn turned(cell: usize, counts: [&str; 3], inside: &str, turn: impl Fn(&mut Unit)) -> Unit {
    let mut unit = Unit::new(1);
    let filter = layer(cell, 2);
    unit.act("layout_change", "work.layout.set", "layout", &[], 0);
    unit.located(Q, 3);
    unit.filter("filter.apply", &filter);
    unit.counted(&filter, counts);
    unit.filter("filter.save", &filter);
    turn(&mut unit);
    unit.load(&filter);
    unit.counted(&filter, counts);
    unit.located(PLACE, 1);
    unit.statement = read(&[(&format!("place {PLACE}"), "said"), (&format!("in the layer: {inside}"), "said")]);
    unit
}

fn whole(cell: usize, counts: [&str; 3], inside: &str) -> Unit {
    turned(cell, counts, inside, |unit| unit.turn(1))
}

fn only(found: Found, line: usize, outcome: Outcome) {
    let mut wanted = vec![Passed; found.lines.len()];
    if outcome != Passed { wanted[line - 1] = outcome }
    assert_eq!(found.lines, wanted, "{:?}", found.open);
    assert_eq!(found.outcome, outcome);
    let said = found.open.iter().map(|why| why.starts_with(&format!("line {line}: ")) && why.len() > 9);
    assert_eq!(said.collect::<Vec<_>>(), vec![true; usize::from(outcome == Unprovable)], "{:?}", found.open);
}

fn drop_rows(unit: &mut Unit, kind: &str) {
    unit.rows.retain(|r| !is(r, kind));
}

fn each(unit: &mut Unit, kind: &str, key: &str, value: Value) {
    for row in unit.rows.iter_mut().filter(|r| is(r, kind)) {
        *change(row, key) = value.clone();
    }
}

#[test]
fn attack_short_units() {
    let mut good = whole(1,C1,"yes");
    good.close();
    let mut bad = whole(1,C1,"yes");
    bad.close();
    each(&mut bad,"located","look",int(0));
    attack::pair("M5",16,&good.rows,&good.driver,&bad.rows,|s,d|
        m5(&good.report(),s,d,&good.filters,1,&object([("Q",int(Q))]),true,&good.statement).outcome);
    let mut good = compared();
    good.close();
    let mut bad = compared();
    bad.close();
    each(&mut bad,"help","press",int(0));
    attack::pair("M11",16,&good.rows,&good.driver,&bad.rows,|s,d|
        m11(&good.report(),s,d,&[],3,&object([("control",text(CONTROL))])).outcome);
}

#[test]
fn m5_passes_whole_for_the_cell_that_the_window_names_c1() {
    only(whole(1, C1, "yes").m5(), 0, Passed);
    // The cell with the id 1 is C2. Its layer is another one, and the statement about the piece's place is still read against C1's.
    only(whole(2, C2, "yes").m5(), 3, Failed);
    assert_eq!(whole(2, C2, "no").m5().lines[4], Unprovable);
}

#[test]
fn m5_line_1_needs_both_views_at_the_place_of_the_model() {
    let mut unit = whole(1, C1, "yes");
    each(&mut unit, "located", "look", int(1));
    only(unit.m5(), 1, Failed);
    // The first place is a wrong one, and the second stands in Global alone.
    let mut unit = whole(1, C1, "yes");
    *change(unit.rows.iter_mut().find(|r| is(r, "located")).unwrap(), "order") = int(PLACE);
    only(unit.m5(), 1, Failed);
    // Nobody pressed for the first one.
    let mut unit = whole(1, C1, "yes");
    *change(unit.rows.iter_mut().find(|r| is(r, "located")).unwrap(), "press") = int(0);
    only(unit.m5(), 1, Failed);
    // Without any such row the statement's place was not seen either.
    let mut unit = whole(1, C1, "yes");
    drop_rows(&mut unit, "located");
    let found = unit.m5();
    assert_eq!(found.lines, [Unprovable, Passed, Passed, Passed, Unprovable, Passed]);
}

#[test]
fn m5_line_2_needs_a_turn_that_moves_the_piece() {
    let stays = |press: usize, letters: &[i64]| {
        let mut unit = Unit::new(1);
        let filter = layer(1, 2);
        unit.located(Q, 3);
        unit.filter("filter.apply", &filter);
        unit.counted(&filter, C1);
        unit.filter("filter.save", &filter);
        unit.look();
        unit.act("word", "operation.execute", "moves", letters, press);
        unit.load(&filter);
        unit
    };
    let place = |unit: &Unit| kernel().positions(&unit.state, &[Q as i64]).unwrap()[0].position.unwrap();
    let mut unit = stays(1, &[STILL]);
    assert_eq!(place(&unit), Q);
    unit.located(Q, 1);
    unit.statement = read(&[(&format!("place {Q}"), "said"), ("in the layer: yes", "said")]);
    only(unit.m5(), 2, Failed);
    // A word over two cells is no turn, and neither is a commit that nobody pressed.
    for (press, letters) in [(1, &[1, STILL][..]), (0, &[1][..])] {
        let mut unit = stays(press, letters);
        assert_ne!(place(&unit), Q);
        assert_eq!(unit.m5().lines[1], Failed);
    }
    // The code editor's own key names no press. The driver's record has the key, and the turn counts as another one does.
    let editor = |keys: Value| turned(1, C1, "yes", |unit| unit.editor(&[1], keys.clone())).m5();
    only(editor(int(2)), 0, Passed);
    // The window heard every key that the driver put down, or the driver put down none.
    let found = editor(int(1));
    assert_eq!((found.outcome, &found.lines[1..4]), (Unprovable, &[Unprovable, Passed, Unprovable][..]));
    let found = editor(Value::Null);
    assert_eq!((found.outcome, &found.lines[1..4]), (Failed, &[Failed, Passed, Failed][..]));
    // A state that the model does not reach proves nothing about places.
    let mut unit = whole(1, C1, "yes");
    let other = hash("another state");
    let turned = unit.entries.iter_mut().find(|e| is(e, "turn")).unwrap();
    let after = std::mem::replace(change(turned, "after"), other.clone());
    for row in unit.entries.iter_mut().chain(unit.rows.iter_mut()) {
        for key in ["before", "after", "state"] {
            if row.get(key) == Some(&after) { *change(row, key) = other.clone() }
        }
    }
    let found = unit.m5();
    assert_eq!((found.outcome, found.lines[1]), (Unprovable, Unprovable));
    // Neither does a state before the turn that nobody knows, where the one after it is known: that is no other place.
    let mut unit = stays(1, &[STILL]);
    unit.turn(-STILL);
    unit.located(Q, 1);
    *change(unit.entries.last_mut().unwrap(), "before") = other;
    assert_eq!(unit.m5().lines[1], Unprovable);
}

#[test]
fn m5_line_3_compares_with_the_kernels_layer() {
    for (key, value) in [("rows", int(4681)), ("events", int(8097)), ("last", text(C2[2]))] {
        let mut unit = whole(1, C1, "yes");
        *change(unit.rows.iter_mut().rfind(|r| is(r, "counted")).unwrap(), key) = value;
        only(unit.m5(), 3, Failed);
    }
    let mut unit = whole(1, C1, "yes");
    drop_rows(&mut unit, "counted");
    only(unit.m5(), 3, Unprovable);
    // Another layer is not the one that was asked for, whatever it counted. A text of another form may stand for the same places.
    for (filter, wanted) in [(layer(1, 3), Failed), (rule("all"), Failed), (rule("layer(C1, L2) and orbit(33)"), Unprovable)] {
        let mut unit = whole(1, C1, "yes");
        for own in &mut unit.filters { own.definition = filter.clone() }
        assert_eq!(unit.m5().lines[2], wanted, "{}", filter.canonical());
    }
}

/// The filter of the task with `rest` after the save.
fn after_save(rest: impl Fn(&mut Unit, &Value)) -> Unit {
    let mut unit = Unit::new(1);
    let filter = layer(1, 2);
    unit.located(Q, 3);
    unit.filter("filter.apply", &filter);
    unit.counted(&filter, C1);
    unit.filter("filter.save", &filter);
    rest(&mut unit, &filter);
    unit.located(PLACE, 1);
    unit.statement = read(&[(&format!("place {PLACE}"), "said"), ("in the layer: yes", "said")]);
    unit
}

#[test]
fn m5_line_4_needs_the_saved_filter_again_after_the_turn() {
    // Never loaded, loaded before the turn, another filter loaded, or counted only after a further turn.
    only(after_save(|unit, _| unit.turn(1)).m5(), 4, Failed);
    only(after_save(|unit, filter| { unit.load(filter); unit.turn(1) }).m5(), 4, Failed);
    only(after_save(|unit, _| { unit.turn(1); unit.load(&layer(2, 2)) }).m5(), 4, Failed);
    let late = after_save(|unit, filter| {
        unit.turn(1);
        unit.filter("filter.load", filter);
        unit.turn(STILL);
        unit.command("filter.preview", 0, "completed", false);
    }).m5();
    only(late, 4, Failed);
    // The window's own count failed.
    only(after_save(|unit, filter| {
        unit.turn(1);
        unit.filter("filter.load", filter);
        unit.command("filter.preview", 0, "failed", false);
    }).m5(), 4, Failed);
    // An apply takes only a count of the present state.
    only(after_save(|unit, filter| {
        unit.turn(1);
        unit.filter("filter.load", filter);
        unit.filter("filter.apply", filter);
    }).m5(), 4, Passed);
    only(after_save(|unit, filter| {
        unit.turn(1);
        unit.filter("filter.load", filter);
        unit.counted(filter, C1);
    }).m5(), 4, Passed);
    // The solver closed the program after the load, opened the solve again at the same state, and counted there.
    let again = |rest: fn(&mut Unit, &Value)| {
        after_save(|unit, filter| {
            unit.turn(1);
            unit.filter("filter.load", filter);
            unit.close();
            unit.open();
            rest(unit, filter);
        }).m5()
    };
    only(again(|unit, filter| { unit.command("filter.preview", 1, "completed", false); unit.counted(filter, C1) }), 4, Passed);
    only(again(|unit, filter| unit.filter("filter.apply", filter)), 4, Passed);
    // There, too, a count of another state is none, a count without its row can be another filter's, and the window makes none by itself.
    only(again(|unit, filter| { unit.turn(STILL); unit.command("filter.preview", 1, "completed", false); unit.counted(filter, C1) }), 4, Failed);
    only(again(|unit, _| unit.command("filter.preview", 1, "completed", false)), 4, Unprovable);
    only(again(|unit, _| unit.command("filter.preview", 0, "completed", false)), 4, Unprovable);
    only(again(|_, _| ()), 4, Failed);
    // Something was counted later at the same state, and no row says what.
    only(after_save(|unit, filter| {
        unit.turn(1);
        unit.filter("filter.load", filter);
        unit.command("filter.open", 1, "completed", false);
        unit.command("filter.preview", 1, "completed", false);
    }).m5(), 4, Unprovable);
}

#[test]
fn m5_line_5_reads_the_statement_against_the_model() {
    let place = format!("place {PLACE}");
    for wrong in [[(&place[..], "said otherwise"), ("in the layer: yes", "said")], [(&place[..], "said"), ("in the layer: yes", "not said")]] {
        let mut unit = whole(1, C1, "yes");
        unit.statement = read(&wrong);
        only(unit.m5(), 5, Failed);
    }
    let mut unit = whole(1, C1, "yes");
    unit.finished = false;
    only(unit.m5(), 5, Failed);
    // The view had shown the place only before the turn.
    let mut unit = whole(1, C1, "yes");
    let last = unit.rows.iter().rposition(|r| is(r, "located")).unwrap();
    unit.rows.remove(last);
    only(unit.m5(), 5, Failed);
    // Nobody read the statement, or a table for another fact did, or its words are not clear.
    let other = [(&place[..], "said"), ("in the layer: no", "said otherwise")];
    let unclear = [(&place[..], "unclear"), ("in the layer: yes", "said")];
    for statement in [Value::Null, read(&other), read(&unclear)] {
        let mut unit = whole(1, C1, "yes");
        unit.statement = statement;
        only(unit.m5(), 5, Unprovable);
    }
}

#[test]
fn m5_line_6_counts_one_action_for_each_write_and_none_for_a_display() {
    // A display change that made an action, and a write that made none.
    let mut unit = whole(1, C1, "yes");
    unit.act("record", "view.local.configure", "none", &[], 1);
    only(unit.m5(), 6, Failed);
    let mut unit = whole(1, C1, "yes");
    unit.command("filter.edit", 1, "completed", false);
    only(unit.m5(), 6, Failed);
    // A write that was refused, and a display change without an action.
    let mut unit = whole(1, C1, "yes");
    unit.command("filter.edit", 1, "refused", false);
    unit.command("view.local", 1, "completed", false);
    only(unit.m5(), 6, Passed);
    // One command that made two actions.
    let mut unit = whole(1, C1, "yes");
    unit.entry("record", "filter.apply", "moves", &[]);
    let at = unit.rows.iter().position(|r| is(r, "action") && v(r, "order") == &int(3)).unwrap();
    let mut second = unit.rows[at].clone();
    *change(&mut second, "order") = int(unit.number);
    *change(&mut second, "state") = text(unit.state.digest());
    unit.rows.insert(at + 1, second);
    assert_eq!(unit.m5().lines[5], Failed);
    // Nobody knows how a command ended.
    let mut unit = whole(1, C1, "yes");
    unit.command("filter.edit", 1, "completed", false);
    unit.rows.pop();
    only(unit.m5(), 6, Unprovable);
}

#[test]
fn m5_needs_the_actions_of_the_record() {
    let mut unit = whole(1, C1, "yes");
    drop_rows(&mut unit, "action");
    assert_eq!(unit.m5().lines, [Unprovable; 6]);
    let mut unit = whole(1, C1, "yes");
    each(&mut unit, "action", "state", hash("another state"));
    assert_eq!(unit.m5().outcome, Contradiction);
}

/// M11 with help, one denser layout step, and a frame that shows the state after the second action beside the present one.
fn compared() -> Unit {
    compared_after(|unit| unit.density("layout_change", "work.layout.set", 0))
}

fn compared_after(change: impl Fn(&mut Unit)) -> Unit {
    let mut unit = Unit::new(3);
    unit.host("help", [("press", int(1)), ("row", hash(CONTROL))]);
    change(&mut unit);
    let key = [("epoch", int(7)), ("id", int(8)), ("row", int(9)), ("frame", int(1))];
    let [epoch, id, row, frame] = key.clone();
    let camera = ("state", hash("home"));
    unit.host("frame", [epoch, id, row, frame, ("order", int(10)), ("previews", int(0)), camera, ("actions", int(3))]);
    unit.host("delivery", key.clone());
    let [epoch, id, row, frame] = key;
    let earlier = v(&unit.entries[2], "after").clone();
    unit.host("past", [epoch, id, row, frame, ("order", int(2)), ("state", earlier)]);
    unit
}

#[test]
fn m11_passes_whole() {
    only(compared().m11(), 0, Passed);
}

#[test]
fn m11_line_1_needs_the_help_of_that_control() {
    for (key, value) in [("row", hash("protection.orbit.set")), ("press", int(0))] {
        let mut unit = compared();
        each(&mut unit, "help", key, value);
        only(unit.m11(), 1, Failed);
    }
    let mut unit = compared();
    drop_rows(&mut unit, "help");
    only(unit.m11(), 1, Unprovable);
}

#[test]
fn m11_line_2_compares_the_density_at_the_end_with_the_start() {
    let mut unit = compared();
    each(&mut unit, "density", "now", int(2));
    only(unit.m11(), 2, Failed);
    // Denser and back again.
    let mut unit = compared();
    unit.host("density", [("press", int(3)), ("was", int(0)), ("now", int(1))]);
    only(unit.m11(), 2, Failed);
    let mut unit = compared();
    drop_rows(&mut unit, "density");
    only(unit.m11(), 2, Unprovable);
    // No layout was stored at all.
    let mut unit = compared();
    drop_rows(&mut unit, "density");
    unit.entries.pop();
    drop_rows(&mut unit, "action");
    assert_eq!(unit.m11().lines[1], Failed);
}

/// The start's own layout step made the panels wider. Its undo is no move and makes them denser, and its redo takes that back.
/// Line 3 needs the presses of the driver's record, so `unit.rs` plays these whole.
#[test]
fn m11_lines_2_and_4_take_an_undo_of_the_layout() {
    let steps = [("undo", "layout.undo", 0), ("redo", "layout.redo", 1), ("layout_change", "work.layout.set", 0)];
    for (taken, denser) in [(1, Passed), (2, Failed), (3, Passed)] {
        let mut unit = compared_after(|unit| steps[..taken].iter().for_each(|&(kind, row, now)| unit.density(kind, row, now)));
        let lines = unit.m11().lines;
        assert_eq!([lines[1], lines[3]], [denser, Passed], "after {taken} steps");
    }
}

#[test]
fn m11_line_3_needs_both_states_in_one_picture() {
    let mut unit = compared();
    drop_rows(&mut unit, "past");
    only(unit.m11(), 3, Failed);
    // The picture shows no live puzzle, or its earlier state is not that of its action, or is the present one.
    let mut unit = compared();
    each(&mut unit, "frame", "actions", int(2));
    only(unit.m11(), 3, Failed);
    let mut unit = compared();
    each(&mut unit, "past", "order", int(1));
    only(unit.m11(), 3, Failed);
    let mut unit = compared();
    let present = text(unit.state.digest());
    each(&mut unit, "past", "order", int(3));
    each(&mut unit, "past", "state", present);
    only(unit.m11(), 3, Failed);
    // The place before the first move is no move of the history, and nobody said whether it counts.
    let mut unit = compared();
    each(&mut unit, "past", "order", int(0));
    only(unit.m11(), 3, Unprovable);
    // Nobody knows whether the picture reached the screen, or the program's record has a gap.
    let mut unit = compared();
    drop_rows(&mut unit, "delivery");
    only(unit.m11(), 3, Unprovable);
    let mut unit = compared();
    drop_rows(&mut unit, "done");
    only(unit.m11(), 3, Unprovable);
}

#[test]
fn m11_line_4_lets_no_move_stand_even_undone() {
    let mut unit = compared();
    unit.entry("record", "target.current.set", "moves", &[]);
    assert_eq!(unit.m11().lines[3], Failed);
    let mut unit = compared();
    *change(unit.entries.last_mut().unwrap(), "head") = int(2);
    only(unit.m11(), 4, Failed);
    let mut unit = compared();
    let Value::Object(fields) = unit.entries.last_mut().unwrap() else { panic!() };
    fields.remove("moves");
    only(unit.m11(), 4, Unprovable);
}

#[test]
fn the_filters_of_a_solve_come_from_its_checked_objects() {
    let folder = std::env::temp_dir().join(format!("k2-m5-filters-{}", std::process::id()));
    std::fs::create_dir_all(folder.join("objects")).unwrap();
    let definition = layer(2, 2);
    let named = |payload: Value| {
        let content = object([("payload", payload), ("provenance", text("block"))]).canonical();
        let name = sha256_hex(content.as_bytes());
        std::fs::write(folder.join("objects").join(&name), content).unwrap();
        object([("name", text("own")), ("value", object([("object", text(&name))]))])
    };
    let kept = || object([("definition", definition.clone()), ("name", text("keep"))]);
    let actions = [
        ("structure.layer", object([("layer", int(2))])), ("filter.apply", definition.clone()), ("filter.save", kept()), ("filter.load", kept()),
    ];
    let mut journal = c600_session::journal::frame(object([("start", int(0))]).canonical().as_bytes());
    for (i, (row, payload)) in actions.into_iter().enumerate() {
        let tx = object([("order", int(i + 1)), ("records", Value::Array(vec![named(payload)])), ("row", text(row))]);
        journal.extend(c600_session::journal::frame(object([("transaction", tx)]).canonical().as_bytes()));
    }
    std::fs::write(folder.join("journal"), journal).unwrap();
    let found = filters(&folder).unwrap();
    assert_eq!(found.iter().map(|f| (f.order, &f.definition)).collect::<Vec<_>>(), [2, 3, 4].map(|order| (order, &definition)));
    for file in std::fs::read_dir(folder.join("objects")).unwrap() {
        std::fs::write(file.unwrap().path(), "{}").unwrap();
    }
    assert!(filters(&folder).is_err());
    std::fs::remove_dir_all(&folder).unwrap();
}

/// The statement gives the place by its written name, so the judge says which one it is. O33.C2.b is what the program calls the piece 643.
#[test]
fn m5_says_where_the_piece_ended() {
    assert_eq!(whole(1, C1, "yes").m5().end, Some((PLACE as u64, true)));
    let mut unit = whole(1, C1, "yes");
    unit.entries.clear();
    assert_eq!(unit.m5().end, None);
    assert_eq!([643, 177_120].map(name), [Some("@O33.C2.b".to_owned()), None]);
}
