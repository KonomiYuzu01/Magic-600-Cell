//! What a script takes from the puzzle (K2): the solver clicks it, and one key gives it once more.
//!
//! - **The script says it** ([`wants`]): each parameter of its entry is a number with the name `piece`, `place` or `orbit`,
//!   also with more behind it (`piece_from`). An entry with any other parameter asks for nothing here.
//! - **One waits.** A start of such a script without its inputs runs nothing: its job ends with the word that it asks, and
//!   from then on it waits for one click after the other, in the order of its parameters. Another script that asks takes
//!   its place. It waits for as long as its text is the active one and the open solve has Jumble off; no turn ends the wait,
//!   since nothing runs yet.
//! - **One click, one input, one run.** A click names the wait that the solver saw by its number, which no other one has.
//!   The last one completes the inputs for the one run that the window asks for directly after it.
//! - **Once more.** The inputs of a script's last run are kept for the key that runs it again on the present state, for
//!   as long as the script asks for the same.
//!
//! Pieces, places and orbits have the numbers of the row `choices`: a place has that of the piece whose home it is. Nothing
//! here runs, previews or commits: the run is an invocation of the script's row by the solver, as every other one.

use std::collections::BTreeMap;

use c600_ir::{Param, Ty};
use c600_kernel::json::{self, Value as Json};
use c600_kernel::{Kernel, Snapshot, PIECES};

use super::{text, Basis, Installed, Programs};
use crate::own_views::number;
use crate::turns::{Head, Turns};
use crate::{Failure, M6H_E_HOST, M6H_E_INVALID_ARGUMENT};

/// What a parameter asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Piece,
    Place,
    Orbit,
}

impl Kind {
    fn of(name: &str) -> Option<Kind> {
        let kinds = [Kind::Piece, Kind::Place, Kind::Orbit];
        kinds.into_iter().find(|kind| name.split('_').next() == Some(kind.name()))
    }

    fn name(self) -> &'static str {
        match self {
            Kind::Piece => "piece",
            Kind::Place => "place",
            Kind::Orbit => "orbit",
        }
    }
}

/// A parameter that the solver fills.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Want {
    name: String,
    kind: Kind,
}

/// The parameters that the solver fills, in the order of the entry; none when one of them is another one.
pub(super) fn wants(params: &[Param]) -> Vec<Want> {
    let number = |param: &&Param| matches!(param.ty.ty, Ty::Nat | Ty::Int) && !param.ty.display;
    let want = |param: &Param| {
        let kind = Kind::of(&param.name).filter(|_| number(&param))?;
        Some(Want { name: param.name.clone(), kind })
    };
    params.iter().map(want).collect::<Option<_>>().unwrap_or_default()
}

/// The inputs of a run by the names of their parameters, as the answers have them.
pub(super) type Filled = Vec<(String, u32)>;

pub(super) fn named(wants: &[Want], values: &[u32]) -> Filled {
    wants.iter().zip(values).map(|(want, &value)| (want.name.clone(), value)).collect()
}

pub(super) fn filled_json(filled: &Filled) -> Json {
    Json::Array(
        filled.iter().map(|(name, value)| Json::Array(vec![text(name.clone()), Json::Int((*value).into())])).collect(),
    )
}

/// The program of `row` in words.
fn name(row: &str) -> &str {
    row.strip_prefix("tool.").unwrap_or(row)
}

/// The script that asks. With all its inputs it is the one that the next job of its row is for.
struct Asking {
    number: u64,
    row: String,
    closure: String,
    wants: Vec<Want>,
    values: Vec<u32>,
    job: Option<u64>,
}

impl Asking {
    fn of(row: &str, program: &Installed, values: Vec<u32>) -> Asking {
        let (closure, wants) = (program.closure.clone(), program.wants.clone());
        Asking { number: number(), row: row.to_owned(), closure, wants, values, job: None }
    }

    /// The parameter that the next click fills.
    fn next(&self) -> Option<&Want> {
        self.wants.get(self.values.len())
    }
}

/// A session's inputs: its [`Programs`] holds them, so they end with the session.
#[derive(Default)]
pub(crate) struct Inputs {
    asking: Option<Asking>,
    /// The inputs of each script's last run, by its row.
    kept: BTreeMap<String, (Vec<Want>, Vec<u32>)>,
    /// The row of the script that ran last.
    last: Option<String>,
}

impl Inputs {
    /// Gives the complete inputs to the run that was asked for with them, once it is among the `live` jobs, and drops them
    /// with a job that ended before it began.
    pub(super) fn bind<'a>(&mut self, mut live: impl Iterator<Item = (u64, &'a str)>) {
        let Some(asking) = self.asking.as_mut().filter(|asking| asking.next().is_none()) else { return };
        match asking.job {
            Some(job) if live.any(|(id, _)| id == job) => {}
            Some(_) => self.asking = None,
            None => asking.job = live.find(|(_, row)| *row == asking.row).map(|(id, _)| id),
        }
    }

    /// Ends what waits when `holds` says that its program, by row and closure, is not the present one. Whether one did.
    pub(super) fn hold(&mut self, holds: impl Fn(&str, &str) -> bool) -> bool {
        self.asking.take_if(|asking| !holds(&asking.row, &asking.closure)).is_some()
    }

    /// The inputs for the run of `job`, which are kept from now on, or none when the script has to ask first.
    pub(super) fn of_run(&mut self, job: u64, row: &str, program: &Installed) -> Option<Vec<u32>> {
        let mut values = Vec::new();
        if !program.wants.is_empty() {
            let Some(full) = self.asking.take_if(|asking| asking.job == Some(job)) else {
                self.asking = Some(Asking::of(row, program, values));
                return None;
            };
            values = full.values;
        }
        self.kept.insert(row.to_owned(), (program.wants.clone(), values.clone()));
        self.last = Some(row.to_owned());
        Some(values)
    }

    /// The words of what the script that waits asks for next.
    pub(super) fn asked(&self) -> Option<String> {
        let asking = self.asking.as_ref()?;
        let kind = asking.next()?.kind.name();
        Some(format!("{} waits for {} {kind}", name(&asking.row), if kind == "orbit" { "an" } else { "a" }))
    }

    /// The kept inputs of `row`, if `program` asks for the same.
    fn kept(&self, row: &str, program: &Installed) -> Option<&Vec<u32>> {
        self.kept.get(row).filter(|(wants, _)| *wants == program.wants).map(|(_, values)| values)
    }
}

/// What a click named.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Named {
    Piece(u32),
    Place(u32),
}

fn refused(why: impl Into<String>) -> Failure {
    (M6H_E_HOST, why.into())
}

const NONE: &str = "no script waits for that any more";
const ON_ITS_WAY: &str = "a run of this program is on its way";

/// Gives the click `click` to the script that waits under `number`, and says whether it has all its inputs then. A piece is
/// one of the puzzle's picture, which is `current` when the head is the one that it shows; else it is the row of a drawing.
pub(crate) fn give(
    turns: &mut Turns,
    number: u64,
    click: Click,
    (kernel, piece_of): (&Kernel, impl Fn(usize) -> u32),
) -> Result<Json, Failure> {
    let live = rows(turns);
    let waiting = |turns: &Turns| {
        let asking = turns.programs.inputs.asking.as_ref().filter(|asking| asking.number == number)?;
        Some((asking.next()?.kind, asking.row.clone()))
    };
    let (kind, row) = waiting(turns).ok_or_else(|| refused(NONE))?;
    if live.contains(&row) {
        return Err(refused(ON_ITS_WAY));
    }
    let now = Basis::of(turns).map_err(refused)?;
    let (named, old) = match click {
        Click::Picture { piece, .. } if piece as usize >= PIECES => {
            return Err((M6H_E_INVALID_ARGUMENT, format!("a piece is 0 to {}", PIECES - 1)));
        }
        Click::Picture { piece, current } => {
            (Named::Piece(piece), (!current).then(|| "the puzzle has changed since that click".to_owned()))
        }
        Click::Drawing { generation, row } => turns.programs.views.named(generation, row, &now)?,
    };
    let Head::Retained(state) = turns.head().map_err(refused)? else {
        return Err(refused("off while Jumble is on"));
    };
    let value = value(kind, named, old, &state, kernel, piece_of)?;
    let programs = &mut turns.programs;
    let asking = programs.inputs.asking.as_mut().ok_or_else(|| refused(NONE))?;
    asking.values.push(value);
    let ready = asking.next().is_none();
    if !ready {
        asking.number = self::number();
    }
    programs.views.changed();
    Ok(answer(&row, ready))
}

/// What the solver clicked.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Click {
    /// A sticker of `piece` in a picture of the puzzle, which is `current` when it shows the head.
    Picture { piece: u32, current: bool },
    /// The mark of `row` in the drawing `generation`.
    Drawing { generation: u64, row: u32 },
}

/// The number that a parameter of `kind` gets for `named`. A name stays what it is in every state. What stands where is asked
/// of the present `state`, and only of a click on it: `old` says why the click was of an older one.
fn value(
    kind: Kind,
    named: Named,
    old: Option<String>,
    state: &Snapshot,
    kernel: &Kernel,
    piece_of: impl Fn(usize) -> u32,
) -> Result<u32, Failure> {
    let (Named::Piece(id) | Named::Place(id)) = named;
    let found = kernel.positions(state, &[i64::from(id)]).map_err(|error| refused(error.to_string()))?;
    let found = found.first().ok_or_else(|| refused("the piece is not known"))?;
    let parted = || refused("no one place holds that piece now");
    match (kind, named) {
        (Kind::Piece, Named::Piece(_)) | (Kind::Place, Named::Place(_)) => Ok(id),
        (Kind::Orbit, _) => u32::try_from(found.orbit).map_err(|_| refused("a cell's centre is in no orbit")),
        _ if old.is_some() => Err(refused(old.unwrap_or_default())),
        (Kind::Place, Named::Piece(_)) => found.position.map(|at| at as u32).ok_or_else(parted),
        (Kind::Piece, Named::Place(_)) => {
            let mut held = found.home.iter().map(|&slot| piece_of(state.labels()[slot as usize] as usize));
            held.next().filter(|first| held.all(|piece| piece == *first)).ok_or_else(parted)
        }
    }
}

/// Makes the inputs of the last run of `row`, or of the script that ran last, those of the next run of it, which the caller
/// asks for directly after it. Without inputs that fit, that run asks.
pub(crate) fn again(turns: &mut Turns, row: &str) -> Result<Json, Failure> {
    let live = rows(turns);
    let programs = &mut turns.programs;
    if let Some(waits) = programs.inputs.asked() {
        return Err(refused(waits));
    }
    let last = programs.inputs.last.clone();
    let row =
        if row.is_empty() { last.ok_or_else(|| refused("no script has run in this solve"))? } else { row.to_owned() };
    let gone = || refused(format!("{} is not active any more", name(&row)));
    let program = programs.installed.get(&row).ok_or_else(gone)?;
    if live.contains(&row) || programs.inputs.asking.is_some() {
        return Err(refused(ON_ITS_WAY));
    }
    let kept = programs.inputs.kept(&row, program).filter(|kept| !kept.is_empty()).cloned();
    programs.inputs.asking = kept.map(|values| Asking::of(&row, program, values));
    Ok(answer(&row, true))
}

/// Ends the wait `number`, or whatever there is with 0. `last` only takes back its last input, whose run did not start: the
/// script waits for that one again.
pub(crate) fn leave(turns: &mut Turns, number: u64, last: bool) {
    let programs = &mut turns.programs;
    let Some(asking) = programs.inputs.asking.as_mut().filter(|asking| number == 0 || asking.number == number) else {
        return;
    };
    if last && asking.next().is_none() && asking.job.is_none() {
        asking.values.pop();
        asking.number = self::number();
    } else {
        programs.inputs.asking = None;
    }
    programs.views.changed();
}

/// The rows of the jobs that were asked for and have not ended.
fn rows(turns: &Turns) -> Vec<String> {
    turns.live_jobs().into_iter().filter_map(|job| job.row).collect()
}

fn answer(row: &str, ready: bool) -> Json {
    json::object([("version", Json::Int(1)), ("row", text(row)), ("ready", Json::Bool(ready))])
}

impl Programs {
    /// `asks` and `again` of the panel's answer ([`crate::own_views::m6h_own_view_read`]).
    pub(crate) fn asks_answer(&self) -> [Json; 2] {
        let asks = self.inputs.asking.as_ref().and_then(|asking| {
            let next = asking.next()?;
            Some(json::object([
                ("number", Json::Int(asking.number as i64)),
                ("row", text(asking.row.clone())),
                ("name", text(next.name.clone())),
                ("kind", text(next.kind.name())),
                ("given", filled_json(&named(&asking.wants, &asking.values))),
            ]))
        });
        let again = self.inputs.last.as_ref().and_then(|row| {
            let program = self.installed.get(row)?;
            let given = self.inputs.kept(row, program).map(|values| named(&program.wants, values)).unwrap_or_default();
            Some(json::object([("row", text(row.clone())), ("given", filled_json(&given))]))
        });
        [asks, again].map(|part| part.unwrap_or(Json::Null))
    }
}
