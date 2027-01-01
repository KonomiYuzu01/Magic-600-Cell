//! What a backup says of itself, read in pieces from its file, and how its solve's steps and texts stand to those of another
//! solve.
//!
//! The file is not trusted: each length is one that the store itself would admit, each piece has the digest that the table of
//! contents gives it, and nothing in it names a place on the disk. Whether the backup is whole is the store's to say
//! ([`c600_session::persist::backup::Backup::verify`]).

use std::io::{self, ErrorKind, Read, Seek, SeekFrom};
use std::sync::Arc;

use c600_command::{identity_from_json, identity_json, Note};
use c600_digest::sha256;
use c600_kernel::json::{self, Value};
use c600_kernel::{IdentityBlock, Kernel};
use c600_session::journal::MAX_PAYLOAD;
use c600_session::persist::backup::Snapshot;
use c600_session::persist::codec::{bounds, canonical, nat, read_blob, read_canonical, Json};

use super::carrier::Shared;
use super::Why;
use crate::solves;
use crate::turns::Puzzle;

const FORMAT: &str = "c600-session-backup";
const VERSIONS: [i128; 2] = [1, 2];
const CONTENTS: &str = "manifest.json";
/// The fixed part of the header before each member of the file.
const HEADER: usize = 30;

struct Member {
    name: String,
    role: String,
    index: u64,
    /// Where its header begins.
    at: u64,
    stored: u64,
    blob: Json,
}

/// A backup, open for reading.
pub(super) struct Book {
    file: Shared,
    contents: Json,
    members: Vec<Member>,
}

/// Why a piece does not read: the file ends in it, what it holds is wrong, or the system refuses it.
fn unread(e: io::Error) -> Why {
    match e.kind() {
        ErrorKind::UnexpectedEof | ErrorKind::InvalidData => Why::Damaged,
        _ => Why::Unread,
    }
}

/// The header at `at`: the member's name and its length in the file. `None` where no member begins.
fn header(file: &mut Shared, at: u64) -> Result<Option<(String, u64)>, Why> {
    let mut head = [0; HEADER];
    file.seek(SeekFrom::Start(at)).and_then(|_| file.read_exact(&mut head)).map_err(unread)?;
    let short = |at: usize| u16::from_le_bytes([head[at], head[at + 1]]);
    let stored = u32::from_le_bytes([head[18], head[19], head[20], head[21]]);
    // A member of a backup is stored as it is, and its header has nothing behind the name.
    if head[..4] != *b"PK\x03\x04" || short(8) != 0 || short(28) != 0 {
        return Ok(None);
    }
    let mut name = vec![0; short(26) as usize];
    file.read_exact(&mut name).map_err(unread)?;
    Ok(String::from_utf8(name).ok().map(|name| (name, stored.into())))
}

fn bytes(file: &mut Shared, count: u64, row: &str) -> Result<Vec<u8>, Why> {
    if count > bounds(row).1 {
        return Err(Why::Damaged);
    }
    let mut bytes = Vec::new();
    file.take(count).read_to_end(&mut bytes).map_err(unread)?;
    if bytes.len() as u64 == count {
        Ok(bytes)
    } else {
        Err(Why::Damaged)
    }
}

fn number(value: &Json) -> Option<u64> {
    nat(value).ok()?.try_into().ok()
}

impl Book {
    pub(super) fn open(mut file: Shared) -> Result<Book, Why> {
        let (name, stored) = header(&mut file, 0)?.ok_or(Why::Other)?;
        if name != CONTENTS {
            return Err(Why::Other);
        }
        let raw = bytes(&mut file, stored, "record_decoded")?;
        let contents = read_canonical(&raw).map_err(|_| Why::Damaged)?;
        if contents.get("format").and_then(Json::as_text) != Some(FORMAT) {
            return Err(Why::Other);
        }
        if !matches!(contents.get("version"), Some(Json::Int(version)) if VERSIONS.contains(&(*version).into())) {
            return Err(Why::Version);
        }
        let mut book = Book { file, contents, members: Vec::new() };
        book.members = book.table((HEADER + CONTENTS.len()) as u64 + stored).ok_or(Why::Damaged)?;
        Ok(book)
    }

    /// The members behind the contents, which begin at `at`: one after the other, in the order of the contents.
    fn table(&self, mut at: u64) -> Option<Vec<Member>> {
        let Json::List(rows) = self.about("members")? else { return None };
        let member = |row: &Json| {
            let (name, blob) = (row.get("name")?.as_text()?.to_owned(), row.get("blob")?.clone());
            let (role, index) = (row.get("role")?.as_text()?.to_owned(), number(row.get("index")?)?);
            let stored = number(blob.get("stored_bytes")?)?;
            let begins = at;
            at = at.checked_add((HEADER + name.len()) as u64)?.checked_add(stored)?;
            Some(Member { name, role, index, at: begins, stored, blob })
        };
        rows.iter().map(member).collect()
    }

    /// Whether its solve is one of the model of `kernel`.
    pub(super) fn of(&self, kernel: &Kernel) -> bool {
        let model = identity_json(&kernel.identity()).canonical().into_bytes();
        self.contents.get("identity").is_some_and(|of| canonical(of) == model)
    }

    /// What the contents say as `keys` of the solve.
    fn about(&self, keys: &str) -> Option<&Json> {
        keys.split('/').try_fold(self.contents.get("payload")?, |value, key| value.get(key))
    }

    /// How many pieces the backup has beside its table of contents.
    pub(super) fn members(&self) -> usize {
        self.members.len()
    }

    pub(super) fn session(&self) -> Result<&str, Why> {
        self.about("session").and_then(Json::as_text).ok_or(Why::Damaged)
    }

    /// The number of the last step.
    pub(super) fn step(&self) -> Result<u64, Why> {
        self.about("saved/order").and_then(number).ok_or(Why::Damaged)
    }

    /// How many turns stand after that step: an undo is a step too, and takes one back.
    pub(super) fn turns(&self) -> Result<u64, Why> {
        self.about("saved/moves/undo").and_then(number).ok_or(Why::Damaged)
    }

    /// The model and the twist menu that the solve has.
    pub(super) fn menu(&self) -> Result<Option<IdentityBlock>, Why> {
        let menu = self.about("menu").ok_or(Why::Damaged)?;
        let read = json::parse(&canonical(menu)).map_err(|_| Why::Damaged)?;
        match read {
            Value::Null => Ok(None),
            menu => identity_from_json(&menu).map(Some).ok_or(Why::Damaged),
        }
    }

    /// The members of `role`, in their order.
    fn role(&self, role: &str) -> Vec<usize> {
        let mut found: Vec<usize> = (0..self.members.len()).filter(|&n| self.members[n].role == role).collect();
        found.sort_by_key(|&n| self.members[n].index);
        found
    }

    fn member(&mut self, n: usize) -> Result<Vec<u8>, Why> {
        let Member { name, at, stored, blob, .. } = &self.members[n];
        if header(&mut self.file, *at)?.is_none_or(|found| found != (name.clone(), *stored)) {
            return Err(Why::Damaged);
        }
        let stored = bytes(&mut self.file, *stored, "record_stored")?;
        read_blob(blob, &stored).map_err(|_| Why::Damaged)
    }

    /// The journal of the solve, from its beginning.
    pub(super) fn journal(&mut self) -> Pieces<'_> {
        self.pieces("journal")
    }

    fn pieces(&mut self, role: &str) -> Pieces<'_> {
        Pieces { rest: self.role(role).into_iter(), book: self, piece: io::Cursor::default() }
    }

    /// The texts that it holds, those of its workspace included; none where it holds them in the form of an earlier program,
    /// which has another way to say what is in them.
    pub(super) fn texts(&mut self) -> Result<Option<Vec<Text>>, Why> {
        if !self.role("drafts").is_empty() {
            return Ok(None);
        }
        let mut texts = Vec::new();
        if !self.role("documents").is_empty() {
            texts = of_documents(&Snapshot::read(&mut self.pieces("documents")).map_err(|_| Why::Damaged)?);
        }
        for n in self.role("workspace.json") {
            texts.extend(of_workspace(&self.member(n)?));
        }
        Ok(Some(texts))
    }

    /// Whether the solve is a practice copy, and the puzzle that it was made with.
    pub(super) fn kind(&mut self) -> Result<(bool, Option<Puzzle>), Why> {
        let mut journal = self.journal();
        solves::kind(|| match step(&mut journal) {
            Ok(Some(raw)) => json::parse(payload(&raw)).map(Some).map_err(|_| "damaged"),
            Ok(None) => Ok(None),
            Err(why) => Err(why.name()),
        })
        .map_err(|_| Why::Damaged)
    }

    /// When the newest step with a time was made: a step whose note was lost has none.
    pub(super) fn last(&mut self) -> Result<Option<String>, Why> {
        let mut newest: Option<Note> = None;
        for n in self.role("notes") {
            let lines = self.member(n)?;
            for (_, note) in lines.split(|&b| b == b'\n').filter_map(Note::read) {
                if newest.as_ref().is_none_or(|newest| newest.order < note.order) {
                    newest = Some(note);
                }
            }
        }
        Ok(newest.map(|note| note.utc))
    }
}

/// The bytes of one part of a backup, piece after piece.
pub(super) struct Pieces<'a> {
    book: &'a mut Book,
    rest: std::vec::IntoIter<usize>,
    piece: io::Cursor<Vec<u8>>,
}

impl Read for Pieces<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            let count = self.piece.read(buf)?;
            if count > 0 || buf.is_empty() {
                return Ok(count);
            }
            let Some(next) = self.rest.next() else { return Ok(0) };
            let piece = self.book.member(next).map_err(|why| match why {
                Why::Damaged => io::Error::from(ErrorKind::InvalidData),
                _ => io::Error::other("the backup does not read"),
            })?;
            self.piece = io::Cursor::new(piece);
        }
    }
}

/// The next record of a journal with its checksum behind it, or none at the end and where a torn step is.
fn step(journal: &mut dyn Read) -> Result<Option<Vec<u8>>, Why> {
    let mut head = Vec::new();
    journal.take(8).read_to_end(&mut head).map_err(unread)?;
    let length = match head[..] {
        // An append that was torn can leave a start of zeros.
        [0, 0, 0, 0, 0, 0, 0, 0] => return Ok(None),
        [a, b, c, d, ref check @ ..] if *check == [!a, !b, !c, !d] => u32::from_le_bytes([a, b, c, d]) as usize,
        _ if head.len() < 8 => return Ok(None),
        _ => return Err(Why::Damaged),
    };
    if length > MAX_PAYLOAD {
        return Err(Why::Damaged);
    }
    let mut raw = Vec::with_capacity(length + 32);
    journal.take(length as u64 + 32).read_to_end(&mut raw).map_err(unread)?;
    Ok((raw.len() == length + 32).then_some(raw))
}

fn payload(raw: &[u8]) -> &[u8] {
    &raw[..raw.len() - 32]
}

/// Whether a record only says that a program opened the solve, which is no step of it.
fn opening(raw: &[u8]) -> Result<bool, Why> {
    let payload = payload(raw);
    if sha256(payload) != raw[payload.len()..] {
        return Err(Why::Damaged);
    }
    let record = json::parse(payload).map_err(|_| Why::Damaged)?;
    Ok(record.get("record").and_then(Value::as_str) == Some("command_epoch"))
}

/// How a backup stands to a solve with the same number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Relation {
    /// Both have the same steps.
    Same,
    /// The backup has all the solve's steps, and more.
    Newer,
    /// The solve has all the backup's steps, and more.
    Older,
    /// Each has steps that the other one has not.
    Apart,
}

impl Relation {
    pub(super) fn name(self) -> &'static str {
        match self {
            Relation::Same => "same",
            Relation::Newer => "newer",
            Relation::Older => "older",
            Relation::Apart => "apart",
        }
    }
}

/// Whose journal does not read, or that the comparison was stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Not {
    Stopped,
    Backup,
    Solve,
}

/// Compares the two journals step by step. That a program opened the solve is no step, so a solve that came back and was
/// opened since still has the backup's steps.
pub(super) fn relation(
    backup: &mut dyn Read,
    solve: &mut dyn Read,
    stopped: &dyn Fn() -> bool,
) -> Result<Relation, Not> {
    let of_backup = |journal: &mut dyn Read| step(journal).map_err(|_| Not::Backup);
    let of_solve = |journal: &mut dyn Read| step(journal).map_err(|_| Not::Solve);
    let (mut ours, mut theirs) = (of_backup(backup)?, of_solve(solve)?);
    loop {
        if stopped() {
            return Err(Not::Stopped);
        }
        match (&ours, &theirs) {
            (None, None) => return Ok(Relation::Same),
            (Some(a), Some(b)) if a == b => {
                ours = of_backup(backup)?;
                theirs = of_solve(solve)?;
            }
            (Some(a), _) if opening(a).map_err(|_| Not::Backup)? => ours = of_backup(backup)?,
            (_, Some(b)) if opening(b).map_err(|_| Not::Solve)? => theirs = of_solve(solve)?,
            (Some(_), Some(_)) => return Ok(Relation::Apart),
            (Some(_), None) => return Ok(Relation::Newer),
            (None, Some(_)) => return Ok(Relation::Older),
        }
    }
}

/// A text of a solve: its name for the solver, and what it holds.
pub(super) type Text = (String, Arc<Vec<u8>>);

/// The texts of the open documents, saved or not.
pub(super) fn of_documents(documents: &Snapshot) -> Vec<Text> {
    let name = |id: &String, name: &Option<String>| name.as_ref().unwrap_or(id).clone();
    documents.tabs.iter().map(|tab| (name(&tab.id, &tab.name), tab.contents.clone())).collect()
}

/// The texts that a saved workspace holds beside them.
pub(super) fn of_workspace(saved: &[u8]) -> Vec<Text> {
    let text = |tab: &Value| Some((tab.get("id")?.as_str()?.to_owned(), tab.get("text")?.as_str()?.into()));
    let tabs = |saved: Value| Some(saved.get("inventory")?.get("tabs")?.as_array()?.iter().filter_map(text).collect());
    let texts: Option<Vec<(String, String)>> = json::parse(saved).ok().and_then(tabs);
    texts.into_iter().flatten().map(|(id, text)| (id, Arc::new(text.into_bytes()))).collect()
}

/// The names of the texts in `backup` that would be lost with it. One is there still when a text of `solve` has all its lines
/// in their order, whatever stands between them: so a text that was continued is no question, and one that was changed is.
/// Empty lines and the spaces at the end of one count for nothing.
pub(super) fn lost<'a>(backup: &'a [Text], solve: &[Text]) -> Vec<&'a str> {
    fn lines(text: &[u8]) -> impl Iterator<Item = &[u8]> {
        text.split(|&b| b == b'\n').map(<[u8]>::trim_ascii_end).filter(|line| !line.is_empty())
    }
    let holds = |text: &[u8], lost: &[u8]| {
        let mut present = lines(text);
        lines(lost).all(|line| present.any(|present| present == line))
    };
    let gone = |text: &&Text| lines(&text.1).next().is_some() && !solve.iter().any(|(_, here)| holds(here, &text.1));
    backup.iter().filter(gone).map(|(name, _)| name.as_str()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use c600_session::journal::frame;

    fn journal(steps: &[&str]) -> Vec<u8> {
        let record = |step: &&str| match step.strip_prefix("open ") {
            Some(n) => format!(r#"{{"epoch":{n},"record":"command_epoch"}}"#),
            None => format!(r#"{{"n":"{step}","record":"command_action"}}"#),
        };
        steps.iter().flat_map(|step| frame(record(step).as_bytes())).collect()
    }

    fn of(backup: &[&str], solve: &[&str]) -> Result<Relation, Not> {
        relation(&mut &journal(backup)[..], &mut &journal(solve)[..], &|| false)
    }

    /// The openings of either side count for nothing, wherever they stand.
    #[test]
    fn the_steps_alone_say_how_a_backup_stands_to_a_solve() {
        use Relation::{Apart, Newer, Older, Same};
        for (backup, solve, expected) in [
            (&[][..], &[][..], Same),
            (&["open 1", "a", "b"], &["open 1", "a", "b"], Same),
            (&["open 1", "a", "b"], &["open 1", "a", "b", "open 2", "open 3"], Same),
            (&["open 1", "a", "open 2", "b"], &["open 1", "a", "open 3", "open 4", "b"], Same),
            (&["open 1", "a"], &["open 1", "a", "open 2", "b"], Older),
            (&["open 1", "a", "open 2", "b"], &["open 1", "a"], Newer),
            (&["open 1", "a", "open 2"], &["open 1", "a", "open 3", "b"], Older),
            (&["open 1", "a", "b"], &["open 1", "a", "open 2", "c"], Apart),
            (&["a", "b", "c"], &["a", "c"], Apart),
        ] {
            assert_eq!(of(backup, solve), Ok(expected), "{backup:?} {solve:?}");
        }
    }

    /// A text is lost when no text of the solve has all of its lines, in their order.
    #[test]
    fn a_text_is_there_still_while_its_lines_are() {
        let of = |texts: &[&str]| -> Vec<Text> {
            texts.iter().enumerate().map(|(n, text)| (n.to_string(), Arc::new(text.as_bytes().to_vec()))).collect()
        };
        for (backup, solve, expected) in [
            (&[][..], &[][..], &[][..]),
            (&["", " \n\n"], &[], &[]),
            (&["a"], &[], &["0"]),
            (&["a\nb"], &["a\nb"], &[]),
            (&["a\nb"], &["a\r\n\r\nmore\r\nb\r\n"], &[]),
            (&["a\nb"], &["b\na"], &["0"]),
            (&["a\nb"], &["a", "b"], &["0"]),
            (&["a\na"], &["a\nb"], &["0"]),
            (&["a", "b", "c"], &["c", "b\na"], &[]),
            (&["a", " a", "ab"], &["a"], &["1", "2"]),
        ] {
            assert_eq!(lost(&of(backup), &of(solve)), expected, "{backup:?} {solve:?}");
        }
    }

    /// The workspace's own texts count too, and one that does not read has none.
    #[test]
    fn a_workspace_tells_its_texts() {
        let saved = br#"{"inventory":{"active":null,"tabs":[{"id":"a","text":"b"},{"id":"c"}]}}"#;
        assert_eq!(of_workspace(saved), [("a".to_owned(), Arc::new(b"b".to_vec()))]);
        assert_eq!(of_workspace(b"{"), []);
    }

    /// A torn end is the end; a wrong byte before it is told for the side that has it.
    #[test]
    fn a_journal_that_does_not_read_says_nothing() {
        let (whole, longer) = (journal(&["a", "b"]), journal(&["a", "b", "c"]));
        let torn = [&whole[..], &longer[whole.len()..longer.len() - 1]].concat();
        let is = |backup: &[u8], solve: &[u8]| relation(&mut &backup[..], &mut &solve[..], &|| false);
        assert_eq!(is(&whole, &torn), Ok(Relation::Same));
        assert_eq!(is(&whole, &[&whole[..], &[0; 40]].concat()), Ok(Relation::Same));
        let mut wrong = whole.clone();
        *wrong.last_mut().unwrap() ^= 1;
        assert_eq!(is(&wrong, &whole), Err(Not::Backup));
        assert_eq!(is(&whole, &wrong), Err(Not::Solve));
        assert_eq!(relation(&mut &whole[..], &mut &whole[..], &|| true), Err(Not::Stopped));
    }
}
