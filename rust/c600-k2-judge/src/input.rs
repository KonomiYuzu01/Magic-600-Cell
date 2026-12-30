//! SessionDisk admits the closed copy. JournalStore::inspect is strict about object
//! references, but materialises its entire input. Give it just genesis and the current
//! frame. The outer reader owns continuity, including epochs and the very last byte.
use super::*;
use c600_session::{command_store::SessionDisk, disk::Disk, journal, JournalStore, NOTES};
use std::io::{BufRead, BufReader, Read, SeekFrom};

struct Window {
    disk: SessionDisk,
    bytes: Vec<u8>,
}

impl Disk for Window {
    fn lock(&mut self) -> io::Result<()> {
        Ok(())
    }
    fn read(&mut self, name: &str) -> io::Result<Option<Vec<u8>>> {
        if name == "journal" {
            return Ok(Some(self.bytes.clone()));
        }
        if !name.strip_prefix("objects/").is_some_and(digest) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        // Read one byte past FP.9 so an oversized object fails the normal
        // length check even when its prefix hashes to the expected name.
        let (_, limit) = c600_session::persist::codec::bounds("record_decoded");
        self.disk.read_start(name, limit as usize + 1)
    }
    fn append(&mut self, _: &str, _: &[u8]) -> io::Result<()> {
        Err(io::ErrorKind::PermissionDenied.into())
    }
    fn create(&mut self, _: &str, _: &[u8]) -> io::Result<()> {
        Err(io::ErrorKind::PermissionDenied.into())
    }
    fn truncate(&mut self, _: &str, _: u64) -> io::Result<()> {
        Err(io::ErrorKind::PermissionDenied.into())
    }
    fn sync(&mut self, _: &str) -> io::Result<()> {
        Err(io::ErrorKind::PermissionDenied.into())
    }
}

pub(crate) struct Frame {
    pub bytes: Vec<u8>,
    pub value: Value,
    pub hash: String,
}

pub(crate) fn frame(reader: &mut impl BufRead) -> Result<Option<Frame>> {
    if reader.fill_buf()?.is_empty() {
        return Ok(None);
    }
    let mut head = [0; 8];
    reader.read_exact(&mut head).map_err(|_| bad("torn journal header"))?;
    let n = u32::from_le_bytes(head[..4].try_into().unwrap());
    ensure(n as usize <= journal::MAX_PAYLOAD && head[4..] == (!n).to_le_bytes(), "damaged frame length")?;
    let mut bytes = head.to_vec();
    bytes.resize(40 + n as usize, 0);
    reader.read_exact(&mut bytes[8..]).map_err(|_| bad("torn journal tail"))?;
    let scan = journal::scan(&bytes);
    ensure(scan.tail == journal::Tail::Clean && scan.payloads.len() == 1, "damaged journal checksum")?;
    let payload = &scan.payloads[0];
    let value = json::parse(payload).map_err(|_| bad("journal JSON"))?;
    ensure(value.canonical().as_bytes() == payload, "noncanonical journal frame")?;
    let hash = sha256_hex(payload);
    Ok(Some(Frame { bytes, value, hash }))
}

/// The longest line of the notes, without its end. The product reads this much of the file for each action and one more.
const LINE: u64 = 4096;

/// Where the lines of the notes start that name an action, by its order. As in the product, a line counts only when its
/// order and its digest fit an action of the journal, and two that fit one action are none. Every other line, such as
/// the empty one after a write that failed or the line of a frame that the journal lost, says nothing.
struct Notes {
    file: BufReader<File>,
    lines: Vec<(u64, u64)>,
    /// How many lines hold anything, and how many of them have been counted for their actions.
    written: u64,
    counted: u64,
}

impl Notes {
    fn open(file: File, actions: u64) -> Result<Self> {
        let mut file = BufReader::new(file);
        let mut reader = (&mut file).take(LINE.saturating_mul(actions.saturating_add(1)));
        let (mut at, mut lines, mut written) = (0, Vec::new(), 0);
        loop {
            let mut line = Vec::new();
            let mut size = (&mut reader).take(LINE + 1).read_until(b'\n', &mut line)?;
            if size == 0 {
                break;
            }
            if line.last() != Some(&b'\n') {
                size += reader.skip_until(b'\n')?;
            }
            written += u64::from(line != b"\n");
            lines.extend(note(&line).map(|(order, ..)| (order, at)));
            at += size as u64;
        }
        lines.sort_unstable();
        Ok(Self { file, lines, written, counted: 0 })
    }

    fn origin(&mut self, hash: &str, order: u64) -> Result<(Value, Option<String>)> {
        let first = self.lines.partition_point(|line| line.0 < order);
        let mut found = None;
        for &(_, at) in self.lines[first..].iter().take_while(|line| line.0 == order) {
            self.file.seek(SeekFrom::Start(at))?;
            let mut line = Vec::new();
            (&mut self.file).take(LINE + 1).read_until(b'\n', &mut line)?;
            let (_, digest, origin, import) = note(&line).ok_or_else(|| bad("the notes changed"))?;
            if digest == hash && found.replace((origin, import)).is_some() {
                return Err(missing(format!("the origin of action {order} has two notes")));
            }
        }
        let (origin, import) = found.ok_or_else(|| missing(format!("the origin of action {order} is not recorded")))?;
        if origin != Value::Null { check_origin(&origin)?; }
        self.counted += 1;
        Ok((origin, import))
    }
}

/// The same calendar and precision as the writer. Never compare the date to this machine's clock.
fn utc(stamp: &str) -> bool {
    let b = stamp.as_bytes();
    if b.len() != 20 || [b[4], b[7], b[10], b[13], b[16], b[19]] != *b"--T::Z" { return false }
    let number = |from, to| b[from..to].iter().try_fold(0u32, |n, x| x.is_ascii_digit().then(|| 10*n + u32::from(x-b'0')));
    let (Some(y), Some(m), Some(d)) = (number(0,4), number(5,7), number(8,10)) else { return false };
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = match m { 2 => 28 + u32::from(leap), 4|6|9|11 => 30, 1..=12 => 31, _ => 0 };
    y >= 1970 && (1..=days).contains(&d) && number(11,13).is_some_and(|h| h < 24)
        && [14,17].into_iter().all(|i| number(i,i+2).is_some_and(|n| n < 60))
}

/// The order, the digest, the origin and optional import mark of a line, with or without its end.
fn note(line: &[u8]) -> Option<(u64, String, Value, Option<String>)> {
    let line = line.strip_suffix(b"\n").unwrap_or(line);
    let note = json::parse(Some(line).filter(|line| line.len() as u64 <= LINE)?).ok()?;
    let import = match note.get("import") {
        None => None,
        Some(v) => Some(v.as_str().filter(|s| matches!(*s, "whole" | "parts"))?.to_owned()),
    };
    let fits = note.as_object()?.len() == 5 + usize::from(import.is_some())
        && note.canonical().as_bytes() == line
        && utc(note.get("utc")?.as_str()?)
        && note.get("v")? == &Value::Int(1);
    let order = u64::try_from(note.get("order")?.as_i64()?).ok()?;
    fits.then_some((order, note.get("digest")?.as_str()?.to_owned(), note.get("origin")?.clone(), import))
}

pub(crate) struct Input {
    disk: SessionDisk,
    genesis: Vec<u8>,
    notes: Option<Notes>,
}

impl Input {
    /// `actions` is how many the solve has.
    pub fn open(folder: &Path, first: Frame, kernel: &Kernel, actions: u64) -> Result<(Self, Vec<i32>)> {
        let disk =
            SessionDisk::read_only(folder).map_err(|e| refused("the folder is not taken for a solve", e.code))?;
        let window = Window { disk: disk.clone(), bytes: first.bytes.clone() };
        let h = JournalStore::inspect(Box::new(window)).map_err(|e| refused("the start does not read", e.code))?;
        let g = h.genesis;
        ensure(
            h.damaged.is_none() && g.profile.name() == "solving" && g.identity == kernel.identity(),
            "damaged or foreign Full genesis",
        )?;
        let orbits: Vec<_> = g.orbits.iter().map(|&o| o as i64).collect();
        ensure(kernel.protected_set(&orbits).is_ok_and(|p| p.orbits() == g.orbits), "genesis orbits")?;
        let state = kernel.state_from_labels(g.labels).ok_or_else(|| bad("invalid genesis labels"))?;
        ensure(state.digest() == g.digest && labels_hash(state.labels()) == g.digest, "genesis digest")?;
        let notes = match File::open(folder.join(NOTES)) {
            Ok(file) => Some(Notes::open(file, actions)?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        Ok((Self { disk, genesis: first.bytes, notes }, state.labels().to_vec()))
    }

    pub fn inspect(&self, frame: &Frame) -> Result<()> {
        let mut bytes = self.genesis.clone();
        bytes.extend_from_slice(&frame.bytes);
        let window = Window { disk: self.disk.clone(), bytes };
        let h = JournalStore::inspect(Box::new(window)).map_err(|e| refused("the record does not read", e.code))?;
        ensure(h.damaged.is_none(), "unreadable transaction or missing/damaged referenced object")
    }

    /// The value of an object that a record names, once [`Input::inspect`] read the record.
    pub fn object(&self, name: &str) -> Result<Value> {
        let bytes = Window { disk: self.disk.clone(), bytes: Vec::new() }.read(&format!("objects/{name}"))?;
        json::parse(&bytes.unwrap_or_default()).map_err(|_| bad("an object that does not read"))
    }

    // Notes are separate, fallible evidence. Do not guess an origin from the row.
    pub fn origin(&mut self, hash: &str, order: u64, preparing: bool) -> Result<(Value, Option<String>)> {
        // The host removes notes of the initial practice setup before opening the copy.
        if preparing && !self.notes.as_ref().is_some_and(|notes| notes.lines.binary_search_by_key(&order, |p| p.0).is_ok()) {
            return Ok((Value::Null, None));
        }
        self.notes.as_mut().ok_or_else(|| missing("missing origin notes"))?.origin(hash, order)
    }

    /// How many lines of the notes say nothing about this journal, once every action has its origin.
    pub fn ignored(&self) -> u64 {
        self.notes.as_ref().map_or(0, |notes| notes.written - notes.counted)
    }
}

fn check_origin(origin: &Value) -> Result<()> {
    let fields = match string(origin, "kind")? {
        "turn" | "typed" | "workspace" | "repair" | "import" => 1,
        "macro" => {
            ensure(string(origin, "record")?.strip_prefix("macro/").is_some_and(|name| !name.is_empty()), "macro origin")?;
            if origin.get("version").is_none_or(|v| *v==Value::Null) { return Err(missing("macro origin has no version")) }
            ensure(nat(origin, "version")? > 0, "macro version")?;
            3
        }
        "script" => {
            if field(origin, "source")? != &Value::Null {
                ensure(digest(string(origin, "source")?), "script source")?;
            }
            if field(origin, "document")? != &Value::Null {
                string(origin, "document")?;
            }
            3
        }
        // What drew the word: a named rule, how many turns, and the number that it started at.
        // A jumbled scramble also states its lattice turn count (`lattice_length`).
        "scramble" => {
            ensure(!string(origin, "generator")?.is_empty(), "scramble generator")?;
            ensure((1..=10_000).contains(&nat(origin, "length")?), "scramble length")?;
            nat(origin, "seed")?;
            if origin.get("lattice_length").is_some() {
                ensure((1..=10_000).contains(&nat(origin, "lattice_length")?), "scramble lattice_length")?;
                5
            } else {
                4
            }
        }
        // Ways of the program's table, and what the word's other turns are from, if it has some: that must be known too.
        "way" => {
            let ways = field(origin, "ways")?.as_array().filter(|ways| !ways.is_empty());
            ways.ok_or_else(|| bad("the ways of an origin"))?.iter().try_for_each(check_way)?;
            match origin.get("from") {
                None => 2,
                Some(Value::Null) => return Err(missing("what a way stands around is not recorded")),
                Some(from) => {
                    let beside = matches!(string(from, "kind")?, "macro" | "typed" | "script" | "import");
                    ensure(beside, "way origin")?;
                    check_origin(from)?;
                    3
                }
            }
        }
        // A scramble is committed and undone only as a whole, so no word is a part of one.
        "part" => {
            let from = field(origin, "from")?;
            let whole = !matches!(string(from, "kind")?, "part" | "scramble");
            ensure(nat(origin, "first")? < nat(origin, "of")? && whole, "part origin")?;
            check_origin(from)?;
            4
        }
        kind => return Err(missing(format!("unknown origin {kind}"))),
    };
    ensure(origin.as_object().is_some_and(|o| o.len() == fields), "origin fields")
}

/// The form of what a way of the program's table says of itself, in an origin and in a phase of the draft.
pub(crate) fn check_way(way: &Value) -> Result<()> {
    ensure(matches!(string(way, "for")?, "target" | "wanted"), "the place of a way")?;
    ["node", "orbit", "position"].iter().try_for_each(|key| nat(way, key).map(drop))?;
    for key in ["entry", "table"] {
        ensure(digest(string(way, key)?), "the digest of a way")?;
    }
    ensure(way.as_object().is_some_and(|fields| fields.len() == 6), "way fields")
}
