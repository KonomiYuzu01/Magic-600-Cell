//! Real driver record, host with fake device and replay. Only the inputs and picture matches are supplied.
use super::*;
use c600_k2_judge::m1::{judge, Outcome::*};
use std::sync::OnceLock;

fn driver(args: &[&str]) -> Value {
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../renderer/bridge/host/tests/evidence/joint.py");
    // The bridge's vendored dependencies must not replace artifacts still needed by rustdoc.
    let target = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("j4-bridge");
    let out = Command::new("python").env("CARGO_TARGET_DIR", target)
        .arg("-B").arg(script).args(args).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    json::parse(&out.stdout).unwrap()
}

fn play(twin: &str, expected: c600_k2_judge::m1::Outcome) {
    if std::env::consts::OS != "windows" { return }
    static PROGRAMS: OnceLock<String> = OnceLock::new();
    let programs = PROGRAMS.get_or_init(|| driver(&[]).canonical());
    let mut copy = Copy::new(&format!("joint-{twin}"));
    let output = driver(&[copy.root.to_str().unwrap(), twin, &c600_kernel::build(), programs, &jumble_pin().canonical()]);
    let info = output.as_array().unwrap();
    let dir = &copy.root;
    let task = if twin.starts_with('M') { twin.split('_').next().unwrap() } else { "M1" };
    copy.folder = copy.root.join("world").join(if task=="M2" {"M1"} else {task}).join("session");
    let ends = copy.root.join("ends-1.json");
    let mut folders = vec![copy.folder.clone()];
    if twin == "second" { folders.push(copy.root.join("world/M4/session")); }
    evidence(&dir.join("stream.jsonl"), &ends, &folders).unwrap();
    let sealed = json::parse(&fs::read(ends).unwrap()).unwrap();
    let mut seal = v(&sealed, "solves").as_array().unwrap()[0].clone();
    if task != "M1" {
        let Value::Object(fields) = &mut seal else { unreachable!() };
        fields.insert("jumble".into(), jumble_pin());
        if task == "M3" {
            fields.insert("pieces".into(),Value::Array(["X","Z"].map(|k| v(&info[2],k).clone()).into()));
        }
    }
    let report = copy.judge(&seal, 0);
    let bodies = |file| -> Vec<Value> {
        fs::read_to_string(dir.join(file)).unwrap().lines().skip(1)
            .map(|line| v(&json::parse(line.as_bytes()).unwrap(), "body").clone()).collect()
    };
    let rows = bodies("stream.jsonl");
    let choices = bodies("choices.jsonl");
    let initial = &info[0];
    let prepared = match task { "M8" => 3, "M3" => 5, _ => 0 };
    if prepared > 0 {
        assert_eq!(v(actions(&report)[prepared-1], "after"), initial);
    } else {
        assert_eq!(v(actions(&report)[prepared], "before"), initial);
    }
    let num = |r: &Value| r.as_i64().unwrap() as u64;
    let deliveries: Vec<_> = rows.iter().filter(|r| is(r, "delivery")).collect();
    let mut pictures = Vec::new();
    for (i, picture) in info[1].as_array().unwrap().iter().enumerate() {
        let pair = picture.as_array().unwrap();
        let index = num(&pair[0]);
        // A standing picture has no rows after its first delivery: the newest one up to this frame shows the same.
        let mut own = deliveries.iter().filter(|r| v(r, "launch") == &pair[2]);
        let first = num(v(own.clone().next().expect("a delivery in each launch"), "frame"));
        let ack = own.rfind(|r| num(v(r, "frame")) < first + num(&pair[3])).unwrap();
        let key = ["epoch","id","row","frame"].map(|k| num(v(ack, k)));
        pictures.push((i as u64 + 1, text(&sha256_hex(index.to_string().as_bytes())), key, num(&pair[1])));
    }
    let first = rows.iter().find(|r| is(r,"handed")).unwrap();
    assert_eq!(num(v(first, "order")), prepared as u64);
    if twin == task || twin == "plain" {
        use c600_k2_judge::m1::{m2,m3,m4,m7,m8};
        let mut failed = rows.clone();
        match task {
            "M1" => *change(failed.iter_mut().rfind(|r| is(r,"frame")).unwrap(),"state") = text(&sha256_hex(b"away")),
            "M7" => *change(failed.iter_mut().find(|r| is(r,"refused")).unwrap(),"command") = text(&sha256_hex(b"other")),
            "M8" => *change(failed.iter_mut().find(|r| is(r,"actions")).unwrap(),"id") = int(999),
            _ => {
                let row = if task=="M2" { "twist.apply" } else { "macro.add" };
                let step = failed.iter_mut().find(|r| is(r,"dispatch") && v(r,"row")==&text(&sha256_hex(row.as_bytes()))).unwrap();
                *change(step,"press") = int(0);
                *change(step,"events") = int(0);
            }
        }
        attack::pair(task,if task=="M8" {6} else {120},&rows,&choices,&failed,|stream,driver| match task {
            "M1" => judge(&report,stream,driver,&pictures,Ok(initial),true),
            "M2" => m2(&report,stream,driver,&pictures,Ok(initial)).0,
            "M3" => m3(&report,stream,driver,&pictures,Ok(initial),&info[2]).0,
            "M4" => m4(&report,stream,driver,&pictures,Ok(initial)).0,
            "M7" => m7(&report,stream,driver,&pictures,Ok(initial)).0,
            "M8" => m8(&report,stream,driver,&pictures,Ok(initial)).0,
            _ => unreachable!(),
        });
    }
    if task=="M2" {
        assert!(rows.iter().any(|r|is(r,"past")));
        assert!(rows.iter().any(|r|is(r,"state")));
        return m2::trials(twin,&report,&rows,&choices,&pictures,initial);
    }
    if matches!(twin,"M4_rollback"|"M4_turns") {
        let check = |stream:&[Value]| c600_k2_judge::m1::m4(&report,stream,&choices,&pictures,Ok(initial));
        // Only the turns have a way back over several steps in one press.
        let (kind,row) = if twin=="M4_turns" { ("rollback_step","session.rollback") } else { ("undo","desk.undo") };
        assert_eq!(actions(&report).iter().filter(|r| is(r,kind) && v(r,"row")==&text(row)).count(),2);
        assert_eq!(check(&rows),(Passed,[Passed;5]),"{twin}");
        let mut duplicate = rows.clone();
        let mut commands = duplicate.iter_mut().filter(|r| is(r,"dispatch") && v(r,"row")==&text(&sha256_hex(b"twist.apply")));
        let press = v(commands.next().unwrap(),"press").clone();
        *change(commands.next().unwrap(),"press") = press;
        assert_eq!(check(&duplicate).0,Failed);
        return
    }
    if matches!(twin,"M4_unbroken"|"M4_twice"|"M4_reopen"|"M4_again") {
        if twin=="M4_again" {
            let uses:Vec<_> = actions(&report).into_iter().filter(|e|is(e,"word")).collect();
            assert_eq!(uses.len(),2);
            assert_eq!(v(uses[0],"recording"),v(uses[1],"recording"));
        }
        let (all,lines) = c600_k2_judge::m1::m4(&report,&rows,&choices,&pictures,Ok(initial));
        assert_eq!((all,lines),(Failed,[Passed,Passed,Passed,Failed,Passed]),"{twin}");
        return
    }
    if matches!(twin,"M3_undo"|"M3_undo_auto"|"M3_import") {
        let (all,lines) = c600_k2_judge::m1::m3(&report,&rows,&choices,&pictures,Ok(initial),&info[2]);
        if twin == "M3_undo" {
            assert_eq!((all,lines),(Passed,[Passed;5]),"{twin}");
            // A value that the program chose must not pass because a solver undo or redo stands behind it.
            for row_name in ["macro.add", "setup.row.use"] {
                let mut stream = rows.to_vec();
                let r = stream.iter_mut().find(|r| is(r,"dispatch") && v(r,"row")==&text(&sha256_hex(row_name.as_bytes()))).unwrap();
                *change(r,"press") = int(0);
                let (a, l) = c600_k2_judge::m1::m3(&report,&stream,&choices,&pictures,Ok(initial),&info[2]);
                assert_eq!((a, l[0]), (Failed, Failed), "{twin} program-chosen {row_name}");
            }
        } else {
            assert_eq!((all, lines[0]), (Failed, Failed), "{twin} got {lines:?}");
        }
        return
    }
    if matches!(twin,"M4_undo"|"M4_undo_auto"|"M4_import") {
        let (all,lines) = c600_k2_judge::m1::m4(&report,&rows,&choices,&pictures,Ok(initial));
        match twin {
            "M4_undo" => assert_eq!((all,lines),(Passed,[Passed;5]),"{twin}"),
            "M4_undo_auto" => assert_eq!((all,lines[3]),(Failed,Failed),"{twin} got {lines:?}"),
            _ => assert_eq!((all,lines[2]),(Failed,Failed),"{twin} got {lines:?}"),
        }
        return
    }
    if matches!(task,"M3"|"M4") {
        return library_trials(task, &report, &rows, &choices, &pictures, initial, &info[2]);
    }
    if task != "M1" && twin != task {
        use c600_k2_judge::m1::{m7, m8};
        if task == "M7" {
            assert_eq!(m7(&report,&rows,&choices,&pictures,Ok(initial)), (Passed,[Passed;3]), "{twin}");
            let mut wrong = rows.clone();
            *change(wrong.iter_mut().find(|r| is(r,"refused")).unwrap(),"command") = text(&sha256_hex(b"other"));
            assert_eq!(m7(&report,&wrong,&choices,&pictures,Ok(initial)), (Failed,[Passed,Failed,Passed]), "best episode");
            return
        }
        if twin == "M8_cancel" {
            assert!(rows.iter().any(|r| is(r,"end") && v(r,"fate")==&text("cancelled")));
        } else {
            assert_eq!(rows.iter().filter(|r| is(r,"rows")).count(), 2, "{twin}");
        }
        let (all,lines) = m8(&report,&rows,&choices,&pictures,Ok(initial));
        if twin == "M8_uncommitted" {
            assert_eq!((all, lines[1], lines[2]), (Failed,Passed,Failed), "last live C58 display");
        } else {
            assert_eq!((all,lines), (Passed,[Passed;5]), "{twin}");
        }
        if twin == "M8_other" {
            let mut wrong = rows.clone();
            *change(wrong.iter_mut().find(|r| is(r,"decision")).unwrap(),"look") = int(57);
            let (all,lines) = m8(&report,&wrong,&choices,&pictures,Ok(initial));
            assert_eq!((all,lines[0]), (Failed,Failed), "other cap also needs its name");
        }
        return
    }
    if task != "M1" {
        return trials(task, &report, &rows, &choices, &pictures, initial);
    }
    if twin == "draft" {
        assert_eq!(v(actions(&report).last().unwrap(), "row"), &text("operation.phase.append_twist"));
    }
    if twin == "unknown" {
        assert!(choices.iter().any(|r| r.get("outcome") == Some(&text("unknown"))));
    }
    if twin.starts_with("retry") {
        if twin == "retry_draft" { assert_eq!(v(actions(&report)[2],"row"), &text("operation.phase.append_twist")); }
        let assignments: Vec<_> = rows.iter().filter(|r| is(r,"handed") && num(v(r,"order")) == 2).collect();
        assert_eq!(assignments.len(), 2);
    }
    assert_eq!(judge(&report, &rows, &choices, &pictures, Ok(initial), true), expected, "{twin}");
}

#[test] fn joint_m1() { play("plain", Passed); }
mod m2;
#[test] fn j5c_m2() { play("M2",Passed); }
#[test] fn j5c_m2_again() { play("M2_again",Passed); }
#[test] fn j5c_m2_redo() { play("M2_redo",Passed); }
#[test] fn joint_library_m3() { play("M3", Passed); }
#[test] fn joint_library_m4() { play("M4", Passed); }
#[test] fn joint_library_same_epoch() { play("M4_unbroken", Failed); }
#[test] fn joint_library_two_uses() { play("M4_twice", Failed); }
#[test] fn j5c_record_rollback() { play("M4_rollback", Passed); }
#[test] fn j5c_turn_rollback() { play("M4_turns", Passed); }
#[test] fn j5c_restored_save() { play("M4_again", Failed); }
#[test] fn joint_m4_reopen_same_launch() { play("M4_reopen", Failed); }
#[test] fn joint_m3_undo_mistake() { play("M3_undo", Passed); }
#[test] fn joint_m4_undo_mistake() { play("M4_undo", Passed); }
#[test] fn joint_m3_undo_automatic() { play("M3_undo_auto", Failed); }
#[test] fn joint_m4_undo_automatic() { play("M4_undo_auto", Failed); }
#[test] fn joint_m3_import_from_history() { play("M3_import", Failed); }
#[test] fn joint_m4_import_recorded() { play("M4_import", Failed); }

fn library_trials(task: &str, report: &Value, rows: &[Value], choices: &[Value],
                  pictures: &[c600_k2_judge::m1::Picture], initial: &Value, operands: &Value) {
    use c600_k2_judge::m1::*;
    let mut errors = Vec::new();
    let mut test = |case: &str, line: usize, want: Outcome, journal: &Value, stream: &[Value]| {
        let (all,lines) = if task=="M3" {
            m3(journal,stream,choices,pictures,Ok(initial),operands)
        } else {
            m4(journal,stream,choices,pictures,Ok(initial))
        };
        if all != want || lines[line-1] != want || want == Passed && lines != [Passed;5] {
            errors.push(format!("{task}.{line} {case} got {all:?} {lines:?}, wanted {want:?}"));
        }
    };
    let alter = |key: &str, k: &str, val: Value| {
        let mut journal = report.clone();
        let Value::Array(entries) = change(&mut journal,"entries") else { unreachable!() };
        let entry = entries.iter_mut().rev().find(|e| e.get("row")==Some(&text(key)) || is(e,key)).unwrap();
        let Value::Object(fields) = entry else { unreachable!() };
        fields.insert(k.into(),val);
        journal
    };
    let zero = |name: &str| {
        let mut stream = rows.to_vec();
        let r = stream.iter_mut().rev().find(|r| is(r,"dispatch") && v(r,"row")==&text(&sha256_hex(name.as_bytes()))).unwrap();
        *change(r,"press")=int(0);
        stream
    };
    test("joint",1,Passed,report,rows);
    let preview = if task=="M3" {2} else {4};
    let mut hidden = rows.to_vec();
    for r in hidden.iter_mut().filter(|r| is(r,"frame")) { *change(r,"previews")=int(0); }
    test("pane hidden",preview,Failed,report,&hidden);
    test("missing completion",preview,Unprovable,report,&rows.iter().filter(|r| !is(r,"previews")).cloned().collect::<Vec<_>>());
    let mut other = rows.to_vec();
    let preview_row = other.iter_mut().rev().find(|r| is(r,"previews")).unwrap();
    *change(preview_row,"command") = text(&sha256_hex(b"other draft"));
    test("other draft",preview,Failed,report,&other);
    let mut ticket = rows.to_vec();
    let route = ticket.iter_mut().find(|r| is(r,"dispatch") && v(r,"row")==&text(&sha256_hex(b"macro.add"))).unwrap();
    let press = v(route,"press").clone();
    *change(route,"events")=int(490);
    *change(route,"press")=int(0);
    let at = ticket.iter().rposition(|r| is(r,"closing")).unwrap();
    let mut late = ticket[at].clone();
    let Value::Object(fields) = &mut late else { unreachable!() };
    fields.remove("opening");
    fields.insert("kind".into(),text("pressed"));
    fields.insert("id".into(),int(490));
    fields.insert("press".into(),press);
    for r in ticket[at..].iter_mut().filter(|r| v(r,"from")==&text("host")) {
        *change(r,"seq") = Value::Int(v(r,"seq").as_i64().unwrap()+1);
    }
    ticket.insert(at,late);
    test("posted key",1,Passed,report,&ticket);
    test("imported part",preview,Failed,&alter("word","import",text("parts")),rows);
    let mut presses = Vec::new();
    let mut other = |case: &str, want: Outcome, stream: &[Value], driver: &[Value]| {
        let (all,lines) = if task=="M3" {
            m3(report,stream,driver,pictures,Ok(initial),operands)
        } else {
            m4(report,stream,driver,pictures,Ok(initial))
        };
        if all != want || lines[preview-1] != want {
            presses.push(format!("{task}.{preview} {case} got {all:?} {lines:?}, wanted {want:?}"));
        }
    };
    // The code editor took the key of the commit, so the window heard no press and its dispatch names none.
    let mut taken = rows.to_vec();
    let at = taken.iter().rposition(|r| is(r,"dispatch") && v(r,"row")==&text(&sha256_hex(b"operation.execute"))).unwrap();
    let (key,when,launch) = (v(&taken[at],"press").clone(),v(&taken[at],"at").as_i64(),v(&taken[at],"launch").clone());
    *change(&mut taken[at],"press")=int(0);
    taken.retain(|r| !is(r,"press") || v(r,"id")!=&key);
    let mut one_key = choices.to_vec();
    for r in one_key.iter_mut().filter(|r| is(r,"press")) {
        let Value::Object(fields) = r else { unreachable!() };
        fields.insert("keys".into(),int(1));
    }
    other("the editor's key",Passed,&taken,&one_key);
    let mut two_keys = rows.to_vec();
    *change(&mut two_keys[at],"press")=int(0);
    other("a key that the window heard",Unprovable,&two_keys,&one_key);
    let press = one_key.iter().rfind(|r| is(r,"press") && v(r,"launch")==&launch && v(r,"at").as_i64()<=when).unwrap();
    let press = v(press,"press").clone();
    one_key.retain(|r| r.get("press")!=Some(&press));
    other("no press at all",Failed,&taken,&one_key);
    // Every picture was handed over, and only the first of them had come for certain.
    let mut unsure = choices.to_vec();
    for r in unsure.iter_mut().filter(|r| is(r,"decision")) { *change(r,"delivery")=int(1); }
    other("a picture on its way",Unprovable,rows,&unsure);
    if task=="M3" {
        for r in unsure.iter_mut().filter(|r| is(r,"decision")) { *change(r,"handed")=int(1); }
        other("a picture that was never sent",Failed,rows,&unsure);
    }
    assert!(presses.is_empty(),"{}",presses.join("\n"));
    if task=="M3" {
        let mut missed = report.clone();
        let Value::Array(entries) = change(&mut missed,"entries") else { unreachable!() };
        let x = v(operands,"X").canonical();
        for e in entries.iter_mut().rev().take(2) {
            *change(change(e,"home"),&x) = Value::Bool(false);
        }
        let (all,lines) = m3(&missed,rows,choices,pictures,Ok(initial),operands);
        assert_eq!((all,lines[0],lines[1],lines[2]),(Failed,Passed,Failed,Failed),"roles still chosen");
        for name in ["buffer.assign","macro.select","macro.add","setup.row.use"] {
            test(name,1,Failed,report,&zero(name));
        }
        test("wrong conjugate",2,Failed,&alter("word","steps",Value::Array(vec![int(1)])),rows);
        test("no single origin",2,Unprovable,&alter("word","origin",Value::Null),rows);
        // A note that knows no origin and no import does not say that the solver made it here.
        for name in ["macro.add","setup.row.use"] {
            test("nobody knows who chose it",1,Unprovable,&alter(name,"origin",Value::Null),rows);
        }
        test("release then relock",3,Failed,&alter("macro.add","orbits",Value::Array(vec![])),rows);
        test("automatic target",4,Failed,report,&zero("target.current.set"));
        let mut commit_target = report.clone();
        let Value::Array(entries) = change(&mut commit_target,"entries") else { unreachable!() };
        let word = entries.iter_mut().rev().find(|e| is(e,"word")).unwrap();
        let Value::Object(recs) = change(word,"records") else { unreachable!() };
        recs.insert("solving/target".into(), object([("pin", object([])), ("value", object([("piece", v(operands,"Z").clone()), ("destination", v(operands,"Z").clone())]))]));
        test("commit sets next target",4,Failed,&commit_target,rows);
        test("wrong solved digest",5,Failed,&alter("genesis","after",initial.clone()),rows);
        let mut swapped = operands.clone();
        *change(&mut swapped,"A") = v(operands,"B").clone();
        *change(&mut swapped,"B") = v(operands,"A").clone();
        let (all,lines) = m3(report,rows,choices,pictures,Ok(initial),&swapped);
        if (all,lines) != (Passed,[Passed;5]) {
            errors.push(format!("M3.1 swapped buffers got {all:?} {lines:?}, wanted Passed"));
        }
        let mut dup = operands.clone();
        *change(&mut dup,"B") = v(operands,"A").clone();
        let (all,lines) = m3(report,rows,choices,pictures,Ok(initial),&dup);
        if (all,lines[0]) != (Failed,Failed) {
            errors.push(format!("M3.1 duplicate buffer got {all:?} {lines:?}, wanted Failed"));
        }
    } else {
        test("identity",1,Failed,&alter("recording","effect_size",int(0)),rows);
        test("one turn repeated",1,Failed,&alter("recording","steps",Value::Array(vec![int(2),int(2)])),rows);
        test("intervening turn",2,Failed,&alter("recording.convert","kind",text("turn")),rows);
        test("unsaid",3,Failed,&alter("macro.save","recording",text("unsaid")),rows);
        test("import",3,Failed,&alter("macro.save","import",text("whole")),rows);
        for (name,line) in [("recording.convert",3),("macro.save",3),("macro.add",4)] {
            test("nobody knows who made it",line,Unprovable,&alter(name,"origin",Value::Null),rows);
        }
        test("automatic convert",3,Failed,report,&zero("recording.convert"));
        test("automatic save",3,Failed,report,&zero("macro.save"));
        test("no library add",4,Failed,report,&zero("macro.add"));
        test("wrong content",5,Failed,&alter("word","origin_digest",text(&sha256_hex(b"other"))),rows);
        test("typed copy",5,Failed,&alter("word","origin",object([("kind",text("typed"))])),rows);
        test("no single origin",5,Unprovable,&alter("word","origin",Value::Null),rows);
        test("other version",5,Failed,&alter("word","origin",object([("kind",text("macro")),
            ("record",text("macro/mine")),("version",int(2))])),rows);
    }
    assert!(errors.is_empty(),"{}",errors.join("\n"));
}
#[test] fn lost_press() { play("zero", Unprovable); }
#[test] fn early_trip() { play("early", Passed); }
#[test] fn draft_during_trip() { play("draft", Passed); }
#[test] fn pending_redo() { play("pending", Unprovable); }
#[test] fn another_opening() { play("second", Passed); }
#[test] fn retry_handed() { play("retry", Passed); }
#[test] fn j5_retry_after_draft() { play("retry_draft", Passed); }
#[test] fn resize_only() { play("resize", Unprovable); }
#[test] fn away_again() { play("away", Failed); }
#[test] fn unknown_camera_press() { play("unknown", Unprovable); }

#[test] fn joint_m7() { play("M7", Passed); }
#[test] fn joint_m8() { play("M8", Passed); }
#[test] fn j5_empty_episode_first() { play("M7_again", Passed); }
#[test] fn j5_late_other_cap() { play("M8_other", Passed); }
#[test] fn j5_uncommitted() { play("M8_uncommitted", Failed); }
#[test] fn j5_after_commit() { play("M8_again", Passed); }
#[test] fn j5_read_twice() { play("M8_twice", Passed); }
#[test] fn j5_cancel_then_choose() { play("M8_cancel", Passed); }

fn trials(task: &str, report: &Value, rows: &[Value], choices: &[Value],
          pictures: &[c600_k2_judge::m1::Picture], initial: &Value) {
    use c600_k2_judge::m1::*;
    let check = |journal: &Value, stream: &[Value]| {
        if task == "M7" {
            let (all, lines) = m7(journal, stream, choices, pictures, Ok(initial));
            (all,lines.to_vec())
        } else {
            let (all, lines) = m8(journal, stream, choices, pictures, Ok(initial));
            (all,lines.to_vec())
        }
    };
    let mut errors = vec![];
    let mut test = |case: &str, line: usize, want: Outcome, journal: &Value, stream: &[Value]| {
        let (all, lines) = check(journal, stream);
        if all != want || lines[line] != want || want == Passed && !lines.iter().all(|v| *v == Passed) {
            errors.push(format!("{case}: {all:?}, {lines:?} instead of {want:?} at {}",line+1));
        }
    };
    let mutate = |kind: &str, key: &str, value: Value| {
        let mut stream = rows.to_vec();
        let record = stream.iter_mut().find(|r| is(r,kind)).unwrap_or_else(|| panic!("missing {kind}"));
        *change(record,key) = value;
        stream
    };
    let insert = |stream: &mut Vec<Value>, at: usize, mut extra: Value| {
        *change(&mut extra,"seq") = v(&stream[at],"seq").clone();
        for r in &mut stream[at..] {
            if let Some(n) = r.get("seq") { *change(r,"seq") = int(n.as_i64().unwrap() as usize+1); }
        }
        stream.insert(at,extra);
    };
    let alter = |index: usize, key: &str, value: Value| {
        let mut journal = report.clone();
        let Value::Array(entries) = change(&mut journal,"entries") else { unreachable!() };
        let entry = entries.iter_mut().filter(|e| e.get("number").is_some()).nth(index).unwrap();
        *change(entry,key) = value;
        journal
    };
    test(task,0,Passed,report,rows);
    let mut again = rows.to_vec();
    let mut opened = rows.iter().find(|r| is(r,"opening")).unwrap().clone();
    *change(&mut opened,"epoch") = int(77);
    let close = |kind: &str| rows.iter().rfind(|r| is(r,kind)).unwrap().clone();
    for mut r in [opened,close("closing"),close("stop"),close("exit")] {
        *change(&mut r,"launch") = int(2);
        again.push(r);
    }
    let mut resumed = report.clone();
    let Value::Array(entries) = change(&mut resumed,"entries") else { unreachable!() };
    let mut epoch = entries.iter().rfind(|e| is(e,"epoch")).unwrap().clone();
    *change(&mut epoch,"epoch") = int(77);
    entries.push(epoch);
    test("opened again without a step",0,Passed,&resumed,&again);
    if task == "M7" {
        // Insert a non-moving layout write after the turn. Its action and replay entry
        // are the current head at the refusal, but it needs no new device revision.
        let mut journal = report.clone();
        let Value::Array(entries) = change(&mut journal,"entries") else { unreachable!() };
        let turn = entries.iter().position(|e| e.get("number")==Some(&int(2))).unwrap();
        let mut layout = entries[turn].clone();
        *change(&mut layout,"row") = text("work.layout.set");
        *change(&mut layout,"kind") = text("layout_change");
        *change(&mut layout,"history") = text("layout");
        *change(&mut layout,"before") = v(&layout,"after").clone();
        *change(&mut layout,"number") = int(3);
        for entry in &mut entries[turn+1..] {
            if let Some(n) = entry.get("number") { *change(entry,"number") = int(n.as_i64().unwrap() as usize+1); }
        }
        entries.insert(turn+1,layout);
        let mut stream = rows.to_vec();
        let at = stream.iter().position(|r| is(r,"action") && v(r,"order")==&int(2)).unwrap();
        let mut write = stream[at].clone();
        *change(&mut write,"order") = int(3);
        for r in stream.iter_mut().filter(|r| is(r,"action") || is(r,"handed")) {
            let order = v(r,"order").as_i64().unwrap() as usize;
            if order > 2 { *change(r,"order") = int(order+1); }
        }
        insert(&mut stream,at+1,write);
        test("layout at refusal",1,Passed,&journal,&stream);
        test("never left lattice",0,Failed,&alter(1,"off_lattice",int(0)),rows);
        test("wrong reason",1,Failed,report,&mutate("refused","command",text(&sha256_hex(b"other"))));
        test("changed",1,Failed,report,&mutate("refused","actions",int(1)));
        test("no receipt",1,Unprovable,report,&rows.iter().filter(|r| !is(r,"refused")).cloned().collect::<Vec<_>>());
        test("no solver",1,Unprovable,report,&{
            let refused = rows.iter().find(|r| is(r,"refused")).unwrap();
            let mut stream = rows.to_vec();
            let d = stream.iter_mut().find(|r| is(r,"dispatch") && v(r,"id")==v(refused,"id")).unwrap();
            *change(d,"press")=int(0);
            stream
        });
        test("other labels",2,Failed,&alter(0,"before",text(&sha256_hex(b"other"))),rows);
    } else {
        test("automatic",0,Unprovable,report,&mutate("decision","press",int(0)));
        let mut posted = rows.to_vec();
        let at = posted.iter().position(|r| is(r,"dispatch") && v(r,"row")==&text(&sha256_hex(b"jumble.repair.list"))).unwrap();
        let ticket = row(1,"pressed",[("id",int(123)), ("press",v(&posted[at],"press").clone()),
            ("at",v(&posted[at],"at").clone()), ("seq",int(0))]);
        *change(&mut posted[at],"press") = int(0);
        *change(&mut posted[at],"events") = int(123);
        test("missing ticket",0,Unprovable,report,&posted);
        insert(&mut posted,at,ticket);
        test("posted key",0,Passed,report,&posted);
        // The chosen preview is already up. A subsequent job is cancelled before the commit and publishes nothing.
        let mut cancelled = rows.to_vec();
        let commit = rows.iter().position(|r| is(r,"dispatch") && v(r,"row")==&text(&sha256_hex(b"jumble.word.commit"))).unwrap();
        let after = rows[..commit].iter().rposition(|r| is(r,"press")).unwrap();
        let mut request = rows[at].clone();
        let command = text(&sha256_hex(b"another list"));
        *change(&mut request,"id") = int(991);
        *change(&mut request,"press") = v(&rows[after],"id").clone();
        *change(&mut request,"at") = v(&rows[after],"at").clone();
        let work = |kind: &str, what: &str, id: usize, fate: &str| row(1,kind,[
            ("seq",int(0)),("at",v(&rows[after],"at").clone()),("work",text(what)),("id",int(id)),
            ("command",command.clone()),("opening",int(1)),("fate",text(fate))]);
        for (i,r) in [work("begin","dispatch",991,""),request,work("end","dispatch",991,"running"),
            work("begin","job",992,""),work("end","job",992,"cancelled")].into_iter().enumerate() {
            insert(&mut cancelled,after+1+i,r);
        }
        test("cancel after staging",2,Passed,report,&cancelled);
        let mut sample = rows.to_vec();
        let name = sample.iter().position(|r| is(r,"decision")).unwrap();
        let mut early = sample.iter().find(|r| is(r,"events")).unwrap().clone();
        *change(&mut early,"at") = v(&sample[name-1],"at").clone();
        *change(&mut early,"id") = int(0);
        insert(&mut sample,name,early);
        test("sample before name",0,Failed,report,&sample);
        let mut folded = rows.to_vec();
        let display = folded.iter().position(|r| is(r,"events")).unwrap();
        let mut focused = folded[display].clone();
        *change(&mut focused,"actions") = int(1);
        insert(&mut folded,display+1,focused.clone());
        insert(&mut folded,display+2,focused);
        test("focus, fold and unfold",1,Passed,report,&folded);
        test("another cap",0,Failed,report,&mutate("decision","look",int(1)));
        test("preselected",0,Failed,report,&mutate("events","actions",int(1)));
        test("marked",1,Failed,report,&mutate("events","actions",int(1)));
        test("reordered",1,Failed,report,&mutate("rows","last",text(&sha256_hex(b"other"))));
        test("short",1,Failed,report,&mutate("rows","rows",int(0)));
        test("stale",1,Failed,report,&mutate("rows","actions",int(1)));
        test("stopped",1,Failed,report,&mutate("rows","actions",int(2)));
        test("another base",1,Failed,report,&mutate("rows","order",int(8)));
        test("not displayed",1,Unprovable,report,&rows.iter().filter(|r| !is(r,"events")).cloned().collect::<Vec<_>>());
        test("typed",2,Failed,report,&rows.iter().cloned().map(|mut r| {
            if is(&r,"dispatch") && v(&r,"row")==&text(&sha256_hex(b"operation.preview")) { *change(&mut r,"decision")=int(0) }
            r
        }).collect::<Vec<_>>());
        test("wrong list",2,Failed,report,&mutate("actions","id",int(999)));
        let mut replaced = rows.to_vec();
        let at = replaced.iter().position(|r| is(r,"actions")).unwrap();
        let mut replacement = replaced.iter().find(|r| is(r,"events")).unwrap().clone();
        *change(&mut replacement,"seq") = v(&replaced[at-1],"seq").clone();
        *change(&mut replacement,"id") = int(123);
        replaced.insert(at,replacement);
        test("replaced",2,Failed,report,&replaced);
        let mut old = choices.to_vec();
        *change(old.iter_mut().filter(|r| is(r,"decision")).nth(2).unwrap(),"delivery") = int(1);
        let (all,lines) = m8(report,rows,&old,pictures,Ok(initial));
        assert_eq!((all,lines[2]),(Unprovable,Unprovable),"a list on its way");
        *change(old.iter_mut().filter(|r| is(r,"decision")).nth(2).unwrap(),"handed") = int(1);
        let (all,lines) = m8(report,rows,&old,pictures,Ok(initial));
        assert_eq!((all,lines[2]),(Failed,Failed),"choice before delivery");
        // The real window picks and asks for the preview with one press, and tells the pick when the host has taken it.
        let mut later = rows.to_vec();
        let at = later.iter().position(|r| is(r,"actions")).unwrap();
        let pick = later.remove(at);
        let build = later.iter_mut().find(|r| is(r,"dispatch") && v(r,"row")==&text(&sha256_hex(b"operation.preview"))).unwrap();
        *change(build,"press") = v(&pick,"press").clone();
        *change(build,"at") = v(&pick,"at").clone();
        let at = later.iter().position(|r| is(r,"previews")).unwrap();
        insert(&mut later,at+1,pick.clone());
        test("picked with the preview",2,Passed,report,&later);
        let build = later.iter_mut().find(|r| is(r,"dispatch") && v(r,"row")==&text(&sha256_hex(b"operation.preview"))).unwrap();
        let own = rows.iter().find(|r| is(r,"dispatch") && v(r,"row")==&text(&sha256_hex(b"operation.preview"))).unwrap();
        *change(build,"press") = v(own,"press").clone();
        *change(build,"at") = v(own,"at").clone();
        test("picked after the preview",2,Failed,report,&later);
        test("wrong index",2,Failed,report,&mutate("actions","row",int(0)));
        test("not chosen",2,Unprovable,report,&rows.iter().filter(|r| !is(r,"actions")).cloned().collect::<Vec<_>>());
        // The commit is the first action behind the three of the start.
        test("nobody knows where the word came from",2,Unprovable,&alter(3,"origin",Value::Null),rows);
        test("typed word",2,Failed,&alter(3,"origin",object([("kind",text("typed"))])),rows);
        test("wrong delta",3,Failed,report,&mutate("actions","events",int(0)));
        test("partial undo",4,Failed,&alter(4,"target",int(2)),rows);
        test("partial redo",4,Failed,&alter(5,"target",int(2)),rows);
    }
    assert!(errors.is_empty(), "{}",errors.join("\n"));
}
