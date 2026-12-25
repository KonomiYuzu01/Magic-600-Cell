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
use c600_research::panel::{self, files, invoke, Grant, Host, Loaded, D2};
use c600_research::Cancel;
use c600_session::disk::{Disk, FsDisk};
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

impl DiskPanel {
    fn open(folder: &Path, reopen: bool, grant: Grant) -> Self {
        let disk = Box::new(FsDisk::new(&folder.join("session")).unwrap());
        DiskPanel::on(folder, reopen, grant, disk)
    }

    fn on(folder: &Path, reopen: bool, grant: Grant, disk: Box<dyn Disk>) -> Self {
        let kernel = loaded().kernel().clone();
        let secret = Secret::fixed([7; 32]);
        let session_dir = folder.join("session");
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

/// NEW-1: an import or a check that loses its publication to a cancel leaves no file behind, neither one under its own
/// name nor a temporary one. Every file is written before the arbitration, and named only after it.
#[test]
fn audit_cancel_before_publish_leaves_no_file() {
    let dir = scratch("cancel-saved");
    let saved = dir.join("session/research");
    let mut p = DiskPanel::open(&dir, false, make_grant(&dir, false));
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
        assert!(written > 0, "{row}: the slow work comes before the arbitration");
        assert_eq!(files_below(&saved), Vec::<String>::new(), "{row}");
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
    assert_eq!(files_below(&dir.join("session/research")), Vec::<String>::new());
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
            files::watch_barrier(Some(Box::new(move |folder| {
                let index = std::fs::read(on.join("research/imports.json")).ok();
                let journal = std::fs::read(on.join("journal")).unwrap();
                log.borrow_mut().push((folder.to_owned(), contents(folder), index, journal));
                if log.borrow().len() == fail_at + 1 {
                    Err(std::io::Error::other("no barrier"))
                } else {
                    Ok(())
                }
            })));
            let receipt = invoke(&mut p.shell, &mut p.layer, row, &args).unwrap();
            p.host.run_pending(&mut p.layer);
            files::watch_barrier(None);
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

    files::watch_barrier(Some(Box::new(|_| Err(std::io::Error::other("no barrier")))));
    p.failed(panel::rows::IMPORT, four_members());
    files::watch_barrier(None);
    assert_eq!((archived(&mut p), p.host.research()), (once.clone(), research));
    drop(p);
    let mut p = DiskPanel::open(&dir, true, Grant::new());
    assert_eq!(archived(&mut p), once);
}
