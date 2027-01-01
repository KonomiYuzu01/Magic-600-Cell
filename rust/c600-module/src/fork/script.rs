//! A script with its imports as the solver wrote them (K2's package C3b). The editor's check and the host's own check read it
//! the same way, each with what it knows of the copies in use.
//!
//! - **By its name** (`import w "words";`) it imports a module that a copy may take the place of. The language knows no such
//!   import: [`Script::with`] writes the digest of the text in use where the name stands, before anything reads the text as a
//!   program. The solver's text stays as it is, and [`Script::place`] leads back into it.
//! - **By a digest** it imports the shipped text of such a module, whatever stands in the module's place.
//! - **By a name and a version** (`import c "cycles@3";`) it imports a module of the solver's own library (P7-H2). The version
//!   stands in the script's text, so nothing but an edit of that text changes it; [`Script::newer`] offers the edit. A saved
//!   module may import others the same way: [`shelve`] says at the save whether it may stand there, so a circle, a version
//!   that is not there and a text that the language refuses never come in.
//! - **The whole is as trusted as its least trusted module** ([`Assembled::author`]), through any number of steps.
//! - A text without an import is no [`Script`] and is checked as it always was.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::rc::Rc;

use c600_check::Report;
use c600_digest::sha256;
use c600_ir::Program;
use c600_run::provenance::{canonical, hex, Author, Json, Pin};
use c600_syntax::ast::{Item, ParsedFile};
use c600_syntax::{lexemes, Lexeme, LexemeKind, EDITION};

use super::kept::ROOT;
use super::origin::legal;
use super::{
    assembled, catalogue, evidence, parse, problem, stand_in, Active, Document, Ingress, Kept, Managed, Materialized,
    Misfit, Origin, Problem, Request, Snapshot, MAX_ITEMS, MAX_SOURCE,
};
use crate::code::{CONTRACT_MISMATCH, DEPENDENCY_MISSING, IR_REJECTED, NOT_GRANTED};
use crate::form::unhex;
use crate::{resolve, Dependency, Files, HostPolicy, Identity, Manifest};

/// The letters of a digest, which stand where a name stood.
const DIGEST: usize = 64;

/// The import depth: the most modules that import one another in a row, the script itself first.
pub const MAX_CHAIN: usize = 32;

/// A text that stands for a name, with the digest that the solver knows it by: the copy that is in use in the place of a
/// shipped module, or a version of an own module.
#[derive(Clone, Debug)]
pub struct Stand {
    pub digest: String,
    pub kept: Kept,
}

/// What the solver's texts give for the names of imports.
///
/// - Under the name of a shipped module, what their confirmed changes say of it: the copy in use, or why the one that they
///   name cannot be. A module that is not here is used as shipped.
/// - Under [`versioned`], each version of an own module, or why it cannot be used. No shipped module has such a name.
/// - Under [`UNREAD`], why nobody knows the versions now.
pub type Stands = BTreeMap<String, Result<Stand, String>>;

/// The name in [`Stands`] of a library that could not be read. No import has it.
pub const UNREAD: &str = "@";

/// Why [`needed`] has no text for a version, which can be used all the same.
pub const LEFT_OUT: &str = "the script did not name it when its modules were looked up; check the script again";

/// What an import calls the version `number` of the own module `module`: `cycles@3`.
pub fn versioned(module: &str, number: u32) -> String {
    format!("{module}@{number}")
}

/// The module and the number that `names` stands for, if it is what [`versioned`] gives for them.
pub fn version(names: &str) -> Option<(&str, u32)> {
    let (module, digits) = names.split_once('@')?;
    let number: u32 = digits.parse().ok()?;
    (number > 0 && number.to_string() == digits && legal(module)).then_some((module, number))
}

/// The text that an import uses.
#[derive(Clone, Debug)]
pub struct Used {
    pub alias: String,
    /// The module that it names: a shipped one, or an own one with [`Used::version`].
    pub module: String,
    /// The version of an own module; `None` for a shipped one.
    pub version: Option<u32>,
    /// The name and the digest of the copy that it uses instead of the shipped module.
    pub copy: Option<(String, String)>,
    /// Whether the script's text alone says which text this is: it names it by its digest, or by a version.
    pub pinned: bool,
    /// The text as the language reads it. The imports of an own module have digests in it.
    pub text: Vec<u8>,
    /// The digest that the solver knows a version by.
    pub digest: Option<String>,
    /// The least trusted class of an own module and all that it uses. What is shipped, or a copy of that, takes no trust away.
    pub author: Author,
    /// The versions through which the script uses it, the one that it imports itself first; empty for its own imports.
    pub through: Vec<String>,
    /// All that an own module uses, each text once.
    pub parts: Vec<Used>,
}

impl Used {
    /// What the solver calls it: `cycles@3`, or the module's name.
    pub fn called(&self) -> String {
        self.version.map_or_else(|| self.module.clone(), |number| versioned(&self.module, number))
    }

    /// This one and all that it uses.
    pub fn all(&self) -> impl Iterator<Item = &Used> {
        std::iter::once(self).chain(&self.parts)
    }
}

/// The less trusted of two classes; `a` when both are as trusted. What the program ships counts as the solver's own here.
pub fn least(a: Author, b: Author) -> Author {
    let rank = |author| match author {
        Author::BuiltIn | Author::Own => 0,
        Author::ForkedBuiltIn => 1,
        Author::Imported => 2,
        Author::Unknown => 3,
    };
    if rank(b) > rank(a) {
        b
    } else {
        a
    }
}

/// Why a script is not checked, and the import in the solver's text that is the reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Misplaced {
    pub code: &'static str,
    pub words: String,
    pub at: Range<usize>,
}

/// What [`crate::Modules::check_script`] checks.
#[derive(Debug)]
pub struct Assembled {
    pub package: Materialized,
    /// What the copies in the package descend from; the set that checks it brings the table.
    pub(crate) policy: HostPolicy,
    pub(crate) origin: Option<[u8; 32]>,
    /// What the imports use, then what the own modules among them use ([`Used::through`]), each text of these once.
    pub used: Vec<Used>,
    /// The class of the whole: the script's own, or that of a less trusted module in it.
    pub author: Author,
}

/// An import that names an earlier version than the newest one of the solver's module, and the edit that takes that.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Newer {
    pub module: String,
    pub from: u32,
    pub to: u32,
    /// The place in the solver's text, without the quotes, and what comes there. It goes from the first import of the module
    /// to the last, since a program holds one version of it.
    pub at: Range<usize>,
    pub text: String,
}

#[derive(Clone, Debug)]
struct Import {
    alias: String,
    /// What stands between the quotes, and where.
    names: String,
    at: Range<usize>,
}

impl Import {
    fn refused(&self, code: &'static str, words: impl Into<String>) -> Misplaced {
        Misplaced { code, words: words.into(), at: self.at.start - 1..self.at.end + 1 }
    }

    /// What the import uses, without its [`Used::parts`].
    fn uses(&self, library: &mut Library) -> Result<Used, Unusable> {
        if self.names.contains('@') {
            return self.uses_version(library);
        }
        let stands = library.stands;
        let (pin, rows) = (unhex(&self.names), catalogue());
        let named =
            pin.map_or(Some(&self.names), |pin| rows.iter().find(|(_, row)| row.digest == pin).map(|row| row.0));
        let missing = || Unusable::new(DEPENDENCY_MISSING, "the program has no module with this digest");
        let name = named.ok_or_else(missing)?;
        let Some(row) = rows.get(name).filter(|row| row.ruling.is_ok()) else {
            if let Some(newest) = library.newest_of(name) {
                let words = format!("{name} is your own module, and its import names the version too: {newest}");
                return Err(Unusable::new(DEPENDENCY_MISSING, words));
            }
            let code = if rows.contains_key(name) { NOT_GRANTED } else { DEPENDENCY_MISSING };
            let all: Vec<_> = rows.iter().filter(|(_, row)| row.ruling.is_ok()).map(|(name, _)| &**name).collect();
            let words = format!("a script cannot import {name}; it can import {}", all.join(", "));
            return Err(Unusable::new(code, words));
        };
        let (copy, text) = match stands.get(name).filter(|_| pin.is_none()) {
            None => (None, row.source),
            Some(Ok(Stand { digest, kept })) => {
                let (record, text) = &kept.line()[0];
                (Some((record.key().module.clone(), digest.clone())), &**text)
            }
            Some(Err(why)) => {
                let words = format!("your own copy in the place of {name} cannot be used: {why}");
                return Err(Unusable::new(NOT_GRANTED, words));
            }
        };
        Ok(Used {
            alias: self.alias.clone(),
            module: name.clone(),
            version: None,
            copy,
            pinned: pin.is_some(),
            text: text.to_vec(),
            digest: None,
            author: Author::BuiltIn,
            through: Vec::new(),
            parts: Vec::new(),
        })
    }

    /// The version of an own module that the import names.
    fn uses_version(&self, library: &mut Library) -> Result<Used, Unusable> {
        let missing = |words: String| Err(Unusable::new(DEPENDENCY_MISSING, words));
        let Some((module, number)) = version(&self.names) else {
            let form = "names no version: write the module's name, @ and a number from 1 on, as in \"cycles@3\"";
            return missing(format!("\"{}\" {form}", self.names));
        };
        if catalogue().contains_key(module) {
            let why = "is a module of the program, which has no versions: its import is";
            return missing(format!("{module} {why} \"{module}\""));
        }
        if !library.stands.contains_key(&self.names) {
            if let Some(Err(why)) = library.stands.get(UNREAD) {
                return missing(format!("{} cannot be used: {why}", self.names));
            }
            return missing(match library.newest_of(module) {
                None => format!("you have saved no module {module}"),
                Some(newest) => format!("there is no version {number} of your module {module}; {newest}"),
            });
        }
        let whole = library.read(&self.names)?;
        Ok(Used {
            alias: self.alias.clone(),
            module: module.to_owned(),
            version: Some(number),
            copy: None,
            pinned: true,
            text: whole.text.clone(),
            digest: Some(whole.digest.clone()),
            author: whole.author,
            through: Vec::new(),
            parts: Vec::new(),
        })
    }
}

/// A version of an own module as the language reads it, with what its own imports use.
struct Whole {
    text: Vec<u8>,
    digest: String,
    author: Author,
    /// The modules of its longest chain, itself included.
    chain: usize,
    /// Without their [`Used::parts`].
    uses: Vec<Used>,
}

/// Why an import uses nothing.
struct Unusable {
    code: &'static str,
    /// The version that this is true of, which the import names or which that one uses; `None` for the import itself.
    of: Option<String>,
    why: String,
}

impl Unusable {
    fn new(code: &'static str, why: impl Into<String>) -> Unusable {
        Unusable { code, of: None, why: why.into() }
    }

    /// The whole refusal of an import that names `names`.
    fn words(&self, names: &str) -> String {
        match &self.of {
            None => self.why.clone(),
            Some(of) if of == names => format!("{names} cannot be used: {}", self.why),
            Some(of) => format!("{names} cannot be used: {of} cannot be used: {}", self.why),
        }
    }
}

/// Reads the versions that a script names, and those that they name, each once.
struct Library<'a> {
    stands: &'a Stands,
    known: BTreeMap<String, Rc<Whole>>,
    /// The versions that are being read, each one named by the one before.
    path: Vec<String>,
}

impl<'a> Library<'a> {
    fn new(stands: &'a Stands) -> Library<'a> {
        Library { stands, known: BTreeMap::new(), path: Vec::new() }
    }

    /// The newest version of `module` that can be used; `Some(None)` when there are versions and none can.
    fn newest(&self, module: &str) -> Option<Option<u32>> {
        let from = format!("{module}@");
        let of = self.stands.range(from.clone()..).take_while(|(name, _)| name.starts_with(&from));
        of.filter_map(|(name, stand)| Some(usable(stand).then_some(version(name)?.1))).max()
    }

    /// [`Library::newest`] in words, for a refusal.
    fn newest_of(&self, module: &str) -> Option<String> {
        Some(match self.newest(module)? {
            Some(number) => format!("the newest is \"{}\"", versioned(module, number)),
            None => "none of its versions can be used".to_owned(),
        })
    }

    /// The version `name`, which stands in [`Library::stands`]. A saved one is in no circle and in no chain that is too long
    /// ([`shelve`]); what somebody put there by another way ends here.
    fn read(&mut self, name: &str) -> Result<Rc<Whole>, Unusable> {
        if let Some(known) = self.known.get(name) {
            return Ok(Rc::clone(known));
        }
        self.path.push(name.to_owned());
        let read = self.whole(name);
        self.path.pop();
        // Only what can be used is known from now on: a circle and a depth are of the way that led here.
        let read = Rc::new(read?);
        self.known.insert(name.to_owned(), Rc::clone(&read));
        Ok(read)
    }

    fn whole(&mut self, name: &str) -> Result<Whole, Unusable> {
        let unusable = |code, why: String| Unusable { code, of: Some(name.to_owned()), why };
        let ends = self.path.len() - 1;
        if let Some(at) = self.path[..ends].iter().position(|had| module_of(had) == module_of(name)) {
            let names = self.path[at..].iter().map(|name| module_of(name).to_owned()).collect();
            return Err(unusable(CONTRACT_MISMATCH, circle(names)));
        }
        if self.path.len() > MAX_CHAIN {
            return Err(unusable(CONTRACT_MISMATCH, too_deep(self.path.len())));
        }
        let missing = |why: String| unusable(DEPENDENCY_MISSING, why);
        let stand = self.stands.get(name).ok_or_else(|| missing("it is not there".to_owned()))?;
        let Stand { digest, kept } = stand.as_ref().map_err(|why| missing(why.clone()))?;
        let [(record, text)] = kept.line() else { return Err(missing("it is a copy of another module".to_owned())) };
        let is = &record.key().module;
        if record.origin().is_some() || is != module_of(name) {
            return Err(missing(format!("the module that is kept under this name is {is}")));
        }
        let (text, uses) = match Script::read(text) {
            None => (text.clone(), Vec::new()),
            Some(script) => {
                let uses = script.imports.iter().map(|import| import.uses(self)).collect::<Result<Vec<_>, _>>();
                let uses = uses.map_err(|why| Unusable { of: why.of.or_else(|| Some(name.to_owned())), ..why })?;
                (script.read_with(uses.iter().map(|used| sha256(&used.text))), uses)
            }
        };
        let below = uses.iter().filter_map(|used| self.known.get(&used.called()));
        let chain = 1 + below.map(|whole| whole.chain).max().unwrap_or(0);
        if chain > MAX_CHAIN {
            return Err(unusable(CONTRACT_MISMATCH, too_deep(chain)));
        }
        let author = uses.iter().fold(record.class, |author, used| least(author, used.author));
        Ok(Whole { text, digest: digest.clone(), author, chain, uses })
    }

    /// All that the version `name` uses, the nearest first, each text once and with the way to it.
    fn parts(&self, name: &str) -> Vec<Used> {
        let (mut parts, mut seen) = (Vec::new(), BTreeSet::new());
        let mut next: Vec<_> = self.known.get(name).map(|whole| (vec![name.to_owned()], whole)).into_iter().collect();
        while !next.is_empty() {
            let mut further = Vec::new();
            for (through, whole) in next {
                for used in whole.uses.iter().filter(|used| seen.insert((used.called(), used.pinned))) {
                    if let Some(below) = self.known.get(&used.called()).filter(|_| used.version.is_some()) {
                        further.push(([&through[..], &[used.called()]].concat(), below));
                    }
                    parts.push(Used { through: through.clone(), ..used.clone() });
                }
            }
            next = further;
        }
        parts
    }
}

fn usable(stand: &Result<Stand, String>) -> bool {
    stand.as_ref().map_or_else(|why| why == LEFT_OUT, |_| true)
}

/// The newest version of each own module that can be used.
pub fn newest(stands: &Stands) -> BTreeMap<String, u32> {
    let mut newest = BTreeMap::new();
    for (module, number) in stands.iter().filter(|(_, stand)| usable(stand)).filter_map(|(name, _)| version(name)) {
        let last = newest.entry(module.to_owned()).or_insert(number);
        *last = number.max(*last);
    }
    newest
}

/// The class of each version in `stands` with all that it uses, by [`versioned`], or why it cannot be used.
pub fn classes(stands: &Stands) -> BTreeMap<String, Result<Author, String>> {
    let mut library = Library::new(stands);
    let mut class = |name: &str| library.read(name).map(|whole| whole.author).map_err(|why| why.words(name));
    stands.keys().filter(|name| version(name).is_some()).map(|name| (name.clone(), class(name))).collect()
}

/// `stands` for the script `source` alone: the versions that it does not use, through any number of steps, have
/// [`LEFT_OUT`] in the place of their texts. Those of them that cannot be used, which are many where many were removed, are
/// left out, but for the first one of a module that has no other. So this is short enough for every change of a text.
pub fn needed(source: &[u8], stands: &Stands) -> Stands {
    let (mut named, mut next) =
        (BTreeSet::new(), Script::read(source).map_or_else(Vec::new, |script| script.versions()));
    while let Some(name) = next.pop() {
        if let Some(Ok(stand)) = stands.get(&name).filter(|_| named.insert(name.clone())) {
            next.extend(Script::read(&stand.kept.line()[0].1).iter().flat_map(Script::versions));
        }
    }
    let (last, mut told) = (newest(stands), BTreeSet::new());
    let mut alone = Stands::new();
    for (name, stand) in stands {
        let stand = match version(name).filter(|_| !named.contains(name)) {
            None => stand.clone(),
            Some(_) if usable(stand) => Err(LEFT_OUT.to_owned()),
            Some((module, _)) if !last.contains_key(module) && told.insert(module) => stand.clone(),
            Some(_) => continue,
        };
        alone.insert(name.clone(), stand);
    }
    alone
}

/// Where the name stands that an import of `source` has between its quotes when the place `at` is in it or at one of its ends,
/// whether the second quote is there yet or not.
pub fn naming(source: &str, at: usize) -> Option<Range<usize>> {
    let start = source.get(..at)?.rfind('"')? + 1;
    let of_a_name = |letter: char| letter.is_ascii_alphanumeric() || letter == '_' || letter == '@';
    if !source[start..at].chars().all(of_a_name) {
        return None;
    }
    // What stands before is read as the language reads it, so a quote in a comment or at the end of a text begins no name.
    let before = format!("{}\"\"", &source[..start - 1]);
    let tokens = lexemes(&before).0;
    let is = |three: &[Lexeme]| {
        let [word, alias, target] = three else { return false };
        let kinds = (alias.kind, target.kind) == (LexemeKind::Name, LexemeKind::Text);
        word.text == "import" && kinds && target.span.start == start - 1
    };
    let end = at + source[at..].find(|letter| !of_a_name(letter)).unwrap_or(source.len() - at);
    tokens.windows(3).any(is).then_some(start..end)
}

/// The module that the header of `source` names, also of a text that is not finished.
pub fn headed(source: &str) -> Option<String> {
    let tokens = lexemes(source).0;
    let named = |two: &&[Lexeme]| two[0].text == "module" && two[1].kind == LexemeKind::Name;
    tokens.windows(2).find(named).map(|two| two[1].text.to_string())
}

/// The module of the version `name`.
fn module_of(name: &str) -> &str {
    name.split('@').next().unwrap_or_default()
}

fn circle(names: Vec<String>) -> String {
    format!("its imports go in a circle: {}", names.join(", "))
}

fn too_deep(chain: usize) -> String {
    format!(
        "it is over the limit of the import depth: its modules import one another {chain} deep, and {MAX_CHAIN} is the most"
    )
}

/// A text with at least one import.
#[derive(Clone, Debug)]
pub struct Script {
    text: String,
    imports: Vec<Import>,
}

impl Script {
    /// The script `source`, or `None` when it imports nothing. What stands in the quotes and is no name, no name with a version
    /// and no digest is for the language to refuse.
    pub fn read(source: &[u8]) -> Option<Script> {
        let text = c600_syntax::pinned(source).ok()?;
        let tokens = lexemes(text).0;
        let import = |three: &[Lexeme]| {
            let [word, alias, target] = three else { return None };
            let is = word.text == "import" && alias.kind == LexemeKind::Name && target.kind == LexemeKind::Text;
            let at = target.span.start + 1..target.span.end.checked_sub(1)?;
            let names = text.get(at.clone()).filter(|_| is)?;
            let name =
                (1..=DIGEST).contains(&names.len()) && names.bytes().all(|b| b == b'_' || b.is_ascii_alphanumeric());
            (name || names.contains('@')).then(|| Import { alias: alias.text.to_string(), names: names.to_owned(), at })
        };
        let imports: Vec<_> = tokens.windows(3).filter_map(import).collect();
        (!imports.is_empty()).then(|| Script { text: text.to_owned(), imports })
    }

    /// The text as the language reads it, and what each import uses. One that uses nothing names a digest that no text has.
    pub fn with(&self, stands: &Stands) -> (Vec<u8>, Vec<Result<Used, Misplaced>>) {
        let mut library = Library::new(stands);
        let one = |import: &Import| match import.uses(&mut library) {
            Ok(used) if used.version.is_some() => Ok(Used { parts: library.parts(&import.names), ..used }),
            Ok(used) => Ok(used),
            Err(why) => Err(import.refused(why.code, why.words(&import.names))),
        };
        let mut used: Vec<_> = self.imports.iter().map(one).collect();
        self.one_program(&library, &mut used);
        let text = self.read_with(used.iter().map(|used| used.as_ref().map_or([0; 32], |used| sha256(&used.text))));
        (text, used)
    }

    /// The text with `digests` in the places of the names, one for each import.
    fn read_with(&self, digests: impl DoubleEndedIterator<Item = [u8; 32]> + ExactSizeIterator) -> Vec<u8> {
        let mut text = self.text.clone().into_bytes();
        for (import, digest) in self.imports.iter().zip(digests).rev() {
            if unhex(&import.names).is_none() {
                text.splice(import.at.clone(), hex(&digest).bytes());
            }
        }
        text
    }

    /// The text with a digest in the place of each name, which says nothing of what the import uses.
    pub(super) fn plain(&self) -> Vec<u8> {
        self.read_with(self.imports.iter().map(|_| [0; 32]))
    }

    /// The versions of own modules that the imports name, each once, whether they are there or not.
    pub fn versions(&self) -> Vec<String> {
        let named: BTreeSet<_> = self.imports.iter().map(|import| &import.names).collect();
        named.into_iter().filter(|names| version(names).is_some()).cloned().collect()
    }

    /// The module that the header names.
    pub fn module(&self) -> Option<String> {
        headed(&self.text)
    }

    /// Refuses each import that would not leave one program: one that leads back to the script itself, one that makes the
    /// chain too long, and one that brings a second text under a name.
    fn one_program(&self, library: &Library, used: &mut [Result<Used, Misplaced>]) {
        let own = self.module();
        // What is in the program under each name, and the versions that brought it.
        let mut held: BTreeMap<String, (String, Vec<String>)> = BTreeMap::new();
        for (import, used) in self.imports.iter().zip(used) {
            let Ok(one) = &used else { continue };
            let second = |part: &Used| {
                let (name, called) = match (&part.copy, part.version) {
                    (_, Some(_)) => (part.module.clone(), part.called()),
                    (Some((copy, _)), None) => (copy.clone(), format!("{copy}, your copy of {},", part.module)),
                    (None, None) => return None,
                };
                if part.version.is_some() && own.as_ref() == Some(&name) {
                    let through = part.through.iter().map(|name| module_of(name).to_owned());
                    return Some(circle([name.clone()].into_iter().chain(through).chain([name.clone()]).collect()));
                }
                let (had, by) = held.entry(name).or_insert_with(|| (called.clone(), part.through.clone()));
                let told = |name: &str, through: &[String]| match through {
                    [] => name.to_owned(),
                    _ => format!("{name} through {}", through.join(" and ")),
                };
                let holds = "one program holds one version of a module, and this one would hold";
                let two = || format!("{holds} {} and {}", told(had, by), told(&called, &part.through));
                (*had != called).then(two)
            };
            let chain = library.known.get(&import.names).map_or(0, |whole| whole.chain);
            let deep = (chain >= MAX_CHAIN).then(|| too_deep(chain + 1));
            let why = one.all().find_map(second).or(deep);
            if let Some(why) = why {
                *used = Err(import.refused(CONTRACT_MISMATCH, why));
            }
        }
    }

    /// What `stands` has newer than this text, one edit for each module.
    pub fn newer(&self, stands: &Stands) -> Vec<Newer> {
        let library = Library::new(stands);
        let mut named: BTreeMap<&str, (u32, Range<usize>)> = BTreeMap::new();
        for import in &self.imports {
            let Some((module, number)) = version(&import.names) else { continue };
            let (from, at) = named.entry(module).or_insert_with(|| (number, import.at.clone()));
            (*from, at.end) = (number.min(*from), import.at.end);
        }
        let offer = |(module, (from, at)): (&str, (u32, Range<usize>))| {
            let to = library.newest(module)?.filter(|newest| *newest > from)?;
            let mut text = self.text[at.clone()].to_owned();
            for import in
                self.imports.iter().rev().filter(|import| at.start <= import.at.start && import.at.end <= at.end)
            {
                if version(&import.names).is_some_and(|(of, _)| of == module) {
                    text.replace_range(import.at.start - at.start..import.at.end - at.start, &versioned(module, to));
                }
            }
            Some(Newer { module: module.to_owned(), from, to, at, text })
        };
        named.into_iter().filter_map(offer).collect()
    }

    /// Where the place `at` of the solver's text is in the text of [`Script::with`], or `back` from there.
    pub fn place(&self, at: usize, back: bool) -> usize {
        // How much longer the read text is up to here; a name with a version may be longer than a digest.
        let mut longer = 0_isize;
        for import in self.imports.iter().filter(|import| unhex(&import.names).is_none()) {
            let read = import.at.start.saturating_add_signed(longer);
            let (own, read) = ((import.at.start, import.at.len()), (read, DIGEST));
            let ((start, long), (to, other)) = if back { (read, own) } else { (own, read) };
            if at < start {
                break;
            } else if at < start + long {
                // The same letter, or the end of the name.
                return to + (at - start).min(other);
            }
            longer += DIGEST as isize - import.at.len() as isize;
        }
        at.saturating_add_signed(if back { -longer } else { longer })
    }

    /// The script as a program of `author` with the copies and the own versions of `stands`. Each copy is checked again as one
    /// that takes its module's place, so that it brings no right that the module has not; an own module's text is the
    /// script's own code to the policy, and has no right of a shipped module.
    pub fn assemble(
        &self,
        author: Author,
        stands: &Stands,
        contract: Pin,
        checker: Pin,
    ) -> Result<Assembled, Misplaced> {
        if author == Author::ForkedBuiltIn {
            let why = "a copy of a module of the program imports nothing, as that module does";
            return Err(self.imports[0].refused(NOT_GRANTED, why));
        }
        let (text, used) = self.with(stands);
        let used = used.into_iter().collect::<Result<Vec<_>, _>>()?;
        let library = used.iter().any(|used| used.version.is_some());
        let managed: Vec<_> = used.iter().flat_map(Used::all).filter(|used| !used.pinned).collect();
        let copies: BTreeMap<_, Vec<_>> = managed
            .iter()
            .filter_map(|used| Some((&*used.module, stands.get(&used.module)?.as_ref().ok()?.kept.line())))
            .map(|(place, line)| (place, line.iter().map(|(record, bytes)| Snapshot { record, bytes }).collect()))
            .collect();
        // The record of a script with own modules is over the text that the solver wrote, which names their versions.
        let root = if library { self.text.clone().into_bytes() } else { self.with(&Stands::new()).0 };
        let put = || -> Result<_, Problem> {
            let ingress = match author {
                Author::Own => Ingress::Local,
                Author::Imported => Ingress::Import,
                _ => Ingress::Clipboard,
            };
            let record = Origin::new(&root, ingress)?;
            let managed: Vec<_> = managed
                .iter()
                .map(|used| (used, catalogue()[&used.module].digest))
                .map(|(used, base)| Managed { target: &used.module, alias: &used.alias, base })
                .collect();
            let active: Vec<_> = copies
                .iter()
                .map(|(target, line)| Active { target, document: Document { current: line[0], parents: &line[1..] } })
                .collect();
            let root = Document { current: Snapshot { record: &record, bytes: &root }, parents: &[] };
            let request = Request { root, managed: &managed, active: &active };
            let policy = stand_in(request, HostPolicy::v1(), &contract, &checker)?;
            let module = &record.key().module;
            let (package, origin) = if library {
                (pack(module, &text, &used)?, Some(library_evidence(request, &used)))
            } else {
                assembled(request, &parse(root.current.bytes, module)?)?
            };
            Ok((package, policy, origin))
        };
        let (package, policy, origin) = put().map_err(|why| {
            let is = |used: &Used| {
                why.entry.as_ref() == Some(&used.alias) || used.copy.as_ref().is_some_and(|copy| copy.0 == why.module)
            };
            let direct = used.iter().position(is);
            let at = direct.or_else(|| used.iter().position(|used| used.parts.iter().any(is)));
            let import = &self.imports[at.unwrap_or(0)];
            let words =
                match used.iter().flat_map(|used| &used.parts).find(|used| is(used)).filter(|_| direct.is_none()) {
                    Some(part) => {
                        let through = part.through.last().map_or("", |name| name);
                        format!(
                            "{} cannot be used: {} cannot be used in {through} ({})",
                            import.names, why.module, why.code
                        )
                    }
                    None => format!("{} cannot be used in {}", import.names, why.module),
                };
            import.refused(why.code, words)
        })?;
        let author = used.iter().fold(author, |author, used| least(author, used.author));
        let (mut direct, mut parts) = (Vec::new(), Vec::new());
        let mut told = BTreeSet::new();
        for mut used in used {
            told.insert((used.called(), used.pinned));
            parts.append(&mut used.parts);
            direct.push(used);
        }
        direct.extend(parts.into_iter().filter(|part| told.insert((part.called(), part.pinned))));
        Ok(Assembled { package, policy, origin, used: direct, author })
    }
}

/// The aliases and digests of the imports of `file`, whose names have digests by now.
fn imports_of(file: &ParsedFile) -> Result<Vec<Dependency>, Problem> {
    let module = &file.module.as_ref().expect("a parsed header").name.text;
    let mut all: Vec<Dependency> = Vec::new();
    for item in &file.items {
        let Item::Import(one) = item else { continue };
        let alias = &one.alias.text;
        if all.len() >= MAX_ITEMS || all.iter().any(|had| had.alias == *alias) {
            return Err(problem(CONTRACT_MISMATCH, module).at(alias));
        }
        let source = unhex(&one.digest).ok_or_else(|| problem(DEPENDENCY_MISSING, module).at(alias))?;
        all.push(Dependency { alias: alias.clone(), source });
    }
    Ok(all)
}

/// The package of the module `module`, which the language reads as `text`, with all that `used` uses: what
/// [`super::materialize`] makes for a root whose imports are leaves.
fn pack(module: &str, text: &[u8], used: &[Used]) -> Result<Materialized, Problem> {
    let file = parse(text, module)?;
    let effective = imports_of(&file)?;
    let mut files = Files::new().with(ROOT, text);
    let mut had = BTreeSet::new();
    for used in used.iter().flat_map(Used::all).filter(|used| had.insert(&used.text)) {
        if used.version.is_some() {
            imports_of(&parse(&used.text, &used.module)?)?;
        }
        files.entries.insert(format!("src/dep{}.6cs", files.entries.len() - 1), used.text.clone());
    }
    let manifest = Manifest {
        module: module.to_owned(),
        edition: EDITION.into(),
        source: sha256(text),
        dependencies: effective.clone(),
        capabilities: file.module.unwrap().requires.into_iter().map(|right| right.text).collect(),
        boundary: None,
        principle: None,
        supports: vec![Identity::full()],
    }
    .bytes();
    let lock = resolve(&manifest, &files).map_err(|why| problem(why.code, module))?.bytes();
    Ok(Materialized { files, manifest, lock, effective })
}

/// Where the texts of a script with own modules came from: its own record, the versions by the digests that the solver knows
/// them by, which cover their records, and the records of the copies in the places of shipped modules.
fn library_evidence(request: Request, used: &[Used]) -> [u8; 32] {
    let versions = used.iter().flat_map(Used::all).filter_map(|used| Some((used.called(), used.digest.as_ref()?)));
    let copies = request.managed.iter().map(|managed| {
        let copy = request.active.iter().find(|active| active.target == managed.target);
        let is = [
            ("base", Json::text(&hex(&managed.base))),
            ("replacement", copy.map_or(Json::Null, |copy| evidence(copy.document))),
        ];
        (managed.target.to_owned(), Json::object(is))
    });
    let value = Json::object([
        ("root", evidence(request.root)),
        ("library", Json::Object(versions.map(|(name, digest)| (name, Json::text(digest))).collect())),
        ("modules", Json::Object(copies.collect())),
    ]);
    sha256(&canonical(&value))
}

/// What [`shelve`] found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shelved {
    /// The versions that the module's own imports name, each with the digest that the solver knows it by.
    pub uses: BTreeMap<String, String>,
    /// The class of the whole: the module's own, or that of a less trusted one that it uses.
    pub author: Author,
    /// The module with all that it uses, and what the language finds of each function in it.
    pub program: Program,
    pub report: Report,
    /// The modules of the program in it, by their names. A copy in the place of one is none.
    pub shipped: BTreeSet<String>,
}

/// Whether the own module `kept` may be saved beside the versions of `stands`: each of its imports is there, no import leads
/// back to it, the chain is not too long, and the language takes the whole. What it may do when it runs is not asked here:
/// that is of the script that runs it.
pub fn shelve(kept: &Kept, stands: &Stands) -> Result<Shelved, Misfit> {
    let [(record, text)] = kept.line() else {
        let (record, _) = &kept.line()[0];
        let name = &record.key().module;
        return Err(Misfit::new(problem(NOT_GRANTED, name), format!("{name} is a copy and has no versions")));
    };
    let name = &record.key().module;
    let refused = |problem: Problem, why: &str| Misfit::new(problem, format!("{name} was not saved: {why}"));
    let (text, used) = match Script::read(text) {
        None => (text.clone(), Vec::new()),
        Some(script) => {
            let (text, used) = script.with(stands);
            let used = used.into_iter().collect::<Result<Vec<_>, _>>();
            (text, used.map_err(|why| refused(problem(why.code, name), &why.words))?)
        }
    };
    let package = pack(name, &text, &used).map_err(|problem| {
        let of = problem.entry.as_ref().map_or_else(String::new, |alias| format!("its import {alias}: "));
        let why = match problem.code {
            CONTRACT_MISMATCH if problem.entry.is_some() => {
                format!("{of}a module has at most {MAX_ITEMS} imports, each under an alias of its own")
            }
            code => format!("{of}the language check refuses it ({code})"),
        };
        refused(problem, &why)
    })?;
    let (program, report) = whole(name, &package, &used).map_err(|why| refused(problem(IR_REJECTED, name), &why))?;
    let uses = used.iter().filter_map(|used| Some((used.called(), used.digest.clone()?))).collect();
    let author = used.iter().fold(record.class, |author, used| least(author, used.author));
    let shipped = used.iter().flat_map(Used::all).filter(|used| used.version.is_none() && used.copy.is_none());
    let shipped = shipped.map(|used| used.module.clone()).collect();
    Ok(Shelved { uses, author, program, report, shipped })
}

/// The program of `package` with the language's report, or the first thing in it that the language refuses, with the line of
/// the text that it is in: a line alone is one of the module `name` itself. A fault in a module that another one uses comes
/// first.
fn whole(name: &str, package: &Materialized, used: &[Used]) -> Result<(Program, Report), String> {
    let called = |module: &str| {
        let of = used.iter().flat_map(Used::all).find(|used| match &used.copy {
            Some((copy, _)) => copy == module,
            None => used.module == module,
        });
        of.filter(|of| of.copy.is_none()).map_or_else(|| module.to_owned(), Used::called)
    };
    let told = |module: Option<&str>, line: Option<usize>, what: &str| {
        let module = module.filter(|module| *module != name).map(called);
        let at = [module, line.map(|line| format!("line {line}"))].into_iter().flatten().collect::<Vec<_>>();
        if at.is_empty() {
            what.to_owned()
        } else {
            format!("{}: {what}", at.join(", "))
        }
    };
    let files: Vec<_> = package.files.entries.values().map(|text| c600_syntax::parse(text)).collect();
    let lowered = match c600_syntax::lower(&files) {
        Ok(lowered) => lowered,
        Err(why) => return Err(told(why.module.as_deref(), why.span.map(|span| span.line), &why.message)),
    };
    let report = c600_check::check(&lowered.program).map_err(|why| why.to_string())?;
    let found = report.diagnostics.iter();
    if let Some(first) = found.clone().find(|found| found.module != name).or_else(|| found.clone().next()) {
        let line = lowered.source(&first.module).and_then(|map| map.span(&first.function, &first.path));
        return Err(told(Some(&first.module), line.map(|span| span.line), &first.note));
    }
    Ok((lowered.program, report))
}

/// What the language refuses in `source` alone, before its imports are read, with its line.
pub(super) fn fault_alone(source: &[u8]) -> Option<String> {
    if source.len() > MAX_SOURCE {
        return Some(format!("a module has at most {} KiB", MAX_SOURCE / 1024));
    }
    let read = Script::read(source).map(|script| script.plain());
    let first = c600_syntax::parse(read.as_deref().unwrap_or(source)).diagnostics.into_iter().next()?;
    Some(match first.span {
        Some(span) => format!("line {}: {}", span.line, first.message),
        None => first.message,
    })
}
