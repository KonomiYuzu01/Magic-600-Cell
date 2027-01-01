//! A unit that goes on for days. Between two inputs a picture moves, and the window writes a row for each frame that it draws and one for
//! each that the display confirms. That is nearly all of a long record.
use super::*;
use std::io::Write;
use std::time::Instant;

/// A chain that goes on from what stands in the file, written row by row.
struct Chain {
    file: std::io::BufWriter<fs::File>,
    whole: c600_digest::Sha256,
    size: usize,
    rows: usize,
    last: String,
}

impl Chain {
    fn new(path: &Path, header: &Value, bodies: &[Value]) -> Self {
        let file = std::io::BufWriter::with_capacity(1 << 20, fs::File::create(path).unwrap());
        let mut chain = Self { file, whole: c600_digest::Sha256::new(), size: 0, rows: 0, last: String::new() };
        chain.line(&header.canonical());
        bodies.iter().for_each(|body| chain.add(body));
        chain
    }
    fn line(&mut self, line: &str) {
        self.last = sha256_hex(line.as_bytes());
        for part in [line.as_bytes(), b"\n"] {
            self.file.write_all(part).unwrap();
            self.whole.update(part);
            self.size += part.len();
        }
    }
    fn add(&mut self, body: &Value) {
        self.rows += 1;
        self.line(&format!(r#"{{"body":{},"n":{},"prev":"{}"}}"#, body.canonical(), self.rows, self.last));
    }
    fn seal(mut self) -> Value {
        self.file.flush().unwrap();
        Value::Array(vec![int(self.size), text(&c600_digest::hex(&self.whole.finish()))])
    }
}

/// The unit goes on before it closes: `steps` times the solver gets a picture and presses a key, the picture moves for `frames` frames, and
/// each of them is drawn and confirmed. Gives the length of the program's stream.
fn go_on(p: &Played, steps: usize, frames: usize) -> usize {
    let ev_dir = p.unit_dir.join("evidence");
    let ends_path = ev_dir.join("ends-1.json");
    let (stream_path, choices_path) = (p.record_dir.join("stream.jsonl"), p.record_dir.join("choices.jsonl"));
    let ((stream_header, mut rows), (choices_header, sent)) = (bodies(&stream_path), bodies(&choices_path));
    let end = rows.split_off(rows.iter().position(|r| is(r, "closing")).unwrap());
    let [mut stream, mut choices] = [(&stream_path, &stream_header, &rows), (&choices_path, &choices_header, &sent)]
        .map(|(path, header, bodies)| Chain::new(path, header, bodies));
    let mut handoff = json::parse(&fs::read(&p.handoff_file).unwrap()).unwrap();
    let Value::Array(pictures) = change(&mut handoff, "pictures") else { panic!() };
    let mut log = p.log();
    let closing = log.split_off(log.iter().position(|r| is(r, "end")).unwrap());

    let most = |rows: &[Value], kind: &str, key: &str| {
        rows.iter().filter(|r| is(r, kind)).filter_map(|r| v(r, key).as_i64()).max().unwrap_or(0) as usize
    };
    let last = |rows: &[Value], key: &str| rows.iter().filter_map(|r| v(r, key).as_i64()).max().unwrap() as usize;
    let host_rows: Vec<Value> = rows.iter().filter(|r| r.get("from") == Some(&text("host"))).cloned().collect();
    let (mut seq, mut own, mut at) = (last(&host_rows, "seq"), last(&sent, "seq"), last(&rows, "at").max(last(&sent, "at")));
    let (mut frame, mut work) = (most(&rows, "frame", "frame"), rows.iter().filter(|r| is(r, "begin") && r.get("work") == Some(&text("dispatch"))).count());
    let (mut look, mut press) = (most(&sent, "look", "look"), most(&sent, "press", "press").max(most(&rows, "press", "id")));
    let revision = v(rows.iter().rfind(|r| is(r, "frame")).unwrap(), "order").clone();
    let picture = pictures.last().unwrap().clone();
    let mut told = |stream: &mut Chain, at: usize, mut row: Value| {
        seq += 1;
        set(&mut row, "seq", int(seq));
        set(&mut row, "at", int(at));
        stream.add(&row);
        row
    };
    for step in 0..steps {
        // The solver gets the picture of the last frame.
        at += 1000;
        look += 1;
        press += 1;
        work += 1;
        let mut shown = picture.clone();
        set(&mut shown, "look", int(look));
        set(change(&mut shown, "frame"), "sequence", int(frame));
        let image = v(&shown, "image").clone();
        let journal = v(&shown, "journal").clone();
        pictures.push(shown);
        let reply = format!("call {step}: the picture is still turned, so once more to the left");
        log.push(object([("kind", text("seen")), ("active", int(step)), ("frame", image.clone()), ("journal", journal), ("previews", int(0)),
            ("capture", Value::Array(vec![int(at - 100), int(at - 50)]))]));
        let seen = log.len();
        log.push(object([("kind", text("told")), ("active", int(step)), ("text", text("the picture after your last action"))]));
        log.push(object([("kind", text("decision")), ("active", int(step)), ("ids", Value::Array(vec![text(&format!("call-{step}"))])), ("text", text(&reply))]));
        log.push(object([("kind", text("input")), ("active", int(step)), ("action", act("Left", &["Ctrl"]))]));
        let input = log.len();
        for (kind, after, fields) in [
            ("look", 0, object([("look", int(look)), ("frame", image), ("previews", int(0)), ("row", int(seen))])),
            ("delivery", 10, object([("delivery", int(look)), ("look", int(look)), ("row", int(seen + 1))])),
            ("decision", 20, object([("decision", int(look)), ("delivery", int(look)), ("handed", int(look)), ("row", int(seen + 2))])),
            ("press", 30, object([("press", int(press)), ("decision", int(look)), ("row", int(input))])),
            ("pressed", 60, object([("press", int(press)), ("events", int(2)), ("outcome", text("done"))])),
        ] {
            own += 1;
            let mut row = drv(1, kind, at + after, [("seq", int(own))]);
            let (Value::Object(row_fields), Value::Object(fields)) = (&mut row, fields) else { panic!() };
            row_fields.extend(fields);
            choices.add(&row);
        }
        let command = hash(&format!("turn {step}"));
        told(&mut stream, at + 40, host(1, "press", [("id", int(press))]));
        told(&mut stream, at + 45, host(1, "begin", [("work", text("dispatch")), ("id", int(work)), ("opening", int(1)), ("command", command)]));
        told(&mut stream, at + 50, host(1, "dispatch", [("id", int(work)), ("press", int(press)), ("events", int(0)), ("row", hash("view.camera.turn")),
            ("previews", int(0)), ("look", int(0)), ("decision", int(0))]));
        told(&mut stream, at + 55, host(1, "end", [("work", text("dispatch")), ("id", int(work)), ("fate", text("completed"))]));
        for _ in 0..frames {
            at += 16_000;
            frame += 1;
            let place = || [("epoch", int(7)), ("id", int(8)), ("row", int(9)), ("frame", int(frame))];
            let [a, b, c, d] = place();
            told(&mut stream, at, host(1, "frame", [a, b, c, d, ("order", revision.clone()), ("previews", int(0)),
                ("state", hash(&format!("camera {frame}"))), ("actions", int(3))]));
            told(&mut stream, at + 8000, host(1, "delivery", place()));
        }
        at += 8000;
    }
    // The unit closes as before.
    at += 1000;
    let mut both = [Value::Null, Value::Null];
    for mut row in end {
        if is(&row, "exit") {
            set(&mut row, "at", int(at));
            stream.add(&row);
            both[0] = row;
        } else {
            both[1] = told(&mut stream, at, row);
        }
    }
    let mut ends = json::parse(&fs::read(&ends_path).unwrap()).unwrap();
    let Value::Array(launches) = change(&mut ends, "launches") else { panic!() };
    let launch = &mut launches[0];
    set(launch, "rows", int(stream.rows));
    set(launch, "last", text(&stream.last));
    let producer = |row: &Value| object([("rows", v(row, "seq").clone()), ("last", text(&sha256_hex(row.canonical().as_bytes())))]);
    set(launch, "producers", object([("driver", producer(&both[0])), ("host", producer(&both[1]))]));
    set(change(launch, "works"), "dispatch", int(work));
    let ends = ends.canonical() + "\n";
    fs::write(&ends_path, &ends).unwrap();
    fs::write(&p.handoff_file, handoff.canonical() + "\n").unwrap();
    let length = stream.size;
    let files = object([("stream", stream.seal()), ("choices", choices.seal()), ("ends", Value::Array(vec![int(ends.len()), text(&sha256_hex(ends.as_bytes()))]))]);
    log.extend(closing);
    set(log.iter_mut().rfind(|r| r.get("state") == Some(&text("kept"))).unwrap(), "files", files);
    // The driver begins another file of its log where one gets long.
    let (mut before, mut first) = (String::new(), 1);
    for (rows, k) in log.chunks(80_000).zip(1..) {
        let (lines, last) = log_lines(rows, first, before);
        fs::write(ev_dir.join(format!("log-{k}.jsonl")), lines).unwrap();
        (before, first) = (last, first + rows.len());
    }
    length
}

/// What is judged, without the facts, which count the inputs.
fn said(val: &Value) -> [Value; 6] {
    ["verdict", "general", "task_judge", "lines", "reasons", "missing"].map(|key| v(val, key).clone())
}
fn judged(p: &Played, name: &str) -> (i32, [Value; 6]) {
    let (code, val, _) = p.run_unit(name);
    (code, said(&val))
}

#[test]
fn a_long_unit_is_judged_as_the_short_one_that_it_began_as() {
    for (name, task, mode) in [("long-es", "ES", "es"), ("long-ej", "EJ", "quick"), ("long-m5", "M5", "m5_ok")] {
        let p = Played::new(name, &format!("run1/{task}/1"), task, mode);
        let short = judged(&p, "short.json");
        assert_eq!(short.1[1], text("Passed"), "{task} {short:?}");
        go_on(&p, 60, 40);
        assert_eq!(judged(&p, "long.json"), short, "{task}");
    }
}

/// 20,000 inputs are one each nine seconds for fifty hours, and the picture moves for nearly five of them. Run it by itself in a release
/// build: `cargo test --release -p c600-k2-judge --test unit -- --ignored --nocapture three_gigabytes`.
#[test]
#[ignore = "writes 3 GB and takes minutes"]
fn three_gigabytes_are_judged_in_bounded_memory() {
    let p = Played::new("three-gigabytes", "run1/ES/1", "ES", "es");
    let short = judged(&p, "short.json");
    let begun = Instant::now();
    let length = go_on(&p, 20_000, 285);
    println!("{length} bytes of rows written in {:.0} s", begun.elapsed().as_secs_f64());
    assert!(length > 3_000_000_000);
    let out = p.root.join("long.json");
    let begun = Instant::now();
    let mut judge = Command::new(env!("CARGO_BIN_EXE_c600-k2-judge")).arg("unit").arg(&p.unit_dir).arg("--start").arg(&p.start_file)
        .arg("--handoff").arg(&p.handoff_file).arg("--world").arg(&p.world_dir).arg("--record").arg(&p.record_dir).arg("--out").arg(&out).spawn().unwrap();
    // The system keeps the peak of a program while it runs. Only Linux tells it in a file.
    let status = PathBuf::from(format!("/proc/{}/status", judge.id()));
    let mut peak = 0u64;
    let code = loop {
        let told = fs::read_to_string(&status).unwrap_or_default();
        let kib = told.lines().find_map(|line| line.strip_prefix("VmHWM:")?.trim().strip_suffix(" kB")?.parse().ok());
        peak = peak.max(kib.unwrap_or(0) << 10);
        if let Some(status) = judge.try_wait().unwrap() { break status.code().unwrap() }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    println!("judged in {:.0} s, at most {} MiB of memory", begun.elapsed().as_secs_f64(), peak >> 20);
    let val = json::parse(&fs::read(&out).unwrap()).unwrap();
    assert_eq!((code, said(&val)), short);
    assert!((1..1 << 30).contains(&peak) || !cfg!(target_os = "linux"), "{peak} bytes of memory");
}
