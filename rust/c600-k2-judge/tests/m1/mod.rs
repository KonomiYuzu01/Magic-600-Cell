//! B1 with a real closed journal. Only what would require a window, the pictures and the two streams, is synthetic.
#![allow(non_snake_case)]
use super::*;

fn hash(s: &str) -> Value {
    text(&sha256_hex(s.as_bytes()))
}

fn host<const N: usize>(kind: &str, fields: [(&str, Value); N]) -> Value {
    row(1, kind, fields)
}

fn driver<const N: usize>(kind: &str, at: usize, fields: [(&str, Value); N]) -> Value {
    let Value::Object(mut fields) = host(kind, fields) else { unreachable!() };
    fields.insert("from".into(), text("driver"));
    fields.insert("at".into(), int(at));
    Value::Object(fields)
}

fn dispatch(id: usize, press: usize, name: &str, preview: usize) -> Value {
    host("dispatch", [
        ("id", int(id)), ("press", int(press)), ("events", int(0)), ("row", hash(name)),
        ("previews", int(preview)), ("look", int(0)), ("decision", int(if id == 1 { 2 } else { 0 })),
    ])
}

fn b1(twin: &str, expected: &str) {
    let copy = Copy::new(twin);
    let mut solve = Solve::new(&copy.folder);
    let (cap, rotation) = solve.jumble_binding(0, 2);
    solve.send("operation.phase.append_twist", object([("cap", cap), ("rotation", rotation), ("phase", text("Core"))]));
    if twin == "direct" {
        solve.turn(1);
    } else {
        solve.play_draft(c600_command::solving::draft_ref());
    }
    solve.step("session.undo");
    solve.step("session.redo");
    let mut seal = solve.close();
    let mut report = copy.judge(&seal, 0);
    let entries = actions(&report);
    let (commit, initial) = (entries[1], v(entries[0], "before"));
    let journal = fs::read(copy.folder.join("journal")).unwrap();
    let frames: Vec<_> = scan(&journal).payloads.iter().map(|p| json::parse(p).unwrap()).collect();
    let (base, works) = tell(1, &[(&frames, 0)]);
    let Value::Object(fields) = &mut seal else { panic!() };
    fields.insert("start".into(), int(0));
    let run = Run { folders: vec![copy.folder.clone()], copy, seals: vec![seal], rows: vec![], works: vec![works] };
    let mut rows = base[..2].to_vec();
    let mut choices = Vec::new();
    let mut pictures = Vec::new();
    let show = |rows: &mut Vec<Value>, frame: usize, rev: usize, preview: usize, camera: &str| {
        let key = [("epoch", int(7)), ("id", int(8)), ("row", int(9)), ("frame", int(frame))];
        let [epoch, id, generation, number] = key.clone();
        rows.push(host("frame", [
            epoch, id, generation, number, ("order", int(rev)), ("previews", int(preview)),
            ("state", hash(camera)), ("actions", int(3)),
        ]));
        if !(frame == 2 && twin == "unconfirmed" || frame == 3 && twin == "passed_over") {
            rows.push(host("delivery", key));
        }
    };
    let assign = |rows: &mut Vec<Value>, order: usize, rev: usize, state: &Value| {
        rows.push(host("handed", [("opening", int(1)), ("order", int(order)), ("id", int(rev))]));
        rows.push(host("done", [("id", int(rev)), ("state", state.clone())]));
    };
    if twin == "outside" {
        let opening = rows.pop().unwrap();
        show(&mut rows, 9, 1, 0, "loading");
        rows.push(opening);
        choices.push(driver("look", 1003, [("look", int(9)), ("frame", hash("9"))]));
        pictures.push((9, hash("9"), [7,8,9,9], 1));
    }
    assign(&mut rows, 0, 10, initial);
    show(&mut rows, 1, 10, 0, "home");
    let mut next = 2;
    for (i, entry) in entries.iter().enumerate() {
        let n = i + 1;
        let at = 1000 + rows.len();
        // Where the display passed a frame over, the solver still had the picture before it.
        let look = if i == 1 && twin == "old" { 1 } else if i == 2 && twin == "passed_over" { 2 } else { n };
        choices.push(driver("look", at, [("look", int(n)), ("frame", hash(&look.to_string()))]));
        pictures.push((n as u64, hash(&look.to_string()), [7, 8, 9, look as u64], n as u64));
        choices.push(driver("delivery", at, [("delivery", int(n)), ("look", int(n))]));
        // `delivery` is the last picture that the solver had for certain, `handed` the last one that was on its way.
        let received = if i == 1 && matches!(twin, "finish" | "unseen") { 1 } else { n };
        let handed = if i == 1 && twin == "unseen" { 1 } else { n };
        choices.push(driver("decision", at, [("decision", int(n)), ("delivery", int(received)), ("handed", int(handed))]));
        choices.push(driver("press", at, [("press", int(n)), ("decision", int(n))]));
        let event = if twin == "double" && i == 2 { 2 } else { n };
        rows.push(host("press", [("id", int(n))]));
        rows.push(base[next].clone());
        let used = if n == 2 && twin != "direct" { if twin == "replaced" { 42 } else { 41 } } else { 0 };
        let mut route = dispatch(n, event, v(entry, "row").as_str().unwrap(), used);
        if twin == "automatic" && i == 0 { *change(&mut route, "press") = int(0); }
        if twin == "word" && i == 0 { *change(&mut route, "decision") = int(0); }
        if twin == "ticket" {
            *change(&mut route, "events") = int(11+n);
            *change(&mut route, "press") = int(0);
        }
        rows.push(route);
        next += 1;
        while !is(&base[next], "begin") {
            rows.push(base[next].clone());
            next += 1;
        }
        choices.push(driver("pressed", at + 1, [("press", int(n)), ("events", int(1)), ("outcome", text("done"))]));
        if twin == "ticket" { rows.push(host("pressed", [("id", int(11+n)), ("press", int(n))])); }
        if n == 1 {
            let preview = |id| host("previews", [
                ("id", int(id)), ("opening", int(1)), ("order", int(1)), ("command", hash("draft")),
                ("state", initial.clone()), ("last", v(commit, "literal").clone()), ("actions", v(commit, "effect_size").clone()),
            ]);
            let mut p = preview(41);
            if twin == "literal" { *change(&mut p, "last") = hash("different"); }
            rows.push(p);
            show(&mut rows, 2, 10, if twin == "prefix" { 0 } else { 41 }, "home");
            if twin != "no_window" { rows.push(host("look", [("previews", int(41))])); }
            if twin == "later_prefix" { show(&mut rows, 12, 10, 0, "home"); }
            if twin == "replaced" {
                rows.push(preview(42));
                show(&mut rows, 12, 10, 42, "home");
                rows.push(host("look", [("previews", int(42))]));
            }
        } else {
            assign(&mut rows, n, 9 + n, v(entry, "after"));
            if twin == "superseded" && n == 2 { rows.pop(); }
            let rev = if matches!(twin, "skipped" | "superseded") && n == 2 { 10 } else { 9 + n };
            show(&mut rows, n + 1, rev, 0, "home");
        }
    }
    for f in 5..=7 {
        if f > 5 { show(&mut rows, f, 13, 0, if f == 6 || twin == "away" { "away" } else { "home" }); }
        choices.push(driver("look", 1000 + rows.len(), [("look", int(f)), ("frame", hash(&f.to_string()))]));
        pictures.push((f as u64, hash(&f.to_string()), [7, 8, 9, f as u64], 5));
    }
    for r in &base[next..] {
        if is(r, "end") && v(r, "fate") == &text("refused") && twin != "refusal" {
            rows.push(host("refused", [
                ("work", text("dispatch")), ("id", v(r, "id").clone()), ("press", int(0)),
                ("command", hash("empty")), ("actions", int(0)),
            ]));
        }
        rows.push(r.clone());
        if twin == "outside" && is(r,"closing") {
            show(&mut rows, 10, 13, 0, "closed");
            choices.push(driver("look", 1000 + rows.len(), [("look", int(10)), ("frame", hash("10"))]));
            pictures.push((10, hash("10"), [7,8,9,10], 5));
        }
    }
    run.told(&rows).expect("the stream must be readable before M1 can be judged");
    let mut bodies: Vec<_> = written(&rows).0.split(|b| *b == b'\n').skip(1).filter(|b| !b.is_empty())
        .map(|b| v(&json::parse(b).unwrap(), "body").clone()).collect();
    if twin == "unknown_job" {
        let job = bodies.iter_mut().find(|r| is(r,"end") && v(r,"work") == &text("job")).unwrap();
        *change(job,"fate") = text("unknown_outcome");
    }
    if twin == "same_epoch" {
        let mut other = bodies[1].clone();
        *change(&mut other,"opening") = int(2);
        bodies.insert(2, other);
    }
    if twin == "surface" { pictures[1].2[2] += 1; }
    if twin == "old_home" { pictures[6].2[3] = 5; }
    if twin == "missing" { pictures.remove(1); }
    if twin == "ambiguous" { pictures.push(pictures[1].clone()); }
    let initial = initial.clone();
    if matches!(twin, "camera_record" | "camera_history" | "layout" | "panel") {
        let row = if twin == "camera_record" { "view.reset" } else { "panel" };
        let history = match twin { "camera_history" => "moves", "layout" => "layout", _ => "none" };
        let Value::Array(entries) = change(&mut report,"entries") else { unreachable!() };
        let epoch = v(entries.last().unwrap(), "epoch").clone();
        entries.push(object([("frame", int(6)), ("epoch", epoch), ("row", text(row)), ("history", text(history))]));
        pictures[5].3 = 6;
        pictures[6].3 = 6;
    }
    let judge = |strict| c600_k2_judge::m1::judge(&report, &bodies, &choices, &pictures, Ok(&initial), strict);
    if twin == "superseded" { assert_eq!(judge(false), c600_k2_judge::m1::Outcome::Passed); }
    let answer = judge(true);
    assert_eq!(format!("{answer:?}"), expected, "{twin}");
}

#[test] fn J4_old_picture() { b1("old", "Failed"); }
#[test] fn J4_equal_word_replacement() { b1("replaced", "Failed"); }
#[test] fn J4_finish_only() { b1("finish", "Unprovable"); }
#[test] fn J4_never_handed_over() { b1("unseen", "Failed"); }
#[test] fn J4_prefix() { b1("prefix", "Failed"); }
#[test] fn J4_skipped_head() { b1("skipped", "Failed"); }
#[test] fn J4_direct_turn() { b1("direct", "Failed"); }
#[test] fn J4_two_commits_one_input() { b1("double", "Failed"); }
#[test] fn J4_no_confirmed_frame() { b1("unconfirmed", "Unprovable"); }
#[test] fn J4_missing_refusal() { b1("refusal", "Unprovable"); }
#[test] fn J4_camera_still_away() { b1("away", "Failed"); }
#[test] fn J4_success() { b1("success", "Passed"); }
#[test] fn J4_drawn_and_passed_over() { b1("passed_over", "Unprovable"); }
#[test] fn J4_superseded_before_adoption() { b1("superseded", "Failed"); }
#[test] fn J4_unknown_job() { b1("unknown_job", "Unprovable"); }
#[test] fn J4_camera_record() { b1("camera_record", "Failed"); }
#[test] fn J5_camera_history() { b1("camera_history", "Unprovable"); }
#[test] fn J5_camera_layout() { b1("layout", "Unprovable"); }
#[test] fn J5_outside_frames() { b1("outside", "Passed"); }
#[test] fn J4_panel() { b1("panel", "Passed"); }
#[test] fn J4_same_epoch() { b1("same_epoch", "Unprovable"); }
#[test] fn J4_automatic_target() { b1("automatic", "Unprovable"); }
#[test] fn J4_not_a_turn() { b1("word", "Failed"); }
#[test] fn J4_wrong_literal() { b1("literal", "Contradiction"); }
#[test] fn J4_no_window_event() { b1("no_window", "Unprovable"); }
#[test] fn J4_recreated_surface() { b1("surface", "Unprovable"); }
#[test] fn J4_missing_picture() { b1("missing", "Unprovable"); }
#[test] fn J4_ambiguous_picture() { b1("ambiguous", "Unprovable"); }
#[test] fn J4_ticket_comes_after_worker() { b1("ticket", "Passed"); }
#[test] fn J4_old_home_frame() { b1("old_home", "Unprovable"); }
#[test] fn J4_scrub_after_delivery() { b1("later_prefix", "Failed"); }
