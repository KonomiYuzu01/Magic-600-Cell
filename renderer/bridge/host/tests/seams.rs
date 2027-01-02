//! What must hold between the packages of the round of the ADR changes (owner, 31 December 2026): one solve that holds
//! everything they add goes through each way out of a solve and back into one, and every record is compared with what
//! stood before. Each package has its own tests; these are the seams. What must never happen:
//!
//! 1. A record is lost in silence: either it is there again, or the answer names it or counts it.
//! 2. An undo or a redo opens or closes a lock, or a closed layer is changed by a way round it.
//! 3. The program chooses a step of the solving.
//! 4. An older file does not open, or an older program takes a newer one for its own.

#[path = "seams/full.rs"]
mod full;
#[path = "../src/bin/c600-k2-fixtures/host.rs"]
mod host;

use std::path::{Path, PathBuf};

use std::collections::{BTreeMap, BTreeSet};

use c600_kernel::json::{self, Value};

use c600_command::layer::{is_of, record_kinds};
use c600_command::solving::draft_ref;
use c600_command::things::PREFIX as ONLY_IN_A_COPY;
use c600_command::{
    draft_args, ActionHint, CommandLayer, Direction, History, MemoryStore, Receipt, Secret, Store, WorkspaceRecord,
};
use c600_session::command_store::SessionDisk;
use c600_tools::workspace;
use full::*;
use host::Host;

/// No difference.
const NOTHING: [String; 0] = [];

/// Sends the same solve through `way` and answers how it stood before, and the folder in which it stands afterwards.
fn through(name: &str, way: impl FnOnce(&Path, &Path) -> PathBuf) -> (Temp, Stand, Stand) {
    let tmp = Temp::new(name);
    let solve = full(&tmp.0);
    let before = Stand::of(&solve);
    let after = Stand::of(&way(&tmp.0, &solve));
    (tmp, before, after)
}

/// The solve of these tests holds every kind of record of the round. A kind that comes later has to be put into it. Only a
/// practice copy says where its things come from, and [`a_practice_copy_and_back`] looks there.
#[test]
fn the_solve_holds_everything() {
    let tmp = Temp::new("everything");
    let solve = full(&tmp.0);
    let stand = records(&solve);
    let here = |kind: &&str| *kind == ONLY_IN_A_COPY || stand.keys().any(|name| is_of(name, kind));
    let without: Vec<_> = record_kinds().filter(|kind| !here(kind)).collect();
    assert_eq!(without, NOT_YET, "the kinds of records that the solve does not hold");
    let host = resumed(&solve);
    // The solve has three lines, each with a word of the solver's, and one of them is hidden.
    let words = stand.keys().filter(|name| name.starts_with("branch/")).count();
    let lines = at(&seen(&host)[TREE], "lines").as_array().unwrap().len();
    assert_eq!((lines, words, dropped(&host).len()), (3, 3, 1));
    // A build that marks stretches has two, and the recording is the one in the solve before. Without them it stands by itself.
    let seen = seen(&host);
    let stretches = at(&seen[TREE], "stretches").as_array().unwrap().len();
    let recordings = seen["the recordings"].as_array().unwrap().len();
    let receipt = host.invoke("recording.stretch.set", &parsed(r#"{"first": 1, "last": 2, "line": 1, "name": "x"}"#));
    let built = at(&receipt.unwrap(), "status/error/code") != &text(NO_ROW);
    assert_eq!((stretches, recordings), if built { (1, 2) } else { (0, 1) });
}

/// Closed and opened again, all of it stands as the host had it that wrote it, and the opening writes nothing that the
/// solver did not do.
#[test]
fn closed_and_opened_again() {
    let tmp = Temp::new("again");
    let solve = full(&tmp.0);
    let host = resumed(&solve);
    another_day(&host);
    let stands = |host: Host| {
        let live = seen(&host);
        host.close().unwrap();
        let first = Stand::of(&solve);
        let mut opened = first.seen.clone();
        let refused = opened.remove("a turn against a closed layer").unwrap();
        assert_eq!(at(&refused, "code"), &text("KN2:protection.piece_would_move"));
        assert_eq!(lost(&live, &opened), NOTHING);
        assert_eq!(first.lost(&Stand::of(&solve)), NOTHING);
    };
    stands(host);
    // And with a Target that goes to another place than the home of its piece, which has no frame yet.
    let host = resumed(&solve);
    another_target(&host);
    stands(host);
}

/// A backup that is brought back is the same solve in every record, and the solve that it was made of stays as it is.
#[test]
fn a_backup_brought_back() {
    let (tmp, before, after) = through("backup", |root, solve| {
        let host = resumed(solve);
        let (kept, back) = (root.join("kept"), root.join("back"));
        std::fs::create_dir(&kept).unwrap();
        let started = host.backup_start(&kept).unwrap();
        let receipt = ended_of(&host, &started);
        assert_eq!(at(&receipt, "code"), &Value::Null, "{}", receipt.canonical());
        host.bring_back(&kept, &back, &menu()).unwrap();
        host.close().unwrap();
        back
    });
    assert_eq!(before.lost(&after), NOTHING);
    assert_eq!(before.lost(&Stand::of(&tmp.0.join("solve"))), NOTHING);
}

/// The open documents of the solve in `folder` with their texts, and the pictures that it keeps for them.
fn opened(folder: &Path) -> (BTreeMap<String, Value>, BTreeMap<PathBuf, Vec<u8>>) {
    let host = resumed(folder);
    let listed = at(&host.documents().unwrap(), "documents").as_array().unwrap().to_vec();
    let ids = listed.iter().map(|one| at(one, "document").as_str().unwrap().to_owned());
    // The solve's own log is written anew with each opening.
    let texts = ids.map(|id| (host.document(&id).unwrap(), id)).filter(|(told, _)| at(told, "kind") != &text("log"));
    let texts = texts.map(|(told, id)| (id, json::object(["kind", "contents"].map(|of| (of, at(&told, of).clone())))));
    let texts = texts.collect();
    host.close().unwrap();
    let pictures = files(&folder.join("saves/pictures"));
    (texts, pictures.into_iter().map(|(at, bytes)| (at.strip_prefix(folder).unwrap().to_owned(), bytes)).collect())
}

/// Never 1: a backup that the program makes and does not bring back. One of a solve that has notebooks open, with pictures
/// that only the solve has, and everything else beside them, comes back through the host that made it with all of it: the
/// texts, the pictures, the notes of the plan, the box and every other record.
#[test]
fn a_backup_with_notebooks_brought_back() {
    let mut texts = Vec::new();
    let (tmp, _, after) = through("notebooks", |root, solve| {
        let host = resumed(solve);
        host.open_folder(&root.join("docs")).unwrap();
        ended(&host, "file.document.open", &parsed(r#"{"file": "docs/book.6nb"}"#));
        for (caption, bytes) in [("a ring", &b"\x89PNG\r\n\x1a\none picture"[..]), ("two", b"\x89PNG\r\n\x1a\nanother")]
        {
            let made = ended(&host, "file.document.new", &parsed(r#"{"kind": "notebook"}"#));
            let id = at(&made, "document/document").clone();
            let seen = marked(&host, &id);
            let request = [
                ("opening", at(&seen, "opening").clone()),
                ("document", id),
                ("number", at(&seen, "document/number").clone()),
                ("name", text("ring.png")),
                ("caption", text(caption)),
                ("after", Value::Null),
            ];
            let came = host.add_picture(&json::object(request), bytes).unwrap();
            assert_eq!(at(&came, "code"), &Value::Null, "{}", came.canonical());
        }
        let (kept, back) = (root.join("kept"), root.join("back"));
        std::fs::create_dir(&kept).unwrap();
        let receipt = ended_of(&host, &host.backup_start(&kept).unwrap());
        assert_eq!(at(&receipt, "code"), &Value::Null, "{}", receipt.canonical());
        host.close().unwrap();
        texts.push(opened(solve));
        let host = Host::new(&repo().join("assets")).unwrap();
        host.bring_back(&kept, &back, &menu()).unwrap();
        drop(host);
        texts.push(opened(&back));
        back
    });
    let [(here, kept), (there, came)] = &texts[..] else { unreachable!() };
    assert_eq!((here.len(), kept.len()), (3, 2), "{here:?}");
    assert_eq!(lost(here, there), NOTHING);
    assert!(kept == came, "the pictures are others");
    // A backup leads to no file outside it: the notebook that was open from one comes back with its text and no file, and the
    // file keeps its place in the box.
    let detached = r#"the box: 0/document/"book.6nb" became null"#;
    assert_eq!(Stand::of(&tmp.0.join("solve")).lost(&after), [detached]);
    let noted =
        |(name, plan): (&String, &Value)| name.starts_with("plan/") && plan.canonical().contains("mind the centre");
    assert!(after.records.iter().any(noted), "the note of the plan");
}

/// The locks as the window shows them: each layer, what it holds, and the slots that it keeps.
fn locks(host: &Host) -> BTreeMap<String, Value> {
    let (mut locks, roles) = (seen(host), read(host, r#"{"read":"solve.roles"}"#));
    locks.retain(|asked, _| asked.contains("solve.locks"));
    locks.extend(["locked", "policy"].map(|name| (name.to_owned(), at(&roles, name).clone())));
    locks
}

/// The arguments of the next step that `history` offers in the direction `how`, or none when it has none.
fn step(host: &Host, history: &str, how: &str) -> Option<Value> {
    let hint = at(&host.status().unwrap(), &format!("{history}/{how}")).clone();
    (hint != Value::Null).then(|| json::object([("confirm", Value::Bool(true)), ("hint", hint)]))
}

/// Takes every step that `history` offers in the direction `how`, until there is none or a closed layer refuses one, and
/// answers how many and the refusal's code. No step changes a lock.
fn walk(host: &Host, history: &str, how: &str) -> (usize, Option<String>) {
    let (before, mut steps) = (locks(host), 0);
    let row = format!("{}.{how}", if history == "desk" { "desk" } else { "session" });
    while let Some(args) = step(host, history, how) {
        let receipt = ends(host, &row, &args);
        assert_eq!(lost(&before, &locks(host)), NOTHING, "{row}, step {steps}");
        if at(&receipt, "code") != &Value::Null {
            return (steps, Some(at(&receipt, "code").as_str().unwrap().to_owned()));
        }
        steps += 1;
        assert!(steps < 100, "{row} has no end");
    }
    (steps, None)
}

/// `value` without the versions of its records, which only go up, also in an undo (KN0.8).
fn unversioned(value: &Value) -> Value {
    match value {
        Value::Object(fields) => {
            let fields = fields.iter().filter(|(name, _)| *name != "version");
            Value::Object(fields.map(|(name, value)| (name.clone(), unversioned(value))).collect())
        }
        Value::Array(list) => Value::Array(list.iter().map(unversioned).collect()),
        other => other.clone(),
    }
}

/// The lines of the solve that the solver has hidden.
fn dropped(host: &Host) -> Vec<i64> {
    let seen = seen(host);
    let lines = at(&seen[TREE], "lines").as_array().unwrap().iter();
    let hidden = lines.filter(|line| at(line, "dropped") == &Value::Bool(true));
    hidden.map(|line| at(line, "line").as_i64().unwrap()).collect()
}

/// Every step of the turns and of the desk taken back and taken again, in one order and in the other. No step opens or
/// closes a lock; a step that would change what a closed layer holds is refused, a turn as well as a change of the block
/// that the layer names; and at the end all of it stands as it stood. Only a hidden line to which the steps led is shown
/// again, since the solver stood on it; once it is hidden again, nothing else is left.
#[test]
fn undone_and_done_again() {
    let tmp = Temp::new("steps");
    let solve = full(&tmp.0);
    let host = resumed(&solve);
    let both = ["mechanical", "desk"];
    assert_eq!(both.map(|history| walk(&host, history, "redo")), [(1, None), (1, None)]);
    let all = |host: &Host| seen(host).iter().map(|(asked, value)| (asked.clone(), unversioned(value))).collect();
    let (top, hidden) = (all(&host), dropped(&host));
    for order in [both, ["desk", "mechanical"]] {
        for history in order {
            let (steps, refused) = walk(&host, history, "undo");
            let closed =
                if history == "desk" { "KN2:input.named_object_invalid" } else { "KN2:protection.piece_would_move" };
            assert_eq!((steps > 0, refused.as_deref()), (true, Some(closed)), "{history}");
        }
        for history in order {
            assert_eq!(walk(&host, history, "redo").1, None, "{history}");
        }
        for line in hidden.iter().filter(|line| !dropped(&host).contains(line)) {
            let args = json::object([("line", Value::Int(*line)), ("on", Value::Bool(true))]);
            ended(&host, "session.branch.drop", &args);
        }
        assert_eq!(lost(&top, &all(&host)), NOTHING);
    }
}

/// What a practice copy does not take along: what tells of the solve, and what has its place only there. It stays in the
/// solve, which nobody touches. The macros come along (wiring round 2, W4), so a tool that the plan names is there.
const NOT_IN_A_COPY: [&str; 10] = [
    "block-reference/",
    "block/",
    "box/",
    "branch/",
    "checkpoint/",
    "draft/recording/",
    "goal/",
    "solve-note/",
    "solving/draft/",
    "stretch/",
];

/// A practice copy closes what the solve closes and names what it names, and the way back leads to a solve in which
/// nothing has changed, whatever was done in the copy.
#[test]
fn a_practice_copy_and_back() {
    let tmp = Temp::new("practice");
    let solve = full(&tmp.0);
    let before = Stand::of(&solve);
    let journal = std::fs::read(solve.join("journal")).unwrap();
    let host = resumed(&solve);
    let (slots, opened) = (kept_slots(&host), std::fs::read(solve.join("journal")).unwrap());
    assert!(opened.starts_with(&journal));

    let (copy, confirm) = (tmp.0.join("copy"), ("confirm", Value::Bool(true)));
    let args = json::object([("session", host::text(&copy).unwrap()), confirm.clone()]);
    let copied = host.lifecycle("session.practice", args).unwrap();
    assert_eq!(kept_slots(&host), slots, "a closed layer holds something else in the copy");
    assert_eq!(&against(&host), &before.seen[AGAINST]);
    let there = seen(&host);
    for asked in [r#"{"read":"draft.phases"}"#, r#"{"read":"solve.plan"}"#, r#"{"read":"solve.roles"}"#] {
        let part = |seen: &BTreeMap<String, Value>| match asked.contains("draft") {
            true => at(&seen[asked], "phases").clone(),
            false => without_missing(&seen[asked]),
        };
        assert_eq!(part(&there), part(&before.seen), "{asked}");
    }
    assert_eq!(at(&there[r#"{"read":"solve.plan"}"#], "next/tool/missing"), &Value::Bool(false));
    // Work in the copy is work in the copy: the same names, other words.
    unlock(&host);
    for (row, args) in [
        ("solve.plan.set", r#"{"plan": [{"set": "order", "to": [9]}]}"#),
        ("solve.goal.begin", r#"{"done": "", "name": "in the copy"}"#),
        ("twist.apply", TWIST),
    ] {
        ended(&host, row, &parsed(args));
    }
    let Value::Object(mut back) = at(&copied, "practice").clone() else { panic!("no way back") };
    back.insert("confirm".to_owned(), Value::Bool(true));
    host.lifecycle("session.practice", Value::Object(back)).unwrap();
    host.close().unwrap();

    assert_eq!(before.lost(&Stand::of(&solve)), NOTHING);
    let (mine, theirs) = (records(&solve), records(&copy));
    let left: Vec<_> = mine.keys().filter(|name| !theirs.contains_key(*name) && !name.starts_with("plan/")).collect();
    let known = |name: &str| NOT_IN_A_COPY.iter().any(|kind| name.starts_with(kind));
    let unknown: Vec<_> = left.iter().filter(|name| !known(name)).collect();
    assert!(unknown.is_empty(), "the copy has no {unknown:?}, and nobody says so");
    for kind in NOT_IN_A_COPY.iter().filter(|kind| !NOT_YET.contains(kind)) {
        assert!(left.iter().any(|name| is_of(name, kind)), "the copy has all of {kind}");
    }
    assert!(theirs.keys().any(|name| is_of(name, ONLY_IN_A_COPY)), "the copy does not say where its things come from");
}

/// The places and slots that each layer keeps, closed or not.
fn kept_slots(host: &Host) -> Vec<Value> {
    let locks = read(host, r#"{"read":"solve.locks"}"#);
    let layers = at(&locks, "layers").as_array().unwrap().iter();
    let slots = layers.map(|layer| match at(layer, "layer") {
        Value::Null => at(layer, "orbit").clone(),
        layer => {
            let asked = format!(r#"{{"read":"solve.locks","layer":{},"slots":true}}"#, layer.canonical());
            at(&read(host, &asked), "slots").clone()
        }
    });
    slots.collect()
}

/// The plan without the one thing that a copy tells otherwise: whether its tools are there.
fn without_missing(value: &Value) -> Value {
    match value {
        Value::Object(fields) => {
            // The number of the turn at which a frame was set is another one in a copy.
            let when = |name: &str| name == "state" && fields.contains_key("stands");
            let fields = fields
                .iter()
                .filter(|(name, _)| !["missing", "plan", "version"].contains(&name.as_str()) && !when(name));
            Value::Object(fields.map(|(name, value)| (name.clone(), without_missing(value))).collect())
        }
        Value::Array(list) => Value::Array(list.iter().map(without_missing).collect()),
        other => other.clone(),
    }
}

/// Opens every lock of the open solve, each by its own row.
fn unlock(host: &Host) {
    let layers = read(host, r#"{"read":"solve.locks"}"#);
    for layer in at(&layers, "layers").as_array().unwrap().iter().filter(|layer| at(layer, "on") == &Value::Bool(true))
    {
        let confirm = ("confirm", Value::Bool(true));
        match (at(layer, "layer"), at(layer, "orbit")) {
            (Value::Null, orbit) => {
                ended(host, "protection.orbit.unlock", &json::object([confirm, ("orbit", orbit.clone())]))
            }
            (layer, _) => {
                let args = [confirm, ("layer", layer.clone()), ("on", Value::Bool(false))];
                ended(host, "protection.layer.switch", &json::object(args))
            }
        };
    }
}

/// Everything but the page of the turns, which gains the steps of the way itself.
fn but_the_turns(seen: BTreeMap<String, Value>) -> BTreeMap<String, Value> {
    seen.into_iter().filter(|(asked, _)| !asked.contains("\"moves\"")).collect()
}

fn reset(host: &Host) -> Result<Value, String> {
    let session = at(&host.status().unwrap(), "session").clone();
    host.lifecycle("session.reset", json::object([("session", session), ("confirm", Value::Bool(true))]))
}

/// A reset goes against closed layers and is refused, and nothing has changed. Once they are open it takes the puzzle home,
/// leaves a whole copy of the solve as it was, and its undo brings all of it back. It opens and closes no lock.
#[test]
fn a_reset_and_its_undo() {
    let tmp = Temp::new("reset");
    let solve = full(&tmp.0);
    let before = Stand::of(&solve);
    let host = resumed(&solve);
    let refused = reset(&host).expect_err("a closed layer stands in the way");
    assert!(refused.contains("The layer the first ring is closed"), "{refused}");
    host.close().unwrap();
    assert_eq!(before.lost(&Stand::of(&solve)), NOTHING, "a reset that is refused");

    let host = resumed(&solve);
    unlock(&host);
    let open = seen(&host);
    let copies = || {
        let names = std::fs::read_dir(&solve).unwrap().map(|entry| entry.unwrap().path());
        names.filter(|path| path.file_name().unwrap().to_string_lossy().starts_with("recovery-")).collect::<Vec<_>>()
    };
    let refused_ones = copies();
    reset(&host).unwrap();
    let home = seen(&host);
    assert_eq!(
        at(&home[r#"{"read":"solve.completion","limit":5,"after":null,"at":null}"#], "facts/left"),
        &Value::Int(0)
    );
    // The next solve has a plan of its own, and of the goals the one that nobody has ended; what the solver keeps is there,
    // and the locks are as they were.
    assert_eq!(at(&home[r#"{"read":"solve.plan"}"#], "order"), &Value::Array(vec![]));
    let goals = at(&home[r#"{"read":"solve.goals"}"#], "goals").as_array().unwrap();
    assert_eq!(goals.iter().map(|goal| at(goal, "to")).collect::<Vec<_>>(), [&Value::Null]);
    let library = r#"{"read":"macro.library","limit":200,"after":null,"at":null}"#;
    assert_eq!(home[library], open[library]);
    let on = |seen: &BTreeMap<String, Value>| {
        let layers = at(&seen[r#"{"read":"solve.locks"}"#], "layers").as_array().unwrap();
        layers.iter().map(|layer| ["layer", "name", "on"].map(|key| at(layer, key).clone())).collect::<Vec<_>>()
    };
    assert_eq!(on(&home), on(&open));

    ended(&host, "session.undo", &step(&host, "mechanical", "undo").unwrap());
    assert_eq!(lost(&but_the_turns(open.clone()), &but_the_turns(seen(&host))), NOTHING);
    host.close().unwrap();
    let copy: Vec<_> = copies().into_iter().filter(|copy| !refused_ones.contains(copy)).collect();
    let [copy] = copy.as_slice() else { panic!("{copy:?}") };
    let host = resumed(copy);
    assert_eq!(lost(&open, &seen(&host)), NOTHING, "the copy that the reset left");
    host.close().unwrap();
}

/// Jumble on, or off again.
fn cross(host: &Host, row: &str) -> Value {
    let revision = at(&host.status().unwrap(), "revision").clone();
    ended(host, row, &json::object([("revision", revision)]))
}

/// Jumble on and off changes no record. The layers stay closed while it is on, also for a turn of its own menu; and off
/// again, or undone, all of it stands as it stood.
#[test]
fn jumble_on_and_off() {
    let tmp = Temp::new("jumble");
    let solve = full(&tmp.0);
    let before = Stand::of(&solve);
    let host = resumed(&solve);
    let (kept, slots) = (locks(&host), kept_slots(&host));
    cross(&host, "jumble.on");
    let same = |host: &Host, when: &str| {
        assert_eq!(lost(&kept, &locks(host)), NOTHING, "{when}");
        assert_eq!(kept_slots(host), slots, "{when}");
    };
    same(&host, "Jumble on");
    host.close().unwrap();
    assert_eq!(lost(&before.records, &records(&solve)), NOTHING, "Jumble on");

    let host = resumed(&solve);
    same(&host, "opened again with Jumble on");
    let digest = |host: &Host| at(&host.status().unwrap(), "revision/digest").clone();
    let stood = digest(&host);
    let revision = at(&host.status().unwrap(), "revision").canonical();
    let letter =
        TWIST.replace("rotation", "letter").replace("{\"cap\"", &format!("{{\"revision\": {revision}, \"cap\""));
    let refused = ends(&host, "jumble.twist.menu", &parsed(&letter));
    assert_eq!(at(&refused, "code"), &text("KN2:protection.piece_would_move"));
    assert_eq!(digest(&host), stood);
    cross(&host, "jumble.off");
    // Behind a step taken back the crossing begins a line of its own. Those that were there stand as they stood.
    let lines = |tree: &Value| {
        let lines = at(tree, "lines").as_array().unwrap().iter();
        Value::Array(lines.filter(|line| at(line, "name") != &Value::Null).cloned().collect())
    };
    let whole = |mut seen: BTreeMap<String, Value>| {
        seen.remove(AGAINST);
        seen.entry(TREE.to_owned()).and_modify(|tree| *tree = lines(tree));
        // The record of a solve names the line that it tells of, and counts what was tried beside it: the turn that was taken
        // back can be taken again no more once a crossing was made, so it is one of these.
        if let Some(Value::Object(solve)) = seen.get_mut("the solve") {
            solve.retain(|name, _| !["line", "tried"].contains(&name.as_str()));
        }
        but_the_turns(seen)
    };
    // What is told otherwise is the way itself: no return leads over it to a mark, and the solve says that it was jumbled.
    let told = |mut seen: BTreeMap<String, Value>| {
        seen.retain(|asked, _| !asked.contains("checkpoints") && asked != "the solve");
        whole(seen)
    };
    assert_eq!(lost(&told(before.seen.clone()), &told(seen(&host))), NOTHING, "Jumble off");
    for crossing in ["off", "on"] {
        ended(&host, "session.undo", &step(&host, "mechanical", "undo").unwrap());
        same(&host, &format!("Jumble {crossing} undone"));
    }
    assert_eq!(lost(&whole(before.seen.clone()), &whole(seen(&host))), NOTHING, "both undone");
    host.close().unwrap();
}

/// Writes the moves of the open solve as the file `name` of its folder of documents, and gives what the export says.
fn export(host: &Host, format: &str, name: &str) -> Value {
    let file = text(&format!("docs/{name}"));
    let args = [("history", text("session")), ("format", text(format)), ("destination", file)];
    let receipt = ended(host, "file.log.export", &json::object(args));
    host.result(at(&receipt, "command").as_str().unwrap()).unwrap()
}

/// What the check says of the file `name`.
fn checked(host: &Host, name: &str) -> Value {
    let receipt = ended(host, "file.log.check", &json::object([("file", text(&format!("docs/{name}")))]));
    host.result(at(&receipt, "command").as_str().unwrap()).unwrap()
}

/// Takes the file over that a check said this of.
fn import(host: &Host, checked: &Value) -> Value {
    let file = json::object(["file", "sha256"].map(|key| (key, at(checked, key).clone())));
    ends(host, "file.log.import", &json::object([("checked", file), ("confirm", Value::Bool(true))]))
}

fn state(host: &Host) -> Value {
    at(&host.status().unwrap(), "revision/digest").clone()
}

/// A new solve in the folder `name`, with the same folder of documents.
fn new_solve(tmp: &Temp, name: &str) -> Host {
    let host = Host::new(&repo().join("assets")).unwrap();
    let folder = host::text(&tmp.0.join(name)).unwrap();
    let args = [("session", folder), ("menu", host::text(&menu()).unwrap()), ("confirm", Value::Bool(true))];
    host.lifecycle("session.new", json::object(args)).unwrap();
    host.open_folder(&tmp.0.join("docs")).unwrap();
    host
}

/// A log of a solve with closed layers says that it has them, and no import takes such a file over without them. With the
/// layers open it goes in: into the solve itself as one step that changes no record and is taken back whole, and into a
/// new solve with the same puzzle.
#[test]
fn a_log_out_and_in_again() {
    let tmp = Temp::new("log");
    let solve = full(&tmp.0);
    let before = Stand::of(&solve);
    let host = resumed(&solve);
    host.open_folder(&tmp.0.join("docs")).unwrap();
    assert!(at(&export(&host, "c600log", "closed.c600log"), "left_out").as_i64().unwrap() > 0);
    let closed = checked(&host, "closed.c600log");
    assert_eq!(at(&closed, "passed"), &Value::Bool(false));
    let why = at(&closed, "problems/0/message").as_str().unwrap();
    assert!(why.contains("closed lock"), "{why}");
    assert_ne!(at(&import(&host, &closed), "code"), &Value::Null, "a file that no check passed");
    unlock(&host);
    host.close().unwrap();
    assert_eq!(before.seen.len(), Stand::of(&solve).seen.len());

    let open = Stand::of(&solve);
    let host = resumed(&solve);
    let (seen_open, stood) = (seen(&host), state(&host));
    host.open_folder(&tmp.0.join("docs")).unwrap();
    export(&host, "c600log", "open.c600log");
    let passed = checked(&host, "open.c600log");
    assert_eq!(at(&passed, "passed"), &Value::Bool(true));
    assert_eq!(at(&import(&host, &passed), "code"), &Value::Null);
    assert_eq!(state(&host), stood);
    ended(&host, "session.undo", &step(&host, "mechanical", "undo").unwrap());
    assert_eq!(lost(&but_the_turns(seen_open), &but_the_turns(seen(&host))), NOTHING, "the import taken back");
    host.close().unwrap();
    assert_eq!(lost(&open.records, &records(&solve)), NOTHING, "an import writes no record");

    let host = new_solve(&tmp, "next");
    assert_eq!(at(&import(&host, &checked(&host, "open.c600log")), "code"), &Value::Null);
    assert_eq!(state(&host), stood);
    host.close().unwrap();
}

/// Of each kind that an import leaves in the file, the check's answer says so.
#[test]
fn an_import_names_what_stays_in_the_file() {
    let tmp = Temp::new("import");
    let solve = full(&tmp.0);
    let host = resumed(&solve);
    unlock(&host);
    host.open_folder(&tmp.0.join("docs")).unwrap();
    export(&host, "c600log", "open.c600log");
    let passed = checked(&host, "open.c600log");
    host.close().unwrap();
    let (mine, said) = (records(&solve), at(&passed, "message").as_str().unwrap());
    let kinds = [("macro/", "macro"), ("set/", "set"), ("block/", "block"), ("plan/", "plan"), ("goal/", "goal")];
    for (kind, word) in kinds {
        assert!(mine.keys().any(|name| name.starts_with(kind)), "{kind}");
        assert!(said.contains(word), "nobody says that the {word} stays in the file: {said}");
    }
    if mine.keys().any(|name| name.starts_with("stretch/")) {
        assert!(said.contains("stretch"), "nobody says that the stretch stays in the file: {said}");
    }
}

/// An import takes the line over on which the solver stood. That others stay in the file, with their turns and the names
/// that the solver gave them, the check says too.
#[test]
fn an_import_names_the_lines_that_stay_in_the_file() {
    let tmp = Temp::new("lines");
    let solve = full(&tmp.0);
    let host = resumed(&solve);
    unlock(&host);
    host.open_folder(&tmp.0.join("docs")).unwrap();
    export(&host, "c600log", "open.c600log");
    let passed = checked(&host, "open.c600log");
    host.close().unwrap();
    let said = at(&passed, "message").as_str().unwrap();
    assert!(said.contains("line"), "nobody says that two more lines stay in the file: {said}");
}

/// A recording is in no log and in no file of 0.4, and the answer of the export counts it among what stays in the solve.
#[test]
fn an_export_counts_a_recording_that_it_leaves_out() {
    let tmp = Temp::new("take");
    std::fs::create_dir(tmp.0.join("docs")).unwrap();
    let host = new_solve(&tmp, "solve");
    let left = |name: &str, format: &str| {
        let said = export(&host, format, name);
        said.get("left_out").and_then(Value::as_i64).unwrap_or(0)
    };
    ended(&host, "twist.apply", &parsed(TWIST));
    let before = (left("a.c600log", "c600log"), left("a.c600.json", "c600"));
    ended(&host, "recording.start", &parsed(r#"{"name": "take"}"#));
    ended(&host, "twist.apply", &parsed(TWIST));
    ended(&host, "recording.stop", &parsed(r#"{"recording": "take"}"#));
    let after = (left("b.c600log", "c600log"), left("b.c600.json", "c600"));
    host.close().unwrap();
    assert_eq!(after, (before.0 + 1, before.1 + 1));
}

/// The form of 0.4 goes out and comes in with the same puzzle, and the program says what it has no place for.
#[test]
fn an_export_for_an_older_reader() {
    let tmp = Temp::new("older");
    let solve = full(&tmp.0);
    let before = Stand::of(&solve);
    let host = resumed(&solve);
    let stood = state(&host);
    host.open_folder(&tmp.0.join("docs")).unwrap();
    let said = export(&host, "c600", "older.c600.json");
    assert!(at(&said, "left_out").as_i64().unwrap() > 0);
    // One layer and one orbit are closed, and the file holds neither.
    assert_eq!(at(&said, "closed_locks"), &Value::Int(2));
    host.close().unwrap();
    assert_eq!(before.lost(&Stand::of(&solve)), NOTHING, "an export changes nothing");
    let host = new_solve(&tmp, "next");
    let passed = checked(&host, "older.c600.json");
    assert_eq!(at(&import(&host, &passed), "code"), &Value::Null);
    assert_eq!(state(&host), stood);
    host.close().unwrap();
}

/// Nothing that stands where a closed layer holds it changes by any way round the lock: by turns that come from a word, a
/// macro or the draft, by a way back of any kind, or by a write into what the layer names. Each is refused, and a way back
/// of many steps stops before the first that would change it. The layer holds alone here: no orbit is locked by itself.
#[test]
fn no_way_round_a_closed_layer() {
    let tmp = Temp::new("round");
    let solve = full(&tmp.0);
    let host = resumed(&solve);
    ended(&host, "protection.orbit.unlock", &parsed(r#"{"confirm": true, "orbit": 12}"#));
    let slots: Vec<usize> =
        kept_slots(&host)[0].as_array().unwrap().iter().map(|slot| slot.as_i64().unwrap() as usize).collect();
    host.close().unwrap();
    let mixed = history(&solve).transactions.iter().find(|t| t.row == "session.checkpoint.save").map(|t| t.order);
    let mut desk = Desk::open(&solve);
    let word = r#"{"confirm": true, "name": "bad", "word": {"recipe": [{"kind": "word", "moves": [12]}]}}"#;
    desk.done("macro.save", &parsed(word));
    desk.done("macro.add", &parsed(r#"{"macro": {"record": "macro/bad", "version": 1}, "phase": "Core"}"#));

    let stands = |desk: &Desk| {
        let labels = desk.layer.snapshot().labels();
        (slots.iter().map(|&slot| labels[slot]).collect::<Vec<_>>(), desk.layer.records().clone())
    };
    let (stood, whole) = (stands(&desk), desk.layer.snapshot().digest().to_owned());
    let holds = |desk: &Desk, what: &str, receipt: &Receipt, codes: &[&str]| {
        let code = receipt.status.code().unwrap_or("none");
        assert!(codes.contains(&code), "{what}: {:?}", receipt.status);
        assert!(stands(desk) == stood, "{what} has changed what the layer holds");
    };
    let moves = ["KN2:protection.piece_would_move"];
    // Turns, whoever wrote them down.
    let bad = parsed(r#"{"draft": {"macro": {"record": "macro/bad", "version": 1}}}"#);
    for draft in [draft_args(&recipe(&[12])), bad, json::object([("draft", draft_ref())])] {
        let receipt = desk.execute(&draft);
        holds(&desk, &draft.canonical(), &receipt, &moves);
    }
    // Ways back.
    let back = r#"{"checkpoint": {"record": "checkpoint/mixed", "version": 1}, "confirm": true}"#;
    let step = at(&desk.layer.solve_tree(&json::object([])).unwrap(), "current/step").canonical();
    let inside = format!(r#"{{"entry": {step}, "move": 1}}"#);
    for (row, args) in [("session.checkpoint.restore", back), ("session.undo.partial", &inside)] {
        let receipt = desk.press(row, &parsed(args));
        holds(&desk, row, &receipt, &moves);
    }
    // A way to another line over the turn that the layer stands in.
    let mixed = mixed.expect("the solve has a mark");
    for (row, args) in [
        ("session.branch.open", format!(r#"{{"at": {mixed}}}"#)),
        ("session.branch.select", format!(r#"{{"confirm": true, "head": {mixed}}}"#)),
    ] {
        let receipt = desk.press(row, &parsed(&args));
        holds(&desk, row, &receipt, &moves);
    }
    // Writes into the set and the block that the layer names, and into the layer.
    let (held, reserved) = (["KN2:input.named_object_invalid"], ["KN5:input.argument_form"]);
    for (row, args, codes) in [
        ("set.save", r#"{"kind": "position", "members": [40], "name": "ring", "replace": true}"#, held),
        ("block.add_home", r#"{"mode": "position", "positions": [41]}"#, held),
        ("block.remove", r#"{"requirement": {"block": "home", "position": 30}}"#, held),
        ("workspace.set", r#"{"payload": {}, "provenance": "mine", "record": "set/ring"}"#, reserved),
        ("workspace.set", r#"{"payload": {}, "provenance": "mine", "record": "lock/1"}"#, reserved),
    ] {
        let receipt = desk.press(row, &parsed(args));
        holds(&desk, row, &receipt, &codes);
    }
    assert_eq!(desk.layer.snapshot().digest(), whole);
    // A way back of four steps: the first does not touch the layer and is taken, the next one would.
    for (target, codes) in [(1, "none"), (1, moves[0])] {
        let hint = desk.layer.undo_hint(Direction::Undo).unwrap().to_json();
        let hint = json::object([("order", at(&hint, "order").clone()), ("target", Value::Int(target))]);
        let receipt = desk.press("session.rollback", &json::object([("confirm", Value::Bool(true)), ("hint", hint)]));
        holds(&desk, "session.rollback", &receipt, &[codes]);
    }
    assert_ne!(desk.layer.snapshot().digest(), whole);
}

/// A scramble of the jumbled puzzle is prepared under closed layers as any word is, and its commit is refused, also one that
/// nobody offered.
#[test]
fn a_jumble_scramble_stops_at_a_closed_layer() {
    let tmp = Temp::new("jumble-scramble");
    let solve = full(&tmp.0);
    let host = resumed(&solve);
    ended(&host, "protection.orbit.unlock", &parsed(r#"{"confirm": true, "orbit": 12}"#));
    cross(&host, "jumble.on");
    let stood = state(&host);
    ended(&host, "jumble.scramble", &parsed(r#"{"length": 1, "seed": 7}"#));
    let shown = ended(&host, "operation.preview", &parsed(r#"{"draft": {"record": "jumble/scramble"}}"#));
    let preview = host.result(at(&shown, "command").as_str().unwrap()).unwrap();
    assert_eq!(at(&preview, "commit_args"), &Value::Null, "a commit is offered");
    let args = [
        ("letters", parsed(r#"{"scramble": "jumble/scramble"}"#)),
        ("orbits", Value::Array(vec![])),
        ("post", at(&preview, "post").clone()),
        ("preview", at(&preview, "id").clone()),
        ("revision", at(&preview, "revision").clone()),
    ];
    let refused = ends(&host, "jumble.word.commit", &json::object(args));
    assert_eq!(at(&refused, "status"), &text("refused"));
    assert_eq!(state(&host), stood);
    host.close().unwrap();
}

/// A copy of the folder `from` with all that is in it.
fn copied(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().map(Result::unwrap) {
        let (from, to) = (entry.path(), to.join(entry.file_name()));
        match entry.file_type().unwrap().is_dir() {
            true => copied(&from, &to),
            false => drop(std::fs::copy(from, to).unwrap()),
        }
    }
}

/// Where a solve stands for the command layer: its turns, every record with its version, its locks, its plan, and the next
/// steps of both histories.
fn stands(layer: &CommandLayer<impl Store>) -> (String, u64, BTreeMap<String, WorkspaceRecord>, Vec<Value>) {
    let steps = [Direction::Undo, Direction::Redo].map(|how| [layer.undo_hint(how), layer.desk_hint(how)]);
    let target = |step: Option<ActionHint>| step.map_or(Value::Null, |step| step.to_json());
    let mut told: Vec<_> = steps.into_iter().flatten().map(target).collect();
    let nothing = json::object([]);
    told.extend([layer.solve_locks(&nothing).unwrap(), steady(layer.solve_plan(&nothing).unwrap())]);
    (layer.snapshot().digest().to_owned(), layer.position().order, layer.records().clone(), told)
}

/// A layer that has just the first `actions` actions of `history`.
fn with_only(history: &History, actions: usize, epochs: Vec<u64>) -> CommandLayer<MemoryStore> {
    let (log, genesis) = (history.transactions[..actions].to_vec(), Some(history.genesis.clone()));
    let store = MemoryStore { log, genesis, epochs, ..MemoryStore::default() };
    CommandLayer::open(kernel(), workspace::table(), Secret::launch(), store).unwrap()
}

/// The program ends while an action is being written, at each action that the solve has: its frame in the journal stands in
/// part, and every other file of the solve is already further on. The solve opens as it was before that action, whole: the
/// turns, every record, every lock with its switch, the plan, and the next steps of both histories. The next action is
/// taken, and both stand at the opening after.
#[test]
fn a_close_in_the_middle_of_a_commit() {
    let tmp = Temp::new("middle");
    let solve = full(&tmp.0);
    let journal = std::fs::read(solve.join("journal")).unwrap();
    let history = history(&solve);
    let frames = c600_session::journal::scan(&journal).payloads;
    let lengths: Vec<_> = frames.iter().map(|payload| 8 + payload.len() + 32).collect();
    assert_eq!(lengths.iter().sum::<usize>(), journal.len());
    let (mut whole, mut stood_at) = (0, BTreeSet::new());
    for (n, length) in lengths.iter().enumerate() {
        // What is there of the frame: one byte, a half, or all but the last byte.
        let part = [1, length / 2, length - 1][n % 3];
        let cut = tmp.0.join(format!("cut-{n}"));
        copied(&solve, &cut);
        std::fs::write(cut.join("journal"), &journal[..whole + part]).unwrap();
        whole += length;
        // A folder whose first frames are missing is no solve yet.
        let Ok(found) = SessionDisk::read_only(&cut).unwrap().inspect() else {
            assert!(n == 0, "frame {n}");
            continue;
        };
        let actions = found.transactions.len();
        let clean = with_only(&history, actions, found.epochs);
        let mut desk = Desk::open(&cut);
        assert!(stands(&desk.layer) == stands(&clean), "before frame {n}");
        stood_at.insert(actions);
        desk.done("set.save", &parsed(r#"{"kind": "position", "members": [40], "name": "after"}"#));
        let next = stands(&desk.layer);
        drop(desk);
        assert!(stands(&Desk::open(&cut).layer) == next, "after frame {n}");
        std::fs::remove_dir_all(&cut).unwrap();
    }
    assert_eq!(stood_at, (0..history.transactions.len()).collect(), "every action was the one that is cut");
}

/// The folder `to` with a solve that an older version of the program wrote, as `c600-session` keeps it: frame by frame,
/// and the objects that they name.
fn older(name: &str, to: &Path) {
    let file = repo().join("rust/c600-session/tests/data/old-journals").join(format!("{name}.json"));
    let kept = json::parse(&std::fs::read(file).unwrap()).unwrap();
    std::fs::create_dir_all(to.join("objects")).unwrap();
    let frames = at(&kept, "frames").as_array().unwrap().iter();
    let journal: Vec<u8> =
        frames.flat_map(|frame| c600_session::journal::frame(frame.canonical().as_bytes())).collect();
    std::fs::write(to.join("journal"), journal).unwrap();
    std::fs::write(to.join("lock"), []).unwrap();
    let solved = kernel().solved();
    let labels: Vec<u8> = solved.labels().iter().flat_map(|label| label.to_le_bytes()).collect();
    std::fs::write(to.join("objects").join(solved.digest()), labels).unwrap();
    for object in at(&kept, "objects").as_array().unwrap() {
        let bytes = object.canonical().into_bytes();
        std::fs::write(to.join("objects").join(c600_digest::sha256_hex(&bytes)), bytes).unwrap();
    }
}

/// Each solve that an older version wrote opens, takes what the round adds, and has all of it at the opening after: what the
/// older version wrote as well as the new.
#[test]
fn an_older_solve_opens_and_takes_the_round() {
    let tmp = Temp::new("old");
    for name in ["a-draft-between-commits", "both-lists-and-a-tool", "an-arrangement-by-hand"] {
        let solve = tmp.0.join(name);
        older(name, &solve);
        let wrote = records(&solve);
        assert!(!wrote.is_empty(), "{name}");
        let host = resumed(&solve);
        for (row, args) in [
            ("solve.plan.set", r#"{"plan": [{"set": "order", "to": [9]}]}"#),
            ("solve.goal.begin", r#"{"done": "", "name": "new"}"#),
            ("protection.position.protect", r#"{"mode": "exact", "position": 100}"#),
        ] {
            ended(&host, row, &parsed(args));
        }
        let live = seen(&host);
        host.close().unwrap();
        let after = records(&solve);
        assert!(
            ["plan/", "goal/", "lock/"].iter().all(|kind| after.keys().any(|name| name.starts_with(kind))),
            "{name}"
        );
        let kept = after.into_iter().filter(|(name, _)| wrote.contains_key(name)).collect();
        assert_eq!(lost(&wrote, &kept), NOTHING, "{name}");
        let host = resumed(&solve);
        assert_eq!(lost(&live, &seen(&host)), NOTHING, "{name}");
        host.close().unwrap();
    }
}

/// A solve with something in its journal that this version does not know was written by a newer one. It is refused, in these
/// words, and no byte of its journal changes.
#[test]
fn a_newer_solve_is_refused() {
    let tmp = Temp::new("newer");
    let solve = full(&tmp.0);
    let journal = std::fs::read(solve.join("journal")).unwrap();
    let Value::Object(mut last) = history(&solve).transactions.last().unwrap().to_json() else { unreachable!() };
    last.insert("kind".to_owned(), text("braid"));
    let record = |kind: &str, more: (&str, Value)| json::object([("record", text(kind)), more]);
    for (n, frame) in [
        record("command_braid", ("strand", Value::Int(1))),
        record("command_action", ("transaction", Value::Object(last))),
    ]
    .iter()
    .enumerate()
    {
        let newer = tmp.0.join(format!("newer-{n}"));
        copied(&solve, &newer);
        let written = [journal.clone(), c600_session::journal::frame(frame.canonical().as_bytes())].concat();
        std::fs::write(newer.join("journal"), &written).unwrap();
        let refused = Host::new(&repo().join("assets")).unwrap().resume(&newer, &menu()).unwrap_err();
        assert!(refused.contains("braid") && refused.contains("a newer version of the program wrote it"), "{refused}");
        assert!(std::fs::read(newer.join("journal")).unwrap() == written, "a refused solve is changed");
    }
}

/// What `row` of the research session answers.
fn researched(host: &Host, row: &str, args: &Value) -> Value {
    let read = host.research_row(row, args).unwrap();
    assert_eq!(at(&read, "state"), &text("current"), "{row}: {}", read.canonical());
    at(&read, "answer/answer").clone()
}

/// The pages of the claims `c1` and `c2`.
fn claims(host: &Host) -> [Value; 2] {
    [r#"{"group": "claim/c1"}"#, r#"{"group": "claim/c2"}"#]
        .map(|args| researched(host, "research.claims", &parsed(args)))
}

const MACHINE: &str = "research/jumbling/restoration/15-lowering-machine/results/certificates/R01.json";
const JAMS: &str = "research/jumbling/restoration/16-six-jams/jams.json";
const TABLE: &str =
    "research/jumbling/restoration/13-tutorial-runner/runs/dev/d2-s7302/component-checkpoint/tables/00021.json";
const MENU: &str = "fixtures/wj-I_a.menu.json";

/// Grants what the exact check of the certificate R01 reads.
fn check_files(host: &Host, tmp: &Temp) {
    let whole = json::parse(&std::fs::read(menu()).unwrap()).unwrap();
    let file = tmp.0.join("menu.json");
    std::fs::write(&file, at(&whole, "menu").canonical()).unwrap();
    for (name, file) in [MACHINE, JAMS, TABLE].map(|name| (name, repo().join(name))).into_iter().chain([(MENU, file)]) {
        assert_eq!(at(&host.research_grant(name, &file).unwrap(), "state"), &text("ready"), "{name}");
    }
}

/// The answer of that check, started from the claim `c2`.
fn check_of_the_claim(host: &Host, tmp: &Temp) -> Value {
    check_files(host, tmp);
    let inputs = json::object([("jams", text(JAMS)), ("menu", text(MENU)), ("table", text(TABLE))]);
    let args = json::object([
        ("certificate", text(MACHINE)),
        ("checker", text("s15.macro")),
        ("digest", text("2430f4cc99ea121a6d3476ec21b66fc401e277d13809ad5e1c979e6e0abe1472")),
        ("group", text("claim/c2")),
        ("inputs", inputs),
        ("level", text("poses")),
        ("puzzle", text("jumbling")),
    ]);
    researched(host, "research.check.run", &args)
}

/// A claim that takes its number and its picture from the solve, and one with an exact check, keep their evidence, whatever
/// becomes of the solve: a step back, a practice copy, a reset, Jumble, another solve in its place. The check is of another
/// state than the solve's, so it never speaks for the first. The solve knows nothing of the claims, which stand in the
/// research folder alone, and all of it is there again after both were closed.
#[test]
fn a_claim_stays_through_the_ways_of_its_solve() {
    // One grey point; its check bytes are the format's own.
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR\x00\x00\x00\x01\x00\x00\x00\x01\x08\x00\x00\x00\x00\x3a\x7e\x9b\x55\
        \x00\x00\x00\x0aIDAT\x78\xda\x63\x68\x00\x00\x00\x82\x00\x81\xda\x45\x08\x3b\x00\x00\x00\x00IEND\xae\x42\x60\x82";
    let tmp = Temp::new("claim");
    let solve = full(&tmp.0);
    let before = Stand::of(&solve);
    let host = resumed(&solve);
    let research = tmp.0.join("research");
    host.research_open(&research).unwrap();
    let (file, digest) = (tmp.0.join("shown.png"), c600_digest::sha256_hex(PNG));
    std::fs::write(&file, PNG).unwrap();
    host.research_grant(&format!("picture/{digest}"), &file).unwrap();
    std::fs::remove_file(&file).unwrap();
    let stood = state(&host);
    let origin = json::object([
        ("from", text("solve")),
        ("jumble", Value::Bool(false)),
        ("picture", text(&digest)),
        ("state", stood.clone()),
        ("step", Value::Int(29)),
        ("taken", Value::Int(1)),
        ("turns", Value::Int(569)),
        ("value", text("569 turns")),
    ]);
    let picture = json::object([("caption", text("the window")), ("digest", text(&digest))]);
    let own = json::object([("pictures", Value::Array(vec![picture])), ("sentence", text("The ring needs 564 turns"))]);
    let made = json::object([("claim", own), ("origin", origin.clone())]);
    researched(&host, "research.claim.make", &made);
    researched(&host, "research.claim.make", &parsed(r#"{"claim": {"sentence": "The machine lowers the table"}}"#));
    let checked = check_of_the_claim(&host, &tmp);
    let check = json::object([
        ("claims", at(&checked, "claim/claims").clone()),
        ("kind", text("run")),
        ("run", at(&checked, "record").clone()),
    ]);
    for id in ["claim/c1", "claim/c2"] {
        let reference = json::object([("record", text(id)), ("version", Value::Int(1))]);
        let edit = json::object([("check", check.clone())]);
        let edit = json::object([("claim", reference), ("edit", edit)]);
        let said = host.research_row("research.claim.edit", &edit).unwrap();
        let taken = at(&said, "status") == &text("completed");
        assert_eq!(taken, id == "claim/c2", "a check is attached to the text it was started for: {}", said.canonical());
    }
    let pages = claims(&host);
    assert_eq!(at(&pages[0], "record/origin"), &origin, "the claim keeps where its number came from");
    assert_eq!(at(&pages[0], "pictures"), &Value::Array(vec![text("there")]));
    assert_eq!(pages.each_ref().map(|page| at(page, "verdict/kind")), [&text("not_checked"), &text("pass")]);

    unlock(&host);
    let step_taken = |how: &str| ended(&host, &format!("session.{how}"), &step(&host, "mechanical", how).unwrap());
    step_taken("undo");
    assert_eq!(claims(&host), pages, "a step back");
    step_taken("redo");
    let args = [("confirm", Value::Bool(true)), ("session", host::text(&tmp.0.join("copy")).unwrap())];
    let copied = host.lifecycle("session.practice", json::object(args)).unwrap();
    assert_eq!(claims(&host), pages, "a practice copy");
    let Value::Object(mut back) = at(&copied, "practice").clone() else { panic!("no way back") };
    back.insert("confirm".to_owned(), Value::Bool(true));
    host.lifecycle("session.practice", Value::Object(back)).unwrap();
    reset(&host).unwrap();
    assert_eq!(claims(&host), pages, "a reset");
    step_taken("undo");
    for row in ["jumble.on", "jumble.off"] {
        cross(&host, row);
        assert_eq!(claims(&host), pages, "{row}");
    }
    host.close().unwrap();
    // The research session ends with the host itself.
    drop(host);

    let solve_records = records(&solve);
    assert!(solve_records.keys().all(|name| !name.starts_with("claim")), "a claim in the solve");
    let kept = |name: &String| !name.starts_with("lock/");
    let own = |records: &BTreeMap<String, Value>| {
        records.clone().into_iter().filter(|(name, _)| kept(name)).collect::<BTreeMap<_, _>>()
    };
    assert_eq!(lost(&own(&before.records), &own(&solve_records)), NOTHING);
    let host = new_solve(&tmp, "other");
    let opened = host.research_reopen(&research).unwrap();
    assert_eq!(at(&opened, "state"), &text("open"), "{}", opened.canonical());
    // A run of an earlier launch is only a record until it is made again: the page says so, and keeps all else.
    let [first, second] = claims(&host);
    assert_eq!(first, pages[0], "both closed, and another solve beside it");
    assert_eq!(at(&second, "record"), at(&pages[1], "record"));
    let line = "The run is only a record of an earlier launch; it has to be reproduced first.";
    assert_eq!(at(&second, "verdict/lines"), &Value::Array(vec![text(line)]));
    check_files(&host, &tmp);
    let again = json::object([("run", at(&checked, "run").clone())]);
    researched(&host, "research.run.reproduce", &again);
    assert_eq!(claims(&host), pages, "the run made again");
    host.close().unwrap();
}

/// What stands chosen in the open solve: the steps that the plan, the roles and the draft name.
fn chosen(host: &Host) -> Vec<String> {
    let [plan, roles, draft] = ["solve.plan", "solve.roles", "draft.phases"]
        .map(|name| read(host, &json::object([("read", text(name))]).canonical()));
    let mut named = Vec::new();
    let mut look = |what: &str, value: &Value, names: &[&str]| {
        let nothing = [Value::Null, Value::Bool(false), Value::Array(vec![])];
        let stands = names.iter().filter(|name| !nothing.contains(at(value, name)));
        named.extend(stands.map(|name| format!("{what} {name}: {}", at(value, name).canonical())));
    };
    look("plan", &plan, &["next", "order", "tomorrow"]);
    for tile in at(&plan, "tiles").as_array().unwrap() {
        look(&format!("O{}", at(tile, "orbit").canonical()), tile, &["aside", "buffers", "note", "tool"]);
    }
    look("roles", &roles, &["buffers/a", "buffers/b", "certified", "next", "orbit", "target"]);
    for phase in at(&draft, "phases").as_array().unwrap() {
        look(at(phase, "phase").as_str().unwrap(), phase, &["letters", "parts"]);
    }
    named
}

/// A mixed solve in which the solver has goals, sets, macros and a closed layer, but has chosen nothing: no order, no Next,
/// no Target, no buffer, no draft. No way through the program chooses any of it, no reading adds an action, and there is
/// nothing to take over.
#[test]
fn nothing_is_chosen() {
    let tmp = Temp::new("chosen");
    let (solve, docs) = (tmp.0.join("solve"), tmp.0.join("docs"));
    std::fs::create_dir(&docs).unwrap();
    begun(&solve, &docs);
    let mut desk = Desk::open(&solve);
    desk.turn(&star(9));
    let far = places(9);
    for (row, args) in [
        (
            "macro.save",
            format!(r#"{{"confirm": true, "name": "ring", "word": {{"recipe": {}}}}}"#, recipe(&star(4)).canonical()),
        ),
        ("set.save", format!(r#"{{"kind": "position", "members": [{}, {}], "name": "ring"}}"#, far[0], far[1])),
        ("solve.goal.begin", r#"{"done": "when it is closed", "name": "the first ring"}"#.to_owned()),
        (
            "protection.layer.save",
            r#"{"holds": {"groups": [], "orbits": [7], "pieces": [], "places": []}, "name": "seven", "on": true}"#
                .to_owned(),
        ),
    ] {
        desk.done(row, &parsed(&args));
    }
    drop(desk);
    let nothing = |host: &Host, way: &str| {
        assert_eq!(chosen(host), NOTHING, "{way}");
        let plan = at(&read(host, r#"{"read":"solve.plan"}"#), "plan").canonical();
        let take = format!(r#"{{"buffers": true, "orbit": 4, "plan": {plan}, "tool": true}}"#);
        assert_eq!(at(&ends(host, "solve.plan.take", &parsed(&take)), "status"), &text("refused"), "{way}");
        assert_eq!(chosen(host), NOTHING, "{way}, and a press on nothing");
    };
    let actions = || history(&solve).transactions.len();
    let stood = actions();

    let host = resumed(&solve);
    assert!(at(&seen(&host)[r#"{"read":"solve.goals"}"#], "goals/0/name") == &text("the first ring"));
    nothing(&host, "opened");
    host.close().unwrap();
    assert_eq!(actions(), stood, "an opening, its readings and a refused press add no action");

    let host = resumed(&solve);
    for how in ["undo", "redo"] {
        while let Some(args) = step(&host, "desk", how) {
            ended(&host, &format!("desk.{how}"), &args);
            nothing(&host, &format!("desk.{how}"));
        }
    }
    let args = [("confirm", Value::Bool(true)), ("session", host::text(&tmp.0.join("copy")).unwrap())];
    let copied = host.lifecycle("session.practice", json::object(args)).unwrap();
    nothing(&host, "a practice copy");
    let Value::Object(mut back) = at(&copied, "practice").clone() else { panic!("no way back") };
    back.insert("confirm".to_owned(), Value::Bool(true));
    host.lifecycle("session.practice", Value::Object(back)).unwrap();
    nothing(&host, "back from the copy");
    unlock(&host);
    reset(&host).unwrap();
    nothing(&host, "a reset");
    ended(&host, "session.undo", &step(&host, "mechanical", "undo").unwrap());
    nothing(&host, "a reset taken back");
    host.open_folder(&docs).unwrap();
    export(&host, "c600log", "chosen.c600log");
    for row in ["jumble.on", "jumble.off"] {
        cross(&host, row);
        nothing(&host, row);
    }
    let kept = tmp.0.join("kept");
    std::fs::create_dir(&kept).unwrap();
    ended_of(&host, &host.backup_start(&kept).unwrap());
    host.bring_back(&kept, &tmp.0.join("back"), &menu()).unwrap();
    nothing(&host, "a backup brought back");
    host.close().unwrap();

    let host = new_solve(&tmp, "next");
    nothing(&host, "a new solve");
    assert_eq!(at(&import(&host, &checked(&host, "chosen.c600log")), "code"), &Value::Null);
    nothing(&host, "a log taken in");
    host.close().unwrap();
}

/// Every file in `folder`, with its bytes.
fn files(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let entries = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());
    let of = |path: PathBuf| match path.is_dir() {
        true => files(&path),
        false => BTreeMap::from([(path.clone(), std::fs::read(path).unwrap())]),
    };
    entries.flat_map(of).collect()
}

/// A byte of an action is damaged, at each action that the solve has in turn. The new solve that the rescue makes stands as
/// the solve stood before that action: the turns, every record with its version, every lock with its switch, the plan, and
/// the next steps of both histories. The answer counts what is lost, and where the locks stand otherwise than at the end it
/// says so. The damaged folder keeps every byte.
///
/// The rescue is on `claude/k2-rescue`. Until the round has it, the host knows no such row, and this test sees only that it
/// says so; from then on it does all of it by itself.
#[test]
fn a_damaged_solve_is_rescued() {
    let tmp = Temp::new("rescue");
    let solve = full(&tmp.0);
    let host = Host::new(&repo().join("assets")).unwrap();
    let rescue = |from: &Path, to: &Path, steps: usize| {
        let [from, to, menu] = [from, to, &menu()].map(|path| host::text(path).unwrap());
        let (confirm, steps) = (Value::Bool(true), Value::Int(steps as i64));
        let args = [("confirm", confirm), ("from", from), ("menu", menu), ("session", to), ("steps", steps)];
        host.lifecycle("session.rescue", json::object(args))
    };
    if let Err(refused) = rescue(&solve, &tmp.0.join("none"), 1) {
        if refused.contains("unknown lifecycle row") {
            println!("no rescue yet: {refused}");
            return;
        }
        assert!(refused.contains("whole"), "a whole solve needs no rescue: {refused}");
    }
    let journal = std::fs::read(solve.join("journal")).unwrap();
    let history = history(&solve);
    let all = history.transactions.len();
    let last = with_only(&history, all, history.epochs.clone());
    let locks = |layer: &CommandLayer<MemoryStore>| layer.solve_locks(&json::object([])).unwrap();
    let (damaged, place) = (tmp.0.join("damaged"), tmp.0.join("rescued"));
    copied(&solve, &damaged);
    let (mut start, mut kept, mut otherwise) = (0, 0, 0);
    for payload in c600_session::journal::scan(&journal).payloads {
        let middle = start + 8 + payload.len() / 2;
        start += 8 + payload.len() + 32;
        if json::parse(&payload).unwrap().get("transaction").is_none() {
            continue;
        }
        kept += 1;
        // Only what made the solve is whole before its first own action.
        if kept <= 2 {
            continue;
        }
        let steps = kept - 1;
        let mut bytes = journal.clone();
        bytes[middle] ^= 1;
        std::fs::write(damaged.join("journal"), bytes).unwrap();
        let before = files(&damaged);
        let answer = rescue(&damaged, &place, steps).unwrap();
        host.close().unwrap();
        assert!(files(&damaged) == before, "the damaged solve is changed at action {kept}");
        let told = at(&answer, "rescued");
        assert_eq!(at(told, "steps"), &Value::Int(steps as i64), "{}", told.canonical());
        assert_eq!(at(told, "lost"), &Value::Int((all - steps) as i64), "{}", told.canonical());
        let clean = with_only(&history, steps, history.epochs.clone());
        assert!(stands(&Desk::open(&place).layer) == stands(&clean), "action {kept}: {}", told.canonical());
        if locks(&clean) != locks(&last) {
            otherwise += 1;
            let says = at(told, "says").as_str().unwrap();
            assert!(says.contains("Changes to the locks"), "action {kept}: {says}");
        }
        std::fs::remove_dir_all(&place).unwrap();
    }
    assert!((kept, otherwise > 0) == (all, true), "{kept} of {all}, {otherwise} with other locks");
}
