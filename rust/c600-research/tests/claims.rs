//! The solver's own claims (`c600_research::claims`, package P9-H, ADR-D02.44): the record `research.claim/<id>`, its
//! rules, and how a claim is made and edited, as functions over the command layer's workspace records.
//!
//! What must never happen is tested first: an origin that an edit reaches, a lost edit, a number used again, a text cut
//! without saying so, a path of the solver's disk in a record.
//!
//! What is not run: the two rows of package R0, the host and the window, which join in the second part.

use std::collections::BTreeMap;

use c600_command::{code, Error, RecordValue, WorkspaceRecord};
use c600_research::claims::{edit, make, Records};
use c600_session::persist::codec::{canonical, parse, Json};

const GROUP: &str =
    "19/global_open:research/jumbling/restoration/19-height-depth-framework/README.md#Remaining obligations (prose)";
const SENTENCE: &str = "N falls by one at every repair of this kind";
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

/// A value's text as the store keeps it.
fn text_of(value: &Json) -> String {
    String::from_utf8(canonical(value)).expect("UTF-8").trim_end().to_owned()
}

fn sha(bytes: &[u8]) -> String {
    c600_digest::sha256_hex(bytes)
}

fn hex_of(tag: &str) -> String {
    sha(tag.as_bytes())
}

// ---------------------------------------------------------------------------------------------------- the store

/// A payload as the command layer keeps it.
fn value_of(payload: &Json) -> RecordValue {
    let payload = c600_checkers::claims::document(&canonical(payload)).expect("the value reads");
    RecordValue { payload, provenance: String::new() }
}

fn put(records: &mut Records, (name, payload): (String, Json)) {
    let record = records.entry(name).or_default();
    record.version += 1;
    record.value = Some(value_of(&payload));
}

/// The claim `id` as the store has it.
fn stored(records: &Records, id: &str) -> Json {
    let value = records[&format!("research.claim/{id}")].value.as_ref().expect("a value");
    parse(value.payload.canonical().as_bytes()).expect("canonical JSON")
}

fn made(records: &mut Records, claim: &Json, origin: &Json) -> String {
    let write = make(records, claim, origin).unwrap_or_else(|error| panic!("refused: {error:?}"));
    let id = write.0.strip_prefix("research.claim/").expect("a claim's name").to_owned();
    put(records, write);
    id
}

fn edited(records: &mut Records, id: &str, change: &Json) {
    let write = edit(records, id, revision(records, id), change).unwrap_or_else(|error| panic!("refused: {error:?}"));
    assert_eq!(write.0, format!("research.claim/{id}"));
    put(records, write);
}

fn revision(records: &Records, id: &str) -> u64 {
    match at(&stored(records, id), &["revision"]) {
        Json::Int(n) => u64::try_from(*n).expect("a revision"),
        other => panic!("not a revision: {other:?}"),
    }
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

// ------------------------------------------------------------------------------------ 1. make and edit; two edits

/// Of two edits made at one revision the second is refused, names the present revision and loses nothing.
#[test]
fn the_second_of_two_edits_at_one_revision_is_refused_and_names_the_present_one() {
    let mut records = Records::new();
    let id = made(&mut records, &sentence(SENTENCE), &Json::Null);
    let (one, two) = (sentence("the first edit"), sentence("the second edit"));
    let first = edit(&records, &id, 1, &one).expect("the first edit");
    put(&mut records, first);
    let late = refused(edit(&records, &id, 1, &two));
    assert_eq!(late.code, code::REVISION_CHANGED);
    assert_eq!(late.detail, "c1 is at revision 2; this edit was made at revision 1");
    assert_eq!(text_at(&stored(&records, &id), &["sentence"]), "the first edit");
    assert_eq!(refused(edit(&records, &id, 3, &two)).code, code::REVISION_CHANGED, "a revision that is not there yet");
    let again = edit(&records, &id, 2, &two).expect("at the present revision");
    put(&mut records, again);
    assert_eq!(revision(&records, &id), 3);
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
    records.insert("research.claim/c9".into(), WorkspaceRecord { version: 2, value: None });
    assert_eq!(made(&mut records, &sentence("ten"), &Json::Null), "c10", "a number counts, not a name's order");
    put(&mut records, ("research.claim/c11".into(), t("torn")));
    assert_eq!(made(&mut records, &sentence("twelve"), &Json::Null), "c12");
    for name in ["c013", "c+14", "c", "15", "c16x", "15/macro:some/record.json#"] {
        put(&mut records, (format!("research.claim/{name}"), t("no claim's name")));
    }
    assert_eq!(made(&mut records, &sentence("thirteen"), &Json::Null), "c13");
    put(&mut records, (format!("research.claim/c{LARGEST}"), t("the last number")));
    assert_eq!(refused(make(&records, &sentence("one too many"), &Json::Null)).code, code::HOST_EXHAUSTED);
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
        assert_eq!(refused(edit(&records, &id, 1, &alone)).code, code::ARGUMENT_FORM, "{name}");
        let beside = with(&sentence("a new sentence"), &name, value.clone());
        assert_eq!(refused(edit(&records, &id, 1, &beside)).code, code::ARGUMENT_FORM, "{name} beside a sentence");
        let new = with(&sentence("a new claim"), &name, value);
        assert_eq!(refused(make(&records, &new, &Json::Null)).code, code::ARGUMENT_FORM, "{name} in a new claim");
    }
    for form in [obj(&[]), Json::Null, t("x"), texts(&["sentence"])] {
        assert_eq!(refused(edit(&records, &id, 1, &form)).code, code::ARGUMENT_FORM, "{form:?}");
    }
    assert_eq!(stored(&records, &id), before);
    assert_eq!(refused(edit(&records, "c2", 1, &sentence("x"))).code, code::NAMED_OBJECT_INVALID);
}

/// Whatever is edited, the origin stays as it was written, for each kind of origin.
#[test]
fn no_edit_reaches_the_origin() {
    let nothing_taken = with(&solve_origin(), "picture", Json::Null);
    for origin in [Json::Null, file_origin("N at step 1204.txt"), solve_origin(), nothing_taken] {
        let mut records = Records::new();
        let id = made(&mut records, &sentence(SENTENCE), &origin);
        for change in [
            sentence("another"),
            obj(&[("assumes", texts(&["a"]))]),
            obj(&[("tried", Json::List(vec![tried("b", Json::Null)]))]),
            obj(&[("pictures", Json::List(vec![picture("c")]))]),
            obj(&[("check", check_for(&records, &id, &hex_of("run")))]),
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
        let refusal = refused(edit(&records, &id, revision(&records, &id), &obj(&[(name, over.clone())])));
        assert_eq!(refusal.code, code::ARGUMENT_FORM);
        assert!(refusal.detail.starts_with(&format!("{name}: ")), "{}", refusal.detail);
        assert_eq!(stored(&records, &id), before);
        if name != "links" {
            let new = with(&sentence(SENTENCE), name, over);
            assert_eq!(refused(make(&records, &new, &Json::Null)).code, code::ARGUMENT_FORM);
        }
        edited(&mut records, &id, &obj(&[(name, whole.clone())]));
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
    edited(&mut records, &id, &full);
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
    let write = edit(&records, &id, 2, &obj(&[("links", whole.clone())])).expect("at the limit");
    assert_eq!(text_of(&write.1).len(), 256 * 1024);
    let last = links.pop().and_then(|link| link.as_text().map(|text| format!("{text}b"))).expect("a link");
    links.push(t(&last));
    let refusal = refused(edit(&records, &id, 2, &obj(&[("links", Json::List(links))])));
    assert_eq!(
        (refusal.code, refusal.detail.as_str()),
        (code::ARGUMENT_FORM, "the claim has 262145 bytes, more than 262144")
    );
    put(&mut records, write);
    assert_eq!(at(&stored(&records, &id), &["links"]), &whole);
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
            let error = refused(edit(&records, &id, 1, &obj(&[(name, place(text))])));
            assert_eq!(error.code, code::ARGUMENT_FORM, "{name} {text:?}");
            assert!(!error.detail.chars().any(char::is_control), "the refusal repeats nothing: {:?}", error.detail);
        }
        let spaced = "  two  blanks, kept as typed  ";
        let write = edit(&records, &id, 1, &obj(&[(name, place(spaced))])).expect("blanks beside words");
        assert_eq!(at(&write.1, &[name]), &place(spaced), "no text is trimmed");
    }
    for text in bad {
        let origin = with(&solve_origin(), "value", t(text));
        assert_eq!(refused(make(&records, &sentence("x"), &origin)).code, code::ARGUMENT_FORM, "{text:?}");
        assert_eq!(refused(make(&records, &sentence("x"), &file_origin(text))).code, code::ARGUMENT_FORM, "{text:?}");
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
        let refusal = refused(edit(&records, &id, 1, &obj(&[(name, value.clone())])));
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
        let refusal = refused(make(&records, &sentence("x"), &origin));
        assert_eq!(refusal.code, code::ARGUMENT_FORM, "{origin:?}");
        assert!(refusal.detail.starts_with("origin: "), "{}", refusal.detail);
    }
    for (name, value) in [("turns", Json::Int(LARGEST)), ("turns", Json::Int(0)), ("value", t(&wide(500)))] {
        make(&records, &sentence("x"), &with(&solve, name, value)).expect("at the limit");
    }
    for claim in [obj(&[]), Json::Null, t(SENTENCE), obj(&[("assumes", texts(&["a"]))])] {
        assert_eq!(refused(make(&records, &claim, &Json::Null)).code, code::ARGUMENT_FORM, "{claim:?}");
    }
}

// ------------------------------------------------------------------------------------------ a path of the disk

/// A file is named by its bare name, and no text has a path of the solver's disk; what only looks a little like one,
/// in a formula or an address, is taken as typed.
#[test]
fn no_record_has_a_path_of_the_disk() {
    let mut records = Records::new();
    let id = made(&mut records, &sentence(SENTENCE), &Json::Null);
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
        let refusal = refused(make(&records, &sentence("x"), &file_origin(name)));
        assert_eq!(refusal.code, code::ARGUMENT_FORM, "{name}");
        assert!(!refusal.detail.contains("someone"), "the refusal does not repeat the path: {}", refusal.detail);
    }
    for name in ["notes.txt", "N at step 1204.png", "…", &"a".repeat(255)] {
        make(&records, &sentence("x"), &file_origin(name)).expect("a bare name");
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
        for change in [
            sentence(path),
            obj(&[("assumes", texts(&[path]))]),
            obj(&[("tried", Json::List(vec![tried(path, Json::Null)]))]),
            obj(&[("pictures", Json::List(vec![picture(path)]))]),
            obj(&[("links", texts(&[&format!("research.obligation/{path}")]))]),
        ] {
            let refusal = refused(edit(&records, &id, 1, &change));
            assert_eq!(refusal.code, code::ARGUMENT_FORM, "{path}");
            assert!(!refusal.detail.contains("someone"), "{}", refusal.detail);
        }
        let origin = with(&solve_origin(), "value", t(path));
        assert_eq!(refused(make(&records, &sentence("x"), &origin)).code, code::ARGUMENT_FORM, "{path}");
    }
    for text in [
        "N/2 and/or 3/4 of the turns",
        "f:X → Y, a ~ b, x / y / z",
        "A \\ B, then \\\\ a new row",
        "https://example.org/a/b",
        "research/jumbling/README.md, section 3",
        "the ratio 1:2",
    ] {
        edit(&records, &id, 1, &sentence(text)).unwrap_or_else(|error| panic!("{text}: {error:?}"));
    }
}

// ------------------------------------------------------------------------------------------------------- links

/// A link to a claim that is not there is refused when it is written: its number would come to name another claim.
#[test]
fn a_link_to_a_claim_that_is_not_there_yet_is_refused() {
    let mut records = Records::new();
    let new = with(&sentence("x"), "links", texts(&["c1"]));
    assert_eq!(refused(make(&records, &new, &Json::Null)).detail, "links: c1 is not there");
    let id = made(&mut records, &sentence("x"), &Json::Null);
    assert_eq!(refused(edit(&records, &id, 1, &obj(&[("links", texts(&["c2"]))]))).code, code::ARGUMENT_FORM);
    made(&mut records, &sentence("y"), &Json::Null);
    edited(&mut records, &id, &obj(&[("links", texts(&["c2"]))]));
    records.remove("research.claim/c2");
    edited(&mut records, &id, &sentence("an edit of another member stays possible"));
    edited(&mut records, &id, &with(&sentence("and so does one with the links it has"), "links", texts(&["c2"])));
    assert_eq!(
        refused(edit(&records, &id, 4, &obj(&[("links", texts(&["c2", "c3"]))]))).detail,
        "links: c3 is not there"
    );
}
