//! FP.23/FP.24 and CT-PS3-03 source/fixture evidence on the retained Full model.

mod common;

use std::collections::BTreeMap;

use c600_digest::sha256_hex;
use c600_migrate::package::{self, ValidatedPackage, CHECKPOINT_REPLAY};
use c600_migrate::zip;
use c600_session::persist::codec::{digest_ref, parse, read_canonical, Json};
use c600_session::persist::codes::{DIGEST, FORMAT};

use common::{fixture, get, list, model, ref_sha, set, text, vectors};

fn result(package: &ValidatedPackage<'_>) -> Json {
    let checkpoints = package
        .checkpoints
        .iter()
        .map(|state| {
            Json::object([
                ("id", Json::text(&state.id)),
                ("head", Json::text(&state.head_event_id)),
                ("state_sha256", Json::text(&state.state_sha256)),
                ("preferences_sha256", Json::text(&state.preferences_sha256)),
            ])
        })
        .collect();
    Json::object([
        ("head_event_id", get(&package.manifest, "head_event_id").clone()),
        ("head_state_sha256", get(&package.manifest, "head_state_hash").clone()),
        ("checkpoints", Json::List(checkpoints)),
        ("session_preferences_sha256", Json::text(&package.session_preferences_sha256)),
        ("conversion_target_sha256", package.conversion_target_sha256.as_deref().map_or(Json::Null, Json::text)),
        ("closure_records", Json::Int(package.records.len() as i64)),
        ("blob_carriers", Json::Int(package.blobs.len() as i64)),
        ("replayed_letters", Json::Int(package.replayed_letters as i64)),
    ])
}

fn check_package_pin(bytes: &[u8], expected: &Json, id: &str) {
    assert_eq!(sha256_hex(bytes), text(expected, "package_sha256"), "{id} package digest");
    assert_eq!(Json::Int(bytes.len() as i64), *get(expected, "package_bytes"), "{id} package length");
}

#[test]
fn fp24_golden_packages_match_bytes_and_restore_preferences() {
    let mut restored = BTreeMap::new();
    let mut checked = 0;
    for vector in vectors() {
        let given = get(vector, "given");
        if given.get("mutation").is_some() {
            continue;
        }
        let id = text(vector, "id");
        let expected = get(vector, "expected");
        let fixture = fixture(given);
        let bytes = fixture.write().unwrap();
        check_package_pin(&bytes, expected, id);
        let read = package::read(&bytes, model()).unwrap();
        let summary = result(&read);
        assert_eq!(summary, *get(expected, "result"), "{id} restore");
        assert_eq!(read.session_preferences_sha256, read.checkpoints[0].preferences_sha256, "{id}");
        for (index, state) in read.checkpoints.iter().enumerate() {
            assert_eq!(state.labels, fixture.labels[index].as_slice(), "{id} labels {index}");
            let values = get(get(&read.records[&state.preferences_sha256], "payload"), "entries");
            assert_eq!(get(&list(values)[0], "value"), &Json::Bool(index == 0), "{id} preferences {index}");
        }
        if let Some(previous) = restored.insert(text(given, "fixture"), summary.clone()) {
            assert_eq!(previous, summary, "{id} raw copy independence");
        }
        checked += 1;
    }
    assert_eq!(checked, 4);
    assert_eq!(restored.len(), 2);
}

#[test]
fn fp24_refuses_missing_extra_second_or_misnamed_carriers() {
    let mut checked = 0;
    for vector in vectors() {
        let given = get(vector, "given");
        let Some(mutation) = given.get("mutation") else { continue };
        if matches!(text(mutation, "kind"), "drop" | "add" | "duplicate" | "rename") {
            assert_refusal(vector, &fixture(given).invalid_archive(mutation));
            checked += 1;
        }
    }
    assert_eq!(checked, 5);
}

#[test]
fn fp10_dispatches_ref_and_resolved_record_before_shape_or_kind() {
    let mut checked = 0;
    for vector in vectors() {
        let given = get(vector, "given");
        let Some(mutation) = given.get("mutation") else { continue };
        if text(mutation, "kind") == "ref" {
            let bytes = fixture(given).invalid_archive(mutation);
            assert_eq!(sha256_hex(&bytes), text(vector, "package_sha256"), "{} fixture", text(vector, "id"));
            assert_refusal(vector, &bytes);
            checked += 1;
        }
    }
    assert_eq!(checked, 7);
}

#[test]
fn fp24_record_carriers_keep_exact_fp5_bytes_on_both_sides_of_threshold() {
    let mut checked = 0;
    for vector in vectors() {
        let given = get(vector, "given");
        let Some(mutation) = given.get("mutation") else { continue };
        if text(mutation, "kind") != "pad" {
            continue;
        }
        let id = text(vector, "id");
        let fixture = fixture(given);
        if mutation.get("stored").is_some() {
            let bytes = fixture.invalid_archive(mutation);
            assert_eq!(sha256_hex(&bytes), text(vector, "package_sha256"), "{id} fixture");
            assert_refusal(vector, &bytes);
        } else {
            let expected = get(vector, "expected");
            let bytes = fixture.write().unwrap();
            check_package_pin(&bytes, expected, id);
            let raw =
                zip::read(&bytes).unwrap().into_iter().find(|&(name, _)| name == text(expected, "carrier")).unwrap().1;
            assert_eq!(Json::Int(raw.len() as i64), *get(expected, "carrier_bytes"), "{id} carrier length");
            assert_eq!(raw, fixture.records.bytes[&sha256_hex(raw)].as_slice(), "{id} carrier bytes");
            read_canonical(raw).unwrap();
            assert_eq!(result(&package::read(&bytes, model()).unwrap()), *get(expected, "result"), "{id} restore");
        }
        checked += 1;
    }
    assert_eq!(checked, 6);
}

#[test]
fn ct_ps3_03_f10_f11_replay_rejects_exchanged_labels_with_matching_hashes() {
    let vector = vectors().iter().find(|v| text(v, "id") == "path-b-exchanged-labels").unwrap();
    assert_eq!(text(vector, "expected"), CHECKPOINT_REPLAY);
    let fixture = fixture(get(vector, "given"));
    // The writer recomputes entry and manifest hashes. Only path replay exposes the exchange.
    assert_refusal(vector, &fixture.write().unwrap());
}

fn assert_refusal(vector: &Json, bytes: &[u8]) {
    let expected = text(vector, "expected");
    assert_eq!(package::read(bytes, model()).err().map(|err| err.code), Some(expected), "{}", text(vector, "id"));
}

#[test]
fn fp24_writer_refuses_second_and_missing_record_carriers() {
    let mut content = fixture(get(&vectors()[0], "given"));
    let path = "session/checkpoint-paths.json";
    let key = content.named[path].clone();
    content.named.insert("workspace/workspace.json".to_owned(), key.clone());
    assert_eq!(content.write().err().map(|err| err.code), Some(FORMAT));
    content.named.remove("workspace/workspace.json").unwrap();
    content.records.bytes.remove(&key).unwrap();
    assert_eq!(content.write().err().map(|err| err.code), Some(FORMAT));
    // The carrier that is missing here is referenced only by its digest.
    let mut content = fixture(get(&vectors()[0], "given"));
    let session = parse(&content.records.bytes[&content.named["session/record.json"]]).unwrap();
    content.records.bytes.remove(ref_sha(get(&session, "head"))).unwrap();
    assert_eq!(content.write().err().map(|err| err.code), Some(FORMAT));
}

#[test]
fn fp24_carries_typed_key_map_and_opaque_workspace_and_logs() {
    let mut content = fixture(get(&vectors()[0], "given"));
    let exchange_path = "workspace/workspace.json";
    let exchange = b"\xffcaptured exchange";
    let retained = [(exchange_path, exchange.as_slice())];
    let logs = [("logs/saved.log", b"\xffcaptured log".as_slice())];
    assert_eq!(content.write_with(&retained, &logs).err().map(|err| err.code), Some(FORMAT));
    let mut conversion = parse(&content.records.bytes.remove(ref_sha(&content.conversion)).unwrap()).unwrap();
    let mut payload = get(&conversion, "payload").clone();
    set(&mut payload, "inputs", Json::List(vec![digest_ref("bytes", exchange)]));
    set(
        &mut payload,
        "outcomes",
        Json::List(vec![Json::object([
            ("item", Json::text(exchange_path)),
            ("status", Json::text("recorded")),
            ("reason", Json::text("fixture exchange")),
        ])]),
    );
    set(&mut conversion, "payload", payload);
    content.conversion = content.records.keep(conversion);
    let binding = content.records.wire(
        "binding",
        Json::object([
            ("key", Json::List(vec![Json::text("KeyA")])),
            ("context", Json::text("puzzle")),
            ("command", Json::text("fixture")),
            ("contract", Json::object([("version", Json::text("1")), ("source", digest_ref("source", b"fixture"))])),
            ("args", Json::object([])),
            ("fixing", Json::Null),
            ("layout", Json::Null),
        ]),
        1,
    );
    let key_map = content.records.wire(
        "key-map",
        Json::object([
            ("bindings", Json::List(vec![binding.clone()])),
            ("contexts", Json::List(vec![Json::text("puzzle")])),
            ("layouts", Json::List(vec![])),
            ("grip_map", Json::List(vec![])),
            ("aliases", Json::Null),
            ("conversion", Json::Null),
        ]),
        1,
    );
    content.named.insert("workspace/keymap.json".to_owned(), ref_sha(&key_map).to_owned());
    let bytes = content.write_with(&retained, &logs).unwrap();
    let read = package::read(&bytes, model()).unwrap();
    assert_eq!(read.retained_workspace[exchange_path], exchange);
    assert!(read.records.contains_key(ref_sha(&binding)));
    assert!(read.records.contains_key(ref_sha(&key_map)));
    assert!(!read.records.contains_key(&sha256_hex(logs[0].1)));
}

#[test]
fn fp23_stored_zip_refuses_bad_framing_crc_and_names() {
    let valid = zip::write(&[("some/name", b"one")]).unwrap();
    assert_eq!(zip::read(&valid).unwrap(), [("some/name", b"one".as_slice())]);
    let eocd = valid.len() - 22;
    let central = u32::from_le_bytes(valid[eocd + 16..eocd + 20].try_into().unwrap()) as usize;

    let mut bad = valid.clone();
    bad[30 + "some/name".len()] ^= 1;
    assert_eq!(zip::read(&bad).unwrap_err().code, DIGEST);
    for (offset, mask) in [(6, 1), (central + 8, 1), (central + 38, 1), (central + 24, 1), (central + 42, 1)] {
        bad.clone_from(&valid);
        bad[offset] ^= mask;
        assert_eq!(zip::read(&bad).unwrap_err().code, FORMAT, "header byte {offset}");
    }
    bad.clone_from(&valid);
    for name in [30, central + 46] {
        bad[name..name + 9].copy_from_slice(b"../escape");
    }
    assert_eq!(zip::read(&bad).unwrap_err().code, FORMAT);
    bad.clone_from(&valid);
    bad.push(0);
    assert_eq!(zip::read(&bad).unwrap_err().code, FORMAT);
    for cut in 0..valid.len() {
        assert_eq!(zip::read(&valid[..cut]).unwrap_err().code, FORMAT);
    }

    let cases = [("logs/Straße", b"1".as_slice()), ("logs/1234567", b"2".as_slice())];
    let mut alias = zip::write(&cases).unwrap();
    let name = b"logs/1234567";
    for at in 0..=alias.len() - name.len() {
        if &alias[at..at + name.len()] == name {
            alias[at..at + name.len()].copy_from_slice(b"logs/STRASSE");
        }
    }
    assert_eq!(zip::read(&alias).unwrap_err().code, FORMAT);
    assert_eq!(zip::write(&[cases[0], ("logs/STRASSE", b"2")]).unwrap_err().code, FORMAT);
}
