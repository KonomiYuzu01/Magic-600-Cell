//! The second mark of a level and the shares (the owner's point 2 of W9): whether the solver used the level's skill in a
//! solve of their own, and how often they do what it is about. Both are read from what they did, on this computer alone.
//!
//! **What counts** is an action of the solver's in an open solve of their own, made since this program opened it. So
//! nothing counts of a practice copy, of a measured run, of what the solve held when it was opened, which another person or
//! another computer may have done, of a played recording, and of a solve that began with an imported log. What was done
//! before the program was killed is read when that solve is opened again ([`c600_overlay::uses`]).
//!
//! Nothing here refuses, slows or changes a command, and nothing of it goes into the solve. A mark and a share say what was
//! done. They never say how good it was, or what to do next.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use c600_command::kept::{Kept, Lock};
use c600_command::macros::MACRO_PREFIX;
use c600_command::{
    is_played, Alphabet, CommandLayer, Error, Macro, MomentKind, Origin, RecordValue, TransactionKind,
    JUMBLE_TWIST_ROW, MACRO_SAVE_ROW, TWIST_ROW,
};
use c600_kernel::json::{self, Value};
use c600_overlay::uses::{Held, Opening, Share};
use c600_session::JournalStore;

use super::deeds::{self, standing, COMMITS, LOCK_PREFIX};
use crate::ShellHost;

type Layer = CommandLayer<JournalStore>;

/// The commit of a preview that the solver looked at.
const EXECUTE: &str = "operation.execute";
/// The times of the actions are kept in whole seconds.
const AT_ONCE: Duration = Duration::from_secs(2);

/// The levels that have the second mark, for the first time that
/// - LV7: a macro of their own that turns something is saved;
/// - LV8: the Target's piece comes home by a commit with a macro of their own in Core, and what was home in its orbit stays;
/// - LV10: a block is joined, LV14: an orbit is finished, LV15: a mixed puzzle is solved, as the solve's own moments say;
/// - LJ5: Jumble is switched off behind turns that changed the puzzle.
pub const MARKED: [&str; 6] = ["LV7", "LV8", "LV10", "LV14", "LV15", "LJ5"];

/// The levels that have a share of everything that was read:
/// - LV2: of the single turns, those that were undone within two seconds;
/// - LV4: of the commits of the draft, those under a lock on a finished orbit;
/// - LV6: of the commits of the draft, those whose preview was looked at first.
pub const COUNTED: [&str; 3] = ["LV2", "LV4", "LV6"];

/// What actions say.
#[derive(Debug, Default)]
struct Found {
    used: BTreeSet<String>,
    shares: BTreeMap<String, Share>,
}

/// The second mark of `level` as the window gets it; null where there is none.
pub(super) fn mark(held: &Held, level: &str) -> Value {
    if MARKED.contains(&level) {
        Value::Bool(held.used.contains(level))
    } else {
        Value::Null
    }
}

/// The share of `level` as the window gets it; null where there is none. LV13's is a number of the solve that is open now.
pub(super) fn share(held: &Held, turned: Option<usize>, level: &str) -> Value {
    let int = |number: u64| Value::Int(i64::try_from(number).unwrap_or(i64::MAX));
    match level {
        "LV13" => turned.map_or(Value::Null, |count| json::object([("count", int(count as u64))])),
        level if COUNTED.contains(&level) => {
            let (times, of) = held.shares.get(level).copied().unwrap_or_default();
            json::object([("times", int(times)), ("of", int(of))])
        }
        _ => Value::Null,
    }
}

/// How many pieces of the open solve of the solver's own stand at home but turned, in the orbits whose pieces all stand at
/// home; `None` without such a solve and while its facts are not known.
pub(super) fn turned_in_place(shell: &mut ShellHost) -> Option<usize> {
    let facts = own(shell)?.completion().facts?;
    let orbits = facts.orbits.iter().filter(|orbit| orbit.position_wrong == 0 && orbit.off_lattice == 0);
    Some(orbits.map(|orbit| orbit.turned_in_place).sum())
}

/// The open solve, if it is the solver's own.
fn own(shell: &mut ShellHost) -> Option<&mut Layer> {
    if !shell.lifecycle.of_the_solver() {
        return None;
    }
    shell.turns.as_mut()?.layer().ok()
}

/// A solve was opened. What a killed program left unread of it is read now, and everything else in it is none of this.
pub(crate) fn opens(shell: &mut ShellHost) {
    let Some(layer) = own(shell) else { return };
    let (session, epoch, head) = (layer.revision().session.clone(), layer.revision().epoch, newest(layer));
    let left = shell.uses.left(&session);
    for before in &left {
        let known = shell.uses.held().used;
        let Some(layer) = own(shell) else { return };
        let found = read(layer, before.epoch, before.read, &known);
        shell.uses.count(found.used, found.shares);
    }
    shell.uses.begin(Opening { session, epoch, read: head }, left);
}

/// Reads what was done since the last look.
pub(crate) fn follow(shell: &mut ShellHost) {
    let Some((epoch, after)) = shell.uses.open().map(|open| (open.epoch, open.read)) else { return };
    let Some(head) = own(shell).map(|layer| newest(layer)).filter(|head| *head > after) else { return };
    let known = shell.uses.known();
    let Some(layer) = own(shell) else { return };
    let found = read(layer, epoch, after, &known);
    shell.uses.read(head, found.used, found.shares);
}

/// The open solve is about to be closed.
pub(crate) fn closes(shell: &mut ShellHost) {
    follow(shell);
    shell.uses.end();
}

fn newest(layer: &Layer) -> u64 {
    layer.store().history_reader().read_transactions(|all| all.last().map_or(0, |t| t.order)).unwrap_or(0)
}

/// An action that counts.
struct Act {
    order: u64,
    kind: TransactionKind,
    row: String,
    target: Option<u64>,
    post: String,
    orbits: Vec<usize>,
    /// The macro that it saved.
    saved: Option<RecordValue>,
}

/// The actions of the opening `epoch` behind the action `after` that count.
fn acts(layer: &Layer, epoch: u64, after: u64) -> Result<Vec<Act>, Error> {
    let mut acts: Vec<Act> = layer.store().history_reader().read_transactions(|all| {
        // The newest first, so that a long journal is not read from its beginning.
        let new = all.iter().rev().take_while(|t| t.order > after);
        let new = new.filter(|t| t.revision.epoch == epoch && !is_played(&t.command));
        new.map(|t| Act {
            order: t.order,
            kind: t.kind,
            row: t.row.clone(),
            target: t.target,
            post: t.post.clone(),
            orbits: t.orbits.clone(),
            saved: t
                .record
                .iter()
                .chain(&t.records)
                .find(|w| w.name.starts_with(MACRO_PREFIX))
                .and_then(|w| w.value.clone()),
        })
        .collect()
    })?;
    acts.retain(|act| !layer.of_an_import(act.order));
    acts.reverse();
    Ok(acts)
}

/// What the actions of the opening `epoch` behind `after` say. A mark that stands in `known` is not looked for again.
fn read(layer: &mut Layer, epoch: u64, after: u64, known: &BTreeSet<String>) -> Found {
    let mut found = Found::default();
    let Ok(acts) = acts(layer, epoch, after) else { return found };
    let moments = layer.completion().moments;
    for act in &acts {
        let draft = COMMITS.contains(&act.row.as_str()) && !drawn(layer, act.order);
        let mut count = |level: &str, times: bool, of: bool| {
            let share = found.shares.entry(level.to_owned()).or_default();
            *share = (share.0 + u64::from(times), share.1 + u64::from(of));
        };
        if [TWIST_ROW, JUMBLE_TWIST_ROW].contains(&act.row.as_str()) {
            count("LV2", false, true);
        } else if act.kind == TransactionKind::Undo && at_once(layer, act, epoch) {
            count("LV2", true, false);
        } else if draft {
            count("LV4", under_a_lock(layer, act), true);
            count("LV6", act.row == EXECUTE, true);
        }
        let earned = moments.iter().filter(|moment| moment.entry == act.order).filter_map(|moment| match moment.kind {
            MomentKind::BlockJoined { .. } => Some("LV10"),
            MomentKind::OrbitFinished { .. } => Some("LV14"),
            MomentKind::Complete => Some("LV15"),
            MomentKind::PiecePlaced | MomentKind::ColoursRestored => None,
        });
        found.used.extend(earned.map(str::to_owned));
        let new = |level: &str| !known.contains(level) && !found.used.contains(level);
        let took = [
            ("LV7", new("LV7") && act.row == MACRO_SAVE_ROW && act.saved.as_ref().is_some_and(|m| turns(layer, m))),
            ("LV8", new("LV8") && draft && brings_home(layer, act.order) == Some(true)),
            ("LJ5", new("LJ5") && act.kind == TransactionKind::Exit && behind_turns(layer, act)),
        ];
        found.used.extend(took.iter().filter(|(_, is)| *is).map(|(level, _)| (*level).to_owned()));
    }
    found.used.retain(|level| !known.contains(level));
    found
}

/// Whether the word of the commit `order` was drawn or came with a log.
fn drawn(layer: &Layer, order: u64) -> bool {
    matches!(layer.origin_at(order), Some(Origin::Scramble(_) | Origin::Import))
}

/// Whether `undo` took back a turn that the solver made in the same opening, within two seconds and for the first time.
fn at_once(layer: &Layer, undo: &Act, epoch: u64) -> bool {
    let Some(target) = undo.target else { return false };
    let turn = layer.store().history_reader().read_transactions(|all| {
        let mut before = all.iter().rev().skip_while(|t| t.order >= undo.order);
        let between = before.by_ref().take_while(|t| t.order > target);
        let again = between.filter(|t| t.kind == TransactionKind::Undo && t.target == Some(target)).count() > 0;
        let made = all.iter().rev().find(|t| t.order <= target).filter(|t| t.order == target)?;
        let twist = [TWIST_ROW, JUMBLE_TWIST_ROW].contains(&made.row.as_str());
        (twist && !again && made.revision.epoch == epoch && !is_played(&made.command)).then_some(())
    });
    let soon =
        || layer.made_at(undo.order)?.duration_since(layer.made_at(target)?).ok().filter(|time| *time <= AT_ONCE);
    matches!(turn, Ok(Some(()))) && soon().is_some()
}

/// Whether a lock held a whole orbit at the commit that was finished then. A commit moves nothing of it, so it was finished
/// before when and only when it is behind the commit.
fn under_a_lock(layer: &Layer, act: &Act) -> bool {
    let finished = layer.finished_at(act.order);
    let held = |lock: &Lock| lock.on && lock.holds.orbits.iter().any(|orbit| finished.contains(&(*orbit as usize)));
    if act.orbits.iter().any(|orbit| finished.contains(orbit)) {
        return true;
    }
    let closed = layer.store().history_reader().read_transactions(|all| {
        let locks = standing(all, act.order, |name| name.starts_with(LOCK_PREFIX));
        locks.into_iter().any(|(name, value)| Lock::read(name, &value.payload).is_ok_and(|lock| held(&lock)))
    });
    !finished.is_empty() && closed.unwrap_or(false)
}

/// Whether the macro `saved` is the solver's own and turns something.
fn turns(layer: &Layer, saved: &RecordValue) -> bool {
    let own = layer.macro_origin(saved).is_some_and(|origin| deeds::own(&origin));
    let Some(held) = Macro::read(&saved.payload).ok().filter(|_| own) else { return false };
    if held.alphabet != Alphabet::Full {
        return !held.letters.is_empty();
    }
    let kernel = layer.kernel();
    let effect = kernel.word(&held.letters).ok().and_then(|word| kernel.effect(&word).ok());
    effect.is_some_and(|effect| effect.moved_pieces > 0)
}

/// Whether the draft that was committed as `order` had macros of the solver's own in Core and no other ones, and brought the
/// piece of the Target home and kept what was home in its orbit.
fn brings_home(layer: &mut Layer, order: u64) -> Option<bool> {
    let mut copy = deeds::Copy { layer, start: 0, seen: deeds::Seen::default() };
    copy.brings_home(order).ok()
}

/// Whether Jumble was on for turns that changed the puzzle, when `exit` switched it off.
fn behind_turns(layer: &Layer, exit: &Act) -> bool {
    let read = layer.store().history_reader().read_transactions(|all| {
        let before = all.iter().rev().skip_while(|t| t.order >= exit.order);
        let (mut turned, mut began) = (false, None);
        for t in before {
            if t.kind == TransactionKind::Crossing {
                began = Some(t.pre != exit.post);
                break;
            }
            turned |= matches!(t.kind, TransactionKind::JumbleMove | TransactionKind::JumbleWord);
        }
        turned && began == Some(true)
    });
    read.unwrap_or(false)
}
