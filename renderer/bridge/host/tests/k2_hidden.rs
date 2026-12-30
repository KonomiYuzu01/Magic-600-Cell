//! A fresh, replayed solve. Never forward a state builder's stdout or stderr.
use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};
use std::{fs, path::Path, process::Command};

const ENTRY: &str = r#"edition "6cs-1"; module checker requires [];
export command check(page: Nat) -> record { cases: Nat, covered: Bool, done: Bool, holds: Bool } effects [snapshot] {
    let t = read_snapshot<record { complete: Bool, rows: List<record { N_c: List<Nat>, cap: Nat, status: Text }> }>("rim_summary");
    return record { cases = 1, covered = t.complete, done = exact_eq(page, 1), holds = exact_eq(length(t.rows), 600) };
}"#;

#[test]
fn sealed_pages_and_refusals() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").canonicalize().unwrap();
    let temp = std::env::temp_dir().join(format!("k2-hidden-test-{}", std::process::id()));
    fs::create_dir(&temp).unwrap();
    let build = temp.join("built");
    let command = |sub: &[&str]| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_c600-k2-fixtures"));
        cmd.args(sub).arg("--assets").arg(root.join("assets")).arg("--menu").arg(root.join("research/jumbling/fixtures/wj-I_a.json"));
        cmd
    };
    let made = command(&[]).arg("--out").arg(&build).args(["--task", "EJ4-h1", "--task", "M8"]).output().unwrap();
    assert!(made.status.success(), "could not build a height-four solve");
    let run = |task: &str, source: &str, expected: &str| {
        let folder = build.join(task).join("session");
        let old = fs::read(folder.join("journal")).unwrap();
        let file = temp.join("checker.6cs");
        fs::write(&file, source).unwrap();
        let out = temp.join("result.json");
        let got = command(&["hidden"])
            .arg("--session")
            .arg(&folder)
            .arg("--checker")
            .arg(file)
            .arg("--seal")
            .arg(sha256_hex(expected.as_bytes()))
            .arg("--closed")
            .arg(sha256_hex(b"close"))
            .arg("--out")
            .arg(&out)
            .output()
            .unwrap();
        assert!(got.stdout.is_empty());
        assert!(!String::from_utf8_lossy(&got.stderr).contains("EJ4-h1"));
        assert!(fs::read(folder.join("journal")).unwrap() == old);
        if got.status.success() {
            let data = fs::read(&out).unwrap();
            let result = json::parse(&data).unwrap();
            assert_eq!(data, (result.canonical() + "\n").as_bytes());
            fs::remove_file(out).unwrap();
            Ok(result)
        } else {
            assert!(!out.exists());
            Err(String::from_utf8_lossy(&got.stderr).into_owned())
        }
    };
    let began = std::time::Instant::now();
    let result = run("EJ4-h1", ENTRY, ENTRY).unwrap_or_else(|_| panic!("headless checker failed"));
    eprintln!("whole call ms {}", began.elapsed().as_millis());
    assert_eq!(result.get("closed"), Some(&Value::String(sha256_hex(b"close"))));
    assert_eq!(result.get("checker"), Some(&Value::String(sha256_hex(ENTRY.as_bytes()))));
    assert_eq!(result.get("cases"), Some(&Value::Int(2)));
    for key in ["covered", "holds", "done"] {
        assert_eq!(result.get(key), Some(&Value::Bool(true)));
    }
    assert_eq!(result.get("height"), Some(&Value::Int(4)));
    assert!(result.get("heights").unwrap().get("4").unwrap().as_i64().unwrap() > 0);
    eprintln!("height-four checker ms {}", result.get("elapsed_ms").unwrap().canonical());
    assert!(run("EJ4-h1", &ENTRY.replace("600)", "601)"), ENTRY).unwrap_err().contains("seal differs"));
    let constant = ENTRY
        .replace("t.complete", "true")
        .lines()
        .filter(|l| !l.contains("let t ="))
        .collect::<Vec<_>>()
        .join("\n")
        .replace("exact_eq(length(t.rows), 600)", "true");
    for (wrong, reason) in [
        (constant.replace("exact_eq(page, 1)", "false"), "did not finish"),
        (constant, "no state read"),
        (ENTRY.replace("cases = 1", "cases = index(list<Nat>(), 0)"), "run failed"),
        (ENTRY.replace("cases = 1", "cases = 1, height = 4").replace("cases: Nat", "cases: Nat, height: Nat"), "wrong entry"),
        (ENTRY.replace("requires []", "requires [file]"), "checker refused"),
    ] {
        assert!(run("M8", &wrong, &wrong).is_err_and(|e| e.contains(reason)), "expected {reason}");
    }
    fs::remove_dir_all(temp).unwrap();
}
