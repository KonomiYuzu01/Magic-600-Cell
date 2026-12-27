//! V1-05 test suite: exact layout, scale encoding, 20x30 CapSheet parity with CapMap.cs / cap-layout.json,
//! publication construction, bit-for-bit reconstruction from admitted `Publication` alone, host `TokenTable` binding,
//! exact pixel-space hit testing with deterministic shared boundaries and rectangular viewports, stale pick refusal
//! across all bindings/generations/target views/live dependencies, multi-branch source attribution, clipped-edge
//! refusal, and maximum-count + near-2-MiB workloads.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use c600_digest::sha256_hex;
use c600_display::canonical;
use c600_display::pick::PickBinding;
use c600_display::plan::{
    Content, InstanceId, MapId, ObjectId, PlanId, Primitive, Publication, RevisionRef, SourceLink, ViewId,
};
use c600_display::produce::{fixture_context, revision as full_revision, GeometryInput};
use c600_display::source::admissions;
use c600_display::validate::{validate as validate_display, Context, LimitProfile, Shown};
use c600_kernel::json::{self, Value as JsonValue};
use c600_kernel::Kernel;
use c600_run::interp::{Host, Request, RowTariff, Sink};
use c600_run::meter::Outcome;
use c600_run::value::{parse_integer, parse_ratio, q5_of, Ratio, Value};
use c600_runtime::{run_in_process, Ended, Job, JobOptions};
use c600_shell_host::panels::layout::{
    clip_segment_exact, encode_scale, exact_to_f32, fit, fit_clipped, CapSheet, EncodedInk, EncodedRadius, ExactRect,
    FitBounds, Viewport, CAP_COLS, CAP_COUNT, CAP_ROWS,
};
use c600_shell_host::panels::pick::{
    hit_test, resolve_selection, HitCandidate, HitResult, PickStamp, PixelPoint, SelectionOutcome, SelectionTarget,
};
use c600_shell_host::panels::publication::{
    build_publication, reconstruct_from_publication, DrawnCoverage, EndMark, FreeMark, PublicationInputs,
    SourceAttribution, SourceOrigin, UnplacedRow, ViewPublication, COVERAGE_DEPENDENCY, DISPLAY_LIMIT_MESSAGE,
    MAX_SOURCE_MISSING_REASON_BYTES, VIEW_MAP_ID, VIEW_PLAN_ID,
};
use c600_shell_host::panels::record::{
    chart_token_table, decode, record_value, resolve_columns, validate, ExactNumber, RefusalKind, ResolvedColumns,
    ResolvedLink, RowStatus, SubjectBounds, MAX_PUBLICATION_BYTES,
};
use c600_shell_host::VIEW_LIMITS;
use c600_syntax::{lower, parse};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn fixture_bytes(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/views").join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()))
}

fn display_env() -> (Context, RevisionRef) {
    let assets = repo().join("assets");
    let geometry = GeometryInput::load(&assets).expect("shipped geometry");
    let kernel = Kernel::load(&assets).expect("shipped kernel");
    let base = full_revision(&geometry.identity, 1, &kernel.solved());
    let mut ctx = fixture_context(&geometry, LimitProfile::uniform("view-test/1", 1 << 30));
    // Supply the approved host chart TokenTable through c600_display::validate::Context (Wish 1 / TASK.md item 3).
    ctx.tokens = chart_token_table();
    (ctx, base)
}

fn resolve_ok(value: &Value) -> ResolvedColumns {
    let raw = decode(value).expect("decode");
    let validated = validate(raw, &SubjectBounds::default(), &chart_token_table()).expect("validate");
    resolve_columns(&validated).expect("resolve")
}

fn rat(n: &str, d: &str) -> Value {
    let (n, d) = parse_ratio(n, d).expect("valid ratio");
    Value::Rat(Arc::new(Ratio::new(n, d)))
}

fn exact_rat(n: &str, d: &str) -> ExactNumber {
    ExactNumber::from_ratio(n, d, "test").expect("valid exact ratio")
}

fn q5(a: i64, b: i64, d: i64) -> Value {
    q5_of(&Value::int(a), &Value::int(b), &Value::int(d)).expect("valid Q5")
}

fn binding_for(view: &ViewPublication, viewport: (u32, u32)) -> PickBinding {
    PickBinding {
        device_epoch: 1,
        surface: 1,
        surface_generation: 1,
        view: view.drawing().0.target,
        view_generation: 1,
        publication_generation: 1,
        camera: 1,
        viewport,
        visibility: 1,
        interaction: 1,
        dependencies: view.validated().dependencies.clone(),
    }
}

fn stamp_for(view: &ViewPublication, viewport: (u32, u32)) -> PickStamp {
    PickStamp::from_binding(view, &binding_for(view, viewport))
}

/// First test required by V1-05: adjacent large integers (`10^40` and `10^40 + 1`, indistinguishable in binary64)
/// retain distinct exact inspection values, distinct threshold buckets, and distinct normalized coordinates.
#[test]
fn adjacent_large_integers_keep_distinct_values() {
    let lo_str = format!("1{}", "0".repeat(40));
    let hi_str = format!("1{}1", "0".repeat(39));
    let lo_f64: f64 = lo_str.parse().unwrap();
    let hi_f64: f64 = hi_str.parse().unwrap();
    assert_eq!(lo_f64, hi_f64, "binary64 collapses 10^40 and 10^40 + 1");

    let lo = Value::int(parse_integer(&lo_str).unwrap());
    let hi = Value::int(parse_integer(&hi_str).unwrap());
    let rec = record_value(
        Value::int(1),
        "xy",
        "none",
        "x",
        "y",
        "x",
        "",
        "x",
        "",
        "",
        vec![hi.clone()],
        vec!["text.dim", "accent.strong"],
        vec![],
        vec![
            Value::record(vec![("x", lo.clone()), ("y", Value::int(0))]),
            Value::record(vec![("x", hi.clone()), ("y", Value::int(1))]),
        ],
        vec![],
    );
    let resolved = resolve_ok(&rec);
    let vp = Viewport::new(1000, 1000, 100).unwrap();
    let fitted = fit(&resolved, vp).unwrap();

    assert_eq!(fitted.marks()[0].encoding.ink, EncodedInk::Bucket { index: 0, token: "text.dim".into() });
    assert_eq!(fitted.marks()[1].encoding.ink, EncodedInk::Bucket { index: 1, token: "accent.strong".into() });
    let p0 = fitted.marks()[0].position.unwrap();
    let p1 = fitted.marks()[1].position.unwrap();
    assert!((p0[0] - 0.1).abs() < 1e-6, "p0={p0:?}");
    assert!((p1[0] - 0.9).abs() < 1e-6, "p1={p1:?}");
    assert!(p1[1] > p0[1], "y increases upwards");

    let (ctx, base) = display_env();
    let origin = SourceOrigin::missing(sha256_hex(b"large-int-test"), "synthetic test").unwrap();
    let pub_view =
        build_publication(ViewId(1), &base, &ctx, &resolved, fitted, &origin, &PublicationInputs::default()).unwrap();
    assert_eq!(pub_view.inspections()[0].exact_fields[0].1.inspection_text().as_deref(), Some(lo_str.as_str()));
    assert_eq!(pub_view.inspections()[1].exact_fields[0].1.inspection_text().as_deref(), Some(hi_str.as_str()));
}

/// Second test required by V1-05: cap 600 is refused at CapSheet lookup and validation.
#[test]
fn cap_600_is_refused() {
    assert!(CapSheet::shipped().of(599).is_some());
    assert_eq!(CapSheet::shipped().of(600), None);

    let bad = record_value(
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
        vec![Value::record(vec![("cap", Value::int(600))])],
        vec![],
    );
    let err = validate(decode(&bad).unwrap(), &SubjectBounds::default(), &chart_token_table()).unwrap_err();
    assert_eq!(err.kind, RefusalKind::InvalidLink);

    // Even in xy layout with kind="cap", cap 600 is refused.
    let bad_xy = record_value(
        Value::int(1),
        "xy",
        "cap",
        "x",
        "y",
        "",
        "",
        "",
        "cap",
        "",
        vec![],
        vec![],
        vec![],
        vec![Value::record(vec![("cap", Value::int(600)), ("x", Value::int(0)), ("y", Value::int(0))])],
        vec![],
    );
    let err = validate(decode(&bad_xy).unwrap(), &SubjectBounds::default(), &chart_token_table()).unwrap_err();
    assert_eq!(err.kind, RefusalKind::InvalidLink);
}

/// V1A-03: `build_publication` refuses geometry fitted from a different record, even with identical row count.
#[test]
fn publication_refuses_swapped_same_length_layout() {
    let rec_a = record_value(
        Value::int(1),
        "xy",
        "piece",
        "x",
        "y",
        "",
        "",
        "",
        "piece",
        "",
        vec![],
        vec![],
        vec![],
        vec![
            Value::record(vec![("piece", Value::int(1)), ("x", Value::int(0)), ("y", Value::int(0))]),
            Value::record(vec![("piece", Value::int(2)), ("x", Value::int(10)), ("y", Value::int(10))]),
        ],
        vec![],
    );
    let rec_b = record_value(
        Value::int(1),
        "xy",
        "piece",
        "x",
        "y",
        "",
        "",
        "",
        "piece",
        "",
        vec![],
        vec![],
        vec![],
        vec![
            Value::record(vec![("piece", Value::int(1)), ("x", Value::int(100)), ("y", Value::int(0))]),
            Value::record(vec![("piece", Value::int(2)), ("x", Value::int(200)), ("y", Value::int(50))]),
        ],
        vec![],
    );
    let res_a = resolve_ok(&rec_a);
    let res_b = resolve_ok(&rec_b);
    let vp = Viewport::new(800, 600, 20).unwrap();
    let fitted_b = fit(&res_b, vp).unwrap();
    let (ctx, base) = display_env();
    let origin = SourceOrigin::missing(sha256_hex(b"swap"), "synthetic").unwrap();
    let err = build_publication(ViewId(1), &base, &ctx, &res_a, fitted_b, &origin, &PublicationInputs::default())
        .unwrap_err();
    assert_eq!(err.kind, RefusalKind::LayoutRecordMismatch);
}

/// V1A-01: `PickStamp::from_binding` captures LIVE binding dependencies, and both `hit_test` and `resolve_selection`
/// verify target `ViewId` and declared dependencies against the installed publication.
#[test]
fn pick_stamp_captures_live_dependencies_and_checks_target_view() {
    let rec = record_value(
        Value::int(1),
        "xy",
        "piece",
        "x",
        "y",
        "",
        "",
        "",
        "piece",
        "",
        vec![],
        vec![],
        vec![],
        vec![Value::record(vec![("piece", Value::int(7)), ("x", Value::int(0)), ("y", Value::int(0))])],
        vec![],
    );
    let resolved = resolve_ok(&rec);
    let vp = Viewport::new(400, 400, 20).unwrap();
    let fitted = fit(&resolved, vp).unwrap();
    let (ctx, base) = display_env();
    let origin = SourceOrigin::missing(sha256_hex(b"live-dep"), "synthetic").unwrap();
    let pub_view =
        build_publication(ViewId(1), &base, &ctx, &resolved, fitted, &origin, &PublicationInputs::default()).unwrap();

    // 1. Two separately constructed PickBindings with one changed live dependency:
    //    PickStamp::from_binding MUST preserve the live binding's changed dependency (not overwrite it from view)!
    let drawn_binding = binding_for(&pub_view, (400, 400));
    let mut live_binding = drawn_binding.clone();
    live_binding.dependencies.insert("state".into(), "999".into());

    let drawn = PickStamp::from_binding(&pub_view, &drawn_binding);
    let current = PickStamp::from_binding(&pub_view, &live_binding);
    assert_eq!(current.dependencies.get("state").map(String::as_str), Some("999"));

    let center = PixelPoint::from_px(200, 200);
    let r0 = ExactNumber::from_i64(0);
    let HitResult::Hits(hits) = hit_test(&pub_view, &drawn, &drawn, &center, &r0) else {
        panic!("expected hit with fresh stamp");
    };
    let ht = hit_test(&pub_view, &drawn, &current, &center, &r0);
    assert!(matches!(&ht, HitResult::Stale { field, .. } if field == "dependency:state"), "got {ht:?}");
    let rs = resolve_selection(&pub_view, &hits[0], &current, None);
    assert!(matches!(&rs, SelectionOutcome::Stale { field, .. } if field == "dependency:state"), "got {rs:?}");

    // 2. Two MATCHING stamps for wrong ViewId(2) against a publication installed for ViewId(1): refused as Stale!
    let mut wrong_view_binding = binding_for(&pub_view, (400, 400));
    wrong_view_binding.view = ViewId(2);
    let wrong_stamp = PickStamp::from_binding(&pub_view, &wrong_view_binding);
    let ht_wrong = hit_test(&pub_view, &wrong_stamp, &wrong_stamp, &center, &r0);
    assert!(matches!(&ht_wrong, HitResult::Stale { field, .. } if field == "view"), "got {ht_wrong:?}");

    // Also test resolve_selection with a candidate carrying a matching wrong-view stamp.
    let mut forged_hit = hits[0].clone();
    forged_hit.stamp = Arc::new(wrong_stamp.clone());
    let rs_wrong = resolve_selection(&pub_view, &forged_hit, &wrong_stamp, None);
    assert!(matches!(&rs_wrong, SelectionOutcome::Stale { field, .. } if field == "view"), "got {rs_wrong:?}");

    // 3. Matching pair of stamps whose dependencies differ from the installed publication: refused as Stale!
    let ht_dep = hit_test(&pub_view, &current, &current, &center, &r0);
    assert!(matches!(&ht_dep, HitResult::Stale { field, .. } if field == "dependency:state"), "got {ht_dep:?}");
}

/// V1A-05: metadata size bounds, preflight publication budget before large cloning, and single shared `Arc<PickStamp>`
/// across all overlapping hits.
#[test]
fn metadata_bounds_preflight_budget_and_shared_hit_stamp() {
    // 1. Overlong SourceOrigin::missing reason is refused immediately.
    let huge_reason = "x".repeat(MAX_SOURCE_MISSING_REASON_BYTES + 1);
    let err = SourceOrigin::missing(sha256_hex(b"reason"), huge_reason).unwrap_err();
    assert_eq!(err.kind, RefusalKind::LimitExceeded);
    assert_eq!(SourceOrigin::missing("not-a-sha256", "ok").unwrap_err().kind, RefusalKind::InvalidSource);

    // 2. Small artificial LimitProfile refuses before cloning metadata across many rows.
    let rows: Vec<Value> = (0..200i64)
        .map(|i| Value::record(vec![("piece", Value::int(i)), ("x", Value::int(i)), ("y", Value::int(i))]))
        .collect();
    let rec = record_value(
        Value::int(1),
        "xy",
        "piece",
        "x",
        "y",
        "",
        "",
        "",
        "piece",
        "",
        vec![],
        vec![],
        vec![],
        rows,
        vec![],
    );
    let resolved = resolve_ok(&rec);
    let fitted = fit(&resolved, Viewport::new(800, 600, 20).unwrap()).unwrap();
    let (mut ctx, base) = display_env();
    ctx.limits.canonical_output_bytes = 2048;
    let origin = SourceOrigin::missing(sha256_hex(b"tight"), "a".repeat(200)).unwrap();
    let err = build_publication(ViewId(1), &base, &ctx, &resolved, fitted, &origin, &PublicationInputs::default())
        .unwrap_err();
    assert_eq!(err.kind, RefusalKind::LimitExceeded);

    // 3. 100 overlapping marks share ONE immutable `Arc<PickStamp>` allocation.
    let overlap_rows: Vec<Value> = (0..100i64)
        .map(|i| Value::record(vec![("piece", Value::int(i)), ("x", Value::int(5)), ("y", Value::int(5))]))
        .collect();
    let overlap_rec = record_value(
        Value::int(1),
        "xy",
        "piece",
        "x",
        "y",
        "",
        "",
        "",
        "piece",
        "",
        vec![],
        vec![],
        vec![],
        overlap_rows,
        vec![],
    );
    let overlap_res = resolve_ok(&overlap_rec);
    let (ctx_full, base_full) = display_env();
    let overlap_pub = build_publication(
        ViewId(1),
        &base_full,
        &ctx_full,
        &overlap_res,
        fit(&overlap_res, Viewport::new(400, 400, 20).unwrap()).unwrap(),
        &SourceOrigin::missing(sha256_hex(b"overlap"), "synthetic").unwrap(),
        &PublicationInputs::default(),
    )
    .unwrap();
    let stamp = stamp_for(&overlap_pub, (400, 400));
    let HitResult::Hits(hits) =
        hit_test(&overlap_pub, &stamp, &stamp, &PixelPoint::from_px(200, 200), &ExactNumber::from_i64(0))
    else {
        panic!("expected 100 overlapping hits");
    };
    assert_eq!(hits.len(), 100);
    for h in &hits[1..] {
        assert!(Arc::ptr_eq(&hits[0].stamp, &h.stamp), "all hit candidates must share one PickStamp allocation");
    }
}

/// V1A-06: malformed `ExactRect`, `Viewport`, and non-numeric inputs return typed refusals and never panic.
#[test]
fn malformed_clip_rect_and_viewport_return_typed_refusals() {
    let err_x = ExactRect::new(
        ExactNumber::from_i64(2),
        ExactNumber::from_i64(1),
        ExactNumber::from_i64(0),
        ExactNumber::from_i64(1),
    )
    .unwrap_err();
    assert_eq!(err_x.kind, RefusalKind::InvalidClipRect);

    let err_y = ExactRect::new(
        ExactNumber::from_i64(0),
        ExactNumber::from_i64(1),
        ExactNumber::from_i64(5),
        ExactNumber::from_i64(1),
    )
    .unwrap_err();
    assert_eq!(err_y.kind, RefusalKind::InvalidClipRect);

    assert_eq!(Viewport::new(0, 100, 0).unwrap_err().kind, RefusalKind::InvalidViewport);
    assert_eq!(Viewport::new(100, 100, 50).unwrap_err().kind, RefusalKind::InvalidViewport);
    assert_eq!(ExactNumber::from_value(&Value::text("bad"), "x", None).unwrap_err().kind, RefusalKind::InvalidType);
}

/// V1A-10: extra dependencies may only use the `input:` namespace and can never overwrite authoritative keys.
#[test]
fn extra_dependencies_reject_reserved_keys_and_non_input_namespace() {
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
        vec![Value::record(vec![("a", Value::int(1))])],
        vec![],
    );
    let resolved = resolve_ok(&rec);
    let vp = Viewport::new(400, 300, 10).unwrap();
    let (ctx, base) = display_env();
    let origin = SourceOrigin::missing(sha256_hex(b"deps"), "synthetic").unwrap();

    for bad_key in ["state", "program", "record", "tokens", "workspace", "protection", "custom", "input:"] {
        let mut inputs = PublicationInputs::default();
        inputs.extra_dependencies.insert(bad_key.to_owned(), "forged".to_owned());
        let err = build_publication(ViewId(1), &base, &ctx, &resolved, fit(&resolved, vp).unwrap(), &origin, &inputs)
            .unwrap_err();
        assert_eq!(err.kind, RefusalKind::InvalidDependency, "key `{bad_key}` must be refused");
    }

    // Legitimate `input:` dependencies still succeed.
    let mut ok_inputs = PublicationInputs::default();
    ok_inputs.extra_dependencies.insert("input:a".into(), sha256_hex(b"a"));
    ok_inputs.extra_dependencies.insert("input:b".into(), sha256_hex(b"b"));
    ok_inputs.extra_dependencies.insert("input:direction".into(), "b-a".into());
    let ok_pub =
        build_publication(ViewId(1), &base, &ctx, &resolved, fit(&resolved, vp).unwrap(), &origin, &ok_inputs).unwrap();
    assert_eq!(ok_pub.validated().dependencies.get("input:direction").map(String::as_str), Some("b-a"));
}

/// Proves cell-for-cell equality on ALL 600 cells between `CapSheet::shipped()` and `cap-layout.json` (with the
/// JSON parser kept here in tests rather than duplicated in production `layout.rs`).
#[test]
fn cap_sheet_matches_cap_layout_json_on_all_600_cells() {
    let bytes = std::fs::read(repo().join("tools/looklab/data/samples/jumble/cap-layout.json")).unwrap();
    let doc = json::parse(&bytes).unwrap();
    let json_rows = doc.get("rows").and_then(JsonValue::as_array).unwrap();
    let json_pos = doc.get("position").and_then(JsonValue::as_array).unwrap();
    assert_eq!(json_rows.len(), CAP_ROWS);
    assert_eq!(json_pos.len(), CAP_COUNT);

    let mut table = [[0u16; CAP_COLS]; CAP_ROWS];
    for r in 0..CAP_ROWS {
        let row = json_rows[r].as_array().unwrap();
        assert_eq!(row.len(), CAP_COLS);
        for c in 0..CAP_COLS {
            table[r][c] = row[c].as_i64().unwrap() as u16;
        }
    }
    let parsed = CapSheet::from_rows(&table).expect("cap-layout.json is a valid bijection");
    let shipped = CapSheet::shipped();
    assert_eq!(*shipped, parsed);

    for r in 0..CAP_ROWS {
        for c in 0..CAP_COLS {
            let cap = u32::from(table[r][c]);
            assert_eq!(shipped.at(r, c as isize), Some(cap), "at({r}, {c})");
            assert_eq!(shipped.of(cap), Some((r, c)), "of({cap})");
            assert_eq!(shipped.at(r, c as isize + 30), Some(cap));
            assert_eq!(shipped.at(r, c as isize - 30), Some(cap));
            assert_eq!(shipped.at(r, c as isize - 60), Some(cap));
        }
    }
    for cap in 0..CAP_COUNT {
        let pos = json_pos[cap].as_array().unwrap();
        let (r, c) = (pos[0].as_i64().unwrap() as usize, pos[1].as_i64().unwrap() as usize);
        assert_eq!(shipped.of(cap as u32), Some((r, c)), "position[{cap}]");
    }
    assert_eq!(shipped.at(CAP_ROWS, 0), None);

    // 120 selected caps retain fixed grid bounds (identical positions to the 600-cap sheet, leaving holes).
    let make_caps = |ids: Vec<i64>| {
        let rows = ids.into_iter().map(|id| Value::record(vec![("cap", Value::int(id))])).collect();
        record_value(Value::int(1), "caps", "cap", "", "", "", "", "", "cap", "", vec![], vec![], vec![], rows, vec![])
    };
    let vp = Viewport::new(900, 600, 30).unwrap();
    let full = fit(&resolve_ok(&make_caps((0..600).collect())), vp).unwrap();
    let sub_ids: Vec<i64> = (0..120).map(|i| i * 5).collect();
    let subset = fit(&resolve_ok(&make_caps(sub_ids.clone())), vp).unwrap();
    assert_eq!(*subset.bounds(), FitBounds::Caps { rows: 20, cols: 30, present_caps: 120 });
    for (idx, cap) in sub_ids.into_iter().enumerate() {
        assert_eq!(subset.marks()[idx].position, full.marks()[cap as usize].position);
    }
}

#[test]
fn equal_thresholds_with_rationals_and_q5_bucket_and_radius_encoding() {
    let rec = record_value(
        Value::int(1),
        "xy",
        "none",
        "x",
        "y",
        "v",
        "s",
        "",
        "",
        "",
        vec![rat("1", "2"), q5(1, 1, 2)],
        vec!["text.dim", "border.strong", "accent.strong"],
        vec![rat("1", "2"), Value::int(1), q5(1, 1, 2)],
        vec![
            Value::record(vec![
                ("s", Value::list(vec![rat("49", "100")])),
                ("v", Value::list(vec![rat("49", "100")])),
                ("x", Value::int(0)),
                ("y", Value::int(0)),
            ]),
            Value::record(vec![
                ("s", Value::list(vec![q5(1, 0, 2)])),
                ("v", Value::list(vec![q5(1, 0, 2)])),
                ("x", Value::int(1)),
                ("y", Value::int(1)),
            ]),
            Value::record(vec![
                ("s", Value::list(vec![q5(3, 3, 6)])),
                ("v", Value::list(vec![q5(3, 3, 6)])),
                ("x", Value::int(2)),
                ("y", Value::int(2)),
            ]),
            Value::record(vec![
                ("s", Value::list(vec![])),
                ("v", Value::list(vec![])),
                ("x", Value::int(3)),
                ("y", Value::int(3)),
            ]),
        ],
        vec![],
    );
    let resolved = resolve_ok(&rec);
    let enc = encode_scale(&resolved).unwrap();
    assert_eq!(enc[0].ink, EncodedInk::Bucket { index: 0, token: "text.dim".into() });
    assert_eq!(enc[0].radius, EncodedRadius::Units(1));
    assert_eq!(enc[1].ink, EncodedInk::Bucket { index: 1, token: "border.strong".into() });
    assert_eq!(enc[1].radius, EncodedRadius::Units(2));
    assert_eq!(enc[2].ink, EncodedInk::Bucket { index: 2, token: "accent.strong".into() });
    assert_eq!(enc[2].radius, EncodedRadius::Units(4));
    assert_eq!(enc[3].ink, EncodedInk::Missing);
    assert_eq!(enc[3].radius, EncodedRadius::Missing);
}

#[test]
fn negative_constant_axes_empty_singleton_and_non_finite_conversion() {
    let vp = Viewport::new(1000, 500, 50).unwrap();

    let empty_rec =
        record_value(Value::int(1), "xy", "none", "x", "y", "", "", "", "", "", vec![], vec![], vec![], vec![], vec![]);
    let fitted = fit(&resolve_ok(&empty_rec), vp).unwrap();
    assert!(fitted.is_empty());
    assert_eq!(*fitted.bounds(), FitBounds::Empty);
    assert!(fitted.marks().is_empty());

    let single = record_value(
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
        vec![Value::record(vec![("x", Value::int(-42)), ("y", Value::int(-7))])],
        vec![],
    );
    let fitted = fit(&resolve_ok(&single), vp).unwrap();
    assert!(!fitted.is_empty());
    assert_eq!(fitted.marks()[0].position, Some([0.5, 0.5]));
    assert!(matches!(fitted.bounds(), FitBounds::Xy { singleton: true, constant_x: true, constant_y: true, .. }));

    let neg = record_value(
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
        vec![
            Value::record(vec![("x", Value::int(-100)), ("y", Value::int(-50))]),
            Value::record(vec![("x", Value::int(-10)), ("y", Value::int(-5))]),
        ],
        vec![],
    );
    let fitted = fit(&resolve_ok(&neg), vp).unwrap();
    let p0 = fitted.marks()[0].position.unwrap();
    let p1 = fitted.marks()[1].position.unwrap();
    let px_dx = (p1[0] - p0[0]) * 1000.0;
    let px_dy = (p1[1] - p0[1]) * 500.0;
    assert!((px_dx / 90.0 - px_dy / 45.0).abs() < 1e-4);
    assert!(p1[1] > p0[1]);

    let const_x = record_value(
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
        vec![
            Value::record(vec![("x", Value::int(7)), ("y", Value::int(-10))]),
            Value::record(vec![("x", Value::int(7)), ("y", Value::int(10))]),
        ],
        vec![],
    );
    let fitted = fit(&resolve_ok(&const_x), vp).unwrap();
    assert_eq!(fitted.marks()[0].position, Some([0.5, 0.1]));
    assert_eq!(fitted.marks()[1].position, Some([0.5, 0.9]));

    let const_y = record_value(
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
        vec![
            Value::record(vec![("x", Value::int(-5)), ("y", Value::int(3))]),
            Value::record(vec![("x", Value::int(5)), ("y", Value::int(3))]),
        ],
        vec![],
    );
    let fitted = fit(&resolve_ok(&const_y), vp).unwrap();
    assert_eq!(fitted.marks()[0].position, Some([0.05, 0.5]));
    assert_eq!(fitted.marks()[1].position, Some([0.95, 0.5]));

    let huge = Value::int(parse_integer(&format!("1{}", "0".repeat(45))).unwrap());
    assert_eq!(exact_to_f32(&huge, "x").unwrap_err().kind, RefusalKind::NonFiniteCoordinate);
}

/// V1A-08: exact clipping works on segments, AND `build_publication` refuses any fitted view with clipped edges with
/// typed `RefusalKind::UnsupportedClippedGeometry` rather than silently publishing unclipped endpoints.
#[test]
fn edges_clipped_at_the_border_and_refused_at_publication() {
    let rect = ExactRect::new(exact_rat("1", "4"), exact_rat("3", "4"), exact_rat("1", "4"), exact_rat("3", "4"))
        .expect("valid clip rect");

    let (s, e, clipped) = clip_segment_exact(
        (&ExactNumber::from_i64(0), &ExactNumber::from_i64(0)),
        (&ExactNumber::from_i64(1), &ExactNumber::from_i64(1)),
        &rect,
    )
    .unwrap();
    assert!(clipped);
    assert_eq!(ExactNumber::from_value(&s[0], "x", None).unwrap(), exact_rat("1", "4"));
    assert_eq!(ExactNumber::from_value(&s[1], "y", None).unwrap(), exact_rat("1", "4"));
    assert_eq!(ExactNumber::from_value(&e[0], "x", None).unwrap(), exact_rat("3", "4"));
    assert_eq!(ExactNumber::from_value(&e[1], "y", None).unwrap(), exact_rat("3", "4"));

    assert!(clip_segment_exact(
        (&ExactNumber::from_i64(0), &ExactNumber::from_i64(0)),
        (&exact_rat("1", "8"), &exact_rat("1", "8")),
        &rect,
    )
    .is_none());

    let (_, _, clipped) = clip_segment_exact(
        (&exact_rat("1", "3"), &exact_rat("1", "3")),
        (&exact_rat("2", "3"), &exact_rat("2", "3")),
        &rect,
    )
    .unwrap();
    assert!(!clipped);

    // End-to-end through fit_clipped AND build_publication: linked piece edge crosses clip rect -> typed refusal!
    let rec = record_value(
        Value::int(1),
        "xy",
        "piece",
        "x",
        "y",
        "",
        "",
        "",
        "piece",
        "",
        vec![],
        vec![],
        vec![],
        vec![
            Value::record(vec![("piece", Value::int(1)), ("x", Value::int(0)), ("y", Value::int(0))]),
            Value::record(vec![("piece", Value::int(2)), ("x", Value::int(10)), ("y", Value::int(10))]),
            Value::record(vec![("piece", Value::int(3)), ("x", Value::int(0)), ("y", Value::int(1))]),
        ],
        vec![Value::list(vec![Value::int(0), Value::int(1)]), Value::list(vec![Value::int(0), Value::int(2)])],
    );
    let resolved = resolve_ok(&rec);
    let fitted = fit_clipped(&resolved, Viewport::new(1000, 1000, 100).unwrap(), &rect).unwrap();
    assert_eq!(fitted.edges().len(), 1);
    assert!(fitted.edges()[0].clipped);
    assert!(fitted.has_clipped_edges());
    assert!((fitted.edges()[0].start[0] - 0.25).abs() < 1e-6);
    assert!((fitted.edges()[0].end[0] - 0.75).abs() < 1e-6);

    let (ctx, base) = display_env();
    let origin = SourceOrigin::missing(sha256_hex(b"clipped-edge"), "synthetic").unwrap();
    let err = build_publication(ViewId(1), &base, &ctx, &resolved, fitted, &origin, &PublicationInputs::default())
        .unwrap_err();
    assert_eq!(err.kind, RefusalKind::UnsupportedClippedGeometry);
}

/// V1A-09: exact pixel-space hit testing leaves ZERO holes across all internal cap and table boundaries, enforces
/// horizontal bounds on tables and panel bounds on all layouts, keeps circular pixel hit regions on rectangular
/// viewports, and breaks exact equal-distance ties by ascending row index.
#[test]
fn exact_hit_testing_boundaries_rectangular_viewport_and_ties() {
    let (ctx, base) = display_env();
    let origin = SourceOrigin::missing(sha256_hex(b"exact-hit"), "synthetic").unwrap();
    let r0 = ExactNumber::from_i64(0);

    // 1. ALL 29 internal vertical + 19 internal horizontal boundaries of the 600-cap sheet on a non-dividing
    //    viewport (width = 700, height = 500, padding = 17): scale = 666/30 = 111/5 px!
    let cap_rows: Vec<Value> = (0..600i64).map(|i| Value::record(vec![("cap", Value::int(i))])).collect();
    let cap_rec = record_value(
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
        cap_rows,
        vec![],
    );
    let cap_vp = Viewport::new(700, 500, 17).unwrap();
    let cap_res = resolve_ok(&cap_rec);
    let cap_pub = build_publication(
        ViewId(1),
        &base,
        &ctx,
        &cap_res,
        fit(&cap_res, cap_vp).unwrap(),
        &origin,
        &PublicationInputs::default(),
    )
    .unwrap();
    let cap_stamp = stamp_for(&cap_pub, (700, 500));
    // scale = 666 / 30 = 111 / 5; x_origin = 17; used_h = 20 * 111 / 5 = 444; y_origin = (500 - 444) / 2 = 28.
    let mid_y = ExactNumber::from_i64(250);
    for col in 1..CAP_COLS {
        // Exact boundary x = 17 + col * 111 / 5 = (85 + 111 * col) / 5.
        let bx = exact_rat(&(85 + 111 * col).to_string(), "5");
        let HitResult::Hits(hits) =
            hit_test(&cap_pub, &cap_stamp, &cap_stamp, &PixelPoint::new(bx, mid_y.clone()), &r0)
        else {
            panic!("cap vertical internal boundary col={col} left a hole!");
        };
        assert_eq!(hits.len(), 1, "shared cap vertical boundary col={col} must hit exactly one cell");
    }
    let mid_x = ExactNumber::from_i64(350);
    for row_idx in 1..CAP_ROWS {
        // Exact boundary y = 28 + row_idx * 111 / 5 = (140 + 111 * row_idx) / 5.
        let by = exact_rat(&(140 + 111 * row_idx).to_string(), "5");
        let HitResult::Hits(hits) =
            hit_test(&cap_pub, &cap_stamp, &cap_stamp, &PixelPoint::new(mid_x.clone(), by), &r0)
        else {
            panic!("cap horizontal internal boundary row={row_idx} left a hole!");
        };
        assert_eq!(hits.len(), 1, "shared cap horizontal boundary row={row_idx} must hit exactly one cell");
    }

    // 2. Table with 7 rows on height = 300, padding = 20 (ih = 260, non-dividing 260/7 px per row!):
    //    check every internal boundary AND horizontal padding rejection.
    let tbl_rows: Vec<Value> = (0..7i64).map(|i| Value::record(vec![("v", Value::int(i))])).collect();
    let tbl_rec = record_value(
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
        tbl_rows,
        vec![],
    );
    let tbl_vp = Viewport::new(400, 300, 20).unwrap();
    let tbl_res = resolve_ok(&tbl_rec);
    let tbl_pub = build_publication(
        ViewId(1),
        &base,
        &ctx,
        &tbl_res,
        fit(&tbl_res, tbl_vp).unwrap(),
        &origin,
        &PublicationInputs::default(),
    )
    .unwrap();
    let tbl_stamp = stamp_for(&tbl_pub, (400, 300));
    // Horizontal outside padding -> Miss!
    assert_eq!(hit_test(&tbl_pub, &tbl_stamp, &tbl_stamp, &PixelPoint::from_px(19, 150), &r0), HitResult::Miss);
    assert_eq!(hit_test(&tbl_pub, &tbl_stamp, &tbl_stamp, &PixelPoint::from_px(381, 150), &r0), HitResult::Miss);
    // Every internal boundary y = 280 - k * 260 / 7 = (1960 - 260 * k) / 7 for k = 0..=7 hits exactly 1 row!
    for k in 0..=7i64 {
        let by = exact_rat(&(1960 - 260 * k).to_string(), "7");
        let HitResult::Hits(hits) =
            hit_test(&tbl_pub, &tbl_stamp, &tbl_stamp, &PixelPoint::new(ExactNumber::from_i64(200), by), &r0)
        else {
            panic!("table boundary k={k} left a hole!");
        };
        assert_eq!(hits.len(), 1, "table boundary k={k} must hit exactly one row");
    }

    // 3. Rectangular XY viewport (1000 x 200, padding 10): circular pixel hit radius + outside-panel rejection +
    //    exact equal-distance tie broken by ascending row index!
    let xy_rec = record_value(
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
        vec![
            Value::record(vec![("x", Value::int(0)), ("y", Value::int(0))]),
            Value::record(vec![("x", Value::int(6)), ("y", Value::int(0))]),
        ],
        vec![],
    );
    let xy_vp = Viewport::new(1000, 200, 10).unwrap();
    let xy_res = resolve_ok(&xy_rec);
    // Singleton check on rectangular viewport for exact circle:
    let single_rec = record_value(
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
        vec![Value::record(vec![("x", Value::int(0)), ("y", Value::int(0))])],
        vec![],
    );
    let single_res = resolve_ok(&single_rec);
    let single_pub = build_publication(
        ViewId(1),
        &base,
        &ctx,
        &single_res,
        fit(&single_res, xy_vp).unwrap(),
        &origin,
        &PublicationInputs::default(),
    )
    .unwrap();
    let single_stamp = stamp_for(&single_pub, (1000, 200));
    // Mark sits at exact centre (500, 100) with default mark radius = 2 px. With radius_px = 3, total radius = 5 px!
    let r3 = ExactNumber::from_i64(3);
    assert!(matches!(
        hit_test(&single_pub, &single_stamp, &single_stamp, &PixelPoint::from_px(505, 100), &r3),
        HitResult::Hits(_)
    ));
    assert!(matches!(
        hit_test(&single_pub, &single_stamp, &single_stamp, &PixelPoint::from_px(500, 105), &r3),
        HitResult::Hits(_)
    ));
    assert!(matches!(
        hit_test(&single_pub, &single_stamp, &single_stamp, &PixelPoint::from_px(503, 104), &r3),
        HitResult::Hits(_)
    ));
    assert_eq!(
        hit_test(&single_pub, &single_stamp, &single_stamp, &PixelPoint::from_px(506, 100), &r3),
        HitResult::Miss
    );
    assert_eq!(
        hit_test(&single_pub, &single_stamp, &single_stamp, &PixelPoint::from_px(500, 106), &r3),
        HitResult::Miss
    );
    // Outside panel rejected even with huge radius!
    let r500 = ExactNumber::from_i64(500);
    assert_eq!(
        hit_test(&single_pub, &single_stamp, &single_stamp, &PixelPoint::from_px(-1, 100), &r500),
        HitResult::Miss
    );
    assert_eq!(
        hit_test(&single_pub, &single_stamp, &single_stamp, &PixelPoint::from_px(1001, 100), &r500),
        HitResult::Miss
    );
    assert_eq!(
        hit_test(&single_pub, &single_stamp, &single_stamp, &PixelPoint::from_px(500, -1), &r500),
        HitResult::Miss
    );
    assert_eq!(
        hit_test(&single_pub, &single_stamp, &single_stamp, &PixelPoint::from_px(500, 201), &r500),
        HitResult::Miss
    );

    // Exact equal-distance tie between row 0 at x=10 and row 1 at x=990, queried at midpoint x=500 (distance 490 px each):
    let xy_pub = build_publication(
        ViewId(1),
        &base,
        &ctx,
        &xy_res,
        fit(&xy_res, xy_vp).unwrap(),
        &origin,
        &PublicationInputs::default(),
    )
    .unwrap();
    let xy_stamp = stamp_for(&xy_pub, (1000, 200));
    let HitResult::Hits(tie_hits) = hit_test(&xy_pub, &xy_stamp, &xy_stamp, &PixelPoint::from_px(500, 100), &r500)
    else {
        panic!("expected both marks at equal distance");
    };
    assert_eq!(tie_hits.len(), 2);
    assert_eq!((tie_hits[0].row, tie_hits[1].row), (0, 1), "equal-distance ties must break by ascending row index");
}

/// V1A-12: real checker + runtime test with a two-branch `.6cs` script: static `from_source` returns the honest
/// declaration-level span instead of guessing arm 1, while `from_source_at_path` returns the exact branch byte range.
#[test]
fn source_attribution_ambiguous_branch_and_runtime_path() {
    let source = br#"edition "6cs-1";
module branch_view requires [];

export view draw(flag: Bool) -> Unit effects [view] {
    return match flag {
        true => publish_view(record { cuts = list<Nat>(), edges = list<List<Nat>>(), ink = list<Text>(), kind = "none", label = "", layout = "table", link = "", radii = list<Nat>(), rows = list<record { v: Nat }>(record { v = 1 }), size = "", status = "", v = 1, value = "", x = "", y = "" });
        _ => publish_view(record { cuts = list<Nat>(), edges = list<List<Nat>>(), ink = list<Text>(), kind = "none", label = "", layout = "table", link = "", radii = list<Nat>(), rows = list<record { v: Nat }>(record { v = 2 }), size = "", status = "", v = 1, value = "", x = "", y = "" });
    };
}
"#;

    struct CaptureHost {
        published: Vec<Value>,
    }
    impl Host for CaptureHost {
        fn tariff(&mut self, _: &Request) -> Result<RowTariff, &'static str> {
            Err(c600_run::meter::code::NOT_GRANTED)
        }
        fn perform(&mut self, _: &Request) -> Result<Value, &'static str> {
            Err(c600_run::meter::code::NOT_GRANTED)
        }
        fn sink(
            &mut self,
            sink: &Sink,
            value: &Value,
            _: &[u8],
            _: Option<&c600_run::step::Operation>,
        ) -> Result<(), &'static str> {
            if matches!(sink, Sink::View) {
                self.published.push(value.clone());
                Ok(())
            } else {
                Err(c600_run::meter::code::NOT_GRANTED)
            }
        }
    }

    // 1. Run branch 2 (`flag = false`) through the real c600-check + c600-run pipeline.
    let job = Job {
        sources: vec![source.to_vec()],
        module: "branch_view".into(),
        entry: "draw".into(),
        args: vec![Value::Bool(false)],
        options: JobOptions { record: false, ..JobOptions::new(VIEW_LIMITS) },
    };
    let mut host = CaptureHost { published: Vec::new() };
    let ran = match run_in_process(&job, &mut host, None) {
        Ended::Ran(r) => r,
        other => panic!("branch_view failed real checker/runtime: {other:?}"),
    };
    assert_eq!(ran.summary.outcome, Outcome::Completed);
    assert_eq!(host.published.len(), 1);
    let resolved = resolve_ok(&host.published[0]);
    assert_eq!(resolved.rows()[0].fields()[0].1.inspection_text().as_deref(), Some("2"));

    // 2. Locate both lowered publish_view paths in the real source map.
    let parsed = parse(source);
    let lowered = lower(std::slice::from_ref(&parsed)).expect("lower branch_view");
    let smap = lowered.source("branch_view").expect("source map");
    let decl_span = smap.declarations["draw"];
    let mut pub_paths: Vec<(String, usize, usize)> = smap.paths["draw"]
        .iter()
        .filter_map(|(path, span)| {
            let text = std::str::from_utf8(&source[span.start..span.end]).ok()?;
            text.starts_with("publish_view(").then_some((path.clone(), span.start, span.end))
        })
        .collect();
    pub_paths.sort_by_key(|(_, start, _)| *start);
    assert_eq!(pub_paths.len(), 2, "must have exactly two lowered publish_view sites: {pub_paths:?}");

    // 3. `from_source` (no run site) returns honest declaration fallback and marks DeclarationFallback (Rule 9).
    let static_origin = SourceOrigin::from_source(source, "branch_view", "draw").expect("static fallback");
    assert_eq!(static_origin.attribution(), SourceAttribution::DeclarationFallback);
    assert_eq!(
        *static_origin.link(),
        SourceLink::Range { digest: sha256_hex(source), start: decl_span.start as u64, end: decl_span.end as u64 },
        "ambiguous multi-branch site must use declaration-level span, not arm 1"
    );

    // 4. `from_source_at_path` with branch 2's path selects branch 2's EXACT byte range!
    let (ref arm2_path, arm2_start, arm2_end) = pub_paths[1];
    let exact_origin =
        SourceOrigin::from_source_at_path(source, "branch_view", "draw", arm2_path).expect("runtime path attribution");
    assert_eq!(exact_origin.attribution(), SourceAttribution::ExecutedSite);
    assert_eq!(
        *exact_origin.link(),
        SourceLink::Range { digest: sha256_hex(source), start: arm2_start as u64, end: arm2_end as u64 }
    );
    let slice = std::str::from_utf8(&source[arm2_start..arm2_end]).unwrap();
    assert!(slice.contains("v = 2"), "selected byte range must point to branch 2: {slice}");

    // 5. V1C-10 (Rule 9): entry has ONE direct publish_view in an untaken branch, while a helper actually publishes!
    //    `Host::sink` hands over the executed `Operation` site pointing to `helper`'s publish_view.
    let callee_source = br#"edition "6cs-1";
module callee_view requires [];

fn emit_helper() -> Unit effects [view] {
    return publish_view(record { cuts = list<Nat>(), edges = list<List<Nat>>(), ink = list<Text>(), kind = "none", label = "", layout = "table", link = "", radii = list<Nat>(), rows = list<record { v: Nat }>(record { v = 99 }), size = "", status = "", v = 1, value = "", x = "", y = "" });
}

export view draw(direct: Bool) -> Unit effects [view] {
    return match direct {
        true => publish_view(record { cuts = list<Nat>(), edges = list<List<Nat>>(), ink = list<Text>(), kind = "none", label = "", layout = "table", link = "", radii = list<Nat>(), rows = list<record { v: Nat }>(record { v = 1 }), size = "", status = "", v = 1, value = "", x = "", y = "" });
        _ => emit_helper();
    };
}
"#;
    struct SiteCaptureHost {
        sites: Vec<Option<c600_run::step::Operation>>,
    }
    impl Host for SiteCaptureHost {
        fn tariff(&mut self, _: &Request) -> Result<RowTariff, &'static str> {
            Err(c600_run::meter::code::NOT_GRANTED)
        }
        fn perform(&mut self, _: &Request) -> Result<Value, &'static str> {
            Err(c600_run::meter::code::NOT_GRANTED)
        }
        fn sink(
            &mut self,
            sink: &Sink,
            _: &Value,
            _: &[u8],
            site: Option<&c600_run::step::Operation>,
        ) -> Result<(), &'static str> {
            if matches!(sink, Sink::View) {
                self.sites.push(site.cloned());
                Ok(())
            } else {
                Err(c600_run::meter::code::NOT_GRANTED)
            }
        }
    }
    let callee_job = Job {
        sources: vec![callee_source.to_vec()],
        module: "callee_view".into(),
        entry: "draw".into(),
        args: vec![Value::Bool(false)],
        options: JobOptions { record: false, ..JobOptions::new(VIEW_LIMITS) },
    };
    let mut site_host = SiteCaptureHost { sites: Vec::new() };
    let Ended::Ran(ran_callee) = run_in_process(&callee_job, &mut site_host, None) else {
        panic!("callee_view failed");
    };
    assert_eq!(ran_callee.summary.outcome, Outcome::Completed);
    let exec_site = site_host.sites[0].as_ref().expect("in-process run supplies executed site");
    assert_eq!((exec_site.module.as_str(), exec_site.function.as_str()), ("callee_view", "emit_helper"));
    let exec_origin = SourceOrigin::from_run_site(callee_source, "callee_view", "draw", Some(exec_site)).unwrap();
    assert_eq!(exec_origin.attribution(), SourceAttribution::ExecutedSite);
    let SourceLink::Range { start, end, .. } = *exec_origin.link() else { panic!("expected range") };
    let exec_slice = std::str::from_utf8(&callee_source[start as usize..end as usize]).unwrap();
    assert!(exec_slice.contains("v = 99"), "executed site must point to helper's publish_view, got: {exec_slice}");
    // Without a site, falls back honestly to `draw`'s declaration (never guesses the untaken direct branch!).
    let fallback_origin = SourceOrigin::from_run_site(callee_source, "callee_view", "draw", None).unwrap();
    assert_eq!(fallback_origin.attribution(), SourceAttribution::DeclarationFallback);
    let SourceLink::Range { start: fs, end: fe, .. } = *fallback_origin.link() else { panic!("expected range") };
    let fb_slice = std::str::from_utf8(&callee_source[fs as usize..fe as usize]).unwrap();
    assert!(fb_slice.contains("export view draw"), "fallback must point to draw declaration: {fb_slice}");
}

#[test]
fn two_occurrences_of_one_object_and_overlapping_marks_all_reachable() {
    let rec = record_value(
        Value::int(1),
        "xy",
        "piece",
        "x",
        "y",
        "v",
        "",
        "tag",
        "piece",
        "",
        vec![Value::int(5)],
        vec!["text.dim", "accent.strong"],
        vec![],
        vec![
            Value::record(vec![
                ("piece", Value::int(42)),
                ("tag", Value::text("first")),
                ("v", Value::int(1)),
                ("x", Value::int(10)),
                ("y", Value::int(10)),
            ]),
            Value::record(vec![
                ("piece", Value::int(42)),
                ("tag", Value::text("second")),
                ("v", Value::int(9)),
                ("x", Value::int(10)),
                ("y", Value::int(10)),
            ]),
        ],
        vec![],
    );
    let resolved = resolve_ok(&rec);
    let vp = Viewport::new(800, 600, 40).unwrap();
    let fitted = fit(&resolved, vp).unwrap();
    assert_eq!(fitted.marks()[0].position, Some([0.5, 0.5]));
    assert_eq!(fitted.marks()[1].position, Some([0.5, 0.5]));

    let (ctx, base) = display_env();
    let origin = SourceOrigin::missing(sha256_hex(b"dup-piece"), "synthetic").unwrap();
    let pub_view =
        build_publication(ViewId(1), &base, &ctx, &resolved, fitted, &origin, &PublicationInputs::default()).unwrap();

    let plan = &pub_view.drawing().0.plans[0];
    let map = &pub_view.drawing().0.maps[0];
    assert_eq!(plan.instances.len(), 2);
    assert_eq!(plan.instances[0].instance, InstanceId(1));
    assert_eq!(plan.instances[1].instance, InstanceId(2));
    assert_eq!(plan.instances[0].object, ObjectId::Piece(42));
    assert_eq!(plan.instances[1].object, ObjectId::Piece(42));
    assert_eq!(map.entries.len(), 2);

    let stamp = stamp_for(&pub_view, (800, 600));
    let HitResult::Hits(hits) =
        hit_test(&pub_view, &stamp, &stamp, &PixelPoint::from_px(400, 300), &ExactNumber::from_i64(2))
    else {
        panic!("expected overlapping hits");
    };
    assert_eq!(hits.len(), 2);
    assert_eq!((hits[0].row, hits[0].instance), (0, Some(InstanceId(1))));
    assert_eq!((hits[1].row, hits[1].instance), (1, Some(InstanceId(2))));

    for (idx, expected_label) in [(0, "first"), (1, "second")] {
        let SelectionOutcome::Selected(sel) = resolve_selection(&pub_view, &hits[idx], &stamp, None) else {
            panic!("expected selection for row {idx}");
        };
        assert_eq!(sel.target, SelectionTarget::PuzzleObject(ObjectId::Piece(42)));
        assert_eq!(sel.inspection.label.as_deref(), Some(expected_label));
    }
}

#[test]
fn stale_map_publication_viewport_generations_and_device_recovery_select_nothing() {
    let source = fixture_bytes("capmap.6cs");
    let origin = SourceOrigin::from_source(&source, "capmap", "draw").unwrap();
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
        vec![Value::record(vec![
            ("N_c", Value::list(vec![Value::int(2)])),
            ("cap", Value::int(0)),
            ("status", Value::text("admissible")),
        ])],
        vec![],
    );
    let resolved = resolve_ok(&rec);
    // Viewport 900x600 pad 30: inner 840x540 -> 840*20 = 16800 > 540*30 = 16200 -> y-limited, scale = 540/20 = 27 px!
    // x_origin = (900 - 30*27)/2 = 45, y_origin = 30. Cap 0 is at (ring_row=0, ring_col=0) -> centre (45+13.5, 30+19.5*27).
    let vp = Viewport::new(900, 600, 30).unwrap();
    let fitted = fit(&resolved, vp).unwrap();
    let (ctx, base) = display_env();
    let pub_view =
        build_publication(ViewId(1), &base, &ctx, &resolved, fitted, &origin, &PublicationInputs::default()).unwrap();

    let stamp = stamp_for(&pub_view, (900, 600));
    let cap0_pt = PixelPoint::from_px(58, 556);
    let r0 = ExactNumber::from_i64(0);
    let HitResult::Hits(hits) = hit_test(&pub_view, &stamp, &stamp, &cap0_pt, &r0) else {
        panic!("expected hit on cap 0");
    };
    let hit = &hits[0];

    let SelectionOutcome::Selected(sel) = resolve_selection(&pub_view, hit, &stamp, Some(&source)) else {
        panic!("expected valid selection");
    };
    assert_eq!(sel.target, SelectionTarget::PuzzleObject(ObjectId::Cap(0)));
    assert!(!sel.source_stale);

    let mut edited_source = source.clone();
    edited_source.extend_from_slice(b"# edited\n");
    let SelectionOutcome::Selected(sel_edited) = resolve_selection(&pub_view, hit, &stamp, Some(&edited_source)) else {
        panic!("source edit alone keeps producing version");
    };
    assert!(sel_edited.source_stale);
    assert_eq!(sel_edited.source, sel.source);

    let mutations: Vec<(&str, Box<dyn Fn(&mut PickStamp)>)> = vec![
        ("plan", Box::new(|s| s.plan = PlanId(99))),
        ("map", Box::new(|s| s.map = MapId(99))),
        ("publication_digest", Box::new(|s| s.publication_digest = "0".repeat(64))),
        ("device_epoch", Box::new(|s| s.device_epoch += 1)),
        ("surface", Box::new(|s| s.surface += 1)),
        ("surface_generation", Box::new(|s| s.surface_generation += 1)),
        ("view", Box::new(|s| s.view = ViewId(2))),
        ("view_generation", Box::new(|s| s.view_generation += 1)),
        ("publication_generation", Box::new(|s| s.publication_generation += 1)),
        ("viewport", Box::new(|s| s.viewport = (1024, 768))),
        ("camera", Box::new(|s| s.camera += 1)),
        ("visibility", Box::new(|s| s.visibility += 1)),
        ("interaction", Box::new(|s| s.interaction += 1)),
        (
            "dependency:state",
            Box::new(|s| {
                s.dependencies.insert("state".into(), "2".into());
            }),
        ),
        (
            "dependency:program",
            Box::new(|s| {
                s.dependencies.insert("program".into(), "f".repeat(64));
            }),
        ),
        (
            "dependency:tokens",
            Box::new(|s| {
                s.dependencies.insert("tokens".into(), "e".repeat(64));
            }),
        ),
    ];

    for (expected_field, mutate) in mutations {
        let mut stale_current = stamp.clone();
        mutate(&mut stale_current);
        let ht = hit_test(&pub_view, &stamp, &stale_current, &cap0_pt, &r0);
        assert!(
            matches!(&ht, HitResult::Stale { field, .. } if field == expected_field),
            "hit_test for {expected_field}: got {ht:?}"
        );
        let rs = resolve_selection(&pub_view, hit, &stale_current, Some(&source));
        assert!(
            matches!(&rs, SelectionOutcome::Stale { field, .. } if field == expected_field),
            "resolve_selection for {expected_field}: got {rs:?}"
        );
    }
}

/// V1A-02 + V1-05: Compares all five headless publication examples, verifies bit-for-bit reconstruction of ALL FIVE
/// from the admitted `Publication` alone, and proves that geometry or viewport changes alter `validated.digest`.
#[test]
fn five_headless_publications_reconstruct_bit_for_bit_and_bind_geometry_identity() {
    let (ctx, base) = display_env();
    let vp = Viewport::new(800, 600, 40).unwrap();

    // Example 1: 600-cap map using capmap.6cs.
    let cap_src = fixture_bytes("capmap.6cs");
    let cap_origin = SourceOrigin::from_source(&cap_src, "capmap", "draw").unwrap();
    assert!(matches!(cap_origin.link(), SourceLink::Range { start, end, .. } if end > start));
    let cap_rows: Vec<Value> = (0..600i64)
        .map(|i| {
            Value::record(vec![
                ("N_c", Value::list(vec![Value::int(i % 6)])),
                ("cap", Value::int(i)),
                ("status", Value::text("admissible")),
            ])
        })
        .collect();
    let cap_rec = record_value(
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
        cap_rows,
        vec![],
    );
    let cap_resolved = resolve_ok(&cap_rec);
    let cap_pub = build_publication(
        ViewId(1),
        &base,
        &ctx,
        &cap_resolved,
        fit(&cap_resolved, vp).unwrap(),
        &cap_origin,
        &PublicationInputs::default(),
    )
    .unwrap();
    assert_eq!(cap_pub.drawing().0.plans[0].dimension, 4);
    assert_eq!(cap_pub.drawing().0.plans[0].instances.len(), 600);
    assert_eq!(cap_pub.drawing().0.maps[0].entries.len(), 600);
    assert_eq!(cap_pub.drawing().0.nodes.len(), 1);
    assert!(cap_pub.drawing().0.nodes.iter().all(|n| n.claims.is_empty() && n.commands.is_empty()));
    assert!(matches!(cap_pub.drawing().0.plans[0].primitives.as_slice(), [Primitive::Layout(_), Primitive::Tokens(_)]));

    // Example 2: Heightmap xy scatter using heightmap.6cs (kind = "none", no fabricated puzzle IDs).
    let hm_src = fixture_bytes("heightmap.6cs");
    let hm_origin = SourceOrigin::from_source(&hm_src, "heightmap", "draw").unwrap();
    let hm_rec = record_value(
        Value::int(1),
        "xy",
        "none",
        "left",
        "right",
        "left",
        "count",
        "count",
        "",
        "",
        vec![Value::int(2), Value::int(4), Value::int(6), Value::int(7)],
        vec![
            "text.dim",
            "tint.jumble.height.2",
            "tint.jumble.height.4",
            "tint.jumble.height.6",
            "tint.jumble.height.above",
        ],
        vec![Value::int(1), Value::int(10), Value::int(100)],
        vec![
            Value::record(vec![("count", Value::int(177_100)), ("left", Value::int(0)), ("right", Value::int(0))]),
            Value::record(vec![("count", Value::int(20)), ("left", Value::int(4)), ("right", Value::int(2))]),
        ],
        vec![],
    );
    let hm_resolved = resolve_ok(&hm_rec);
    let hm_pub = build_publication(
        ViewId(1),
        &base,
        &ctx,
        &hm_resolved,
        fit(&hm_resolved, vp).unwrap(),
        &hm_origin,
        &PublicationInputs::default(),
    )
    .unwrap();
    assert!(hm_pub.drawing().0.plans[0].instances.is_empty());
    assert_eq!(hm_pub.drawing().0.nodes.len(), 1, "Rule 8: single root ViewNode, no per-row RevisionRef clones");

    // Geometry change on an unlinked view (moving row 1's y or changing viewport) MUST change validated.digest!
    let hm_pub_vp2 = build_publication(
        ViewId(1),
        &base,
        &ctx,
        &hm_resolved,
        fit(&hm_resolved, Viewport::new(1024, 768, 40).unwrap()).unwrap(),
        &hm_origin,
        &PublicationInputs::default(),
    )
    .unwrap();
    assert_ne!(
        hm_pub.validated().digest,
        hm_pub_vp2.validated().digest,
        "viewport geometry change must change admitted publication digest"
    );
    let hm_rec_moved = record_value(
        Value::int(1),
        "xy",
        "none",
        "left",
        "right",
        "left",
        "count",
        "count",
        "",
        "",
        vec![Value::int(2), Value::int(4), Value::int(6), Value::int(7)],
        vec![
            "text.dim",
            "tint.jumble.height.2",
            "tint.jumble.height.4",
            "tint.jumble.height.6",
            "tint.jumble.height.above",
        ],
        vec![Value::int(1), Value::int(10), Value::int(100)],
        vec![
            Value::record(vec![("count", Value::int(177_100)), ("left", Value::int(0)), ("right", Value::int(0))]),
            Value::record(vec![("count", Value::int(20)), ("left", Value::int(4)), ("right", Value::int(6))]),
        ],
        vec![],
    );
    let hm_moved_res = resolve_ok(&hm_rec_moved);
    let hm_pub_moved = build_publication(
        ViewId(1),
        &base,
        &ctx,
        &hm_moved_res,
        fit(&hm_moved_res, vp).unwrap(),
        &hm_origin,
        &PublicationInputs::default(),
    )
    .unwrap();
    assert_ne!(
        hm_pub.validated().digest,
        hm_pub_moved.validated().digest,
        "unlinked coordinate change must change admitted publication digest"
    );

    // Example 3: Two-input comparison declaring both digests and subtraction direction, keeping missing rows missing
    // (Rule 3: `x` uses optional `pos` rather than aliasing `link = "cap"` on a blocked row).
    let cmp_rec = record_value(
        Value::int(1),
        "xy",
        "cap",
        "pos",
        "delta",
        "delta",
        "",
        "",
        "cap",
        "status",
        vec![Value::int(0)],
        vec!["text.dim", "accent.strong"],
        vec![],
        vec![
            Value::record(vec![
                ("cap", Value::int(10)),
                ("delta", Value::list(vec![Value::int(-3)])),
                ("pos", Value::list(vec![Value::int(10)])),
                ("status", Value::text("admissible")),
            ]),
            Value::record(vec![
                ("cap", Value::int(11)),
                ("delta", Value::list(vec![])),
                ("pos", Value::list(vec![])),
                ("status", Value::text("blocked")),
            ]),
        ],
        vec![],
    );
    let cmp_resolved = resolve_ok(&cmp_rec);
    let mut cmp_inputs = PublicationInputs::default();
    cmp_inputs.extra_dependencies.insert("input:a".into(), sha256_hex(b"state-a"));
    cmp_inputs.extra_dependencies.insert("input:b".into(), sha256_hex(b"state-b"));
    cmp_inputs.extra_dependencies.insert("input:direction".into(), "b-a".into());
    let cmp_pub = build_publication(
        ViewId(1),
        &base,
        &ctx,
        &cmp_resolved,
        fit(&cmp_resolved, vp).unwrap(),
        &cap_origin,
        &cmp_inputs,
    )
    .unwrap();
    assert_eq!(cmp_pub.inspections()[0].encoding.ink, EncodedInk::Bucket { index: 0, token: "text.dim".into() });
    assert_eq!(cmp_pub.inspections()[1].encoding.ink, EncodedInk::Missing);
    assert_eq!(cmp_pub.validated().dependencies.get("input:direction").map(String::as_str), Some("b-a"));
    assert_eq!(cmp_pub.drawing().0.plans[0].instances.len(), 1);
    assert_eq!(cmp_pub.inspections()[1].instance, None);
    assert!(cmp_pub.inspections()[1].node.is_some());

    // Example 4: Partial step series joining consecutive covered rows only; picking a step moves read-only cursor.
    let series_rec = record_value(
        Value::int(1),
        "xy",
        "step",
        "step",
        "phi",
        "phi",
        "",
        "step",
        "step",
        "",
        vec![Value::int(10)],
        vec!["border.strong", "accent.strong"],
        vec![],
        vec![
            Value::record(vec![("phi", Value::list(vec![Value::int(0)])), ("step", Value::int(0))]),
            Value::record(vec![("phi", Value::list(vec![Value::int(4)])), ("step", Value::int(1))]),
            Value::record(vec![("phi", Value::list(vec![])), ("step", Value::int(2))]),
            Value::record(vec![("phi", Value::list(vec![Value::int(12)])), ("step", Value::int(3))]),
        ],
        vec![Value::list(vec![Value::int(0), Value::int(1)])],
    );
    let series_resolved = resolve_ok(&series_rec);
    let mut series_inputs = PublicationInputs::default();
    series_inputs.extra_dependencies.insert("input:word".into(), sha256_hex(b"word-digest"));
    let series_fitted = fit(&series_resolved, vp).unwrap();
    assert_eq!(series_fitted.marks()[2].position, None, "uncovered step stays missing");
    assert_eq!(series_fitted.edges().len(), 1);
    let series_pub =
        build_publication(ViewId(1), &base, &ctx, &series_resolved, series_fitted, &hm_origin, &series_inputs).unwrap();
    assert!(series_pub.drawing().0.plans[0].instances.is_empty());
    // Step 1 position in 800x600 pad 40: x in [0, 3], y in [0, 12], ih = 520, iw = 720 -> y-limited scale = 520/12 = 130/3 px.
    // used_w = 3 * 130/3 = 130 -> x_origin = (800 - 130)/2 = 335, y_origin = 40.
    // step 1 = (1, 4) -> px = 335 + 130/3 = 1135/3, py = 40 + 520/3 = 640/3.
    let series_stamp = stamp_for(&series_pub, (800, 600));
    let step1_pt = PixelPoint::new(exact_rat("1135", "3"), exact_rat("640", "3"));
    let HitResult::Hits(hits) =
        hit_test(&series_pub, &series_stamp, &series_stamp, &step1_pt, &ExactNumber::from_i64(0))
    else {
        panic!("expected exact hit on step 1");
    };
    let SelectionOutcome::Selected(sel) = resolve_selection(&series_pub, &hits[0], &series_stamp, None) else {
        panic!("expected step selection");
    };
    assert_eq!(sel.target, SelectionTarget::ReadOnlyStepCursor { step: 1 });

    // Example 5: Table preserving solver-chosen order with canonical ID ties.
    let table_rec = record_value(
        Value::int(1),
        "table",
        "piece",
        "",
        "",
        "score",
        "",
        "",
        "piece",
        "",
        vec![Value::int(5)],
        vec!["text.dim", "accent.strong"],
        vec![],
        vec![
            Value::record(vec![("piece", Value::int(3)), ("score", Value::int(10))]),
            Value::record(vec![("piece", Value::int(12)), ("score", Value::int(10))]),
            Value::record(vec![("piece", Value::int(1)), ("score", Value::int(2))]),
        ],
        vec![],
    );
    let table_resolved = resolve_ok(&table_rec);
    let table_fitted = fit(&table_resolved, vp).unwrap();
    assert_eq!(table_fitted.table_rows().len(), 3);
    assert_eq!(
        table_fitted.table_rows().iter().map(|r| r.link).collect::<Vec<_>>(),
        vec![Some(ResolvedLink::Piece(3)), Some(ResolvedLink::Piece(12)), Some(ResolvedLink::Piece(1))]
    );
    let table_pub = build_publication(
        ViewId(1),
        &base,
        &ctx,
        &table_resolved,
        table_fitted,
        &cap_origin,
        &PublicationInputs::default(),
    )
    .unwrap();
    assert_eq!(table_pub.drawing().0.plans[0].instances.len(), 3);
    assert_eq!(table_pub.drawing().0.plans[0].plan, VIEW_PLAN_ID);
    assert_eq!(table_pub.drawing().0.maps[0].map, VIEW_MAP_ID);

    // V1A-02: reconstruct ALL FIVE examples bit-for-bit from their admitted `Publication` alone!
    for (name, p) in [
        ("capmap", &cap_pub),
        ("heightmap", &hm_pub),
        ("comparison", &cmp_pub),
        ("series", &series_pub),
        ("table", &table_pub),
    ] {
        let revalidated = validate_display(p.drawing().0, &ctx).expect("c600-display validation");
        assert_eq!(revalidated.digest, p.validated().digest, "{name}");
        assert!(revalidated.output_bytes <= MAX_PUBLICATION_BYTES, "{name}");
        for node in &revalidated.nodes {
            assert!(node.content.iter().all(|c| matches!(c, Shown::Program(_))));
        }

        let rebuilt = reconstruct_from_publication(p.drawing().0, &ctx)
            .unwrap_or_else(|e| panic!("failed to reconstruct `{name}` from admitted Publication alone: {e}"));
        assert_eq!(rebuilt.validated().digest, p.validated().digest, "{name}: digest");
        assert_eq!(rebuilt.canonical_record(), p.canonical_record(), "{name}: canonical_record");
        assert_eq!(rebuilt.layout().marks(), p.layout().marks(), "{name}: marks");
        assert_eq!(rebuilt.layout().edges(), p.layout().edges(), "{name}: edges");
        assert_eq!(rebuilt.layout().table_rows(), p.layout().table_rows(), "{name}: table_rows");
        assert_eq!(rebuilt.inspections(), p.inspections(), "{name}: inspections");
        assert_eq!(rebuilt.drawing().0, p.drawing().0, "{name}: publication");
    }
}

/// Checks the 4 MiB display ceiling from BOTH a 1 GiB fixture context AND a real 4 MiB display context (Rule 11 /
/// V1C-12), plus the 4,096-row escape-heavy counterexample and Rule 8 preflight/reconstruction origin invariants.
#[test]
fn canonical_publication_bytes_ceiling_is_enforced() {
    let (ctx_large, base) = display_env();
    let mut ctx_4m = ctx_large.clone();
    ctx_4m.limits.canonical_output_bytes = MAX_PUBLICATION_BYTES;
    let vp = Viewport::new(800, 600, 40).unwrap();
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
        vec![Value::record(vec![("a", Value::int(1))])],
        vec![],
    );
    let resolved = resolve_ok(&rec);

    for (label, ctx) in [("large_ctx", &ctx_large), ("4mib_ctx", &ctx_4m)] {
        let build_with_src_len = |len: usize| {
            let src = vec![b'a'; len];
            let origin = SourceOrigin::from_pinned_bytes(src, 0, 1).unwrap();
            build_publication(
                ViewId(1),
                &base,
                ctx,
                &resolved,
                fit(&resolved, vp).unwrap(),
                &origin,
                &PublicationInputs::default(),
            )
        };
        let probe = build_with_src_len(1_000_000).unwrap();
        let overhead = probe.validated().output_bytes - 1_000_000;
        let exact_src_len = (MAX_PUBLICATION_BYTES - overhead) as usize;
        let at_limit = build_with_src_len(exact_src_len).expect(label);
        assert_eq!(at_limit.validated().output_bytes, MAX_PUBLICATION_BYTES, "{label}");

        let err = build_with_src_len(exact_src_len + 1).unwrap_err();
        assert_eq!(err.kind, RefusalKind::LimitExceeded, "{label}");
        assert_eq!(err.field.as_deref(), Some("publication"), "{label}");
        assert_eq!(err.message, DISPLAY_LIMIT_MESSAGE, "{label}");
        assert_eq!(
            err.limit.as_ref().map(|l| (l.name, l.actual, l.max)),
            Some(("canonical_publication_bytes", MAX_PUBLICATION_BYTES + 1, MAX_PUBLICATION_BYTES)),
            "{label}"
        );
    }

    // V1C-08: preflight catches oversized RevisionRef before cloning, and reconstruct_from_publication re-checks
    // missing-source reason bounds.
    let mut big_base = base.clone();
    big_base.session = "s".repeat(2_000_000);
    let small_origin = SourceOrigin::missing(sha256_hex(b"v1c08"), "ok").unwrap();
    let mut tight_ctx = ctx_4m.clone();
    tight_ctx.limits.canonical_output_bytes = 64 * 1024;
    let preflight_err = build_publication(
        ViewId(1),
        &big_base,
        &tight_ctx,
        &resolved,
        fit(&resolved, vp).unwrap(),
        &small_origin,
        &PublicationInputs::default(),
    )
    .unwrap_err();
    assert_eq!(preflight_err.kind, RefusalKind::LimitExceeded);
    assert_eq!(preflight_err.message, DISPLAY_LIMIT_MESSAGE);

    let ok_pub = build_publication(
        ViewId(1),
        &base,
        &ctx_4m,
        &resolved,
        fit(&resolved, vp).unwrap(),
        &small_origin,
        &PublicationInputs::default(),
    )
    .unwrap();
    let mut forged = ok_pub.drawing().0.clone();
    forged.nodes[0].source = Some(SourceLink::Missing {
        digest: sha256_hex(b"v1c08"),
        reason: "x".repeat(MAX_SOURCE_MISSING_REASON_BYTES + 1),
    });
    let recon_err = reconstruct_from_publication(&forged, &ctx_4m).unwrap_err();
    assert_eq!(recon_err.kind, RefusalKind::LimitExceeded);
}

/// V1A-14: measures (1) 600 caps, (2) maximum-count workload (4,096 linked rows, 8,192 edges, 128 KiB labels), and
/// (3) a separate near-2-MiB canonical byte workload with large canonical `Rat` and `Q5` components.
#[test]
fn timing_600_caps_max_count_and_near_byte_limit_workloads() {
    use std::time::Instant;

    let (ctx, base) = display_env();
    let vp = Viewport::new(1280, 720, 40).unwrap();
    let cap_src = fixture_bytes("capmap.6cs");
    let cap_origin = SourceOrigin::from_source(&cap_src, "capmap", "draw").unwrap();

    // 1. 600 caps.
    let cap_rows: Vec<Value> = (0..600i64)
        .map(|i| {
            Value::record(vec![
                ("N_c", Value::list(vec![Value::int(i % 6)])),
                ("cap", Value::int(i)),
                ("status", Value::text("admissible")),
            ])
        })
        .collect();
    let cap_val = record_value(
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
        cap_rows,
        vec![],
    );
    let t0 = Instant::now();
    let raw = decode(&cap_val).unwrap();
    let val = validate(raw, &SubjectBounds::default(), &ctx.tokens).unwrap();
    let res = resolve_columns(&val).unwrap();
    let fit_v = fit(&res, vp).unwrap();
    let pub_v =
        build_publication(ViewId(1), &base, &ctx, &res, fit_v, &cap_origin, &PublicationInputs::default()).unwrap();
    let cap_ms = t0.elapsed().as_secs_f64() * 1000.0;

    // 2. Maximum-count workload: 4,096 rows, 8,192 edges, 4,096 labels (32 bytes each = 128 KiB total).
    let lbl32 = "L".repeat(32);
    let max_rows: Vec<Value> = (0..4096i64)
        .map(|i| {
            Value::record(vec![
                ("lbl", Value::text(&lbl32)),
                ("piece", Value::int(i)),
                ("sz", Value::int(i % 4)),
                ("val", Value::int(i % 8)),
                ("x", Value::int(i)),
                ("y", Value::int((i * 17) % 4096)),
            ])
        })
        .collect();
    let max_edges: Vec<Value> =
        (0..8192i64).map(|i| Value::list(vec![Value::int(i % 4096), Value::int((i + 1) % 4096)])).collect();
    let max_val = record_value(
        Value::int(1),
        "xy",
        "piece",
        "x",
        "y",
        "val",
        "sz",
        "lbl",
        "piece",
        "",
        vec![Value::int(1), Value::int(2), Value::int(3), Value::int(4), Value::int(5), Value::int(6), Value::int(7)],
        vec![
            "text.dim",
            "border.subtle",
            "border.strong",
            "accent.base",
            "accent.strong",
            "tint.jumble.height.2",
            "tint.jumble.height.4",
            "tint.jumble.height.6",
        ],
        vec![Value::int(1), Value::int(2), Value::int(3)],
        max_rows,
        max_edges,
    );
    let t1 = Instant::now();
    let raw_m = decode(&max_val).unwrap();
    let val_m = validate(raw_m, &SubjectBounds::default(), &ctx.tokens).unwrap();
    let res_m = resolve_columns(&val_m).unwrap();
    let fit_m = fit(&res_m, vp).unwrap();
    let pub_m =
        build_publication(ViewId(1), &base, &ctx, &res_m, fit_m, &cap_origin, &PublicationInputs::default()).unwrap();
    let max_ms = t1.elapsed().as_secs_f64() * 1000.0;

    // 3. Near-2-MiB canonical byte workload using large canonical Rat (200-digit) and Q5 (200-digit) components.
    let big_a = format!("1{}7", "0".repeat(198));
    let big_b = format!("1{}3", "0".repeat(198));
    let big_d = format!("1{}9", "0".repeat(198));
    let big_rat = rat(&big_a, &big_b);
    let big_q5 = q5_of(
        &Value::int(parse_integer(&big_a).unwrap()),
        &Value::int(parse_integer(&big_b).unwrap()),
        &Value::int(parse_integer(&big_d).unwrap()),
    )
    .unwrap();
    let big_rows: Vec<Value> = (0..1200i64)
        .map(|i| {
            Value::record(vec![
                ("q0", big_q5.clone()),
                ("q1", big_q5.clone()),
                ("r0", big_rat.clone()),
                ("x", Value::int(i)),
                ("y", Value::int(i * 2)),
            ])
        })
        .collect();
    let near_2m_val = record_value(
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
        big_rows,
        vec![],
    );
    let t2 = Instant::now();
    let raw_b = decode(&near_2m_val).unwrap();
    let val_b = validate(raw_b, &SubjectBounds::default(), &ctx.tokens).unwrap();
    let res_b = resolve_columns(&val_b).unwrap();
    let fit_b = fit(&res_b, vp).unwrap();
    let pub_b =
        build_publication(ViewId(1), &base, &ctx, &res_b, fit_b, &cap_origin, &PublicationInputs::default()).unwrap();
    let near_2m_ms = t2.elapsed().as_secs_f64() * 1000.0;

    assert!(res_b.canonical_bytes().len() > 1_800_000, "near-2MiB workload must exceed 1.8 MiB");

    // 4. V1C-14 (Rule 13): combined 4,096-row near-byte-limit workload (ordinary + escape-heavy text).
    let ascii_text = "A".repeat(180);
    let esc_text = "é".repeat(90); // 180 UTF-8 bytes, expands under kernel JSON \u00e9 escaping
    let comb_rows: Vec<Value> = (0..4096i64)
        .map(|i| {
            Value::record(vec![
                ("a", Value::text(&ascii_text)),
                ("b", Value::text(if i % 2 == 0 { &esc_text } else { &ascii_text })),
                ("p", Value::int(i)),
            ])
        })
        .collect();
    let comb_val = record_value(
        Value::int(1),
        "table",
        "piece",
        "",
        "",
        "",
        "",
        "",
        "p",
        "",
        vec![],
        vec![],
        vec![],
        comb_rows,
        vec![],
    );
    let t3 = Instant::now();
    let res_c = resolve_columns(&validate(decode(&comb_val).unwrap(), &SubjectBounds::default(), &ctx.tokens).unwrap())
        .unwrap();
    let fit_c = fit(&res_c, vp).unwrap();
    let pub_c =
        build_publication(ViewId(1), &base, &ctx, &res_c, fit_c, &cap_origin, &PublicationInputs::default()).unwrap();
    let comb_ms = t3.elapsed().as_secs_f64() * 1000.0;

    // Also verify the 4,096-row all-escape counterexample exceeds 4 MiB and returns the unified display-limit refusal.
    let esc119 = "é".repeat(119);
    let overflow_rows: Vec<Value> = (0..4096i64)
        .map(|_| Value::record(vec![("a", Value::text(&esc119)), ("b", Value::text(&esc119)), ("p", Value::int(0))]))
        .collect();
    let overflow_val = record_value(
        Value::int(1),
        "table",
        "piece",
        "",
        "",
        "",
        "",
        "",
        "p",
        "",
        vec![],
        vec![],
        vec![],
        overflow_rows,
        vec![],
    );
    let res_ov =
        resolve_columns(&validate(decode(&overflow_val).unwrap(), &SubjectBounds::default(), &ctx.tokens).unwrap())
            .unwrap();
    let mut ctx_4m = ctx.clone();
    ctx_4m.limits.canonical_output_bytes = MAX_PUBLICATION_BYTES;
    let ov_err = build_publication(
        ViewId(1),
        &base,
        &ctx_4m,
        &res_ov,
        fit(&res_ov, vp).unwrap(),
        &cap_origin,
        &PublicationInputs::default(),
    )
    .unwrap_err();
    assert_eq!(ov_err.kind, RefusalKind::LimitExceeded);
    assert_eq!(ov_err.message, DISPLAY_LIMIT_MESSAGE);

    println!(
        "TIMING 600_caps(600r,cap): {:.2} ms (canon={} B, pub={} B) | max_count(4096r,8192e,128KiB lbl,piece): {:.2} ms (canon={} B, pub={} B) | near_2MiB_rat_q5(1200r,none): {:.2} ms (canon={} B, pub={} B) | combined_4096_text(4096r,piece,mixed_esc): {:.2} ms (canon={} B, pub={} B)",
        cap_ms,
        res.canonical_bytes().len(),
        pub_v.validated().output_bytes,
        max_ms,
        res_m.canonical_bytes().len(),
        pub_m.validated().output_bytes,
        near_2m_ms,
        res_b.canonical_bytes().len(),
        pub_b.validated().output_bytes,
        comb_ms,
        res_c.canonical_bytes().len(),
        pub_c.validated().output_bytes,
    );
    assert_eq!(pub_v.drawing().0.plans[0].instances.len(), 600);
    assert_eq!(pub_m.drawing().0.plans[0].instances.len(), 4096);
    assert_eq!(pub_c.drawing().0.plans[0].instances.len(), 4096);
}

#[test]
fn v1c_02_reversed_first_row_field_order_keeps_canonical_table_and_inspection_order() {
    let (ctx, base) = display_env();
    let vp = Viewport::new(800, 600, 40).unwrap();
    let origin = SourceOrigin::missing(sha256_hex(b"v1c02"), "test").unwrap();

    let reversed = record_value(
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
        vec![Value::record(vec![("zeta", Value::int(1)), ("alpha", Value::int(2))])],
        vec![],
    );
    let raw = decode(&reversed).unwrap();
    assert_eq!(raw.column_order(), &["alpha", "zeta"], "V1C-02: column order must be canonical from admission");
    let res = resolve_columns(&validate(raw, &SubjectBounds::default(), &ctx.tokens).unwrap()).unwrap();
    let pub_v =
        build_publication(ViewId(1), &base, &ctx, &res, fit(&res, vp).unwrap(), &origin, &PublicationInputs::default())
            .unwrap();
    let rebuilt = reconstruct_from_publication(pub_v.drawing().0, &ctx).unwrap();
    assert_eq!(rebuilt.layout().table_rows(), pub_v.layout().table_rows());
    assert_eq!(rebuilt.inspections(), pub_v.inspections());
}

/// Rule 8: from the making of its origin to its installation, a publication admits its source once, and its
/// reconstruction once more, although 4,096 entries of the source map name it.
#[test]
fn a_publication_and_its_reconstruction_admit_the_source_once_each() {
    let rows =
        (0..4096).map(|i| Value::record(["piece", "x", "y"].map(|column| (column, Value::int(i))).to_vec())).collect();
    let none = Vec::new;
    let record = record_value(
        Value::int(1),
        "xy",
        "piece",
        "x",
        "y",
        "",
        "",
        "",
        "piece",
        "",
        none(),
        vec![],
        none(),
        rows,
        none(),
    );
    let resolved = resolve_ok(&record);
    let fitted = fit(&resolved, Viewport::new(800, 600, 40).unwrap()).unwrap();
    let (ctx, base) = display_env();

    let before = admissions();
    let origin = SourceOrigin::from_source(&fixture_bytes("capmap.6cs"), "capmap", "draw").unwrap();
    let view =
        build_publication(ViewId(1), &base, &ctx, &resolved, fitted, &origin, &PublicationInputs::default()).unwrap();
    assert_eq!(view.drawing().0.maps[0].entries.len(), 4096);
    assert_eq!(admissions() - before, 1, "making the publication");

    let before = admissions();
    reconstruct_from_publication(view.drawing().0, &ctx).unwrap();
    assert_eq!(admissions() - before, 1, "its reconstruction");

    for (start, end) in [(3, 2), (0, 5), (2, 3)] {
        let refused = SourceOrigin::from_pinned_bytes("a\u{e9}b".into(), start, end).unwrap_err();
        assert_eq!((refused.kind, refused.field.as_deref()), (RefusalKind::InvalidSource, Some("source")));
    }
}

/// Three pieces joined by two edges, with inks and radii: every row has a link, so the plan holds the whole drawing.
fn linked_record() -> Value {
    let row = |piece: i64, v: i64, x: i64, y: i64| {
        let cells = [("piece", piece), ("v", v), ("x", x), ("y", y)];
        Value::record(cells.into_iter().map(|(name, n)| (name, Value::int(n))).collect())
    };
    record_value(
        Value::int(1),
        "xy",
        "piece",
        "x",
        "y",
        "v",
        "v",
        "",
        "piece",
        "",
        vec![Value::int(5)],
        vec!["text.dim", "accent.strong"],
        vec![Value::int(5)],
        vec![row(1, 2, 0, 0), row(2, 7, 4, 1), row(3, 9, 1, 3)],
        vec![edge(0, 1), edge(0, 2)],
    )
}

fn edge(a: i64, b: i64) -> Value {
    Value::list(vec![Value::int(a), Value::int(b)])
}

/// The digest of the canonical text of a publication's plans.
fn plans_digest(publication: &Publication) -> String {
    let text = canonical::publication(publication).get("plans").expect("plans").canonical();
    sha256_hex(text.as_bytes())
}

/// Publishes a record as it is fitted, without a source.
fn publish_record(record: &Value, inputs: &PublicationInputs) -> ViewPublication {
    let (ctx, base) = display_env();
    let resolved = resolve_ok(record);
    let fitted = fit(&resolved, Viewport::new(800, 600, 40).unwrap()).unwrap();
    let origin = SourceOrigin::missing(sha256_hex(b"linked"), "synthetic").unwrap();
    build_publication(ViewId(1), &base, &ctx, &resolved, fitted, &origin, inputs).unwrap()
}

/// A view whose rows all have links has no free part, and its plan is byte for byte the plan that it had before there
/// was one.
#[test]
fn a_view_of_linked_rows_keeps_its_plan() {
    let view = publish_record(&linked_record(), &PublicationInputs::default());
    let (publication, free) = view.drawing();
    assert!(free.is_empty() && publication.nodes[0].content.len() == 2);
    assert_eq!(plans_digest(publication), "75f149106ab91ea32cc8d7f3935c56b1a7d50d8b3903888aaf8ce537e1bfeac9");
}

/// Four rows of a script: two pieces, a junction, and an incomplete row that names a piece, to which both pieces lead.
fn mixed_record() -> Value {
    let some = |n: i64| Value::list(vec![Value::int(n)]);
    let none = || Value::list(vec![]);
    let row = |piece: Value, status: &str, x: Value, y: Value| {
        Value::record(vec![("piece", piece), ("status", Value::text(status)), ("x", x), ("y", y)])
    };
    record_value(
        Value::int(1),
        "xy",
        "piece",
        "x",
        "y",
        "",
        "",
        "",
        "piece",
        "status",
        vec![],
        vec![],
        vec![],
        vec![
            row(some(1), "admissible", some(0), some(0)),
            row(some(2), "admissible", some(4), some(1)),
            row(none(), "admissible", some(1), some(3)),
            row(some(3), "incomplete", none(), none()),
        ],
        vec![edge(0, 1), edge(0, 2), edge(1, 3), edge(0, 3)],
    )
}

/// An end mark is an end mark whether its row names a piece or not: it stands in the free part, and picking it still
/// gives the piece. The edges to it are drawn like any other, also the one from its anchor, which has no length.
#[test]
fn an_end_mark_that_names_a_piece_stands_in_the_free_part() {
    let mut inputs = PublicationInputs::default();
    inputs.extra_dependencies.insert(COVERAGE_DEPENDENCY.into(), "3/4".into());
    let view = publish_record(&mixed_record(), &inputs);
    let (publication, free) = view.drawing();
    assert_eq!(publication.plans[0].instances.len(), 2);
    let at = |row: usize| view.layout().marks()[row].position.unwrap();
    assert_eq!(free.marks, [FreeMark { row: 2, position: at(2) }]);
    assert_eq!(free.ends, [EndMark { row: 3, anchor: 0, position: at(0) }]);
    let ends = free.edges.iter().map(|e| (e.from_row, e.to_row, e.end)).collect::<Vec<_>>();
    assert_eq!(ends, [(0, 2, at(2)), (1, 3, at(0)), (0, 3, at(0))]);
    assert_eq!(free.coverage, Some(DrawnCoverage { incomplete_rows: 1, stated: Some("3/4".into()) }));

    let stamp = stamp_for(&view, (800, 600));
    let point = PixelPoint::from_px((at(0)[0] * 800.0).round() as i64, (at(0)[1] * 600.0).round() as i64);
    let HitResult::Hits(hits) = hit_test(&view, &stamp, &stamp, &point, &ExactNumber::from_i64(0)) else {
        panic!("no hit on the end mark");
    };
    assert_eq!(hits.iter().map(|h| (h.row, h.instance)).collect::<Vec<_>>(), [(0, Some(InstanceId(1))), (3, None)]);
    let SelectionOutcome::Selected(end) = resolve_selection(&view, &hits[1], &stamp, None) else {
        panic!("the end mark is not selected");
    };
    assert_eq!(end.target, SelectionTarget::PuzzleObject(ObjectId::Piece(3)));
}

/// The free part belongs to the publication: its digest covers it, and a publication that lost it, has another one or
/// has one that its record does not give is refused.
#[test]
fn a_publication_with_another_free_part_is_refused() {
    let (ctx, _) = display_env();
    let view = publish_record(&mixed_record(), &PublicationInputs::default());
    let content = |forge: &dyn Fn(&mut Vec<Content>)| {
        let mut forged = view.drawing().0.clone();
        forge(&mut forged.nodes[0].content);
        forged
    };
    let same = reconstruct_from_publication(&content(&|_| {}), &ctx).unwrap();
    assert_eq!(same.drawing(), view.drawing());
    let Content::Text(free) = &view.drawing().0.nodes[0].content[2] else { panic!("no free part") };
    let moved = free.replacen("[2,", "[1,", 1);
    assert_ne!(&moved, free);
    let forgeries = [
        content(&|c| c.truncate(2)),
        content(&|c| c[2] = Content::Text(moved.clone())),
        content(&|c| c.push(Content::Text(free.clone()))),
    ];
    for forged in &forgeries {
        assert_ne!(validate_display(forged, &ctx).unwrap().digest, view.validated().digest);
        assert_eq!(reconstruct_from_publication(forged, &ctx).unwrap_err().kind, RefusalKind::InvalidPublication);
    }

    let named =
        publish_record(&drawn_record("xy", &[piece_at(0, 0), BLOCKED], &[[0, 1]]), &PublicationInputs::default());
    let Content::Text(names) = &named.drawing().0.nodes[0].content[2] else { panic!("nothing is named") };
    assert_eq!(reconstruct_from_publication(named.drawing().0, &ctx).unwrap().drawing(), named.drawing());
    for (from, to) in [("\"blocked\"", "\"uncertain\""), ("[[0,1]]", "[]"), ("\"row 1\"", "null")] {
        let mut forged = named.drawing().0.clone();
        forged.nodes[0].content[2] = Content::Text(names.replacen(from, to, 1));
        assert_ne!(validate_display(&forged, &ctx).unwrap().digest, named.validated().digest, "{from}");
        assert_eq!(reconstruct_from_publication(&forged, &ctx).unwrap_err().kind, RefusalKind::InvalidPublication);
    }

    let whole = publish_record(&linked_record(), &PublicationInputs::default());
    let mut added = whole.drawing().0.clone();
    added.nodes[0].content.push(Content::Text(free.clone()));
    assert_eq!(reconstruct_from_publication(&added, &ctx).unwrap_err().kind, RefusalKind::InvalidPublication);
}

/// An edge that lies wholly outside the clip rectangle is clipped too, so its view is refused and not drawn without it.
#[test]
fn an_edge_wholly_outside_the_clip_is_refused_at_publication() {
    let (ctx, base) = display_env();
    let resolved = resolve_ok(&linked_record());
    let (low, high) = (|| exact_rat("99", "100"), || ExactNumber::from_i64(1));
    let corner = ExactRect::new(low(), high(), low(), high()).unwrap();
    let fitted = fit_clipped(&resolved, Viewport::new(800, 600, 40).unwrap(), &corner).unwrap();
    assert!(fitted.edges().is_empty() && fitted.has_clipped_edges());
    let origin = SourceOrigin::missing(sha256_hex(b"outside"), "synthetic").unwrap();
    let refused = build_publication(ViewId(1), &base, &ctx, &resolved, fitted, &origin, &PublicationInputs::default())
        .unwrap_err();
    assert_eq!(refused.kind, RefusalKind::UnsupportedClippedGeometry);
}

/// The same place of a source can be what the run executed, the program's declaration, or a range that the caller
/// pinned: the publication, a selection and the reconstruction say which it is.
#[test]
fn a_selection_says_whether_its_origin_was_executed_or_declared() {
    let (ctx, base) = display_env();
    let source = fixture_bytes("capmap.6cs");
    let (parsed, module) = (parse(&source), "capmap");
    let lowered = lower(std::slice::from_ref(&parsed)).unwrap();
    let paths = &lowered.source(module).unwrap().paths["draw"];
    let is_call = |span: &c600_syntax::Span| source[span.start..span.end].starts_with(b"publish_view(");
    let (path, call) = paths.iter().find(|(_, span)| is_call(span)).unwrap();
    let origins = [
        SourceOrigin::from_source_at_path(&source, module, "draw", path).unwrap(),
        SourceOrigin::from_source(&source, module, "draw").unwrap(),
        SourceOrigin::from_pinned_bytes(source.clone(), call.start as u64, call.end as u64).unwrap(),
        SourceOrigin::missing(sha256_hex(&source), "not handed over").unwrap(),
    ];
    let said = [
        SourceAttribution::ExecutedSite,
        SourceAttribution::DeclarationFallback,
        SourceAttribution::PinnedRange,
        SourceAttribution::Missing,
    ];
    assert_eq!(origins[0].link(), origins[2].link(), "one range, once executed and once pinned");
    let resolved = resolve_ok(&mixed_record());
    let mut digests = Vec::new();
    for (origin, said) in origins.iter().zip(said) {
        let fitted = fit(&resolved, Viewport::new(800, 600, 40).unwrap()).unwrap();
        let inputs = PublicationInputs::default();
        let view = build_publication(ViewId(1), &base, &ctx, &resolved, fitted, origin, &inputs).unwrap();
        let rebuilt = reconstruct_from_publication(view.drawing().0, &ctx).unwrap();
        for view in [&view, &rebuilt] {
            assert_eq!(view.source_attribution(), said);
            let stamp = stamp_for(view, (800, 600));
            for row in [0, 2] {
                let inspection = &view.inspections()[row];
                let (instance, node) = (inspection.instance, inspection.node);
                let hit = HitCandidate { row, instance, node, stamp: Arc::new(stamp.clone()) };
                let SelectionOutcome::Selected(selection) = resolve_selection(view, &hit, &stamp, None) else {
                    panic!("row {row} is not selected");
                };
                assert_eq!((selection.attribution, &selection.source), (said, origin.link()));
            }
        }
        digests.push(view.validated().digest.clone());

        // A word that no origin has, and the word of the other kind of link, are refused.
        let other = if said == SourceAttribution::Missing { "declaration" } else { "missing" };
        for word in ["guessed", other] {
            let mut forged = view.drawing().0.clone();
            let Content::Text(envelope) = &mut forged.nodes[0].content[0] else { panic!("no envelope") };
            let changed = envelope.replace(&format!("\"{}\"", said.as_str()), &format!("\"{word}\""));
            assert_ne!(&changed, envelope);
            *envelope = changed;
            let refusal = reconstruct_from_publication(&forged, &ctx).unwrap_err();
            assert_eq!(refusal.kind, RefusalKind::InvalidPublication, "{word}");
        }
    }
    assert_ne!(digests[0], digests[2], "the digest covers what the origin is");
}

/// The size of a source comes first: a source above the display limit is refused by that limit even where it is no
/// program at all, and one at the limit is read.
#[test]
fn a_source_above_the_display_limit_is_refused_by_that_limit_first() {
    let allowed = MAX_PUBLICATION_BYTES;
    let above = vec![b'?'; allowed as usize + 1];
    let refusals = [
        SourceOrigin::from_run_site(&above, "m", "draw", None),
        SourceOrigin::from_source(&above, "m", "draw"),
        SourceOrigin::from_source_at_path(&above, "m", "draw", "0"),
        SourceOrigin::from_pinned_bytes(above.clone(), 0, 1),
    ];
    for refused in refusals {
        let refusal = refused.unwrap_err();
        assert_eq!((refusal.kind, refusal.field.as_deref()), (RefusalKind::LimitExceeded, Some("publication")));
        let limit = refusal.limit.as_ref().unwrap();
        assert_eq!((limit.name, limit.actual, limit.max), ("source_bytes", allowed + 1, allowed));
    }
    let at = vec![b'?'; allowed as usize];
    assert_eq!(SourceOrigin::from_source(&at, "m", "draw").unwrap_err().kind, RefusalKind::InvalidSource);
    SourceOrigin::from_pinned_bytes(at, 0, 1).unwrap();
}

/// One row of a drawn record: whether it names a piece or a cap, its status, and where it is, if that is known.
type Row = (bool, &'static str, Option<(i64, i64)>);

const BLOCKED: Row = (true, "blocked", None);
const UNCERTAIN: Row = (true, "uncertain", None);
const INCOMPLETE: Row = (false, "incomplete", None);

fn piece_at(x: i64, y: i64) -> Row {
    (true, "admissible", Some((x, y)))
}

/// A record of `layout` whose rows carry their own number as their label.
fn drawn_record(layout: &str, rows: &[Row], edges: &[[usize; 2]]) -> Value {
    let some = |n: Option<i64>| Value::list(n.into_iter().map(Value::int).collect());
    let row = |(i, &(linked, status, at)): (usize, &Row)| {
        Value::record(vec![
            ("link", some(linked.then_some(i as i64 + 1))),
            ("name", Value::text(&format!("row {i}"))),
            ("status", Value::text(status)),
            ("x", some(at.map(|p| p.0))),
            ("y", some(at.map(|p| p.1))),
        ])
    };
    let kind = if layout == "caps" { "cap" } else { "piece" };
    let (x, y) = if layout == "xy" { ("x", "y") } else { ("", "") };
    let edges = edges.iter().map(|e| edge(e[0] as i64, e[1] as i64)).collect();
    let rows = rows.iter().enumerate().map(row).collect();
    let none = Vec::new;
    record_value(
        Value::int(1),
        layout,
        kind,
        x,
        y,
        "",
        "",
        "name",
        "link",
        "status",
        none(),
        vec![],
        none(),
        rows,
        edges,
    )
}

/// The rows and the edges that a drawing holds or names, each as often as it does, sorted.
fn held(view: &ViewPublication) -> (Vec<usize>, Vec<[usize; 2]>) {
    let (publication, free) = view.drawing();
    let (mut rows, mut edges) = (Vec::new(), free.unplaced.edges.clone());
    for primitive in &publication.plans[0].primitives {
        let Primitive::Layout(sheet) = primitive else { continue };
        let row = |id: &InstanceId| view.inspections().iter().find(|i| i.instance == Some(*id)).unwrap().row;
        let held: Vec<usize> = sheet.instances.iter().map(row).collect();
        let ends = sheet.edges.as_ref().map(|e| e.as_u32()).unwrap_or_default();
        edges.extend(ends.chunks_exact(2).map(|e| [held[e[0] as usize], held[e[1] as usize]]));
        rows.extend(held);
    }
    rows.extend(free.marks.iter().map(|m| m.row));
    rows.extend(free.ends.iter().map(|m| m.row));
    rows.extend(free.unplaced.rows.iter().map(|r| r.row));
    edges.extend(free.edges.iter().map(|e| [e.from_row, e.to_row]));
    rows.sort_unstable();
    edges.sort_unstable();
    (rows, edges)
}

fn unplaced(row: usize, status: RowStatus) -> UnplacedRow {
    UnplacedRow { row, status: Some(status), label: Some(format!("row {row}")) }
}

fn with_coverage() -> PublicationInputs {
    let mut inputs = PublicationInputs::default();
    inputs.extra_dependencies.insert(COVERAGE_DEPENDENCY.into(), "incomplete:2/3".into());
    inputs
}

/// A blocked or an uncertain row has no position. The drawing names it and its edges, so it does not look like a
/// smaller one that is finished.
#[test]
fn a_blocked_node_and_its_edges_are_named() {
    for (node, status) in [(BLOCKED, RowStatus::Blocked), (UNCERTAIN, RowStatus::Uncertain)] {
        let rows = [piece_at(0, 0), node, piece_at(0, 2)];
        let view = publish_record(&drawn_record("xy", &rows, &[[0, 1], [1, 2]]), &with_coverage());
        assert_eq!(held(&view), (vec![0, 1, 2], vec![[0, 1], [1, 2]]), "{status:?}");
        let (publication, free) = view.drawing();
        assert_eq!(publication.plans[0].instances.len(), 2);
        assert_eq!(free.unplaced.rows, [unplaced(1, status)]);
        assert_eq!(free.unplaced.edges, [[0, 1], [1, 2]]);
        assert_eq!(free.coverage, None, "no row is incomplete");
    }
}

/// An incomplete row that no complete row leads to has no place for its end mark. It is named, and the coverage is
/// there, also when nothing at all has a position.
#[test]
fn an_incomplete_row_that_nothing_placed_leads_to_is_named_with_the_coverage() {
    for (first, edges) in [(piece_at(0, 0), vec![]), (piece_at(0, 0), vec![[1, 0]]), (BLOCKED, vec![[0, 1]])] {
        let view = publish_record(&drawn_record("xy", &[first, INCOMPLETE], &edges), &with_coverage());
        assert_eq!(held(&view), (vec![0, 1], edges.clone()));
        let (_, free) = view.drawing();
        assert_eq!(free.unplaced.rows.last(), Some(&unplaced(1, RowStatus::Incomplete)));
        assert_eq!((&free.unplaced.edges, free.ends.len()), (&edges, 0));
        assert_eq!(free.coverage, Some(DrawnCoverage { incomplete_rows: 1, stated: Some("incomplete:2/3".into()) }));
    }
}

/// The end marks of a chain of incomplete rows stand on the complete row before it, whatever the order of the edges.
#[test]
fn the_end_marks_of_a_chain_do_not_depend_on_the_order_of_the_edges() {
    let rows = [piece_at(0, 0), INCOMPLETE, INCOMPLETE];
    for edges in [[[0, 1], [1, 2]], [[1, 2], [0, 1]]] {
        let view = publish_record(&drawn_record("xy", &rows, &edges), &with_coverage());
        let ends: Vec<_> = view.drawing().1.ends.iter().map(|e| (e.row, e.anchor)).collect();
        assert_eq!(ends, [(1, 0), (2, 0)], "{edges:?}");
        assert_eq!(held(&view), (vec![0, 1, 2], vec![[0, 1], [1, 2]]));
    }
}

/// A table draws no edges, so it names them.
#[test]
fn a_table_names_the_edges_that_it_does_not_draw() {
    let view =
        publish_record(&drawn_record("table", &[piece_at(0, 0), INCOMPLETE], &[[0, 1], [1, 0]]), &with_coverage());
    assert_eq!(held(&view), (vec![0, 1], vec![[0, 1], [1, 0]]));
    let (_, free) = view.drawing();
    assert_eq!((free.unplaced.rows.len(), free.unplaced.edges.as_slice()), (0, [[0, 1], [1, 0]].as_slice()));
    assert_eq!(free.coverage.as_ref().map(|c| c.incomplete_rows), Some(1));
}

/// Publishes a small record and checks it against the record alone: each row and each edge is there exactly once, one
/// without a position is named and gets none, and an end mark stands where the shortest way through incomplete rows
/// comes from.
fn assert_holds_the_record(env: &(Context, RevisionRef), layout: &str, rows: &[Row], edges: &[[usize; 2]]) {
    let what = format!("{layout} {rows:?} {edges:?}");
    let resolved = resolve_ok(&drawn_record(layout, rows, edges));
    let fitted = fit(&resolved, Viewport::new(800, 600, 40).unwrap()).unwrap();
    let origin = SourceOrigin::missing(sha256_hex(b"small"), "synthetic").unwrap();
    let inputs = PublicationInputs::default();
    let view = build_publication(ViewId(1), &env.1, &env.0, &resolved, fitted, &origin, &inputs).expect(&what);
    let (_, free) = view.drawing();
    let mut sorted = edges.to_vec();
    sorted.sort_unstable();
    assert_eq!(held(&view), ((0..rows.len()).collect(), sorted), "{what}");

    // How many edges a row is from a complete one, and which one that is.
    let incomplete = |row: usize| rows[row].1 == "incomplete";
    let has_place = |row: usize| layout != "xy" || rows[row].2.is_some();
    let mut from: Vec<_> = (0..rows.len()).map(|row| has_place(row).then_some((0, row))).collect();
    for _ in rows {
        for &[a, b] in edges {
            let Some((steps, complete)) = from[a] else { continue };
            if incomplete(b) && from[b].is_none_or(|known| (steps + 1, complete) < known) {
                from[b] = Some((steps + 1, complete));
            }
        }
    }
    let position = |row: usize| view.layout().marks()[row].position;
    let ends = (0..rows.len()).filter(|&row| !has_place(row)).filter_map(|row| Some((row, from[row]?.1)));
    let ends = ends.map(|(row, anchor)| EndMark { row, anchor, position: position(anchor).unwrap() });
    assert_eq!(free.ends, ends.collect::<Vec<_>>(), "{what}");
    let nowhere = (0..rows.len()).filter(|&row| from[row].is_none());
    let statuses = [RowStatus::Admissible, RowStatus::Blocked, RowStatus::Uncertain, RowStatus::Incomplete];
    let nowhere = nowhere.map(|row| unplaced(row, *statuses.iter().find(|s| s.as_str() == rows[row].1).unwrap()));
    assert_eq!(free.unplaced.rows, nowhere.collect::<Vec<_>>(), "{what}");
    let loose = |e: &&[usize; 2]| layout == "table" || from[e[0]].is_none() || from[e[1]].is_none();
    assert_eq!(free.unplaced.edges, edges.iter().filter(loose).copied().collect::<Vec<_>>(), "{what}");
    let open = (0..rows.len()).filter(|&row| incomplete(row)).count();
    let coverage = (open > 0).then_some(DrawnCoverage { incomplete_rows: open, stated: None });
    assert_eq!(free.coverage, coverage, "{what}");

    let rebuilt = reconstruct_from_publication(view.drawing().0, &env.0).expect(&what);
    assert_eq!(rebuilt.drawing(), view.drawing(), "{what}");
}

/// Numbers for the small records, the same in every run (xorshift64*).
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as usize % n
    }

    fn row(&mut self) -> Row {
        let linked = self.below(2) == 0;
        match self.below(6) {
            0 | 1 => (linked, "admissible", Some((self.below(3) as i64, self.below(3) as i64))),
            2 => (linked, "admissible", None),
            3 => (linked, "blocked", None),
            4 => (linked, "uncertain", None),
            _ => (linked, "incomplete", None),
        }
    }

    fn shuffled<T>(&mut self, mut items: Vec<T>) -> Vec<T> {
        for i in (1..items.len()).rev() {
            items.swap(i, self.below(i + 1));
        }
        items
    }
}

/// Every order of every set of `pairs`.
fn orders(pairs: &[[usize; 2]]) -> Vec<Vec<[usize; 2]>> {
    let mut all: Vec<Vec<[usize; 2]>> = vec![vec![]];
    let mut last = 0;
    while last < all.len() {
        let longer: Vec<Vec<_>> = pairs
            .iter()
            .filter(|pair| !all[last].contains(pair))
            .map(|&pair| all[last].iter().copied().chain([pair]).collect())
            .collect();
        all.extend(longer);
        last += 1;
    }
    all
}

/// A drawing holds each row and each edge of its record exactly once. All records of up to two rows are tried, with
/// every status, placed or not, linked or not, and every set of edges in every order; of three to six rows, trees and
/// records with any edges, some of them twice, as the dice give them.
#[test]
fn every_row_and_every_edge_of_a_small_record_is_held_exactly_once() {
    let env = display_env();
    let mut cases: Vec<(&str, Vec<Row>, Vec<[usize; 2]>)> = Vec::new();
    let states = [("admissible", Some((0, 0))), ("admissible", Some((2, 1))), ("admissible", None)];
    let states = states.into_iter().chain(["blocked", "uncertain", "incomplete"].map(|status| (status, None)));
    let states: Vec<Row> = states.flat_map(|(status, at)| [(true, status, at), (false, status, at)]).collect();
    let mut records = vec![vec![]];
    records.extend(states.iter().map(|&a| vec![a]));
    records.extend(states.iter().flat_map(|&a| states.iter().map(move |&b| vec![a, b])));
    for rows in records {
        let pairs: Vec<_> = (0..rows.len()).flat_map(|a| (0..rows.len()).map(move |b| [a, b])).collect();
        for edges in orders(&pairs) {
            for layout in ["xy", "table", "caps"] {
                if layout != "caps" || rows.iter().all(|row| row.0) {
                    cases.push((layout, rows.clone(), edges.clone()));
                }
            }
        }
    }
    let small = cases.len();
    let mut dice = Dice(0x600C_E11);
    for i in 0..6000 {
        let count = 3 + dice.below(4);
        let layout = ["xy", "xy", "xy", "xy", "table", "caps"][i % 6];
        let mut rows: Vec<Row> = (0..count).map(|_| dice.row()).collect();
        if layout == "caps" {
            rows.iter_mut().for_each(|row| row.0 = true);
        }
        let edges = if i % 2 == 0 {
            (1..count).map(|child| [dice.below(child), child]).collect()
        } else {
            (0..dice.below(3 * count)).map(|_| [dice.below(count), dice.below(count)]).collect()
        };
        cases.push((layout, rows, dice.shuffled(edges)));
    }
    println!("{small} of up to two rows, {} in all", cases.len());
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    std::thread::scope(|scope| {
        for part in cases.chunks(cases.len().div_ceil(threads)) {
            let env = &env;
            scope.spawn(move || {
                part.iter().for_each(|(layout, rows, edges)| assert_holds_the_record(env, layout, rows, edges))
            });
        }
    });
}

#[test]
fn puzzle_layout_fits_publishes_reconstructs_and_picks_rows() {
    let (ctx, base) = display_env();
    let rec = record_value(
        Value::int(1),
        "puzzle",
        "piece",
        "",
        "",
        "",
        "",
        "label",
        "piece",
        "status",
        vec![],
        vec![],
        vec![],
        vec![
            Value::record(vec![
                ("label", Value::text("piece 42")),
                ("mark", Value::text("piece")),
                ("piece", Value::int(42)),
                ("status", Value::text("admissible")),
            ]),
            Value::record(vec![
                ("label", Value::text("stop A")),
                ("mark", Value::text("stop")),
                ("piece", Value::int(115)),
                ("status", Value::text("admissible")),
            ]),
            Value::record(vec![
                ("label", Value::text("goal")),
                ("mark", Value::text("end")),
                ("piece", Value::int(42)),
                ("status", Value::text("admissible")),
            ]),
        ],
        vec![Value::list(vec![Value::int(0), Value::int(1)]), Value::list(vec![Value::int(1), Value::int(2)])],
    );
    let resolved = resolve_ok(&rec);
    let vp = Viewport::new(1200, 800, 24).unwrap();
    let fitted = fit(&resolved, vp).expect("fit puzzle");
    assert_eq!(fitted.marks().len(), 3);
    assert_eq!(fitted.edges().len(), 2);
    assert_eq!(fitted.table_rows().len(), 3);

    let origin = SourceOrigin::missing(sha256_hex(b"puzzle-layout-test"), "synthetic").unwrap();
    let pub_view = build_publication(ViewId(1), &base, &ctx, &resolved, fitted, &origin, &PublicationInputs::default())
        .expect("build puzzle publication");
    let rebuilt = reconstruct_from_publication(pub_view.drawing().0, &ctx).expect("reconstruct puzzle");
    assert_eq!(rebuilt.validated().digest, pub_view.validated().digest);

    let stamp = stamp_for(&pub_view, (1200, 800));
    let HitResult::Hits(hits) =
        hit_test(&pub_view, &stamp, &stamp, &PixelPoint::from_px(600, 650), &ExactNumber::from_i64(0))
    else {
        panic!("expected table hit on puzzle layout");
    };
    let SelectionOutcome::Selected(sel) = resolve_selection(&pub_view, &hits[0], &stamp, None) else {
        panic!("expected selection");
    };
    assert_eq!(sel.target, SelectionTarget::PuzzleObject(ObjectId::Piece(42)));
}
