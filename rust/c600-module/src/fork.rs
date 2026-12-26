//! Shipped source catalogue and explicit, digest-pinned replacement checks (C3).
//! Catalogue membership is separate from the host's authority to run built-in code.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

mod kept;
mod origin;
mod script;
pub use kept::*;
pub use origin::*;
pub use script::*;

use kept::within;

use c600_check::{Grant, Policy};
use c600_digest::sha256;
use c600_run::provenance::{canonical, hex, Author, Json, Pin, Profile};
use c600_syntax::ast::{DeclKind, Item};
use c600_syntax::{lexemes, LexemeKind, ParsedFile};

use crate::code::{CONTRACT_MISMATCH, DEPENDENCY_MISSING, DIGEST_MISMATCH, NOT_GRANTED};
use crate::form::unhex;
use crate::policy::SHIPPED;
use crate::{resolve, Candidate, CheckReference, Dependency, Entry, Files, HostPolicy, Identity, Manifest, Modules};

/// A stable refusal and its subject. Consumers never have to parse a diagnostic.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub code: &'static str,
    pub module: String,
    pub entry: Option<String>,
}

fn problem(code: &'static str, module: &str) -> Problem {
    Problem { code, module: module.into(), entry: None }
}

impl Problem {
    fn at(mut self, entry: &str) -> Self {
        self.entry = Some(entry.into());
        self
    }
}

/// The exact compiled bytes and the first reason the whole target is read-only, if any.
#[derive(Debug)]
pub struct Shipped {
    pub source: &'static [u8],
    pub digest: [u8; 32],
    pub ruling: Result<(), Problem>,
}

// The other product surfaces are readable. They confer no solving-profile authority.
const OTHER_SOURCES: &[&str] = &[
    include_str!("../../c600-jumble-tool/src/jumble_admissibility.6cs"),
    include_str!("../../c600-jumble-tool/src/jumble_checker.6cs"),
    include_str!("../../c600-jumble-tool/src/jumble_corrections.6cs"),
    include_str!("../../c600-jumble-tool/src/jumble_covers.6cs"),
    include_str!("../../c600-jumble-tool/src/jumble_crossing.6cs"),
    include_str!("../../c600-jumble-tool/src/jumble_end_tests.6cs"),
    include_str!("../../c600-jumble-tool/src/jumble_heights.6cs"),
    include_str!("../../c600-jumble-tool/src/jumble_nu.6cs"),
    include_str!("../../c600-jumble-tool/src/jumble_protection.6cs"),
    include_str!("../../c600-jumble-tool/src/jumble_repair.6cs"),
    include_str!("../../c600-jumble-tool/src/jumble_rim.6cs"),
    include_str!("../../c600-jumble-tool/src/jumble_straddlers.6cs"),
    include_str!("../../c600-jumble-tool/src/jumble_units.6cs"),
    include_str!("../../c600-jumble-tool/src/jumble_word_checks.6cs"),
    include_str!("../../c600-jumble-tool/src/menu_traces.6cs"),
    include_str!("../../c600-jumble-tool/src/menu_word_keys.6cs"),
    include_str!("../../c600-jumble-tool/src/menu_words.6cs"),
    include_str!("../../c600-repr/src/representations.6cs"),
    include_str!("../../c600-tools/src/full_600_cell.6cs"),
];

fn ruling(policy: &HostPolicy, name: &str, source: &[u8]) -> Result<(), Problem> {
    let parsed = c600_syntax::parse(source);
    if !parsed.diagnostics.is_empty() || parsed.module.as_ref().is_none_or(|h| h.name.text != name) {
        return Err(problem(CONTRACT_MISMATCH, name));
    }
    let mut count = 0;
    for item in &parsed.items {
        match item {
            Item::Decl(d) if d.exported => {
                if d.kind != DeclKind::Fn || !policy.table().admits_function(name, &d.name.text) {
                    return Err(problem(NOT_GRANTED, name).at(&d.name.text));
                }
                count += 1;
            }
            Item::Type(t) if t.exported => return Err(problem(NOT_GRANTED, name).at(&t.name.text)),
            Item::Import(i) => return Err(problem(NOT_GRANTED, name).at(&i.alias.text)),
            _ => {}
        }
    }
    if count == 0 || policy.research().contains(name) {
        return Err(problem(NOT_GRANTED, name));
    }
    Ok(())
}

/// Lists product scripts by declared name. Only verified library members can be replaceable.
pub fn catalogue() -> &'static BTreeMap<String, Shipped> {
    static ROWS: LazyLock<BTreeMap<String, Shipped>> = LazyLock::new(build_catalogue);
    &ROWS
}

fn build_catalogue() -> BTreeMap<String, Shipped> {
    let policy = HostPolicy::v1();
    let mut rows = BTreeMap::new();
    for (name, text) in SHIPPED {
        let source = text.as_bytes();
        rows.insert(name.into(), Shipped { source, digest: sha256(source), ruling: ruling(&policy, name, source) });
    }
    for text in OTHER_SOURCES {
        let source = text.as_bytes();
        let name = c600_syntax::parse(source).module.expect("compiled product header").name.text;
        let ruling = Err(problem(NOT_GRANTED, &name));
        rows.insert(name, Shipped { source, digest: sha256(source), ruling });
    }
    rows
}

/// Per editable source, before lexing or copying.
pub const MAX_SOURCE: usize = 256 * 1024;
const MAX_NAME: usize = 128;
const MAX_ITEMS: usize = 32;

fn bounded(name: &str) -> Result<(), Problem> {
    if name.is_empty() || name.len() > MAX_NAME {
        return Err(problem(CONTRACT_MISMATCH, "<name>"));
    }
    Ok(())
}

fn parse(source: &[u8], subject: &str) -> Result<ParsedFile, Problem> {
    if source.len() > MAX_SOURCE {
        return Err(problem(CONTRACT_MISMATCH, subject));
    }
    let text = c600_syntax::pinned(source).map_err(|d| problem(d.code, subject))?;
    // Bound recursive parser input before constructing the AST. Trivia and quoted text are inert.
    let mut depth = 0usize;
    for token in lexemes(text).0 {
        match token.text.as_str() {
            "{" | "(" | "[" | "<" => depth += 1,
            "}" | ")" | "]" | ">" => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth > 32 || (token.kind == LexemeKind::Name && token.text.len() > MAX_NAME) {
            return Err(problem(CONTRACT_MISMATCH, subject));
        }
    }
    let file = c600_syntax::parse(source);
    if let Some(d) = file.diagnostics.first() {
        return Err(problem(d.code, subject));
    }
    let header = file.module.as_ref().ok_or_else(|| problem(CONTRACT_MISMATCH, subject))?;
    if header.stage.is_some() {
        return Err(problem(CONTRACT_MISMATCH, &header.name.text));
    }
    Ok(file)
}

/// Host metadata for one explicitly managed import. All three fields must still agree.
#[derive(Clone, Copy, Debug)]
pub struct Managed<'a> {
    pub target: &'a str,
    pub alias: &'a str,
    pub base: [u8; 32],
}

/// A target's selected source for deriving import bytes.
#[derive(Clone, Copy, Debug)]
pub struct Active<'a> {
    pub target: &'a str,
    pub document: Document<'a>,
}

/// Exact in-memory inputs to the verifier, plus the effective pins in source order.
#[derive(Debug)]
pub struct Materialized {
    pub files: Files,
    pub manifest: Vec<u8>,
    pub lock: Vec<u8>,
    pub effective: Vec<Dependency>,
}

fn target<'a>(rows: &'a BTreeMap<String, Shipped>, name: &str) -> Result<&'a Shipped, Problem> {
    bounded(name)?;
    let row = rows.get(name).ok_or_else(|| problem(DEPENDENCY_MISSING, name))?;
    row.ruling.clone()?;
    Ok(row)
}

fn materialize(
    parsed: &ParsedFile,
    root: &[u8],
    managed: &[Managed],
    choices: &BTreeMap<&str, &[u8]>,
) -> Result<Materialized, Problem> {
    let header = parsed.module.as_ref().unwrap();
    let module = &header.name.text;
    let rows = catalogue();
    let mut pending = BTreeMap::new();
    for m in managed {
        bounded(m.alias)?;
        let row = target(rows, m.target)?;
        if m.base != row.digest {
            return Err(problem(DIGEST_MISMATCH, m.target).at(m.alias));
        }
        if pending.insert(m.alias, m).is_some() {
            return Err(problem(CONTRACT_MISMATCH, module).at(m.alias));
        }
    }
    let mut derived = root.to_vec();
    let mut files = Files::new();
    let mut effective = Vec::new();
    let mut aliases = BTreeSet::new();
    let mut edits = Vec::new();
    for item in &parsed.items {
        let Item::Import(i) = item else { continue };
        let alias = &i.alias.text;
        if effective.len() >= MAX_ITEMS || !aliases.insert(alias) {
            return Err(problem(CONTRACT_MISMATCH, module).at(alias));
        }
        let pin = unhex(&i.digest).ok_or_else(|| problem(DIGEST_MISMATCH, module).at(alias))?;
        let bytes = if let Some(m) = pending.remove(alias.as_str()) {
            if pin != m.base {
                return Err(problem(DIGEST_MISMATCH, m.target).at(alias));
            }
            let bytes = choices.get(m.target).copied().unwrap_or(rows[m.target].source);
            if sha256(bytes) != pin {
                let span = i.loc.0;
                let text = std::str::from_utf8(&root[span.start..span.end]).expect("pinned source");
                let token = lexemes(text)
                    .0
                    .into_iter()
                    .find(|t| t.kind == LexemeKind::Text)
                    .ok_or_else(|| problem(CONTRACT_MISMATCH, module).at(alias))?;
                let range = span.start + token.span.start + 1..span.start + token.span.end - 1;
                edits.push((range, hex(&sha256(bytes))));
            }
            bytes
        } else {
            let (name, row) = rows
                .iter()
                .find(|(_, r)| r.digest == pin)
                .ok_or_else(|| problem(DEPENDENCY_MISSING, module).at(alias))?;
            // Only the library is in the host's shipped set. A readable product
            // surface must never be lowered as the caller's own implementation.
            if !SHIPPED.iter().any(|(id, _)| *id == name) {
                return Err(problem(NOT_GRANTED, name).at(alias));
            }
            row.source
        };
        let path = format!("src/dep{}.6cs", effective.len());
        files.entries.insert(path, bytes.to_vec());
        effective.push(Dependency { alias: alias.clone(), source: sha256(bytes) });
    }
    if let Some((alias, _)) = pending.first_key_value() {
        return Err(problem(DEPENDENCY_MISSING, module).at(alias));
    }
    for (range, digest) in edits.into_iter().rev() {
        derived.splice(range, digest.bytes());
    }
    let manifest = Manifest {
        module: module.clone(),
        edition: c600_syntax::EDITION.into(),
        source: sha256(&derived),
        dependencies: effective.clone(),
        capabilities: header.requires.iter().map(|r| r.text.clone()).collect(),
        boundary: None,
        principle: None,
        supports: vec![Identity::full()],
    }
    .bytes();
    files.entries.insert("src/root.6cs".into(), derived);
    let lock = resolve(&manifest, &files).map_err(|e| problem(e.code, module))?.bytes();
    Ok(Materialized { files, manifest, lock, effective })
}

/// Checks the complete shipped interface. Body checks and solving admission follow at preparation.
pub fn compatible(name: &str, source: &[u8]) -> Result<(), Problem> {
    bounded(name)?;
    let file = parse(source, name)?;
    check_exports(catalogue(), name, &file)
}

fn check_exports(rows: &BTreeMap<String, Shipped>, name: &str, file: &ParsedFile) -> Result<(), Problem> {
    let base = target(rows, name)?;
    let module = &file.module.as_ref().unwrap().name.text;
    if rows.contains_key(module) {
        return Err(problem(NOT_GRANTED, module));
    }
    let mismatch = |entry: &str| problem(CONTRACT_MISMATCH, module).at(entry);
    let mut exports = BTreeMap::new();
    for item in &file.items {
        match item {
            // Every eligible shipped module is a leaf. No extra import, even if unused.
            Item::Import(i) => return Err(mismatch(&i.alias.text)),
            Item::Decl(d) if d.exported => {
                if exports.insert(&d.name.text, d).is_some() {
                    return Err(mismatch(&d.name.text));
                }
            }
            Item::Type(t) if t.exported => return Err(mismatch(&t.name.text)),
            _ => {}
        }
    }
    for item in &c600_syntax::parse(base.source).items {
        let Item::Decl(d) = item else { continue };
        if !d.exported {
            continue;
        }
        let other = exports.get(&d.name.text).ok_or_else(|| mismatch(&d.name.text))?;
        // TypeExpr equality ignores source locations. Parameter names are local to the body.
        if d.kind != other.kind
            || d.generics != other.generics
            || d.result != other.result
            || !d.params.iter().map(|p| &p.ty).eq(other.params.iter().map(|p| &p.ty))
            || d.effects.len() != other.effects.len()
            || d.effects.iter().any(|e| !other.effects.contains(e))
        {
            return Err(mismatch(&d.name.text));
        }
    }
    Ok(())
}

/// Trusted host inputs to one explicit check. Only managed imports consult active mappings.
#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    pub root: Document<'a>,
    pub managed: &'a [Managed<'a>],
    pub active: &'a [Active<'a>],
}

/// The host compares all three fields, even when the executable bytes are unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Receipt {
    pub author: Author,
    pub digest: [u8; 32],
    pub reference: CheckReference,
}

/// A fresh, inactive candidate set. Activation and publication belong to the caller.
pub struct Prepared {
    pub modules: Modules,
    pub candidate: Candidate,
    pub package: Materialized,
    author: Author,
}

impl Prepared {
    /// Values to retain alongside the original inputs for independent verification.
    pub fn receipt(&self) -> Receipt {
        Receipt { author: self.author, digest: self.candidate.digest, reference: self.candidate.reference }
    }
}

fn evidence(doc: Document) -> Json {
    Json::List(
        std::iter::once(&doc.current)
            .chain(doc.parents)
            .map(|s| Json::text(&hex(&sha256(&s.record.bytes()))))
            .collect(),
    )
}

fn policy_for(doc: Document, policy: HostPolicy) -> Result<HostPolicy, Problem> {
    let record = doc.current.record;
    let name = &record.key().module;
    let line = doc.lineage()?;
    match record.class {
        Author::ForkedBuiltIn => {
            let parents: Vec<_> = line.iter().map(String::as_str).collect();
            Ok(policy.with_lineage(name, &parents))
        }
        Author::Own | Author::Imported => Ok(policy),
        Author::BuiltIn | Author::Unknown => Err(problem(NOT_GRANTED, name)),
    }
}

fn check(request: Request, policy: HostPolicy, contract: Pin, checker: Pin) -> Result<Prepared, Problem> {
    let root = request.root;
    let record = root.current.record;
    let module = &record.key().module;
    let author = record.class;
    let file = parse(root.current.bytes, module)?;
    if let Some(base) = record.origin() {
        check_exports(catalogue(), &base.module, &file)?;
    }
    let mut entries = Vec::new();
    for item in &file.items {
        if let Item::Decl(d) = item {
            if !d.exported {
                continue;
            }
            if entries.len() >= MAX_ITEMS {
                return Err(problem(CONTRACT_MISMATCH, module).at(&d.name.text));
            }
            entries.push(Entry {
                module: module.clone(),
                function: d.name.text.clone(),
                author,
                profile: Profile::Solving,
                grant: Grant::none(),
                policy: Policy::interim(),
            });
        }
    }
    let (package, origin) = assembled(request, &file)?;
    let modules = Modules::new(Identity::full(), contract, checker, Grant::none()).with_policy(Some(policy));
    let candidate = modules
        .check_with_origin(modules.policy(), &package.manifest, &package.lock, &package.files, &entries, origin)
        .map_err(|(e, entry)| Problem { code: e.code, module: module.clone(), entry: entry.map(str::to_owned) })?;
    Ok(Prepared { modules, candidate, package, author })
}

/// The package of `request`, whose root reads as `file`, and the evidence of where its texts came from.
fn assembled(request: Request, file: &ParsedFile) -> Result<(Materialized, Option<[u8; 32]>), Problem> {
    let Request { root, managed, active } = request;
    let choices = active.iter().map(|a| (a.target, a.document.current.bytes)).collect();
    let package = materialize(file, root.current.bytes, managed, &choices)?;
    // Closure identity covers the derived root. The check also covers the editable root,
    // managed aliases, selected origin records and every parent revision, in stable order.
    let origin = if managed.is_empty() && root.current.record.class != Author::ForkedBuiltIn {
        None
    } else {
        let mut aliases = BTreeMap::new();
        for m in managed {
            let selected = active.iter().find(|a| a.target == m.target);
            aliases.insert(
                m.alias.to_string(),
                Json::object([
                    ("target", Json::text(m.target)),
                    ("base", Json::text(&hex(&m.base))),
                    ("replacement", selected.map_or(Json::Null, |a| evidence(a.document))),
                ]),
            );
        }
        let value = Json::object([("root", evidence(root)), ("imports", Json::Object(aliases))]);
        Some(sha256(&canonical(&value)))
    };
    Ok((package, origin))
}

/// Checks each selected fork as a standalone solving root before admitting it as a dependency.
/// A fork that takes a shipped module's place is refused what that module does not do ([`Kept::fits`]).
/// Returns a fresh module set and never changes an active version.
pub fn prepare(request: Request, contract: Pin, checker: Pin) -> Result<Prepared, Problem> {
    let module = &request.root.current.record.key().module;
    if request.managed.len() > MAX_ITEMS
        || request.active.len() > MAX_ITEMS
        || contract.version.len() > MAX_NAME
        || checker.version.len() > MAX_NAME
    {
        return Err(problem(CONTRACT_MISMATCH, module));
    }
    let policy = policy_for(request.root, HostPolicy::v1())?;
    let policy = stand_in(request, policy, &contract, &checker)?;
    check(request, policy, contract, checker)
}

/// `policy` with every fork of `request` that takes the place of a module which its root manages, each one checked alone.
fn stand_in(request: Request, mut policy: HostPolicy, contract: &Pin, checker: &Pin) -> Result<HostPolicy, Problem> {
    let mut targets = BTreeSet::new();
    let mut names = BTreeSet::from([&request.root.current.record.key().module]);
    for a in request.active {
        bounded(a.target)?;
        if !targets.insert(a.target) {
            return Err(problem(CONTRACT_MISMATCH, a.target));
        }
        if !request.managed.iter().any(|m| m.target == a.target) {
            continue;
        }
        let fork = a.document.current.record;
        if fork.origin().map(|k| k.module.as_str()) != Some(a.target) {
            return Err(problem(NOT_GRANTED, &fork.key().module));
        }
        if !names.insert(&fork.key().module) {
            return Err(problem(CONTRACT_MISMATCH, &fork.key().module));
        }
        policy = policy_for(a.document, policy)?;
        let standalone = Request { root: a.document, managed: &[], active: &[] };
        let alone = check(standalone, policy.clone(), contract.clone(), checker.clone())?;
        within(a.target, &fork.key().module, &alone.package)?;
    }
    Ok(policy)
}

/// Rebuilds from host-owned records and snapshots. No editor-provided policy, lock,
/// derived text, entry list or author is used to perform the check.
pub fn recompute(recorded: Request, expected: &Receipt, contract: Pin, checker: Pin) -> Result<Prepared, Problem> {
    let rebuilt = prepare(recorded, contract, checker)?;
    if rebuilt.author != expected.author {
        return Err(problem(NOT_GRANTED, &rebuilt.candidate.module));
    }
    if rebuilt.receipt() != *expected {
        return Err(problem(DIGEST_MISMATCH, &rebuilt.candidate.module));
    }
    Ok(rebuilt)
}
