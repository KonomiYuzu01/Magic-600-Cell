//! A script with its imports as the solver wrote them (K2's package C3b). The editor's check and the host's own check read it
//! the same way, each with what it knows of the copies in use.
//!
//! - **By its name** (`import w "words";`) it imports a module that a copy may take the place of. The language knows no such
//!   import: [`Script::with`] writes the digest of the text in use where the name stands, before anything reads the text as a
//!   program. The solver's text stays as it is, and [`Script::place`] leads back into it.
//! - **By a digest** it imports the shipped text of such a module, whatever stands in the module's place.
//! - A text without an import is no [`Script`] and is checked as it always was.

use std::collections::BTreeMap;
use std::ops::Range;

use c600_digest::sha256;
use c600_run::provenance::{hex, Author, Pin};
use c600_syntax::{lexemes, Lexeme, LexemeKind};

use super::{
    assembled, catalogue, parse, stand_in, Active, Document, Ingress, Kept, Managed, Materialized, Origin, Problem,
    Request, Snapshot,
};
use crate::code::{DEPENDENCY_MISSING, NOT_GRANTED};
use crate::form::unhex;
use crate::HostPolicy;

/// The letters of a digest, which stand where a name stood.
const DIGEST: usize = 64;

/// The copy that is in use in the place of a shipped module, with the digest that the solver knows it by.
#[derive(Clone, Debug)]
pub struct Stand {
    pub digest: String,
    pub kept: Kept,
}

/// What the solver's confirmed changes say of the shipped modules, by their names: the copy in use, or why the one that they
/// name cannot be. A module that is not here is used as shipped.
pub type Stands = BTreeMap<String, Result<Stand, String>>;

/// The text that an import uses.
#[derive(Clone, Debug)]
pub struct Used {
    pub alias: String,
    /// The shipped module that it names.
    pub module: String,
    /// The name and the digest of the copy that it uses instead.
    pub copy: Option<(String, String)>,
    /// Whether the script names the text by its digest.
    pub pinned: bool,
    pub text: Vec<u8>,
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
    pub used: Vec<Used>,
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

    fn uses(&self, stands: &Stands) -> Result<Used, Misplaced> {
        let (pin, rows) = (unhex(&self.names), catalogue());
        let named =
            pin.map_or(Some(&self.names), |pin| rows.iter().find(|(_, row)| row.digest == pin).map(|row| row.0));
        let missing = || self.refused(DEPENDENCY_MISSING, "the program has no module with this digest");
        let name = named.ok_or_else(missing)?;
        let Some(row) = rows.get(name).filter(|row| row.ruling.is_ok()) else {
            let code = if rows.contains_key(name) { NOT_GRANTED } else { DEPENDENCY_MISSING };
            let all: Vec<_> = rows.iter().filter(|(_, row)| row.ruling.is_ok()).map(|(name, _)| &**name).collect();
            return Err(self.refused(code, format!("a script cannot import {name}; it can import {}", all.join(", "))));
        };
        let (copy, text) = match stands.get(name).filter(|_| pin.is_none()) {
            None => (None, row.source),
            Some(Ok(Stand { digest, kept })) => {
                let (record, text) = &kept.line()[0];
                (Some((record.key().module.clone(), digest.clone())), &**text)
            }
            Some(Err(why)) => {
                let words = format!("your own copy in the place of {name} cannot be used: {why}");
                return Err(self.refused(NOT_GRANTED, words));
            }
        };
        let (alias, module, text) = (self.alias.clone(), name.clone(), text.to_vec());
        Ok(Used { alias, module, copy, pinned: pin.is_some(), text })
    }
}

/// A text with at least one import.
#[derive(Clone, Debug)]
pub struct Script {
    text: String,
    imports: Vec<Import>,
}

impl Script {
    /// The script `source`, or `None` when it imports nothing. What stands in the quotes and is no name and no digest is for
    /// the language to refuse.
    pub fn read(source: &[u8]) -> Option<Script> {
        let text = c600_syntax::pinned(source).ok()?;
        let tokens = lexemes(text).0;
        let import = |three: &[Lexeme]| {
            let [word, alias, target] = three else { return None };
            let is = word.text == "import" && alias.kind == LexemeKind::Name && target.kind == LexemeKind::Text;
            let at = target.span.start + 1..target.span.end.checked_sub(1)?;
            let names = text.get(at.clone()).filter(|_| is)?;
            let one =
                (1..=DIGEST).contains(&names.len()) && names.bytes().all(|b| b == b'_' || b.is_ascii_alphanumeric());
            one.then(|| Import { alias: alias.text.to_string(), names: names.to_owned(), at })
        };
        let imports: Vec<_> = tokens.windows(3).filter_map(import).collect();
        (!imports.is_empty()).then(|| Script { text: text.to_owned(), imports })
    }

    /// The text as the language reads it, and what each import uses. One that uses nothing names a digest that no text has.
    pub fn with(&self, stands: &Stands) -> (Vec<u8>, Vec<Result<Used, Misplaced>>) {
        let used: Vec<_> = self.imports.iter().map(|import| import.uses(stands)).collect();
        let mut text = self.text.clone().into_bytes();
        for (import, used) in self.imports.iter().zip(&used).rev().filter(|(import, _)| unhex(&import.names).is_none())
        {
            let digest = used.as_ref().map_or([0; 32], |used| sha256(&used.text));
            text.splice(import.at.clone(), hex(&digest).bytes());
        }
        (text, used)
    }

    /// Where the place `at` of the solver's text is in the text of [`Script::with`], or `back` from there.
    pub fn place(&self, at: usize, back: bool) -> usize {
        // How much longer the read text is up to here.
        let mut longer = 0;
        for import in self.imports.iter().filter(|import| unhex(&import.names).is_none()) {
            let (own, read) = ((import.at.start, import.at.len()), (import.at.start + longer, DIGEST));
            let ((start, long), (to, other)) = if back { (read, own) } else { (own, read) };
            if at < start {
                break;
            } else if at < start + long {
                // The same letter, or the end of the name.
                return to + (at - start).min(other);
            }
            longer += DIGEST - import.at.len();
        }
        if back {
            at - longer
        } else {
            at + longer
        }
    }

    /// The script as a program of `author` with the copies of `stands`. Each copy is checked again as one that takes its
    /// module's place, so that it brings no right that the module has not.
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
        let used = self.with(stands).1.into_iter().collect::<Result<Vec<_>, _>>()?;
        let managed: Vec<_> = used.iter().filter(|used| !used.pinned).collect();
        let copies: BTreeMap<_, Vec<_>> = managed
            .iter()
            .filter_map(|used| Some((&*used.module, stands.get(&used.module)?.as_ref().ok()?.kept.line())))
            .map(|(place, line)| (place, line.iter().map(|(record, bytes)| Snapshot { record, bytes }).collect()))
            .collect();
        let root = self.with(&Stands::new()).0;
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
            let (package, origin) = assembled(request, &parse(root.current.bytes, &record.key().module)?)?;
            Ok((package, policy, origin))
        };
        let (package, policy, origin) = put().map_err(|why| {
            let is = |used: &Used| {
                why.entry.as_ref() == Some(&used.alias) || used.copy.as_ref().is_some_and(|copy| copy.0 == why.module)
            };
            let import = &self.imports[used.iter().position(is).unwrap_or(0)];
            import.refused(why.code, format!("{} cannot be used in {}", import.names, why.module))
        })?;
        Ok(Assembled { package, policy, origin, used })
    }
}
