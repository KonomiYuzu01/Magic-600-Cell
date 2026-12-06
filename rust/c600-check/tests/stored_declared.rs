//! FREEZE-01, second round (IR draft): a workspace field or a snapshot read may not hold a declared sum type. The
//! writer and a reader checked apart may both name their module `m` and declare `T` differently, `a(Display<Nat>)`
//! for the writer and `a(Nat)` or `a(Text)` for the reader, and the run's boundary sees neither declaration, so each
//! program is refused alone with `LG2:type.mismatch`. The run-time half is `c600-run/tests/stored_reads.rs`.

mod support;

use c600_check::TYPE_MISMATCH;
use c600_ir::build::*;
use c600_ir::{Expr, Function, Program, QTy, Ty, TypeDecl};
use support::{codes, report};

/// Module `m` declaring `type T { a(payload) }` with the given functions.
fn m(payload: QTy, functions: Vec<Function>) -> Program {
    let decl: TypeDecl = sum_type("T", vec![("a", vec![payload])]);
    program(vec![module("m", functions).with_types(vec![decl])])
}

fn t() -> Ty {
    named("m", "T")
}

/// The writer: `a(display_if(...))` stored as `T`.
fn writer(field: QTy) -> Program {
    let shown = display_if(approx_less(to_approx(nat(1)), to_approx(nat(2))), nat(1), nat(2));
    let save = command("save", vec![], exact(Ty::Unit), write_workspace("r", field, construct(t(), "a", vec![shown])));
    m(display(Ty::Nat), vec![save])
}

/// A reader declaring `T` with `payload`, matching its constructor to an exact result.
fn reader(payload: QTy, ty: QTy, result: Ty, body: impl Fn(Expr) -> Expr) -> Program {
    let peek = helper("peek", vec![], exact(result), body(read_snapshot("r", ty)));
    m(payload, vec![peek])
}

#[test]
fn freeze_01_a_workspace_field_cannot_hold_a_declared_type() {
    assert!(codes(&writer(exact(t()))).contains(&TYPE_MISMATCH));
    // Also inside a record or a list.
    let held = exact(Ty::Record(vec![("x".into(), exact(t()))]));
    let shown = display_if(approx_less(to_approx(nat(1)), to_approx(nat(2))), nat(1), nat(2));
    let value = record(vec![("x", construct(t(), "a", vec![shown]))]);
    let save = command("save", vec![], exact(Ty::Unit), write_workspace("r", held, value));
    assert!(codes(&m(display(Ty::Nat), vec![save])).contains(&TYPE_MISMATCH));
    let field = exact(Ty::List(Box::new(exact(t()))));
    let save = command("save", vec![], exact(Ty::Unit), write_workspace("r", field, list(exact(t()), vec![])));
    assert!(codes(&m(exact(Ty::Nat), vec![save])).contains(&TYPE_MISMATCH));
}

#[test]
fn freeze_01_a_snapshot_read_cannot_hold_a_declared_type() {
    // The display variant: the reader's `a(Nat)` would take the payload as exact.
    let exact_payload =
        reader(exact(Ty::Nat), exact(t()), Ty::Nat, |r| case(r, vec![(pat("a", &["n"]), var("n"))], None));
    let r = report(&exact_payload);
    assert!(!r.is_admitted());
    assert!(r.codes().contains(&TYPE_MISMATCH), "{:#?}", r.diagnostics);
    // The base-type variant: the reader's `a(Text)`.
    let text_payload =
        reader(exact(Ty::Text), exact(t()), Ty::Text, |r| case(r, vec![(pat("a", &["s"]), var("s"))], None));
    assert!(codes(&text_payload).contains(&TYPE_MISMATCH));
    // At any depth of the read's type.
    let held = exact(Ty::Record(vec![("x".into(), exact(t()))]));
    assert!(codes(&reader(exact(Ty::Nat), held, Ty::Unit, |r| let_("v", r, unit()))).contains(&TYPE_MISMATCH));
}

/// A program without a declared type in its storage stays admitted.
#[test]
fn freeze_01_storage_without_a_declared_type_is_admitted() {
    let save = command("save", vec![], exact(Ty::Unit), write_workspace("r", exact(Ty::Nat), nat(1)));
    let peek = helper("peek", vec![], exact(Ty::Nat), read_snapshot("r", exact(Ty::Nat)));
    assert!(report(&m(exact(Ty::Nat), vec![save, peek])).is_admitted());
}
