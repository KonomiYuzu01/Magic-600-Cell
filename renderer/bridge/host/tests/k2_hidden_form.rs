//! Handwritten adapter for the first sitting's checker. Keep the original text and its views unchanged.
use std::{fs, path::Path};

const ADAPTER: &str = r#"
export command check(page: Nat) -> record { cases: Nat, covered: Bool, done: Bool, holds: Bool } effects [snapshot] {
    let offset = exact_mul(page, 8);
    let batch = rows(offset, 8);
    let n = length(batch);
    let tested = repeat(n, record { at = 0, good = true }, fn(s: record { at: Nat, good: Bool }) -> record { at: Nat, good: Bool } {
        let yes = exact_eq(index(batch, s.at).ok, "yes");
        return record { at = exact_add(s.at, 1), good = and(s.good, yes) };
    });
    return record { cases = n, covered = exact_less(0, exact_add(offset, n)), done = exact_less(n, 8), holds = tested.good };
}
"#;

#[test]
fn adapter_for_the_eight_cap_rows() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../packet/example/checker.6cs");
    // The packet is local to the assignment. Elsewhere exercise the same return type with one sample row.
    let mut source = if file.is_file() { fs::read_to_string(file).unwrap() } else {
        r#"edition "6cs-1"; module checker requires [];
fn rows(from: Nat, n: Nat) -> List<record { ok: Text }> effects [] {
    return list<record { ok: Text }>(record { ok = "yes" });
}"#.to_string()
    };
    source.push_str(ADAPTER);
    let program = c600_syntax::lower(&[c600_syntax::parse(source.as_bytes())]).expect("adapter syntax").program;
    let report = c600_check::check(&program).expect("adapter type check");
    assert!(report.is_admitted(), "{}", report.diagnostics.len());
}
