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
    let output = driver(&[copy.root.to_str().unwrap(), twin, &c600_kernel::build(), programs]);
    let info = output.as_array().unwrap();
    let dir = &copy.root;
    copy.folder = copy.root.join("world/M1/session");
    let ends = copy.root.join("ends-1.json");
    let mut folders = vec![copy.folder.clone()];
    if twin == "second" { folders.push(copy.root.join("world/M4/session")); }
    evidence(&dir.join("stream.jsonl"), &ends, &folders).unwrap();
    let sealed = json::parse(&fs::read(ends).unwrap()).unwrap();
    let report = copy.judge(&v(&sealed, "solves").as_array().unwrap()[0], 0);
    let bodies = |file| -> Vec<Value> {
        fs::read_to_string(dir.join(file)).unwrap().lines().skip(1)
            .map(|line| v(&json::parse(line.as_bytes()).unwrap(), "body").clone()).collect()
    };
    let rows = bodies("stream.jsonl");
    let choices = bodies("choices.jsonl");
    let initial = &info[0];
    assert_eq!(v(actions(&report)[0], "before"), initial);
    let num = |r: &Value| r.as_i64().unwrap() as u64;
    let deliveries: Vec<_> = rows.iter().filter(|r| is(r, "delivery")).collect();
    let mut pictures = Vec::new();
    for (i, picture) in info[1].as_array().unwrap().iter().enumerate() {
        let pair = picture.as_array().unwrap();
        let index = num(&pair[0]);
        let ack = deliveries[index as usize - 1];
        let key = ["epoch","id","row","frame"].map(|k| num(v(ack, k)));
        pictures.push((i as u64 + 1, text(&sha256_hex(index.to_string().as_bytes())), key, num(&pair[1])));
    }
    let first = rows.iter().find(|r| is(r,"handed")).unwrap();
    assert_eq!(num(v(first, "order")), 0);
    if twin == "draft" {
        assert_eq!(v(actions(&report).last().unwrap(), "row"), &text("operation.phase.append_twist"));
    }
    if twin == "unknown" {
        assert!(choices.iter().any(|r| r.get("outcome") == Some(&text("unknown"))));
    }
    if twin == "retry" {
        let assignments: Vec<_> = rows.iter().filter(|r| is(r,"handed") && num(v(r,"order")) == 2).collect();
        assert_eq!(assignments.len(), 2);
    }
    assert_eq!(judge(&report, &rows, &choices, &pictures, Ok(initial), true), expected, "{twin}");
}

#[test] fn joint_m1() { play("plain", Passed); }
#[test] fn lost_press() { play("zero", Unprovable); }
#[test] fn early_trip() { play("early", Passed); }
#[test] fn draft_during_trip() { play("draft", Passed); }
#[test] fn pending_redo() { play("pending", Unprovable); }
#[test] fn another_opening() { play("second", Passed); }
#[test] fn retry_handed() { play("retry", Passed); }
#[test] fn resize_only() { play("resize", Unprovable); }
#[test] fn away_again() { play("away", Failed); }
#[test] fn unknown_camera_press() { play("unknown", Unprovable); }
