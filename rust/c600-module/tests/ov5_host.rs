//! LP6-04: the ordinary module host applies policy table version 1 (OV-5). A solver's entry goes through
//! [`Modules::check`] (static admission) and [`Binding::run`] (the run's boundary) with the shipped table and the
//! shipped modules of `c600-library`, as a host runs it, with no adapter of the test's own: own, forked, imported,
//! unknown and research-tier inputs, and the interim reading only where a host installs it.

mod support;

use c600_check::Grant;
use c600_digest::sha256;
use c600_module::code::NOT_GRANTED;
use c600_module::{verify, Entry, HostPolicy, Identity, Modules, Refusal, RunRequest};
use c600_run::boundary::{Answer, Store};
use c600_run::interp::Options;
use c600_run::provenance::{self, hex, Author, Producer, Profile};
use c600_run::value::Value;

use support::*;

const BODY: &str = "export fn preview_word(w: Word, t: Target) -> Text effects [preview] {\n    \
                    return receipt_id(propose(w, t));\n}\n\n\
                    export fn show() -> Int effects [snapshot, view] {\n    \
                    let n = read_snapshot<Int>(\"probe\");\n    let shown = publish_view(n);\n    return n;\n}\n";

fn modules() -> Modules {
    Modules::new(Identity::full(), contract(), checker(), Grant::none())
}

fn solving(function: &str, author: Author) -> Entry {
    entry(function, author, Profile::Solving)
}

fn code<T>(result: Result<T, Refusal>) -> &'static str {
    match result {
        Ok(_) => "admitted",
        Err(refusal) => refusal.code,
    }
}

/// Checks and activates `package` in `modules` with `entries`.
fn install(modules: &Modules, package: &Package, entries: &[Entry]) -> Result<(), Refusal> {
    let candidate = modules.check(&package.manifest, &package.lock, &package.files, entries)?;
    modules.activate_module("m", modules.active("m"), candidate.digest, candidate.reference).map(|_| ())
}

/// Runs `m.preview_word` on the active version and gives the boundary's answer to its one proposal.
fn preview(modules: &Modules) -> Answer {
    preview_with(modules, manual())
}

/// [`preview`] with `word` as the stored block of the proposed word.
fn preview_with(modules: &Modules, word: Vec<u8>) -> Answer {
    let binding = modules.bind("m", "preview_word").unwrap();
    let (mut engine, mut store) = (Engine::fixture(), Store::default());
    let session = Identity::full();
    let args = vec![Value::word(&[A]), Value::target("c0")];
    let request = RunRequest {
        session: &session,
        run: "run",
        base: "rev-7",
        args,
        inputs: vec![word, manual()],
        pins: pins(),
        options: Options::new(WIDE),
    };
    let ran = binding.run(request, &mut engine, &mut store).unwrap();
    assert_eq!(ran.outcome.shell.len(), 1, "{ran:#?}");
    ran.outcome.shell[0].answer.clone()
}

/// The counterexample: an own program word that version 1 admits reaches a solving preview through the ordinary
/// host; under the interim reading, which the host no longer installs by default, the same word is refused.
#[test]
fn lp6_04_the_ordinary_host_admits_an_own_preview_under_version_1() {
    let package = package(&module("m", &[], &[], BODY), &[]);
    let host = modules();
    assert_eq!(host.policy().map(HostPolicy::identity), Some(c600_check::PolicyTable::v2().unwrap().identity()));
    install(&host, &package, &[solving("preview_word", Author::Own)]).unwrap();
    assert!(matches!(preview(&host), Answer::Previewed(_)), "version 1 admits an own word");

    let interim = modules().with_policy(None);
    let refused = match install(&interim, &package, &[solving("preview_word", Author::Own)]) {
        Err(refusal) => Some(refusal.code),
        Ok(()) => match preview(&interim) {
            Answer::Refused(refusal) => Some(refusal.code),
            Answer::Previewed(_) => None,
        },
    };
    assert!(refused.is_some(), "the interim reading refuses an own program word at a solving preview");
}

/// The approval names the policy identity, so a check under version 1 is another check reference than the interim
/// one (BND.27, BND.28).
#[test]
fn lp6_04_the_check_reference_names_the_policy() {
    let package = package(&module("m", &[], &[], BODY), &[]);
    let own = [entry("show", Author::Own, Profile::ToolAuthoring)];
    let v1 = modules().check(&package.manifest, &package.lock, &package.files, &own).unwrap();
    let interim = modules().with_policy(None).check(&package.manifest, &package.lock, &package.files, &own).unwrap();
    assert_ne!(v1.reference, interim.reference);
}

/// A forked entry previews only with a recorded lineage that holds no research-tier module (OV-5's first fork limit);
/// with none recorded it reads unknown (BND.21).
#[test]
fn lp6_04_a_fork_needs_a_recorded_lineage_outside_the_research_tier() {
    let package = package(&module("m", &[], &[], BODY), &[]);
    let forked = [solving("preview_word", Author::ForkedBuiltIn)];
    assert_eq!(code(install(&modules(), &package, &forked)), NOT_GRANTED, "no recorded lineage");

    let research = modules().with_policy(Some(HostPolicy::v1().with_lineage("m", &["research_search"])));
    assert!(HostPolicy::v1().research().contains("research_search"));
    assert_eq!(code(install(&research, &package, &forked)), NOT_GRANTED, "a fork of a research-tier module");

    let host = modules().with_policy(Some(HostPolicy::v1().with_lineage("m", &["guarded_setups"])));
    install(&host, &package, &forked).unwrap();
    assert!(matches!(preview(&host), Answer::Previewed(_)), "version 1 admits a forked word");
}

/// Imported and unknown entries prepare no preview; an imported entry that read the state publishes nothing.
#[test]
fn lp6_04_imported_and_unknown_entries_are_withheld() {
    let package = package(&module("m", &[], &[], BODY), &[]);
    for author in [Author::Imported, Author::Unknown] {
        assert_eq!(code(install(&modules(), &package, &[solving("preview_word", author)])), NOT_GRANTED, "{author:?}");
    }
    assert_eq!(code(install(&modules(), &package, &[solving("show", Author::Imported)])), NOT_GRANTED);
    install(&modules(), &package, &[solving("show", Author::Own)]).unwrap();
}

/// The shipped modules are judged by the base tier: `linalg.rank_f2` is in, `linalg.solve_f2` is out, a module under a
/// shipped name with other bytes is refused, and an entry that calls a research-tier module is outside the base tier.
#[test]
fn lp6_04_shipped_modules_are_judged_by_the_base_tier() {
    let linalg = c600_library::LINALG_SOURCE;
    let root = |body: &str| module("m", &[], &[("linalg", linalg)], body);
    let rank = root("export fn go(rows: List<List<Int>>) -> Nat effects [] {\n    return linalg.rank_f2(rows);\n}\n");
    install(&modules(), &package(&rank, &[linalg]), &[solving("go", Author::Own)]).unwrap();

    let solve = root(
        "export fn go(rows: List<List<Int>>, rhs: List<Int>) -> Nat effects [] {\n    \
         return linalg.solve_f2(rows, rhs).rank;\n}\n",
    );
    let refused = install(&modules(), &package(&solve, &[linalg]), &[solving("go", Author::Own)]).unwrap_err();
    assert_eq!(refused.code, NOT_GRANTED);
    assert!(refused.detail.contains("linalg.solve_f2"), "{refused:?}");
    // The interim reading has no base tier.
    let interim = modules().with_policy(None);
    install(&interim, &package(&solve, &[linalg]), &[solving("go", Author::Own)]).unwrap();

    let impostor =
        module("linalg", &[], &[], "export fn rank_f2(rows: List<List<Int>>) -> Nat effects [] {\n    return 0;\n}\n");
    assert_ne!(hex(&sha256(impostor.as_bytes())), c600_library::linalg_sha256());
    let fake = module(
        "m",
        &[],
        &[("linalg", &impostor)],
        "export fn go(rows: List<List<Int>>) -> Nat effects [] {\n    return linalg.rank_f2(rows);\n}\n",
    );
    let refused = install(&modules(), &package(&fake, &[&impostor]), &[solving("go", Author::Own)]).unwrap_err();
    assert_eq!(refused.code, NOT_GRANTED);
    assert!(refused.detail.contains("shipped module's name"), "{refused:?}");

    let ranks = c600_library::research::RANKS_SOURCE;
    let research = module(
        "m",
        &[],
        &[("ranks", ranks)],
        "export fn go(a: List<Nat>, b: List<Nat>) -> Bool effects [] {\n    return ranks.lex_less(a, b);\n}\n",
    );
    let refused = install(&modules(), &package(&research, &[ranks]), &[solving("go", Author::Own)]).unwrap_err();
    assert_eq!(refused.code, NOT_GRANTED);
    assert!(refused.detail.contains("research_ranks.lex_less"), "{refused:?}");
}

/// The customisation helpers are the solver's own source, not a shipped module's (C2): under a shipped name the base
/// tier has no row for one and refuses it, in the solver's own module it is admitted, and the policy stays version 1.
#[test]
fn shipped_customisation_export_needs_tier_admission() {
    let helper = "fn density(preset: Text) -> Unit effects [view] {\n    \
                  return publish_view(record { op = \"density\", preset = preset, version = 1 });\n}\n";
    let shipped = module("linalg", &[], &[], &format!("export {helper}"));
    let calls = "export fn go() -> Unit effects [view] {\n    return linalg.density(\"compact\");\n}\n";
    let root = module("m", &[], &[("linalg", &shipped)], calls);
    let refused = install(&modules(), &package(&root, &[&shipped]), &[solving("go", Author::Own)]).unwrap_err();
    assert_eq!(refused.code, NOT_GRANTED);
    assert!(refused.detail.contains("shipped module's name"), "{refused:?}");

    let own = format!("{helper}\nexport fn go() -> Unit effects [view] {{\n    return density(\"compact\");\n}}\n");
    let host = modules();
    install(&host, &package(&module("m", &[], &[], &own), &[]), &[solving("go", Author::Own)]).unwrap();
    let approval = host.bind("m", "go").unwrap().approval().clone();
    assert!(approval.entry.grant.capabilities.is_empty() && approval.admitted.open_cells.is_empty(), "{approval:?}");
    let table = c600_check::PolicyTable::v2().unwrap();
    assert_eq!(approval.policy.as_ref().map(HostPolicy::identity), Some(table.identity()));
}

/// The word's own block decides at the ordinary host's preview point: an own tool's output passes; an imported 0.4
/// macro, an unknown author's output and a research run's output are refused (OV-5, BND.84, BND.85).
#[test]
fn lp6_04_input_words_are_admitted_by_their_class() {
    let package = package(&module("m", &[], &[], BODY), &[]);
    let host = modules();
    install(&host, &package, &[solving("preview_word", Author::Own)]).unwrap();
    let output = |author: Author, profile: Profile| {
        let producer = Producer {
            contract: contract(),
            checker: Some(checker()),
            author,
            module: [7; 32],
            entry: "make".into(),
            profile,
        };
        provenance::canonical(&provenance::program(&producer, false, &[]))
    };
    let own = output(Author::Own, Profile::ToolAuthoring);
    assert!(matches!(preview_with(&host, own), Answer::Previewed(_)), "an own tool's word");
    let imported = provenance::canonical(&provenance::import(&contract(), b"[{\"kind\":\"word\",\"moves\":[1]}]"));
    for (what, block) in [
        ("an imported macro", imported),
        ("an unknown author's word", output(Author::Unknown, Profile::ToolAuthoring)),
        ("a research run's word", output(Author::Own, Profile::Research)),
    ] {
        match preview_with(&host, block) {
            Answer::Refused(refusal) => assert_eq!(refusal.code, NOT_GRANTED, "{what}: {refusal:?}"),
            answer => panic!("{what}: {answer:?}"),
        }
    }
}

/// The approval record of a fork names the lineage it was admitted under, so hosts with other lineages give other
/// check references.
#[test]
fn lp6_04_a_fork_check_reference_names_its_lineage() {
    let package = package(&module("m", &[], &[], BODY), &[]);
    let forked = [entry("show", Author::ForkedBuiltIn, Profile::Solving)];
    let check = |parent: &str| {
        let host = modules().with_policy(Some(HostPolicy::v1().with_lineage("m", &[parent])));
        host.check(&package.manifest, &package.lock, &package.files, &forked).unwrap().reference
    };
    assert_ne!(check("guarded_setups"), check("protection"));
}

/// The ordinary host refuses at run time a keyless read of an engine row outside the base tier in the solving profile,
/// before the engine answers; a base-tier row still reads.
#[test]
fn lp6_04_the_host_refuses_a_keyless_read_of_a_row_outside_the_base_tier() {
    for (query, refused) in [("solving_row", true), ("positions", false)] {
        let body =
            format!("export fn go() -> Int effects [snapshot] {{\n    return read_snapshot<Int>(\"{query}\");\n}}\n");
        let host = modules();
        install(&host, &package(&module("m", &[], &[], &body), &[]), &[solving("go", Author::Own)]).unwrap();
        let mut engine = Engine::fixture();
        engine.rows.insert(query.into(), Value::int(7));
        let session = Identity::full();
        let request = RunRequest {
            session: &session,
            run: "run",
            base: "rev-7",
            args: vec![],
            inputs: vec![],
            pins: pins(),
            options: Options::new(WIDE),
        };
        let ran = host.bind("m", "go").unwrap().run(request, &mut engine, &mut Store::default()).unwrap();
        let code = ran.outcome.run.summary.code;
        assert_eq!(code, refused.then_some(NOT_GRANTED), "{query}: {:?}", ran.outcome.run.summary);
    }
}

/// Under version 1 a built-in entry must be a shipped module's: a solver's module `m` approved under the built-in
/// column is refused; the same module registered by the host as shipped, by its source, is approved.
#[test]
fn lp6_04_a_built_in_entry_must_be_a_shipped_module() {
    let source = module("m", &[], &[], BODY);
    let package = package(&source, &[]);
    let built_in = [solving("preview_word", Author::BuiltIn)];
    let refused = install(&modules(), &package, &built_in).unwrap_err();
    assert_eq!(refused.code, NOT_GRANTED);
    assert!(refused.detail.contains("not a shipped module"), "{refused:?}");
    let host = modules().with_policy(Some(HostPolicy::v1().with_shipped("m", source.as_bytes())));
    install(&host, &package, &built_in).unwrap();
    assert!(matches!(preview(&host), Answer::Previewed(_)));
    // Other bytes under the registered name are refused, as for any shipped name.
    let other = package_of_other_bytes();
    let refused = install(&host, &other, &built_in).unwrap_err();
    assert_eq!(refused.code, NOT_GRANTED);
    assert!(refused.detail.contains("not its shipped bytes"), "{refused:?}");
}

/// A host learns from the policy which modules of a closure are shipped. The solver's own module is none of them, and other
/// bytes under a shipped name are refused.
#[test]
fn a_host_reads_which_modules_of_a_closure_are_shipped() {
    let source = module("m", &[], &[], BODY);
    let shipped_in = |policy: &HostPolicy, package: &Package| {
        let closure = verify(&package.manifest, &package.lock, &package.files, &Identity::full()).unwrap();
        policy.shipped_in(&closure)
    };
    let own = package(&source, &[]);
    assert!(shipped_in(&HostPolicy::v1(), &own).unwrap().is_empty(), "the solver's own module is not shipped");
    let policy = HostPolicy::v1().with_shipped("m", source.as_bytes());
    assert!(shipped_in(&policy, &own).unwrap().into_iter().eq(["m".to_owned()]));
    assert_eq!(code(shipped_in(&policy, &package_of_other_bytes())), NOT_GRANTED);
}

fn package_of_other_bytes() -> Package {
    package(
        &module("m", &[], &[], &format!("{BODY}\nexport fn extra() -> Int effects [] {{\n    return 1;\n}}\n")),
        &[],
    )
}

/// Policy table version 2: the run's boundary takes only the rows admitted for the program's own author class, so a
/// boundary made for an imported program refuses each of the seven jumbled-solve rows at run time while one made for
/// the solver's own program serves them.
#[test]
fn v2_boundary_rows_follow_programs_author_class() {
    use c600_ir::Ty;
    use c600_module::RunContext;
    use c600_run::interp::{Host, Request, RowTariff, Run, Sink};

    #[derive(Default)]
    struct ProbeEngine {
        served: Vec<String>,
    }

    impl Host for ProbeEngine {
        fn tariff(&mut self, _request: &Request) -> Result<RowTariff, &'static str> {
            Ok(RowTariff { kernel_cost: 1, result_bound: 4096 })
        }

        fn perform(&mut self, request: &Request) -> Result<Value, &'static str> {
            match request {
                Request::Snapshot { query, .. } | Request::SnapshotWith { query, .. } => {
                    self.served.push((*query).to_owned());
                    Ok(Value::int(7))
                }
                _ => Err(NOT_GRANTED),
            }
        }

        fn sink(&mut self, _: &Sink, _: &Value, _: &[u8], _: Option<&c600_run::step::Operation>) -> Result<(), &'static str> {
            Ok(())
        }
    }

    let seven: [(&str, bool); 7] = [
        ("heights", false),
        ("height_counts", false),
        ("nu", false),
        ("rim_summary", false),
        ("covers", true),
        ("straddlers", true),
        ("units", true),
    ];
    let body = "export fn go() -> Int effects [] {\n    return 0;\n}\n";
    let pkg = package(&module("m", &[], &[], body), &[]);
    let ty = c600_ir::build::exact(Ty::Int);
    let session = Identity::full();

    for (author, expect_served) in [(Author::Imported, false), (Author::Own, true)] {
        let host = modules();
        install(&host, &pkg, &[solving("go", author)]).unwrap();
        let binding = host.bind("m", "go").unwrap();
        let mut engine = ProbeEngine::default();
        let context = RunContext {
            session: &session,
            menu: None,
            run: "run",
            base: "rev-7",
            inputs: vec![],
            pins: pins(),
        };
        let mut results = Vec::new();
        let _ = binding.run_with(context, &mut engine, &mut Store::default(), |run_host| {
            for &(row, keyed) in &seven {
                let req = if keyed {
                    Request::SnapshotWith { query: row, arg: b"{\"int\":\"1\"}\n", ty: &ty }
                } else {
                    Request::Snapshot { query: row, ty: &ty }
                };
                results.push((row, run_host.perform(&req).map(|_| ())));
            }
            Err::<Run, ()>(())
        });
        for (row, answer) in results {
            if expect_served {
                assert_eq!(answer, Ok(()), "{author:?} boundary must serve `{row}`");
            } else {
                assert_eq!(answer, Err(NOT_GRANTED), "{author:?} boundary must refuse `{row}`");
            }
        }
        if expect_served {
            assert_eq!(engine.served.len(), seven.len(), "{author:?} engine served list: {:?}", engine.served);
        } else {
            assert!(engine.served.is_empty(), "{author:?} engine must not be asked: {:?}", engine.served);
        }
    }
}
