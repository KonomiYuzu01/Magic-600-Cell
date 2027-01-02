use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use c600_digest::sha256_hex;
use c600_ir::{Callee, Effect, EndTest, Expr, FnKind, Function, Goal, KernelOp, Level, Program, Puzzle, QTy, ReceiptField, Ty};

use super::{
    check, entry_fn, stage_entry, Admission, Diagnostic, Grant, IrError, Policy, Row, Separation, StateRead,
    EFFECT_UNDECLARED, IR_VERSION_UNSUPPORTED, NEVER_GRANTED, NOT_GRANTED,
};

/// The table in force: version 3 (owner, 31 December 2026).
pub const TABLE_V3: &[u8] = include_bytes!("../policy/table-v3.json");
/// The table before it, whose verdicts and identity an older record names.
pub const TABLE_V2: &[u8] = include_bytes!("../policy/table-v2.json");
/// The base tier of both.
pub const BASE_TIER_V2: &[u8] = include_bytes!("../policy/base-tier-v2.json");

const DECLASSIFIERS: [&str; 4] = ["setup_search_named_target", "repair_pair", "solver_pick", "admitted_class"];

#[derive(Debug, PartialEq, Eq)]
pub struct PolicyError(pub String);

impl fmt::Display for PolicyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PolicyError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum AuthorClass {
    BuiltIn,
    Own,
    ForkedBuiltIn,
    Imported,
    Unknown,
}

impl AuthorClass {
    pub const ALL: [Self; 5] = [Self::BuiltIn, Self::Own, Self::ForkedBuiltIn, Self::Imported, Self::Unknown];

    pub fn name(self) -> &'static str {
        match self {
            Self::BuiltIn => "built_in",
            Self::Own => "own",
            Self::ForkedBuiltIn => "forked_built_in",
            Self::Imported => "imported",
            Self::Unknown => "unknown",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|class| class.name() == name)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Facts {
    None,
    StateIndependent,
    StateDependent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ruling {
    In,
    Out,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum TierItem {
    Function { module: String, entry: String },
    Row(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TierEntry {
    pub item: TierItem,
    pub source: String,
    pub definition: String,
    pub facts: Facts,
    pub ruling: Ruling,
    pub classes: Option<BTreeSet<AuthorClass>>,
    pub clauses: Vec<String>,
    pub reason: String,
    pub lean: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reads {
    ClassRows,
    BaseTier,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewRule {
    NamedWordAndExceptions,
    AdmittedClass,
    Refused,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisplayRule {
    Rule6,
    Unchecked,
    NothingAfterStateRead,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapabilityRow {
    pub class: AuthorClass,
    pub reads: Reads,
    pub preview: PreviewRule,
    pub display: DisplayRule,
    /// The puzzle on which one program of the class may both read the state and prepare previews. `None` keeps the two
    /// apart everywhere, as version 2 does for every class (LG3.13, BND.39).
    pub reads_and_prepares: Option<Puzzle>,
}

/// OV-5's policy data, identified by the digest of the original table bytes (BND.27, BND.28).
#[derive(Debug)]
pub struct PolicyTable {
    identity: String,
    version: u64,
    admitted: BTreeSet<AuthorClass>,
    declassifiers: BTreeSet<String>,
    capabilities: BTreeMap<AuthorClass, CapabilityRow>,
    /// The rows that also answer in portions: a read declared with a record is one, and it is for observation only.
    in_portions: BTreeSet<String>,
    base_tier: Vec<TierEntry>,
    base_tier_sha256: String,
}

impl PolicyTable {
    pub fn load(table: &[u8], base_tier: &[u8]) -> Result<Self, PolicyError> {
        let mut root = Parser::parse(table, "table")?.object("table")?;
        let version = root.integer("policy_table")?;
        if !matches!(version, 2 | 3) {
            return Err(error("table.policy_table", "unsupported version"));
        }
        root.expect_text("form", "capability_separation")?;
        root.expect_text("flow_rule", "on")?;
        root.expect_text("stop_rule", "capability_separation")?;

        let mut admitted = BTreeSet::new();
        for name in root.texts("admitted")? {
            match AuthorClass::from_name(&name) {
                Some(class @ (AuthorClass::Own | AuthorClass::ForkedBuiltIn)) => {
                    admitted.insert(class);
                }
                _ => return Err(error("table.admitted", format_args!("cannot admit `{name}`"))),
            }
        }
        let declassifiers: BTreeSet<_> = root.texts("declassifiers")?.into_iter().collect();
        if let Some(id) = declassifiers.iter().find(|id| !DECLASSIFIERS.contains(&id.as_str())) {
            return Err(error("table.declassifiers", format_args!("unknown declassifier `{id}`")));
        }

        let mut transparent = root.take("transparent")?.object("table.transparent")?;
        transparent.expect_text("list", "base-tier-v2.json")?;
        let base_tier_sha256 = transparent.text("sha256")?;
        transparent.finish()?;
        if base_tier_sha256.len() != 64 || !base_tier_sha256.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            return Err(error("table.transparent.sha256", "expected 64 lowercase hexadecimal digits"));
        }
        if base_tier_sha256 != sha256_hex(base_tier) {
            return Err(error("table.transparent.sha256", "base-tier digest mismatch"));
        }

        let capabilities = load_capabilities(root.array("capabilities")?, &admitted, version)?;
        // Version 2 knows no portions, so a table of it with the key is refused as every unknown field is.
        let in_portions = if version == 2 { Vec::new() } else { root.texts("in_portions")? };
        let mut sinks = root.take("sinks")?.object("table.sinks")?;
        let expected_sinks: [(&str, &[&str]); 2] = [
            ("preview", &["preview_word", "preview_target"]),
            ("store_block", &["draft", "workspace", "file", "record"]),
        ];
        for (field, expected) in expected_sinks {
            if sinks.texts(field)?.as_slice() != expected {
                return Err(error(&sinks.field(field), format_args!("expected {expected:?}")));
            }
        }
        sinks.finish()?;
        root.finish()?;

        let base_tier = load_base_tier(base_tier, &admitted)?;
        let read = |row: &String| {
            base_tier.iter().any(|entry| matches!(&entry.item, TierItem::Row(name) if name == row) && entry.ruling == Ruling::In)
        };
        if let Some(row) = in_portions.iter().find(|row| !read(row)) {
            return Err(error("table.in_portions", format_args!("`{row}` is no row that the base tier lets in")));
        }
        Ok(Self {
            in_portions: in_portions.into_iter().collect(),
            identity: sha256_hex(table),
            version,
            admitted,
            declassifiers,
            capabilities,
            base_tier,
            base_tier_sha256,
        })
    }

    /// The table in force.
    pub fn v3() -> Result<Self, PolicyError> {
        Self::load(TABLE_V3, BASE_TIER_V2)
    }

    /// The table before it, for the records that name it.
    pub fn v2() -> Result<Self, PolicyError> {
        Self::load(TABLE_V2, BASE_TIER_V2)
    }

    /// The table with this identity, of those that approvals name; None for one that this build does not know.
    pub fn named(identity: &str) -> Result<Option<Self>, PolicyError> {
        let known = [Self::v3()?, Self::v2()?];
        Ok(known.into_iter().find(|table| table.identity == identity))
    }

    pub fn identity(&self) -> &str {
        &self.identity
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn admitted(&self) -> &BTreeSet<AuthorClass> {
        &self.admitted
    }

    pub fn declassifiers(&self) -> &BTreeSet<String> {
        &self.declassifiers
    }

    /// The declassifier view used by the built-in, tool-authoring and research admission paths.
    pub fn policy(&self) -> Policy {
        Policy::enabling(&self.declassifiers.iter().map(String::as_str).collect::<Vec<_>>())
    }

    pub fn capability(&self, class: AuthorClass) -> &CapabilityRow {
        // Loading requires exactly one row per author class.
        &self.capabilities[&class]
    }

    /// Whether one program of `class` may both read the state and prepare previews on `puzzle`. A puzzle that the host does
    /// not name is no puzzle of the exception (BND.21).
    pub fn reads_and_prepares(&self, class: AuthorClass, puzzle: Option<Puzzle>) -> bool {
        puzzle.is_some() && self.capability(class).reads_and_prepares == puzzle
    }

    /// The rows that answer in portions too, for observation only (owner, 31 December 2026).
    pub fn in_portions(&self) -> &BTreeSet<String> {
        &self.in_portions
    }

    pub fn base_tier(&self) -> &[TierEntry] {
        &self.base_tier
    }

    pub fn base_tier_sha256(&self) -> &str {
        &self.base_tier_sha256
    }

    pub fn tier_function(&self, module: &str, entry: &str) -> Option<&TierEntry> {
        self.base_tier
            .iter()
            .find(|item| matches!(&item.item, TierItem::Function { module: m, entry: e } if m == module && e == entry))
    }

    pub fn tier_row(&self, row: &str) -> Option<&TierEntry> {
        self.base_tier.iter().find(|item| matches!(&item.item, TierItem::Row(name) if name == row))
    }

    pub fn admits_function(&self, module: &str, entry: &str) -> bool {
        self.tier_function(module, entry).is_some_and(|item| item.ruling == Ruling::In)
    }

    pub fn admits_function_for(&self, module: &str, entry: &str, author: AuthorClass) -> bool {
        author != AuthorClass::BuiltIn
            && self
                .tier_function(module, entry)
                .is_some_and(|item| item.ruling == Ruling::In && item.classes.as_ref().is_none_or(|c| c.contains(&author)))
    }

    pub fn admits_row(&self, row: &str) -> bool {
        self.tier_row(row).is_some_and(|item| item.ruling == Ruling::In)
    }

    pub fn admits_row_for(&self, row: &str, author: AuthorClass) -> bool {
        author != AuthorClass::BuiltIn
            && self
                .tier_row(row)
                .is_some_and(|item| item.ruling == Ruling::In && item.classes.as_ref().is_none_or(|c| c.contains(&author)))
    }

    /// The rows the base tier rules `in` (OV-5): the engine rows a solver's tool may read.
    pub fn admitted_rows(&self) -> BTreeSet<String> {
        self.base_tier
            .iter()
            .filter_map(|entry| match &entry.item {
                TierItem::Row(row) if entry.ruling == Ruling::In => Some(row.clone()),
                _ => None,
            })
            .collect()
    }

    pub fn admitted_rows_for(&self, author: AuthorClass) -> BTreeSet<String> {
        if author == AuthorClass::BuiltIn {
            return BTreeSet::new();
        }
        self.base_tier
            .iter()
            .filter_map(|entry| match &entry.item {
                TierItem::Row(row)
                    if entry.ruling == Ruling::In && entry.classes.as_ref().is_none_or(|c| c.contains(&author)) =>
                {
                    Some(row.clone())
                }
                _ => None,
            })
            .collect()
    }

    pub fn state_independent_rows(&self) -> BTreeSet<String> {
        self.base_tier
            .iter()
            .filter_map(|entry| match &entry.item {
                TierItem::Row(row) if entry.ruling == Ruling::In && entry.facts == Facts::StateIndependent => {
                    Some(row.clone())
                }
                _ => None,
            })
            .collect()
    }
}

fn load_capabilities(
    rows: Vec<Json>,
    admitted: &BTreeSet<AuthorClass>,
    version: u64,
) -> Result<BTreeMap<AuthorClass, CapabilityRow>, PolicyError> {
    let mut capabilities = BTreeMap::new();
    for (index, row) in rows.into_iter().enumerate() {
        let field = format!("table.capabilities[{index}]");
        let mut row = row.object(&field)?;
        row.expect_text("profile", "solving")?;
        let name = row.text("class")?;
        let class = AuthorClass::from_name(&name)
            .ok_or_else(|| error(&row.field("class"), format_args!("unknown class `{name}`")))?;
        let (reads, preview, display) = if class == AuthorClass::BuiltIn {
            row.expect_text("reads", "class_rows")?;
            row.expect_text("preview", "named_word_and_exceptions")?;
            row.expect_text("display", "rule_6")?;
            (Reads::ClassRows, PreviewRule::NamedWordAndExceptions, DisplayRule::Rule6)
        } else {
            row.expect_text("reads", "base_tier")?;
            let preview = match (row.text("preview")?.as_str(), admitted.contains(&class)) {
                ("admitted_class", true) => PreviewRule::AdmittedClass,
                ("refused", false) => PreviewRule::Refused,
                _ => return Err(error(&row.field("preview"), "expected a preview rule that agrees with admitted")),
            };
            let (display_text, display) = if matches!(class, AuthorClass::Own | AuthorClass::ForkedBuiltIn) {
                ("unchecked", DisplayRule::Unchecked)
            } else {
                ("nothing_after_state_read", DisplayRule::NothingAfterStateRead)
            };
            row.expect_text("display", display_text)?;
            (Reads::BaseTier, preview, display)
        };
        // Version 3 states the rule in every row. Only the solver's own tools may have the exception, and only on Full.
        let reads_and_prepares = if version == 2 {
            None
        } else {
            match row.text("reads_and_prepares")?.as_str() {
                "never" => None,
                "full" if class == AuthorClass::Own && preview == PreviewRule::AdmittedClass => Some(Puzzle::Full),
                _ => return Err(error(&row.field("reads_and_prepares"), "expected never, or full for the class own")),
            }
        };
        row.finish()?;
        if capabilities.insert(class, CapabilityRow { class, reads, preview, display, reads_and_prepares }).is_some() {
            return Err(error(&format!("{field}.class"), format_args!("duplicate class `{name}`")));
        }
    }
    if capabilities.len() != AuthorClass::ALL.len() {
        return Err(error("table.capabilities", "expected one row for every author class"));
    }
    Ok(capabilities)
}

fn load_base_tier(
    bytes: &[u8],
    admitted: &BTreeSet<AuthorClass>,
) -> Result<Vec<TierEntry>, PolicyError> {
    let mut root = Parser::parse(bytes, "base_tier")?.object("base_tier")?;
    // Version 3 changed no ruling, so both tables name version 2's list.
    if root.integer("policy_table")? != 2 {
        return Err(error("base_tier.policy_table", "version differs from the list's"));
    }
    let entries = root.array("entries")?;
    root.finish()?;
    if entries.is_empty() {
        return Err(error("base_tier.entries", "expected at least one entry"));
    }
    let entries: Vec<_> = entries
        .into_iter()
        .enumerate()
        .map(|(index, entry)| load_tier_entry(entry, &format!("base_tier.entries[{index}]"), admitted))
        .collect::<Result<_, _>>()?;
    let mut seen = BTreeSet::new();
    for (index, entry) in entries.iter().enumerate() {
        if !seen.insert(&entry.item) {
            let field = match entry.item {
                TierItem::Function { .. } => "entry",
                TierItem::Row(_) => "row",
            };
            return Err(error(
                &format!("base_tier.entries[{index}].{field}"),
                format_args!("duplicate {:?}", entry.item),
            ));
        }
    }
    Ok(entries)
}

fn load_tier_entry(
    value: Json,
    field: &str,
    admitted: &BTreeSet<AuthorClass>,
) -> Result<TierEntry, PolicyError> {
    let mut entry = value.object(field)?;
    let item = match entry.text("kind")?.as_str() {
        "function" => TierItem::Function { module: entry.text("module")?, entry: entry.text("entry")? },
        "row" => {
            let row = entry.text("row")?;
            if row.contains('*') {
                return Err(error(&entry.field("row"), "wildcard row names are not supported"));
            }
            TierItem::Row(row)
        }
        _ => return Err(error(&entry.field("kind"), "expected function or row")),
    };
    let ruling = match entry.fields.remove("ruling") {
        Some(Json::Text(text)) if text == "in" => Ruling::In,
        Some(Json::Text(text)) if text == "out" => Ruling::Out,
        _ => return Err(error(&entry.field("ruling"), "unruled entry, expected in or out")),
    };
    let facts = match entry.text("facts")?.as_str() {
        "none" => Facts::None,
        "state-independent" => Facts::StateIndependent,
        "state-dependent" => Facts::StateDependent,
        _ => return Err(error(&entry.field("facts"), "unknown facts")),
    };
    let classes = if entry.fields.contains_key("classes") {
        let names = entry.texts("classes")?;
        if names.is_empty() {
            return Err(error(&entry.field("classes"), "expected at least one author class"));
        }
        let mut set = BTreeSet::new();
        for name in names {
            match AuthorClass::from_name(&name) {
                Some(class) if admitted.contains(&class) => {
                    set.insert(class);
                }
                _ => return Err(error(&entry.field("classes"), format_args!("cannot admit class `{name}`"))),
            }
        }
        Some(set)
    } else {
        None
    };
    let source = entry.text("source")?;
    if !valid_source(&source) {
        let expected = "expected a relative slash-separated path, `#` and the name of a definition";
        return Err(error(&entry.field("source"), expected));
    }
    let clauses = entry.texts("clauses")?;
    if clauses.is_empty() {
        return Err(error(&entry.field("clauses"), "expected at least one clause"));
    }
    let definition = entry.text("definition")?;
    let reason = entry.text("reason")?;
    let lean = entry.text("lean")?;
    entry.finish()?;
    Ok(TierEntry { item, source, definition, facts, ruling, classes, clauses, reason, lean })
}

/// `<file>#<name>`: the file and the definition's own name in it. It has no line number, so code that moves in its file
/// leaves the policy identity, and with it every approval, as it is.
fn valid_source(source: &str) -> bool {
    source.split_once('#').is_some_and(|(path, name)| {
        !path.contains(['\\', ':'])
            && path.split('/').all(|segment| !matches!(segment, "" | "." | ".."))
            && name.split("::").all(|part| {
                !part.starts_with(|first: char| first.is_ascii_digit())
                    && !part.is_empty()
                    && part.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
            })
    })
}

/// [`admit_on`] for a puzzle that the caller does not name: no program both reads the state and prepares previews.
pub fn admit_under(
    table: &PolicyTable,
    program: &Program,
    module: &str,
    function: &str,
    author: AuthorClass,
    grant: &Grant,
    shipped: &BTreeSet<String>,
) -> Result<Admission, IrError> {
    admit_on(None, table, program, module, function, author, grant, shipped)
}

/// Check a solving-profile tool for a session of `puzzle` under OV-5. The host vouches for `shipped` module names by
/// source digest. Built-in tools use [`crate::admit_built_in`] with their reviewed class rows.
/// A reachable call to a missing function returns `Err`, as does a missing entry summary. The caller treats either
/// error as a refusal.
#[allow(clippy::too_many_arguments)]
pub fn admit_on(
    puzzle: Option<Puzzle>,
    table: &PolicyTable,
    program: &Program,
    module: &str,
    function: &str,
    author: AuthorClass,
    grant: &Grant,
    shipped: &BTreeSet<String>,
) -> Result<Admission, IrError> {
    if author == AuthorClass::BuiltIn {
        return Err(IrError("a built-in tool is admitted by admit_built_in".into()));
    }
    let report = check(program)?;
    if report.diagnostics.iter().any(|d| d.code == IR_VERSION_UNSUPPORTED) {
        return Ok(Admission {
            diagnostics: report.diagnostics,
            separation: Separation::default(),
            open_cells: Vec::new(),
            foreign: None,
        });
    }
    let summary = report
        .summary(module, function)
        .cloned()
        .ok_or_else(|| IrError(format!("no function `{module}.{function}`")))?;
    let mut diagnostics = report.diagnostics;
    diagnostics.extend(stage_entry(program, module, function));
    let mut refuse = |code, note| {
        diagnostics.push(Diagnostic {
            code,
            module: module.to_string(),
            function: function.to_string(),
            path: "entry".into(),
            value_type: None,
            display_control: false,
            qualifier_erasure: false,
            mismatch: None,
            note,
        });
    };
    for cap in &summary.capabilities {
        let note = if NEVER_GRANTED.contains(cap) {
            format!("{cap:?} access is never granted in 1.0 (LG3.8)")
        } else if !grant.capabilities.contains(cap) {
            format!("the run grants no {cap:?} capability; a declaration or an import supplies none (LG3.9)")
        } else {
            continue;
        };
        refuse(summary.ungranted(*cap), note);
    }

    let reached = Reachable::from_entry(program, module, function, &engine_row_names(table))?;
    for (&(m, name), f) in &reached.functions {
        if shipped.contains(m)
            && (f.exported || (m, name) == (module, function))
            && !table.admits_function_for(m, name, author)
        {
            refuse(NOT_GRANTED, format!("`{m}.{name}` is outside the admitted base tier (OV-5, BND.64, BND.67)"));
        }
    }
    for m in reached.choice_readers.iter().filter(|m| shipped.contains(**m)) {
        refuse(NOT_GRANTED, format!("shipped module `{m}` cannot read the solver's choices (OV-5)"));
    }
    for row in &reached.rows {
        if !table.admits_row_for(row, author) {
            refuse(NOT_GRANTED, format!("read row `{row}` is outside the admitted base tier (OV-5, BND.64, BND.67)"));
        }
    }
    // The checker's own rows are the authority for what the entry reads (BND.57); the walk above only attributes them
    // to engine rows and workspace records. A row the checker records that the walk did not attribute is a read that
    // admission would otherwise not judge, so it is refused and counts as a state read (BND.21: fail closed).
    let unattributed: Vec<String> = summary
        .rows
        .iter()
        .filter_map(|row| match row {
            Row::Read(query) if !reached.rows.contains(query) && !reached.workspace_reads.contains(query.as_str()) => {
                Some(query.clone())
            }
            Row::Resolve if !reached.rows.contains("resolve") => Some("resolve".into()),
            _ => None,
        })
        .collect();
    for row in &unattributed {
        refuse(NOT_GRANTED, format!("read row `{row}` is not attributed by the base-tier walk (OV-5, BND.21, BND.57)"));
    }
    // A callable known only by its type names no row. The walk reads the body of every callable that the program writes,
    // wherever it travels, so what stays unnamed is one from outside. It is refused as a row that the base tier does not
    // list (BND.21: fail closed). A run takes no callable as an argument today, and this does not lean on that.
    if summary.rows.contains(&Row::Unknown) && reached.given_callable {
        refuse(
            NOT_GRANTED,
            "the entry calls a function that it is given or reads, and nobody can name what that one reads or changes: \
             write the function in the program (OV-5, BND.21, BND.57)"
                .into(),
        );
    }
    let entry =
        entry_fn(program, module, function).ok_or_else(|| IrError(format!("no function `{module}.{function}`")))?;
    if entry.kind == FnKind::Helper && summary.effects.contains(&Effect::ChangeWorkspace) {
        refuse(
            EFFECT_UNDECLARED,
            "the entry is no command, and a workspace change occurs only inside a command the solver invokes (LG3.5)"
                .into(),
        );
    }

    let unknown = !summary.unresolved.is_empty() || !summary.vars.is_empty();
    let independent = table.state_independent_rows();
    let separation = Separation {
        prepares_previews: unknown || summary.effects.contains(&Effect::PreparePreview),
        reads_state: unknown
            || summary
                .state_reads
                .iter()
                .any(|read| matches!(read, StateRead::Outcome | StateRead::Callable | StateRead::Declassifier(_)))
            || !reached.beyond_the_tier.is_empty()
            || !reached.workspace_reads.is_empty()
            || !unattributed.is_empty()
            || reached.rows.iter().any(|row| !independent.contains(row))
            || reached.functions.keys().any(|&(m, name)| {
                table
                    .tier_function(m, name)
                    .is_some_and(|entry| entry.ruling == Ruling::In && entry.facts == Facts::StateDependent)
            }),
    };
    let foreign = reached.functions.keys().map(|&(m, _)| m).find(|&m| m != module && !shipped.contains(m));
    let foreign = foreign.map(str::to_owned);
    let capability = table.capability(author);
    let reads_restricted_row = reached
        .rows
        .iter()
        .any(|row| table.tier_row(row).is_some_and(|e| e.ruling == Ruling::In && e.classes.is_some()));
    // A state that is read in portions is read for observation only (owner, 31 December 2026, Q11.3).
    let in_portions = reached.record_reads.iter().any(|row| table.in_portions.contains(*row));
    let observes_only = "a program that reads the state in portions prepares no preview and returns or writes no word: \
                         name the pieces or slots that it needs instead (LG3.13, BND.39, OV-10)";
    if separation.prepares_previews {
        // Version 3's exception opens reads of the state, and nothing else that separation keeps from a preview: what a
        // run learns from its own preview (BND.42), a declassifier's result, an observation row of the jumbled solve, and
        // a read that the walk could not judge.
        let reads_state_alone = !unknown
            && unattributed.is_empty()
            && !reads_restricted_row
            && reached.beyond_the_tier.is_empty();
        if capability.preview == PreviewRule::Refused {
            refuse(
                NOT_GRANTED,
                format!(
                    "a tool of class `{}` prepares no preview in a solving session (BND.84, BND.21, OV-5)",
                    author.name()
                ),
            );
        } else if in_portions && table.reads_and_prepares(author, puzzle) {
            refuse(NOT_GRANTED, observes_only.into());
        } else if separation.reads_state && !(reads_state_alone && table.reads_and_prepares(author, puzzle)) {
            refuse(
                NOT_GRANTED,
                "this program cannot both read the state and prepare a preview: write one tool that reads, and another \
                 that prepares the preview (LG3.13, BND.39, OV-5)"
                    .into(),
            );
        } else if let (true, Some(m)) = (separation.reads_state, &foreign) {
            refuse(
                NOT_GRANTED,
                format!(
                    "this program cannot both read the state and prepare a preview, because it uses module `{m}`, which \
                     is neither your own nor one of the built-in modules (LG3.13, BND.39, OV-9)"
                ),
            );
        }
    }
    // The base tier is the whole list of a solver's reads, and it names no declassifier, which is the built-in tools'
    // alone (BND.54), and no outcome of a preview. Beside a preview the separation above has refused both already.
    if !separation.prepares_previews {
        for row in &reached.beyond_the_tier {
            let what = match row {
                Row::Declassified(id) => format!("the declassifier `{id}`"),
                _ => "the outcome of a preview".into(),
            };
            refuse(NOT_GRANTED, format!("{what} is outside the admitted base tier (OV-5, BND.42, BND.54, BND.67)"));
        }
    }
    if (reads_restricted_row || in_portions)
        && !separation.prepares_previews
        && (super::carries_word(&entry.result.ty) || reached.writes_word)
    {
        let of_the_jumbled_solve = "a program that reads a jumbled-solve observation row prepares no preview and returns \
                                    or writes no word (LG3.13, BND.39, OV-5)";
        refuse(NOT_GRANTED, if reads_restricted_row { of_the_jumbled_solve } else { observes_only }.into());
    }
    if capability.display == DisplayRule::NothingAfterStateRead
        && separation.reads_state
        && summary.effects.contains(&Effect::ChangeView)
    {
        refuse(
            NOT_GRANTED,
            format!(
                "a tool of class `{}` that read the state publishes nothing in a solving session (OV-5)",
                author.name()
            ),
        );
    }
    Ok(Admission { diagnostics, separation, open_cells: Vec::new(), foreign })
}

/// [`admit_under`] for a `forked_built_in` tool, with OV-5's first fork limit: in the solving profile a fork is
/// never a fork of a research-tier entry. `lineage` lists every module the fork descends from, its parent first and
/// the shipped module it started from last, so a fork of a fork is judged by its whole line; the host records it when
/// it forks (BND.19: an edit never changes a class). `research` names the research tier's modules (`c600-library`'s
/// research tier rows, BND.64). A fork any of whose ancestors is such a module is refused with
/// `LG3:capability.not_granted` at path `entry`, beside whatever [`admit_under`] finds. An empty lineage reads as
/// unknown and is refused the same way (BND.21). The other two limits are the
/// boundary's: a fork inherits no declassifier, and a pick from a fork's list is fixed only when the list is in the
/// shipped manifest (`c600-run`'s `BoundaryPolicy::fixed_lists`).
#[allow(clippy::too_many_arguments)]
pub fn admit_fork_under(
    table: &PolicyTable,
    program: &Program,
    module: &str,
    function: &str,
    lineage: &[&str],
    research: &BTreeSet<String>,
    grant: &Grant,
    shipped: &BTreeSet<String>,
) -> Result<Admission, IrError> {
    let mut admission = admit_under(table, program, module, function, AuthorClass::ForkedBuiltIn, grant, shipped)?;
    let research_parent = lineage.iter().find(|parent| research.contains(**parent));
    if lineage.is_empty() || research_parent.is_some() {
        let parent = research_parent.map_or("an unrecorded parent", |parent| *parent);
        admission.diagnostics.push(Diagnostic {
            code: NOT_GRANTED,
            module: module.to_string(),
            function: function.to_string(),
            path: "entry".into(),
            value_type: None,
            display_control: false,
            qualifier_erasure: false,
            mismatch: None,
            note: if research_parent.is_some() {
                format!(
                    "a forked built-in tool is never a fork of the research-tier module `{parent}` in the solving \
                     profile (OV-5, BND.64)"
                )
            } else {
                format!("a forked built-in tool with {parent} reads unknown (OV-5, BND.21)")
            },
        });
    }
    Ok(admission)
}

#[derive(Default)]
struct Reachable<'a> {
    functions: BTreeMap<(&'a str, &'a str), &'a Function>,
    /// Engine rows by name: a keyed snapshot read's query, and a typed kernel operation's row (`KernelOp::row`).
    rows: BTreeSet<String>,
    workspace_reads: BTreeSet<&'a str>,
    choice_readers: BTreeSet<&'a str>,
    /// The rows of keyed reads whose declared answer is a record, or a type that the walk does not know: for a row that
    /// answers a list otherwise, a portion.
    record_reads: BTreeSet<&'a str>,
    writes_word: bool,
    /// The declassified reads and the outcomes of previews ([`Row::Declassified`], [`Row::Outcome`]). They are taken from
    /// the bodies and not from the summary: a helper that takes its callable by a fixed bound says only that it may read.
    beyond_the_tier: BTreeSet<Row>,
    /// A callable with an effect that has a row may come from outside the program: a parameter that the entry names in its
    /// body, or a read of any function reached, is declared to hold one. Its body is none that the walk sees.
    given_callable: bool,
}

impl<'a> Reachable<'a> {
    fn from_entry(
        program: &'a Program,
        module: &'a str,
        function: &'a str,
        engine_rows: &BTreeSet<String>,
    ) -> Result<Self, IrError> {
        let mut reached = Self::default();
        let mut pending = vec![(module, function)];
        while let Some((module, name)) = pending.pop() {
            if reached.functions.contains_key(&(module, name)) {
                continue;
            }
            let f = entry_fn(program, module, name).ok_or_else(|| IrError(format!("no function `{module}.{name}`")))?;
            if reached.functions.is_empty() {
                let mut named = BTreeSet::new();
                super::free_names(&f.body, &mut Vec::new(), &mut named);
                reached.given_callable =
                    f.params.iter().any(|p| holds_rowed_callable(&p.ty.ty) && named.contains(p.name.as_str()));
            }
            reached.functions.insert((module, name), f);
            let mut expressions = vec![&f.body];
            while let Some(expr) = expressions.pop() {
                if matches!(expr, Expr::ReadSnapshotWith { query, .. } | Expr::ReadSnapshot { query, .. } if query == "choices")
                {
                    reached.choice_readers.insert(module);
                }
                if let Expr::ReadSnapshotWith { ty: QTy { ty, .. }, .. }
                | Expr::ReadSnapshot { ty: QTy { ty, .. }, .. }
                | Expr::Declassified { ty, .. }
                | Expr::FileRead { ty, .. } = expr
                {
                    reached.given_callable |= holds_rowed_callable(ty);
                }
                match expr {
                    Expr::Call { callee: Callee::Fn { module: called, name }, .. }
                    | Expr::FnRef { module: called, name } => pending.push((called.as_deref().unwrap_or(module), name)),
                    Expr::ReadSnapshotWith { query, ty, .. } => {
                        reached.rows.insert(query.clone());
                        if matches!(ty.ty, Ty::Record(_) | Ty::Var(_)) {
                            reached.record_reads.insert(query);
                        }
                    }
                    // A typed kernel operation is a snapshot read of its own row (the checker's `kernel_expr`), so
                    // the base tier and capability separation judge it as they judge a keyed read of that row.
                    Expr::Kernel { op, .. } => {
                        reached.rows.insert(op.row());
                    }
                    // A keyless read is served from the workspace store first and from the engine on a miss, so a
                    // name the checker knows as an engine row is also judged as that row (fail closed). It stays a
                    // workspace read too, so it still counts as a state read.
                    Expr::ReadSnapshot { query, .. } => {
                        if engine_rows.contains(query.as_str()) {
                            reached.rows.insert(query.clone());
                        }
                        reached.workspace_reads.insert(query);
                    }
                    Expr::WriteWorkspace { record, ty, .. } => {
                        if super::carries_word(&ty.ty)
                            || record == "draft"
                            || record.starts_with("draft/")
                            || record.starts_with("solving/draft")
                            || record == "macro"
                            || record.starts_with("macro/")
                        {
                            reached.writes_word = true;
                        }
                    }
                    Expr::Declassified { id, .. } => {
                        reached.beyond_the_tier.insert(Row::Declassified(id.clone()));
                    }
                    Expr::ReadReceipt { field, .. } if !matches!(field, ReceiptField::Id | ReceiptField::Base) => {
                        reached.beyond_the_tier.insert(Row::Outcome);
                    }
                    _ => {}
                }
                expressions.extend(expr.children());
            }
        }
        Ok(reached)
    }
}

/// The effects whose operations have rows in chapter 07's grant table ([`Row`]): what a callable known only by its type may
/// do without a row that anybody can name ([`Row::Unknown`]).
const ROWED: [Effect; 4] = [Effect::ReadSnapshot, Effect::ChangeView, Effect::ChangeWorkspace, Effect::PreparePreview];

/// Whether a value of type `ty` may hold, at any depth, a callable whose bound has an effect that a row of chapter 07's
/// grant table names. A callable's own parameters and result count too. A declared sum type's payload never holds one.
fn holds_rowed_callable(ty: &Ty) -> bool {
    let mut pending = vec![ty];
    while let Some(ty) = pending.pop() {
        match ty {
            Ty::Fn(f) => {
                if f.effects.effects.iter().any(|effect| ROWED.contains(effect)) {
                    return true;
                }
                pending.extend(f.params.iter().chain([&f.result]).map(|part| &part.ty));
            }
            Ty::Record(fields) => pending.extend(fields.iter().map(|(_, field)| &field.ty)),
            other => pending.extend(other.parts().into_iter().map(|part| &part.ty)),
        }
    }
    false
}

/// The engine row names the checker can see: the base tier's rows, the identity tower's kernel rows and the end tests'
/// rows. The engine's full row set is the profile host's, which the checker does not depend on (KN6.2); the boundary
/// refuses a keyless read of any other engine row at run time. The check is by name, so a workspace record a program
/// names like an engine row is judged as that row too (fail closed). The kernel list is written out because the
/// operations take a level or a puzzle; the boundary's run-time refusal covers a row this list misses.
fn engine_row_names(table: &PolicyTable) -> BTreeSet<String> {
    let mut rows: BTreeSet<String> = table
        .base_tier()
        .iter()
        .filter_map(|entry| match &entry.item {
            TierItem::Row(row) => Some(row.clone()),
            TierItem::Function { .. } => None,
        })
        .collect();
    let kernel = [
        KernelOp::Snapshot(Puzzle::Full),
        KernelOp::Project(Level::Labels),
        KernelOp::Digest,
        KernelOp::Compare(Level::Labels),
        KernelOp::Derive,
        KernelOp::Import,
        KernelOp::Reachability,
        KernelOp::Resolve,
    ];
    rows.extend(kernel.into_iter().chain(Goal::ALL.into_iter().map(KernelOp::Check)).map(KernelOp::row));
    rows.extend(EndTest::ALL.into_iter().map(|test| test.row().to_string()));
    rows.insert("repair_list".into());
    rows
}

fn error(field: &str, message: impl fmt::Display) -> PolicyError {
    PolicyError(format!("{field}: {message}"))
}

enum Json {
    Integer(u64),
    Text(String),
    Array(Vec<Json>),
    Object(BTreeMap<String, Json>),
    Literal,
}

impl Json {
    fn object(self, field: &str) -> Result<Object<'_>, PolicyError> {
        match self {
            Self::Object(fields) => Ok(Object { field, fields }),
            _ => Err(error(field, "expected an object")),
        }
    }

    fn text(self, field: &str) -> Result<String, PolicyError> {
        match self {
            Self::Text(text) if !text.is_empty() => Ok(text),
            _ => Err(error(field, "expected non-empty text")),
        }
    }
}

struct Object<'a> {
    field: &'a str,
    fields: BTreeMap<String, Json>,
}

impl Object<'_> {
    fn field(&self, key: &str) -> String {
        format!("{}.{key}", self.field)
    }

    fn take(&mut self, key: &str) -> Result<Json, PolicyError> {
        self.fields.remove(key).ok_or_else(|| error(&self.field(key), "missing key"))
    }

    fn finish(self) -> Result<(), PolicyError> {
        if let Some(key) = self.fields.keys().next() {
            return Err(error(&self.field(key), "unknown key"));
        }
        Ok(())
    }

    fn integer(&mut self, key: &str) -> Result<u64, PolicyError> {
        match self.take(key)? {
            Json::Integer(number) => Ok(number),
            _ => Err(error(&self.field(key), "expected a non-negative integer")),
        }
    }

    fn text(&mut self, key: &str) -> Result<String, PolicyError> {
        self.take(key)?.text(&self.field(key))
    }

    fn expect_text(&mut self, key: &str, expected: &str) -> Result<(), PolicyError> {
        if !matches!(self.take(key)?, Json::Text(text) if text == expected) {
            return Err(error(&self.field(key), format_args!("unsupported value, expected `{expected}`")));
        }
        Ok(())
    }

    fn array(&mut self, key: &str) -> Result<Vec<Json>, PolicyError> {
        match self.take(key)? {
            Json::Array(items) => Ok(items),
            _ => Err(error(&self.field(key), "expected an array")),
        }
    }

    fn texts(&mut self, key: &str) -> Result<Vec<String>, PolicyError> {
        let field = self.field(key);
        let texts: Vec<_> = self
            .array(key)?
            .into_iter()
            .enumerate()
            .map(|(index, item)| item.text(&format!("{field}[{index}]")))
            .collect::<Result<_, _>>()?;
        if texts.iter().collect::<BTreeSet<_>>().len() != texts.len() {
            return Err(error(&field, "duplicate value"));
        }
        Ok(texts)
    }
}

// JSON reading follows the LP1 vector reader, with field paths and stricter input checks for policy files.
struct Parser<'a> {
    input: &'a str,
    pos: usize,
}

impl<'a> Parser<'a> {
    fn parse(bytes: &'a [u8], field: &str) -> Result<Json, PolicyError> {
        if bytes.starts_with(b"\xef\xbb\xbf") || bytes.contains(&b'\r') {
            return Err(error(field, "expected UTF-8 without BOM or CR bytes"));
        }
        let input = std::str::from_utf8(bytes).map_err(|e| error(field, e))?;
        let mut parser = Self { input, pos: 0 };
        let value = parser.value(field, 0)?;
        if &input[parser.pos..] != "\n" {
            return Err(error(
                field,
                format_args!("expected one final LF with no trailing data at byte {}", parser.pos),
            ));
        }
        Ok(value)
    }

    fn peek(&self) -> Option<u8> {
        self.input.as_bytes().get(self.pos).copied()
    }

    fn whitespace(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n')) {
            self.pos += 1;
        }
    }

    fn take(&mut self, byte: u8) -> bool {
        if self.peek() != Some(byte) {
            return false;
        }
        self.pos += 1;
        true
    }

    fn expect(&mut self, byte: u8, field: &str) -> Result<(), PolicyError> {
        if self.take(byte) {
            Ok(())
        } else {
            Err(error(field, format_args!("expected `{}` at byte {}", char::from(byte), self.pos)))
        }
    }

    fn value(&mut self, field: &str, depth: usize) -> Result<Json, PolicyError> {
        // The policy schemas are shallow. Bound recursion on malformed nested input.
        if depth > 32 {
            return Err(error(field, "JSON is nested too deeply"));
        }
        self.whitespace();
        match self.peek() {
            Some(b'{') => self.object(field, depth),
            Some(b'[') => self.array(field, depth),
            Some(b'"') => self.string(field).map(Json::Text),
            Some(b'0'..=b'9') => self.integer(field).map(Json::Integer),
            Some(b't') => self.literal("true", field),
            Some(b'f') => self.literal("false", field),
            Some(b'n') => self.literal("null", field),
            _ => Err(error(field, format_args!("expected a JSON value at byte {}", self.pos))),
        }
    }

    fn literal(&mut self, literal: &str, field: &str) -> Result<Json, PolicyError> {
        if self.input.as_bytes()[self.pos..].starts_with(literal.as_bytes()) {
            self.pos += literal.len();
            Ok(Json::Literal)
        } else {
            Err(error(field, format_args!("invalid literal at byte {}", self.pos)))
        }
    }

    fn integer(&mut self, field: &str) -> Result<u64, PolicyError> {
        let start = self.pos;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        let digits = &self.input[start..self.pos];
        if (digits.starts_with('0') && digits.len() > 1) || matches!(self.peek(), Some(b'.' | b'e' | b'E')) {
            return Err(error(field, "expected a non-negative JSON integer"));
        }
        digits.parse().map_err(|e| error(field, e))
    }

    fn array(&mut self, field: &str, depth: usize) -> Result<Json, PolicyError> {
        self.expect(b'[', field)?;
        self.whitespace();
        let mut items = Vec::new();
        if !self.take(b']') {
            loop {
                let item = format!("{field}[{}]", items.len());
                items.push(self.value(&item, depth + 1)?);
                self.whitespace();
                if self.take(b']') {
                    break;
                }
                self.expect(b',', &item)?;
            }
        }
        Ok(Json::Array(items))
    }

    fn object(&mut self, field: &str, depth: usize) -> Result<Json, PolicyError> {
        self.expect(b'{', field)?;
        self.whitespace();
        let mut fields = BTreeMap::new();
        if !self.take(b'}') {
            loop {
                self.whitespace();
                let key = self.string(field)?;
                let key_field = format!("{field}.{key}");
                if fields.contains_key(&key) {
                    return Err(error(&key_field, "duplicate key"));
                }
                self.whitespace();
                self.expect(b':', &key_field)?;
                fields.insert(key, self.value(&key_field, depth + 1)?);
                self.whitespace();
                if self.take(b'}') {
                    break;
                }
                self.expect(b',', &key_field)?;
            }
        }
        Ok(Json::Object(fields))
    }

    fn string(&mut self, field: &str) -> Result<String, PolicyError> {
        self.expect(b'"', field)?;
        let mut out = String::new();
        loop {
            let start = self.pos;
            while !matches!(self.peek(), None | Some(b'"' | b'\\' | 0..=0x1f)) {
                self.pos += 1;
            }
            // An ASCII quote, backslash or control byte never splits a UTF-8 sequence.
            out.push_str(&self.input[start..self.pos]);
            match self.peek() {
                Some(b'"') => {
                    self.pos += 1;
                    return Ok(out);
                }
                Some(b'\\') => {
                    self.pos += 1;
                    let escaped = self.peek().ok_or_else(|| error(field, "unterminated escape"))?;
                    self.pos += 1;
                    out.push(match escaped {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => self.unicode_escape(field)?,
                        _ => return Err(error(field, "invalid string escape")),
                    });
                }
                Some(_) => return Err(error(field, "unescaped control byte in a string")),
                None => return Err(error(field, "unterminated string")),
            }
        }
    }

    fn unicode_escape(&mut self, field: &str) -> Result<char, PolicyError> {
        let high = self.hex4(field)?;
        let code = if (0xd800..0xdc00).contains(&high) {
            self.expect(b'\\', field)?;
            self.expect(b'u', field)?;
            let low = self.hex4(field)?;
            if !(0xdc00..0xe000).contains(&low) {
                return Err(error(field, "unpaired surrogate"));
            }
            0x10000 + ((high - 0xd800) << 10) + (low - 0xdc00)
        } else {
            high
        };
        char::from_u32(code).ok_or_else(|| error(field, "invalid Unicode code point"))
    }

    fn hex4(&mut self, field: &str) -> Result<u32, PolicyError> {
        let digits = self
            .input
            .get(self.pos..self.pos + 4)
            .filter(|digits| digits.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or_else(|| error(field, "expected four hexadecimal digits after \\u"))?;
        self.pos += 4;
        u32::from_str_radix(digits, 16).map_err(|e| error(field, e))
    }
}
