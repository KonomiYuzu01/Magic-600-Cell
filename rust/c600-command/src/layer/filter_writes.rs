//! What the filter rows write, and the one contract their records obey, live and on replay (K2 P5).
//!
//! - Admission makes the whole write: the payload from a checked definition, and every record it was made from, absent
//!   ones included. The job carries it. When its entry finishes, every one of those records must still be what it was.
//! - An entry gives its provenance block and, for `filter.apply`, the reference it was asked for. Its other content is
//!   not used. The names under which an entry may give its record are read here and nowhere else.
//! - [`CommandLayer::check_filter_writes`] is the durable contract. A completion passes it before it is adopted and a
//!   replay passes it before anything is copied, so both accept the same journal. A development session from before it,
//!   in which another writer put a record under one of these names, opens in read-only recovery; no released version
//!   could write one.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;

use c600_kernel::json::Value;

use super::filter_check::{check_filter_record, checked_payload_digest, FilterWorkspace, Unchecked};
use super::filter_eval::{EditorStamp, FilterPreview, RequestOrigin};
use super::filter_preview::{PreparedPreview, SUPERSEDED};
use super::names::{CanonicalObjectRef, Object};
use super::{nat, CommandLayer, JobOutput, ProgramJob};
use crate::filter::{
    decode_legacy_apply_ref, decode_legacy_layer_predicate, filter_preview_ref, filter_record_owner_allows,
    is_reserved_filter_record, note_copy, preflight_filter_record, preset_id, preset_rule, saved_filter_record,
    DraftFilter, FilterComposition, FilterKind, FilterRecordView, FilterRef, SavedFilter, SavedFilterRef,
    StoredFilterError, FILTER_APPLY_RECORD, FILTER_APPLY_ROW, FILTER_DRAFT_RECORD, FILTER_EDIT_ROW, FILTER_LOAD_ROW,
    FILTER_PRESET_ROW, FILTER_PREVIEW_ROW, FILTER_SAVE_ROW, STRUCTURE_LAYER_ROW,
};
use crate::receipt::{code, Error};
use crate::store::{Store, TransactionKind};
use crate::table::Row;
use crate::workspace::{RecordRead, RecordValue, RecordWrite};

/// What admitting a filter row prepared for its job. An availability check prepares the same and drops it.
pub(super) enum FilterPlan {
    None,
    Write(PendingFilterWrite),
    Preview(Box<PreparedPreview>),
    /// The preview a running `filter.apply` publishes.
    Apply(Arc<FilterPreview>),
}

/// The record that a running `filter.edit`, `filter.preset`, `filter.load` or `filter.save` will write.
#[derive(Clone, Debug)]
pub(super) struct PendingFilterWrite {
    record: String,
    payload: Value,
    /// The payload's digest, which the completion's result reference carries.
    result: String,
    /// The `FilterRef` the row was given. It must resolve again when the write is published.
    source: Option<Value>,
    /// Every record the write was made from, and the one it replaces. The read of an occupied `filter.save`
    /// destination is the read the solver approved.
    reads: Vec<RecordRead>,
    /// A staged draft's editor stamp, which an edit takes from its source. A row that starts a preparation gets one with
    /// its job, so that one asked for earlier never replaces a newer one. A save has none.
    pub(super) stamp: Option<EditorStamp>,
}

/// The solver's consent to replace one saved filter. The next `filter.save` uses it up, whatever its outcome.
#[derive(Clone, Debug)]
pub(super) struct SaveReplaceApproval {
    predicate: FilterRef,
    existing: SavedFilterRef,
}

/// A completion's writes and its result, when they obey the filter records' contract. Only
/// [`CommandLayer::checked_writes`] makes one, and a completion is planned from nothing else.
pub(super) struct CheckedWrites {
    result: String,
    records: Vec<RecordWrite>,
}

impl CheckedWrites {
    pub(super) fn into_parts(self) -> (String, Vec<RecordWrite>) {
        (self.result, self.records)
    }
}

/// Whether `row` is one of the rows that prepare, preview, apply or keep a filter.
pub(super) fn is_filter_row(row: &str) -> bool {
    writes_filter(row) || matches!(row, FILTER_PREVIEW_ROW | FILTER_APPLY_ROW)
}

/// Whether `row`'s job carries the write that its admission prepared.
fn writes_filter(row: &str) -> bool {
    matches!(row, FILTER_EDIT_ROW | FILTER_PRESET_ROW | FILTER_LOAD_ROW | FILTER_SAVE_ROW)
}

fn invalid(detail: impl Into<String>) -> Error {
    Error::new(code::NAMED_OBJECT_INVALID, detail)
}

fn required<'a>(row: &str, args: &'a BTreeMap<String, Value>, name: &str) -> Result<&'a Value, Error> {
    args.get(name).ok_or_else(|| Error::new(code::ARGUMENT_FORM, format!("`{row}` requires `{name}`")))
}

/// Refuses the first of `names` that `row` does not own (P5-13). Records that are not reserved have no owner.
fn check_owner<'n>(row: &str, mut names: impl Iterator<Item = &'n str>) -> Result<(), Error> {
    match names.find(|name| is_reserved_filter_record(name) && !filter_record_owner_allows(row, name)) {
        Some(_) => Err(invalid(format!("`{row}` writes a filter record that another row owns"))),
        None => Ok(()),
    }
}

/// The provenance block of an entry's one record, which it may name by the record it is for or by its row.
fn single_provenance(
    program: &ProgramJob,
    mut records: BTreeMap<String, RecordValue>,
    record: &str,
) -> Result<String, Error> {
    let entry = records.pop_first().filter(|(name, _)| records.is_empty() && (name == record || *name == program.row));
    let refused = || invalid(format!("`{}`'s entry writes the one record it was asked for", program.row));
    entry.map(|(_, value)| value.provenance).ok_or_else(refused)
}

impl<S: Store> CommandLayer<S> {
    /// Grants one-use solver approval for the next `filter.save` invocation to replace the existing saved filter
    /// `existing`, bound to the applied filter reference `predicate`, the exact name `existing.name`, and the exact
    /// version/digest of `existing` (P5-01). The next invocation of `filter.save` consumes this approval regardless
    /// of its outcome.
    pub fn approve_filter_save_replace(
        &mut self,
        predicate: &FilterRef,
        existing: &SavedFilterRef,
    ) -> Result<(), Error> {
        self.check_applied_source(&predicate.to_json())?;
        let Some(current) = self.saved_filter_destination(&existing.name)? else {
            return Err(invalid(format!("no saved filter is named `{}`", existing.name)));
        };
        if current != *existing {
            return Err(Error::new(code::REVISION_CHANGED, "the saved filter is not the one the approval names"));
        }
        let (predicate, existing) = (predicate.clone(), existing.clone());
        self.filter_state.approval = Some(SaveReplaceApproval { predicate, existing });
        Ok(())
    }

    /// Everything a filter row needs of its arguments and the workspace, checked and made before its job exists. It
    /// changes nothing.
    pub(super) fn admit_filter_row(&self, row: &Row, args: &BTreeMap<String, Value>) -> Result<FilterPlan, Error> {
        Ok(match row.id.as_str() {
            FILTER_EDIT_ROW => FilterPlan::Write(self.plan_edit(required(&row.id, args, "predicate")?)?),
            FILTER_PRESET_ROW => FilterPlan::Write(self.plan_preset(args)?),
            FILTER_LOAD_ROW => FilterPlan::Write(self.plan_load(required(&row.id, args, "filter")?)?),
            FILTER_SAVE_ROW => FilterPlan::Write(self.plan_save(args)?),
            FILTER_PREVIEW_ROW => {
                FilterPlan::Preview(Box::new(self.prepare_preview(required(&row.id, args, "predicate")?)?))
            }
            FILTER_APPLY_ROW => {
                // The gate has just found this preview fresh.
                let preview = filter_preview_ref(required(&row.id, args, "preview")?);
                let kept = preview.and_then(|(job, _)| self.filters.get(&job));
                let kept = kept.ok_or_else(|| Error::new(code::STALE_FILTER_PREVIEW, "the preview is not kept"))?;
                FilterPlan::Apply(kept.clone())
            }
            _ => FilterPlan::None,
        })
    }

    /// Gives `job` what its admission prepared.
    pub(super) fn attach_filter_plan(&mut self, job: u64, plan: FilterPlan) {
        match plan {
            FilterPlan::None => {}
            FilterPlan::Write(mut write) => {
                if write.record == FILTER_DRAFT_RECORD && write.stamp.is_none() {
                    write.stamp = Some(self.next_stamp(None));
                }
                self.filter_state.writes.insert(job, write);
            }
            FilterPlan::Preview(prepared) => {
                let pending = prepared.captured(&self.filter_state.opening, job);
                self.filter_state.previews.insert(job, pending);
            }
            FilterPlan::Apply(preview) => {
                self.filter_state.applies.insert(job, preview);
            }
        }
    }

    /// A staged draft as the write of its row, made from `reads`. The draft that stands now is among them, as what the
    /// write replaces.
    fn staged_write(
        &self,
        draft: &DraftFilter,
        mut reads: Vec<RecordRead>,
        source: Option<(&Value, &RequestOrigin)>,
    ) -> Result<PendingFilterWrite, Error> {
        reads.push(self.filter_read(FILTER_DRAFT_RECORD)?);
        let payload = draft.to_payload();
        // An edit goes on from its source's preparation; a layer predicate, a preset and a loaded filter start one.
        let stamp = match source {
            Some((_, RequestOrigin::Editor(stamp))) => Some(stamp.clone()),
            _ => None,
        };
        Ok(PendingFilterWrite {
            record: FILTER_DRAFT_RECORD.to_owned(),
            result: checked_payload_digest(&payload),
            payload,
            source: source.map(|(source, _)| source.clone()),
            reads,
            stamp,
        })
    }

    fn plan_edit(&self, predicate: &Value) -> Result<PendingFilterWrite, Error> {
        let source = self.resolve_filter_source(predicate, &mut self.filter_workspace()?)?;
        self.staged_write(&source.draft(), source.resolved.reads.clone(), Some((predicate, &source.origin)))
    }

    fn plan_preset(&self, args: &BTreeMap<String, Value>) -> Result<PendingFilterWrite, Error> {
        let preset = args.get("preset").and_then(preset_id);
        let preset = preset.ok_or_else(|| Error::new(code::ARGUMENT_FORM, "unknown filter preset"))?;
        let reference = CanonicalObjectRef::from_json(required(FILTER_PRESET_ROW, args, "object")?)?;
        if reference.model.as_ref().is_some_and(|model| *model != self.revision.identity) {
            let detail = "the preset's object belongs to another model";
            return Err(Error::new(c600_kernel::codes::IDENTITY_MISMATCH, detail));
        }
        let orbit = match reference.object {
            Object::Orbit(orbit) if orbit < c600_kernel::ORBITS => orbit as u64,
            _ => return Err(invalid(format!("the preset `{preset}` takes one of the model's orbits"))),
        };
        let rule = preset_rule(preset, orbit).expect("a recognized preset");
        let mut workspace = self.filter_workspace()?;
        let definition = workspace.build(vec![rule]).map_err(Unchecked::into_error)?.into_definition();
        let draft = DraftFilter { definition, composition: FilterComposition::Replace, target: FilterKind::Query };
        self.staged_write(&draft, workspace.reads().values().cloned().collect(), None)
    }

    fn plan_load(&self, filter: &Value) -> Result<PendingFilterWrite, Error> {
        let form = || Error::new(code::ARGUMENT_FORM, "`filter` is not a `SavedFilterRef`");
        let wanted = SavedFilterRef::from_json(filter).ok_or_else(form)?;
        let record = saved_filter_record(&wanted.name);
        let value =
            self.record(&record).ok_or_else(|| invalid(format!("no saved filter is named `{}`", wanted.name)))?;
        if self.saved_filter_destination(&wanted.name)?.as_ref() != Some(&wanted) {
            return Err(Error::new(code::REVISION_CHANGED, "the saved filter is not the one the reference names"));
        }
        let mut workspace = self.filter_workspace()?;
        let saved = check_filter_record(&record, value, &mut workspace);
        let checked = saved.map_err(StoredFilterError::into_command_error)?.usable()?;
        let definition = checked.definition.into_definition();
        let target = definition.kind;
        let draft = DraftFilter { definition, composition: FilterComposition::Replace, target };
        let mut reads: Vec<RecordRead> = workspace.reads().values().cloned().collect();
        reads.push(self.filter_read(&record)?);
        self.staged_write(&draft, reads, None)
    }

    fn plan_save(&self, args: &BTreeMap<String, Value>) -> Result<PendingFilterWrite, Error> {
        let predicate = required(FILTER_SAVE_ROW, args, "predicate")?;
        let definition = self.check_applied_source(predicate)?.into_definition();
        let name = args.get("name").and_then(Value::as_str).filter(|name| !name.is_empty());
        let name = name.ok_or_else(|| Error::new(code::ARGUMENT_FORM, "`filter.save` requires a nonempty `name`"))?;
        // An approval names the filter it replaces, so with one the destination must be that filter and still stand.
        let approval = self.filter_state.approval.as_ref();
        let approval = approval.filter(|a| a.predicate.to_json() == *predicate && a.existing.name == name);
        match (self.saved_filter_destination(name)?, approval) {
            (None, None) => {}
            (current, Some(approval)) if current.as_ref() == Some(&approval.existing) => {}
            (_, Some(_)) => {
                let detail = format!("the saved filter `{name}` is not the one whose replacement was approved");
                return Err(Error::new(code::REVISION_CHANGED, detail));
            }
            (Some(_), None) => {
                let detail = format!("a saved filter is named `{name}`; replacing it needs the solver's approval");
                return Err(Error::new(code::SAVED_SET_EXISTS, detail));
            }
        }
        let saved = SavedFilter { name: name.to_owned(), definition };
        let mut reads = self.filter_workspace()?.check_save(&saved).map_err(Unchecked::into_error)?;
        reads.insert(FILTER_APPLY_RECORD.to_owned(), self.filter_read(FILTER_APPLY_RECORD)?);
        let payload = saved.to_payload();
        Ok(PendingFilterWrite {
            record: saved_filter_record(name),
            result: checked_payload_digest(&payload),
            payload,
            source: Some(predicate.clone()),
            reads: reads.into_values().collect(),
            stamp: None,
        })
    }

    /// The result and the one write that filter row `program` completes with (P5-12). `None` for every other row,
    /// whose output stays as it is; it writes no filter record (P5-13), and `structure.layer` none but the pair asked for.
    pub(super) fn filter_row_write(
        &self,
        program: &ProgramJob,
        output: &mut JobOutput,
    ) -> Result<Option<(String, RecordWrite)>, Error> {
        check_owner(&program.row, output.records.keys().map(String::as_str))?;
        match program.row.as_str() {
            FILTER_APPLY_ROW => self.applied_write(program, std::mem::take(&mut output.records)).map(Some),
            row if writes_filter(row) => self.pending_write(program, std::mem::take(&mut output.records)).map(Some),
            STRUCTURE_LAYER_ROW => check_layer(program, output).map(|()| None),
            _ => Ok(None),
        }
    }

    /// The completion's writes, once they obey the contract ([`CommandLayer::check_filter_writes`]). Borrowed writes,
    /// a replay's, are copied only then.
    pub(super) fn checked_writes(
        &self,
        row: &str,
        result: &str,
        records: Cow<'_, [RecordWrite]>,
    ) -> Result<CheckedWrites, Error> {
        self.check_filter_writes(row, TransactionKind::Workspace, &records, Some(result))?;
        self.free(&records.iter().map(|write| write.name.clone()).collect())?;
        if matches!(records, Cow::Borrowed(_)) && is_filter_row(row) {
            note_copy();
        }
        Ok(CheckedWrites { result: result.to_owned(), records: records.into_owned() })
    }

    /// `filter.apply`'s record: the entry writes the reference it was given, native or in the runtime's form, and the
    /// layer replaces it with the definition of that preview, which must be the one admission bound to this job. The
    /// row's gate has just found it fresh ([`CommandLayer::check_filter_fresh`]).
    fn applied_write(
        &self,
        program: &ProgramJob,
        mut records: BTreeMap<String, RecordValue>,
    ) -> Result<(String, RecordWrite), Error> {
        let entry = records.remove(FILTER_APPLY_RECORD).filter(|_| records.is_empty());
        let entry = entry.ok_or_else(|| invalid("`filter.apply`'s entry writes the one record `filter.apply`"))?;
        let submitted = program.args.get("preview").and_then(filter_preview_ref);
        let tagged = || decode_legacy_apply_ref(&entry.payload).map(|(epoch, job)| (job, epoch));
        let written = filter_preview_ref(&entry.payload).or_else(tagged);
        if submitted.is_none() || written != submitted {
            return Err(invalid("`filter.apply`'s entry writes the reference that was submitted"));
        }
        let admitted = self.filter_state.applies.get(&program.job);
        let admitted = admitted.ok_or_else(|| {
            Error::new(code::STALE_FILTER_PREVIEW, "the job holds no filter preview that it was admitted with")
        })?;
        let payload = admitted.definition().to_payload();
        let value = RecordValue { payload, provenance: entry.provenance };
        let result = checked_payload_digest(&value.payload);
        Ok((result, RecordWrite { name: FILTER_APPLY_RECORD.to_owned(), value: Some(value) }))
    }

    /// The write that admission prepared for the job, if everything it was made from still stands and the editor has
    /// nothing newer: neither in force, nor asked for and still to be staged.
    fn pending_write(
        &self,
        program: &ProgramJob,
        records: BTreeMap<String, RecordValue>,
    ) -> Result<(String, RecordWrite), Error> {
        let pending = self.filter_state.writes.get(&program.job);
        let pending = pending.ok_or_else(|| invalid(format!("`{}`'s job has no prepared write", program.row)))?;
        if let Some(stamp) = &pending.stamp {
            let waiting = self.filter_state.writes.values().filter_map(|write| write.stamp.as_ref());
            if self.filter_state.current.iter().chain(waiting).any(|other| other.serial > stamp.serial) {
                return Err(Error::new(code::STALE_FILTER_PREVIEW, SUPERSEDED));
            }
        }
        if !pending.reads.iter().all(|read| self.read_stands(read)) {
            let detail = format!("a record that `{}` was prepared from or replaces has changed", program.row);
            return Err(Error::new(code::REVISION_CHANGED, detail));
        }
        match &pending.source {
            Some(source) if program.row == FILTER_SAVE_ROW => drop(self.check_applied_source(source)?),
            Some(source) => self.check_filter_source(source)?,
            None => {}
        }
        let provenance = single_provenance(program, records, &pending.record)?;
        let value = RecordValue { payload: pending.payload.clone(), provenance };
        Ok((pending.result.clone(), RecordWrite { name: pending.record.clone(), value: Some(value) }))
    }

    /// The durable contract of the filter records (K2 P5's rule 5): which rows write them, how many, and what. A
    /// filter row writes exactly one present record, its own; no other row writes one. The record is in the limits, a
    /// `filter-1` record's result is its payload's digest, a preset is one of the three expansions, a preset and a
    /// loaded filter replace, and a saved filter is the applied one and makes a legal graph. A record of another
    /// format or model, and a reference from before `filter-1`, may stand under its owner and is unavailable.
    ///
    /// What a replay cannot know, the arguments and the solver's approval, only the live path checks.
    pub(super) fn check_filter_writes(
        &self,
        row: &str,
        kind: TransactionKind,
        writes: &[RecordWrite],
        result: Option<&str>,
    ) -> Result<(), Error> {
        if row == super::things::ROW {
            return self.check_things(writes).map_err(invalid);
        }
        check_owner(row, writes.iter().map(|write| write.name.as_str()))?;
        if !is_filter_row(row) {
            return Ok(());
        }
        let [RecordWrite { name, value: Some(value) }] = writes else {
            return Err(invalid(format!("`{row}` writes exactly one present record")));
        };
        if kind != TransactionKind::Workspace || !is_reserved_filter_record(name) {
            return Err(invalid(format!("`{row}` writes only its own filter record, when its job completes")));
        }
        let model = &self.revision.identity;
        let view = preflight_filter_record(name, &value.payload, &value.provenance, model);
        let view = view.map_err(StoredFilterError::into_command_error)?;
        let obeys = match &view {
            FilterRecordView::Legacy { .. } | FilterRecordView::Unusable(_) => return Ok(()),
            FilterRecordView::Definition(_) => true,
            FilterRecordView::Draft(draft) => match row {
                FILTER_PRESET_ROW => draft.is_preset(),
                FILTER_LOAD_ROW => draft.replaces(),
                _ => true,
            },
            FilterRecordView::Saved(saved) => {
                let applied = self.record(FILTER_APPLY_RECORD).map(|applied| &applied.payload);
                if applied.is_none() || value.payload.get("definition") != applied {
                    return Err(invalid("a saved filter is the applied one"));
                }
                let workspace = FilterWorkspace::durable(&self.records, &self.origins, model);
                workspace.check_save(&saved.decode()).map_err(Unchecked::into_error)?;
                true
            }
        };
        if !obeys {
            return Err(invalid(format!("`{row}` does not stage this draft")));
        }
        if result != Some(checked_payload_digest(&value.payload).as_str()) {
            return Err(invalid(format!("the result of `{row}` is not its record's digest")));
        }
        Ok(())
    }
}

/// `structure.layer`'s record is a predicate when it is the canonical pair, so that pair must be the one asked for. An
/// output of another form completes and is no predicate.
fn check_layer(program: &ProgramJob, output: &JobOutput) -> Result<(), Error> {
    let written =
        output.records.get(STRUCTURE_LAYER_ROW).and_then(|value| decode_legacy_layer_predicate(&value.payload));
    let Some((cell, layer)) = written else { return Ok(()) };
    let asked = (nat(program.args.get("cell")), nat(program.args.get("layer")));
    if asked != (Some(u64::from(cell)), Some(u64::from(layer))) {
        return Err(invalid("`structure.layer`'s entry writes the cell and the layer it was asked for"));
    }
    Ok(())
}
