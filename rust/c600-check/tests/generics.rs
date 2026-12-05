//! Generic higher-order calls bind every type variable consistently (critical-path read G-1 of the IR line; LG2.1,
//! LG2.19, LG3.2). A type variable that a callable's parameter names takes what the call binds it to elsewhere, also
//! through a callable passed to a callable, and a returned callable's signature takes the call's bindings, so no
//! generic route hands a value of one type to a parameter of another: an approximate number never becomes `Holds`, a
//! Full state never becomes a jumbling state, a partial value never becomes its payload.

mod support;

use c600_check::{EXACTNESS_VIOLATION, LEVEL_MISMATCH, TYPE_MISMATCH};
use c600_ir::build::*;
use c600_ir::{Expr, Function, Goal, Program, Puzzle, Ty};
use support::{codes, report, tool};

fn t() -> Ty {
    Ty::Var("T".into())
}

fn holds() -> Ty {
    Ty::Holds(Puzzle::Jumbling, Goal::ExactPose)
}

/// `fn(param) -> result`, pure.
fn fn1(param: Ty, result: Ty) -> Ty {
    fn_ty(vec![exact(param)], exact(result), bound(&[], &[]))
}

/// `name(v: ty) -> ty`, returning its argument.
fn id(name: &str, ty: Ty) -> Function {
    helper(name, vec![param("v", exact(ty.clone()))], exact(ty), var("v"))
}

/// `app<T>(k: fn(T) -> result, x: T) -> result { return k(x); }`.
fn app(result: Ty) -> Function {
    helper(
        "app",
        vec![param("k", exact(fn1(t(), result.clone()))), param("x", exact(t()))],
        exact(result),
        call_value(var("k"), vec![var("x")]),
    )
}

/// `go(params) -> result { return body; }`.
fn go(params: Vec<(&str, Ty)>, result: Ty, body: Expr) -> Function {
    helper("go", params.into_iter().map(|(n, ty)| param(n, exact(ty))).collect(), exact(result), body).exported()
}

fn refused(p: &Program) -> Vec<&'static str> {
    let codes = codes(p);
    assert!(!codes.is_empty(), "a laundering call checks");
    codes
}

/// Read G-1: an argument's type reaches a callable's parameter through a type variable only if the parameter takes
/// it. `app(id_h, 1.0)` would hand an approximate number to a parameter typed `Holds`; `app(id_jumbling, s)` a Full
/// state to a jumbling one; `app(id_nat, p)` a partial value to its payload's type; and `app(id_nat, 1.0)` an
/// approximate number to an exact `Nat` without the qualifier check a direct argument meets.
#[test]
fn a_callable_parameter_takes_only_what_the_variable_is_bound_to() {
    let approx = || to_approx(nat(1));
    let p =
        tool(vec![app(holds()), id("id_h", holds()), go(vec![], holds(), call("app", vec![fn_ref("id_h"), approx()]))]);
    assert_eq!(refused(&p), [TYPE_MISMATCH]);

    let (full, jumbling) = (Ty::State(Puzzle::Full), Ty::State(Puzzle::Jumbling));
    let body = call("app", vec![fn_ref("id_j"), var("s")]);
    let p = tool(vec![app(jumbling.clone()), id("id_j", jumbling.clone()), go(vec![("s", full)], jumbling, body)]);
    refused(&p);

    let partial = Ty::Partial(Box::new(exact(Ty::Nat)));
    let body = call("app", vec![fn_ref("id_nat"), var("p")]);
    let p = tool(vec![app(Ty::Nat), id("id_nat", Ty::Nat), go(vec![("p", partial)], Ty::Nat, body)]);
    assert_eq!(refused(&p), [LEVEL_MISMATCH], "a partial value is never its payload (LG2.3)");

    let p = tool(vec![
        app(Ty::Nat),
        id("id_nat", Ty::Nat),
        go(vec![], Ty::Nat, call("app", vec![fn_ref("id_nat"), approx()])),
    ]);
    assert_eq!(refused(&p), [TYPE_MISMATCH]);
}

/// Read G-1: a callable passed to a callable flips the variable's position twice. `launder(feed, count)` would let
/// `feed` call `count`, whose parameter is `Nat`, with a `Holds`.
#[test]
fn a_callable_of_a_callable_binds_the_variable_positively() {
    let launder = helper(
        "launder",
        vec![param("k", exact(fn1(fn1(t(), Ty::Nat), Ty::Nat))), param("j", exact(fn1(t(), Ty::Nat)))],
        exact(Ty::Nat),
        call_value(var("k"), vec![var("j")]),
    );
    let feed = |name: &str, ty: Ty| helper(name, vec![param("g", exact(fn1(ty, Ty::Nat)))], exact(Ty::Nat), nat(0));
    let body = call("launder", vec![fn_ref("feed_h"), fn_ref("id_nat")]);
    let p = tool(vec![launder.clone(), feed("feed_h", holds()), id("id_nat", Ty::Nat), go(vec![], Ty::Nat, body)]);
    assert_eq!(refused(&p), [TYPE_MISMATCH]);

    let body = call("launder", vec![fn_ref("feed_nat"), fn_ref("id_nat")]);
    let p = tool(vec![launder, feed("feed_nat", Ty::Nat), id("id_nat", Ty::Nat), go(vec![], Ty::Nat, body)]);
    assert!(report(&p).is_admitted(), "{:#?}", report(&p).diagnostics);
}

/// Read G-1: a returned callable's parameters take the call's bindings. `stash(1.0)` returns a callable whose
/// parameter is `fn(Approx) -> Holds`, so `stash(1.0)(id_h)` is refused where it once checked with `fn(T) -> Holds`.
#[test]
fn a_returned_callable_takes_the_calls_bindings() {
    let stash = |result: Ty| {
        let k = fn1(t(), result.clone());
        let body =
            closure(vec![param("k", exact(k.clone()))], exact(result.clone()), call_value(var("k"), vec![var("x")]));
        helper("stash", vec![param("x", exact(t()))], exact(fn1(k, result)), body)
    };
    let body = call_value(call("stash", vec![to_approx(nat(1))]), vec![fn_ref("id_h")]);
    let p = tool(vec![stash(holds()), id("id_h", holds()), go(vec![], holds(), body)]);
    assert_eq!(refused(&p), [EXACTNESS_VIOLATION, TYPE_MISMATCH]);

    let body = call_value(call("stash", vec![nat(1)]), vec![fn_ref("id_nat")]);
    let p = tool(vec![stash(Ty::Nat), id("id_nat", Ty::Nat), go(vec![], Ty::Nat, body)]);
    assert!(report(&p).is_admitted(), "{:#?}", report(&p).diagnostics);
}

/// Read G-1: consistent generic higher-order calls still check, including a callable that takes a wider type than
/// the variable carries (`Int` for a `Nat`).
#[test]
fn consistent_generic_calls_still_check() {
    let p = tool(vec![
        app(Ty::Nat),
        id("id_nat", Ty::Nat),
        go(vec![], Ty::Nat, call("app", vec![fn_ref("id_nat"), nat(3)])),
    ]);
    assert!(report(&p).is_admitted(), "{:#?}", report(&p).diagnostics);
    let p = tool(vec![
        app(Ty::Int),
        id("id_int", Ty::Int),
        go(vec![], Ty::Int, call("app", vec![fn_ref("id_int"), nat(3)])),
    ]);
    assert!(report(&p).is_admitted(), "{:#?}", report(&p).diagnostics);
}

/// Read of the IR line (shard 1): a generic body knows nothing of its `T`, so a slot of `T` takes only a `T`. Without
/// this, `launder<T>(x: T) -> T { return 1; }` hands a caller who binds `T` to `Holds` a number typed `Holds`; a body
/// calls its `fn(T)` parameter with a number; and a body returns `id_nat` as a `fn(T) -> Nat`, which then takes any
/// `T`.
#[test]
fn a_generic_body_never_supplies_a_concrete_value_as_its_type_variable() {
    let launder = helper("launder", vec![param("x", exact(t()))], exact(t()), nat(1)).exported();
    assert_eq!(refused(&tool(vec![launder])), [TYPE_MISMATCH]);

    let feed = helper(
        "feed",
        vec![param("k", exact(fn1(t(), Ty::Nat))), param("x", exact(t()))],
        exact(Ty::Nat),
        call_value(var("k"), vec![nat(1)]),
    )
    .exported();
    assert_eq!(refused(&tool(vec![feed])), [TYPE_MISMATCH]);

    let pick = helper("pick", vec![param("x", exact(t()))], exact(fn1(t(), Ty::Nat)), fn_ref("id_nat")).exported();
    assert_eq!(refused(&tool(vec![pick, id("id_nat", Ty::Nat)])), [TYPE_MISMATCH]);

    // A generic body that calls a generic helper, with variables of the same name, still checks.
    let twice = helper(
        "twice",
        vec![param("k", exact(fn1(t(), t()))), param("x", exact(t()))],
        exact(t()),
        call("app", vec![var("k"), call_value(var("k"), vec![var("x")])]),
    );
    let app_t = helper(
        "app",
        vec![param("k", exact(fn1(t(), t()))), param("x", exact(t()))],
        exact(t()),
        call_value(var("k"), vec![var("x")]),
    );
    let body = call("twice", vec![fn_ref("id_nat"), nat(3)]);
    let p = tool(vec![twice, app_t, id("id_nat", Ty::Nat), go(vec![], Ty::Nat, body)]);
    assert!(report(&p).is_admitted(), "{:#?}", report(&p).diagnostics);
}

/// Read of d1ce60b7, finding 1: a body's own type variable is one fixed type, so a value of it binds a callee's
/// variable like any other type. `cast<U>(a: U) -> Nat { return app(id_nat, a); }` would hand a `U`, which a caller
/// may bind to `Holds`, to `id_nat`, which takes only a `Nat`; also when the caller's variable is named `T` as well,
/// and when the `U` sits in a list. `back<U>(f: fn(U) -> Nat) -> Nat { return app(f, 3); }` would hand a number to
/// `f`, which takes only a `U`.
#[test]
fn a_bodys_own_type_variable_binds_a_callees_variable() {
    let cast = |v: Ty| {
        helper("cast", vec![param("a", exact(v))], exact(Ty::Nat), call("app", vec![fn_ref("id_nat"), var("a")]))
            .exported()
    };
    for v in [Ty::Var("U".into()), t()] {
        let p = tool(vec![app(Ty::Nat), id("id_nat", Ty::Nat), cast(v)]);
        assert_eq!(refused(&p), [TYPE_MISMATCH]);
    }

    let list = |ty: Ty| Ty::List(Box::new(exact(ty)));
    let app_list = helper(
        "app",
        vec![param("k", exact(fn1(list(t()), Ty::Nat))), param("x", exact(list(t())))],
        exact(Ty::Nat),
        call_value(var("k"), vec![var("x")]),
    );
    let count = helper("count", vec![param("v", exact(list(Ty::Nat)))], exact(Ty::Nat), nat(0));
    let body = call("app", vec![fn_ref("count"), var("a")]);
    let cast = helper("cast", vec![param("a", exact(list(Ty::Var("U".into()))))], exact(Ty::Nat), body).exported();
    assert_eq!(refused(&tool(vec![app_list, count, cast])), [TYPE_MISMATCH]);

    let u = || Ty::Var("U".into());
    let body = call("app", vec![var("f"), nat(3)]);
    let back = helper("back", vec![param("f", exact(fn1(u(), Ty::Nat)))], exact(Ty::Nat), body).exported();
    assert_eq!(refused(&tool(vec![app(Ty::Nat), back])), [TYPE_MISMATCH]);
}

/// Read of d1ce60b7, finding 1: a body that passes its own variable's values and callables consistently still checks,
/// also through a list.
#[test]
fn a_bodys_own_type_variable_still_checks_where_consistent() {
    let u = || Ty::Var("U".into());
    let body = call("app", vec![var("f"), var("a")]);
    let pass = helper("pass", vec![param("f", exact(fn1(u(), Ty::Nat))), param("a", exact(u()))], exact(Ty::Nat), body)
        .exported();
    let p = tool(vec![app(Ty::Nat), pass]);
    assert!(report(&p).is_admitted(), "{:#?}", report(&p).diagnostics);
}
