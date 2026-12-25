//! `jumble.word.commit` in the command layer (draft; ADR-D01.12, revision 6; ADR-D02's finding D02-01): the word the
//! solver picked with Jumble on, such as a three-twist repair from `jumble.repair.list`, committed whole as one durable
//! transaction, `jumble_word`, which one undo takes back. Each letter is `jumble.twist.menu`'s `cap` and `letter`; the
//! row also names the revision the word's preview was built at, the final pose digest it showed, the protected
//! orbits it was judged under and the preview's number, and rechecks all of them before any write. Where the frozen
//! text is silent, the test follows the draft rulings recorded in `src/lib.rs` and says so. The preview itself, and
//! the refusals of a word that no frame shows, are in `preview_word.rs`.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use c600_command::layer::JUMBLE_ON_MODE;
use c600_command::{
    code, Caller, CommandLayer, Completion, CompletionKind, Direction, Error, Fate, HeadlessFrames, Invocation,
    MemoryStore, Receipt, Secret, Shell, Status, Table, Transaction, TransactionKind, JUMBLE_ON_ROW, JUMBLE_TWIST_ROW,
    JUMBLE_WORD_ROW, POLICY_ROW,
};
use c600_jumble::codes::{MENU_WORD_NEEDS_JUMBLE_ON, PIECE_WOULD_MOVE};
use c600_jumble::levels::{self, Base};
use c600_jumble::q5::transpose;
use c600_jumble::rotation;
use c600_jumble::twist::{Menu, Twist};
use c600_jumble::Context;
use c600_kernel::codes::RECIPE_SHAPE;
use c600_kernel::json::{self, Value};
use c600_kernel::request::codes::{MENU_BINDING_MISMATCH, ROTATION_REQUEST_MALFORMED, TWIST_OFF_MENU};
use c600_kernel::request::{self as wire, Binding, MenuPin, Operation};
use c600_kernel::{Kernel, ProtectionMode};

const SECRET: [u8; 32] = [7; 32];

/// The pinned I_a menu's set and order digests, and the order digest of the same menu with its base reversed.
const SET: &str = "fddc8532b9184bd1b413c1032b5a7a305dd9fd1f10385d87ba6ec4fd06eb958c";
const ORDER: &str = "5a0429d2946fbf58b495d8f300e24a3fa164b1d9518ce4a5c3f4ef0a40625c3c";
const REVERSED_ORDER: &str = "1a87a4209a933f47a568eac9e881697614bf53e1f7411e817f5764a3a5f92a78";

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn kernel() -> Arc<Kernel> {
    static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    KERNEL
        .get_or_init(|| match Kernel::load(&repository().join("assets")) {
            Ok(kernel) => Arc::new(kernel),
            Err(error) => panic!("the model in assets/ does not load: {error}"),
        })
        .clone()
}

fn ctx() -> Arc<Context> {
    static CTX: OnceLock<Arc<Context>> = OnceLock::new();
    CTX.get_or_init(|| Arc::new(Context::load(&repository().join("assets")).expect("the exact model loads"))).clone()
}

/// The I_a menu, the menu KN3's tests pin (`research/jumbling/fixtures/wj-I_a.json`).
fn pinned() -> Menu {
    static FIXTURE: OnceLock<Value> = OnceLock::new();
    let fixture = FIXTURE.get_or_init(|| {
        let path = repository().join("research/jumbling/fixtures/wj-I_a.json");
        json::parse(&std::fs::read(path).expect("the I_a fixture")).expect("the I_a fixture is JSON")
    });
    Menu::from_record(&ctx(), fixture.get("menu").expect("a menu")).expect("the pinned I_a menu")
}

fn pin(order: &str) -> MenuPin {
    MenuPin { set: SET.to_owned(), order: order.to_owned() }
}

/// Menu item `index` at cap 0, pressed directly. At cap 0 item 0 is the identity, items 1 to 11 are retained and 12 to
/// 59 are jumble items. Letters at one cap never block one another: the cap's pieces stay in the cap.
fn item(index: u64) -> Binding {
    Binding {
        request: wire::menu_request(SET, ORDER, index),
        cap: 0,
        operation: Operation::MenuDirect,
        menu: Some(pin(ORDER)),
    }
}

/// The direct press of `twist`, an item of the pinned menu at its grip.
fn item_of(twist: &Twist) -> Binding {
    let items = pinned().for_cap(&ctx(), twist.grip).expect("the menu at the grip");
    let index = items.iter().position(|item| item.matrix == twist.matrix).expect("an item of the pinned menu");
    Binding { cap: twist.grip as u32, ..item(index as u64) }
}

/// The exact twist the pinned menu resolves `binding` to.
fn resolved(binding: &Binding) -> Twist {
    rotation::resolve(&ctx(), Some(&pinned()), binding).expect("the binding resolves").twist
}

/// The rotation record `jumble.twist.menu` journals for `binding`.
fn record(binding: &Binding) -> Value {
    rotation::resolve(&ctx(), Some(&pinned()), binding).expect("the binding resolves").to_json()
}

/// The exact inverse of `twist`, which the inverse-closed menu holds.
fn inverse(twist: &Twist) -> Twist {
    Twist::new(&ctx(), twist.grip, transpose(&twist.matrix)).expect("the exact inverse")
}

/// The pose digest of `word` replayed from solved under the pinned menu with no protected piece: the final poses a
/// word's preview shows from a session that entered Jumble at solved.
fn poses(word: &[Twist]) -> String {
    let ctx = ctx();
    let menu = Arc::new(pinned());
    let identity = ctx.identity(Some(&menu));
    let solved = levels::Snapshot::solved(&ctx, Some(menu));
    let derivation = levels::derive(&ctx, Base::Snapshot(&solved), &identity, word, ProtectionMode::Net, &[]);
    match derivation.expect("no engine error") {
        Ok(levels::Derivation::Derived(derived)) => derived.digest(&ctx),
        _ => panic!("the word does not replay from solved"),
    }
}

/// The final pose digest of `letters` from solved.
fn poses_of(letters: &[Binding]) -> String {
    poses(&letters.iter().map(resolved).collect::<Vec<_>>())
}

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

/// One letter of `jumble.word.commit`: `jumble.twist.menu`'s `cap` and `letter` for `binding`.
fn letter(binding: &Binding) -> Value {
    let Value::Object(mut fields) = binding.to_json() else { panic!("a binding is an object") };
    let cap = fields.remove("cap").expect("a binding has a cap");
    json::object([("cap", cap), ("letter", Value::Object(fields))])
}

fn orbit_list(orbits: &[i64]) -> Value {
    Value::Array(orbits.iter().map(|&orbit| Value::Int(orbit)).collect())
}

/// `jumble.word.commit`'s arguments for `letters` in order, naming `revision`, `post` and `orbits`.
fn word_args(letters: &[Binding], revision: &Value, post: &str, orbits: &[i64]) -> Value {
    json::object([
        ("letters", Value::Array(letters.iter().map(letter).collect())),
        ("orbits", orbit_list(orbits)),
        ("post", text(post)),
        ("revision", revision.clone()),
    ])
}

/// `args` with one argument replaced, added or, for `None`, removed.
fn with(args: &Value, name: &str, value: Option<Value>) -> Value {
    let Value::Object(mut fields) = args.clone() else { panic!("an object") };
    match value {
        Some(value) => fields.insert(name.to_owned(), value),
        None => fields.remove(name),
    };
    Value::Object(fields)
}

fn committed(receipt: &Receipt) -> bool {
    matches!(receipt.status, Status::Committed(_))
}

fn completed(receipt: &Receipt) -> bool {
    matches!(receipt.status, Status::Completed(Completion { kind: CompletionKind::Workspace, .. }))
}

/// What a reopen must restore: the policy, the head, the state, the digest, the workspace and protection revisions and
/// the mode.
fn restored(layer: &CommandLayer) -> (ProtectionMode, String, u64, String, u64, u64, &'static str) {
    let r = layer.revision();
    (layer.policy(), r.head.clone(), r.state, r.digest.clone(), r.workspace, r.protection, r.mode)
}

/// The jumbling engine's pose digest at the head.
fn pose_digest(layer: &CommandLayer) -> String {
    layer.jumbled().expect("Jumble is on").digest(&ctx())
}

struct Fixture {
    layer: CommandLayer,
    shell: Shell,
}

/// A session at the solved state that protects `orbits`, with no twist menu pinned.
fn unpinned(orbits: &[i64]) -> Fixture {
    let k = kernel();
    let (start, protected) = (k.solved(), k.protected_set(orbits).unwrap());
    let table = Table::h08().with_drafts();
    let mut layer = CommandLayer::new(k, table, Secret::fixed(SECRET), MemoryStore::default(), "s1", start, protected);
    // The settle interval of a replaced preview is `preview_word.rs`'s subject.
    layer.set_settle(Duration::ZERO);
    Fixture { layer, shell: Shell::new(Secret::fixed(SECRET), "shell") }
}

/// `unpinned` with the I_a menu pinned.
fn fixture(orbits: &[i64]) -> Fixture {
    let mut f = unpinned(orbits);
    f.layer.pin_menu(ctx(), pinned()).unwrap();
    f
}

/// `fixture` with Jumble on at the solved state's poses.
fn entered(orbits: &[i64]) -> Fixture {
    let mut f = fixture(orbits);
    let revision = f.layer.revision().to_json();
    let press = f.shell.prepare(&f.layer, JUMBLE_ON_ROW, json::object([("revision", revision)])).unwrap();
    assert!(committed(&f.shell.send(&mut f.layer, press)));
    f
}

/// A reopen of `store` that replays its journal with the I_a menu pinned before the replay.
fn reopen_store(store: MemoryStore) -> Fixture {
    let (table, secret) = (Table::h08().with_drafts(), Secret::fixed(SECRET));
    let layer = CommandLayer::open_with_menu(kernel(), table, secret, store, ctx(), pinned());
    Fixture { layer: layer.unwrap(), shell: Shell::new(Secret::fixed(SECRET), "shell") }
}

impl Fixture {
    /// Previews `letters` and shows the preview, where the session admits the draft.
    fn show(&mut self, letters: &[Binding]) {
        let letters = Value::Array(letters.iter().map(letter).collect());
        let args = json::object([("draft", json::object([("letters", letters)]))]);
        if let Some(id) = self.shell.invoke(&mut self.layer, "operation.preview", args).unwrap().job {
            assert_eq!(self.layer.run_jobs(), 1);
            HeadlessFrames::after(&self.layer).present(&mut self.shell, &mut self.layer, id).unwrap();
        }
    }

    /// The `jumble.word.commit` press for `letters` once a frame shows them, naming the current revision, `post` and
    /// `orbits`, prepared with its token and not sent.
    fn press_word(&mut self, letters: &[Binding], post: &str, orbits: &[i64]) -> Invocation {
        self.show(letters);
        let args = word_args(letters, &self.layer.revision().to_json(), post, orbits);
        self.prepared(args)
    }

    /// A `jumble.word.commit` press with `args` and the pending preview's number, prepared with its token and not
    /// sent.
    fn prepared(&mut self, args: Value) -> Invocation {
        let id = self.layer.word_preview().map_or(0, |preview| preview.id as i64);
        self.shell.prepare(&self.layer, JUMBLE_WORD_ROW, with(&args, "preview", Some(Value::Int(id)))).unwrap()
    }

    fn word_commit(&mut self, letters: &[Binding], post: &str, orbits: &[i64]) -> Receipt {
        let press = self.press_word(letters, post, orbits);
        self.shell.send(&mut self.layer, press)
    }

    /// `jumble.twist.menu` for `binding`, naming the current revision.
    fn press_twist(&mut self, binding: &Binding) -> Invocation {
        let Value::Object(mut args) = letter(binding) else { panic!("a letter is an object") };
        args.insert("revision".to_owned(), self.layer.revision().to_json());
        self.shell.prepare(&self.layer, JUMBLE_TWIST_ROW, Value::Object(args)).unwrap()
    }

    fn menu_twist(&mut self, binding: &Binding) -> Receipt {
        let press = self.press_twist(binding);
        self.shell.send(&mut self.layer, press)
    }

    /// `jumble.on`, naming the current revision.
    fn enter(&mut self) -> Receipt {
        let revision = self.layer.revision().to_json();
        let press = self.shell.prepare(&self.layer, JUMBLE_ON_ROW, json::object([("revision", revision)])).unwrap();
        self.shell.send(&mut self.layer, press)
    }

    /// The undo or redo of the action on top of its stack; no action here releases an orbit, so none confirms.
    fn step(&mut self, direction: Direction) -> Receipt {
        let hint = self.layer.undo_hint(direction).expect("an eligible target");
        let row = if direction == Direction::Undo { "session.undo" } else { "session.redo" };
        self.shell.invoke(&mut self.layer, row, json::object([("hint", hint.to_json())])).unwrap()
    }

    fn set_policy(&mut self, policy: &str) -> Receipt {
        let args = json::object([("confirm", Value::Bool(true)), ("policy", text(policy))]);
        self.shell.invoke(&mut self.layer, POLICY_ROW, args).unwrap()
    }

    /// What no refusal may change: the state digest, the revision, the durable log, the policy and the poses.
    fn fixed(&self) -> (String, String, usize, ProtectionMode, Option<String>) {
        let r = self.layer.revision();
        let poses = self.layer.jumbled().map(|jumbled| jumbled.digest(&ctx()));
        (r.digest.clone(), format!("{r:?}"), self.layer.store().log.len(), self.layer.policy(), poses)
    }

    /// Delivers `invocation` from the shell, which must be refused with `expected` and change nothing.
    fn refused(&mut self, invocation: Invocation, expected: &str, what: &str) -> Receipt {
        let before = self.fixed();
        let receipt = self.layer.invoke(&Caller::Shell, invocation);
        assert_eq!(self.fixed(), before, "{what}");
        match &receipt.status {
            Status::Refused(error) if error.code == expected => receipt,
            status => panic!("{what}: expected {expected}, got {status:?}"),
        }
    }
}

/// ADR-D01.12 (revision 6) and D02-01: a word of three menu letters commits whole. The receipt's `pre` and `post` and
/// the revision's digest are pose digests, and `post` is the final poses that the letters reach from the head; the
/// state revision advances once and the mode, the retained state and the other revisions stay. The journal gains one
/// entry, of the draft kind `jumble_word`, with each letter's rotation record in order (the records three
/// `jumble.twist.menu` presses of the same letters journal one by one, which reach the same poses), the literal of the
/// whole word and no recipe, rotation or crossing record. The commit ends the word's preview and leaves no job.
#[test]
fn a_word_commits_whole_as_one_journal_entry() {
    let mut f = entered(&[]);
    let before = f.layer.revision().clone();
    let log = f.layer.store().log.len();
    assert_eq!((log, before.head.as_str()), (1, "e1"));
    let letters = [item(12), item(30), item(45)];
    let word: Vec<Twist> = letters.iter().map(resolved).collect();
    let post = poses(&word);
    assert_ne!(post, before.digest);
    for prefix in 1..word.len() {
        assert_ne!(poses(&word[..prefix]), post, "the word's prefix of {prefix} letters ends elsewhere");
    }

    let receipt = f.word_commit(&letters, &post, &[]);
    let Status::Committed(done) = &receipt.status else { panic!("{:?}", receipt.status) };
    assert_eq!((done.pre.as_str(), done.post.as_str()), (before.digest.as_str(), post.as_str()));
    let after = f.layer.revision().clone();
    assert_eq!(after.mode, JUMBLE_ON_MODE);
    assert_eq!(
        (after.state, after.workspace, after.protection),
        (before.state + 1, before.workspace, before.protection)
    );
    assert_eq!((after.head.as_str(), after.digest.as_str()), ("e2", post.as_str()));
    assert_eq!(done.revision, after);
    assert_eq!(pose_digest(&f.layer), post);
    assert_eq!(receipt.job, None);
    assert!(f.layer.pending_preview().is_none());
    assert_eq!(f.layer.run_jobs(), 0);

    let journal = f.layer.store().log.clone();
    assert_eq!(journal.len(), log + 1, "one journal entry for the whole word");
    let t = &journal[log];
    assert_eq!(
        (t.kind, t.row.as_str(), &t.recipe, &t.rotation, &t.crossing),
        (TransactionKind::JumbleWord, JUMBLE_WORD_ROW, &Value::Null, &None, &None)
    );
    assert_eq!(t.rotations, letters.iter().map(record).collect::<Vec<_>>());
    assert_eq!(t.literal, levels::word_digest(&word));
    assert_eq!((t.pre.as_str(), t.post.as_str(), &t.revision), (before.digest.as_str(), post.as_str(), &after));
    assert!(t.orbits.is_empty() && !t.confirm);

    // The same letters pressed one by one resolve to the same records and reach the same poses in three entries.
    let mut g = entered(&[]);
    for binding in &letters {
        assert!(committed(&g.menu_twist(binding)));
    }
    let moves = &g.layer.store().log[1..];
    assert_eq!(moves.len(), 3);
    assert!(moves.iter().all(|m| m.kind == TransactionKind::JumbleMove));
    assert_eq!(moves.iter().map(|m| m.rotation.clone().expect("a move's rotation")).collect::<Vec<_>>(), t.rotations);
    assert_eq!(g.layer.revision().digest, post);
}

/// ADR-D01.12 (revision 6): one undo takes the whole word back to the head before it, and one redo applies it again.
/// The undo applies the letters' exact inverses in reverse order (its literal is that word's) and reaches the recorded
/// poses before the word; the redo reaches the word's recorded poses. Each is one journal entry and advances the state
/// revision once.
#[test]
fn one_undo_takes_the_word_back_and_one_redo_applies_it_again() {
    let mut f = entered(&[]);
    let start = f.layer.revision().clone();
    let letters = [item(12), item(30), item(45)];
    let word: Vec<Twist> = letters.iter().map(resolved).collect();
    let post = poses(&word);
    assert!(committed(&f.word_commit(&letters, &post, &[])));
    let log = f.layer.store().log.len();

    let undo = f.step(Direction::Undo);
    let Status::Committed(back) = &undo.status else { panic!("{:?}", undo.status) };
    assert_eq!((back.pre.as_str(), back.post.as_str()), (post.as_str(), start.digest.as_str()));
    let r = f.layer.revision().clone();
    assert_eq!(
        (r.head.as_str(), r.digest.as_str(), r.state),
        (start.head.as_str(), start.digest.as_str(), start.state + 2)
    );
    assert_eq!(pose_digest(&f.layer), start.digest);
    let journal = f.layer.store().log.clone();
    assert_eq!(journal.len(), log + 1, "one entry takes the whole word back");
    let inverses: Vec<Twist> = word.iter().rev().map(inverse).collect();
    assert_eq!((journal[log].kind, &journal[log].literal), (TransactionKind::Undo, &levels::word_digest(&inverses)));

    let redo = f.step(Direction::Redo);
    let Status::Committed(again) = &redo.status else { panic!("{:?}", redo.status) };
    assert_eq!((again.pre.as_str(), again.post.as_str()), (start.digest.as_str(), post.as_str()));
    let r = f.layer.revision().clone();
    assert_eq!((r.head.as_str(), r.digest.as_str(), r.state), ("e2", post.as_str(), start.state + 3));
    assert_eq!(pose_digest(&f.layer), post);
    let journal = f.layer.store().log.clone();
    assert_eq!(journal.len(), log + 2, "one entry applies the whole word again");
    assert_eq!(
        (journal[log + 1].kind, &journal[log + 1].literal),
        (TransactionKind::Redo, &levels::word_digest(&word))
    );
}

/// KN5.23 and FP.31's reopen for the draft kind `jumble_word`: a reopen with the menu pinned replays the word's
/// recorded rotations in order from the head's poses, reaches its recorded poses and restores the revision; the same
/// holds for the log read back from its journal form, and after the word's undo and redo, which the reopened session
/// can take back again with one undo. A journal edited at the word (a letter dropped, no letters, another row, the
/// menu's identity among the letters) reopens in read-only recovery before it.
#[test]
fn a_reopen_replays_the_word_in_order() {
    let mut f = entered(&[]);
    let start = f.layer.revision().clone();
    let letters = [item(12), item(30), item(45)];
    let post = poses_of(&letters);
    assert!(committed(&f.word_commit(&letters, &post, &[])));

    let g = reopen_store(f.layer.store().clone());
    assert!(g.layer.recovery().is_none(), "{:?}", g.layer.recovery());
    assert_eq!(restored(&g.layer), restored(&f.layer));
    assert_eq!(pose_digest(&g.layer), post);

    let mut store = f.layer.store().clone();
    store.log =
        store.log.iter().map(|t| Transaction::from_json(&t.to_json()).expect("the journal form reads")).collect();
    assert_eq!(store.log, f.layer.store().log);
    let g = reopen_store(store);
    assert!(g.layer.recovery().is_none(), "{:?}", g.layer.recovery());
    assert_eq!((restored(&g.layer), pose_digest(&g.layer)), (restored(&f.layer), post.clone()));

    assert!(committed(&f.step(Direction::Undo)));
    let g = reopen_store(f.layer.store().clone());
    assert!(g.layer.recovery().is_none(), "{:?}", g.layer.recovery());
    assert_eq!((restored(&g.layer), pose_digest(&g.layer)), (restored(&f.layer), start.digest.clone()));
    assert!(committed(&f.step(Direction::Redo)));
    let mut g = reopen_store(f.layer.store().clone());
    assert!(g.layer.recovery().is_none(), "{:?}", g.layer.recovery());
    assert_eq!((restored(&g.layer), pose_digest(&g.layer)), (restored(&f.layer), post.clone()));
    assert!(committed(&g.step(Direction::Undo)));
    assert_eq!(pose_digest(&g.layer), start.digest);

    let identity = record(&item(0));
    let edits: [(&str, Box<dyn Fn(&mut Transaction)>, &str); 4] = [
        ("a word without its last letter", Box::new(|t| drop(t.rotations.pop())), code::READ_ONLY_RECOVERY),
        ("a word with no letters", Box::new(|t| t.rotations.clear()), code::READ_ONLY_RECOVERY),
        (
            "a word under the menu twist's row",
            Box::new(|t| t.row = JUMBLE_TWIST_ROW.to_owned()),
            code::READ_ONLY_RECOVERY,
        ),
        (
            "a word with the menu's identity",
            Box::new(move |t| t.rotations.insert(1, identity.clone())),
            code::UNADMITTED_JOURNAL_ACTION,
        ),
    ];
    for (what, edit, expected) in edits {
        let mut store = f.layer.store().clone();
        assert_eq!(store.log[1].kind, TransactionKind::JumbleWord);
        edit(&mut store.log[1]);
        let h = reopen_store(store);
        assert_eq!(h.layer.recovery().map(|error| error.code), Some(expected), "{what}");
        let r = h.layer.revision();
        assert_eq!((r.head.as_str(), r.digest.as_str(), r.state), ("e1", start.digest.as_str(), start.state), "{what}");
        assert_eq!(pose_digest(&h.layer), start.digest, "{what}");
    }
}

/// The journal form (draft): `rotations` is named only on a `jumble_word`, which always carries a non-empty list of
/// rotation records and no `rotation`, no recipe and no confirmation; every other kind reads as before and never names
/// it. A transaction that breaks this does not read. The word may name its provenance `block`, which a crossing and a
/// menu twist never do.
#[test]
fn the_journal_form_names_rotations_only_for_a_word() {
    let mut f = entered(&[]);
    let letters = [item(12), item(30)];
    assert!(committed(&f.word_commit(&letters, &poses_of(&letters), &[])));
    assert!(committed(&f.menu_twist(&item(45))));
    let log = f.layer.store().log.clone();
    let kinds: Vec<TransactionKind> = log.iter().map(|t| t.kind).collect();
    assert_eq!(kinds, [TransactionKind::Crossing, TransactionKind::JumbleWord, TransactionKind::JumbleMove]);
    let (word, single) = (log[1].to_json(), log[2].to_json());
    assert_eq!(word.get("kind"), Some(&text("jumble_word")));
    assert_eq!(word.get("rotations"), Some(&Value::Array(log[1].rotations.clone())));
    assert_eq!(word.get("rotation"), None);
    assert_eq!(Transaction::from_json(&word).as_ref(), Some(&log[1]));
    for t in [&log[0], &log[2]] {
        assert_eq!(t.to_json().get("rotations"), None, "{:?}", t.kind);
        assert_eq!(Transaction::from_json(&t.to_json()).as_ref(), Some(t));
    }
    let rotation = single.get("rotation").cloned().expect("a move's rotation");
    let cases = [
        ("a word without its rotations", with(&word, "rotations", None)),
        ("a word with an empty list", with(&word, "rotations", Some(Value::Array(Vec::new())))),
        ("a word with a record that does not read", with(&word, "rotations", Some(Value::Array(vec![Value::Int(1)])))),
        ("a word with a rotation too", with(&word, "rotation", Some(rotation.clone()))),
        ("a word with a recipe", with(&word, "recipe", Some(Value::Array(Vec::new())))),
        ("a word that confirms", with(&word, "confirm", Some(Value::Bool(true)))),
        ("a move with rotations", with(&single, "rotations", Some(Value::Array(vec![rotation.clone()])))),
        ("a crossing with rotations", with(&log[0].to_json(), "rotations", Some(Value::Array(vec![rotation])))),
    ];
    for (what, value) in cases {
        assert_eq!(Transaction::from_json(&value), None, "{what}");
    }
    let kept = Transaction::from_json(&with(&word, "block", Some(text("{}\n")))).expect("a word with its block");
    assert_eq!((kept.block.as_deref(), kept.commits_word()), (Some("{}\n"), true));
    let reset = with(&word, "row", Some(text("session.reset")));
    assert!(Transaction::from_json(&reset).is_some_and(|reset| !reset.commits_word()), "a reset goes back to solved");
    assert_eq!(Transaction::from_json(&with(&reset, "block", Some(text("{}\n")))), None, "a reset with a block");
    for t in [&log[0], &log[2]] {
        assert_eq!(Transaction::from_json(&with(&t.to_json(), "block", Some(text("{}\n")))), None, "{:?}", t.kind);
        assert!(!t.commits_word(), "{:?}", t.kind);
    }
}

/// ADR-D01.12 (revision 6) with Jumble off or no pinned menu: availability and the press answer
/// `KN5:input.menu_word_needs_jumble_on` with Jumble off (retained items too: the row commits words with Jumble on
/// only) and `KN5:input.row_not_built` without the host's pinned menu, before any token is spent, and change nothing.
/// A press without its user-action token is refused too: the row runs only on the solver's action (KN5.15). After the
/// crossing the same word commits.
#[test]
fn jumble_off_and_no_menu_refuse_and_change_nothing() {
    let letters = [item(12), item(30)];
    let post = poses_of(&letters);
    let mut f = unpinned(&[]);
    assert_eq!(f.layer.availability(JUMBLE_WORD_ROW).unwrap_err().code, code::ROW_NOT_BUILT);
    let press = f.press_word(&letters, &post, &[]);
    f.refused(press, code::ROW_NOT_BUILT, "no pinned menu");

    let mut f = fixture(&[]);
    assert_eq!(f.layer.availability(JUMBLE_WORD_ROW).unwrap_err().code, MENU_WORD_NEEDS_JUMBLE_ON);
    let press = f.press_word(&letters, &post, &[]);
    f.refused(press, MENU_WORD_NEEDS_JUMBLE_ON, "Jumble off");
    let press = f.press_word(&[item(1), item(2)], &post, &[]);
    f.refused(press, MENU_WORD_NEEDS_JUMBLE_ON, "retained items with Jumble off");

    assert!(committed(&f.enter()));
    assert_eq!(f.layer.availability(JUMBLE_WORD_ROW).unwrap_err().code, code::NO_FRESH_PREVIEW);
    let mut press = f.press_word(&letters, &post, &[]);
    assert_eq!(f.layer.availability(JUMBLE_WORD_ROW), Ok(()));
    press.token = None;
    f.refused(press, code::TOKEN_INVALID, "no token");
    assert!(committed(&f.word_commit(&letters, &post, &[])));
}

/// EV4.14 and LI.6 for the word: a `revision` argument that is not the head revision, and a press whose token was
/// minted before a move or a protection change, are refused with `KN5:stale.revision_changed` and change nothing.
#[test]
fn a_stale_revision_refuses_and_changes_nothing() {
    let mut f = entered(&[]);
    let letters = [item(12), item(30)];
    let old = f.layer.revision().to_json();
    assert!(committed(&f.menu_twist(&item(45))));
    let post = poses(&[resolved(&item(45)), resolved(&item(12)), resolved(&item(30))]);
    let press = f.prepared(word_args(&letters, &old, &post, &[]));
    f.refused(press, code::REVISION_CHANGED, "the revision before the last move");

    let press = f.press_word(&letters, &post, &[]);
    assert!(committed(&f.menu_twist(&item(13))));
    f.refused(press, code::REVISION_CHANGED, "a press prepared before a move");

    let post = poses(&[resolved(&item(45)), resolved(&item(13)), resolved(&item(12)), resolved(&item(30))]);
    let press = f.press_word(&letters, &post, &[]);
    assert!(completed(&f.set_policy("strict")));
    f.refused(press, code::REVISION_CHANGED, "a press prepared before a protection change");
    assert!(committed(&f.word_commit(&letters, &post, &[])));
}

/// KN3.7, KN3.8 and JI.35 for each letter: a letter that does not read or does not resolve against the pinned menu at
/// its cap, as `jumble.twist.menu` resolves it, refuses the whole word with that row's code before any token is spent,
/// wherever it stands in the word, and so does a malformed argument (`KN5:input.argument_form`). Nothing changes, and
/// after them all the word commits.
#[test]
fn a_letter_that_does_not_resolve_refuses_the_whole_word() {
    let mut f = entered(&[]);
    let now = f.layer.revision().to_json();
    let (a, b) = (item(12), item(30));
    let post = poses_of(&[a.clone(), b.clone()]);
    let good = word_args(&[a.clone(), b.clone()], &now, &post, &[]);
    let middle = |middle: Value| with(&good, "letters", Some(Value::Array(vec![letter(&a), middle, letter(&b)])));
    let edited = |name: &str, value: Option<Value>| {
        let Value::Object(mut fields) = letter(&item(13)) else { panic!("a letter is an object") };
        let Some(Value::Object(mut inner)) = fields.get("letter").cloned() else { panic!("a letter object") };
        match value {
            Some(value) => inner.insert(name.to_owned(), value),
            None => inner.remove(name),
        };
        fields.insert("letter".to_owned(), Value::Object(inner));
        Value::Object(fields)
    };
    let free = Binding {
        request: wire::cayley_request(["0:0", "0:0", "0:0"]),
        cap: 0,
        operation: Operation::Free { n: 1, d: 1 },
        menu: None,
    };
    let quarter = Binding {
        request: wire::cayley_request(["1:0", "0:0", "0:0"]),
        cap: 0,
        operation: Operation::MenuDirect,
        menu: Some(pin(ORDER)),
    };
    let malformed = ROTATION_REQUEST_MALFORMED;
    let cases = vec![
        ("no letters", with(&good, "letters", Some(Value::Array(Vec::new()))), code::ARGUMENT_FORM),
        ("letters that are not a list", with(&good, "letters", Some(letter(&a))), code::ARGUMENT_FORM),
        ("a letter that is text", middle(text("M|1")), code::ARGUMENT_FORM),
        ("a letter without its cap", middle(with(&letter(&item(13)), "cap", None)), code::ARGUMENT_FORM),
        (
            "a letter with a revision",
            middle(with(&letter(&item(13)), "revision", Some(now.clone()))),
            code::ARGUMENT_FORM,
        ),
        ("a letter without its menu", middle(edited("menu", None)), malformed),
        ("a letter with its own cap", middle(edited("cap", Some(Value::Int(0)))), malformed),
        ("a negative cap", middle(with(&letter(&item(13)), "cap", Some(Value::Int(-1)))), malformed),
        ("an index outside the menu", middle(letter(&item(60))), malformed),
        ("a free binding", middle(letter(&free)), MENU_BINDING_MISMATCH),
        (
            "another menu's order",
            middle(letter(&Binding { menu: Some(pin(REVERSED_ORDER)), ..item(13) })),
            MENU_BINDING_MISMATCH,
        ),
        ("a direct rotation off the menu", middle(letter(&quarter)), TWIST_OFF_MENU),
        ("the identity item", middle(letter(&item(0))), RECIPE_SHAPE),
        ("no post", with(&good, "post", None), code::ARGUMENT_FORM),
        ("a post that is a number", with(&good, "post", Some(Value::Int(1))), code::ARGUMENT_FORM),
        ("orbits that are not a list", with(&good, "orbits", Some(Value::Int(3))), code::ARGUMENT_FORM),
        ("a negative orbit", with(&good, "orbits", Some(orbit_list(&[-1]))), code::ARGUMENT_FORM),
        ("a revision that is text", with(&good, "revision", Some(text("now"))), code::ARGUMENT_FORM),
        ("an argument the row does not take", with(&good, "cap", Some(Value::Int(0))), code::ARGUMENT_FORM),
    ];
    for (what, args, expected) in cases {
        let press = f.prepared(args);
        f.refused(press, expected, what);
    }
    assert!(committed(&f.word_commit(&[a, b], &post, &[])));
}

/// The protected orbits the word's preview was judged under must be the session's protected set, compared as sets: an
/// orbit more, one fewer or another is refused with `KN5:stale.revision_changed` (draft) and changes nothing. The same
/// set repeated passes on to the protection check.
#[test]
fn another_protected_set_refuses_and_changes_nothing() {
    let letters = [item(12), item(30)];
    let post = poses_of(&letters);
    let mut f = entered(&[]);
    let press = f.press_word(&letters, &post, &[5]);
    f.refused(press, code::REVISION_CHANGED, "an orbit the session does not protect");

    let mut f = entered(&[3]);
    for (orbits, what) in [(&[][..], "no orbit"), (&[3, 4][..], "one orbit more"), (&[4][..], "another orbit")] {
        let press = f.press_word(&letters, &post, orbits);
        f.refused(press, code::REVISION_CHANGED, what);
    }
    let press = f.press_word(&letters, &post, &[3, 3]);
    f.refused(press, PIECE_WOULD_MOVE, "the same set, repeated");
}

/// Finding B5 for the word (the owner's reading of 18 November 2026): the word is derived from the head's value under
/// the policy in force with the pieces that carry the protected orbits as pose-protected pieces, as `jumble.twist.menu`
/// derives a move. A word that would move a protected piece is the engine's `KN2:protection.piece_would_move` and
/// changes nothing. Net judges the word's end, so a word whose letters bring every piece home commits whole; Strict
/// judges every letter, so the same word is refused at its first letter, as the menu twist alone is.
#[test]
fn a_word_that_moves_a_protected_orbit_refuses_under_the_policy_in_force() {
    let mut f = entered(&[3]);
    let start = f.layer.revision().digest.clone();
    let letters = [item(12), item(30)];
    let press = f.press_word(&letters, &poses_of(&letters), &[3]);
    f.refused(press, PIECE_WOULD_MOVE, "Net: the word's end moves orbit 3");
    let back = item_of(&inverse(&resolved(&item(12))));
    let there_and_back = [item(12), back];
    assert_eq!(poses_of(&there_and_back), start);

    let receipt = f.word_commit(&there_and_back, &start, &[3]);
    assert!(committed(&receipt), "Net: the word's end keeps orbit 3: {:?}", receipt.status);
    assert_eq!((f.layer.revision().digest.as_str(), f.layer.revision().head.as_str()), (start.as_str(), "e2"));

    assert!(completed(&f.set_policy("strict")));
    let press = f.press_word(&there_and_back, &start, &[3]);
    f.refused(press, PIECE_WOULD_MOVE, "Strict: the first letter moves orbit 3");
    let press = f.press_twist(&item(12));
    f.refused(press, PIECE_WOULD_MOVE, "the menu twist of the first letter");
}

/// The final state's digest must be `post`: a digest of no state, of the word's first two letters or of the head is
/// refused with `KN5:consistency.state_hash_mismatch` (draft) after the derivation, and changes nothing.
#[test]
fn a_digest_mismatch_refuses_and_changes_nothing() {
    let mut f = entered(&[]);
    let letters = [item(12), item(30), item(45)];
    let word: Vec<Twist> = letters.iter().map(resolved).collect();
    let post = poses(&word);
    let head = f.layer.revision().digest.clone();
    for (expected, what) in
        [("0".repeat(64), "no state"), (poses(&word[..2]), "the first two letters"), (head, "the head")]
    {
        let press = f.press_word(&letters, &expected, &[]);
        f.refused(press, code::STATE_HASH_MISMATCH, what);
    }
    assert!(committed(&f.word_commit(&letters, &post, &[])));
}

/// CT-LI-05 for the word: it commits whole or not at all. A write the store rolls back fails the press and leaves the
/// poses, the revision and the journal as they were, with no letter applied, and the next press commits. A write whose
/// fate the store cannot tell holds the layer in read-only recovery with nothing applied until a restart settles it,
/// which adopts the whole word when the write happened and nothing when it did not.
#[test]
fn a_store_fault_commits_no_letter() {
    let letters = [item(12), item(30), item(45)];
    let post = poses_of(&letters);
    let mut f = entered(&[]);
    let (before, log) = (restored(&f.layer), f.layer.store().log.len());
    f.layer.store_mut().inject.push_back(Fate::RolledBack(Error::new("PS1:io.injected", "injected rollback")));
    let receipt = f.word_commit(&letters, &post, &[]);
    assert!(matches!(receipt.status, Status::Failed(_)), "{:?}", receipt.status);
    assert_eq!((restored(&f.layer), f.layer.store().log.len()), (before.clone(), log));
    assert_eq!(pose_digest(&f.layer), before.3);
    assert!(f.layer.recovery().is_none());
    assert!(committed(&f.word_commit(&letters, &post, &[])));
    assert_eq!((f.layer.store().log.len(), pose_digest(&f.layer)), (log + 1, post.clone()));

    for written in [false, true] {
        let mut f = entered(&[]);
        let (before, log) = (restored(&f.layer), f.layer.store().log.len());
        f.layer.store_mut().inject.push_back(Fate::Unknown);
        f.layer.store_mut().unknown_writes = written;
        let receipt = f.word_commit(&letters, &post, &[]);
        assert_eq!(receipt.status, Status::UnknownOutcome, "{written}");
        assert!(f.layer.recovery().is_some(), "{written}");
        assert_eq!((restored(&f.layer), pose_digest(&f.layer)), (before.clone(), before.3.clone()), "{written}");
        f.layer.restart(Secret::fixed([8; 32]));
        f.shell.restart(Secret::fixed([8; 32]));
        assert!(f.layer.recovery().is_none(), "{written}");
        if written {
            assert_eq!((f.layer.revision().head.as_str(), pose_digest(&f.layer)), ("e2", post.clone()), "{written}");
            assert_eq!(f.layer.store().log.len(), log + 1);
            assert_eq!(f.layer.store().log[log].kind, TransactionKind::JumbleWord);
            let outcome = f.layer.outcome(&receipt.command, &receipt.request).unwrap();
            assert!(committed(&outcome), "{:?}", outcome.status);
        } else {
            assert_eq!((restored(&f.layer), pose_digest(&f.layer)), (before.clone(), before.3.clone()), "{written}");
            assert_eq!(f.layer.store().log.len(), log);
        }
    }
}
