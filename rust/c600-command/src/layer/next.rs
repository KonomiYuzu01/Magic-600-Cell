//! Next, the one piece that the solver keeps for afterwards (ADR-D01.63, revision 7; P4-H; draft).
//!
//! | Row | What it writes |
//! | --- | --- |
//! | `target.next.set {piece, destination}` | `solving/next`, `{"piece": n, "destination": n}`, in the place of the one before |
//! | `target.next.clear {bookmark}` | `null` as `solving/next` |
//! | `target.next.activate {bookmark}` | what `orbit.switch` writes where the piece is of another orbit, the pair as the Target, as `target.current.set` writes it, and `null` as `solving/next` |
//!
//! - Each is one act of the desk's history, so one step back brings back all that it let go. The solver alone sets Next, and
//!   nothing here fills it.
//! - It belongs to the solve in which it was kept, as the roles do ([`super::roles`]). A commit, a switch of the orbit and a
//!   take-over of the plan leave it.
//! - The provenance text says that these rows made the record. One of this name from before them stays as it is and is no
//!   Next.

use super::marks::none;
use super::*;

/// H-08's row that keeps a piece with its destination.
pub const SET: &str = "target.next.set";
/// H-08's row that lets it go.
pub const CLEAR: &str = "target.next.clear";
/// H-08's row that makes the kept pair the Target.
pub const ACTIVATE: &str = "target.next.activate";
/// The rows that write [`RECORD`], and no other does ([`super::OWNERS`]).
pub(super) const ROWS: [&str; 3] = [SET, CLEAR, ACTIVATE];
/// The record that a `BookmarkRef` names.
pub const RECORD: &str = "solving/next";

pub(crate) fn row(id: &str) -> bool {
    ROWS.contains(&id)
}

fn write(payload: Value) -> RecordWrite {
    let value = RecordValue { payload, provenance: SET.to_owned() };
    RecordWrite { name: RECORD.to_owned(), value: Some(value) }
}

/// The piece and its destination that these rows wrote as `held`, and `None` for anything else.
fn read(held: &RecordValue) -> Option<[i64; 2]> {
    let of = |name: &str| held.payload.get(name).and_then(Value::as_i64);
    let pair = [of("piece")?, of("destination")?];
    (held.provenance == SET).then_some(pair)
}

fn pair([piece, destination]: [i64; 2]) -> Value {
    json::object([("destination", Value::Int(destination)), ("piece", Value::Int(piece))])
}

impl<S: Store> CommandLayer<S> {
    /// The pair that is kept in the present solve, with the version of its record.
    fn kept_pair(&self) -> Option<([i64; 2], u64)> {
        let held = self.records.get(RECORD).filter(|_| self.of_this_solve(RECORD))?;
        Some((read(held.value.as_ref()?)?, held.version))
    }

    /// The orbit of `piece`, which a fixed centre does not have.
    fn moves_in(&self, piece: i64) -> Result<Option<usize>, Error> {
        Ok(self.orbit_members()?.iter().position(|members| members.binary_search(&piece).is_ok()))
    }

    /// Next as the reading `solve.roles` gives it: `{"piece", "destination", "orbit", "at", "version"}`. `at` is where the
    /// piece stands, `null` while that is not known, as with Jumble on.
    pub fn next_piece(&self) -> Result<Option<Value>, Error> {
        let Some(([piece, destination], version)) = self.kept_pair() else { return Ok(None) };
        let or_null = |n: Option<i64>| n.map_or(Value::Null, Value::Int);
        Ok(Some(json::object([
            ("piece", Value::Int(piece)),
            ("destination", Value::Int(destination)),
            ("orbit", or_null(self.moves_in(piece)?.map(|orbit| orbit as i64))),
            ("at", or_null(self.stands_at(piece)?)),
            ("version", Value::Int(version as i64)),
        ])))
    }

    /// The kept pair, when `args` names the newest version of it.
    fn kept_at(&self, args: &Value) -> Result<[i64; 2], Error> {
        let named = args.get("bookmark").and_then(|bookmark| forms::record_ref(bookmark, "solving/"));
        let Some((_, version)) = named.filter(|(record, _)| *record == RECORD) else {
            return none(code::ARGUMENT_FORM, format!("`bookmark` names a version of `{RECORD}`"));
        };
        match self.kept_pair() {
            Some((kept, now)) if now == version => Ok(kept),
            Some(_) => none(code::REVISION_GONE, "Next has changed since."),
            None => none(code::REVISION_GONE, "There is no Next in this solve."),
        }
    }

    /// The writes of the row `row` with these arguments, in the order of their names, or why it makes none. A pair is kept
    /// under the refusals of the Target's own row.
    fn next_writes(&self, row: &str, args: &Value) -> Result<Vec<RecordWrite>, Error> {
        self.next_gate()?;
        if row == SET {
            self.target_value(args)?;
            let kept = ["piece", "destination"].map(|name| args.get(name).and_then(Value::as_i64).unwrap_or_default());
            if self.moves_in(kept[0])?.is_none() {
                return none(code::NAMED_OBJECT_INVALID, "a fixed centre has no orbit to work on");
            }
            if self.kept_pair().is_some_and(|(now, _)| now == kept) {
                return none(code::NAMED_OBJECT_INVALID, "This pair is Next already.");
            }
            return Ok(vec![write(pair(kept))]);
        }
        let kept = self.kept_at(args)?;
        let mut writes = vec![write(Value::Null)];
        if row == ACTIVATE {
            writes.extend(self.to_target(self.moves_in(kept[0])?, self.target_value(&pair(kept))?, kept[1])?);
            writes.sort_by(|one, other| one.name.cmp(&other.name));
        }
        Ok(writes)
    }

    /// The gate of these rows: that of the other roles.
    pub(super) fn next_gate(&self) -> Result<(), Error> {
        self.retained_mode()
    }

    /// The check of the arguments of a row of this file, for its availability.
    pub(super) fn check_next(&self, id: &str, args: &Value) -> Result<(), Error> {
        if row(id) {
            self.next_writes(id, args)?;
        }
        Ok(())
    }

    /// Carries out a row of this file as one action of the desk's history.
    pub(super) fn write_next(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        let row = self.known(&invocation.row)?;
        forms::check(row, argument_names(row, &invocation.args)?, &self.revision)?;
        let writes = self.next_writes(&invocation.row, &invocation.args)?;
        self.write_kept(Meta::of(caller, invocation, request), writes, None)
    }

    /// Whether a stored action under a row of this file, or one that keeps a pair, is one that the solver's press made where
    /// the journal has it. A step of a history brings back what it changed, and is judged with it.
    pub(super) fn replay_next(&self, stored: &Transaction) -> Result<(), String> {
        let steps = matches!(stored.kind, TransactionKind::Undo | TransactionKind::Redo);
        let keeps =
            |write: &RecordWrite| write.name == RECORD && write.value.as_ref().is_some_and(|v| read(v).is_some());
        let ours = row(&stored.row) || stored.record.iter().chain(&stored.records).any(keeps);
        if steps || !ours {
            return Ok(());
        }
        let args = match (&*stored.row, stored.records.first()) {
            (SET, Some(write)) => write.value.as_ref().map(|value| value.payload.clone()),
            _ => self.kept_pair().map(|(_, version)| {
                let bookmark = [("record", Value::String(RECORD.to_owned())), ("version", Value::Int(version as i64))];
                json::object([("bookmark", json::object(bookmark))])
            }),
        };
        let writes = args.filter(|_| row(&stored.row)).and_then(|args| self.next_writes(&stored.row, &args).ok());
        match writes.is_some_and(|writes| self.is_kept(stored, &writes)) {
            true => Ok(()),
            false => Err(format!("an action under `{}` on Next that no press of the solver makes", stored.row)),
        }
    }
}
