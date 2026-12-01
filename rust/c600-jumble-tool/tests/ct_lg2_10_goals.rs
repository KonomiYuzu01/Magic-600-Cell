//! CT-LG2-10's run-time fixture of equal labels with unequal poses on the jumbling puzzle's host (an LP2 draft until
//! the IR freeze, PHS.49): a program of hand-built IR runs on `c600-run` against the jumbling rows' bridge ([`Rows`])
//! over M8's `levels` module, at solved under the pinned I_a menu of `wj-I_a.json`. The host gives a raw pose table of
//! an S-gauge image of solved (KN1.7: each piece of an orbit whose sticker stabiliser S_A is more than the identity is
//! turned by an element of S_A), which keeps every label of solved and changes poses; the program imports it with an
//! open claim (KN2.14). Goals are checked at their own levels (LG2.10, LG2.11): the sticker test holds and the exact
//! pose does not, the labels compare equal with solved's and the poses do not. M8's engine fact beneath, an S-gauge
//! image with equal labels and other poses, runs in `c600-jumble/tests/levels.rs`
//! (`compare_answers_partially_off_the_lattice`); the goal chain and the checkpoints at solved, off the lattice and on
//! an imported table run in `tests/tower_rows.rs` (`ct_lg2_10_*`). Source and fixture evidence only.

mod common;

use std::sync::{Arc, OnceLock};

use c600_ir::build::{case, construct, exact, helper, kernel, let_, module, nat, pat, program, read_snapshot, var};
use c600_ir::{Expr, Goal, KernelOp, Level, Program, Puzzle, QTy, Ty};
use c600_jumble::levels::{self, Base, Gauge, GaugeClass, Snapshot};
use c600_jumble::model::NP;
use c600_jumble::state::{Pose, State};
use c600_jumble::twist::Menu;
use c600_jumble_tool::rows::Rows;
use c600_kernel::json::Value as Json;
use c600_run::interp::{load, Host, Options, Run};
use c600_run::meter::{Amounts, Outcome};
use c600_run::value::Value;

use common::{engine, Fixture};

const WIDE: Amounts = Amounts { steps: 1 << 40, kernel_cost: 1 << 40, memory: 1 << 40, output: 1 << 40 };
const J: Puzzle = Puzzle::Jumbling;

/// The pinned I_a menu of `wj-I_a.json`.
fn i_a() -> Arc<Menu> {
    static I_A: OnceLock<Arc<Menu>> = OnceLock::new();
    I_A.get_or_init(|| Arc::new(Fixture::load("I_a").menu())).clone()
}

fn solved() -> &'static Snapshot {
    static SOLVED: OnceLock<Snapshot> = OnceLock::new();
    SOLVED.get_or_init(|| Snapshot::solved(engine(), Some(i_a())))
}

/// An S-gauge (KN1.7), built as `c600-jumble/tests/levels.rs` builds its class gauge: each piece of an orbit whose
/// S_A is more than {id} is turned by the first element of S_A other than id, picked at the orbit's representative and
/// carried to the piece by its transport; σ is the identity.
fn s_gauge() -> Gauge {
    let ctx = engine();
    let (kp, regions) = (&ctx.kplus, &ctx.regions);
    let picks: Vec<Option<u16>> = regions
        .reps
        .iter()
        .map(|&rep| levels::sticker_stabiliser(ctx, rep as usize).expect("S_A").iter().copied().find(|&k| k != 0))
        .collect();
    let t = (0..NP)
        .map(|a| {
            let (orbit, tr) = regions.rep_of(a);
            picks[orbit].map_or(0, |k| kp.compose(tr, kp.compose(k, kp.inv[tr as usize])))
        })
        .collect();
    Gauge::new(ctx, (0..NP as u32).collect(), t).expect("a turn of each piece within its sticker stabiliser")
}

/// The raw pose table of `state` (KN2.14's record).
fn table_of(state: &State) -> Json {
    let poses: Vec<Pose> = state.pose_ids().iter().map(|&id| state.poses()[id as usize].clone()).collect();
    levels::record_of(&poses)
}

fn q(ty: Ty) -> QTy {
    exact(ty)
}

fn snapshot() -> Expr {
    kernel(KernelOp::Snapshot(J), vec![], q(Ty::State(J)))
}

fn compare(a: Expr, b: Expr, level: Level) -> Expr {
    kernel(KernelOp::Compare(level), vec![a, b], q(Ty::Partial(Box::new(q(Ty::Verdict(J, level, None))))))
}

fn reach(s: Expr) -> Expr {
    kernel(KernelOp::Reachability, vec![s], q(Ty::Reachability(J)))
}

fn import(t: Expr, claim: Expr) -> Expr {
    kernel(KernelOp::Import, vec![t, claim], q(Ty::State(J)))
}

fn table(name: &str) -> Expr {
    read_snapshot(name, q(Ty::PoseTable))
}

fn check(goal: Goal, args: Vec<Expr>) -> Expr {
    kernel(KernelOp::Check(goal), args, q(Ty::Verdict(J, goal.level(), Some(goal))))
}

/// The yes/no/unknown of a verdict as 1, 0 or 2.
fn decided(verdict: Expr) -> Expr {
    case(
        verdict,
        vec![(pat("yes", &["_"]), nat(1)), (pat("no", &["_"]), nat(0)), (pat("unknown", &["_"]), nat(2))],
        None,
    )
}

/// The decided verdict of a total comparison; a partial one would stop the run.
fn compared(a: Expr, b: Expr, level: Level) -> Expr {
    case(compare(a, b, level), vec![(pat("total", &["v"]), decided(var("v")))], None)
}

/// `then` with the host's table `image` imported as `i` under an open claim that restates the snapshot's evidence.
fn imported(then: Expr) -> Expr {
    let claim = construct(Ty::Reachability(J), "open", vec![var("e")]);
    case(reach(snapshot()), vec![(pat("witnessed", &["e"]), let_("i", import(table("image"), claim), then))], None)
}

fn prog(body: Expr) -> Program {
    program(vec![module("m", vec![helper("f", vec![], q(Ty::Nat), body).exported()])])
}

fn run_on(host: &mut dyn Host, body: Expr) -> Run {
    load(&prog(body)).expect("the program loads").run("m", "f", vec![], host, &Options::new(WIDE)).unwrap()
}

fn nat_of(run: &Run) -> u64 {
    assert_eq!(run.summary.outcome, Outcome::Completed, "{:?} {:?}", run.summary.code, run.summary.stop);
    match run.value.as_ref() {
        Some(Value::Int(n)) => u64::try_from(&**n).expect("a small natural"),
        other => panic!("{other:?}: {:?}", run.summary.code),
    }
}

/// CT-LG2-10 (part: equal labels with unequal poses at run time on the jumbling host). An S-gauge image of solved has
/// solved's labels and other poses; imported from the host's raw table with an open claim, it passes the sticker test
/// and fails the exact pose, and against solved it compares `yes` at the labels and `no` at the poses: equal labels
/// do not require equal poses.
#[test]
fn ct_lg2_10_equal_labels_do_not_require_equal_poses_at_run_time() {
    let ctx = engine();
    let gauge = s_gauge();
    assert_eq!(gauge.class(ctx).expect("no engine error"), GaugeClass::S);
    let image = levels::act(ctx, solved().state(), &gauge).expect("no engine error");
    let labels = |state: &State| levels::labels(ctx, state).expect("no engine error");
    assert_eq!(labels(&image), labels(solved().state()), "the image keeps solved's labels");
    assert_ne!(image.digest(ctx), solved().state().digest(ctx), "the image moves poses");

    let mut host = Rows::on(ctx, Base::Snapshot(solved())).with_pose_table("image", table_of(&image));
    for (what, body, want) in [
        ("the sticker test", imported(decided(check(Goal::StickerTest, vec![var("i")]))), 1),
        ("the exact pose", imported(decided(check(Goal::ExactPose, vec![var("i")]))), 0),
        ("the labels against solved", imported(compared(var("i"), snapshot(), Level::Labels)), 1),
        ("the poses against solved", imported(compared(var("i"), snapshot(), Level::Poses)), 0),
    ] {
        assert_eq!(nat_of(&run_on(&mut host, body)), want, "{what} of the imported S-gauge image");
    }
}
