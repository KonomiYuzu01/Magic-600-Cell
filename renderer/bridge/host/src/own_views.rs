//! The solver's own views in the window (K2, V1): a program of the solver that draws publishes one view record, and the
//! panel shows it. This module keeps the drawing on its way from the run to the panel, says when it is no longer the
//! present one, and has the panel's exports.
//!
//! - **One way in.** A drawing comes from a run of an installed program ([`crate::programs`]) and from nothing else. The
//!   run's own thread checks the record, fits it and builds its publication ([`Easel::draw`]), so "running" lasts until the
//!   drawing is complete, a stop ends that work too, and no frame waits for any of it.
//! - **A drawing is only a drawing.** The run's program gives one record, returns nothing and proposes nothing; any other
//!   run that draws is refused as a whole, so a view neither changes the puzzle nor stages a preview. No mark or
//!   link of another author's names a piece or a place, in any layout.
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

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use c600_command::journal::event_order;
use c600_command::layer::{run_is_stale, JUMBLE_ON_MODE};
use c600_command::receipt::{code as cmd_code, Revision};
use c600_command::{
    Actions, Error as LayerError, ExpectedKind, HistoryPosition, Object as CmdObject, Position, TransactionKind,
};
use c600_digest::{sha256, sha256_hex};
use c600_display::jumble as display_jumble;
use c600_display::pick::PickBinding;
use c600_display::plan::{Mode, ObjectId, RevisionRef, SourceLink, ViewId};
use c600_display::produce::fixture_context;
use c600_display::validate::Context;
use c600_jumble::model::NP;
use c600_jumble::q5::{matrix_compact, transpose};
use c600_jumble::rotation;
use c600_jumble::state::{State as JumbleState, Status as JumbleStatus};
use c600_jumble::twist::Twist;
use c600_kernel::json::{self, Value as Json};
use c600_kernel::{IdentityBlock, Kernel, Snapshot};
use c600_names::{Names, Object as NameObject};
use c600_run::interp::code::HOST_EXHAUSTED;
use c600_run::meter::code::{CANCELLED_BY_USER, NOT_GRANTED};
use c600_run::step::Operation;
use c600_run::value::Value;
use c600_runtime::parent::RUNTIME_LOST;

use crate::panels::layout::{fit, EncodedInk, EncodedRadius, FitBounds, PlacedMark, Viewport};
use crate::panels::pick::{resolve_selection, HitCandidate, PickStamp, SelectionOutcome, SelectionTarget};
use crate::panels::pose_input::{
    compute_tree, CancelPhase, PoseInputRefusal, PoseTreeAnswer, PoseTreeJobs, PoseTreeRequest, TreeFactor,
    MAX_DISTINCT_POSES, MAX_PREFIXES,
};
use crate::panels::publication::{build_publication, PublicationInputs, SourceOrigin, ViewPublication};
use crate::panels::record::{
    chart_token_table, decode_sink, resolve_columns, validate, MarkKind, RefusalKind, ResolvedLink, RowStatus,
    SubjectBounds, ViewLayout, ViewRefusal, RECORD_FIELDS,
};
use crate::programs::inputs::{self, Click, Filled, Named};
use crate::programs::Basis;
use crate::results::{JobRow, M6H_JOB_VIEW};
use crate::turns::Turns;
use crate::view::{Record as ViewRecord, RECORDS as VIEW_RECORDS, SUPERSEDED};
use crate::{
    utf8, with_host, Failure, ShellHost, WorkerWatch, M6H_E_HOST, M6H_E_INVALID_ARGUMENT, M6H_E_UNAVAILABLE,
    M6H_VIEW_KIND_RUN, M6H_VIEW_STATUS_PENDING, M6H_VIEW_STATUS_PUBLISHED, M6H_VIEW_STATUS_REFUSED,
};

/// The row ID of the built-in pose-tree view.
pub const POSE_TREE_ROW: &str = "jumble.pose_tree";
/// The author label of the program's own views (never a script's).
pub const PROGRAM_AUTHOR: &str = "program";
/// Why a drawing of another author is not shown (owner, 1 January 2027).
const FOREIGN_PIECE: &str = "A drawing of another author names no piece.";
const POSE_TREE_STALE: &str = "the tree is of an earlier state; ask again";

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
    /// The refusal of a published value that is neither a drawing nor a change of the shell.
    stray: Option<LayerError>,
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

    /// Notes why `value`, whose refusal with `code` ends the run, is no drawing. A record with an `op` was no try at one.
    pub(crate) fn stray(&mut self, value: &Value, bytes: &[u8], code: &'static str) {
        if matches!(value, Value::Record(record) if record.fields().iter().any(|(field, _)| field.as_str() == "op")) {
            return;
        }
        self.stray = decode_sink(value, bytes).err().map(|refusal| LayerError::new(code, malformed(&refusal)));
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.sketch.is_none()
    }

    /// Why the run ended, when a second drawing or a value that is none ended it.
    pub(crate) fn refusal(&self) -> Option<LayerError> {
        if self.again {
            return Some(LayerError::new(HOST_EXHAUSTED, "one run draws one view, and this one published a second"));
        }
        self.stray.clone()
    }
}

/// Why a published value has not the form of a drawing, in words. A missing or unknown field and one of another type are
/// said with the fields that a drawing has; any other refusal says it by itself.
fn malformed(refusal: &ViewRefusal) -> String {
    let what = match (&refusal.kind, refusal.field.as_deref(), refusal.row) {
        (RefusalKind::InvalidType, None, _) => "a drawing is one record".to_owned(),
        (RefusalKind::MissingField, Some(field), None) => format!("the drawing's field `{field}` is missing"),
        (RefusalKind::UnknownField, Some(field), None) => format!("a drawing has no field `{field}`"),
        (RefusalKind::InvalidType, Some(field), None) => {
            let wanted = match field {
                "cuts" | "radii" => "a list of exact numbers",
                "edges" => "a list of pairs of row numbers",
                "ink" => "a list of texts",
                "rows" => "a list of records",
                "v" => "the number 1",
                _ => "a text",
            };
            format!("the drawing's field `{field}` must be {wanted}")
        }
        (RefusalKind::InvalidType, Some(field), Some(row)) => {
            format!("in `{field}` at row {row}: {}", refusal.message)
        }
        _ => return refusal.to_string(),
    };
    let (last, others) = RECORD_FIELDS.split_last().expect("the fields of a drawing");
    format!("{what}. A drawing has the fields {} and {last}.", others.join(", "))
}

impl From<ViewRefusal> for LayerError {
    fn from(refusal: ViewRefusal) -> LayerError {
        LayerError::new(refusal.code, refusal.to_string())
    }
}

/// What a drawing says of the program that made it.
pub(crate) struct Maker<'a> {
    pub(crate) module: &'a str,
    pub(crate) entry: &'a str,
    pub(crate) author: &'static str,
    pub(crate) text: &'a [u8],
    /// The texts of the program's other modules.
    pub(crate) imports: Vec<&'a [u8]>,
}

/// A complete drawing, as its run's thread built it.
pub(crate) struct Drawn {
    view: ViewPublication,
    source: Vec<u8>,
    /// What the panel draws, as [`m6h_own_view_drawing`] answers it.
    answer: String,
    /// The written piece name for a built-in pose tree (`None` for a script's drawing).
    piece_name: Option<String>,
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
    ) -> Result<Option<Drawn>, LayerError> {
        let Some(Sketch { value, bytes, site }) = pad.sketch else { return Ok(None) };
        if !matches!(maker.author, "own" | "forked_built_in" | "imported") {
            return Err(ViewRefusal::new(
                RefusalKind::InvalidSource,
                format!("author `{}` cannot publish a view", maker.author),
            )
            .into());
        }
        let record =
            decode_sink(&value, &bytes).map_err(|refusal| LayerError::new(refusal.code, malformed(&refusal)))?;
        let checked = validate(record, &SubjectBounds::default(), &self.ctx.tokens)?;
        let resolved = resolve_columns(&checked)?;
        // A place, a stop and an end are named by a piece too: the one that is at home there.
        let named = resolved.rows().iter().any(|row| matches!(row.link(), Some(ResolvedLink::Piece(_))));
        if named && maker.author == "imported" {
            return Err(LayerError::new(NOT_GRANTED, FOREIGN_PIECE));
        }
        if jumbled_identity.is_some() && resolved.layout == ViewLayout::Puzzle {
            return Err(ViewRefusal::new(
                RefusalKind::UnknownLayout,
                "puzzle-surface marks are only available with Jumble off; use xy, caps or table on a jumbled solve",
            )
            .into());
        }
        if stopped() {
            return Ok(None);
        }
        let fitted = fit(&resolved, Viewport::new(SHEET.0, SHEET.1, SHEET.2)?)?;
        if stopped() {
            return Ok(None);
        }
        // A drawing links to the solver's text, so one that an imported function made links to the entry that called it.
        let site = site.as_ref().filter(|site| site.module == maker.module);
        let origin = SourceOrigin::from_run_with(maker.text, &maker.imports, maker.module, maker.entry, site)?;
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
        Ok(Some(Drawn { view, source: maker.text.to_vec(), answer, piece_name: None }))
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

enum ShownBasis {
    Script(Basis),
    PoseTree { opening: String, revision: Revision },
}

struct TreeRun {
    job: u64,
    status: &'static str,
    part: Part,
    code: Option<String>,
    detail: Option<String>,
}

impl TreeRun {
    fn json(&self) -> Json {
        json::object([
            ("job", Json::Int(self.job as i64)),
            ("row", text(POSE_TREE_ROW)),
            ("status", text(self.status)),
            ("view", self.part.answer()),
            ("code", optional(self.code.as_deref())),
            ("detail", optional(self.detail.as_deref())),
        ])
    }
}

/// The drawing that the panel shows.
struct Shown {
    generation: u64,
    row: String,
    closure: String,
    basis: ShownBasis,
    drawn: Drawn,
    /// Why it is out of date, from the first change on.
    stale: Option<LayerError>,
    /// The name of the parameter that takes marked rows, if the entry has one.
    takes: Option<String>,
    /// The inputs of the run that drew it.
    given: Filled,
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
    tree_run: Option<TreeRun>,
    latest_is_tree: bool,
    script_job_at_tree: Option<i64>,
}

impl OwnViews {
    pub(crate) fn new() -> OwnViews {
        OwnViews {
            change: number(),
            easel: None,
            shown: None,
            marked: None,
            seen: None,
            tree_run: None,
            latest_is_tree: false,
            script_job_at_tree: None,
        }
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
        let ShownBasis::Script(basis) = &shown.basis else {
            return Err(LayerError::new(NOT_GRANTED, "this is the program's own view, not a script"));
        };
        if let Some(stale) = basis.changed(now, true) {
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
        (basis, given): (&Basis, &Filled),
        drawn: Option<Drawn>,
    ) {
        let Some(drawn) = drawn else {
            // A run that drew nothing, of a row that the panel does not show, is nothing to a tree there or on its way.
            if self.shows(&row) {
                self.latest_is_tree = false;
                self.clear();
            }
            return;
        };
        self.latest_is_tree = false;
        self.clear();
        self.seen = Some(basis.moves());
        self.shown = Some(Shown {
            generation: self.change,
            row,
            closure: closure.to_owned(),
            basis: ShownBasis::Script(basis.clone()),
            drawn,
            stale: None,
            takes: takes.map(str::to_owned),
            given: given.clone(),
        });
    }

    /// A run of `row` failed with `error`: its earlier drawing goes, and any drawing when the process was lost.
    pub(crate) fn failed(&mut self, row: &str, error: &LayerError) {
        if self.shown.as_ref().is_some_and(|shown| shown.row == row || error.code == RUNTIME_LOST) {
            self.latest_is_tree = false;
            self.clear();
        }
    }

    fn pose_tree_started(&mut self, job: u64, script_job: Option<i64>) {
        self.tree_run = Some(TreeRun { job, status: "running", part: Part::Draws, code: None, detail: None });
        (self.latest_is_tree, self.script_job_at_tree) = (true, script_job);
        self.changed();
    }

    fn pose_tree_drawn(&mut self, job: u64, opening: String, revision: Revision, moves: HistoryPosition, drawn: Drawn) {
        self.clear();
        self.seen = Some(moves);
        self.shown = Some(Shown {
            generation: self.change,
            row: POSE_TREE_ROW.to_owned(),
            closure: String::new(),
            basis: ShownBasis::PoseTree { opening, revision },
            drawn,
            stale: None,
            takes: None,
            given: Filled::new(),
        });
        self.tree_run = Some(TreeRun { job, status: "completed", part: Part::Drew, code: None, detail: None });
        self.latest_is_tree = true;
    }

    fn pose_tree_ended(&mut self, job: u64, status: &'static str, code: Option<String>, detail: Option<String>) {
        if status == "failed" && self.shows(POSE_TREE_ROW) { self.clear(); }
        self.tree_run = Some(TreeRun { job, status, part: Part::Draws, code, detail });
        self.latest_is_tree = true;
        self.changed();
    }

    /// Follows the drawing to the session `now`: out of date from the first change on, and gone after a reset.
    /// Only a program that read choices goes stale when choices change (`programs.rs`); one that did not keeps its drawing.
    pub(crate) fn follow(&mut self, now: &Basis) {
        let Some(shown) = &mut self.shown else { return };
        let same_mode = match &shown.basis {
            ShownBasis::Script(basis) => {
                if shown.stale.is_none() {
                    shown.stale = basis.changed(now, true);
                    if shown.stale.is_some() {
                        self.change = number();
                    }
                }
                basis.mode() == now.mode()
            }
            ShownBasis::PoseTree { revision, .. } => {
                if shown.stale.is_none() && (revision.digest != now.digest() || revision.mode != now.mode()) {
                    shown.stale = Some(LayerError::new(cmd_code::REVISION_CHANGED, POSE_TREE_STALE));
                    self.change = number();
                }
                revision.mode == now.mode()
            }
        };
        // A reset is a step of the move history that ends at the solved state, also when the solve was there already. A turn
        // or an undo that ends there takes an out-of-date drawing with it.
        if self.seen.replace(now.moves()) != Some(now.moves())
            && same_mode
            && (now.is_solved() || self.easel.as_ref().is_some_and(|easel| now.digest() == easel.solved))
        {
            self.clear();
        }
    }

    fn follow_pose_tree(&mut self, opening: &str, pos: &Position, solved: bool) {
        let Some(shown) = &mut self.shown else { return };
        let ShownBasis::PoseTree { opening: shown_opening, revision } = &shown.basis else { return };
        if shown_opening != opening {
            self.clear();
            return;
        }
        if shown.stale.is_none() {
            shown.stale = pose_tree_stale(revision, &pos.revision);
            if shown.stale.is_some() {
                self.change = number();
            }
        }
        if self.seen.replace(pos.moves) != Some(pos.moves) && revision.mode == pos.revision.mode && solved {
            self.clear();
        }
    }

    /// Whether the newest run of a script, `run`, began after the last tree was asked for and is one for the panel.
    fn script_since_tree(&self, run: &Json) -> bool {
        run.get("job").and_then(Json::as_i64) != self.script_job_at_tree
            && run.get("view").is_some_and(|view| *view != Json::Null)
    }

    fn marked_row(&self) -> Option<&str> {
        self.marked.as_ref()?;
        self.shown.as_ref().map(|s| s.row.as_str())
    }

    /// `others` says of the drawing's row and inputs why the script's controls show another picture by now.
    fn answer(
        &self,
        run: Json,
        [asks, again]: [Json; 2],
        inputs: Json,
        others: impl Fn(&str, &Filled) -> Option<String>,
    ) -> Json {
        let tree = self.tree_run.as_ref().filter(|_| self.latest_is_tree && !self.script_since_tree(&run));
        let run = tree.map_or(run, TreeRun::json);
        let drawing = self.shown.as_ref().map_or(Json::Null, |shown| {
            let stale = shown.stale.as_ref().map(|why| why.detail.clone());
            let stale = stale.or_else(|| others(&shown.row, &shown.given));
            json::object([
                ("generation", Json::Int(shown.generation as i64)),
                ("row", text(shown.row.clone())),
                ("stale", optional(stale.as_deref())),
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
            ("inputs", inputs),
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
        let ShownBasis::Script(basis) = &shown.basis else {
            return Err((M6H_E_HOST, "a pick on a pose tree only inspects".to_owned()));
        };
        let mark = shown.drawn.view.layout().marks().iter().find(|mark| mark.row == row as usize);
        let mark = mark.ok_or_else(|| (M6H_E_HOST, format!("the drawing has no row {row}")))?;
        let id = match mark.link {
            Some(ResolvedLink::Piece(id)) => id,
            Some(ResolvedLink::Cap(cap)) => return Ok((Named::Cap(cap), None)),
            _ => return Err((M6H_E_HOST, format!("row {row} names no piece and no place"))),
        };
        let stale = shown.stale.clone().or_else(|| basis.changed(now, true));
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
        let mut out = json::object([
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
        ]);
        if let (Json::Object(fields), Some(name)) = (&mut out, &shown.drawn.piece_name) {
            fields.insert("piece_name".into(), text(name.clone()));
        }
        Ok(out)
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
        let busy = shell.keys.long().map(|long| long.refusal());
        let why = if shell.keys.flying() { "the keys on their way hold the session" } else { "no session is open" };
        (M6H_E_UNAVAILABLE, busy.unwrap_or_else(|| why.to_owned()))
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
            shell.poll_pose_trees();
            match &shell.turns {
                Some(turns) => *change = turns.programs.views.change,
                None if shell.keys.flying() => {}
                None => *change = 0,
            }
            Ok(())
        })
    }
}

/// What the panel says: [`crate::m6h_answer`] gives `{"version", "change", "run", "drawing", "asks", "again", "inputs"}`.
///
/// - `run` is the newest run of a program, as [`crate::programs::m6h_program_result`] has it; its `view` says what
///   the run is for the panel. Null before the first.
/// - `drawing` is `{"generation", "row", "stale", "takes"}` or null: the number that names the drawing, the row that ran,
///   why the drawing is out of date, or not of the inputs that the script's controls show, or null, and the name of the
///   parameter that takes marked rows or null.
/// - `asks` is the script that waits for a click, `{"number", "row", "name", "kind", "given"}`, or null: the name of the
///   parameter that the click fills, `piece`, `place`, `orbit`, `cell` or `cap`, and the inputs that it has, as
///   `[name, number]`.
/// - `again` is the script that ran last with the inputs that are kept for it, `{"row", "given"}`, or null.
/// - `inputs` has the controls of each active script that takes inputs, `{"row", "params", "ran", "held_back", "none"}`:
///   `params` are `{"name", "kind", "least", "most", "value"}` in the order of the parameters, where `kind` is one of those
///   above or `number`, and a bound or a value that is not there is null; `ran` are the values of its last run or
///   null; `held_back` says why the turning of a control does not run it, or null; and `none` why it has no controls, or null.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_own_view_read(handle: *mut ShellHost) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            shell.poll_pose_trees();
            views(shell)?;
            let programs = &shell.turns()?.programs;
            let others = |row: &str, given: &Filled| programs.others(row, given);
            let (run, asks, inputs) = (programs.run_answer(), programs.asks_answer(), programs.controls_answer());
            shell.answer = programs.views.answer(run, asks, inputs, others).canonical();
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
            turns.programs.views.mark(generation, &live, rows)?;
            if !rows.is_empty() {
                shell.trees.cancel_all(SUPERSEDED, "a script took the panel");
                if let Some(turns) = shell.turns.as_mut() { turns.programs.views.latest_is_tree = false; }
            }
            Ok(())
        })
    }
}

/// Gives the script that waits under `number` its next input: the piece `id` of a sticker that the solver clicked in the
/// picture of the engine revision `revision`, or with a `drawing` what the mark of its row `id` names. A parameter for a
/// place gets where that piece stands now, and one for an orbit its orbit; for one that names a cell or a cap `id` is the slot
/// where the clicked sticker is. [`crate::m6h_answer`] gives `{"version", "row",
/// "ready"}`: when `ready`, the caller invokes `row` directly after this call, and that run alone has the inputs; else the
/// script waits for the next one under another number, or the click has filled the control that waited ([`m6h_own_view_pick_input`]).
/// [`M6H_E_HOST`] with the reason leaves the wait as it was.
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
                0 => Click::Picture { id, current },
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

/// The controls of the script `row` show `values` from now on: a JSON array with a whole number for each parameter of the script, or
/// null where none is set. With `run` not 0 they are also the inputs of the run that the caller asks for directly after this call, and
/// [`crate::m6h_answer`] gives `{"version", "row", "ready"}` with `ready` true. [`M6H_E_HOST`] with the reason refuses that run, and the
/// controls keep the values: for a script that may do more than read, which only its own key or button runs, and while a value is
/// missing. While a run of the script is on its way they keep them too, and [`M6H_E_UNAVAILABLE`] says to ask for this one later. A wait
/// for a click gives way to it. A run that begins so and does more than read all the
/// same leaves nothing. Values that are no inputs of the script answer [`M6H_E_INVALID_ARGUMENT`] and change nothing.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `row` and `values` point to their readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_own_view_hold(
    handle: *mut ShellHost,
    row: *const u8,
    row_len: usize,
    values: *const u8,
    values_len: usize,
    run: u32,
) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let row = utf8(row, row_len, "row")?;
            let parsed = json::parse(utf8(values, values_len, "inputs")?.as_bytes()).ok();
            let one = |value: &Json| match value {
                Json::Null => Some(None),
                value => value.as_i64().map(Some),
            };
            let values = parsed.as_ref().and_then(Json::as_array).and_then(|all| all.iter().map(one).collect());
            let values: Vec<Option<i64>> =
                values.ok_or_else(|| (M6H_E_INVALID_ARGUMENT, "the inputs are no JSON array of whole numbers".to_owned()))?;
            views(shell)?;
            let answer = inputs::hold(shell.turns()?, row, &values, run != 0)?;
            shell.answer = answer.canonical();
            Ok(())
        })
    }
}

/// The next click ([`m6h_own_view_give`]) fills the control of the parameter `at` of the script `row`, counted from 0, and runs nothing.
/// It takes the place of what waited. [`M6H_E_HOST`] with the reason while Jumble is on or a script that has its inputs is about to run.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `row` points to its readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_own_view_pick_input(handle: *mut ShellHost, row: *const u8, row_len: usize, at: u32) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let row = utf8(row, row_len, "row")?;
            views(shell)?;
            let answer = inputs::pick(shell.turns()?, row, at as usize)?;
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
            inputs::leave(shell.turns()?, number, last != 0);
            Ok(())
        })
    }
}


struct BuiltTree {
    opening: String,
    revision: Revision,
    moves: HistoryPosition,
    drawn: Drawn,
    _run_record: Json,
}

/// Host-owned pose-tree job slot, backed by [`PoseTreeJobs`] with no separate worker thread of its own.
#[derive(Default)]
pub(crate) struct PoseTrees {
    slot: Option<(String, PoseTreeJobs)>,
    built: HashMap<u64, Arc<Mutex<Option<BuiltTree>>>>,
    records: BTreeMap<u64, ViewRecord>,
    names: Arc<OnceLock<Result<Names, String>>>,
    pub(crate) watch: Option<WorkerWatch>,
}

impl PoseTrees {
    pub(crate) fn jobs(&self) -> Vec<JobRow> { self.slot.as_ref().map(|(_, j)| j.jobs()).unwrap_or_default() }
    pub(crate) fn holds_live(&self, job: u64) -> bool { self.slot.as_ref().is_some_and(|(_, j)| j.holds_live(job)) }
    pub(crate) fn holds(&self, job: u64) -> bool { self.slot.as_ref().is_some_and(|(_, j)| j.holds(job)) }
    pub(crate) fn cancel(&mut self, job: u64) -> bool { self.slot.as_ref().is_some_and(|(_, j)| j.cancel(job)) }
    pub(crate) fn record(&self, ticket: u64) -> Option<&ViewRecord> { self.records.get(&ticket) }

    fn record_pending(&mut self, ticket: u64, revision: u64) {
        self.records.insert(ticket, ViewRecord {
            kind: M6H_VIEW_KIND_RUN, status: M6H_VIEW_STATUS_PENDING, revision, digest: [0; 32],
            frame: 0, cleared: 0, value: None, refusal: String::new(), after: 0,
        });
        while self.records.len() > VIEW_RECORDS {
            let old = self.records.iter().find(|(_, r)| r.status != M6H_VIEW_STATUS_PENDING).map(|(t, _)| *t);
            match old { Some(t) => { self.records.remove(&t); } None => break }
        }
    }

    fn record_published(&mut self, ticket: u64, answer: &str) {
        if let Some(r) = self.records.get_mut(&ticket) {
            r.status = M6H_VIEW_STATUS_PUBLISHED;
            r.frame = 1;
            r.value = Some(sha256(answer.as_bytes()));
        }
    }

    fn record_refused(&mut self, ticket: u64, code: &str, reason: impl Into<String>) {
        if let Some(r) = self.records.get_mut(&ticket) {
            if r.status != M6H_VIEW_STATUS_PENDING { return; }
            r.status = M6H_VIEW_STATUS_REFUSED;
            r.refusal = json::object([("code", text(code)), ("reason", text(reason))]).canonical();
        }
    }

    /// A tree that was refused was refused, however late its answer is looked at.
    fn record_refusal(&mut self, answer: Option<&PoseTreeAnswer>) {
        if let Some(PoseTreeAnswer::Refused { job, refusal }) = answer {
            self.record_refused(*job, refusal.code(), refusal.to_string());
        }
    }

    fn cancel_all(&mut self, code: &str, reason: &str) {
        let live: Vec<u64> = self.jobs().into_iter().map(|j| j.job).collect();
        for job in live {
            self.cancel(job);
            self.record_refused(job, code, reason);
        }
    }

    pub(crate) fn close(&mut self) {
        // An answer that nobody took yet tells its own end first.
        let last = self.slot.take().and_then(|(_, jobs)| jobs.close());
        self.record_refusal(last.as_ref());
        let pending: Vec<u64> = self.records.iter()
            .filter(|(_, r)| r.status == M6H_VIEW_STATUS_PENDING).map(|(t, _)| *t).collect();
        for job in pending { self.record_refused(job, CANCELLED_BY_USER, "the solve closed or switched"); }
        self.built.clear();
    }
}

impl Drop for PoseTrees {
    fn drop(&mut self) { self.close(); }
}

fn pose_tree_stale(built: &Revision, now: &Revision) -> Option<LayerError> {
    run_is_stale(built, now).map(|_| LayerError::new(cmd_code::REVISION_CHANGED, POSE_TREE_STALE))
}

fn script_name(row: &str) -> String {
    row.strip_prefix("tool.").unwrap_or(row).to_owned()
}

/// The script that has the panel or is about to: one that waits for a click, that runs or is to run and draws, or for whose
/// next run rows are marked. A script that draws nothing leaves the panel to a tree.
fn script_in_panel(turns: &Turns) -> Option<String> {
    if let Some(row) = turns.programs.asks_answer()[0].get("row").and_then(Json::as_str) {
        return Some(script_name(row));
    }
    let run = turns.programs.run_answer();
    if run.get("status").and_then(Json::as_str) == Some("running") && run.get("view").is_some_and(|v| *v != Json::Null) {
        if let Some(row) = run.get("row").and_then(Json::as_str) { return Some(script_name(row)); }
    }
    let draws = |row: &String| row.starts_with("tool.") && turns.programs.draws(row);
    if let Some(row) = turns.live_jobs().into_iter().filter_map(|j| j.row).find(draws) {
        return Some(script_name(&row));
    }
    turns.programs.views.marked_row().map(script_name)
}

fn check_stop(stop: &AtomicBool, phase: CancelPhase, done: usize) -> Result<(), PoseInputRefusal> {
    if stop.load(Ordering::Relaxed) { Err(PoseInputRefusal::Cancelled { phase, completed: done }) } else { Ok(()) }
}

/// A turn of the journal, and the digest of the state before it where the journal has that: before the first turn of an action.
type Turned = (Json, Option<String>);

/// How many actions are looked at, or turns copied, while the journal is held: a turn of the solver's waits for no more.
const READ_AT_ONCE: usize = 256;

/// The turns of the way from the last change to Jumble to `head`, the head after the action `order`, the newest first and at
/// most `max` of them, and how many the way has. `read` gives the journal's actions so far and holds it only that long: what
/// is added between two parts is behind `order`.
fn newest_turns(
    mut read: impl FnMut(&mut dyn FnMut(&Actions) -> Result<bool, PoseInputRefusal>) -> Result<bool, PoseInputRefusal>,
    order: u64,
    head: u64,
    max: usize,
    stop: &AtomicBool,
) -> Result<(Vec<Turned>, usize), PoseInputRefusal> {
    // Of each change of state its place and the one before it.
    let (mut places, mut cur, mut at) = (HashMap::new(), 0, 0);
    while !read(&mut |actions| {
        for tx in actions.from(at).take(READ_AT_ONCE) {
            if tx.order > order {
                return Ok(true);
            }
            // An action after which the solve stands at the action itself is a step. Every other one leads to one or stays.
            let after = event_order(&tx.revision.head).unwrap_or(cur);
            if after == tx.order {
                places.insert(after, (at, cur));
            }
            cur = after;
            at += 1;
        }
        Ok(at >= actions.len())
    })? {
        check_stop(stop, CancelPhase::WordProvenance, at)?;
    }
    if cur != head {
        return Err(PoseInputRefusal::InvalidTrace(format!("head e{cur} disagrees with e{head}")));
    }
    // `left` is how many turns of the word at `cur` are still to copy.
    let (mut newest, mut total, mut left): (Vec<Turned>, _, _) = (Vec::new(), 0, None);
    while !read(&mut |actions| {
        for _ in 0..READ_AT_ONCE {
            let &(place, before) =
                places.get(&cur).ok_or_else(|| PoseInputRefusal::InvalidTrace("no jumble.on crossing".into()))?;
            let gone = || PoseInputRefusal::InvalidTrace("the journal is shorter than it was".into());
            let tx = actions.get(place).ok_or_else(gone)?;
            let turns = match tx.kind {
                TransactionKind::Crossing => return Ok(true),
                TransactionKind::JumbleMove => std::slice::from_ref(tx.rotation.as_ref().ok_or_else(|| {
                    PoseInputRefusal::InvalidTrace(format!("{} has no rotation record", tx.event))
                })?),
                TransactionKind::JumbleWord => &tx.rotations,
                _ => &[],
            };
            let here = left.unwrap_or_else(|| {
                total += turns.len();
                turns.len()
            });
            if here > 0 && newest.len() < max {
                newest.push((turns[here - 1].clone(), (here == 1).then(|| tx.pre.clone())));
                left = Some(here - 1);
            } else {
                (left, cur) = (None, before);
            }
        }
        Ok(false)
    })? {
        check_stop(stop, CancelPhase::WordProvenance, total)?;
    }
    Ok((newest, total))
}

/// Undoes the turns of `newest`, the last one first, from the exact state `head` and as far as the piece has at most
/// [`MAX_DISTINCT_POSES`] poses: the state there, the turns from it in their order, and whether the poses ended it.
fn went_back(
    ctx: &c600_jumble::Context,
    head: JumbleState,
    piece: usize,
    newest: &[Turned],
    stop: &AtomicBool,
) -> Result<(JumbleState, Vec<Twist>, bool), PoseInputRefusal> {
    let mut cur_state = head;
    let mut seen_poses: HashSet<String> = HashSet::new();
    seen_poses.insert(matrix_compact(cur_state.pose_matrix(ctx, cur_state.pose_ids()[piece])));
    let mut kept_rev: Vec<Twist> = Vec::with_capacity(newest.len());
    let mut cut_for_poses = false;
    for (idx, (record, _)) in newest.iter().enumerate() {
        check_stop(stop, CancelPhase::CollectPrefixes, idx)?;
        let tw = rotation::replay(ctx, record)
            .map_err(|e| PoseInputRefusal::InvalidTwist { step_index: idx, reason: e.to_string() })?;
        let inv = Twist::new(ctx, tw.grip, transpose(&tw.matrix))
            .map_err(|e| PoseInputRefusal::InvalidTwist { step_index: idx, reason: e.to_string() })?;
        let out = cur_state.apply(ctx, &inv, None, &[]).map_err(|e| PoseInputRefusal::EngineError(e.to_string()))?;
        if out.status != JumbleStatus::Admissible {
            return Err(PoseInputRefusal::InvalidTrace(format!("backward undo refused at step {idx}")));
        }
        let key = matrix_compact(cur_state.pose_matrix(ctx, cur_state.pose_ids()[piece]));
        if !seen_poses.contains(&key) && seen_poses.len() >= MAX_DISTINCT_POSES {
            let back = cur_state.apply(ctx, &tw, None, &[]).map_err(|e| PoseInputRefusal::EngineError(e.to_string()))?;
            if back.status != JumbleStatus::Admissible {
                return Err(PoseInputRefusal::InvalidTrace("failed to restore pose-cut start state".into()));
            }
            cut_for_poses = true;
            break;
        }
        seen_poses.insert(key);
        kept_rev.push(tw);
    }
    // Whichever turns these are, forth over them again ends at the head. The journal knows where they began.
    let before = kept_rev.len().checked_sub(1).and_then(|first| newest[first].1.as_ref());
    if before.is_some_and(|before| *before != cur_state.digest(ctx)) {
        return Err(PoseInputRefusal::InvalidTrace("the turns do not begin at the state that the journal has before them".into()));
    }
    kept_rev.reverse();
    Ok((cur_state, kept_rev, cut_for_poses))
}

fn resolve_piece_input(
    layer: &c600_command::CommandLayer<c600_session::JournalStore>,
    text: &str,
) -> Result<(usize, Option<String>), Failure> {
    let trimmed = text.trim();
    if trimmed.is_empty() { return Err((M6H_E_INVALID_ARGUMENT, "name a piece, as in O33.C64.d".to_owned())); }
    if trimmed.bytes().all(|b| b.is_ascii_digit()) {
        let piece = trimmed.parse::<usize>().ok().filter(|&p| p < NP)
            .ok_or_else(|| (M6H_E_INVALID_ARGUMENT, format!("piece {trimmed} is out of range (0..={})", NP - 1)))?;
        return Ok((piece, None));
    }
    match layer.read_object(trimmed, ExpectedKind::Piece) {
        Ok(r) => match r.object {
            CmdObject::Piece(p) => Ok((p, Some(r.typed))),
            _ => Err((M6H_E_INVALID_ARGUMENT, "name a piece, as in O33.C64.d".to_owned())),
        },
        Err(err) => Err((M6H_E_INVALID_ARGUMENT, err.error.detail)),
    }
}

impl ShellHost {
    pub(crate) fn poll_pose_trees(&mut self) {
        if self.turns.is_none() { return; }
        if self.trees.slot.as_ref().is_some_and(|(o, _)| o != &self.opening) { self.trees.close(); return; }
        let script_took = self.turns.as_ref().is_some_and(|turns| {
            let views = &turns.programs.views;
            let newer_script = views.script_since_tree(&turns.programs.run_answer());
            script_in_panel(turns).is_some() || !views.latest_is_tree || newer_script
        });
        if script_took {
            if !self.trees.jobs().is_empty() {
                self.trees.cancel_all(SUPERSEDED, "a script took the panel");
            }
            if let Some(turns) = self.turns.as_mut() { turns.programs.views.latest_is_tree = false; }
        }
        while let Some(answer) = self.trees.slot.as_ref().and_then(|(_, jobs)| jobs.take_answer()) {
            let slot = self.trees.built.remove(&answer.job());
            let opening = self.opening.clone();
            match answer {
                PoseTreeAnswer::Ready(done) => {
                    let built = slot.and_then(|s| s.lock().ok().and_then(|mut g| g.take()));
                    match built {
                        Some(b) if b.opening == opening && !script_took => {
                            let now_rev = self.turns.as_ref().unwrap().position().revision.clone();
                            if let Some(why) = pose_tree_stale(&b.revision, &now_rev) {
                                self.trees.record_refused(done.job, why.code, &why.detail);
                                self.turns.as_mut().unwrap().programs.views.pose_tree_ended(
                                    done.job, "void", Some(why.code.to_owned()), Some(why.detail),
                                );
                            } else {
                                self.trees.record_published(done.job, &b.drawn.answer);
                                self.turns.as_mut().unwrap().programs.views.pose_tree_drawn(
                                    done.job, b.opening, b.revision, b.moves, b.drawn,
                                );
                            }
                        }
                        _ => self.trees.record_refused(done.job, SUPERSEDED, "a script took the panel"),
                    }
                }
                PoseTreeAnswer::Refused { job, refusal } => {
                    self.trees.record_refusal(Some(&PoseTreeAnswer::Refused { job, refusal: refusal.clone() }));
                    if !script_took {
                        self.turns.as_mut().unwrap().programs.views.pose_tree_ended(
                            job, "failed", Some(refusal.code().to_owned()), Some(refusal.to_string()),
                        );
                    }
                }
                PoseTreeAnswer::Cancelled { job } => {
                    self.trees.record_refused(job, CANCELLED_BY_USER, "cancelled by user");
                    if !script_took {
                        self.turns.as_mut().unwrap().programs.views.pose_tree_ended(job, "cancelled", None, None);
                    }
                }
                PoseTreeAnswer::Replaced { job, .. } => {
                    self.trees.record_refused(job, SUPERSEDED, "replaced by a newer pose tree request");
                }
            }
        }
        if let Some(turns) = self.turns.as_mut() {
            if let Some(running) = turns.programs.views.tree_run.as_ref().filter(|r| r.status == "running").map(|r| r.job) {
                if !self.trees.holds(running) {
                    self.trees.record_refused(running, CANCELLED_BY_USER, "the pose tree job ended");
                    turns.programs.views.pose_tree_ended(running, "cancelled", None, None);
                }
            }
            let Some(s) = turns.session() else { return };
            let solved = match s.layer.jumbled() {
                Some(j) => j.state().moved_count() == 0,
                None => s.layer.snapshot().digest() == s.layer.kernel().solved().digest(),
            };
            let pos = s.layer.position();
            turns.programs.views.follow_pose_tree(&self.opening, &pos, solved);
        }
    }
}

/// Starts a pose-tree job for `piece` (written name or piece id) and side (`right` 0 for left, 1 for right) over the
/// last committed turns of the open jumbled solve back to the last time Jumble was switched on. The job runs on
/// [`PoseTreeJobs`], is listed by [`crate::results::m6h_jobs`] under [`M6H_JOB_VIEW`], and publishes its result into
/// the own-views panel as the program's own view (`author: "program"`).
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `piece` points to `piece_len` readable UTF-8 bytes;
/// `out_job` is null or writable.
#[no_mangle]
pub unsafe extern "C" fn m6h_own_view_pose_tree(
    handle: *mut ShellHost,
    piece: *const u8,
    piece_len: usize,
    right: u32,
    out_job: *mut u64,
) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let piece_text = utf8(piece, piece_len, "piece")?;
            let factor = match right {
                0 => TreeFactor::Left,
                1 => TreeFactor::Right,
                other => return Err((M6H_E_INVALID_ARGUMENT, format!("{other} is not a tree side (0 left, 1 right)"))),
            };
            shell.poll_pose_trees();
            let (easel, opening, kernel, revision_num) =
                (Easel::of(shell), shell.opening.clone(), Arc::clone(&shell.kernel), shell.revision);
            let jumble_off = || (M6H_E_HOST, "Jumble is off; switch Jumble on to inspect a piece's pose tree".to_owned());
            let (piece_id, resolved_name, exact, head_state, history_reader, pos, jumbled_identity, script_job) = {
                let turns = shell.turns()?;
                if let Some(script) = script_in_panel(turns) {
                    return Err((M6H_E_HOST, format!("the panel is in use by {script}; stop it or ask again")));
                }
                let script_job = turns.programs.run_answer().get("job").and_then(Json::as_i64);
                let (exact, derived) = turns.jumbled_snapshot().ok_or_else(jumble_off)?;
                let session = turns.session().ok_or_else(|| (M6H_E_UNAVAILABLE, "no session is open".to_owned()))?;
                if session.layer.jumbled().is_none() || session.layer.revision().mode != JUMBLE_ON_MODE {
                    return Err(jumble_off());
                }
                let (piece_id, resolved_name) = resolve_piece_input(session.layer, piece_text)?;
                (piece_id, resolved_name, exact, derived.state().clone(), session.layer.store().history_reader(),
                    session.layer.position(), derived.identity().clone(), script_job)
            };
            let job = shell.next_command;
            shell.next_command += 1;
            if shell.trees.slot.as_ref().is_none_or(|(open, _)| open != &opening) {
                shell.trees.close();
                shell.trees.slot = Some((opening.clone(), PoseTreeJobs::new(Arc::clone(&exact), M6H_JOB_VIEW)));
            }
            let built_slot: Arc<Mutex<Option<BuiltTree>>> = Arc::new(Mutex::new(None));
            let (worker_slot, names_cache, watch) = (Arc::clone(&built_slot), Arc::clone(&shell.trees.names), shell.trees.watch.clone());
            let (target_order, target_revision, target_moves) = (pos.order, pos.revision.clone(), pos.moves);
            let (opening_for_job, exact_for_names) = (opening.clone(), Arc::clone(&exact));
            let label = format!("piece:{piece_id}:{}", factor.as_str());
            let previous = shell.trees.slot.as_ref().expect("pose tree slot").1.submit_work(job, label, move |ctx, stop| {
                if let Some(hook) = &watch { hook(); }
                check_stop(stop, CancelPhase::WordProvenance, 0)?;
                let expected_head = event_order(&target_revision.head)
                    .ok_or_else(|| PoseInputRefusal::InvalidTrace(format!("unreadable head {}", target_revision.head)))?;
                let max_turns = MAX_PREFIXES - 1;
                let read = |part: &mut dyn FnMut(&Actions) -> Result<bool, PoseInputRefusal>| {
                    history_reader.read_transactions(part).map_err(|e| PoseInputRefusal::EngineError(e.detail))?
                };
                let (rev_records, total_turns) = newest_turns(read, target_order, expected_head, max_turns, stop)?;

                let (start, word, cut_for_poses) = went_back(ctx, head_state, piece_id, &rev_records, stop)?;
                let omitted = total_turns.saturating_sub(word.len());
                let req = PoseTreeRequest { piece: piece_id, word: Arc::from(word), start, factor, eval_budget: None };
                let (trace, mut tree) = compute_tree(ctx, &req, stop)?;
                if trace.end_digest() != target_revision.digest {
                    return Err(PoseInputRefusal::InvalidTrace("pose tree end state disagrees with head".into()));
                }
                if omitted > 0 { tree.mark_history_cut(omitted, cut_for_poses); }
                check_stop(stop, CancelPhase::PairwiseDistances, 0)?;
                let piece_name = resolved_name.unwrap_or_else(|| {
                    names_cache.get_or_init(|| Names::new(kernel.clone(), exact_for_names.clone()).map_err(|e| e.0))
                        .as_ref().ok().and_then(|n| n.display(NameObject::Piece(piece_id)))
                        .unwrap_or_else(|| format!("piece {piece_id}"))
                });
                let display_ctx = Context { identity: jumbled_identity.clone(), support: display_jumble::support_report(&easel.ctx.limits), ..(*easel.ctx).clone() };
                let base = RevisionRef {
                    session: target_revision.session.clone(), epoch: target_revision.epoch, identity: jumbled_identity,
                    mode: Mode::JumbleOn, head: target_revision.state, state: target_revision.state,
                    workspace: target_revision.workspace, protection: target_revision.protection, digest: target_revision.digest.clone(),
                };
                let vp = Viewport::new(SHEET.0, SHEET.1, SHEET.2).map_err(|e| PoseInputRefusal::PublicationRefused(e.to_string()))?;
                let origin = SourceOrigin::missing(sha256_hex(b"program:pose_tree"), "program view: pose tree")
                    .map_err(|e| PoseInputRefusal::PublicationRefused(e.to_string()))?;
                let (pub_view, run_record) = tree.publish(TARGET, &base, &display_ctx, vp, &origin, omitted > 0 || !tree.drawing().2.complete)?;
                let entry_title = format!("{piece_name} ({})", factor.as_str());
                let answer = drawing(&pub_view, &Maker { module: "pose_tree", entry: &entry_title, author: PROGRAM_AUTHOR, text: &[], imports: Vec::new() }, &[]).canonical();
                if !stop.load(Ordering::Relaxed) {
                    *worker_slot.lock().unwrap_or_else(|p| p.into_inner()) = Some(BuiltTree {
                        opening: opening_for_job, revision: target_revision, moves: target_moves,
                        drawn: Drawn { view: pub_view, source: Vec::new(), answer, piece_name: Some(piece_name) }, _run_record: run_record,
                    });
                }
                Ok((trace, tree))
            }).map_err(|e| (M6H_E_HOST, e.to_string()))?;
            if let Some(prev) = previous {
                shell.trees.built.remove(&prev.job());
                shell.trees.record_refusal(Some(&prev));
                shell.trees.record_refused(prev.job(), SUPERSEDED, "replaced by a newer pose tree request");
            }
            shell.trees.record_pending(job, revision_num);
            shell.trees.built.insert(job, built_slot);
            if let Some(turns) = shell.turns.as_mut() { turns.programs.views.pose_tree_started(job, script_job); }
            if !out_job.is_null() { out_job.write(job); }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use c600_jumble::q5::{identity4, matrix_json};
    use c600_jumble::twist::Menu;

    /// Never: a pose tree of other turns than those that were made. Back over a turn and forth again ends where it began, whichever
    /// turn that is, so the head says nothing of it. The journal says what stood before each action.
    #[test]
    fn a_way_back_over_another_turn_is_no_history() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let ctx = c600_jumble::Context::load(&root.join("assets")).unwrap();
        let record = json::parse(&std::fs::read(root.join("research/jumbling/fixtures/wj-I_a.json")).unwrap()).unwrap();
        let menu = Arc::new(Menu::from_record(&ctx, record.get("menu").unwrap()).unwrap());
        let turns: Vec<Twist> = [0, 5, 0].iter().map(|&cap| {
            menu.for_cap(&ctx, cap).unwrap().into_iter().find(|turn| turn.kidx.is_some() && *turn.matrix != identity4()).unwrap()
        }).collect();
        let written = |turn: &Twist| json::object([("cap", Json::Int(turn.grip as i64)), ("matrix", matrix_json(&turn.matrix))]);
        let (stop, start) = (AtomicBool::new(false), JumbleState::new(Some(menu.clone())));
        // One turn, and then two of one word.
        let (mut head, mut newest) = (start.clone(), Vec::new());
        for (at, turn) in turns.iter().enumerate() {
            newest.insert(0, (written(turn), (at != 2).then(|| head.digest(&ctx))));
            assert_eq!(head.apply(&ctx, turn, None, &[]).unwrap().status, JumbleStatus::Admissible);
        }
        let back = |newest: &[Turned]| went_back(&ctx, head.clone(), 0, newest, &stop);
        let (there, word, cut) = back(&newest).unwrap();
        assert_eq!((there.digest(&ctx), word.len(), cut), (start.digest(&ctx), 3, false));
        // The bound on the turns can fall inside a word: then its beginning is not among them.
        assert_eq!(back(&newest[..1]).unwrap().1.len(), 1);
        for (wrong, of) in [(0, 1), (1, 0), (2, 1)] {
            let mut other = newest.clone();
            other[wrong].0 = newest[of].0.clone();
            assert!(matches!(back(&other), Err(PoseInputRefusal::InvalidTrace(_))), "turn {wrong} back is another one");
        }
    }

    /// Never: a turn of the solver's waits for the journal while a whole long history is read from it, or a tree gets another
    /// history because the solver went on in between.
    #[test]
    fn a_long_history_is_read_in_parts_and_as_it_was() {
        use c600_command::{ActionLog, Caller, Transaction};
        let turn = |n: u64| Json::Int(n as i64);
        let of = |order: u64, kind: TransactionKind, head: u64| Transaction {
            kind, order, event: format!("e{order}"), target: None, caller: Caller::Shell, command: String::new(),
            row: String::new(), request: String::new(), literal: String::new(), pre: format!("before {order}"), post: String::new(),
            revision: Revision {
                session: "read".into(), epoch: 1, identity: String::new(), mode: JUMBLE_ON_MODE, head: format!("e{head}"),
                state: order, workspace: 0, protection: 0, digest: String::new(),
            },
            recipe: Json::Null,
            orbits: vec![],
            confirm: false,
            job: None,
            result: None,
            record: None,
            policy: None,
            records: vec![],
            rotation: None,
            rotations: vec![],
            crossing: None,
            block: None,
            blocks: vec![],
            budget: None,
            history: None,
        };
        // Commits, the crossing, a word of two turns, one that is taken back, single turns, and a word that is longer than a part.
        let mut actions: Vec<Transaction> = (1..=600).map(|n| of(n, TransactionKind::Commit, n)).collect();
        actions.push(of(601, TransactionKind::Crossing, 601));
        actions.push(Transaction { rotations: vec![turn(1), turn(2)], ..of(602, TransactionKind::JumbleWord, 602) });
        actions.push(Transaction { rotation: Some(turn(99)), ..of(603, TransactionKind::JumbleMove, 603) });
        actions.push(of(604, TransactionKind::Undo, 602));
        for n in 3..=700 {
            let order = actions.len() as u64 + 1;
            actions.push(Transaction { rotation: Some(turn(n)), ..of(order, TransactionKind::JumbleMove, order) });
        }
        let order = actions.len() as u64 + 1;
        actions.push(Transaction { rotations: (701..=1_300).map(turn).collect(), ..of(order, TransactionKind::JumbleWord, order) });

        let listed = |actions: &[Transaction]| actions.iter().cloned().collect::<ActionLog>();
        for max in [2_000, 1_300, 1_299, 900, 600, 1] {
            let (mut now, mut held) = (listed(&actions), 0);
            let (newest, total) = newest_turns(
                |part| {
                    held += 1;
                    let done = part(&now)?;
                    let next = now.len() as u64 + 1;
                    now.push(Transaction { rotation: Some(turn(5_000)), ..of(next, TransactionKind::JumbleMove, next) });
                    Ok(done)
                },
                order, order, max, &AtomicBool::new(false),
            ).unwrap();
            let kept = max.min(1_300);
            assert_eq!((total, newest.len()), (1_300, kept), "{max}");
            assert!(newest.iter().zip((1..=1_300).rev()).all(|((record, _), n)| *record == turn(n)), "{max}");
            // The state before is that of an action, so only the first turn of a word has one.
            let before = |n: usize| newest.get(1_300 - n).map(|(_, before)| before.clone());
            assert_eq!(before(701), (kept >= 600).then(|| Some(format!("before {order}"))), "{max}");
            assert_eq!(before(2), (kept >= 1_299).then_some(None), "{max}");
            assert_eq!(before(1), (kept >= 1_300).then(|| Some("before 602".to_owned())), "{max}");
            assert!(held >= actions.len() / READ_AT_ONCE + kept / READ_AT_ONCE, "{max}: {held} parts");
        }
        // The solver goes back to the step 603, which an undo left, and turns there: the way there has the turn 99 again.
        let mut elsewhere = actions.clone();
        elsewhere.push(Transaction { target: Some(603), ..of(order + 1, TransactionKind::Branch, 603) });
        elsewhere.push(Transaction { rotation: Some(turn(7)), ..of(order + 2, TransactionKind::JumbleMove, order + 2) });
        let elsewhere = listed(&elsewhere);
        for (order, head, turns) in [(order + 1, 603, &[99, 2, 1][..]), (order + 2, order + 2, &[7, 99, 2, 1])] {
            let (newest, total) = newest_turns(|part| part(&elsewhere), order, head, 9, &AtomicBool::new(false)).unwrap();
            assert_eq!(total, turns.len());
            assert!(newest.iter().map(|(record, _)| record.clone()).eq(turns.iter().copied().map(turn)), "{newest:?}");
        }
        let actions = listed(&actions);
        let wrong = newest_turns(|part| part(&actions), order, 602, 9, &AtomicBool::new(false));
        assert!(matches!(wrong, Err(PoseInputRefusal::InvalidTrace(_))));
        let lattice = newest_turns(|part| part(&actions), 600, 600, 9, &AtomicBool::new(false));
        assert!(matches!(lattice, Err(PoseInputRefusal::InvalidTrace(_))), "no crossing on the way");
    }
}
