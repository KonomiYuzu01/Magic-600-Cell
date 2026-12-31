//! GLSL stages (RPI.68; owner, 31 December 2026): what a text means on the binary32 CPU reference, against the same
//! sum written here, and that the text goes the way of every stage: the checker's costs, the binding and the one
//! generator. No device runs here.

use std::collections::BTreeMap;

use c600_check::{admit_stage, CheckedStage, StageLimits};
use c600_display::stage::take_up;
use c600_ir::StageOp;
use c600_render::stage::{bind, evaluate, generate, Coverage, Evaluation, Inputs};

fn limits() -> StageLimits {
    let mut weights: BTreeMap<String, u64> = StageOp::ALL.iter().map(|op| (op.name().to_string(), 1)).collect();
    for name in ["approx_add", "approx_less", "approx_and", "approx_not", "display_if", "index"] {
        weights.insert(name.into(), 1);
    }
    StageLimits { tier: 3, weights, max_ops: 4096, max_overdraw: 8, max_loop_count: 1024, max_loop_depth: 3 }
}

fn admit(source: &str) -> (Option<CheckedStage>, String) {
    let file = c600_syntax::parse(source.as_bytes());
    assert!(file.diagnostics.is_empty(), "{source}\n{:#?}", file.diagnostics);
    let lowered = c600_syntax::lower(std::slice::from_ref(&file)).unwrap_or_else(|e| panic!("{source}\n{e}"));
    let admission = admit_stage(&lowered.program, "s", "main", &limits()).unwrap_or_else(|e| panic!("{source}\n{e}"));
    let said = format!("{:#?}", admission.diagnostics);
    if !admission.diagnostics.is_empty() {
        return (None, said);
    }
    take_up(&admission).unwrap_or_else(|e| panic!("{e:#?}"));
    (admission.stage, said)
}

fn stage(kind: &str, ops: u64, body: &str) -> CheckedStage {
    let source = format!("edition \"6cs-1\";\nstage {kind} s ops {ops} overdraw 1 glsl;\n{body}\n");
    let (stage, said) = admit(&source);
    stage.unwrap_or_else(|| panic!("{source}\n{said}"))
}

fn run(stage: &CheckedStage, inputs: &Inputs) -> Evaluation {
    generate(stage).unwrap_or_else(|e| panic!("{e:#?}"));
    let binding = bind(stage).unwrap_or_else(|e| panic!("{e:#?}"));
    evaluate(stage, &binding, inputs, &[]).unwrap_or_else(|e| panic!("{e}"))
}

fn at(x: f32, y: f32, z: f32) -> Inputs {
    Inputs { x, y, z, w: 0.75, t: 2.5, class: 3.0, shade: 0.25 }
}

/// Runs a colour stage at one place.
fn colour(body: &str, x: f32, y: f32, z: f32) -> [f32; 3] {
    let out = run(&stage("fragment", 4096, body), &at(x, y, z));
    assert_eq!(out.coverage, Coverage::Point, "{body} at {x} {y} {z}");
    out.value
}

/// The value of an expression in `x`, `y`, `z`, `p`, `t`, `class` and `shade`.
fn value(e: &str, x: f32, y: f32, z: f32) -> f32 {
    let body = format!(
        "vec3 main(vec3 p, float class, float shade, float t) {{ float x = p.x, y = p.y, z = p.z; \
         return vec3({e}, x * 0.0 + class * 0.0 + shade * 0.0 + t * 0.0 + y * 0.0, z * 0.0); }}"
    );
    colour(&body, x, y, z)[0]
}

const PLACES: [(f32, f32, f32); 7] = [
    (0.3, -0.7, 1.9),
    (-2.25, 3.5, 0.125),
    (17.5, 0.01, -4.0),
    (-0.999, -0.999, 0.5),
    (1.0, 1.0, 1.0),
    (0.0, 2.0, -1.0),
    (-3.0, -0.25, 6.75),
];

#[track_caller]
fn same(e: &str, f: impl Fn(f32, f32, f32) -> f32) {
    for (x, y, z) in PLACES {
        let (got, want) = (value(e, x, y, z), f(x, y, z));
        assert!(got == want, "{e} at {x} {y} {z}: {got} and {want}");
    }
}

#[track_caller]
fn near(e: &str, error: f32, f: impl Fn(f64, f64, f64) -> f64) {
    for (x, y, z) in PLACES {
        let got = value(e, x, y, z);
        let want = f(f64::from(x), f64::from(y), f64::from(z)) as f32;
        assert!((got - want).abs() <= error, "{e} at {x} {y} {z}: {got} and {want}");
    }
}

#[test]
fn numbers_and_operators_mean_what_they_mean_in_glsl() {
    same("x + y * z - 0.1", |x, y, z| x + y * z - 0.1);
    same("x - (y - z)", |x, y, z| x - (y - z));
    same("x - y - z", |x, y, z| x - y - z);
    same("-x * -(y)", |x, y, _| -x * -y);
    same("x / 3.0", |x, _, _| x / 3.0);
    same("1e-3 * x + .5", |x, _, _| 1e-3 * x + 0.5);
    same("x * 2. + 1.5f", |x, _, _| x * 2.0 + 1.5);
    // An `int` becomes a `float`; two of them divide as whole numbers.
    same("x * 2 + 7 / 2 + 7 % 4", |x, _, _| x * 2.0 + 3.0 + 3.0);
    same("float(3) * x", |x, _, _| 3.0 * x);
    same("class + shade * x + t", |x, _, _| 3.0 + 0.25 * x + 2.5);
}

#[test]
fn comparisons_and_truth_values_choose() {
    let pick = |c: bool| if c { 1.0 } else { 0.0 };
    same("x < y ? 1.0 : 0.0", |x, y, _| pick(x < y));
    same("x > y ? 1.0 : 0.0", |x, y, _| pick(x > y));
    same("x <= y ? 1.0 : 0.0", |x, y, _| pick(x <= y));
    same("x >= y ? 1.0 : 0.0", |x, y, _| pick(x >= y));
    same("x == y ? 1.0 : 0.0", |x, y, _| pick(x == y));
    same("x != y ? 1.0 : 0.0", |x, y, _| pick(x != y));
    same("x < y && y < z ? 1.0 : 0.0", |x, y, z| pick(x < y && y < z));
    same("x < y || y < z ? 1.0 : 0.0", |x, y, z| pick(x < y || y < z));
    same("x < y ^^ y < z ? 1.0 : 0.0", |x, y, z| pick((x < y) != (y < z)));
    same("(x < y) == (y < z) ? 1.0 : 0.0", |x, y, z| pick((x < y) == (y < z)));
    same("!(x < 0.0) ? x : -x", |x, _, _| x.abs());
    same("float(x < 0.0) + float(true)", |x, _, _| pick(x < 0.0) + 1.0);
    same("bool(x) ? 1.0 : 0.0", |x, _, _| pick(x != 0.0));
    same("p == vec3(1.0) ? 1.0 : 0.0", |x, y, z| pick(x == 1.0 && y == 1.0 && z == 1.0));
    same("p.xy != vec2(1.0) ? 1.0 : 0.0", |x, y, _| pick(x != 1.0 || y != 1.0));
}

#[test]
fn the_functions_of_numbers_agree_with_their_sums() {
    same("abs(x)", |x, _, _| x.abs());
    same("sign(x)", |x, _, _| if x == 0.0 { 0.0 } else { x.signum() });
    same("min(x, y)", |x, y, _| x.min(y));
    same("max(x, y)", |x, y, _| x.max(y));
    same("clamp(x, -1.0, 2.0)", |x, _, _| x.clamp(-1.0, 2.0));
    same("step(0.5, x)", |x, _, _| if x < 0.5 { 0.0 } else { 1.0 });
    same("mix(x, y, 0.25)", |x, y, _| x * 0.75 + y * 0.25);
    same("floor(x)", |x, _, _| x.floor());
    same("ceil(x)", |x, _, _| x.ceil());
    same("fract(x)", |x, _, _| x - x.floor());
    same("mod(x, 1.5)", |x, _, _| x - 1.5 * (x / 1.5).floor());
    same("sqrt(abs(x))", |x, _, _| x.abs().sqrt());
    near("smoothstep(-2.0, 3.0, x)", 1e-6, |x, _, _| {
        let t = ((x + 2.0) / 5.0).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    });
    near("sin(x) + cos(y)", 1e-6, |x, y, _| x.sin() + y.cos());
    near("tan(y)", 1e-5, |_, y, _| y.tan());
    near("exp(y)", 1e-4, |_, y, _| y.exp());
    near("exp2(y) + log2(abs(z))", 1e-5, |_, y, z| y.exp2() + z.abs().log2());
    near("log(abs(z)) + inversesqrt(abs(z))", 1e-6, |_, _, z| z.abs().ln() + 1.0 / z.abs().sqrt());
    near("pow(abs(z), 2.2)", 1e-3, |_, _, z| z.abs().powf(2.2));
    near("radians(x) + degrees(y)", 1e-3, |x, y, _| x.to_radians() + y.to_degrees());
    near("atan(y, x)", 2.5e-5, |x, y, _| y.atan2(x));
    near("atan(x)", 2.5e-5, |x, _, _| x.atan());
    near("asin(clamp(x, -1.0, 1.0))", 2.5e-5, |x, _, _| x.clamp(-1.0, 1.0).asin());
    near("acos(clamp(x, -1.0, 1.0))", 2.5e-5, |x, _, _| x.clamp(-1.0, 1.0).acos());
}

#[test]
fn the_borders_of_the_written_functions_hold() {
    for (e, want) in [
        ("floor(x)", -3.0),
        ("floor(x + 0.0000005)", -3.0),
        ("floor(x - 0.0000005)", -4.0),
        ("floor(x * 1000000.0)", -3_000_000.0),
        ("floor(x * 1e9)", -3e9),
        ("ceil(x - 0.0000005)", -3.0),
        ("fract(x)", 0.0),
        ("atan(x * 0.0, 0.0 * x)", 0.0),
        ("pow(x, 2.0)", 0.0),
        ("pow(x * 0.0, 2.0)", 0.0),
        ("pow(-x, 0.0)", 1.0),
        ("max(x, 0.0) == 0.0 ? 7.0 : 8.0", 7.0),
    ] {
        assert_eq!(value(e, -3.0, -0.25, 6.75), want, "{e}");
    }
    // Every quarter turn and every eighth, on both sides of each border.
    for i in 0..720 {
        let a = f64::from(i) / 720.0 * std::f64::consts::TAU - 3.14;
        let (x, y) = (a.cos() as f32, a.sin() as f32);
        let want = f64::from(y).atan2(f64::from(x)) as f32;
        let got = value("atan(y, x)", x, y, 0.0);
        assert!((got - want).abs() < 2.5e-5, "{i}: {got} and {want}");
    }
}

#[test]
fn vectors_and_matrices_keep_the_order_of_glsl() {
    let run = |e: &str| colour(&format!("vec3 main(vec3 p) {{ return {e}; }}"), 2.0, 3.0, 5.0);
    assert_eq!(run("p.zyx"), [5.0, 3.0, 2.0]);
    assert_eq!(run("p.rrg + p.stp"), [4.0, 5.0, 8.0]);
    assert_eq!(run("vec3(p.xy, 1)"), [2.0, 3.0, 1.0]);
    assert_eq!(run("vec3(p[2], p[0], vec4(p, 7.0).w)"), [5.0, 2.0, 7.0]);
    assert_eq!(run("2.0 * p / vec3(1.0, 2.0, 4.0) - 1.0"), [3.0, 2.0, 1.5]);
    // Columns first: the first column is (1, 0, 0).
    let m = "mat3(1.0, 0.0, 0.0,  10.0, 1.0, 0.0,  0.0, 0.0, 1.0)";
    assert_eq!(run(&format!("{m} * p")), [32.0, 3.0, 5.0]);
    assert_eq!(run(&format!("p * {m}")), [2.0, 23.0, 5.0]);
    assert_eq!(run(&format!("transpose({m}) * p")), [2.0, 23.0, 5.0]);
    assert_eq!(run(&format!("({m} * {m}) * p")), [62.0, 3.0, 5.0]);
    assert_eq!(run(&format!("{m}[1]")), [10.0, 1.0, 0.0]);
    assert_eq!(run("mat3(2.0) * p"), [4.0, 6.0, 10.0]);
    assert_eq!(run("mat3(mat2(1.0, 2.0, 3.0, 4.0)) * p"), [11.0, 16.0, 5.0]);
    assert_eq!(run("cross(vec3(1.0, 0.0, 0.0), p)"), [0.0, -5.0, 3.0]);
    assert_eq!(run("reflect(p, vec3(0.0, 1.0, 0.0))"), [2.0, -3.0, 5.0]);
    assert_eq!(run("vec3(dot(p, p), length(p.xx * 0.0 + vec2(3.0, 4.0)), distance(p, p.xyx))"), [38.0, 5.0, 3.0]);
    assert_eq!(run("normalize(vec3(p.x, 0.0, 0.0))"), [1.0, 0.0, 0.0]);
    assert_eq!(run("max(p, 3.0) + mod(p, 2.0)"), [3.0, 4.0, 6.0]);
}

#[test]
fn variables_are_set_part_by_part_and_end_with_their_block() {
    let body = "
const float K = 2.0, L = K * 3.0;
vec3 main(vec3 p) {
    vec3 a = p, b;
    a.xz *= K;             // (4, 3, 10)
    a[1] += L;             // (4, 9, 10)
    a.yx = a.xy;           // (9, 4, 10)
    { float a = 100.0; b.x = a; }
    b.y -= 1.0;
    mat2 m = mat2(1.0);
    m[1].x = 5.0;
    b.xy = m * b.xy;       // 100 + 5 * -1, -1
    b.z++;
    return a + b;
}";
    assert_eq!(colour(body, 2.0, 3.0, 5.0), [104.0, 3.0, 11.0]);
}

#[test]
fn an_if_joins_what_its_branches_set_and_a_return_ends_the_function() {
    let body = "
float side(float x) {
    if (x < 0.0) return -1.0;
    if (x > 2.0) { x = x - 2.0; } else if (x > 1.0) { return 9.0; }
    return x;
}
vec3 main(vec3 p) {
    float a = 1.0, b = 2.0;
    bool low = false;
    if (p.y < 0.0) { a = p.x; low = true; } else { b = p.x; if (p.x > 0.0) b = 5.0; }
    if (low) a += 10.0;
    return vec3(side(p.z), a, b);
}";
    let side = |x: f32| match x {
        x if x < 0.0 => -1.0,
        x if x > 2.0 => x - 2.0,
        x if x > 1.0 => 9.0,
        x => x,
    };
    for (x, y, z) in PLACES {
        let (a, b) = if y < 0.0 { (x + 10.0, 2.0) } else { (1.0, if x > 0.0 { 5.0 } else { x }) };
        assert_eq!(colour(body, x, y, z), [side(z), a, b], "{x} {y} {z}");
    }
}

#[test]
fn a_return_deep_in_blocks_leaves_the_rest_to_the_other_ways() {
    let body = "
float f(float x, float y) {
    float a = 1.0;
    {
        float a = 50.0;
        if (x < 0.0) {
            if (y < 0.0) { return a; }
            a = 60.0;
        } else if (x > 1.0) {
            a = 70.0;
            if (y > 1.0) return a + 1.0;
        }
        x = a;
    }
    a += x;
    if (y > 3.0) return -a;
    return a;
}
vec3 main(vec3 p) { return vec3(f(p.x, p.y)); }";
    let f = |x: f32, y: f32| {
        let inner = match x {
            x if x < 0.0 && y < 0.0 => return 50.0,
            x if x < 0.0 => 60.0,
            x if x > 1.0 && y > 1.0 => return 71.0,
            x if x > 1.0 => 70.0,
            _ => 50.0,
        };
        if y > 3.0 { -(1.0 + inner) } else { 1.0 + inner }
    };
    for x in [-1.0, 0.5, 2.0] {
        for y in [-1.0, 0.5, 2.0, 4.0] {
            assert_eq!(colour(body, x, y, 0.0)[0], f(x, y), "{x} {y}");
        }
    }
}

#[test]
fn a_loop_runs_its_rounds_with_its_counter() {
    let sum = |x: f32| (0..5).fold(0.0f32, |s, i| s * x + i as f32);
    same("x", |x, _, _| x);
    let body = "
vec3 main(vec3 p) {
    float s = 0.0;
    vec2 v = p.xy;
    for (int i = 0; i < 5; ++i) s = s * p.x + float(i);
    for (int i = 6; i > 0; i -= 2) { v = v.yx; v.x += i; }
    float still = 0.0;
    for (int i = 0; i < 0; i++) still = 7.0;
    for (int i = 1; i <= 3; i++) for (int j = 0; j < 2; j++) still += i * 10 + j;
    return vec3(s, v.x, still);
}";
    let (x, y, z) = (0.5, -2.0, 0.0);
    let mut v = (x, y);
    for i in [6.0, 4.0, 2.0] {
        v = (v.1 + i, v.0);
    }
    let still = (1..=3).flat_map(|i| (0..2).map(move |j| (i * 10 + j) as f32)).sum::<f32>();
    assert_eq!(colour(body, x, y, z), [sum(x), v.0, still]);
}

#[test]
fn a_map_takes_its_point_and_can_exclude_a_neighbourhood() {
    let body = "
vec3 main(vec4 p, float t) {
    float away = 2.0 - p.w;
    exclude(away, 0.5);
    return p.xyz / away + t * 0.0;
}";
    let stage = stage("vertex", 64, body);
    let at = |w: f32| run(&stage, &Inputs { x: 1.0, y: 2.0, z: 3.0, w, t: 9.0, ..Inputs::default() });
    assert_eq!(at(1.0), Evaluation { coverage: Coverage::Point, value: [1.0, 2.0, 3.0] });
    assert_eq!(at(1.75).coverage, Coverage::SingularNeighbourhood);
    // It holds also where nothing reads the number that the function around it gives.
    let body = "
float guard(float v) { exclude(v, 0.5); return v; }
vec3 main(vec4 p) { guard(p.w); if (p.x > 0.0) { exclude(p.y, 0.25); } return p.xyz; }";
    let stage = self::stage("vertex", 64, body);
    let at = |x: f32, y: f32, w: f32| run(&stage, &Inputs { x, y, w, ..Inputs::default() }).coverage;
    assert_eq!(at(1.0, 1.0, 1.0), Coverage::Point);
    assert_eq!(at(1.0, 1.0, 0.25), Coverage::SingularNeighbourhood);
    assert_eq!(at(1.0, 0.0, 1.0), Coverage::SingularNeighbourhood);
    assert_eq!(at(-1.0, 0.0, 1.0), Coverage::Point);
}

#[test]
fn a_quotient_by_zero_stops_the_point_only_where_it_is_computed() {
    assert_eq!(
        run(&stage("fragment", 64, "vec3 main(vec3 p) { return vec3(1.0 / p.x); }"), &at(0.0, 1.0, 1.0)).coverage,
        Coverage::Nonfinite
    );
    assert_eq!(value("x == 0.0 ? 4.0 : 1.0 / x", 0.0, 1.0, 1.0), 4.0);
    let body = "vec3 main(vec3 p) { float v = 4.0; if (p.x != 0.0) v = 1.0 / p.x; return vec3(v); }";
    assert_eq!(colour(body, 0.0, 1.0, 1.0), [4.0; 3]);
    // An operation that is read once must not move into a branch or out of it.
    let body = "vec3 main(vec3 p) { float v = 1.0 / p.x; return vec3(p.y > 5.0 ? v : 2.0); }";
    assert_eq!(run(&stage("fragment", 64, body), &at(0.0, 1.0, 1.0)).coverage, Coverage::Nonfinite);
}

/// The least `ops` that admits a stage, which the checker counts.
fn count(kind: &str, body: &str) -> u64 {
    (0..512)
        .find(|n| admit(&format!("edition \"6cs-1\";\nstage {kind} s ops {n} overdraw 1 glsl;\n{body}\n")).0.is_some())
        .expect("a count")
}

#[test]
fn what_is_fixed_or_unread_costs_nothing() {
    assert_eq!(count("fragment", "vec3 main(vec3 p) { return p; }"), 0);
    assert_eq!(count("fragment", "const float K = sin(1.0) * 2.0; vec3 main(vec3 p) { return p * K; }"), 3);
    assert_eq!(count("fragment", "vec3 main(vec3 p) { vec3 unread = sin(p); return mat3(1.0) * p + 0.0; }"), 0);
    assert_eq!(count("fragment", "vec3 main(vec3 p) { float k = p.x * p.y; return vec3(k, k, k); }"), 1);
    // An addition for each round, and one for the counter where a round reads it.
    let looped = |round: &str| {
        let body = format!("vec3 main(vec3 p) {{ float s = p.x; for (int i = 0; i < 4; ++i) {round} return vec3(s); }}");
        count("fragment", &body)
    };
    assert_eq!(looped("s += p.y;"), 4);
    assert_eq!(looped("s += i;"), 8);
}

#[test]
fn a_stage_past_its_declared_count_says_so() {
    let (stage, said) =
        admit("edition \"6cs-1\";\nstage fragment s ops 2 overdraw 1 glsl;\nvec3 main(vec3 p) { return p * p; }\n");
    assert!(stage.is_none() && said.contains('3'), "{said}");
    let (stage, said) = admit(concat!(
        "edition \"6cs-1\";\nstage fragment s ops 200 overdraw 1 glsl;\n",
        "float a(float v) { return a(v); }\nvec3 main(vec3 p) { return vec3(a(p.x)); }\n"
    ));
    assert!(stage.is_none() && !said.is_empty(), "a function that calls itself is admitted");
}

/// The right side of `&&` and `||` runs only where the left side leaves the answer open: a quotient behind a test for
/// zero does not stop the point, and an `exclude` behind a test does not take it away.
#[test]
fn the_right_side_of_and_and_or_runs_only_where_it_decides() {
    for (e, f) in [
        ("x != 0.0 && 1.0 / x > 0.4 ? 1.0 : 0.0", (|x| x != 0.0 && 1.0 / x > 0.4) as fn(f32) -> bool),
        ("x == 0.0 || 1.0 / x < 0.4 ? 1.0 : 0.0", |x| x == 0.0 || 1.0 / x < 0.4),
        ("x >= 0.0 && sqrt(x) < 1.2 ? 1.0 : 0.0", |x| x >= 0.0 && x.sqrt() < 1.2),
        ("x > 0.0 && (y > 9.0 || log2(x) < 1.5) ? 1.0 : 0.0", |x| x > 0.0 && x.log2() < 1.5),
        ("!(x == 0.0 || !(1.0 / x > 0.4)) ^^ x > 90.0 ? 1.0 : 0.0", |x| x != 0.0 && 1.0 / x > 0.4),
        ("true && x > 1.0 ? 1.0 : 0.0", |x| x > 1.0),
        ("false && 1.0 / x > 0.0 ? 1.0 : 0.0", |_| false),
        ("true || 1.0 / x > 0.0 ? 1.0 : 0.0", |_| true),
        ("false || x > 1.0 ? 1.0 : 0.0", |x| x > 1.0),
    ] {
        same(e, |x, _, _| f32::from(u8::from(f(x))));
    }
    let near = "float hit(float v) { exclude(v, 0.5); return 1.0; }\n";
    for (test, away) in [("p.w > 2.0 && hit(p.x) > 0.5", false), ("p.w < 2.0 || hit(p.x) > 0.5", false),
        ("p.w < 2.0 && hit(p.x) > 0.5", true), ("p.w > 2.0 || hit(p.x) > 0.5", true)]
    {
        let body = format!("{near}vec3 main(vec4 p) {{ float a = {test} ? 1.0 : 2.0; return p.xyz * a; }}");
        let out = run(&stage("vertex", 4096, &body), &at(0.1, 2.0, 3.0));
        assert_eq!(out.coverage != Coverage::Point, away, "{test}");
    }
}

#[test]
fn whole_numbers_stay_whole_in_the_functions_of_numbers() {
    for (e, want) in [
        ("float(7 / min(2, 3))", 3.0),
        ("float(7 / max(2, 3))", 2.0),
        ("float(-7 / abs(-2))", -3.0),
        ("float(7 / clamp(9, 1, 4))", 1.0),
        ("float(5 / (sign(-3) * 2))", -2.0),
        ("7.0 / min(2.0, 3.0)", 3.5),
        ("min(1, 2.5) / 2.0", 0.5),
    ] {
        same(e, |_, _, _| want);
    }
    let body = "vec3 main(vec3 p) { float s = 0.0; for (int i = 0; i < 5; ++i) \
                { s += float(abs(i - 2) * 10 + min(i, 3) + clamp(i, 1, 2) + sign(i - 1)); } return vec3(s, p.x, p.y); }";
    let want: i32 = (0..5).map(|i: i32| (i - 2).abs() * 10 + i.min(3) + i.clamp(1, 2) + (i - 1).signum()).sum();
    assert_eq!(colour(body, 1.0, 2.0, 3.0)[0], want as f32);
}

/// A comment ends at the first `*/` behind its `/*`, so that the usual way to switch two pieces of text works.
#[test]
fn a_comment_ends_behind_its_beginning() {
    same("(1.0 /*/ + 10.0 /*/ + 2.0)", |_, _, _| 3.0);
    same("(1.0 /**/ + 2.0 /***/)", |_, _, _| 3.0);
    for (switch, want) in [("//*", 2.0), ("/*", 3.0)] {
        let body = format!(
            "vec3 main(vec3 p) {{ float a = 0.0;\n{switch}\na = 2.0;\n/*/\na = 3.0;\n//*/\nreturn vec3(a, p.x, p.y); }}"
        );
        assert_eq!(colour(&body, 1.0, 2.0, 3.0)[0], want, "{body}");
    }
}
