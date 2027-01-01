//! An undo over the start of a new solve leaves that solve for the one before it. The solver is asked first (K2).
//!
//! Never, whichever way the undo is asked for:
//! 1. The solve is left without a yes to just that, or the question itself changes something: a byte on the disk, the
//!    time, the preview, a job, a text or the opening.
//! 2. The undo does nothing and nothing says so.
//! 3. A question comes where the undo would leave no solve: in a text field, for a key that is held down, for a step of
//!    the open solve.
//! 4. A yes undoes something else than what was asked about.
//! 5. The question is silent about work that would stay behind in the solve, or about what would end with it. Since the steps
//!    of the desk, the locks and the goals are no steps of the move history, they stand on a solve whose start is its newest
//!    step.

use super::*;

const UNDO: &str = "Ctrl+KeyZ";
const ASKS: &str = "KN5:input.confirmation_required: ";

/// That `why` is the question whether to leave the open solve for the one before it, in the folder `earlier`.
pub fn asks_to_leave_for(earlier: &str, why: &str) {
    let words = why.strip_prefix(ASKS).unwrap_or_else(|| panic!("no question: {why}"));
    assert!(words.contains(&format!("goes back to the earlier one, `{earlier}`")) && !words.contains("KN5:"), "{why}");
}

impl Run {
    /// Presses `chord` and lets it go: the press, or why not.
    pub fn pressed(&self, chord: &str) -> Result<u32, String> {
        let press = self.down(chord, 0);
        self.ok(unsafe { m6h_key_up(self.0, chord.as_ptr(), chord.len()) });
        press
    }
    fn down(&self, chord: &str, repeat: u32) -> Result<u32, String> {
        let mut key = M6hKey::default();
        let code = unsafe { m6h_key_down(self.0, chord.as_ptr(), chord.len(), repeat, &mut key) };
        self.told(code, key.press)
    }
    fn told(&self, code: i32, press: u32) -> Result<u32, String> {
        match code {
            M6H_OK => Ok(press),
            M6H_E_SESSION => Err(self.error()),
            _ => panic!("{code}: {}", self.error()),
        }
    }
    /// Posts `chords`, each let go at once, and polls their answers in order.
    fn posted(&self, chords: &[&str]) -> Vec<Result<u32, String>> {
        let post = |chord: &&str| {
            let mut ticket = 0;
            unsafe {
                self.ok(m6h_key_post(self.0, chord.as_ptr(), chord.len(), 0, 0, 0, 0, &mut ticket));
                self.ok(m6h_key_up(self.0, chord.as_ptr(), chord.len()));
            }
            ticket
        };
        let tickets: Vec<_> = chords.iter().map(post).collect();
        self.ok(unsafe { m6h_key_drain(self.0) });
        let answer = |ticket| {
            let mut answer = M6hKeyAnswer::default();
            self.ok(unsafe { m6h_key_poll(self.0, &mut answer) });
            assert_eq!(answer.ticket, ticket);
            self.told(answer.code, answer.press)
        };
        tickets.into_iter().map(answer).collect()
    }
    /// Sends the row as the buttons of the window do.
    fn clicked(&self, row: &str, args: &Value) -> Result<u32, String> {
        let args = args.canonical();
        let code = unsafe { m6h_invoke(self.0, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut 0) };
        self.told(code, M6H_PRESS_OTHER)
    }
    /// The act that the window sends after the yes, of what the open solve says now.
    fn yes(&self) -> Value {
        request("session.undo", step(&self.status(), "undo"))
    }
}

/// Never 1 and 2: every way of the undo, with everything in the open solve that would go with it.
#[test]
fn an_undo_that_would_leave_the_solve_asks_first_and_the_question_changes_nothing() {
    for jumble in [false, true] {
        let tmp = Temp::new(&format!("leaving-{jumble}"));
        let run = Run::new();
        let (earlier, next) = (tmp.0.join("earlier"), tmp.0.join("next"));
        run.create(&earlier);
        run.key();
        let before = run.status();
        assert_eq!(at(&before, "undo_leaves_to"), &Value::Null, "a turn is undone in its solve");
        if jumble {
            run.jumble(&next);
        } else {
            run.create(&next);
        }
        run.invoke("session.timer.start", json::object([]));
        // The question is the same whether there is a text that nobody saved or not.
        let draft = (!jumble).then(|| run.draft());
        let job = run.start_job();
        let word = json::parse(br#"{"draft":{"recipe":[{"kind":"word","moves":[3]}]}}"#).unwrap();
        let preview = (!jumble).then(|| run.invoke("operation.preview", word));
        let (open, all) = (run.status(), contents(&tmp.0));
        assert_eq!(at(&open, "undo_leaves_to"), &path(&earlier));
        let hint = at(&open, "mechanical/undo").clone();
        let bare = |target: Option<i64>| {
            let mut hint = hint.as_object().unwrap().clone();
            hint.extend(target.map(|target| ("target".to_owned(), Value::Int(target))));
            json::object([("hint", Value::Object(hint))])
        };
        let sent = |code| run.told(code, M6H_PRESS_OTHER);
        type Way<'a> = (&'a str, &'a dyn Fn() -> Result<u32, String>);
        let ways: [Way; 7] = [
            ("the key", &|| run.pressed(UNDO)),
            ("the posted key", &|| run.posted(&[UNDO]).remove(0)),
            ("the button", &|| run.clicked("session.undo", &bare(None))),
            ("the row", &|| sent(run.sends(&request("session.undo", bare(None))))),
            ("the row beside the frame", &|| {
                let (code, job) = run.start(&request("session.undo", bare(None)));
                assert_eq!(job, 0);
                sent(code)
            }),
            ("the start in the history", &|| run.clicked("session.rollback", &bare(Some(0)))),
            ("the jump to the start", &|| sent(run.sends(&request("session.rollback", bare(Some(0)))))),
        ];
        for (what, way) in ways {
            asks_to_leave_for("earlier", &way().expect_err(what));
            assert!(contents(&tmp.0) == all, "{what}: the question wrote");
            let now = run.status();
            same(&open, &now);
            assert_eq!(at(&now, "opening"), at(&open, "opening"), "{what}");
            assert_eq!(at(&solve_time(&run), "running"), &Value::Bool(true), "{what}");
            draft.iter().for_each(|draft| run.drafted(draft));
        }
        // The preview and the job are there still.
        if let Some(preview) = preview {
            run.invoke("operation.preview.cancel", json::object([("preview", at(&preview, "job").clone())]));
        }
        run.finish(job);

        // A yes to the undo is none to the loss of a text.
        if let Some(draft) = draft {
            assert_eq!(run.sends(&run.yes()), M6H_E_SESSION);
            assert!(run.error().contains("unsaved documents (1)"), "{}", run.error());
            run.drafted(&draft);
            run.discard(&draft);
        }
        let job = run.opens(&run.yes());
        run.stands();
        run.ok(run.take(job));
        same(&before, &run.status());
        run.close();
    }
}

/// Never 2: after a restart the way back is not known any more, and the key says so instead of a question.
#[test]
fn an_undo_that_cannot_leave_the_solve_any_more_says_why() {
    let tmp = Temp::new("leaving-late");
    let run = Run::new();
    run.create(&tmp.0.join("earlier"));
    run.create(&tmp.0.join("next"));
    run.close();
    drop(run);
    let run = Run::new();
    let open = run.resume(&tmp.0.join("next"));
    assert_eq!(at(&open, "undo_leaves_to"), &Value::Null);
    let all = contents(&tmp.0);
    let bare = json::object([("hint", at(&open, "mechanical/undo").clone())]);
    for why in [run.pressed(UNDO), run.posted(&[UNDO]).remove(0), run.clicked("session.undo", &bare)] {
        let why = why.unwrap_err();
        assert!(why.contains("after a restart") && !why.contains(ASKS), "{why}");
        assert!(contents(&tmp.0) == all);
        same(&open, &run.status());
    }
    run.close();
}

/// Never 3.
#[test]
fn a_key_that_would_leave_no_solve_asks_nothing() {
    let tmp = Temp::new("leaving-nothing");
    let run = Run::new();
    // The first solve with Jumble on: both of its first steps go back, and the solve stays.
    run.jumble(&tmp.0.join("first"));
    assert_eq!(at(&run.status(), "undo_leaves_to"), &Value::Null);
    assert_eq!(run.pressed(UNDO), Ok(M6H_PRESS_OTHER));
    assert_eq!((at(&run.status(), "mechanical/cursor"), run.documents().len()), (&Value::Int(0), 0));

    let start = run.create(&tmp.0.join("next"));
    run.ok(unsafe { m6h_set_focus(run.0, M6H_FOCUS_TEXT) });
    assert_eq!(run.pressed(UNDO), Ok(M6H_PRESS_NONE), "the undo of a text field");
    run.ok(unsafe { m6h_set_focus(run.0, M6H_FOCUS_PUZZLE) });
    run.key();
    assert_eq!(run.down(UNDO, 0), Ok(M6H_PRESS_OTHER), "the undo of the turn");
    let turned = run.status();
    assert_eq!(at(&turned, "revision/digest"), at(&start, "revision/digest"));
    for repeat in [1, 0] {
        assert_eq!(run.down(UNDO, repeat), Ok(M6H_PRESS_NONE), "the key is held");
    }
    run.ok(unsafe { m6h_key_up(run.0, UNDO.as_ptr(), UNDO.len()) });
    asks_to_leave_for("first", &run.down(UNDO, 0).expect_err("the next press"));
    assert_eq!(run.down(UNDO, 1), Ok(M6H_PRESS_NONE), "the key that was answered is held");
    run.ok(unsafe { m6h_key_up(run.0, UNDO.as_ptr(), UNDO.len()) });
    same(&turned, &run.status());
    run.close();
}

/// Never 4: a turn that was pressed behind the key is the open solve's. The question is about the undo of its start, which
/// is no longer the newest step then, and a late yes is refused.
#[test]
fn a_yes_undoes_only_what_was_asked_about() {
    let tmp = Temp::new("leaving-late-yes");
    let run = Run::new();
    run.create(&tmp.0.join("earlier"));
    let start = run.create(&tmp.0.join("next"));
    let yes = run.yes();
    // The first key is on its way until the host lands it, and the two others wait for it.
    let answers = run.posted(&["Escape", UNDO, "KeyJ"]);
    asks_to_leave_for("earlier", answers[1].as_ref().unwrap_err());
    assert_eq!((&answers[0], &answers[2]), (&Ok(M6H_PRESS_NONE), &Ok(M6H_PRESS_COMMITTED)));
    let (turned, all) = (run.status(), contents(&tmp.0));
    assert_eq!((at(&turned, "session"), at(&turned, "undo_leaves_to")), (at(&start, "session"), &Value::Null));
    assert_eq!(run.sends(&yes), M6H_E_SESSION);
    assert!(run.error().contains("undo_superseded"), "{}", run.error());
    assert!(contents(&tmp.0) == all);
    same(&turned, &run.status());
    run.close();
}

/// Never 1, from a later step: the jump to the start leaves the solve from there, too. `undo_leaves_to` is about the undo of
/// the newest step alone, so it is null there, and the yes is the refused row itself with `confirm`.
#[test]
fn a_jump_to_the_start_from_a_later_step_asks_first() {
    let tmp = Temp::new("leaving-jump");
    let run = Run::new();
    run.create(&tmp.0.join("earlier"));
    run.key();
    let before = run.status();
    run.create(&tmp.0.join("next"));
    run.key();
    run.key();
    let jump = |yes: bool| {
        let mut hint = at(&run.status(), "mechanical/undo").as_object().unwrap().clone();
        hint.insert("target".into(), Value::Int(0));
        let hint = Value::Object(hint);
        if yes {
            json::object([("hint", hint), ("confirm", Value::Bool(true))])
        } else {
            json::object([("hint", hint)])
        }
    };
    let (open, all) = (run.status(), contents(&tmp.0));
    assert_eq!(at(&open, "undo_leaves_to"), &Value::Null, "the undo of a turn stays in its solve");
    asks_to_leave_for("earlier", &run.clicked("session.rollback", &jump(false)).expect_err("the jump"));
    assert_eq!(run.sends(&request("session.rollback", jump(false))), M6H_E_SESSION);
    asks_to_leave_for("earlier", &run.error());
    assert!(contents(&tmp.0) == all, "the question wrote");
    same(&open, &run.status());
    // A yes to the steps that were there then is none to the one that came since.
    let late = jump(true);
    run.key();
    assert_eq!(run.sends(&request("session.rollback", late)), M6H_E_SESSION);
    assert!(run.error().contains("undo_superseded"), "{}", run.error());
    run.request(request("session.rollback", jump(true)));
    same(&before, &run.status());
    run.close();
}

/// Never 5: the question names what stays behind and what ends, and only that. All that stays behind is in the solve when it
/// is opened again, and none of it is in the earlier one.
#[test]
fn the_question_names_what_stays_behind_and_what_ends() {
    let tmp = Temp::new("leaving-behind");
    let run = Run::new();
    run.create(&tmp.0.join("earlier"));
    run.create(&tmp.0.join("next"));
    let asked = || run.pressed(UNDO).expect_err("the undo of the start");
    let tells = |words: &[&str]| {
        let why = asked();
        asks_to_leave_for("earlier", &why);
        let (_, told) = why.split_once("`earlier`").unwrap();
        for word in ["step of the desk", "steps of the desk", "closed locks", "preview", "job"] {
            assert_eq!(told.contains(word), words.contains(&word), "{word}: {why}");
        }
    };
    tells(&[]);
    run.invoke("protection.orbit.set", locks(&[5]));
    tells(&["closed locks"]);
    run.invoke("orbit.switch", orbit(3));
    tells(&["closed locks", "step of the desk"]);
    run.invoke("orbit.switch", orbit(4));
    tells(&["closed locks", "steps of the desk"]);
    assert!(asked().contains("2 steps of the desk"));
    let word = json::parse(br#"{"draft":{"recipe":[{"kind":"word","moves":[3]}]}}"#).unwrap();
    run.invoke("operation.preview", word);
    tells(&["closed locks", "steps of the desk", "preview"]);
    let job = run.start_job();
    tells(&["closed locks", "steps of the desk", "preview", "job"]);
    run.finish(job);
    let left = run.status();
    let job = run.opens(&run.yes());
    run.stands();
    run.ok(run.take(job));
    let back = run.status();
    assert_eq!((at(&back, "protection"), at(&back, "desk/cursor")), (&Value::Array(vec![]), &Value::Int(0)));
    run.close();
    let again = run.resume(&tmp.0.join("next"));
    assert_eq!(at(&again, "mechanical/cursor"), &Value::Int(0), "its start was undone");
    for kept in ["protection", "desk/cursor", "desk/length"] {
        assert_eq!(at(&again, kept), at(&left, kept), "{kept}");
    }
    run.close();
}
