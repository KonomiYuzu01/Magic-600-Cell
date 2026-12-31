#[path = "../../tests/common/mod.rs"]
mod common;
#[path = "stage3/bench.rs"]
mod bench;
#[path = "stage3/checks.rs"]
mod checks;
#[path = "stage3/effects.rs"]
mod effects;
#[path = "stage3/judge.rs"]
mod judge;
#[path = "stage3/planted.rs"]
mod planted;
#[path = "stage3/play.rs"]
mod play;
#[path = "stage3/reads.rs"]
mod reads;
#[path = "stage3/research.rs"]
mod research;
#[path = "stage3/round.rs"]
mod round;
#[path = "stage3/samples.rs"]
mod samples;
#[path = "stage3/stand.rs"]
mod stand;
#[path = "stage3/worker.rs"]
mod worker;

use round::{Asked, Round, JOB};

/// One part of the round, in a process that the test below starts. Run by itself it does nothing.
#[test]
fn worker() {
    if let Some(job) = std::env::var_os(JOB) {
        worker::Worker::run(job.as_ref());
    }
}

#[test]
fn the_catalogue_plays_as_it_is_stated() {
    if std::env::var_os(JOB).is_some() {
        return;
    }
    let wrong = Round::new(Asked::read()).run();
    assert!(wrong.is_empty(), "{} entries are not as stated:\n{}", wrong.len(), wrong.join("\n"));
}
