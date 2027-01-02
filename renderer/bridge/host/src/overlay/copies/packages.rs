//! Packages and opened scripts of other authors (ADR-D01.32): what the sheet shows of one, what the solver's consent lets run,
//! and its end.
//!
//! - **A package** is one JSON object with the text of a module, the text's digest, and what its author says of it
//!   ([`Manifest`]). [`package`] shows it with what each export really asks for by the language's check ([`asks`]), and changes
//!   nothing. What asks for more than the package says is refused, and so is whatever no word of a package covers: a file, the
//!   clock, chance, a change of the solver's records, a call that the check cannot follow, and a module of a library.
//! - **A script** that the solver opened is shown the same way ([`script`]), with what it asks for by the check as its words. A
//!   stage for the solver's own view asks for none, since it is a function of a point alone ([`crate::own_stage`]).
//! - **Of a solve** the sheet says what it withholds of each export, as the check of a run judges it ([`judged`]): another
//!   author's text shows nothing of a state that it read, drawings included (OV-5), and prepares no preview. A consent lifts
//!   neither.
//! - **The consent** is for the digest of the text ([`c600_overlay::Archive::agree`]) and names the words of the sheet, which
//!   [`agree`] takes by the sheet's own digest ([`sheet`]): nothing is written down that the solver was not shown. The text of a
//!   package is saved as a version of the class `imported` first. Every text of that class in the library needs a consent, also
//!   when the solver saved it from a script: a save is no consent.
//! - **What is typed into a script** goes on by the consent for that script while it asks for no more ([`Permits::carries`]): the
//!   record of the texts has the opened text as its origin. A package's consent is for its bytes and goes on to nothing.
//! - **[`Permits`]** is what the program knows of the consents. A version without one that holds is not there for any import
//!   ([`Permits::withhold`]), so nothing that is built on it is used either. A program is activated only when each of its texts
//!   of another author has one and asks for no more than that ([`leans`]); a run looks at the permits when it begins and in every
//!   frame, and at the files of the consent and of the script once more on its own thread ([`Permits::on_disk`]).
//! - **Its end** stops the text in memory at once ([`Permits::recall`]); the disk follows beside the frame. The solver takes it
//!   back ([`withdraw`]), or the file of the script has another text than the program knows of ([`outdate`]). Where the disk
//!   refuses, the text stays stopped until the program ends, and a withdrawal says so.
//! - Where nobody can say what the solver agreed to, as in safe mode, no text of another author runs at all.

use c600_check::{may_hold_word, AuthorClass, Grant, Report, Row, Summary};
use c600_ir::{Capability, Effect, Expr, FnKind, Function, Program};
use c600_module::fork::{Shelved, Used};
use c600_module::{HostPolicy, Identity};
use c600_overlay::{Consent, Consents};

use super::*;
use crate::own_stage::stage_in;
use crate::own_views::is_drawing;
use crate::programs::{entries, only_own_inputs};
use crate::services::file_changed;
use c600_session::documents::DocumentWorker;

/// The words of a package. A drawing in the canvas is the least of the three that publish: each of them covers it.
const WORDS: [&str; 5] = ["canvas", "panel", "preview", "read", "view"];
const FORMAT: &str = "magic600-script-package";
/// The longest file of a package. A character of its text may take six in it.
const MAX_PACKAGE: usize = 2 << 20;
const MAX_ID: usize = 64;
const MAX_LINE: usize = 200;

const NOT_AGREED: &str = "another author wrote it, and you have not agreed to it";
const TAKEN_BACK: &str =
    "another author wrote it, and you took your consent back; agree to it again in the list of your modules";
const CHANGED: &str =
    "another author wrote it, and your consent ended when its file had another text; agree to it again in \
                       the list of your modules";
/// Where the solver agrees to a version of the library.
const IN_THE_LIST: &str = "; agree to it in the list of your modules";

/// How a consent ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ended {
    TakenBack,
    /// The file of the script has another text than the one that the solver agreed to and went on with.
    Changed,
}

impl Ended {
    pub(crate) fn words(self) -> &'static str {
        match self {
            Ended::TakenBack => TAKEN_BACK,
            Ended::Changed => CHANGED,
        }
    }
}

/// What the program knows of the solver's consents.
#[derive(Clone, Debug)]
pub(crate) struct Permits {
    /// Where the consents are, for a last look at one.
    archive: Option<Archive>,
    /// Why nobody knows them now.
    closed: Option<String>,
    consents: Consents,
    /// The texts of other authors in the library, by their digests. One that the solver has there as their own too is theirs.
    foreign: BTreeSet<String>,
    /// Those whose consent ended in this sitting, whatever the disk says.
    recalled: BTreeMap<String, Ended>,
}

impl Default for Permits {
    /// Those of a program that has not opened the account's folder: no text of another author runs.
    fn default() -> Permits {
        Permits::closed("your customisations are not open yet")
    }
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
    /// Whether it is the program's own text, which another author wrote then, and no module that this one uses.
    root: bool,
    /// The text of the script that it was typed into, where that is another one.
    origin: Option<String>,
    asks: BTreeSet<String>,
    /// Whether it runs by a consent only: another author wrote it, or it had one when the program was activated.
    needs: bool,
}

impl Lean {
    /// A program's own text, called `called`, that another author wrote and that came as `came`. It asks for nothing yet.
    pub(crate) fn of(called: &str, digest: &str, came: &Came) -> Lean {
        let origin = match came {
            Came::Imported { origin } if origin != digest => Some(origin.clone()),
            _ => None,
        };
        let (called, digest) = (called.to_owned(), digest.to_owned());
        Lean { called, digest, root: true, origin, asks: BTreeSet::new(), needs: true }
    }

    /// The digest of the program's own text.
    pub(super) fn own_text(&self) -> Option<&str> {
        self.root.then_some(&self.digest)
    }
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
        Ok(consent) => Err(if consent.changed { CHANGED } else { TAKEN_BACK }.to_owned()),
        Err(why) => Err(format!(
            "another author wrote it, and your consent does not count: {why}; agree to it again in the list of your modules"
        )),
    }
}

impl Permits {
    /// The permits of a program that cannot read the consents.
    pub(super) fn closed(why: &str) -> Permits {
        let (closed, consents) = (Some(why.to_owned()), Consents::new());
        Permits { archive: None, closed, consents, foreign: BTreeSet::new(), recalled: BTreeMap::new() }
    }

    /// The permits of `archive`, whose library is `library`.
    pub(super) fn of(archive: &Archive, library: &Stands) -> Permits {
        let (consents, closed) = archive.consents().map_or_else(|why| (Consents::new(), Some(why)), |all| (all, None));
        let (foreign, own): (Vec<_>, Vec<_>) = library.values().flatten().partition(|stand| is_foreign(&stand.kept));
        let digests =
            |stands: Vec<&Stand>| stands.into_iter().map(|stand| source(&stand.kept)).collect::<BTreeSet<_>>();
        Permits {
            archive: Some(archive.clone()),
            closed,
            consents,
            foreign: &digests(foreign) - &digests(own),
            recalled: BTreeMap::new(),
        }
    }

    /// The consents are in `archive` now: the same files in another folder.
    pub(super) fn goes_on_in(&mut self, archive: Option<Archive>) {
        self.archive = archive;
    }

    /// The permits as the disk alone has them.
    pub(super) fn of_the_disk(self) -> Permits {
        Permits { recalled: BTreeMap::new(), ..self }
    }

    /// Whether the solver ever agreed to the text with `digest`, as far as the program knows.
    pub(crate) fn has_consent(&self, digest: &str) -> bool {
        self.consents.contains_key(digest)
    }

    /// Stops the text with `digest` for as long as these permits are in force.
    pub(crate) fn recall(&mut self, digest: &str, ended: Ended) {
        self.recalled.insert(digest.to_owned(), ended);
    }

    /// Whether what is typed goes on by the consent for the text with `digest` from now on, and not by that for `origin`: the
    /// solver agreed to more with it, or the other one holds no more.
    pub(crate) fn goes_further(&self, digest: &str, origin: &str) -> bool {
        let words = |digest: &str| self.consent(digest).filter(|_| self.carries(digest))?.ok();
        let covered = |more: &BTreeSet<String>| words(origin).is_some_and(|had| within(had, more).is_ok());
        digest != origin && words(digest).is_some_and(|words| !covered(words))
    }

    /// Whether the solver agreed to a script with the text of `digest`, so that what is typed into that goes on by it.
    pub(crate) fn carries(&self, digest: &str) -> bool {
        let script = self.consents.get(digest).is_some_and(|one| one.as_ref().is_ok_and(|one| one.script));
        script && self.consent(digest).is_some_and(|words| words.is_ok())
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

    /// What the consent for the text with `digest` lets it ask for, or how it ended; `None` where there never was one.
    fn consent(&self, digest: &str) -> Option<Result<&BTreeSet<String>, String>> {
        if let Some(ended) = self.recalled.get(digest) {
            return Some(Err(ended.words().to_owned()));
        }
        self.consents.get(digest).map(holds)
    }

    /// The same for a text that was typed into the one with `origin`. The consent for a package is for its bytes alone.
    fn typed_into(&self, origin: &str) -> Option<Result<&BTreeSet<String>, String>> {
        self.consent(origin).filter(|words| words.is_err() || self.carries(origin))
    }

    /// What the version of the library with `digest` may ask for, or why it does not run; `None` for one that no consent is
    /// asked for.
    fn text(&self, digest: &str) -> Option<Result<&BTreeSet<String>, String>> {
        let none = || match self.unknown() {
            Some(why) => why,
            None => format!("{NOT_AGREED}{IN_THE_LIST}"),
        };
        self.consent(digest).or_else(|| self.foreign.contains(digest).then(|| Err(none())))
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
        let consent = || self.consent(&lean.digest).or_else(|| self.typed_into(lean.origin.as_ref()?));
        let words = match if lean.root { consent() } else { self.text(&lean.digest) } {
            None if lean.needs => Err(self.none()),
            None => return None,
            Some(words) => words,
        };
        let more = |ask: &String| {
            format!("another author wrote it, and you did not agree that it asks for {ask}; agree to that first")
        };
        let why = words.and_then(|words| within(words, &lean.asks).map_err(more)).err()?;
        Some(format!("{} does not run: {why}; it asks for {}", lean.called, named(&lean.asks)))
    }

    /// Why a program that is made of `leans` may not run now, if so.
    pub(crate) fn refusal(&self, leans: &[Lean]) -> Option<String> {
        leans.iter().find_map(|lean| self.refuses(lean))
    }

    /// The same by the files of the consents as they are now: another window may have ended one. It reads the disk.
    fn reread(&self, leans: &[Lean]) -> Option<String> {
        let now = |lean: &Lean| {
            let Some(archive) = &self.archive else { return self.refuses(lean) };
            let of = |digest: &String| Some((digest.clone(), archive.consent(digest).transpose()?));
            let consents = std::iter::once(&lean.digest).chain(&lean.origin).filter_map(of).collect();
            let (foreign, recalled) = (BTreeSet::new(), BTreeMap::new());
            Permits { archive: None, closed: None, consents, foreign, recalled }.refuses(lean)
        };
        leans.iter().filter(|lean| lean.needs).find_map(now)
    }

    /// Why a program that is made of `leans` may not run now by what is on the disk, for a thread beside the frame: another
    /// window of the program may have taken a consent back, and `file`, the open script that one is for with its documents, may
    /// have another text by now.
    pub(crate) fn on_disk(&self, leans: &[Lean], file: Option<&mut (String, DocumentWorker)>) -> Option<String> {
        self.reread(leans).or_else(|| {
            let (id, documents) = file?;
            let why = match file_changed(documents, id) {
                Ok(false) => return None,
                Ok(true) => Ended::Changed.words().to_owned(),
                Err(why) => why,
            };
            Some(format!("{} does not run: {why}", leans.iter().find(|lean| lean.root)?.called))
        })
    }

    /// The text whose consent the program of `leans` runs by, where that is one for an opened script, which ends with a change of
    /// its file.
    pub(crate) fn script<'a>(&self, leans: &'a [Lean]) -> Option<&'a str> {
        let root = leans.iter().find(|lean| lean.root)?;
        let own = std::iter::once(&root.digest).chain(&root.origin).find(|digest| self.consent(digest).is_some())?;
        Some(own.as_str()).filter(|digest| self.carries(digest))
    }
}

/// The words of `asks` for a sentence.
fn named(asks: &BTreeSet<String>) -> String {
    let all: Vec<&str> = asks.iter().map(String::as_str).collect();
    match &all[..] {
        [] => "nothing".to_owned(),
        [one] => (*one).to_owned(),
        [before @ .., last] => format!("{} and {last}", before.join(", ")),
    }
}

/// The texts that a program is made of and that a consent may be needed for: its own where another author wrote it, as `root`
/// says with the module, the digest and how it came, and the versions in `used`, whose texts are in `stands`. Whether the
/// solver wrote the program's own text says how it came, never its bytes: what they copied by hand is theirs (BND.18 to
/// BND.20, [`crate::programs::Bench::is_the_solvers`]). The refusal says why it may not run.
pub(crate) fn leans<'a>(
    permits: &Permits,
    root: Option<(&'a str, &str, &Came)>,
    used: impl Iterator<Item = &'a Used>,
    stands: &Stands,
    (program, report): (&Program, &Report),
) -> Result<Vec<Lean>, String> {
    let lean = |module: &str, mut lean: Lean| {
        lean.needs = lean.needs || permits.text(&lean.digest).is_some();
        if lean.needs {
            let no = |why: String| format!("{} does not run: another author wrote it, and {why}", lean.called);
            lean.asks = all_asks(program, report, module).map_err(no)?;
        }
        permits.refuses(&lean).map_or(Ok(lean), Err)
    };
    let of = |used: &'a Used| {
        let stand = used.version.and_then(|_| stands.get(&used.called()))?.as_ref().ok()?;
        let (called, digest) = (used.called(), source(&stand.kept));
        let one = Lean { called, digest, root: false, origin: None, asks: BTreeSet::new(), needs: false };
        Some((used.module.as_str(), one))
    };
    let root = root.map(|(module, digest, came)| (module, Lean::of(module, digest, came)));
    root.into_iter().chain(used.filter_map(of)).map(|(module, one)| lean(module, one)).collect()
}

/// What an export asks for.
struct Asks {
    name: String,
    kind: &'static str,
    /// Words of a package.
    words: BTreeSet<String>,
}

/// Whether `words` cover all of `asks`, or the first that they do not.
fn within<'a>(words: &BTreeSet<String>, asks: &'a BTreeSet<String>) -> Result<(), &'a String> {
    asks.iter().find(|ask| !covers(words, ask)).map_or(Ok(()), Err)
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

/// What a solve withholds of another author's text, for the sheet.
const READS_STATE: &str = "It reads the state of your solve, so in a solve it shows nothing.";
const NO_PREVIEW: &str = "In a solve it prepares no preview.";
const NO_INPUTS: &str = "It needs inputs, and only a script of your own gets them.";

/// The entries of a sheet, and what a solve withholds of the whole, or null.
type Judged = (Value, Value);

/// What the sheet has of `exports`, those of another author's module `name`: what each asks for, whether it reads the state,
/// and what a solve withholds of it, by the check that lets a run of it begin ([`c600_check::admit_on`]). One entry that this
/// refuses keeps the whole text from being activated.
fn judged(shelved: &Shelved, name: &str, exports: &[Asks]) -> Result<Judged, String> {
    let (program, policy) = (&shelved.program, HostPolicy::v1());
    let (puzzle, runnable) = (Identity::full().puzzle(), entries(program, name));
    let mut stopped = None;
    let mut one = |one: &Asks| {
        let admission = c600_check::admit_on(
            puzzle,
            policy.table(),
            program,
            name,
            &one.name,
            AuthorClass::Imported,
            &Grant::none(),
            &shelved.shipped,
        )
        .map_err(|why| format!("the program cannot look into its entry {}: {why}", one.name))?;
        let runs = runnable.contains(&one.name);
        let refused = admission.diagnostics.first().filter(|_| runs);
        if refused.is_some() && stopped.is_none() {
            stopped = Some(format!("In a solve none of it runs as a script, because of its entry {}.", one.name));
        }
        let why = if admission.separation.reads_state {
            Some(READS_STATE.to_owned())
        } else if runs && only_own_inputs(program, &shelved.report, name, &one.name) {
            Some(NO_INPUTS.to_owned())
        } else if admission.separation.prepares_previews || one.words.contains("preview") {
            Some(NO_PREVIEW.to_owned())
        } else {
            refused.map(|refused| format!("In a solve it does not run: {}.", refused.note))
        };
        Ok(entry_of(one, admission.separation.reads_state, why.as_deref()))
    };
    let all = exports.iter().map(&mut one).collect::<Result<_, String>>()?;
    Ok((Value::Array(all), stopped.map_or(Value::Null, |why| text(&why))))
}

/// One entry of a sheet.
fn entry_of(one: &Asks, reads_state: bool, in_a_solve: Option<&str>) -> Value {
    json::object([
        ("name", text(&one.name)),
        ("kind", text(one.kind)),
        ("asks", list_of(&one.words)),
        ("reads_state", Value::Bool(reads_state)),
        ("in_a_solve", in_a_solve.map_or(Value::Null, text)),
    ])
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
            script: false,
            id: self.id.clone(),
            title: self.title.clone(),
            author: self.author.clone(),
            words: self.words.clone(),
            agreed: 0,
            withdrawn: None,
            changed: false,
        }
    }
}

/// The consent for a text that nobody says anything of but its name: a version of the library, or a script.
fn plain(digest: String, script: bool, module: &str, words: BTreeSet<String>) -> Consent {
    let (id, title, author) = (module.to_owned(), module.to_owned(), String::new());
    Consent { digest, script, id, title, author, words, agreed: 0, withdrawn: None, changed: false }
}

/// The digest of what the window shows before the solver agrees to `consent`. [`agree`] writes down only that.
fn sheet(consent: &Consent) -> String {
    let shown = json::object([
        ("author", text(&consent.author)),
        ("digest", text(&consent.digest)),
        ("id", text(&consent.id)),
        ("script", Value::Bool(consent.script)),
        ("title", text(&consent.title)),
        ("words", list_of(&consent.words)),
    ]);
    sha256_hex(shown.canonical().as_bytes())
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
    judged: Judged,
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
    let judged = judged(&shelved, name, &exports)?;
    Ok(Looked { uses: shelved.uses, judged, kept })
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
    let (entries, in_a_solve) = looked.judged;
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
        ("entries", entries),
        ("in_a_solve", in_a_solve),
        ("sheet", text(&sheet(&manifest.consent()))),
        ("consent", permits.earlier(&manifest.digest)),
    ]);
    *on.last_read.lock().unwrap_or_else(PoisonError::into_inner) = Some(manifest);
    Ok(answer)
}

/// An open script of the session, as it was when the window asked.
pub(super) struct Opened {
    pub id: String,
    /// Its text with plain line ends, and the digest of that.
    pub source: String,
    pub digest: String,
    pub came: Came,
    pub documents: DocumentWorker,
}

/// Why nobody can agree to a script now.
pub(super) const TWO_TEXTS: &str = "its file has another text on the disk by now; choose one of the two first";

impl Opened {
    /// Refuses while the solver has not said which of two texts counts: a consent would end with the next look at the file.
    fn one_text(&mut self) -> Result<(), String> {
        match file_changed(&mut self.documents, &self.id)? {
            true => Err(TWO_TEXTS.to_owned()),
            false => Ok(()),
        }
    }

    /// What the script would be agreed to for, and what the sheet has of its exports.
    fn look(&mut self, on: &Ground, library: &Stands) -> Result<(Consent, Judged), String> {
        match &self.came {
            Came::Imported { .. } => {}
            Came::Own | Came::Forked { .. } => {
                return Err("it is your own text, and nobody has to agree to it".to_owned())
            }
            Came::Unknown => return Err(UNKNOWN.to_owned()),
        }
        self.one_text()?;
        if let Some(stage) = stage_in(&self.source) {
            let name = stage.map_err(|why| format!("your own view does not take it: {why}"))?;
            let one = Asks { name: "main".to_owned(), kind: "stage", words: BTreeSet::new() };
            // It is a function of a point alone and sees nothing of the solve.
            let judged = (Value::Array(vec![entry_of(&one, false, None)]), Value::Null);
            return Ok((plain(self.digest.clone(), true, &name, BTreeSet::new()), judged));
        }
        let kept = Kept::own(self.source.as_bytes(), Ingress::Import).map_err(|why| because(why.words))?;
        let (words, judged) = of_a_module(&kept, &on.open(library))?;
        Ok((plain(self.digest.clone(), true, module(&kept), words), judged))
    }
}

/// What the sheet shows of the open script `opened`. Nothing is written.
pub(super) fn script(on: &Ground, opened: Option<Opened>) -> Result<Value, String> {
    let refused = |why: String| format!("this script was not looked at: {why}");
    let mut opened = opened.ok_or_else(|| refused("no open script has this text".to_owned()))?;
    let library = on.library()?.1;
    let (consent, (entries, in_a_solve)) = opened.look(on, &library).map_err(refused)?;
    Ok(json::object([
        ("version", Value::Int(OVERLAY_VERSION)),
        ("module", text(&consent.id)),
        ("digest", text(&consent.digest)),
        ("capabilities", list_of(&consent.words)),
        ("entries", entries),
        ("in_a_solve", in_a_solve),
        ("sheet", text(&sheet(&consent))),
        ("consent", on.permits(&library).earlier(&consent.digest)),
    ]))
}

/// Before the reason why a consent was not written down.
pub(super) const NO_CONSENT: &str = "you did not agree to this text: ";

/// Writes down that the solver agrees to what the sheet with the digest `shown` had of the text with `digest`: that of the
/// package that was read last, which is saved in the library where it is not there yet, of an earlier consent, of a module of
/// another author that the library has, or of the open script `opened`.
pub(super) fn agree(on: &Ground, digest: &str, shown: &str, opened: Option<Opened>) -> Result<Value, String> {
    let refused = |why: String| format!("{NO_CONSENT}{why}");
    let archive = on.archive()?;
    let library = on.library()?.1;
    let there = library.iter().filter_map(|(name, stand)| Some((version(name)?, stand.as_ref().ok()?)));
    let there = there.filter(|(_, stand)| is_foreign(&stand.kept) && source(&stand.kept) == digest);
    let there = there.max_by_key(|((_, number), _)| *number);
    let read = on.last_read.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let read = read.filter(|read| read.digest == digest);
    let (mut told, mut saved, mut new) = (Vec::new(), None, false);
    saved.clone_from(&there.map(|((module, number), stand)| (module.to_owned(), number, stand.digest.clone())));
    // Each of them that is there, so that a refusal is about the one that the solver looks at.
    let earlier = archive.consent(digest).ok().flatten();
    let kept = there.map(|(_, stand)| of_a_version(&stand.kept, &on.open(&library)).map(|(consent, _)| consent));
    let mut opened = opened;
    let two = opened.as_mut().and_then(|opened| opened.one_text().err());
    let script = opened.map(|mut opened| opened.look(on, &library).map(|(consent, _)| consent));
    let none = read.is_none() && earlier.is_none() && kept.is_none() && script.is_none();
    let is = |consent: &Consent| sheet(consent) == shown;
    let consent = if let Some(manifest) = read.filter(|read| is(&read.consent())) {
        let looked = look(on, &library, &manifest).map_err(refused)?;
        new = saved.is_none();
        if new {
            let (number, one) = archive.save(&own(&looked.kept)[0], &looked.uses)?;
            saved = Some((module(&looked.kept).to_owned(), number, one.digest));
            told.extend(one.told);
        }
        manifest.consent()
    } else if let Some(consent) = earlier.filter(is) {
        match two {
            Some(why) if consent.script => return Err(refused(why)),
            _ => consent,
        }
    } else {
        let mut why = match none {
            true => "the program has none with this digest; read its file first",
            false => "what it asks for is not what you were shown; look at it again",
        }
        .to_owned();
        let mut found = None;
        for one in kept.into_iter().chain(script) {
            match one {
                Ok(consent) if is(&consent) => found = Some(consent),
                Ok(_) => {}
                Err(no) => why = no,
            }
        }
        found.ok_or_else(|| refused(why))?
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

/// What the module `kept` of another author asks for in all, and what a sheet has of its exports.
fn of_a_module(kept: &Kept, open: &Stands) -> Result<(BTreeSet<String>, Judged), String> {
    let shelved = shelve(kept, open).map_err(|why| because(why.words))?;
    let exports = asks(&shelved.program, &shelved.report, module(kept))?;
    let judged = judged(&shelved, module(kept), &exports)?;
    Ok((exports.into_iter().flat_map(|one| one.words).collect(), judged))
}

/// The consent that the solver would give for `kept`, a version of the library of another author, and what a sheet has of it.
fn of_a_version(kept: &Kept, open: &Stands) -> Result<(Consent, Judged), String> {
    let (words, judged) = of_a_module(kept, open)?;
    Ok((plain(source(kept), false, module(kept), words), judged))
}

/// Writes down that the consent for the text with `digest` was taken back. The program has stopped that text already.
pub(super) fn withdraw(on: &Ground, digest: &str) -> Result<Value, String> {
    let archive = on.archive()?;
    let told = archive.withdraw(digest).map_err(|why| {
        // Where the disk still has it, the next start of the program would use it.
        match archive.consent(digest) {
            Ok(Some(consent)) if consent.withdrawn.is_none() => {
                format!("{why}; the text is stopped until the program ends, and may run again after that; try again")
            }
            _ => why,
        }
    })?;
    Ok(json::object([("version", Value::Int(OVERLAY_VERSION)), ("digest", text(digest)), ("told", list_of(&told))]))
}

/// Writes down that the consent for the script with `digest` ended with a change of its file, where the disk still has it. It
/// is an error only while the consent may stand there.
pub(super) fn outdate(on: &Ground, digest: &str) -> Result<Value, String> {
    let archive = on.archive()?;
    match (archive.outdate(digest), archive.consent(digest)) {
        (Ok(_), _) | (_, Ok(None)) => Ok(Value::Null),
        (Err(why), _) => Err(why),
    }
}

impl Permits {
    /// The consent for the text with `digest` as the list has it. `would` is the one that the solver would give, for a text
    /// without one that reads.
    fn told(&self, digest: &str, would: Option<Result<(Consent, Judged), String>>) -> Value {
        let consent = self.consents.get(digest).and_then(|consent| consent.as_ref().ok());
        let line = |of: fn(&Consent) -> &String| consent.map_or(Value::Null, |consent| text(of(consent)));
        let time = |of: fn(&Consent) -> Option<i64>| consent.and_then(of).map_or(Value::Null, Value::Int);
        let (would, more) = match would {
            Some(Ok(would)) => (Some(would), None),
            Some(Err(why)) => (None, Some(format!("no consent is possible: {why}"))),
            None => (None, None),
        };
        let (would, (entries, in_a_solve)) =
            would.map_or((None, (Value::Null, Value::Null)), |(would, judged)| (Some(would), judged));
        let shown = consent.or(would.as_ref());
        let why = more.or_else(|| self.text(digest)?.err());
        json::object([
            ("digest", text(digest)),
            ("script", consent.map_or(Value::Null, |consent| Value::Bool(consent.script))),
            ("id", line(|consent| &consent.id)),
            ("title", line(|consent| &consent.title)),
            ("author", line(|consent| &consent.author)),
            ("capabilities", shown.map_or(Value::Null, |shown| list_of(&shown.words))),
            ("entries", entries),
            ("in_a_solve", in_a_solve),
            ("sheet", shown.map_or(Value::Null, |shown| text(&sheet(shown)))),
            ("agreed", time(|consent| Some(consent.agreed))),
            ("withdrawn", time(|consent| consent.withdrawn)),
            ("reason", why.map_or(Value::Null, |why| text(&why))),
        ])
    }

    /// The consent that is there for the text with `digest`, whether it holds or not, as the list has it, or null.
    fn earlier(&self, digest: &str) -> Value {
        if self.has_consent(digest) {
            self.told(digest, None)
        } else {
            Value::Null
        }
    }

    /// The consent of `kept`, a version of the library, as the list has it; null for a module of the solver's own.
    pub(super) fn of_version(&self, kept: &Kept, open: &Stands) -> Value {
        if !is_foreign(kept) {
            return Value::Null;
        }
        let digest = source(kept);
        let reads = self.consents.get(&digest).is_some_and(Result::is_ok);
        self.told(&digest, (!reads).then(|| of_a_version(kept, open)))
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
