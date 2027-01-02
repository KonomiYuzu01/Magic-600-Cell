//! The box of a solve's files (ADR-D01.79; `file.box.set`; draft): for each file its shelf and whether it is pinned, one
//! record `box/<file>` ([`kept::Boxed`]), where `<file>` is the name that the list of the documents gives it. It is a
//! record of the solve and not part of the file, whose bytes nobody touches here.
//!
//! - `file.document.open`, and `file.document.save_as` for the new name, put a file into the box: its document's kind says
//!   on which shelf ([`DocumentKind::shelf`]). A file that has a record keeps it. With a Save As the shelf and the pin go
//!   along to the new name. The old file stays on its shelf, and its pin goes with the document, whose tab it is.
//! - That write is an action of its own, of the command `<command>#box` under the row of the box, since the opening
//!   itself is none. The document's operation is done when it is made: when it fails, the answer says so in `box`
//!   (`{"code", "message"}`), and in read-only recovery there is none.
//! - `file.box.set {document, shelf?, pinned?}` changes a record, or with an empty `shelf` takes it away. It names a file
//!   of the box, open or closed, or an open document by its id. A name that a file has means that file: a document that
//!   was saved under another name keeps the old one as its id.
//! - Every write is one job completion that stands in no history, so no undo moves a file, and a replay takes only what
//!   the row makes ([`CommandLayer::replay_box`]).
//!
//! A document without a file has no place in the box, and nothing here reads a file: whether one is there is the host's to
//! look at.

use super::kept::{Boxed, Kept, Shelf};
use super::*;
use crate::documents::DocumentKind;

fn invalid<T>(detail: impl Into<String>) -> Result<T, Error> {
    Err(Error::new(code::ARGUMENT_FORM, detail))
}

fn record_of(file: &str) -> String {
    format!("{BOX_PREFIX}{file}")
}

/// What the row writes as the record `name`.
pub(super) fn value_of(name: &str, boxed: &Boxed) -> RecordValue {
    let payload = boxed.to_payload();
    let provenance = format!("{BOX_ROW}/{name}/{}", digest(&payload));
    RecordValue { payload, provenance }
}

fn write_of(file: &str, boxed: Option<&Boxed>) -> RecordWrite {
    let name = record_of(file);
    let value = boxed.map(|boxed| value_of(&name, boxed));
    RecordWrite { name, value }
}

/// The result of a completion that wrote `writes`.
fn result_of(writes: &[RecordWrite]) -> String {
    digest(&Value::Array(writes.iter().map(RecordWrite::to_json).collect()))
}

fn placed(kind: DocumentKind) -> Boxed {
    Boxed { shelf: Shelf::from_name(kind.shelf()), pinned: Some(false) }
}

impl<S: Store> CommandLayer<S> {
    /// The place of `file` in the box, when it has a record there.
    pub fn boxed(&self, file: &str) -> Option<Boxed> {
        let name = record_of(file);
        Boxed::read(&name, &self.record(&name)?.payload).ok()
    }

    /// The files that have a record in the box, by name. A record that an earlier build let another row write under such a
    /// name, and that does not read as a place, is none.
    pub fn in_the_box(&self) -> impl Iterator<Item = (&str, Boxed)> {
        let from = self.records().range(BOX_PREFIX.to_owned()..);
        from.map_while(|(name, _)| name.strip_prefix(BOX_PREFIX))
            .filter(|file| !file.is_empty())
            .filter_map(|file| Some((file, self.boxed(file)?)))
    }

    /// `file.box.set {document, shelf?, pinned?}`, the solver's hand alone. Refused, writing nothing: neither member
    /// (`KN5:input.argument_form`, as all of these), a shelf that is none of the five and not empty, a pin for a file that
    /// leaves the box, a document without a file, a name that nobody has, and an empty shelf for a file without a record.
    pub(super) fn set_box(
        &mut self,
        caller: &Caller,
        invocation: &Invocation,
        request: &str,
        args: &BTreeMap<String, Value>,
    ) -> Result<(Option<u64>, Status), Error> {
        let shelf = args.get("shelf").and_then(Value::as_str);
        let pinned = args.get("pinned").map(|pinned| pinned == &Value::Bool(true));
        let shelf = match shelf {
            None if pinned.is_none() => return invalid("`shelf` or `pinned` says what changes"),
            None => None,
            Some("") if pinned == Some(true) => return invalid("a file that leaves the box takes no pin"),
            Some("") => Some(None),
            Some(name) => match Shelf::from_name(name) {
                Some(shelf) => Some(Some(shelf)),
                None => {
                    let detail = "`shelf` is `notes`, `tools`, `results`, `trials` or `pictures`, or empty";
                    return invalid(detail);
                }
            },
        };
        let named = args.get("document").and_then(Value::as_str).unwrap_or_default();
        let (file, kept, now) = if let Some(place) = self.boxed(named) {
            (named.to_owned(), true, place)
        } else {
            let open = self.open_documents();
            let of_that_name = open.iter().find(|of| of.file.as_deref() == Some(named));
            let Some(of) = of_that_name.or_else(|| open.iter().find(|of| of.document == named)) else {
                return invalid(format!("`{named}` is neither open nor in the box"));
            };
            let Some(file) = &of.file else {
                return invalid("Save it first. A document without a file has no place in the box.");
            };
            let place = self.boxed(file);
            (file.clone(), place.is_some(), place.unwrap_or_else(|| placed(of.kind)))
        };
        let write = match shelf {
            Some(None) if !kept => {
                return invalid(format!("`{file}` is not in the box; it stands there while it is open"));
            }
            Some(None) => write_of(&file, None),
            set => {
                let place = Boxed { shelf: set.flatten().or(now.shelf), pinned: pinned.or(now.pinned) };
                write_of(&file, Some(&place))
            }
        };
        self.write_box(Meta::of(caller, invocation, request), vec![write])
    }

    /// Puts the file of `answer`, a document's that was opened or saved under a name, into the box, when it is not there:
    /// with the place of `old`, the file that the document had before, or else on the shelf of its kind. Gives the answer
    /// back, with why in `box` when the record could not be written.
    pub(super) fn put_in_box(&mut self, invocation: &Invocation, old: Option<&str>, mut answer: Value) -> Value {
        let file = answer.get("file").and_then(Value::as_str).filter(|file| !file.is_empty());
        let kind = answer.get("kind").and_then(Value::as_str).and_then(DocumentKind::named);
        let (Some(file), Some(kind), None) = (file, kind, &self.recovery) else { return answer };
        let writes = match old.filter(|old| *old != file).and_then(|old| Some((old, self.boxed(old)?))) {
            Some((old, place)) => {
                let unpinned = Boxed { pinned: Some(false), ..place.clone() };
                let goes_on = (place.pinned == Some(true)).then(|| write_of(old, Some(&unpinned)));
                std::iter::once(write_of(file, Some(&place))).chain(goes_on).collect()
            }
            None if self.boxed(file).is_some() => return answer,
            None => vec![write_of(file, Some(&placed(kind)))],
        };
        // The command ID of an earlier action is another's, whatever a caller names its commands.
        let scope = Caller::Shell.scope();
        let used = |command: &String| {
            let key = (scope.clone(), command.clone());
            self.receipts.contains_key(&key) || self.lost.contains_key(&key)
        };
        let numbered = (2u64..).map(|n| format!("{}#box-{n}", invocation.command));
        let mut commands = std::iter::once(format!("{}#box", invocation.command)).chain(numbered);
        let Some(command) = commands.find(|command| !used(command)) else { return answer };
        let args = json::object([("document", Value::String(file.to_owned()))]);
        let (row, epoch) = (BOX_ROW.to_owned(), invocation.epoch);
        let step = Invocation { command, row, args, epoch, token: None, budget: None };
        let request = self.request(&Caller::Shell, &step, &[]);
        let ended = self.write_box(Meta::of(&Caller::Shell, &step, &request), writes);
        let why = match ended {
            Ok((_, Status::Completed(_))) => return answer,
            Err(error) | Ok((_, Status::Failed(error) | Status::Refused(error))) => error,
            Ok(_) => {
                let unknown = || Error::new(code::COMMIT_FATE, "the store cannot say whether the record landed");
                self.recovery.clone().unwrap_or_else(unknown)
            }
        };
        if let Value::Object(fields) = &mut answer {
            let why = [("code", Value::String(why.code.to_owned())), ("message", Value::String(why.detail))];
            fields.insert("box".to_owned(), json::object(why));
        }
        answer
    }

    fn write_box(&mut self, meta: Meta, mut writes: Vec<RecordWrite>) -> Result<(Option<u64>, Status), Error> {
        writes.sort_by(|a, b| a.name.cmp(&b.name));
        let writes = self.checked_writes(BOX_ROW, &result_of(&writes), Cow::Owned(writes))?;
        let job = self.next_job();
        let adoption = self.workspace_adoption(meta, job, writes, None);
        self.transact(adoption)
    }

    /// The receipt of the action by which the document command `command` put a file into the box
    /// ([`CommandLayer::put_in_box`]): an action of its own, of which that command's receipt says nothing. None where it
    /// wrote none.
    pub fn box_step(&self, command: &str) -> Option<Receipt> {
        let scope = Caller::Shell.scope();
        let numbered = (2u64..).map(|n| format!("{command}#box-{n}"));
        let used = std::iter::once(format!("{command}#box")).chain(numbered).map_while(|step| {
            let key = (scope.clone(), step);
            let receipt = self.receipts.get(&key).map(|record| record.receipt.clone());
            (receipt.is_some() || self.lost.contains_key(&key)).then_some(receipt)
        });
        used.last().flatten()
    }

    /// Whether a stored action under the row of the box is one that the solver's press makes: one record, or the two of a
    /// Save As, each of a file, with a place in the form that the row writes or taken away from where one was.
    pub(super) fn replay_box(&self, stored: &Transaction) -> Result<(), String> {
        let made = |write: &RecordWrite| {
            let file = write.name.strip_prefix(BOX_PREFIX).filter(|file| !file.is_empty());
            file.is_some_and(|file| match &write.value {
                None => stored.records.len() == 1 && self.boxed(file).is_some(),
                Some(value) => {
                    Boxed::from_payload(&value.payload).is_some_and(|boxed| value_of(&write.name, &boxed) == *value)
                }
            })
        };
        let ours = stored.kind == TransactionKind::Workspace
            && matches!(stored.caller, Caller::Shell)
            && (1..=2).contains(&stored.records.len())
            && stored.records.windows(2).all(|pair| pair[0].name < pair[1].name)
            && stored.records.iter().all(made)
            && stored.result.as_deref() == Some(&*result_of(&stored.records));
        ours.then_some(()).ok_or_else(|| format!("a write by `{BOX_ROW}` that no press of the solver makes"))
    }
}
