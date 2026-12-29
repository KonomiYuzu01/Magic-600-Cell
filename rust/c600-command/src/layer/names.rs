//! Mathematical names in the command layer (K2, package N1): `object.copy`, reading typed names and addresses back
//! (including 0.4 `incidence-address-v1` addresses answered in the present 1.0 form), and bounded neutral Find.
//!
//! The `c600-names` tables are built at most once per [`CommandLayer`] inside a [`OnceLock`] and only when first
//! needed, from the layer's [`Kernel`] and the exact [`Context`] (either pinned via [`CommandLayer::pin_menu`] or
//! installed via [`CommandLayer::set_exact_context`]). Every call here changes no puzzle state, no history and no
//! workspace, and works both with Jumble off and with Jumble on.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use c600_kernel::{ORBITS, PIECES};
use c600_names::{
    read_cell, read_orbit, Kind as NameKind, Names, NamesError, OldAddressRefusal, Refusal as NameRefusal, OLD_EDITION,
};
pub use c600_names::{CopyForm, Object};

use super::{refused, roles, CommandLayer};
use crate::forms;
use crate::receipt::{code, digest, Completion, CompletionKind, Error, Receipt, ResultRef, Revision, Status};
use crate::store::Store;
use crate::table::Row;

/// H-08's row that formats an explicitly named canonical object for the clipboard (`typed` or `canonical`).
pub const OBJECT_COPY_ROW: &str = "object.copy";

/// Fixed upper limit on matches returned by [`CommandLayer::find_names`].
pub const FIND_LIMIT: usize = 64;

/// A canonical object reference (`CanonicalObjectRef` in H-08): its kind and canonical id, with an optional model id
/// that, when given, must match the layer's loaded model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CanonicalObjectRef {
    pub object: Object,
    pub model: Option<String>,
}

impl CanonicalObjectRef {
    /// A reference to `object` without an explicit model pin.
    pub fn of(object: Object) -> CanonicalObjectRef {
        CanonicalObjectRef { object, model: None }
    }

    /// A reference to `object` pinned to `model`.
    pub fn for_model(object: Object, model: impl Into<String>) -> CanonicalObjectRef {
        CanonicalObjectRef { object, model: Some(model.into()) }
    }

    /// Serializes to the JSON argument form `{"kind", "id", "model"?}`.
    pub fn to_json(&self) -> Value {
        let (kind, id) = match self.object {
            Object::Cell(id) => ("cell", id),
            Object::Orbit(id) => ("orbit", id),
            Object::Piece(id) => ("piece", id),
            Object::Position(id) => ("position", id),
            Object::Slot(id) => ("slot", id),
            Object::Sticker(id) => ("sticker", id),
        };
        let mut fields = BTreeMap::new();
        fields.insert("id".to_owned(), Value::Int(id as i64));
        fields.insert("kind".to_owned(), Value::String(kind.to_owned()));
        if let Some(model) = &self.model {
            fields.insert("model".to_owned(), Value::String(model.clone()));
        }
        Value::Object(fields)
    }

    /// Parses `{"kind", "id", "model"?}`, refusing malformed shapes with `KN5:input.argument_form` and negative ids
    /// with `KN2:input.named_object_invalid`.
    pub fn from_json(value: &Value) -> Result<CanonicalObjectRef, Error> {
        let Some(fields) = value.as_object() else {
            return Err(Error::new(code::ARGUMENT_FORM, "`object` must be a JSON object with `kind` and `id`"));
        };
        let allowed = fields.keys().all(|k| matches!(k.as_str(), "kind" | "id" | "model"));
        if !allowed || !fields.contains_key("kind") || !fields.contains_key("id") {
            return Err(Error::new(code::ARGUMENT_FORM, "`object` takes `kind`, `id` and optional `model` only"));
        }
        let Some(kind) = fields.get("kind").and_then(Value::as_str) else {
            return Err(Error::new(code::ARGUMENT_FORM, "`object.kind` must be a string"));
        };
        let Some(raw_id) = fields.get("id").and_then(Value::as_i64) else {
            return Err(Error::new(code::ARGUMENT_FORM, "`object.id` must be an integer"));
        };
        let model = match fields.get("model") {
            None => None,
            Some(Value::String(m)) if !m.is_empty() => Some(m.clone()),
            Some(_) => return Err(Error::new(code::ARGUMENT_FORM, "`object.model` must be a nonempty string")),
        };
        let Ok(id) = usize::try_from(raw_id) else {
            return Err(Error::new(code::NAMED_OBJECT_INVALID, format!("object id {raw_id} does not exist")));
        };
        let object = match kind {
            "cell" => Object::Cell(id),
            "orbit" => Object::Orbit(id),
            "piece" => Object::Piece(id),
            "position" => Object::Position(id),
            "slot" => Object::Slot(id),
            "sticker" => Object::Sticker(id),
            other => {
                return Err(Error::new(
                    code::ARGUMENT_FORM,
                    format!("unknown object kind `{other}`; expected cell, orbit, piece, position, slot or sticker"),
                ));
            }
        };
        Ok(CanonicalObjectRef { object, model })
    }
}

/// What [`OBJECT_COPY_ROW`]'s arguments name: the object and the form of its text. The invocation and the availability
/// for its arguments both read them here, with the same refusals; neither needs the tables of names for it.
pub(super) fn copy_arguments(args: &BTreeMap<String, Value>) -> Result<(CanonicalObjectRef, CopyForm), Error> {
    let form = match args.get("form").and_then(Value::as_str) {
        Some("typed") => CopyForm::Typed,
        Some("canonical") => CopyForm::Canonical,
        _ => return Err(Error::new(code::ARGUMENT_FORM, "`form` is `typed` or `canonical`")),
    };
    let Some(object) = args.get("object") else {
        return Err(Error::new(code::ARGUMENT_FORM, "`object` is required"));
    };
    Ok((CanonicalObjectRef::from_json(object)?, form))
}

/// Builds the arguments object for invoking [`OBJECT_COPY_ROW`].
pub fn object_copy_args(object: &CanonicalObjectRef, form: CopyForm) -> Value {
    let form = match form {
        CopyForm::Typed => "typed",
        CopyForm::Canonical => "canonical",
    };
    json::object([("object", object.to_json()), ("form", Value::String(form.to_owned()))])
}

/// Which kind of object a caller expects when reading a typed name or address back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExpectedKind {
    Any,
    Cell,
    Orbit,
    Piece,
    Position,
    Slot,
}

/// An object resolved from a typed name, a 1.0 address or a 0.4 address, always answered in the present 1.0 form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedObject {
    /// The canonical object id.
    pub object: Object,
    /// Present 1.0 display form (e.g. `C14 (φ³, φ, 0, 1/φ)`, `O30 (2, 16)`, `O30.C3.bad`).
    pub display: String,
    /// Present 1.0 full typed form (e.g. `C14`, `O30`, `O30.C3.bad`, `@O30.C3.bad`, `@O30.C3.bad:C20`).
    pub typed: String,
    /// Present 1.0 copyable typed form (`Magic600.<Kind>|corner-letters-v1|<model>|<name>`, or `C14` / `O30`).
    pub address: String,
    /// Present 1.0 canonical id form (`piece 1000`, `position 1000`, `slot 8577`, `C14`, `O30`).
    pub canonical: String,
    /// `true` when the input was a 0.4 (`incidence-address-v1`) address.
    pub from_old_edition: bool,
}

impl ResolvedObject {
    fn from_names(names: &Names, object: Object, from_old_edition: bool) -> ResolvedObject {
        ResolvedObject {
            object,
            display: names.display(object).expect("resolved object belongs to the model"),
            typed: names.typed(object).expect("resolved readable object has a typed form"),
            address: names.copy(object, CopyForm::Typed).expect("resolved object has a copyable address"),
            canonical: names.copy(object, CopyForm::Canonical).expect("resolved object has a canonical id"),
            from_old_edition,
        }
    }
}

/// Answer of [`CommandLayer::find_names`]: matches in `c600-names`'s neutral order, capped at `limit`, with `beyond`
/// counting any matches past the limit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FindResult {
    pub matches: Vec<ResolvedObject>,
    pub limit: usize,
    pub beyond: usize,
}

impl FindResult {
    /// Truncates `all` in its given neutral order to at most `limit` items and records how many lay beyond it.
    pub fn bounded(mut all: Vec<ResolvedObject>, limit: usize) -> FindResult {
        let beyond = all.len().saturating_sub(limit);
        all.truncate(limit);
        FindResult { matches: all, limit, beyond }
    }
}

/// Typed refusal reason for reading a name or address, paired with a chapter 13 code in [`NameReadError`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NameReason {
    /// No exact model context has been installed on the layer yet.
    NotReady,
    /// Refusal from the 1.0 name and address reader (`c600_names::Refusal`).
    Name(NameRefusal),
    /// Refusal from the 0.4 address reader (`c600_names::OldAddressRefusal`).
    OldAddress(OldAddressRefusal),
    /// The loaded model failed the names table invariant checks.
    Model(String),
}

/// Refusal returned by [`CommandLayer::read_object`] and [`CommandLayer::find_names`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NameReadError {
    pub error: Error,
    pub reason: NameReason,
}

impl NameReadError {
    fn not_ready() -> NameReadError {
        let detail = "names need the host's exact model context (`set_exact_context` or `pin_menu`)";
        NameReadError { error: Error::new(code::ROW_NOT_BUILT, detail), reason: NameReason::NotReady }
    }

    fn model(err: &NamesError) -> NameReadError {
        NameReadError {
            error: Error::new(code::NAMED_OBJECT_INVALID, err.0.clone()),
            reason: NameReason::Model(err.0.clone()),
        }
    }

    fn name(refusal: NameRefusal) -> NameReadError {
        let err_code = match &refusal {
            NameRefusal::OtherModel | NameRefusal::OtherEdition(_) => c600_kernel::codes::IDENTITY_MISMATCH,
            NameRefusal::Empty
            | NameRefusal::TooLong
            | NameRefusal::NotPlain
            | NameRefusal::NotAName
            | NameRefusal::AddressParts
            | NameRefusal::AddressKind
            | NameRefusal::AddressDisagrees { .. }
            | NameRefusal::AddressNotExact => code::ARGUMENT_FORM,
            NameRefusal::NotACell
            | NameRefusal::CellZero
            | NameRefusal::CellRange
            | NameRefusal::NotAnOrbit
            | NameRefusal::CellAlone
            | NameRefusal::CentreWithOrbit
            | NameRefusal::NoWorkingOrbit
            | NameRefusal::CornerTwice
            | NameRefusal::LetterCount { .. }
            | NameRefusal::NoSuchOrder { .. }
            | NameRefusal::NotOnCell(_)
            | NameRefusal::Sticker
            | NameRefusal::WrongKind { .. } => code::NAMED_OBJECT_INVALID,
        };
        NameReadError { error: Error::new(err_code, refusal.to_string()), reason: NameReason::Name(refusal) }
    }

    fn old_address(refusal: OldAddressRefusal) -> NameReadError {
        let err_code = match &refusal {
            OldAddressRefusal::OtherModel | OldAddressRefusal::OtherEdition(_) => c600_kernel::codes::IDENTITY_MISMATCH,
            OldAddressRefusal::Empty
            | OldAddressRefusal::TooLong
            | OldAddressRefusal::ControlChar
            | OldAddressRefusal::AddressParts
            | OldAddressRefusal::AddressKind
            | OldAddressRefusal::WitnessParts => code::ARGUMENT_FORM,
            OldAddressRefusal::UnknownPole | OldAddressRefusal::UnknownWitness | OldAddressRefusal::Table(_) => {
                code::NAMED_OBJECT_INVALID
            }
        };
        NameReadError { error: Error::new(err_code, refusal.to_string()), reason: NameReason::OldAddress(refusal) }
    }
}

impl fmt::Display for NameReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.error.code, self.error.detail)
    }
}

impl std::error::Error for NameReadError {}

impl From<NameReadError> for Error {
    fn from(value: NameReadError) -> Error {
        value.error
    }
}

/// Per-layer state for mathematical names: optional standalone exact context, lazily built `Names` tables with the
/// count of their builds, the orbits' positions, and the copied texts.
#[derive(Default)]
pub(super) struct NamesState {
    exact: Option<Arc<Context>>,
    table: OnceLock<Result<Names, NamesError>>,
    builds: AtomicUsize,
    /// The positions of each moving orbit ([`CommandLayer::orbit_members`]).
    members: OnceLock<Vec<Vec<i64>>>,
    /// The answers of `object.copy` at one revision, each text by the digest its receipt's result names. They are
    /// transient: an answer at another revision replaces them all.
    copied: Option<(Revision, BTreeMap<String, String>)>,
}

impl NamesState {
    /// Ends every copied answer. The tables of names, which only the model determines, stay.
    pub(super) fn end_copies(&mut self) {
        self.copied = None;
    }
}

/// Whether `text` names the 0.4 edition (`incidence-address-v1`) in its second pipe-separated field.
fn is_old_address(text: &str) -> bool {
    text.trim_matches([' ', '\t']).split('|').nth(1) == Some(OLD_EDITION)
}

fn kind_of(object: Object) -> Option<NameKind> {
    match object {
        Object::Piece(_) => Some(NameKind::Piece),
        Object::Position(_) => Some(NameKind::Position),
        Object::Slot(_) => Some(NameKind::Slot),
        _ => None,
    }
}

/// The table of names, made apart from the layer that keeps it ([`CommandLayer::names_build`]).
pub struct NamesTable(Result<Names, NamesError>);
/// The making of a [`NamesTable`], which a thread of the host may run.
pub type NamesBuild = Box<dyn FnOnce() -> NamesTable + Send>;

impl<S: Store> CommandLayer<S> {
    /// What makes this layer's table of names, which takes longer than a frame has. `None` once the layer has it, or while
    /// it has no exact model to make it from: then [`CommandLayer::read_object`] waits for nothing.
    pub fn names_build(&self) -> Option<NamesBuild> {
        let context = self.exact_context().filter(|_| !self.names_ready())?;
        let kernel = self.kernel.clone();
        Some(Box::new(move || NamesTable(Names::new(kernel, context))))
    }

    /// Keeps a table that [`CommandLayer::names_build`] made. The one that the layer has stays, and so one of another
    /// model never comes in.
    pub fn take_names(&self, table: NamesTable) {
        let own = table.0.as_ref().map_or(true, |names| names.model_id() == self.revision.identity);
        if own && self.names.table.set(table.0).is_ok() {
            self.names.builds.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Installs the exact model `context` for the names queries and `object.copy` without pinning a twist menu.
    /// If a twist menu is already pinned via [`CommandLayer::pin_menu`], the layer also uses its context automatically.
    /// Does not build the names tables until they are first needed.
    pub fn set_exact_context(&mut self, context: Arc<Context>) -> Result<(), Error> {
        if context.model.model_id != self.revision.identity {
            return Err(Error::new(
                c600_kernel::codes::IDENTITY_MISMATCH,
                "the exact context's model is not the session's model",
            ));
        }
        self.names.exact = Some(context);
        self.generation += 1;
        Ok(())
    }

    /// The orbit that the solver works on in the present solve ([`roles`]), for the short names (e.g. `C3.bad`) and the
    /// filters too.
    pub fn working_orbit(&self) -> Option<usize> {
        roles::working_orbit(self).and_then(|orbit| usize::try_from(orbit).ok())
    }

    /// The working orbit and the version of its record, which every switch and every undo of one advances: a filter's
    /// result stands on the orbit held when it was counted, and going away and back ends it too.
    pub(super) fn working_orbit_stamp(&self) -> (u64, Option<usize>) {
        (self.records.get(roles::ORBIT).map_or(0, |record| record.version), self.working_orbit())
    }

    /// The positions of each moving orbit by their numbers. Only the model determines them, so they are read once.
    pub(super) fn orbit_members(&self) -> Result<&[Vec<i64>], Error> {
        if self.names.members.get().is_none() {
            let mut members = vec![Vec::new(); ORBITS];
            let mut put = |piece: usize, orbit: i64| {
                if let Ok(orbit) = usize::try_from(orbit) {
                    members[orbit].push(piece as i64);
                }
            };
            match self.exact_context() {
                Some(context) => {
                    context.model.orbit_id.iter().enumerate().for_each(|(piece, &orbit)| put(piece, orbit.into()));
                }
                None => {
                    let pieces: Vec<i64> = (0..PIECES as i64).collect();
                    let rows = self.kernel.positions(&self.kernel.solved(), &pieces)?;
                    rows.iter().for_each(|row| put(row.piece, row.orbit.into()));
                }
            }
            // The layer is not shared between threads while it is read, and both sources give the same lists.
            let _ = self.names.members.set(members);
        }
        Ok(self.names.members.get().expect("set above"))
    }

    /// Whether the layer's `Names` tables have been built yet.
    pub fn names_ready(&self) -> bool {
        self.names.table.get().is_some()
    }

    /// How often this layer has computed its tables of names, and those of 0.4 addresses: each 0 before its first use
    /// and 1 after it.
    pub fn names_table_builds(&self) -> (usize, usize) {
        let old = self.names.table.get().and_then(|res| res.as_ref().ok()).map_or(0, Names::old_table_builds);
        (self.names.builds.load(Ordering::Relaxed), old)
    }

    /// An estimate of the capacity that the layer's tables of names own, in bytes, not a measurement of memory
    /// ([`Names::estimated_capacity_bytes`]): 0 before their first use, with those of 0.4 addresses once computed.
    pub fn names_estimated_capacity_bytes(&self) -> usize {
        self.names.table.get().and_then(|res| res.as_ref().ok()).map_or(0, Names::estimated_capacity_bytes)
    }

    /// The clipboard text that the [`OBJECT_COPY_ROW`] invocation of `receipt` answered, while the revision it was read
    /// at stands (every field equal, EV4.14). Any action that makes a new revision ends it, a workspace write too, and
    /// so does the end of the epoch. Then the answer is `None`, as an ended comparison's is
    /// ([`CommandLayer::comparison`]), which a host reports as `KN5:stale.result_gone` (LI.29).
    ///
    /// The receipt's result digests the text alone, as every result digests its answer, so an identical copy at a later
    /// revision has the same digest. The receipt's own revision tells the two apart.
    pub fn copied_text(&self, receipt: &Receipt) -> Option<&str> {
        let Status::Completed(Completion { revision, result: Some(result), .. }) = &receipt.status else {
            return None;
        };
        let (at, texts) = self.names.copied.as_ref()?;
        let stands = *revision == self.revision && *at == self.revision;
        texts.get(&result.digest).filter(|_| stands).map(String::as_str)
    }

    /// Reads a copied or typed name or address (1.0 or 0.4) back to its canonical object in the present 1.0 form.
    ///
    /// - `expected` restricts the accepted kind (`Cell`, `Orbit`, `Piece`, `Position`, `Slot`) or allows any (`Any`).
    /// - Short forms without an orbit are read solely against [`CommandLayer::working_orbit`]; when none is set they
    ///   are refused (`NoWorkingOrbit`), never guessed.
    /// - 0.4 (`incidence-address-v1`) addresses are accepted and answered in the present 1.0 form.
    /// - Stale, partial, ambiguous, wrong-model or wrong-kind texts are refused with their own reason.
    /// - Changes no puzzle state, history, workspace or selection; works with Jumble on or off.
    pub fn read_object(&self, text: &str, expected: ExpectedKind) -> Result<ResolvedObject, NameReadError> {
        let names = self.names_table()?;
        if is_old_address(text) {
            let object = names.read_old_address(text).map_err(NameReadError::old_address)?;
            let matched = match (expected, object) {
                (ExpectedKind::Any, _) => true,
                (ExpectedKind::Piece, Object::Piece(_)) => true,
                (ExpectedKind::Position, Object::Position(_)) => true,
                (ExpectedKind::Slot, Object::Slot(_)) => true,
                (ExpectedKind::Cell, _) => return Err(NameReadError::name(NameRefusal::NotACell)),
                (ExpectedKind::Orbit, _) => return Err(NameReadError::name(NameRefusal::NotAnOrbit)),
                (wanted, found) => {
                    let wanted = match wanted {
                        ExpectedKind::Piece => NameKind::Piece,
                        ExpectedKind::Position => NameKind::Position,
                        ExpectedKind::Slot => NameKind::Slot,
                        _ => unreachable!(),
                    };
                    let found = kind_of(found).expect("0.4 addresses resolve to piece, position or slot");
                    return Err(NameReadError::name(NameRefusal::WrongKind { wanted, found }));
                }
            };
            debug_assert!(matched);
            return Ok(ResolvedObject::from_names(names, object, true));
        }

        let working = self.working_orbit();
        let object = match expected {
            ExpectedKind::Cell => read_cell(text).map(Object::Cell),
            ExpectedKind::Orbit => read_orbit(text).map(Object::Orbit),
            ExpectedKind::Piece => names.read_piece(text, working).map(Object::Piece),
            ExpectedKind::Position => names.read_position(text, working).map(Object::Position),
            ExpectedKind::Slot => names.read_slot(text, working).map(Object::Slot),
            ExpectedKind::Any => names.find(text, working),
        }
        .map_err(NameReadError::name)?;
        Ok(ResolvedObject::from_names(names, object, false))
    }

    /// Find query: answers what `c600_names::Names::find` finds (including 0.4 addresses answered in the present 1.0
    /// form), in the crate's neutral order, capped at [`FIND_LIMIT`] with `beyond` counting anything past the limit.
    /// Ranks nothing, suggests no target, says nothing about what to turn, and changes no selection or state.
    pub fn find_names(&self, text: &str) -> Result<FindResult, NameReadError> {
        let resolved = self.read_object(text, ExpectedKind::Any)?;
        Ok(FindResult::bounded(vec![resolved], FIND_LIMIT))
    }

    // ----- internal helpers & command dispatch -----

    /// The exact model of the names, `None` while the layer was given none.
    pub fn exact_context(&self) -> Option<Arc<Context>> {
        self.names.exact.clone().or_else(|| self.twists.as_ref().map(|t| t.context.clone()))
    }

    fn names_table(&self) -> Result<&Names, NameReadError> {
        let context = self.exact_context().ok_or_else(NameReadError::not_ready)?;
        let result = self.names.table.get_or_init(|| {
            self.names.builds.fetch_add(1, Ordering::Relaxed);
            Names::new(self.kernel.clone(), context)
        });
        result.as_ref().map_err(NameReadError::model)
    }

    /// A place as every sentence writes it: `@O33.C7.d`, or `position 115` where the names of the model are not there.
    pub(super) fn place_words(&self, position: i64) -> String {
        let named = usize::try_from(position).ok().and_then(|at| self.names_table().ok()?.typed(Object::Position(at)));
        named.unwrap_or_else(|| format!("position {position}"))
    }

    pub(super) fn object_copy_gates(&self) -> Result<(), Error> {
        if self.exact_context().is_none() {
            return Err(Error::new(
                code::ROW_NOT_BUILT,
                format!("`{OBJECT_COPY_ROW}` needs the host's exact model context"),
            ));
        }
        Ok(())
    }

    pub(super) fn copy_object(
        &mut self,
        row: &Row,
        args: &BTreeMap<String, Value>,
    ) -> Result<(Option<u64>, Status), Error> {
        self.object_copy_gates()?;
        forms::check_forms(row, args)?;
        let (reference, form) = copy_arguments(args)?;
        if let Some(model) = &reference.model {
            if model != &self.revision.identity {
                return refused(c600_kernel::codes::IDENTITY_MISMATCH, "the named object belongs to another model");
            }
        }
        let names = self.names_table().map_err(Error::from)?;
        let Some(text) = names.copy(reference.object, form) else {
            return refused(code::NAMED_OBJECT_INVALID, "the named object does not exist in this model");
        };
        let result_digest = digest(&Value::String(text.clone()));
        match &mut self.names.copied {
            Some((at, texts)) if *at == self.revision => {
                texts.insert(result_digest.clone(), text);
            }
            ended => *ended = Some((self.revision.clone(), BTreeMap::from([(result_digest.clone(), text)]))),
        }
        let completion = Completion {
            kind: CompletionKind::App,
            revision: self.revision.clone(),
            result: Some(ResultRef { job: None, digest: result_digest }),
        };
        Ok((None, Status::Completed(completion)))
    }
}
