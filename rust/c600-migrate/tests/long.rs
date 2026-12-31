//! How long an import's conversion and check take for a long solve. It runs by hand, in release, on a solve that the retained
//! 0.4 `Session` makes first (Python with NumPy, in `rust/c600-migrate`):
//!
//! `python fixtures/legacy/long_solve.py <new folder> 3000`
//! `C600_LONG_SOLVE=<new folder>/session.sqlite3 cargo test --release --test long -- --ignored --nocapture`
//!
//! The times are of one machine, and no measurement of the product on Windows.

#[allow(dead_code)]
mod common;

use std::time::Instant;
use std::{env, fs};

use c600_digest::sha256_hex;
use c600_migrate::convert::convert;
use c600_migrate::package::{self, Options, Producer};

use common::{get, model, text};

#[test]
#[ignore = "a measurement of about a minute, in release"]
fn a_solve_of_three_thousand_commits() {
    let database = env::var_os("C600_LONG_SOLVE").expect("C600_LONG_SOLVE names the database of the long solve");
    let database = fs::read(database).unwrap();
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
