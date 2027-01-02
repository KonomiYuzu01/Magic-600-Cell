#[allow(dead_code)]
mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use c600_digest::sha256_hex;
use c600_migrate::convert::{convert, convert_reporting, Converted, Outcome};
use c600_migrate::package::{self, Options, Producer, Replay, ReplayedPath, ValidatedPackage, CHECKPOINT_REPLAY};
use c600_migrate::sqlite::{Database, Value as Sql};
use c600_migrate::zip;
use c600_session::persist::codec::{bounds, canonical, digest_ref, parse, Json};
use c600_session::persist::{
    codes::{FORMAT, SIZE},
    Refusal,
};

use common::{get, list, model, ref_sha, text};

const FRESH: &[u8] = include_bytes!("../fixtures/legacy/fresh.bin");
const LINEAR: &[u8] = include_bytes!("../fixtures/legacy/linear.bin");
const ABANDONED: &[u8] = include_bytes!("../fixtures/legacy/abandoned-branch.bin");
const WAL_MAIN: &[u8] = include_bytes!("../fixtures/legacy/wal-only.bin");
const WAL: &[u8] = include_bytes!("../fixtures/legacy/wal-only-wal.bin");
const WAL_HEAD_HASH: &str = "567a53e062709e53178306a476baa52378a2a231a69ff053a0c43708850be38c";
const CASES: &[(&str, &[u8])] = &[
    ("fresh", FRESH),
    ("linear", LINEAR),
    ("abandoned-branch", ABANDONED),
    ("preferences", include_bytes!("../fixtures/legacy/preferences.bin")),
    ("workspace", include_bytes!("../fixtures/legacy/workspace.bin")),
    ("exchanged-labels", include_bytes!("../fixtures/legacy/exchanged-labels.bin")),
    ("corrupt-head", include_bytes!("../fixtures/legacy/corrupt-head.bin")),
    ("corrupt-abandoned", include_bytes!("../fixtures/legacy/corrupt-abandoned.bin")),
    ("invalid-protection", include_bytes!("../fixtures/legacy/invalid-protection.bin")),
    ("unknown-preference", include_bytes!("../fixtures/legacy/unknown-preference.bin")),
    ("model-mismatch", include_bytes!("../fixtures/legacy/model-mismatch.bin")),
    ("too-many-steps", include_bytes!("../fixtures/legacy/too-many-steps.bin")),
    ("macro-library", MACRO_LIBRARY),
    ("empty-library", include_bytes!("../fixtures/legacy/empty-library.bin")),
    ("experiment-workspace", EXPERIMENT),
];
const MACRO_LIBRARY: &[u8] = include_bytes!("../fixtures/legacy/macro-library.bin");
const EXPERIMENT: &[u8] = include_bytes!("../fixtures/legacy/experiment-workspace.bin");
const CREATED: &str = "2026-11-30T00:00:00Z";

fn producer() -> Producer<'static> {
    static SOURCE: OnceLock<String> = OnceLock::new();
    Producer {
        name: "LP6 fixture converter",
        version: "1",
        source_sha256: SOURCE.get_or_init(|| sha256_hex(b"LP6 convert test producer")),
    }
}

fn payload<'a>(package: &'a ValidatedPackage<'_>, reference: &Json) -> &'a Json {
    get(&package.records[ref_sha(reference)], "payload")
}

fn preference<'a>(prefs: &'a Json, name: &str) -> &'a Json {
    list(get(prefs, "entries")).iter().find(|entry| text(entry, "name") == name).unwrap()
}

fn session<'a>(package: &'a ValidatedPackage<'_>) -> &'a Json {
    &package.records[package.conversion_target_sha256.as_deref().unwrap()]
}

fn convert_fixture(database: &[u8], raw_copy: bool) -> Result<Converted<'_>, Refusal> {
    convert(
        database,
        None,
        raw_copy.then_some(database),
        &[],
        Options { raw_copy, include_logs: false },
        producer(),
        CREATED,
        model(),
    )
}

fn edited_database(database: &[u8], sql: &str) -> Vec<u8> {
    struct Scratch(PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("c600-lp6-i2a-{}-{now}-{id}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let scratch = Scratch(root);
    let path = scratch.0.join("session.sqlite3");
    fs::write(&path, database).unwrap();
    let output = Command::new("python")
        .args([
            "-B",
            "-c",
            "import sqlite3, sys\ndb = sqlite3.connect(sys.argv[1])\ndb.executescript(sys.argv[2])\ndb.close()",
        ])
        .arg(&path)
        .arg(sql)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(!scratch.0.join("session.sqlite3-wal").exists());
    fs::read(path).unwrap()
}

fn assert_recorded(conversion: &Converted<'_>, item: &str) {
    assert!(conversion.outcomes.iter().any(|outcome| outcome.item == item && outcome.status == "recorded"), "{item}");
}

/// What the converter makes of each fixture, without and with its raw copy: the SHA-256 of the package, or the refusal. A
/// change of how the converter works changes no byte of a package.
#[test]
fn the_packages_of_the_fixtures_keep_their_bytes() {
    let expected = parse(include_bytes!("../fixtures/legacy/packages.json")).unwrap();
    let packed = |database: &[u8], wal: Option<&[u8]>, raw: Option<&[u8]>| {
        let options = Options { raw_copy: raw.is_some(), include_logs: false };
        convert(database, wal, raw, &[], options, producer(), CREATED, model()).map_or_else(
            |refusal| refusal.code.to_owned(),
            |converted| sha256_hex(&converted.with_content(package::write).unwrap()),
        )
    };
    let pair = |[without, with]: [String; 2]| Json::List(vec![Json::Text(without), Json::Text(with)]);
    let mut all: BTreeMap<String, Json> = CASES
        .iter()
        .map(|&(case, database)| {
            (case.to_owned(), pair([packed(database, None, None), packed(database, None, Some(database))]))
        })
        .collect();
    let image = Database::open(WAL_MAIN, Some(WAL)).unwrap().image().to_vec();
    all.insert("wal-only".into(), pair([packed(WAL_MAIN, Some(WAL), None), packed(WAL_MAIN, Some(WAL), Some(&image))]));
    let all = Json::Object(all);
    assert!(all == expected, "{}", String::from_utf8(canonical(&all)).unwrap());
}

/// Of the checkpoints on one path, the first, the middle and the last are each checked: one whose labels are those of
/// another state, with their right hash, is refused without the raw copy and offered to nobody with it.
#[test]
fn a_wrong_checkpoint_is_refused_wherever_it_stands_on_the_path() {
    let names = ["Solved root", "mid", "at head"];
    for (at, name) in names.iter().enumerate() {
        let other = names[(at + 1) % names.len()];
        let wrong = edited_database(
            LINEAR,
            &format!(
                "UPDATE snapshots SET labels=(SELECT labels FROM snapshots WHERE name='{other}'),
                 hash=(SELECT hash FROM snapshots WHERE name='{other}') WHERE name='{name}'"
            ),
        );
        let refusal = convert_fixture(&wrong, false).err().expect("a wrong checkpoint");
        assert_eq!(refusal.code, CHECKPOINT_REPLAY, "{name}");
        let conversion = convert_fixture(&wrong, true).unwrap();
        for checked in names {
            let item = format!("checkpoint:{checked}");
            let outcome = conversion.outcomes.iter().find(|outcome| outcome.item == item).unwrap();
            let expected = match checked == *name {
                true => ("recorded", "Captured labels differ from the replay."),
                false => ("converted", "Verified the checkpoint path and captured labels."),
            };
            assert_eq!((outcome.status, outcome.reason), expected, "{checked}, when {name} is wrong");
        }
        let archive = conversion.with_content(package::write).unwrap();
        assert_eq!(package::read(&archive, model()).unwrap().checkpoints.len(), names.len(), "{name}");
    }
    // The same for each hash of each event on the way.
    for (event, hash) in [(1, "pre"), (1, "post"), (2, "pre"), (2, "post")] {
        let sql = format!("UPDATE events SET {hash}='{}' WHERE id={event}", "0".repeat(64));
        for raw_copy in [false, true] {
            let database = edited_database(LINEAR, &sql);
            let refusal = convert_fixture(&database, raw_copy).err().expect("a wrong hash");
            assert_eq!(refusal.code, CHECKPOINT_REPLAY, "{hash} of {event}");
        }
    }
}

/// CT-PS3-02 (part: every recipe of the sessions the retained 0.4 engine wrote for these fixtures, word and star steps,
/// replays after conversion with the kernel to its recorded 0.4 pre and post hashes and full labels, as `package::read`
/// checks; not run: the frozen oracle cases O01 to O07 through path B conversion, and the end-to-end comparison with 0.4's
/// own expansion in `tests/test_path_b_import.py`, Windows only)
/// CT-PS3-06 (part: 0.4 certificate IDs, assistance and workflow context are kept only as unmapped items with the raw
/// copy, never as evidence, and no 0.4 preview token is stored in a 0.4 database to import; not run: a 1.0 recheck of an
/// imported A or B state, which no 1.0 path yet offers, and `test_ct_ps3_06` in `tests/test_path_b_import.py`, Windows
/// only)
#[test]
fn legacy_fixtures_match_their_expected_outcomes() {
    let expected_all = parse(include_bytes!("../fixtures/legacy/expected.json")).unwrap();
    let Json::Object(cases) = &expected_all else { panic!("expected a fixture map") };
    assert_eq!(cases.len(), CASES.len());

    for &(case, database) in CASES {
        for raw_copy in [false, true] {
            let context = format!("{case} raw_copy={raw_copy}");
            let expected = get(get(&expected_all, case), if raw_copy { "true" } else { "false" });
            let conversion = convert_fixture(database, raw_copy);
            if let Some(code) = expected.get("refusal").and_then(Json::as_text) {
                assert_eq!(
                    conversion.err().unwrap_or_else(|| panic!("{context}: expected refusal")).code,
                    code,
                    "{context}"
                );
                continue;
            }
            let conversion = conversion.unwrap_or_else(|error| panic!("{context}: convert: {error}"));
            let archive =
                conversion.with_content(package::write).unwrap_or_else(|error| panic!("{context}: write: {error}"));
            let package = package::read(&archive, model()).unwrap_or_else(|error| panic!("{context}: read: {error}"));
            // LP6-16: `tests/test_path_b_import.py` reads each emitted package with the frozen reference reader.
            if let Some(folder) = std::env::var_os("C600_PATH_B_PACKAGES") {
                fs::write(PathBuf::from(folder).join(format!("{case}.raw-{raw_copy}.zip")), &archive).unwrap();
            }
            let members = zip::read(&archive).unwrap();
            assert_eq!(
                members.iter().find(|(name, _)| *name == "raw/session.sqlite3").map(|(_, raw)| *raw),
                raw_copy.then_some(database)
            );
            assert!(members.iter().all(|(name, _)| !name.starts_with("logs/")));
            // A typed workspace member exists exactly when something of its kind converted; no empty member.
            let converted = |prefix: &str| {
                conversion
                    .outcomes
                    .iter()
                    .any(|outcome| outcome.item.starts_with(prefix) && outcome.status == "converted")
            };
            let workspace: Vec<_> =
                members.iter().map(|(name, _)| *name).filter(|name| name.starts_with("workspace/")).collect();
            let mut expected_workspace = Vec::new();
            if converted("macro:") {
                expected_workspace.push("workspace/macros.json");
            }
            assert_eq!(workspace, expected_workspace, "{context}");

            let report = payload(&package, get(&package.manifest, "conversion"));
            assert_eq!(get(report, "outcomes"), get(expected, "outcomes"), "{context}");
            assert_eq!(conversion.outcomes.len(), list(get(report, "outcomes")).len(), "{context}");
            for (outcome, wire) in conversion.outcomes.iter().zip(list(get(report, "outcomes"))) {
                assert_eq!(outcome.item, text(wire, "item"), "{context}");
                assert_eq!(outcome.status, text(wire, "status"), "{context}");
                assert_eq!(outcome.reason, text(wire, "reason"), "{context}");
            }
            let source = get(report, "source");
            assert_eq!(text(source, "format"), "magic600-0.4-session");
            assert_eq!(text(get(source, "bytes"), "sha256"), sha256_hex(database));
            assert!(list(get(report, "semantic_changes"))
                .contains(&Json::text("Live undo begins at the imported head (PS3.8).")));

            let session = &package.records[ref_sha(get(report, "target"))];
            let head = &package.checkpoints[0];
            assert_eq!(head.state_sha256, text(expected, "head_hash"), "{context}");
            assert_eq!(head.head_event_id, text(expected, "head"), "{context}");
            assert_eq!(get(session, "attempt"), &Json::Null);
            assert_eq!(get(session, "timer"), &Json::Null);

            let offered = list(get(expected, "checkpoints"));
            assert_eq!(package.checkpoints.len(), offered.len() + 1, "{context}");
            for ((reference, checkpoint), entry) in
                list(get(session, "checkpoints")).iter().zip(&package.checkpoints[1..]).zip(offered)
            {
                let checkpoint_payload = payload(&package, reference);
                assert_eq!(text(checkpoint_payload, "name"), text(entry, "name"), "{context}");
                assert_eq!(checkpoint.head_event_id, text(entry, "head"), "{context}");
                assert_eq!(checkpoint.state_sha256, text(entry, "hash"), "{context}");
                assert_eq!(text(checkpoint_payload, "mode"), "jumble_off");
                if checkpoint.head_event_id == head.head_event_id {
                    assert_eq!(get(checkpoint_payload, "path"), get(payload(&package, get(session, "head")), "path"));
                }
            }

            match case {
                "abandoned-branch" => check_abandoned_branch(&package, session),
                "linear" => check_linear_recipe(&package, session),
                "preferences" => check_preferences(&package, session),
                "unknown-preference" => {
                    let prefs = payload(&package, get(session, "preferences"));
                    let entry = preference(prefs, "future_panel");
                    assert_eq!(text(entry, "outcome"), "recorded");
                    assert_eq!(get(entry, "value"), &Json::Null);
                }
                _ => {}
            }
        }
    }
}

fn check_abandoned_branch(package: &ValidatedPackage<'_>, session: &Json) {
    let checkpoints = list(get(session, "checkpoints"));
    let b = payload(package, &checkpoints[1]);
    let d = payload(package, &checkpoints[2]);
    assert_eq!(text(b, "name"), "b");
    assert_eq!(text(d, "name"), "d");
    let b_path = payload(package, get(b, "path"));
    let d_path = payload(package, get(d, "path"));
    assert_eq!(text(b_path, "head"), "2");
    assert_eq!(text(d_path, "head"), "4");
    let events = get(d_path, "events");
    assert_eq!(get(b_path, "events"), events);
    let parents: Vec<_> =
        list(events).iter().map(|event| (text(event, "id"), get(event, "parent").as_text())).collect();
    assert_eq!(parents, [("1", None), ("3", Some("1")), ("4", Some("3")), ("2", Some("1"))]);

    for (reference, focus) in [
        (get(b, "preferences"), Json::Null),
        (get(d, "preferences"), Json::Int(17)),
        (get(session, "preferences"), Json::Int(31)),
    ] {
        let prefs = payload(package, reference);
        assert_eq!(get(preference(prefs, "focus_color"), "value"), &focus);
    }
}

fn check_linear_recipe(package: &ValidatedPackage<'_>, session: &Json) {
    let head = payload(package, get(session, "head"));
    let path = payload(package, get(head, "path"));
    let events = list(get(path, "events"));
    let first = payload(package, get(&events[0], "value"));
    let second = payload(package, get(&events[1], "value"));
    let first_steps =
        parse(br#"[{"kind":"word","moves":[1,601]},{"kind":"star","orbit":33,"node":0,"sign":-1}]"#).unwrap();
    let second_steps = parse(br#"[{"kind":"word","moves":[11,-601]},{"kind":"word","moves":[3]}]"#).unwrap();
    assert_eq!(get(first, "steps"), &first_steps);
    assert_eq!(get(second, "steps"), &second_steps);
    let unmapped: Vec<_> = list(get(session, "unmapped")).iter().map(|entry| text(entry, "item")).collect();
    let unique: BTreeSet<_> = unmapped.iter().copied().collect();
    assert_eq!(unmapped.len(), unique.len());
    for item in [
        "events.created",
        "events.note",
        "events.assistance",
        "events.stars",
        "events.total_primitives",
        "events.total_stars",
        "events.depth",
        "events.certificate",
        "meta.event:*:workflow",
    ] {
        assert!(unique.contains(item));
    }
}

fn check_preferences(package: &ValidatedPackage<'_>, session: &Json) {
    let prefs = payload(package, get(session, "preferences"));
    for (name, value) in [
        ("orbit", Json::Int(8)),
        ("pin_safety", Json::Bool(false)),
        ("selected", Json::Int(42)),
        ("focus_color", Json::Int(17)),
        (
            "view",
            Json::object([("native_hide_frame", Json::Bool(false)), ("native_adaptive_motion", Json::Bool(true))]),
        ),
    ] {
        assert_eq!(get(preference(prefs, name), "value"), &value);
    }
    assert!(list(get(prefs, "entries")).iter().all(|entry| text(entry, "name") != "camera"));
    let protection = payload(package, get(prefs, "protection"));
    assert_eq!(text(protection, "mode"), "net");
    assert_eq!(text(protection, "level"), "labels");
    let expected = parse(br#"[{"kind":"orbit","id":0},{"kind":"orbit","id":34}]"#).unwrap();
    assert_eq!(get(protection, "members"), &expected);
    let unmapped = list(get(session, "unmapped"));
    for item in ["preferences:camera", "meta.magic600_session_attempt_v1"] {
        assert_eq!(unmapped.iter().filter(|entry| text(entry, "item") == item).count(), 1);
    }
    let head = payload(package, get(session, "head"));
    let assistance = get(head, "assistance");
    assert_eq!(text(assistance, "author"), "imported");
    assert_eq!(text(get(assistance, "producer"), "kind"), "import");
    assert_eq!(text(get(assistance, "depends"), "kind"), "not_recorded");
}

#[test]
fn carries_only_selected_log_bytes_and_the_matching_raw_image() {
    let selected: &[(&str, &[u8])] = &[("saved.c600", b"Selected legacy log")];
    for include_logs in [false, true] {
        let conversion = convert(
            FRESH,
            None,
            Some(FRESH),
            selected,
            Options { raw_copy: true, include_logs },
            producer(),
            CREATED,
            model(),
        )
        .unwrap();
        let archive = conversion.with_content(package::write).unwrap();
        let members = zip::read(&archive).unwrap();
        assert!(members.contains(&("raw/session.sqlite3", FRESH)));
        assert_eq!(members.contains(&("logs/saved.c600", selected[0].1)), include_logs);

        let package = package::read(&archive, model()).unwrap();
        let report = payload(&package, get(&package.manifest, "conversion"));
        assert_eq!(text(get(get(report, "source"), "bytes"), "sha256"), sha256_hex(FRESH));
    }
}

#[test]
fn i2_raw_image_must_match_the_staged_database() {
    let merged = Database::open(WAL_MAIN, Some(WAL)).unwrap().image();
    let mut flipped = merged.clone();
    flipped[0] ^= 1;
    for raw_copy in [false, true] {
        let convert_with = |raw| {
            convert(
                WAL_MAIN,
                Some(WAL),
                Some(raw),
                &[],
                Options { raw_copy, include_logs: false },
                producer(),
                CREATED,
                model(),
            )
        };
        let conversion = convert_with(&merged).unwrap();
        let archive = conversion.with_content(package::write).unwrap();
        let package = package::read(&archive, model()).unwrap();
        let report = payload(&package, get(&package.manifest, "conversion"));
        assert_eq!(get(get(report, "source"), "bytes"), &digest_ref("bytes", &merged));
        let members = zip::read(&archive).unwrap();
        assert_eq!(
            members.iter().find(|(name, _)| *name == "raw/session.sqlite3").map(|(_, raw)| *raw),
            raw_copy.then_some(merged.as_slice())
        );
        for wrong_image in [flipped.as_slice(), WAL_MAIN] {
            assert_eq!(convert_with(wrong_image).err().expect("expected raw image mismatch").code, FORMAT);
        }
    }
}

#[test]
fn i2_wal_only_commit_supplies_the_head_and_preferences() {
    for (wal, head, focus) in [(None, "", Json::Null), (Some(WAL), "1", Json::Int(17))] {
        let conversion = convert(
            WAL_MAIN,
            wal,
            None,
            &[],
            Options { raw_copy: false, include_logs: false },
            producer(),
            CREATED,
            model(),
        )
        .unwrap();
        let archive = conversion.with_content(package::write).unwrap();
        let package = package::read(&archive, model()).unwrap();
        assert_eq!(package.checkpoints[0].head_event_id, head);
        let prefs = payload(&package, get(session(&package), "preferences"));
        assert_eq!(get(preference(prefs, "focus_color"), "value"), &focus);
        let report = payload(&package, get(&package.manifest, "conversion"));
        let inputs: Vec<_> = std::iter::once(WAL_MAIN).chain(wal).map(|bytes| digest_ref("bytes", bytes)).collect();
        assert_eq!(get(report, "inputs"), &Json::List(inputs));
        if wal.is_some() {
            assert_eq!(package.checkpoints[0].state_sha256, WAL_HEAD_HASH);
        }
    }
}

#[test]
fn i2_head_id_requires_canonical_decimal_text() {
    for head in ["+3", "03", "-0"] {
        let sql = format!("UPDATE meta SET value='{head}' WHERE key='head'");
        let database = edited_database(ABANDONED, &sql);
        let refusal = convert_fixture(&database, false).err().expect("expected head refusal");
        assert_eq!(refusal.code, CHECKPOINT_REPLAY, "{head}");
    }
}

#[test]
fn i2_negative_event_ids_and_parents_fail_the_affected_paths() {
    let database =
        edited_database(ABANDONED, "UPDATE events SET id=-1 WHERE id=1; UPDATE events SET parent=-1 WHERE parent=1;");
    for raw_copy in [false, true] {
        let refusal = convert_fixture(&database, raw_copy).err().expect("expected live path refusal");
        assert_eq!(refusal.code, CHECKPOINT_REPLAY);
    }

    let database =
        edited_database(ABANDONED, "UPDATE events SET id=-2 WHERE id=2; UPDATE snapshots SET head=-2 WHERE name='b';");
    let refusal = convert_fixture(&database, false).err().expect("expected checkpoint path refusal");
    assert_eq!(refusal.code, CHECKPOINT_REPLAY);
    let conversion = convert_fixture(&database, true).unwrap();
    assert_branch_unoffered(&conversion);
}

/// The replay limit counts each event once, when it is replayed, whether its path is offered or not.
#[test]
fn c4_the_replay_limit_counts_what_is_replayed() {
    const EXPANSION: usize = 3_000_000;
    struct BudgetReplay;
    impl Replay for BudgetReplay {
        fn model_id(&self) -> &str {
            model().model_id()
        }

        fn expand_recipe(&self, steps: &Json) -> Result<Vec<i32>, Refusal> {
            let word = model().expand_recipe(steps)?;
            Ok(if word == [43] { vec![43; EXPANSION] } else { word })
        }

        fn replay_from(&self, labels: Option<&[i32]>, recipe_events: &[&[i32]]) -> Result<ReplayedPath, Refusal> {
            // Use the real boundary witness without executing the synthetic expansion.
            let words: Vec<_> =
                recipe_events.iter().map(|&word| if word.len() == EXPANSION { &word[..1] } else { word }).collect();
            model().replay_from(labels, &words)
        }
    }

    // 34 more snapshots with the labels of another state: all of them at event 2, or each behind an event of its own that
    // turns as event 2 does.
    let saved = |place: &str, also: &str| {
        let sql = format!(
            "UPDATE events SET primitive_count='{EXPANSION}' WHERE id=2;
             WITH RECURSIVE copies(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM copies WHERE n<34)
             INSERT INTO events SELECT 100+n, parent, recipe, pre, post, certificate, primitive_count, stars,
             total_primitives, total_stars, depth, created, note, assistance FROM events CROSS JOIN copies WHERE id=2;
             WITH RECURSIVE copies(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM copies WHERE n<34)
             INSERT INTO snapshots SELECT printf('mismatch-%02d', n), {place}, labels, hash, prefs, created
             FROM snapshots CROSS JOIN copies WHERE name='Solved root'; {also}"
        );
        let database = edited_database(ABANDONED, &sql);
        let options = Options { raw_copy: true, include_logs: false };
        convert(&database, None, Some(&database), &[], options, producer(), CREATED, &BudgetReplay)
            .map(|converted| converted.outcomes)
    };
    // No event behind one that the replay contradicts is replayed at all.
    let behind = "UPDATE events SET parent=2 WHERE id>100; UPDATE events SET post=pre WHERE id=2;";
    for outcomes in [saved("2", ""), saved("100+n", behind)] {
        let outcomes = outcomes.unwrap();
        let recorded = outcomes.iter().filter(|outcome| outcome.item.starts_with("checkpoint:mismatch-"));
        assert_eq!(recorded.filter(|outcome| outcome.status == "recorded").count(), 34);
    }
    let refusal = saved("100+n", "").err().expect("expected archive replay limit");
    assert_eq!(refusal.code, SIZE);
    let limit = refusal.limit.unwrap();
    assert_eq!(limit.row, "archive_replay");
    // One five-letter live head and 34 branches of 3,000,000 letters each.
    assert_eq!(limit.attempted, "102000005");
}

#[test]
fn c1_bundle_members_are_charged_before_offering_the_crossing_snapshot() {
    let max = bounds("bundle_members").1;
    // Selected logs, one head label and two current preference records fill the member budget.
    let names: Vec<_> = (0..max - 3).map(|n| format!("log-{n}")).collect();
    let logs: Vec<_> = names.iter().map(|name| (name.as_str(), b"".as_slice())).collect();
    let (result, outcomes) = convert_reporting(
        FRESH,
        None,
        None,
        &logs,
        Options { raw_copy: false, include_logs: true },
        producer(),
        CREATED,
        model(),
    );
    let refusal = result.err().expect("expected member limit");
    assert_eq!(refusal.code, SIZE);
    let limit = refusal.limit.unwrap();
    assert_eq!((limit.row, limit.max), ("bundle_members", max));
    assert_eq!(limit.attempted, "60001");
    let checkpoints: Vec<_> = outcomes.iter().filter(|outcome| outcome.item.starts_with("checkpoint:")).collect();
    assert_eq!(checkpoints.len(), 1);
    assert_eq!((checkpoints[0].item.as_str(), checkpoints[0].status), ("checkpoint:Solved root", "refused"));
}

/// A 0.4 file that no member can hold is refused before one turn is replayed: of a long solve, the whole package would be
/// built first, in memory that grows with its commits times its checkpoints.
#[test]
fn c1_a_raw_copy_over_the_limit_is_refused_before_the_replay() {
    struct Never;
    impl Replay for Never {
        fn model_id(&self) -> &str {
            model().model_id()
        }
        fn expand_recipe(&self, _: &Json) -> Result<Vec<i32>, Refusal> {
            panic!("a recipe is read")
        }
        fn replay_from(&self, _: Option<&[i32]>, _: &[&[i32]]) -> Result<ReplayedPath, Refusal> {
            panic!("a path is replayed")
        }
    }
    // SQLite ignores what stands behind the pages that its header counts, and the copy keeps it.
    let mut database = LINEAR.to_vec();
    for (row, size) in [("record_decoded", bounds("record_decoded")), ("record_stored", bounds("record_stored"))] {
        database.resize((size.1 as usize / 4096 + 1) * 4096, 0);
        let options = Options { raw_copy: true, include_logs: false };
        let (made, outcomes) =
            convert_reporting(&database, None, Some(&database), &[], options, producer(), CREATED, &Never);
        assert_eq!(made.err().and_then(|refusal| refusal.limit).map(|limit| limit.row), Some(row));
        assert!(outcomes.iter().any(|outcome| outcome.item == "raw_copy" && outcome.status == "refused"));
    }
}

fn convert_with_outcomes(database: &[u8], raw_copy: bool) -> (Result<Converted<'_>, Refusal>, Vec<Outcome>) {
    convert_reporting(
        database,
        None,
        raw_copy.then_some(database),
        &[],
        Options { raw_copy, include_logs: false },
        producer(),
        CREATED,
        model(),
    )
}

#[test]
fn c6_refusal_reports_the_protection_or_unknown_preference_target() {
    for (database, raw_copy, item, reason) in [
        (
            include_bytes!("../fixtures/legacy/invalid-protection.bin").as_slice(),
            false,
            "protection",
            "The exact protected orbit sets could not be converted.",
        ),
        (
            include_bytes!("../fixtures/legacy/unknown-preference.bin").as_slice(),
            false,
            "preferences:future_panel",
            "This preference has no valid typed conversion.",
        ),
    ] {
        let (result, outcomes) = convert_with_outcomes(database, raw_copy);
        assert_eq!(result.err().expect("expected conversion refusal").code, FORMAT);
        let expected = Outcome { item: item.to_owned(), status: "refused", reason };
        assert_eq!(outcomes.iter().filter(|outcome| outcome.status == "refused").collect::<Vec<_>>(), [&expected]);
        assert!(outcomes.iter().any(|outcome| outcome.item == "head" && outcome.status == "converted"));
        assert!(outcomes.iter().all(|outcome| outcome.item != "checkpoints"));
    }
}

#[test]
fn i2_unknown_meta_and_extra_tables_need_raw_copy() {
    for (sql, item) in [
        ("INSERT INTO meta VALUES ('future_session', 'future data')", "meta.future_session"),
        (
            "CREATE TABLE future_notes(note TEXT); INSERT INTO future_notes VALUES ('future data');",
            "table:future_notes",
        ),
    ] {
        let database = edited_database(FRESH, sql);
        assert_eq!(convert_fixture(&database, false).err().expect("expected unknown-data refusal").code, FORMAT);
        let conversion = convert_fixture(&database, true).unwrap();
        assert_recorded(&conversion, item);
        let archive = conversion.with_content(package::write).unwrap();
        let package = package::read(&archive, model()).unwrap();
        assert_unmapped(session(&package), item);
    }
}

#[test]
fn c5_unknown_views_and_triggers_require_raw_copy() {
    for (sql, item) in [
        ("CREATE VIEW future_view AS SELECT value FROM meta;", "view:future_view"),
        ("CREATE TRIGGER future_trigger AFTER INSERT ON meta BEGIN SELECT 1; END;", "trigger:future_trigger"),
    ] {
        let database = edited_database(FRESH, sql);
        let (result, outcomes) = convert_with_outcomes(&database, false);
        assert_eq!(result.err().expect("expected unknown-schema refusal").code, FORMAT);
        assert!(outcomes.iter().any(|outcome| outcome.item == item && outcome.status == "refused"));
        let converted = convert_fixture(&database, true).unwrap();
        assert_recorded(&converted, item);
        let archive = converted.with_content(package::write).unwrap();
        let package = package::read(&archive, model()).unwrap();
        assert_unmapped(session(&package), item);
    }
}

#[test]
fn c5_internal_sqlite_tables_do_not_require_raw_copy() {
    let database = edited_database(
        FRESH,
        "CREATE TABLE temporary_legacy(id INTEGER PRIMARY KEY AUTOINCREMENT);
         INSERT INTO temporary_legacy DEFAULT VALUES;
         DROP TABLE temporary_legacy;
         ANALYZE;",
    );
    let schema = Database::open(&database, None).unwrap().tables().unwrap();
    for name in ["sqlite_sequence", "sqlite_stat1"] {
        assert!(schema.iter().any(|entry| entry.kind == "table" && entry.name == name), "{name}");
    }
    for raw_copy in [false, true] {
        let conversion = convert_fixture(&database, raw_copy).unwrap();
        assert!(conversion.outcomes.iter().all(|outcome| !outcome.item.starts_with("table:sqlite_")));
    }
}

#[test]
fn i2_bad_zlib_stream_adler_or_hash_leaves_checkpoint_unoffered() {
    let zlib_reason = "Captured checkpoint labels have an invalid zlib stream or length.";
    for (edit, reason) in [
        ("labels=x'785e0700000001'", zlib_reason),
        (
            "labels=CAST(substr(labels,1,length(labels)-1) ||
             CASE WHEN substr(labels,-1)=x'00' THEN x'01' ELSE x'00' END AS BLOB)",
            zlib_reason,
        ),
        ("hash=printf('%064d', 0)", "Captured labels differ from the saved checkpoint hash."),
    ] {
        let database = edited_database(FRESH, &format!("UPDATE snapshots SET {edit} WHERE name='Solved root'"));
        let refusal = convert_fixture(&database, false).err().expect("expected checkpoint label refusal");
        assert_eq!(refusal.code, CHECKPOINT_REPLAY, "{edit}");
        let conversion = convert_fixture(&database, true).unwrap();
        let outcome = conversion.outcomes.iter().find(|outcome| outcome.item == "checkpoint:Solved root").unwrap();
        assert_eq!((outcome.status, outcome.reason), ("recorded", reason), "{edit}");
        let archive = conversion.with_content(package::write).unwrap();
        let package = package::read(&archive, model()).unwrap();
        assert!(list(get(session(&package), "checkpoints")).is_empty(), "{edit}");
    }
}

#[test]
fn i2_invalid_known_preferences_are_recorded_only_with_raw_copy() {
    for (sql, captured) in [
        (r#"INSERT INTO meta VALUES ('prefs', '{"orbit":999}')"#, false),
        (r#"UPDATE snapshots SET prefs=replace(prefs, '"orbit":33', '"orbit":999') WHERE name='Solved root'"#, true),
    ] {
        let database = edited_database(FRESH, sql);
        assert_eq!(convert_fixture(&database, false).err().expect("expected invalid-preference refusal").code, FORMAT);
        let conversion = convert_fixture(&database, true).unwrap();
        assert_recorded(&conversion, "preferences:orbit");
        let archive = conversion.with_content(package::write).unwrap();
        let package = package::read(&archive, model()).unwrap();
        let session = session(&package);
        let owner = if captured { payload(&package, &list(get(session, "checkpoints"))[0]) } else { session };
        let entry = preference(payload(&package, get(owner, "preferences")), "orbit");
        assert_eq!(text(entry, "outcome"), "recorded");
        assert_eq!(get(entry, "value"), &Json::Null);
        assert_eq!(get(entry, "source"), &digest_ref("bytes", b"999"));
    }
}

#[test]
fn i2_redo_metadata_remains_unmapped_without_raw_copy() {
    let db = Database::open(ABANDONED, None).unwrap();
    assert!(db
        .rows("meta")
        .unwrap()
        .iter()
        .any(|row| row.values == [Sql::Text("redo:1".into()), Sql::Text("2".into())]));
    let conversion = convert_fixture(ABANDONED, false).unwrap();
    let archive = conversion.with_content(package::write).unwrap();
    let package = package::read(&archive, model()).unwrap();
    assert_unmapped(session(&package), "meta.redo:*");
    assert!(conversion.outcomes.iter().all(|outcome| !outcome.item.starts_with("meta.redo:")));
}

#[test]
fn i2_log_name_containing_dot_dot_is_refused() {
    let refusal = convert(
        FRESH,
        None,
        None,
        &[("saved..c600", b"Selected legacy log")],
        Options { raw_copy: false, include_logs: true },
        producer(),
        CREATED,
        model(),
    )
    .err()
    .expect("expected log name refusal");
    assert_eq!(refusal.code, FORMAT);
}

#[test]
fn i2_star_step_without_sign_replays_with_positive_sign() {
    let merged = Database::open(WAL_MAIN, Some(WAL)).unwrap().image();
    let database = edited_database(&merged, r#"UPDATE events SET recipe=replace(recipe, ',"sign":1', '') WHERE id=1"#);
    let rows = Database::open(&database, None).unwrap().rows("events").unwrap();
    let Sql::Text(recipe) = &rows.iter().find(|row| row.rowid == 1).unwrap().values[2] else { panic!("recipe text") };
    assert!(!recipe.contains("sign"));
    let conversion = convert_fixture(&database, false).unwrap();
    let archive = conversion.with_content(package::write).unwrap();
    let package = package::read(&archive, model()).unwrap();
    let head = payload(&package, get(session(&package), "head"));
    let path = payload(&package, get(head, "path"));
    let event = &list(get(path, "events"))[0];
    let recipe = payload(&package, get(event, "value"));
    let star = &list(get(recipe, "steps"))[1];
    assert_eq!(text(star, "kind"), "star");
    assert_eq!(get(star, "sign"), &Json::Int(1));
    assert_eq!(package.checkpoints[0].state_sha256, WAL_HEAD_HASH);
}

#[test]
fn i2_unoffered_checkpoint_events_are_reported_and_absent_from_offered_paths() {
    let database = include_bytes!("../fixtures/legacy/corrupt-abandoned.bin");
    let conversion = convert_fixture(database, true).unwrap();
    assert_branch_unoffered(&conversion);
}

#[test]
fn i2_checkpoint_recipe_size_refusal_leaves_its_branch_unoffered() {
    let steps = [r#"{"kind":"word","moves":[1]}"#; 257].join(",");
    let sql = format!("UPDATE events SET recipe='[{steps}]' WHERE id=2");
    let database = edited_database(ABANDONED, &sql);
    let refusal = convert_fixture(&database, false).err().expect("expected checkpoint recipe limit");
    assert_eq!(refusal.code, SIZE);
    let limit = refusal.limit.unwrap();
    assert_eq!(limit.row, "recipe_steps");
    assert_eq!(limit.attempted, "257");
    let conversion = convert_fixture(&database, true).unwrap();
    assert_branch_unoffered(&conversion);
}

fn assert_unmapped(session: &Json, item: &str) {
    assert_eq!(list(get(session, "unmapped")).iter().filter(|entry| text(entry, "item") == item).count(), 1, "{item}");
}

fn assert_branch_unoffered(conversion: &Converted<'_>) {
    assert_recorded(conversion, "checkpoint:b");
    assert_recorded(conversion, "checkpoints");
    let archive = conversion.with_content(package::write).unwrap();
    let package = package::read(&archive, model()).unwrap();
    let session = session(&package);
    assert_unmapped(session, "events:unoffered");
    let offered = list(get(session, "checkpoints"));
    let names: Vec<_> = offered.iter().map(|reference| text(payload(&package, reference), "name")).collect();
    assert_eq!(names, ["Solved root", "d"]);
    for reference in std::iter::once(get(session, "head")).chain(offered) {
        let path = payload(&package, get(payload(&package, reference), "path"));
        let ids: Vec<_> = list(get(path, "events")).iter().map(|event| text(event, "id")).collect();
        assert_eq!(ids, ["1", "3", "4"]);
    }
}

/// The records of one format, for the I2b workspace checks.
fn records_of<'a>(package: &'a ValidatedPackage<'_>, format: &str) -> Vec<&'a Json> {
    package.records.values().filter(|record| text(record, "format") == format).collect()
}

fn expansion_digest(word: &[i32]) -> String {
    let bytes: Vec<u8> = word.iter().flat_map(|letter| letter.to_le_bytes()).collect();
    sha256_hex(&bytes)
}

#[test]
fn ct_ps3_05_saved_macros_replay_to_the_expansion_of_their_legacy_recipe() {
    let conversion = convert_fixture(MACRO_LIBRARY, false).unwrap();
    let archive = conversion.with_content(package::write).unwrap();
    let package = package::read(&archive, model()).unwrap();
    let sets = records_of(&package, "c600-macro-set");
    assert_eq!(sets.len(), 1);
    let entries = list(get(get(sets[0], "payload"), "entries"));
    let macros: Vec<_> = entries.iter().map(|entry| &package.records[ref_sha(entry)]).collect();
    let ids: Vec<_> = macros.iter().map(|record| text(get(record, "payload"), "id")).collect();
    assert_eq!(ids, ["library:Star and back", "library:Two caps"]);

    let db = Database::open(MACRO_LIBRARY, None).unwrap();
    let rows = db.rows("meta").unwrap();
    let row = rows.iter().find(|row| row.values[0] == Sql::Text("prefs".to_owned())).unwrap();
    let Sql::Text(raw) = &row.values[1] else { panic!("prefs are text") };
    let prefs = parse(raw.as_bytes()).unwrap();
    let library = get(&prefs, "macro_library");
    for record in macros {
        let payload = get(record, "payload");
        let name = text(payload, "name");
        let legacy = get(library, name);
        let word = model().expand_recipe(get(legacy, "recipe")).unwrap();
        let recipe = get(&package.records[ref_sha(get(payload, "value"))], "payload");
        assert_eq!(text(get(recipe, "expansion"), "sha256"), expansion_digest(&word), "{name}");
        assert_eq!(text(recipe, "primitive_count"), text(legacy, "primitive_count"), "{name}");
        // Legacy claims are kept as unverified metadata, never as evidence.
        let metadata = get(payload, "metadata");
        assert_eq!(text(metadata, "legacy_status"), "unverified");
        assert_eq!(get(get(metadata, "legacy"), "effect_hash"), get(legacy, "effect_hash"));
        assert_eq!(get(payload, "evidence"), &Json::List(Vec::new()));
        // BND.23, FP.18: an imported 0.4 macro is `own`, imported from its own exact recipe source bytes.
        let provenance = get(record, "provenance");
        assert_eq!(text(provenance, "author"), "own");
        let origin = get(get(provenance, "producer"), "origin");
        assert_eq!(origin, &digest_ref("bytes", canonical_text(get(legacy, "recipe")).as_bytes()), "{name}");
        assert_eq!(get(get(provenance, "legacy"), "source"), origin, "{name}");
    }
}

/// The legacy JSON text of a value as 0.4 stored it: compact with sorted keys, which this file's fixtures use.
fn canonical_text(value: &Json) -> String {
    c600_kernel::json::parse(&c600_session::persist::codec::canonical(value)).unwrap().canonical()
}

/// LP6-08: each path B macro carries BND.23's imported-macro block, which the assistance summary reads as `own` and
/// `import` with no profile, and two recipes from one database have their own recipe origins (FP.18). The checkpoint
/// keeps the database image as its origin.
#[test]
fn lp6_08_path_b_macros_carry_their_own_author_class_and_recipe_origin() {
    use c600_command::assistance::{summary, JournalRow};
    let conversion = convert_fixture(MACRO_LIBRARY, false).unwrap();
    let archive = conversion.with_content(package::write).unwrap();
    let package = package::read(&archive, model()).unwrap();
    let macros = records_of(&package, "c600-macro");
    assert_eq!(macros.len(), 2);
    let blocks: Vec<Vec<u8>> =
        macros.iter().map(|record| c600_session::persist::codec::canonical(get(record, "provenance"))).collect();
    let origins: BTreeSet<_> =
        macros.iter().map(|record| text(get(get(get(record, "provenance"), "producer"), "origin"), "sha256")).collect();
    assert_eq!(origins.len(), 2, "two recipes, two origins");
    assert!(!origins.contains(sha256_hex(MACRO_LIBRARY).as_str()), "a macro never cites the database image");

    let rows: Vec<_> =
        blocks.iter().map(|block| JournalRow { event: "macro", commit: true, block: Some(block.as_slice()) }).collect();
    let value = c600_kernel::json::parse(&summary("s", 1, &rows, &[], "policy", &Default::default())).unwrap();
    let commits = value.get("commits").and_then(c600_kernel::json::Value::as_array).unwrap();
    assert_eq!(commits.len(), 1, "{value:?}");
    let row = &commits[0];
    let field = |name: &str| row.get(name).and_then(c600_kernel::json::Value::as_str).unwrap().to_owned();
    assert_eq!((field("author"), field("producer"), field("profile")), ("own".into(), "import".into(), "none".into()));

    let head = payload(&package, get(session(&package), "head"));
    assert_eq!(text(get(get(get(head, "assistance"), "producer"), "origin"), "sha256"), sha256_hex(MACRO_LIBRARY));
}

/// CT-PS3-04 (whole: with this file's legacy fixtures, known, unknown and invalid workspace sections follow the raw-copy
/// table with and without the copy, one failing macro records its whole section, live position locks and the
/// invalid-protection fixture refuse even with the raw copy so no weakened set is published, and the empty-library
/// fixture writes no macros member)
#[test]
fn ct_ps3_04_one_failing_macro_records_its_whole_section() {
    // "Two caps" expands to two primitives; a stored count of three is a false claim.
    let database = edited_database(
        MACRO_LIBRARY,
        r#"UPDATE meta SET value=replace(value, '"primitive_count":"2"', '"primitive_count":"3"') WHERE key='prefs'"#,
    );
    let (refused, outcomes) = convert_with_outcomes(&database, false);
    assert_eq!(refused.err().unwrap().code, FORMAT);
    assert!(outcomes.iter().any(|o| o.item == "workspace:macro_library" && o.status == "refused"));

    let conversion = convert_fixture(&database, true).unwrap();
    for item in ["macro:library:Two caps", "macro:library:Star and back", "workspace:macro_library", "macro_sets"] {
        assert_recorded(&conversion, item);
    }
    let archive = conversion.with_content(package::write).unwrap();
    assert!(zip::read(&archive).unwrap().iter().all(|(name, _)| *name != "workspace/macros.json"));
    let package = package::read(&archive, model()).unwrap();
    assert!(records_of(&package, "c600-macro").is_empty());
}

#[test]
fn ct_ps3_04_live_position_locks_in_the_workspace_refuse_even_with_the_raw_copy() {
    let database = edited_database(
        EXPERIMENT,
        r#"UPDATE meta SET value=replace(value, '"bank":"33-A"', '"bank":"33-A","block":{"protected":[{"position":1}]}') WHERE key='prefs'"#,
    );
    for raw_copy in [false, true] {
        let (result, outcomes) = convert_with_outcomes(&database, raw_copy);
        assert_eq!(result.err().unwrap().code, FORMAT, "raw_copy={raw_copy}");
        assert!(outcomes.iter().any(|o| o.item == "protection" && o.status == "refused"));
    }
}

/// CT-PS3-05 (part: command keys the alias table resolves cite en4-2026-11-05.3 after its identity check, and obsolete,
/// bank-scoped and twist bindings are reported with no guessed meaning; not run: twist-word replay and key-map
/// conversion, recorded in milestone 1)
#[test]
fn ct_ps3_05_command_keys_cite_the_alias_pin_and_obsolete_bindings_are_never_guessed() {
    let (refused, outcomes) = convert_with_outcomes(EXPERIMENT, false);
    assert_eq!(refused.err().unwrap().code, FORMAT);
    assert_eq!(outcomes.iter().filter(|o| o.status == "refused").count(), 1);

    // Milestone 1 records every command key: the frozen reference reader has no key-map family yet. A key the alias
    // table would resolve says so and cites the alias version; the others keep their own reasons.
    let conversion = convert_fixture(EXPERIMENT, true).unwrap();
    let outcome = |item: &str| conversion.outcomes.iter().find(|o| o.item == item).unwrap();
    for item in ["key:command:KeyX", "key:command:Shift+KeyV"] {
        assert_eq!(outcome(item).status, "recorded", "{item}");
        assert!(outcome(item).reason.starts_with("Alias en4-2026-11-05.3 resolves this key"), "{item}");
    }
    for item in
        ["key:command:KeyY", "key:command:KeyZ", "key:twist:KeyA", "key:bank:33-A", "command_keys", "twist_keys"]
    {
        assert_eq!(outcome(item).status, "recorded", "{item}");
        assert!(!outcome(item).reason.contains("en4-2026-11-05.3"), "{item}");
    }
    assert_eq!(outcome("macro:workspace:user-0123456789ab").status, "converted");

    let archive = conversion.with_content(package::write).unwrap();
    assert!(zip::read(&archive).unwrap().iter().all(|(name, _)| *name != "workspace/keymap.json"));
    let package = package::read(&archive, model()).unwrap();
    assert!(records_of(&package, "c600-key-map").is_empty() && records_of(&package, "c600-binding").is_empty());
    assert_eq!(records_of(&package, "c600-macro").len(), 1);
}

/// LP6-12: a saved macro whose literal letters fit FP.9 but whose stars take its expansion over the primitive ceiling
/// refuses the import with the same resource refusal as a word-only overrun, with and without the raw copy. It is never
/// treated as an invalid macro that the raw copy may record.
#[test]
fn lp6_12_a_star_over_the_primitive_ceiling_refuses_the_import_under_both_raw_copy_settings() {
    // Orbit 34's node 6650 is the longest star (12,304 primitives): one letter and 244 such stars make 3,002,177.
    let stars = vec![r#"{"kind":"star","node":6650,"orbit":34,"sign":1}"#; 244].join(",");
    let database = edited_database(
        MACRO_LIBRARY,
        &format!(
            r#"UPDATE meta SET value=replace(value, '"macro_library":{{', '"macro_library":{{"Long":{{"recipe":[{{"kind":"word","moves":[1]}},{stars}]}},') WHERE key='prefs'"#
        ),
    );
    for raw_copy in [false, true] {
        let (result, outcomes) = convert_with_outcomes(&database, raw_copy);
        let refusal = result.err().expect("expected the primitive ceiling to refuse");
        assert_eq!(refusal.code, SIZE, "raw_copy={raw_copy}");
        let limit = refusal.limit.unwrap();
        assert_eq!((limit.row, limit.max, limit.attempted.as_str()), ("recipe_primitives", 3_000_000, "3002177"));
        assert!(
            outcomes.iter().any(|o| o.item == "macro:library:Long" && o.status == "refused"),
            "raw_copy={raw_copy}"
        );
        assert!(
            !outcomes.iter().any(|o| o.status == "recorded" && o.item.starts_with("macro:")),
            "raw_copy={raw_copy}"
        );
    }
}

/// LP6-07: data the import records, the saved camera and an unknown experiment-workspace field even when it is empty,
/// is retained in the raw copy, and without the copy the import stops and publishes nothing (PS3.6). A field that 0.4
/// itself creates empty still holds no saved work.
#[test]
fn lp6_07_recorded_camera_and_unknown_empty_workspace_fields_need_the_raw_copy() {
    let preferences: &[u8] = include_bytes!("../fixtures/legacy/preferences.bin");
    let workspace = |fields: &str| {
        edited_database(
            MACRO_LIBRARY,
            &format!(
                r#"UPDATE meta SET value=replace(value, '"inspection":null,', '"inspection":null,"layout":{{"magic600_experiment":{{{fields}"model":"{}","templates":{{}},"version":1}}}},') WHERE key='prefs'"#,
                model().model_id()
            ),
        )
    };
    // The control: an experiment workspace with only 0.4's empty defaults converts without the raw copy.
    let known = workspace(r#""captures":{},"filter":null,"grip_frames":{},"keybinds":{},"saved_filters":{},"#);
    let conversion = convert_fixture(&known, false).unwrap();
    assert!(conversion.outcomes.iter().any(|o| o.item == "workspace:layout" && o.status == "converted"));
    let unknown = workspace(r#""future_field":[],"#);
    for (database, item) in [(preferences, "preferences:camera"), (unknown.as_slice(), "workspace:layout.future_field")]
    {
        let (result, outcomes) = convert_with_outcomes(database, false);
        assert_eq!(result.err().expect("expected a refusal without the raw copy").code, FORMAT, "{item}");
        let refused: Vec<_> = outcomes.iter().filter(|o| o.status == "refused").map(|o| o.item.as_str()).collect();
        assert_eq!(refused, [item]);

        let conversion = convert_fixture(database, true).unwrap();
        assert_recorded(&conversion, item);
        assert!(conversion.outcomes.iter().all(|o| o.item != "workspace:layout.templates"), "a 0.4 default skips");
        let archive = conversion.with_content(package::write).unwrap();
        let members = zip::read(&archive).unwrap();
        let raw = members.iter().find(|(name, _)| *name == "raw/session.sqlite3").expect("the raw copy").1;
        assert_eq!(raw, database, "{item}: the recorded value is recoverable from the raw copy");
    }
}

/// LP6-14 (filters, a recorded departure): 1.0 has no filter target that holds 0.4's meaning, so every non-default
/// filter section, top-level `rules` and `named_sets` and the experiment workspace's `saved_filters`, is recorded under
/// PS3.6: retained in the raw copy, and without the copy the import stops and publishes nothing. Only the built-in
/// default rule converts, as implicit.
#[test]
fn lp6_14_non_default_filters_are_a_recorded_departure_that_needs_the_raw_copy() {
    let default_rules = r#""rules":[{"expr":"all","style":"solid"}]"#;
    let top = edited_database(
        MACRO_LIBRARY,
        &format!(
            r#"UPDATE meta SET value=replace(value, '{default_rules}', '"named_sets":{{"Front":{{"ids":[0,1],"kind":"identity"}}}},"rules":[{{"expr":"all","style":"ghost"}}]') WHERE key='prefs'"#
        ),
    );
    assert_ne!(top, MACRO_LIBRARY, "the rules edit applies");
    let saved = edited_database(
        MACRO_LIBRARY,
        &format!(
            r#"UPDATE meta SET value=replace(value, '"inspection":null,', '"inspection":null,"layout":{{"magic600_experiment":{{"model":"{}","saved_filters":{{"Front":"orbit 3"}},"version":1}}}},') WHERE key='prefs'"#,
            model().model_id()
        ),
    );
    assert_ne!(saved, MACRO_LIBRARY, "the workspace edit applies");
    for (database, items) in [
        (top.as_slice(), &["workspace:named_sets", "workspace:rules"][..]),
        (saved.as_slice(), &["workspace:layout.saved_filters"][..]),
    ] {
        let (result, outcomes) = convert_with_outcomes(database, false);
        assert_eq!(result.err().expect("expected a refusal without the raw copy").code, FORMAT, "{items:?}");
        assert_eq!(outcomes.iter().filter(|o| o.status == "refused").count(), 1, "{items:?}");

        let conversion = convert_fixture(database, true).unwrap();
        for item in items.iter().copied().chain(["filters"]) {
            assert_recorded(&conversion, item);
        }
        let archive = conversion.with_content(package::write).unwrap();
        let members = zip::read(&archive).unwrap();
        let raw = members.iter().find(|(name, _)| *name == "raw/session.sqlite3").expect("the raw copy").1;
        assert_eq!(raw, database, "{items:?}: the filters are recoverable from the raw copy");
    }
}

/// LP6-14 (macro collateral claims, PS3.3): a saved macro's `effect_hash` and `support` are checked against its
/// recipe's own full effect. A correct recipe with a false collateral claim records its section with the raw copy and
/// refuses without it; the true claims of the fixture are named as checked.
#[test]
fn lp6_14_a_false_collateral_claim_on_a_correct_recipe_is_not_converted() {
    let conversion = convert_fixture(MACRO_LIBRARY, false).unwrap();
    let archive = conversion.with_content(package::write).unwrap();
    let package = package::read(&archive, model()).unwrap();
    let star = records_of(&package, "c600-macro")
        .into_iter()
        .map(|record| get(record, "payload"))
        .find(|payload| text(payload, "name") == "Star and back")
        .unwrap();
    let checked: Vec<_> =
        list(get(get(star, "metadata"), "checked_claims")).iter().map(|c| c.as_text().unwrap()).collect();
    assert_eq!(checked, ["effect_hash", "model_id", "primitive_count", "support"]);

    for (claim, sql) in [
        (
            "effect_hash",
            r#"UPDATE meta SET value=replace(value, '"effect_hash":"950631c7', '"effect_hash":"050631c7') WHERE key='prefs'"#,
        ),
        (
            "support",
            r#"UPDATE meta SET value=replace(value, '{"orbit":0,"pieces":4,"stickers":8}', '{"orbit":0,"pieces":4,"stickers":9}') WHERE key='prefs'"#,
        ),
    ] {
        let database = edited_database(MACRO_LIBRARY, sql);
        assert_ne!(database, MACRO_LIBRARY, "{claim}: the edit applies");
        let (refused, outcomes) = convert_with_outcomes(&database, false);
        assert_eq!(refused.err().expect("expected a refusal without the raw copy").code, FORMAT, "{claim}");
        assert!(outcomes.iter().any(|o| o.item == "workspace:macro_library" && o.status == "refused"), "{claim}");
        let conversion = convert_fixture(&database, true).unwrap();
        let outcome = conversion.outcomes.iter().find(|o| o.item == "macro:library:Star and back").unwrap();
        assert_eq!(
            (outcome.status, outcome.reason),
            ("recorded", "This saved macro failed its recipe, identity or claim checks."),
            "{claim}"
        );
        assert_recorded(&conversion, "workspace:macro_library");
    }
}
