//! What a script takes (K2): what its parameters say, the solver sets in the window or clicks in the puzzle, and one key gives
//! it once more.
//!
//! - **The script says it** ([`wants`]): a number with the name `piece`, `place`, `orbit`, `cell` or `cap`, also with more behind
//!   it (`piece_from`), is one of these, and any other `Nat` or `Int` is a number. An entry with a parameter of any other type
//!   asks for nothing here ([`without`] says why); a residue is among these, since no run takes one as an argument.
//! - **The window's controls** hold a value for each parameter ([`hold`]), as long as the script asks for it. A run that the
//!   script's own key or button starts takes what they were set to and asks for the rest. The inputs of the newest run stand in
//!   them from its start on, so a drawing of other inputs than theirs is known ([`Inputs::others`]).
//! - **A control runs only what reads.** Turning one may run the script again ([`hold`] with `run`), if it prepares no preview,
//!   returns no word and changes nothing ([`Installed::held_back`]). Such a run is marked, and what it proposes all the same is
//!   refused at its end.
//! - **One waits.** A start of a script that lacks an input runs nothing: its job ends with the word that it asks, and
//!   from then on it waits for one click after the other, in the order of its parameters. Another script that asks takes
//!   its place, and so does a control that is to be filled by a click ([`pick`]). It waits for as long as its text is the active
//!   one and the open solve has Jumble off; no turn ends the wait, since nothing runs yet.
//! - **One click, one input, one run.** A click names the wait that the solver saw by its number, which no other one has.
//!   The last one completes the inputs for the one run that the window asks for directly after it.
//! - **Once more.** The inputs of a script's last run are kept for the key that runs it again on the present state, for
//!   as long as the script asks for the same.
//!
//! Pieces, places and orbits have the numbers of the row `choices`: a place has that of the piece whose home it is. A cell has its
//! number from 0, and a cap that of its cell. Nothing here runs, previews or commits: the run is an invocation of the script's row
//! by the solver, as every other one.

use std::collections::BTreeMap;

use c600_ir::{Param, Ty};
use c600_kernel::json::{self, Value as Json};
use c600_kernel::{Kernel, Snapshot, ORBITS, PIECES};

use super::{literal_type, text, Basis, Installed, Programs};
use crate::own_views::number;
use crate::panels::record::MAX_CAPS;
use crate::turns::{Head, Turns};
use crate::{Failure, M6H_E_HOST, M6H_E_INVALID_ARGUMENT, M6H_E_UNAVAILABLE};

/// The stickers of one cell: the slot of a sticker says in which cell it is.
const CELL_SLOTS: u32 = (c600_kernel::SLOTS / MAX_CAPS as usize) as u32;

/// What a parameter asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Piece,
    Place,
    Orbit,
    Cell,
    Cap,
    /// A whole number, from 0 when it is a `Nat`.
    Number {
        natural: bool,
    },
}

impl Kind {
    fn of(param: &Param) -> Option<Kind> {
        let natural = match param.ty.ty {
            _ if param.ty.display => return None,
            Ty::Nat => true,
            Ty::Int => false,
            _ => return None,
        };
        let kinds = [Kind::Piece, Kind::Place, Kind::Orbit, Kind::Cell, Kind::Cap];
        let named = kinds.into_iter().find(|kind| param.name.split('_').next() == Some(kind.name()));
        Some(named.unwrap_or(Kind::Number { natural }))
    }

    fn name(self) -> &'static str {
        match self {
            Kind::Piece => "piece",
            Kind::Place => "place",
            Kind::Orbit => "orbit",
            Kind::Cell => "cell",
            Kind::Cap => "cap",
            Kind::Number { .. } => "number",
        }
    }

    /// Whether a click on the puzzle names one.
    fn clicked(self) -> bool {
        !matches!(self, Kind::Number { .. })
    }

    /// The least and the greatest value, where there is one.
    fn bounds(self) -> (Option<i64>, Option<i64>) {
        match self {
            Kind::Piece | Kind::Place => (Some(0), Some(PIECES as i64 - 1)),
            Kind::Orbit => (Some(0), Some(ORBITS as i64 - 1)),
            Kind::Cell | Kind::Cap => (Some(0), Some(i64::from(MAX_CAPS) - 1)),
            Kind::Number { natural } => (natural.then_some(0), None),
        }
    }

    fn holds(self, value: i64) -> bool {
        let (least, most) = self.bounds();
        least.is_none_or(|least| value >= least) && most.is_none_or(|most| value <= most)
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
    let want = |param: &Param| Some(Want { name: param.name.clone(), kind: Kind::of(param)? });
    params.iter().map(want).collect::<Option<_>>().unwrap_or_default()
}

/// Why no control gives an entry with these `params` its inputs, in one line; `None` when each has one. `own` says whether it is the
/// solver's own script or a fork.
pub(super) fn without(params: &[Param], own: bool) -> Option<String> {
    let param = params.iter().find(|param| !own || Kind::of(param).is_none())?;
    let why = if own {
        format!("no control is there for {}", literal_type(&param.ty).unwrap_or_else(|| "its type".to_owned()))
    } else {
        "only a script of your own, or your fork of a shipped one, gets inputs".to_owned()
    };
    Some(format!("nothing gives `{}` a value: {why}", param.name))
}

/// Whether a run of a script with `wants` stands on what is named in the puzzle with Jumble off.
pub(super) fn needs_jumble_off(wants: &[Want]) -> bool {
    wants.iter().any(|want| want.kind.clicked())
}

/// The inputs of a run by the names of their parameters, as the answers have them.
pub(crate) type Filled = Vec<(String, i64)>;

pub(super) fn named(wants: &[Want], values: &[i64]) -> Filled {
    wants.iter().zip(values).map(|(want, &value)| (want.name.clone(), value)).collect()
}

pub(super) fn filled_json(filled: &Filled) -> Json {
    Json::Array(filled.iter().map(|(name, value)| Json::Array(vec![text(name.clone()), Json::Int(*value)])).collect())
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
    values: Vec<Option<i64>>,
    /// The parameters that a click filled, the last one last.
    clicked: Vec<usize>,
    job: Option<u64>,
    by: By,
}

/// What a wait or its run is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum By {
    /// A run that the solver started by the script's own row, or the key that runs it once more.
    Run,
    /// The control of the script's parameter with this number, which a click fills. Nothing runs by the click itself.
    Pick(usize),
    /// A run that the turning of a control started.
    Control,
}

impl Asking {
    fn of(row: &str, program: &Installed, values: Vec<Option<i64>>, by: By) -> Asking {
        let (closure, wants) = (program.closure.clone(), program.wants.clone());
        Asking { number: number(), row: row.to_owned(), closure, wants, values, clicked: Vec::new(), job: None, by }
    }

    /// The parameter that the next click fills.
    fn at(&self) -> Option<usize> {
        match self.by {
            By::Pick(at) => Some(at),
            _ => self.values.iter().position(Option::is_none),
        }
    }

    fn next(&self) -> Option<&Want> {
        self.wants.get(self.at()?)
    }

    /// What it has by now.
    fn given(&self) -> Filled {
        let had = self.wants.iter().zip(&self.values).filter(|_| !matches!(self.by, By::Pick(_)));
        had.filter_map(|(want, value)| Some((want.name.clone(), (*value)?))).collect()
    }
}

/// What the controls of a script show.
#[derive(Clone, Debug, Default)]
struct Hold {
    wants: Vec<Want>,
    values: Vec<Option<i64>>,
    /// Whether the solver set the value in the control. The one of a click that a run had asked for is shown, and the next run asks
    /// again.
    set: Vec<bool>,
}

impl Hold {
    /// The controls of a script with `wants`, with what `before` had for the same parameters. A number starts at 0.
    fn of(wants: &[Want], before: Option<&Hold>) -> Hold {
        let kept = |want: &Want| {
            let before = before?;
            let at = before.wants.iter().position(|had| had == want)?;
            Some((before.values[at], before.set[at]))
        };
        let first = |want: &Want| if want.kind.clicked() { (None, false) } else { (Some(0), true) };
        let (values, set) = wants.iter().map(|want| kept(want).unwrap_or_else(|| first(want))).unzip();
        Hold { wants: wants.to_vec(), values, set }
    }
}

/// The inputs of a run that begins.
pub(super) struct Taken {
    pub values: Vec<i64>,
    /// Whether the turning of a control started it.
    pub control: bool,
}

/// A session's inputs: its [`Programs`] holds them, so they end with the session.
#[derive(Default)]
pub(crate) struct Inputs {
    asking: Option<Asking>,
    /// What the controls of each script show, by its row.
    holds: BTreeMap<String, Hold>,
    /// The inputs of each script's last run, by its row.
    kept: BTreeMap<String, (Vec<Want>, Vec<i64>)>,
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

    /// Ends what waits when `holds` says that its program, by row and closure, is not the present one, and with `jumbled` also
    /// what asks for a click, which Jumble has none for. Whether one did.
    pub(super) fn hold(&mut self, jumbled: bool, holds: impl Fn(&str, &str) -> bool) -> bool {
        let ends = |asking: &mut Asking| {
            !holds(&asking.row, &asking.closure) || jumbled && needs_jumble_off(&asking.wants)
        };
        self.asking.take_if(ends).is_some()
    }

    /// The controls of `row`, which are made anew where `program` asks for something else than before.
    fn controls(&mut self, row: &str, program: &Installed) -> &mut Hold {
        let hold = self.holds.entry(row.to_owned()).or_default();
        if hold.wants != program.wants {
            *hold = Hold::of(&program.wants, Some(hold));
        }
        hold
    }

    /// The inputs for the run of `job`, which are kept from now on, or none when the script has to ask first.
    pub(super) fn of_run(&mut self, job: u64, row: &str, program: &Installed) -> Option<Taken> {
        let full = self.asking.take_if(|asking| asking.job == Some(job));
        let control = full.as_ref().is_some_and(|full| full.by == By::Control);
        let hold = self.controls(row, program);
        let set = hold.values.iter().zip(&hold.set).map(|(value, &set)| value.filter(|_| set)).collect();
        let values = full.map_or(set, |full| full.values);
        let Some(whole) = values.iter().copied().collect::<Option<Vec<i64>>>() else {
            self.asking = Some(Asking::of(row, program, values, By::Run));
            return None;
        };
        // The controls show what runs, unless the solver set another value since a control started it.
        for (at, value) in values.into_iter().enumerate().filter(|_| !control) {
            if hold.values[at] != value {
                (hold.values[at], hold.set[at]) = (value, !hold.wants[at].kind.clicked());
            }
        }
        self.kept.insert(row.to_owned(), (program.wants.clone(), whole.clone()));
        self.last = Some(row.to_owned());
        Some(Taken { values: whole, control })
    }

    /// The words of what the script that waits asks for next.
    pub(super) fn asked(&self) -> Option<String> {
        let asking = self.asking.as_ref()?;
        let kind = asking.next()?.kind.name();
        Some(format!("{} waits for {} {kind}", name(&asking.row), if kind == "orbit" { "an" } else { "a" }))
    }

    /// The kept inputs of `row`, if `program` asks for the same.
    fn kept(&self, row: &str, program: &Installed) -> Option<&Vec<i64>> {
        self.kept.get(row).filter(|(wants, _)| *wants == program.wants).map(|(_, values)| values)
    }

    /// Whether a run of `row` was asked for with all its inputs and has not begun.
    pub(super) fn comes(&self, row: &str) -> bool {
        self.asking.as_ref().is_some_and(|asking| asking.row == row && asking.next().is_none())
    }

    /// What a drawing or a result of `row` with the inputs `given` has that the controls do not show any more, in words.
    pub(super) fn others(&self, row: &str, given: &Filled) -> Option<String> {
        let hold = self.holds.get(row)?;
        let shows = |name: &str, value: i64| {
            let at = hold.wants.iter().position(|want| want.name == name);
            at.is_none_or(|at| hold.values[at] == Some(value))
        };
        let other: Vec<_> = given.iter().filter(|(name, value)| !shows(name, *value)).collect();
        let other: Vec<_> = other.into_iter().map(|(name, value)| format!("{name} {value}")).collect();
        (!other.is_empty()).then(|| format!("it is of {}, and the controls show another value", other.join(" and ")))
    }
}

/// What a click named.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Named {
    Piece(u32),
    Place(u32),
    Cap(u32),
}

fn refused(why: impl Into<String>) -> Failure {
    (M6H_E_HOST, why.into())
}

const NONE: &str = "no script waits for that any more";
const ON_ITS_WAY: &str = "a run of this program is on its way";
const JUMBLED: &str = "off while Jumble is on";

/// Gives the click `click` to the script that waits under `number`, and says whether it has all its inputs then. A sticker is
/// one of the puzzle's picture, which is `current` when the head is the one that it shows; else it is the row of a drawing. A
/// control that waits takes the value, and nothing runs by that.
pub(crate) fn give(
    turns: &mut Turns,
    number: u64,
    click: Click,
    (kernel, piece_of): (&Kernel, impl Fn(usize) -> u32),
) -> Result<Json, Failure> {
    let live = rows(turns);
    let waiting = |turns: &Turns| {
        let asking = turns.programs.inputs.asking.as_ref().filter(|asking| asking.number == number)?;
        Some((asking.next()?.kind, asking.row.clone(), asking.by))
    };
    let (kind, row, by) = waiting(turns).ok_or_else(|| refused(NONE))?;
    if by == By::Run && live.contains(&row) {
        return Err(refused(ON_ITS_WAY));
    }
    let now = Basis::of(turns).map_err(refused)?;
    let (named, old) = match click {
        Click::Picture { id, .. } if matches!(kind, Kind::Cell | Kind::Cap) => {
            if id as usize >= c600_kernel::SLOTS {
                return Err((M6H_E_INVALID_ARGUMENT, "the click is on no sticker of a cell".to_owned()));
            }
            // A cell stays where it is, whatever turns.
            (Named::Cap(id / CELL_SLOTS), None)
        }
        Click::Picture { id, .. } if id as usize >= PIECES => {
            return Err((M6H_E_INVALID_ARGUMENT, format!("a piece is 0 to {}", PIECES - 1)));
        }
        Click::Picture { id, current } => {
            (Named::Piece(id), (!current).then(|| "the puzzle has changed since that click".to_owned()))
        }
        Click::Drawing { generation, row } => turns.programs.views.named(generation, row, &now)?,
    };
    let Head::Retained(state) = turns.head().map_err(refused)? else {
        return Err(refused(JUMBLED));
    };
    let value = i64::from(value(kind, named, old, &state, kernel, piece_of)?);
    let programs = &mut turns.programs;
    let asking = programs.inputs.asking.as_mut().ok_or_else(|| refused(NONE))?;
    let at = asking.at().ok_or_else(|| refused(NONE))?;
    let mut ready = false;
    if let By::Pick(_) = by {
        let program = programs.installed.get(&row).ok_or_else(|| refused(NONE))?;
        programs.inputs.asking = None;
        let hold = programs.inputs.controls(&row, program);
        (hold.values[at], hold.set[at]) = (Some(value), true);
    } else {
        asking.values[at] = Some(value);
        asking.clicked.push(at);
        ready = asking.next().is_none();
        if !ready {
            asking.number = self::number();
        }
    }
    programs.views.changed();
    Ok(answer(&row, ready))
}

/// What the solver clicked.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Click {
    /// A sticker in a picture of the puzzle, which is `current` when it shows the head: `id` is its piece, or for a parameter that
    /// names a cell or a cap the slot where it is.
    Picture { id: u32, current: bool },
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
    let id = match (kind, named) {
        (Kind::Cell | Kind::Cap, Named::Cap(cap)) => return Ok(cap),
        (_, Named::Cap(_)) => return Err(refused("that names no piece and no place")),
        (Kind::Cell | Kind::Cap, _) => return Err(refused("that names no cell: click a sticker of the cell")),
        (_, Named::Piece(id) | Named::Place(id)) => id,
    };
    let found = kernel.positions(state, &[i64::from(id)]).map_err(|error| refused(error.to_string()))?;
    let found = found.first().ok_or_else(|| refused("the piece is not known"))?;
    let parted = || refused("no one place holds that piece now");
    match (kind, named) {
        (Kind::Piece, Named::Piece(_)) | (Kind::Place, Named::Place(_)) => Ok(id),
        (Kind::Orbit, _) => u32::try_from(found.orbit).map_err(|_| refused("a cell's centre is in no orbit")),
        _ if old.is_some() => Err(refused(old.unwrap_or_default())),
        (Kind::Place, _) => found.position.map(|at| at as u32).ok_or_else(parted),
        _ => {
            let mut held = found.home.iter().map(|&slot| piece_of(state.labels()[slot as usize] as usize));
            held.next().filter(|first| held.all(|piece| piece == *first)).ok_or_else(parted)
        }
    }
}

/// The active program of `row`, or why there is none.
fn active<'a>(programs: &'a Programs, row: &str) -> Result<&'a Installed, Failure> {
    let gone = || refused(format!("{} is not active any more", name(row)));
    programs.installed.get(row).ok_or_else(gone)
}

/// The controls of the script `row` show `values` from now on, one for each of its parameters, or none where none is set. A wait of
/// the script for a click ends with a value that is set. With `run` they are the inputs of the run that the caller asks for directly
/// after it, whatever waited, and the answer is `ready`. That is refused for a script that does more than read, while a run of it is
/// on its way and while a value is missing.
pub(crate) fn hold(turns: &mut Turns, row: &str, values: &[Option<i64>], run: bool) -> Result<Json, Failure> {
    let live = rows(turns);
    let programs = &mut turns.programs;
    let program = active(programs, row)?.clone();
    if program.wants.is_empty() {
        return Err(refused(program.unfilled.unwrap_or_else(|| format!("{} takes no inputs", name(row)))));
    }
    let fits = |(want, value): (&Want, &Option<i64>)| value.is_none_or(|value| want.kind.holds(value));
    if values.len() != program.wants.len() || !program.wants.iter().zip(values).all(fits) {
        return Err((M6H_E_INVALID_ARGUMENT, format!("these are no inputs of {}", name(row))));
    }
    let hold = programs.inputs.controls(row, &program);
    let other: Vec<usize> = (0..values.len()).filter(|&at| hold.values[at] != values[at]).collect();
    for &at in &other {
        (hold.values[at], hold.set[at]) = (values[at], values[at].is_some());
    }
    // The newest wish of the solver takes the place of what waited: a run with all its inputs, or the value that the wait is for,
    // which needs no click any more. Any other value goes to the script that waits, and the click still comes to it.
    let runs = run && values.iter().all(Option::is_some);
    let over = |asking: &mut Asking| {
        asking.next().is_some() && (runs || asking.row == row && asking.at().is_some_and(|at| other.contains(&at)))
    };
    let over = programs.inputs.asking.take_if(over).is_some();
    if let Some(asking) = programs.inputs.asking.as_mut().filter(|asking| asking.row == row && asking.by == By::Run) {
        if asking.next().is_some() {
            let asked = asking.at();
            for &at in &other {
                asking.values[at] = values[at];
            }
            if asking.at() != asked {
                asking.number = number();
            }
        }
    }
    if over || !other.is_empty() {
        programs.views.changed();
    }
    if !run {
        return Ok(answer(row, false));
    }
    if let Some(why) = program.held_back() {
        return Err(refused(why));
    }
    if let Some(missing) = program.wants.iter().zip(values).find(|(_, value)| value.is_none()) {
        return Err(refused(format!("{} is not set yet", missing.0.name)));
    }
    if live.iter().any(|one| one == row) || programs.inputs.asking.is_some() {
        return Err((M6H_E_UNAVAILABLE, ON_ITS_WAY.to_owned()));
    }
    programs.inputs.asking = Some(Asking::of(row, &program, values.to_vec(), By::Control));
    Ok(answer(row, true))
}

/// The next click fills the control `at` of the script `row`. It takes the place of what waited.
pub(crate) fn pick(turns: &mut Turns, row: &str, at: usize) -> Result<Json, Failure> {
    let jumbled = !matches!(turns.head().map_err(refused)?, Head::Retained(_));
    let programs = &mut turns.programs;
    let program = active(programs, row)?;
    if !program.wants.get(at).is_some_and(|want| want.kind.clicked()) {
        return Err((M6H_E_INVALID_ARGUMENT, format!("no click gives {} that input", name(row))));
    }
    if jumbled {
        return Err(refused(JUMBLED));
    }
    if programs.inputs.asking.as_ref().is_some_and(|asking| asking.next().is_none()) {
        return Err(refused(ON_ITS_WAY));
    }
    programs.inputs.asking = Some(Asking::of(row, program, vec![None; program.wants.len()], By::Pick(at)));
    programs.views.changed();
    Ok(answer(row, false))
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
    let program = active(programs, &row)?;
    if live.contains(&row) || programs.inputs.asking.is_some() {
        return Err(refused(ON_ITS_WAY));
    }
    let kept = programs.inputs.kept(&row, program).filter(|kept| !kept.is_empty()).cloned();
    let asking = kept.map(|values| Asking::of(&row, program, values.into_iter().map(Some).collect(), By::Run));
    programs.inputs.asking = asking;
    Ok(answer(&row, true))
}

/// Ends the wait `number`, or whatever there is with 0. `last` only takes back its last input, whose run did not start: the
/// script waits for that one again.
pub(crate) fn leave(turns: &mut Turns, number: u64, last: bool) {
    let programs = &mut turns.programs;
    let Some(asking) = programs.inputs.asking.as_mut().filter(|asking| number == 0 || asking.number == number) else {
        return;
    };
    let back = asking.clicked.last().copied().filter(|_| last && asking.next().is_none() && asking.job.is_none());
    if let Some(at) = back {
        asking.clicked.pop();
        asking.values[at] = None;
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
                ("given", filled_json(&asking.given())),
            ]))
        });
        let again = self.inputs.last.as_ref().and_then(|row| {
            let program = self.installed.get(row)?;
            let given = self.inputs.kept(row, program).map(|values| named(&program.wants, values)).unwrap_or_default();
            Some(json::object([("row", text(row.clone())), ("given", filled_json(&given))]))
        });
        [asks, again].map(|part| part.unwrap_or(Json::Null))
    }

    /// Why the drawing of `row` with the inputs `given` is not of what the controls show, or `None`.
    pub(crate) fn others(&self, row: &str, given: &Filled) -> Option<String> {
        self.inputs.others(row, given)
    }

    /// `inputs` of the panel's answer: the controls of each active script that has parameters, in the order of the rows.
    pub(crate) fn controls_answer(&self) -> Json {
        let optional = |value: Option<i64>| value.map_or(Json::Null, Json::Int);
        let some = |words: Option<String>| words.map_or(Json::Null, Json::String);
        let with = self.installed.iter().filter(|(_, program)| !program.wants.is_empty() || program.unfilled.is_some());
        let rows = with.map(|(row, program)| {
            let hold = self.inputs.holds.get(row).filter(|hold| hold.wants == program.wants).cloned();
            let hold = hold.unwrap_or_else(|| Hold::of(&program.wants, self.inputs.holds.get(row)));
            let params = program.wants.iter().zip(&hold.values).map(|(want, &value)| {
                let (least, most) = want.kind.bounds();
                json::object([
                    ("name", text(want.name.clone())),
                    ("kind", text(want.kind.name())),
                    ("least", optional(least)),
                    ("most", optional(most)),
                    ("value", optional(value)),
                ])
            });
            let ran = self.inputs.kept(row, program).map(|values| values.iter().map(|&value| Json::Int(value)).collect());
            json::object([
                ("row", text(row.clone())),
                ("params", Json::Array(params.collect())),
                ("ran", ran.map_or(Json::Null, Json::Array)),
                ("held_back", some(program.held_back().map(str::to_owned))),
                ("none", some(program.unfilled.clone())),
            ])
        });
        Json::Array(rows.collect())
    }
}
