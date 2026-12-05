//! LP6 B4 through the command layer under policy table version 1 (OV-5): the practice copy is a solving session
//! (BND.15), and a preview whose outcome is the solved state is not excluded (BND.8). The adapter is the runtime's
//! own, `c600_run::boundary::admit_preview_under` with version 1's classes.
//!
//! Evidence kind: source. One run covers one platform; nothing here is Windows/DirectX evidence.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use c600_command::{
    code, CommandLayer, Completion, CompletionKind, Error, HeadlessFrames, MemoryStore, Profile as SessionProfile,
    Provenance, Receipt, Secret, Shell, Status, Table, RECORD_ROW,
};
use c600_digest::sha256;
use c600_kernel::json::{self, Value};
use c600_kernel::{Derivation, Kernel};
use c600_run::boundary::{admit_preview_under, BoundaryPolicy, Pins, Store};
use c600_run::provenance::{self, Author, Json, Pin, Producer, Profile};
use std::collections::{BTreeMap, BTreeSet};

const SECRET: [u8; 32] = [7; 32];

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

// ----- blocks -----

/// FP.18's fixture capability contract and a checker pin, both held by the policy in these tests.
fn pins() -> Pins {
    Pins { contracts: vec![contract()], checkers: vec![Pin::of("m1-draft", b"c600-check fixture\n")] }
}

fn contract() -> Pin {
    Pin::of("fixture-1", b"p3 fixture capability contract 1\n")
}

fn canonical(block: &Json) -> Vec<u8> {
    provenance::canonical(block)
}

fn with(block: Json, key: &str, value: Json) -> Json {
    let Json::Object(mut fields) = block else { panic!("a block is an object") };
    fields.insert(key.into(), value);
    Json::Object(fields)
}

fn parts(digests: &[[u8; 32]]) -> Json {
    Json::List(digests.iter().map(|d| provenance::digest_ref("content", d)).collect())
}

/// The block of a program's output that took in `taken` (BND.22, BND.24).
fn program(author: Author, profile: Profile, taken: &[[u8; 32]]) -> Vec<u8> {
    let producer = Producer {
        contract: contract(),
        checker: pins().checkers.first().cloned(),
        author,
        module: sha256(b"a tool's module"),
        entry: "save".into(),
        profile,
    };
    canonical(&provenance::program(&producer, false, taken))
}

/// A hand-entered word (BND.23) that lists `taken` in `parts`, as a draft insertion or a composition does (BND.24).
fn manual(taken: &[[u8; 32]]) -> Vec<u8> {
    canonical(&with(provenance::manual(&contract()), "parts", parts(taken)))
}

/// An imported 0.4 macro (BND.23, FP.18).
fn imported_macro() -> Vec<u8> {
    canonical(&provenance::import(&contract(), b"[{\"kind\":\"word\",\"moves\":[1,-1]}]"))
}

// ----- policy table version 1 -----

/// Policy table version 1's classes as OV-5 states them: `own` and `forked_built_in` admitted, `imported` and
/// `unknown` withheld. `c600-run`'s `tests/conformance_bnd.rs` fills the same fields from `c600_check::PolicyTable`;
/// preview admission reads only `admitted` and `fixed_lists`.
fn v1() -> BoundaryPolicy {
    let names = |names: [&str; 2]| names.into_iter().map(String::from).collect();
    BoundaryPolicy {
        identity: "81f51f5d602ae791466f7724f53a4b10e08d2b80182c176abe23f7c32a14ca06".into(),
        admitted: names(["own", "forked_built_in"]),
        withheld: names(["imported", "unknown"]),
        state_independent_rows: BTreeSet::new(),
        // This fixture runs no program boundary; the engine-read rule is exercised in `c600-run` and `c600-module`.
        admitted_rows: BTreeSet::new(),
        fixed_lists: BTreeSet::new(),
        fixed_object_sets: BTreeSet::new(),
    }
}

/// The host's provenance adapter under version 1: `admit_preview_under` over the blocks the host keeps. It gives the
/// layer each word's recursive part blocks to keep with the write ([`Provenance::parts`]) and reads them back at
/// admission ([`Provenance::admit_kept`]), so a restore with a fresh adapter that holds nothing exercises the
/// session's own copy of the parts (CT-BND-27).
#[derive(Clone)]
struct Adapter {
    pins: Pins,
    policy: BoundaryPolicy,
    kept: Arc<Mutex<Store>>,
}

impl Adapter {
    fn keep(&self, block: &[u8]) -> [u8; 32] {
        self.kept().keep(block)
    }

    fn kept(&self) -> MutexGuard<'_, Store> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Provenance for Adapter {
    fn check(&self, block: &[u8]) -> Result<(), Error> {
        provenance::read(block).map(|_| ()).map_err(|code| Error::new(code, "the block does not read (PS1.16)"))
    }

    fn admit(&self, block: &[u8]) -> Result<(), Error> {
        admit_preview_under(block, &self.kept(), &self.pins, &self.policy)
            .map_err(|refusal| Error::new(refusal.code, refusal.detail))
    }

    fn parts(&self, block: &[u8]) -> Vec<String> {
        let held = self.kept().blocks.clone();
        let (mut found, mut pending) = (Vec::new(), vec![block.to_vec()]);
        while let Some(current) = pending.pop() {
            let Ok(read) = provenance::read(&current) else { continue };
            for digest in provenance::field::parts(&read) {
                if let Some(part) = held.get(&digest) {
                    let text = String::from_utf8(part.clone()).unwrap();
                    if !found.contains(&text) {
                        found.push(text);
                        pending.push(part.clone());
                    }
                }
            }
        }
        found
    }

    fn admit_kept(&self, block: &[u8], kept: &BTreeMap<String, String>) -> Result<(), Error> {
        let mut store = self.kept().clone();
        for text in kept.values() {
            store.keep(text.as_bytes());
        }
        admit_preview_under(block, &store, &self.pins, &self.policy)
            .map_err(|refusal| Error::new(refusal.code, refusal.detail))
    }
}

// ----- the session -----

struct Fixture {
    layer: CommandLayer,
    shell: Shell,
    frames: HeadlessFrames,
    adapter: Adapter,
}

/// A practice copy as a host starts one: the full model at `start`, in the solving profile (OV-5: the practice copy
/// is a solving session, BND.15), on H-08's table with the draft rows, with the version-1 adapter.
fn practice_copy(start: c600_kernel::Snapshot) -> Fixture {
    session(start, Some(SessionProfile::Solving))
}

/// A session at `start` with the version-1 adapter: `Some(profile)` through `CommandLayer::new_with_profile`, as a
/// host starts a practice copy or another profile, and `None` through `CommandLayer::new`, an ordinary session.
fn session(start: c600_kernel::Snapshot, profile: Option<SessionProfile>) -> Fixture {
    let k = kernel();
    let protected = k.protected_set(&[]).unwrap();
    let table = Table::h08().with_drafts();
    let store = MemoryStore::default();
    let secret = Secret::fixed(SECRET);
    let mut layer = match profile {
        Some(profile) => CommandLayer::new_with_profile(k, table, secret, store, "practice", start, protected, profile),
        None => CommandLayer::new(k, table, secret, store, "ordinary", start, protected),
    };
    let adapter = Adapter { pins: pins(), policy: v1(), kept: Arc::default() };
    layer.set_provenance(Box::new(adapter.clone()));
    Fixture { layer, shell: Shell::new(Secret::fixed(SECRET), "shell"), frames: HeadlessFrames::new(), adapter }
}

fn letters(moves: &[i64]) -> Value {
    Value::Array(moves.iter().map(|&letter| Value::Int(letter)).collect())
}

fn text(s: &str) -> Value {
    Value::String(s.to_owned())
}

fn record_draft(name: &str) -> Value {
    json::object([("draft", json::object([("record", text(name))]))])
}

fn ready(receipt: &Receipt) -> bool {
    matches!(receipt.status, Status::Completed(Completion { kind: CompletionKind::PreviewReady, .. }))
}

impl Fixture {
    fn write(&mut self, name: &str, moves: &[i64], block: &[u8]) {
        let block = text(std::str::from_utf8(block).unwrap());
        let args = json::object([("payload", letters(moves)), ("provenance", block), ("record", text(name))]);
        let receipt = self.shell.invoke(&mut self.layer, RECORD_ROW, args).unwrap();
        assert!(receipt.status.code().is_none(), "the write of {name}: {:?}", receipt.status);
    }

    /// `operation.preview` of record `name`: the job's ID when admitted and built, or the refusal's code.
    fn preview(&mut self, name: &str) -> Result<u64, &'static str> {
        self.preview_why(name).map_err(|(code, _)| code)
    }

    /// [`Fixture::preview`] with the refusal's reason, its detail, which the shell shows (ADR-D01.8).
    fn preview_why(&mut self, name: &str) -> Result<u64, (&'static str, String)> {
        let receipt = self.shell.invoke(&mut self.layer, "operation.preview", record_draft(name)).unwrap();
        match receipt.status {
            Status::Running(job) => {
                assert_eq!(self.layer.run_jobs(), 1);
                let done = self.layer.outcome(&receipt.command, &receipt.request).unwrap();
                assert!(ready(&done), "{name}: {:?}", done.status);
                Ok(job)
            }
            Status::Refused(error) => {
                assert_eq!(self.layer.run_jobs(), 0, "{name}: a refusal takes no job");
                Err((error.code, error.detail))
            }
            status => panic!("{name}: {status:?}"),
        }
    }

    /// Presents and commits the preview `id` with the shell's token, as the solver's key does (BND.29).
    fn commit(&mut self, id: u64) {
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        let args = json::object([("preview", Value::Int(id as i64))]);
        let receipt = self.shell.invoke(&mut self.layer, "operation.execute", args).unwrap();
        assert!(receipt.status.code().is_none(), "the commit: {:?}", receipt.status);
    }
}

/// The word that undoes `moves`, checked against the kernel: from `start` it reaches solved.
fn completing(start: &c600_kernel::Snapshot, moves: &[i64]) -> Vec<i64> {
    let undo: Vec<i64> = moves.iter().rev().map(|&m| -m).collect();
    let k = kernel();
    let none = k.protected_set(&[]).unwrap();
    match k.derive(start, &k.word(&undo).unwrap(), &none).unwrap() {
        Derivation::Derived(derived) => assert_eq!(derived.state.digest(), k.solved().digest(), "the fixture"),
        Derivation::Refused(refused) => panic!("the fixture's word: {:?}", refused.refusal),
    }
    undo
}

fn scrambled(moves: &[i64]) -> c600_kernel::Snapshot {
    let k = kernel();
    let none = k.protected_set(&[]).unwrap();
    match k.derive(&k.solved(), &k.word(moves).unwrap(), &none).unwrap() {
        Derivation::Derived(derived) => derived.state,
        Derivation::Refused(refused) => panic!("the scramble: {:?}", refused.refusal),
    }
}

const SCRAMBLE: [i64; 3] = [1, 2, 5];

/// B4, OV-5 "the practice copy is a solving session" (BND.15) with CT-BND-26 to CT-BND-28's cases through the layer.
/// - A practice copy is started in the solving profile and reopens in it, as a research session reopens in research,
///   so the profile is recorded and not the default for a journal without one.
/// - One policy covers it. Under version 1 its `operation.preview` admits an `own` and a `forked_built_in` tool's word,
///   directly, nested in `parts` and two levels deep (CT-BND-26).
/// - It refuses with `LG3:capability.not_granted` an `imported` or `unknown` tool's word, directly, nested and two
///   levels deep (CT-BND-26). It refuses a part whose content is missing, at the top and behind a stored part
///   (CT-BND-28), a block whose `author` is garbled, and research output (BND.61). A garbled block never reads as
///   manual or built-in.
/// - Each refusal shows a reason that names its cause (ADR-D01.8).
/// - After a reopen with a fresh adapter that holds no block, each restored word gets the same answer. The session's
///   own copy of the recursive parts serves admission (CT-BND-27).
#[test]
fn b4_the_practice_copy_is_a_solving_session() {
    let mut f = practice_copy(scrambled(&SCRAMBLE));
    assert_eq!(f.layer.profile(), SessionProfile::Solving);
    let own = program(Author::Own, Profile::Solving, &[]);
    let forked = program(Author::ForkedBuiltIn, Profile::Solving, &[]);
    let imported = program(Author::Imported, Profile::Solving, &[]);
    let unknown = program(Author::Unknown, Profile::Solving, &[]);
    let deep = |f: &Fixture, block: &[u8]| manual(&[f.adapter.keep(&manual(&[f.adapter.keep(block)]))]);
    let behind_missing = manual(&[f.adapter.keep(&manual(&[[9; 32]]))]);
    let garbled = canonical(&with(provenance::read(&own).unwrap(), "author", Json::text("solver")));
    let granted = Err(code::NOT_GRANTED);
    let words = vec![
        ("an own tool's word", own.clone(), Ok(())),
        ("a forked built-in tool's word", forked.clone(), Ok(())),
        ("an own tool's word as a part", manual(&[f.adapter.keep(&own)]), Ok(())),
        ("a forked tool's word as a part", manual(&[f.adapter.keep(&forked)]), Ok(())),
        ("an own tool's word at depth 2", deep(&f, &own), Ok(())),
        ("a forked tool's word at depth 2", deep(&f, &forked), Ok(())),
        ("an imported tool's word", imported.clone(), granted),
        ("an unknown tool's word", unknown.clone(), granted),
        ("an imported tool's word as a part", manual(&[f.adapter.keep(&imported)]), granted),
        ("an unknown tool's word as a part", manual(&[f.adapter.keep(&unknown)]), granted),
        ("an imported tool's word at depth 2", deep(&f, &imported), granted),
        ("an unknown tool's word at depth 2", deep(&f, &unknown), granted),
        ("a part with no stored content", manual(&[[9; 32]]), granted),
        ("a missing part behind a stored part", behind_missing, granted),
        ("research output", program(Author::Own, Profile::Research, &[]), granted),
        ("an imported 0.4 macro", imported_macro(), Ok(())),
    ];
    for (i, (_, block, _)) in words.iter().enumerate() {
        f.write(&format!("w{i}"), &[1, 2], block);
    }
    let mut reasons = BTreeSet::new();
    for (i, (what, _, expected)) in words.iter().enumerate() {
        let answer = f.preview_why(&format!("w{i}"));
        assert_eq!(answer.as_ref().map(|_| ()).map_err(|(code, _)| *code), *expected, "{what}");
        if let Err((_, reason)) = answer {
            assert!(!reason.is_empty(), "{what}: a refused word shows its reason");
            reasons.insert(reason);
        }
    }
    assert!(reasons.iter().any(|r| r.contains("`imported`")), "{reasons:?}");
    assert!(reasons.iter().any(|r| r.contains("no stored content")), "{reasons:?}");
    assert!(reasons.iter().any(|r| r.contains("research output")), "{reasons:?}");

    // A garbled author reads unknown at the write already (PS1.16), so it never reaches admission as `own`.
    let args = json::object([
        ("payload", letters(&[1, 2])),
        ("provenance", text(std::str::from_utf8(&garbled).unwrap())),
        ("record", text("garbled")),
    ]);
    let receipt = f.shell.invoke(&mut f.layer, RECORD_ROW, args).unwrap();
    assert_eq!(receipt.status.code(), Some(code::PROVENANCE_INCOMPATIBLE), "a garbled author");

    let store = f.layer.store().clone();
    let mut reopened = CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store).unwrap();
    assert_eq!(reopened.profile(), SessionProfile::Solving, "the practice copy reopens as a solving session");
    let fresh = Adapter { pins: pins(), policy: v1(), kept: Arc::default() };
    reopened.set_provenance(Box::new(fresh.clone()));
    let mut f = Fixture {
        layer: reopened,
        shell: Shell::new(Secret::fixed(SECRET), "shell"),
        frames: f.frames,
        adapter: fresh,
    };
    for (i, (what, _, expected)) in words.iter().enumerate() {
        assert_eq!(f.preview(&format!("w{i}")).map(|_| ()), *expected, "restored: {what}");
    }

    // The profile is recorded: a research session reopens as research, not as the default.
    let research = session(scrambled(&SCRAMBLE), Some(SessionProfile::Research));
    let store = research.layer.store().clone();
    let reopened = CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store).unwrap();
    assert_eq!(reopened.profile(), SessionProfile::Research);
}

/// B4, OV-5 "a preview whose outcome is the solved state is not excluded" (BND.8; LQ2 question 1): in a practice copy
/// and in an ordinary session, an own tool's word whose single preview completes the puzzle is admitted, builds its
/// preview and commits on the solver's action, reaching the solved state. The same completing word from an imported
/// tool is refused at admission, for its class and not for its outcome.
#[test]
fn b4_a_completing_preview_is_not_excluded() {
    let start = scrambled(&SCRAMBLE);
    let undo = completing(&start, &SCRAMBLE);
    for (session, profile) in [("practice copy", Some(SessionProfile::Solving)), ("ordinary session", None)] {
        let mut f = self::session(start.clone(), profile);
        f.write("own", &undo, &program(Author::Own, Profile::Solving, &[]));
        f.write("typed", &undo, &manual(&[]));
        f.write("imported", &undo, &program(Author::Imported, Profile::Solving, &[]));
        assert_eq!(f.preview("imported"), Err(code::NOT_GRANTED), "{session}: the class refuses, not the outcome");
        let typed = f.preview("typed").unwrap_or_else(|c| panic!("{session}: a typed completing word: {c}"));
        assert!(f.layer.preview().is_some_and(|p| p.id == typed));
        let id = f.preview("own").unwrap_or_else(|c| panic!("{session}: an own completing word: {c}"));
        assert_ne!(f.layer.revision().digest, kernel().solved().digest(), "{session}: not solved before the commit");
        f.commit(id);
        assert_eq!(f.layer.revision().digest, kernel().solved().digest(), "{session}: the commit reaches solved");
    }
}
