//! The start of a level: `learn/practice/<name>/fixture.json` ([`FORMAT`]) beside a session whose start is the level's
//! state. No turn stands in either. The state came from stored turns, and `c600-k2-lessons` alone has them; so neither the
//! file, nor the history of the copy, nor its Library tells them.
//!
//! The jumbled puzzle is another thing. Jumble goes on at the solved state alone, and the rules of its states ask how each
//! was reached, so no session can begin at a jumbled one. Its start holds Jumble on and one word, as a solve that the
//! program jumbled does, and the copy makes that word again ([`Begin::Word`]). The word stands in the journal of the start
//! and of the copy, as every scramble does, and in no reading: the history says how many turns it has, the copy's own
//! files beside the journal do not say that there is one, and no undo goes back over it. Several levels may begin at one
//! such start, whose record names the first of them.
//!
//! [`read`] opens a start for a practice copy, and refuses everything that is not exactly the start of one of this
//! program's levels: another format, another model (`KN1:input.identity_mismatch`), a state with another digest than the
//! level's ([`super::table`]), and a session in which anything else was done, locked or kept.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::sync::Arc;

use c600_command::store::{identity_from_json, identity_json};
use c600_command::{CommandLayer, Profile, Secret, Shell, Table, Transaction};
use c600_jumble::twist::Menu;
use c600_jumble::Context as Exact;
use c600_kernel::json::{self, Value};
use c600_kernel::request::MenuPin;
use c600_kernel::{IdentityBlock, Kernel, ProtectedSet, Snapshot};
use c600_session::command_store::{Reading, SessionDisk};
use c600_session::{admission, Fresh, JournalStore};

use super::table::{lessons, Lesson};
use crate::evidence::Held;
use crate::fixture::{Fixture, RECORD, SESSION};
use crate::lifecycle::commit_word;
use crate::turns::{menu_letter, Puzzle};

pub const FORMAT: &str = "magic600-lesson-start/1";
/// More than any record of a start.
const MAX_RECORD: u64 = 4096;

/// A start that holds: its level, the first one when several begin there, and where the copy begins.
pub struct Start {
    pub lesson: &'static Lesson,
    pub begin: Begin,
}

pub enum Begin {
    /// 600-cell-Full: at this state.
    State(Snapshot),
    /// The jumbled puzzle: behind Jumble on and this one word.
    Word(Fixture),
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

/// The record of the start of `lesson` in the program whose puzzles have these identities.
fn fields(lesson: &Lesson, model: &IdentityBlock, digest: &str) -> Value {
    let text = |text: &str| Value::String(text.to_owned());
    json::object([
        ("format", text(FORMAT)),
        ("level", text(&lesson.level)),
        ("name", text(&lesson.start)),
        ("session", text(SESSION)),
        ("model", identity_json(model)),
        ("digest", text(digest)),
    ])
}

fn mismatch(refusal: c600_kernel::Refusal) -> String {
    format!("{}: {}", refusal.code, refusal.message)
}

fn stored(error: c600_command::Error) -> String {
    format!("{}: {}", error.code, error.detail)
}

/// Opens the start whose record is at `path`, in a program with this model and this menu of turns. It writes nothing there.
pub fn read(kernel: &Kernel, exact: &Exact, menu: &Menu, path: &Path) -> Result<Start, String> {
    let record = record(path)?;
    let level = record.get("level").and_then(Value::as_str).unwrap_or_default();
    let lesson = lessons().level(level).ok_or("the start belongs to no level of this program")?;
    let jumbled = lesson.puzzle == Puzzle::JumbleOn;
    let model = record.get("model").and_then(identity_from_json).ok_or("the start does not name its model")?;
    let own = if jumbled { exact.identity(Some(menu)) } else { kernel.identity() };
    if jumbled { exact.check_identity(Some(menu), &model) } else { kernel.check_identity(&model) }.map_err(mismatch)?;
    // So the record has these fields and no others.
    if record != fields(lesson, &own, &lesson.digest) {
        return Err(format!("this is not the start of {level} in this program"));
    }
    let folder = path.parent().ok_or("the start has no folder")?.join(SESSION);
    let held = SessionDisk::read_only(&folder).and_then(|disk| disk.read_once(false)).map_err(stored)?;
    if let Some(error) = held.damaged() {
        return Err(stored(error.clone()));
    }
    let genesis = held.genesis();
    kernel.check_identity(&genesis.identity).map_err(mismatch)?;
    let more = || format!("the start of {level} holds more than its state");
    if genesis.profile != Profile::Solving || !genesis.orbits.is_empty() {
        return Err(more());
    }
    let other = || format!("this is not the start state of {level} in this program");
    let begin = if jumbled {
        let word = word(&held).ok_or_else(more)?;
        if genesis.digest != kernel.solved().digest() || word.post != lesson.digest {
            return Err(other());
        }
        Begin::Word(again(word, &lesson.digest).ok_or("the word of the start does not read")?)
    } else {
        if !held.transactions().is_empty() {
            return Err(more());
        }
        let state = kernel.state_from_labels(genesis.labels.clone()).ok_or("the start holds no state of the puzzle")?;
        if state.digest() != lesson.digest || genesis.digest != lesson.digest {
            return Err(other());
        }
        Begin::State(state)
    };
    Ok(Start { lesson, begin })
}

/// The one word of a jumbled start, which has Jumble on before it and nothing else.
fn word(held: &Reading) -> Option<&Transaction> {
    let actions = held.transactions();
    let (on, word) = (actions.get(0)?, actions.get(1).filter(|_| actions.len() == 2)?);
    let bare = |action: &Transaction| {
        action.orbits.is_empty() && action.record.is_none() && action.records.is_empty() && action.policy.is_none()
    };
    ((&*on.row, &*word.row) == ("jumble.on", "jumble.word.commit") && bare(on) && bare(word)).then_some(word)
}

/// The commit of `word` as a practice copy makes it, from the exact turns that the journal has. It comes to `digest` or is
/// refused.
fn again(word: &Transaction, digest: &str) -> Option<Fixture> {
    let letter = |turn: &Value| {
        let Value::Object(mut binding) = turn.get("binding")?.clone() else { return None };
        let cap = binding.remove("cap")?;
        Some(json::object([("cap", cap), ("letter", Value::Object(binding))]))
    };
    let letters = word.rotations.iter().map(letter).collect::<Option<Vec<_>>>()?;
    let committed = vec![commit(letters, digest)];
    let revision = Puzzle::JumbleOn.opened_at() + 1;
    Some(Fixture { puzzle: Puzzle::JumbleOn, committed, digest: digest.to_owned(), revision })
}

/// The arguments of the word's commit, but for its preview. The revision is that of the moment.
fn commit(letters: Vec<Value>, digest: &str) -> Value {
    json::object([
        ("letters", Value::Array(letters)),
        ("orbits", Value::Array(vec![])),
        ("post", Value::String(digest.to_owned())),
        ("revision", Value::Null),
    ])
}

/// A new start in the folder `out`, which is never there yet: a session at `state`, in which `fill` does what belongs to
/// it, and the record of `lesson` in the puzzle `model` at `digest`.
fn make(
    kernel: &Arc<Kernel>,
    lesson: &Lesson,
    (model, state, digest): (&IdentityBlock, &Snapshot, &str),
    out: &Path,
    fill: impl FnOnce(Secret, &mut CommandLayer<JournalStore>) -> Result<(), String>,
) -> Result<(), String> {
    match fs::create_dir(out) {
        Err(e) if e.kind() == ErrorKind::AlreadyExists => return Err("a start is never replaced".to_owned()),
        made => made.map_err(|e| format!("the folder of the start: {e}"))?,
    }
    let fresh = Fresh::start(&out.join(SESSION), admission::SOLVE).map_err(|e| format!("the session: {e}"))?;
    let store = JournalStore::fresh(&fresh).map_err(stored)?;
    // Nobody opens this session to work in it, so its secret keeps nothing.
    let secret = Secret::fixed([0; 32]);
    let none = ProtectedSet::none();
    let mut layer =
        CommandLayer::new(kernel.clone(), Table::h08(), secret.clone(), store, &lesson.start, state.clone(), none);
    if let Some(error) = layer.recovery() {
        return Err(stored(error.clone()));
    }
    fill(secret, &mut layer)?;
    drop(layer);
    fresh.publish(|| Ok(())).map_err(|e| format!("the session: {e}"))?;
    fs::write(out.join(RECORD), fields(lesson, model, digest).canonical() + "\n")
        .map_err(|e| format!("the record: {e}"))
}

/// Makes the start of `lesson` in the new folder `out`, at `state`. For `c600-k2-lessons`, and for the tests of what a
/// start of another state or model does: [`read`] alone says whether it holds.
pub fn write(kernel: &Arc<Kernel>, lesson: &Lesson, state: &Snapshot, out: &Path) -> Result<(), String> {
    make(kernel, lesson, (&kernel.identity(), state, state.digest()), out, |_, _| Ok(()))
}

/// [`write`] for a level of the jumbled puzzle: the start behind `word`, whose turns are items of `menu` at a cap, which
/// leads to the state `digest`.
pub fn write_word(
    kernel: &Arc<Kernel>,
    (exact, menu): (&Arc<Exact>, Menu),
    lesson: &Lesson,
    (word, digest): (&[(u32, u64)], &str),
    out: &Path,
) -> Result<(), String> {
    let model = exact.identity(Some(&menu));
    let pin = MenuPin { set: menu.identity.clone(), order: menu.order.clone() };
    let letter = |&(cap, item): &(u32, u64)| {
        json::object([("cap", Value::Int(i64::from(cap))), ("letter", menu_letter(&pin, item))])
    };
    let committed = commit(word.iter().map(letter).collect(), digest);
    make(kernel, lesson, (&model, &kernel.solved(), digest), out, |secret, layer| {
        layer.pin_menu(exact.clone(), menu).map_err(stored)?;
        let (held, mut shell) = (Held::default(), Shell::new(secret, "lesson"));
        let revision = json::object([("revision", layer.revision().to_json())]);
        held.invoke(&mut shell, layer, "jumble.on", revision).map_err(stored)?;
        commit_word(&held, &mut shell, layer, committed).map(drop).map_err(|(_, why)| why)
    })
}
