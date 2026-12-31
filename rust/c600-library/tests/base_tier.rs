mod common;

use std::collections::BTreeSet;
use std::fs;

use c600_check::{
    admit_under, check, AuthorClass, Facts, Grant, PolicyTable, Row, Ruling, StateRead, TierItem, NOT_GRANTED,
};
use c600_library::*;

const BASE: [(&str, &str, &[&str]); 12] = [
    (MODULE, SOURCE, &EXPORTS),
    (COMPLETION_MODULE, COMPLETION_SOURCE, &COMPLETION_EXPORTS),
    (LINALG_MODULE, LINALG_SOURCE, &LINALG_EXPORTS),
    (RECIPES_MODULE, RECIPES_SOURCE, &RECIPES_EXPORTS),
    (PROTECTION_MODULE, PROTECTION_SOURCE, &PROTECTION_EXPORTS),
    (SETUPS_MODULE, SETUPS_SOURCE, &SETUPS_EXPORTS),
    (QUADRATIC_MODULE, QUADRATIC_SOURCE, &QUADRATIC_EXPORTS),
    (TREES_MODULE, TREES_SOURCE, &TREES_EXPORTS),
    (WORD_KEYS_MODULE, WORD_KEYS_SOURCE, &WORD_KEYS_EXPORTS),
    (MACROS_MODULE, MACROS_SOURCE, &MACROS_EXPORTS),
    (SEEDS_MODULE, SEEDS_SOURCE, &SEEDS_EXPORTS),
    (ORBITS_MODULE, ORBITS_SOURCE, &ORBITS_EXPORTS),
];

/// CT-BND-16 (part: policy table version 2's base tier, the solving profile's shipped list, admits no row marked research
/// tier candidate; not run: the host's shipped-manifest scan in a solving session, which waits for the host switch)
#[test]
fn ct_bnd_16_no_base_tier_entry_is_a_research_tier_candidate() {
    let table = PolicyTable::v3().unwrap();
    for row in research::research_tier_rows() {
        for function in row.functions {
            assert!(!table.admits_function(row.module, function), "{}.{function} is a research candidate", row.module);
        }
    }
    for tier in table.base_tier() {
        if let (Ruling::In, TierItem::Function { module, entry }) = (tier.ruling, &tier.item) {
            assert!(BASE.iter().any(|(base, _, _)| base == module), "{module}.{entry} is outside the base modules");
        }
    }
}

#[test]
fn b0_the_base_tier_lists_every_shipped_base_function_and_row() {
    let table = PolicyTable::v3().unwrap();
    let expected_functions: BTreeSet<_> =
        BASE.iter().flat_map(|&(module, _, exports)| exports.iter().map(move |&entry| (module, entry))).collect();
    assert_eq!(expected_functions.len(), 38);
    let mut functions = BTreeSet::new();
    let mut rows = BTreeSet::new();
    for tier in table.base_tier() {
        match &tier.item {
            TierItem::Function { module, entry } => {
                functions.insert((module.as_str(), entry.as_str()));
            }
            TierItem::Row(row) => {
                rows.insert(row.as_str());
            }
        }
    }
    assert_eq!(functions, expected_functions);
    assert_eq!(
        rows,
        BTreeSet::from([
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
            // The identity tower's rows (LP6 tower rows), one per name the checker matches (`KernelOp::row`).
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
            // Version 2: what a solver's own script may read of a jumbled solve, for observation and drawing.
            "heights",
            "height_counts",
            "nu",
            "rim_summary",
            "covers",
            "straddlers",
            "units",
        ])
    );
}

/// A source is `<file>#<name>`: no line number, so code that moves in its file changes no policy identity.
#[test]
fn b0_each_source_points_at_its_definition() {
    let table = PolicyTable::v3().unwrap();
    let root = common::repository();
    for tier in table.base_tier() {
        let source = &tier.source;
        let (path, name) = source.split_once('#').unwrap_or_else(|| panic!("{source}: no name of a definition"));
        let contents = fs::read_to_string(root.join(path)).unwrap_or_else(|error| panic!("{path}: {error}"));
        // The name that the entry itself has in that file, the block its definition stands in, and how the line starts.
        let (own, block, signature) = match &tier.item {
            TierItem::Function { module, entry } => {
                assert!(path.ends_with(".6cs"), "{source}");
                let of = format!("module {module} ");
                assert!(contents.lines().any(|line| line.starts_with(&of)), "{source}: not the file of `{module}`");
                (entry.clone(), None, format!("export fn {entry}("))
            }
            // An identity-tower row names its `KernelOp` variant, a `check:<goal>` row its `Goal` variant, in the IR
            // (LP6 tower rows); every other row its host function.
            TierItem::Row(row) if path == "rust/c600-ir/src/lib.rs" => {
                let (kind, name) = row.strip_prefix("check:").map_or(("KernelOp", row.as_str()), |goal| ("Goal", goal));
                let variant: String = name
                    .split('_')
                    .map(|part| {
                        let mut chars = part.chars();
                        chars.next().map(|c| c.to_ascii_uppercase().to_string() + chars.as_str()).unwrap_or_default()
                    })
                    .collect();
                let operand = matches!(name, "snapshot" | "project" | "compare");
                let signature = format!("    {variant}{}", if operand { "(" } else { "," });
                (format!("{kind}::{variant}"), Some(format!("pub enum {kind} {{")), signature)
            }
            // A row of the jumbled puzzle names the arm that answers it.
            TierItem::Row(row) if tier.classes.is_some() => {
                assert_eq!(path, "rust/c600-jumble-tool/src/rows.rs");
                (row.clone(), None, format!("            (\"{row}\", "))
            }
            TierItem::Row(row) => {
                assert_eq!(path, "rust/c600-tools/src/kernel_rows.rs");
                let function = row.replace('.', "_");
                let signature = format!("pub fn {function}<");
                (function, None, signature)
            }
        };
        assert_eq!(name, own, "{source} names another definition than its entry's");
        let defines = |line: &&str| line.starts_with(&signature);
        let found = match &block {
            Some(open) => {
                let inside = contents.lines().skip_while(|line| line != open).take_while(|line| *line != "}");
                inside.filter(defines).count()
            }
            None => contents.lines().filter(defines).count(),
        };
        assert_eq!(found, 1, "{source}: `{signature}` stands there {found} times, expected once");
    }
}

#[test]
fn b0_facts_agree_with_the_checker_inference() {
    let table = PolicyTable::v3().unwrap();
    let sources = BASE.map(|(_, source, _)| source);
    let program = lower_sources(&sources).unwrap();
    let report = check(&program).unwrap();
    assert!(report.is_admitted(), "{:#?}", report.diagnostics);

    let mut discrepancies = Vec::new();
    for tier in table.base_tier().iter().filter(|tier| tier.ruling == Ruling::In) {
        let TierItem::Function { module, entry } = &tier.item else { continue };
        let summary = report.summary(module, entry).unwrap_or_else(|| panic!("no summary for {module}.{entry}"));
        let mut dependent_rows = BTreeSet::new();
        for row in &summary.rows {
            if let Row::Read(query) = row {
                assert!(table.admits_row(query), "{module}.{entry} reads {query}, which is outside the base tier");
                if table.tier_row(query).unwrap().facts == Facts::StateDependent {
                    dependent_rows.insert(query.as_str());
                }
            }
        }
        if tier.facts == Facts::None && (!summary.state_reads.is_empty() || !summary.rows.is_empty()) {
            discrepancies.push(format!(
                "{module}.{entry} is ruled none but reads {:?} and uses {:?}",
                summary.state_reads, summary.rows
            ));
        }

        let outcome = summary.state_reads.contains(&StateRead::Outcome);
        // block_lock reads positions only for the fixed home slots. The library follow-up will separate that read.
        let block_lock = (module.as_str(), entry.as_str()) == (PROTECTION_MODULE, "block_lock")
            && !outcome
            && dependent_rows == BTreeSet::from(["positions"]);
        if !block_lock && (outcome || !dependent_rows.is_empty()) && tier.facts != Facts::StateDependent {
            discrepancies.push(format!(
                "{module}.{entry} is ruled {:?} but reads state-dependent rows {dependent_rows:?} (outcome: {outcome})",
                tier.facts
            ));
        }
    }
    assert!(discrepancies.is_empty(), "{}", discrepancies.join("\n"));
}

#[test]
fn b1_an_own_tool_over_the_library_is_admitted_for_in_entries_and_refused_for_out_entries() {
    let table = PolicyTable::v3().unwrap();
    let client = r#"edition "6cs-1";
module client requires [];
import words "WORDS_DIGEST";
import linalg "LINALG_DIGEST";

export fn run_power(w: Word, n: Int) -> Word effects [] {
    return words.power(w, n);
}

export fn run_solve(rows: List<List<Int>>, rhs: List<Int>) -> record { rank: Nat, solution: List<Nat>, solvable: Bool } effects [] {
    return linalg.solve_f2(rows, rhs);
}
"#.replace("WORDS_DIGEST", &source_sha256()).replace("LINALG_DIGEST", &linalg_sha256());
    let mut sources = BASE.map(|(_, source, _)| source).to_vec();
    sources.push(&client);
    let program = lower_sources(&sources).unwrap();
    let shipped = BASE.iter().map(|(module, _, _)| module.to_string()).collect();
    let admit = |entry| {
        admit_under(&table, &program, common::CLIENT, entry, AuthorClass::Own, &Grant::none(), &shipped).unwrap()
    };
    let power = admit("run_power");
    assert!(power.is_admitted(), "{power:#?}");
    let solve = admit("run_solve");
    assert_eq!(solve.codes(), [NOT_GRANTED], "{solve:#?}");
    assert!(solve.diagnostics[0].note.contains("linalg.solve_f2"), "{solve:#?}");
}
