//! PS3.3's workspace targets (I2b): saved macros and the shared command keys, with every other workspace section
//! recorded in the raw copy (PS3.6).
//!
//! - Macro sets: the session's `macro_library` (ids `library:<name>`) and the experiment workspace's
//!   `personal_macros` (ids `workspace:<id>`) become typed `c600-macro` records under BND.23's imported-macro
//!   provenance (`own`, `import` of the macro's own canonical recipe bytes, FP.18), in
//!   one `c600-macro-set` in `workspace/macros.json`. Every recipe is normalised, limit-checked and expanded like an
//!   event recipe. Its identity and full collateral claims (model, primitive count, `effect_hash` and `support`) are
//!   checked against the recipe's own effect (PS3.3); the claims, and those that cannot be checked (derivation, A/B
//!   evidence), stay as unverified legacy metadata. One failing macro records its whole section; an empty library
//!   writes no member.
//! - Command keys: the experiment workspace's shared `keybinds.commands` are classified against the pinned alias
//!   table (FP.15, H12), whose identity is verified first. All of them are recorded in milestone 1, each as
//!   `key:command:<code>`: the frozen reference reader has no key-map family yet, so no `workspace/keymap.json` is written.
//!   A key whose target would convert (non-null, no argument, one routing context) cites the alias version.
//! - Twist keys are bank-scoped in 0.4 (the word a key types depends on the key set's captured slots and grip
//!   frames), so under DT-M1 K6 they are recorded with no guessed word, as are bank-scoped key sets, grip keys, the
//!   top-level `keybinds` and every other section.

use std::collections::{BTreeMap, BTreeSet};

use c600_digest::{hex, sha256_hex, Sha256};
use c600_kernel::json::{self, Value};
use c600_session::persist::codec::{charge, nat_text, parse, Json};
use c600_session::persist::codes::{DIGEST, FORMAT};
use c600_session::persist::Refusal;

use super::{recipe_steps, Records, Report};
use crate::package::{Collateral, Replay};
use crate::zip::require;

const ALIASES: &[u8] = include_bytes!("../../../../docs/progress/1.0/command-aliases.json");
const COMMAND_TABLE: &[u8] = include_bytes!("../../../../docs/progress/1.0/command-table.json");
/// FP.15's alias pin.
const ALIAS_VERSION: &str = "en4-2026-11-05.3";
const ALIAS_DIGEST: &str = "5ef9a34103f9411f6b11eda5d371c34f561df43bcb0cf707c6910d23e042c3c5";

const RETAINED: &str = "This workspace section is retained in the raw database.";
const EMPTY: &str = "Empty workspace section.";
const SECTION_CONVERTED: &str = "Converted every saved macro.";
const MACRO_CONVERTED: &str =
    "Converted with its replayed recipe; its identity and collateral claims match its effect.";
const MACRO_INVALID: &str = "This saved macro failed its recipe, identity or claim checks.";
const MACRO_LIMIT: &str = "This saved macro exceeds a recipe limit.";
const MACRO_SIBLING: &str =
    "Another macro in this section failed its checks, so the section stays in the raw database.";
const MACROS_CONVERTED: &str = "Converted the saved macros with their replayed recipes.";
const KEY_RESOLVED: &str = "Alias en4-2026-11-05.3 resolves this key; the frozen reference reader has no key-map \
                            family yet, so it is retained in the raw database.";
const KEYS_RETAINED: &str = "Command keys are retained in the raw database.";
const KEY_REMOVED: &str = "A removed legacy key has no 1.0 binding.";
const KEY_UNKNOWN: &str = "The legacy command has no alias row.";
const KEY_OBSOLETE: &str = "The legacy command has no 1.0 target.";
const KEY_ARGUMENTS: &str = "The 1.0 target needs arguments the legacy key never stored.";
const KEY_CONTEXT: &str = "The 1.0 target has no single routing context.";
const KEY_INVALID: &str = "The legacy key binding is not a physical code with a command ID.";
const TWIST_KEY: &str = "A 0.4 twist key is bank-scoped: its word depends on the key set's captured slots and grip \
                         frames (DT-M1 K6).";
const BANK_KEYS: &str = "Bank-scoped key sets have no 1.0 routing scope (DT-M1 K6).";
const FLAT_KEYS: &str = "The legacy key map's actions depend on live input and have no alias rows.";
const KEYBINDS_INVALID: &str = "The legacy key bindings have an unknown shape.";
const OTHER_MODEL: &str = "The experiment workspace belongs to a different model.";

/// The experiment workspace's fields whose empty value is 0.4's own default (`adapter.py`'s `new_workspace` and
/// `workspace_defaults`): an empty one holds no saved work.
const EMPTY_DEFAULTS: &[&str] = &[
    "bank_overrides",
    "captures",
    "contexts",
    "current",
    "filter",
    "grip_frames",
    "inspected",
    "inspected_position",
    "keybinds",
    "next",
    "personal_macros",
    "reference",
    "saved_filters",
    "target",
    "target_requirement",
    "templates",
];

pub(super) struct Context<'r, 'a> {
    pub report: &'r mut Report,
    pub records: &'r mut Records,
    pub replay: &'a dyn Replay,
    pub recipe_contract: &'r Json,
}

/// Convert the current session's workspace sections and return the macro set's Ref, if any macro converted.
pub(super) fn convert(sections: &BTreeMap<String, Value>, ctx: &mut Context<'_, '_>) -> Result<Option<Json>, Refusal> {
    let mut macros = Vec::new();
    for (name, value) in sections {
        let item = format!("workspace:{name}");
        match name.as_str() {
            "macro_library" => {
                if library(value, "library:", ctx, &mut macros)? {
                    ctx.report.add(item, "converted", if is_empty(value) { EMPTY } else { SECTION_CONVERTED });
                } else {
                    record(ctx.report, item, &["macro_sets"], RETAINED)?;
                }
            }
            "layout" => layout(value, ctx, &mut macros)?,
            "keybinds" if is_empty(value) => ctx.report.add(item, "converted", EMPTY),
            "keybinds" => record(ctx.report, item, &["twist_keys", "command_keys"], FLAT_KEYS)?,
            _ if is_empty(value) && name != "rules" => ctx.report.add(item, "converted", EMPTY),
            "rules" | "named_sets" | "filter_sequence" | "sequence_index" => {
                record(ctx.report, item, &["filters"], RETAINED)?
            }
            _ => record(ctx.report, item, &["preferences"], RETAINED)?,
        }
    }

    if macros.is_empty() {
        return Ok(None);
    }
    ctx.report.target("macro_sets", "The converted macros could not be stored.");
    macros.sort_by(|a: &Macro, b| a.id.cmp(&b.id));
    let mut entries = Vec::new();
    for item in macros {
        entries.push(item.store(ctx)?);
    }
    let set =
        ctx.records.wire("macro-set", Json::object([("entries", Json::List(entries)), ("origin", Json::Null)]))?;
    ctx.report.add("macro_sets", "converted", MACROS_CONVERTED);
    Ok(Some(set))
}

fn is_empty(value: &Value) -> bool {
    match value {
        Value::Object(fields) => fields.is_empty(),
        Value::Array(items) => items.is_empty(),
        Value::Null => true,
        _ => false,
    }
}

/// Record a section in the raw copy, or refuse the import without it (PS3.6).
fn record(report: &mut Report, item: String, targets: &[&str], reason: &'static str) -> Result<(), Refusal> {
    report.target(item.clone(), "This workspace section requires the raw database.");
    require(report.options.raw_copy, FORMAT)?;
    report.add(item, "recorded", reason);
    for &target in targets {
        report.add(target, "recorded", reason);
    }
    Ok(())
}

fn layout(value: &Value, ctx: &mut Context<'_, '_>, macros: &mut Vec<Macro>) -> Result<(), Refusal> {
    let item = "workspace:layout".to_owned();
    let Some(fields) = value.as_object() else {
        return record(ctx.report, item, &["preferences"], RETAINED);
    };
    let mut retained = false;
    for (name, inner) in fields {
        if name != "magic600_experiment" {
            retained = true;
            continue;
        }
        let Some(workspace) = inner.as_object() else {
            retained = true;
            continue;
        };
        if workspace.get("model").and_then(Value::as_str) != Some(ctx.replay.model_id()) {
            return record(
                ctx.report,
                item,
                &["macro_sets", "filters", "twist_keys", "command_keys", "preferences"],
                OTHER_MODEL,
            );
        }
        for (key, entry) in workspace {
            match key.as_str() {
                "model" => {}
                "version" if entry.as_i64() == Some(1) => {}
                "personal_macros" => {
                    if !library(entry, "workspace:", ctx, macros)? {
                        retained = true;
                        record(ctx.report, "workspace:layout.personal_macros".to_owned(), &["macro_sets"], RETAINED)?;
                    }
                }
                "keybinds" if !is_empty(entry) => {
                    retained = true;
                    keybinds(entry, ctx)?;
                }
                // Only a field 0.4 itself creates empty skips: an unknown field is recorded even when empty (PS3.6).
                _ if is_empty(entry) && EMPTY_DEFAULTS.contains(&key.as_str()) => {}
                "saved_filters" | "filter" => {
                    retained = true;
                    record(ctx.report, format!("workspace:layout.{key}"), &["filters"], RETAINED)?;
                }
                "captures" | "grip_frames" => {
                    retained = true;
                    record(ctx.report, format!("workspace:layout.{key}"), &["twist_keys"], TWIST_KEY)?;
                }
                _ => {
                    retained = true;
                    record(ctx.report, format!("workspace:layout.{key}"), &["preferences"], RETAINED)?;
                }
            }
        }
    }
    if retained {
        record(ctx.report, item, &[], RETAINED)
    } else {
        ctx.report.add(item, "converted", "Converted the experiment workspace's macros.");
        Ok(())
    }
}

struct Macro {
    id: String,
    name: String,
    revision: u128,
    steps: Json,
    word: Vec<i32>,
    metadata: Json,
    /// The exact recipe source bytes this macro was converted from (FP.18's retained recipe source).
    source: Vec<u8>,
}

impl Macro {
    fn store(self, ctx: &mut Context<'_, '_>) -> Result<Json, Refusal> {
        let recipe = store_recipe(ctx.records, self.steps, &self.word, ctx.recipe_contract)?;
        ctx.records.wire_with(
            "macro",
            Json::object([
                ("id", Json::Text(self.id)),
                ("name", Json::Text(self.name)),
                ("revision", nat_text(self.revision)),
                ("value", recipe),
                ("metadata", self.metadata),
                ("evidence", Json::List(Vec::new())),
            ]),
            super::macro_assistance(&self.source),
        )
    }
}

/// The recipe record of a verified expansion, as event recipes store it.
pub(super) fn store_recipe(records: &mut Records, steps: Json, word: &[i32], contract: &Json) -> Result<Json, Refusal> {
    let mut hash = Sha256::new();
    for letter in word {
        hash.update(&letter.to_le_bytes());
    }
    records.wire(
        "recipe",
        Json::object([
            ("steps", steps),
            ("primitive_count", nat_text(word.len() as u128)),
            ("expansion", super::digest_hex("recipe_expansion", &hex(&hash.finish()))),
            ("contract", contract.clone()),
        ]),
    )
}

/// Validate one macro section. Returns false, with each macro's outcome reported, when any macro fails: the
/// section is then recorded as a whole and none of its macros is imported.
fn library(value: &Value, prefix: &str, ctx: &mut Context<'_, '_>, out: &mut Vec<Macro>) -> Result<bool, Refusal> {
    let Some(entries) = value.as_object() else { return Ok(false) };
    let mut checked = Vec::new();
    let mut failed = BTreeSet::new();
    for (key, entry) in entries {
        let id = format!("{prefix}{key}");
        ctx.report.target(format!("macro:{id}"), MACRO_LIMIT);
        match check_macro(key, entry, prefix == "library:", ctx.replay)? {
            Some(mut found) => {
                found.id = id;
                checked.push(found);
            }
            None => {
                failed.insert(id);
            }
        }
    }
    if failed.is_empty() {
        for found in &checked {
            ctx.report.add(format!("macro:{}", found.id), "converted", MACRO_CONVERTED);
        }
        out.extend(checked);
        return Ok(true);
    }
    for found in &checked {
        ctx.report.add(format!("macro:{}", found.id), "recorded", MACRO_SIBLING);
    }
    for id in failed {
        ctx.report.add(format!("macro:{id}"), "recorded", MACRO_INVALID);
    }
    Ok(false)
}

/// One saved macro: its recipe is normalised and expanded, and the stored claims that can be checked are checked.
/// A limit overrun refuses the import, as it does for an event recipe (PS3.4, PS1.11); only a recipe that is
/// invalid within the limits leaves its section recorded (PS3.6).
fn check_macro(key: &str, entry: &Value, library: bool, replay: &dyn Replay) -> Result<Option<Macro>, Refusal> {
    let limit = |refusal: &Refusal| refusal.limit.is_some() || refusal.code.contains(":resource_limit.");
    let Some(recipe) = entry.as_object().and_then(|fields| fields.get("recipe")) else { return Ok(None) };
    let source = recipe.canonical();
    let steps = match recipe_steps(&source) {
        Ok(steps) => steps,
        Err(refusal) if limit(&refusal) => return Err(refusal),
        Err(_) => return Ok(None),
    };
    let word = match replay.expand_recipe(&steps) {
        Ok(word) => word,
        Err(refusal) if limit(&refusal) => return Err(refusal),
        Err(_) => return Ok(None),
    };
    if word.is_empty() {
        return Ok(None);
    }
    charge("recipe_primitives", word.len() as u128)?;
    // The full collateral claim is checked against the recipe's own effect (PS3.3), never accepted as stored.
    let claims =
        entry.as_object().is_some_and(|fields| fields.contains_key("effect_hash") || fields.contains_key("support"));
    let collateral = if claims {
        match replay.collateral(&steps) {
            Ok(Some(collateral)) => Some(collateral),
            Err(refusal) if limit(&refusal) => return Err(refusal),
            _ => return Ok(None),
        }
    } else {
        None
    };
    Ok(check_claims(key, entry, library, replay, steps, word, collateral.as_ref())
        .map(|found| Macro { source: source.into_bytes(), ..found }))
}

/// 0.4's `support` claim: one `{orbit, pieces, stickers}` object of non-negative integers per moved orbit.
fn support_rows(value: &Value) -> Option<Vec<(i64, u64, u64)>> {
    value
        .as_array()?
        .iter()
        .map(|row| {
            let fields = row.as_object()?;
            let number = |name: &str| fields.get(name)?.as_i64().filter(|n| *n >= 0);
            (fields.len() == 3).then_some(())?;
            Some((number("orbit")?, number("stickers")? as u64, number("pieces")? as u64))
        })
        .collect()
}

fn check_claims(
    key: &str,
    entry: &Value,
    library: bool,
    replay: &dyn Replay,
    steps: Json,
    word: Vec<i32>,
    collateral: Option<&Collateral>,
) -> Option<Macro> {
    let fields = entry.as_object()?;
    if let Some(model) = fields.get("model_id") {
        (model.as_str() == Some(replay.model_id())).then_some(())?;
    }
    if let Some(hash) = fields.get("effect_hash") {
        (hash.as_str() == Some(collateral?.net_sha256.as_str())).then_some(())?;
    }
    if let Some(support) = fields.get("support") {
        (support_rows(support)? == collateral?.support).then_some(())?;
    }
    if let Some(count) = fields.get("primitive_count") {
        let matches = match count {
            Value::Int(n) => u64::try_from(*n).ok() == Some(word.len() as u64),
            Value::String(text) => text == &word.len().to_string(),
            _ => false,
        };
        matches.then_some(())?;
    }
    let (name, revision) = if library {
        (key.chars().count() <= 80).then_some(())?;
        (key.to_owned(), 0)
    } else {
        (fields.get("id")?.as_str()? == key).then_some(())?;
        let version = fields.get("version")?.as_i64().filter(|v| *v >= 1)?;
        (fields.get("name")?.as_str()?.to_owned(), version as u128)
    };
    let mut metadata = BTreeMap::new();
    metadata.insert("name".to_owned(), Json::Text(name.clone()));
    let mut legacy = BTreeMap::new();
    for (field, value) in fields {
        match field.as_str() {
            "recipe" | "id" => {}
            "name" if !library => {}
            "note" if value.as_str().is_some() => {
                metadata.insert("note".to_owned(), Json::Text(value.as_str()?.to_owned()));
            }
            "tags" if value.as_array().is_some_and(|tags| tags.iter().all(|tag| tag.as_str().is_some())) => {
                metadata.insert("tags".to_owned(), parse(value.canonical().as_bytes())?);
            }
            _ => {
                legacy.insert(field.clone(), parse(value.canonical().as_bytes())?);
            }
        }
    }
    metadata.insert("legacy".to_owned(), Json::Object(legacy));
    metadata.insert("legacy_status".to_owned(), Json::text("unverified"));
    let checked: Vec<_> = ["effect_hash", "model_id", "primitive_count", "support"]
        .into_iter()
        .filter(|claim| fields.contains_key(*claim))
        .map(Json::text)
        .collect();
    metadata.insert("checked_claims".to_owned(), Json::List(checked));
    Some(Macro { id: String::new(), name, revision, steps, word, metadata: Json::Object(metadata), source: Vec::new() })
}

/// The experiment workspace's key bindings, all recorded: every part reports its own item.
fn keybinds(value: &Value, ctx: &mut Context<'_, '_>) -> Result<(), Refusal> {
    let Some(fields) = value.as_object() else {
        return record(
            ctx.report,
            "workspace:layout.keybinds".to_owned(),
            &["twist_keys", "command_keys"],
            KEYBINDS_INVALID,
        );
    };
    for (name, inner) in fields {
        if is_empty(inner) && matches!(name.as_str(), "grips" | "twists" | "commands" | "banks") {
            continue;
        }
        let keys = || inner.as_object().map(|map| map.keys().cloned().collect::<Vec<_>>()).unwrap_or_default();
        match name.as_str() {
            "commands" => commands(inner, ctx)?,
            "twists" => {
                let codes = keys();
                if codes.is_empty() {
                    record(ctx.report, "key:twists".to_owned(), &["twist_keys"], TWIST_KEY)?;
                }
                for code in codes {
                    record(ctx.report, format!("key:twist:{code}"), &["twist_keys"], TWIST_KEY)?;
                }
            }
            "grips" => record(ctx.report, "key:grips".to_owned(), &["twist_keys"], TWIST_KEY)?,
            "banks" => {
                let banks = keys();
                if banks.is_empty() {
                    record(ctx.report, "key:banks".to_owned(), &["twist_keys", "command_keys"], BANK_KEYS)?;
                }
                for bank in banks {
                    record(ctx.report, format!("key:bank:{bank}"), &["twist_keys", "command_keys"], BANK_KEYS)?;
                }
            }
            _ => record(
                ctx.report,
                format!("workspace:layout.keybinds.{name}"),
                &["twist_keys", "command_keys"],
                KEYBINDS_INVALID,
            )?,
        }
    }
    Ok(())
}

/// Shared command keys. The alias pin is verified and each key is classified, but every key is recorded: the frozen
/// reference reader has no key-map family yet, so no `workspace/keymap.json` member is written (milestone 1).
fn commands(value: &Value, ctx: &mut Context<'_, '_>) -> Result<(), Refusal> {
    let Some(map) = value.as_object() else {
        return record(ctx.report, "key:commands".to_owned(), &["command_keys"], KEYBINDS_INVALID);
    };
    ctx.report.target("command_keys", "The pinned alias table failed its identity check.");
    let aliases = AliasTable::load(ALIASES)?;
    let contexts = command_contexts(COMMAND_TABLE)?;
    for (code, command) in map {
        record(ctx.report, format!("key:command:{code}"), &[], classify(code, command, &aliases, &contexts))?;
        ctx.report.add("command_keys", "recorded", KEYS_RETAINED);
    }
    Ok(())
}

/// Why a shared command key is retained: `KEY_RESOLVED` when the pinned alias table gives it an exact 1.0 binding
/// (a non-null target needing no argument, with one routing context), otherwise the reason it has none.
fn classify(
    code: &str,
    command: &Value,
    aliases: &AliasTable,
    contexts: &BTreeMap<String, Vec<String>>,
) -> &'static str {
    match command {
        _ if !physical_code(code) => KEY_INVALID,
        Value::Null => KEY_REMOVED,
        Value::String(id) => match aliases.cases.get(id.as_str()) {
            None => KEY_UNKNOWN,
            Some(None) => KEY_OBSOLETE,
            Some(Some(target)) if !target.complete => KEY_ARGUMENTS,
            Some(Some(target)) if contexts.get(target.command.as_str()).is_some_and(|c| c.len() == 1) => KEY_RESOLVED,
            Some(Some(_)) => KEY_CONTEXT,
        },
        _ => KEY_INVALID,
    }
}

/// A 0.4 physical code or chord such as `KeyQ`, `Shift+KeyQ` or `Control+Shift+KeyD`.
fn physical_code(code: &str) -> bool {
    !code.is_empty()
        && code.len() <= 64
        && code.split('+').all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric()))
}

fn parse_value(bytes: &[u8]) -> Result<Value, Refusal> {
    json::parse(bytes).map_err(|_| Refusal::new(FORMAT))
}

struct Target {
    command: String,
    /// No argument is left for the solver or the captured legacy data to supply.
    complete: bool,
}

struct AliasTable {
    cases: BTreeMap<String, Option<Target>>,
}

impl AliasTable {
    /// FP.15: version and digest under the table's own identity rule, or `PS1:input.digest_mismatch`.
    fn load(bytes: &[u8]) -> Result<Self, Refusal> {
        let Value::Object(mut table) = parse_value(bytes)? else { return Err(Refusal::new(DIGEST)) };
        let stated = table.remove("content_digest");
        let digest = sha256_hex(Value::Object(table.clone()).canonical().as_bytes());
        require(
            digest == ALIAS_DIGEST
                && stated.as_ref().and_then(Value::as_str) == Some(ALIAS_DIGEST)
                && table.get("version").and_then(Value::as_str) == Some(ALIAS_VERSION),
            DIGEST,
        )?;
        let mut cases = BTreeMap::new();
        for row in table.get("rows").and_then(Value::as_array).ok_or_else(|| Refusal::new(FORMAT))? {
            for case in row.get("cases").and_then(Value::as_array).ok_or_else(|| Refusal::new(FORMAT))? {
                let id = case.get("legacy_id").and_then(Value::as_str).ok_or_else(|| Refusal::new(FORMAT))?;
                let target = match case.get("target") {
                    Some(Value::Null) => None,
                    Some(target) => Some(Target {
                        command: target
                            .get("command")
                            .and_then(Value::as_str)
                            .ok_or_else(|| Refusal::new(FORMAT))?
                            .to_owned(),
                        complete: target.get("requires").and_then(Value::as_array).is_some_and(<[Value]>::is_empty)
                            && target.get("legacy_parameter").is_none(),
                    }),
                    None => return Err(Refusal::new(FORMAT)),
                };
                require(cases.insert(id.to_owned(), target).is_none(), FORMAT)?;
            }
        }
        Ok(Self { cases })
    }
}

/// Each 1.0 command's routing contexts.
fn command_contexts(bytes: &[u8]) -> Result<BTreeMap<String, Vec<String>>, Refusal> {
    let table = parse_value(bytes)?;
    let mut result = BTreeMap::new();
    for command in table.get("commands").and_then(Value::as_array).ok_or_else(|| Refusal::new(FORMAT))? {
        let id = command.get("id").and_then(Value::as_str).ok_or_else(|| Refusal::new(FORMAT))?;
        let contexts = command
            .get("contexts")
            .and_then(Value::as_array)
            .ok_or_else(|| Refusal::new(FORMAT))?
            .iter()
            .map(|context| context.as_str().map(str::to_owned).ok_or_else(|| Refusal::new(FORMAT)))
            .collect::<Result<Vec<_>, _>>()?;
        result.insert(id.to_owned(), contexts);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoReplay;

    impl Replay for NoReplay {
        fn model_id(&self) -> &str {
            "unused"
        }

        fn expand_recipe(&self, _: &Json) -> Result<Vec<i32>, Refusal> {
            panic!("a recipe refused before expansion was expanded")
        }

        fn replay_from(&self, _: Option<&[i32]>, _: &[&[i32]]) -> Result<crate::package::ReplayedPath, Refusal> {
            unreachable!()
        }
    }

    /// I2b read, major: a macro over a recipe limit refuses the import like an event recipe; it is not recorded.
    #[test]
    fn a_macro_over_a_recipe_limit_refuses_and_an_invalid_one_is_only_recorded() {
        let steps = vec![r#"{"kind":"word","moves":[1]}"#; 257].join(",");
        let entry = json::parse(format!(r#"{{"recipe":[{steps}]}}"#).as_bytes()).unwrap();
        let refusal = check_macro("long", &entry, true, &NoReplay).err().unwrap();
        assert_eq!(refusal.code, c600_session::persist::codes::SIZE);
        assert!(refusal.limit.is_some());
        let invalid = json::parse(br#"{"recipe":"not a recipe"}"#).unwrap();
        assert!(check_macro("bad", &invalid, true, &NoReplay).unwrap().is_none());
    }

    #[test]
    fn the_pinned_alias_table_passes_its_identity_rule() {
        let table = AliasTable::load(ALIASES).unwrap();
        let after = table.cases["after"].as_ref().unwrap();
        assert_eq!(after.command, "view.forecast.select");
        assert!(after.complete);
        assert!(table.cases["bank-next"].is_none());
        assert!(!table.cases["assign-a"].as_ref().unwrap().complete);
    }

    #[test]
    fn a_tampered_alias_table_is_a_digest_mismatch() {
        let text = std::str::from_utf8(ALIASES).unwrap();
        for (from, to) in [
            ("\"view.forecast.select\"", "\"view.forecast.other\""),
            ("en4-2026-11-05.3", "en4-2026-11-05.4"),
            (ALIAS_DIGEST, "0000000000000000000000000000000000000000000000000000000000000000"),
        ] {
            assert!(text.contains(from));
            let tampered = text.replacen(from, to, 1);
            assert_eq!(AliasTable::load(tampered.as_bytes()).err().unwrap().code, DIGEST, "{from}");
        }
    }

    #[test]
    fn classification_names_the_keys_the_alias_table_would_resolve() {
        let aliases = AliasTable::load(ALIASES).unwrap();
        let contexts = command_contexts(COMMAND_TABLE).unwrap();
        let id = |text: &str| Value::String(text.to_owned());
        for (code, command, reason) in [
            ("KeyX", id("phase-cleanup"), KEY_RESOLVED),
            ("Shift+KeyV", id("undo"), KEY_RESOLVED),
            ("KeyY", id("assign-a"), KEY_ARGUMENTS),
            ("KeyZ", id("bank-next"), KEY_OBSOLETE),
            ("KeyU", id("no-such-command"), KEY_UNKNOWN),
            ("KeyN", Value::Null, KEY_REMOVED),
            ("Key Q", id("undo"), KEY_INVALID),
            ("KeyM", Value::Int(3), KEY_INVALID),
        ] {
            assert_eq!(classify(code, &command, &aliases, &contexts), reason, "{code}");
        }
        // Every target the table would resolve has exactly one routing context, so none falls to KEY_CONTEXT.
        let resolvable = aliases.cases.values().flatten().filter(|target| target.complete).count();
        assert_eq!(resolvable, 69);
        for target in aliases.cases.values().flatten().filter(|target| target.complete) {
            assert_eq!(contexts[target.command.as_str()].len(), 1, "{}", target.command);
        }
    }

    #[test]
    fn physical_codes_are_codes_or_chords() {
        for code in ["KeyQ", "Shift+KeyQ", "Control+Shift+KeyD", "F1", "Backquote"] {
            assert!(physical_code(code), "{code}");
        }
        for code in ["", "Ctrl+", "+KeyQ", "Key Q", "Key/Q"] {
            assert!(!physical_code(code), "{code}");
        }
    }
}
