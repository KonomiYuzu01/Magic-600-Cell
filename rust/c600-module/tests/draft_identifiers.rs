//! The syntax and IR freeze's rename (freeze packet section 1.4, FREEZE-18): a module lock that names the draft IR
//! `c600-ir-draft-1` with the draft contract `lp1-exec-draft-1` is refused with `LG5:input.module_contract_mismatch` when
//! its closure is verified, before anything is loaded or runs. The lock is not rewritten; the fixtures keep the draft
//! build's bytes (`tests/fixtures/draft-identifiers/`).

use c600_module::{code, verify, Files, Identity, Lock};

fn fixture(name: &str) -> Vec<u8> {
    let path = format!("{}/../../tests/fixtures/draft-identifiers/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&path).unwrap_or_else(|e| panic!("cannot read {path}: {e}"))
}

#[test]
fn a_draft_lock_is_refused_before_anything_runs() {
    let (manifest, lock) = (fixture("manifest.json"), fixture("lock.json"));
    let read = Lock::read(&lock).expect("the lock's form is read");
    let m = &read.modules[0];
    assert_eq!((m.ir_version.as_str(), m.exec_contract.as_str()), ("c600-ir-draft-1", "lp1-exec-draft-1"));
    assert_ne!((m.ir_version.as_str(), m.exec_contract.as_str()), (c600_ir::IR_VERSION, c600_ir::EXEC_CONTRACT));
    let files = Files::new().with("src/root.6cs", &fixture("source.6cs"));
    let refused = verify(&manifest, &lock, &files, &Identity::full()).expect_err("a draft lock verifies");
    assert_eq!(refused.code, code::CONTRACT_MISMATCH);
    assert!(refused.detail.contains("c600-ir-draft-1"), "the refusal names the lock's draft IR: {}", refused.detail);
}
