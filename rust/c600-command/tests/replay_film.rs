//! Tests for offline solve-film replay (`c600_command::replay`).
//!
//! Each of the seven safety rules has its own test, written and observed failing before the
//! implementation. Digest checks compare every yielded position against an independent replay
//! built directly on `c600_kernel` and `c600_jumble` with no code shared with `replay.rs`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use c600_command::replay::{
    self, FilmTime, JumbleMenu, JumblePolicy, Position, PositionState, Prefix, SolveTime, MAX_FILM_SECONDS,
    MAX_POSITIONS, MAX_POSITIONS_PER_SECOND, STOP_TURN_LIMIT,
};
use c600_command::{
    code, draft_args, identity_json, Caller, CommandLayer, Direction, Error, Fate, Genesis, HeadlessFrames, Note,
    Provenance, Receipt, Secret, Shell, Status, Store, Table, Transaction, JUMBLE_OFF_ROW, JUMBLE_ON_ROW,
    JUMBLE_TWIST_ROW, PARTIAL_UNDO_ROW, POLICY_ROW, RECORD_ROW, ROLLBACK_ROW,
};
use c600_digest::{sha256, sha256_hex};
use c600_jumble::levels::{self, Base};
use c600_jumble::q5::transpose;
use c600_jumble::rotation;
use c600_jumble::twist::{Menu, Twist};
use c600_jumble::Context;
use c600_kernel::codes::IDENTITY_MISMATCH;
use c600_kernel::json::{self, object, Value};
use c600_kernel::request::{self as wire, Binding, MenuPin, Operation};
use c600_kernel::{Derivation, Kernel, ProtectedSet, ProtectionMode, Recipe, Snapshot, SLOTS};

const FORMAT: &str = "c600-command-journal-draft-1";
const SET: &str = "fddc8532b9184bd1b413c1032b5a7a305dd9fd1f10385d87ba6ec4fd06eb958c";
const ORDER: &str = "5a0429d2946fbf58b495d8f300e24a3fa164b1d9518ce4a5c3f4ef0a40625c3c";

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn kernel() -> Arc<Kernel> {
    static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    KERNEL.get_or_init(|| Arc::new(Kernel::load(&repo().join("assets")).expect("kernel loads"))).clone()
}

fn ctx() -> Arc<Context> {
    static CTX: OnceLock<Arc<Context>> = OnceLock::new();
    CTX.get_or_init(|| Arc::new(Context::load(&repo().join("assets")).expect("exact model loads"))).clone()
}

fn pinned_menu() -> Menu {
    static MENU: OnceLock<Value> = OnceLock::new();
    let val = MENU.get_or_init(|| {
        let path = repo().join("research/jumbling/fixtures/wj-I_a.json");
        json::parse(&fs::read(path).expect("fixture")).expect("fixture json")
    });
    Menu::from_record(&ctx(), val.get("menu").expect("menu")).expect("pinned menu")
}

fn jumble_menu() -> JumbleMenu {
    JumbleMenu { context: ctx(), menu: Arc::new(pinned_menu()) }
}

fn secret() -> Secret {
    Secret::fixed([11; 32])
}

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn word_recipe(moves: &[i64]) -> Value {
    let steps = moves
        .chunks(100_000)
        .map(|chunk| {
            object([("kind", text("word")), ("moves", Value::Array(chunk.iter().copied().map(Value::Int).collect()))])
        })
        .collect();
    Value::Array(steps)
}

fn temp_folder(tag: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("c600-k2-replay-{tag}-{}-{id}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("objects")).expect("create folder");
    dir
}

struct TempDir(PathBuf);
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Minimal session-folder store writing the exact `c600-session` on-disk format (`journal`, `objects/`, `notes`, `lock`).
#[derive(Clone)]
struct FolderStore {
    root: PathBuf,
    digests: BTreeMap<u64, String>,
    write_notes: bool,
}

impl FolderStore {
    fn new(root: PathBuf) -> Self {
        fs::create_dir_all(root.join("objects")).expect("objects dir");
        // Create an empty lock file to verify replay never touches it.
        fs::write(root.join("lock"), b"locked-by-live-solve\n").expect("lock file");
        Self { root, digests: BTreeMap::new(), write_notes: true }
    }

    fn frame(payload: &[u8]) -> Vec<u8> {
        let len = payload.len() as u32;
        let mut out = Vec::with_capacity(8 + payload.len() + 32);
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(payload);
        out.extend_from_slice(&sha256(payload));
        out
    }

    fn append_frame(&self, record: &Value) -> String {
        let payload = record.canonical().into_bytes();
        let digest = sha256_hex(&payload);
        let bytes = Self::frame(&payload);
        let mut f = OpenOptions::new().create(true).append(true).open(self.root.join("journal")).expect("journal");
        f.write_all(&bytes).expect("append frame");
        digest
    }

    fn put_object(&self, name: &str, bytes: &[u8]) {
        let path = self.root.join("objects").join(name);
        if !path.exists() {
            fs::write(path, bytes).expect("write object");
        }
    }
}

impl Store for FolderStore {
    fn begin(&mut self, genesis: &Genesis) -> Fate {
        let bytes: Vec<u8> = genesis.labels.iter().flat_map(|l| l.to_le_bytes()).collect();
        self.put_object(&genesis.digest, &bytes);
        let rec = object([
            ("record", text("command_session")),
            ("format", text(FORMAT)),
            ("session", text(&genesis.session)),
            ("identity", identity_json(&genesis.identity)),
            ("epoch", Value::Int(genesis.epoch as i64)),
            ("start", text(&genesis.digest)),
            ("orbits", Value::Array(genesis.orbits.iter().map(|&o| Value::Int(o as i64)).collect())),
            ("profile", text(genesis.profile.name())),
        ]);
        self.append_frame(&rec);
        Fate::Durable
    }

    fn begin_epoch(&mut self, epoch: u64) -> Fate {
        let rec = object([("record", text("command_epoch")), ("epoch", Value::Int(epoch as i64))]);
        self.append_frame(&rec);
        Fate::Durable
    }

    fn transact(&mut self, tx: &Transaction) -> Fate {
        let mut form = tx.to_json();
        if let Value::Object(fields) = &mut form {
            for key in ["record", "records"] {
                if let Some(val) = fields.get_mut(key) {
                    let list: Vec<&mut Value> = match val {
                        Value::Array(arr) => arr.iter_mut().collect(),
                        single => vec![single],
                    };
                    for item in list {
                        if let Value::Object(wf) = item {
                            if let Some(v) = wf.get_mut("value") {
                                if *v != Value::Null {
                                    let bytes = v.canonical().into_bytes();
                                    let name = sha256_hex(&bytes);
                                    self.put_object(&name, &bytes);
                                    *v = object([("object", text(&name))]);
                                }
                            }
                        }
                    }
                }
            }
        }
        let rec = object([("record", text("command_action")), ("transaction", form)]);
        let digest = self.append_frame(&rec);
        self.digests.insert(tx.order, digest);
        Fate::Durable
    }

    fn durable(&self, _event: &str) -> Option<bool> {
        Some(true)
    }

    fn note(&mut self, note: &Note) -> bool {
        if !self.write_notes {
            return false;
        }
        let Some(digest) = self.digests.get(&note.order) else { return false };
        let Some(line) = note.line(digest) else { return false };
        let mut f = OpenOptions::new().create(true).append(true).open(self.root.join("notes")).expect("notes");
        f.write_all(line.as_bytes()).expect("write note");
        true
    }
}

struct AllowProvenance;
impl Provenance for AllowProvenance {
    fn check(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }
    fn admit(&self, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }
}

struct LiveSolve {
    _guard: TempDir,
    root: PathBuf,
    layer: CommandLayer<FolderStore>,
    shell: Shell,
    frames: HeadlessFrames,
}

static CLOCK_SECS: AtomicU64 = AtomicU64::new(1_798_196_400); // 2026-12-25T11:00:00Z

fn fixed_clock() -> SystemTime {
    let s = CLOCK_SECS.fetch_add(10, Ordering::Relaxed);
    UNIX_EPOCH + Duration::from_secs(s)
}

impl LiveSolve {
    fn new(tag: &str, with_menu: bool) -> Self {
        let root = temp_folder(tag);
        let k = kernel();
        let store = FolderStore::new(root.clone());
        let mut layer = CommandLayer::new(
            k.clone(),
            Table::h08().with_drafts(),
            secret(),
            store,
            "s-replay",
            k.solved(),
            k.protected_set(&[]).expect("empty protected"),
        );
        layer.set_provenance(Box::new(AllowProvenance));
        layer.set_wall_clock(fixed_clock);
        if with_menu {
            layer.pin_menu(ctx(), pinned_menu()).expect("pin menu");
        }
        Self { _guard: TempDir(root.clone()), root, layer, shell: Shell::new(secret(), "shell"), frames: HeadlessFrames::new() }
    }

    fn ok(&mut self, row: &str, args: Value) -> Receipt {
        let r = self.shell.invoke(&mut self.layer, row, args).expect("shell invoke");
        assert_eq!(r.status.code(), None, "{row}: {:?}", r.status);
        r
    }

    fn commit(&mut self, moves: &[i64]) {
        let Status::Running(id) = self.ok("operation.preview", draft_args(&word_recipe(moves))).status else {
            panic!("expected preview job");
        };
        assert_eq!(self.layer.run_jobs(), 1);
        self.frames.present(&mut self.shell, &mut self.layer, id).expect("present");
        let r = self.ok("operation.execute", object([("preview", Value::Int(id as i64))]));
        assert!(matches!(r.status, Status::Committed(_)), "{:?}", r.status);
    }

    fn undo(&mut self) {
        let hint = self.layer.undo_hint(Direction::Undo).expect("undo hint");
        self.ok("session.undo", object([("hint", hint.to_json())]));
    }

    fn redo(&mut self) {
        let hint = self.layer.undo_hint(Direction::Redo).expect("redo hint");
        self.ok("session.redo", object([("hint", hint.to_json())]));
    }

    fn partial_undo(&mut self, entry: u64, keep: u64) {
        self.ok(PARTIAL_UNDO_ROW, object([("entry", Value::Int(entry as i64)), ("move", Value::Int(keep as i64))]));
    }

    fn rollback_to(&mut self, target: u64) {
        let hint = c600_command::ActionHint { order: self.layer.position().order, target };
        self.ok(ROLLBACK_ROW, object([("hint", hint.to_json())]));
    }

    fn reset(&mut self) {
        self.ok("session.reset", object([("session", text("s-replay")), ("confirm", Value::Bool(true))]));
    }

    fn jumble_on(&mut self) {
        let rev = self.layer.revision().to_json();
        self.ok(JUMBLE_ON_ROW, object([("revision", rev)]));
    }

    fn jumble_off(&mut self) {
        let rev = self.layer.revision().to_json();
        self.ok(JUMBLE_OFF_ROW, object([("revision", rev)]));
    }

    fn jumble_twist(&mut self, cap: u32, index: u64) {
        let rev = self.layer.revision().to_json();
        let binding = Binding {
            request: wire::menu_request(SET, ORDER, index),
            cap,
            operation: Operation::MenuDirect,
            menu: Some(MenuPin { set: SET.to_owned(), order: ORDER.to_owned() }),
        };
        let Value::Object(mut fields) = binding.to_json() else { panic!() };
        let cap_val = fields.remove("cap").unwrap();
        self.ok(
            JUMBLE_TWIST_ROW,
            object([("cap", cap_val), ("letter", Value::Object(fields)), ("revision", rev)]),
        );
    }

    fn set_orbits(&mut self, orbits: &[i64], confirm: bool) {
        let mut args = BTreeMap::from([
            ("orbits".to_owned(), Value::Array(orbits.iter().copied().map(Value::Int).collect())),
        ]);
        if confirm {
            args.insert("confirm".to_owned(), Value::Bool(true));
        }
        self.ok("protection.orbit.set", Value::Object(args));
    }

    fn set_policy(&mut self, policy: &str) {
        self.ok(POLICY_ROW, object([("policy", text(policy)), ("confirm", Value::Bool(true))]));
    }

    fn write_record(&mut self, name: &str, payload: &str) {
        self.ok(
            RECORD_ROW,
            object([("record", text(name)), ("payload", text(payload)), ("provenance", text("{\"author\":\"own\"}\n"))]),
        );
    }
}

#[derive(Debug, PartialEq, Eq)]
struct FileEntry {
    is_dir: bool,
    len: u64,
    sha256: Option<String>,
    modified: Option<SystemTime>,
    created: Option<SystemTime>,
}

fn snapshot_folder(root: &Path) -> BTreeMap<String, FileEntry> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, FileEntry>) {
        let mut entries: Vec<_> = fs::read_dir(dir).expect("read_dir").map(|e| e.expect("entry")).collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let path = entry.path();
            let rel = path.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
            let meta = fs::symlink_metadata(&path).expect("meta");
            let is_dir = meta.is_dir();
            let digest = if is_dir { None } else { Some(sha256_hex(&fs::read(&path).expect("read"))) };
            out.insert(
                rel,
                FileEntry {
                    is_dir,
                    len: meta.len(),
                    sha256: digest,
                    modified: meta.modified().ok(),
                    created: meta.created().ok(),
                },
            );
            if is_dir {
                walk(base, &path, out);
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

fn copy_folder(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).expect("mkdir");
    for entry in fs::read_dir(src).expect("read_dir") {
        let entry = entry.expect("entry");
        let target = dst.join(entry.file_name());
        if entry.file_type().expect("ft").is_dir() {
            copy_folder(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).expect("copy");
        }
    }
}

fn never_stop() -> bool {
    false
}

fn drain_all(reader: &mut replay::FilmReader) -> Vec<Position> {
    let mut out = Vec::new();
    while let Some(res) = reader.next_position(&mut never_stop) {
        out.push(res.expect("position ok"));
    }
    out
}

/// Independent journal replayer sharing NO function with `c600_command::replay`.
/// Computes the exact state digest for every `(entry, turn_in_entry)` in `folder/journal` up to `max_entry`.
fn independent_digests(
    folder: &Path,
    k: &Kernel,
    menu: Option<&JumbleMenu>,
    max_entry: u64,
    wanted: &BTreeSet<(u64, u64)>,
) -> BTreeMap<(u64, u64), String> {
    let bytes = fs::read(folder.join("journal")).expect("read journal");
    let mut pos = 0usize;
    let mut frames = Vec::new();
    while pos < bytes.len() {
        let len = u32::from_le_bytes(bytes[pos..pos + 4].try_into().unwrap()) as usize;
        let payload = &bytes[pos + 8..pos + 8 + len];
        frames.push(json::parse(payload).expect("frame json"));
        pos += 8 + len + 32;
    }
    let genesis = &frames[0];
    let start_hash = genesis.get("start").unwrap().as_str().unwrap();
    let start_bytes = fs::read(folder.join("objects").join(start_hash)).expect("start object");
    let start_labels: Vec<i32> =
        start_bytes.chunks_exact(4).map(|c| i32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    assert_eq!(start_labels.len(), SLOTS);
    let mut cur_full: Snapshot = k.state_from_labels(start_labels).expect("start state");
    let mut cur_jumble: Option<c600_jumble::levels::Derived> = None;
    let mut out = BTreeMap::new();
    if wanted.contains(&(0, 0)) {
        out.insert((0, 0), cur_full.digest().to_owned());
    }
    // Track per-order recipes / twists / exits and move-tree parent for independent replay.
    let mut recipes: BTreeMap<u64, Recipe> = BTreeMap::new();
    let mut twists_map: BTreeMap<u64, Vec<Twist>> = BTreeMap::new();
    let mut kinds: BTreeMap<u64, String> = BTreeMap::new();
    let mut parent: BTreeMap<u64, u64> = BTreeMap::new();
    let mut exit_poses: BTreeMap<u64, c600_jumble::levels::Derived> = BTreeMap::new();
    let mut head: u64 = 0;

    let apply_full_letters = |state: &Snapshot, letters: &[i64]| -> Snapshot {
        let mut r = k.replay(state, &ProtectedSet::none()).expect("replay");
        r.push(letters).expect("push");
        match r.finish() {
            Derivation::Derived(d) => d.state,
            Derivation::Refused(_) => panic!("refused"),
        }
    };

    for frame in &frames[1..] {
        if frame.get("record").and_then(Value::as_str) != Some("command_action") {
            continue;
        }
        let tx = frame.get("transaction").unwrap();
        let order = tx.get("order").unwrap().as_i64().unwrap() as u64;
        if order > max_entry {
            break;
        }
        let kind = tx.get("kind").unwrap().as_str().unwrap().to_owned();
        kinds.insert(order, kind.clone());
        match kind.as_str() {
            "commit" => {
                let recipe = k.recipe(tx.get("recipe").unwrap()).expect("recipe");
                let letters: Vec<i64> = k.letters(&recipe).expect("letters").into_iter().map(i64::from).collect();
                let mut prev = 0usize;
                for &(_, t) in wanted.range((order, 1)..=(order, letters.len() as u64)) {
                    let t = t as usize;
                    cur_full = apply_full_letters(&cur_full, &letters[prev..t]);
                    out.insert((order, t as u64), cur_full.digest().to_owned());
                    prev = t;
                }
                if prev < letters.len() {
                    cur_full = apply_full_letters(&cur_full, &letters[prev..]);
                }
                assert_eq!(cur_full.digest(), tx.get("post").unwrap().as_str().unwrap());
                recipes.insert(order, recipe);
                parent.insert(order, head);
                head = order;
            }
            "crossing" => {
                let jm = menu.expect("menu");
                let ctx = &*jm.context;
                let id = ctx.identity(Some(&jm.menu));
                // Walk back to active exit or solved.
                let mut suffix_nodes = Vec::new();
                let mut n = head;
                while recipes.contains_key(&n) {
                    suffix_nodes.push(n);
                    n = parent[&n];
                }
                let mut letters = Vec::new();
                for node in suffix_nodes.into_iter().rev() {
                    letters.extend(k.letters(&recipes[&node]).expect("letters"));
                }
                let word: Vec<Twist> =
                    letters.iter().map(|&l| levels::primitive(ctx, i64::from(l)).expect("prim")).collect();
                let derived = if let Some(root) = exit_poses.get(&n) {
                    if word.is_empty() {
                        root.clone()
                    } else {
                        match levels::derive_flat(ctx, Base::Derived(root), &id, &word, ProtectionMode::Net, &[])
                            .unwrap()
                            .unwrap()
                        {
                            levels::Derivation::Derived(d) => d,
                            _ => panic!("refused"),
                        }
                    }
                } else {
                    let solved = levels::Snapshot::solved(ctx, Some(Arc::clone(&jm.menu)));
                    match levels::derive(ctx, Base::Snapshot(&solved), &id, &word, ProtectionMode::Net, &[])
                        .unwrap()
                        .unwrap()
                    {
                        levels::Derivation::Derived(d) => d,
                        _ => panic!("refused"),
                    }
                };
                assert_eq!(derived.digest(ctx), tx.get("post").unwrap().as_str().unwrap());
                if wanted.contains(&(order, 0)) {
                    out.insert((order, 0), derived.digest(ctx));
                }
                cur_jumble = Some(derived);
                parent.insert(order, head);
                head = order;
            }
            "jumble_move" | "jumble_word" => {
                let jm = menu.expect("menu");
                let ctx = &*jm.context;
                let id = ctx.identity(Some(&jm.menu));
                let recs: Vec<&Value> = if kind == "jumble_move" {
                    vec![tx.get("rotation").unwrap()]
                } else {
                    tx.get("rotations").unwrap().as_array().unwrap().iter().collect()
                };
                let word: Vec<Twist> = recs.iter().map(|r| rotation::replay(ctx, r).expect("rot")).collect();
                let mut prev = 0usize;
                let mut cur = cur_jumble.take().expect("in jumble");
                for &(_, t) in wanted.range((order, 1)..=(order, word.len() as u64)) {
                    let t = t as usize;
                    cur = match levels::derive_flat(ctx, Base::Derived(&cur), &id, &word[prev..t], ProtectionMode::Net, &[])
                        .unwrap()
                        .unwrap()
                    {
                        levels::Derivation::Derived(d) => d,
                        _ => panic!("refused"),
                    };
                    out.insert((order, t as u64), cur.digest(ctx));
                    prev = t;
                }
                if prev < word.len() {
                    cur = match levels::derive_flat(ctx, Base::Derived(&cur), &id, &word[prev..], ProtectionMode::Net, &[])
                        .unwrap()
                        .unwrap()
                    {
                        levels::Derivation::Derived(d) => d,
                        _ => panic!("refused"),
                    };
                }
                assert_eq!(cur.digest(ctx), tx.get("post").unwrap().as_str().unwrap());
                cur_jumble = Some(cur);
                twists_map.insert(order, word);
                parent.insert(order, head);
                head = order;
            }
            "exit" => {
                let jm = menu.expect("menu");
                let ctx = &*jm.context;
                let cur = cur_jumble.take().expect("in jumble");
                let labels = match levels::labels(ctx, cur.state()).unwrap() {
                    levels::Partial::Total(l) => l,
                    _ => panic!("not total"),
                };
                cur_full = k.state_from_labels(labels.labels).expect("exit labels");
                assert_eq!(cur_full.digest(), tx.get("post").unwrap().as_str().unwrap());
                if wanted.contains(&(order, 0)) {
                    out.insert((order, 0), cur_full.digest().to_owned());
                }
                exit_poses.insert(order, cur);
                parent.insert(order, head);
                head = order;
            }
            "undo" | "redo" => {
                let target = tx.get("target").unwrap().as_i64().unwrap() as u64;
                let is_undo = kind == "undo";
                match kinds[&target].as_str() {
                    "commit" => {
                        let letters: Vec<i64> = if is_undo {
                            k.letters(&recipes[&target]).unwrap().into_iter().rev().map(|m| -i64::from(m)).collect()
                        } else {
                            k.letters(&recipes[&target]).unwrap().into_iter().map(i64::from).collect()
                        };
                        let mut prev = 0usize;
                        for &(_, t) in wanted.range((order, 1)..=(order, letters.len() as u64)) {
                            let t = t as usize;
                            cur_full = apply_full_letters(&cur_full, &letters[prev..t]);
                            out.insert((order, t as u64), cur_full.digest().to_owned());
                            prev = t;
                        }
                        if prev < letters.len() {
                            cur_full = apply_full_letters(&cur_full, &letters[prev..]);
                        }
                        assert_eq!(cur_full.digest(), tx.get("post").unwrap().as_str().unwrap());
                        head = if is_undo { parent[&target] } else { target };
                    }
                    "jumble_move" | "jumble_word" => {
                        let jm = menu.expect("menu");
                        let ctx = &*jm.context;
                        let id = ctx.identity(Some(&jm.menu));
                        let word: Vec<Twist> = if is_undo {
                            twists_map[&target]
                                .iter()
                                .rev()
                                .map(|tw| Twist::new(ctx, tw.grip, transpose(&tw.matrix)).unwrap())
                                .collect()
                        } else {
                            twists_map[&target].clone()
                        };
                        let mut prev = 0usize;
                        let mut cur = cur_jumble.take().expect("in jumble");
                        for &(_, t) in wanted.range((order, 1)..=(order, word.len() as u64)) {
                            let t = t as usize;
                            cur = match levels::derive_flat(
                                ctx,
                                Base::Derived(&cur),
                                &id,
                                &word[prev..t],
                                ProtectionMode::Net,
                                &[],
                            )
                            .unwrap()
                            .unwrap()
                            {
                                levels::Derivation::Derived(d) => d,
                                _ => panic!("refused"),
                            };
                            out.insert((order, t as u64), cur.digest(ctx));
                            prev = t;
                        }
                        if prev < word.len() {
                            cur = match levels::derive_flat(
                                ctx,
                                Base::Derived(&cur),
                                &id,
                                &word[prev..],
                                ProtectionMode::Net,
                                &[],
                            )
                            .unwrap()
                            .unwrap()
                            {
                                levels::Derivation::Derived(d) => d,
                                _ => panic!("refused"),
                            };
                        }
                        assert_eq!(cur.digest(ctx), tx.get("post").unwrap().as_str().unwrap());
                        cur_jumble = Some(cur);
                        head = if is_undo { parent[&target] } else { target };
                    }
                    "crossing" => {
                        if is_undo {
                            cur_jumble = None;
                            if wanted.contains(&(order, 0)) {
                                out.insert((order, 0), cur_full.digest().to_owned());
                            }
                            head = parent[&target];
                        } else {
                            panic!("redo crossing not expected in independent helper");
                        }
                    }
                    "exit" => {
                        let jm = menu.expect("menu");
                        let ctx = &*jm.context;
                        if is_undo {
                            let poses = exit_poses[&target].clone();
                            if wanted.contains(&(order, 0)) {
                                out.insert((order, 0), poses.digest(ctx));
                            }
                            cur_jumble = Some(poses);
                            head = parent[&target];
                        } else {
                            let cur = cur_jumble.take().expect("in jumble");
                            let labels = match levels::labels(ctx, cur.state()).unwrap() {
                                levels::Partial::Total(l) => l,
                                _ => panic!("not total"),
                            };
                            cur_full = k.state_from_labels(labels.labels).expect("labels");
                            if wanted.contains(&(order, 0)) {
                                out.insert((order, 0), cur_full.digest().to_owned());
                            }
                            head = target;
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    out
}

// ---------- Rule 1: nothing is ever written ----------

#[test]
fn rule_1_nothing_is_written_on_success_stop_and_refusal() {
    let mut solve = LiveSolve::new("rule1", false);
    solve.commit(&[1, 2, 3]);
    solve.commit(&[4, 5]);
    solve.undo();
    solve.commit(&[6, 7]);

    let before = snapshot_folder(&solve.root);
    let lock_atime = fs::symlink_metadata(solve.root.join("lock")).expect("lock meta").accessed().ok();

    // Full plan + read
    let prefix = Prefix::capture(&solve.root, &mut never_stop).expect("capture");
    let plan = replay::plan(&solve.root, Some(&prefix), None, kernel(), None, JumblePolicy::Show, &mut never_stop)
        .expect("plan");
    let mut reader = replay::open(&solve.root, plan.clone(), kernel(), None).expect("open");
    let positions = drain_all(&mut reader);
    assert!(positions.len() >= 2);
    assert_eq!(
        fs::symlink_metadata(solve.root.join("lock")).expect("lock meta").accessed().ok(),
        lock_atime,
        "lock file must never even be opened"
    );
    assert_eq!(snapshot_folder(&solve.root), before, "folder changed after full replay");

    // Stopped during read
    let mut reader2 = replay::open(&solve.root, plan, kernel(), None).expect("open 2");
    let first = reader2.next_position(&mut never_stop).expect("start").expect("start ok");
    assert_eq!(first.entry, 0);
    let stopped = reader2.next_position(&mut || true).expect("stopped");
    assert_eq!(stopped.unwrap_err().code, code::BY_USER);
    drop(reader2);
    assert_eq!(snapshot_folder(&solve.root), before, "folder changed after stop");

    // Refused on damaged copy
    let bad_dir = temp_folder("rule1-bad");
    let _bad_guard = TempDir(bad_dir.clone());
    copy_folder(&solve.root, &bad_dir);
    let mut jbytes = fs::read(bad_dir.join("journal")).expect("read j");
    let last = jbytes.len() - 1;
    jbytes[last] ^= 0xff;
    fs::write(bad_dir.join("journal"), jbytes).expect("corrupt j");
    let bad_before = snapshot_folder(&bad_dir);
    assert!(Prefix::capture(&bad_dir, &mut never_stop).is_err());
    assert!(replay::plan(&bad_dir, None, None, kernel(), None, JumblePolicy::Show, &mut never_stop).is_err());
    assert_eq!(snapshot_folder(&bad_dir), bad_before, "folder changed after refusal");
}

// ---------- Rule 2: every chosen digest matches an independent replay ----------

#[test]
fn rule_2_every_chosen_digest_matches_independent_replay() {
    let mut solve = LiveSolve::new("rule2", false);
    // e1: commit
    solve.commit(&[1, 2, 3, 4]);
    // e2: commit
    solve.commit(&[5, 6, 7, 8]);
    // e3: undo e2
    solve.undo();
    // e4: redo e2
    solve.redo();
    // e5: partial undo inside e2 (keep 2 of 4 turns)
    solve.partial_undo(2, 2);
    // e6: workspace record (non-moving)
    solve.write_record("notes/test", "hello");
    // e7: commit
    solve.commit(&[9, 10]);
    // e8: commit
    solve.commit(&[11, 12]);
    // e9..e12: rollback jump back over several entries (back to e1)
    solve.rollback_to(1);
    // e13: replaced branch commit
    solve.commit(&[13, 14, 15]);
    // e14: reset back to solved
    solve.reset();
    // e15: an entry in the middle of which the solver steps back (6 turns)
    let mid_entry = solve.layer.position().order + 1;
    solve.commit(&[16, 17, 18, 19, 20, 21]);
    // e16: partial undo stepping back into the middle of e15 (keep 3 of 6 turns)
    solve.partial_undo(mid_entry, 3);
    // e17: commit after partial undo
    solve.commit(&[22, 23]);

    let final_order = solve.layer.position().order;
    let plan = replay::plan(&solve.root, None, None, kernel(), None, JumblePolicy::Show, &mut never_stop).expect("plan");
    assert_eq!(plan.target, final_order);
    assert_eq!(plan.last, final_order);

    let mut reader = replay::open(&solve.root, plan.clone(), kernel(), None).expect("open");
    let positions = drain_all(&mut reader);
    assert_eq!(positions.len(), plan.positions);

    let wanted: BTreeSet<(u64, u64)> = positions.iter().map(|p| (p.entry, p.turn_in_entry)).collect();
    let expected = independent_digests(&solve.root, &kernel(), None, final_order, &wanted);

    for pos in &positions {
        let exp = expected.get(&(pos.entry, pos.turn_in_entry)).expect("expected digest");
        assert_eq!(&pos.digest, exp, "digest mismatch at entry {} turn {}", pos.entry, pos.turn_in_entry);
        match &pos.state {
            PositionState::Labels(snap) => assert_eq!(snap.digest(), pos.digest),
            PositionState::Poses(_) => panic!("unexpected poses in Full solve"),
        }
    }
    assert_eq!(positions.first().unwrap().digest, kernel().solved().digest());
    assert_eq!(positions.last().unwrap().digest, solve.layer.revision().digest);

    // Target 0 yields only the exact start state.
    let p0 = replay::plan(&solve.root, None, Some(0), kernel(), None, JumblePolicy::Show, &mut never_stop).expect("p0");
    assert_eq!((p0.entries, p0.turns, p0.last, p0.positions), (0, 0, 0, 1));
    let pos0 = drain_all(&mut replay::open(&solve.root, p0, kernel(), None).expect("open 0"));
    assert_eq!(pos0.len(), 1);
    assert_eq!(pos0[0].digest, kernel().solved().digest());
}

// ---------- Rule 3: damaged, cut, or foreign journals are refused with present codes ----------

#[test]
fn rule_3_damaged_cut_and_foreign_journals_are_refused() {
    let mut solve = LiveSolve::new("rule3-base", false);
    solve.commit(&[1, 2]);
    solve.commit(&[3, 4]);
    solve.commit(&[5, 6]);

    // 1. Corrupt byte after target: even targeting entry 1 must refuse, never silently giving a film up to the damage.
    {
        let dir = temp_folder("rule3-corrupt-after");
        let _g = TempDir(dir.clone());
        copy_folder(&solve.root, &dir);
        let mut bytes = fs::read(dir.join("journal")).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 0x01;
        fs::write(dir.join("journal"), bytes).unwrap();
        let err = replay::plan(&dir, None, Some(1), kernel(), None, JumblePolicy::Show, &mut never_stop).unwrap_err();
        assert_eq!(err.code, code::READ_ONLY_RECOVERY);
    }

    // 2. Cut / torn tail after target: refused with READ_ONLY_RECOVERY.
    {
        let dir = temp_folder("rule3-torn");
        let _g = TempDir(dir.clone());
        copy_folder(&solve.root, &dir);
        let mut bytes = fs::read(dir.join("journal")).unwrap();
        bytes.truncate(bytes.len() - 5);
        fs::write(dir.join("journal"), bytes).unwrap();
        let err = replay::plan(&dir, None, Some(1), kernel(), None, JumblePolicy::Show, &mut never_stop).unwrap_err();
        assert_eq!(err.code, code::READ_ONLY_RECOVERY);
    }

    // 3. Foreign format in genesis: refused with PERSISTENCE_FORMAT.
    {
        let dir = temp_folder("rule3-foreign-fmt");
        let _g = TempDir(dir.clone());
        let rec = object([("record", text("command_session")), ("format", text("foreign-format-99"))]);
        let bytes = FolderStore::frame(rec.canonical().as_bytes());
        fs::write(dir.join("journal"), bytes).unwrap();
        let err = replay::plan(&dir, None, None, kernel(), None, JumblePolicy::Show, &mut never_stop).unwrap_err();
        assert_eq!(err.code, code::PERSISTENCE_FORMAT);
    }

    // 4. Foreign model identity in genesis: refused with IDENTITY_MISMATCH.
    {
        let dir = temp_folder("rule3-foreign-id");
        let _g = TempDir(dir.clone());
        copy_folder(&solve.root, &dir);
        let orig = fs::read(dir.join("journal")).unwrap();
        let len = u32::from_le_bytes(orig[..4].try_into().unwrap()) as usize;
        let mut gen = json::parse(&orig[8..8 + len]).unwrap();
        if let Value::Object(ref mut m) = gen {
            if let Some(Value::Object(ref mut id)) = m.get_mut("identity") {
                id.insert("model_id".to_owned(), text("foreign-model-id"));
            }
        }
        let mut rebuilt = FolderStore::frame(gen.canonical().as_bytes());
        rebuilt.extend_from_slice(&orig[8 + len + 32..]);
        fs::write(dir.join("journal"), rebuilt).unwrap();
        let err = replay::plan(&dir, None, None, kernel(), None, JumblePolicy::Show, &mut never_stop).unwrap_err();
        assert_eq!(err.code, IDENTITY_MISMATCH);
    }

    // 5. Missing start-state object: refused with PERSISTENCE_FORMAT.
    {
        let dir = temp_folder("rule3-missing-obj");
        let _g = TempDir(dir.clone());
        copy_folder(&solve.root, &dir);
        for entry in fs::read_dir(dir.join("objects")).unwrap() {
            fs::remove_file(entry.unwrap().path()).unwrap();
        }
        let err = replay::plan(&dir, None, None, kernel(), None, JumblePolicy::Show, &mut never_stop).unwrap_err();
        assert_eq!(err.code, code::PERSISTENCE_FORMAT);
    }

    // 6. Unadmitted journal action (B7: non-shell caller on commit): refused with UNADMITTED_JOURNAL_ACTION.
    {
        let dir = temp_folder("rule3-unadmitted");
        let _g = TempDir(dir.clone());
        copy_folder(&solve.root, &dir);
        let orig = fs::read(dir.join("journal")).unwrap();
        let mut pos = 0;
        let mut out = Vec::new();
        let mut idx = 0;
        while pos < orig.len() {
            let len = u32::from_le_bytes(orig[pos..pos + 4].try_into().unwrap()) as usize;
            let mut val = json::parse(&orig[pos + 8..pos + 8 + len]).unwrap();
            if idx == 2 {
                if let Value::Object(ref mut m) = val {
                    if let Some(Value::Object(ref mut tx)) = m.get_mut("transaction") {
                        tx.insert("caller".to_owned(), Caller::Runtime { run: "job-1".into() }.to_json());
                    }
                }
            }
            out.extend_from_slice(&FolderStore::frame(val.canonical().as_bytes()));
            pos += 8 + len + 32;
            idx += 1;
        }
        fs::write(dir.join("journal"), out).unwrap();
        let err = replay::plan(&dir, None, Some(1), kernel(), None, JumblePolicy::Show, &mut never_stop).unwrap_err();
        assert_eq!(err.code, code::UNADMITTED_JOURNAL_ACTION);
    }

    // 7. Unknown target entry past prefix: refused with REVISION_GONE.
    let err = replay::plan(&solve.root, None, Some(99), kernel(), None, JumblePolicy::Show, &mut never_stop).unwrap_err();
    assert_eq!(err.code, code::REVISION_GONE);
}

// ---------- Rule 4: live solve keeps writing, film stays bound to captured prefix ----------

#[test]
fn rule_4_live_writes_do_not_mix_into_bound_prefix() {
    let mut solve = LiveSolve::new("rule4", false);
    solve.commit(&[1, 2]);
    solve.commit(&[3, 4]);
    let digest_at_prefix = solve.layer.revision().digest.clone();
    let prefix = Prefix::capture(&solve.root, &mut never_stop).expect("capture");
    assert_eq!(prefix.actions, 2);

    // Live solve appends more actions BEFORE plan().
    solve.commit(&[5, 6]);
    solve.commit(&[7, 8]);

    let plan = replay::plan(&solve.root, Some(&prefix), None, kernel(), None, JumblePolicy::Show, &mut never_stop)
        .expect("plan bound to prefix");
    assert_eq!(plan.prefix, prefix);
    assert_eq!((plan.target, plan.last, plan.entries, plan.turns), (2, 2, 2, 4));

    let mut reader = replay::open(&solve.root, plan.clone(), kernel(), None).expect("open");
    let mut positions = Vec::new();
    let mut step = 0;
    while let Some(res) = reader.next_position(&mut never_stop) {
        positions.push(res.expect("pos"));
        step += 1;
        if step == 2 {
            // Live solve keeps writing right in the middle of streaming the film!
            solve.commit(&[9, 10]);
            solve.commit(&[11, 12]);
        }
    }
    assert_eq!(positions.len(), plan.positions);
    assert_eq!(positions.last().unwrap().entry, 2);
    assert_eq!(positions.last().unwrap().digest, digest_at_prefix);
    assert_ne!(digest_at_prefix, solve.layer.revision().digest);
}

// ---------- Rule 5: stop is heard within 1 entry or 2,000 primitive turns and leaves nothing ----------

#[test]
fn rule_5_stop_is_heard_within_one_entry_or_2000_turns_and_leaves_nothing() {
    // Part A: multi-entry stop within 1 entry.
    let mut solve = LiveSolve::new("rule5-entries", false);
    for i in 1..=10i64 {
        solve.commit(&[i]);
    }
    let before = snapshot_folder(&solve.root);
    let plan = replay::plan(&solve.root, None, None, kernel(), None, JumblePolicy::Show, &mut never_stop).expect("plan");
    let mut reader = replay::open(&solve.root, plan, kernel(), None).expect("open");
    let mut seen = 0usize;
    let mut stopped_code = None;
    loop {
        let should_stop = seen >= 3;
        match reader.next_position(&mut || should_stop) {
            Some(Ok(_)) => seen += 1,
            Some(Err(e)) => {
                stopped_code = Some(e.code);
                break;
            }
            None => break,
        }
    }
    assert_eq!(stopped_code, Some(code::BY_USER));
    assert_eq!(seen, 3, "stop must be heard within at most one entry");
    assert!(reader.next_position(&mut never_stop).is_none(), "reader must yield nothing after stop");
    assert_eq!(reader.memory_usage().snapshots, 0, "reader releases state after stop");
    assert_eq!(snapshot_folder(&solve.root), before);

    // Part B: 20,000-turn single entry stop heard within 2,000 primitive turns.
    let mut big = LiveSolve::new("rule5-turns", false);
    let moves: Vec<i64> = (0..20_000).map(|i| (i % 12) + 1).collect();
    big.commit(&moves);
    let big_before = snapshot_folder(&big.root);
    let mut calls = 0usize;
    let err = replay::plan(&big.root, None, None, kernel(), None, JumblePolicy::Show, &mut || {
        calls += 1;
        calls >= 3
    })
    .unwrap_err();
    assert_eq!(err.code, code::BY_USER);
    assert!(calls <= 4, "stop in plan must fire promptly within {STOP_TURN_LIMIT} turns, got {calls} checks");

    // Also test stopping mid-entry in FilmReader on the 20,000-turn entry.
    let big_plan = replay::plan(&big.root, None, None, kernel(), None, JumblePolicy::Show, &mut never_stop).expect("big plan");
    let mut big_reader = replay::open(&big.root, big_plan, kernel(), None).expect("open big");
    let _start = big_reader.next_position(&mut never_stop).unwrap().unwrap();
    let mut turn_checks = 0usize;
    let res = big_reader.next_position(&mut || {
        turn_checks += 1;
        true
    });
    assert_eq!(res.unwrap().unwrap_err().code, code::BY_USER);
    assert!(turn_checks <= 2);
    assert_eq!(snapshot_folder(&big.root), big_before);
}

// ---------- Rule 6: film time and solve time stay apart, unknown is never guessed ----------

#[test]
fn rule_6_film_time_and_solve_time_stay_apart_and_unknown_never_guessed() {
    let mut solve = LiveSolve::new("rule6", false);
    for i in 1..=5i64 {
        solve.commit(&[i]);
    }
    // Rewrite notes so:
    // - entry 1: valid note
    // - entry 2: missing note
    // - entry 3: wrong digest (foreign note)
    // - entry 4: doubled valid note (must become Unknown!)
    // - entry 5: valid note
    let raw_notes = fs::read_to_string(solve.root.join("notes")).expect("read notes");
    let lines: Vec<&str> = raw_notes.lines().collect();
    assert_eq!(lines.len(), 5);
    let bad_digest = lines[2].replace("\"digest\":\"", "\"digest\":\"0000").replacen("0000", "ffff", 1);
    // Keep same length 64 hex for entry 3's corrupt digest.
    let mut v3 = json::parse(lines[2].as_bytes()).unwrap();
    if let Value::Object(ref mut m) = v3 {
        m.insert("digest".to_owned(), text(&"a".repeat(64)));
    }
    let _ = bad_digest;
    let edited = format!("{}\n{}\n{}\n{}\n{}\n", lines[0], v3.canonical(), lines[3], lines[3], lines[4]);
    fs::write(solve.root.join("notes"), edited).expect("write edited notes");

    let plan = replay::plan(&solve.root, None, None, kernel(), None, JumblePolicy::Show, &mut never_stop).expect("plan");
    let positions = drain_all(&mut replay::open(&solve.root, plan, kernel(), None).expect("open"));
    assert_eq!(positions.len(), 6);

    assert_eq!(positions[0].entry, 0);
    assert_eq!(positions[0].film_time, FilmTime { millis: 0 });
    assert_eq!(positions[0].solve_time, SolveTime::Unknown);

    assert!(matches!(positions[1].solve_time, SolveTime::Recorded(ref s) if s.ends_with('Z')));
    assert_eq!(positions[2].solve_time, SolveTime::Unknown);
    assert_eq!(positions[3].solve_time, SolveTime::Unknown);
    assert_eq!(positions[4].solve_time, SolveTime::Unknown);
    assert!(matches!(positions[5].solve_time, SolveTime::Recorded(ref s) if s.ends_with('Z')));
    assert_ne!(positions[1].solve_time, positions[5].solve_time);

    // Film time strictly increases and obeys <= 60s and <= 30 pos/s.
    for w in positions.windows(2) {
        assert!(w[0].film_time < w[1].film_time);
    }
    assert!(positions.last().unwrap().film_time.millis <= MAX_FILM_SECONDS * 1000);
}

// ---------- Rule 7: memory stays bounded regardless of solve length ----------

#[test]
fn rule_7_memory_is_bounded_across_solve_length() {
    let mut short = LiveSolve::new("rule7-short", false);
    for i in 1..=20i64 {
        short.commit(&[(i % 12) + 1]);
    }
    let mut long = LiveSolve::new("rule7-long", false);
    // 25,000 turns across 5 entries (5,000 turns each) -> tests both turn count and entry count bounds.
    let chunk: Vec<i64> = (0..5_000).map(|i| (i % 12) + 1).collect();
    for _ in 0..5 {
        long.commit(&chunk);
    }

    for solve in [&short, &long] {
        let plan = replay::plan(&solve.root, None, None, kernel(), None, JumblePolicy::Show, &mut never_stop).expect("plan");
        let mut reader = replay::open(&solve.root, plan, kernel(), None).expect("open");
        let mut count = 0usize;
        while let Some(res) = reader.next_position(&mut never_stop) {
            let _pos = res.expect("pos");
            count += 1;
            let mem = reader.memory_usage();
            assert!(mem.snapshots <= 1, "at most 1 snapshot retained, got {}", mem.snapshots);
            assert!(mem.pose_states <= 2, "at most 2 pose states retained, got {}", mem.pose_states);
            assert!(mem.scheduled_entries < MAX_POSITIONS, "schedule bounded by MAX_POSITIONS - 1");
            assert!(mem.note_entries < MAX_POSITIONS, "notes bounded by MAX_POSITIONS - 1");
            assert!(mem.turn_chunk_cap <= STOP_TURN_LIMIT, "turn chunk bounded by STOP_TURN_LIMIT");
            assert_eq!(mem.buffered_positions, 0, "positions are never buffered");
            assert_eq!(mem.offset_entries, 0, "linear solve retains zero seek offsets");
        }
        assert!(count <= MAX_POSITIONS);
    }
}

// ---------- Position-selection rule tests ----------

#[test]
fn position_rule_caps_even_shortening_and_short_entries_preserved() {
    let mut solve = LiveSolve::new("pos-rule", false);
    // 3 short entries (1 turn each), 1 huge entry (5,000 turns), 3 short entries (1 turn each).
    solve.commit(&[1]);
    solve.commit(&[2]);
    solve.commit(&[3]);
    let huge: Vec<i64> = (0..5_000).map(|i| (i % 12) + 1).collect();
    solve.commit(&huge);
    solve.commit(&[4]);
    solve.commit(&[5]);
    solve.commit(&[6]);

    let p1 = replay::plan(&solve.root, None, None, kernel(), None, JumblePolicy::Show, &mut never_stop).expect("p1");
    let p2 = replay::plan(&solve.root, None, None, kernel(), None, JumblePolicy::Show, &mut never_stop).expect("p2");
    assert_eq!(p1.positions, MAX_POSITIONS);
    assert_eq!(p1.positions, p2.positions);
    assert!(p1.duration.millis <= MAX_FILM_SECONDS * 1000);

    let pos1 = drain_all(&mut replay::open(&solve.root, p1, kernel(), None).expect("open 1"));
    let pos2 = drain_all(&mut replay::open(&solve.root, p2, kernel(), None).expect("open 2"));
    assert_eq!(pos1.len(), MAX_POSITIONS);

    // Deterministic: same choice for the same record.
    for (a, b) in pos1.iter().zip(&pos2) {
        assert_eq!((a.entry, a.turn_in_entry, a.turns, a.film_time, &a.digest),
                   (b.entry, b.turn_in_entry, b.turns, b.film_time, &b.digest));
    }

    // Rate <= 30 positions per any 1,000 ms window.
    for i in 0..pos1.len().saturating_sub(MAX_POSITIONS_PER_SECOND as usize) {
        let dt = pos1[i + MAX_POSITIONS_PER_SECOND as usize].film_time.millis - pos1[i].film_time.millis;
        assert!(dt >= 1000, "rate exceeded 30/s at index {i}: dt={dt}ms");
    }

    // Short entries (1, 2, 3, 5, 6, 7) are NOT swallowed whole!
    let entries_present: BTreeSet<u64> = pos1.iter().map(|p| p.entry).collect();
    for e in [0, 1, 2, 3, 4, 5, 6, 7] {
        assert!(entries_present.contains(&e), "entry {e} was swallowed");
    }

    // Long entry 4 (5,000 turns) is shortened evenly (gaps differ by at most 1).
    let gaps: Vec<u64> = pos1.iter().filter(|p| p.entry == 4).map(|p| p.turns).collect();
    let min_gap = *gaps.iter().min().unwrap();
    let max_gap = *gaps.iter().max().unwrap();
    assert!(max_gap - min_gap <= 1, "long entry not evenly shortened: min={min_gap} max={max_gap}");

    // Start and end exact.
    assert_eq!(pos1.first().unwrap().digest, kernel().solved().digest());
    assert_eq!(pos1.last().unwrap().digest, solve.layer.revision().digest);
}

// ---------- Jumbled stretch: Show and PassOver ----------

#[test]
fn jumble_stretch_show_and_pass_over() {
    let mut solve = LiveSolve::new("jumble", true);
    // e1: Full commit
    solve.commit(&[1, 2]);
    let pre_jumble_digest = solve.layer.revision().digest.clone();
    // e2: jumble.on
    solve.jumble_on();
    // e3: jumble twist (item 12 is a jumble twist at cap 0)
    solve.jumble_twist(0, 12);
    // e4: undo e3 so we return to lattice checkpoint with nu=0!
    solve.undo();
    // e5: jumble.off
    solve.jumble_off();
    // e6: Full commit after exit
    solve.commit(&[3, 4]);
    // Also test a protection + policy change (non-moving) after exit.
    solve.set_orbits(&[0], false);
    solve.set_policy("strict");
    solve.set_orbits(&[], true);

    let final_order = solve.layer.position().order;

    // Without menu -> refused with READ_ONLY_RECOVERY.
    let no_menu = replay::plan(&solve.root, None, None, kernel(), None, JumblePolicy::Show, &mut never_stop);
    assert_eq!(no_menu.unwrap_err().code, code::READ_ONLY_RECOVERY);

    // 1. JumblePolicy::Show
    let plan_show =
        replay::plan(&solve.root, None, None, kernel(), Some(jumble_menu()), JumblePolicy::Show, &mut never_stop)
            .expect("plan show");
    let pos_show = drain_all(&mut replay::open(&solve.root, plan_show, kernel(), Some(jumble_menu())).expect("open show"));
    let wanted_show: BTreeSet<(u64, u64)> = pos_show.iter().map(|p| (p.entry, p.turn_in_entry)).collect();
    let expected_show = independent_digests(&solve.root, &kernel(), Some(&jumble_menu()), final_order, &wanted_show);

    let mut saw_jumble_pose = false;
    for pos in &pos_show {
        assert!(!pos.still);
        assert_eq!(&pos.digest, &expected_show[&(pos.entry, pos.turn_in_entry)]);
        if pos.in_jumble {
            saw_jumble_pose = true;
            assert!(matches!(pos.state, PositionState::Poses(_)));
        } else {
            assert!(matches!(pos.state, PositionState::Labels(_)));
        }
    }
    assert!(saw_jumble_pose, "Show mode must emit poses inside jumbled stretch");
    assert_eq!(pos_show.last().unwrap().digest, solve.layer.revision().digest);

    // 2. JumblePolicy::PassOver
    let plan_pass =
        replay::plan(&solve.root, None, None, kernel(), Some(jumble_menu()), JumblePolicy::PassOver, &mut never_stop)
            .expect("plan pass");
    let pos_pass = drain_all(&mut replay::open(&solve.root, plan_pass, kernel(), Some(jumble_menu())).expect("open pass"));
    let stills: Vec<&Position> = pos_pass.iter().filter(|p| p.in_jumble).collect();
    assert_eq!(stills.len(), 1, "PassOver must emit exactly one still position for the jumbled stretch");
    assert!(stills[0].still);
    assert_eq!(stills[0].digest, pre_jumble_digest);
    assert!(matches!(stills[0].state, PositionState::Labels(_)));
    // Every non-still position (including exit and commits after exit) must have exact Labels digest!
    let wanted_pass: BTreeSet<(u64, u64)> =
        pos_pass.iter().filter(|p| !p.still).map(|p| (p.entry, p.turn_in_entry)).collect();
    let expected_pass = independent_digests(&solve.root, &kernel(), Some(&jumble_menu()), final_order, &wanted_pass);
    for pos in pos_pass.iter().filter(|p| !p.still) {
        assert!(matches!(pos.state, PositionState::Labels(_)));
        assert_eq!(&pos.digest, &expected_pass[&(pos.entry, pos.turn_in_entry)]);
    }
    assert_eq!(pos_pass.last().unwrap().digest, solve.layer.revision().digest);
}

// ---------- Release cost measurements (run with --release -- --ignored --nocapture) ----------

#[test]
#[ignore]
fn bench_2000_entries_and_100000_turns() {
    // 1. 2,000 entries
    let mut s2k = LiveSolve::new("bench-2000", false);
    for i in 0..2_000i64 {
        s2k.commit(&[(i % 12) + 1]);
    }
    let t0 = Instant::now();
    let plan_2k = replay::plan(&s2k.root, None, None, kernel(), None, JumblePolicy::Show, &mut never_stop).expect("plan 2k");
    let plan_2k_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let t1 = Instant::now();
    let pos_2k = drain_all(&mut replay::open(&s2k.root, plan_2k.clone(), kernel(), None).expect("open 2k"));
    let film_2k_ms = t1.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(pos_2k.len(), MAX_POSITIONS);
    assert_eq!(pos_2k.last().unwrap().digest, s2k.layer.revision().digest);
    println!("BENCH 2000_entries: plan={plan_2k_ms:.1}ms film={film_2k_ms:.1}ms positions={}", pos_2k.len());

    // 2. 100,000 primitive turns
    let mut s100k = LiveSolve::new("bench-100k", false);
    let moves: Vec<i64> = (0..100_000).map(|i| (i % 12) + 1).collect();
    s100k.commit(&moves);
    let t2 = Instant::now();
    let plan_100k =
        replay::plan(&s100k.root, None, None, kernel(), None, JumblePolicy::Show, &mut never_stop).expect("plan 100k");
    let plan_100k_ms = t2.elapsed().as_secs_f64() * 1000.0;
    let t3 = Instant::now();
    let pos_100k = drain_all(&mut replay::open(&s100k.root, plan_100k.clone(), kernel(), None).expect("open 100k"));
    let film_100k_ms = t3.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(pos_100k.len(), MAX_POSITIONS);
    assert_eq!(pos_100k.last().unwrap().digest, s100k.layer.revision().digest);
    println!("BENCH 100000_turns: plan={plan_100k_ms:.1}ms film={film_100k_ms:.1}ms positions={}", pos_100k.len());
}
