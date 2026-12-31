//! The solver's own claims: one sentence with a page of its own (ADR-D02.44; package P9-H, first part).
//!
//! A claim is the workspace record `research.claim/<id>` of a research session: the sentence, what it assumes, what was
//! tried, pictures by digest, the check, links and the origin. This module has the record's rules and two functions over
//! the command layer's records: [`make`] and [`edit`] answer the record to write. They write nothing themselves, and no
//! row or host calls them yet (the second part of the package). No member of the record is a verdict, and a record with
//! one more member than its own is damaged.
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
//! - The disk's paths: a file's name is a bare name, and a text with an absolute path, a drive, a share, a home folder
//!   or a file address is refused. A path in another form that the solver types is not recognised, and a formula that
//!   looks like a drive (`f:\...`) needs a blank after its colon.
//! - A number is one more than the highest in the store, whatever became of that claim's record.
//! - A record's provenance block is not read here; who may write a claim's record is the command layer's rule.

// Every row answers a refusal with the command layer's `Error`, whose size is not this module's to change.
#![allow(clippy::result_large_err)]

use std::collections::BTreeMap;

use c600_command::{code, Error, WorkspaceRecord};
use c600_digest::sha256_hex;
use c600_session::persist::codec::{canonical, parse, Json};

/// A claim's record is named `research.claim/<id>`.
pub const RECORD: &str = "research.claim/";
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

const RUN: &str = "research.run/";
const OBLIGATION: &str = "research.obligation/";
/// The largest whole number FP.5's reader takes.
const LARGEST: i64 = (1 << 53) - 1;

/// What the solver writes in a claim, by [`make`] or [`edit`].
const TEXT: [&str; 6] = ["sentence", "assumes", "tried", "pictures", "check", "links"];

/// The command layer's workspace records ([`c600_command::CommandLayer::records`]).
pub type Records = BTreeMap<String, WorkspaceRecord>;

// ---------------------------------------------------------------------------------------------- make and edit

/// The record of a new claim: its name and its payload, at revision 1. `claim` has the sentence and any other member
/// the solver writes; a member that is left out is empty. A new claim has no check: no run was made for it yet. `origin`
/// is null for a claim written by hand; it is written here and never again.
///
/// The number is counted from `records`, so they must be the ones the record is then written into.
pub fn make(records: &Records, claim: &Json, origin: &Json) -> Result<(String, Json), Error> {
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
    linked(records, &record, &[])?;
    let last = records.keys().filter_map(|name| number(name.strip_prefix(RECORD)?)).max().unwrap_or(0);
    if last >= LARGEST {
        return Err(Error::new(code::HOST_EXHAUSTED, "no number is left for a new claim"));
    }
    Ok((format!("{RECORD}c{}", last + 1), record))
}

/// The record of claim `id` after an edit made at `revision`: every member that `edit` names is replaced and the others
/// stay. `away` puts the claim away (true) or brings it back (false). The origin, the format, the revision and a
/// verdict are not an edit's. A run is attached to a sentence that is written already, so an edit does not change the
/// sentence or an assumption and bring a new check at once. An edit made at another revision than the present one is refused and names the present
/// one, so `records` must be the ones the record is then written into.
pub fn edit(records: &Records, id: &str, revision: u64, edit: &Json) -> Result<(String, Json), Error> {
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
    record.insert("revision".to_owned(), Json::Int(at + 1));
    let record = Json::Object(record);
    read(&record).map_err(form)?;
    let check = record.get("check");
    if check != present.get("check") && check != Some(&unchecked()) && claims(&record) != claims(&present) {
        return Err(form("check: a run is made for a sentence that is written; change the sentence first".into()));
    }
    linked(records, &record, &texts(&present, "links").unwrap_or_default())?;
    Ok((name, record))
}

/// The members of what the solver sent, each one of `known`.
fn members<'a>(value: &'a Json, known: &[&str]) -> Result<&'a BTreeMap<String, Json>, Error> {
    match value {
        Json::Object(members) if members.keys().all(|name| known.contains(&name.as_str())) => Ok(members),
        Json::Object(_) => Err(form(format!("only these members can be written: {}", known.join(", ")))),
        _ => Err(form("a claim's text is an object".into())),
    }
}

/// Refuses a new link to a claim the store does not have: the number would come to name another claim. A link the claim
/// already has (`present`) stays, whatever became of the other claim; the page says so.
fn linked(records: &Records, record: &Json, present: &[&str]) -> Result<(), Error> {
    let links = texts(record, "links").map_err(form)?;
    let gone = |link: &str| number(link).is_some() && !records.contains_key(&format!("{RECORD}{link}"));
    match links.into_iter().find(|link| !present.contains(link) && gone(link)) {
        Some(link) => Err(form(format!("links: {link} is not there"))),
        None => Ok(()),
    }
}

fn unchecked() -> Json {
    Json::object([("kind", Json::text("none"))])
}

fn form(reason: String) -> Error {
    Error::new(code::ARGUMENT_FORM, reason)
}

fn unknown(id: &str) -> Error {
    let detail = if number(id).is_some() { format!("there is no claim {id}") } else { "there is no such claim".into() };
    Error::new(code::NAMED_OBJECT_INVALID, detail)
}

/// The digest of a claim's sentence and assumptions: the SHA-256 of the canonical JSON `{"assumes":[…],"sentence":"…"}`.
fn claims(record: &Json) -> String {
    let member = |name: &str| record.get(name).cloned().unwrap_or(Json::Null);
    sha256_hex(&canonical(&Json::object([("sentence", member("sentence")), ("assumes", member("assumes"))])))
}

// ------------------------------------------------------------------------------------------------- the record

/// A claim's number: `c` and a whole number from 1, written in one way only.
fn number(id: &str) -> Option<i64> {
    let digits = id.strip_prefix('c')?;
    let number = digits.parse::<i64>().ok().filter(|number| (1..=LARGEST).contains(number))?;
    (number.to_string() == digits).then_some(number)
}

/// The claim `id` as the store has it: `None` when no record has its name, and the reason when the record is damaged.
fn stored(records: &Records, id: &str) -> Option<Result<Json, String>> {
    let record = records.get(&format!("{RECORD}{id}"))?;
    Some(match &record.value {
        _ if number(id).is_none() => Err("its name has no claim's number".into()),
        None => Err("the record is empty".into()),
        Some(value) => match parse(value.payload.canonical().as_bytes()) {
            Some(payload) => read(&payload).map(|()| payload),
            None => Err("the record is no JSON that a claim has".into()),
        },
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
    if let Some(name) = own.iter().chain(&TEXT).find(|name| !members.contains_key(**name)) {
        return Err(format!("{name}: it is missing"));
    }
    if members.keys().any(|name| name != "away" && !own.iter().chain(&TEXT).any(|own| own == name)) {
        return Err("the record has a member that no claim has".into());
    }
    let of = |name: &'static str, result: Result<(), String>| result.map_err(|reason| format!("{name}: {reason}"));
    if members["format"].as_text() != Some(FORMAT) {
        return Err(format!("format: it is not {FORMAT}"));
    }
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

/// An object with exactly these members.
fn exact(value: &Json, names: &[&str]) -> Result<(), String> {
    match value {
        Json::Object(members) if members.len() == names.len() && names.iter().all(|n| members.contains_key(*n)) => {
            Ok(())
        }
        _ => Err(format!("it is no object with exactly {}", names.join(", "))),
    }
}

/// A line the solver wrote: 1 to [`LINE`] characters on one line, not blank, with no path of a disk.
fn line(value: &Json) -> Result<(), String> {
    plain(value, LINE)?;
    match value.as_text() {
        Some(text) if disk_path(text) => Err("it has a path of a disk; write the file's name only".into()),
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
    if value == &unchecked() {
        return Ok(());
    }
    if value.get("kind").and_then(Json::as_text) != Some("run") {
        return Err("it is none, or a run with its claims".into());
    }
    exact(value, &["kind", "run", "claims"])?;
    part(value, "run", run)?;
    part(value, "claims", digest)
}

/// A link: another claim by its number, or a claim group's obligation.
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

/// Where a claim came from: null by hand, a file by its bare name, or a value of the solve with its moment.
fn origin(value: &Json) -> Result<(), String> {
    if value == &Json::Null {
        return Ok(());
    }
    match value.get("from").and_then(Json::as_text) {
        Some("file") => {
            exact(value, &["from", "name", "digest"])?;
            part(value, "name", file_name)?;
            part(value, "digest", digest)
        }
        Some("solve") => {
            exact(value, &["from", "value", "state", "turns", "step", "jumble", "picture", "taken"])?;
            part(value, "value", line)?;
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
        _ => Err("it is neither null nor from a solve or a file".into()),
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
