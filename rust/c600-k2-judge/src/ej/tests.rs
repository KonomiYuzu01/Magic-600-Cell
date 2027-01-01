use super::*;
use crate::{m1::Outcome, unit::is};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

const VIEWS: &str = r#"edition "6cs-1"; module views requires [];
export view draw() -> Unit effects [view] { return publish_view(record { kind = "piece" }); }"#;

fn hash(s: &str) -> Value {
    text(&sha256_hex(s.as_bytes()))
}
fn put(v: &mut Value, k: &str, val: Value) {
    let Value::Object(map) = v else { panic!() };
    map.insert(k.into(), val);
}
fn get<'a>(v: &'a mut Value, k: &str) -> &'a mut Value {
    let Value::Object(map) = v else { panic!() };
    map.get_mut(k).unwrap()
}
fn at(v: &mut Value, i: usize) -> &mut Value {
    let Value::Array(a) = v else { panic!() };
    &mut a[i]
}
fn layers() -> Value {
    object([("0", int(100000)), ("2", int(77000)), ("4", int(120))])
}
fn answer(state: &str) -> Value {
    object([
        ("format", text("c600-ej-check-1")),
        ("checker", hash("checker")),
        ("closed", hash("close")),
        ("state_digest", hash(state)),
        ("height", int(4)),
        ("class", text("jumbling")),
        ("heights", layers()),
        ("off", int(77120)),
        ("done", Value::Bool(true)),
        ("cases", int(12)),
        ("covered", Value::Bool(true)),
        ("holds", Value::Bool(true)),
        ("elapsed_ms", int(14)),
    ])
}
fn point(met: bool) -> Value {
    object([("met", Value::Bool(met)), ("reason", text("This follows from the example in the document."))])
}
fn reader(model: &str, view: &Value) -> Value {
    object([
        ("model", text(model)),
        ("finder", Value::Bool(false)),
        ("independent", Value::Bool(true)),
        ("document", hash("document")),
        ("checker", hash("checker")),
        ("closed", hash("close")),
        ("view", view.clone()),
        ("points", Value::Object(POINTS.iter().map(|(name, _)| (name.to_string(), point(true))).collect())),
        ("record", object([("what", text("A weaker bound")), ("place", text("Card 6, T5"))])),
        ("verdict", text("met")),
    ])
}
struct Scene {
    world: PathBuf,
    launch: u64,
    sealed: Value,
    rows: Vec<Value>,
    choices: Vec<Value>,
    entries: Vec<Value>,
    others: Vec<Value>,
    start: Value,
    extra: Value,
    pictures: Vec<m1::Picture>,
}
impl Drop for Scene {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.world).unwrap();
    }
}

impl Scene {
    fn new() -> Self {
        Self::on_launch(1)
    }
    fn on_launch(launch: u64) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let world =
            std::env::temp_dir().join(format!("ej-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir(&world).unwrap();
        fs::create_dir(world.join("files")).unwrap();
        let image = Value::Array(vec![int(5), hash("image")]);
        let view = object([
            ("look", int(1)),
            ("command", text("tool.views.draw")),
            ("image", image.clone()),
            ("source", hash(VIEWS)),
        ]);
        let mut s = Self {
            world,
            launch,
            sealed: object([]),
            rows: vec![],
            choices: vec![],
            entries: vec![],
            others: vec![],
            start: object([
                ("task", text("EJ4")),
                ("heights", layers()),
                ("state_digest", hash("given")),
                ("off", int(77120)),
            ]),
            extra: object([
                ("view", view.clone()),
                ("finder_model", text("finder")),
                ("readers", Value::Array(vec![reader("one", &view), reader("two", &view)])),
                ("states", Value::Array(vec![answer("A"), answer("B"), answer("C")])),
            ]),
            pictures: vec![(1, image, [10, 20, 30, 40], 1)],
        };
        s.host(1, "opening", [("epoch", int(11)), ("opening", int(1))]);
        s.save(10, "plan", "plan");
        s.save(20, "views", VIEWS);
        s.turn(30, "given", "seen");
        s.save(40, "document", "document");
        s.save(50, "checker", "checker");
        s.save(60, "report", "report");
        s.begin(70, "tool.views.draw");
        s.host(73, "end", [("work", text("dispatch")), ("id", int(70)), ("fate", text("running"))]);
        s.host(74, "begin", [("work", text("job")), ("id", int(71)), ("command", int(70)), ("opening", int(1))]);
        s.host(75, "end", [("work", text("job")), ("id", int(71)), ("fate", text("completed"))]);
        for (t, k) in [(76, "frame"), (77, "delivery")] {
            s.host(
                t,
                k,
                [
                    ("epoch", int(10)),
                    ("id", int(20)),
                    ("row", int(30)),
                    ("frame", int(40)),
                    ("order", int(1)),
                    ("actions", int(1)),
                ],
            );
        }
        s.driver(78, "look", [("look", int(1)), ("frame", s.pictures[0].1.clone())]);
        s.driver(79, "delivery", [("look", int(1)), ("delivery", int(1))]);
        s.driver(80, "decision", [("decision", int(1)), ("delivery", int(1))]);
        s
    }
    fn host<const N: usize>(&mut self, t: u64, k: &str, fields: [(&str, Value); N]) {
        self.rows.push(extend(
            object(fields),
            [("kind", text(k)), ("at", int(t)), ("seq", int(t)), ("launch", int(self.launch)), ("from", text("host"))],
        ));
    }
    fn driver<const N: usize>(&mut self, t: u64, k: &str, fields: [(&str, Value); N]) {
        self.choices.push(extend(
            object(fields),
            [("kind", text(k)), ("at", int(t)), ("launch", int(self.launch)), ("from", text("driver"))],
        ));
    }
    fn begin(&mut self, t: u64, name: &str) {
        self.driver(t, "press", [("press", int(t)), ("keys", int(1)), ("row", int(t))]);
        self.host(t, "press", [("id", int(t))]);
        self.driver(t + 1, "pressed", [("press", int(t)), ("events", int(1)), ("outcome", text("done"))]);
        self.host(
            t + 1,
            "begin",
            [("work", text("dispatch")), ("id", int(t)), ("command", int(t)), ("opening", int(1))],
        );
        self.host(t + 2, "dispatch", [("row", hash(name)), ("press", int(t)), ("events", int(0)), ("id", int(t))]);
    }
    fn save(&mut self, t: u64, name: &str, body: &str) {
        let path = format!("files/{name}.6cs");
        fs::write(self.world.join(&path), body).unwrap();
        put(&mut self.sealed, &path, Value::Array(vec![int(body.len() as u64), hash(body)]));
        self.begin(t, "file.document.save_as");
        self.host(t + 3, "saved", [("row", hash(&path)), ("last", hash(body)), ("id", int(t))]);
        self.host(t + 4, "end", [("work", text("dispatch")), ("id", int(t)), ("fate", text("completed"))]);
    }
    fn turn(&mut self, t: u64, from: &str, to: &str) {
        let order = int(self.entries.len() as u64 + 1);
        self.begin(t, "jumble.twist.menu");
        self.entries.push(object([
            ("number", order.clone()),
            ("epoch", int(11)),
            ("history", text("moves")),
            ("row", text("jumble.twist.menu")),
            ("after_domain", text("jumble")),
            ("before", hash(from)),
            ("after", hash(to)),
        ]));
        self.host(t + 3, "action", [("work", text("dispatch")), ("id", int(t)), ("order", order), ("state", hash(to))]);
    }
    fn judge(&self) -> es::Judged {
        self.with_log(&[])
    }
    /// The answer from all rows, which is also that from the rows that a long unit keeps.
    fn with_log(&self, log: &[Value]) -> es::Judged {
        let places = self.pictures.iter().map(|picture| picture.2).collect();
        let mut kept = crate::stream::Kept::new(&places);
        self.rows.iter().for_each(|row| kept.add(row.clone()));
        let [said, less] = [&self.rows, &kept.rows()].map(|rows| self.with_rows(rows, log));
        assert_eq!((said.lines, &said.failed, &said.open, &said.facts), (less.lines, &less.failed, &less.open, &less.facts));
        said
    }
    fn with_rows(&self, rows: &[Value], log: &[Value]) -> es::Judged {
        judge(Played {
            world: &self.world,
            sealed: &self.sealed,
            closed: &sha256_hex(b"close"),
            extra: &self.extra,
            start: &self.start,
            prepared: 0,
            main: &self.entries,
            others: &self.others,
            rows,
            choices: &self.choices,
            log,
            pictures: &self.pictures,
        })
    }
    fn want(&self, expected: Outcome) {
        let got = self.judge();
        assert_eq!(got.outcome, expected, "{:?} {:?}", got.failed, got.open);
    }
    fn state(&mut self, i: usize) -> &mut Value {
        at(get(&mut self.extra, "states"), i)
    }
    fn reader(&mut self, i: usize) -> &mut Value {
        at(get(&mut self.extra, "readers"), i)
    }
    fn no(&mut self, i: usize) {
        put(get(self.reader(i), "points"), "proof", point(false));
        put(self.reader(i), "verdict", text("not met"));
    }
}
#[test]
fn whole_and_right() {
    let s = Scene::new();
    s.want(Passed);
    assert_eq!(s.judge().lines, [Passed; 4]);
}
#[test]
fn one_letter_after_sealing() {
    let s = Scene::new();
    fs::write(s.world.join("files/checker.6cs"), "checkeR").unwrap();
    assert_ne!(s.judge().outcome, Passed);
}
#[test]
fn binds_checker_and_excludes_seen_and_duplicate_states() {
    for (k, v) in [
        ("checker", "other"),
        ("closed", "other"),
        ("state_digest", "given"),
        ("state_digest", "seen"),
        ("state_digest", "B"),
    ] {
        let mut s = Scene::new();
        put(s.state(0), k, hash(v));
        assert_ne!(s.judge().outcome, Passed);
    }
}
#[test]
fn two_covered_need_one_more() {
    let mut s = Scene::new();
    put(s.state(2), "covered", Value::Bool(false));
    put(s.state(2), "holds", Value::Bool(false));
    s.want(Unprovable);
    assert!(s.judge().open.iter().any(|o| o.contains("not covered") && o.contains("1 more")));
}
#[test]
fn one_break_overrules_three_successes() {
    let mut s = Scene::new();
    let mut broken = answer("D");
    put(&mut broken, "holds", Value::Bool(false));
    let Value::Array(states) = get(&mut s.extra, "states") else { panic!() };
    states.push(broken);
    s.want(Failed);
    let Value::Array(states) = get(&mut s.extra, "states") else { panic!() };
    states.reverse();
    s.want(Failed);
}

#[test]
fn conflicting_answers_are_independent_of_clock_and_order() {
    let mut s = Scene::new();
    let mut broken = answer("B");
    put(&mut broken, "holds", Value::Bool(false));
    let Value::Array(states) = get(&mut s.extra, "states") else { panic!() };
    states.push(broken);
    s.want(Failed);
    let before = s.judge();
    let Value::Array(states) = get(&mut s.extra, "states") else { panic!() };
    states.reverse();
    put(&mut states[0], "elapsed_ms", int(99));
    let after = s.judge();
    assert_eq!(before.lines, after.lines);
    assert_eq!(before.open, after.open);
    assert_eq!(before.failed, after.failed);
    assert_eq!(before.facts, after.facts);
}
#[test]
fn reader_split_needs_a_bound_computation() {
    let mut s = Scene::new();
    s.no(1);
    s.want(Unprovable);
    assert!(s.judge().open.iter().any(|o| o.contains("proof")));
    let resolution = extend(
        point(true),
        [
            ("document", hash("document")),
            ("checker", hash("checker")),
            ("closed", hash("close")),
            ("computation", text("Enumerated all rows in table 2.")),
            ("output", text("0 discrepancies")),
        ],
    );
    put(&mut s.extra, "settle", object([("proof", resolution)]));
    s.want(Passed);
    put(get(get(&mut s.extra, "settle"), "proof"), "document", hash("other"));
    s.want(Unprovable);
    s.no(0);
    s.want(Failed);
}
#[test]
fn independent_readers_of_the_right_text() {
    for (k, val) in [
        ("model", text("one")),
        ("model", text("finder")),
        ("finder", Value::Bool(true)),
        ("document", hash("other")),
        ("checker", hash("other")),
    ] {
        let mut s = Scene::new();
        put(s.reader(1), k, val);
        assert_ne!(s.judge().outcome, Passed);
    }
}
#[test]
fn plan_after_first_twist() {
    let mut s = Scene::new();
    let end = s.rows.iter_mut().find(|r| is(r, "end")).unwrap();
    put(end, "at", int(34));
    s.want(Failed);
}
/// The unit's second launch is the scene, and nobody saw the end of the first. `left` is what the driver found in the folder of the
/// documents after that, by name and text, or nothing where it did not say.
fn behind_a_broken_launch(mut s: Scene, left: Option<&[(&str, &str)]>) -> (Scene, Vec<Value>) {
    let row = |kind: &str, fields: Value| extend(fields, [("kind", text(kind))]);
    let exit = object([("at", int(1)), ("code", int(0)), ("from", text("driver")), ("launch", int(1)), ("unseen", Value::Bool(true))]);
    let launch = |number: u64| object([("at", int(0)), ("from", text("driver")), ("launch", int(number))]);
    s.rows.splice(0..0, [row("launch", launch(1)), row("exit", exit), row("launch", launch(2))]);
    let mut log = vec![row("opening", object([])), row("opened", object([]))];
    if let Some(left) = left {
        let files = left.iter().map(|(name, body)| (format!("files/{name}.6cs"), Value::Array(vec![int(body.len() as u64), hash(body)])));
        log.push(row("found", object([("files", Value::Object(files.collect()))])));
    }
    log.extend([row("opening", object([])), row("opened", object([]))]);
    let capture = Value::Array(vec![int(6_000_000), int(7_000_000)]);
    log.push(row("seen", object([("frame", s.pictures[0].1.clone()), ("device", int(10)), ("surface", int(20)), ("capture", capture)])));
    for r in s.choices.iter_mut().filter(|r| ["look", "delivery", "decision"].iter().any(|kind| is(r, kind))) {
        put(r, "at", int(nat(r, "at").unwrap() + 8_000_000));
        put(r, "row", int(log.len() as u64));
    }
    (s, log)
}
/// A save of the plan can be among the rows that a launch lost before the first action. The files that the next driver found tell
/// whether it is.
#[test]
fn a_plan_that_a_broken_launch_can_have_saved_is_no_fault() {
    // The plan is first saved after the first action, or it is changed after that.
    let late = || {
        let mut s = Scene::on_launch(2);
        put(s.rows.iter_mut().find(|r| is(r, "end")).unwrap(), "at", int(34));
        s
    };
    for (left, wanted) in [
        (None, Unprovable), (Some(&[("plan", "plan")][..]), Unprovable), (Some(&[("plan", "older plan")][..]), Unprovable), (Some(&[][..]), Failed),
        (Some(&[("views", "views")][..]), Failed),
    ] {
        let (s, log) = behind_a_broken_launch(late(), left);
        let judged = s.with_log(&log);
        assert_eq!(judged.lines, [wanted, Passed, Passed, Passed], "{left:?} {:?} {:?}", judged.failed, judged.open);
    }
    // A plan that was saved in time behind that launch stays the plan, whatever the launch lost.
    let (s, log) = behind_a_broken_launch(Scene::on_launch(2), None);
    assert_eq!(s.with_log(&log).lines, [Passed; 4]);
}
/// No later frame than the picture's may have stood on the screen as it was taken. The window's rows tell that, but not the lost ones.
#[test]
fn a_view_at_the_end_of_a_broken_launch_needs_a_later_row_of_the_window() {
    let (mut s, log) = behind_a_broken_launch(Scene::on_launch(2), None);
    s.rows.push(object([("at", int(13_000_000)), ("code", int(0)), ("from", text("driver")), ("kind", text("exit")), ("launch", int(2))]));
    assert_eq!(s.with_log(&log).lines, [Passed; 4]);
    put(s.rows.last_mut().unwrap(), "unseen", Value::Bool(true));
    let judged = s.with_log(&log);
    assert_eq!(judged.lines, [Passed, Passed, Unprovable, Passed]);
    assert!(judged.open.iter().any(|why| why.contains("the window's rows behind the view picture are lost")), "{:?}", judged.open);
    s.host(12_000_000, "press", [("id", int(500))]);
    assert_eq!(s.with_log(&log).lines[2], Unprovable);
    s.host(12_000_001, "press", [("id", int(501))]);
    assert_eq!(s.with_log(&log).lines, [Passed; 4]);
}
/// The rule of a counterexample can have been saved first in such a launch too.
#[test]
fn a_rule_that_a_broken_launch_can_have_saved_is_no_fault() {
    let late = || {
        let mut s = Scene::on_launch(2);
        s.save(12, "document", "# EJ counterexample\nthe statement");
        for i in 0..2 { put(s.reader(i), "document", hash("# EJ counterexample\nthe statement")); }
        s.save(90, "rule", "rule");
        s
    };
    let said = |judged: &es::Judged, why: &str| judged.failed.iter().chain(&judged.open).any(|said| said.contains(why));
    let fault = "rule written after its counterexample";
    let counter = |s: &mut Scene| {
        // The solver's own state breaks the statement.
        put(s.state(0), "state_digest", hash("seen"));
        put(s.state(0), "holds", Value::Bool(false));
    };
    for (left, faulty) in [(None, false), (Some(&[("rule", "rule")][..]), false), (Some(&[][..]), true), (Some(&[("rule", "older rule")][..]), true)] {
        let mut s = late();
        counter(&mut s);
        let (s, log) = behind_a_broken_launch(s, left);
        let judged = s.with_log(&log);
        assert_eq!((said(&judged, fault), said(&judged, "a save of the rule can be among the rows that launch 1 lost")), (faulty, !faulty),
            "{left:?} {:?} {:?}", judged.failed, judged.open);
    }
}
#[test]
fn engine_height_and_completed_answer_required() {
    for (k, val) in [
        ("height", int(6)),
        ("done", Value::Bool(false)),
        ("class", text("full")),
        ("heights", object([("0", int(177120))])),
        ("heights", object([("4", int(177119)), ("6", int(1))])),
    ] {
        let mut s = Scene::new();
        put(s.state(0), k, val);
        assert_ne!(s.judge().outcome, Passed);
    }
}
#[test]
fn missing_file_names_it() {
    for file in ["plan", "document", "checker", "views", "report"] {
        let s = Scene::new();
        let name = format!("{file}.6cs");
        fs::remove_file(s.world.join("files").join(&name)).unwrap();
        s.want(Unprovable);
        assert!(s.judge().open.iter().any(|o| o.contains(&name)));
    }
}
#[test]
fn job_and_delivered_picture_required() {
    for kind in ["saved", "delivery", "end"] {
        let mut s = Scene::new();
        s.rows.retain(|r| !is(r, kind));
        assert_ne!(s.judge().outcome, Passed);
    }
}
#[test]
fn counterexample_must_follow_the_recorded_rule_and_three_observations() {
    let mut s = Scene::new();
    s.save(81, "rule", "the rule");
    s.save(86, "document", "# EJ counterexample\nstatement");
    s.turn(100, "seen", "third");
    s.turn(110, "third", "counter");
    let mut broken = answer("counter");
    put(&mut broken, "holds", Value::Bool(false));
    put(&mut s.extra, "states", Value::Array(vec![broken, answer("given"), answer("seen"), answer("third")]));
    for i in 0..2 {
        put(s.reader(i), "document", hash("# EJ counterexample\nstatement"));
    }
    s.want(Passed);
    let end = s.rows.iter_mut().find(|r| is(r, "end") && r.get("id") == Some(&int(81))).unwrap();
    put(end, "at", int(114));
    s.want(Failed);
    let end = s.rows.iter_mut().find(|r| is(r, "end") && r.get("id") == Some(&int(81))).unwrap();
    put(end, "at", int(85));
    put(s.state(3), "covered", Value::Bool(false));
    s.want(Unprovable);
    put(s.state(3), "covered", Value::Bool(true));
    put(s.state(0), "state_digest", hash("seen"));
    assert_ne!(s.judge().outcome, Passed);
}

#[test]
fn extra_reader_missing_reader_and_stale_view() {
    let mut s = Scene::new();
    let extra = s.reader(0).clone();
    let Value::Array(readers) = get(&mut s.extra, "readers") else { panic!() };
    readers.push(extra);
    s.want(Unprovable);
    let Value::Array(readers) = get(&mut s.extra, "readers") else { panic!() };
    readers.pop();
    readers.pop();
    s.want(Unprovable);
    assert!(s.judge().open.iter().any(|o| o.contains("reader-2.json")));
    let mut s = Scene::new();
    put(get(s.reader(0), "view"), "source", hash("other"));
    s.want(Unprovable);
}

#[test]
fn only_a_view_export_can_stand_for_the_picture() {
    let mut s = Scene::new();
    let bad = VIEWS.replace("export view draw", "export view other");
    s.save(65, "views", &bad);
    put(get(&mut s.extra, "view"), "source", hash(&bad));
    for i in 0..2 {
        put(get(s.reader(i), "view"), "source", hash(&bad));
    }
    s.want(Unprovable);
}

#[test]
fn an_extra_solve_precludes_a_hidden_state() {
    let s = Scene::new();
    let others = [object([("entries", Value::Array(vec![object([("before", hash("A")), ("after", hash("B"))])]))])];
    let result = judge(Played {
        world: &s.world,
        sealed: &s.sealed,
        closed: &sha256_hex(b"close"),
        extra: &s.extra,
        start: &s.start,
        prepared: 0,
        main: &s.entries,
        others: &others,
        rows: &s.rows,
        choices: &s.choices,
        log: &[],
        pictures: &s.pictures,
    });
    assert_eq!(result.outcome, Unprovable);
    assert_eq!(result.facts.get("needed"), Some(&int(2)));
}

// Held::stand publishes a whole opening without routes. SolveMix then stages a
// scramble, previews it and commits it on the newly opened solve, all on one press.
fn new_solve(mixed: bool, turned: bool) -> Scene {
    let mut s = Scene::on_launch(2);
    s.launch = 1;
    let boundary = |kind, epoch, state| {
        object([("kind", text(kind)), ("epoch", int(epoch)), ("before", hash(state)), ("after", hash(state))])
    };
    let action = |order, epoch, command: &str, row, before, after, origin| {
        object([
            ("number", int(order)),
            ("epoch", int(epoch)),
            ("command", text(command)),
            ("row", text(row)),
            ("history", text("moves")),
            ("before", hash(before)),
            ("after", hash(after)),
            ("after_domain", text(if order == 1 { "full" } else { "jumble" })),
            ("origin", origin),
        ])
    };
    let mut entries = vec![boundary("genesis", 1, "full")];
    s.host(1, "opening", [("epoch", int(1)), ("opening", int(1)), ("genesis", hash("new"))]);
    for (id, command, row, after) in [(1, "start/1", "session.new", "full"), (2, "start/2", "jumble.on", "home")] {
        entries.push(action(id, 1, command, row, "full", after, object([("kind", text("workspace"))])));
        s.host(
            3 * id,
            "begin",
            [("work", text("dispatch")), ("opening", int(1)), ("id", int(id)), ("command", hash(command))],
        );
        s.host(
            3 * id + 1,
            "action",
            [("work", text("dispatch")), ("id", int(id)), ("order", int(id)), ("state", hash(after))],
        );
        s.host(3 * id + 2, "end", [("work", text("dispatch")), ("id", int(id)), ("fate", text("committed"))]);
    }
    s.host(9, "closing", [("opening", int(1))]);
    entries.push(boundary("epoch", 12, "home"));
    s.host(10, "opening", [("epoch", int(12)), ("opening", int(2)), ("genesis", hash("new"))]);
    if mixed {
        // The press confirming creation precedes the first opening.
        s.driver(0, "press", [("press", int(3)), ("keys", int(1)), ("row", int(3))]);
        s.host(0, "press", [("id", int(3))]);
        s.driver(1, "pressed", [("press", int(3)), ("events", int(1)), ("outcome", text("done"))]);
        let press = s.rows.pop().unwrap();
        let i = s.rows.iter().position(|r| r.get("launch")==Some(&int(1))).unwrap();
        s.rows.insert(i,press);
        for (id, row) in [(3, "jumble.scramble"), (4, "operation.preview"), (5, "jumble.word.commit")] {
            let command = format!("shell/12/{}", id - 2);
            let at = 10 * id;
            s.host(
                at,
                "begin",
                [("work", text("dispatch")), ("opening", int(2)), ("id", int(id)), ("command", hash(&command))],
            );
            // The window sends them itself, in later frames: a real record names no press and no ticket.
            s.host(at + 1, "dispatch", [("row", hash(row)), ("press", int(0)), ("events", int(0)), ("id", int(id))]);
            let job = id != 5;
            let (work, key) = if job { ("job", id - 2) } else { ("dispatch", id) };
            if job {
                s.host(at + 2, "end", [("work", text("dispatch")), ("id", int(id)), ("fate", text("running"))]);
                s.host(
                    at + 3,
                    "begin",
                    [("work", text(work)), ("opening", int(2)), ("id", int(key)), ("command", hash(&command))],
                );
            }
            if id != 4 {
                let order = if job { 3 } else { 4 };
                let after = if job { "home" } else { "mixed" };
                let origin = if job {
                    object([("kind", text("workspace"))])
                } else {
                    object([
                        ("kind", text("scramble")),
                        ("generator", text("c600-jumble-scramble-10000-1")),
                        ("lattice_length", int(10000)),
                        ("length", int(6)),
                        ("seed", int(7)),
                    ])
                };
                entries.push(action(order, 12, &command, row, "home", after, origin));
                s.host(
                    at + 4,
                    "action",
                    [("work", text(work)), ("id", int(key)), ("order", int(order)), ("state", hash(after))],
                );
            }
            s.host(
                at + 5,
                "end",
                [
                    ("work", text(work)),
                    ("id", int(key)),
                    ("fate", text(if id == 4 { "completed" } else { "committed" })),
                ],
            );
        }
    }
    s.host(60, "closing", [("opening", int(2))]);
    if turned {
        s.launch = 3;
        entries.push(boundary("epoch", 13, "mixed"));
        s.host(1, "opening", [("epoch", int(13)), ("opening", int(1)), ("genesis", hash("new"))]);
        s.begin(5, "jumble.twist.menu");
        let begun = s.rows.iter_mut().rev().find(|r| is(r, "begin")).unwrap();
        put(begun, "command", hash("shell/13/1"));
        entries.push(action(
            5,
            13,
            "shell/13/1",
            "jumble.twist.menu",
            "mixed",
            "turned",
            object([("kind", text("turn"))]),
        ));
        s.host(8, "action", [("work", text("dispatch")), ("id", int(5)), ("order", int(5)), ("state", hash("turned"))]);
        s.host(9, "end", [("work", text("dispatch")), ("id", int(5)), ("fate", text("committed"))]);
    }
    s.launch = 2;
    s.rows.sort_by_key(|r| nat(r, "launch").unwrap());
    s.choices.sort_by_key(|r| nat(r, "launch").unwrap());
    s.others.push(object([("entries", Value::Array(entries))]));
    s
}

#[test]
fn opened_without_a_turn() {
    new_solve(false, false).want(Passed);
}

#[test]
fn drill_a_later_scramble_is_play() {
    // One that the solver began and the window ended is no mix that the program makes: nobody sent its end, so nothing is proved.
    let mix = ["jumble.scramble", "operation.preview", "jumble.word.commit"];
    for (own, wanted) in [(&mix[..1], Unprovable), (&mix[1..2], Unprovable), (&mix[2..], Failed), (&mix[..], Failed)] {
        let mut s = new_solve(true, false);
        for r in s.rows.iter_mut().chain(&mut s.choices).filter(|r| r.get("launch")==Some(&int(1)) && (is(r,"press") || is(r,"pressed"))) {
            put(r, "at", int(11));
            put(r, "seq", int(11));
        }
        for r in s.rows.iter_mut().filter(|r| is(r,"dispatch") && own.iter().any(|name| r.get("row")==Some(&hash(name)))) {
            put(r, "press", int(3));
        }
        assert_eq!(s.judge().lines[0], wanted, "{own:?}");
    }
}

/// The mix of a new solve that a restart of the program cut behind its draw. The solver presses the button of the mix that stands
/// there, and the window makes the preview and the commit in the next launch, again without naming a press.
fn resumed_mix() -> Scene {
    let mut s = new_solve(true, false);
    let Some(Value::Object(solve)) = s.others.last_mut() else { panic!() };
    let Some(Value::Array(entries)) = solve.get_mut("entries") else { panic!() };
    put(entries.last_mut().unwrap(), "epoch", int(13));
    let last = entries.len() - 1;
    entries.insert(last, object([("kind", text("epoch")), ("epoch", int(13)), ("before", hash("home")), ("after", hash("home"))]));
    s.launch = 3;
    s.host(38, "opening", [("epoch", int(13)), ("opening", int(1)), ("genesis", hash("new"))]);
    for r in s.rows.iter_mut().filter(|r| r.get("launch") == Some(&int(1)) && nat(r, "at").is_ok_and(|at| (40..60).contains(&at))) {
        put(r, "launch", int(3));
        if r.get("opening").is_some() { put(r, "opening", int(1)); }
    }
    s.host(39, "press", [("id", int(7))]);
    s.driver(39, "press", [("press", int(7)), ("keys", int(1)), ("row", int(7))]);
    s.driver(40, "pressed", [("press", int(7)), ("events", int(1)), ("outcome", text("done"))]);
    s.host(60, "closing", [("opening", int(1))]);
    // The unit's own solve is opened last, so that a turn here would come before the plan.
    for r in s.rows.iter_mut().chain(&mut s.choices).filter(|r| r.get("launch") == Some(&int(2))) { put(r, "launch", int(4)); }
    s.rows.sort_by_key(|r| (nat(r, "launch").unwrap(), nat(r, "at").unwrap()));
    s.choices.sort_by_key(|r| (nat(r, "launch").unwrap(), nat(r, "at").unwrap()));
    s.launch = 4;
    s
}

#[test]
fn a_mix_that_goes_on_after_a_restart_is_the_windows() {
    let s = resumed_mix();
    assert_eq!(s.judge().lines, [Passed; 4]);
    let sent = |s: &mut Scene, row: &str, change: &dyn Fn(&mut Value)| {
        let found: Vec<_> = s.rows.iter_mut().filter(|r| is(r, "dispatch") && r.get("row") == Some(&hash(row))).collect();
        assert_eq!(found.len(), 1, "{row}");
        found.into_iter().for_each(change);
    };
    // A command of the solver's own among the three, or none at all, and the word is not proven to be the window's.
    for (row, id, wanted) in [("jumble.scramble", 3, Unprovable), ("operation.preview", 7, Unprovable), ("jumble.word.commit", 7, Failed)] {
        let mut s = resumed_mix();
        sent(&mut s, row, &|r| put(r, "press", int(id)));
        assert_eq!(s.judge().lines[0], wanted, "{row}");
    }
    let mut s = resumed_mix();
    sent(&mut s, "operation.preview", &|r| put(r, "row", hash("view.reset")));
    assert_eq!(s.judge().lines[0], Unprovable);
    // The preview of the launch before is not the one that this commit followed.
    let mut s = resumed_mix();
    let from = s.rows.iter().position(|r| is(r, "dispatch") && r.get("row") == Some(&hash("operation.preview"))).unwrap();
    let mut early = s.rows.remove(from);
    for (key, to) in [("launch", 1), ("at", 59), ("seq", 59)] { put(&mut early, key, int(to)); }
    s.rows.insert(s.rows.iter().position(|r| r.get("launch") == Some(&int(3))).unwrap(), early);
    assert_eq!(s.judge().lines[0], Unprovable);
}

/// The solver stops the mix of a new solve and presses its button again: the window takes its word back and draws another one.
#[test]
fn drill_a_mix_that_was_stopped_and_begun_again_is_the_windows_too() {
    let mut s = new_solve(true, false);
    let entries = s.others.last_mut().unwrap();
    let Value::Object(solve) = entries else { panic!() };
    let Some(Value::Array(entries)) = solve.get_mut("entries") else { panic!() };
    let drawn = entries.iter().position(|e| e.get("row") == Some(&text("jumble.scramble"))).unwrap();
    // The first draw and what cleared it stand before the draw that was committed, each with its own command and work.
    let (mut first, mut cleared) = (entries[drawn].clone(), entries[drawn].clone());
    put(&mut first, "command", text("shell/12/91"));
    put(&mut cleared, "command", text("shell/12/92"));
    put(&mut cleared, "row", text("jumble.word.stage"));
    for (at, order) in [(drawn, 5), (drawn + 1, 6)] { put(&mut entries[at], "number", int(order)); }
    for (e, order) in [(&mut first, 3), (&mut cleared, 4)] { put(e, "number", int(order)); }
    entries.splice(drawn..drawn, [first, cleared]);
    for r in s.rows.iter_mut().filter(|r| is(r, "action") && r.get("launch") == Some(&int(1))) {
        let order = nat(r, "order").unwrap();
        if order >= 3 { put(r, "order", int(order + 2)); }
    }
    let mut added = Vec::new();
    for (id, row, command, order) in [(91, "jumble.scramble", "shell/12/91", 3), (92, "jumble.word.stage", "shell/12/92", 4)] {
        let from = s.rows.len();
        s.launch = 1;
        s.host(11, "begin", [("work", text("dispatch")), ("opening", int(2)), ("id", int(id)), ("command", hash(command))]);
        s.host(11, "dispatch", [("row", hash(row)), ("press", int(0)), ("events", int(0)), ("id", int(id))]);
        s.host(11, "action", [("work", text("dispatch")), ("id", int(id)), ("order", int(order)), ("state", hash("home"))]);
        s.host(11, "end", [("work", text("dispatch")), ("id", int(id)), ("fate", text("committed"))]);
        added.extend(s.rows.drain(from..));
    }
    s.launch = 2;
    let i = s.rows.iter().position(|r| is(r, "dispatch") && r.get("row") == Some(&hash("jumble.scramble"))).unwrap() - 1;
    s.rows.splice(i..i, added);
    assert_eq!(s.judge().lines[0], Passed);
    // With a press on the word that was cleared it is a turn of the solver's hand before the plan.
    for r in s.rows.iter_mut().filter(|r| is(r, "dispatch") && r.get("id") == Some(&int(92))) { put(r, "press", int(3)); }
    assert_ne!(s.judge().lines[0], Passed);
}

#[test]
fn drill_view_needs_the_captured_frame_on_its_surface() {
    let mut s = Scene::new();
    let log = [object([("kind",text("seen")),("frame",s.pictures[0].1.clone()),
        ("device",int(10)), ("surface",int(20)), ("capture",Value::Array(vec![int(6_000_000),int(7_000_000)]))])];
    for r in &mut s.choices {
        if is(r,"look") { put(r,"row",int(1)); }
        if nat(r,"at").unwrap()>=78 { put(r,"at",int(nat(r,"at").unwrap()+8_000_000)); }
    }
    s.host(78,"frame",[("epoch",int(10)),("id",int(21)),("row",int(30)),("frame",int(41)),("actions",int(1)),("order",int(1))]);
    assert_eq!(s.with_log(&log).lines[2],Passed);
    put(s.rows.last_mut().unwrap(),"id",int(20));
    assert_eq!(s.with_log(&log).lines[2],Unprovable);
    put(s.rows.last_mut().unwrap(),"at",int(76));
    assert_eq!(s.with_log(&log).lines[2],Unprovable);
}

#[test]
fn drill_no_view_before_delivery() {
    let mut s = Scene::new();
    let delivered = s.rows.iter_mut().find(|r| is(r,"delivery")).unwrap();
    put(delivered,"at",int(90));
    assert_eq!(s.judge().lines[2],Unprovable);
}

#[test]
fn mixed_before_the_plan_is_not_a_turn_but_never_hidden() {
    let mut s = new_solve(true, false);
    s.want(Passed);
    for state in ["home", "mixed"] {
        put(s.state(0), "state_digest", hash(state));
        let result = s.judge();
        assert_eq!(result.outcome, Unprovable);
        assert_eq!(result.facts.get("needed"), Some(&int(1)));
        assert!(result.open.iter().any(|reason| reason.contains("given or reached")));
    }
}

#[test]
fn resumed_new_solve_turn_still_needs_its_press() {
    let mut s = new_solve(true, true);
    s.want(Passed);
    put(s.state(0), "state_digest", hash("turned"));
    s.want(Unprovable);
    put(s.state(0), "state_digest", hash("A"));
    s.choices.retain(|r| r.get("launch") != Some(&int(3)));
    s.want(Unprovable);
}

/// The checker's answers count for nothing where nobody knows which states the solver had seen.
#[test]
fn without_a_history_no_line_that_needs_it_stands() {
    let mut s = Scene::new();
    put(&mut s.entries[0], "row", Value::Null);
    let said = s.judge();
    assert_eq!(said.lines, [Unprovable, Unprovable, Passed, Passed], "{:?}", said.open);
    // Without a readable record no save is known, so no reader can have named the checker that was saved either.
    let mut s = Scene::new();
    s.rows.push(object([("kind", text("frame"))]));
    let said = s.judge();
    assert_eq!(said.lines, [Unprovable; 4], "{:?}", said.open);
}

#[test]
fn the_first_real_turn_in_another_solve_sets_the_plan_deadline() {
    let mut s = new_solve(true, true);
    for row in s.rows.iter_mut().chain(&mut s.choices) {
        if row.get("launch") == Some(&int(2)) {
            put(row, "launch", int(4));
        }
    }
    assert_eq!(s.judge().lines, [Failed, Passed, Passed, Passed]);
}

#[test]
fn the_mix_is_an_earlier_observation_for_a_counterexample() {
    let mut s = new_solve(true, false);
    s.save(81, "rule", "the rule");
    s.save(86, "document", "# EJ counterexample\nstatement");
    s.turn(100, "seen", "counter");
    for i in 0..2 {
        put(s.reader(i), "document", hash("# EJ counterexample\nstatement"));
    }
    let mut broken = answer("counter");
    put(&mut broken, "holds", Value::Bool(false));
    put(&mut s.extra, "states", Value::Array(vec![broken, answer("given"), answer("seen"), answer("mixed")]));
    s.want(Passed);
}

#[test]
fn an_opening_job_before_the_view_has_no_route() {
    let mut s = Scene::new();
    s.host(5, "begin", [("work", text("job")), ("opening", int(0)), ("id", int(1)), ("command", hash("opening/1"))]);
    s.host(6, "end", [("work", text("job")), ("id", int(1)), ("fate", text("completed"))]);
    s.rows.sort_by_key(|row| nat(row, "seq").unwrap());
    s.want(Passed);
    s.rows.retain(|r| !is(r, "dispatch") || r.get("id") != Some(&int(70)));
    s.want(Unprovable);
}

#[test]
fn drill_a_placeholder_is_not_the_handed_in_plan() {
    let mut s = Scene::new();
    s.save(90, "plan", "revised plan");
    assert_eq!(s.judge().lines, [Failed, Passed, Passed, Passed]);
    assert_eq!(s.judge().facts.get("plan_changed"), Some(&Value::Bool(true)));
    s.rows.retain(|r| !is(r, "saved") || r.get("id") != Some(&int(10)));
    assert_eq!(s.judge().lines[0], Failed);
    let mut s = Scene::new();
    s.save(90, "plan", "revised plan");
    s.rows.retain(|r| !is(r, "saved") || r.get("id") != Some(&int(90)));
    s.want(Unprovable);
}

#[test]
fn drill_a_changed_source_no_longer_proves_the_view() {
    let mut s = Scene::new();
    let final_text = format!("{VIEWS}\n# question");
    s.save(90, "views", &final_text);
    put(get(&mut s.extra, "view"), "source", hash(&final_text));
    for i in 0..2 {
        put(get(s.reader(i), "view"), "source", hash(&final_text));
    }
    assert_eq!(s.judge().lines, [Passed, Passed, Unprovable, Passed]);
    assert_eq!(s.judge().facts.get("views_changed"), Some(&Value::Bool(true)));
    s.rows.retain(|r| !is(r, "saved") || r.get("id") != Some(&int(20)));
    assert_eq!(s.judge().lines[2], Unprovable);
}

#[test]
fn operator_names_roles_not_digests() {
    let mut s = Scene::new();
    let mut parts = Vec::new();
    for (role, alias) in
        [("plan", "outline"), ("checker", "test"), ("document", "claim"), ("views", "charts"), ("report", "notes")]
    {
        let (from, to) = (format!("files/{role}.6cs"), format!("files/{alias}.6cs"));
        fs::rename(s.world.join(&from), s.world.join(&to)).unwrap();
        let Value::Object(sealed) = &mut s.sealed else { panic!() };
        let seal = sealed.remove(&from).unwrap();
        sealed.insert(to.clone(), seal);
        let saved = s.rows.iter_mut().find(|r| r.get("row") == Some(&hash(&from))).unwrap();
        put(saved, "row", hash(&to));
        parts.push(Value::Array(vec![text(role), text(&to)]));
    }
    s.want(Unprovable);
    put(&mut s.extra, "parts", Value::Array(parts.clone()));
    s.want(Passed);
    assert_eq!(s.judge().facts.get("files").unwrap().get("checker"), Some(&text("files/test.6cs")));
    parts.push(parts[0].clone());
    put(&mut s.extra, "parts", Value::Array(parts.clone()));
    s.want(Unprovable);
    parts.pop();
    put(&mut s.extra, "parts", Value::Array(parts.clone()));
    put(&mut s.sealed, "files/test.6cs", Value::Null);
    s.want(Unprovable);
}

#[test]
fn duplicate_or_shared_part_is_not_evidence_even_with_default_files() {
    let mut s = Scene::new();
    let plan = Value::Array(vec![text("plan"), text("files/plan.6cs")]);
    put(&mut s.extra, "parts", Value::Array(vec![plan.clone(), plan]));
    s.want(Unprovable);
    put(&mut s.extra, "parts", Value::Array(vec![Value::Array(vec![text("report"), text("files/views.6cs")])]));
    s.want(Unprovable);
    put(&mut s.extra, "parts", Value::Array(vec![Value::Array(vec![text("plan"), text("files/document.6cs")])]));
    s.want(Unprovable);
}
