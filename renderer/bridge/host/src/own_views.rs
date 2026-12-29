//! The solver's own views in the window (K2, V1): a program of the solver that draws publishes one view record, and the
//! panel shows it. This module keeps the drawing on its way from the run to the panel, says when it is no longer the
//! present one, and has the panel's exports.
//!
//! - **One way in.** A drawing comes from a run of an installed program ([`crate::programs`]) and from nothing else. The
//!   run's own thread checks the record, fits it and builds its publication ([`Easel::draw`]), so "running" lasts until the
//!   drawing is complete, a stop ends that work too, and no frame waits for any of it.
//! - **A drawing is only a drawing.** The run's program gives one record, returns nothing and proposes nothing; any other
//!   run that draws is refused as a whole, so a view neither changes the puzzle nor stages a preview.
//! - **What it is of.** The drawing stands on what its run stood on: the document, session, mode, state, protection and
//!   profile. The first change of one makes it out of date for good, with the reason in words; its marks stay readable. It
//!   is gone with its session, after a reset, when its program's next run fails or draws nothing, and when a run's process
//!   is lost.
//! - **Marks.** A mark is named by the drawing's generation and its row, so a click on a drawing that was replaced reaches
//!   no mark of the new one ([`m6h_own_view_pick`]).
//! - **Marked rows as input** ([`m6h_own_view_input`]): an entry whose one parameter is a `List<Nat>` gets the rows that the
//!   solver marked, in the one run that the solver starts with them; an empty list in any other.
//! - **What a script asks for** ([`m6h_own_view_give`], [`m6h_own_view_again`]): the panel says which script waits for a
//!   piece, a place or an orbit, and hands it what the solver clicked ([`crate::programs::inputs`]).
//!
//! No call waits. While a key batch holds the session, [`m6h_own_view_status`] leaves the panel's number as it was, and the
//! other calls answer [`crate::M6H_E_UNAVAILABLE`].

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use c600_command::receipt::Revision;
use c600_command::{Error as LayerError, HistoryPosition};
use c600_display::jumble as display_jumble;
use c600_display::pick::PickBinding;
use c600_display::plan::{Mode, ObjectId, RevisionRef, SourceLink, ViewId};
use c600_display::produce::fixture_context;
use c600_display::validate::Context;
use c600_kernel::json::{self, Value as Json};
use c600_kernel::{IdentityBlock, Kernel, Snapshot};
use c600_run::interp::code::HOST_EXHAUSTED;
use c600_run::meter::code::NOT_GRANTED;
use c600_run::step::Operation;
use c600_run::value::Value;
use c600_runtime::parent::RUNTIME_LOST;

use crate::panels::layout::{fit, EncodedInk, EncodedRadius, FitBounds, PlacedMark, Viewport};
use crate::panels::pick::{resolve_selection, HitCandidate, PickStamp, SelectionOutcome, SelectionTarget};
use crate::panels::publication::{build_publication, PublicationInputs, SourceOrigin, ViewPublication};
use crate::panels::record::{
    chart_token_table, decode_sink, resolve_columns, validate, MarkKind, RefusalKind, ResolvedLink, RowStatus,
    SubjectBounds, ViewLayout, ViewRefusal,
};
use crate::programs::inputs::{self, Click, Named};
use crate::programs::Basis;
use crate::{utf8, with_host, Failure, ShellHost, M6H_E_HOST, M6H_E_INVALID_ARGUMENT, M6H_E_UNAVAILABLE};

/// The version of this module's answers.
pub const OWN_VIEWS_VERSION: i64 = 1;
/// The display view that a drawing's publication names.
const TARGET: ViewId = ViewId(1);
/// The declared size, in units, that a drawing is fitted to; the window scales it. Marks have their size in units.
const SHEET: (u32, u32, u32) = (1200, 800, 24);

/// The numbers of changes and drawings. One count for the process, so that no session's number comes back in another.
static NUMBERS: AtomicU64 = AtomicU64::new(0);

pub(crate) fn number() -> u64 {
    NUMBERS.fetch_add(1, Ordering::Relaxed) + 1
}

/// What drawing needs of the host.
#[derive(Clone)]
pub(crate) struct Easel {
    ctx: Arc<Context>,
    kernel: Arc<Kernel>,
    /// The digest of the solved state, at which a reset ends.
    solved: String,
}

/// The records that a run published as drawings: one is its drawing, and a second one ends the run.
#[derive(Default)]
pub(crate) struct Pad {
    sketch: Option<Sketch>,
    again: bool,
    /// Set with the first drawing, for the frame thread.
    published: Arc<AtomicBool>,
}

/// A published record as the run gave it, with the place in the program that published it.
struct Sketch {
    value: Value,
    bytes: Vec<u8>,
    site: Option<Operation>,
}

impl Pad {
    /// A pad that sets `published` with the first drawing that it is given.
    pub(crate) fn new(published: Arc<AtomicBool>) -> Pad {
        Pad { published, ..Pad::default() }
    }

    /// Whether `value` is a drawing.
    pub(crate) fn takes(value: &Value) -> bool {
        let Value::Record(record) = value else { return false };
        is_drawing(record.fields().iter().map(|(field, _)| field.as_str()))
    }

    pub(crate) fn keep(&mut self, value: &Value, bytes: &[u8], site: Option<&Operation>) -> Result<(), &'static str> {
        self.published.store(true, Ordering::SeqCst);
        if self.sketch.is_some() {
            self.again = true;
            return Err(HOST_EXHAUSTED);
        }
        self.sketch = Some(Sketch { value: value.clone(), bytes: bytes.to_vec(), site: site.cloned() });
        Ok(())
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.sketch.is_none()
    }

    /// Why the run ended, when a second drawing ended it.
    pub(crate) fn refusal(&self) -> Option<LayerError> {
        self.again.then(|| LayerError::new(HOST_EXHAUSTED, "one run draws one view, and this one published a second"))
    }
}

/// What a drawing says of the program that made it.
pub(crate) struct Maker<'a> {
    pub(crate) module: &'a str,
    pub(crate) entry: &'a str,
    pub(crate) author: &'static str,
    pub(crate) text: &'a [u8],
}

/// A complete drawing, as its run's thread built it.
pub(crate) struct Drawn {
    view: ViewPublication,
    source: Vec<u8>,
    /// What the panel draws, as [`m6h_own_view_drawing`] answers it.
    answer: String,
}

impl Easel {
    pub(crate) fn of(shell: &ShellHost) -> Easel {
        // The panel draws the plan itself, so the core's report of what it supports says nothing about it.
        let mut ctx = fixture_context(&shell.geometry, shell.host.ctx.limits.clone());
        ctx.tokens = chart_token_table();
        Easel { ctx: Arc::new(ctx), kernel: shell.kernel.clone(), solved: shell.kernel.solved().digest().to_owned() }
    }

    /// Checks the run's drawing and builds all that the panel shows of it. `stopped` is asked between the steps.
    /// `jumbled_identity` is `Some` when the run read a jumbled solve, binding the publication to `Mode::JumbleOn` and
    /// that solve's exact model/menu identity and state digest.
    pub(crate) fn draw(
        &self,
        pad: Pad,
        maker: &Maker<'_>,
        (revision, state): (&Revision, &Snapshot),
        jumbled_identity: Option<&IdentityBlock>,
        stopped: impl Fn() -> bool,
    ) -> Result<Option<Drawn>, ViewRefusal> {
        let Some(Sketch { value, bytes, site }) = pad.sketch else { return Ok(None) };
        if !matches!(maker.author, "own" | "forked_built_in") {
            return Err(ViewRefusal::new(
                RefusalKind::InvalidSource,
                format!("author `{}` cannot publish a view", maker.author),
            ));
        }
        let checked = validate(decode_sink(&value, &bytes)?, &SubjectBounds::default(), &self.ctx.tokens)?;
        let resolved = resolve_columns(&checked)?;
        if jumbled_identity.is_some() && resolved.layout == ViewLayout::Puzzle {
            return Err(ViewRefusal::new(
                RefusalKind::UnknownLayout,
                "puzzle-surface marks are only available with Jumble off; use xy, caps or table on a jumbled solve",
            ));
        }
        if stopped() {
            return Ok(None);
        }
        let fitted = fit(&resolved, Viewport::new(SHEET.0, SHEET.1, SHEET.2)?)?;
        if stopped() {
            return Ok(None);
        }
        let origin = SourceOrigin::from_run_site(maker.text, maker.module, maker.entry, site.as_ref())?;
        let (mode, digest, ctx_owned);
        let ctx = if let Some(identity) = jumbled_identity {
            mode = Mode::JumbleOn;
            digest = revision.digest.clone();
            ctx_owned = Context {
                identity: identity.clone(),
                support: display_jumble::support_report(&self.ctx.limits),
                ..(*self.ctx).clone()
            };
            &ctx_owned
        } else {
            mode = Mode::JumbleOff;
            digest = state.digest().to_owned();
            &*self.ctx
        };
        let base = RevisionRef {
            session: revision.session.clone(),
            epoch: revision.epoch,
            identity: ctx.identity.clone(),
            mode,
            head: revision.state,
            state: revision.state,
            workspace: revision.workspace,
            protection: revision.protection,
            digest,
        };
        let inputs = PublicationInputs::default();
        let view = build_publication(TARGET, &base, ctx, &resolved, fitted, &origin, &inputs)?;
        let places = if view.layout().layout() == ViewLayout::Puzzle {
            puzzle_places(&self.kernel, state, view.layout().marks())?
        } else {
            Vec::new()
        };
        let answer = drawing(&view, maker, &places).canonical();
        Ok(Some(Drawn { view, source: maker.text.to_vec(), answer }))
    }
}

/// Where each mark of a `"puzzle"` drawing stands in `state`: `"piece"` follows the piece to its current position, while
/// `"place"`, `"stop"` and `"end"` stand at the named position itself.
fn puzzle_places(kernel: &Kernel, state: &Snapshot, marks: &[PlacedMark]) -> Result<Vec<Option<usize>>, ViewRefusal> {
    let moved: Vec<i64> = marks
        .iter()
        .filter(|m| m.mark == Some(MarkKind::Piece))
        .filter_map(|m| match m.link {
            Some(ResolvedLink::Piece(p)) => Some(i64::from(p)),
            _ => None,
        })
        .collect();
    let mut found = if moved.is_empty() {
        Vec::new()
    } else {
        kernel.positions(state, &moved).map_err(|e| ViewRefusal::new(RefusalKind::InvalidLink, e.message))?
    }
    .into_iter();
    Ok(marks
        .iter()
        .map(|m| match (m.mark, m.link) {
            (Some(MarkKind::Piece), Some(ResolvedLink::Piece(_))) => found.next().and_then(|pos| pos.position),
            (Some(MarkKind::Place | MarkKind::Stop | MarkKind::End), Some(ResolvedLink::Piece(p))) => Some(p as usize),
            _ => None,
        })
        .collect())
}

fn puzzle_marks_json(marks: &[PlacedMark], places: &[Option<usize>]) -> Vec<Json> {
    marks
        .iter()
        .zip(places)
        .filter_map(|(mark, &place)| {
            let ResolvedLink::Piece(piece) = mark.link? else { return None };
            Some(json::object([
                ("row", int(mark.row)),
                ("piece", Json::Int(i64::from(piece))),
                ("mark", optional(mark.mark.map(MarkKind::as_str))),
                ("place", place.map_or(Json::Null, int)),
                ("status", status(mark.status)),
                ("label", optional(mark.label.as_deref())),
            ]))
        })
        .collect()
}

fn text(value: impl Into<String>) -> Json {
    Json::String(value.into())
}

fn optional(value: Option<&str>) -> Json {
    value.map_or(Json::Null, text)
}

fn int(value: usize) -> Json {
    Json::Int(value as i64)
}

fn status(status: Option<RowStatus>) -> Json {
    optional(status.map(RowStatus::as_str))
}

/// The panel's part of `view`: every mark, edge, label and cell, and by name all that has no place in the drawing.
fn drawing(view: &ViewPublication, maker: &Maker<'_>, places: &[Option<usize>]) -> Json {
    let (layout, free) = (view.layout(), view.drawing().1);
    // The shortest text that reads back as the same binary32.
    let real = |v: f32| Json::Number(format!("{v:?}"));
    let marks = layout.marks().iter().filter_map(|mark| {
        let [x, y] = mark.position?;
        let ink = match &mark.encoding.ink {
            EncodedInk::Bucket { token, .. } => Some(token.as_str()),
            EncodedInk::Default { token } => token.as_deref(),
            EncodedInk::Missing => None,
        };
        let units = match mark.encoding.radius {
            EncodedRadius::Units(units) => Json::Int(i64::from(units)),
            EncodedRadius::Missing => Json::Null,
        };
        let anchor = mark.anchor.map_or(Json::Null, int);
        let label = optional(mark.label.as_deref());
        Some(Json::Array(vec![
            int(mark.row),
            real(x),
            real(y),
            units,
            optional(ink),
            status(mark.status),
            anchor,
            label,
        ]))
    });
    let marks =
        if layout.layout() == ViewLayout::Puzzle { puzzle_marks_json(layout.marks(), places) } else { marks.collect() };
    let edges = layout.edges().iter().map(|edge| Json::Array(vec![int(edge.from_row), int(edge.to_row)]));
    let columns = match layout.bounds() {
        FitBounds::Table { columns, .. } => Json::Array(columns.iter().map(text).collect()),
        _ => Json::Null,
    };
    let cells = layout.table_rows().iter().map(|row| {
        let cells = row.cells.iter().map(|(_, cell)| optional(cell.as_deref())).collect();
        Json::Array(vec![int(row.row), status(row.status), Json::Array(cells)])
    });
    let unplaced = free.unplaced.rows.iter();
    let unplaced =
        unplaced.map(|row| Json::Array(vec![int(row.row), status(row.status), optional(row.label.as_deref())]));
    let loose = free.unplaced.edges.iter().map(|edge| Json::Array(edge.map(int).to_vec()));
    let coverage = free.coverage.as_ref().map_or(Json::Null, |coverage| {
        json::object([("incomplete", int(coverage.incomplete_rows)), ("stated", optional(coverage.stated.as_deref()))])
    });
    let legend = layout.legend();
    let exact = |numbers: &[crate::panels::record::ExactNumber]| {
        Json::Array(numbers.iter().map(|number| text(number.display_text())).collect())
    };
    let mut out = json::object([
        ("version", Json::Int(OWN_VIEWS_VERSION)),
        ("module", text(maker.module)),
        ("entry", text(maker.entry)),
        ("author", text(maker.author)),
        ("source", text(c600_digest::sha256_hex(maker.text))),
        ("layout", text(layout.layout().as_str())),
        ("sheet", Json::Array(vec![Json::Int(SHEET.0.into()), Json::Int(SHEET.1.into())])),
        ("cell", layout.cap_cell_size().map_or(Json::Null, |[w, h]| Json::Array(vec![real(w), real(h)]))),
        ("rows", int(layout.marks().len())),
        ("marks", Json::Array(marks)),
        ("edges", Json::Array(edges.collect())),
        ("columns", columns),
        ("cells", Json::Array(cells.collect())),
        ("unplaced_rows", Json::Array(unplaced.collect())),
        ("unplaced_edges", Json::Array(loose.collect())),
        ("coverage", coverage),
        (
            "legend",
            json::object([
                ("value", text(legend.value_column.clone())),
                ("cuts", exact(&legend.cuts)),
                ("ink", Json::Array(legend.ink.iter().map(text).collect())),
                ("size", text(legend.size_column.clone())),
                ("radii", exact(&legend.radii)),
            ]),
        ),
    ]);
    if layout.layout() == ViewLayout::Puzzle {
        if let Json::Object(ref mut fields) = out {
            let base = &view.drawing().0.base;
            fields.insert("state".into(), Json::Int(base.state as i64));
            fields.insert("digest".into(), text(base.digest.clone()));
        }
    }
    out
}

/// Whether a published record with these fields is a drawing: it has a layout, and not the `op` that every change of the
/// shell has.
pub(crate) fn is_drawing<'a>(mut fields: impl Iterator<Item = &'a str> + Clone) -> bool {
    fields.clone().any(|field| field == "layout") && !fields.any(|field| field == "op")
}

/// What a run is for the panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    /// Nothing: its program is not known to draw, so it gives a word, a value or changes of the shell.
    Other,
    /// Its program draws, and there is no drawing of this run: it goes on, it was stopped, it failed, or it did something
    /// else this time.
    Draws,
    /// It drew the drawing that the panel showed from its end on.
    Drew,
}

impl Part {
    /// `view` in the answers: null, `none` or `drawn`.
    pub(crate) fn answer(self) -> Json {
        match self {
            Part::Other => Json::Null,
            Part::Draws => text("none"),
            Part::Drew => text("drawn"),
        }
    }
}

/// The drawing that the panel shows.
struct Shown {
    generation: u64,
    row: String,
    closure: String,
    basis: Basis,
    drawn: Drawn,
    /// Why it is out of date, from the first change on.
    stale: Option<LayerError>,
    /// The name of the parameter that takes marked rows, if the entry has one.
    takes: Option<String>,
}

/// The rows that the solver marked in the drawing `generation`, for one run of its program: the next one that is asked
/// for, and from then on the one of `job`.
struct Marked {
    generation: u64,
    job: Option<u64>,
    rows: Vec<u32>,
}

/// A session's own views: its [`crate::programs::Programs`] holds it, so it ends with the session.
pub(crate) struct OwnViews {
    change: u64,
    easel: Option<Easel>,
    shown: Option<Shown>,
    marked: Option<Marked>,
    /// Where the move history stood when [`OwnViews::follow`] last looked for a reset.
    seen: Option<HistoryPosition>,
}

impl OwnViews {
    pub(crate) fn new() -> OwnViews {
        OwnViews { change: number(), easel: None, shown: None, marked: None, seen: None }
    }

    pub(crate) fn has_easel(&self) -> bool {
        self.easel.is_some()
    }

    pub(crate) fn set_easel(&mut self, easel: Easel) {
        self.easel = Some(easel);
    }

    pub(crate) fn easel(&self) -> Option<Easel> {
        self.easel.clone()
    }

    /// Whether the drawing that is shown is of `row`.
    pub(crate) fn shows(&self, row: &str) -> bool {
        self.shown.as_ref().is_some_and(|shown| shown.row == row)
    }

    /// The panel has something new to read.
    pub(crate) fn changed(&mut self) {
        self.change = number();
    }

    fn clear(&mut self) {
        self.shown = None;
        // A run that has rows already is refused without their drawing, and does not go on without them.
        self.forget();
        self.changed();
    }

    /// Forgets the marked rows that no run has yet.
    fn forget(&mut self) {
        self.marked.take_if(|marked| marked.job.is_none());
    }

    /// Gives the marked rows to the run that was asked for with them, once it is among the `live` jobs, and drops them with
    /// that job, however it ended.
    pub(crate) fn bind<'a>(&mut self, mut live: impl Iterator<Item = (u64, &'a str)>) {
        let Some(marked) = &mut self.marked else { return };
        match (marked.job, &self.shown) {
            (Some(job), _) if live.any(|(id, _)| id == job) => {}
            (None, Some(shown)) => marked.job = live.find(|(_, row)| *row == shown.row).map(|(id, _)| id),
            _ => self.marked = None,
        }
    }

    /// The rows that were marked for the run of `job` at `closure`, or an empty list. The run is refused when their drawing
    /// is not the present one any more.
    pub(crate) fn input(&mut self, job: u64, closure: &str, now: &Basis) -> Result<Value, LayerError> {
        let Some(marked) = self.marked.take_if(|marked| marked.job == Some(job)) else {
            return Ok(Value::list(Vec::new()));
        };
        let same = |shown: &&Shown| (shown.generation, shown.closure.as_str()) == (marked.generation, closure);
        let shown = self.shown.as_ref().filter(same);
        let gone = || LayerError::new(NOT_GRANTED, "the rows were marked on a drawing that is no longer shown");
        let shown = shown.ok_or_else(gone)?;
        if let Some(stale) = shown.basis.changed(now, true) {
            return Err(stale);
        }
        Ok(Value::list(marked.rows.iter().map(|&row| Value::int(row)).collect()))
    }

    /// A run of `row` completed with the drawing `drawn`, or without one: then the row's earlier drawing goes.
    pub(crate) fn completed(
        &mut self,
        row: String,
        closure: &str,
        takes: Option<&str>,
        basis: &Basis,
        drawn: Option<Drawn>,
    ) {
        let Some(drawn) = drawn else {
            if self.shows(&row) {
                self.clear();
            }
            return;
        };
        self.clear();
        self.seen = Some(basis.moves());
        self.shown = Some(Shown {
            generation: self.change,
            row,
            closure: closure.to_owned(),
            basis: basis.clone(),
            drawn,
            stale: None,
            takes: takes.map(str::to_owned),
        });
    }

    /// A run of `row` failed with `error`: its earlier drawing goes, and any drawing when the process was lost.
    pub(crate) fn failed(&mut self, row: &str, error: &LayerError) {
        if self.shown.as_ref().is_some_and(|shown| shown.row == row || error.code == RUNTIME_LOST) {
            self.clear();
        }
    }

    /// Follows the drawing to the session `now`: out of date from the first change on, and gone after a reset.
    /// Only a program that read choices goes stale when choices change (`programs.rs`); one that did not keeps its drawing.
    pub(crate) fn follow(&mut self, now: &Basis) {
        let Some(shown) = &mut self.shown else { return };
        if shown.stale.is_none() {
            shown.stale = shown.basis.changed(now, true);
            if shown.stale.is_some() {
                self.change = number();
            }
        }
        // A reset is a step of the move history that ends at the solved state, also when the solve was there already. A turn
        // or an undo that ends there takes an out-of-date drawing with it.
        if self.seen.replace(now.moves()) != Some(now.moves())
            && shown.basis.mode() == now.mode()
            && (now.is_solved() || self.easel.as_ref().is_some_and(|easel| now.digest() == easel.solved))
        {
            self.clear();
        }
    }

    fn answer(&self, run: Json, [asks, again]: [Json; 2]) -> Json {
        let drawing = self.shown.as_ref().map_or(Json::Null, |shown| {
            json::object([
                ("generation", Json::Int(shown.generation as i64)),
                ("row", text(shown.row.clone())),
                ("stale", optional(shown.stale.as_ref().map(|why| why.detail.as_str()))),
                ("takes", optional(shown.takes.as_deref())),
            ])
        });
        json::object([
            ("version", Json::Int(OWN_VIEWS_VERSION)),
            ("change", Json::Int(self.change as i64)),
            ("run", run),
            ("drawing", drawing),
            ("asks", asks),
            ("again", again),
        ])
    }

    /// The drawing `generation`, if it is the one shown.
    fn of(&self, generation: u64) -> Result<&Shown, Failure> {
        let shown = self.shown.as_ref().filter(|shown| shown.generation == generation);
        shown.ok_or_else(|| (M6H_E_HOST, "that drawing is no longer shown".to_owned()))
    }

    /// What the mark of `row` in the drawing `generation` names, and why the drawing is not of `now`.
    pub(crate) fn named(&self, generation: u64, row: u32, now: &Basis) -> Result<(Named, Option<String>), Failure> {
        let shown = self.of(generation)?;
        let mark = shown.drawn.view.layout().marks().iter().find(|mark| mark.row == row as usize);
        let mark = mark.ok_or_else(|| (M6H_E_HOST, format!("the drawing has no row {row}")))?;
        let Some(ResolvedLink::Piece(id)) = mark.link else {
            return Err((M6H_E_HOST, format!("row {row} names no piece and no place")));
        };
        let stale = shown.stale.clone().or_else(|| shown.basis.changed(now, true));
        let old = stale.map(|why| format!("the drawing is out of date: {}", why.detail));
        let place = matches!(mark.mark, Some(MarkKind::Place | MarkKind::Stop | MarkKind::End));
        Ok((if place { Named::Place(id) } else { Named::Piece(id) }, old))
    }

    fn pick(&self, generation: u64, row: usize) -> Result<Json, Failure> {
        let shown = self.of(generation)?;
        let view = &shown.drawn.view;
        let binding = PickBinding {
            device_epoch: 0,
            surface: 0,
            surface_generation: 0,
            view: TARGET,
            view_generation: generation,
            publication_generation: shown.generation,
            camera: 0,
            viewport: (SHEET.0, SHEET.1),
            visibility: 0,
            interaction: 0,
            dependencies: view.validated().dependencies.clone(),
        };
        let stamp = PickStamp::from_binding(view, &binding);
        let none = || (M6H_E_HOST, format!("the drawing has no row {row}"));
        let of = view.inspections().get(row).ok_or_else(none)?;
        let hit = HitCandidate { row, instance: of.instance, node: of.node, stamp: Arc::new(stamp.clone()) };
        let selection = match resolve_selection(view, &hit, &stamp, None) {
            SelectionOutcome::Selected(selection) => selection,
            SelectionOutcome::Stale { reason, .. } | SelectionOutcome::None { reason } => {
                return Err((M6H_E_HOST, reason));
            }
        };
        let (kind, id) = match &selection.target {
            SelectionTarget::PuzzleObject(ObjectId::Cap(cap)) => ("cap", i64::from(*cap)),
            SelectionTarget::PuzzleObject(ObjectId::Piece(piece)) => ("piece", i64::from(*piece)),
            SelectionTarget::ReadOnlyStepCursor { step } => ("step", *step as i64),
            SelectionTarget::PuzzleObject(_) | SelectionTarget::ProgramRow { .. } => ("row", row as i64),
        };
        let fields = selection.inspection.exact_fields.iter();
        let fields = fields
            .map(|(name, cell)| Json::Array(vec![text(name.clone()), optional(cell.inspection_text().as_deref())]));
        Ok(json::object([
            ("version", Json::Int(OWN_VIEWS_VERSION)),
            ("generation", Json::Int(generation as i64)),
            ("row", int(row)),
            ("target", json::object([("kind", text(kind)), ("id", Json::Int(id))])),
            ("status", status(selection.inspection.status)),
            ("label", optional(selection.inspection.label.as_deref())),
            ("fields", Json::Array(fields.collect())),
            ("source", place(&selection.source, &shown.drawn.source)),
            ("attribution", text(selection.attribution.as_str())),
            ("stale", optional(shown.stale.as_ref().map(|why| why.detail.as_str()))),
        ]))
    }

    /// Keeps `rows` for the next run of the drawing's program; `live` are the rows of the jobs that were asked for already.
    fn mark(&mut self, generation: u64, live: &[String], rows: &[u32]) -> Result<(), Failure> {
        self.forget();
        if rows.is_empty() {
            return Ok(());
        }
        let shown = self.of(generation)?;
        let refused = |why: String| (M6H_E_HOST, why);
        if let Some(stale) = &shown.stale {
            return Err(refused(format!("the marked rows are of a drawing that is out of date: {}", stale.detail)));
        }
        if shown.takes.is_none() {
            return Err(refused("this program takes no marked rows".to_owned()));
        }
        if live.contains(&shown.row) {
            return Err(refused("a run of this program is on its way".to_owned()));
        }
        let count = shown.drawn.view.inspections().len();
        let distinct: std::collections::BTreeSet<_> = rows.iter().collect();
        if distinct.len() != rows.len() || rows.iter().any(|&row| row as usize >= count) {
            return Err((M6H_E_INVALID_ARGUMENT, "the marked rows are not rows of the drawing, each once".to_owned()));
        }
        self.marked = Some(Marked { generation, job: None, rows: rows.to_vec() });
        Ok(())
    }
}

/// Where `link` stands in the program's text: its first line and column (1-based, in characters), its last line, and the
/// text of the first line.
fn place(link: &SourceLink, source: &[u8]) -> Json {
    let SourceLink::Range { start, end, .. } = link else { return Json::Null };
    let Some(whole) = std::str::from_utf8(source).ok() else { return Json::Null };
    let (Some(head), Some(body)) = (whole.get(..*start as usize), whole.get(..*end as usize)) else {
        return Json::Null;
    };
    let line = head.matches('\n').count();
    let column = head.rsplit('\n').next().map_or(0, |part| part.chars().count());
    json::object([
        ("line", int(line + 1)),
        ("column", int(column + 1)),
        ("last", int(body.matches('\n').count() + 1)),
        ("text", optional(whole.lines().nth(line).map(str::trim))),
    ])
}

/// The open session's own views; none while a key batch holds the session or without one.
fn views(shell: &mut ShellHost) -> Result<&mut OwnViews, Failure> {
    let turns = shell.turns.as_mut();
    turns.map(|turns| &mut turns.programs.views).ok_or_else(|| {
        let why = if shell.keys.flying() { "the keys on their way hold the session" } else { "no session is open" };
        (M6H_E_UNAVAILABLE, why.to_owned())
    })
}

/// Whether the panel has something new to read: `*change` gets a number that differs from every earlier one after each
/// change, and 0 without a session. While a key batch holds the session `*change` stays as it is. Cheap enough for every
/// frame; it waits for nothing.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `change` points to a writable number.
#[no_mangle]
pub unsafe extern "C" fn m6h_own_view_status(handle: *mut ShellHost, change: *mut u64) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let change = change.as_mut().ok_or((M6H_E_INVALID_ARGUMENT, "a null change number".to_owned()))?;
            match &shell.turns {
                Some(turns) => *change = turns.programs.views.change,
                None if shell.keys.flying() => {}
                None => *change = 0,
            }
            Ok(())
        })
    }
}

/// What the panel says: [`crate::m6h_answer`] gives `{"version", "change", "run", "drawing", "asks", "again"}`.
///
/// - `run` is the newest run of a program, as [`crate::programs::m6h_program_result`] has it; its `view` says what
///   the run is for the panel. Null before the first.
/// - `drawing` is `{"generation", "row", "stale", "takes"}` or null: the number that names the drawing, the row that ran,
///   why the drawing is out of date or null, and the name of the parameter that takes marked rows or null.
/// - `asks` is the script that waits for a click, `{"number", "row", "name", "kind", "given"}`, or null: the name of the
///   parameter that the click fills, `piece`, `place` or `orbit`, and the inputs that it has, as `[name, number]`.
/// - `again` is the script that ran last with the inputs that are kept for it, `{"row", "given"}`, or null.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_own_view_read(handle: *mut ShellHost) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            views(shell)?;
            let programs = &shell.turns()?.programs;
            let answer = programs.views.answer(programs.run_answer(), programs.asks_answer()).canonical();
            shell.answer = answer;
            Ok(())
        })
    }
}

/// The drawing `generation`; [`M6H_E_HOST`] when it is no longer the one shown. [`crate::m6h_answer`] gives `{"version",
/// "module", "entry", "author", "source", "layout", "sheet", "cell", "rows", "marks", "edges", "columns", "cells",
/// "unplaced_rows", "unplaced_edges", "coverage", "legend"}`:
///
/// - `source` is the SHA-256 of the text of the run that drew it: another version of the module did not;
/// - `sheet` is the size in units that the drawing is fitted to, `cell` a cap's cell in parts of the sheet (`caps` only)
///   and `rows` how many rows the record has;
/// - `marks` holds `[row, x, y, radius units, ink token, status, anchor, label]` for each row with a position, in the
///   record's order, which is the order to draw them in: x and y in parts of the sheet, y upward, and null for what the row
///   does not have. `anchor` is the last complete row before an incomplete one, whose mark has that row's position;
/// - `edges` holds `[row, row]` between rows with a position;
/// - `columns` and `cells` (`[row, status, [text, ...]]`) are those of a `table`;
/// - `unplaced_rows` (`[row, status, label]`) and `unplaced_edges` (`[row, row]`) are all that has no place in the drawing,
///   and `coverage` is `{"incomplete", "stated"}` when a row is incomplete, else null.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_own_view_drawing(handle: *mut ShellHost, generation: u64) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let answer = views(shell)?.of(generation)?.drawn.answer.clone();
            shell.answer = answer;
            Ok(())
        })
    }
}

/// What the mark of `row` in the drawing `generation` is; [`M6H_E_HOST`] when that drawing is no longer the one shown. It
/// reads only. [`crate::m6h_answer`] gives `{"version", "generation", "row", "target", "status", "label", "fields",
/// "source", "attribution", "stale"}`: `target` is `{"kind", "id"}` with `piece`, `cap`, `step` or `row`; `fields` holds
/// the record's `[name, exact text]`; `source` is `{"line", "column", "last", "text"}`, the place in the program that
/// published the drawing, or null; `attribution` says whether that place ran (`executed_site`) or is only the entry's
/// declaration.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_own_view_pick(handle: *mut ShellHost, generation: u64, row: u32) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let answer = views(shell)?.pick(generation, row as usize)?.canonical();
            shell.answer = answer;
            Ok(())
        })
    }
}

/// Keeps the `count` rows that the solver marked in the drawing `generation` for the run of its program that is asked for
/// next, directly after this call; `count` 0 forgets them, which a caller does when that run was refused. The run gets them
/// only when nothing that the drawing stands on has changed by then; else it fails with the reason. No other run gets them,
/// however that one ends. A drawing that is out of date or replaced, a program without a parameter for the rows and one
/// with a run on its way answer [`M6H_E_HOST`] with the reason, and nothing is kept.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `rows` is null with `count` 0 or points to `count` numbers.
#[no_mangle]
pub unsafe extern "C" fn m6h_own_view_input(
    handle: *mut ShellHost,
    generation: u64,
    rows: *const u32,
    count: usize,
) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            if rows.is_null() && count > 0 {
                return Err((M6H_E_INVALID_ARGUMENT, "null rows".to_owned()));
            }
            let rows = if count == 0 { &[] } else { std::slice::from_raw_parts(rows, count) };
            views(shell)?;
            let turns = shell.turns()?;
            let live: Vec<_> = turns.live_jobs().into_iter().filter_map(|job| job.row).collect();
            turns.programs.views.mark(generation, &live, rows)
        })
    }
}

/// Gives the script that waits under `number` its next input: the piece `id` of a sticker that the solver clicked in the
/// picture of the engine revision `revision`, or with a `drawing` what the mark of its row `id` names. A parameter for a
/// place gets where that piece stands now, and one for an orbit its orbit. [`crate::m6h_answer`] gives `{"version", "row",
/// "ready"}`: when `ready`, the caller invokes `row` directly after this call, and that run alone has the inputs; else the
/// script waits for the next one under another number. [`M6H_E_HOST`] with the reason leaves the wait as it was.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_own_view_give(
    handle: *mut ShellHost,
    number: u64,
    drawing: u64,
    id: u32,
    revision: u64,
) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            views(shell)?;
            shell.turns()?;
            let current = revision == shell.revision && revision == shell.assigned;
            let click = match drawing {
                0 => Click::Picture { piece: id, current },
                generation => Click::Drawing { generation, row: id },
            };
            let ShellHost { turns, geometry, kernel, .. } = &mut *shell;
            let turns = turns.as_mut().ok_or_else(|| (M6H_E_UNAVAILABLE, "no session is open".to_owned()))?;
            let pieces = geometry.slot_piece.bytes.as_chunks::<4>().0;
            let piece_of = |slot: usize| u32::from_le_bytes(pieces[slot]);
            let answer = inputs::give(turns, number, click, (kernel, piece_of))?;
            shell.answer = answer.canonical();
            Ok(())
        })
    }
}

/// Makes the inputs of the last run of `row` those of its next run, which the caller asks for directly after this call; an
/// empty `row` is the script that ran last. [`crate::m6h_answer`] gives `{"version", "row", "ready"}`. A script that asks
/// for something else by now gets none of them, and its run asks. [`M6H_E_HOST`] with the reason when none has run in this
/// session, while one waits for a click, and while a run of the script is on its way.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `row` is null with length 0 or points to its readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_own_view_again(handle: *mut ShellHost, row: *const u8, row_len: usize) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let row = if row_len == 0 { "" } else { utf8(row, row_len, "row")? };
            views(shell)?;
            let answer = inputs::again(shell.turns()?, row)?;
            shell.answer = answer.canonical();
            Ok(())
        })
    }
}

/// Ends the wait `number`, or with 0 whatever waits or has its inputs and did not start; without one it does nothing. With
/// `last` not 0, a script whose run was refused after its last click goes on to wait for that input.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_own_view_leave(handle: *mut ShellHost, number: u64, last: u32) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            views(shell)?;
            inputs::leave(shell.turns()?, number, last != 0);
            Ok(())
        })
    }
}
