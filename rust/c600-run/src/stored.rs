//! LG2.19's storage rule at a read (IR freeze, FREEZE-01; IR draft).
//!
//! A value the run does not compute itself, a workspace record or a host's stored value, is held with the qualified
//! type its writer declared. Run-time values carry no qualifier: a display-selected `Nat` is an ordinary integer. So
//! a reader checked apart from its writer, which may declare an exact type, would erase the qualifier if it took the
//! value as it is. [`read_keeps`] compares the stored declared type with the type the read declares before the value
//! reaches the program:
//!
//! - the base types must agree as the checker's `fits` takes them: equal up to the display qualifier, with a type
//!   variable of the read taking any type, the exact numbers widening (`Nat` to `Int`, `Budget`, `Rat`, `Q5`; `Int`
//!   to `Rat` and `Q5`; `Rat` to `Q5`), and an exact slot taking an approximate value only to be refused below.
//!   Otherwise the read stops with `LG2:type.mismatch`;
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

fn is_exact_number(ty: &Ty) -> bool {
    matches!(ty, Ty::Nat | Ty::Int | Ty::Budget | Ty::Rat | Ty::Q5)
}

fn fits(slot: &Ty, value: &Ty) -> bool {
    match (slot, value) {
        (Ty::Var(_), _) => true,
        (Ty::Approx(p), Ty::Approx(q)) => p == q,
        (slot, Ty::Approx(_)) if is_exact_number(slot) => true,
        (Ty::Bool, Ty::ApproxBool) => true,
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
        assert_eq!(read_keeps(&exact(Ty::ApproxBool), &exact(Ty::Bool)), Err(EXACTNESS_VIOLATION));
        assert_eq!(read_keeps(&exact(Ty::ApproxBool), &exact(Ty::ApproxBool)), Ok(()));
    }

    #[test]
    fn a_qualifier_inside_a_record_or_list_is_kept_by_its_part() {
        let held = |q: QTy| exact(Ty::Record(vec![("a".into(), q)]));
        assert_eq!(read_keeps(&held(display(Ty::Nat)), &held(exact(Ty::Nat))), Err(EXACTNESS_VIOLATION));
        assert_eq!(read_keeps(&held(display(Ty::Nat)), &held(display(Ty::Nat))), Ok(()));
        assert_eq!(read_keeps(&held(exact(Ty::Approx(53))), &held(exact(Ty::Nat))), Err(EXACTNESS_VIOLATION));
        assert_eq!(read_keeps(&held(exact(Ty::Approx(53))), &held(exact(Ty::Approx(53)))), Ok(()));
        let list = |q: QTy| exact(Ty::List(Box::new(q)));
        assert_eq!(read_keeps(&list(display(Ty::Nat)), &list(exact(Ty::Nat))), Err(EXACTNESS_VIOLATION));
        // A display record is display as a whole, whatever its fields declare.
        let whole = display(Ty::Record(vec![("a".into(), exact(Ty::Nat))]));
        assert_eq!(read_keeps(&whole, &held(exact(Ty::Nat))), Err(EXACTNESS_VIOLATION));
    }

    #[test]
    fn another_base_type_is_a_mismatch() {
        assert_eq!(read_keeps(&exact(Ty::Text), &exact(Ty::Nat)), Err(TYPE_MISMATCH));
        assert_eq!(read_keeps(&exact(Ty::Int), &exact(Ty::Nat)), Err(TYPE_MISMATCH));
        assert_eq!(read_keeps(&display(Ty::Text), &display(Ty::Nat)), Err(TYPE_MISMATCH));
    }
}
