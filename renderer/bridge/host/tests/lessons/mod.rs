//! The lessons (W9, `docs/progress/1.0/wiring-2/W9.md`): what must never happen.
//!
//! The starts:
//! 1. A start shows or holds the turns that it came from, in its files or in the copy that is made from it. A start of the
//!    jumbled puzzle holds its word in the journal, since the rules of its states ask how they were reached; no reading
//!    shows it, and no command gives it back.
//! 2. A start of another model opens, or one of another state than its level's, or one in which something was done.
//! 3. A try changes a byte of the solver's own solve.
//! 4. Two runs of the maker differ.

use super::*;
use c600_command::{CommandLayer, FrameChain, FrameStamp, PresentedFrame, Secret, Shell, ShownPreview, Table};
use c600_jumble::twist::Menu;
use c600_jumble::Context as Exact;
use c600_kernel::{Derivation, Kernel, ProtectedSet, Snapshot};
use c600_session::{admission, Fresh, JournalStore};
use c600_shell_host::lessons::start::{self, Begin, Start};
use c600_shell_host::lessons::table::{lessons, Lesson};
use c600_shell_host::readings::m6h_solve_read;
use c600_shell_host::turns::Puzzle;
use std::process::Command;
use std::sync::OnceLock;

fn kernel() -> &'static Arc<Kernel> {
    static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    KERNEL.get_or_init(|| Arc::new(Kernel::load(&repo().join("assets")).unwrap()))
}

fn exact() -> &'static Arc<Exact> {
    static EXACT: OnceLock<Arc<Exact>> = OnceLock::new();
    EXACT.get_or_init(|| Arc::new(Exact::load(&repo().join("assets")).unwrap()))
}

fn menu_file() -> PathBuf {
    repo().join("research/jumbling/fixtures/wj-I_a.json")
}

fn pinned() -> Menu {
    let file = json::parse(&fs::read(menu_file()).unwrap()).unwrap();
    Menu::from_record(exact(), at(&file, "menu")).unwrap()
}

fn opened(record: &Path) -> Result<Start, String> {
    start::read(kernel(), exact(), &pinned(), record)
}

/// Commits the word of the jumbled start whose record is at `path`, as the program does where it makes a session.
fn commit_the_word(shell: &mut Shell, layer: &mut CommandLayer<JournalStore>, path: &Path) {
    let Begin::Word(start) = start::read(kernel(), exact(), &pinned(), path).unwrap().begin else { panic!("a word") };
    let Value::Object(mut args) = start.committed[0].clone() else { panic!("arguments") };
    let draft = json::object([("draft", json::object([("letters", args["letters"].clone())]))]);
    shell.invoke(layer, "operation.preview", draft).unwrap();
    layer.run_jobs();
    let shown = ShownPreview::of(layer.pending_preview().unwrap());
    let id = shown.id;
    let stamp = FrameStamp { device_epoch: 0, surface: 0, surface_generation: 0, sequence: id };
    shell.present(layer, id, &PresentedFrame { preview: Some(shown), stamp, chain: FrameChain::BuiltIn }).unwrap();
    args.insert("preview".to_owned(), Value::Int(id as i64));
    args.insert("revision".to_owned(), layer.revision().to_json());
    let receipt = shell.invoke(layer, "jumble.word.commit", Value::Object(args)).unwrap();
    assert_eq!(layer.revision().digest, start.digest, "{receipt:?}");
}

/// The state at which the copy of `level` begins, which is none of the jumbled puzzle.
fn state_of(starts: &Path, level: &str) -> Snapshot {
    match opened(&record(starts, level)).unwrap().begin {
        Begin::State(state) => state,
        Begin::Word(_) => panic!("{level} begins behind a word"),
    }
}

fn jumbled(lesson: &Lesson) -> bool {
    lesson.puzzle == Puzzle::JumbleOn
}

/// Runs the maker into the new folder `out`.
fn made(out: &Path) -> PathBuf {
    let assets = repo().join("assets");
    let maker = Command::new(env!("CARGO_BIN_EXE_c600-k2-lessons"))
        .args([Path::new("--assets"), &assets, Path::new("--menu"), &menu_file(), Path::new("--out"), out])
        .output()
        .unwrap();
    assert!(maker.status.success(), "{}", String::from_utf8_lossy(&maker.stderr));
    out.to_owned()
}

/// The record of the start of `level` among the made ones in `starts`.
fn record(starts: &Path, level: &str) -> PathBuf {
    starts.join(&lessons().level(level).unwrap().start).join(fixture::RECORD)
}

fn practice(folder: &Path, record: &Path) -> Value {
    json::object([("session", path(folder)), ("fixture", path(record)), ("confirm", Value::Bool(true))])
}

fn reading(run: &Run, asked: Value) -> Value {
    let asked = asked.canonical();
    run.ok(unsafe { m6h_solve_read(run.0, asked.as_ptr(), asked.len()) });
    at(&run.answer(), "value").clone()
}

fn library() -> Value {
    let (none, limit) = (Value::Null, Value::Int(50));
    json::object([("read", text("macro.library")), ("limit", limit), ("after", none.clone()), ("at", none)])
}

/// Every file under `folder` by its path there, with its bytes.
fn files(folder: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let (mut open, mut found) = (vec![folder.to_owned()], Vec::new());
    while let Some(dir) = open.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_dir() {
                open.push(entry.path());
            } else {
                let name = entry.path().strip_prefix(folder).unwrap().to_owned();
                found.push((name, common::bytes_beside_an_open_solve(&entry.path())));
            }
        }
    }
    found.sort();
    found
}

fn turned(state: &Snapshot, letters: &[i64]) -> Snapshot {
    let word = kernel().word(letters).unwrap();
    match kernel().derive(state, &word, &ProtectedSet::none()).unwrap() {
        Derivation::Derived(made) => made.state,
        refused => panic!("{refused:?}"),
    }
}

/// Never 1 and 4: two runs make the same bytes, and a start is its state and nothing else.
#[test]
fn the_starts_are_made_again_byte_for_byte_and_hold_a_state_alone() {
    let tmp = Temp::new("starts");
    let (one, two) = (made(&tmp.0.join("one")), made(&tmp.0.join("two")));
    assert_eq!(files(&one), files(&two));
    let folders = fs::read_dir(&one).unwrap().count();
    assert_eq!((folders, lessons().starts().count(), lessons().lessons.len()), (18, 18, 21));
    let solved = kernel().solved().digest().to_owned();
    for lesson in lessons().starts() {
        let held = json::parse(&fs::read(record(&one, &lesson.level)).unwrap()).unwrap();
        let fields: Vec<_> = held.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(fields, ["digest", "format", "level", "model", "name", "session"]);
        let disk = c600_session::command_store::SessionDisk::read_only(&one.join(&lesson.start).join("session"));
        let history = disk.unwrap().inspect().unwrap();
        // `build_shell.py` holds a start to these files.
        let begins = if jumbled(lesson) { &solved } else { &lesson.digest };
        let state = format!("session/objects/{begins}");
        let held: Vec<_> = files(&one.join(&lesson.start)).into_iter().map(|(name, _)| name).collect();
        assert_eq!(held, ["fixture.json", "session/journal", "session/lock", &state].map(PathBuf::from));
        let rows: Vec<_> = history.transactions.iter().map(|action| &*action.row).collect();
        let wanted: &[&str] = if jumbled(lesson) { &["jumble.on", "jumble.word.commit"] } else { &[] };
        assert_eq!((rows.as_slice(), history.genesis.orbits.len()), (wanted, 0), "{}", lesson.level);
        assert_eq!(&history.genesis.digest, begins);
        let start = opened(&record(&one, &lesson.level)).unwrap();
        let digest = match &start.begin {
            Begin::State(state) => state.digest(),
            Begin::Word(word) => &word.digest,
        };
        assert_eq!((start.lesson.level.as_str(), digest), (lesson.level.as_str(), &*lesson.digest));
    }
}

/// Never 1 and 3, by the direct call and over the worker: the copy of each level begins at its state with an empty
/// history and an empty Library, nothing goes back past it, and the solve stays as it is.
#[test]
fn a_try_begins_at_its_state_with_nothing_before_it_and_leaves_the_solve_alone() {
    let tmp = Temp::new("try");
    let starts = made(&tmp.0.join("starts"));
    let solve = tmp.0.join("solve");
    let run = Run::new();
    run.create(&solve);
    run.key();
    let (before, kept, shipped) = (run.status(), files(&solve), files(&starts));
    for lesson in lessons().starts() {
        let folder = tmp.0.join(&lesson.start);
        let copy = run.row("session.practice", practice(&folder, &record(&starts, &lesson.level)));
        let digest = text(&lesson.digest);
        assert_eq!((at(&copy, "revision/digest"), at(&copy, "practice/fixture")), (&digest, &digest));
        if jumbled(lesson) {
            // The product's scramble up to its 300th turn, and the nine of a correction of the Library.
            let turns = if lesson.level == "LJ5" { 9 } else { 300 };
            the_word_is_nowhere_to_read(&run, &folder, &copy, turns);
        } else {
            assert_eq!(at(&copy, "mechanical/cursor"), &Value::Int(0), "{}", lesson.level);
        }
        assert_eq!(at(&copy, "protection"), &Value::Array(vec![]));
        assert_eq!(at(&reading(&run, library()), "macros"), &Value::Array(vec![]));
        let undo = request("session.undo", json::object([("confirm", Value::Bool(true))]));
        assert_eq!(run.send(undo), M6H_E_SESSION);
        assert!(run.error().contains("the practice starts here"), "{}", run.error());
        run.key();
        let Value::Object(mut leave) = at(&copy, "practice").clone() else { panic!("no way back") };
        leave.insert("confirm".into(), Value::Bool(true));
        same(&before, &run.row("session.practice", Value::Object(leave)));
        // The return opens the solve again, which its journal says and nothing else of it.
        let now = files(&solve);
        assert_eq!(now.len(), kept.len());
        for ((name, was), (_, is)) in kept.iter().zip(&now) {
            assert!(is == was || (name == Path::new("journal") && is.starts_with(was)), "{name:?}");
        }
    }
    run.close();
    same(&before, &run.resume(&solve));
    run.close();
    assert!(files(&starts) == shipped, "a try changes a start of the build");
}

/// Never 1 in the copy of a jumbled level: its history says how many turns its one word has, and no reading, no list of the
/// solves and no file but the journal has one of them. No action of the history makes a macro of the word, copies it or
/// previews it again.
fn the_word_is_nowhere_to_read(run: &Run, folder: &Path, copy: &Value, turns: i64) {
    let asked = |fields: &[(&str, Value)]| {
        let fields = fields.iter().map(|(name, value)| ((*name).to_owned(), value.clone()));
        reading(run, Value::Object(fields.collect()))
    };
    let page = |history: &str| {
        let (read, none) = (text("history.page"), Value::Null);
        asked(&[
            ("read", read),
            ("history", text(history)),
            ("limit", Value::Int(50)),
            ("before", none.clone()),
            ("at", none),
        ])
    };
    let (moves, desk) = (page("moves"), page("desk"));
    let rows = at(&moves, "entries").as_array().unwrap();
    let word = rows.iter().find(|row| at(row, "row") == &text("jumble.word.commit")).expect("the word's row");
    assert_eq!(at(word, "letters"), &Value::Int(turns), "{}", word.canonical());
    let entry = at(word, "entry").clone();
    assert_eq!(entry, Value::Int(3));

    // What every turn of the word has in it.
    let set = &pinned().identity;
    let says = |what: &str, text: &str| {
        let told = [&**set, "rotation", "letter\"", "records"].iter().any(|word| text.contains(word));
        assert!(!told, "{what}: {text}");
    };
    says("the history", &moves.canonical());
    says("the desk", &desk.canonical());
    says("the status", &copy.canonical());
    says("the library", &reading(run, library()).canonical());
    for (name, bytes) in files(folder) {
        let plain = bytes.windows(8).any(|part| part == b"LX9B1|M|");
        assert_eq!(plain, name == Path::new("journal"), "{name:?}");
    }
    // What can be done with an entry's turns: each action says that there are none to have.
    for action in ["copy", "preview", "save"] {
        assert!(at(word, &format!("actions/{action}")).get("unavailable").is_some(), "{action}: {}", word.canonical());
        let request = json::object([
            ("read", text("history.action")),
            ("history", text("moves")),
            ("at", at(&moves, "reading").clone()),
            ("entry", entry.clone()),
            ("action", text(action)),
        ]);
        let asked = request.canonical();
        run.ok(unsafe { m6h_solve_read(run.0, asked.as_ptr(), asked.len()) });
        let told = run.answer();
        says(action, &told.canonical());
        let given = at(&told, "value");
        assert!(given == &Value::Null || given.get("unavailable").is_some(), "{action}: {}", told.canonical());
    }
}

/// Never 2. Each start is made by the maker and changed in one thing; none makes a copy, and the solve stays open.
#[test]
fn what_is_not_the_start_of_a_level_opens_no_copy() {
    let tmp = Temp::new("foreign");
    let starts = made(&tmp.0.join("starts"));
    let run = Run::new();
    let before = run.create(&tmp.0.join("solve"));
    let refused = |name: &str, record: &Path, why: &str| {
        let folder = tmp.0.join("copy");
        assert_eq!(run.send(request("session.practice", practice(&folder, record))), M6H_E_SESSION, "{name}");
        assert!(run.error().contains(why), "{name}: {}", run.error());
        assert!(!folder.exists(), "{name}");
        same(&before, &run.status());
    };
    // A start of LV1 in a folder of its own, for a change.
    let fresh = |name: &str, state: &Snapshot| {
        let out = tmp.0.join(name);
        start::write(kernel(), lessons().level("LV1").unwrap(), state, &out).unwrap();
        out
    };
    let own = state_of(&starts, "LV1");
    let edit = |file: &Path, change: &dyn Fn(&mut std::collections::BTreeMap<String, Value>)| {
        let Value::Object(mut fields) = json::parse(&fs::read(file).unwrap()).unwrap() else { panic!() };
        change(&mut fields);
        fs::write(file, Value::Object(fields).canonical()).unwrap();
    };

    let other = "0".repeat(64);
    let of_model = |fields: &mut std::collections::BTreeMap<String, Value>, key: &str, value: &str| {
        let Some(Value::Object(model)) = fields.get_mut("model") else { panic!() };
        model.insert(key.into(), text(value));
    };
    let mismatch = "KN1:input.identity_mismatch";
    for (name, key, value) in [("model", "model_id", other.as_str()), ("puzzle", "puzzle", "jumbling")] {
        let out = fresh(name, &own);
        edit(&out.join("fixture.json"), &|fields| of_model(fields, key, value));
        refused(name, &out.join("fixture.json"), mismatch);
    }
    // The record names this model, and the session is of another one.
    let out = fresh("session-model", &own);
    let journal = out.join("session/journal");
    let (bytes, id) = (fs::read(&journal).unwrap(), kernel().identity().model_id);
    let from = bytes.windows(id.len()).position(|part| part == id.as_bytes()).expect("the journal names its model");
    let changed = [&bytes[..from], other.as_bytes(), &bytes[from + id.len()..]].concat();
    fs::write(&journal, changed).unwrap();
    refused("session-model", &out.join("fixture.json"), "the journal is damaged");

    // Another state, which the record owns to, and one that it hides.
    let away = turned(&own, &[5]);
    refused("state", &fresh("state", &away).join("fixture.json"), "not the start of LV1");
    let out = fresh("hidden", &away);
    edit(&out.join("fixture.json"), &|fields| drop(fields.insert("digest".into(), text(own.digest()))));
    refused("hidden", &out.join("fixture.json"), "not the start state of LV1");
    // The start of another level by this one's name, and a level that is none.
    let out = fresh("level", &state_of(&starts, "LV2"));
    edit(&out.join("fixture.json"), &|fields| drop(fields.insert("digest".into(), text(own.digest()))));
    refused("level", &out.join("fixture.json"), "not the start state of LV1");
    let out = fresh("none", &own);
    edit(&out.join("fixture.json"), &|fields| drop(fields.insert("level".into(), text("LV99"))));
    refused("none", &out.join("fixture.json"), "belongs to no level");
    // A record that says more, such as turns.
    let out = fresh("more", &own);
    edit(&out.join("fixture.json"), &|fields| drop(fields.insert("committed".into(), Value::Array(vec![]))));
    refused("more", &out.join("fixture.json"), "not the start of LV1");

    // The right state at the end of a session that has turns in it, and the right state with a lock.
    for (name, protected) in [("turns", false), ("lock", true)] {
        let out = fresh(name, &own);
        fs::remove_dir_all(out.join("session")).unwrap();
        let session = Fresh::start(&out.join("session"), admission::SOLVE).unwrap();
        let store = JournalStore::fresh(&session).unwrap();
        let locks = if protected { kernel().protected_set(&[12]).unwrap() } else { ProtectedSet::none() };
        let secret = Secret::fixed([0; 32]);
        let mut layer =
            CommandLayer::new(kernel().clone(), Table::h08(), secret.clone(), store, name, own.clone(), locks);
        if !protected {
            let mut shell = Shell::new(secret, "lesson");
            shell.invoke(&mut layer, "orbit.switch", json::object([("orbit", Value::Int(3))])).unwrap();
        }
        drop(layer);
        session.publish(|| Ok(())).unwrap();
        refused(name, &out.join("fixture.json"), "holds more than its state");
    }
    // A journal that is cut, and a state that is not the one that its name says.
    let object = format!("session/objects/{}", own.digest());
    for (name, file, why) in [("cut", "session/journal", "KN4:"), ("damaged", object.as_str(), "")] {
        let out = fresh(name, &own);
        let mut bytes = fs::read(out.join(file)).unwrap();
        if name == "cut" {
            bytes.truncate(bytes.len() / 2);
        } else {
            bytes.swap(0, 4);
        }
        fs::write(out.join(file), bytes).unwrap();
        refused(name, &out.join("fixture.json"), why);
    }

    // The start of a jumbled level: another word, its own with more before it, and one without its word, which is the solved
    // state. Nor does it open as a start of 600-cell-Full's model.
    let level = lessons().level("LJ1").unwrap();
    let walk = [(91, 3), (4, 17)];
    let end = {
        let menu = Arc::new(pinned());
        let mut state = c600_jumble::state::State::new(Some(Arc::clone(&menu)));
        for (cap, item) in walk {
            state.apply(exact(), &menu.item_at(exact(), cap as usize, item as usize).unwrap(), None, &[]).unwrap();
        }
        state.digest(exact())
    };
    let out = tmp.0.join("word");
    start::write_word(kernel(), (exact(), pinned()), level, (&walk, &end), &out).unwrap();
    refused("word", &out.join("fixture.json"), "not the start of LJ1");
    edit(&out.join("fixture.json"), &|fields| drop(fields.insert("digest".into(), text(&level.digest))));
    refused("word", &out.join("fixture.json"), "not the start state of LJ1");
    let copied = |name: &str| {
        let out = tmp.0.join(name);
        for (file, bytes) in files(&starts.join(&level.start)) {
            fs::create_dir_all(out.join(&file).parent().unwrap()).unwrap();
            fs::write(out.join(file), bytes).unwrap();
        }
        out
    };
    let out = copied("full");
    edit(&out.join("fixture.json"), &|fields| of_model(fields, "puzzle", "full"));
    refused("full", &out.join("fixture.json"), mismatch);
    for name in ["bare", "longer"] {
        let out = copied(name);
        fs::remove_dir_all(out.join("session")).unwrap();
        let session = Fresh::start(&out.join("session"), admission::SOLVE).unwrap();
        let store = JournalStore::fresh(&session).unwrap();
        let secret = Secret::fixed([0; 32]);
        let (solved, none) = (kernel().solved(), ProtectedSet::none());
        let mut layer = CommandLayer::new(kernel().clone(), Table::h08(), secret.clone(), store, name, solved, none);
        layer.pin_menu(exact().clone(), pinned()).unwrap();
        let mut shell = Shell::new(secret, "lesson");
        let turned: &[&str] = if name == "bare" { &["jumble.on"] } else { &["jumble.on", "jumble.off", "jumble.on"] };
        for row in turned {
            let args = json::object([("revision", layer.revision().to_json())]);
            shell.invoke(&mut layer, row, args).unwrap();
        }
        if name == "longer" {
            commit_the_word(&mut shell, &mut layer, &starts.join(&level.start).join("fixture.json"));
        }
        drop(layer);
        session.publish(|| Ok(())).unwrap();
        refused(name, &out.join("fixture.json"), "holds more than its state");
    }

    // The unchanged one opens.
    run.row("session.practice", practice(&tmp.0.join("copy"), &record(&starts, "LV1")));
    run.close();
}
