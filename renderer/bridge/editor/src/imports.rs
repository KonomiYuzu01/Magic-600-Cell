//! The document as the language reads it: a script's imports by name have the digest of the text in use
//! ([`c600_module::fork::Script`]), and every place that is answered is one of the solver's own text.

use std::collections::BTreeMap;

use c600_check::StageLimits;
use c600_editor::{Document, Envelope, ModuleContext, SourceRange};
use c600_kernel::json::{self, Value as Json};
use c600_module::fork::{Kept, Misplaced, Script, Stand, Stands, Used};
use c600_module::Identity;
use c600_run::provenance;

use crate::text;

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
}

impl Read {
    pub fn of(own: &Document, stands: &Stands) -> Read {
        let (script, wrong) = (Script::read(own.bytes()), Vec::new());
        let context = ModuleContext::new().with_stage_limits(own_stage_limits());
        let mut read = Read { document: own.clone(), context, script, wrong };
        if let Some(script) = &read.script {
            let (text, used) = script.with(stands);
            read.document = Document::open(text, own.units());
            for one in used {
                match one {
                    Ok(used) => drop(read.context.add_dependency(used.text, None)),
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

    /// The position `at` of the solver's text `own` in the text that was read, both in the document's units.
    pub fn position(&self, own: &Document, at: usize) -> Result<usize, Envelope> {
        let Some(script) = &self.script else { return Ok(at) };
        let at = script.place(own.offset(own.digest(), at)?, false);
        self.document.host(&SourceRange::new(self.document.digest(), at, at)).map(|range| range.start)
    }
}

/// What the host told of the copies in use and the open puzzle's identity ([`crate::m6e_set_modules`]); `None` for
/// anything else.
pub(crate) fn stands(told: &str) -> Option<(Stands, Identity)> {
    if told.is_empty() {
        return Some((Stands::new(), Identity::full()));
    }
    let parsed = json::parse(told.as_bytes()).ok()?;
    let object = parsed.as_object()?;
    if !object.contains_key("stands") && !object.contains_key("identity") {
        return None;
    }
    let row = |row: &Json| {
        let word = |row: &Json, key: &str| Some(row.get(key)?.as_str()?.to_owned());
        let stand = match word(row, "reason") {
            Some(why) => Err(why),
            None => {
                let line =
                    row.get("line")?.as_array()?.iter().map(|own| Some((word(own, "record")?, word(own, "text")?)));
                let line = line.collect::<Option<Vec<_>>>()?;
                let kept = Kept::read(line.iter().map(|(record, text)| (record.as_bytes(), text.as_bytes()))).ok()?;
                Ok(Stand { digest: word(row, "digest")?, kept })
            }
        };
        Some((word(row, "replaces")?, stand))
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
        ])
    };
    let mut fields = answer.as_object().cloned().unwrap_or_default();
    fields.insert("imports".to_owned(), Json::Array(used.iter().map(row).collect()));
    Json::Object(fields)
}
