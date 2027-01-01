//! The start of a level: `learn/practice/<name>/fixture.json` ([`FORMAT`]) beside a session whose start is the level's
//! state. No turn stands in either. The state came from stored turns, and `c600-k2-lessons` alone has them; so neither the
//! file, nor the history of the copy, nor its Library tells them.
//!
//! [`read`] opens a start for a practice copy, and refuses everything that is not exactly the start of one of this
//! program's levels: another format, another model (`KN1:input.identity_mismatch`), a state with another digest than the
//! level's ([`super::table`]), and a session in which anything was done, locked or kept.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::sync::Arc;

use c600_command::store::{identity_from_json, identity_json};
use c600_command::{CommandLayer, Profile, Secret, Table};
use c600_kernel::json::{self, Value};
use c600_kernel::{Kernel, ProtectedSet, Snapshot};
use c600_session::command_store::SessionDisk;
use c600_session::{admission, Fresh, JournalStore};

use super::table::{lessons, Lesson};
use crate::fixture::{RECORD, SESSION};

pub const FORMAT: &str = "magic600-lesson-start/1";
/// More than any record of a start.
const MAX_RECORD: u64 = 4096;

/// A start that holds: its level, and the state that the copy begins at.
pub struct Start {
    pub lesson: &'static Lesson,
    pub state: Snapshot,
}

/// Whether the record at `path` is a start's. What does not read or is no JSON is none: the reader of the other fixtures
/// says what is wrong with it.
pub fn is(path: &Path) -> bool {
    record(path).is_ok_and(|record| record.get("format").and_then(Value::as_str) == Some(FORMAT))
}

fn record(path: &Path) -> Result<Value, String> {
    let failed = |e: std::io::Error| format!("the start of the level does not read: {}", e.kind());
    if fs::metadata(path).map_err(failed)?.len() > MAX_RECORD {
        return Err("the start of the level has no record of its form".to_owned());
    }
    json::parse(&fs::read(path).map_err(failed)?)
        .map_err(|_| "the start of the level has no record of its form".to_owned())
}

fn fields(lesson: &Lesson, kernel: &Kernel, digest: &str) -> Value {
    let text = |text: &str| Value::String(text.to_owned());
    json::object([
        ("format", text(FORMAT)),
        ("level", text(&lesson.level)),
        ("name", text(&lesson.start)),
        ("session", text(SESSION)),
        ("model", identity_json(&kernel.identity())),
        ("digest", text(digest)),
    ])
}

/// Opens the start whose record is at `path`. It writes nothing there.
pub fn read(kernel: &Kernel, path: &Path) -> Result<Start, String> {
    let record = record(path)?;
    let level = record.get("level").and_then(Value::as_str).unwrap_or_default();
    let lesson = lessons().level(level).ok_or("the start belongs to no level of this program")?;
    let of_model = |identity: &c600_kernel::IdentityBlock| {
        kernel.check_identity(identity).map_err(|refusal| format!("{}: {}", refusal.code, refusal.message))
    };
    let model = record.get("model").and_then(identity_from_json).ok_or("the start does not name its model")?;
    of_model(&model)?;
    // So the record has these fields and no others.
    if record != fields(lesson, kernel, &lesson.digest) {
        return Err(format!("this is not the start of {level} in this program"));
    }
    let folder = path.parent().ok_or("the start has no folder")?.join(SESSION);
    let disk = SessionDisk::read_only(&folder).map_err(|e| format!("{}: {}", e.code, e.detail))?;
    let held = disk.read_once(false).map_err(|e| format!("{}: {}", e.code, e.detail))?;
    if let Some(e) = held.damaged() {
        return Err(format!("{}: {}", e.code, e.detail));
    }
    let genesis = held.genesis();
    of_model(&genesis.identity)?;
    if genesis.profile != Profile::Solving || !genesis.orbits.is_empty() || !held.transactions().is_empty() {
        return Err(format!("the start of {level} holds more than its state"));
    }
    let state = kernel.state_from_labels(genesis.labels.clone()).ok_or("the start holds no state of the puzzle")?;
    if state.digest() != lesson.digest || genesis.digest != lesson.digest {
        return Err(format!("this is not the start state of {level} in this program"));
    }
    Ok(Start { lesson, state })
}

/// Makes the start of `lesson` in the new folder `out`, at `state`. For `c600-k2-lessons`, and for the tests of what a
/// start of another state or model does: [`read`] alone says whether it holds.
pub fn write(kernel: &Arc<Kernel>, lesson: &Lesson, state: &Snapshot, out: &Path) -> Result<(), String> {
    match fs::create_dir(out) {
        Err(e) if e.kind() == ErrorKind::AlreadyExists => return Err("a start is never replaced".to_owned()),
        made => made.map_err(|e| format!("the folder of the start: {e}"))?,
    }
    let fresh = Fresh::start(&out.join(SESSION), admission::SOLVE).map_err(|e| format!("the session: {e}"))?;
    let store = JournalStore::fresh(&fresh).map_err(|e| format!("{}: {}", e.code, e.detail))?;
    // Nothing is pressed in it, so no token is ever made with its secret.
    let secret = Secret::fixed([0; 32]);
    let none = ProtectedSet::none();
    let layer = CommandLayer::new(kernel.clone(), Table::h08(), secret, store, &lesson.start, state.clone(), none);
    if let Some(e) = layer.recovery() {
        return Err(format!("{}: {}", e.code, e.detail));
    }
    drop(layer);
    fresh.publish(|| Ok(())).map_err(|e| format!("the session: {e}"))?;
    let record = fields(lesson, kernel, state.digest()).canonical() + "\n";
    fs::write(out.join(RECORD), record).map_err(|e| format!("the record: {e}"))
}
