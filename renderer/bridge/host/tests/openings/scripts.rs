//! The solver's own scripts in a practice copy (wiring round 2, W4): what must never happen.
//!
//! 1. A change of a script in the copy is in the solver's file, or in what the program knows of the solver's texts.
//! 2. A script that is the solver's own is a stranger's in the copy, or one that is a stranger's is the solver's own.
//! 3. A copy that somebody else made says whose a text is here.
//! 4. A script, a version that is active or a text without a file stays behind and the answer does not say so.
//! 5. A name of the copy means another script than in the solve.
//! 6. The window's thread reads the files of the scripts or their record.
//! 7. A copy is opened that has not all of them, or a stop between two of them leaves something.
//!
//! What a name of the box means: the layer's `tests/things.rs`. The folders of the copy: the session's `tests/shelves.rs`. What
//! its record knows: the tests of `c600_overlay::record`.

use super::customised::{account, count, object, told};
use super::practice::{back, copy};
use super::things::taking;
use super::*;
use c600_digest::sha256_hex;
use c600_overlay::RECORD;
use c600_session::documents::COPIED;
use c600_shell_host::programs::{m6h_known_text, m6h_program_text};

const MINE: &str = "// mine\n";
const THEIRS: &str = "// theirs\n";
const LATER: &str = "// mine, later\n";
/// The window's file with the versions that are active.
const VERSIONS: &str = "scripts.json";

/// Two active versions, and three sets of values for the controls of one.
const KEPT: &str = r#"{"active": [{"module": "a"}, {"module": "b"}], "format": "magic600-solve-scripts", "key": null,
  "sets": {"tool.a.go": [{"name": "one", "values": [1]}, {"name": "two", "values": [2]}], "tool.b.go": [{"name": "x", "values": []}]}, "version": 1}"#;

impl Run {
    /// The text of the editor's field is `contents` and came by `route`.
    fn came(&self, contents: &str, route: &str) {
        let digest = sha256_hex(contents.as_bytes());
        self.ok(unsafe {
            m6h_program_text(self.0, digest.as_ptr(), digest.len(), route.as_ptr(), route.len(), ptr::null(), 0)
        });
    }

    /// Whose `contents` is, as the host knows it.
    fn class(&self, contents: &str) -> String {
        let digest = sha256_hex(contents.as_bytes());
        self.ok(unsafe { m6h_known_text(self.0, digest.as_ptr(), digest.len()) });
        at(&self.answer(), "author").as_str().unwrap().to_owned()
    }

    pub(super) fn open_script(&self, file: &str) -> String {
        let opened = self.finished("file.document.open", json::object([("file", text(file))]));
        at(&opened, "document/document").as_str().unwrap().to_owned()
    }

    /// Writes `contents` into the open script `id`, as the solver types it.
    fn types(&self, id: &str, contents: &str) {
        self.came(contents, "typed");
        let on = self.expected(Some(id));
        read(|p, n, size| unsafe {
            m6h_edit_document_on(self.0, on.as_ptr(), on.len(), contents.as_ptr(), contents.len(), p, n, size)
        });
    }

    /// A new script of the solver's with `contents`, saved as `file`.
    fn writes(&self, file: &str, contents: &str) -> String {
        // The text before in the field is another script's.
        self.came("", "typed");
        let made = self.finished("file.document.new", json::object([("kind", text("script"))]));
        let id = at(&made, "document/document").as_str().unwrap().to_owned();
        self.types(&id, contents);
        self.finished("file.document.save_as", json::object([("document", text(&id)), ("destination", text(file))]));
        id
    }

    fn contents(&self, id: &str) -> String {
        self.ok(unsafe { m6h_document(self.0, id.as_ptr(), id.len()) });
        at(&self.answer(), "contents").as_str().unwrap().to_owned()
    }

    fn folders(&self) -> Value {
        self.ok(unsafe { m6h_documents(self.0) });
        at(&self.answer(), "folders").clone()
    }
}

/// A start with the customisations in `user` and a solve that has an own script and a stranger's from the folder `tools`.
fn with_scripts(tmp: &Temp) -> (Run, PathBuf) {
    let (user, tools) = (tmp.0.join("user"), tmp.0.join("tools"));
    fs::create_dir_all(&user).unwrap();
    fs::create_dir_all(tools.join("deep")).unwrap();
    fs::write(tools.join("deep/theirs.6cs"), THEIRS).unwrap();
    let run = Run::customised(&user, false);
    run.create(&tmp.0.join("solve"));
    run.open_folder(&tools);
    run.writes("tools/mine.6cs", MINE);
    run.open_script("tools/deep/theirs.6cs");
    run.came(THEIRS, "opened");
    assert_eq!((run.class(MINE), run.class(THEIRS)), ("own".to_owned(), "imported".to_owned()));
    (run, user)
}

/// What the record of the account says once all is written.
fn record(user: &Path) -> Vec<u8> {
    fs::read(user.join(RECORD)).unwrap_or_default()
}

/// What the answer says of `kind`: how many stay, their names and the reason.
fn stays(answer: &Value, kind: &str) -> (i64, Vec<String>, String) {
    let one = told(answer, "stayed", kind).unwrap_or_else(|| panic!("nothing of {kind} in {}", answer.canonical()));
    let names = at(&one, "names").as_array().unwrap().iter().map(|name| name.as_str().unwrap().to_owned()).collect();
    (at(&one, "count").as_i64().unwrap(), names, at(&one, "reason").as_str().unwrap().to_owned())
}

/// Never 1, 2 and 5, by the direct call and over the worker, also when the copy is opened by itself later.
#[test]
fn the_scripts_of_a_copy_are_its_own() {
    for worker in [false, true] {
        let tmp = Temp::new("scripts");
        let (run, user) = with_scripts(&tmp);
        fs::write(tmp.0.join("solve").join(VERSIONS), KEPT).unwrap();
        let _worker = worker.then(Beside::on);
        let folder = tmp.0.join("copy");
        let answer = run.request(copy(&folder, false));
        let counts = ["script", "active_script", "control_values"].map(|kind| count(&answer, "came", kind));
        assert_eq!((counts, at(&answer, "things/stayed")), ([2, 2, 3], &Value::Array(vec![])));
        assert_eq!(fs::read_to_string(folder.join(VERSIONS)).unwrap(), KEPT);
        assert_eq!((run.class(MINE), run.class(THEIRS)), ("own".to_owned(), "imported".to_owned()));
        let id = run.open_script("tools/mine.6cs");
        assert_eq!((run.contents(&id).as_str(), run.folders()), (MINE, Value::Array(vec![text("tools")])));
        // The solver's own folder is another one here.
        run.open_folder(&tmp.0.join("tools"));
        assert_eq!(run.folders().as_array().unwrap().len(), 2);
        run.came(MINE, "opened");
        run.types(&id, LATER);
        run.finished("file.document.save", json::object([("document", text(&id))]));
        let theirs = run.open_script("tools/deep/theirs.6cs");
        assert_eq!(run.contents(&theirs), THEIRS);
        let of = |place: &Path, name: &str| fs::read_to_string(place.join("tools").join(name)).unwrap();
        assert_eq!((of(&tmp.0, "mine.6cs"), of(&folder.join(COPIED), "mine.6cs")), (MINE.into(), LATER.into()));

        run.request(back(&run.status()));
        assert_eq!(run.class(MINE), "own");
        assert_eq!(run.class(LATER), "imported", "what was typed in the copy is no text of the solve");
        run.close();
        drop(run);
        assert!(!String::from_utf8(record(&user)).unwrap().contains(&sha256_hex(LATER.as_bytes())));

        // Another start of the program.
        let run = Run::customised(&user, false);
        let had = account(&user);
        run.resume(&folder);
        let classes = [MINE, LATER, THEIRS].map(|contents| run.class(contents));
        assert_eq!(classes, ["own", "own", "imported"]);
        let id = run.open_script("tools/mine.6cs");
        assert_eq!(run.contents(&id), LATER);
        run.close();
        drop(run);
        assert_eq!(account(&user), had, "the account has something of the copy");
        assert_eq!(of(&tmp.0, "mine.6cs"), MINE);
    }
}

/// Never 1 and 2 when the program is killed while the solver types in the copy: the text comes back there, unsaved and the
/// solver's own, and neither the solve, nor the solver's file, nor the account has any of it.
#[test]
fn what_is_typed_in_a_copy_outlives_a_kill() {
    let tmp = Temp::new("scripts-killed");
    let (run, user) = with_scripts(&tmp);
    let (folder, killed) = (tmp.0.join("copy"), tmp.0.join("killed"));
    run.request(copy(&folder, false));
    let (solve, before) = (tmp.0.join("solve"), contents(&tmp.0.join("solve")));
    let id = run.open_script("tools/mine.6cs");
    run.came(MINE, "opened");
    run.types(&id, LATER);
    run.kept(&folder);
    let digest = sha256_hex(LATER.as_bytes());
    let knows = |place: &Path| String::from_utf8(record(place)).unwrap().contains(&digest);
    let end = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !knows(&folder) {
        assert!(std::time::Instant::now() < end, "the copy does not say whose the text is");
        run.ok(unsafe { m6h_pump(run.0) });
    }
    kill(&folder, &killed);
    assert!(contents(&solve) == before, "the solve has something of the copy");
    run.discard(&id);
    run.request(back(&run.status()));
    run.close();
    drop(run);
    fs::remove_dir_all(&folder).unwrap();
    fs::rename(&killed, &folder).unwrap();

    let had = account(&user);
    let run = Run::customised(&user, false);
    run.resume(&folder);
    run.ok(unsafe { m6h_documents(run.0) });
    let told = run.answer();
    let [script] = at(&told, "documents").as_array().unwrap() else { panic!("{}", told.canonical()) };
    assert_eq!((at(script, "dirty"), at(&told, "keeping")), (&Value::Bool(true), &Value::Null), "{}", told.canonical());
    let id = at(script, "document").as_str().unwrap();
    assert_eq!(
        (run.contents(id).as_str(), run.class(LATER).as_str(), run.class(THEIRS).as_str()),
        (LATER, "own", "imported")
    );
    let of = |place: &Path| fs::read_to_string(place.join("tools/mine.6cs")).unwrap();
    assert_eq!((of(&tmp.0), of(&folder.join(COPIED))), (MINE.into(), MINE.into()));
    run.finished("file.document.save", json::object([("document", text(id))]));
    assert_eq!((of(&tmp.0), of(&folder.join(COPIED))), (MINE.into(), LATER.into()));
    run.close();
    drop(run);
    assert!(account(&user) == had && !knows(&user), "the account has something of the copy");
}

/// Never 4.
#[test]
fn what_stays_of_the_scripts_is_told() {
    let tmp = Temp::new("scripts-told");
    let (run, _) = with_scripts(&tmp);
    let (gone, solve) = (tmp.0.join("gone"), tmp.0.join("solve"));
    fs::create_dir(&gone).unwrap();
    run.open_folder(&gone);
    run.writes("gone/one.6cs", "// one\n");
    run.writes("gone/two.6cs", "// two\n");
    run.writes("tools/away.6cs", "// away\n");
    let typed = run.writes("tools/typed.6cs", "// as it was saved\n");
    run.types(&typed, "// as it was typed\n");
    let made = run.finished("file.document.new", json::object([("kind", text("script"))]));
    let untitled = at(&made, "document/document").as_str().unwrap().to_owned();
    // Windows takes the files and leaves the folder itself, which the program holds open.
    assert!(fs::remove_dir_all(&gone).is_ok() || cfg!(windows));
    assert!(!gone.join("one.6cs").exists() && !gone.join("two.6cs").exists());
    fs::remove_file(tmp.0.join("tools/away.6cs")).unwrap();
    fs::write(solve.join(VERSIONS), "{").unwrap();

    let folder = tmp.0.join("copy");
    let answer = run.request(copy(&folder, true));
    assert_eq!((count(&answer, "came", "script"), count(&answer, "came", "active_script")), (3, 0));
    let stayed = at(&answer, "things/stayed").as_array().unwrap();
    let scripts: Vec<_> = stayed.iter().filter(|one| at(one, "kind") == &text("script")).collect();
    let names = scripts.iter().flat_map(|one| at(one, "names").as_array().unwrap());
    let mut names: Vec<_> = names.map(|name| name.as_str().unwrap()).collect();
    names.sort_unstable();
    assert_eq!(names, ["gone/one.6cs", "gone/two.6cs", "tools/away.6cs"]);
    assert!(scripts.iter().all(|one| at(one, "reason") == &text("unusable")), "{}", answer.canonical());
    assert_eq!(stays(&answer, "active_script"), (0, vec![], "unusable".into()));
    assert_eq!(stays(&answer, "unsaved_script"), (1, vec!["tools/typed.6cs".into()], "of_the_solve".into()));
    assert_eq!(stays(&answer, "untitled_script"), (1, vec![untitled], "of_the_solve".into()));
    assert!(!folder.join(VERSIONS).exists());
    let saved = fs::read_to_string(folder.join(COPIED).join("tools/typed.6cs")).unwrap();
    assert_eq!(saved, "// as it was saved\n");

    // The solver leaves them out.
    fs::write(solve.join(VERSIONS), KEPT).unwrap();
    let folder = tmp.0.join("without");
    let answer = run.request(taking(&folder, true, object(r#"{"scripts": false}"#)));
    for (kind, n) in [("script", 6), ("active_script", 2), ("control_values", 3), ("untitled_script", 1)] {
        assert_eq!(count(&answer, "came", kind), 0);
        assert_eq!(stays(&answer, kind), (n, vec![], "left_out".into()), "{kind}");
    }
    assert!([COPIED, VERSIONS, RECORD].iter().all(|name| !folder.join(name).exists()));
}

/// Never 2: when nothing tells whose a script is, it does not come as a stranger's.
#[test]
fn a_script_of_nobody_stays() {
    let tmp = Temp::new("scripts-nobody");
    let (run, user) = with_scripts(&tmp);
    run.close();
    drop(run);
    fs::write(tmp.0.join("solve").join(VERSIONS), KEPT).unwrap();
    let written = record(&user);
    assert!(!written.is_empty());
    fs::remove_file(user.join(RECORD)).unwrap();
    fs::create_dir(user.join(RECORD)).unwrap();
    for named in [true, false] {
        // Without an account nothing tells it either.
        let run = if named { Run::customised(&user, false) } else { Run::new() };
        run.resume(&tmp.0.join("solve"));
        let folder = tmp.0.join(format!("copy {named}"));
        let answer = run.request(copy(&folder, true));
        let scripts = (2, vec!["tools/deep/theirs.6cs".to_owned(), "tools/mine.6cs".to_owned()], "unusable".to_owned());
        assert_eq!(stays(&answer, "script"), scripts);
        assert_eq!(stays(&answer, "active_script"), (2, vec![], "unusable".into()));
        assert!([COPIED, VERSIONS, RECORD].iter().all(|name| !folder.join(name).exists()));
        run.close();
    }
    fs::remove_dir(user.join(RECORD)).unwrap();
    fs::write(user.join(RECORD), written).unwrap();
    let run = Run::customised(&user, false);
    run.resume(&tmp.0.join("solve"));
    assert_eq!(count(&run.request(copy(&tmp.0.join("whole"), false)), "came", "script"), 2);
    assert_eq!(run.class(MINE), "own");
}

/// Never 3.
#[test]
fn a_copy_that_somebody_else_made_tells_nothing_of_the_solver() {
    let tmp = Temp::new("scripts-stranger");
    let (run, _) = with_scripts(&tmp);
    let folder = tmp.0.join("copy");
    run.request(copy(&folder, true));
    run.close();
    drop(run);
    let other = tmp.0.join("another user");
    fs::create_dir(&other).unwrap();
    let run = Run::customised(&other, false);
    run.resume(&folder);
    assert_eq!((run.class(MINE), run.class(THEIRS)), ("imported".to_owned(), "imported".to_owned()));
    let id = run.open_script("tools/mine.6cs");
    assert_eq!(run.contents(&id), MINE);
    run.close();
    assert!(!other.join(RECORD).exists());
}

/// Never 2 and 6: the worker stands still before it reads, and the solver saves another text of the script meanwhile.
#[test]
fn a_script_that_is_saved_meanwhile_is_the_solvers_in_the_copy_too() {
    let tmp = Temp::new("scripts-moment");
    let (run, _) = with_scripts(&tmp);
    let hand = Hand::on(&run);
    let folder = tmp.0.join("copy");
    let job = hand.hold(&run, &copy(&folder, false), OpeningStep::Reading);
    assert!(!folder.exists());
    let id = run.open_script("tools/mine.6cs");
    run.came(MINE, "opened");
    run.types(&id, LATER);
    run.finished("file.document.save", json::object([("document", text(&id))]));
    hand.go();
    run.stands();
    run.ok(run.enters(job));
    let id = run.open_script("tools/mine.6cs");
    assert_eq!((run.contents(&id).as_str(), run.class(LATER).as_str()), (LATER, "own"));
}

/// Never 7.
#[test]
fn a_copy_that_lacks_a_script_is_not_made_and_a_stop_between_two_leaves_nothing() {
    let tmp = Temp::new("scripts-part");
    let (run, _) = with_scripts(&tmp);
    let (hand, folder) = (Hand::on(&run), tmp.0.join("copy"));
    let (solve, open) = (contents(&tmp.0.join("solve")), run.status());
    let whole = run.opens(&copy(&folder, true));
    run.stands();
    let steps: Vec<_> = hand.seen().into_iter().map(|(step, _)| step).collect();
    run.stop(whole);
    run.ends(whole);
    // The first copy gives the account its name, which stays.
    let all = contents(&tmp.0);
    assert!(contents(&tmp.0.join("solve")) == solve);
    let scripts = [OpeningStep::Script(0), OpeningStep::Script(1)];
    assert_eq!(
        steps.iter().filter(|step| matches!(step, OpeningStep::Script(_))).collect::<Vec<_>>(),
        [&scripts[0], &scripts[1]]
    );
    for step in scripts {
        let job = hand.hold(&run, &copy(&folder, true), step);
        assert!(run.stop(job));
        assert_eq!(code(&run.ends(job)), Some(BY_USER));
        assert!(!hand.after_the_stop().iter().any(|step| matches!(step, OpeningStep::Script(_))), "{step:?}");
        assert!(contents(&tmp.0) == all, "stopped at {step:?}: something is left");
    }

    // Another program takes a script out of the folder that the copy is built in.
    let last = steps.iter().rposition(|step| *step == OpeningStep::Done).unwrap() - 1;
    let job = hand.hold(&run, &copy(&folder, true), steps[last]);
    let scripts =
        contents(&tmp.0).into_keys().filter(|file| file.ends_with("files/tools/mine.6cs")).collect::<Vec<_>>();
    assert_eq!(scripts.len(), 1, "{scripts:?}");
    fs::remove_file(tmp.0.join(&scripts[0])).unwrap();
    hand.go();
    assert_eq!(at(&run.ends(job), "outcome"), &text("refused"));
    assert_ne!(run.take(job), M6H_OK);
    assert!(run.error().contains("it does not open with the solver's scripts"), "{}", run.error());
    assert!(!folder.exists());
    same(&open, &run.status());
}

/// Never 2: the file has the text that the solver typed, and the program has not heard yet that it is saved, so no record
/// knows the text.
#[test]
fn a_text_that_is_being_saved_is_the_solvers_in_the_copy_too() {
    let tmp = Temp::new("scripts-saving");
    let (run, _) = with_scripts(&tmp);
    // The text before in the field was a stranger's.
    run.came("", "typed");
    run.came(LATER, "typed");
    fs::write(tmp.0.join("tools/mine.6cs"), LATER).unwrap();
    run.request(copy(&tmp.0.join("copy"), false));
    assert_eq!([LATER, THEIRS].map(|contents| run.class(contents)), ["own", "imported"]);
}
