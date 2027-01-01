//! The launches of a long unit whose end nobody saw: the driver died, or the program did, and the last rows of the program are gone with
//! its own counts. The record names such a launch in `unseen` of the last row that it was kept with, and only then it is no gap.
use super::*;

type Rows = Vec<Value>;

/// A row of the evidence that has nothing but its kind.
fn plain(kind: &str) -> Value {
    object([("kind", text(kind))])
}

fn list(numbers: &[usize]) -> Value {
    Value::Array(numbers.iter().map(|&n| int(n)).collect())
}

/// How the first launch ended.
struct End {
    code: Value,
    /// What the driver's log tells of it, behind the last input.
    told: Rows,
    /// The names in the last row that the record was kept with.
    unseen: Option<Value>,
    /// The launch that the next driver found without an end.
    mended: Value,
}

/// The driver died while the program ran, and the next one named the launch.
fn died() -> End {
    End { code: Value::Null, told: vec![], unseen: Some(list(&[1])), mended: int(1) }
}

/// The program died, the driver saw its code and the unit rested. The driver itself lived, so it had nothing to mend.
fn crashed(code: usize) -> End {
    let told = vec![
        object([("kind", text("exit")), ("code", int(code)), ("asked", Value::Bool(true))]),
        object([("kind", text("end")), ("class", text("paused"))]),
    ];
    End { code: int(code), told, unseen: Some(list(&[1])), mended: Value::Null }
}

/// Puts rows into the log. Each row of the driver keeps the row of the log that it belongs to.
fn put(log: &mut Rows, choices: &mut Rows, at: usize, rows: Rows) {
    for r in choices.iter_mut().filter(|r| r.get("row").is_some()) {
        let row = v(r, "row").as_i64().unwrap() as usize;
        if row > at { set(r, "row", int(row + rows.len())) }
    }
    log.splice(at..at, rows);
}

/// A unit with one turn in each of two launches. The first launch broke off after its turn with the solve open, and `more` changes the
/// rows after that.
fn part(name: &str, task: &str, end: End, more: impl FnOnce(&mut Rows, &mut Rows, &mut Rows)) -> Played {
    let p = Played::new(name, &format!("run1/{task}/1"), task, "twice");
    let journal = fs::read(p.world_dir.join("session/journal")).unwrap();
    let (_, frames) = journal_prefixes(&journal);
    let again = v(frames.iter().filter(|f| f.get("epoch").is_some()).nth(1).unwrap(), "epoch").clone();
    p.edit(|stream, choices, log| {
        let cut = stream.iter().position(|r| is(r, "delivery") && r.get("frame") == Some(&int(2))).unwrap() + 1;
        let at = v(&stream[cut - 1], "at").clone();
        let of = |kind: &str| stream[..cut].iter().rfind(|r| is(r, kind)).unwrap().clone();
        let mut opening = of("opening");
        set(&mut opening, "epoch", again);
        let mut exit = drv(1, "exit", 0, [("code", end.code)]);
        set(&mut exit, "silent", text("whole"));
        let mut between = vec![exit, drv(2, "launch", 0, [("nonce", hash("second"))]), opening, of("handed"), of("done"), of("frame"), of("delivery")];
        between.iter_mut().for_each(|r| set(r, "at", at.clone()));
        between.iter_mut().skip(1).for_each(|r| set(r, "launch", int(2)));
        for r in &mut stream[cut..] {
            set(r, "launch", int(2));
            if r.get("work").is_some() || is(r, "dispatch") { set(r, "id", int(1)) }
        }
        stream.splice(cut..cut, between);
        let look = choices.iter().position(|r| is(r, "look") && r.get("look") == Some(&int(2))).unwrap();
        choices[look..].iter_mut().for_each(|r| set(r, "launch", int(2)));
        // The log: the first start, what is told of its end, and the driver that opened the program again.
        let first = log.iter().position(|r| is(r, "seen")).unwrap();
        put(log, choices, first, vec![plain("opening"), plain("opened")]);
        let row = v(&choices[look], "row").as_i64().unwrap() as usize - 1;
        let mended = object([("cut", object([("choices", int(0)), ("stream", int(0))])), ("added", int(0)), ("launch", end.mended),
            ("files", object([("stream", int(cut + 1)), ("choices", int(look))]))]);
        let on = object([("kind", text("record")), ("state", text("goes on")), ("segment", int(1)), ("mended", mended)]);
        let began = log.iter().find(|r| is(r, "began")).unwrap().clone();
        put(log, choices, row, [end.told, vec![began, on, plain("opening"), plain("opened")]].concat());
        if let Some(unseen) = end.unseen {
            set(log.iter_mut().rfind(|r| r.get("state") == Some(&text("kept"))).unwrap(), "unseen", unseen);
        }
        more(stream, choices, log);
    });
    let mut handoff = json::parse(&fs::read(&p.handoff_file).unwrap()).unwrap();
    let Value::Array(pictures) = change(&mut handoff, "pictures") else { panic!() };
    pictures.iter_mut().skip(1).for_each(|picture| set(picture, "launch", int(2)));
    fs::write(&p.handoff_file, handoff.canonical() + "\n").unwrap();
    p
}

/// What the general part says of such a unit, and everything that is said.
fn general(p: &Played) -> (i32, String, String) {
    let (code, val, _) = p.run_unit("verdict.json");
    (code, v(&val, "general").as_str().unwrap().to_owned(), val.canonical())
}

fn unprovable(tag: &str, p: &Played, why: &str) {
    let (code, general, said) = general(p);
    assert!(code == 4 && general == "Unprovable" && said.contains(why), "{tag}: {code} {said}");
}

fn passed(tag: &str, p: &Played) {
    let (_, general, said) = general(p);
    assert_eq!(general, "Passed", "{tag}: {said}");
}

#[test]
fn a_launch_whose_end_nobody_saw_is_known_where_the_record_names_it() {
    passed("died", &part("broken-died", "EJ", died(), |_, _, _| ()));
    passed("crashed", &part("broken-crashed", "EJ", crashed(3), |_, _, _| ()));
}

/// Only the last row that the record was kept with can name a launch, and it names exactly those of which something is missing.
#[test]
fn a_launch_without_an_end_that_nobody_names_stays_a_gap() {
    const NULL: &str = "launch exit or work count is null";
    const NAMES: &str = "unreadable names of the launches whose end nobody saw";
    const THERE: &str = "a launch whose end is there";
    let as_said = |unseen: Option<Value>, mended: Value| End { unseen, mended, ..died() };
    for (tag, end, why) in [
        ("none", as_said(None, Value::Null), NULL),
        ("empty", as_said(Some(list(&[])), Value::Null), NULL),
        ("other", as_said(Some(list(&[2])), Value::Null), THERE),
        ("both", as_said(Some(list(&[1, 2])), int(1)), THERE),
        ("mended", as_said(Some(list(&[])), int(1)), "was mended after a launch without an end"),
        ("mended-none", as_said(None, int(1)), "was mended after a launch without an end"),
        ("zero", as_said(Some(list(&[0])), Value::Null), NAMES),
        ("third", as_said(Some(list(&[1, 3])), int(1)), NAMES),
        ("again", as_said(Some(list(&[1, 1])), int(1)), NAMES),
        ("word", as_said(Some(Value::Array(vec![text("1")])), int(1)), NAMES),
        ("crash-none", End { unseen: None, ..crashed(3) }, NULL),
    ] {
        unprovable(tag, &part(&format!("broken-{tag}"), "EJ", end, |_, _, _| ()), why);
    }
}

/// No short unit goes on after such an end.
#[test]
fn a_short_unit_has_no_launch_whose_end_nobody_saw() {
    unprovable("short", &part("broken-short", "M5", died(), |_, _, _| ()), "a short unit went on");
}

/// The name explains the end and nothing before it.
#[test]
fn a_named_launch_explains_no_more_than_its_end() {
    let lost = |stream: &mut Rows, kind: &str| {
        let at = stream.iter().rposition(|r| is(r, kind) && r.get("launch") == Some(&int(1))).unwrap();
        let exit = stream.iter().position(|r| is(r, "exit")).unwrap();
        stream.drain(at..exit);
        exit - at
    };
    // The driver mended the record with as many rows as there are.
    let mended = |log: &mut Rows, fewer: usize| {
        let files = change(change(log.iter_mut().find(|r| r.get("mended").is_some()).unwrap(), "mended"), "files");
        let rows = v(files, "stream").as_i64().unwrap() as usize - fewer;
        set(files, "stream", int(rows));
    };
    let p = part("broken-action", "EJ", died(), |stream, _, log| {
        let gone = lost(stream, "action");
        mended(log, gone);
    });
    unprovable("the row of an action", &p, "no journal goes on with opening 1 of launch 2");
    let p = part("broken-counted", "EJ", died(), |stream, _, _| {
        set(stream.iter_mut().find(|r| is(r, "exit")).unwrap(), "silent", text("counts"));
    });
    unprovable("rows without counts", &p, "ended at another row");
    let p = part("broken-screen", "EJ", died(), |stream, _, log| {
        let gone = lost(stream, "frame");
        mended(log, gone);
    });
    let (code, _, said) = general(&p);
    assert!(code == 4 && said.contains("confirmed result on screen"), "{said}");
    let p = part("broken-prefix", "EJ", died(), |_, _, log| {
        let files = change(change(log.iter_mut().find(|r| r.get("mended").is_some()).unwrap(), "mended"), "files");
        set(files, "stream", Value::Array(vec![int(10), hash("other")]));
    });
    let (code, _, said) = general(&p);
    assert!(code == 2 && said.contains("does not go on from a rest of the unit"), "{said}");
}

/// The driver writes an input down before it puts it in, and what became of it after that. Only the last input of a launch whose end
/// nobody saw can lack the second.
#[test]
fn an_input_without_a_receipt_is_known_only_at_the_end_that_nobody_saw() {
    // One more input at the end of a launch, with what is said of it.
    let press = |stream: &[Value], choices: &mut Rows, log: &mut Rows, launch: usize, action: Value, outcome: Option<&str>, last: bool| {
        let own = choices.iter().rposition(|r| r.get("launch") == Some(&int(launch))).unwrap();
        let row = v(choices.iter().rfind(|r| is(r, "press") && r.get("launch") == Some(&int(launch))).unwrap(), "row").as_i64().unwrap() as usize;
        put(log, choices, row, vec![object([("kind", text("input")), ("action", action)])]);
        let when = v(stream.iter().rfind(|r| r.get("launch") == Some(&int(launch)) && r.get("from") == Some(&text("host"))).unwrap(), "at").as_i64().unwrap() as usize;
        let mut more = vec![drv(launch, "press", when, [("press", int(99)), ("decision", int(launch)), ("row", int(row + 1))])];
        if let Some(outcome) = outcome { more.push(drv(launch, "pressed", when, [("press", int(99)), ("events", int(1)), ("outcome", text(outcome))])) }
        let at = if last { own + 1 } else { choices.iter().position(|r| is(r, "press") && r.get("launch") == Some(&int(launch))).unwrap() };
        if launch == 1 {
            let files = change(change(log.iter_mut().find(|r| r.get("mended").is_some()).unwrap(), "mended"), "files");
            let rows = v(files, "choices").as_i64().unwrap() as usize + more.len();
            set(files, "choices", int(rows));
        }
        choices.splice(at..at, more);
    };
    const UNKNOWN: &str = "an input without a known outcome";
    let key = || act("K", &[]);
    let wait = || object([("do", text("wait")), ("seconds", int(1))]);
    for (tag, launch, action, outcome, last, known) in [
        ("last", 1, key(), None, true, true),
        ("last-unknown", 1, key(), Some("unknown"), true, true),
        ("whole", 2, key(), None, true, false),
        ("whole-unknown", 2, key(), Some("unknown"), true, false),
        ("before", 1, key(), None, false, false),
        ("before-unknown", 1, key(), Some("unknown"), false, false),
        ("wait", 2, wait(), None, true, true),
    ] {
        let p = part(&format!("input-{tag}"), "EJ", died(), |stream, choices, log| press(stream, choices, log, launch, action, outcome, last));
        if known { passed(tag, &p) } else { unprovable(tag, &p, UNKNOWN) }
    }
}

/// A start that the driver wrote down and that came to no launch hides nothing only where the driver then found no program.
#[test]
fn a_start_that_no_launch_belongs_to_is_a_gap() {
    let start = |closed: Option<Value>| {
        [vec![plain("opening")], closed.map(|code| object([("kind", text("closed")), ("code", code), ("ended", Value::Bool(false))])).into_iter().collect()].concat()
    };
    for (tag, rows, known) in [
        ("untold", start(None), false),
        ("closed", start(Some(int(0))), false),
        ("never", start(Some(Value::Null)), true),
        ("opened", [vec![plain("opening"), plain("opened")], start(Some(Value::Null))[1..].to_vec()].concat(), false),
    ] {
        let p = part(&format!("start-{tag}"), "EJ", died(), |_, choices, log| {
            let at = log.iter().rposition(|r| is(r, "sealed")).unwrap();
            put(log, choices, at, rows);
        });
        if known { passed(tag, &p) } else { unprovable(tag, &p, "a start of the program that no launch belongs to") }
    }
}
