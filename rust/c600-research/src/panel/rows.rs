//! The rows of the research panel and the table a research host serves them from: the eleven of the LP5 plan's section 6,
//! LP5's own block of the command table, and the two of a claim (ADR-D02.44, revision 7; the round of the ADR changes).

use c600_command::{
    code, Availability, Binding, CommandLayer, Kind, Lane, Store, Table, UndoClass, CLAIM_EDIT_ROW, CLAIM_MAKE_ROW,
};

/// The overlay module that serves the rows; each row's entry is its own ID.
pub const MODULE: &str = "research.panel";

/// LP5's block of the command table, in the H2 delta format (`c600-command-rows-delta-1`): H-08's fifth delta, which
/// `docs/progress/1.0/build_command_table.py` applies after the commit delta.
pub const DELTA: &str = include_str!("../../../../docs/progress/1.0/command-rows-research.json");

pub const INVENTORY: &str = "research.archive.inventory";
pub const CLAIMS: &str = "research.claims";
pub const REPORT: &str = "research.check.report";
pub const WORD: &str = "evidence.word";
pub const RUNS: &str = "research.runs";
pub const OBLIGATIONS: &str = "research.obligations";
pub const IMPORT: &str = "research.archive.import";
pub const CHECK: &str = "research.check.run";
pub const REPRODUCE: &str = "research.run.reproduce";
pub const BUNDLE: &str = "research.bundle.export";
pub const OBLIGATION: &str = "research.obligation.export";
/// H-08's row that makes a claim of the researcher's own.
pub const CLAIM_MAKE: &str = CLAIM_MAKE_ROW;
/// H-08's row that edits one.
pub const CLAIM_EDIT: &str = CLAIM_EDIT_ROW;

/// H-08's way to another line of the solve. A research session turns nothing and so has no other line: the command layer
/// serves the row, and the research host refuses it with `KN5:input.row_not_built`.
const LINE: &str = "session.branch.select";

/// The H-08 rows the panel shows and the research host does not serve: the way to another line, and a running job's stop.
pub const H08_ROWS: [&str; 2] = [LINE, "job.stop"];

/// One of the panel's rows as the host serves it: its kind, lane and undo class, and its arguments with their H-08
/// types. Every row takes no token, prepares no preview and has no gate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PanelRow {
    pub id: &'static str,
    pub kind: Kind,
    pub lane: Lane,
    pub undo: UndoClass,
    pub arguments: &'static [(&'static str, &'static str)],
}

const fn query(id: &'static str, arguments: &'static [(&'static str, &'static str)]) -> PanelRow {
    PanelRow { id, kind: Kind::Query, lane: Lane::None, undo: UndoClass::None, arguments }
}

const fn job(id: &'static str, kind: Kind, arguments: &'static [(&'static str, &'static str)]) -> PanelRow {
    PanelRow { id, kind, lane: Lane::Program, undo: UndoClass::None, arguments }
}

/// The panel's rows: the six reads, the five rows that import, check, reproduce and export, and the two of a claim. The
/// researcher's scripts, the palette and keys call all of them alike (ADR-D02.1).
pub const ROWS: [PanelRow; 13] = [
    query(INVENTORY, &[("manifest", "Text?"), ("stage", "Nat?")]),
    query(CLAIMS, &[("group", "Text?"), ("stage", "Nat?")]),
    query(REPORT, &[("check", "Nat"), ("run", "Text")]),
    query(WORD, &[("group", "Text")]),
    query(RUNS, &[("group", "Text?")]),
    query(OBLIGATIONS, &[("group", "Text?")]),
    job(IMPORT, Kind::File, &[("manifest", "Text"), ("members", "List<Text>")]),
    job(
        CHECK,
        Kind::Workspace,
        &[
            ("certificate", "Text"),
            ("checker", "Text"),
            ("digest", "Text"),
            ("group", "Text?"),
            ("inputs", "Map<Text,Text>"),
            ("level", "labels|poses"),
            ("puzzle", "full|jumbling"),
        ],
    ),
    job(REPRODUCE, Kind::Workspace, &[("run", "Text")]),
    job(BUNDLE, Kind::File, &[("destination", "Text"), ("records", "List<Text>")]),
    job(OBLIGATION, Kind::File, &[("destination", "Text"), ("statement", "Text")]),
    write(CLAIM_MAKE, &[("claim", "ClaimText"), ("origin", "ClaimOrigin?")]),
    write(CLAIM_EDIT, &[("claim", "ClaimRef"), ("edit", "ClaimText")]),
];

/// A row that writes one record of the researcher's own, on no lane.
const fn write(id: &'static str, arguments: &'static [(&'static str, &'static str)]) -> PanelRow {
    PanelRow { id, kind: Kind::Workspace, lane: Lane::None, undo: UndoClass::None, arguments }
}

/// The command table a research host serves the rows from: H-08 with the command layer's draft rows
/// ([`Table::with_drafts`]). H-08 holds [`DELTA`] as its fifth delta (owner, 23 November 2026, item 3.1), so every row
/// of the panel is read from H-08 as it stores it and none is added here a second time; a stored table without one
/// of them is a build error, and this panics.
pub fn table() -> Table {
    let table = Table::h08().with_drafts();
    if let Some(row) = ROWS.iter().find(|row| table.row(row.id).is_none()) {
        panic!("the stored H-08 table does not hold the panel's row `{}`", row.id);
    }
    table
}

/// KN5.6's availability table for the panel's controls: every row of the panel and the H-08 rows it invokes, bound as
/// computed arguments, since a control's arguments are the panel's selection when it is pressed. A palette reads it
/// once per generation and answers each keystroke from it with no engine call; it grants nothing. It says of each row what
/// the research host answers, also where the command layer alone would serve it ([`H08_ROWS`]).
pub fn palette<S: Store>(layer: &CommandLayer<S>) -> Availability {
    let computed = Binding::Computed;
    let ids = ROWS.iter().map(|row| row.id).chain(H08_ROWS);
    let mut table = layer.availability_table(ids.map(|id| (id, &computed)).collect::<Vec<_>>());
    table.rows.insert(Availability::key(LINE, &computed), Err(code::ROW_NOT_BUILT));
    table
}
