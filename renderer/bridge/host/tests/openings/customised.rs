//! The customisations of a practice copy, which are its own (wiring round 2, W4): what must never happen.
//!
//! 1. A change of the keys, the layouts, the appearance or the own modules in a copy is in the solve, or in the account.
//! 2. The copy opens with other ones than the solve had at the request, and the answer does not say so.
//! 3. What was prepared over the customisations of one of them is written over those of the other.
//! 4. The solve is left without the solver's own customisations, whichever way the copy is left.
//! 5. A copy whose customisations cannot be told is opened with those of the account, which it would then change.

use super::practice::{back, copy, number};
use super::*;
use c600_overlay::{FILE, LOCK, MODULES, USES, USES_LOCK, VERSIONS};
use c600_shell_host::overlay::{
    m6h_overlay_commit, m6h_overlay_copies, m6h_overlay_lay, m6h_overlay_open, m6h_overlay_preview, m6h_overlay_state,
    m6h_overlay_undo,
};
use sample::{FULL, PRODUCT};

#[path = "../../../../../rust/c600-overlay/tests/common/mod.rs"]
mod sample;

/// The one key that [`FULL`] gives to this row, and another one.
const TOGGLE: (&str, &str) = ("display.frame.toggle", "Ctrl+Shift+KeyF");
const F8: &str = r#"{"format": "magic600-overlay", "version": 1,
  "keymap": [{"key": "F8", "context": "global", "command": "display.frame.toggle"}]}"#;

pub(super) fn object(text: &str) -> Value {
    json::parse(text.as_bytes()).unwrap()
}

/// Every file of the account but the locks. What was used of the lessons stands there without the open solves, since a solve
/// that makes room for a copy of it ends in that list.
pub(super) fn account(user: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    let mut all = contents(user);
    all.retain(|place, _| !place.ends_with(LOCK) && !place.ends_with(USES_LOCK));
    if let Some(uses) = all.get_mut(&user.join(USES)) {
        let Ok(Value::Object(mut fields)) = json::parse(uses) else { panic!("the list is damaged") };
        fields.insert("open".into(), Value::Array(vec![]));
        *uses = Value::Object(fields).canonical().into_bytes();
    }
    all
}

impl Run {
    /// A start of the program with the customisations in `user`.
    pub(super) fn customised(user: &Path, safe_mode: bool) -> Run {
        let run = Run::new();
        let user = user.to_str().unwrap();
        run.ok(unsafe { m6h_overlay_open(run.0, user.as_ptr(), user.len(), u32::from(safe_mode)) });
        run.ok(unsafe { m6h_overlay_lay(run.0, PRODUCT.as_ptr(), PRODUCT.len()) });
        run
    }

    pub(super) fn customisations(&self) -> Value {
        self.ok(unsafe { m6h_overlay_state(self.0) });
        self.answer()
    }

    fn keys_of(&self, row: &str) -> Vec<String> {
        self.ok(unsafe { m6h_palette(self.0) });
        let answer = self.answer();
        let entry = at(&answer, "entries").as_array().unwrap().iter().find(|entry| at(entry, "row") == &text(row));
        at(entry.unwrap(), "keys").as_array().unwrap().iter().map(|key| key.as_str().unwrap().to_owned()).collect()
    }

    fn preview(&self, overlay: &str) -> u64 {
        let mut id = 0;
        self.ok(unsafe { m6h_overlay_preview(self.0, overlay.as_ptr(), overlay.len(), &mut id) });
        id
    }

    fn change(&self, overlay: &str) {
        let id = self.preview(overlay);
        self.ok(unsafe { m6h_overlay_commit(self.0, id) });
    }

    /// Asks about the own modules, and waits for the answer.
    pub(super) fn modules(&self, request: &[(&'static str, &str)]) -> Value {
        let call = |request: &str| {
            self.ok(unsafe { m6h_overlay_copies(self.0, request.as_ptr(), request.len()) });
            self.answer()
        };
        let request = Value::Object(request.iter().map(|(name, word)| ((*name).to_owned(), text(word))).collect());
        let number = at(&call(&request.canonical()), "number").clone();
        for _ in 0..20_000 {
            let told = call(r#"{"do":"take"}"#);
            if at(&told, "number") == &number {
                assert_eq!(at(&told, "refused"), &Value::Null, "{}", told.canonical());
                return at(&told, "answer").clone();
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("no answer to {}", request.canonical())
    }

    /// The own modules that the program has in the place of shipped ones, as a script of the session finds them.
    fn standing(&self) -> Value {
        let asked = r#"{"do":"stands"}"#;
        self.ok(unsafe { m6h_overlay_copies(self.0, asked.as_ptr(), asked.len()) });
        self.answer()
    }

    /// The digests of the own modules that the program lists.
    pub(super) fn own_modules(&self) -> Vec<String> {
        let list = self.modules(&[("do", "list")]);
        let copies = at(&list, "copies").as_array().unwrap().iter();
        copies.map(|one| at(one, "name").as_str().unwrap().to_owned()).collect()
    }
}

/// What the answer says of `kind`.
pub(super) fn told(answer: &Value, of: &str, kind: &str) -> Option<Value> {
    at(answer, &format!("things/{of}")).as_array().unwrap().iter().find(|one| at(one, "kind") == &text(kind)).cloned()
}

pub(super) fn count(answer: &Value, of: &str, kind: &str) -> i64 {
    told(answer, of, kind).map_or(0, |one| at(&one, "count").as_i64().unwrap())
}

/// Never 1, 2 and 4, by the direct call and over the worker.
#[test]
fn a_change_in_a_copy_stays_in_the_copy() {
    for worker in [false, true] {
        let tmp = Temp::new("customised");
        let user = tmp.0.join("user");
        fs::create_dir(&user).unwrap();
        fs::write(user.join(FILE), FULL).unwrap();
        let run = Run::customised(&user, false);
        run.create(&tmp.0.join("solve"));
        let (module, _) = (run.modules(&[("do", "copy"), ("module", "words")]), run.customisations());
        let solve = run.customisations();
        assert_eq!((at(&solve, "overlay"), at(&solve, "practice")), (&object(FULL), &Value::Bool(false)));
        assert!(run.keys_of(TOGGLE.0).contains(&TOGGLE.1.to_owned()));
        let had = account(&user);

        let _worker = worker.then(Beside::on);
        let folder = tmp.0.join("copy");
        let answer = run.request(copy(&folder, false));
        let counts = ["key_binding", "named_layout", "theme", "own_module"].map(|kind| count(&answer, "came", kind));
        assert_eq!((counts, at(&answer, "things/stayed")), ([3, 1, 7, 1], &Value::Array(vec![])));
        assert!(run.keys_of(TOGGLE.0).contains(&TOGGLE.1.to_owned()), "the keys are there with the first press");
        let now = run.customisations();
        assert_eq!((at(&now, "overlay"), at(&now, "digest")), (at(&solve, "overlay"), at(&solve, "digest")));
        assert_eq!((at(&now, "file"), at(&now, "practice")), (&text("used"), &Value::Bool(true)));
        assert_ne!(at(&now, "applied"), &Value::Null, "the window takes them over");
        assert_eq!(run.own_modules(), [at(&module, "digest").as_str().unwrap()]);

        // Nothing is before the copy's first version, and its changes are its own.
        assert_eq!(unsafe { m6h_overlay_undo(run.0, &mut 0) }, M6H_E_HOST);
        assert!(run.error().contains("no earlier version"), "{}", run.error());
        run.change(F8);
        assert!(run.keys_of(TOGGLE.0).contains(&"F8".to_owned()) && !run.keys_of(TOGGLE.0).contains(&TOGGLE.1.into()));
        run.modules(&[("do", "copy"), ("module", "trees")]);
        assert_eq!(run.own_modules().len(), 2);
        assert_eq!(account(&user), had, "the account has a change of the copy");

        run.request(back(&run.status()));
        assert!(run.keys_of(TOGGLE.0).contains(&TOGGLE.1.to_owned()) && !run.keys_of(TOGGLE.0).contains(&"F8".into()));
        let now = run.customisations();
        for of in ["overlay", "digest", "base", "practice"] {
            assert_eq!(at(&now, of), at(&solve, of), "{of}");
        }
        assert_ne!(at(&now, "applied"), &Value::Null);
        assert_eq!((run.own_modules().len(), account(&user) == had), (1, true));
        run.close();

        // The copy has its own again when it is opened by itself, and the undo of its own change.
        run.resume(&folder);
        assert_eq!(at(&run.customisations(), "overlay/keymap"), &object(F8).get("keymap").unwrap().clone());
        assert!(run.keys_of(TOGGLE.0).contains(&"F8".to_owned()) && !run.keys_of(TOGGLE.0).contains(&TOGGLE.1.into()));
        let mut id = 0;
        run.ok(unsafe { m6h_overlay_undo(run.0, &mut id) });
        run.ok(unsafe { m6h_overlay_commit(run.0, id) });
        assert_eq!(at(&run.customisations(), "overlay"), &object(FULL));
        run.close();
        assert_eq!(at(&run.customisations(), "practice"), &Value::Bool(false));
        assert_eq!(account(&user), had);
    }
}

/// Never 1, 2 and 4, for the own modules that are in use.
#[test]
fn a_copy_has_the_own_modules_in_use() {
    let tmp = Temp::new("customised-modules");
    let user = tmp.0.join("user");
    let run = Run::customised(&user, false);
    run.create(&tmp.0.join("solve"));
    let shipped = run.standing();
    let module = run.modules(&[("do", "copy"), ("module", "words")]);
    let tool = [
        ("replaces", text("words")),
        ("module", at(&module, "module").clone()),
        ("digest", at(&module, "digest").clone()),
    ];
    run.change(&json::object([("tool", json::object(tool))]).canonical());
    let own = run.standing();
    assert_ne!(own, shipped, "{}", run.customisations().canonical());
    let answer = run.request(copy(&tmp.0.join("copy"), false));
    assert_eq!((count(&answer, "came", "module_in_use"), run.standing()), (1, own.clone()));
    run.change(F8);
    assert_eq!(run.standing(), shipped);
    run.request(back(&answer));
    assert_eq!(run.standing(), own, "the solve has them again");
    // The solver leaves the scripts behind, and the modules are some.
    let without = super::things::taking(&tmp.0.join("without"), false, object(r#"{"scripts": false}"#));
    let answer = run.request(without);
    for kind in ["module_in_use", "own_module"] {
        assert_eq!((count(&answer, "came", kind), count(&answer, "stayed", kind)), (0, 1), "{kind}");
    }
    assert_eq!((run.standing(), run.own_modules().len()), (shipped, 0));
    run.close();
}

/// Never 2: what the solver leaves out is not there and is told, and a module that is not whole is told as well.
#[test]
fn the_keys_and_the_layouts_come_as_the_solver_chooses() {
    let tmp = Temp::new("customised-chosen");
    let user = tmp.0.join("user");
    fs::create_dir(&user).unwrap();
    fs::write(user.join(FILE), FULL).unwrap();
    let run = Run::customised(&user, false);
    run.create(&tmp.0.join("solve"));
    let whole = run.modules(&[("do", "copy"), ("module", "words")]);
    let cut = run.modules(&[("do", "copy"), ("module", "trees")]);
    let cut = at(&cut, "digest").as_str().unwrap();
    fs::write(user.join(MODULES).join(format!("{cut}.txt")), "cut").unwrap();
    for (kind, field, name, n) in [("keys", "keymap", "key_binding", 3), ("layouts", "layouts", "named_layout", 1)] {
        let folder = tmp.0.join(kind);
        let Value::Object(mut request) = copy(&folder, true) else { unreachable!() };
        let Some(Value::Object(args)) = request.get_mut("args") else { unreachable!() };
        args.insert("things".into(), json::object([(kind, Value::Bool(false))]));
        let answer = run.request(Value::Object(request));
        let stays = told(&answer, "stayed", name).unwrap();
        assert_eq!((at(&stays, "count"), at(&stays, "reason")), (&number(n), &text("left_out")));
        assert_eq!((count(&answer, "came", name), count(&answer, "came", "own_module")), (0, 1));
        let module = told(&answer, "stayed", "own_module").unwrap();
        assert_eq!((at(&module, "names"), at(&module, "reason")), (&Value::Array(vec![text(cut)]), &text("unusable")));
        assert!(at(&module, "why").as_str().unwrap().contains("is damaged"), "{}", module.canonical());
        let Value::Object(mut left) = object(FULL) else { unreachable!() };
        left.insert(field.into(), Value::Array(vec![]));
        let written = fs::read(folder.join("overlay").join(FILE)).unwrap();
        let (file, previous) = c600_overlay::Overlay::parse_file(&written).unwrap();
        assert_eq!((file.json(), previous), (Value::Object(left), None), "without {kind}");
        let module = format!("{}.txt", at(&whole, "digest").as_str().unwrap());
        let mut modules: Vec<_> = fs::read_dir(folder.join("overlay").join(MODULES))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        modules.sort();
        let mut all = vec!["archive.json".to_owned(), module];
        all.sort();
        assert_eq!(modules, all);
    }
    run.close();
}

/// Never 3, both ways. And never 4: another window changed the account's file meanwhile, and the solve has that.
#[test]
fn a_preview_is_of_the_customisations_that_it_was_made_over() {
    let tmp = Temp::new("customised-preview");
    let user = tmp.0.join("user");
    let run = Run::customised(&user, false);
    run.create(&tmp.0.join("solve"));
    let of_the_solve = run.preview(F8);
    let answer = run.request(copy(&tmp.0.join("copy"), false));
    assert_eq!(unsafe { m6h_overlay_commit(run.0, of_the_solve) }, M6H_E_HOST, "{}", run.error());
    assert!(!user.join(FILE).exists());
    let of_the_copy = run.preview(FULL);
    fs::create_dir_all(&user).unwrap();
    fs::write(user.join(FILE), F8).unwrap();
    assert_eq!(at(&run.customisations(), "overlay/keymap"), &Value::Array(vec![]), "the copy does not follow it");
    run.request(back(&answer));
    assert_eq!(unsafe { m6h_overlay_commit(run.0, of_the_copy) }, M6H_E_HOST, "{}", run.error());
    assert_eq!(fs::read_to_string(user.join(FILE)).unwrap(), F8);
    assert!(!user.join(VERSIONS).exists());
    assert_eq!(at(&run.customisations(), "overlay"), &c600_overlay::Overlay::parse(F8.as_bytes()).unwrap().json());
    assert!(run.keys_of(TOGGLE.0).contains(&"F8".to_owned()));
    run.close();

    // The files of the account and of the copy are the same one, so the file tells nothing.
    drop(run);
    fs::write(user.join(FILE), FULL).unwrap();
    let run = Run::customised(&user, false);
    run.create(&tmp.0.join("another"));
    run.request(copy(&tmp.0.join("first copy"), true));
    run.close();
    drop(run);
    fs::copy(tmp.0.join("first copy/overlay").join(FILE), user.join(FILE)).unwrap();
    let run = Run::customised(&user, false);
    run.resume(&tmp.0.join("another"));
    let of_the_solve = run.preview(F8);
    let answer = run.request(copy(&tmp.0.join("its copy"), false));
    let of_file = |folder: &Path| fs::read(folder.join(FILE)).unwrap();
    assert!(of_file(&user) == of_file(&tmp.0.join("its copy/overlay")));
    assert_eq!(unsafe { m6h_overlay_commit(run.0, of_the_solve) }, M6H_E_HOST, "{}", run.error());
    let of_the_copy = run.preview(F8);
    run.request(back(&answer));
    assert_eq!(unsafe { m6h_overlay_commit(run.0, of_the_copy) }, M6H_E_HOST, "{}", run.error());
    assert_eq!(at(&run.customisations(), "overlay"), &object(FULL));
    run.close();
}

/// Never 2 in safe mode, which reads nothing of the solver's, and never 5.
#[test]
fn a_copy_without_customisations_of_its_own_says_so() {
    let tmp = Temp::new("customised-none");
    let user = tmp.0.join("user");
    fs::create_dir(&user).unwrap();
    fs::write(user.join(FILE), FULL).unwrap();
    let run = Run::customised(&user, true);
    run.create(&tmp.0.join("solve"));
    let (safe, had) = (tmp.0.join("safe"), account(&user));
    let answer = run.request(copy(&safe, false));
    let stays = told(&answer, "stayed", "customisations").unwrap();
    assert_eq!(at(&stays, "reason"), &text("safe_mode"));
    let now = run.customisations();
    assert_eq!((at(&now, "safe_mode"), at(&now, "practice")), (&Value::Bool(true), &Value::Bool(true)));
    let mut id = 0;
    assert_eq!(unsafe { m6h_overlay_preview(run.0, F8.as_ptr(), F8.len(), &mut id) }, M6H_E_HOST);
    run.request(back(&answer));
    assert_eq!(at(&run.customisations(), "practice"), &Value::Bool(false));
    run.close();
    drop(run);
    let mut now = account(&user);
    now.retain(|place, _| !place.starts_with(user.join(MODULES)));
    assert_eq!(now, had, "more than the account's name was written");

    // Outside safe mode that copy has the built-in ones, and one that an earlier version made has the account's.
    let run = Run::customised(&user, false);
    run.resume(&safe);
    assert_eq!(at(&run.customisations(), "overlay/keymap"), &Value::Array(vec![]));
    run.close();
    fs::remove_dir_all(safe.join("overlay")).unwrap();
    run.resume(&safe);
    let now = run.customisations();
    assert_eq!((at(&now, "overlay"), at(&now, "practice")), (&object(FULL), &Value::Bool(false)));
    run.close();
    // What is no folder tells nothing, and the account would be changed in its place.
    fs::write(safe.join("overlay"), "no folder").unwrap();
    run.create(&tmp.0.join("other"));
    let resume = json::object([("session", path(&safe)), ("menu", menu())]);
    assert_eq!(run.send(request("session.resume", resume)), M6H_E_SESSION);
    assert!(run.error().contains("`overlay` in this copy is no folder"), "{}", run.error());
    assert_eq!(at(&run.customisations(), "practice"), &Value::Bool(false), "the open solve stays as it is");
    run.close();
}

/// Never 2: what comes are the customisations of the moment that the copy was asked for, whatever the solver, or another
/// window, makes of theirs while the worker makes it.
#[test]
fn a_copy_has_the_customisations_of_the_moment_that_it_was_asked_for() {
    let tmp = Temp::new("customised-moment");
    let user = tmp.0.join("user");
    let run = Run::customised(&user, false);
    run.create(&tmp.0.join("solve"));
    run.change(FULL);
    let module = run.modules(&[("do", "copy"), ("module", "words")]);
    let hand = Hand::on(&run);
    let job = hand.hold(&run, &copy(&tmp.0.join("copy"), false), OpeningStep::Reading);
    run.change(F8);
    hand.go();
    run.stands();
    run.ok(run.enters(job));
    assert_eq!(at(&run.customisations(), "overlay"), &object(FULL));
    assert_eq!(run.own_modules(), [at(&module, "digest").as_str().unwrap()]);
    run.request(back(&run.status()));
    assert_eq!(at(&run.customisations(), "overlay/keymap"), object(F8).get("keymap").unwrap());
    run.close();
}

/// Never 4: a new solve, another solve, another copy, the end of the session, and a way that is refused.
#[test]
fn every_way_out_of_a_copy_leads_to_the_solvers_own() {
    let tmp = Temp::new("customised-ways");
    let user = tmp.0.join("user");
    let run = Run::customised(&user, false);
    let place = |name: &str| tmp.0.join(name);
    let in_force = |run: &Run| {
        let now = run.customisations();
        let f8 = run.keys_of(TOGGLE.0).contains(&"F8".to_owned());
        (at(&now, "practice") == &Value::Bool(true), at(&now, "overlay/keymap").as_array().unwrap().len(), f8)
    };
    let (solvers, the_copys) = ((false, 0, false), (true, 1, true));
    run.create(&place("solve"));
    run.request(copy(&place("one"), true));
    run.request(copy(&place("two"), false));
    run.change(F8);
    assert_eq!(in_force(&run), the_copys);
    run.request(back(&run.status()));
    assert_eq!(in_force(&run), solvers, "the way back");
    for worker in [false, true] {
        let _worker = worker.then(Beside::on);
        let enter = || {
            run.resume(&place("two"));
            assert_eq!(in_force(&run), the_copys);
        };
        run.create(&place(&format!("new {worker}")));
        assert_eq!(in_force(&run), solvers, "a new solve");
        enter();
        run.resume(&place("solve"));
        assert_eq!(in_force(&run), solvers, "another solve");
        enter();
        run.resume(&place("one"));
        assert_eq!(in_force(&run), (true, 0, false), "another copy has its own");
        enter();
        assert_ne!(run.send(request("session.resume", new_args(&place("nowhere")))), M6H_OK);
        assert_eq!(in_force(&run), the_copys, "a way that is refused leads nowhere");
    }
    // SAFETY: a live handle between two calls.
    unsafe { &mut *run.0 }.retire_session().unwrap();
    assert_eq!(at(&run.customisations(), "practice"), &Value::Bool(false), "the session ended");
    run.change(FULL);
    assert_eq!(c600_overlay::Store::open(&user, false).overlay().json(), object(FULL));
}
