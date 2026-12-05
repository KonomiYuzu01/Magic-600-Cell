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
use std::collections::BTreeSet;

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
        fixed_lists: BTreeSet::new(),
    }
}

/// The host's provenance adapter under version 1: `admit_preview_under` over the blocks the host keeps.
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
    let k = kernel();
    let protected = k.protected_set(&[]).unwrap();
    let table = Table::h08().with_drafts();
    let store = MemoryStore::default();
    let mut layer = CommandLayer::new_with_profile(
        k,
        table,
        Secret::fixed(SECRET),
        store,
        "practice",
        start,
        protected,
        SessionProfile::Solving,
    );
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
                Err(error.code)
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

/// B4, OV-5 "the practice copy is a solving session" (BND.15) with CT-BND-26 to CT-BND-28's cases through the layer:
/// a practice copy is started in the solving profile, records it at its start and reads it back on reopen, and one
/// policy covers it. Under version 1 its `operation.preview` admits an own and a forked built-in tool's word, and
/// refuses with `LG3:capability.not_granted` an imported or unknown tool's word, directly and nested in `parts`
/// (CT-BND-26), a word with a part whose content is missing (CT-BND-28), and research output (BND.61). After a reopen
/// with the same adapter, each restored word gets the same answer (CT-BND-27).
#[test]
fn b4_the_practice_copy_is_a_solving_session() {
    let mut f = practice_copy(scrambled(&SCRAMBLE));
    assert_eq!(f.layer.profile(), SessionProfile::Solving);
    let own = program(Author::Own, Profile::Solving, &[]);
    let imported = program(Author::Imported, Profile::Solving, &[]);
    let words = vec![
        ("an own tool's word", own.clone(), Ok(())),
        ("a forked built-in tool's word", program(Author::ForkedBuiltIn, Profile::Solving, &[]), Ok(())),
        ("a hand-entered word with an own tool's part", manual(&[f.adapter.keep(&own)]), Ok(())),
        ("an imported tool's word", imported.clone(), Err(code::NOT_GRANTED)),
        ("an unknown tool's word", program(Author::Unknown, Profile::Solving, &[]), Err(code::NOT_GRANTED)),
        ("an imported tool's word as a part", manual(&[f.adapter.keep(&imported)]), Err(code::NOT_GRANTED)),
        ("a part with no stored content", manual(&[[9; 32]]), Err(code::NOT_GRANTED)),
        ("research output", program(Author::Own, Profile::Research, &[]), Err(code::NOT_GRANTED)),
        ("an imported 0.4 macro", imported_macro(), Ok(())),
    ];
    for (i, (_, block, _)) in words.iter().enumerate() {
        f.write(&format!("w{i}"), &[1, 2], block);
    }
    for (i, (what, _, expected)) in words.iter().enumerate() {
        assert_eq!(f.preview(&format!("w{i}")).map(|_| ()), *expected, "{what}");
    }

    let store = f.layer.store().clone();
    let mut reopened = CommandLayer::open(kernel(), Table::h08().with_drafts(), Secret::fixed(SECRET), store).unwrap();
    assert_eq!(reopened.profile(), SessionProfile::Solving, "the practice copy reopens as a solving session");
    reopened.set_provenance(Box::new(f.adapter.clone()));
    let mut f = Fixture {
        layer: reopened,
        shell: Shell::new(Secret::fixed(SECRET), "shell"),
        frames: f.frames,
        adapter: f.adapter,
    };
    for (i, (what, _, expected)) in words.iter().enumerate() {
        assert_eq!(f.preview(&format!("w{i}")).map(|_| ()), *expected, "restored: {what}");
    }
}

/// B4, OV-5 "a preview whose outcome is the solved state is not excluded" (BND.8; LQ2 question 1): in a practice copy
/// and in an ordinary session, an own tool's word whose single preview completes the puzzle is admitted, builds its
/// preview and commits on the solver's action, reaching the solved state. The same completing word from an imported
/// tool is refused at admission, for its class and not for its outcome.
#[test]
fn b4_a_completing_preview_is_not_excluded() {
    let start = scrambled(&SCRAMBLE);
    let undo = completing(&start, &SCRAMBLE);
    for session in ["practice copy", "ordinary session"] {
        let mut f = practice_copy(start.clone());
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
