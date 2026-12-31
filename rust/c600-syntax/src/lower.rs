//! Lowering parsed files into the IR draft (LG1.8, LG4.12).
//!
//! The IR's operations are reserved names called like functions, and every IR node keeps the source range it came
//! from, keyed by the node's path: the path the checker's diagnostics carry. A draft with syntax diagnostics or
//! recovery holes does not lower (LG1.5). What the IR draft cannot hold yet is refused with a message that names
//! what it waits for.
//!
//! The identity tower and the domain families (T1 drafts until the IR freeze, PHS.49) lower as written: their types
//! with static indices (`State<Jumbling>`, `Digest<Full, labels>`), a module's sum types (`type Shape { ... }`) and
//! their constructors, the built-in constructors with their type as a type argument (`total<Partial<Nat>>(x)`), the
//! kernel rows with their indices as type arguments (`project<labels>(s)`, `check<exact_pose>(s)`), and a `match` on
//! constructor patterns as a case. The built-in constructors and the operations with a static index are no reserved
//! names: a call with type arguments names them. Lowering does not type its operands, so a kernel row's declared type
//! is the checker's unknown type, which the checker replaces with the type the row returns.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use c600_ir::Expr as Ir;
use c600_ir::{
    Accounting, Callee, Capability, ChildCaps, CostUnit, Effect, EffectBound, EndTest, ExactRole, Field, FnKind, FnTy,
    Function, Goal, KernelOp, Level, Lit, Module, ModuleKind, Order, Param, Prim, Program, Puzzle, QTy, ReceiptField,
    RotationOp, StageDecl, StageKind, StageOp, Ty,
};

use crate::ast::*;
use crate::Span;

/// Words a program cannot bind.
const KEYWORDS: [&str; 10] = ["fn", "let", "return", "match", "true", "false", "q5", "word", "menu", "_"];

/// The IR's operations, called like functions. A program cannot bind these names either.
const BUILTINS: [&str; 100] = [
    "if",
    "display_if",
    "exact_add",
    "exact_less",
    "exact_eq",
    "and",
    "or",
    "not",
    "approx24",
    "approx53",
    "approx113",
    "to_exact",
    "approx_add",
    "approx_less",
    "approx_and",
    "approx_not",
    "tag",
    "colour",
    "target",
    // Captured bytes and their decoding, and the decoding of bytes the code holds (LP2 drafts; DET.62).
    "bytes",
    "text_decode",
    "text_decode_hex",
    // A compressed word streamed in semantic chunks, and its literal digest (LP2 drafts; DET.63).
    "word_stream",
    "stream_digest",
    "read_snapshot",
    "publish_view",
    "write_workspace",
    "propose",
    "receipt_id",
    "receipt_base",
    "receipt_effect",
    "receipt_protection",
    "receipt_end_state",
    "receipt_n",
    "receipt_error",
    "use_budget",
    "use_goal",
    "use_evidence",
    "used_steps",
    "unused_steps",
    "budget_status",
    "declassified",
    "file_read",
    "file_write",
    "random_draw",
    "read_clock",
    // Lists and words (LP2 drafts).
    "list",
    "length",
    "index",
    "push",
    "concat",
    "inverse",
    "conjugate",
    "commutator",
    "compose",
    "word_key",
    // LB1.10's trace key (LP2 draft).
    "trace_key",
    // Sets and maps (LP2 drafts).
    "set",
    "map",
    "contains",
    "insert",
    "lookup",
    "elements",
    "keys",
    "entries",
    // Compressed words (LP2 drafts).
    "compress",
    "expand",
    // Exact multiplication and the pointwise assertion (LP2 drafts; DET.57, DET.55).
    "exact_mul",
    "assert",
    // A Q(√5) value's canonical triple and its construction (LP2 drafts; ADR-L03.6, PS1.4).
    "q5_parts",
    "q5_of",
    // Generators as values (LP2 drafts; DET.61).
    "rng_init",
    "rng_draw",
    // Child scopes (LP2 draft; DET.60).
    "child",
    // Bounded loops (LP2 draft; DET.55).
    "repeat",
    // Finite fields (KN3.2; LP2 drafts).
    "to_f2",
    "to_f5",
    "residue",
    "field_add",
    "field_sub",
    "field_neg",
    "field_mul",
    "field_inverse",
    // A stage module's operations (RPI.70; LP2 draft): they lower only in a stage module.
    "approx_sub",
    "approx_mul",
    "approx_div",
    "approx_neg",
    "approx_abs",
    "approx_sqrt",
    "approx_sin",
    "approx_cos",
    "approx_exp2",
    "approx_log2",
    "exclude",
    // The identity tower's kernel rows without a static index and LG2.6's cost value (T1 drafts); the rows with one
    // are `INDEXED`.
    "digest",
    "derive",
    "import",
    "reachability",
    "cost_value",
    // KN3.8's resolution of a rotation request (T3 draft), a kernel row without a static index.
    "resolve",
];

/// The identity tower's operations whose static index is a type argument (T1 drafts): the kernel rows
/// `snapshot<Full>()`, `project<labels>(s)`, `compare<labels>(a, b)` and `check<exact_pose>(s)`, LG2.11's
/// `imply<sticker_test>(h)` and LG2.6's `to_cost<Full, generator>(n)`, and the rotation request literal
/// `rotation<menu_direct>(cap, "line")` (T3 draft), whose operation is its static part. Like the built-in constructors
/// they are no reserved names: a call with type arguments names the operation, since a function takes none, and a
/// program may still bind `check`, `compare` or `rotation`.
const INDEXED: [&str; 7] = ["snapshot", "project", "compare", "check", "imply", "to_cost", "rotation"];

/// The constructors of the built-in sum types `Verdict`, `Partial`, `Reachability` and `Derivation` (T1 drafts). A
/// call names its type as a type argument, since lowering cannot infer the indices. A pattern names only the
/// constructor. These are no reserved names: a program may still bind `total` or `open`.
const CONSTRUCTORS: [&str; 13] = [
    "yes",
    "no",
    "unknown",
    "total",
    "partial",
    "undefined",
    "witnessed",
    "by_theorem",
    "promised",
    "refuted",
    "open",
    "derived",
    "refused",
];

/// The type constructors lowering reads: the draft's own and the identity tower's (T1 drafts).
const TYPE_CONSTRUCTORS: [&str; 17] = [
    "Display",
    "Approx",
    "List",
    "Set",
    "Map",
    "Piece",
    "Sticker",
    "Slot",
    "Digest",
    "LevelValue",
    "State",
    "Reachability",
    "Verdict",
    "Partial",
    "Holds",
    "Cost",
    "Derivation",
];

/// The named orders of an ordered collection result (LG4.3; LP2 draft). A program cannot bind these names either.
const ORDERS: [&str; 2] = ["ascending", "descending"];

/// The effect names of an `effects` list (LG3.1). `file` and `random` also name their capability (LG3.8).
const EFFECTS: [&str; 5] = ["snapshot", "view", "workspace", "preview", "budget"];

const BASE_TYPES: [&str; 31] = [
    "Unit",
    "Bool",
    "Nat",
    "Int",
    "Rat",
    "Q5",
    "Text",
    "Word",
    "Target",
    "Budget",
    "Status",
    "Colour",
    "ApproxBool",
    "Receipt",
    "WordEqualityKey",
    "TraceEqualityKey",
    "CompressedWord",
    "MenuWord",
    // The verdicts of LB3.2's three end tests (LP2 draft); the tests' own names stay the goals' (LG2.10).
    "RetainedCheckpointVerdict",
    "LabelCheckpointVerdict",
    "StickerTestVerdict",
    // DET.61's generator (LP2 draft).
    "Generator",
    "F2",
    "F5",
    // DET.62's captured bytes (LP2 draft).
    "Bytes",
    // DET.63's word stream (LP2 draft).
    "WordStream",
    // The identity tower's types without an index (T1 drafts).
    "Pose",
    "PoseTableIndex",
    "PoseTable",
    "Evidence",
    // A rotation request (T3 draft).
    "RotationRequest",
];

fn reserved(name: &str) -> bool {
    KEYWORDS.contains(&name) || BUILTINS.contains(&name) || ORDERS.contains(&name)
}

/// The words a program cannot bind, read-only: the list lowering itself checks (LP2 draft; the keywords freeze with
/// the syntax, PHS.49). A host's completion list (LX-4) reads it here instead of keeping a copy.
pub fn keywords() -> &'static [&'static str] {
    &KEYWORDS
}

/// The IR's operations that a program calls like functions, read-only: the list lowering itself checks, stage-module
/// operations included (RPI.70). A program cannot bind these names. Like [`keywords`], it is a draft that freezes
/// with the syntax and the IR (PHS.49).
pub fn builtins() -> &'static [&'static str] {
    &BUILTINS
}

/// The base types lowering reads, read-only (LP2 drafts that freeze with the syntax and the IR, PHS.49), for a host's
/// completion list (EV1.3).
pub fn base_types() -> &'static [&'static str] {
    &BASE_TYPES
}

/// The type constructors lowering reads: `Display<T>`, `Approx<P>`, `List<T>`, `Set<T>` and `Map<K, V>`, and the
/// identity tower's (T1 drafts): `Piece<P>`, `Sticker<P>`, `Slot<P>`, `Digest<P, L>`, `LevelValue<P, L>`, `State<P>`,
/// `Reachability<P>`, `Verdict<P, L>` and `Verdict<P, L, G>`, `Partial<T>`, `Holds<P, G>`, `Cost<P, U>` and
/// `Derivation<P>`. `WordEqualityKey` is a base type that may name its puzzle, `WordEqualityKey<Jumbling>`.
pub fn type_constructors() -> &'static [&'static str] {
    &TYPE_CONSTRUCTORS
}

/// The static indices of the identity tower's types and kernel rows, written as type arguments (T1 drafts; the IR's
/// own names): the puzzles `Full` and `Jumbling`, KN1.7's levels, LG2.10's goals and LG2.6's cost units; and a
/// rotation request literal's menu operations `menu_direct` and `menu_drag` (T3 draft).
pub fn type_indices() -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Puzzle::ALL.iter().map(|p| p.name()).collect();
    out.extend(Level::ALL.iter().map(|l| l.name()));
    out.extend(Goal::ALL.iter().map(|g| g.name()));
    out.extend(CostUnit::ALL.iter().map(|u| u.name()));
    out.extend(RotationOp::ALL.iter().map(|o| o.name()));
    out
}

/// The constructors of the built-in sum types (T1 drafts), which a call names with its type as a type argument. A
/// program may bind these names.
pub fn constructors() -> &'static [&'static str] {
    &CONSTRUCTORS
}

/// The identity tower's operations whose static index is a type argument (T1 drafts): `snapshot`, `project`,
/// `compare`, `check`, `imply` and `to_cost`. A call with type arguments names them; a program may bind these names.
pub fn indexed_operations() -> &'static [&'static str] {
    &INDEXED
}

/// The precisions an `Approx` type takes.
pub fn precisions() -> &'static [&'static str] {
    &["P24", "P53", "P113"]
}

/// The effect names of an `effects` list (LG3.1); `file` and `random` are also capabilities.
pub fn effect_names() -> &'static [&'static str] {
    &EFFECTS
}

/// The capability names of a `requires` list and an `effects` list (LG3.8).
pub fn capability_names() -> &'static [&'static str] {
    &["file", "clock", "random", "network", "process", "session_file"]
}

/// The named orders of a listing (LG4.3; LP2 draft), which a program cannot bind.
pub fn orders() -> &'static [&'static str] {
    &ORDERS
}

/// Whether a type is or holds a function. The LP2 draft's lists hold none, so a callable's needs never hide in one;
/// nor does a `Partial` or a sum type's payload (T1 drafts).
fn holds_callable(ty: &Ty) -> bool {
    match ty {
        Ty::Fn(_) => true,
        Ty::Record(fields) => fields.iter().any(|(_, f)| holds_callable(&f.ty)),
        other => other.parts().into_iter().any(|e| holds_callable(&e.ty)),
    }
}

/// The type a kernel row declares in the IR: the checker's unknown type (`c600-check`'s `unknown()`, the type
/// variable `_` that no source names). Lowering does not type the row's arguments, so it cannot know the row's result;
/// the checker gives the row the type it computes (T1 draft).
fn inferred() -> QTy {
    QTy { ty: Ty::Var("_".into()), display: false }
}

/// Whether a set element or a map key may have this type (LG2.20; LP2 draft): exact and without the display qualifier
/// at any depth, and without a function, a receipt, `Unit`, a type parameter, a compressed word or an end test's
/// verdict, so that its canonical key order is defined (DET.9) and a verdict is only ever matched (LG2.9). An F2 or
/// F5 element may be a key: its key order is the field, then the residue (LP2 draft).
fn key_type(q: &QTy) -> bool {
    !q.display
        && match &q.ty {
            Ty::Unit
            | Ty::Approx(_)
            | Ty::ApproxBool
            | Ty::Fn(_)
            | Ty::Receipt
            | Ty::Var(_)
            | Ty::CompressedWord
            | Ty::EndTest(_)
            | Ty::RotationRequest => false,
            Ty::Record(fields) => fields.iter().all(|(_, f)| key_type(f)),
            other => other.elements().into_iter().all(key_type),
        }
}

fn capability(name: &str) -> Option<Capability> {
    Some(match name {
        "file" => Capability::File,
        "clock" => Capability::Clock,
        "random" => Capability::Randomness,
        "network" => Capability::Network,
        "process" => Capability::Process,
        "session_file" => Capability::SessionFile,
        _ => return None,
    })
}

/// A lowered program and, for each module, where its IR came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lowered {
    pub program: Program,
    pub sources: Vec<SourceMap>,
}

impl Lowered {
    pub fn source(&self, module: &str) -> Option<&SourceMap> {
        self.sources.iter().find(|s| s.module == module)
    }
}

/// Where a module's IR came from (LG4.12): the SHA-256 of its pinned source, each function's declaration range, and
/// the source range of each IR node of each function body, keyed by path text ("root" or dot-joined child indices,
/// as in the checker's diagnostics).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SourceMap {
    pub module: String,
    pub digest: String,
    pub declarations: BTreeMap<String, Span>,
    pub paths: BTreeMap<String, BTreeMap<String, Span>>,
}

impl SourceMap {
    /// The source range of the node at `path` in `function`'s body.
    pub fn span(&self, function: &str, path: &str) -> Option<Span> {
        self.paths.get(function)?.get(path).copied()
    }
}

/// Why a set of parsed files does not lower.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LowerError {
    pub module: Option<String>,
    pub span: Option<Span>,
    pub message: String,
}

impl fmt::Display for LowerError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if let Some(m) = &self.module {
            write!(f, "module {m}: ")?;
        }
        if let Some(s) = self.span {
            write!(f, "{}:{}: ", s.line, s.column)?;
        }
        f.write_str(&self.message)
    }
}

impl std::error::Error for LowerError {}

fn error(module: &str, span: Span, message: impl Into<String>) -> LowerError {
    LowerError { module: Some(module.into()), span: Some(span), message: message.into() }
}

/// What a module declares: its functions, each with what a call of it needs, its import aliases, and its sum types and
/// their constructors (T1 drafts).
struct Scope {
    name: String,
    /// Whether the module is a stage module, the only place a stage operation lowers (RPI.68).
    stage: bool,
    functions: BTreeMap<String, Signature>,
    aliases: BTreeMap<String, String>,
    /// Each declared sum type and whether the module exports it.
    types: BTreeMap<String, bool>,
    /// Each constructor and its type's name. A module's constructor names are unique among its constructors and
    /// functions, so a call or a pattern names one.
    ctors: BTreeMap<String, String>,
}

/// What a call of a module function needs: one argument per parameter and, from another module, an export.
#[derive(Clone, Copy)]
struct Signature {
    params: usize,
    exported: bool,
}

/// Lowers a set of parsed files, one module each, into one program. Imports resolve by source digest among the
/// given files.
pub fn lower(files: &[ParsedFile]) -> Result<Lowered, LowerError> {
    let mut digests = BTreeMap::new();
    let mut headers = Vec::new();
    for file in files {
        let refused = || LowerError {
            module: file.module.as_ref().map(|m| m.name.text.clone()),
            span: file.diagnostics.iter().find_map(|d| d.span),
            message: "a draft with syntax diagnostics or recovery holes does not lower (LG1.5)".into(),
        };
        if !file.diagnostics.is_empty() || !file.holes.is_empty() {
            return Err(refused());
        }
        let (Some(digest), Some(header)) = (&file.digest, &file.module) else { return Err(refused()) };
        let name = &header.name.text;
        if headers.iter().any(|(_, h, _): &(_, &ModuleHeader, _)| h.name.text == *name) {
            return Err(error(name, header.name.loc.0, format!("two given files declare module `{name}`")));
        }
        digests.insert(digest.as_str(), name.as_str());
        headers.push((file, header, digest));
    }
    let mut scopes = Vec::new();
    let mut capabilities = Vec::new();
    let mut kinds = Vec::new();
    let mut written = Vec::new();
    for (file, header, _) in &headers {
        capabilities.push(requires(header)?);
        let kind = module_kind(header)?;
        let mut scope = declare(file, header, &digests)?;
        // The functions of a stage in GLSL come from its text, and another module calls them as any others.
        let glsl = match (header.stage.as_ref().and_then(|s| s.glsl.as_ref()), &kind) {
            (Some(glsl), ModuleKind::Stage(stage)) => {
                Some(crate::glsl::lower(glsl, stage.kind).map_err(|r| error(&scope.name, r.span, r.message))?)
            }
            _ => None,
        };
        for f in glsl.iter().flat_map(|w| &w.functions) {
            scope.functions.insert(f.name.clone(), Signature { params: f.params.len(), exported: f.exported });
        }
        written.push(glsl);
        kinds.push(kind);
        scopes.push(scope);
    }
    let mut modules = Vec::new();
    let mut sources = Vec::new();
    let headers = headers.iter().zip(&scopes).zip(capabilities).zip(kinds).zip(written);
    for (((((file, _, digest), scope), capabilities), kind), written) in headers {
        let mut source = SourceMap { module: scope.name.clone(), digest: (*digest).clone(), ..SourceMap::default() };
        let mut types = Vec::new();
        for t in file.types() {
            let body = Body { scope, all: &scopes, generics: Vec::new(), locals: Vec::new(), paths: BTreeMap::new() };
            types.push(body.type_decl(t)?);
        }
        let mut functions = Vec::new();
        if let Some(written) = written {
            (functions, source.declarations, source.paths) = (written.functions, written.declarations, written.paths);
        }
        for d in file.declarations() {
            let mut body =
                Body { scope, all: &scopes, generics: Vec::new(), locals: Vec::new(), paths: BTreeMap::new() };
            let function = body.declaration(d)?;
            source.declarations.insert(function.name.clone(), d.loc.0);
            source.paths.insert(function.name.clone(), body.paths);
            functions.push(function);
        }
        modules.push(Module { name: scope.name.clone(), kind, capabilities, types, functions });
        sources.push(source);
    }
    Ok(Lowered { program: Program::new(modules), sources })
}

/// A module header's kind: a stage header gives a stage module with its declared costs and array inputs (LG5.12,
/// RPI.69, RPI.71; LP2 draft). The stage checker checks the declaration; lowering only reads it.
fn module_kind(header: &ModuleHeader) -> Result<ModuleKind, LowerError> {
    let Some(s) = &header.stage else { return Ok(ModuleKind::Program) };
    let module = header.name.text.as_str();
    let number = |n: &str| {
        n.parse::<u64>()
            .map_err(|_| error(module, header.loc.0, format!("the stage's number {n} does not fit in 64 bits")))
    };
    let kind = match s.kind.text.as_str() {
        "vertex" => StageKind::Vertex,
        _ => StageKind::Fragment,
    };
    let mut arrays = Vec::new();
    for (name, len) in &s.inputs {
        arrays.push((name.text.clone(), number(len)?));
    }
    Ok(ModuleKind::Stage(StageDecl { kind, ops: number(&s.ops)?, overdraw: number(&s.overdraw)?, arrays }))
}

/// The capabilities a module header requests (LG3.8, LG3.9).
fn requires(header: &ModuleHeader) -> Result<BTreeSet<Capability>, LowerError> {
    let module = header.name.text.as_str();
    let mut out = BTreeSet::new();
    for r in &header.requires {
        let name = r.text.as_str();
        let c = match capability(name) {
            Some(c) => c,
            None if EFFECTS.contains(&name) => {
                let message = format!(
                    "`{name}` is an effect: a declaration names it in `effects`, and `requires` lists capabilities only \
                     (LG3.8, LG3.9)"
                );
                return Err(error(module, r.loc.0, message));
            }
            None => return Err(error(module, r.loc.0, format!("`{name}` is not a capability"))),
        };
        if !out.insert(c) {
            return Err(error(module, r.loc.0, format!("`{name}` is required twice")));
        }
    }
    Ok(out)
}

/// The names a module declares: import aliases, resolved by digest, and function names.
fn declare(file: &ParsedFile, header: &ModuleHeader, digests: &BTreeMap<&str, &str>) -> Result<Scope, LowerError> {
    let module = header.name.text.as_str();
    let mut scope = Scope {
        name: module.into(),
        stage: header.stage.is_some(),
        functions: BTreeMap::new(),
        aliases: BTreeMap::new(),
        types: BTreeMap::new(),
        ctors: BTreeMap::new(),
    };
    for item in &file.items {
        let Item::Import(i) = item else { continue };
        let alias = i.alias.text.as_str();
        let target = digests
            .get(i.digest.as_str())
            .ok_or_else(|| error(module, i.loc.0, format!("no given source file has the digest {}", i.digest)))?;
        if reserved(alias) {
            return Err(error(module, i.alias.loc.0, format!("`{alias}` is reserved")));
        }
        if scope.aliases.insert(alias.into(), target.to_string()).is_some() {
            return Err(error(module, i.alias.loc.0, format!("the alias `{alias}` is imported twice")));
        }
    }
    // A module's sum types (LG2.1; T1 draft): a type's name is no built-in type or index, and its constructors' names
    // are unique among the module's constructors and functions.
    for t in file.types() {
        let name = t.name.text.as_str();
        let why = if builtin_type_name(name) {
            "names a built-in type, type constructor or index"
        } else if scope.types.contains_key(name) {
            "is declared twice"
        } else {
            ""
        };
        if !why.is_empty() {
            return Err(error(module, t.name.loc.0, format!("the type `{name}` {why}")));
        }
        if t.ctors.is_empty() {
            return Err(error(module, t.name.loc.0, format!("the type `{name}` declares no constructor (LG2.1)")));
        }
        scope.types.insert(name.into(), t.exported);
        for c in &t.ctors {
            let ctor = c.name.text.as_str();
            let why = if reserved(ctor) {
                "is reserved"
            } else if scope.aliases.contains_key(ctor) {
                "already names an imported module"
            } else if scope.ctors.contains_key(ctor) {
                "is declared twice: constructor names are unique within a module"
            } else {
                scope.ctors.insert(ctor.into(), name.into());
                continue;
            };
            return Err(error(module, c.name.loc.0, format!("the constructor `{ctor}` {why}")));
        }
    }
    for d in file.declarations() {
        let name = d.name.text.as_str();
        let why = if reserved(name) {
            "is reserved"
        } else if scope.aliases.contains_key(name) {
            "already names an imported module"
        } else if scope.ctors.contains_key(name) {
            "already names a constructor of this module"
        } else if scope.functions.contains_key(name) {
            "is declared twice"
        } else {
            scope.functions.insert(name.into(), Signature { params: d.params.len(), exported: d.exported });
            continue;
        };
        return Err(error(module, d.name.loc.0, format!("`{name}` {why}")));
    }
    Ok(scope)
}

/// Whether a name is a built-in type, a type constructor, a precision or an index of the identity tower, which no
/// declared type or generic parameter takes (T1 draft).
fn builtin_type_name(name: &str) -> bool {
    BASE_TYPES.contains(&name)
        || TYPE_CONSTRUCTORS.contains(&name)
        || precisions().contains(&name)
        || type_indices().contains(&name)
        || EndTest::of_type_name(name).is_some()
}

/// The static index a type argument names, if `of_name` reads its name: a bare name without type arguments.
fn index<T>(t: &TypeExpr, of_name: impl Fn(&str) -> Option<T>) -> Option<T> {
    match t {
        TypeExpr::Named { module: None, name, args, .. } if args.is_empty() => of_name(&name.text),
        _ => None,
    }
}

/// The text of a path: "root" or dot-joined child indices.
pub(crate) fn path_text(path: &[u32]) -> String {
    if path.is_empty() {
        "root".into()
    } else {
        path.iter().map(u32::to_string).collect::<Vec<_>>().join(".")
    }
}

/// The literal an expression writes, if it is one.
fn literal(kind: &ExprKind) -> Option<Lit> {
    Some(match kind {
        ExprKind::Int(n) if n.starts_with('-') => Lit::Int(n.clone()),
        ExprKind::Int(n) => Lit::Nat(n.clone()),
        ExprKind::Rat { num, den } => Lit::Rat { num: num.clone(), den: den.clone() },
        ExprKind::Q5 { one, sqrt5 } => Lit::Q5 { one: one.clone(), sqrt5: sqrt5.clone() },
        ExprKind::Approx { precision, decimal } => Lit::Approx { decimal: decimal.clone(), precision: *precision },
        ExprKind::Text(s) => Lit::Text(s.clone()),
        ExprKind::Bool(b) => Lit::Bool(*b),
        ExprKind::Unit => Lit::Unit,
        ExprKind::Word(w) => Lit::Word(w.clone()),
        // Letters of the run's pinned menu (LB1.8; LP2 draft); LX-8's fixture rotation names are no item.
        ExprKind::Menu(letters) => {
            Lit::MenuWord(letters.iter().map(|(cap, item)| Some([*cap, item.parse().ok()?])).collect::<Option<_>>()?)
        }
        _ => return None,
    })
}

const MENU: &str = "LX-8's fixture menu letters do not lower: a letter of the run's pinned menu is cap:item, two \
                    naturals below 600 (LB1.8)";

/// One declaration being lowered.
struct Body<'a> {
    scope: &'a Scope,
    all: &'a [Scope],
    generics: Vec<String>,
    /// The names in scope. A binding never shadows another.
    locals: Vec<String>,
    paths: BTreeMap<String, Span>,
}

type R<T> = Result<T, LowerError>;

impl Body<'_> {
    fn err(&self, span: Span, message: impl Into<String>) -> LowerError {
        error(&self.scope.name, span, message)
    }

    fn is_local(&self, name: &str) -> bool {
        self.locals.iter().any(|l| l == name)
    }

    fn is_generic(&self, name: &str) -> bool {
        self.generics.iter().any(|g| g == name)
    }

    fn declaration(&mut self, d: &Decl) -> R<Function> {
        if d.charge.is_some() {
            return Err(self.err(d.name.loc.0, "a declared charge waits for LG4.8's tariffs, so it does not lower yet"));
        }
        if d.metadata.is_some() {
            return Err(
                self.err(d.name.loc.0, "command metadata waits for the command table (LP3), so it does not lower yet")
            );
        }
        for g in &d.generics {
            let name = g.text.as_str();
            if reserved(name)
                || builtin_type_name(name)
                || self.scope.types.contains_key(name)
                || EFFECTS.contains(&name)
                || capability(name).is_some()
                || self.is_generic(name)
            {
                return Err(self.err(g.loc.0, format!("`{name}` cannot name a generic parameter")));
            }
            self.generics.push(name.into());
        }
        let mut params = Vec::new();
        for p in &d.params {
            let ty = self.ty(&p.ty)?;
            self.bind(&p.name)?;
            params.push(Param { name: p.name.text.clone(), ty });
        }
        let result = self.ty(&d.result)?;
        let effects = self.effects(&d.effects)?;
        let body = self.block(&d.body, &mut Vec::new())?;
        let kind = match d.kind {
            DeclKind::Fn => FnKind::Helper,
            DeclKind::View => FnKind::View,
            DeclKind::Command => FnKind::Command,
            DeclKind::Contract => FnKind::Contract,
        };
        Ok(Function {
            name: d.name.text.clone(),
            kind,
            exported: d.exported,
            params,
            result,
            effects: Some(effects),
            body,
        })
    }

    fn bind(&mut self, name: &Name) -> R<()> {
        let n = name.text.as_str();
        let why = if reserved(n) {
            "is reserved"
        } else if self.is_local(n) {
            "is already bound here, and a binding does not shadow another"
        } else if self.scope.functions.contains_key(n) {
            "names a function of this module"
        } else if self.scope.ctors.contains_key(n) {
            "names a constructor of this module"
        } else if self.scope.aliases.contains_key(n) {
            "names an imported module"
        } else {
            self.locals.push(n.into());
            return Ok(());
        };
        Err(self.err(name.loc.0, format!("`{n}` {why}")))
    }

    /// Lowers `f` at child `i` of `path`.
    fn at<T>(&mut self, path: &mut Vec<u32>, i: usize, f: impl FnOnce(&mut Self, &mut Vec<u32>) -> R<T>) -> R<T> {
        path.push(i as u32);
        let out = f(self, path);
        path.pop();
        out
    }

    fn block(&mut self, b: &Block, path: &mut Vec<u32>) -> R<Ir> {
        let depth = self.locals.len();
        let out = self.lets(&b.lets, &b.result, path);
        self.locals.truncate(depth);
        out
    }

    /// `let a = v; rest` is `Let { a, v, rest }`: the value at child 0 and the rest at child 1. Its range runs from
    /// `let` to the end of the block's result.
    fn lets(&mut self, lets: &[LetStmt], result: &Expr, path: &mut Vec<u32>) -> R<Ir> {
        let Some((first, rest)) = lets.split_first() else { return self.expr(result, path) };
        self.paths.insert(path_text(path), Span { end: result.loc.0.end, ..first.loc.0 });
        let value = self.at(path, 0, |b, p| b.expr(&first.value, p))?;
        self.bind(&first.name)?;
        let body = self.at(path, 1, |b, p| b.lets(rest, result, p))?;
        Ok(Ir::Let { name: first.name.text.clone(), value: Box::new(value), body: Box::new(body) })
    }

    fn expr(&mut self, e: &Expr, path: &mut Vec<u32>) -> R<Ir> {
        let span = e.loc.0;
        self.paths.insert(path_text(path), span);
        if let Some(lit) = literal(&e.kind) {
            return Ok(Ir::Lit(lit));
        }
        Ok(match &e.kind {
            ExprKind::Menu(_) => return Err(self.err(span, MENU)),
            ExprKind::Name(n) => self.name(n, span)?,
            ExprKind::Field { value, field } => match self.alias_of(value) {
                Some(module) => {
                    self.imported(module, field)?;
                    Ir::FnRef { module: Some(module.into()), name: field.text.clone() }
                }
                None => {
                    let value = self.at(path, 0, |b, p| b.expr(value, p))?;
                    Ir::Field { value: Box::new(value), field: field.text.clone() }
                }
            },
            ExprKind::Call { callee, type_args, args } => self.call(callee, type_args, args, span, path)?,
            ExprKind::Record(fields) => {
                let mut seen = BTreeSet::new();
                let mut out = Vec::new();
                for (i, (name, value)) in fields.iter().enumerate() {
                    if !seen.insert(name.text.as_str()) {
                        return Err(self.err(name.loc.0, format!("field `{}` appears twice", name.text)));
                    }
                    out.push((name.text.clone(), self.at(path, i, |b, p| b.expr(value, p))?));
                }
                Ir::Record(out)
            }
            ExprKind::Closure { params, result, body } => {
                let depth = self.locals.len();
                let out = self.closure(params, result, body, path);
                self.locals.truncate(depth);
                out?
            }
            ExprKind::Match { scrutinee, arms } => self.matching(scrutinee, arms, span, path)?,
            _ => unreachable!("literals return above"),
        })
    }

    fn name(&self, n: &str, span: Span) -> R<Ir> {
        if self.is_local(n) {
            return Ok(Ir::Var(n.into()));
        }
        if self.scope.functions.contains_key(n) {
            return Ok(Ir::FnRef { module: None, name: n.into() });
        }
        let message = if BUILTINS.contains(&n) {
            format!("`{n}` is a reserved operation: call it")
        } else if self.scope.ctors.contains_key(n) {
            format!("`{n}` is a constructor: call it, as in `{n}(...)`")
        } else if CONSTRUCTORS.contains(&n) {
            format!("`{n}` is not bound; the built-in constructor `{n}` is called with its type, as in `{n}<T>(...)`")
        } else if INDEXED.contains(&n) {
            format!(
                "`{n}` is not bound; the tower's operation `{n}` is called with its static index, as in `{n}<I>(...)`"
            )
        } else if self.scope.aliases.contains_key(n) {
            format!("`{n}` names an imported module: write `{n}.f` for its function `f`")
        } else {
            format!("`{n}` is not bound")
        };
        Err(self.err(span, message))
    }

    /// The module an `alias` in `alias.f` names.
    fn alias_of(&self, value: &Expr) -> Option<&str> {
        match &value.kind {
            ExprKind::Name(a) if !self.is_local(a) => self.scope.aliases.get(a).map(String::as_str),
            _ => None,
        }
    }

    /// The signature of `f` in an imported module, which must declare `f` and export it, as the checker requires of
    /// a function another module calls or names.
    fn imported(&self, module: &str, f: &Name) -> R<Signature> {
        let name = f.text.as_str();
        let target = self.all.iter().find(|s| s.name == module);
        match target.and_then(|s| s.functions.get(name)) {
            None if target.is_some_and(|s| s.ctors.contains_key(name)) => {
                Err(self.err(f.loc.0, format!("`{name}` is a constructor of module `{module}`: call it")))
            }
            None => Err(self.err(f.loc.0, format!("module `{module}` declares no function `{name}`"))),
            Some(s) if !s.exported => Err(self.err(f.loc.0, format!("module `{module}` does not export `{name}`"))),
            Some(s) => Ok(*s),
        }
    }

    /// A call gives one argument per parameter. `callee` is the operation or function as the call writes it.
    fn takes(&self, callee: &str, params: usize, args: &[Expr], span: Span) -> R<()> {
        if args.len() == params {
            return Ok(());
        }
        let plural = if params == 1 { "" } else { "s" };
        Err(self.err(span, format!("`{callee}` takes {params} argument{plural}")))
    }

    fn args(&mut self, args: &[Expr], path: &mut Vec<u32>) -> R<Vec<Ir>> {
        args.iter().enumerate().map(|(i, a)| self.at(path, i, |b, p| b.expr(a, p))).collect()
    }

    /// A `List`, `Set` or `Map` type from its lowered type arguments (LP2 drafts). A collection holds no function, and
    /// a set element or a map key is exact (LG2.20).
    fn collection(&self, kind: &str, mut types: Vec<QTy>, span: Span) -> R<Ty> {
        if types.iter().any(|t| holds_callable(&t.ty)) {
            return Err(self.err(span, format!("a `{kind}` holds no function in the LP2 draft")));
        }
        if kind != "List" && !key_type(&types[0]) {
            let note = format!(
                "a `{kind}` element or key is exact, without a display qualifier, an approximation, a function, a \
                 receipt, `Unit`, a type parameter, an end test's verdict or a compressed word (LG2.20)"
            );
            return Err(self.err(span, note));
        }
        let mut next = || Box::new(types.remove(0));
        Ok(match kind {
            "List" => Ty::List(next()),
            "Set" => Ty::Set(next()),
            _ => {
                let key = next();
                Ty::Map(key, next())
            }
        })
    }

    fn untyped(&self, type_args: &[TypeExpr], span: Span) -> R<()> {
        if type_args.is_empty() {
            Ok(())
        } else {
            Err(self.err(
                span,
                "only a reserved operation, an identity tower operation or a built-in constructor takes type arguments; \
                 the IR draft has no explicit instantiation",
            ))
        }
    }

    /// A call of a reserved operation, a module function, an imported function or a callable value. A call of a
    /// reserved operation or a module function gives one argument per parameter; a callable value's number of
    /// parameters is part of its type, which the checker compares (LG2.1). A callable value's arguments come first
    /// in path order, then the callee.
    fn call(&mut self, callee: &Expr, type_args: &[TypeExpr], args: &[Expr], span: Span, path: &mut Vec<u32>) -> R<Ir> {
        if let ExprKind::Name(n) = &callee.kind {
            if !self.is_local(n) && BUILTINS.contains(&n.as_str()) {
                return self.builtin(n, type_args, args, span, path);
            }
            // The identity tower's indexed operations and the built-in constructors are no reserved names (T1
            // drafts): a call with type arguments names them, since a function takes none. An indexed operation's
            // name that the module does not bind names the operation without them too, which says what it takes.
            if !self.is_local(n) {
                let bound = self.scope.functions.contains_key(n) || self.scope.ctors.contains_key(n);
                if INDEXED.contains(&n.as_str()) && (!type_args.is_empty() || !bound) {
                    return self.builtin(n, type_args, args, span, path);
                }
                // A built-in constructor names its type: `total<Partial<Nat>>(x)`. The checker checks the constructor
                // and its payload against the type.
                if !type_args.is_empty() && CONSTRUCTORS.contains(&n.as_str()) {
                    let [t] = type_args else {
                        return Err(self.err(span, format!("`{n}` takes one type argument, the type it constructs")));
                    };
                    let ty = self.unqualified(n, t, span)?;
                    return Ok(Ir::Construct { ty, ctor: n.clone(), args: self.args(args, path)? });
                }
            }
            if let Some(&signature) = self.scope.functions.get(n).filter(|_| !self.is_local(n)) {
                self.untyped(type_args, span)?;
                self.takes(n, signature.params, args, span)?;
                let args = self.args(args, path)?;
                return Ok(Ir::Call { callee: Callee::Fn { module: None, name: n.clone() }, args });
            }
            if !self.is_local(n) {
                // A constructor of a sum type this module declares (T1 draft): `circle(3)`, `empty()`.
                if let Some(ty) = self.scope.ctors.get(n) {
                    self.untyped(type_args, span)?;
                    let ty = Ty::Named { module: self.scope.name.clone(), name: ty.clone() };
                    return Ok(Ir::Construct { ty, ctor: n.clone(), args: self.args(args, path)? });
                }
                // A fallback only, after locals, functions and declared constructors. An import keeps its alias.
                if n == c600_ir::MENU_TURN && !self.scope.aliases.contains_key(n) {
                    self.untyped(type_args, span)?;
                    self.takes(n, 2, args, span)?;
                    return Ok(Ir::Construct { ty: Ty::MenuWord, ctor: n.clone(), args: self.args(args, path)? });
                }
            }
        }
        if let ExprKind::Field { value, field } = &callee.kind {
            if let (ExprKind::Name(alias), Some(module)) = (&value.kind, self.alias_of(value)) {
                let module = module.to_string();
                // A constructor of a sum type the imported module exports (T1 draft): `m.circle(3)`.
                let target = self.all.iter().find(|s| s.name == module);
                if let Some(ty) = target.and_then(|s| s.ctors.get(&field.text)) {
                    if !target.and_then(|s| s.types.get(ty)).copied().unwrap_or(false) {
                        let note = format!("module `{module}` does not export the type `{ty}` of `{}`", field.text);
                        return Err(self.err(field.loc.0, note));
                    }
                    self.untyped(type_args, span)?;
                    let ty = Ty::Named { module, name: ty.clone() };
                    return Ok(Ir::Construct { ty, ctor: field.text.clone(), args: self.args(args, path)? });
                }
                let signature = self.imported(&module, field)?;
                self.untyped(type_args, span)?;
                self.takes(&format!("{alias}.{}", field.text), signature.params, args, span)?;
                let args = self.args(args, path)?;
                return Ok(Ir::Call { callee: Callee::Fn { module: Some(module), name: field.text.clone() }, args });
            }
        }
        self.untyped(type_args, span)?;
        let lowered = self.args(args, path)?;
        let f = self.at(path, args.len(), |b, p| b.expr(callee, p))?;
        Ok(Ir::Call { callee: Callee::Value(Box::new(f)), args: lowered })
    }

    /// A literal string argument of a reserved operation; it names something and is not an IR node.
    fn text(&self, op: &str, arg: &Expr) -> R<String> {
        match &arg.kind {
            ExprKind::Text(s) => Ok(s.clone()),
            _ => Err(self.err(arg.loc.0, format!("`{op}` takes a literal string here"))),
        }
    }

    /// The bytes of a `bytes("<hex>")` literal: two hex digits per byte (LP2 draft; DET.62).
    fn hex(&self, op: &str, arg: &Expr) -> R<Vec<u8>> {
        let text = self.text(op, arg)?;
        let digits: Option<Vec<u8>> = text.chars().map(|c| c.to_digit(16).map(|d| d as u8)).collect();
        match digits {
            Some(d) if d.len() % 2 == 0 => Ok(d.chunks(2).map(|p| (p[0] << 4) | p[1]).collect()),
            _ => Err(self.err(arg.loc.0, format!("`{op}` takes a string of hex digit pairs"))),
        }
    }

    fn unqualified(&self, op: &str, t: &TypeExpr, span: Span) -> R<Ty> {
        let q = self.ty(t)?;
        if q.display {
            return Err(self.err(span, format!("`{op}` takes a type without the display qualifier")));
        }
        Ok(q.ty)
    }

    fn builtin(&mut self, op: &str, type_args: &[TypeExpr], args: &[Expr], span: Span, path: &mut Vec<u32>) -> R<Ir> {
        if let Some(ir) = self.tower(op, type_args, args, span, path)? {
            return Ok(ir);
        }
        let typed = match op {
            "read_snapshot" | "write_workspace" | "declassified" | "file_read" | "list" | "set" => 1,
            "map" => 2,
            _ => 0,
        };
        if type_args.len() != typed {
            let wanted = ["no type argument", "one type argument", "two type arguments"][typed];
            return Err(self.err(span, format!("`{op}` takes {wanted}")));
        }
        let arity = match op {
            "if" | "display_if" => 3,
            "exact_add" | "exact_less" | "exact_eq" | "and" | "or" | "approx_add" | "approx_less" | "approx_and"
            | "write_workspace" | "propose" | "file_write" | "exact_mul" => 2,
            // `exclude(value, radius)` (LX-7's subset; LP2 draft).
            "approx_sub" | "approx_mul" | "approx_div" | "exclude" => 2,
            "index" | "push" | "concat" | "conjugate" | "commutator" | "compose" => 2,
            "field_add" | "field_sub" | "field_mul" => 2,
            // `word_stream(c, chunk)` (LP2 draft; DET.63).
            "word_stream" => 2,
            // An ordered result names its order (LG4.3).
            "contains" | "lookup" | "elements" | "keys" | "entries" => 2,
            // `read_snapshot<T>("q", x)` reads the engine's row `q` for `x` (LP2 draft).
            "read_snapshot" if args.len() == 2 => 2,
            // `insert(s, x)` adds to a set, `insert(m, k, v)` to a map (LP2 drafts).
            "insert" if args.len() == 3 => 3,
            "insert" => 2,
            // `expand(c, start, count)` (LP2 draft).
            "expand" => 3,
            // `q5_of(a, b, d)` (LP2 draft).
            "q5_of" => 3,
            // `child(caps, body, otherwise)` (LP2 draft; DET.60).
            "child" => 3,
            // `repeat(count, init, body)` (LP2 draft; DET.55).
            "repeat" => 3,
            "used_steps" | "unused_steps" | "budget_status" | "random_draw" | "read_clock" => 0,
            // `list<T>(a, b, ...)` and `set<T>(a, b, ...)` take their items, `map<K, V>(k, v, ...)` its keys and values
            // in turn (LP2 drafts).
            "list" | "set" | "map" => args.len(),
            // `rng_init("a", "b", ...)` names its stream path's segments, none or more (LP2 draft).
            "rng_init" => args.len(),
            _ => 1,
        };
        self.takes(op, arity, args, span)?;
        if let "list" | "set" | "map" = op {
            let mut types = Vec::new();
            for t in type_args {
                types.push(self.ty(t)?);
            }
            if op == "map" && args.len() % 2 == 1 {
                return Err(self.err(span, "`map` takes its keys and values in pairs"));
            }
            let kind = match op {
                "list" => "List",
                "set" => "Set",
                _ => "Map",
            };
            let ty = self.collection(kind, types, span)?;
            return Ok(Ir::Collection { ty, items: self.args(args, path)? });
        }
        if let "elements" | "keys" | "entries" = op {
            let order = match &args[1].kind {
                ExprKind::Name(name) if name == "ascending" => Order::Ascending,
                ExprKind::Name(name) if name == "descending" => Order::Descending,
                _ => {
                    let note = format!("`{op}` names its order, `ascending` or `descending` (LG4.3)");
                    return Err(self.err(args[1].loc.0, note));
                }
            };
            let prim = match op {
                "elements" => Prim::Elements(order),
                "keys" => Prim::Keys(order),
                _ => Prim::Entries(order),
            };
            return Ok(Ir::Prim { op: prim, args: self.args(&args[..1], path)? });
        }
        if let Some(s) = StageOp::of_name(op) {
            if !self.scope.stage {
                let note = format!("`{op}` is a stage operation and lowers only in a stage module (RPI.68, RPI.70)");
                return Err(self.err(span, note));
            }
            return Ok(Ir::Prim { op: Prim::Stage(s), args: self.args(args, path)? });
        }
        let prim = match op {
            "length" => Some(Prim::Length),
            "index" => Some(Prim::Index),
            "push" => Some(Prim::Push),
            "concat" => Some(Prim::Concat),
            "inverse" => Some(Prim::Inverse),
            "conjugate" => Some(Prim::Conjugate),
            "commutator" => Some(Prim::Commutator),
            "compose" => Some(Prim::Compose),
            "word_key" => Some(Prim::WordKey),
            "trace_key" => Some(Prim::TraceKey),
            "contains" => Some(Prim::Contains),
            "lookup" => Some(Prim::Lookup),
            "insert" if args.len() == 3 => Some(Prim::InsertEntry),
            "insert" => Some(Prim::Insert),
            "compress" => Some(Prim::Compress),
            "expand" => Some(Prim::Expand),
            "exact_add" => Some(Prim::ExactAdd),
            "exact_mul" => Some(Prim::ExactMul),
            "q5_parts" => Some(Prim::Q5Parts),
            "q5_of" => Some(Prim::Q5Of),
            "assert" => Some(Prim::Assert),
            "rng_draw" => Some(Prim::RngDraw),
            "exact_less" => Some(Prim::ExactLess),
            "exact_eq" => Some(Prim::ExactEq),
            "and" => Some(Prim::And),
            "or" => Some(Prim::Or),
            "not" => Some(Prim::Not),
            "approx24" => Some(Prim::ToApprox(24)),
            "approx53" => Some(Prim::ToApprox(53)),
            "approx113" => Some(Prim::ToApprox(113)),
            "to_exact" => Some(Prim::ToExact),
            "approx_add" => Some(Prim::ApproxAdd),
            "approx_less" => Some(Prim::ApproxLess),
            "approx_and" => Some(Prim::ApproxAnd),
            "approx_not" => Some(Prim::ApproxNot),
            "to_f2" => Some(Prim::ToField(Field::F2)),
            "to_f5" => Some(Prim::ToField(Field::F5)),
            "residue" => Some(Prim::Residue),
            "text_decode" => Some(Prim::TextDecode),
            "word_stream" => Some(Prim::WordStream),
            "stream_digest" => Some(Prim::StreamDigest),
            "field_add" => Some(Prim::FieldAdd),
            "field_sub" => Some(Prim::FieldSub),
            "field_neg" => Some(Prim::FieldNeg),
            "field_mul" => Some(Prim::FieldMul),
            "field_inverse" => Some(Prim::FieldInverse),
            _ => None,
        };
        if let Some(op) = prim {
            return Ok(Ir::Prim { op, args: self.args(args, path)? });
        }
        let receipt = match op {
            "receipt_id" => Some(ReceiptField::Id),
            "receipt_base" => Some(ReceiptField::Base),
            "receipt_effect" => Some(ReceiptField::Effect),
            "receipt_protection" => Some(ReceiptField::Protection),
            "receipt_end_state" => Some(ReceiptField::EndState),
            "receipt_n" => Some(ReceiptField::N),
            "receipt_error" => Some(ReceiptField::Error),
            _ => None,
        };
        if let Some(field) = receipt {
            let receipt = self.at(path, 0, |b, p| b.expr(&args[0], p))?;
            return Ok(Ir::ReadReceipt { receipt: Box::new(receipt), field });
        }
        let role = match op {
            "use_budget" => Some(ExactRole::Budget),
            "use_goal" => Some(ExactRole::Goal),
            "use_evidence" => Some(ExactRole::Evidence),
            _ => None,
        };
        if let Some(role) = role {
            let value = self.at(path, 0, |b, p| b.expr(&args[0], p))?;
            return Ok(Ir::UseExact { role, value: Box::new(value) });
        }
        Ok(match op {
            "if" | "display_if" => {
                let mut a = self.args(args, path)?.into_iter().map(Box::new);
                let (cond, then, els) = (a.next().unwrap(), a.next().unwrap(), a.next().unwrap());
                if op == "if" {
                    Ir::If { cond, then, els }
                } else {
                    Ir::DisplayIf { cond, then, els }
                }
            }
            "tag" => Ir::Lit(Lit::Tag(self.text(op, &args[0])?)),
            "colour" => Ir::Lit(Lit::Colour(self.text(op, &args[0])?)),
            "target" => Ir::Lit(Lit::Target(self.text(op, &args[0])?)),
            "bytes" => Ir::Lit(Lit::Bytes(self.hex(op, &args[0])?)),
            "text_decode_hex" => Ir::TextDecodeHex { bytes: self.hex(op, &args[0])? },
            "read_snapshot" if args.len() == 2 => {
                let (query, ty) = (self.text(op, &args[0])?, self.ty(&type_args[0])?);
                let arg = self.at(path, 0, |b, p| b.expr(&args[1], p))?;
                Ir::ReadSnapshotWith { query, arg: Box::new(arg), ty }
            }
            "read_snapshot" => Ir::ReadSnapshot { query: self.text(op, &args[0])?, ty: self.ty(&type_args[0])? },
            "publish_view" => Ir::PublishView { value: Box::new(self.at(path, 0, |b, p| b.expr(&args[0], p))?) },
            "write_workspace" => {
                let (record, ty) = (self.text(op, &args[0])?, self.ty(&type_args[0])?);
                let value = self.at(path, 0, |b, p| b.expr(&args[1], p))?;
                Ir::WriteWorkspace { record, ty, value: Box::new(value) }
            }
            "propose" => {
                let mut a = self.args(args, path)?.into_iter().map(Box::new);
                let (word, target) = (a.next().unwrap(), a.next().unwrap());
                Ir::Propose { word, target }
            }
            "used_steps" => Ir::Accounting(Accounting::UsedSteps),
            "unused_steps" => Ir::Accounting(Accounting::UnusedSteps),
            "budget_status" => Ir::Accounting(Accounting::Status),
            "declassified" => {
                Ir::Declassified { id: self.text(op, &args[0])?, ty: self.unqualified(op, &type_args[0], span)? }
            }
            "file_read" => {
                Ir::FileRead { path: self.text(op, &args[0])?, ty: self.unqualified(op, &type_args[0], span)? }
            }
            "file_write" => {
                let file = self.text(op, &args[0])?;
                let value = self.at(path, 0, |b, p| b.expr(&args[1], p))?;
                Ir::FileWrite { path: file, value: Box::new(value) }
            }
            "random_draw" => Ir::RandomDraw,
            "read_clock" => Ir::ReadClock,
            "rng_init" => Ir::RngInit { path: args.iter().map(|a| self.text(op, a)).collect::<R<Vec<_>>>()? },
            "child" => self.child_scope(args, path)?,
            "repeat" => self.repeat(args, path)?,
            _ => return Err(self.err(span, format!("`{op}` is reserved and has no lowering"))),
        })
    }

    /// The identity tower's operations (T1 drafts): the kernel rows, `imply`, `to_cost` and `cost_value`. A static
    /// index is a type argument, a name the IR gives (`Full`, `labels`, `exact_pose`, `generator`); the operation's
    /// arguments lower in order at children 0 and up. `None` for another operation.
    fn tower(
        &mut self,
        op: &str,
        type_args: &[TypeExpr],
        args: &[Expr],
        span: Span,
        path: &mut Vec<u32>,
    ) -> R<Option<Ir>> {
        let shape = match op {
            "snapshot" => "one type argument, a puzzle: `Full` or `Jumbling`",
            "project" | "compare" => "one type argument, a level, such as `labels` or `poses`",
            "check" | "imply" => "one type argument, a goal, such as `exact_pose` or `sticker_test`",
            "to_cost" => "two type arguments, a puzzle and a cost unit, as in `to_cost<Full, generator>(n)`",
            "rotation" => {
                "one type argument, a menu operation (`menu_direct` or `menu_drag`), and two arguments, the cap as a \
                 natural literal and the request line as a string literal, as in \
                 `rotation<menu_direct>(17, \"LX9B1|C|1:1|0:0|0:0\\n\")`"
            }
            "digest" | "derive" | "import" | "reachability" | "cost_value" | "resolve" => "no type argument",
            _ => return Ok(None),
        };
        let wanted = match op {
            "snapshot" | "project" | "compare" | "check" | "imply" | "rotation" => 1,
            "to_cost" => 2,
            _ => 0,
        };
        let (module, note) = (self.scope.name.clone(), format!("`{op}` takes {shape}"));
        let refuse = || error(&module, span, note.clone());
        if type_args.len() != wanted {
            return Err(refuse());
        }
        let index = |i: usize| match &type_args[i] {
            TypeExpr::Named { module: None, name, args, .. } if args.is_empty() => Some(name.text.as_str()),
            _ => None,
        };
        let row = match op {
            "snapshot" => KernelOp::Snapshot(index(0).and_then(Puzzle::of_name).ok_or_else(refuse)?),
            "project" => KernelOp::Project(index(0).and_then(Level::of_name).ok_or_else(refuse)?),
            "compare" => KernelOp::Compare(index(0).and_then(Level::of_name).ok_or_else(refuse)?),
            "check" => KernelOp::Check(index(0).and_then(Goal::of_name).ok_or_else(refuse)?),
            "digest" => KernelOp::Digest,
            "derive" => KernelOp::Derive,
            "import" => KernelOp::Import,
            "reachability" => KernelOp::Reachability,
            "resolve" => KernelOp::Resolve,
            "rotation" => {
                // An exact literal (T3 draft; LG2.4, KN3.7): the operation, the cap and the line are all written here,
                // so no computed text, number or approximate value becomes a request. The kernel decodes the line.
                let operation = index(0).and_then(RotationOp::of_name).ok_or_else(refuse)?;
                if args.len() != 2 {
                    return Err(refuse());
                }
                let cap = match &args[0].kind {
                    ExprKind::Int(n) => n.parse::<u32>().ok(),
                    _ => None,
                };
                let cap =
                    cap.ok_or_else(|| self.err(args[0].loc.0, "`rotation` takes the cap as a natural literal"))?;
                let line = match &args[1].kind {
                    ExprKind::Text(line) => line.clone(),
                    _ => return Err(self.err(args[1].loc.0, "`rotation` takes the request line as a string literal")),
                };
                return Ok(Some(Ir::Lit(Lit::Rotation { operation, cap, line })));
            }
            "imply" => {
                // To the low-height goal, `imply` takes the bound too (LG2.10, LG2.20).
                let goal = index(0).and_then(Goal::of_name).ok_or_else(refuse)?;
                self.takes(&format!("imply<{}>", goal.name()), 1 + usize::from(goal.takes_bound()), args, span)?;
                return Ok(Some(Ir::Prim { op: Prim::Imply(goal), args: self.args(args, path)? }));
            }
            "to_cost" => {
                let puzzle = index(0).and_then(Puzzle::of_name).ok_or_else(refuse)?;
                let unit = index(1).and_then(CostUnit::of_name).ok_or_else(refuse)?;
                self.takes(op, 1, args, span)?;
                return Ok(Some(Ir::Prim { op: Prim::ToCost(puzzle, unit), args: self.args(args, path)? }));
            }
            _ => {
                self.takes(op, 1, args, span)?;
                return Ok(Some(Ir::Prim { op: Prim::CostValue, args: self.args(args, path)? }));
            }
        };
        let arity = match row {
            KernelOp::Snapshot(_) => 0,
            KernelOp::Project(_) | KernelOp::Digest | KernelOp::Reachability | KernelOp::Resolve => 1,
            KernelOp::Compare(_) | KernelOp::Derive => 2,
            // To the low-height goal, `check` takes the bound too (LG2.10).
            KernelOp::Check(goal) => 1 + usize::from(goal.takes_bound()),
            // An `import` without its claim lowers, so that the checker refuses it with
            // `LG2:type.reachability_missing` (LG2.7, KN2.14).
            KernelOp::Import => args.len().clamp(1, 2),
        };
        let name = match row {
            KernelOp::Check(goal) => format!("check<{}>", goal.name()),
            _ => op.to_string(),
        };
        self.takes(&name, arity, args, span)?;
        Ok(Some(Ir::Kernel { op: row, args: self.args(args, path)?, ty: inferred() }))
    }

    /// A module's sum type (LG2.1; T1 draft): its constructors' payload types, which hold no function.
    fn type_decl(&self, t: &TypeDecl) -> R<c600_ir::TypeDecl> {
        let mut ctors = Vec::new();
        for c in &t.ctors {
            let mut payload = Vec::new();
            for p in &c.payload {
                let q = self.ty(p)?;
                if holds_callable(&q.ty) {
                    let note =
                        format!("the payload of `{}` holds a function, which a sum type's value does not", c.name.text);
                    return Err(self.err(c.loc.0, note));
                }
                payload.push(q);
            }
            ctors.push(c600_ir::Ctor { name: c.name.text.clone(), payload });
        }
        Ok(c600_ir::TypeDecl { name: t.name.text.clone(), exported: t.exported, ctors })
    }

    fn closure(&mut self, params: &[ParamDecl], result: &TypeExpr, body: &Block, path: &mut Vec<u32>) -> R<Ir> {
        let mut out = Vec::new();
        for p in params {
            let ty = self.ty(&p.ty)?;
            self.bind(&p.name)?;
            out.push(Param { name: p.name.text.clone(), ty });
        }
        let result = self.ty(result)?;
        let body = self.at(path, 0, |b, p| b.block(body, p))?;
        Ok(Ir::Closure { params: out, result, body: Box::new(body) })
    }

    /// `child(record { steps = 8 }, fn() -> T { ... }, fn(s: Status) -> T { ... })` (LP2 draft; DET.60): the requested
    /// caps as literal naturals, the body, and what runs in the parent when the body stops on a cap or an error of its
    /// own, with the stop's status if the stop branch names one (`fn() -> T { ... }` names none). The record and the
    /// closures are no IR nodes: the body's block lowers at child 0 and the other block at child 1, with the status
    /// bound.
    fn child_scope(&mut self, args: &[Expr], path: &mut Vec<u32>) -> R<Ir> {
        const CAPS: &str = "a child scope's caps are a record of literal naturals named `steps`, `kernel_cost`, \
                            `memory` and `output`, each at most once and any of them omitted (DET.60)";
        const BODY: &str = "a child scope's body is a closure without parameters, `fn() -> T { ... }` (DET.60)";
        const OTHERWISE: &str = "a child scope's last argument is a closure with the body's result type and no \
                                 parameter or one `Status` parameter, `fn() -> T { ... }` or \
                                 `fn(s: Status) -> T { ... }` (DET.60)";
        let ExprKind::Record(fields) = &args[0].kind else { return Err(self.err(args[0].loc.0, CAPS)) };
        let mut caps = ChildCaps::default();
        for (name, value) in fields {
            let slot = match name.text.as_str() {
                "steps" => &mut caps.steps,
                "kernel_cost" => &mut caps.kernel_cost,
                "memory" => &mut caps.memory,
                "output" => &mut caps.output,
                _ => return Err(self.err(name.loc.0, CAPS)),
            };
            let cap = match &value.kind {
                ExprKind::Int(n) if !n.starts_with('-') => n.parse::<u128>().ok(),
                _ => None,
            };
            match cap {
                Some(cap) if slot.is_none() => *slot = Some(cap),
                Some(_) => return Err(self.err(name.loc.0, CAPS)),
                None => return Err(self.err(value.loc.0, CAPS)),
            }
        }
        let ExprKind::Closure { params, result, body } = &args[1].kind else {
            return Err(self.err(args[1].loc.0, BODY));
        };
        if !params.is_empty() {
            return Err(self.err(args[1].loc.0, BODY));
        }
        let ExprKind::Closure { params, result: other, body: otherwise } = &args[2].kind else {
            return Err(self.err(args[2].loc.0, OTHERWISE));
        };
        let result = self.ty(result)?;
        let status = match params.as_slice() {
            [] if self.ty(other)? == result => None,
            [status]
                if self.ty(other)? == result && self.ty(&status.ty)? == (QTy { ty: Ty::Status, display: false }) =>
            {
                Some(status)
            }
            _ => return Err(self.err(args[2].loc.0, OTHERWISE)),
        };
        let body = self.at(path, 0, |b, p| b.block(body, p))?;
        let depth = self.locals.len();
        let bound = match status {
            Some(status) => self.bind(&status.name),
            None => Ok(()),
        };
        let otherwise = bound.and_then(|()| self.at(path, 1, |b, p| b.block(otherwise, p)));
        self.locals.truncate(depth);
        Ok(Ir::Child {
            caps,
            result,
            body: Box::new(body),
            status: status.map(|s| s.name.text.clone()),
            otherwise: Box::new(otherwise?),
        })
    }

    /// `repeat(n, init, fn(acc: T) -> T { ... })` (LP2 draft; DET.55, LG2.20): a loop whose body runs `n` times, each
    /// time with `acc` bound to the value so far, from `init`. The closure is no IR node: its block lowers at child 2,
    /// after the count at child 0 and the initial value at child 1, with `acc` bound.
    fn repeat(&mut self, args: &[Expr], path: &mut Vec<u32>) -> R<Ir> {
        const BODY: &str =
            "a loop's body is a closure with one parameter of its result type, `fn(acc: T) -> T { ... }` (DET.55)";
        let ExprKind::Closure { params, result, body } = &args[2].kind else {
            return Err(self.err(args[2].loc.0, BODY));
        };
        let result = self.ty(result)?;
        let [acc] = params.as_slice() else { return Err(self.err(args[2].loc.0, BODY)) };
        if self.ty(&acc.ty)? != result {
            return Err(self.err(args[2].loc.0, BODY));
        }
        let count = self.at(path, 0, |b, p| b.expr(&args[0], p))?;
        let init = self.at(path, 1, |b, p| b.expr(&args[1], p))?;
        let depth = self.locals.len();
        let body = self.bind(&acc.name).and_then(|()| self.at(path, 2, |b, p| b.block(body, p)));
        self.locals.truncate(depth);
        Ok(Ir::Repeat {
            count: Box::new(count),
            init: Box::new(init),
            acc: acc.name.text.clone(),
            result,
            body: Box::new(body?),
        })
    }

    /// A match on literals with a final `_` arm: the scrutinee at child 0, arm `i` at child `i + 1` and the `_` arm
    /// last. A match with a constructor pattern is a case ([`Body::case`]).
    fn matching(&mut self, scrutinee: &Expr, arms: &[Arm], span: Span, path: &mut Vec<u32>) -> R<Ir> {
        if arms.iter().any(|a| matches!(a.pattern, Pattern::Ctor { .. })) {
            return self.case(scrutinee, arms, path);
        }
        let Some((last, rest)) = arms.split_last().filter(|(last, _)| last.pattern == Pattern::Wildcard) else {
            return Err(self.err(span, "a match ends with a `_` arm"));
        };
        let mut lits = Vec::new();
        for arm in rest {
            let Pattern::Lit(e) = &arm.pattern else {
                return Err(self.err(arm.loc.0, "only the last arm of a match is `_`"));
            };
            lits.push(self.pattern(e)?);
        }
        let scrutinee = self.at(path, 0, |b, p| b.expr(scrutinee, p))?;
        let mut out = Vec::new();
        for (i, (arm, lit)) in rest.iter().zip(lits).enumerate() {
            out.push((lit, self.at(path, i + 1, |b, p| b.expr(&arm.body, p))?));
        }
        let default = self.at(path, rest.len() + 1, |b, p| b.expr(&last.body, p))?;
        Ok(Ir::Match { scrutinee: Box::new(scrutinee), arms: out, default: Box::new(default) })
    }

    /// A match on constructor patterns (LG2.1, LG2.9; T1 draft): the scrutinee at child 0, arm `i` at child `i + 1`
    /// with its binders bound, and an optional final `_` arm last. Every other arm is a constructor pattern: literal
    /// and constructor arms do not mix. Which constructors a pattern may name, and whether the arms account for every
    /// constructor, is the checker's question, since lowering does not type the scrutinee.
    fn case(&mut self, scrutinee: &Expr, arms: &[Arm], path: &mut Vec<u32>) -> R<Ir> {
        let (rest, default) = match arms.split_last() {
            Some((last, rest)) if last.pattern == Pattern::Wildcard => (rest, Some(last)),
            _ => (arms, None),
        };
        for arm in rest {
            match &arm.pattern {
                Pattern::Ctor { .. } => {}
                Pattern::Wildcard => return Err(self.err(arm.loc.0, "only the last arm of a match is `_`")),
                Pattern::Lit(_) => {
                    let note = "a match's arms are all constructor patterns or all literals, with a final `_` arm";
                    return Err(self.err(arm.loc.0, note));
                }
            }
        }
        let scrutinee = self.at(path, 0, |b, p| b.expr(scrutinee, p))?;
        let mut out = Vec::new();
        for (i, arm) in rest.iter().enumerate() {
            let Pattern::Ctor { ctor, binders } = &arm.pattern else { unreachable!("checked above") };
            let depth = self.locals.len();
            let body = binders
                .iter()
                .filter(|b| b.text != "_")
                .try_for_each(|b| self.bind(b))
                .and_then(|()| self.at(path, i + 1, |b, p| b.expr(&arm.body, p)));
            self.locals.truncate(depth);
            let pattern =
                c600_ir::Pattern { ctor: ctor.text.clone(), binders: binders.iter().map(|b| b.text.clone()).collect() };
            out.push((pattern, body?));
        }
        let default = match default {
            Some(last) => Some(Box::new(self.at(path, rest.len() + 1, |b, p| b.expr(&last.body, p))?)),
            None => None,
        };
        Ok(Ir::Case { scrutinee: Box::new(scrutinee), arms: out, default })
    }

    /// A literal pattern: a literal, or `tag`, `colour` or `target` of a literal string.
    fn pattern(&self, e: &Expr) -> R<Lit> {
        if let Some(lit) = literal(&e.kind) {
            return Ok(lit);
        }
        if let ExprKind::Call { callee, type_args, args } = &e.kind {
            if let (ExprKind::Name(n), [arg], true) = (&callee.kind, args.as_slice(), type_args.is_empty()) {
                if let ExprKind::Text(s) = &arg.kind {
                    match n.as_str() {
                        "tag" => return Ok(Lit::Tag(s.clone())),
                        "colour" => return Ok(Lit::Colour(s.clone())),
                        "target" => return Ok(Lit::Target(s.clone())),
                        _ => {}
                    }
                }
            }
        }
        if let ExprKind::Menu(_) = e.kind {
            return Err(self.err(e.loc.0, MENU));
        }
        Err(self.err(e.loc.0, "a match arm's pattern is a literal, such as `3` or `tag(\"...\")`"))
    }

    fn ty(&self, t: &TypeExpr) -> R<QTy> {
        let exact = |ty| QTy { ty, display: false };
        match t {
            TypeExpr::Named { module: Some(alias), name, args, loc } => {
                Ok(exact(self.imported_type(alias, name, args, loc.0)?))
            }
            TypeExpr::Named { module: None, name, args, loc } => {
                let n = name.text.as_str();
                match n {
                    "Display" => {
                        let [inner] = args.as_slice() else {
                            return Err(self.err(loc.0, "`Display` takes one type argument"));
                        };
                        let q = self.ty(inner)?;
                        if q.display {
                            return Err(self.err(loc.0, "`Display` does not nest"));
                        }
                        Ok(QTy { ty: q.ty, display: true })
                    }
                    // `List<T>` (LP2 draft).
                    "List" | "Set" | "Map" if !self.is_generic(n) => {
                        let count = if n == "Map" { 2 } else { 1 };
                        if args.len() != count {
                            let wanted = if count == 1 { "one type argument" } else { "two type arguments" };
                            return Err(self.err(loc.0, format!("`{n}` takes {wanted}")));
                        }
                        let mut types = Vec::new();
                        for a in args {
                            types.push(self.ty(a)?);
                        }
                        Ok(exact(self.collection(n, types, loc.0)?))
                    }
                    "Approx" => {
                        let precision = match args.as_slice() {
                            [TypeExpr::Named { module: None, name, args, .. }] if args.is_empty() => {
                                match name.text.as_str() {
                                    "P24" => Some(24),
                                    "P53" => Some(53),
                                    "P113" => Some(113),
                                    _ => None,
                                }
                            }
                            _ => None,
                        };
                        let p = precision
                            .ok_or_else(|| self.err(loc.0, "`Approx` takes one precision: `P24`, `P53` or `P113`"))?;
                        Ok(exact(Ty::Approx(p)))
                    }
                    // A word equality key names its word's puzzle (LG2.13; T1 draft): `WordEqualityKey` alone is a
                    // Full word's key, `WordEqualityKey<Jumbling>` a menu word's.
                    "WordEqualityKey" if !self.is_generic(n) && !args.is_empty() => {
                        let puzzle = match args.as_slice() {
                            [t] => index(t, Puzzle::of_name),
                            _ => None,
                        };
                        let p = puzzle.ok_or_else(|| {
                            self.err(loc.0, "`WordEqualityKey` takes one puzzle: `Full` or `Jumbling`")
                        })?;
                        Ok(exact(Ty::WordEqualityKey(p)))
                    }
                    _ if TYPE_CONSTRUCTORS.contains(&n) => self.tower_type(n, args, loc.0),
                    _ if BASE_TYPES.contains(&n) || self.is_generic(n) => {
                        if !args.is_empty() {
                            // LX-8's typed words, such as `Word<Full,Retained>`, are not the IR draft's: a Full word is
                            // `Word` and a jumbling word `MenuWord` (LB1.8).
                            return Err(self.err(loc.0, format!("`{n}` takes no type arguments")));
                        }
                        Ok(exact(match n {
                            "Unit" => Ty::Unit,
                            "Bool" => Ty::Bool,
                            "Nat" => Ty::Nat,
                            "Int" => Ty::Int,
                            "Rat" => Ty::Rat,
                            "Q5" => Ty::Q5,
                            "Text" => Ty::Text,
                            "Word" => Ty::Word,
                            "Target" => Ty::Target,
                            "Budget" => Ty::Budget,
                            "Status" => Ty::Status,
                            "Colour" => Ty::Colour,
                            "ApproxBool" => Ty::ApproxBool,
                            "Receipt" => Ty::Receipt,
                            "WordEqualityKey" => Ty::WordEqualityKey(Puzzle::Full),
                            "TraceEqualityKey" => Ty::TraceEqualityKey,
                            "CompressedWord" => Ty::CompressedWord,
                            "MenuWord" => Ty::MenuWord,
                            "Generator" => Ty::Generator,
                            "Bytes" => Ty::Bytes,
                            "WordStream" => Ty::WordStream,
                            "F2" => Ty::Field(Field::F2),
                            "F5" => Ty::Field(Field::F5),
                            "Pose" => Ty::Pose,
                            "PoseTableIndex" => Ty::PoseTableIndex,
                            "PoseTable" => Ty::PoseTable,
                            "Evidence" => Ty::Evidence,
                            "RotationRequest" => Ty::RotationRequest,
                            _ => match EndTest::of_type_name(n) {
                                Some(test) => Ty::EndTest(test),
                                None => Ty::Var(n.into()),
                            },
                        }))
                    }
                    // A sum type this module declares (T1 draft).
                    _ if self.scope.types.contains_key(n) => {
                        if !args.is_empty() {
                            return Err(self.err(loc.0, format!("the declared type `{n}` takes no type arguments")));
                        }
                        Ok(exact(Ty::Named { module: self.scope.name.clone(), name: n.into() }))
                    }
                    _ if type_indices().contains(&n) => {
                        let message = format!(
                            "`{n}` is an index of the identity tower: it is a type argument, as in `State<Full>`"
                        );
                        Err(self.err(loc.0, message))
                    }
                    _ => Err(self.err(loc.0, format!("unknown type `{n}`"))),
                }
            }
            TypeExpr::Fn { params, result, effects, .. } => {
                let params = params.iter().map(|p| self.ty(p)).collect::<R<Vec<_>>>()?;
                let (result, effects) = (self.ty(result)?, self.effects(effects)?);
                Ok(exact(Ty::Fn(Box::new(FnTy { params, result, effects, control: false }))))
            }
            TypeExpr::Record { fields, .. } => {
                let mut seen = BTreeSet::new();
                let mut out = Vec::new();
                for (name, t) in fields {
                    if !seen.insert(name.text.as_str()) {
                        return Err(self.err(name.loc.0, format!("field `{}` appears twice", name.text)));
                    }
                    out.push((name.text.clone(), self.ty(t)?));
                }
                Ok(exact(Ty::Record(out)))
            }
        }
    }

    /// A type of the identity tower (T1 drafts) with its static indices as type arguments: `Piece<P>`, `Sticker<P>`,
    /// `Slot<P>`, `State<P>`, `Reachability<P>` and `Derivation<P>` take a puzzle; `Digest<P, L>` and
    /// `LevelValue<P, L>` a puzzle and a level; `Verdict<P, L>` a puzzle and a level, and `Verdict<P, L, G>` a goal
    /// too; `Holds<P, G>` a puzzle and a goal; `Cost<P, U>` a puzzle and a cost unit; `Partial<T>` a type.
    fn tower_type(&self, n: &str, args: &[TypeExpr], span: Span) -> R<QTy> {
        let exact = |ty| QTy { ty, display: false };
        if n == "Partial" {
            let [inner] = args else { return Err(self.err(span, "`Partial` takes one type argument")) };
            return Ok(exact(Ty::Partial(Box::new(self.ty(inner)?))));
        }
        let shape = match n {
            "Digest" | "LevelValue" => "a puzzle and a level, as in `Digest<Jumbling, labels>`",
            "Verdict" => "a puzzle, a level and optionally a goal, as in `Verdict<Jumbling, labels, sticker_test>`",
            "Holds" => "a puzzle and a goal, as in `Holds<Jumbling, exact_pose>`",
            "Cost" => "a puzzle and a cost unit, as in `Cost<Full, generator>`",
            _ => "one puzzle, `Full` or `Jumbling`",
        };
        let refuse = || self.err(span, format!("`{n}` takes {shape}"));
        let puzzle = args.first().and_then(|t| index(t, Puzzle::of_name)).ok_or_else(refuse)?;
        let level = || args.get(1).and_then(|t| index(t, Level::of_name)).ok_or_else(refuse);
        let goal = |i: usize| args.get(i).and_then(|t| index(t, Goal::of_name)).ok_or_else(refuse);
        let count = |c: usize| if args.len() == c { Ok(()) } else { Err(refuse()) };
        let ty = match n {
            "Piece" | "Sticker" | "Slot" | "State" | "Reachability" | "Derivation" => {
                count(1)?;
                match n {
                    "Piece" => Ty::Piece(puzzle),
                    "Sticker" => Ty::Sticker(puzzle),
                    "Slot" => Ty::Slot(puzzle),
                    "State" => Ty::State(puzzle),
                    "Reachability" => Ty::Reachability(puzzle),
                    _ => Ty::Derivation(puzzle),
                }
            }
            "Digest" => {
                count(2)?;
                Ty::Digest(puzzle, level()?)
            }
            "LevelValue" => {
                count(2)?;
                Ty::LevelValue(puzzle, level()?)
            }
            "Verdict" if args.len() == 3 => Ty::Verdict(puzzle, level()?, Some(goal(2)?)),
            "Verdict" => {
                count(2)?;
                Ty::Verdict(puzzle, level()?, None)
            }
            "Holds" => {
                count(2)?;
                Ty::Holds(puzzle, goal(1)?)
            }
            _ => {
                count(2)?;
                let unit = args.get(1).and_then(|t| index(t, CostUnit::of_name)).ok_or_else(refuse)?;
                Ty::Cost(puzzle, unit)
            }
        };
        Ok(exact(ty))
    }

    /// `alias.Name`: a sum type that the imported module `alias` declares and exports (T1 draft).
    fn imported_type(&self, alias: &Name, name: &Name, args: &[TypeExpr], span: Span) -> R<Ty> {
        let Some(module) = self.scope.aliases.get(&alias.text) else {
            return Err(self.err(alias.loc.0, format!("`{}` names no imported module", alias.text)));
        };
        let (a, n) = (alias.text.as_str(), name.text.as_str());
        match self.all.iter().find(|s| &s.name == module).and_then(|s| s.types.get(n)) {
            None => Err(self.err(name.loc.0, format!("module `{module}` declares no type `{n}`"))),
            Some(false) => Err(self.err(name.loc.0, format!("module `{module}` does not export the type `{n}`"))),
            Some(true) if !args.is_empty() => {
                Err(self.err(span, format!("the declared type `{a}.{n}` takes no type arguments")))
            }
            Some(true) => Ok(Ty::Named { module: module.clone(), name: n.into() }),
        }
    }

    /// An `effects` list (LG3.1, LG3.2, LG3.8): effect names, capability names and generic effect variables.
    fn effects(&self, names: &[Name]) -> R<EffectBound> {
        let mut bound = EffectBound::default();
        let mut seen = BTreeSet::new();
        for name in names {
            let n = name.text.as_str();
            if !seen.insert(n) {
                return Err(self.err(name.loc.0, format!("`{n}` is listed twice")));
            }
            let effect = match n {
                "snapshot" => Some(Effect::ReadSnapshot),
                "view" => Some(Effect::ChangeView),
                "workspace" => Some(Effect::ChangeWorkspace),
                "preview" => Some(Effect::PreparePreview),
                "budget" => Some(Effect::Budgets),
                "file" => Some(Effect::GrantedFile),
                "random" => Some(Effect::SeededRandomness),
                _ => None,
            };
            let cap = capability(n);
            if effect.is_none() && cap.is_none() {
                if !self.is_generic(n) {
                    let message = format!("`{n}` is not an effect, a capability or a generic parameter");
                    return Err(self.err(name.loc.0, message));
                }
                bound.vars.insert(n.into());
            }
            bound.effects.extend(effect);
            bound.capabilities.extend(cap);
        }
        Ok(bound)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The public name lists are the ones lowering reads: every capability name is a capability, and no listed name is
    /// bindable.
    #[test]
    fn the_public_name_lists_are_the_ones_lowering_reads() {
        assert!(capability_names().iter().all(|n| capability(n).is_some()));
        let all = ["file", "clock", "random", "network", "process", "session_file", "x"];
        assert_eq!(all.iter().filter(|n| capability(n).is_some()).count(), capability_names().len());
        assert!(orders().iter().chain(keywords()).chain(builtins()).all(|n| reserved(n)));
        assert_eq!(effect_names(), EFFECTS);
    }

    /// The built-in constructors are the IR's (T1 draft): those of `Verdict`, `Partial`, `Reachability` and
    /// `Derivation`, each once; no constructor is a reserved name, and every index names one puzzle, level, goal or
    /// cost unit.
    #[test]
    fn the_built_in_constructors_and_indices_are_the_irs() {
        let nat = QTy { ty: Ty::Nat, display: false };
        let sums = [
            Ty::Verdict(Puzzle::Full, Level::Labels, None),
            Ty::Partial(Box::new(nat)),
            Ty::Reachability(Puzzle::Full),
            Ty::Derivation(Puzzle::Full),
        ];
        let mut names: Vec<&str> = sums.iter().flat_map(|t| t.builtin_ctors().unwrap()).map(|(n, _)| n).collect();
        let total = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), total, "a constructor name of two built-in sum types");
        let mut listed = constructors().to_vec();
        listed.sort_unstable();
        assert_eq!(listed, names);
        assert!(constructors().iter().all(|n| !reserved(n)));
        assert!(INDEXED.iter().all(|n| !reserved(n) && !CONSTRUCTORS.contains(n)));
        let indices = type_indices();
        let count =
            Puzzle::ALL.len() + Level::ALL.len() + Goal::ALL.len() + CostUnit::ALL.len() + RotationOp::ALL.len();
        assert_eq!(indices.len(), count);
        let mut distinct = indices.clone();
        distinct.sort_unstable();
        distinct.dedup();
        assert_eq!(distinct.len(), indices.len());
        assert!(indices.iter().all(|n| !reserved(n) && !BASE_TYPES.contains(n) && !TYPE_CONSTRUCTORS.contains(n)));
    }

    /// `BUILTINS`, `INDEXED` and `Body::builtin` name the same operations: each lowers when it is called with
    /// arguments of its shape. Lowering does not type the call; the checker does.
    #[test]
    fn every_reserved_operation_has_a_lowering() {
        for op in BUILTINS.iter().chain(&INDEXED) {
            let op = *op;
            let call = match op {
                "read_snapshot" | "declassified" | "file_read" => format!("{op}<Nat>(\"q\")"),
                "write_workspace" => format!("{op}<Nat>(\"r\", 1)"),
                "file_write" => format!("{op}(\"p\", 1)"),
                "tag" | "colour" | "target" => format!("{op}(\"x\")"),
                "bytes" | "text_decode_hex" => format!("{op}(\"00\")"),
                "rng_init" => format!("{op}(\"root\", \"0\")"),
                "if" | "display_if" => format!("{op}(true, 1, 2)"),
                "used_steps" | "unused_steps" | "budget_status" | "random_draw" | "read_clock" => format!("{op}()"),
                "exact_add" | "exact_less" | "exact_eq" | "and" | "or" | "approx_add" | "approx_less"
                | "approx_and" | "propose" | "index" | "push" | "concat" | "conjugate" | "commutator" | "compose"
                | "contains" | "insert" | "lookup" | "exact_mul" | "field_add" | "field_sub" | "field_mul"
                | "approx_sub" | "approx_mul" | "approx_div" | "exclude" | "word_stream" => format!("{op}(1, 2)"),
                "list" | "set" => format!("{op}<Nat>(1, 2)"),
                "map" => format!("{op}<Nat, Nat>(1, 2)"),
                "elements" | "keys" | "entries" => format!("{op}(1, ascending)"),
                "expand" | "q5_of" => format!("{op}(1, 2, 3)"),
                "child" => format!(
                    "{op}(record {{ steps = 2 }}, fn() -> Nat {{ return 1; }}, fn(s: Status) -> Nat {{ return 2; }})"
                ),
                "repeat" => format!("{op}(2, 0, fn(acc: Nat) -> Nat {{ return acc; }})"),
                // The identity tower's operations (T1 drafts) name their static indices as type arguments.
                "snapshot" => format!("{op}<Jumbling>()"),
                "project" => format!("{op}<labels>(1)"),
                "compare" => format!("{op}<labels>(1, 2)"),
                "derive" | "import" => format!("{op}(1, 2)"),
                "check" | "imply" => format!("{op}<exact_pose>(1)"),
                "to_cost" => format!("{op}<Full, generator>(1)"),
                "rotation" => format!("{op}<menu_drag>(0, \"LX9B1|H|1:0|0:0|0:0\\n\")"),
                _ => format!("{op}(1)"),
            };
            // A stage operation lowers only in a stage module.
            let header =
                if StageOp::of_name(op).is_some() { "stage vertex m ops 1 overdraw 1" } else { "module m requires []" };
            let source =
                format!("edition \"6cs-1\";\n{header};\n\nfn f() -> Nat effects [] {{\n    return {call};\n}}\n");
            let file = crate::parse(source.as_bytes());
            assert!(file.diagnostics.is_empty(), "{op}: {:#?}", file.diagnostics);
            if let Err(e) = lower(&[file]) {
                panic!("{op}: {e}");
            }
        }
    }
}
