//! What the solver named and built in the practice copy of a level, for the review page (the owner's point 3 of W9). It is
//! kept when the level is passed ([`c600_overlay::uses`]), so it stays when the copy is gone. It holds names and no turns.

use c600_command::filter::FILTER_SAVED_PREFIX;
use c600_command::kept::{Kept, Lock};
use c600_command::macros::MACRO_PREFIX;
use c600_command::{Worksheet, SAVED_SET_PREFIX};
use c600_kernel::json::Value;
use c600_overlay::uses::Made;

use super::deeds::{self, Copy, Seen, LOCK_PREFIX, TARGET};
use super::table::{lessons, Deed};
use crate::ShellHost;

const BLOCK_PREFIX: &str = "block/";
const BUFFER_PREFIX: &str = "solving/buffer/";

/// What stands in the open practice copy of `level`; nothing for a level without one. A copy begins with a state and no
/// record, so every record in it came there by the solver. Each thing is `kind` and `name`:
///
/// - `macro`, if it is their own and not from a file or a program's;
/// - `worksheet`, `set`, `filter`, and `lock` for a layer of locks, by the name that the solver gave it;
/// - `block`: `home` or `current`;
/// - `locked_orbit`, by the orbit's number, and in the level that asks for one `finished_orbit`, if it was not finished at
///   the start;
/// - `target` and `buffer`, by the number of the place that the solver named so;
/// - `key`: the command that got a key of the solver's own.
pub(super) fn things(shell: &mut ShellHost, level: &str) -> Vec<Made> {
    let Some(lesson) = lessons().level(level) else { return Vec::new() };
    let key =
        shell.gave_key.as_ref().filter(|(opening, _)| *opening == shell.opening).map(|(_, command)| command.clone());
    let Some(layer) = shell.turns.as_mut().and_then(|turns| turns.layer().ok()) else { return Vec::new() };
    let mut things = Vec::new();
    for name in layer.records().keys() {
        let Some(value) = layer.record(name) else { continue };
        let of = |prefix: &str| name.strip_prefix(prefix).map(str::to_owned);
        let place = |key: &str| value.payload.get(key).and_then(Value::as_i64).map(|place| place.to_string());
        let (kind, name) = if let Some(own) = of(MACRO_PREFIX) {
            ("macro", layer.macro_origin(&value).is_some_and(|origin| deeds::own(&origin)).then_some(own))
        } else if let Some(own) = of(SAVED_SET_PREFIX) {
            ("set", Some(own))
        } else if let Some(own) = of(FILTER_SAVED_PREFIX) {
            ("filter", Some(own))
        } else if let Some(own) = of(BLOCK_PREFIX) {
            ("block", Some(own))
        } else if of(LOCK_PREFIX).is_some() {
            ("lock", Lock::read(name, &value.payload).ok().map(|lock| lock.name))
        } else if name == TARGET {
            ("target", place("destination"))
        } else if of(BUFFER_PREFIX).is_some() {
            ("buffer", place("position"))
        } else {
            ("worksheet", Worksheet::from_payload(&value.payload).map(|_| name.clone()))
        };
        things.extend(name.map(|name| (kind, name)));
    }
    things.extend(layer.locked_orbits().iter().map(|orbit| ("locked_orbit", orbit.to_string())));
    if lesson.deed == Deed::ExactOrbit {
        let finished = Copy { layer, start: 0, seen: Seen::default() }.finished_here().unwrap_or_default();
        things.extend(finished.iter().map(|orbit| ("finished_orbit", orbit.to_string())));
    }
    things.extend(key.map(|command| ("key", command)));
    things.into_iter().map(|(kind, name)| Made { kind: kind.to_owned(), name }).collect()
}
