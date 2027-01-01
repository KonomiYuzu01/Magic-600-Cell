//! A solver's customisation as one confirmed step of the layout history (K2's package C2; draft).
//!
//! A script stages a list of closed [`Operation`]s and nothing else. The host's planner (`c600-overlay`) turns the list
//! into one [`Change`] of the customisation overlay and stages it in the layer
//! ([`CommandLayer::stage_customisation`](crate::CommandLayer::stage_customisation)), which chooses the row and its
//! arguments: a list with one change uses that change's own row, edits of keys use `keymap.edit`, and everything else
//! is one `work.layout.set`. The solver's own press then does two things in the host: it approves the staged change
//! ([`CommandLayer::approve_customisation`](crate::CommandLayer::approve_customisation)) and invokes the row.
//!
//! - A set of keys that the solver reads in from a file (`file.keymap.apply`, ADR-D01.74) is staged, confirmed and
//!   recorded in the same way ([`CommandLayer::stage_key_set`](crate::CommandLayer::stage_key_set)); its change says the
//!   file's name and digest in the place of a run ([`Origin`]).
//! - The ten rows of [`CUSTOMISATION_ROWS`] are the layer's own while no entry serves them. No run invokes one, a
//!   playback waits at one, and the `confirm` argument alone is no consent: the approval is held by the host, names one
//!   staged change by its [`Reference`] and is spent the moment any of the ten rows is invoked, whatever the answer is.
//! - An invocation is refused, writing nothing, when nothing is staged (`KN5:input.row_not_built`), when no approval is
//!   held (`KN5:input.confirmation_required`), and when it is not the staged row with the staged arguments, or the
//!   epoch, the change record or the overlay in force changed since (`KN5:stale.revision_changed`).
//! - An admitted change is one workspace transaction with `confirm: true` that writes the one record
//!   [`OVERLAY_RECORD`]: the whole value of each part of the overlay that changes, before and after, the content
//!   digests of the overlay it leads from and to, and the run or the file that asked for it. Its result is the
//!   payload's digest, which a replay computes again. A change of the arrangement alone, a choice of a layout or another
//!   form of one, stands in no history and writes [`LAYOUT_RECORD`] in the same form. Names under `overlay/` are the
//!   customisations': no other row or job writes one. A session from before this rule may hold one that another row
//!   wrote, or an entry that served one of the ten; it is plain data there, and never a step.
//! - One answer decides whether a step may be made, for a new change, an undo and a redo alike: none is while the
//!   customisations are not in use. Otherwise a layout choice alone can be stepped independently. A settings step
//!   requires one of its two settings, and a protected settings entry keeps its way back even across intervening
//!   layout choices. The settings are the step's also where the solve arranged the window since ([`arranged`]).
//! - A piece filter is no part of the overlay. A run may ask for one ([`FilterAsk`]) and for nothing beside it: the
//!   window then does what a press on the preset's or the saved filter's own button does, which stages and counts a
//!   draft, and the solver applies it. A key may be bound to such a press ([`Operation::BindFilter`]).
//! - The host takes each live step once ([`CommandLayer::take_overlay_step`](crate::CommandLayer::take_overlay_step))
//!   and reports the current file ([`CommandLayer::set_overlay`](crate::CommandLayer::set_overlay)). Replay rebuilds
//!   the latest settings and selection independently and never asks the host to publish.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};

use c600_kernel::json::{self, Value};
use c600_kernel::ORBITS;

use crate::documents::{CheckedFile, Made};
use crate::filter::{FILTER_LOAD_ROW, FILTER_PRESETS, FILTER_PRESET_ROW};
use crate::receipt::{code, digest, Error};
use crate::store::{Transaction, TransactionKind};
use crate::table::Row;
use crate::workspace::{RecordValue, RecordWrite};

pub const LAYOUT_SET_ROW: &str = "work.layout.set";
pub const LAYOUT_RESET_ROW: &str = "work.layout.reset";
pub const DENSITY_ROW: &str = "density.preset.set";
pub const THEME_ROW: &str = "theme.select";
pub const THEME_TUNE_ROW: &str = "theme.tune";
pub const KEYMAP_EDIT_ROW: &str = "keymap.edit";
pub const KEYMAP_DEFAULTS_ROW: &str = "keymap.defaults";
pub const KEYMAP_NAME_ROW: &str = "keymap.name";
pub const KEYMAP_SAVE_ROW: &str = "keymap.save";
pub const KEYMAP_APPLY_ROW: &str = "file.keymap.apply";

/// The stored rows that the layer runs itself while no entry serves them.
pub const CUSTOMISATION_ROWS: [&str; 10] = [
    LAYOUT_SET_ROW,
    LAYOUT_RESET_ROW,
    DENSITY_ROW,
    THEME_ROW,
    THEME_TUNE_ROW,
    KEYMAP_EDIT_ROW,
    KEYMAP_DEFAULTS_ROW,
    KEYMAP_NAME_ROW,
    KEYMAP_SAVE_ROW,
    KEYMAP_APPLY_ROW,
];

/// The prefix of the record names a customisation reserves.
pub const OVERLAY_PREFIX: &str = "overlay/";
/// The record that holds the last customisation.
pub const OVERLAY_RECORD: &str = "overlay/change";
/// The record that holds the last change of the arrangement alone, since such a change stands in no history (ADR-D01.14;
/// owner, 31 December 2026). It has a name of its own, so that the change writes over no step of the settings and ends
/// none. An older journal's is a step of the layout history and wrote [`OVERLAY_RECORD`].
pub const LAYOUT_RECORD: &str = "overlay/layout";
/// The provenance block of the record: the solver's own confirmation wrote it.
pub const OVERLAY_PROVENANCE: &str = "overlay.change";
/// The format of the record's payload.
pub const CHANGE_FORMAT: &str = "overlay-change-1";
/// The most operations of one change.
pub const OPERATIONS: usize = 64;
/// The density presets.
pub const DENSITIES: [&str; 3] = ["compact", "default", "comfortable"];
/// The ids of the layouts that the program ships (`tools/looklab/data/design/workspaces.json`). Every other layout is the
/// solver's own, and the window makes its id from the name that they gave it.
pub const SHIPPED_LAYOUTS: [&str; 6] = ["solve", "script", "analyse", "reference", "finish-", "gallery"];
/// The places a key is bound in, as the design key map has them.
pub const CONTEXTS: [&str; 5] = ["global", "global-view", "local-view", "editor", "preview"];
/// Why an unrelated action cannot discard a protected history entry.
pub const BEHIND: &str = "this would remove the way back for a change that is not known to be in use";
/// The author class of a run that may ask for a change: the solver's own program (BND.18).
const OWN: &str = "own";
/// The longest text of an operation, in characters.
const MAX_TEXT: usize = 128;
/// The longest name of a set of keys, in characters, as the overlay's reader takes any text of a file.
const KEYS_NAME: usize = 200;

/// The parts of the overlay that a change may hold, and the window's layout in use, which no file keeps.
const KEYMAP: &str = "keymap";
const LAYOUT: &str = "layout";
const LAYOUTS: &str = "layouts";
const THEME: &str = "theme";

/// Whether the layer runs `row` itself: one of the ten rows that no entry serves.
pub(crate) fn native(row: &Row) -> bool {
    row.overlay.is_none() && CUSTOMISATION_ROWS.contains(&row.id.as_str())
}

/// A press on a preset of the piece filter or on a saved filter, which a script may ask for or bind to a key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilterAsk {
    /// One of [`FILTER_PRESETS`] for an orbit, or for the working orbit of the moment.
    Preset { preset: String, orbit: Option<u8> },
    Load { name: String },
}

/// The word that stands for the working orbit where an orbit is named.
const WORKING: &str = "working";

impl FilterAsk {
    /// The filter that a run asks for: `Ok(None)` when none of `operations` asks for one. A run asks for one filter and
    /// changes nothing else, so that the solver never confirms a filter as a part of something else.
    pub fn in_run(operations: &Value) -> Result<Option<FilterAsk>, String> {
        let list = operations.as_array().unwrap_or_default();
        let asks = |value: &&Value| {
            value.as_object().and_then(|fields| fields.get("op")?.as_str()).is_some_and(|op| {
                matches!(op, "filter_preset" | "filter_load")
            })
        };
        match (list.iter().filter(asks).count(), list) {
            (0, _) => Ok(None),
            (1, [one]) => {
                let fields = one.as_object().filter(|fields| fields.get("version") == Some(&Value::Int(1)));
                let read = fields.and_then(|fields| {
                    let (ask, own) = FilterAsk::from_fields(fields, fields.get("op")? == &Value::String("filter_load".into()))?;
                    (fields.len() == own + 2).then_some(ask)
                });
                read.map(Some).ok_or_else(|| {
                    format!("a filter needs one of {} and an orbit from 0 to 34, or a saved name", FILTER_PRESETS.join(", "))
                })
            }
            _ => Err("a run that asks for a filter asks for one filter and changes nothing else".to_owned()),
        }
    }

    /// The filter that `fields` name, and how many fields that takes.
    fn from_fields(fields: &BTreeMap<String, Value>, saved: bool) -> Option<(FilterAsk, usize)> {
        if saved {
            // A key's argument has no `|`, so neither has a name here.
            let name = fields.get("name").and_then(line).filter(|name| !name.contains('|') && name.trim() == name)?;
            return Some((FilterAsk::Load { name }, 1));
        }
        let preset = fields.get("preset")?.as_str().filter(|preset| FILTER_PRESETS.contains(preset))?.to_owned();
        match fields.get("orbit") {
            None => Some((FilterAsk::Preset { preset, orbit: None }, 1)),
            Some(orbit) => {
                let orbit = nat(Some(orbit)).filter(|orbit| *orbit < ORBITS as u64)? as u8;
                Some((FilterAsk::Preset { preset, orbit: Some(orbit) }, 2))
            }
        }
    }

    /// Reads what [`FilterAsk::argument`] writes for `row`, and nothing else.
    pub fn read(row: &str, argument: &str) -> Option<FilterAsk> {
        let ask = match row {
            FILTER_PRESET_ROW => {
                let (preset, orbit) = argument.split_once(' ')?;
                let orbit = match orbit {
                    WORKING => None,
                    named => Some(named.strip_prefix('O')?.parse().ok().filter(|orbit| usize::from(*orbit) < ORBITS)?),
                };
                FILTER_PRESETS.contains(&preset).then(|| FilterAsk::Preset { preset: preset.to_owned(), orbit })?
            }
            FILTER_LOAD_ROW => {
                let fields = json::object([("name", Value::String(argument.to_owned()))]);
                FilterAsk::from_fields(fields.as_object()?, true)?.0
            }
            _ => return None,
        };
        (ask.argument() == argument).then_some(ask)
    }

    /// The row that the press runs.
    pub fn row(&self) -> &'static str {
        match self {
            FilterAsk::Preset { .. } => FILTER_PRESET_ROW,
            FilterAsk::Load { .. } => FILTER_LOAD_ROW,
        }
    }

    /// The row's argument as the command line takes it: `unsolved-in-orbit O33`, `orbit working` or the saved name.
    pub fn argument(&self) -> String {
        match self {
            FilterAsk::Preset { preset, orbit: Some(orbit) } => format!("{preset} O{orbit:02}"),
            FilterAsk::Preset { preset, orbit: None } => format!("{preset} {WORKING}"),
            FilterAsk::Load { name } => name.clone(),
        }
    }

    /// What a key with this press is called.
    pub fn label(&self) -> String {
        match self {
            FilterAsk::Preset { preset, orbit } => {
                let what = match preset.as_str() {
                    "unsolved-in-orbit" => "Unsolved in ",
                    "orientation-wrong-in-orbit" => "Turned wrong in ",
                    _ => "Only ",
                };
                format!("{what}{}", orbit.map_or("the working orbit".to_owned(), |orbit| format!("O{orbit:02}")))
            }
            FilterAsk::Load { name } => format!("Filter: {name}"),
        }
    }
}

/// One change that a script asks for, in its closed form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Operation {
    /// The pair of main views in the layout in use: side by side or stacked, with the first view's part in thousandths.
    Pair {
        stacked: bool,
        share_permille: i64,
    },
    UseLayout {
        id: String,
    },
    ResetLayout {
        id: String,
    },
    Density {
        preset: String,
    },
    Bind {
        context: String,
        chord: String,
        target: String,
    },
    /// A key that presses a preset or a saved filter.
    BindFilter {
        context: String,
        chord: String,
        ask: FilterAsk,
    },
    Unbind {
        context: String,
        chord: String,
    },
    KeyDefaults,
    KeyName {
        name: String,
    },
    ThemeSelect {
        family: String,
    },
    /// The system's own theme family.
    ThemeSystem,
    ThemeTune {
        family: String,
        knob: String,
        millionths: i64,
    },
}

impl Operation {
    /// Reads an operation: exactly the fields of its `op`, with `version` 1.
    pub fn from_json(value: &Value) -> Option<Operation> {
        let fields = value.as_object()?;
        (fields.get("version") == Some(&Value::Int(1))).then_some(())?;
        let line = |name: &str| fields.get(name).and_then(line);
        let id = |name: &str| line(name).filter(|text| is_id(text));
        let (operation, own) = match fields.get("op")?.as_str()? {
            "pair" => {
                let stacked = match fields.get("direction")?.as_str()? {
                    "side" => false,
                    "stacked" => true,
                    _ => return None,
                };
                let share_permille = fields.get("share_permille")?.as_i64().filter(|n| (200..=800).contains(n))?;
                (Operation::Pair { stacked, share_permille }, 2)
            }
            "use_layout" => (Operation::UseLayout { id: id("id")? }, 1),
            "reset_layout" => (Operation::ResetLayout { id: id("id")? }, 1),
            "density" => (Operation::Density { preset: fields.get("preset").and_then(density)? }, 1),
            "bind" => {
                let target = line("target")?;
                (
                    Operation::Bind {
                        context: fields.get("context").and_then(context)?,
                        chord: line("chord")?,
                        target,
                    },
                    3,
                )
            }
            op @ ("bind_preset" | "bind_load") => {
                let (ask, own) = FilterAsk::from_fields(fields, op == "bind_load")?;
                let context = fields.get("context").and_then(context)?;
                (Operation::BindFilter { context, chord: line("chord")?, ask }, 2 + own)
            }
            "unbind" => {
                (Operation::Unbind { context: fields.get("context").and_then(context)?, chord: line("chord")? }, 2)
            }
            "key_defaults" => (Operation::KeyDefaults, 0),
            "key_name" => (Operation::KeyName { name: line("name")? }, 1),
            "theme_select" => (Operation::ThemeSelect { family: id("family")? }, 1),
            "theme_system" => (Operation::ThemeSystem, 0),
            "theme_tune" => {
                let millionths = fields.get("millionths")?.as_i64()?;
                (Operation::ThemeTune { family: id("family")?, knob: line("knob")?, millionths }, 3)
            }
            _ => return None,
        };
        (fields.len() == own + 2).then_some(operation)
    }

    /// Reads a run's operations in order: one to [`OPERATIONS`] of them, or the first one that is malformed.
    pub fn list(value: &Value) -> Result<Vec<Operation>, String> {
        let list = value.as_array().ok_or("the changes are not a list")?;
        if list.is_empty() || list.len() > OPERATIONS {
            return Err(format!("expected 1 to {OPERATIONS} changes"));
        }
        let one =
            |(i, value)| Operation::from_json(value).ok_or(format!("change {} is not one of the known changes", i + 1));
        list.iter().enumerate().map(one).collect()
    }

    /// The edit of the keys, as `keymap.edit`'s candidate lists it.
    fn edit(&self) -> Option<Value> {
        let text = |text: &String| Value::String(text.clone());
        match self {
            Operation::Bind { context, chord, target } => {
                Some(json::object([("chord", text(chord)), ("context", text(context)), ("target", text(target))]))
            }
            Operation::BindFilter { context, chord, ask } => Some(json::object([
                ("argument", Value::String(ask.argument())),
                ("chord", text(chord)),
                ("context", text(context)),
                ("target", Value::String(ask.row().to_owned())),
            ])),
            Operation::Unbind { context, chord } => {
                Some(json::object([("chord", text(chord)), ("context", text(context))]))
            }
            _ => None,
        }
    }
}

/// A text of one line that is not empty.
fn line(value: &Value) -> Option<String> {
    let text = value.as_str()?;
    let fits = !text.trim().is_empty() && text.chars().count() <= MAX_TEXT && !text.chars().any(char::is_control);
    fits.then(|| text.to_owned())
}

fn is_id(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= MAX_TEXT
        && text.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"-_".contains(&byte))
}

fn density(value: &Value) -> Option<String> {
    value.as_str().filter(|text| DENSITIES.contains(text)).map(str::to_owned)
}

fn context(value: &Value) -> Option<String> {
    value.as_str().filter(|text| CONTEXTS.contains(text)).map(str::to_owned)
}

fn sha256(value: Option<&Value>) -> Option<String> {
    let text = value?.as_str()?;
    let hex = text.len() == 64 && text.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
    hex.then(|| text.to_owned())
}

fn nat(value: Option<&Value>) -> Option<u64> {
    value.and_then(Value::as_i64).and_then(|n| u64::try_from(n).ok())
}

/// Whether `value` has the form of `ty`, one of the types of the ten rows, or `None` for another type.
///
/// - `LayoutRef` and `CheckedBindingsRef`: a [`Reference`].
/// - `KeymapRevisionRef`: `{"digest": 64 hexadecimal digits, "revision": Nat}`, the digest of the overlay's key part and
///   how often the customisations' two records were written.
/// - `DensityPresetId`: one of [`DENSITIES`]. `ThemeFamilyId`: lower-case letters, digits, `-` and `_`.
/// - `ThemeSeedKnobs`: an object with one knob or more, each a whole number of millionths.
/// - `BindingEdits`: a list of one to [`OPERATIONS`] edits, each `{"chord", "context", "target"}`, for a key that
///   presses a filter `{"argument", "chord", "context", "target"}` as [`FilterAsk`] writes the two, or, for a key that is
///   taken away, `{"chord", "context"}`.
pub(crate) fn form(ty: &str, value: &Value) -> Option<bool> {
    let edit = |value: &Value| {
        value.as_object().is_some_and(|fields| {
            let given = |name: &str| fields.get(name).is_some_and(|value| line(value).is_some());
            let target = fields.contains_key("target");
            let word = |name: &str| fields.get(name).and_then(Value::as_str);
            let argument = fields.contains_key("argument");
            fields.len() == 2 + usize::from(target) + usize::from(argument)
                && (!argument || word("target").zip(word("argument")).and_then(|(row, at)| FilterAsk::read(row, at)).is_some())
                && given("chord")
                && fields.get("context").and_then(context).is_some()
                && (!target || given("target"))
        })
    };
    Some(match ty {
        "LayoutRef" | "CheckedBindingsRef" => Reference::from_json(value).is_some(),
        "KeymapRevisionRef" => value.as_object().is_some_and(|fields| {
            fields.len() == 2 && nat(fields.get("revision")).is_some() && sha256(fields.get("digest")).is_some()
        }),
        "DensityPresetId" => density(value).is_some(),
        "ThemeFamilyId" => value.as_str().is_some_and(is_id),
        "ThemeSeedKnobs" => value.as_object().is_some_and(|knobs| {
            let named = |name: &String| line(&Value::String(name.clone())).is_some();
            !knobs.is_empty() && knobs.iter().all(|(name, value)| named(name) && value.as_i64().is_some())
        }),
        "BindingEdits" => {
            value.as_array().is_some_and(|edits| (1..=OPERATIONS).contains(&edits.len()) && edits.iter().all(edit))
        }
        _ => return None,
    })
}

/// What names one staged change: `{"digest", "id", "revision"}`. Only the layer makes one, and it is valid only while
/// that change is staged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    pub id: u64,
    /// How often the customisations' two records had been written when the change was staged.
    pub revision: u64,
    /// The digest of the operations, the change, the session and the epoch.
    pub digest: String,
}

impl Reference {
    pub fn from_json(value: &Value) -> Option<Reference> {
        let fields = value.as_object().filter(|fields| fields.len() == 3)?;
        Some(Reference {
            id: nat(fields.get("id"))?,
            revision: nat(fields.get("revision"))?,
            digest: sha256(fields.get("digest"))?,
        })
    }

    pub fn to_json(&self) -> Value {
        json::object([
            ("digest", Value::String(self.digest.clone())),
            ("id", Value::Int(self.id as i64)),
            ("revision", Value::Int(self.revision as i64)),
        ])
    }
}

/// The parts of the overlay that a change touches, each with its whole value.
pub type Parts = BTreeMap<String, Value>;

/// The run of the solver's own checked entry that asked for a change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub module: String,
    pub entry: String,
    /// The digest of the checked program, with everything it uses.
    pub closure: String,
    /// The digest of its text.
    pub source: String,
    /// The identity of the policy that it ran under, if any.
    pub policy: Option<String>,
}

impl Run {
    /// Reads `{"author", "closure", "entry", "module", "policy", "source"}`, where the author is the solver.
    pub fn from_json(value: &Value) -> Option<Run> {
        let fields = value.as_object().filter(|fields| fields.len() == 6)?;
        (fields.get("author")?.as_str() == Some(OWN)).then_some(())?;
        Some(Run {
            module: line(fields.get("module")?)?,
            entry: line(fields.get("entry")?)?,
            closure: sha256(fields.get("closure"))?,
            source: sha256(fields.get("source"))?,
            policy: match fields.get("policy")? {
                Value::Null => None,
                policy => Some(line(policy)?),
            },
        })
    }

    pub fn to_json(&self) -> Value {
        let text = |text: &String| Value::String(text.clone());
        json::object([
            ("author", Value::String(OWN.to_owned())),
            ("closure", text(&self.closure)),
            ("entry", text(&self.entry)),
            ("module", text(&self.module)),
            ("policy", self.policy.as_ref().map_or(Value::Null, text)),
            ("source", text(&self.source)),
        ])
    }
}

/// Where a change comes from. The record names one of the two, `run` or `keys`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    Run(Run),
    /// A set of keys that the solver read in: its name, and the digest of the file's bytes that were checked. The record
    /// has no place of the file.
    Keys {
        name: String,
        sha256: String,
    },
}

impl Origin {
    /// The field of the record's payload that names the origin, with its value.
    fn field(&self) -> (&'static str, Value) {
        match self {
            Origin::Run(run) => ("run", run.to_json()),
            Origin::Keys { name, sha256 } => (
                "keys",
                json::object([("name", Value::String(name.clone())), ("sha256", Value::String(sha256.clone()))]),
            ),
        }
    }

    /// The origin that a payload's `fields` name.
    fn of(fields: &BTreeMap<String, Value>) -> Option<Origin> {
        match (fields.get("run"), fields.get("keys")) {
            (Some(run), None) => Run::from_json(run).map(Origin::Run),
            (None, Some(keys)) => {
                let keys = keys.as_object().filter(|keys| keys.len() == 2)?;
                let name = keys.get("name")?.as_str().filter(|name| !name.trim().is_empty())?.to_owned();
                let fits = name.chars().count() <= KEYS_NAME && !name.chars().any(char::is_control);
                fits.then_some(())?;
                Some(Origin::Keys { name, sha256: sha256(keys.get("sha256"))? })
            }
            _ => None,
        }
    }

    pub fn run(&self) -> Option<&Run> {
        match self {
            Origin::Run(run) => Some(run),
            Origin::Keys { .. } => None,
        }
    }
}

/// The solver's keys as the host has them in force, for the two rows that write a set of keys to a file and check one
/// (`file.keymap.export`, `file.keymap.check`). It is one moment and never changes: a job that began keeps its own.
pub trait KeysInForce: Send + Sync {
    /// The solver's own keys as the overlay file has them, a list: what a `KeymapRevisionRef` digests.
    fn own(&self) -> Value;
    /// The whole file that `destination` is to have. It holds the keys of this moment.
    fn file(&self, destination: &str) -> Made;
    /// The most bytes that a set of keys has.
    fn limit(&self) -> usize;
    /// What reading `bytes` in would do to the keys, as `file.keymap.check` answers it, or why the file is refused whole.
    /// It changes nothing.
    fn check(&self, bytes: &[u8]) -> Result<Value, Error>;
    /// The check of `file` with those `bytes` was answered: from now on the solver may read it in.
    fn keep(&self, file: &CheckedFile, bytes: &[u8]);
}

/// One entry of an overlay file: its field, such as `keymap.global.F7` or `theme.density`, and its value there.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub field: String,
    pub value: Value,
}

impl Entry {
    fn from_json(value: &Value) -> Option<Entry> {
        let fields = value.as_object().filter(|fields| fields.len() == 2)?;
        Some(Entry { field: fields.get("field")?.as_str()?.to_owned(), value: fields.get("value")?.clone() })
    }

    fn to_json(&self) -> Value {
        json::object([("field", Value::String(self.field.clone())), ("value", self.value.clone())])
    }
}

/// A change of the overlay: the content digests of the overlay it leads from and to, and the whole value of every part
/// that changes, before and after. A part is `keymap`, `layouts` or `theme` as the overlay file has it, or `layout`, the
/// id of the layout in use, which the window keeps.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub base: String,
    pub next: String,
    pub before: Parts,
    pub after: Parts,
    /// The entries of the file that the change takes away or replaces and that were not in force when it was made: an
    /// undo puts them back as they were, and does not have to put them in force.
    pub left_out: Vec<Entry>,
    pub origin: Origin,
}

impl Change {
    /// A choice with no settings to write or restore.
    pub fn layout_only(&self) -> bool {
        self.base == self.next && self.after.len() == 1 && self.after.contains_key(LAYOUT)
    }

    /// Whether it sets the keys or the look, and not the arrangement alone.
    pub fn sets(&self) -> bool {
        self.after.keys().any(|part| part != LAYOUT && part != LAYOUTS)
    }

    /// The record's payload.
    pub fn to_payload(&self) -> Value {
        let text = |text: &String| Value::String(text.clone());
        json::object([
            ("format", Value::String(CHANGE_FORMAT.to_owned())),
            ("base", text(&self.base)),
            ("next", text(&self.next)),
            ("before", Value::Object(self.before.clone())),
            ("after", Value::Object(self.after.clone())),
            ("left_out", Value::Array(self.left_out.iter().map(Entry::to_json).collect())),
            self.origin.field(),
        ])
    }

    /// Reads a record's payload ([`Change::to_payload`]); `None` for any other value and for a change of nothing.
    pub fn from_payload(payload: &Value) -> Option<Change> {
        let fields = payload.as_object().filter(|fields| fields.len() == 7)?;
        (fields.get("format")?.as_str() == Some(CHANGE_FORMAT)).then_some(())?;
        let parts = |name: &str| fields.get(name)?.as_object().filter(|parts| parts.iter().all(part)).cloned();
        let change = Change {
            base: sha256(fields.get("base"))?,
            next: sha256(fields.get("next"))?,
            before: parts("before")?,
            after: parts("after")?,
            left_out: fields.get("left_out")?.as_array()?.iter().map(Entry::from_json).collect::<Option<_>>()?,
            origin: Origin::of(fields)?,
        };
        change.sound().then_some(change)
    }

    /// Whether both sides hold the same parts, each of which differs.
    fn sound(&self) -> bool {
        !self.before.is_empty()
            && self.before.len() == self.after.len()
            && self.before.iter().all(|(name, before)| self.after.get(name).is_some_and(|after| after != before))
    }
}

/// Whether `value` is of the kind of the part `name`.
fn part((name, value): (&String, &Value)) -> bool {
    match (name.as_str(), value) {
        (KEYMAP | LAYOUTS, Value::Array(_)) | (THEME, Value::Object(_)) => true,
        (LAYOUT, Value::String(id)) => is_id(id),
        _ => false,
    }
}

/// A change that waits for the solver's confirmation, with the row and the arguments that carry it out.
#[derive(Clone, Debug, PartialEq)]
pub struct Staged {
    pub row: &'static str,
    /// The row's arguments, with `confirm` for a row that has the gate.
    pub args: Value,
    pub reference: Reference,
    pub change: Change,
}

/// The row that carries out `operations`, and its arguments. `keymap` names the keys that the change starts from.
fn route(operations: &[Operation], reference: &Reference, keymap: Value) -> (&'static str, Value) {
    let text = |text: &String| Value::String(text.clone());
    if let Some(edits) = operations.iter().map(Operation::edit).collect::<Option<Vec<Value>>>() {
        let args = [("candidate", Value::Array(edits)), ("confirm", Value::Bool(true)), ("keymap", keymap)];
        return (KEYMAP_EDIT_ROW, json::object(args));
    }
    match operations {
        [Operation::Density { preset }] => (DENSITY_ROW, json::object([("preset", text(preset))])),
        [Operation::ThemeSelect { family }] => (THEME_ROW, json::object([("family", text(family))])),
        [Operation::ThemeSystem] => (THEME_ROW, json::object([])),
        [Operation::ThemeTune { family, knob, millionths }] => {
            let knobs = json::object([(knob.as_str(), Value::Int(*millionths))]);
            (THEME_TUNE_ROW, json::object([("family", text(family)), ("knobs", knobs)]))
        }
        [Operation::KeyDefaults] => (KEYMAP_DEFAULTS_ROW, json::object([("keymap", keymap)])),
        [Operation::KeyName { name }] => (KEYMAP_NAME_ROW, json::object([("keymap", keymap), ("name", text(name))])),
        [Operation::ResetLayout { .. }] => (LAYOUT_RESET_ROW, json::object([("layout", reference.to_json())])),
        _ => (LAYOUT_SET_ROW, json::object([("layout", reference.to_json())])),
    }
}

/// A step of the layout history that changed the customisations: a confirmed change, or its undo or redo.
#[derive(Clone, Debug, PartialEq)]
pub struct OverlayStep {
    /// The action's order in the journal.
    pub order: u64,
    /// The order of the action that made the change, which its undo and redo step.
    pub action: u64,
    /// Whether the step takes the change back.
    pub back: bool,
    pub change: Change,
}

impl OverlayStep {
    /// The content digest of the overlay that the step starts from.
    pub fn from(&self) -> &str {
        if self.back {
            &self.change.next
        } else {
            &self.change.base
        }
    }

    /// The content digest of the overlay that the step leads to.
    pub fn to(&self) -> &str {
        if self.back {
            &self.change.base
        } else {
            &self.change.next
        }
    }

    /// What tells this step from every other one of its session, for what is kept of it elsewhere.
    pub fn digest(&self) -> String {
        digest(&json::object([
            ("action", Value::Int(self.action as i64)),
            ("back", Value::Bool(self.back)),
            ("change", self.change.to_payload()),
            ("order", Value::Int(self.order as i64)),
        ]))
    }

    /// The whole value of each part after the step.
    pub fn parts(&self) -> &Parts {
        if self.back {
            &self.change.before
        } else {
            &self.change.after
        }
    }
}

/// The content digests that `settings`, an overlay's parts as its file has them, have with each of the stored
/// arrangements `known` to a solve in the place of their own, when their own is one of these. No history holds an
/// arrangement (ADR-D01.14), so one that the solve made since a step does not make the settings other ones: the step
/// finds them under the arrangement that it knew. One that came from elsewhere is a change that the solve does not know.
pub fn arranged<'a>(settings: &Value, known: &'a [Value]) -> Vec<(String, &'a Value)> {
    let Some(parts) = settings.as_object().filter(|parts| known.iter().any(|one| parts.get(LAYOUTS) == Some(one)))
    else {
        return Vec::new();
    };
    let mut parts = parts.clone();
    let mut under = |one: &'a Value| {
        parts.insert(LAYOUTS.to_owned(), one.clone());
        (digest(&Value::Object(parts.clone())), one)
    };
    known.iter().map(&mut under).collect()
}

/// The one record of a confirmed change.
pub(crate) fn record(change: &Change) -> RecordWrite {
    let value = RecordValue { payload: change.to_payload(), provenance: OVERLAY_PROVENANCE.to_owned() };
    let name = if change.sets() { OVERLAY_RECORD } else { LAYOUT_RECORD };
    RecordWrite { name: name.to_owned(), value: Some(value) }
}

/// The change that `transaction` is: a completion of one of the ten rows that writes under [`OVERLAY_PREFIX`] with this
/// module's own provenance. It must then be as the live path makes it, confirmed and with its result computed again from
/// the payload, and is an error otherwise. None for every other transaction: a record under the prefix that another row
/// wrote is that row's data, and so is one of an entry that served one of the ten before they were the layer's own,
/// whose gate stored a confirmation too.
pub(crate) fn change_in(transaction: &Transaction) -> Result<Option<Change>, ()> {
    let own = |write: &RecordWrite| {
        write.name.starts_with(OVERLAY_PREFIX)
            && write.value.as_ref().is_some_and(|value| value.provenance == OVERLAY_PROVENANCE)
    };
    let customises = transaction.kind == TransactionKind::Workspace
        && CUSTOMISATION_ROWS.contains(&transaction.row.as_str())
        && transaction.records.iter().any(own);
    if !customises {
        return Ok(None);
    }
    let [RecordWrite { name, value: Some(value) }] = transaction.records.as_slice() else { return Err(()) };
    let change = Change::from_payload(&value.payload).ok_or(())?;
    // An arrangement that stands in the layout history is an older journal's. The first build without that history gave a
    // new form of a layout the name of the settings' changes.
    let nowhere = !change.sets() && transaction.history.is_some();
    let own = if nowhere { name == LAYOUT_RECORD || !change.layout_only() } else { name == OVERLAY_RECORD };
    // A set of keys is read in by its own row, and that row does nothing else.
    let read_in = matches!(change.origin, Origin::Keys { .. }) == (transaction.row == KEYMAP_APPLY_ROW);
    let sound = read_in && transaction.confirm && own && transaction.result.as_ref() == Some(&digest(&value.payload));
    sound.then_some(Some(change)).ok_or(())
}

/// What asks for a change that is staged.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Asked<'a> {
    Operations(&'a [Operation]),
    /// A set of keys, whose file was checked.
    Keys(&'a CheckedFile),
}

/// Where a change is staged and invoked: what a [`Reference`] is bound to.
pub(crate) struct Place<'a> {
    pub session: &'a str,
    pub epoch: u64,
    /// How often the customisations' two records were written.
    pub revision: u64,
}

/// What is in force, as the host saw it last.
#[derive(Debug)]
pub(crate) struct InForce {
    /// The content digest of the settings.
    digest: String,
    /// Whether the entry of the history that led to them needs protection.
    guard: bool,
    /// The settings themselves, where the host gave them, and the digests that they have under the solve's arrangements
    /// ([`arranged`]), made once when a step asks for them.
    settings: Option<Value>,
    under: OnceLock<BTreeSet<String>>,
}

impl InForce {
    pub fn new(digest: String, guard: bool, settings: Option<Value>) -> InForce {
        InForce { digest, guard, settings, under: OnceLock::new() }
    }

    pub fn same(&self, other: &InForce) -> bool {
        (&self.digest, self.guard, &self.settings) == (&other.digest, other.guard, &other.settings)
    }
}

#[derive(Default)]
pub(crate) struct Desk {
    /// What tells this layer from every other one: two openings of one session have two.
    pub instance: Arc<()>,
    issued: u64,
    /// The last observation, including whether the history entry needs protection.
    /// No observation is conservative, including on replay and in safe mode.
    pub overlay: Option<InForce>,
    staged: Option<Staged>,
    /// The change that the solver's press approved; the next invocation of one of the ten rows takes it.
    pub approved: Option<Reference>,
    /// The changes of the journal, by the order of the action that made each.
    changes: BTreeMap<u64, Change>,
    /// Latest directional events, independent even when an undo leaves neither on the undo stack.
    pub settings: Option<OverlayStep>,
    pub selection: Option<OverlayStep>,
    /// The step of this run that the host has not taken yet.
    pub live: Option<OverlayStep>,
}

impl Desk {
    /// A new epoch: nothing that was staged or approved holds.
    pub fn restart(&mut self) {
        self.drop_staged();
        self.live = None;
    }

    /// Follows an action as the layer adopts it, live or replayed.
    pub fn follow(&mut self, transaction: &Transaction) -> Option<OverlayStep> {
        let order = transaction.order;
        let (action, back) = match (transaction.kind, transaction.target) {
            (TransactionKind::Workspace, _) => {
                self.changes.insert(order, change_in(transaction).ok()??);
                (order, false)
            }
            (TransactionKind::Undo, Some(action)) => (action, true),
            (TransactionKind::Redo, Some(action)) => (action, false),
            _ => return None,
        };
        let step = OverlayStep { order, action, back, change: self.changes.get(&action)?.clone() };
        if step.from() != step.to() {
            self.settings = Some(step.clone());
        }
        if step.parts().contains_key(LAYOUT) {
            self.selection = Some(step.clone());
        }
        self.overlay = None;
        Some(step)
    }

    /// Whether the overlay that `step` leads to stood in the file after it, as the journal alone can say: a new change
    /// was made from it later, which takes that very overlay in the file ([`Desk::may_make`]). An undo or a redo is
    /// made from either end of its change, so none of them says it.
    pub fn continued(&self, step: &OverlayStep) -> bool {
        self.changes.range(step.order + 1..).any(|(_, later)| later.base == step.to())
    }

    /// A new preview may supersede an unresolved change. History moves still protect its way back.
    pub fn ready(&self, action: Option<u64>) -> Result<(), Error> {
        if self.live.is_some() {
            let detail = "the last change of your customisations is still being put in force; try again";
            return Err(Error::new(code::COMMIT_IN_FLIGHT, detail));
        }
        if self.overlay.as_ref().is_some_and(|now| now.guard)
            && action.is_some()
            && self.settings.as_ref().map(|s| s.action) != action
        {
            return Err(Error::new(code::REVISION_CHANGED, BEHIND));
        }
        Ok(())
    }

    /// A served action must preserve the entry while the settings are
    /// unavailable, or the latest observation does not establish use.
    pub fn way_back(&self) -> Option<u64> {
        if let Some(step) = &self.live {
            return Some(step.action);
        }
        if self.overlay.as_ref().is_some_and(|now| !now.guard) {
            return None;
        }
        self.settings.as_ref().map(|s| s.action)
    }

    /// Whether the change of `action` may be taken back or made again. An action that is no change of the
    /// customisations always may.
    pub fn may_step(&self, action: u64) -> Result<(), Error> {
        self.changes.get(&action).map_or(Ok(()), |change| self.may_make(change, Some(action)))
    }

    /// Whether a step of `change` may be made now: the change itself, or the undo or redo of `action`. Nothing else
    /// decides it. Without an overlay in use (safe mode, before the first lay, an unreadable file) there is no step at
    /// all; with one, a layout alone goes with any settings, and a change of the settings with its own.
    fn may_make(&self, change: &Change, action: Option<u64>) -> Result<(), Error> {
        let settings = !change.layout_only();
        self.ready(action.filter(|_| settings))?;
        match &self.overlay {
            None => Err(Error::new(code::ROW_NOT_BUILT, "the customisations are not in use, so nothing changes them")),
            Some(now) if settings && now.digest != change.base && (action.is_none() || !self.knew(now, change)) => {
                Err(stale())
            }
            Some(_) => Ok(()),
        }
    }

    /// Whether the settings in force are those at one end of `change`, whatever the solve arranged since.
    fn knew(&self, now: &InForce, change: &Change) -> bool {
        let under = || {
            let settings = now.settings.as_ref();
            let digests = |settings| arranged(settings, &self.arrangements()).into_iter().map(|(one, _)| one).collect();
            settings.map(digests).unwrap_or_default()
        };
        now.digest == change.next
            || [&change.base, &change.next].iter().any(|end| now.under.get_or_init(under).contains(*end))
    }

    /// The stored arrangements that the changes of the journal led from and to, each once.
    pub fn arrangements(&self) -> Vec<Value> {
        let mut known: Vec<&Value> = Vec::new();
        for one in self.changes.values().flat_map(|change| [&change.before, &change.after]) {
            known.extend(one.get(LAYOUTS).filter(|one| !known.contains(one)));
        }
        known.into_iter().cloned().collect()
    }

    pub fn drop_staged(&mut self) {
        (self.staged, self.approved) = (None, None);
    }

    pub fn is_staged(&self, row: &str) -> bool {
        self.staged.as_ref().is_some_and(|staged| staged.row == row)
    }

    /// Holds `change` in the place of an earlier one.
    pub fn stage(&mut self, asked: Asked<'_>, change: Change, at: &Place<'_>) -> Result<Staged, Error> {
        let agree = match (asked, &change.origin) {
            (Asked::Operations(_), Origin::Run(_)) => true,
            (Asked::Keys(checked), Origin::Keys { sha256, .. }) => {
                checked.sha256 == *sha256 && change.after.keys().all(|part| part == KEYMAP)
            }
            _ => false,
        };
        if !agree || Change::from_payload(&change.to_payload()).as_ref() != Some(&change) {
            return Err(Error::new(code::ARGUMENT_FORM, "the change of the customisations has another form"));
        }
        self.may_make(&change, None)?;
        let keymap = change.before.get(KEYMAP).cloned().unwrap_or(Value::Array(Vec::new()));
        let keymap =
            json::object([("digest", Value::String(digest(&keymap))), ("revision", Value::Int(at.revision as i64))]);
        let bound = json::object([
            ("change", change.to_payload()),
            ("epoch", Value::Int(at.epoch as i64)),
            ("operations", Value::String(format!("{asked:?}"))),
            ("session", Value::String(at.session.to_owned())),
        ]);
        self.issued += 1;
        let reference = Reference { id: self.issued, revision: at.revision, digest: digest(&bound) };
        let (row, args) = match asked {
            Asked::Operations(operations) => route(operations, &reference, keymap),
            Asked::Keys(checked) => {
                (KEYMAP_APPLY_ROW, json::object([("checked", checked.to_json()), ("confirm", Value::Bool(true))]))
            }
        };
        self.approved = None;
        Ok(self.staged.insert(Staged { row, args, reference, change }).clone())
    }

    /// Takes the solver's approval of the staged change that `reference` names.
    pub fn approve(&mut self, reference: &Reference) -> Result<(), Error> {
        self.approved = None;
        if self.staged.as_ref().is_none_or(|staged| staged.reference != *reference) {
            return Err(stale());
        }
        self.approved = Some(reference.clone());
        Ok(())
    }

    /// The staged change, when `row` with `args` carries it out and `approved`, which this invocation took, is the
    /// solver's approval of it.
    pub fn admit(
        &self,
        approved: Option<Reference>,
        row: &Row,
        args: &BTreeMap<String, Value>,
        at: &Place<'_>,
    ) -> Result<Change, Error> {
        let Some(staged) = &self.staged else {
            return Err(not_staged(&row.id));
        };
        if approved.as_ref() != Some(&staged.reference) {
            return Err(Error::new(code::CONFIRMATION_REQUIRED, "a customisation needs the solver's confirmation"));
        }
        if staged.row != row.id || staged.args.as_object() != Some(args) || staged.reference.revision != at.revision {
            return Err(stale());
        }
        self.may_make(&staged.change, None)?;
        Ok(staged.change.clone())
    }
}

fn stale() -> Error {
    Error::new(code::REVISION_CHANGED, "the customisations changed since this change was prepared")
}

pub(crate) fn not_staged(row: &str) -> Error {
    Error::new(code::ROW_NOT_BUILT, format!("`{row}` needs a prepared change of the customisations"))
}
