//! The document as the language reads it: a script's imports by name have the digest of the text in use
//! ([`c600_module::fork::Script`]), and every place that is answered is one of the solver's own text. What is wrong in the text
//! of a module that the script imports is told with that module's name and version and its own line.

use std::collections::BTreeMap;

use c600_check::StageLimits;
use c600_editor::{Document, Envelope, ModuleContext, SourceRange};
use c600_kernel::json::{self, Value as Json};
use c600_module::fork::{catalogue, headed, naming, newest, versioned, Kept, Misplaced, Script, Stand, Stands, Used};
use c600_module::Identity;
use c600_run::provenance;

use crate::text;

/// The headings that the names after `import x "` stand under.
const SHIPPED: &str = "Modules of the program";
const OWN: &str = "Your modules";
/// The checker limits of a stage in the solver's own view, shared with `own_stage.rs`.
const OWN_STAGE_LIMITS: &str = include_str!("../../host/src/own_stage_limits.json");

fn own_stage_limits() -> StageLimits {
    let parsed = json::parse(OWN_STAGE_LIMITS.as_bytes()).expect("own_stage_limits.json");
    let map = parsed.as_object().expect("limits object");
    let u64_field = |key: &str| u64::try_from(map[key].as_i64().expect("integer limit")).expect("non-negative limit");
    let mut weights = BTreeMap::new();
    for (op, value) in map["weights"].as_object().expect("weights object") {
        weights
            .insert(op.clone(), u64::try_from(value.as_i64().expect("weight integer")).expect("non-negative weight"));
    }
    StageLimits {
        tier: u8::try_from(u64_field("tier")).expect("tier"),
        weights,
        max_ops: u64_field("max_ops"),
        max_overdraw: u64_field("max_overdraw"),
        max_loop_count: u64_field("max_loop_count"),
        max_loop_depth: u32::try_from(u64_field("max_loop_depth")).expect("max_loop_depth"),
    }
}

pub(crate) struct Read {
    pub document: Document,
    /// The module context with the text of each import.
    pub context: ModuleContext,
    /// `None` for a text without an import, which is read as it is.
    pub script: Option<Script>,
    /// The imports that no text is used for.
    pub wrong: Vec<Misplaced>,
    /// Each text that the script uses, by its digest, and what the solver calls it.
    texts: BTreeMap<String, (String, Vec<u8>)>,
}

impl Read {
    pub fn of(own: &Document, stands: &Stands) -> Read {
        let (script, wrong) = (Script::read(own.bytes()), Vec::new());
        let context = ModuleContext::new().with_stage_limits(own_stage_limits());
        let mut read = Read { document: own.clone(), context, script, wrong, texts: BTreeMap::new() };
        if let Some(script) = &read.script {
            let (text, used) = script.with(stands);
            read.document = Document::open(text, own.units());
            for one in used {
                match one {
                    Ok(used) => used.all().for_each(|used| {
                        let digest = read.context.add_dependency(&*used.text, None);
                        let called = || used.copy.as_ref().map_or_else(|| used.called(), |(copy, _)| copy.clone());
                        read.texts.entry(digest).or_insert_with(|| (called(), used.text.clone()));
                    }),
                    Err(why) => read.wrong.push(why),
                }
            }
        }
        read
    }

    /// The range `range` of the text that was read, in the solver's text `own`; one of a third text stays what it is.
    pub fn place(&self, own: &Document, range: &SourceRange) -> SourceRange {
        match &self.script {
            Some(script) if range.digest == self.document.digest() => {
                SourceRange::new(own.digest(), script.place(range.start, true), script.place(range.end, true))
            }
            _ => range.clone(),
        }
    }

    /// `summary`, with the module, the version and the line in front when `range` is in a text that the script imports.
    pub fn told(&self, summary: &str, range: Option<&SourceRange>) -> String {
        let of = range.and_then(|range| Some((self.texts.get(&range.digest)?, range.start)));
        let Some(((called, text), at)) = of else { return summary.to_owned() };
        let line = text.iter().take(at).filter(|byte| **byte == b'\n').count() + 1;
        format!("{called}, line {line}: {summary}")
    }

    /// The position `at` of the solver's text `own` in the text that was read, both in the document's units.
    pub fn position(&self, own: &Document, at: usize) -> Result<usize, Envelope> {
        let Some(script) = &self.script else { return Ok(at) };
        let at = script.place(own.offset(own.digest(), at)?, false);
        self.document.host(&SourceRange::new(self.document.digest(), at, at)).map(|range| range.start)
    }
}

/// What the host told of the copies in use and the open puzzle's identity ([`crate::m6e_set_modules`]); `None` for
/// anything else. The host is asked at every change of the solver's text, so what is letter for letter in `had` is not read
/// again.
pub(crate) fn stands(told: &str, had: &Stands) -> Option<(Stands, Identity)> {
    if told.is_empty() {
        return Some((Stands::new(), Identity::full()));
    }
    let parsed = json::parse(told.as_bytes()).ok()?;
    let object = parsed.as_object()?;
    if !object.contains_key("stands") && !object.contains_key("identity") {
        return None;
    }
    let word = |row: &Json, key: &str| Some(row.get(key)?.as_str()?.to_owned());
    let row = |row: &Json| {
        let name = word(row, "replaces")?;
        let stand = match word(row, "reason") {
            Some(why) => Err(why),
            None => {
                let line =
                    row.get("line")?.as_array()?.iter().map(|own| Some((word(own, "record")?, word(own, "text")?)));
                let line = line.collect::<Option<Vec<_>>>()?;
                let line = || line.iter().map(|(record, text)| (record.as_bytes(), text.as_bytes()));
                let is = |kept: &&Kept| {
                    let had = kept.line().iter().map(|(record, text)| (record.bytes(), &**text));
                    had.eq(line().map(|(record, text)| (record.to_vec(), text)))
                };
                let known = had.get(&name).and_then(|stand| Some(&stand.as_ref().ok()?.kept)).filter(is).cloned();
                let kept = known.map_or_else(|| Kept::read(line()).ok(), Some)?;
                Ok(Stand { digest: word(row, "digest")?, kept })
            }
        };
        Some((name, stand))
    };
    let stands = match object.get("stands") {
        Some(list) => list.as_array()?.iter().map(row).collect::<Option<Stands>>()?,
        None => Stands::new(),
    };
    let identity = match object.get("identity") {
        Some(value) => Identity::from_json(&provenance::parse(value.canonical().as_bytes())?).ok()?,
        None => Identity::full(),
    };
    Some((stands, identity))
}

/// The puzzle name of `identity`: `"full"` or `"jumbling"`.
pub(crate) fn puzzle_name(identity: &Identity) -> &'static str {
    match identity.json().get("puzzle").and_then(|v| v.as_text()) {
        Some("jumbling") => "jumbling",
        _ => "full",
    }
}

/// `identity` as `c600_kernel::json::Value` for editor JSON answers.
pub(crate) fn identity_json(identity: &Identity) -> Json {
    json::parse(&provenance::canonical(identity.json())).expect("canonical identity JSON")
}

/// What fits at the position `at` of the solver's text `own` when that is in the quotes of an import (`import x "`): the
/// shipped modules, then the solver's own, each with its newest version. The prefix, the range of the whole name, and each
/// name with its kind and its heading; `None` for any other position.
pub(crate) fn complete(own: &Document, at: usize, stands: &Stands) -> Option<(String, SourceRange, Vec<Json>)> {
    let at = own.offset(own.digest(), at).ok()?;
    let source = own.text()?;
    let name = naming(source, at)?;
    let prefix = &source[name.start..at];
    let row = |name: String, kind: &str, heading: &str| {
        let row = json::object([("label", text(&*name)), ("kind", text(kind)), ("heading", text(heading))]);
        name.starts_with(prefix).then_some(row)
    };
    let shipped = catalogue().iter().filter(|(_, row)| row.ruling.is_ok()).map(|(name, _)| (*name).to_owned());
    let own_name = headed(source);
    let own_ones = newest(stands).into_iter().filter(|(module, _)| Some(module) != own_name.as_ref());
    let rows = shipped.filter_map(|name| row(name, "module", SHIPPED));
    let rows = rows.chain(own_ones.filter_map(|(module, last)| row(versioned(&module, last), "own_module", OWN)));
    Some((prefix.to_owned(), SourceRange::new(own.digest(), name.start, name.end), rows.collect()))
}

/// `answer` with the text that each import uses.
pub(crate) fn with_imports(answer: Json, used: &[Used]) -> Json {
    let row = |one: &Used| {
        let (copy, digest) =
            one.copy.clone().map_or((Json::Null, Json::Null), |(name, digest)| (text(name), text(digest)));
        json::object([
            ("alias", text(&*one.alias)),
            ("module", text(&*one.module)),
            ("copy", copy),
            ("digest", digest),
            ("pinned", Json::Bool(one.pinned)),
            ("version", one.version.map_or(Json::Null, |number| Json::Int(number.into()))),
        ])
    };
    // What the imported modules use themselves is no import of this text.
    let used = used.iter().filter(|one| one.through.is_empty());
    let mut fields = answer.as_object().cloned().unwrap_or_default();
    fields.insert("imports".to_owned(), Json::Array(used.map(row).collect()));
    Json::Object(fields)
}
