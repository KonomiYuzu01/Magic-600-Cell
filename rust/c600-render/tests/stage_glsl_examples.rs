//! The program's example stages in GLSL (`renderer/bridge/editor/src/examples/glsl`; RPI.68; owner, 31 December 2026):
//! each is taken under the limits of a solver's own view, and draws what its head says.

use std::fs;
use std::path::{Path, PathBuf};

use c600_check::{admit_stage, CheckedStage};
use c600_render::stage::{bind, evaluate, generate, parse_limits, Coverage, Evaluation, Inputs};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn stage(name: &str) -> CheckedStage {
    let source = fs::read(root().join("renderer/bridge/editor/src/examples/glsl").join(name)).unwrap();
    assert!(source.ends_with(b"}\n") && !source.contains(&b'\r'), "{name}");
    taken(name, &source)
}

fn taken(name: &str, source: &[u8]) -> CheckedStage {
    let limits = fs::read(root().join("renderer/bridge/host/src/own_stage_limits.json")).unwrap();
    let limits = parse_limits(&limits).unwrap();
    let program = c600_syntax::lower(&[c600_syntax::parse(source)]).unwrap_or_else(|e| panic!("{name}: {e}")).program;
    let admission = admit_stage(&program, &program.modules[0].name, "main", &limits).unwrap();
    let stage = admission.stage.unwrap_or_else(|| panic!("{name}: {:#?}", admission.diagnostics));
    assert!(!generate(&stage).unwrap().hlsl.is_empty());
    stage
}

fn at(stage: &CheckedStage, inputs: &Inputs) -> Evaluation {
    evaluate(stage, &bind(stage).unwrap(), inputs, &[]).unwrap()
}

/// A point at `angle` from the pole +w, in the direction of a unit vector.
fn point(angle: f32, side: [f32; 3]) -> Inputs {
    let [x, y, z] = side.map(|s| s * angle.sin());
    Inputs { x, y, z, w: angle.cos(), ..Inputs::default() }
}

#[test]
fn the_ball_shows_the_angle_from_the_pole() {
    let ball = stage("01_angle_ball.6cs");
    for side in [[1.0, 0.0, 0.0], [0.6, 0.0, -0.8], [-0.48, 0.64, 0.6]] {
        for step in 0..=30 {
            let angle = step as f32 * 0.09;
            let found = at(&ball, &point(angle, side));
            assert_eq!(found.coverage, Coverage::Point);
            for (f, s) in found.value.iter().zip(side) {
                let wanted = s * 3.125 * angle / std::f32::consts::PI;
                assert!((f - wanted).abs() < 2e-3, "{angle}: {found:?}");
            }
        }
    }
    let rim = at(&ball, &point(std::f32::consts::PI, [1.0, 0.0, 0.0]));
    assert_eq!(rim.coverage, Coverage::SingularNeighbourhood);
}

#[test]
fn the_ruler_has_a_dark_line_at_each_step() {
    let rings = stage("02_angle_rings.6cs");
    let light = |degrees: f32, shade: f32| {
        let inputs = Inputs { x: 3.125 * degrees / 180.0, shade, ..Inputs::default() };
        let colour = at(&rings, &inputs).value;
        assert!(colour.iter().all(|c| (0.0..=1.0).contains(c)), "{colour:?}");
        colour.iter().sum::<f32>()
    };
    for step in 0..=5 {
        let line = 36.0 * step as f32;
        assert!(light(line, 1.0) < 0.2 && light(line + 18.0, 1.0) > 1.2);
        assert!(light(line + 18.0, 0.5) < 0.6 * light(line + 18.0, 1.0));
    }
}

/// The guide's own example, as a person would copy it.
#[test]
fn the_guides_example_is_a_stage() {
    let guide = fs::read_to_string(root().join("docs/language/stages.md")).unwrap().replace('\r', "");
    let text = guide.split("```glsl\n").nth(1).and_then(|t| t.split("```").next()).unwrap();
    let map = taken("the guide", format!("edition \"6cs-1\";\n{text}").as_bytes());
    let found = at(&map, &Inputs { x: 0.3, y: 0.0, z: -0.6, w: 0.5, ..Inputs::default() });
    assert_eq!(found, Evaluation { coverage: Coverage::Point, value: [0.6, 0.0, -1.2] });
}
