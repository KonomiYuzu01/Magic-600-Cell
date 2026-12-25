//! Independent audit tests for P8-01..P8-15 and adversarial attacks on c600-research.
//! Synthesizes a valid PS1.38 corpus manifest from files present in `research/` so tests
//! run offline without `work/`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

use c600_archive::bindings::Bindings;
use c600_archive::import::CORPUS_MANIFEST_FORMAT;
use c600_command::{code, CommandLayer, MemoryStore, Profile, Receipt, Secret, Shell, Status};
use c600_digest::sha256_hex;
use c600_research::panel::{self, invoke, Grant, Host, Loaded, D2};
use c600_research::Cancel;
use c600_session::disk::{Disk, FsDisk};
use c600_session::fresh::{watch, Step};
use c600_session::persist::codec::{canonical, parse as fp5_parse, Json};
use c600_session::JournalStore;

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

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn loaded() -> &'static Loaded {
    static LOADED: OnceLock<Loaded> = OnceLock::new();
    LOADED.get_or_init(|| Loaded::load(&repo().join("assets")).expect("assets"))
}

fn scratch(tag: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("p8-audit-{tag}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch");
    dir
}

fn t(s: &str) -> Json {
    Json::text(s)
}

fn obj(fields: &[(&str, Json)]) -> Json {
    Json::Object(fields.iter().map(|(k, v)| ((*k).to_owned(), v.clone())).collect())
}

fn texts(items: &[&str]) -> Json {
    Json::List(items.iter().map(|s| t(s)).collect())
}

fn at<'a>(value: &'a Json, path: &[&str]) -> &'a Json {
    path.iter().fold(value, |v, k| v.get(k).unwrap_or_else(|| panic!("missing `{k}` in {v:?}")))
}

fn text_at<'a>(value: &'a Json, path: &[&str]) -> &'a str {
    at(value, path).as_text().unwrap_or_else(|| panic!("not text at {path:?}"))
}

fn items(value: &Json) -> &[Json] {
    match value {
        Json::List(v) => v,
        _ => panic!("not list: {value:?}"),
    }
}

fn synthetic_manifest(paths: &[&str]) -> Vec<u8> {
    let mut records = Vec::new();
    let mut entries: Vec<(String, String)> = Vec::new();
    for &p in paths {
        let bytes = std::fs::read(repo().join(p)).unwrap_or_else(|e| panic!("read {p}: {e}"));
        let stored_sha = sha256_hex(&bytes);
        let val = c600_checkers::claims::document(&bytes).unwrap_or_else(|e| panic!("parse {p}: {e:?}"));
        let canon = val.canonical().into_bytes();
        let canon_sha = sha256_hex(&canon);
        let blob = format!("blob-{}", &stored_sha[..16]);
        entries.push((p.to_owned(), blob.clone()));
        records.push(Json::Object(BTreeMap::from([
            ("path".into(), Json::text(p)),
            ("git_blob".into(), Json::text(&blob)),
            ("stored_sha256".into(), Json::text(&stored_sha)),
            ("stored_bytes".into(), Json::Int(bytes.len() as i64)),
            ("decoded_sha256".into(), Json::text(&stored_sha)),
            ("decoded_bytes".into(), Json::Int(bytes.len() as i64)),
            ("canonical_sha256".into(), Json::text(&canon_sha)),
            ("canonical_bytes".into(), Json::Int(canon.len() as i64)),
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
    let rec_val = c600_checkers::claims::document(&canonical(&Json::List(records.clone()))).unwrap();
    let rec_sha = sha256_hex(rec_val.canonical().as_bytes());
    let full_sha = sha256_hex(full.as_bytes());
    let manifest = Json::Object(BTreeMap::from([
        ("format".into(), Json::text(CORPUS_MANIFEST_FORMAT)),
        ("records".into(), Json::List(records)),
        ("auxiliary_corpus".into(), Json::List(Vec::new())),
        ("record_manifest_sha256".into(), Json::text(&rec_sha)),
        ("full_corpus_manifest_sha256".into(), Json::text(&full_sha)),
        ("full_corpus_entries".into(), Json::Int(entries.len() as i64)),
    ]));
    canonical(&manifest)
}

fn supported() -> (Vec<u8>, String) {
    use c600_evidence::obligation::json;
    let bytes = std::fs::read(repo().join("docs/architecture/1.0/language/format-packet/vectors.json")).unwrap();
    let vectors = json::parse(&bytes).unwrap();
    let vector = vectors
        .get("obligations")
        .and_then(json::Json::as_array)
        .unwrap()
        .iter()
        .find(|v| v.get("id").and_then(json::Json::as_text) == Some("supported-statement"))
        .unwrap();
    let given = vector.get("given").unwrap();
    let body = json::canonical(given.get("body").unwrap()).unwrap();
    let id = given
        .get("statement")
        .unwrap()
        .get("id")
        .unwrap()
        .get("content")
        .unwrap()
        .get("sha256")
        .unwrap()
        .as_text()
        .unwrap()
        .to_owned();
    (body, id)
}

fn make_grant(folder: &Path, include_r01_conventions: bool) -> Grant {
    let menu = {
        let fixture = std::fs::read(repo().join("research/jumbling/fixtures/wj-I_a.json")).unwrap();
        let doc = c600_checkers::claims::document(&fixture).unwrap();
        doc.get("menu").unwrap().canonical().into_bytes()
    };
    let manifest_bytes = synthetic_manifest(&[R01, R01_CHECK, STOP, JAMS]);
    std::fs::write(folder.join("MANIFEST.json"), manifest_bytes).unwrap();
    std::fs::write(folder.join("menu.json"), menu).unwrap();
    std::fs::write(folder.join("supported.json"), supported().0).unwrap();

    let mut grant = Grant::new()
        .read(MANIFEST, &folder.join("MANIFEST.json"))
        .unwrap()
        .read(MENU, &folder.join("menu.json"))
        .unwrap()
        .read(SUPPORTED, &folder.join("supported.json"))
        .unwrap();
    for name in [R01, R01_CHECK, STOP, JAMS, TABLE] {
        grant = grant.read(name, &repo().join(name)).unwrap();
    }
    if include_r01_conventions {
        let bindings = Bindings::edition_1();
        let row = bindings.find(R01_GROUP).unwrap();
        for (file, _) in bindings.stored(row) {
            let p = &bindings.file(file).path;
            grant = grant.read(p, &repo().join(p)).unwrap();
        }
    }
    grant.write(BUNDLE_OUT, &folder.join("bundle.zip")).write(LEAN_OUT, &folder.join("obligation.lean"))
}

fn four_members() -> Json {
    obj(&[("manifest", t(MANIFEST)), ("members", texts(&[R01, R01_CHECK, STOP, JAMS]))])
}

fn r01_check(with_group: bool) -> Json {
    let mut fields = vec![
        ("checker", t("s15.macro")),
        ("certificate", t(R01)),
        ("inputs", obj(&[("table", t(TABLE)), ("menu", t(MENU)), ("jams", t(JAMS))])),
        ("level", t("poses")),
        ("digest", t(R01_TABLE_DIGEST)),
        ("puzzle", t("jumbling")),
    ];
    if with_group {
        fields.push(("group", t(R01_GROUP)));
    }
    obj(&fields)
}

struct DiskPanel {
    layer: CommandLayer<JournalStore>,
    shell: Shell,
    host: Host<'static>,
}

/// What a new research session has beside its journal.
fn begin(session: &Path) {
    std::fs::create_dir(session.join("research")).unwrap();
    for (name, bytes) in panel::files::first_indexes() {
        assert_eq!(bytes, NO_IMPORT);
        std::fs::write(session.join("research").join(name), bytes).unwrap();
    }
}

impl DiskPanel {
    fn open(folder: &Path, reopen: bool, grant: Grant) -> Self {
        let disk = Box::new(FsDisk::new(&folder.join("session")).unwrap());
        DiskPanel::on(folder, reopen, grant, disk)
    }

    fn on(folder: &Path, reopen: bool, grant: Grant, disk: Box<dyn Disk>) -> Self {
        let kernel = loaded().kernel().clone();
        let secret = Secret::fixed([7; 32]);
        let session_dir = folder.join("session");
        if !reopen {
            begin(&session_dir);
        }
        let mut layer = if reopen {
            let store = JournalStore::open(disk).unwrap();
            CommandLayer::open(kernel, panel::table(), secret.clone(), store).unwrap()
        } else {
            let store = JournalStore::create(disk).unwrap();
            let solved = kernel.solved();
            let none = kernel.protected_set(&[]).unwrap();
            CommandLayer::new_with_profile(
                kernel,
                panel::table(),
                secret.clone(),
                store,
                "audit-sess",
                solved,
                none,
                Profile::Research,
            )
        };
        c600_tools::workspace::install(&mut layer);
        let mut host = Host::new(loaded(), grant);
        host.serve(&mut layer).unwrap();
        host.restore(&layer, &session_dir.join("research"));
        DiskPanel { layer, shell: Shell::new(secret, "panel"), host }
    }

    fn answer(&mut self, row: &str, args: Json) -> (Receipt, Json) {
        let receipt = invoke(&mut self.shell, &mut self.layer, row, &args).unwrap();
        assert!(self.host.run_pending(&mut self.layer).is_empty());
        let read = self.host.read(&self.layer, &receipt);
        let ans = read.answer.clone().unwrap_or_else(|| panic!("{row} failed: {read:?}"));
        (receipt, at(&ans, &["answer"]).clone())
    }

    fn failed(&mut self, row: &str, args: Json) -> &'static str {
        let receipt = invoke(&mut self.shell, &mut self.layer, row, &args).unwrap();
        assert!(self.host.run_pending(&mut self.layer).is_empty());
        match self.host.read(&self.layer, &receipt).state {
            D2::Error { code } => code,
            other => panic!("expected error for {row}, got {other:?}"),
        }
    }
}

/// P8-02 attack: path variants, junction, trailing dot/space, ADS, \\?\, folder-becomes-session-after-grant,
/// and Windows hard link on standalone Grant::read.
#[test]
fn audit_p8_02_grant_path_attacks() {
    let dir = scratch("p8-02");
    let session = dir.join("long_solving_session_dir");
    std::fs::create_dir_all(session.join("objects")).unwrap();
    std::fs::write(session.join("journal"), b"SECRET_SOLVER_JOURNAL").unwrap();
    std::fs::write(session.join("lock"), b"").unwrap();

    // 1. Direct, uppercase, trailing dot, trailing space, ADS, verbatim \\?\
    let verbatim =
        format!(r"\\?\{}\journal", session.canonicalize().unwrap().to_str().unwrap().trim_start_matches(r"\\?\"));
    for bad in [
        session.join("journal"),
        session.join("JOURNAL"),
        session.join("journal."),
        session.join("journal "),
        session.join("journal:ads"),
        session.join("objects").join("..").join("journal"),
        PathBuf::from(&verbatim),
    ] {
        assert!(Grant::new().read("j", &bad).is_err(), "read must reject {bad:?}");
        assert!(Grant::new().write("w", &bad).writable("w").is_err(), "write must reject {bad:?}");
    }

    // 2. Directory junction pointing to solving session
    let junction = dir.join("junc_to_solve");
    let mk = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J", junction.to_str().unwrap(), session.to_str().unwrap()])
        .output();
    match mk {
        Ok(out) if out.status.success() => {
            eprintln!("AUDIT: junction created and tested");
            assert!(Grant::new().read("j", &junction.join("journal")).is_err(), "junction read must fail");
            assert!(
                Grant::new().write("w", &junction.join("journal")).writable("w").is_err(),
                "junction write must fail"
            );
            assert!(
                Grant::new().write("w", &junction.join("new.zip")).writable("w").is_err(),
                "junction new file must fail"
            );
        }
        other => eprintln!("AUDIT: junction unavailable in sandbox: {other:?}"),
    }

    // 3. Folder that becomes a session AFTER the grant
    let later = dir.join("becomes_session");
    std::fs::create_dir_all(&later).unwrap();
    let bound = Grant::new().write("d", &later.join("journal"));
    assert!(bound.writable("d").is_ok(), "empty folder initially writable");
    std::fs::create_dir_all(later.join("objects")).unwrap();
    std::fs::write(later.join("journal"), b"NEW_SOLVER_JOURNAL").unwrap();
    std::fs::write(later.join("lock"), b"").unwrap();
    assert!(bound.writable("d").is_err(), "folder that became session must now be refused");

    // 4. Hard link on Windows in standalone Grant::read (no native::check)
    let alias = dir.join("hardlink_alias");
    match std::fs::hard_link(session.join("journal"), &alias) {
        Ok(()) => {
            eprintln!("AUDIT: hard_link created and tested");
            let res = Grant::new().read("stolen", &alias);
            if cfg!(windows) {
                // STILL OPEN: stable Rust tells no link count on Windows, and the portable call does not refuse for
                // it, because tests/obligation_export.rs grants its files through it. No product code calls it: the
                // bridge grants through `read_checked` and `write_checked` with its own check of the open handle.
                assert!(res.is_ok(), "the portable call refuses now: demand it here");
                assert_eq!(res.unwrap().bytes("stolen").unwrap(), b"SECRET_SOLVER_JOURNAL");
            } else {
                assert!(res.is_err());
            }
        }
        Err(e) => eprintln!("AUDIT: hard_link unavailable in sandbox: {e:?}"),
    }

    // 5. UNC form (\\localhost\C$\... if accessible)
    if let Ok(canon) = session.canonicalize() {
        let s = canon.to_str().unwrap().trim_start_matches(r"\\?\");
        if s.len() > 2 && &s[1..3] == r":\" {
            let unc = PathBuf::from(format!(r"\\localhost\{}$\{}\journal", &s[0..1], &s[3..]));
            let unc_ok = unc.try_exists().unwrap_or(false);
            eprintln!("AUDIT: UNC reachable={unc_ok} path={unc:?}");
            if unc_ok {
                assert!(Grant::new().read("u", &unc).is_err(), "UNC read must fail");
                assert!(Grant::new().write("u", &unc).writable("u").is_err(), "UNC write must fail");
            }
        }
    }
}

/// P8-04, P8-06, P8-08, P8-11, P8-14 verification with synthetic manifest.
#[test]
fn audit_p8_04_06_08_11_14_core_repairs() {
    let dir = scratch("core");
    let mut p = DiskPanel::open(&dir, false, make_grant(&dir, true));
    p.answer(panel::rows::IMPORT, four_members());

    // P8-04: cancel export after compute before finish leaves destination & digest untouched
    let bundle_path = dir.join("bundle.zip");
    std::fs::write(&bundle_path, b"orig").unwrap();
    let before = p.host.research();
    let r = invoke(
        &mut p.shell,
        &mut p.layer,
        panel::rows::BUNDLE,
        &obj(&[("destination", t(BUNDLE_OUT)), ("records", texts(&[R01]))]),
    )
    .unwrap();
    let Ok(done) = p.host.compute(p.layer.take_program_job().unwrap()) else { panic!() };
    assert_eq!(std::fs::read(&bundle_path).unwrap(), b"orig");
    let stop_args = c600_checkers::claims::document(format!(r#"{{"job":{}}}"#, r.job.unwrap()).as_bytes()).unwrap();
    p.shell.invoke(&mut p.layer, c600_command::JOB_STOP_ROW, stop_args).unwrap();
    assert!(p.host.finish(&mut p.layer, done).is_none());
    assert_eq!(std::fs::read(&bundle_path).unwrap(), b"orig");
    assert_eq!(p.host.research(), before);

    // P8-06: rebind write grant between compute and finish rejects publication
    let obl_args = obj(&[("statement", t(&supported().1)), ("destination", t(LEAN_OUT))]);
    let r = invoke(&mut p.shell, &mut p.layer, panel::rows::OBLIGATION, &obl_args).unwrap();
    let Ok(done) = p.host.compute(p.layer.take_program_job().unwrap()) else { panic!() };
    let other = dir.join("redirected.lean");
    p.host.grant_mut().add(Grant::new().write(LEAN_OUT, &other));
    p.host.finish(&mut p.layer, done).unwrap();
    assert_eq!(p.host.read(&p.layer, &r).state, D2::Error { code: code::NOT_GRANTED });
    assert!(!other.exists());

    // P8-14: check answer pinned across ANSWERS (64) inventory completions
    let (check_r, check_ans) = p.answer(panel::rows::CHECK, r01_check(true));
    let sha = text_at(&check_ans, &["run"]).to_owned();
    for _ in 0..panel::ANSWERS {
        p.answer(panel::rows::INVENTORY, obj(&[]));
    }
    assert_eq!(p.host.read(&p.layer, &check_r).state, D2::Current);

    // P8-08: embedded author=own with built_in outer provenance rejected on reopen
    let value = p.layer.record(&format!("research.run/{sha}")).unwrap().clone();
    let mut payload = fp5_parse(value.payload.canonical().as_bytes()).unwrap();
    let forged_key = if let Json::Object(fields) = &mut payload {
        let bytes = fields["record"].as_text().unwrap().replace("\"author\":\"built_in\"", "\"author\":\"own\"");
        let k = sha256_hex(bytes.as_bytes());
        fields.insert("record".into(), t(&bytes));
        fields.remove("occurrences");
        k
    } else {
        panic!()
    };
    let set_args = obj(&[
        ("record", t(&format!("research.run/{forged_key}"))),
        ("payload", payload),
        ("provenance", t(&value.provenance)),
    ]);
    let wr = invoke(&mut p.shell, &mut p.layer, "workspace.set", &set_args).unwrap();
    assert!(matches!(wr.status, Status::Completed(_) | Status::Committed(_)));
    drop(p);

    let mut p = DiskPanel::open(&dir, true, Grant::new());
    let entry = items(at(p.host.restored(), &["runs"])).iter().find(|r| text_at(r, &["run"]) == forged_key).unwrap();
    assert_eq!(text_at(entry, &["state"]), "not_available");
    assert_eq!(text_at(entry, &["code"]), code::PROVENANCE_INCOMPATIBLE);

    // P8-11: pre-cancelled import leaves nothing new
    p.host.grant_mut().add(make_grant(&dir, false));
    let before = p.host.research();
    p.host.stopper().cancel();
    assert_eq!(p.failed(panel::rows::IMPORT, four_members()), code::BY_USER);
    assert_eq!(p.host.research(), before);
}

/// P8-03 attack: two separate in-memory layers with identical (session, epoch, command, row, args)
/// can still accept each other's Computed because Host::origin binds (session, epoch) not layer identity.
#[test]
fn audit_p8_03_identical_session_epoch_cross_layer_finish() {
    let dir = scratch("p8-03");
    let make_layer = || {
        let k = loaded().kernel().clone();
        let solved = k.solved();
        let none = k.protected_set(&[]).unwrap();
        CommandLayer::new_with_profile(
            k,
            panel::table(),
            Secret::fixed([7; 32]),
            MemoryStore::default(),
            "same-id",
            solved,
            none,
            Profile::Research,
        )
    };
    let mut layer_a = make_layer();
    let mut layer_b = make_layer();
    let mut shell_a = Shell::new(Secret::fixed([7; 32]), "panel");
    let mut shell_b = Shell::new(Secret::fixed([7; 32]), "panel");
    let mut host_a = Host::new(loaded(), make_grant(&dir, false));
    let host_b = Host::new(loaded(), Grant::new());
    host_a.serve(&mut layer_a).unwrap();
    host_b.serve(&mut layer_b).unwrap();

    let ra = invoke(&mut shell_a, &mut layer_a, panel::rows::INVENTORY, &obj(&[])).unwrap();
    let rb = invoke(&mut shell_b, &mut layer_b, panel::rows::INVENTORY, &obj(&[])).unwrap();
    assert_eq!(ra.command, rb.command);
    assert_eq!(ra.request, rb.request);
    let job_a = layer_a.take_program_job().unwrap();
    let _job_b = layer_b.take_program_job().unwrap();
    let Ok(done_a) = host_a.compute(job_a) else { panic!() };
    // Cross-layer finish succeeds when session/epoch/command/request match!
    let finished = host_a.finish(&mut layer_b, done_a);
    assert!(finished.is_some(), "same (session, epoch, command, request) accepted across separate layers");
}

/// Every file below `dir`, by its path from there.
fn files_below(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut open = vec![dir.to_owned()];
    while let Some(at) = open.pop() {
        for entry in std::fs::read_dir(at).into_iter().flatten() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                open.push(path);
            } else {
                found.push(path.strip_prefix(dir).unwrap().to_str().unwrap().replace('\\', "/"));
            }
        }
    }
    found.sort();
    found
}

/// On this thread `barrier` sees every folder just before the names in it are made durable, and can fail it.
fn watch_barriers(mut barrier: impl FnMut(&Path) -> std::io::Result<()> + 'static) {
    watch(Some(Box::new(move |step, at| if step == Step::Barrier { barrier(at) } else { Ok(()) })));
}

/// NEW-1: an import or a check that loses its publication to a cancel leaves no file behind, neither one under its own
/// name nor a temporary one. Every file is written before the arbitration, and named only after it.
#[test]
fn audit_cancel_before_publish_leaves_no_file() {
    let dir = scratch("cancel-saved");
    let saved = dir.join("session/research");
    let mut p = DiskPanel::open(&dir, false, make_grant(&dir, false));
    let indexes = files_below(&saved);
    for (row, args) in [(panel::rows::IMPORT, four_members()), (panel::rows::CHECK, r01_check(false))] {
        invoke(&mut p.shell, &mut p.layer, row, &args).unwrap();
        let job = p.layer.take_program_job().unwrap();
        let id = job.job;
        let Ok(computed) = p.host.compute(job) else { panic!() };
        let mut written = 0;
        let res = p.host.finish_if(&mut p.layer, computed, |ready| {
            assert!(ready);
            written = files_below(&saved).len();
            false
        });
        assert!(res.is_none(), "publish lost to cancel");
        assert!(written > indexes.len(), "{row}: the slow work comes before the arbitration");
        assert_eq!(files_below(&saved), indexes, "{row}");
        let stop = c600_checkers::claims::document(format!(r#"{{"job":{id}}}"#).as_bytes()).unwrap();
        p.shell.invoke(&mut p.layer, c600_command::JOB_STOP_ROW, stop).unwrap();
    }
    // The same two publish afterwards, and then no temporary file is left either.
    p.answer(panel::rows::IMPORT, four_members());
    p.answer(panel::rows::CHECK, r01_check(false));
    let kept = files_below(&saved);
    assert!(kept.len() > 2 && !kept.iter().any(|name| name.contains("partial")), "{kept:?}");
}

/// P8-07 attack: a group forged on a standalone run whose captured input is missing reaches no claim.
#[test]
fn audit_p8_07_forged_group_with_missing_input_reaches_no_claim() {
    let dir = scratch("p8-07-missing");
    let mut p = DiskPanel::open(&dir, false, make_grant(&dir, false)); // NO R01 conventions!
    let (_, run) = p.answer(panel::rows::CHECK, r01_check(false));
    let sha = text_at(&run, &["run"]).to_owned();
    let value = p.layer.record(&format!("research.run/{sha}")).unwrap().clone();
    let mut payload = c600_session::persist::codec::parse(value.payload.canonical().as_bytes()).unwrap();
    if let Json::Object(fields) = &mut payload {
        fields.insert("group".into(), t(R01_GROUP));
        fields.remove("occurrences");
    }
    let args = obj(&[
        ("record", t(&format!("research.run/{sha}"))),
        ("payload", payload),
        ("provenance", t(&value.provenance)),
    ]);
    let r = invoke(&mut p.shell, &mut p.layer, "workspace.set", &args).unwrap();
    assert!(matches!(r.status, Status::Completed(_) | Status::Committed(_)));
    drop(p);

    // Delete R01 certificate from saved files so `whole == false`!
    let r01_sha = sha256_hex(&std::fs::read(repo().join(R01)).unwrap());
    std::fs::remove_file(dir.join("session/research/files").join(r01_sha)).unwrap();

    let mut p = DiskPanel::open(&dir, true, Grant::new());
    let (_, claims) = p.answer(panel::rows::CLAIMS, obj(&[("group", t(R01_GROUP))]));
    let row = &items(at(&claims, &["rows"]))[0];
    assert_eq!(at(row, &["latest_check"]), &Json::Null);
    // The run itself stays, without the group, and says what it lacks.
    let (_, runs) = p.answer(panel::rows::RUNS, obj(&[]));
    let rows = items(at(&runs, &["rows"]));
    assert_eq!((rows.len(), at(&rows[0], &["group"])), (1, &Json::Null));
    assert_eq!(text_at(&rows[0], &["reading", "code"]), "LG4:input.repro_input_missing");
    assert_eq!(text_at(&items(at(p.host.restored(), &["runs"]))[0], &["lost_claim"]), R01_GROUP);
    let (_, repro) = p.answer(panel::rows::REPRODUCE, obj(&[("run", t(&sha))]));
    assert_eq!(text_at(&repro, &["answer", "kind"]), "not_run");
}

/// P8-09 + restored session: two runs of one check (grouped then standalone), reopen, reproduce, third run,
/// and the loss of a convention file, which costs the grouped occurrence its claim and nothing else.
#[test]
fn audit_p8_09_two_runs_of_one_check_and_partial_loss() {
    let dir = scratch("p8-09");
    let mut p = DiskPanel::open(&dir, false, make_grant(&dir, true));
    let (_, a) = p.answer(panel::rows::CHECK, r01_check(true));
    let (_, b) = p.answer(panel::rows::CHECK, r01_check(false));
    let sha = text_at(&a, &["run"]).to_owned();
    assert_eq!(sha, text_at(&b, &["run"]));
    drop(p);

    // Reopen and verify both occurrences restored in order, reproduce revives both, third run keeps all 3.
    let mut p = DiskPanel::open(&dir, true, make_grant(&dir, false));
    let (_, runs) = p.answer(panel::rows::RUNS, obj(&[]));
    let rows = items(at(&runs, &["rows"]));
    assert_eq!(rows.len(), 2);
    assert_eq!(at(&rows[0], &["group"]), &t(R01_GROUP));
    assert_eq!(at(&rows[1], &["group"]), &Json::Null);
    p.answer(panel::rows::REPRODUCE, obj(&[("run", t(&sha))]));
    let (_, runs) = p.answer(panel::rows::RUNS, obj(&[]));
    let rows = items(at(&runs, &["rows"]));
    assert_eq!(text_at(&rows[0], &["reading", "kind"]), "complete");
    assert_eq!(text_at(&rows[1], &["reading", "kind"]), "complete");
    // Third run after reopen
    p.answer(panel::rows::CHECK, r01_check(false));
    drop(p);

    let mut p = DiskPanel::open(&dir, true, Grant::new());
    let (_, runs) = p.answer(panel::rows::RUNS, obj(&[]));
    assert_eq!(items(at(&runs, &["rows"])).len(), 3);
    drop(p);

    // Without ONE convention file (not a check input) every occurrence stays, and only the group's claim is gone.
    let bindings = Bindings::edition_1();
    let row = bindings.find(R01_GROUP).unwrap();
    let conv = bindings
        .stored(row)
        .into_iter()
        .map(|(i, _)| bindings.file(i))
        .find(|pin| ![R01, TABLE, JAMS, R01_CHECK, MENU].contains(&pin.path.as_str()))
        .unwrap();
    let kept = dir.join("session/research/files").join(&conv.sha256);
    let bytes = std::fs::read(&kept).unwrap();
    std::fs::remove_file(&kept).unwrap();
    let mut p = DiskPanel::open(&dir, true, make_grant(&dir, false));
    let (_, runs) = p.answer(panel::rows::RUNS, obj(&[]));
    let rows = items(at(&runs, &["rows"]));
    assert_eq!(rows.len(), 3, "the valid neighbours stay");
    assert!(rows.iter().all(|row| at(row, &["group"]) == &Json::Null), "no claim without its preflight");
    let restored = items(at(p.host.restored(), &["runs"]));
    let lost: Vec<Option<&str>> = restored.iter().map(|run| run.get("lost_claim").and_then(Json::as_text)).collect();
    assert_eq!(lost, [Some(R01_GROUP), None, None], "the session says which claim it lost");
    let (_, claims) = p.answer(panel::rows::CLAIMS, obj(&[("group", t(R01_GROUP))]));
    assert_eq!(at(&items(at(&claims, &["rows"]))[0], &["latest_check"]), &Json::Null);
    // Another run of the check in this state does not write the loss into the record: with the file back, so is the
    // claim.
    p.answer(panel::rows::CHECK, r01_check(false));
    drop(p);
    std::fs::write(&kept, bytes).unwrap();
    let mut p = DiskPanel::open(&dir, true, Grant::new());
    let (_, runs) = p.answer(panel::rows::RUNS, obj(&[]));
    let groups: Vec<&Json> = items(at(&runs, &["rows"])).iter().map(|row| at(row, &["group"])).collect();
    assert_eq!(groups, [&t(R01_GROUP), &Json::Null, &Json::Null, &Json::Null]);
}

/// P8-11 / Host::restore cancelled mid-way leaves half-restored imports with saved = None.
#[test]
fn audit_restore_cancel_leaves_partial_imports() {
    let dir = scratch("restore-cancel");
    let mut p = DiskPanel::open(&dir, false, make_grant(&dir, false));
    p.answer(panel::rows::IMPORT, four_members());
    drop(p);

    // Reopen with pre-cancelled stopper: restore returns early with restored == Null.
    let kernel = loaded().kernel().clone();
    let secret = Secret::fixed([7; 32]);
    let session_dir = dir.join("session");
    let store = JournalStore::open(Box::new(FsDisk::new(&session_dir).unwrap())).unwrap();
    let mut layer = CommandLayer::open(kernel, panel::table(), secret.clone(), store).unwrap();
    c600_tools::workspace::install(&mut layer);
    let mut host = Host::new(loaded(), Grant::new());
    host.serve(&mut layer).unwrap();
    let cancel = Cancel::new();
    cancel.cancel();
    host.set_stopper(cancel);
    host.restore(&layer, &session_dir.join("research"));
    assert_eq!(host.restored(), &Json::Null);
}

/// P8-13 attack: missing imports.json alone is caught, corrupted imports.json is caught,
/// missing published.json alone is caught, and so is the loss of BOTH while research/files/ still has saved files.
#[test]
fn audit_p8_13_damaged_and_both_missing_indexes() {
    let dir = scratch("p8-13");
    let mut p = DiskPanel::open(&dir, false, make_grant(&dir, false));
    p.answer(panel::rows::IMPORT, four_members());
    drop(p);

    // Missing published.json alone -> caught, refuses overwrite
    let pub_path = dir.join("session/research/published.json");
    let pub_bak = std::fs::read(&pub_path).unwrap();
    std::fs::remove_file(&pub_path).unwrap();
    let mut p = DiskPanel::open(&dir, true, make_grant(&dir, false));
    assert_eq!(text_at(&items(at(p.host.restored(), &["imports"]))[0], &["state"]), "not_available");
    assert_eq!(p.failed(panel::rows::IMPORT, four_members()), code::PERSISTENCE_FORMAT);
    drop(p);

    // Restore published.json, then delete BOTH imports.json and published.json while files/ remains!
    std::fs::write(&pub_path, pub_bak).unwrap();
    std::fs::remove_file(dir.join("session/research/imports.json")).unwrap();
    std::fs::remove_file(&pub_path).unwrap();
    assert!(std::fs::read_dir(dir.join("session/research/files")).unwrap().count() > 0);
    let before = files_below(&dir.join("session/research"));
    let mut p = DiskPanel::open(&dir, true, make_grant(&dir, false));
    let damaged = &items(at(p.host.restored(), &["imports"]))[0];
    assert_eq!(text_at(damaged, &["state"]), "not_available");
    assert_eq!(text_at(damaged, &["code"]), code::PERSISTENCE_FORMAT);
    assert_eq!(p.failed(panel::rows::IMPORT, four_members()), code::PERSISTENCE_FORMAT);
    assert_eq!(files_below(&dir.join("session/research")), before, "a refused import writes nothing");
}

/// P8-13's note, the other way round: a session that only ran a check has lost nothing, so its next opening finds no
/// damage; with its indexes gone it does.
#[test]
fn audit_p8_13_a_check_alone_is_no_damage() {
    let dir = scratch("p8-13-check");
    let mut p = DiskPanel::open(&dir, false, make_grant(&dir, false));
    p.answer(panel::rows::CHECK, r01_check(false));
    drop(p);
    let mut p = DiskPanel::open(&dir, true, make_grant(&dir, false));
    assert!(items(at(p.host.restored(), &["imports"])).is_empty());
    assert_eq!(items(at(p.host.restored(), &["runs"])).len(), 1);
    p.answer(panel::rows::IMPORT, four_members());
    drop(p);
    for name in ["imports.json", "published.json"] {
        std::fs::remove_file(dir.join("session/research").join(name)).unwrap();
    }
    let p = DiskPanel::open(&dir, true, Grant::new());
    assert_eq!(text_at(&items(at(p.host.restored(), &["imports"]))[0], &["code"]), code::PERSISTENCE_FORMAT);
}

/// NEW-1 for the index: an import whose second index copy cannot be replaced fails and leaves both copies and the
/// files as they were, so the record is not damaged and the import works once the copy is free.
#[cfg(windows)]
#[test]
fn audit_an_import_that_is_not_listed_whole_changes_nothing() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = scratch("half-listed");
    let mut p = DiskPanel::open(&dir, false, make_grant(&dir, false));
    p.answer(panel::rows::CHECK, r01_check(false));
    let saved = dir.join("session/research");
    let before = contents(&saved);
    // Another program reads the second copy and lets nobody replace it.
    let reader = std::fs::OpenOptions::new().read(true).share_mode(1).open(saved.join("published.json")).unwrap();
    p.failed(panel::rows::IMPORT, four_members());
    drop(reader);
    assert!(contents(&saved) == before);
    p.answer(panel::rows::IMPORT, four_members());
    drop(p);
    let p = DiskPanel::open(&dir, true, Grant::new());
    assert_eq!(text_at(&items(at(p.host.restored(), &["imports"]))[0], &["state"]), "restored");
}

/// A disk whose journal takes no append while `stuck` is set.
struct Stuck {
    disk: FsDisk,
    stuck: std::sync::Arc<std::sync::atomic::AtomicBool>,
}
impl Disk for Stuck {
    fn read(&mut self, name: &str) -> std::io::Result<Option<Vec<u8>>> {
        self.disk.read(name)
    }
    fn append(&mut self, name: &str, bytes: &[u8]) -> std::io::Result<()> {
        if self.stuck.load(Ordering::SeqCst) {
            return Err(std::io::Error::other("stuck"));
        }
        self.disk.append(name, bytes)
    }
    fn create(&mut self, name: &str, bytes: &[u8]) -> std::io::Result<()> {
        self.disk.create(name, bytes)
    }
    fn truncate(&mut self, name: &str, len: u64) -> std::io::Result<()> {
        self.disk.truncate(name, len)
    }
    fn sync(&mut self, name: &str) -> std::io::Result<()> {
        self.disk.sync(name)
    }
    fn lock(&mut self) -> std::io::Result<()> {
        self.disk.lock()
    }
}

/// NEW-1 for a failure: a check whose record the journal does not take leaves none of its files.
#[test]
fn audit_a_check_that_is_not_recorded_leaves_no_file() {
    let dir = scratch("unrecorded");
    let stuck = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let disk = Stuck { disk: FsDisk::new(&dir.join("session")).unwrap(), stuck: stuck.clone() };
    let mut p = DiskPanel::on(&dir, false, make_grant(&dir, false), Box::new(disk));
    stuck.store(true, Ordering::SeqCst);
    let before = p.host.research();
    p.failed(panel::rows::CHECK, r01_check(false));
    assert_eq!(p.host.research(), before);
    assert_eq!(files_below(&dir.join("session/research")), ["imports.json", "published.json"]);
}

/// Every file and folder below `dir`, a file with its bytes.
fn contents(dir: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut found = BTreeMap::new();
    let mut open = vec![dir.to_owned()];
    while let Some(at) = open.pop() {
        for entry in std::fs::read_dir(at).into_iter().flatten() {
            let path = entry.unwrap().path();
            // Nobody but its holder may read the lock.
            found.insert(
                path.clone(),
                (path.is_file() && !path.ends_with("lock")).then(|| std::fs::read(&path).unwrap()),
            );
            if path.is_dir() {
                open.push(path);
            }
        }
    }
    found
}

fn archived(p: &mut DiskPanel) -> Vec<Json> {
    items(at(&p.answer(panel::rows::RUNS, obj(&[])).1, &["archived"])).to_vec()
}

/// P8-19: the loss of a captured input that the claim's binding does not list costs the grouped run its claim too.
#[test]
fn audit_p8_19_a_lost_captured_input_costs_the_claim() {
    let dir = scratch("p8-19");
    let mut p = DiskPanel::open(&dir, false, make_grant(&dir, true));
    p.answer(panel::rows::CHECK, r01_check(true));
    p.answer(panel::rows::CHECK, r01_check(false));
    drop(p);
    let menu = std::fs::read(dir.join("menu.json")).unwrap();
    let kept = dir.join("session/research/files").join(sha256_hex(&menu));
    std::fs::remove_file(&kept).unwrap();

    let mut p = DiskPanel::open(&dir, true, Grant::new());
    let (_, runs) = p.answer(panel::rows::RUNS, obj(&[]));
    let rows = items(at(&runs, &["rows"]));
    assert_eq!(rows.len(), 2, "both occurrences stay");
    let restored = items(at(p.host.restored(), &["runs"]));
    let lost: Vec<Option<&str>> = restored.iter().map(|run| run.get("lost_claim").and_then(Json::as_text)).collect();
    assert_eq!(lost, [Some(R01_GROUP), None]);
    assert!(rows.iter().all(|row| at(row, &["group"]) == &Json::Null));
    let (_, claims) = p.answer(panel::rows::CLAIMS, obj(&[("group", t(R01_GROUP))]));
    assert_eq!(at(&items(at(&claims, &["rows"]))[0], &["latest_check"]), &Json::Null);
    drop(p);

    std::fs::write(&kept, menu).unwrap();
    let mut p = DiskPanel::open(&dir, true, Grant::new());
    let (_, runs) = p.answer(panel::rows::RUNS, obj(&[]));
    assert_eq!(at(&items(at(&runs, &["rows"]))[0], &["group"]), &t(R01_GROUP), "with the file the claim is back");
}

/// P8-20: a saved file that is damaged, or does not read just now, is not absent. The import is refused with its name,
/// and every byte stays.
#[test]
fn audit_p8_20_a_damaged_saved_file_is_never_replaced() {
    let dir = scratch("p8-20");
    let mut p = DiskPanel::open(&dir, false, make_grant(&dir, false));
    p.answer(panel::rows::CHECK, r01_check(false));
    let saved = dir.join("session/research");
    let whole = contents(&saved);
    let name_of = |path: &str| format!("files/{}", sha256_hex(&std::fs::read(repo().join(path)).unwrap()));
    let refused = |p: &mut DiskPanel, name: &str| {
        let receipt = invoke(&mut p.shell, &mut p.layer, panel::rows::IMPORT, &four_members()).unwrap();
        p.host.run_pending(&mut p.layer);
        let status = p.layer.outcome(&receipt.command, &receipt.request).unwrap().status;
        let Status::Failed(error) = status else { panic!("{name} was replaced: {status:?}") };
        assert_eq!(error.code, code::PERSISTENCE_FORMAT);
        assert!(error.detail.contains(name), "{}", error.detail);
    };

    let r01 = saved.join(name_of(R01));
    let bytes = std::fs::read(&r01).unwrap();
    std::fs::write(&r01, b"damaged").unwrap();
    let before = contents(&saved);
    refused(&mut p, &name_of(R01));
    assert!(contents(&saved) == before);
    std::fs::write(&r01, bytes).unwrap();

    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let alone = std::fs::OpenOptions::new().read(true).share_mode(0).open(saved.join(name_of(JAMS))).unwrap();
        refused(&mut p, &name_of(JAMS));
        drop(alone);
    }
    assert!(contents(&saved) == whole);
    p.answer(panel::rows::IMPORT, four_members());
}

/// P8-21: the journal names a saved file only once that name is durable, and an index lists it only then. When a
/// barrier fails, the job fails and the session's folder is as it was.
#[test]
fn audit_p8_21_names_are_durable_before_anything_refers_to_them() {
    use std::cell::RefCell;
    use std::rc::Rc;
    let dir = scratch("p8-21");
    let mut p = DiskPanel::open(&dir, false, make_grant(&dir, false));
    let session = dir.join("session");
    let saved = session.join("research");
    let start = contents(&session);
    let journal = std::fs::read(session.join("journal")).unwrap();
    for (row, args) in [(panel::rows::CHECK, r01_check(false)), (panel::rows::IMPORT, four_members())] {
        let before = contents(&session);
        let mut fail_at = 0;
        loop {
            // What each barrier found: its folder's names, the index and the journal.
            let seen = Rc::new(RefCell::new(Vec::new()));
            let (log, on) = (seen.clone(), session.clone());
            watch_barriers(move |folder| {
                let index = std::fs::read(on.join("research/imports.json")).ok();
                let journal = std::fs::read(on.join("journal")).unwrap();
                log.borrow_mut().push((folder.to_owned(), contents(folder), index, journal));
                if log.borrow().len() == fail_at + 1 {
                    Err(std::io::Error::other("no barrier"))
                } else {
                    Ok(())
                }
            });
            let receipt = invoke(&mut p.shell, &mut p.layer, row, &args).unwrap();
            p.host.run_pending(&mut p.layer);
            watch(None);
            let status = p.layer.outcome(&receipt.command, &receipt.request).unwrap().status;
            if seen.borrow().len() > fail_at {
                assert!(matches!(status, Status::Failed(_)), "{row}, barrier {fail_at}: {status:?}");
                assert!(contents(&session) == before, "{row}, barrier {fail_at}");
                fail_at += 1;
                continue;
            }
            assert!(matches!(status, Status::Completed(_)), "{row}: {status:?}");
            let after = contents(&session);
            let index = after[&saved.join("imports.json")].clone();
            for (path, bytes) in after.iter().filter(|(path, _)| path.starts_with(&saved)) {
                if before.get(path) == Some(bytes) {
                    continue;
                }
                type Seen = (PathBuf, BTreeMap<PathBuf, Option<Vec<u8>>>, Option<Vec<u8>>, Vec<u8>);
                let safe = |(folder, found, listed, written): &Seen| {
                    path.parent() == Some(folder)
                        && found.get(path) == Some(bytes)
                        && Some(written) == before[&session.join("journal")].as_ref()
                        && (path.extension().is_some() || row != panel::rows::IMPORT || *listed != index)
                };
                assert!(seen.borrow().iter().any(safe), "{row}: {path:?} had no barrier in time");
            }
            break;
        }
        assert!(fail_at > 1, "{row}: {fail_at} barriers");
    }
    assert!(start.len() < contents(&session).len() && std::fs::read(session.join("journal")).unwrap() != journal);
}

/// P8-23: an import that repeats another counts once, before a reopen as after it; and when the repetition fails, the
/// first one stays.
#[test]
fn audit_p8_23_a_repeated_import_counts_once() {
    let dir = scratch("p8-23");
    let mut p = DiskPanel::open(&dir, false, make_grant(&dir, false));
    p.answer(panel::rows::IMPORT, four_members());
    let once = archived(&mut p);
    assert!(!once.is_empty());
    let research = p.host.research();
    p.answer(panel::rows::IMPORT, four_members());
    assert_eq!(archived(&mut p), once);

    watch_barriers(|_| Err(std::io::Error::other("no barrier")));
    p.failed(panel::rows::IMPORT, four_members());
    watch(None);
    assert_eq!((archived(&mut p), p.host.research()), (once.clone(), research));
    drop(p);
    let mut p = DiskPanel::open(&dir, true, Grant::new());
    assert_eq!(archived(&mut p), once);
}

/// Runs `row` and answers with its error.
fn error_of(p: &mut DiskPanel, row: &str, args: &Json) -> c600_command::Error {
    let receipt = invoke(&mut p.shell, &mut p.layer, row, args).unwrap();
    assert!(p.host.run_pending(&mut p.layer).is_empty());
    match p.layer.outcome(&receipt.command, &receipt.request).unwrap().status {
        Status::Failed(error) => error,
        other => panic!("{row}: {other:?}"),
    }
}

/// The place of the file `path` of the repository among the saved files.
fn evidence(saved: &Path, path: &str) -> PathBuf {
    saved.join("files").join(sha256_hex(&std::fs::read(repo().join(path)).unwrap()))
}

fn restored_import(p: &DiskPanel, n: usize) -> &str {
    text_at(&items(at(p.host.restored(), &["imports"]))[n], &["state"])
}

/// P8-26: when the indexes cannot be put back, their earlier bytes stay beside them, the refusal names the copies and
/// says that the outcome is uncertain, and what the new indexes name stays. A temporary name that the job gave up is
/// not its own any more.
#[cfg(windows)]
#[test]
fn audit_p8_26_a_failed_restoration_keeps_the_last_copy() {
    use std::cell::RefCell;
    use std::os::windows::fs::OpenOptionsExt;
    use std::rc::Rc;
    let dir = scratch("p8-26");
    let mut p = DiskPanel::open(&dir, false, make_grant(&dir, false));
    p.answer(panel::rows::CHECK, r01_check(false));
    let saved = dir.join("session/research");
    let earlier = std::fs::read(saved.join("imports.json")).unwrap();
    // At the last barrier another program holds both new indexes and lets nobody replace them, and has a file of its
    // own under the name of every temporary file that is gone.
    let held = Rc::new(RefCell::new((Vec::new(), Vec::new())));
    let (hold, on, old, mut temporary) = (held.clone(), saved.clone(), earlier.clone(), Vec::new());
    watch(Some(Box::new(move |step, at| {
        if step == Step::File {
            temporary.push(at.to_owned());
        }
        if step != Step::Barrier || std::fs::read(on.join("published.json")).unwrap() == old {
            return Ok(());
        }
        let (holders, reused) = &mut *hold.borrow_mut();
        for name in ["imports.json", "published.json"] {
            holders.push(std::fs::OpenOptions::new().read(true).share_mode(3).open(on.join(name)).unwrap());
        }
        for path in temporary.iter().filter(|path| !path.exists()) {
            std::fs::write(path, b"foreign").unwrap();
            reused.push(path.clone());
        }
        Err(std::io::Error::other("no barrier"))
    })));
    let error = error_of(&mut p, panel::rows::IMPORT, &four_members());
    watch(None);
    let (holders, reused) = held.take();
    assert_eq!(holders.len(), 2);
    drop(holders);
    let copies: Vec<_> = contents(&saved)
        .into_iter()
        .filter(|(path, bytes)| path.parent() == Some(&saved) && bytes.as_ref() == Some(&earlier))
        .map(|(path, _)| path)
        .collect();
    assert_eq!(copies.len(), 2, "the earlier indexes are lost: {:?}", files_below(&saved));
    let name = |path: &Path| path.file_name().unwrap().to_str().unwrap().to_owned();
    assert!(copies.iter().all(|copy| error.detail.contains(&name(copy))), "{}", error.detail);
    assert_eq!(error.code, code::COMMIT_FATE, "{}", error.detail);
    assert!(reused.len() > 3, "{reused:?}");
    for path in &reused {
        assert_eq!(std::fs::read(path).ok().as_deref(), Some(b"foreign".as_slice()), "{path:?} was the other's");
    }
    // The new indexes list an import whose files are all there. This session takes no other import before a reopen.
    assert!([R01, R01_CHECK, STOP, JAMS].iter().all(|path| evidence(&saved, path).exists()));
    let before = contents(&saved);
    assert_eq!(p.failed(panel::rows::IMPORT, four_members()), code::PERSISTENCE_FORMAT);
    assert!(contents(&saved) == before);
    drop(p);
    let p = DiskPanel::open(&dir, true, Grant::new());
    assert_eq!(restored_import(&p, 0), "restored");
    drop(p);
    // With one of the copies in its place the two differ, and with both the session is what it was.
    for (copy, index) in copies.iter().zip(["imports.json", "published.json"]) {
        std::fs::rename(copy, saved.join(index)).unwrap();
        let p = DiskPanel::open(&dir, true, Grant::new());
        let imports = items(at(p.host.restored(), &["imports"]));
        assert_eq!(imports.len(), usize::from(index == "imports.json"), "{imports:?}");
        assert!(imports.iter().all(|import| text_at(import, &["code"]) == code::PERSISTENCE_FORMAT));
    }
}

/// P8-28: evidence that arrives, changes or goes between the staging and the publication is not replaced and not
/// trusted. Only a plain file with the right bytes is used, and it is not the job's to take away.
#[test]
fn audit_p8_28_evidence_that_arrives_after_staging_is_never_replaced() {
    #[derive(Clone, Copy, Debug)]
    enum Arrival {
        Foreign,
        Folder,
        Gone,
        #[cfg(windows)]
        Unreadable,
    }
    // What it put there, and the handle that keeps everybody else from reading it.
    fn arrive(what: Arrival, file: &Path) -> (Option<Vec<u8>>, Option<std::fs::File>) {
        match what {
            Arrival::Foreign => {
                std::fs::write(file, b"foreign").unwrap();
                return (Some(b"foreign".to_vec()), None);
            }
            Arrival::Folder => std::fs::create_dir(file).unwrap(),
            Arrival::Gone => std::fs::remove_file(file).unwrap(),
            #[cfg(windows)]
            Arrival::Unreadable => {
                use std::os::windows::fs::OpenOptionsExt;
                let right = std::fs::read(repo().join(STOP)).unwrap();
                std::fs::write(file, &right).unwrap();
                return (Some(right), Some(std::fs::OpenOptions::new().read(true).share_mode(0).open(file).unwrap()));
            }
        }
        (None, None)
    }
    let dir = scratch("p8-28");
    let mut p = DiskPanel::open(&dir, false, make_grant(&dir, false));
    p.answer(panel::rows::CHECK, r01_check(false));
    let saved = dir.join("session/research");
    // The check saved R01, so the import finds it whole; STOP is new.
    assert!(evidence(&saved, R01).exists() && !evidence(&saved, STOP).exists());
    let import = |p: &mut DiskPanel, arrive: &mut dyn FnMut()| {
        let receipt = invoke(&mut p.shell, &mut p.layer, panel::rows::IMPORT, &four_members()).unwrap();
        let job = p.layer.take_program_job().unwrap();
        let Ok(computed) = p.host.compute(job) else { panic!() };
        p.host.finish_if(&mut p.layer, computed, |ready| {
            arrive();
            ready
        });
        p.layer.outcome(&receipt.command, &receipt.request).unwrap().status
    };
    // The names of the evidence, also of what nobody may read.
    let names = |saved: &Path| {
        let folders = ["files", "occurrences"].map(|folder| std::fs::read_dir(saved.join(folder)).unwrap());
        let paths = folders.into_iter().flatten().map(|entry| entry.unwrap().path());
        paths.filter(|path| path.extension().is_none()).collect::<std::collections::BTreeSet<_>>()
    };
    let arrivals = [
        (STOP, Arrival::Foreign),
        (STOP, Arrival::Folder),
        #[cfg(windows)]
        (STOP, Arrival::Unreadable),
        (R01, Arrival::Foreign),
        (R01, Arrival::Gone),
    ];
    for (member, what) in arrivals {
        let file = evidence(&saved, member);
        let before = std::fs::read(&file).ok();
        let (mut arrived, mut there) = (Default::default(), (None, None));
        let status = import(&mut p, &mut || {
            there = arrive(what, &file);
            arrived = names(&saved);
        });
        let (bytes, held) = there;
        drop(held);
        let Status::Failed(error) = status else { panic!("{what:?} {member} was replaced or trusted: {status:?}") };
        assert_eq!(error.code, code::PERSISTENCE_FORMAT);
        assert!(error.detail.contains(file.file_name().unwrap().to_str().unwrap()), "{}", error.detail);
        assert_eq!(names(&saved), arrived, "{what:?} {member}");
        assert_eq!(std::fs::read(&file).ok(), bytes, "{what:?} {member}");
        assert!(files_below(&saved).iter().all(|name| !name.contains(".partial") && !name.contains(".replaced")));
        let _ = std::fs::remove_file(&file).or_else(|_| std::fs::remove_dir(&file));
        if let Some(bytes) = before {
            std::fs::write(&file, bytes).unwrap();
        }
    }
    let (file, bytes) = (evidence(&saved, STOP), std::fs::read(repo().join(STOP)).unwrap());
    for fails in [true, false] {
        let _ = std::fs::remove_file(&file);
        let status = import(&mut p, &mut || {
            std::fs::write(&file, &bytes).unwrap();
            if fails {
                watch_barriers(|_| Err(std::io::Error::other("no barrier")));
            }
        });
        watch(None);
        assert_eq!(matches!(status, Status::Completed(_)), !fails, "{status:?}");
        assert_eq!(std::fs::read(&file).unwrap(), bytes, "it is the other's file");
        assert!(files_below(&saved).iter().all(|name| !name.contains(".partial") && !name.contains(".replaced")));
    }
}

/// Rule 7 on a drive without hard links: every job that saves something is refused with that reason and leaves nothing.
#[test]
fn audit_p8_28_no_evidence_is_saved_without_hard_links() {
    let dir = scratch("p8-28-links");
    let mut p = DiskPanel::open(&dir, false, make_grant(&dir, false));
    for later in [false, true] {
        for (row, args) in [(panel::rows::IMPORT, four_members()), (panel::rows::CHECK, r01_check(false))] {
            let before = contents(&dir);
            watch(Some(Box::new(|step, _| match step {
                Step::Link => Err(std::io::ErrorKind::Unsupported.into()),
                _ => Ok(()),
            })));
            let error = error_of(&mut p, row, &args);
            watch(None);
            assert_eq!(error.code, c600_session::code::DISK_FULL);
            assert!(error.detail.contains("this drive made no hard link for"), "{}", error.detail);
            assert!(contents(&dir) == before, "{row}");
        }
        if !later {
            // The indexes are there now, so that the next one is refused at the evidence itself.
            let one = obj(&[("manifest", t(MANIFEST)), ("members", texts(&[STOP]))]);
            p.answer(panel::rows::IMPORT, one);
        }
    }
}

/// Rules 7 to 9: an import and an export that fail at any step leave the session, and the folder of the export, as they
/// were, with the files that another program puts there meanwhile. So does a check, which is slow and fails at some.
#[test]
fn audit_a_job_that_fails_at_any_step_takes_back_its_own_and_nothing_else() {
    use std::cell::Cell;
    use std::rc::Rc;
    let dir = scratch("steps");
    let mut p = DiskPanel::open(&dir, false, make_grant(&dir, false));
    std::fs::write(dir.join("bundle.zip"), b"an older bundle").unwrap();
    let saved = dir.join("session").join("research");
    let places = [dir.clone(), saved.clone(), saved.join("files"), saved.join("occurrences")];
    let bundle = obj(&[("records", texts(&[R01])), ("destination", t(BUNDLE_OUT))]);
    for (row, args, every, least) in [
        (panel::rows::IMPORT, four_members(), 1, 38),
        (panel::rows::BUNDLE, bundle, 1, 6),
        (panel::rows::CHECK, r01_check(false), 4, 10),
    ] {
        let before = contents(&dir);
        for n in (1..).step_by(every) {
            let count = Rc::new(Cell::new(0));
            let (seen, folders) = (count.clone(), places.clone());
            watch(Some(Box::new(move |step, _| {
                if step == Step::Undo {
                    return Ok(());
                }
                seen.set(seen.get() + 1);
                if seen.get() != n {
                    return Ok(());
                }
                for folder in folders.iter().filter(|folder| folder.is_dir()) {
                    std::fs::write(folder.join("note"), b"note").unwrap();
                }
                Err(std::io::Error::other("injected"))
            })));
            let receipt = invoke(&mut p.shell, &mut p.layer, row, &args).unwrap();
            assert!(p.host.run_pending(&mut p.layer).is_empty());
            watch(None);
            let status = p.layer.outcome(&receipt.command, &receipt.request).unwrap().status;
            if count.get() < n {
                assert!(matches!(status, Status::Completed(_)), "{row}: {status:?}");
                assert!(n > least, "{row}: {n} steps");
                break;
            }
            let Status::Failed(error) = status else { panic!("{row}, step {n}: {status:?}") };
            assert!(error.detail.contains("injected") && error.code != code::COMMIT_FATE, "{}", error.detail);
            // A folder that the job made stays while the note is in it.
            for folder in places.iter().rev() {
                let note = folder.join("note");
                if note.exists() {
                    assert_eq!(std::fs::read(&note).unwrap(), b"note");
                    std::fs::remove_file(&note).unwrap();
                    if *folder != dir && !before.contains_key(folder) {
                        let (_, stays) = error.detail.split_once("not taken back: ").expect("a folder that stays");
                        assert!(stays.contains(&format!("`{}`", folder.display())), "{row}, step {n}: {stays}");
                        std::fs::remove_dir(folder).unwrap();
                    }
                }
            }
            assert!(contents(&dir) == before, "{row}, step {n}: {:?}", files_below(&dir));
        }
    }
    assert_ne!(std::fs::read(dir.join("bundle.zip")).unwrap(), b"an older bundle");
    assert!(files_below(&dir).iter().all(|name| !name.contains(".partial") && !name.contains(".replaced")));
}

/// The index that lists no import.
const NO_IMPORT: &[u8] = b"{\"format\":\"c600-research-imports-draft-1\",\"imports\":[]}\n";

/// Rule 8 after a crash at every step of an import, the first one or a later one: the next opening finds the imports of
/// before, or the new one whole as well, or two whole indexes that differ. Those it refuses, and the earlier bytes are
/// still there. No index is made by a link: Windows can refuse for a while to replace a file that lost another name.
#[test]
fn audit_an_import_that_crashed_is_whole_or_refused() {
    crashed_imports("import-crash-first", false);
    crashed_imports("import-crash", true);
}

/// P8-43, and rule 6: an index that is cut, gone or unlike the other one is no index, whether anything was saved or not.
/// Nothing completes it, and nothing writes into the file that it is, which may have another name outside. An older
/// session that never saved anything has no indexes, so it reads the same.
#[test]
fn audit_a_missing_or_cut_index_is_not_available_and_nobody_writes_into_it() {
    let dir = scratch("cut-index");
    drop(DiskPanel::open(&dir, false, Grant::new()));
    let (session, outside) = (dir.join("session"), dir.join("outside"));
    let whole = contents(&session);
    let [first, second] = ["imports.json", "published.json"].map(|name| session.join("research").join(name));
    let mut refused = 0;
    let mut refuse = |import: bool| {
        let before = contents(&dir);
        let mut p = DiskPanel::open(&dir, true, make_grant(&dir, false));
        assert_eq!(restored_import(&p, 0), "not_available");
        if import {
            p.answer(panel::rows::CHECK, r01_check(false));
            assert_eq!(p.failed(panel::rows::IMPORT, four_members()), code::PERSISTENCE_FORMAT);
        }
        drop(p);
        let after = contents(&dir);
        for index in [&first, &second, &outside] {
            assert_eq!(before.get(index), after.get(index), "{}", index.display());
        }
        refused += 1;
        for name in ["files", "occurrences"] {
            let _ = std::fs::remove_dir_all(session.join("research").join(name));
        }
        std::fs::write(session.join("journal"), whole[&session.join("journal")].as_ref().unwrap()).unwrap();
    };
    let put = |bytes: [Option<&[u8]>; 2]| {
        for (at, bytes) in [&first, &second].into_iter().zip(bytes) {
            let _ = std::fs::remove_file(at);
            bytes.map_or(Ok(()), |bytes| std::fs::write(at, bytes)).unwrap();
        }
    };
    for (n, bytes) in [
        [None, None],
        [None, Some(NO_IMPORT)],
        [Some(NO_IMPORT), None],
        [Some(&b""[..]), Some(b"")],
        [Some(NO_IMPORT), Some(b"{\"format\"}")],
    ]
    .into_iter()
    .enumerate()
    {
        put(bytes);
        refuse(n % 2 == 0);
    }
    for cut in 0..NO_IMPORT.len() {
        let bytes = Some(&NO_IMPORT[..cut]);
        put(if cut % 2 == 0 { [bytes, bytes] } else { [Some(NO_IMPORT), bytes] });
        refuse(cut % 20 == 0);
    }
    // The cut index is a file outside, by another name; or both are one file.
    for bytes in [&b""[..], &NO_IMPORT[..20]] {
        std::fs::write(&outside, bytes).unwrap();
        put([Some(bytes), None]);
        std::fs::hard_link(&outside, &second).unwrap();
        refuse(true);
        put([None, None]);
        std::fs::hard_link(&outside, &first).unwrap();
        std::fs::hard_link(&outside, &second).unwrap();
        refuse(true);
        std::fs::remove_file(&outside).unwrap();
    }
    assert_eq!(refused, 5 + NO_IMPORT.len() + 4);

    // Two whole ones that are files outside as well are used and replaced: the outside ones keep their bytes.
    std::fs::write(&outside, NO_IMPORT).unwrap();
    put([None, None]);
    std::fs::hard_link(&outside, &first).unwrap();
    std::fs::hard_link(&outside, &second).unwrap();
    let mut p = DiskPanel::open(&dir, true, make_grant(&dir, false));
    p.answer(panel::rows::IMPORT, four_members());
    assert_eq!(std::fs::read(&outside).unwrap(), NO_IMPORT);
    assert_eq!(std::fs::read(&first).unwrap(), std::fs::read(&second).unwrap());
    assert_ne!(std::fs::read(&first).unwrap(), NO_IMPORT);
}

fn crashed_imports(tag: &str, later: bool) {
    use std::cell::Cell;
    use std::rc::Rc;
    let dir = scratch(tag);
    let mut p = DiskPanel::open(&dir, false, make_grant(&dir, false));
    if later {
        p.answer(panel::rows::IMPORT, obj(&[("manifest", t(MANIFEST)), ("members", texts(&[JAMS]))]));
    }
    drop(p);
    let (session, saved) = (dir.join("session"), dir.join("session/research"));
    let whole = contents(&session);
    let indexes = || ["imports.json", "published.json"].map(|name| std::fs::read(saved.join(name)).ok());
    let earlier = indexes()[0].clone();
    let (mut old, mut new, mut refused) = (0, 0, 0);
    for n in 1.. {
        std::fs::remove_dir_all(&session).unwrap();
        std::fs::create_dir(&session).unwrap();
        for (path, bytes) in &whole {
            match bytes {
                Some(bytes) => std::fs::write(path, bytes).unwrap(),
                None if path.ends_with("lock") => std::fs::write(path, b"").unwrap(),
                None => std::fs::create_dir(path).unwrap(),
            }
        }
        let mut p = DiskPanel::open(&dir, true, make_grant(&dir, false));
        let count = Rc::new(Cell::new(0));
        let (seen, on) = (count.clone(), saved.clone());
        // From one step on nothing is written any more, and nothing is taken back.
        watch(Some(Box::new(move |step, at| {
            assert!(step != Step::Link || at.parent() != Some(&on), "{at:?} is a link");
            seen.set(seen.get() + 1);
            if seen.get() < n {
                Ok(())
            } else {
                Err(std::io::Error::other("crashed"))
            }
        })));
        invoke(&mut p.shell, &mut p.layer, panel::rows::IMPORT, &four_members()).unwrap();
        p.host.run_pending(&mut p.layer);
        drop(p);
        watch(None);
        if count.get() < n {
            break;
        }
        let [a, b] = indexes();
        let mut p = DiskPanel::open(&dir, true, make_grant(&dir, false));
        if a == b {
            let imports = items(at(p.host.restored(), &["imports"])).len();
            let is_new = a != earlier;
            assert_eq!(imports, usize::from(later) + usize::from(is_new), "step {n}");
            assert!((0..imports).all(|import| restored_import(&p, import) == "restored"), "step {n}");
            *(if is_new { &mut new } else { &mut old }) += 1;
            p.answer(panel::rows::IMPORT, four_members());
        } else {
            refused += 1;
            assert_eq!(restored_import(&p, 0), "not_available");
            let before = contents(&saved);
            assert_eq!(p.failed(panel::rows::IMPORT, four_members()), code::PERSISTENCE_FORMAT);
            assert!(contents(&saved) == before);
            assert!(before.values().filter(|bytes| **bytes == earlier).count() > 1, "step {n}");
        }
    }
    assert!(old > 20 && refused > 0 && new > 0, "{old} {refused} {new}");
}

/// Rule 9: nobody can say whether the journal has the record of this check, so the files that it names stay.
#[test]
fn audit_the_files_of_a_record_whose_fate_is_unknown_stay() {
    let dir = scratch("unknown-fate");
    let stuck = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let disk = Unsure(Stuck { disk: FsDisk::new(&dir.join("session")).unwrap(), stuck: stuck.clone() });
    let mut p = DiskPanel::on(&dir, false, make_grant(&dir, false), Box::new(disk));
    let receipt = invoke(&mut p.shell, &mut p.layer, panel::rows::CHECK, &r01_check(false)).unwrap();
    stuck.store(true, Ordering::SeqCst);
    p.host.run_pending(&mut p.layer);
    let status = p.layer.outcome(&receipt.command, &receipt.request).unwrap().status;
    assert!(matches!(status, Status::UnknownOutcome), "{status:?}");
    let saved = files_below(&dir.join("session/research"));
    assert!(saved.len() > 5 && !saved.iter().any(|name| name.contains("partial")), "{saved:?}");
    drop(p);
    // The record was there: the run is listed, and its inputs with it.
    let p = DiskPanel::open(&dir, true, Grant::new());
    let runs = items(at(p.host.restored(), &["runs"]));
    assert_eq!((runs.len(), text_at(&runs[0], &["state"])), (1, "recorded"));
}

/// A disk that takes every append to the journal, and while the other is `stuck` neither makes it durable nor cuts it.
struct Unsure(Stuck);
impl Unsure {
    fn check(&self, name: &str) -> std::io::Result<()> {
        let stuck = name == "journal" && self.0.stuck.load(Ordering::SeqCst);
        (!stuck).then_some(()).ok_or_else(|| std::io::Error::other("stuck"))
    }
}
impl Disk for Unsure {
    fn read(&mut self, name: &str) -> std::io::Result<Option<Vec<u8>>> {
        self.0.read(name)
    }
    fn append(&mut self, name: &str, bytes: &[u8]) -> std::io::Result<()> {
        self.0.disk.append(name, bytes)
    }
    fn create(&mut self, name: &str, bytes: &[u8]) -> std::io::Result<()> {
        self.0.create(name, bytes)
    }
    fn truncate(&mut self, name: &str, len: u64) -> std::io::Result<()> {
        self.check(name)?;
        self.0.truncate(name, len)
    }
    fn sync(&mut self, name: &str) -> std::io::Result<()> {
        self.check(name)?;
        self.0.sync(name)
    }
    fn lock(&mut self) -> std::io::Result<()> {
        self.0.lock()
    }
}
