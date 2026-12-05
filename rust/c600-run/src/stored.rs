//! LG2.19's storage rule at a read (IR freeze, FREEZE-01; IR draft).
//!
//! A value the run does not compute itself, a workspace record or a host's stored value, is held with the qualified
//! type its writer declared. Run-time values carry no qualifier: a display-selected `Nat` is an ordinary integer. So
//! a reader checked apart from its writer, which may declare an exact type, would erase the qualifier if it took the
//! value as it is. [`read_keeps`] compares the stored declared type with the type the read declares before the value
//! reaches the program:
//!
//! - the base types must agree: equal up to the display qualifier, with a type variable of the read taking any type
//!   but a declared one, and the exact numbers widening (`Nat` to `Int`, `Budget`, `Rat`, `Q5`; `Int` to `Rat` and
//!   `Q5`; `Rat` to `Q5`). A stored approximation enters only an approximate slot of its precision, and an
//!   approximate comparison's result only an `ApproxBool` slot, display slots included, so no approximate value is
//!   held under an exact type. A stored type that holds a declared sum type never fits: the boundary sees neither the
//!   writer's nor the reader's declaration, and a reader checked apart could declare the same module and name
//!   differently (the checker refuses such writes and reads too). Otherwise the read stops with
//!   `LG2:type.mismatch`;
//! - every display qualifier the writer declared must stay in the reader's type (decoding retains the qualifier,
//!   LG2.19): a reader's display slot keeps all below it, an approximate type keeps itself, and a record or a
//!   collection keeps its parts' qualifiers field by field. A type variable is no display slot: the reader was
//!   admitted without the writer and took the value as exact, so the run cannot keep the qualifier for it and fails
//!   closed. Otherwise the read stops with `LG2:type.exactness_violation`.
//!
//! An exact stored value fits a display slot: exact-to-display embedding is allowed, its inverse is not.

use c600_ir::{QTy, Ty};

/// A read's declared type does not take the stored type (LG2.1).
pub const TYPE_MISMATCH: &str = "LG2:type.mismatch";
/// A read would erase a display qualifier its writer declared (LG2.19).
pub const EXACTNESS_VIOLATION: &str = "LG2:type.exactness_violation";

/// Whether a read declared as `slot` may take a value its writer stored as `stored`, or the code that stops it.
pub fn read_keeps(stored: &QTy, slot: &QTy) -> Result<(), &'static str> {
    if !fits(&slot.ty, &stored.ty) {
        return Err(TYPE_MISMATCH);
    }
    if !keeps(slot, stored) {
        return Err(EXACTNESS_VIOLATION);
    }
    Ok(())
}

/// Whether a type carries a display or approximate qualifier at any depth.
pub fn qualified(q: &QTy) -> bool {
    q.display
        || match &q.ty {
            Ty::Approx(_) | Ty::ApproxBool => true,
            Ty::Record(fields) => fields.iter().any(|(_, f)| qualified(f)),
            Ty::Fn(f) => f.control || qualified(&f.result) || f.params.iter().any(qualified),
            t => t.parts().into_iter().any(qualified),
        }
}

fn keeps(slot: &QTy, stored: &QTy) -> bool {
    if slot.display || !qualified(stored) {
        return true;
    }
    match (&slot.ty, &stored.ty) {
        // An approximate type carries its qualifier in itself.
        (Ty::Approx(_), Ty::Approx(_)) | (Ty::ApproxBool, Ty::ApproxBool) => true,
        // A display-qualified value is display as a whole; only a display slot keeps it.
        _ if stored.display => false,
        (Ty::Record(s), Ty::Record(t)) => s.len() == t.len() && s.iter().zip(t).all(|((_, a), (_, b))| keeps(a, b)),
        (s, t) if s.same_shape(t) => s.parts().into_iter().zip(t.parts()).all(|(a, b)| keeps(a, b)),
        _ => false,
    }
}

/// Whether a type is or holds a declared sum type at any depth.
fn holds_declared(ty: &Ty) -> bool {
    match ty {
        Ty::Named { .. } => true,
        Ty::Record(fields) => fields.iter().any(|(_, f)| holds_declared(&f.ty)),
        Ty::Fn(f) => f.params.iter().any(|p| holds_declared(&p.ty)) || holds_declared(&f.result.ty),
        t => t.parts().into_iter().any(|p| holds_declared(&p.ty)),
    }
}

fn fits(slot: &Ty, value: &Ty) -> bool {
    match (slot, value) {
        // A declared sum type is resolved by its module's declaration, which the boundary does not see: a reader
        // checked apart could declare the same module and name differently (FREEZE-01). It fails closed.
        (_, Ty::Named { .. }) | (Ty::Named { .. }, _) => false,
        (Ty::Var(_), value) => !holds_declared(value),
        // A stored approximation enters only an approximate slot of its precision: even a display slot of an exact
        // number would hold an approximate value under an exact type.
        (Ty::Approx(p), Ty::Approx(q)) => p == q,
        (_, Ty::Approx(_)) => false,
        (Ty::ApproxBool, Ty::ApproxBool) => true,
        (_, Ty::ApproxBool) => false,
        (Ty::Int | Ty::Budget, Ty::Nat) => true,
        (Ty::Rat, Ty::Nat | Ty::Int) | (Ty::Q5, Ty::Nat | Ty::Int | Ty::Rat) => true,
        (Ty::Record(a), Ty::Record(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|((na, qa), (nb, qb))| na == nb && fits(&qa.ty, &qb.ty))
        }
        (a, b) if a.same_shape(b) => a.parts().into_iter().zip(b.parts()).all(|(x, y)| fits(&x.ty, &y.ty)),
        (a, b) => bare(a) == bare(b),
    }
}

/// A type with every display qualifier removed, for a comparison of base types.
fn bare(ty: &Ty) -> Ty {
    let strip = |q: &QTy| QTy { ty: bare(&q.ty), display: false };
    match ty {
        Ty::Record(fields) => Ty::Record(fields.iter().map(|(n, f)| (n.clone(), strip(f))).collect()),
        Ty::Fn(f) => {
            let mut f = (**f).clone();
            f.result = strip(&f.result);
            for p in &mut f.params {
                *p = strip(p);
            }
            Ty::Fn(Box::new(f))
        }
        t if !t.parts().is_empty() => t.with_parts(t.parts().into_iter().map(strip).collect()),
        t => t.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exact(ty: Ty) -> QTy {
        QTy { ty, display: false }
    }

    fn display(ty: Ty) -> QTy {
        QTy { ty, display: true }
    }

    #[test]
    fn a_display_value_needs_a_display_slot() {
        assert_eq!(read_keeps(&display(Ty::Nat), &exact(Ty::Nat)), Err(EXACTNESS_VIOLATION));
        assert_eq!(read_keeps(&display(Ty::Nat), &exact(Ty::Var("T".into()))), Err(EXACTNESS_VIOLATION));
        assert_eq!(read_keeps(&display(Ty::Nat), &display(Ty::Nat)), Ok(()));
        assert_eq!(read_keeps(&display(Ty::Nat), &display(Ty::Var("T".into()))), Ok(()));
        // Exact-to-display embedding is allowed.
        assert_eq!(read_keeps(&exact(Ty::Nat), &display(Ty::Nat)), Ok(()));
        assert_eq!(read_keeps(&exact(Ty::Nat), &exact(Ty::Int)), Ok(()));
        // An approximate comparison's result is no exact boolean.
        assert_eq!(read_keeps(&exact(Ty::ApproxBool), &exact(Ty::Bool)), Err(TYPE_MISMATCH));
        assert_eq!(read_keeps(&exact(Ty::ApproxBool), &display(Ty::Bool)), Err(TYPE_MISMATCH));
        assert_eq!(read_keeps(&exact(Ty::ApproxBool), &exact(Ty::ApproxBool)), Ok(()));
    }

    #[test]
    fn a_qualifier_inside_a_record_or_list_is_kept_by_its_part() {
        let held = |q: QTy| exact(Ty::Record(vec![("a".into(), q)]));
        assert_eq!(read_keeps(&held(display(Ty::Nat)), &held(exact(Ty::Nat))), Err(EXACTNESS_VIOLATION));
        assert_eq!(read_keeps(&held(display(Ty::Nat)), &held(display(Ty::Nat))), Ok(()));
        assert_eq!(read_keeps(&held(exact(Ty::Approx(53))), &held(exact(Ty::Nat))), Err(TYPE_MISMATCH));
        assert_eq!(read_keeps(&held(exact(Ty::Approx(53))), &held(exact(Ty::Approx(53)))), Ok(()));
        let list = |q: QTy| exact(Ty::List(Box::new(q)));
        assert_eq!(read_keeps(&list(display(Ty::Nat)), &list(exact(Ty::Nat))), Err(EXACTNESS_VIOLATION));
        // A display record is display as a whole, whatever its fields declare.
        let whole = display(Ty::Record(vec![("a".into(), exact(Ty::Nat))]));
        assert_eq!(read_keeps(&whole, &held(exact(Ty::Nat))), Err(EXACTNESS_VIOLATION));
    }

    /// FREEZE-01, second round, item 3: a stored approximation is no exact number, even under a display slot.
    #[test]
    fn a_stored_approximation_enters_only_an_approximate_slot() {
        for slot in [exact(Ty::Nat), display(Ty::Nat), display(Ty::Rat), display(Ty::Q5)] {
            assert_eq!(read_keeps(&exact(Ty::Approx(53)), &slot), Err(TYPE_MISMATCH), "{slot:?}");
        }
        assert_eq!(read_keeps(&exact(Ty::Approx(53)), &display(Ty::Approx(53))), Ok(()));
        assert_eq!(read_keeps(&exact(Ty::Approx(53)), &exact(Ty::Approx(24))), Err(TYPE_MISMATCH));
        assert_eq!(read_keeps(&exact(Ty::Approx(53)), &display(Ty::Var("T".into()))), Ok(()));
    }

    /// FREEZE-01, second round, item 1: a declared sum type in the stored type never fits, at any depth.
    #[test]
    fn a_stored_declared_type_never_fits() {
        let named = || exact(Ty::Named { module: "m".into(), name: "T".into() });
        assert_eq!(read_keeps(&named(), &named()), Err(TYPE_MISMATCH));
        assert_eq!(read_keeps(&named(), &display(Ty::Var("T".into()))), Err(TYPE_MISMATCH));
        let held = exact(Ty::Record(vec![("a".into(), named())]));
        assert_eq!(read_keeps(&held, &held), Err(TYPE_MISMATCH));
        let list = exact(Ty::List(Box::new(named())));
        assert_eq!(read_keeps(&list, &exact(Ty::List(Box::new(exact(Ty::Var("T".into())))))), Err(TYPE_MISMATCH));
    }

    #[test]
    fn another_base_type_is_a_mismatch() {
        assert_eq!(read_keeps(&exact(Ty::Text), &exact(Ty::Nat)), Err(TYPE_MISMATCH));
        assert_eq!(read_keeps(&exact(Ty::Int), &exact(Ty::Nat)), Err(TYPE_MISMATCH));
        assert_eq!(read_keeps(&display(Ty::Text), &display(Ty::Nat)), Err(TYPE_MISMATCH));
    }
}
