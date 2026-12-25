//! V1-03 test suite: decoding, validation, column resolution, all record limits at and one above boundary, exact value
//! kinds, missing-value preservation, status rules, and real `c600-check` + child-process execution of `capmap.6cs`
//! and `heightmap.6cs`.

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
use c600_shell_host::panels::record::{
    decode, decode_canonical, resolve_columns, validate, CellValue, ExactNumber, ObjectKind, RefusalKind, ResolvedLink,
    RowStatus, SubjectBounds, ViewLayout, MAX_CANONICAL_OUTPUT_BYTES, MAX_CAPS, MAX_COLOUR_BUCKETS, MAX_EDGES,
    MAX_EXACT_DIGITS, MAX_LABELS, MAX_LABEL_BYTES, MAX_PIECES, MAX_RADII_THRESHOLDS, MAX_ROWS, MAX_ROW_FIELDS,
    MAX_TEXT_BYTES, MAX_TOTAL_LABEL_BYTES,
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

/// Converts a `rim_summary` JSON object (as produced by `c600_jumble::observe::cuts::rim_summary` or Look Lab's
/// `rim.json`) into the `c600_run::value::Value` declared by `capmap.6cs`:
/// `record { complete: Bool, rows: List<record { N_c: List<Nat>, cap: Nat, status: Text }> }`.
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

/// Converts a `c600_jumble::observe::heights` JSON object into the `c600_run::value::Value` declared by
/// `heightmap.6cs`:
/// `record { lattice_key: Text, poses: Map<Text, record { branches: List<Int>, count: Nat, domain: Text, heights: List<Nat> }> }`.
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

/// Minimal `c600_run::interp::Host` serving named snapshot queries and capturing `publish_view` outputs.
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

    fn sink(&mut self, sink: &Sink, value: &Value, bytes: &[u8]) -> Result<(), &'static str> {
        match sink {
            Sink::View => {
                self.published.push((value.clone(), bytes.to_vec()));
                Ok(())
            }
            _ => Err(c600_run::meter::code::NOT_GRANTED),
        }
    }
}

/// Helper to build a valid closed V1-03 view record `Value`.
#[allow(clippy::too_many_arguments)]
fn make_record(
    v: Value,
    layout: &str,
    kind: &str,
    x: &str,
    y: &str,
    value: &str,
    size: &str,
    label: &str,
    link: &str,
    status: &str,
    cuts: Vec<Value>,
    ink: Vec<&str>,
    radii: Vec<Value>,
    rows: Vec<Value>,
    edges: Vec<Value>,
) -> Value {
    Value::record(vec![
        ("cuts", Value::list(cuts)),
        ("edges", Value::list(edges)),
        ("ink", Value::list(ink.into_iter().map(Value::text).collect())),
        ("kind", Value::text(kind)),
        ("label", Value::text(label)),
        ("layout", Value::text(layout)),
        ("link", Value::text(link)),
        ("radii", Value::list(radii)),
        ("rows", Value::list(rows)),
        ("size", Value::text(size)),
        ("status", Value::text(status)),
        ("v", v),
        ("value", Value::text(value)),
        ("x", Value::text(x)),
        ("y", Value::text(y)),
    ])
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
    let expected = make_record(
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

    // 4. Decode (both Value and canonical bytes), validate, resolve columns.
    let raw = decode(published_val).expect("decode published Value");
    let raw_from_bytes = decode_canonical(published_bytes).expect("decode canonical bytes");
    assert_eq!(raw.record_digest, raw_from_bytes.record_digest);
    assert_eq!(raw.record_digest, sha256_hex(&expected_bytes));
    let validated = validate(raw, &SubjectBounds::default()).expect("validate 600 solved caps");
    let resolved = resolve_columns(&validated).expect("resolve 600 solved caps");
    assert_eq!(resolved.layout, ViewLayout::Caps);
    assert_eq!(resolved.kind, ObjectKind::Cap);
    assert_eq!(resolved.rows.len(), 600);
    for (i, row) in resolved.rows.iter().enumerate() {
        assert_eq!(row.link, Some(ResolvedLink::Cap(i as u32)));
        assert_eq!(row.value, Some(ExactNumber::from_i64(0)));
        assert_eq!(row.status, Some(RowStatus::Admissible));
        assert_eq!(row.label.as_deref(), Some("0"));
    }
}

/// Second fixture: `heightmap.6cs` checked with the real `c600-check` and executed against `c600_jumble::observe::heights`.
#[test]
fn heightmap_fixture_typechecks_and_publishes() {
    let exact = load_exact(&repo().join("assets")).expect("shipped jumble model loads");
    let solved = JumbleState::new(None);
    let h = jumble_heights(&exact, &solved).expect("heights on solved");
    let heights_val = heights_json_to_run_value(&h);
    let source = fixture_bytes("heightmap.6cs");

    let job = Job {
        sources: vec![source],
        module: "heightmap".into(),
        entry: "draw".into(),
        args: Vec::new(),
        options: JobOptions { record: false, ..JobOptions::new(VIEW_LIMITS) },
    };
    let mut host = ViewScriptHost::new("heights", heights_val);
    let ended = run_in_process(&job, &mut host, None);
    let Ended::Ran(ran) = ended else {
        panic!("heightmap.6cs failed real c600-check: {ended:?}");
    };
    assert_eq!(ran.summary.outcome, Outcome::Completed, "{:?}", ran.summary);
    assert_eq!(host.published.len(), 1);
    let raw = decode(&host.published[0].0).expect("decode heightmap");
    let validated = validate(raw, &SubjectBounds::default()).expect("validate heightmap");
    let resolved = resolve_columns(&validated).expect("resolve heightmap");
    assert_eq!(resolved.layout, ViewLayout::Xy);
    assert_eq!(resolved.kind, ObjectKind::None);
    assert_eq!(resolved.rows.len(), 1);
    assert_eq!(resolved.rows[0].x, Some(ExactNumber::from_i64(0)));
    assert_eq!(resolved.rows[0].y, Some(ExactNumber::from_i64(0)));
    assert_eq!(resolved.rows[0].size, Some(ExactNumber::from_i64(177_120)));
}

#[test]
fn mixed_admissible_blocked_uncertain_incomplete_caps_preserve_missing_and_reject_conflicts() {
    // 1. Run capmap.6cs on real Look Lab wj-ia-300 rim.json (admissible + blocked mixture).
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
    let validated = validate(decode(&host.published[0].0).unwrap(), &SubjectBounds::default()).unwrap();
    let resolved = resolve_columns(&validated).unwrap();
    assert_eq!(resolved.rows.len(), 600);
    // Cap 0 is blocked with missing N_c; cap 91 is admissible with N_c = 957.
    assert_eq!(resolved.rows[0].status, Some(RowStatus::Blocked));
    assert_eq!(resolved.rows[0].value, None, "blocked cap keeps missing measurement");
    assert_eq!(resolved.rows[0].label, None, "blocked cap keeps missing label");
    assert_eq!(resolved.rows[91].status, Some(RowStatus::Admissible));
    assert_eq!(resolved.rows[91].value, Some(ExactNumber::from_i64(957)));

    // 2. All four statuses admitted when blocked/uncertain/incomplete have missing measurements.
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
    let rec = make_record(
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
    let res = resolve_columns(&validate(decode(&rec).unwrap(), &SubjectBounds::default()).unwrap()).unwrap();
    assert_eq!(res.rows[0].value, Some(ExactNumber::from_i64(2)));
    assert_eq!(res.rows[1].value, None);
    assert_eq!(res.rows[2].value, None);
    assert_eq!(res.rows[3].value, None);

    // 3. Blocked, uncertain or incomplete carrying a numeric measurement is refused.
    for bad_status in ["blocked", "uncertain", "incomplete"] {
        let bad = make_record(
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
        let err = validate(decode(&bad).unwrap(), &SubjectBounds::default()).unwrap_err();
        assert_eq!(err.kind, RefusalKind::StatusValueConflict, "{bad_status}");
        assert_eq!(err.field.as_deref(), Some("N_c"));
        assert_eq!(err.row, Some(0));
    }

    // 4. Unknown status is refused.
    let bad_status = make_record(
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
    let err = validate(decode(&bad_status).unwrap(), &SubjectBounds::default()).unwrap_err();
    assert_eq!(err.kind, RefusalKind::InvalidStatus);
    assert_eq!(err.row, Some(0));
}

#[test]
fn selected_120_caps_and_duplicate_or_out_of_range_links() {
    // 120 distinct selected caps succeed on the 20x30 sheet.
    let rows: Vec<Value> = (0..120i64)
        .map(|i| {
            Value::record(vec![
                ("N_c", Value::list(vec![Value::int(i % 5)])),
                ("cap", Value::int(i * 5)),
                ("status", Value::text("admissible")),
            ])
        })
        .collect();
    let rec = make_record(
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
    let res = resolve_columns(&validate(decode(&rec).unwrap(), &SubjectBounds::default()).unwrap()).unwrap();
    assert_eq!(res.rows.len(), 120);

    // Duplicate cap on caps sheet is refused.
    let dup = make_record(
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
    let err = validate(decode(&dup).unwrap(), &SubjectBounds::default()).unwrap_err();
    assert_eq!(err.kind, RefusalKind::InvalidLink);
    assert_eq!(err.row, Some(1));

    // Cap 599 succeeds; cap 600 and negative cap -1 fail.
    for (cap, ok) in [(599i64, true), (600, false), (-1, false)] {
        let rec = make_record(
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
        let r = validate(decode(&rec).unwrap(), &SubjectBounds::default());
        assert_eq!(r.is_ok(), ok, "cap={cap}: {r:?}");
        if !ok {
            assert_eq!(r.unwrap_err().kind, RefusalKind::InvalidLink);
        }
    }

    // Piece 177_119 succeeds; piece 177_120 fails.
    for (piece, ok) in [(i64::from(MAX_PIECES - 1), true), (i64::from(MAX_PIECES), false)] {
        let rec = make_record(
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
        let r = validate(decode(&rec).unwrap(), &SubjectBounds::default());
        assert_eq!(r.is_ok(), ok, "piece={piece}");
        if !ok {
            assert_eq!(r.unwrap_err().kind, RefusalKind::InvalidLink);
        }
    }
}

#[test]
fn rejects_unknown_field_missing_field_version_selector_token_layout_kind() {
    // Unknown field (including attempted `commands` field).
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

    // Missing required field (`radii`).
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

    // Wrong version.
    for v in [0, 2, -1] {
        let rec = make_record(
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

    // Unknown layout and unknown kind.
    let bad_layout =
        make_record(Value::int(1), "3d", "none", "", "", "", "", "", "", "", vec![], vec![], vec![], vec![], vec![]);
    assert_eq!(decode(&bad_layout).unwrap_err().kind, RefusalKind::UnknownLayout);

    let bad_kind = make_record(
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

    // Selector that is an expression or path rather than a direct field name.
    for expr_sel in ["a.b", "a+1", "rows[0]", "1bad", "a b"] {
        let rec = make_record(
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

    // Misspelled / unknown column selector.
    let bad_col = make_record(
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
    let err = validate(decode(&bad_col).unwrap(), &SubjectBounds::default()).unwrap_err();
    assert_eq!(err.kind, RefusalKind::UnknownColumn);
    assert_eq!(err.field.as_deref(), Some("x"));

    // Unknown or host-reserved token in `ink`.
    for bad_token in ["not.a.token", "state.committed", "severity.ok", "commit.goal.met", "rail.status.solved"] {
        let rec = make_record(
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
        let err = validate(decode(&rec).unwrap(), &SubjectBounds::default()).unwrap_err();
        assert_eq!(err.kind, RefusalKind::UnknownToken, "{bad_token}");
        assert_eq!(err.field.as_deref(), Some("ink"));
    }
}

#[test]
fn rejects_wrong_scale_lengths_and_non_increasing_or_equal_thresholds() {
    let row = vec![Value::record(vec![("x", Value::int(1)), ("y", Value::int(2)), ("s", Value::int(3))])];

    // Wrong ink length relative to cuts.
    let short_ink = make_record(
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
        validate(decode(&short_ink).unwrap(), &SubjectBounds::default()).unwrap_err().kind,
        RefusalKind::ScaleLengthMismatch
    );

    let long_ink = make_record(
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
        validate(decode(&long_ink).unwrap(), &SubjectBounds::default()).unwrap_err().kind,
        RefusalKind::ScaleLengthMismatch
    );

    // Non-empty cuts when value is empty.
    let cuts_no_val = make_record(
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
        validate(decode(&cuts_no_val).unwrap(), &SubjectBounds::default()).unwrap_err().kind,
        RefusalKind::ScaleLengthMismatch
    );

    // Non-empty radii when size is empty.
    let radii_no_size = make_record(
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
        validate(decode(&radii_no_size).unwrap(), &SubjectBounds::default()).unwrap_err().kind,
        RefusalKind::ScaleLengthMismatch
    );

    // Equal and decreasing thresholds across Int, Rat and Q5.
    let bad_cuts_cases = vec![
        vec![Value::int(2), Value::int(2)],
        vec![Value::int(4), Value::int(1)],
        vec![rat("1", "2"), q5(1, 0, 2)],
        vec![q5(1, 1, 2), q5(2, 2, 4)],
        vec![Value::int(3), rat("6", "2")],
    ];
    for cuts in bad_cuts_cases {
        let rec = make_record(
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
        let err = validate(decode(&rec).unwrap(), &SubjectBounds::default()).unwrap_err();
        assert_eq!(err.kind, RefusalKind::ThresholdsNotIncreasing);
    }

    // Equal thresholds in radii too.
    let equal_radii = make_record(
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
        validate(decode(&equal_radii).unwrap(), &SubjectBounds::default()).unwrap_err().kind,
        RefusalKind::ThresholdsNotIncreasing
    );
}

#[test]
fn accepts_rationals_q5_signed_differences_and_rejects_forbidden_values_and_edges() {
    // Valid exact rationals, Q5, signed negative differences, bounded text and 0/1 lists.
    let valid = make_record(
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
    let resolved = resolve_columns(&validate(decode(&valid).unwrap(), &SubjectBounds::default()).unwrap()).unwrap();
    assert_eq!(resolved.rows.len(), 2);
    assert_eq!(resolved.rows[1].value, None);
    assert_eq!(resolved.rows[1].size, None);

    // Forbidden values inside rows: Approx, Bool, Fn, nested Record, 2-element list, control char, markup, command, evidence.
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
        let rec = make_record(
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

    // Non-homogeneous rows refused.
    let hetero = make_record(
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
    let err = validate(decode(&hetero).unwrap(), &SubjectBounds::default()).unwrap_err();
    assert_eq!(err.kind, RefusalKind::SchemaMismatch);
    assert_eq!(err.row, Some(1));

    // Malformed edges: wrong length, negative, out-of-range.
    let one_row = vec![Value::record(vec![("x", Value::int(0)), ("y", Value::int(0))])];
    for bad_edges in [
        vec![Value::list(vec![Value::int(0)])],
        vec![Value::list(vec![Value::int(0), Value::int(0), Value::int(0)])],
        vec![edge(-1, 0)],
    ] {
        let rec = make_record(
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
    let oob_edge = make_record(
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
    let err = validate(decode(&oob_edge).unwrap(), &SubjectBounds::default()).unwrap_err();
    assert_eq!(err.kind, RefusalKind::InvalidEdge);
    assert_eq!(err.row, Some(0));
}

/// Tests every V1-03 record limit exactly at its boundary and one above its boundary.
#[test]
fn every_record_limit_exactly_at_and_one_above_boundary() {
    // 1. MAX_ROWS (4,096 vs 4,097).
    let make_n_rows = |n: usize| {
        let rows = (0..n).map(|i| Value::record(vec![("x", Value::int(i as i64)), ("y", Value::int(0))])).collect();
        make_record(Value::int(1), "xy", "none", "x", "y", "", "", "", "", "", vec![], vec![], vec![], rows, vec![])
    };
    assert!(validate(decode(&make_n_rows(MAX_ROWS)).unwrap(), &SubjectBounds::default()).is_ok());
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
        make_record(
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
    assert!(validate(decode(&make_n_edges(MAX_EDGES)).unwrap(), &SubjectBounds::default()).is_ok());
    let err = decode(&make_n_edges(MAX_EDGES + 1)).unwrap_err();
    assert_eq!(err.kind, RefusalKind::LimitExceeded);
    assert_eq!(err.limit.as_ref().map(|l| (l.name, l.actual, l.max)), Some(("edges", 8193, 8192)));

    // 3. MAX_ROW_FIELDS (12 vs 13).
    let make_n_fields = |n: usize| {
        let names: Vec<String> = (0..n).map(|i| format!("f{i}")).collect();
        let fields: Vec<(&str, Value)> = names.iter().map(|s| (s.as_str(), Value::int(0))).collect();
        make_record(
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
    assert!(validate(decode(&make_n_fields(MAX_ROW_FIELDS)).unwrap(), &SubjectBounds::default()).is_ok());
    let err = decode(&make_n_fields(MAX_ROW_FIELDS + 1)).unwrap_err();
    assert_eq!(err.kind, RefusalKind::LimitExceeded);
    assert_eq!(err.limit.as_ref().map(|l| (l.name, l.actual, l.max)), Some(("row_fields", 13, 12)));

    // 4. MAX_LABEL_BYTES (64 vs 65).
    let make_label = |len: usize| {
        let s = "a".repeat(len);
        make_record(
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
    assert!(validate(decode(&make_label(MAX_LABEL_BYTES)).unwrap(), &SubjectBounds::default()).is_ok());
    let err = validate(decode(&make_label(MAX_LABEL_BYTES + 1)).unwrap(), &SubjectBounds::default()).unwrap_err();
    assert_eq!(err.kind, RefusalKind::LimitExceeded);
    assert_eq!(err.limit.as_ref().map(|l| (l.name, l.actual, l.max)), Some(("label_bytes", 65, 64)));

    // 5. MAX_TOTAL_LABEL_BYTES (128 KiB = 2048 * 64 vs +1 byte).
    let s64 = "x".repeat(64);
    let mut rows_at: Vec<Value> = (0..2048).map(|_| Value::record(vec![("lbl", Value::text(&s64))])).collect();
    let rec_at = make_record(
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
    let val_at = validate(decode(&rec_at).unwrap(), &SubjectBounds::default()).unwrap();
    assert_eq!(val_at.label_bytes, MAX_TOTAL_LABEL_BYTES);

    rows_at.push(Value::record(vec![("lbl", Value::text("z"))]));
    let rec_over = make_record(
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
    let err = validate(decode(&rec_over).unwrap(), &SubjectBounds::default()).unwrap_err();
    assert_eq!(err.kind, RefusalKind::LimitExceeded);
    assert_eq!(
        err.limit.as_ref().map(|l| (l.name, l.actual, l.max)),
        Some(("total_label_bytes", MAX_TOTAL_LABEL_BYTES as u64 + 1, MAX_TOTAL_LABEL_BYTES as u64))
    );

    // 6. MAX_LABELS (4,096 labels of 1 byte each fit inside 4,096 rows and 128 KiB).
    let rows_4096_labels: Vec<Value> =
        (0..MAX_LABELS).map(|_| Value::record(vec![("lbl", Value::text("a"))])).collect();
    let rec_4096_labels = make_record(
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
        rows_4096_labels,
        vec![],
    );
    assert_eq!(validate(decode(&rec_4096_labels).unwrap(), &SubjectBounds::default()).unwrap().label_count, MAX_LABELS);

    // 7. MAX_TEXT_BYTES (256 vs 257 on a non-label text column).
    let make_text = |len: usize| {
        let s = "t".repeat(len);
        make_record(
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
    assert!(validate(decode(&make_text(MAX_TEXT_BYTES)).unwrap(), &SubjectBounds::default()).is_ok());
    let err = decode(&make_text(MAX_TEXT_BYTES + 1)).unwrap_err();
    assert_eq!(err.kind, RefusalKind::LimitExceeded);
    assert_eq!(err.limit.as_ref().map(|l| (l.name, l.actual, l.max)), Some(("text_bytes", 257, 256)));

    // 8. MAX_COLOUR_BUCKETS (8 inks / 7 cuts vs 9 inks / 8 cuts).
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
    let rec_8 = make_record(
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
        tokens_8,
        vec![],
        one_row.clone(),
        vec![],
    );
    assert!(validate(decode(&rec_8).unwrap(), &SubjectBounds::default()).is_ok());
    let rec_9 = make_record(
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
        tokens_9,
        vec![],
        one_row.clone(),
        vec![],
    );
    let err = validate(decode(&rec_9).unwrap(), &SubjectBounds::default()).unwrap_err();
    assert_eq!(err.kind, RefusalKind::LimitExceeded);
    assert_eq!(
        err.limit.as_ref().map(|l| (l.name, l.actual, l.max)),
        Some(("colour_buckets", (MAX_COLOUR_BUCKETS + 1) as u64, MAX_COLOUR_BUCKETS as u64))
    );

    // 9. MAX_RADII_THRESHOLDS (3 vs 4).
    let rec_r3 = make_record(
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
    assert!(validate(decode(&rec_r3).unwrap(), &SubjectBounds::default()).is_ok());
    let rec_r4 = make_record(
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
    let err = validate(decode(&rec_r4).unwrap(), &SubjectBounds::default()).unwrap_err();
    assert_eq!(err.kind, RefusalKind::LimitExceeded);
    assert_eq!(
        err.limit.as_ref().map(|l| (l.name, l.actual, l.max)),
        Some(("radii_thresholds", (MAX_RADII_THRESHOLDS + 1) as u64, MAX_RADII_THRESHOLDS as u64))
    );

    // 10. MAX_EXACT_DIGITS (256 vs 257).
    let big_ok = Value::int(parse_integer(&"9".repeat(MAX_EXACT_DIGITS)).unwrap());
    let big_bad = Value::int(parse_integer(&"9".repeat(MAX_EXACT_DIGITS + 1)).unwrap());
    let rec_d_ok = make_record(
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
        vec![Value::record(vec![("n", big_ok)])],
        vec![],
    );
    assert!(validate(decode(&rec_d_ok).unwrap(), &SubjectBounds::default()).is_ok());
    let rec_d_bad = make_record(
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
        vec![Value::record(vec![("n", big_bad)])],
        vec![],
    );
    let err = decode(&rec_d_bad).unwrap_err();
    assert_eq!(err.kind, RefusalKind::LimitExceeded);
    assert_eq!(err.limit.as_ref().map(|l| (l.name, l.actual, l.max)), Some(("exact_digits", 257, 256)));

    // 11. MAX_CANONICAL_OUTPUT_BYTES (exact 2 MiB = 2_097_152 passes, 2_097_153 fails).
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
        make_record(Value::int(1), "table", "none", "", "", "", "", "", "", "", vec![], vec![], vec![], rows, vec![])
    };
    let base_len = decode(&make_sized(0, 0)).unwrap().canonical_bytes.len();
    let one_more_len = decode(&make_sized(1, 0)).unwrap().canonical_bytes.len();
    let row_stride = one_more_len - base_len;
    let full_rows = (MAX_CANONICAL_OUTPUT_BYTES - base_len) / row_stride;
    let probe = decode(&make_sized(full_rows, 0)).unwrap();
    let pad = MAX_CANONICAL_OUTPUT_BYTES - probe.canonical_bytes.len();
    let exact_at = decode(&make_sized(full_rows, pad)).unwrap();
    assert_eq!(exact_at.canonical_bytes.len(), MAX_CANONICAL_OUTPUT_BYTES);
    assert!(validate(exact_at, &SubjectBounds::default()).is_ok());

    let err = decode(&make_sized(full_rows, pad + 1)).unwrap_err();
    assert_eq!(err.kind, RefusalKind::LimitExceeded);
    assert_eq!(
        err.limit.as_ref().map(|l| (l.name, l.actual, l.max)),
        Some(("canonical_output_bytes", MAX_CANONICAL_OUTPUT_BYTES as u64 + 1, MAX_CANONICAL_OUTPUT_BYTES as u64,))
    );

    // Confirm MAX_CAPS boundary constant matches 600.
    assert_eq!(MAX_CAPS, 600);
}

#[test]
fn refusal_converts_to_host_refusal_form_without_language_catalogue_code() {
    let bad = make_record(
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
}
