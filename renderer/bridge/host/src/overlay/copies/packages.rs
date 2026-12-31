//! Packages of other authors (ADR-D01.32): what the sheet shows of one, what the solver's consent lets run, and its end.
//!
//! - **A package** is one JSON object with the text of a module, the text's digest, and what its author says of it
//!   ([`Manifest`]). [`package`] shows it with what each export really asks for by the language's check ([`asks`]), and changes
//!   nothing. What asks for more than the package says is refused, and so is whatever no word of a package covers: a file, the
//!   clock, chance, a change of the solver's records, a call that the check cannot follow, and a module of a library.
//! - **The consent** is for the digest of the text ([`c600_overlay::Archive::agree`]) and names the words of the sheet. [`agree`]
//!   saves the text as a version of the class `imported` first. Every text of that class in the library needs one, also when the
//!   solver saved it from a script: a save is no consent.
//! - **[`Permits`]** is what the program knows of the consents. A version without one that holds is not there for any import
//!   ([`Permits::withhold`]), so nothing that is built on it is used either. A program is activated only when each of its texts
//!   that has a consent asks for no more than that ([`leans`]); a run looks at the permits when it begins and in every frame, and at
//!   the file of the consent once more on its own thread ([`Permits::reread`]).
//! - **Taking it back** ([`withdraw`]) stops the text in memory with the call itself ([`Permits::recall`]); the disk follows beside
//!   the frame. Where the disk refuses, the text stays stopped until the program ends, and the refusal says so.
//! - Where nobody can say what the solver agreed to, as in safe mode, no text of another author runs at all.

use c600_check::{Report, Row, Summary};
use c600_ir::{Capability, Effect, Expr, FnKind, Function, Program};
use c600_module::fork::Used;
use c600_overlay::{Consent, Consents};

use super::*;
use crate::own_views::is_drawing;
use crate::programs::{entries, may_hold_word};

/// The words of a package. A drawing in the canvas is the least of the three that publish: each of them covers it.
const WORDS: [&str; 5] = ["canvas", "panel", "preview", "read", "view"];
const FORMAT: &str = "magic600-script-package";
/// The longest file of a package. A character of its text may take six in it.
const MAX_PACKAGE: usize = 2 << 20;
const MAX_ID: usize = 64;
const MAX_LINE: usize = 200;

const NOT_AGREED: &str =
    "another author wrote it, and you have not agreed to it; agree to it in the list of your modules";
const TAKEN_BACK: &str =
    "another author wrote it, and you took your consent back; agree to it again in the list of your modules";

/// What the program knows of the solver's consents.
#[derive(Clone, Debug, Default)]
pub(crate) struct Permits {
    /// Where the consents are, for a last look at one.
    archive: Option<Archive>,
    /// Why nobody knows them now.
    closed: Option<String>,
    consents: Consents,
    /// The texts of other authors in the library, by their digests.
    foreign: BTreeSet<String>,
    /// Those whose consent was taken back in this sitting, whatever the disk says.
    recalled: BTreeSet<String>,
}

impl PartialEq for Permits {
    /// Whether both let the same run for the same reasons.
    fn eq(&self, other: &Permits) -> bool {
        (&self.closed, &self.consents, &self.foreign, &self.recalled)
            == (&other.closed, &other.consents, &other.foreign, &other.recalled)
    }
}

/// A text that an active program is made of.
#[derive(Clone, Debug)]
pub(crate) struct Lean {
    /// What the solver calls it.
    called: String,
    digest: String,
    asks: BTreeSet<String>,
    /// Whether it had a consent when the program was activated. It needs one from then on.
    agreed: bool,
}

/// The digest of the text of a version.
fn source(kept: &Kept) -> String {
    sha256_hex(&kept.line()[0].1)
}

/// Whether the module of the library is another author's, whatever it uses.
fn is_foreign(kept: &Kept) -> bool {
    kept.with(|document| document.author()) != Author::Own
}

/// What `consent` lets its text ask for, or why it lets it do nothing.
fn holds(consent: &Result<Consent, String>) -> Result<&BTreeSet<String>, String> {
    match consent {
        Ok(consent) if consent.withdrawn.is_none() => Ok(&consent.words),
        Ok(_) => Err(TAKEN_BACK.to_owned()),
        Err(why) => Err(format!(
            "another author wrote it, and your consent does not count: {why}; agree to it again in the list of your modules"
        )),
    }
}

impl Permits {
    /// The permits of a program that cannot read the consents.
    pub(super) fn closed(why: &str) -> Permits {
        Permits { closed: Some(why.to_owned()), ..Permits::default() }
    }

    /// The permits of `archive`, whose library is `library`.
    pub(super) fn of(archive: &Archive, library: &Stands) -> Permits {
        let (consents, closed) = archive.consents().map_or_else(|why| (Consents::new(), Some(why)), |all| (all, None));
        let foreign =
            library.values().flatten().filter(|stand| is_foreign(&stand.kept)).map(|stand| source(&stand.kept));
        Permits {
            archive: Some(archive.clone()),
            closed,
            consents,
            foreign: foreign.collect(),
            recalled: BTreeSet::new(),
        }
    }

    /// The permits as the disk alone has them.
    pub(super) fn of_the_disk(self) -> Permits {
        Permits { recalled: BTreeSet::new(), ..self }
    }

    /// Whether the solver ever agreed to the text with `digest`, as far as the program knows.
    pub(crate) fn has_consent(&self, digest: &str) -> bool {
        self.consents.contains_key(digest)
    }

    /// Stops the text with `digest` for as long as these permits are in force.
    pub(crate) fn recall(&mut self, digest: &str) {
        self.recalled.insert(digest.to_owned());
    }

    fn unknown(&self) -> Option<String> {
        self.closed
            .as_ref()
            .map(|why| format!("{why}, so nobody knows here whether you agreed to this text of another author"))
    }

    /// Why a text that needs a consent has none.
    fn none(&self) -> String {
        self.unknown().unwrap_or_else(|| NOT_AGREED.to_owned())
    }

    /// What the text with `digest` may ask for, or why it does not run; `None` for one that no consent is asked for.
    fn text(&self, digest: &str) -> Option<Result<&BTreeSet<String>, String>> {
        if self.recalled.contains(digest) {
            return Some(Err(TAKEN_BACK.to_owned()));
        }
        self.consents.get(digest).map(holds).or_else(|| self.foreign.contains(digest).then(|| Err(self.none())))
    }

    /// `stands` without the versions whose texts may not run now: these have the reason in the place of their texts.
    pub(crate) fn withhold(&self, stands: &Stands) -> Stands {
        let one = |(name, stand): (&String, &Result<Stand, String>)| {
            let why = stand.as_ref().ok().filter(|_| version(name).is_some());
            let why = why.and_then(|stand| self.text(&source(&stand.kept))?.err());
            (name.clone(), why.map_or_else(|| stand.clone(), Err))
        };
        stands.iter().map(one).collect()
    }

    /// Why a program that is made of `lean` may not run now, if so.
    fn refuses(&self, lean: &Lean) -> Option<String> {
        let words = match self.text(&lean.digest) {
            None if lean.agreed => Err(self.none()),
            None => return None,
            Some(words) => words,
        };
        let why = words.and_then(|words| within(words, &lean.asks)).err()?;
        Some(format!("{} does not run: {why}", lean.called))
    }

    /// Why a program that is made of `leans` may not run now, if so.
    pub(crate) fn refusal(&self, leans: &[Lean]) -> Option<String> {
        leans.iter().find_map(|lean| self.refuses(lean))
    }

    /// The same by the files of the consents as they are now: another window may have taken one back. It reads the disk.
    pub(crate) fn reread(&self, leans: &[Lean]) -> Option<String> {
        let now = |lean: &&Lean| {
            let archive = self.archive.as_ref()?;
            let consent = archive.consent(&lean.digest).transpose();
            let consents = consent.map(|consent| (lean.digest.clone(), consent)).into_iter().collect();
            Permits { consents, ..Permits::default() }.refuses(lean)
        };
        leans.iter().filter(|lean| lean.agreed).find_map(|lean| now(&lean))
    }
}

/// The texts that the program of `module` is made of and that a consent may be needed for: its own, with the digest `digest`
/// and the class `class`, and the versions in `used`, whose texts are in `stands`. The refusal says why it may not run.
pub(crate) fn leans<'a>(
    permits: &Permits,
    (module, digest, class): (&str, &str, Author),
    used: impl Iterator<Item = &'a Used>,
    stands: &Stands,
    (program, report): (&Program, &Report),
) -> Result<Vec<Lean>, String> {
    let lean = |called: String, module: &str, digest: String| {
        let agreed = permits.text(&digest).is_some_and(|words| words.is_ok());
        let no = |why: String| format!("{called} does not run: {why}");
        let asks = if agreed { all_asks(program, report, module).map_err(no)? } else { BTreeSet::new() };
        let lean = Lean { called, digest, asks, agreed };
        permits.refuses(&lean).map_or(Ok(lean), Err)
    };
    if let Some(why) = permits.unknown().filter(|_| !matches!(class, Author::Own | Author::ForkedBuiltIn)) {
        return Err(format!("{module} does not run: {why}"));
    }
    let of = |used: &'a Used| {
        let stand = used.version.and_then(|_| stands.get(&used.called()))?.as_ref().ok()?;
        Some((used.called(), used.module.as_str(), source(&stand.kept)))
    };
    let root = std::iter::once((module.to_owned(), module, digest.to_owned()));
    root.chain(used.filter_map(of)).map(|(called, module, digest)| lean(called, module, digest)).collect()
}

/// What an export asks for.
struct Asks {
    name: String,
    kind: &'static str,
    /// Words of a package.
    words: BTreeSet<String>,
}

/// Whether `words` cover all of `asks`, or the first that they do not.
fn within(words: &BTreeSet<String>, asks: &BTreeSet<String>) -> Result<(), String> {
    match asks.iter().find(|ask| !covers(words, ask)) {
        None => Ok(()),
        Some(ask) => {
            Err(format!("another author wrote it, and you did not agree that it asks for {ask}; read its file again"))
        }
    }
}

fn covers(words: &BTreeSet<String>, ask: &str) -> bool {
    words.contains(ask) || ask == "canvas" && ["panel", "view"].iter().any(|word| words.contains(*word))
}

/// What each export of `module` asks for, in the words of a package, or the first thing that no word covers.
fn asks(program: &Program, report: &Report, module: &str) -> Result<Vec<Asks>, String> {
    let of = program.modules.iter().find(|one| one.name == module).ok_or("the program cannot look into it")?;
    if let Some(needs) = of.capabilities.first() {
        return Err(format!("it asks for {}, and no word of a package covers that", capability(*needs)));
    }
    let runnable = entries(program, module);
    let one = |function: &Function| {
        let name = &function.name;
        let summary =
            report.summary(module, name).ok_or_else(|| format!("the program cannot look into its entry {name}"))?;
        let words = words(program, report, (module, function), summary, runnable.contains(name));
        let words =
            words.map_err(|what| format!("its entry {name} asks for {what}, and no word of a package covers that"));
        let kind = match function.kind {
            FnKind::Helper => "helper",
            FnKind::View => "view",
            FnKind::Command => "command",
            FnKind::Contract => "contract",
        };
        Ok(Asks { name: name.clone(), kind, words: words?.into_iter().map(str::to_owned).collect() })
    };
    let all: Vec<Asks> =
        of.functions.iter().filter(|function| function.exported).map(one).collect::<Result<_, String>>()?;
    if all.is_empty() {
        return Err("it exports nothing, so nobody can use it".to_owned());
    }
    Ok(all)
}

fn all_asks(program: &Program, report: &Report, module: &str) -> Result<BTreeSet<String>, String> {
    Ok(asks(program, report, module)?.into_iter().flat_map(|one| one.words).collect())
}

fn capability(needs: Capability) -> &'static str {
    match needs {
        Capability::File => "a file",
        Capability::Clock => "the clock",
        Capability::Randomness => "chance",
        Capability::Network => "the network",
        Capability::Process => "another program",
        Capability::SessionFile => "the files of the solve",
    }
}

/// The words for what `function` of `module` needs, or what no word covers. `runs` says that the program can start it by itself.
fn words(
    program: &Program,
    report: &Report,
    (module, function): (&str, &Function),
    summary: &Summary,
    runs: bool,
) -> Result<BTreeSet<&'static str>, &'static str> {
    const UNSEEN: &str = "something that the program cannot look into";
    const RECORDS: &str = "a change of your records";
    if let Some(needs) = summary.capabilities.first() {
        return Err(capability(*needs));
    }
    if !summary.unresolved.is_empty() {
        return Err(UNSEEN);
    }
    let publishes = || if only_draws(program, report, module, &function.name) { "canvas" } else { "view" };
    let mut words = BTreeSet::new();
    for effect in &summary.effects {
        words.insert(match effect {
            Effect::ReadSnapshot => "read",
            Effect::ChangeView => publishes(),
            Effect::PreparePreview => "preview",
            Effect::ChangeWorkspace => return Err(RECORDS),
            Effect::GrantedFile => return Err(capability(Capability::File)),
            Effect::SeededRandomness => return Err(capability(Capability::Randomness)),
            Effect::Budgets => continue,
        });
    }
    for row in &summary.rows {
        words.insert(match row {
            Row::Read(_)
            | Row::Outcome
            | Row::Declassified(_)
            | Row::RepairList(_)
            | Row::SetupSearch(_)
            | Row::Resolve => "read",
            Row::View => publishes(),
            Row::Preview(_) => "preview",
            Row::Workspace(_) => return Err(RECORDS),
            Row::Unknown => return Err(UNSEEN),
        });
    }
    // The program prepares the preview of a word that a run returns. A helper is a run only where nothing has to be given to it.
    let starts = function.kind != FnKind::Helper || function.params.is_empty() || summary.rows.contains(&Row::View);
    if runs && starts && may_hold_word(&function.result.ty) {
        words.insert("preview");
    }
    Ok(words)
}

/// Whether whatever `function` of `module` may publish, itself or by a function that it may call, is a drawing that is written
/// out in the call. What comes there by a name may be anything.
fn only_draws(program: &Program, report: &Report, module: &str, function: &str) -> bool {
    fn published(of: &Expr, all: &mut Vec<bool>) {
        if let Expr::PublishView { value } = of {
            all.push(
                matches!(&**value, Expr::Record(fields) if is_drawing(fields.iter().map(|(name, _)| name.as_str()))),
            );
        }
        of.children().into_iter().for_each(|child| published(child, all));
    }
    let (mut seen, mut next) = (BTreeSet::new(), vec![(module.to_owned(), function.to_owned())]);
    let mut all = Vec::new();
    while let Some(one) = next.pop() {
        let functions =
            program.modules.iter().filter(|module| module.name == one.0).flat_map(|module| &module.functions);
        functions.filter(|function| function.name == one.1).for_each(|function| published(&function.body, &mut all));
        let reaches = report.summary(&one.0, &one.1).map(|summary| summary.reaches.clone()).unwrap_or_default();
        if seen.insert(one) {
            next.extend(reaches.into_iter().filter(|reached| !seen.contains(reached)));
        }
    }
    !all.is_empty() && all.into_iter().all(|drawing| drawing)
}

/// What the file of a package says.
#[derive(Clone, Debug)]
pub(super) struct Manifest {
    id: String,
    title: String,
    author: String,
    file: String,
    words: BTreeSet<String>,
    digest: String,
    source: String,
}

/// The package that was read last ([`package`]), for [`agree`].
pub(super) type LastRead = Arc<Mutex<Option<Manifest>>>;

impl Manifest {
    /// Reads `text`, whole or not at all.
    fn read(text: &str) -> Result<Manifest, String> {
        const MEMBERS: [&str; 8] = ["author", "capabilities", "digest", "file", "format", "id", "source", "title"];
        if text.len() > MAX_PACKAGE {
            return Err(format!("a package has at most {} MiB", MAX_PACKAGE >> 20));
        }
        let whole = json::parse(text.as_bytes()).map_err(|why| format!("it is no JSON text ({why:?})"))?;
        let whole = whole.as_object().ok_or("it is no JSON object")?;
        if let Some(other) = whole.keys().find(|name| !MEMBERS.contains(&&***name)) {
            return Err(format!("it has a member `{}`, which no package has", other.escape_debug()));
        }
        let member = |name: &str| whole.get(name).ok_or_else(|| format!("it has no `{name}`"));
        let word = |name: &str| member(name)?.as_str().ok_or_else(|| format!("its `{name}` is no text"));
        if word("format")? != FORMAT {
            return Err(format!("its format is not `{FORMAT}`"));
        }
        let id = word("id")?;
        if id.is_empty() || id.len() > MAX_ID {
            return Err(format!("its `id` has 1 to {MAX_ID} characters"));
        }
        if !id.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte)) {
            return Err("its `id` has other characters than letters, digits, `-`, `_` and `.`".to_owned());
        }
        let line = |name: &str| {
            let line = word(name)?;
            match line.chars().count() {
                _ if line.chars().any(is_hidden) => Err(format!("its `{name}` has a character that is not shown")),
                1..=MAX_LINE if line.trim().is_empty() => Err(format!("its `{name}` is empty")),
                1..=MAX_LINE => Ok(line.to_owned()),
                _ => Err(format!("its `{name}` has 1 to {MAX_LINE} characters")),
            }
        };
        let (title, author, file) = (line("title")?, line("author")?, word("file")?);
        let plain = !file.contains(|c: char| is_hidden(c) || "/\\:*?\"<>|".contains(c));
        if !plain || file.len() > MAX_LINE || !file.strip_suffix(".6cs").is_some_and(|stem| !stem.trim().is_empty()) {
            return Err("its `file` is no name of a .6cs file".to_owned());
        }
        let mut words = BTreeSet::new();
        for word in member("capabilities")?.as_array().ok_or("its `capabilities` are no list")? {
            let word = word.as_str().ok_or("its `capabilities` are no list of words")?;
            if !WORDS.contains(&word) {
                let all = WORDS.join(", ");
                return Err(format!("it asks for `{}`, which is no word of a package ({all})", word.escape_debug()));
            }
            if !words.insert(word.to_owned()) {
                return Err(format!("it names `{word}` twice"));
            }
        }
        let digest = word("digest")?.strip_prefix("sha256:").filter(|digest| of_a_text(digest) == **digest);
        let digest = digest.ok_or("its `digest` is not `sha256:` with 64 digits")?;
        let source = word("source")?;
        if sha256_hex(source.as_bytes()) != digest {
            return Err("its digest is not the one of its text, so one of the two was changed".to_owned());
        }
        let (id, digest, source) = (id.to_owned(), digest.to_owned(), source.to_owned());
        Ok(Manifest { id, title, author, file: file.to_owned(), words, digest, source })
    }

    fn consent(&self) -> Consent {
        Consent {
            digest: self.digest.clone(),
            id: self.id.clone(),
            title: self.title.clone(),
            author: self.author.clone(),
            words: self.words.clone(),
            agreed: 0,
            withdrawn: None,
        }
    }
}

/// Whether `c` breaks a line or shows its neighbours otherwise than they stand. The two joiners belong to the writing of some
/// languages.
fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}'
        )
        || matches!(c, '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e007f}')
}

/// The module of a package as the library would have it, and what it asks for.
struct Looked {
    kept: Kept,
    uses: BTreeMap<String, String>,
    exports: Vec<Asks>,
}

/// The reason of a refusal in the words of a save.
fn because(words: String) -> String {
    words.split_once(" was not saved: ").map(|(_, why)| why.to_owned()).unwrap_or(words)
}

/// Looks at the text of a package with the language's check: what it does not take, what it would use of a library and what it
/// asks for beyond `manifest` is refused.
fn look(on: &Ground, library: &Stands, manifest: &Manifest) -> Result<Looked, String> {
    let source = manifest.source.as_bytes();
    let kept = Kept::own(source, Ingress::Import).map_err(|why| because(why.words))?;
    if let Some(uses) = Script::read(source).and_then(|script| script.versions().into_iter().next()) {
        return Err(format!("it uses {uses}, and a package is one module by itself"));
    }
    let name = module(&kept);
    let own = |(name, stand): (&String, &Result<Stand, String>)| {
        let is = version(name).is_some_and(|(module, _)| module == self::module(&kept));
        is && stand.as_ref().is_ok_and(|stand| !is_foreign(&stand.kept))
    };
    if library.iter().any(own) || on.store.overlay().tools.iter().any(|tool| tool.module == name) {
        return Err(format!("{name} is the name of a module of your own, and no package takes it"));
    }
    let shelved = shelve(&kept, &on.stands).map_err(|why| because(why.words))?;
    let exports = asks(&shelved.program, &shelved.report, name)?;
    for one in &exports {
        if let Some(more) = one.words.iter().find(|ask| !covers(&manifest.words, ask)) {
            return Err(format!("its entry {} asks for {more}, and the package does not say so", one.name));
        }
    }
    Ok(Looked { uses: shelved.uses, exports, kept })
}

fn list_of<'a>(words: impl IntoIterator<Item = &'a String>) -> Value {
    Value::Array(words.into_iter().map(|word| text(word)).collect())
}

/// What the sheet shows of the package `file`. Nothing is written; the program keeps it in memory for [`agree`].
pub(super) fn package(on: &Ground, file: &str) -> Result<Value, String> {
    let refused = |why: String| format!("this package was not read: {why}");
    let library = on.library()?.1;
    let permits = on.permits(&library);
    let manifest = Manifest::read(file).map_err(refused)?;
    let looked = look(on, &library, &manifest).map_err(refused)?;
    let export =
        |one: &Asks| json::object([("name", text(&one.name)), ("kind", text(one.kind)), ("asks", list_of(&one.words))]);
    let answer = json::object([
        ("version", Value::Int(OVERLAY_VERSION)),
        ("id", text(&manifest.id)),
        ("title", text(&manifest.title)),
        ("author", text(&manifest.author)),
        ("file", text(&manifest.file)),
        ("module", text(module(&looked.kept))),
        ("digest", text(&manifest.digest)),
        ("digest_matches", Value::Bool(true)),
        ("capabilities", list_of(&manifest.words)),
        ("entries", Value::Array(looked.exports.iter().map(export).collect())),
        (
            "consent",
            permits.consents.get(&manifest.digest).map_or(Value::Null, |_| permits.told(&manifest.digest, None)),
        ),
    ]);
    *on.last_read.lock().unwrap_or_else(PoisonError::into_inner) = Some(manifest);
    Ok(answer)
}

/// Saves the package with `digest` in the library, where it is not there yet, and writes the solver's consent down. The text is
/// that of the package that was read last, of an earlier consent, or of a module of another author that the library has.
pub(super) fn agree(on: &Ground, digest: &str) -> Result<Value, String> {
    let refused = |why: String| format!("you did not agree to this package: {why}");
    let archive = on.archive()?;
    let library = on.library()?.1;
    let there = library.iter().filter_map(|(name, stand)| Some((version(name)?, stand.as_ref().ok()?)));
    let there = there.filter(|(_, stand)| is_foreign(&stand.kept) && source(&stand.kept) == digest);
    let there = there.max_by_key(|((_, number), _)| *number);
    let read = on.last_read.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let mut told = Vec::new();
    let mut saved = there.map(|((module, number), stand)| (module.to_owned(), number, stand.digest.clone()));
    let (consent, new) = match read.filter(|read| read.digest == digest) {
        Some(manifest) => {
            let looked = look(on, &library, &manifest).map_err(refused)?;
            let new = saved.is_none();
            if new {
                let (number, one) = archive.save(&own(&looked.kept)[0], &looked.uses)?;
                saved = Some((module(&looked.kept).to_owned(), number, one.digest));
                told.extend(one.told);
            }
            (manifest.consent(), new)
        }
        None => match (archive.consent(digest), there) {
            (Ok(Some(consent)), _) => (consent, false),
            (_, Some(((module, _), stand))) => {
                let shelved = shelve(&stand.kept, &on.open(&library)).map_err(|why| refused(because(why.words)))?;
                let words = all_asks(&shelved.program, &shelved.report, module).map_err(refused)?;
                let (id, title) = (module.to_owned(), module.to_owned());
                let author = String::new();
                (Consent { digest: digest.to_owned(), id, title, author, words, agreed: 0, withdrawn: None }, false)
            }
            _ => return Err("there is no package with this digest to agree to; read its file first".to_owned()),
        },
    };
    let agreed = match archive.agree(&consent) {
        Ok(more) => {
            told.extend(more);
            true
        }
        // Nothing was changed.
        Err(why) if !new => return Err(why),
        // The library has the module by now, and nothing of it runs.
        Err(why) => {
            told.push(why);
            false
        }
    };
    let (module, number, version) = saved
        .map_or((Value::Null, Value::Null, Value::Null), |(module, number, digest)| {
            (text(&module), Value::Int(number.into()), text(&digest))
        });
    Ok(json::object([
        ("version", Value::Int(OVERLAY_VERSION)),
        ("module", module),
        ("number", number),
        ("digest", version),
        ("agreed", Value::Bool(agreed)),
        ("told", list_of(&told)),
    ]))
}

/// Writes down that the consent for the text with `digest` was taken back. The program has stopped that text already.
pub(super) fn withdraw(on: &Ground, digest: &str) -> Result<Value, String> {
    let archive = on.archive()?;
    let told = archive.withdraw(digest).map_err(|why| {
        // Where the disk still has it, the next start of the program would use it.
        match archive.consent(digest) {
            Ok(Some(consent)) if consent.withdrawn.is_none() => {
                format!("{why}; the package is stopped until the program ends, and may run again after that; try again")
            }
            _ => why,
        }
    })?;
    Ok(json::object([("version", Value::Int(OVERLAY_VERSION)), ("digest", text(digest)), ("told", list_of(&told))]))
}

impl Permits {
    /// The consent for the text with `digest` as the list has it. `asks` is what the text asks for by the check, for one that
    /// the solver never agreed to.
    fn told(&self, digest: &str, asks: Option<Result<BTreeSet<String>, String>>) -> Value {
        let consent = self.consents.get(digest).and_then(|consent| consent.as_ref().ok());
        let line = |of: fn(&Consent) -> &String| consent.map_or(Value::Null, |consent| text(of(consent)));
        let time = |of: fn(&Consent) -> Option<i64>| consent.and_then(of).map_or(Value::Null, Value::Int);
        let (asks, more) = match asks {
            Some(Ok(asks)) => (Some(asks), None),
            Some(Err(why)) => (None, Some(format!("no consent is possible: {why}"))),
            None => (None, None),
        };
        let words = consent.map(|consent| &consent.words).or(asks.as_ref());
        let why = more.or_else(|| self.text(digest)?.err());
        json::object([
            ("digest", text(digest)),
            ("id", line(|consent| &consent.id)),
            ("title", line(|consent| &consent.title)),
            ("author", line(|consent| &consent.author)),
            ("capabilities", words.map_or(Value::Null, list_of)),
            ("agreed", time(|consent| Some(consent.agreed))),
            ("withdrawn", time(|consent| consent.withdrawn)),
            ("reason", why.map_or(Value::Null, |why| text(&why))),
        ])
    }

    /// The consent of `kept`, a version of the library, as the list has it; null for a module of the solver's own.
    pub(super) fn of_version(&self, kept: &Kept, open: &Stands) -> Value {
        if !is_foreign(kept) {
            return Value::Null;
        }
        let digest = source(kept);
        let asks = || {
            let shelved = shelve(kept, open).map_err(|why| because(why.words))?;
            all_asks(&shelved.program, &shelved.report, module(kept))
        };
        let never = !self.consents.contains_key(&digest);
        self.told(&digest, never.then(asks))
    }

    /// Every consent, each with the versions of `library` that it is for.
    pub(super) fn list(&self, library: &Stands) -> Value {
        let versions = |digest: &str| {
            let of =
                library.iter().filter(|(_, stand)| stand.as_ref().is_ok_and(|stand| source(&stand.kept) == digest));
            Value::Array(of.map(|(name, _)| text(name)).collect())
        };
        let one = |digest: &String| {
            let mut told = self.told(digest, None).as_object().cloned().unwrap_or_default();
            told.insert("versions".to_owned(), versions(digest));
            Value::Object(told)
        };
        Value::Array(self.consents.keys().map(one).collect())
    }
}
