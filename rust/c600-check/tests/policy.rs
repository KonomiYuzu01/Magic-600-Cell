mod support;

use std::collections::BTreeSet;
use std::str;

use c600_check::{
    admit_built_in, admit_fork_under, admit_on, admit_under, check, Admission, AuthorClass, DisplayRule, Facts, Grant,
    Policy, PolicyError, PolicyTable, PreviewRule, Reads, Ruling, Separation, TierItem, BASE_TIER_V2,
    EFFECT_UNDECLARED, NOT_GRANTED, TABLE_V2, TABLE_V3,
};
use c600_digest::sha256_hex;
use c600_ir::build::*;
use c600_ir::{ChildCaps, Effect, Expr, Goal, KernelOp, Level, Lit, Program, Puzzle, QTy, ReceiptField, Ty};
use support::tool;

const TABLE_DIGEST: &str = "62643b3803f413241a6aa62ea06c120e27c02decf523996584840de47888882e";
const TABLE_V3_DIGEST: &str = "40dbf2eacd10154bfbf9e0de05b4210308091134b4477e53f4c8f5a2ef819822";
const BASE_DIGEST: &str = "6b5fc2b6d9eeb4e71f78dfd138d1df0505ee0b225dc007f3a1162c116effd02a";
/// An engine row outside the base tier: repair_list stays out (owner ruling of 27 December 2026).
const OUTSIDE: &str = "repair_list";
const TOOL_CLASSES: [AuthorClass; 4] =
    [AuthorClass::Own, AuthorClass::ForkedBuiltIn, AuthorClass::Imported, AuthorClass::Unknown];

fn table_text() -> &'static str {
    str::from_utf8(TABLE_V2).unwrap()
}

fn repin(tier: &[u8]) -> Result<PolicyTable, PolicyError> {
    let table = table_text().replace(BASE_DIGEST, &sha256_hex(tier));
    PolicyTable::load(table.as_bytes(), tier)
}

#[test]
fn b1_shipped_table_loads_and_its_identity_is_the_digest_of_its_bytes() {
    let table = PolicyTable::v2().unwrap();
    assert_eq!(table.identity(), sha256_hex(TABLE_V2));
    assert_eq!(table.identity(), TABLE_DIGEST);
    assert_eq!(table.version(), 2);
    assert_eq!(table.admitted(), &BTreeSet::from([AuthorClass::Own, AuthorClass::ForkedBuiltIn]));
    let fixed = ["setup_search_named_target", "repair_pair", "solver_pick", "admitted_class"];
    assert_eq!(table.declassifiers(), &fixed.map(str::to_string).into_iter().collect());
    assert_eq!(table.policy(), Policy::enabling(&fixed));

    let names = ["built_in", "own", "forked_built_in", "imported", "unknown"];
    assert_eq!(AuthorClass::ALL.map(AuthorClass::name), names);
    for (name, class) in names.into_iter().zip(AuthorClass::ALL) {
        assert_eq!(AuthorClass::from_name(name), Some(class));
        let row = table.capability(class);
        assert_eq!(row.class, class);
        let rules = match class {
            AuthorClass::BuiltIn => (Reads::ClassRows, PreviewRule::NamedWordAndExceptions, DisplayRule::Rule6),
            AuthorClass::Own | AuthorClass::ForkedBuiltIn => {
                (Reads::BaseTier, PreviewRule::AdmittedClass, DisplayRule::Unchecked)
            }
            AuthorClass::Imported | AuthorClass::Unknown => {
                (Reads::BaseTier, PreviewRule::Refused, DisplayRule::NothingAfterStateRead)
            }
        };
        assert_eq!((row.reads, row.preview, row.display), rules);
    }

    let reordered = table_text().replacen(
        "  \"policy_table\": 2,\n  \"form\": \"capability_separation\",",
        "  \"form\": \"capability_separation\",\n  \"policy_table\": 2,",
        1,
    );
    let reordered_table = PolicyTable::load(reordered.as_bytes(), BASE_TIER_V2).unwrap();
    assert_ne!(reordered_table.identity(), table.identity());
    assert_eq!(reordered_table.identity(), sha256_hex(reordered.as_bytes()));
    assert_eq!(reordered_table.admitted(), table.admitted());
}

#[test]
fn b1_shipped_files_are_lf_utf8_without_bom() {
    for (bytes, size) in [(TABLE_V2, 1457), (BASE_TIER_V2, 79880)] {
        assert_eq!(bytes.len(), size);
        assert!(str::from_utf8(bytes).is_ok());
        assert!(!bytes.starts_with(b"\xef\xbb\xbf"));
        assert!(!bytes.contains(&b'\r'));
        assert!(bytes.ends_with(b"\n") && !bytes.ends_with(b"\n\n"));
    }
}

#[test]
fn b1_the_table_pins_the_base_tier_digest() {
    let table = PolicyTable::v2().unwrap();
    assert_eq!(table.base_tier_sha256(), BASE_DIGEST);
    assert_eq!(table.base_tier_sha256(), sha256_hex(BASE_TIER_V2));
    let original = str::from_utf8(BASE_TIER_V2).unwrap();
    let bytes = original.replacen("nonempty", "Nonempty", 1);
    let error = PolicyTable::load(TABLE_V2, bytes.as_bytes()).unwrap_err();
    assert!(error.0.contains("transparent.sha256"), "{error}");

    let escaped = original.replacen("true ↔", r"true \u2194 \uD83D\uDCDA", 1);
    let repinned = repin(escaped.as_bytes()).unwrap();
    let first = &repinned.base_tier()[0];
    assert!(first.lean.contains("true ↔ 📚"), "{}", first.lean);
    assert!(first.lean.contains("ℓ h = h"), "{}", first.lean);
}

#[test]
fn b0_every_entry_is_ruled_with_reason_and_clauses() {
    let table = PolicyTable::v2().unwrap();
    let tier = table.base_tier();
    assert_eq!(tier.len(), 71);
    assert_eq!(tier.iter().filter(|entry| entry.ruling == Ruling::In).count(), 69);
    let facts = |kind| tier.iter().filter(|entry| entry.facts == kind).count();
    assert_eq!((facts(Facts::None), facts(Facts::StateIndependent), facts(Facts::StateDependent)), (22, 17, 32));
    let mut out = BTreeSet::new();
    for item in tier {
        assert!(!item.reason.is_empty() && !item.clauses.is_empty(), "{item:?}");
        if item.ruling == Ruling::Out {
            let TierItem::Function { module, entry } = &item.item else { panic!("unexpected out ruling {item:?}") };
            out.insert((module.as_str(), entry.as_str()));
        }
    }
    assert_eq!(out, BTreeSet::from([("linalg", "solve_f2"), ("linalg", "solve_f5")]));
}

#[test]
fn b1_loader_refuses_malformed_tables() {
    let table = table_text();
    let cases = [
        (r#""policy_table": 2,"#, r#""policy_table": 2, "extra": [],"#, "table.extra"),
        (r#""flow_rule": "on","#, "", "table.flow_rule"),
        (r#""policy_table": 2,"#, r#""policy_table": 2, "policy_\u0074able": 2,"#, "table.policy_table"),
        (
            r#""form": "capability_separation","#,
            r#""form": "capability_separation", "form": "capability_separation","#,
            "table.form: duplicate key",
        ),
        (r#""policy_table": 2"#, r#""policy_table": -1"#, "table.policy_table"),
        (r#""policy_table": 2"#, r#""policy_table": 2.0"#, "table.policy_table"),
        (r#""policy_table": 2"#, r#""policy_table": 2e0"#, "table.policy_table"),
        (r#""policy_table": 2"#, r#""policy_table": 02"#, "table.policy_table"),
        (r#""policy_table": 2"#, r#""policy_table": 18446744073709551616"#, "number too large"),
        (r#""form": "capability_separation""#, r#""form": "flow_labels""#, "table.form"),
        (r#""form": "capability_separation""#, r#""form": "\udc00""#, "invalid Unicode code point"),
        (r#""flow_rule": "on""#, r#""flow_rule": "off""#, "table.flow_rule"),
        (r#""stop_rule": "capability_separation""#, r#""stop_rule": "other""#, "table.stop_rule"),
        (r#""own""#, r#""imported""#, "table.admitted"),
        (r#""forked_built_in""#, r#""own""#, "table.admitted"),
        (r#""repair_pair""#, r#""unknown_id""#, "table.declassifiers"),
        (r#""preview": "refused""#, r#""preview": "admitted_class""#, "table.capabilities[3].preview"),
        (r#""display": "nothing_after_state_read""#, r#""display": "unchecked""#, "table.capabilities[3].display"),
        (r#""display": "unchecked""#, r#""display": "nothing_after_state_read""#, "table.capabilities[1].display"),
        ("    \"own\",\n", "", "table.capabilities[1].preview"),
        (r#""class": "unknown""#, r#""class": "imported""#, "table.capabilities[4].class"),
        ("\n}\n", "\n}{}\n", "trailing data"),
        ("\n", "\r\n", "CR"),
        ("{\n", "\u{feff}{\n", "BOM"),
    ];
    for (original, replacement, field) in cases {
        let changed = table.replacen(original, replacement, 1);
        assert_ne!(changed, table);
        let error = PolicyTable::load(changed.as_bytes(), BASE_TIER_V2).unwrap_err();
        assert!(error.0.contains(field), "{replacement:?}: {error}");
    }
    let double_lf = format!("{table}\n");
    for bytes in [table.trim_end().as_bytes(), double_lf.as_bytes(), b"\xff\n"] {
        let error = PolicyTable::load(bytes, BASE_TIER_V2).unwrap_err();
        assert!(error.0.starts_with("table: "), "{error}");
    }
    let nested = format!("{}0{}\n", "[".repeat(33), "]".repeat(33));
    let error = PolicyTable::load(nested.as_bytes(), BASE_TIER_V2).unwrap_err();
    assert!(error.0.contains("JSON is nested too deeply"), "{error}");
}

#[test]
fn b1_loader_requires_exactly_one_lf_after_the_json_value() {
    for input in ["{}\n \n", "{} \n", "{}\t\n", "{}\n\n"] {
        let error = PolicyTable::load(input.as_bytes(), BASE_TIER_V2).unwrap_err();
        assert!(error.0.contains("expected one final LF"), "{input:?}: {error}");
    }
    let with_tab = table_text().replacen("{\n", "{\t\n", 1);
    assert!(PolicyTable::load(with_tab.as_bytes(), BASE_TIER_V2).is_ok());
}

#[test]
fn b1_loader_refuses_malformed_base_tier_entries() {
    let base = str::from_utf8(BASE_TIER_V2).unwrap();
    let first = base.split_once("  \"entries\": [\n").unwrap().1.split_once("\n    },").unwrap().0;
    let reason = first.lines().find(|line| line.starts_with("      \"reason\":")).unwrap();
    let clauses = first.split_once("\"clauses\": [").unwrap().1.split_once(']').unwrap().0;
    let source = first.lines().find(|line| line.starts_with("      \"source\":")).unwrap();
    let cases = [
        (base.replacen("      \"ruling\": \"in\",\n", "", 1), "ruling", "unruled"),
        (base.replacen(r#""ruling": "in""#, r#""ruling": "pending""#, 1), "ruling", "unruled"),
        (base.replacen(r#""ruling": "in""#, r#""ruling": null"#, 1), "ruling", "unruled"),
        (base.replacen(reason, r#"      "reason": "","#, 1), "reason", "non-empty"),
        (base.replacen(&format!("\"clauses\": [{clauses}]"), "\"clauses\": []", 1), "clauses", "at least one"),
        (base.replacen(r#""facts": "state-dependent""#, r#""facts": "unknown""#, 1), "facts", "unknown facts"),
        (base.replacen(first, &format!("{first}\n    }},\n{first}"), 1), "entry", "duplicate"),
        (base.replacen(r#""row": "effect""#, r#""row": "positions""#, 1), ".row", r#"duplicate Row("positions")"#),
        (base.replacen(r#""policy_table": 2"#, r#""policy_table": 1"#, 1), "policy_table", "differs"),
        (base.replacen(r#""kind": "function""#, r#""kind": "other""#, 1), "kind", "expected function or row"),
        (base.replacen(r#""kind": "function""#, r#""kind": "function", "extra": 1"#, 1), "extra", "unknown key"),
        (base.replacen(source, r#""source": "rust/../completion.6cs#key","#, 1), "source", "relative"),
        (base.replacen(source, r#""source": "rust\\completion.6cs#key","#, 1), "source", "relative"),
        (base.replacen(source, r#""source": "rust/completion.6cs","#, 1), "source", "relative"),
        // A line number would give the policy another identity whenever code above the definition moves.
        (base.replacen(source, r#""source": "rust/completion.6cs:4","#, 1), "source", "name of a definition"),
        (base.replacen(source, r#""source": "rust/completion.6cs#4","#, 1), "source", "name of a definition"),
        (base.replacen(source, r#""source": "rust/completion.6cs:4#key","#, 1), "source", "relative"),
        (base.replacen(source, r#""source": "rust/completion.6cs#Goal::","#, 1), "source", "name of a definition"),
        (base.replacen(reason, r#""reason": "\uD83D\u0000","#, 1), "reason", "surrogate"),
        (base.replacen(reason, "\"reason\": \"invalid\ttext\",", 1), "reason", "control byte"),
    ];
    for (changed, field, problem) in cases {
        assert_ne!(changed, base);
        let error = repin(changed.as_bytes()).unwrap_err();
        assert!(error.0.contains(field) && error.0.contains(problem), "{field}, {problem}: {error}");
    }
}

fn preview() -> Expr {
    propose(word(&[4]), target("t"))
}

fn row(query: &str) -> Expr {
    read_snapshot_with(query, nat(1), exact(Ty::Nat))
}

fn preview_after(read: Expr) -> Expr {
    let_("fact", read, preview())
}

fn command_tool(body: Expr) -> Program {
    tool(vec![command("go", vec![], exact(Ty::Unit), let_("result", body, unit()))])
}

fn workspace_helper() -> Program {
    tool(vec![helper("go", vec![], exact(Ty::Unit), write_workspace("kept", exact(Ty::Nat), nat(1)))])
}

fn linalg_tool(body: Expr) -> Program {
    let number = |name| helper(name, vec![], exact(Ty::Nat), nat(0)).exported();
    let discard = helper(
        "discard",
        vec![param("f", exact(fn_ty(vec![], exact(Ty::Nat), bound(&[], &[]))))],
        exact(Ty::Unit),
        unit(),
    );
    let mut program = command_tool(body);
    program.modules[0].functions.push(discard);
    program.modules.push(module("linalg", vec![number("rank_f2"), number("solve_f2"), number("additional")]));
    program
}

fn discarded_solve_ref() -> Expr {
    call("discard", vec![Expr::FnRef { module: Some("linalg".into()), name: "solve_f2".into() }])
}

fn admit_tool(table: &PolicyTable, program: &Program, author: AuthorClass, shipped: &[&str]) -> Admission {
    let shipped = shipped.iter().map(|name| name.to_string()).collect();
    let admission = admit_under(table, program, "tool", "go", author, &Grant::none(), &shipped).unwrap();
    assert!(admission.diagnostics.iter().all(|d| !d.code.ends_with("flow_refused")), "{admission:#?}");
    admission
}

#[test]
fn b1_own_and_forked_previews_pass_through_the_admitted_class() {
    let table = PolicyTable::v2().unwrap();
    let program = command_tool(preview());
    for author in [AuthorClass::Own, AuthorClass::ForkedBuiltIn] {
        assert_eq!(table.capability(author).preview, PreviewRule::AdmittedClass);
        let run = admit_tool(&table, &program, author, &[]);
        assert!(run.is_admitted(), "{run:#?}");
        assert_eq!(run.separation, Separation { reads_state: false, prepares_previews: true });
    }

    let restricted = table_text().replacen("    \"own\",\n", "", 1).replacen(
        r#""preview": "admitted_class""#,
        r#""preview": "refused""#,
        1,
    );
    let restricted_base = str::from_utf8(BASE_TIER_V2).unwrap().replace("        \"own\",\n", "");
    let restricted = restricted.replace(BASE_DIGEST, &sha256_hex(restricted_base.as_bytes()));
    let restricted_table = PolicyTable::load(restricted.as_bytes(), restricted_base.as_bytes()).unwrap();
    assert_eq!(admit_tool(&restricted_table, &program, AuthorClass::Own, &[]).codes(), [NOT_GRANTED]);
}

#[test]
fn b1_imported_and_unknown_prepare_no_preview() {
    let table = PolicyTable::v2().unwrap();
    let program = command_tool(preview());
    for author in [AuthorClass::Imported, AuthorClass::Unknown] {
        let run = admit_tool(&table, &program, author, &[]);
        assert_eq!(run.codes(), [NOT_GRANTED], "{run:#?}");
        assert_eq!(run.separation, Separation { reads_state: false, prepares_previews: true });
        assert_eq!(run.diagnostics[0].path, "entry");
        assert!(run.diagnostics[0].note.contains("prepares no preview"));
    }
}

#[test]
fn b1_a_previewing_run_reads_no_state_dependent_fact() {
    let table = PolicyTable::v2().unwrap();
    let mut by_function = command_tool(preview_after(call_in("protection", "position_lock", vec![])));
    // The ruling counts as a state read even when this synthetic body reads no row.
    by_function
        .modules
        .push(module("protection", vec![helper("position_lock", vec![], exact(Ty::Nat), nat(1)).exported()]));
    let declassified = Expr::Declassified { id: "admitted_class".into(), ty: Ty::Nat };
    for program in [
        command_tool(preview_after(row("positions"))),
        by_function,
        command_tool(preview_after(declassified)),
        command_tool(read_receipt(preview(), ReceiptField::N)),
    ] {
        let run = admit_tool(&table, &program, AuthorClass::Own, &["protection"]);
        assert_eq!(run.codes(), [NOT_GRANTED], "{run:#?}");
        assert_eq!(run.separation, Separation { reads_state: true, prepares_previews: true });
        assert!(run.diagnostics[0].note.contains("LG3.13"));
    }
}

#[test]
fn b1_state_independent_rows_are_read_by_any_run() {
    let table = PolicyTable::v2().unwrap();
    assert!(table.state_independent_rows().contains("effect"));
    assert_eq!(table.tier_row("effect").unwrap().facts, Facts::StateIndependent);
    let program = command_tool(row("effect"));
    for author in TOOL_CLASSES {
        let run = admit_tool(&table, &program, author, &[]);
        assert!(run.is_admitted(), "{run:#?}");
        assert_eq!(run.separation, Separation::default());
    }
    let previewing = command_tool(preview_after(row("effect")));
    let run = admit_tool(&table, &previewing, AuthorClass::Own, &[]);
    assert!(run.is_admitted(), "{run:#?}");
    assert_eq!(run.separation, Separation { reads_state: false, prepares_previews: true });
}

#[test]
fn b1_a_read_without_argument_counts_as_a_state_read() {
    let table = PolicyTable::v2().unwrap();
    for query in ["effect", "saved"] {
        let program = command_tool(preview_after(read_snapshot(query, exact(Ty::Nat))));
        let run = admit_tool(&table, &program, AuthorClass::Own, &[]);
        assert_eq!(run.codes(), [NOT_GRANTED], "{run:#?}");
        assert_eq!(run.separation, Separation { reads_state: true, prepares_previews: true });
        assert!(run.diagnostics[0].note.contains("LG3.13"));
    }
}

#[test]
fn b1_an_out_entry_is_refused_by_the_base_tier() {
    let table = PolicyTable::v2().unwrap();
    assert_eq!(table.tier_function("linalg", "solve_f2").unwrap().ruling, Ruling::Out);
    let allowed = linalg_tool(call_in("linalg", "rank_f2", vec![]));
    let run = admit_tool(&table, &allowed, AuthorClass::Own, &["linalg"]);
    assert!(run.is_admitted(), "{run:#?}");
    for (body, function) in [
        (call_in("linalg", "solve_f2", vec![]), "linalg.solve_f2"),
        (discarded_solve_ref(), "linalg.solve_f2"),
        (call_value(Expr::FnRef { module: Some("linalg".into()), name: "solve_f2".into() }, vec![]), "linalg.solve_f2"),
        (call_in("linalg", "additional", vec![]), "linalg.additional"),
    ] {
        let program = linalg_tool(body);
        let run = admit_tool(&table, &program, AuthorClass::Own, &["linalg"]);
        assert_eq!(run.codes(), [NOT_GRANTED], "{run:#?}");
        assert_eq!(run.diagnostics[0].path, "entry");
        assert!(run.diagnostics[0].note.contains(function), "{run:#?}");
        let unshipped = admit_tool(&table, &program, AuthorClass::Own, &[]);
        assert!(unshipped.is_admitted(), "{unshipped:#?}");
    }

    let both = linalg_tool(let_(
        "first",
        call_in("linalg", "solve_f2", vec![]),
        let_("second", call_in("linalg", "additional", vec![]), discarded_solve_ref()),
    ));
    let run = admit_tool(&table, &both, AuthorClass::Own, &["linalg"]);
    assert_eq!(run.codes(), [NOT_GRANTED, NOT_GRANTED], "{run:#?}");
    assert!(run.diagnostics[0].note.contains("linalg.additional"));
    assert!(run.diagnostics[1].note.contains("linalg.solve_f2"));
}

#[test]
fn b1_a_row_outside_the_base_tier_is_refused() {
    let table = PolicyTable::v2().unwrap();
    let program = command_tool(let_("first", row(OUTSIDE), row(OUTSIDE)));
    let run = admit_tool(&table, &program, AuthorClass::Own, &[]);
    assert_eq!(run.codes(), [NOT_GRANTED], "{run:#?}");
    assert_eq!(run.diagnostics[0].path, "entry");
    assert!(run.diagnostics[0].note.contains("read row `repair_list`"));
}

/// OV-5, BND.64, BND.67: the base-tier walk reaches reads inside expression bodies.
#[test]
fn b1_the_base_tier_checks_rows_inside_expression_bodies() {
    let table = PolicyTable::v2().unwrap();
    let ty = exact(Ty::Nat);
    let caps = ChildCaps { steps: Some(100), kernel_cost: None, memory: None, output: None };
    let cases = [
        ("closure", closure(vec![], ty.clone(), row(OUTSIDE))),
        ("match arm", match_(nat(0), vec![(Lit::Nat("0".into()), row(OUTSIDE))], nat(1))),
        ("child body", child(caps, ty.clone(), row(OUTSIDE), None, nat(1))),
        ("repeat body", repeat(nat(1), nat(0), "acc", ty, row(OUTSIDE))),
    ];
    for (what, body) in cases {
        let run = admit_tool(&table, &command_tool(body), AuthorClass::Own, &[]);
        assert_eq!(run.codes(), [NOT_GRANTED], "{what}: {run:#?}");
        assert!(run.diagnostics[0].note.contains("read row `repair_list`"), "{what}: {run:#?}");
    }
}

/// OV-5, BND.64, BND.67: an unqualified call resolves in each caller's module.
#[test]
fn b1_the_base_tier_resolves_local_calls_in_shipped_modules() {
    let table = PolicyTable::v2().unwrap();
    let mut program = command_tool(call_in("protection", "position_lock", vec![]));
    program.modules.extend([
        module(
            "protection",
            vec![helper("position_lock", vec![], exact(Ty::Nat), call_in("linalg", "rank_f2", vec![])).exported()],
        ),
        module(
            "linalg",
            vec![
                helper("rank_f2", vec![], exact(Ty::Nat), call("solve_f2", vec![])).exported(),
                helper("solve_f2", vec![], exact(Ty::Nat), nat(0)).exported(),
            ],
        ),
    ]);
    let run = admit_tool(&table, &program, AuthorClass::Own, &["protection", "linalg"]);
    assert_eq!(run.codes(), [NOT_GRANTED], "{run:#?}");
    assert!(run.diagnostics[0].note.contains("`linalg.solve_f2`"), "{run:#?}");
}

/// OV-5, BND.64, BND.67: self-recursion and mutual recursion terminate in the base-tier walk.
#[test]
fn b1_the_base_tier_checks_rows_through_recursive_calls() {
    let table = PolicyTable::v2().unwrap();
    let entry = || command_tool(call("first", vec![]));
    let read_and_call = |next| let_("fact", row(OUTSIDE), call(next, vec![]));
    let mut recursive = entry();
    recursive.modules[0].functions.push(helper("first", vec![], exact(Ty::Nat), read_and_call("first")));
    let mut mutual = entry();
    mutual.modules[0].functions.extend([
        helper("first", vec![], exact(Ty::Nat), call("second", vec![])),
        helper("second", vec![], exact(Ty::Nat), read_and_call("first")),
    ]);
    for (what, program) in [("recursive", recursive), ("mutual", mutual)] {
        let run = admit_tool(&table, &program, AuthorClass::Own, &[]);
        assert_eq!(run.codes(), [NOT_GRANTED], "{what}: {run:#?}");
        assert!(run.diagnostics[0].note.contains("read row `repair_list`"), "{what}: {run:#?}");
    }
}

/// OV-5, BND.64, BND.67: a shipped entry's private helper is still checked for rows.
#[test]
fn b1_the_base_tier_checks_rows_in_private_shipped_helpers() {
    let table = PolicyTable::v2().unwrap();
    let mut program = command_tool(call_in("linalg", "rank_f2", vec![]));
    program.modules.push(module(
        "linalg",
        vec![
            helper("rank_f2", vec![], exact(Ty::Nat), call("fact", vec![])).exported(),
            helper("fact", vec![], exact(Ty::Nat), row(OUTSIDE)),
        ],
    ));
    let run = admit_tool(&table, &program, AuthorClass::Own, &["linalg"]);
    assert_eq!(run.codes(), [NOT_GRANTED], "{run:#?}");
    assert!(run.diagnostics[0].note.contains("read row `repair_list`"), "{run:#?}");
}

/// LP6-03: a typed kernel operation is a snapshot read of its own row (the checker's `kernel_expr`), so version-1
/// admission judges it as it judges a keyed read: a base tier without its row refuses it, and capability separation
/// counts it as a state read by its row's facts, alone, inside a body, in a shipped helper and beside a preview.
/// Version 1 admits `snapshot` (LP6 tower rows), so the refusal is shown on version 1's table repinned to a tier
/// without the identity tower's rows, which is what version 1 held before them.
#[test]
fn b1_typed_kernel_reads_are_judged_like_keyed_reads() {
    let v1 = PolicyTable::v2().unwrap();
    let without = tier_without(&TOWER_ROWS);
    let snapshot = || kernel(KernelOp::Snapshot(Puzzle::Full), vec![], exact(Ty::State(Puzzle::Full)));
    for (what, program) in [
        ("alone", command_tool(snapshot())),
        ("closure", command_tool(closure(vec![], exact(Ty::State(Puzzle::Full)), snapshot()))),
        ("preview", command_tool(preview_after(snapshot()))),
    ] {
        for author in TOOL_CLASSES {
            let run = admit_tool(&without, &program, author, &[]);
            assert!(!run.is_admitted(), "{what}, {author:?}: {run:#?}");
            assert!(run.separation.reads_state, "{what}, {author:?}: {run:#?}");
            assert!(
                run.diagnostics.iter().any(|d| d.code == NOT_GRANTED && d.note.contains("read row `snapshot`")),
                "{what}, {author:?}: {run:#?}"
            );
            let run = admit_tool(&v1, &program, author, &[]);
            assert!(run.separation.reads_state, "{what}, {author:?}: {run:#?}");
            assert!(!run.diagnostics.iter().any(|d| d.note.contains(OUTSIDE_TIER)), "{what}, {author:?}: {run:#?}");
        }
    }
    // Beside a preview, an own tool is refused by capability separation, and only by it under version 1.
    let run = admit_tool(&v1, &command_tool(preview_after(snapshot())), AuthorClass::Own, &[]);
    assert_eq!(run.separation, Separation { reads_state: true, prepares_previews: true });
    assert_eq!(run.codes(), [NOT_GRANTED], "{run:#?}");
    assert!(run.diagnostics[0].note.contains("LG3.13"), "{run:#?}");
    // An imported tool that read the state through the kernel publishes nothing.
    let run = admit_tool(&v1, &command_tool(publish_view(let_("s", snapshot(), nat(1)))), AuthorClass::Imported, &[]);
    assert_eq!(run.codes(), [NOT_GRANTED], "{run:#?}");
    assert!(run.diagnostics[0].note.contains("publishes nothing"), "{run:#?}");
    // A shipped helper's kernel read is walked too.
    let mut program = command_tool(call_in("linalg", "rank_f2", vec![]));
    program.modules.push(module(
        "linalg",
        vec![helper("rank_f2", vec![], exact(Ty::Nat), let_("s", snapshot(), nat(0))).exported()],
    ));
    let run = admit_tool(&without, &program, AuthorClass::Own, &["linalg"]);
    assert!(run.separation.reads_state, "{run:#?}");
    assert!(run.diagnostics.iter().any(|d| d.note.contains("read row `snapshot`")), "{run:#?}");
    let run = admit_tool(&v1, &program, AuthorClass::Own, &["linalg"]);
    assert!(run.is_admitted(), "{run:#?}");
    assert!(run.separation.reads_state, "{run:#?}");
}

/// The note of a base-tier refusal of a row or a function.
const OUTSIDE_TIER: &str = "is outside the admitted base tier";

/// The identity tower's row names the checker matches (`KernelOp::row`), in base-tier order.
const TOWER_ROWS: [&str; 14] = [
    "snapshot",
    "project",
    "digest",
    "compare",
    "derive",
    "import",
    "reachability",
    "check:exact_pose",
    "check:sticker_test",
    "check:lattice_placement",
    "check:low_height",
    "check:retained_checkpoint",
    "check:label_checkpoint",
    "resolve",
];

/// The tower rows whose facts are state-independent; the others are state-dependent.
const INDEPENDENT_TOWER_ROWS: [&str; 2] = ["import", "resolve"];

/// Version 1's table repinned to the shipped base tier without the row entries `rows`.
fn tier_without(rows: &[&str]) -> PolicyTable {
    let mut tier = str::from_utf8(BASE_TIER_V2).unwrap().to_string();
    for row in rows {
        let head = format!("    {{\n      \"kind\": \"row\",\n      \"row\": \"{row}\",\n");
        let start = tier.find(&head).unwrap_or_else(|| panic!("no row entry `{row}`"));
        let end = start + tier[start..].find("\n    }").unwrap() + "\n    }".len();
        if tier[end..].starts_with(",\n") {
            tier.replace_range(start..end + 2, "");
        } else {
            tier.replace_range(start - 2..end, "");
        }
    }
    let table = repin(tier.as_bytes()).unwrap();
    for row in rows {
        assert!(table.tier_row(row).is_none(), "{row}");
    }
    table
}

fn kernel_read(op: KernelOp, args: Vec<Expr>) -> Expr {
    // The declared unknown type lowering gives a kernel row: it takes the type the row returns.
    kernel(op, args, exact(Ty::Var("_".into())))
}

/// One typed kernel read of each tower row, as a solving-profile command whose parameters supply its operands, with
/// the row's name. Each read is well typed: the checker reports nothing for it.
fn tower_reads(body: impl Fn(Expr) -> Expr) -> Vec<(String, Program)> {
    let state = |puzzle| Ty::State(puzzle);
    let p = |name: &str, ty: Ty| param(name, exact(ty));
    let mut reads = vec![
        (KernelOp::Snapshot(Puzzle::Full), vec![], vec![]),
        (KernelOp::Snapshot(Puzzle::Jumbling), vec![], vec![]),
        (KernelOp::Project(Level::Poses), vec![p("s", state(Puzzle::Jumbling))], vec![var("s")]),
        (KernelOp::Project(Level::Labels), vec![p("s", state(Puzzle::Full))], vec![var("s")]),
        (KernelOp::Digest, vec![p("v", Ty::LevelValue(Puzzle::Jumbling, Level::Poses))], vec![var("v")]),
        (
            KernelOp::Compare(Level::Labels),
            vec![p("a", state(Puzzle::Full)), p("b", state(Puzzle::Full))],
            vec![var("a"), var("b")],
        ),
        (KernelOp::Derive, vec![p("s", state(Puzzle::Full)), p("w", Ty::Word)], vec![var("s"), var("w")]),
        (
            KernelOp::Import,
            vec![p("t", Ty::PoseTable), p("r", Ty::Reachability(Puzzle::Jumbling))],
            vec![var("t"), var("r")],
        ),
        (KernelOp::Reachability, vec![p("s", state(Puzzle::Full))], vec![var("s")]),
        (KernelOp::Resolve, vec![p("r", Ty::RotationRequest)], vec![var("r")]),
    ];
    for goal in Goal::ALL {
        let puzzle = goal.puzzles()[0];
        let mut args = vec![var("s")];
        if goal.takes_bound() {
            args.push(nat(3));
        }
        reads.push((KernelOp::Check(goal), vec![p("s", state(puzzle))], args));
    }
    reads
        .into_iter()
        .map(|(op, params, args)| {
            let read = body(kernel_read(op, args));
            let program = tool(vec![command("go", params, exact(Ty::Unit), let_("result", read, unit()))]);
            assert!(check(&program).unwrap().is_admitted(), "{op:?}: {program:#?}");
            (op.row(), program)
        })
        .collect()
}

/// LP6 tower rows: version 1's base tier holds one entry for each row name of the identity tower, all ruled in,
/// `import` and `resolve` with state-independent facts and the others with state-dependent facts.
#[test]
fn b1_the_identity_tower_rows_are_in_the_base_tier() {
    let table = PolicyTable::v2().unwrap();
    let tier = table.base_tier();
    let tower_start = tier.len() - TOWER_ROWS.len() - V2_ADDED_ROWS.len();
    let tower: Vec<&str> = tier[tower_start..tower_start + TOWER_ROWS.len()]
        .iter()
        .map(|entry| match &entry.item {
            TierItem::Row(row) => row.as_str(),
            other => panic!("unexpected tier item {other:?}"),
        })
        .collect();
    assert_eq!(tower, TOWER_ROWS);
    let mut names: BTreeSet<String> = Goal::ALL.into_iter().map(|goal| KernelOp::Check(goal).row()).collect();
    for op in [
        KernelOp::Snapshot(Puzzle::Full),
        KernelOp::Snapshot(Puzzle::Jumbling),
        KernelOp::Project(Level::Poses),
        KernelOp::Digest,
        KernelOp::Compare(Level::Poses),
        KernelOp::Derive,
        KernelOp::Import,
        KernelOp::Reachability,
        KernelOp::Resolve,
    ] {
        names.insert(op.row());
    }
    assert_eq!(names, TOWER_ROWS.iter().map(|row| row.to_string()).collect());
    for row in TOWER_ROWS {
        let entry = table.tier_row(row).unwrap_or_else(|| panic!("no entry for `{row}`"));
        assert_eq!(entry.ruling, Ruling::In, "{row}");
        assert!(table.admits_row(row), "{row}");
        let facts = if INDEPENDENT_TOWER_ROWS.contains(&row) { Facts::StateIndependent } else { Facts::StateDependent };
        assert_eq!(entry.facts, facts, "{row}");
        assert!(entry.clauses.iter().any(|clause| clause == "OV-5"), "{row}");
        assert!(!entry.reason.is_empty() && !entry.lean.is_empty(), "{row}");
    }
    let independent = table.state_independent_rows();
    for row in INDEPENDENT_TOWER_ROWS {
        assert!(independent.contains(row), "{row}");
    }
}

/// LP6 tower rows: under version 1 a solving-profile program's typed kernel read of each tower row is admitted for
/// every tool class when the run prepares no preview, and the base-tier refusal the read got before (version 1's
/// table without the tower rows) is gone. Capability separation counts a state-dependent row as a state read and a
/// state-independent one as none.
#[test]
fn b1_typed_kernel_reads_of_the_tower_rows_are_admitted() {
    let v1 = PolicyTable::v2().unwrap();
    let before = tier_without(&TOWER_ROWS);
    let reads = tower_reads(|read| read);
    assert_eq!(reads.len(), 16);
    for (row, program) in &reads {
        let dependent = !INDEPENDENT_TOWER_ROWS.contains(&row.as_str());
        for author in TOOL_CLASSES {
            let refused = admit_tool(&before, program, author, &[]);
            let note = format!("read row `{row}` {OUTSIDE_TIER}");
            assert_eq!(refused.codes(), [NOT_GRANTED], "{row}, {author:?}: {refused:#?}");
            assert!(refused.diagnostics[0].note.contains(&note), "{row}, {author:?}: {refused:#?}");
            let run = admit_tool(&v1, program, author, &[]);
            assert!(run.is_admitted(), "{row}, {author:?}: {run:#?}");
            assert_eq!(run.separation, Separation { reads_state: dependent, prepares_previews: false }, "{row}");
        }
    }
}

/// LP6 tower rows, BND.39, OV-5: a state-dependent tower row is admitted only in a run that prepares no preview; a
/// state-independent one (`import`, `resolve`) is admitted in a previewing run too.
#[test]
fn b1_only_state_independent_tower_rows_are_read_beside_a_preview() {
    let table = PolicyTable::v2().unwrap();
    for (row, program) in tower_reads(|read| let_("fact", read, preview())) {
        for author in [AuthorClass::Own, AuthorClass::ForkedBuiltIn] {
            let run = admit_tool(&table, &program, author, &[]);
            if INDEPENDENT_TOWER_ROWS.contains(&row.as_str()) {
                assert!(run.is_admitted(), "{row}, {author:?}: {run:#?}");
                assert_eq!(run.separation, Separation { reads_state: false, prepares_previews: true }, "{row}");
            } else {
                assert_eq!(run.codes(), [NOT_GRANTED], "{row}, {author:?}: {run:#?}");
                assert!(run.diagnostics[0].note.contains("LG3.13"), "{row}, {author:?}: {run:#?}");
                assert_eq!(run.separation, Separation { reads_state: true, prepares_previews: true }, "{row}");
            }
        }
        // Imported and unknown tools prepare no preview at all, whatever they read.
        for author in [AuthorClass::Imported, AuthorClass::Unknown] {
            let run = admit_tool(&table, &program, author, &[]);
            assert!(run.diagnostics.iter().any(|d| d.note.contains("prepares no preview")), "{row}: {run:#?}");
        }
    }
}

/// LP6 tower rows: a kernel row name outside the base tier is still refused. With the owner's option (b), a tier
/// without `derive`, a typed `derive` read is refused while the other tower rows are admitted; a keyed or keyless
/// read of an engine row outside the tier is refused under version 1.
#[test]
fn b1_a_kernel_row_outside_the_base_tier_is_still_refused() {
    let without_derive = tier_without(&["derive"]);
    for (row, program) in tower_reads(|read| read) {
        let run = admit_tool(&without_derive, &program, AuthorClass::Own, &[]);
        if row == "derive" {
            assert_eq!(run.codes(), [NOT_GRANTED], "{run:#?}");
            assert!(run.diagnostics[0].note.contains(&format!("read row `derive` {OUTSIDE_TIER}")), "{run:#?}");
        } else {
            assert!(run.is_admitted(), "{row}: {run:#?}");
        }
    }
    let v1 = PolicyTable::v2().unwrap();
    for program in [command_tool(row(OUTSIDE)), command_tool(read_snapshot("retained_checkpoint", exact(Ty::Nat)))] {
        let run = admit_tool(&v1, &program, AuthorClass::Own, &[]);
        assert!(run.diagnostics.iter().any(|d| d.code == NOT_GRANTED && d.note.contains(OUTSIDE_TIER)), "{run:#?}");
    }
}

/// A keyless read is served from the workspace store first and from the engine on a miss, so a name the checker knows
/// as an engine row is judged as that row: outside the base tier it is refused; a base-tier row and a plain record
/// name are admitted, and every keyless read still counts as a state read.
#[test]
fn b1_keyless_reads_of_engine_rows_are_judged_by_the_base_tier() {
    let table = PolicyTable::v2().unwrap();
    let keyless = |query: &str| command_tool(read_snapshot(query, exact(Ty::Nat)));
    // The end tests' rows are outside the base tier; the tower's `check:<goal>` rows are in it (LP6 tower rows).
    for query in ["sticker_test", "retained_checkpoint", "label_checkpoint"] {
        let run = admit_tool(&table, &keyless(query), AuthorClass::Own, &[]);
        // `sticker_test` read as a number is also a type mismatch (LB3.2); the base tier refuses it either way.
        let refused =
            run.diagnostics.iter().any(|d| d.code == NOT_GRANTED && d.note.contains(&format!("read row `{query}`")));
        assert!(refused, "{query}: {run:#?}");
    }
    for query in ["positions", "effect", "saved", "derive", "snapshot", "check:exact_pose"] {
        let run = admit_tool(&table, &keyless(query), AuthorClass::Own, &[]);
        assert!(run.is_admitted(), "{query}: {run:#?}");
        assert!(run.separation.reads_state, "{query}: {run:#?}");
    }
}

#[test]
fn b1_imported_runs_that_read_state_publish_nothing() {
    let table = PolicyTable::v2().unwrap();
    let state = command_tool(publish_view(row("positions")));
    for author in [AuthorClass::Imported, AuthorClass::Unknown] {
        let run = admit_tool(&table, &state, author, &[]);
        assert_eq!(run.codes(), [NOT_GRANTED], "{run:#?}");
        assert!(run.diagnostics[0].note.contains("publishes nothing"));
    }
    for author in [AuthorClass::Own, AuthorClass::ForkedBuiltIn] {
        let run = admit_tool(&table, &state, author, &[]);
        assert!(run.is_admitted(), "{run:#?}");
    }
    let independent = command_tool(publish_view(row("effect")));
    let run = admit_tool(&table, &independent, AuthorClass::Imported, &[]);
    assert!(run.is_admitted(), "{run:#?}");
    assert!(!run.separation.reads_state);
}

#[test]
fn b1_reads_without_preview_are_admitted_for_every_class() {
    let table = PolicyTable::v2().unwrap();
    let program = command_tool(row("positions"));
    for author in TOOL_CLASSES {
        let run = admit_tool(&table, &program, author, &[]);
        assert!(run.is_admitted(), "{run:#?}");
        assert_eq!(run.separation, Separation { reads_state: true, prepares_previews: false });
        assert!(run.open_cells.is_empty());
    }
}

#[test]
fn choices_follow_positions_for_solver_tools_only() {
    let table = PolicyTable::v2().unwrap();
    let read = |name| read_snapshot_with(name, unit(), exact(Ty::Nat));
    let program = command_tool(read("choices"));
    let summary = check(&program).unwrap();
    let summary = summary.summary("tool", "go").unwrap();
    assert!(summary.rows.contains(&c600_check::Row::Read("choices".into())));
    for author in TOOL_CLASSES {
        for make in [command_tool, |r| command_tool(preview_after(r)), |r| command_tool(publish_view(r))] {
            let a = admit_tool(&table, &make(read("choices")), author, &[]);
            let b = admit_tool(&table, &make(read("positions")), author, &[]);
            assert_eq!((a.codes(), a.separation), (b.codes(), b.separation), "{author:?}");
        }
    }
}

#[test]
fn choices_are_closed_to_shipped_code() {
    let table = PolicyTable::v2().unwrap();
    let read = || read_snapshot_with("choices", unit(), exact(Ty::Nat));
    let program = tool(vec![command("go", vec![], exact(Ty::Nat), read()).exported()]);
    for name in ["positions", "choices"] {
        let class = BTreeSet::from([c600_check::Row::Read(name.into())]);
        let built = admit_built_in(&program, "tool", "go", &class, &Grant::none(), &table.policy()).unwrap();
        assert!(built.codes().contains(&NOT_GRANTED), "{name}: {built:?}");
    }
    let mut linked = command_tool(call_in("linalg", "rank_f2", vec![]));
    linked.modules.push(module(
        "linalg",
        vec![
            helper("rank_f2", vec![], exact(Ty::Nat), call("fact", vec![])).exported(),
            helper("fact", vec![], exact(Ty::Nat), read()),
        ],
    ));
    assert_eq!(admit_tool(&table, &linked, AuthorClass::Own, &["linalg"]).codes(), [NOT_GRANTED]);
}

#[test]
fn b1_built_in_authors_are_admitted_elsewhere() {
    let table = PolicyTable::v2().unwrap();
    let program = tool(vec![command("go", vec![], exact(Ty::Unit), unit()).exported()]);
    let none = BTreeSet::new();
    let error = admit_under(&table, &program, "tool", "go", AuthorClass::BuiltIn, &Grant::none(), &none).unwrap_err();
    assert!(error.0.contains("admit_built_in"), "{error}");
    let class_rows = BTreeSet::new();
    let built_in = admit_built_in(&program, "tool", "go", &class_rows, &Grant::none(), &table.policy()).unwrap();
    assert!(built_in.is_admitted(), "{built_in:#?}");
}

#[test]
fn b1_a_helper_workspace_change_stays_undeclared() {
    let table = PolicyTable::v2().unwrap();
    let run = admit_tool(&table, &workspace_helper(), AuthorClass::Own, &[]);
    assert_eq!(run.codes(), [EFFECT_UNDECLARED], "{run:#?}");
    assert_eq!(run.diagnostics[0].path, "entry");
}

#[test]
fn ct_bnd_24_v1_emits_no_flow_refusal() {
    let table = PolicyTable::v2().unwrap();
    let programs = [
        command_tool(preview()),
        command_tool(preview_after(row("positions"))),
        command_tool(preview_after(row("effect"))),
        command_tool(preview_after(read_snapshot("saved", exact(Ty::Nat)))),
        command_tool(read_receipt(preview(), ReceiptField::N)),
        command_tool(preview_after(Expr::Declassified { id: "admitted_class".into(), ty: Ty::Nat })),
        linalg_tool(discarded_solve_ref()),
        command_tool(row(OUTSIDE)),
        command_tool(publish_view(row("positions"))),
        command_tool(row("positions")),
        workspace_helper(),
    ];
    for program in &programs {
        for author in TOOL_CLASSES {
            // The shared helper checks the codes here and in every admission case above.
            admit_tool(&table, program, author, &["linalg"]);
        }
    }
}

/// B2, OV-5's first fork limit: a forked built-in tool is never a fork of a research-tier module in the solving
/// profile. The same previewing fork passes when its parent is a shipped module outside the research tier (a fork of
/// the repair list is a program) and is refused with `LG3:capability.not_granted` when its parent is a research-tier
/// module, beside what `admit_under` finds; the fork's own admission is otherwise `admit_under`'s.
#[test]
fn b2_a_fork_of_a_research_tier_module_is_refused() {
    let table = PolicyTable::v2().unwrap();
    let program = command_tool(preview());
    let research: BTreeSet<String> = ["search", "strategies"].into_iter().map(String::from).collect();
    let shipped = BTreeSet::new();
    let fork = |lineage: &[&str]| {
        admit_fork_under(&table, &program, "tool", "go", lineage, &research, &Grant::none(), &shipped).unwrap()
    };
    let plain = admit_under(&table, &program, "tool", "go", AuthorClass::ForkedBuiltIn, &Grant::none(), &shipped);
    assert!(plain.unwrap().is_admitted());
    let repair_fork = fork(&["repair"]);
    assert!(repair_fork.is_admitted(), "{repair_fork:#?}");
    assert_eq!(repair_fork.separation, Separation { reads_state: false, prepares_previews: true });
    // A fork of a fork is judged by its whole line: a research-tier module anywhere in it refuses.
    for (parent, lineage) in [
        ("search", &["search"][..]),
        ("strategies", &["strategies"][..]),
        ("search", &["my_fork", "search"][..]),
        ("strategies", &["repair", "strategies"][..]),
    ] {
        let refused = fork(lineage);
        assert_eq!(refused.codes(), [NOT_GRANTED], "{parent}");
        let note = &refused.diagnostics[0].note;
        assert!(note.contains(parent) && note.contains("research-tier"), "{note}");
    }
    let fork_of_fork = fork(&["my_fork", "repair"]);
    assert!(fork_of_fork.is_admitted(), "{fork_of_fork:#?}");
    let unrecorded = fork(&[]);
    assert_eq!(unrecorded.codes(), [NOT_GRANTED], "an unrecorded lineage reads unknown");
    assert!(unrecorded.diagnostics[0].note.contains("BND.21"));
    // A fork whose own body is refused keeps that refusal and gains the fork limit's.
    let reading = command_tool(preview_after(row("positions")));
    let both = admit_fork_under(&table, &reading, "tool", "go", &["search"], &research, &Grant::none(), &shipped);
    assert_eq!(both.unwrap().codes(), [NOT_GRANTED, NOT_GRANTED]);
}

const V1_ROWS: [&str; 26] = [
    "positions",
    "labels",
    "effect",
    "protection",
    "replay",
    "setups",
    "structure.compare",
    "filter.preview",
    "structure.layer",
    "orbits",
    "journal",
    "choices",
    "snapshot",
    "project",
    "digest",
    "compare",
    "derive",
    "import",
    "reachability",
    "check:exact_pose",
    "check:sticker_test",
    "check:lattice_placement",
    "check:low_height",
    "check:retained_checkpoint",
    "check:label_checkpoint",
    "resolve",
];

const V2_ADDED_ROWS: [&str; 7] = ["heights", "height_counts", "nu", "rim_summary", "covers", "straddlers", "units"];

#[test]
fn never_1_imported_unknown_or_built_in_reads_no_more_than_before() {
    let table = PolicyTable::v2().unwrap();
    let v1_set: BTreeSet<&str> = V1_ROWS.into_iter().collect();
    let v2_set: BTreeSet<&str> = V1_ROWS.into_iter().chain(V2_ADDED_ROWS).collect();

    for name in V2_ADDED_ROWS {
        for body in [row(name), read_snapshot(name, exact(Ty::Nat))] {
            let program = command_tool(body);
            for author in [AuthorClass::Own, AuthorClass::ForkedBuiltIn] {
                let run = admit_tool(&table, &program, author, &[]);
                assert!(run.is_admitted(), "{name}, {author:?}: {run:#?}");
                assert_eq!(run.separation, Separation { reads_state: true, prepares_previews: false }, "{name}");
            }
            for author in [AuthorClass::Imported, AuthorClass::Unknown] {
                let run = admit_tool(&table, &program, author, &[]);
                assert_eq!(run.codes(), [NOT_GRANTED], "{name}, {author:?}: {run:#?}");
                assert!(run.diagnostics[0].note.contains(OUTSIDE_TIER), "{name}, {author:?}: {run:#?}");
            }
        }
        // Built-in scripts use class_rows only and never gain base-tier rows.
        let built_prog = tool(vec![command("go", vec![], exact(Ty::Nat), row(name)).exported()]);
        let err = admit_under(&table, &built_prog, "tool", "go", AuthorClass::BuiltIn, &Grant::none(), &BTreeSet::new());
        assert!(err.is_err(), "built_in must not use admit_under for {name}");
        let class_rows = BTreeSet::from([c600_check::Row::Read("positions".into())]);
        let built = admit_built_in(&built_prog, "tool", "go", &class_rows, &Grant::none(), &table.policy()).unwrap();
        assert!(built.codes().contains(&NOT_GRANTED), "built_in must not read {name}: {built:#?}");
    }

    // Compare every author with every candidate row: only own and forked_built_in gain the seven.
    let all_candidates: Vec<&str> = V1_ROWS
        .into_iter()
        .chain(V2_ADDED_ROWS)
        .chain(["repair_list", "seam_facts", "word_check", "correction_set_check", "correction_lookup", "classify", "survey"])
        .collect();
    for author in TOOL_CLASSES {
        let mut admitted = BTreeSet::new();
        for &name in &all_candidates {
            if admit_tool(&table, &command_tool(row(name)), author, &[]).is_admitted() {
                admitted.insert(name);
            }
        }
        let expected = match author {
            AuthorClass::Own | AuthorClass::ForkedBuiltIn => &v2_set,
            AuthorClass::Imported | AuthorClass::Unknown => &v1_set,
            AuthorClass::BuiltIn => unreachable!(),
        };
        assert_eq!(&admitted, expected, "author {author:?} admitted rows widened or drifted");
    }
}

#[test]
fn never_2_repair_list_or_any_row_beyond_the_seven_is_refused() {
    let table = PolicyTable::v2().unwrap();
    let expected: BTreeSet<String> = V1_ROWS.into_iter().chain(V2_ADDED_ROWS).map(str::to_string).collect();

    // Keyless and keyed reads of repair_list must both be refused statically for every class.
    for body in [row("repair_list"), read_snapshot("repair_list", exact(Ty::Nat))] {
        let program = command_tool(body);
        for author in TOOL_CLASSES {
            let run = admit_tool(&table, &program, author, &[]);
            assert_eq!(run.codes(), [NOT_GRANTED], "repair_list, {author:?}: {run:#?}");
            assert!(run.diagnostics[0].note.contains("read row `repair_list`"), "{author:?}: {run:#?}");
        }
    }
    let built_repair = tool(vec![command("go", vec![], exact(Ty::Nat), row("repair_list")).exported()]);
    let built = admit_built_in(&built_repair, "tool", "go", &BTreeSet::new(), &Grant::none(), &table.policy()).unwrap();
    assert!(built.codes().contains(&NOT_GRANTED), "built_in repair_list: {built:#?}");

    // Any row beyond the seven, wildcards, and defaults are refused for every class.
    let forbidden = [
        "repair_list",
        "seam_facts",
        "word_check",
        "correction_set_check",
        "correction_lookup",
        "classify",
        "survey",
        "sticker_test",
        "retained_checkpoint",
        "label_checkpoint",
        "*",
        "heights*",
        "jumble_*",
        "all",
        "default",
    ];
    for name in forbidden {
        for author in TOOL_CLASSES {
            let run = admit_tool(&table, &command_tool(row(name)), author, &[]);
            assert!(!run.is_admitted(), "{name}, {author:?}: {run:#?}");
            let refused = run.diagnostics.iter().any(|d| d.code == NOT_GRANTED && d.note.contains(OUTSIDE_TIER));
            assert!(refused, "{name}, {author:?}: {run:#?}");
        }
    }

    // The loader refuses wildcard row names and non-admitted or wildcard classes.
    let base = str::from_utf8(BASE_TIER_V2).unwrap();
    for bad_row in ["*", "heights*"] {
        let mutated = base.replacen(r#""row": "positions""#, &format!(r#""row": "{bad_row}""#), 1);
        assert!(repin(mutated.as_bytes()).is_err(), "loader accepted wildcard row {bad_row:?}");
    }
    for bad_class in [r#"["*"]"#, r#"["imported"]"#, r#"["unknown"]"#, r#"["built_in"]"#, "[]"] {
        let mutated = base.replacen(
            r#""row": "positions","#,
            &format!(r#""row": "positions", "classes": {bad_class},"#),
            1,
        );
        assert!(repin(mutated.as_bytes()).is_err(), "loader accepted bad classes {bad_class}");
    }
    assert_eq!(table.admitted_rows(), expected);
}

#[test]
fn never_3_reading_any_of_the_seven_rows_forbids_preview() {
    let table = PolicyTable::v2().unwrap();
    let rec_ty = || Ty::Record(vec![("n".into(), exact(Ty::Nat)), ("w".into(), exact(Ty::Word))]);
    let list_ty = || Ty::List(Box::new(exact(Ty::Word)));

    for name in V2_ADDED_ROWS {
        for author in [AuthorClass::Own, AuthorClass::ForkedBuiltIn] {
            for (kind, read_expr) in [("keyed", row(name)), ("keyless", read_snapshot(name, exact(Ty::Nat)))] {
                // Direct read beside a preview.
                let direct = command_tool(preview_after(read_expr.clone()));

                // Through a local helper function.
                let mut via_helper = command_tool(preview_after(call("obs", vec![])));
                via_helper.modules[0].functions.push(helper("obs", vec![], exact(Ty::Nat), read_expr.clone()));

                // Through an imported user module.
                let mut via_import = command_tool(preview_after(call_in("observer", "read_it", vec![])));
                via_import
                    .modules
                    .push(module("observer", vec![helper("read_it", vec![], exact(Ty::Nat), read_expr.clone()).exported()]));

                for (route, program) in [("direct", direct), ("helper", via_helper), ("import", via_import)] {
                    let run = admit_tool(&table, &program, author, &[]);
                    assert_eq!(run.codes(), [NOT_GRANTED], "{name} ({kind}, {route}, {author:?}): {run:#?}");
                    assert_eq!(
                        run.separation,
                        Separation { reads_state: true, prepares_previews: true },
                        "{name} ({kind}, {route}, {author:?})"
                    );
                    assert!(
                        run.diagnostics[0].note.contains("LG3.13"),
                        "{name} ({kind}, {route}, {author:?}): {run:#?}"
                    );
                }

                // Returning a word directly, through a helper, inside a record, inside a list, through an imported
                // module, or writing a macro or draft row must also be refused.
                let ret_direct = tool(vec![command(
                    "go",
                    vec![],
                    exact(Ty::Word),
                    let_("fact", read_expr.clone(), word(&[4])),
                )]);

                let mut ret_helper = tool(vec![command("go", vec![], exact(Ty::Word), call("make_word", vec![]))]);
                ret_helper.modules[0].functions.push(helper(
                    "make_word",
                    vec![],
                    exact(Ty::Word),
                    let_("fact", read_expr.clone(), word(&[4])),
                ));

                let ret_record = tool(vec![command(
                    "go",
                    vec![],
                    exact(rec_ty()),
                    let_("fact", read_expr.clone(), record(vec![("n", var("fact")), ("w", word(&[4]))])),
                )]);

                let ret_list = tool(vec![command(
                    "go",
                    vec![],
                    exact(list_ty()),
                    let_("fact", read_expr.clone(), list(exact(Ty::Word), vec![word(&[4])])),
                )]);

                let mut ret_import =
                    tool(vec![command("go", vec![], exact(Ty::Word), call_in("observer", "make_word", vec![]))]);
                ret_import.modules.push(module(
                    "observer",
                    vec![helper("make_word", vec![], exact(Ty::Word), let_("fact", read_expr.clone(), word(&[4]))).exported()],
                ));

                let write_macro = command_tool(let_(
                    "fact",
                    read_expr.clone(),
                    write_workspace("macro/step", exact(Ty::Word), word(&[4])),
                ));

                let write_draft = command_tool(let_(
                    "fact",
                    read_expr.clone(),
                    write_workspace("solving/draft/core", exact(Ty::Word), word(&[4])),
                ));

                let write_draft_text = command_tool(let_(
                    "fact",
                    read_expr,
                    write_workspace("solving/draft/core", exact(Ty::Text), Expr::Lit(Lit::Text("step".into()))),
                ));

                for (route, program) in [
                    ("return-word", ret_direct),
                    ("return-helper", ret_helper),
                    ("return-record", ret_record),
                    ("return-list", ret_list),
                    ("return-import", ret_import),
                    ("write-macro", write_macro),
                    ("write-draft", write_draft),
                    ("write-draft-text", write_draft_text),
                ] {
                    let run = admit_tool(&table, &program, author, &[]);
                    assert_eq!(run.codes(), [NOT_GRANTED], "{name} ({kind}, {route}, {author:?}): {run:#?}");
                    assert!(run.separation.reads_state, "{name} ({kind}, {route}, {author:?})");
                    assert!(
                        run.diagnostics[0].note.contains("LG3.13"),
                        "{name} ({kind}, {route}, {author:?}): {run:#?}"
                    );
                }
            }
        }
    }

    // Older rows keep the ruling of 26 November 2026: returning a word stays allowed there.
    for older in ["positions", "choices"] {
        for author in [AuthorClass::Own, AuthorClass::ForkedBuiltIn] {
            let ret_word = tool(vec![command(
                "go",
                vec![],
                exact(Ty::Word),
                let_("fact", row(older), word(&[4])),
            )]);
            let run = admit_tool(&table, &ret_word, author, &[]);
            assert!(run.is_admitted(), "older row {older}, {author:?} must allow returning a word: {run:#?}");
        }
    }
}

#[test]
fn never_4_v1_tampered_byte_or_mixed_files_do_not_load() {
    let table_str = table_text();
    let base_str = str::from_utf8(BASE_TIER_V2).unwrap();

    // Version 1 table + version 1 base tier must not load.
    let v1_base = base_str.replacen(r#""policy_table": 2"#, r#""policy_table": 1"#, 1);
    let v1_table = table_str
        .replacen(r#""policy_table": 2"#, r#""policy_table": 1"#, 1)
        .replacen("base-tier-v2.json", "base-tier-v1.json", 1)
        .replace(BASE_DIGEST, &sha256_hex(v1_base.as_bytes()));
    assert!(
        PolicyTable::load(v1_table.as_bytes(), v1_base.as_bytes()).is_err(),
        "version 1 table must not load"
    );

    // One changed byte in the base tier or in the table's digest must not load.
    let mut one_byte_base = BASE_TIER_V2.to_vec();
    let pos = one_byte_base.iter().position(|&b| b == b'e').unwrap();
    one_byte_base[pos] = b'E';
    assert!(PolicyTable::load(TABLE_V2, &one_byte_base).is_err(), "one changed byte in base tier must not load");

    let mut one_byte_table = TABLE_V2.to_vec();
    let hex_pos = table_str.find(BASE_DIGEST).unwrap();
    one_byte_table[hex_pos] = if one_byte_table[hex_pos] == b'0' { b'1' } else { b'0' };
    assert!(PolicyTable::load(&one_byte_table, BASE_TIER_V2).is_err(), "one changed byte in table must not load");

    // Mix of v1 and v2 files must not load.
    assert!(PolicyTable::load(TABLE_V2, v1_base.as_bytes()).is_err(), "v2 table + v1 base must not load");
    assert!(PolicyTable::load(v1_table.as_bytes(), BASE_TIER_V2).is_err(), "v1 table + v2 base must not load");
    let wrong_list = table_str.replacen("base-tier-v2.json", "base-tier-v1.json", 1);
    assert!(PolicyTable::load(wrong_list.as_bytes(), BASE_TIER_V2).is_err(), "table naming base-tier-v1 must not load");
}

const BOTH: Separation = Separation { reads_state: true, prepares_previews: true };

/// [`admit_tool`] on `puzzle`.
fn admit_there(
    puzzle: Option<Puzzle>,
    table: &PolicyTable,
    program: &Program,
    author: AuthorClass,
    shipped: &[&str],
) -> Admission {
    let shipped = shipped.iter().map(|name| name.to_string()).collect();
    admit_on(puzzle, table, program, "tool", "go", author, &Grant::none(), &shipped).unwrap()
}

/// Programs that read the state in each way that version 3 opens, and prepare a preview in the same command.
fn joint_tools() -> Vec<(&'static str, Program)> {
    let mut by_function = command_tool(preview_after(call_in("protection", "position_lock", vec![])));
    by_function
        .modules
        .push(module("protection", vec![helper("position_lock", vec![], exact(Ty::Nat), nat(1)).exported()]));
    vec![
        ("a row", command_tool(preview_after(row("positions")))),
        ("two rows", command_tool(let_("first", row("labels"), preview_after(row("positions"))))),
        ("a kept value", command_tool(preview_after(read_snapshot("saved", exact(Ty::Nat))))),
        ("a shipped function", by_function),
        ("a preview before the read", command_tool(let_("first", preview(), row("positions")))),
    ]
}

/// Owner, 31 December 2026 (Q9.5): one command of the solver's own tool on 600-cell-Full reads the state and prepares
/// a preview.
#[test]
fn v3_an_own_tool_on_full_reads_and_prepares_in_one_command() {
    let table = PolicyTable::v3().unwrap();
    for (what, program) in joint_tools() {
        let run = admit_there(Some(Puzzle::Full), &table, &program, AuthorClass::Own, &["protection"]);
        assert!(run.is_admitted(), "{what}: {run:#?}");
        assert_eq!(run.separation, BOTH, "{what}");
    }
}

/// The exception is for the solver's own tools alone (Q9.5): a command that uses a function of a module which is neither the
/// solver's own nor shipped, such as a copy of a built-in one, keeps the two apart, whatever that function does, and the
/// refusal names the module. Without a use of it the command is as any other.
#[test]
fn v3_never_with_a_function_of_a_module_that_is_not_the_solvers_own() {
    let table = PolicyTable::v3().unwrap();
    let copy = || module("copy", vec![helper("locks", vec![], exact(Ty::Nat), nat(1)).exported()]);
    let mut reads = command_tool(preview_after(call_in("copy", "locks", vec![])));
    let body = std::mem::replace(&mut reads.modules[0].functions[0].body, unit());
    reads.modules[0].functions[0].body = let_("state", row("positions"), body);
    reads.modules.push(copy());
    let through_own = {
        let mut program = command_tool(let_("state", row("positions"), preview_after(call("through", vec![]))));
        program.modules[0].functions.push(helper("through", vec![], exact(Ty::Nat), call_in("copy", "locks", vec![])));
        program.modules.push(copy());
        program
    };
    for (what, program) in [("a call", &reads), ("a call through an own function", &through_own)] {
        let run = admit_there(Some(Puzzle::Full), &table, program, AuthorClass::Own, &["protection"]);
        assert_eq!(run.codes(), [NOT_GRANTED], "{what}: {run:#?}");
        assert!(run.diagnostics[0].note.contains("`copy`"), "{what}: {run:#?}");
        assert_eq!(run.separation, BOTH, "{what}");
    }
    let mut unused = command_tool(preview_after(row("positions")));
    unused.modules.push(copy());
    assert!(admit_there(Some(Puzzle::Full), &table, &unused, AuthorClass::Own, &[]).is_admitted());
    // Such a function beside a preview alone, or a read alone, is as before.
    let mut blind = command_tool(preview_after(call_in("copy", "locks", vec![])));
    blind.modules.push(copy());
    assert!(admit_there(Some(Puzzle::Full), &table, &blind, AuthorClass::Own, &[]).is_admitted());
}

/// Nobody else does, nowhere else: another class on Full, the own class on the jumbled puzzle, and a puzzle that the
/// host does not name keep the two apart. A fork stays apart with its lineage recorded.
#[test]
fn v3_never_another_class_or_another_puzzle_reads_and_prepares() {
    let table = PolicyTable::v3().unwrap();
    let research = BTreeSet::new();
    let shipped: BTreeSet<String> = BTreeSet::from(["protection".into()]);
    for (what, program) in joint_tools() {
        for (puzzle, author) in [
            (Some(Puzzle::Full), AuthorClass::ForkedBuiltIn),
            (Some(Puzzle::Full), AuthorClass::Imported),
            (Some(Puzzle::Full), AuthorClass::Unknown),
            (Some(Puzzle::Jumbling), AuthorClass::Own),
            (Some(Puzzle::Jumbling), AuthorClass::ForkedBuiltIn),
            (None, AuthorClass::Own),
        ] {
            let run = admit_there(puzzle, &table, &program, author, &["protection"]);
            assert_eq!(run.codes(), [NOT_GRANTED], "{what}, {author:?} on {puzzle:?}: {run:#?}");
            assert_eq!(run.separation, BOTH, "{what}");
        }
        let fork = admit_fork_under(&table, &program, "tool", "go", &["repair"], &research, &Grant::none(), &shipped);
        assert_eq!(fork.unwrap().codes(), [NOT_GRANTED], "{what}: a fork");
        let built = admit_on(Some(Puzzle::Full), &table, &program, "tool", "go", AuthorClass::BuiltIn, &Grant::none(), &shipped);
        assert!(built.is_err(), "{what}: a built-in tool has its class rows alone");
    }
}

/// The refusal of an own tool says what to do.
#[test]
fn v3_the_refusal_on_the_jumbled_puzzle_says_what_to_do() {
    let table = PolicyTable::v3().unwrap();
    let program = command_tool(preview_after(row("positions")));
    for author in [AuthorClass::Own, AuthorClass::ForkedBuiltIn] {
        let run = admit_there(Some(Puzzle::Jumbling), &table, &program, author, &[]);
        let note = &run.diagnostics[0].note;
        assert!(note.contains("one tool that reads, and another that prepares the preview"), "{note}");
        assert!(note.contains("LG3.13, BND.39, OV-5"), "{note}");
    }
}

/// The exception opens reads of the state alone: what a run learns from its own preview, a declassifier's result, and
/// an observation row of the jumbled solve never meet a preview, on either puzzle.
#[test]
fn v3_never_an_outcome_a_declassifier_or_an_observation_row_beside_a_preview() {
    let table = PolicyTable::v3().unwrap();
    let declassified = Expr::Declassified { id: "admitted_class".into(), ty: Ty::Nat };
    let mut programs = vec![
        ("an outcome", command_tool(read_receipt(preview(), ReceiptField::N))),
        ("a declassifier", command_tool(preview_after(declassified))),
    ];
    programs.extend(V2_ADDED_ROWS.map(|name| (name, command_tool(preview_after(row(name))))));
    for (what, program) in &programs {
        for puzzle in Puzzle::ALL {
            let run = admit_there(Some(puzzle), &table, program, AuthorClass::Own, &[]);
            assert_eq!(run.codes(), [NOT_GRANTED], "{what} on {puzzle:?}: {run:#?}");
        }
    }
}

/// The base tier is version 2's: a search, a rank or a minimise that it leaves out stays out of a command that reads
/// and prepares, and so does a row that it does not list.
#[test]
fn v3_never_an_out_entry_becomes_callable() {
    let (table, before) = (PolicyTable::v3().unwrap(), PolicyTable::v2().unwrap());
    assert_eq!(table.base_tier(), before.base_tier());
    let solve = let_("fact", row("positions"), let_("solved", call_in("linalg", "solve_f2", vec![]), preview()));
    for program in [linalg_tool(solve), command_tool(let_("list", row(OUTSIDE), preview_after(row("positions"))))] {
        let run = admit_there(Some(Puzzle::Full), &table, &program, AuthorClass::Own, &["linalg"]);
        assert_eq!(run.codes(), [NOT_GRANTED], "{run:#?}");
        assert!(run.diagnostics[0].note.contains(OUTSIDE_TIER), "{run:#?}");
    }
}

/// A read of `query` in portions: its declared answer is a record of a portion and of where the next one begins.
fn portion(query: &str) -> Expr {
    let entries = Ty::List(Box::new(exact(Ty::Nat)));
    read_snapshot_with(
        query,
        record(vec![("from", nat(0)), ("limit", nat(8))]),
        exact(Ty::Record(vec![("entries".into(), exact(entries)), ("next".into(), exact(Ty::Int))])),
    )
}

/// Owner, 31 December 2026 (Q11.3): a state is read in portions for observation only. A command that does so prepares no
/// preview and gives no word to the shell, on either puzzle, also through a function of its own.
#[test]
fn v3_a_read_in_portions_is_for_observation_only() {
    let table = PolicyTable::v3().unwrap();
    for name in ["labels", "positions"] {
        for puzzle in Puzzle::ALL {
            for author in [AuthorClass::Own, AuthorClass::ForkedBuiltIn] {
                let run = admit_there(Some(puzzle), &table, &command_tool(portion(name)), author, &[]);
                assert!(run.is_admitted(), "{name}, {author:?} on {puzzle:?}: {run:#?}");
                let mut through = command_tool(preview_after(call("some", vec![])));
                let some = helper("some", vec![], exact(Ty::Nat), let_("some", portion(name), nat(1)));
                through.modules[0].functions.push(some);
                let returned = command("go", vec![], exact(Ty::Word), let_("some", portion(name), word(&[4])));
                let kept = write_workspace("draft/a", exact(Ty::Word), word(&[4]));
                for (what, program) in [
                    ("before a preview", command_tool(preview_after(portion(name)))),
                    ("after a preview", command_tool(let_("first", preview(), portion(name)))),
                    ("in a function", through),
                    ("a returned word", tool(vec![returned])),
                    ("a kept word", command_tool(let_("some", portion(name), kept))),
                ] {
                    let run = admit_there(Some(puzzle), &table, &program, author, &[]);
                    assert_eq!(run.codes(), [NOT_GRANTED], "{name}, {what}, {author:?} on {puzzle:?}: {run:#?}");
                }
            }
        }
        // Where the tool may do both with named pieces, the refusal says so.
        let program = command_tool(preview_after(portion(name)));
        let run = admit_there(Some(Puzzle::Full), &table, &program, AuthorClass::Own, &[]);
        let note = &run.diagnostics[0].note;
        assert!(note.contains("in portions") && note.contains("name the pieces or slots"), "{note}");
    }
}

/// Version 2 stays as it was: its identity, its rows and its verdicts, on every puzzle. Version 3 gives every other
/// verdict that version 2 gives.
#[test]
fn v3_leaves_version_2_and_its_verdicts() {
    let (table, before) = (PolicyTable::v3().unwrap(), PolicyTable::v2().unwrap());
    assert_eq!((before.identity(), before.version()), (TABLE_DIGEST, 2));
    assert_eq!((table.identity(), table.version()), (TABLE_V3_DIGEST, 3));
    assert_eq!(table.identity(), sha256_hex(TABLE_V3));
    assert!(TABLE_V3.ends_with(b"\n") && !TABLE_V3.contains(&b'\r'));
    for class in AuthorClass::ALL {
        let full = (class == AuthorClass::Own).then_some(Puzzle::Full);
        assert_eq!(table.capability(class).reads_and_prepares, full, "{class:?}");
        assert_eq!(before.capability(class).reads_and_prepares, None, "{class:?}");
    }
    for (what, program) in joint_tools() {
        for puzzle in [None, Some(Puzzle::Full), Some(Puzzle::Jumbling)] {
            let run = admit_there(puzzle, &before, &program, AuthorClass::Own, &["protection"]);
            assert_eq!(run.codes(), [NOT_GRANTED], "{what} on {puzzle:?}: {run:#?}");
        }
    }
    let others = [
        command_tool(preview()),
        command_tool(preview_after(row("effect"))),
        command_tool(row("positions")),
        command_tool(row(OUTSIDE)),
        command_tool(row("heights")),
        command_tool(publish_view(row("positions"))),
        linalg_tool(discarded_solve_ref()),
        workspace_helper(),
    ];
    for program in &others {
        for author in TOOL_CLASSES {
            let now = admit_there(Some(Puzzle::Full), &table, program, author, &["linalg"]);
            assert_eq!(now, admit_there(Some(Puzzle::Full), &before, program, author, &["linalg"]), "{author:?}");
        }
    }
}

/// The rule stands in every row of version 3, for the own class and Full alone, and in no row of version 2.
#[test]
fn v3_the_loader_refuses_a_wider_exception() {
    let text = str::from_utf8(TABLE_V3).unwrap();
    let rows = r#""reads_and_prepares": "never""#;
    assert_eq!(text.matches(rows).count(), 4);
    for index in 0..4 {
        let at = text.match_indices(rows).nth(index).unwrap().0;
        for wider in ["full", "jumbling", "any"] {
            let changed = [&text[..at], &rows.replace("never", wider), &text[at + rows.len()..]].concat();
            let error = PolicyTable::load(changed.as_bytes(), BASE_TIER_V2).unwrap_err();
            assert!(error.0.contains("reads_and_prepares"), "{index}, {wider}: {error}");
        }
    }
    for (from, to) in [
        (r#""reads_and_prepares": "full""#, r#""reads_and_prepares": "jumbling""#),
        (",\n      \"reads_and_prepares\": \"full\"", ""),
        ("  \"in_portions\": [\n    \"labels\",\n    \"positions\"\n  ],\n", ""),
        ("    \"labels\",\n    \"positions\"", "    \"labels\",\n    \"repair_list\""),
        (r#""policy_table": 3"#, r#""policy_table": 2"#),
        (r#""policy_table": 3"#, r#""policy_table": 4"#),
    ] {
        let changed = text.replacen(from, to, 1);
        assert_ne!(changed, text);
        assert!(PolicyTable::load(changed.as_bytes(), BASE_TIER_V2).is_err(), "{from} to {to}");
    }
}

/// A callable that reads the state by its declared bound, and names no row.
fn reader() -> QTy {
    exact(fn_ty(vec![], exact(Ty::Nat), bound(&[Effect::ReadSnapshot], &[])))
}

/// The command `go`, which the one who starts it gives `f`.
fn given(f: QTy, body: Expr) -> Program {
    tool(vec![command("go", vec![param("f", f)], exact(Ty::Unit), let_("result", body, unit()))])
}

/// The ways in which a callable that the program did not write reaches its call.
fn unnamed_readers() -> Vec<(&'static str, Program)> {
    let called = || call_value(var("f"), vec![]);
    let mut through_a_helper = given(reader(), call("run", vec![var("f")]));
    through_a_helper.modules[0].functions.push(helper("run", vec![param("f", reader())], exact(Ty::Nat), called()));
    let held = exact(Ty::Record(vec![("read".into(), reader())]));
    let made = exact(fn_ty(vec![], reader(), bound(&[], &[])));
    vec![
        ("a parameter", given(reader(), called())),
        ("a parameter that a helper calls", through_a_helper),
        ("a field", given(held, call_value(field(var("f"), "read"), vec![]))),
        ("what a given callable answers", given(made, call_value(called(), vec![]))),
        ("a stored one", command_tool(call_value(read_snapshot("saved", reader()), vec![]))),
        ("a keyed answer", command_tool(call_value(read_snapshot_with("positions", nat(1), reader()), vec![]))),
    ]
}

/// A read whose row nobody can name is granted to nobody: the walk never sees the body of a callable that comes from outside
/// the program, so it may read any row (BND.21: fail closed).
#[test]
fn never_a_read_through_a_callable_that_nobody_can_look_into() {
    for (version, table) in [(2, PolicyTable::v2().unwrap()), (3, PolicyTable::v3().unwrap())] {
        for (what, program) in unnamed_readers() {
            let report = check(&program).unwrap();
            assert!(report.diagnostics.is_empty(), "{what}: {report:#?}");
            assert!(report.summary("tool", "go").unwrap().rows.contains(&c600_check::Row::Unknown), "{what}");
            for author in TOOL_CLASSES {
                for puzzle in [None, Some(Puzzle::Full), Some(Puzzle::Jumbling)] {
                    let run = admit_there(puzzle, &table, &program, author, &[]);
                    assert!(run.codes().contains(&NOT_GRANTED), "{what}, {author:?}, version {version}: {run:#?}");
                    assert!(run.separation.reads_state, "{what}");
                }
            }
        }
    }
}

/// Nor beside a preview, where version 3 lets the solver's own tool read the state by rows that it names.
#[test]
fn never_such_a_read_beside_a_preview() {
    let table = PolicyTable::v3().unwrap();
    let program = given(reader(), preview_after(call_value(var("f"), vec![])));
    let run = admit_there(Some(Puzzle::Full), &table, &program, AuthorClass::Own, &[]);
    assert_eq!(run.codes(), [NOT_GRANTED], "{run:#?}");
}

/// A callable that the program writes itself is looked into, however it travels: its rows are judged as its other reads.
#[test]
fn a_callable_of_the_programs_own_is_judged_by_the_rows_in_it() {
    let table = PolicyTable::v3().unwrap();
    let run = || helper("run", vec![param("f", reader())], exact(Ty::Nat), call_value(var("f"), vec![]));
    let reads = |query: &str| closure(vec![], exact(Ty::Nat), row(query));
    let given_to_a_helper = |query: &str| {
        let mut program = command_tool(call("run", vec![reads(query)]));
        program.modules[0].functions.push(run());
        program
    };
    let in_a_record = |query: &str| {
        let mut program = command_tool(call("run", vec![field(record(vec![("read", reads(query))]), "read")]));
        program.modules[0].functions.push(run());
        program
    };
    for author in TOOL_CLASSES {
        for make in [&given_to_a_helper as &dyn Fn(&str) -> Program, &in_a_record] {
            let named = admit_tool(&table, &make("positions"), author, &[]);
            assert!(named.is_admitted(), "{author:?}: {named:#?}");
            assert!(named.separation.reads_state, "{author:?}");
            assert_eq!(admit_tool(&table, &make(OUTSIDE), author, &[]).codes(), [NOT_GRANTED], "{author:?}");
        }
    }
}

/// A helper that takes its callable by a fixed bound says of it only that it may read. What the program's own callable reads
/// is known from its body all the same: a declassified read and an outcome in it are refused as anywhere else, and keep the
/// solver's own tool on Full from a preview beside them.
#[test]
fn never_a_hidden_read_in_a_callable_that_a_helper_takes_by_its_bound() {
    let run = || helper("run", vec![param("f", reader())], exact(Ty::Nat), call_value(var("f"), vec![]));
    let hidden = |body: Expr| call("run", vec![closure(vec![], exact(Ty::Nat), body)]);
    let declassified = || Expr::Declassified { id: "repair_pair".into(), ty: Ty::Nat };
    let outcome = || read_receipt(var("receipt"), ReceiptField::N);
    let with_run = |mut program: Program| {
        program.modules[0].functions.push(run());
        program
    };
    let mut named = with_run(command_tool(call("run", vec![fn_ref("pick")])));
    named.modules[0].functions.push(helper("pick", vec![], exact(Ty::Nat), declassified()));
    let receipt = || vec![param("receipt", exact(Ty::Receipt))];
    let given_receipt = with_run(tool(vec![command("go", receipt(), exact(Ty::Unit), let_("n", hidden(outcome()), unit()))]));
    let alone =
        [("a declassified read", with_run(command_tool(hidden(declassified())))), ("by name", named), ("an outcome", given_receipt)];
    let beside = [
        ("a declassified read", with_run(command_tool(preview_after(hidden(declassified()))))),
        ("an outcome", with_run(command_tool(let_("receipt", preview(), hidden(outcome()))))),
    ];
    for table in [PolicyTable::v2().unwrap(), PolicyTable::v3().unwrap()] {
        for (what, program) in alone.iter().chain(&beside) {
            let report = check(program).unwrap();
            assert!(report.diagnostics.is_empty(), "{what}: {report:#?}");
            for author in TOOL_CLASSES {
                for puzzle in [None, Some(Puzzle::Full), Some(Puzzle::Jumbling)] {
                    let run = admit_there(puzzle, &table, program, author, &[]);
                    assert_eq!(run.codes(), [NOT_GRANTED], "{what}, {author:?} on {puzzle:?}: {run:#?}");
                    assert!(run.separation.reads_state, "{what}");
                }
            }
        }
    }
    // The number of a receipt is no outcome in a callable either.
    let id = command_tool(let_(
        "receipt",
        preview(),
        call("run", vec![closure(vec![], exact(Ty::Nat), let_("id", read_receipt(var("receipt"), ReceiptField::Id), nat(1)))]),
    ));
    assert!(admit_there(Some(Puzzle::Full), &PolicyTable::v3().unwrap(), &with_run(id), AuthorClass::Own, &[]).is_admitted());
}

/// A given callable that the program never names changes nothing for what it does with its own.
#[test]
fn a_given_callable_that_is_not_used_refuses_nothing() {
    let table = PolicyTable::v3().unwrap();
    let run = || helper("run", vec![param("f", reader())], exact(Ty::Nat), call_value(var("f"), vec![]));
    let own = || closure(vec![], exact(Ty::Nat), row("positions"));
    let with_run = |body: Expr| {
        let mut program = given(reader(), body);
        program.modules[0].functions.push(run());
        program
    };
    for author in TOOL_CLASSES {
        for unused in [call("run", vec![own()]), let_("f", own(), call("run", vec![var("f")]))] {
            let admission = admit_tool(&table, &with_run(unused), author, &[]);
            assert!(admission.is_admitted(), "{author:?}: {admission:#?}");
        }
        let used = with_run(let_("mine", call("run", vec![own()]), call("run", vec![var("f")])));
        assert_eq!(admit_tool(&table, &used, author, &[]).codes(), [NOT_GRANTED], "{author:?}");
    }
}

/// A given callable that is never called reads nothing, and neither does one that may read nothing.
#[test]
fn a_given_callable_that_reads_nothing_refuses_nothing() {
    let table = PolicyTable::v3().unwrap();
    let pure = exact(fn_ty(vec![], exact(Ty::Nat), bound(&[], &[])));
    let called = given(pure, call_value(var("f"), vec![]));
    for program in [given(reader(), nat(1)), given(reader(), row("positions")), called] {
        for author in TOOL_CLASSES {
            let run = admit_tool(&table, &program, author, &[]);
            assert!(run.is_admitted(), "{author:?}: {run:#?}");
        }
    }
}

/// The base tier is the whole list of what a solver's tool may read. It names no declassifier, which serves the built-in
/// tools alone (BND.54), and no outcome of a preview, so neither is granted without a preview either.
#[test]
fn never_a_declassified_read_or_an_outcome_for_a_solvers_tool() {
    let declassified = |id: &str| Expr::Declassified { id: id.into(), ty: Ty::Nat };
    let mut programs: Vec<_> = ["setup_search_named_target", "repair_pair", "admitted_class", "no_such_entry"]
        .map(|id| (id, command_tool(declassified(id))))
        .into();
    programs.push(("an outcome", given(exact(Ty::Receipt), read_receipt(var("f"), ReceiptField::N))));
    let mut inside = command_tool(call("run", vec![]));
    inside.modules[0].functions.push(helper("run", vec![], exact(Ty::Nat), declassified("repair_pair")));
    programs.push(("in a helper", inside));
    for table in [PolicyTable::v2().unwrap(), PolicyTable::v3().unwrap()] {
        for (what, program) in &programs {
            for author in TOOL_CLASSES {
                let run = admit_there(Some(Puzzle::Full), &table, program, author, &[]);
                assert_eq!(run.codes(), [NOT_GRANTED], "{what}, {author:?}: {run:#?}");
            }
        }
        // The number and the base of a receipt are no outcome (BND.42).
        for plain in [ReceiptField::Id, ReceiptField::Base] {
            let program = given(exact(Ty::Receipt), read_receipt(var("f"), plain));
            for author in TOOL_CLASSES {
                assert!(admit_there(Some(Puzzle::Full), &table, &program, author, &[]).is_admitted());
            }
        }
    }
}
