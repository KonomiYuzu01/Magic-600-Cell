//! Independent audit tests for P8-01..P8-15 and adversarial attacks on the C bridge (c600-shell-host).
//! Uses a synthetic PS1.38 manifest from files in `research/` so all tests run offline without `work/`.

mod clock;
#[path = "../../tests/common/mod.rs"]
mod common;
#[path = "../../../../rust/c600-session/tests/walk/mod.rs"]
mod walk;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;
use c600_render::FakeCore;
use c600_research::panel;
use c600_session::fresh::{watch, Step};
use c600_shell_host::research::*;
use c600_shell_host::results::*;
use c600_shell_host::turns::{Opening, Puzzle, Turns};
use c600_shell_host::*;
use common::support::SIZE;
use common::{functions, Shim};
use walk::{unfinished, Walk};

type Exact = Arc<c600_jumble::Context>;

const CORPUS_MANIFEST_FORMAT: &str = "ps1.38-git-manifest/1";
const CAMERA: [f32; 16] = [0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
const MANIFEST: &str = "synthetic/MANIFEST.json";
const R01: &str = "research/jumbling/restoration/15-lowering-machine/results/certificates/R01.json";
const R01_CHECK: &str = "research/jumbling/restoration/15-lowering-machine/results/certificates/R01-check.json";
const STOP: &str = "research/jumbling/restoration/15-lowering-machine/results/runs/s7305-pstar.json";
const JAMS: &str = "research/jumbling/restoration/16-six-jams/jams.json";
const TABLE: &str =
    "research/jumbling/restoration/13-tutorial-runner/runs/dev/d2-s7302/component-checkpoint/tables/00021.json";
const R01_TABLE_DIGEST: &str = "2430f4cc99ea121a6d3476ec21b66fc401e277d13809ad5e1c979e6e0abe1472";
const R01_GROUP: &str = "15/macro:research/jumbling/restoration/15-lowering-machine/results/certificates/R01.json#";
const MENU: &str = "fixtures/wj-I_a.menu.json";
const SUPPORTED: &str = "obligations/supported-statement.json";
const BUNDLE_OUT: &str = "out/bundle.zip";
const LEAN_OUT: &str = "out/obligation.lean";

fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn path_str(p: &Path) -> String {
    p.to_str().expect("UTF-8").to_owned()
}

fn fresh(tag: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("p8-audit-bridge").join(format!(
        "{tag}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&folder);
    // A test that runs first in a new checkout finds nothing here.
    std::fs::create_dir_all(folder.parent().unwrap()).unwrap();
    folder
}

fn s(v: &str) -> Value {
    Value::String(v.to_owned())
}

fn field(value: &Value, at: &str) -> Value {
    at.split('/').fold(value.clone(), |v, k| {
        v.get(k).cloned().unwrap_or_else(|| panic!("no `{k}` of `{at}` in {}", v.canonical()))
    })
}

fn array(value: &Value, at: &str) -> Vec<Value> {
    field(value, at).as_array().unwrap().to_vec()
}

fn read_text(call: impl Fn(*mut u8, u32, &mut u32) -> i32) -> String {
    let mut size = 0u32;
    assert_eq!(call(ptr::null_mut(), 0, &mut size), M6H_E_INVALID_ARGUMENT);
    let mut buf = vec![0u8; size as usize];
    assert_eq!(call(buf.as_mut_ptr(), size, &mut size), M6H_OK);
    assert_eq!(buf.pop(), Some(0));
    String::from_utf8(buf).unwrap()
}

fn synthetic_manifest(paths: &[&str]) -> Vec<u8> {
    let mut records = Vec::new();
    let mut entries: Vec<(String, String)> = Vec::new();
    for &p in paths {
        let bytes = std::fs::read(checkout().join(p)).unwrap();
        let stored_sha = sha256_hex(&bytes);
        let val = json::parse(&bytes).unwrap();
        let canon = val.canonical();
        let canon_sha = sha256_hex(canon.as_bytes());
        let blob = format!("blob-{}", &stored_sha[..16]);
        entries.push((p.to_owned(), blob.clone()));
        records.push(Value::Object(BTreeMap::from([
            ("path".into(), s(p)),
            ("git_blob".into(), s(&blob)),
            ("stored_sha256".into(), s(&stored_sha)),
            ("stored_bytes".into(), Value::Int(bytes.len() as i64)),
            ("decoded_sha256".into(), s(&stored_sha)),
            ("decoded_bytes".into(), Value::Int(bytes.len() as i64)),
            ("canonical_sha256".into(), s(&canon_sha)),
            ("canonical_bytes".into(), Value::Int(canon.len() as i64)),
        ])));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let mut full = String::new();
    for (p, b) in &entries {
        full.push_str(p);
        full.push('\0');
        full.push_str(b);
        full.push('\n');
    }
    let rec_sha = sha256_hex(Value::Array(records.clone()).canonical().as_bytes());
    let full_sha = sha256_hex(full.as_bytes());
    Value::Object(BTreeMap::from([
        ("format".into(), s(CORPUS_MANIFEST_FORMAT)),
        ("records".into(), Value::Array(records)),
        ("auxiliary_corpus".into(), Value::Array(Vec::new())),
        ("record_manifest_sha256".into(), s(&rec_sha)),
        ("full_corpus_manifest_sha256".into(), s(&full_sha)),
        ("full_corpus_entries".into(), Value::Int(entries.len() as i64)),
    ]))
    .canonical()
    .into_bytes()
}

fn supported_vector() -> (Vec<u8>, String) {
    let bytes = std::fs::read(checkout().join("docs/architecture/1.0/language/format-packet/vectors.json")).unwrap();
    let vectors = json::parse(&bytes).unwrap();
    let vector = vectors
        .get("obligations")
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .find(|v| v.get("id").and_then(Value::as_str) == Some("supported-statement"))
        .unwrap();
    let given = vector.get("given").unwrap();
    let body = format!("{}\n", given.get("body").unwrap().canonical()).into_bytes();
    let id = field(given, "statement/id/content/sha256").as_str().unwrap().to_owned();
    (body, id)
}

fn four_members_args() -> Value {
    json::object([("manifest", s(MANIFEST)), ("members", Value::Array(vec![s(R01), s(R01_CHECK), s(STOP), s(JAMS)]))])
}

fn r01_check_args(with_group: bool) -> Value {
    let mut fields = BTreeMap::from([
        ("checker".into(), s("s15.macro")),
        ("certificate".into(), s(R01)),
        ("inputs".into(), json::object([("table", s(TABLE)), ("menu", s(MENU)), ("jams", s(JAMS))])),
        ("level".into(), s("poses")),
        ("digest".into(), s(R01_TABLE_DIGEST)),
        ("puzzle".into(), s("jumbling")),
    ]);
    if with_group {
        fields.insert("group".into(), s(R01_GROUP));
    }
    Value::Object(fields)
}

struct Run {
    shim: *mut Shim,
    host: *mut ShellHost,
    temp_dirs: Vec<PathBuf>,
}

impl Run {
    fn new() -> Self {
        let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
        let assets = path_str(&checkout().join("assets"));
        let mut host = ptr::null_mut();
        let code = unsafe { m6h_create(&functions(), shim.cast(), assets.as_ptr(), assets.len(), &mut host) };
        assert_eq!(code, M6H_OK);
        let run = Self { shim, host, temp_dirs: Vec::new() };
        unsafe {
            run.ok(m6h_set_viewport(host, SIZE.0, SIZE.1));
            run.ok(m6h_set_camera(host, CAMERA.as_ptr()));
        }
        run
    }

    fn error(&self) -> String {
        read_text(|b, n, o| unsafe { m6h_last_error(self.host, b, n, o) })
    }

    fn answer(&self) -> Value {
        json::parse(read_text(|b, n, o| unsafe { m6h_answer(self.host, b, n, o) }).as_bytes()).unwrap()
    }

    fn ok(&self, code: i32) {
        assert_eq!(code, M6H_OK, "{}", self.error());
    }

    #[allow(clippy::mut_from_ref)]
    fn fake(&self) -> &mut FakeCore {
        unsafe { &mut (*self.shim).fake }
    }

    fn pump(&self) -> i32 {
        unsafe { m6h_pump(self.host) }
    }

    fn frame(&self) -> M6hFrame {
        let mut out = M6hFrame::default();
        self.ok(unsafe { m6h_frame(self.host, &mut out) });
        out
    }

    fn settle(&self) {
        for _ in 0..2 {
            self.fake().complete();
            self.ok(self.pump());
        }
    }

    fn open_solving(&mut self, tag: &str) -> PathBuf {
        let folder = fresh(tag);
        let fs = path_str(&folder);
        let menu = path_str(&checkout().join("research/jumbling/fixtures/wj-I_a.json"));
        unsafe {
            self.ok(m6h_open_session(
                self.host,
                M6H_PUZZLE_JUMBLE_OFF,
                fs.as_ptr(),
                fs.len(),
                menu.as_ptr(),
                menu.len(),
                ptr::null(),
                0,
                ptr::null_mut(),
            ));
        }
        self.settle();
        self.temp_dirs.push(folder.clone());
        folder
    }

    /// Sends a lifecycle request: why it was refused, if it was.
    fn lifecycle(&self, request: Value) -> Result<(), String> {
        let request = request.canonical();
        // SAFETY: a live handle and readable bytes.
        let code = unsafe { c600_shell_host::lifecycle::m6h_lifecycle(self.host, request.as_ptr(), request.len()) };
        if code == M6H_OK {
            Ok(())
        } else {
            Err(self.error())
        }
    }

    fn route(&self, row: &str, folder: &Path, fixture: &Path) -> Result<(), String> {
        let menu = checkout().join("research/jumbling/fixtures/wj-I_a.json");
        let mut args = BTreeMap::from([
            ("session".to_owned(), s(folder.to_str().unwrap())),
            ("menu".to_owned(), s(menu.to_str().unwrap())),
        ]);
        if row != "session.resume" {
            args.insert("confirm".to_owned(), Value::Bool(true));
        }
        if row == "session.practice" {
            args.insert("fixture".to_owned(), s(fixture.to_str().unwrap()));
        }
        self.lifecycle(json::object([("row", s(row)), ("args", Value::Object(args))]))
    }

    fn research_open_raw(&self, folder: &Path, reopen: u32) -> i32 {
        let fs = path_str(folder);
        unsafe { m6h_research_open(self.host, fs.as_ptr(), fs.len(), reopen) }
    }

    fn research_open(&mut self, folder: &Path, reopen: bool) -> Value {
        self.ok(self.research_open_raw(folder, u32::from(reopen)));
        if !reopen {
            self.temp_dirs.push(folder.to_path_buf());
        }
        let st = self.await_open();
        assert_eq!(field(&st, "state"), s("open"), "{}", st.canonical());
        st
    }

    fn await_open(&self) -> Value {
        clock::wait_until("the opening", || {
            let st = self.research_status();
            if field(&st, "state") != s("loading") {
                Ok(st)
            } else {
                Err(st.canonical())
            }
        })
    }

    fn research_close(&self) {
        self.ok(unsafe { m6h_research_close(self.host) });
    }

    fn research_status(&self) -> Value {
        self.ok(unsafe { m6h_research_status(self.host) });
        self.answer()
    }

    fn jobs(&self) -> Value {
        self.ok(unsafe { m6h_jobs(self.host) });
        self.answer()
    }

    fn cancel(&self, owner: u32, job: u64) -> (u32, Value) {
        let mut c = u32::MAX;
        self.ok(unsafe { m6h_job_cancel(self.host, owner, job, &mut c) });
        (c, self.answer())
    }

    fn research_grant_read_async(&self, name: &str, path: &Path) -> Value {
        let ps = path_str(path);
        self.ok(unsafe { m6h_research_grant_read(self.host, name.as_ptr(), name.len(), ps.as_ptr(), ps.len()) });
        self.answer()
    }

    fn research_grant_read(&self, name: &str, path: &Path) -> Value {
        let accepted = self.research_grant_read_async(name, path);
        clock::wait_until(name, || {
            let st = self.research_status();
            let entry = st.get("grants").unwrap().get(name).unwrap();
            if field(entry, "state") != s("loading") {
                assert_eq!(field(entry, "job"), field(&accepted, "job"));
                Ok(entry.clone())
            } else {
                Err(entry.canonical())
            }
        })
    }

    fn research_grant_write_raw(&self, name: &str, path: &Path) -> i32 {
        let ps = path_str(path);
        unsafe { m6h_research_grant_write(self.host, name.as_ptr(), name.len(), ps.as_ptr(), ps.len()) }
    }

    fn research_grant_write(&self, name: &str, path: &Path) -> Value {
        self.ok(self.research_grant_write_raw(name, path));
        self.answer()
    }

    fn grant_all(&mut self, tag: &str, with_conventions: bool) -> PathBuf {
        let dir = fresh(tag);
        std::fs::create_dir_all(&dir).unwrap();
        let manifest_path = dir.join("MANIFEST.json");
        std::fs::write(&manifest_path, synthetic_manifest(&[R01, R01_CHECK, STOP, JAMS])).unwrap();
        let fixture = std::fs::read(checkout().join("research/jumbling/fixtures/wj-I_a.json")).unwrap();
        let menu_bytes = json::parse(&fixture).unwrap().get("menu").unwrap().canonical().into_bytes();
        let menu_path = dir.join("menu.json");
        std::fs::write(&menu_path, menu_bytes).unwrap();
        let sup_path = dir.join("supported.json");
        std::fs::write(&sup_path, supported_vector().0).unwrap();

        assert_eq!(field(&self.research_grant_read(MANIFEST, &manifest_path), "state"), s("ready"));
        assert_eq!(field(&self.research_grant_read(MENU, &menu_path), "state"), s("ready"));
        assert_eq!(field(&self.research_grant_read(SUPPORTED, &sup_path), "state"), s("ready"));
        for name in [R01, R01_CHECK, STOP, JAMS, TABLE] {
            assert_eq!(field(&self.research_grant_read(name, &checkout().join(name)), "state"), s("ready"));
        }
        if with_conventions {
            let (_, claims) = self.research_run(panel::rows::CLAIMS, json::object([("group", s(R01_GROUP))]));
            let deps = array(&claims, "answer/answer/rows")[0]
                .get("preflight")
                .and_then(|p| p.get("dependencies"))
                .and_then(Value::as_array)
                .map(<[Value]>::to_vec)
                .unwrap_or_default();
            for dep in deps {
                if let Some(p) = dep.get("path").and_then(Value::as_str) {
                    assert_eq!(field(&self.research_grant_read(p, &checkout().join(p)), "state"), s("ready"));
                }
            }
        }
        self.research_grant_write(BUNDLE_OUT, &dir.join("bundle.zip"));
        self.research_grant_write(LEAN_OUT, &dir.join("obligation.lean"));
        self.temp_dirs.push(dir.clone());
        dir
    }

    fn research_invoke_raw(&self, row: &str, args: Value) -> (i32, u64) {
        let a = args.canonical();
        let mut job = 0;
        let c = unsafe { m6h_research_invoke(self.host, row.as_ptr(), row.len(), a.as_ptr(), a.len(), &mut job) };
        (c, job)
    }

    fn research_invoke(&self, row: &str, args: Value) -> (Value, u64) {
        let (c, j) = self.research_invoke_raw(row, args);
        self.ok(c);
        (self.answer(), j)
    }

    fn research_read_raw(&self, cmd: &str, req: &str) -> i32 {
        unsafe { m6h_research_read(self.host, cmd.as_ptr(), cmd.len(), req.as_ptr(), req.len()) }
    }

    fn research_read(&self, receipt: &Value) -> Value {
        let cmd = field(receipt, "command").as_str().unwrap().to_owned();
        let req = field(receipt, "request").as_str().unwrap().to_owned();
        self.ok(self.research_read_raw(&cmd, &req));
        self.answer()
    }

    fn settled_row(&self, receipt: &Value) -> Value {
        clock::wait_until("the end of the row", || {
            self.ok(self.pump());
            let r = self.research_read(receipt);
            if field(&r, "state") != s("loading") {
                Ok(r)
            } else {
                Err(r.canonical())
            }
        })
    }

    fn research_run(&self, row: &str, args: Value) -> (Value, Value) {
        let (receipt, _) = self.research_invoke(row, args);
        let read = self.settled_row(&receipt);
        (receipt, read)
    }

    fn shared(&self, receipt: &Value) -> Value {
        let cmd = field(receipt, "command").as_str().unwrap().to_owned();
        let req = field(receipt, "request").as_str().unwrap().to_owned();
        self.ok(unsafe { m6h_job_result(self.host, cmd.as_ptr(), cmd.len(), req.as_ptr(), req.len(), ptr::null(), 0) });
        self.answer()
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        unsafe {
            m6h_destroy(self.host);
            drop(Box::from_raw(self.shim));
        }
        for d in &self.temp_dirs {
            let _ = std::fs::remove_dir_all(d);
        }
    }
}

/// Every file and folder below `dir`, a file with its bytes, but for the lock file, which only its holder may read.
fn contents(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut open = vec![dir.to_owned()];
    while let Some(at) = open.pop() {
        for entry in std::fs::read_dir(at).into_iter().flatten() {
            let path = entry.unwrap().path();
            let silent = path.is_dir() || path.ends_with("lock");
            found.insert(path.clone(), if silent { Vec::new() } else { std::fs::read(&path).unwrap() });
            if path.is_dir() {
                open.push(path);
            }
        }
    }
    found
}

/// P8-01: neither kind of session opens the other's folder, and the refused journal keeps every byte, a torn tail
/// included.
#[test]
fn audit_p8_01_neither_profile_opens_or_changes_the_others_journal() {
    let mut run = Run::new();
    let solve = run.open_solving("p801-solve");
    let mut pass = 0u32;
    run.ok(unsafe { m6h_close_session(run.host, 1, &mut pass) });

    // Direction 1: m6h_research_open on solving folder (clean + torn tail) -> refused without mutating journal.
    let solve_journal = solve.join("journal");
    let mut bytes = std::fs::read(&solve_journal).unwrap();
    for tail in [&[][..], &[42, 0][..]] {
        bytes.extend_from_slice(tail);
        std::fs::write(&solve_journal, &bytes).unwrap();
        run.ok(run.research_open_raw(&solve, 1));
        let st = run.await_open();
        assert_eq!(field(&st, "state"), s("error"));
        assert_eq!(field(&st, "code"), s("LG3:capability.grant_mismatch"));
        assert_eq!(std::fs::read(&solve_journal).unwrap(), bytes);
        run.research_close();
    }

    // Direction 2: Turns::resume on a research journal, and on a solving session that lies in a research folder.
    let res_folder = fresh("p801-res");
    run.research_open(&res_folder, false);
    run.research_close();
    let nested = res_folder.join("objects/deeper/solve");
    std::fs::create_dir_all(nested.parent().unwrap()).unwrap();
    std::fs::rename(&solve, &nested).unwrap();

    let kernel = Arc::new(Kernel::load(&checkout().join("assets")).unwrap());
    let assets = checkout().join("assets");
    let menu_path = checkout().join("research/jumbling/fixtures/wj-I_a.json");
    let gate = kernel_check();
    let resume = |folder: &Path| {
        let assets = assets.clone();
        Turns::resume(Opening {
            kernel: kernel.clone(),
            exact: Box::new(move || c600_shell_host::preload::load_exact(&assets)),
            folder,
            menu_file: &menu_path,
            overlay: None,
            gate: &gate,
            disk: None,
        })
        .err()
    };
    let journal = res_folder.join("journal");
    let mut bytes = std::fs::read(&journal).unwrap();
    for tail in [&[][..], &[42, 0][..]] {
        bytes.extend_from_slice(tail);
        std::fs::write(&journal, &bytes).unwrap();
        let before = contents(&res_folder);
        for folder in [&res_folder, &nested] {
            let refused = resume(folder);
            assert!(contents(&res_folder) == before, "{folder:?}: {refused:?} after a change on disk");
            let refused = refused.expect("a solving session here is refused");
            assert!(refused.contains("LG3:capability.grant_mismatch"), "{refused}");
        }
    }
    // P8-22: nor does a refused resume complete a folder that lacks its objects.
    let incomplete = fresh("p801-incomplete");
    std::fs::create_dir_all(&incomplete).unwrap();
    for name in ["journal", "lock"] {
        std::fs::copy(res_folder.join(name), incomplete.join(name)).unwrap();
    }
    let before = contents(&incomplete);
    assert!(resume(&incomplete).is_some());
    assert!(contents(&incomplete) == before, "a refused resume added {:?}", contents(&incomplete).keys());
    let _ = std::fs::remove_dir_all(&incomplete);
    // Nor does a new solving session start inside the research folder, by either way in.
    let before = contents(&res_folder);
    let inside = res_folder.join("objects/deeper/new");
    let created = Turns::create(
        Opening {
            kernel: kernel.clone(),
            exact: Box::new(|| c600_shell_host::preload::load_exact(&assets)),
            folder: &inside,
            menu_file: &menu_path,
            overlay: None,
            gate: &gate,
            disk: None,
        },
        Puzzle::JumbleOff,
    );
    assert!(created.err().expect("refused").contains("LG3:capability.grant_mismatch"));
    let args = json::object([
        ("session", s(inside.to_str().unwrap())),
        ("menu", s(menu_path.to_str().unwrap())),
        ("confirm", Value::Bool(true)),
    ]);
    let request = json::object([("row", s("session.new")), ("args", args)]).canonical();
    // SAFETY: a live handle and readable bytes.
    let code = unsafe { c600_shell_host::lifecycle::m6h_lifecycle(run.host, request.as_ptr(), request.len()) };
    assert_ne!(code, M6H_OK);
    assert!(contents(&res_folder) == before, "a refused new session changed the research folder");
    // The solving session was not harmed: outside the research folder it opens.
    let free = fresh("p801-free");
    std::fs::rename(&nested, &free).unwrap();
    assert_eq!(resume(&free), None);
    let _ = std::fs::remove_dir_all(&free);
    let _ = std::fs::remove_dir_all(&res_folder);
}

/// The kernel check of this checkout, which every opening of a session needs.
fn kernel_check() -> overlay::Gate {
    match overlay::checkout_gate() {
        Ok(gate) => gate,
        Err(refusal) => panic!("the kernel check: {refusal}"),
    }
}

/// Why a new solving session does not start in `folder`, where `meanwhile` happens while its model loads.
fn solve_refused(folder: &Path, meanwhile: &dyn Fn()) -> Option<String> {
    let assets = checkout().join("assets");
    let exact = || {
        meanwhile();
        c600_shell_host::preload::load_exact(&assets)
    };
    let menu = checkout().join("research/jumbling/fixtures/wj-I_a.json");
    let (kernel, exact) = (Arc::new(Kernel::load(&assets).unwrap()), Box::new(exact));
    let gate = kernel_check();
    let opening = Opening { kernel, exact, folder, menu_file: &menu, overlay: None, gate: &gate, disk: None };
    Turns::create(opening, Puzzle::JumbleOff).err()
}

/// P8-16: a research folder is known by its journal when its marker is gone, and refused when neither tells what it is.
#[test]
fn audit_p8_16_no_solve_starts_inside_a_damaged_research_folder() {
    let mut run = Run::new();
    let research = fresh("p816-research");
    run.research_open(&research, false);
    run.research_close();
    let menu = checkout().join("research/jumbling/fixtures/wj-I_a.json");
    let mismatch = "LG3:capability.grant_mismatch";

    // First only the marker is gone, then the journal is damaged too, and then the marker is back.
    let whole = contents(&research);
    let inside = research.join("objects/solve");
    std::fs::remove_file(research.join("research/session")).unwrap();
    for (step, kind) in ["a research session", "does not say which kind", "a research session"].into_iter().enumerate()
    {
        if step == 1 {
            let mut bytes = whole[&research.join("journal")].clone();
            bytes[60] ^= 1;
            std::fs::write(research.join("journal"), bytes).unwrap();
        }
        if step == 2 {
            std::fs::write(research.join("research/session"), &whole[&research.join("research/session")]).unwrap();
        }
        let before = contents(&research);
        let refused = solve_refused(&inside, &|| ()).expect("refused");
        assert!(refused.contains(mismatch) && refused.contains(kind), "{refused}");
        let args = json::object([
            ("session", s(inside.to_str().unwrap())),
            ("menu", s(menu.to_str().unwrap())),
            ("confirm", Value::Bool(true)),
        ]);
        let request = json::object([("row", s("session.new")), ("args", args)]).canonical();
        // SAFETY: a live handle and readable bytes.
        let code = unsafe { c600_shell_host::lifecycle::m6h_lifecycle(run.host, request.as_ptr(), request.len()) };
        assert_ne!(code, M6H_OK);
        assert!(run.error().contains(mismatch), "{}", run.error());
        assert!(contents(&research) == before);
    }

    // A folder with a file that is only called journal is no session.
    let above = fresh("p816-diary");
    std::fs::create_dir_all(&above).unwrap();
    run.temp_dirs.push(above.clone());
    std::fs::write(above.join("journal"), b"Dear diary").unwrap();
    assert_eq!(solve_refused(&above.join("solve"), &|| ()), None);
}

/// P8-16: when a research session opens in the folder above while a new solve loads its model, only one of the two gets
/// its place.
#[test]
fn audit_p8_16_a_solve_and_the_research_above_it_do_not_both_open() {
    let mut run = Run::new();
    let above = fresh("p816-above");
    std::fs::create_dir_all(&above).unwrap();
    run.temp_dirs.push(above.clone());
    let opened = std::cell::Cell::new(false);
    let refused = solve_refused(&above.join("solve"), &|| {
        run.ok(run.research_open_raw(&above, 0));
        opened.set(field(&run.await_open(), "state") == s("open"));
        run.research_close();
    });
    assert_eq!(opened.get(), refused.is_some(), "{refused:?}");
    assert_eq!(above.join("research").exists(), opened.get());
}

/// P8-16: when a research session arrives in the folder above from elsewhere while a new solve loads its model, the
/// solve is refused at its first write and leaves nothing.
#[test]
fn audit_p8_16_a_new_solve_looks_above_again_before_it_writes() {
    let mut run = Run::new();
    let research = fresh("p816-elsewhere");
    run.research_open(&research, false);
    run.research_close();
    let whole = contents(&research);
    let above = fresh("p816-arrives");
    std::fs::create_dir_all(&above).unwrap();
    run.temp_dirs.push(above.clone());
    let refused = solve_refused(&above.join("new/solve"), &|| {
        for (path, bytes) in &whole {
            let to = above.join(path.strip_prefix(&research).unwrap());
            if path.is_dir() {
                std::fs::create_dir_all(to).unwrap();
            } else {
                std::fs::create_dir_all(to.parent().unwrap()).unwrap();
                std::fs::write(to, bytes).unwrap();
            }
        }
    });
    assert!(refused.expect("refused").contains("LG3:capability.grant_mismatch"));
    let moved =
        |(path, bytes): (&PathBuf, &Vec<u8>)| (above.join(path.strip_prefix(&research).unwrap()), bytes.clone());
    assert!(contents(&above) == whole.iter().map(moved).collect());
}

/// P8-02 bridge attacks: path forms, folder becoming solving session after grant_write,
/// a failed replacement of a grant, and m6h_research_open below an active solving folder.
#[test]
fn audit_p8_02_bridge_paths_post_grant_session_and_nested_open() {
    let mut run = Run::new();
    let solve = run.open_solving("p802-solve");
    let res = fresh("p802-res");
    run.research_open(&res, false);
    let _scratch = run.grant_all("p802-files", false);
    run.research_run(panel::rows::IMPORT, four_members_args());

    // 1. Path variants to solving journal rejected by grant_write and grant_read
    let canon = solve.canonicalize().unwrap();
    let verbatim = format!(r"\\?\{}\journal", canon.to_str().unwrap().trim_start_matches(r"\\?\"));
    for bad in [
        solve.join("journal"),
        solve.join("JOURNAL"),
        solve.join("journal."),
        solve.join("journal "),
        solve.join("journal:stream"),
        solve.join("objects/../journal"),
        PathBuf::from(&verbatim),
    ] {
        assert_eq!(run.research_grant_write_raw("bad", &bad), M6H_E_HOST, "write must reject {bad:?}");
        assert_eq!(field(&run.research_grant_read("bad", &bad), "state"), s("error"), "read must reject {bad:?}");
    }

    // 2. Folder becomes a solving session AFTER grant_write -> export refused, solving journal intact!
    let later = fresh("p802-later");
    std::fs::create_dir_all(&later).unwrap();
    run.temp_dirs.push(later.clone());
    run.research_grant_write("later_j", &later.join("journal"));
    // Now open a solving session in `later` on a second handle!
    let run2 = Run::new();
    let later_s = path_str(&later);
    let menu = path_str(&checkout().join("research/jumbling/fixtures/wj-I_a.json"));
    unsafe {
        run2.ok(m6h_open_session(
            run2.host,
            M6H_PUZZLE_JUMBLE_OFF,
            later_s.as_ptr(),
            later_s.len(),
            menu.as_ptr(),
            menu.len(),
            ptr::null(),
            0,
            ptr::null_mut(),
        ));
    }
    let orig_journal = std::fs::read(later.join("journal")).unwrap();
    let (_, exp) = run.research_run(
        panel::rows::BUNDLE,
        json::object([("records", Value::Array(vec![s(R01)])), ("destination", s("later_j"))]),
    );
    assert_eq!(field(&exp, "state"), s("error"));
    assert_eq!(field(&exp, "code"), s("LG3:capability.not_granted"));
    assert_eq!(std::fs::read(later.join("journal")).unwrap(), orig_journal);

    // 3. NEW-6: a failed replacement keeps the old file, and the status names that file beside the error.
    let old_file = _scratch.join("old.txt");
    std::fs::write(&old_file, b"kept-bytes").unwrap();
    assert_eq!(field(&run.research_grant_read(R01, &checkout().join(R01)), "state"), s("ready"));
    let err_grant = run.research_grant_read(R01, &_scratch.join("does-not-exist.json"));
    let old = s(&sha256_hex(&std::fs::read(checkout().join(R01)).unwrap()));
    assert_eq!((field(&err_grant, "state"), field(&err_grant, "sha256")), (s("error"), old));
    // A name that never held a file has none to name.
    let never = run.research_grant_read("never", &_scratch.join("does-not-exist.json"));
    assert_eq!((field(&never, "state"), field(&never, "sha256")), (s("error"), Value::Null));
    // The old file is the one the next check reads.
    let (_, check_read) = run.research_run(panel::rows::CHECK, r01_check_args(false));
    assert_eq!(field(&check_read, "state"), s("current"));

    // 4. NEW-3: no research session opens below the solving session, at any depth or by another spelling, whether its
    // folder exists or not, and nothing appears there. No refusal needs a close before the next opening.
    run.research_close();
    let empty = solve.join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    let before = contents(&solve);
    let verbatim = PathBuf::from(format!(r"\\?\{}\deep", canon.to_str().unwrap().trim_start_matches(r"\\?\")));
    for nested in [
        solve.join("objects/nested-research"),
        solve.join("a/b/c/d"),
        solve.join("objects/../again"),
        empty.clone(),
        verbatim,
    ] {
        run.ok(run.research_open_raw(&nested, 0));
        let st = run.await_open();
        assert_eq!((field(&st, "open"), field(&st, "state")), (Value::Bool(false), s("error")), "{nested:?}");
        assert!(contents(&solve) == before, "{nested:?}");
        assert!(nested == empty || !nested.exists(), "{nested:?}");
    }
    assert_eq!(std::fs::read_dir(&empty).unwrap().count(), 0);
    run.research_open(&fresh("p802-beside"), false);
    run.research_close();
}

/// NEW-4 and NEW-2: only a published job is too late to cancel, a cancelled or failed one is not live; a cancelled row
/// job is listed until its lane is free; and a cancelled opening leaves nothing and needs no close.
#[test]
fn audit_cancel_edge_cases_and_half_written_open() {
    let mut run = Run::new();
    let folder = fresh("cancel-open");
    run.temp_dirs.push(folder.clone());
    // The worker is held, so every cancel here comes before the job's end.
    let hold = |run: &Run| {
        let (gate, pass) = clock::Gate::new();
        // SAFETY: a live handle between two calls.
        unsafe { &mut *run.host }.watch_research(Some(Arc::new(move || pass.block())));
        gate
    };
    let gate = hold(&run);
    run.ok(run.research_open_raw(&folder, 0));
    let open_job = field(&run.answer(), "job").as_i64().unwrap() as u64;
    gate.wait_arrived("the worker takes the opening");
    let (won, _) = run.cancel(M6H_JOB_RESEARCH, open_job);
    assert_eq!(won, 1);
    let st = run.research_status();
    assert_eq!(field(&st, "state"), s("cancelled"));
    assert_eq!(field(&st, "open"), Value::Bool(false));
    assert_eq!(field(&st, "live_jobs"), Value::Int(0));
    gate.release("a call waited for the opening");

    let not_live = (0, s("m6h:job.not_live"));
    let too_late = (0, s("m6h:job.too_late"));
    let again = |run: &Run, job: u64| {
        let (won, answer) = run.cancel(M6H_JOB_RESEARCH, job);
        (won, field(&answer, "code"))
    };
    assert_eq!(again(&run, open_job), not_live);

    // The next opening needs no close, and the cancelled one left nothing.
    let folder2 = fresh("cancel-open-2");
    let opened = run.research_open(&folder2, false);
    assert!(!folder.exists());
    assert_eq!(again(&run, open_job), not_live);
    // This one was published, and so is a grant that is ready.
    assert_eq!(again(&run, field(&opened, "job").as_i64().unwrap() as u64), too_late);
    let _scratch = run.grant_all("cancel-rows", false);
    let ready = run.research_grant_read("ready", &_scratch.join("menu.json"));
    assert_eq!(again(&run, field(&ready, "job").as_i64().unwrap() as u64), too_late);
    let failed = run.research_grant_read("ready", &_scratch.join("missing.json"));
    assert_eq!(again(&run, field(&failed, "job").as_i64().unwrap() as u64), not_live);

    // A check that fails publishes nothing.
    let bad = json::object([
        ("checker", s("no.such")),
        ("certificate", s(R01)),
        ("inputs", json::object([])),
        ("level", s("poses")),
        ("digest", s(R01_TABLE_DIGEST)),
        ("puzzle", s("jumbling")),
    ]);
    let (bad_rcpt, bad_job) = run.research_invoke(panel::rows::CHECK, bad);
    assert_eq!(field(&run.settled_row(&bad_rcpt), "state"), s("error"));
    assert_eq!(again(&run, bad_job), not_live);

    // A cancelled check stays in the list until its lane is free, and from then on another check is accepted.
    let gate = hold(&run);
    let (chk_rcpt, chk_job) = run.research_invoke(panel::rows::CHECK, r01_check_args(false));
    assert_ne!(chk_job, 0, "{}", run.answer().canonical());
    gate.wait_arrived("the worker takes the check");
    assert_eq!(run.cancel(M6H_JOB_RESEARCH, chk_job).0, 1);
    assert_eq!(again(&run, chk_job), not_live);
    assert_eq!(field(&run.research_status(), "live_jobs"), Value::Int(1), "its lane is free before the worker is");
    let (early, early_job) = run.research_invoke(panel::rows::CHECK, r01_check_args(false));
    assert_eq!(early_job, 0, "a second check in the lane: {}", early.canonical());
    gate.release("a call waited for the check");
    clock::wait_until("the end of the cancelled check", || match field(&run.research_status(), "live_jobs") {
        Value::Int(0) => Ok(()),
        live => Err(live.canonical()),
    });
    let (next, next_job) = run.research_invoke(panel::rows::CHECK, r01_check_args(false));
    assert_ne!(next_job, 0, "the lane is not free: {}", next.canonical());
    assert_eq!(field(&run.settled_row(&next), "state"), s("current"));
    assert_eq!(again(&run, next_job), too_late);
    assert_eq!(field(&run.research_read(&chk_rcpt), "code"), s("KN7:cancelled.by_user"));
    assert_eq!(again(&run, chk_job), not_live);

    // A grant that waits behind a check can be cancelled once.
    let gate = hold(&run);
    let (_, _) = run.research_invoke(panel::rows::CHECK, r01_check_args(false));
    gate.wait_arrived("the worker takes the check before the grant");
    let g = run.research_grant_read_async("extra", &_scratch.join("menu.json"));
    let gjob = field(&g, "job").as_i64().unwrap() as u64;
    let (gw, _) = run.cancel(M6H_JOB_RESEARCH, gjob);
    assert_eq!(gw, 1);
    assert_eq!(again(&run, gjob), not_live);
    gate.release("a call waited for the check before the grant");
}

/// NEW-2: an opening that is cancelled at any moment leaves an empty folder empty and an existing journal byte for byte
/// as it was, and the next opening needs no close.
#[test]
fn audit_a_cancelled_opening_changes_nothing_at_any_moment() {
    let mut run = Run::new();
    let folder = fresh("cancel-existing");
    run.research_open(&folder, false);
    run.grant_all("cancel-existing-files", false);
    run.research_run(panel::rows::IMPORT, four_members_args());
    run.research_run(panel::rows::CHECK, r01_check_args(false));
    run.research_close();
    let empty = fresh("cancel-empty");
    std::fs::create_dir_all(&empty).unwrap();
    run.temp_dirs.push(empty.clone());

    let mut cancelled = 0;
    for (target, reopen) in [(&folder, 1), (&empty, 0)] {
        let before = contents(target);
        for step in 0..60 {
            run.ok(run.research_open_raw(target, reopen));
            let job = field(&run.answer(), "job").as_i64().unwrap() as u64;
            thread::sleep(Duration::from_micros(500 * step));
            if run.cancel(M6H_JOB_RESEARCH, job).0 == 0 {
                break;
            }
            cancelled += 1;
            // Every other time the worker is waited for by a close, and else by the next opening itself.
            if step % 2 == 0 {
                run.research_close();
                assert!(contents(target) == before, "{target:?} changed by a cancel after step {step}");
                assert!(reopen == 1 || std::fs::read_dir(target).unwrap().count() == 0, "step {step}");
            }
        }
        // Whoever won the last round, the folder opens and holds what it held.
        if [s("cancelled"), s("closed")].contains(&field(&run.research_status(), "state")) {
            run.ok(run.research_open_raw(target, reopen));
        }
        let st = run.await_open();
        assert_eq!(field(&st, "state"), s("open"), "{}", st.canonical());
        if reopen == 1 {
            assert_eq!(field(&array(&st, "restored/imports")[0], "state"), s("restored"));
            assert_eq!(field(&array(&st, "restored/runs")[0], "state"), s("recorded"));
        }
        run.research_close();
    }
    assert!(cancelled > 2, "no cancel came in time");
}

/// NEW-2: an opening that fails after everything is prepared puts everything back, and the next one needs no close.
#[test]
fn audit_a_failed_opening_changes_nothing() {
    let mut run = Run::new();
    // The new folder's parent is a file, which only the first write finds out.
    let scratch = fresh("failed-open");
    std::fs::create_dir_all(&scratch).unwrap();
    run.temp_dirs.push(scratch.clone());
    std::fs::write(scratch.join("file"), b"a file").unwrap();
    let before = contents(&scratch);
    for _ in 0..2 {
        run.ok(run.research_open_raw(&scratch.join("file/session"), 0));
        let st = run.await_open();
        assert_eq!((field(&st, "state"), field(&st, "code")), (s("error"), s("m6h:research.open_failed")));
        assert!(contents(&scratch) == before);
    }
    // An existing journal that takes no write.
    let folder = scratch.join("session");
    run.research_open(&folder, false);
    run.research_close();
    let journal = folder.join("journal");
    let before = contents(&folder);
    let locked = |on: bool| {
        let mut access = std::fs::metadata(&journal).unwrap().permissions();
        access.set_readonly(on);
        std::fs::set_permissions(&journal, access).unwrap();
    };
    locked(true);
    run.ok(run.research_open_raw(&folder, 1));
    let st = run.await_open();
    locked(false);
    assert_eq!((field(&st, "state"), field(&st, "open")), (s("error"), Value::Bool(false)));
    assert!(contents(&folder) == before);
    let job = field(&st, "job").as_i64().unwrap() as u64;
    assert_eq!(field(&run.cancel(M6H_JOB_RESEARCH, job).1, "code"), s("m6h:job.not_live"));
    run.research_open(&folder, true);
    run.research_close();
}

/// P8-05, P8-06, P8-14, frame-thread polling, closing while active, and same handle after reopen!
#[test]
fn audit_p8_05_06_14_polling_close_and_same_handle_reopen() {
    let mut run = Run::new();
    let folder = fresh("reopen-same");
    run.research_open(&folder, false);
    run.temp_dirs.retain(|d| d != &folder);
    let scratch = run.grant_all("reopen-same-files", true);
    let (imp_r, imp_read) = run.research_run(panel::rows::IMPORT, four_members_args());
    assert_eq!(field(&imp_read, "state"), s("current"));

    let (gate, pass) = clock::Gate::new();
    unsafe { &mut *run.host }.watch_research(Some(Arc::new(move || pass.block())));
    // P8-05: concurrent check + claims -> shared results report stale=true on revision mismatch alone
    let (chk1, chk1_job) = run.research_invoke(panel::rows::CHECK, r01_check_args(true));
    let (clm, _) = run.research_invoke(panel::rows::CLAIMS, json::object([("group", s(R01_GROUP))]));

    // Frame-thread polling while worker is busy: pump, frame, status, read, jobs must return promptly!
    gate.wait_arrived("the worker takes the check");
    gate.check_call("frame-thread polling waited for the worker", || {
        run.ok(run.pump());
        let _ = run.frame();
        let _ = run.research_status();
        assert_eq!(field(&run.research_read(&chk1), "state"), s("loading"));
        let _ = run.jobs();
    });
    gate.release("frame-thread polling waited for the worker");

    assert_eq!(field(&run.settled_row(&chk1), "state"), s("current"));
    let clm_read = run.settled_row(&clm);
    assert_eq!(field(&clm_read, "state"), s("stale"));
    assert_eq!(field(&clm_read, "research_moved"), Value::Bool(false));
    assert_eq!(field(&run.shared(&clm), "stale"), Value::Bool(true));

    // P8-06: queued bundle export + regrant -> writes old file, not new file; import staled immediately
    let (q, _) = run.research_invoke(panel::rows::CLAIMS, json::object([]));
    let (exp, _) = run.research_invoke(
        panel::rows::BUNDLE,
        json::object([("destination", s(BUNDLE_OUT)), ("records", Value::Array(vec![s(R01)]))]),
    );
    let other = scratch.join("redirected.zip");
    run.research_grant_write(BUNDLE_OUT, &other);
    assert_eq!(field(&run.research_read(&imp_r), "state"), s("stale"));
    run.settled_row(&q);
    let exp_read = run.settled_row(&exp);
    assert!(!other.exists());
    assert!(std::fs::read(scratch.join("bundle.zip")).unwrap().starts_with(b"PK"));
    assert_eq!(field(&exp_read, "state"), s("stale"));

    // P8-14: pin last_valid across VALUES (64) inventory runs
    let (chk2, chk2_read) = run.research_run(panel::rows::CHECK, r01_check_args(false));
    let sha = field(&chk2_read, "answer/answer/run").as_str().unwrap().to_owned();
    for _ in 0..VALUES {
        run.research_run(panel::rows::INVENTORY, json::object([]));
    }
    assert_eq!(field(&run.research_read(&chk2), "state"), s("current"));
    assert_eq!(field(&run.shared(&chk2), "dropped"), Value::Bool(false));
    assert_eq!(field(&run.research_status(), "last_valid/research.check.run/stale"), Value::Bool(false));

    // Close and REOPEN SAME FOLDER on SAME HANDLE!
    run.research_close();
    let reopened = run.research_open(&folder, true);
    assert_eq!(field(&array(&reopened, "restored/imports")[0], "state"), s("restored"));
    assert_eq!(array(&reopened, "restored/runs").len(), 2);

    // Old job handle and old receipt from launch 1 rejected on reopened session!
    let (cw, cans) = run.cancel(M6H_JOB_RESEARCH, chk1_job);
    assert_eq!((cw, field(&cans, "code")), (0, s("m6h:job.not_live")));
    assert_eq!(
        run.research_read_raw(field(&chk1, "command").as_str().unwrap(), field(&chk1, "request").as_str().unwrap()),
        M6H_E_HOST
    );
    assert_eq!(run.shared(&chk1), Value::Null);

    // Two runs of one check restored in order (grouped then standalone), reproduce revives both!
    let (_, runs_before) = run.research_run(panel::rows::RUNS, json::object([]));
    let rows = array(&runs_before, "answer/answer/rows");
    assert_eq!(rows.len(), 2);
    assert_eq!(field(&rows[0], "group"), s(R01_GROUP));
    assert_eq!(field(&rows[1], "group"), Value::Null);
    let (_, repro) = run.research_run(panel::rows::REPRODUCE, json::object([("run", s(&sha))]));
    assert_eq!(field(&repro, "answer/answer/answer/kind"), s("same"));
    let (_, word) = run.research_run(panel::rows::WORD, json::object([("group", s(R01_GROUP))]));
    assert_eq!(array(&word, "answer/answer/rows").len(), 2);

    // Close while worker is actively running a check -> no hang, lock released so fresh handle reopens!
    let (_, _) = run.research_invoke(panel::rows::REPRODUCE, json::object([("run", s(&sha))]));
    run.research_close();

    // Corrupt imports.json and reopen on SAME handle -> not_available, refuses overwrite!
    let idx = folder.join("research/imports.json");
    std::fs::write(&idx, b"corrupt").unwrap();
    let damaged = run.research_open(&folder, true);
    assert_eq!(field(&array(&damaged, "restored/imports")[0], "state"), s("not_available"));
    let _s2 = run.grant_all("reopen-damaged-files", false);
    let (_, bad_imp) = run.research_run(panel::rows::IMPORT, four_members_args());
    assert_eq!(field(&bad_imp, "code"), s(c600_command::code::PERSISTENCE_FORMAT));
    let detail = field(&bad_imp, "detail");
    assert!(detail.as_str().is_some_and(|why| why.contains("import indexes")), "{detail:?}");
    assert_eq!(std::fs::read(&idx).unwrap(), b"corrupt");

    // Destroy handle while worker is running -> lock released so a new Run can reopen immediately!
    let (_, _) = run.research_invoke(panel::rows::REPRODUCE, json::object([("run", s(&sha))]));
    drop(run);

    let mut run_after = Run::new();
    run_after.temp_dirs.push(folder.clone());
    let st = run_after.research_open(&folder, true);
    assert_eq!(field(&st, "open"), Value::Bool(true));
    run_after.research_close();
}

/// P8-15: verify solving/research isolation in both directions with synthetic manifest (draft, preview, live job, receipts).
#[test]
fn audit_p8_15_isolation_both_directions() {
    let mut run = Run::new();
    let _solve = run.open_solving("p815-solve");
    let word = [1i32];
    run.ok(unsafe { m6h_set_draft_word(run.host, word.as_ptr(), word.len()) });
    let preview_args = json::object([(
        "draft",
        json::object([(
            "recipe",
            Value::Array(vec![json::object([("kind", s("word")), ("moves", Value::Array(vec![Value::Int(1)]))])]),
        )]),
    )]);
    let mut preview_job = 0u64;
    let pa = preview_args.canonical();
    run.ok(unsafe { m6h_invoke(run.host, "operation.preview".as_ptr(), 17, pa.as_ptr(), pa.len(), &mut preview_job) });
    let preview_rcpt = run.answer();
    assert_ne!(preview_job, 0);
    run.settle();

    // Register solving tool and start a live solving job
    run.ok(unsafe {
        m6h_register_row(run.host, b"m".as_ptr(), 1, b"go".as_ptr(), 2, b"Go".as_ptr(), 2, ptr::null(), 0)
    });
    let mut solve_job = 0u64;
    run.ok(unsafe { m6h_invoke(run.host, "tool.m.go".as_ptr(), 9, b"{}".as_ptr(), 2, &mut solve_job) });
    assert_ne!(solve_job, 0);

    let res_folder = fresh("p815-res");
    run.research_open(&res_folder, false);
    let _scratch = run.grant_all("p815-files", false);
    run.research_run(panel::rows::IMPORT, four_members_args());
    let (chk_rcpt, chk_job) = run.research_invoke(panel::rows::CHECK, r01_check_args(false));

    // Solving m6h_finish_job with research job ID does nothing; cross-owner cancels refused
    run.ok(unsafe { m6h_finish_job(run.host, chk_job, b"1".as_ptr(), 1, ptr::null(), 0, ptr::null(), 0) });
    assert_eq!(run.answer(), Value::Null);
    assert_eq!(run.cancel(M6H_JOB_RESEARCH, solve_job).0, 0);
    assert_eq!(run.cancel(M6H_JOB_SESSION, chk_job).0, 0);

    // Research refuses solving rows with preview ID; solving refuses research rows
    let (rc, rj) =
        run.research_invoke_raw("operation.execute", json::object([("preview", Value::Int(preview_job as i64))]));
    assert_eq!((rc, rj), (M6H_E_HOST, 0));
    assert!(run.error().contains("LG3:capability.grant_mismatch"));

    let mut sj = 0u64;
    let sc = unsafe {
        m6h_invoke(run.host, panel::rows::INVENTORY.as_ptr(), panel::rows::INVENTORY.len(), b"{}".as_ptr(), 2, &mut sj)
    };
    assert_eq!(sj, 0);
    if sc == M6H_OK {
        assert_eq!(field(&run.answer(), "status/name"), s("refused"));
    }

    assert_eq!(field(&run.settled_row(&chk_rcpt), "state"), s("current"));

    // Cross-reading receipts refused / null
    assert_eq!(
        run.research_read_raw(
            field(&preview_rcpt, "command").as_str().unwrap(),
            field(&preview_rcpt, "request").as_str().unwrap()
        ),
        M6H_E_HOST
    );
    // Solving preview and job still alive and finish cleanly
    run.ok(unsafe { m6h_finish_job(run.host, solve_job, b"99".as_ptr(), 2, ptr::null(), 0, ptr::null(), 0) });
    let mut cj = 0u64;
    let ca = json::object([("preview", Value::Int(preview_job as i64))]).canonical();
    run.ok(unsafe { m6h_invoke(run.host, "operation.preview.cancel".as_ptr(), 24, ca.as_ptr(), ca.len(), &mut cj) });
    assert_eq!(field(&run.answer(), "status/name"), s("completed"));
}

/// P8-24: a solve adopts nothing that arrives in its new folder before it is marked, not even as its objects.
#[test]
fn audit_p8_24_a_solve_adopts_nothing_that_arrives_in_its_folder() {
    let solve = fresh("p824");
    let whole = std::rc::Rc::new(std::cell::RefCell::new(None));
    let (seen, folder) = (whole.clone(), solve.clone());
    watch(Some(Box::new(move |_, _| {
        if folder.is_dir() && seen.borrow().is_none() {
            let mut run = Run::new();
            run.research_open(&folder.join("objects"), false);
            run.research_close();
            // Its host does not take it away when it goes.
            run.temp_dirs.clear();
            *seen.borrow_mut() = Some(contents(&folder));
        }
        Ok(())
    })));
    let refused = solve_refused(&solve, &|| ());
    watch(None);
    let whole = whole.borrow_mut().take().expect("the folder was made");
    assert!(whole.contains_key(&solve.join("objects/research/session")));
    assert!(refused.is_some(), "a solve began around a research session");
    assert!(contents(&solve) == whole);
    let _ = std::fs::remove_dir_all(&solve);
}

/// P8-29: a journal that arrives while the model loads is not this solve's: it is neither cut nor used.
#[test]
fn audit_p8_29_a_new_solve_never_cuts_a_journal_that_it_did_not_make() {
    let solve = fresh("p829");
    let refused = solve_refused(&solve, &|| {
        std::fs::create_dir_all(&solve).unwrap();
        std::fs::write(solve.join("journal"), b"abc").unwrap();
    });
    let kept = std::fs::read(solve.join("journal")).ok();
    assert_eq!(kept.as_deref(), Some(b"abc".as_slice()), "{refused:?}");
    assert!(refused.is_some());
    assert_eq!(contents(&solve).into_keys().collect::<Vec<_>>(), [solve.join("journal")]);
    let _ = std::fs::remove_dir_all(&solve);
}

/// P8-42: a research session, or its marker alone, that arrives at any step of a new solve at its place or in its
/// objects stays there, and no solve is made around it.
#[test]
fn audit_p8_42_no_solve_is_made_around_research_that_arrives() {
    let mut run = Run::new();
    let research = fresh("p842-research");
    run.research_open(&research, false);
    run.research_close();
    let whole = contents(&research);
    let above = fresh("p842");
    let creators = Creators::new("p842-creators");
    for inside in ["", "objects/theirs"] {
        let mut arrivals = 0;
        for n in 1.. {
            std::fs::create_dir_all(&above).unwrap();
            let place = above.join("solve");
            let arrived = std::rc::Rc::new(std::cell::Cell::new(None));
            let (told, at, files, from, mut step) =
                (arrived.clone(), place.clone(), whole.clone(), research.clone(), 0);
            watch(Some(Box::new(move |kind, _| {
                step += 1;
                if step != n || kind == Step::Undo {
                    return Ok(());
                }
                let made = |folder: &Path| folder.join("journal").exists() && !folder.join("unfinished").exists();
                let begun = std::fs::read_dir(at.parent().unwrap()).unwrap().map(|entry| entry.unwrap().path());
                for folder in begun.collect::<Vec<_>>() {
                    if !inside.is_empty() && !folder.join("objects").is_dir() {
                        continue;
                    }
                    told.set(Some(made(&at)));
                    for (path, bytes) in &files {
                        // At the place itself only the marker and the files beside it: the others have the names of the
                        // solve's own.
                        let name = path.strip_prefix(&from).unwrap();
                        if path.is_dir() || inside.is_empty() && !name.starts_with("research") {
                            continue;
                        }
                        let to = folder.join(inside).join(name);
                        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
                        std::fs::write(to, bytes).unwrap();
                    }
                }
                Ok(())
            })));
            let made = Turns::create(creators.opening(&place), Puzzle::JumbleOff).map(drop);
            watch(None);
            match arrived.get() {
                Some(false) => {
                    arrivals += 1;
                    let why = made.err().unwrap_or_else(|| panic!("step {n}: a solve was made around `{inside}`"));
                    let left = contents(&above);
                    assert!(left.keys().any(|path| path.ends_with("research/session")), "step {n}: {why}");
                }
                // It came when the solve was there already.
                Some(true) => {}
                None if made.is_ok() && arrivals > 0 => break,
                None => made.unwrap(),
            }
            std::fs::remove_dir_all(&above).unwrap();
        }
        assert!(arrivals > 5, "{inside}: {arrivals}");
    }
    let _ = std::fs::remove_dir_all(&above);
}

/// P8-44: a file of another program that has the name of the new solve's first object, with its bytes or with others,
/// ends the creation; no solve with an empty journal is left at the place.
#[test]
fn audit_p8_44_a_solve_whose_first_record_is_not_written_is_not_made() {
    let model = fresh("p844-model");
    assert_eq!(solve_refused(&model, &|| ()), None);
    let whole = contents(&model);
    let mut objects = whole.iter().filter(|(path, _)| path.parent() == Some(&model.join("objects")));
    let ((object, bytes), None) = (objects.next().unwrap(), objects.next()) else { panic!("one object") };
    for theirs in [bytes.as_slice(), b"other bytes"] {
        // The folder that the first creation could not take back is not in the second one's way.
        let above = fresh(&format!("p844-{}", theirs.len()));
        std::fs::create_dir_all(&above).unwrap();
        let place = above.join("place");
        let (at, name, put) = (above.clone(), object.file_name().unwrap().to_owned(), theirs.to_vec());
        let mut came = false;
        watch(Some(Box::new(move |_, _| {
            for folder in std::fs::read_dir(&at).unwrap().map(|entry| entry.unwrap().path()) {
                if !came && folder.join("objects").is_dir() {
                    came = true;
                    std::fs::write(folder.join("objects").join(&name), &put).unwrap();
                }
            }
            Ok(())
        })));
        let refused = solve_refused(&place, &|| ());
        watch(None);
        assert!(refused.is_some(), "a solve began on {} foreign bytes", theirs.len());
        assert!(!place.join("journal").exists(), "{refused:?}");
        let mut left = contents(&above).into_iter().filter(|(path, _)| path.ends_with(object.file_name().unwrap()));
        assert_eq!(left.next().expect("the other program's file stays").1, theirs);
        let _ = std::fs::remove_dir_all(&above);
    }
    let _ = std::fs::remove_dir_all(&model);
}

/// P8-46: another creator makes the same solve at some step of the first, which then goes on, or stops at its next step.
/// The whole solve that stands opens afterwards.
#[test]
fn audit_p8_46_a_creator_that_comes_late_does_not_mark_the_solve_that_stands() {
    let creators = std::rc::Rc::new(Creators::new("late"));
    let mut met = 0;
    for stops in [false, true] {
        for n in 0.. {
            let place = creators.root.join(format!("place-{stops}-{n}"));
            let theirs = std::rc::Rc::new(std::cell::Cell::new(None));
            let (other, at, told, mut step) = (creators.clone(), place.clone(), theirs.clone(), 0);
            watch(Some(Box::new(move |_, _| {
                step += 1;
                if step == n + 1 {
                    told.set(Some(Turns::create(other.opening(&at), Puzzle::JumbleOff).is_ok()));
                }
                if stops && step > n + 1 {
                    return Err(std::io::Error::other("stopped"));
                }
                Ok(())
            })));
            let made = Turns::create(creators.opening(&place), Puzzle::JumbleOff).map(drop);
            watch(None);
            let Some(theirs) = theirs.get() else { break };
            assert!(!(theirs && made.is_ok()), "step {n}: two solves in one folder");
            if theirs {
                met += 1;
                creators.reopens(&place).unwrap_or_else(|why| panic!("step {n}, stops {stops}: {why}"));
            }
        }
    }
    assert!(met > 5, "{met}");
}

/// P8-30: the marker makes a folder research, whatever else of it is gone.
#[test]
fn audit_p8_30_a_marked_folder_is_research_whatever_is_missing() {
    let mut run = Run::new();
    let research = fresh("p830");
    run.research_open(&research, false);
    run.research_close();
    for gone in ["objects", "lock", "journal"] {
        let path = research.join(gone);
        if path.is_dir() {
            std::fs::remove_dir_all(path).unwrap()
        } else {
            std::fs::remove_file(path).unwrap()
        }
        let before = contents(&research);
        let inside = research.join("solve");
        let refused = solve_refused(&inside, &|| ()).unwrap_or_else(|| panic!("a solve began without `{gone}`"));
        assert!(refused.contains("a research session"), "{refused}");
        assert!(run.route("session.new", &inside, Path::new("")).is_err());
        assert!(contents(&research) == before, "without `{gone}`");
    }
}

/// The rest of rule 6 (P8-30): what has the marker of research and a solve's journal opens as neither, nor does a
/// research session whose marker is gone or another's, and a journal that says nothing opens as nothing. Nothing is
/// written before the refusal.
#[test]
fn audit_p8_30_a_folder_of_both_kinds_opens_as_neither() {
    let mut run = Run::new();
    let (solve, research) = (fresh("p830-solve"), fresh("p830-research"));
    run.temp_dirs.push(solve.clone());
    let mut pass = 0;
    for row in ["session.new", "session.resume"] {
        run.route(row, &solve, Path::new("")).unwrap();
        run.ok(unsafe { m6h_close_session(run.host, 1, &mut pass) });
    }
    run.research_open(&research, false);
    run.research_close();
    let assets = checkout().join("assets");
    let kernel = Arc::new(Kernel::load(&assets).unwrap());
    let exact = c600_shell_host::preload::load_exact(&assets).unwrap();
    let gate = kernel_check();
    let refusals = |folder: &Path| {
        let before = contents(folder);
        let menu = checkout().join("research/jumbling/fixtures/wj-I_a.json");
        let loaded = exact.clone();
        let exact = Box::new(move || Ok(loaded));
        let reopen =
            Opening { kernel: kernel.clone(), exact, folder, menu_file: &menu, overlay: None, gate: &gate, disk: None };
        run.ok(run.research_open_raw(folder, 1));
        let end = run.await_open();
        run.research_close();
        let refusals = [
            Turns::resume(reopen).err(),
            run.route("session.resume", folder, Path::new("")).err(),
            run.lifecycle(json::object([("inspect", s(folder.to_str().unwrap()))])).err(),
            field(&end, "message").as_str().map(str::to_owned),
            solve_refused(&folder.join("inside"), &|| ()),
        ];
        assert!(contents(folder) == before, "{refusals:?}");
        refusals.map(|refusal| refusal.expect("refused"))
    };

    // A solve that got the marker of research, with a torn tail that nobody cuts.
    std::fs::create_dir(solve.join("research")).unwrap();
    std::fs::write(solve.join("research/session"), b"research-0").unwrap();
    let mut journal = std::fs::read(solve.join("journal")).unwrap();
    journal.extend_from_slice(&[42, 0]);
    std::fs::write(solve.join("journal"), journal).unwrap();
    for refusal in refusals(&solve) {
        assert!(refusal.contains("LG3:capability.grant_mismatch"), "{refusal}");
    }
    // Research with the marker of another session, and without one.
    let marker = research.join("research/session");
    let whole = std::fs::read(&marker).unwrap();
    std::fs::write(&marker, b"research-0").unwrap();
    assert!(refusals(&research)[3].contains("identity missing or inconsistent"));
    std::fs::remove_file(&marker).unwrap();
    assert!(refusals(&research)[3].contains("identity missing or inconsistent"));
    // Without one, and with a journal that nobody may read: no solve goes into what it may be.
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(research.join("journal")).unwrap();
        let refusal = solve_refused(&research.join("inside"), &|| ()).expect("refused");
        assert!(refusal.contains("journal` does not read"), "{refusal}");
        drop(held);
        assert!(!research.join("inside").exists());
    }
    // With its marker, and a journal whose first frame does not read.
    std::fs::write(&marker, whole).unwrap();
    let mut journal = std::fs::read(research.join("journal")).unwrap();
    journal[60] ^= 1;
    std::fs::write(research.join("journal"), journal).unwrap();
    assert!(refusals(&research)[3].contains("first frame"));
}

/// Rule 8 (P8-63): the opener's own answer is what a research reopen tells, and it makes nothing that is missing.
#[test]
fn audit_p8_63_a_research_reopen_tells_the_openers_own_answer() {
    let mut run = Run::new();
    let research = fresh("p863");
    run.research_open(&research, false);
    run.research_close();
    let aside = fresh("p863-aside");
    std::fs::create_dir_all(aside.parent().unwrap()).unwrap();
    for (gone, why) in [
        ("lock", "KN4:busy.session_locked"),
        ("journal", "journal"),
        ("objects", "objects"),
        ("research/session", "identity missing or inconsistent"),
    ] {
        std::fs::rename(research.join(gone), &aside).unwrap();
        let before = contents(&research);
        run.ok(run.research_open_raw(&research, 1));
        let end = run.await_open();
        assert_eq!((field(&end, "state"), field(&end, "code")), (s("error"), s("m6h:research.open_failed")));
        let told = field(&end, "message");
        assert!(told.as_str().unwrap().contains(why), "without `{gone}`: {}", told.canonical());
        assert!(contents(&research) == before, "without `{gone}`");
        std::fs::rename(&aside, research.join(gone)).unwrap();
    }
    run.research_open(&research, true);
    run.research_close();
}

/// Rule 3 (P8-52, P8-53): where a solve may not begin, none is opened later either, by any way.
#[test]
fn audit_p8_53_a_solve_with_research_around_it_or_in_it_is_reopened_by_nobody() {
    let creators = Creators::new("p853");
    let run = Run::new();
    let place = creators.root.join("above/solve");
    Turns::create(creators.opening(&place), Puzzle::JumbleOff).map(drop).unwrap();
    creators.reopens(&place).unwrap();
    for research in ["above", "above/solve/objects/theirs", "above/solve/notes"] {
        let marked = creators.root.join(research).join("research");
        std::fs::create_dir_all(&marked).unwrap();
        std::fs::write(marked.join("session"), b"research-0").unwrap();
        let before = contents(&creators.root.join("above"));
        for (way, refusal) in [
            ("a reopen", creators.reopens(&place).err()),
            ("a resume", run.route("session.resume", &place, &creators.record).err()),
            ("a look", run.lifecycle(json::object([("inspect", s(place.to_str().unwrap()))])).err()),
        ] {
            let refusal = refusal.unwrap_or_else(|| panic!("{research}: {way} opened"));
            assert!(refusal.contains("LG3:capability.grant_mismatch"), "{research}: {way}: {refusal}");
        }
        assert!(contents(&creators.root.join("above")) == before, "{research}");
        std::fs::remove_dir_all(marked).unwrap();
    }
    creators.reopens(&place).unwrap();
}

/// Rule 3 (P8-54): research whose own folder leads into a solve does not open, and the solve gets no byte of it.
#[cfg(windows)]
#[test]
fn audit_p8_54_research_does_not_write_through_a_link_into_a_solve() {
    let mut run = Run::new();
    let (solve, research) = (run.open_solving("p854-solve"), fresh("p854-research"));
    run.research_open(&research, false);
    run.research_close();
    let theirs = contents(&solve);
    for own in ["research\\files", "research\\occurrences"] {
        let link = research.join(own);
        assert!(!link.exists(), "{own} is made with the first import");
        let made = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(&link).arg(&solve).output();
        assert!(made.unwrap().status.success());
        run.ok(run.research_open_raw(&research, 1));
        let end = run.await_open();
        assert_eq!(field(&end, "state"), s("error"), "{own}: {}", end.canonical());
        assert!(field(&end, "message").as_str().unwrap().contains("is not a plain folder"), "{}", end.canonical());
        std::fs::remove_dir(&link).unwrap();
        assert!(contents(&solve) == theirs, "{own}");
    }
    run.research_open(&research, true);
    run.research_close();
}

/// What the three creators of a solve start from.
struct Creators {
    root: PathBuf,
    kernel: Arc<Kernel>,
    exact: Exact,
    gate: overlay::Gate,
    menu: PathBuf,
    record: PathBuf,
}

impl Creators {
    fn new(tag: &str) -> Creators {
        let assets = checkout().join("assets");
        let kernel = Arc::new(Kernel::load(&assets).unwrap());
        let exact = c600_shell_host::preload::load_exact(&assets).unwrap();
        let menu = checkout().join("research/jumbling/fixtures/wj-I_a.json");
        let root = fresh(tag);
        std::fs::create_dir_all(&root).unwrap();
        c600_shell_host::fixture::write(kernel.clone(), &assets, &menu, &root.join("fixture"), &["KeyJ"]).unwrap();
        let record = root.join("fixture/fixture.json");
        Creators { root, kernel, exact, gate: kernel_check(), menu, record }
    }

    fn opening<'a>(&'a self, folder: &'a Path) -> Opening<'a> {
        let exact = self.exact.clone();
        let exact = Box::new(move || Ok(exact));
        Opening {
            kernel: self.kernel.clone(),
            exact,
            folder,
            menu_file: &self.menu,
            overlay: None,
            gate: &self.gate,
            disk: None,
        }
    }

    /// Reopens the solve in `folder` and replays it.
    fn reopens(&self, folder: &Path) -> Result<(), String> {
        Turns::resume(self.opening(folder))?.head().map(drop)
    }
}

impl Drop for Creators {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// Every way into `folder`, by its name: why it was refused, if it was. It holds a practice fixture in `practice`.
fn ways_in(run: &Run, research: &Run, creators: &Creators, folder: &Path) -> Vec<(String, Option<String>)> {
    let elsewhere = fresh("elsewhere");
    let record = &creators.record;
    let open_research = |folder: &Path, reopen| {
        run.ok(run.research_open_raw(folder, reopen));
        let end = run.await_open();
        run.research_close();
        field(&end, "message").as_str().map(str::to_owned)
    };
    let inside = folder.join("inside");
    let mut ways = Vec::new();
    for (at, place) in [("", folder), ("in it, ", inside.as_path())] {
        ways.push((format!("{at}a solve"), Turns::create(creators.opening(place), Puzzle::JumbleOff).err()));
        ways.push((format!("{at}a new solve"), run.route("session.new", place, record).err()));
        ways.push((format!("{at}a practice copy"), run.route("session.practice", place, record).err()));
        ways.push((format!("{at}research"), open_research(place, 0)));
        ways.push((format!("{at}a research reopen"), open_research(place, 1)));
    }
    ways.push(("a reopen".to_owned(), Turns::resume(creators.opening(folder)).err()));
    ways.push(("a resume".to_owned(), run.route("session.resume", folder, record).err()));
    ways.push(("a look".to_owned(), run.lifecycle(json::object([("inspect", s(folder.to_str().unwrap()))])).err()));
    let practice = folder.join("practice/fixture.json");
    ways.push(("a practice fixture".to_owned(), run.route("session.practice", &elsewhere, &practice).err()));
    assert!(!elsewhere.exists());
    let export = research.research_grant_write_raw("x", &folder.join("out.zip"));
    ways.push(("an export".to_owned(), (export != M6H_OK).then(|| research.error())));
    let read = research.research_grant_read("x", &folder.join("journal"));
    ways.push(("a file of it".to_owned(), field(&read, "detail").as_str().map(str::to_owned)));
    ways
}

/// Rule 3, P8-48: a folder that a crash left behind, and one with either mark of an earlier version, is refused on every
/// way: nobody opens it, builds in it or below it, exports into it or reads a file of it, and nothing of it changes.
#[test]
fn audit_p8_48_a_folder_whose_creation_did_not_end_is_refused_by_everyone() {
    let creators = Creators::new("crashed");
    let mut research = Run::new();
    research.research_open(&creators.root.join("research"), false);
    let run = Run::new();
    run.route("session.new", &creators.root.join("live"), &creators.record).unwrap();
    for left in ["a crash", "unfinished", "creating"] {
        let above = creators.root.join(format!("above {left}"));
        let place = above.join("session");
        if left == "a crash" {
            let stopped = std::cell::Cell::new(false);
            watch(Some(Box::new(move |step, _| {
                stopped.set(stopped.get() || step == Step::Publish);
                if stopped.get() {
                    Err(std::io::Error::other("crashed"))
                } else {
                    Ok(())
                }
            })));
        }
        let made = Turns::create(creators.opening(&place), Puzzle::JumbleOn).map(drop);
        watch(None);
        let folder = if left == "a crash" {
            made.unwrap_err();
            assert!(!place.join("journal").exists());
            unfinished(&above).remove(0)
        } else {
            made.unwrap();
            std::fs::write(place.join(left), []).unwrap();
            place
        };
        for (path, bytes) in contents(&creators.root.join("fixture")) {
            let to = folder.join("practice").join(path.strip_prefix(creators.root.join("fixture")).unwrap());
            if path.is_dir() {
                std::fs::create_dir_all(to).unwrap();
            } else {
                std::fs::create_dir_all(to.parent().unwrap()).unwrap();
                std::fs::write(to, bytes).unwrap();
            }
        }
        let before = contents(&folder);
        assert!(before.contains_key(&folder.join("journal")));
        if left == "a crash" {
            // The next creations beside it name it.
            research.research_close();
            let status = research.research_open(&above.join("research"), false);
            assert_eq!(array(&status, "unfinished_folders"), [s(folder.to_str().unwrap())]);
            run.route("session.new", &above.join("solve"), &creators.record).unwrap();
            assert_eq!(array(&run.answer(), "unfinished_folders"), [s(folder.to_str().unwrap())]);
        }
        for (way, refusal) in ways_in(&run, &research, &creators, &folder) {
            let refusal = refusal.unwrap_or_else(|| panic!("{left}: {way} began"));
            let named = refusal.contains("was not finished") || refusal.contains("is being built");
            assert!(named, "{left}: {way}: {refusal}");
        }
        assert!(contents(&folder) == before, "{left}");
    }
}

/// Walks through the creation of a solve by `creator` ([`Walk`]), in three threads.
fn walk_a_creation(creator: &'static str, steps: &str) {
    thread::scope(|scope| {
        for part in 0..3 {
            scope.spawn(move || walk_a_part(creator, steps, (part, 3)));
        }
    });
}

fn walk_a_part(creator: &'static str, steps: &str, part: (usize, usize)) {
    let creators = std::rc::Rc::new(Creators::new("walk"));
    let run = Run::new();
    let live = creators.root.join("live");
    run.route("session.new", &live, &creators.record).unwrap();
    let above = creators.root.join("above");
    let place = above.join("session");
    let status = || {
        run.lifecycle(json::object([])).unwrap();
        run.answer()
    };
    let rival = creators.clone();
    let walk = Walk {
        prepare: &|| {
            let _ = std::fs::remove_dir_all(&above);
            if creator != "a solve" {
                std::fs::create_dir(&above).unwrap();
            }
        },
        make: &|| {
            if creator == "a solve" {
                return Turns::create(creators.opening(&place), Puzzle::JumbleOn).map(drop);
            }
            let made = run.route(creator, &place, &creators.record);
            watch(None);
            if made.is_ok() {
                // Back to the solve that was open before.
                assert_eq!(field(&status(), "folder"), s(place.to_str().unwrap()));
                if let Value::Object(mut back) = field(&status(), "practice") {
                    back.insert("confirm".to_owned(), Value::Bool(true));
                    let request = json::object([("row", s("session.practice")), ("args", Value::Object(back))]);
                    run.lifecycle(request).unwrap();
                } else {
                    run.route("session.resume", &live, &creators.record).unwrap();
                }
            }
            made
        },
        rival: std::rc::Rc::new(move |place: &Path| Turns::create(rival.opening(place), Puzzle::JumbleOff).map(drop)),
        opens: &|place| {
            creators.reopens(place)?;
            for copy in ["previous", "start"].map(|name| place.join(name)).iter().filter(|copy| copy.exists()) {
                let disk = c600_session::command_store::SessionDisk::read_only(copy).map_err(|e| e.detail)?;
                assert!(disk.inspect().map_err(|e| e.detail)?.damaged.is_none(), "{}", copy.display());
            }
            Ok(())
        },
        still: &|what| {
            let status = status();
            assert_eq!(field(&status, "folder"), s(live.to_str().unwrap()), "{what}");
            assert_eq!(field(&status, "practice"), Value::Null, "{what}");
        },
        nested: true,
        steps,
        part,
    };
    walk.walk();
}

/// Rules 1 to 5 for the three creators of a solve.
#[test]
fn audit_p8_every_step_of_a_solve_made_directly() {
    walk_a_creation("a solve", "Barrier 4, Check 4, File 3, Folder 4, Open 1, Publish 1, Sync 5, Write 4");
}

#[test]
fn audit_p8_every_step_of_a_new_solve() {
    // One object more than before: the solve that it copies has two. And two files of notes: the new solve's own, and the
    // copy of the solve's before it.
    walk_a_creation("session.new", "Barrier 5, Check 4, File 11, Folder 5, Open 1, Publish 1, Sync 13, Write 12");
}

#[test]
fn audit_p8_every_step_of_a_practice_copy() {
    walk_a_creation("session.practice", "Barrier 3, Check 4, File 5, Folder 3, Open 1, Publish 1, Sync 8, Write 7");
}
