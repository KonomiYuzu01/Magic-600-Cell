//! The solver's own claims: one sentence with a page of its own (ADR-D02.44; package P9-H).
//!
//! A claim is the workspace record `claim/<id>` of a research session: the sentence, what it assumes, what was
//! tried, pictures by digest, the check, links and the origin. This module has the record's rules and four functions
//! over the command layer's records: [`make`] and [`edit`] answer the record to write, [`page`] and [`list`] read. They
//! write nothing themselves. The research host ([`crate::panel::host`]) calls them for the rows `research.claim.make`,
//! `research.claim.edit` and `research.claims`, and keeps the pictures' files.
//!
//! # The verdict
//!
//! A verdict is derived each time a page is read, never stored and never given: no member of the record has one, and a
//! record with one more member than its own is damaged. It comes from a [`CheckRun`], which only a job's own run or a
//! matching reproduction makes, under all of these: the claim names the run, the host has it under the digest the claim
//! names, the check's `claims` digest is that of the present sentence and assumptions, and the run was started for them.
//! A run that only a record of an earlier launch tells of is no evidence until it is reproduced (as `panel::host` has
//! it). The kind and the checker's claim, code and reason are the ones [`report_json`] publishes, the scope is
//! `c600_evidence`'s [`scope_phrase`] of what the run covered, and the order in which several checks count is the one
//! the window reads a run by. The words on the screen are ADR-D02.46's, which the window has; this module adds none.
//!
//! A run is bound to a claim's text by being started from the claim: the host keeps the claim and the digest of its text
//! at that moment with the run ([`Start`]), and no edit moves it to another text or another claim. A run that was started
//! elsewhere can be named among what was tried and is never the check. That the certificate says what the sentence says
//! is the statement of whoever started the run from the claim: the solver, or a script of theirs with a certificate that
//! may be its own. The host keeps with the start which of the two it was ([`By`]), and `started_by` says it beside every
//! verdict, whoever attached the run.
//!
//! Beside the verdict stands whether its checks read the run's start state (`start`), and the page says what the run was
//! about: its pinned input, each checker, each certificate and the start state the checker read. A claim that took a
//! value of a solve along is about the state of that moment: a run on another state decides nothing for it.
//!
//! # Nothing goes back into a solve
//!
//! A claim's payload is an object of texts, so the command layer reads no letters, no work sheet and no macro from it.
//! Its links lead to claims and obligations only, and no function here takes or answers a session, a preview or a word.
//!
//! # Drafts
//!
//! - `away: true` is a member the brief's record does not show: a claim is never deleted, it is put away by an edit and
//!   can be brought back by one. A claim that is there does not have the member.
//! - A text is counted in Unicode characters, is one line and is not blank. It is refused, never trimmed or cut. A
//!   picture's caption and the origin's value have the limit of a line. The whole record's limit counts the bytes of
//!   its canonical JSON text as the store keeps it.
//! - The disk's paths are kept out where a machine puts the text, which is the origin alone: a file's name is a bare
//!   name, and the value taken from the window has no absolute path, drive, share, home folder or file address. What
//!   the solver writes is mathematics and is taken as typed, a path that they type included.
//! - A number is one more than the highest in the store, whatever became of that claim's record. A claim whose making
//!   was undone keeps its number and is otherwise not there: a redo brings it back. No history has a claim today.
//! - A record's provenance block is not read here; who may write a claim's record is the command layer's rule.
//! - `origin_picture` on a page is this module's: the origin's picture is a file as the others are, and may be gone.

// Every row answers a refusal with the command layer's `Error`, whose size is not this module's to change.
#![allow(clippy::result_large_err)]

use std::collections::BTreeMap;

use c600_checkers::{CheckReport, Verdict};
use c600_command::{code, Caller, Error, RecordValue, WorkspaceRecord};
use c600_digest::sha256_hex;
use c600_evidence::scope_phrase;
use c600_session::persist::codec::{canonical, nat_text, parse, Json};

use crate::evidence::covered;
use crate::job::{CheckRun, Det30};
use crate::record::report_json;

/// A claim's record is named `claim/<id>`. `research.claim/` is not it: that names the shipped claim groups.
pub const RECORD: &str = "claim/";
pub const FORMAT: &str = "research-claim-1";

/// The most characters of the sentence, of a line, of a caption and of the origin's value.
pub const LINE: usize = 500;
/// The most lines in `assumes` and in `tried`.
pub const LINES: usize = 32;
pub const PICTURES: usize = 16;
pub const LINKS: usize = 64;
/// The most bytes of a claim's canonical JSON text.
pub const BYTES: usize = 256 * 1024;
/// The most characters of a file's name.
pub const FILE_NAME: usize = 255;

/// The line of a check that was made for another sentence or other assumptions.
pub const CHANGED: &str = "The sentence was changed after the check.";

/// The line of a check whose input is not the state that the claim's value was taken from.
const ELSEWHERE: &str = "The check was made on another state than the claim's own.";

/// How the reason ends when a record has something that this build does not know.
const NEWER: &str = "; a newer program may have written it";

const RUN: &str = "research.run/";
const OBLIGATION: &str = "research.obligation/";
/// The largest whole number FP.5's reader takes.
const LARGEST: i64 = (1 << 53) - 1;

/// What the solver writes in a claim, by [`make`] or [`edit`].
const TEXT: [&str; 6] = ["sentence", "assumes", "tried", "pictures", "check", "links"];

/// The command layer's workspace records ([`c600_command::CommandLayer::records`]).
pub type Records = BTreeMap<String, WorkspaceRecord>;

/// What the host has of a run.
pub enum HeldRun<'a> {
    /// The host ran it, or reproduced it, since it opened.
    Ran(&'a CheckRun),
    /// Only the session's record of an earlier launch tells of it.
    Recorded,
    /// The session has a record under its name, and no run could be read from it.
    Damaged,
}

/// Who started a run from a claim. The solver's own hand comes first: a check that it started is the solver's, however
/// often a script starts the same one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum By {
    Solver,
    Script,
}

impl By {
    pub fn of(caller: &Caller) -> By {
        match caller {
            Caller::Shell => By::Solver,
            Caller::Runtime { .. } => By::Script,
        }
    }

    fn json(self) -> Json {
        Json::text(match self {
            By::Solver => "solver",
            By::Script => "script",
        })
    }
}

/// The claim and the text that a run was started for, and who started it. The host makes it with [`start`] when the run
/// begins, keeps it with the run's record and never changes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Start {
    /// The claim's record, `claim/<id>`.
    pub record: String,
    /// The digest of its sentence and assumptions, as a check's `claims` and a page's have it.
    pub claims: String,
    pub by: By,
}

impl Start {
    pub fn json(&self) -> Json {
        Json::object([
            ("record", Json::text(&self.record)),
            ("claims", Json::text(&self.claims)),
            ("started_by", self.by.json()),
        ])
    }

    /// The start that a run's record tells of, or none when it is not one. One that does not say who started the run is
    /// none: nobody may take it for the solver's.
    pub fn read(value: &Json) -> Option<Start> {
        exact(value, &["record", "claims", "started_by"]).and_then(|()| part(value, "claims", digest)).ok()?;
        let record = value.get("record")?.as_text()?;
        number(record.strip_prefix(RECORD)?)?;
        let by = [By::Solver, By::Script].into_iter().find(|by| value.get("started_by") == Some(&by.json()))?;
        Some(Start { record: record.to_owned(), claims: value.get("claims")?.as_text()?.to_owned(), by })
    }
}

/// Whether a run was started for a text of a claim.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Started {
    /// For this very text, and by whom.
    Here(By),
    /// From this claim, and only while it had another text.
    Before,
    /// Never from this claim, as far as the host's records tell.
    Elsewhere,
}

impl Started {
    /// What all the `starts` of one run say of the text with the digest `claims` of the claim `record`.
    pub fn of<'a>(starts: impl Iterator<Item = &'a Start>, record: &str, claims: &str) -> Started {
        let mut said = Started::Elsewhere;
        for start in starts.filter(|start| start.record == record) {
            said = match said {
                Started::Here(by) if start.claims == claims => Started::Here(by.min(start.by)),
                _ if start.claims == claims => Started::Here(start.by),
                Started::Elsewhere => Started::Before,
                said => said,
            };
        }
        said
    }
}

/// What a claim's links and its page ask the research host.
pub trait Held {
    /// The run whose record has this SHA-256. The host takes the digest of a run's bytes when it takes the run, so no
    /// answer reads them again.
    fn run(&self, sha: &str) -> Option<HeldRun<'_>>;
    /// Whether the run with this SHA-256 was started for the text with the digest `claims` of the claim `record`.
    fn started(&self, sha: &str, record: &str, claims: &str) -> Started;
    /// Whether a claim group is there for a link to its obligation.
    fn obligation(&self, group: &str) -> bool;
    /// Whether the file of the picture with this SHA-256 is there with those bytes.
    fn picture(&self, digest: &str) -> bool;
}

// ---------------------------------------------------------------------------------------------- make and edit

/// The record of a new claim: its name and its payload, at revision 1. `claim` has the sentence and any other member
/// the solver writes; a member that is left out is empty. A new claim has no check: no run was made for it yet. `origin`
/// is null for a claim written by hand; it is written here and never again. A link leads to a claim of the store or to a
/// claim group that `held` has.
///
/// The number is counted from `records`, so they must be the ones the record is then written into.
pub fn make(records: &Records, held: &dyn Held, claim: &Json, origin: &Json) -> Result<(String, Json), Error> {
    let given = members(claim, &TEXT)?;
    let mut record = BTreeMap::from([
        ("format".to_owned(), Json::text(FORMAT)),
        ("check".to_owned(), unchecked()),
        ("origin".to_owned(), origin.clone()),
        ("revision".to_owned(), Json::Int(1)),
    ]);
    for name in ["assumes", "tried", "pictures", "links"] {
        record.insert(name.to_owned(), Json::List(Vec::new()));
    }
    record.extend(given.clone());
    let record = Json::Object(record);
    read(&record).map_err(form)?;
    if record.get("check") != Some(&unchecked()) {
        return Err(form("check: a new claim has none; a run is made for the sentence once it is written".into()));
    }
    linked(records, held, &record, &[])?;
    let last = records.keys().filter_map(|name| number(name.strip_prefix(RECORD)?)).max().unwrap_or(0);
    if last >= LARGEST {
        return Err(Error::new(code::HOST_EXHAUSTED, "no number is left for a new claim"));
    }
    Ok((format!("{RECORD}c{}", last + 1), record))
}

/// The record of claim `id` after an edit made at `revision`: every member that `edit` names is replaced and the others
/// stay. `away` puts the claim away (true) or brings it back (false). The origin, the format, the revision and a
/// verdict are not an edit's. An edit made at another revision than the present one is refused and names the present
/// one, so `records` must be the ones the record is then written into. The revision grows by one with each edit, and by
/// more after an undo: the revision of a text that was undone is given to no other text.
///
/// A run is attached to the text that it was started for, and that text is written already: an edit with a new check
/// changes neither the sentence nor an assumption, the check's `claims` is the digest of the two as they stand, and the
/// run was started from this claim while they stood. So no check waits for a text that is written afterwards, and none
/// comes from another text or another claim. The check that the claim has stays with it when the text changes, and speaks
/// again only when the text is the old one again.
pub fn edit(records: &Records, held: &dyn Held, id: &str, revision: u64, edit: &Json) -> Result<(String, Json), Error> {
    let name = format!("{RECORD}{id}");
    let present = stored(records, id)
        .ok_or_else(|| unknown(id))?
        .map_err(|reason| Error::new(code::PERSISTENCE_FORMAT, format!("{id} cannot be edited: {reason}")))?;
    let Some(Json::Int(at)) = present.get("revision").cloned() else {
        return Err(Error::new(code::PERSISTENCE_FORMAT, format!("{id} has no revision")));
    };
    if i64::try_from(revision) != Ok(at) {
        let detail = format!("{id} is at revision {at}; this edit was made at revision {revision}");
        return Err(Error::new(code::REVISION_CHANGED, detail));
    }
    let given = members(edit, &[&TEXT[..], &["away"]].concat())?;
    if given.is_empty() {
        return Err(form("the edit names no member".into()));
    }
    let Json::Object(mut record) = present.clone() else {
        return Err(Error::new(code::PERSISTENCE_FORMAT, format!("{id} is no record")));
    };
    record.extend(given.clone());
    if record.get("away") == Some(&Json::Bool(false)) {
        record.remove("away");
    }
    // The store counts every write of a record, an undo's too, and never goes back; so no two texts share a revision.
    let written = records.get(&name).and_then(|record| i64::try_from(record.version).ok()).unwrap_or(LARGEST);
    record.insert("revision".to_owned(), Json::Int(written.max(at).saturating_add(1)));
    let record = Json::Object(record);
    read(&record).map_err(form)?;
    if let Some(check) =
        record.get("check").filter(|check| Some(*check) != present.get("check") && **check != unchecked())
    {
        let now = claims(&record);
        if now != claims(&present) {
            return Err(form("check: a run is made for a sentence that is written; change the sentence first".into()));
        }
        if check.get("claims").and_then(Json::as_text) != Some(now.as_str()) {
            let reason = "check: its claims are not the digest of the claim's sentence and assumptions";
            return Err(form(reason.into()));
        }
        let run = check.get("run").and_then(Json::as_text).and_then(|run| run.strip_prefix(RUN)).unwrap_or_default();
        let reason = match held.started(run, &name, &now) {
            Started::Here(_) => None,
            Started::Before => Some(format!(
                "check: this run was started for another text of {id}; start it again for the present one"
            )),
            Started::Elsewhere => Some(format!(
                "check: this run was not started from {id}; a run that was started elsewhere can only be named among \
                 what was tried"
            )),
        };
        if let Some(reason) = reason {
            return Err(form(reason));
        }
    }
    linked(records, held, &record, &texts(&present, "links").unwrap_or_default())?;
    Ok((name, record))
}

/// What a run that `by` begins now is started for: the claim `id` and the text it has. A claim that is not there, or
/// whose record is damaged, starts none.
pub fn start(records: &Records, id: &str, by: By) -> Result<Start, Error> {
    let present = stored(records, id)
        .ok_or_else(|| unknown(id))?
        .map_err(|reason| Error::new(code::PERSISTENCE_FORMAT, format!("no run is started from {id}: {reason}")))?;
    Ok(Start { record: format!("{RECORD}{id}"), claims: claims(&present), by })
}

/// The members of what the solver sent, each one of `known`.
fn members<'a>(value: &'a Json, known: &[&str]) -> Result<&'a BTreeMap<String, Json>, Error> {
    match value {
        Json::Object(members) if members.keys().all(|name| known.contains(&name.as_str())) => Ok(members),
        Json::Object(_) => Err(form(format!("only these members can be written: {}", known.join(", ")))),
        _ => Err(form("a claim's text is an object".into())),
    }
}

/// Refuses a new link that leads nowhere: to a claim the store does not have, whose number would come to name another
/// claim, or to an obligation of no claim group. A link the claim already has (`present`) stays, whatever became of what
/// it led to; the page says so.
fn linked(records: &Records, held: &dyn Held, record: &Json, present: &[&str]) -> Result<(), Error> {
    for (index, link) in texts(record, "links").map_err(form)?.into_iter().enumerate() {
        if present.contains(&link) {
            continue;
        }
        match link.strip_prefix(OBLIGATION) {
            Some(group) if !held.obligation(group) => {
                return Err(form(format!("links: entry {} leads to no claim group that is there", index + 1)));
            }
            None if there(records, &format!("{RECORD}{link}")).is_none() => {
                return Err(form(format!("links: {link} is not there")));
            }
            _ => {}
        }
    }
    Ok(())
}

fn unchecked() -> Json {
    Json::object([("kind", Json::text("none"))])
}

/// A refusal of what was sent. A record says that a newer program may have written it; what is sent now nobody wrote.
fn form(reason: String) -> Error {
    Error::new(code::ARGUMENT_FORM, reason.strip_suffix(NEWER).unwrap_or(&reason))
}

fn unknown(id: &str) -> Error {
    let detail = if number(id).is_some() { format!("there is no claim {id}") } else { "there is no such claim".into() };
    Error::new(code::NAMED_OBJECT_INVALID, detail)
}

// ----------------------------------------------------------------------------------------------- page and list

/// A claim's page: `state` is `there`, `put_away` or `damaged`. `record` is the record itself, and `claims` the digest
/// of its present sentence and assumptions, which a check of them names. `verdict` has a kind, the scope of a check that
/// decided, the checker's own claim, code and reason, and lines that say why. `start` stands beside a pass or a fail:
/// `read` when the checks that gave it read the run's start state, `not read` when one of them did not and its
/// certificate speaks for itself only; it is null beside every other verdict. `checked` says what the run was about, and
/// is null unless there is a run made for this very sentence. `links` gives the state of what each link leads to and
/// `tried` that of each line's run: `there`, `put_away`, `damaged` or `missing`. `pictures` says of each of the record's
/// pictures whether its file is `there` or `missing`, and `origin_picture` the same of the one that the origin has; one
/// that was changed is missing.
///
/// A damaged claim's page has the reason and no record.
pub fn page(records: &Records, held: &dyn Held, id: &str) -> Result<Json, Error> {
    let record = match stored(records, id).ok_or_else(|| unknown(id))? {
        Ok(record) => record,
        Err(reason) => {
            let nothing = ["record", "claims", "checked", "links", "tried", "pictures", "origin_picture"];
            let mut page = BTreeMap::from(nothing.map(|name| (name.to_owned(), Json::Null)));
            page.extend(entry(id, Err(&reason), Answer::none(&[])));
            return Ok(Json::Object(page));
        }
    };
    let answer = answer(held, id, &record);
    let checked = answer.checked.clone();
    let state =
        |link: &str| Json::object([("link", Json::text(link)), ("state", Json::text(link_state(records, held, link)))]);
    let links = texts(&record, "links").unwrap_or_default().into_iter().map(state).collect();
    let run_state = |line: &Json| match line.get("run").and_then(Json::as_text).and_then(|run| run.strip_prefix(RUN)) {
        Some(sha) => Json::text(run_state(held, sha)),
        None => Json::Null,
    };
    let tried = items(&record, "tried").unwrap_or_default().iter().map(run_state).collect();
    let picture_state = |digest: &str| Json::text(if held.picture(digest) { "there" } else { "missing" });
    let shown = shown(&record).into_iter().map(picture_state).collect();
    let taken = taken_along(&record).map_or(Json::Null, picture_state);
    let mut page = entry(id, Ok(&record), answer);
    page.extend([
        ("claims".to_owned(), Json::text(&claims(&record))),
        ("checked".to_owned(), checked),
        ("links".to_owned(), Json::List(links)),
        ("tried".to_owned(), Json::List(tried)),
        ("pictures".to_owned(), Json::List(shown)),
        ("origin_picture".to_owned(), taken),
        ("record".to_owned(), record),
    ]);
    Ok(Json::Object(page))
}

/// Every claim of the store in the order of the numbers, those put away and those damaged among them: `id`, `state`,
/// `reason` (a damaged one's), `revision`, `sentence`, `verdict` and `start` as the page gives them. A record under this
/// name that has no claim's number is listed last, as damaged. A claim whose making was undone is not listed.
pub fn list(records: &Records, held: &dyn Held) -> Json {
    let mut ids: Vec<&str> = records.keys().filter_map(|name| name.strip_prefix(RECORD)).collect();
    ids.sort_by_key(|id| (number(id).unwrap_or(i64::MAX), *id));
    let rows = ids.into_iter().filter_map(|id| {
        Some(Json::Object(match stored(records, id)? {
            Ok(record) => entry(id, Ok(&record), answer(held, id, &record)),
            Err(reason) => entry(id, Err(&reason), Answer::none(&[])),
        }))
    });
    Json::List(rows.collect())
}

/// What a page and a row of the list share.
fn entry(id: &str, record: Result<&Json, &str>, answer: Answer) -> BTreeMap<String, Json> {
    let member = |name: &str| record.ok().and_then(|record| record.get(name)).cloned().unwrap_or(Json::Null);
    BTreeMap::from([
        ("id".to_owned(), Json::text(id)),
        ("state".to_owned(), Json::text(state(record.ok()))),
        ("reason".to_owned(), record.err().map_or(Json::Null, Json::text)),
        ("revision".to_owned(), member("revision")),
        ("sentence".to_owned(), member("sentence")),
        ("verdict".to_owned(), answer.verdict),
        ("start".to_owned(), answer.start),
        ("started_by".to_owned(), answer.by),
    ])
}

fn state(record: Option<&Json>) -> &'static str {
    match record {
        None => "damaged",
        Some(record) if record.get("away").is_some() => "put_away",
        Some(_) => "there",
    }
}

fn link_state(records: &Records, held: &dyn Held, link: &str) -> &'static str {
    match link.strip_prefix(OBLIGATION) {
        Some(group) if held.obligation(group) => "there",
        Some(_) => "missing",
        None => stored(records, link).map_or("missing", |claim| state(claim.as_ref().ok())),
    }
}

fn run_state(held: &dyn Held, sha: &str) -> &'static str {
    match held.run(sha) {
        Some(HeldRun::Damaged) => "damaged",
        Some(_) => "there",
        None => "missing",
    }
}

/// The digests of the pictures that a claim's record names, its origin's last.
pub fn pictures(record: &Json) -> Vec<&str> {
    shown(record).into_iter().chain(taken_along(record)).collect()
}

/// The digests of the record's own pictures, in their order.
fn shown(record: &Json) -> Vec<&str> {
    let pictures = items(record, "pictures").unwrap_or_default();
    pictures.iter().filter_map(|picture| picture.get("digest")?.as_text()).collect()
}

/// The digest of the state that the claim's value was taken from.
fn taken_at(record: &Json) -> Option<&str> {
    record.get("origin")?.get("state")?.as_text()
}

/// The digest of the picture that the origin took along.
fn taken_along(record: &Json) -> Option<&str> {
    record.get("origin")?.get("picture")?.as_text()
}

// ------------------------------------------------------------------------------------------------ the verdict

/// The digest of a claim's sentence and assumptions: the SHA-256 of the canonical JSON `{"assumes":[…],"sentence":"…"}`.
fn claims(record: &Json) -> String {
    let member = |name: &str| record.get(name).cloned().unwrap_or(Json::Null);
    sha256_hex(&canonical(&Json::object([("sentence", member("sentence")), ("assumes", member("assumes"))])))
}

fn not_checked(lines: Vec<String>) -> Json {
    decided(Json::object([("kind", Json::text("not_checked"))]), None, lines)
}

/// A verdict's kind and the checker's own members, with the scope and the lines beside them.
fn decided(kind: Json, scope: Option<&str>, lines: Vec<String>) -> Json {
    let mut out = match kind {
        Json::Object(members) => members,
        _ => BTreeMap::new(),
    };
    out.insert("scope".to_owned(), scope.map_or(Json::Null, Json::text));
    out.insert("lines".to_owned(), Json::List(lines.into_iter().map(Json::Text).collect()));
    Json::Object(out)
}

/// The verdict of a claim whose check was made on another state than its own: none, with what the check said there.
fn elsewhere(verdict: &Json) -> Json {
    let kind = verdict.get("kind").and_then(Json::as_text).unwrap_or_default();
    let more = texts(verdict, "lines").unwrap_or_default().into_iter().map(str::to_owned);
    not_checked([ELSEWHERE.to_owned(), format!("there: {kind}")].into_iter().chain(more).collect())
}

/// What a claim's check says: the verdict, whether the checks that gave it read the run's start state, who started the
/// run, and what the run was about. The last three are null when no run speaks for this very sentence.
struct Answer {
    verdict: Json,
    start: Json,
    by: Json,
    checked: Json,
}

impl Answer {
    /// No run speaks for the claim; the lines say why.
    fn none(lines: &[&str]) -> Answer {
        let lines = lines.iter().map(|line| (*line).to_owned()).collect();
        Answer { verdict: not_checked(lines), start: Json::Null, by: Json::Null, checked: Json::Null }
    }
}

fn answer(held: &dyn Held, id: &str, record: &Json) -> Answer {
    let check = |name: &str| record.get("check").and_then(|check| check.get(name)).and_then(Json::as_text);
    let Some(name) = check("run") else { return Answer::none(&[]) };
    let text = claims(record);
    if check("claims") != Some(text.as_str()) {
        return Answer::none(&[CHANGED]);
    }
    let sha = name.strip_prefix(RUN).unwrap_or_default();
    Answer::none(&[match held.run(sha) {
        Some(HeldRun::Ran(run)) => match held.started(sha, &format!("{RECORD}{id}"), &text) {
            Started::Here(by) => {
                let (mut verdict, mut start) = said(run);
                if taken_at(record).is_some_and(|state| state != run.input().digest) {
                    (verdict, start) = (elsewhere(&verdict), None);
                }
                let (start, checked) = (start.map_or(Json::Null, Json::text), about(name, run, by));
                return Answer { verdict, start, by: by.json(), checked };
            }
            Started::Before | Started::Elsewhere => "The run was not started for this sentence.",
        },
        Some(HeldRun::Recorded) => "The run is only a record of an earlier launch; it has to be reproduced first.",
        Some(HeldRun::Damaged) => "The run's record is there, but the run could not be read from it.",
        None => "The run is not there.",
    }])
}

/// What a run's checks said together, by the window's rule for a run: a stop is no verdict; then the first check that
/// failed; then a check without a report; then the first that does not apply; and only then, when every check has the
/// same answer and there is one, that answer. A check that read a start state other than the run's pinned input says
/// nothing about it, as [`CheckRun::result_at`] has it, and takes the whole verdict away.
///
/// Beside a verdict of checks that decided stands whether they read that input: `read`, or `not read` for a certificate
/// that speaks for itself only. A failure is the one check's that failed; any other answer is every check's.
fn said(run: &CheckRun) -> (Json, Option<&'static str>) {
    let open = |lines: Vec<String>| (not_checked(lines), None);
    match run.reading() {
        Det30::Complete => {}
        Det30::NotRun => return open(vec!["the check did not run".into()]),
        Det30::Open(code) => return open(vec![format!("open: {code}")]),
        Det30::CutOff { covered } => {
            let kind = Json::object([("kind", Json::text("cut_off")), ("covered", nat_text(covered))]);
            return (decided(kind, None, vec![format!("covered {covered}")]), None);
        }
    }
    let reports: Vec<_> = run.children().iter().filter_map(|child| child.report.as_ref()).collect();
    let bound = |report: &CheckReport| run.input().bound_by(report);
    if reports.iter().any(|report| bound(report) == Some(false)) {
        return open(vec!["A check read a start state other than the run's input.".into()]);
    }
    let silent = run.children().iter().find(|child| child.report.is_none());
    let first = |wanted: fn(&Verdict) -> bool| reports.iter().find(|report| wanted(&report.verdict));
    let deciding = match (first(|verdict| matches!(verdict, Verdict::Fail { .. })), silent) {
        (None, Some(child)) => {
            let code = child.code.map(|code| format!("code: {code}"));
            return open(["a check reached no report".to_owned()].into_iter().chain(code).collect());
        }
        (failed, _) => failed.or(first(|verdict| matches!(verdict, Verdict::NotApplicable { .. }))).or(reports.first()),
    };
    let Some(report) = deciding else {
        return open(vec!["the check reached no report".into()]);
    };
    let kind = report_json(report).get("verdict").cloned().unwrap_or(Json::Null);
    let read = match report.verdict {
        Verdict::NotApplicable { .. } => return (decided(kind, None, Vec::new()), None),
        Verdict::Fail { .. } => bound(report) == Some(true),
        Verdict::Pass => reports.iter().all(|report| bound(report) == Some(true)),
    };
    let verdict = decided(kind, Some(&scope_phrase(&covered(run).covers, &[])), Vec::new());
    (verdict, Some(if read { "read" } else { "not read" }))
}

/// What a run was about: who started it, its pinned input and, for each check, its checker, its certificate and the start
/// state the checker read itself.
fn about(name: &str, run: &CheckRun, by: By) -> Json {
    let input = run.input();
    let checks = run.children().iter().map(|child| {
        let read = child.report.as_ref().and_then(|report| input.bound_by(report)) == Some(true);
        Json::object([
            ("at", Json::text(&child.at)),
            ("checker", Json::text(child.checker.id)),
            ("certificate", Json::text(&child.certificate)),
            ("start", if read { Json::text(&input.digest) } else { Json::Null }),
        ])
    });
    Json::object([
        ("run", Json::text(name)),
        ("started_by", by.json()),
        ("input", Json::object([("level", Json::text(&input.level)), ("digest", Json::text(&input.digest))])),
        ("checks", Json::List(checks.collect())),
    ])
}

// ------------------------------------------------------------------------------------------------- the record

/// A claim's number: `c` and a whole number from 1, written in one way only.
fn number(id: &str) -> Option<i64> {
    let digits = id.strip_prefix('c')?;
    let number = digits.parse::<i64>().ok().filter(|number| (1..=LARGEST).contains(number))?;
    (number.to_string() == digits).then_some(number)
}

/// What the store has under a name. A record whose writing was undone stays there without a value: it is not there for
/// anyone who reads, and only its number is taken.
fn there<'a>(records: &'a Records, name: &str) -> Option<&'a RecordValue> {
    let value: &RecordValue = records.get(name)?.value.as_ref()?;
    Some(value)
}

/// The claim `id` as the store has it: `None` when it is not [`there`], and the reason when the record is damaged.
fn stored(records: &Records, id: &str) -> Option<Result<Json, String>> {
    let value = there(records, &format!("{RECORD}{id}"))?;
    if number(id).is_none() {
        return Some(Err("its name has no claim's number".into()));
    }
    Some(match parse(value.payload.canonical().as_bytes()) {
        Some(payload) => read(&payload).map(|()| payload),
        None => Err("the record is no JSON that a claim has".into()),
    })
}

/// Whether a value is a claim's record, whole and within every limit; the reason names the member and repeats nothing of
/// it.
fn read(record: &Json) -> Result<(), String> {
    let bytes = canonical(record).len() - 1;
    if bytes > BYTES {
        return Err(format!("the claim has {bytes} bytes, more than {BYTES}"));
    }
    let own = ["format", "origin", "revision"];
    let Json::Object(members) = record else { return Err("the record is no object".into()) };
    if let Some(format) = members.get("format").filter(|format| format.as_text() != Some(FORMAT)) {
        return Err(another("format", format));
    }
    let known = |name: &str| name == "away" || own.iter().chain(&TEXT).any(|own| *own == name);
    let unknown: Vec<&str> = members.keys().map(String::as_str).filter(|name| !known(name)).collect();
    if !unknown.is_empty() {
        return Err(newer(&unknown));
    }
    if let Some(name) = own.iter().chain(&TEXT).find(|name| !members.contains_key(**name)) {
        return Err(format!("{name}: it is missing"));
    }
    let of = |name: &'static str, result: Result<(), String>| result.map_err(|reason| format!("{name}: {reason}"));
    of("sentence", line(&members["sentence"]))?;
    of("assumes", each(&members["assumes"], LINES, line))?;
    of("tried", each(&members["tried"], LINES, tried))?;
    of("pictures", each(&members["pictures"], PICTURES, picture))?;
    of("check", check(&members["check"]))?;
    of("links", each(&members["links"], LINKS, link))?;
    of("origin", origin(&members["origin"]))?;
    of(
        "revision",
        if members["revision"] == Json::Int(0) { Err("it is 0".into()) } else { whole(&members["revision"]) },
    )?;
    match members.get("away") {
        None | Some(Json::Bool(true)) => Ok(()),
        Some(_) => Err("away: it is no yes or no".into()),
    }
}

/// Whether a name may stand in a reason: a plain word, which can hold neither a path nor a line of somebody's text.
fn word(name: &str) -> bool {
    (1..=64).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

/// Why a record with members of these names, at its top or inside one of its members, is damaged: this build does not
/// know them. It names the first few, so that the solver sees that a newer program may have written the record. A name
/// that is no plain word is not repeated.
fn newer(unknown: &[&str]) -> String {
    const NAMED: usize = 4;
    let named: Vec<&str> = unknown.iter().copied().filter(|name| word(name)).take(NAMED).collect();
    let names = match unknown.len() - named.len() {
        _ if named.is_empty() => "a member without a plain name".to_owned(),
        0 => named.join(", "),
        more => format!("{} and {more} more", named.join(", ")),
    };
    let them = if unknown.len() == 1 || named.is_empty() { "it" } else { "them" };
    format!("{names}: no claim of this program has {them}{NEWER}")
}

/// Why a record is damaged whose member `name`, a word that says what the rest is, has a word that this build does not
/// know: a newer format, a newer kind of check, another place that a claim can come from.
fn another(name: &str, value: &Json) -> String {
    match value.as_text().filter(|text| word(text)) {
        Some(text) => format!("{name} {text}: no claim of this program has it{NEWER}"),
        None => format!("{name}: no claim of this program has this one{NEWER}"),
    }
}

fn items<'a>(record: &'a Json, name: &str) -> Result<&'a [Json], String> {
    match record.get(name) {
        Some(Json::List(items)) => Ok(items),
        _ => Err(format!("{name}: it is no list")),
    }
}

fn texts<'a>(record: &'a Json, name: &str) -> Result<Vec<&'a str>, String> {
    let texts = items(record, name)?.iter().map(Json::as_text).collect::<Option<Vec<_>>>();
    texts.ok_or_else(|| format!("{name}: an entry is no text"))
}

fn each(value: &Json, most: usize, one: fn(&Json) -> Result<(), String>) -> Result<(), String> {
    let Json::List(items) = value else { return Err("it is no list".into()) };
    if items.len() > most {
        return Err(format!("it has {} entries, more than {most}", items.len()));
    }
    items
        .iter()
        .enumerate()
        .try_for_each(|(index, item)| one(item).map_err(|reason| format!("entry {}: {reason}", index + 1)))
}

/// An object with exactly these members. One with more of them is a newer program's; one without some is broken.
fn exact(value: &Json, names: &[&str]) -> Result<(), String> {
    let broken = || format!("it is no object with exactly {}", names.join(", "));
    let Json::Object(members) = value else { return Err(broken()) };
    let unknown: Vec<&str> = members.keys().map(String::as_str).filter(|name| !names.contains(name)).collect();
    match unknown.is_empty() {
        false => Err(newer(&unknown)),
        true if members.len() < names.len() => Err(broken()),
        true => Ok(()),
    }
}

/// A line the solver wrote: 1 to [`LINE`] characters on one line, not blank. It is mathematics and is not searched for a
/// path: `f:\mathbb{R}` and `(a+b)/2/3` look like one.
fn line(value: &Json) -> Result<(), String> {
    plain(value, LINE)
}

/// A value the window took: a line with no path of a disk.
fn taken(value: &Json) -> Result<(), String> {
    line(value)?;
    match value.as_text() {
        Some(text) if disk_path(text) => Err("it has a path of a disk".into()),
        _ => Ok(()),
    }
}

fn plain(value: &Json, most: usize) -> Result<(), String> {
    let text = value.as_text().ok_or("it is no text")?;
    let count = text.chars().count();
    if count > most {
        return Err(format!("it has {count} characters, more than {most}"));
    }
    if text.chars().any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}')) {
        return Err("it has a line break or another control character".into());
    }
    if text.chars().all(|c| c.is_whitespace() || invisible(c)) {
        return Err("it is blank".into());
    }
    Ok(())
}

/// A character that shows nothing and is no white space in Unicode's sense: alone it makes a blank text.
fn invisible(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{180e}')
        || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{2800}')
        || matches!(c, '\u{3164}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{ffa0}' | '\u{e0000}'..='\u{e0fff}')
}

/// Whether a text has a path of a disk: a drive (`C:\`, `C:/`), a share (`\\name\`), a file address, a home folder
/// (`~/`), or a slash that begins a word and a name with a second slash after it (`/home/`).
fn disk_path(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let slash = |at: usize| matches!(chars.get(at), Some('/' | '\\'));
    let named = |from: usize| {
        let name = chars[from.min(chars.len())..].iter();
        let length = name.take_while(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '-' | '$' | '+' | '@')).count();
        (length > 0).then_some(from + length)
    };
    let begins = |at: usize| at == 0 || !(chars[at - 1].is_alphanumeric() || matches!(chars[at - 1], '/' | '\\' | '.'));
    let begun = |at: usize, word: &str| {
        begins(at)
            && word.chars().enumerate().all(|(i, c)| chars.get(at + i).is_some_and(|d| d.eq_ignore_ascii_case(&c)))
    };
    (0..chars.len()).any(|at| match chars[at] {
        '\\' => begins(at) && chars.get(at + 1) == Some(&'\\') && named(at + 2).is_some_and(slash),
        '/' => begins(at) && named(at + 1).is_some_and(slash),
        '~' => begins(at) && slash(at + 1) && named(at + 2).is_some(),
        c if c.is_ascii_alphabetic() => {
            begins(at) && chars.get(at + 1) == Some(&':') && slash(at + 2) || begun(at, "file:/")
        }
        _ => false,
    })
}

fn digest(value: &Json) -> Result<(), String> {
    match value.as_text() {
        Some(text) if c600_archive::is_sha256(text) => Ok(()),
        _ => Err("it is no SHA-256 in lower case".into()),
    }
}

/// A whole number from 0.
fn whole(value: &Json) -> Result<(), String> {
    match value {
        Json::Int(number) if (0..=LARGEST).contains(number) => Ok(()),
        _ => Err("it is no whole number from 0".into()),
    }
}

/// A run by its record's name.
fn run(value: &Json) -> Result<(), String> {
    match value.as_text().and_then(|text| text.strip_prefix(RUN)) {
        Some(sha) if c600_archive::is_sha256(sha) => Ok(()),
        _ => Err(format!("it is no run's name, {RUN} and its digest")),
    }
}

/// The rule of one member of an object, with the member's name before the reason.
fn part(value: &Json, name: &str, rule: impl Fn(&Json) -> Result<(), String>) -> Result<(), String> {
    rule(value.get(name).unwrap_or(&Json::Null)).map_err(|reason| format!("{name}: {reason}"))
}

/// A rule under which null stands for nothing.
fn or_null(rule: fn(&Json) -> Result<(), String>) -> impl Fn(&Json) -> Result<(), String> {
    move |value| if value == &Json::Null { Ok(()) } else { rule(value) }
}

/// What was tried: a line, and its run or null.
fn tried(value: &Json) -> Result<(), String> {
    exact(value, &["text", "run"])?;
    part(value, "text", line)?;
    part(value, "run", or_null(run))
}

fn picture(value: &Json) -> Result<(), String> {
    exact(value, &["digest", "caption"])?;
    part(value, "digest", digest)?;
    part(value, "caption", line)
}

fn check(value: &Json) -> Result<(), String> {
    let kind = value.get("kind").ok_or("it is none, or a run with its claims")?;
    match kind.as_text() {
        Some("none") => exact(value, &["kind"]),
        Some("run") => {
            exact(value, &["kind", "run", "claims"])?;
            part(value, "run", run)?;
            part(value, "claims", digest)
        }
        _ => Err(another("kind", kind)),
    }
}

/// A link: another claim by its number, or a claim group's obligation. The group's name is a plain line here; whether
/// there is such a group is [`linked`]'s question to the host.
fn link(value: &Json) -> Result<(), String> {
    match value.as_text() {
        Some(text) if number(text).is_some() => Ok(()),
        Some(text) => match text.strip_prefix(OBLIGATION) {
            Some(group) => line(&Json::text(group)),
            None => Err(format!("it is neither a claim's number nor {OBLIGATION} and a claim group")),
        },
        None => Err("it is no text".into()),
    }
}

/// Where a claim came from: null by hand, a file by its bare name, or a value of the solve with its moment. A machine
/// fills it, so it is the one place where a path of the disk could come in unseen.
fn origin(value: &Json) -> Result<(), String> {
    if value == &Json::Null {
        return Ok(());
    }
    let from = value.get("from").ok_or("it is neither null nor from a solve or a file")?;
    match from.as_text() {
        Some("file") => {
            exact(value, &["from", "name", "digest"])?;
            part(value, "name", file_name)?;
            part(value, "digest", digest)
        }
        Some("solve") => {
            exact(value, &["from", "value", "state", "turns", "step", "jumble", "picture", "taken"])?;
            part(value, "value", taken)?;
            part(value, "state", digest)?;
            for name in ["turns", "step", "taken"] {
                part(value, name, whole)?;
            }
            part(value, "jumble", |jumble| match jumble {
                Json::Bool(_) => Ok(()),
                _ => Err("it is no yes or no".into()),
            })?;
            part(value, "picture", or_null(digest))
        }
        _ => Err(another("from", from)),
    }
}

fn file_name(value: &Json) -> Result<(), String> {
    plain(value, FILE_NAME)?;
    match value.as_text() {
        Some("." | "..") => Err("it is no file's name".into()),
        Some(name) if name.contains(['/', '\\', ':']) => Err("it is a path; give the file's name only".into()),
        _ => Ok(()),
    }
}
