//! The notebooks of a solve's box in its log (ADR-D01.79 and .80; package P7-H1): an optional extension of
//! `c600-log-draft`, [`NAME`], only where there is a notebook. A build that does not know it keeps it unread (FP.10).
//!
//! ```json
//! {"notebooks":[{"name":"ring.6nb","pictures":[{"data":"<base64>","name":"ring.png"}],"sha256":"<of the file>",
//!   "text":"<the file>"}],"version":1}
//! ```
//!
//! - **The file travels as it is**, byte for byte, also one of another build with members that this one does not know. A
//!   picture is named by a cell of its notebook, which has its digest and size, so the list says nothing of them again.
//! - **Names are names of files and never paths.** Of the document `plans/ring.6nb` the log has `ring.6nb`: not in which
//!   folder it lies, and nothing that leads out of the one into which another solver saves it. Of two notebooks with one
//!   name the second is called `ring-2.6nb`.
//! - **What does not fit stays out and is told** ([`LeftOut`]). A log has 64 MB (FP.9) and the pictures of one notebook can
//!   have a GB. So a picture that is not there, that changed or that is too large never stops the export of a solve: its
//!   cell travels, and says there that the picture is missing. The texts go before the pictures.
//! - **A damaged one is a problem of the step `format`** of the log's [`compile`](crate::compile), and so is a file that this
//!   program would not write as a picture: whoever takes a log over may save what [`read`] gives. The text has its digest,
//!   and the cells have those of the pictures, so none of them is cut or changed unseen. A build that carries more counts
//!   [`VERSION`] up, and this one leaves that unread.

use std::collections::{BTreeMap, BTreeSet};

use c600_editor::notebook::{self, name_key, picture_name, pictures_folder, Body, SUFFIX};
use c600_kernel::json::Value;

use crate::log::{record, Extension, Log};
use crate::problem::Problem;
use crate::wire::{base64, json_bytes, object, unbase64, Fields, RECORD_DECODED};

/// The extension's name.
pub const NAME: &str = "solve.notebooks";
/// The version of its value.
pub const VERSION: i64 = 1;

/// What [`read`] found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Held {
    /// The solve has no notebooks.
    None,
    /// A later build wrote them, in this version of the extension. They stay in the log and are not read.
    Later(i64),
    Here(Vec<Carried>),
}

/// A notebook from a log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Carried {
    /// The name of its file, and of no folder. No two in a log are names of one file.
    pub name: String,
    /// The file, which [`notebook::read`] reads.
    pub text: String,
    /// The pictures that are in the log by their names. Those of its other picture cells are missing.
    pub pictures: BTreeMap<String, Vec<u8>>,
}

/// What did not go into the log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeftOut {
    /// The notebook, by the name that [`put`] was given.
    pub notebook: String,
    /// The picture, or none when it is the whole notebook.
    pub picture: Option<String>,
    /// Why, for the solver.
    pub why: String,
}

/// Gives the bytes of a picture by the place of its notebook among those given to [`put`] and its own name, or why they
/// cannot be had.
pub type PictureOf<'a> = &'a mut dyn FnMut(usize, &str) -> Result<Vec<u8>, String>;

/// What [`put`] did: how many notebooks and pictures the log has now, and what stays out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Put {
    pub notebooks: usize,
    pub pictures: usize,
    pub left: Vec<LeftOut>,
}

/// Puts `notebooks`, each the document's name and its file's bytes, into `log`, in place of those that it has, and tells what
/// stays out. `picture` is asked only for those that have room. To be called when all else is in the log, since they take
/// what room is left: none, when it is too large without them. The one error is that the log has a value that no record
/// can have.
pub fn put(log: &mut Log, notebooks: &[(&str, &[u8])], picture: PictureOf<'_>) -> Result<Put, Problem> {
    log.extensions.retain(|extension| extension.name != NAME);
    if notebooks.is_empty() {
        return Ok(Put::default());
    }
    let at = log.extensions.partition_point(|extension| extension.name.as_str() < NAME);
    log.extensions.insert(at, extension(Vec::new()));
    let size = record(log).and_then(|record| json_bytes(&record));
    log.extensions.remove(at);
    // In what follows the line feed after a value stands for the comma after it in its list.
    let mut room = RECORD_DECODED.saturating_sub(size?.len());

    let mut left = Vec::new();
    let mut out = |notebook: &str, picture: Option<&str>, why: String| {
        left.push(LeftOut { notebook: notebook.to_owned(), picture: picture.map(str::to_owned), why });
    };
    let (mut names, mut texts) = (BTreeSet::new(), Vec::new());
    for (n, &(given, bytes)) in notebooks.iter().enumerate() {
        let read = match notebook::read(bytes) {
            Ok(read) => read,
            Err(problem) => {
                out(given, None, format!("it cannot be read: {problem}"));
                continue;
            }
        };
        let Some(name) = file_name(given, &names) else {
            out(given, None, "its name is not one that a file has on every system".to_owned());
            continue;
        };
        let text = String::from_utf8_lossy(bytes).into_owned();
        let size = json_bytes(&entry(&name, &text, Vec::new()))?.len();
        if size > room {
            out(given, None, no_room());
            continue;
        }
        room -= size;
        names.insert(name_key(&name));
        texts.push((n, name, text, read));
    }
    let (mut entries, mut carries) = (Vec::new(), 0);
    for (n, name, text, read) in texts {
        let given = notebooks[n].0;
        let (mut seen, mut pictures) = (BTreeSet::new(), Vec::new());
        for cell in read.cells() {
            let Body::Picture { name, sha256, bytes, .. } = &cell.body else { continue };
            if !seen.insert(name) {
                continue;
            }
            if !picture_name(name) {
                out(given, Some(name), "its name is not that of a picture".to_owned());
                continue;
            }
            // Four characters for three bytes, in text that has no escapes.
            let size = json_bytes(&carried(name, String::new()))?.len() + bytes.div_ceil(3) as usize * 4;
            if size > room {
                out(given, Some(name), no_room());
                continue;
            }
            match picture(n, name) {
                Err(why) => out(given, Some(name), why),
                Ok(data) if data.len() as u64 != *bytes || c600_digest::sha256_hex(&data) != *sha256 => {
                    out(given, Some(name), "its file is not the picture that was put into the notebook".to_owned());
                }
                Ok(data) => {
                    room -= size;
                    pictures.push(carried(name, base64(&data)));
                }
            }
        }
        carries += pictures.len();
        entries.push(entry(&name, &text, pictures));
    }
    let put = Put { notebooks: entries.len(), pictures: carries, left };
    if !entries.is_empty() {
        log.extensions.insert(at, extension(entries));
    }
    Ok(put)
}

/// The notebooks of a log.
pub fn read(log: &Log) -> Result<Held, Problem> {
    let Some(n) = log.extensions.iter().position(|extension| extension.name == NAME) else { return Ok(Held::None) };
    let value = &log.extensions[n].value;
    // The record has the parts of the solve among the others, in the order of their names.
    let n = n + crate::solve::write(&log.solve).filter(|part| *part.name < *NAME).count();
    let mut fields = Fields::of(value, &format!("extensions[{n}].value"))?;
    let at = fields.path("version");
    let version = fields.value("version")?.as_i64().filter(|&version| version > 0);
    let version = version.ok_or_else(|| Problem::format(at, "a version is a whole number from 1"))?;
    if version != VERSION {
        return Ok(Held::Later(version));
    }
    let list = fields.path("notebooks");
    let values = fields.array("notebooks")?;
    fields.finish()?;
    let (mut names, mut notebooks) = (BTreeSet::new(), Vec::new());
    for (n, value) in values.iter().enumerate() {
        let one = read_one(value, &format!("{list}[{n}]"))?;
        if !names.insert(name_key(&one.name)) {
            return Err(Problem::format(format!("{list}[{n}].name"), "an earlier notebook has this name"));
        }
        notebooks.push(one);
    }
    Ok(Held::Here(notebooks))
}

fn read_one(value: &Value, at: &str) -> Result<Carried, Problem> {
    let mut fields = Fields::of(value, at)?;
    let (name, text) = (fields.text("name")?, fields.text("text")?);
    if pictures_folder(&name).is_none() {
        return Err(Problem::format(fields.path("name"), "this is not the name of a notebook's file"));
    }
    let list = fields.path("pictures");
    let at = fields.path("sha256");
    if fields.text("sha256")? != c600_digest::sha256_hex(text.as_bytes()) {
        return Err(Problem::format(at, "this is the digest of another text, so the notebook was changed or cut"));
    }
    let read = notebook::read(text.as_bytes())
        .map_err(|problem| Problem::format(fields.path("text"), format!("the notebook cannot be read: {problem}")))?;
    let mut named = BTreeMap::new();
    for cell in read.cells() {
        if let Body::Picture { name, sha256, bytes, .. } = &cell.body {
            named.insert(name.as_str(), (sha256, *bytes));
        }
    }
    let mut pictures = BTreeMap::new();
    for (n, value) in fields.array("pictures")?.iter().enumerate() {
        let mut fields = Fields::of(value, &format!("{list}[{n}]"))?;
        let (name, data) = (fields.text("name")?, fields.text("data")?);
        // Each is taken once.
        let Some((sha256, size)) = named.remove(name.as_str()) else {
            return Err(Problem::format(
                fields.path("name"),
                "no cell of the notebook has this picture, or it is here twice",
            ));
        };
        if !picture_name(&name) {
            return Err(Problem::format(fields.path("name"), "this is not the name of a picture"));
        }
        let at = fields.path("data");
        fields.finish()?;
        let data = unbase64(&data).ok_or_else(|| Problem::format(&*at, "a picture is carried as strict base64"))?;
        if data.len() as u64 != size || c600_digest::sha256_hex(&data) != *sha256 {
            return Err(Problem::format(at, "this is not the picture that the notebook's cell names"));
        }
        pictures.insert(name, data);
    }
    fields.finish()?;
    Ok(Carried { name, text, pictures })
}

/// The name in the log of the document `given`, which none in `names` has.
fn file_name(given: &str, names: &BTreeSet<String>) -> Option<String> {
    let own = given.rsplit(['/', '\\']).next()?;
    // A document without a file has no end.
    let end = own.len().checked_sub(SUFFIX.len()).filter(|&end| own.is_char_boundary(end));
    let (stem, end) = match end.map(|end| own.split_at(end)) {
        Some((stem, end)) if end.eq_ignore_ascii_case(SUFFIX) => (stem, end),
        _ => (own, SUFFIX),
    };
    let numbered = (2u64..).map(|n| format!("{stem}-{n}{end}"));
    let name = std::iter::once(format!("{stem}{end}")).chain(numbered).find(|name| !names.contains(&name_key(name)))?;
    pictures_folder(&name).map(|_| name)
}

fn no_room() -> String {
    format!("the log has no room for it: a log has up to {} MB", RECORD_DECODED >> 20)
}

fn extension(notebooks: Vec<Value>) -> Extension {
    let value = object(vec![("version", Value::Int(VERSION)), ("notebooks", Value::Array(notebooks))]);
    Extension { name: NAME.to_owned(), required: false, value }
}

fn entry(name: &str, text: &str, pictures: Vec<Value>) -> Value {
    let sha256 = Value::String(c600_digest::sha256_hex(text.as_bytes()));
    let (name, text) = (Value::String(name.to_owned()), Value::String(text.to_owned()));
    object(vec![("name", name), ("text", text), ("sha256", sha256), ("pictures", Value::Array(pictures))])
}

fn carried(name: &str, data: String) -> Value {
    object(vec![("name", Value::String(name.to_owned())), ("data", Value::String(data))])
}
