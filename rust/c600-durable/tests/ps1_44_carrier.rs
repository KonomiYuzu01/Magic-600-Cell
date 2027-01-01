//! PS1.44 and FP.37's carrier on the session store (LP4-9 draft): the command layer's recordings and playback states
//! are workspace records in the session's own journal (PS1.16), outside its action order, written through the store's
//! recorder (`JournalStore::recorder`). The tests show what reset, import and the recovery checkpoint do to them on
//! the command layer's path: they belong to the journal they were written in, and nothing there maps a playback's
//! action numbers onto another session's actions. Undo is the move history's (X1, owner decision of 23 November 2026,
//! item 2.7); EV4.15's single order would read the same here, since no layout step is involved.
//!
//! EV4.13 under LG1.3: a source conversion of a recording whose name holds line ends parses, lowers and checks; and
//! a source conversion's module takes the module set's checks and grants exactly as the same source typed by hand.

mod common;
#[path = "../../c600-command/tests/older/mod.rs"]
mod older;

use c600_check::{check, Grant, Policy};
use c600_command::{
    code, Direction, Fate, PlayStatus, Receipt, Recorder, Status, RECORDING_CONVERT_ROW, RECORDING_PLAY_ROW,
    RECORDING_START_ROW, RECORDING_STOP_ROW, RECORD_ROW,
};
use c600_digest::sha256;
use c600_kernel::json::{self, Value};
use c600_module::{admit_program, resolve, Entry, Files, Identity, Manifest, Modules};
use c600_run::provenance::{Author, Profile};
use c600_session::disk::MemDisk;
use c600_session::{journal, JournalStore};
use c600_syntax::{lower, parse};
use common::layer::{completed, record_args, record_draft, Fixture};
use common::{checker, contract, manual, JOURNAL};

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn equip(mut f: Fixture) -> Fixture {
    let recorder = f.layer.store().recorder();
    f.layer.set_recorder(Box::new(recorder)).expect("the recorder reads");
    f
}

fn press(f: &mut Fixture, row: &str, args: Value) -> Receipt {
    f.shell.invoke(&mut f.layer, row, args).expect("prepared")
}

/// Puts the recording of `tape` in the session's recorder, as the builds before OV-6 left theirs.
fn kept(f: Fixture, tape: older::Tape) -> Fixture {
    let recording = tape.stop(&f.layer, |_| None);
    assert_eq!(f.layer.store().recorder().save_recording(&recording), Fate::Durable);
    equip(f)
}

/// A session on `disk` with a recording of the older form, two record writes as `r`, that it played to the end.
fn played(disk: &MemDisk) -> Fixture {
    let mut f = equip(Fixture::create(Box::new(disk.clone())));
    let mut tape = older::Tape::start(&f.layer, "r");
    for (name, letter) in [("w1", 1), ("w2", 2)] {
        let args = record_args(name, &[letter], &manual());
        assert!(completed(&tape.press(&mut f.layer, &mut f.shell, RECORD_ROW, args)));
    }
    let mut f = kept(f, tape);
    let play = press(&mut f, RECORDING_PLAY_ROW, json::object([("recording", text("r"))]));
    assert!(matches!(play.status, Status::Running(_)), "{:?}", play.status);
    f.layer.run_jobs();
    assert_eq!(f.layer.playback("r").expect("a state").status, PlayStatus::Finished);
    f
}

/// The journal's records by their `record` name, in order.
fn kinds(disk: &MemDisk) -> Vec<String> {
    let bytes = disk.durable(JOURNAL).expect("the disk holds a journal");
    let records = journal::scan(&bytes).payloads;
    let named =
        |payload: &Vec<u8>| json::parse(payload).ok().and_then(|r| r.get("record")?.as_str().map(str::to_owned));
    records.iter().map(|payload| named(payload).unwrap_or_default()).collect()
}

/// PS1.44, FP.37, PS1.16 (draft carrier): a recording and every playback-state write are `command_workspace` records
/// of the session's journal, interleaved with its actions and outside their order: the session holds four actions (two
/// recorded writes and two played ones), and the desk's undo target after the playback is the newest played
/// write, never a cursor. The recovery checkpoint, a reopen after a power loss, reads the recording and the state
/// back from the same journal.
#[test]
fn ps1_44_recordings_and_states_are_workspace_records_of_the_session_journal() {
    let disk = MemDisk::new();
    let f = played(&disk);
    let kinds = kinds(&disk);
    let count = |name: &str| kinds.iter().filter(|kind| *kind == name).count();
    assert_eq!(count("command_action"), 4);
    assert!(count("command_workspace") >= 1 + 4, "the recording and the state's writes: {kinds:?}");
    let last_action = kinds.iter().rposition(|kind| kind == "command_action").unwrap();
    assert_eq!(kinds.last().map(String::as_str), Some("command_workspace"), "the finished state follows the actions");
    assert!(last_action < kinds.len() - 1);
    assert_eq!(f.layer.desk_hint(Direction::Undo).map(|hint| hint.target), Some(4), "the newest played write");
    let (recording, state) = (f.layer.recording("r"), f.layer.playback("r").cloned());
    drop(f);
    disk.crash();
    let g = equip(Fixture::open(Box::new(disk.clone())));
    assert_eq!((g.layer.recording("r"), g.layer.playback("r").cloned()), (recording, state));
}

/// Reset, import and checkpoint on the command layer's path (AGENTS.md: reset and import transactional and
/// recoverable). K2 P2 built `session.reset`: unconfirmed it writes nothing, and confirmed it is one more action of the
/// same session, which leaves the recordings and states as they are. A mark and the return to it (K2 gap 25) are two
/// more. The layer builds neither `file.log.import` nor `file.macro.import`: each is refused
/// with `KN5:input.row_not_built` and writes nothing, so the journal, and the recordings and states in it, stay byte
/// for byte. A new session needs a disk
/// with no journal: the old session's disk is refused before anything is written, and a new session on an empty disk
/// holds no recording and no playback state, so no `actions` map of the old session's action numbers can apply to it.
#[test]
fn reset_import_and_checkpoint_leave_the_recorder_as_it_was() {
    let disk = MemDisk::new();
    let mut f = played(&disk);
    let journal = disk.durable(JOURNAL);
    let held = f.layer.store().recorder().load().unwrap();
    let live = (f.layer.recording("r"), f.layer.playback("r").cloned());
    assert!(live.0.is_some() && live.1.is_some());
    let reset = |confirm| {
        let args = [("session", text("s1")), ("confirm", Value::Bool(confirm))];
        json::object(args)
    };
    assert!(f.layer.availability("session.reset").is_ok());
    let receipt = press(&mut f, "session.reset", reset(false));
    assert_eq!(receipt.status.code(), Some(code::CONFIRMATION_REQUIRED));
    assert_eq!(disk.durable(JOURNAL), journal, "an unconfirmed reset wrote nothing");
    let receipt = press(&mut f, "session.reset", reset(true));
    // The two writes left the puzzle at Solved, so the reset is a record of the session and no turn. A turned puzzle
    // goes back to Solved by a commit.
    assert!(matches!(receipt.status, Status::Completed(_)), "{:?}", receipt.status);
    assert_eq!(f.layer.store().recorder().load().unwrap(), held, "a reset at Solved keeps the recordings and states");
    f.commit(&[1]);
    let receipt = press(&mut f, "session.reset", reset(true));
    assert!(matches!(receipt.status, Status::Committed(_)), "{:?}", receipt.status);
    assert_eq!(f.layer.store().recorder().load().unwrap(), held, "a reset of a turned puzzle keeps them too");
    assert_eq!((f.layer.recording("r"), f.layer.playback("r").cloned()), live);
    let revision = f.layer.revision().to_json();
    let receipt = press(&mut f, "session.checkpoint.save", json::object([("name", text("m")), ("revision", revision)]));
    assert!(matches!(receipt.status, Status::Completed(_)), "{:?}", receipt.status);
    f.commit(&[2]);
    let mark = json::object([("record", text("checkpoint/m")), ("version", Value::Int(1))]);
    let args = json::object([("checkpoint", mark), ("confirm", Value::Bool(true))]);
    let receipt = press(&mut f, "session.checkpoint.restore", args);
    assert!(matches!(receipt.status, Status::Committed(_)), "{:?}", receipt.status);
    assert_eq!(f.layer.store().recorder().load().unwrap(), held, "a mark and a return keep them too");
    let journal = disk.durable(JOURNAL);
    let row = "file.log.import";
    assert_eq!(f.layer.availability(row).unwrap_err().code, code::ROW_NOT_BUILT, "{row}");
    if let Ok(receipt) = f.shell.invoke(&mut f.layer, row, json::object([])) {
        assert!(receipt.status.code().is_some(), "{row}: {:?}", receipt.status);
    }
    assert_eq!(disk.durable(JOURNAL), journal, "{row} wrote nothing");
    assert_eq!(f.layer.availability("file.macro.import").unwrap_err().code, code::ROW_NOT_BUILT);
    assert_eq!(f.layer.store().recorder().load().unwrap(), held, "the recorder holds what it held");

    drop(f);
    disk.end_holder();
    let refused = JournalStore::create(Box::new(disk.clone())).err().expect("the old session's disk is refused");
    assert_eq!(refused.code, code::PERSISTENCE_FORMAT);
    assert_eq!(disk.durable(JOURNAL), journal, "nothing written");
    disk.crash();
    let g = equip(Fixture::open(Box::new(disk.clone())));
    assert_eq!((g.layer.recording("r"), g.layer.playback("r").cloned()), live, "a reopen reads them back");

    let fresh = MemDisk::new();
    let mut g = equip(Fixture::create(Box::new(fresh.clone())));
    let empty = g.layer.store().recorder().load().unwrap();
    assert!(empty.recordings.is_empty() && empty.playbacks.is_empty(), "a new session holds no recording or state");
    let play = press(&mut g, RECORDING_PLAY_ROW, json::object([("recording", text("r"))]));
    assert_eq!(play.status.code(), Some(code::NAMED_OBJECT_INVALID));
}

/// EV4.13 under LG1.3: a recording whose name holds CR, LF, `#`, NEL, U+2028 and U+2029 converts to a module that the
/// front end parses with no diagnostic, lowers and checks; its one exported entry is `replay`. A stretch has one line for
/// its name, and a recording of the form before it may have such a one.
#[test]
fn a_source_conversion_parses_whatever_the_recordings_name_holds() {
    let name = "r\r\n# x\u{85}\u{2028}\u{2029}end";
    let mut f = equip(Fixture::create(Box::new(MemDisk::new())));
    assert!(completed(&f.write("word", &[1, 2], &manual())));
    let mut tape = older::Tape::start(&f.layer, name);
    let id = f.preview(record_draft("word"));
    let commit = f.press(id);
    let receipt = tape.send(&mut f.layer, &mut f.shell, commit, None);
    assert!(matches!(receipt.status, Status::Committed(_)), "{:?}", receipt.status);
    let mut f = kept(f, tape);
    let args = json::object([("recording", text(name)), ("target", text("source"))]);
    assert!(completed(&press(&mut f, RECORDING_CONVERT_ROW, args)));
    let record = f.layer.record(&format!("source/recording/{name}")).expect("the source record");
    let source = record.payload.get("source").and_then(|s| s.get("text")).and_then(Value::as_str).unwrap().to_owned();
    let file = parse(source.as_bytes());
    assert!(file.diagnostics.is_empty() && file.holes.is_empty(), "{:#?}\n{source}", file.diagnostics);
    let lowered = lower(&[file]).unwrap_or_else(|error| panic!("{error}\n{source}"));
    check(&lowered.program).unwrap_or_else(|error| panic!("{error}\n{source}"));
    let [module] = &lowered.program.modules[..] else { panic!("one module") };
    let exported: Vec<&str> = module.functions.iter().filter(|f| f.exported).map(|f| f.name.as_str()).collect();
    assert_eq!(exported, ["replay"]);
}

/// The same entry typed by hand: `replay` proposes the word 1 2 for a fresh whole-word preview, in a module of its own.
const TYPED: &str = "edition \"6cs-1\";\nmodule typed requires [];\n\n\
                     export command replay() -> record { base: Text, id: Text } effects [preview] {\n    \
                     let r = propose(word[1, 2], target(\"operation.preview\"));\n    \
                     return record { base = receipt_base(r), id = receipt_id(r) };\n}\n";

/// The module set's check of the source `text`, whose root module is `module`, for its entry `replay` as an own tool
/// under `profile` with no grant and the interim policy: the path a typed draft takes (EV1.11, LG5.6), the closure
/// verified, the entry admitted by `c600-check` (chapter 02's checks, chapter 09's profile grants) and loaded; then
/// its activation under the host's grant and a bind of the entry. The refusal's code, if any.
fn module_set(text: &str, module: &str, profile: Profile) -> Result<(), &'static str> {
    let manifest = Manifest {
        module: module.into(),
        edition: "6cs-1".into(),
        source: sha256(text.as_bytes()),
        dependencies: vec![],
        capabilities: vec![],
        boundary: None,
        principle: None,
        supports: vec![Identity::full()],
    }
    .bytes();
    let files = Files::new().with("src/root.6cs", text.as_bytes());
    let lock = resolve(&manifest, &files).map_err(|r| r.code)?.bytes();
    let modules = Modules::new(Identity::full(), contract(), checker(), Grant::none());
    let entry = Entry {
        module: module.into(),
        function: "replay".into(),
        author: Author::Own,
        profile,
        grant: Grant::none(),
        policy: Policy::interim(),
    };
    let candidate = modules.check(&manifest, &lock, &files, &[entry]).map_err(|r| r.code)?;
    modules.activate_module(module, None, candidate.digest, candidate.reference).map_err(|r| r.code)?;
    modules.bind(module, "replay").map(|_| ()).map_err(|r| r.code)
}

/// CT-EV4-08 (part: source conversion passes the ordinary checks and grants, on the real checker and the module set;
/// not run: what a recording retains and that playback has no rebinding operation, which `c600-command`'s
/// `tests/recording.rs` runs). EV4.13: a source conversion's module goes through what typed source goes through, with
/// no exemption and no grant of its own. It parses, lowers and checks with no diagnostic; under each profile the
/// module set approves or refuses its entry `replay` exactly as the same entry typed by hand, in the solving, tool
/// authoring and research profiles. In tool authoring both are approved, activate and bind, and the checker's
/// separation reads them as preparing previews and reading no state (capability separation, RTE.24).
#[test]
fn ct_ev4_08_a_source_conversion_takes_the_checks_and_grants_of_typed_source() {
    let mut f = equip(Fixture::create(Box::new(MemDisk::new())));
    assert!(completed(&f.write("word", &[1, 2], &manual())));
    assert!(completed(&press(&mut f, RECORDING_START_ROW, json::object([("name", text("r"))]))));
    let id = f.preview(record_draft("word"));
    let commit = f.press(id);
    assert!(matches!(f.shell.send(&mut f.layer, commit).status, Status::Committed(_)));
    assert!(completed(&press(&mut f, RECORDING_STOP_ROW, json::object([("recording", text("r"))]))));
    let args = json::object([("recording", text("r")), ("target", text("source"))]);
    assert!(completed(&press(&mut f, RECORDING_CONVERT_ROW, args)));
    let record = f.layer.record("source/recording/r").expect("the source record");
    let source = record.payload.get("source").and_then(|s| s.get("text")).and_then(Value::as_str).unwrap().to_owned();
    let file = parse(source.as_bytes());
    assert!(file.diagnostics.is_empty() && file.holes.is_empty(), "{:#?}\n{source}", file.diagnostics);
    let lowered = lower(&[file]).unwrap_or_else(|error| panic!("{error}\n{source}"));
    let report = check(&lowered.program).unwrap_or_else(|error| panic!("{error}\n{source}"));
    assert!(report.diagnostics.is_empty(), "{:#?}", report.diagnostics);
    let module = lowered.program.modules[0].name.clone();

    for profile in [Profile::Solving, Profile::ToolAuthoring, Profile::Research] {
        let generated = module_set(&source, &module, profile);
        assert_eq!(generated, module_set(TYPED, "typed", profile), "{}: as typed source", profile.name());
    }
    assert_eq!(module_set(&source, &module, Profile::ToolAuthoring), Ok(()), "approved, activated and bound");
    let entry = |module: &str| Entry {
        module: module.into(),
        function: "replay".into(),
        author: Author::Own,
        profile: Profile::ToolAuthoring,
        grant: Grant::none(),
        policy: Policy::interim(),
    };
    let typed = lower(&[parse(TYPED.as_bytes())]).unwrap_or_else(|error| panic!("{error}"));
    let separation = admit_program(&lowered.program, &entry(&module)).expect("admitted").separation;
    assert!(separation.prepares_previews && !separation.reads_state, "{separation:?}");
    assert_eq!(separation, admit_program(&typed.program, &entry("typed")).expect("admitted").separation);
}
