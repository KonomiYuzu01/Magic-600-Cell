//! The stored filter in the window (K2's package P5): the filter rows, what they give, and the applied filter as the
//! display has it. `HostLibrary.Filters.cs` declares the exports; each writes its answer for [`crate::m6h_answer`].
//!
//! The kernel holds the filter (`c600_command::filter`) and this module changes none: only the rows of [`ROWS`] write one,
//! each as one entry of the session's history. The host serves them itself and ends their jobs ([`run_jobs`]).
//! [`m6h_filter_prepare`] makes a candidate from what the solver typed or picked, which no record holds.
//!
//! What must not happen, and what keeps it from happening:
//!
//! - **A number, a list or a picture of an earlier state passes for the present one.** A count is told only while the
//!   layer finds it fresh, and its members and its mask are refused with it. The applied filter is read through
//!   `Turns::filters_now`, which drops what is not of the present.
//! - **A number and its pieces differ.** Both are read from the one [`Selection`] of the evaluation.
//! - **Places and pieces are mixed up.** A filter selects places. A mask is by piece, and a member names both.
//! - **A frame waits for an evaluation.** A worker does it; until it has ended the answer is `counting`.
//! - **A filter hides unseen what the solver must see.** What it leaves out of a protected orbit, of the open preview and
//!   of the selection is counted in `hidden_marks` and marked in the mask.
//! - **The program picks a target.** A preset waits for an orbit that the solver names; nothing here proposes one, and no
//!   list has a rank.

use c600_command::filter::{
    AppliedFilterRequest, CountPair, CountedSet, FilterComposition, FilterDisplayPolicy, FilterKind, FilterPreview,
    FilterRule, FilterUnavailable, Member, RuleScope, Selection, SyncFilterEvaluator, FILTER_APPLY_ROW,
    FILTER_EDIT_ROW, FILTER_LOAD_ROW, FILTER_PRESETS, FILTER_PRESET_ROW, FILTER_PREVIEW_ROW, FILTER_SAVE_ROW,
    STRUCTURE_LAYER_ROW,
};
use c600_command::{code, CommandLayer, Error, JobOutput, Object, Overlay, ProgramJob, RecordValue, Status};
use c600_kernel::json::{self, Value};
use c600_kernel::{ORBITS, PIECES};
use c600_session::JournalStore;
use c600_tools::tool::named_word_block;

use crate::preview::effect::Session;
use crate::results::Refusal;
use crate::services::{stamped, text, why, Finished};
use crate::{
    utf8, with_host, Failure, ShellHost, M6H_E_HOST, M6H_E_INVALID_ARGUMENT, M6H_E_SESSION, M6H_E_UNAVAILABLE,
};

/// The version of this module's answers.
pub const FILTERS_VERSION: i64 = 1;
/// The most members that one answer of [`m6h_filter_members`] lists.
pub const MEMBERS_PAGE: usize = 1000;

/// The low two bits of a piece in the applied filter's mask: left out.
pub const MASK_OUT: u8 = 0;
/// Shown, and work.
pub const MASK_WORK: u8 = 1;
/// Shown for reference only.
pub const MASK_REFERENCE: u8 = 2;
/// Its orbit is protected.
pub const MASK_PROTECTED: u8 = 4;
/// The open preview moves it.
pub const MASK_PREVIEW: u8 = 8;
/// The protection refuses that move.
pub const MASK_BLOCKED: u8 = 16;
/// The solver selected it.
pub const MASK_SELECTED: u8 = 32;

const FILTER_OPEN_ROW: &str = "filter.open";
const COMPARE_ROW: &str = "structure.compare";
/// The rows that the host serves itself.
const ROWS: [&str; 9] = [
    FILTER_OPEN_ROW,
    FILTER_EDIT_ROW,
    FILTER_PRESET_ROW,
    FILTER_LOAD_ROW,
    FILTER_SAVE_ROW,
    FILTER_PREVIEW_ROW,
    FILTER_APPLY_ROW,
    STRUCTURE_LAYER_ROW,
    COMPARE_ROW,
];

type Layer = CommandLayer<JournalStore>;

/// The applied filter on the session's present state.
#[derive(Default)]
pub(crate) enum Applied {
    /// None is applied: every piece is shown.
    #[default]
    None,
    /// It cannot be evaluated now.
    Unavailable(FilterUnavailable),
    /// Its evaluation waits or runs.
    Counting(AppliedFilterRequest),
    Ready(AppliedFilterRequest, Selection),
    /// Its evaluation ended without a result.
    Failed(AppliedFilterRequest, Error),
}

impl Applied {
    pub(crate) fn request(&self) -> Option<&AppliedFilterRequest> {
        match self {
            Applied::None | Applied::Unavailable(_) => None,
            Applied::Counting(request) | Applied::Ready(request, _) | Applied::Failed(request, _) => Some(request),
        }
    }
}

/// The filters of the session's present state (`Turns::filters_now`).
pub(crate) struct FiltersNow<'a> {
    pub(crate) applied: &'a Applied,
    pub(crate) listed: &'a Listed,
    /// The names, once an evaluation has made them.
    pub(crate) tables: Option<&'a SyncFilterEvaluator>,
    pub(crate) session: Session<'a>,
}

/// What the records say of the filters. Only a write of a record changes it, and a filter that holds many pieces takes
/// long to read, so it is kept with the workspace revision that it was read at.
pub(crate) struct Listed {
    workspace: u64,
    /// The `FilterRef` of the applied filter.
    applied: Value,
    /// The staged draft without its `FilterRef`, or null.
    draft: Value,
    /// The standing layer predicate, `{"predicate", "cell", "layer"}`, or null.
    layer: Value,
    saved: Value,
}

impl Listed {
    fn read(layer: &Layer) -> Listed {
        let filter = |(name, filter): (String, Result<_, Error>)| {
            let given = filter.as_ref().map_or(Value::Null, c600_command::SavedFilterRef::to_json);
            let refused = filter.err();
            json::object([
                ("name", text(&name)),
                ("filter", given),
                ("usable", Value::Bool(refused.is_none())),
                ("code", refused.as_ref().map_or(Value::Null, |error| text(error.code))),
                ("message", refused.as_ref().map_or(Value::Null, |error| text(&error.detail))),
            ])
        };
        let draft = layer.draft_filter();
        Listed {
            workspace: layer.revision().workspace,
            applied: layer.applied_filter_ref().map_or(Value::Null, |applied| applied.to_json()),
            draft: draft.map_or(Value::Null, |draft| {
                let frozen = [&draft.definition.members, &draft.definition.references];
                filter_json(Value::Null, &draft.definition.rules, draft.composition, draft.target, frozen)
            }),
            layer: layer.layer_predicate().map_or(Value::Null, |(predicate, (cell, depth))| {
                let (cell, depth) = (number(cell as usize), number(depth as usize));
                json::object([("predicate", predicate.to_json()), ("cell", cell), ("layer", depth)])
            }),
            saved: Value::Array(layer.saved_filters().into_iter().map(filter).collect()),
        }
    }

    /// `held`, or what the records say now if one was written since.
    pub(crate) fn follow<'a>(held: &'a mut Option<Listed>, layer: &Layer) -> &'a Listed {
        if held.as_ref().is_none_or(|held| held.workspace != layer.revision().workspace) {
            *held = Some(Listed::read(layer));
        }
        held.as_ref().expect("read above")
    }
}

/// Whether the host serves `row` itself and ends its jobs.
pub(crate) fn serves(row: &str) -> bool {
    ROWS.contains(&row)
}

/// Serves [`ROWS`] in `layer`, which has just been opened.
pub(crate) fn install(layer: &mut Layer) -> Result<(), Refusal> {
    for row in ROWS {
        let entry = Overlay { module: "c600/host".to_owned(), entry: row.replace('.', "_") };
        layer.serve_row(row, entry).map_err(|error| Refusal::new(error.code, error.detail))?;
    }
    Ok(())
}

/// Ends the waiting jobs of [`ROWS`] but the counts, which a worker makes. The layer made each row's write when it admitted
/// the job; the job adds that the solver named it.
pub(crate) fn run_jobs(layer: &mut Layer) -> Vec<Finished> {
    let ours = |job: &ProgramJob| serves(&job.row) && job.row != FILTER_PREVIEW_ROW;
    let mut finished = Vec::new();
    while let Some(job) = layer.take_program_job_where(ours) {
        let output = output(layer, &job);
        finished.push((job.job, output));
    }
    finished
}

fn output(layer: &Layer, job: &ProgramJob) -> Result<JobOutput, Error> {
    let arg = |name: &str| job.args.get(name).cloned().unwrap_or(Value::Null);
    let record = |payload| {
        let provenance = String::from_utf8(named_word_block()).expect("a block is canonical JSON");
        let records = [(job.row.clone(), RecordValue { payload, provenance })].into_iter().collect();
        JobOutput { value: Value::Null, views: Vec::new(), records }
    };
    Ok(match job.row.as_str() {
        FILTER_OPEN_ROW => JobOutput::of(Value::Null),
        FILTER_APPLY_ROW => record(arg("preview")),
        STRUCTURE_LAYER_ROW => {
            let [cell, depth] = ["cell", "layer"].map(|name| arg(name).as_i64().unwrap_or(-1));
            let named = layer.kernel().layer_counts(cell, depth)?;
            let nat = |value: usize| json::object([("int", text(&value.to_string()))]);
            record(json::object([("cell", nat(named.cell)), ("layer", nat(named.layer))]))
        }
        COMPARE_ROW => {
            let cells = arg("cells");
            let [first, second] = cells.as_array().unwrap_or_default() else {
                return Err(Error::new(code::ARGUMENT_FORM, "`cells` names two cells"));
            };
            let [first, second] = [first, second].map(|cell| cell.as_i64().unwrap_or(-1));
            let compared = layer.kernel().compare_cells(first, second)?;
            JobOutput::of(json::object([("cells", cells.clone()), ("steps", number(compared.steps))]))
        }
        _ => record(Value::Null),
    })
}

fn number(value: usize) -> Value {
    Value::Int(value as i64)
}

fn filter_json(
    predicate: Value,
    rules: &[FilterRule],
    composition: FilterComposition,
    kind: FilterKind,
    [members, references]: [&Option<Vec<u64>>; 2],
) -> Value {
    let rule = |rule: &FilterRule| {
        json::object([
            ("text", text(&rule.text)),
            ("scope", text(rule.scope.as_str())),
            ("style", rule.style.as_deref().map_or(Value::Null, text)),
        ])
    };
    let held = |ids: &Option<Vec<u64>>| ids.as_ref().map_or(Value::Null, |ids| number(ids.len()));
    json::object([
        ("predicate", predicate),
        ("kind", text(kind.as_str())),
        ("composition", text(composition.as_str())),
        ("rules", Value::Array(rules.iter().map(rule).collect())),
        ("held", held(members)),
        ("held_reference", held(references)),
    ])
}

fn candidate(layer: &Layer) -> Value {
    layer.filter_candidate().map_or(Value::Null, |(predicate, rules, composition, kind)| {
        filter_json(predicate.to_json(), rules, composition, kind, [&None, &None])
    })
}

/// Why an applied filter is not shown, by its code.
fn unavailable(reason: &FilterUnavailable) -> (&'static str, String) {
    let code = match reason {
        FilterUnavailable::Refused(code) => code,
        FilterUnavailable::OtherModel => c600_kernel::codes::IDENTITY_MISMATCH,
        _ => code::NAMED_OBJECT_INVALID,
    };
    (code, reason.to_string())
}

/// The places that the applied filter leaves out although the solver may have to see them.
#[derive(Default)]
struct HiddenMarks {
    protected: CountPair,
    preview: CountPair,
    blocked: CountPair,
    selected: CountPair,
}

/// The applied filter as the display draws it: one byte per piece, and what it leaves out of the marked ones.
struct Picture {
    mask: Vec<u8>,
    left_out: CountPair,
    hidden: HiddenMarks,
    /// The open preview, when it moves something.
    preview: Option<u64>,
}

impl Picture {
    /// `selection` is of the session's present state, and so are the protection, the open preview and the selected piece.
    fn of(session: &Session<'_>, selection: &Selection) -> Result<Picture, Error> {
        let (layer, orbit_of) = (session.layer, &session.exact.model.orbit_id);
        let mut moved = vec![false; PIECES];
        let positions = layer.open_preview_positions()?;
        positions.iter().for_each(|&position| moved[position] = true);
        let open = layer.preview().filter(|_| !positions.is_empty());
        let orbits = |held: &mut dyn Iterator<Item = usize>| held.fold(0u64, |orbits, orbit| orbits | 1 << orbit);
        let protected = orbits(&mut layer.protected().orbits().iter().copied());
        let conflicts = open.into_iter().flat_map(|preview| &preview.protection.conflicts);
        let refused = orbits(&mut conflicts.filter_map(|row| usize::try_from(row.orbit).ok()));
        let selected = layer.selected_piece();

        let mut picture = Picture {
            mask: vec![MASK_OUT; PIECES],
            left_out: CountPair::default(),
            hidden: HiddenMarks::default(),
            preview: open.map(|preview| preview.id),
        };
        for Member { position, piece, slots, .. } in selection.places(|_| true) {
            let within = |orbits: u64| usize::try_from(orbit_of[piece]).is_ok_and(|orbit| orbits & 1 << orbit != 0);
            let marks = [
                (MASK_PROTECTED, within(protected)),
                (MASK_PREVIEW, moved[position]),
                (MASK_BLOCKED, moved[position] && within(refused)),
                (MASK_SELECTED, selected == Some(piece)),
            ];
            let marks = marks.iter().filter(|(_, is)| *is).fold(0, |marks, (mark, _)| marks | mark);
            let scope = match [CountedSet::Work, CountedSet::ReferenceOnly].map(|set| selection.has(set, position)) {
                [true, _] => MASK_WORK,
                [_, true] => MASK_REFERENCE,
                _ => MASK_OUT,
            };
            picture.mask[piece] = scope | marks;
            if scope == MASK_OUT {
                let hidden = &mut picture.hidden;
                let add =
                    |pair: &mut CountPair| (pair.pieces, pair.slots) = (pair.pieces + 1, pair.slots + slots.len());
                add(&mut picture.left_out);
                for (mark, pair) in [
                    (MASK_PROTECTED, &mut hidden.protected),
                    (MASK_PREVIEW, &mut hidden.preview),
                    (MASK_BLOCKED, &mut hidden.blocked),
                    (MASK_SELECTED, &mut hidden.selected),
                ] {
                    if marks & mark != 0 {
                        add(pair);
                    }
                }
            }
        }
        Ok(picture)
    }

    fn json(&self, session: &Session<'_>, selection: &Selection) -> Vec<(&'static str, Value)> {
        let count = |set| selection.count(set).unwrap_or_default().to_json();
        let of = |pair: CountPair, name: &'static str, value: Value| {
            let mut fields = pair.to_json().as_object().cloned().unwrap_or_default();
            fields.insert(name.to_owned(), value);
            Value::Object(fields)
        };
        let orbits = session.layer.protected().orbits().iter().map(|&orbit| number(orbit)).collect();
        let (id, piece) = (self.preview.map(|id| id as usize), session.layer.selected_piece());
        let hidden = json::object([
            ("protected", of(self.hidden.protected, "orbits", Value::Array(orbits))),
            ("preview", of(self.hidden.preview, "preview", id.map_or(Value::Null, number))),
            ("blocked", self.hidden.blocked.to_json()),
            ("selected", of(self.hidden.selected, "piece", piece.map_or(Value::Null, number))),
        ]);
        vec![
            ("work", count(CountedSet::Work)),
            ("reference", count(CountedSet::ReferenceOnly)),
            ("left_out", self.left_out.to_json()),
            ("hidden_marks", hidden),
        ]
    }
}

fn applied_json(session: &Session<'_>, applied: &Applied, predicate: &Value) -> Result<Value, Error> {
    let filter = applied.request().map_or(Value::Null, |request| {
        let definition = request.definition();
        let frozen = [&definition.members, &definition.references];
        filter_json(predicate.clone(), &definition.rules, FilterComposition::Replace, definition.kind, frozen)
    });
    let (state, shown, reason) = match applied {
        Applied::None => ("none", "all", None),
        Applied::Unavailable(reason) => ("unavailable", "unavailable", Some(unavailable(reason))),
        Applied::Counting(_) => ("active", "counting", None),
        Applied::Ready(..) => ("active", "ready", None),
        Applied::Failed(_, error) => ("active", "unavailable", Some((error.code, error.detail.clone()))),
    };
    let mut fields = vec![("state", text(shown))];
    if let Applied::Ready(request, selection) = applied {
        fields.push(("revision", request.revision().to_json()));
        fields.extend(Picture::of(session, selection)?.json(session, selection));
    }
    Ok(json::object([
        ("state", text(state)),
        ("code", reason.as_ref().map_or(Value::Null, |(code, _)| text(code))),
        ("message", reason.as_ref().map_or(Value::Null, |(_, message)| text(message))),
        ("filter", filter),
        ("shown", Value::Object(fields.into_iter().map(|(name, value)| (name.to_owned(), value)).collect())),
    ]))
}

fn context_json(layer: &Layer) -> Value {
    let held = |id: Option<usize>| id.map_or(Value::Null, number);
    json::object([
        ("working_orbit", held(layer.working_orbit())),
        ("selected_piece", held(layer.selected_piece())),
        ("reference_buffers", Value::Bool(layer.filter_display_policy().show_reference_buffers)),
    ])
}

/// A kept count. One that is no longer of the present tells no number.
fn preview_json(layer: &Layer, preview: &FilterPreview) -> Value {
    let fresh = layer.filter_fresh(preview);
    json::object([
        ("preview", preview.reference()),
        ("predicate", preview.resolved.source.clone()),
        ("revision", Value::Int(preview.deps.state as i64)),
        ("fresh", Value::Bool(fresh)),
        ("counts", if fresh { preview.counts().to_json() } else { Value::Null }),
    ])
}

/// `fields` as this module's answer.
fn answer(shell: &mut ShellHost, fields: Value) {
    let mut fields = fields.as_object().cloned().unwrap_or_default();
    fields.insert("version".to_owned(), Value::Int(FILTERS_VERSION));
    shell.answer = stamped(Value::Object(fields), &shell.opening).canonical();
}

fn refused(error: &Error) -> Value {
    json::object([("refused", why(error))])
}

fn engine(error: Error) -> Failure {
    (M6H_E_HOST, format!("{}: {}", error.code, error.detail))
}

fn closed() -> Failure {
    (M6H_E_SESSION, "the session is closed".to_owned())
}

fn invalid(detail: impl Into<String>) -> Failure {
    (M6H_E_INVALID_ARGUMENT, detail.into())
}

/// All that a filter panel shows: `{"version", "opening", "revision", "context", "presets", "candidate", "draft", "layer",
/// "counting", "previews", "applied", "saved"}`.
///
/// `context` is what [`m6h_filter_context`] set. `presets` are the closed list in its own order, each with the kind of
/// object that the solver names for it. `candidate` and `draft` are null or `{"predicate", "kind", "composition", "rules":
/// [{"text", "scope", "style"}], "held", "held_reference"}`: `predicate` is the `FilterRef` that names it, null for a draft
/// that a newer candidate supersedes, and `held` how many IDs a frozen filter holds, null for a live one. `layer` is null or
/// what `structure.layer` wrote, `{"predicate", "cell", "layer"}`, which `filter.preview` counts beside the filter. `counting`
/// lists the counts that wait or run, `{"job", "predicate"}`, and `previews` the kept ones, newest first, `{"preview",
/// "predicate", "revision", "fresh", "counts"}`: what something changed is not `fresh`, and has no `counts`. `saved` lists
/// `{"name", "filter", "usable", "code", "message"}`.
///
/// `applied` is `{"state", "code", "message", "filter", "shown"}`: `none`, `active` or `unavailable`, which has a code, and the
/// filter in the form of a candidate, whose `predicate` is what `filter.save` takes. `shown.state` is `all` without a filter,
/// `counting` while a worker evaluates it for the session's present state, `ready`, or `unavailable`. Only `ready` has
/// `revision`, `work`, `reference`, `left_out` and `hidden_marks`: how much the filter leaves out of the `protected` orbits, of
/// what the open `preview` moves, of what the protection refuses of it (`blocked`) and of the `selected` piece. A pair is
/// `{"pieces", "slots"}`.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6h_filters(handle: *mut ShellHost) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let FiltersNow { applied, listed, session, .. } = shell.turns_read()?.filters_now().ok_or_else(closed)?;
            let layer = session.layer;
            let preset = |preset: &str| json::object([("preset", text(preset)), ("object", text("orbit"))]);
            let counting = |(job, source): (u64, &Value)| {
                json::object([("job", Value::Int(job as i64)), ("predicate", source.clone())])
            };
            let mut draft = listed.draft.clone();
            if let (Value::Object(draft), Some(predicate)) = (&mut draft, layer.draft_filter_ref()) {
                draft.insert("predicate".to_owned(), predicate.to_json());
            }
            let fields = json::object([
                ("revision", layer.revision().to_json()),
                ("context", context_json(layer)),
                ("presets", Value::Array(FILTER_PRESETS.into_iter().map(preset).collect())),
                ("candidate", candidate(layer)),
                ("draft", draft),
                ("layer", listed.layer.clone()),
                ("counting", Value::Array(layer.filter_counts_asked().map(counting).collect())),
                ("previews", Value::Array(layer.filter_previews().rev().map(|one| preview_json(layer, one)).collect())),
                ("applied", applied_json(&session, applied, &listed.applied).map_err(engine)?),
                ("saved", listed.saved.clone()),
            ]);
            answer(shell, fields);
            Ok(())
        })
    }
}

/// Writes to `out` a number that is another one whenever [`m6h_filters`] may answer something else, in this session or
/// another. It is for every frame: it waits for nothing and evaluates nothing. [`M6H_E_UNAVAILABLE`] while a key runs on the
/// key worker: ask again with the next frame.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using, and `out` points to one writable number.
#[no_mangle]
pub unsafe extern "C" fn m6h_filter_serial(handle: *mut ShellHost, out: *mut u64) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            if out.is_null() {
                return Err(invalid("the serial's place is null"));
            }
            if shell.turns.is_none() && shell.keys.flying() {
                return Err((M6H_E_UNAVAILABLE, "a key is under way".to_owned()));
            }
            out.write(shell.turns.as_mut().ok_or_else(closed)?.filter_serial());
            Ok(())
        })
    }
}

/// The fields of a request, of which only `known` may be there.
struct Request(Value);

impl Request {
    /// # Safety
    ///
    /// `bytes` points to `len` readable bytes.
    unsafe fn read(bytes: *const u8, len: usize, known: &[&str]) -> Result<Request, Failure> {
        // SAFETY: the contract.
        let given = unsafe { utf8(bytes, len, "request")? };
        let given = json::parse(given.as_bytes()).map_err(|_| invalid("the request is no JSON"))?;
        Request::of(given, known)
    }

    fn of(given: Value, known: &[&str]) -> Result<Request, Failure> {
        let fields = given.as_object().ok_or_else(|| invalid("the request is no JSON object"))?;
        match fields.keys().find(|name| !known.contains(&name.as_str())) {
            Some(name) => Err(invalid(format!("the request does not know `{name}`"))),
            None => Ok(Request(given)),
        }
    }

    fn get(&self, name: &str) -> Option<&Value> {
        self.0.get(name)
    }

    /// The field `name` as `read` takes it, or `None` when it is not there. A field of another form is refused.
    fn take<T>(&self, name: &str, read: impl Fn(&Value) -> Option<T>) -> Result<Option<T>, Failure> {
        let taken =
            self.get(name).map(|value| read(value).ok_or_else(|| invalid(format!("`{name}` has another form"))));
        taken.transpose()
    }
}

fn nat(value: &Value) -> Option<usize> {
    usize::try_from(value.as_i64()?).ok()
}

/// The rules that a request of [`m6h_filter_prepare`] writes down. Text stays as it was typed; the kernel reads it.
fn rules(request: &Request) -> Result<Vec<FilterRule>, Failure> {
    let given = ["text", "rules", "conditions"].map(|name| request.get(name));
    match given {
        [Some(Value::String(given)), None, None] => Ok(vec![FilterRule::work(given)]),
        [None, Some(Value::Array(given)), None] => given
            .iter()
            .map(|given| {
                let rule = Request::of(given.clone(), &["text", "scope", "style"])?;
                let text = rule.take("text", |value| value.as_str().map(str::to_owned))?;
                let scope = rule.take("scope", |value| match value.as_str()? {
                    "work" => Some(RuleScope::Work),
                    "reference" => Some(RuleScope::Reference),
                    _ => None,
                })?;
                let style = rule.take("style", |value| match value {
                    Value::Null => Some(None),
                    value => value.as_str().map(|style| Some(style.to_owned())),
                })?;
                Ok(FilterRule {
                    text: text.ok_or_else(|| invalid("a rule has a text"))?,
                    scope: scope.unwrap_or(RuleScope::Work),
                    style: style.flatten(),
                })
            })
            .collect(),
        [None, None, Some(given)] => conditions(given),
        _ => Err(invalid("a filter is given by `text`, by `rules` or by `conditions`")),
    }
}

/// The conditions "orbit" and "near a cell" as one rule: the places of any of the orbits, near the cell.
fn conditions(given: &Value) -> Result<Vec<FilterRule>, Failure> {
    let given = Request::of(given.clone(), &["orbits", "near"])?;
    let orbits = given.take("orbits", |value| {
        let orbits: Option<std::collections::BTreeSet<usize>> = value.as_array()?.iter().map(nat).collect();
        orbits.filter(|orbits| orbits.iter().all(|&orbit| orbit < ORBITS) && !orbits.is_empty())
    })?;
    let near = given.take("near", |value| {
        let near = Request::of(value.clone(), &["cell", "how"]).ok()?;
        let cell = near.get("cell").and_then(nat)?;
        let word = match near.get("how").map_or(Some("adjacent"), Value::as_str)? {
            "adjacent" => "adjacent",
            "on" => "cell",
            "cap" => "cap_of",
            "home" => "home_cell",
            _ => return None,
        };
        Some(format!("{word}(C{})", cell + 1))
    })?;
    let orbits = orbits.map(|orbits| {
        let names: Vec<String> = orbits.iter().map(|orbit| format!("O{orbit:02}")).collect();
        if names.len() > 1 && near.is_some() {
            format!("({})", names.join(" | "))
        } else {
            names.join(" | ")
        }
    });
    let both: Vec<String> = orbits.into_iter().chain(near).collect();
    if both.is_empty() {
        return Err(invalid("a condition names an orbit or a cell"));
    }
    Ok(vec![FilterRule::work(both.join(" & "))])
}

/// Makes the editor's candidate from the request (UTF-8 JSON, `len` bytes), and writes nothing: `{"text"}`, `{"rules":
/// [{"text", "scope", "style"}]}` or `{"conditions": {"orbits": [30, 34], "near": {"cell", "how"}}}`, each with `kind`
/// (`query`, `identity` or `position`) and `composition` (`replace`, `intersect`, `union` or `subtract`) if they are not the
/// first ones. `near` means the places on a cell that shares a face with it (`how` is `adjacent`), those `on` it, in its `cap`,
/// or with a piece whose `home` is there.
///
/// The answer is `{"version", "opening", "refused": null, "revision", "candidate"}`: the candidate as [`m6h_filters`] has it, its
/// text in canonical form, and the revision that `filter.preview` takes with its `predicate`. What the solver typed and the
/// kernel does not read answers `{"refused": {"code", "message"}}`, and the candidate before it stands.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using, and `request` points to its readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_filter_prepare(handle: *mut ShellHost, request: *const u8, len: usize) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let request = Request::read(request, len, &["text", "rules", "conditions", "kind", "composition"])?;
            let kinds = [FilterKind::Query, FilterKind::Identity, FilterKind::Position];
            let kind =
                request.take("kind", |value| kinds.into_iter().find(|kind| Some(kind.as_str()) == value.as_str()))?;
            let compositions = [
                FilterComposition::Replace,
                FilterComposition::Intersect,
                FilterComposition::Union,
                FilterComposition::Subtract,
            ];
            let composition = request.take("composition", |value| {
                compositions.into_iter().find(|composition| Some(composition.as_str()) == value.as_str())
            })?;
            let (kind, composition) =
                (kind.unwrap_or(FilterKind::Query), composition.unwrap_or(FilterComposition::Replace));
            let rules = rules(&request)?;
            let layer = shell.turns()?.layer().map_err(|error| (M6H_E_SESSION, error))?;
            // The calls come in the order in which the solver typed, so the layer's own stamps are the generations.
            let made = layer.prepare_filter_rules(&rules, layer.working_orbit(), kind, composition, 0);
            let fields = match made {
                Ok(_) => json::object([
                    ("refused", Value::Null),
                    ("revision", layer.revision().to_json()),
                    ("candidate", candidate(layer)),
                ]),
                Err(error) => refused(&error),
            };
            answer(shell, fields);
            Ok(())
        })
    }
}

/// What a request of [`m6h_filter_members`] and [`m6h_filter_mask`] is about.
enum Asked {
    Preview(Value, CountedSet),
    Applied(Option<Shown>),
}

/// The sets of an applied filter.
#[derive(Clone, Copy)]
enum Shown {
    Set(CountedSet),
    LeftOut,
}

impl Asked {
    fn of(request: &Request) -> Result<Asked, Failure> {
        let set = request.take("set", |value| value.as_str().map(str::to_owned))?;
        let unknown = || invalid("`set` names no set of the filter");
        match request.get("of") {
            Some(Value::String(of)) if of == "applied" => {
                let of_name = |set: String| match set.as_str() {
                    "work" => Ok(Shown::Set(CountedSet::Work)),
                    "reference" => Ok(Shown::Set(CountedSet::ReferenceOnly)),
                    "left_out" => Ok(Shown::LeftOut),
                    _ => Err(unknown()),
                };
                Ok(Asked::Applied(set.map(of_name).transpose()?))
            }
            Some(of) => {
                let of = Request::of(of.clone(), &["preview"])?;
                let preview = of.get("preview").cloned().ok_or_else(|| invalid("`of` names no count"))?;
                let set = set.as_deref().and_then(CountedSet::of_name).ok_or_else(unknown)?;
                Ok(Asked::Preview(preview, set))
            }
            None => Err(invalid("`of` is \"applied\" or a preview")),
        }
    }
}

/// The present selection of what was asked for, or why there is none.
fn selection<'a>(session: &Session<'a>, applied: &'a Applied, asked: &Asked) -> Result<&'a Selection, Error> {
    let stale = |detail: &str| Error::new(code::STALE_FILTER_PREVIEW, detail);
    match asked {
        Asked::Preview(reference, _) => {
            let kept = session.layer.filter_previews().find(|kept| kept.reference() == *reference);
            let kept = kept.filter(|kept| session.layer.filter_fresh(kept));
            kept.map(|kept| &**kept.selection()).ok_or_else(|| stale("this count is no longer of the present state"))
        }
        Asked::Applied(_) => match applied {
            Applied::Ready(_, selection) => Ok(selection),
            Applied::None => Err(stale("no filter is applied")),
            Applied::Counting(_) => Err(stale("the applied filter is evaluated for the present state")),
            Applied::Failed(_, error) => Err(error.clone()),
            Applied::Unavailable(reason) => {
                let (code, message) = unavailable(reason);
                Err(Error::new(code, message))
            }
        },
    }
}

/// One page of the places that a number counts, with what is in them now. The request (UTF-8 JSON, `len` bytes) is `{"of",
/// "set", "from", "count"}`: `of` is `{"preview": <the FilterPreviewRef>}` with a name in its `counts`, or `"applied"` with
/// `work`, `reference` or `left_out`; `from` is 0 and `count` [`MEMBERS_PAGE`], the most, if they are not given.
///
/// The answer is `{"version", "opening", "refused": null, "revision", "total", "from", "members": [{"position", "position_name",
/// "slots", "piece", "piece_name", "stickers"}]}` by ascending position, and `total` the number itself. A count that is no longer
/// of the present, and an applied filter that is not `ready`, answers `{"refused": {"code", "message"}}`.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using, and `request` points to its readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_filter_members(handle: *mut ShellHost, request: *const u8, len: usize) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let request = Request::read(request, len, &["of", "set", "from", "count"])?;
            let asked = Asked::of(&request)?;
            let from = request.take("from", nat)?.unwrap_or(0);
            let count = request.take("count", |value| nat(value).filter(|&count| count <= MEMBERS_PAGE))?;
            let count = count.unwrap_or(MEMBERS_PAGE);
            let FiltersNow { applied, tables, session, .. } = shell.turns_read()?.filters_now().ok_or_else(closed)?;
            let fields = match selection(&session, applied, &asked) {
                Err(error) => refused(&error),
                Ok(selection) => {
                    let unknown = || invalid("the count does not know this number");
                    let members: Vec<Member<'_>> = match asked {
                        Asked::Preview(_, set) | Asked::Applied(Some(Shown::Set(set))) => {
                            selection.members(set).ok_or_else(unknown)?.collect()
                        }
                        Asked::Applied(Some(Shown::LeftOut)) => {
                            selection.places(|position| !selection.has(CountedSet::Visible, position)).collect()
                        }
                        Asked::Applied(None) => return Err(invalid("`set` names no set of the filter")),
                    };
                    let page = members.iter().skip(from).take(count).map(|member| member_json(tables, member));
                    json::object([
                        ("refused", Value::Null),
                        ("revision", session.layer.revision().to_json()),
                        ("total", CountPair::of(members.iter().copied()).to_json()),
                        ("from", number(from)),
                        ("members", Value::Array(page.collect())),
                    ])
                }
            };
            answer(shell, fields);
            Ok(())
        })
    }
}

fn member_json(tables: Option<&SyncFilterEvaluator>, member: &Member<'_>) -> Value {
    let name = |object| {
        let name = tables.and_then(|tables| tables.typed_name(object));
        name.map_or(Value::Null, |name| text(&name))
    };
    let ids = |ids: &mut dyn Iterator<Item = u32>| Value::Array(ids.map(|id| number(id as usize)).collect());
    json::object([
        ("position", number(member.position)),
        ("position_name", name(Object::Position(member.position))),
        ("slots", ids(&mut member.slots.iter().copied())),
        ("piece", number(member.piece)),
        ("piece_name", name(Object::Piece(member.piece))),
        ("stickers", ids(&mut member.stickers())),
    ])
}

/// What [`m6h_filter_members`] lists, as one byte per piece (`count` = 177,120), for a style of [`crate::m6h_set_piece_style`]:
/// `out_revision` is the engine revision whose state it is of. A preview's set gives 1 for a piece in it and else 0. The
/// applied filter needs no `set` and gives [`MASK_OUT`], [`MASK_WORK`] or [`MASK_REFERENCE`] in the low two bits, with
/// [`MASK_PROTECTED`], [`MASK_PREVIEW`], [`MASK_BLOCKED`] and [`MASK_SELECTED`].
///
/// [`M6H_E_UNAVAILABLE`] writes nothing: there is no such mask of the present state now, or the display has not been given that
/// state yet. Ask again after a pump, and keep no older mask as the present one.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `request` points to its readable bytes, `out` to `count` writable
/// bytes and `out_revision` to one writable number.
#[no_mangle]
pub unsafe extern "C" fn m6h_filter_mask(
    handle: *mut ShellHost,
    request: *const u8,
    len: usize,
    out: *mut u8,
    count: u32,
    out_revision: *mut u64,
) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let request = Request::read(request, len, &["of", "set"])?;
            let asked = Asked::of(&request)?;
            if out.is_null() || out_revision.is_null() || count as usize != PIECES {
                return Err(invalid("a mask holds one byte per piece, beside its revision"));
            }
            let absent = |error: Error| (M6H_E_UNAVAILABLE, format!("{}: {}", error.code, error.detail));
            let FiltersNow { applied, session, .. } = shell.turns_read()?.filters_now().ok_or_else(closed)?;
            let selection = selection(&session, applied, &asked).map_err(absent)?;
            let state = selection.state().digest().to_owned();
            let mask = match asked {
                Asked::Applied(None) => Picture::of(&session, selection).map_err(engine)?.mask,
                Asked::Applied(Some(_)) => return Err(invalid("the applied filter's mask has all its sets")),
                Asked::Preview(_, set) => {
                    let members = selection.members(set);
                    let mut mask = vec![0; PIECES];
                    members
                        .ok_or_else(|| invalid("the count does not know this number"))?
                        .for_each(|m| mask[m.piece] = 1);
                    mask
                }
            };
            if shell.digests.get(&shell.assigned) != Some(&state) {
                return Err((M6H_E_UNAVAILABLE, "the display has not been given this state yet".to_owned()));
            }
            std::ptr::copy_nonoverlapping(mask.as_ptr(), out, PIECES);
            out_revision.write(shell.assigned);
            Ok(())
        })
    }
}

/// Presses `orbit.switch` for the solver, on the way of every ordinary row (`services.rs`), and says in words which roles of
/// the orbit before it let go, or why it is refused.
fn switch(shell: &mut ShellHost, orbit: Option<usize>) -> Result<Result<Value, Error>, Failure> {
    let Some(orbit) = orbit else {
        let words = "the working orbit is left by a switch to another orbit";
        return Ok(Err(Error::new(code::NAMED_OBJECT_INVALID, words)));
    };
    let turns = shell.turns()?;
    let roles = turns.layer().map_err(|error| (M6H_E_SESSION, error))?.roles().map_err(engine)?;
    let sent = turns.send("orbit.switch", json::object([("orbit", number(orbit))]));
    shell.reconcile();
    let answered = sent.map_err(|error| (M6H_E_HOST, error))?;
    let _ = shell.sync_preview();
    let [a, b] = roles.buffers;
    let held = [("the Target", roles.target.is_some()), ("buffer A", a.is_some()), ("buffer B", b.is_some())];
    let gone: Vec<&str> = held.into_iter().filter_map(|(role, held)| held.then_some(role)).collect();
    let words = match gone.as_slice() {
        [] => None,
        [one] => Some(format!("Let go: {one}. Undo brings it back.")),
        [all @ .., last] => Some(format!("Let go: {} and {last}. Undo brings them back.", all.join(", "))),
    };
    Ok(match answered.map(|receipt| receipt.status) {
        Ok(Status::Completed(_)) => Ok(words.map_or(Value::Null, Value::String)),
        Ok(Status::Refused(error) | Status::Failed(error)) | Err(error) => Err(error),
        Ok(status) => return Err((M6H_E_HOST, format!("the switch of the orbit ended {}", status.name()))),
    })
}

/// Says what `active` and `buffer` (`working_orbit`), and `selected` (`selected_piece`) mean in a filter, and whether the working
/// orbit's buffers are shown for reference beside a filter that leaves them out (`reference_buffers`). The request (UTF-8 JSON,
/// `len` bytes) names any of the three; an ID or null. It moves nothing and changes no filter; one that reads what changed is
/// evaluated again. The answer is `{"version", "opening", "refused": null, "context", "let_go"}` as they are now, or
/// `{"refused"}` with nothing changed.
///
/// The working orbit is the solver's record (`roles.rs`), so another number is a press of `orbit.switch`: one action of the
/// history, with its receipt, refused as any row is. It lets the Target and the buffers of the orbit before go, and
/// `let_go` says which in words, or is null when nothing went; one undo brings all back. The number that stands already
/// writes nothing. No orbit is no number to switch to: null is refused while one stands. The call is for a press of the
/// solver alone, never for a refresh.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using, and `request` points to its readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6h_filter_context(handle: *mut ShellHost, request: *const u8, len: usize) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_host(handle, |shell| {
            let request = Request::read(request, len, &["working_orbit", "selected_piece", "reference_buffers"])?;
            let id = |value: &Value| if *value == Value::Null { Some(None) } else { nat(value).map(Some) };
            let (orbit, piece) = (request.take("working_orbit", id)?, request.take("selected_piece", id)?);
            let buffers = request.take("reference_buffers", |value| match value {
                Value::Bool(shown) => Some(*shown),
                _ => None,
            })?;
            let layer = shell.turns()?.layer().map_err(|error| (M6H_E_SESSION, error))?;
            let there = |id: Option<Option<usize>>, end| id.flatten().is_none_or(|id| id < end);
            let fields = if there(orbit, ORBITS) && there(piece, PIECES) {
                // The switch comes first: where it is refused, nothing else changes either.
                let let_go = match orbit.filter(|orbit| *orbit != layer.working_orbit()) {
                    Some(orbit) => match switch(shell, orbit)? {
                        Ok(let_go) => let_go,
                        Err(error) => {
                            answer(shell, refused(&error));
                            return Ok(());
                        }
                    },
                    None => Value::Null,
                };
                let layer = shell.turns()?.layer().map_err(|error| (M6H_E_SESSION, error))?;
                // Setting what stands already would end the counts that read it.
                if let Some(piece) = piece.filter(|piece| *piece != layer.selected_piece()) {
                    layer.set_selected_piece(piece).map_err(engine)?;
                }
                let policy = buffers.map(|show_reference_buffers| FilterDisplayPolicy { show_reference_buffers });
                if let Some(policy) = policy.filter(|policy| *policy != layer.filter_display_policy()) {
                    layer.set_filter_display_policy(policy);
                }
                json::object([("refused", Value::Null), ("context", context_json(layer)), ("let_go", let_go)])
            } else {
                refused(&Error::new(code::NAMED_OBJECT_INVALID, "no orbit or no piece has this ID"))
            };
            answer(shell, fields);
            Ok(())
        })
    }
}
