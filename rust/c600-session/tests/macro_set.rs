//! K2 macro export, check and import tests covering the seven "must never happen" invariants.

mod common;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use c600_command::{
    code, draft_args, Caller, CheckedFile, CommandLayer, Completion, Direction, Error, HeadlessFrames, PickOrigin,
    Provenance, Receipt, Secret, Shell, Status, Table,
};
use c600_digest::{sha256, sha256_hex};
use c600_kernel::json::{self, Value};
use c600_kernel::ProtectedSet;
use c600_run::boundary::{admit_preview_under, BoundaryPolicy, Pins, Store as RunStore};
use c600_run::provenance::{self, Author, Pin, Producer, Profile};
use c600_session::disk::MemDisk;
use c600_session::documents::{DocumentStore, FilePlace, Files, FsFiles, MemFiles, Place, SharedDocuments};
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
        }
    }

    fn keep(&self, block: &str) -> [u8; 32] {
        self.kept.lock().unwrap().keep(block.as_bytes())
    }
}

impl Provenance for TestReader {
    fn check(&self, block: &[u8]) -> Result<(), Error> {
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

    let import_args = json::object([
        ("checked", CheckedFile { file: "set/round.c600macros".into(), sha256: file_sha.clone() }.to_json()),
        ("confirm", Value::Bool(true)),
    ]);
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
        let imp = dst.press(
            IMPORT_ROW,
            json::object([
                ("checked", CheckedFile { file: path, sha256: sha }.to_json()),
                ("confirm", Value::Bool(true)),
            ]),
        );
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
    files.put("set/one.c600macros", &bytes2);
    let r = dst.press(
        IMPORT_ROW,
        json::object([
            ("checked", CheckedFile { file: "set/one.c600macros".into(), sha256: sha1.clone() }.to_json()),
            ("confirm", Value::Bool(true)),
        ]),
    );
    assert_eq!(r.status.code(), Some(DIGEST_MISMATCH), "changed bytes: {:?}", r.status);
    assert!(dst.layer.macro_library().is_empty());

    // Restore bytes1.
    files.put("set/one.c600macros", &bytes1);

    // (b) Check used in another solve -> refused (result_gone).
    let mut other = Fixture::new("s-other", Box::new(files.clone()));
    let r = other.press(
        IMPORT_ROW,
        json::object([
            ("checked", CheckedFile { file: "set/one.c600macros".into(), sha256: sha1.clone() }.to_json()),
            ("confirm", Value::Bool(true)),
        ]),
    );
    assert_eq!(r.status.code(), Some(code::RESULT_GONE), "other solve: {:?}", r.status);

    // (c) Library changed after check -> KN5:stale.revision_changed.
    let ans = dst.check("set/one.c600macros");
    assert_eq!(ans.get("passed"), Some(&Value::Bool(true)));
    dst.save_own_macro("gamma", &[7], None, "");
    let r = dst.press(
        IMPORT_ROW,
        json::object([
            ("checked", CheckedFile { file: "set/one.c600macros".into(), sha256: sha1 }.to_json()),
            ("confirm", Value::Bool(true)),
        ]),
    );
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

    // Set locks, draft, existing macros, and selection.
    let lock =
        dst.press("protection.orbit.set", json::object([("orbits", Value::Array(vec![Value::Int(0), Value::Int(1)]))]));
    assert!(matches!(lock.status, Status::Completed(_)));
    let draft = dst.press("operation.phase.edit", json::object([("phase", text("macro")), ("text", text("c0 t1"))]));
    let _ = draft; // even if draft text form differs, set via solving/phase/macro if admitted:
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
    let draft_before = dst.layer.record("solving/phase/macro").cloned();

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
    let checked = CheckedFile { file: "set/mix.c600macros".into(), sha256: sha };
    let bad = dst.press(IMPORT_ROW, json::object([("checked", checked.to_json()), ("confirm", Value::Bool(true))]));
    assert_eq!(bad.status.code(), Some(code::SAVED_SET_EXISTS), "conflict must refuse: {:?}", bad.status);

    // Resolve conflict by rename -> one undoable workspace step.
    let ok = dst.press(
        IMPORT_ROW,
        json::object([
            ("checked", checked.to_json()),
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
    assert_eq!(dst.layer.record("solving/phase/macro").cloned(), draft_before);
    assert_eq!((dst.layer.record("macro/keep").cloned(), dst.layer.macro_note("macro/keep")), keep_before);
    assert_eq!((dst.layer.record("macro/clash").cloned(), dst.layer.macro_note("macro/clash")), clash_before);
    assert!(dst.layer.record("macro/added").is_some());
    assert_eq!(dst.layer.macro_note("macro/added").note, "brand new");
    assert!(dst.layer.record("macro/clash_2").is_some());
    assert_eq!(dst.layer.macro_note("macro/clash_2").note, "incoming clash");
    assert!(dst.layer.preview().is_none());

    // One undo step removes both imported macros and their notes.
    let hint = dst.layer.undo_hint(Direction::Undo).unwrap();
    let undone = dst.press("session.undo", json::object([("hint", hint.to_json())]));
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
            ("checked", checked.to_json()),
            ("confirm", Value::Bool(true)),
            ("leave_out", Value::Array(vec![text("clash")])),
        ]),
    );
    assert!(matches!(left_out.status, Status::Completed(_)), "leave_out import: {:?}", left_out.status);
    assert!(dst.layer.record("macro/added").is_some());
    assert_eq!((dst.layer.record("macro/clash").cloned(), dst.layer.macro_note("macro/clash")), clash_before);
}

/// Must never happen #5:
/// The file holds a path, a session's name, a user's name or a macro that was not marked.
#[test]
fn never_5_file_holds_no_path_session_name_user_name_or_unmarked_macro() {
    let files = MemFiles::new();
    let mut src = Fixture::new("secret-session-xyz", Box::new(files.clone()));
    let marked = src.save_own_macro("marked", &[1, 2], Some((1, 0)), "ok");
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
        "never export",
    ] {
        assert!(!raw.contains(forbidden), "file leaked `{forbidden}`:\n{raw}");
    }
    assert!(raw.contains("\"marked\""));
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

    // (b) 100,000 entries rejected immediately by entry limit, and reading happens in job, not invoke.
    let mem = MemFiles::new();
    let reads = Arc::new(AtomicUsize::new(0));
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
        entries.push_str("{}");
    }
    entries.push_str(r#"],"parts":{}},"provenance":null,"version":1}"#);
    entries.push('\n');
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
    let imp = dst.press(
        IMPORT_ROW,
        json::object([
            ("checked", CheckedFile { file: "set/reopen.c600macros".into(), sha256: sha }.to_json()),
            ("confirm", Value::Bool(true)),
        ]),
    );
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
    let hint = reopened.undo_hint(Direction::Undo).unwrap();
    let undone = shell.invoke(&mut reopened, "session.undo", json::object([("hint", hint.to_json())])).unwrap();
    assert!(matches!(undone.status, Status::Committed(_)));
    assert!(reopened.macro_library().is_empty());
}
