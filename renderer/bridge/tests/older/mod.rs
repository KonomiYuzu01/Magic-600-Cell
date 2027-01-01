//! Makes a recording of the form that the builds before OV-6 made, for the tests of what the host still does with one. What
//! `recording.start` and `recording.stop` mark now is a stretch of the history, which has commits alone and no module's
//! version.

#![allow(dead_code)]

use std::fs;
use std::path::Path;

use c600_command::{Fate, RecordedStep, Recorder, Recording};
use c600_kernel::json::{self, Value};
use c600_session::{disk::FsDisk, journal, JournalStore};

/// A step that completed: the row, its arguments and the active version of the module that served it. A playback takes it
/// without a press.
pub fn step(row: &str, arguments: Value, module: Option<&str>) -> RecordedStep {
    let status = json::object([("name", Value::String("completed".to_owned()))]);
    RecordedStep {
        row: row.to_owned(),
        arguments,
        word: None,
        depends: Vec::new(),
        module: module.map(str::to_owned),
        action: None,
        command: String::new(),
        request: String::new(),
        outcome: Some(json::object([("status", status)])),
    }
}

/// Keeps the recording `name` of `steps` in the journal of the solve in `folder`, which no program has open.
pub fn keep(folder: &Path, name: &str, steps: Vec<RecordedStep>) -> Recording {
    let disk = FsDisk::new(folder).expect("the folder");
    let mut recorder = JournalStore::open(Box::new(disk)).expect("the journal opens").recorder();
    record(folder, &mut recorder, name, steps)
}

/// Keeps the recording `name` of `steps`, of the solve in `folder`, in `recorder`.
pub fn record(folder: &Path, recorder: &mut dyn Recorder, name: &str, steps: Vec<RecordedStep>) -> Recording {
    let frames = journal::scan(&fs::read(folder.join("journal")).expect("the journal")).payloads;
    let first = json::parse(&frames[0]).expect("the frame of the session");
    let told = |field: &str| first.get(field).expect("a field of the session").clone();
    let recording = Recording {
        name: name.to_owned(),
        session: told("session").as_str().expect("a name").to_owned(),
        identity: told("identity"),
        started: Value::Null,
        steps: steps
            .into_iter()
            .zip(0..)
            .map(|(step, n)| RecordedStep { command: format!("old/{n}"), ..step })
            .collect(),
    };
    assert_eq!(recorder.save_recording(&recording), Fate::Durable);
    recording
}
