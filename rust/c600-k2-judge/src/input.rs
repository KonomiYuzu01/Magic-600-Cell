//! SessionDisk admits the closed copy. JournalStore::inspect is strict about object
//! references, but materialises its entire input. Give it just genesis and the current
//! frame. The outer reader owns continuity, including epochs and the very last byte.
use super::*;
use c600_session::{command_store::SessionDisk, disk::Disk, journal, JournalStore, NOTES};
use std::io::{BufRead, BufReader, Read};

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
    bytes: Vec<u8>,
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

pub(crate) struct Input {
    disk: SessionDisk,
    genesis: Vec<u8>,
    notes: Option<BufReader<File>>,
}

impl Input {
    pub fn open(folder: &Path, first: Frame, kernel: &Kernel) -> Result<(Self, Vec<i32>)> {
        let disk = SessionDisk::read_only(folder).map_err(|e| bad(e.detail))?;
        let window = Window { disk: disk.clone(), bytes: first.bytes.clone() };
        let h = JournalStore::inspect(Box::new(window)).map_err(|e| bad(e.detail))?;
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
            Ok(file) => Some(BufReader::new(file)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        Ok((Self { disk, genesis: first.bytes, notes }, state.labels().to_vec()))
    }

    pub fn inspect(&self, frame: &Frame) -> Result<()> {
        let mut bytes = self.genesis.clone();
        bytes.extend_from_slice(&frame.bytes);
        let window = Window { disk: self.disk.clone(), bytes };
        let h = JournalStore::inspect(Box::new(window)).map_err(|e| bad(e.detail))?;
        ensure(h.damaged.is_none(), "unreadable transaction or missing/damaged referenced object")
    }

    // Notes are separate, fallible evidence. Do not guess an origin from the row.
    pub fn origin(&mut self, hash: &str, order: u64) -> Result<Value> {
        let reader = self.notes.as_mut().ok_or_else(|| missing("missing origin notes"))?;
        let mut line = Vec::new();
        reader.take(4097).read_until(b'\n', &mut line)?;
        if line.pop() != Some(b'\n') {
            return Err(missing("missing or torn origin note"));
        }
        let note = json::parse(&line).map_err(|_| bad("invalid origin note"))?;
        ensure(
            note.as_object().is_some_and(|o| o.len() == 5)
                && note.canonical().as_bytes() == line
                && string(&note, "utc")?.len() == 20
                && nat(&note, "v")? == 1
                && nat(&note, "order")? == order
                && string(&note, "digest")? == hash,
            "origin note does not bind this action",
        )?;
        let origin = field(&note, "origin")?;
        if origin == &Value::Null {
            return Err(missing("origin not recorded"));
        }
        check_origin(origin)?;
        Ok(origin.clone())
    }

    pub fn finish(&mut self) -> Result<()> {
        if let Some(notes) = &mut self.notes {
            ensure(notes.fill_buf()?.is_empty(), "extra origin note")?;
        }
        Ok(())
    }
}

fn check_origin(origin: &Value) -> Result<()> {
    let fields = match string(origin, "kind")? {
        "turn" | "typed" | "workspace" | "repair" | "import" => 1,
        "macro" => {
            ensure(string(origin, "record")?.starts_with("macro/"), "macro origin")?;
            nat(origin, "version")?;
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
        "part" => {
            let from = field(origin, "from")?;
            ensure(nat(origin, "first")? < nat(origin, "of")? && string(from, "kind")? != "part", "part origin")?;
            check_origin(from)?;
            4
        }
        kind => return Err(missing(format!("unknown origin {kind}"))),
    };
    ensure(origin.as_object().is_some_and(|o| o.len() == fields), "origin fields")
}
