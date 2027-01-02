//! K2 proof A. See the crate README for the boundary and the two witnesses.
#![forbid(unsafe_code)]

pub mod es;
mod ej;
mod evidence;
mod full;
mod history;
mod input;
mod lines;
mod locks;
pub mod m1;
pub mod m5;
pub mod m6;
mod m9;
mod model;
mod poses;
mod replay;
mod setups;
pub mod stream;
pub mod unit;
mod versions;

use c600_digest::{hex, sha256_hex, Sha256};
use c600_kernel::{
    json::{self, object, Value},
    Kernel,
};
pub use evidence::evidence;
pub use model::OWN_FILES;
pub use unit::{unit, UnitOptions, USAGE};
use full::{labels_hash, letters, Full};
use history::Index;
use lines::{Lines, Target};
use locks::Layers;
use poses::{Exact, Poses};
use std::{
    fs::{self, File},
    io::{self, BufReader, BufWriter, Read, Seek, Write},
    path::Path,
};

#[derive(Debug)]
pub struct Failure {
    pub exit: u8,
    pub detail: String,
}

pub type Result<T> = std::result::Result<T, Failure>;

fn bad(detail: impl Into<String>) -> Failure {
    Failure { exit: 2, detail: detail.into() }
}
fn missing(detail: impl Into<String>) -> Failure {
    Failure { exit: 4, detail: detail.into() }
}
fn engine(e: impl std::fmt::Debug) -> Failure {
    bad(format!("{e:?}"))
}
/// A refusal of the session reader, by its code alone. Its text can name folders of this machine, and what the judge
/// writes may reach a model or a record. The kernel and the exact model name no path outside `assets/`.
fn refused(what: &str, code: &str) -> Failure {
    bad(format!("{what}: {code}"))
}
impl From<io::Error> for Failure {
    fn from(e: io::Error) -> Self {
        missing(format!("I/O failure ({:?})", e.kind()))
    }
}
fn ensure(ok: bool, detail: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(bad(detail))
    }
}

fn text(s: &str) -> Value {
    Value::String(s.into())
}
fn int(n: u64) -> Value {
    Value::Int(n as i64)
}
fn target(n: u64) -> Value {
    if n == 0 {
        Value::Null
    } else {
        int(n)
    }
}
fn digest(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}
fn field<'a>(v: &'a Value, k: &str) -> Result<&'a Value> {
    v.get(k).ok_or_else(|| bad(format!("missing {k}")))
}
fn required<'a>(v: &'a Value, k: &str) -> Result<&'a Value> {
    v.get(k).filter(|x| **x != Value::Null).ok_or_else(|| missing(format!("external expectation required for {k}")))
}
fn string<'a>(v: &'a Value, k: &str) -> Result<&'a str> {
    field(v, k)?.as_str().ok_or_else(|| bad(format!("invalid {k}")))
}
fn nat(v: &Value, k: &str) -> Result<u64> {
    field(v, k)?.as_i64().and_then(|n| n.try_into().ok()).ok_or_else(|| bad(format!("invalid {k}")))
}

fn extend<const N: usize>(mut row: Value, own: [(&str, Value); N]) -> Value {
    if let Value::Object(fields) = &mut row {
        fields.extend(own.map(|(k, v)| (k.to_owned(), v)));
    }
    row
}

/// What was kept apart from the evidence: one JSON object of at most `limit` bytes.
fn document(path: &Path, limit: u64) -> Result<Value> {
    let mut data = Vec::new();
    File::open(path)?.take(limit + 1).read_to_end(&mut data)?;
    ensure(data.len() as u64 <= limit, "expectation size")?;
    let value = json::parse(&data).map_err(|_| bad("invalid expectation JSON"))?;
    ensure(value.as_object().is_some(), "expectation must be an object")?;
    Ok(value)
}

#[derive(Default)]
struct Effect {
    steps: Vec<Value>,
    size: usize,
    literal: String,
    entry: u64,
    applied: u64,
}

struct Report {
    out: BufWriter<File>,
    frame: u64,
    actions: u64,
    rows: u64,
    ignored: Value,
}

impl Report {
    fn emit(&mut self, row: Value) -> Result<()> {
        if self.rows > 0 {
            self.out.write_all(b",\n")?;
        }
        self.out.write_all(row.canonical().as_bytes())?;
        self.rows += 1;
        Ok(())
    }

    fn run(&mut self, folder: &Path, expect: &Path, index_file: File) -> Result<()> {
        let expect = document(expect, 65536)?;
        for k in ["last", "length", "frames", "genesis", "session", "identity", "kernel"] {
            required(&expect, k)?;
        }
        ensure(digest(string(&expect, "last")?) && digest(string(&expect, "genesis")?), "expected digest format")?;
        let length = nat(&expect, "length")?;
        let frames = nat(&expect, "frames")?;
        ensure(frames > length, "expected frame count must include genesis")?;
        let root = model::root()?;
        let mut reader = BufReader::new(File::open(folder.join("journal"))?);
        self.frame = 1;
        let first = input::frame(&mut reader)?.ok_or_else(|| bad("empty journal"))?;
        ensure(string(&first.value, "record")? == "command_session", "wrong genesis")?;
        ensure(
            string(&expect, "genesis")? == first.hash
                && field(&expect, "identity")? == field(&first.value, "identity")?
                && string(&expect, "session")? == string(&first.value, "session")?,
            "foreign genesis or identity",
        )?;
        ensure(string(&expect, "kernel")? == c600_kernel::build(), "wrong kernel identity")?;
        let kernel = Kernel::load(&root.join("assets")).map_err(model::unread)?;
        let genesis = first.value.clone();
        let mut whole = Sha256::new();
        whole.update(&first.bytes);
        let (mut input, labels) = input::Input::open(folder, first, &kernel, length)?;
        let mut index = Index::new(index_file, File::open(folder.join("journal"))?)?;
        let mut fold = replay::Fold::new(root, &kernel, &genesis, &expect, labels)?;
        let mut versions = versions::Versions::default();
        let mut preparing = false;
        self.emit(fold.boundary("genesis", self.frame))?;
        loop {
            let offset = reader.stream_position()?;
            self.frame += 1;
            let Some(frame) = input::frame(&mut reader)? else {
                self.frame -= 1;
                break;
            };
            whole.update(&frame.bytes);
            let mut marked = Vec::new();
            let row = match string(&frame.value, "record")? {
                "command_session" => return Err(bad("second genesis")),
                "command_epoch" => {
                    preparing = false;
                    input.inspect(&frame)?;
                    fold.reopen(nat(&frame.value, "epoch")?)?;
                    fold.resumed(&index,self.frame)
                }
                "command_action" => {
                    let tx = field(&frame.value, "transaction")?;
                    let class = fold.classify(tx)?;
                    input.inspect(&frame)?;
                    setups::check(&input, &mut index, tx, &kernel)?;
                    self.actions += 1;
                    ensure(
                        nat(tx, "order")? == self.actions && string(tx, "event")? == format!("e{}", self.actions),
                        "discontinuous action order",
                    )?;
                    if self.frame == 2 { preparing = string(tx, "row")? == "session.practice"; }
                    let (origin, import) = input.origin(&frame.hash, self.actions, preparing)?;
                    let row = fold.action(&input, &mut index, tx, (offset, self.frame), class, origin.clone())?;
                    let from = versions.action(&input, &mut index, tx, &origin)?;
                    marked = versions.stretches(&input, &mut index, tx, &fold.lines, (&kernel, &fold.full, &genesis))?;
                    versions.facts(&input, &mut index, tx, &origin, import.as_deref(), extend(row, [("recording", from)]))?
                }
                "command_workspace" => {
                    // The last state binds the actions. Only the digest of the file binds what stands beside them.
                    required(&expect, "journal")?;
                    let (kind, own) =
                        versions.auxiliary(&frame, &input, &mut index, &kernel, &fold.full, &genesis, self.actions)?;
                    extend(fold.boundary(kind, self.frame), own)
                }
                other => return Err(missing(format!("unsupported journal record {other}"))),
            };
            let differs = field(&row, "first_difference")?.clone();
            self.emit(row)?;
            if let Some(what) = differs.as_str() {
                return Err(bad(format!("action {} differs at {what}", self.actions)));
            }
            // A stretch that the action marked is a recording of its own, which moved nothing.
            for own in marked { self.emit(extend(fold.boundary("recording", self.frame), own))?; }
        }
        if self.actions < length || self.frame < frames {
            return Err(missing(format!("short journal, expected {length} actions in {frames} frames")));
        }
        ensure(self.actions == length && self.frame == frames, "extra journal entries")?;
        ensure(string(&expect, "last")? == fold.hash, "wrong external last digest")?;
        if expect.get("journal").is_some_and(|seal| *seal != Value::Null) {
            ensure(string(&expect, "journal")? == hex(&whole.finish()), "wrong external digest of the journal")?;
        }
        self.ignored = int(input.ignored());
        Ok(())
    }
}

/// Replay a closed copy. Create the report exclusively outside the evidence
/// tree, including when an existing path is an alias or hard link. Without the
/// judge's own files there is none.
pub fn replay(folder: &Path, expect: &Path, out: &Path) -> Result<()> {
    let folder = folder.canonicalize()?;
    let parent = out.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")).canonicalize()?;
    let file = out.file_name().ok_or_else(|| bad("missing output file name"))?;
    ensure(!parent.starts_with(&folder) && !file.to_string_lossy().contains(':'), "output inside session or stream")?;
    model::root()?;
    let out = BufWriter::new(File::create_new(parent.join(file))?);
    let mut report = Report { out, frame: 0, actions: 0, rows: 0, ignored: Value::Null };
    report.out.write_all(b"{\"entries\":[\n")?;
    let scratch = parent.join(format!(".k2-{}-{}.index", std::process::id(), file.to_string_lossy()));
    let index = File::options().read(true).write(true).create_new(true).open(&scratch)?;
    let result = report.run(&folder, expect, index);
    fs::remove_file(scratch)?;
    let (exit, difference) = match &result {
        Err(f) => (f.exit, object([("frame", int(report.frame)), ("detail", text(&f.detail))])),
        Ok(()) => (0, Value::Null),
    };
    writeln!(
        report.out,
        "],\"exit\":{exit},\"actions\":{},\"ignored_notes\":{},\"first_difference\":{}}}",
        report.actions,
        report.ignored.canonical(),
        difference.canonical()
    )?;
    report.out.flush()?;
    result
}
