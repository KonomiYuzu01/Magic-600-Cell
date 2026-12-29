//! What a run of the solver's own program stages for the shell (K2's package C2; draft).
//!
//! A program such as the editor library's template publishes closed, versioned records to the view, and [`Collector`]
//! keeps those records in order. It grants no row, so such a run reads no state and prepares no preview by them. The
//! records of a run that completes are one proposal; the records of a run that stops are dropped with it.
//!
//! The collector reads a record's envelope only: `version` 1, an operation name, and texts and whole numbers.
//! `c600_command::customisation` owns the closed form of each operation, and [`crate::overlay::completed`] reads it. A
//! record is a request, never an authority: what a proposal may do is decided there, and the solver applies it.

use std::collections::BTreeSet;

use c600_check::Row;
use c600_command::Error;
use c600_digest::hex;
use c600_kernel::json::{self, Value as Json};
use c600_module::Binding;
use c600_run::interp::{code::HOST_EXHAUSTED, Sink};
use c600_run::meter::code::NOT_GRANTED;
use c600_run::provenance::{Author, Profile};

/// The most changes one run may stage.
pub(super) const OPERATIONS: usize = 64;

/// The version of the records the template publishes.
const VERSION: i64 = 1;

/// A published value is no change record: the command layer's code for an argument of another form.
const ARGUMENT_FORM: &str = "KN5:input.argument_form";

/// The change records that a run published to the view.
#[derive(Default)]
pub(super) struct Collector {
    staged: Vec<Json>,
}

impl Collector {
    /// Keeps what the run published as `bytes`; any other sink, a value that is no change and one change too many are
    /// refused, which ends the run.
    pub(super) fn sink(&mut self, sink: &Sink, bytes: &[u8]) -> Result<(), &'static str> {
        let Sink::View = sink else { return Err(NOT_GRANTED) };
        if self.staged.len() == OPERATIONS {
            return Err(HOST_EXHAUSTED);
        }
        self.staged.push(change(bytes).ok_or(ARGUMENT_FORM)?);
        Ok(())
    }

    pub(super) fn is_empty(&self) -> bool {
        self.staged.is_empty()
    }
}

/// The change record of a published value's canonical bytes, its whole numbers as plain ones.
fn change(bytes: &[u8]) -> Option<Json> {
    let record = json::parse(bytes.strip_suffix(b"\n").unwrap_or(bytes)).ok()?;
    let mut fields = record.as_object()?.clone();
    for value in fields.values_mut() {
        if value.as_str().is_none() {
            let whole = value.as_object().filter(|fields| fields.len() == 1)?.get("int")?;
            *value = Json::Int(whole.as_str()?.parse().ok()?);
        }
    }
    let change = Json::Object(fields);
    (change.get("version")?.as_i64()? == VERSION && change.get("op")?.as_str().is_some()).then_some(change)
}

impl Collector {
    /// The proposal of a run of `binding` that completed with `output`, or `None` when it staged nothing: its changes in
    /// order and where they come from. Only the solver's own entry in the solving profile whose one effect is the view,
    /// and which returns nothing, stages changes; any other refuses them all.
    pub(super) fn finish(self, binding: &Binding, output: &[u8]) -> Result<Option<Json>, Error> {
        if self.staged.is_empty() {
            return Ok(None);
        }
        let entry = &binding.approval().entry;
        let own = entry.author == Author::Own && entry.profile == Profile::Solving;
        let nothing = output.strip_suffix(b"\n").unwrap_or(output) == b"null";
        if !own || !nothing || !view_only(binding) {
            let detail =
                "a program that arranges the shell does nothing else: it reads no state, writes no record and \
                          returns no value";
            return Err(Error::new(NOT_GRANTED, detail));
        }
        let text = |text: &str| Json::String(text.to_owned());
        let policy = binding.approval().policy.as_ref().map_or(Json::Null, |policy| text(policy.identity()));
        Ok(Some(json::object([
            ("operations", Json::Array(self.staged)),
            ("module", text(binding.module())),
            ("entry", text(binding.function())),
            ("author", text(entry.author.name())),
            ("closure", text(&hex(&binding.digest()))),
            ("source", text(&hex(&binding.source()))),
            ("policy", policy),
        ])))
    }
}

/// Whether the bound entry's inferred effects are the view alone.
fn view_only(binding: &Binding) -> bool {
    let Ok(report) = c600_check::check(&binding.closure().program) else { return false };
    report.summary(binding.module(), binding.function()).is_some_and(|summary| {
        summary.rows == BTreeSet::from([Row::View])
            && summary.effects.len() == 1
            && summary.capabilities.is_empty()
            && summary.vars.is_empty()
            && summary.unresolved.is_empty()
            && summary.state_reads.is_empty()
    })
}
