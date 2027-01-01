//! Host-owned immutable records. A record alone is a claim. Check it against the
//! exact document, every intermediate snapshot and the compiled terminal module.

use std::collections::BTreeSet;

use c600_digest::sha256;
use c600_run::provenance::{canonical, hex, Author, Json};

use super::{bounded, catalogue, parse, problem, target, Problem, Script, MAX_NAME, MAX_SOURCE};
use crate::code::{
    CONTRACT_MISMATCH, DEPENDENCY_MISSING, DIGEST_MISMATCH, NONCANONICAL_VALUE, NOT_GRANTED, PERSISTENCE_FORMAT,
    PERSISTENCE_VERSION,
};
use crate::form::unhex;

/// Maximum canonical origin bytes, including the final LF.
pub const MAX_RECORD: usize = 1024;
/// Includes the terminal shipped module.
pub const MAX_ANCESTORS: usize = 32;

pub(super) fn legal(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_NAME
        && !id.as_bytes()[0].is_ascii_digit()
        && id.bytes().all(|b| b == b'_' || b.is_ascii_alphanumeric())
        && !c600_syntax::keywords().contains(&id)
        && !c600_syntax::builtins().contains(&id)
        && !c600_syntax::orders().contains(&id)
}

/// The name of the module `bytes`. Its imports may name modules and versions, as the solver writes them ([`Script`]): the
/// language reads a digest in the place of each.
fn named(bytes: &[u8], subject: &str) -> Result<String, Problem> {
    let script = if bytes.len() <= MAX_SOURCE { Script::read(bytes) } else { None };
    let read = script.map(|script| script.plain());
    Ok(parse(read.as_deref().unwrap_or(bytes), subject)?.module.unwrap().name.text)
}

/// A particular source revision of a module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    pub module: String,
    pub source: [u8; 32],
}

impl Key {
    fn json(&self) -> Json {
        Json::object([("module", Json::text(&self.module)), ("source", Json::text(&hex(&self.source)))])
    }

    fn read(value: &Json) -> Option<Self> {
        let name = value.get("module")?.as_text()?;
        if !legal(name) {
            return None;
        }
        Some(Self { module: name.into(), source: unhex(value.get("source")?.as_text()?)? })
    }

    fn shipped(module: &str) -> Result<Self, Problem> {
        bounded(module)?;
        let row = catalogue().get(module).ok_or_else(|| problem(DEPENDENCY_MISSING, module))?;
        Ok(Self { module: module.into(), source: row.digest })
    }
}

/// How the host received the text. Same-document paste counts as a local edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ingress {
    Local,
    Import,
    Clipboard,
}

/// Version 1. Only forks have parent and origin links. A revision retains both.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    key: Key,
    parent: Option<Key>,
    origin: Option<Key>,
    pub(super) class: Author,
}

impl Origin {
    /// The key used to find this record and its immutable bytes.
    pub fn key(&self) -> &Key {
        &self.key
    }

    /// The exact revision from which this fork was made.
    pub fn parent(&self) -> Option<&Key> {
        self.parent.as_ref()
    }

    /// The terminal shipped revision of this fork.
    pub fn origin(&self) -> Option<&Key> {
        self.origin.as_ref()
    }

    /// Starts a genuinely new buffer. Editing an existing document uses revise.
    pub fn new(bytes: &[u8], ingress: Ingress) -> Result<Self, Problem> {
        let module = named(bytes, "<document>")?;
        if !legal(&module) {
            return Err(problem(CONTRACT_MISMATCH, &module));
        }
        let class = match ingress {
            Ingress::Local => Author::Own,
            Ingress::Import => Author::Imported,
            Ingress::Clipboard => Author::Unknown,
        };
        Ok(Self { key: Key { module, source: sha256(bytes) }, parent: None, origin: None, class })
    }

    /// The trusted path starts with a compiled catalogue entry.
    pub fn shipped(module: &str) -> Result<Self, Problem> {
        Ok(Self { key: Key::shipped(module)?, parent: None, origin: None, class: Author::BuiltIn })
    }

    /// Records an edit or new ingress without inferring authorship from content.
    pub fn revise(&self, bytes: &[u8], ingress: Ingress) -> Result<Self, Problem> {
        if self.class == Author::BuiltIn {
            return Err(problem(NOT_GRANTED, &self.key.module));
        }
        let next = Self::new(bytes, ingress)?;
        if ingress != Ingress::Local {
            return Ok(next);
        }
        if self.class == Author::ForkedBuiltIn {
            // A fork imports nothing by a name.
            parse(bytes, "<document>")?;
            if self.key.module != next.key.module {
                return Err(problem(CONTRACT_MISMATCH, &self.key.module));
            }
        }
        Ok(Self { key: next.key, ..self.clone() })
    }

    /// Canonical FP.5 JSON with lowercase source digests and one trailing LF.
    pub fn bytes(&self) -> Vec<u8> {
        canonical(&Json::object([
            ("version", Json::Int(1)),
            ("module", Json::text(&self.key.module)),
            ("source", Json::text(&hex(&self.key.source))),
            ("class", Json::text(self.class.name())),
            ("parent", self.parent.as_ref().map_or(Json::Null, Key::json)),
            ("origin", self.origin.as_ref().map_or(Json::Null, Key::json)),
        ]))
    }

    /// Strict user-zone read. Built-in authority comes only from the compiled catalogue.
    /// On failure the host retains the bytes as unknown.
    pub fn read(bytes: &[u8]) -> Result<Self, Problem> {
        let bad = || problem(PERSISTENCE_FORMAT, "<origin>");
        if bytes.len() > MAX_RECORD {
            return Err(bad());
        }
        let value = c600_run::provenance::parse(bytes).ok_or_else(bad)?;
        let key = Key::read(&value).ok_or_else(bad)?;
        let invalid = || problem(PERSISTENCE_FORMAT, &key.module);
        if value.get("version").ok_or_else(invalid)? != &Json::Int(1) {
            return Err(problem(PERSISTENCE_VERSION, &key.module));
        }
        let class = [Author::Own, Author::ForkedBuiltIn, Author::Imported, Author::Unknown]
            .into_iter()
            .find(|a| value.get("class").and_then(Json::as_text) == Some(a.name()))
            .ok_or_else(invalid)?;
        let link = |name| match (class, value.get(name)) {
            (Author::ForkedBuiltIn, Some(v)) => Key::read(v).map(Some).ok_or_else(invalid),
            (_, Some(Json::Null)) => Ok(None),
            _ => Err(invalid()),
        };
        let record = Self { parent: link("parent")?, origin: link("origin")?, key, class };
        if canonical(&value) != bytes {
            return Err(problem(NONCANONICAL_VALUE, &record.key.module));
        }
        // Re-encoding also rejects extra fields at either level.
        if record.bytes() != bytes {
            return Err(problem(PERSISTENCE_FORMAT, &record.key.module));
        }
        Ok(record)
    }
}

/// A host record paired with the corresponding immutable source.
#[derive(Clone, Copy, Debug)]
pub struct Snapshot<'a> {
    pub record: &'a Origin,
    pub bytes: &'a [u8],
}

impl Snapshot<'_> {
    fn verify(self) -> Result<(), Problem> {
        let key = &self.record.key;
        if self.bytes.len() > MAX_SOURCE || sha256(self.bytes) != key.source {
            return Err(problem(DIGEST_MISMATCH, &key.module));
        }
        if self.record.class == Author::BuiltIn {
            if Key::shipped(&key.module)? != *key {
                return Err(problem(NOT_GRANTED, &key.module));
            }
        } else if catalogue().contains_key(&key.module) {
            return Err(problem(NOT_GRANTED, &key.module));
        } else {
            let name = match self.record.class {
                Author::ForkedBuiltIn => parse(self.bytes, &key.module)?.module.unwrap().name.text,
                _ => named(self.bytes, &key.module)?,
            };
            if name != key.module {
                return Err(problem(NOT_GRANTED, &key.module));
            }
        }
        Ok(())
    }
}

/// Parent snapshots are nearest first. The final shipped ancestor always comes from the catalogue.
#[derive(Clone, Copy, Debug)]
pub struct Document<'a> {
    pub current: Snapshot<'a>,
    pub parents: &'a [Snapshot<'a>],
}

impl Document<'_> {
    /// Verified author for display. Broken evidence always reads unknown.
    pub fn author(&self) -> Author {
        self.lineage().map_or(Author::Unknown, |_| self.current.record.class)
    }

    /// Verifies every source, identity and link. Returns the full parent-first lineage for OV-5. The shipped module may
    /// have another text by now: whether the document still fits it is for the check to say ([`super::Kept::fits`]).
    pub fn lineage(&self) -> Result<Vec<String>, Problem> {
        let record = self.current.record;
        let denied = || problem(NOT_GRANTED, &record.key.module);
        if self.parents.len() >= MAX_ANCESTORS {
            return Err(denied());
        }
        self.current.verify()?;
        let Some(origin) = record.origin() else {
            return if self.parents.is_empty() { Ok(Vec::new()) } else { Err(denied()) };
        };
        target(catalogue(), &origin.module)?;
        let mut seen = BTreeSet::from([&record.key.module]);
        let mut line = Vec::new();
        let mut expected = record.parent();
        for parent in self.parents {
            let r = parent.record;
            if expected != Some(&r.key) || r.origin() != Some(origin) || !seen.insert(&r.key.module) {
                return Err(denied());
            }
            parent.verify()?;
            line.push(r.key.module.clone());
            expected = r.parent();
        }
        if expected != Some(origin) {
            return Err(denied());
        }
        line.push(origin.module.clone());
        Ok(line)
    }

    /// Forks a verified shipped source or fork, replacing only the header name.
    /// The host allocates an unused ID and retains the parent snapshots.
    pub fn fork_as(&self, id: &str) -> Result<(Origin, Vec<u8>), Problem> {
        let record = self.current.record;
        let line = self.lineage()?;
        let origin = record.origin().unwrap_or(&record.key);
        if !matches!(record.class, Author::BuiltIn | Author::ForkedBuiltIn)
            || line.len() >= MAX_ANCESTORS
            || !legal(id)
            || catalogue().contains_key(id)
            || id == record.key.module
            || line.iter().any(|n| n == id)
        {
            return Err(problem(NOT_GRANTED, &record.key.module));
        }
        target(catalogue(), &origin.module)?;
        let source = self.current.bytes;
        let span = parse(source, &record.key.module)?.module.unwrap().name.loc.0;
        let length = source.len() - (span.end - span.start) + id.len();
        if length > MAX_SOURCE {
            return Err(problem(CONTRACT_MISMATCH, id));
        }
        let mut bytes = Vec::with_capacity(length);
        bytes.extend_from_slice(&source[..span.start]);
        bytes.extend_from_slice(id.as_bytes());
        bytes.extend_from_slice(&source[span.end..]);
        let fork = Origin {
            key: Key { module: id.into(), source: sha256(&bytes) },
            class: Author::ForkedBuiltIn,
            parent: Some(record.key.clone()),
            origin: Some(origin.clone()),
        };
        Ok((fork, bytes))
    }
}
