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

use c600_command::film::{film_inputs, FilmPlace};
use c600_command::layer::JUMBLE_ON_MODE;
use c600_command::replay::{
    self, FilmTime, JumbleMenu, JumblePolicy, Position, PositionState, Prefix, SolveTime, MAX_FILM_SECONDS,
    MAX_POSITIONS, MAX_POSITIONS_PER_SECOND, STOP_TURN_LIMIT,
};
use c600_command::{
    code, draft_args, identity_json, Caller, CommandLayer, Direction, Error, Fate, Genesis, HeadlessFrames,
    MemoryStore, Note, Provenance, Receipt, Secret, Shell, Stands, Status, Store, Table, Transaction, TransactionKind,
    CHECKPOINT_RESTORE_ROW, CHECKPOINT_SAVE_ROW, JUMBLE_OFF_ROW, JUMBLE_ON_ROW, JUMBLE_TWIST_ROW, JUMBLE_WORD_ROW,
    MARK_PREFIX, ONE_KEY_ROW, PARTIAL_UNDO_ROW, POLICY_ROW, RECORD_ROW, ROLLBACK_ROW, SCRAMBLE_ROW,
};
use c600_digest::{sha256, sha256_hex};
use c600_jumble::codes::PIECE_WOULD_MOVE;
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
    static MENU: OnceLock<JumbleMenu> = OnceLock::new();
    MENU.get_or_init(|| JumbleMenu { context: ctx(), menu: Arc::new(pinned_menu()) }).clone()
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
    /// The start and the actions as the live layer gave them, apart from the journal.
    genesis: Option<Genesis>,
    log: Vec<Transaction>,
}

impl FolderStore {
    fn new(root: PathBuf) -> Self {
        fs::create_dir_all(root.join("objects")).expect("objects dir");
        // Create an empty lock file to verify replay never touches it.
        fs::write(root.join("lock"), b"locked-by-live-solve\n").expect("lock file");
        Self { root, digests: BTreeMap::new(), write_notes: true, genesis: None, log: Vec::new() }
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
        self.genesis = Some(genesis.clone());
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
        self.log.push(tx.clone());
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
        Self::from_state(tag, with_menu, kernel().solved())
    }

    fn from_state(tag: &str, with_menu: bool, start: Snapshot) -> Self {
        let root = temp_folder(tag);
        let k = kernel();
        let store = FolderStore::new(root.clone());
        let mut layer = CommandLayer::new(
            k.clone(),
            Table::h08().with_drafts(),
            secret(),
            store,
            "s-replay",
            start,
            k.protected_set(&[]).expect("empty protected"),
        );
        layer.set_provenance(Box::new(AllowProvenance));
        layer.set_wall_clock(fixed_clock);
        if with_menu {
            layer.pin_menu(ctx(), pinned_menu()).expect("pin menu");
        }
        Self {
            _guard: TempDir(root.clone()),
            root,
            layer,
            shell: Shell::new(secret(), "shell"),
            frames: HeadlessFrames::new(),
        }
    }

    fn ok(&mut self, row: &str, args: Value) -> Receipt {
        let r = self.shell.invoke(&mut self.layer, row, args).expect("shell invoke");
        assert_eq!(r.status.code(), None, "{row}: {:?}", r.status);
        r
    }

    /// Whether the row was taken: a twist that is blocked, or an exit off the lattice, is refused and writes nothing.
    fn taken(&mut self, row: &str, args: Value) -> bool {
        let order = self.layer.position().order;
        let receipt = self.shell.invoke(&mut self.layer, row, args).expect("shell invoke");
        let taken = receipt.status.code().is_none();
        assert_eq!(self.layer.position().order, order + u64::from(taken), "{row}: {:?}", receipt.status);
        taken
    }

    fn commit(&mut self, moves: &[i64]) {
        self.commit_recipe(word_recipe(moves));
    }

    fn commit_recipe(&mut self, recipe: Value) {
        self.commit_draft(draft_args(&recipe));
    }

    /// Commits a scramble of `length` turns and gives the last of them.
    fn scramble(&mut self, length: i64) -> i64 {
        let args = [("seed", Value::Int(7)), ("length", Value::Int(length)), ("phase", text("Core"))];
        self.ok(SCRAMBLE_ROW, object(args));
        let last = *self.layer.current_draft().expect("the scramble").concat().last().expect("a turn");
        self.commit_draft(object([("draft", c600_command::solving::draft_ref())]));
        last
    }

    fn commit_draft(&mut self, args: Value) {
        let Status::Running(id) = self.ok("operation.preview", args).status else {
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

    fn desk_step(&mut self, row: &str, way: Direction) {
        let hint = self.layer.desk_hint(way).expect("a step of the desk");
        self.ok(row, object([("confirm", Value::Bool(true)), ("hint", hint.to_json())]));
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

    /// Goes to the step after the action `to`, on whatever line it is, where the program lets the solver.
    fn go(&mut self, to: u64) -> bool {
        self.taken("session.branch.select", object([("confirm", Value::Bool(true)), ("head", Value::Int(to as i64))]))
    }

    /// Opens a line at the step after the action `at`, where the program lets the solver.
    fn open_line(&mut self, at: u64, name: Option<&str>) -> bool {
        let at = ("at", Value::Int(at as i64));
        let args = match name {
            Some(name) => object([at, ("name", text(name))]),
            None => object([at]),
        };
        self.taken("session.branch.open", args)
    }

    fn mark(&mut self, name: &str) {
        let args = [("name", text(name)), ("revision", self.layer.revision().to_json())];
        self.ok(CHECKPOINT_SAVE_ROW, object(args));
    }

    fn return_to(&mut self, name: &str) {
        let mark = object([("record", text(&format!("{MARK_PREFIX}{name}"))), ("version", Value::Int(1))]);
        self.ok(CHECKPOINT_RESTORE_ROW, object([("checkpoint", mark), ("confirm", Value::Bool(true))]));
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
        assert!(self.try_jumble_twist(cap, index), "the twist is taken");
    }

    fn try_jumble_twist(&mut self, cap: u32, index: u64) -> bool {
        let rev = self.layer.revision().to_json();
        let binding = Binding {
            request: wire::menu_request(SET, ORDER, index),
            cap,
            operation: Operation::MenuDirect,
            menu: Some(MenuPin { set: SET.to_owned(), order: ORDER.to_owned() }),
        };
        let Value::Object(mut fields) = binding.to_json() else { panic!() };
        let cap_val = fields.remove("cap").unwrap();
        self.taken(JUMBLE_TWIST_ROW, object([("cap", cap_val), ("letter", Value::Object(fields)), ("revision", rev)]))
    }

    fn set_orbits(&mut self, orbits: &[i64], confirm: bool) {
        let mut args =
            BTreeMap::from([("orbits".to_owned(), Value::Array(orbits.iter().copied().map(Value::Int).collect()))]);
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
            object([
                ("record", text(name)),
                ("payload", text(payload)),
                ("provenance", text("{\"author\":\"own\"}\n")),
            ]),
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

/// The poses that a crossing at `head` enters with, for [`independent_digests`]: the words back to the nearest exit's own
/// poses, or to solved.
fn entered(
    k: &Kernel,
    jm: &JumbleMenu,
    head: u64,
    recipes: &BTreeMap<u64, Recipe>,
    parent: &BTreeMap<u64, u64>,
    exit_poses: &BTreeMap<u64, levels::Derived>,
) -> levels::Derived {
    let ctx = &*jm.context;
    let id = ctx.identity(Some(&jm.menu));
    let mut nodes = Vec::new();
    let mut n = head;
    while recipes.contains_key(&n) {
        nodes.push(n);
        n = parent[&n];
    }
    let mut word: Vec<Twist> = Vec::new();
    for node in nodes.into_iter().rev() {
        let letters = k.letters(&recipes[&node]).expect("letters");
        word.extend(letters.iter().map(|&l| levels::primitive(ctx, i64::from(l)).expect("prim")));
    }
    let made = if let Some(root) = exit_poses.get(&n) {
        if word.is_empty() {
            return root.clone();
        }
        levels::derive_flat(ctx, Base::Derived(root), &id, &word, ProtectionMode::Net, &[])
    } else {
        let solved = levels::Snapshot::solved(ctx, Some(Arc::clone(&jm.menu)));
        levels::derive(ctx, Base::Snapshot(&solved), &id, &word, ProtectionMode::Net, &[])
    };
    match made.unwrap().unwrap() {
        levels::Derivation::Derived(d) => d,
        _ => panic!("refused"),
    }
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
    let mut before_exit: BTreeMap<u64, Snapshot> = BTreeMap::new();
    let mut head: u64 = 0;
    // What stood at each head, and the two ends of each way between two steps, for a solve that has such ways.
    let action_kind = |frame: &Value| frame.get("transaction")?.get("kind")?.as_str().map(str::to_owned);
    let branches = frames.iter().any(|frame| action_kind(frame).as_deref() == Some("branch"));
    let mut stood = BTreeMap::from([(0, (cur_full.clone(), None))]);
    let mut ways: BTreeMap<u64, [u64; 2]> = BTreeMap::new();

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
                let derived = entered(k, jm, head, &recipes, &parent, &exit_poses);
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
                before_exit.insert(order, cur_full);
                cur_full = k.state_from_labels(labels.labels).expect("exit labels");
                assert_eq!(cur_full.digest(), tx.get("post").unwrap().as_str().unwrap());
                if wanted.contains(&(order, 0)) {
                    out.insert((order, 0), cur_full.digest().to_owned());
                }
                exit_poses.insert(order, cur);
                parent.insert(order, head);
                head = order;
            }
            "branch" => {
                let to = tx.get("revision").unwrap().get("head").unwrap().as_str().unwrap()[1..].parse().unwrap();
                ways.insert(order, [std::mem::replace(&mut head, to), to]);
                (cur_full, cur_jumble) = stood[&to].clone();
                if wanted.contains(&(order, 0)) {
                    out.insert((order, 0), tx.get("post").unwrap().as_str().unwrap().to_owned());
                }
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
                            let jm = menu.expect("menu");
                            let derived = entered(k, jm, head, &recipes, &parent, &exit_poses);
                            assert_eq!(derived.digest(&jm.context), tx.get("post").unwrap().as_str().unwrap());
                            if wanted.contains(&(order, 0)) {
                                out.insert((order, 0), derived.digest(&jm.context));
                            }
                            cur_jumble = Some(derived);
                            head = target;
                        }
                    }
                    "exit" => {
                        let jm = menu.expect("menu");
                        let ctx = &*jm.context;
                        if is_undo {
                            // With Jumble on the retained state is the one the episode was entered from.
                            cur_full = before_exit[&target].clone();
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
                    "branch" => {
                        head = ways[&target][usize::from(!is_undo)];
                        (cur_full, cur_jumble) = stood[&head].clone();
                        if wanted.contains(&(order, 0)) {
                            out.insert((order, 0), tx.get("post").unwrap().as_str().unwrap().to_owned());
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        if branches {
            let digest = cur_jumble.as_ref().map(|poses| poses.digest(&menu.expect("menu").context));
            assert_eq!(digest.as_deref().unwrap_or(cur_full.digest()), tx.get("post").unwrap().as_str().unwrap());
            stood.entry(head).or_insert_with(|| (cur_full.clone(), cur_jumble.clone()));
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
    let plan =
        replay::plan(&solve.root, None, None, kernel(), None, JumblePolicy::Show, &mut never_stop).expect("plan");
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

    // 2. A whole last frame with a wrong checksum is damage, not a torn tail: refused with READ_ONLY_RECOVERY.
    {
        let dir = temp_folder("rule3-torn");
        let _g = TempDir(dir.clone());
        copy_folder(&solve.root, &dir);
        let mut bytes = fs::read(dir.join("journal")).unwrap();
        *bytes.last_mut().unwrap() ^= 1;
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
    let err =
        replay::plan(&solve.root, None, Some(99), kernel(), None, JumblePolicy::Show, &mut never_stop).unwrap_err();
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
    let plan =
        replay::plan(&solve.root, None, None, kernel(), None, JumblePolicy::Show, &mut never_stop).expect("plan");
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
    let big_plan =
        replay::plan(&big.root, None, None, kernel(), None, JumblePolicy::Show, &mut never_stop).expect("big plan");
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

    let plan =
        replay::plan(&solve.root, None, None, kernel(), None, JumblePolicy::Show, &mut never_stop).expect("plan");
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
        let plan =
            replay::plan(&solve.root, None, None, kernel(), None, JumblePolicy::Show, &mut never_stop).expect("plan");
        let mut reader = replay::open(&solve.root, plan, kernel(), None).expect("open");
        let mut count = 0usize;
        while let Some(res) = reader.next_position(&mut never_stop) {
            let position = res.expect("pos");
            count += 1;
            let mem = reader.memory_usage();
            assert!(mem.snapshots <= 2, "the head's state and the one inside an entry, got {}", mem.snapshots);
            assert_eq!(mem.pose_states, 0, "no poses without Jumble");
            assert!(mem.scheduled_entries < MAX_POSITIONS, "schedule bounded by MAX_POSITIONS - 1");
            assert!(mem.note_entries < MAX_POSITIONS, "notes bounded by MAX_POSITIONS - 1");
            assert!(mem.turn_chunk_cap <= STOP_TURN_LIMIT, "turn chunk bounded by STOP_TURN_LIMIT");
            assert_eq!(mem.buffered_positions, 0, "positions are never buffered");
            assert!(mem.offset_entries as u64 <= position.entry.max(1), "one line for each entry read");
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
        assert_eq!(
            (a.entry, a.turn_in_entry, a.turns, a.film_time, &a.digest),
            (b.entry, b.turn_in_entry, b.turns, b.film_time, &b.digest)
        );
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
    let pos_show =
        drain_all(&mut replay::open(&solve.root, plan_show, kernel(), Some(jumble_menu())).expect("open show"));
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
    let pos_pass =
        drain_all(&mut replay::open(&solve.root, plan_pass, kernel(), Some(jumble_menu())).expect("open pass"));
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

// ---------- The film against the live layer ----------

/// The film of the whole solve, with every position inside a jumbled stretch.
fn film(root: &Path, menu: Option<JumbleMenu>) -> Vec<Position> {
    let plan = replay::plan(root, None, None, kernel(), menu.clone(), JumblePolicy::Show, &mut never_stop);
    let plan = plan.expect("the solve plans");
    let positions = drain_all(&mut replay::open(root, plan.clone(), kernel(), menu).expect("the film opens"));
    assert_eq!(positions.len(), plan.positions);
    positions
}

/// The digest of what a position shows, computed from the picture itself.
fn shown(position: &Position) -> String {
    match &position.state {
        PositionState::Labels(state) => {
            sha256_hex(&state.labels().iter().flat_map(|label| label.to_le_bytes()).collect::<Vec<u8>>())
        }
        PositionState::Poses(poses) => poses.digest(&ctx()),
    }
}

/// Whether the action moved the puzzle, by the layer's own transaction: its revision's state number went on.
fn moving(log: &[Transaction]) -> BTreeMap<u64, &Transaction> {
    let mut state = 0;
    let moved = log.iter().filter(|tx| std::mem::replace(&mut state, tx.revision.state) != tx.revision.state);
    moved.map(|tx| (tx.order, tx)).collect()
}

/// Every entry of a short solve is in the film, and stands where the live layer stood after it; every position in the
/// middle of a word is the independent replay's.
fn film_is_the_solve(solve: &LiveSolve) -> Vec<Position> {
    let menu = || Some(jumble_menu());
    let plan = replay::plan(&solve.root, None, None, kernel(), menu(), JumblePolicy::Show, &mut never_stop);
    let mut reader = replay::open(&solve.root, plan.expect("the solve plans"), kernel(), menu()).expect("it opens");
    let (mut positions, mut failed) = (Vec::new(), None);
    while let Some(given) = reader.next_position(&mut never_stop) {
        match given {
            Ok(position) => positions.push(position),
            Err(error) => failed = Some(error),
        }
    }
    let log = &solve.layer.store().log;
    // What was given is judged first: a wrong picture is worse than a film that breaks off.
    let wanted: BTreeSet<(u64, u64)> = positions.iter().map(|p| (p.entry, p.turn_in_entry)).collect();
    let end = log.last().map_or(0, |tx| tx.order);
    let expected = independent_digests(&solve.root, &kernel(), menu().as_ref(), end, &wanted);
    for position in &positions {
        let expected = &expected[&(position.entry, position.turn_in_entry)];
        assert_eq!(position.digest, *expected, "entry {} shows another state", position.entry);
    }
    assert_eq!(failed, None, "after {} positions", positions.len());
    let moved = moving(log);
    let mut last: BTreeMap<u64, &Position> = BTreeMap::new();
    for position in &positions {
        assert_eq!(shown(position), position.digest, "entry {}: the picture is not its digest's", position.entry);
        last.insert(position.entry, position);
    }
    assert_eq!(last.remove(&0).expect("the start").digest, log[0].pre);
    assert_eq!(last.keys().collect::<Vec<_>>(), moved.keys().collect::<Vec<_>>(), "each entry that moves is shown");
    for (order, position) in &last {
        let live = moved[order];
        assert_eq!(position.digest, live.post, "entry {order} is not where the solve stood");
        assert_eq!(position.in_jumble, live.revision.mode == JUMBLE_ON_MODE, "entry {order}");
    }
    positions
}

/// The reader's own poses belonged to the newest exit, whichever exit was undone.
#[test]
fn an_undone_exit_shows_its_own_poses() {
    let mut solve = LiveSolve::new("two-exits", true);
    solve.jumble_on();
    solve.jumble_twist(0, 1);
    solve.jumble_off(); // the first exit
    solve.commit(&[5]);
    solve.jumble_on();
    solve.jumble_twist(0, 2);
    solve.jumble_off(); // the second one
    for _ in 0..5 {
        solve.undo(); // the last of these takes back the first exit
    }
    film_is_the_solve(&solve);
}

/// The way back from `jumble.on` was lost once a later exit had been undone.
#[test]
fn jumble_on_again_after_an_undone_exit_finds_its_way_back() {
    let mut solve = LiveSolve::new("on-again", true);
    solve.jumble_on();
    solve.jumble_off();
    solve.commit(&[5]);
    solve.jumble_on();
    solve.jumble_off();
    solve.undo();
    solve.undo();
    solve.jumble_on();
    film_is_the_solve(&solve);
}

#[test]
fn three_episodes_are_undone_to_the_start_and_redone() {
    let mut solve = LiveSolve::new("three-episodes", true);
    for index in 1..=3 {
        solve.commit(&[index, 7]);
        solve.jumble_on();
        solve.jumble_twist(0, index as u64);
        solve.jumble_off();
    }
    let actions = solve.layer.position().order;
    (0..actions).for_each(|_| solve.undo());
    assert_eq!(solve.layer.revision().digest, kernel().solved().digest());
    (0..actions).for_each(|_| solve.redo());
    // From the redone exit, whose poses are the ones it was made with.
    solve.commit(&[9]);
    solve.jumble_on();
    film_is_the_solve(&solve);
}

/// Never: an exit that was undone cannot be made again. After a jumbling turn that was taken back, the exit shows by another
/// way that nothing is left in the jumbling group, and the redo, which goes without the two, by the retained turns.
#[test]
fn an_exit_after_an_undone_jumbling_turn_is_redone() {
    let mut solve = LiveSolve::new("exit-again", true);
    solve.commit(&[5]);
    solve.jumble_on();
    solve.jumble_twist(0, 12);
    solve.undo();
    solve.jumble_twist(0, 1);
    solve.jumble_off();
    solve.commit(&[6]);
    let end = solve.layer.revision().digest.clone();
    (0..5).for_each(|_| solve.undo());
    assert_eq!(solve.layer.revision().digest, kernel().solved().digest());
    (0..5).for_each(|_| solve.redo());
    assert_eq!(solve.layer.revision().digest, end);
    film_is_the_solve(&solve);
    let store = solve.layer.store();
    let (genesis, log) = (store.genesis.clone().expect("a start"), store.log.clone());
    assert_eq!((program_says(&genesis, &log), film_says(&genesis, &log)), (None, None));
}

/// A mark moves nothing and has no place in the film. A return to one is its turns, with Jumble off and on, also when it
/// is undone and redone.
#[test]
fn a_return_to_a_mark_is_in_the_film() {
    let mut solve = LiveSolve::new("returns", true);
    solve.commit(&[3, 5]);
    solve.mark("off");
    solve.commit(&[7, 9]);
    solve.return_to("off");
    solve.undo();
    solve.redo();
    solve.commit(&[11]);
    solve.return_to("off");
    solve.jumble_on();
    solve.jumble_twist(0, 1);
    solve.mark("on");
    solve.jumble_twist(0, 2);
    solve.return_to("on");
    solve.undo();
    solve.redo();
    solve.jumble_off();
    film_is_the_solve(&solve);
}

/// Never: a solve with a plan has no film. The reader keeps no facts of the orbits, and judges an edit, a take-over, Next
/// and the steps back through them as the solve did, also where an orbit is finished, in another solve and after Jumble.
#[test]
fn a_plan_that_is_taken_over_and_next_are_judged_in_the_film_as_in_the_solve() {
    let mut solve = LiveSolve::new("plan", true);
    let places = |orbit: i32| -> Vec<i64> {
        let of = &ctx().model.orbit_id;
        (0..of.len()).filter(|&place| i32::from(of[place]) == orbit).map(|place| place as i64).collect()
    };
    let version = |solve: &LiveSolve, name: &str| solve.layer.records()[name].version as i64;
    let named =
        |solve: &LiveSolve, name: &str| object([("record", text(name)), ("version", Value::Int(version(solve, name)))]);
    let edit = |set: &str, orbit: Option<i64>, to: Value| {
        let mut fields = BTreeMap::from([("set".to_owned(), text(set)), ("to".to_owned(), to)]);
        fields.extend(orbit.map(|orbit| ("orbit".to_owned(), Value::Int(orbit))));
        Value::Object(fields)
    };
    let numbers = |list: &[i64]| Value::Array(list.iter().copied().map(Value::Int).collect());
    let plan = |solve: &mut LiveSolve, orbits: &[i64]| {
        let pair = |orbit: i64| numbers(&places(orbit as i32)[..2]);
        let buffers = orbits.iter().map(|&orbit| edit("buffers", Some(orbit), pair(orbit)));
        let edits = [edit("order", None, numbers(orbits))].into_iter().chain(buffers).collect();
        solve.ok("solve.plan.set", object([("plan", Value::Array(edits))]));
    };
    let take = |solve: &mut LiveSolve, orbit: i64, confirm: bool| {
        let name = format!("plan/{}", solve.layer.completion().solve);
        let fields = [("buffers", Value::Bool(true)), ("orbit", Value::Int(orbit)), ("tool", Value::Bool(false))];
        let Value::Object(mut args) = object(fields) else { panic!() };
        args.insert("plan".to_owned(), named(solve, &name));
        args.extend(confirm.then(|| ("confirm".to_owned(), Value::Bool(true))));
        solve.ok("solve.plan.take", Value::Object(args));
    };
    let keep = |solve: &mut LiveSolve, orbit: i32| {
        let own = places(orbit);
        solve.ok("target.next.set", object([("destination", Value::Int(own[3])), ("piece", Value::Int(own[2]))]));
    };
    let bookmark = |solve: &LiveSolve| object([("bookmark", named(solve, "solving/next"))]);
    solve.commit(&[1]);
    plan(&mut solve, &[4, 7]);
    take(&mut solve, 4, false);
    keep(&mut solve, 7);
    solve.commit(&[2, 3]);
    let args = bookmark(&solve);
    solve.ok("target.next.activate", args);
    solve.commit(&[5]);
    solve.desk_step("desk.undo", Direction::Undo);
    solve.desk_step("desk.redo", Direction::Redo);
    solve.undo();
    // Every orbit but the last one named is finished again.
    for _ in 0..2 {
        solve.undo();
    }
    solve.redo();
    solve.scramble(5);
    plan(&mut solve, &[7]);
    take(&mut solve, 7, false);
    keep(&mut solve, 4);
    let args = bookmark(&solve);
    solve.ok("target.next.clear", args);
    solve.jumble_on();
    plan(&mut solve, &[4]);
    solve.jumble_off();
    solve.commit(&[9]);
    take(&mut solve, 4, true);
    film_is_the_solve(&solve);
    // The orbit that is next is told by the state at its own place: the first of the order is finished there.
    let mut solve = LiveSolve::new("plan-finished", false);
    let star = |orbit: i64| {
        let fields =
            [("kind", text("star")), ("node", Value::Int(1)), ("orbit", Value::Int(orbit)), ("sign", Value::Int(1))];
        Value::Array(vec![object(fields)])
    };
    solve.commit_recipe(star(7));
    plan(&mut solve, &[4, 7]);
    take(&mut solve, 7, false);
    solve.commit_recipe(star(4));
    take(&mut solve, 4, true);
    film_is_the_solve(&solve);
}

#[test]
fn a_record_skips_a_different_solve_then_follows_the_return_to_a_mark() {
    let mut solve = LiveSolve::new("record-stretches", true);
    solve.scramble(7);
    let start = solve.layer.completion().solve;
    solve.commit(&[3, 5]);
    solve.mark("here");
    let left = solve.layer.position().order;
    solve.reset();
    solve.commit(&[7, 9]);
    solve.undo();
    solve.undo();
    assert_eq!(solve.layer.completion().solve, start);
    let resumed = solve.layer.position().order;
    solve.commit(&[4, 6, 8]);
    solve.return_to("here");
    solve.undo();
    solve.redo();
    solve.jumble_on();
    solve.mark("jumbled");
    solve.jumble_twist(0, 1);
    solve.jumble_twist(0, 2);
    solve.return_to("jumbled");
    solve.undo();
    solve.redo();
    // To a step of this solve where Jumble is off, and back to one where it is on.
    let jumbled = solve.layer.position().order - 1;
    solve.jumble_twist(0, 1);
    assert!(solve.go(left));
    solve.undo();
    solve.redo();
    assert!(solve.go(jumbled - 1));

    let expected = film_is_the_solve(&solve);
    let opening = expected.iter().rposition(|p| p.entry == start).unwrap();
    let own = expected[opening..].iter().filter(|p| p.entry <= left || p.entry > resumed);
    let store = solve.layer.store();
    let history = c600_command::History {
        genesis: store.genesis.clone().unwrap(),
        epochs: vec![1],
        transactions: store.log.clone(),
        damaged: None,
    };
    let mut seen = Vec::new();
    let capture = |place: FilmPlace, state| {
        let digest = match state {
            PositionState::Labels(s) => s.digest().to_owned(),
            PositionState::Poses(s) => s.digest(&ctx()),
        };
        seen.push((place.entry, digest));
        Ok(false)
    };
    let inputs = film_inputs(&solve.layer, history);
    let plan = inputs.plan(start, BTreeSet::new(), &mut never_stop, |order| order).unwrap();
    assert!(plan.every_turn);
    inputs.states(&plan.places, &mut never_stop, capture, |order| order).unwrap();
    assert_eq!(seen, own.map(|p| (p.entry, p.digest.clone())).collect::<Vec<_>>());
}

/// The solve after each of its actions, as the layer told it at the time.
struct Followed {
    solve: LiveSolve,
    present: Vec<u64>,
}

impl Followed {
    /// Does something that changes the present solve with its last action, if at all.
    fn does(&mut self, what: impl FnOnce(&mut LiveSolve)) {
        what(&mut self.solve);
        let before = self.present.last().copied().unwrap_or(0);
        self.present.resize(self.solve.layer.position().order as usize, before);
        *self.present.last_mut().unwrap() = self.solve.layer.completion().solve;
    }
}

/// With Jumble off a record is turned on bare labels, and the steps of a solve are told without playing any. Every place
/// of every solve must be the state that the solve had, whatever was undone, repeated or begun again in between.
#[test]
fn a_record_with_jumble_off_has_every_state_of_its_solve() {
    let mut f = Followed { solve: LiveSolve::new("bare-labels", false), present: Vec::new() };
    f.does(|s| s.commit(&[3, 5, 8]));
    f.does(|s| {
        s.scramble(6);
    });
    f.does(|s| s.commit(&[9, -14, 300, 7]));
    let entry = f.solve.layer.position().order;
    f.does(|s| s.partial_undo(entry, 2));
    f.does(|s| s.mark("here"));
    f.does(|s| s.commit(&[21, 22]));
    f.does(|s| s.write_record("notes/walk", "a step of the desk"));
    f.does(|s| s.return_to("here"));
    f.does(LiveSolve::undo);
    f.does(LiveSolve::redo);
    f.does(LiveSolve::reset);
    f.does(|s| s.commit(&[1_200, 11]));
    f.does(LiveSolve::undo);
    f.does(LiveSolve::undo);
    f.does(|s| s.commit(&[-31, 32, 33]));
    f.does(|s| s.rollback_to(entry));
    f.does(LiveSolve::redo);
    f.does(|s| {
        s.scramble(4);
    });
    f.does(LiveSolve::undo);
    f.does(LiveSolve::redo);
    f.does(|s| s.commit(&[40, 41]));
    f.does(LiveSolve::undo);
    // To another step of this solve and back again, and a line that is opened there.
    let scrambled = f.solve.layer.completion().solve;
    f.does(|s| s.commit(&[50, 51, 52]));
    let far = f.solve.layer.position().order;
    f.does(|s| s.partial_undo(far, 1));
    f.does(|s| s.commit(&[53]));
    f.does(|s| assert!(s.go(far)));
    f.does(|s| s.commit(&[54, 55]));
    f.does(LiveSolve::undo);
    f.does(LiveSolve::undo);
    f.does(LiveSolve::redo);
    f.does(|s| assert!(s.open_line(scrambled, Some("another way"))));
    f.does(|s| s.commit(&[56, 57]));
    f.does(|s| assert!(s.go(far)));
    f.does(LiveSolve::undo);

    let Followed { solve, present } = f;
    let store = solve.layer.store();
    let history = |log: Vec<Transaction>| c600_command::History {
        genesis: store.genesis.clone().unwrap(),
        epochs: vec![1],
        transactions: log,
        damaged: None,
    };
    let inputs = film_inputs(&solve.layer, history(store.log.clone()));
    let solves: BTreeSet<u64> = present.iter().copied().chain([0]).collect();
    assert_eq!(solves.len(), 4, "the start, two scrambles and a reset: {present:?}");
    for of in solves {
        let inside = |order: usize| if order == 0 { of == 0 } else { present[order - 1] == of };
        let kind = |tx: &Transaction| store.log[tx.steps_over().unwrap_or(tx.order) as usize - 1].kind;
        let moving = |tx: &Transaction| matches!(kind(tx), TransactionKind::Commit | TransactionKind::Branch);
        let moved =
            store.log.iter().filter(|tx| moving(tx) && inside(tx.order as usize - 1) && inside(tx.order as usize));
        let steps: Vec<u64> = moved.map(|tx| tx.order).collect();
        let plan = inputs.plan(of, BTreeSet::new(), &mut never_stop, |order| order).unwrap();
        assert_eq!((&plan.steps, plan.every_turn), (&steps, true), "solve {of}");

        // The whole action has the number of its last turn, and a move to another step has none.
        let inner = |entry: u64| plan.places.iter().filter(|p| p.entry == entry && !p.is_after()).count() as u64;
        let went = |entry: u64| kind(&store.log[entry as usize - 1]) == TransactionKind::Branch;
        let number = |p: &FilmPlace| match p.is_after() {
            true if went(p.entry) => (p.entry, 0),
            true => (p.entry, inner(p.entry) + 1),
            false => (p.entry, p.turns as u64),
        };
        let last = *plan.places.last().unwrap();
        let tape = inputs.tape(last.entry, &mut never_stop).unwrap();
        let moments: Vec<usize> = plan.places.iter().map(|&place| tape.turn_at(place)).collect();
        let opening = tape.written(moments[0]).unwrap().to_owned();
        let wanted: Vec<(u64, u64)> = plan.places[1..].iter().map(number).collect();
        let end = store.log.len() as u64;
        let replayed = independent_digests(&solve.root, &kernel(), None, end, &wanted.iter().copied().collect());
        let expected: Vec<(u64, String)> =
            [(of, opening)].into_iter().chain(wanted.iter().map(|key| (key.0, replayed[key].clone()))).collect();
        let mut seen = Vec::new();
        let states = |inputs: &c600_command::film::FilmInputs, seen: &mut Vec<(u64, String)>| {
            let emit = |place: FilmPlace, state| {
                let PositionState::Labels(state) = state else { panic!("poses") };
                seen.push((place.entry, state.digest().to_owned()));
                Ok(false)
            };
            inputs.states(&plan.places, &mut never_stop, emit, |order| order)
        };
        states(&inputs, &mut seen).unwrap();
        assert_eq!(seen, expected, "solve {of}");
        // The tape has each place where its turns end, and a digest to compare where an action ends.
        assert!(moments.is_sorted_by(|a, b| a < b), "{moments:?}");
        for (place, (moment, (_, digest))) in plan.places.iter().zip(moments.iter().zip(&expected)) {
            let mut labels = tape.start().to_vec();
            tape.turn(&mut labels, 0, *moment, &mut never_stop).unwrap();
            assert_eq!(kernel().state_from_labels(labels).unwrap().digest(), digest);
            // Back from the end it is the same state.
            let end = tape.turn_at(FilmPlace::after(last.entry));
            let mut labels = tape.start().to_vec();
            tape.turn(&mut labels, 0, end, &mut never_stop).unwrap();
            tape.turn(&mut labels, end, *moment, &mut never_stop).unwrap();
            assert_eq!(kernel().state_from_labels(labels).unwrap().digest(), digest);
            assert_eq!(tape.written(*moment), place.is_after().then_some(digest.as_str()), "{place:?}");
            assert_eq!(tape.whole_from(*moment), tape.turn_at(FilmPlace::after(place.entry)), "{place:?}");
        }
        assert!(tape.turn(&mut tape.start().to_vec(), 0, moments[moments.len() - 1], &mut || true).is_none());
        // A journal whose word is another one has no state to show from there on.
        let mut log = store.log.clone();
        log[0].recipe = word_recipe(&[3, 5, 9]);
        let (wrong, mut shown) = (film_inputs(&solve.layer, history(log)), Vec::new());
        let end = states(&wrong, &mut shown);
        assert!(end.is_err() && shown.iter().all(|one| seen.contains(one)), "solve {of}: {end:?}, {shown:?}");
    }
    // An action that came after the film was asked for is not in it.
    let later = film_inputs(&solve.layer, history([&store.log[..], &store.log[..1]].concat()));
    let (end, mut never) = (store.log.len() as u64, never_stop);
    assert!(later.tape(end, &mut never).is_some() && later.tape(end + 1, &mut never).is_none());
}

/// A journal in which a commit calls itself a return, and one whose return was not confirmed, have no film.
#[test]
fn a_return_that_no_mark_leads_to_has_no_film() {
    let mut solve = LiveSolve::new("forged-return", false);
    solve.mark("start");
    solve.commit(&[3, 5]);
    solve.return_to("start");
    // The genesis, the mark, the commit and the return.
    for (frame, field, value) in [(2, "row", text(CHECKPOINT_RESTORE_ROW)), (3, "confirm", Value::Bool(false))] {
        let journal = fs::read(solve.root.join("journal")).unwrap();
        let (mut out, mut at, mut frames) = (Vec::new(), 0, 0);
        while at < journal.len() {
            let len = u32::from_le_bytes(journal[at..at + 4].try_into().unwrap()) as usize;
            let mut read = json::parse(&journal[at + 8..at + 8 + len]).unwrap();
            if let Value::Object(read) = &mut read {
                if let Some(Value::Object(tx)) = read.get_mut("transaction").filter(|_| frames == frame) {
                    assert_ne!(tx.insert(field.to_owned(), value.clone()), Some(value.clone()));
                    tx.insert("confirm".to_owned(), Value::Bool(field == "row"));
                }
            }
            out.extend_from_slice(&FolderStore::frame(read.canonical().as_bytes()));
            (at, frames) = (at + 8 + len + 32, frames + 1);
        }
        let folder = temp_folder("forged-return-journal");
        let _guard = TempDir(folder.clone());
        copy_folder(&solve.root, &folder);
        fs::write(folder.join("journal"), out).unwrap();
        let film = replay::plan(&folder, None, None, kernel(), None, JumblePolicy::Show, &mut never_stop);
        assert_eq!(film.unwrap_err().code, code::UNADMITTED_JOURNAL_ACTION, "{field}");
    }
    film(&solve.root, None);
}

/// More exits than the reader keeps the poses of: it plays the older ones again, from the journal.
#[test]
fn a_long_row_of_exits_is_undone_and_redone() {
    let mut solve = LiveSolve::new("many-exits", true);
    for index in 0..12 {
        solve.jumble_on();
        // A jumble item that was taken back stays part of the way to the exit.
        solve.jumble_twist(0, 12 + index);
        solve.undo();
        solve.jumble_twist(0, 1 + index % 11);
        solve.jumble_off();
    }
    solve.rollback_to(0);
    solve.rollback_to(12 * 5);
    solve.undo();
    solve.jumble_off();
    solve.jumble_on();
    film_is_the_solve(&solve);
}

/// A solve that began at a state from elsewhere has no word from solved, so nothing but its own turns moves it.
#[test]
fn a_solve_from_another_state_starts_its_film_there() {
    let start = {
        let mut other = LiveSolve::new("elsewhere", false);
        other.commit(&[3, 700, 41]);
        other.layer.snapshot().clone()
    };
    let mut solve = LiveSolve::from_state("from-elsewhere", true, start.clone());
    solve.commit(&[5, 6]);
    solve.undo();
    let revision = solve.layer.revision().to_json();
    assert!(!solve.taken(JUMBLE_ON_ROW, object([("revision", revision)])), "no witness leads to these labels");
    solve.redo();
    let positions = film_is_the_solve(&solve);
    assert_eq!(positions[0].digest, start.digest());
}

/// A walk of the solver's own: both kinds of turn, Jumble on and off, undo, redo, a partial undo, a jump, a reset, a way to
/// a step of any line, a line that is opened, and a record, which is no step of the moves.
struct Wanderer {
    solve: LiveSolve,
    seed: u64,
    undo: Vec<u64>,
    redo: Vec<u64>,
}

impl Wanderer {
    /// A number below `n` (xorshift, so that a seed names its walk).
    fn below(&mut self, n: u64) -> u64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        self.seed % n
    }

    fn made(&mut self) {
        self.undo.push(self.solve.layer.position().order);
        self.redo.clear();
    }

    fn jump(&mut self) {
        let (undo, redo) = (self.undo.len(), self.redo.len());
        let at = self.below((undo + redo + 1) as u64) as usize;
        if at == undo {
            return;
        }
        let target =
            if at < undo { at.checked_sub(1).map_or(0, |i| self.undo[i]) } else { self.redo[redo - (at - undo)] };
        self.solve.rollback_to(target);
        while self.undo.len() > at {
            self.redo.push(self.undo.pop().unwrap());
        }
        while self.undo.len() < at {
            self.undo.push(self.redo.pop().unwrap());
        }
    }

    fn step(&mut self) {
        let jumble = self.solve.layer.jumbled().is_some();
        match self.below(112) {
            0..=29 if !jumble => {
                let word: Vec<i64> = (0..1 + self.below(3)).map(|_| 1 + self.below(1_200) as i64).collect();
                self.solve.commit(&word);
                self.made();
            }
            30..=47 if !jumble => {
                self.solve.jumble_on();
                self.made();
            }
            48..=54 if !jumble => {
                if let Some((entry, applied)) = self.solve.layer.head_entry().filter(|(_, applied)| *applied > 1) {
                    let keep = 1 + self.below(applied as u64 - 1);
                    let part = [("entry", Value::Int(entry as i64)), ("move", Value::Int(keep as i64))];
                    // A reset, to which a way can lead, is undone as a whole only.
                    if self.solve.taken(PARTIAL_UNDO_ROW, object(part)) {
                        self.made();
                    }
                }
            }
            0..=37 if jumble => {
                // Four of five are lattice items, or the walk would hardly ever get out again.
                let index = if self.below(5) == 0 { 12 + self.below(48) } else { 1 + self.below(11) };
                let cap = self.below(3) as u32;
                if self.solve.try_jumble_twist(cap, index) {
                    self.made();
                }
            }
            38..=54 if jumble => {
                let revision = self.solve.layer.revision().to_json();
                if self.solve.taken(JUMBLE_OFF_ROW, object([("revision", revision)])) {
                    self.made();
                }
            }
            55..=77 if !self.undo.is_empty() => {
                self.solve.undo();
                self.redo.push(self.undo.pop().unwrap());
            }
            78..=89 if !self.redo.is_empty() => {
                self.solve.redo();
                self.undo.push(self.redo.pop().unwrap());
            }
            90..=94 => self.jump(),
            // Back to solved: a word, a menu word with Jumble on, or a record where the puzzle is solved.
            95..=96 => {
                self.solve.reset();
                self.made();
            }
            97..=99 => {
                // A step of the desk, which leaves the moves as they are, with their redo.
                self.solve.write_record("notes/walk", &format!("{}", self.seed));
            }
            100..=108 => {
                let to = self.below(self.solve.layer.position().order + 1);
                if self.solve.go(to) {
                    self.made();
                }
            }
            109..=111 => {
                let at = self.solve.layer.completion().solve.max(self.below(self.solve.layer.position().order + 1));
                let name = (self.below(2) == 0).then_some("another way");
                if self.solve.open_line(at, name) {
                    self.made();
                }
            }
            _ => {}
        }
        let moves = self.solve.layer.position().moves;
        assert_eq!((moves.undo, moves.redo), (self.undo.len() as u64, self.redo.len() as u64), "the walk's own stacks");
    }
}

#[test]
fn a_random_walk_is_the_live_solve_at_every_entry() {
    let (mut exits, mut entered, mut jumps, mut resets, mut ways) = (0, 0, 0, 0, 0);
    for seed in [0x9e37_79b9_7f4a_7c15, 0x1234_5678_9abc_def1, 0x0bad_cafe_dead_beef] {
        let solve = LiveSolve::new("walk", true);
        let mut walk = Wanderer { solve, seed, undo: Vec::new(), redo: Vec::new() };
        (0..230).for_each(|_| walk.step());
        film_is_the_solve(&walk.solve);
        let log = &walk.solve.layer.store().log;
        exits += log.iter().filter(|tx| tx.kind == TransactionKind::Exit).count();
        entered += log.iter().filter(|tx| tx.kind == TransactionKind::Crossing).count();
        jumps += log.iter().filter(|tx| tx.row == ROLLBACK_ROW).count();
        resets += log.iter().filter(|tx| tx.row == "session.reset" && tx.kind != TransactionKind::Record).count();
        ways += log.iter().filter(|tx| tx.kind == TransactionKind::Branch).count();
    }
    let met = (exits, entered, jumps, resets, ways);
    let enough = exits >= 10 && entered >= 15 && jumps >= 20 && resets >= 4 && ways >= 20;
    assert!(enough, "the walks met too little: {met:?}");
}

// ---------- The journal between the plan and the reading ----------

#[test]
fn a_journal_that_was_replaced_after_the_plan_gives_none_of_its_own_positions() {
    // Longer than a reader's buffer by far.
    let solve_with = |tag: &str, letters: std::ops::Range<i64>| {
        let mut solve = LiveSolve::new(tag, false);
        (1..=10).chain(letters).for_each(|letter| solve.commit(&[letter]));
        solve
    };
    let (planned, other) = (solve_with("replaced", 11..41), solve_with("replacing", 111..151));
    let expected: Vec<String> = film(&planned.root, None).into_iter().map(|position| position.digest).collect();
    let journal = |solve: &LiveSolve| fs::read(solve.root.join("journal")).expect("the journal");
    let (whole, anew) = (journal(&planned), journal(&other));
    // Cut back to the tenth entry and gone on otherwise: every frame is whole, and every entry reaches its digest.
    let mut cut_back = whole[..frame_offsets(&whole)[11]].to_vec();
    cut_back.extend_from_slice(&anew[frame_offsets(&anew)[11]..]);
    let plan =
        replay::plan(&planned.root, None, None, kernel(), None, JumblePolicy::Show, &mut never_stop).expect("plan");
    for given_before in [0, 5, 11, 20] {
        let dir = temp_folder("replaced-copy");
        let _guard = TempDir(dir.clone());
        copy_folder(&planned.root, &dir);
        let mut reader = replay::open(&dir, plan.clone(), kernel(), None).expect("the film opens");
        let mut given = Vec::new();
        for _ in 0..given_before {
            given.push(reader.next_position(&mut never_stop).expect("a position").expect("of the plan"));
        }
        // The program writes in place, so the reader's own handle sees the new bytes.
        fs::write(dir.join("journal"), &cut_back).expect("replace the journal");
        let refused = loop {
            match reader.next_position(&mut never_stop) {
                Some(Ok(position)) => given.push(position),
                Some(Err(error)) => break Some(error.code),
                None => break None,
            }
        };
        for (position, expected) in given.iter().zip(&expected) {
            assert_eq!(position.digest, *expected, "entry {} is another solve's", position.entry);
        }
        assert_eq!(refused, Some(code::READ_ONLY_RECOVERY), "after {} positions", given.len());
        assert!(given.len() < plan.positions);
    }
}

/// The film reads an entry again when it is undone; by then it may be another one, though its frame is whole.
#[test]
fn an_entry_that_changes_after_it_was_read_is_not_undone_as_another() {
    let mut solve = LiveSolve::new("changed", false);
    (11..15).for_each(|letter| solve.commit(&[letter]));
    (0..4).for_each(|_| solve.undo());
    let expected: Vec<String> = film(&solve.root, None).into_iter().map(|position| position.digest).collect();
    let plan =
        replay::plan(&solve.root, None, None, kernel(), None, JumblePolicy::Show, &mut never_stop).expect("plan");
    let mut reader = replay::open(&solve.root, plan, kernel(), None).expect("the film opens");
    let mut given: Vec<String> =
        (0..5).map(|_| reader.next_position(&mut never_stop).unwrap().unwrap().digest).collect();
    // The second entry turns another cap now; the frame keeps its length and gets its own checksum.
    let path = solve.root.join("journal");
    let mut bytes = fs::read(&path).expect("the journal");
    let offsets = frame_offsets(&bytes);
    let payload = String::from_utf8(bytes[offsets[2] + 8..offsets[3] - 32].to_vec()).expect("text");
    let other = payload.replacen("\"moves\":[12]", "\"moves\":[22]", 1);
    assert_ne!(other, payload);
    bytes[offsets[2]..offsets[3]].copy_from_slice(&FolderStore::frame(other.as_bytes()));
    fs::write(&path, bytes).expect("the changed journal");
    let refused = loop {
        match reader.next_position(&mut never_stop) {
            Some(Ok(position)) => given.push(position.digest),
            Some(Err(error)) => break Some(error.code),
            None => break None,
        }
    };
    // Entries 5 and 6 undo what was not changed; entry 7 undoes the second one.
    assert_eq!((refused, reader.entry()), (Some(code::READ_ONLY_RECOVERY), 7));
    assert_eq!(given, expected[..7]);
}

// ---------- A torn last frame ----------

/// Where the frames of `journal` begin.
fn frame_offsets(journal: &[u8]) -> Vec<usize> {
    let (mut at, mut offsets) = (0, Vec::new());
    while at < journal.len() {
        offsets.push(at);
        at += 40 + u32::from_le_bytes(journal[at..at + 4].try_into().unwrap()) as usize;
    }
    offsets
}

#[test]
fn a_torn_last_frame_is_left_out_and_the_plan_says_so() {
    let mut solve = LiveSolve::new("torn", false);
    (1..=4).for_each(|letter| solve.commit(&[letter, 7]));
    let whole = fs::read(solve.root.join("journal")).expect("the journal");
    let last = *frame_offsets(&whole).last().unwrap();
    let size = whole.len() - last;
    let dir = temp_folder("torn-copy");
    let _guard = TempDir(dir.clone());
    copy_folder(&solve.root, &dir);
    fs::write(dir.join("journal"), &whole[..last]).expect("the journal up to its third action");
    let expected: Vec<String> = film(&dir, None).into_iter().map(|position| position.digest).collect();

    // Part of the length, the header, half of the payload, all of it, a part of the checksum; each with nothing after
    // it, and with the zero bytes that a file extended before its data shows.
    for (cut, zeros) in [2, 8, size / 2, size - 32, size - 5].into_iter().flat_map(|cut| [(cut, 0), (cut, 700)]) {
        let mut bytes = whole[..last + cut].to_vec();
        bytes.resize(bytes.len() + zeros, 0);
        fs::write(dir.join("journal"), &bytes).expect("a torn journal");
        let before = snapshot_folder(&dir);
        let prefix = Prefix::capture(&dir, &mut never_stop).expect("a torn tail is no damage");
        assert_eq!((prefix.bytes, prefix.actions), (last as u64, 3), "cut {cut} zeros {zeros}");
        let plan = replay::plan(&dir, Some(&prefix), None, kernel(), None, JumblePolicy::Show, &mut never_stop);
        let plan = plan.expect("a torn tail plans");
        assert_eq!(plan.prefix.torn_tail, (cut + zeros) as u64, "the plan says what it leaves out");
        let mut reader = replay::open(&dir, plan, kernel(), None).expect("the film opens");
        // The program that was writing goes on.
        let film: Vec<String> = drain_all(&mut reader).into_iter().map(|position| position.digest).collect();
        assert_eq!(film, expected, "cut {cut} zeros {zeros}");
        assert_eq!(snapshot_folder(&dir), before, "nothing is cut off, and nothing is written");
    }

    // What no interrupted append leaves is damage: a wrong byte in the frame, or bytes after a cut one.
    let mut wrong = whole[..last + size - 5].to_vec();
    wrong[last + 60] ^= 1;
    let mut after = whole[..last + size / 2].to_vec();
    after.resize(last + size + 3, 0);
    after.push(1);
    let mut header = whole[..last + 8].to_vec();
    header[last + 5] ^= 1;
    for (name, bytes) in [("payload", wrong), ("after", after), ("header", header)] {
        fs::write(dir.join("journal"), bytes).expect("a damaged journal");
        let error = Prefix::capture(&dir, &mut never_stop).expect_err(name);
        assert_eq!(error.code, code::READ_ONLY_RECOVERY, "{name}");
    }
}

// ---------- A stop inside one long entry ----------

/// The time before each question whether to stop, and the last one until the answer.
fn silences(run: impl FnOnce(&mut dyn FnMut() -> bool)) -> Vec<Duration> {
    let (mut silent, mut last) = (Vec::new(), Instant::now());
    run(&mut || {
        silent.push(last.elapsed());
        last = Instant::now();
        false
    });
    silent.push(last.elapsed());
    silent
}

/// The longest silence of the same work done three times, each silence at its best of three, and how often it asks. The
/// questions come at the same places each time, so a silence that belongs to the work comes back at its place, and one
/// while another program had the processor does not.
fn longest_silence(mut run: impl FnMut(&mut dyn FnMut() -> bool)) -> (Duration, usize) {
    let [first, second, third] = [(); 3].map(|()| silences(&mut run));
    assert!(first.len() == second.len() && first.len() == third.len(), "the same work asks as often each time");
    let best = first.iter().zip(&second).zip(&third).map(|((a, b), c)| *a.min(b).min(c));
    (best.max().expect("the answer"), first.len() - 1)
}

/// The time that `run` needs, at its best of three.
fn best_time(mut run: impl FnMut()) -> Duration {
    let mut time = || {
        let start = Instant::now();
        run();
        start.elapsed()
    };
    time().min(time()).min(time())
}

fn plan_with(root: &Path, menu: Option<JumbleMenu>, stop: &mut dyn FnMut() -> bool) {
    replay::plan(root, None, None, kernel(), menu, JumblePolicy::Show, stop).expect("plan");
}

#[test]
fn a_stop_is_heard_inside_one_word_of_100_000_turns() {
    let turns = |n: i64| (0..n).map(|i| (i * 7) % 1_200 + 1).collect::<Vec<i64>>();
    let mut short = LiveSolve::new("silence-2000", false);
    short.commit(&turns(2_000));
    let mut long = LiveSolve::new("silence-100000", false);
    long.commit(&turns(100_000));
    long.undo();
    long.redo();
    long.reset();
    let need = best_time(|| plan_with(&short.root, None, &mut never_stop));
    let (silence, asked) = longest_silence(|stop| plan_with(&long.root, None, stop));
    assert!(asked >= 4 * 100_000 / STOP_TURN_LIMIT, "asked {asked} times in four entries of 100,000 turns");
    assert!(silence < need, "planning, silent for {silence:?}; a whole solve of 2,000 turns needs {need:?}");
}

/// Under Strict the locks are asked about every turn of a word, after the word is turned. A stop is heard there as well, and
/// it is no verdict.
#[test]
fn a_stop_is_heard_while_the_locks_judge_a_long_word() {
    let inside = |piece: usize, letter: i64| ctx().model.in_sig(piece, (letter as usize - 1) / 2);
    let place = (0..c600_kernel::PIECES).find(|&piece| ctx().model.orbit_id[piece] >= 0).unwrap();
    let free: Vec<i64> = (1..=1_200).filter(|&letter| !inside(place, letter)).collect();
    let word: Vec<i64> = free.iter().copied().cycle().take(20_000).collect();
    let members = |list: &str| (list == "places").then_some(Value::Int(place as i64)).into_iter().collect();
    let held = object(["groups", "orbits", "pieces", "places"].map(|list| (list, Value::Array(members(list)))));
    let [closed, open] = [("judged-closed", true), ("judged-open", false)].map(|(name, on)| {
        let mut solve = LiveSolve::new(name, false);
        solve.set_policy("strict");
        let args = [("holds", held.clone()), ("name", text("one")), ("on", Value::Bool(on))];
        solve.ok("protection.layer.save", object(args));
        solve.commit(&word);
        solve
    });
    let asked = |solve: &LiveSolve| silences(|stop| plan_with(&solve.root, None, stop)).len() - 1;
    let (judged, free) = (asked(&closed), asked(&open));
    assert!(judged >= free + word.len() / STOP_TURN_LIMIT, "asked {judged} times, and {free} with the layer open");
    for at in 1..=judged {
        let mut asked = 0;
        let stopped = replay::plan(&closed.root, None, None, kernel(), None, JumblePolicy::Show, &mut || {
            asked += 1;
            asked == at
        });
        assert_eq!((stopped.err().map(|error| error.code), asked), (Some(code::BY_USER), at));
    }
}

#[test]
fn a_stop_is_heard_while_a_jumble_witness_is_derived() {
    let turns = |n: i64| (0..n).map(|i| (i * 7) % 1_200 + 1).collect::<Vec<i64>>();
    let episode = |tag: &str, n: i64| {
        let mut solve = LiveSolve::new(tag, true);
        solve.commit(&turns(n));
        solve.jumble_on();
        solve.jumble_twist(0, 1);
        solve.jumble_off();
        solve
    };
    let (short, long) = (episode("witness-2000", 2_000), episode("witness-100000", 100_000));
    let menu = || Some(jumble_menu());
    let need = best_time(|| plan_with(&short.root, menu(), &mut never_stop));
    let (silence, asked) = longest_silence(|stop| plan_with(&long.root, menu(), stop));
    assert!(asked >= 3 * 100_000 / STOP_TURN_LIMIT, "asked {asked} times: the word, the way in and the exit's journal");
    assert!(silence < need, "planning, silent for {silence:?}; the solve with 2,000 turns needs {need:?}");
    // The reader derives the same witness.
    let mut readers = [(); 3].map(|()| {
        let plan = replay::plan(&long.root, None, None, kernel(), menu(), JumblePolicy::PassOver, &mut never_stop);
        Some(replay::open(&long.root, plan.expect("plan"), kernel(), menu()).expect("open"))
    });
    let mut fresh = readers.iter_mut();
    let (silence, _) = longest_silence(|stop| {
        let mut reader = fresh.next().and_then(Option::take).expect("a reader for each time");
        while let Some(position) = reader.next_position(stop) {
            position.expect("a position");
        }
    });
    assert!(silence < 2 * need, "reading, silent for {silence:?}; the solve with 2,000 turns needs {need:?}");
}

// ---------- The film's plan refuses what the program refuses ----------

/// The code with which the program goes into recovery when it opens the session, if it does.
fn program_says(genesis: &Genesis, log: &[Transaction]) -> Option<&'static str> {
    // As the session's store reads the journal: an action that does not read ends the history there.
    let read: Vec<Transaction> = log.iter().map_while(|tx| Transaction::from_json(&tx.to_json())).collect();
    let store = MemoryStore { genesis: Some(genesis.clone()), log: read, ..MemoryStore::default() };
    let whole = store.log.len() == log.len();
    let table = Table::h08().with_drafts();
    // Reading the menu takes longer than a short solve, so a solve without Jumble goes without.
    let layer = match log.iter().any(|tx| tx.crossing.is_some()) {
        true => CommandLayer::open_with_menu(kernel(), table, secret(), store, ctx(), pinned_menu()),
        false => CommandLayer::open(kernel(), table, secret(), store),
    };
    let layer = layer.expect("it opens");
    layer.recovery().map(|error| error.code).or((!whole).then_some(code::READ_ONLY_RECOVERY))
}

fn film_says(genesis: &Genesis, log: &[Transaction]) -> Option<&'static str> {
    let dir = temp_folder("verdict");
    let _guard = TempDir(dir.clone());
    let mut store = FolderStore::new(dir.clone());
    store.begin(genesis);
    log.iter().for_each(|tx| {
        store.transact(tx);
    });
    film_verdict(&dir)
}

fn film_verdict(dir: &Path) -> Option<&'static str> {
    let menu = Some(jumble_menu());
    replay::plan(dir, None, None, kernel(), menu, JumblePolicy::Show, &mut never_stop).err().map(|error| error.code)
}

/// `tx` with one thing changed that the program's own replay looks at.
fn altered(tx: &Transaction, log: &[Transaction]) -> Vec<(&'static str, Transaction)> {
    let mut all = Vec::new();
    let mut with = |name: &'static str, change: &dyn Fn(&mut Transaction)| {
        let mut other = tx.clone();
        change(&mut other);
        if other != *tx {
            all.push((name, other));
        }
    };
    let first = &log[0];
    with("caller", &|t| t.caller = Caller::Runtime { run: "job-1".into() });
    with("event", &|t| t.event = "e99".into());
    with("order", &|t| t.order += 1);
    with("literal", &|t| t.literal = sha256_hex(b"another word"));
    with("pre", &|t| t.pre = sha256_hex(b"another state"));
    with("post", &|t| t.post = sha256_hex(b"another state"));
    with("post and revision", &|t| {
        t.post = sha256_hex(b"another state");
        t.revision.digest = t.post.clone();
    });
    with("orbits", &|t| t.orbits = vec![3]);
    with("job", &|t| t.job = Some(1));
    with("result", &|t| t.result = Some(sha256_hex(b"a result")));
    with("revision's head", &|t| t.revision.head = "e0".into());
    with("revision's state", &|t| t.revision.state += 1);
    with("revision's workspace", &|t| t.revision.workspace += 1);
    with("revision's protection", &|t| t.revision.protection += 1);
    with("revision's session", &|t| t.revision.session = "another".into());
    with("revision's mode", &|t| {
        t.revision.mode = if t.revision.mode == JUMBLE_ON_MODE { first.revision.mode } else { JUMBLE_ON_MODE }
    });
    with("revision's epoch", &|t| t.revision.epoch += 1);
    for row in [
        "session.reset",
        "session.new",
        "session.undo",
        "session.redo",
        ROLLBACK_ROW,
        PARTIAL_UNDO_ROW,
        ONE_KEY_ROW,
        JUMBLE_ON_ROW,
        JUMBLE_TWIST_ROW,
        JUMBLE_WORD_ROW,
        POLICY_ROW,
        "operation.execute",
        "layout.undo",
        "desk.undo",
        "desk.redo",
    ] {
        with(row, &|t| t.row = row.into());
    }
    with("history", &|t| t.history = if t.history.is_none() { Some(Stands::Desk) } else { None });
    with("target", &|t| t.target = t.target.map(|target| target - 1));
    with("command", &|t| t.command = first.command.clone());
    with("gesture", &|t| t.command = "other#2/2".into());
    with("kind", &|t| {
        t.kind = match t.kind {
            TransactionKind::Undo => TransactionKind::Redo,
            TransactionKind::Redo => TransactionKind::Undo,
            other => other,
        }
    });
    with("recipe", &|t| {
        if t.kind == TransactionKind::Commit {
            t.recipe = word_recipe(&[11, 12]);
        }
    });
    with("policy", &|t| {
        if matches!(t.kind, TransactionKind::Undo | TransactionKind::Redo) {
            t.policy = Some(ProtectionMode::Net);
        }
    });
    with("confirm", &|t| t.confirm = !t.confirm);
    with("crossing", &|t| {
        if let Some(Value::Object(fields)) = &mut t.crossing {
            fields.insert("letters".into(), Value::Int(77));
        }
    });
    with("word", &|t| {
        if let Some(Value::Object(fields)) = &mut t.crossing {
            fields.insert("word".into(), text(&sha256_hex(b"another word")));
        }
    });
    with("the exit's episode", &|t| {
        if let Some(Value::Object(fields)) = &mut t.crossing {
            if fields.contains_key("episode") {
                fields.insert("episode".into(), text("e1"));
            }
        }
    });
    with("a hidden line", &|t| {
        for value in t.records.iter_mut().filter_map(|write| write.value.as_mut()) {
            if let Value::Object(fields) = &mut value.payload {
                fields.entry("dropped".into()).and_modify(|dropped| *dropped = Value::Bool(true));
            }
        }
    });
    with("a record of another", &|t| t.records.iter_mut().for_each(|write| write.name.push('0')));
    with("a record twice", &|t| t.records.extend(t.records.clone()));
    with("rotation", &|t| {
        let other = log.iter().filter(|other| other.order != t.order).find_map(|other| other.rotation.clone());
        if t.rotation.is_some() {
            t.rotation = other;
        }
    });
    with("rotations", &|t| t.rotations.truncate(1));
    all
}

/// Alters each action of the solve in `store` that moves the puzzle, or steps back or forward, in every way of
/// [`altered`], and counts the alterations that the program refuses. The film's plan must answer each of them with the
/// same code.
fn refusals_agree(store: &FolderStore) -> usize {
    let (genesis, log) = (store.genesis.clone().expect("a start"), store.log.clone());
    assert_eq!((program_says(&genesis, &log), film_says(&genesis, &log)), (None, None), "the solve itself");
    let (mut refused, mut wrong) = (0, Vec::new());
    let dir = temp_folder("altered");
    let _guard = TempDir(dir.clone());
    copy_folder(&store.root, &dir);
    let whole = fs::read(dir.join("journal")).expect("the journal");
    let offsets = frame_offsets(&whole);
    assert_eq!(offsets.len(), log.len() + 1, "one frame for the start and one for each action");
    let mut store = FolderStore::new(dir.clone());
    for (at, tx) in log.iter().enumerate() {
        if matches!(tx.kind, TransactionKind::Record | TransactionKind::Policy | TransactionKind::Protection) {
            continue;
        }
        for (name, other) in altered(tx, &log) {
            // The altered action is the last one, so the verdict is its own.
            fs::write(dir.join("journal"), &whole[..offsets[at + 1]]).expect("the journal before the action");
            store.transact(&other);
            let journal: Vec<Transaction> = log[..at].iter().cloned().chain([other]).collect();
            let (program, film) = (program_says(&genesis, &journal), film_verdict(&dir));
            refused += usize::from(program.is_some());
            if program != film {
                wrong.push(format!("entry {} ({:?}), {name}: {program:?}, the film {film:?}", at + 1, tx.kind));
            }
        }
    }
    assert!(wrong.is_empty(), "{} differ:\n{}", wrong.len(), wrong.join("\n"));
    refused
}

#[test]
fn the_plan_refuses_what_the_program_refuses_of_retained_moves() {
    let mut solve = LiveSolve::new("verdicts-full", false);
    let word = Value::Array(vec![Value::Int(5), Value::Int(6), Value::Int(7)]);
    let provenance = text("{\"author\":\"own\"}\n");
    solve.ok(RECORD_ROW, object([("record", text("words/kept")), ("payload", word), ("provenance", provenance)]));
    solve.set_policy("strict");
    solve.commit(&[5, 6, 7]);
    solve.partial_undo(3, 1);
    solve.undo();
    solve.redo();
    solve.rollback_to(0);
    solve.commit(&[5, 6]);
    solve.reset();
    let refused = refusals_agree(solve.layer.store());
    assert!(refused > 140, "only {refused} alterations were refused");
    // The same solve as an earlier build kept it, where the record and the policy stand among the moves.
    let (root, store) = (temp_folder("verdicts-older"), solve.layer.store());
    let _guard = TempDir(root.clone());
    let mut older = FolderStore::new(root);
    older.begin(store.genesis.as_ref().expect("a start"));
    for action in &store.log {
        older.transact(&Transaction { history: None, ..action.clone() });
    }
    assert_eq!(refusals_agree(&older), refused);
    // The steps of the desk are looked at as those of the moves are. The policy is none, so a second record is the other.
    solve.write_record("words/more", "[8]");
    solve.desk_step("desk.undo", Direction::Undo);
    solve.desk_step("desk.undo", Direction::Undo);
    solve.desk_step("desk.redo", Direction::Redo);
    let with_desk = refusals_agree(solve.layer.store());
    assert!(with_desk > refused + 60, "only {} more alterations were refused", with_desk - refused);
}

/// Ways to steps of other lines, with Jumble off: a line that is opened with a name and without one, and one that is left
/// for another; each is undone and repeated.
#[test]
fn the_plan_refuses_what_the_program_refuses_of_a_way_between_lines() {
    let mut solve = LiveSolve::new("verdicts-lines", false);
    solve.commit(&[5, 6]);
    solve.commit(&[7]);
    assert!(solve.open_line(1, Some("another way")));
    solve.commit(&[8]);
    assert!(solve.go(2));
    solve.undo();
    solve.redo();
    assert!(solve.open_line(4, None));
    solve.undo();
    solve.ok("session.branch.take", object([("line", Value::Int(3))]));
    solve.ok("session.branch.name", object([("line", Value::Int(0)), ("name", text("the first one"))]));
    solve.commit(&[9]);
    film_is_the_solve(&solve);
    let refused = refusals_agree(solve.layer.store());
    assert!(refused > 200, "only {refused} alterations were refused");
}

/// The same with an episode of Jumble on the way, and with orbits that are locked where the way does not move them.
#[test]
fn the_plan_refuses_what_the_program_refuses_of_a_way_over_crossings() {
    let mut solve = LiveSolve::new("verdicts-crossings", true);
    solve.commit(&[4]);
    solve.jumble_on();
    solve.jumble_twist(0, 1);
    solve.jumble_off();
    assert!(solve.go(1));
    solve.commit(&[9]);
    assert!(solve.go(3), "into Jumble");
    solve.undo();
    solve.redo();
    assert!(solve.go(4));
    solve.jumble_on();
    film_is_the_solve(&solve);
    let refused = refusals_agree(solve.layer.store());
    assert!(refused > 200, "only {refused} alterations were refused");
}

/// Never: a journal in which a way moves what a closed lock holds, though each of its two ends agrees with its record.
#[test]
fn the_plan_refuses_a_way_that_a_lock_holds_as_the_program_does() {
    for policy in ["net", "strict"] {
        let mut free = LiveSolve::new("held-way", false);
        free.set_policy("strict");
        free.set_policy(policy);
        free.commit(&[1]);
        free.set_orbits(&[], false);
        assert!(free.go(0));
        free.undo();
        let store = free.layer.store();
        let genesis = store.genesis.clone().expect("a start");
        for last in [5, 6] {
            // The orbit is locked from the action 4 on, so the way and its undo would move its pieces.
            let mut log = store.log[..last].to_vec();
            log[3..].iter_mut().for_each(|tx| tx.orbits = vec![20]);
            let (program, film) = (program_says(&genesis, &log), film_says(&genesis, &log));
            assert_eq!(program, film, "{policy}, {last}");
            assert!(program.is_some(), "{policy}, {last}: a lock is passed over");
        }
        assert_eq!((program_says(&genesis, &store.log), film_says(&genesis, &store.log)), (None, None), "{policy}");
    }
}

/// The same for a closed layer of locks, which the record of the action does not name: a way and the undo of a way that
/// would move what it holds.
#[test]
fn the_plan_refuses_a_way_that_a_closed_layer_holds_as_the_program_does() {
    let effect = kernel().effect(&kernel().word(&[1]).unwrap()).unwrap();
    let moved = effect.source().iter().zip(effect.destination()).find(|(from, to)| from != to).unwrap().0;
    let place = i64::from(kernel().slot_positions()[*moved as usize]);
    for (policy, guard) in
        ["net", "strict"].into_iter().flat_map(|policy| ["places", "orbits"].map(|guard| (policy, guard)))
    {
        let solve = |tag: &str| {
            let mut solve = LiveSolve::new(tag, false);
            solve.set_policy("strict");
            solve.set_policy(policy);
            solve.commit(&[1]);
            solve
        };
        let close = |solve: &mut LiveSolve| {
            let held = |list: &str| {
                let member = if list == "orbits" { 20 } else { place };
                Value::Array((list == guard).then_some(Value::Int(member)).into_iter().collect())
            };
            let holds = object(["places", "pieces", "groups", "orbits"].map(|list| (list, held(list))));
            let args = [("name", text("Ring")), ("holds", holds), ("on", Value::Bool(true))];
            solve.ok("protection.layer.save", object(args));
        };
        for back in [false, true] {
            let (mut held, mut free) = (solve("held-by-a-layer"), solve("held-by-none"));
            if back {
                assert!(held.go(0) && free.go(0));
            }
            close(&mut held);
            free.write_record("notes/free", "0");
            match back {
                true => free.undo(),
                false => assert!(!held.go(0) && free.go(0), "{policy}, {guard}"),
            }
            let store = held.layer.store();
            let (genesis, mut log) = (store.genesis.clone().expect("a start"), store.log.clone());
            assert_eq!((program_says(&genesis, &log), film_says(&genesis, &log)), (None, None), "{policy}, {guard}");
            let (now, mut next) = (log.last().unwrap().revision.clone(), free.layer.store().log[log.len()].clone());
            (next.revision.workspace, next.revision.protection) = (now.workspace, now.protection);
            log.push(next);
            let (program, film) = (program_says(&genesis, &log), film_says(&genesis, &log));
            assert_eq!(program, film, "{policy}, {guard}, {back}");
            assert!(program.is_some(), "{policy}, {guard}, {back}: a layer is passed over");
        }
    }
}

/// Never: a solve that the program made and that the film refuses. A way over more commits than one recipe has steps is
/// judged as one word, here as there.
#[test]
fn a_way_over_many_commits_past_a_lock_is_in_the_film() {
    let mut solve = LiveSolve::new("long-way", false);
    solve.set_policy("strict");
    solve.set_policy("net");
    solve.set_orbits(&[20], false);
    (0..257).for_each(|_| solve.commit(&[1, -1]));
    assert!(solve.go(0));
    solve.undo();
    solve.redo();
    film_is_the_solve(&solve);
}

/// A part of a scramble is never undone, so neither the program nor the film takes a journal in which one is.
#[test]
fn the_plan_refuses_a_part_of_a_scramble_undone_as_the_program_does() {
    let mut solve = LiveSolve::new("verdicts-scramble", false);
    let last = solve.scramble(3);
    solve.undo();
    solve.redo();
    solve.commit(&[-last]);
    let store = solve.layer.store();
    let (genesis, mut log) = (store.genesis.clone().expect("a start"), store.log.clone());
    assert_eq!((program_says(&genesis, &log), film_says(&genesis, &log)), (None, None), "the solve itself");
    let forged = log.last_mut().expect("the last word");
    (forged.row, forged.block, forged.blocks) = (PARTIAL_UNDO_ROW.to_owned(), None, Vec::new());
    let refused = Some(code::UNADMITTED_JOURNAL_ACTION);
    assert_eq!((program_says(&genesis, &log), film_says(&genesis, &log)), (refused, refused));
}

#[test]
fn the_plan_refuses_what_the_program_refuses_of_an_episode() {
    let mut solve = LiveSolve::new("verdicts-episode", true);
    solve.commit(&[4]);
    solve.jumble_on();
    solve.jumble_twist(0, 1);
    solve.undo();
    solve.redo();
    solve.jumble_off();
    solve.undo();
    solve.redo();
    let refused = refusals_agree(solve.layer.store());
    assert!(refused > 140, "only {refused} alterations were refused");
}

#[test]
fn the_plan_refuses_what_the_program_refuses_after_an_exit() {
    let mut solve = LiveSolve::new("verdicts-again", true);
    solve.jumble_on();
    solve.jumble_twist(0, 1);
    solve.jumble_off();
    solve.commit(&[4]);
    solve.jumble_on();
    solve.undo();
    solve.redo();
    solve.reset(); // a menu word, with Jumble on
    let refused = refusals_agree(solve.layer.store());
    assert!(refused > 140, "only {refused} alterations were refused");
}

/// What is locked: an orbit by itself, or a closed layer of a place, of a piece or of a whole orbit.
#[test]
fn the_plan_refuses_a_move_of_what_is_locked_with_the_program_s_code() {
    let effect = kernel().effect(&kernel().word(&[1]).unwrap()).unwrap();
    let moved = effect.source().iter().zip(effect.destination()).find(|(from, to)| from != to).unwrap().0;
    let place = i64::from(kernel().slot_positions()[*moved as usize]);
    let guards = ["orbit", "places", "pieces", "orbits"];
    for (policy, guard) in ["net", "strict"].into_iter().flat_map(|policy| guards.map(|guard| (policy, guard))) {
        let mut guarded = LiveSolve::new("guarded", true);
        guarded.set_policy("strict");
        guarded.set_policy(policy);
        let single: &[usize] = if guard == "orbit" { &[20] } else { &[] };
        if guard == "orbit" {
            guarded.set_orbits(&[20], false);
        } else {
            let held = |list: &str| {
                let member = if list == "orbits" { 20 } else { place };
                Value::Array((list == guard).then_some(Value::Int(member)).into_iter().collect())
            };
            let holds = object(["places", "pieces", "groups", "orbits"].map(|list| (list, held(list))));
            guarded.ok(
                "protection.layer.save",
                object([("name", text("Ring")), ("holds", holds), ("on", Value::Bool(true))]),
            );
        }
        let policy = format!("{policy}, {guard}");
        // The same actions where nothing is protected, after as many others.
        let mut free = LiveSolve::new("free", true);
        (0..3).for_each(|n| free.write_record("notes/free", &format!("{n}")));
        free.commit(&[1]);
        free.undo();
        free.jumble_on();
        free.jumble_twist(0, 1);
        let store = guarded.layer.store();
        let (genesis, log) = (store.genesis.clone().expect("a start"), store.log.clone());
        let now = log[2].revision.clone();
        let forged = |tx: &Transaction| {
            let mut tx = tx.clone();
            tx.orbits = single.to_vec();
            (tx.revision.workspace, tx.revision.protection) = (now.workspace, now.protection);
            tx
        };
        let moves: Vec<Transaction> = free.layer.store().log[3..].iter().map(forged).collect();
        let journal = |moves: &[Transaction]| log.iter().chain(moves).cloned().collect::<Vec<_>>();
        let commit = journal(&moves[..1]);
        assert_eq!(program_says(&genesis, &commit), Some(code::UNADMITTED_JOURNAL_ACTION), "{policy}");
        assert_eq!(film_says(&genesis, &commit), Some(code::UNADMITTED_JOURNAL_ACTION), "{policy}");
        // The entry moves nothing, and the turn after it moves pieces of the orbit.
        let mut twist = moves[2..].to_vec();
        for (tx, order) in twist.iter_mut().zip(4..) {
            (tx.order, tx.event, tx.revision.head) = (order, format!("e{order}"), format!("e{order}"));
            tx.revision.state = order - 3;
        }
        assert_eq!(program_says(&genesis, &journal(&twist[..1])), None, "{policy}");
        assert_eq!(film_says(&genesis, &journal(&twist[..1])), None, "{policy}");
        assert_eq!(program_says(&genesis, &journal(&twist)), Some(PIECE_WOULD_MOVE), "{policy}");
        assert_eq!(film_says(&genesis, &journal(&twist)), Some(PIECE_WOULD_MOVE), "{policy}");
    }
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
    let plan_2k =
        replay::plan(&s2k.root, None, None, kernel(), None, JumblePolicy::Show, &mut never_stop).expect("plan 2k");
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

/// What a plan and a film of 100,000 commits cost, in time and memory. The commits turn one cap forth and back, which
/// the program would write the same way; only the journal is made here, since a live solve of them takes an hour. The
/// process pauses at each mark, so that its memory can be read from outside.
#[test]
#[ignore]
fn bench_memory_of_100000_commits() {
    let count = std::env::var("FILM_COMMITS").ok().and_then(|n| n.parse().ok()).unwrap_or(100_000u64);
    let mut two = LiveSolve::new("bench-two", false);
    two.commit(&[1]);
    two.commit(&[-1]);
    let store = two.layer.store();
    let (genesis, pair) = (store.genesis.clone().expect("a start"), store.log.clone());
    let dir = temp_folder("bench-many");
    let _guard = TempDir(dir.clone());
    let mut many = FolderStore::new(dir.clone());
    many.write_notes = false;
    many.begin(&genesis);
    for order in 1..=count {
        let mut tx = pair[(order as usize - 1) % 2].clone();
        (tx.order, tx.event, tx.revision.head) = (order, format!("e{order}"), format!("e{order}"));
        (tx.command, tx.revision.state) = (format!("many-{order}"), order);
        many.transact(&tx);
    }
    let mark = |what: &str| {
        println!("MARK {what}");
        std::thread::sleep(Duration::from_secs(6));
    };
    mark("before the plan");
    let start = Instant::now();
    let plan = replay::plan(&dir, None, None, kernel(), None, JumblePolicy::Show, &mut never_stop).expect("plan");
    println!("BENCH {count}_commits: plan={:.1}s positions={}", start.elapsed().as_secs_f64(), plan.positions);
    mark("after the plan");
    let start = Instant::now();
    let mut reader = replay::open(&dir, plan, kernel(), None).expect("open");
    let mut usage = reader.memory_usage();
    while let Some(position) = reader.next_position(&mut never_stop) {
        position.expect("a position");
        usage = reader.memory_usage();
    }
    println!("BENCH {count}_commits: film={:.1}s {usage:?}", start.elapsed().as_secs_f64());
    mark("after the film");
}

/// A solve of the reference restoration's size: `FILM_FACTOR_COMMITS` commits (618) of 150 star factors each. The
/// factors are not the restoration's own, only as long as its mean one, 178 turns.
#[test]
#[ignore]
fn bench_a_solve_of_star_factors() {
    let count = std::env::var("FILM_FACTOR_COMMITS").ok().and_then(|n| n.parse().ok()).unwrap_or(618usize);
    let star = |orbit: usize, node: usize, sign: i64| {
        let (orbit, node) = (Value::Int(orbit as i64), Value::Int(node as i64));
        object([("kind", text("star")), ("orbit", orbit), ("node", node), ("sign", Value::Int(sign))])
    };
    let nodes = |orbit| (0..kernel().star_nodes(orbit).expect("an orbit's tree")).map(move |node| (orbit, node));
    let mean = |&(orbit, node): &(usize, usize)| {
        let recipe = kernel().recipe(&Value::Array(vec![star(orbit, node, 1)])).expect("a factor");
        (160..=196).contains(&recipe.primitive_count())
    };
    let stars: Vec<(usize, usize)> = (0..c600_kernel::ORBITS).flat_map(nodes).filter(mean).collect();
    println!("BENCH factors: {} of the mean length", stars.len());
    let mut solve = LiveSolve::new("bench-factors", false);
    let start = Instant::now();
    for commit in 0..count {
        let factor = |i: usize| {
            let (orbit, node) = stars[i * 7_919 % stars.len()];
            star(orbit, node, if i % 3 == 0 { -1 } else { 1 })
        };
        solve.commit_recipe(Value::Array((commit * 150..(commit + 1) * 150).map(factor).collect()));
    }
    println!("BENCH factors: made live in {:?}", start.elapsed());
    let (mut plan, start) = (None, Instant::now());
    let silent = silences(|stop| {
        plan = replay::plan(&solve.root, None, None, kernel(), None, JumblePolicy::Show, stop).ok();
    });
    let (need, silence, plan) = (start.elapsed(), silent.iter().max(), plan.expect("a plan"));
    println!("BENCH factors: {count} commits, {} turns, plan={need:?} silence={silence:?}", plan.turns);
    let start = Instant::now();
    let mut reader = replay::open(&solve.root, plan, kernel(), None).expect("open");
    let positions =
        std::iter::from_fn(|| reader.next_position(&mut never_stop)).map(|given| given.expect("one")).count();
    println!("BENCH factors: film={:?} positions={positions}", start.elapsed());
}

/// The longest time without a question whether to stop, and what Jumble costs.
#[test]
#[ignore]
fn bench_silence_and_jumble() {
    let turns = |n: i64| (0..n).map(|i| (i * 7) % 1_200 + 1).collect::<Vec<i64>>();
    let mut long = LiveSolve::new("bench-silence", true);
    (0..10).for_each(|_| long.commit(&turns(100_000)));
    long.reset();
    let (plan, _) = longest_silence(|stop| plan_with(&long.root, None, stop));
    println!("BENCH silence, a solve and its reset of 1,000,000 turns: {plan:?}");
    let mut solve = LiveSolve::new("bench-jumble", true);
    solve.commit(&turns(100_000));
    solve.jumble_on();
    (0..100).for_each(|i| solve.jumble_twist(0, 1 + i % 11));
    solve.jumble_twist(0, 12);
    (0..20).for_each(|i| solve.jumble_twist(0, 1 + i % 11));
    (0..21).for_each(|_| solve.undo());
    solve.jumble_off();
    let mut plan = None;
    let start = Instant::now();
    let silent = silences(|stop| {
        let menu = Some(jumble_menu());
        plan = Some(replay::plan(&solve.root, None, None, kernel(), menu, JumblePolicy::Show, stop).expect("plan"));
    });
    let (need, silence) = (start.elapsed(), silent.iter().max());
    println!("BENCH jumble, 100,000 turns and 144 actions: plan={need:?} silence={silence:?}");
    let start = Instant::now();
    let menu = Some(jumble_menu());
    let film = drain_all(&mut replay::open(&solve.root, plan.expect("a plan"), kernel(), menu).expect("open"));
    println!("BENCH jumble: film={:?} positions={}", start.elapsed(), film.len());
}

/// A solve whose time was kept is read again whatever began it: a mixing, a reset, and an undo or redo across one.
#[test]
fn a_timed_solve_replays_across_its_beginnings() {
    let mut solve = LiveSolve::new("timed", false);
    let timed = |solve: &mut LiveSolve, after: &str| {
        solve.ok("session.timer.start", object([]));
        solve.ok("session.timer.stop", object([]));
        let plan = replay::plan(&solve.root, None, None, kernel(), None, JumblePolicy::Show, &mut never_stop);
        assert!(plan.is_ok(), "after {after}: {:?}", plan.err());
    };
    timed(&mut solve, "the start");
    solve.scramble(20);
    timed(&mut solve, "a mixing");
    solve.commit(&[1]);
    timed(&mut solve, "a turn");
    solve.undo();
    solve.undo();
    timed(&mut solve, "the mixing's undo");
    solve.redo();
    timed(&mut solve, "the mixing's redo");
    solve.reset();
    timed(&mut solve, "a reset");
    solve.undo();
    timed(&mut solve, "the reset's undo");
    solve.commit(&[2, 3, 4]);
    let entry = solve.layer.position().order;
    solve.partial_undo(entry, 1);
    timed(&mut solve, "a part's undo");
    solve.mark("mixed");
    solve.commit(&[5, 6]);
    timed(&mut solve, "turns after a mark");
    solve.return_to("mixed");
    timed(&mut solve, "a return to the mark");
    solve.undo();
    timed(&mut solve, "the return's undo");
    solve.commit(&[7]);
    let entry = solve.layer.position().order;
    solve.partial_undo(entry, 0);
    timed(&mut solve, "an entry's undo in whole");
}
