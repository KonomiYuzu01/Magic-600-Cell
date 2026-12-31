//! Labels and the `AssistanceSummary` of a solve record (BND.35; OV-5's labels; LP6 B3).
//!
//! The host computes both from data it holds. No program reaches this module: the layer has no row that writes a
//! summary or a label, and the functions here take only the host's inputs.
//!
//! - [`summary`] is `AssistanceSummary` (BND.35, chapter 07's BM4). Its fields:
//!   - `session`: the session's name and epoch;
//!   - `journal`: the digest of the journal range, which lists each row's event and the SHA-256 of its block;
//!   - `runs`: the digest of the sorted, distinct SHA-256 digests of the run records it read;
//!   - `policy`: the policy identity;
//!   - `commits`: the range's rows counted by author class, producer kind, profile and declassifier use;
//!   - `tools`: the runs counted by author class, boundary class and profile.
//!
//!   The same journal range, run records and policy give the same bytes, whatever the order of the run records. A
//!   view tool leaves no journal row, so a later view-only run changes `runs` and can change `tools` while `journal`
//!   and `commits` stand still. A word the solver typed or retyped appears as `own` and `manual` (BND.13). An imported
//!   0.4 macro appears with producer `import`, its own kind, never as `manual` (BND.23). A picked word counts the
//!   `solver_pick` declassifier, and its `classes` join the classes of its parts, so a pick from an imported tool's
//!   list shows `imported` there (OV-5). Under policy table version 1 ([`summary_under`]) a commit whose word or a
//!   part is an admitted class's program output counts the `admitted_class` declassifier (BND.53; LP6-10).
//! - [`label`] is the label of a shown preview (OV-5; ADR-D01.8): the program that produced the word, if any, its
//!   author class, and the classes of its parts. [`refused`] is what a refused word shows: the refusal's code and
//!   its reason, the refusal's detail.
//!
//! Reading a block: these functions read the stored JSON's fields and do not check FP.17 themselves; the host's
//! provenance reader checked each block at its write (PS1.16). A block that does not parse, or a field that is
//! missing or not one of FP.17's names, reads `unknown` (BND.21), never `own`. A part that the kept blocks do not
//! hold, or holds under a digest its text does not have, reads `unknown` too (BND.85). A commit row whose block is
//! missing reads `unknown`; only a row that is no word commit counts as `none`.
//!
//! The run records are counted once each, by the SHA-256 of their bytes. A record given twice with different blocks
//! or boundary classes is counted as `unknown`, whatever the order.
//!
//! The summary's bytes are canonical JSON (sorted keys, no spaces, ASCII escapes) with one terminal line feed. Its
//! wire form is a draft until the solve record's format freezes with K2.

use std::collections::{BTreeMap, BTreeSet};

use c600_digest::sha256_hex;
use c600_kernel::json::{self, object, Value};

use crate::store::Transaction;

/// FP.17's author classes (BND.18).
const AUTHORS: [&str; 5] = ["built_in", "own", "forked_built_in", "imported", "unknown"];
/// FP.17's profiles.
const PROFILES: [&str; 4] = ["none", "solving", "research", "tool_authoring"];
/// FP.17's producer kinds.
const PRODUCERS: [&str; 3] = ["manual", "import", "program"];
/// The declassifier a pick uses (BND.53).
pub const SOLVER_PICK: &str = "solver_pick";
/// The admitted-class declassifier (BND.53; OV-5): a program word of a class the policy admits reached the preview.
pub const ADMITTED_CLASS: &str = "admitted_class";
/// How deep [`label`] and [`summary`] follow parts before reading the rest `unknown`.
const MAX_DEPTH: usize = 64;

/// One row of the journal range: its event, whether it commits a word, and that word's provenance block's bytes. A
/// row that commits no word (an undo, a live twist with its own token) has no block and counts under author,
/// producer and profile `none`. A word commit without its block reads `unknown` (BND.21).
#[derive(Clone, Copy, Debug)]
pub struct JournalRow<'a> {
    pub event: &'a str,
    pub commit: bool,
    pub block: Option<&'a [u8]>,
}

/// The journal range of [`summary_under`] from a session's stored transactions, in order: a row for each action, with the
/// block that its word's commit keeps ([`Transaction::block`]). A reopened session reads the same transactions, so it
/// gives the same rows; its part blocks are [`crate::CommandLayer::blocks`]. The summary's epoch is then the stored one,
/// [`crate::Genesis::epoch`], as every open of a session draws another for its layer (L10).
pub fn journal_rows(transactions: &[Transaction]) -> Vec<JournalRow<'_>> {
    let mut rows = Vec::with_capacity(transactions.len());
    for action in transactions {
        let block = action.block.as_ref().map(String::as_bytes);
        rows.push(JournalRow { event: &action.event, commit: action.commits_word(), block });
    }
    rows
}

/// One run record the host read: the record's bytes, its program's provenance block, and the built-in tool's
/// boundary class (BND.37) from its module manifest, `None` for a solver's tool.
#[derive(Clone, Copy, Debug)]
pub struct RunInput<'a> {
    pub record: &'a [u8],
    pub block: &'a [u8],
    pub boundary: Option<&'a str>,
}

/// What a label or a summary reads from one block.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Facts {
    author: String,
    producer: String,
    profile: String,
    declassifiers: BTreeSet<String>,
}

fn named(value: Option<&Value>, names: &[&str]) -> String {
    match value {
        Some(Value::String(name)) if names.contains(&name.as_str()) => name.clone(),
        _ => "unknown".into(),
    }
}

fn facts(block: &Value) -> Facts {
    let mut declassifiers = BTreeSet::new();
    match block.get("declassified") {
        Some(Value::Array(uses)) => {
            for used in uses {
                let id = used.get("id").or_else(|| used.get("entry"));
                declassifiers.insert(match id {
                    Some(Value::String(id)) => id.clone(),
                    _ => "unknown".into(),
                });
            }
        }
        _ => {
            declassifiers.insert("unknown".into());
        }
    }
    if block.get("pick").is_some_and(|pick| *pick != Value::Null) {
        declassifiers.insert(SOLVER_PICK.into());
    }
    Facts {
        author: named(block.get("author"), &AUTHORS),
        producer: named(block.get("producer").and_then(|p| p.get("kind")), &PRODUCERS),
        profile: named(block.get("profile"), &PROFILES),
        declassifiers,
    }
}

fn unknown() -> Facts {
    let mut declassifiers = BTreeSet::new();
    declassifiers.insert("unknown".into());
    Facts { author: "unknown".into(), producer: "unknown".into(), profile: "unknown".into(), declassifiers }
}

fn read(bytes: &[u8]) -> Option<Value> {
    json::parse(bytes).ok().filter(|value| matches!(value, Value::Object(_)))
}

/// The SHA-256 hex digests of a block's parts, in order. A part that is not a `DigestRef(content)` gives `None`, so
/// the walk reads it `unknown`.
fn parts(block: &Value) -> Vec<Option<String>> {
    match block.get("parts") {
        Some(Value::Array(parts)) => parts
            .iter()
            .map(|part| match part.get("sha256") {
                Some(Value::String(sha)) if sha.len() == 64 => Some(sha.clone()),
                _ => None,
            })
            .collect(),
        Some(_) | None => vec![None],
    }
}

/// The digests that the text `block` lists as its parts; a block that does not read lists none.
pub(crate) fn listed(block: &str) -> Vec<String> {
    read(block.as_bytes()).map(|block| parts(&block)).unwrap_or_default().into_iter().flatten().collect()
}

/// The facts of `block` and of its parts, recursively, through `kept` (SHA-256 hex to block text); `None` for a part
/// that `kept` does not hold or that does not read, and for the parts beyond the depth bound (BND.21, BND.85). The
/// walk ends on a cycle.
fn reached(block: &Value, kept: &BTreeMap<String, String>) -> Vec<Option<Facts>> {
    let mut found = vec![Some(facts(block))];
    let mut seen = BTreeSet::new();
    let mut pending: Vec<(Option<String>, usize)> = parts(block).into_iter().map(|p| (p, 1)).collect();
    while let Some((part, depth)) = pending.pop() {
        let Some(sha) = part else {
            found.push(None);
            continue;
        };
        if !seen.insert(sha.clone()) {
            continue;
        }
        let held = kept.get(&sha).filter(|text| sha256_hex(text.as_bytes()) == sha);
        let Some(part) = held.and_then(|text| read(text.as_bytes())) else {
            found.push(None);
            continue;
        };
        found.push(Some(facts(&part)));
        if depth >= MAX_DEPTH {
            found.push(None);
            continue;
        }
        pending.extend(parts(&part).into_iter().map(|p| (p, depth + 1)));
    }
    found
}

/// The author classes of `block` and of its parts, recursively, through `kept`. A part that `kept` does not hold, or
/// that does not read, adds `unknown` (BND.21, BND.85).
fn classes(block: &Value, kept: &BTreeMap<String, String>) -> BTreeSet<String> {
    reached(block, kept).into_iter().map(|f| f.map_or_else(|| "unknown".into(), |f| f.author)).collect()
}

/// Whether the word is one imported record or includes imported material.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Import {
    Whole,
    Parts,
}

impl Import {
    /// Only a single unchanged record can be a whole import. Missing or unreadable evidence
    /// cannot establish that the word is free of imported parts.
    pub fn of(blocks: &[&str], unchanged: bool, kept: &BTreeMap<String, String>) -> Option<Self> {
        for block in blocks {
            let Some(value) = read(block.as_bytes()) else { return Some(Self::Parts) };
            for (i, fact) in reached(&value, kept).into_iter().enumerate() {
                let Some(fact) = fact.filter(|f| f.producer != "unknown") else { return Some(Self::Parts) };
                if fact.producer == "import" {
                    return Some(if unchanged && blocks.len() == 1 && i == 0 { Self::Whole } else { Self::Parts });
                }
            }
        }
        None
    }

    /// An absent mark leaves the old JSON byte for byte unchanged.
    pub fn mark(mut value: Value, import: Option<Self>) -> Value {
        if let (Value::Object(fields), Some(import)) = (&mut value, import) {
            let name = match import {
                Self::Whole => "whole",
                Self::Parts => "parts",
            };
            fields.insert("import".into(), Value::String(name.into()));
        }
        value
    }
}

/// Whether a word with `block` reached its preview through the admitted-class declassifier under a policy that admits
/// `admitted` (BND.53; OV-5): the block or a part is a program's output whose author class the policy admits. A
/// built-in tool's output passes BND.84 by itself and uses no declassifier.
fn admitted_use(block: &Value, kept: &BTreeMap<String, String>, admitted: &BTreeSet<String>) -> bool {
    reached(block, kept)
        .into_iter()
        .flatten()
        .any(|f| f.producer == "program" && f.author != "built_in" && admitted.contains(&f.author))
}

fn texts(items: impl IntoIterator<Item = String>) -> Value {
    Value::Array(items.into_iter().map(Value::String).collect())
}

/// The label of a shown preview (OV-5's labels; ADR-D01.8): `program` names the producing module's source digest and
/// entry when a program produced the word, `author` is the block's author class, `producer` its producer kind, and
/// `classes` the sorted author classes of the block and its parts through `kept`. `read_state` is there, and true, only
/// when a program produced the word and its block records that the program read the state (owner, 31 December 2026).
/// Canonical JSON text.
pub fn label(block: &[u8], kept: &BTreeMap<String, String>) -> String {
    let Some(value) = read(block) else {
        let unknown = texts(["unknown".to_string()]);
        let text = object([
            ("author", Value::String("unknown".into())),
            ("classes", unknown),
            ("producer", Value::String("unknown".into())),
            ("program", Value::Null),
        ]);
        return text.canonical();
    };
    let found = facts(&value);
    let program = match (found.producer.as_str(), value.get("producer")) {
        ("program", Some(producer)) => {
            let known = |value: Option<&Value>| match value {
                Some(Value::String(text)) => Value::String(text.clone()),
                _ => Value::String("unknown".into()),
            };
            let module = known(producer.get("module").and_then(|m| m.get("sha256")));
            let entry = known(producer.get("entry"));
            object([("entry", entry), ("module", module)])
        }
        _ => Value::Null,
    };
    let read_state = match value.get("depends").and_then(|depends| depends.get("read_state")) {
        Some(Value::String(told)) => program != Value::Null && told == "yes",
        _ => false,
    };
    let mut text = object([
        ("author", Value::String(found.author)),
        ("classes", texts(classes(&value, kept))),
        ("producer", Value::String(found.producer)),
        ("program", program),
    ]);
    if let (true, Value::Object(fields)) = (read_state, &mut text) {
        fields.insert("read_state".to_owned(), Value::Bool(true));
    }
    text.canonical()
}

/// What a refused word shows (OV-5; ADR-D01.8): the refusal's code and its reason, canonical JSON text. A refusal
/// with no detail shows the reason `unknown`, so no refusal is shown without one.
pub fn refused(code: &str, detail: &str) -> String {
    let reason = if detail.trim().is_empty() { "unknown" } else { detail };
    object([("code", Value::String(code.into())), ("reason", Value::String(reason.into()))]).canonical()
}

/// `AssistanceSummary` (BND.35) of the journal range `rows` of session `session` in epoch `epoch`, the run records
/// `runs` and the policy identity `policy`, with the part blocks the session keeps (`kept`, SHA-256 hex to block
/// text). Canonical JSON bytes with one terminal line feed. The policy admits no class (the interim reading,
/// BND.54); [`summary_under`] takes policy table version 1's admitted classes.
pub fn summary(
    session: &str,
    epoch: u64,
    rows: &[JournalRow<'_>],
    runs: &[RunInput<'_>],
    policy: &str,
    kept: &BTreeMap<String, String>,
) -> Vec<u8> {
    summary_under(session, epoch, rows, runs, policy, &BTreeSet::new(), kept)
}

/// [`summary`] under a policy whose admitted author classes are `admitted` (OV-5's `admitted`; LP6-10). A word commit
/// whose block or a part is a program's output of an admitted class, other than `built_in`, counts the
/// [`ADMITTED_CLASS`] declassifier, so the row names the class (`classes`), the summary the policy (`policy`) and the
/// count the use, all recomputed from the journal's blocks. FP.17's block does not record the use itself yet: its
/// `declassified` entry needs a `record` Ref that no frozen record kind serves for a class and a policy identity.
pub fn summary_under(
    session: &str,
    epoch: u64,
    rows: &[JournalRow<'_>],
    runs: &[RunInput<'_>],
    policy: &str,
    admitted: &BTreeSet<String>,
    kept: &BTreeMap<String, String>,
) -> Vec<u8> {
    let range: Vec<Value> = rows
        .iter()
        .map(|row| {
            let block = row.block.map_or(Value::Null, |b| Value::String(sha256_hex(b)));
            Value::Array(vec![Value::String(row.event.into()), block])
        })
        .collect();
    let journal = sha256_hex(Value::Array(range).canonical().as_bytes());

    let mut commits: BTreeMap<(Facts, BTreeSet<String>), i64> = BTreeMap::new();
    for row in rows {
        let key = match row.block {
            None if row.commit => (unknown(), BTreeSet::from(["unknown".to_string()])),
            None => {
                let none = Facts {
                    author: "none".into(),
                    producer: "none".into(),
                    profile: "none".into(),
                    declassifiers: BTreeSet::new(),
                };
                (none, BTreeSet::new())
            }
            Some(bytes) => match read(bytes) {
                Some(block) => {
                    let mut found = facts(&block);
                    if admitted_use(&block, kept, admitted) {
                        found.declassifiers.insert(ADMITTED_CLASS.into());
                    }
                    (found, classes(&block, kept))
                }
                None => (unknown(), BTreeSet::from(["unknown".to_string()])),
            },
        };
        *commits.entry(key).or_default() += 1;
    }
    let commits = commits.into_iter().map(|((facts, classes), count)| {
        object([
            ("author", Value::String(facts.author)),
            ("classes", texts(classes)),
            ("count", Value::Int(count)),
            ("declassifiers", texts(facts.declassifiers)),
            ("producer", Value::String(facts.producer)),
            ("profile", Value::String(facts.profile)),
        ])
    });

    let records: BTreeSet<String> = runs.iter().map(|run| sha256_hex(run.record)).collect();
    let runs_digest = sha256_hex(texts(records.iter().cloned()).canonical().as_bytes());
    let mut by_record: BTreeMap<String, (String, String, String)> = BTreeMap::new();
    for run in runs {
        let found = read(run.block).map_or_else(unknown, |block| facts(&block));
        let key = (found.author, run.boundary.unwrap_or("none").to_string(), found.profile);
        let conflict = ("unknown".to_string(), "unknown".to_string(), "unknown".to_string());
        by_record
            .entry(sha256_hex(run.record))
            .and_modify(|seen| {
                if *seen != key {
                    *seen = conflict.clone();
                }
            })
            .or_insert(key);
    }
    let mut tools: BTreeMap<(String, String, String), i64> = BTreeMap::new();
    for key in by_record.into_values() {
        *tools.entry(key).or_default() += 1;
    }
    let tools = tools.into_iter().map(|((author, boundary, profile), count)| {
        object([
            ("author", Value::String(author)),
            ("boundary", Value::String(boundary)),
            ("count", Value::Int(count)),
            ("profile", Value::String(profile)),
        ])
    });

    let text = object([
        ("commits", Value::Array(commits.collect())),
        ("journal", Value::String(journal)),
        ("policy", Value::String(policy.into())),
        ("runs", Value::String(runs_digest)),
        (
            "session",
            object([
                ("epoch", Value::Int(i64::try_from(epoch).unwrap_or(i64::MAX))),
                ("id", Value::String(session.into())),
            ]),
        ),
        ("tools", Value::Array(tools.collect())),
    ])
    .canonical();
    let mut bytes = text.into_bytes();
    bytes.push(b'\n');
    bytes
}
