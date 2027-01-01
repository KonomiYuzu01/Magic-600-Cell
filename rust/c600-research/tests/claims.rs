//! The solver's own claims (`c600_research::claims`, package P9-H, ADR-D02.44): the record `claim/<id>`, its rules, its
//! page and its list, as functions over the command layer's workspace records.
//!
//! What must never happen is tested first: a pass without a run that is there, finished and made for this very
//! sentence, on the state that the claim is about; a way from a claim back into a solve; an origin that an edit reaches; a dead link without a word; a text
//! cut without saying so; a path of the solver's disk where a machine writes the text.
//!
//! The runs are real check jobs on the owned engines. The reopened session is on the product's disk, in a scratch
//! folder. The rows, the research host and the pictures' files are `tests/panel.rs`'s; the window is not run here.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

use c600_archive::bindings::Bindings;
use c600_checkers::engines::Loaded;
use c600_checkers::{CheckerKind, Verdict};
use c600_command::{
    code, CommandLayer, Error, JobOutput, Macro, MemoryStore, Overlay, Profile, RecordValue, Secret, Shell, Status,
    Store, StoredFilter, Worksheet, WorkspaceRecord, RECORD_ROW,
};
use c600_research::claims::{edit, list, make, page, start, By, Held, HeldRun, Records, Start, Started};
use c600_research::panel::{self, invoke, rows};
use c600_research::{Budget, Cancel, Check, CheckJob, CheckRun, Pinned};
use c600_session::disk::FsDisk;
use c600_session::persist::codec::{canonical, parse, Json};
use c600_session::persist::record::identity_json;
use c600_session::JournalStore;

const GROUP: &str =
    "19/global_open:research/jumbling/restoration/19-height-depth-framework/README.md#Remaining obligations (prose)";
const SENTENCE: &str = "N falls by one at every repair of this kind";
const CHANGED: &str = "The sentence was changed after the check.";
const NO_REPORT: &str = "a check reached no report";
const LARGEST: i64 = (1 << 53) - 1;

// ------------------------------------------------------------------------------------------------------- JSON

fn t(text: &str) -> Json {
    Json::text(text)
}

fn obj(fields: &[(&str, Json)]) -> Json {
    Json::Object(fields.iter().map(|(name, value)| ((*name).to_owned(), value.clone())).collect())
}

fn texts(items: &[&str]) -> Json {
    Json::List(items.iter().map(|item| t(item)).collect())
}

/// `value` with one member set.
fn with(value: &Json, name: &str, member: Json) -> Json {
    let Json::Object(mut members) = value.clone() else { panic!("not an object: {value:?}") };
    members.insert(name.to_owned(), member);
    Json::Object(members)
}

/// `value` without one member.
fn without(value: &Json, name: &str) -> Json {
    let Json::Object(mut members) = value.clone() else { panic!("not an object: {value:?}") };
    members.remove(name).unwrap_or_else(|| panic!("no `{name}` to take out"));
    Json::Object(members)
}

fn at<'a>(value: &'a Json, path: &[&str]) -> &'a Json {
    path.iter().fold(value, |value, key| value.get(key).unwrap_or_else(|| panic!("no `{key}` in {value:?}")))
}

fn text_at<'a>(value: &'a Json, path: &[&str]) -> &'a str {
    at(value, path).as_text().unwrap_or_else(|| panic!("{path:?} is not text"))
}

fn members(value: &Json) -> impl Iterator<Item = (&str, &Json)> {
    let Json::Object(members) = value else { panic!("not an object: {value:?}") };
    members.iter().map(|(name, member)| (name.as_str(), member))
}

fn items(value: &Json) -> &[Json] {
    match value {
        Json::List(items) => items,
        other => panic!("not a list: {other:?}"),
    }
}

/// A value's text as the store keeps it.
fn text_of(value: &Json) -> String {
    String::from_utf8(canonical(value)).expect("UTF-8").trim_end().to_owned()
}

/// Every text and every member name of a value.
fn words(value: &Json, out: &mut Vec<String>) {
    match value {
        Json::Text(text) => out.push(text.clone()),
        Json::List(items) => items.iter().for_each(|item| words(item, out)),
        Json::Object(members) => members.iter().for_each(|(name, member)| {
            out.push(name.clone());
            words(member, out);
        }),
        _ => {}
    }
}

/// Every list of a value.
fn lists<'a>(value: &'a Json, out: &mut Vec<&'a [Json]>) {
    match value {
        Json::List(items) => {
            out.push(items);
            items.iter().for_each(|item| lists(item, out));
        }
        Json::Object(members) => members.values().for_each(|member| lists(member, out)),
        _ => {}
    }
}

// ----------------------------------------------------------------------------------------------------- the runs

/// Limits no test reaches.
const WIDE: Budget = Budget::new(1 << 40, 1 << 40, 1 << 40, 1 << 40);

/// The owned engines, loaded once for the whole test program.
fn loaded() -> &'static Loaded {
    static LOADED: OnceLock<Loaded> = OnceLock::new();
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    LOADED.get_or_init(|| Loaded::load(&assets).expect("the model in assets/ loads"))
}

fn sha(bytes: &[u8]) -> String {
    c600_digest::sha256_hex(bytes)
}

fn hex_of(tag: &str) -> String {
    sha(tag.as_bytes())
}

/// The SHA-256 of a word: its letters as little-endian 32-bit integers.
fn word_sha(letters: &[i32]) -> String {
    sha(&letters.iter().flat_map(|letter| letter.to_le_bytes()).collect::<Vec<u8>>())
}

/// A `kn6-expansion/1` certificate: `letters`, `times` over, with the SHA-256 it claims for the whole word, and with its
/// replay from a start (its labels record and its digest) to an end digest.
fn expansion(letters: &[i32], times: i64, claimed: &str, replay: Option<(&[u8], &str, &str)>) -> Vec<u8> {
    let rule = Json::List(letters.iter().map(|&letter| Json::Int(i64::from(letter))).collect());
    let again = Json::List(vec![obj(&[("rule", Json::Int(0)), ("times", Json::Int(times))])]);
    let length = Json::Int(times * letters.len() as i64);
    let certificate = obj(&[
        ("format", t("kn6-expansion/1")),
        ("alphabet", t("full")),
        ("inputs", replay.map_or(obj(&[]), |(start, ..)| obj(&[("start", t(&sha(start)))]))),
        ("rules", Json::List(vec![rule, again])),
        ("root", Json::Int(1)),
        ("claims", obj(&[("length", length), ("sha256", t(claimed))])),
    ]);
    let at = |digest: &str| obj(&[("digest", t(digest))]);
    canonical(&match replay {
        Some((_, from, to)) => with(&certificate, "replay", obj(&[("start", at(from)), ("end", at(to))])),
        None => certificate,
    })
}

/// A check of a short word with no replay: it passes and charges one unit for each letter.
fn short_check(letters: &[i32]) -> Check {
    Check::new(CheckerKind::Expansion, expansion(letters, 1, &word_sha(letters), None), Vec::new())
}

/// A check of `2 · times` letters whose claimed digest is wrong, so that it fails once it is finished.
fn wrong_check(times: i64) -> Check {
    Check::new(CheckerKind::Expansion, expansion(&[7, -8], times, &hex_of("not the word"), None), Vec::new())
}

/// A job at a stated start under the solved full identity.
fn job(checks: Vec<Check>, budget: Budget) -> CheckJob {
    let input = Pinned::stated("labels", &hex_of("a stated start"), identity_json(&loaded().full_identity()));
    CheckJob { checks, input, budget }
}

fn run_job(job: CheckJob, cancel: &Cancel) -> CheckRun {
    let admitted = job.admit().expect("the job is admitted");
    admitted.run(&loaded().engines(), cancel).expect("the record is written")
}

fn ran(checks: Vec<Check>, budget: Budget) -> CheckRun {
    run_job(job(checks, budget), &Cancel::new())
}

// ---------------------------------------------------------------------------------------------------- the store

/// What the host keeps of the runs and pictures, and the claim groups that are obligations. Every run was started for the
/// text it is asked about, unless `started` says something else.
#[derive(Default)]
struct Runs {
    started: Option<Started>,
    ran: BTreeMap<String, CheckRun>,
    recorded: Vec<String>,
    damaged: Vec<String>,
    pictures: Vec<String>,
}

impl Runs {
    fn of(run: CheckRun) -> (Runs, String) {
        let name = sha(run.bytes());
        (Runs { ran: BTreeMap::from([(name.clone(), run)]), ..Runs::default() }, name)
    }
}

impl Held for Runs {
    fn run(&self, sha: &str) -> Option<HeldRun<'_>> {
        let one_of = |runs: &[String]| runs.iter().any(|run| run == sha);
        let ran = self.ran.get(sha).map(HeldRun::Ran);
        ran.or_else(|| one_of(&self.recorded).then_some(HeldRun::Recorded))
            .or_else(|| one_of(&self.damaged).then_some(HeldRun::Damaged))
    }

    fn started(&self, _: &str, _: &str, _: &str) -> Started {
        self.started.unwrap_or(Started::Here(By::Solver))
    }

    fn obligation(&self, group: &str) -> bool {
        group == GROUP
    }

    fn picture(&self, digest: &str) -> bool {
        self.pictures.iter().any(|picture| picture == digest)
    }
}

/// Every name is a claim group: for the limits of a link, which no shipped group reaches.
struct AnyGroup;

impl Held for AnyGroup {
    fn run(&self, _: &str) -> Option<HeldRun<'_>> {
        None
    }

    fn started(&self, _: &str, _: &str, _: &str) -> Started {
        Started::Elsewhere
    }

    fn obligation(&self, _: &str) -> bool {
        true
    }

    fn picture(&self, _: &str) -> bool {
        false
    }
}

/// The claim groups the program ships.
struct Shipped(Bindings);

impl Held for Shipped {
    fn run(&self, _: &str) -> Option<HeldRun<'_>> {
        None
    }

    fn started(&self, _: &str, _: &str, _: &str) -> Started {
        Started::Elsewhere
    }

    fn obligation(&self, group: &str) -> bool {
        self.0.find(group).is_some()
    }

    fn picture(&self, _: &str) -> bool {
        false
    }
}

/// A payload as the command layer keeps it.
fn value_of(payload: &Json) -> RecordValue {
    let payload = c600_checkers::claims::document(&canonical(payload)).expect("the value reads");
    RecordValue { payload, provenance: String::new() }
}

fn put(records: &mut Records, (name, payload): (String, Json)) {
    let record = records.entry(name).or_default();
    record.version += 1;
    record.value = Some(value_of(&payload).into());
}

/// The record `name` with an earlier value, or with none, as an undo leaves a record. No row of the solver's takes a
/// claim back today; what the store may hold reads the same whoever wrote it.
fn undone(records: &mut Records, name: &str, earlier: WorkspaceRecord) {
    let record = records.get_mut(name).expect("the record");
    *record = WorkspaceRecord { version: record.version + 1, ..earlier };
}

/// The claim `id` as the store has it.
fn stored(records: &Records, id: &str) -> Json {
    let value = records[&format!("claim/{id}")].value.as_ref().expect("a value");
    parse(value.payload.canonical().as_bytes()).expect("canonical JSON")
}

fn made(records: &mut Records, claim: &Json, origin: &Json) -> String {
    let write = make(records, &Runs::default(), claim, origin).unwrap_or_else(|error| panic!("refused: {error:?}"));
    let id = write.0.strip_prefix("claim/").expect("a claim's name").to_owned();
    put(records, write);
    id
}

fn edited(records: &mut Records, id: &str, change: &Json) {
    edited_with(records, &Runs::default(), id, change);
}

fn edited_with(records: &mut Records, held: &dyn Held, id: &str, change: &Json) {
    let write =
        edit(records, held, id, revision(records, id), change).unwrap_or_else(|error| panic!("refused: {error:?}"));
    assert_eq!(write.0, format!("claim/{id}"));
    put(records, write);
}

fn revision(records: &Records, id: &str) -> u64 {
    match at(&stored(records, id), &["revision"]) {
        Json::Int(n) => u64::try_from(*n).expect("a revision"),
        other => panic!("not a revision: {other:?}"),
    }
}

fn shown(records: &Records, held: &dyn Held, id: &str) -> Json {
    page(records, held, id).unwrap_or_else(|error| panic!("no page: {error:?}"))
}

/// A page's verdict: its kind and its lines.
fn verdict(records: &Records, held: &Runs, id: &str) -> (String, Vec<String>) {
    let page = shown(records, held, id);
    let lines = items(at(&page, &["verdict", "lines"])).iter().map(|line| line.as_text().expect("text").to_owned());
    (text_at(&page, &["verdict", "kind"]).to_owned(), lines.collect())
}

/// Whether the checks that gave the verdict read the run's start state, which the page and the list say alike.
fn start_of(records: &Records, held: &Runs, id: &str) -> Json {
    let (page, listed) = (shown(records, held, id), list(records, held));
    let row = items(&listed).iter().find(|row| text_at(row, &["id"]) == id).expect("a row");
    assert_eq!(at(&page, &["start"]), at(row, &["start"]));
    at(&page, &["start"]).clone()
}

fn refused<T>(result: Result<T, Error>) -> Error {
    match result {
        Ok(_) => panic!("accepted"),
        Err(error) => error,
    }
}

fn sentence(text: &str) -> Json {
    obj(&[("sentence", t(text))])
}

fn solve_origin() -> Json {
    obj(&[
        ("from", t("solve")),
        ("value", t("N = 14")),
        ("state", t(&hex_of("state"))),
        ("turns", Json::Int(1204)),
        ("step", Json::Int(1204)),
        ("jumble", Json::Bool(true)),
        ("picture", t(&hex_of("picture"))),
        ("taken", Json::Int(1_767_170_000)),
    ])
}

fn file_origin(name: &str) -> Json {
    obj(&[("from", t("file")), ("name", t(name)), ("digest", t(&hex_of("file")))])
}

fn tried(text: &str, run: Json) -> Json {
    obj(&[("text", t(text)), ("run", run)])
}

fn picture(caption: &str) -> Json {
    obj(&[("digest", t(&hex_of("picture"))), ("caption", t(caption))])
}

fn run_name(run: &str) -> String {
    format!("research.run/{run}")
}

/// The check a claim names when `run` was made for its present sentence and assumptions, computed apart from the code.
fn check_for(records: &Records, id: &str, run: &str) -> Json {
    let claim = stored(records, id);
    let text = obj(&[("sentence", at(&claim, &["sentence"]).clone()), ("assumes", at(&claim, &["assumes"]).clone())]);
    obj(&[("kind", t("run")), ("run", t(&run_name(run))), ("claims", t(&sha(&canonical(&text))))])
}

/// A store with one claim that has a check by `run`, attached to the sentence and assumptions it has.
fn checked_by(run: &str) -> Records {
    let mut records = Records::new();
    let id = made(&mut records, &with(&sentence(SENTENCE), "assumes", texts(&["the cap is 3"])), &Json::Null);
    let check = check_for(&records, &id, run);
    edited(&mut records, &id, &obj(&[("check", check)]));
    records
}

fn finished_run() -> CheckRun {
    ran(vec![short_check(&[1, 2, 3])], WIDE)
}

// ------------------------------------------------------------------------------------------------- the session

fn scratch(tag: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("p9h-claims").join(format!(
        "{tag}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("a scratch folder");
    folder
}

/// A session on the product's disk: a new one, or the one the folder has.
fn on_disk(folder: &Path, reopened: bool) -> (CommandLayer<JournalStore>, Shell) {
    let disk = Box::new(FsDisk::new(folder).expect("the session folder"));
    let secret = Secret::launch();
    let kernel = loaded().kernel().clone();
    let mut layer = if reopened {
        let store = JournalStore::open(disk).expect("the journal opens");
        CommandLayer::open(kernel, panel::table(), secret.clone(), store).expect("the session reopens")
    } else {
        let store = JournalStore::create(disk).expect("a new journal");
        let (solved, none) = (kernel.solved(), kernel.protected_set(&[]).expect("no protected orbit"));
        let profile = Profile::Research;
        CommandLayer::new_with_profile(kernel, panel::table(), secret.clone(), store, "c", solved, none, profile)
    };
    assert_eq!(layer.recovery(), None);
    c600_tools::workspace::install(&mut layer);
    for row in [rows::CLAIM_MAKE, rows::CLAIM_EDIT] {
        layer.serve_row(row, Overlay { module: "test".into(), entry: row.into() }).expect("a row of a claim");
    }
    (layer, Shell::new(secret, "claims"))
}

/// Writes a claim's record as the store takes it: as the output of the row that makes or edits it, for which this test
/// stands in.
fn write<S: Store>(layer: &mut CommandLayer<S>, shell: &mut Shell, (name, payload): (String, Json)) {
    let reference = obj(&[("record", t(&name)), ("version", Json::Int(1))]);
    let (row, args) = match layer.records().contains_key(&name) {
        true => (rows::CLAIM_EDIT, obj(&[("claim", reference), ("edit", obj(&[]))])),
        false => (rows::CLAIM_MAKE, obj(&[("claim", obj(&[]))])),
    };
    let receipt = invoke(shell, layer, row, &args).expect("the shell sends the invocation");
    let job = layer.take_program_job().unwrap_or_else(|| panic!("no job: {receipt:?}"));
    let value = c600_checkers::claims::document(b"null").expect("null");
    let provenance = String::from_utf8(c600_tools::tool::named_word_block()).expect("a block is text");
    let record = RecordValue { provenance, ..value_of(&payload) };
    let output = JobOutput { value, views: Vec::new(), records: BTreeMap::from([(name, record)]) };
    let receipt = layer.finish_program_job_with(job.job, Ok(output)).expect("the job ends");
    assert!(matches!(receipt.status, Status::Completed(_)), "{receipt:?}");
}

fn ids(records: &Records) -> Vec<String> {
    items(&list(records, &Runs::default())).iter().map(|row| text_at(row, &["id"]).to_owned()).collect()
}

// ------------------------------------------------------------------------------ 1. make, edit, reopen; two edits

/// A claim that is made, edited and reopened in a new launch has the same bytes, and they are the brief's record.
#[test]
fn a_claim_is_made_edited_and_reopened_with_the_same_bytes() {
    let folder = scratch("reopen");
    let (mut layer, mut shell) = on_disk(&folder, false);
    let first = make(layer.records(), &Runs::default(), &sentence("the first of three"), &Json::Null).expect("made");
    write(&mut layer, &mut shell, first);
    let made = make(layer.records(), &Runs::default(), &sentence(SENTENCE), &solve_origin()).expect("made");
    assert_eq!(made.0, "claim/c2");
    write(&mut layer, &mut shell, made);
    let change = obj(&[
        ("assumes", texts(&["the cap is 3"])),
        (
            "tried",
            Json::List(vec![tried("seven repairs by hand", t(&run_name(&hex_of("run")))), tried("x", Json::Null)]),
        ),
        ("pictures", Json::List(vec![picture("before the repair")])),
        ("links", texts(&[&format!("research.obligation/{GROUP}"), "c1"])),
    ]);
    let edited = edit(layer.records(), &Runs::default(), "c2", 1, &change).expect("edited");
    write(&mut layer, &mut shell, edited);

    let expected = format!(
        "{{\"assumes\":[\"the cap is 3\"],\"check\":{{\"kind\":\"none\"}},\"format\":\"research-claim-1\",\
         \"links\":[\"research.obligation/{GROUP}\",\"c1\"],\
         \"origin\":{{\"from\":\"solve\",\"jumble\":true,\"picture\":\"{picture}\",\"state\":\"{state}\",\
         \"step\":1204,\"taken\":1767170000,\"turns\":1204,\"value\":\"N = 14\"}},\
         \"pictures\":[{{\"caption\":\"before the repair\",\"digest\":\"{picture}\"}}],\"revision\":2,\
         \"sentence\":\"{SENTENCE}\",\
         \"tried\":[{{\"run\":\"research.run/{run}\",\"text\":\"seven repairs by hand\"}},{{\"run\":null,\"text\":\"x\"}}]}}",
        picture = hex_of("picture"),
        state = hex_of("state"),
        run = hex_of("run"),
    );
    let bytes = |layer: &CommandLayer<JournalStore>| {
        layer.records()["claim/c2"].value.as_ref().expect("a value").payload.canonical()
    };
    assert_eq!(bytes(&layer), expected);
    let held = Runs::default();
    let (before, listed) = (shown(layer.records(), &held, "c2"), list(layer.records(), &held));
    assert_eq!(text_of(at(&before, &["record"])), expected, "the page gives the record itself");
    drop(layer);

    let (layer, _) = on_disk(&folder, true);
    assert_eq!(bytes(&layer), expected);
    assert_eq!(shown(layer.records(), &held, "c2"), before);
    assert_eq!(list(layer.records(), &held), listed);
    assert_eq!(items(&listed).len(), 2);
    let third =
        make(layer.records(), &Runs::default(), &sentence("the third"), &Json::Null).expect("made after the reopen");
    assert_eq!(third.0, "claim/c3", "the count goes on");
}

/// Of two edits made at one revision the second is refused, names the present revision and loses nothing.
#[test]
fn the_second_of_two_edits_at_one_revision_is_refused_and_names_the_present_one() {
    let mut records = Records::new();
    let id = made(&mut records, &sentence(SENTENCE), &Json::Null);
    let (one, two) = (sentence("the first edit"), sentence("the second edit"));
    let first = edit(&records, &Runs::default(), &id, 1, &one).expect("the first edit");
    put(&mut records, first);
    let late = refused(edit(&records, &Runs::default(), &id, 1, &two));
    assert_eq!(late.code, code::REVISION_CHANGED);
    assert_eq!(late.detail, "c1 is at revision 2; this edit was made at revision 1");
    assert_eq!(text_at(&stored(&records, &id), &["sentence"]), "the first edit");
    assert_eq!(
        refused(edit(&records, &Runs::default(), &id, 3, &two)).code,
        code::REVISION_CHANGED,
        "a revision that is not there yet"
    );
    let again = edit(&records, &Runs::default(), &id, 2, &two).expect("at the present revision");
    put(&mut records, again);
    assert_eq!(revision(&records, &id), 3);
}

/// A claim whose record has no value is not there: it is not listed, not even as damaged, it has no page, and no new link
/// leads to it. Its number is not given to another claim, and with its value it is there again.
#[test]
fn a_claim_without_a_value_is_not_there() {
    let held = Runs::default();
    let mut records = Records::new();
    for text in ["the lemma", "the theorem"] {
        made(&mut records, &sentence(text), &Json::Null);
    }
    let whole = records["claim/c2"].clone();
    undone(&mut records, "claim/c2", WorkspaceRecord::default());
    let link = obj(&[("links", texts(&["c2"]))]);
    assert_eq!(ids(&records), ["c1"]);
    let errors = [
        refused(page(&records, &held, "c2")),
        refused(edit(&records, &held, "c2", 1, &sentence("x"))),
        refused(edit(&records, &held, "c1", 1, &link)),
        refused(make(&records, &held, &with(&link, "sentence", t("x")), &Json::Null)),
    ];
    let unknown = (code::NAMED_OBJECT_INVALID, "there is no claim c2");
    let no_link = (code::ARGUMENT_FORM, "links: c2 is not there");
    let found: Vec<(&str, &str)> = errors.iter().map(|error| (error.code, error.detail.as_str())).collect();
    assert_eq!(found, [unknown, unknown, no_link, no_link]);
    // A link from before says that it leads nowhere, and the claim that has it can still be edited.
    let mut before = records.clone();
    let linked = with(&with(&stored(&records, "c1"), "links", texts(&["c2"])), "revision", Json::Int(2));
    put(&mut before, ("claim/c1".into(), linked));
    let shown_before = shown(&before, &held, "c1");
    assert_eq!(text_at(&items(at(&shown_before, &["links"]))[0], &["state"]), "missing");
    edit(&before, &held, "c1", 2, &sentence("x")).expect("another member");
    let third = make(&records, &held, &sentence("another"), &Json::Null).expect("made");
    assert_eq!(third.0, "claim/c3", "the number is not used again");

    undone(&mut records, "claim/c2", whole);
    assert_eq!(ids(&records), ["c1", "c2"]);
    assert_eq!(text_at(&shown(&records, &held, "c2"), &["sentence"]), "the theorem");
    edit(&records, &held, "c1", 1, &link).expect("a link to a claim that is there again");
}

/// A text that was taken back gives its revision to no other text: an edit made on it is refused, and names the present
/// revision, whatever was written in its place.
#[test]
fn a_text_that_was_taken_back_leaves_its_revision_to_no_other() {
    let held = Runs::default();
    let mut records = Records::new();
    let id = made(&mut records, &sentence("the first text"), &Json::Null);
    let first = records["claim/c1"].clone();
    edited(&mut records, &id, &sentence("the text that is taken back"));
    let gone = revision(&records, &id);
    undone(&mut records, "claim/c1", first);
    assert_eq!(text_at(&shown(&records, &held, &id), &["sentence"]), "the first text");
    assert_eq!(revision(&records, &id), 1, "the text of revision 1 is back, and so is its number");

    edited(&mut records, &id, &sentence("the text in its place"));
    let present = revision(&records, &id);
    assert_ne!(present, gone);
    let late = refused(edit(&records, &held, &id, gone, &sentence("made on the text that was taken back")));
    assert_eq!(late.code, code::REVISION_CHANGED);
    assert_eq!(late.detail, format!("c1 is at revision {present}; this edit was made at revision {gone}"));
    edit(&records, &held, &id, present, &sentence("the next")).expect("at the present revision");
}

/// An edit replaces the members it names and leaves every other one byte for byte.
#[test]
fn an_edit_changes_what_it_names_and_nothing_else() {
    let mut records = Records::new();
    let full = obj(&[
        ("sentence", t(SENTENCE)),
        ("assumes", texts(&["a", "b"])),
        ("tried", Json::List(vec![tried("by hand", Json::Null)])),
        ("pictures", Json::List(vec![picture("one")])),
        ("links", texts(&[&format!("research.obligation/{GROUP}")])),
    ]);
    let id = made(&mut records, &full, &file_origin("notes.txt"));
    let before = stored(&records, &id);
    edited(&mut records, &id, &obj(&[("assumes", texts(&["a"]))]));
    let expected = with(&with(&before, "assumes", texts(&["a"])), "revision", Json::Int(2));
    assert_eq!(stored(&records, &id), expected);
}

/// A claim's number is never used again: not after it was put away, not when its record is damaged or empty.
#[test]
fn a_number_is_never_used_again() {
    let mut records = Records::new();
    assert_eq!(made(&mut records, &sentence("one"), &Json::Null), "c1");
    assert_eq!(made(&mut records, &sentence("two"), &Json::Null), "c2");
    edited(&mut records, "c2", &obj(&[("away", Json::Bool(true))]));
    assert_eq!(made(&mut records, &sentence("three"), &Json::Null), "c3");
    records.insert("claim/c9".into(), WorkspaceRecord { version: 2, value: None });
    assert_eq!(made(&mut records, &sentence("ten"), &Json::Null), "c10", "a number counts, not a name's order");
    put(&mut records, ("claim/c11".into(), t("torn")));
    assert_eq!(made(&mut records, &sentence("twelve"), &Json::Null), "c12");
    for name in ["c013", "c+14", "c", "15", "c16x", "15/macro:some/record.json#"] {
        put(&mut records, (format!("claim/{name}"), t("no claim's name")));
    }
    assert_eq!(made(&mut records, &sentence("thirteen"), &Json::Null), "c13");
    put(&mut records, (format!("claim/c{LARGEST}"), t("the last number")));
    assert_eq!(
        refused(make(&records, &Runs::default(), &sentence("one too many"), &Json::Null)).code,
        code::HOST_EXHAUSTED
    );
}

// --------------------------------------------------------------------------------------------- 2. the verdict

/// A claim without a check is not checked, whatever runs there are.
#[test]
fn a_claim_without_a_check_is_not_checked() {
    let (held, _) = Runs::of(finished_run());
    let mut records = Records::new();
    let id = made(&mut records, &sentence(SENTENCE), &Json::Null);
    assert_eq!(verdict(&records, &held, &id), ("not_checked".into(), vec![]));
    assert_eq!(at(&shown(&records, &held, &id), &["checked"]), &Json::Null);
    assert_eq!(start_of(&records, &held, &id), Json::Null);
}

/// The verdict of a finished run is the checker's own word, with its scope and what the run was about.
#[test]
fn a_finished_run_made_for_the_sentence_gives_the_checkers_own_verdict() {
    let (held, run) = Runs::of(finished_run());
    let records = checked_by(&run);
    let shown = shown(&records, &held, "c1");
    let report = held.ran[&run].children()[0].report.clone().expect("a report");
    assert_eq!(report.verdict, Verdict::Pass);
    let own = c600_research::record::report_json(&report);
    assert_eq!(at(&shown, &["verdict", "kind"]), at(&own, &["verdict", "kind"]));
    assert_eq!(text_at(&shown, &["verdict", "scope"]), "on one instance");
    let ran = &held.ran[&run];
    let expected = obj(&[
        ("run", t(&run_name(&run))),
        ("started_by", t("solver")),
        ("input", obj(&[("level", t("labels")), ("digest", t(&ran.input().digest))])),
        (
            "checks",
            Json::List(vec![obj(&[
                ("at", t(&ran.children()[0].at)),
                ("checker", t(ran.children()[0].checker.id)),
                ("certificate", t(&ran.children()[0].certificate)),
                ("start", Json::Null),
            ])]),
        ),
    ]);
    assert_eq!(at(&shown, &["checked"]), &expected);
    assert_eq!(items(at(&shown, &["verdict", "lines"])), []);
    assert_eq!(start_of(&records, &held, "c1"), t("not read"), "it is about its certificate only");
}

/// A run whose checker read the pinned start names it; one whose checker read another start says nothing about the
/// run's input, so its claim is not checked.
#[test]
fn a_run_counts_only_for_the_start_its_checker_read() {
    let (kernel, word) = (loaded().kernel(), [44, -1000, 7]);
    let solved = kernel.solved();
    let labels = solved.labels().iter().map(|&label| Json::Int(i64::from(label))).collect();
    let start = canonical(&obj(&[("labels", Json::List(labels))]));
    let end = {
        let effect = kernel.effect(&kernel.word(&word.map(i64::from)).expect("legal letters")).expect("an effect");
        let mut labels = solved.labels().to_vec();
        for (&from, &to) in effect.source().iter().zip(effect.destination()) {
            labels[to as usize] = solved.labels()[from as usize];
        }
        kernel.state_from_labels(labels).expect("a state")
    };
    let replay = |to: &str| {
        let certificate = expansion(&word, 1, &word_sha(&word), Some((&start, solved.digest(), to)));
        Check::new(CheckerKind::Expansion, certificate, vec![("start", start.clone())])
    };
    let on = |digest: &str, checks: Vec<Check>| {
        let input = Pinned::stated("labels", digest, identity_json(&loaded().full_identity()));
        run_job(CheckJob { checks, input, budget: WIDE }, &Cancel::new())
    };

    let (held, run) = Runs::of(on(solved.digest(), vec![replay(end.digest())]));
    let records = checked_by(&run);
    assert_eq!(verdict(&records, &held, "c1"), ("pass".into(), vec![]));
    let page = shown(&records, &held, "c1");
    let first = &items(at(&page, &["checked", "checks"]))[0];
    assert_eq!(text_at(first, &["start"]), solved.digest());
    assert_eq!(start_of(&records, &held, "c1"), t("read"));

    // One check that read it does not speak for another that did not.
    let (held, run) = Runs::of(on(solved.digest(), vec![replay(end.digest()), short_check(&[1])]));
    let records = checked_by(&run);
    assert_eq!(verdict(&records, &held, "c1"), ("pass".into(), vec![]));
    assert_eq!(start_of(&records, &held, "c1"), t("not read"));

    // A failure is one check's: what the others read is nothing to it.
    let astray = || replay(solved.digest());
    for (checks, start) in [
        (vec![astray()], "read"),
        (vec![short_check(&[1]), astray()], "read"),
        (vec![replay(end.digest()), wrong_check(2)], "not read"),
    ] {
        let (held, run) = Runs::of(on(solved.digest(), checks));
        let records = checked_by(&run);
        assert_eq!(verdict(&records, &held, "c1"), ("fail".into(), vec![]));
        assert_eq!(start_of(&records, &held, "c1"), t(start));
    }

    let (held, run) = Runs::of(on(end.digest(), vec![replay(end.digest())]));
    let report = held.ran[&run].children()[0].report.clone().expect("a report");
    assert_eq!(report.verdict, Verdict::Pass, "the certificate replays from its own start");
    let line = "A check read a start state other than the run's input.";
    assert_eq!(verdict(&checked_by(&run), &held, "c1"), ("not_checked".into(), vec![line.into()]));
    assert_eq!(start_of(&checked_by(&run), &held, "c1"), Json::Null);
}

/// Every other state of a run in the model: failed, not applicable, cut off, not run, stopped by the solver, one check of
/// several without a report, and no check at all. None reads as a pass. A job that ends in an error is not among them:
/// today a job whose engine is missing writes no run record, so there is no run a claim could name.
#[test]
fn a_run_that_failed_was_stopped_or_did_not_finish_never_reads_as_passed() {
    let kernel_cost = |n| Budget { kernel_cost: n, ..WIDE };
    let not_applicable = || Check::new(CheckerKind::Macro, expansion(&[1], 1, &word_sha(&[1]), None), Vec::new());
    let mut capped = wrong_check(100);
    capped.cap = Some(kernel_cost(5));
    let stopped = {
        let cancel = Cancel::new();
        cancel.cancel();
        run_job(job(vec![short_check(&[1])], WIDE), &cancel)
    };
    let mut misstated = short_check(&[1]);
    misstated.stated = hex_of("other bytes");
    let states: Vec<(&str, CheckRun, &str, &[&str])> = vec![
        ("failed", ran(vec![wrong_check(2)], WIDE), "fail", &[]),
        ("one of two failed", ran(vec![short_check(&[1]), wrong_check(2)], WIDE), "fail", &[]),
        ("one capped, one failed", ran(vec![capped.clone(), wrong_check(2)], WIDE), "fail", &[]),
        ("not applicable", ran(vec![not_applicable()], WIDE), "not_applicable", &[]),
        ("one not applicable", ran(vec![short_check(&[1]), not_applicable()], WIDE), "not_applicable", &[]),
        ("cut off", ran(vec![short_check(&[1, 2]), wrong_check(100)], kernel_cost(9)), "cut_off", &["covered 9"]),
        ("cut off at once", ran(vec![short_check(&[1])], kernel_cost(0)), "not_checked", &["the check did not run"]),
        ("stopped", stopped, "not_checked", &["open: KN7:cancelled.by_user"]),
        (
            "one capped",
            ran(vec![short_check(&[1]), capped], WIDE),
            "not_checked",
            &[NO_REPORT, "code: KN7:budget.kernel_cost"],
        ),
        ("another certificate than stated", ran(vec![misstated], WIDE), "fail", &[]),
        ("no check", ran(vec![], WIDE), "not_checked", &["the check reached no report"]),
    ];
    for (state, run, kind, expected) in states {
        let (held, name) = Runs::of(run);
        let records = checked_by(&name);
        let (shown_kind, lines) = verdict(&records, &held, "c1");
        assert_eq!(shown_kind, kind, "{state}");
        assert_eq!(lines, expected, "{state}");
        let start = if kind == "fail" { t("not read") } else { Json::Null };
        assert_eq!(start_of(&records, &held, "c1"), start, "{state}");
        if expected.is_empty() {
            let report = held.ran[&name].children().iter().rev().find_map(|child| child.report.as_ref());
            let own = c600_research::record::report_json(report.expect("a report"));
            let page = shown(&records, &held, "c1");
            for (member, value) in match at(&own, &["verdict"]) {
                Json::Object(members) => members,
                other => panic!("not an object: {other:?}"),
            } {
                assert_eq!(at(&page, &["verdict", member]), value, "{state}: the checker's own {member}");
            }
        }
        let page = shown(&records, &held, "c1");
        let mut all = Vec::new();
        words(&without(&page, "record"), &mut all);
        assert!(all.iter().all(|word| word != "pass"), "{state}: {all:?}");
    }
}

/// A run that is not there, one that only a record of an earlier launch tells of, and one whose record does not read.
#[test]
fn a_run_that_is_not_there_never_reads_as_passed() {
    let (held, run) = Runs::of(finished_run());
    let records = checked_by(&run);
    let empty = Runs::default();
    assert_eq!(verdict(&records, &empty, "c1"), ("not_checked".into(), vec!["The run is not there.".into()]));
    assert_eq!(at(&shown(&records, &empty, "c1"), &["checked"]), &Json::Null);

    let recorded = Runs { recorded: vec![run.clone()], ..Runs::default() };
    let line = "The run is only a record of an earlier launch; it has to be reproduced first.";
    assert_eq!(verdict(&records, &recorded, "c1"), ("not_checked".into(), vec![line.into()]));

    let damaged = Runs { damaged: vec![run.clone()], ..Runs::default() };
    let line = "The run's record is there, but the run could not be read from it.";
    assert_eq!(verdict(&records, &damaged, "c1"), ("not_checked".into(), vec![line.into()]));

    assert_eq!(verdict(&records, &held, "c1").0, "pass");
}

/// A run passes the text that it was started for and no other: one that was started from the claim while it said something
/// else, or from no claim, or from another one, is not taken as its check, and a record that names one all the same is not
/// checked.
#[test]
fn a_run_that_was_not_started_for_the_text_is_no_check_of_it() {
    let (mut held, run) = Runs::of(finished_run());
    let mut records = Records::new();
    let id = made(&mut records, &sentence(SENTENCE), &Json::Null);
    let check = obj(&[("check", check_for(&records, &id, &run))]);
    let text = start(&records, &id, By::Script).expect("a claim that is there");
    assert_eq!(text.by, By::Script);
    assert_eq!((text.record.as_str(), t(&text.claims)), ("claim/c1", at(&check, &["check", "claims"]).clone()));
    assert_eq!(Start::read(&text.json()), Some(text));

    let mut attached = records.clone();
    edited_with(&mut attached, &held, &id, &check);
    assert_eq!(verdict(&attached, &held, &id), ("pass".into(), vec![]));
    for (started, expected) in [
        (Started::Before, "check: this run was started for another text of c1; start it again for the present one"),
        (
            Started::Elsewhere,
            "check: this run was not started from c1; a run that was started elsewhere can only be named among what was \
             tried",
        ),
    ] {
        held.started = Some(started);
        let refusal = refused(edit(&records, &held, &id, 1, &check));
        assert_eq!((refusal.code, refusal.detail.as_str()), (code::ARGUMENT_FORM, expected));
        let line = "The run was not started for this sentence.";
        assert_eq!(verdict(&attached, &held, &id), ("not_checked".into(), vec![line.into()]));
        let page = shown(&attached, &held, &id);
        for name in ["checked", "start", "started_by"] {
            assert_eq!(at(&page, &[name]), &Json::Null, "{name}");
        }
        // What the claim has already is no new check, and what was tried may be any run.
        edit(&attached, &held, &id, 2, &check).expect("no new check");
        let line = tried("elsewhere", t(&run_name(&run)));
        edit(&records, &held, &id, 1, &obj(&[("tried", Json::List(vec![line]))])).expect("it was tried");
    }
    assert_eq!(refused(start(&records, "c2", By::Solver)).code, code::NAMED_OBJECT_INVALID);
    put(&mut records, ("claim/c2".into(), t("torn")));
    assert_eq!(refused(start(&records, "c2", By::Solver)).code, code::PERSISTENCE_FORMAT);
}

/// Never: a verdict that hides who started its check. All the starts of a run count: from the claim and for its very text
/// the solver's own is the one that is said, wherever it stands among a script's, and a start for another text or from
/// another claim says nothing about this one.
#[test]
fn who_started_a_check_is_said_beside_its_verdict() {
    let one = |record: &str, claims: &str, by| Start { record: record.into(), claims: claims.into(), by };
    let (hand, script) = (one("claim/c1", "a", By::Solver), one("claim/c1", "a", By::Script));
    let (before, other) = (one("claim/c1", "b", By::Solver), one("claim/c2", "a", By::Solver));
    for (starts, expected) in [
        (vec![], Started::Elsewhere),
        (vec![&other], Started::Elsewhere),
        (vec![&before, &other], Started::Before),
        (vec![&script], Started::Here(By::Script)),
        (vec![&before, &script, &other], Started::Here(By::Script)),
        (vec![&script, &before], Started::Here(By::Script)),
        (vec![&hand], Started::Here(By::Solver)),
        (vec![&hand, &script], Started::Here(By::Solver)),
        (vec![&script, &hand, &script], Started::Here(By::Solver)),
    ] {
        assert_eq!(Started::of(starts.iter().copied(), "claim/c1", "a"), expected, "{starts:?}");
    }

    let (mut held, run) = Runs::of(finished_run());
    let mut records = Records::new();
    let id = made(&mut records, &sentence(SENTENCE), &Json::Null);
    assert_eq!(at(&shown(&records, &held, &id), &["started_by"]), &Json::Null, "no run yet");
    let check = check_for(&records, &id, &run);
    edited_with(&mut records, &held, &id, &obj(&[("check", check)]));
    for (by, word) in [(By::Solver, "solver"), (By::Script, "script")] {
        held.started = Some(Started::Here(by));
        assert_eq!(verdict(&records, &held, &id), ("pass".into(), vec![]));
        let (page, all) = (shown(&records, &held, &id), list(&records, &held));
        let places =
            [at(&page, &["started_by"]), at(&page, &["checked", "started_by"]), at(&items(&all)[0], &["started_by"])];
        assert_eq!(places, [&t(word); 3]);
    }
}

/// What a run's record says of its start is one claim by its number, one digest and who it was, and nothing else is one.
/// One that does not say who it was is not taken for the solver's.
#[test]
fn a_start_of_another_form_is_none() {
    let good = obj(&[("record", t("claim/c3")), ("claims", t(&hex_of("text"))), ("started_by", t("solver"))]);
    let hand = Start { record: "claim/c3".into(), claims: hex_of("text"), by: By::Solver };
    assert_eq!(Start::read(&good), Some(hand.clone()));
    let script = with(&good, "started_by", t("script"));
    assert_eq!(Start::read(&script), Some(Start { by: By::Script, ..hand }));
    for bad in [
        Json::Null,
        t("claim/c3"),
        obj(&[]),
        without(&good, "claims"),
        without(&good, "record"),
        without(&good, "started_by"),
        with(&good, "started_by", Json::Null),
        with(&good, "started_by", t("shell")),
        with(&good, "verdict", t("pass")),
        with(&good, "claims", t("text")),
        with(&good, "record", t("c3")),
        with(&good, "record", t("claim/c03")),
        with(&good, "record", t("claim/15/macro:a.json#")),
        with(&good, "record", t("research.claim/c3")),
    ] {
        assert_eq!(Start::read(&bad), None, "{bad:?}");
    }
}

/// A claim that took a value of a solve along is about the state of that moment. A run on another state decides nothing
/// for it, whatever it said there, and the lines give that; a claim from a file or by hand is about no state.
#[test]
fn a_run_on_another_state_decides_nothing_for_a_claim_of_a_solve() {
    let apart = "The check was made on another state than the claim's own.";
    let cut = |budget| ran(vec![short_check(&[1, 2]), wrong_check(100)], budget);
    for (kind, run, more) in [
        ("pass", &finished_run as &dyn Fn() -> CheckRun, vec![]),
        ("fail", &|| ran(vec![wrong_check(2)], WIDE), vec![]),
        ("cut_off", &|| cut(Budget { kernel_cost: 9, ..WIDE }), vec!["covered 9"]),
        ("not_checked", &|| ran(vec![], WIDE), vec!["the check reached no report"]),
    ] {
        let decided = matches!(kind, "pass" | "fail");
        let state = run().input().digest.clone();
        for (origin, elsewhere) in [
            (with(&solve_origin(), "state", t(&state)), false),
            (Json::Null, false),
            (file_origin("a.txt"), false),
            (solve_origin(), true),
        ] {
            let mut records = Records::new();
            let id = made(&mut records, &sentence(SENTENCE), &origin);
            let (held, name) = Runs::of(run());
            let check = check_for(&records, &id, &name);
            edited(&mut records, &id, &obj(&[("check", check)]));
            if elsewhere {
                let there = format!("there: {kind}");
                let lines = [apart, there.as_str()].into_iter().chain(more.clone()).map(str::to_owned).collect();
                assert_eq!(verdict(&records, &held, &id), ("not_checked".into(), lines));
                assert_eq!(start_of(&records, &held, &id), Json::Null);
            } else {
                let lines: Vec<String> = more.iter().map(|line| (*line).to_owned()).collect();
                assert_eq!(verdict(&records, &held, &id), (kind.into(), lines));
                assert_eq!(start_of(&records, &held, &id), if decided { t("not read") } else { Json::Null });
            }
            let page = shown(&records, &held, &id);
            assert_eq!(text_at(&page, &["checked", "input", "digest"]), state, "which state it was");
        }
    }
}

/// A check stands for the sentence and the assumptions it was made for: a change of either takes the verdict away with
/// a line that says why, and the old words bring it back.
#[test]
fn a_check_stands_for_the_very_sentence_and_assumptions_it_was_made_for() {
    let (held, run) = Runs::of(finished_run());
    let mut records = checked_by(&run);
    let passes = ("pass".to_owned(), true);
    let changed = ("not_checked".to_owned(), false);
    let now = |records: &Records| {
        let (kind, lines) = verdict(records, &held, "c1");
        let checked = at(&shown(records, &held, "c1"), &["checked"]) != &Json::Null;
        assert_eq!(start_of(records, &held, "c1") != Json::Null, checked);
        assert_eq!(lines == [CHANGED], !checked, "{lines:?}");
        (kind, checked)
    };
    assert_eq!(now(&records), passes);
    let digest = text_at(&shown(&records, &held, "c1"), &["claims"]).to_owned();
    assert_eq!(
        digest,
        text_at(&check_for(&records, "c1", &run), &["claims"]),
        "the page gives the digest to check for"
    );

    for (change, back) in [
        (sentence("N falls by two at every repair of this kind"), sentence(SENTENCE)),
        (sentence(&format!("{SENTENCE} ")), sentence(SENTENCE)),
        (obj(&[("assumes", texts(&["the cap is 4"]))]), obj(&[("assumes", texts(&["the cap is 3"]))])),
        (obj(&[("assumes", texts(&[]))]), obj(&[("assumes", texts(&["the cap is 3"]))])),
    ] {
        edited(&mut records, "c1", &change);
        assert_eq!(now(&records), changed);
        assert_ne!(text_at(&shown(&records, &held, "c1"), &["claims"]), digest);
        edited(&mut records, "c1", &back);
        assert_eq!(now(&records), passes);
    }
    edited(&mut records, "c1", &obj(&[("tried", Json::List(vec![tried("by hand", Json::Null)]))]));
    assert_eq!(now(&records), passes, "what was tried is no part of what was checked");
    edited(&mut records, "c1", &obj(&[("check", obj(&[("kind", t("none"))]))]));
    assert_eq!(verdict(&records, &held, "c1"), ("not_checked".into(), vec![]));
}

/// No run can have been made for a sentence that no record had yet: a new claim brings no check, and an edit does not
/// change the sentence or an assumption and bring a run for it at once.
#[test]
fn a_run_cannot_be_older_than_the_sentence_it_is_for() {
    let (held, run) = Runs::of(finished_run());
    let records = checked_by(&run);
    let check = check_for(&records, "c1", &run);
    let claim = obj(&[("sentence", t(SENTENCE)), ("assumes", texts(&["the cap is 3"])), ("check", check.clone())]);
    assert_eq!(refused(make(&records, &Runs::default(), &claim, &Json::Null)).code, code::ARGUMENT_FORM);
    let none = with(&claim, "check", obj(&[("kind", t("none"))]));
    make(&records, &Runs::default(), &none, &Json::Null).expect("no check yet");

    let mut records = Records::new();
    made(&mut records, &with(&sentence(SENTENCE), "assumes", texts(&["the cap is 3"])), &Json::Null);
    for change in [sentence("another sentence"), obj(&[("assumes", texts(&["another assumption"]))])] {
        let of_the_new = {
            let mut after = records.clone();
            edited(&mut after, "c1", &change);
            check_for(&after, "c1", &run)
        };
        for check in [&check, &of_the_new] {
            let both = with(&change, "check", check.clone());
            assert_eq!(refused(edit(&records, &Runs::default(), "c1", 1, &both)).code, code::ARGUMENT_FORM);
        }
    }
    let same = with(&sentence(SENTENCE), "check", check);
    edited(&mut records, "c1", &same);
    assert_eq!(verdict(&records, &held, "c1").0, "pass", "the sentence it has is no change");

    // A window that sends the whole text back sends the check the claim already has: it stays, and says it is old.
    let whole = |sentence: &str| {
        let claim = stored(&records, "c1");
        let text = ["assumes", "tried", "pictures", "check", "links"].map(|name| (name, at(&claim, &[name]).clone()));
        with(&obj(&text), "sentence", t(sentence))
    };
    let (new, old) = (whole("another sentence"), whole(SENTENCE));
    edited(&mut records, "c1", &new);
    assert_eq!(verdict(&records, &held, "c1"), ("not_checked".into(), vec![CHANGED.into()]));
    edited(&mut records, "c1", &old);
    assert_eq!(verdict(&records, &held, "c1").0, "pass");
}

/// A check is attached for the text the claim has at that moment, not for one that is written afterwards: a check that
/// names another text is refused, for the sentence and for the assumptions, and whichever way the text then goes.
#[test]
fn a_check_cannot_be_attached_ahead_for_a_text_written_afterwards() {
    let (held, run) = Runs::of(finished_run());
    let old = with(&sentence(SENTENCE), "assumes", texts(&["the cap is 3"]));
    for change in [sentence("another sentence"), obj(&[("assumes", texts(&["another assumption"]))])] {
        let back = Json::Object(match &change {
            Json::Object(members) => members.keys().map(|name| (name.clone(), at(&old, &[name]).clone())).collect(),
            other => panic!("not an object: {other:?}"),
        });
        let mut records = Records::new();
        let id = made(&mut records, &old, &Json::Null);
        let of_the_old = obj(&[("check", check_for(&records, &id, &run))]);
        let of_the_new = {
            let mut after = records.clone();
            edited(&mut after, &id, &change);
            obj(&[("check", check_for(&after, &id, &run))])
        };
        let ahead = |records: &Records, check: &Json| {
            let refusal = refused(edit(records, &Runs::default(), &id, revision(records, &id), check));
            assert_eq!(refusal.code, code::ARGUMENT_FORM);
            assert_eq!(refusal.detail, "check: its claims are not the digest of the claim's sentence and assumptions");
        };

        // Ahead of the text it is for: refused, and the text written afterwards has no check.
        ahead(&records, &of_the_new);
        edited(&mut records, &id, &change);
        assert_eq!(verdict(&records, &held, &id), ("not_checked".into(), vec![]));
        // The same the other way round: a check of the text that was there before is no check of this one.
        ahead(&records, &of_the_old);
        edited(&mut records, &id, &back);
        assert_eq!(verdict(&records, &held, &id), ("not_checked".into(), vec![]));

        // Attached to the text it is for, it goes away with the text and comes back with it, unchanged.
        edited(&mut records, &id, &of_the_old);
        assert_eq!(verdict(&records, &held, &id).0, "pass");
        for _ in 0..2 {
            edited(&mut records, &id, &change);
            assert_eq!(verdict(&records, &held, &id), ("not_checked".into(), vec![CHANGED.into()]));
            // The check the claim has is no new one, so sending it back is no attachment.
            edited(&mut records, &id, &of_the_old);
            assert_eq!(verdict(&records, &held, &id), ("not_checked".into(), vec![CHANGED.into()]));
            edited(&mut records, &id, &back);
            assert_eq!(verdict(&records, &held, &id).0, "pass");
        }

        // Taken off while the other text stands, it is not put on again before its own text is back.
        edited(&mut records, &id, &change);
        edited(&mut records, &id, &obj(&[("check", obj(&[("kind", t("none"))]))]));
        ahead(&records, &of_the_old);
        edited(&mut records, &id, &of_the_new);
        assert_eq!(verdict(&records, &held, &id).0, "pass");
        ahead(&records, &of_the_old);
        edited(&mut records, &id, &back);
        assert_eq!(verdict(&records, &held, &id), ("not_checked".into(), vec![CHANGED.into()]));
    }
}

/// A check that names no text of the claim at all is refused too, and one whose run alone is another is held to the same.
#[test]
fn a_check_with_the_digest_of_no_text_is_refused() {
    let (_, run) = Runs::of(finished_run());
    let records = checked_by(&run);
    let check = check_for(&records, "c1", &run);
    for wrong in [
        with(&check, "claims", t(&hex_of("no text"))),
        with(&with(&check, "claims", t(&hex_of("no text"))), "run", t(&run_name(&hex_of("another run")))),
    ] {
        assert_eq!(
            refused(edit(&records, &Runs::default(), "c1", 2, &obj(&[("check", wrong)]))).code,
            code::ARGUMENT_FORM
        );
    }
    let other = with(&check, "run", t(&run_name(&hex_of("another run"))));
    edit(&records, &Runs::default(), "c1", 2, &obj(&[("check", other)]))
        .expect("another run for the text that is there");
}

// ----------------------------------------------------------------------------- 3. what an edit cannot reach

/// `origin` is written once, a verdict is never given, and no member beyond the record's own is taken.
#[test]
fn an_edit_with_an_origin_a_verdict_or_an_unknown_member_is_refused() {
    let mut records = Records::new();
    let id = made(&mut records, &sentence(SENTENCE), &solve_origin());
    let before = stored(&records, &id);
    let own = obj(&[
        ("origin", solve_origin()),
        ("verdict", obj(&[("kind", t("pass"))])),
        ("format", t("research-claim-1")),
        ("revision", Json::Int(7)),
        ("id", t("c7")),
        ("claims", t(&hex_of("claims"))),
        ("Sentence", t("x")),
        ("", t("x")),
    ]);
    let Json::Object(members) = own else { unreachable!() };
    for (name, value) in members.into_iter().chain([("origin".to_owned(), Json::Null)]) {
        let alone = Json::Object(BTreeMap::from([(name.clone(), value.clone())]));
        assert_eq!(refused(edit(&records, &Runs::default(), &id, 1, &alone)).code, code::ARGUMENT_FORM, "{name}");
        let beside = with(&sentence("a new sentence"), &name, value.clone());
        assert_eq!(
            refused(edit(&records, &Runs::default(), &id, 1, &beside)).code,
            code::ARGUMENT_FORM,
            "{name} beside a sentence"
        );
        let new = with(&sentence("a new claim"), &name, value);
        assert_eq!(
            refused(make(&records, &Runs::default(), &new, &Json::Null)).code,
            code::ARGUMENT_FORM,
            "{name} in a new claim"
        );
    }
    for form in [obj(&[]), Json::Null, t("x"), texts(&["sentence"])] {
        assert_eq!(refused(edit(&records, &Runs::default(), &id, 1, &form)).code, code::ARGUMENT_FORM, "{form:?}");
    }
    assert_eq!(stored(&records, &id), before);
    assert_eq!(refused(edit(&records, &Runs::default(), "c2", 1, &sentence("x"))).code, code::NAMED_OBJECT_INVALID);
    assert_eq!(refused(page(&records, &Runs::default(), "c2")).code, code::NAMED_OBJECT_INVALID);
}

/// Whatever is edited, the origin stays as it was written, for each kind of origin.
#[test]
fn no_edit_reaches_the_origin() {
    let nothing_taken = with(&solve_origin(), "picture", Json::Null);
    for origin in [Json::Null, file_origin("N at step 1204.txt"), solve_origin(), nothing_taken] {
        let mut records = Records::new();
        let id = made(&mut records, &sentence(SENTENCE), &origin);
        for change in [
            obj(&[("check", check_for(&records, &id, &hex_of("run")))]),
            sentence("another"),
            obj(&[("assumes", texts(&["a"]))]),
            obj(&[("tried", Json::List(vec![tried("b", Json::Null)]))]),
            obj(&[("pictures", Json::List(vec![picture("c")]))]),
            obj(&[("links", texts(&["c1"]))]),
            obj(&[("away", Json::Bool(true))]),
            obj(&[("away", Json::Bool(false))]),
        ] {
            edited(&mut records, &id, &change);
            assert_eq!(at(&stored(&records, &id), &["origin"]), &origin);
        }
    }
}

// -------------------------------------------------------------------------------------------------- 4. limits

/// `n` characters of four bytes each.
fn wide(n: usize) -> String {
    "𝔸".repeat(n)
}

/// Every limit at its value and one above. A text over its limit is refused, never cut.
#[test]
fn every_limit_holds_at_its_value_and_refuses_one_above() {
    let mut records = Records::new();
    let id = made(&mut records, &sentence(SENTENCE), &Json::Null);
    let many = |n: usize, item: Json| Json::List(vec![item; n]);
    let link = |group: &str| t(&format!("research.obligation/{group}"));
    let cases: Vec<(&str, Json, Json)> = vec![
        ("sentence", t(&wide(500)), t(&wide(501))),
        ("sentence", t("x"), t("")),
        ("assumes", many(32, t("a")), many(33, t("a"))),
        ("assumes", texts(&[&wide(500)]), texts(&[&wide(501)])),
        ("assumes", texts(&["a"]), texts(&[""])),
        ("tried", many(32, tried("a", Json::Null)), many(33, tried("a", Json::Null))),
        ("tried", many(1, tried(&wide(500), Json::Null)), many(1, tried(&wide(501), Json::Null))),
        ("pictures", many(16, picture("a")), many(17, picture("a"))),
        ("pictures", many(1, picture(&wide(500))), many(1, picture(&wide(501)))),
        ("links", many(64, t("c1")), many(65, t("c1"))),
        ("links", many(1, link(&wide(500))), many(1, link(&wide(501)))),
    ];
    for (name, whole, over) in cases {
        let before = stored(&records, &id);
        let refusal = refused(edit(&records, &AnyGroup, &id, revision(&records, &id), &obj(&[(name, over.clone())])));
        assert_eq!(refusal.code, code::ARGUMENT_FORM);
        assert!(refusal.detail.starts_with(&format!("{name}: ")), "{}", refusal.detail);
        assert_eq!(stored(&records, &id), before);
        if name != "links" {
            let new = with(&sentence(SENTENCE), name, over);
            assert_eq!(refused(make(&records, &Runs::default(), &new, &Json::Null)).code, code::ARGUMENT_FORM);
        }
        edited_with(&mut records, &AnyGroup, &id, &obj(&[(name, whole.clone())]));
        assert_eq!(at(&stored(&records, &id), &[name]), &whole, "nothing was cut");
    }
}

/// The whole record's limit: 256 KiB of the text the store keeps.
#[test]
fn a_claim_of_256_kib_is_taken_and_one_byte_more_is_refused() {
    let mut records = Records::new();
    let id = made(&mut records, &sentence(SENTENCE), &Json::Null);
    let link = |group: &str| t(&format!("research.obligation/{group}"));
    let full = obj(&[
        ("sentence", t(&wide(500))),
        ("assumes", Json::List(vec![t(&wide(500)); 32])),
        ("tried", Json::List(vec![tried(&wide(500), t(&run_name(&hex_of("run")))); 32])),
        ("pictures", Json::List(vec![picture(&wide(500)); 16])),
    ]);
    edited_with(&mut records, &AnyGroup, &id, &full);
    let room = 256 * 1024 - text_of(&stored(&records, &id)).len();
    // Links of 500 wide characters, then one of single bytes that fills what is left to the last byte.
    let one = text_of(&link(&wide(500))).len() + 1;
    let mut links = vec![link(&wide(500)); room / one - 1];
    let left = room - links.len() * one;
    let (half, prefix) = (left / 2, text_of(&link("")).len());
    for part in [half, left - half - 1] {
        let bytes = part - prefix;
        links.push(link(&format!("{}{}", "a".repeat(bytes % 4), wide(bytes / 4))));
    }
    let whole = Json::List(links.clone());
    let write = edit(&records, &AnyGroup, &id, 2, &obj(&[("links", whole.clone())])).expect("at the limit");
    assert_eq!(text_of(&write.1).len(), 256 * 1024);
    let last = links.pop().and_then(|link| link.as_text().map(|text| format!("{text}b"))).expect("a link");
    links.push(t(&last));
    let refusal = refused(edit(&records, &AnyGroup, &id, 2, &obj(&[("links", Json::List(links))])));
    assert_eq!(
        (refusal.code, refusal.detail.as_str()),
        (code::ARGUMENT_FORM, "the claim has 262145 bytes, more than 262144")
    );
    put(&mut records, write);
    assert_eq!(at(&stored(&records, &id), &["links"]), &whole);
    assert_eq!(text_at(&shown(&records, &Runs::default(), &id), &["state"]), "there");
}

/// One line each: no control character, no line break of any kind, no text of blanks.
#[test]
fn control_characters_and_blank_texts_are_refused_everywhere() {
    let mut records = Records::new();
    let id = made(&mut records, &sentence(SENTENCE), &Json::Null);
    type Place = fn(&str) -> Json;
    let places: Vec<(&str, Place)> = vec![
        ("sentence", |text| t(text)),
        ("assumes", |text| texts(&["a", text])),
        ("tried", |text| Json::List(vec![tried(text, Json::Null)])),
        ("pictures", |text| Json::List(vec![picture(text)])),
    ];
    let bad = [
        "a\nb",
        "a\rb",
        "a\tb",
        "a\0b",
        "a\u{7f}b",
        "a\u{85}b",
        "a\u{2028}b",
        "a\u{2029}b",
        "\u{1b}[31ma",
        " ",
        "     ",
        "\u{a0}\u{3000}\u{2003}",
        "\u{200b}",
        "\u{feff}\u{2060}",
        "\u{2800}",
    ];
    for (name, place) in places {
        for text in bad {
            let error = refused(edit(&records, &Runs::default(), &id, 1, &obj(&[(name, place(text))])));
            assert_eq!(error.code, code::ARGUMENT_FORM, "{name} {text:?}");
            assert!(!error.detail.chars().any(char::is_control), "the refusal repeats nothing: {:?}", error.detail);
        }
        let spaced = "  two  blanks, kept as typed  ";
        let write =
            edit(&records, &Runs::default(), &id, 1, &obj(&[(name, place(spaced))])).expect("blanks beside words");
        assert_eq!(at(&write.1, &[name]), &place(spaced), "no text is trimmed");
    }
    for text in bad {
        let origin = with(&solve_origin(), "value", t(text));
        assert_eq!(
            refused(make(&records, &Runs::default(), &sentence("x"), &origin)).code,
            code::ARGUMENT_FORM,
            "{text:?}"
        );
        assert_eq!(
            refused(make(&records, &Runs::default(), &sentence("x"), &file_origin(text))).code,
            code::ARGUMENT_FORM,
            "{text:?}"
        );
    }
}

/// The form of every member: its type, its exact members, its digests and its references.
#[test]
fn a_member_of_another_form_is_refused() {
    let mut records = Records::new();
    let id = made(&mut records, &sentence(SENTENCE), &Json::Null);
    let digest = hex_of("a run");
    let (upper, short) = (digest.to_uppercase(), &digest[..63]);
    let run = |name: &str| Json::List(vec![tried("a", t(name))]);
    let check = |run: &str, claims: &str| obj(&[("kind", t("run")), ("run", t(run)), ("claims", t(claims))]);
    let whole = check(&run_name(&digest), &digest);
    let cases: Vec<(&str, Json)> = vec![
        ("sentence", Json::Null),
        ("sentence", Json::Int(14)),
        ("assumes", t("a")),
        ("assumes", Json::List(vec![Json::Int(1)])),
        ("tried", texts(&["a"])),
        ("tried", Json::List(vec![obj(&[("text", t("a"))])])),
        ("tried", Json::List(vec![with(&tried("a", Json::Null), "verdict", t("pass"))])),
        ("tried", run(&digest)),
        ("tried", run(&run_name(&upper))),
        ("tried", run(&run_name(short))),
        ("tried", run(&format!("research.record/{digest}"))),
        ("pictures", Json::List(vec![obj(&[("digest", t(&digest))])])),
        ("pictures", Json::List(vec![with(&picture("a"), "digest", t(short))])),
        ("pictures", Json::List(vec![with(&picture("a"), "path", t("a.png"))])),
        ("check", Json::Null),
        ("check", obj(&[("kind", t("pass"))])),
        ("check", obj(&[("kind", t("none")), ("run", t(&run_name(&digest)))])),
        ("check", without(&whole, "claims")),
        ("check", without(&whole, "run")),
        ("check", with(&whole, "verdict", t("pass"))),
        ("check", with(&whole, "kind", t("none"))),
        ("check", check(&digest, &digest)),
        ("check", check(&run_name(&digest), &upper)),
        ("links", texts(&["c01"])),
        ("links", texts(&["c0"])),
        ("links", texts(&["research.obligation/"])),
        ("links", texts(&[&run_name(&digest)])),
        ("links", texts(&["macro/a"])),
        ("links", texts(&["layer/notes"])),
        ("links", texts(&["set/a"])),
        ("links", texts(&["https://example.org/a"])),
        ("away", Json::Int(1)),
        ("away", Json::Null),
    ];
    for (name, value) in cases {
        let refusal = refused(edit(&records, &Runs::default(), &id, 1, &obj(&[(name, value.clone())])));
        assert_eq!(refusal.code, code::ARGUMENT_FORM, "{name} {value:?}");
        assert!(refusal.detail.starts_with(&format!("{name}: ")), "{}", refusal.detail);
    }
    let solve = solve_origin();
    let origins = vec![
        t("solve"),
        obj(&[]),
        with(&solve, "from", t("elsewhere")),
        with(&solve, "word", Json::List(vec![Json::Int(3)])),
        with(&solve, "state", Json::Null),
        with(&solve, "state", t(short)),
        with(&solve, "turns", Json::Int(-1)),
        with(&solve, "turns", Json::Int(LARGEST + 1)),
        with(&solve, "step", t("1204")),
        with(&solve, "jumble", Json::Null),
        with(&solve, "picture", t("window.png")),
        with(&solve, "taken", Json::Null),
        with(&solve, "value", t(&wide(501))),
        without(&solve, "picture"),
        with(&file_origin("a.txt"), "digest", Json::Null),
        with(&file_origin("a.txt"), "path", t("a.txt")),
        without(&file_origin("a.txt"), "digest"),
    ];
    for origin in origins {
        let refusal = refused(make(&records, &Runs::default(), &sentence("x"), &origin));
        assert_eq!(refusal.code, code::ARGUMENT_FORM, "{origin:?}");
        assert!(refusal.detail.starts_with("origin: "), "{}", refusal.detail);
    }
    for (name, value) in [("turns", Json::Int(LARGEST)), ("turns", Json::Int(0)), ("value", t(&wide(500)))] {
        make(&records, &Runs::default(), &sentence("x"), &with(&solve, name, value)).expect("at the limit");
    }
    for claim in [obj(&[]), Json::Null, t(SENTENCE), obj(&[("assumes", texts(&["a"]))])] {
        assert_eq!(
            refused(make(&records, &Runs::default(), &claim, &Json::Null)).code,
            code::ARGUMENT_FORM,
            "{claim:?}"
        );
    }
}

// ------------------------------------------------------------------------------------------ a path of the disk

/// No path of the solver's disk comes into a record where a machine puts the text: a file is named by its bare name, and
/// the value a claim starts from has no path.
#[test]
fn an_origin_has_no_path_of_the_disk() {
    let records = Records::new();
    for name in [
        "C:\\Users\\someone\\notes.txt",
        "C:notes.txt",
        "/home/someone/notes.txt",
        "notes/a.txt",
        "notes\\a.txt",
        "\\\\server\\share\\a.txt",
        "..",
        ".",
        "",
        &"a".repeat(256),
    ] {
        let refusal = refused(make(&records, &Runs::default(), &sentence("x"), &file_origin(name)));
        assert_eq!(refusal.code, code::ARGUMENT_FORM, "{name}");
        assert!(!refusal.detail.contains("someone"), "the refusal does not repeat the path: {}", refusal.detail);
    }
    for name in ["notes.txt", "N at step 1204.png", "…", &"a".repeat(255)] {
        make(&records, &Runs::default(), &sentence("x"), &file_origin(name)).expect("a bare name");
    }
    for path in [
        "C:\\Users\\someone\\a.txt",
        "see d:/work/a.txt",
        "(C:\\a.txt)",
        "\\\\server\\share\\a.txt",
        "file:///home/someone/a.txt",
        "FILE:/a.txt",
        "/home/someone/a.txt",
        "see /tmp/a.txt",
        "\"/Users/someone/a.txt\"",
        "~/a.txt",
        "in ~/Documents",
    ] {
        for origin in [with(&solve_origin(), "value", t(path)), file_origin(path)] {
            let refusal = refused(make(&records, &Runs::default(), &sentence("x"), &origin));
            assert_eq!(refusal.code, code::ARGUMENT_FORM, "{path}");
            assert!(!refusal.detail.contains("someone"), "{}", refusal.detail);
        }
    }
    for value in ["N = 14", "N/2 and/or 3/4 of the turns", "x / y / z", "the ratio 1:2", "a \\ b"] {
        let origin = with(&solve_origin(), "value", t(value));
        make(&records, &Runs::default(), &sentence("x"), &origin).unwrap_or_else(|error| panic!("{value}: {error:?}"));
    }
}

/// What the solver writes is mathematics and is taken as typed, however much of it looks like a path: in the sentence,
/// an assumption, an attempt and a caption, of a new claim and of an edited one.
#[test]
fn what_the_solver_writes_is_never_taken_for_a_path() {
    let held = Runs::default();
    for text in [
        r"f:\mathbb{R}\to\mathbb{R}",
        r"g:\{0,1\}",
        "(a+b)/2/3",
        "N/2 and/or 3/4 of the turns",
        "f:X → Y, a ~ b, x / y / z",
        r"A \ B, then \\ a new row",
        r"\\alpha\beta, ~/2, /G/H/",
        "https://example.org/a/b",
        "see research/jumbling/README.md, section 3",
    ] {
        let claim = obj(&[
            ("sentence", t(text)),
            ("assumes", texts(&[text])),
            ("tried", Json::List(vec![tried(text, Json::Null)])),
            ("pictures", Json::List(vec![picture(text)])),
        ]);
        let mut records = Records::new();
        let write = make(&records, &held, &claim, &Json::Null);
        put(&mut records, write.unwrap_or_else(|error| panic!("{text}: {error:?}")));
        made(&mut records, &sentence(SENTENCE), &Json::Null);
        for (name, member) in members(&claim) {
            let change = obj(&[(name, member.clone())]);
            let at_revision = revision(&records, "c2");
            let write = edit(&records, &held, "c2", at_revision, &change);
            put(&mut records, write.unwrap_or_else(|error| panic!("{name} {text}: {error:?}")));
        }
        for id in ["c1", "c2"] {
            let page = shown(&records, &held, id);
            assert_eq!(text_at(&page, &["state"]), "there", "{text}");
            for (name, member) in members(&claim) {
                assert_eq!(at(&page, &["record", name]), member, "as typed");
            }
        }
    }
}

// ------------------------------------------------------------------------------------- putting away and links

/// A claim is never deleted: put away, it is still listed, its page opens, and what links to it says so.
#[test]
fn a_claim_put_away_stays_listed_and_every_link_says_what_it_leads_to() {
    let mut records = Records::new();
    let first = made(&mut records, &sentence("the lemma"), &Json::Null);
    let torn = made(&mut records, &sentence("to be torn"), &Json::Null);
    let gone = made(&mut records, &sentence("to be lost"), &Json::Null);
    let links = ["c1", "c2", "c3", &format!("research.obligation/{GROUP}"), "research.obligation/19/not:there.json#"];
    let theorem = with(&sentence("the theorem"), "links", texts(&links));
    let write = make(&records, &AnyGroup, &theorem, &Json::Null).expect("every link leads somewhere yet");
    put(&mut records, write);
    let id = "c4".to_owned();
    edited(&mut records, &first, &obj(&[("away", Json::Bool(true))]));
    put(&mut records, (format!("claim/{torn}"), t("torn")));
    records.remove(&format!("claim/{gone}"));

    let held = Runs::default();
    let states: Vec<(String, String)> = items(at(&shown(&records, &held, &id), &["links"]))
        .iter()
        .map(|link| (text_at(link, &["link"]).to_owned(), text_at(link, &["state"]).to_owned()))
        .collect();
    let expected = ["put_away", "damaged", "missing", "there", "missing"];
    assert_eq!(states, links.iter().zip(expected).map(|(l, s)| ((*l).to_owned(), s.to_owned())).collect::<Vec<_>>());

    let listed = list(&records, &held);
    let rows: Vec<(&str, &str)> =
        items(&listed).iter().map(|row| (text_at(row, &["id"]), text_at(row, &["state"]))).collect();
    assert_eq!(rows, [("c1", "put_away"), ("c2", "damaged"), ("c4", "there")]);
    assert_eq!(text_at(&items(&listed)[0], &["sentence"]), "the lemma");
    assert_eq!(text_at(&shown(&records, &held, &first), &["state"]), "put_away");

    edited(&mut records, &first, &obj(&[("away", Json::Bool(false))]));
    assert_eq!(text_at(&shown(&records, &held, &first), &["state"]), "there");
    assert!(stored(&records, &first).get("away").is_none(), "a claim that is there has only the brief's members");
}

/// A link to a claim that is not there is refused when it is written: its number would come to name another claim.
#[test]
fn a_link_to_a_claim_that_is_not_there_yet_is_refused() {
    let mut records = Records::new();
    let new = with(&sentence("x"), "links", texts(&["c1"]));
    assert_eq!(refused(make(&records, &Runs::default(), &new, &Json::Null)).detail, "links: c1 is not there");
    let id = made(&mut records, &sentence("x"), &Json::Null);
    assert_eq!(
        refused(edit(&records, &Runs::default(), &id, 1, &obj(&[("links", texts(&["c2"]))]))).code,
        code::ARGUMENT_FORM
    );
    made(&mut records, &sentence("y"), &Json::Null);
    edited(&mut records, &id, &obj(&[("links", texts(&["c2"]))]));
    records.remove("claim/c2");
    edited(&mut records, &id, &sentence("an edit of another member stays possible"));
    edited(&mut records, &id, &with(&sentence("and so does one with the links it has"), "links", texts(&["c2"])));
    assert_eq!(
        refused(edit(&records, &Runs::default(), &id, 4, &obj(&[("links", texts(&["c2", "c3"]))]))).detail,
        "links: c3 is not there"
    );
}

/// Each of the 510 claim groups the program ships can be linked to, whatever its name looks like, and the page finds it.
#[test]
fn every_shipped_claim_group_can_be_linked_to() {
    let held = Shipped(Bindings::edition_1());
    let names: Vec<String> = held.0.rows().iter().map(|row| format!("research.obligation/{}", row.group)).collect();
    assert_eq!(names.len(), 510);
    let mut records = Records::new();
    let mut found = 0;
    for names in names.chunks(64) {
        let links = texts(&names.iter().map(String::as_str).collect::<Vec<_>>());
        let id = made(&mut records, &sentence(SENTENCE), &Json::Null);
        edited_with(&mut records, &held, &id, &obj(&[("links", links.clone())]));
        assert_eq!(at(&stored(&records, &id), &["links"]), &links);
        let new = with(&sentence(SENTENCE), "links", links);
        assert!(make(&records, &held, &new, &Json::Null).is_ok(), "a new claim takes the same links");
        let page = shown(&records, &held, &id);
        found += items(at(&page, &["links"])).iter().filter(|link| text_at(link, &["state"]) == "there").count();
    }
    assert_eq!(found, 510);
}

/// A new link to an obligation of no claim group is refused, however near its name is; one the claim has stays when the
/// group is gone, and the page says that it leads nowhere.
#[test]
fn a_link_to_no_claim_group_is_refused_and_one_that_is_there_stays() {
    let held = Shipped(Bindings::edition_1());
    let group = held.0.rows()[0].group.clone();
    let mut records = Records::new();
    let id = made(&mut records, &sentence(SENTENCE), &Json::Null);
    let link = |group: &str| format!("research.obligation/{group}");
    let near = [format!("{group} "), format!("{group}x"), group.to_uppercase(), group[..group.len() - 1].to_owned()];
    for name in near.iter().map(String::as_str).chain(["C:\\Users\\someone\\a.txt", "19/not:there.json#"]) {
        let links = obj(&[("links", texts(&[&link(&group), &link(name)]))]);
        let refusal = refused(edit(&records, &held, &id, 1, &links));
        assert_eq!(refusal.code, code::ARGUMENT_FORM, "{name}");
        assert_eq!(refusal.detail, "links: entry 2 leads to no claim group that is there");
        let new = with(&sentence("x"), "links", texts(&[&link(name)]));
        let refusal = refused(make(&records, &held, &new, &Json::Null));
        assert_eq!(refusal.detail, "links: entry 1 leads to no claim group that is there", "{name}");
    }
    for name in ["", " ", "a\nb", &wide(501)] {
        let links = obj(&[("links", texts(&[&link(name)]))]);
        assert_eq!(refused(edit(&records, &AnyGroup, &id, 1, &links)).code, code::ARGUMENT_FORM, "{name:?}");
    }

    edited_with(&mut records, &held, &id, &obj(&[("links", texts(&[&link(&group)]))]));
    let gone = Runs::default();
    let page = shown(&records, &gone, &id);
    assert_eq!(text_at(&items(at(&page, &["links"]))[0], &["state"]), "missing");
    edited_with(&mut records, &gone, &id, &with(&sentence("another"), "links", texts(&[&link(&group), &link(GROUP)])));
    let states =
        |page: &Json| items(at(page, &["links"])).iter().map(|l| text_at(l, &["state"]).to_owned()).collect::<Vec<_>>();
    assert_eq!(states(&shown(&records, &gone, &id)), ["missing", "there"]);
}

/// What was tried names its runs, and the page says of each whether it is there.
#[test]
fn a_run_that_was_tried_says_whether_it_is_there() {
    let (mut held, run) = Runs::of(finished_run());
    held.damaged.push(hex_of("torn"));
    let mut records = Records::new();
    let lines = vec![
        tried("a", t(&run_name(&run))),
        tried("b", t(&run_name(&hex_of("no run")))),
        tried("c", Json::Null),
        tried("d", t(&run_name(&hex_of("torn")))),
    ];
    let id = made(&mut records, &with(&sentence("x"), "tried", Json::List(lines)), &Json::Null);
    let page = shown(&records, &held, &id);
    assert_eq!(at(&page, &["tried"]), &Json::List(vec![t("there"), t("missing"), Json::Null, t("damaged")]));
}

/// A page says of each picture whether its file is there, in the order of the record's pictures, and the same of the one
/// that the origin took along. A picture that is missing takes nothing else of the claim away.
#[test]
fn a_page_says_of_each_picture_whether_it_is_there() {
    let shot = |tag: &str| obj(&[("digest", t(&hex_of(tag))), ("caption", t(tag))]);
    let mut records = Records::new();
    let pictures = Json::List(["a", "b", "c", "a"].map(shot).to_vec());
    let id = made(&mut records, &with(&sentence("x"), "pictures", pictures), &solve_origin());
    let bare = made(&mut records, &sentence("y"), &file_origin("a.txt"));
    let mut held = Runs { pictures: vec![hex_of("a"), hex_of("c")], ..Runs::default() };
    let page = shown(&records, &held, &id);
    assert_eq!(at(&page, &["pictures"]), &texts(&["there", "missing", "there", "there"]));
    assert_eq!(at(&page, &["origin_picture"]), &t("missing"));
    assert_eq!((text_at(&page, &["state"]), at(&page, &["reason"])), ("there", &Json::Null));
    held.pictures.push(hex_of("picture"));
    assert_eq!(at(&shown(&records, &held, &id), &["origin_picture"]), &t("there"));
    let page = shown(&records, &held, &bare);
    assert_eq!((at(&page, &["pictures"]), at(&page, &["origin_picture"])), (&texts(&[]), &Json::Null));
}

// ------------------------------------------------------------------------------------------ 5. damaged records

/// A torn or damaged record says so on its page and in the list, cannot be edited, and hides no other claim. A name of
/// the shipped claim groups (`research.claim/`) is none of the solver's claims, and a record without a value, which an
/// undo leaves, is no claim at all.
#[test]
fn a_damaged_claim_says_so_and_the_others_still_list() {
    let (held, run) = Runs::of(finished_run());
    let mut records = checked_by(&run);
    let good = stored(&records, "c1");
    made(&mut records, &sentence("the last"), &Json::Null);
    let claims = check_for(&records, "c1", &run);
    let damages: Vec<(&str, Json)> = vec![
        ("no object", t("{\"format\":\"research-claim-1\",\"sen")),
        ("no member", without(&good, "assumes")),
        ("one member more", with(&good, "note", t("x"))),
        ("members more", with(&with(&good, "zeta", t("x")), "alpha\nC:\\Users\\someone", t("x"))),
        ("a verdict typed into it", with(&good, "verdict", obj(&[("kind", t("pass"))]))),
        ("another format", with(&good, "format", t("research-claim-2"))),
        ("a sentence over its limit", with(&good, "sentence", t(&wide(501)))),
        ("a check of another form", with(&good, "check", with(&claims, "verdict", t("pass")))),
        ("revision 0", with(&good, "revision", Json::Int(0))),
        ("a word in its origin", with(&good, "origin", Json::List(vec![Json::Int(3)]))),
        ("over 256 KiB", with(&good, "sentence", t(&"a".repeat(262_144)))),
        ("a path", with(&good, "origin", with(&solve_origin(), "value", t("C:\\Users\\someone\\a.txt")))),
    ];
    let count = damages.len();
    for (index, (what, payload)) in damages.into_iter().enumerate() {
        let id = format!("c{}", index + 3);
        put(&mut records, (format!("claim/{id}"), payload));
        let page = shown(&records, &held, &id);
        assert_eq!(text_at(&page, &["state"]), "damaged", "{what}");
        let reason = text_at(&page, &["reason"]);
        assert!(!reason.is_empty() && !reason.contains("someone") && reason.len() < 200, "{what}: {reason}");
        for name in ["record", "claims", "checked", "links", "tried", "pictures", "origin_picture"] {
            assert_eq!(at(&page, &[name]), &Json::Null, "{what}: {name}");
        }
        assert_eq!(text_at(&page, &["verdict", "kind"]), "not_checked", "{what}");
        assert_eq!(start_of(&records, &held, &id), Json::Null, "{what}");
        let refusal = refused(edit(&records, &Runs::default(), &id, 2, &sentence("x")));
        assert_eq!(refusal.code, code::PERSISTENCE_FORMAT, "{what}");
        assert!(refusal.detail.contains(reason), "{what}: {}", refusal.detail);
    }
    records.insert(format!("claim/c{}", count + 3), WorkspaceRecord { version: 2, value: None });
    put(&mut records, ("claim/15/macro:a.json#".into(), good.clone()));
    put(&mut records, (format!("research.claim/{GROUP}"), good.clone()));
    put(&mut records, ("research.claim/c1".into(), good.clone()));
    put(&mut records, ("research.runs".into(), t("another record")));

    let listed = list(&records, &held);
    let rows = items(&listed);
    assert_eq!(rows.len(), count + 3);
    assert_eq!(text_at(&rows[0], &["sentence"]), SENTENCE);
    assert_eq!(text_at(&rows[0], &["verdict", "kind"]), "pass");
    assert_eq!(text_at(&rows[1], &["sentence"]), "the last");
    for (index, row) in rows[2..count + 2].iter().enumerate() {
        assert_eq!(text_at(row, &["id"]), format!("c{}", index + 3), "in the order of their numbers");
        assert_eq!((text_at(row, &["state"]), at(row, &["sentence"])), ("damaged", &Json::Null));
        assert!(!text_at(row, &["reason"]).is_empty());
    }
    let last = &rows[count + 2];
    assert_eq!((text_at(last, &["id"]), text_at(last, &["state"])), ("15/macro:a.json#", "damaged"));
}

/// The reason names the member that no claim of this build has, so that the solver sees that a newer program may have
/// written the record. A name that is no plain word is not repeated.
#[test]
fn a_member_that_this_build_does_not_know_is_named() {
    let mut records = Records::new();
    let id = made(&mut records, &sentence(SENTENCE), &Json::Null);
    let good = stored(&records, &id);
    let mut reason = |record: Json| {
        put(&mut records, ("claim/c1".into(), record));
        text_at(&shown(&records, &Runs::default(), "c1"), &["reason"]).to_owned()
    };
    let newer = "a newer program may have written it";
    assert_eq!(reason(with(&good, "weight", t("x"))), format!("weight: no claim of this program has it; {newer}"));
    let several = with(&with(&good, "weight", t("x")), "area_2", t("x"));
    assert_eq!(reason(several), format!("area_2, weight: no claim of this program has them; {newer}"));
    for odd in ["", " ", "a b", "C:\\a\\b", "/home/a/b", "x\ny", &"m".repeat(65)] {
        let said = reason(with(&good, odd, t("x")));
        assert_eq!(said, format!("a member without a plain name: no claim of this program has it; {newer}"));
    }
    let many = (0..40).fold(good.clone(), |record, n| with(&record, &format!("m{n:02}"), t("x")));
    let said = reason(many);
    assert_eq!(said, format!("m00, m01, m02, m03 and 36 more: no claim of this program has them; {newer}"));
}

/// A member that this build does not know is named inside every member of a claim too, and so is a word that says what
/// something is: a newer kind of check, another place a claim comes from, a newer format. One that is broken without
/// anything new in it is said to be broken only. What the solver sends now is refused without speaking of a newer program.
#[test]
fn something_new_inside_a_member_is_named_as_well() {
    let mut records = Records::new();
    let run = obj(&[("kind", t("run")), ("run", t(&run_name(&hex_of("run")))), ("claims", t(&hex_of("text")))]);
    let full = with(&sentence(SENTENCE), "tried", Json::List(vec![tried("by hand", Json::Null)]));
    let full = with(&full, "pictures", Json::List(vec![picture("one"), picture("two")]));
    let id = made(&mut records, &full, &solve_origin());
    let good = stored(&records, &id);
    let more = |value: &Json| with(value, "weight", t("x"));
    let entry = |name: &str, index: usize, value: &dyn Fn(&Json) -> Json| {
        let mut all = items(at(&good, &[name])).to_vec();
        all[index] = value(&all[index]);
        with(&good, name, Json::List(all))
    };
    let member = |name: &str, value: Json| with(&good, name, value);
    let it = "no claim of this program has it; a newer program may have written it";
    let one = "no claim of this program has this one; a newer program may have written it";
    let mut reason = |record: Json| {
        put(&mut records, ("claim/c1".into(), record));
        let page = shown(&records, &Runs::default(), "c1");
        assert_eq!((text_at(&page, &["state"]), at(&page, &["record"])), ("damaged", &Json::Null));
        text_at(&page, &["reason"]).to_owned()
    };
    for (record, expected) in [
        (member("check", more(&run)), format!("check: weight: {it}")),
        (member("check", more(&obj(&[("kind", t("none"))]))), format!("check: weight: {it}")),
        (member("check", with(&run, "kind", t("proof"))), format!("check: kind proof: {it}")),
        (member("check", obj(&[("kind", t("two-runs")), ("runs", texts(&[]))])), format!("check: kind two-runs: {it}")),
        (member("check", with(&run, "kind", Json::Int(2))), format!("check: kind: {one}")),
        (member("check", with(&run, "kind", t("C:\\Users\\someone"))), format!("check: kind: {one}")),
        (member("origin", more(&solve_origin())), format!("origin: weight: {it}")),
        (member("origin", more(&file_origin("a.txt"))), format!("origin: weight: {it}")),
        (member("origin", obj(&[("from", t("web")), ("address", t("x"))])), format!("origin: from web: {it}")),
        (entry("tried", 0, &more), format!("tried: entry 1: weight: {it}")),
        (entry("pictures", 1, &more), format!("pictures: entry 2: weight: {it}")),
        // A member that took the place of an older one is new as well.
        (entry("tried", 0, &|line| more(&without(line, "run"))), format!("tried: entry 1: weight: {it}")),
        (without(&more(&good), "links"), format!("weight: {it}")),
        (member("format", t("research-claim-2")), format!("format research-claim-2: {it}")),
        (without(&member("format", t("research-claim-2")), "links"), format!("format research-claim-2: {it}")),
        // Broken, and nothing new about it.
        (without(&good, "links"), "links: it is missing".into()),
        (without(&good, "format"), "format: it is missing".into()),
        (member("check", without(&run, "claims")), "check: it is no object with exactly kind, run, claims".into()),
        (member("check", obj(&[])), "check: it is none, or a run with its claims".into()),
        (member("origin", obj(&[])), "origin: it is neither null nor from a solve or a file".into()),
        (
            entry("tried", 0, &|line| without(line, "run")),
            "tried: entry 1: it is no object with exactly text, run".into(),
        ),
    ] {
        assert_eq!(reason(record), expected);
    }

    let records = Records::new();
    for (claim, origin, expected) in [
        (with(&full, "tried", Json::List(vec![more(&tried("a", Json::Null))])), Json::Null, "tried: entry 1: weight"),
        (with(&full, "check", with(&run, "kind", t("proof"))), Json::Null, "check: kind proof"),
        (full.clone(), more(&solve_origin()), "origin: weight"),
    ] {
        let refusal = refused(make(&records, &Runs::default(), &claim, &origin));
        assert_eq!(refusal.code, code::ARGUMENT_FORM);
        assert_eq!(refusal.detail, format!("{expected}: no claim of this program has it"));
    }
}

/// A payload that the claim's own reader cannot take, a number no JSON of the store may have, is a damaged claim too.
#[test]
fn a_payload_outside_the_stores_json_is_a_damaged_claim() {
    let mut records = Records::new();
    let id = made(&mut records, &sentence(SENTENCE), &solve_origin());
    let text = text_of(&stored(&records, &id)).replace("\"turns\":1204", "\"turns\":9223372036854775807");
    let payload = c600_checkers::claims::document(text.as_bytes()).expect("the store reads it");
    records.insert(
        "claim/c1".into(),
        WorkspaceRecord { version: 2, value: Some(RecordValue { payload, provenance: String::new() }.into()) },
    );
    assert_eq!(text_at(&shown(&records, &Runs::default(), &id), &["state"]), "damaged");
}

// ------------------------------------------------------------------------------------- no way back into a solve

/// Nothing a solve can use is read from a claim: no word, no operation, no work sheet, no macro, no filter; its page and
/// its list have no list of numbers, and a solving session refuses to preview it.
#[test]
fn nothing_of_a_claim_can_enter_a_solve() {
    let (held, run) = Runs::of(finished_run());
    let mut records = Records::new();
    let claim = obj(&[
        ("sentence", t("[3,-7,12]")),
        ("assumes", texts(&["3", "-7", "12"])),
        ("tried", Json::List(vec![tried("3 -7 12", t(&run_name(&run)))])),
        ("pictures", Json::List(vec![picture("[1,2,3]")])),
        ("links", texts(&[&format!("research.obligation/{GROUP}")])),
    ]);
    let id = made(&mut records, &claim, &solve_origin());
    let check = check_for(&records, &id, &run);
    edited(&mut records, &id, &obj(&[("check", check)]));
    let value = records["claim/c1"].value.clone().expect("a value");
    assert_eq!((value.letters(), value.operation()), (None, None));
    assert_eq!(Worksheet::from_payload(&value.payload), None);
    assert!(Macro::from_payload(&value.payload).is_none());
    assert!(StoredFilter::from_payload(&value.payload).is_err());
    for shown in [shown(&records, &held, &id), list(&records, &held), stored(&records, &id)] {
        let mut all = Vec::new();
        lists(&shown, &mut all);
        assert!(all.iter().all(|items| items.iter().all(|item| !matches!(item, Json::Int(_)))), "a list of numbers");
    }

    let kernel = loaded().kernel().clone();
    let (solved, none) = (kernel.solved(), kernel.protected_set(&[]).expect("no protected orbit"));
    let secret = Secret::fixed([7; 32]);
    let store = MemoryStore::default();
    let mut layer = CommandLayer::new(kernel, panel::table(), secret.clone(), store, "solve", solved, none);
    c600_tools::workspace::install(&mut layer);
    let mut shell = Shell::new(secret, "solve");
    let word = Json::List([3, -7, 12].map(Json::Int).to_vec());
    let block = String::from_utf8(c600_tools::tool::named_word_block()).expect("a block is text");
    let mut set = |name: &str, payload: Json| {
        let args = obj(&[("record", t(name)), ("payload", payload), ("provenance", t(&block))]);
        invoke(&mut shell, &mut layer, RECORD_ROW, &args).expect("the shell sends the invocation").status
    };
    assert!(matches!(set("a word", word), Status::Completed(_)));
    assert!(matches!(set("claim/c1", stored(&records, &id)), Status::Refused(_)), "a solve has no claim");
    let mut ask = |record: &str| {
        let args = obj(&[("draft", obj(&[("record", t(record))]))]);
        invoke(&mut shell, &mut layer, "operation.preview", &args).expect("sent").status
    };
    assert!(matches!(ask("claim/c1"), Status::Refused(_)), "a claim is no draft");
    assert!(matches!(ask("a word"), Status::Running(_)), "the same row takes a word");
}

// --------------------------------------------------------------------------------------- 6. the words in the code

/// The string literals of Rust source: comments are left out, and a raw string or a byte string is not expected.
fn literals(source: &str) -> Vec<String> {
    let chars: Vec<char> = source.chars().collect();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < chars.len() {
        match (chars[i], chars.get(i + 1)) {
            ('/', Some('/')) => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1
                }
            }
            ('/', Some('*')) => panic!("a block comment is not expected"),
            ('r' | 'b', Some('"' | '#')) => panic!("a raw or byte string is not expected"),
            // A character: a lifetime has no closing quote two or more places on.
            ('\'', Some('\\')) => i += 2 + chars[i + 2..].iter().skip(1).position(|&c| c == '\'').expect("a quote") + 2,
            ('\'', _) if chars.get(i + 2) == Some(&'\'') => i += 3,
            ('"', _) => {
                let mut text = String::new();
                i += 1;
                while chars[i] != '"' {
                    if chars[i] == '\\' {
                        i += 1;
                    }
                    text.push(chars[i]);
                    i += 1;
                }
                out.push(text);
                i += 1;
            }
            _ => i += 1,
        }
    }
    out
}

/// The word for a pass, and each of its kin, comes only from the model's own function: no string of `claims.rs` has one.
#[test]
fn no_string_of_the_code_has_the_word_for_a_pass() {
    const KIN: &[&str] = &[
        "pass",
        "passes",
        "passed",
        "passing",
        "hold",
        "holds",
        "held",
        "holding",
        "prove",
        "proves",
        "proved",
        "proven",
        "proof",
        "verify",
        "verified",
        "verifies",
        "valid",
        "validated",
        "confirm",
        "confirmed",
        "correct",
        "true",
        "ok",
        "okay",
        "success",
        "succeeds",
        "succeeded",
        "successful",
        "certified",
        "established",
        "finite",
    ];
    let source = include_str!("../src/claims.rs");
    let found = literals(source);
    assert!(found.iter().any(|text| text == CHANGED), "the scan reads the code's strings");
    assert!(found.len() > 50, "{}", found.len());
    for text in &found {
        let mut words = text.split(|c: char| !c.is_alphabetic()).map(str::to_lowercase);
        assert!(!words.any(|word| KIN.contains(&word.as_str())), "{text:?}");
    }
    let sample =
        "let a = \"it \\\"passed\\\"\"; // \"held\"\nlet c = '\"'; let d = '\\''; let e: &'static str = \"x\";";
    assert_eq!(literals(sample), ["it \"passed\"", "x"]);
}
