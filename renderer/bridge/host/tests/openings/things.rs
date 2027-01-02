//! The solver's things in a practice copy, `things` of `session.practice` (wiring round 2, W4): what must never happen.
//!
//! 1. The solve's folder changes by a byte, or anything that is done in the copy is in the solve afterwards.
//! 2. A thing is missing in the copy, or is another one, and the answer does not say so.
//! 3. What the solver leaves out comes, or a request that cannot be read makes a copy.
//! 4. A set that a lock of the copy needs takes a name that a set or a filter of the solve has for something else.
//! 5. A copy whose things are not those of its making is opened.
//!
//! What a record may be, and whose a word is: the layer's `tests/things.rs`.

use super::practice::{back, copy, number, word, written};
use super::*;
use c600_command::things::Kinds;
use c600_command::{saved_set_record, CommandLayer, MacroRevisionRef, Secret, Table};
use c600_session::JournalStore;
use c600_shell_host::filters::{m6h_filter_prepare, m6h_filters};

const ALL: Kinds = Kinds { macros: true, filters: true, keys: true, layouts: true, scripts: true };
const HAND: &str = "AAAAcGFuZWxz";

pub(super) fn taking(folder: &Path, beside: bool, things: Value) -> Value {
    let Value::Object(mut request) = copy(folder, beside) else { unreachable!() };
    let Some(Value::Object(args)) = request.get_mut("args") else { unreachable!() };
    args.insert("things".into(), things);
    Value::Object(request)
}

fn members(pieces: &[u64]) -> Value {
    Value::Array(pieces.iter().map(|&n| number(n)).collect())
}

impl Run {
    /// Sends `row` and waits for its job.
    pub(super) fn finished(&self, row: &str, args: Value) -> Value {
        let sent = self.invoke(row, args);
        let command = at(&sent, "command").clone();
        for _ in 0..60_000 {
            self.ok(unsafe { m6h_receipts(self.0, 0, &mut 0) });
            let answer = self.answer();
            let ended = at(&answer, "receipts").as_array().unwrap().iter().find(|one| at(one, "command") == &command);
            if let Some(ended) = ended {
                assert_eq!(at(ended, "code"), &Value::Null, "{}", ended.canonical());
                return ended.clone();
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
            self.pump();
        }
        panic!("{row} does not end")
    }

    fn apply(&self, filter: &str) {
        let asked = json::object([("text", text(filter))]).canonical();
        self.ok(unsafe { m6h_filter_prepare(self.0, asked.as_ptr(), asked.len()) });
        let prepared = self.answer();
        assert_eq!(at(&prepared, "refused"), &Value::Null, "{}", prepared.canonical());
        let args = [
            ("predicate", at(&prepared, "candidate/predicate").clone()),
            ("revision", at(&prepared, "revision").clone()),
        ];
        self.finished("filter.preview", json::object(args));
        let counted = at(&self.filters(), "previews").as_array().unwrap()[0].clone();
        self.finished("filter.apply", json::object([("preview", at(&counted, "preview").clone())]));
    }

    fn filters(&self) -> Value {
        self.ok(unsafe { m6h_filters(self.0) });
        self.answer()
    }

    fn save_filter(&self, name: &str) {
        let predicate = at(&self.filters(), "applied/filter/predicate").clone();
        self.finished("filter.save", json::object([("name", text(name)), ("predicate", predicate)]));
    }

    fn save_set(&self, name: &str, kind: &str, of: &[u64]) {
        let set = [("name", text(name)), ("kind", text(kind)), ("members", members(of))];
        self.finished("set.save", json::object(set));
    }

    pub(super) fn save_macro(&self, name: &str, letters: &[i64]) {
        let recipe = json::object([("recipe", Value::Array(vec![word(letters)]))]);
        self.invoke(
            "macro.save",
            json::object([("name", text(name)), ("word", recipe), ("confirm", Value::Bool(true))]),
        );
    }

    /// The macros as the window reads them.
    pub(super) fn library(&self) -> Value {
        let asked =
            [("read", text("macro.library")), ("limit", number(200)), ("after", Value::Null), ("at", Value::Null)];
        let asked = json::object(asked).canonical();
        self.ok(unsafe { readings::m6h_solve_read(self.0, asked.as_ptr(), asked.len()) });
        at(&self.answer(), "value/macros").clone()
    }

    fn arrange(&self) {
        self.invoke("work.layout.set", json::object([("layout", json::object([("hand1", text(HAND))]))]));
    }
}

fn revision(name: &str, version: u64) -> Value {
    MacroRevisionRef { record: format!("macro/{name}"), version }.to_json()
}

/// Gives the open solve a macro of two versions with its note and its sockets, two sets, a filter on one of them and the
/// filter applied, a map of the grips, and the arrangement by hand.
fn furnish(run: &Run) {
    run.save_macro("m", &[3, 4]);
    run.save_macro("m", &[3, 4, 5]);
    let tile = json::object([("colour", number(2)), ("lit", number(9))]);
    let metadata = json::object([("note", text("for the last orbit")), ("tile", tile)]);
    run.invoke("macro.metadata.set", json::object([("macro", revision("m", 2)), ("metadata", metadata)]));
    let sockets = Value::Array(vec![json::object([("slot", text("target"))])]);
    run.invoke("macro.socket.set", json::object([("macro", revision("m", 2)), ("sockets", sockets)]));
    let values = r#"{"family": "transfer", "parameters": {"q": [4, 3, 0, 2, 1], "x": 4242}}"#;
    run.invoke("endgame.configure", json::parse(values.as_bytes()).unwrap());
    run.invoke("reference.set", json::object([("word", revision("m", 2))]));
    run.save_set("Mine", "identity", &[1000, 1001]);
    run.save_set("Other", "position", &[7]);
    run.apply("O30 & !set(\"Mine\")");
    run.save_filter("without mine");
    let map = Value::Array(vec![json::object([("cap", number(3)), ("frame", text("f0"))])]);
    let args = [("anchor", number(17)), ("expected_map", text(&c600_command::digest(&Value::Null))), ("map", map)];
    run.invoke("grip.rebind", json::object(args));
    run.arrange();
}

/// The things of the closed solve in `folder`, which stays as it is.
fn things(folder: &Path) -> c600_command::things::Things {
    opened(folder).things(ALL)
}

/// An opening writes its epoch, so a twin of the folder is opened.
fn opened(folder: &Path) -> CommandLayer<JournalStore> {
    let kernel = Arc::new(c600_kernel::Kernel::load(&repo().join("assets")).unwrap());
    let twin = folder.with_file_name(format!("twin of {}", folder.file_name().unwrap().to_str().unwrap()));
    let _ = fs::remove_dir_all(&twin);
    for (place, bytes) in contents(folder) {
        let to = twin.join(place.strip_prefix(folder).unwrap());
        if place.is_dir() {
            fs::create_dir_all(&to).unwrap();
        } else {
            fs::create_dir_all(to.parent().unwrap()).unwrap();
            fs::write(&to, bytes).unwrap();
        }
    }
    let store = JournalStore::open(Box::new(SessionDisk::existing(&twin).unwrap())).unwrap();
    let layer = CommandLayer::open(kernel, Table::h08(), Secret::launch(), store).unwrap();
    assert_eq!(layer.recovery(), None);
    layer
}

/// `came` of an answer: the count of each kind.
fn came(answer: &Value) -> std::collections::BTreeMap<String, i64> {
    let one = |one: &Value| (at(one, "kind").as_str().unwrap().to_owned(), at(one, "count").as_i64().unwrap());
    at(answer, "things/came").as_array().unwrap().iter().map(one).collect()
}

/// `stayed` of an answer: each kind with its count, its names and its reason.
fn stayed(answer: &Value) -> Vec<(String, i64, Value, String)> {
    let word = |one: &Value, name: &str| at(one, name).as_str().unwrap().to_owned();
    let one = |one: &Value| {
        assert!(!word(one, "why").is_empty());
        (word(one, "kind"), at(one, "count").as_i64().unwrap(), at(one, "names").clone(), word(one, "reason"))
    };
    at(answer, "things/stayed").as_array().unwrap().iter().map(one).collect()
}

/// Never 1, 2 and 5: a copy has the things of its solve, by the direct call and over the worker, with and without going there,
/// and a change of them in the copy is none in the solve.
#[test]
fn a_copy_has_the_things_of_its_solve_and_keeps_its_own_to_itself() {
    let tmp = Temp::new("things");
    let run = Run::new();
    let solve = tmp.0.join("solve");
    run.create(&solve);
    furnish(&run);
    let reads = |run: &Run| (run.library(), at(&run.filters(), "saved").clone());
    let same_library = |run: &Run, before: &(Value, Value), what: &str| {
        let now = reads(run);
        assert_eq!(now, *before, "{what}");
    };
    let before = reads(&run);
    let mut bytes = contents(&solve);
    let whole = [
        ("applied_filter", 1),
        ("arrangement", 1),
        ("grip_map", 1),
        ("last_buffer", 1),
        ("macro", 1),
        ("macro_note", 1),
        ("macro_sockets", 1),
        ("reference", 1),
        ("saved_filter", 1),
        ("set", 2),
    ];
    let whole: std::collections::BTreeMap<_, _> = whole.map(|(kind, n)| (kind.to_owned(), n)).into();
    for (way, beside, worker) in [("a", false, false), ("b", false, true), ("c", true, false), ("d", true, true)] {
        let what = format!("beside {beside}, over the worker {worker}");
        let practice = tmp.0.join(way);
        let _worker = worker.then(Beside::on);
        let answer = run.request(copy(&practice, beside));
        assert_eq!((came(&answer), stayed(&answer)), (whole.clone(), vec![]), "{what}");
        assert!(contents(&solve) == bytes, "{what}: the solve's folder changed");
        if !beside {
            same_library(&run, &before, &what);
            // The copy goes its own way with every one of them.
            run.save_macro("m", &[9]);
            run.save_macro("only here", &[8]);
            let replace = [("name", text("Mine")), ("kind", text("identity")), ("members", members(&[5]))];
            let Value::Object(mut replace) = json::object(replace) else { unreachable!() };
            replace.insert("replace".into(), Value::Bool(true));
            run.finished("set.save", Value::Object(replace));
            run.request(back(&run.status()));
            same_library(&run, &before, &what);
            bytes = contents(&solve);
        }
        let (rows, _) = written(&practice);
        assert_eq!(rows[..2], ["session.practice", "session.practice.things"], "{what}");
    }
    run.close();
    let solves = things(&solve);
    assert!(things(&tmp.0.join("c")).same(&solves) && things(&tmp.0.join("d")).same(&solves));
    assert!(!things(&tmp.0.join("a")).same(&solves), "its macro and its set are others now");
    let alone = run.resume(&tmp.0.join("d"));
    assert_eq!(at(&alone, "copy"), &Value::Bool(true));
    same_library(&run, &before, "opened by itself");
    run.close();
}

/// Never 2 and 3: a kind that is left out stays and is told with its count, what belongs to the solve alone is told too, and
/// a request that cannot be read makes nothing.
#[test]
fn the_solver_chooses_what_comes_along() {
    let tmp = Temp::new("things-chosen");
    let run = Run::new();
    let solve = tmp.0.join("solve");
    run.create(&solve);
    furnish(&run);
    let mark = [("name", text("before the fork")), ("revision", at(&run.status(), "revision").clone())];
    run.invoke("session.checkpoint.save", json::object(mark));
    let kinds: [(&str, &[(&str, i64)]); 4] = [
        (
            "macros",
            &[("macro", 1), ("macro_note", 1), ("macro_sockets", 1), ("last_buffer", 1), ("reference", 1)],
        ),
        ("filters", &[("set", 2), ("saved_filter", 1), ("applied_filter", 1)]),
        ("keys", &[("grip_map", 1)]),
        ("layouts", &[("arrangement", 1)]),
    ];
    for (n, (kind, out)) in kinds.iter().enumerate() {
        let practice = tmp.0.join(format!("without-{n}"));
        let answer = run.request(taking(&practice, true, json::object([(*kind, Value::Bool(false))])));
        let all = kinds.iter().flat_map(|(_, of)| of.iter());
        let rest = all.filter(|one| !out.contains(one)).map(|(kind, n)| ((*kind).to_owned(), *n)).collect();
        assert_eq!(came(&answer), rest, "without {kind}");
        let none = || Value::Array(Vec::new());
        let mut told: Vec<_> =
            out.iter().map(|(kind, n)| ((*kind).to_owned(), *n, none(), "left_out".to_owned())).collect();
        let marked = Value::Array(vec![text("before the fork")]);
        told.push(("marked_place".into(), 1, marked, "of_the_solve".into()));
        assert_eq!(stayed(&answer), told, "without {kind}");
    }
    let (all, nothing) =
        (contents(&tmp.0), json::object(["macros", "filters", "keys", "layouts"].map(|k| (k, Value::Bool(false)))));
    for (things, why) in [
        (json::object([("macro", Value::Bool(true))]), "no kind `macro`"),
        (json::object([("macros", number(1))]), "must be true or false"),
        (Value::Bool(true), "must be an object"),
    ] {
        assert_eq!(run.send(taking(&tmp.0.join("refused"), true, things)), M6H_E_SESSION);
        assert!(run.error().contains(why), "{}", run.error());
    }
    assert!(contents(&tmp.0) == all, "a refused request wrote something");
    // Nothing at all is a copy as well, and it has no action for its things.
    let bare = tmp.0.join("bare");
    let answer = run.request(taking(&bare, false, nothing));
    assert_eq!(came(&answer).len(), 0);
    assert_eq!(written(&bare).0, ["session.practice"]);
    // The way back names a fixture, which has no things.
    let Value::Object(mut request) = back(&answer) else { unreachable!() };
    let Some(Value::Object(args)) = request.get_mut("args") else { unreachable!() };
    args.insert("things".into(), json::object([]));
    assert_eq!(run.send(Value::Object(request)), M6H_E_SESSION);
    assert!(run.error().contains("a fixture has none"), "{}", run.error());
    run.request(back(&answer));
    run.close();
}

/// Never 4: the locks of a copy hold what they hold in the solve, whether the sets come along or not, and no name means
/// something else there: neither a set that the lock needs beside the others, nor one made of a block.
#[test]
fn a_lock_takes_no_name_that_means_something_else() {
    let tmp = Temp::new("things-locks");
    let run = Run::new();
    run.create(&tmp.0.join("solve"));
    run.save_set("Mine", "identity", &[1000, 1001]);
    // The names under which a copy keeps the two halves of a block.
    run.save_set("block current places", "position", &[9]);
    run.apply("O30");
    run.save_filter("block current pieces");
    let block = [
        ("positions", members(&[40, 41])),
        ("mode", text("exact")),
        ("revision", at(&run.status(), "revision").clone()),
    ];
    run.invoke("block.add_current", json::object(block));
    let groups = Value::Array(["set/Mine", "block/current"].map(text).into());
    let holds = [("places", members(&[])), ("pieces", members(&[])), ("groups", groups), ("orbits", members(&[]))];
    let args = [("name", text("Ring")), ("holds", json::object(holds)), ("on", Value::Bool(true))];
    run.invoke("protection.layer.save", json::object(args));
    for (place, filters) in [("with", true), ("without", false)] {
        run.request(taking(&tmp.0.join(place), true, json::object([("filters", Value::Bool(filters))])));
    }
    run.close();
    let solve = opened(&tmp.0.join("solve"));
    for (place, filters) in [("with", true), ("without", false)] {
        let copy = opened(&tmp.0.join(place));
        let set = |layer: &CommandLayer<JournalStore>, name: &str| {
            let sets = layer.things(ALL).sets();
            sets.into_iter().find(|set| set.name == name).map(|set| (set.kind, set.members))
        };
        for name in ["Mine", "block current places", "block current pieces"] {
            let (ours, theirs) = (set(&copy, name), set(&solve, name));
            assert!(ours == theirs || !filters && ours.is_none(), "{place}: {name}: {ours:?}");
        }
        assert_eq!(copy.record(&saved_set_record("Mine")).is_some(), true, "{place}: the lock names it");
        assert_eq!(set(&copy, "block current places 2"), Some(("position", vec![40, 41])), "{place}");
        assert_eq!(set(&copy, "block current pieces 2"), Some(("identity", vec![40, 41])), "{place}");
        assert_eq!(copy.saved_filters(), if filters { solve.saved_filters() } else { vec![] }, "{place}");
        let held = |layer: &CommandLayer<JournalStore>| {
            layer.carried_layers().unwrap().iter().map(c600_command::CarriedLayer::read_in).collect::<Vec<_>>()
        };
        assert_eq!(held(&copy), held(&solve), "{place}");
    }
}

/// A copy with things can be saved as a log as every solve can, and the log holds: it is checked, and a solve takes it.
#[test]
fn a_copy_with_things_goes_into_a_log() {
    let tmp = Temp::new("things-log");
    let run = Run::new();
    run.create(&tmp.0.join("solve"));
    furnish(&run);
    run.request(copy(&tmp.0.join("copy"), false));
    run.key();
    run.save_macro("m", &[9]);
    let docs = tmp.0.join("docs");
    fs::create_dir(&docs).unwrap();
    run.open_folder(&docs);
    run.choose_log("docs/copy.c600log");
    let digest = at(&run.status(), "revision/digest").clone();
    run.close();
    run.create(&tmp.0.join("other"));
    run.open_folder(&docs);
    let file = ("file", text("docs/copy.c600log"));
    run.finished("file.log.check", json::object([file.clone()]));
    let sha256 = c600_digest::sha256_hex(&fs::read(docs.join("copy.c600log")).unwrap());
    let checked = json::object([file, ("sha256", text(&sha256))]);
    run.finished("file.log.import", json::object([("checked", checked), ("confirm", Value::Bool(true))]));
    assert_eq!(at(&run.status(), "revision/digest"), &digest);
    run.close();
}
