//! Boundary tests for `c600-log`: kernel recipe bounds, legacy 0.4 proof log limits (entries, primitives,
//! stored/decoded bytes), MPUlt native log limits, native `.c600log` wire limits, and explicit jumbling refusal.

mod common;

use std::sync::OnceLock;

use c600_kernel::json::{self, Value};
use c600_kernel::{IdentityBlock, Kernel, Puzzle};
use c600_log::c600::{self, Compression};
use c600_log::mpult::{self, NativeProfile};
use c600_log::{code, compile, wire, write, Gate, GateResult, Log, Recorder};

use common::{fixture, kernel};

fn profile() -> &'static NativeProfile {
    static PROFILE: OnceLock<NativeProfile> = OnceLock::new();
    PROFILE.get_or_init(|| {
        let bytes = mpult::profile_bytes(&fixture("mpult-profile.json.gz")).expect("profile fixture gunzips");
        NativeProfile::read(kernel(), &bytes).expect("profile reads")
    })
}

fn word_step(moves: Vec<i64>) -> Value {
    json::object([
        ("kind", Value::String("word".into())),
        ("moves", Value::Array(moves.into_iter().map(Value::Int).collect())),
    ])
}

fn star_step(orbit: i64, node: i64, sign: i64) -> Value {
    json::object([
        ("kind", Value::String("star".into())),
        ("orbit", Value::Int(orbit)),
        ("node", Value::Int(node)),
        ("sign", Value::Int(sign)),
    ])
}

/// Builds a compact recipe whose exact expansion length is `target` primitives using orbit-34 stars (12,286+ turns
/// each, evaluated via cached star nets in milliseconds) plus at most one small word step.
fn exact_primitives_recipe(k: &Kernel, target: usize) -> Value {
    let one_star = star_step(34, 0, 1);
    let star_len = k.recipe(&Value::Array(vec![one_star.clone()])).expect("orbit 34 star").primitive_count();
    let count = target / star_len;
    let rem = target % star_len;
    let mut steps = vec![one_star; count];
    if rem > 0 {
        let mut moves = Vec::with_capacity(rem);
        for i in 0..rem {
            moves.push(if i % 2 == 0 { 1 } else { -1 });
        }
        steps.push(word_step(moves));
    }
    Value::Array(steps)
}

#[test]
fn word_length_100000_passes_and_100001_or_0_refuses_without_changing_recorder() {
    let k = kernel();
    let mut rec = Recorder::new(k);
    let start_digest = rec.state().digest().to_owned();

    // 0 letters -> refused, nothing recorded
    let empty = Value::Array(vec![word_step(vec![])]);
    let err = rec.commit(&empty, "hand", "empty", None).unwrap_err();
    assert_eq!(err.code, code::RECIPE_SHAPE);
    assert_eq!(rec.state().digest(), start_digest);
    assert_eq!(rec.head(), None);

    // 100,001 letters -> refused, nothing recorded
    let over: Vec<i64> = (0..100_001).map(|i| if i % 2 == 0 { 1 } else { -1 }).collect();
    let err = rec.commit(&Value::Array(vec![word_step(over)]), "hand", "over", None).unwrap_err();
    assert_eq!(err.code, code::RECIPE_SHAPE);
    assert_eq!(rec.state().digest(), start_digest);
    assert_eq!(rec.head(), None);

    // Exactly 100,000 letters -> succeeds and compiles intact
    let exact: Vec<i64> = (0..100_000).map(|i| if i % 2 == 0 { 1 } else { -1 }).collect();
    let id = rec.commit(&Value::Array(vec![word_step(exact)]), "hand", "exact", None).unwrap();
    assert_eq!(rec.head(), Some(id.as_str()));
    let log = rec.finish();
    assert_eq!(log.moves.len(), 1);
    let bytes = write(&log).unwrap();
    let compiled = compile(k, &bytes);
    assert!(compiled.passed(), "{:#?}", compiled.problems());
    let exported = c600::export(k, &compiled, Compression::None).unwrap();
    let checked = c600::check(k, &exported).unwrap();
    assert_eq!(checked.primitive_count, 100_000);
}

#[test]
fn recipe_steps_256_passes_and_257_or_0_refuses_without_changing_recorder() {
    let k = kernel();
    let mut rec = Recorder::new(k);
    let start_digest = rec.state().digest().to_owned();

    let err = rec.commit(&Value::Array(vec![]), "hand", "zero", None).unwrap_err();
    assert_eq!(err.code, code::RECIPE_SHAPE);
    assert_eq!(rec.head(), None);

    let steps_257 = Value::Array((0..257).map(|i| word_step(vec![if i % 2 == 0 { 1 } else { -1 }])).collect());
    let err = rec.commit(&steps_257, "hand", "s257", None).unwrap_err();
    assert_eq!(err.code, code::RECIPE_SHAPE);
    assert_eq!(rec.state().digest(), start_digest);
    assert_eq!(rec.head(), None);

    let steps_256 = Value::Array((0..256).map(|i| word_step(vec![if i % 2 == 0 { 1 } else { -1 }])).collect());
    let id = rec.commit(&steps_256, "hand", "s256", None).unwrap();
    assert_eq!(rec.head(), Some(id.as_str()));
    let bytes = write(&rec.finish()).unwrap();
    let compiled = compile(k, &bytes);
    assert!(compiled.passed(), "{:#?}", compiled.problems());
}

#[test]
fn recipe_primitives_3000000_passes_and_3000001_refuses_without_changing_recorder() {
    let k = kernel();
    let mut rec = Recorder::new(k);
    let start_digest = rec.state().digest().to_owned();

    let over = exact_primitives_recipe(k, 3_000_001);
    let err = rec.commit(&over, "hand", "over3m", None).unwrap_err();
    assert_eq!(err.code, code::PRIMITIVE_CEILING);
    assert_eq!(rec.state().digest(), start_digest);
    assert_eq!(rec.head(), None);

    let exact = exact_primitives_recipe(k, 3_000_000);
    let id = rec.commit(&exact, "hand", "exact3m", None).unwrap();
    assert_eq!(rec.head(), Some(id.as_str()));
    let compiled = compile(k, &write(&rec.finish()).unwrap());
    assert!(compiled.passed(), "{:#?}", compiled.problems());
}

#[test]
fn legacy_c600_transactions_10000_passes_and_10001_refuses_with_count_fixtures() {
    let k = kernel();
    let solved = k.solved().digest().to_owned();

    // Count fixtures on c600::validate: 10,000 passes the MAX_TRANSACTIONS cap (advancing to events[0] shape check ->
    // PERSISTENCE_FORMAT, not PERSISTENCE_SIZE); 10,001 is refused immediately at "events" with PERSISTENCE_SIZE.
    let make_count_fixture = |count: usize| {
        json::object([
            ("events", Value::Array(vec![Value::Null; count])),
            ("final_state", Value::String(solved.clone())),
            ("format", Value::String(c600::FORMAT.into())),
            ("model_id", Value::String(k.identity().model_id)),
            ("native_windows_equivalence", Value::Bool(false)),
            ("prefs", json::object([])),
            ("root", Value::String("labelled_identity".into())),
        ])
    };
    let at_cap_err = c600::validate(k, &make_count_fixture(c600::MAX_TRANSACTIONS)).unwrap_err();
    assert_eq!(at_cap_err.code, code::PERSISTENCE_FORMAT, "10,000 passes transaction count cap");
    assert_eq!(at_cap_err.at, "events[0]");

    let over_cap_err = c600::validate(k, &make_count_fixture(c600::MAX_TRANSACTIONS + 1)).unwrap_err();
    assert_eq!(over_cap_err.code, code::PERSISTENCE_SIZE);
    assert_eq!(over_cap_err.at, "events");
    assert_eq!(over_cap_err.message, "Interactive import is capped at 10,000 transactions");
}

#[test]
fn legacy_c600_primitives_2000000_passes_and_2000001_refuses_on_export_and_validate() {
    let k = kernel();
    let recipe_2m = exact_primitives_recipe(k, c600::MAX_PRIMITIVES as usize);
    let mut rec = Recorder::new(k);
    rec.commit(&recipe_2m, "hand", "2m", None).unwrap();
    let compiled = compile(k, &write(&rec.finish()).unwrap());
    assert!(compiled.passed(), "{:#?}", compiled.problems());
    let exported = c600::export(k, &compiled, Compression::None).unwrap();
    let plan = c600::check(k, &exported).unwrap();
    assert_eq!(plan.primitive_count, c600::MAX_PRIMITIVES);

    // One more primitive (2,000,001 total) -> refused on export AND on validate/check
    let mut rec_over = Recorder::new(k);
    rec_over.commit(&recipe_2m, "hand", "2m", None).unwrap();
    rec_over.commit(&Value::Array(vec![word_step(vec![1])]), "hand", "plus1", None).unwrap();
    let compiled_over = compile(k, &write(&rec_over.finish()).unwrap());
    assert!(compiled_over.passed());
    let err = c600::export(k, &compiled_over, Compression::None).unwrap_err();
    assert_eq!(err.code, code::PERSISTENCE_SIZE);
    assert_eq!(err.at, "events");

    // Validate 2,000,001 primitives directly
    let mut parsed = c600::decode(&exported).unwrap();
    let extra_event = json::object([
        ("assistance", Value::String("manual".into())),
        ("id", Value::Int(2)),
        ("note", Value::String(String::new())),
        ("post", Value::String(plan.state.digest().to_owned())),
        ("pre", Value::String(plan.state.digest().to_owned())),
        ("primitive_count", Value::String("1".into())),
        ("recipe", Value::Array(vec![word_step(vec![1])])),
        ("stars", Value::Int(0)),
    ]);
    if let Value::Object(fields) = &mut parsed {
        if let Some(Value::Array(events)) = fields.get_mut("events") {
            events.push(extra_event);
        }
    }
    let err = c600::validate(k, &parsed).unwrap_err();
    assert_eq!(err.code, code::PERSISTENCE_SIZE);
    assert_eq!(err.at, "events[1].recipe");
}

#[test]
fn legacy_c600_stored_16mib_and_decoded_24mib_boundaries_refuse_one_over() {
    let k = kernel();
    // 0 bytes -> refused
    assert_eq!(c600::decode(&[]).unwrap_err().code, code::PERSISTENCE_SIZE);

    // 16 MiB + 1 stored bytes -> refused
    let over_stored = vec![b' '; c600::MAX_LOG_BYTES + 1];
    let err = c600::decode(&over_stored).unwrap_err();
    assert_eq!(err.code, code::PERSISTENCE_SIZE);
    assert_eq!(err.at, "bytes");

    // 24 MiB decoded JSON passes validate; 24 MiB + 1 decoded JSON refuses in validate (python_size)
    let solved = k.solved().digest().to_owned();
    let base_record = |pad_len: usize| {
        json::object([
            ("events", Value::Array(vec![])),
            ("final_state", Value::String(solved.clone())),
            ("format", Value::String(c600::FORMAT.into())),
            ("model_id", Value::String(k.identity().model_id)),
            ("native_windows_equivalence", Value::Bool(false)),
            ("prefs", json::object([("p", Value::String("a".repeat(pad_len)))])),
            ("root", Value::String("labelled_identity".into())),
        ])
    };
    let base_len = base_record(0).canonical().len();
    let exact_pad = c600::MAX_JSON_BYTES - base_len;
    let at_limit = base_record(exact_pad);
    assert_eq!(at_limit.canonical().len(), c600::MAX_JSON_BYTES);
    assert!(c600::validate(k, &at_limit).is_ok());

    let one_over = base_record(exact_pad + 1);
    assert_eq!(one_over.canonical().len(), c600::MAX_JSON_BYTES + 1);
    let err = c600::validate(k, &one_over).unwrap_err();
    assert_eq!(err.code, code::PERSISTENCE_SIZE);
    assert_eq!(err.at, "record");
}

#[test]
fn legacy_and_native_logs_for_jumbling_puzzle_are_refused() {
    let k = kernel();
    let solved = k.solved().digest().to_owned();

    // 1) Legacy 0.4 proof log with a jumbling model_id -> refused with IDENTITY_MISMATCH
    let jumble_c600 = json::object([
        ("events", Value::Array(vec![])),
        ("final_state", Value::String(solved.clone())),
        ("format", Value::String(c600::FORMAT.into())),
        ("model_id", Value::String("600-cell-jumbling-model".into())),
        ("native_windows_equivalence", Value::Bool(false)),
        ("prefs", json::object([])),
        ("root", Value::String("labelled_identity".into())),
    ]);
    let err = c600::check(k, jumble_c600.canonical().as_bytes()).unwrap_err();
    assert_eq!(err.code, code::IDENTITY_MISMATCH);
    assert_eq!(err.at, "model_id");

    // 2) Native .c600log carrying a Puzzle::Jumbling identity block -> compile fails ModelMatch, read-only, no state
    let jumble_id = IdentityBlock {
        puzzle: Puzzle::Jumbling,
        model_id: k.identity().model_id,
        menu_id: Some("a".repeat(64)),
        menu_order: Some("b".repeat(64)),
        contract_rev: Some("jumble-1".into()),
    };
    let jumble_log = Log::new(jumble_id, &solved);
    let bytes = write(&jumble_log).unwrap();
    let compiled = compile(k, &bytes);
    assert!(!compiled.passed());
    assert!(compiled.read_only());
    assert!(compiled.state().is_none());
    assert_eq!(compiled.gate(Gate::ModelMatch), GateResult::Failed);
    assert_eq!(compiled.problems()[0].code, code::IDENTITY_MISMATCH);
    // Exporting that unbound jumbling compile as a 0.4 proof log is refused too
    assert_eq!(c600::export(k, &compiled, Compression::None).unwrap_err().code, code::IDENTITY_MISMATCH);

    // 3) MPUlt log naming a jumbling puzzle -> refused with IDENTITY_MISMATCH
    let mut mpult_bytes = mpult::serialize(&profile().colors(&k.solved()), &[], 0, 0, 0);
    let mpult_text = String::from_utf8(mpult_bytes).unwrap().replacen("600-cell-Full", "600-cell-Jumble", 1);
    mpult_bytes = mpult_text.into_bytes();
    let err = mpult::check(k, profile(), &mpult_bytes).unwrap_err();
    assert_eq!(err.code, code::IDENTITY_MISMATCH);
}

#[test]
fn mpult_limits_entries_20000_moves_10000_and_16mib_bytes() {
    let k = kernel();
    let p = profile();
    let solved_colors = p.colors(&k.solved());

    // 0 bytes and 16 MiB + 1 bytes -> refused
    assert_eq!(mpult::check(k, p, &[]).unwrap_err().code, code::PERSISTENCE_SIZE);
    let over_bytes = vec![b' '; mpult::MAX_LOG_BYTES + 1];
    assert_eq!(mpult::check(k, p, &over_bytes).unwrap_err().code, code::PERSISTENCE_SIZE);

    // 20,000 sequence entries (10,000 empty macro pairs, 0 moves) -> accepted; 20,001 -> refused
    let entries_20k: Vec<String> =
        (0..mpult::MAX_ENTRIES / 2).flat_map(|_| ["m[".to_owned(), "m]".to_owned()]).collect();
    let bytes_20k = mpult::serialize(&solved_colors, &entries_20k, 0, 0, 0);
    let plan = mpult::check(k, p, &bytes_20k).unwrap();
    assert_eq!(plan.sequence_entries, mpult::MAX_ENTRIES as u64);

    let mut entries_over = entries_20k;
    entries_over.push("m[".to_owned());
    let bytes_over = mpult::serialize(&solved_colors, &entries_over, 0, 0, 0);
    assert_eq!(mpult::check(k, p, &bytes_over).unwrap_err().code, code::PERSISTENCE_SIZE);

    // 10,000 native moves -> export succeeds (header reports 10000) and check passes the MAX_MOVES cap (count fixture
    // with perturbed CRC hits DIGEST_MISMATCH after passing MAX_MOVES, avoiding 10,000 debug replays); 10,001 -> refused
    // on both export & check with PERSISTENCE_SIZE.
    let mut rec = Recorder::new(k);
    let moves_10k: Vec<i64> = (0..mpult::MAX_MOVES).map(|i| if i % 2 == 0 { 1 } else { -1 }).collect();
    rec.commit(&Value::Array(vec![word_step(moves_10k)]), "hand", "10k", None).unwrap();
    let compiled_10k = compile(k, &write(&rec.finish()).unwrap());
    let exported_10k = mpult::export(k, p, &compiled_10k, Some(0)).unwrap();
    let exported_text = String::from_utf8(exported_10k).unwrap();
    assert!(exported_text.starts_with("MPUltimate v1 600-cell-Full 10000 0 10000\n"));
    let bad_crc: String =
        exported_text.lines().map(|l| if l.starts_with("#CRC ") { "#CRC 0" } else { l }).collect::<Vec<_>>().join("\n")
            + "\n";
    let at_move_cap = mpult::check(k, p, bad_crc.as_bytes()).unwrap_err();
    assert_eq!(at_move_cap.code, code::DIGEST_MISMATCH, "10,000 moves passes MAX_MOVES gate");

    let mut rec_over = Recorder::new(k);
    let moves_over: Vec<i64> = (0..=mpult::MAX_MOVES).map(|i| if i % 2 == 0 { 1 } else { -1 }).collect();
    rec_over.commit(&Value::Array(vec![word_step(moves_over)]), "hand", "10001", None).unwrap();
    let compiled_over = compile(k, &write(&rec_over.finish()).unwrap());
    assert_eq!(mpult::export(k, p, &compiled_over, Some(0)).unwrap_err().code, code::PERSISTENCE_SIZE);

    // Check 10,001 moves directly in mpult::check (refused at MAX_MOVES before CRC or replay)
    let first_token = exported_text
        .split_once("\n*\n")
        .unwrap()
        .1
        .split_whitespace()
        .find(|t| !matches!(*t, "m|" | "m[" | "m]" | "."))
        .unwrap()
        .to_owned();
    let tokens_over = vec![first_token; mpult::MAX_MOVES + 1];
    let bytes_moves_over = mpult::serialize(&solved_colors, &tokens_over, 0, 0, 0);
    assert_eq!(mpult::check(k, p, &bytes_moves_over).unwrap_err().code, code::PERSISTENCE_SIZE);
}

#[test]
fn native_wire_limits_stored_decoded_depth_and_gzip_threshold() {
    // RECORD_STORED + 1 refused immediately by wire::decode
    let over_stored = vec![b' '; wire::RECORD_STORED + 1];
    let err = wire::decode(&over_stored).unwrap_err();
    assert_eq!(err.code, code::PERSISTENCE_SIZE);
    assert_eq!(err.at, "bytes");

    // JSON_DEPTH: 64 passes, 65 refuses on encode and decode
    let mut nested = Value::Null;
    for _ in 0..wire::JSON_DEPTH {
        nested = Value::Array(vec![nested]);
    }
    let encoded_64 = wire::encode(&nested).unwrap();
    assert_eq!(wire::decode(&encoded_64).unwrap(), nested);

    let nested_65 = Value::Array(vec![nested]);
    assert_eq!(wire::encode(&nested_65).unwrap_err().code, code::PERSISTENCE_SIZE);
    let mut raw_65 = format!("{}{}\n", "[".repeat(65), "]".repeat(65)).into_bytes();
    raw_65[65..65].copy_from_slice(&[]);
    assert_eq!(wire::decode(&raw_65).unwrap_err().code, code::PERSISTENCE_SIZE);

    // GZIP_THRESHOLD: 250,000 raw vs 250,001 stored gzip
    let at_raw = Value::String("x".repeat(wire::GZIP_THRESHOLD - 3)); // "" + \n = 3 bytes
    let raw_bytes = wire::encode(&at_raw).unwrap();
    assert_eq!(raw_bytes.len(), wire::GZIP_THRESHOLD);
    assert!(!raw_bytes.starts_with(&[0x1f, 0x8b]));
    assert_eq!(wire::decode(&raw_bytes).unwrap(), at_raw);
    assert_eq!(wire::decode(&wire::gzip_stored(&raw_bytes)).unwrap_err().code, code::NONCANONICAL);

    let at_gz = Value::String("x".repeat(wire::GZIP_THRESHOLD - 2));
    let gz_bytes = wire::encode(&at_gz).unwrap();
    assert!(gz_bytes.starts_with(&[0x1f, 0x8b]));
    assert_eq!(wire::decode(&gz_bytes).unwrap(), at_gz);
    assert_eq!(wire::decode(&wire::json_bytes(&at_gz).unwrap()).unwrap_err().code, code::NONCANONICAL);

    // RECORD_DECODED: 67,108,864 passes encode; 67,108,865 refuses on encode and decode
    let at_dec = Value::String("a".repeat(wire::RECORD_DECODED - 3));
    let encoded_dec = wire::encode(&at_dec).unwrap();
    assert!(encoded_dec.len() <= wire::RECORD_STORED);
    let over_dec = Value::String("a".repeat(wire::RECORD_DECODED - 2));
    assert_eq!(wire::encode(&over_dec).unwrap_err().code, code::PERSISTENCE_SIZE);
    let over_dec_gz = wire::gzip_stored(&wire::json_bytes(&over_dec).unwrap());
    assert_eq!(wire::decode(&over_dec_gz).unwrap_err().code, code::PERSISTENCE_SIZE);
}
