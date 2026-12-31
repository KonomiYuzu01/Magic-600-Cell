//! K2 macro export, check and import tests covering the seven "must never happen" invariants.

mod common;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use c600_command::assistance::Import;
use c600_command::{
    code, draft_args, Caller, CommandLayer, Completion, Direction, Error, HeadlessFrames, Kind, Overlay, PickOrigin,
    Provenance, Receipt, RecordValue, RunWord, Secret, Shell, Status, Store, Table, DESK_UNDO_ROW,
};
use c600_digest::{sha256, sha256_hex};
use c600_jumble::twist::Menu;
use c600_jumble::Context;
use c600_kernel::json::{self, Value};
use c600_kernel::ProtectedSet;
use c600_run::boundary::{admit_preview_under, BoundaryPolicy, Pins, Store as RunStore};
use c600_run::provenance::{self, Author, Pin, Producer, Profile};
use c600_session::disk::MemDisk;
use c600_session::documents::{
    session_log, DocumentStore, FilePlace, Files, FsFiles, MemFiles, Place, SharedDocuments,
};
use c600_session::JournalStore;

const SECRET: [u8; 32] = [7; 32];
const SESSION_FILE: &str = "sessions/s1.c600log";
const DIGEST_MISMATCH: &str = "PS1:input.digest_mismatch";
const SIZE_LIMIT: &str = "PS1:resource_limit.persistence_size";
const EXPORT_ROW: &str = "file.macro.export";
const CHECK_ROW: &str = "file.macro.check";
const IMPORT_ROW: &str = "file.macro.import";

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn word(letters: &[i64]) -> Value {
    json::parse(format!(r#"[{{"kind":"word","moves":{letters:?}}}]"#).as_bytes()).unwrap()
}

fn contract_pin() -> Pin {
    Pin::of("test-contract-1", b"test capability contract 1\n")
}

fn program_block(author: Author, entry: &str, parts: &[[u8; 32]]) -> String {
    let producer = Producer {
        contract: contract_pin(),
        checker: None,
        author,
        module: sha256(b"test module source\n"),
        entry: entry.to_owned(),
        profile: Profile::Solving,
    };
    String::from_utf8(provenance::canonical(&provenance::program(&producer, false, parts))).unwrap()
}

#[derive(Clone)]
struct TestReader {
    pins: Pins,
    policy: BoundaryPolicy,
    kept: Arc<Mutex<RunStore>>,
    checked_blocks: Arc<Mutex<BTreeMap<String, usize>>>,
}

impl TestReader {
    fn new() -> TestReader {
        let policy = BoundaryPolicy {
            identity: "test-policy-1".into(),
            admitted: ["own".into(), "forked_built_in".into()].into_iter().collect(),
            withheld: Default::default(),
            state_independent_rows: Default::default(),
            admitted_rows: Default::default(),
            fixed_lists: Default::default(),
            fixed_object_sets: Default::default(),
        };
        TestReader {
            pins: Pins { contracts: vec![contract_pin()], checkers: Vec::new() },
            policy,
            kept: Arc::default(),
            checked_blocks: Arc::default(),
        }
    }

    fn keep(&self, block: &str) -> [u8; 32] {
        self.kept.lock().unwrap().keep(block.as_bytes())
    }

    fn check_count(&self, sha: &str) -> usize {
        self.checked_blocks.lock().unwrap().get(sha).copied().unwrap_or(0)
    }

    fn clear_counts(&self) {
        self.checked_blocks.lock().unwrap().clear();
    }
}

impl Provenance for TestReader {
    fn check(&self, block: &[u8]) -> Result<(), Error> {
        *self.checked_blocks.lock().unwrap().entry(sha256_hex(block)).or_default() += 1;
        provenance::read(block).map(|_| ()).map_err(|c| Error::new(c, "unreadable FP.17 block"))
    }

    fn admit(&self, block: &[u8]) -> Result<(), Error> {
        self.admit_kept(block, &BTreeMap::new())
    }

    fn parts(&self, block: &[u8]) -> Vec<String> {
        let kept = self.kept.lock().unwrap();
        let mut out = Vec::new();
        let mut pending = provenance::read(block).map(|b| provenance::field::parts(&b)).unwrap_or_default();
        let mut seen = std::collections::BTreeSet::new();
        while let Some(d) = pending.pop() {
            let Some(bytes) = kept.blocks.get(&d).filter(|_| seen.insert(d)) else { continue };
            if let Ok(s) = String::from_utf8(bytes.clone()) {
                out.push(s);
            }
            if let Ok(b) = provenance::read(bytes) {
                pending.extend(provenance::field::parts(&b));
            }
        }
        out
    }

    fn admit_kept(&self, block: &[u8], kept: &BTreeMap<String, String>) -> Result<(), Error> {
        let held = self.kept.lock().unwrap();
        let mut store = RunStore { blocks: held.blocks.clone(), picks: held.picks.clone(), ..RunStore::default() };
        for part in kept.values() {
            store.keep(part.as_bytes());
        }
        admit_preview_under(block, &store, &self.pins, &self.policy).map_err(|r| Error::new(r.code, r.detail))
    }

    fn pick_origin(&self, _block: &[u8], _kept: &BTreeMap<String, String>) -> Option<PickOrigin> {
        None
    }

    fn assemble(&self, target: &str, _source: Option<&str>, parts: &[String]) -> Result<String, Error> {
        assert_eq!(target, "draft");
        let digests: Vec<[u8; 32]> = parts.iter().map(|p| self.keep(p)).collect();
        let mut block = provenance::manual(&contract_pin());
        if let provenance::Json::Object(fields) = &mut block {
            let refs = digests.iter().map(|d| provenance::digest_ref("content", d)).collect();
            fields.insert("parts".into(), provenance::Json::List(refs));
        }
        Ok(String::from_utf8(provenance::canonical(&block)).unwrap())
    }
}

struct Fixture {
    layer: CommandLayer<JournalStore>,
    shell: Shell,
    frames: HeadlessFrames,
    reader: TestReader,
    disk: MemDisk,
}

impl Fixture {
    fn new(session: &str, files: Box<dyn Files>) -> Fixture {
        let k = common::kernel();
        let disk = MemDisk::new();
        let store = JournalStore::create(Box::new(disk.clone())).unwrap();
        let history = store.history_reader();
        let mut layer = CommandLayer::new(
            k.clone(),
            Table::h08().with_drafts(),
            Secret::fixed(SECRET),
            store,
            session,
            k.solved(),
            ProtectedSet::none(),
        );
        let reader = TestReader::new();
        layer.set_provenance(Box::new(reader.clone()));
        let service = DocumentStore::new(k, Table::h08().with_drafts(), history, files, SESSION_FILE);
        layer.set_documents(Box::new(SharedDocuments::new(service)));
        Fixture {
            layer,
            shell: Shell::new(Secret::fixed(SECRET), "shell"),
            frames: HeadlessFrames::new(),
            reader,
            disk,
        }
    }

    fn press(&mut self, row: &str, args: Value) -> Receipt {
        self.shell.invoke(&mut self.layer, row, args).unwrap()
    }

    fn job(&mut self, row: &str, args: Value) -> (Receipt, Option<Value>) {
        let started = self.press(row, args);
        assert!(matches!(started.status, Status::Running(_)), "{row}: {:?}", started.status);
        assert_eq!(self.layer.run_jobs(), 1);
        let receipt = self.layer.kernel_outcome(&Caller::Shell, &started.command, &started.request);
        let answer = match &receipt.status {
            Status::Completed(Completion { result: Some(r), .. }) => self.layer.document_result(&r.digest).cloned(),
            _ => None,
        };
        (receipt, answer)
    }

    fn save_own_macro(&mut self, name: &str, letters: &[i64], tile: Option<(u8, u8)>, note: &str) -> Value {
        let args = json::object([
            ("confirm", Value::Bool(true)),
            ("name", text(name)),
            ("word", json::object([("recipe", word(letters))])),
        ]);
        let r = self.press("macro.save", args);
        assert!(matches!(r.status, Status::Completed(_)), "macro.save {name}: {:?}", r.status);
        let mac = self.macro_ref(name);
        if tile.is_some() || !note.is_empty() {
            let tile_v = tile.map_or(Value::Null, |(lit, colour)| {
                json::object([("colour", Value::Int(colour as i64)), ("lit", Value::Int(lit as i64))])
            });
            let meta = json::object([
                ("macro", mac.clone()),
                ("metadata", json::object([("note", text(note)), ("tile", tile_v)])),
            ]);
            let r = self.press("macro.metadata.set", meta);
            assert!(matches!(r.status, Status::Completed(_)), "metadata {name}: {:?}", r.status);
        }
        mac
    }

    fn save_program_macro(&mut self, name: &str, letters: &[i64], block: &str) -> Value {
        let rec = format!("stored/{name}");
        let set = json::object([
            ("payload", Value::Array(letters.iter().map(|&n| Value::Int(n)).collect())),
            ("provenance", text(block)),
            ("record", text(&rec)),
        ]);
        let r = self.press("workspace.set", set);
        assert!(matches!(r.status, Status::Completed(_)), "workspace.set {rec}: {:?}", r.status);
        let save = json::object([
            ("confirm", Value::Bool(true)),
            ("name", text(name)),
            ("word", json::object([("record", text(&rec))])),
        ]);
        let r = self.press("macro.save", save);
        assert!(matches!(r.status, Status::Completed(_)), "macro.save {name}: {:?}", r.status);
        self.macro_ref(name)
    }

    fn macro_ref(&self, name: &str) -> Value {
        self.layer.macro_library().into_iter().find(|m| m.name == name).expect("macro exists").reference.to_json()
    }

    fn export(&mut self, refs: Vec<Value>, dest: &str) -> Value {
        let args = json::object([("destination", text(dest)), ("macros", Value::Array(refs))]);
        let (receipt, answer) = self.job(EXPORT_ROW, args);
        assert!(matches!(receipt.status, Status::Completed(_)), "export: {:?}", receipt.status);
        answer.expect("export answer")
    }

    fn check(&mut self, file: &str) -> Value {
        let (receipt, answer) = self.job(CHECK_ROW, json::object([("file", text(file))]));
        assert!(matches!(receipt.status, Status::Completed(_)), "check: {:?}", receipt.status);
        answer.expect("check answer")
    }

    fn preview_and_commit(&mut self, draft: Value) -> (Value, Value, Receipt) {
        let started = self.press("operation.preview", json::object([("draft", draft)]));
        let Status::Running(pid) = started.status else { panic!("preview: {:?}", started.status) };
        assert_eq!(self.layer.run_jobs(), 1);
        let effect = self.layer.preview().expect("pending preview").effect_json();
        let status = self.layer.preview_status();
        self.frames.present(&mut self.shell, &mut self.layer, pid).unwrap();
        let exec = self.press("operation.execute", json::object([("preview", Value::Int(pid as i64))]));
        assert!(matches!(exec.status, Status::Committed(_)), "execute: {:?}", exec.status);
        (effect, status, exec)
    }
}

fn checked_ref(ans: &Value) -> Value {
    let mut obj = BTreeMap::from([
        ("file".into(), ans.get("file").unwrap().clone()),
        ("sha256".into(), ans.get("sha256").unwrap().clone()),
    ]);
    if let Some(check) = ans.get("check") {
        obj.insert("check".into(), check.clone());
    }
    Value::Object(obj)
}

/// Must never happen #1:
/// A program's word comes back as the solver's own. A round trip keeps every block byte for byte.
#[test]
fn never_1_program_word_stays_program_and_round_trip_keeps_every_block_byte_for_byte() {
    let files = MemFiles::new();
    let mut src = Fixture::new("s-src", Box::new(files.clone()));

    let own_ref = src.save_own_macro("mine", &[1, -2], Some((5, 2)), "my turn");
    let part = program_block(Author::BuiltIn, "helper", &[]);
    let part_sha = src.reader.keep(&part);
    let builtin_block = program_block(Author::BuiltIn, "finder", &[part_sha]);
    let builtin_ref = src.save_program_macro("tool_ok", &[3, 4], &builtin_block);
    let imported_prog_block = program_block(Author::Imported, "foreign_tool", &[]);
    let imported_prog_ref = src.save_program_macro("tool_foreign", &[5, -6], &imported_prog_block);
    let own_block_orig = src.layer.record("macro/mine").unwrap().provenance.clone();

    let exported = src.export(vec![own_ref, builtin_ref, imported_prog_ref], "set/round.c600macros");
    let file_sha = exported.get("sha256").unwrap().as_str().unwrap().to_owned();

    // Check and import in a fresh solve.
    let mut dst = Fixture::new("s-dst", Box::new(files.clone()));
    let checked = dst.check("set/round.c600macros");
    assert_eq!(checked.get("passed"), Some(&Value::Bool(true)), "{checked:?}");
    let macros = checked.get("macros").unwrap().as_array().unwrap();
    assert_eq!(macros.len(), 3);
    let by_name = |n: &str| macros.iter().find(|m| m.get("name").and_then(Value::as_str) == Some(n)).unwrap();
    assert_eq!(by_name("mine").get("who"), Some(&text("own")));
    assert_eq!(by_name("tool_ok").get("who"), Some(&text("program")));
    assert_eq!(by_name("tool_foreign").get("who"), Some(&text("program")));
    assert!(by_name("mine").get("effect").unwrap().get("moved_pieces").unwrap().as_i64().unwrap() > 0);

    let import_args = json::object([("checked", checked_ref(&checked)), ("confirm", Value::Bool(true))]);
    let r = dst.press(IMPORT_ROW, import_args);
    assert!(matches!(r.status, Status::Completed(_)), "import: {:?}", r.status);

    // Every original block and transitive part block is kept byte-for-byte in dst.layer.blocks().
    for original in [&own_block_orig, &builtin_block, &part, &imported_prog_block] {
        let d = sha256_hex(original.as_bytes());
        assert_eq!(dst.layer.blocks().get(&d).map(String::as_str), Some(original.as_str()), "block {d}");
    }

    // Each imported macro has producer: import with the file digest and keeps its block in parts.
    for (name, orig) in [("mine", &own_block_orig), ("tool_ok", &builtin_block), ("tool_foreign", &imported_prog_block)]
    {
        let prov = &dst.layer.record(&format!("macro/{name}")).unwrap().provenance;
        let parsed = json::parse(prov.as_bytes()).unwrap();
        assert_eq!(parsed.get("producer").unwrap().get("kind"), Some(&text("import")));
        assert_eq!(parsed.get("producer").unwrap().get("origin").unwrap().get("sha256"), Some(&text(&file_sha)));
        let parts = parsed.get("parts").unwrap().as_array().unwrap();
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].get("sha256"), Some(&text(&sha256_hex(orig.as_bytes()))));
    }

    // Foreign-author program word must NOT come back as the solver's own: preview admission still refuses it.
    let foreign_ref = dst.macro_ref("tool_foreign");
    let prev = dst.press("operation.preview", json::object([("draft", json::object([("macro", foreign_ref)]))]));
    assert_eq!(prev.status.code(), Some(code::NOT_GRANTED), "foreign program must stay refused: {:?}", prev.status);

    // Built-in program word is admitted and its library origin is not typed.
    let ok_entry = dst.layer.macro_library().into_iter().find(|m| m.name == "tool_ok").unwrap();
    assert_eq!(ok_entry.origin.get("kind"), Some(&text("imported")));
    assert_ne!(ok_entry.origin.get("label"), Some(&Value::Null));
}

/// Must never happen #2:
/// A macro of another model, alphabet or contract version, or with one changed letter, comes in.
/// A damaged one is left out in silence: the check says which, and the import takes all or none.
#[test]
fn never_2_rejects_foreign_model_alphabet_contract_or_changed_letter_and_all_or_none() {
    let files = MemFiles::new();
    let mut src = Fixture::new("s-src", Box::new(files.clone()));
    let r1 = src.save_own_macro("alpha", &[1, 2], None, "");
    let r2 = src.save_own_macro("beta", &[3, 4], None, "");
    src.export(vec![r1, r2], "set/good.c600macros");
    let good_bytes = files.get("set/good.c600macros").unwrap();
    let good_json = c600_run::provenance::parse(&good_bytes).unwrap();

    let mutate = |tag: &str, f: &dyn Fn(&mut c600_run::provenance::Json)| {
        let mut doc = good_json.clone();
        f(&mut doc);
        let bytes = c600_run::provenance::canonical(&doc);
        let sha = sha256_hex(&bytes);
        let path = format!("set/bad-{tag}.c600macros");
        files.put(&path, &bytes);
        let mut dst = Fixture::new("s-dst", Box::new(files.clone()));
        let ans = dst.check(&path);
        assert_eq!(ans.get("passed"), Some(&Value::Bool(false)), "{tag} must fail check: {ans:?}");
        assert!(!ans.get("problems").unwrap().as_array().unwrap().is_empty(), "{tag} must list problems");
        if tag != "outer_model" {
            let macros = ans.get("macros").unwrap().as_array().unwrap();
            let beta = macros.iter().find(|m| m.get("name") == Some(&text("beta"))).expect("beta listed");
            assert_eq!(beta.get("action"), Some(&text("damaged")), "{tag}: {beta:?}");
            assert_ne!(beta.get("problem"), Some(&Value::Null), "{tag}: {beta:?}");
        }
        // Import takes all or none: even valid alpha must NOT come in.
        let _ = sha;
        let imp = dst.press(IMPORT_ROW, json::object([("checked", checked_ref(&ans)), ("confirm", Value::Bool(true))]));
        assert!(matches!(imp.status, Status::Refused(_)), "{tag} must refuse import: {:?}", imp.status);
        assert!(dst.layer.macro_library().is_empty(), "{tag} imported a macro from damaged file!");
    };

    // (a) Outer model mismatch.
    mutate("outer_model", &|doc| {
        if let c600_run::provenance::Json::Object(m) = doc {
            if let Some(c600_run::provenance::Json::Object(id)) = m.get_mut("identity") {
                id.insert("model_id".into(), c600_run::provenance::Json::text(&"0".repeat(64)));
            }
        }
    });
    // (b) Entry model mismatch on beta only.
    mutate("entry_model", &|doc| {
        if let c600_run::provenance::Json::Object(m) = doc {
            if let Some(c600_run::provenance::Json::Object(p)) = m.get_mut("payload") {
                if let Some(c600_run::provenance::Json::List(e)) = p.get_mut("entries") {
                    if let c600_run::provenance::Json::Object(entry) = &mut e[1] {
                        if let Some(c600_run::provenance::Json::Object(id)) = entry.get_mut("identity") {
                            id.insert("model_id".into(), c600_run::provenance::Json::text(&"f".repeat(64)));
                        }
                    }
                }
            }
        }
    });
    // (c) Unknown alphabet on beta.
    mutate("alphabet", &|doc| {
        if let c600_run::provenance::Json::Object(m) = doc {
            if let Some(c600_run::provenance::Json::Object(p)) = m.get_mut("payload") {
                if let Some(c600_run::provenance::Json::List(e)) = p.get_mut("entries") {
                    if let c600_run::provenance::Json::Object(entry) = &mut e[1] {
                        if let Some(c600_run::provenance::Json::Object(ep)) = entry.get_mut("payload") {
                            ep.insert("alphabet".into(), c600_run::provenance::Json::text("other"));
                        }
                    }
                }
            }
        }
    });
    // (d) Different contract version on beta.
    mutate("contract", &|doc| {
        if let c600_run::provenance::Json::Object(m) = doc {
            if let Some(c600_run::provenance::Json::Object(p)) = m.get_mut("payload") {
                if let Some(c600_run::provenance::Json::List(e)) = p.get_mut("entries") {
                    if let c600_run::provenance::Json::Object(entry) = &mut e[1] {
                        if let Some(c600_run::provenance::Json::Object(ep)) = entry.get_mut("payload") {
                            if let Some(c600_run::provenance::Json::Object(keys)) = ep.get_mut("keys") {
                                keys.insert("word".into(), c600_run::provenance::Json::text("word-key/2"));
                            }
                        }
                    }
                }
            }
        }
    });
    // (e) One changed letter on beta (digest mismatch).
    mutate("letter", &|doc| {
        if let c600_run::provenance::Json::Object(m) = doc {
            if let Some(c600_run::provenance::Json::Object(p)) = m.get_mut("payload") {
                if let Some(c600_run::provenance::Json::List(e)) = p.get_mut("entries") {
                    if let c600_run::provenance::Json::Object(entry) = &mut e[1] {
                        if let Some(c600_run::provenance::Json::Object(ep)) = entry.get_mut("payload") {
                            if let Some(c600_run::provenance::Json::List(letters)) = ep.get_mut("letters") {
                                letters[0] = c600_run::provenance::Json::Int(99);
                            }
                        }
                    }
                }
            }
        }
    });
}

/// Must never happen #3:
/// Bytes that changed after the check are imported. A check is used in another solve or after the library changed.
#[test]
fn never_3_rejects_bytes_changed_after_check_other_solve_or_changed_library() {
    let files = MemFiles::new();
    let mut src = Fixture::new("s-src", Box::new(files.clone()));
    let r1 = src.save_own_macro("alpha", &[1, 2], None, "");
    let r2 = src.save_own_macro("beta", &[3, 4], None, "");
    let exp1 = src.export(vec![r1], "set/one.c600macros");
    let sha1 = exp1.get("sha256").unwrap().as_str().unwrap().to_owned();
    let bytes1 = files.get("set/one.c600macros").unwrap();
    src.export(vec![r2], "set/two.c600macros");
    let bytes2 = files.get("set/two.c600macros").unwrap();

    // (a) Bytes changed after check -> PS1:input.digest_mismatch.
    let mut dst = Fixture::new("s-dst", Box::new(files.clone()));
    let ans = dst.check("set/one.c600macros");
    assert_eq!(ans.get("passed"), Some(&Value::Bool(true)));
    let _ = sha1;
    let ch1 = checked_ref(&ans);
    files.put("set/one.c600macros", &bytes2);
    let r = dst.press(IMPORT_ROW, json::object([("checked", ch1.clone()), ("confirm", Value::Bool(true))]));
    assert_eq!(r.status.code(), Some(DIGEST_MISMATCH), "changed bytes: {:?}", r.status);
    assert!(dst.layer.macro_library().is_empty());

    // Restore bytes1.
    files.put("set/one.c600macros", &bytes1);

    // (b) Check used in another solve -> refused (result_gone).
    let mut other = Fixture::new("s-other", Box::new(files.clone()));
    let r = other.press(IMPORT_ROW, json::object([("checked", ch1), ("confirm", Value::Bool(true))]));
    assert_eq!(r.status.code(), Some(code::RESULT_GONE), "other solve: {:?}", r.status);

    // (c) Library changed after check -> KN5:stale.revision_changed.
    let ans = dst.check("set/one.c600macros");
    assert_eq!(ans.get("passed"), Some(&Value::Bool(true)));
    dst.save_own_macro("gamma", &[7], None, "");
    let r = dst.press(IMPORT_ROW, json::object([("checked", checked_ref(&ans)), ("confirm", Value::Bool(true))]));
    assert_eq!(r.status.code(), Some(code::REVISION_CHANGED), "changed library: {:?}", r.status);
    assert_eq!(dst.layer.macro_library().len(), 1);
}

/// Must never happen #4:
/// An import changes the state, the draft, the locks, the selection or an existing macro, or runs anything.
#[test]
fn never_4_import_changes_no_state_draft_locks_selection_existing_macro_or_runs_anything() {
    let files = MemFiles::new();
    let mut src = Fixture::new("s-src", Box::new(files.clone()));
    let r_same = src.save_own_macro("keep", &[1, 2], Some((3, 1)), "file note should not replace");
    let r_clash = src.save_own_macro("clash", &[5, 6], Some((7, 2)), "incoming clash");
    let r_new = src.save_own_macro("added", &[8, -9], Some((15, 3)), "brand new");
    let exp = src.export(vec![r_same, r_clash, r_new], "set/mix.c600macros");
    let sha = exp.get("sha256").unwrap().as_str().unwrap().to_owned();

    let mut dst = Fixture::new("s-dst", Box::new(files.clone()));
    // Commit a move so state is non-solved.
    let p = dst.press("operation.preview", draft_args(&word(&[10])));
    let Status::Running(pid) = p.status else { panic!("{p:?}") };
    assert_eq!(dst.layer.run_jobs(), 1);
    dst.frames.present(&mut dst.shell, &mut dst.layer, pid).unwrap();
    let exec = dst.press("operation.execute", json::object([("preview", Value::Int(pid as i64))]));
    assert!(matches!(exec.status, Status::Committed(_)));

    // Set locks, real draft (`solving/draft/core`), existing macros, and selection.
    let lock =
        dst.press("protection.orbit.set", json::object([("orbits", Value::Array(vec![Value::Int(0), Value::Int(1)]))]));
    assert!(matches!(lock.status, Status::Completed(_)));
    let edit = dst.press(
        "operation.phase.edit",
        json::object([("phase", text("Core")), ("word", json::object([("text", text("word[+1, -2]"))]))]),
    );
    assert!(matches!(edit.status, Status::Completed(_)), "phase edit: {:?}", edit.status);
    let keep_ref = dst.save_own_macro("keep", &[1, 2], Some((1, 0)), "local note stays");
    let _ = dst.save_own_macro("clash", &[11, 12], Some((2, 1)), "local clash stays");
    let sel = dst.press("macro.select", json::object([("macro", keep_ref.clone())]));
    assert_eq!(sel.status, Status::Accepted);

    let state_before = dst.layer.snapshot().digest().to_owned();
    let state_rev_before = dst.layer.revision().state;
    let prot_before = dst.layer.protected().orbits().to_vec();
    let prot_rev_before = dst.layer.revision().protection;
    let keep_before = (dst.layer.record("macro/keep").cloned(), dst.layer.macro_note("macro/keep"));
    let clash_before = (dst.layer.record("macro/clash").cloned(), dst.layer.macro_note("macro/clash"));
    let sel_before = dst.layer.selected_macro().unwrap().unwrap().reference;
    let draft_before = (
        dst.layer.record("solving/draft/prepare").cloned(),
        dst.layer.record("solving/draft/core").cloned(),
        dst.layer.record("solving/draft/cleanup").cloned(),
    );
    assert!(draft_before.1.is_some(), "solving/draft/core must be populated before import");

    let ans = dst.check("set/mix.c600macros");
    assert_eq!(ans.get("passed"), Some(&Value::Bool(true)));
    let macros = ans.get("macros").unwrap().as_array().unwrap();
    let action = |n: &str| {
        macros.iter().find(|m| m.get("name") == Some(&text(n))).unwrap().get("action").unwrap().as_str().unwrap()
    };
    assert_eq!(action("keep"), "same");
    assert_eq!(action("clash"), "conflict");
    assert_eq!(action("added"), "new");

    // Unresolved conflict refuses before writing anything.
    let _ = sha;
    let checked = checked_ref(&ans);
    let bad = dst.press(IMPORT_ROW, json::object([("checked", checked.clone()), ("confirm", Value::Bool(true))]));
    assert_eq!(bad.status.code(), Some(code::SAVED_SET_EXISTS), "conflict must refuse: {:?}", bad.status);

    // Resolve conflict by rename -> one undoable workspace step.
    let ok = dst.press(
        IMPORT_ROW,
        json::object([
            ("checked", checked),
            ("confirm", Value::Bool(true)),
            ("rename", json::object([("clash", text("clash_2"))])),
        ]),
    );
    assert!(matches!(ok.status, Status::Completed(_)), "resolved import: {:?}", ok.status);
    assert_eq!(dst.layer.snapshot().digest(), state_before);
    assert_eq!(dst.layer.revision().state, state_rev_before);
    assert_eq!(dst.layer.protected().orbits(), prot_before.as_slice());
    assert_eq!(dst.layer.revision().protection, prot_rev_before);
    assert_eq!(dst.layer.selected_macro().unwrap().unwrap().reference, sel_before);
    assert_eq!(
        (
            dst.layer.record("solving/draft/prepare").cloned(),
            dst.layer.record("solving/draft/core").cloned(),
            dst.layer.record("solving/draft/cleanup").cloned(),
        ),
        draft_before
    );
    assert_eq!((dst.layer.record("macro/keep").cloned(), dst.layer.macro_note("macro/keep")), keep_before);
    assert_eq!((dst.layer.record("macro/clash").cloned(), dst.layer.macro_note("macro/clash")), clash_before);
    assert!(dst.layer.record("macro/added").is_some());
    assert_eq!(dst.layer.macro_note("macro/added").note, "brand new");
    assert!(dst.layer.record("macro/clash_2").is_some());
    assert_eq!(dst.layer.macro_note("macro/clash_2").note, "incoming clash");
    assert!(dst.layer.preview().is_none());

    // One undo step removes both imported macros and their notes.
    let hint = dst.layer.desk_hint(Direction::Undo).unwrap();
    let undone = dst.press(DESK_UNDO_ROW, json::object([("hint", hint.to_json())]));
    assert!(matches!(undone.status, Status::Committed(_)));
    assert!(dst.layer.record("macro/added").is_none());
    assert!(dst.layer.record("macro/clash_2").is_none());
    assert_eq!(dst.layer.macro_note("macro/added").note, "");

    // Resolve conflict by leaving out `clash` -> `added` imports and `clash` stays untouched.
    let ans2 = dst.check("set/mix.c600macros");
    assert_eq!(ans2.get("passed"), Some(&Value::Bool(true)));
    let left_out = dst.press(
        IMPORT_ROW,
        json::object([
            ("checked", checked_ref(&ans2)),
            ("confirm", Value::Bool(true)),
            ("leave_out", Value::Array(vec![text("clash")])),
        ]),
    );
    assert!(matches!(left_out.status, Status::Completed(_)), "leave_out import: {:?}", left_out.status);
    assert!(dst.layer.record("macro/added").is_some());
    assert_eq!((dst.layer.record("macro/clash").cloned(), dst.layer.macro_note("macro/clash")), clash_before);
}

/// Must never happen #5:
/// The file holds a path, a session's name, a user's name or a macro that was not marked, while still keeping a
/// transitive part-of-a-part block of a marked macro without exporting that part as a macro entry.
#[test]
fn never_5_file_holds_no_path_session_name_user_name_or_unmarked_macro() {
    let files = MemFiles::new();
    let mut src = Fixture::new("secret-session-xyz", Box::new(files.clone()));
    let leaf = program_block(Author::BuiltIn, "leaf_part_helper", &[]);
    let leaf_sha = src.reader.keep(&leaf);
    let mid = program_block(Author::BuiltIn, "mid_part_helper", &[leaf_sha]);
    let mid_sha = src.reader.keep(&mid);
    let top = program_block(Author::BuiltIn, "top_tool_entry", &[mid_sha]);
    let _unchosen_mid_macro = src.save_program_macro("unchosen_mid_macro", &[4, 5], &mid);
    let marked = src.save_program_macro("marked", &[1, 2], &top);
    let _unmarked = src.save_own_macro("unmarked_secret", &[9, 10], Some((2, 1)), "never export");
    let dest = "private-folder/user-alice/my-export.c600macros";
    src.export(vec![marked], dest);

    let raw = String::from_utf8(files.get(dest).unwrap()).unwrap();
    for forbidden in [
        "secret-session-xyz",
        "private-folder",
        "user-alice",
        "my-export.c600macros",
        "unmarked_secret",
        "unchosen_mid_macro",
        "never export",
    ] {
        assert!(!raw.contains(forbidden), "file leaked `{forbidden}`:\n{raw}");
    }
    let parsed = json::parse(raw.as_bytes()).unwrap();
    let entries = parsed.get("payload").unwrap().get("entries").unwrap().as_array().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].get("payload").unwrap().get("name"), Some(&text("marked")));
    let parts = parsed.get("payload").unwrap().get("parts").unwrap().as_object().unwrap();
    assert!(parts.contains_key(&sha256_hex(mid.as_bytes())), "mid part must be kept");
    assert!(parts.contains_key(&sha256_hex(leaf.as_bytes())), "part-of-a-part leaf must be kept");
}

/// Counting wrapper proving reading runs inside the job, not during invoke admission.
#[derive(Clone)]
struct CountingFiles {
    inner: MemFiles,
    reads: Arc<AtomicUsize>,
}

impl Files for CountingFiles {
    fn read(&self, file: &str) -> Result<Vec<u8>, Error> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        self.inner.read(file)
    }

    fn write_at(&self, place: Place, bytes: &[u8], published: &mut dyn FnMut()) -> Result<(), Error> {
        self.inner.write_at(place, bytes, published)
    }

    fn create(&self, place: &Place, bytes: &[u8]) -> Result<bool, Error> {
        self.inner.create(place, bytes)
    }

    fn exists(&self, file: &str) -> Result<bool, Error> {
        self.inner.exists(file)
    }

    fn place(&self, file: &str, make: bool) -> Result<FilePlace, Error> {
        self.inner.place(file, make)
    }
}

/// Must never happen #6:
/// A file of 100 MB, or one that claims 100,000 entries, makes the program wait or run out of memory:
/// limits first, then reading. Reading runs in the job, not in the call.
#[test]
fn never_6_limits_first_100mb_and_100k_entries_and_reading_in_job() {
    // (a) 100 MB file on disk rejected immediately via metadata / bounded read.
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("k2-macro-100mb-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let huge = dir.join("huge.c600macros");
    let f = std::fs::File::create(&huge).unwrap();
    f.set_len(100 * 1024 * 1024).unwrap();
    drop(f);

    let fs = FsFiles::new(&dir).unwrap();
    let mut fx = Fixture::new("s-100mb", Box::new(fs));
    let started = fx.press(CHECK_ROW, json::object([("file", text("huge.c600macros"))]));
    assert!(matches!(started.status, Status::Running(_)), "admission must queue job: {:?}", started.status);
    let t0 = Instant::now();
    assert_eq!(fx.layer.run_jobs(), 1);
    let elapsed = t0.elapsed();
    let done = fx.layer.kernel_outcome(&Caller::Shell, &started.command, &started.request);
    assert_eq!(done.status.code(), Some(SIZE_LIMIT), "100 MB must fail with size limit: {:?}", done.status);
    assert!(elapsed.as_secs() < 5, "100 MB took too long: {elapsed:?}");
    let _ = std::fs::remove_dir_all(&dir);

    // (b) 100,000 entries rejected BEFORE building the whole JSON tree (invalid JSON after entry 1,005 still hits
    // SIZE_LIMIT rather than canonical/syntax parse error), and reading happens in the job, not invoke.
    let mem = MemFiles::new();
    let reads = Arc::new(AtomicUsize::new(0));
    let entries = many_entries();
    mem.put("many.c600macros", entries.as_bytes());

    let counting = CountingFiles { inner: mem, reads: reads.clone() };
    let mut fx2 = Fixture::new("s-many", Box::new(counting));
    let started = fx2.press(CHECK_ROW, json::object([("file", text("many.c600macros"))]));
    assert!(matches!(started.status, Status::Running(_)));
    assert_eq!(reads.load(Ordering::SeqCst), 0, "file must not be read during invoke admission");
    assert_eq!(fx2.layer.run_jobs(), 1);
    assert_eq!(reads.load(Ordering::SeqCst), 1, "file must be read inside the job");
    let done = fx2.layer.kernel_outcome(&Caller::Shell, &started.command, &started.request);
    let Status::Completed(Completion { result: Some(r), .. }) = &done.status else {
        panic!("expected completed check with size problem: {:?}", done.status);
    };
    let ans = fx2.layer.document_result(&r.digest).unwrap();
    assert_eq!(ans.get("passed"), Some(&Value::Bool(false)));
    assert_eq!(ans.get("problems").unwrap().as_array().unwrap()[0].get("code"), Some(&text(SIZE_LIMIT)));
}

fn many_entries() -> String {
    let mut entries = String::with_capacity(320_000);
    entries.push_str(
        r#"{"format":"c600-macro-set","identity":{"contract_rev":null,"menu_id":null,"menu_order":null,"model_id":""#,
    );
    entries.push_str(&common::kernel().identity().model_id);
    entries.push_str(r#"","puzzle":"full"},"payload":{"entries":["#);
    for i in 0..100_000 {
        if i > 0 {
            entries.push(',');
        }
        if i == 1_005 {
            entries.push_str("{{{not-valid-json");
            break;
        }
        entries.push_str("{}");
    }
    entries.push_str(r#"],"parts":{}},"provenance":null,"version":1}"#);
    entries.push('\n');
    entries
}

/// Must never happen #7:
/// A solve with imported macros does not open again, or replays to another library.
#[test]
fn never_7_reopen_replays_imported_macros_and_blocks_identically() {
    let files = MemFiles::new();
    let mut src = Fixture::new("s-src", Box::new(files.clone()));
    let r_own = src.save_own_macro("alpha", &[1, -2, 3], Some((9, 2)), "note alpha");
    let prog = program_block(Author::BuiltIn, "entry_a", &[]);
    let r_prog = src.save_program_macro("beta", &[4, 5], &prog);
    let exp = src.export(vec![r_own, r_prog], "set/reopen.c600macros");
    let sha = exp.get("sha256").unwrap().as_str().unwrap().to_owned();

    let mut dst = Fixture::new("s-reopen", Box::new(files.clone()));
    let ans = dst.check("set/reopen.c600macros");
    assert_eq!(ans.get("passed"), Some(&Value::Bool(true)));
    let _ = sha;
    let imp = dst.press(IMPORT_ROW, json::object([("checked", checked_ref(&ans)), ("confirm", Value::Bool(true))]));
    assert!(matches!(imp.status, Status::Completed(_)));
    let before_lib = dst.layer.macro_library();
    let before_blocks = dst.layer.blocks().clone();
    let disk = dst.disk.clone();
    drop(dst);

    let store = JournalStore::open(Box::new(disk)).unwrap();
    let mut reopened = CommandLayer::open(common::kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store)
        .expect("reopen succeeds");
    assert!(reopened.recovery().is_none(), "must not enter read-only recovery: {:?}", reopened.recovery());
    reopened.set_provenance(Box::new(TestReader::new()));
    assert_eq!(reopened.macro_library(), before_lib);
    assert_eq!(reopened.blocks(), &before_blocks);

    // Undo after reopen still removes both imported macros in one step.
    let mut shell = Shell::new(Secret::fixed(SECRET), "shell");
    let hint = reopened.desk_hint(Direction::Undo).unwrap();
    let undone = shell.invoke(&mut reopened, DESK_UNDO_ROW, json::object([("hint", hint.to_json())])).unwrap();
    assert!(matches!(undone.status, Status::Committed(_)));
    assert!(reopened.macro_library().is_empty());
}

fn add_way(src: &mut Fixture) {
    let k = common::kernel();
    let [buf_a, buf_b] = k.orbit_buffers(0).unwrap().map(|b| b as i64);
    let place = (0..c600_kernel::PIECES as i64)
        .find(|&p| {
            p != buf_a
                && p != buf_b
                && k.positions(&k.solved(), &[p]).is_ok_and(|v| v[0].orbit == 0)
                && k.setup_nodes(0, p).is_ok_and(|ns| ns.iter().any(|&n| n > 0))
        })
        .expect("orbit 0 setup position");
    let node = *k.setup_nodes(0, place).unwrap().iter().find(|&&n| n > 0).unwrap() as i64;
    src.press("orbit.switch", json::object([("orbit", Value::Int(0))]));
    for (role, pos, rec) in [("A", buf_a, "solving/buffer/a"), ("B", buf_b, "solving/buffer/b")] {
        let r = src.press("buffer.assign", json::object([("position", Value::Int(pos)), ("role", text(role))]));
        if r.status.code() == Some(code::ROW_NOT_BUILT) {
            src.layer.fault_replace_record(
                rec,
                RecordValue {
                    payload: json::object([("position", Value::Int(pos))]),
                    provenance: "buffer.assign".into(),
                },
            );
        }
    }
    let t = src
        .press("target.current.set", json::object([("destination", Value::Int(place)), ("piece", Value::Int(place))]));
    assert!(matches!(t.status, Status::Completed(_)), "target: {:?}", t.status);
    let used = src.press(
        "setup.row.use",
        json::object([(
            "row",
            json::object([
                ("for", text("target")),
                ("node", Value::Int(node)),
                ("orbit", Value::Int(0)),
                ("position", Value::Int(place)),
            ]),
        )]),
    );
    assert!(matches!(used.status, Status::Completed(_)), "setup.row.use: {:?}", used.status);
}

fn one_file() -> MemFiles {
    let files = MemFiles::new();
    let mut src = Fixture::new("s-src", Box::new(files.clone()));
    let r = src.save_own_macro("brought", &[1, 2], None, "from friend");
    src.export(vec![r], "set/in.c600macros");
    files
}

impl Fixture {
    fn reopen(self, files: &MemFiles) -> Self {
        let disk = self.disk.clone();
        drop(self);
        let store = JournalStore::open(Box::new(disk.clone())).unwrap();
        let history = store.history_reader();
        let k = common::kernel();
        let table = Table::h08().with_drafts();
        let mut layer = CommandLayer::open(k.clone(), table.clone(), Secret::fixed(SECRET), store).unwrap();
        assert!(layer.recovery().is_none(), "{:?}", layer.recovery());
        let reader = TestReader::new();
        layer.set_provenance(Box::new(reader.clone()));
        let service = DocumentStore::new(k, table, history, Box::new(files.clone()), SESSION_FILE);
        layer.set_documents(Box::new(SharedDocuments::new(service)));
        let shell = Shell::new(Secret::fixed(SECRET), "fresh-shell");
        Self { layer, reader, disk, shell, frames: HeadlessFrames::new() }
    }

    fn import(&mut self, answer: &Value) -> Status {
        self.press(IMPORT_ROW, json::object([("checked", checked_ref(answer)), ("confirm", Value::Bool(true))])).status
    }

    fn write(&mut self, row: &str, args: Value) {
        let r = self.press(row, args);
        assert!(matches!(r.status, Status::Completed(_)), "{row}: {:?}", r.status);
    }

    fn write_committed(&mut self, row: &str, args: Value) {
        let r = self.press(row, args);
        assert!(matches!(r.status, Status::Committed(_)), "{row}: {:?}", r.status);
    }

    fn save_word(&mut self, name: &str, source: Value) {
        self.write(
            "macro.save",
            json::object([("confirm", Value::Bool(true)), ("name", text(name)), ("word", source)]),
        );
    }

    fn preview(&mut self, draft: Value) -> i64 {
        let started = self.press("operation.preview", json::object([("draft", draft)]));
        let Status::Running(pid) = started.status else { panic!("preview: {:?}", started.status) };
        assert_eq!(self.layer.run_jobs(), 1);
        assert_eq!(
            self.layer.preview().map(|p| p.id),
            Some(pid),
            "{:?}",
            self.layer.kernel_outcome(&Caller::Shell, &started.command, &started.request).status
        );
        pid as i64
    }

    fn history_preview(&mut self) -> (Value, Value, Value) {
        let (entry, action) = self.history_word("operation.execute", "preview");
        self.preview(action.get("args").unwrap().get("draft").unwrap().clone());
        (entry, action, self.layer.preview().unwrap().effect_json())
    }

    /// The newest entry of `row` in the history, and what the history gives for `action` on it.
    fn history_word(&mut self, row: &str, action: &str) -> (Value, Value) {
        let page = self
            .layer
            .history_page(&json::object([
                ("at", Value::Null),
                ("before", Value::Null),
                ("history", text("moves")),
                ("limit", Value::Int(10)),
            ]))
            .unwrap();
        let entry = page
            .get("entries")
            .unwrap()
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e.get("row") == Some(&text(row)))
            .unwrap()
            .clone();
        let action = self
            .layer
            .history_action(&json::object([
                ("action", text(action)),
                ("at", page.get("reading").unwrap().clone()),
                ("entry", entry.get("entry").unwrap().clone()),
                ("history", text("moves")),
            ]))
            .unwrap();
        (entry, action)
    }

    /// Commits the shown preview and saves its entry as `name`: what the library then says of it.
    fn commit_and_save(&mut self, name: &str) -> Option<Import> {
        let id = self.layer.preview().unwrap().id;
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        let exec = self.press("operation.execute", json::object([("preview", Value::Int(id as i64))]));
        assert!(matches!(exec.status, Status::Committed(_)), "{name}: {:?}", exec.status);
        let (entry, _) = self.history_word("operation.execute", "preview");
        let order = entry.get("entry").unwrap().clone();
        self.save_word(name, json::object([("history", json::object([("first", order.clone()), ("last", order)]))]));
        self.layer.macro_library().into_iter().find(|m| m.name == name).unwrap().import
    }
}

#[test]
fn unreadable_block_or_missing_part_cannot_clear_the_mark() {
    let kept = BTreeMap::new();
    assert_eq!(Import::of(&["bad"], true, &kept), Some(Import::Parts));
    let program = program_block(Author::BuiltIn, "prepare", &[sha256(b"absent")]);
    assert_eq!(Import::of(&[&program], true, &kept), Some(Import::Parts));
}

#[test]
fn note_without_import_keeps_the_old_line() {
    let old = concat!(
        r#"{"digest":"0000000000000000000000000000000000000000000000000000000000000000","#,
        r#""order":12,"origin":{"kind":"typed"},"utc":"2026-12-25T11:03:04Z","v":1}"#,
        "\n"
    );
    let (digest, note) = c600_command::Note::read(old.trim_end().as_bytes()).unwrap();
    assert_eq!(note.line(&digest).as_deref(), Some(old));
}

#[test]
fn repair_1_import_table() {
    let mut failures = Vec::new();
    for (case, expected) in [
        ("direct", Some("whole")),
        ("typed-tail", Some("parts")),
        ("kept", Some("parts")),
        ("own-tail", Some("parts")),
        ("saved", Some("parts")),
        ("nested", Some("parts")),
        ("cut", Some("parts")),
        ("way", Some("parts")),
        ("script", Some("parts")),
        ("own", None),
        ("typed", None),
    ] {
        let files = one_file();
        let mut f = Fixture::new("s-dst", Box::new(files.clone()));
        let answer = f.check("set/in.c600macros");
        assert!(matches!(f.import(&answer), Status::Completed(_)));
        let own = f.save_own_macro("mine", &[5, 6], None, "");
        let brought = f.macro_ref("brought");
        let core = |item| json::object([("macro", item), ("phase", text("Core"))]);
        let saved = |r| json::object([("macro", r)]);
        let phase = || json::object([("record", text("solving/draft/core"))]);
        let mut library = "fromhistory";
        let draft = match case {
            "direct" => {
                library = "brought";
                saved(brought)
            }
            "script" => {
                let part = &f.layer.record("macro/brought").unwrap().provenance;
                let block = program_block(Author::BuiltIn, "prepared", &[f.reader.keep(part)]);
                let row = "tool.mine.tryword";
                let overlay = Overlay { module: "mine".into(), entry: "prepared".into() };
                f.layer.register_overlay(row, Kind::Query, &[], overlay).unwrap();
                f.layer.set_program_capacity(1);
                assert!(matches!(f.press(row, json::object([])).status, Status::Running(_)));
                let job = f.layer.take_program_job().unwrap();
                let prepared = RunWord {
                    command: job.command,
                    revision: job.revision,
                    profile: f.layer.profile(),
                    letters: vec![9, 10],
                    block,
                    document: None,
                };
                f.layer.finish_run(job.job, Value::Null, prepared).unwrap().preview.unwrap();
                let p = f.layer.preview().unwrap();
                assert_eq!(p.summary().get("import"), Some(&text("parts")));
                assert_eq!(p.effect_json().get("import"), Some(&text("parts")));
                // Preview the same word handed out by the run, then commit it.
                json::object([("recipe", word(&[9, 10]))])
            }
            "cut" => {
                let id = f.preview(saved(brought));
                json::object([("part", json::object([("preview", Value::Int(id)), ("first", Value::Int(1))]))])
            }
            "typed" => json::object([("recipe", word(&[7, 8]))]),
            "own" => {
                library = "mine";
                saved(own)
            }
            _ => {
                f.write("macro.add", core(brought));
                match case {
                    "kept" => {
                        let manual =
                            String::from_utf8(provenance::canonical(&provenance::manual(&contract_pin()))).unwrap();
                        f.write(
                            "workspace.set",
                            json::object([
                                ("record", text("stored/other")),
                                ("payload", Value::Array(vec![Value::Int(4)])),
                                ("provenance", text(&manual)),
                            ]),
                        );
                        f.write(
                            "operation.phase.edit",
                            json::object([
                                ("phase", text("Prepare")),
                                ("word", json::object([("record", text("stored/other"))])),
                            ]),
                        );
                    }
                    "typed-tail" => f.write("macro.add", core(json::object([("text", text("word[+3]"))]))),
                    "way" => add_way(&mut f),
                    _ => f.write("macro.add", core(own.clone())),
                }
                if matches!(case, "saved" | "nested") {
                    f.save_word("saved", phase());
                    if case == "nested" {
                        f.write("macro.replace", core(f.macro_ref("saved")));
                        f.write("macro.add", core(own));
                        f.save_word("nested", phase());
                    }
                    library = case;
                    saved(f.macro_ref(case))
                } else {
                    c600_command::solving::draft_ref()
                }
            }
        };
        let mark = expected.map(text);
        let mut cell = |place: &str, views: &[&Value]| {
            if views.iter().any(|v| v.get("import") != mark.as_ref()) {
                failures.push(format!("{case}/{place}"));
            }
        };
        let id = f.preview(draft);
        let p = f.layer.preview().unwrap();
        cell("preview", &[&p.summary(), &f.layer.preview_status()]);
        cell("receipt", &[&p.effect_json()]);
        if matches!(case, "cut" | "way") {
            assert_eq!(
                p.effect_json().get("origin").unwrap().get("kind"),
                Some(&text(if case == "cut" { "part" } else { "way" }))
            );
        }
        f.frames.present(&mut f.shell, &mut f.layer, id as u64).unwrap();
        let exec = f.press("operation.execute", json::object([("preview", Value::Int(id))]));
        assert!(matches!(exec.status, Status::Committed(_)), "{case}: {:?}", exec.status);
        let (entry, action, again) = f.history_preview();
        let order = entry.get("entry").unwrap().as_i64().unwrap() as u64;
        let note = f.layer.store_mut().notes().remove(&order).unwrap();
        let line = note.line(&"0".repeat(64)).unwrap();
        let noted = json::parse(line.as_bytes()).unwrap();
        let hint = entry.get("actions").unwrap().get("preview").unwrap();
        cell("history", &[&entry, hint, &action, &noted]);
        cell("again", &[&again, &f.layer.preview().unwrap().summary()]);
        if library == "fromhistory" {
            let order = entry.get("entry").unwrap().clone();
            let range = json::object([("first", order.clone()), ("last", order)]);
            f.save_word(library, json::object([("history", range)]));
        }
        let reading = |f: &Fixture| {
            let row = f.layer.macro_library().into_iter().find(|m| m.name == library).unwrap();
            let expected = match expected {
                Some("whole") => Some(Import::Whole),
                Some(_) => Some(Import::Parts),
                None => None,
            };
            assert_eq!(row.import, expected, "{case}");
            row.origin
        };
        f.export(vec![f.macro_ref(library)], "set/out.c600macros");
        let checked = f.check("set/out.c600macros");
        assert_eq!(checked.get("passed"), Some(&Value::Bool(true)), "{case}: {checked:?}");
        let row = &checked.get("macros").unwrap().as_array().unwrap()[0];
        cell("library", &[&reading(&f), row]);
        if case == "nested" {
            assert_eq!(row.get("who"), Some(&text("own")));
        }
        let mut f = f.reopen(&files);
        let (entry, action, again) = f.history_preview();
        cell("reopen", &[&entry, &action, &again, &reading(&f)]);
        let history = f.layer.store().history_reader().history().unwrap();
        let log = session_log(&common::kernel(), &Table::h08().with_drafts(), &history).unwrap();
        let mut commits = log.moves.iter().filter_map(|e| match &e.action {
            c600_log::MoveAction::Commit(c) => Some(c),
            _ => None,
        });
        let commit = commits.next().unwrap();
        assert!(commits.next().is_none());
        let says_import = commit.assistance.contains("import");
        if says_import != expected.is_some() || (case == "direct" && commit.origin != "import") {
            failures.push(format!("{case}/log"));
        }
    }
    assert!(failures.is_empty(), "wrong import cells: {}", failures.join(", "));
}

/// A whole imported macro is one entry. Its note is lost with the solve closed, some of its turns are taken back, and what
/// the history hands out of it is mixed with a turn of the solver's: none of these clears the mark or makes it a whole one.
#[test]
fn a_lost_note_a_partial_undo_and_a_pasted_copy_keep_the_mark() {
    let files = one_file();
    let mut f = Fixture::new("s-dst", Box::new(files.clone()));
    let answer = f.check("set/in.c600macros");
    assert!(matches!(f.import(&answer), Status::Completed(_)));
    f.preview(json::object([("macro", f.macro_ref("brought"))]));
    assert_eq!(f.commit_and_save("again"), Some(Import::Whole));

    f.disk.overwrite("notes", b"");
    let mut f = f.reopen(&files);
    assert!(f.layer.store_mut().notes().is_empty(), "the notes are still there");
    let (entry, action, again) = f.history_preview();
    let whole = Some(text("whole"));
    assert_eq!([&entry, &action, &again].map(|v| v.get("import").cloned()), [&whole, &whole, &whole].map(Clone::clone));

    let (_, copy) = f.history_word("operation.execute", "copy");

    // One turn of it is taken back, and that turn is handed out again.
    let order = entry.get("entry").unwrap().clone();
    f.write_committed("session.undo.partial", json::object([("entry", order), ("move", Value::Int(1))]));
    let (part, action) = f.history_word("session.undo.partial", "preview");
    assert_eq!(part.get("import"), Some(&text("parts")));
    f.preview(action.get("args").unwrap().get("draft").unwrap().clone());
    assert_eq!(f.commit_and_save("part"), Some(Import::Parts), "the turns of a partial undo");

    // The same turns are saved without a commit between: as letters, and out of a phase that holds nothing else.
    let (_, action) = f.history_word("session.undo.partial", "preview");
    let draft = action.get("args").unwrap().get("draft").unwrap().clone();
    let saved = |f: &Fixture, name: &str| f.layer.macro_library().iter().find(|m| m.name == name).unwrap().import;
    f.save_word("direct", draft.clone());
    assert_eq!(saved(&f, "direct"), Some(Import::Parts), "the turns of a partial undo, saved as letters");
    f.write("operation.phase.edit", json::object([("phase", text("Core")), ("word", draft)]));
    let phase = json::object([("record", text("solving/draft/core"))]);
    f.save_word("phase", phase);
    assert_eq!(saved(&f, "phase"), Some(Import::Parts), "the turns of a partial undo, saved out of a phase");

    // A copy of it goes into a phase beside a typed turn.
    let core = |word| json::object([("phase", text("Core")), ("word", word)]);
    f.write("operation.phase.edit", core(copy));
    let typed = json::object([("text", text("word[+3]"))]);
    f.write("macro.add", json::object([("macro", typed), ("phase", text("Core"))]));
    f.preview(c600_command::solving::draft_ref());
    assert_eq!(f.layer.preview().unwrap().summary().get("import"), Some(&text("parts")), "a copy beside a typed turn");
    assert_eq!(f.commit_and_save("pasted"), Some(Import::Parts), "a copy beside a typed turn");
}

#[test]
fn repair_opening_check_cannot_be_reused() {
    let files = one_file();
    let mut f = Fixture::new("s-open", Box::new(files.clone()));
    let old = f.check("set/in.c600macros");
    f.save_own_macro("another", &[9], None, "");
    let mut f = f.reopen(&files);
    let new = f.check("set/in.c600macros");
    let stale = f.import(&old);
    assert_eq!(stale.code(), Some(code::RESULT_GONE), "old answer: {stale:?}");
    let name = |v: &Value| v.get("check").unwrap().as_str().unwrap().to_string();
    assert_ne!(name(&old), name(&new));
    assert_eq!(name(&old).split_once(':').unwrap().1, name(&new).split_once(':').unwrap().1);
    assert!(matches!(f.import(&new), Status::Completed(_)));
}

#[test]
fn repair_four_finished_checks() {
    let files = one_file();
    let mut f = Fixture::new("s-four", Box::new(files));
    let answers: Vec<_> = (0..5).map(|_| f.check("set/in.c600macros")).collect();
    for (i, answer) in answers.iter().enumerate() {
        assert_eq!(f.layer.document_result(&c600_command::digest(answer)).is_some(), i != 0);
    }
    let stale = f.import(&answers[0]);
    assert_eq!(stale.code(), Some(code::RESULT_GONE), "oldest answer: {stale:?}");
    assert!(matches!(f.import(&answers[1]), Status::Completed(_)));
    for a in &answers[2..] {
        assert_eq!(f.import(a).code(), Some(code::REVISION_CHANGED));
    }
}

#[test]
fn repair_escaped_entries_fails_before_parsing() {
    let files = MemFiles::new();
    // The malformed tail by itself gives the same code from the full parser. A second oversized
    // array makes a scan which skipped the escaped key observable as a size error instead.
    let escaped = many_entries().replace("entries", r"entr\u0069es");
    let both = escaped.replacen("[{},", r#"[{}],"entries":[{},"#, 1);
    for bytes in [escaped, both] {
        files.put("many.c600macros", bytes.as_bytes());
        let mut f = Fixture::new("s-many", Box::new(files.clone()));
        let ans = f.check("many.c600macros");
        let issue = &ans.get("problems").unwrap().as_array().unwrap()[0];
        assert_eq!(issue.get("code"), Some(&text("PS1:input.noncanonical_value")));
    }
}

/// Repair #2:
/// `source.ways` and recording `start` digest survive export -> check -> import in library, notes, and log,
/// while forbidden fields of `source` (`record`, `digest`, `history`, `import`) never leave the session.
#[test]
fn repair_2_setup_ways_and_start_digest_round_trip_without_leaking_source_fields() {
    let files = MemFiles::new();
    let mut src = Fixture::new("s-way-src", Box::new(files.clone()));
    // Move once so the recording start digest is a distinct non-solved state.
    src.preview_and_commit(json::object([("recipe", word(&[7]))]));
    let expected_start = src.layer.snapshot().digest().to_owned();

    let core = src.press(
        "operation.phase.edit",
        json::object([("phase", text("Core")), ("word", json::object([("text", text("word[+1, -2]"))]))]),
    );
    assert!(matches!(core.status, Status::Completed(_)), "core: {:?}", core.status);
    add_way(&mut src);

    // Save the Prepare phase (which holds the `setup.row.use` way and source.record/digest/ways).
    let saved = src.press(
        "macro.save",
        json::object([
            ("confirm", Value::Bool(true)),
            ("name", text("with_way")),
            ("word", json::object([("record", text("solving/draft/prepare"))])),
        ]),
    );
    assert!(matches!(saved.status, Status::Completed(_)), "save with_way: {:?}", saved.status);
    let src_lib = src.layer.macro_library().into_iter().find(|m| m.name == "with_way").unwrap();
    assert!(!src_lib.ways.is_empty(), "source macro must carry setup ways");

    let mref = src.macro_ref("with_way");
    src.export(vec![mref], "set/ways.c600macros");
    let raw = String::from_utf8(files.get("set/ways.c600macros").unwrap()).unwrap();
    let doc = json::parse(raw.as_bytes()).unwrap();
    let payload = doc.get("payload").unwrap().get("entries").unwrap().as_array().unwrap()[0].get("payload").unwrap();

    // Only `ways` from `source` and `start` go out; internal `source` fields (`record`, `digest`, `history`, `import`)
    // never appear in the entry payload or raw file.
    assert!(payload.get("ways").is_some(), "file entry must carry ways: {payload:?}");
    assert_eq!(payload.get("start"), Some(&text(&expected_start)), "file entry must carry start digest: {payload:?}");
    for forbidden in ["source", "record", "digest", "history", "import"] {
        assert!(payload.get(forbidden).is_none(), "entry payload must not carry `{forbidden}`: {payload:?}");
    }
    for forbidden in ["solving/draft/prepare", "\"record\"", "\"history\"", "\"import\""] {
        assert!(!raw.contains(forbidden), "file must not leak `{forbidden}`:\n{raw}");
    }

    // Bad `ways` or bad `start` in the file is refused on check.
    let good_json = provenance::parse(raw.as_bytes()).unwrap();
    for (tag, bad_key, bad_val) in [
        ("bad_start", "start", provenance::Json::text("not-a-digest")),
        ("bad_ways", "ways", provenance::Json::List(vec![])),
    ] {
        let mut mutated = good_json.clone();
        if let provenance::Json::Object(m) = &mut mutated {
            if let Some(provenance::Json::Object(p)) = m.get_mut("payload") {
                if let Some(provenance::Json::List(es)) = p.get_mut("entries") {
                    if let provenance::Json::Object(e) = &mut es[0] {
                        if let Some(provenance::Json::Object(ep)) = e.get_mut("payload") {
                            ep.insert(bad_key.into(), bad_val);
                        }
                    }
                }
            }
        }
        let path = format!("set/{tag}.c600macros");
        files.put(&path, &provenance::canonical(&mutated));
        let mut chk_fx = Fixture::new("s-bad", Box::new(files.clone()));
        let bad_ans = chk_fx.check(&path);
        assert_eq!(bad_ans.get("passed"), Some(&Value::Bool(false)), "{tag} must fail check: {bad_ans:?}");
    }

    // Import into a fresh solve: library, preview/commit notes, and exported log all keep the setup ways and start!
    let mut dst = Fixture::new("s-way-dst", Box::new(files.clone()));
    let ans = dst.check("set/ways.c600macros");
    assert_eq!(ans.get("passed"), Some(&Value::Bool(true)), "{ans:?}");
    let imp = dst.press(IMPORT_ROW, json::object([("checked", checked_ref(&ans)), ("confirm", Value::Bool(true))]));
    assert!(matches!(imp.status, Status::Completed(_)), "import ways: {:?}", imp.status);

    let dst_lib = dst.layer.macro_library().into_iter().find(|m| m.name == "with_way").unwrap();
    assert_eq!(dst_lib.ways, src_lib.ways, "library must keep setup ways after import");
    let dst_rec = dst.layer.record("macro/with_way").unwrap();
    assert_eq!(dst_rec.payload.get("start"), Some(&text(&expected_start)), "imported record must keep start digest");

    // Preview and commit keeps Origin::Way in notes (seen via history_page) and the table note in the exported log.
    let dst_ref = dst.macro_ref("with_way");
    let (effect, _, _) = dst.preview_and_commit(json::object([("macro", dst_ref)]));
    assert_eq!(effect.get("origin").unwrap().get("kind"), Some(&text("way")), "preview origin must be way: {effect:?}");
    let page = dst
        .layer
        .history_page(&json::object([
            ("at", Value::Null),
            ("before", Value::Null),
            ("history", text("moves")),
            ("limit", Value::Int(5)),
        ]))
        .unwrap();
    let last_origin = page.get("entries").unwrap().as_array().unwrap()[0].get("origin").unwrap();
    assert_eq!(last_origin.get("kind"), Some(&text("way")), "history note must keep way origin: {last_origin:?}");
    let doc_store = SharedDocuments::new(DocumentStore::new(
        common::kernel(),
        Table::h08().with_drafts(),
        dst.layer.store().history_reader(),
        Box::new(files.clone()),
        SESSION_FILE,
    ));
    let log = doc_store.session().unwrap();
    let commit = log
        .moves
        .iter()
        .find_map(|e| match &e.action {
            c600_log::MoveAction::Commit(c) => Some(c),
            _ => None,
        })
        .expect("commit in log");
    assert!(commit.note.contains("way from the program's table"), "log note must keep setup way: {:?}", commit.note);
}

/// Repair #3:
/// Check plan is bound to the solve (changes at reset / scramble / new solve / log import) and to its own check id,
/// so a second check of the same bytes does NOT silently renew the first check's plan.
#[test]
fn repair_3_check_bound_to_solve_and_check_id_not_silently_renewed() {
    let files = MemFiles::new();
    let mut src = Fixture::new("s-src", Box::new(files.clone()));
    let r = src.save_own_macro("alpha", &[1, 2], None, "");
    src.export(vec![r], "set/one.c600macros");

    let mut dst = Fixture::new("s-dst", Box::new(files.clone()));
    // Make a turn so reset begins a new solve.
    dst.preview_and_commit(json::object([("recipe", word(&[3]))]));
    let ans1 = dst.check("set/one.c600macros");
    assert_eq!(ans1.get("passed"), Some(&Value::Bool(true)));
    assert!(
        ans1.get("check").and_then(Value::as_str).is_some_and(|s| s.contains(':')),
        "check answer must name its check id: {ans1:?}"
    );
    let checked1 = checked_ref(&ans1);

    // Reset begins a new solve (`completion.solve` changes).
    let reset = dst.press("session.reset", json::object([("confirm", Value::Bool(true)), ("session", text("s-dst"))]));
    assert!(matches!(reset.status, Status::Committed(_)), "reset: {:?}", reset.status);

    // Importing with check #1 must answer KN5:stale.revision_changed.
    let stale1 = dst.press(IMPORT_ROW, json::object([("checked", checked1.clone()), ("confirm", Value::Bool(true))]));
    assert_eq!(stale1.status.code(), Some(code::REVISION_CHANGED), "check outlived reset: {:?}", stale1.status);

    // A second check of the exact same bytes gets a new check id and must NOT silently renew check #1.
    let ans2 = dst.check("set/one.c600macros");
    assert_eq!(ans2.get("passed"), Some(&Value::Bool(true)));
    assert_ne!(ans2.get("check"), ans1.get("check"), "second check must have distinct check id");
    let checked2 = checked_ref(&ans2);

    let still_stale = dst.press(IMPORT_ROW, json::object([("checked", checked1), ("confirm", Value::Bool(true))]));
    assert_eq!(
        still_stale.status.code(),
        Some(code::REVISION_CHANGED),
        "second check must not renew first check: {:?}",
        still_stale.status
    );

    // Check #2 succeeds.
    let ok = dst.press(IMPORT_ROW, json::object([("checked", checked2), ("confirm", Value::Bool(true))]));
    assert!(matches!(ok.status, Status::Completed(_)), "check #2 should import: {:?}", ok.status);
}

/// Repair #4:
/// A menu macro containing the menu's identity item is refused as `damaged` by the same resolver as preview.
#[test]
fn repair_4_menu_macro_with_identity_item_is_damaged() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let ctx = Arc::new(Context::load(&repo.join("assets")).unwrap());
    let menu_json = json::parse(&std::fs::read(repo.join("research/jumbling/fixtures/wj-I_a.json")).unwrap()).unwrap();
    let load_menu = || Menu::from_record(&ctx, menu_json.get("menu").unwrap()).unwrap();

    let files = MemFiles::new();
    let mut src = Fixture::new("s-menu-src", Box::new(files.clone()));
    src.layer.pin_menu(ctx.clone(), load_menu()).unwrap();

    // Save a valid non-identity menu macro (cap 0, item 1) and an identity menu macro (cap 0, item 0).
    let save_menu = |fx: &mut Fixture, name: &str, pair: [i64; 2]| {
        let r = fx.press(
            "macro.save",
            json::object([
                ("confirm", Value::Bool(true)),
                ("name", text(name)),
                (
                    "word",
                    json::object([(
                        "menu",
                        Value::Array(vec![Value::Array(vec![Value::Int(pair[0]), Value::Int(pair[1])])]),
                    )]),
                ),
            ]),
        );
        assert!(matches!(r.status, Status::Completed(_)), "save menu {name}: {:?}", r.status);
        fx.macro_ref(name)
    };
    let good_ref = save_menu(&mut src, "menu_good", [0, 1]);
    let id_ref = save_menu(&mut src, "menu_id", [0, 0]);
    src.export(vec![good_ref, id_ref], "set/menu.c600macros");

    let mut dst = Fixture::new("s-menu-dst", Box::new(files.clone()));
    dst.layer.pin_menu(ctx.clone(), load_menu()).unwrap();
    let ans = dst.check("set/menu.c600macros");
    assert_eq!(ans.get("passed"), Some(&Value::Bool(false)), "identity menu item must fail check: {ans:?}");
    let rows = ans.get("macros").unwrap().as_array().unwrap();
    let by = |n: &str| rows.iter().find(|r| r.get("name") == Some(&text(n))).unwrap();
    assert_eq!(by("menu_good").get("action"), Some(&text("new")), "valid menu item: {:?}", by("menu_good"));
    assert_eq!(by("menu_id").get("action"), Some(&text("damaged")), "identity menu item: {:?}", by("menu_id"));
    assert_eq!(
        by("menu_id").get("problem").and_then(|p| p.get("code")),
        Some(&text(c600_kernel::codes::RECIPE_SHAPE)),
        "identity menu item must carry preview resolver code: {:?}",
        by("menu_id")
    );
}

/// Repair #5:
/// Non-ASCII UTF-8 text (Chinese) in macro notes and provenance producer entries survives export -> check -> import -> reopen.
#[test]
fn repair_5_non_ascii_chinese_note_and_producer_entry_round_trip() {
    let files = MemFiles::new();
    let mut src = Fixture::new("s-zh-src", Box::new(files.clone()));
    let part = program_block(Author::BuiltIn, "辅助零件", &[]);
    let part_sha = src.reader.keep(&part);
    let block = program_block(Author::BuiltIn, "中文求解器", &[part_sha]);
    let mref = src.save_program_macro("zh_macro", &[1, -2], &block);
    let set_note = src.press(
        "macro.metadata.set",
        json::object([
            ("macro", mref.clone()),
            ("metadata", json::object([("note", text("中文备注测试")), ("tile", Value::Null)])),
        ]),
    );
    assert!(matches!(set_note.status, Status::Completed(_)));
    src.export(vec![mref], "set/zh.c600macros");

    let mut dst = Fixture::new("s-zh-dst", Box::new(files.clone()));
    let ans = dst.check("set/zh.c600macros");
    assert_eq!(ans.get("passed"), Some(&Value::Bool(true)), "Chinese check failed: {ans:?}");
    let imp = dst.press(IMPORT_ROW, json::object([("checked", checked_ref(&ans)), ("confirm", Value::Bool(true))]));
    assert!(matches!(imp.status, Status::Completed(_)), "Chinese import failed: {:?}", imp.status);
    assert_eq!(dst.layer.macro_note("macro/zh_macro").note, "中文备注测试");
    assert_eq!(dst.layer.blocks().get(&sha256_hex(block.as_bytes())).map(String::as_str), Some(block.as_str()));
    assert_eq!(dst.layer.blocks().get(&sha256_hex(part.as_bytes())).map(String::as_str), Some(part.as_str()));

    let disk = dst.disk.clone();
    drop(dst);
    let store = JournalStore::open(Box::new(disk)).unwrap();
    let reopened =
        CommandLayer::open(common::kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store).unwrap();
    assert!(reopened.recovery().is_none(), "reopen with Chinese failed: {:?}", reopened.recovery());
    assert_eq!(reopened.macro_note("macro/zh_macro").note, "中文备注测试");
}

/// Repair #6:
/// Shared part blocks are kept once by digest and checked once during import, not cloned/rechecked per macro.
#[test]
fn repair_6_shared_part_block_not_cloned_or_rechecked_per_macro() {
    let files = MemFiles::new();
    let mut src = Fixture::new("s-shared-src", Box::new(files.clone()));
    let shared = program_block(Author::BuiltIn, "shared_leaf", &[]);
    let shared_sha = src.reader.keep(&shared);
    let shared_hex = sha256_hex(shared.as_bytes());
    let mut refs = Vec::new();
    for i in 0..20 {
        let top = program_block(Author::BuiltIn, &format!("tool_{i}"), &[shared_sha]);
        refs.push(src.save_program_macro(&format!("m_{i:02}"), &[1, (i + 2) as i64], &top));
    }
    src.export(refs, "set/shared.c600macros");

    let mut dst = Fixture::new("s-shared-dst", Box::new(files.clone()));
    let ans = dst.check("set/shared.c600macros");
    assert_eq!(ans.get("passed"), Some(&Value::Bool(true)));
    dst.reader.clear_counts();
    let imp = dst.press(IMPORT_ROW, json::object([("checked", checked_ref(&ans)), ("confirm", Value::Bool(true))]));
    assert!(matches!(imp.status, Status::Completed(_)), "import shared: {:?}", imp.status);
    assert_eq!(
        dst.reader.check_count(&shared_hex),
        1,
        "shared part block must be checked once by digest, not once per macro"
    );
}
