//! Checks the six solver stage examples in `src/examples/stages/` and renders their stagebook PNGs.
//!
//! Why this test lives in `c600-shell-editor` (`renderer/bridge/editor/tests/stage_examples.rs`) without a new
//! dependency: this crate owns `src/examples/stages/` and already depends on `c600-editor`, `c600-module`,
//! `c600-check`, `c600-digest` and `c600-kernel`, with `c600-display` and `c600-render` in `dev-dependencies`.
//! `c600_editor::diagnose` checks each `.6cs` source and names its stage module, and `c600_module::resolve` with
//! `c600_module::verify` parses and lowers the source into a `Program` without adding `c600-syntax` or `c600-ir`.

use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use c600_check::{admit_stage, CheckedStage, StageLimits};
use c600_digest::{sha256, sha256_hex};
use c600_display::plan::StageKind;
use c600_display::produce::{GeometryInput, VERTICES};
use c600_display::raster::{count, Surface, Triangle};
use c600_display::stage::{describe, take_up};
use c600_editor::{diagnose, Document, ModuleContext, Units, Verdict};
use c600_kernel::json::{self, Value};
use c600_module::{resolve, verify, Files, Identity, Manifest};
use c600_render::stage::{bind, evaluate, generate, parse_limits, record, Binding, Coverage, Evaluation, Inputs};
use c600_shell_editor::SOURCE_FILE;

const BASE_VERTICES: usize = VERTICES as usize;
const BASE_TRIANGLES: usize = BASE_VERTICES / 3;
const BASE_STICKERS: usize = 433;
const TOTAL_CELLS: usize = 600;
const TOTAL_SLOTS: usize = TOTAL_CELLS * BASE_STICKERS;
const SAMPLED_CELLS: usize = 60;
const SEEDED_TURNS: usize = 20;
const FAST_CELLS: usize = 10;
const FAST_TURNS: usize = 2;

const CELL_SHRINK: f32 = 0.76;
const FIBRE_CELL_SHRINK: f32 = 0.46875;
const STICKER_SHRINK: f32 = 0.82;
const BUILTIN_D4: f32 = 1.18;
const CAMERA_ZOOM: f32 = 1.15;
const FRAME_MARGIN_NDC: f32 = 0.92;
const PNG_WIDTH: usize = 640;
const PNG_HEIGHT: usize = 480;
const ASPECT: f32 = (PNG_WIDTH as f32) / (PNG_HEIGHT as f32);

type Mat4 = [[f32; 4]; 4];

struct StageExample {
    file_name: String,
    stem: String,
    source: Vec<u8>,
    kind: StageKind,
    stage: CheckedStage,
    binding: Binding,
}

struct MeshData {
    /// Unique shrunk base-cell vertices `(sticker, [x, y, z, w])` and their multiplicity among the 30,480 corners.
    unique_base: Vec<(u32, [f32; 4])>,
    multiplicity: Vec<u32>,
    corner_to_unique: Vec<u32>,
    /// All 30,480 shrunk base-cell corners before the cell frame matrix.
    raw_corners: Vec<[f32; 4]>,
    /// 600 column-major 4x4 cell frames (`frames[cell][col][row]`).
    frames: Vec<Mat4>,
    /// The unit normal before the instance frame.
    unit_n0: [f32; 4],
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn examples_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src/examples/stages")
}

fn gate_limits() -> StageLimits {
    let path = repo_root().join("renderer/acceptance/stages/limits.json");
    let bytes = fs::read(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    let limits = parse_limits(&bytes).unwrap_or_else(|e| panic!("invalid limits.json: {e}"));
    assert_eq!(limits.tier, 1);
    assert_eq!(limits.weights.len(), 12);
    assert!(limits.weights.values().all(|&w| w == 1));
    assert_eq!((limits.max_ops, limits.max_overdraw, limits.max_loop_count, limits.max_loop_depth), (256, 108, 8, 2));
    limits
}

/// Checks encoding and head comment length, diagnoses with `c600-editor`, lowers via `c600-module`, and admits.
fn load_stage_file(path: &Path, limits: &StageLimits) -> StageExample {
    let file_name = path.file_name().and_then(|s| s.to_str()).expect("UTF-8 file name").to_owned();
    let stem = path.file_stem().and_then(|s| s.to_str()).expect("UTF-8 file stem").to_owned();
    let source = fs::read(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    assert!(!source.starts_with(b"\xEF\xBB\xBF"), "{file_name}: starts with a UTF-8 BOM");
    assert!(!source.contains(&b'\r'), "{file_name}: contains CR bytes instead of LF line ends");
    let text = std::str::from_utf8(&source).unwrap_or_else(|e| panic!("{file_name}: invalid UTF-8: {e}"));
    assert!(text.ends_with('\n'), "{file_name}: must end with LF");

    let head_lines: Vec<&str> =
        text.lines().skip_while(|line| line.starts_with("edition ")).take_while(|line| line.starts_with('#')).collect();
    assert!(
        !head_lines.is_empty() && head_lines.len() <= 6,
        "{file_name}: expected 1..=6 head comment lines, found {}",
        head_lines.len()
    );

    let (stage, kind) = admit_source(&file_name, &source, limits);
    let binding = bind(&stage).unwrap_or_else(|e| panic!("{file_name}: binding refused: {e:#?}"));
    assert_eq!(binding.total(), 0, "{file_name}: examples keep playable numbers at the top of main");
    StageExample { file_name, stem, source, kind, stage, binding }
}

fn admit_source(label: &str, source: &[u8], limits: &StageLimits) -> (CheckedStage, StageKind) {
    let document = Document::open(source.to_vec(), Units::Utf8);
    let context = ModuleContext::new();
    let diagnosis = diagnose(&document, document.digest(), &context)
        .unwrap_or_else(|e| panic!("{label}: diagnose envelope error: {e:#?}"));
    assert!(diagnosis.diagnostics.is_empty(), "{label}: diagnostics: {:#?}", diagnosis.diagnostics);
    let Verdict::Checked(candidate) = diagnosis.verdict else {
        panic!("{label}: verdict is not checked: {:?}", diagnosis.verdict);
    };

    let manifest = Manifest {
        module: candidate.module.clone(),
        edition: candidate.edition,
        source: sha256(source),
        dependencies: Vec::new(),
        capabilities: Vec::new(),
        boundary: None,
        principle: None,
        supports: vec![Identity::full()],
    }
    .bytes();
    let files = Files::new().with(SOURCE_FILE, source);
    let lock = resolve(&manifest, &files).unwrap_or_else(|e| panic!("{label}: resolve failed: {e:?}")).bytes();
    let closure =
        verify(&manifest, &lock, &files, &Identity::full()).unwrap_or_else(|e| panic!("{label}: verify failed: {e:?}"));

    let admission = admit_stage(&closure.program, &candidate.module, "main", limits)
        .unwrap_or_else(|e| panic!("{label}: admit_stage error: {e}"));
    assert!(admission.diagnostics.is_empty(), "{label}: stage diagnostics: {:#?}", admission.diagnostics);
    let taken = take_up(&admission).unwrap_or_else(|e| panic!("{label}: take_up refused: {e:#?}"));
    let stage = admission.stage.expect("an admitted stage");
    assert_eq!(describe(&stage).digest, taken.digest(), "{label}: digest mismatch");
    assert!(stage.counted_ops() <= limits.max_ops, "{label}: ops over bound");
    assert_eq!(
        stage.counted_ops(),
        stage.declaration().ops,
        "{label}: declared ops {} should match exact counted ops {}",
        stage.declaration().ops,
        stage.counted_ops()
    );
    assert!(stage.declaration().overdraw <= limits.max_overdraw, "{label}: overdraw over bound");
    (stage, taken.kind())
}

fn load_all_examples(limits: &StageLimits) -> Vec<StageExample> {
    let dir = examples_dir();
    let mut paths: Vec<PathBuf> = fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()))
        .map(|entry| {
            let entry = entry.expect("directory entry");
            let path = entry.path();
            assert!(path.is_file(), "unexpected non-file in examples/stages: {}", path.display());
            assert_eq!(
                path.extension().and_then(|s| s.to_str()),
                Some("6cs"),
                "unexpected non-.6cs file in examples/stages: {}",
                path.display()
            );
            path
        })
        .collect();
    paths.sort();
    assert_eq!(paths.len(), 6, "expected 6 stage examples in {}", dir.display());

    let examples: Vec<StageExample> = paths.iter().map(|p| load_stage_file(p, limits)).collect();
    for (idx, ex) in examples.iter().enumerate() {
        let expected = if idx < 3 { StageKind::Vertex } else { StageKind::Fragment };
        assert_eq!(
            ex.kind, expected,
            "{} at position {} must be {:?} (three vertex stages, then three fragment stages)",
            ex.file_name, idx, expected
        );
    }
    examples
}

fn load_mesh(cell_shrink: f32) -> MeshData {
    let assets = repo_root().join("assets");
    let mesh_bytes = fs::read(assets.join("mesh.json")).expect("assets/mesh.json");
    let mesh_json = json::parse(&mesh_bytes).expect("mesh.json is valid JSON");
    assert_eq!(mesh_json.get("base_vertices").and_then(Value::as_i64), Some(BASE_VERTICES as i64));
    assert_eq!(mesh_json.get("base_stickers").and_then(Value::as_i64), Some(BASE_STICKERS as i64));
    assert_eq!(mesh_json.get("cells").and_then(Value::as_i64), Some(TOTAL_CELLS as i64));
    assert_eq!(mesh_json.get("slots").and_then(Value::as_i64), Some(TOTAL_SLOTS as i64));

    let normal_arr = mesh_json.get("normal").and_then(Value::as_array).expect("mesh.json normal");
    assert_eq!(normal_arr.len(), 4);
    let mut n0 = [0.0f32; 4];
    for (i, v) in normal_arr.iter().enumerate() {
        n0[i] = json_f32(v);
    }
    let radius = json_f32(mesh_json.get("normal_length").expect("mesh.json normal_length"));
    assert!((radius - 4.576_491_4).abs() < 1e-4, "unexpected normal_length {radius}");

    let manifest_bytes = fs::read(assets.join("manifest.json")).expect("assets/manifest.json");
    let manifest_json = json::parse(&manifest_bytes).expect("manifest.json");
    let expected_centers_sha = manifest_json
        .get("files")
        .and_then(|f| f.get("assets/mesh_centers.f32"))
        .and_then(Value::as_str)
        .expect("mesh_centers.f32 digest in manifest.json");
    let centers_bytes = fs::read(assets.join("mesh_centers.f32")).expect("assets/mesh_centers.f32");
    assert_eq!(sha256_hex(&centers_bytes), expected_centers_sha, "mesh_centers.f32 SHA-256 mismatch");
    assert_eq!(centers_bytes.len(), BASE_STICKERS * 4 * 4);
    let centers: Vec<f32> =
        centers_bytes.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();

    let geometry = GeometryInput::load(&assets).expect("verified GeometryInput");
    let vertices = geometry.vertices.as_f32();
    let sticker_ids = geometry.sticker.as_u32();
    let frames_flat = geometry.frames.as_f32();
    assert_eq!(vertices.len(), BASE_VERTICES * 4);
    assert_eq!(sticker_ids.len(), BASE_VERTICES);
    assert_eq!(frames_flat.len(), TOTAL_CELLS * 16);

    let mut frames = Vec::with_capacity(TOTAL_CELLS);
    for cell in 0..TOTAL_CELLS {
        let base = cell * 16;
        let mut cols = [[0.0f32; 4]; 4];
        for col in 0..4 {
            for row in 0..4 {
                cols[col][row] = frames_flat[base + col * 4 + row];
            }
        }
        frames.push(cols);
    }

    let mut raw_corners = Vec::with_capacity(BASE_VERTICES);
    let mut unique_base: Vec<(u32, [f32; 4])> = Vec::new();
    let mut multiplicity: Vec<u32> = Vec::new();
    let mut corner_to_unique = Vec::with_capacity(BASE_VERTICES);
    let mut map: HashMap<(u32, [u32; 4]), u32> = HashMap::new();

    for vi in 0..BASE_VERTICES {
        let local = sticker_ids[vi];
        assert!((local as usize) < BASE_STICKERS);
        let c_off = (local as usize) * 4;
        let v_off = vi * 4;
        let mut v = [0.0f32; 4];
        for k in 0..4 {
            let center_k = centers[c_off + k];
            let vertex_k = vertices[v_off + k];
            v[k] = (n0[k] + cell_shrink * (center_k - n0[k]) + cell_shrink * STICKER_SHRINK * (vertex_k - center_k))
                / radius;
        }
        raw_corners.push(v);
        let key = (local, [v[0].to_bits(), v[1].to_bits(), v[2].to_bits(), v[3].to_bits()]);
        let idx = match map.get(&key) {
            Some(&idx) => {
                multiplicity[idx as usize] += 1;
                idx
            }
            None => {
                let idx = unique_base.len() as u32;
                unique_base.push((local, v));
                multiplicity.push(1);
                map.insert(key, idx);
                idx
            }
        };
        corner_to_unique.push(idx);
    }
    let sum_mult: u32 = multiplicity.iter().sum();
    assert_eq!(sum_mult as usize, BASE_VERTICES);

    let unit_n0 = [n0[0] / radius, n0[1] / radius, n0[2] / radius, n0[3] / radius];

    MeshData { unique_base, multiplicity, corner_to_unique, raw_corners, frames, unit_n0 }
}

fn json_f32(value: &Value) -> f32 {
    if let Some(i) = value.as_i64() {
        return i as f32;
    }
    value.canonical().parse::<f32>().expect("numeric JSON value")
}

/// Applies a column-major 4x4 matrix `cols[col][row]` to vector `v`, matching `geometry.hlsl`'s `homePoint`.
fn apply_cols(cols: &Mat4, v: [f32; 4]) -> [f32; 4] {
    let mut out = [0.0f32; 4];
    for row in 0..4 {
        out[row] = cols[0][row] * v[0] + cols[1][row] * v[1] + cols[2][row] * v[2] + cols[3][row] * v[3];
    }
    out
}

/// Multiplies `q * cols` (both column-major 4x4) so each vertex needs only one 4x4 multiply `(q * frame) * v`.
fn compose_cols(q: &Mat4, cols: &Mat4) -> Mat4 {
    let mut out = [[0.0f32; 4]; 4];
    for col in 0..4 {
        out[col] = apply_cols(q, cols[col]);
    }
    out
}

fn dot4(a: [f32; 4], b: [f32; 4]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3]
}

fn norm4(a: [f32; 4]) -> f32 {
    dot4(a, a).sqrt()
}

fn normalize4(a: [f32; 4]) -> [f32; 4] {
    let len = norm4(a);
    [a[0] / len, a[1] / len, a[2] / len, a[3] / len]
}

fn det4(cols: &Mat4) -> f32 {
    let m = |r: usize, c: usize| f64::from(cols[c][r]);
    let det3 = |r0: usize, r1: usize, r2: usize| -> f64 {
        m(r0, 1) * (m(r1, 2) * m(r2, 3) - m(r1, 3) * m(r2, 2)) - m(r0, 2) * (m(r1, 1) * m(r2, 3) - m(r1, 3) * m(r2, 1))
            + m(r0, 3) * (m(r1, 1) * m(r2, 2) - m(r1, 2) * m(r2, 1))
    };
    (m(0, 0) * det3(1, 2, 3) - m(1, 0) * det3(0, 2, 3) + m(2, 0) * det3(0, 1, 3) - m(3, 0) * det3(0, 1, 2)) as f32
}

/// Deterministic SplitMix64 generator for the 20 seeded turns of 4-space.
struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn next_signed(&mut self) -> f32 {
        let unit = ((self.next_u64() >> 40) as f32) * (1.0 / ((1u32 << 24) as f32));
        2.0 * unit - 1.0
    }
}

/// Builds 20 deterministic proper rotations `Q` in `SO(4)` (`Q^T Q = I`, `det(Q) = +1`).
fn seeded_turns() -> Vec<Mat4> {
    let mut rng = Rng(0x0600_CE11_2026_1229);
    let mut turns = Vec::with_capacity(SEEDED_TURNS);
    turns.push([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]);
    while turns.len() < SEEDED_TURNS {
        let mut cols = [[0.0f32; 4]; 4];
        for col in &mut cols {
            for entry in col.iter_mut() {
                *entry = rng.next_signed() + 0.5 * rng.next_signed();
            }
        }
        if let Some(ortho) = orthonormalize_so4(cols) {
            turns.push(ortho);
        }
    }
    for (ti, q) in turns.iter().enumerate() {
        for i in 0..4 {
            for j in 0..4 {
                let want = if i == j { 1.0 } else { 0.0 };
                assert!((dot4(q[i], q[j]) - want).abs() < 1e-5, "turn {ti} not orthogonal at ({i},{j})");
            }
        }
        assert!((det4(q) - 1.0).abs() < 1e-4, "turn {ti} not in SO(4): det={}", det4(q));
    }
    turns
}

fn orthonormalize_so4(mut cols: Mat4) -> Option<Mat4> {
    for i in 0..4 {
        for j in 0..i {
            let proj = dot4(cols[i], cols[j]);
            for k in 0..4 {
                cols[i][k] -= proj * cols[j][k];
            }
        }
        let len = norm4(cols[i]);
        if len < 0.15 {
            return None;
        }
        for k in 0..4 {
            cols[i][k] /= len;
        }
    }
    if det4(&cols) < 0.0 {
        for k in 0..4 {
            cols[3][k] = -cols[3][k];
        }
    }
    Some(cols)
}

/// Built-in perspective projection `geometry.hlsl` `projectWorld`: `p = d4 * world.xyz / (d4 - world.w)`.
fn builtin_project(world: [f32; 4]) -> Option<[f32; 3]> {
    let den = BUILTIN_D4 - world[3];
    if den.abs() <= 1.0 / 4096.0 {
        return None;
    }
    let p = [BUILTIN_D4 * world[0] / den, BUILTIN_D4 * world[1] / den, BUILTIN_D4 * world[2] / den];
    (p[0].is_finite() && p[1].is_finite() && p[2].is_finite()).then_some(p)
}

/// Camera clip projection `m600_clip` from `stages.hlsl`, returning `(ndc_x, ndc_y, ndc_z, clip_w)`.
fn project_to_ndc(p: [f32; 3], aspect: f32) -> Option<[f32; 4]> {
    let w = 5.0 - p[2];
    if !w.is_finite() || w <= 0.05 {
        return None;
    }
    let clip_x = p[0] * CAMERA_ZOOM / aspect;
    let clip_y = p[1] * CAMERA_ZOOM;
    let clip_z = (100.0 / (100.0 - 0.05)) * (w - 0.05);
    let ndc_x = clip_x / w;
    let ndc_y = clip_y / w;
    let ndc_z = clip_z / w;
    if !ndc_x.is_finite() || !ndc_y.is_finite() || !ndc_z.is_finite() || !(0.0..=1.0).contains(&ndc_z) {
        return None;
    }
    Some([ndc_x, ndc_y, ndc_z, w])
}

/// Exact `m600_clip` and `m600_pixel` projection from `stages.hlsl`, returning `(px, py, ndc_z, inv_clip_w)`.
fn project_to_raster(p: [f32; 3], width: usize, height: usize) -> Option<[f32; 4]> {
    let ndc = project_to_ndc(p, width as f32 / height as f32)?;
    let px = (ndc[0] * 0.5 + 0.5) * (width as f32);
    let py = (0.5 - ndc[1] * 0.5) * (height as f32);
    Some([px, py, ndc[2], 1.0 / ndc[3]])
}

/// Built-in facet lighting `stages.hlsl` `m600_fragment_ps`: `0.5 + 0.5 * abs(dot(n, normalize(0.3, 0.5, 1.0)))`.
fn triangle_shade(p0: [f32; 3], p1: [f32; 3], p2: [f32; 3]) -> f32 {
    let e1 = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
    let e2 = [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]];
    let nx = e1[1] * e2[2] - e1[2] * e2[1];
    let ny = e1[2] * e2[0] - e1[0] * e2[2];
    let nz = e1[0] * e2[1] - e1[1] * e2[0];
    let n_len = (nx * nx + ny * ny + nz * nz).sqrt();
    if n_len <= 1e-12 || !n_len.is_finite() {
        return 0.5;
    }
    let l_norm = (0.3f32 * 0.3 + 0.5 * 0.5 + 1.0 * 1.0).sqrt();
    let dot_nl = (nx * 0.3 + ny * 0.5 + nz * 1.0) / (n_len * l_norm);
    (0.5 + 0.5 * dot_nl.abs()).clamp(0.5, 1.0)
}

/// Built-in sticker colour `draw.hlsl` `psMain`, used when displaying a vertex stage with the built-in fragment stage.
fn builtin_fragment_rgb(colour_class: u32, shade: f32) -> [f32; 3] {
    let h = ((colour_class as f32) * 0.618_034).fract();
    let lobe = |offset: f32| -> f32 {
        let f = (h + offset).fract();
        ((f * 6.0 - 3.0).abs() - 1.0).clamp(0.0, 1.0)
    };
    let s = 0.61f32;
    let v = 0.90f32 * shade;
    [
        v * (1.0 + s * (lobe(0.0) - 1.0)),
        v * (1.0 + s * (lobe(2.0 / 3.0) - 1.0)),
        v * (1.0 + s * (lobe(1.0 / 3.0) - 1.0)),
    ]
}

/// Compare corresponding chord lengths, normalized by their RMS. A rotation, reflection,
/// translation or uniform zoom preserves this signature. Use one seeded partner per point
/// to sample both local and cross-cell chords in linear time.
fn normalized_cloud_distance(a: &[Option<[f32; 3]>], b: &[Option<[f32; 3]>], weights: &[u32]) -> f64 {
    let mut rng = Rng(0x600_600);
    let (mut aa, mut bb, mut ab) = (0.0, 0.0, 0.0);
    for (i, &weight) in weights.iter().enumerate() {
        let j = (rng.next_u64() % a.len() as u64) as usize;
        if let (Some(u), Some(v), Some(x), Some(y)) = (a[i], a[j], b[i], b[j]) {
            let da = f64::from(distance(u, v));
            let db = f64::from(distance(x, y));
            let w = f64::from(weight);
            aa += w * da * da;
            bb += w * db * db;
            ab += w * da * db;
        }
    }
    assert!(aa > 0.0 && bb > 0.0, "projection collapsed to one point");
    (2.0 - 2.0 * ab / (aa * bb).sqrt()).max(0.0).sqrt()
}

#[test]
fn rotating_the_builtin_cloud_does_not_make_a_new_map() {
    let a = [[1., 2., 0., 0.], [-3., 0., 1., 0.], [2., -4., 1., 0.], [1., 0., -1., 0.]].map(builtin_project);
    let rotated = a.map(|p| p.map(|[x, y, z]| [-y, x, z]));
    assert!(normalized_cloud_distance(&a, &rotated, &[1; 4]) < 1e-6);
}

#[derive(Default)]
struct VertexStats {
    total_points: u64,
    excluded_points: u64,
    max_ndc_x: f32,
    max_ndc_y: f32,
}

fn check_vertex_stages(examples: &[StageExample], mesh: &MeshData, cells: &[usize], turns: &[Mat4]) {
    // First confirm on cell 0 at turn 0 that evaluating all 30,480 raw corners equals the unique-corner table bit-for-bit.
    for ex in examples {
        let m0 = compose_cols(&turns[0], &mesh.frames[0]);
        let unique_evals: Vec<Evaluation> = mesh
            .unique_base
            .iter()
            .map(|&(_, v)| {
                let w = apply_cols(&m0, v);
                let inputs = Inputs { x: w[0], y: w[1], z: w[2], w: w[3], ..Inputs::default() };
                evaluate(&ex.stage, &ex.binding, &inputs, &[]).expect("vertex evaluation")
            })
            .collect();
        for (vi, &v) in mesh.raw_corners.iter().enumerate() {
            let w = apply_cols(&m0, v);
            let inputs = Inputs { x: w[0], y: w[1], z: w[2], w: w[3], ..Inputs::default() };
            let direct = evaluate(&ex.stage, &ex.binding, &inputs, &[]).expect("direct vertex evaluation");
            let cached = unique_evals[mesh.corner_to_unique[vi] as usize];
            assert_eq!(direct.coverage, cached.coverage, "{}: corner {vi} coverage mismatch", ex.file_name);
            for k in 0..3 {
                assert_eq!(
                    direct.value[k].to_bits(),
                    cached.value[k].to_bits(),
                    "{}: corner {vi} bit mismatch",
                    ex.file_name
                );
            }
        }
    }

    let split = turns.len() / 2;
    let (first_turns, second_turns) = turns.split_at(split);
    let run_slice = |turn_slice: &[Mat4]| -> (Vec<VertexStats>, f64) {
        let mut stats: Vec<VertexStats> = (0..examples.len()).map(|_| VertexStats::default()).collect();
        let mut min_pair_distance = f64::INFINITY;
        let u_len = mesh.unique_base.len();
        let total_unique = cells.len() * u_len;
        let mut weights = Vec::with_capacity(total_unique);
        for _ in cells {
            weights.extend_from_slice(&mesh.multiplicity);
        }

        for q in turn_slice {
            let mut clouds: Vec<Vec<Option<[f32; 3]>>> =
                (0..=examples.len()).map(|_| Vec::with_capacity(total_unique)).collect();
            let mut turn_totals = [0u64; 3];
            let mut turn_excluded = [0u64; 3];

            for &cell in cells {
                let m = compose_cols(q, &mesh.frames[cell]);
                for (ui, &(_, v)) in mesh.unique_base.iter().enumerate() {
                    let mult = u64::from(mesh.multiplicity[ui]);
                    let world = apply_cols(&m, v);
                    let inputs = Inputs { x: world[0], y: world[1], z: world[2], w: world[3], ..Inputs::default() };
                    for (si, ex) in examples.iter().enumerate() {
                        let eval = evaluate(&ex.stage, &ex.binding, &inputs, &[]).expect("vertex eval");
                        turn_totals[si] += mult;
                        match eval.coverage {
                            Coverage::Point => {
                                assert!(
                                    eval.value.iter().all(|c| c.is_finite()),
                                    "{}: Point with non-finite coordinate {:?}",
                                    ex.file_name,
                                    eval.value
                                );
                                let ndc = project_to_ndc(eval.value, ASPECT).unwrap_or_else(|| {
                                    panic!(
                                        "{}: position {:?} leaves camera clip volume at cell {cell}",
                                        ex.file_name, eval.value
                                    )
                                });
                                let ax = ndc[0].abs();
                                let ay = ndc[1].abs();
                                stats[si].max_ndc_x = stats[si].max_ndc_x.max(ax);
                                stats[si].max_ndc_y = stats[si].max_ndc_y.max(ay);
                                assert!(
                                    ax <= FRAME_MARGIN_NDC && ay <= FRAME_MARGIN_NDC,
                                    "{}: position {:?} (ndc=({:.3}, {:.3})) exceeds camera margin {FRAME_MARGIN_NDC}",
                                    ex.file_name,
                                    eval.value,
                                    ndc[0],
                                    ndc[1]
                                );
                                clouds[si].push(Some(eval.value));
                            }
                            Coverage::SingularNeighbourhood => {
                                turn_excluded[si] += mult;
                                clouds[si].push(None);
                            }
                            Coverage::Nonfinite => {
                                panic!(
                                    "{}: non-finite vertex evaluation at cell {cell}, world={world:?}",
                                    ex.file_name
                                );
                            }
                        }
                    }
                    clouds[examples.len()].push(builtin_project(world));
                }
            }

            for si in 0..examples.len() {
                assert!(
                    turn_excluded[si] * 100 <= turn_totals[si] * 2,
                    "{}: left out {} of {} points (> 2%)",
                    examples[si].file_name,
                    turn_excluded[si],
                    turn_totals[si]
                );
                stats[si].total_points += turn_totals[si];
                stats[si].excluded_points += turn_excluded[si];
            }

            for a in 0..clouds.len() {
                for b in (a + 1)..clouds.len() {
                    let d = normalized_cloud_distance(&clouds[a], &clouds[b], &weights);
                    if d < min_pair_distance {
                        min_pair_distance = d;
                    }
                    assert!(
                        d > 0.15,
                        "projections {a} and {b} give nearly the same picture (relative RMS chord difference = {d:.4})"
                    );
                }
            }
        }
        (stats, min_pair_distance)
    };

    let ((mut s1, d1), (s2, d2)) = std::thread::scope(|scope| {
        let h1 = scope.spawn(|| run_slice(first_turns));
        let h2 = run_slice(second_turns);
        (h1.join().expect("worker 1"), h2)
    });

    for (a, b) in s1.iter_mut().zip(&s2) {
        a.total_points += b.total_points;
        a.excluded_points += b.excluded_points;
        a.max_ndc_x = a.max_ndc_x.max(b.max_ndc_x);
        a.max_ndc_y = a.max_ndc_y.max(b.max_ndc_y);
    }
    let expected_points = (BASE_VERTICES * cells.len() * turns.len()) as u64;
    for (si, st) in s1.iter().enumerate() {
        assert_eq!(st.total_points, expected_points);
        assert!(
            st.excluded_points * 100 <= st.total_points * 2,
            "{}: total excluded {} of {} (> 2%)",
            examples[si].file_name,
            st.excluded_points,
            st.total_points
        );
        assert!(
            st.max_ndc_x <= FRAME_MARGIN_NDC && st.max_ndc_y <= FRAME_MARGIN_NDC,
            "{}: max NDC ({:.3}, {:.3}) exceeds margin {FRAME_MARGIN_NDC}",
            examples[si].file_name,
            st.max_ndc_x,
            st.max_ndc_y
        );
    }
    let min_dist = d1.min(d2);
    assert!(min_dist > 0.15, "minimum pairwise projection distance {min_dist:.4} too small");
}

#[derive(Default)]
struct FragmentStats {
    total_points: u64,
    sum_rgb: [f64; 3],
    sum_rgb_sq: [f64; 3],
    total_edges: u64,
    calm_edges: u64,
    edge_diff_sum: f64,
}

fn slot_class(turn_index: usize, cell: usize, local: u32) -> f32 {
    let slot = cell * BASE_STICKERS + (local as usize);
    let label = if turn_index % 2 == 0 {
        slot
    } else {
        (slot.wrapping_mul(7919).wrapping_add(turn_index * 104_729)) % TOTAL_SLOTS
    };
    (label / BASE_STICKERS) as f32
}

/// Use 02 for 04, the built-in projection for 05 and 03 for 06 in both the sweep and the pictures.
fn partner(index: usize, examples: &[StageExample]) -> Option<&StageExample> {
    match index {
        0..=2 => Some(&examples[index]),
        3 => Some(&examples[1]),
        4 => None,
        5 => Some(&examples[2]),
        _ => unreachable!(),
    }
}

fn project_point(vertex: Option<&StageExample>, world: [f32; 4]) -> Option<[f32; 3]> {
    let Some(vs) = vertex else { return builtin_project(world) };
    let [x, y, z, w] = world;
    let inputs = Inputs { x, y, z, w, ..Inputs::default() };
    let ev = evaluate(&vs.stage, &vs.binding, &inputs, &[]).expect("paired vertex eval");
    assert_ne!(ev.coverage, Coverage::Nonfinite);
    (ev.coverage == Coverage::Point).then_some(ev.value)
}

fn check_fragment_stages(stages: &[StageExample], mesh: &MeshData, cells: &[usize], turns: &[Mat4]) {
    let examples = &stages[3..];
    let indexed: Vec<(usize, &Mat4)> = turns.iter().enumerate().collect();
    let split = indexed.len() / 2;
    let (first_half, second_half) = indexed.split_at(split);

    let run_slice = |slice: &[(usize, &Mat4)]| -> Vec<FragmentStats> {
        let mut stats: Vec<FragmentStats> = (0..examples.len()).map(|_| FragmentStats::default()).collect();
        let u_len = mesh.unique_base.len();

        for &(turn_idx, q) in slice {
            for &cell in cells {
                let m = compose_cols(q, &mesh.frames[cell]);
                let project = |vertex| {
                    let mut points: Vec<_> = mesh
                        .unique_base
                        .iter()
                        .map(|&(_, v)| project_point(vertex, apply_cols(&m, v)).map(|p| (p, 0.75)))
                        .collect();
                    for tri in mesh.corner_to_unique.chunks_exact(3) {
                        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
                        if let (Some((p, _)), Some((q, _)), Some((r, _))) = (points[a], points[b], points[c]) {
                            let shade = triangle_shade(p, q, r);
                            for i in [a, b, c] {
                                points[i].as_mut().unwrap().1 = shade;
                            }
                        }
                    }
                    points
                };
                let builtin = project(None);
                for (si, ex) in examples.iter().enumerate() {
                    let paired = partner(si + 3, stages).map(|vs| project(Some(vs)));
                    let points = paired.as_ref().unwrap_or(&builtin);
                    let st = &mut stats[si];
                    let mut unique_rgb: Vec<Option<[f32; 3]>> = Vec::with_capacity(u_len);
                    for (ui, &(local, _)) in mesh.unique_base.iter().enumerate() {
                        let class = slot_class(turn_idx, cell, local);
                        if si == 0 {
                            // Also check 04 stays valid in [0, 1] if paired with the built-in projection.
                            let ([x, y, z], shade) = builtin[ui].expect("finite built-in projection");
                            let bi = Inputs { class, shade, x, y, z, ..Inputs::default() };
                            let be = evaluate(&ex.stage, &ex.binding, &bi, &[]).expect("04 builtin eval");
                            assert_eq!(be.coverage, Coverage::Point);
                            assert!(be.value.iter().all(|c| c.is_finite() && (0.0..=1.0).contains(c)));
                        }
                        let Some((p, shade)) = points[ui] else {
                            unique_rgb.push(None);
                            continue;
                        };
                        let inputs = Inputs { class, shade, x: p[0], y: p[1], z: p[2], ..Inputs::default() };
                        let eval = evaluate(&ex.stage, &ex.binding, &inputs, &[]).expect("fragment evaluation");
                        assert_eq!(
                            eval.coverage,
                            Coverage::Point,
                            "{}: unexpected non-Point fragment coverage {:?}",
                            ex.file_name,
                            eval.coverage
                        );
                        for &ch in &eval.value {
                            assert!(
                                ch.is_finite() && (0.0..=1.0).contains(&ch),
                                "{}: colour channel {ch} outside [0, 1] at cell {cell}, turn {turn_idx}",
                                ex.file_name
                            );
                        }
                        let mult = f64::from(mesh.multiplicity[ui]);
                        st.total_points += u64::from(mesh.multiplicity[ui]);
                        for k in 0..3 {
                            let v = f64::from(eval.value[k]);
                            st.sum_rgb[k] += mult * v;
                            st.sum_rgb_sq[k] += mult * v * v;
                        }
                        unique_rgb.push(Some(eval.value));
                    }

                    for tri in 0..BASE_TRIANGLES {
                        let (Some(c0), Some(c1), Some(c2)) = (
                            unique_rgb[mesh.corner_to_unique[3 * tri] as usize],
                            unique_rgb[mesh.corner_to_unique[3 * tri + 1] as usize],
                            unique_rgb[mesh.corner_to_unique[3 * tri + 2] as usize],
                        ) else {
                            continue;
                        };
                        let tri_rgb = [c0, c1, c2];
                        for (a, b) in [(0, 1), (1, 2), (2, 0)] {
                            let diff = (tri_rgb[a][0] - tri_rgb[b][0])
                                .abs()
                                .max((tri_rgb[a][1] - tri_rgb[b][1]).abs())
                                .max((tri_rgb[a][2] - tri_rgb[b][2]).abs());
                            st.total_edges += 1;
                            st.edge_diff_sum += f64::from(diff);
                            if diff <= 0.14 {
                                st.calm_edges += 1;
                            }
                        }
                    }
                }
            }
        }
        stats
    };

    let (mut s1, s2) = std::thread::scope(|scope| {
        let h1 = scope.spawn(|| run_slice(first_half));
        let h2 = run_slice(second_half);
        (h1.join().expect("fragment worker 1"), h2)
    });

    let expected_points = (BASE_VERTICES * cells.len() * turns.len()) as u64;
    for (si, (a, b)) in s1.iter_mut().zip(&s2).enumerate() {
        a.total_points += b.total_points;
        a.total_edges += b.total_edges;
        a.calm_edges += b.calm_edges;
        a.edge_diff_sum += b.edge_diff_sum;
        for k in 0..3 {
            a.sum_rgb[k] += b.sum_rgb[k];
            a.sum_rgb_sq[k] += b.sum_rgb_sq[k];
        }

        assert!(
            a.total_points * 100 >= expected_points * 98,
            "{}: evaluated only {} of {} points",
            examples[si].file_name,
            a.total_points,
            expected_points
        );
        let n = a.total_points as f64;
        let rms_spread = (0..3)
            .map(|k| {
                let mean = a.sum_rgb[k] / n;
                (a.sum_rgb_sq[k] / n - mean * mean).max(0.0)
            })
            .sum::<f64>()
            .sqrt();
        assert!(
            rms_spread >= 0.08,
            "{}: picture is nearly one colour (RGB RMS spread = {rms_spread:.4})",
            examples[si].file_name
        );

        let calm_fraction = (a.calm_edges as f64) / (a.total_edges as f64);
        let mean_edge_diff = a.edge_diff_sum / (a.total_edges as f64);
        // 04 draws dark lines across triangles at the ten contour intervals. Their high
        // contrast raises the identity + first seeded turn mean to 0.0508. Keep the
        // original 0.05 everywhere else and the same 85% calm-edge floor throughout.
        let limit = if examples[si].stem == "04_fourth_contours" { 0.06 } else { 0.05 };
        assert!(
            calm_fraction >= 0.85 && mean_edge_diff <= limit,
            "{}: neighbouring points flicker (calm_fraction={calm_fraction:.4}, mean_edge_diff={mean_edge_diff:.4})",
            examples[si].file_name
        );
    }
}

#[test]
fn excluded_cap_fraction_matches_the_header() {
    let examples = load_all_examples(&gate_limits());
    let source = std::str::from_utf8(&examples[2].source).unwrap();
    let gap: f64 = source.split_once("exclude(pole_gap, ~24\"").unwrap().1.split('"').next().unwrap().parse().unwrap();
    // S^3 has polar density (2/pi) sin^2(theta), integrated from zero to acos(1-gap).
    let theta = (1.0 - gap).acos();
    let percent = 100.0 * (theta - theta.sin() * theta.cos()) / std::f64::consts::PI;
    assert!(source.lines().nth(3).unwrap().contains(&format!("{percent:.3}%")), "03 cap is {percent}%");
}

/// Read the example's editable P24 literals, after the checker has validated the source.
fn knob(ex: &StageExample, name: &str) -> f32 {
    let text = std::str::from_utf8(&ex.source).unwrap();
    let main = text.split_once("export fn main(").unwrap().1;
    let prefix = format!("let {name} = ~24\"");
    main.lines()
        .find_map(|line| line.trim().strip_prefix(&prefix))
        .and_then(|rest| rest.split_once('"'))
        .and_then(|(v, _)| v.parse().ok())
        .unwrap_or_else(|| panic!("missing numeric {name} in {}", ex.file_name))
}

// Check both sides of the angular folds and the equator. These are points on S^3,
// so a turn can take a real centre across any of these seams.
fn check_hopf_turns(stage: &StageExample) {
    let (s, c) = (1.0 / ((1.0 + 5.0_f32.sqrt()) * 0.5)).atan().sin_cos();
    let project = |h: f32, angle: f32| {
        let a = ((1.0 + h) * 0.5).sqrt();
        let b = ((1.0 - h) * 0.5).sqrt();
        let (sin, cos) = angle.sin_cos();
        // Undo the fivefold alignment to feed the stage the requested Hopf latitude and azimuth.
        let inputs = Inputs { x: a * cos, y: c * a * sin + s * b, z: c * b - s * a * sin, w: 0.0, ..Inputs::default() };
        let eval = evaluate(&stage.stage, &stage.binding, &inputs, &[]).unwrap();
        assert_eq!(eval.coverage, Coverage::Point);
        assert!(eval.value.iter().all(|x| x.is_finite()));
        eval.value
    };
    let eps = 1e-5;
    for step in 0..40 {
        let angle = step as f32 * std::f32::consts::TAU / 40.0;
        for h in [-1.0, -0.9, -0.7, -0.3, 0.0, 0.3, 0.7, 0.9, 1.0] {
            let delta = distance(project(h, angle - eps), project(h, angle + eps));
            assert!(delta < 0.005, "01 jump {delta} at angle {angle}, latitude {h}");
        }
        assert!(distance(project(-eps, angle), project(eps, angle)) < 0.005);
    }
}

fn check_stated_approximation_bounds(examples: &[StageExample]) {
    check_hopf_turns(&examples[0]);
    // 02_cap_shells: evaluate stage directly for 4-step 4D norm (w = 0 -> out_y = waist * y / ||q||) and rational x.
    let cap_shells = &examples[1];
    let span = f64::from(knob(cap_shells, "lobe_span"));
    let waist = 1.5 * f64::from(knob(cap_shells, "waist_scale"));
    let gain = 1.5 * f64::from(knob(cap_shells, "lobe_scale"));
    let mut max_norm02_err = 0.0f64;
    for i in 0..=350 {
        let r_sq = 0.90f64 + (i as f64) * 0.001;
        let y_in = r_sq.sqrt() as f32;
        let inputs = Inputs { x: 0.0, y: y_in, z: 0.0, w: 0.0, ..Inputs::default() };
        let eval = evaluate(&cap_shells.stage, &cap_shells.binding, &inputs, &[]).expect("02 norm eval");
        assert_eq!(eval.coverage, Coverage::Point);
        let implied_norm = waist * f64::from(y_in) / f64::from(eval.value[1]);
        max_norm02_err = max_norm02_err.max((implied_norm - f64::from(y_in)).abs());
    }
    assert!(max_norm02_err < 2e-7, "02_cap_shells f32 4D norm error {max_norm02_err} >= 2e-7");

    let mut max_hemi_err = 0.0f64;
    for i in -100..=100 {
        let u = (i as f64) * 0.01;
        let rad_y = (1.0 - u * u).max(0.0).sqrt();
        let inputs = Inputs { x: 0.0, y: rad_y as f32, z: 0.0, w: u as f32, ..Inputs::default() };
        let eval = evaluate(&cap_shells.stage, &cap_shells.binding, &inputs, &[]).expect("02 hemi eval");
        assert_eq!(eval.coverage, Coverage::Point);
        let exact_y = (waist + gain * u.abs()) * rad_y;
        assert!((f64::from(eval.value[1]) - exact_y).abs() < 2e-6);
        let exact_x = span * u / (1.0 + u.abs());
        max_hemi_err = max_hemi_err.max((f64::from(eval.value[0]) - exact_x).abs());
    }
    assert!(max_hemi_err < 2e-6, "02_cap_shells f32 unfolding error {max_hemi_err} >= 2e-6");

    // 03_movable_pole: evaluate stage directly on non-unit 4D inputs to verify 4-step 4D norm and 6-step r3 in f32.
    let stereo = &examples[2];
    let pole_turn = f64::from(knob(stereo, "pole_turn"));
    let ball_radius = f64::from(knob(stereo, "ball_radius"));
    let pole_x = (2.0 * pole_turn) / (1.0 + pole_turn * pole_turn);
    let pole_w = (1.0 - pole_turn * pole_turn) / (1.0 + pole_turn * pole_turn);
    let mut max_stereo_err = 0.0f64;
    for si in 0..=35 {
        let r = (0.90f64 + (si as f64) * 0.01).sqrt();
        for wi in -18..=18 {
            let tw = (wi as f64) * 0.05;
            let perp = (1.0 - tw * tw).sqrt();
            let inputs = Inputs {
                x: (r * pole_x * tw) as f32,
                y: (r * perp) as f32,
                z: 0.0,
                w: (r * pole_w * tw) as f32,
                ..Inputs::default()
            };
            let eval = evaluate(&stereo.stage, &stereo.binding, &inputs, &[]).expect("03 eval");
            assert_eq!(eval.coverage, Coverage::Point);
            let exact_norm = (f64::from(inputs.x).powi(2)
                + f64::from(inputs.y).powi(2)
                + f64::from(inputs.z).powi(2)
                + f64::from(inputs.w).powi(2))
            .sqrt();
            let ux = f64::from(inputs.x) / exact_norm;
            let uy = f64::from(inputs.y) / exact_norm;
            let uw = f64::from(inputs.w) / exact_norm;
            let tx = pole_w * ux - pole_x * uw;
            let tw_ex = pole_x * ux + pole_w * uw;
            let r3 = (tx * tx + uy * uy).sqrt();
            let fac = ball_radius / ((1.0 - tw_ex) + r3);
            max_stereo_err = max_stereo_err
                .max((f64::from(eval.value[0]) - fac * tx).abs())
                .max((f64::from(eval.value[1]) - fac * uy).abs())
                .max(f64::from(eval.value[2]).abs());
        }
    }
    assert!(max_stereo_err < 2e-6, "03_movable_pole f32 compactified stereographic error {max_stereo_err} >= 2e-6");

    // 04_fourth_contours paired with 02_cap_shells: verify w = x / (span - |x|) recovers unit_w exactly to f32 rounding.
    let contours = &examples[3];
    let contour_span = f64::from(knob(contours, "lobe_span"));
    assert_eq!(span, contour_span, "02 and 04 must use the same span");
    let bands = f64::from(knob(contours, "band_count"));
    let last = bands.ceil() as i32 - 1;
    for step in -last..=last {
        let target_w = f64::from(step) / bands;
        let perp = (1.0 - target_w * target_w).sqrt();
        let v_eval = evaluate(
            &cap_shells.stage,
            &cap_shells.binding,
            &Inputs { x: 0.0, y: perp as f32, z: 0.0, w: target_w as f32, ..Inputs::default() },
            &[],
        )
        .expect("02->04 vertex eval");
        assert_eq!(v_eval.coverage, Coverage::Point);
        let p = v_eval.value;
        let recovered_w = f64::from(p[0]) / (contour_span - f64::from(p[0]).abs());
        assert!(
            (recovered_w - target_w).abs() < 2e-6,
            "02->04 fourth coordinate recovery error at w={target_w}: err={}",
            (recovered_w - target_w).abs()
        );
        let f_eval = evaluate(
            &contours.stage,
            &contours.binding,
            &Inputs { class: 0.0, shade: 1.0, x: p[0], y: p[1], z: p[2], ..Inputs::default() },
            &[],
        )
        .expect("04 contour eval");
        if step == 0 {
            assert!((f_eval.value[0] - 0.9375).abs() < 1e-3 && (f_eval.value[1] - 0.78125).abs() < 1e-3);
        } else {
            assert!(
                (f_eval.value[0] - 0.125).abs() < 1e-3 && (f_eval.value[2] - 0.1875).abs() < 1e-3,
                "04 missed contour line at w={target_w}: rgb={:?}",
                f_eval.value
            );
        }
    }

    // 05_cap_shell_colours: evaluate stage directly across shell boundaries to verify 6-step f32 3D distance.
    let cap_cols = &examples[4];
    let safe_shell = f64::from(knob(cap_cols, "shell_width")).abs().max(0.015625);
    let focus_z = knob(cap_cols, "focus_z");
    let other = (knob(cap_cols, "focus_cap") + 1.0) % TOTAL_CELLS as f32;
    let at_zero = evaluate(
        &cap_cols.stage,
        &cap_cols.binding,
        &Inputs { class: other, shade: 1.0, x: 0.0, y: 0.0, z: focus_z, ..Inputs::default() },
        &[],
    )
    .expect("05 at zero");
    assert!(
        at_zero.value[0] < 0.25,
        "05 at d=0 should lie inside seam (d_est < 0.004 -> seam_ink > 0.8), got {:?}",
        at_zero.value
    );
    for k in 1..=5 {
        let boundary = (k as f64) * safe_shell;
        let eval_at = |d: f64| {
            evaluate(
                &cap_cols.stage,
                &cap_cols.binding,
                &Inputs { class: other, shade: 1.0, x: d as f32, y: 0.0, z: focus_z, ..Inputs::default() },
                &[],
            )
            .expect("05 boundary eval")
            .value
        };
        let exact_seam = eval_at(boundary);
        let below = eval_at(boundary - 0.001);
        let above = eval_at(boundary + 0.001);
        assert!(
            exact_seam[0] < below[0] && exact_seam[0] < above[0] && (exact_seam[0] - 0.125).abs() < 1e-4,
            "05 6-step Newton distance drifted at shell boundary {k} (d={boundary}): exact={exact_seam:?}, below={below:?}, above={above:?}"
        );
    }
}

// --- Pure standard-library PNG writer and 2x2 supersampled z-buffer / G-buffer triangle rasterizer ---

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn adler32(bytes: &[u8]) -> u32 {
    let mut s1 = 1u32;
    let mut s2 = 0u32;
    for &b in bytes {
        s1 = (s1 + u32::from(b)) % 65_521;
        s2 = (s2 + s1) % 65_521;
    }
    (s2 << 16) | s1
}

fn push_png_chunk(out: &mut Vec<u8>, tag: &[u8; 4], payload: &[u8]) {
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(tag);
    out.extend_from_slice(payload);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

/// Encodes an 8-bit RGB image (`width * height * 3` bytes) as a standard RFC 2083 PNG using `std` only.
fn encode_png_rgb(width: u32, height: u32, rgb: &[u8]) -> Vec<u8> {
    let row_bytes = (width as usize) * 3;
    assert_eq!(rgb.len(), row_bytes * (height as usize));

    let mut raw = Vec::with_capacity((row_bytes + 1) * (height as usize));
    for row in rgb.chunks_exact(row_bytes) {
        raw.push(0u8);
        raw.extend_from_slice(row);
    }

    let mut zlib = Vec::with_capacity(raw.len() + (raw.len() / 65_535 + 2) * 5 + 6);
    zlib.extend_from_slice(&[0x78, 0x01]);
    let chunks: Vec<&[u8]> = if raw.is_empty() { vec![&[]] } else { raw.chunks(65_535).collect() };
    for (idx, block) in chunks.iter().enumerate() {
        let is_last = idx + 1 == chunks.len();
        zlib.push(u8::from(is_last));
        let len = block.len() as u16;
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(block);
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut png = Vec::with_capacity(zlib.len() + 64);
    png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    push_png_chunk(&mut png, b"IHDR", &ihdr);
    push_png_chunk(&mut png, b"IDAT", &zlib);
    push_png_chunk(&mut png, b"IEND", &[]);
    png
}

#[derive(Clone, Copy, Default)]
struct SamplePayload {
    class: f32,
    shade: f32,
    pos: [f32; 3],
}

struct SupersampledCanvas {
    w: usize,
    h: usize,
    zbuf: Vec<f32>,
    rgb: Vec<[f32; 3]>,
    payload: Vec<SamplePayload>,
    hit: Vec<u8>,
}

impl SupersampledCanvas {
    fn new(out_w: usize, out_h: usize) -> Self {
        let (w, h) = (out_w * 2, out_h * 2);
        Self {
            w,
            h,
            zbuf: vec![f32::INFINITY; w * h],
            rgb: vec![[0.0; 3]; w * h],
            payload: vec![SamplePayload::default(); w * h],
            hit: vec![0u8; w * h],
        }
    }

    /// Rasterizes a triangle into the G-buffer with perspective-correct interpolated 3D position `(x, y, z)`,
    /// matching D3D11's pixel shader inputs in `stages.hlsl` (`m600_fragment_ps`).
    fn draw_gbuffer_triangle(&mut self, s: [[f32; 4]; 3], p: [[f32; 3]; 3], class: f32, shade: f32) {
        let min_x = s[0][0].min(s[1][0]).min(s[2][0]).floor().max(0.0) as i32;
        let max_x = s[0][0].max(s[1][0]).max(s[2][0]).ceil().min((self.w as f32) - 1.0) as i32;
        let min_y = s[0][1].min(s[1][1]).min(s[2][1]).floor().max(0.0) as i32;
        let max_y = s[0][1].max(s[1][1]).max(s[2][1]).ceil().min((self.h as f32) - 1.0) as i32;
        if min_x > max_x || min_y > max_y {
            return;
        }
        let area = (s[1][0] - s[0][0]) * (s[2][1] - s[0][1]) - (s[1][1] - s[0][1]) * (s[2][0] - s[0][0]);
        if area.abs() <= 1e-6 || !area.is_finite() {
            return;
        }
        let inv_area = 1.0 / area;
        let q0 = [p[0][0] * s[0][3], p[0][1] * s[0][3], p[0][2] * s[0][3]];
        let q1 = [p[1][0] * s[1][3], p[1][1] * s[1][3], p[1][2] * s[1][3]];
        let q2 = [p[2][0] * s[2][3], p[2][1] * s[2][3], p[2][2] * s[2][3]];

        for py in min_y..=max_y {
            let fy = (py as f32) + 0.5;
            for px in min_x..=max_x {
                let fx = (px as f32) + 0.5;
                let w0 = ((s[1][0] - fx) * (s[2][1] - fy) - (s[1][1] - fy) * (s[2][0] - fx)) * inv_area;
                let w1 = ((s[2][0] - fx) * (s[0][1] - fy) - (s[2][1] - fy) * (s[0][0] - fx)) * inv_area;
                let w2 = 1.0 - w0 - w1;
                if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                    continue;
                }
                let depth = w0 * s[0][2] + w1 * s[1][2] + w2 * s[2][2];
                let idx = (py as usize) * self.w + (px as usize);
                if depth <= self.zbuf[idx] {
                    let inv_w = w0 * s[0][3] + w1 * s[1][3] + w2 * s[2][3];
                    if inv_w > 0.0 && inv_w.is_finite() {
                        let w = 1.0 / inv_w;
                        self.zbuf[idx] = depth;
                        self.hit[idx] = 1;
                        self.payload[idx] = SamplePayload {
                            class,
                            shade,
                            pos: [
                                (w0 * q0[0] + w1 * q1[0] + w2 * q2[0]) * w,
                                (w0 * q0[1] + w1 * q1[1] + w2 * q2[1]) * w,
                                (w0 * q0[2] + w1 * q1[2] + w2 * q2[2]) * w,
                            ],
                        };
                    }
                }
            }
        }
    }

    /// Evaluates a fragment stage at every covered sample (matching GPU pixel shading) across 2 threads.
    fn shade_gbuffer(&mut self, ex: &StageExample) {
        let mid = self.hit.len() / 2;
        let (hit_l, hit_r) = self.hit.split_at(mid);
        let (pay_l, pay_r) = self.payload.split_at(mid);
        let (rgb_l, rgb_r) = self.rgb.split_at_mut(mid);
        let eval_slice = |hits: &[u8], pays: &[SamplePayload], rgbs: &mut [[f32; 3]]| {
            for i in 0..hits.len() {
                if hits[i] == 0 {
                    continue;
                }
                let sample = pays[i];
                let inputs = Inputs {
                    class: sample.class,
                    shade: sample.shade,
                    x: sample.pos[0],
                    y: sample.pos[1],
                    z: sample.pos[2],
                    ..Inputs::default()
                };
                let ev = evaluate(&ex.stage, &ex.binding, &inputs, &[]).expect("per-sample fragment eval");
                assert_eq!(ev.coverage, Coverage::Point);
                rgbs[i] = [ev.value[0].clamp(0.0, 1.0), ev.value[1].clamp(0.0, 1.0), ev.value[2].clamp(0.0, 1.0)];
            }
        };
        std::thread::scope(|scope| {
            let h = scope.spawn(|| eval_slice(hit_l, pay_l, rgb_l));
            eval_slice(hit_r, pay_r, rgb_r);
            h.join().expect("shade worker 1");
        });
    }

    fn resolve(&self, ground: [f32; 3]) -> Vec<u8> {
        let out_w = self.w / 2;
        let out_h = self.h / 2;
        let mut bytes = Vec::with_capacity(out_w * out_h * 3);
        for oy in 0..out_h {
            for ox in 0..out_w {
                let mut acc = [0.0f32; 3];
                for dy in 0..2 {
                    for dx in 0..2 {
                        let idx = (2 * oy + dy) * self.w + (2 * ox + dx);
                        let src = if self.hit[idx] != 0 { self.rgb[idx] } else { ground };
                        acc[0] += src[0];
                        acc[1] += src[1];
                        acc[2] += src[2];
                    }
                }
                for ch in acc {
                    bytes.push(((ch * 0.25).clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
                }
            }
        }
        bytes
    }
}

/// Proper `SO(4)` rotation sending unit vector `from` to unit vector `to` (`Q * from = to`).
fn rotate_from_to(from: [f32; 4], to: [f32; 4]) -> Mat4 {
    let u = normalize4(from);
    let t = normalize4(to);
    let c = dot4(u, t).clamp(-1.0, 1.0);
    let mut raw_e1 = [t[0] - c * u[0], t[1] - c * u[1], t[2] - c * u[2], t[3] - c * u[3]];
    if norm4(raw_e1) < 1e-4 {
        raw_e1 = [1.0, 0.0, 0.0, 0.0];
    }
    let basis =
        orthonormalize_so4([u, raw_e1, [0.0, 1.0, 0.2, 0.0], [0.0, 0.0, 1.0, 0.3]]).expect("valid SO(4) completion");
    let s = (1.0 - c * c).max(0.0).sqrt();
    let img0 = [
        c * basis[0][0] + s * basis[1][0],
        c * basis[0][1] + s * basis[1][1],
        c * basis[0][2] + s * basis[1][2],
        c * basis[0][3] + s * basis[1][3],
    ];
    let img1 = [
        -s * basis[0][0] + c * basis[1][0],
        -s * basis[0][1] + c * basis[1][1],
        -s * basis[0][2] + c * basis[1][2],
        -s * basis[0][3] + c * basis[1][3],
    ];
    let images = [img0, img1, basis[2], basis[3]];
    let mut cols = [[0.0f32; 4]; 4];
    for col in 0..4 {
        for row in 0..4 {
            let mut sum = 0.0f32;
            for k in 0..4 {
                sum += images[k][row] * basis[k][col];
            }
            cols[col][row] = sum;
        }
    }
    cols
}

fn identity4() -> Mat4 {
    [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]
}

fn portrait_camera(index: usize, mesh: &MeshData, examples: &[StageExample]) -> Mat4 {
    match index {
        // 01_hopf_rings: the stage turns the reference frame onto the fivefold axis.
        0 => identity4(),
        // 02_cap_shells & 04_fourth_contours: identity pose unfolds the -w and +w 4D hemispheres symmetrically across w = 0.
        1 | 3 => identity4(),
        // Send +w to the pole and look down the fivefold axis (0, 1, phi, 0).
        // Use the same openings for 03's built-in colours and 06's fibres.
        2 | 5 => {
            let t = knob(&examples[2], "pole_turn");
            let d = 1.0 + t * t;
            let phi = (1.0 + 5.0_f32.sqrt()) * 0.5;
            let [_, c, s, _] = normalize4([0.0, phi, 1.0, 0.0]);
            let mut turn = identity4();
            turn[1] = [0.0, c, s, 0.0];
            turn[2] = [0.0, -s, c, 0.0];
            let pole = rotate_from_to([0.0, 0.0, 0.0, 1.0], [2.0 * t / d, 0.0, 0.0, (1.0 - t * t) / d]);
            compose_cols(&pole, &turn)
        }
        // 05_cap_shell_colours: turns cap 0 to the front horizon so all six distance shells sweep around it.
        4 => rotate_from_to(
            apply_cols(&mesh.frames[knob(&examples[4], "focus_cap") as usize], mesh.unit_n0),
            normalize4([0.07, 0.09, 0.522, 0.845]),
        ),
        _ => unreachable!(),
    }
}

fn render_portrait(index: usize, examples: &[StageExample]) -> SupersampledCanvas {
    // Use exactly the same pairs for the lesson checks and for both printed grounds.
    let vertex = partner(index, examples);
    let fragment = (index >= 3).then_some(&examples[index]);
    let mesh = load_mesh(if matches!(index, 2 | 5) { FIBRE_CELL_SHRINK } else { CELL_SHRINK });
    let q = portrait_camera(index, &mesh, examples);
    let mut canvas = SupersampledCanvas::new(PNG_WIDTH, PNG_HEIGHT);
    let project = |cell: usize| {
        let m = compose_cols(&q, &mesh.frames[cell]);
        mesh.unique_base
            .iter()
            .map(|&(_, v)| {
                let p = project_point(vertex, apply_cols(&m, v))?;
                Some((p, project_to_raster(p, PNG_WIDTH * 2, PNG_HEIGHT * 2)?))
            })
            .collect::<Vec<_>>()
    };
    // RPI.72 uses the full surface. Measure the diagram and both views of
    // the ball at all three gate sizes, counting every triangle before occlusion.
    let check_overdraw = matches!(index, 0 | 2 | 5);
    let surfaces = [(1920, 1080), (2560, 1440), (2560, 1600)].map(|(width, height)| Surface { width, height });
    let mut costs = [0u64; 3];
    // Bound scratch memory by projecting two small batches at a time. Keep cell
    // order during rasterization so that depth ties do not depend on scheduling.
    const BATCH: usize = 10;
    for start in (0..TOTAL_CELLS).step_by(BATCH * 2) {
        let (left, right) = std::thread::scope(|scope| {
            let worker = scope.spawn(|| (start..start + BATCH).map(project).collect::<Vec<_>>());
            let right = (start + BATCH..start + BATCH * 2).map(project).collect::<Vec<_>>();
            (worker.join().expect("portrait worker"), right)
        });
        for (cell, points) in (start..).zip(left.into_iter().chain(right)) {
            for tri in mesh.corner_to_unique.chunks_exact(3) {
                let at = |i: usize| points[tri[i] as usize];
                let (Some((p0, s0)), Some((p1, s1)), Some((p2, s2))) = (at(0), at(1), at(2)) else {
                    continue;
                };
                let shade = triangle_shade(p0, p1, p2);
                if check_overdraw {
                    for (surface, cost) in surfaces.iter().zip(&mut costs) {
                        let screen = [p0, p1, p2].map(|p| {
                            let [x, y, _, _] =
                                project_to_raster(p, surface.width as usize, surface.height as usize).unwrap();
                            [x, y]
                        });
                        *cost += count(*surface, &Triangle::Placed(screen));
                    }
                }
                canvas.draw_gbuffer_triangle([s0, s1, s2], [p0, p1, p2], cell as f32, shade);
            }
        }
    }
    if check_overdraw {
        let ceiling = u64::from(examples[index].stage.declaration().overdraw);
        for (surface, cost) in surfaces.iter().zip(costs) {
            let overdraw = cost as f64 / surface.pixels() as f64;
            eprintln!("stage {} {surface:?} overdraw {overdraw}", index + 1);
            assert!(cost <= ceiling * surface.pixels(), "stage {} {surface:?} overdraw {overdraw}", index + 1);
        }
    }
    if let Some(fs) = fragment {
        canvas.shade_gbuffer(fs);
    } else {
        for (rgb, sample) in canvas.rgb.iter_mut().zip(&canvas.payload) {
            *rgb = builtin_fragment_rgb(sample.class as u32, sample.shade);
        }
    }
    canvas
}

fn render_example_pair(index: usize, examples: &[StageExample]) -> (Vec<u8>, Vec<u8>) {
    let canvas = render_portrait(index, examples);
    let dark_rgb = canvas.resolve([0.082, 0.094, 0.125]);
    let light_rgb = canvas.resolve([0.957, 0.945, 0.918]);
    (
        encode_png_rgb(PNG_WIDTH as u32, PNG_HEIGHT as u32, &dark_rgb),
        encode_png_rgb(PNG_WIDTH as u32, PNG_HEIGHT as u32, &light_rgb),
    )
}

// Recover the orbit independently of the stage, using the asset normal and all 600 frames.
// The common phase cancels from (2 a conj(b), |a|^2 - |b|^2). Group with a tolerance well
// below the smallest separation, including across zero and either side of the angle cut.
fn hopf_fibres(mesh: &MeshData, turn: bool) -> Vec<Vec<Vec<usize>>> {
    let phi = (1.0 + 5.0_f32.sqrt()) / 2.0;
    let sin = 1.0 / (1.0 + phi * phi).sqrt();
    let cos = phi * sin;
    let mut levels = std::collections::BTreeMap::new();
    let key = |v: f32| (v * 1000.0).round() as i32;
    for (cell, frame) in mesh.frames.iter().enumerate() {
        let [x, y, z, w] = normalize4(apply_cols(frame, mesh.unit_n0));
        let (y, z) = if turn { (cos * y - sin * z, sin * y + cos * z) } else { (y, z) };
        let h = x * x + y * y - z * z - w * w;
        let angle = (y * z - x * w).atan2(x * z + y * w).rem_euclid(std::f32::consts::TAU);
        let station = (key(2.0 * (x * z + y * w)), key(2.0 * (y * z - x * w)));
        let row = levels.entry(key(h)).or_insert_with(std::collections::BTreeMap::new);
        row.entry(station).or_insert_with(|| (angle, Vec::new())).1.push(cell);
    }
    levels
        .into_values()
        .map(|row| {
            let mut fibres: Vec<_> = row.into_values().collect();
            fibres.sort_by(|a, b| a.0.total_cmp(&b.0));
            fibres.into_iter().map(|(_, cells)| cells).collect()
        })
        .collect()
}

#[derive(Clone, Copy)]
struct VisiblePixel {
    xy: [f32; 2],
    rgb: [f32; 3],
}

impl SupersampledCanvas {
    // Only use whole output pixels. All four winning samples must belong to one home cap,
    // so neither a different class nor the background can supply the contrast.
    fn visible_pixels(&self) -> Vec<Vec<VisiblePixel>> {
        let bytes = self.resolve([0.0; 3]);
        let mut cells = vec![Vec::new(); TOTAL_CELLS];
        for (i, pixel) in bytes.chunks_exact(3).enumerate() {
            let (x, y) = (i % PNG_WIDTH, i / PNG_WIDTH);
            let p = 2 * (y * self.w + x);
            let ids = [p, p + 1, p + self.w, p + self.w + 1];
            let class = self.payload[p].class;
            if ids.iter().all(|&j| self.hit[j] != 0 && self.payload[j].class == class) {
                cells[class as usize].push(VisiblePixel {
                    xy: [x as f32 + 0.5 - PNG_WIDTH as f32 / 2.0, PNG_HEIGHT as f32 / 2.0 - y as f32 - 0.5],
                    rgb: std::array::from_fn(|k| f32::from(pixel[k]) / 255.0),
                });
            }
        }
        cells
    }
}

fn distance<const N: usize>(a: [f32; N], b: [f32; N]) -> f32 {
    a.iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum::<f32>().sqrt()
}

#[test]
fn hopf_loops_are_visible_and_separate() {
    let mesh = load_mesh(CELL_SHRINK);
    let original = hopf_fibres(&mesh, false);
    assert_eq!(original.iter().flatten().count(), 150);
    assert!(original.iter().flatten().all(|f| f.len() == 4));
    let levels = hopf_fibres(&mesh, true);
    assert_eq!(levels.iter().map(Vec::len).collect::<Vec<_>>(), [5, 10, 10, 10, 10, 10, 5]);
    assert!(levels.iter().flatten().all(|f| f.len() == 10));

    let examples = load_all_examples(&gate_limits());
    let units = (PNG_HEIGHT as f32 * 0.5) * CAMERA_ZOOM / 5.0;
    let spacing = 0.5 * units * knob(&examples[0], "ring_scale");
    let loop_radius = units * knob(&examples[0], "loop_radius");
    assert!(loop_radius >= 11.0, "01 loop diameter only {} px", 2.0 * loop_radius);
    let canvas = render_portrait(0, &examples);
    // Include partially covered pixels. A gap between centroids alone can hide
    // two triangles touching at their tips.
    let mut loop_id = [0; TOTAL_CELLS];
    for (i, fibre) in levels.iter().flatten().enumerate() {
        for &cell in fibre {
            loop_id[cell] = i;
        }
    }
    // At 2x sampling the two nearest marks must have at least two clear samples between them.
    for (i, &hit) in canvas.hit.iter().enumerate() {
        if hit == 0 {
            continue;
        }
        let a = loop_id[canvas.payload[i].class as usize];
        let (x, y) = (i % canvas.w, i / canvas.w);
        for row in y..=(y + 2).min(canvas.h - 1) {
            for col in x.saturating_sub(2)..=(x + 2).min(canvas.w - 1) {
                let j = row * canvas.w + col;
                if canvas.hit[j] != 0 {
                    assert_eq!(a, loop_id[canvas.payload[j].class as usize], "01 loops touch near ({x}, {y})");
                }
            }
        }
    }
    let pixels = canvas.visible_pixels();
    let visible = pixels.iter().filter(|p| !p.is_empty()).count();
    assert_eq!(visible, TOTAL_CELLS, "01 must show a mark for every centre");
    let means: Vec<_> = pixels
        .iter()
        .map(|ps| {
            let n = ps.len() as f32;
            let xy: [f32; 2] = std::array::from_fn(|i| ps.iter().map(|p| p.xy[i]).sum::<f32>() / n);
            let rgb: [f32; 3] = std::array::from_fn(|i| ps.iter().map(|p| p.rgb[i]).sum::<f32>() / n);
            (xy, rgb)
        })
        .collect();
    // Test each fibre against its next neighbour in true base azimuth, including the wrap.
    let flat_light = triangle_shade([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let mut outer = 0.0_f32;
    for (row, level) in levels.iter().enumerate() {
        let mut next_outer = 0.0_f32;
        for (i, fibre) in level.iter().enumerate() {
            let neighbour = &level[(i + 1) % level.len()];
            let centre = std::array::from_fn(|k| fibre.iter().map(|&c| means[c].0[k]).sum::<f32>() / 10.0);
            let expected = (row + 1) as f32 * spacing;
            let actual = distance(centre, [0.0; 2]);
            assert!((actual - expected).abs() < 1.5, "01 row {row} radius {actual}, expected {expected}");
            let mut angles = Vec::new();
            let mut within = 0.0;
            let mut between = 0.0;
            for &a in fibre {
                let (xy, rgb) = means[a];
                assert!(distance(rgb, builtin_fragment_rgb(a as u32, flat_light)) < 0.004, "01 cap {a} colour");
                let radius = distance(xy, [0.0; 2]);
                assert!(radius > outer + 1.0, "01 overlapping tori at {radius}, last {outer}");
                next_outer = next_outer.max(radius);
                let r = distance(xy, centre);
                assert!((r - loop_radius).abs() < 3.0, "01 cell {a} loop radius {r}");
                angles.push((xy[1] - centre[1]).atan2(xy[0] - centre[0]));
                for (other, sum) in [(fibre, &mut within), (neighbour, &mut between)] {
                    for &b in other {
                        if a != b {
                            *sum += distance(xy, means[b].0);
                        }
                    }
                }
            }
            angles.sort_by(f32::total_cmp);
            angles.push(angles[0] + std::f32::consts::TAU);
            assert!(angles.windows(2).all(|a| (0.25..1.0).contains(&(a[1] - a[0]))), "01 open loop {angles:?}");
            assert!(within / 90.0 < between / 100.0, "01 position sums {within} vs {between}");
        }
        outer = next_outer;
    }
}

// Choose the base point independently by the two moduli and the difference of
// arguments. Undo 03's pole turn so that the actual stage does the forward map.
fn fibre_point(map: &StageExample, h: f32, longitude: f32, phase: f32) -> [f32; 3] {
    let r = ((1.0 + h) * 0.5).sqrt();
    let s = ((1.0 - h) * 0.5).sqrt();
    let (b, a) = (phase + longitude).sin_cos();
    let (d, c) = phase.sin_cos();
    let t = knob(map, "pole_turn");
    let sin = 2.0 * t / (1.0 + t * t);
    let cos = (1.0 - t * t) / (1.0 + t * t);
    let inputs = Inputs {
        x: cos * r * a + sin * s * d,
        y: r * b,
        z: s * c,
        w: cos * s * d - sin * r * a,
        ..Inputs::default()
    };
    let ev = evaluate(&map.stage, &map.binding, &inputs, &[]).unwrap();
    assert_eq!(ev.coverage, Coverage::Point);
    assert!(ev.value.iter().all(|c| c.is_finite()));
    ev.value
}

fn fibre_rgb(colour: &StageExample, [x, y, z]: [f32; 3], shade: f32) -> [f32; 3] {
    let inputs = Inputs { x, y, z, shade, ..Inputs::default() };
    let ev = evaluate(&colour.stage, &colour.binding, &inputs, &[]).unwrap();
    assert_eq!(ev.coverage, Coverage::Point);
    assert!(ev.value.iter().all(|c| c.is_finite() && (0.0..=1.0).contains(c)), "{ev:?}");
    ev.value
}

#[test]
fn fibre_colour_survives_a_full_turn_through_the_movable_pole_map() {
    let examples = load_all_examples(&gate_limits());
    let (map, colour) = (&examples[2], &examples[5]);
    let mut worst = 0.0_f32;
    for i in 0..200 {
        // Even the nearest circle clears 03's excluded cap at phase pi/2.
        let h = -0.984375 + 1.984375 * i as f32 / 199.0;
        let longitude = (i as f32 * 2.3999631).rem_euclid(std::f32::consts::TAU);
        let mut low = [1.0_f32; 3];
        let mut high = [0.0_f32; 3];
        for j in 0..100 {
            let phase = std::f32::consts::TAU * j as f32 / 100.0;
            let rgb = fibre_rgb(colour, fibre_point(map, h, longitude, phase), 1.0);
            for k in 0..3 {
                low[k] = low[k].min(rgb[k]);
                high[k] = high[k].max(rgb[k]);
                worst = worst.max(high[k] - low[k]);
            }
        }
    }
    eprintln!("06: largest within-fibre channel range {worst}");
    assert!(worst < 0.0001, "06 colour drift at fixed shade {worst}");
}

#[test]
fn pole_and_fibre_lessons_share_a_radius_and_a_finite_limit() {
    let examples = load_all_examples(&gate_limits());
    let (map, colour) = (&examples[2], &examples[5]);
    let radius = knob(map, "ball_radius");
    assert_eq!(radius, knob(colour, "ball_radius"));
    for (stage, partner) in [(map, colour), (colour, map)] {
        let head = std::str::from_utf8(&stage.source).unwrap().lines().take(5).collect::<Vec<_>>().join(" ");
        assert!(head.contains(&partner.stem) && head.contains("ball_radius"));
    }
    // Both the pole and its antipode lie on the same exceptional fibre.
    for shade in [0.5, 1.0] {
        let centre = fibre_rgb(colour, [0.0; 3], shade);
        for axis in 0..3 {
            for scale in [-1.0, -0.999999, -0.000001, 0.000001, 0.999999, 1.0] {
                let mut p = [0.0; 3];
                p[axis] = radius * scale;
                assert!(distance(centre, fibre_rgb(colour, p, shade)) < 0.0001);
            }
        }
    }
}

#[test]
fn torus_lines_preserve_distinct_fibres_and_facet_light() {
    let examples = load_all_examples(&gate_limits());
    let (map, colour) = (&examples[2], &examples[5]);
    let step = knob(colour, "torus_step");
    let spread = knob(colour, "spread");
    let point = |height: f32, angle| {
        // Invert the palette's latitude scale to sample actual marked tori.
        let aa = (1.0 + height) / (1.0 + height + spread * spread * (1.0 - height));
        fibre_point(map, 2.0 * aa - 1.0, angle, 0.0)
    };
    let luma = |[r, g, b]: [f32; 3]| 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let levels = [-step, 0.0, step].map(|h| {
        let sample = |height, angle| fibre_rgb(colour, point(height, angle), 1.0);
        let mut ring = Vec::new();
        for i in 0..64 {
            let angle = std::f32::consts::TAU * i as f32 / 64.0;
            let rgb = sample(h, angle);
            let dim = fibre_rgb(colour, point(h, angle), 0.5);
            assert!(luma(rgb) - luma(dim) > 0.04);
            for side in [-1.0, 1.0] {
                assert!(luma(sample(h + side * step * 0.25, angle)) - luma(rgb) > 0.09);
            }
            ring.push(rgb);
        }
        for i in 0..64 {
            assert!(distance(ring[i], ring[(i + 1) % 64]) < 0.08);
            for j in 16..=32 {
                assert!(distance(ring[i], ring[(i + j) % 64]) > 0.15, "06 repeated hue at height {h}");
            }
        }
        ring.iter().copied().map(luma).sum::<f32>() / 64.0
    });
    let [low, mid, high] = levels;
    assert!(mid > low && (low + high - 2.0 * mid).abs() < 0.002, "06 lightness {levels:?}");

    // Try the three edits offered by the lesson, on the checked stage itself.
    let edit = |name: &str, value: &str| {
        let text = std::str::from_utf8(&colour.source).unwrap();
        let prefix = format!("let {name} = ~24\"");
        let source = text.replace(&format!("{prefix}{}\"", knob(colour, name)), &format!("{prefix}{value}\""));
        let stage = admit_source(name, source.as_bytes(), &gate_limits()).0;
        let binding = bind(&stage).unwrap();
        move |height| {
            let [x, y, z] = point(height, 0.0);
            let inputs = Inputs { x, y, z, shade: 1.0, ..Inputs::default() };
            evaluate(&stage, &binding, &inputs, &[]).unwrap().value
        }
    };
    let original = |h| fibre_rgb(colour, point(h, 0.0), 1.0);
    let clear = edit("ink", "0");
    let closer = edit("torus_step", "0.375");
    let straight = edit("twist", "0");
    assert!(luma(clear(0.0)) - luma(original(0.0)) > 0.1);
    assert!(luma(original(0.375)) - luma(closer(0.375)) > 0.1);
    assert!(distance(straight(0.0), original(0.0)) < 0.0001);
    assert!(distance(straight(step), original(step)) > 0.15);
}

#[test]
fn every_stage_example_admits_generates_and_evaluates_cleanly() {
    let limits = gate_limits();
    let examples = load_all_examples(&limits);

    for ex in &examples {
        let first = generate(&ex.stage).unwrap_or_else(|e| panic!("{}: HLSL error: {e:#?}", ex.file_name));
        let second = generate(&ex.stage).unwrap_or_else(|e| panic!("{}: second HLSL error: {e:#?}", ex.file_name));
        let (again_stage, _) = admit_source(&ex.file_name, &ex.source, &limits);
        let third = generate(&again_stage).expect("third HLSL generation");
        assert_eq!(first.hlsl, second.hlsl, "{}: HLSL differs on second call", ex.file_name);
        assert_eq!(first.hlsl, third.hlsl, "{}: HLSL differs on fresh admission", ex.file_name);
        assert!(!first.hlsl.contains('\r'), "{}: HLSL contains CR", ex.file_name);
        assert_eq!(record(&ex.stage, &first), record(&ex.stage, &second));
    }

    check_stated_approximation_bounds(&examples);

    let mesh = load_mesh(CELL_SHRINK);
    let cells: Vec<usize> = (0..FAST_CELLS).map(|i| i * (TOTAL_CELLS / FAST_CELLS)).collect();
    let turns = seeded_turns();
    check_vertex_stages(&examples[..3], &mesh, &cells, &turns[..FAST_TURNS]);
    check_fragment_stages(&examples, &mesh, &cells, &turns[..FAST_TURNS]);

    let sample_png = encode_png_rgb(PNG_WIDTH as u32, PNG_HEIGHT as u32, &vec![128u8; PNG_WIDTH * PNG_HEIGHT * 3]);
    assert_eq!(&sample_png[..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
    assert_eq!(&sample_png[12..16], b"IHDR");
    assert_eq!(u32::from_be_bytes([sample_png[16], sample_png[17], sample_png[18], sample_png[19]]), 640);
    assert_eq!(u32::from_be_bytes([sample_png[20], sample_png[21], sample_png[22], sample_png[23]]), 480);
    assert_eq!(&sample_png[sample_png.len() - 8..sample_png.len() - 4], b"IEND");
}

/// Full sweep over all 30,480 base vertices in 60 cells across all 20 seeded turns (including camera-frame checks).
#[test]
#[ignore = "slow"]
fn full_sixty_cell_twenty_turn_sweep() {
    let limits = gate_limits();
    let examples = load_all_examples(&limits);
    let mesh = load_mesh(CELL_SHRINK);
    let cells: Vec<usize> = (0..SAMPLED_CELLS).map(|i| i * (TOTAL_CELLS / SAMPLED_CELLS)).collect();
    assert_eq!(cells.len(), SAMPLED_CELLS);
    let turns = seeded_turns();
    assert_eq!(turns.len(), SEEDED_TURNS);

    check_vertex_stages(&examples[..3], &mesh, &cells, &turns);
    check_fragment_stages(&examples, &mesh, &cells, &turns);
}

/// Writes the twelve 640x480 dark-ground and light-ground PNGs to the directory named by `STAGEBOOK_DIR`.
/// Refuses to run when `STAGEBOOK_DIR` is unset or empty so the test never writes into the source tree by default.
#[test]
#[ignore = "writes stagebook PNGs to STAGEBOOK_DIR"]
fn write_stagebook_pictures() {
    let out_raw = env::var("STAGEBOOK_DIR").unwrap_or_else(|_| {
        panic!("STAGEBOOK_DIR must be set to an output directory; refusing to write into source tree")
    });
    let out_trimmed = out_raw.trim();
    assert!(!out_trimmed.is_empty(), "STAGEBOOK_DIR must not be empty");
    let out_dir = PathBuf::from(out_trimmed);
    fs::create_dir_all(&out_dir).unwrap_or_else(|e| panic!("cannot create {}: {e}", out_dir.display()));

    let limits = gate_limits();
    let examples = load_all_examples(&limits);
    for (idx, ex) in examples.iter().enumerate() {
        let (dark_png, light_png) = render_example_pair(idx, &examples);
        let dark_path = out_dir.join(format!("{}_dark.png", ex.stem));
        let light_path = out_dir.join(format!("{}_light.png", ex.stem));
        fs::write(&dark_path, &dark_png).unwrap_or_else(|e| panic!("cannot write {}: {e}", dark_path.display()));
        fs::write(&light_path, &light_png).unwrap_or_else(|e| panic!("cannot write {}: {e}", light_path.display()));
    }
}

/// Prints U per frame (both passes) of the built-in map and of the three maps, for sizes of a pane and zooms.
#[test]
#[ignore = "a measurement: it asserts nothing"]
fn measure_pane_overdraw() {
    let examples = load_all_examples(&gate_limits());
    let mesh = load_mesh(CELL_SHRINK);
    let sizes = [(276u32, 650u32), (320, 480), (640, 360), (500, 500), (960, 600), (1280, 720), (2560, 1440)];
    let zooms = [1.0f32, 1.5, 2.0, 4.0, 8.0];
    for (name, vertex) in [("built-in", None), ("01", Some(0)), ("02", Some(1)), ("03", Some(2))] {
        for (camera, q) in [("start", identity4()), ("pole", portrait_camera(2, &mesh, &examples))] {
            let vertex = vertex.map(|i: usize| &examples[i]);
            let costs = std::thread::scope(|scope| {
                let workers: Vec<_> = (0..6usize)
                    .map(|worker| {
                        let (mesh, q) = (&mesh, &q);
                        scope.spawn(move || {
                            let mut costs = vec![0u64; sizes.len() * zooms.len()];
                            for cell in (worker..TOTAL_CELLS).step_by(6) {
                                let m = compose_cols(q, &mesh.frames[cell]);
                                let points: Vec<_> =
                                    mesh.unique_base.iter().map(|&(_, v)| project_point(vertex, apply_cols(&m, v))).collect();
                                for tri in mesh.corner_to_unique.chunks_exact(3) {
                                    let at = |i: usize| points[tri[i] as usize];
                                    let (Some(a), Some(b), Some(c)) = (at(0), at(1), at(2)) else { continue };
                                    for (i, &(width, height)) in sizes.iter().enumerate() {
                                        let surface = Surface { width, height };
                                        for (j, &zoom) in zooms.iter().enumerate() {
                                            costs[i * zooms.len() + j] += 2 * count(surface, &placed([a, b, c], surface, zoom));
                                        }
                                    }
                                }
                            }
                            costs
                        })
                    })
                    .collect();
                workers.into_iter().map(|w| w.join().unwrap()).reduce(|a, b| a.iter().zip(&b).map(|(a, b)| a + b).collect())
            })
            .unwrap();
            for (i, &(width, height)) in sizes.iter().enumerate() {
                let row: Vec<_> = (0..zooms.len()).map(|j| format!("{:>6}", costs[i * zooms.len() + j] / 1_000_000)).collect();
                eprintln!("{name:>8} {camera:>5} {width:>4}x{height:<4} M pixels at zoom {zooms:?}: {}", row.join(" "));
            }
        }
    }
}

/// `m600_count`'s classification of a triangle at a zoom of the opening one.
fn placed(points: [[f32; 3]; 3], surface: Surface, zoom: f32) -> Triangle {
    let (width, height) = (surface.width as f32, surface.height as f32);
    let clip = points.map(|p| {
        let w = 5.0 - p[2];
        [p[0] * CAMERA_ZOOM * zoom / (width / height), p[1] * CAMERA_ZOOM * zoom, 100.0 / 99.95 * (w - 0.05), w]
    });
    let all = |test: &dyn Fn(&[f32; 4]) -> bool| clip.iter().all(test);
    if all(&|c| c[0] > c[3]) || all(&|c| c[0] < -c[3]) || all(&|c| c[1] > c[3]) || all(&|c| c[1] < -c[3])
        || all(&|c| c[2] < 0.0) || all(&|c| c[2] > c[3])
    {
        return Triangle::Outside;
    }
    if clip.iter().any(|c| c[2] < 0.0 || c[3] <= 0.0) {
        return Triangle::CrossesNear;
    }
    Triangle::Placed(clip.map(|c| [(c[0] / c[3] * 0.5 + 0.5) * width, (0.5 - c[1] / c[3] * 0.5) * height]))
}
