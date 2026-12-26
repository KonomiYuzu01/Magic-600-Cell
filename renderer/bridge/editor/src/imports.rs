//! The document as the language reads it: a script's imports by name have the digest of the text in use
//! ([`c600_module::fork::Script`]), and every place that is answered is one of the solver's own text.

use c600_editor::{Document, Envelope, ModuleContext, SourceRange};
use c600_kernel::json::{self, Value as Json};
use c600_module::fork::{Kept, Misplaced, Script, Stand, Stands, Used};

use crate::text;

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
        let mut read = Read { document: own.clone(), context: ModuleContext::new(), script, wrong };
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

/// What the host told of the copies in use ([`crate::m6e_set_modules`]); `None` for anything but its whole answer.
pub(crate) fn stands(told: &str) -> Option<Stands> {
    if told.is_empty() {
        return Some(Stands::new());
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
    json::parse(told.as_bytes()).ok()?.get("stands")?.as_array()?.iter().map(row).collect()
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
