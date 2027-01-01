//! A copy in the place of the shipped module that it was made from (K2's package C3b): what its kept line says, whether it
//! fits the program as it is now, and what changes with it. A module that the solver wrote from nothing is kept as well
//! (P7-H2): its line is itself alone ([`Kept::own`]), it takes no module's place, and other scripts import it. The bytes
//! come from the archive in the overlay's folder (`c600-overlay`), which checks their digests and knows nothing of modules;
//! this file opens none.
//!
//! - [`Kept`] is the line of a copy read back whole: each record with its text, nearest first. There is none of a line that
//!   [`Document::lineage`] does not verify, so class, origin and parents are the host's record and never the text's word.
//! - [`Kept::fits`] is asked at every start and before every preview, against the modules that this program ships. A copy
//!   of a module that has another text by now ([`Kept::outdated`]) is used while it fits, and stays readable when not.
//! - A copy has no right that the shipped module has not: each of its exports, also one that it adds, reads, shows, changes
//!   and prepares nothing that no export of the shipped module does. [`super::prepare`] refuses the same.
//! - [`exports`] and [`uses`] are what a preview tells beside the entry.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use c600_check::{Row, Summary};
use c600_ir::Effect;
use c600_run::provenance::Pin;
use c600_syntax::ast::{Item, ParsedFile};
use c600_syntax::{lexemes, LexemeKind, Span};

use super::script::fault_alone;
use super::{
    catalogue, check_exports, materialize, parse, prepare, problem, target, Document, Ingress, Managed, Materialized,
    Origin, Problem, Request, Snapshot,
};
use crate::code::{
    DEPENDENCY_MISSING, DIGEST_MISMATCH, IR_REJECTED, NOT_GRANTED, PERSISTENCE_FORMAT, PERSISTENCE_VERSION,
};
use crate::{verify, Identity};

/// Where [`materialize`] puts the text of the module itself.
pub(super) const ROOT: &str = "src/root.6cs";

/// Why a copy is not read or does not take a place: the stable code, and words that name the module and what does not
/// fit. What works instead is the caller's to add.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Misfit {
    pub problem: Problem,
    pub words: String,
}

impl Misfit {
    pub(super) fn new(problem: Problem, words: impl Into<String>) -> Misfit {
        Misfit { problem, words: words.into() }
    }
}

impl fmt::Display for Misfit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.words)
    }
}

/// The verified line of an own module: the module first, then each one that it was copied from, if it is a copy.
#[derive(Clone, Debug)]
pub struct Kept {
    line: Vec<(Origin, Vec<u8>)>,
}

impl Kept {
    /// Reads the records and texts of a line, nearest first, whole or not at all.
    pub fn read<'a>(line: impl IntoIterator<Item = (&'a [u8], &'a [u8])>) -> Result<Kept, Misfit> {
        let mut kept = Kept { line: Vec::new() };
        for (record, text) in line {
            let record = Origin::read(record).map_err(|problem| {
                let why = match problem.code {
                    PERSISTENCE_VERSION => "was written by a later version of the program",
                    _ => "is not one that this program wrote",
                };
                Misfit::new(problem, format!("the record of where the module came from {why}"))
            })?;
            kept.line.push((record, text.to_vec()));
        }
        let Some((first, _)) = kept.line.first() else {
            return Err(Misfit::new(problem(PERSISTENCE_FORMAT, "<origin>"), "a module without a record is not read"));
        };
        let name = &first.key().module;
        kept.with(|doc| doc.lineage()).map_err(|problem| {
            let why = match problem.code {
                DIGEST_MISMATCH => format!("the text of {} is not the one of its record", problem.module),
                _ if catalogue().contains_key(name) => "the program has a module of this name itself".to_owned(),
                _ if first.origin().is_some_and(|origin| target(catalogue(), &origin.module).is_err()) => {
                    format!("the program has no module {} for a copy", first.origin().unwrap().module)
                }
                _ => "its record and the modules that it was copied from do not belong together".to_owned(),
            };
            Misfit::new(problem, format!("{name} is not read: {why}"))
        })?;
        Ok(kept)
    }

    /// The module `source`, which was copied from no other and came by `ingress`, as a line that begins with
    /// [`Origin::new`]. What its imports name is for [`super::shelve`] to judge.
    pub fn own(source: &[u8], ingress: Ingress) -> Result<Kept, Misfit> {
        let record = Origin::new(source, ingress).map_err(|problem| {
            let why =
                fault_alone(source).unwrap_or_else(|| format!("the language check refuses it ({})", problem.code));
            Misfit::new(problem, format!("this text was not saved: {why}"))
        })?;
        let name = record.key().module.clone();
        if catalogue().contains_key(&name) {
            let why = "the program has a module of this name itself; give yours another";
            return Err(Misfit::new(problem(NOT_GRANTED, &name), format!("{name} was not saved: {why}")));
        }
        Ok(Kept { line: vec![(record, source.to_vec())] })
    }

    /// A copy of the shipped module `place`, as this program has it, under the name `id`.
    pub fn of_shipped(place: &str, id: &str) -> Result<Kept, Problem> {
        let bytes = target(catalogue(), place)?.source;
        let record = Origin::shipped(place)?;
        let shipped = Document { current: Snapshot { record: &record, bytes }, parents: &[] };
        Ok(Kept { line: vec![shipped.fork_as(id)?] })
    }

    /// A copy of this one under the name `id`, on the shipped module as it is now.
    pub fn copy(&self, id: &str) -> Result<Kept, Problem> {
        self.renewed()?.forked(id)
    }

    /// This copy with `text` in the place of its own, on the shipped module as it is now. The text says neither the name nor
    /// the origin: it has to begin with the name that the copy has.
    pub fn revised(&self, text: &[u8]) -> Result<Kept, Misfit> {
        let name = &self.line[0].0.key().module;
        let refused = |problem: Problem| {
            let other = parse(text, name).ok().map(|file| file.module.unwrap().name.text).filter(|other| other != name);
            let words = match other {
                Some(other) => format!("a copy keeps its name, and this text is the one of {other} and not of {name}"),
                None => format!("the language check refuses {name} ({})", problem.code),
            };
            Misfit::new(problem, words)
        };
        let mut next = self.renewed().map_err(refused)?;
        next.line[0] = (next.line[0].0.revise(text, Ingress::Local).map_err(refused)?, text.to_vec());
        Ok(next)
    }

    /// The same names, texts and parents, copied anew one after the other from the shipped module as it is now. It is the
    /// same line while that module has the text that the line began with.
    fn renewed(&self) -> Result<Kept, Problem> {
        let first = self.line[0].0.origin().ok_or_else(|| problem(NOT_GRANTED, &self.line[0].0.key().module))?;
        let mut line: Option<Kept> = None;
        for (record, text) in self.line.iter().rev() {
            let name = &record.key().module;
            let mut next = line.map_or_else(|| Kept::of_shipped(&first.module, name), |parent| parent.forked(name))?;
            next.line[0] = (next.line[0].0.revise(text, Ingress::Local)?, text.clone());
            line = Some(next);
        }
        Ok(line.expect("a line has a module"))
    }

    fn forked(mut self, id: &str) -> Result<Kept, Problem> {
        let copy = self.with(|doc| doc.fork_as(id))?;
        self.line.insert(0, copy);
        Ok(self)
    }

    /// The record of each module of the line and its text, nearest first: what [`Kept::read`] takes.
    pub fn line(&self) -> &[(Origin, Vec<u8>)] {
        &self.line
    }

    /// Hands the line to `act` as the document that [`super::prepare`] takes.
    pub fn with<R>(&self, act: impl FnOnce(Document<'_>) -> R) -> R {
        let line: Vec<_> = self.line.iter().map(|(record, bytes)| Snapshot { record, bytes }).collect();
        act(Document { current: line[0], parents: &line[1..] })
    }

    /// Whether the shipped module had another text when the first copy of the line was made.
    pub fn outdated(&self) -> bool {
        let origin = self.line[0].0.origin();
        origin.is_some_and(|key| catalogue().get(&key.module).is_none_or(|row| row.digest != key.source))
    }

    /// Whether the copy, which the entry and the archive name `named`, can take the place of the shipped module `place` in
    /// this program.
    pub fn fits(&self, named: &str, place: &str, contract: Pin, checker: Pin) -> Result<(), Misfit> {
        let (record, source) = &self.line[0];
        let name = &record.key().module;
        if name != named {
            let words = format!("the module that is kept as {named} is {name} by its record");
            return Err(Misfit::new(problem(DIGEST_MISMATCH, name), words));
        }
        target(catalogue(), place).map_err(|problem| {
            let words = match problem.code {
                DEPENDENCY_MISSING => format!("the program has no module {place}"),
                _ => format!("{place} is a module that no copy takes the place of"),
            };
            Misfit::new(problem, words)
        })?;
        if record.origin().is_none_or(|origin| origin.module != place) {
            let words = match record.origin() {
                Some(origin) => format!("{name} is a copy of {} and not of {place}", origin.module),
                None => format!("{name} was not made as a copy of {place}"),
            };
            return Err(Misfit::new(problem(NOT_GRANTED, name), words));
        }
        let refused = |problem: Problem| {
            let entry = problem.entry.as_deref().map_or_else(|| name.clone(), |entry| format!("{entry} of {name}"));
            let words = format!("the language check refuses {entry} ({})", problem.code);
            Misfit::new(problem, words)
        };
        let file = parse(source, name).map_err(refused)?;
        check_exports(catalogue(), place, &file).map_err(|problem| {
            let entry = problem.entry.as_deref().unwrap_or(name);
            let hidden = |item: &Item| matches!(item, Item::Decl(d) if !d.exported);
            let words = match file.items.iter().find(|item| declares(item) == entry && !hidden(item)) {
                None => format!("{place} gives {entry}, and {name} does not"),
                Some(Item::Import(_)) => format!("{name} imports {entry}, and {place} imports nothing"),
                Some(Item::Type(_)) => format!("{name} gives the type {entry}, and {place} does not"),
                Some(Item::Decl(_)) => {
                    format!("{entry} of {name} takes or gives something else than {entry} of {place}")
                }
            };
            Misfit::new(problem, words)
        })?;
        let alone = |root: Document<'_>| prepare(Request { root, managed: &[], active: &[] }, contract, checker);
        let package = self.with(alone).map_err(refused)?.package;
        match excess(place, &package).map_err(refused)? {
            None => Ok(()),
            Some((None, what)) => {
                Err(Misfit::new(problem(NOT_GRANTED, name), format!("{name} {what}, which {place} does not")))
            }
            Some((Some(entry), what)) => {
                let words = format!("{entry} of {name} {what}, which {place} does not");
                Err(Misfit::new(problem(NOT_GRANTED, name).at(&entry), words))
            }
        }
    }
}

/// The name that `item` declares.
fn declares(item: &Item) -> &str {
    match item {
        Item::Import(i) => &i.alias.text,
        Item::Decl(d) => &d.name.text,
        Item::Type(t) => &t.name.text,
    }
}

/// What each export of the module of `package` needs, its calls included, as the language check finds it.
fn needs(package: &Materialized) -> Result<BTreeMap<String, Summary>, Problem> {
    let file = parse(&package.files.entries[ROOT], "<document>")?;
    let module = &file.module.as_ref().unwrap().name.text;
    let closure = verify(&package.manifest, &package.lock, &package.files, &Identity::full())
        .map_err(|refusal| problem(refusal.code, module))?;
    let report = c600_check::check(&closure.program).map_err(|_| problem(IR_REJECTED, module))?;
    let mut all = BTreeMap::new();
    for item in file.items.iter().filter(|item| matches!(item, Item::Decl(d) if d.exported)) {
        let name = declares(item);
        let summary = report.summary(module, name).ok_or_else(|| problem(IR_REJECTED, module).at(name))?;
        all.insert(name.to_owned(), summary.clone());
    }
    Ok(all)
}

/// What `package` would do in the place of `place` that the shipped module does not, with the export that does it; none
/// for a right that the header asks for.
fn excess(place: &str, package: &Materialized) -> Result<Option<(Option<String>, String)>, Problem> {
    let source = target(catalogue(), place)?.source;
    let base = parse(source, place)?;
    let asks = |file: ParsedFile| file.module.unwrap().requires.into_iter().map(|right| right.text);
    let held: BTreeSet<String> = asks(base.clone()).collect();
    if let Some(right) = asks(parse(&package.files.entries[ROOT], "<document>")?).find(|right| !held.contains(right)) {
        return Ok(Some((None, format!("asks for the right {right}"))));
    }
    let shipped = needs(&materialize(&base, source, &[], &BTreeMap::new())?)?;
    let new = |has: &dyn Fn(&Summary) -> bool| !shipped.values().any(has);
    for (entry, needed) in needs(package)? {
        let row = needed.rows.iter().find(|&row| new(&|s| s.rows.contains(row)));
        let effect = needed.effects.iter().find(|&effect| new(&|s| s.effects.contains(effect)));
        let right = needed.capabilities.iter().find(|&right| new(&|s| s.capabilities.contains(right)));
        let what = match (row, effect, right) {
            (Some(Row::Read(name) | Row::RepairList(name) | Row::SetupSearch(name) | Row::Declassified(name)), ..) => {
                format!("reads {name}")
            }
            (Some(Row::Outcome), ..) => "reads what a preview does".to_owned(),
            (Some(Row::Resolve), ..) => "resolves a turn".to_owned(),
            (Some(Row::Workspace(name)), ..) => format!("changes {name}"),
            (Some(Row::View), ..) | (_, Some(Effect::ChangeView), _) => "shows something".to_owned(),
            (Some(Row::Preview(_)), ..) | (_, Some(Effect::PreparePreview), _) => "prepares a preview".to_owned(),
            (_, Some(effect), _) => format!("has the effect {effect:?}"),
            (Some(Row::Unknown), ..) => "asks for something that has no name before it runs".to_owned(),
            (None, None, Some(right)) => format!("needs the right {right:?}"),
            (None, None, None) => continue,
        };
        return Ok(Some((Some(entry), what)));
    }
    Ok(None)
}

/// Refuses the module `copy` of `package` when it would do more in the place of `place` than the shipped module does.
pub(super) fn within(place: &str, copy: &str, package: &Materialized) -> Result<(), Problem> {
    match excess(place, package)? {
        None => Ok(()),
        Some((None, _)) => Err(problem(NOT_GRANTED, copy)),
        Some((Some(entry), _)) => Err(problem(NOT_GRANTED, copy).at(&entry)),
    }
}

/// What becomes of an export when a copy takes the place of the shipped module.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Became {
    /// It reads the same, and so does all that it uses in its module.
    Same,
    /// It, or something that it uses in its module, reads otherwise.
    Other,
    /// Only the copy has it.
    Added,
}

/// The exports of the shipped module `place` in their order, then those that only the copy `source` has.
pub fn exports(place: &str, source: &[u8]) -> Result<Vec<(String, Became)>, Problem> {
    let shipped = declared(target(catalogue(), place)?.source, place)?;
    let copy = declared(source, place)?;
    let given = |of: &[Declared]| of.iter().filter(|one| one.exported).map(|one| one.name.clone()).collect::<Vec<_>>();
    let (old, new) = (given(&shipped), given(&copy));
    let mut all = Vec::new();
    for name in &old {
        let same = reaches(&shipped, name) == reaches(&copy, name);
        all.push((name.clone(), if same { Became::Same } else { Became::Other }));
    }
    all.extend(new.into_iter().filter(|name| !old.contains(name)).map(|name| (name, Became::Added)));
    Ok(all)
}

/// A declaration with its text as tokens, without spaces and remarks.
struct Declared {
    name: String,
    exported: bool,
    tokens: Vec<String>,
}

fn declared(source: &[u8], subject: &str) -> Result<Vec<Declared>, Problem> {
    let file = parse(source, subject)?;
    let tokens = |span: Span| {
        let text = std::str::from_utf8(&source[span.start..span.end]).expect("pinned source");
        lexemes(text).0.into_iter().map(|token| token.text).collect()
    };
    let one = |item: &Item| {
        let (exported, span) = match item {
            Item::Import(_) => return None,
            Item::Decl(d) => (d.exported, d.loc.0),
            Item::Type(t) => (t.exported, t.loc.0),
        };
        Some(Declared { name: declares(item).to_owned(), exported, tokens: tokens(span) })
    };
    Ok(file.items.iter().filter_map(one).collect())
}

/// The declaration `name` of a module and all that its text names in the module, by name.
fn reaches<'a>(of: &'a [Declared], name: &'a str) -> BTreeMap<&'a str, &'a [String]> {
    let (mut seen, mut next) = (BTreeMap::new(), vec![name]);
    while let Some(name) = next.pop() {
        let Some(one) = of.iter().find(|one| one.name == name) else { continue };
        if seen.insert(name, one.tokens.as_slice()).is_none() {
            next.extend(one.tokens.iter().map(String::as_str));
        }
    }
    seen
}

/// A managed import of a program, and what of the module the program names through it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Use {
    pub module: String,
    pub alias: String,
    pub exports: Vec<String>,
}

/// What the program `root` uses of `place` through its managed imports. An import with a digest of its own, as every
/// shipped module's is, keeps the shipped text and is none of them.
pub fn uses(place: &str, root: &[u8], managed: &[Managed]) -> Result<Vec<Use>, Problem> {
    let shipped = declared(target(catalogue(), place)?.source, place)?;
    let given = |name: &str| shipped.iter().any(|one| one.exported && one.name == name);
    let module = parse(root, "<document>")?.module.unwrap().name.text;
    let (tokens, _) = lexemes(std::str::from_utf8(root).expect("pinned source"));
    let through = |alias: &str| -> BTreeSet<String> {
        let path = tokens.windows(3).filter(|path| path[0].kind == LexemeKind::Name && path[0].text == alias);
        path.filter(|path| path[1].text == "." && given(&path[2].text)).map(|path| path[2].text.clone()).collect()
    };
    let of_place = managed.iter().filter(|import| import.target == place);
    Ok(of_place
        .map(|import| Use {
            module: module.clone(),
            alias: import.alias.to_owned(),
            exports: through(import.alias).into_iter().collect(),
        })
        .collect())
}
