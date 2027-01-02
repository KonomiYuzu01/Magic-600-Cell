//! One solve that holds everything that the round of the ADR changes adds, and what of it stands in a solve.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use c600_command::solving::draft_ref;
use c600_command::{draft_args, CommandLayer, Direction, HeadlessFrames, History, Receipt, Secret, Shell, Status};
use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;
use c600_session::command_store::SessionDisk;
use c600_session::JournalStore;
use c600_tools::workspace;

use crate::host::{self, Host};

/// A folder for one test, which goes with it.
pub struct Temp(pub PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Temp {
    pub fn new(name: &str) -> Temp {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("seams-{name}-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        Temp(root)
    }
}

pub fn repo() -> PathBuf {
    std::path::absolute(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")).unwrap()
}

pub fn menu() -> PathBuf {
    repo().join("research/jumbling/fixtures/wj-I_a.json")
}

pub fn text(text: &str) -> Value {
    Value::String(text.to_owned())
}

pub fn parsed(text: &str) -> Value {
    json::parse(text.as_bytes()).unwrap_or_else(|error| panic!("{text}: {error:?}"))
}

#[track_caller]
pub fn at<'a>(value: &'a Value, keys: &str) -> &'a Value {
    let step = |value: &'a Value, key: &str| match value {
        Value::Array(list) => list.get(key.parse::<usize>().unwrap()),
        _ => value.get(key),
    };
    keys.split('/').fold(value, |value, key| step(value, key).unwrap_or_else(|| panic!("no {key} in {value:?}")))
}

pub fn kernel() -> Arc<Kernel> {
    static KERNEL: LazyLock<Arc<Kernel>> = LazyLock::new(|| Arc::new(Kernel::load(&repo().join("assets")).unwrap()));
    KERNEL.clone()
}

/// The places of `orbit`.
pub fn places(orbit: u32) -> Vec<i64> {
    static CONTEXT: LazyLock<Context> = LazyLock::new(|| Context::load(&repo().join("assets")).unwrap());
    let of = CONTEXT.model.orbit_id.iter().enumerate();
    of.filter(|(_, at)| **at as u32 == orbit).map(|(place, _)| place as i64).collect()
}

pub fn recipe(letters: &[i64]) -> Value {
    let moves = Value::Array(letters.iter().copied().map(Value::Int).collect());
    Value::Array(vec![json::object([("kind", text("word")), ("moves", moves)])])
}

/// The program without its window, over the journal of a solve that no host has open.
pub struct Desk {
    pub layer: CommandLayer<JournalStore>,
    shell: Shell,
    frames: HeadlessFrames,
}

impl Desk {
    pub fn open(folder: &Path) -> Desk {
        let store = JournalStore::open(Box::new(SessionDisk::existing(folder).unwrap())).unwrap();
        let secret = Secret::launch();
        let layer = CommandLayer::open(kernel(), workspace::table(), secret.clone(), store).unwrap();
        Desk::over(layer, secret)
    }

    pub fn over(mut layer: CommandLayer<JournalStore>, secret: Secret) -> Desk {
        layer.set_settle(Duration::ZERO);
        workspace::install(&mut layer);
        let frames = HeadlessFrames::after(&layer);
        Desk { layer, shell: Shell::new(secret, "seams"), frames }
    }

    pub fn press(&mut self, row: &str, args: &Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args.clone()).unwrap_or_else(|error| panic!("{row}: {error:?}"))
    }

    /// Presses `row`, which must take effect.
    #[track_caller]
    pub fn done(&mut self, row: &str, args: &Value) -> Receipt {
        let receipt = self.press(row, args);
        let done = matches!(receipt.status, Status::Committed(_) | Status::Completed(_));
        assert!(done, "{row} {}: {:?}", args.canonical(), receipt.status);
        receipt
    }

    /// Prepares `draft`, shows it and presses the commit.
    #[track_caller]
    pub fn execute(&mut self, draft: &Value) -> Receipt {
        let receipt = self.press("operation.preview", draft);
        let Status::Running(id) = receipt.status else { panic!("{receipt:?}") };
        self.layer.run_jobs();
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        self.press("operation.execute", &json::object([("preview", Value::Int(id as i64))]))
    }

    #[track_caller]
    pub fn commit(&mut self, draft: &Value) {
        let receipt = self.execute(draft);
        assert!(matches!(receipt.status, Status::Committed(_)), "{}: {:?}", draft.canonical(), receipt.status);
    }

    #[track_caller]
    pub fn turn(&mut self, letters: &[i64]) {
        self.commit(&draft_args(&recipe(letters)));
    }

    /// One step of the moves, or of the desk's own history.
    #[track_caller]
    pub fn step(&mut self, row: &str) -> bool {
        let direction = if row.ends_with("undo") { Direction::Undo } else { Direction::Redo };
        let hint = match row.starts_with("desk") {
            true => self.layer.desk_hint(direction),
            false => self.layer.undo_hint(direction),
        };
        let Some(hint) = hint else { return false };
        self.done(row, &json::object([("confirm", Value::Bool(true)), ("hint", hint.to_json())]));
        true
    }
}

/// The turns of the orbit's own star, which brings back everything outside it.
pub fn star(orbit: i64) -> Vec<i64> {
    let fields =
        [("kind", text("star")), ("node", Value::Int(1)), ("orbit", Value::Int(orbit)), ("sign", Value::Int(1))];
    let kernel = kernel();
    let recipe = kernel.recipe(&Value::Array(vec![json::object(fields)])).unwrap();
    kernel.letters(&recipe).unwrap().into_iter().map(i64::from).collect()
}

/// What a press of a row is answered that the build has not.
pub const NO_ROW: &str = "KN5:input.row_not_built";

/// The kinds of records that the solve of [`full`] has none of yet; all of them are older than the round. It must have every
/// other one that a row of the table writes (`record_kinds`), so that a kind that comes later has to be put into it.
pub const NOT_YET: [&str; 14] = [
    "session.timer.start",
    "session.timer.stop",
    "grip/",
    "claim/",
    "filter.apply",
    "filter/draft",
    "filter/saved/",
    "structure.layer",
    "overlay/change",
    "overlay/layout",
    "jumble/scramble",
    "draft/recording/",
    "source/recording/",
    "research.",
];

/// Sends `row` to the host's solve and answers its receipt once it has ended. It must take effect.
#[track_caller]
pub fn ended(host: &Host, row: &str, args: &Value) -> Value {
    let receipt = ends(host, row, args);
    assert_eq!(receipt.get("code"), Some(&Value::Null), "{row}: {}", receipt.canonical());
    receipt
}

/// The same for a row that may be refused. A row that never ends would hold the test for ever, so the host's work is
/// driven a bounded number of times and not for a time.
#[track_caller]
pub fn ends(host: &Host, row: &str, args: &Value) -> Value {
    let sent = match row {
        "file.document.save_as" | "file.document.close" => {
            host.invoke_on(&marked(host, at(args, "document")), row, args)
        }
        _ => host.invoke(row, args),
    };
    ended_of(host, &sent.unwrap_or_else(|error| panic!("{row}: {error}")))
}

/// The receipt of the command that `sent` names, once it has ended.
#[track_caller]
pub fn ended_of(host: &Host, sent: &Value) -> Value {
    let command = at(sent, "command").clone();
    for _ in 0..30_000 {
        host.pump().unwrap();
        let answer = host.receipts().unwrap();
        let mut receipts = at(&answer, "receipts").as_array().unwrap().iter();
        if let Some(receipt) = receipts.find(|receipt| receipt.get("command") == Some(&command)) {
            return receipt.clone();
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    panic!("no end of {}", sent.canonical());
}

/// What the window says that it saw of the open document `id`, with which the document's rows go.
pub fn marked(host: &Host, id: &Value) -> Value {
    let view = host.documents().unwrap();
    let mut open = at(&view, "documents").as_array().unwrap().iter();
    let document = open.find(|document| document.get("document") == Some(id)).expect("the document is open");
    let mark = ["document", "number", "edit", "sha256", "file"].map(|key| (key, at(document, key).clone()));
    json::object([("opening", at(&view, "opening").clone()), ("document", json::object(mark))])
}

/// One turn of the twist menu, which a recording hears.
pub const TWIST: &str = r#"{"cap": 5, "rotation": {
    "menu": {"order": "5a0429d2946fbf58b495d8f300e24a3fa164b1d9518ce4a5c3f4ef0a40625c3c",
        "set": "fddc8532b9184bd1b413c1032b5a7a305dd9fd1f10385d87ba6ec4fd06eb958c"},
    "operation": {"kind": "menu_direct"},
    "request": "LX9B1|M|fddc8532b9184bd1b413c1032b5a7a305dd9fd1f10385d87ba6ec4fd06eb958c|5a0429d2946fbf58b495d8f300e24a3fa164b1d9518ce4a5c3f4ef0a40625c3c|2\n"}}"#;

/// Puts the solve that holds everything into `<root>/solve`, with its documents in `<root>/docs`; the solve's folder.
/// Nobody has it open afterwards.
pub fn full(root: &Path) -> PathBuf {
    let (folder, docs) = (root.join("solve"), root.join("docs"));
    std::fs::create_dir(&docs).unwrap();
    begun(&folder, &docs);
    let folder = &folder;
    let mut desk = Desk::open(folder);
    desk.done("session.scramble", &parsed(r#"{"length": 3, "phase": "Core", "seed": 7}"#));
    desk.commit(&json::object([("draft", draft_ref())]));
    // A turn behind a mark, before anything is closed: a way back that the closed layer stands in.
    desk.done("session.checkpoint.save", &mark(&desk, "mixed"));
    desk.turn(&[12]);
    let mixed = desk.layer.position().order;
    let own = places(4);
    let [a, b, d, e, f] = [0, 1, 3, 4, 5].map(|n| own[n]);
    let far = places(9);
    let ring = recipe(&star(4)).canonical();
    // A turn that takes the place of the present block along.
    let carries = |letter: &i32| {
        let (from, to) = desk.layer.kernel().letter_pairs(*letter).unwrap();
        let at = |slot: &i32| i64::from(desk.layer.kernel().slot_positions()[*slot as usize]);
        from.iter().zip(to).any(|(from, to)| at(from) == far[4] && at(to) != far[4])
    };
    let along = (1..1_200).step_by(2).find(carries).expect("no place stands still under every turn");
    let revision = |desk: &Desk| desk.layer.revision().to_json().canonical();
    let rows: Vec<(&str, String)> = vec![
        // What the solver names, and blocks of it.
        ("set.save", format!(r#"{{"kind": "position", "members": [{}, {}], "name": "ring"}}"#, far[0], far[1])),
        ("block.add_home", format!(r#"{{"mode": "position", "positions": [{}, {}]}}"#, far[2], far[3])),
        ("block.add_current", format!(r#"{{"mode": "exact", "positions": [{}], "revision": REVISION}}"#, far[4])),
        (
            "block.reference.set",
            format!(
                r#"{{"block": {{"record": "block/current", "version": 1}},
                "reference": {{"recipe": [{{"kind": "word", "moves": [{along}]}}]}}}}"#
            ),
        ),
        // Two layers of locks, one of them open, a place and an orbit by themselves.
        (
            "protection.layer.save",
            format!(
                r#"{{"holds": {{"groups": ["set/ring", "block/home"], "orbits": [], "pieces": [], "places": [{}]}},
                "name": "the first ring", "on": true}}"#,
                far[5]
            ),
        ),
        (
            "protection.layer.save",
            format!(
                r#"{{"holds": {{"groups": [], "orbits": [7], "pieces": [{}], "places": []}}, "name": "later", "on": false}}"#,
                far[6]
            ),
        ),
        ("protection.position.protect", format!(r#"{{"mode": "exact", "position": {}}}"#, far[7])),
        ("protection.orbit.set", r#"{"orbits": [12]}"#.into()),
        // Macros with sockets, notes and another form.
        ("macro.save", format!(r#"{{"confirm": true, "name": "ring", "word": {{"recipe": {ring}}}}}"#)),
        (
            "macro.socket.set",
            r#"{"macro": {"record": "macro/ring", "version": 1},
            "sockets": [{"slot": "target"}, {"name": "times", "slot": "value", "type": "Nat"}]}"#
                .into(),
        ),
        ("macro.variant.create", r#"{"macro": {"record": "macro/ring", "version": 1}, "transform": "inverse"}"#.into()),
        (
            "macro.metadata.set",
            r#"{"macro": {"record": "macro/ring", "version": 1}, "metadata": {"note": "turns three", "tile": null}}"#
                .into(),
        ),
        // The values of a construction of the last buffer.
        ("endgame.configure", r#"{"family": "transfer", "parameters": {"q": [4, 3, 0, 2, 1], "x": 4242}}"#.into()),
        ("reference.set", r#"{"word": {"record": "macro/ring", "version": 1}}"#.into()),
        // The goals, the plan and the roles.
        ("solve.goal.begin", r#"{"done": "when it is closed", "name": "the first ring"}"#.into()),
        ("solve.goal.begin", r#"{"done": "", "name": "the second ring"}"#.into()),
        (
            "solve.plan.set",
            format!(
                r#"{{"plan": [{{"set": "order", "to": [4, 7]}}, {{"orbit": 4, "set": "buffers", "to": [{a}, {b}]}},
                {{"orbit": 4, "set": "tool", "to": {{"record": "macro/ring", "version": 1}}}},
                {{"orbit": 4, "set": "note", "to": "mind the centre"}}, {{"set": "tomorrow", "to": "the second ring"}}]}}"#
            ),
        ),
        ("solve.plan.take", r#"{"buffers": true, "orbit": 4, "plan": PLAN, "tool": true}"#.into()),
        ("target.current.set", format!(r#"{{"destination": {d}, "piece": {d}}}"#)),
        ("target.frame.set", format!(r#"{{"frame": "home", "position": {d}}}"#)),
        ("target.next.set", format!(r#"{{"destination": {f}, "piece": {e}}}"#)),
        (
            "operation.phase.edit",
            r#"{"phase": "Prepare", "word": {"recipe": [{"kind": "word", "moves": [5, 9]}]}}"#.into(),
        ),
        // Words about the solve and an arrangement by hand.
        ("solve.record.note", r#"{"record": {"entry": null, "solve": SOLVE}, "text": "began slowly"}"#.into()),
        ("work.layout.set", r#"{"layout": {"hand1": "AAAAYWJj"}}"#.into()),
    ];
    for (row, args) in rows {
        let plan = at(&desk.layer.solve_plan(&json::object([])).unwrap(), "plan").canonical();
        let solve = at(&desk.layer.solve_tree(&json::object([])).unwrap(), "lines/0/line").canonical();
        let args = args.replace("REVISION", &revision(&desk)).replace("PLAN", &plan).replace("SOLVE", &solve);
        desk.done(row, &parsed(&args));
    }
    desk.turn(&star(4));
    desk.done("session.checkpoint.save", &mark(&desk, "ring one"));
    lines(&mut desk, mixed);
    // A step of each history that a redo can still reach.
    desk.turn(&star(20));
    assert!(desk.step("session.undo") && desk.step("desk.undo"));
    folder.clone()
}

/// Two further lines from the step `mixed`, each with a turn and a name of the solver's, one of them hidden; the solver
/// stands on the first line again, which has a name too.
fn lines(desk: &mut Desk, mixed: u64) {
    let stood = desk.layer.position().order;
    let open = |name: &str| parsed(&format!(r#"{{"at": {mixed}, "name": "{name}"}}"#));
    desk.done("session.branch.open", &open("the long way"));
    desk.turn(&star(5));
    desk.done("session.branch.open", &open("a dead end"));
    let hidden = desk.layer.position().order;
    desk.turn(&star(20));
    desk.done("session.branch.select", &parsed(&format!(r#"{{"confirm": true, "head": {stood}}}"#)));
    desk.done("session.branch.drop", &parsed(&format!(r#"{{"line": {hidden}, "on": true}}"#)));
    let tree = desk.layer.solve_tree(&json::object([])).unwrap();
    let [first, step] = ["lines/0/line", "current/step"].map(|of| at(&tree, of).canonical());
    desk.done("session.branch.name", &parsed(&format!(r#"{{"line": {first}, "name": "the short way"}}"#)));
    // Its steps from the mixed one on are a stretch, once the build has the row that marks one.
    let marked = format!(r#"{{"first": {mixed}, "last": {step}, "line": {first}, "name": "the way in"}}"#);
    let marked = desk.press("recording.stretch.set", &parsed(&marked));
    assert!(
        matches!(marked.status, Status::Committed(_) | Status::Completed(_)) || marked.status.code() == Some(NO_ROW),
        "{:?}",
        marked.status
    );
}

/// A day's further work in the host that has the solve open: every kind of record that the host writes is written again.
pub fn another_day(host: &Host) {
    let far = places(9);
    let rows = [
        ("set.save", format!(r#"{{"kind": "position", "members": [{}], "name": "two"}}"#, far[10])),
        (
            "block.add_current",
            format!(r#"{{"mode": "position", "positions": [{}], "revision": REVISION}}"#, far[11]),
        ),
        (
            "protection.layer.save",
            r#"{"holds": {"groups": ["set/two"], "orbits": [], "pieces": [], "places": []}, "name": "two", "on": true}"#
                .into(),
        ),
        ("macro.save", r#"{"confirm": true, "name": "two", "word": {"recipe": [{"kind": "word", "moves": [5, 9]}]}}"#.into()),
        (
            "macro.socket.set",
            r#"{"macro": {"record": "macro/two", "version": 1}, "sockets": [{"slot": "buffer_a"}]}"#.into(),
        ),
        (
            "macro.variant.create",
            r#"{"macro": {"record": "macro/two", "version": 1}, "transform": "inverse"}"#.into(),
        ),
        ("endgame.configure", r#"{"family": "transfer", "parameters": {"q": [0, 1, 2, 3, 4], "x": 4242}}"#.into()),
        ("reference.set", r#"{"word": {"recipe": []}}"#.into()),
        ("solve.goal.begin", r#"{"done": "", "name": "the third ring"}"#.into()),
        ("solve.plan.set", r#"{"plan": [{"set": "order", "to": [7, 4, 9]}, {"orbit": 7, "set": "note", "to": "last"}]}"#.into()),
        ("target.next.set", format!(r#"{{"destination": {}, "piece": {}}}"#, far[12], far[13])),
        ("operation.phase.edit", r#"{"phase": "Cleanup", "word": {"recipe": [{"kind": "word", "moves": [-9, -5]}]}}"#.into()),
        ("solve.record.note", r#"{"record": {"entry": null, "solve": SOLVE}, "text": "went on"}"#.into()),
        ("work.layout.set", r#"{"layout": {"hand1": "AAAAZGVm"}}"#.into()),
        ("file.box.set", r#"{"document": "docs/book.6nb", "pinned": false, "shelf": "notes"}"#.into()),
        ("session.checkpoint.save", r#"{"name": "day two", "revision": REVISION}"#.into()),
    ];
    let solve = at(&host.reading_with(&parsed(TREE)).unwrap(), "lines/0/line").canonical();
    for (row, args) in rows {
        let revision = at(&host.status().unwrap(), "revision").canonical();
        ended(host, row, &parsed(&args.replace("REVISION", &revision).replace("SOLVE", &solve)));
    }
}

/// A Target with another destination than the home of its piece.
pub fn another_target(host: &Host) {
    let args = format!(r#"{{"destination": {}, "piece": {}}}"#, places(4)[3], places(4)[2]);
    ended(host, "target.current.set", &parsed(&args));
}

fn mark(desk: &Desk, name: &str) -> Value {
    json::object([("name", text(name)), ("revision", desk.layer.revision().to_json())])
}

/// What only the host writes: a recording, a notebook in the box, and one that was taken out of it.
pub fn begun(folder: &Path, docs: &Path) {
    let host = Host::new(&repo().join("assets")).unwrap();
    let paths = [("session", folder), ("menu", &menu())].map(|(name, path)| (name, host::text(path).unwrap()));
    let [session, menu] = paths;
    host.lifecycle("session.new", json::object([session, menu, ("confirm", Value::Bool(true))])).unwrap();
    ended(&host, "recording.start", &parsed(r#"{"name": "take"}"#));
    ended(&host, "twist.apply", &parsed(TWIST));
    ended(&host, "recording.stop", &parsed(r#"{"recording": "take"}"#));
    let granted = at(&host.open_folder(docs).unwrap(), "folder").as_str().unwrap().to_owned();
    let made = ended(&host, "file.document.new", &parsed(r#"{"kind": "notebook"}"#));
    let (file, made) = (text(&format!("{granted}/book.6nb")), at(&made, "document/document").clone());
    let saved = json::object([("destination", file.clone()), ("document", made.clone())]);
    ended(&host, "file.document.save_as", &saved);
    let pinned = [("document", file), ("pinned", Value::Bool(true)), ("shelf", text("trials"))];
    ended(&host, "file.box.set", &json::object(pinned));
    // The same notebook under a second name, which the solver took out of the box again.
    let aside = text(&format!("{granted}/aside.6nb"));
    let saved = json::object([("destination", aside.clone()), ("document", made.clone())]);
    ended(&host, "file.document.save_as", &saved);
    ended(&host, "file.box.set", &json::object([("document", aside), ("shelf", text(""))]));
    ended(&host, "file.document.close", &json::object([("document", made)]));
    host.close().unwrap();
}

/// The records that stand at the end of the solve in `folder`, as its journal has them.
pub fn records(folder: &Path) -> BTreeMap<String, Value> {
    standing(&history(folder))
}

pub fn history(folder: &Path) -> History {
    let history = SessionDisk::read_only(folder).unwrap().inspect().unwrap();
    assert!(history.damaged.is_none(), "{:?}", history.damaged);
    history
}

pub fn standing(history: &History) -> BTreeMap<String, Value> {
    let mut stand = BTreeMap::new();
    for write in history.transactions.iter().flat_map(|t| t.record.iter().chain(&t.records)) {
        match &write.value {
            Some(value) => stand.insert(write.name.clone(), value.payload.clone()),
            None => stand.remove(&write.name),
        };
    }
    stand
}

/// The value of the reading `asked`, which must have one.
#[track_caller]
pub fn read(host: &Host, asked: &str) -> Value {
    let value = host.reading_with(&parsed(asked)).unwrap_or_else(|error| panic!("{asked}: {error}"));
    assert_ne!(value, Value::Null, "{asked} is refused");
    value
}

/// The reading of the lines of the solve, the first page.
pub const TREE: &str = r#"{"read":"solve.tree"}"#;

/// What the solver sees of all of it, in the window's own readings, without what every opening has anew.
pub fn seen(host: &Host) -> BTreeMap<String, Value> {
    let asked = [
        r#"{"read":"checkpoints","limit":50,"after":null}"#,
        r#"{"read":"draft.phases"}"#,
        r#"{"read":"history.page","history":"desk","limit":100,"before":null,"at":null}"#,
        r#"{"read":"history.page","history":"moves","limit":100,"before":null,"at":null}"#,
        r#"{"read":"layout.hand"}"#,
        r#"{"read":"macro.library","limit":200,"after":null,"at":null}"#,
        r#"{"read":"solve.completion","limit":5,"after":null,"at":null}"#,
        r#"{"read":"solve.goals"}"#,
        r#"{"read":"solve.locks"}"#,
        r#"{"read":"solve.plan"}"#,
        r#"{"read":"solve.roles"}"#,
    ];
    // What a macro does is worked out beside the window; the library says so until it is known.
    let library = asked[5];
    let pending = |library: &Value| {
        let mut macros = at(library, "macros").as_array().unwrap().iter();
        macros.any(|entry| at(entry, "pending") == &Value::Bool(true))
    };
    for _ in 0..30_000 {
        if !pending(&read(host, library)) {
            break;
        }
        host.pump().unwrap();
        std::thread::sleep(Duration::from_millis(2));
    }
    let mut seen: BTreeMap<_, _> = asked.map(|asked| (asked.to_owned(), read(host, asked))).into();
    let solve = at(&seen[r#"{"read":"solve.completion","limit":5,"after":null,"at":null}"#], "solve/entry").clone();
    seen.insert(
        "the solve".to_owned(),
        read(host, &format!(r#"{{"read":"solve.record","solve":{}}}"#, solve.canonical())),
    );
    seen.insert(TREE.to_owned(), host.reading_with(&parsed(TREE)).unwrap());
    let layers = at(&seen[r#"{"read":"solve.locks"}"#], "layers").as_array().unwrap();
    let layers: Vec<Value> = layers.iter().map(|layer| at(layer, "layer").clone()).collect();
    for layer in layers.iter().filter(|layer| **layer != Value::Null) {
        let asked = format!(r#"{{"read":"solve.locks","layer":{},"slots":true}}"#, layer.canonical());
        seen.insert(asked.clone(), read(host, &asked));
    }
    let documents = host.documents().unwrap();
    for (name, member) in [("the box", "box"), ("the recordings", "recordings")] {
        seen.insert(name.to_owned(), at(&documents, member).clone());
    }
    seen.into_iter().map(|(asked, value)| (asked, steady(value))).collect()
}

/// `value` without the seconds and the numbers of an opening.
pub fn steady(value: Value) -> Value {
    match value {
        Value::Object(fields) => {
            let stays =
                |name: &str| !["epoch", "reading", "revision", "seconds", "since", "session", "time"].contains(&name);
            let fields = fields.into_iter().filter(|(name, _)| stays(name));
            // Of a hint the step that it names stays; its order counts every action.
            let hint = |name: &str, value: Value| match (name, value.get("target")) {
                ("hint", Some(target)) => target.clone(),
                _ => steady(value),
            };
            Value::Object(fields.map(|(name, value)| (name.clone(), hint(&name, value))).collect())
        }
        Value::Array(list) => Value::Array(list.into_iter().map(steady).collect()),
        other => other,
    }
}

/// All of a solve that no host has open: what the window shows of it, and the records that its journal has.
#[derive(Clone, Debug, PartialEq)]
pub struct Stand {
    pub seen: BTreeMap<String, Value>,
    pub records: BTreeMap<String, Value>,
}

/// What a turn is answered that a closed layer is against.
pub const AGAINST: &str = "a turn against a closed layer";

pub fn against(host: &Host) -> Value {
    let refused = ends(host, "twist.apply", &parsed(TWIST));
    json::object(["code", "message"].map(|key| (key, at(&refused, key).clone())))
}

impl Stand {
    pub fn of(folder: &Path) -> Stand {
        let host = resumed(folder);
        let mut seen = seen(&host);
        seen.insert(AGAINST.to_owned(), against(&host));
        host.close().unwrap();
        Stand { seen, records: records(folder) }
    }

    /// What is not in `after` as it was here, each as one line.
    pub fn lost(&self, after: &Stand) -> Vec<String> {
        [(&self.seen, &after.seen), (&self.records, &after.records)].into_iter().flat_map(|(a, b)| lost(a, b)).collect()
    }
}

/// The first place at which two values differ, and what stands there.
fn apart(a: Option<&Value>, b: Option<&Value>) -> String {
    match (a, b) {
        (Some(Value::Object(a)), Some(Value::Object(b))) => {
            let names: BTreeSet<&String> = a.keys().chain(b.keys()).collect();
            let name = names.into_iter().find(|name| a.get(*name) != b.get(*name)).unwrap();
            format!("{name}/{}", apart(a.get(name), b.get(name)))
        }
        (Some(Value::Array(a)), Some(Value::Array(b))) if a.len() == b.len() => {
            let at = (0..a.len()).find(|at| a[*at] != b[*at]).unwrap();
            format!("{at}/{}", apart(a.get(at), b.get(at)))
        }
        _ => {
            let said = |value: Option<&Value>| value.map_or("nothing".to_owned(), Value::canonical);
            format!("{} became {}", said(a), said(b))
        }
    }
}

/// What of `before` stands otherwise in `after` or not at all, and what is only there, each as one line.
pub fn lost(before: &BTreeMap<String, Value>, after: &BTreeMap<String, Value>) -> Vec<String> {
    let names: BTreeSet<&String> = before.keys().chain(after.keys()).collect();
    let other = names.into_iter().filter(|name| before.get(*name) != after.get(*name));
    other.map(|name| format!("{name}: {}", apart(before.get(name), after.get(name)))).collect()
}

/// Opens the solve in `folder` in a host of its own.
pub fn resumed(folder: &Path) -> Host {
    let host = Host::new(&repo().join("assets")).unwrap();
    let status = host.resume(folder, &menu()).unwrap();
    assert_eq!(status.get("recovery").unwrap_or(&Value::Null), &Value::Null, "{}", status.canonical());
    host
}
