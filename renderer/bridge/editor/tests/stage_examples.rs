//! Checks the six solver stage examples in `src/examples/stages/` and renders their stagebook PNGs.
//!
//! Why this test lives in `c600-shell-editor` (`renderer/bridge/editor/tests/stage_examples.rs`) without a new
//! dependency: this crate owns `src/examples/stages/` and already depends on `c600-editor`, `c600-module`,
//! `c600-check`, `c600-digest` and `c600-kernel`, with `c600-display` and `c600-render` in `dev-dependencies`.
//! `c600_editor::diagnose` checks each `.6cs` source and names its stage module, and `c600_module::resolve` with
//! `c600_module::verify` parses and lowers the source into a `Program` without adding `c600-syntax` or `c600-ir`.

use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use c600_check::{admit_stage, CheckedStage, StageLimits};
use c600_digest::{sha256, sha256_hex};
use c600_display::plan::StageKind;
use c600_display::produce::{GeometryInput, VERTICES};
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
    /// Cell 0's unit normal in world coordinates.
    cell0_normal: [f32; 4],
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

fn load_mesh() -> MeshData {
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
            v[k] = (n0[k] + CELL_SHRINK * (center_k - n0[k]) + CELL_SHRINK * STICKER_SHRINK * (vertex_k - center_k))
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
    let cell0_normal = apply_cols(&frames[0], unit_n0);

    MeshData { unique_base, multiplicity, corner_to_unique, raw_corners, frames, cell0_normal }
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
fn project_to_ndc(p: [f32; 3]) -> Option<[f32; 4]> {
    let w = 5.0 - p[2];
    if !w.is_finite() || w <= 0.05 {
        return None;
    }
    let clip_x = p[0] * CAMERA_ZOOM / ASPECT;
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
    let ndc = project_to_ndc(p)?;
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

/// Scale-normalized RMS distance between two 3D point clouds on their shared finite points.
fn normalized_cloud_distance(a: &[Option<[f32; 3]>], b: &[Option<[f32; 3]>], weights: &[u32]) -> f64 {
    let mut sum_a2 = 0.0f64;
    let mut sum_b2 = 0.0f64;
    let mut total_w = 0.0f64;
    for ((pa, pb), &w) in a.iter().zip(b).zip(weights) {
        if let (Some(va), Some(vb)) = (pa, pb) {
            let wf = f64::from(w);
            sum_a2 += wf * (f64::from(va[0]).powi(2) + f64::from(va[1]).powi(2) + f64::from(va[2]).powi(2));
            sum_b2 += wf * (f64::from(vb[0]).powi(2) + f64::from(vb[1]).powi(2) + f64::from(vb[2]).powi(2));
            total_w += wf;
        }
    }
    assert!(total_w > 0.0, "no shared finite points between two projections");
    let rms_a = (sum_a2 / total_w).sqrt().max(1e-12);
    let rms_b = (sum_b2 / total_w).sqrt().max(1e-12);
    let mut diff_pos = 0.0f64;
    let mut diff_neg = 0.0f64;
    for ((pa, pb), &w) in a.iter().zip(b).zip(weights) {
        if let (Some(va), Some(vb)) = (pa, pb) {
            let wf = f64::from(w);
            for k in 0..3 {
                let na = f64::from(va[k]) / rms_a;
                let nb = f64::from(vb[k]) / rms_b;
                diff_pos += wf * (na - nb).powi(2);
                diff_neg += wf * (na + nb).powi(2);
            }
        }
    }
    (diff_pos / total_w).sqrt().min((diff_neg / total_w).sqrt())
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
                                let ndc = project_to_ndc(eval.value).unwrap_or_else(|| {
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
                        d > 0.35,
                        "projections {a} and {b} give nearly the same picture (normalized RMS diff = {d:.4})"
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
    assert!(min_dist > 0.35, "minimum pairwise projection distance {min_dist:.4} too small");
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

/// Evaluates fragment stages on their natural geometry (`04_fourth_contours` on `02_cap_shells`, `05` and `06` on
/// the built-in projection) and also verifies `04_fourth_contours` stays bounded and calm on the built-in projection.
fn check_fragment_stages(
    examples: &[StageExample],
    paired_for_04: &StageExample,
    mesh: &MeshData,
    cells: &[usize],
    turns: &[Mat4],
) {
    let indexed: Vec<(usize, &Mat4)> = turns.iter().enumerate().collect();
    let split = indexed.len() / 2;
    let (first_half, second_half) = indexed.split_at(split);

    let run_slice = |slice: &[(usize, &Mat4)]| -> Vec<FragmentStats> {
        let mut stats: Vec<FragmentStats> = (0..examples.len()).map(|_| FragmentStats::default()).collect();
        let u_len = mesh.unique_base.len();

        for &(turn_idx, q) in slice {
            for &cell in cells {
                let m = compose_cols(q, &mesh.frames[cell]);
                let builtin_unique: Vec<[f32; 3]> = mesh
                    .unique_base
                    .iter()
                    .map(|&(_, v)| {
                        let world = apply_cols(&m, v);
                        builtin_project(world).expect("built-in projection is finite on the 600-cell")
                    })
                    .collect();

                let stereo_unique: Vec<Option<[f32; 3]>> = mesh
                    .unique_base
                    .iter()
                    .map(|&(_, v)| {
                        let world = apply_cols(&m, v);
                        let inputs = Inputs { x: world[0], y: world[1], z: world[2], w: world[3], ..Inputs::default() };
                        let eval = evaluate(&paired_for_04.stage, &paired_for_04.binding, &inputs, &[])
                            .expect("paired vertex eval");
                        (eval.coverage == Coverage::Point).then_some(eval.value)
                    })
                    .collect();

                let mut builtin_shade = vec![0.75f32; u_len];
                let mut stereo_shade = vec![0.75f32; u_len];
                for tri in 0..BASE_TRIANGLES {
                    let i0 = mesh.corner_to_unique[3 * tri] as usize;
                    let i1 = mesh.corner_to_unique[3 * tri + 1] as usize;
                    let i2 = mesh.corner_to_unique[3 * tri + 2] as usize;
                    let sh = triangle_shade(builtin_unique[i0], builtin_unique[i1], builtin_unique[i2]);
                    builtin_shade[i0] = sh;
                    builtin_shade[i1] = sh;
                    builtin_shade[i2] = sh;
                    if let (Some(p0), Some(p1), Some(p2)) = (stereo_unique[i0], stereo_unique[i1], stereo_unique[i2]) {
                        let ssh = triangle_shade(p0, p1, p2);
                        stereo_shade[i0] = ssh;
                        stereo_shade[i1] = ssh;
                        stereo_shade[i2] = ssh;
                    }
                }

                for (si, ex) in examples.iter().enumerate() {
                    let st = &mut stats[si];
                    let mut unique_rgb: Vec<Option<[f32; 3]>> = Vec::with_capacity(u_len);
                    for (ui, &(local, _)) in mesh.unique_base.iter().enumerate() {
                        let class = slot_class(turn_idx, cell, local);
                        let (pos_opt, shade) = if si == 0 {
                            // Also check 04 stays valid in [0, 1] if paired with the built-in projection.
                            let bp = builtin_unique[ui];
                            let bi = Inputs {
                                class,
                                shade: builtin_shade[ui],
                                x: bp[0],
                                y: bp[1],
                                z: bp[2],
                                ..Inputs::default()
                            };
                            let be = evaluate(&ex.stage, &ex.binding, &bi, &[]).expect("04 builtin eval");
                            assert_eq!(be.coverage, Coverage::Point);
                            assert!(be.value.iter().all(|c| c.is_finite() && (0.0..=1.0).contains(c)));
                            (stereo_unique[ui], stereo_shade[ui])
                        } else {
                            (Some(builtin_unique[ui]), builtin_shade[ui])
                        };
                        let Some(p) = pos_opt else {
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
        assert!(
            calm_fraction >= 0.85 && mean_edge_diff <= 0.06,
            "{}: neighbouring points flicker (calm_fraction={calm_fraction:.4}, mean_edge_diff={mean_edge_diff:.4})",
            examples[si].file_name
        );
    }
}

/// Checks every numerical claim stated in the six stage headers directly in binary32 by evaluating the stages.
fn check_stated_approximation_bounds(examples: &[StageExample]) {
    // 01_hopf_rings: evaluate stage directly on non-unit 4D inputs to verify 4-step 4D norm and 5-step zw_rad in f32.
    let hopf = &examples[0];
    let mut max_hopf_err = 0.0f64;
    for si in 0..=35 {
        let r_scale = (0.90f64 + (si as f64) * 0.01).sqrt();
        for ri in 1..=20 {
            let r_zw = 0.125 + (ri as f64) * 0.042;
            let r_xy = (1.0 - r_zw * r_zw).max(0.0).sqrt();
            let (ct, st) = (0.6f64, 0.8f64);
            let (cp, sp) = (0.8f64, 0.6f64);
            let inputs = Inputs {
                x: (r_scale * r_xy * ct) as f32,
                y: (r_scale * r_xy * st) as f32,
                z: (r_scale * r_zw * cp) as f32,
                w: (r_scale * r_zw * sp) as f32,
                ..Inputs::default()
            };
            let eval = evaluate(&hopf.stage, &hopf.binding, &inputs, &[]).expect("01 eval");
            assert_eq!(eval.coverage, Coverage::Point);
            let exact_norm = (f64::from(inputs.x).powi(2)
                + f64::from(inputs.y).powi(2)
                + f64::from(inputs.z).powi(2)
                + f64::from(inputs.w).powi(2))
            .sqrt();
            let ux = f64::from(inputs.x) / exact_norm;
            let uy = f64::from(inputs.y) / exact_norm;
            let uz = f64::from(inputs.z) / exact_norm;
            let uw = f64::from(inputs.w) / exact_norm;
            let exact_zw = (uz * uz + uw * uw).sqrt();
            let rx = 2.25 * (ux * uz + uy * uw) / exact_zw;
            let ry = 2.25 * (uy * uz - ux * uw) / exact_zw;
            let rz = 0.625 * (uz * uz + uw * uw - ux * ux - uy * uy) + 0.125 * (uw + 0.375 * uz);
            let exact_y = ry;
            let exact_z = rz;
            max_hopf_err = max_hopf_err
                .max((f64::from(eval.value[0]) - rx).abs())
                .max((f64::from(eval.value[1]) - exact_y).abs())
                .max((f64::from(eval.value[2]) - exact_z).abs());
        }
    }
    assert!(max_hopf_err < 2e-6, "01_hopf_rings f32 position error {max_hopf_err} >= 2e-6");

    // 02_cap_shells: evaluate stage directly for 4-step 4D norm (w = 0 -> out_y = 0.375 * y / ||q||) and rational x = 6w/(1+|w|).
    let cap_shells = &examples[1];
    let mut max_norm02_err = 0.0f64;
    for i in 0..=350 {
        let r_sq = 0.90f64 + (i as f64) * 0.001;
        let y_in = r_sq.sqrt() as f32;
        let inputs = Inputs { x: 0.0, y: y_in, z: 0.0, w: 0.0, ..Inputs::default() };
        let eval = evaluate(&cap_shells.stage, &cap_shells.binding, &inputs, &[]).expect("02 norm eval");
        assert_eq!(eval.coverage, Coverage::Point);
        let implied_norm = 0.375 * f64::from(y_in) / f64::from(eval.value[1]);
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
        let exact_x = 6.0 * u / (1.0 + u.abs());
        max_hemi_err = max_hemi_err.max((f64::from(eval.value[0]) - exact_x).abs());
    }
    assert!(max_hemi_err < 2e-6, "02_cap_shells f32 unfolding error {max_hemi_err} >= 2e-6");

    // 03_movable_pole: evaluate stage directly on non-unit 4D inputs to verify 4-step 4D norm and 6-step r3 in f32.
    let stereo = &examples[2];
    let pole_turn = 0.75f64;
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
            let fac = 2.25 / ((1.0 - tw_ex) + r3);
            max_stereo_err = max_stereo_err
                .max((f64::from(eval.value[0]) - fac * tx).abs())
                .max((f64::from(eval.value[1]) - fac * uy).abs())
                .max(f64::from(eval.value[2]).abs());
        }
    }
    assert!(max_stereo_err < 2e-6, "03_movable_pole f32 compactified stereographic error {max_stereo_err} >= 2e-6");

    // 04_fourth_contours paired with 02_cap_shells: verify w = x / (6 - |x|) recovers unit_w exactly to f32 rounding.
    let contours = &examples[3];
    for step in -4..=4 {
        let target_w = (step as f64) * 0.2;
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
        let recovered_w = f64::from(p[0]) / (6.0 - f64::from(p[0]).abs());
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
    let safe_shell = 0.375f64;
    let at_zero = evaluate(
        &cap_cols.stage,
        &cap_cols.binding,
        &Inputs { class: 1.0, shade: 1.0, x: 0.0, y: 0.0, z: 1.625, ..Inputs::default() },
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
                &Inputs { class: 1.0, shade: 1.0, x: d as f32, y: 0.0, z: 1.625, ..Inputs::default() },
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

    // 06_soft_depth_light: evaluate stage directly on all 600 cap classes (0..599) to verify 600 distinct hues.
    let depth_light = &examples[5];
    let mut distinct_rgb: HashSet<[u32; 3]> = HashSet::with_capacity(TOTAL_CELLS);
    for c in 0..TOTAL_CELLS {
        let ev = evaluate(
            &depth_light.stage,
            &depth_light.binding,
            &Inputs { class: c as f32, shade: 1.0, x: 0.0, y: 0.0, z: 1.875, ..Inputs::default() },
            &[],
        )
        .expect("06 cap hue eval");
        assert_eq!(ev.coverage, Coverage::Point);
        distinct_rgb.insert([ev.value[0].to_bits(), ev.value[1].to_bits(), ev.value[2].to_bits()]);
    }
    assert_eq!(distinct_rgb.len(), TOTAL_CELLS, "06_soft_depth_light must give all 600 caps distinct colours");
    let near = evaluate(
        &depth_light.stage,
        &depth_light.binding,
        &Inputs { class: 0.0, shade: 1.0, x: 0.0, y: 0.0, z: 1.875, ..Inputs::default() },
        &[],
    )
    .expect("06 near")
    .value;
    let far = evaluate(
        &depth_light.stage,
        &depth_light.binding,
        &Inputs { class: 0.0, shade: 1.0, x: 0.0, y: 0.0, z: -1.5, ..Inputs::default() },
        &[],
    )
    .expect("06 far")
    .value;
    assert!(near[0] - far[0] > 0.35, "06 depth fade too weak between front and back: near={near:?}, far={far:?}");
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

    fn draw_flat_triangle(&mut self, s: [[f32; 4]; 3], color: [f32; 3]) {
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
                    self.zbuf[idx] = depth;
                    self.hit[idx] = 1;
                    self.rgb[idx] = color;
                }
            }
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

/// An `SU(2)` rotation in `SO(4)` acting on `(x + i y, z + i w)`.
fn su2_camera(yaw: f32, pitch: f32, roll_x: f32) -> Mat4 {
    let mul_c = |(ar, ai): (f32, f32), (br, bi): (f32, f32)| (ar * br - ai * bi, ar * bi + ai * br);
    let add_c = |(ar, ai): (f32, f32), (br, bi): (f32, f32)| (ar + br, ai + bi);
    let su2_step = |a: (f32, f32), b: (f32, f32), (z1, z2): ((f32, f32), (f32, f32))| {
        let nb = (-b.0, b.1);
        let ca = (a.0, -a.1);
        (add_c(mul_c(a, z1), mul_c(nb, z2)), add_c(mul_c(b, z1), mul_c(ca, z2)))
    };
    let apply = |v: [f32; 4]| -> [f32; 4] {
        let mut state = ((v[0], v[1]), (v[2], v[3]));
        state = su2_step(((0.5 * yaw).cos(), (0.5 * yaw).sin()), (0.0, 0.0), state);
        state = su2_step(((0.5 * pitch).cos(), 0.0), ((0.5 * pitch).sin(), 0.0), state);
        state = su2_step(((0.5 * roll_x).cos(), 0.0), (0.0, (0.5 * roll_x).sin()), state);
        [(state.0).0, (state.0).1, (state.1).0, (state.1).1]
    };
    [apply([1.0, 0.0, 0.0, 0.0]), apply([0.0, 1.0, 0.0, 0.0]), apply([0.0, 0.0, 1.0, 0.0]), apply([0.0, 0.0, 0.0, 1.0])]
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

fn portrait_camera(index: usize, mesh: &MeshData) -> Mat4 {
    match index {
        // 01_hopf_rings: identity pose keeps the 150 four-cell Hopf fibres aligned cleanly on the 25 Clifford rings.
        0 => identity4(),
        // 02_cap_shells & 04_fourth_contours: identity pose unfolds the -w and +w 4D hemispheres symmetrically across w = 0.
        1 | 3 => identity4(),
        // 03_movable_pole: aligns a 600-cell vertex right on 03's movable pole (24/25, 0, 0, 7/25) -> zero chopped cells.
        2 => rotate_from_to([0.0, 0.0, 0.0, 1.0], [0.96, 0.0, 0.0, 0.28]),
        // 05_cap_shell_colours: turns cap 0 to the front horizon so all six distance shells sweep around it.
        4 => rotate_from_to(mesh.cell0_normal, normalize4([0.07, 0.09, 0.522, 0.845])),
        // 06_soft_depth_light: balanced 3/4 view showing front sunlit cells and receding back cells together.
        _ => su2_camera(0.35, 0.28, 0.18),
    }
}

fn render_example_pair(index: usize, examples: &[StageExample], mesh: &MeshData) -> (Vec<u8>, Vec<u8>) {
    let ex = &examples[index];
    let q = portrait_camera(index, mesh);
    let mut canvas = SupersampledCanvas::new(PNG_WIDTH, PNG_HEIGHT);

    let cell_indices: Vec<usize> = (0..TOTAL_CELLS).collect();
    let (left_cells, right_cells) = cell_indices.split_at(TOTAL_CELLS / 2);

    match ex.kind {
        StageKind::Vertex => {
            type FlatTris = Vec<([[f32; 4]; 3], [f32; 3])>;
            let eval_cells = |slice: &[usize]| -> Vec<FlatTris> {
                let mut out = Vec::with_capacity(slice.len());
                for &cell in slice {
                    let m = compose_cols(&q, &mesh.frames[cell]);
                    let mut tris = Vec::new();
                    let screen_unique: Vec<Option<([f32; 3], [f32; 4])>> = mesh
                        .unique_base
                        .iter()
                        .map(|&(_, v)| {
                            let world = apply_cols(&m, v);
                            let inputs =
                                Inputs { x: world[0], y: world[1], z: world[2], w: world[3], ..Inputs::default() };
                            let eval = evaluate(&ex.stage, &ex.binding, &inputs, &[]).expect("vertex eval");
                            if eval.coverage != Coverage::Point {
                                return None;
                            }
                            let raster = project_to_raster(eval.value, canvas.w, canvas.h)?;
                            Some((eval.value, raster))
                        })
                        .collect();

                    for tri in 0..BASE_TRIANGLES {
                        let u0 = mesh.corner_to_unique[3 * tri] as usize;
                        let u1 = mesh.corner_to_unique[3 * tri + 1] as usize;
                        let u2 = mesh.corner_to_unique[3 * tri + 2] as usize;
                        let (Some((p0, s0)), Some((p1, s1)), Some((p2, s2))) =
                            (screen_unique[u0], screen_unique[u1], screen_unique[u2])
                        else {
                            continue;
                        };
                        let shade = triangle_shade(p0, p1, p2);
                        let rgb = builtin_fragment_rgb(cell as u32, shade);
                        tris.push(([s0, s1, s2], rgb));
                    }
                    out.push(tris);
                }
                out
            };

            let (left_batches, right_batches) = std::thread::scope(|scope| {
                let h = scope.spawn(|| eval_cells(left_cells));
                let r = eval_cells(right_cells);
                (h.join().expect("render worker 1"), r)
            });

            for batch in left_batches.into_iter().chain(right_batches) {
                for (screen_tri, color) in batch {
                    canvas.draw_flat_triangle(screen_tri, color);
                }
            }
        }
        StageKind::Fragment => {
            // 04_fourth_contours pairs with 02_cap_shells so w = x / (6 - |x|) recovers the fourth coordinate exactly.
            let paired_vertex = (index == 3).then_some(&examples[1]);
            type GTris = Vec<([[f32; 4]; 3], [[f32; 3]; 3], f32, f32)>;
            let eval_cells = |slice: &[usize]| -> Vec<GTris> {
                let mut out = Vec::with_capacity(slice.len());
                for &cell in slice {
                    let m = compose_cols(&q, &mesh.frames[cell]);
                    let mut tris = Vec::new();
                    let proj_unique: Vec<Option<([f32; 3], [f32; 4])>> = mesh
                        .unique_base
                        .iter()
                        .map(|&(_, v)| {
                            let world = apply_cols(&m, v);
                            let p = if let Some(vs) = paired_vertex {
                                let inputs =
                                    Inputs { x: world[0], y: world[1], z: world[2], w: world[3], ..Inputs::default() };
                                let ev = evaluate(&vs.stage, &vs.binding, &inputs, &[]).expect("paired vertex eval");
                                (ev.coverage == Coverage::Point).then_some(ev.value)?
                            } else {
                                builtin_project(world)?
                            };
                            let s = project_to_raster(p, canvas.w, canvas.h)?;
                            Some((p, s))
                        })
                        .collect();

                    for tri in 0..BASE_TRIANGLES {
                        let i0 = mesh.corner_to_unique[3 * tri] as usize;
                        let i1 = mesh.corner_to_unique[3 * tri + 1] as usize;
                        let i2 = mesh.corner_to_unique[3 * tri + 2] as usize;
                        let (Some((p0, s0)), Some((p1, s1)), Some((p2, s2))) =
                            (proj_unique[i0], proj_unique[i1], proj_unique[i2])
                        else {
                            continue;
                        };
                        let shade = triangle_shade(p0, p1, p2);
                        tris.push(([s0, s1, s2], [p0, p1, p2], cell as f32, shade));
                    }
                    out.push(tris);
                }
                out
            };

            let (left_batches, right_batches) = std::thread::scope(|scope| {
                let h = scope.spawn(|| eval_cells(left_cells));
                let r = eval_cells(right_cells);
                (h.join().expect("render worker 1"), r)
            });

            for batch in left_batches.into_iter().chain(right_batches) {
                for (s, p, class, shade) in batch {
                    canvas.draw_gbuffer_triangle(s, p, class, shade);
                }
            }
            canvas.shade_gbuffer(ex);
        }
    }

    let dark_rgb = canvas.resolve([0.082, 0.094, 0.125]);
    let light_rgb = canvas.resolve([0.957, 0.945, 0.918]);
    (
        encode_png_rgb(PNG_WIDTH as u32, PNG_HEIGHT as u32, &dark_rgb),
        encode_png_rgb(PNG_WIDTH as u32, PNG_HEIGHT as u32, &light_rgb),
    )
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

    let mesh = load_mesh();
    let cells: Vec<usize> = (0..FAST_CELLS).map(|i| i * (TOTAL_CELLS / FAST_CELLS)).collect();
    let turns = seeded_turns();
    check_vertex_stages(&examples[..3], &mesh, &cells, &turns[..FAST_TURNS]);
    check_fragment_stages(&examples[3..], &examples[1], &mesh, &cells, &turns[..FAST_TURNS]);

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
    let mesh = load_mesh();
    let cells: Vec<usize> = (0..SAMPLED_CELLS).map(|i| i * (TOTAL_CELLS / SAMPLED_CELLS)).collect();
    assert_eq!(cells.len(), SAMPLED_CELLS);
    let turns = seeded_turns();
    assert_eq!(turns.len(), SEEDED_TURNS);

    check_vertex_stages(&examples[..3], &mesh, &cells, &turns);
    check_fragment_stages(&examples[3..], &examples[1], &mesh, &cells, &turns);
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
    let mesh = load_mesh();

    for (idx, ex) in examples.iter().enumerate() {
        let (dark_png, light_png) = render_example_pair(idx, &examples, &mesh);
        let dark_path = out_dir.join(format!("{}_dark.png", ex.stem));
        let light_path = out_dir.join(format!("{}_light.png", ex.stem));
        fs::write(&dark_path, &dark_png).unwrap_or_else(|e| panic!("cannot write {}: {e}", dark_path.display()));
        fs::write(&light_path, &light_png).unwrap_or_else(|e| panic!("cannot write {}: {e}", light_path.display()));
    }
}
