//! V1-05 test suite: exact layout, scale encoding, 20x30 CapSheet parity with CapMap.cs / cap-layout.json,
//! publication construction and `c600-display` validation, hit testing with overlapping marks, stale pick refusal
//! across all bindings/generations/device recovery, and the five headless publication examples.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use c600_digest::sha256_hex;
use c600_display::pick::PickBinding;
use c600_display::plan::{InstanceId, MapId, ObjectId, PlanId, Primitive, RevisionRef, SourceLink, ViewId};
use c600_display::produce::{fixture_context, revision as full_revision, GeometryInput};
use c600_display::validate::{validate as validate_display, Context, LimitProfile, Shown};
use c600_kernel::json::{self, Value as JsonValue};
use c600_kernel::Kernel;
use c600_run::value::{parse_integer, parse_ratio, q5_of, Ratio, Value};
use c600_shell_host::panels::layout::{
    clip_segment_exact, encode_scale, exact_to_f32, fit, fit_clipped, CapSheet, EncodedInk, EncodedRadius, ExactRect,
    FitBounds, Viewport, CAP_COLS, CAP_COUNT, CAP_ROWS,
};
use c600_shell_host::panels::pick::{
    hit_test, resolve_selection, HitResult, PickStamp, SelectionOutcome, SelectionTarget,
};
use c600_shell_host::panels::publication::{
    build_publication, PublicationInputs, SourceOrigin, ViewPublication, VIEW_MAP_ID, VIEW_PLAN_ID,
};
use c600_shell_host::panels::record::{
    decode, resolve_columns, validate, ExactNumber, RefusalKind, ResolvedColumns, ResolvedLink, SubjectBounds,
    MAX_PUBLICATION_BYTES,
};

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
    let ctx = fixture_context(&geometry, LimitProfile::uniform("view-test/1", 1 << 30));
    (ctx, base)
}

#[allow(clippy::too_many_arguments)]
fn make_record(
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
        ("v", Value::int(1)),
        ("value", Value::text(value)),
        ("x", Value::text(x)),
        ("y", Value::text(y)),
    ])
}

fn resolve_ok(value: &Value) -> ResolvedColumns {
    let raw = decode(value).expect("decode");
    let validated = validate(raw, &SubjectBounds::default()).expect("validate");
    resolve_columns(&validated).expect("resolve")
}

fn rat(n: &str, d: &str) -> Value {
    let (n, d) = parse_ratio(n, d).expect("valid ratio");
    Value::Rat(Arc::new(Ratio::new(n, d)))
}

fn q5(a: i64, b: i64, d: i64) -> Value {
    q5_of(&Value::int(a), &Value::int(b), &Value::int(d)).expect("valid Q5")
}

fn stamp_for(view: &ViewPublication, viewport: (u32, u32)) -> PickStamp {
    let binding = PickBinding {
        device_epoch: 1,
        surface: 1,
        surface_generation: 1,
        view: ViewId(1),
        view_generation: 1,
        publication_generation: 1,
        camera: 1,
        viewport,
        visibility: 1,
        interaction: 1,
        dependencies: view.validated.dependencies.clone(),
    };
    PickStamp::from_binding(view, &binding)
}

/// First test required by V1-05: adjacent large integers (`10^40` and `10^40 + 1`, indistinguishable in binary64)
/// retain distinct exact inspection values, distinct threshold buckets, and distinct normalized coordinates.
#[test]
fn adjacent_large_integers_keep_distinct_values() {
    let lo_str = format!("1{}", "0".repeat(40));
    let hi_str = format!("1{}1", "0".repeat(39));
    // Prove binary64 loses their distinction!
    let lo_f64: f64 = lo_str.parse().unwrap();
    let hi_f64: f64 = hi_str.parse().unwrap();
    assert_eq!(lo_f64, hi_f64, "binary64 collapses 10^40 and 10^40 + 1");

    let lo = Value::int(parse_integer(&lo_str).unwrap());
    let hi = Value::int(parse_integer(&hi_str).unwrap());
    let rec = make_record(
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

    // Distinct buckets despite float collision.
    assert_eq!(fitted.marks[0].encoding.ink, EncodedInk::Bucket { index: 0, token: "text.dim".into() });
    assert_eq!(fitted.marks[1].encoding.ink, EncodedInk::Bucket { index: 1, token: "accent.strong".into() });
    // Distinct normalized coordinates (span = 1, so lo at x=0.1, hi at x=0.9!).
    let p0 = fitted.marks[0].position.unwrap();
    let p1 = fitted.marks[1].position.unwrap();
    assert!((p0[0] - 0.1).abs() < 1e-6, "p0={p0:?}");
    assert!((p1[0] - 0.9).abs() < 1e-6, "p1={p1:?}");
    assert!(p1[1] > p0[1], "y increases upwards");

    // Exact inspection preserves full unrounded decimal text.
    let (ctx, base) = display_env();
    let origin = SourceOrigin::missing(sha256_hex(b"large-int-test"), "synthetic test");
    let pub_view =
        build_publication(ViewId(1), &base, &ctx, &resolved, fitted, &origin, &PublicationInputs::default()).unwrap();
    assert_eq!(pub_view.inspections[0].exact_fields[0].1.inspection_text().as_deref(), Some(lo_str.as_str()));
    assert_eq!(pub_view.inspections[1].exact_fields[0].1.inspection_text().as_deref(), Some(hi_str.as_str()));
}

/// Second test required by V1-05: cap 600 is refused at validation, CapSheet lookup, and publication build.
#[test]
fn cap_600_is_refused() {
    assert_eq!(CapSheet::shipped().of(599).is_some(), true);
    assert_eq!(CapSheet::shipped().of(600), None);

    let bad = make_record(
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
    let err = validate(decode(&bad).unwrap(), &SubjectBounds::default()).unwrap_err();
    assert_eq!(err.kind, RefusalKind::InvalidLink);

    // Even in xy layout with kind="cap", cap 600 is refused both at validate and in build_publication.
    let valid_xy = make_record(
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
        vec![Value::record(vec![("cap", Value::int(0)), ("x", Value::int(0)), ("y", Value::int(0))])],
        vec![],
    );
    let mut tampered = resolve_ok(&valid_xy);
    let fitted = fit(&tampered, Viewport::new(800, 600, 20).unwrap()).unwrap();
    tampered.rows[0].link = Some(ResolvedLink::Cap(600));
    let (ctx, base) = display_env();
    let origin = SourceOrigin::missing(sha256_hex(b"cap600"), "synthetic");
    let err = build_publication(ViewId(1), &base, &ctx, &tampered, fitted, &origin, &PublicationInputs::default())
        .unwrap_err();
    assert_eq!(err.kind, RefusalKind::InvalidLink);
}

/// Proves byte-for-byte / cell-for-cell equality on ALL 600 cells between `CapSheet` and `CapMap.cs` /
/// `tools/looklab/data/samples/jumble/cap-layout.json`, including cyclic column wrap and fixed-bounds subset holes.
#[test]
fn cap_sheet_matches_cap_layout_json_on_all_600_cells() {
    let bytes = std::fs::read(repo().join("tools/looklab/data/samples/jumble/cap-layout.json")).unwrap();
    let parsed = CapSheet::from_json(&bytes).expect("parse cap-layout.json");
    let shipped = CapSheet::shipped();
    assert_eq!(*shipped, parsed);

    let doc = json::parse(&bytes).unwrap();
    let json_rows = doc.get("rows").and_then(JsonValue::as_array).unwrap();
    let json_pos = doc.get("position").and_then(JsonValue::as_array).unwrap();
    assert_eq!(json_rows.len(), CAP_ROWS);
    assert_eq!(json_pos.len(), CAP_COUNT);

    for r in 0..CAP_ROWS {
        let row = json_rows[r].as_array().unwrap();
        assert_eq!(row.len(), CAP_COLS);
        for c in 0..CAP_COLS {
            let cap = row[c].as_i64().unwrap() as u32;
            assert_eq!(shipped.at(r, c as isize), Some(cap), "at({r}, {c})");
            assert_eq!(shipped.of(cap), Some((r, c)), "of({cap})");
            // Cyclic column arithmetic from CapMap.cs: ((column % 30) + 30) % 30.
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
        make_record("caps", "cap", "", "", "", "", "", "cap", "", vec![], vec![], vec![], rows, vec![])
    };
    let vp = Viewport::new(900, 600, 30).unwrap();
    let full = fit(&resolve_ok(&make_caps((0..600).collect())), vp).unwrap();
    let sub_ids: Vec<i64> = (0..120).map(|i| i * 5).collect();
    let subset = fit(&resolve_ok(&make_caps(sub_ids.clone())), vp).unwrap();
    assert_eq!(subset.bounds, FitBounds::Caps { rows: 20, cols: 30, present_caps: 120 });
    for (idx, cap) in sub_ids.into_iter().enumerate() {
        assert_eq!(
            subset.marks[idx].position, full.marks[cap as usize].position,
            "cap {cap} keeps its exact sheet position in 120-cap subset"
        );
    }
}

#[test]
fn equal_thresholds_with_rationals_and_q5_bucket_and_radius_encoding() {
    let rec = make_record(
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
            // Below 1/2 -> bucket 0, radius unit 1.
            Value::record(vec![
                ("s", Value::list(vec![rat("49", "100")])),
                ("v", Value::list(vec![rat("49", "100")])),
                ("x", Value::int(0)),
                ("y", Value::int(0)),
            ]),
            // Equal to Rat(1/2) represented as Q5(1, 0, 2) -> bucket 1, radius unit 2.
            Value::record(vec![
                ("s", Value::list(vec![q5(1, 0, 2)])),
                ("v", Value::list(vec![q5(1, 0, 2)])),
                ("x", Value::int(1)),
                ("y", Value::int(1)),
            ]),
            // Equal to Q5(1, 1, 2) represented as Q5(3, 3, 6) -> bucket 2, radius unit 4.
            Value::record(vec![
                ("s", Value::list(vec![q5(3, 3, 6)])),
                ("v", Value::list(vec![q5(3, 3, 6)])),
                ("x", Value::int(2)),
                ("y", Value::int(2)),
            ]),
            // Missing values stay missing (no bucket, no radius unit).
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
    let enc = encode_scale(&resolved);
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

    // 1. Empty data gives empty host state.
    let empty_rec = make_record("xy", "none", "x", "y", "", "", "", "", "", vec![], vec![], vec![], vec![], vec![]);
    let fitted = fit(&resolve_ok(&empty_rec), vp).unwrap();
    assert!(fitted.empty);
    assert_eq!(fitted.bounds, FitBounds::Empty);
    assert!(fitted.marks.is_empty());

    // 2. Singleton sits at exact centre (0.5, 0.5).
    let single = make_record(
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
    assert!(!fitted.empty);
    assert_eq!(fitted.marks[0].position, Some([0.5, 0.5]));
    assert!(matches!(fitted.bounds, FitBounds::Xy { singleton: true, constant_x: true, constant_y: true, .. }));

    // 3. Negative axes with equal scale and y upwards.
    let neg = make_record(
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
    let p0 = fitted.marks[0].position.unwrap();
    let p1 = fitted.marks[1].position.unwrap();
    // dx = 90, dy = 45; iw = 900, ih = 400 -> y-limited (scale = 400/45 = 80/9 px/unit).
    let px_dx = (p1[0] - p0[0]) * 1000.0;
    let px_dy = (p1[1] - p0[1]) * 500.0;
    assert!((px_dx / 90.0 - px_dy / 45.0).abs() < 1e-4, "equal scale: px_dx={px_dx}, px_dy={px_dy}");
    assert!(p1[1] > p0[1], "y points upwards");
    assert!((p0[1] - 0.1).abs() < 1e-5 && (p1[1] - 0.9).abs() < 1e-5);

    // 4. Constant x axis -> x centred at 0.5, y spans [0.1, 0.9].
    let const_x = make_record(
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
    assert_eq!(fitted.marks[0].position, Some([0.5, 0.1]));
    assert_eq!(fitted.marks[1].position, Some([0.5, 0.9]));

    // 5. Constant y axis -> y centred at 0.5, x spans [0.05, 0.95].
    let const_y = make_record(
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
    assert_eq!(fitted.marks[0].position, Some([0.05, 0.5]));
    assert_eq!(fitted.marks[1].position, Some([0.95, 0.5]));

    // 6. Non-finite binary32 conversion is refused.
    let huge = Value::int(parse_integer(&format!("1{}", "0".repeat(45))).unwrap());
    let err = exact_to_f32(&huge, "x").unwrap_err();
    assert_eq!(err.kind, RefusalKind::NonFiniteCoordinate);
}

#[test]
fn edges_clipped_at_the_border() {
    let rect = ExactRect { min_x: rat("1", "4"), max_x: rat("3", "4"), min_y: rat("1", "4"), max_y: rat("3", "4") };

    // Diagonal from (0, 0) to (1, 1) clips exactly to (1/4, 1/4) -> (3/4, 3/4).
    let (s, e, clipped) =
        clip_segment_exact((&Value::int(0), &Value::int(0)), (&Value::int(1), &Value::int(1)), &rect).unwrap();
    assert!(clipped);
    assert_eq!(
        ExactNumber::from_value(&s[0], "x", None).unwrap(),
        ExactNumber::from_value(&rat("1", "4"), "x", None).unwrap()
    );
    assert_eq!(
        ExactNumber::from_value(&s[1], "y", None).unwrap(),
        ExactNumber::from_value(&rat("1", "4"), "y", None).unwrap()
    );
    assert_eq!(
        ExactNumber::from_value(&e[0], "x", None).unwrap(),
        ExactNumber::from_value(&rat("3", "4"), "x", None).unwrap()
    );
    assert_eq!(
        ExactNumber::from_value(&e[1], "y", None).unwrap(),
        ExactNumber::from_value(&rat("3", "4"), "y", None).unwrap()
    );

    // Segment completely outside is dropped.
    assert!(clip_segment_exact((&Value::int(0), &Value::int(0)), (&rat("1", "8"), &rat("1", "8")), &rect).is_none());

    // Segment completely inside is kept unclipped.
    let (_, _, clipped) =
        clip_segment_exact((&rat("1", "3"), &rat("1", "3")), (&rat("2", "3"), &rat("2", "3")), &rect).unwrap();
    assert!(!clipped);

    // End-to-end `fit_clipped` clips edges at the border.
    let rec = make_record(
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
            Value::record(vec![("x", Value::int(10)), ("y", Value::int(10))]),
            Value::record(vec![("x", Value::int(0)), ("y", Value::int(1))]),
        ],
        vec![Value::list(vec![Value::int(0), Value::int(1)]), Value::list(vec![Value::int(0), Value::int(2)])],
    );
    let resolved = resolve_ok(&rec);
    let fitted = fit_clipped(&resolved, Viewport::new(1000, 1000, 100).unwrap(), &rect).unwrap();
    // Edge 0->1 crosses [0.25, 0.75]^2; edge 0->2 stays at x=0.1 outside [0.25, 0.75] and is dropped.
    assert_eq!(fitted.edges.len(), 1);
    assert!(fitted.edges[0].clipped);
    assert!((fitted.edges[0].start[0] - 0.25).abs() < 1e-6);
    assert!((fitted.edges[0].end[0] - 0.75).abs() < 1e-6);
}

#[test]
fn two_occurrences_of_one_object_and_overlapping_marks_all_reachable() {
    let rec = make_record(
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
    assert_eq!(fitted.marks[0].position, Some([0.5, 0.5]));
    assert_eq!(fitted.marks[1].position, Some([0.5, 0.5]));

    let (ctx, base) = display_env();
    let origin = SourceOrigin::missing(sha256_hex(b"dup-piece"), "synthetic");
    let pub_view =
        build_publication(ViewId(1), &base, &ctx, &resolved, fitted, &origin, &PublicationInputs::default()).unwrap();

    // Two distinct InstanceIds and SourceMap entries, both referencing Piece(42).
    let plan = &pub_view.publication.plans[0];
    let map = &pub_view.publication.maps[0];
    assert_eq!(plan.instances.len(), 2);
    assert_eq!(plan.instances[0].instance, InstanceId(1));
    assert_eq!(plan.instances[1].instance, InstanceId(2));
    assert_eq!(plan.instances[0].object, ObjectId::Piece(42));
    assert_eq!(plan.instances[1].object, ObjectId::Piece(42));
    assert_eq!(map.entries.len(), 2);
    assert_eq!(map.entries[&InstanceId(1)].object, ObjectId::Piece(42));
    assert_eq!(map.entries[&InstanceId(2)].object, ObjectId::Piece(42));

    // Hit test at the shared centre returns BOTH overlapping marks, deterministically ordered.
    let stamp = stamp_for(&pub_view, (800, 600));
    let HitResult::Hits(hits) = hit_test(&pub_view, &stamp, &stamp, (0.5, 0.5), 0.01) else {
        panic!("expected overlapping hits");
    };
    assert_eq!(hits.len(), 2);
    assert_eq!((hits[0].row, hits[0].instance), (0, Some(InstanceId(1))));
    assert_eq!((hits[1].row, hits[1].instance), (1, Some(InstanceId(2))));

    // Both occurrences resolve cleanly to Piece(42) with their distinct exact inspection records.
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
    let rec = make_record(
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
    let vp = Viewport::new(900, 600, 30).unwrap();
    let fitted = fit(&resolved, vp).unwrap();
    let pos = fitted.marks[0].position.unwrap();
    let (ctx, base) = display_env();
    let pub_view =
        build_publication(ViewId(1), &base, &ctx, &resolved, fitted, &origin, &PublicationInputs::default()).unwrap();

    let stamp = stamp_for(&pub_view, (900, 600));
    let HitResult::Hits(hits) = hit_test(&pub_view, &stamp, &stamp, (pos[0], pos[1]), 0.001) else {
        panic!("expected hit on cap 0");
    };
    let hit = &hits[0];

    // Current stamp + matching source -> selected, source_stale = false.
    let SelectionOutcome::Selected(sel) = resolve_selection(&pub_view, hit, &stamp, Some(&source)) else {
        panic!("expected valid selection");
    };
    assert_eq!(sel.target, SelectionTarget::PuzzleObject(ObjectId::Cap(0)));
    assert!(!sel.source_stale);

    // Source edit while bindings still match -> keeps producing SourceLink, flags source_stale = true (EV3.6).
    let mut edited_source = source.clone();
    edited_source.extend_from_slice(b"# edited\n");
    let SelectionOutcome::Selected(sel_edited) = resolve_selection(&pub_view, hit, &stamp, Some(&edited_source)) else {
        panic!("source edit alone keeps producing version");
    };
    assert!(sel_edited.source_stale);
    assert_eq!(sel_edited.source, sel.source);

    // Mutate every single binding/generation field and assert both hit_test and resolve_selection refuse as Stale.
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
    ];

    for (expected_field, mutate) in mutations {
        let mut stale_current = stamp.clone();
        mutate(&mut stale_current);
        let ht = hit_test(&pub_view, &stamp, &stale_current, (pos[0], pos[1]), 0.001);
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

/// Compares all five headless publication examples from V1-05 against independently constructed expected records,
/// source maps, validation checks, and pick behaviours.
#[test]
fn five_headless_publications_match_independent_expectations() {
    let (ctx, base) = display_env();
    let vp = Viewport::new(800, 600, 40).unwrap();

    // Example 1: 600-cap map using capmap.6cs.
    let cap_src = fixture_bytes("capmap.6cs");
    let cap_origin = SourceOrigin::from_source(&cap_src, "capmap", "draw").unwrap();
    assert!(matches!(cap_origin.link, SourceLink::Range { start, end, .. } if end > start));
    let cap_rows: Vec<Value> = (0..600i64)
        .map(|i| {
            Value::record(vec![
                ("N_c", Value::list(vec![Value::int(i % 6)])),
                ("cap", Value::int(i)),
                ("status", Value::text("admissible")),
            ])
        })
        .collect();
    let cap_rec = make_record(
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
    assert_eq!(cap_pub.publication.plans[0].dimension, 4);
    assert_eq!(cap_pub.publication.plans[0].instances.len(), 600);
    assert_eq!(cap_pub.publication.maps[0].entries.len(), 600);
    assert_eq!(cap_pub.publication.nodes.len(), 1);
    assert!(cap_pub.publication.nodes.iter().all(|n| n.claims.is_empty() && n.commands.is_empty()));
    assert!(matches!(cap_pub.publication.plans[0].primitives.as_slice(), [Primitive::Layout(_)]));

    // Example 2: Heightmap xy scatter using heightmap.6cs (kind = "none", no fabricated puzzle IDs).
    let hm_src = fixture_bytes("heightmap.6cs");
    let hm_origin = SourceOrigin::from_source(&hm_src, "heightmap", "draw").unwrap();
    let hm_rec = make_record(
        "xy",
        "none",
        "left",
        "right",
        "left",
        "count",
        "count",
        "",
        "",
        vec![Value::int(2), Value::int(4), Value::int(6)],
        vec!["tint.jumble.height.2", "tint.jumble.height.4", "tint.jumble.height.6", "tint.jumble.height.above"],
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
    assert!(hm_pub.publication.plans[0].instances.is_empty(), "kind=none never fabricates puzzle IDs");
    assert_eq!(hm_pub.publication.nodes.len(), 1 + 2, "root container + 2 program row nodes");

    // Example 3: Two-input comparison declaring both digests and subtraction direction, keeping missing rows missing.
    let cmp_rec = make_record(
        "xy",
        "cap",
        "cap",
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
                ("status", Value::text("admissible")),
            ]),
            Value::record(vec![
                ("cap", Value::int(11)),
                ("delta", Value::list(vec![])),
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
    assert_eq!(cmp_pub.inspections[0].encoding.ink, EncodedInk::Bucket { index: 0, token: "text.dim".into() });
    assert_eq!(cmp_pub.inspections[1].encoding.ink, EncodedInk::Missing);
    assert_eq!(cmp_pub.validated.dependencies.get("input:direction").map(String::as_str), Some("b-a"));
    // Row 1 had missing y (`delta = []`), so only row 0 has a placed instance while row 1 stays a program node.
    assert_eq!(cmp_pub.publication.plans[0].instances.len(), 1);
    assert_eq!(cmp_pub.inspections[1].instance, None);
    assert!(cmp_pub.inspections[1].node.is_some());

    // Example 4: Partial step series joining consecutive covered rows only; picking a step moves read-only cursor.
    let series_rec = make_record(
        "xy",
        "step",
        "step",
        "phi",
        "phi",
        "",
        "",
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
    let step1_pos = series_fitted.marks[1].position.unwrap();
    assert_eq!(series_fitted.marks[2].position, None, "uncovered step stays missing");
    assert_eq!(series_fitted.edges.len(), 1, "only consecutive covered rows 0->1 are joined");
    let series_pub =
        build_publication(ViewId(1), &base, &ctx, &series_resolved, series_fitted, &hm_origin, &series_inputs).unwrap();
    assert!(series_pub.publication.plans[0].instances.is_empty(), "abstract steps never fabricate puzzle IDs");
    let series_stamp = stamp_for(&series_pub, (800, 600));
    let HitResult::Hits(hits) = hit_test(&series_pub, &series_stamp, &series_stamp, (step1_pos[0], step1_pos[1]), 0.01)
    else {
        panic!("expected hit on step 1");
    };
    let SelectionOutcome::Selected(sel) = resolve_selection(&series_pub, &hits[0], &series_stamp, None) else {
        panic!("expected step selection");
    };
    assert_eq!(sel.target, SelectionTarget::ReadOnlyStepCursor { step: 1 });

    // Example 5: Table preserving solver-chosen order with canonical ID ties (no host ranking criterion).
    let table_rec = make_record(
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
    assert_eq!(table_fitted.table_rows.len(), 3);
    assert_eq!(
        table_fitted.table_rows.iter().map(|r| r.link).collect::<Vec<_>>(),
        vec![Some(ResolvedLink::Piece(3)), Some(ResolvedLink::Piece(12)), Some(ResolvedLink::Piece(1)),],
        "host preserves exact solver-supplied order with canonical ID tie-break"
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
    assert_eq!(table_pub.publication.plans[0].instances.len(), 3);
    assert_eq!(table_pub.publication.plans[0].plan, VIEW_PLAN_ID);
    assert_eq!(table_pub.publication.maps[0].map, VIEW_MAP_ID);

    // Every one of the five publications validates cleanly against c600-display and contains only Shown::Program.
    for p in [&cap_pub, &hm_pub, &cmp_pub, &series_pub, &table_pub] {
        let revalidated = validate_display(&p.publication, &ctx).expect("c600-display validation");
        assert_eq!(revalidated.digest, p.validated.digest);
        assert!(revalidated.output_bytes <= MAX_PUBLICATION_BYTES);
        for node in &revalidated.nodes {
            assert!(node.content.iter().all(|c| matches!(c, Shown::Program(_))));
        }
    }
}

/// Checks the 4 MiB canonical expanded publication ceiling (`MAX_PUBLICATION_BYTES`) exactly at and one byte above.
#[test]
fn canonical_publication_bytes_ceiling_is_enforced() {
    let (ctx, base) = display_env();
    let vp = Viewport::new(800, 600, 40).unwrap();
    let rec = make_record(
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
    let build_with_src_len = |len: usize| {
        let src = vec![b'a'; len];
        let digest = sha256_hex(&src);
        let origin = SourceOrigin {
            link: SourceLink::Range { digest: digest.clone(), start: 0, end: 1 },
            sources: BTreeMap::from([(digest, Arc::new(src))]),
        };
        build_publication(
            ViewId(1),
            &base,
            &ctx,
            &resolved,
            fit(&resolved, vp).unwrap(),
            &origin,
            &PublicationInputs::default(),
        )
    };
    // Probe with a 1,000,000-byte source (7 digits in canonical metadata, same digit count as ~4,190,000).
    let probe = build_with_src_len(1_000_000).unwrap();
    let overhead = probe.validated.output_bytes - 1_000_000;
    let exact_src_len = (MAX_PUBLICATION_BYTES - overhead) as usize;
    let at_limit = build_with_src_len(exact_src_len).expect("exactly at 4 MiB passes");
    assert_eq!(at_limit.validated.output_bytes, MAX_PUBLICATION_BYTES);

    let err = build_with_src_len(exact_src_len + 1).unwrap_err();
    assert_eq!(err.kind, RefusalKind::LimitExceeded);
    assert_eq!(
        err.limit.as_ref().map(|l| (l.name, l.actual, l.max)),
        Some(("canonical_publication_bytes", MAX_PUBLICATION_BYTES + 1, MAX_PUBLICATION_BYTES))
    );
}

/// Exercises the largest allowed record (4,096 linked piece rows, 8,192 edges, 4,096 labels totalling 128 KiB) end to
/// end from `decode` through `build_publication`, printing timings when run with `--nocapture`.
#[test]
fn timing_600_caps_and_largest_allowed_record() {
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
    let cap_val = make_record(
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
    let val = validate(raw, &SubjectBounds::default()).unwrap();
    let res = resolve_columns(&val).unwrap();
    let fit_v = fit(&res, vp).unwrap();
    let pub_v =
        build_publication(ViewId(1), &base, &ctx, &res, fit_v, &cap_origin, &PublicationInputs::default()).unwrap();
    let cap_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let cap_canonical = res.canonical_bytes.len();
    let cap_pub_bytes = pub_v.validated.output_bytes;

    // 2. Largest allowed record: 4,096 rows, 8,192 edges, 4,096 labels (32 bytes each = exact 128 KiB total).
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
    let max_val = make_record(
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
    let val_m = validate(raw_m, &SubjectBounds::default()).unwrap();
    let res_m = resolve_columns(&val_m).unwrap();
    let fit_m = fit(&res_m, vp).unwrap();
    let pub_m =
        build_publication(ViewId(1), &base, &ctx, &res_m, fit_m, &cap_origin, &PublicationInputs::default()).unwrap();
    let max_ms = t1.elapsed().as_secs_f64() * 1000.0;
    let max_canonical = res_m.canonical_bytes.len();
    let max_pub_bytes = pub_m.validated.output_bytes;

    println!(
        "TIMING 600_caps: {:.2} ms (canonical={} B, pub={} B) | max_record(4096r,8192e,128KiB lbl): {:.2} ms (canonical={} B, pub={} B)",
        cap_ms, cap_canonical, cap_pub_bytes, max_ms, max_canonical, max_pub_bytes
    );
    assert_eq!(pub_v.publication.plans[0].instances.len(), 600);
    assert_eq!(pub_m.publication.plans[0].instances.len(), 4096);
}
