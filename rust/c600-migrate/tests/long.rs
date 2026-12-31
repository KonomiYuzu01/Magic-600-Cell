//! How long an import's conversion and check take for a long solve. It runs by hand, in release:
//!
//! `cargo test --release -p c600-migrate --test long -- --ignored --nocapture`
//!
//! The solve is made by the retained 0.4 `Session` (`fixtures/legacy/long_solve.py`, Python with NumPy), or is the database
//! that `C600_LONG_SOLVE` names. The times are of one machine, and no measurement of the product on Windows.

#[allow(dead_code)]
mod common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;
use std::{env, fs};

use c600_digest::sha256_hex;
use c600_migrate::convert::convert;
use c600_migrate::package::{self, Options, Producer};

use common::{get, model, text};

#[test]
#[ignore = "a measurement of about a minute, in release"]
fn a_solve_of_three_thousand_commits() {
    let made = env::temp_dir().join(format!("c600-long-solve-{}", std::process::id()));
    let database = env::var_os("C600_LONG_SOLVE").map(PathBuf::from).unwrap_or_else(|| {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/legacy/long_solve.py");
        let ended = Command::new("python").arg("-B").arg(script).arg(&made).arg("3000").status().unwrap();
        assert!(ended.success());
        made.join("session.sqlite3")
    });
    let database = fs::read(database).unwrap();
    if made.exists() {
        fs::remove_dir_all(&made).unwrap();
    }
    model();
    let source = sha256_hex(b"the long solve");
    let producer = Producer { name: "the long solve", version: "1", source_sha256: &source };
    let options = Options { raw_copy: true, include_logs: false };

    let start = Instant::now();
    let converted =
        convert(&database, None, Some(&database), &[], options, producer, "2026-12-31T00:00:00Z", model()).unwrap();
    let conversion = start.elapsed();
    let start = Instant::now();
    let archive = converted.with_content(package::write).unwrap();
    let writing = start.elapsed();
    let start = Instant::now();
    let read = package::read(&archive, model()).unwrap();
    let checking = start.elapsed();
    assert_eq!(text(&read.manifest, "head_state_hash"), read.checkpoints[0].state_sha256);
    assert!(converted.outcomes.iter().all(|outcome| outcome.item != "checkpoints" || outcome.status == "converted"));
    println!(
        "{} commits, {} checkpoints, head {}, {} letters: convert {conversion:.1?}, write {writing:.1?}, check \
         {checking:.1?}; {} bytes {}",
        converted.head_events,
        read.checkpoints.len(),
        get(&read.manifest, "head_event_id").as_text().unwrap(),
        read.replayed_letters,
        archive.len(),
        sha256_hex(&archive)
    );
}
