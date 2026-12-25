//! The customisation template and what a run of it stages (C2): a draft.
//!
//! The template is an ordinary `6cs-1` module of private helpers that the solver reads, edits, checks and activates as
//! their own program. Each helper publishes one closed, versioned record to the view, and [`Collector`] is the run's
//! engine host that keeps those records in order. It grants no row, so a run reads no state and prepares no preview.
//! The records of a run that completes are one proposal; the records of a run that stops are dropped with it.
//!
//! The collector reads a record's envelope only: `version` 1, an operation name, and texts and whole numbers. The host
//! library owns the closed form of each operation (`c600_command::customisation`), since the editor does not depend on
//! `c600-command`. A record is a request, never an authority: what a proposal may do is decided by the host, and the
//! solver applies it.

use std::collections::BTreeSet;

use c600_check::Row;
use c600_digest::hex;
use c600_kernel::json::{self, Value as Json};
use c600_module::Binding;
use c600_run::interp::{code::HOST_EXHAUSTED, Host, Request, RowTariff, Sink};
use c600_run::meter::code::NOT_GRANTED;
use c600_run::provenance::{Author, Profile};
use c600_run::value::Value;

/// The visible template: an ordinary `6cs-1` module of private helpers that the solver reads, edits and checks as
/// their own.
pub const TEMPLATE: &str = include_str!("customisation.6cs");

/// The most changes one run may stage.
pub const OPERATIONS: usize = 64;

/// The version of the records the template publishes.
const VERSION: i64 = 1;

/// A published value is no change record: the command layer's code for an argument of another form.
const ARGUMENT_FORM: &str = "KN5:input.argument_form";

/// The engine host of a run: it grants no row and keeps the change records the run publishes to the view.
#[derive(Default)]
pub struct Collector {
    staged: Vec<Json>,
}

impl Host for Collector {
    fn tariff(&mut self, _: &Request) -> Result<RowTariff, &'static str> {
        Err(NOT_GRANTED)
    }

    fn perform(&mut self, _: &Request) -> Result<Value, &'static str> {
        Err(NOT_GRANTED)
    }

    fn sink(&mut self, sink: &Sink, _: &Value, bytes: &[u8], _: Option<&c600_run::step::Operation>) -> Result<(), &'static str> {
        let Sink::View = sink else { return Err(NOT_GRANTED) };
        if self.staged.len() == OPERATIONS {
            return Err(HOST_EXHAUSTED);
        }
        self.staged.push(change(bytes).ok_or(ARGUMENT_FORM)?);
        Ok(())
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
    pub fn finish(self, binding: &Binding, output: &[u8]) -> Result<Option<Json>, (String, String)> {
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
            return Err((NOT_GRANTED.to_owned(), detail.to_owned()));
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
