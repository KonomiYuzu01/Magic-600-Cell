//! A damaged solve is rescued (`session.rescue`; K2 W12): a new solve is made of the whole steps before the damage. What
//! must never happen, each with its test:
//!
//! 1. The damaged folder is written to, or anything in it is removed, by a rescue that succeeds, fails or is stopped.
//! 2. The new solve has a step that the old one did not have whole, or lacks one that it had whole before the damage.
//! 3. The solver loses steps, or a text that was not saved, without a sentence that says so and how many.
//! 4. A rescue that did not start is told as one whose outcome is unknown.
//! 5. A solve that another program holds open is rescued.
//! 6. A program that ends in the middle leaves anything but no new solve or a whole one.
//! 7. A solve is rescued without the solver's yes to the very steps that stay.
//! 8. The open solve goes, or changes, for a rescue that fails.
//! 9. A lock that the solver closed is open in the new solve, and nothing said so. What was closed in the whole steps is
//!    closed there. Of a change of the locks behind them, and of one that there may have been, the sentence tells.
//! 10. A solve that a newer version of the program wrote on is told as damaged, and a rescue cuts off what it has whole.

use super::*;
use c600_command::code::CONFIRMATION_REQUIRED;
use c600_session::command_store::SessionDisk;
use c600_session::journal::{frame, scan};

/// What a frame has beside its payload: the length twice before it, and its checksum behind it.
const FRAMING: usize = 40;

/// A closed solve with some steps of each kind that a journal holds, one of them with an object of its own.
struct Solve {
    folder: PathBuf,
    journal: Vec<u8>,
    /// Where each frame begins, and the order of the action in it.
    frames: Vec<(usize, Option<u64>)>,
    /// The digest after each action.
    posts: Vec<String>,
}

impl Solve {
    fn new(run: &Run, folder: &Path) -> Solve {
        let status = run.create(folder);
        run.key();
        run.key();
        run.row("session.reset", reset_args(&status));
        run.key();
        run.close();
        // A second opening writes an epoch between the steps.
        run.resume_plain(folder);
        run.key();
        run.close();
        let journal = fs::read(folder.join("journal")).unwrap();
        let (mut frames, mut start) = (Vec::new(), 0);
        for payload in scan(&journal).payloads {
            let record = json::parse(&payload).unwrap();
            let order = record.get("transaction").map(|action| at(action, "order").as_i64().unwrap() as u64);
            frames.push((start, order));
            start += payload.len() + FRAMING;
        }
        let posts = posts(folder);
        assert!(posts.len() >= 5 && frames.len() > posts.len() + 1, "{} of {}", posts.len(), frames.len());
        Solve { folder: folder.to_owned(), journal, frames, posts }
    }

    fn write(&self, journal: &[u8]) {
        fs::write(self.folder.join("journal"), journal).unwrap();
    }

    /// The journal with the frame `index` damaged at its byte `byte`, counted back from its end when negative.
    fn damaged(&self, index: usize, byte: isize) -> Vec<u8> {
        let end = self.frames.get(index + 1).map_or(self.journal.len(), |(at, _)| *at);
        let at = if byte < 0 { end - byte.unsigned_abs() } else { self.frames[index].0 + byte as usize };
        let mut damaged = self.journal.clone();
        damaged[at] ^= 1;
        damaged
    }

    /// How many steps stand before the frame `index`.
    fn before(&self, index: usize) -> usize {
        self.frames[..index].iter().filter(|(_, order)| order.is_some()).count()
    }

    /// The frame of the step `order`.
    fn frame_of(&self, order: u64) -> usize {
        self.frames.iter().position(|(_, of)| *of == Some(order)).unwrap()
    }
}

fn posts(folder: &Path) -> Vec<String> {
    let history = SessionDisk::read_only(folder).unwrap().inspect().unwrap();
    history.transactions.into_iter().map(|action| action.post).collect()
}

fn rescue(from: &Path, place: &Path, steps: usize) -> Value {
    let args = [
        ("from", path(from)),
        ("session", path(place)),
        ("menu", menu()),
        ("steps", Value::Int(steps as i64)),
        ("confirm", Value::Bool(true)),
    ];
    request("session.rescue", json::object(args))
}

impl Run {
    fn resume_plain(&self, folder: &Path) -> Value {
        self.row("session.resume", json::object([("session", path(folder)), ("menu", menu())]))
    }

    /// The rescue is refused, and why. It leaves nothing at `place`, nothing beside it, and `from` as it was.
    fn keeps(&self, asked: Value, from: &Path, place: &Path) -> String {
        let (before, names) = (contents(from), beside(place));
        assert_eq!(self.send(asked), M6H_E_SESSION, "it was rescued");
        let reason = self.error();
        assert!(contents(from) == before, "a refused rescue changed the damaged solve: {reason}");
        assert_eq!(beside(place), names, "a refused rescue left something: {reason}");
        assert!(!reason.contains("unknown_outcome") && !reason.to_lowercase().contains("unknown"), "{reason}");
        reason
    }
}

/// The names in the folder of `place`.
fn beside(place: &Path) -> Vec<PathBuf> {
    let mut names: Vec<_> = fs::read_dir(place.parent().unwrap()).unwrap().map(|e| e.unwrap().path()).collect();
    names.sort();
    names
}

/// The rescue in `answer`: the steps that stay, how many are lost, whether there may be more, and the sentence.
fn told(answer: &Value) -> (i64, i64, bool, String) {
    let whole = at(answer, "rescued");
    let number = |key: &str| at(whole, key).as_i64().unwrap();
    let least = at(whole, "least") == &Value::Bool(true);
    (number("steps"), number("lost"), least, at(whole, "says").as_str().unwrap().to_owned())
}

/// Never 1, 2 and 3: wherever the damage is, in the length, in the record or in its checksum.
#[test]
pub fn a_rescued_solve_has_the_whole_steps_before_the_damage_and_no_other() {
    let tmp = Temp::new("rescue");
    let run = Run::new();
    let solve = Solve::new(&run, &tmp.0.join("solve"));
    let (all, place) = (solve.posts.len(), tmp.0.join("rescued"));
    for index in 1..solve.frames.len() {
        let kept = solve.before(index);
        for (part, byte) in [("length", 1isize), ("record", 30), ("checksum", -5)] {
            // Every frame has each kind of damage once in three.
            if (index + byte.unsigned_abs()) % 3 != 0 && solve.frames[index].1 != Some(all as u64) {
                continue;
            }
            let what = format!("{part} of record {}", index + 1);
            solve.write(&solve.damaged(index, byte));
            let before = contents(&solve.folder);
            if kept < 2 {
                // Only what made the solve is whole.
                let reason = run.keeps(rescue(&solve.folder, &place, kept), &solve.folder, &place);
                assert!(reason.contains("no step"), "{what}: {reason}");
                continue;
            }
            let answer = run.request(rescue(&solve.folder, &place, kept));
            assert!(contents(&solve.folder) == before, "{what}: the damaged solve changed");
            assert_eq!(at(&answer, "folder"), &path(&place), "{what}");
            assert_eq!(at(&answer, "revision/digest"), &text(&solve.posts[kept - 1]), "{what}");
            assert_eq!(posts(&place), solve.posts[..kept], "{what}");
            let made = fs::read(place.join("journal")).unwrap();
            assert!(made.starts_with(&solve.journal[..solve.frames[index].0]), "{what}: another record");
            let (steps, lost, least, says) = told(&answer);
            assert_eq!(steps as usize, kept, "{what}: {says}");
            // A step behind the damage that reads has its number, so what is lost is counted. So is a last one whose length
            // is right.
            let counted = solve.frames[index + 1..].iter().any(|(_, order)| order.is_some()) || part != "length";
            assert!(if counted { !least && lost as usize == all - kept } else { least }, "{what}: {lost} {says}");
            assert!(says.contains(&format!("step {kept}")), "{what}: {says}");
            if lost > 1 {
                assert!(says.contains(&format!("{lost} steps")), "{what}: {says}");
            }
            // It is a solve like every other: it goes on, closes and opens again.
            run.key();
            let stands = run.status();
            run.close();
            same(&stands, &run.resume_plain(&place));
            run.close();
            assert!(contents(&solve.folder) == before, "{what}: the damaged solve changed later");
            fs::remove_dir_all(&place).unwrap();
        }
    }
}

/// Never 2: a step whose object is damaged or gone is not whole, although its record is, and what comes behind it is lost.
#[test]
pub fn a_step_without_its_object_is_not_whole() {
    let tmp = Temp::new("rescue-object");
    let run = Run::new();
    let solve = Solve::new(&run, &tmp.0.join("solve"));
    let objects = solve.folder.join("objects");
    let cited = |payload: &[u8]| {
        let record = String::from_utf8(payload.to_vec()).unwrap();
        fs::read_dir(&objects)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .find(|name| record.contains(&format!("{{\"object\":\"{name}\"}}")))
    };
    let payloads = scan(&solve.journal).payloads;
    let found = payloads.iter().enumerate().skip(2).find_map(|(index, payload)| Some((index, cited(payload)?)));
    let (index, object) = found.expect("no step has an object");
    let (kept, place) = (solve.before(index), tmp.0.join("rescued"));
    let whole = fs::read(objects.join(&object)).unwrap();
    for bytes in [None, Some([&whole[..], b" "].concat())] {
        match &bytes {
            None => fs::remove_file(objects.join(&object)).unwrap(),
            Some(bytes) => fs::write(objects.join(&object), bytes).unwrap(),
        }
        let before = contents(&solve.folder);
        let answer = run.request(rescue(&solve.folder, &place, kept));
        run.close();
        assert_eq!(posts(&place), solve.posts[..kept]);
        let (steps, lost, least, says) = told(&answer);
        assert_eq!((steps as usize, lost as usize, least), (kept, solve.posts.len() - kept, false), "{says}");
        assert!(contents(&solve.folder) == before, "the damaged solve changed");
        fs::remove_dir_all(&place).unwrap();
    }
}

/// Never 3 and 7: without the solver's yes, and with a yes to another number of steps, nothing is made, and the refusal is the
/// sentence with both numbers.
#[test]
pub fn a_rescue_needs_the_solvers_yes_to_the_steps_that_stay() {
    let tmp = Temp::new("rescue-yes");
    let run = Run::new();
    let solve = Solve::new(&run, &tmp.0.join("solve"));
    let place = tmp.0.join("rescued");
    let all = solve.posts.len();
    let kept = all - 2;
    solve.write(&solve.damaged(solve.frame_of(kept as u64 + 1), 30));
    let without = |key: &str| {
        let Value::Object(mut asked) = rescue(&solve.folder, &place, kept) else { unreachable!() };
        let Some(Value::Object(args)) = asked.get_mut("args") else { unreachable!() };
        args.remove(key);
        Value::Object(asked)
    };
    for asked in [
        without("confirm"),
        without("steps"),
        rescue(&solve.folder, &place, kept + 1),
        rescue(&solve.folder, &place, kept - 1),
        rescue(&solve.folder, &place, all),
    ] {
        let reason = run.keeps(asked, &solve.folder, &place);
        assert!(reason.starts_with(CONFIRMATION_REQUIRED), "{reason}");
        assert!(reason.contains(&format!("step {kept}")) && reason.contains("2 steps"), "{reason}");
    }
    // The opening that is refused says the same, and so does a look at the solve.
    assert_eq!(run.send(resume_of(&solve.folder)), M6H_E_SESSION);
    let refused = run.error();
    assert!(refused.contains(&format!("step {kept}")) && refused.contains("2 steps"), "{refused}");
    // By this code the window knows that a look at the solve is worth it (`Damage` in SessionLifecycle.cs).
    assert!(refused.contains("KN5:unknown_outcome.read_only_recovery"), "{refused}");
    let look = run.request(json::object([("inspect", path(&solve.folder))]));
    assert_eq!(at(&look, "whole/steps"), &Value::Int(kept as i64));
    assert_eq!(at(&look, "whole/lost"), &Value::Int(2));
    assert_eq!(at(&look, "whole/least"), &Value::Bool(false));
    let answer = run.request(rescue(&solve.folder, &place, kept));
    let says = at(&look, "whole/says").as_str().unwrap();
    assert_eq!(told(&answer).3, says);
    run.close();

    // The list of the open documents does not read either: the steps come back all the same, and the sentence says it.
    for bytes in [None, Some(&b"{}"[..])] {
        fs::remove_file(solve.folder.join("workspace.json")).unwrap_or_default();
        bytes.into_iter().for_each(|bytes| fs::write(solve.folder.join("workspace.json"), bytes).unwrap());
        fs::remove_dir_all(&place).unwrap();
        let answer = run.request(rescue(&solve.folder, &place, kept));
        assert_eq!(told(&answer).3, format!("{says} The list of its open documents does not read, and is empty now."));
        run.close();
        assert_eq!(posts(&place), solve.posts[..kept]);
    }
}

/// Never 10: a step of a kind that only a newer version knows is no damage. The opening, the look at the solve and the rescue
/// say who wrote it, and nothing says that it is lost.
#[test]
pub fn a_solve_of_a_newer_version_is_no_damaged_one() {
    let tmp = Temp::new("rescue-newer");
    let run = Run::new();
    let solve = Solve::new(&run, &tmp.0.join("solve"));
    let place = tmp.0.join("rescued");
    let last = solve.posts.len();
    let (at_last, _) = solve.frames[solve.frame_of(last as u64)];
    let record = scan(&solve.journal[at_last..]).payloads.remove(0);
    let record = String::from_utf8(record).unwrap();
    let later = record.replace(r#""kind":"commit""#, r#""kind":"later""#);
    assert_ne!(later, record);
    solve.write(&[&solve.journal[..at_last], &frame(later.as_bytes())].concat());
    let refused = run.keeps(rescue(&solve.folder, &place, last - 1), &solve.folder, &place);
    assert_eq!(run.send(resume_of(&solve.folder)), M6H_E_SESSION);
    for why in [refused, run.error()] {
        assert!(why.contains("a newer version of the program wrote it"), "{why}");
        assert!(!why.contains("lost") && !why.contains("is whole"), "{why}");
    }
    let look = run.request(json::object([("inspect", path(&solve.folder))]));
    assert_eq!(at(&look, "whole"), &Value::Null);
    assert!(at(&look, "damage").as_str().unwrap().contains("a newer version of the program wrote it"));
}

/// The names of the closed layers, and how each holds.
fn closed(run: &Run) -> Vec<String> {
    let asked = br#"{"read":"solve.locks"}"#;
    run.ok(unsafe { readings::m6h_solve_read(run.0, asked.as_ptr(), asked.len()) });
    let answer = run.answer();
    let layers = at(&answer, "value/layers").as_array().unwrap();
    let on = layers.iter().filter(|layer| at(layer, "on") == &Value::Bool(true));
    on.map(|layer| at(layer, "name").as_str().unwrap().to_owned()).collect()
}

/// Never 9. Each way the damage can lie to the two steps that close a layer.
#[test]
pub fn a_rescued_solve_keeps_its_closed_locks_or_says_that_it_cannot() {
    const LOST: &str = " Changes to the locks after it are lost too: look at the locks before you turn.";
    const PERHAPS: &str = " Changes to the locks after it may be lost too: look at the locks before you turn.";
    for puzzle in ["jumble-off", "jumble-on"] {
        let tmp = Temp::new(&format!("rescue-locks-{puzzle}"));
        let (folder, place) = (tmp.0.join("solve"), tmp.0.join("rescued"));
        let run = Run::new();
        if puzzle == "jumble-on" {
            run.jumble(&folder);
        } else {
            run.create(&folder);
        }
        run.key();
        let close = |name: &str, places: &[i64], orbits: &[i64]| {
            let list = |members: &[i64]| Value::Array(members.iter().copied().map(Value::Int).collect());
            let holds =
                [("places", list(places)), ("pieces", list(&[])), ("groups", list(&[])), ("orbits", list(orbits))];
            let layer = [("name", text(name)), ("holds", json::object(holds)), ("on", Value::Bool(true))];
            run.invoke("protection.layer.save", json::object(layer));
        };
        close("Kept", &(0..4096).collect::<Vec<_>>(), &[]);
        let goal = |name: &str| run.invoke("solve.goal.begin", json::object([("name", text(name))]));
        goal("first");
        close("Later", &[], &[5]);
        goal("second");
        run.close();

        let journal = fs::read(folder.join("journal")).unwrap();
        // Where the frames of the last three steps begin, and the text of the row in the one that closes the second layer.
        let (mut steps, mut offset) = (Vec::new(), 0);
        for payload in scan(&journal).payloads {
            if json::parse(&payload).unwrap().get("transaction").is_some() {
                steps.push(offset);
            }
            offset += payload.len() + FRAMING;
        }
        let all = steps.len();
        let [between, later, last] = steps[all - 3..] else { unreachable!() };
        let row = b"protection.layer.save";
        let named = later + journal[later..].windows(row.len()).position(|part| part == row).unwrap();
        for (what, byte, lost, layers, says) in [
            ("the last step", last + 30, 1, &["Kept", "Later"][..], ""),
            ("the length of the last step", last + 1, 1, &["Kept", "Later"], PERHAPS),
            ("the step that closes the layer", later + 30, 2, &["Kept"], LOST),
            ("the name of its row", named + 2, 2, &["Kept"], PERHAPS),
            ("its length", later + 1, 2, &["Kept"], PERHAPS),
            ("the step before it", between + 30, 3, &["Kept"], LOST),
            ("the length of the step before it", between + 1, 3, &["Kept"], LOST),
        ] {
            let what = format!("{puzzle}, {what}");
            let mut damaged = journal.clone();
            damaged[byte] ^= 1;
            fs::write(folder.join("journal"), damaged).unwrap();
            let kept = all - lost as usize;
            let look = run.request(json::object([("inspect", path(&folder))]));
            let answer = run.request(rescue(&folder, &place, kept));
            let (_, counted, _, told) = told(&answer);
            assert_eq!(counted, lost, "{what}: {told}");
            assert_eq!(told.find(" Changes to the locks").map_or("", |at| &told[at..]), says, "{what}");
            assert_eq!(at(&look, "whole/says"), &text(&told), "{what}: the look says something else");
            assert_eq!(closed(&run), layers, "{what}");
            // They hold, as they did.
            let stands = run.status();
            run.key();
            same(&stands, &run.status());
            run.close();
            fs::remove_dir_all(&place).unwrap();
        }
    }
}

fn resume_of(folder: &Path) -> Value {
    request("session.resume", json::object([("session", path(folder)), ("menu", menu())]))
}

/// Never 1, 4, 5 and 8: a rescue that is refused changes no byte, makes nothing, keeps the open solve, and says why in words
/// that leave nothing open.
#[test]
pub fn a_rescue_that_does_not_start_leaves_nothing_and_says_so() {
    let tmp = Temp::new("rescue-refused");
    let run = Run::new();
    let solve = Solve::new(&run, &tmp.0.join("solve"));
    let place = tmp.0.join("rescued");
    let kept = solve.posts.len() - 1;
    let last = solve.damaged(solve.frame_of(kept as u64 + 1), 30);
    let open = run.create(&tmp.0.join("open"));
    let refused = |asked: Value| {
        let reason = run.keeps(asked, &solve.folder, &place);
        same(&open, &run.status());
        reason
    };
    let asked = || rescue(&solve.folder, &place, kept);

    // A whole solve, and one whose last step is torn, open by themselves.
    assert!(refused(asked()).contains("whole"));
    solve.write(&solve.journal[..solve.journal.len() - 7]);
    assert!(refused(asked()).contains("whole"));

    // Another program has it.
    solve.write(&last);
    let held = SessionDisk::existing(&solve.folder).unwrap();
    assert!(refused(asked()).contains("KN4:busy.session_locked"));
    drop(held);

    // Nothing of it is whole, or only what made it.
    for (journal, why) in [
        (solve.damaged(0, 30), "damaged"),
        (solve.damaged(0, 1), "damaged"),
        (solve.damaged(1, 30), "no step"),
        (solve.damaged(2, 30), "no step"),
    ] {
        solve.write(&journal);
        let reason = refused(asked());
        assert!(reason.contains(why), "{why}: {reason}");
        // A look at it offers nothing either (W12.3): the window asks about a rescue wherever `whole` is there.
        if why == "no step" {
            let look = run.request(json::object([("inspect", path(&solve.folder))]));
            assert_eq!(at(&look, "whole"), &Value::Null);
        }
    }

    // A newer program's solve is not cut to what this one reads.
    let mut payloads = scan(&solve.journal).payloads;
    let Value::Object(mut first) = json::parse(&payloads[0]).unwrap() else { panic!() };
    first.insert("format".into(), text("c600-command-journal-9"));
    payloads[0] = Value::Object(first).canonical().into_bytes();
    let mut newer: Vec<u8> = payloads.iter().flat_map(|payload| frame(payload)).collect();
    let end = newer.len() - 45;
    newer[end] ^= 1;
    solve.write(&newer);
    assert!(refused(asked()).contains("unsupported command session format"));

    // There is no solve, or the new one has no place of its own.
    solve.write(&last);
    let nowhere = tmp.0.join("nowhere");
    assert_eq!(run.send(rescue(&nowhere, &place, kept)), M6H_E_SESSION);
    assert!(!run.error().contains("unknown") && !place.exists() && !nowhere.exists());
    for taken in [solve.folder.clone(), solve.folder.join("inside"), tmp.0.join("open"), tmp.0.join("open/inside")] {
        let (names, bytes) = (beside(&taken), contents(&solve.folder));
        assert_eq!(run.send(rescue(&solve.folder, &taken, kept)), M6H_E_SESSION, "{}", taken.display());
        assert!(!run.error().contains("unknown"), "{}", run.error());
        assert!(beside(&taken) == names && contents(&solve.folder) == bytes, "{}", taken.display());
        same(&open, &run.status());
    }

    // A text that nothing holds stays with the open solve. An opening beside it waits instead until it may be taken.
    if !openings::beside() {
        let draft = run.draft();
        let reason = run.keeps(asked(), &solve.folder, &place);
        assert!(reason.contains(CONFIRMATION_REQUIRED) && reason.contains("unsaved documents (1)"), "{reason}");
        run.drafted(&draft);
        run.discard(&draft);
    }
    let answer = run.request(asked());
    assert_eq!(told(&answer).0 as usize, kept);
    run.close();
    // The solve that was open closed as it was.
    same_state(&open, &run.resume_plain(&tmp.0.join("open")));
    run.close();
}

/// Never 3: the texts that the last exit kept with the solve come along, unsaved as they were, and so do the times.
#[test]
pub fn a_rescue_brings_the_texts_that_no_file_holds() {
    for puzzle in ["jumble-off", "jumble-on"] {
        let tmp = Temp::new(&format!("rescue-texts-{puzzle}"));
        let (folder, place) = (tmp.0.join("solve"), tmp.0.join("rescued"));
        let run = Run::new();
        if puzzle == "jumble-on" {
            run.jumble(&folder);
        } else {
            run.create(&folder);
        }
        run.key();
        run.key();
        let draft = run.draft();
        run.close();
        let steps = posts(&folder).len();
        let mut journal = fs::read(folder.join("journal")).unwrap();
        // The last step: only its opening's epoch and what an exit writes may come behind it.
        let (mut at_last, mut offset) = (0, 0);
        for payload in scan(&journal).payloads {
            if json::parse(&payload).unwrap().get("transaction").is_some() {
                at_last = offset;
            }
            offset += payload.len() + FRAMING;
        }
        journal[at_last + 30] ^= 1;
        fs::write(folder.join("journal"), journal).unwrap();
        let before = contents(&folder);
        let answer = run.request(rescue(&folder, &place, steps - 1));
        assert_eq!(told(&answer).1, 1, "{puzzle}: {}", told(&answer).3);
        assert_eq!(at(&answer, "drafts/back"), &Value::Array(vec![text(&draft)]), "{puzzle}");
        assert_eq!(at(&answer, "drafts/unread"), &Value::Null, "{puzzle}");
        run.drafted(&draft);
        assert_eq!(notes(&place).len(), steps - 1, "{puzzle}: a time of a step is lost, or one of a lost step stays");
        run.close();
        run.resume(&place);
        run.drafted(&draft);
        run.discard(&draft);
        run.close();
        assert!(contents(&folder) == before, "{puzzle}: the damaged solve changed");
    }
}

/// Never 3: a picture that only the session holds, for a cell of a notebook that no file has, comes along with the text. So
/// does what says that the solve came from 0.4.
#[test]
pub fn a_rescue_brings_the_pictures_and_the_import_that_the_solve_came_from() {
    let tmp = Temp::new("rescue-pictures");
    let (folder, place) = (tmp.0.join("solve"), tmp.0.join("rescued"));
    let run = Run::new();
    run.create(&folder);
    run.key();
    run.key();
    let (id, picture) = ("untitled-1", b"a picture".to_vec());
    let digest = c600_digest::sha256_hex(&picture);
    let notebook = format!(
        "{{\"format\":\"600-cell-notebook-1\",\"title\":\"n\",\"cells\":[\n{{\"id\":\"a\",\"kind\":\"picture\",\
         \"name\":\"ring.png\",\"sha256\":\"{digest}\",\"bytes\":{},\"caption\":\"\"}}\n],\"unknown\":{{}}}}\n",
        picture.len()
    );
    run.invoke("file.document.new", json::object([("kind", text("notebook"))]));
    let e = run.expected(Some(id));
    let edit = |p, n, size: &mut u32| unsafe {
        m6h_edit_document_on(run.0, e.as_ptr(), e.len(), notebook.as_ptr(), notebook.len(), p, n, size)
    };
    assert_eq!(at(&json::parse(read(edit).as_bytes()).unwrap(), "document"), &text(id));
    let pictures = Path::new(SAVES).join("pictures");
    fs::create_dir_all(folder.join(&pictures)).unwrap();
    fs::write(folder.join(&pictures).join(&digest), &picture).unwrap();
    run.close();
    fs::write(folder.join("active"), b"where it came from").unwrap();
    let kept = posts(&folder).len() - 1;
    let mut journal = fs::read(folder.join("journal")).unwrap();
    let (mut at_last, mut offset) = (0, 0);
    for payload in scan(&journal).payloads {
        if json::parse(&payload).unwrap().get("transaction").is_some() {
            at_last = offset;
        }
        offset += payload.len() + FRAMING;
    }
    journal[at_last + 30] ^= 1;
    fs::write(folder.join("journal"), journal).unwrap();
    let before = contents(&folder);
    run.request(rescue(&folder, &place, kept));
    for again in [false, true] {
        if again {
            run.close();
            run.resume_plain(&place);
        }
        run.ok(unsafe { m6h_document(run.0, id.as_ptr(), id.len()) });
        assert_eq!(at(&run.answer(), "contents"), &text(&notebook), "opened again: {again}");
        assert_eq!(fs::read(place.join(&pictures).join(&digest)).unwrap(), picture, "opened again: {again}");
        assert_eq!(fs::read(place.join("active")).unwrap(), b"where it came from");
    }
    run.discard(id);
    run.close();
    assert!(contents(&folder) == before, "the damaged solve changed");
}

/// The start of a rescued solve is not undone: it has no copy of a solve before it, whether there was one or not. The reason
/// says that, and names no restart where there was none.
#[test]
fn the_undo_over_the_start_of_a_rescued_solve_says_why_it_cannot() {
    for earlier in [false, true] {
        let tmp = Temp::new(&format!("rescue-start-{earlier}"));
        let run = Run::new();
        if earlier {
            run.create(&tmp.0.join("earlier"));
        }
        let solve = Solve::new(&run, &tmp.0.join("solve"));
        let (kept, place) = (solve.posts.len() - 1, tmp.0.join("rescued"));
        solve.write(&solve.damaged(solve.frame_of(kept as u64 + 1), 30));
        run.request(rescue(&solve.folder, &place, kept));
        let key = || (0..=kept).find_map(|_| run.pressed("Ctrl+KeyZ").err()).expect("the undo left the solve");
        let why = key();
        let stands = run.status();
        assert_eq!(at(&stands, "undo_leaves_to"), &Value::Null);
        for again in [false, true] {
            if again {
                run.close();
                run.resume_plain(&place);
            }
            let all = contents(&tmp.0);
            let why = [why.clone(), key(), {
                let undo = [("hint", at(&run.status(), "mechanical/undo").clone()), ("confirm", Value::Bool(true))];
                assert_eq!(run.send(request("session.undo", json::object(undo))), M6H_E_SESSION);
                run.error()
            }];
            assert!(contents(&tmp.0) == all, "the undo that was refused wrote");
            for why in why {
                assert!(why.contains("no recovery point of an earlier solve") && !why.contains("restart"), "{why}");
            }
        }
        same(&stands, &run.status());
        run.close();
    }
}

/// Never 1, 6 and 8: whatever happens at a step of the rescue, and wherever the program stops.
#[test]
fn every_step_of_a_rescue() {
    std::thread::scope(|all| {
        for part in 0..4 {
            all.spawn(move || walk_a_rescue(part));
        }
    });
}

/// Every fourth step of it.
fn walk_a_rescue(part: usize) {
    let tmp = Temp::new(&format!("rescue-walk-{part}"));
    let folder = tmp.0.join("old/solve");
    fs::create_dir(tmp.0.join("old")).unwrap();
    let run = Run::new();
    // A short solve: it has one object, and what an exit writes.
    run.create(&folder);
    run.key();
    run.key();
    run.close();
    let steps = posts(&folder);
    let kept = steps.len() - 1;
    let mut journal = fs::read(folder.join("journal")).unwrap();
    let end = journal.len() - 45;
    journal[end] ^= 1;
    fs::write(folder.join("journal"), journal).unwrap();
    let before = contents(&folder);
    let place = tmp.0.join("above/rescued");
    drop(run);
    // The fake core keeps every frame that it prepared, so the walk goes on with new hosts from time to time.
    let hosts = || std::cell::RefCell::new((Run::new(), Run::new()));
    let (hosts, runs) = (std::rc::Rc::new(hosts()), std::cell::Cell::new(0));
    let rivals = hosts.clone();
    walk::Walk {
        prepare: &|| {
            let _ = fs::remove_dir_all(tmp.0.join("above"));
            fs::create_dir(tmp.0.join("above")).unwrap();
            runs.set(runs.get() + 1);
            if runs.get() % 25 == 0 {
                hosts.replace((Run::new(), Run::new()));
            }
        },
        make: &|| {
            let run = &hosts.borrow().0;
            if run.send(rescue(&folder, &place, kept)) != M6H_OK {
                return Err(run.error());
            }
            assert_eq!(at(&run.answer(), "revision/digest"), &text(&steps[kept - 1]));
            run.close();
            Ok(())
        },
        rival: std::rc::Rc::new(move |place| rivals.borrow().1.shortly("session.new", new_args(place))),
        opens: &|place| {
            hosts.borrow().1.shortly("session.resume", json::object([("session", path(place)), ("menu", menu())]))
        },
        still: &|what| assert!(contents(&folder) == before, "{what}: the damaged solve changed"),
        nested: true,
        steps: "Barrier 4, Check 4, File 10, Folder 4, Open 1, Publish 1, Sync 10, Write 10",
        part: (part, 4),
    }
    .walk();
}

/// Never 1 and 6: a disk that becomes full at any write of the rescue is named, and leaves no new solve.
#[test]
fn a_full_disk_is_named_by_a_rescue() {
    let tmp = Temp::new("rescue-full");
    let run = Run::new();
    let solve = Solve::new(&run, &tmp.0.join("solve"));
    let kept = solve.posts.len() - 1;
    solve.write(&solve.damaged(solve.frame_of(kept as u64 + 1), 30));
    let place = tmp.0.join("rescued");
    for from in 1.. {
        let (names, bytes) = (beside(&place), contents(&solve.folder));
        let mut code = M6H_OK;
        let writes = on_a_full_disk(from, || code = run.send(rescue(&solve.folder, &place, kept)));
        assert!(contents(&solve.folder) == bytes, "write {from}: the damaged solve changed");
        if code == M6H_OK {
            assert!(writes < from && from > 5, "write {from} of {writes} was not told");
            run.close();
            break;
        }
        told_as_full(&run, &format!("write {from}"), place.exists());
        if place.exists() {
            // It was published and not opened: a whole solve.
            run.resume_plain(&place);
            run.close();
            assert_eq!(posts(&place), solve.posts[..kept]);
            fs::remove_dir_all(&place).unwrap();
        }
        assert_eq!(beside(&place), names, "write {from}");
    }
}

/// A question about a solve, which an opening found to be damaged, names the steps that are whole when it is asked: one whose
/// object went since is none.
#[test]
fn a_question_names_no_step_whose_object_went_since() {
    let tmp = Temp::new("rescue-object-went");
    let run = Run::new();
    let solve = Solve::new(&run, &tmp.0.join("solve"));
    let objects = solve.folder.join("objects");
    let names: Vec<String> =
        fs::read_dir(&objects).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    let cited = |payload: &Vec<u8>| {
        let record = String::from_utf8(payload.clone()).unwrap();
        names.iter().find(|name| record.contains(&format!("{{\"object\":\"{name}\"}}"))).cloned()
    };
    // Behind the two first records, without which nothing is whole.
    let object = scan(&solve.journal).payloads.iter().skip(2).find_map(cited).unwrap();
    let all = solve.posts.len();
    solve.write(&solve.damaged(solve.frame_of(all as u64), 30));
    assert_eq!(run.send(resume_of(&solve.folder)), M6H_E_SESSION);
    let asked = |request: Value| at(&run.request(request), "whole").canonical();
    let inspected = || asked(json::object([("inspect", path(&solve.folder))]));
    let question = || asked(json::object([("inspect", path(&solve.folder)), ("whole", Value::Bool(true))]));
    let before = question();
    assert_eq!(before, inspected());
    fs::remove_file(objects.join(object)).unwrap();
    let now = question();
    assert_ne!(now, before);
    assert_eq!(now, inspected());
}

/// The same as the window asks for it: made beside the open solve on the worker, and taken by a frame.
mod beside_the_open_solve {
    use crate::openings::Beside;

    over_the_worker! {
        a_rescued_solve_has_the_whole_steps_before_the_damage_and_no_other
        a_step_without_its_object_is_not_whole
        a_rescue_needs_the_solvers_yes_to_the_steps_that_stay
        a_rescued_solve_keeps_its_closed_locks_or_says_that_it_cannot
        a_rescue_that_does_not_start_leaves_nothing_and_says_so
        a_rescue_brings_the_texts_that_no_file_holds
        a_rescue_brings_the_pictures_and_the_import_that_the_solve_came_from
    }
}
