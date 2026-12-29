//! K2 small tests A and B without a window (`docs/progress/1.0/k2-small-tests.md`).
//!
//! Both tests are `#[ignore]`d so the ordinary test run stays fast. Run them in a release build:
//! - Test A: `cargo test --release --manifest-path renderer/bridge/Cargo.toml -p c600-shell-host --test k2_factors test_a_factors_in_one_preview -- --ignored --nocapture`
//! - Test B (after building `c600-k2-judge` in release): `cargo test --release --manifest-path renderer/bridge/Cargo.toml -p c600-shell-host --test k2_factors test_b_whole_solve_kept -- --ignored --nocapture`

#[path = "../../tests/common/mod.rs"]
mod common;

use std::ffi::c_void;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, Instant};

use c600_check::{Grant, Policy};
use c600_command::{
    code as cmd_code, draft_args, identity_json, Budget, CommandLayer, HeadlessFrames, Secret, Shell, Status, Table,
};
use c600_digest::{hex, sha256, sha256_hex};
use c600_kernel::archive::gunzip;
use c600_kernel::json::{self, Value};
use c600_kernel::{Derivation, Kernel, ProtectedSet, SLOTS};
use c600_module::{resolve, Entry, Files, HostPolicy, Identity, Manifest, Modules};
use c600_render::FakeCore;
use c600_run::interp::{Host, Request, RowTariff, Sink};
use c600_run::meter::Amounts;
use c600_run::provenance::{Author, Profile};
use c600_run::value::Value as RunValue;
use c600_runtime::{BoundJob, Config, Ended, JobOptions, Runtime};
use c600_session::command_store::SessionDisk;
use c600_session::disk::FsDisk;
use c600_session::documents::{DocumentStore, FsFiles, Places, SharedDocuments};
use c600_session::persist::backup::{Backup, Fs as BackupFs};
use c600_session::{admission, journal, JournalStore};
use c600_shell_host::preload::load_exact;
use c600_shell_host::preview::{m6h_preview_bind, m6h_preview_result, m6h_preview_state};
use c600_shell_host::programs::{m6h_program_result, m6h_program_text, m6h_set_program};
use c600_shell_host::turns::{Opening, Puzzle, Turns};
use c600_shell_host::*;
use c600_tools::tool::{checker, contract};
use common::support::SIZE;
use common::{functions, previews, Shim};

const CAMERA: [f32; 16] = [0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
const RUNTIME: &str = env!("CARGO_BIN_EXE_c600-shell-runtime");
const PREVIEW_LIMIT: Duration = Duration::from_secs(600);

fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

struct TempDir(PathBuf);
impl TempDir {
    fn new(tag: &str) -> Self {
        let base = std::env::temp_dir().join(format!("c600-k2-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).expect("create temp dir");
        Self(base)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(windows)]
#[repr(C)]
struct ProcessMemoryCounters {
    cb: u32,
    page_fault_count: u32,
    peak_working_set_size: usize,
    working_set_size: usize,
    quota_peak_paged_pool_usage: usize,
    quota_paged_pool_usage: usize,
    quota_peak_non_paged_pool_usage: usize,
    quota_non_paged_pool_usage: usize,
    pagefile_usage: usize,
    peak_pagefile_usage: usize,
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> *mut c_void;
    fn K32GetProcessMemoryInfo(process: *mut c_void, counters: *mut ProcessMemoryCounters, cb: u32) -> i32;
}

/// Returns `(peak_working_set_bytes, peak_commit_bytes)` for the current process.
fn process_peak_memory_bytes() -> (u64, u64) {
    #[cfg(windows)]
    unsafe {
        let mut info = ProcessMemoryCounters {
            cb: std::mem::size_of::<ProcessMemoryCounters>() as u32,
            page_fault_count: 0,
            peak_working_set_size: 0,
            working_set_size: 0,
            quota_peak_paged_pool_usage: 0,
            quota_paged_pool_usage: 0,
            quota_peak_non_paged_pool_usage: 0,
            quota_non_paged_pool_usage: 0,
            pagefile_usage: 0,
            peak_pagefile_usage: 0,
        };
        if K32GetProcessMemoryInfo(GetCurrentProcess(), &mut info, info.cb) != 0 {
            return (info.peak_working_set_size as u64, info.peak_pagefile_usage as u64);
        }
    }
    (0, 0)
}

fn read_sized(call: impl Fn(*mut u8, u32, *mut u32) -> i32) -> String {
    let mut size = 0u32;
    call(ptr::null_mut(), 0, &mut size);
    let mut buf = vec![0u8; size as usize];
    assert_eq!(call(buf.as_mut_ptr(), size, &mut size), M6H_OK);
    assert_eq!(buf.pop(), Some(0));
    String::from_utf8(buf).expect("UTF-8")
}

struct HostHarness {
    shim: *mut Shim,
    host: *mut ShellHost,
}

impl HostHarness {
    fn new(kernel: Arc<Kernel>, session_dir: &Path) -> Self {
        let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
        let assets = checkout().join("assets");
        let assets_str = assets.to_str().expect("UTF-8 assets path");
        let mut host = ptr::null_mut();
        let mut table = functions();
        table.frame_submit_panes = previews::submit_panes;
        unsafe {
            assert_eq!(
                m6h_create(&table, shim.cast(), assets_str.as_ptr(), assets_str.len(), &mut host),
                M6H_OK
            );
            (*shim).fake.complete();
            assert_eq!(m6h_pump(host), M6H_OK);
            assert_eq!(m6h_preview_bind(host, Some(previews::poses), Some(previews::transform)), M6H_OK);
            assert_eq!(m6h_set_viewport(host, SIZE.0, SIZE.1), M6H_OK);
            assert_eq!(m6h_set_camera(host, CAMERA.as_ptr()), M6H_OK);
            let h = &mut *host;
            let gate = h.gate().expect("gate");
            let opening = Opening {
                kernel,
                exact: Box::new(move || load_exact(&assets)),
                folder: session_dir,
                menu_file: &checkout().join("research/jumbling/fixtures/wj-I_a.json"),
                overlay: None,
                gate: &gate,
                disk: None,
            };
            let turns = Turns::create(opening, Puzzle::JumbleOff).expect("create session");
            h.start_session(turns, session_dir).expect("start session");
        }
        Self { shim, host }
    }

    fn error(&self) -> String {
        read_sized(|b, n, s| unsafe { m6h_last_error(self.host, b, n, s) })
    }

    fn answer(&self) -> Value {
        let text = read_sized(|b, n, s| unsafe { m6h_answer(self.host, b, n, s) });
        json::parse(text.as_bytes()).unwrap_or_else(|e| panic!("bad JSON: {e:?}: {text}"))
    }

    fn fake(&self) -> &mut FakeCore {
        unsafe { &mut (*self.shim).fake }
    }

    fn present(&self) {
        let mut submitted = M6hFrame::default();
        unsafe {
            assert_eq!(m6h_pump(self.host), M6H_OK, "{}", self.error());
            self.fake().complete();
            assert_eq!(m6h_pump(self.host), M6H_OK, "{}", self.error());
            assert_eq!(m6h_set_pane(self.host, 0, VIEW.0, 0, 0, SIZE.0, SIZE.1, 0), M6H_OK);
            let _ = m6h_set_pane_flags(self.host, 0, 2);
            assert_eq!(m6h_frame(self.host, &mut submitted), M6H_OK, "{}", self.error());
            assert_eq!(submitted.held, 0, "frame was held");
            self.fake().complete();
            let last = self.fake().submitted.len() as u64;
            assert!(self.fake().show(last));
            let mut rows = vec![M6hPresented::default(); 16];
            let mut count = 0u32;
            assert_eq!(m6h_read_presented(self.host, rows.as_mut_ptr(), 16, &mut count), M6H_OK);
        }
    }

    fn install_script(&self, module: &str, entry: &str, source: &str) {
        let digest = sha256_hex(source.as_bytes());
        let route = "typed";
        unsafe {
            assert_eq!(
                m6h_program_text(
                    self.host,
                    digest.as_ptr(),
                    digest.len(),
                    route.as_ptr(),
                    route.len(),
                    ptr::null(),
                    0
                ),
                M6H_OK,
                "{}",
                self.error()
            );
        }
        let manifest = Manifest {
            module: module.into(),
            edition: "6cs-1".into(),
            source: sha256(source.as_bytes()),
            dependencies: vec![],
            capabilities: vec![],
            boundary: None,
            principle: None,
            supports: vec![Identity::full()],
        }
        .bytes();
        let files = Files::new().with("src/root.6cs", source.as_bytes());
        let lock = resolve(&manifest, &files).expect("resolve lock").bytes();
        let policy = HostPolicy::v1();
        let checked = Modules::new(Identity::full(), contract(), checker(), Grant::none())
            .with_policy(Some(policy))
            .check(
                &manifest,
                &lock,
                &files,
                &[Entry {
                    module: module.into(),
                    function: entry.into(),
                    author: Author::Own,
                    profile: Profile::Solving,
                    grant: Grant::none(),
                    policy: Policy::interim(),
                }],
            )
            .unwrap_or_else(|e| panic!("module check failed: {e:?}"));
        let bundle = json::object([
            ("module", Value::String(module.into())),
            ("entries", Value::Array(vec![Value::String(entry.into())])),
            ("author", Value::String("own".into())),
            ("closure", Value::String(hex(&checked.digest))),
            ("file", Value::String("src/root.6cs".into())),
            ("manifest", Value::String(String::from_utf8(manifest).unwrap())),
            ("lock", Value::String(String::from_utf8(lock).unwrap())),
            ("text", Value::String(source.into())),
        ])
        .canonical();
        unsafe {
            assert_eq!(
                m6h_set_program(self.host, bundle.as_ptr(), bundle.len(), RUNTIME.as_ptr(), RUNTIME.len()),
                M6H_OK,
                "{}",
                self.error()
            );
            assert_eq!(
                m6h_register_row(
                    self.host,
                    module.as_ptr(),
                    module.len(),
                    entry.as_ptr(),
                    entry.len(),
                    entry.as_ptr(),
                    entry.len(),
                    ptr::null(),
                    0
                ),
                M6H_OK,
                "{}",
                self.error()
            );
        }
    }

    fn invoke(&self, row: &str) -> Value {
        let mut job = 0u64;
        let args = "{}";
        unsafe {
            assert_eq!(
                m6h_invoke(self.host, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job),
                M6H_OK,
                "{}",
                self.error()
            );
        }
        self.answer()
    }

    fn program_result(&self) -> Value {
        unsafe {
            assert_eq!(m6h_program_result(self.host), M6H_OK, "{}", self.error());
        }
        self.answer()
    }

    fn preview_state(&self) -> Value {
        unsafe {
            assert_eq!(m6h_preview_state(self.host), M6H_OK, "{}", self.error());
        }
        self.answer()
    }

    fn preview_result(&self, id: u64) -> Value {
        unsafe {
            assert_eq!(m6h_preview_result(self.host, id), M6H_OK, "{}", self.error());
        }
        self.answer()
    }

    fn commit_key(&self) -> M6hKey {
        let chord = "Ctrl+Enter";
        let mut key = M6hKey::default();
        unsafe {
            assert_eq!(m6h_key_down(self.host, chord.as_ptr(), chord.len(), 0, &mut key), M6H_OK, "{}", self.error());
            assert_eq!(m6h_key_up(self.host, chord.as_ptr(), chord.len()), M6H_OK, "{}", self.error());
        }
        key
    }

    fn labels(&self) -> Vec<i32> {
        unsafe { (&mut *self.host).turns_for_test().state().expect("state").labels().to_vec() }
    }
}

impl Drop for HostHarness {
    fn drop(&mut self) {
        unsafe {
            m6h_destroy(self.host);
            drop(Box::from_raw(self.shim));
        }
    }
}

/// Loads the certified round-11 seed for `orbit` from `realign.json.gz`.
fn load_realign_seed(orbit: usize) -> Vec<i64> {
    let gz = fs::read(checkout().join("research/jumbling/restoration/09-general-method/data/realign.json.gz"))
        .expect("realign.json.gz");
    let raw = gunzip(&gz, 1 << 26).expect("gunzip realign");
    let parsed = json::parse(&raw).expect("parse realign");
    let orbits = parsed.get("orbits").and_then(Value::as_array).expect("orbits");
    for entry in orbits {
        if entry.get("orbit").and_then(Value::as_i64) == Some(orbit as i64) {
            let word = entry
                .get("choice")
                .and_then(|c| c.get("word"))
                .and_then(Value::as_array)
                .expect("choice.word");
            return word.iter().map(|v| v.as_i64().expect("int")).collect();
        }
    }
    panic!("orbit {orbit} not found in realign.json.gz");
}

/// Loads all non-empty root-to-node paths for `orbit` from `assets/execution_trees.json.gz`.
fn load_tree_paths(orbit: usize) -> Vec<Vec<i64>> {
    let gz = fs::read(checkout().join("assets/execution_trees.json.gz")).expect("execution_trees.json.gz");
    let raw = gunzip(&gz, 1 << 28).expect("gunzip execution_trees");
    let parsed = json::parse(&raw).expect("parse execution_trees");
    let tree = &parsed.as_array().expect("trees array")[orbit];
    let parents = tree.get("parent").and_then(Value::as_array).expect("parent");
    let moves = tree.get("move").and_then(Value::as_array).expect("move");
    let mut paths = Vec::new();
    for node in 1..parents.len() {
        let mut p = Vec::new();
        let mut cur = node;
        while let Some(par) = parents[cur].as_i64() {
            if par < 0 {
                break;
            }
            p.push(moves[cur].as_i64().expect("move"));
            cur = par as usize;
        }
        p.reverse();
        if !p.is_empty() {
            paths.push(p);
        }
    }
    paths
}

/// Builds `count` conjugator words `g` for `orbit` from real tree paths, padded by joining additional tree paths
/// (with no immediate inverse cancellation at join points) so that the factors `g * seed * g^-1` reach `target_turns`
/// (or `target_turns + 1` if parity requires an even total).
fn build_conjugators(seed_len: usize, paths: &[Vec<i64>], count: usize, target_turns: usize) -> Vec<Vec<i64>> {
    let need_sum_g = target_turns.saturating_sub(count * seed_len).div_ceil(2);
    let base_g = need_sum_g / count;
    let extra = need_sum_g % count;
    let mut out = Vec::with_capacity(count);
    let mut cursor = 0usize;
    for i in 0..count {
        let target_g = base_g + usize::from(i < extra);
        let mut g = Vec::with_capacity(target_g);
        while g.len() < target_g {
            let p = &paths[cursor % paths.len()];
            cursor += 1;
            for &m in p {
                if g.len() == target_g {
                    break;
                }
                if g.last().is_some_and(|&prev| prev == -m) {
                    continue;
                }
                g.push(m);
            }
        }
        out.push(g);
    }
    out
}

fn fmt_word(letters: &[i64]) -> String {
    let mut s = String::with_capacity(letters.len() * 5 + 8);
    s.push_str("word[");
    for (i, &m) in letters.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str(&m.to_string());
    }
    s.push(']');
    s
}

/// Generates a 600 Cell Script module that constructs `conjugate(g, seed)` for every `g` in `conjugators`,
/// combines all factors with a balanced pairwise fold (avoiding quadratic word copying), and proposes the preview.
fn generate_factor_script(module: &str, seed: &[i64], conjugators: &[Vec<i64>]) -> String {
    let mut src = String::new();
    src.push_str("edition \"6cs-1\";\n");
    src.push_str(&format!("module {module} requires [];\n\n"));
    src.push_str(
        "fn fold_once(ws: List<Word>) -> List<Word> effects [] {\n\
         \x20   let s = repeat(length(ws), record { done = list<Word>(), has = false, hold = word[], next = 0 }, \
         fn(s: record { done: List<Word>, has: Bool, hold: Word, next: Nat }) -> record { done: List<Word>, has: Bool, hold: Word, next: Nat } {\n\
         \x20       let cur = index(ws, s.next);\n\
         \x20       return match s.has {\n\
         \x20           true => record { done = push(s.done, concat(s.hold, cur)), has = false, hold = word[], next = exact_add(s.next, 1) };\n\
         \x20           _ => record { done = s.done, has = true, hold = cur, next = exact_add(s.next, 1) };\n\
         \x20       };\n\
         \x20   });\n\
         \x20   return match s.has {\n\
         \x20       true => push(s.done, s.hold);\n\
         \x20       _ => s.done;\n\
         \x20   };\n\
         }\n\n\
         fn join_all(ws: List<Word>) -> Word effects [] {\n\
         \x20   let reduced = repeat(10, ws, fn(cur: List<Word>) -> List<Word> {\n\
         \x20       return match exact_less(1, length(cur)) {\n\
         \x20           true => fold_once(cur);\n\
         \x20           _ => cur;\n\
         \x20       };\n\
         \x20   });\n\
         \x20   return index(reduced, 0);\n\
         }\n\n\
         export command prepare() -> record { base: Text, id: Text } effects [preview] {\n",
    );
    src.push_str(&format!("    let seed = {};\n", fmt_word(seed)));
    src.push_str("    let gs = list<Word>(\n");
    for (i, g) in conjugators.iter().enumerate() {
        src.push_str("        ");
        src.push_str(&fmt_word(g));
        if i + 1 < conjugators.len() {
            src.push(',');
        }
        src.push('\n');
    }
    src.push_str("    );\n");
    src.push_str(
        "    let factors = repeat(length(gs), record { done = list<Word>(), next = 0 }, \
         fn(s: record { done: List<Word>, next: Nat }) -> record { done: List<Word>, next: Nat } {\n\
         \x20       let f = conjugate(index(gs, s.next), seed);\n\
         \x20       return record { done = push(s.done, f), next = exact_add(s.next, 1) };\n\
         \x20   }).done;\n\
         \x20   let whole = join_all(factors);\n\
         \x20   let r = propose(whole, target(\"operation.preview\"));\n\
         \x20   return record { base = receipt_base(r), id = receipt_id(r) };\n\
         }\n",
    );
    src
}

struct MeterHost;
impl Host for MeterHost {
    fn tariff(&mut self, request: &Request) -> Result<RowTariff, &'static str> {
        match request {
            Request::Propose { word, .. } => {
                Ok(RowTariff { kernel_cost: word.len() as u128, result_bound: c600_tools::bridge::RESULT_BOUND })
            }
            _ => Err(c600_run::meter::code::NOT_GRANTED),
        }
    }
    fn perform(&mut self, request: &Request) -> Result<RunValue, &'static str> {
        match request {
            Request::Propose { .. } => Ok(RunValue::receipt(vec![
                ("base", RunValue::text("s@1/0")),
                ("id", RunValue::text("cmd-1")),
                ("status", RunValue::tag("accepted")),
            ])),
            _ => Err(c600_run::meter::code::NOT_GRANTED),
        }
    }
    fn sink(&mut self, _: &Sink, _: &RunValue, _: &[u8], _: Option<&c600_run::step::Operation>) -> Result<(), &'static str> {
        Err(c600_run::meter::code::NOT_GRANTED)
    }
}

/// Runs the bound script through `c600-runtime` under `Budget::CEILING` to obtain deterministic meter usage.
fn measure_meter(module: &str, entry: &str, source: &str) -> (String, Option<String>, Amounts) {
    let manifest = Manifest {
        module: module.into(),
        edition: "6cs-1".into(),
        source: sha256(source.as_bytes()),
        dependencies: vec![],
        capabilities: vec![],
        boundary: None,
        principle: None,
        supports: vec![Identity::full()],
    }
    .bytes();
    let files = Files::new().with("src/root.6cs", source.as_bytes());
    let lock = resolve(&manifest, &files).expect("lock").bytes();
    let sets = Modules::new(Identity::full(), contract(), checker(), Grant::none())
        .with_policy(Some(HostPolicy::v1()));
    let checked = sets
        .check(
            &manifest,
            &lock,
            &files,
            &[Entry {
                module: module.into(),
                function: entry.into(),
                author: Author::Own,
                profile: Profile::Solving,
                grant: Grant::none(),
                policy: Policy::interim(),
            }],
        )
        .expect("check");
    sets.activate_module(module, None, checked.digest, checked.reference).expect("activate");
    let binding = sets.bind(module, entry).expect("bind");
    let limits = Amounts {
        steps: Budget::CEILING.steps,
        kernel_cost: Budget::CEILING.kernel_cost,
        memory: Budget::CEILING.memory,
        output: Budget::CEILING.output,
    };
    let job = BoundJob::new(&binding, vec![], JobOptions::new(limits)).expect("bound job");
    let mut runtime = Runtime::new(Config::new(RUNTIME));
    let mut host = MeterHost;
    match runtime.run_bound(&job, &mut host, Some(PREVIEW_LIMIT)) {
        Ok(Ended::Ran(ran)) => (
            format!("{:?}", ran.summary.outcome),
            ran.summary.code.map(str::to_owned),
            ran.summary.used,
        ),
        Ok(Ended::Refused(r)) => (format!("Refused({})", r.detail), r.codes.first().cloned(), Amounts::default()),
        Err(f) => (format!("Fault({f:?})"), None, Amounts::default()),
    }
}

/// Independent factor-by-factor sticker labels on all 259,800 stickers.
fn apply_factors_individually(kernel: &Kernel, seed: &[i64], conjugators: &[Vec<i64>]) -> Vec<i32> {
    let none = ProtectedSet::none();
    let mut state = kernel.solved();
    for g in conjugators {
        let mut factor = Vec::with_capacity(seed.len() + 2 * g.len());
        factor.extend_from_slice(g);
        factor.extend_from_slice(seed);
        factor.extend(g.iter().rev().map(|&m| -m));
        let recipe = kernel.word(&factor).expect("single factor fits word limit");
        match kernel.derive(&state, &recipe, &none).expect("derive factor") {
            Derivation::Derived(d) => state = d.state,
            Derivation::Refused(r) => panic!("factor refused: {}", r.refusal.message),
        }
    }
    state.labels().to_vec()
}

/// Computes the expected `net_sha256` and moved sticker count from the independent factor-by-factor labels
/// (starting from solved identity `0..SLOTS`).
fn independent_effect_digest(expected_labels: &[i32]) -> (String, u64) {
    let mut dst_of = vec![0i32; SLOTS];
    for (dst, &src) in expected_labels.iter().enumerate() {
        dst_of[src as usize] = dst as i32;
    }
    let mut source = Vec::new();
    let mut destination = Vec::new();
    for (src, &dst) in dst_of.iter().enumerate() {
        if src as i32 != dst {
            source.push(src as i32);
            destination.push(dst);
        }
    }
    let moved = source.len() as u64;
    let mut bytes = Vec::with_capacity((source.len() + destination.len()) * 4);
    for value in source.iter().chain(&destination) {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    (sha256_hex(&bytes), moved)
}

#[test]
#[ignore]
fn test_a_factors_in_one_preview() {
    let kernel = Arc::new(Kernel::load(&checkout().join("assets")).expect("load model"));
    let cases: [(&str, usize, usize, usize); 6] = [
        ("O20", 20, 100, 6_066),
        ("O20", 20, 150, 9_098),
        ("O20", 20, 500, 30_328),
        ("O28", 28, 100, 159_499),
        ("O28", 28, 150, 239_248),
        ("O28", 28, 500, 797_494),
    ];

    println!("=== TEST A: FACTORS IN ONE PREVIEW ===");
    println!(
        "{:<5} {:>7} {:>8} | {:>10} {:>12} {:>10} {:>10} | {:>10} {:>10} {:>10} | {}",
        "Orbit", "Factors", "Turns", "Steps", "KernelCost", "Memory", "Output", "ToPreview", "Commit", "PeakMemMB", "Status"
    );

    for (name, orbit, count, target_turns) in cases {
        let seed = load_realign_seed(orbit);
        let paths = load_tree_paths(orbit);
        let conjugators = build_conjugators(seed.len(), &paths, count, target_turns);
        let actual_turns: usize = conjugators.iter().map(|g| seed.len() + 2 * g.len()).sum();
        let module = format!("k2a_{orbit}_{count}");
        let source = generate_factor_script(&module, &seed, &conjugators);

        let (meter_outcome, meter_code, used) = measure_meter(&module, "prepare", &source);

        let tmp = TempDir::new(&format!("a-o{orbit}-{count}"));
        let session_dir = tmp.path().join("session");
        let host = HostHarness::new(kernel.clone(), &session_dir);
        host.install_script(&module, "prepare", &source);
        let row = format!("tool.{module}.prepare");

        let t0 = Instant::now();
        let _inv = host.invoke(&row);
        let mut status_text = String::new();
        let mut preview_id: Option<u64> = None;
        let preview_ms: f64;

        loop {
            host.present();
            let pr = host.program_result();
            let run_status = pr.get("run").and_then(|r| r.get("status")).and_then(Value::as_str);
            if let Some(st) = run_status {
                if st == "failed" || st == "void" || st == "cancelled" {
                    let code = pr.get("run").and_then(|r| r.get("code")).and_then(Value::as_str).unwrap_or("");
                    let detail = pr.get("run").and_then(|r| r.get("detail")).and_then(Value::as_str).unwrap_or("");
                    preview_ms = t0.elapsed().as_secs_f64() * 1000.0;
                    status_text = format!("RUN_FAIL({st}, {code}): {detail}");
                    break;
                }
                if st == "completed" {
                    let res = pr.get("result");
                    let stage = res.and_then(|r| r.get("state")).and_then(Value::as_str).unwrap_or("");
                    if stage == "preview" {
                        let pid = res.and_then(|r| r.get("preview")).and_then(Value::as_i64).unwrap() as u64;
                        let ps = host.preview_state();
                        let computing = ps.get("computing").is_some_and(|v| !matches!(v, Value::Null));
                        let presented = ps.get("presented") == Some(&Value::Bool(true));
                        if !computing && presented {
                            preview_id = Some(pid);
                            preview_ms = t0.elapsed().as_secs_f64() * 1000.0;
                            break;
                        }
                    } else {
                        let code = res.and_then(|r| r.get("code")).and_then(Value::as_str).unwrap_or("");
                        let detail = res.and_then(|r| r.get("detail")).and_then(Value::as_str).unwrap_or("");
                        preview_ms = t0.elapsed().as_secs_f64() * 1000.0;
                        status_text = format!("NO_PREVIEW({stage}, {code}): {detail}");
                        break;
                    }
                }
            }
            if t0.elapsed() >= PREVIEW_LIMIT {
                preview_ms = t0.elapsed().as_secs_f64() * 1000.0;
                status_text = "TIMEOUT(10min)".into();
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }

        let mut commit_ms = 0.0f64;
        if let Some(pid) = preview_id {
            let start_labels = host.labels();
            assert_eq!(start_labels.len(), SLOTS);
            let expected_labels = apply_factors_individually(&kernel, &seed, &conjugators);
            assert_eq!(expected_labels.len(), SLOTS);
            let (expected_net_sha, expected_moved) = independent_effect_digest(&expected_labels);

            let prev_res = host.preview_result(pid);
            let moved_stickers = prev_res
                .get("effect")
                .and_then(|e| e.get("moved"))
                .and_then(|m| m.get("stickers"))
                .and_then(Value::as_i64)
                .unwrap_or(-1) as u64;
            assert_eq!(moved_stickers, expected_moved, "{name} {count}: preview moved stickers mismatch");
            let pending_effect = unsafe { (&mut *host.host).turns_for_test().pending().expect("pending preview").effect };
            assert_eq!(
                pending_effect, expected_net_sha,
                "{name} {count}: preview net_sha256 mismatch across 259,800 stickers"
            );

            let tc = Instant::now();
            let key = host.commit_key();
            host.present();
            commit_ms = tc.elapsed().as_secs_f64() * 1000.0;
            assert_eq!(key.press, M6H_PRESS_OTHER, "{name} {count}: commit did not fire");

            let committed_labels = host.labels();
            assert_eq!(committed_labels.len(), SLOTS);
            assert_eq!(
                committed_labels, expected_labels,
                "{name} {count}: committed state mismatch on 259,800 stickers"
            );
            status_text = format!("PASS(259,800 ok, moved={moved_stickers}; meter={meter_outcome}/{meter_code:?})");
        } else {
            status_text = format!("{status_text}; meter={meter_outcome}/{meter_code:?}");
        }

        let (peak_ws, peak_commit) = process_peak_memory_bytes();
        println!(
            "{:<5} {:>7} {:>8} | {:>10} {:>12} {:>10} {:>10} | {:>8.1}ms {:>8.1}ms {:>8.1}MB | {} (commit_peak={:.1}MB)",
            name,
            count,
            actual_turns,
            used.steps,
            used.kernel_cost,
            used.memory,
            used.output,
            preview_ms,
            commit_ms,
            peak_ws as f64 / (1024.0 * 1024.0),
            status_text,
            peak_commit as f64 / (1024.0 * 1024.0),
        );
        if count <= 150 {
            assert!(preview_id.is_some(), "{name} {count} must pass: {status_text}");
        }
    }
}

fn dir_size_bytes(path: &Path) -> u64 {
    let mut total = 0u64;
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                total += dir_size_bytes(&p);
            } else if let Ok(meta) = entry.metadata() {
                total += meta.len();
            }
        }
    }
    total
}

/// Packs `letters` into a recipe JSON array of `<= 100,000`-turn word steps.
fn word_steps_json(letters: &[i64]) -> Value {
    Value::Array(
        letters
            .chunks(100_000)
            .map(|chunk| {
                json::object([
                    ("kind", Value::String("word".into())),
                    ("moves", Value::Array(chunk.iter().copied().map(Value::Int).collect())),
                ])
            })
            .collect(),
    )
}

/// Loads all 35 round-11 seeds: replaced seeds from `realign.json.gz`, and the 4 unreplaced orbits
/// (O10, O24, O25, O26) as `inv(relocation) + seed + relocation` from `assets/execution_trees.json.gz`.
fn load_all_realign_seeds() -> Vec<Vec<i64>> {
    let gz = fs::read(checkout().join("research/jumbling/restoration/09-general-method/data/realign.json.gz"))
        .expect("realign.json.gz");
    let raw = gunzip(&gz, 1 << 26).expect("gunzip realign");
    let parsed = json::parse(&raw).expect("parse realign");
    let tgz = fs::read(checkout().join("assets/execution_trees.json.gz")).expect("execution_trees.json.gz");
    let traw = gunzip(&tgz, 1 << 28).expect("gunzip execution_trees");
    let tparsed = json::parse(&traw).expect("parse execution_trees");
    let trees = tparsed.as_array().expect("trees");

    let mut out = vec![Vec::new(); 35];
    for entry in parsed.get("orbits").and_then(Value::as_array).expect("orbits") {
        let o = entry.get("orbit").and_then(Value::as_i64).expect("orbit") as usize;
        if let Some(word) = entry
            .get("choice")
            .and_then(|c| c.get("word"))
            .and_then(Value::as_array)
        {
            out[o] = word.iter().map(|v| v.as_i64().expect("int")).collect();
        } else {
            let tree = &trees[o];
            let seed: Vec<i64> = tree
                .get("seed")
                .and_then(Value::as_array)
                .expect("tree.seed")
                .iter()
                .map(|v| v.as_i64().expect("int"))
                .collect();
            let reloc: Vec<i64> = tree
                .get("relocation")
                .and_then(Value::as_array)
                .expect("tree.relocation")
                .iter()
                .map(|v| v.as_i64().expect("int"))
                .collect();
            let mut w = Vec::with_capacity(seed.len() + 2 * reloc.len());
            w.extend(reloc.iter().rev().map(|&m| -m));
            w.extend_from_slice(&seed);
            w.extend_from_slice(&reloc);
            out[o] = w;
        }
    }
    out
}

/// Loads all 35 orbits' non-empty tree paths from `assets/execution_trees.json.gz`.
fn load_all_tree_paths() -> Vec<Vec<Vec<i64>>> {
    let gz = fs::read(checkout().join("assets/execution_trees.json.gz")).expect("execution_trees.json.gz");
    let raw = gunzip(&gz, 1 << 28).expect("gunzip execution_trees");
    let parsed = json::parse(&raw).expect("parse execution_trees");
    let trees = parsed.as_array().expect("trees array");
    let mut all = Vec::with_capacity(trees.len());
    for tree in trees {
        let parents = tree.get("parent").and_then(Value::as_array).expect("parent");
        let moves = tree.get("move").and_then(Value::as_array).expect("move");
        let mut paths = Vec::new();
        for node in 1..parents.len() {
            let mut p = Vec::new();
            let mut cur = node;
            while let Some(par) = parents[cur].as_i64() {
                if par < 0 {
                    break;
                }
                p.push(moves[cur].as_i64().expect("move"));
                cur = par as usize;
            }
            p.reverse();
            if !p.is_empty() {
                paths.push(p);
            }
        }
        all.push(paths);
    }
    all
}

/// Builds a made schedule of the exact round-11 first-state size: 88,352 factors, 15,761,436 turns, 618 commits
/// (<= 150 factors per commit, orbit by orbit in `cascade_order`), matching every orbit's exact factor and turn count.
fn build_schedule_b() -> (Vec<Vec<i64>>, usize, usize) {
    let summary_bytes = fs::read(
        checkout().join("research/jumbling/restoration/09-general-method/runs/schedule11/restore-summary.json"),
    )
    .expect("restore-summary.json");
    let summary = json::parse(&summary_bytes).expect("parse restore-summary");
    let order: Vec<usize> = summary
        .get("cascade_order")
        .and_then(Value::as_array)
        .expect("cascade_order")
        .iter()
        .map(|v| v.as_i64().unwrap() as usize)
        .collect();
    let run0 = &summary.get("runs").and_then(Value::as_array).expect("runs")[0];
    let factors_map = run0.get("factors_per_orbit").expect("factors_per_orbit");
    let length_map = run0.get("length_per_orbit").expect("length_per_orbit");

    let seeds = load_all_realign_seeds();
    let all_paths = load_all_tree_paths();

    let mut commits: Vec<Vec<i64>> = Vec::with_capacity(618);
    let mut total_factors = 0usize;
    let mut total_turns = 0usize;

    for orbit in order {
        let key = orbit.to_string();
        let n_factors = factors_map.get(&key).and_then(Value::as_i64).expect("factors") as usize;
        let target_turns = length_map.get(&key).and_then(Value::as_i64).expect("length") as usize;
        let seed = &seeds[orbit];
        let paths = &all_paths[orbit];
        let gs = build_conjugators(seed.len(), paths, n_factors, target_turns);
        let orbit_turns: usize = gs.iter().map(|g| seed.len() + 2 * g.len()).sum();
        assert_eq!(orbit_turns, target_turns, "orbit {orbit} turn count mismatch");

        for chunk in gs.chunks(150) {
            let cap: usize = chunk.iter().map(|g| seed.len() + 2 * g.len()).sum();
            let mut batch = Vec::with_capacity(cap);
            for g in chunk {
                batch.extend_from_slice(g);
                batch.extend_from_slice(seed);
                batch.extend(g.iter().rev().map(|&m| -m));
            }
            commits.push(batch);
        }
        total_factors += n_factors;
        total_turns += orbit_turns;
    }
    assert_eq!(commits.len(), 618, "expected 618 commits");
    assert_eq!(total_factors, 88_352, "expected 88,352 factors");
    assert_eq!(total_turns, 15_761_436, "expected 15,761,436 turns");
    (commits, total_factors, total_turns)
}

fn commit_batch(layer: &mut CommandLayer<JournalStore>, shell: &mut Shell, letters: &[i64]) {
    let recipe = word_steps_json(letters);
    let r = shell.invoke(layer, "operation.preview", draft_args(&recipe)).expect("preview invoke");
    let Status::Running(id) = r.status else {
        panic!("operation.preview did not run: {:?}", r.status);
    };
    assert_eq!(layer.run_jobs(), 1, "preview job did not finish");
    HeadlessFrames::after(layer).present(shell, layer, id).expect("present preview");
    let c = shell
        .invoke(layer, "operation.execute", json::object([("preview", Value::Int(id as i64))]))
        .expect("execute invoke");
    assert!(matches!(c.status, Status::Committed(_)), "commit failed: {:?}", c.status);
}

#[test]
#[ignore]
fn test_b_whole_solve_kept() {
    let kernel = Arc::new(Kernel::load(&checkout().join("assets")).expect("load model"));
    let none = ProtectedSet::none();
    let solved = kernel.solved();
    let solved_digest = solved.digest().to_owned();

    println!("=== TEST B: A WHOLE SOLVE, KEPT ===");
    let t_sched = Instant::now();
    let (commits, total_factors, total_turns) = build_schedule_b();
    println!(
        "Schedule built: {} commits, {} factors, {} turns in {:.2}s",
        commits.len(),
        total_factors,
        total_turns,
        t_sched.elapsed().as_secs_f64()
    );

    // Compute exact inverse start state S_0 so applying all 618 commits lands on solved (all 259,800 stickers).
    let t_inv = Instant::now();
    let mut state_from_solved = solved.clone();
    for batch in &commits {
        let recipe = kernel.recipe(&word_steps_json(batch)).expect("batch recipe");
        match kernel.derive(&state_from_solved, &recipe, &none).expect("derive") {
            Derivation::Derived(d) => state_from_solved = d.state,
            Derivation::Refused(r) => panic!("refused: {}", r.refusal.message),
        }
    }
    let mut s0_labels = vec![0i32; SLOTS];
    for (dst, &src) in state_from_solved.labels().iter().enumerate() {
        s0_labels[src as usize] = dst as i32;
    }
    let start_state = kernel.state_from_labels(s0_labels).expect("valid start state");
    assert_ne!(start_state.digest(), solved_digest, "start state must be scrambled");
    println!(
        "Start state S_0 computed in {:.2}s (digest={}...)",
        t_inv.elapsed().as_secs_f64(),
        &start_state.digest()[..16]
    );

    let tmp = TempDir::new("b-whole-solve");
    let session_dir = tmp.path().join("session");
    let exports_dir = tmp.path().join("exports");
    let backup_dir = tmp.path().join("backup");
    let unpacked_dir = tmp.path().join("unpacked");
    fs::create_dir_all(&exports_dir).unwrap();
    fs::create_dir_all(&backup_dir).unwrap();
    fs::create_dir_all(&unpacked_dir).unwrap();

    // 1. Create live session and commit all 618 batches.
    let secret = Secret::fixed([9; 32]);
    let disk = SessionDisk::lock_disk(Box::new(FsDisk::new(&session_dir).expect("FsDisk"))).expect("lock");
    let store = JournalStore::create(Box::new(disk)).expect("JournalStore::create");
    let recorder = store.recorder();
    let mut layer = CommandLayer::new(
        kernel.clone(),
        Table::h08().with_drafts(),
        secret.clone(),
        store,
        "k2-b-solve",
        start_state,
        none.clone(),
    );
    layer.set_recorder(Box::new(recorder)).expect("recorder");
    let mut shell = Shell::new(secret.clone(), "shell");

    let t_commits = Instant::now();
    let mut chunk_t = Instant::now();
    for (idx, batch) in commits.iter().enumerate() {
        commit_batch(&mut layer, &mut shell, batch);
        let n = idx + 1;
        if n % 100 == 0 || n == commits.len() {
            println!(
                "  committed {n}/{} (chunk time {:.2}s, elapsed {:.2}s, peak_ws={:.1}MB)",
                commits.len(),
                chunk_t.elapsed().as_secs_f64(),
                t_commits.elapsed().as_secs_f64(),
                process_peak_memory_bytes().0 as f64 / (1024.0 * 1024.0)
            );
            chunk_t = Instant::now();
        }
    }
    drop(commits);
    let commits_s = t_commits.elapsed().as_secs_f64();

    assert_eq!(layer.snapshot().labels(), solved.labels(), "final live state must be solved on all 259,800 stickers");
    let pos_before = layer.position();
    let digest_before = pos_before.revision.digest.clone();
    assert_eq!(digest_before, solved_digest);
    assert_eq!(pos_before.order, 618);
    let session_bytes_before = dir_size_bytes(&session_dir);
    println!(
        "PART 1 (618 commits): {:.2}s | order={} | digest={}... | session_size={} bytes ({:.2} MiB) | peak_ws={:.1} MiB",
        commits_s,
        pos_before.order,
        &digest_before[..16],
        session_bytes_before,
        session_bytes_before as f64 / (1024.0 * 1024.0),
        process_peak_memory_bytes().0 as f64 / (1024.0 * 1024.0)
    );

    // 2. Close session and resume it.
    let t_close = Instant::now();
    drop(layer);
    let close_s = t_close.elapsed().as_secs_f64();

    let t_resume = Instant::now();
    let reopened_store =
        JournalStore::open(Box::new(SessionDisk::existing(&session_dir).expect("existing disk"))).expect("open store");
    let docs_history = reopened_store.history_reader();
    let recorder = reopened_store.recorder();
    let mut layer =
        CommandLayer::open(kernel.clone(), Table::h08().with_drafts(), secret.clone(), reopened_store).expect("resume");
    let resume_s = t_resume.elapsed().as_secs_f64();
    assert!(layer.recovery().is_none(), "unexpected recovery: {:?}", layer.recovery());
    layer.set_recorder(Box::new(recorder)).expect("recorder");
    let docs = SharedDocuments::new(DocumentStore::new(
        kernel.clone(),
        Table::h08().with_drafts(),
        docs_history,
        Box::new(FsFiles::new(&exports_dir).expect("FsFiles")),
        "session.c600log",
    ));
    layer.set_documents(Box::new(docs));
    let mut shell = Shell::new(secret.clone(), "resumed");

    let pos_resumed = layer.position();
    assert_eq!(pos_resumed.revision.digest, digest_before, "resumed digest mismatch");
    assert_eq!(pos_resumed.order, pos_before.order, "resumed order mismatch");
    assert_eq!(pos_resumed.moves, pos_before.moves, "resumed moves history mismatch");
    assert_eq!(layer.snapshot().labels(), solved.labels(), "resumed stickers mismatch on 259,800 stickers");
    println!(
        "PART 2 (close + resume): close={:.3}s | resume={:.2}s | order={} | digest_ok=true | peak_ws={:.1} MiB",
        close_s,
        resume_s,
        pos_resumed.order,
        process_peak_memory_bytes().0 as f64 / (1024.0 * 1024.0)
    );

    // 3. Backup (P9 first part), unpack elsewhere, and resume the unpacked copy.
    let stop = AtomicBool::new(false);
    let backup_fs = BackupFs::new(Places::default(), admission::SOLVE.single);
    let backup = Backup::new(&kernel, None, &backup_fs);
    let backup_zip = backup_dir.join("whole-solve.zip");
    let t_backup = Instant::now();
    let manifest = backup
        .write(&layer.store().history_reader(), &session_dir, &backup_zip, &mut |_| {}, &stop)
        .expect("backup write");
    let backup_s = t_backup.elapsed().as_secs_f64();
    let backup_bytes = fs::metadata(&backup_zip).expect("backup zip metadata").len();

    let t_unpack = Instant::now();
    let unpacked_manifest = backup
        .unpack(&backup_zip, &unpacked_dir, &mut |_| {}, &stop)
        .expect("backup unpack");
    let unpack_s = t_unpack.elapsed().as_secs_f64();
    assert_eq!(unpacked_manifest, manifest, "unpacked manifest differs");

    let t_unpack_resume = Instant::now();
    let unpacked_disk = SessionDisk::existing(&unpacked_dir).expect("unpacked disk");
    let unpacked_store = JournalStore::open_pending(unpacked_disk.prepare()).expect("open unpacked");
    let unpacked_layer =
        CommandLayer::open(kernel.clone(), Table::h08().with_drafts(), secret.clone(), unpacked_store)
            .expect("resume unpacked");
    let unpack_resume_s = t_unpack_resume.elapsed().as_secs_f64();
    assert!(unpacked_layer.recovery().is_none(), "unpacked recovery: {:?}", unpacked_layer.recovery());
    let pos_unpacked = unpacked_layer.position();
    assert_eq!(pos_unpacked.revision.digest, digest_before, "unpacked digest mismatch");
    assert_eq!(pos_unpacked.order, pos_before.order, "unpacked order mismatch");
    assert_eq!(pos_unpacked.moves, pos_before.moves, "unpacked moves mismatch");
    assert_eq!(unpacked_layer.snapshot().labels(), solved.labels(), "unpacked stickers mismatch");
    drop(unpacked_layer);
    println!(
        "PART 3 (backup + unpack + resume): backup={:.2}s ({} bytes / {:.2} MiB) | unpack={:.2}s | unpack_resume={:.2}s | peak_ws={:.1} MiB",
        backup_s,
        backup_bytes,
        backup_bytes as f64 / (1024.0 * 1024.0),
        unpack_s,
        unpack_resume_s,
        process_peak_memory_bytes().0 as f64 / (1024.0 * 1024.0)
    );

    // 4. Export row lookup & behavior on the live 15.76M-turn session.
    // 4a. file.proof.export (is it built?)
    let proof_r = shell
        .invoke(
            &mut layer,
            "file.proof.export",
            json::object([
                ("history", Value::String("session".into())),
                ("destination", Value::String("proof.zip".into())),
            ]),
        )
        .expect("file.proof.export invoke");
    println!("EXPORT file.proof.export -> {:?}", proof_r.status);
    assert_eq!(proof_r.status.code(), Some(cmd_code::ROW_NOT_BUILT));

    // 4b. file.log.export (format: "c600log" - 1.0 log)
    let t_exp_log = Instant::now();
    let exp_log_r = shell
        .invoke(
            &mut layer,
            "file.log.export",
            json::object([
                ("history", Value::String("session".into())),
                ("format", Value::String("c600log".into())),
                ("destination", Value::String("whole.c600log".into())),
            ]),
        )
        .expect("file.log.export c600log invoke");
    let exp_log_end = if matches!(exp_log_r.status, Status::Running(_)) {
        layer.run_jobs();
        layer.outcome(&exp_log_r.command, &exp_log_r.request).expect("outcome")
    } else {
        exp_log_r
    };
    let exp_log_s = t_exp_log.elapsed().as_secs_f64();
    let exported_log_path = exports_dir.join("whole.c600log");
    let exported_log_bytes = fs::metadata(&exported_log_path).expect("exported c600log metadata").len();
    println!(
        "EXPORT file.log.export(c600log) in {:.2}s ({} bytes / {:.2} MiB) -> {:?}",
        exp_log_s,
        exported_log_bytes,
        exported_log_bytes as f64 / (1024.0 * 1024.0),
        exp_log_end.status
    );
    assert!(matches!(exp_log_end.status, Status::Completed(_)), "c600log export failed: {:?}", exp_log_end.status);
    assert_eq!(layer.revision().digest, digest_before, "c600log export changed session");
    assert_eq!(layer.position().order, pos_before.order);

    // 4b-replay. Replay the exported 1.0 log (`file.log.check` -> `c600_log::compile`) and verify solved on all 259,800 stickers.
    let t_chk_log = Instant::now();
    let chk_r = shell
        .invoke(&mut layer, "file.log.check", json::object([("file", Value::String("whole.c600log".into()))]))
        .expect("file.log.check invoke");
    let chk_end = if matches!(chk_r.status, Status::Running(_)) {
        layer.run_jobs();
        layer.outcome(&chk_r.command, &chk_r.request).expect("check outcome")
    } else {
        chk_r
    };
    let chk_log_s = t_chk_log.elapsed().as_secs_f64();
    let chk_digest = match &chk_end.status {
        Status::Completed(c) => c.result.as_ref().expect("check result ref").digest.clone(),
        other => panic!("file.log.check did not complete: {other:?}"),
    };
    let chk_val = layer.document_result(&chk_digest).expect("check document result");
    println!(
        "REPLAY file.log.check(whole.c600log) in {:.2}s -> passed={:?} state={:?} peak_ws={:.1} MiB",
        chk_log_s,
        chk_val.get("passed"),
        chk_val.get("state"),
        process_peak_memory_bytes().0 as f64 / (1024.0 * 1024.0)
    );
    assert_eq!(chk_val.get("passed"), Some(&Value::Bool(true)), "exported c600log replay failed: {}", chk_val.canonical());
    assert_eq!(chk_val.get("state").and_then(Value::as_str), Some(solved_digest.as_str()), "exported c600log end state not solved");

    // 4c. file.log.export (format: "c600" - old 0.4 proof log)
    let t_exp_c600 = Instant::now();
    let exp_c600_r = shell
        .invoke(
            &mut layer,
            "file.log.export",
            json::object([
                ("history", Value::String("session".into())),
                ("format", Value::String("c600".into())),
                ("destination", Value::String("old.c600.json.gz".into())),
            ]),
        )
        .expect("file.log.export c600 invoke");
    let exp_c600_end = if matches!(exp_c600_r.status, Status::Running(_)) {
        layer.run_jobs();
        layer.outcome(&exp_c600_r.command, &exp_c600_r.request).expect("outcome")
    } else {
        exp_c600_r
    };
    let exp_c600_s = t_exp_c600.elapsed().as_secs_f64();
    println!("EXPORT file.log.export(c600) in {:.2}s -> {:?}", exp_c600_s, exp_c600_end.status);
    assert!(matches!(exp_c600_end.status, Status::Failed(_) | Status::Refused(_)), "old log form must refuse");
    assert_eq!(layer.revision().digest, digest_before, "c600 export changed session");
    assert_eq!(layer.position().order, pos_before.order);

    // 4d. Also verify the old 0.4 proof log's 2,000,000-turn cap specifically on a solved-start session (2.1M turns < 64 MiB JSON).
    {
        let small_dir = tmp.path().join("small-c600-cap");
        let small_exp = tmp.path().join("small-exports");
        fs::create_dir_all(&small_exp).unwrap();
        let s_disk = SessionDisk::lock_disk(Box::new(FsDisk::new(&small_dir).unwrap())).unwrap();
        let s_store = JournalStore::create(Box::new(s_disk)).unwrap();
        let s_hist = s_store.history_reader();
        let mut s_layer = CommandLayer::new(
            kernel.clone(),
            Table::h08().with_drafts(),
            secret.clone(),
            s_store,
            "k2-b-cap",
            solved.clone(),
            none.clone(),
        );
        let s_docs = SharedDocuments::new(DocumentStore::new(
            kernel.clone(),
            Table::h08().with_drafts(),
            s_hist,
            Box::new(FsFiles::new(&small_exp).unwrap()),
            "session.c600log",
        ));
        s_layer.set_documents(Box::new(s_docs));
        let mut s_shell = Shell::new(secret.clone(), "cap");
        let batch_210k: Vec<i64> = (0..210_000).map(|i| if i % 2 == 0 { 1 } else { -1 }).collect();
        for _ in 0..10 {
            commit_batch(&mut s_layer, &mut s_shell, &batch_210k);
        }
        let before_digest = s_layer.revision().digest.clone();
        let r = s_shell
            .invoke(
                &mut s_layer,
                "file.log.export",
                json::object([
                    ("history", Value::String("session".into())),
                    ("format", Value::String("c600".into())),
                    ("destination", Value::String("cap.c600.json.gz".into())),
                ]),
            )
            .unwrap();
        s_layer.run_jobs();
        let end = s_layer.outcome(&r.command, &r.request).unwrap();
        println!("EXPORT file.log.export(c600, 2.1M turns solved-start) -> {:?}", end.status);
        let Status::Failed(err) = &end.status else {
            panic!("expected 2,000,000-turn refusal: {:?}", end.status);
        };
        assert!(err.detail.contains("2,000,000"), "expected 2,000,000 refusal: {}", err.detail);
        assert_eq!(s_layer.revision().digest, before_digest, "refused export must leave session unchanged");
    }

    // 5. Capture --expect from the live writer BEFORE closing, then close and run c600-k2-judge replay.
    let writer_pos = layer.position();
    let live_journal_bytes = fs::read(session_dir.join("journal")).expect("writer journal");
    let scan = journal::scan(&live_journal_bytes);
    let genesis_hash = sha256_hex(&scan.payloads[0]);
    let frames_count = scan.payloads.len() as i64;
    let expect_json = json::object([
        ("session", Value::String(writer_pos.revision.session.clone())),
        ("kernel", Value::String(c600_kernel::build().to_owned())),
        ("identity", identity_json(&kernel.identity())),
        ("genesis", Value::String(genesis_hash)),
        ("length", Value::Int(writer_pos.order as i64)),
        ("frames", Value::Int(frames_count)),
        ("last", Value::String(writer_pos.revision.digest.clone())),
        ("journal", Value::String(sha256_hex(&live_journal_bytes))),
    ]);
    drop(layer);

    let expect_path = tmp.path().join("expect.json");
    let out_path = tmp.path().join("judge-out.json");
    fs::write(&expect_path, expect_json.canonical()).expect("write expect");

    let judge_bin = checkout().join(if cfg!(windows) {
        "rust/target/release/c600-k2-judge.exe"
    } else {
        "rust/target/release/c600-k2-judge"
    });
    assert!(judge_bin.is_file(), "c600-k2-judge release binary missing at {}", judge_bin.display());

    let t_judge = Instant::now();
    let judge_out = Command::new(&judge_bin)
        .arg("replay")
        .arg(&session_dir)
        .arg("--expect")
        .arg(&expect_path)
        .arg("--out")
        .arg(&out_path)
        .output()
        .expect("run c600-k2-judge");
    let judge_s = t_judge.elapsed().as_secs_f64();
    let judge_stderr = String::from_utf8_lossy(&judge_out.stderr);
    assert_eq!(judge_out.status.code(), Some(0), "c600-k2-judge failed: {judge_stderr}");

    let report_bytes = fs::read(&out_path).expect("read judge out");
    let report = json::parse(&report_bytes).expect("parse judge out");
    assert_eq!(report.get("exit"), Some(&Value::Int(0)));
    let entries = report.get("entries").and_then(Value::as_array).expect("entries");
    let mut actions_replayed = 0i64;
    let mut last_after = String::new();
    for row in entries {
        assert_eq!(row.get("first_difference"), Some(&Value::Null), "difference in row: {}", row.canonical());
        if row.get("number").is_some() {
            actions_replayed += 1;
            last_after = row.get("after").and_then(Value::as_str).unwrap_or("").to_owned();
        }
    }
    assert_eq!(actions_replayed, 618, "judge action count mismatch");
    assert_eq!(last_after, solved_digest, "judge final state digest is not solved");

    let final_session_bytes = dir_size_bytes(&session_dir);
    println!(
        "PART 5 (c600-k2-judge replay): {:.2}s | exit=0 | actions={} | final_solved=true | final_session_size={} bytes ({:.2} MiB) | peak_ws={:.1} MiB",
        judge_s,
        actions_replayed,
        final_session_bytes,
        final_session_bytes as f64 / (1024.0 * 1024.0),
        process_peak_memory_bytes().0 as f64 / (1024.0 * 1024.0)
    );
}
