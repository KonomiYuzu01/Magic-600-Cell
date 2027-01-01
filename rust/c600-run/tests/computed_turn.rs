//! LG2.15, LB1.8. A computed letter has the literal's alphabet and cost, and keeps its operands' restrictions.

mod conformance;

use c600_check::{
    admit_built_in, admit_under, check, AuthorClass, Grant, PolicyTable, Separation, EXACTNESS_VIOLATION,
    EXACT_REQUIRED, INCOMPATIBLE_ALPHABET, NOT_GRANTED, TYPE_MISMATCH,
};
use c600_digest::sha256_hex;
use c600_run::interp::{NoHost, Options, SourceRanges};
use c600_run::menu::{MenuAlphabet, MenuIdentity};
use c600_run::meter::{Outcome, SourceRange};
use c600_run::value::Value;
use c600_syntax::{code::INVALID_LITERAL, format, parse, Lowered};
use conformance::{build, lowered, m, WIDE};

const TURN: &str = "export fn letter(c: Nat, i: Nat) -> MenuWord effects [] {\n    return turn(c, i);\n}\n";

fn alphabet(n: u32) -> MenuAlphabet {
    let id = MenuIdentity {
        puzzle: "600-cell-jumbled".into(),
        model_id: "model".into(),
        menu_id: "menu".into(),
        menu_order: "order".into(),
        contract_rev: "rev".into(),
    };
    MenuAlphabet::new(id, n, (0..n).collect()).unwrap()
}

#[test]
fn computed_pairs_agree_with_the_literal_including_all_four_corners() {
    let menu = alphabet(600);
    let opts = Options { menu: Some(&menu), ..Options::new(WIDE) };
    let (_, computed) = build(&[&m(TURN)]);
    let corners = [(0, 0), (599, 599), (0, 599), (599, 0)];
    for (c, i) in corners.into_iter().chain((0..600).map(|c| (c, (137 * c + 5) % 600))) {
        // Give both entries the same captured inputs, including their decoding charges.
        let literal = m(&TURN.replace("turn(c, i)", &format!("menu[{c}:{i}]")));
        let (_, written) = build(&[&literal]);
        let args = vec![Value::int(c), Value::int(i)];
        let expected = written.run("m", "letter", args.clone(), &mut NoHost, &opts).unwrap();
        let actual = computed.run("m", "letter", args, &mut NoHost, &opts).unwrap();
        assert_eq!(actual.summary.outcome, Outcome::Completed, "{c}:{i}");
        assert_eq!(actual.output, expected.output, "{c}:{i}");
        assert_eq!(actual.summary.used.kernel_cost, expected.summary.used.kernel_cost);
        let step = |run: &c600_run::interp::Run| {
            let row = run.summary.rows.iter().find(|r| r.at.ends_with("root#value")).unwrap();
            (row.steps, row.kernel_cost, row.memory)
        };
        assert_eq!(step(&actual), step(&expected));
        // The only extra steps are the two argument visits.
        assert_eq!(actual.summary.used.steps, expected.summary.used.steps + 2);
    }
}

#[test]
fn neither_argument_can_launder_a_state_read_or_name_a_word_for_a_solver() {
    let table = PolicyTable::v2().unwrap();
    for operands in ["pick(), 2", "2, pick()", "1, 2"] {
        let reads_state = operands.contains("pick");
        let src = m(&format!(
            "fn pick() -> Nat effects [snapshot] {{ return read_snapshot<Nat>(\"snapshot\"); }}\n\
             export command go() -> Text effects [snapshot, preview] {{\n\
                 return receipt_id(propose(turn({operands}), target(\"operation.preview\")));\n}}\n"
        ));
        let (l, _) = build(&[&src]);
        let p = &l.program;
        let rows = check(p).unwrap().summary("m", "go").unwrap().rows.clone();
        let grant = Grant::none();
        let built_in = admit_built_in(p, "m", "go", &rows, &grant, &table.policy()).unwrap();
        assert!(built_in.diagnostics.iter().any(|d| d.note.contains("solver did not name")), "{built_in:?}");
        let imported = admit_under(&table, p, "m", "go", AuthorClass::Imported, &grant, &Default::default()).unwrap();
        for admission in [built_in, imported] {
            assert_eq!(admission.separation, Separation { reads_state, prepares_previews: true });
            assert!(admission.codes().contains(&NOT_GRANTED));
        }
    }
}

#[test]
fn only_exact_naturals_make_a_jumbling_word() {
    for (expr, code) in [
        ("concat(turn(1, 2), word[+1])", INCOMPATIBLE_ALPHABET),
        ("concat(word[+1], turn(1, 2))", INCOMPATIBLE_ALPHABET),
        ("turn(-1, 0)", TYPE_MISMATCH),
        ("turn(0, false)", TYPE_MISMATCH),
        ("turn(approx24(1), 2)", EXACT_REQUIRED),
        ("turn(0, display_if(approx_less(approx24(1), approx24(2)), 1, 2))", EXACTNESS_VIOLATION),
    ] {
        let l = lowered(&[&m(&format!("fn f() -> Nat effects [] {{ let w = {expr}; return 1; }}"))]);
        let r = check(&l.program).unwrap();
        assert!(r.codes().contains(&code), "{expr}: {r:?}");
    }
}

#[test]
fn existing_bindings_and_digests_survive_alongside_a_formatted_call() {
    let lib = "edition \"6cs-1\";\nmodule lib requires [];\n\n\
               export fn turn(x: Nat) -> Nat effects [] {\n    return x;\n}\n\n\
               fn own() -> Nat effects [] {\n    return turn(7);\n}\n";
    let digest = sha256_hex(lib.as_bytes());
    let client = format!(
        "edition \"6cs-1\";\nmodule app requires [];\nimport turn \"{digest}\";\n\n\
                          fn f() -> Nat effects [] {{\n    return turn.turn(5);\n}}\n"
    );
    let local = "fn apply(turn: fn(Nat) -> Nat effects []) -> Nat effects [] {\n    return turn(1);\n}\n";
    let old = m(local);
    let (before, _) = build(&[lib, &client, &old]);
    let new = m(&format!("{local}\n{TURN}"));
    let written = new.replace("turn(c, i)", "turn( c,i )");
    let canonical = format(&parse(written.as_bytes())).unwrap();
    assert_eq!(canonical, new);
    let (after, _) = build(&[lib, &client, &canonical]);
    for (name, text) in [("lib", lib), ("app", client.as_str())] {
        assert_eq!(format(&parse(text.as_bytes())).as_deref(), Some(text));
        assert_eq!(after.source(name), before.source(name));
        assert_eq!(after.source(name).unwrap().digest, sha256_hex(text.as_bytes()));
    }
    assert_eq!(&before.program.modules[..2], &after.program.modules[..2]);
    assert_eq!(before.program.modules[2].functions[0], after.program.modules[2].functions[0]);
    build(&[&m("type Action { turn(Nat); }\nfn old() -> Action effects [] { return turn(1); }\n")]);
}

#[test]
fn arithmetic_can_supply_both_indices_without_a_host() {
    let expr = "turn(exact_add(c, 1), exact_mul(i, 2))";
    let (l, loaded) = build(&[&m(&TURN.replace("turn(c, i)", expr))]);
    let r = check(&l.program).unwrap();
    assert!(r.summary("m", "letter").unwrap().is_pure());
    let menu = alphabet(6);
    let opts = Options { menu: Some(&menu), ..Options::new(WIDE) };
    let run = loaded.run("m", "letter", vec![Value::int(2), Value::int(1)], &mut NoHost, &opts).unwrap();
    let Some(Value::MenuWord(w)) = run.value else { panic!("{:?}", run.summary) };
    assert_eq!(w.letters(), &[[3, 2]]);
}

struct Ranges<'a>(&'a Lowered);
impl SourceRanges for Ranges<'_> {
    fn range(&self, module: &str, function: &str, path: &str) -> Option<SourceRange> {
        let map = self.0.source(module)?;
        let span = map.span(function, path)?;
        Some(SourceRange { digest: map.digest.clone(), start: span.start, end: span.end })
    }
}

#[test]
fn bounds_report_the_number_at_the_call_and_menu_checks_match_literals() {
    let menu = alphabet(3);
    for (args, bad, pinned) in [
        ("exact_add(599, 1), 1", Some(("cap", "600")), true),
        ("2, 4294967297", Some(("item", "4294967297")), true),
        ("340282366920938463463374607431768211455, 0", Some(("cap", "=340282366920938463463374607431768211455)")), true),
        ("340282366920938463463374607431768211456, 0", Some(("cap", "=a number of 129 bits)")), true),
        ("0, 3", None, true),
        ("3, 0", None, true),
        ("0, 1", None, false),
    ] {
        let call = format!("turn({args})");
        let src = m(&format!("export fn w() -> MenuWord effects [] {{ let x = {call}; return x; }}"));
        let (l, loaded) = build(&[&src]);
        let opts = Options { menu: pinned.then_some(&menu), sources: Some(&Ranges(&l)), ..Options::new(WIDE) };
        let run = loaded.run("m", "w", vec![], &mut NoHost, &opts).unwrap();
        assert_eq!(run.summary.outcome, Outcome::Error);
        let stop = run.summary.stop.unwrap();
        let range = stop.source.unwrap();
        assert_eq!(&src[range.start..range.end], call);
        if let Some((field, value)) = bad {
            assert_eq!(run.summary.code, Some(INVALID_LITERAL));
            assert!(stop.at.contains(field) && stop.at.contains(value), "{}", stop.at);
        } else {
            assert_eq!(run.summary.code, Some(INCOMPATIBLE_ALPHABET));
        }
    }
}
