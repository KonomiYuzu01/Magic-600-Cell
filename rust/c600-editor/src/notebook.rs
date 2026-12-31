//! The notebook (ADR-D01.59; package P7-H1): text, script cells with their results and pictures from top to bottom, its file
//! and its edits. This is data only. Nothing here reads a file, and nothing here runs a script or can: a [`CellResult`] is
//! what a run that somebody else made gave, and it says the step at which it was computed.
//!
//! - **The file** is `600-cell-notebook-1`, [`SUFFIX`]: UTF-8 with LF, one JSON object, the members in one fixed order and
//!   each cell on a line of its own, so that two versions can be compared as text. Cell `n` is on line `n + 1`.
//!
//!   ```json
//!   {"format":"600-cell-notebook-1","title":"Second ring","cells":[
//!   {"id":"a1","kind":"text","text":"What I try today: …"},
//!   {"id":"b7","kind":"script","module":"ring-count","text":"…","result":{"text":"14","value":"<digest>","step":1204,
//!    "state":"<digest>","source":"<digest>","run":"<id>"}},
//!   {"id":"c2","kind":"picture","name":"ring.png","sha256":"…","bytes":48211,"caption":"after step 1204"}
//!   ],"unknown":{}}
//!   ```
//!
//!   (`result` is on the line of its cell in the file.) A script cell that never ran has no `result`.
//! - **Reading and writing.** [`write`] gives a file that this program wrote back byte for byte. A file of another build may
//!   have spaces, line feeds and an order of its own, which a save makes ours. What this build does not know stays: members
//!   of the notebook, of a cell and of a result, after the known ones and in their order ([`Member`]), and whole cells of
//!   an unknown kind ([`Body::Other`]). Their values are kept as they are written, numbers and escapes too. A later build of
//!   the same format adds its members after the known ones, so its files come back byte for byte here too.
//! - **Refusals.** [`read`] takes a file whole or not at all, and a [`Problem`] names the cell, the line and what is wrong. As
//!   for a script (LG1.3), a carriage return outside a text and a byte-order mark are refused.
//! - **A [`Notebook`] is always one that can be written and read again**: its cells are changed by [`apply`] only, which
//!   checks what [`read`] checks and changes nothing when it refuses. Each edit gives the one that takes it back.
//! - **Pictures** are files in the folder `<stem>.files` beside the notebook ([`pictures_folder`]), and the notebook has only
//!   their names, digests and sizes. A name is that of one file in that folder, on Windows too ([`plain_name`]).

use std::collections::hash_map::RandomState;
use std::collections::BTreeSet;
use std::fmt;
use std::hash::{BuildHasher, Hasher};

use c600_syntax::sha256_hex;

/// The file's `format`.
pub const FORMAT: &str = "600-cell-notebook-1";
/// What the names of later forms begin with too.
const FORMATS: &str = "600-cell-notebook-";
/// The end of a notebook's file name.
pub const SUFFIX: &str = ".6nb";
/// The end of the name of the folder with its pictures.
pub const FOLDER_SUFFIX: &str = ".files";
/// The most cells.
pub const MAX_CELLS: usize = 1_000;
/// The most bytes of a cell, as its line in the file without the comma after it.
pub const MAX_CELL_BYTES: usize = 1 << 20;
/// The most bytes of the file, without the pictures.
pub const MAX_BYTES: usize = 16 << 20;
/// The most picture cells.
pub const MAX_PICTURES: usize = 64;
/// The most bytes of a picture.
pub const MAX_PICTURE_BYTES: u64 = 16 << 20;
/// The most bytes of a file's name.
pub const MAX_NAME_BYTES: usize = 255;
/// The deepest nesting of lists and objects.
pub const MAX_DEPTH: usize = 64;
/// The largest number of a step or a size: the largest whole number that every reader of JSON keeps.
pub const MAX_NUMBER: u64 = 9_007_199_254_740_991;
/// The files that this program takes as pictures, by the ends of their names in lower case.
const PICTURES: [&str; 5] = [".png", ".jpg", ".jpeg", ".webp", ".bmp"];

/// Why a file is no notebook that can be read, or why an edit was not made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// The cell, counted from 1, where it is one cell's.
    pub cell: Option<usize>,
    /// The line of the file, counted from 1; for an edit, the line on which [`write`] puts the cell. What is the matter with
    /// the whole notebook is on line 1.
    pub line: usize,
    /// A part of a sentence for the solver. It quotes only names, and never more of them than a name may have.
    pub why: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.cell {
            Some(cell) => write!(f, "cell {cell}, line {}: {}", self.line, self.why),
            None => write!(f, "line {}: {}", self.line, self.why),
        }
    }
}

impl std::error::Error for Problem {}

/// A member that this build does not know: its name, and its value as JSON without the spaces between its parts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    name: String,
    value: String,
}

impl Member {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn value(&self) -> &str {
        &self.value
    }
}

/// What a run of a script cell gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CellResult {
    /// The result as the solver reads it.
    pub text: String,
    /// The digest of the value.
    pub value: String,
    /// The step of the solve at which it was computed.
    pub step: u64,
    /// The digest of the state at that step.
    pub state: String,
    /// The digest of the text that ran.
    pub source: String,
    /// The run.
    pub run: String,
    pub extra: Vec<Member>,
}

/// One cell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cell {
    /// What names it in this notebook and in an edit. No other cell has it.
    pub id: String,
    pub body: Body,
    pub extra: Vec<Member>,
}

/// What a cell is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Body {
    Text {
        text: String,
    },
    Script {
        module: String,
        text: String,
        result: Option<CellResult>,
    },
    /// A picture in the notebook's folder. Whether its file is there is not known here.
    Picture {
        name: String,
        sha256: String,
        bytes: u64,
        caption: String,
    },
    /// A kind that this build does not know, with all it has in [`Cell::extra`].
    Other {
        kind: String,
    },
}

impl Cell {
    /// The `kind` in the file.
    pub fn kind(&self) -> &str {
        match &self.body {
            Body::Text { .. } => "text",
            Body::Script { .. } => "script",
            Body::Picture { .. } => "picture",
            Body::Other { kind } => kind,
        }
    }

    /// Whether the cell has a result and it is one of the text that stands in it now. Any other result is an older one. This
    /// says nothing of the step: whoever knows where the solve stands compares [`CellResult::step`] and
    /// [`CellResult::state`] with it.
    pub fn result_is_of_its_text(&self) -> bool {
        match &self.body {
            Body::Script { text, result: Some(result), .. } => result.source == sha256_hex(text.as_bytes()),
            _ => false,
        }
    }

    /// The names that this build knows in a cell of this kind.
    fn known(&self) -> &'static [&'static str] {
        match self.body {
            Body::Text { .. } => &["id", "kind", "text"],
            Body::Script { .. } => &["id", "kind", "module", "text", "result"],
            Body::Picture { .. } => &["id", "kind", "name", "sha256", "bytes", "caption"],
            Body::Other { .. } => &["id", "kind"],
        }
    }
}

/// A notebook that can be written and read again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notebook {
    title: String,
    cells: Vec<Cell>,
    /// The value of the member `unknown`, which this build writes as `{}`.
    unknown: String,
    extra: Vec<Member>,
    /// The bytes of each cell's line, and of the file.
    sizes: Vec<usize>,
    size: usize,
}

/// An edit of a notebook, as [`apply`] makes it. Cells are named by their ids, and places in the list are counted from 0.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    Title {
        title: String,
    },
    /// Puts `cell` before the one that is at `at`, or at the end.
    Insert {
        at: usize,
        cell: Cell,
    },
    Remove {
        cell: String,
    },
    /// Takes the cell out and puts it at `to` in the list of the others.
    Move {
        cell: String,
        to: usize,
    },
    /// Puts `text` in the place of the bytes `start..end` of a text or script cell's text. Both are on the bounds of
    /// characters, as in a [`SourceRange`](crate::SourceRange). A result stays, and is an older one from then on.
    Text {
        cell: String,
        start: usize,
        end: usize,
        text: String,
    },
    /// Makes a text cell a script cell, or the other way. The text stays. A text cell has no result, so the one of the script
    /// goes, and only the edit that takes this back has it.
    Kind {
        cell: String,
        to: Kind,
    },
    /// Names a script cell's module.
    Module {
        cell: String,
        module: String,
    },
    /// Gives a script cell the result of a run, or none.
    Result {
        cell: String,
        result: Option<CellResult>,
    },
    Caption {
        cell: String,
        caption: String,
    },
}

/// What [`Edit::Kind`] makes of a cell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    /// `result` is for an edit that takes another one back.
    Script {
        module: String,
        result: Option<CellResult>,
    },
}

impl Notebook {
    /// A notebook without cells.
    pub fn new(title: &str) -> Result<Notebook, Problem> {
        let mut notebook = Notebook {
            title: title.to_owned(),
            cells: Vec::new(),
            unknown: "{}".to_owned(),
            extra: Vec::new(),
            sizes: Vec::new(),
            size: 0,
        };
        notebook.measure().map_err(|why| Problem { cell: None, line: 1, why })?;
        Ok(notebook)
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn cells(&self) -> &[Cell] {
        &self.cells
    }

    /// The members that this build does not know.
    pub fn extra(&self) -> &[Member] {
        &self.extra
    }

    /// The bytes of its file.
    pub fn size(&self) -> usize {
        self.size
    }

    /// The place of the cell `id`, counted from 0.
    pub fn place(&self, id: &str) -> Option<usize> {
        self.cells.iter().position(|cell| cell.id == id)
    }

    /// An id for a new cell. It is made by chance and not by counting, so that a cell that was removed while its script ran
    /// never leaves its result to another one.
    pub fn fresh_id(&self) -> String {
        loop {
            let id = format!("{:08x}", RandomState::new().build_hasher().finish() as u32);
            if self.place(&id).is_none() {
                return id;
            }
        }
    }

    /// Everything around the cells: the first line, and the last one.
    fn frame(&self) -> (String, String) {
        let mut head = String::from("{\"format\":");
        write_string(FORMAT, &mut head);
        head.push_str(",\"title\":");
        write_string(&self.title, &mut head);
        head.push_str(",\"cells\":[\n");
        let mut foot = format!("],\"unknown\":{}", self.unknown);
        write_members(&self.extra, &mut foot);
        foot.push_str("}\n");
        (head, foot)
    }

    /// Takes the size of the file from those of the cells, and refuses one that is too large.
    fn measure(&mut self) -> Result<(), String> {
        let (head, foot) = self.frame();
        // Each cell has a line feed, and all but the last one a comma.
        let lines = self.sizes.iter().sum::<usize>() + (2 * self.sizes.len()).saturating_sub(1);
        let size = head.len() + lines + foot.len();
        if size > MAX_BYTES {
            return Err(too_large());
        }
        self.size = size;
        Ok(())
    }

    /// Whether `cell` can stand in the notebook in the place of the one at `instead`, or as a new one, and the bytes of its
    /// line.
    fn fits(&self, cell: &Cell, instead: Option<usize>) -> Result<usize, String> {
        let others = || self.cells.iter().enumerate().filter(|(n, _)| Some(*n) != instead);
        if cell.id.is_empty() {
            return Err("its id is empty".to_owned());
        }
        if let Some((n, _)) = others().find(|(_, other)| other.id == cell.id) {
            return Err(format!("cell {} has the same id", n + 1));
        }
        let size = cell_size(cell)?;
        let Body::Picture { name, sha256, bytes, .. } = &cell.body else { return Ok(size) };
        let mut pictures = 1;
        for (n, other) in others() {
            let Body::Picture { name: had, sha256: is, bytes: of, .. } = &other.body else { continue };
            pictures += 1;
            if same_name(name, had) && (name, sha256, bytes) != (had, is, of) {
                return Err(format!("cell {} has another picture whose file has the same name", n + 1));
            }
        }
        if pictures > MAX_PICTURES {
            return Err(format!("a notebook holds up to {MAX_PICTURES} pictures"));
        }
        Ok(size)
    }
}

/// The file of a notebook.
pub fn write(notebook: &Notebook) -> Vec<u8> {
    let (mut out, foot) = notebook.frame();
    out.reserve(notebook.size.saturating_sub(out.len()));
    for (n, cell) in notebook.cells.iter().enumerate() {
        if n > 0 {
            out.push_str(",\n");
        }
        write_cell(cell, &mut out);
    }
    if !notebook.cells.is_empty() {
        out.push('\n');
    }
    out.push_str(&foot);
    out.into_bytes()
}

/// Makes `edit` and gives the edit that takes it back. When it is refused the notebook is as before.
pub fn apply(notebook: &mut Notebook, edit: Edit) -> Result<Edit, Problem> {
    let whole = |why: String| Problem { cell: None, line: 1, why };
    let of = |n: usize, why: String| Problem { cell: Some(n + 1), line: n + 2, why };
    match edit {
        Edit::Title { title } => {
            let had = std::mem::replace(&mut notebook.title, title);
            if let Err(why) = notebook.measure() {
                notebook.title = had;
                return Err(whole(why));
            }
            Ok(Edit::Title { title: had })
        }
        Edit::Insert { at, cell } => {
            if at > notebook.cells.len() {
                return Err(whole(format!("it has {} cells, so none can be put there", notebook.cells.len())));
            }
            if notebook.cells.len() == MAX_CELLS {
                return Err(of(at, too_many()));
            }
            let size = notebook.fits(&cell, None).map_err(|why| of(at, why))?;
            let id = cell.id.clone();
            notebook.cells.insert(at, cell);
            notebook.sizes.insert(at, size);
            if let Err(why) = notebook.measure() {
                notebook.cells.remove(at);
                notebook.sizes.remove(at);
                return Err(of(at, why));
            }
            Ok(Edit::Remove { cell: id })
        }
        Edit::Remove { cell } => {
            let at = notebook.found(&cell)?;
            let cell = notebook.cells.remove(at);
            notebook.sizes.remove(at);
            notebook.measure().expect("a smaller file is not too large");
            Ok(Edit::Insert { at, cell })
        }
        Edit::Move { cell, to } => {
            let from = notebook.found(&cell)?;
            if to >= notebook.cells.len() {
                return Err(of(from, format!("it cannot go there: there are {} cells", notebook.cells.len())));
            }
            let (moved, size) = (notebook.cells.remove(from), notebook.sizes.remove(from));
            notebook.cells.insert(to, moved);
            notebook.sizes.insert(to, size);
            Ok(Edit::Move { cell, to: from })
        }
        Edit::Text { cell: id, start, end, text } => notebook.change(&id, |cell| {
            let (Body::Text { text: had } | Body::Script { text: had, .. }) = &mut cell.body else {
                return Err("it has no text".to_owned());
            };
            if start > end || !had.is_char_boundary(start) || !had.is_char_boundary(end) {
                return Err("the place of the change is not in its text".to_owned());
            }
            let before = had[start..end].to_owned();
            had.replace_range(start..end, &text);
            Ok(Edit::Text { cell: id.clone(), start, end: start + text.len(), text: before })
        }),
        Edit::Kind { cell: id, to } => notebook.change(&id, |cell| {
            let (text, back) = match &mut cell.body {
                Body::Text { text } => (std::mem::take(text), Kind::Text),
                Body::Script { module, text, result } => {
                    (std::mem::take(text), Kind::Script { module: std::mem::take(module), result: result.take() })
                }
                _ => return Err("only text and scripts change into each other".to_owned()),
            };
            cell.body = match to {
                Kind::Text => Body::Text { text },
                Kind::Script { module, result } => Body::Script { module, text, result },
            };
            Ok(Edit::Kind { cell: id.clone(), to: back })
        }),
        Edit::Module { cell: id, module } => notebook.change(&id, |cell| {
            let Body::Script { module: had, .. } = &mut cell.body else { return Err("it is no script".to_owned()) };
            Ok(Edit::Module { cell: id.clone(), module: std::mem::replace(had, module) })
        }),
        Edit::Result { cell: id, result } => notebook.change(&id, |cell| {
            let Body::Script { result: had, .. } = &mut cell.body else {
                return Err("it is no script, so it has no result".to_owned());
            };
            Ok(Edit::Result { cell: id.clone(), result: std::mem::replace(had, result) })
        }),
        Edit::Caption { cell: id, caption } => notebook.change(&id, |cell| {
            let Body::Picture { caption: had, .. } = &mut cell.body else { return Err("it is no picture".to_owned()) };
            Ok(Edit::Caption { cell: id.clone(), caption: std::mem::replace(had, caption) })
        }),
    }
}

impl Notebook {
    fn found(&self, id: &str) -> Result<usize, Problem> {
        self.place(id).ok_or_else(|| Problem { cell: None, line: 1, why: "the cell is not there any more".to_owned() })
    }

    /// Changes the cell `id` by `with`, whole or not at all.
    fn change(&mut self, id: &str, with: impl FnOnce(&mut Cell) -> Result<Edit, String>) -> Result<Edit, Problem> {
        let n = self.found(id)?;
        let wrong = |why: String| Problem { cell: Some(n + 1), line: n + 2, why };
        let mut cell = self.cells[n].clone();
        let back = with(&mut cell).map_err(wrong)?;
        let size = self.fits(&cell, Some(n)).map_err(wrong)?;
        let (had, was) = (std::mem::replace(&mut self.cells[n], cell), std::mem::replace(&mut self.sizes[n], size));
        if let Err(why) = self.measure() {
            (self.cells[n], self.sizes[n]) = (had, was);
            return Err(wrong(why));
        }
        Ok(back)
    }
}

/// What is wrong with a cell by itself, or the bytes of its line.
fn cell_size(cell: &Cell) -> Result<usize, String> {
    distinct(cell.known(), &cell.extra)?;
    match &cell.body {
        Body::Text { .. } => {}
        Body::Script { result, .. } => {
            if let Some(result) = result {
                distinct(&RESULT, &result.extra)?;
                for (name, digest) in [("value", &result.value), ("state", &result.state), ("source", &result.source)] {
                    if !is_sha256(digest) {
                        return Err(no_digest(name));
                    }
                }
                if result.step > MAX_NUMBER {
                    return Err(no_number("step"));
                }
            }
        }
        Body::Picture { name, sha256, bytes, .. } => {
            plain_name(name).map_err(|why| format!("the name of its picture {why}"))?;
            if !is_sha256(sha256) {
                return Err(no_digest("sha256"));
            }
            if *bytes > MAX_PICTURE_BYTES {
                return Err(format!("its picture has more than {} MB", MAX_PICTURE_BYTES >> 20));
            }
        }
        Body::Other { kind } => {
            if ["text", "script", "picture"].contains(&kind.as_str()) {
                return Err("its kind is a known one".to_owned());
            }
        }
    }
    let mut line = String::new();
    write_cell(cell, &mut line);
    if line.len() > MAX_CELL_BYTES {
        return Err(format!("it has more than {} MB", MAX_CELL_BYTES >> 20));
    }
    Ok(line.len())
}

/// The names that this build knows in a result.
const RESULT: [&str; 6] = ["text", "value", "step", "state", "source", "run"];

/// Refuses unknown members with the name of a known one or of each other: the file would have the name twice.
fn distinct(known: &[&str], extra: &[Member]) -> Result<(), String> {
    let mut names: BTreeSet<&str> = known.iter().copied().collect();
    match extra.iter().find(|member| !names.insert(&member.name)) {
        None => Ok(()),
        Some(member) => Err(format!("it has a member {} already, which this build does not know", shown(&member.name))),
    }
}

fn too_large() -> String {
    format!("a notebook has up to {} MB without its pictures", MAX_BYTES >> 20)
}

fn too_many() -> String {
    format!("a notebook holds up to {MAX_CELLS} cells")
}

fn no_digest(name: &str) -> String {
    format!("its `{name}` is no SHA-256 digest of 64 small hexadecimal digits")
}

fn no_number(name: &str) -> String {
    format!("its `{name}` is no whole number from 0 to {MAX_NUMBER}")
}

fn is_sha256(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// A name in a sentence, cut when it is long.
fn shown(name: &str) -> String {
    let short: String = name.chars().filter(|c| !c.is_control()).take(40).collect();
    if short.len() == name.len() {
        format!("`{short}`")
    } else {
        format!("`{short}…`")
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Names of files

/// Whether `name` is that of one file in one folder on every system, or what is the matter with it, as in "the name … has a
/// slash". It never leads anywhere else: no separator, drive or stream, no `..`, no name of a device (`NUL.png` is one on
/// Windows), and no dot or blank at the end, which Windows leaves out. That the file is no link only the file system says.
pub fn plain_name(name: &str) -> Result<(), &'static str> {
    if name.is_empty() {
        return Err("is empty");
    }
    if name.len() > MAX_NAME_BYTES {
        return Err("has more than 255 bytes");
    }
    if name.contains(['/', '\\']) {
        return Err("has a slash");
    }
    if name.contains([':', '*', '?', '"', '<', '>', '|']) || name.chars().any(char::is_control) {
        return Err("has a character that no file name may have");
    }
    if name.ends_with(['.', ' ']) {
        return Err("ends with a dot or a blank");
    }
    // Windows reads a device in the part before the first dot, whatever follows it.
    let stem = name.split('.').next().unwrap_or_default().trim_end_matches(' ').to_uppercase();
    let numbered = ["COM", "LPT"].iter().find_map(|device| stem.strip_prefix(device));
    let one_digit = |rest: &str| {
        let mut rest = rest.chars();
        matches!((rest.next(), rest.next()), (Some('0'..='9' | '¹' | '²' | '³'), None))
    };
    let named = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$", "CLOCK$"].contains(&stem.as_str());
    if named || numbered.is_some_and(one_digit) {
        return Err("is that of a device on Windows");
    }
    Ok(())
}

/// Whether two names may lead to one file: Windows keeps the case of a name and does not look at it. This takes some names
/// for the same that Windows keeps apart, and none the other way.
pub fn same_name(one: &str, other: &str) -> bool {
    let folded = |name: &str| -> String {
        name.chars().flat_map(char::to_uppercase).collect::<String>().chars().flat_map(char::to_lowercase).collect()
    };
    one == other || folded(one) == folded(other)
}

/// Whether `name` is one that this program gives a picture's file: a plain name with the end of a picture. A notebook of
/// another build may name others; no file of theirs is to be written or shown, since a file with any end can be a program.
pub fn picture_name(name: &str) -> bool {
    let name_end = name.rfind('.').map(|dot| name[dot..].to_lowercase());
    plain_name(name).is_ok() && name_end.is_some_and(|end| PICTURES.contains(&end.as_str()))
}

/// The name of the folder that has the pictures of the notebook whose file is called `file`: `ring.files` for `ring.6nb`.
/// `None` when that is no notebook's name.
pub fn pictures_folder(file: &str) -> Option<String> {
    let stem = file.len().checked_sub(SUFFIX.len()).filter(|&stem| stem > 0 && file.is_char_boundary(stem))?;
    let folder = format!("{}{FOLDER_SUFFIX}", &file[..stem]);
    let is = file[stem..].eq_ignore_ascii_case(SUFFIX) && plain_name(file).is_ok() && plain_name(&folder).is_ok();
    is.then_some(folder)
}

// ---------------------------------------------------------------------------------------------------------------
// Writing

fn write_cell(cell: &Cell, out: &mut String) {
    out.push_str("{\"id\":");
    write_string(&cell.id, out);
    out.push_str(",\"kind\":");
    write_string(cell.kind(), out);
    let member = |name: &str, value: &str, out: &mut String| {
        out.push_str(name);
        write_string(value, out);
    };
    match &cell.body {
        Body::Text { text } => member(",\"text\":", text, out),
        Body::Script { module, text, result } => {
            member(",\"module\":", module, out);
            member(",\"text\":", text, out);
            if let Some(result) = result {
                member(",\"result\":{\"text\":", &result.text, out);
                member(",\"value\":", &result.value, out);
                out.push_str(&format!(",\"step\":{}", result.step));
                member(",\"state\":", &result.state, out);
                member(",\"source\":", &result.source, out);
                member(",\"run\":", &result.run, out);
                write_members(&result.extra, out);
                out.push('}');
            }
        }
        Body::Picture { name, sha256, bytes, caption } => {
            member(",\"name\":", name, out);
            member(",\"sha256\":", sha256, out);
            out.push_str(&format!(",\"bytes\":{bytes}"));
            member(",\"caption\":", caption, out);
        }
        Body::Other { .. } => {}
    }
    write_members(&cell.extra, out);
    out.push('}');
}

fn write_members(members: &[Member], out: &mut String) {
    for member in members {
        out.push(',');
        write_string(&member.name, out);
        out.push(':');
        out.push_str(&member.value);
    }
}

/// A text as JSON: escapes only where JSON asks for one, so that a comparison shows what the solver wrote.
fn write_string(text: &str, out: &mut String) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

// ---------------------------------------------------------------------------------------------------------------
// Reading

/// Reads a notebook's file, whole or not at all.
pub fn read(bytes: &[u8]) -> Result<Notebook, Problem> {
    let line = |at: usize| 1 + bytes[..at].iter().filter(|&&b| b == b'\n').count();
    let told = |fault: Fault| Problem { cell: fault.cell, line: line(fault.at), why: fault.why };
    if bytes.len() > MAX_BYTES {
        return Err(told(Fault { at: MAX_BYTES, cell: None, why: too_large() }));
    }
    if bytes.starts_with(b"\xef\xbb\xbf") {
        let why = "the file begins with a byte-order mark; save it as UTF-8 without one".to_owned();
        return Err(told(Fault { at: 0, cell: None, why }));
    }
    // What is not UTF-8 ends the text there, so that the reader says in which cell that is.
    let (text, whole) = match std::str::from_utf8(bytes) {
        Ok(text) => (text, true),
        Err(error) => (std::str::from_utf8(&bytes[..error.valid_up_to()]).unwrap_or_default(), false),
    };
    let mut reader = Reader { text, at: 0, cell: None };
    let parts = reader.file().and_then(|parts| match whole {
        true => Ok(parts),
        false => Err(Fault { at: text.len(), cell: None, why: String::new() }),
    });
    let parts = parts.map_err(|fault| {
        let why = if !whole && fault.at == text.len() { "the text is not UTF-8".to_owned() } else { fault.why };
        told(Fault { why, ..fault })
    })?;
    notebook(text, parts).map_err(told)
}

/// Why the reading ended, and at which byte.
struct Fault {
    at: usize,
    cell: Option<usize>,
    why: String,
}

/// A part of the text: a value whose grammar was looked at.
#[derive(Clone, Copy)]
struct Span {
    start: usize,
    end: usize,
}

/// The members of an object in their order.
type Members = Vec<(String, Span)>;

/// The members of the file but `cells`, and the first cells of that one, one more than there may be.
type Parts = (Members, Option<Vec<Span>>);

/// Reads JSON and builds nothing of what it passes: the values are looked at where they are asked for.
struct Reader<'a> {
    text: &'a str,
    at: usize,
    cell: Option<usize>,
}

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    fn fault<T>(&self, why: &str) -> Result<T, Fault> {
        let why = if self.at >= self.text.len() { "the file ends before the notebook does" } else { why };
        Err(Fault { at: self.at.min(self.text.len()), cell: self.cell, why: why.to_owned() })
    }

    fn space(&mut self) -> Result<(), Fault> {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n')) {
            self.at += 1;
        }
        match self.peek() {
            Some(b'\r') => self.fault("the line ends with a carriage return; save the file with LF alone"),
            _ => Ok(()),
        }
    }

    fn expect(&mut self, byte: u8, why: &str) -> Result<(), Fault> {
        if self.peek() != Some(byte) {
            return self.fault(why);
        }
        self.at += 1;
        Ok(())
    }

    /// The whole file.
    fn file(&mut self) -> Result<Parts, Fault> {
        self.space()?;
        let mut cells = None;
        let members = self.object(&mut |reader, name| {
            if name != "cells" || reader.peek() != Some(b'[') || cells.is_some() {
                return reader.skip(1);
            }
            let (start, mut some) = (reader.at, Vec::new());
            reader.list(&mut |reader, n| {
                reader.cell = Some(n + 1);
                let cell = reader.skip(2)?;
                // The commas and brackets between the cells are of no cell.
                reader.cell = None;
                if some.len() <= MAX_CELLS {
                    some.push(cell);
                }
                Ok(())
            })?;
            cells = Some(some);
            Ok(Span { start, end: reader.at })
        })?;
        self.space()?;
        if self.at != self.text.len() {
            return self.fault("something follows the notebook");
        }
        Ok((members, cells))
    }

    /// An object whose values `value` reads, each from its first byte.
    fn object(&mut self, value: &mut dyn FnMut(&mut Self, &str) -> Result<Span, Fault>) -> Result<Members, Fault> {
        self.expect(b'{', "an object `{…}` is needed here")?;
        let (mut members, mut names) = (Members::new(), BTreeSet::new());
        self.space()?;
        if self.peek() == Some(b'}') {
            self.at += 1;
            return Ok(members);
        }
        loop {
            self.space()?;
            let start = self.at;
            let span = self.string()?;
            let Some(name) = decode(&self.text[span.start..span.end]) else {
                self.at = start;
                return self.fault("a member's name is no text");
            };
            if !names.insert(name.clone()) {
                self.at = start;
                return self.fault(&format!("the member {} is there twice", shown(&name)));
            }
            self.space()?;
            self.expect(b':', "a `:` is needed here")?;
            self.space()?;
            let span = value(self, &name)?;
            members.push((name, span));
            self.space()?;
            match self.peek() {
                Some(b',') => self.at += 1,
                Some(b'}') => {
                    self.at += 1;
                    return Ok(members);
                }
                _ => return self.fault("a `,` or a `}` is needed here"),
            }
        }
    }

    /// A list whose values `value` reads with their numbers from 0, each from its first byte.
    fn list(&mut self, value: &mut dyn FnMut(&mut Self, usize) -> Result<(), Fault>) -> Result<(), Fault> {
        self.expect(b'[', "a list `[…]` is needed here")?;
        self.space()?;
        if self.peek() == Some(b']') {
            self.at += 1;
            return Ok(());
        }
        for n in 0.. {
            self.space()?;
            value(self, n)?;
            self.space()?;
            match self.peek() {
                Some(b',') => self.at += 1,
                Some(b']') => break,
                _ => return self.fault("a `,` or a `]` is needed here"),
            }
        }
        self.at += 1;
        Ok(())
    }

    /// Any value, inside `depth` lists and objects. The names in an object that nobody asks for are not compared.
    fn skip(&mut self, depth: usize) -> Result<Span, Fault> {
        let start = self.at;
        match self.peek() {
            Some(b'"') => drop(self.string()?),
            Some(b'-' | b'0'..=b'9') => self.number()?,
            Some(b'[' | b'{') if depth >= MAX_DEPTH => {
                return self.fault(&format!("the file has more than {MAX_DEPTH} lists and objects inside each other"));
            }
            Some(b'[') => self.list(&mut |reader, _| reader.skip(depth + 1).map(drop))?,
            Some(b'{') => {
                self.at += 1;
                self.space()?;
                if self.peek() == Some(b'}') {
                    self.at += 1;
                    return Ok(Span { start, end: self.at });
                }
                loop {
                    self.space()?;
                    self.string()?;
                    self.space()?;
                    self.expect(b':', "a `:` is needed here")?;
                    self.space()?;
                    self.skip(depth + 1)?;
                    self.space()?;
                    match self.peek() {
                        Some(b',') => self.at += 1,
                        Some(b'}') => break,
                        _ => return self.fault("a `,` or a `}` is needed here"),
                    }
                }
                self.at += 1;
            }
            _ => {
                let rest = &self.text[self.at..];
                match ["null", "true", "false"].iter().find(|word| rest.starts_with(**word)) {
                    Some(word) => self.at += word.len(),
                    None => {
                        // A word that the end cuts is a cut file and no wrong word.
                        if ["null", "true", "false"].iter().any(|word| word.starts_with(rest)) {
                            self.at = self.text.len();
                        }
                        return self.fault("this is no JSON value");
                    }
                }
            }
        }
        Ok(Span { start, end: self.at })
    }

    fn digits(&mut self) -> Result<(), Fault> {
        if !matches!(self.peek(), Some(b'0'..=b'9')) {
            return self.fault("a digit is needed here");
        }
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.at += 1;
        }
        Ok(())
    }

    fn number(&mut self) -> Result<(), Fault> {
        if self.peek() == Some(b'-') {
            self.at += 1;
        }
        if self.peek() == Some(b'0') {
            self.at += 1;
        } else {
            self.digits()?;
        }
        if self.peek() == Some(b'.') {
            self.at += 1;
            self.digits()?;
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.at += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.at += 1;
            }
            self.digits()?;
        }
        Ok(())
    }

    /// A string with its quotes. An escape of half a character is left to [`decode`]: in a value that nobody asks for it is
    /// kept as it is.
    fn string(&mut self) -> Result<Span, Fault> {
        let start = self.at;
        self.expect(b'"', "a text in quotes is needed here")?;
        loop {
            match self.peek() {
                Some(b'"') => {
                    self.at += 1;
                    return Ok(Span { start, end: self.at });
                }
                Some(b'\\') => {
                    self.at += 1;
                    match self.peek() {
                        Some(b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't') => self.at += 1,
                        Some(b'u') => {
                            self.at += 1;
                            for _ in 0..4 {
                                if !self.peek().is_some_and(|b| b.is_ascii_hexdigit()) {
                                    return self.fault("an escape `\\u` has four hexadecimal digits");
                                }
                                self.at += 1;
                            }
                        }
                        _ => return self.fault("this escape is none of JSON's"),
                    }
                }
                Some(0..=0x1f) => return self.fault("a control character stands in a text without its escape"),
                Some(_) => self.at += 1,
                None => return self.fault(""),
            }
        }
    }
}

/// The text of a string of the grammar, or `None` when it has half a character (a lone surrogate).
fn decode(string: &str) -> Option<String> {
    let mut out = String::with_capacity(string.len());
    let mut rest = string.get(1..string.len() - 1)?;
    let unit = |rest: &str| u16::from_str_radix(rest.get(..4)?, 16).ok();
    while let Some(at) = rest.find('\\') {
        out.push_str(&rest[..at]);
        let escape = rest.as_bytes()[at + 1];
        rest = &rest[at + 2..];
        out.push(match escape {
            b'b' => '\u{8}',
            b'f' => '\u{c}',
            b'n' => '\n',
            b'r' => '\r',
            b't' => '\t',
            b'u' => {
                let first = unit(rest)?;
                rest = &rest[4..];
                let mut units = vec![first];
                if (0xd800..0xdc00).contains(&first) {
                    rest = rest.strip_prefix("\\u")?;
                    units.push(unit(rest)?);
                    rest = &rest[4..];
                }
                char::decode_utf16(units).next()?.ok()?
            }
            same => same as char,
        });
    }
    out.push_str(rest);
    Some(out)
}

/// A value without the spaces and line feeds between its parts.
fn compact(value: &str) -> String {
    let (mut out, mut quoted, mut escaped) = (String::with_capacity(value.len()), false, false);
    for c in value.chars() {
        if quoted {
            quoted = c != '"' || escaped;
            escaped = c == '\\' && !escaped;
        } else if matches!(c, ' ' | '\t' | '\n') {
            continue;
        } else {
            quoted = c == '"';
        }
        out.push(c);
    }
    out
}

/// The members of one object, taken out by their names.
struct Fields<'a> {
    text: &'a str,
    /// Where the object begins.
    at: usize,
    cell: Option<usize>,
    members: Members,
}

impl<'a> Fields<'a> {
    fn of(text: &'a str, span: Span, cell: Option<usize>, what: &str) -> Result<Fields<'a>, Fault> {
        let mut reader = Reader { text, at: span.start, cell };
        if reader.peek() != Some(b'{') {
            return reader.fault(&format!("{what} is an object `{{…}}`"));
        }
        let members = reader.object(&mut |reader, _| reader.skip(1))?;
        Ok(Fields { text, at: span.start, cell, members })
    }

    fn wrong<T>(&self, at: usize, why: String) -> Result<T, Fault> {
        Err(Fault { at, cell: self.cell, why })
    }

    fn optional(&mut self, name: &str) -> Option<Span> {
        let n = self.members.iter().position(|(had, _)| had == name)?;
        Some(self.members.remove(n).1)
    }

    fn take(&mut self, name: &str) -> Result<Span, Fault> {
        self.optional(name).map_or_else(|| self.wrong(self.at, format!("it has no `{name}`")), Ok)
    }

    fn string(&mut self, name: &str) -> Result<String, Fault> {
        let span = self.take(name)?;
        let value = &self.text[span.start..span.end];
        let text = if value.starts_with('"') { decode(value) } else { None };
        text.map_or_else(|| self.wrong(span.start, format!("its `{name}` is no text")), Ok)
    }

    fn number(&mut self, name: &str) -> Result<u64, Fault> {
        let span = self.take(name)?;
        let number = self.text[span.start..span.end].parse().ok().filter(|&number| number <= MAX_NUMBER);
        number.map_or_else(|| self.wrong(span.start, no_number(name)), Ok)
    }

    fn digest(&mut self, name: &str) -> Result<String, Fault> {
        let at = self.members.iter().find(|(had, _)| had == name).map_or(self.at, |(_, span)| span.start);
        let digest = self.string(name)?;
        if is_sha256(&digest) {
            return Ok(digest);
        }
        self.wrong(at, no_digest(name))
    }

    /// What nobody took.
    fn rest(self) -> Vec<Member> {
        let value = |span: Span| compact(&self.text[span.start..span.end]);
        self.members.iter().map(|(name, span)| Member { name: name.clone(), value: value(*span) }).collect()
    }
}

/// The notebook of a file whose grammar holds.
fn notebook(text: &str, (members, cells): Parts) -> Result<Notebook, Fault> {
    let mut fields = Fields { text, at: 0, cell: None, members };
    let at = fields.members.iter().find(|(name, _)| name == "format").map_or(0, |(_, span)| span.start);
    let format = fields.string("format").unwrap_or_default();
    if format != FORMAT {
        // A later form may have other cells, so nothing else is looked at.
        let later = format.strip_prefix(FORMATS).and_then(|number| number.parse::<u32>().ok()).filter(|&n| n > 1);
        return fields.wrong(
            at,
            match later {
                Some(n) => format!("a later version of the program wrote this notebook ({FORMATS}{n})"),
                None => format!("this is no notebook: its `format` is not {FORMAT}"),
            },
        );
    }
    let title = fields.string("title")?;
    let list = fields.take("cells")?;
    let Some(cells) = cells else { return fields.wrong(list.start, "its `cells` are no list".to_owned()) };
    let unknown = fields.optional("unknown").map_or("{}".to_owned(), |span| compact(&text[span.start..span.end]));
    let mut notebook = Notebook {
        title,
        cells: Vec::with_capacity(cells.len()),
        unknown,
        extra: fields.rest(),
        sizes: Vec::with_capacity(cells.len()),
        size: 0,
    };
    for (n, span) in cells.into_iter().enumerate() {
        let wrong = |why: String| Fault { at: span.start, cell: Some(n + 1), why };
        if n == MAX_CELLS {
            return Err(wrong(too_many()));
        }
        let cell = read_cell(text, span, n)?;
        let size = notebook.fits(&cell, None).map_err(wrong)?;
        notebook.cells.push(cell);
        notebook.sizes.push(size);
    }
    // Only a file that lacks members which this build writes gets longer here.
    notebook.measure().map_err(|why| Fault { at: 0, cell: None, why })?;
    Ok(notebook)
}

fn read_cell(text: &str, span: Span, n: usize) -> Result<Cell, Fault> {
    let mut fields = Fields::of(text, span, Some(n + 1), "a cell")?;
    let id = fields.string("id")?;
    let kind = fields.string("kind")?;
    let body = match kind.as_str() {
        "text" => Body::Text { text: fields.string("text")? },
        "script" => Body::Script {
            module: fields.string("module")?,
            text: fields.string("text")?,
            result: match fields.optional("result") {
                Some(result) if &text[result.start..result.end] != "null" => Some(read_result(text, result, n)?),
                _ => None,
            },
        },
        "picture" => Body::Picture {
            name: fields.string("name")?,
            sha256: fields.digest("sha256")?,
            bytes: fields.number("bytes")?,
            caption: fields.string("caption")?,
        },
        _ => Body::Other { kind },
    };
    Ok(Cell { id, body, extra: fields.rest() })
}

fn read_result(text: &str, span: Span, n: usize) -> Result<CellResult, Fault> {
    let mut fields = Fields::of(text, span, Some(n + 1), "a result")?;
    Ok(CellResult {
        text: fields.string("text")?,
        value: fields.digest("value")?,
        step: fields.number("step")?,
        state: fields.digest("state")?,
        source: fields.digest("source")?,
        run: fields.string("run")?,
        extra: fields.rest(),
    })
}
