//! What the editor services find in a script of a document: an open `.6cs`, or a cell of a notebook.
//!
//! An import by name uses the text that the editor and a run use for it ([`c600_module::fork::Script`]): a shipped module, the
//! solver's copy in its place, or a version of their library. The host says what stands there ([`Modules`]), also why one may
//! not be used. A problem stands at its line in the solver's own text. One in the text of an imported module has none: its
//! words begin with that module's name and version and the line there, as the editor's do. Nothing runs.

use std::collections::BTreeMap;
use std::sync::Arc;

use c600_check::STAGE_RULE_VIOLATION;
use c600_editor::{diagnose, parse, Document, ModuleContext, SourceRange, StageLimits, Units, Verdict};
use c600_module::code::DEPENDENCY_MISSING;
use c600_module::fork::{Script, Stands};

/// Gives what stands for the names of imports at the moment of a compile. It waits for nothing and asks no document.
pub type Modules = Arc<dyn Fn() -> Arc<Stands> + Send + Sync>;

/// A problem of a script, with its line in the solver's text, counted from 1.
pub(super) struct Found {
    pub code: &'static str,
    pub line: Option<usize>,
    pub message: String,
}

fn line_of(text: &[u8], at: usize) -> usize {
    text.iter().take(at).filter(|byte| **byte == b'\n').count() + 1
}

/// Whether the script `contents`, read with plain line ends, passes the editor services' check, a stage under `stages`, and its
/// problems.
pub(super) fn diagnosed(contents: Vec<u8>, stages: Option<&StageLimits>, stands: &Stands) -> (bool, Vec<Found>) {
    let own = match String::from_utf8(contents) {
        Ok(text) => text.replace("\r\n", "\n").into_bytes(),
        Err(bytes) => bytes.into_bytes(),
    };
    let mut context = ModuleContext::new();
    context.stage_limits = stages.cloned();
    // What the solver calls each text that the script imports, and the imports that no text is used for.
    let (mut texts, mut wrong) = (BTreeMap::new(), Vec::new());
    let script = Script::read(&own);
    let read = script.as_ref().map_or_else(
        || own.clone(),
        |script| {
            let (read, used) = script.with(stands);
            for one in used {
                match one {
                    Ok(used) => used.all().for_each(|used| {
                        let called = used.copy.as_ref().map_or_else(|| used.called(), |(copy, _)| copy.clone());
                        let digest = context.add_dependency(&*used.text, None);
                        texts.entry(digest).or_insert_with(|| (called, used.text.clone()));
                    }),
                    Err(why) => wrong.push(why),
                }
            }
            read
        },
    );
    let document = Document::open(read, Units::Utf8);
    let found = |code, summary: &str, span: Option<&SourceRange>| {
        let Some(span) = span else { return Found { code, line: None, message: summary.to_owned() } };
        if let Some((called, text)) = texts.get(&span.digest) {
            let message = format!("{called}, line {}: {summary}", line_of(text, span.start));
            return Found { code, line: None, message };
        }
        let at = script.as_ref().map_or(span.start, |script| script.place(span.start, true));
        let line = (span.digest == document.digest()).then(|| line_of(&own, at));
        Found { code, line, message: summary.to_owned() }
    };
    let diagnosis = match diagnose(&document, document.digest(), &context) {
        Ok(diagnosis) => diagnosis,
        Err(envelope) => return (false, vec![found(envelope.code, &envelope.summary, envelope.span.as_ref())]),
    };
    // A stage imports nothing, whatever its imports name. Otherwise what is wrong with an import says more than the services,
    // which only miss its text.
    let parsed = parse(&document, &context.edition);
    let stage = parsed.file.module.as_ref().is_some_and(|module| module.stage.is_some());
    if stage && diagnosis.diagnostics.iter().any(|one| one.code == STAGE_RULE_VIOLATION) {
        wrong.clear();
    }
    let missed = !wrong.is_empty();
    let imports = wrong.into_iter().map(|why| Found {
        code: why.code,
        line: Some(line_of(&own, why.at.start)),
        message: why.words,
    });
    let others = diagnosis.diagnostics.iter().filter(|one| !missed || one.code != DEPENDENCY_MISSING);
    let problems: Vec<_> = imports.chain(others.map(|one| found(one.code, &one.summary, one.span.as_ref()))).collect();
    (problems.is_empty() && matches!(diagnosis.verdict, Verdict::Checked(_)), problems)
}
