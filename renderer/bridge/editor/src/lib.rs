//! The shell's editor library (LP4-3; chapter 04 EV1, chapter 05 KN5): the write-check-run flow of a `.6cs` macro for
//! C9's product shell, a draft. The shell's C# panel (`renderer/shell/project/Editor`) loads it from
//! `M600_EDITOR_DLL` beside the host library and shuttles JSON between the two; the libraries share no Rust object.
//!
//! - **Write:** one document, the panel's buffer, opened with the units the panel counts positions in
//!   ([`M6E_UNITS_UTF16`] for Godot's text controls). [`m6e_set_text`] replaces it and [`m6e_edit`] replaces a range.
//! - **Services:** [`m6e_diagnose`] and [`m6e_complete`] are EV1's editor services (`c600-editor`, LP4-1) on that
//!   document, under a module context of this parser's edition. They read source and run no program (EV1.9).
//! - **Check:** [`m6e_check`] checks the buffer as a single-file module with its exported commands as the entries, through
//!   the host's module set (`c600_module::Modules`, LP4-2), in the solving profile and in the author class that
//!   [`m6e_set_author`] gave the document, the solver's own at first. A check creates a candidate and grants nothing; it never activates (EV1.8,
//!   EV1.11).
//! - **Imports:** a script imports a module that may be copied by its name (`import w "words";`). [`m6e_set_modules`] says
//!   which copies are in use, and the check's answer says which text each import uses. An import by a digest stays literal.
//! - **Activate:** [`m6e_activate`] is the explicit switch (EV1.11, EV1.13): the panel passes the candidate digest and
//!   the check reference that the check answered and the active digest it expects. The panel offers it as a palette
//!   entry with no default key (LP4 plan, integrator default).
//! - **Run:** not here. The answer of an activation holds the active version, which the panel gives to the host
//!   (`m6h_set_program`). The host checks it again for the class that it keeps for the document itself, runs it in the
//!   runtime's process when the solver invokes its row, and previews what it proposes with its source
//!   (`c600_shell_host::programs`).
//!
//! Calls: a handle is used by one thread at a time (the shell's main thread). Every function checks its pointers,
//! catches a panic and answers a status code. A panic poisons the handle: it then answers only [`M6E_E_POISONED`]
//! until it is destroyed. This library loads no library, opens no window and calls no Windows function; nothing here
//! is Windows, input or timing evidence.

use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;

use c600_check::{Grant, Policy};
use c600_digest::{hex, sha256};
use c600_editor::{complete, diagnose, parse, Document, Envelope, OutlineKind, SourceRange, Stage, Units, Verdict};
use c600_kernel::json::{self, Value as Json};
use c600_module::code::{DEPENDENCY_MISSING, MODULE_NOT_CHECKED};
use c600_module::fork::{Materialized, Misplaced, Stands};
use c600_module::{
    resolve, verify, Candidate, CheckReference, Entry, Files, HostPolicy, Identity, Manifest, ModuleSets, Modules, Refusal,
};
use c600_run::provenance::{Author, Profile};
use c600_tools::tool::{checker, contract};

pub mod customisation;
pub mod examples;
mod imports;
pub mod notebook;

use imports::Read;

/// The version of this C interface. The shell refuses a library that answers another. Version 2 runs no program: the
/// host does (`m6h_set_program`), on the active version that [`m6e_activate`] answers. Version 3 checks every exported
/// command at once, so [`m6e_check`] names no entry, and [`m6e_set_author`] takes a fork's lineage. Version 4 adds
/// [`m6e_set_modules`]. Version 5 adds [`m6e_examples`].
pub const M6E_ABI_VERSION: u32 = 6;

pub const M6E_OK: i32 = 0;
/// A null or malformed argument, or a buffer too small for a text.
pub const M6E_E_INVALID_ARGUMENT: i32 = 1;
/// A service, the module set or a binding refused the request; [`m6e_last_error`] gives `{"code", "detail"}`, the
/// refusal's stable code and its account. Of a check, `entries` beside them has every entry that was refused by itself.
pub const M6E_E_REFUSED: i32 = 2;
/// The library did not start. The shell tells it apart from a refused text.
pub const M6E_E_RUNTIME: i32 = 3;
/// A call panicked earlier; the handle answers only this until it is destroyed.
pub const M6E_E_POISONED: i32 = 6;

/// The units a host counts positions in (EV1.10): [`m6e_create`]'s `units`.
pub const M6E_UNITS_UTF8: u32 = 0;
pub const M6E_UNITS_UTF16: u32 = 1;
pub const M6E_UNITS_SCALAR: u32 = 2;

/// The path of the buffer's file in the module it is checked as.
pub const SOURCE_FILE: &str = "src/root.6cs";

type Failure = (i32, String);

fn invalid(text: impl Into<String>) -> Failure {
    (M6E_E_INVALID_ARGUMENT, text.into())
}

/// A refusal as [`m6e_last_error`] gives it.
fn refused(code: &str, detail: impl Into<String>) -> Failure {
    let detail = Json::String(detail.into());
    (M6E_E_REFUSED, json::object([("code", Json::String(code.to_owned())), ("detail", detail)]).canonical())
}

fn refusal(refusal: Refusal) -> Failure {
    refused(refusal.code, refusal.detail)
}

fn envelope(envelope: Envelope) -> Failure {
    refused(envelope.code, envelope.summary)
}

fn text(value: impl Into<String>) -> Json {
    Json::String(value.into())
}

fn digest(digest: &[u8; 32]) -> Json {
    text(hex(digest))
}

/// The author classes a document's program may have (BND.18): the solver's own, a built-in tool the solver forked, one
/// from another person, and one whose author is not known. The host's policy decides what each may do (OV-5).
const AUTHORS: [Author; 4] = [Author::Own, Author::ForkedBuiltIn, Author::Imported, Author::Unknown];

/// A handle: the panel's document and the solver's modules as the editor checked them.
pub struct ShellEditor {
    document: Document,
    /// The copies in the place of shipped modules, as the host told them last.
    stands: Stands,
    /// The open puzzle's model identity, as the host told it last.
    identity: Identity,
    /// The document with the texts of its imports.
    read: Read,
    /// What was checked and is active, for each puzzle by itself.
    modules: ModuleSets,
    /// The policy of the module sets, with the lineage of every fork checked here.
    policy: HostPolicy,
    /// The author class of the document's program.
    author: Author,
    /// A forked document's lineage: its parent first and the shipped module it started from last (BND.19).
    lineage: Vec<String>,
    /// The newest checked candidate of each module, as the host takes it once it is active.
    programs: BTreeMap<String, Json>,
    answer: String,
    error: String,
    poisoned: bool,
}

impl ShellEditor {
    /// A handle with an empty document in `units`.
    pub fn new(units: Units) -> ShellEditor {
        let policy = HostPolicy::v1();
        let identity = Identity::full();
        let (document, stands) = (Document::open(Vec::new(), units), Stands::new());
        ShellEditor {
            read: Read::of(&document, &stands),
            document,
            stands,
            modules: ModuleSets::new(contract(), checker(), Some(policy.clone())),
            identity,
            policy,
            author: Author::Own,
            lineage: Vec::new(),
            programs: BTreeMap::new(),
            answer: String::new(),
            error: String::new(),
            poisoned: false,
        }
    }

    fn set_text(&mut self, bytes: Vec<u8>) {
        self.document = Document::open(bytes, self.document.units());
        self.read = Read::of(&self.document, &self.stands);
        self.answer = json::object([("digest", text(self.document.digest()))]).canonical();
    }

    /// Replaces `[start, end)` in the declared units with `insert`.
    fn edit(&mut self, start: usize, end: usize, insert: &str) -> Result<(), Failure> {
        let range = self.document.range(self.document.digest(), start, end).map_err(envelope)?;
        let mut bytes = self.document.bytes().to_vec();
        bytes.splice(range.start..range.end, insert.bytes());
        self.set_text(bytes);
        Ok(())
    }

    /// A source range as `{"start", "end", "line", "column"}`: the endpoints in the declared units, the start's line
    /// and column (1-based, the column in scalars).
    fn place(&self, range: &SourceRange) -> Json {
        let range = self.read.place(&self.document, range);
        let Ok(host) = self.document.host(&range) else { return Json::Null };
        let head = self.document.text().and_then(|t| t.get(..range.start)).unwrap_or("");
        let line = head.matches('\n').count() + 1;
        let column = head.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
        let int = |n: usize| Json::Int(i64::try_from(n).unwrap_or(i64::MAX));
        json::object([("start", int(host.start)), ("end", int(host.end)), ("line", int(line)), ("column", int(column))])
    }

    fn diagnose(&mut self) -> Result<(), Failure> {
        let (digest, read) = (self.document.digest().to_owned(), &self.read);
        let diagnosis = diagnose(&read.document, read.document.digest(), &read.context).map_err(envelope)?;
        let parsed = parse(&read.document, &read.context.edition);
        let exports: Vec<Json> = parsed
            .outline
            .iter()
            .filter(|item| {
                item.exported && matches!(item.kind, OutlineKind::Fn | OutlineKind::Command | OutlineKind::View)
            })
            .filter_map(|item| item.name.clone())
            .map(Json::String)
            .collect();
        let commands: Vec<Json> = parsed
            .outline
            .iter()
            .filter(|item| item.exported && matches!(item.kind, OutlineKind::Command | OutlineKind::View))
            .filter_map(|item| {
                Some(json::object([("name", text(item.name.clone()?)), ("at", self.place(&item.range))]))
            })
            .collect();
        let told = |code: &str, summary: &str, span: Option<&SourceRange>| {
            let at = span.map_or(Json::Null, |span| self.place(span));
            json::object([("code", text(code)), ("summary", text(read.told(summary, span))), ("at", at)])
        };
        // A stage is display only and never a program (RPI.68, RPI.73): the window promises it no candidate.
        let draws = parsed.file.module.as_ref().and_then(|m| m.stage.as_ref()).map(|s| match s.kind.text.as_str() {
            "vertex" => "map",
            _ => "colour",
        });
        // What is wrong with an import says more than the services, which only miss its text, unless a stage already
        // refused imports for the own view.
        let stage_refused =
            draws.is_some() && diagnosis.diagnostics.iter().any(|d| d.code == c600_check::STAGE_RULE_VIOLATION);
        let at = |why: &Misplaced| SourceRange::new(&*digest, why.at.start, why.at.end);
        let wrong = read.wrong.iter().filter(|_| !stage_refused).map(|why| told(why.code, &why.words, Some(&at(why))));
        let found = diagnosis
            .diagnostics
            .iter()
            .filter(|d| stage_refused || read.wrong.is_empty() || d.code != DEPENDENCY_MISSING);
        let diagnostics = wrong.chain(found.map(|d| told(d.code, &d.summary, d.span.as_ref()))).collect();
        let (verdict, stage, module) = match &diagnosis.verdict {
            Verdict::Checked(candidate) => ("checked", Json::Null, text(candidate.module.clone())),
            Verdict::Refused => ("refused", Json::Null, Json::Null),
            Verdict::NotChecked(stage) => {
                let name = match stage {
                    Stage::Encoding => "encoding",
                    Stage::Syntax => "syntax",
                    Stage::Dependencies => "dependencies",
                    Stage::Lowering => "lowering",
                };
                ("not_checked", text(name), Json::Null)
            }
        };
        let mut answer = json::object([
            ("digest", text(digest)),
            ("verdict", text(verdict)),
            ("stage", stage),
            ("module", module),
            ("exports", Json::Array(exports)),
            ("commands", Json::Array(commands)),
            ("diagnostics", Json::Array(diagnostics)),
        ]);
        if let (Json::Object(fields), Some(draws)) = (&mut answer, draws) {
            fields.insert("draws".to_owned(), text(draws));
        }
        self.answer = answer.canonical();
        Ok(())
    }

    fn complete(&mut self, position: usize) -> Result<(), Failure> {
        if let Some((prefix, replace, names)) = imports::complete(&self.document, position, &self.stands) {
            let answer =
                [("prefix", text(prefix)), ("replace", self.place(&replace)), ("candidates", Json::Array(names))];
            self.answer = json::object(answer).canonical();
            return Ok(());
        }
        let read = &self.read;
        let position = read.position(&self.document, position).map_err(envelope)?;
        let answer = complete(&read.document, read.document.digest(), position, &read.context).map_err(envelope)?;
        let candidates: Vec<Json> = answer
            .candidates
            .iter()
            .map(|c| {
                let kind = format!("{:?}", c.kind).to_lowercase();
                json::object([("label", text(c.label.clone())), ("kind", text(kind))])
            })
            .collect();
        self.answer = json::object([
            ("prefix", text(answer.prefix.clone())),
            ("replace", self.place(&answer.replace)),
            ("candidates", Json::Array(candidates)),
        ])
        .canonical();
        Ok(())
    }

    /// The entries of a check, in the document's order: the exported commands and views, or the exported functions of a
    /// document that has none (the host's rule, `m6h_set_program`).
    fn entries(&self) -> Vec<String> {
        let parsed = parse(&self.read.document, &self.read.context.edition);
        let runnable: Vec<String> = parsed
            .outline
            .iter()
            .filter(|item| item.exported && matches!(item.kind, OutlineKind::Command | OutlineKind::View))
            .filter_map(|item| item.name.clone())
            .collect();
        if runnable.is_empty() {
            parsed
                .outline
                .iter()
                .filter(|item| item.exported && item.kind == OutlineKind::Fn)
                .filter_map(|item| item.name.clone())
                .collect()
        } else {
            runnable
        }
    }

    /// The module that the buffer's header names, once its diagnosis is `checked`.
    fn diagnosed(&self) -> Result<String, Failure> {
        let read = &self.read;
        let diagnosis = diagnose(&read.document, read.document.digest(), &read.context).map_err(envelope)?;
        match diagnosis.verdict {
            Verdict::Checked(candidate) => Ok(candidate.module),
            _ => {
                let wrong = read.wrong.first().map(|why| (why.code, why.words.clone()));
                let first = || diagnosis.diagnostics.first().map(|d| (d.code, read.told(&d.summary, d.span.as_ref())));
                let (code, summary) = wrong.or_else(first).unwrap_or((MODULE_NOT_CHECKED, String::new()));
                Err(refused(code, format!("the draft does not check yet: {summary}")))
            }
        }
    }

    /// The buffer as the single file of the module `module`, which imports nothing.
    fn alone(&self, module: &str) -> Result<Materialized, Failure> {
        let bytes = self.document.bytes().to_vec();
        let manifest = Manifest {
            module: module.to_owned(),
            edition: self.read.context.edition.clone(),
            source: sha256(&bytes),
            dependencies: Vec::new(),
            capabilities: Vec::new(),
            boundary: None,
            principle: None,
            supports: vec![self.identity.clone()],
        }
        .bytes();
        let files = Files::new().with(SOURCE_FILE, &bytes);
        let lock = resolve(&manifest, &files).map_err(refusal)?.bytes();
        Ok(Materialized { files, manifest, lock, effective: Vec::new() })
    }

    /// The refusal of a check with every entry that is refused by itself, since the module set stops at the `first`. Each
    /// is checked in a set of its own, which is dropped, so nothing becomes a candidate here.
    fn refused_entries(
        &self,
        first: Refusal,
        entries: &[Entry],
        check: &dyn Fn(&Modules, &[Entry]) -> Result<Candidate, Refusal>,
    ) -> Failure {
        let found = entries.iter().filter_map(|entry| {
            let alone = Modules::new(self.identity.clone(), contract(), checker(), Grant::none());
            let why = check(&alone.with_policy(Some(self.policy.clone())), std::slice::from_ref(entry)).err()?;
            // What does not name the entry is of the whole script, or of a function that several entries call.
            let own = why.detail.strip_prefix(&format!("{}.{} at ", entry.module, entry.function));
            let detail = own.and_then(|rest| rest.split_once(": ")).map_or(&*why.detail, |(_, detail)| detail);
            let told = [("entry", text(&*entry.function)), ("code", text(why.code)), ("detail", text(detail))];
            Some(json::object(told))
        });
        let told =
            [("code", text(first.code)), ("detail", text(first.detail)), ("entries", Json::Array(found.collect()))];
        (M6E_E_REFUSED, json::object(told).canonical())
    }

    /// Checks the buffer as the module its header names, with the texts that it imports and its [`Self::entries`].
    fn check(&mut self) -> Result<(), Failure> {
        let module = self.diagnosed()?;
        let script = self.read.script.as_ref();
        let script = script.map(|script| script.assemble(self.author, &self.stands, contract(), checker()));
        let mut script = script.transpose().map_err(|why| refused(why.code, why.words))?;
        if let Some(script) = script.as_mut().filter(|_| self.identity != Identity::full()) {
            let mut manifest = Manifest::read(&script.package.manifest).map_err(refusal)?;
            manifest.supports = vec![self.identity.clone()];
            script.package.manifest = manifest.bytes();
            script.package.lock = resolve(&script.package.manifest, &script.package.files).map_err(refusal)?.bytes();
        }
        let alone = if script.is_none() { Some(self.alone(&module)?) } else { None };
        let package = script.as_ref().map(|script| &script.package).or(alone.as_ref());
        let Materialized { files, manifest, lock, .. } = package.expect("a script or a single file");
        let names = self.entries();
        if names.is_empty() {
            return Err(refused(MODULE_NOT_CHECKED, "the draft exports no command and no function"));
        }
        if self.author == Author::ForkedBuiltIn {
            let lineage: Vec<&str> = self.lineage.iter().map(String::as_str).collect();
            self.policy = self.policy.clone().with_lineage(&module, &lineage);
            self.modules.set_policy(Some(self.policy.clone()));
        }
        let entry = |function: &String| Entry {
            module: module.clone(),
            function: function.clone(),
            author: self.author,
            profile: Profile::Solving,
            grant: Grant::none(),
            policy: Policy::interim(),
        };
        let entries: Vec<Entry> = names.iter().map(entry).collect();
        let check = |modules: &Modules, entries: &[Entry]| match &script {
            Some(script) => modules.check_script(script, entries),
            None => modules.check(manifest, lock, files, entries),
        };
        let candidate = check(self.modules.of(&self.identity), &entries)
            .map_err(|first| self.refused_entries(first, &entries, &check))?;
        let active = self.modules.of(&self.identity).active(&module).map_or(Json::Null, |d| digest(&d));
        let utf8 = |bytes: &[u8]| text(String::from_utf8_lossy(bytes));
        // Which of them only read, for who runs one again by itself. What cannot be said is left out.
        let verified = verify(manifest, lock, files, &self.identity).ok();
        let report = verified.as_ref().and_then(|verified| c600_check::check(&verified.program).ok());
        let reads = verified.iter().zip(&report).flat_map(|(verified, report)| {
            let names = names.iter().filter(|name| c600_check::only_reads(&verified.program, report, &module, name));
            names.map(text)
        });
        let reads = Json::Array(reads.collect());
        let puzzle = imports::puzzle_name(&self.identity);
        let identity = imports::identity_json(&self.identity);
        let program = json::object([
            ("module", text(module.clone())),
            ("entries", Json::Array(names.iter().map(text).collect())),
            ("author", text(self.author.name())),
            ("profile", text(Profile::Solving.name())),
            ("puzzle", text(puzzle)),
            ("identity", identity.clone()),
            ("closure", digest(&candidate.digest)),
            ("source", text(self.document.digest())),
            ("file", text(SOURCE_FILE)),
            ("manifest", utf8(manifest)),
            ("lock", utf8(lock)),
            ("text", utf8(self.document.bytes())),
        ]);
        self.programs.insert(module.clone(), program);
        let answer = json::object([
            ("module", text(module)),
            ("entries", Json::Array(names.iter().map(text).collect())),
            ("reads", reads),
            ("candidate", digest(&candidate.digest)),
            ("reference", digest(&candidate.reference.0)),
            ("source", text(self.document.digest())),
            ("active", active),
            ("puzzle", text(puzzle)),
            ("identity", identity),
        ]);
        let answer = script.iter().fold(answer, |answer, script| imports::with_imports(answer, &script.used));
        self.answer = answer.canonical();
        Ok(())
    }

    fn activate(
        &mut self,
        module: &str,
        expected: Option<[u8; 32]>,
        candidate: [u8; 32],
        reference: [u8; 32],
    ) -> Result<(), Failure> {
        let modules = self.modules.of(&self.identity);
        let activation =
            modules.activate_module(module, expected, candidate, CheckReference(reference)).map_err(refusal)?;
        let new = digest(&activation.new);
        let program = self.programs.get(module).filter(|program| program.get("closure") == Some(&new)).cloned();
        self.answer = json::object([
            ("module", text(activation.module)),
            ("previous", activation.previous.map_or(Json::Null, |d| digest(&d))),
            ("new", new),
            ("program", program.unwrap_or(Json::Null)),
        ])
        .canonical();
        Ok(())
    }
}

fn digest32(pointer: *const u8) -> Option<[u8; 32]> {
    // SAFETY: the caller's contract: null or 32 readable bytes.
    (!pointer.is_null()).then(|| unsafe { pointer.cast::<[u8; 32]>().read_unaligned() })
}

/// Runs `body` on a live handle and turns its outcome into a status code.
///
/// # Safety
///
/// `handle` is null or a live handle from [`m6e_create`] that no other thread is using.
unsafe fn with_editor(handle: *mut ShellEditor, body: impl FnOnce(&mut ShellEditor) -> Result<(), Failure>) -> i32 {
    // SAFETY: the caller's contract.
    let Some(editor) = (unsafe { handle.as_mut() }) else {
        return M6E_E_INVALID_ARGUMENT;
    };
    if editor.poisoned {
        return M6E_E_POISONED;
    }
    match catch_unwind(AssertUnwindSafe(|| body(&mut *editor))) {
        Ok(Ok(())) => M6E_OK,
        Ok(Err((code, text))) => {
            editor.error = text;
            code
        }
        Err(_) => {
            editor.poisoned = true;
            editor.error = "a call panicked; the handle only answers M6E_E_POISONED now".to_owned();
            M6E_E_POISONED
        }
    }
}

/// `len` bytes at `text` as UTF-8; null with length 0 is the empty text.
///
/// # Safety
///
/// `text` is null or points to `len` readable bytes that stay valid while the answer is used.
unsafe fn utf8<'a>(text: *const u8, len: usize, what: &str) -> Result<&'a str, Failure> {
    if text.is_null() {
        return if len == 0 { Ok("") } else { Err(invalid(format!("a null {what}"))) };
    }
    // SAFETY: the contract.
    let bytes = unsafe { std::slice::from_raw_parts(text, len) };
    std::str::from_utf8(bytes).map_err(|_| invalid(format!("the {what} is not UTF-8")))
}

/// Writes `text` with a NUL to `buffer` and its size with the NUL to `*out_size`; a smaller buffer answers
/// [`M6E_E_INVALID_ARGUMENT`] and writes nothing, as the host library's texts do.
///
/// # Safety
///
/// `buffer` points to `capacity` writable bytes (or is null); `out_size` is writable.
unsafe fn copy_text(text: &str, buffer: *mut u8, capacity: u32, out_size: *mut u32) -> i32 {
    let needed = text.len() + 1;
    // SAFETY: the contract.
    unsafe {
        *out_size = u32::try_from(needed).unwrap_or(u32::MAX);
        if buffer.is_null() || (capacity as usize) < needed {
            return M6E_E_INVALID_ARGUMENT;
        }
        ptr::copy_nonoverlapping(text.as_ptr(), buffer, text.len());
        *buffer.add(text.len()) = 0;
    }
    M6E_OK
}

/// The version of this C interface, [`M6E_ABI_VERSION`].
#[no_mangle]
pub extern "C" fn m6e_abi_version() -> u32 {
    M6E_ABI_VERSION
}

/// Creates a handle whose document counts positions in `units` ([`M6E_UNITS_UTF8`], [`M6E_UNITS_UTF16`] or
/// [`M6E_UNITS_SCALAR`]), with an empty buffer and an empty module set. `*out` gets the handle, or null on a failure.
///
/// # Safety
///
/// `out` points to a writable handle.
#[no_mangle]
pub unsafe extern "C" fn m6e_create(units: u32, out: *mut *mut ShellEditor) -> i32 {
    if out.is_null() {
        return M6E_E_INVALID_ARGUMENT;
    }
    // SAFETY: the contract.
    unsafe { out.write(ptr::null_mut()) };
    let units = match units {
        M6E_UNITS_UTF8 => Units::Utf8,
        M6E_UNITS_UTF16 => Units::Utf16,
        M6E_UNITS_SCALAR => Units::Scalar,
        _ => return M6E_E_INVALID_ARGUMENT,
    };
    match catch_unwind(|| ShellEditor::new(units)) {
        // SAFETY: the contract.
        Ok(editor) => unsafe {
            out.write(Box::into_raw(Box::new(editor)));
            M6E_OK
        },
        Err(_) => M6E_E_RUNTIME,
    }
}

/// Replaces the buffer with `text` (`text_len` bytes; bytes that are not UTF-8/LF source open too, and the services
/// report ERR.10's encoding diagnostic). [`m6e_answer`] gives `{"digest"}`, the buffer's SHA-256.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `text` is null with length 0 or points to its bytes.
#[no_mangle]
pub unsafe extern "C" fn m6e_set_text(handle: *mut ShellEditor, text: *const u8, text_len: usize) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_editor(handle, |editor| {
            let bytes = match (text.is_null(), text_len) {
                (true, 0) => Vec::new(),
                (true, _) => return Err(invalid("a null text")),
                _ => std::slice::from_raw_parts(text, text_len).to_vec(),
            };
            editor.set_text(bytes);
            Ok(())
        })
    }
}

/// Replaces the range `[start, end)` of the buffer, in the declared units, with `text` (UTF-8, `text_len` bytes). A
/// position off the buffer or inside a scalar, a reversed range, or a buffer that is not pinned source answers
/// [`M6E_E_REFUSED`] with `EV1:input.source_range_invalid` and changes nothing. [`m6e_answer`] gives `{"digest"}`.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `text` is null with length 0 or points to its bytes.
#[no_mangle]
pub unsafe extern "C" fn m6e_edit(
    handle: *mut ShellEditor,
    start: u64,
    end: u64,
    text: *const u8,
    text_len: usize,
) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_editor(handle, |editor| {
            let insert = utf8(text, text_len, "text")?;
            let start = usize::try_from(start).map_err(|_| invalid("the start is out of range"))?;
            let end = usize::try_from(end).map_err(|_| invalid("the end is out of range"))?;
            editor.edit(start, end, insert)
        })
    }
}

/// Diagnoses the buffer (EV1.4, `c600_editor::diagnose`). [`m6e_answer`] gives `{"digest", "verdict", "stage",
/// "module", "exports", "commands", "diagnostics"}`: the verdict `checked`, `refused` or `not_checked` (with the
/// stage that stopped it: `encoding`, `syntax`, `dependencies` or `lowering`), the module a checked draft declares, the
/// exported functions and commands, each exported command with the range of its item (`{"name", "at"}`), and each
/// diagnostic as `{"code", "summary", "at"}`, `at` its range in the declared units with the start's line and column
/// (`{"start", "end", "line", "column"}`) or null. What is wrong in the text of an imported module has no place here, and
/// its summary begins with that module, its version and the line, as in `cycles@3, line 12: `. A checked verdict is a
/// candidate for the check, never a grant. The answer for a stage of the renderer has "draws" too, `map` or `colour`: it is
/// no program, and its check says so (RPI.68).
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6e_diagnose(handle: *mut ShellEditor) -> i32 {
    // SAFETY: the contract.
    unsafe { with_editor(handle, ShellEditor::diagnose) }
}

/// Completes at `position`, in the declared units (EV1.3, `c600_editor::complete`). [`m6e_answer`] gives `{"prefix",
/// "replace", "candidates"}`: the identifier's part before the position, the range a candidate replaces, and each
/// candidate as `{"label", "kind"}`. In the quotes of an import the identifier is the module's whole name, and the candidates
/// are the shipped modules (`module`), then the solver's own with their newest versions (`own_module`), each with the
/// `heading` that it stands under. A position the document refuses answers [`M6E_E_REFUSED`].
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6e_complete(handle: *mut ShellEditor, position: u64) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_editor(handle, |editor| {
            let position = usize::try_from(position).map_err(|_| invalid("the position is out of range"))?;
            editor.complete(position)
        })
    }
}

/// Says who wrote the document (BND.18): `author` (UTF-8, `author_len` bytes) is `own`, `forked_built_in`, `imported` or
/// `unknown`. A new handle's document is the solver's own. `lineage` (UTF-8, `lineage_len` bytes; empty for any other
/// class) is a fork's, a JSON array of module names, the parent first and the shipped module it started from last; a fork
/// without one counts as unknown (OV-5). The class holds for every later check until the next call, and
/// a document that came from another person must have it set before its check. Another name answers
/// [`M6E_E_INVALID_ARGUMENT`] and changes nothing.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `author` points to its readable bytes; `lineage` is null with
/// length 0 or points to its readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6e_set_author(
    handle: *mut ShellEditor,
    author: *const u8,
    author_len: usize,
    lineage: *const u8,
    lineage_len: usize,
) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_editor(handle, |editor| {
            let name = utf8(author, author_len, "author class")?;
            let author = AUTHORS.into_iter().find(|author| author.name() == name);
            let author = author.ok_or_else(|| invalid(format!("`{name}` is no author class")))?;
            let lineage = utf8(lineage, lineage_len, "lineage")?;
            let names = |value: Json| -> Option<Vec<String>> {
                value.as_array()?.iter().map(|name| Some(name.as_str()?.to_owned())).collect()
            };
            let lineage = if lineage.is_empty() {
                Vec::new()
            } else {
                let malformed = || invalid("the lineage is no JSON array of names");
                json::parse(lineage.as_bytes()).ok().and_then(names).ok_or_else(malformed)?
            };
            (editor.author, editor.lineage) = (author, lineage);
            Ok(())
        })
    }
}

/// Tells the library which texts the solver's imports by name use: `stands` (UTF-8 JSON, `stands_len` bytes) is the host's
/// answer to `{"do": "stands"}` (`m6h_overlay_copies`), best with the text of the document, or empty when nothing stands in for
/// a shipped module and no own module is known. The panel
/// gives it before each diagnosis and check. Each copy is read with its whole record; anything else answers
/// [`M6E_E_INVALID_ARGUMENT`] and changes nothing. An import by a digest never asks it.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `stands` is null with length 0 or points to its readable
/// bytes.
#[no_mangle]
pub unsafe extern "C" fn m6e_set_modules(handle: *mut ShellEditor, stands: *const u8, stands_len: usize) -> i32 {
    // SAFETY: the contract.
    unsafe {
        with_editor(handle, |editor| {
            let (stands, identity) = imports::stands(utf8(stands, stands_len, "list of modules")?, &editor.stands)
                .ok_or_else(|| invalid("this is not the host's list of the modules in use"))?;
            if editor.identity != identity {
                editor.identity = identity;
                editor.programs.clear();
            }
            editor.stands = stands;
            editor.read = Read::of(&editor.document, &editor.stands);
            Ok(())
        })
    }
}

/// Checks the buffer as the single-file module its header names, with every exported command as an entry (every exported
/// function when it has no command), in the document's author class ([`m6e_set_author`]) and the solving profile (EV1.2,
/// EV1.11). A draft whose diagnosis is not `checked` or that exports neither, and a check the module set refuses, answer
/// [`M6E_E_REFUSED`] with the first code. A successful check
/// creates the module's candidate and activates nothing. [`m6e_answer`] gives `{"module", "entries", "reads", "candidate",
/// "reference", "source", "active"}`, `reads` the entries that change nothing, prepare nothing and return no word, and the rest in hex: the candidate's closure digest and check reference, which
/// [`m6e_activate`] takes, the digest of the buffer's text, and the active version's digest or null. For a text with an
/// import it has `imports` too, in the text's order: `{"alias", "module", "copy", "digest", "pinned", "version"}`, with the
/// shipped module, the name and the digest of the solver's copy that is used in its place (both null for the shipped text),
/// whether the import alone says which text this is, by a digest or by a version, and the version of a module of the solver's
/// library, which is null for a shipped one.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using.
#[no_mangle]
pub unsafe extern "C" fn m6e_check(handle: *mut ShellEditor) -> i32 {
    // SAFETY: the contract.
    unsafe { with_editor(handle, ShellEditor::check) }
}

/// Activates the checked candidate `candidate` (32 bytes) of the module `module` (UTF-8, `module_len` bytes) with the
/// check reference `reference` (32 bytes), when the module's active version is `expected` (32 bytes, or null for
/// none): the explicit switch (EV1.11, EV1.13), which no check, edit or run performs. A refusal
/// (`EV1:input.module_not_checked`, `EV1:stale.activation_base`, `LG3:capability.not_granted`) answers
/// [`M6E_E_REFUSED`] and leaves the active version. [`m6e_answer`] gives `{"module", "previous", "new", "program"}`, the
/// digests in hex. `program` is the active version for the host (`m6h_set_program`), which checks and runs it: `{"module",
/// "entries", "author", "closure", "source", "file", "manifest", "lock", "text"}`, or null when the module was checked again
/// since.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `module` points to its readable bytes; `candidate` and
/// `reference` point to 32 readable bytes; `expected` is null or points to 32 readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m6e_activate(
    handle: *mut ShellEditor,
    module: *const u8,
    module_len: usize,
    expected: *const u8,
    candidate: *const u8,
    reference: *const u8,
) -> i32 {
    if candidate.is_null() || reference.is_null() {
        return M6E_E_INVALID_ARGUMENT;
    }
    // SAFETY: the contract.
    unsafe {
        with_editor(handle, |editor| {
            let module = utf8(module, module_len, "module name")?;
            let (candidate, reference) = (digest32(candidate), digest32(reference));
            let (Some(candidate), Some(reference)) = (candidate, reference) else {
                return Err(invalid("a null digest"));
            };
            editor.activate(module, digest32(expected), candidate, reference)
        })
    }
}

/// The JSON answer of the last successful call that gives one, NUL-terminated; `*out_size` gets its size with the
/// NUL, and a smaller buffer answers [`M6E_E_INVALID_ARGUMENT`] and writes nothing.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `buffer` points to `capacity` writable bytes (or is
/// null); `out_size` is writable.
#[no_mangle]
pub unsafe extern "C" fn m6e_answer(
    handle: *mut ShellEditor,
    buffer: *mut u8,
    capacity: u32,
    out_size: *mut u32,
) -> i32 {
    if out_size.is_null() {
        return M6E_E_INVALID_ARGUMENT;
    }
    // SAFETY: the contract.
    match unsafe { handle.as_ref() } {
        // SAFETY: the contract.
        Some(editor) => unsafe { copy_text(&editor.answer, buffer, capacity, out_size) },
        None => M6E_E_INVALID_ARGUMENT,
    }
}

/// The reason for the handle's last failed call, NUL-terminated and sized as [`m6e_answer`] sizes its text: after
/// [`M6E_E_REFUSED`] the JSON `{"code", "detail"}`, otherwise plain text. A check that refused entries adds
/// `"entries": [{"entry", "code", "detail"}]`, where a detail does not name its entry again.
///
/// # Safety
///
/// `handle` is a live handle that no other thread is using; `buffer` points to `capacity` writable bytes (or is
/// null); `out_size` is writable.
#[no_mangle]
pub unsafe extern "C" fn m6e_last_error(
    handle: *mut ShellEditor,
    buffer: *mut u8,
    capacity: u32,
    out_size: *mut u32,
) -> i32 {
    if out_size.is_null() {
        return M6E_E_INVALID_ARGUMENT;
    }
    // SAFETY: the contract.
    match unsafe { handle.as_ref() } {
        // SAFETY: the contract.
        Some(editor) => unsafe { copy_text(&editor.error, buffer, capacity, out_size) },
        None => M6E_E_INVALID_ARGUMENT,
    }
}

/// The example scripts ([`examples::EXAMPLES`]) as a JSON array of `{"name", "puzzle", "text"}`, NUL-terminated and sized
/// as [`m6e_answer`] sizes its text. It takes no handle, so any thread may ask at any time.
///
/// # Safety
///
/// `buffer` points to `capacity` writable bytes (or is null); `out_size` is writable.
#[no_mangle]
pub unsafe extern "C" fn m6e_examples(buffer: *mut u8, capacity: u32, out_size: *mut u32) -> i32 {
    if out_size.is_null() {
        return M6E_E_INVALID_ARGUMENT;
    }
    match catch_unwind(examples::answer) {
        // SAFETY: the contract.
        Ok(answer) => unsafe { copy_text(&answer, buffer, capacity, out_size) },
        Err(_) => M6E_E_RUNTIME,
    }
}

/// Frees the handle.
///
/// # Safety
///
/// `handle` is null or a live handle that no other thread is using; it is not used again.
#[no_mangle]
pub unsafe extern "C" fn m6e_destroy(handle: *mut ShellEditor) {
    if !handle.is_null() {
        // SAFETY: the contract; a panic in a destructor is not carried across the C boundary.
        let _ = catch_unwind(AssertUnwindSafe(|| drop(unsafe { Box::from_raw(handle) })));
    }
}
