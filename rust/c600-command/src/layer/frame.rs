//! How the piece of the Target has to be turned at its destination (ADR-D01.62; W12.25; draft).
//!
//! `target.frame.set {position, frame}` writes `solving/frame`. `frame` is `home`, as the piece stands in the finished
//! puzzle, or `captured`, as it stands at the destination now. `position` is the destination of the Target, so a press on a
//! Target that was shown earlier sets nothing.
//!
//! - The solver alone sets it, and nothing here fills it in: a Target has no frame until the row was pressed for it. It moves
//!   nothing, locks nothing and finishes nothing.
//! - It is of the Target as it was named then ([`super::solving`]) and of its solve. Another Target has none of its own yet,
//!   and a step back to the one before brings its frame back with it. The same pair named again before another
//!   turn is the same Target.
//! - `home` is refused for a piece with another destination than its home, where no turn is the one at home. `captured` is
//!   refused while the piece is not at the destination as a whole. Both need Jumble off.
//! - The record is one act of the desk's history. Before this row the name was free: what another row wrote there stays and
//!   is no frame.

use super::marks::none;
use super::*;

/// H-08's row that says how the piece of the Target has to be turned.
pub const SET: &str = "target.frame.set";
/// The one row that writes [`RECORD`] ([`super::OWNERS`]).
pub(super) const ROWS: [&str; 1] = [SET];
/// The record of the frame.
pub const RECORD: &str = "solving/frame";

pub(crate) fn row(id: &str) -> bool {
    ROWS.contains(&id)
}

/// Which way the piece has to be turned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frame {
    Home,
    Captured,
}

impl Frame {
    pub fn name(self) -> &'static str {
        match self {
            Frame::Home => "home",
            Frame::Captured => "captured",
        }
    }

    /// Reads an `ExactFrameRef`.
    pub fn of(value: &Value) -> Option<Frame> {
        [Frame::Home, Frame::Captured].into_iter().find(|frame| value.as_str() == Some(frame.name()))
    }
}

/// The frame of the present Target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TargetFrame {
    pub frame: Frame,
    /// The number of the turn of the puzzle at which it was set.
    pub state: i64,
    /// Whether the piece stands at the destination in this way now, `None` while that is not known, as with Jumble on.
    pub stands: Option<bool>,
}

impl<S: Store> CommandLayer<S> {
    /// The Target of this solve, with what names it as it was named.
    fn framed_target(&self) -> Option<(solving::CurrentTarget, String)> {
        let value = self.record(solving::TARGET).filter(|_| self.of_this_solve(solving::TARGET))?;
        Some((self.current_target()?, digest(&value.payload)))
    }

    /// The payload of the frame that the row wrote for the present Target. What names a Target has the turn and the state at
    /// which it was named, so it is never that of another solve.
    fn held_frame(&self) -> Option<(Frame, &Value)> {
        let (_, named) = self.framed_target()?;
        let held = self.record(RECORD).filter(|held| held.provenance == SET)?;
        let of_it = held.payload.get("target").and_then(Value::as_str) == Some(&*named);
        Some((Frame::of(held.payload.get("frame")?)?, &held.payload)).filter(|_| of_it)
    }

    /// Where the stickers of `piece` are in its frame at home, and where they are now, in the order of its home slots.
    fn turned_now(&self, piece: i64) -> Result<[Vec<i32>; 2], Error> {
        let at = self.positions(&[piece])?.remove(0);
        Ok([at.home, at.slots])
    }

    /// The frame that the solver set for the present Target, or none.
    pub fn target_frame(&self) -> Result<Option<TargetFrame>, Error> {
        let Some((frame, payload)) = self.held_frame() else { return Ok(None) };
        let (target, _) = self.framed_target().expect("a held frame has its Target");
        let stands = match self.jumbled {
            Some(_) => None,
            None => {
                let [home, now] = self.turned_now(target.piece)?;
                Some(match frame {
                    Frame::Home => home == now,
                    Frame::Captured => payload.get("slots") == Some(&numbers(&now)),
                })
            }
        };
        let state = payload.get("state").and_then(Value::as_i64).unwrap_or_default();
        Ok(Some(TargetFrame { frame, state, stands }))
    }

    /// The write of the row with these arguments, or why it makes none.
    fn framed(&self, args: &Value) -> Result<RecordWrite, Error> {
        let refuse = |why: &str| none(code::NAMED_OBJECT_INVALID, why);
        self.retained_mode()?;
        let place = args.get("position").and_then(Value::as_i64);
        let Some((place, frame)) = place.zip(args.get("frame").and_then(Frame::of)) else {
            return none(code::ARGUMENT_FORM, "the frame of the Target takes its position, and `home` or `captured`");
        };
        let Some((target, named)) = self.framed_target() else { return refuse("Name a Target first.") };
        if target.destination != place {
            return refuse("The Target is not there any more.");
        }
        let slots = match frame {
            Frame::Home if target.piece != place => {
                return refuse(
                    "This piece has another place than its home as its destination, so the turn at home is none there.",
                );
            }
            Frame::Home => Value::Null,
            Frame::Captured if self.positions(&[target.piece])?[0].position != Some(place as usize) => {
                return refuse("The piece is not at its destination, so there is no turn of it there to keep.");
            }
            Frame::Captured => numbers(&self.turned_now(target.piece)?[1]),
        };
        if self.held_frame().is_some_and(|(held, payload)| held == frame && payload.get("slots") == Some(&slots)) {
            return refuse("The Target has this frame already.");
        }
        let payload = json::object([
            ("frame", Value::String(frame.name().to_owned())),
            ("slots", slots),
            ("target", Value::String(named)),
            ("head", Value::String(self.revision.head.clone())),
            ("state", Value::Int(self.revision.state as i64)),
            ("digest", Value::String(self.revision.digest.clone())),
        ]);
        let value = RecordValue { payload, provenance: SET.to_owned() };
        Ok(RecordWrite { name: RECORD.to_owned(), value: Some(value) })
    }

    /// The gate of the row: that of the roles, and a Target that it is for.
    pub(super) fn frame_gate(&self) -> Result<(), Error> {
        self.retained_mode()?;
        match self.framed_target() {
            Some(_) => Ok(()),
            None => none(code::NAMED_OBJECT_INVALID, "Name a Target first."),
        }
    }

    /// The check of the row's arguments, for its availability.
    pub(super) fn check_frame(&self, id: &str, args: &Value) -> Result<(), Error> {
        if row(id) {
            self.framed(args)?;
        }
        Ok(())
    }

    /// Carries out the row as one action of the desk's history.
    pub(super) fn write_frame(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        let row = self.known(&invocation.row)?;
        forms::check(row, argument_names(row, &invocation.args)?, &self.revision)?;
        let write = self.framed(&invocation.args)?;
        self.write_kept(Meta::of(caller, invocation, request), vec![write], None)
    }

    /// Whether a stored action under the row, or one that writes a frame, is one that the solver's press made where the
    /// journal has it. A step of a history brings back what it changed, and is judged with it.
    pub(super) fn replay_frame(&self, stored: &Transaction) -> Result<(), String> {
        let steps = matches!(stored.kind, TransactionKind::Undo | TransactionKind::Redo);
        let frames = |write: &RecordWrite| {
            write.name == RECORD && write.value.as_ref().is_some_and(|value| value.provenance == SET)
        };
        if steps || !(row(&stored.row) || stored.record.iter().chain(&stored.records).any(frames)) {
            return Ok(());
        }
        let frame = match &stored.records[..] {
            [write] if row(&stored.row) => write.value.as_ref().and_then(|value| value.payload.get("frame")),
            _ => None,
        };
        let args = frame.zip(self.framed_target()).map(|(frame, (target, _))| {
            json::object([("position", Value::Int(target.destination)), ("frame", frame.clone())])
        });
        let write = args.and_then(|args| self.framed(&args).ok());
        match write.is_some_and(|write| self.is_kept(stored, &[write])) {
            true => Ok(()),
            false => Err(format!("an action under `{}` on the frame that no press of the solver makes", stored.row)),
        }
    }
}

fn numbers(slots: &[i32]) -> Value {
    Value::Array(slots.iter().map(|&slot| Value::Int(slot.into())).collect())
}
