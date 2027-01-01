//! FP.23/FP.24 and CT-PS3-03 source/fixture evidence on the retained Full model.

mod common;

use std::collections::BTreeMap;

use c600_digest::sha256_hex;
use c600_migrate::package::{self, Replay, ValidatedPackage, CHECKPOINT_REPLAY};
use c600_migrate::zip;
use c600_session::persist::codec::{blob, canonical, digest_ref, nat_text, parse, read_canonical, Json};
use c600_session::persist::codes::{CANON, DIGEST, FORMAT, SIZE, VERSION};

use common::{fixture, get, list, model, ref_sha, set, text, vectors, Fixture};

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

/// CT-PS3-03 (part: exchanged labels with recomputed hashes fail here; abandoned-branch checkpoints verify by their own
/// paths and keep their captured preferences in the abandoned-branch, exchanged-labels and preferences fixtures of
/// `convert.rs`, and the golden packages restore each checkpoint's own preferences record; not run: restoring a checkpoint
/// of a published import into a live 1.0 session, which `tests/test_path_b_import.py` runs on Windows only)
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

const SESSION: &str = "session/record.json";
const PATHS: &str = "session/checkpoint-paths.json";
const WORKSPACE: &str = "workspace/workspace.json";

fn golden(id: &str) -> Fixture {
    let vector = vectors().iter().find(|vector| text(vector, "id") == id).unwrap();
    fixture(get(vector, "given"))
}

fn fresh_session() -> Fixture {
    golden("path-b-fresh-session-raw-off")
}

fn abandoned_branch() -> Fixture {
    golden("path-b-abandoned-branch-raw-off")
}

fn field_mut<'a>(value: &'a mut Json, name: &str) -> &'a mut Json {
    let Json::Object(fields) = value else { panic!("fixture object") };
    fields.get_mut(name).unwrap()
}

fn remove_field(value: &mut Json, name: &str) {
    let Json::Object(fields) = value else { panic!("fixture object") };
    fields.remove(name).unwrap();
}

fn assert_read_refused(bytes: &[u8], code: &'static str) {
    assert_eq!(package::read(bytes, model()).unwrap_err().code, code);
}

fn edit_manifest(archive: &[u8], edit: impl FnOnce(&mut Json)) -> Vec<u8> {
    let mut members = zip::read(archive).unwrap();
    let mut manifest = parse(members[0].1).unwrap();
    edit(&mut manifest);
    let bytes = canonical(&manifest);
    members[0].1 = &bytes;
    zip::write(&members).unwrap()
}

fn unchecked_archive(content: &Fixture) -> Vec<u8> {
    // This fixture mode carries the supplied records without rewriting their contents.
    content.invalid_archive(&Json::object([("kind", Json::text("ref"))]))
}

#[test]
fn i3_raw_copy_option_matches_its_archive_member() {
    for (id, flag) in [("path-b-fresh-session-raw-off", true), ("path-b-fresh-session-raw-on", false)] {
        let bytes = golden(id).write().unwrap();
        let bad = edit_manifest(&bytes, |manifest| set(field_mut(manifest, "options"), "raw_copy", Json::Bool(flag)));
        assert_read_refused(&bad, FORMAT);
    }
}

#[test]
fn i3_include_logs_option_matches_its_archive_members() {
    for logs in [&[][..], &[("logs/one.log", b"synthetic log".as_slice())][..]] {
        let bytes = fresh_session().write_with(&[], logs).unwrap();
        let bad = edit_manifest(&bytes, |manifest| {
            set(field_mut(manifest, "options"), "include_logs", Json::Bool(logs.is_empty()))
        });
        assert_read_refused(&bad, FORMAT);
    }
}

#[test]
fn i3_manifest_refuses_old_draft_wrong_version_and_wrong_limits() {
    let bytes = fresh_session().write().unwrap();
    for (field, value) in [
        ("format", Json::text("c600migrate")),
        ("format_version", Json::Int(2)),
        ("limits", Json::text("c600-limits-2")),
    ] {
        assert_read_refused(&edit_manifest(&bytes, |manifest| set(manifest, field, value)), VERSION);
    }
}

#[test]
fn i3_manifest_dispatches_non_text_format_and_non_integer_version_before_shape() {
    let bytes = fresh_session().write().unwrap();
    for (field, value) in
        [("format", Json::Int(1)), ("format_version", Json::text("1")), ("format_version", Json::Bool(true))]
    {
        let bad = edit_manifest(&bytes, |manifest| {
            set(manifest, field, value);
            remove_field(manifest, "entries");
        });
        assert_read_refused(&bad, VERSION);
    }
}

#[test]
fn i3_manifest_refuses_model_mismatch_and_nonprivate_privacy() {
    let bytes = fresh_session().write().unwrap();
    for (field, value) in
        [("model_id", Json::Text("0".repeat(64))), ("privacy", Json::object([("publication", Json::text("public"))]))]
    {
        assert_read_refused(&edit_manifest(&bytes, |manifest| set(manifest, field, value)), FORMAT);
    }
}

#[test]
fn i3_manifest_refuses_extra_or_missing_fields() {
    let bytes = fresh_session().write().unwrap();
    assert_read_refused(&edit_manifest(&bytes, |manifest| set(manifest, "extra", Json::Null)), FORMAT);
    for field in ["format", "format_version", "producer"] {
        assert_read_refused(&edit_manifest(&bytes, |manifest| remove_field(manifest, field)), FORMAT);
    }
}

#[test]
fn i3_manifest_entries_and_members_must_be_sorted() {
    let bytes = fresh_session().write().unwrap();
    let bad = edit_manifest(&bytes, |manifest| {
        let Json::List(entries) = field_mut(manifest, "entries") else { panic!("fixture entries") };
        entries.swap(0, 1);
    });
    assert_read_refused(&bad, FORMAT);
    let mut members = zip::read(&bad).unwrap();
    members.swap(1, 2); // Now the manifest and members agree, but are both unsorted.
    assert_read_refused(&zip::write(&members).unwrap(), FORMAT);
}

#[test]
fn i3_manifest_must_be_first() {
    let bytes = fresh_session().write().unwrap();
    let mut members = zip::read(&bytes).unwrap();
    members.swap(0, 1);
    assert_read_refused(&zip::write(&members).unwrap(), FORMAT);
}

fn edit_conversion(content: &mut Fixture, edit: impl FnOnce(&mut Json)) {
    let mut record = parse(&content.records.bytes.remove(ref_sha(&content.conversion)).unwrap()).unwrap();
    edit(field_mut(&mut record, "payload"));
    content.conversion = content.records.keep(record);
}

fn edit_head_checkpoint(content: &mut Fixture, edit: impl FnOnce(&mut Json)) {
    let mut session = parse(&content.records.bytes.remove(&content.named[SESSION]).unwrap()).unwrap();
    let head = field_mut(&mut session, "head");
    let mut checkpoint = parse(&content.records.bytes.remove(ref_sha(head)).unwrap()).unwrap();
    edit(field_mut(&mut checkpoint, "payload"));
    *head = content.records.keep(checkpoint);
    let session = content.records.keep(session);
    content.named.insert(SESSION.into(), ref_sha(&session).to_owned());
    edit_conversion(content, |payload| set(payload, "target", session));
}

fn edit_filter_blob_ref(content: &mut Fixture, edit: impl FnOnce(&mut Json)) {
    let mut workspace = parse(&content.records.bytes.remove(&content.named[WORKSPACE]).unwrap()).unwrap();
    let value = field_mut(field_mut(&mut workspace, "payload"), "value");
    let mut filter = parse(&content.records.bytes.remove(ref_sha(value)).unwrap()).unwrap();
    edit(field_mut(field_mut(&mut filter, "payload"), "source"));
    *value = content.records.keep(filter);
    let workspace = content.records.keep(workspace);
    content.named.insert(WORKSPACE.into(), ref_sha(&workspace).to_owned());
}

#[test]
fn i3_blob_ref_refuses_tampered_stored_gzip_bytes() {
    let mut content = abandoned_branch();
    let bytes = content.write().unwrap();
    let mut members = zip::read(&bytes).unwrap();
    content.blobs[0][15] ^= 1; // Change the stored deflate block without changing its gzip trailer.
    members.iter_mut().find(|m| m.0.starts_with("blobs/")).unwrap().1 = &content.blobs[0];
    assert_read_refused(&zip::write(&members).unwrap(), DIGEST);

    let stored = digest_ref("bytes", &content.blobs[0]);
    edit_filter_blob_ref(&mut content, |reference| set(reference, "stored", stored));
    // Archive and stored BlobRef now agree. The gzip checksum still refuses the blob.
    assert_read_refused(&unchecked_archive(&content), DIGEST);
}

#[test]
fn i3_blob_ref_refuses_tampered_decoded_digest_or_size() {
    for (field, value) in [("decoded", digest_ref("bytes", b"wrong decoded payload")), ("decoded_bytes", nat_text(1))] {
        let mut content = abandoned_branch();
        edit_filter_blob_ref(&mut content, |reference| set(reference, field, value));
        assert_read_refused(&unchecked_archive(&content), DIGEST);
    }
}

#[test]
fn i3_blob_ref_refuses_unsupported_encoding() {
    let mut content = abandoned_branch();
    edit_filter_blob_ref(&mut content, |reference| set(reference, "encoding", Json::text("unknown")));
    assert_read_refused(&unchecked_archive(&content), FORMAT);
}

#[test]
fn i3_blob_carrier_must_be_correctly_named_and_referenced() {
    let mut content = abandoned_branch();
    let name = format!("blobs/{}", sha256_hex(&content.blobs[0]));
    let bad = content.invalid_archive(&Json::object([
        ("kind", Json::text("rename")),
        ("path", Json::Text(name)),
        ("to", Json::Text(format!("blobs/{}", "0".repeat(64)))),
    ]));
    assert_read_refused(&bad, DIGEST);

    content.blobs.push(b"unused carrier".to_vec());
    assert_read_refused(&unchecked_archive(&content), FORMAT);
}

#[test]
fn i3_checkpoint_blob_ref_encoding_and_nested_digest_must_match_raw_labels() {
    for (field, value) in [
        ("encoding", Json::text("c600-gzip-stored-1")),
        ("stored", Json::object([("role", Json::text("bytes"))])),
        ("decoded", Json::Int(1)),
    ] {
        let mut content = fresh_session();
        edit_head_checkpoint(&mut content, |payload| set(field_mut(field_mut(payload, "state"), "data"), field, value));
        content.blobs.push(b"also unused".to_vec());
        assert_read_refused(&unchecked_archive(&content), DIGEST);
    }
}

#[test]
fn i3_checkpoint_blob_ref_shape_is_checked_before_decoding_other_blobs() {
    let mut content = abandoned_branch();
    edit_head_checkpoint(&mut content, |payload| {
        remove_field(field_mut(field_mut(payload, "state"), "data"), "stored");
    });
    content.blobs[0][15] ^= 1;
    let stored = digest_ref("bytes", &content.blobs[0]);
    edit_filter_blob_ref(&mut content, |reference| set(reference, "stored", stored));
    assert_read_refused(&unchecked_archive(&content), FORMAT);
}

fn retained_workspace(content: &mut Fixture, exchange: &[u8], listed: bool) {
    edit_conversion(content, |payload| {
        let inputs = if listed { vec![digest_ref("bytes", exchange)] } else { Vec::new() };
        set(payload, "inputs", Json::List(inputs));
        set(
            payload,
            "outcomes",
            Json::List(vec![Json::object([
                ("item", Json::text(WORKSPACE)),
                ("status", Json::text("refused")),
                ("reason", Json::text("unsupported fixture exchange")),
            ])]),
        );
    });
}

#[test]
fn i3_retained_workspace_with_refused_status_is_opaque() {
    let mut content = fresh_session();
    let exchange = b"\xffrefused fixture exchange";
    retained_workspace(&mut content, exchange, true);
    let bytes = content.write_with(&[(WORKSPACE, exchange)], &[]).unwrap();
    let read = package::read(&bytes, model()).unwrap();
    assert_eq!(read.retained_workspace[WORKSPACE], exchange);
}

#[test]
fn i3_retained_workspace_is_refused_when_missing_from_conversion_inputs() {
    let mut content = fresh_session();
    let exchange = b"\xffrefused fixture exchange";
    retained_workspace(&mut content, exchange, true);
    let bytes = content.write_with(&[(WORKSPACE, exchange)], &[]).unwrap();
    retained_workspace(&mut content, exchange, false);
    assert_eq!(content.write_with(&[(WORKSPACE, exchange)], &[]).unwrap_err().code, FORMAT);
    let mut members = zip::read(&bytes).unwrap();
    let mut manifest = parse(members.remove(0).1).unwrap();
    let old = ref_sha(get(&manifest, "conversion"));
    let entry_name = format!("records/{old}.json");
    let new = ref_sha(&content.conversion);
    let record_path = format!("records/{new}.json");
    let record = &content.records.bytes[new];
    *members.iter_mut().find(|m| m.0 == entry_name).unwrap() = (&record_path, record);
    members.sort_by_key(|m| m.0);
    let Json::List(entries) = field_mut(&mut manifest, "entries") else { panic!("fixture entries") };
    let entry = entries.iter_mut().find(|e| text(e, "path") == entry_name).unwrap();
    set(entry, "path", Json::text(&record_path));
    set(entry, "bytes", nat_text(record.len() as u128));
    set(entry, "sha256", Json::text(new));
    entries.sort_by(|a, b| text(a, "path").cmp(text(b, "path")));
    set(&mut manifest, "conversion", content.conversion);
    let raw = canonical(&manifest);
    members.insert(0, ("manifest.json", &raw));
    assert_read_refused(&zip::write(&members).unwrap(), FORMAT);
}

fn word_step(letters: &[i32]) -> Json {
    Json::object([
        ("kind", Json::text("word")),
        ("moves", Json::List(letters.iter().map(|&letter| Json::Int(i64::from(letter))).collect())),
    ])
}

fn recipe_ref(content: &mut Fixture, steps: Vec<Json>, word: &[i32], edit: impl FnOnce(&mut Json)) -> Json {
    let expansion: Vec<_> = word.iter().flat_map(|letter| letter.to_le_bytes()).collect();
    let mut recipe = Json::object([
        ("steps", Json::List(steps)),
        ("primitive_count", nat_text(word.len() as u128)),
        ("expansion", digest_ref("recipe_expansion", &expansion)),
        ("contract", Json::object([("version", Json::text("1")), ("source", digest_ref("source", b"fixture"))])),
    ]);
    edit(&mut recipe);
    content.records.wire("recipe", recipe, 1)
}

fn event(id: &str, parent: Option<&str>, value: Json, hashes: &[String]) -> Json {
    let digest = |sha: &str| Json::object([("role", Json::text("labels")), ("sha256", Json::text(sha))]);
    Json::object([
        ("id", Json::text(id)),
        ("parent", parent.map_or(Json::Null, Json::text)),
        ("value", value),
        ("pre", digest(&hashes[0])),
        ("post", digest(&hashes[1])),
        ("preferences", Json::Null),
    ])
}

fn install_path(content: &mut Fixture, head: &'static str, events: Vec<Json>, state: package::ReplayedPath) {
    content.head = head;
    content.labels[0] = state.labels.iter().flat_map(|label| label.to_le_bytes()).collect();
    let labels = &content.labels[0];
    let state = Json::object([("digest", digest_ref("labels", labels)), ("data", blob(labels))]);
    let path = content.records.wire(
        "replay-path",
        Json::object([("root", Json::Null), ("head", Json::text(head)), ("events", Json::List(events))]),
        1,
    );
    let old = content.named.insert(PATHS.into(), ref_sha(&path).to_owned()).unwrap();
    content.records.bytes.remove(&old).unwrap();
    edit_head_checkpoint(content, |checkpoint| {
        set(checkpoint, "path", path);
        set(checkpoint, "state", state);
    });
}

fn one_event_fixture(
    steps: Vec<Json>,
    word: &[i32],
    edit_recipe: impl FnOnce(&mut Json),
    edit_events: impl FnOnce(&mut Vec<Json>),
) -> Fixture {
    let mut content = fresh_session();
    let reference = recipe_ref(&mut content, steps, word, edit_recipe);
    let state = model().replay(&[word]).unwrap();
    let mut events = vec![event("1", None, reference, &state.boundary_sha256)];
    edit_events(&mut events);
    install_path(&mut content, "1", events, state);
    content
}

/// A package of the events `1`, `2` and `3` on one path and `4` beside `3`. It offers a checkpoint at the solved start and at
/// every event, of which the one numbered `wrong` holds the labels of another state, with their right digests.
fn path_fixture(wrong: Option<usize>) -> Fixture {
    let mut content = fresh_session();
    let words: [&[i32]; 4] = [&[1, 2], &[3], &[-4], &[5]];
    let paths: [&[usize]; 5] = [&[], &[0], &[0, 1], &[0, 1, 2], &[0, 1, 3]];
    let states: Vec<_> = paths
        .iter()
        .map(|path| model().replay(&path.iter().map(|&at| words[at]).collect::<Vec<_>>()).unwrap())
        .collect();
    let ids = ["1", "2", "3", "4"];
    let events: Vec<_> = (0..4)
        .map(|at| {
            let value = recipe_ref(&mut content, vec![word_step(words[at])], words[at], |_| {});
            let path = paths[at + 1];
            let parent = path.len().checked_sub(2).map(|before| ids[path[before]]);
            let hashes = &states[at + 1].boundary_sha256;
            event(ids[at], parent, value, &hashes[hashes.len() - 2..])
        })
        .collect();
    let head = model().replay(&[words[0], words[1], words[2]]).unwrap();
    install_path(&mut content, "3", events.clone(), head);

    let mut head = Json::Null;
    edit_head_checkpoint(&mut content, |checkpoint| head = checkpoint.clone());
    let mut offered = Vec::new();
    for (at, state) in states.iter().enumerate() {
        let state = if wrong == Some(at) { &states[(at + 1) % states.len()] } else { state };
        let labels: Vec<u8> = state.labels.iter().flat_map(|label| label.to_le_bytes()).collect();
        let point = at.checked_sub(1).map_or("", |event| ids[event]);
        let path =
            Json::object([("root", Json::Null), ("head", Json::text(point)), ("events", Json::List(events.clone()))]);
        let mut checkpoint = head.clone();
        set(&mut checkpoint, "id", Json::Text(format!("saved-{at}")));
        set(&mut checkpoint, "path", content.records.wire("replay-path", path, 1));
        let state = Json::object([("digest", digest_ref("labels", &labels)), ("data", blob(&labels))]);
        set(&mut checkpoint, "state", state);
        offered.push(content.records.wire("checkpoint", checkpoint, 1));
        content.labels.push(labels);
    }
    let mut session = parse(&content.records.bytes.remove(&content.named[SESSION]).unwrap()).unwrap();
    set(&mut session, "checkpoints", Json::List(offered));
    let session = content.records.keep(session);
    content.named.insert(SESSION.into(), ref_sha(&session).to_owned());
    edit_conversion(&mut content, |payload| set(payload, "target", session));
    content
}

/// The first, a middle and the last of the checkpoints on the head's path, and the one beside it.
#[test]
fn a_wrong_checkpoint_is_refused_wherever_it_stands_on_a_path() {
    let bytes = path_fixture(None).write().unwrap();
    let read = package::read(&bytes, model()).unwrap();
    let heads: Vec<_> = read.checkpoints.iter().map(|checkpoint| checkpoint.head_event_id.as_str()).collect();
    assert_eq!(heads, ["3", "", "1", "2", "3", "4"]);
    // Every path counts in full, as the format's vectors have it.
    assert_eq!(read.replayed_letters, 4 + (2 + 3 + 4 + 4));
    for wrong in 0..5 {
        let bytes = path_fixture(Some(wrong)).write().unwrap();
        assert_eq!(package::read(&bytes, model()).err().map(|e| e.code), Some(CHECKPOINT_REPLAY), "{wrong}");
    }
}

#[test]
fn i3_replay_refuses_a_reversed_path() {
    let mut content = fresh_session();
    let first = recipe_ref(&mut content, vec![word_step(&[1])], &[1], |_| {});
    let last = recipe_ref(&mut content, vec![word_step(&[2])], &[2], |_| {});
    let state = model().replay(&[&[1], &[2]]).unwrap();
    let events = vec![
        event("1", None, last, &state.boundary_sha256[..2]),
        event("2", Some("1"), first, &state.boundary_sha256[1..]),
    ];
    install_path(&mut content, "2", events, state);
    assert_read_refused(&unchecked_archive(&content), CHECKPOINT_REPLAY);
}

#[test]
fn i3_replay_refuses_bad_pre_or_post_digest() {
    for field in ["pre", "post"] {
        let content = one_event_fixture(
            vec![word_step(&[1])],
            &[1],
            |_| {},
            |events| set(&mut events[0], field, digest_ref("labels", b"wrong state")),
        );
        assert_read_refused(&unchecked_archive(&content), CHECKPOINT_REPLAY);
    }
}

#[test]
fn i3_replay_refuses_bad_recipe_primitive_count_or_expansion() {
    for (field, value) in [("primitive_count", nat_text(2)), ("expansion", digest_ref("recipe_expansion", b"wrong"))] {
        let content = one_event_fixture(vec![word_step(&[1])], &[1], |recipe| set(recipe, field, value), |_| {});
        assert_read_refused(&unchecked_archive(&content), DIGEST);
    }
}

#[test]
fn i3_replay_refuses_an_uncovered_event() {
    let content = one_event_fixture(
        vec![word_step(&[1])],
        &[1],
        |_| {},
        |events| {
            let mut extra = events[0].clone();
            set(&mut extra, "id", Json::text("unoffered"));
            events.push(extra);
        },
    );
    assert_read_refused(&unchecked_archive(&content), FORMAT);
}

#[test]
fn i3_star_step_replays_and_refuses_a_malformed_star() {
    let mut star = Json::object([
        ("kind", Json::text("star")),
        ("orbit", Json::Int(0)),
        ("node", Json::Int(0)),
        ("sign", Json::Int(-1)),
    ]);
    let word = model().expand_recipe(&Json::List(vec![star.clone()])).unwrap();
    let content = one_event_fixture(vec![star.clone()], &word, |_| {}, |_| {});
    let bytes = content.write().unwrap();
    let read = package::read(&bytes, model()).unwrap();
    assert_eq!(read.replayed_letters, word.len() as u128);
    assert_eq!(read.checkpoints[0].labels, content.labels[0]);

    set(&mut star, "sign", Json::Int(0));
    let content = one_event_fixture(vec![star], &word, |_| {}, |_| {});
    assert_read_refused(&unchecked_archive(&content), CANON);
}

#[test]
fn i3_recipe_refuses_zero_or_257_steps() {
    for steps in [vec![], vec![word_step(&[1]); 257]] {
        let content = one_event_fixture(steps, &[1], |_| {}, |_| {});
        assert_read_refused(&unchecked_archive(&content), SIZE);
    }
}

#[test]
fn i3_recipe_refuses_over_three_million_primitives() {
    let mut steps = vec![word_step(&vec![1; 100_000]); 30];
    steps.push(word_step(&[1]));
    let content = one_event_fixture(steps, &[1], |_| {}, |_| {});
    assert_read_refused(&unchecked_archive(&content), SIZE);
}
