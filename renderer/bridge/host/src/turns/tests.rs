//! K2 P1: the reconciliation's steps for what the C interface cannot start until the services package (P3) installs its
//! rows: a step of the layout history, and the commands a playback dispatches. The services are the tests' own.

use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use c600_command::filter::{CountPair, FilterComposition, FilterKind, FILTER_APPLY_ROW, FILTER_PREVIEW_ROW};
use c600_command::{
    Direction, Error, JobOutput, MemoryRecorder, Overlay, Provenance, RecordValue, Status, LAYOUT_REDO_ROW,
    LAYOUT_UNDO_ROW, RECORDING_PLAY_ROW,
};
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;

use super::{menu_letter, Puzzle, Turns};
use crate::filters::Applied;
use crate::results::{Outcome, Source, Step};

#[path = "../../../tests/older/mod.rs"]
mod older;

/// A provenance reader that accepts every block.
struct Reader;

impl Provenance for Reader {
    fn check(&self, _block: &[u8]) -> Result<(), Error> {
        Ok(())
    }

    fn admit(&self, _block: &[u8]) -> Result<(), Error> {
        Ok(())
    }
}

fn text(text: &str) -> Value {
    Value::String(text.to_owned())
}

/// A followed session with Jumble off in a fresh folder beside the test program (never %TEMP%).
fn open(name: &str) -> (Turns, PathBuf) {
    open_as(name, Puzzle::JumbleOff)
}

fn open_as(name: &str, puzzle: Puzzle) -> (Turns, PathBuf) {
    let checkout = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let (assets, menu) = (checkout.join("assets"), checkout.join("research/jumbling/fixtures/wj-I_a.json"));
    let program = std::env::current_exe().expect("the test program");
    let folder = program.with_file_name(format!("p1-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let kernel = Arc::new(Kernel::load(&assets).expect("the model"));
    let mut turns = Turns::open(kernel, &assets, &folder, &menu, puzzle).expect("the session opens");
    turns.follow();
    (turns, folder)
}

/// A step's row, source and outcome, and whether it holds a head for the display.
fn seen(step: &Step) -> (&str, Source, Outcome, bool) {
    (step.row.as_deref().unwrap_or("-"), step.source, step.outcome, step.head.is_some())
}

/// Never: a text goes with the solve of which the solver was not told. The keeper can open one that an earlier exit kept, on
/// its own thread, between the host's last look at the texts and the end of the session.
#[test]
fn only_the_texts_that_were_named_are_given_up() {
    let (mut turns, folder) = open("gives-up");
    for _ in 0..2 {
        turns.invoke("file.document.new", json::object([("kind", text("script"))])).expect("a script");
    }
    let documents = crate::services::shared_documents(Some(&mut turns)).expect("the documents");
    let edit = |id: &str| documents.with(|store| store.edit(id, b"let a = 1;")).expect("an edit");
    let marks = || documents.with(|store| store.unsaved_marks());
    edit("untitled-1");
    let agreed = |opening: &str| json::object([("opening", text(opening)), ("unsaved", marks())]);
    let (yes, other) = (agreed("this"), agreed("another"));
    edit("untitled-2");
    let services = turns.services();
    assert_eq!((services.unsaved_but("this", &yes), services.unsaved_but("this", &other)), (1, 2));
    services.give_up("this", &other);
    assert_eq!(services.unsaved(), 2, "a yes for another session gives these up");
    services.give_up("this", &yes);
    let stays = marks();
    let stays: Vec<_> = stays.as_array().unwrap().iter().map(|mark| mark.get("document").unwrap().clone()).collect();
    assert_eq!(stays, [text("untitled-2")], "a text that nobody named goes");
    // Windows removes no folder while the texts' files are open, and this is one more hand on them.
    drop((turns, documents));
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_layout_step_is_in_its_own_history_and_moves_nothing() {
    let (mut turns, folder) = open("layout");
    let row = "theme.select";
    let layer = turns.layer.as_deref_mut().expect("the layer");
    layer.set_provenance(Box::new(Reader));
    layer.serve_row(row, Overlay { module: "tools/design".into(), entry: "theme".into() }).expect("a served row");
    turns.invoke(row, json::object([("family", text("dawn"))])).expect("the row is sent");
    assert!(turns.take_steps().is_empty(), "a command whose job goes on has no receipt yet");
    let job = turns.take_job().expect("the row's job").job;
    let record = RecordValue { payload: text("dawn"), provenance: "block".into() };
    let records = [("design/theme".to_owned(), record)].into_iter().collect();
    let output = JobOutput { value: Value::Null, views: Vec::new(), records };
    turns.layer.as_deref_mut().expect("the layer").finish_program_job_with(job, Ok(output)).expect("a receipt");
    turns.reconcile(None);
    let steps = turns.take_steps();
    assert_eq!(steps.iter().map(seen).collect::<Vec<_>>(), [(row, Source::Job, Outcome::Committed, false)]);
    let place = |step: &Step| {
        ((step.after.moves.undo, step.after.moves.redo), (step.after.layout.undo, step.after.layout.redo))
    };
    assert_eq!(place(&steps[0]), ((0, 0), (1, 0)));

    for (direction, row, layout) in
        [(Direction::Undo, LAYOUT_UNDO_ROW, (0, 1)), (Direction::Redo, LAYOUT_REDO_ROW, (1, 0))]
    {
        let hint = turns.layer.as_deref().expect("the layer").layout_hint(direction).expect("a step");
        turns.invoke(row, json::object([("hint", hint.to_json())])).expect("the row is sent");
        let steps = turns.take_steps();
        assert_eq!(steps.iter().map(seen).collect::<Vec<_>>(), [(row, Source::Invoke, Outcome::Committed, false)]);
        assert_eq!(place(&steps[0]), ((0, 0), layout), "`{row}` leaves the moves alone");
    }
    drop(turns);
    let _ = std::fs::remove_dir_all(folder);
}

/// Two jobs that end in one poll: the one that wrote a record has the change in its receipt, and the other one has none,
/// in whichever order they were sent.
#[test]
fn two_jobs_that_end_together_keep_their_own_changes() {
    for (name, rows) in [("first", ["theme.select", "camera.rotate"]), ("last", ["camera.rotate", "theme.select"])] {
        let (mut turns, folder) = open(name);
        let layer = turns.layer.as_deref_mut().expect("the layer");
        layer.set_provenance(Box::new(Reader));
        for row in rows {
            layer.serve_row(row, Overlay { module: "tools/design".into(), entry: "run".into() }).expect("a served row");
        }
        let mut ended = Vec::new();
        for row in rows {
            let theme = row == "theme.select";
            let args = if theme {
                json::object([("family", text("dawn"))])
            } else {
                json::object([("rotation", text("quarter")), ("view", text("main"))])
            };
            turns.invoke(row, args).expect("the row is sent");
            let record = RecordValue { payload: text("dawn"), provenance: "block".into() };
            let records = theme.then(|| ("design/theme".to_owned(), record)).into_iter().collect();
            let job = turns.take_job().expect("the row's job").job;
            ended.push((job, JobOutput { value: Value::Null, views: Vec::new(), records }));
        }
        assert!(turns.take_steps().is_empty(), "both jobs go on");
        for (job, output) in ended {
            turns.report(job, Ok(output)).expect("a receipt");
        }
        let steps = turns.take_steps();
        let outcomes =
            rows.map(|row| (row, if row == "theme.select" { Outcome::Committed } else { Outcome::NoEffect }));
        assert_eq!(steps.iter().map(|step| (seen(step).0, step.outcome)).collect::<Vec<_>>(), outcomes);
        drop(turns);
        let _ = std::fs::remove_dir_all(folder);
    }
}

#[test]
fn a_playback_s_commands_each_get_a_step() {
    let (mut turns, folder) = open("playback");
    let row = "camera.rotate";
    let layer = turns.layer.as_deref_mut().expect("the layer");
    layer.serve_row(row, Overlay { module: "tools/view".into(), entry: "rotate".into() }).expect("a served row");
    // Only a recording of the form before OV-6 has steps that a playback takes without a press.
    let turned = json::object([("rotation", text("quarter")), ("view", text("main"))]);
    let mut recorder = MemoryRecorder::new();
    older::record(&folder, &mut recorder, "r", vec![older::step(row, turned, None); 2]);
    layer.set_recorder(Box::new(recorder)).expect("a recorder");
    let run = |turns: &mut Turns| {
        let job = turns.take_job()?.job;
        turns.finish_job(job, Ok(text("done")))
    };

    turns.invoke(RECORDING_PLAY_ROW, json::object([("recording", text("r"))])).expect("the playback starts");
    let mut steps = Vec::new();
    for _ in 0..4 {
        turns.run_jobs().expect("the playback goes on");
        run(&mut turns);
        steps.extend(turns.take_steps());
    }
    let child = (row, Source::Playback, Outcome::NoEffect, false);
    let playback = (RECORDING_PLAY_ROW, Source::Job, Outcome::NoEffect, false);
    assert_eq!(steps.iter().map(seen).collect::<Vec<_>>(), [child, child, playback]);
    assert_ne!(steps[0].command, steps[1].command);
    assert!(steps[..2].iter().all(|step| step.result.as_ref().is_some_and(|result| result.value == text("done"))));
    drop(turns);
    let _ = std::fs::remove_dir_all(folder);
}

/// A filter that the solver typed is counted by the host itself: no other taker gets its job, and the count goes back by
/// the request that the layer captured. A count that a newer filter retired changes nothing.
#[test]
fn a_typed_filter_is_counted_and_reported_by_its_own_request() {
    let (mut turns, folder) = open("filter");
    let preview = |turns: &mut Turns, text: &str, generation| {
        let layer = turns.layer.as_deref_mut().expect("the layer");
        let (kind, whole) = (FilterKind::Query, FilterComposition::Replace);
        let typed = layer.prepare_filter(text, None, kind, whole, generation).expect("a filter");
        let args = json::object([("predicate", typed.to_json()), ("revision", layer.revision().to_json())]);
        let sent = turns.invoke(FILTER_PREVIEW_ROW, args).expect("the row is sent");
        let Status::Running(job) = sent.status else { panic!("{:?}", sent.status) };
        job
    };
    let older = preview(&mut turns, "O30", 1);
    assert!(turns.take_job().is_none(), "the count is the host's own work");
    let job = preview(&mut turns, "O30 & cell(C3)", 2);
    let deadline = Instant::now() + Duration::from_secs(120);
    while turns.live_jobs().iter().any(|row| row.job == job) {
        assert!(turns.take_job().is_none(), "the count is the host's own work");
        turns.run_jobs().expect("the jobs go on");
        assert!(Instant::now() < deadline, "the count did not end");
        std::thread::sleep(Duration::from_millis(5));
    }
    let layer = turns.layer.as_deref().expect("the layer");
    let counts = layer.filter_preview(job).expect("the preview is kept").counts();
    assert_eq!(counts.matched, CountPair { pieces: 24, slots: 48 });
    assert!(layer.filter_preview(older).is_none(), "the older filter was retired");
    let steps = turns.take_steps();
    let last = steps.last().expect("the count's step");
    let value = last.result.as_ref().map(|typed| typed.value.clone());
    assert_eq!((last.outcome, value), (Outcome::NoEffect, Some(counts.to_json())));
    drop(turns);
    let _ = std::fs::remove_dir_all(folder);
}

/// No frame waits for an evaluation: while the worker is held back, the session goes on, turns are made and the applied filter
/// is `Counting`. What the worker then gives of an earlier state is never the applied filter of the present one.
#[test]
fn a_frame_never_waits_for_an_evaluation_and_no_old_one_lands() {
    let (mut turns, folder) = open("gate");
    let until = |turns: &mut Turns, done: &dyn Fn(&mut Turns) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(120);
        while !done(turns) {
            assert!(Instant::now() < deadline, "it does not end");
            turns.run_jobs().expect("the jobs go on");
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    let layer = turns.layer.as_deref_mut().expect("the layer");
    let typed = layer.prepare_filter("O30 & cell(C3)", None, FilterKind::Query, FilterComposition::Replace, 0);
    let args =
        json::object([("predicate", typed.expect("a filter").to_json()), ("revision", layer.revision().to_json())]);
    let sent = turns.invoke(FILTER_PREVIEW_ROW, args).expect("the row is sent");
    let Status::Running(job) = sent.status else { panic!("{:?}", sent.status) };
    until(&mut turns, &|turns| turns.live_jobs().is_empty());
    let counted = turns.layer.as_deref().and_then(|layer| layer.filter_preview(job)).expect("the count").reference();

    // Another thread holds the worker back and lets it go if this one waits for it.
    let gate = turns.counts.gate.clone();
    let (held, holds) = mpsc::channel();
    let (go, gone) = mpsc::channel::<()>();
    let watch = std::thread::spawn(move || {
        let gate = gate.lock();
        held.send(()).expect("the test goes on");
        let in_time = gone.recv_timeout(Duration::from_secs(60)).is_ok();
        drop(gate);
        in_time
    });
    holds.recv().expect("the gate is held");
    turns.invoke(FILTER_APPLY_ROW, json::object([("preview", counted)])).expect("the row is sent");
    let counting = |turns: &mut Turns| matches!(turns.filters_now().expect("a session").applied, Applied::Counting(_));
    for _ in 0..3 {
        for _ in 0..5 {
            turns.run_jobs().expect("the jobs go on");
            assert!(counting(&mut turns), "nothing is shown before it is evaluated");
        }
        assert!(turns.counts.running.is_some(), "a worker has it");
        turns.key_down("KeyJ", false).expect("a turn");
        turns.key_up("KeyJ").expect("the key is up");
        assert!(counting(&mut turns), "and nothing of the state before the turn");
    }
    go.send(()).expect("the watch goes on");
    assert!(watch.join().expect("the watch"), "a frame waited for the worker");

    let ready = |turns: &mut Turns| {
        let digest = turns.layer.as_deref().expect("the layer").revision().digest.clone();
        match turns.filters_now().expect("a session").applied {
            Applied::Ready(_, selection) => {
                assert_eq!(selection.state().digest(), digest, "it is of the present state");
                true
            }
            _ => false,
        }
    };
    until(&mut turns, &ready);
    drop(turns);
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn menu_turn_invoke_commits_c58_item_17_refuses_stale_and_jumble_off() {
    let checkout = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let (assets, menu) = (checkout.join("assets"), checkout.join("research/jumbling/fixtures/wj-I_a.json"));
    let program = std::env::current_exe().expect("the test program");
    let folder_on = program.with_file_name(format!("jturn-on-{}", std::process::id()));
    let folder_off = program.with_file_name(format!("jturn-off-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder_on);
    let _ = std::fs::remove_dir_all(&folder_off);
    let kernel = Arc::new(Kernel::load(&assets).expect("the model"));

    let mut on = Turns::open(kernel.clone(), &assets, &folder_on, &menu, Puzzle::JumbleOn).expect("jumble on opens");
    on.follow();
    let rev0 = on.layer.as_deref().expect("layer").revision().to_json();
    let digest0 = on.layer.as_deref().expect("layer").revision().digest.clone();
    let args = json::object([("cap", Value::Int(57)), ("letter", Value::Int(17)), ("revision", rev0.clone())]);
    let answer = on.send(c600_command::JUMBLE_TWIST_ROW, args).expect("send");
    assert!(
        matches!(answer, Ok(ref r) if matches!(r.status, Status::Committed(_))),
        "expected C58 item 17 commit, got {answer:?}"
    );
    let steps = on.take_steps();
    assert_eq!(steps.len(), 1);
    assert_eq!(steps[0].outcome, Outcome::Committed);
    assert!(steps[0].twisted(), "committed jumble.twist.menu must count as twisted");
    assert_eq!(steps[0].args.get("cap"), Some(&Value::Int(57)));
    assert_ne!(on.layer.as_deref().expect("layer").revision().digest, digest0);

    // Stale revision must be refused without changing state.
    let stale = json::object([("cap", Value::Int(57)), ("letter", Value::Int(17)), ("revision", rev0)]);
    let refused = on.send(c600_command::JUMBLE_TWIST_ROW, stale).expect("stale send");
    assert!(
        matches!(refused, Ok(ref r) if matches!(&r.status, Status::Refused(e) if e.code == c600_command::receipt::code::REVISION_CHANGED)),
        "expected stale refusal, got {refused:?}"
    );

    // Undo returns to the exact starting digest.
    on.key_down("Ctrl+KeyZ", false).expect("undo");
    assert_eq!(on.layer.as_deref().expect("layer").revision().digest, digest0);

    // A row of steps names its turns by their numbers too, in the draft of its preview, whose answer has the call that makes it.
    let turn = |item| json::object([("cap", Value::Int(57)), ("letter", Value::Int(item))]);
    let word = json::object([("letters", Value::Array(vec![turn(17), turn(2)]))]);
    let sent = on.invoke("operation.preview", json::object([("draft", word)])).expect("the preview is asked for");
    assert!(!matches!(sent.status, Status::Refused(_)), "the numbers are not read: {sent:?}");
    let asked = std::time::Instant::now();
    while on.layer.as_deref().expect("layer").word_preview().is_none() {
        assert!(asked.elapsed() < std::time::Duration::from_secs(120), "no preview of the two turns");
        on.run_jobs().expect("the jobs run");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let id = on.layer.as_deref().expect("layer").word_preview().expect("the word").id;
    let shown = on.preview_result(id).expect("its answer");
    let call = shown.get("value").and_then(|value| value.get("commit_args")).expect("the call that makes it").clone();
    let letters = call.get("letters").and_then(Value::as_array).expect("its letters");
    let asked = [17, 2].map(|item| json::object([("cap", Value::Int(57)), ("letter", menu_letter(&on.pin, item))]));
    assert_eq!(letters[..], asked[..], "the word has other turns than the row");
    // No frame has shown it here, so it is not made (tests/preview_commit.rs shows one and makes it).
    let unseen = on.invoke(c600_command::JUMBLE_WORD_ROW, call).expect("the word is sent");
    assert!(
        matches!(&unseen.status, Status::Refused(e) if e.code == c600_command::receipt::code::NO_FRESH_PREVIEW),
        "a word that nobody saw: {unseen:?}"
    );
    drop(on);
    let _ = std::fs::remove_dir_all(&folder_on);

    // With Jumble off, shorthand menu turn must be refused.
    let mut off = Turns::open(kernel, &assets, &folder_off, &menu, Puzzle::JumbleOff).expect("jumble off opens");
    off.follow();
    let rev_off = off.layer.as_deref().expect("layer").revision().to_json();
    let off_args = json::object([("cap", Value::Int(57)), ("letter", Value::Int(17)), ("revision", rev_off)]);
    let off_answer = off.send(c600_command::JUMBLE_TWIST_ROW, off_args).expect("off send");
    assert!(off_answer.is_err(), "expected Jumble-off refusal, got {off_answer:?}");
    drop(off);
    let _ = std::fs::remove_dir_all(&folder_off);
}

/// The first sticker whose cell is another after the turn than where the picture's motion takes it (render/1 section 4: u
/// turns toward v by the angle), or none.
fn ends(turns: &Turns, before: &[i32], after: &[i32], plane: &[f32], angle: f64) -> Option<usize> {
    let model = &turns.exact.model;
    let pole = |cell: usize| -> [f64; 4] {
        let (a, b) = (model.n1[cell], model.n2[cell]);
        std::array::from_fn(|i| (a[i] as f64 + b[i] as f64 * 5f64.sqrt()) / 2.0)
    };
    let mut now = vec![0; before.len()];
    after.iter().enumerate().for_each(|(slot, &label)| now[label as usize] = slot);
    (0..now.len()).filter(|&slot| now[before[slot] as usize] != slot).find(|&slot| {
        let (from, to) = (pole(slot / 433), pole(now[before[slot] as usize] / 433));
        let along = |row: usize| (0..4).map(|i| f64::from(plane[row * 4 + i]) * from[i]).sum::<f64>();
        let (u, v) = (along(0), along(1));
        let (by_u, by_v) = ((angle.cos() - 1.0) * u - angle.sin() * v, (angle.cos() - 1.0) * v + angle.sin() * u);
        (0..4).any(|i| (from[i] + by_u * f64::from(plane[i]) + by_v * f64::from(plane[4 + i]) - to[i]).abs() > 1e-3)
    })
}

/// K2 Q4.1: without Jumble a turn that is pointed at shows what it would move, and a press makes that turn by the menu's
/// number: the pieces that the picture turned are those whose place changed. A locked orbit's turn shows none and is refused.
#[test]
fn a_turn_is_shown_and_made_by_its_number_without_jumble() {
    let (mut turns, folder) = open("ring");
    for item in [2, 1] {
        let row = turns.turn_transform(58, item).expect("a row").expect("nothing is locked");
        let moving = row.moving.as_u32();
        assert!(!moving.is_empty() && row.plane.is_some());
        let before = turns.state().expect("the state");
        let args = json::object([("cap", Value::Int(58)), ("rotation", Value::Int(item as i64))]);
        turns.invoke("twist.apply", args).expect("the turn is made");
        let after = turns.state().expect("the state");
        let places = &turns.exact.model.slot_piece;
        let mut changed: Vec<u32> = (0..places.len())
            .filter(|&slot| before.labels()[slot] != after.labels()[slot])
            .map(|slot| places[slot] as u32)
            .collect();
        changed.dedup();
        changed.sort_unstable();
        changed.dedup();
        assert!(changed.iter().all(|piece| moving.contains(piece)), "a piece moved that the picture leaves");
        // The picture turns them the way that the press does, and not the way back.
        let (plane, angle) = (row.plane.as_ref().expect("a plane").as_f32(), f64::from(row.angle));
        assert_eq!(ends(&turns, before.labels(), after.labels(), &plane, angle), None, "the picture turns another way");
        let back = ends(&turns, before.labels(), after.labels(), &plane, -angle);
        assert_eq!(back.is_none(), item == 1, "only letter 1, the half-turn, is its own way back");
        // Only the few on the turn's axis keep their labels: they turn in their place.
        assert!(
            changed.len() < moving.len() && changed.len() + 8 > moving.len(),
            "{} of {}",
            changed.len(),
            moving.len()
        );
    }
    // The same number goes to the draft.
    let args = json::object([("cap", Value::Int(58)), ("rotation", Value::Int(2)), ("phase", text("Prepare"))]);
    turns.invoke("operation.phase.append_twist", args).expect("the turn joins the draft");
    let orbits = json::object([("orbits", Value::Array(vec![Value::Int(0)])), ("confirm", Value::Bool(true))]);
    turns.invoke("protection.orbit.set", orbits).expect("the orbit is locked");
    assert!(turns.turn_transform(58, 2).expect("a row").is_none());
    let args = json::object([("cap", Value::Int(58)), ("rotation", Value::Int(2))]);
    let refused = turns.invoke("twist.apply", args);
    assert!(!matches!(&refused, Ok(receipt) if matches!(receipt.status, Status::Committed(_))), "{refused:?}");
    drop(turns);
    let _ = std::fs::remove_dir_all(folder);
}

/// P5-H: a turn that a closed layer of locks refuses is not shown as one that can be made, with Jumble off and on, whatever
/// the layer holds. A turn that leaves what is held in its place is shown, and so is every turn once the layer is open.
#[test]
fn a_turn_that_a_closed_layer_refuses_is_not_shown() {
    for puzzle in [Puzzle::JumbleOff, Puzzle::JumbleOn] {
        let (mut turns, folder) = open_as(&format!("layers-{}", puzzle == Puzzle::JumbleOn), puzzle);
        let on = puzzle == Puzzle::JumbleOn;
        let turn = |turns: &mut Turns, cap: i64, item: i64| match on {
            true => {
                let args = turns.twist_args(cap as u32, item as u64).expect("the letter");
                turns.invoke("jumble.twist.menu", args)
            }
            false => {
                turns.invoke("twist.apply", json::object([("cap", Value::Int(cap)), ("rotation", Value::Int(item))]))
            }
        };
        let landed = |receipt: Result<c600_command::Receipt, String>| {
            matches!(receipt.expect("an answer").status, Status::Committed(_) | Status::Completed(_))
        };
        assert!(landed(turn(&mut turns, 58, 2)), "a piece stands elsewhere than at home");
        let exact = turns.exact.clone();
        let orbits = exact.model.orbit_id.clone();
        let row = turns.turn_transform(58, 2).expect("a row").expect("nothing is locked");
        // A place that the turn takes a piece from, with the piece that stands there.
        let (place, piece) = if on {
            let piece = row.moving.as_u32().iter().copied().find(|&piece| orbits[piece as usize] >= 0).unwrap();
            let layer = turns.layer().expect("the session");
            let tables = c600_jumble::levels::tables(&exact).expect("the tables");
            let turned = layer.jumbled().unwrap().state().pose_of(piece as usize).kidx().expect("a retained turn");
            (tables.image(&exact, piece as usize, turned), piece)
        } else {
            let state = turns.state().expect("the state");
            let places = &exact.model.slot_piece;
            let slot = (0..places.len())
                .find(|&slot| {
                    row.moving.as_u32().contains(&(places[slot] as u32)) && state.labels()[slot] != slot as i32
                })
                .expect("a piece that stands elsewhere");
            (places[slot] as u32, places[state.labels()[slot] as usize] as u32)
        };
        let list = |members: &[u32]| Value::Array(members.iter().map(|&n| Value::Int(n.into())).collect());
        let orbit = orbits[piece as usize] as u32;
        for (places, pieces, held) in
            [([place].as_slice(), [].as_slice(), [].as_slice()), (&[], &[piece], &[]), (&[], &[], &[orbit])]
        {
            let holds = json::object([
                ("places", list(places)),
                ("pieces", list(pieces)),
                ("groups", list(&[])),
                ("orbits", list(held)),
            ]);
            let args = json::object([("name", text("Cross")), ("holds", holds), ("on", Value::Bool(true))]);
            assert!(landed(turns.invoke("protection.layer.save", args)));
            assert!(
                turns.turn_transform(58, 2).expect("a row").is_none(),
                "{puzzle:?}: {places:?} {pieces:?} {held:?}"
            );
            assert!(!landed(turn(&mut turns, 58, 2)));
            if held.is_empty() {
                assert!(turns.turn_transform(500, 2).expect("a row").is_some(), "a turn far from it");
            }
            let layers = turns.layer().expect("the session").solve_locks(&json::object([])).expect("the layers");
            let layer = layers.get("layers").and_then(Value::as_array).unwrap()[0].get("layer").unwrap().clone();
            let args = json::object([("layer", layer), ("confirm", Value::Bool(true))]);
            assert!(landed(turns.invoke("protection.layer.remove", args)));
            assert!(turns.turn_transform(58, 2).expect("a row").is_some());
        }
        drop(turns);
        let _ = std::fs::remove_dir_all(folder);
    }
}

/// P5-H: a turn that only the jumbled puzzle has is shown on the solved puzzle while Jumble is off. What is locked says by
/// its place now whether it can be shown, not by its home, whether a layer holds the piece or its place.
#[test]
fn a_turn_without_a_word_is_shown_by_where_the_locked_pieces_stand() {
    let (mut turns, folder) = open_as("layers-no-word", Puzzle::JumbleOff);
    let apply = json::object([("cap", Value::Int(58)), ("rotation", Value::Int(2))]);
    assert!(matches!(turns.invoke("twist.apply", apply).expect("an answer").status, Status::Committed(_)));
    let exact = turns.exact.clone();
    let (model, places) = (&exact.model, &exact.model.slot_piece);
    let labels = turns.state().expect("the state").labels().to_vec();
    let caps = |inside: u32, outside: u32| {
        let within = |piece: u32, cap| model.in_sig(piece as usize, cap);
        (0..600).find(|&cap| within(inside, cap) && !within(outside, cap))
    };
    // `over` turns the place where the piece stands and not its home, `off` the other way round.
    let (piece, place, over, off) = (0..places.len())
        .filter(|&slot| labels[slot] != slot as i32)
        .map(|slot| (places[labels[slot] as usize], places[slot]))
        .filter(|(piece, place)| piece != place)
        .find_map(|(piece, place)| Some((piece, place, caps(place, piece)?, caps(piece, place)?)))
        .expect("the turn carries a piece elsewhere");
    let menu = turns.pinned_menu().expect("the menu");
    let item = |cap: usize| {
        let items = menu.for_cap(&exact, cap).expect("the menu's items");
        items.iter().position(|item| item.kidx.is_none()).expect("a turn that only the jumbled puzzle has") as u64
    };
    let list = |members: &[u32]| Value::Array(members.iter().map(|&n| Value::Int(n.into())).collect());
    for (places, pieces) in [(&[place][..], &[][..]), (&[], &[piece])] {
        for cap in [over, off] {
            assert!(turns.turn_transform(cap as u32, item(cap)).expect("a row").is_some(), "nothing is locked");
        }
        let holds = json::object([
            ("places", list(places)),
            ("pieces", list(pieces)),
            ("groups", list(&[])),
            ("orbits", list(&[])),
        ]);
        let args = json::object([("name", text("Cross")), ("holds", holds), ("on", Value::Bool(true))]);
        let saved = turns.invoke("protection.layer.save", args).expect("an answer");
        assert!(matches!(saved.status, Status::Completed(_)), "{saved:?}");
        assert!(turns.turn_transform(over as u32, item(over)).expect("a row").is_none(), "{places:?} {pieces:?}");
        assert!(turns.turn_transform(off as u32, item(off)).expect("a row").is_some(), "{places:?} {pieces:?}");
        let layers = turns.layer().expect("the session").solve_locks(&json::object([])).expect("the layers");
        let layer = layers.get("layers").and_then(Value::as_array).unwrap()[0].get("layer").unwrap().clone();
        let args = json::object([("layer", layer), ("confirm", Value::Bool(true))]);
        turns.invoke("protection.layer.remove", args).expect("an answer");
    }
    drop(turns);
    let _ = std::fs::remove_dir_all(folder);
}
