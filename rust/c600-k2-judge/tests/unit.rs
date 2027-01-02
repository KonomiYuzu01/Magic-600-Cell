//! Tests for M1 open points and `c600-k2-judge unit`: all "What must never happen" guards plus end-to-end units.
mod support;
#[allow(dead_code)]
mod attack;
mod broken;
mod long;
mod m9;
mod packed;
use c600_digest::sha256_hex;
use c600_k2_judge::m1::{self, Outcome::*};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use support::*;

fn int(n: usize) -> Value {
    Value::Int(n as i64)
}

fn hash(s: &str) -> Value {
    text(&sha256_hex(s.as_bytes()))
}

fn host<const N: usize>(launch: usize, kind: &str, own: [(&str, Value); N]) -> Value {
    let Value::Object(mut fields) = object(own) else { panic!() };
    fields.extend([("from", text("host")), ("kind", text(kind)), ("launch", int(launch))].map(|(k, v)| (k.into(), v)));
    Value::Object(fields)
}

fn drv<const N: usize>(launch: usize, kind: &str, at: usize, own: [(&str, Value); N]) -> Value {
    let Value::Object(mut fields) = object(own) else { panic!() };
    fields.extend(
        [("at", int(at)), ("from", text("driver")), ("kind", text(kind)), ("launch", int(launch))]
            .map(|(k, v)| (k.into(), v)),
    );
    Value::Object(fields)
}

fn make_chain(header: &Value, bodies: &[Value]) -> Vec<u8> {
    let mut out = header.canonical() + "\n";
    let mut prev = sha256_hex(header.canonical().as_bytes());
    for (i, body) in bodies.iter().enumerate() {
        let line = object([("body", body.clone()), ("n", int(i + 1)), ("prev", text(&prev))]).canonical();
        prev = sha256_hex(line.as_bytes());
        out += &(line + "\n");
    }
    out.into_bytes()
}

/// The lines of a log from its row `first` on, after the row with the digest `before`, and the digest of the last.
fn log_lines(rows: &[Value], first: usize, mut before: String) -> (String, String) {
    let mut out = String::new();
    for (i, row) in rows.iter().enumerate() {
        let Value::Object(mut fields) = row.clone() else { panic!() };
        fields.insert("before".into(), text(&before));
        fields.insert("n".into(), int(first + i));
        fields.insert("at".into(), int(1_700_000_000 + first + i));
        let line = Value::Object(fields).canonical() + "\n";
        before = sha256_hex(line.as_bytes());
        out += &line;
    }
    (out, before)
}

fn write_log(ev_dir: &Path, rows: &[Value]) {
    fs::create_dir_all(ev_dir).unwrap();
    fs::write(ev_dir.join("log-1.jsonl"), log_lines(rows, 1, String::new()).0).unwrap();
}

fn bodies(path: &Path) -> (Value, Vec<Value>) {
    let raw = fs::read_to_string(path).unwrap();
    let mut lines = raw.lines().map(|l| json::parse(l.as_bytes()).unwrap());
    (lines.next().unwrap(), lines.map(|l| v(&l, "body").clone()).collect())
}

fn is(r: &Value, kind: &str) -> bool {
    r.get("kind") == Some(&text(kind))
}

fn set(r: &mut Value, k: &str, to: Value) {
    let Value::Object(fields) = r else { panic!() };
    fields.insert(k.into(), to);
}

fn act(key: &str, with: &[&str]) -> Value {
    object([("do", text("press")), ("key", text(key)), ("with", Value::Array(with.iter().map(|k| text(k)).collect()))])
}

/// Scans journal frames into `(frame_count, byte_end, prefix_sha256)` plus parsed frame values.
fn journal_prefixes(bytes: &[u8]) -> (Vec<(u64, u64, String)>, Vec<Value>) {
    let mut at = 0usize;
    let mut prefixes = vec![(0u64, 0u64, sha256_hex(b""))];
    let mut parsed = Vec::new();
    while bytes.len() >= at + 40 {
        let n = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        let payload = &bytes[at + 8..at + 8 + n];
        parsed.push(json::parse(payload).unwrap());
        at += n + 40;
        prefixes.push((parsed.len() as u64, at as u64, sha256_hex(&bytes[..at])));
    }
    (prefixes, parsed)
}

/// A self-contained synthetic played unit on disk, mirroring `play.py`'s output.
struct Played {
    root: PathBuf,
    unit_dir: PathBuf,
    world_dir: PathBuf,
    record_dir: PathBuf,
    start_file: PathBuf,
    handoff_file: PathBuf,
}

impl Played {
    fn new(name: &str, unit_name: &str, task: &str, mode: &str) -> Self {
        let root = std::env::temp_dir().join(format!("k2-unit-{name}-{}", std::process::id()));
        if root.exists() {
            fs::remove_dir_all(&root).unwrap();
        }
        let unit_dir = root.join("unit");
        let ev_dir = unit_dir.join("evidence");
        let world_dir = root.join("worlds/world");
        let solve_dir = world_dir.join("session");
        let seg_name = format!("{}.evidence-1-{}", unit_name.replace('/', "."), "0".repeat(32));
        let record_dir = root.join("records").join(seg_name);
        fs::create_dir_all(ev_dir.join("frames")).unwrap();
        fs::create_dir_all(&record_dir).unwrap();

        let mut solve = Solve::new(&solve_dir);
        let hand = |layout: &str| object([("layout", object([("hand1", text(layout))]))]);
        // M11's start has moves and then a layout step. The unit opens it again.
        let (moves, prepared) = if mode.starts_with("m11_") { (3, 4) } else { (0, 0) };
        if prepared > 0 {
            [1, 2, 5].into_iter().for_each(|letter| solve.turn(letter));
            solve.send("work.layout.set", hand("YWJj"));
            solve = solve.reopen();
            match mode {
                "m11_set" => _ = solve.send("work.layout.set", hand("ZGVm")),
                "m11_line" => _ = solve.send("session.branch.select", object([("head", int(2)), ("confirm", Value::Bool(true))])),
                "m11_undo" => solve.step("layout.undo"),
                "m11_redo" => {
                    solve.step("layout.undo");
                    solve.step("layout.redo");
                    solve.send("work.layout.set", hand("ZGVm"));
                }
                _ => solve.step("session.undo"),
            }
        } else if mode.starts_with("m1") || mode == "m5_editor" {
            let (cap, rot) = solve.jumble_binding(0, 2);
            solve.send("operation.phase.append_twist", object([("cap", cap), ("rotation", rot), ("phase", text("Core"))]));
            solve.play_draft(c600_command::solving::draft_ref());
            solve.step("session.undo");
            solve.step("session.redo");
            if mode.starts_with("m1_layout") {
                solve.layout();
            }
            if mode.starts_with("m1_stored") || mode.starts_with("m1_arranged") {
                solve.send("work.layout.set", hand(if mode.starts_with("m1_arranged") { "AAAAYWJj" } else { "YWJj" }));
            }
        } else if mode.starts_with("line") {
            // The solver tries something on a line of their own, beside the one that stands, and may take it over.
            solve.turn(1);
            solve.turn(3);
            solve.send("session.branch.open", object([("at", int(1))]));
            solve.turn(5);
            solve.send("session.branch.select", object([("head", int(2)), ("confirm", Value::Bool(true))]));
            solve.step("session.undo");
            if mode == "line_taken" {
                solve.send("session.branch.take", object([("line", int(3))]));
            }
        } else if mode == "quick" {
            solve.turn(1);
            solve.turn(3);
        } else if mode == "twice" {
            solve.turn(1);
            solve = solve.reopen();
            solve.turn(3);
        } else if mode == "m5_ok" || mode == "m5_unpressed" || mode == "m5_imported" {
            solve.turn(1);
        } else if mode == "m5_log" {
            // The log of another solve turns the same cell.
            let other = root.join("other");
            let mut log = Solve::new(&other);
            let solved = log.layer.snapshot().digest().to_owned();
            log.turn(1);
            let state = log.layer.snapshot().digest().to_owned();
            drop(log);
            let line = v(v(&journal_prefixes(&fs::read(other.join("journal")).unwrap()).1[1], "transaction"), "recipe").clone();
            let checked = c600_command::CheckedFile { file: "files/log-1.c600log".into(), sha256: sha256_hex(b"log") };
            solve.import(checked, solved, line, &state);
        } else if mode.ends_with("_stored") {
            if mode == "m5_beside_stored" { solve.turn(1); }
            if mode == "m2_stored" { [1, 3].into_iter().for_each(|letter| solve.turn(letter)); }
            solve.send("work.layout.set", object([("layout", object([("hand1", text("YWJj"))]))]));
            if mode == "m5_first_stored" { solve.turn(1); }
            if mode == "m2_stored" { solve.step("session.undo"); }
        } else if mode == "m4_unsaid" {
            solve.record("take", |s| {
                s.turn(1);
                s.turn(3);
            });
            solve.convert("take", "draft");
            solve.save("mine", object([("recipe", Value::Array(vec![object([("kind", text("word")), ("moves", Value::Array(vec![int(1), int(3)]))])]))]));
            solve.play_saved("mine");
        } else if mode.starts_with("es") {
            solve.send("session.timer.start", object([]));
            solve.turn(1);
            if mode == "es_exit" {
                solve.layer.enable_journal_exit();
                solve.layer.leave(true);
                solve.send("app.exit", object([]));
            }
        }
        let mut seal = solve.close();
        let journal_bytes = fs::read(solve_dir.join("journal")).unwrap();
        if mode == "m5_imported" {
            let notes_path = solve_dir.join("notes");
            let notes = fs::read_to_string(&notes_path).unwrap();
            let mut edited = String::new();
            for line in notes.lines() {
                let mut v = json::parse(line.as_bytes()).unwrap();
                if let Value::Object(ref mut m) = v {
                    m.insert("import".into(), text("whole"));
                }
                edited.push_str(&v.canonical());
                edited.push('\n');
            }
            fs::write(&notes_path, edited.as_bytes()).unwrap();
        }
        let (prefixes, frames) = journal_prefixes(&journal_bytes);
        // The frames before the unit's opening: none, or the first one and those of the start's actions.
        let ahead = if prepared == 0 { 0 } else { 1 + prepared };
        let post = |order: usize| v(v(&frames[order], "transaction"), "post").clone();
        let initial = if prepared == 0 { v(&frames[0], "start").clone() } else { post(prepared) };
        let earlier = (prepared > 0).then(|| post(2));
        let genesis = sha256_hex(frames[0].canonical().as_bytes());
        let epoch = v(&frames[ahead], "epoch").clone();

        // Build host stream and driver choices with exact monotonic clocks and sequence numbers.
        let program_sha = sha256_hex(b"sealed-program");
        let files_digest = sha256_hex(b"start-fixture-files");
        let attempt = sha256_hex(format!("{}.evidence-1", unit_name.replace('/', ".")).as_bytes());
        let stream_header = object([
            ("attempt", text(&attempt)),
            ("build", text(&program_sha)),
            ("fixture", text(&files_digest)),
            ("format", text("c600-k2-evidence-1")),
            ("unit", text(unit_name)),
        ]);
        let choices_header = object([
            ("attempt", text(&attempt)),
            ("build", text(&program_sha)),
            ("fixture", text(&files_digest)),
            ("format", text("c600-k2-choices-1")),
            ("unit", text(unit_name)),
        ]);

        let mut raw_stream: Vec<Value> = Vec::new();
        let mut raw_choices: Vec<Value> = Vec::new();
        let mut handoff_pics: Vec<Value> = Vec::new();
        let mut seen_rows: Vec<Value> = Vec::new();

        let nonce = sha256_hex(&[1u8]);
        raw_stream.push(drv(1, "launch", 10_000, [("nonce", text(&nonce))]));
        raw_stream.push(host(1, "opening", [("opening", int(1)), ("genesis", text(&genesis)), ("epoch", epoch.clone())]));
        raw_stream.push(host(1, "handed", [("opening", int(1)), ("order", int(prepared)), ("id", int(10))]));
        raw_stream.push(host(1, "done", [("id", int(10)), ("state", initial.clone())]));

        let mut next_frame = 1usize;
        let mut next_look = 0usize;
        let mut next_press = 0usize;
        let mut dispatches = 0usize;
        let mut jobs = 0usize;
        let mut clock = 20_000usize;

        let push_frame = |raw_stream: &mut Vec<Value>, next_frame: &mut usize, clock: &mut usize, rev: usize, preview: usize, cam: &str| -> (usize, usize, usize) {
            let fno = *next_frame;
            *next_frame += 1;
            *clock += 1000;
            let submit_at = *clock;
            raw_stream.push(host(1, "frame", [
                ("epoch", int(7)), ("id", int(8)), ("row", int(9)), ("frame", int(fno)),
                ("order", int(rev)), ("previews", int(preview)), ("state", hash(cam)), ("actions", int(3)),
            ]));
            *clock += 1000;
            let deliv_at = *clock;
            raw_stream.push(host(1, "delivery", [("epoch", int(7)), ("id", int(8)), ("row", int(9)), ("frame", int(fno))]));
            if let Some(state) = &earlier {
                let own = [("epoch", int(7)), ("id", int(8)), ("row", int(9)), ("frame", int(fno)), ("order", int(2)), ("state", state.clone())];
                raw_stream.push(host(1, "past", own));
            }
            (fno, submit_at, deliv_at)
        };

        let record_look = |raw_choices: &mut Vec<Value>, handoff_pics: &mut Vec<Value>, seen_rows: &mut Vec<Value>,
                           next_look: &mut usize, next_press: &mut usize, clock: &mut usize,
                           fno: usize, rev: usize, preview: usize, cam: &str, submit_at: usize, deliv_at: usize,
                           prefix_frames: u64, with_decision: bool| {
            *next_look += 1;
            *clock += 10_000;
            let look_at = *clock;
            let nl = *next_look;
            let img = sha256_hex(format!("img-{nl}").as_bytes());
            fs::write(ev_dir.join(format!("frames/{img}.png")),format!("img-{nl}")).unwrap();
            let (_, byte_len, ref pref_sha) = prefixes[prefix_frames as usize];
            let jpair = Value::Array(vec![Value::Int(byte_len as i64), text(pref_sha)]);
            seen_rows.push(object([
                ("kind", text("seen")),
                ("active", int(nl)),
                ("frame", text(&img)),
                ("journal", jpair.clone()),
                ("previews", int(0)),
                ("capture", Value::Array(vec![int(look_at - 100), int(look_at - 50)])),
            ]));
            raw_choices.push(drv(1, "look", look_at, [
                ("look", int(nl)), ("frame", text(&img)), ("previews", int(0)), ("row", int(seen_rows.len() + 2)),
            ]));
            handoff_pics.push(object([
                ("launch", int(1)),
                ("look", int(nl)),
                ("image", text(&img)),
                ("journal", jpair),
                ("frame", object([
                    ("device", int(7)), ("surface", int(8)), ("generation", int(9)), ("sequence", int(fno)),
                    ("order", int(rev)), ("previews", int(preview)), ("state", hash(cam)), ("actions", int(3)),
                    ("submit_at", int(submit_at)), ("delivery_at", int(deliv_at)), ("past", Value::Array(vec![])),
                ])),
                ("reason", Value::Null),
            ]));
            if with_decision {
                *next_press += 1;
                let np = *next_press;
                raw_choices.push(drv(1, "delivery", look_at + 10, [
                    ("delivery", int(np)), ("look", int(nl)), ("row", int(100 + np)),
                ]));
                raw_choices.push(drv(1, "decision", look_at + 20, [
                    ("decision", int(np)), ("delivery", int(np)), ("handed", int(np)), ("row", int(200 + np)),
                ]));
                seen_rows.push(object([
                    ("kind", text("input")), ("active", int(nl)), ("action", act("K", &[])),
                ]));
                raw_choices.push(drv(1, "press", look_at + 30, [
                    ("press", int(np)), ("decision", int(np)), ("row", int(seen_rows.len() + 2)),
                ]));
            }
        };

        let (mut cur_f, mut cur_s, mut cur_d) = push_frame(&mut raw_stream, &mut next_frame, &mut clock, 10, 0, "home");
        let mut cur_rev = 10usize;
        let mut cur_prev = 0usize;
        let mut cur_cam = "home";

        let txs: Vec<(u64, &Value)> = frames
            .iter()
            .enumerate()
            .skip(ahead)
            .filter_map(|(idx, f)| f.get("transaction").map(|tx| ((idx + 1) as u64, tx)))
            .collect();

        for (i, &(frame_no, tx)) in txs.iter().enumerate() {
            let order = v(tx, "order").as_i64().unwrap() as usize;
            let row_name = v(tx, "row").as_str().unwrap();
            let cmd = v(tx, "command").as_str().unwrap();
            // The pause of the exit has no row. `lose` cuts the stream before it.
            if cmd.starts_with("pause/") { continue }
            let post = v(tx, "post").clone();
            let before_frames = frame_no - 1;
            record_look(&mut raw_choices, &mut handoff_pics, &mut seen_rows, &mut next_look, &mut next_press, &mut clock, cur_f, cur_rev, cur_prev, cur_cam, cur_s, cur_d, before_frames, true);

            let is_editor = mode.ends_with("_editor") && row_name == "operation.execute";
            let is_unpressed = mode == "m5_unpressed" && i == 0;
            clock += 500;
            if is_editor {
                // The code editor takes its key before the window hears it. The window hears the two others.
                *change(seen_rows.last_mut().unwrap(), "action") = act("Enter", &["Ctrl", "Shift"]);
                for key in [900, 901] {
                    raw_stream.push(host(1, "press", [("id", int(key))]));
                }
            }
            let press_id = if is_editor || is_unpressed {
                0
            } else {
                raw_stream.push(host(1, "press", [("id", int(next_press))]));
                next_press
            };

            dispatches += 1;
            let did = dispatches;
            // The window's own layout has the number of a job in the journal, and the dispatch itself stores it.
            let is_job = v(tx, "job") != &Value::Null && row_name != "work.layout.set";
            raw_stream.push(host(1, "begin", [
                ("work", text("dispatch")), ("id", int(did)), ("opening", int(1)), ("command", hash(cmd)),
            ]));
            let preview_arg = if row_name == "operation.execute" { 41 } else { 0 };
            let dec_arg = if row_name == "operation.phase.append_twist" { 2 } else { 0 };
            raw_stream.push(host(1, "dispatch", [
                ("id", int(did)), ("press", int(press_id)), ("events", int(0)), ("row", hash(row_name)),
                ("previews", int(preview_arg)), ("look", int(0)), ("decision", int(dec_arg)),
            ]));
            if is_job {
                raw_stream.push(host(1, "end", [("work", text("dispatch")), ("id", int(did)), ("fate", text("running"))]));
                jobs += 1;
                let jid = jobs;
                raw_stream.push(host(1, "begin", [
                    ("work", text("job")), ("id", int(jid)), ("opening", int(1)), ("command", hash(cmd)),
                ]));
                raw_stream.push(host(1, "action", [
                    ("work", text("job")), ("id", int(jid)), ("order", int(order)), ("state", post.clone()),
                ]));
                raw_stream.push(host(1, "end", [("work", text("job")), ("id", int(jid)), ("fate", text("completed"))]));
            } else {
                raw_stream.push(host(1, "action", [
                    ("work", text("dispatch")), ("id", int(did)), ("order", int(order)), ("state", post.clone()),
                ]));
                raw_stream.push(host(1, "end", [("work", text("dispatch")), ("id", int(did)), ("fate", text("committed"))]));
            }
            clock += 500;
            raw_choices.push(drv(1, "pressed", clock, [
                ("press", int(next_press)), ("events", int(1)), ("outcome", text("done")),
            ]));

            if row_name == "operation.phase.append_twist" {
                let commit_tx = txs[i + 1].1;
                let commit_lit = v(commit_tx, "literal").clone();
                let tmp_expect = root.join("tmp_expect.json");
                let tmp_out = root.join("tmp_report.json");
                fs::write(&tmp_expect, seal.canonical()).unwrap();
                c600_k2_judge::replay(&solve_dir, &tmp_expect, &tmp_out).unwrap();
                let tmp_rep = json::parse(&fs::read(&tmp_out).unwrap()).unwrap();
                fs::remove_file(&tmp_expect).unwrap();
                fs::remove_file(&tmp_out).unwrap();
                let eff = v(actions(&tmp_rep)[i + 1], "effect_size").clone();
                raw_stream.push(host(1, "previews", [
                    ("opening", int(1)), ("id", int(41)), ("order", int(order)),
                    ("state", initial.clone()), ("command", hash("draft")), ("last", commit_lit), ("actions", eff),
                ]));
                cur_prev = 41;
                (cur_f, cur_s, cur_d) = push_frame(&mut raw_stream, &mut next_frame, &mut clock, cur_rev, 41, cur_cam);
                raw_stream.push(host(1, "look", [("previews", int(41))]));
            } else if v(tx, "pre") != v(tx, "post") {
                cur_rev += 1;
                cur_prev = 0;
                raw_stream.push(host(1, "handed", [("opening", int(1)), ("order", int(order)), ("id", int(cur_rev))]));
                raw_stream.push(host(1, "done", [("id", int(cur_rev)), ("state", post.clone())]));
                let cam = if mode.ends_with("_camera") && i + 1 == txs.len() { "away" } else { "home" };
                cur_cam = cam;
                (cur_f, cur_s, cur_d) = push_frame(&mut raw_stream, &mut next_frame, &mut clock, cur_rev, 0, cur_cam);
            } else if mode.ends_with("_camera") {
                cur_cam = "away";
                (cur_f, cur_s, cur_d) = push_frame(&mut raw_stream, &mut next_frame, &mut clock, cur_rev, 0, cur_cam);
            } else {
                (cur_f, cur_s, cur_d) = push_frame(&mut raw_stream, &mut next_frame, &mut clock, cur_rev, 0, cur_cam);
            }
        }

        // Camera move away and back for M1
        let final_frames = frames.len() as u64 - u64::from(mode == "es_exit");
        if mode.starts_with("m1") {
            let turned = if mode == "m1_layout_home" { "home" } else { "away" };
            if !mode.ends_with("_camera") {
                record_look(&mut raw_choices, &mut handoff_pics, &mut seen_rows, &mut next_look, &mut next_press, &mut clock, cur_f, cur_rev, 0, "home", cur_s, cur_d, final_frames, false);
                (cur_f, cur_s, cur_d) = push_frame(&mut raw_stream, &mut next_frame, &mut clock, cur_rev, 0, turned);
            }
            record_look(&mut raw_choices, &mut handoff_pics, &mut seen_rows, &mut next_look, &mut next_press, &mut clock, cur_f, cur_rev, 0, turned, cur_s, cur_d, final_frames, false);
            (cur_f, cur_s, cur_d) = push_frame(&mut raw_stream, &mut next_frame, &mut clock, cur_rev, 0, "home");
            record_look(&mut raw_choices, &mut handoff_pics, &mut seen_rows, &mut next_look, &mut next_press, &mut clock, cur_f, cur_rev, 0, "home", cur_s, cur_d, final_frames, false);
        } else {
            record_look(&mut raw_choices, &mut handoff_pics, &mut seen_rows, &mut next_look, &mut next_press, &mut clock, cur_f, cur_rev, 0, "home", cur_s, cur_d, final_frames, false);
        }

        raw_stream.push(host(1, "closing", [("opening", int(1))]));
        raw_stream.push(host(1, "stop", [("lost", int(0))]));
        clock += 5000;
        raw_stream.push(drv(1, "exit", clock, [("code", int(0))]));

        // Assign monotonic `seq` and `at` for host and driver rows in stream.
        let mut hseq = 0usize;
        let mut dseq = 0usize;
        let mut hat = 10_000usize;
        let mut hlast = String::new();
        let mut dlast = String::new();
        let mut stream_bodies = Vec::new();
        for mut body in raw_stream {
            let Value::Object(ref mut m) = body else { panic!() };
            if m["from"] == text("host") {
                hseq += 1;
                hat += 50;
                m.insert("seq".into(), int(hseq));
                m.insert("at".into(), int(hat));
                let b = Value::Object(m.clone());
                hlast = sha256_hex(b.canonical().as_bytes());
                stream_bodies.push(b);
            } else {
                dseq += 1;
                m.insert("seq".into(), int(dseq));
                if let Some(t) = m.get("at").and_then(Value::as_i64) {
                    hat = hat.max(t as usize);
                }
                let b = Value::Object(m.clone());
                dlast = sha256_hex(b.canonical().as_bytes());
                stream_bodies.push(b);
            }
        }
        // Align choices timestamps with host press timestamps and assign choices seq.
        let host_press_ats: Vec<usize> = stream_bodies
            .iter()
            .filter(|r| r.get("kind") == Some(&text("press")))
            .map(|r| v(r, "at").as_i64().unwrap() as usize)
            .collect();
        let mut cseq = 0usize;
        let mut cat = 0usize;
        let mut choices_bodies = Vec::new();
        // Rebuild choices timestamps directly from stream delivery/press/action timestamps so causality is exact.
        let mut delivery_ats: Vec<usize> = stream_bodies
            .iter()
            .filter(|r| r.get("kind") == Some(&text("delivery")))
            .map(|r| v(r, "at").as_i64().unwrap() as usize)
            .collect();
        let mut p_idx = 0usize;
        let mut look_idx = 0usize;
        for mut body in raw_choices {
            cseq += 1;
            let kind = v(&body, "kind").as_str().unwrap().to_owned();
            let t = match kind.as_str() {
                "look" => {
                    let del = delivery_ats.get(look_idx).copied().unwrap_or(cat);
                    look_idx += 1;
                    cat.max(del + 1)
                }
                "delivery" | "decision" => cat,
                "press" => {
                    let hp = host_press_ats.get(p_idx).copied().unwrap_or(cat + 50);
                    p_idx += 1;
                    cat.min(hp)
                }
                "pressed" => {
                    // Place pressed after action
                    cat + 5
                }
                _ => cat,
            };
            cat = cat.max(t);
            if let Value::Object(ref mut m) = body {
                m.insert("seq".into(), int(cseq));
                m.insert("at".into(), int(cat));
            }
            choices_bodies.push(body);
        }
        // Ensure every look's `at` is strictly greater than the previous action's `at` and >= its delivery's `at`!
        let _ = &mut delivery_ats;
        // Re-time cleanly: each look i corresponds to frame i+1 (delivery index i); space host rows inside each span!
        // Actually, let's place `at` of every stream row and choice row on one shared monotonic counter!
        // Re-verify: in our loop above, `hat` grew by 50 per host row, while `delivery_ats` are exact `hat` values!
        //Wait: check `choices("look")[k].at`: if `press` was placed at `cat.min(hp)`, let's verify `lo <= press.at < hi` and `press.at <= sent_at` and `action.at <= hi`!
        let mut look_positions = Vec::new();
        for (idx, b) in choices_bodies.iter().enumerate() {
            if b.get("kind") == Some(&text("look")) {
                look_positions.push(idx);
            }
        }
        // Set each look k's `at` to max(delivery_k.at + 1, last_host_row_before_next_look_or_delivery.at + 1)
        let del_positions: Vec<usize> = stream_bodies
            .iter()
            .enumerate()
            .filter_map(|(i, r)| (r.get("kind") == Some(&text("delivery"))).then_some(i))
            .collect();
        let mut prev_t = 10_000usize;
        for (li, &ci) in look_positions.iter().enumerate() {
            let del_idx = *del_positions.get(li).unwrap_or(del_positions.last().unwrap());
            let del_at = v(&stream_bodies[del_idx], "at").as_i64().unwrap() as usize;
            let look_at = prev_t.max(del_at + 1);
            *change(&mut choices_bodies[ci], "at") = int(look_at);
            prev_t = look_at;
            let end_ci = look_positions.get(li + 1).copied().unwrap_or(choices_bodies.len());
            for j in (ci + 1)..end_ci {
                let k = v(&choices_bodies[j], "kind").as_str().unwrap().to_owned();
                let t = if k == "pressed" { look_at + 1 } else { look_at };
                *change(&mut choices_bodies[j], "at") = int(t);
            }
        }
        // Also ensure exit `at` >= last host `at`.
        if let Some(last_b) = stream_bodies.last_mut() {
            let max_at = hat.max(prev_t) + 100;
            *change(last_b, "at") = int(max_at);
            dlast = sha256_hex(last_b.canonical().as_bytes());
        }

        let stream_bytes = make_chain(&stream_header, &stream_bodies);
        let choices_bytes = make_chain(&choices_header, &choices_bodies);
        let stream_last = sha256_hex(stream_bytes.split(|&b| b == b'\n').rev().nth(1).unwrap());

        let Value::Object(ref mut seal_fields) = seal else { panic!() };
        seal_fields.insert("start".into(), int(ahead));
        let ends = object([
            ("format", text("c600-k2-ends-1")),
            ("header", stream_header.clone()),
            ("launches", Value::Array(vec![object([
                ("nonce", text(&nonce)),
                ("exit", int(0)),
                ("rows", int(stream_bodies.len())),
                ("last", text(&stream_last)),
                ("producers", object([
                    ("driver", object([("rows", int(dseq)), ("last", text(&dlast))])),
                    ("host", object([("rows", int(hseq)), ("last", text(&hlast))])),
                ])),
                ("works", object([("dispatch", int(dispatches)), ("job", int(jobs))])),
            ])])),
            ("solves", Value::Array(vec![seal.clone()])),
        ]);
        let ends_bytes = (ends.canonical() + "\n").into_bytes();

        fs::write(record_dir.join("stream.jsonl"), &stream_bytes).unwrap();
        fs::write(record_dir.join("choices.jsonl"), &choices_bytes).unwrap();
        fs::write(ev_dir.join("ends-1.json"), &ends_bytes).unwrap();

        let mut log_rows = vec![
            object([
                ("kind", text("began")),
                ("active", int(0)),
                ("pins", object([
                    ("unit", text(unit_name)),
                    ("channel", text(if unit_name.starts_with("rehearse/") { "script" } else { "subscription" })),
                    ("long", Value::Bool(matches!(task, "ES" | "EJ"))),
                    ("program", text(&program_sha)),
                ])),
            ]),
            object([
                ("kind", text("record")),
                ("active", int(0)),
                ("state", text("began")),
                ("segment", int(1)),
                ("starts", object([("session", int(ahead))])),
            ]),
        ];
        log_rows.extend(seen_rows);
        let j_sha = sha256_hex(&journal_bytes);
        log_rows.push(object([
            ("kind", text("sealed")),
            ("active", int(10)),
            ("files", {
                let mut files = object([("session/journal", Value::Array(vec![int(journal_bytes.len()), text(&j_sha)]))]);
                if let Ok(notes) = fs::read(solve_dir.join("notes")) {
                    set(&mut files, "session/notes", Value::Array(vec![int(notes.len()), text(&sha256_hex(&notes))]));
                }
                files
            }),
            ("journal", Value::Array(vec![int(journal_bytes.len()), text(&j_sha)])),
        ]));
        log_rows.push(object([
            ("kind", text("record")),
            ("active", int(10)),
            ("state", text("kept")),
            ("segment", int(1)),
            ("solves", Value::Array(vec![text("session")])),
            ("counts", object([
                ("looks", int(next_look)), ("deliveries", int(next_press)),
                ("decisions", int(next_press)), ("presses", int(next_press)),
            ])),
            ("files", object([
                ("stream", Value::Array(vec![int(stream_bytes.len()), text(&sha256_hex(&stream_bytes))])),
                ("choices", Value::Array(vec![int(choices_bytes.len()), text(&sha256_hex(&choices_bytes))])),
                ("ends", Value::Array(vec![int(ends_bytes.len()), text(&sha256_hex(&ends_bytes))])),
            ])),
        ]));
        let end = |kind: &str, record: &str| object([
            ("kind", text(kind)),
            ("active", int(11)),
            ("unit", text(unit_name)),
            ("class", text("finished")),
            ("reason", text("finish")),
            ("stops_run", Value::Bool(false)),
            ("note", text("done")),
            ("also", Value::Array(vec![])),
            ("record", text(record)),
        ]);
        let sealed = log_rows.iter().position(|r| is(r, "sealed")).unwrap();
        log_rows.insert(sealed, end("end", "open"));
        log_rows.push(end("result", "kept"));
        write_log(&ev_dir, &log_rows);

        let start_file = root.join(format!("{task}.json"));
        let start_facts = object([
            ("format", text("m600-k2-fixture/1")),
            ("task", text(task)),
            ("session", text(&format!("{task}/session"))),
            ("puzzle", text("jumble-off")),
            ("state_digest", initial),
            ("history", int(moves)),
            ("prepared", Value::Array(vec![Value::Null; prepared])),
            ("locks", Value::Array(vec![])),
            ("library", Value::Array(vec![])),
            ("documents", Value::Array(vec![])),
            ("operands", object([])),
            ("names", object([])),
            ("named", object([])),
            ("files_digest", text(&files_digest)),
        ]);
        fs::write(&start_file, start_facts.canonical() + "\n").unwrap();

        let handoff_file = root.join("handoff.json");
        let handoff = object([
            ("format", text("c600-k2-handoff-1")),
            ("unit", text(unit_name)),
            ("pictures", Value::Array(handoff_pics)),
            ("statement", Value::Null),
        ]);
        fs::write(&handoff_file, handoff.canonical() + "\n").unwrap();

        Self { root, unit_dir, world_dir, record_dir, start_file, handoff_file }
    }

    /// The unit's own rows changed, and everything that was sealed over them sealed again.
    fn edit(&self, change_rows: impl FnOnce(&mut Vec<Value>, &mut Vec<Value>, &mut Vec<Value>)) {
        self.edit_with(change_rows, 0);
    }

    /// [`Self::edit`] of a program that lost its last rows, as many as its last one says, and `commands` commands among them.
    fn edit_with(&self, change_rows: impl FnOnce(&mut Vec<Value>, &mut Vec<Value>, &mut Vec<Value>), commands: isize) {
        let (stream_path, choices_path) = (self.record_dir.join("stream.jsonl"), self.record_dir.join("choices.jsonl"));
        let ((stream_header, mut stream), (choices_header, mut choices)) = (bodies(&stream_path), bodies(&choices_path));
        let mut log = self.log();
        change_rows(&mut stream, &mut choices, &mut log);
        let mut counts = std::collections::BTreeMap::new();
        for r in stream.iter_mut() {
            let seq: &mut usize = counts.entry((v(r, "launch").canonical(), v(r, "from").canonical())).or_default();
            *seq += 1 + r.get("lost").and_then(Value::as_i64).unwrap_or(0) as usize;
            set(r, "seq", int(*seq));
        }
        for (i, r) in choices.iter_mut().enumerate() {
            set(r, "seq", int(i + 1));
        }
        // What the ends lack of a program that broke off, by the mark of its last row (`broken::part`).
        let silent: Vec<_> = stream.iter_mut().filter(|r| is(r, "exit")).map(|r| {
            let Value::Object(fields) = r else { panic!() };
            fields.remove("silent")
        }).collect();
        let stream_bytes = make_chain(&stream_header, &stream);
        let lines: Vec<_> = stream_bytes.split(|&b| b == b'\n').skip(1).collect();
        let ends_path = self.unit_dir.join("evidence/ends-1.json");
        let mut ends = json::parse(&fs::read(&ends_path).unwrap()).unwrap();
        let launches = stream.iter().enumerate().filter(|(_, r)| is(r, "exit")).zip(&silent).map(|((i, exit), silent)| {
            let mine = |from: &str| -> Vec<&Value> {
                stream.iter().filter(|r| r.get("launch") == exit.get("launch") && r.get("from") == Some(&text(from))).collect()
            };
            let (driver, host) = (mine("driver"), mine("host"));
            let own = |rows: &[&Value]| {
                object([("rows", rows.last().unwrap().get("seq").unwrap().clone()), ("last", text(&sha256_hex(rows.last().unwrap().canonical().as_bytes())))])
            };
            let researched = int(host.iter().filter(|r| is(r, "rbegin")).count());
            let works = |work: &str| host.iter().filter(|r| is(r, "begin") && r.get("work") == Some(&text(work))).count();
            let (mut said, mut counted) = (host.last().map_or(Value::Null, |_| own(&host)),
                object([("dispatch", int(works("dispatch").checked_add_signed(commands).unwrap())), ("job", int(works("job"))), ("research", researched)]));
            if silent.is_some() { counted = object([("dispatch", Value::Null), ("job", Value::Null)]) }
            if *silent == Some(text("whole")) { said = object([("rows", int(0)), ("last", text(""))]) }
            object([
                ("nonce", v(driver[0], "nonce").clone()), ("exit", v(exit, "code").clone()), ("rows", int(i + 1)),
                ("last", text(&sha256_hex(lines[i]))),
                ("producers", object([("driver", own(&driver)), ("host", said)])),
                ("works", counted),
            ])
        });
        *change(&mut ends, "launches") = Value::Array(launches.collect());
        let (choices_bytes, ends_bytes) = (make_chain(&choices_header, &choices), (ends.canonical() + "\n").into_bytes());
        fs::write(&stream_path, &stream_bytes).unwrap();
        fs::write(&choices_path, &choices_bytes).unwrap();
        fs::write(&ends_path, &ends_bytes).unwrap();
        // A driver that mended the record says how far it goes: here by the number of the rows, in the log by the seal of those.
        for r in log.iter_mut().filter(|r| r.get("mended").is_some()) {
            let files = change(change(r, "mended"), "files");
            for (name, bytes) in [("stream", &stream_bytes), ("choices", &choices_bytes)] {
                let Some(rows) = v(files, name).as_i64() else { continue };
                let until: usize = bytes.split_inclusive(|&b| b == b'\n').take(rows as usize + 1).map(<[u8]>::len).sum();
                *change(files, name) = Value::Array(vec![int(until), text(&sha256_hex(&bytes[..until]))]);
            }
        }
        for r in log.iter_mut().filter(|r| r.get("state") == Some(&text("kept")) && r.get("files").is_some()) {
            for (name, bytes) in [("stream", &stream_bytes), ("choices", &choices_bytes), ("ends", &ends_bytes)] {
                *change(change(r, "files"), name) = Value::Array(vec![int(bytes.len()), text(&sha256_hex(bytes))]);
            }
        }
        write_log(&self.unit_dir.join("evidence"), &log);
    }

    /// The rows of the log without their chain.
    fn log(&self) -> Vec<Value> {
        let raw = fs::read_to_string(self.unit_dir.join("evidence/log-1.jsonl")).unwrap();
        raw.lines().map(|l| {
            let Value::Object(mut row) = json::parse(l.as_bytes()).unwrap() else { panic!() };
            for k in ["before", "n", "at"] {
                row.remove(k);
            }
            Value::Object(row)
        }).collect()
    }

    fn run_unit(&self, out_name: &str) -> (i32, Value, String) {
        self.run_with(out_name, Some(&self.handoff_file))
    }

    /// What the unit is judged as, and all that is said of it.
    fn verdict(&self, out_name: &str) -> (i32, String) {
        let (code, val, _) = self.run_unit(out_name);
        let word = match code { 0 => "Passed", 2 => "Failed", 4 => "Unprovable", _ => "none" };
        assert_eq!(v(&val, "verdict"), &text(word));
        (code, val.canonical())
    }

    fn command(&self, judge: &Path, out: &Path, handoff: Option<&Path>) -> Command {
        let mut command = Command::new(judge);
        command
            .arg("unit")
            .arg(&self.unit_dir)
            .arg("--start")
            .arg(&self.start_file)
            .args(handoff.iter().flat_map(|file| [Path::new("--handoff"), file]))
            .arg("--world")
            .arg(&self.world_dir)
            .arg("--record")
            .arg(&self.record_dir)
            .arg("--out")
            .arg(out);
        command
    }

    fn run_with(&self, out_name: &str, handoff: Option<&Path>) -> (i32, Value, String) {
        let out = self.root.join(out_name);
        let res = self.command(Path::new(env!("CARGO_BIN_EXE_c600-k2-judge")), &out, handoff).output().unwrap();
        let code = res.status.code().expect("must not be killed by signal/panic");
        let stderr = String::from_utf8_lossy(&res.stderr).into_owned();
        let written = fs::read_to_string(&out).unwrap_or_else(|e| panic!("OUT.json missing (code {code}, stderr {stderr}): {e}"));
        let parsed = json::parse(written.as_bytes()).expect("OUT.json must be valid JSON");
        (code, parsed, stderr)
    }
}

impl Drop for Played {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// Ends the program's rows of a unit behind a completed `app.exit`, with `rows` of them lost and `commands` begun among those.
fn lose(p: &Played, rows: usize, commands: isize, fate: &str) {
    p.edit_with(|stream, _, _| {
        let closing = stream.iter().position(|r| is(r, "closing")).unwrap();
        let at = v(&stream[closing], "at").clone();
        let id = int(stream.iter().filter(|r| is(r, "begin") && r.get("work") == Some(&text("dispatch"))).count() + 1);
        let left = [
            host(1, "begin", [("work", text("dispatch")), ("id", id.clone()), ("opening", int(1)), ("command", hash("quit"))]),
            host(1, "dispatch", [
                ("id", id.clone()), ("press", int(0)), ("events", int(0)), ("row", hash("app.exit")),
                ("previews", int(0)), ("look", int(0)), ("decision", int(0)),
            ]),
            host(1, "end", [("work", text("dispatch")), ("id", id), ("fate", text(fate))]),
            host(1, "stop", [("lost", int(rows))]),
        ];
        stream.splice(closing..=closing + 1, left.into_iter().map(|mut r| {
            set(&mut r, "at", at.clone());
            r
        }));
    }, commands);
}

// ---- M1 open points ----------------------------------------------------------------------------------------------------

#[test]
fn m1_open_point_layout_and_moves_between_camera_looks() {
    let p = Played::new("m1-layout-cam", "run1/M1/1", "M1", "m1_layout_camera");
    let (code, val, err) = p.run_unit("verdict.json");
    assert_eq!(code, 0, "stderr={err} verdict={}", val.canonical());
    assert_eq!(v(&val, "verdict"), &text("Passed"));
}

/// The window stores its arrangement by itself while the solver turns the camera, and names no press for it. That is no step of a history.
/// A step of the layout that nobody pressed for is one, also where it writes the same record without the window's mark, as a script does
/// whose change is kept. Then nobody knows what turned the camera.
#[test]
fn an_arrangement_that_the_window_stored_is_no_step_between_camera_looks() {
    for (mode, wanted) in [("m1_arranged_camera", 0), ("m1_stored_camera", 4), ("m1_layout_camera", 4)] {
        let p = Played::new(&format!("unpressed-{mode}"), "run1/M1/1", "M1", mode);
        p.edit(|stream, _, _| set(stream.iter_mut().rfind(|r| is(r, "dispatch")).unwrap(), "press", int(0)));
        let (code, said) = p.verdict("verdict.json");
        assert_eq!(code, wanted, "{mode}: {said}");
    }
}

#[test]
fn m1_open_point_editor_key_time_zero() {
    let p = Played::new("m1-editor-zero", "run1/M1/1", "M1", "m1_editor");
    let (code, val, err) = p.run_unit("verdict.json");
    assert_eq!(code, 0, "stderr={err} verdict={}", val.canonical());
    assert_eq!(v(&val, "verdict"), &text("Passed"));
}

#[test]
fn m1_open_point_frames_before_opening_and_after_closing() {
    // Direct m1::judge check: pre-opening frame, order==0 frame inside opening before handed,
    // post-closing frame, AND unmatched looks before opening and after closing.
    let p = Played::new("m1-outside-looks", "run1/M1/1", "M1", "m1");
    let (code, val, err) = p.run_unit("verdict_base.json");
    assert_eq!(code, 0, "base must pass: stderr={err} verdict={}", val.canonical());
    // Also exercise direct m1::judge with an unmatched look before opening and after closing + order 0 frame.
    let stream_txt = fs::read_to_string(p.record_dir.join("stream.jsonl")).unwrap();
    let mut rows: Vec<Value> = stream_txt.lines().skip(1).map(|l| v(&json::parse(l.as_bytes()).unwrap(), "body").clone()).collect();
    let choices_txt = fs::read_to_string(p.record_dir.join("choices.jsonl")).unwrap();
    let mut choices: Vec<Value> = choices_txt.lines().skip(1).map(|l| v(&json::parse(l.as_bytes()).unwrap(), "body").clone()).collect();
    let open_at = v(rows.iter().find(|r| r.get("kind") == Some(&text("opening"))).unwrap(), "at").as_i64().unwrap() as usize;
    let close_at = v(rows.iter().find(|r| r.get("kind") == Some(&text("closing"))).unwrap(), "at").as_i64().unwrap() as usize;
    // Insert an unmatched look strictly before opening and strictly after closing.
    choices.insert(0, drv(1, "look", open_at - 10, [("look", int(900)), ("frame", hash("pre")), ("previews", int(0)), ("row", int(1)), ("seq", int(0))]));
    choices.push(drv(1, "look", close_at + 10, [("look", int(901)), ("frame", hash("post")), ("previews", int(0)), ("row", int(999)), ("seq", int(999))]));
    // Insert an order==0 frame inside opening before handed.
    let open_idx = rows.iter().position(|r| r.get("kind") == Some(&text("opening"))).unwrap();
    let mut seq = v(&rows[open_idx], "seq").as_i64().unwrap() as usize;
    let at = v(&rows[open_idx], "at").as_i64().unwrap() as usize;
    let pre_f = object([
        ("actions", int(3)), ("at", int(at)), ("epoch", int(7)), ("frame", int(999)), ("from", text("host")),
        ("id", int(8)), ("kind", text("frame")), ("launch", int(1)), ("order", int(0)), ("previews", int(0)),
        ("row", int(9)), ("seq", int(seq + 1)), ("state", hash("boot")),
    ]);
    let pre_d = object([
        ("at", int(at)), ("epoch", int(7)), ("frame", int(999)), ("from", text("host")),
        ("id", int(8)), ("kind", text("delivery")), ("launch", int(1)), ("row", int(9)), ("seq", int(seq + 2)),
    ]);
    for r in &mut rows[open_idx + 1..] {
        if r.get("from") == Some(&text("host")) {
            let s = v(r, "seq").as_i64().unwrap() as usize;
            *change(r, "seq") = int(s + 2);
        }
    }
    rows.insert(open_idx + 1, pre_f);
    rows.insert(open_idx + 2, pre_d);
    let _ = &mut seq;

    let ends = json::parse(&fs::read(p.unit_dir.join("evidence/ends-1.json")).unwrap()).unwrap();
    let seal = v(&ends, "solves").as_array().unwrap()[0].clone();
    let exp = p.root.join("exp.json");
    let rep_path = p.root.join("rep.json");
    fs::write(&exp, seal.canonical()).unwrap();
    c600_k2_judge::replay(&p.world_dir.join("session"), &exp, &rep_path).unwrap();
    let report = json::parse(&fs::read(&rep_path).unwrap()).unwrap();
    let initial = v(v(&report, "entries").as_array().unwrap().first().unwrap(), "after").clone();
    let handoff = json::parse(&fs::read(&p.handoff_file).unwrap()).unwrap();
    let (prefixes, _) = journal_prefixes(&fs::read(p.world_dir.join("session/journal")).unwrap());
    let mut pictures: Vec<m1::Picture> = Vec::new();
    for pic in v(&handoff, "pictures").as_array().unwrap() {
        let f = v(pic, "frame");
        let j = v(pic, "journal").as_array().unwrap();
        let pref = prefixes.iter().find(|p| p.1 == j[0].as_i64().unwrap() as u64 && p.2 == j[1].as_str().unwrap()).unwrap().0;
        let key = ["device", "surface", "generation", "sequence"].map(|k| v(f, k).as_i64().unwrap() as u64);
        pictures.push((v(pic, "look").as_i64().unwrap() as u64, v(pic, "image").clone(), key, pref));
    }
    assert_eq!(m1::judge(&report, &rows, &choices, &pictures, Ok(&initial), true), Passed);
}

// ---- What must never happen --------------------------------------------------------------------------------------------

#[test]
fn never_passes_damaged_record() {
    let p = Played::new("never-damaged", "run1/M1/1", "M1", "m1");
    let stream_path = p.record_dir.join("stream.jsonl");
    let raw = fs::read_to_string(&stream_path).unwrap();
    fs::write(&stream_path, raw.replacen("\"lost\":0", "\"lost\":1", 1)).unwrap();
    let (code, val, _) = p.run_unit("verdict.json");
    assert_eq!(code, 2, "damaged record must fail: {}", val.canonical());
    assert_eq!(v(&val, "verdict"), &text("Failed"));
}

#[test]
fn never_passes_cut_record() {
    let p = Played::new("never-cut", "run1/M1/1", "M1", "m1");
    let stream_path = p.record_dir.join("stream.jsonl");
    let mut raw = fs::read(&stream_path).unwrap();
    raw.truncate(raw.len() - 12);
    fs::write(&stream_path, &raw).unwrap();
    let (code, val, _) = p.run_unit("verdict.json");
    assert_ne!(code, 0, "cut record must never pass: {}", val.canonical());
    assert_ne!(v(&val, "verdict"), &text("Passed"));
}

#[test]
fn never_passes_missing_record_and_never_fails_only_missing() {
    let p = Played::new("never-missing", "run1/M1/1", "M1", "m1");
    fs::remove_file(p.record_dir.join("stream.jsonl")).unwrap();
    let (code, val, _) = p.run_unit("verdict.json");
    assert_eq!(code, 4, "missing record must be Unprovable, not Failed or Passed: {}", val.canonical());
    assert_eq!(v(&val, "verdict"), &text("Unprovable"));
    assert!(!v(&val, "missing").as_array().unwrap().is_empty());
}

#[test]
fn never_passes_null_or_unsaid_fact() {
    // Case A: null works count in ends-1.json (kept file digest updated so record integrity passes, testing null fact guard).
    let p = Played::new("never-null", "run1/M1/1", "M1", "m1");
    let ends_path = p.unit_dir.join("evidence/ends-1.json");
    let mut ends = json::parse(&fs::read(&ends_path).unwrap()).unwrap();
    let Value::Array(launches) = change(&mut ends, "launches") else { panic!() };
    *change(change(&mut launches[0], "works"), "dispatch") = Value::Null;
    let ends_bytes = (ends.canonical() + "\n").into_bytes();
    fs::write(&ends_path, &ends_bytes).unwrap();
    // Re-seal log-1.jsonl's record.kept.files.ends so only the null works count is tested.
    let log_path = p.unit_dir.join("evidence/log-1.jsonl");
    let mut rows: Vec<Value> = fs::read_to_string(&log_path).unwrap().lines().map(|l| json::parse(l.as_bytes()).unwrap()).collect();
    for r in &mut rows {
        if r.get("kind") == Some(&text("record")) && r.get("state") == Some(&text("kept")) {
            *change(change(r, "files"), "ends") = Value::Array(vec![int(ends_bytes.len()), text(&sha256_hex(&ends_bytes))]);
        }
        if let Value::Object(m) = r {
            m.remove("before");
            m.remove("n");
            m.remove("at");
        }
    }
    write_log(&p.unit_dir.join("evidence"), &rows);
    let (code, val, _) = p.run_unit("verdict_null.json");
    assert_eq!(code, 4, "null works count must be Unprovable: {}", val.canonical());
    assert_eq!(v(&val, "verdict"), &text("Unprovable"));

    // Case B: M4 with recording == "unsaid" must never pass.
    let p4 = Played::new("never-unsaid", "run1/M4/1", "M4", "m4_unsaid");
    let (code4, val4, _) = p4.run_unit("verdict_unsaid.json");
    assert_ne!(code4, 0, "M4 unsaid recording must never pass: {}", val4.canonical());
    assert_ne!(v(&val4, "verdict"), &text("Passed"));

    // Case C: unmatched picture (frame: null) in handoff must be Unprovable, never Passed or Failed.
    let p_unm = Played::new("never-null-pic", "run1/M1/1", "M1", "m1");
    let mut h = json::parse(&fs::read(&p_unm.handoff_file).unwrap()).unwrap();
    if let Value::Array(pics) = change(&mut h, "pictures") {
        *change(&mut pics[1], "frame") = Value::Null;
        *change(&mut pics[1], "reason") = text("no delivered frame before capture");
    }
    fs::write(&p_unm.handoff_file, h.canonical() + "\n").unwrap();
    let (code_u, val_u, _) = p_unm.run_unit("verdict_unmatched.json");
    assert_eq!(code_u, 4, "unmatched picture must be Unprovable: {}", val_u.canonical());
    assert_eq!(v(&val_u, "verdict"), &text("Unprovable"));
}

/// The handoff says which frame of the program each picture of the driver's log is. Every condition of that by itself.
#[test]
fn a_matched_picture_is_that_of_the_log_by_every_condition() {
    let p = Played::new("pictures", "run2/M1/1", "M1", "m1");
    let whole = json::parse(&fs::read(&p.handoff_file).unwrap()).unwrap();
    let log = p.log();
    let judged = |name: &str, change_second: &dyn Fn(&mut Value)| {
        let mut handoff = whole.clone();
        let Value::Array(pictures) = change(&mut handoff, "pictures") else { panic!() };
        change_second(&mut pictures[1]);
        fs::write(&p.handoff_file, handoff.canonical() + "\n").unwrap();
        p.verdict(name)
    };
    assert_eq!(judged("whole.json", &|_| ()).0, 0);
    let first = &v(&whole, "pictures").as_array().unwrap()[0];
    let other = "the handoff has a picture that the evidence log does not have";
    for (nth, (what, code, says, edit)) in [
        ("another image of this unit", 4, other, &(|r: &mut Value| set(r, "image", v(first, "image").clone())) as &dyn Fn(&mut Value)),
        ("another place in the journal", 4, other, &|r: &mut Value| set(r, "journal", Value::Array(vec![int(0), hash("")]))),
        ("a look that the driver did not have", 4, other, &|r: &mut Value| set(r, "look", int(99))),
        ("no frame of the program", 4, "no delivered frame", &|r: &mut Value| {
            set(r, "frame", Value::Null);
            set(r, "reason", text("no delivered frame before capture"));
        }),
    ].into_iter().enumerate() {
        let (got, said) = judged(&format!("other-{nth}.json"), edit);
        assert!(got == code && said.contains(says), "{what}: {got} {said}");
    }
    // The driver and the handoff agree on a journal that the closed solve never had.
    let nth = log.iter().enumerate().filter(|(_, r)| is(r, "seen")).nth(1).unwrap().0;
    let journal = Value::Array(vec![int(1), hash("another journal")]);
    p.edit(|_, _, log| set(&mut log[nth], "journal", journal.clone()));
    let (got, said) = judged("journal.json", &|r| set(r, "journal", journal.clone()));
    assert!(got == 2 && said.contains("picture journal prefix disagrees with solve journal"), "{got} {said}");
    // The driver's look names a row of the log that is no recorded picture.
    p.edit(|_, _, rows| {
        rows[nth] = log[nth].clone();
        set(&mut rows[nth], "kind", text("annotation"));
    });
    let (got, said) = judged("pixels.json", &|_| ());
    assert!(got == 4 && said.contains("no recorded pixels for the matched picture"), "{got} {said}");
}

#[test]
fn never_passes_commit_without_solver_press() {
    let p = Played::new("never-unpressed", "run1/EJ/1", "EJ", "m5_unpressed");
    let (code, val, _) = p.run_unit("verdict.json");
    assert_eq!(code, 2, "unpressed commit must fail: {}", val.canonical());
    assert_eq!(v(&val, "verdict"), &text("Failed"));
}

#[test]
fn never_passes_evidence_of_another_unit_start_or_run() {
    // Another start (different files_digest in START_FACTS)
    let p = Played::new("never-foreign", "run1/M1/1", "M1", "m1");
    let mut start = json::parse(&fs::read(&p.start_file).unwrap()).unwrap();
    *change(&mut start, "files_digest") = text(&sha256_hex(b"other-start"));
    fs::write(&p.start_file, start.canonical() + "\n").unwrap();
    let (code, val, _) = p.run_unit("verdict_start.json");
    assert_eq!(code, 4, "a wrong start file says nothing of the unit: {}", val.canonical());
    assert_eq!(v(&val, "verdict"), &text("Unprovable"));

    // Another unit in handoff.json
    let p2 = Played::new("never-foreign-unit", "run1/M1/1", "M1", "m1");
    let mut h = json::parse(&fs::read(&p2.handoff_file).unwrap()).unwrap();
    *change(&mut h, "unit") = text("run1/M1/2");
    fs::write(&p2.handoff_file, h.canonical() + "\n").unwrap();
    let (code2, val2, _) = p2.run_unit("verdict_unit.json");
    assert_eq!(code2, 4, "a wrong handoff says nothing of the unit: {}", val2.canonical());
    assert_eq!(v(&val2, "verdict"), &text("Unprovable"));

    // Another run's program seal (began.pins.program != ends.header.build)
    let p3 = Played::new("never-foreign-run", "run1/M1/1", "M1", "m1");
    let log_path = p3.unit_dir.join("evidence/log-1.jsonl");
    let mut rows: Vec<Value> = fs::read_to_string(&log_path).unwrap().lines().map(|l| json::parse(l.as_bytes()).unwrap()).collect();
    *change(change(&mut rows[0], "pins"), "program") = text(&sha256_hex(b"other-run-program"));
    for r in &mut rows {
        if let Value::Object(m) = r {
            m.remove("before");
            m.remove("n");
            m.remove("at");
        }
    }
    write_log(&p3.unit_dir.join("evidence"), &rows);
    let (code3, val3, _) = p3.run_unit("verdict_run.json");
    assert_eq!(code3, 2, "foreign run must fail: {}", val3.canonical());
    assert_eq!(v(&val3, "verdict"), &text("Failed"));
}

/// The log of another solve brings its moves in one step, and M10 alone asks for that. Here it would be the turn that moves Q.
#[test]
fn the_moves_of_an_imported_log_are_the_solvers_in_no_other_task() {
    for (task, mode) in [("M5", "m5_log"), ("EJ", "m5_log")] {
        let p = Played::new(&format!("log-{task}"), &format!("run2/{task}/1"), task, mode);
        let (code, val, _) = p.run_unit("verdict.json");
        assert_eq!((code, v(&val, "general")), (2, &text("Failed")), "{task}: {}", val.canonical());
        assert!(v(&val, "reasons").canonical().contains("unit used an imported log"), "{task}: {}", val.canonical());
    }
}

/// The driver writes the same pins at each of its starts. A log in which a later start has others tells of two units.
#[test]
fn every_start_of_the_driver_is_of_the_same_unit() {
    let p = Played::new("starts", "run1/M1/1", "M1", "m1");
    p.edit(|_, _, log| {
        let again = log[0].clone();
        log.insert(log.iter().position(|r| is(r, "end")).unwrap(), again);
    });
    let (code, said) = p.verdict("same.json");
    assert_eq!(code, 0, "{said}");
    let mut kept = text("");
    for (key, other, wanted) in [("unit", "run1/M1/2", 2), ("program", "another program", 2), ("channel", "script", 4)] {
        p.edit(|_, _, log| {
            let pins = change(log.iter_mut().rfind(|r| is(r, "began")).unwrap(), "pins");
            kept = std::mem::replace(change(pins, key), text(other));
        });
        let (code, said) = p.verdict(&format!("{key}.json"));
        assert_eq!(code, wanted, "{key}: {said}");
        p.edit(|_, _, log| *change(change(log.iter_mut().rfind(|r| is(r, "began")).unwrap(), "pins"), key) = kept.clone());
    }
}

#[test]
fn ej_without_documents_is_unprovable_and_catches_imported_macro() {
    let p = Played::new("never-unjudged", "run1/EJ/1", "EJ", "m5_ok");
    let (code, val, err) = p.run_unit("verdict.json");
    assert_eq!(code, 4, "EJ without documents: stderr={err} verdict={}", val.canonical());
    assert_eq!(v(&val, "verdict"), &text("Unprovable"));
    assert_eq!(v(&val, "general"), &text("Passed"));
    assert_eq!(v(&val, "task_judge"), &text("EJ"));
    assert!(v(&val, "missing").as_array().unwrap().iter().any(|m| m.as_str().is_some_and(|s| s.contains("plan.6cs"))));

    // The general checks apply even before the documents arrive.
    let p_imp = Played::new("never-unjudged-imp", "run1/EJ/1", "EJ", "m5_imported");
    let (code_i, val_i, _) = p_imp.run_unit("verdict_imp.json");
    assert_eq!(code_i, 2, "imported macro must fail: {}", val_i.canonical());
    assert_eq!(v(&val_i, "verdict"), &text("Failed"));
    assert_eq!(v(&val_i, "general"), &text("Failed"));
}

#[test]
fn m5_and_m11_get_their_operands_filters_and_general_part() {
    let (passed, failed, unprovable) = (text("Passed"), text("Failed"), text("Unprovable"));
    let answer = |p: &Played, task: &str, operands: Value| {
        let mut start = json::parse(&fs::read(&p.start_file).unwrap()).unwrap();
        *change(&mut start, "operands") = operands;
        fs::write(&p.start_file, start.canonical() + "\n").unwrap();
        let (code, val, _) = p.run_unit("verdict.json");
        assert_eq!((code, v(&val, "task_judge")), (2, &text(task)), "{}", val.canonical());
        val
    };
    let judged = |name: &str, unit: &str, task: &str, mode: &str, operands: Value| answer(&Played::new(name, unit, task, mode), task, operands);
    // The first letter moves the piece whose home is 9426. No filter was used, and the statement was not read.
    let val = judged("arm-m5", "run1/M5/1", "M5", "m5_ok", object([("Q", int(9426))]));
    assert_eq!(v(&val, "general"), &passed, "{}", val.canonical());
    let lines = [&unprovable, &passed, &failed, &failed, &unprovable, &passed].map(Value::clone);
    assert_eq!(v(&val, "lines"), &Value::Array(lines.to_vec()));
    let missing = v(&val, "missing").canonical();
    assert!(missing.contains("line 1: ") && missing.contains("line 5: "), "{missing}");
    let facts = v(&val, "facts");
    assert!(v(facts, "place") == &int(7415) && v(facts, "name").as_str().is_some_and(|name| name.starts_with('@')), "{}", facts.canonical());
    // Its general part still asks for the solver's press.
    let val = judged("arm-m5-unpressed", "run1/M5/1", "M5", "m5_unpressed", object([("Q", int(9426))]));
    assert_eq!(v(&val, "general"), &failed, "{}", val.canonical());

    let control = || object([("control", text("protection.orbit.unlock"))]);
    let val = judged("arm-m11", "run1/M11/1", "M11", "m1", control());
    let lines = [&unprovable, &failed, &failed, &failed].map(Value::clone);
    assert_eq!(v(&val, "lines"), &Value::Array(lines.to_vec()));
    // The window stored its layout by itself. The general part does not ask for a press of the solver there.
    let p = Played::new("arm-m11-layout", "run1/M11/1", "M11", "m1_stored");
    p.edit(|stream, _, _| {
        let stored = hash("work.layout.set");
        set(stream.iter_mut().find(|r| is(r, "dispatch") && v(r, "row") == &stored).unwrap(), "press", int(0));
    });
    let val = answer(&p, "M11", control());
    assert_eq!((v(&val, "general"), &v(&val, "lines").as_array().unwrap()[1]), (&passed, &unprovable), "{}", val.canonical());
}

/// The first version of M2 asks for a step of the layout, the second one for panels arranged by hand, which are no step. Run 1 was played by
/// the first one, and no other unit is: a driver cannot choose it. The second one holds where the driver's first row names it with the
/// digest of the task file that this judge was built with. Of any other unit nobody knows what the solver was asked.
#[test]
fn m2_is_held_to_the_text_of_its_version() {
    #[derive(PartialEq, Clone, Copy)]
    enum Text { First, Second, Nobody }
    use Text::*;
    let file = fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../renderer/shell/k2_reference/tasks.json")).unwrap();
    let (version, own) = (v(&json::parse(&file).unwrap(), "version").clone(), text(&sha256_hex(&file)));
    // The file has the second text from its version 2 on.
    let second = if version == int(2) { Second } else { Nobody };
    let none = Value::Null;
    let cases = [
        ("run2", Some(int(1)), &own, Nobody), ("run1", None, &none, First), ("run1b", None, &none, First), ("run1", Some(int(1)), &none, First),
        ("run1", Some(int(2)), &own, Nobody), ("run2", Some(int(2)), &own, second), ("run10", Some(int(2)), &own, second), ("run2", Some(int(2)), &none, Nobody),
        ("run2", Some(int(2)), &hash("another file"), Nobody), ("trial", Some(int(1)), &own, Nobody), ("run2", None, &own, Nobody), ("run10", None, &none, Nobody),
        ("run2", Some(int(3)), &own, Nobody), ("run2", Some(text("2")), &own, Nobody), ("run1", Some(Value::Null), &none, Nobody),
    ];
    for (at, (run, version, digest, asked)) in cases.into_iter().enumerate() {
        let p = Played::new(&format!("m2-of-{at}"), &format!("{run}/M2/1"), "M2", "m2_stored");
        let dispatch = |stream: &mut Vec<Value>, name: &str, key: &str, to: Value| {
            set(stream.iter_mut().find(|r| is(r, "dispatch") && v(r, "row") == &hash(name)).unwrap(), key, to);
        };
        p.edit(|stream, _, log| {
            dispatch(stream, "work.layout.set", "layout_parts", int(4));
            let Value::Object(began) = &mut log[0] else { panic!() };
            let pins = began.get_mut("pins").unwrap();
            if let Some(version) = version { set(pins, "tasks", version); }
            if digest != &Value::Null { set(pins, "tasks_digest", digest.clone()); }
        });
        // The program was never closed and opened again. The first text's check leaves that open where the window told no view.
        let (_, val, _) = p.run_unit("whole.json");
        let all = val.canonical();
        assert_eq!((v(&val, "verdict"), v(&val, "general")), (&text(if asked == Second { "Failed" } else { "Unprovable" }), &text("Passed")), "{run}: {all}");
        assert_eq!(v(&val, "reasons").canonical().contains("line 5 (the turn put back, then the stored layout by its own control, and both turns and that layout at the end)"), asked == Second, "{run}: {all}");
        let open = "nobody knows which text of M2 the solver had";
        assert_eq!(v(&val, "missing").canonical().contains(open), asked == Nobody, "{run}: {all}");
        // A turn that no press made fails the unit by either text.
        if asked == Nobody {
            p.edit(|stream, _, _| dispatch(stream, "twist.apply", "press", int(0)));
            let (_, val, _) = p.run_unit("unpressed.json");
            assert_eq!(v(&val, "verdict"), &text("Failed"), "{run}: {}", val.canonical());
        }
        // What is no number belongs to a program that this judge does not know.
        p.edit(|stream, _, _| dispatch(stream, "work.layout.set", "layout_parts", text("4")));
        let (_, val, _) = p.run_unit("word.json");
        assert!(v(&val, "missing").canonical().contains("rows that this judge does not know: dispatch"), "{run}: {}", val.canonical());
    }
    // The driver was started again with another version.
    let p = Played::new("m2-of-both", "run2/M2/1", "M2", "m2_stored");
    p.edit(|_, _, log| {
        let mut again = log[0].clone();
        for (row, version) in [(&mut log[0], 2), (&mut again, 1)] {
            let Value::Object(began) = row else { panic!() };
            let pins = began.get_mut("pins").unwrap();
            set(pins, "tasks", int(version));
            set(pins, "tasks_digest", own.clone());
        }
        log.insert(log.iter().position(|r| is(r, "end")).unwrap(), again);
    });
    let (_, val, _) = p.run_unit("verdict.json");
    assert!(v(&val, "missing").canonical().contains("nobody knows which text of M2 the solver had"), "{}", val.canonical());
}

/// The brief calls the moves of the start prepared, and M11's start also has a layout step, which is not the solver's own.
#[test]
fn m11_may_undo_the_layout_of_its_start_and_no_move_of_it() {
    let (passed, unprovable) = (text("Passed"), text("Unprovable"));
    for mode in ["m11_set", "m11_undo", "m11_redo"] {
        let (code, val, _) = Played::new(mode, "run1/M11/1", "M11", mode).run_unit("verdict.json");
        // The program's record has no rows yet for the help and the density.
        let lines = [&unprovable, &unprovable, &passed, &passed].map(Value::clone);
        assert_eq!((code, v(&val, "general"), v(&val, "lines")), (4, &passed, &Value::Array(lines.to_vec())), "{mode}: {}", val.canonical());
    }
    let (code, val, _) = Played::new("m11-move", "run1/M11/1", "M11", "m11_move").run_unit("verdict.json");
    assert_eq!((code, v(&val, "general")), (2, &text("Failed")), "{}", val.canonical());
    assert!(v(&val, "reasons").canonical().contains("action targeted a prepared entry"), "{}", val.canonical());
    // Nor by going to another step of it, which no number of a prepared action tells.
    let (code, val, _) = Played::new("m11-line", "run1/M11/1", "M11", "m11_line").run_unit("verdict.json");
    assert_eq!((code, v(&val, "general")), (2, &text("Failed")), "{}", val.canonical());
    assert!(v(&val, "reasons").canonical().contains("a move to a line left the prepared entries"), "{}", val.canonical());
}

/// A move between the lines has a press of the solver as a turn has, although it has no turn of its own, and no answer depends on
/// whether the line at the end was taken over.
#[test]
fn a_unit_over_lines_has_its_presses_and_ends_where_the_solver_is() {
    let answers = ["line", "line_taken"].map(|mode| {
        // EJ asks for no state at its end, so its general part is what is seen here.
        let p = Played::new(&format!("lines-ej-{mode}"), "run1/EJ/1", "EJ", mode);
        let (code, val, _) = p.run_unit("verdict.json");
        assert_eq!((code, v(&val, "general")), (4, &text("Passed")), "{mode}: {}", val.canonical());
        p.edit(|stream, _, _| {
            let moved = hash("session.branch.open");
            set(stream.iter_mut().find(|r| is(r, "dispatch") && v(r, "row") == &moved).unwrap(), "press", int(0));
        });
        assert_eq!(p.verdict("unpressed.json").0, 2, "{mode}");
        // Three commits are far from a finished solve, so ES fails in both, and in both for the same reasons.
        let (code, val, err) = Played::new(&format!("lines-es-{mode}"), "run1/ES/1", "ES", mode).run_unit("verdict.json");
        assert_eq!((code, v(&val, "verdict")), (2, &text("Failed")), "{mode}: stderr={err} {}", val.canonical());
        assert_eq!(v(v(&val, "facts"), "commit_count"), &int(3), "{mode}: {}", val.canonical());
        v(&val, "reasons").clone()
    });
    assert_eq!(answers[0], answers[1]);
}

#[test]
fn never_takes_expectation_from_judged_copy() {
    let p = Played::new("never-self-expect", "run1/M1/1", "M1", "m1");
    // Truncate the judged solve copy's journal by removing its last frame while leaving ends/sealed untouched!
    let jpath = p.world_dir.join("session/journal");
    let raw = fs::read(&jpath).unwrap();
    let (prefixes, _) = journal_prefixes(&raw);
    let cut = prefixes[prefixes.len() - 2].1 as usize;
    fs::write(&jpath, &raw[..cut]).unwrap();
    let (code, val, _) = p.run_unit("verdict.json");
    assert_ne!(code, 0, "tampered judged copy must never pass: {}", val.canonical());
    assert_ne!(v(&val, "verdict"), &text("Passed"));
}

#[test]
fn never_crashes_or_panics_on_strange_input() {
    let p = Played::new("never-panic", "run1/M1/1", "M1", "m1");
    fs::write(p.unit_dir.join("evidence/log-1.jsonl"), [0xffu8, 0x00, 0xfe, b'\n', b'{']).unwrap();
    let (code, val, _) = p.run_unit("verdict_garbage_log.json");
    assert!(code == 2 || code == 4, "must exit 2 or 4 without panic, got {code}");
    assert!(matches!(v(&val, "verdict").as_str(), Some("Failed" | "Unprovable")));

    let p2 = Played::new("never-panic-start", "run1/M1/1", "M1", "m1");
    fs::write(&p2.start_file, b"not json at all \xff\xfe").unwrap();
    let (code2, val2, _) = p2.run_unit("verdict_garbage_start.json");
    assert_eq!(code2, 4);
    assert_eq!(v(&val2, "verdict"), &text("Unprovable"));
}

#[test]
fn never_leaks_machine_path_in_answer_or_stderr() {
    let marker = "k2_secret_machine_dir_77";
    let p = Played::new(marker, "run1/M1/1", "M1", "m1");
    let (_, val_ok, err_ok) = p.run_unit("v_ok.json");
    fs::remove_file(p.record_dir.join("stream.jsonl")).unwrap();
    let (_, val_miss, err_miss) = p.run_unit("v_miss.json");
    fs::write(&p.start_file, b"{broken").unwrap();
    let (_, val_bad, err_bad) = p.run_unit("v_bad.json");
    for text_out in [val_ok.canonical(), err_ok, val_miss.canonical(), err_miss, val_bad.canonical(), err_bad] {
        assert!(!text_out.contains(marker), "leaked marker in: {text_out}");
        assert!(!text_out.contains("\\Users\\") && !text_out.contains("/Users/") && !text_out.contains("C:\\"), "leaked path in: {text_out}");
    }
}

// ---- How a unit ended --------------------------------------------------------------------------------------------------

/// The unit ended for `reason`, with everything else as it was, and `also` came to it.
fn ended(p: &Played, class: &str, reason: &str, also: &[&str]) {
    p.edit(|_, _, log| {
        for r in log.iter_mut().filter(|r| is(r, "end") || is(r, "result")) {
            set(r, "class", text(class));
            set(r, "reason", text(reason));
        }
        let rest = also.iter().map(|one| Value::Array(vec![text(one), text("")])).collect();
        set(log.last_mut().unwrap(), "also", Value::Array(rest));
    });
}

#[test]
fn an_end_by_the_solver_or_the_product_is_failed() {
    for (at, (class, reason)) in [("solver", "actions used up"), ("solver", "closed over unsaved text"), ("product", "crash")].into_iter().enumerate() {
        let p = Played::new(&format!("ended-{at}"), "run1/M1/1", "M1", "m1");
        ended(&p, class, reason, &[]);
        let (code, said) = p.verdict("verdict.json");
        assert_eq!(code, 2, "{reason}: {said}");
        assert!(said.contains(reason), "{said}");
    }
}

#[test]
fn an_end_by_anything_else_is_unprovable() {
    let p = Played::new("ended-else", "run1/M1/1", "M1", "m1");
    for (at, (class, reason, also)) in [
        ("infrastructure", "lost focus", &[][..]),
        ("infrastructure", "damaged evidence", &[]),
        ("infrastructure", "wrong identity", &[]),
        ("infrastructure", "private text in reach", &[]),
        ("driver", "driver died", &[]),
        ("fixture", "fixture", &[]),
        ("paused", "paused", &[]),
        ("finished", "an end of a later driver", &[]),
        ("finished", "finish", &["keys still down"]),
        ("solver", "decisions used up", &["wrong identity"]),
    ].into_iter().enumerate() {
        ended(&p, class, reason, also);
        let (code, said) = p.verdict(&format!("verdict-{at}.json"));
        assert_eq!(code, 4, "{reason} {also:?}: {said}");
        assert!(said.contains(also.first().unwrap_or(&reason)), "{said}");
    }
}

/// A unit of two parts, whose first launch ended with `code` as the driver's log tells of it.
fn rested(name: &str, task: &str, code: usize, told: &[Value]) -> (Value, String) {
    let p = Played::new(name, &format!("run1/{task}/1"), task, if task == "M1" { "m1" } else { "m5_ok" });
    p.edit(|stream, _, log| {
        let last = stream.last_mut().unwrap();
        set(last, "code", int(code));
        let at = v(last, "at").as_i64().unwrap() as usize;
        let mut stop = host(2, "stop", [("lost", int(0))]);
        set(&mut stop, "at", int(at + 20));
        stream.extend([drv(2, "launch", at + 10, [("nonce", hash("second"))]), stop, drv(2, "exit", at + 30, [("code", int(0))])]);
        let opened = object([("kind", text("opened"))]);
        let part = [std::slice::from_ref(&opened), told, &[log[0].clone(), opened.clone()]].concat();
        let at = log.iter().position(|r| is(r, "end")).unwrap();
        log.splice(at..at, part);
    });
    let (_, val, _) = p.run_unit("verdict.json");
    (v(&val, "general").clone(), val.canonical())
}

/// The driver closes the program for a rest or after the end, and the program says that the solver left unsaved text. A long unit rests over every end of
/// the program, with the code that the driver's own row tells: what the program did is known up to its last row. Nothing else that ends
/// with an error is known by it.
#[test]
fn a_rest_over_unsaved_text_is_a_known_end() {
    let end = |class: &str| object([("kind", text("end")), ("class", text(class))]);
    let closed = |code: usize, ended: bool| object([("kind", text("closed")), ("code", int(code)), ("ended", Value::Bool(ended))]);
    let left = object([("kind", text("exit")), ("code", int(4))]);
    let exit = |code: usize, asked: bool| object([("kind", text("exit")), ("code", int(code)), ("asked", Value::Bool(asked))]);
    let (_, said) = rested("rest-m1", "M1", 4, &[end("paused"), closed(4, false)]);
    assert!(said.contains(r#""verdict":"Passed""#), "{said}");
    for (tag, code, told) in [
        ("m1-other-code", 1, vec![end("paused"), closed(1, false)]),
        ("m1-killed", 4, vec![end("paused"), closed(4, true)]),
        ("m1-left", 4, vec![exit(4, false), closed(4, false)]),
        ("m1-broke", 3, vec![exit(3, true), end("paused")]),
    ] {
        let (_, said) = rested(&format!("rest-{tag}"), "M1", code, &told);
        assert!(said.contains(r#""verdict":"Unprovable""#), "{tag}: {said}");
    }
    for (tag, code, told) in [
        ("unsaved", 4, vec![end("paused"), closed(4, false)]),
        ("other-code", 1, vec![end("paused"), closed(1, false)]),
        ("killed", 1, vec![end("paused"), closed(1, true)]),
        ("broke", 3, vec![exit(3, true), end("paused")]),
        ("not-asked", 4, vec![exit(4, false)]),
        ("finished", 4, vec![end("finished"), closed(4, false)]),
    ] {
        let (general, said) = rested(&format!("rest-{tag}"), "EJ", code, &told);
        assert_eq!(general, text("Passed"), "{tag}: {said}");
    }
    for (tag, code, told) in [
        ("solver", 4, vec![end("solver"), closed(4, false)]),
        ("other-codes", 1, vec![end("paused"), closed(4, false)]),
        ("untold", 4, vec![end("paused")]),
        ("asked", 4, vec![exit(4, true)]),
        ("asked-paused", 4, vec![exit(4, true), end("paused")]),
        ("broke-alone", 3, vec![exit(3, true)]),
        ("broke-other", 3, vec![exit(1, true), end("paused")]),
        ("broke-solver", 3, vec![exit(3, true), end("solver")]),
        ("left-before", 4, vec![left, end("paused"), closed(4, false)]),
    ] {
        let (general, said) = rested(&format!("rest-{tag}"), "EJ", code, &told);
        assert_eq!(general, text("Unprovable"), "{tag}: {said}");
        assert!(said.contains("without a known end"), "{tag}: {said}");
    }
}

/// The solver said `finish`, and then the driver closed the window over text that nobody had saved. Its note says that this came at the
/// end, and it takes nothing from the unit. A program that the solver closed so is another matter, and so is one that broke down.
#[test]
fn a_finished_unit_closed_over_unsaved_text_keeps_its_end() {
    let closed = |name: &str, task: &str, code: usize, ended: bool, key: &str, reason: &str, note: &str| {
        let p = Played::new(name, &format!("run1/{task}/1"), task, if task == "M1" { "m1" } else { "m5_ok" });
        p.edit(|stream, _, log| {
            set(stream.last_mut().unwrap(), "code", int(code));
            let at = log.iter().position(|r| is(r, "end")).unwrap();
            log.insert(at + 1, object([("kind", text("closed")), ("code", int(code)), ("ended", Value::Bool(ended))]));
            log.insert(at, object([("kind", text("opened"))]));
            set(log.last_mut().unwrap(), key, Value::Array(vec![Value::Array(vec![text(reason), text(note)])]));
        });
        let (_, val, _) = p.run_unit("verdict.json");
        (v(&val, "verdict").clone(), v(&val, "general").clone(), val.canonical())
    };
    const LEFT: &str = "closed over unsaved text";
    let (verdict, _, said) = closed("finished-unsaved", "M1", 4, false, "also", LEFT, "at the end: code 4, ended False");
    assert_eq!(verdict, text("Passed"), "{said}");
    for (name, code, ended, key, reason, note) in [
        ("unsaved", 4, false, "also", LEFT, "at the end: code 4, ended False"),
        ("broke", 1, true, "beside", "crash", "at the end: code 1, ended True"),
    ] {
        let (_, general, said) = closed(&format!("finished-{name}-long"), "EJ", code, ended, key, reason, note);
        assert_eq!(general, text("Passed"), "{name}: {said}");
        assert!(!said.contains("the unit ended"), "{name}: {said}");
    }
    for (name, code, ended, reason, note) in [
        ("by-the-solver", 4, false, LEFT, "exit code 4"), ("without-a-note", 4, false, LEFT, ""),
        ("crash", 1, false, "crash", "at the end: code 1, ended False"),
    ] {
        let (verdict, _, said) = closed(&format!("finished-{name}"), "M1", code, ended, "also", reason, note);
        assert_eq!(verdict, text("Failed"), "{name}: {said}");
    }
}

/// A start of the program that did not come to a launch, or whose launch nobody wrote down as opened, stands between the others. The
/// rest that came before it is still a rest, and no other launch takes its place.
#[test]
fn a_start_without_a_window_takes_no_rest_away() {
    let plain = |kind: &str| object([("kind", text(kind))]);
    let end = object([("kind", text("end")), ("class", text("paused"))]);
    let closed = object([("kind", text("closed")), ("code", int(4)), ("ended", Value::Bool(false))]);
    let resting = [plain("opening"), plain("opened"), end.clone(), closed.clone()];
    let left = object([("kind", text("closed")), ("code", Value::Null), ("ended", Value::Bool(false))]);
    let failed = [plain("opening"), end, left];
    for (name, code, launched, wanted) in [("never-started", 4, false, "Passed"), ("not-opened", 4, true, "Passed"), ("crashed", 1, true, "Unprovable")] {
        let p = Played::new(&format!("start-{name}"), "run1/EJ/1", "EJ", "m5_ok");
        p.edit(|stream, choices, log| {
            let last = stream.last_mut().unwrap();
            set(last, "code", int(4));
            let at = v(last, "at").as_i64().unwrap() as usize;
            let mut more = |launch: usize, at: usize, code: usize| {
                let mut stop = host(launch, "stop", [("lost", int(0))]);
                set(&mut stop, "at", int(at + 1));
                stream.extend([drv(launch, "launch", at, [("nonce", hash(&format!("{launch}")))]), stop, drv(launch, "exit", at + 2, [("code", int(code))])]);
            };
            if launched { more(2, at + 10, if code == 4 { 0 } else { code }) }
            more(if launched { 3 } else { 2 }, at + 20, 0);
            // Each row of the driver keeps the row of the log that it belongs to, also behind the new one.
            let cut = log.iter().position(|r| is(r, "end")).unwrap();
            let first = log.iter().position(|r| is(r, "seen")).unwrap();
            let began = [log.iter().find(|r| is(r, "began")).unwrap().clone()];
            log.splice(cut..cut, [&resting[2..], &began[..], &failed[..], &began[..], &[plain("opening"), plain("opened")]].concat());
            log.splice(first..first, resting[..2].iter().cloned());
            for r in choices.iter_mut().filter(|r| !is(r, "pressed")) {
                let row = v(r, "row").as_i64().unwrap() as usize;
                if row <= cut { set(r, "row", int(row + 2)) }
            }
            for r in choices.iter_mut().filter(|r| is(r, "delivery") || is(r, "decision")) { set(r, "row", int(first + 3)) }
        });
        let (_, val, _) = p.run_unit("verdict.json");
        assert_eq!(v(&val, "general"), &text(wanted), "{name}: {}", val.canonical());
    }
}

/// The driver died after it had kept the record, and the next one wrote the end down again. It did not open the program, so it says that
/// its own record is open.
#[test]
fn an_end_that_another_driver_wrote_down_again() {
    let p = Played::new("again", "run1/M1/1", "M1", "m1");
    let whole = p.log();
    let row = |kind: &str| whole.iter().find(|r| is(r, kind)).unwrap().clone();
    let closed = |code: Value, ended: bool| object([("kind", text("closed")), ("code", code), ("ended", Value::Bool(ended))]);
    let open = object([("kind", text("record")), ("state", text("open")), ("segment", int(0))]);
    let mut last = row("result");
    set(&mut last, "record", text("open"));
    let before: Vec<Value> = whole[..whole.len() - 1].iter()
        .flat_map(|r| if is(r, "sealed") { vec![closed(int(0), true), r.clone()] } else { vec![r.clone()] }).collect();
    let again = [row("end"), closed(Value::Null, false), row("sealed"), open.clone(), last.clone()];
    let all = |rows: &[&[Value]]| rows.concat();
    let but = |rows: &[Value], kind: &str| rows.iter().filter(|r| !is(r, kind)).cloned().collect::<Vec<_>>();
    let kept = before.iter().position(|r| r.get("state") == Some(&text("kept"))).unwrap();
    let mut other = again.clone();
    set(change(&mut other[2], "files"), "session/new", Value::Array(vec![int(1), hash("new")]));
    let mut second = before.clone();
    set(&mut second[kept], "segment", int(2));
    let opened = object([("kind", text("opened"))]);
    for (name, rows, wanted) in [
        ("whole", all(&[&before, &again]), 0),
        ("no-seal-again", all(&[&before, &but(&again, "sealed")]), 4),
        ("other-files", all(&[&before, &other]), 4),
        ("not-closed-before", all(&[&but(&before, "closed"), &again]), 4),
        ("not-kept", all(&[&before[..kept], &before[kept + 1..], &again]), 4),
        ("second-segment", all(&[&second, &again]), 4),
        ("opened-again", all(&[&before, &[opened], &again]), 4),
        ("ended-by-this-one", all(&[&before, &again[..1], &[closed(int(0), true)], &again[2..]]), 4),
        ("nobody-says-open", all(&[&before, &but(&again, "record")]), 4),
    ] {
        write_log(&p.unit_dir.join("evidence"), &rows);
        let (code, said) = p.verdict(&format!("{name}.json"));
        assert_eq!(code, wanted, "{name}: {said}");
    }
}

/// A task with a judge of its own passes no crash either: its judge asks, or the general part does.
#[test]
fn a_crash_is_never_passed_whatever_the_task() {
    for n in 1..=11 {
        let task = format!("M{n}");
        let (general, said) = rested(&format!("crash-m{n}"), &task, 1, &[object([("kind", text("closed")), ("code", int(1)), ("ended", Value::Bool(false))])]);
        assert!(!said.contains(r#""verdict":"Passed""#), "{task}: {said}");
        if matches!(n, 5 | 9 | 11) { assert!(general != text("Passed") && said.contains("without a known end"), "{task}: {said}") }
    }
}

#[test]
fn a_log_without_its_last_row_is_unprovable() {
    let p = Played::new("ended-cut", "run1/M1/1", "M1", "m1");
    let whole = p.log();
    let kept = whole.len() - 1;
    for (at, rows) in [
        whole[..kept].to_vec(),
        whole[..kept - 1].to_vec(),
        whole.iter().filter(|r| !is(r, "end")).cloned().collect(),
        [&whole[..], &whole[..1]].concat(),
    ].iter().enumerate() {
        write_log(&p.unit_dir.join("evidence"), rows);
        let (code, said) = p.verdict(&format!("verdict-{at}.json"));
        assert_eq!(code, 4, "case {at}: {said}");
    }
}

#[test]
fn a_record_that_was_not_kept_and_an_end_that_says_two_things() {
    let p = Played::new("ended-two", "run1/M1/1", "M1", "m1");
    let whole = p.log();
    let with = |out: &str, kind: &str, key: &str, to: Value| {
        let mut rows = whole.clone();
        set(rows.iter_mut().find(|r| is(r, kind)).unwrap(), key, to);
        write_log(&p.unit_dir.join("evidence"), &rows);
        p.verdict(out)
    };
    for (at, state) in ["lost", "open"].iter().enumerate() {
        let (code, said) = with(&format!("record-{at}.json"), "result", "record", text(state));
        assert_eq!(code, 4, "{state}: {said}");
    }
    assert_eq!(with("null.json", "result", "reason", Value::Null).0, 4);
    assert_eq!(with("unit.json", "end", "unit", text("run1/M1/2")).0, 2);
    assert_eq!(with("class.json", "result", "class", text("solver")).0, 2);
    // The driver never takes an end back: what stands in `end` is in `result` too.
    assert_eq!(with("taken-back.json", "end", "reason", text("crash")).0, 2);
}

// ---- A key that the code editor took -----------------------------------------------------------------------------------

/// The solver only waited where the key was, so no press explains the commit.
fn unpressed(p: &Played) {
    p.edit(|stream, _, log| {
        stream.retain(|r| !is(r, "press") || ![int(900), int(901)].contains(v(r, "id")));
        let row = log.iter_mut().find(|r| r.get("action").is_some_and(|a| a.get("key") == Some(&text("Enter")))).unwrap();
        set(row, "action", object([("do", text("wait")), ("ms", int(300))]));
    });
}

#[test]
fn a_commit_by_the_editors_key_in_a_unit_without_a_judge() {
    let p = Played::new("editor-ej", "run1/EJ/1", "EJ", "m5_editor");
    let (code, val, err) = p.run_unit("right.json");
    assert_eq!((code, v(&val, "general")), (4, &text("Passed")), "stderr={err} {}", val.canonical());
    // The window heard each key of that press, so the commit came from something else, and nobody knows from what.
    p.edit(|stream, _, _| {
        let at = stream.iter().position(|r| is(r, "press") && v(r, "id") == &int(901)).unwrap();
        let mut third = stream[at].clone();
        set(&mut third, "id", int(902));
        stream.insert(at + 1, third);
    });
    let (code, val, _) = p.run_unit("heard.json");
    assert_eq!((code, v(&val, "general")), (4, &text("Unprovable")), "{}", val.canonical());
    let p = Played::new("editor-ej-none", "run1/EJ/1", "EJ", "m5_editor");
    unpressed(&p);
    let (code, said) = p.verdict("none.json");
    assert_eq!(code, 2, "no press of the solver: {said}");
    // The log has the input, and the driver's channel lost the press. So nobody knows that there was none.
    let p = Played::new("editor-ej-lost", "run1/EJ/1", "EJ", "m5_editor");
    p.edit(|_, choices, log| {
        let row = log.iter().position(|r| r.get("action").is_some_and(|a| a.get("key") == Some(&text("Enter")))).unwrap() + 1;
        let press = v(choices.iter().find(|r| is(r, "press") && v(r, "row") == &int(row)).unwrap(), "press").clone();
        choices.retain(|r| r.get("press") != Some(&press));
    });
    let (code, val, _) = p.run_unit("lost.json");
    assert_eq!((code, v(&val, "verdict"), v(&val, "general")), (4, &text("Unprovable"), &text("Unprovable")), "{}", val.canonical());
    assert!(v(&val, "missing").canonical().contains("a driver input without its press"), "{}", val.canonical());
}

#[test]
fn a_layout_that_the_window_stored_at_opening_or_beside_a_command() {
    let twice = |rows: &mut Vec<Value>, kind: &str, name: &str| {
        let at = rows.iter().position(|r| is(r, kind)).unwrap();
        let mut second = rows[at].clone();
        set(&mut second, name, int(77));
        rows.insert(at + 1, second);
    };
    type Change<'a> = &'a dyn Fn(&mut Vec<Value>, &mut Vec<Value>);
    // The driver's one input before it put nothing down.
    let idle: Change = &|stream, choices| {
        stream.retain(|r| !is(r, "press"));
        set(choices.iter_mut().find(|r| is(r, "pressed")).unwrap(), "events", int(0));
    };
    let cases: [(&str, Change, &str); 11] = [
        ("opening-wait", idle, "Passed"),
        ("opening-move", idle, "Passed"),
        ("opening-release", idle, "Passed"),
        // Another program before it heard its own input. That says nothing of this one.
        ("opening-again", &|stream, choices| {
            idle(stream, choices);
            stream.iter_mut().chain(choices.iter_mut()).for_each(|r| set(r, "launch", int(2)));
            let row = |mut r: Value, at: usize| { set(&mut r, "at", int(at)); r };
            let first = [drv(1, "launch", 1, [("nonce", hash("first"))]), row(host(1, "press", [("id", int(1))]), 20), row(host(1, "stop", [("lost", int(0))]), 40),
                drv(1, "exit", 50, [("code", int(0))])];
            stream.splice(0..0, first);
        }, "Passed"),
        // Nobody knows what a click could have done that the window did not hear.
        ("opening-click", idle, "Unprovable"),
        ("opening", &|stream, choices| {
            stream.retain(|r| !is(r,"press"));
            choices.retain(|r| !is(r,"press") && !is(r,"pressed"));
        }, "Passed"),
        ("one", &|_, _| (), "Passed"),
        ("several", &|stream, choices| {
            twice(stream, "press", "id");
            for kind in ["press", "pressed"] { twice(choices, kind, "press"); }
            // The driver puts in one after the other.
            let first = v(choices.iter().find(|r| is(r, "press")).unwrap(), "at").clone();
            set(choices.iter_mut().find(|r| is(r, "pressed")).unwrap(), "at", first);
        }, "Passed"),
        ("none", &|stream, _| stream.retain(|r| !is(r, "press")), "Unprovable"),
        // The window heard something before the driver put anything in.
        ("other", &|stream, choices| {
            let heard = v(stream.iter().find(|r| is(r, "press")).unwrap(), "at").as_i64().unwrap() as usize;
            set(choices.iter_mut().find(|r| is(r, "press")).unwrap(), "at", int(heard + 1));
        }, "Unprovable"),
        // The driver only waited then.
        ("wait", &|_, choices| set(choices.iter_mut().find(|r| is(r, "pressed")).unwrap(), "events", int(0)), "Unprovable"),
    ];
    for (name, change_rows, wanted) in cases {
        let p = Played::new(&format!("stored-{name}"), "run1/M5/1", "M5", "m5_stored");
        p.edit(|stream, choices, log| {
            set(stream.iter_mut().find(|r| is(r, "dispatch")).unwrap(), "press", int(0));
            change_rows(stream, choices);
            if name=="opening" {
                let at = log.iter().position(|r| is(r,"input")).unwrap();
                log[at] = object([("kind",text("decision")),("what",text("silent")),("ids",Value::Array(vec![]))]);
                set(choices.iter_mut().find(|r|is(r,"decision")).unwrap(),"row",int(at+1));
            }
            if name.starts_with("opening-") {
                let what = name.trim_start_matches("opening-").replace("again", "wait");
                set(log.iter_mut().find(|r| is(r, "input")).unwrap(), "action", object([("do", text(&what))]));
            }
            if name=="several" {
                let at = log.iter().position(|r| is(r,"end")).unwrap();
                log.insert(at,object([("kind",text("input")),("action",act("K",&[]))]));
                set(choices.iter_mut().find(|r| is(r,"press") && r.get("press")==Some(&int(77))).unwrap(),"row",int(at+1));
            }
        });
        let (_, val, err) = p.run_unit("verdict.json");
        assert_eq!(v(&val, "general"), &text(wanted), "{name}: {err} {}", val.canonical());
    }
    // It was stored beside a turn and names the press of that turn.
    for mode in ["m5_beside_stored", "m5_first_stored"] {
        let p = Played::new(mode, "run1/M5/1", "M5", mode);
        p.edit(|stream, _, _| {
            let press = v(stream.iter().find(|r| is(r, "dispatch")).unwrap(), "press").clone();
            set(stream.iter_mut().rfind(|r| is(r, "dispatch")).unwrap(), "press", press);
        });
        let (_, val, err) = p.run_unit("verdict.json");
        assert_eq!(v(&val, "general"), &text("Passed"), "beside: {err} {}", val.canonical());
    }
}

/// The commit names a press that the window heard. It is the solver's only if the driver put it in, and not long before.
#[test]
fn a_press_that_the_driver_did_not_put_in_is_nobodys() {
    let heard = |stream: &[Value], id: &Value| stream.iter().position(|r| is(r, "press") && r.get("id") == Some(id)).unwrap();
    let time = |r: &Value| v(r, "at").as_i64().unwrap() as usize;
    // Everything from a row of the program on, so much later.
    let later = |stream: &mut Vec<Value>, choices: &mut Vec<Value>, from: usize, by: usize| {
        let over = time(&stream[from]);
        stream[from..].iter_mut().for_each(|r| { let at = time(r) + by; set(r, "at", int(at)); });
        choices.iter_mut().filter(|r| time(r) > over).for_each(|r| { let at = time(r) + by; set(r, "at", int(at)); });
    };
    for (task, mode, code, part) in [("EJ", "m5_ok", 4, "general"), ("M1", "m1", 0, "verdict")] {
        let p = Played::new(&format!("nobodys-{task}"), &format!("run1/{task}/1"), task, mode);
        let whole = (fs::read(p.record_dir.join("stream.jsonl")).unwrap(), fs::read(p.record_dir.join("choices.jsonl")).unwrap());
        let check = |name: &str, wanted: &str, edit: &dyn Fn(&mut Vec<Value>, &mut Vec<Value>)| {
            fs::write(p.record_dir.join("stream.jsonl"), &whole.0).unwrap();
            fs::write(p.record_dir.join("choices.jsonl"), &whole.1).unwrap();
            p.edit(|stream, choices, _| edit(stream, choices));
            let (got, val, err) = p.run_unit(&format!("{name}.json"));
            assert_eq!((got, v(&val, part)), (if wanted == "Passed" { code } else { 4 }, &text(wanted)), "{task} {name}: {err} {}", val.canonical());
        };
        check("right", "Passed", &|_, _| ());
        // A window that draws hears it a little after the driver's receipt.
        check("late", "Passed", &|stream, choices| later(stream, choices, heard(stream, &int(1)), 400_000_000));
        check("much-later", "Unprovable", &|stream, choices| later(stream, choices, heard(stream, &int(1)), 3_000_000_000));
        check("before", "Unprovable", &|stream, choices| {
            let at = time(&stream[heard(stream, &int(1))]);
            choices.iter_mut().filter(|r| time(r) <= at && !is(r, "look")).for_each(|r| set(r, "at", int(at + 1)));
        });
    }
    // The key that the code editor took names nothing, and the commit comes no later than any other.
    let p = Played::new("editor-late", "run1/EJ/1", "EJ", "m5_editor");
    p.edit(|stream, choices, _| {
        let from = stream.iter().position(|r| r.get("row") == Some(&hash("operation.execute"))).unwrap() - 1;
        later(stream, choices, from, 3_000_000_000);
    });
    let (_, val, _) = p.run_unit("late.json");
    assert_eq!(v(&val, "general"), &text("Unprovable"), "{}", val.canonical());
}

#[test]
fn drill_maximum_work_count_is_a_verdict() {
    let p=Played::new("large-count","run1/ES/1","ES","es_exit");
    lose(&p,9,2,"completed");
    let path=p.unit_dir.join("evidence/ends-1.json");
    let mut ends=json::parse(&fs::read(&path).unwrap()).unwrap();
    let Value::Array(launches)=change(&mut ends,"launches") else {panic!()};
    set(change(&mut launches[0],"works"),"dispatch",Value::Int(i64::MAX));
    let bytes=ends.canonical();
    fs::write(path,&bytes).unwrap();
    let mut log=p.log();
    let kept=log.iter_mut().rfind(|r|is(r,"record")).unwrap();
    set(change(kept,"files"),"ends",Value::Array(vec![int(bytes.len()),hash(&bytes)]));
    write_log(&p.unit_dir.join("evidence"),&log);
    assert_eq!(p.verdict("bad-count.json").0,4);
}

/// A whole note can prove no import without identifying one origin. Keep the press and the replay.
#[test]
fn drill_unknown_origin_is_local() {
    for (task, mode) in [("M1", "m1"), ("EJ", "m5_ok")] {
        let p = Played::new(&format!("no-origin-{task}"), &format!("run1/{task}/1"), task, mode);
        let notes = p.world_dir.join("session/notes");
        let mut rows: Vec<_> = fs::read_to_string(&notes).unwrap().lines().map(|l| json::parse(l.as_bytes()).unwrap()).collect();
        for own in &mut rows { set(own, "origin", Value::Null); }
        let bytes: String = rows.iter().map(|r| r.canonical() + "\n").collect();
        fs::write(notes, &bytes).unwrap();
        p.edit(|_, _, log| {
            let seal = log.iter_mut().find(|r| is(r, "sealed")).unwrap();
            set(change(seal, "files"), "session/notes", Value::Array(vec![int(bytes.len()), hash(&bytes)]));
        });
        let (code, said, _) = p.run_unit("unknown.json");
        assert_eq!(v(&said,"general"), &text("Passed"), "{}",said.canonical());
        assert_eq!(code, if task=="M1" {0} else {4});
    }
}

#[test]
fn drill_missing_pixels() {
    let p = Played::new("pixels","run1/M1/1","M1","m1");
    let image = p.unit_dir.join(format!("evidence/frames/{}.png",sha256_hex(b"img-2")));
    fs::write(&image,b"other").unwrap();
    assert_eq!(p.verdict("tampered.json").0,2);
    fs::remove_file(image).unwrap();
    assert_eq!(p.verdict("absent.json").0,4);
}

#[test]
fn drill_motion_cannot_make_a_turn() {
    for what in ["move", "wait", "release", "type"] {
        let p = Played::new(what, "run1/M1/1", "M1", "m1");
        p.edit(|_,_,log| {
            let input = log.iter_mut().filter(|r| is(r,"input")).nth(1).unwrap();
            set(change(input,"action"),"do",text(what));
        });
        assert_eq!(p.verdict("out.json").0,4,"{what}");
    }
}

#[test]
fn drill_result_must_precede_the_next_commit() {
    let p = Played::new("quick", "run1/M5/1","M5","quick");
    let mut facts = json::parse(&fs::read(&p.start_file).unwrap()).unwrap();
    set(&mut facts,"operands",object([("Q",int(9426))]));
    fs::write(&p.start_file, facts.canonical()).unwrap();
    let before = p.run_unit("before.json").1;
    assert_eq!(v(&before,"general"), &text("Passed"), "{}",before.canonical());
    unseen(&p);
    let after = p.run_unit("late.json").1;
    // The display can pass a frame over: nobody knows whether that result was seen.
    assert_eq!(v(&after,"general"), &text("Unprovable"), "{}",after.canonical());
    assert!(v(&after,"missing").canonical().contains("the next commit came before the previous result stood on screen"));
}

/// The first result was confirmed only behind the second commit, so nobody knows whether the solver saw it.
fn unseen(p: &Played) {
    p.edit(|stream, _, _| {
        let i = stream.iter().position(|r| is(r, "delivery") && r.get("frame") == Some(&int(2))).unwrap();
        let mut late = stream.remove(i);
        let second = stream.iter().rposition(|r| is(r, "action")).unwrap();
        set(&mut late, "at", v(&stream[second], "at").clone());
        stream.insert(second + 1, late);
    });
}

/// What is missing at one place ends no reading. A fault that the journals or the rows prove without it is told as one, and with the gap
/// alone the unit stays open.
#[test]
fn a_gap_hides_no_fault_that_is_proven_without_it() {
    type Edit = fn(&Played);
    // Behind the last action, with the clock of its neighbour.
    fn insert(rows: &mut Vec<Value>, mut row: Value) {
        let at = rows.iter().rposition(|r| is(r, "closing")).unwrap();
        set(&mut row, "at", v(&rows[at], "at").clone());
        rows.insert(at, row);
    }
    let gaps: [(&str, Edit, &str); 5] = [
        ("row", |p| p.edit(|stream, _, _| insert(stream, host(1, "unfamiliar", []))), "rows that this judge does not know"),
        ("choice", |p| p.edit(|_, choices, _| {
            let at = v(choices.last().unwrap(), "at").as_i64().unwrap() as usize;
            choices.push(drv(1, "unfamiliar", at, []));
        }), "unknown driver choice"),
        ("pixels", |p| {
            let frames = p.unit_dir.join("evidence/frames");
            fs::remove_file(fs::read_dir(frames).unwrap().next().unwrap().unwrap().path()).unwrap();
        }, "recorded picture"),
        ("unseen", unseen, "the next commit came before the previous result stood on screen"),
        ("crash", |p| p.edit(|stream, _, _| set(stream.last_mut().unwrap(), "code", int(3))), "a launch without a known end"),
    ];
    let faults: [(&str, &str, Edit, &str); 5] = [
        ("start", "quick", |p| {
            let mut facts = json::parse(&fs::read(&p.start_file).unwrap()).unwrap();
            set(&mut facts, "state_digest", hash("another state"));
            fs::write(&p.start_file, facts.canonical()).unwrap();
        }, "start state digest disagrees with replay"),
        ("refused", "quick", |p| p.edit(|stream, _, _| {
            let press = v(stream.iter().rfind(|r| is(r, "press")).unwrap(), "id").clone();
            insert(stream, host(1, "refused", [("actions", int(1)), ("command", hash("no")), ("id", int(0)), ("press", press), ("work", text("dispatch"))]));
        }), "a refused action changed something"),
        ("twice", "quick", |p| p.edit(|stream, _, _| {
            let press = v(stream.iter().find(|r| is(r, "dispatch")).unwrap(), "press").clone();
            set(stream.iter_mut().rfind(|r| is(r, "dispatch")).unwrap(), "press", press);
        }), "a press that another commit has"),
        ("nobody", "quick", |p| p.edit(|stream, _, _| {
            set(stream.iter_mut().rfind(|r| is(r, "dispatch")).unwrap(), "press", int(0));
        }), "no press of the solver"),
        ("import", "m5_imported", |_| (), "unit used an imported macro"),
    ];
    let judged = |name: &str, mode: &str, edits: &[Edit]| {
        let p = Played::new(name, "run2/EJ/1", "EJ", mode);
        edits.iter().for_each(|edit| edit(&p));
        let (code, val, _) = p.run_unit("verdict.json");
        (code, v(&val, "general").as_str().unwrap().to_owned(), v(&val, if code == 2 { "reasons" } else { "missing" }).canonical())
    };
    let alone = |(gap, open, says): (&str, Edit, &str)| {
        let (code, general, why) = judged(&format!("gap-{gap}"), "quick", &[open]);
        assert!(code == 4 && general == "Unprovable" && why.contains(says), "{gap}: {code} {why}");
    };
    let both = |(gap, open, _): (&str, Edit, &str), (fault, mode, wrong, says): (&str, &str, Edit, &str)| {
        let (code, general, why) = judged(&format!("gap-{gap}-{fault}"), mode, &[open, wrong]);
        assert!(code == 2 && general == "Failed" && why.contains(says), "{gap} {fault}: {code} {why}");
    };
    // Every fault behind the first gap, and one fault behind every gap.
    std::thread::scope(|s| {
        s.spawn(|| gaps.into_iter().for_each(alone));
        s.spawn(|| faults.into_iter().for_each(|fault| both(gaps[0], fault)));
        s.spawn(|| gaps.into_iter().skip(1).for_each(|gap| both(gap, faults[2])));
    });
}

/// The record of such a unit is whole. So the task's own judge goes on, and only its `Passed` is barred.
#[test]
fn a_result_that_nobody_saw_bars_only_passed() {
    let p = Played::new("unseen-m5", "run2/M5/1", "M5", "quick");
    let mut facts = json::parse(&fs::read(&p.start_file).unwrap()).unwrap();
    set(&mut facts, "operands", object([("Q", int(9426))]));
    fs::write(&p.start_file, facts.canonical()).unwrap();
    let before = p.run_unit("before.json").1;
    assert_eq!((v(&before, "general"), v(&before, "verdict")), (&text("Passed"), &text("Failed")));
    unseen(&p);
    let (code, after, _) = p.run_unit("after.json");
    assert_eq!((code, v(&after, "general"), v(&after, "verdict")), (2, &text("Unprovable"), &text("Failed")), "{}", after.canonical());
    assert_eq!((v(&after, "lines"), v(&after, "reasons")), (v(&before, "lines"), v(&before, "reasons")));
    assert!(v(&after, "missing").canonical().contains("previous result stood on screen"), "{}", after.canonical());
    // A whole unit with another customisation file than the driver saw meets every line and does not pass.
    let p = Played::new("other-file", "run2/M1/1", "M1", "m1");
    assert_eq!(p.verdict("whole.json").0, 0);
    let ends = p.unit_dir.join("evidence/ends-1.json");
    p.edit(|stream, _, _| {
        let mut row = host(1, "overlay", [("last", hash("file")), ("look", int(1)), ("rows", int(1)), ("state", hash("settings"))]);
        set(&mut row, "at", v(&stream[0], "at").clone());
        stream.insert(1, row);
    });
    // `ends` holds what the driver found before the start: no file.
    let mut kept = json::parse(&fs::read(&ends).unwrap()).unwrap();
    let Value::Array(launches) = change(&mut kept, "launches") else { panic!() };
    set(&mut launches[0], "overlay", Value::Null);
    let bytes = kept.canonical() + "\n";
    fs::write(&ends, &bytes).unwrap();
    let mut log = p.log();
    for r in log.iter_mut().filter(|r| r.get("state") == Some(&text("kept")) && r.get("files").is_some()) {
        *change(change(r, "files"), "ends") = Value::Array(vec![int(bytes.len()), hash(&bytes)]);
    }
    write_log(&p.unit_dir.join("evidence"), &log);
    let (code, said) = p.verdict("other.json");
    assert!(code == 4 && said.contains("another customisation file than the driver saw"), "{said}");
}

#[test]
fn drill_sound_replay_is_stable_across_a_pause_and_incidental_events() {
    let p = Played::new("stable","run1/M1/1","M1","m1");
    let first = p.run_unit("first.json").1;
    assert_eq!(v(&first,"verdict"), &text("Passed"));
    assert!(v(&first,"reasons").canonical().contains("M1"));
    p.edit(|_,_,log| {
        let at = log.iter().position(|r| is(r,"end")).unwrap();
        log.splice(at..at,["pause","resume","tooltip","theme"].map(|k| object([("kind",text(k))])));
    });
    assert_eq!(p.run_unit("second.json").1,first);
    assert_eq!(p.run_unit("third.json").1,first);
    p.edit(|_,_,log| {
        let input=log.iter_mut().filter(|r|is(r,"input")).nth(1).unwrap();
        set(change(input,"action"),"do",text("move"));
    });
    let (code,open,_) = p.run_unit("motion.json");
    assert_eq!(code,4);
    assert!(v(&open,"missing").canonical().contains("one-turn preview"));
}

#[test]
fn attack_closed_files() {
    use c600_session::journal::{scan,frame};
    for (case, expected) in [("played",0),("unpressed",2)] {
        let p = Played::new(&format!("m1-attack-{case}"),"run1/M1/1","M1","m1_editor");
        if expected==2 { unpressed(&p); }
        assert_eq!(p.verdict("whole.json").0,expected);
        for file in ["journal","notes"] {
            let path = p.world_dir.join("session").join(file);
            let whole = fs::read(&path).unwrap();
            let journal = file=="journal";
            let frames:Vec<_> = if journal { scan(&whole).payloads.iter().map(|v| frame(v)).collect() } else { vec![] };
            let rows:Vec<_> = if journal { frames.iter().map(Vec::as_slice).collect() }
                else { whole.split_inclusive(|&b| b==b'\n').collect() };
            let edit = |row:&[u8]| {
                if journal {
                    let mut r = json::parse(&scan(row).payloads[0]).unwrap();
                    set(&mut r,"record",text("unknown"));
                    frame(r.canonical().as_bytes())
                } else {
                    let mut r = json::parse(row).unwrap();
                    set(&mut r,"origin",Value::Null);
                    (r.canonical()+"\n").into_bytes()
                }
            };
            attack::mutations(&whole,&rows,edit,|kind,i,bytes| {
                fs::write(&path,bytes).unwrap();
                let opts = c600_k2_judge::UnitOptions { world:Some(&p.world_dir), record:Some(&p.record_dir), handoff:Some(&p.handoff_file) };
                let out = p.root.join("mutation.json");
                let result = c600_k2_judge::unit(&p.unit_dir,&p.start_file,&out,opts);
                assert!(matches!(result,Err(f) if matches!(f.exit,2|4)), "{case} {file} {kind} row {i}");
                fs::remove_file(out).unwrap();
            });
            fs::write(path,whole).unwrap();
        }
    }
}

#[test]
fn attack_edited_origin() {
    let p = Played::new("edited-origin", "run1/M1/1", "M1", "m1");
    let notes = p.world_dir.join("session/notes");
    let before = fs::read_to_string(&notes).unwrap();
    let mut rows: Vec<_> = before.lines().map(|s| json::parse(s.as_bytes()).unwrap()).collect();
    set(&mut rows[1], "origin", object([("kind", text("workspace"))]));
    let bytes: String = rows.iter().map(|r| r.canonical()+"\n").collect();
    assert_ne!(bytes, before);
    fs::write(notes, bytes).unwrap();
    let (code, said) = p.verdict("changed.json");
    assert_ne!(code, 0, "{said}");
}

/// A solve keeps the last state before a reset beside itself. Nothing reads that copy, but the driver sealed it.
#[test]
fn drill_kept_copy_is_held_against_its_seal() {
    let p = Played::new("kept-copy", "run1/M1/1", "M1", "m1");
    let copy = p.world_dir.join("session/previous");
    fs::create_dir_all(&copy).unwrap();
    let files = [("journal", b"an older journal".as_slice()), ("notes", b"{}\n")];
    for (name, bytes) in files { fs::write(copy.join(name), bytes).unwrap(); }
    p.edit(|_, _, log| {
        let seal = log.iter_mut().find(|r| is(r, "sealed")).unwrap();
        for (name, bytes) in files {
            set(change(seal, "files"), &format!("session/previous/{name}"), Value::Array(vec![int(bytes.len()), text(&sha256_hex(bytes))]));
        }
    });
    assert_eq!(p.verdict("whole.json").0, 0);
    for (name, bytes) in files {
        fs::write(copy.join(name), b"another").unwrap();
        assert_ne!(p.verdict(&format!("{name}-changed.json")).0, 0, "{name}");
        fs::remove_file(copy.join(name)).unwrap();
        assert_eq!(p.verdict(&format!("{name}-absent.json")).0, 4, "{name}");
        fs::write(copy.join(name), bytes).unwrap();
    }
}

#[test]
fn attack_ignored_notes() {
    let p = Played::new("ignored-notes", "run1/M1/1", "M1", "m1");
    let notes = p.world_dir.join("session/notes");
    let bytes = fs::read_to_string(&notes).unwrap() + "[]\n";
    fs::write(notes, &bytes).unwrap();
    p.edit(|_, _, log| {
        let seal = log.iter_mut().find(|r| is(r, "sealed")).unwrap();
        set(change(seal, "files"), "session/notes", Value::Array(vec![int(bytes.len()), hash(&bytes)]));
    });
    let (code, said) = p.verdict("ignored.json");
    assert_eq!(code, 4, "{said}");
}

#[test]
fn attack_kept_prefix() {
    let p = Played::new("changed-prefix", "run1/M1/1", "M1", "m1");
    let mut log = p.log();
    let end = log.iter().position(|r| is(r, "sealed")).unwrap();
    let mut kept = log.iter().find(|r| r.get("state")==Some(&text("kept"))).unwrap().clone();
    set(change(&mut kept, "files"), "choices", Value::Array(vec![int(1), hash("z")]));
    log.insert(end, kept);
    write_log(&p.unit_dir.join("evidence"), &log);
    let (code, said) = p.verdict("prefix.json");
    assert_eq!(code, 2, "{said}");
}

#[test]
fn attack_one_client_call_used_twice() {
    let p = Played::new("same-call","run1/M1/1","M1","m1");
    p.edit(|_,_,log| {
        let at = log.iter().position(|r|is(r,"end")).unwrap();
        let call = object([("kind",text("decision")),("what",text("call")),("ids",Value::Array(vec![text("a")]))]);
        log.splice(at..at,[call.clone(),call]);
    });
    assert_eq!(p.verdict("duplicate.json").0,2);
}

#[test]
fn attack_duplicate_client_number() {
    let p = Played::new("client", "run1/M1/1", "M1", "m1");
    p.edit(|_, choices, _| {
        let mut sent = choices.iter_mut().filter(|r| is(r,"press"));
        let row = v(sent.next().unwrap(),"row").clone();
        set(sent.next().unwrap(),"row",row);
    });
    let (code, said) = p.verdict("duplicate.json");
    assert_ne!(code, 0, "{said}");
}

#[test]
fn a_commit_without_any_press_fails_m1() {
    let p = Played::new("editor-m1-none", "run1/M1/1", "M1", "m1_editor");
    unpressed(&p);
    let (code, said) = p.verdict("none.json");
    assert_eq!(code, 2, "no press of the solver: {said}");
}

// ---- Missing or contradictory ------------------------------------------------------------------------------------------

#[test]
fn a_cut_or_torn_log_is_unprovable_and_a_broken_one_failed() {
    let p = Played::new("log-cut", "run1/M1/1", "M1", "m1");
    let (dir, whole) = (p.unit_dir.join("evidence"), p.log());
    let half = whole.len() / 2;
    let (first, before) = log_lines(&whole[..half], 1, String::new());
    // A driver died in the middle of a row, and nobody went on.
    fs::write(dir.join("log-1.jsonl"), first.clone() + "{\"before\"").unwrap();
    assert_eq!(p.verdict("cut.json").0, 4);
    // Another one went on and says so in its first row.
    let mut rest = whole[half..].to_vec();
    set(&mut rest[0], "torn", Value::Array(vec![Value::Array(vec![int(9), hash("{\"before\"")])]));
    fs::write(dir.join("log-2.jsonl"), log_lines(&rest, half + 1, before.clone()).0).unwrap();
    assert_eq!(p.verdict("torn.json").0, 4);
    fs::write(dir.join("log-1.jsonl"), first).unwrap();
    assert_eq!(p.verdict("torn-only.json").0, 4);
    // A row that does not follow the one before it is no missing row.
    fs::write(dir.join("log-2.jsonl"), log_lines(&whole[half..], half + 1, sha256_hex(b"other")).0).unwrap();
    assert_eq!(p.verdict("broken.json").0, 2);
}

#[test]
fn a_file_cut_after_its_seal_is_unprovable_and_an_altered_one_failed() {
    let p = Played::new("file-cut", "run1/M1/1", "M1", "m1");
    for (at, path) in [
        p.record_dir.join("stream.jsonl"), p.record_dir.join("choices.jsonl"), p.unit_dir.join("evidence/ends-1.json"),
        p.world_dir.join("session/journal"),
    ].iter().enumerate() {
        let whole = fs::read(path).unwrap();
        fs::write(path, &whole[..whole.len() - 1]).unwrap();
        assert_eq!(p.verdict(&format!("cut-{at}.json")).0, 4, "file {at} cut");
        let mut other = whole.clone();
        let last = other.len() - 3;
        other[last] ^= 1;
        fs::write(path, &other).unwrap();
        assert_eq!(p.verdict(&format!("altered-{at}.json")).0, 2, "file {at} altered");
        fs::write(path, &whole).unwrap();
    }
}

#[test]
fn a_missing_field_is_unprovable() {
    let p = Played::new("field-gone", "run1/M1/1", "M1", "m1");
    let start = json::parse(&fs::read(&p.start_file).unwrap()).unwrap();
    for (at, key) in ["history", "prepared", "files_digest", "state_digest", "task", "format"].iter().enumerate() {
        let Value::Object(mut less) = start.clone() else { panic!() };
        less.remove(*key);
        fs::write(&p.start_file, Value::Object(less).canonical()).unwrap();
        assert_eq!(p.verdict(&format!("start-{at}.json")).0, 4, "start without {key}");
    }
    // The right file with a state that the replay does not have contradicts the unit.
    let mut other = start.clone();
    *change(&mut other, "state_digest") = hash("other");
    fs::write(&p.start_file, other.canonical()).unwrap();
    assert_eq!(p.verdict("start-state.json").0, 2);
    fs::write(&p.start_file, start.canonical()).unwrap();
    let whole = p.log();
    for (at, (kind, key)) in [("began", "pins"), ("record", "files"), ("record", "segment"), ("sealed", "files")].iter().enumerate() {
        let mut rows = whole.clone();
        let Value::Object(row) = rows.iter_mut().rfind(|r| is(r, kind)).unwrap() else { panic!() };
        row.remove(*key);
        write_log(&p.unit_dir.join("evidence"), &rows);
        assert_eq!(p.verdict(&format!("log-{at}.json")).0, 4, "{kind} without {key}");
    }
}

#[test]
fn a_row_of_a_kind_that_this_judge_does_not_know_is_unprovable() {
    let p = Played::new("kind-new", "run1/M1/1", "M1", "m1");
    p.edit(|stream, _, _| {
        let at = stream.iter().position(|r| is(r, "stop")).unwrap();
        let mut new = stream[at].clone();
        set(&mut new, "kind", text("overlay"));
        stream.insert(at, new);
    });
    let (code, said) = p.verdict("verdict.json");
    assert_eq!(code, 4, "{said}");
    assert!(said.contains("overlay"), "{said}");
}

#[test]
fn a_picture_that_the_log_does_not_have_is_unprovable() {
    let p = Played::new("picture-other", "run1/M1/1", "M1", "m1");
    let mut handoff = json::parse(&fs::read(&p.handoff_file).unwrap()).unwrap();
    let Value::Array(pictures) = change(&mut handoff, "pictures") else { panic!() };
    *change(&mut pictures[1], "image") = hash("another picture");
    fs::write(&p.handoff_file, handoff.canonical()).unwrap();
    assert_eq!(p.verdict("verdict.json").0, 4);
}

/// The host's camera digest covers Global's 4D rotation alone (`Host::drawn`), so a step of the layout leaves it as it is.
#[test]
fn a_layout_there_and_back_is_no_turned_camera() {
    let p = Played::new("layout-home", "run1/M1/1", "M1", "m1_layout_home");
    let (code, said) = p.verdict("verdict.json");
    assert_eq!(code, 4, "{said}");
}

/// The driver looks again after the task, or the solver opens the program once more.
#[test]
fn a_later_launch_without_a_step_changes_nothing() {
    let p = Played::new("launch-later", "run1/M1/1", "M1", "m1");
    p.edit(|stream, _, _| {
        let nonce = hash("second");
        let at = v(stream.last().unwrap(), "at").as_i64().unwrap() as usize;
        let mut stop = host(2, "stop", [("lost", int(0))]);
        set(&mut stop, "at", int(at + 20));
        stream.extend([drv(2, "launch", at + 10, [("nonce", nonce)]), stop, drv(2, "exit", at + 30, [("code", int(0))])]);
    });
    let (code, said) = p.verdict("verdict.json");
    assert_eq!(code, 0, "{said}");
}

/// Alt+F4 can close the program before all of its key events went in, and then the driver does not know what became of it.
#[test]
fn a_press_that_closed_the_program_is_known() {
    let p = Played::new("closed-by-key", "run1/M1/1", "M1", "m1");
    p.edit(|stream, choices, log| {
        let at = stream.iter().position(|r| is(r, "closing")).unwrap();
        let when = v(&stream[at], "at").clone();
        let works = stream.iter().filter(|r| is(r, "begin") && r.get("work") == Some(&text("dispatch"))).count();
        let quit = [
            host(1, "press", [("id", int(950))]),
            host(1, "begin", [("work", text("dispatch")), ("id", int(works + 1)), ("opening", int(1)), ("command", hash("quit"))]),
            host(1, "dispatch", [
                ("id", int(works + 1)), ("press", int(950)), ("events", int(0)), ("row", hash("app.exit")),
                ("previews", int(0)), ("look", int(0)), ("decision", int(0)),
            ]),
            host(1, "end", [("work", text("dispatch")), ("id", int(works + 1)), ("fate", text("completed"))]),
        ];
        for mut r in quit.into_iter().rev() {
            set(&mut r, "at", when.clone());
            stream.insert(at, r);
        }
        let (look, when) = (v(choices.last().unwrap(), "at").as_i64().unwrap() as usize, when.as_i64().unwrap() as usize);
        let at = log.iter().position(|r| is(r,"end")).unwrap();
        log.insert(at,object([("kind",text("input")),("action",act("F4",&["Alt"]))]));
        choices.push(drv(1, "press", look, [("press", int(99)), ("decision", int(1)), ("row", int(at+1))]));
        choices.push(drv(1, "pressed", when, [("press", int(99)), ("events", int(3)), ("outcome", text("unknown"))]));
    });
    let (code, said) = p.verdict("closed.json");
    assert_eq!(code, 0, "{said}");
    p.edit(|stream, _, _| {
        let row = stream.iter_mut().find(|r| r.get("row") == Some(&hash("app.exit"))).unwrap();
        set(row, "row", hash("view.reset"));
    });
    let (code, said) = p.verdict("other.json");
    assert_eq!(code, 4, "{said}");
}

/// A script plays the units of a rehearsal. Such a unit is judged as any other, and its answer says who played it. Under the name of a
/// solver's run it never passes, whatever it did, nor does one of which nobody knows who played it.
#[test]
fn a_scripted_unit_is_never_a_solvers() {
    let said = |p: &Played, out: &str| {
        let (code, val, _) = p.run_unit(out);
        (code, v(&val, "channel").clone(), val.canonical())
    };
    let channel = |p: &Played, to: Option<&str>| p.edit(|_, _, log| {
        let Value::Object(row) = &mut log[0] else { panic!() };
        let Some(Value::Object(pins)) = row.get_mut("pins") else { panic!() };
        match to { Some(to) => pins.insert("channel".into(), text(to)), None => pins.remove("channel") };
    });
    let own = Played::new("by-script", "rehearse/M1/1", "M1", "m1");
    let (code, by, answer) = said(&own, "own.json");
    assert_eq!((code, by), (0, text("script")), "{answer}");
    channel(&own, Some("paid"));
    assert_eq!(said(&own, "paid.json").0, 4, "a rehearsal that a model played");
    // A unit from before the log named its channel has it in unit.json alone. That is enough for a rehearsal.
    channel(&own, None);
    assert_eq!(said(&own, "none.json").0, 4);
    fs::write(own.unit_dir.join("unit.json"), r#"{"channel":"script"}"#).unwrap();
    let (code, by, answer) = said(&own, "older.json");
    assert_eq!((code, by), (0, text("script")), "{answer}");
    for run in ["run1", "run2", "trial"] {
        let p = Played::new(&format!("script-as-{run}"), &format!("{run}/M1/1"), "M1", "m1");
        let (code, by, answer) = said(&p, "solver.json");
        assert_eq!((code, by), (0, text("subscription")), "{answer}");
        channel(&p, Some("script"));
        let (code, by, answer) = said(&p, "script.json");
        assert_eq!((code, by), (4, text("script")), "{answer}");
        assert!(answer.contains("a script played this unit"), "{answer}");
        channel(&p, None);
        fs::write(p.unit_dir.join("unit.json"), r#"{"channel":"subscription"}"#).unwrap();
        assert_eq!(said(&p, "unsaid.json").0, 4, "only the log's own word counts for a solver's run");
        channel(&p, Some("paid"));
        assert_eq!(said(&p, "two.json").0, 4, "unit.json names another channel");
    }
}

// ---- The call itself ---------------------------------------------------------------------------------------------------

#[test]
fn a_wrong_call_has_an_exit_code_of_its_own() {
    let p = Played::new("call", "run1/M1/1", "M1", "m1");
    let call = |args: &[&Path]| {
        Command::new(env!("CARGO_BIN_EXE_c600-k2-judge")).arg("unit").args(args).output().unwrap().status.code().unwrap()
    };
    let (start, out) = (Path::new("--start"), Path::new("--out"));
    let (unit, facts) = (p.unit_dir.as_path(), p.start_file.as_path());
    let there = p.root.join("there.json");
    fs::write(&there, "kept").unwrap();
    assert_eq!(call(&[]), 64);
    assert_eq!(call(&[unit, start, facts]), 64);
    assert_eq!(call(&[unit, start, facts, out]), 64);
    assert_eq!(call(&[unit, start, facts, out, &p.root.join("new.json"), Path::new("--else"), facts]), 64);
    assert_eq!(call(&[unit, start, facts, out, &there]), 64);
    assert_eq!(fs::read_to_string(&there).unwrap(), "kept");
    assert_eq!(call(&[unit, start, facts, out, &p.root.join("no-folder/new.json")]), 64);
    assert_eq!(call(&[unit, start, facts, out, &unit.join("new.json")]), 64);
    assert!(!unit.join("new.json").exists());
}

#[test]
fn the_handoff_has_no_default() {
    let p = Played::new("handoff-none", "run1/M1/1", "M1", "m1");
    fs::copy(&p.handoff_file, p.unit_dir.join("handoff.json")).unwrap();
    let (code, val, _) = p.run_with("verdict.json", None);
    assert_eq!(code, 4, "{}", val.canonical());
    assert!(v(&val, "missing").canonical().contains("handoff"));
}

// ---- ES ----------------------------------------------------------------------------------------------------------------

/// The program can lose the rows behind its exit, where the running time is paused. A long unit bears that where the journal has the
/// pause and nothing else, and its verdict names the gap.
#[test]
fn a_long_unit_bears_the_rows_that_were_lost_behind_the_exit() {
    let p = Played::new("es-exit", "run1/ES/1", "ES", "es_exit");
    lose(&p, 9, 2, "completed");
    let (_, val, err) = p.run_unit("verdict.json");
    assert_eq!((v(&val, "general"), v(&val, "task_judge")), (&text("Passed"), &text("ES")), "{err} {}", val.canonical());
    let gaps = v(v(&val, "facts"), "gaps").as_array().unwrap();
    let gap: Vec<_> = ["launch", "rows", "commands", "name"].iter().map(|key| v(&gaps[0], key).clone()).collect();
    assert_eq!((gaps.len(), gap), (1, vec![int(1), int(9), int(2), text("rows.1")]));
}

#[test]
fn every_other_loss_leaves_a_long_unit_unprovable() {
    let refused = |name: &str, task: &str, mode: &str, rows: usize, commands: isize, fate: &str, why: &str| {
        let p = Played::new(name, &format!("run1/{task}/1"), task, mode);
        lose(&p, rows, commands, fate);
        let (code, val, err) = p.run_unit("verdict.json");
        assert_eq!((code, v(&val, "general")), (4, &text("Unprovable")), "{name} {err} {}", val.canonical());
        assert!(val.canonical().contains(why), "{name} {}", val.canonical());
    };
    let (lost, count) = ("rows of launch 1 did not arrive", "launch 1 began 6 of the kind dispatch");
    refused("es-no-pause", "ES", "es", 9, 2, "completed", lost);
    refused("es-no-exit", "ES", "es_exit", 9, 2, "failed", lost);
    refused("es-commands", "ES", "es_exit", 5, 3, "completed", count);
    // The program counted fewer commands than have rows, which no loss explains.
    refused("es-fewer", "ES", "es_exit", 9, -1, "completed", "launch 1 began 2 of the kind dispatch, and 3 have rows");
    refused("m5-exit", "M5", "es_exit", 9, 2, "completed", lost);
}

/// Events are written by the hundred megabytes in a long unit. Their seal is checked and no size of theirs is a fault.
#[test]
fn drill_a_sealed_file_of_the_world_has_no_size_limit() {
    let p = Played::new("events","run1/M1/1","M1","m1");
    let world = p.unit_dir.parent().unwrap().join("worlds/world");
    let name = "events/1/events.jsonl";
    let path = world.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let seal = |bytes: &[u8], len: usize| p.edit(|_,_,log| {
        let sealed = log.iter_mut().rfind(|r| is(r,"sealed")).unwrap();
        set(change(sealed,"files"),name,Value::Array(vec![int(len),text(&sha256_hex(bytes))]));
    });
    fs::write(&path,b"one line").unwrap();
    seal(b"one line",8);
    assert_eq!(p.verdict("whole.json").0,0);
    fs::write(&path,b"one mine").unwrap();
    assert_eq!(p.verdict("altered.json").0,2);
    fs::write(&path,b"one").unwrap();
    assert_eq!(p.verdict("cut.json").0,4);
}
