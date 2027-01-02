//! Must never change the bytes of an existing lock or approval, or its closure identity.
//! Must never redirect a literal pin, an old approval, a recorded step or an already bound run.
//! Must never offer a partial, research or unverified module as a replacement target.
//! Must never rewrite outside a managed import, accept stale pins or add a dependency to a fork.
//! Must never drop or alter any shipped export or skip admission of another export.
//! Must never improve an origin by editing or accept incomplete, contradictory or cyclic ancestry.
//! Must never let a host rebuild silently change the author, lineage, mapping or check.

mod support;

use c600_check::Grant;
use c600_digest::sha256;
use c600_library::SOURCE;
use c600_module::code::{CONTRACT_MISMATCH, DEPENDENCY_MISSING, DIGEST_MISMATCH, NOT_GRANTED};
use c600_module::fork::*;
use c600_module::{approve_under, load, Binding, HostPolicy, Identity, RunRequest};
use c600_run::provenance::{hex, Author, Profile};
use c600_run::{boundary::Store, interp::Options, value::Value};
use support::*;

fn caller() -> String {
    module("m", &[], &[("w", SOURCE)], "export fn go() -> Word effects [] { return w.power(word[1], 2); }\n")
}

#[test]
fn original_bytes_are_pinned() {
    let p = package(&caller(), &[SOURCE]);
    let closure = p.verify().unwrap();
    let own = entry("go", Author::Own, Profile::Solving);
    let approval = approve_under(&closure, own.clone(), contract(), checker(), &HostPolicy::v1()).unwrap();
    assert_eq!(
        [hex(&closure.digest), hex(&sha256(&p.lock)), hex(&approval.digest())],
        [
            "d02c6beacf317d9d68dca8844b66506b4e7ed7ac2fc1e36b1afbb7459f1a49e8",
            "de735c48e5b32e31e938247350d049d742f666b59040528190f301fe64150f3a",
            "25e92f9307b77514eabc184fe00b8b6a5b47b533d2cb23bd3603c591ae0a0b5b",
        ]
    );
    // An approval that names version 2 of the policy table is the approval that it was.
    let before = HostPolicy::v1().with_table(c600_check::PolicyTable::v2().unwrap());
    let approval = approve_under(&closure, own, contract(), checker(), &before).unwrap();
    assert_eq!(hex(&approval.digest()), "50d0595442e15b24133068828a052cd1826a868b5767b394f4ed06dd1a4c4780");
}

const FORK: &str = "edition \"6cs-1\";\nmodule my_words requires [];\n\n\
                   export fn power(w: Word, n: Int) -> Word effects [] { return word[2]; }\n";

fn managed() -> Managed<'static> {
    Managed { target: "words", alias: "w", base: sha256(SOURCE.as_bytes()) }
}

fn invoke(binding: &Binding, letters: &[i32]) {
    let request = RunRequest {
        session: &Identity::full(),
        run: "explicit",
        base: "rev-7",
        args: vec![],
        inputs: vec![],
        pins: pins(),
        options: Options::new(WIDE),
    };
    let ran = binding.run(request, &mut Engine::fixture(), &mut Store::default()).unwrap();
    assert_eq!(ran.closure, binding.digest());
    assert_eq!(ran.source, binding.source());
    assert_eq!(ran.outcome.run.output, Some(encoded(&Value::word(letters))));
}

#[test]
fn managed_import_runs_replacement_and_revert() {
    let text = caller();
    let own = Origin::new(text.as_bytes(), Ingress::Local).unwrap();
    let check = |imports: &[Managed], active: &[Active]| {
        let req = Request { root: document(&own, text.as_bytes()), managed: imports, active };
        let p = prepare(req, contract(), checker()).unwrap();
        let c = &p.candidate;
        let binding = activate(&p);
        assert_eq!(binding.digest(), c.digest);
        assert_eq!(binding.reference(), c.reference);
        assert_eq!(binding.approval().entry.author, Author::Own);
        assert_eq!(binding.closure().manifest.dependencies, p.package.effective);
        binding
    };
    let first = check(&[managed()], &[]);
    invoke(&first, &[A, A]);
    let fork = fork_record(FORK.as_bytes());
    let active = [Active { target: "words", document: document(&fork, FORK.as_bytes()) }];
    let changed = check(&[managed()], &active);
    invoke(&changed, &[B]);
    assert_ne!(first.digest(), changed.digest());
    assert_ne!(first.reference(), changed.reference());
    assert_eq!(changed.closure().module_digest("my_words"), Some(sha256(FORK.as_bytes())));
    assert!(changed.approval().modules.contains(&sha256(FORK.as_bytes())));
    assert_eq!(load(changed.closure(), first.approval()).err().unwrap().code, DIGEST_MISMATCH);
    invoke(&first, &[A, A]);
    let reverted = check(&[managed()], &[]);
    invoke(&reverted, &[A, A]);
    assert_eq!(first.digest(), reverted.digest());
    assert_eq!(first.reference(), reverted.reference());
    invoke(&changed, &[B]);
    let literal = check(&[], &active);
    invoke(&literal, &[A, A]);
    assert_eq!(first.approval().bytes(), literal.approval().bytes());
    assert_eq!(literal.closure().lock.bytes(), package(&text, &[SOURCE]).lock);
    assert_eq!(text, caller());
}

fn materialize(root: &[u8], managed: &[Managed], active: &[Active]) -> Result<Materialized, Problem> {
    let own = Origin::new(root, Ingress::Local)?;
    prepare(Request { root: document(&own, root), managed, active }, contract(), checker()).map(|p| p.package)
}

#[test]
fn only_the_managed_token_changes() {
    let base = hex(&managed().base);
    let root = format!("edition \"6cs-1\";\nmodule m requires [];\n# {base}\nimport fixed \"{base}\";\nimport w # \"{base}\"\n  \"{base}\";\nexport fn go() -> Text effects [] {{ return \"{base}\"; }}\n");
    let fork = fork_record(FORK.as_bytes());
    let active = [Active { target: "words", document: document(&fork, FORK.as_bytes()) }];
    let p = materialize(root.as_bytes(), &[managed()], &active).unwrap();
    let expected = root.replace(&format!("  \"{base}\""), &format!("  \"{}\"", hex(&sha256(FORK.as_bytes()))));
    assert_eq!(p.files.entries["src/root.6cs"], expected.as_bytes());
    assert_eq!(p.files.entries["src/dep0.6cs"], SOURCE.as_bytes());
    assert_eq!(p.files.entries["src/dep1.6cs"], FORK.as_bytes());
    assert_eq!(p.effective[0].source, managed().base);
    assert_eq!(p.effective[1].source, sha256(FORK.as_bytes()));
}

#[test]
fn stale_or_ambiguous_imports_are_refused() {
    let root = caller();
    let fork = fork_record(FORK.as_bytes());
    let active = Active { target: "words", document: document(&fork, FORK.as_bytes()) };
    let fail = |imports: &[Managed], active: &[Active]| materialize(root.as_bytes(), imports, active).unwrap_err().code;
    assert_eq!(fail(&[Managed { base: [0; 32], ..managed() }], &[]), DIGEST_MISMATCH);
    assert_eq!(fail(&[Managed { alias: "other", ..managed() }], &[]), DEPENDENCY_MISSING);
    assert_eq!(fail(&[Managed { target: "linalg", ..managed() }], &[]), NOT_GRANTED);
    assert_eq!(fail(&[Managed { target: "absent", ..managed() }], &[]), DEPENDENCY_MISSING);
    assert_eq!(fail(&[managed(), managed()], &[]), CONTRACT_MISMATCH);
    assert_eq!(fail(&[managed()], &[active, active]), CONTRACT_MISMATCH);
    let edited = root.replace(&hex(&managed().base), &"0".repeat(64));
    assert_eq!(materialize(edited.as_bytes(), &[managed()], &[active]).unwrap_err().code, DIGEST_MISMATCH);
    assert_eq!(materialize(edited.as_bytes(), &[], &[active]).unwrap_err().code, DEPENDENCY_MISSING);
    assert_eq!(materialize(&vec![0; MAX_SOURCE + 1], &[], &[]).unwrap_err().code, CONTRACT_MISMATCH);
}

fn document<'a>(record: &'a Origin, bytes: &'a [u8]) -> Document<'a> {
    Document { current: Snapshot { record, bytes }, parents: &[] }
}

fn fork_record(bytes: &[u8]) -> Origin {
    let base = Origin::shipped("words").unwrap();
    document(&base, SOURCE.as_bytes()).fork_as("my_words").unwrap().0.revise(bytes, Ingress::Local).unwrap()
}

fn activate(p: &Prepared) -> Binding {
    let c = &p.candidate;
    assert_eq!(p.modules.active(&c.module), None);
    p.modules.activate_module(&c.module, None, c.digest, c.reference).unwrap();
    p.modules.bind(&c.module, "go").unwrap()
}

#[test]
fn replay_never_substitutes_current_fork() {
    let root = caller();
    let record = Origin::new(root.as_bytes(), Ingress::Local).unwrap();
    let fork = fork_record(FORK.as_bytes());
    let request = Request {
        root: document(&record, root.as_bytes()),
        managed: &[managed()],
        active: &[Active { target: "words", document: document(&fork, FORK.as_bytes()) }],
    };
    let first = prepare(request, contract(), checker()).unwrap();
    let saved = first.receipt();
    let second = recompute(request, &saved, contract(), checker()).unwrap();
    assert_eq!(first.candidate, second.candidate);
    assert_eq!(first.package.lock, second.package.lock);
    assert_eq!(first.modules.policy().unwrap().lineage("my_words"), ["words"]);
    assert_eq!(first.modules.policy(), second.modules.policy());
    let old = activate(&first);
    invoke(&activate(&second), &[B]);
    let reverted = Request { active: &[], ..request };
    assert_eq!(recompute(reverted, &saved, contract(), checker()).err().unwrap().code, DIGEST_MISMATCH);
    invoke(&activate(&prepare(reverted, contract(), checker()).unwrap()), &[A, A]);
    invoke(&old, &[B]);
    let mut forged = saved;
    forged.author = Author::BuiltIn;
    assert_eq!(recompute(request, &forged, contract(), checker()).err().unwrap().code, NOT_GRANTED);
    assert!(recompute(request, &saved, checker(), contract()).is_err());
    let wrong = Origin::new(FORK.as_bytes(), Ingress::Import).unwrap();
    let fake =
        Request { active: &[Active { target: "words", document: document(&wrong, FORK.as_bytes()) }], ..request };
    assert_eq!(prepare(fake, contract(), checker()).err().unwrap().code, NOT_GRANTED);
}

#[test]
fn same_bytes_different_author_invalidates_check() {
    let root = caller();
    let local = Origin::new(root.as_bytes(), Ingress::Local).unwrap();
    let own = Request { root: document(&local, root.as_bytes()), managed: &[], active: &[] };
    let a = prepare(own, contract(), checker()).unwrap();
    let imported = local.revise(root.as_bytes(), Ingress::Import).unwrap();
    let other = Request { root: document(&imported, root.as_bytes()), ..own };
    let b = prepare(other, contract(), checker()).unwrap();
    assert_eq!(a.candidate.digest, b.candidate.digest);
    assert_ne!(a.candidate.reference, b.candidate.reference);
    assert_eq!(recompute(other, &a.receipt(), contract(), checker()).err().unwrap().code, NOT_GRANTED);
    let pasted = local.revise(root.as_bytes(), Ingress::Clipboard).unwrap();
    assert_eq!(
        prepare(Request { root: document(&pasted, root.as_bytes()), ..own }, contract(), checker()).err().unwrap().code,
        NOT_GRANTED
    );
    let original = activate(&a);
    assert_eq!(hex(&original.approval().digest()), "25e92f9307b77514eabc184fe00b8b6a5b47b533d2cb23bd3603c591ae0a0b5b");
    assert_eq!(original.closure().lock.bytes(), package(&root, &[SOURCE]).lock);
    assert_eq!(original.approval().entry.grant, Grant::none());
}

#[test]
fn same_fork_bytes_different_parent_invalidates_both_checks() {
    let root = caller();
    let local = Origin::new(root.as_bytes(), Ingress::Local).unwrap();
    let base = Origin::shipped("words").unwrap();
    let (parent, bytes) = document(&base, SOURCE.as_bytes()).fork_as("parent").unwrap();
    let mut old = None;
    for suffix in ["# one\n", "# two\n"] {
        let rev = [bytes.as_slice(), suffix.as_bytes()].concat();
        let r = parent.revise(&rev, Ingress::Local).unwrap();
        let child = document(&r, &rev).fork_as("my_words").unwrap().0.revise(FORK.as_bytes(), Ingress::Local).unwrap();
        let doc = Document {
            current: Snapshot { record: &child, bytes: FORK.as_bytes() },
            parents: &[Snapshot { record: &r, bytes: &rev }],
        };
        let fork = Request { root: doc, managed: &[], active: &[] };
        let req = Request {
            root: document(&local, root.as_bytes()),
            managed: &[managed()],
            active: &[Active { target: "words", document: doc }],
        };
        let a = prepare(req, contract(), checker()).unwrap();
        let b = prepare(fork, contract(), checker()).unwrap();
        for p in [&a, &b] {
            let policy = p.modules.policy().unwrap();
            assert_eq!(policy.lineage("my_words"), ["parent", "words"]);
            assert!(policy.boundary().fixed_lists.is_empty());
            assert!(policy.boundary().fixed_object_sets.is_empty());
        }
        assert_eq!(b.receipt().author, Author::ForkedBuiltIn);
        let host = recompute(req, &a.receipt(), contract(), checker()).unwrap();
        assert_eq!(host.candidate, a.candidate);
        if let Some((caller, forked)) = old {
            for (request, now, saved) in [(req, &a, caller), (fork, &b, forked)] {
                assert!(recompute(request, &saved, contract(), checker()).is_err());
                assert_eq!(now.candidate.digest, saved.digest);
                assert_ne!(now.candidate.reference, saved.reference);
            }
        }
        old = Some((a.receipt(), b.receipt()));
    }
}

#[test]
fn even_an_unused_fork_export_needs_solving_admission() {
    let extra = format!(
        "{FORK}\nexport fn hidden(t: Target) -> Text effects [snapshot, preview] {{\n\
        let n = read_snapshot<Int>(\"probe\");\n\
        return receipt_id(propose(if(exact_less(0, n), word[1], word[2]), t));\n}}\n"
    );
    let record = fork_record(extra.as_bytes());
    let root = caller();
    let own = Origin::new(root.as_bytes(), Ingress::Local).unwrap();
    let selected = Active { target: "words", document: document(&record, extra.as_bytes()) };
    let req = Request { root: document(&own, root.as_bytes()), managed: &[managed()], active: &[selected] };
    for r in [req, Request { root: selected.document, managed: &[], active: &[] }] {
        let reason = prepare(r, contract(), checker()).err().unwrap();
        assert_eq!(reason.code, NOT_GRANTED);
        assert_eq!(reason.module, "my_words");
        assert_eq!(reason.entry.as_deref(), Some("hidden"));
    }
}

#[test]
fn imported_and_unknown_cannot_gain_preview_or_state_display() {
    for body in [
        "export fn go(t: Target) -> Text effects [preview] { return receipt_id(propose(word[1], t)); }\n",
        "export fn go() -> Int effects [snapshot, view] { let n = read_snapshot<Int>(\"probe\"); let v = publish_view(n); return n; }\n",
    ] {
        let bytes = module("m",&[],&[],body);
        for how in [Ingress::Import,Ingress::Clipboard] {
            let r = Origin::new(bytes.as_bytes(),how).unwrap();
            let req = Request {root:document(&r,bytes.as_bytes()),managed:&[],active:&[]};
            assert_eq!(prepare(req,contract(),checker()).err().unwrap().code,NOT_GRANTED);
        }
    }
}

/// Runs `test` on a small stack in a release build. The checker of a shipped module takes more than a test's own thread has in
/// a build without optimization.
fn on_a_small_stack(test: fn()) {
    let stack = if cfg!(debug_assertions) { 16 << 20 } else { 1 << 20 };
    std::thread::Builder::new().stack_size(stack).spawn(test).unwrap().join().unwrap();
}

#[test]
fn every_offered_copy_checks_as_a_fork_root() {
    on_a_small_stack(offered);
}

fn offered() {
    for (name, row) in catalogue() {
        if row.ruling.is_err() {
            continue;
        }
        let shipped = Origin::shipped(name).unwrap();
        let (record, bytes) = document(&shipped, row.source).fork_as("my_copy").unwrap();
        let input = Request { root: document(&record, &bytes), managed: &[], active: &[] };
        let a = prepare(input, contract(), checker()).unwrap_or_else(|e| panic!("{name} {e:?}"));
        assert_eq!(a.receipt().author, Author::ForkedBuiltIn);
        assert_eq!(a.modules.policy().unwrap().lineage("my_copy"), [name.as_str()]);
    }
}

#[test]
fn a_readable_non_library_source_cannot_be_a_literal_solver_dependency() {
    let source = std::str::from_utf8(catalogue()["full_600_cell"].source).unwrap();
    let root = module("m", &[], &[("tools", source)], "export fn go() -> Int effects [] { return 0; }\n");
    let bad = materialize(root.as_bytes(), &[], &[]).unwrap_err();
    assert_eq!(bad.code, NOT_GRANTED);
    assert_eq!(bad.module, "full_600_cell");
}

#[test]
fn bounds_apply_before_resolution() {
    let root = caller();
    assert_eq!(materialize(root.as_bytes(), &[managed(); 33], &[]).unwrap_err().code, CONTRACT_MISMATCH);
    let alias = "a".repeat(129);
    assert_eq!(
        materialize(root.as_bytes(), &[Managed { alias: &alias, ..managed() }], &[]).unwrap_err().code,
        CONTRACT_MISMATCH
    );
    let deep = module(
        "m",
        &[],
        &[],
        &format!("export fn go() -> Int effects [] {{ return {}0{}; }}\n", "f(".repeat(1000), ")".repeat(1000)),
    );
    assert_eq!(materialize(deep.as_bytes(), &[], &[]).unwrap_err().code, CONTRACT_MISMATCH);
}

#[test]
fn fork_parent_and_child_admission_agree() {
    let record = fork_record(FORK.as_bytes());
    let req = Request { root: document(&record, FORK.as_bytes()), managed: &[], active: &[] };
    let p = prepare(req, contract(), checker()).unwrap();
    let c = &p.candidate;
    p.modules.activate_module("my_words", None, c.digest, c.reference).unwrap();
    let binding = p.modules.bind("my_words", "power").unwrap();
    let approval = binding.approval();
    assert_eq!(approval.entry.author, Author::ForkedBuiltIn);
    assert!(approval.entry.grant.capabilities.is_empty());
    assert!(binding.closure().manifest.principle.is_none());
    assert!(binding.closure().manifest.boundary.is_none());
    let policy = HostPolicy::v1().with_lineage("my_words", &["words"]);
    let program = &binding.closure().program;
    let checked = c600_module::admit_program_under(program, &approval.entry, &policy, &Default::default(), &approval.identity).unwrap();
    assert_eq!(checked, approval.admitted);
    assert_eq!(
        c600_module::admit_program_under(program, &approval.entry, &HostPolicy::v1(), &Default::default(), &approval.identity)
            .unwrap_err()
            .code,
        NOT_GRANTED
    );
}
