//! `resolve` on the jumbling puzzle's host (T3 drafts until the IR freeze, PHS.49): CT-LG2-16's language half run
//! end to end. Programs written in source run on `c600-run` against the jumbling rows' bridge ([`Rows`],
//! `rows/tower.rs`) at the solved base of `wj-I_a.json` under its pinned I_a menu, and each letter is compared with
//! `c600_jumble::rotation::resolve` called directly on the same binding (KN3.8). The kernel half's own tests are
//! `c600-jumble/tests/kn3.rs`; the checker's, the source's and the interpreter's halves are `c600-check`'s `tower.rs`,
//! `c600-syntax`'s `conformance_lg2.rs` and `c600-run`'s `rotation.rs`. Source and fixture evidence only.

mod common;

use std::sync::{Arc, OnceLock};

use c600_command::code;
use c600_ir::{KernelOp, QTy, RotationOp, Ty};
use c600_jumble::levels::{Base, Snapshot};
use c600_jumble::model::NP;
use c600_jumble::rotation::{self, Choice};
use c600_jumble::state::State;
use c600_jumble::twist::Menu;
use c600_jumble_tool::rows::Rows;
use c600_jumble_tool::word::Alphabet;
use c600_kernel::json::Value as Json;
use c600_kernel::request::{self as wire, Binding, MenuPin, Operation};
use c600_run::interp::{load, Host, Options, Request, Run};
use c600_run::menu::MenuAlphabet;
use c600_run::meter::{Amounts, Outcome};
use c600_run::rotation::{RotationRequest, MENU_BINDING_MISMATCH};
use c600_run::value::Value;
use c600_syntax::{lower, parse};

use common::{engine, Fixture};

const WIDE: Amounts = Amounts { steps: 1 << 40, kernel_cost: 1 << 40, memory: 1 << 40, output: 1 << 40 };

const MALFORMED: &str = "KN2:input.rotation_request_malformed";
const OFF_MENU: &str = "KN2:input.twist_off_menu";

/// The pinned I_a menu of `wj-I_a.json`.
fn i_a() -> Arc<Menu> {
    static I_A: OnceLock<Arc<Menu>> = OnceLock::new();
    I_A.get_or_init(|| Arc::new(Fixture::load("I_a").menu())).clone()
}

/// The I_a alphabet with its item matrices, as a run pins it.
fn alphabet() -> &'static MenuAlphabet {
    static PINNED: OnceLock<MenuAlphabet> = OnceLock::new();
    PINNED.get_or_init(|| {
        let alphabet = Alphabet::of(engine(), &i_a()).expect("an inverse-closed menu");
        alphabet.pinned().expect("I_a's alphabet pins with its item matrices")
    })
}

fn solved() -> &'static Snapshot {
    static SOLVED: OnceLock<Snapshot> = OnceLock::new();
    SOLVED.get_or_init(|| Snapshot::solved(engine(), Some(i_a())))
}

fn rows() -> Rows<'static> {
    Rows::on(engine(), Base::Snapshot(solved()))
}

/// The half-turn about (1, 0, 0), a member of I_a at cap 0 (index 11).
fn half_turn() -> String {
    String::from_utf8(wire::half_turn_request(["1:0", "0:0", "0:0"])).unwrap()
}

/// The quarter-turn C = (1, 0, 0), which is no member: a drag ties four items.
fn quarter() -> String {
    String::from_utf8(wire::cayley_request(["1:0", "0:0", "0:0"])).unwrap()
}

/// The line as a source string literal.
fn quoted(line: &str) -> String {
    format!("\"{}\"", line.replace('\n', "\\n"))
}

fn operation(op: RotationOp) -> Operation {
    match op {
        RotationOp::MenuDirect => Operation::MenuDirect,
        RotationOp::MenuDrag => Operation::MenuDrag,
    }
}

/// The kernel's own resolution of `line` at `cap` under the pinned I_a menu.
fn kernel(op: RotationOp, cap: u32, line: &str) -> rotation::Resolution {
    let menu = i_a();
    let pin = MenuPin { set: menu.identity.clone(), order: menu.order.clone() };
    let binding = Binding { request: line.as_bytes().to_vec(), cap, operation: operation(op), menu: Some(pin) };
    rotation::resolve(engine(), Some(&menu), &binding).expect("the kernel resolves it")
}

/// Runs `m.<entry>` of `declarations`, written in source, on `host` with `menu` pinned.
fn run(host: &mut dyn Host, declarations: &str, entry: &str, args: Vec<Value>, menu: Option<&MenuAlphabet>) -> Run {
    let source = format!("edition \"6cs-draft-1\";\nmodule m requires [];\n\n{declarations}");
    let file = parse(source.as_bytes());
    assert!(file.diagnostics.is_empty(), "{source}\n{:#?}", file.diagnostics);
    let lowered = lower(&[file]).unwrap_or_else(|e| panic!("{source}\n{e}"));
    let loaded = load(&lowered.program).unwrap_or_else(|r| panic!("{r:?}"));
    let options = Options { menu, ..Options::new(WIDE) };
    loaded.run("m", entry, args, host, &options).unwrap_or_else(|r| panic!("{r:?}"))
}

/// `export fn go() -> MenuWord`: `resolve` of a literal.
fn literal(op: RotationOp, cap: u32, line: &str) -> String {
    format!(
        "export fn go() -> MenuWord effects [snapshot] {{\n    return resolve(rotation<{}>({cap}, {}));\n}}\n",
        op.name(),
        quoted(line)
    )
}

const HOSTED: &str = "export fn go(r: RotationRequest) -> MenuWord effects [snapshot] {\n    return resolve(r);\n}\n";

fn letters(run: &Run) -> Vec<[u32; 2]> {
    assert_eq!(run.summary.outcome, Outcome::Completed, "{:?} {:?}", run.summary.code, run.summary.stop);
    match run.value.as_ref() {
        Some(Value::MenuWord(w)) => w.letters().to_vec(),
        other => panic!("not a menu word: {other:?}"),
    }
}

fn stopped(run: &Run, code: &str) {
    assert_eq!((run.summary.outcome, run.summary.code), (Outcome::Error, Some(code)), "{:?}", run.summary.stop);
}

fn index(resolution: &rotation::Resolution) -> u32 {
    match resolution.choice {
        Choice::MenuDirect { index } | Choice::MenuDrag { index, .. } => index as u32,
        Choice::Free { .. } => panic!("a menu choice"),
    }
}

/// CT-LG2-16 (source, whole: the union of the kernel half's parts, `c600-jumble`'s `tests/kn3.rs` and
/// `src/rotation.rs` and `c600-command`'s `twist_apply.rs` and `jumble_twist_menu.rs`, and the language half's parts,
/// `c600-check`'s and `c600-syntax`'s source and IR cases, `c600-run`'s `rotation.rs`, `c600-runtime`'s
/// `tower_wire.rs` and this file, runs the row: a program receives a rotation request only as an opaque exact host
/// value or writes an exact literal, no helper or generic cast converts approximate data into one, and a menu drag
/// resolves through KN3.8's kernel call. A journal entry of a program's resolution in the command layer is KN3.9's,
/// not this row's; the host keeps the record here): a request literal resolves through the jumbling host to the letter
/// the kernel chooses, and the host keeps the kernel's record. At cap 0 under I_a, the direct H(1, 0, 0) is item 11,
/// an M line names its item directly, and the quarter-turn's drag picks 15 of the complete tie list 15, 29, 40, 43,
/// the smallest index. The record replays to the chosen item's rotation without the chooser (KN3.9).
#[test]
fn ct_lg2_16_a_literal_resolves_to_the_kernels_letter() {
    let m_line = String::from_utf8(wire::menu_request(&i_a().identity, &i_a().order, 7)).unwrap();
    let cases = [
        (RotationOp::MenuDirect, half_turn(), 11, None),
        (RotationOp::MenuDirect, m_line, 7, None),
        (RotationOp::MenuDrag, quarter(), 15, Some(vec![15, 29, 40, 43])),
        (RotationOp::MenuDrag, half_turn(), 11, Some(vec![11])),
    ];
    for (op, line, want, ties) in cases {
        let expected = kernel(op, 0, &line);
        assert_eq!(index(&expected), want, "{op:?} {line:?}");
        if let (Choice::MenuDrag { ties: got, .. }, Some(ties)) = (&expected.choice, &ties) {
            assert_eq!(got, ties);
        }
        let mut host = rows();
        let ran = run(&mut host, &literal(op, 0, &line), "go", vec![], Some(alphabet()));
        assert_eq!(letters(&ran), [[0, want]], "{op:?} {line:?}");
        let [record] = host.resolutions() else { panic!("{:?}", host.resolutions()) };
        assert_eq!(record, &expected.to_json());
        let twist = rotation::replay(engine(), record).expect("the record replays");
        let items = i_a().for_cap(engine(), 0).unwrap();
        assert_eq!(twist.matrix, items[want as usize].matrix);
    }
    // The letter is the kernel's at another cap too.
    let expected = kernel(RotationOp::MenuDrag, 123, &quarter());
    let mut host = rows();
    let ran = run(&mut host, &literal(RotationOp::MenuDrag, 123, &quarter()), "go", vec![], Some(alphabet()));
    assert_eq!(letters(&ran), [[123, index(&expected)]]);
}

/// CT-LG2-16 (part: every refusal is the kernel's code, after the step, with nothing chosen and nothing recorded): a
/// malformed line, a cap outside the model, an M line that names another menu, and a direct request that is no member.
/// In free mode a literal stops before the step, and a host's request is refused by the kernel, which pins no menu.
#[test]
fn ct_lg2_16_refusals_are_the_kernels_codes_with_nothing_chosen() {
    let other = "0".repeat(64);
    let cases = [
        (RotationOp::MenuDirect, 0, "LX9B1|C|1.0|0:0|0:0\n".to_string(), MALFORMED),
        (RotationOp::MenuDrag, 600, quarter(), MALFORMED),
        (RotationOp::MenuDirect, 0, String::from_utf8(wire::menu_request(&other, &i_a().order, 7)).unwrap(), {
            MENU_BINDING_MISMATCH
        }),
        (RotationOp::MenuDirect, 0, String::from_utf8(wire::menu_request(&i_a().identity, &other, 7)).unwrap(), {
            MENU_BINDING_MISMATCH
        }),
        (RotationOp::MenuDrag, 0, String::from_utf8(wire::menu_request(&i_a().identity, &i_a().order, 7)).unwrap(), {
            MALFORMED
        }),
        (RotationOp::MenuDirect, 0, quarter(), OFF_MENU),
    ];
    for (op, cap, line, code) in cases {
        let mut host = rows();
        let ran = run(&mut host, &literal(op, cap, &line), "go", vec![], Some(alphabet()));
        stopped(&ran, code);
        assert!(ran.value.is_none() && host.resolutions().is_empty(), "{op:?} {line:?}");
    }

    // Free mode pins no menu: a literal stops before the host is asked, and a host's request is the kernel's refusal.
    let free = State::new(None);
    let mut host = Rows::at_state(engine(), &free);
    let ran = run(&mut host, &literal(RotationOp::MenuDirect, 0, &half_turn()), "go", vec![], None);
    stopped(&ran, MENU_BINDING_MISMATCH);
    let given = RotationRequest::new(RotationOp::MenuDirect, 0, &half_turn(), &i_a().identity, &i_a().order);
    let mut host = Rows::at_state(engine(), &free);
    let ran = run(&mut host, HOSTED, "go", vec![Value::RotationRequest(Arc::new(given))], None);
    stopped(&ran, MENU_BINDING_MISMATCH);
    assert!(host.resolutions().is_empty());
}

/// CT-LG2-16 (part: a request the host passes resolves under the state's pinned menu with the digests it names, and
/// one that names another menu set or order is refused by the kernel).
#[test]
fn ct_lg2_16_a_host_request_resolves_with_its_own_digests() {
    let menu = i_a();
    let given = |set: &str, order: &str| {
        vec![Value::RotationRequest(Arc::new(RotationRequest::new(RotationOp::MenuDrag, 0, &quarter(), set, order)))]
    };
    let mut host = rows();
    let ran = run(&mut host, HOSTED, "go", given(&menu.identity, &menu.order), Some(alphabet()));
    assert_eq!(letters(&ran), [[0, 15]]);
    assert_eq!(host.resolutions(), [kernel(RotationOp::MenuDrag, 0, &quarter()).to_json()]);
    let other = "0".repeat(64);
    for (set, order) in [(other.as_str(), menu.order.as_str()), (menu.identity.as_str(), other.as_str())] {
        let mut host = rows();
        let ran = run(&mut host, HOSTED, "go", given(set, order), Some(alphabet()));
        stopped(&ran, MENU_BINDING_MISMATCH);
        assert!(host.resolutions().is_empty());
    }
    // A literal binds the run's pinned alphabet, whose digests are the state's menu's.
    let identity = alphabet().identity();
    assert_eq!(
        (identity.menu_id.as_str(), identity.menu_order.as_str()),
        (menu.identity.as_str(), menu.order.as_str())
    );
}

/// CT-LG2-16 (part: the host prices `resolve` by its tariff, one pass for each item of the state's pinned menu, the
/// chooser's comparisons at the cap, and refuses another argument form at the tariff).
#[test]
fn ct_lg2_16_resolve_is_priced_by_the_menu() {
    let ty = QTy { ty: Ty::MenuWord, display: false };
    let request = [Value::RotationRequest(Arc::new(RotationRequest::new(
        RotationOp::MenuDirect,
        0,
        &half_turn(),
        &i_a().identity,
        &i_a().order,
    )))];
    let resolve = Request::Kernel { op: KernelOp::Resolve, args: &request, ty: &ty };
    let tariff = rows().tariff(&resolve).expect("granted");
    assert_eq!(tariff.kernel_cost, (NP * i_a().items.len()) as u128);
    let free = State::new(None);
    assert_eq!(Rows::at_state(engine(), &free).tariff(&resolve).unwrap().kernel_cost, NP as u128);
    let nat = [Value::int(3)];
    let wrong = Request::Kernel { op: KernelOp::Resolve, args: &nat, ty: &ty };
    assert_eq!(rows().tariff(&wrong).err(), Some(code::ARGUMENT_FORM));
    // The host's own record is the kernel's JSON.
    assert!(matches!(kernel(RotationOp::MenuDirect, 0, &half_turn()).to_json(), Json::Object(_)));
}
