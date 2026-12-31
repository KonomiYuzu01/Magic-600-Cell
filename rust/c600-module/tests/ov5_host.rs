//! LP6-04: the ordinary module host applies policy table version 1 (OV-5). A solver's entry goes through
//! [`Modules::check`] (static admission) and [`Binding::run`] (the run's boundary) with the shipped table and the
//! shipped modules of `c600-library`, as a host runs it, with no adapter of the test's own: own, forked, imported,
//! unknown and research-tier inputs, and the interim reading only where a host installs it.

mod support;

use c600_check::Grant;
use c600_digest::sha256;
use c600_module::code::NOT_GRANTED;
use c600_module::{verify, Entry, HostPolicy, Identity, Modules, Refusal, RunRequest};
use c600_run::boundary::{Answer, Place, Store, Stored};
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
    assert_eq!(host.policy().map(HostPolicy::identity), Some(c600_check::PolicyTable::v3().unwrap().identity()));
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
    let table = c600_check::PolicyTable::v3().unwrap();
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

/// A command that reads the state and prepares a preview, and one that reads it and returns.
const JOINT: &str = "export command go(w: Word, t: Target) -> Text effects [snapshot, preview] {\n    \
                     let n = read_snapshot<Int>(\"positions\");\n    return receipt_id(propose(w, t));\n}\n\n\
                     export fn look() -> Int effects [snapshot] {\n    \
                     return read_snapshot<Int>(\"positions\");\n}\n";

/// The jumbled solve's identity as these tests name it.
fn jumbled() -> Identity {
    jumbling(7, "menu-a", "order-a", "rev-a")
}

/// A host of `session` whose forked module `m` has a recorded lineage.
fn host_of(session: &Identity) -> Modules {
    Modules::new(session.clone(), contract(), checker(), Grant::none())
        .with_policy(Some(HostPolicy::v1().with_lineage("m", &["guarded_setups"])))
}

fn joint_package() -> Package {
    package_with(&module("m", &[], &[], JOINT), &[], |m| m.supports = vec![Identity::full(), jumbled()])
}

/// Runs `m.<function>` of `host` in `session`. A host proposes the word that a run returned as it does here for `look`: on
/// the run's own boundary, after its reads.
fn joint_run(host: &Modules, session: &Identity, function: &str, store: &mut Store) -> (Answer, Vec<String>, usize) {
    use c600_module::RunContext;
    use c600_run::interp::{Host, Request, Run};

    let binding = host.bind("m", function).unwrap();
    let mut engine = Engine::fixture();
    engine.rows.insert("positions".into(), Value::int(7));
    let context =
        RunContext { session, menu: None, run: "run", base: "rev-7", inputs: vec![manual(), manual()], pins: pins() };
    let ty = c600_ir::build::exact(c600_ir::Ty::Int);
    let kept = !store.records.is_empty();
    let halt = binding.run_with(context, &mut engine, store, |host: &mut dyn Host| {
        host.perform(&Request::Snapshot { query: "positions", ty: &ty }).unwrap();
        if kept {
            host.perform(&Request::Snapshot { query: "kept", ty: &ty }).unwrap();
        }
        host.perform(&Request::Propose { word: &[A], target: "c0", request: b"{}" }).unwrap();
        Err::<Run, ()>(())
    });
    let Err(c600_module::Halt::Executor(halted)) = halt else { panic!("the executor gives no run") };
    assert_eq!(halted.shell.len(), 1);
    let block = provenance::read(&store.blocks[&halted.shell[0].block]).unwrap();
    assert!(provenance::field::may_read_state(&block), "the proposal's block says that the run read the state");
    (halted.shell[0].answer.clone(), halted.separated, engine.previews.len())
}

/// Owner, 31 December 2026 (Q9.5): on 600-cell-Full one command of the solver's own tool reads the state and prepares
/// a preview, and so does one whose returned word the host proposes. The block says that the run read the state.
#[test]
fn v3_an_own_tool_reads_and_prepares_in_one_run_on_full() {
    let (host, full) = (host_of(&Identity::full()), Identity::full());
    install(&host, &joint_package(), &[solving("go", Author::Own), solving("look", Author::Own)]).unwrap();
    for function in ["go", "look"] {
        let (answer, separated, previews) = joint_run(&host, &full, function, &mut Store::default());
        assert!(matches!(answer, Answer::Previewed(_)), "{function}: {answer:?}");
        assert_eq!((separated, previews), (vec![], 1), "{function}");
    }
}

/// No other class and no jumbled solve: such a command is refused at the check, and the word that a reading run returned
/// reaches no engine.
#[test]
fn v3_never_another_class_or_the_jumbled_solve_reads_and_prepares_in_one_run() {
    for (session, author) in [
        (Identity::full(), Author::ForkedBuiltIn),
        (Identity::full(), Author::Imported),
        (jumbled(), Author::Own),
        (jumbled(), Author::ForkedBuiltIn),
    ] {
        let what = format!("{author:?} on {:?}", session.puzzle());
        let host = host_of(&session);
        assert_eq!(code(install(&host, &joint_package(), &[solving("go", author)])), NOT_GRANTED, "{what}");
        install(&host, &joint_package(), &[solving("look", author)]).unwrap();
        let (answer, _, previews) = joint_run(&host, &session, "look", &mut Store::default());
        assert!(matches!(&answer, Answer::Refused(r) if r.code == NOT_GRANTED), "{what}: {answer:?}");
        assert_eq!(previews, 0, "{what}");
    }
    // Under version 2 of the table nobody does, so a check that an older record names gives its verdict again.
    let before = HostPolicy::v1().with_table(c600_check::PolicyTable::v2().unwrap());
    let host = modules().with_policy(Some(before));
    let refused = install(&host, &joint_package(), &[solving("go", Author::Own)]);
    assert_eq!(code(refused), NOT_GRANTED);
    install(&host, &joint_package(), &[solving("look", Author::Own)]).unwrap();
    let (answer, separated, previews) = joint_run(&host, &Identity::full(), "look", &mut Store::default());
    assert!(matches!(&answer, Answer::Refused(r) if r.code == NOT_GRANTED), "{answer:?}");
    assert_eq!((separated.len(), previews), (1, 0));
    // Another model under Full's name is not the standard puzzle.
    let c600_run::provenance::Json::Object(mut other) = Identity::full().json().clone() else { panic!("an object") };
    other.insert("model_id".into(), c600_run::provenance::Json::Text("7".repeat(64)));
    let other = Identity::from_json(&c600_run::provenance::Json::Object(other)).unwrap();
    assert_eq!((other.puzzle(), Identity::full().puzzle()), (None, Some(c600_ir::Puzzle::Full)));
}

/// An own tool passes on nothing that another tool or an import may have read: what one of them kept, read back by an own
/// command that prepares a preview, is refused as before. Its own values, and a value that depends on no state, pass.
#[test]
fn v3_never_another_tools_reads_through_an_own_tool() {
    let (host, full) = (host_of(&Identity::full()), Identity::full());
    install(&host, &joint_package(), &[solving("go", Author::Own)]).unwrap();
    let made = |author: Author, read: bool, parts: &[[u8; 32]]| {
        let producer = Producer {
            contract: contract(),
            checker: Some(checker()),
            author,
            module: [7; 32],
            entry: "make".into(),
            profile: Profile::Solving,
        };
        provenance::canonical(&provenance::program(&producer, read, parts))
    };
    let import = provenance::canonical(&provenance::import(&contract(), b"[{\"kind\":\"word\",\"moves\":[1]}]"));
    let fork = made(Author::ForkedBuiltIn, true, &[]);
    let carried = made(Author::Own, true, &[sha256(&fork)]);
    for (what, block, passes) in [
        ("an own value", made(Author::Own, true, &[]), true),
        ("a fork's value that read nothing", made(Author::ForkedBuiltIn, false, &[]), true),
        ("a fork's value that read the state", fork.clone(), false),
        ("an own value made from it", carried, false),
        ("a built-in's value that read the state", made(Author::BuiltIn, true, &[]), false),
        ("an imported tool's value", made(Author::Imported, false, &[]), false),
        ("an unknown tool's value", made(Author::Unknown, false, &[]), false),
        ("an imported macro", import, false),
    ] {
        let mut store = Store::default();
        store.keep(&fork);
        let stored = Stored { value: Value::int(1), bytes: b"1\n".to_vec(), block };
        store.records.insert(Place::Workspace("kept".into()), stored);
        let (answer, _, previews) = joint_run(&host, &full, "go", &mut store);
        match answer {
            Answer::Previewed(_) => assert!(passes, "{what}"),
            Answer::Refused(refusal) => {
                assert!(!passes, "{what}: {refusal:?}");
                assert_eq!(refusal.code, NOT_GRANTED, "{what}");
            }
        }
        assert_eq!(previews, usize::from(passes), "{what}");
    }
}

/// A copy of a built-in module, or any other module that is not the solver's own, takes the exception away from an own
/// command that uses it: such a command is refused at the check by the module's name, and the word that a reading run
/// returned reaches no engine.
#[test]
fn v3_never_through_a_module_that_is_not_the_solvers_own() {
    let body = "export fn n() -> Int effects [snapshot] {\n    return read_snapshot<Int>(\"positions\");\n}\n";
    let copy = module("copy", &[], &[], body);
    let joint = JOINT.replace("read_snapshot<Int>(\"positions\")", "c.n()");
    let package = package(&module("m", &[], &[("c", &copy)], &joint), &[&copy]);
    let (host, full) = (host_of(&Identity::full()), Identity::full());
    let refused = install(&host, &package, &[solving("go", Author::Own)]).unwrap_err();
    assert_eq!(refused.code, NOT_GRANTED);
    assert!(refused.detail.contains("`copy`"), "{}", refused.detail);
    install(&host, &package, &[solving("look", Author::Own)]).unwrap();
    let (answer, separated, previews) = joint_run(&host, &full, "look", &mut Store::default());
    assert!(matches!(&answer, Answer::Refused(r) if r.code == NOT_GRANTED), "{answer:?}");
    assert_eq!((separated.len(), previews), (1, 0));
}

/// An engine that has a price for each request.
struct Prices;

impl c600_run::interp::Host for Prices {
    fn tariff(&mut self, _: &c600_run::interp::Request) -> Result<c600_run::interp::RowTariff, &'static str> {
        Ok(c600_run::interp::RowTariff { kernel_cost: 1, result_bound: 64 })
    }

    fn perform(&mut self, _: &c600_run::interp::Request) -> Result<Value, &'static str> {
        Err(NOT_GRANTED)
    }

    fn sink(
        &mut self,
        _: &c600_run::interp::Sink,
        _: &Value,
        _: &[u8],
        _: Option<&c600_run::step::Operation>,
    ) -> Result<(), &'static str> {
        Ok(())
    }
}

/// Under a table that knows no portions, a read of that form gets the refusal that it always got, before the engine is
/// asked: the run of an older record ends where it ended.
#[test]
fn v2_a_read_in_portions_is_refused_as_before() {
    use c600_ir::{build::exact, Ty};
    use c600_module::RunContext;
    use c600_run::interp::{Host, Request, Run};

    let list = |of: Ty| exact(Ty::List(Box::new(exact(of))));
    let portion = exact(Ty::Record(vec![("entries".into(), list(Ty::Nat)), ("next".into(), exact(Ty::Int))]));
    let page = &b"{\"from\":{\"int\":\"0\"},\"limit\":{\"int\":\"1\"}}\n"[..];
    let capped = &b"{\"cap\":{\"int\":\"0\"},\"from\":{\"int\":\"0\"},\"limit\":{\"int\":\"1\"}}\n"[..];
    let forms = [
        ("labels", page, "LG2:type.mismatch"),
        ("positions", page, "LG2:type.mismatch"),
        ("covers", capped, "KN5:input.argument_form"),
        ("heights", page, "KN5:input.argument_form"),
        ("rim_summary", page, "KN5:input.argument_form"),
        ("straddlers", capped, "KN5:input.argument_form"),
        ("units", page, "KN5:input.argument_form"),
    ];
    use c600_check::PolicyTable;
    for (table, opens) in [(PolicyTable::v2().unwrap(), false), (PolicyTable::v3().unwrap(), true)] {
        let host = modules().with_policy(Some(HostPolicy::v1().with_table(table)));
        install(&host, &joint_package(), &[solving("look", Author::Own)]).unwrap();
        let binding = host.bind("m", "look").unwrap();
        let (mut engine, mut store, full) = (Prices, Store::default(), Identity::full());
        let context =
            RunContext { session: &full, menu: None, run: "run", base: "rev-7", inputs: vec![], pins: pins() };
        let _ = binding.run_with(context, &mut engine, &mut store, |host: &mut dyn Host| {
            for (query, arg, code) in forms {
                let answer = host.tariff(&Request::SnapshotWith { query, arg, ty: &portion }).map(|_| ());
                assert_eq!(answer, if opens { Ok(()) } else { Err(code) }, "{query}");
                // The forms that were there before stay.
                let whole = Request::SnapshotWith { query, arg: b"[]\n", ty: &list(Ty::Nat) };
                assert_eq!(host.tariff(&whole).map(|_| ()), Ok(()), "{query}");
            }
            Err::<Run, ()>(())
        });
    }
}
