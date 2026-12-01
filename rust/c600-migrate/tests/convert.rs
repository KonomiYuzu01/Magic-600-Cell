#[allow(dead_code)]
mod common;

use std::collections::BTreeSet;

use c600_digest::sha256_hex;
use c600_migrate::convert::convert;
use c600_migrate::package::{self, Options, Producer, ValidatedPackage};
use c600_migrate::zip;
use c600_session::persist::codec::{parse, Json};

use common::{get, list, model, ref_sha, text};

const CASES: &[(&str, &[u8])] = &[
    ("fresh", include_bytes!("../fixtures/legacy/fresh.bin")),
    ("linear", include_bytes!("../fixtures/legacy/linear.bin")),
    ("abandoned-branch", include_bytes!("../fixtures/legacy/abandoned-branch.bin")),
    ("preferences", include_bytes!("../fixtures/legacy/preferences.bin")),
    ("workspace", include_bytes!("../fixtures/legacy/workspace.bin")),
    ("exchanged-labels", include_bytes!("../fixtures/legacy/exchanged-labels.bin")),
    ("corrupt-head", include_bytes!("../fixtures/legacy/corrupt-head.bin")),
    ("corrupt-abandoned", include_bytes!("../fixtures/legacy/corrupt-abandoned.bin")),
    ("invalid-protection", include_bytes!("../fixtures/legacy/invalid-protection.bin")),
    ("unknown-preference", include_bytes!("../fixtures/legacy/unknown-preference.bin")),
    ("model-mismatch", include_bytes!("../fixtures/legacy/model-mismatch.bin")),
    ("too-many-steps", include_bytes!("../fixtures/legacy/too-many-steps.bin")),
];
const CREATED: &str = "2026-11-30T00:00:00Z";

fn producer(source_sha256: &str) -> Producer<'_> {
    Producer { name: "LP6 fixture converter", version: "1", source_sha256 }
}

fn payload<'a>(package: &'a ValidatedPackage<'_>, reference: &Json) -> &'a Json {
    get(&package.records[ref_sha(reference)], "payload")
}

fn preference<'a>(prefs: &'a Json, name: &str) -> &'a Json {
    list(get(prefs, "entries")).iter().find(|entry| text(entry, "name") == name).unwrap()
}

#[test]
fn legacy_fixtures_match_their_expected_outcomes() {
    let expected_all = parse(include_bytes!("../fixtures/legacy/expected.json")).unwrap();
    let Json::Object(cases) = &expected_all else { panic!("expected a fixture map") };
    assert_eq!(cases.len(), CASES.len());

    let producer_sha = sha256_hex(b"LP6 convert test producer");
    for &(case, database) in CASES {
        for raw_copy in [false, true] {
            let context = format!("{case} raw_copy={raw_copy}");
            let expected = get(get(&expected_all, case), if raw_copy { "true" } else { "false" });
            let conversion = convert(
                database,
                None,
                raw_copy.then_some(database),
                &[],
                Options { raw_copy, include_logs: false },
                producer(&producer_sha),
                CREATED,
                model(),
            );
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
            let members = zip::read(&archive).unwrap();
            assert_eq!(
                members.iter().find(|(name, _)| *name == "raw/session.sqlite3").map(|(_, raw)| *raw),
                raw_copy.then_some(database)
            );
            assert!(members.iter().all(|(name, _)| !name.starts_with("workspace/") && !name.starts_with("logs/")));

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
fn carries_only_selected_log_bytes_and_the_supplied_raw_image() {
    let database = CASES[0].1;
    let raw = b"Opaque staged raw image";
    let selected: &[(&str, &[u8])] = &[("saved.c600", b"Selected legacy log")];
    let producer_sha = sha256_hex(b"LP6 convert test producer");
    for include_logs in [false, true] {
        let conversion = convert(
            database,
            None,
            Some(raw),
            selected,
            Options { raw_copy: true, include_logs },
            producer(&producer_sha),
            CREATED,
            model(),
        )
        .unwrap();
        let archive = conversion.with_content(package::write).unwrap();
        let members = zip::read(&archive).unwrap();
        assert!(members.contains(&("raw/session.sqlite3", raw.as_slice())));
        assert_eq!(members.contains(&("logs/saved.c600", selected[0].1)), include_logs);

        let package = package::read(&archive, model()).unwrap();
        let report = payload(&package, get(&package.manifest, "conversion"));
        assert_eq!(text(get(get(report, "source"), "bytes"), "sha256"), sha256_hex(raw));
    }
}
