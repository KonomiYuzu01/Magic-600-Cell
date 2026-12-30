//! V1-03 test suite: bounded pre-allocation decoding, schema-positional canonical decoding, host `TokenTable`
//! validation, blocked-measurement suppression across labels/tables/picks, all record limits at and one above
//! boundary, exact value kinds, and real `c600-check` + child-process execution of `capmap.6cs` and `heightmap.6cs`.

mod clock;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use c600_digest::sha256_hex;
use c600_jumble::observe::cuts::rim_summary;
use c600_jumble::observe::heights as jumble_heights;
use c600_jumble::state::State as JumbleState;
use c600_kernel::json::{self, Value as JsonValue};
use c600_run::approx::Approx;
use c600_run::encode::encode;
use c600_run::interp::{Host, Request, RowTariff, Sink};
use c600_run::meter::Outcome;
use c600_run::value::{parse_integer, parse_ratio, q5_of, Ratio, Value};
use c600_runtime::parent::{Config, Runtime};
use c600_runtime::{run_in_process, Ended, Job, JobOptions};
use c600_shell_host::panels::layout::{encode_scale, EncodedInk};
use c600_shell_host::panels::record::{
    chart_token_table, decode, decode_canonical, decode_sink, make_token_table, record_value, resolve_columns,
    validate, CellValue, ExactNumber, ObjectKind, RefusalKind, ResolvedLink, RowStatus, SubjectBounds, ViewLayout,
    MAX_CANONICAL_OUTPUT_BYTES, MAX_CAPS, MAX_COLOUR_BUCKETS, MAX_EDGES, MAX_EXACT_DIGITS, MAX_LABEL_BYTES,
    MAX_PIECES, MAX_RADII_THRESHOLDS, MAX_ROWS, MAX_ROW_FIELDS, MAX_TEXT_BYTES, MAX_TOTAL_LABEL_BYTES,
};
use c600_shell_host::preload::load_exact;
use c600_shell_host::VIEW_LIMITS;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn fixture_bytes(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/views").join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()))
}

fn rim_json_to_run_value(rim: &JsonValue) -> Value {
    let complete = matches!(rim.get("complete"), Some(JsonValue::Bool(true)));
    let rows = rim.get("rows").and_then(JsonValue::as_array).expect("rim_summary has rows");
    let run_rows: Vec<Value> = rows
        .iter()
        .map(|row| {
            let cap = row.get("cap").and_then(JsonValue::as_i64).expect("cap");
            let status = row.get("status").and_then(JsonValue::as_str).expect("status");
            let nc = match row.get("N_c").and_then(JsonValue::as_i64) {
                Some(n) => Value::list(vec![Value::int(n)]),
                None => Value::list(vec![]),
            };
            Value::record(vec![("N_c", nc), ("cap", Value::int(cap)), ("status", Value::text(status))])
        })
        .collect();
    Value::record(vec![("complete", Value::Bool(complete)), ("rows", Value::list(run_rows))])
}

fn heights_json_to_run_value(heights: &JsonValue) -> Value {
    let lattice_key = heights.get("lattice_key").and_then(JsonValue::as_str).expect("lattice_key");
    let poses_obj = heights.get("poses").and_then(JsonValue::as_object).expect("poses");
    let entries: Vec<(Value, Value)> = poses_obj
        .iter()
        .map(|(k, v)| {
            let domain = v.get("domain").and_then(JsonValue::as_str).expect("domain");
            let count = v.get("count").and_then(JsonValue::as_i64).expect("count");
            let hs: Vec<Value> = v
                .get("heights")
                .and_then(JsonValue::as_array)
                .expect("heights")
                .iter()
                .map(|x| Value::int(x.as_i64().expect("height int")))
                .collect();
            let bs: Vec<Value> = v
                .get("branches")
                .and_then(JsonValue::as_array)
                .expect("branches")
                .iter()
                .map(|x| Value::int(x.as_i64().expect("branch int")))
                .collect();
            let val = Value::record(vec![
                ("branches", Value::list(bs)),
                ("count", Value::int(count)),
                ("domain", Value::text(domain)),
                ("heights", Value::list(hs)),
            ]);
            (Value::text(k), val)
        })
        .collect();
    Value::record(vec![("lattice_key", Value::text(lattice_key)), ("poses", Value::map(entries))])
}

struct ViewScriptHost {
    snapshots: BTreeMap<String, Value>,
    published: Vec<(Value, Vec<u8>)>,
}

impl ViewScriptHost {
    fn new(query: &str, value: Value) -> ViewScriptHost {
        let mut snapshots = BTreeMap::new();
        snapshots.insert(query.to_owned(), value);
        ViewScriptHost { snapshots, published: Vec::new() }
    }
}

impl Host for ViewScriptHost {
    fn tariff(&mut self, request: &Request) -> Result<RowTariff, &'static str> {
        match request {
            Request::Snapshot { query, .. } => {
                let value = self.snapshots.get(*query).ok_or(c600_run::meter::code::NOT_GRANTED)?;
                Ok(RowTariff { kernel_cost: 1, result_bound: value.size().saturating_add(1024) })
            }
            _ => Err(c600_run::meter::code::NOT_GRANTED),
        }
    }

    fn perform(&mut self, request: &Request) -> Result<Value, &'static str> {
        match request {
            Request::Snapshot { query, .. } => {
                self.snapshots.get(*query).cloned().ok_or(c600_run::meter::code::NOT_GRANTED)
            }
            _ => Err(c600_run::meter::code::NOT_GRANTED),
        }
    }

    fn sink(&mut self, sink: &Sink, value: &Value, bytes: &[u8], _: Option<&c600_run::step::Operation>) -> Result<(), &'static str> {
        match sink {
            Sink::View => {
                self.published.push((value.clone(), bytes.to_vec()));
                Ok(())
            }
            _ => Err(c600_run::meter::code::NOT_GRANTED),
        }
    }
}

fn edge(a: i64, b: i64) -> Value {
    Value::list(vec![Value::int(a), Value::int(b)])
}

fn rat(n: &str, d: &str) -> Value {
    let (n, d) = parse_ratio(n, d).expect("valid ratio");
    Value::Rat(Arc::new(Ratio::new(n, d)))
}

fn q5(a: i64, b: i64, d: i64) -> Value {
    q5_of(&Value::int(a), &Value::int(b), &Value::int(d)).expect("valid Q5")
}

/// First test required by V1-03: compile and run `capmap.6cs` through both the in-process real `c600-check`
/// pipeline AND the real `c600-shell-runtime` child process, comparing all 600 rows against `rim_summary` including
/// exact canonical bytes.
#[test]
fn solved_caps_publish_all_600_canonical_rows() {
    let tokens = chart_token_table();
    let exact = load_exact(&repo().join("assets")).expect("shipped jumble model loads");
    let mut solved = JumbleState::new(None);
    let summary = rim_summary(&exact, &mut solved, None, None).expect("rim_summary on solved");
    let rim_value = rim_json_to_run_value(&summary);
    let source = fixture_bytes("capmap.6cs");

    let job = Job {
        sources: vec![source],
        module: "capmap".into(),
        entry: "draw".into(),
        args: Vec::new(),
        options: JobOptions { record: false, ..JobOptions::new(VIEW_LIMITS) },
    };

    // 1. Run in-process (real c600-syntax + c600-check + c600-run).
    let mut in_proc_host = ViewScriptHost::new("rim_summary", rim_value.clone());
    let ended = run_in_process(&job, &mut in_proc_host, None);
    let Ended::Ran(ran) = ended else {
        panic!("capmap.6cs refused in-process: {ended:?}");
    };
    assert_eq!(ran.summary.outcome, Outcome::Completed, "in-process summary: {:?}", ran.summary);
    assert_eq!(in_proc_host.published.len(), 1);
    let (published_val, published_bytes) = &in_proc_host.published[0];

    // 2. Run through the real child process (`c600-shell-runtime`).
    let mut child_host = ViewScriptHost::new("rim_summary", rim_value);
    let mut runtime = Runtime::new(Config::new(env!("CARGO_BIN_EXE_c600-shell-runtime")));
    let child_ended =
        runtime.run(&job, &mut child_host, Some(Duration::from_secs(30))).expect("child process run succeeded");
    let Ended::Ran(child_ran) = child_ended else {
        panic!("capmap.6cs refused by child process: {child_ended:?}");
    };
    assert_eq!(child_ran.summary.outcome, Outcome::Completed);
    assert_eq!(child_host.published.len(), 1);
    assert_eq!(
        child_host.published[0].1, *published_bytes,
        "child process and in-process produce identical canonical bytes"
    );

    // 3. Compare against independently constructed canonical record of all 600 solved caps.
    let expected_rows: Vec<Value> = (0..600i64)
        .map(|cap| {
            Value::record(vec![
                ("N_c", Value::list(vec![Value::int(0)])),
                ("cap", Value::int(cap)),
                ("status", Value::text("admissible")),
            ])
        })
        .collect();
    let expected = record_value(
        Value::int(1),
        "caps",
        "cap",
        "",
        "",
        "N_c",
        "",
        "N_c",
        "cap",
        "status",
        vec![Value::int(1), Value::int(4)],
        vec!["text.dim", "border.strong", "accent.strong"],
        vec![],
        expected_rows,
        vec![],
    );
    let mut expected_bytes = Vec::new();
    encode(&expected, &mut expected_bytes).expect("encode expected");
    assert_eq!(*published_bytes, expected_bytes, "exact canonical bytes match rim_summary on all 600 caps");

    // 4. Decode via Value, typed sink, and schema-positional canonical bytes.
    let raw = decode(published_val).expect("decode published Value");
    let raw_sink = decode_sink(published_val, published_bytes).expect("decode_sink");
    let raw_from_bytes = decode_canonical(published_bytes).expect("decode canonical bytes");
    assert_eq!(raw.record_digest(), raw_sink.record_digest());
    assert_eq!(raw.record_digest(), raw_from_bytes.record_digest());
    assert_eq!(raw.record_digest(), sha256_hex(&expected_bytes));
    let validated = validate(raw, &SubjectBounds::default(), &tokens).expect("validate 600 solved caps");
    let resolved = resolve_columns(&validated).expect("resolve 600 solved caps");
    assert_eq!(resolved.layout(), ViewLayout::Caps);
    assert_eq!(resolved.kind(), ObjectKind::Cap);
    assert_eq!(resolved.rows().len(), 600);
    for (i, row) in resolved.rows().iter().enumerate() {
        assert_eq!(row.link(), Some(ResolvedLink::Cap(i as u32)));
        assert_eq!(row.value(), Some(&ExactNumber::from_i64(0)));
        assert_eq!(row.status(), Some(RowStatus::Admissible));
        assert_eq!(row.label(), Some("0"));
    }
}

/// V1A-13: `heightmap.6cs` encodes 0 -> neutral (`text.dim`), 2 -> `tint.jumble.height.2`, 4 -> `height.4`,
/// 6 -> `height.6`, and 7/8 -> `height.above` without changing the exact `bucket_index` threshold rule.
#[test]
fn heightmap_fixture_typechecks_and_encodes_all_named_heights() {
    let tokens = chart_token_table();
    let exact = load_exact(&repo().join("assets")).expect("shipped jumble model loads");
    let solved = JumbleState::new(None);
    let h = jumble_heights(&exact, &solved).expect("heights on solved");
    let heights_val = heights_json_to_run_value(&h);
    let source = fixture_bytes("heightmap.6cs");

    let job = Job {
        sources: vec![source.clone()],
        module: "heightmap".into(),
        entry: "draw".into(),
        args: Vec::new(),
        options: JobOptions { record: false, ..JobOptions::new(VIEW_LIMITS) },
    };
    let mut host = ViewScriptHost::new("heights", heights_val);
    let Ended::Ran(ran) = run_in_process(&job, &mut host, None) else {
        panic!("heightmap.6cs failed real c600-check");
    };
    assert_eq!(ran.summary.outcome, Outcome::Completed, "{:?}", ran.summary);
    assert_eq!(host.published.len(), 1);
    let raw = decode(&host.published[0].0).expect("decode heightmap");
    let validated = validate(raw, &SubjectBounds::default(), &tokens).expect("validate heightmap");
    let resolved = resolve_columns(&validated).expect("resolve heightmap");
    assert_eq!(resolved.layout(), ViewLayout::Xy);
    assert_eq!(resolved.kind(), ObjectKind::None);
    assert_eq!(resolved.rows().len(), 1);
    assert_eq!(resolved.rows()[0].x(), Some(&ExactNumber::from_i64(0)));
    assert_eq!(resolved.rows()[0].y(), Some(&ExactNumber::from_i64(0)));
    assert_eq!(resolved.rows()[0].size(), Some(&ExactNumber::from_i64(177_120)));
    let enc_solved = encode_scale(&resolved).expect("encode_scale");
    assert_eq!(enc_solved[0].ink, EncodedInk::Bucket { index: 0, token: "text.dim".into() });

    // Run heightmap.6cs on synthetic snapshot containing heights 0, 2, 4, 6, 7, 8 and verify every named token.
    let synth_entries: Vec<(Value, Value)> = [0i64, 2, 4, 6, 7, 8]
        .into_iter()
        .map(|height| {
            let key = format!("pose_h{height}");
            let val = Value::record(vec![
                ("branches", Value::list(vec![Value::int(0), Value::int(-1)])),
                ("count", Value::int(10)),
                ("domain", Value::text("d")),
                ("heights", Value::list(vec![Value::int(height), Value::int(0)])),
            ]);
            (Value::text(&key), val)
        })
        .collect();
    let synth_heights = Value::record(vec![
        ("lattice_key", Value::text("lk")),
        ("poses", Value::map(synth_entries)),
    ]);
    let mut host2 = ViewScriptHost::new("heights", synth_heights);
    let Ended::Ran(ran2) = run_in_process(&job, &mut host2, None) else {
        panic!("heightmap.6cs failed on multi-height snapshot");
    };
    assert_eq!(ran2.summary.outcome, Outcome::Completed);
    let resolved2 = resolve_columns(
        &validate(decode(&host2.published[0].0).unwrap(), &SubjectBounds::default(), &tokens).unwrap(),
    )
    .unwrap();
    let enc2 = encode_scale(&resolved2).unwrap();
    let expected_tokens = [
        (0i64, "text.dim"),
        (2, "tint.jumble.height.2"),
        (4, "tint.jumble.height.4"),
        (6, "tint.jumble.height.6"),
        (7, "tint.jumble.height.above"),
        (8, "tint.jumble.height.above"),
    ];
    for ((row, enc), (exp_h, exp_tok)) in resolved2.rows().iter().zip(&enc2).zip(expected_tokens) {
        assert_eq!(row.value(), Some(&ExactNumber::from_i64(exp_h)));
        match &enc.ink {
            EncodedInk::Bucket { token, .. } => assert_eq!(token, exp_tok, "height {exp_h}"),
            other => panic!("expected bucket ink for height {exp_h}, got {other:?}"),
        }
    }
}

/// V1A-07: blocked, uncertain and incomplete rows suppress ALL non-link numeric measurements (value, size, separate
/// numeric label column, and extra numeric table columns) while retaining legitimate identity `link` fields.
#[test]
fn mixed_admissible_blocked_uncertain_incomplete_caps_preserve_missing_and_reject_conflicts() {
    let tokens = chart_token_table();
    let rim_bytes = std::fs::read(repo().join("tools/looklab/data/samples/jumble/wj-ia-300/rim.json")).unwrap();
    let rim_json = json::parse(&rim_bytes).unwrap();
    let rim_val = rim_json_to_run_value(&rim_json);
    let source = fixture_bytes("capmap.6cs");
    let job = Job {
        sources: vec![source],
        module: "capmap".into(),
        entry: "draw".into(),
        args: Vec::new(),
        options: JobOptions { record: false, ..JobOptions::new(VIEW_LIMITS) },
    };
    let mut host = ViewScriptHost::new("rim_summary", rim_val);
    let Ended::Ran(ran) = run_in_process(&job, &mut host, None) else { panic!("capmap failed") };
    assert_eq!(ran.summary.outcome, Outcome::Completed);
    let validated = validate(decode(&host.published[0].0).unwrap(), &SubjectBounds::default(), &tokens).unwrap();
    let resolved = resolve_columns(&validated).unwrap();
    assert_eq!(resolved.rows().len(), 600);
    assert_eq!(resolved.rows()[0].status(), Some(RowStatus::Blocked));
    assert_eq!(resolved.rows()[0].value(), None, "blocked cap keeps missing measurement");
    assert_eq!(resolved.rows()[0].label(), None, "blocked cap keeps missing label");
    assert_eq!(resolved.rows()[91].status(), Some(RowStatus::Admissible));
    assert_eq!(resolved.rows()[91].value(), Some(&ExactNumber::from_i64(957)));

    // 2. All four statuses admitted when blocked/uncertain/incomplete have missing measurements; identity `cap` label
    //    is allowed!
    let rows = vec![
        Value::record(vec![
            ("N_c", Value::list(vec![Value::int(2)])),
            ("cap", Value::int(0)),
            ("status", Value::text("admissible")),
        ]),
        Value::record(vec![("N_c", Value::list(vec![])), ("cap", Value::int(1)), ("status", Value::text("blocked"))]),
        Value::record(vec![("N_c", Value::list(vec![])), ("cap", Value::int(2)), ("status", Value::text("uncertain"))]),
        Value::record(vec![
            ("N_c", Value::list(vec![])),
            ("cap", Value::int(3)),
            ("status", Value::text("incomplete")),
        ]),
    ];
    let rec = record_value(
        Value::int(1),
        "caps",
        "cap",
        "",
        "",
        "N_c",
        "",
        "cap",
        "cap",
        "status",
        vec![Value::int(1), Value::int(4)],
        vec!["text.dim", "border.strong", "accent.strong"],
        vec![],
        rows,
        vec![],
    );
    let res = resolve_columns(&validate(decode(&rec).unwrap(), &SubjectBounds::default(), &tokens).unwrap()).unwrap();
    assert_eq!(res.rows()[0].value(), Some(&ExactNumber::from_i64(2)));
    assert_eq!(res.rows()[1].value(), None);
    assert_eq!(res.rows()[1].label(), Some("1"), "identity link column may still label a blocked cap");
    assert_eq!(res.rows()[2].value(), None);
    assert_eq!(res.rows()[3].value(), None);

    // 3. Blocked, uncertain or incomplete carrying a numeric measurement in value, separate numeric label, OR extra
    //    table column is refused with StatusValueConflict.
    for bad_status in ["blocked", "uncertain", "incomplete"] {
        // 3a. In `value`.
        let bad_val = record_value(
            Value::int(1),
            "caps",
            "cap",
            "",
            "",
            "N_c",
            "",
            "",
            "cap",
            "status",
            vec![Value::int(1)],
            vec!["text.dim", "accent.strong"],
            vec![],
            vec![Value::record(vec![
                ("N_c", Value::list(vec![Value::int(5)])),
                ("cap", Value::int(7)),
                ("status", Value::text(bad_status)),
            ])],
            vec![],
        );
        let err = validate(decode(&bad_val).unwrap(), &SubjectBounds::default(), &tokens).unwrap_err();
        assert_eq!(err.kind, RefusalKind::StatusValueConflict, "value/{bad_status}");
        assert_eq!(err.field.as_deref(), Some("N_c"));
        assert_eq!(err.row, Some(0));

        // 3b. V1A-07: In a separate numeric `label` column while `value` is `[]`!
        let bad_lbl = record_value(
            Value::int(1),
            "caps",
            "cap",
            "",
            "",
            "N_c",
            "",
            "leaked_lbl",
            "cap",
            "status",
            vec![Value::int(1)],
            vec!["text.dim", "accent.strong"],
            vec![],
            vec![Value::record(vec![
                ("N_c", Value::list(vec![])),
                ("cap", Value::int(7)),
                ("leaked_lbl", Value::int(99)),
                ("status", Value::text(bad_status)),
            ])],
            vec![],
        );
        let err = validate(decode(&bad_lbl).unwrap(), &SubjectBounds::default(), &tokens).unwrap_err();
        assert_eq!(err.kind, RefusalKind::StatusValueConflict, "label/{bad_status}");
        assert_eq!(err.field.as_deref(), Some("leaked_lbl"));
        assert_eq!(err.row, Some(0));

        // 3c. V1A-07: In an extra numeric `table` column (neither value nor size nor label)!
        let bad_tbl = record_value(
            Value::int(1),
            "table",
            "cap",
            "",
            "",
            "N_c",
            "",
            "",
            "cap",
            "status",
            vec![Value::int(1)],
            vec!["text.dim", "accent.strong"],
            vec![],
            vec![Value::record(vec![
                ("N_c", Value::list(vec![])),
                ("cap", Value::int(7)),
                ("extra_metric", Value::list(vec![Value::int(42)])),
                ("status", Value::text(bad_status)),
            ])],
            vec![],
        );
        let err = validate(decode(&bad_tbl).unwrap(), &SubjectBounds::default(), &tokens).unwrap_err();
        assert_eq!(err.kind, RefusalKind::StatusValueConflict, "table/{bad_status}");
        assert_eq!(err.field.as_deref(), Some("extra_metric"));
        assert_eq!(err.row, Some(0));
    }

    // 4. Unknown status is refused.
    let bad_status = record_value(
        Value::int(1),
        "caps",
        "cap",
        "",
        "",
        "N_c",
        "",
        "",
        "cap",
        "status",
        vec![],
        vec!["text.dim"],
        vec![],
        vec![Value::record(vec![
            ("N_c", Value::list(vec![])),
            ("cap", Value::int(0)),
            ("status", Value::text("pending")),
        ])],
        vec![],
    );
    let err = validate(decode(&bad_status).unwrap(), &SubjectBounds::default(), &tokens).unwrap_err();
    assert_eq!(err.kind, RefusalKind::InvalidStatus);
    assert_eq!(err.row, Some(0));
}

/// V1A-11: singleton rows whose sole field is named `int`, `rat`, `q5` or `f64` round-trip identically through BOTH
/// `decode` (runtime Value) and `decode_canonical` (canonical bytes) because canonical decoding is schema-positional.
#[test]
fn canonical_roundtrip_handles_singleton_rows_named_int_rat_q5_f64() {
    let tokens = chart_token_table();
    let cases: Vec<(&str, Value)> = vec![
        ("int", Value::int(42)),
        ("rat", rat("3", "5")),
        ("q5", q5(1, 2, 3)),
        ("f64", Value::text("not-a-float-wrapper")),
        ("int", Value::text("123")),
    ];
    for (col_name, cell_val) in cases {
        let rec = record_value(
            Value::int(1),
            "table",
            "none",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            vec![],
            vec![],
            vec![],
            vec![Value::record(vec![(col_name, cell_val)])],
            vec![],
        );
        let raw_val = decode(&rec).unwrap_or_else(|e| panic!("decode failed for `{col_name}`: {e}"));
        let raw_bytes = decode_canonical(raw_val.canonical_bytes())
            .unwrap_or_else(|e| panic!("decode_canonical failed for singleton row `{col_name}`: {e}"));
        assert_eq!(raw_val.record_digest(), raw_bytes.record_digest(), "digest mismatch for `{col_name}`");
        assert_eq!(raw_val.column_order(), raw_bytes.column_order());
        assert_eq!(raw_val.rows(), raw_bytes.rows());
        assert!(validate(raw_bytes, &SubjectBounds::default(), &tokens).is_ok());
    }
}

/// V1A-04: shape and collection lengths are checked BEFORE reserving/traversing oversized arrays or serializing
/// oversized records, and `decode_sink` verifies bounded sink bytes.
#[test]
fn decode_refuses_wide_collections_and_oversized_inputs_before_allocating() {
    // 1. Short record with excessively wide `cuts` (20,000 ints): refused immediately at length check.
    let wide_cuts: Vec<Value> = (0..20_000).map(Value::int).collect();
    let rec_cuts = record_value(
        Value::int(1),
        "table",
        "none",
        "",
        "",
        "",
        "",
        "",
        "",
        "",
        wide_cuts,
        vec![],
        vec![],
        vec![],
        vec![],
    );
    let err = decode(&rec_cuts).unwrap_err();
    assert_eq!(err.kind, RefusalKind::LimitExceeded);
    assert_eq!(err.field.as_deref(), Some("cuts"));

    // 2. Excessively wide `radii` (20,000 ints): refused immediately before allocating 20,000 elements.
    let wide_radii: Vec<Value> = (0..20_000).map(Value::int).collect();
    let rec_radii = record_value(
        Value::int(1),
        "table",
        "none",
        "",
        "",
        "",
        "",
        "",
        "",
        "",
        vec![],
        vec![],
        wide_radii,
        vec![],
        vec![],
    );
    let err = decode(&rec_radii).unwrap_err();
    assert_eq!(err.kind, RefusalKind::LimitExceeded);
    assert_eq!(err.field.as_deref(), Some("radii"));

    // 3. Excessively wide `ink` (20,000 strings): refused immediately before allocating.
    let wide_ink: Vec<&str> = vec!["text.dim"; 20_000];
    let rec_ink = record_value(
        Value::int(1),
        "table",
        "none",
        "",
        "",
        "",
        "",
        "",
        "",
        "",
        vec![],
        wide_ink,
        vec![],
        vec![],
        vec![],
    );
    let err = decode(&rec_ink).unwrap_err();
    assert_eq!(err.kind, RefusalKind::LimitExceeded);
    assert_eq!(err.field.as_deref(), Some("ink"));

    // 4. `decode_sink` refuses > 2 MiB bytes immediately and refuses mismatched bytes.
    let small = record_value(
        Value::int(1),
        "table",
        "none",
        "",
        "",
        "",
        "",
        "",
        "",
        "",
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
    );
    let oversized_buf = vec![b' '; MAX_CANONICAL_OUTPUT_BYTES + 1];
    assert_eq!(decode_sink(&small, &oversized_buf).unwrap_err().kind, RefusalKind::LimitExceeded);
    assert_eq!(decode_sink(&small, b"{}\n").unwrap_err().kind, RefusalKind::NoncanonicalInput);
    assert_eq!(decode_canonical(&oversized_buf).unwrap_err().kind, RefusalKind::LimitExceeded);
}

/// Host TokenTable enforcement (TASK.md item 3 / Wish 1).
#[test]
fn validate_uses_host_token_table_and_rejects_reserved_or_tampered_table() {
    let custom = make_token_table(["custom.ink.a", "custom.ink.b"]);
    let rec = record_value(
        Value::int(1),
        "table",
        "none",
        "",
        "",
        "v",
        "",
        "",
        "",
        "",
        vec![Value::int(1)],
        vec!["custom.ink.a", "custom.ink.b"],
        vec![],
        vec![Value::record(vec![("v", Value::int(0))])],
        vec![],
    );
    // Accepted under the custom host TokenTable, refused under default chart_token_table.
    assert!(validate(decode(&rec).unwrap(), &SubjectBounds::default(), &custom).is_ok());
    assert_eq!(
        validate(decode(&rec).unwrap(), &SubjectBounds::default(), &chart_token_table()).unwrap_err().kind,
        RefusalKind::UnknownToken
    );

    // Tampered TokenTable digest is refused.
    let mut bad_table = custom.clone();
    bad_table.digest = "0".repeat(64);
    assert_eq!(
        validate(decode(&rec).unwrap(), &SubjectBounds::default(), &bad_table).unwrap_err().kind,
        RefusalKind::UnknownToken
    );

    // Host-reserved state.* token is refused even if present in a misconfigured TokenTable.
    let misconfigured = make_token_table(["state.committed"]);
    let rec_reserved = record_value(
        Value::int(1),
        "table",
        "none",
        "",
        "",
        "v",
        "",
        "",
        "",
        "",
        vec![],
        vec!["state.committed"],
        vec![],
        vec![Value::record(vec![("v", Value::int(0))])],
        vec![],
    );
    assert_eq!(
        validate(decode(&rec_reserved).unwrap(), &SubjectBounds::default(), &misconfigured).unwrap_err().kind,
        RefusalKind::UnknownToken
    );
}

#[test]
fn selected_120_caps_and_duplicate_or_out_of_range_links() {
    let tokens = chart_token_table();
    let rows: Vec<Value> = (0..120i64)
        .map(|i| {
            Value::record(vec![
                ("N_c", Value::list(vec![Value::int(i % 5)])),
                ("cap", Value::int(i * 5)),
                ("status", Value::text("admissible")),
            ])
        })
        .collect();
    let rec = record_value(
        Value::int(1),
        "caps",
        "cap",
        "",
        "",
        "N_c",
        "",
        "N_c",
        "cap",
        "status",
        vec![Value::int(1), Value::int(4)],
        vec!["text.dim", "border.strong", "accent.strong"],
        vec![],
        rows,
        vec![],
    );
    let res = resolve_columns(&validate(decode(&rec).unwrap(), &SubjectBounds::default(), &tokens).unwrap()).unwrap();
    assert_eq!(res.rows().len(), 120);

    // Duplicate cap on caps sheet is refused.
    let dup = record_value(
        Value::int(1),
        "caps",
        "cap",
        "",
        "",
        "",
        "",
        "",
        "cap",
        "",
        vec![],
        vec![],
        vec![],
        vec![Value::record(vec![("cap", Value::int(12))]), Value::record(vec![("cap", Value::int(12))])],
        vec![],
    );
    let err = validate(decode(&dup).unwrap(), &SubjectBounds::default(), &tokens).unwrap_err();
    assert_eq!(err.kind, RefusalKind::InvalidLink);
    assert_eq!(err.row, Some(1));

    // Cap 599 succeeds; cap 600 and negative cap -1 fail.
    for (cap, ok) in [(599i64, true), (600, false), (-1, false)] {
        let rec = record_value(
            Value::int(1),
            "caps",
            "cap",
            "",
            "",
            "",
            "",
            "",
            "cap",
            "",
            vec![],
            vec![],
            vec![],
            vec![Value::record(vec![("cap", Value::int(cap))])],
            vec![],
        );
        let r = validate(decode(&rec).unwrap(), &SubjectBounds::default(), &tokens);
        assert_eq!(r.is_ok(), ok, "cap={cap}: {r:?}");
        if !ok {
            assert_eq!(r.unwrap_err().kind, RefusalKind::InvalidLink);
        }
    }

    // Piece 177_119 succeeds; piece 177_120 fails.
    for (piece, ok) in [(i64::from(MAX_PIECES - 1), true), (i64::from(MAX_PIECES), false)] {
        let rec = record_value(
            Value::int(1),
            "xy",
            "piece",
            "x",
            "y",
            "",
            "",
            "",
            "p",
            "",
            vec![],
            vec![],
            vec![],
            vec![Value::record(vec![("p", Value::int(piece)), ("x", Value::int(0)), ("y", Value::int(0))])],
            vec![],
        );
        let r = validate(decode(&rec).unwrap(), &SubjectBounds::default(), &tokens);
        assert_eq!(r.is_ok(), ok, "piece={piece}");
        if !ok {
            assert_eq!(r.unwrap_err().kind, RefusalKind::InvalidLink);
        }
    }
}

#[test]
fn rejects_unknown_field_missing_field_version_selector_token_layout_kind() {
    let tokens = chart_token_table();
    let with_extra = Value::record(vec![
        ("commands", Value::list(vec![])),
        ("cuts", Value::list(vec![])),
        ("edges", Value::list(vec![])),
        ("ink", Value::list(vec![])),
        ("kind", Value::text("none")),
        ("label", Value::text("")),
        ("layout", Value::text("table")),
        ("link", Value::text("")),
        ("radii", Value::list(vec![])),
        ("rows", Value::list(vec![])),
        ("size", Value::text("")),
        ("status", Value::text("")),
        ("v", Value::int(1)),
        ("value", Value::text("")),
        ("x", Value::text("")),
        ("y", Value::text("")),
    ]);
    let err = decode(&with_extra).unwrap_err();
    assert_eq!(err.kind, RefusalKind::UnknownField);
    assert_eq!(err.field.as_deref(), Some("commands"));

    let missing = Value::record(vec![
        ("cuts", Value::list(vec![])),
        ("edges", Value::list(vec![])),
        ("ink", Value::list(vec![])),
        ("kind", Value::text("none")),
        ("label", Value::text("")),
        ("layout", Value::text("table")),
        ("link", Value::text("")),
        ("rows", Value::list(vec![])),
        ("size", Value::text("")),
        ("status", Value::text("")),
        ("v", Value::int(1)),
        ("value", Value::text("")),
        ("x", Value::text("")),
        ("y", Value::text("")),
    ]);
    let err = decode(&missing).unwrap_err();
    assert_eq!(err.kind, RefusalKind::MissingField);
    assert_eq!(err.field.as_deref(), Some("radii"));

    for v in [0, 2, -1] {
        let rec = record_value(
            Value::int(v),
            "table",
            "none",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
        );
        let err = decode(&rec).unwrap_err();
        assert_eq!(err.kind, RefusalKind::WrongVersion);
        assert_eq!(err.field.as_deref(), Some("v"));
    }

    let bad_layout =
        record_value(Value::int(1), "3d", "none", "", "", "", "", "", "", "", vec![], vec![], vec![], vec![], vec![]);
    assert_eq!(decode(&bad_layout).unwrap_err().kind, RefusalKind::UnknownLayout);

    let bad_kind = record_value(
        Value::int(1),
        "table",
        "orbit",
        "",
        "",
        "",
        "",
        "",
        "",
        "",
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
    );
    assert_eq!(decode(&bad_kind).unwrap_err().kind, RefusalKind::UnknownKind);

    for expr_sel in ["a.b", "a+1", "rows[0]", "1bad", "a b"] {
        let rec = record_value(
            Value::int(1),
            "xy",
            "none",
            expr_sel,
            "y",
            "",
            "",
            "",
            "",
            "",
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
        );
        let err = decode(&rec).unwrap_err();
        assert_eq!(err.kind, RefusalKind::InvalidSelector, "{expr_sel}");
        assert_eq!(err.field.as_deref(), Some("x"));
    }

    let bad_col = record_value(
        Value::int(1),
        "xy",
        "none",
        "missing_x",
        "y",
        "",
        "",
        "",
        "",
        "",
        vec![],
        vec![],
        vec![],
        vec![Value::record(vec![("x", Value::int(1)), ("y", Value::int(2))])],
        vec![],
    );
    let err = validate(decode(&bad_col).unwrap(), &SubjectBounds::default(), &tokens).unwrap_err();
    assert_eq!(err.kind, RefusalKind::UnknownColumn);
    assert_eq!(err.field.as_deref(), Some("x"));

    for bad_token in ["not.a.token", "state.committed", "severity.ok", "commit.goal.met", "rail.status.solved"] {
        let rec = record_value(
            Value::int(1),
            "xy",
            "none",
            "x",
            "y",
            "x",
            "",
            "",
            "",
            "",
            vec![],
            vec![bad_token],
            vec![],
            vec![Value::record(vec![("x", Value::int(1)), ("y", Value::int(2))])],
            vec![],
        );
        let err = validate(decode(&rec).unwrap(), &SubjectBounds::default(), &tokens).unwrap_err();
        assert_eq!(err.kind, RefusalKind::UnknownToken, "{bad_token}");
        assert_eq!(err.field.as_deref(), Some("ink"));
    }
}

#[test]
fn rejects_wrong_scale_lengths_and_non_increasing_or_equal_thresholds() {
    let tokens = chart_token_table();
    let row = vec![Value::record(vec![("x", Value::int(1)), ("y", Value::int(2)), ("s", Value::int(3))])];

    let short_ink = record_value(
        Value::int(1),
        "xy",
        "none",
        "x",
        "y",
        "x",
        "",
        "",
        "",
        "",
        vec![Value::int(1), Value::int(4)],
        vec!["text.dim", "accent.strong"],
        vec![],
        row.clone(),
        vec![],
    );
    assert_eq!(
        validate(decode(&short_ink).unwrap(), &SubjectBounds::default(), &tokens).unwrap_err().kind,
        RefusalKind::ScaleLengthMismatch
    );

    let long_ink = record_value(
        Value::int(1),
        "xy",
        "none",
        "x",
        "y",
        "x",
        "",
        "",
        "",
        "",
        vec![Value::int(1)],
        vec!["text.dim", "border.strong", "accent.strong"],
        vec![],
        row.clone(),
        vec![],
    );
    assert_eq!(
        validate(decode(&long_ink).unwrap(), &SubjectBounds::default(), &tokens).unwrap_err().kind,
        RefusalKind::ScaleLengthMismatch
    );

    let cuts_no_val = record_value(
        Value::int(1),
        "xy",
        "none",
        "x",
        "y",
        "",
        "",
        "",
        "",
        "",
        vec![Value::int(1)],
        vec![],
        vec![],
        row.clone(),
        vec![],
    );
    assert_eq!(
        validate(decode(&cuts_no_val).unwrap(), &SubjectBounds::default(), &tokens).unwrap_err().kind,
        RefusalKind::ScaleLengthMismatch
    );

    let radii_no_size = record_value(
        Value::int(1),
        "xy",
        "none",
        "x",
        "y",
        "",
        "",
        "",
        "",
        "",
        vec![],
        vec![],
        vec![Value::int(1)],
        row.clone(),
        vec![],
    );
    assert_eq!(
        validate(decode(&radii_no_size).unwrap(), &SubjectBounds::default(), &tokens).unwrap_err().kind,
        RefusalKind::ScaleLengthMismatch
    );

    let bad_cuts_cases = vec![
        vec![Value::int(2), Value::int(2)],
        vec![Value::int(4), Value::int(1)],
        vec![rat("1", "2"), q5(1, 0, 2)],
        vec![q5(1, 1, 2), q5(2, 2, 4)],
        vec![Value::int(3), rat("6", "2")],
    ];
    for cuts in bad_cuts_cases {
        let rec = record_value(
            Value::int(1),
            "xy",
            "none",
            "x",
            "y",
            "x",
            "",
            "",
            "",
            "",
            cuts,
            vec!["text.dim", "border.strong", "accent.strong"],
            vec![],
            row.clone(),
            vec![],
        );
        let err = validate(decode(&rec).unwrap(), &SubjectBounds::default(), &tokens).unwrap_err();
        assert_eq!(err.kind, RefusalKind::ThresholdsNotIncreasing);
    }

    let equal_radii = record_value(
        Value::int(1),
        "xy",
        "none",
        "x",
        "y",
        "",
        "s",
        "",
        "",
        "",
        vec![],
        vec![],
        vec![rat("3", "2"), q5(3, 0, 2)],
        row,
        vec![],
    );
    assert_eq!(
        validate(decode(&equal_radii).unwrap(), &SubjectBounds::default(), &tokens).unwrap_err().kind,
        RefusalKind::ThresholdsNotIncreasing
    );
}

#[test]
fn accepts_rationals_q5_signed_differences_and_rejects_forbidden_values_and_edges() {
    let tokens = chart_token_table();
    let valid = record_value(
        Value::int(1),
        "xy",
        "none",
        "x",
        "y",
        "diff",
        "sz",
        "name",
        "",
        "",
        vec![Value::int(-5), rat("1", "2"), q5(1, 1, 2)],
        vec!["text.dim", "border.subtle", "border.strong", "accent.strong"],
        vec![rat("1", "4"), q5(1, 1, 2)],
        vec![
            Value::record(vec![
                ("diff", Value::list(vec![Value::int(-10)])),
                ("name", Value::text("row-a")),
                ("sz", Value::list(vec![rat("1", "2")])),
                ("x", rat("-3", "4")),
                ("y", q5(-1, 1, 2)),
            ]),
            Value::record(vec![
                ("diff", Value::list(vec![])),
                ("name", Value::text("row-b")),
                ("sz", Value::list(vec![])),
                ("x", q5(3, 1, 2)),
                ("y", Value::int(7)),
            ]),
        ],
        vec![edge(0, 1)],
    );
    let resolved = resolve_columns(&validate(decode(&valid).unwrap(), &SubjectBounds::default(), &tokens).unwrap()).unwrap();
    assert_eq!(resolved.rows().len(), 2);
    assert_eq!(resolved.rows()[1].value(), None);
    assert_eq!(resolved.rows()[1].size(), None);

    let forbidden_cells: Vec<(&str, Value, RefusalKind)> = vec![
        ("approx", Value::Approx(Approx::zero(53)), RefusalKind::ForbiddenValue),
        ("approx_bool", Value::ApproxBool(true), RefusalKind::ForbiddenValue),
        ("bool", Value::Bool(true), RefusalKind::ForbiddenValue),
        ("fn", Value::Fn(0), RefusalKind::NoncanonicalInput),
        ("nested_record", Value::record(vec![("a", Value::int(1))]), RefusalKind::ForbiddenValue),
        ("list_len_2", Value::list(vec![Value::int(1), Value::int(2)]), RefusalKind::InvalidType),
        ("control_char", Value::text("line1\nline2"), RefusalKind::InvalidControlChar),
        ("html_markup", Value::text("<b>bold</b>"), RefusalKind::InvalidMarkup),
        ("bbcode_markup", Value::text("[url=x]click[/url]"), RefusalKind::InvalidMarkup),
        ("command_text", Value::text("operation.execute"), RefusalKind::InvalidCommand),
        ("evidence_text", Value::text("proved"), RefusalKind::InvalidEvidenceLabel),
    ];
    for (label, cell, expected_kind) in forbidden_cells {
        let rec = record_value(
            Value::int(1),
            "table",
            "none",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            vec![],
            vec![],
            vec![],
            vec![Value::record(vec![("col", cell)])],
            vec![],
        );
        let err = decode(&rec).unwrap_err();
        assert_eq!(err.kind, expected_kind, "case `{label}`: {err}");
    }

    let hetero = record_value(
        Value::int(1),
        "table",
        "none",
        "",
        "",
        "",
        "",
        "",
        "",
        "",
        vec![],
        vec![],
        vec![],
        vec![Value::record(vec![("a", Value::int(1))]), Value::record(vec![("a", Value::text("oops"))])],
        vec![],
    );
    let err = validate(decode(&hetero).unwrap(), &SubjectBounds::default(), &tokens).unwrap_err();
    assert_eq!(err.kind, RefusalKind::SchemaMismatch);
    assert_eq!(err.row, Some(1));

    let one_row = vec![Value::record(vec![("x", Value::int(0)), ("y", Value::int(0))])];
    for bad_edges in [
        vec![Value::list(vec![Value::int(0)])],
        vec![Value::list(vec![Value::int(0), Value::int(0), Value::int(0)])],
        vec![edge(-1, 0)],
    ] {
        let rec = record_value(
            Value::int(1),
            "xy",
            "none",
            "x",
            "y",
            "",
            "",
            "",
            "",
            "",
            vec![],
            vec![],
            vec![],
            one_row.clone(),
            bad_edges,
        );
        assert_eq!(decode(&rec).unwrap_err().kind, RefusalKind::InvalidEdge);
    }
    let oob_edge = record_value(
        Value::int(1),
        "xy",
        "none",
        "x",
        "y",
        "",
        "",
        "",
        "",
        "",
        vec![],
        vec![],
        vec![],
        one_row,
        vec![edge(0, 1)],
    );
    let err = validate(decode(&oob_edge).unwrap(), &SubjectBounds::default(), &tokens).unwrap_err();
    assert_eq!(err.kind, RefusalKind::InvalidEdge);
    assert_eq!(err.row, Some(0));
}

/// Tests every V1-03 record limit exactly at its boundary and one above its boundary, including independent
/// `MAX_EXACT_DIGITS` checks across `Int`, `Rat` (num & den), `Q5` (a, b & d), `cuts`, `radii`, and field names (V1A-14).
#[test]
fn every_record_limit_exactly_at_and_one_above_boundary() {
    let tokens = chart_token_table();

    // 1. MAX_ROWS (4,096 vs 4,097).
    let make_n_rows = |n: usize| {
        let rows = (0..n).map(|i| Value::record(vec![("x", Value::int(i as i64)), ("y", Value::int(0))])).collect();
        record_value(Value::int(1), "xy", "none", "x", "y", "", "", "", "", "", vec![], vec![], vec![], rows, vec![])
    };
    assert!(validate(decode(&make_n_rows(MAX_ROWS)).unwrap(), &SubjectBounds::default(), &tokens).is_ok());
    let err = decode(&make_n_rows(MAX_ROWS + 1)).unwrap_err();
    assert_eq!(err.kind, RefusalKind::LimitExceeded);
    assert_eq!(err.limit.as_ref().map(|l| (l.name, l.actual, l.max)), Some(("rows", 4097, 4096)));

    // 2. MAX_EDGES (8,192 vs 8,193).
    let two_rows = vec![
        Value::record(vec![("x", Value::int(0)), ("y", Value::int(0))]),
        Value::record(vec![("x", Value::int(1)), ("y", Value::int(1))]),
    ];
    let make_n_edges = |n: usize| {
        let edges = (0..n).map(|_| edge(0, 1)).collect();
        record_value(
            Value::int(1),
            "xy",
            "none",
            "x",
            "y",
            "",
            "",
            "",
            "",
            "",
            vec![],
            vec![],
            vec![],
            two_rows.clone(),
            edges,
        )
    };
    assert!(validate(decode(&make_n_edges(MAX_EDGES)).unwrap(), &SubjectBounds::default(), &tokens).is_ok());
    let err = decode(&make_n_edges(MAX_EDGES + 1)).unwrap_err();
    assert_eq!(err.kind, RefusalKind::LimitExceeded);
    assert_eq!(err.limit.as_ref().map(|l| (l.name, l.actual, l.max)), Some(("edges", 8193, 8192)));

    // 3. MAX_ROW_FIELDS (12 vs 13).
    let make_n_fields = |n: usize| {
        let names: Vec<String> = (0..n).map(|i| format!("f{i}")).collect();
        let fields: Vec<(&str, Value)> = names.iter().map(|s| (s.as_str(), Value::int(0))).collect();
        record_value(
            Value::int(1),
            "table",
            "none",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            vec![],
            vec![],
            vec![],
            vec![Value::record(fields)],
            vec![],
        )
    };
    assert!(validate(decode(&make_n_fields(MAX_ROW_FIELDS)).unwrap(), &SubjectBounds::default(), &tokens).is_ok());
    let err = decode(&make_n_fields(MAX_ROW_FIELDS + 1)).unwrap_err();
    assert_eq!(err.kind, RefusalKind::LimitExceeded);
    assert_eq!(err.limit.as_ref().map(|l| (l.name, l.actual, l.max)), Some(("row_fields", 13, 12)));

    // 4. MAX_LABEL_BYTES (64 vs 65) on labels AND field names (V1A-14).
    let make_label = |len: usize| {
        let s = "a".repeat(len);
        record_value(
            Value::int(1),
            "table",
            "none",
            "",
            "",
            "",
            "",
            "lbl",
            "",
            "",
            vec![],
            vec![],
            vec![],
            vec![Value::record(vec![("lbl", Value::text(&s))])],
            vec![],
        )
    };
    assert!(validate(decode(&make_label(MAX_LABEL_BYTES)).unwrap(), &SubjectBounds::default(), &tokens).is_ok());
    let err = validate(decode(&make_label(MAX_LABEL_BYTES + 1)).unwrap(), &SubjectBounds::default(), &tokens).unwrap_err();
    assert_eq!(err.kind, RefusalKind::LimitExceeded);
    assert_eq!(err.limit.as_ref().map(|l| (l.name, l.actual, l.max)), Some(("label_bytes", 65, 64)));

    let fn_ok = "k".repeat(MAX_LABEL_BYTES);
    let fn_bad = "k".repeat(MAX_LABEL_BYTES + 1);
    let rec_fn_ok = record_value(
        Value::int(1),
        "table",
        "none",
        "",
        "",
        "",
        "",
        "",
        "",
        "",
        vec![],
        vec![],
        vec![],
        vec![Value::record(vec![(fn_ok.as_str(), Value::int(0))])],
        vec![],
    );
    assert!(validate(decode(&rec_fn_ok).unwrap(), &SubjectBounds::default(), &tokens).is_ok());
    let rec_fn_bad = record_value(
        Value::int(1),
        "table",
        "none",
        "",
        "",
        "",
        "",
        "",
        "",
        "",
        vec![],
        vec![],
        vec![],
        vec![Value::record(vec![(fn_bad.as_str(), Value::int(0))])],
        vec![],
    );
    let err = decode(&rec_fn_bad).unwrap_err();
    assert_eq!(err.kind, RefusalKind::LimitExceeded);
    assert_eq!(err.limit.as_ref().map(|l| (l.name, l.actual, l.max)), Some(("field_name_bytes", 65, 64)));

    // 5. MAX_TOTAL_LABEL_BYTES (128 KiB = 2048 * 64 vs +1 byte).
    let s64 = "x".repeat(64);
    let mut rows_at: Vec<Value> = (0..2048).map(|_| Value::record(vec![("lbl", Value::text(&s64))])).collect();
    let rec_at = record_value(
        Value::int(1),
        "table",
        "none",
        "",
        "",
        "",
        "",
        "lbl",
        "",
        "",
        vec![],
        vec![],
        vec![],
        rows_at.clone(),
        vec![],
    );
    let val_at = validate(decode(&rec_at).unwrap(), &SubjectBounds::default(), &tokens).unwrap();
    assert_eq!(val_at.label_bytes(), MAX_TOTAL_LABEL_BYTES);

    rows_at.push(Value::record(vec![("lbl", Value::text("z"))]));
    let rec_over = record_value(
        Value::int(1),
        "table",
        "none",
        "",
        "",
        "",
        "",
        "lbl",
        "",
        "",
        vec![],
        vec![],
        vec![],
        rows_at,
        vec![],
    );
    let err = validate(decode(&rec_over).unwrap(), &SubjectBounds::default(), &tokens).unwrap_err();
    assert_eq!(err.kind, RefusalKind::LimitExceeded);
    assert_eq!(
        err.limit.as_ref().map(|l| (l.name, l.actual, l.max)),
        Some(("total_label_bytes", MAX_TOTAL_LABEL_BYTES as u64 + 1, MAX_TOTAL_LABEL_BYTES as u64))
    );

    // 6. MAX_TEXT_BYTES (256 vs 257 on a non-label text column).
    let make_text = |len: usize| {
        let s = "t".repeat(len);
        record_value(
            Value::int(1),
            "table",
            "none",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            vec![],
            vec![],
            vec![],
            vec![Value::record(vec![("note", Value::text(&s))])],
            vec![],
        )
    };
    assert!(validate(decode(&make_text(MAX_TEXT_BYTES)).unwrap(), &SubjectBounds::default(), &tokens).is_ok());
    let err = decode(&make_text(MAX_TEXT_BYTES + 1)).unwrap_err();
    assert_eq!(err.kind, RefusalKind::LimitExceeded);
    assert_eq!(err.limit.as_ref().map(|l| (l.name, l.actual, l.max)), Some(("text_bytes", 257, 256)));

    // 7. MAX_COLOUR_BUCKETS (8 inks / 7 cuts vs 9 inks / 8 cuts; cuts tested independently too).
    let tokens_8 = vec![
        "text.dim",
        "border.subtle",
        "border.strong",
        "accent.base",
        "accent.strong",
        "tint.jumble.height.2",
        "tint.jumble.height.4",
        "tint.jumble.height.6",
    ];
    let mut tokens_9 = tokens_8.clone();
    tokens_9.push("tint.jumble.height.above");
    let cuts_7: Vec<Value> = (1..=7).map(Value::int).collect();
    let cuts_8: Vec<Value> = (1..=8).map(Value::int).collect();
    let one_row = vec![Value::record(vec![("v", Value::int(0))])];
    let rec_8 = record_value(
        Value::int(1),
        "table",
        "none",
        "",
        "",
        "v",
        "",
        "",
        "",
        "",
        cuts_7.clone(),
        tokens_8.clone(),
        vec![],
        one_row.clone(),
        vec![],
    );
    assert!(validate(decode(&rec_8).unwrap(), &SubjectBounds::default(), &tokens).is_ok());
    let rec_9_cuts = record_value(
        Value::int(1),
        "table",
        "none",
        "",
        "",
        "v",
        "",
        "",
        "",
        "",
        cuts_8,
        tokens_8,
        vec![],
        one_row.clone(),
        vec![],
    );
    let err = decode(&rec_9_cuts).unwrap_err();
    assert_eq!(err.kind, RefusalKind::LimitExceeded);
    assert_eq!(
        err.limit.as_ref().map(|l| (l.name, l.actual, l.max)),
        Some(("colour_buckets", (MAX_COLOUR_BUCKETS + 1) as u64, MAX_COLOUR_BUCKETS as u64))
    );
    let rec_9_inks = record_value(
        Value::int(1),
        "table",
        "none",
        "",
        "",
        "v",
        "",
        "",
        "",
        "",
        cuts_7,
        tokens_9,
        vec![],
        one_row.clone(),
        vec![],
    );
    let err = decode(&rec_9_inks).unwrap_err();
    assert_eq!(err.kind, RefusalKind::LimitExceeded);
    assert_eq!(
        err.limit.as_ref().map(|l| (l.name, l.actual, l.max)),
        Some(("colour_buckets", (MAX_COLOUR_BUCKETS + 1) as u64, MAX_COLOUR_BUCKETS as u64))
    );

    // 8. MAX_RADII_THRESHOLDS (3 vs 4).
    let rec_r3 = record_value(
        Value::int(1),
        "table",
        "none",
        "",
        "",
        "",
        "v",
        "",
        "",
        "",
        vec![],
        vec![],
        vec![Value::int(1), Value::int(2), Value::int(3)],
        one_row.clone(),
        vec![],
    );
    assert!(validate(decode(&rec_r3).unwrap(), &SubjectBounds::default(), &tokens).is_ok());
    let rec_r4 = record_value(
        Value::int(1),
        "table",
        "none",
        "",
        "",
        "",
        "v",
        "",
        "",
        "",
        vec![],
        vec![],
        vec![Value::int(1), Value::int(2), Value::int(3), Value::int(4)],
        one_row,
        vec![],
    );
    let err = decode(&rec_r4).unwrap_err();
    assert_eq!(err.kind, RefusalKind::LimitExceeded);
    assert_eq!(
        err.limit.as_ref().map(|l| (l.name, l.actual, l.max)),
        Some(("radii_thresholds", (MAX_RADII_THRESHOLDS + 1) as u64, MAX_RADII_THRESHOLDS as u64))
    );

    // 9. V1A-14: MAX_EXACT_DIGITS (256 vs 257) independently on Int, Rat.num, Rat.den, Q5.a, Q5.b, Q5.d, cuts, radii!
    let d256 = format!("1{}7", "0".repeat(MAX_EXACT_DIGITS - 2)); // coprime to 2 and 5
    let d257 = format!("1{}7", "0".repeat(MAX_EXACT_DIGITS - 1));
    let d256_alt = format!("1{}3", "0".repeat(MAX_EXACT_DIGITS - 2));
    let d257_alt = format!("1{}3", "0".repeat(MAX_EXACT_DIGITS - 1));
    let big_int_ok = Value::int(parse_integer(&d256).unwrap());
    let big_int_bad = Value::int(parse_integer(&d257).unwrap());
    let rat_ok = rat(&d256, &d256_alt);
    let rat_bad_num = rat(&d257, "3");
    let rat_bad_den = rat("3", &d257);
    let q5_ok = q5_of(&Value::int(parse_integer(&d256).unwrap()), &Value::int(parse_integer(&d256_alt).unwrap()), &Value::int(parse_integer(&d256).unwrap())).unwrap();
    let q5_bad_a = q5_of(&Value::int(parse_integer(&d257).unwrap()), &Value::int(1), &Value::int(3)).unwrap();
    let q5_bad_b = q5_of(&Value::int(1), &Value::int(parse_integer(&d257).unwrap()), &Value::int(3)).unwrap();
    let q5_bad_d = q5_of(&Value::int(1), &Value::int(1), &Value::int(parse_integer(&d257_alt).unwrap())).unwrap();

    for (tag, val, expect_ok) in [
        ("int_256", big_int_ok.clone(), true),
        ("int_257", big_int_bad.clone(), false),
        ("rat_256", rat_ok, true),
        ("rat_num_257", rat_bad_num, false),
        ("rat_den_257", rat_bad_den, false),
        ("q5_256", q5_ok, true),
        ("q5_a_257", q5_bad_a, false),
        ("q5_b_257", q5_bad_b, false),
        ("q5_d_257", q5_bad_d, false),
    ] {
        let rec = record_value(
            Value::int(1),
            "table",
            "none",
            "",
            "",
            "",
            "",
            "",
            "",
            "",
            vec![],
            vec![],
            vec![],
            vec![Value::record(vec![("n", val)])],
            vec![],
        );
        let res = decode(&rec);
        assert_eq!(res.is_ok(), expect_ok, "{tag}: {res:?}");
        if !expect_ok {
            let err = res.unwrap_err();
            assert_eq!(err.kind, RefusalKind::LimitExceeded, "{tag}");
            assert_eq!(err.limit.as_ref().map(|l| (l.name, l.actual, l.max)), Some(("exact_digits", 257, 256)));
        }
    }
    // Also check exact_digits inside cuts & radii!
    let cut_bad = record_value(
        Value::int(1),
        "table",
        "none",
        "",
        "",
        "n",
        "",
        "",
        "",
        "",
        vec![big_int_bad.clone()],
        vec!["text.dim", "accent.strong"],
        vec![],
        vec![Value::record(vec![("n", big_int_ok)])],
        vec![],
    );
    assert_eq!(decode(&cut_bad).unwrap_err().kind, RefusalKind::LimitExceeded);
    let rad_bad = record_value(
        Value::int(1),
        "table",
        "none",
        "",
        "",
        "",
        "n",
        "",
        "",
        "",
        vec![],
        vec![],
        vec![big_int_bad],
        vec![Value::record(vec![("n", Value::int(0))])],
        vec![],
    );
    assert_eq!(decode(&rad_bad).unwrap_err().kind, RefusalKind::LimitExceeded);

    // 10. MAX_CANONICAL_OUTPUT_BYTES (exact 2 MiB = 2_097_152 passes, 2_097_153 fails).
    const WIDE_FIELDS: [&str; 12] = ["f0", "f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9", "fa", "fb"];
    let s240 = "m".repeat(240);
    let make_row_with_total = |mut extra: usize| {
        let mut fields = Vec::with_capacity(12);
        for name in WIDE_FIELDS {
            let len = extra.min(255);
            extra -= len;
            fields.push((name, Value::text(&"m".repeat(len))));
        }
        assert_eq!(extra, 0);
        Value::record(fields)
    };
    let full_row = Value::record(WIDE_FIELDS.iter().map(|&name| (name, Value::text(&s240))).collect());
    let make_sized = |full_rows: usize, tail_extra: usize| {
        let mut rows: Vec<Value> = (0..full_rows).map(|_| full_row.clone()).collect();
        rows.push(make_row_with_total(tail_extra));
        record_value(Value::int(1), "table", "none", "", "", "", "", "", "", "", vec![], vec![], vec![], rows, vec![])
    };
    let base_len = decode(&make_sized(0, 0)).unwrap().canonical_bytes().len();
    let one_more_len = decode(&make_sized(1, 0)).unwrap().canonical_bytes().len();
    let row_stride = one_more_len - base_len;
    let full_rows = (MAX_CANONICAL_OUTPUT_BYTES - base_len) / row_stride;
    let probe = decode(&make_sized(full_rows, 0)).unwrap();
    let pad = MAX_CANONICAL_OUTPUT_BYTES - probe.canonical_bytes().len();
    let exact_at = decode(&make_sized(full_rows, pad)).unwrap();
    assert_eq!(exact_at.canonical_bytes().len(), MAX_CANONICAL_OUTPUT_BYTES);
    assert!(validate(exact_at, &SubjectBounds::default(), &tokens).is_ok());

    let err = decode(&make_sized(full_rows, pad + 1)).unwrap_err();
    assert_eq!(err.kind, RefusalKind::LimitExceeded);
    assert_eq!(
        err.limit.as_ref().map(|l| (l.name, l.actual, l.max)),
        Some(("canonical_output_bytes", MAX_CANONICAL_OUTPUT_BYTES as u64 + 1, MAX_CANONICAL_OUTPUT_BYTES as u64))
    );

    assert_eq!(MAX_CAPS, 600);
}

#[test]
fn refusal_converts_to_host_refusal_form_without_language_catalogue_code() {
    let bad = record_value(
        Value::int(99),
        "table",
        "none",
        "",
        "",
        "",
        "",
        "",
        "",
        "",
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
    );
    let refusal = decode(&bad).unwrap_err().into_refusal();
    assert_eq!(refusal.code, c600_shell_host::panels::record::REFUSED);
    assert!(refusal.code.starts_with("m6h:"));
    assert!(refusal.message.contains("WrongVersion"));
    assert!(refusal.message.contains("`v`"));
}

#[test]
fn canonical_cell_roundtrip_preserves_exact_components() {
    let n = ExactNumber::from_value(&q5(1, 2, 3), "q", None).unwrap();
    assert_eq!(CellValue::Exact(n.clone()).canonical_text(), r#"{"q5":["1","2","3"]}"#);
    assert_eq!(CellValue::OptionalExact(Some(n)).canonical_text(), r#"[{"q5":["1","2","3"]}]"#);
    assert_eq!(CellValue::OptionalExact(None).canonical_text(), "[]");

    // V1C-13 (Rule 2): Text inspection bytes match c600-run's encoder for accented, supplementary Unicode, quotes, backslashes.
    for sample in ["café", "😀", "a\"b\\c", "é😀\"\\"] {
        let mut run_bytes = Vec::new();
        encode(&Value::text(sample), &mut run_bytes).unwrap();
        let expected = std::str::from_utf8(&run_bytes).unwrap().strip_suffix('\n').unwrap();
        assert_eq!(CellValue::Text(sample.into()).canonical_text(), expected, "V1C-13: {sample}");
    }
}

#[test]
fn v1c_01_unavailable_row_aliasing_link_as_measurement_is_refused() {
    let tokens = chart_token_table();
    for bad_status in ["blocked", "uncertain", "incomplete"] {
        let row = Value::record(vec![
            ("cap", Value::int(7)),
            ("status", Value::text(bad_status)),
        ]);
        let cases = [
            ("value_only", "caps", "", "", "cap", "", vec![Value::int(1)], vec!["text.dim", "accent.strong"], vec![]),
            ("size_only", "caps", "", "", "", "cap", vec![], vec![], vec![Value::int(1)]),
            ("x_and_y", "xy", "cap", "cap", "", "", vec![], vec![], vec![]),
            ("all_jointly", "xy", "cap", "cap", "cap", "cap", vec![Value::int(1)], vec!["text.dim", "accent.strong"], vec![Value::int(1)]),
        ];
        for (name, layout, x, y, val, sz, cuts, ink, radii) in cases {
            let rec = record_value(
                Value::int(1),
                layout,
                "cap",
                x,
                y,
                val,
                sz,
                "cap",
                "cap",
                "status",
                cuts,
                ink,
                radii,
                vec![row.clone()],
                vec![],
            );
            let raw = decode(&rec).expect("decode");
            let err = validate(raw, &SubjectBounds::default(), &tokens)
                .expect_err(&format!("V1C-01: {bad_status}/{name} aliasing link must be refused"));
            assert_eq!(err.kind, RefusalKind::StatusValueConflict, "{bad_status}/{name}");
        }
    }
}

#[test]
fn v1c_11_oversized_bigint_rejected_before_gcd_or_decimal() {
    let mut big = Value::int(2);
    for _ in 0..17 {
        big = c600_run::value::mul(&big, &big).expect("square");
    }
    let Value::Int(huge) = big else { unreachable!() };
    let huge_int = Value::Int(huge.clone());
    // Unreduced Rat (huge / huge): cheap bit-length check MUST fire LimitExceeded BEFORE canonical_ratio's GCD!
    let unreduced_rat = Value::Rat(Arc::new(Ratio { num: (*huge).clone(), den: (*huge).clone() }));
    // Unreduced Q5 (huge, huge, huge): cheap bit-length check MUST fire LimitExceeded BEFORE canonical_quad's GCD!
    let unreduced_q5 =
        Value::Q5(Arc::new(c600_run::value::Quad { a: (*huge).clone(), b: (*huge).clone(), d: (*huge).clone() }));
    let check_refusals = || {
        let err_int = ExactNumber::from_value(&huge_int, "x", None).unwrap_err();
        assert_eq!(err_int.kind, RefusalKind::LimitExceeded);
        let err_rat = ExactNumber::from_value(&unreduced_rat, "x", None).unwrap_err();
        assert_eq!(err_rat.kind, RefusalKind::LimitExceeded, "Rat must fail bit-length limit before GCD");
        let err_q5 = ExactNumber::from_value(&unreduced_q5, "x", None).unwrap_err();
        assert_eq!(err_q5.kind, RefusalKind::LimitExceeded, "Q5 must fail bit-length limit before GCD");
    };
    clock::assert_cheaper_than(
        "V1C-11: bit-length refusal must run before GCD or decimal formatting",
        7,
        100,
        10,
        check_refusals,
        || {
            let decimal = huge.to_str_radix(10);
            assert!(decimal.len() > MAX_EXACT_DIGITS);
        },
    );
    // Exact boundary around 10^256 (bits == 851): 10^256 - 1 (256 digits) passes; 10^256 (257 digits) fails.
    let at_256 = Value::int(parse_integer(&"9".repeat(MAX_EXACT_DIGITS)).unwrap());
    assert!(ExactNumber::from_value(&at_256, "x", None).is_ok());
    let over_256 = Value::int(parse_integer(&format!("1{}", "0".repeat(MAX_EXACT_DIGITS))).unwrap());
    let err_257 = ExactNumber::from_value(&over_256, "x", None).unwrap_err();
    assert_eq!(err_257.kind, RefusalKind::LimitExceeded);
    assert_eq!(err_257.limit.as_ref().map(|l| (l.actual, l.max)), Some((257, 256)));
}

#[test]
fn puzzle_layout_admits_bounds_and_refuses_invalid_rows_naming_row_and_value() {
    let tokens = chart_token_table();
    let row = |piece: i64, mark: &str, label: &str| {
        Value::record(vec![
            ("label", Value::text(label)),
            ("mark", Value::text(mark)),
            ("piece", Value::int(piece)),
        ])
    };
    let puzzle = |rows: Vec<Value>, edges: Vec<Value>| {
        record_value(
            Value::int(1),
            "puzzle",
            "piece",
            "",
            "",
            "",
            "",
            "label",
            "piece",
            "",
            vec![],
            vec![],
            vec![],
            rows,
            edges,
        )
    };

    // Valid record with all four mark kinds, a 24-sign label, and edges.
    let label_24 = "123456789012345678901234";
    let ok = puzzle(
        vec![
            row(42, "piece", label_24),
            row(115, "place", "buf A"),
            row(237, "stop", "stop 1"),
            row(177_119, "end", "goal"),
        ],
        vec![edge(0, 1), edge(1, 2), edge(2, 3)],
    );
    let raw = decode(&ok).expect("decode puzzle layout");
    let raw_bytes = decode_canonical(raw.canonical_bytes()).expect("canonical roundtrip");
    assert_eq!(raw.record_digest(), raw_bytes.record_digest());
    let validated = validate(raw, &SubjectBounds::default(), &tokens).expect("validate puzzle layout");
    let resolved = resolve_columns(&validated).expect("resolve puzzle layout");
    assert_eq!(resolved.layout().as_str(), "puzzle");
    assert_eq!(resolved.rows().len(), 4);
    assert_eq!(resolved.rows()[0].link(), Some(ResolvedLink::Piece(42)));
    assert_eq!(resolved.rows()[0].label(), Some(label_24));
    assert_eq!(resolved.rows()[3].link(), Some(ResolvedLink::Piece(177_119)));

    // 64 rows and 64 edges pass; 65 rows and 65 edges are refused.
    let rows64: Vec<Value> = (0..64i64).map(|i| row(i, "stop", "s")).collect();
    let edges64: Vec<Value> = (0..64i64).map(|i| edge(i, (i + 1) % 64)).collect();
    assert!(validate(decode(&puzzle(rows64.clone(), edges64.clone())).unwrap(), &SubjectBounds::default(), &tokens).is_ok());

    let mut rows65 = rows64.clone();
    rows65.push(row(64, "stop", "s"));
    let err = validate(decode(&puzzle(rows65, vec![])).unwrap(), &SubjectBounds::default(), &tokens).unwrap_err();
    assert_eq!(err.kind, RefusalKind::LimitExceeded);
    assert_eq!(err.field.as_deref(), Some("rows"));
    assert_eq!(err.limit.as_ref().map(|l| (l.actual, l.max)), Some((65, 64)));

    let mut edges65 = edges64;
    edges65.push(edge(0, 2));
    let err = validate(decode(&puzzle(rows64, edges65)).unwrap(), &SubjectBounds::default(), &tokens).unwrap_err();
    assert_eq!(err.kind, RefusalKind::LimitExceeded);
    assert_eq!(err.field.as_deref(), Some("edges"));
    assert_eq!(err.limit.as_ref().map(|l| (l.actual, l.max)), Some((65, 64)));

    // Unknown mark names row and value.
    let bad_mark = puzzle(vec![row(1, "piece", "a"), row(2, "arrow", "b")], vec![]);
    let err = validate(decode(&bad_mark).unwrap(), &SubjectBounds::default(), &tokens).unwrap_err();
    assert_eq!(err.row, Some(1));
    assert!(err.message.contains("arrow"), "{}", err);

    // 25-sign label names row and value.
    let label_25 = "1234567890123456789012345";
    let bad_label = puzzle(vec![row(1, "piece", "ok"), row(2, "end", label_25)], vec![]);
    let err = validate(decode(&bad_label).unwrap(), &SubjectBounds::default(), &tokens).unwrap_err();
    assert_eq!(err.kind, RefusalKind::LimitExceeded);
    assert_eq!(err.row, Some(1));
    assert!(err.message.contains(label_25), "{}", err);

    // Piece outside 0..177,119 names row and value.
    let bad_piece = puzzle(vec![row(177_120, "piece", "bad")], vec![]);
    let err = validate(decode(&bad_piece).unwrap(), &SubjectBounds::default(), &tokens).unwrap_err();
    assert_eq!(err.kind, RefusalKind::InvalidLink);
    assert_eq!(err.row, Some(0));
    assert!(err.message.contains("177120"), "{}", err);

    // Missing `mark` field refused.
    let no_mark = puzzle(vec![Value::record(vec![("label", Value::text("x")), ("piece", Value::int(1))])], vec![]);
    let err = validate(decode(&no_mark).unwrap(), &SubjectBounds::default(), &tokens).unwrap_err();
    assert_eq!(err.field.as_deref(), Some("mark"));

    // Non-empty x, y, size, cuts, radii and kind != "piece" refused.
    let bad_cases = [
        ("kind", record_value(Value::int(1), "puzzle", "cap", "", "", "", "", "", "piece", "", vec![], vec![], vec![], vec![row(1, "piece", "a")], vec![])),
        ("x", record_value(Value::int(1), "puzzle", "piece", "piece", "", "", "", "", "piece", "", vec![], vec![], vec![], vec![row(1, "piece", "a")], vec![])),
        ("y", record_value(Value::int(1), "puzzle", "piece", "", "piece", "", "", "", "piece", "", vec![], vec![], vec![], vec![row(1, "piece", "a")], vec![])),
        ("size", record_value(Value::int(1), "puzzle", "piece", "", "", "", "piece", "", "piece", "", vec![], vec![], vec![], vec![row(1, "piece", "a")], vec![])),
        ("cuts", record_value(Value::int(1), "puzzle", "piece", "", "", "piece", "", "", "piece", "", vec![Value::int(1)], vec!["text.dim", "accent.strong"], vec![], vec![row(1, "piece", "a")], vec![])),
        ("radii", record_value(Value::int(1), "puzzle", "piece", "", "", "", "", "", "piece", "", vec![], vec![], vec![Value::int(1)], vec![row(1, "piece", "a")], vec![])),
    ];
    for (field, rec) in bad_cases {
        let err = validate(decode(&rec).unwrap(), &SubjectBounds::default(), &tokens)
            .expect_err(&format!("expected refusal for `{field}`"));
        assert_eq!(err.field.as_deref(), Some(field), "{err}");
    }
}

#[test]
fn puzzle_layout_refuses_numeric_label_while_old_layouts_keep_it() {
    let tokens = chart_token_table();
    let num_row = Value::record(vec![
        ("mark", Value::text("piece")),
        ("num", Value::int(7)),
        ("opt", Value::list(vec![Value::int(3)])),
        ("piece", Value::int(42)),
    ]);
    for col in ["piece", "num", "opt"] {
        let rec = record_value(
            Value::int(1), "puzzle", "piece", "", "", "", "", col, "piece", "",
            vec![], vec![], vec![], vec![num_row.clone()], vec![],
        );
        let err = validate(decode(&rec).unwrap(), &SubjectBounds::default(), &tokens)
            .expect_err(&format!("numeric label `{col}` must be refused in puzzle layout"));
        assert_eq!(err.kind, RefusalKind::InvalidType, "{err}");
        assert_eq!(err.field.as_deref(), Some("label"), "{err}");
    }
    // Old layouts keep accepting numeric labels.
    let xy = record_value(
        Value::int(1), "xy", "piece", "num", "num", "", "", "num", "piece", "",
        vec![], vec![], vec![], vec![num_row.clone()], vec![],
    );
    let tbl = record_value(
        Value::int(1), "table", "piece", "", "", "", "", "num", "piece", "",
        vec![], vec![], vec![], vec![num_row], vec![],
    );
    assert!(validate(decode(&xy).unwrap(), &SubjectBounds::default(), &tokens).is_ok());
    assert!(validate(decode(&tbl).unwrap(), &SubjectBounds::default(), &tokens).is_ok());
}
