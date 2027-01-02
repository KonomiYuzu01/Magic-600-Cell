//! The argument forms of H-08's types (draft; LP3's C6, its third common need). The layer checks them for a row it
//! admits as a program job: a stored row an entry serves, or an overlay row, and for `jumble.on`'s `revision`. The
//! layer's other rows check their arguments where they are built.

use std::collections::BTreeMap;

use c600_kernel::json::Value;

use crate::layer::scramble::{JUMBLE_SCRAMBLE_ROW, SCRAMBLE_ROW};
use crate::receipt::{code, Error, Revision};
use crate::table::Row;

/// The 600-cell's cells: a `CellId` is 0 to 599, as the kernel's model numbers them. The kernel does not export its
/// cell count.
const CELLS: i64 = 600;

/// The keys of KN0.2's `RevisionRef` that hold text; the other four hold naturals.
const REVISION_TEXTS: [&str; 5] = ["session", "identity", "mode", "head", "digest"];
const REVISION_NATS: [&str; 4] = ["epoch", "state", "workspace", "protection"];

/// Whether an argument of type `ty` may be left out: H-08 writes an optional type with a trailing `?`.
fn optional(ty: &str) -> bool {
    ty.ends_with('?')
}

/// Whether `names`, the argument names of an invocation, fit `row`: each is one of the row's arguments other than the
/// token, and every argument of the row other than the token and the optional ones is among them.
pub(crate) fn names_fit<'a>(row: &Row, names: impl Iterator<Item = &'a str>) -> bool {
    let names: Vec<&str> = names.collect();
    names.iter().all(|name| row.plain_arguments().any(|argument| argument == *name))
        && row
            .arguments
            .iter()
            .all(|(argument, ty)| ty == "UserActionToken" || optional(ty) || names.contains(&argument.as_str()))
}

/// The words of `ty` when it is a choice of words, such as `body|complete`, rather than a union of types, such as
/// `ResolvedDraftRef|WordRef`: every alternative is a lower-case word. Spaces around an alternative do not count.
fn choice(ty: &str) -> Option<Vec<&str>> {
    let words: Vec<&str> = ty.split('|').map(str::trim).collect();
    let word = |w: &&str| {
        w.starts_with(|c: char| c.is_ascii_lowercase()) && w.chars().all(|c| c.is_ascii_lowercase() || c == '_')
    };
    (words.len() > 1 && words.iter().all(word)).then_some(words)
}

fn nat(value: &Value) -> bool {
    matches!(value, Value::Int(n) if *n >= 0)
}

fn cell(value: &Value) -> bool {
    matches!(value, Value::Int(n) if (0..CELLS).contains(n))
}

/// A piece or a position of the model, 0 to 177,119: the bound of the kernel's protected pieces.
fn piece(value: &Value) -> bool {
    matches!(value, Value::Int(n) if usize::try_from(*n).is_ok_and(|n| n < c600_kernel::PIECES))
}

fn revision(value: &Value) -> bool {
    value.as_object().is_some_and(|fields| {
        fields.len() == REVISION_TEXTS.len() + REVISION_NATS.len()
            && REVISION_TEXTS.iter().all(|key| fields.get(*key).is_some_and(|v| v.as_str().is_some()))
            && REVISION_NATS.iter().all(|key| fields.get(*key).is_some_and(nat))
    })
}

/// The most bytes, as canonical JSON, of an argument whose type is open until the package that builds its row narrows it.
const OPEN_BYTES: usize = 256 * 1024;

/// The prefix of the records that a `ClaimRef` names, the solver's own claims, which the research host keeps. The window's
/// `research.claim/` is something else: a group of the claims that the program ships with.
pub(crate) const CLAIM_PREFIX: &str = "claim/";

/// Reads `{"record": "<prefix><name>", "version": n}` strictly, one version of one record, with a name and a version of at
/// least 1: H-08's `MacroRevisionRef`, `GoalRef`, `StretchRef`, `LayerRef`, `PlanRef` and `ClaimRef`, each with its own
/// prefix.
pub(crate) fn record_ref<'a>(value: &'a Value, prefix: &str) -> Option<(&'a str, u64)> {
    let fields = value.as_object().filter(|fields| fields.len() == 2)?;
    let record = fields.get("record")?.as_str()?;
    let version = u64::try_from(fields.get("version")?.as_i64()?).ok().filter(|&version| version > 0)?;
    record.strip_prefix(prefix).is_some_and(|name| !name.is_empty()).then_some((record, version))
}

/// Whether `value` is a JSON object or list of at most [`OPEN_BYTES`].
fn open(value: &Value) -> bool {
    matches!(value, Value::Object(_) | Value::Array(_)) && value.canonical().len() <= OPEN_BYTES
}

/// Whether `value` has the form of `ty`, or `None` when the layer does not know the type's form yet.
fn form(ty: &str, value: &Value) -> Option<bool> {
    let ty = ty.strip_suffix('?').unwrap_or(ty);
    Some(match ty {
        "Nat" | "JobId" => nat(value),
        "Text" => value.as_str().is_some(),
        "RecordingRef" => value.as_str().is_some_and(|name| !name.is_empty()),
        "CellId" => cell(value),
        "CellIdPair" => value.as_array().is_some_and(|pair| pair.len() == 2 && pair.iter().all(cell)),
        "RevisionRef" => revision(value),
        "FilterRef" => crate::filter::filter_ref(value).is_some(),
        "FilterPreviewRef" => crate::filter::filter_preview_ref(value).is_some(),
        "PresetId" => crate::filter::preset_id(value).is_some(),
        "SavedFilterRef" => crate::filter::saved_filter_ref(value).is_some(),
        "CanonicalObjectRef" => {
            crate::layer::CanonicalObjectRef::from_json(value).map_or_else(|e| e.code != code::ARGUMENT_FORM, |_| true)
        }
        "MacroRevisionRef" => crate::layer::library::MacroRevisionRef::from_json(value).is_some(),
        "MacroRevisionRefs" => crate::layer::compare::references(value).is_some(),
        "GoalRef" => record_ref(value, crate::layer::goals::PREFIX).is_some(),
        "StretchRef" => record_ref(value, crate::recording::STRETCH_PREFIX).is_some(),
        "LayerRef" => record_ref(value, crate::layer::locks::PREFIX).is_some(),
        "PlanRef" => record_ref(value, crate::layer::plan::PREFIX).is_some(),
        "ClaimRef" => record_ref(value, CLAIM_PREFIX).is_some(),
        "FamilyId" => crate::layer::endgame::Family::named(value).is_some(),
        "ExactFamilyParameters" => crate::layer::endgame::is_parameters(value),
        "SocketList" => crate::layer::sockets::list(value).is_some(),
        "LayerMembers" => crate::layer::kept::Holds::of(value).is_some(),
        "PositionId" => piece(value),
        "PositionIds" => crate::layer::blocks::positions(value).is_some(),
        "BlockRequirementRef" => crate::layer::blocks::requirement_ref(value),
        "BlockRef" => crate::layer::block_reference::block_ref(value).is_some(),
        "ExactFrameRef" => crate::layer::frame::Frame::of(value).is_some(),
        "PlanEdits" | "ClaimText" | "ClaimOrigin" => open(value),
        "WordRefs" => crate::layer::compose::operands(value).is_some(),
        "ExactTransformRef" => crate::layer::variants::is_transform(value),
        "ActionNumber" | "JournalHeadRef" => nat(value),
        "CheckpointRef" => crate::layer::marks::reference(value).is_some(),
        "CompletionRecordRef" => crate::layer::solve_record::CompletionRecordRef::from_json(value).is_some(),
        "ViewId" => crate::view::view_id(value),
        "ViewSourceRef" => crate::view::ViewSourceRef::from_json(value).is_some(),
        "CanonicalObjectRefs" => value.as_array().is_some_and(|members| members.iter().all(piece)),
        "Bool" => matches!(value, Value::Bool(_)),
        "FileRef" | "FileDigestRef" | "DocumentRef" => value.as_str().is_some_and(|name| !name.is_empty()),
        "CheckedFileRef" => {
            crate::documents::CheckedFile::from_json(value).is_some()
                || crate::documents::CheckedFile::from_macro_json(value).is_some()
        }
        "LogFormat" => value.as_str().and_then(crate::documents::LogFormat::named).is_some(),
        "JournalRangeRef" => value.as_str() == Some(crate::documents::WHOLE_SESSION),
        _ => {
            if let Some(formed) = crate::customisation::form(ty, value) {
                return Some(formed);
            }
            let words = choice(ty)?;
            value.as_str().is_some_and(|given| words.contains(&given))
        }
    })
}

/// Every argument of `args` that `row` types, with its name and type.
fn typed<'a>(row: &'a Row, args: &'a BTreeMap<String, Value>) -> impl Iterator<Item = (&'a str, &'a str, &'a Value)> {
    args.iter().filter_map(|(name, value)| Some((name.as_str(), row.arguments.get(name)?.as_str(), value)))
}

/// Checks `args` against `row`'s argument types: [`check_forms`], then [`check_revisions`], so a malformed request is
/// never answered as stale.
pub(crate) fn check(row: &Row, args: &BTreeMap<String, Value>, current: &Revision) -> Result<(), Error> {
    check_forms(row, args)?;
    check_revisions(row, args, current)
}

/// Checks the forms of `args` against `row`'s argument types.
///
/// - `Nat` is an integer of at least 0, `Text` a string, a choice of words one of its words, `CellId` an integer from
///   0 to 599, `CellIdPair` a list of two `CellId`s, and `RevisionRef` KN0.2's nine-key object, its text fields text
///   and its counters naturals. An optional type `T?` has `T`'s form when it is given.
/// - `ViewId` is a nonempty text and `ViewSourceRef` `{"built_in": Text}` or `{"overlay": {"row": Text, "module":
///   Text, "arguments": {..}}}` ([`crate::view::ViewSourceRef`]; draft). What an overlay source names is checked after
///   the forms.
/// - `FilterRef` is a result reference `{"job": Nat, "digest": Text}` and `FilterPreviewRef` `{"epoch": Nat, "job":
///   Nat}`, a job and the epoch it ran in ([`crate::filter`]; draft). What they name is checked after the forms.
/// - `MacroRevisionRef` is `{"record": "macro/<name>", "version": Nat}`, a version of at least 1
///   ([`crate::layer::library`]; draft). A union with it, `macro.add`'s operand, is read by its row.
/// - `MacroRevisionRefs` is a list of at least one `MacroRevisionRef` ([`crate::layer::compare::references`]; draft). How many a
///   row takes, and that none comes twice, is checked after the forms.
/// - `GoalRef`, `StretchRef`, `LayerRef`, `PlanRef` and `ClaimRef` have the same form with the prefixes `goal/`,
///   `stretch/`, `lock/`, `plan/` and `claim/` ([`record_ref`]). `PlanEdits`, `ClaimText` and `ClaimOrigin` are an
///   object or a list of at most 256 KiB (the round of the ADR changes; draft). The package that builds a row narrows its
///   open types here.
/// - `SocketList` is a list of the sockets of a macro ([`crate::layer::sockets::list`]; draft).
/// - `FamilyId` is one of the four constructions of the last buffer, and `ExactFamilyParameters` its values, `{"x": PositionId,
///   "q": [..]}` and for `final-b` `y` and `r` too ([`crate::layer::endgame`]; draft). What they name is checked after the
///   forms.
/// - `LayerMembers` is `{"places": [..], "pieces": [..], "groups": [..], "orbits": [..]}`: at most 4,096 places and pieces
///   from 0 to 177,119, at most 4,096 names of records, and orbits from 0 to 34 ([`crate::layer::kept::Holds`]). What the
///   names are is checked after the forms.
/// - `PositionId` is a place, 0 to 177,119, and `PositionIds` a list of at least one. `BlockRequirementRef` is `{"position":
///   PositionId, "block"?: "current" | "home"}`, a place in one of the solver's blocks, with the block's name when both have
///   the place ([`crate::layer::blocks`]; draft). `BlockRef` is a version of one of them, `{"record": "block/current" |
///   "block/home", "version": Nat}`.
/// - `ExactFrameRef` is `"home"` or `"captured"` ([`crate::layer::frame`]; draft).
/// - `WordRefs` is a list of 1 to 64 objects, which `macro.compose` reads as `macro.add` reads its word
///   ([`crate::layer::compose`]; draft).
/// - `ExactTransformRef` is `"inverse"`, `{"rotation": n}` with n from 0 to 7199, or `{"reference": {..}}`, whose word is
///   read as `macro.add` reads one, or whose list of at most one part is what the source of a variant has there
///   ([`crate::layer::variants`]; draft). Only `macro.reference.check` takes the list.
/// - `ActionNumber` is a `Nat`: an action of the journal, or the line of the solve that it opened. So is
///   `JournalHeadRef`, the action that `session.branch.select` goes to.
/// - `CheckpointRef` is `{"record": "checkpoint/<name>", "version": Nat}` ([`crate::layer::marks`]; draft).
/// - `CompletionRecordRef` is `{"solve": Nat, "entry": Nat | null}`: the action that began a solve, and one of its steps
///   ([`crate::layer::solve_record`]; draft).
/// - `JobId` is a `Nat`, and `RecordingRef` a recording's name, a nonempty text (LP4-9; draft).
/// - `CanonicalObjectRefs` is a list of pieces or positions, as `set.save`'s `kind` names them, each an integer from 0
///   to 177,119 ([`c600_kernel::PIECES`]). An empty list and a repeated member pass, as they do in
///   [`c600_kernel::Kernel::protected_pieces`] (draft, after LP3's `save_set`, whose `members` is `List<Nat>`).
///   `set.save`'s `replace` is H-08's `Bool?` since the freeze (CM.17); the names check reads it ([`crate::sets`]).
/// - The document and log rows' types (LP4-14; [`crate::documents`]; draft): `Bool` is a boolean; `FileRef`,
///   `FileDigestRef` (the file a check reads) and `DocumentRef` are nonempty texts the host's service resolves;
///   `CheckedFileRef` is `{"file": FileRef, "sha256": 64 hexadecimal digits}`; `LogFormat` is `c600log`, `c600` or
///   `mpult`; `JournalRangeRef` is `session`, the live session's whole journal.
/// - The types of the rows that change the customisations (`LayoutRef`, `CheckedBindingsRef`, `KeymapRevisionRef`,
///   `DensityPresetId`, `ThemeFamilyId`, `ThemeSeedKnobs`, `BindingEdits`; K2's C2; draft):
///   [`crate::customisation`].
/// - A type whose form the layer does not know yet passes unchecked.
/// - A malformed argument is refused with `KN5:input.argument_form`.
///
/// `session.scramble` reads its own arguments, where `null` is what the solver leaves open ([`crate::layer::scramble`]).
pub(crate) fn check_forms(row: &Row, args: &BTreeMap<String, Value>) -> Result<(), Error> {
    if matches!(row.id.as_str(), SCRAMBLE_ROW | JUMBLE_SCRAMBLE_ROW) {
        return Ok(());
    }
    for (name, ty, value) in typed(row, args) {
        if form(ty, value) == Some(false) {
            return Err(Error::new(code::ARGUMENT_FORM, format!("`{name}` is not a {ty}")));
        }
    }
    Ok(())
}

/// A `RevisionRef` argument that names a revision other than `current` is refused with `KN5:stale.revision_changed`
/// (EV4.14: a named revision is current only if every field is equal).
pub(crate) fn check_revisions(row: &Row, args: &BTreeMap<String, Value>, current: &Revision) -> Result<(), Error> {
    let now = current.to_json();
    for (name, ty, value) in typed(row, args) {
        if ty.strip_suffix('?').unwrap_or(ty) == "RevisionRef" && *value != now {
            return Err(Error::new(code::REVISION_CHANGED, format!("`{name}` names a revision that is not current")));
        }
    }
    Ok(())
}
