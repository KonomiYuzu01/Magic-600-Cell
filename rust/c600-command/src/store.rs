//! Step 9's durable transaction (chapter 08 section 7; KN5.16) and the reopen (KN5.23).
//!
//! The command layer writes each durable action as one [`Transaction`] and adopts its result only when the store
//! answers [`Fate::Durable`]. The transaction carries the action's effect and its terminal receipt
//! ([`Transaction::receipt`] is a function of its fields), so both land in one write (KN5.23). [`Reopen::history`]
//! hands the layer the session's [`Genesis`] and every durable transaction in order, and
//! [`crate::CommandLayer::open`] replays them through the kernel. LP2's session store implements both traits over KN4's
//! journal (`c600_session::JournalStore`); [`MemoryStore`] keeps them in memory and can be told the fate of the next
//! ones, for the rollback and unknown-outcome rehearsals.
//!
//! A record write and the undo or redo of one carry the record's value after the action ([`Transaction::record`]). The
//! journal form names `record` only for them, so a journal written before KN5's stage 3 reads unchanged. In the same
//! way a protection-policy change and the undo or redo of one carry the policy after the action
//! ([`Transaction::policy`]), and only they name `policy` (draft), so a journal written before the Strict mode reads
//! unchanged. A twist row's action, a commit of `twist.apply` or `jumble.twist.menu` or a `jumble_move`, carries its
//! exact rotation's record ([`Transaction::rotation`]), and only it names `rotation` (draft), so a journal without
//! twists reads unchanged. A crossing (`jumble.on`) carries its crossing record and an exit (`jumble.off`) its exit
//! record, both as [`Transaction::crossing`], and only they name `crossing` (draft). A word commit (`jumble_word`,
//! `jumble.word.commit`) carries its letters' rotation records in order ([`Transaction::rotations`]), and only it names
//! `rotations` (draft), so a journal without word commits reads unchanged. A commit of a word whose origin the host has
//! carries that word's provenance block ([`Transaction::block`]), and only a word's commit names `block` (draft), so a
//! journal written before commits kept their blocks reads unchanged. A change that goes into the history of the desk
//! (ADR-D01.14) names that history ([`Transaction::history`]), and only it names `history`: a journal written before the
//! desk had one reads unchanged, and its changes stay in the histories that it was written with, whatever the table says
//! of their rows now.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};
use c600_kernel::{IdentityBlock, ProtectionMode, Puzzle};

use crate::budget::Budget;
use crate::jumble::{crossing_reads, exit_reads, JUMBLE_TWIST_ROW};
use crate::layer::marks::RESTORE_ROW;
use crate::layer::notes::Note;
use crate::layer::{takes_away, Caller, PARTIAL_UNDO_ROW};
use crate::receipt::{CommitRecord, Completion, CompletionKind, Error, Receipt, ResultRef, Revision, Status};
use crate::table::UndoClass;
use crate::twist::{record_reads, TWIST_ROW};
use crate::workspace::RecordWrite;

/// The most bytes that a commit's block has: FP.9's `record_decoded`, which bounds a record's value and so its block.
const BLOCK_BYTES: usize = 67_108_864;
/// FP.5's largest integer, 2^53 - 1.
const MAX_INTEGER: u64 = 9_007_199_254_740_991;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransactionKind {
    Commit,
    Undo,
    Redo,
    /// A change of the protected set through `protection.orbit.set`.
    Protection,
    /// A language-defined workspace row's completion (KN5.23).
    Workspace,
    /// A workspace record's write through `workspace.set` (KN5's stage 3).
    Record,
    /// A change of the protection policy, Net or Strict, through `protection.policy.set` (KN2.4, LB2.3; draft).
    Policy,
    /// A crossing between the modes: Jumble on through `jumble.on` (ONE.54, ONE.55; draft).
    Crossing,
    /// A pose move with Jumble on through `jumble.twist.menu` (FP.31's `jumble_move`, JI.35; draft).
    JumbleMove,
    /// The crossing back: Jumble off through `jumble.off`, at A5's label checkpoint (FP.31's `exit`, ONE.54, JI.27;
    /// draft).
    Exit,
    /// A menu word with Jumble on through `jumble.word.commit`, committed whole as one action (ADR-D01.12, revision 6;
    /// ADR-D02's finding D02-01; draft).
    JumbleWord,
    /// A move of the head to a step of the solve through `session.branch.select`, or `session.branch.open`, which opens a
    /// line there (ADR-D01.15, revision 7; P3-H; draft). `target` is the step. The action makes no turn, and the one that
    /// opens a line can write its name.
    Branch,
}

impl TransactionKind {
    pub fn name(self) -> &'static str {
        match self {
            TransactionKind::Commit => "commit",
            TransactionKind::Undo => "undo",
            TransactionKind::Redo => "redo",
            TransactionKind::Protection => "protection",
            TransactionKind::Workspace => "workspace",
            TransactionKind::Record => "record",
            TransactionKind::Policy => "policy",
            TransactionKind::Crossing => "crossing",
            TransactionKind::JumbleMove => "jumble_move",
            TransactionKind::Exit => "exit",
            TransactionKind::JumbleWord => "jumble_word",
            TransactionKind::Branch => "branch",
        }
    }

    /// Every kind that the layer writes and a reader of the journal takes.
    pub const ALL: [TransactionKind; 12] = [
        TransactionKind::Commit,
        TransactionKind::Undo,
        TransactionKind::Redo,
        TransactionKind::Protection,
        TransactionKind::Workspace,
        TransactionKind::Record,
        TransactionKind::Policy,
        TransactionKind::Crossing,
        TransactionKind::JumbleMove,
        TransactionKind::Exit,
        TransactionKind::JumbleWord,
        TransactionKind::Branch,
    ];

    pub fn from_name(name: &str) -> Option<TransactionKind> {
        TransactionKind::ALL.into_iter().find(|kind| kind.name() == name)
    }
}

/// The kind under which the journal keeps a change of the layers of locks (ADR-D01.65). For this program it is a completion
/// like those of every other workspace row, but it alone raises the revision of the protection. A program from before the
/// layers does not know the name and stops at the record, before it replays a revision that it cannot reach.
const LOCK_KIND: &str = "lock";

/// The kind of a stored transaction. The first journals with layers called a change of them `workspace`, and they read.
pub(crate) fn kind_of(value: &Value) -> Option<TransactionKind> {
    match value.get("kind")?.as_str()? {
        LOCK_KIND => crate::layer::locks::writes(value.get("row")?.as_str()?).then_some(TransactionKind::Workspace),
        name => TransactionKind::from_name(name),
    }
}

/// Why the stored transaction `value` does not read. No program up to this one wrote a kind that this one does not know.
pub fn unread(value: &Value) -> Option<String> {
    let text = |key: &str| value.get(key).and_then(Value::as_str);
    let (kind, row) = (text("kind")?, text("row")?);
    kind_of(value).is_none().then(|| {
        format!(
            "`{row}` is kept as `{kind}`, which this version does not know: a newer version of the program wrote it"
        )
    })
}

/// A protection policy's name in H-08's `protection.policy.set` arguments and in the journal: `net` or `strict`.
pub fn policy_name(policy: ProtectionMode) -> &'static str {
    match policy {
        ProtectionMode::Net => "net",
        ProtectionMode::Strict => "strict",
    }
}

/// Reads [`policy_name`]'s form.
pub fn policy_from_name(name: &str) -> Option<ProtectionMode> {
    match name {
        "net" => Some(ProtectionMode::Net),
        "strict" => Some(ProtectionMode::Strict),
        _ => None,
    }
}

/// One durable action: the journal event, its action order, its effect and the receipt fields that must agree (R-06).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transaction {
    pub kind: TransactionKind,
    /// `e<order>`.
    pub event: String,
    /// The action-order number the action takes (LI.9).
    pub order: u64,
    /// For an undo or redo, the order of the action it inverts or repeats.
    pub target: Option<u64>,
    /// Who invoked. The receipt's record is keyed by the caller's command-ID space and the command ID (draft).
    pub caller: Caller,
    pub command: String,
    pub row: String,
    pub request: String,
    /// `Digest<literal word>` of what the action applies; empty for an action that moves no piece.
    pub literal: String,
    pub pre: String,
    pub post: String,
    /// The revision the action produces.
    pub revision: Revision,
    /// A commit's recipe in the kernel's JSON steps; `null` for every other kind (the move tree keeps it).
    pub recipe: Value,
    /// The protected orbits after the action.
    pub orbits: Vec<usize>,
    /// Whether the solver confirmed a release (LI.26).
    pub confirm: bool,
    /// A workspace completion's job.
    pub job: Option<u64>,
    /// A workspace completion's result digest.
    pub result: Option<String>,
    /// A record write's record and value, or for the undo or redo of one the record's value after the inverse or the
    /// repeat. `None` for every other action.
    pub record: Option<RecordWrite>,
    /// A policy change's protection policy after it, or for the undo or redo of one the policy after the inverse or the
    /// repeat. `None` for every other action: the policy in force is the one the last such action left, Net from a
    /// session's start.
    pub policy: Option<ProtectionMode>,
    /// A workspace row's record writes, as its job's output gave them, in the order of their names (LP3's C6, its
    /// second common need; draft). Empty for every other action.
    pub records: Vec<RecordWrite>,
    /// A twist row's exact rotation, on a commit of `twist.apply` or `jumble.twist.menu` and on a jumble move: its
    /// resolution's record, with the request binding, the request digest, the choice and the exact rotation at the cap
    /// (KN3.8, KN3.9; draft). `None` for every other action.
    pub rotation: Option<Value>,
    /// A word commit's exact rotations: each letter's resolution record, in `rotation`'s form, in the order the word
    /// applies them (draft). Empty for every other action.
    pub rotations: Vec<Value>,
    /// A crossing's record: for an entry, its entrance, from an exit root the exit's event and its record's SHA-256,
    /// the jumbling identity block it was made under, and its witness's or suffix's letter count and
    /// `Digest<literal word>`; for an exit, the episode it ends, the identity block, the jumbling journal, the pose
    /// and label digests and A5's certificate ([`crate::jumble`]; draft). `None` for every other action.
    pub crossing: Option<Value>,
    /// A word's commit: the word's own provenance block, the exact FP.17 text that the host's reader checked before the
    /// commit was written (BND.35, PS1.16, PS1.32; draft). It is not one of `blocks`, whose order cannot say which block
    /// is the word's. `None` for every other action, for a word whose origin nothing states and for a commit journaled
    /// before commits kept their blocks: such a commit reads `unknown` (BND.21), never `own`.
    pub block: Option<String>,
    /// The part blocks a record write, a workspace row's completion or a commit with its word's block keeps for the
    /// session, as the host's reader gave them for the blocks it writes ([`crate::Provenance::parts`]): each block's
    /// text, those the session did not keep yet, in the order of the SHA-256 of their bytes (BND.24, BND.85, CT-BND-27;
    /// draft). Empty for every other action.
    pub blocks: Vec<String>,
    /// A workspace row's completion: the budget its job was admitted under ([`crate::budget`]; draft). `None` for
    /// every other action.
    pub budget: Option<Budget>,
    /// Where the action stands, when it says so (ADR-D01.14; owner, 31 December 2026): only a change of the protected set
    /// or of its policy, a record write or a workspace row's completion that writes records does. An action that says
    /// nothing stands in the history that its row had before there was a history of the desk ([`class_before`]), whatever
    /// the command table says of the row now. The undo and redo of a change say nothing: their row does.
    pub history: Option<Stands>,
}

/// The two places where an action can say that it stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stands {
    /// In the history of the desk, which `desk.undo` and `desk.redo` step.
    Desk,
    /// In no history: no undo and no redo reaches it.
    Nowhere,
}

impl Stands {
    /// Its name in the journal.
    pub fn name(self) -> &'static str {
        match self {
            Stands::Desk => DESK,
            Stands::Nowhere => "none",
        }
    }

    /// Reads [`Stands::name`]'s form.
    pub fn from_name(name: &str) -> Option<Stands> {
        [Stands::Desk, Stands::Nowhere].into_iter().find(|stands| stands.name() == name)
    }
}

/// The name of the desk's history, in the journal and where a list is asked for.
pub const DESK: &str = "desk";

/// The undo class that each workspace row had in the command table of 222 rows, the last one before the desk had a history
/// of its own. A later table may give a row another class, and these lists never change: a stored action that names no
/// history is read by them ([`class_before`]).
const WORKSPACE_BEFORE: [&str; 55] = [
    "block.add_current",
    "block.add_home",
    "block.reference.set",
    "block.remove",
    "buffer.assign",
    "endgame.configure",
    "file.macro.import",
    "filter.apply",
    "filter.edit",
    "filter.load",
    "filter.preset",
    "filter.save",
    "grip.anchor.set",
    "grip.behavior.set",
    "grip.rebind",
    "intent.set",
    "jumble.scramble",
    "jumble.twist.append",
    "keyboard.disclosure.set",
    "list.row.copy",
    "macro.add",
    "macro.compose",
    "macro.metadata.set",
    "macro.operand.set",
    "macro.replace",
    "macro.save",
    "macro.variant.create",
    "operation.cleanup.from_prepare",
    "operation.new",
    "operation.phase.append_twist",
    "operation.phase.edit",
    "operation.reuse",
    "orbit.switch",
    "protection.orbit.set",
    "protection.orbit.unlock",
    "protection.policy.set",
    "protection.position.protect",
    "protection.position.release",
    "recording.convert",
    "reference.set",
    "session.scramble",
    "set.save",
    "setup.row.use",
    "structure.filter.compose",
    "structure.layer",
    "structure.select",
    "target.current.set",
    "target.frame.set",
    "target.next.activate",
    "target.next.clear",
    "target.next.set",
    "worksheet.load",
    "worksheet.save",
    "workspace.reset",
    "workspace.set",
];
const LAYOUT_BEFORE: [&str; 22] = [
    "density.preset.set",
    "file.keymap.apply",
    "keymap.defaults",
    "keymap.edit",
    "keymap.name",
    "keymap.save",
    "motion.preset.set",
    "motion.reduced.set",
    "palette.alias",
    "palette.pin",
    "panel.mount",
    "panel.unmount",
    "radial.edit",
    "reward.set",
    "sound.set",
    "theme.select",
    "theme.tune",
    "token.override.reset",
    "token.override.set",
    "type.scale.set",
    "work.layout.reset",
    "work.layout.set",
];
const NONE_BEFORE: [&str; 12] = [
    "explore.set",
    "grip.select",
    "input.destination.set",
    "operation.preview.cancel",
    "recording.play",
    "recording.start",
    "recording.stop",
    "research.check.run",
    "research.run.reproduce",
    "session.timer.start",
    "session.timer.stop",
    "solve.record.note",
];

/// The undo class of the workspace row `row` in the command table of 222 rows, and `None` for a row that it did not
/// have as one: a commit row, a language-defined row or a later one.
pub fn class_before(row: &str) -> Option<UndoClass> {
    if WORKSPACE_BEFORE.contains(&row) {
        Some(UndoClass::Workspace)
    } else if LAYOUT_BEFORE.contains(&row) {
        Some(UndoClass::Layout)
    } else {
        NONE_BEFORE.contains(&row).then_some(UndoClass::None)
    }
}

/// What a change of the protected set and one of its policy write, beside the records ([`Transaction::writes`]): no
/// record's name begins like this.
pub(crate) const LOCKED: &str = "\0locked";
pub(crate) const POLICY: &str = "\0policy";

/// Whether an action of `kind` under `row` commits a word (BND.35): a commit or a menu word, but not a live twist, and
/// not a partial undo, a reset or a return to a mark, which go over the session's own moves. A commit of a row that this
/// build does not know counts as a word's, so it reads `unknown` until something states its origin.
fn commits_word(kind: TransactionKind, row: &str) -> bool {
    let other = matches!(row, TWIST_ROW | JUMBLE_TWIST_ROW | PARTIAL_UNDO_ROW | "session.reset" | RESTORE_ROW);
    matches!(kind, TransactionKind::Commit | TransactionKind::JumbleWord) && !other
}

/// Whether `text` has the form of a commit's block: one JSON object in FP.5's canonical bytes with their line feed,
/// within [`BLOCK_BYTES`]. FP.17's fields are the host's reader's to check ([`crate::Provenance::check`]).
pub(crate) fn block_reads(text: &str) -> bool {
    fn integers(value: &Value) -> bool {
        match value {
            Value::Number(_) => false,
            Value::Int(n) => n.unsigned_abs() <= MAX_INTEGER,
            Value::Array(items) => items.iter().all(integers),
            Value::Object(fields) => fields.values().all(integers),
            _ => true,
        }
    }
    if text.len() > BLOCK_BYTES {
        return false;
    }
    json::parse(text.as_bytes()).is_ok_and(|value| {
        let mut canonical = Vec::new();
        crate::sets::write(&value, &mut canonical);
        canonical.push(b'\n');
        value.as_object().is_some() && integers(&value) && canonical == text.as_bytes()
    })
}

impl Transaction {
    /// Whether the action commits a word, whose origin its row in the assistance summary states
    /// ([`crate::assistance::journal_rows`]). Only such an action names a `block`.
    pub fn commits_word(&self) -> bool {
        commits_word(self.kind, &self.row)
    }

    /// The names of all that the action writes beside the puzzle: its records', and one name each for the protected set
    /// and for its policy. Two actions of different histories meet where they write the same.
    pub fn writes(&self) -> BTreeSet<String> {
        let records = self.record.iter().chain(&self.records).map(|write| write.name.clone());
        let set = matches!(self.kind, TransactionKind::Protection).then(|| LOCKED.to_owned());
        let policy = matches!(self.kind, TransactionKind::Policy).then(|| POLICY.to_owned());
        records.chain(set).chain(policy).collect()
    }

    /// The action that this one takes back or repeats; `None` for an act of its own, also where its `target` names a step or
    /// a line.
    pub fn steps_over(&self) -> Option<u64> {
        self.target.filter(|_| matches!(self.kind, TransactionKind::Undo | TransactionKind::Redo))
    }

    /// The terminal receipt the action answers: `committed` for a commit, a crossing, a jumble move, a word commit, an
    /// exit, a move to another step, an undo or a redo, `completed(workspace)` for a protection or policy change, a record
    /// write or a workspace row. It is a function of the transaction, so it is durable with the effect (KN5.23).
    pub fn receipt(&self) -> Receipt {
        let status = match self.kind {
            TransactionKind::Commit
            | TransactionKind::Crossing
            | TransactionKind::JumbleMove
            | TransactionKind::JumbleWord
            | TransactionKind::Exit
            | TransactionKind::Branch
            | TransactionKind::Undo
            | TransactionKind::Redo => Status::Committed(CommitRecord {
                event: self.event.clone(),
                pre: self.pre.clone(),
                post: self.post.clone(),
                revision: self.revision.clone(),
            }),
            TransactionKind::Protection
            | TransactionKind::Workspace
            | TransactionKind::Record
            | TransactionKind::Policy => Status::Completed(Completion {
                kind: CompletionKind::Workspace,
                revision: self.revision.clone(),
                result: self.result.clone().map(|digest| ResultRef { job: self.job, digest }),
            }),
        };
        Receipt { command: self.command.clone(), request: self.request.clone(), job: self.job, status }
    }

    /// The journal form (draft). `record` appears only when the action carries a record write, `policy` only when it
    /// carries a policy, `records` only when a workspace row's job wrote records or an undo or redo inverts or repeats
    /// such a completion, `rotation` only on a twist, `rotations` only on a word commit, `crossing` only on a crossing
    /// or an exit, `block` only on a word's commit that has its word's, `blocks` only when the action keeps part blocks,
    /// `budget` only on a workspace row's completion, and `history` only on a change that says where it stands.
    pub fn to_json(&self) -> Value {
        let nat = |n: u64| Value::Int(n as i64);
        let text = |s: &str| Value::String(s.to_owned());
        let locks = self.kind == TransactionKind::Workspace && crate::layer::locks::writes(&self.row);
        let mut value = json::object([
            ("kind", text(if locks { LOCK_KIND } else { self.kind.name() })),
            ("event", text(&self.event)),
            ("order", nat(self.order)),
            ("target", self.target.map_or(Value::Null, nat)),
            ("caller", self.caller.to_json()),
            ("command", text(&self.command)),
            ("row", text(&self.row)),
            ("request", text(&self.request)),
            ("literal", text(&self.literal)),
            ("pre", text(&self.pre)),
            ("post", text(&self.post)),
            ("revision", self.revision.to_json()),
            ("recipe", self.recipe.clone()),
            ("orbits", Value::Array(self.orbits.iter().map(|&orbit| Value::Int(orbit as i64)).collect())),
            ("confirm", Value::Bool(self.confirm)),
            ("job", self.job.map_or(Value::Null, nat)),
            ("result", self.result.clone().map_or(Value::Null, Value::String)),
        ]);
        if let (Value::Object(fields), Some(record)) = (&mut value, &self.record) {
            fields.insert("record".to_owned(), record.to_json());
        }
        if let (Value::Object(fields), Some(policy)) = (&mut value, self.policy) {
            fields.insert("policy".to_owned(), Value::String(policy_name(policy).to_owned()));
        }
        if let (Value::Object(fields), false) = (&mut value, self.records.is_empty()) {
            let records = self.records.iter().map(RecordWrite::to_json).collect();
            fields.insert("records".to_owned(), Value::Array(records));
        }
        if let (Value::Object(fields), Some(rotation)) = (&mut value, &self.rotation) {
            fields.insert("rotation".to_owned(), rotation.clone());
        }
        if let (Value::Object(fields), false) = (&mut value, self.rotations.is_empty()) {
            fields.insert("rotations".to_owned(), Value::Array(self.rotations.clone()));
        }
        if let (Value::Object(fields), Some(crossing)) = (&mut value, &self.crossing) {
            fields.insert("crossing".to_owned(), crossing.clone());
        }
        if let (Value::Object(fields), Some(block)) = (&mut value, &self.block) {
            fields.insert("block".to_owned(), Value::String(block.clone()));
        }
        if let (Value::Object(fields), false) = (&mut value, self.blocks.is_empty()) {
            let blocks = self.blocks.iter().map(|block| Value::String(block.clone())).collect();
            fields.insert("blocks".to_owned(), Value::Array(blocks));
        }
        if let (Value::Object(fields), Some(budget)) = (&mut value, &self.budget) {
            fields.insert("budget".to_owned(), budget.to_json());
        }
        if let (Value::Object(fields), Some(history)) = (&mut value, self.history) {
            fields.insert("history".to_owned(), Value::String(history.name().to_owned()));
        }
        value
    }

    /// The journal form for a store that is about to write the action, once it reads back as the same action. Each store
    /// writes what this gives and nothing else: a record that no reader takes ends the solve before it, and every later
    /// action is lost with it. So a row that journals what [`Transaction::from_json`] does not know is refused at its first
    /// press, in a test as with a solver, and writes nothing.
    pub fn to_journal(&self) -> Result<Value, Error> {
        let form = self.to_json();
        if Transaction::from_json(&form).as_ref() != Some(self) {
            let detail = format!("the solve could not read this action of `{}` again, so it was not written", self.row);
            return Err(Error::new(crate::receipt::code::NONCANONICAL_VALUE, detail));
        }
        Ok(form)
    }

    /// Reads the journal form strictly: every field and no other. `record` belongs to a record write, which carries one
    /// with a value, and to the undo or redo of one, whose value is `null` when the inverse leaves the record empty.
    /// `policy` belongs to a policy change and to the undo or redo of one. `records` belongs to a workspace row's
    /// completion, a non-empty list of writes with values, their names strictly increasing; only a row that takes a record
    /// away ([`takes_away`]) has a write whose value is `null`. And it belongs to the undo or redo of an undoable one, where
    /// a write's value is `null` when the inverse leaves the record empty; an undo or redo carries
    /// at most one of `record`, `policy` and `records`. `rotation` belongs to a commit of `twist.apply` or
    /// `jumble.twist.menu` and to a jumble move, which always carry one in the form [`crate::twist`] reads. `rotations`
    /// belongs to a word commit, which always carries a non-empty list of records in that form and no `rotation`.
    /// `crossing` belongs to a crossing and to an exit, which always carry one in the form [`crate::jumble`] reads for
    /// their kind.
    /// A move to another step ([`TransactionKind::Branch`]) always has a `target`, no recipe and at most one write in its
    /// `records`.
    /// `block` belongs to a word's commit ([`Transaction::commits_word`]), a text in FP.5's canonical form that is no
    /// larger than a record's value may be; a commit journaled before commits kept their blocks has none.
    /// `blocks` belongs to a record write, to a workspace row's completion that writes records and to a commit that
    /// names its `block`, a non-empty list of texts whose SHA-256 strictly increases. `budget` belongs to a workspace
    /// row's completion, in [`Budget::from_json`]'s form; a completion journaled before budgets were declared has none.
    /// `history` belongs to a protection or policy change, to a record write and to a workspace row's completion that
    /// writes records, and says `desk` or `none`; one journaled before the desk had a history has none of the two.
    /// A crossing, a jumble move, a word commit and an exit derive no retained recipe and confirm nothing, so their
    /// `recipe` is `null` and their `confirm` false. A transaction that carries one where it does not belong, or both
    /// `record` and `policy`, or a twist without its rotation, or a word commit without its rotations, or a crossing or
    /// an exit without its record, or a crossing, a jumble move, a word commit or an exit with a recipe or a
    /// confirmation, does not read, so the history stops there (KN5.23).
    pub fn from_json(value: &Value) -> Option<Transaction> {
        let object = value.as_object()?;
        let kind = kind_of(value)?;
        let record = match value.get("record") {
            None => None,
            Some(record) => Some(RecordWrite::from_json(record)?),
        };
        let policy = match value.get("policy") {
            None => None,
            Some(policy) => Some(policy_from_name(policy.as_str()?)?),
        };
        let records = match value.get("records") {
            None => Vec::new(),
            Some(records) => {
                let records: Vec<RecordWrite> =
                    records.as_array()?.iter().map(RecordWrite::from_json).collect::<Option<_>>()?;
                let ordered = records.windows(2).all(|pair| pair[0].name < pair[1].name);
                let inverse = matches!(kind, TransactionKind::Undo | TransactionKind::Redo);
                let row = value.get("row")?.as_str()?;
                let may = |write: &RecordWrite| {
                    write.value.is_some() || kind == TransactionKind::Workspace && takes_away(row, &write.name)
                };
                let written = inverse || records.iter().all(may);
                (!records.is_empty() && ordered && written).then_some(records)?
            }
        };
        let rotation = match value.get("rotation") {
            None => None,
            Some(rotation) => Some(record_reads(rotation).then(|| rotation.clone())?),
        };
        let rotations = match value.get("rotations") {
            None => Vec::new(),
            Some(rotations) => {
                let rotations = rotations.as_array()?;
                (!rotations.is_empty() && rotations.iter().all(record_reads)).then(|| rotations.to_vec())?
            }
        };
        let crossing = match value.get("crossing") {
            None => None,
            Some(crossing) if kind == TransactionKind::Exit => Some(exit_reads(crossing).then(|| crossing.clone())?),
            Some(crossing) => Some(crossing_reads(crossing).then(|| crossing.clone())?),
        };
        let row = value.get("row")?.as_str()?;
        // The borrowed text is judged first, so a block that does not belong here or is too large is never copied.
        let block = match value.get("block") {
            None => None,
            Some(block) => Some(block.as_str().filter(|text| commits_word(kind, row) && block_reads(text))?.to_owned()),
        };
        let blocks = match value.get("blocks") {
            None => Vec::new(),
            Some(blocks) => {
                let blocks: Vec<String> =
                    blocks.as_array()?.iter().map(|block| block.as_str().map(str::to_owned)).collect::<Option<_>>()?;
                let digests: Vec<String> = blocks.iter().map(|block| sha256_hex(block.as_bytes())).collect();
                let ordered = digests.windows(2).all(|pair| pair[0] < pair[1]);
                let writes = match kind {
                    TransactionKind::Record => record.as_ref().is_some_and(|record| record.value.is_some()),
                    TransactionKind::Workspace => !records.is_empty(),
                    _ => block.is_some(),
                };
                (!blocks.is_empty() && ordered && writes).then_some(blocks)?
            }
        };
        let budget = match value.get("budget") {
            None => None,
            Some(budget) if kind == TransactionKind::Workspace => Some(Budget::from_json(budget)?),
            Some(_) => return None,
        };
        let history = match value.get("history") {
            None => None,
            Some(history) => {
                let stands = Stands::from_name(history.as_str()?)?;
                let said = match kind {
                    // No undo or redo opens or closes a lock, so a lock stands in no history once it says where it stands.
                    TransactionKind::Protection | TransactionKind::Policy => stands == Stands::Nowhere,
                    TransactionKind::Record => true,
                    TransactionKind::Workspace => !records.is_empty(),
                    _ => false,
                };
                Some(said.then_some(stands)?)
            }
        };
        let twist = match kind {
            TransactionKind::Commit => row == TWIST_ROW || row == JUMBLE_TWIST_ROW,
            TransactionKind::JumbleMove => true,
            _ => false,
        };
        let bare = !matches!(
            kind,
            TransactionKind::Crossing
                | TransactionKind::JumbleMove
                | TransactionKind::JumbleWord
                | TransactionKind::Exit
        ) || (value.get("recipe")? == &Value::Null && value.get("confirm")? == &Value::Bool(false));
        let recipe = value.get("recipe")?;
        let leads = kind != TransactionKind::Branch
            || (recipe == &Value::Null && value.get("target")? != &Value::Null && records.len() <= 1);
        let carries = match kind {
            TransactionKind::Record => record.as_ref().is_some_and(|record| record.value.is_some()) && policy.is_none(),
            TransactionKind::Policy => policy.is_some() && record.is_none(),
            TransactionKind::Undo | TransactionKind::Redo => {
                usize::from(record.is_some()) + usize::from(policy.is_some()) + usize::from(!records.is_empty()) <= 1
            }
            _ => record.is_none() && policy.is_none(),
        } && (records.is_empty()
            || matches!(
                kind,
                TransactionKind::Workspace | TransactionKind::Undo | TransactionKind::Redo | TransactionKind::Branch
            ))
            && leads
            && rotation.is_some() == twist
            && rotations.is_empty() != (kind == TransactionKind::JumbleWord)
            && crossing.is_some() == matches!(kind, TransactionKind::Crossing | TransactionKind::Exit)
            && bare;
        let keys = 17
            + usize::from(record.is_some())
            + usize::from(policy.is_some())
            + usize::from(!records.is_empty())
            + usize::from(rotation.is_some())
            + usize::from(!rotations.is_empty())
            + usize::from(crossing.is_some())
            + usize::from(block.is_some())
            + usize::from(!blocks.is_empty())
            + usize::from(budget.is_some())
            + usize::from(history.is_some());
        (carries && object.len() == keys).then_some(())?;
        let text = |key: &str| value.get(key)?.as_str().map(str::to_owned);
        let nat = |key: &str| value.get(key)?.as_i64().and_then(|n| u64::try_from(n).ok());
        let optional = |key: &str| match value.get(key)? {
            Value::Null => Some(None),
            Value::Int(n) => u64::try_from(*n).ok().map(Some),
            _ => None,
        };
        let orbits = value.get("orbits")?.as_array()?;
        let orbits = orbits.iter().map(|o| o.as_i64().and_then(|n| usize::try_from(n).ok())).collect::<Option<_>>()?;
        let result = match value.get("result")? {
            Value::Null => None,
            Value::String(digest) => Some(digest.clone()),
            _ => return None,
        };
        let Value::Bool(confirm) = value.get("confirm")? else { return None };
        Some(Transaction {
            kind,
            event: text("event")?,
            order: nat("order")?,
            target: optional("target")?,
            caller: Caller::from_json(value.get("caller")?)?,
            command: text("command")?,
            row: text("row")?,
            request: text("request")?,
            literal: text("literal")?,
            pre: text("pre")?,
            post: text("post")?,
            revision: Revision::from_json(value.get("revision")?)?,
            recipe: recipe.clone(),
            orbits,
            confirm: *confirm,
            job: optional("job")?,
            result,
            record,
            policy,
            records,
            rotation,
            rotations,
            crossing,
            block,
            blocks,
            budget,
            history,
        })
    }
}

/// The identity block's canonical JSON (KN0.1). A token binds its digest (L9).
pub fn identity_json(block: &IdentityBlock) -> Value {
    let optional = |field: &Option<String>| field.clone().map_or(Value::Null, Value::String);
    let puzzle = match block.puzzle {
        Puzzle::Full => "full",
        Puzzle::Jumbling => "jumbling",
    };
    json::object([
        ("puzzle", Value::String(puzzle.into())),
        ("model_id", Value::String(block.model_id.clone())),
        ("menu_id", optional(&block.menu_id)),
        ("menu_order", optional(&block.menu_order)),
        ("contract_rev", optional(&block.contract_rev)),
    ])
}

/// Reads [`identity_json`]'s form strictly.
pub fn identity_from_json(value: &Value) -> Option<IdentityBlock> {
    (value.as_object()?.len() == 5).then_some(())?;
    let optional = |key: &str| match value.get(key)? {
        Value::Null => Some(None),
        Value::String(text) => Some(Some(text.clone())),
        _ => None,
    };
    let puzzle = match value.get("puzzle")?.as_str()? {
        "full" => Puzzle::Full,
        "jumbling" => Puzzle::Jumbling,
        _ => return None,
    };
    Some(IdentityBlock {
        puzzle,
        model_id: value.get("model_id")?.as_str()?.to_owned(),
        menu_id: optional("menu_id")?,
        menu_order: optional("menu_order")?,
        contract_rev: optional("contract_rev")?,
    })
}

/// A session's profile (BND.15, BND.17; draft): `solving` for every ordinary session, `tool_authoring` for the tool
/// editor and `research` for a research workspace. The checker and the runtime have their own enum of the same names;
/// the layer keeps its own, since it depends on no language crate (KN2.6, LI.20), and a host maps them by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Profile {
    Solving,
    ToolAuthoring,
    Research,
}

impl Profile {
    /// Every profile, in BND.15's order.
    pub const ALL: [Profile; 3] = [Profile::Solving, Profile::ToolAuthoring, Profile::Research];

    /// BND.15's name of the profile.
    pub fn name(self) -> &'static str {
        match self {
            Profile::Solving => "solving",
            Profile::ToolAuthoring => "tool_authoring",
            Profile::Research => "research",
        }
    }

    /// The profile BND.15 names `name`, if any.
    pub fn from_name(name: &str) -> Option<Profile> {
        Profile::ALL.into_iter().find(|profile| profile.name() == name)
    }
}

/// A session's start, written once when the layer creates it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Genesis {
    pub session: String,
    pub identity: IdentityBlock,
    /// The epoch the session was created in.
    pub epoch: u64,
    /// The start state's labels.
    pub labels: Vec<i32>,
    /// The start state's label digest.
    pub digest: String,
    /// The protected orbits at the start.
    pub orbits: Vec<usize>,
    /// The session's profile (BND.17; draft): the host sets it at creation, and nothing changes it.
    pub profile: Profile,
}

/// What a reopen reads: the genesis, every epoch a layer opened, and the durable transactions in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct History {
    pub genesis: Genesis,
    pub epochs: Vec<u64>,
    pub transactions: Vec<Transaction>,
    /// A record after the listed transactions that the store could not read: continuity is broken (KN5.23).
    pub damaged: Option<Error>,
}

/// What the store reports for one transaction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fate {
    /// Written and synced.
    Durable,
    /// Not written; the error says why.
    RolledBack(Error),
    /// The store cannot say whether the write happened.
    Unknown,
}

pub trait Store {
    fn watch_timer(&self, _pulse: std::sync::Weak<crate::layer::timer::Pulse>) {}
    fn timer_seconds(&self, _key: &str) -> u64 {
        0
    }
    fn opening_pending(&self) -> bool {
        false
    }

    fn transact(&mut self, transaction: &Transaction) -> Fate;

    /// Whether the event is durable: read at a restart to settle a transaction whose fate was unknown. `None` when the
    /// store cannot tell yet, so the fate stays unknown.
    fn durable(&self, event: &str) -> Option<bool>;

    /// Records a new session's start. A store that keeps no history may ignore it.
    fn begin(&mut self, _genesis: &Genesis) -> Fate {
        Fate::Durable
    }

    /// Keeps the labels of a state under its `digest` beside the history, durably, before an action names it.
    fn keep_state(&mut self, _digest: &str, _labels: &[i32]) -> Result<(), Error> {
        Ok(())
    }

    /// The labels kept under `digest`, as far as the store has them. The caller checks them.
    fn kept_state(&self, _digest: &str) -> Option<Vec<i32>> {
        None
    }

    /// Records that a layer opened the session in `epoch`, so no later open draws it again (L10).
    fn begin_epoch(&mut self, _epoch: u64) -> Fate {
        Fate::Durable
    }

    /// Keeps the time and the origin of an action that is durable, and answers whether it did. Nothing is decided by it.
    fn note(&mut self, _note: &Note) -> bool {
        true
    }

    /// Says that the durable action `order` has no note and gets none, so that nothing waits for it. Its time and origin
    /// are not known.
    fn no_note(&mut self, _order: u64) {}

    /// The notes of the durable actions by their order, read at a reopen after the history. An action without one is an
    /// action whose time and origin are not known.
    fn notes(&mut self) -> BTreeMap<u64, Note> {
        BTreeMap::new()
    }

    /// Keeps `lines`, the words that the session's runs handed out ([`crate::CommandLayer::run_handed_out`]), after those
    /// that it holds, or in their place with `anew`, and answers whether it did. As with a note, nothing is decided by it.
    fn hand_out(&mut self, _lines: &[u8], _anew: bool) -> bool {
        true
    }

    /// The first `limit` bytes of those lines, read at a reopen after the notes.
    fn handed_out(&mut self, _limit: usize) -> Vec<u8> {
        Vec::new()
    }
}

/// A store a session can be reopened from.
pub trait Reopen: Store {
    fn history(&mut self) -> Result<History, Error>;
}

/// The in-memory store.
#[derive(Clone, Debug, Default)]
pub struct MemoryStore {
    /// The durable transactions in order.
    pub log: Vec<Transaction>,
    /// Fates to report for the next transactions, in order; durable once empty.
    pub inject: VecDeque<Fate>,
    /// Whether an injected unknown fate still writes the transaction, as a write whose acknowledgement was lost.
    pub unknown_writes: bool,
    pub genesis: Option<Genesis>,
    pub epochs: Vec<u64>,
    /// The notes of the durable transactions, by their order.
    pub notes: BTreeMap<u64, Note>,
    /// Whether the store fails to write a note, as a full disk would.
    pub refuse_notes: bool,
    /// The lines of the words that runs handed out ([`Store::hand_out`]).
    pub handed: Vec<u8>,
}

impl Store for MemoryStore {
    fn transact(&mut self, transaction: &Transaction) -> Fate {
        if let Err(error) = transaction.to_journal() {
            return Fate::RolledBack(error);
        }
        let fate = self.inject.pop_front().unwrap_or(Fate::Durable);
        if fate == Fate::Durable || (fate == Fate::Unknown && self.unknown_writes) {
            self.log.push(transaction.clone());
        }
        fate
    }

    fn durable(&self, event: &str) -> Option<bool> {
        Some(self.log.iter().any(|t| t.event == event))
    }

    fn begin(&mut self, genesis: &Genesis) -> Fate {
        if self.genesis.is_some() || !self.log.is_empty() {
            return Fate::RolledBack(Error::new(crate::receipt::code::SESSION_EXISTS, "the store holds a session"));
        }
        self.genesis = Some(genesis.clone());
        Fate::Durable
    }

    fn begin_epoch(&mut self, epoch: u64) -> Fate {
        self.epochs.push(epoch);
        Fate::Durable
    }

    fn note(&mut self, note: &Note) -> bool {
        if !self.refuse_notes {
            self.notes.insert(note.order, note.clone());
        }
        !self.refuse_notes
    }

    fn notes(&mut self) -> BTreeMap<u64, Note> {
        self.notes.clone()
    }

    fn hand_out(&mut self, lines: &[u8], anew: bool) -> bool {
        if anew {
            self.handed.clear();
        }
        self.handed.extend_from_slice(lines);
        true
    }

    fn handed_out(&mut self, limit: usize) -> Vec<u8> {
        self.handed[..self.handed.len().min(limit)].to_vec()
    }
}

impl Reopen for MemoryStore {
    fn history(&mut self) -> Result<History, Error> {
        let Some(genesis) = self.genesis.clone() else {
            return Err(Error::new(crate::receipt::code::UNKNOWN_SESSION, "the store holds no session"));
        };
        Ok(History { genesis, epochs: self.epochs.clone(), transactions: self.log.clone(), damaged: None })
    }
}
