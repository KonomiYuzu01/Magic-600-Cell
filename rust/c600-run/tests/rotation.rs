//! Rotation requests at run time (T3 drafts until the IR freeze, PHS.49): CT-LG2-16's language half. A request
//! literal binds the run's pinned menu when it is read, a run that pins none stops before the step, a host's request
//! keeps the digests it names, and `resolve` is a kernel row of its own kind, priced by the host's tariff, whose answer
//! is one letter of the pinned alphabet that a program can only propose. The checker's half is `c600-check`'s
//! `tower.rs`, the source half `c600-syntax`'s `conformance_lg2.rs`, and the kernel's resolution under the jumbling
//! host `c600-jumble-tool`'s `rotation_rows.rs`. A fake host here; synthetic menu identities only.

mod conformance;

use std::sync::Arc;

use c600_check::{admit, check, separation, Grant, Policy, Profile as CheckProfile};
use c600_ir::{KernelOp, RotationOp, Ty};
use c600_run::boundary::{Boundary, Capture, Context, Shown, Store};
use c600_run::encode::encode;
use c600_run::interp::{Host, Options, Request, RowTariff, Run, Sink};
use c600_run::menu::{MenuAlphabet, MenuIdentity};
use c600_run::meter::code::NOT_GRANTED;
use c600_run::meter::Outcome;
use c600_run::provenance::{self, Author, Json, Profile};
use c600_run::rotation::{FailedFact, RotationRequest, MENU_BINDING_MISMATCH};
use c600_run::value::Value;
use conformance::*;

/// The request line as the run holds it: the half-turn about (1, 0, 0) in A1's frame.
const LINE: &str = "LX9B1|H|1:0|0:0|0:0\n";

/// The kernel's code for a malformed request line (KN3.7), which the host's refusal passes through.
const MALFORMED: &str = "KN2:input.rotation_request_malformed";

fn identity(menu_id: &str) -> MenuIdentity {
    MenuIdentity {
        puzzle: "600-cell-jumbled".into(),
        model_id: "model-1".into(),
        menu_id: menu_id.into(),
        menu_order: "order-1".into(),
        contract_rev: "rev-1".into(),
    }
}

/// Four caps and a menu of three items.
fn alphabet() -> MenuAlphabet {
    MenuAlphabet::new(identity("menu-a"), 4, vec![0, 2, 1]).expect("an alphabet")
}

fn pinned(a: &MenuAlphabet) -> Options<'_> {
    Options { menu: Some(a), ..Options::new(WIDE) }
}

/// A jumbling host that grants `resolve` alone among the kernel rows. It answers each with the letter it holds, in
/// its own alphabet, or with the kernel's refusal it holds, and records every request.
struct Resolver {
    alphabet: Arc<MenuIdentity>,
    letter: [u32; 2],
    grants: bool,
    refuse: Option<&'static str>,
    asked: Vec<(KernelOp, Vec<Value>, Ty)>,
    previews: Vec<Vec<[u32; 2]>>,
}

impl Resolver {
    fn new(letter: [u32; 2]) -> Resolver {
        let alphabet = Arc::new(identity("menu-a"));
        Resolver { alphabet, letter, grants: true, refuse: None, asked: vec![], previews: vec![] }
    }

    /// The one request the run asked to resolve.
    fn request(&self) -> &RotationRequest {
        let [(KernelOp::Resolve, args, _)] = &self.asked[..] else { panic!("{:?}", self.asked) };
        let [Value::RotationRequest(r)] = &args[..] else { panic!("{args:?}") };
        r
    }
}

impl Host for Resolver {
    fn tariff(&mut self, request: &Request) -> Result<RowTariff, &'static str> {
        match *request {
            Request::Kernel { op: KernelOp::Resolve, .. } if self.grants => {
                Ok(RowTariff { kernel_cost: 11, result_bound: 1 << 12 })
            }
            Request::ProposeMenu { .. } => Ok(RowTariff { kernel_cost: 1, result_bound: 1 << 12 }),
            _ => Err(NOT_GRANTED),
        }
    }

    fn perform(&mut self, request: &Request) -> Result<Value, &'static str> {
        match *request {
            Request::Kernel { op, args, ty } => {
                self.asked.push((op, args.to_vec(), ty.ty.clone()));
                match self.refuse {
                    Some(code) => Err(code),
                    None => Ok(Value::menu_word(&self.alphabet, &[self.letter]).expect("a letter")),
                }
            }
            Request::ProposeMenu { letters, .. } => {
                self.previews.push(letters.to_vec());
                Ok(Value::receipt(vec![("base", Value::text("rev-7")), ("id", Value::text("preview-1"))]))
            }
            _ => Err(NOT_GRANTED),
        }
    }

    fn sink(&mut self, _: &Sink, _: &Value, _: &[u8], _: Option<&c600_run::step::Operation>) -> Result<(), &'static str> {
        Err(NOT_GRANTED)
    }
}

fn completed(run: &Run) {
    assert_eq!((run.summary.outcome, run.summary.code), (Outcome::Completed, None), "{:?}", run.summary.stop);
}

fn stopped(run: &Run, code: &str) {
    assert_eq!((run.summary.outcome, run.summary.code), (Outcome::Error, Some(code)), "{:?}", run.summary.stop);
}

fn letters(v: &Value) -> Vec<[u32; 2]> {
    match v {
        Value::MenuWord(w) => w.letters().to_vec(),
        other => panic!("not a menu word: {other:?}"),
    }
}

fn canonical(v: &Value) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    encode(v, &mut out).ok().map(|()| out)
}

/// `m.<entry>` run directly against `host`.
fn run(source: &str, entry: &str, args: Vec<Value>, host: &mut dyn Host, options: &Options) -> Run {
    let (_, loaded) = build(&[source]);
    loaded.run("m", entry, args, host, options).unwrap_or_else(|r| panic!("{r:?}"))
}

/// `m.<entry>` run through the boundary as a built-in tool in `profile`, with a context that says the run read no
/// state, so that the block after the run shows what the boundary counted. It gives the run, what the shell shows,
/// the captures and the block's `depends`.
fn through(
    source: &str,
    entry: &str,
    profile: Profile,
    args: Vec<Value>,
    host: &mut dyn Host,
    options: &Options,
) -> (Run, Vec<Shown>, Vec<Capture>, Option<Json>) {
    let (_, loaded) = build(&[source]);
    let context = Context {
        run: "run".into(),
        base: "rev-7".into(),
        producer: producer(source, entry, Author::BuiltIn, profile),
        reads_state: false,
        inputs: vec![manual()],
        pins: pins(),
    };
    let mut store = Store::default();
    let mut boundary = Boundary::new(host, &mut store, context);
    let ran = loaded.run("m", entry, args, &mut boundary, options).unwrap_or_else(|r| panic!("{r:?}"));
    let depends = provenance::parse(&boundary.block()).and_then(|b| b.get("depends").cloned());
    (ran, boundary.shell, boundary.captures, depends)
}

const LITERAL: &str = "export fn go() -> MenuWord effects [snapshot] {\n    \
    return resolve(rotation<menu_drag>(3, \"LX9B1|H|1:0|0:0|0:0\\n\"));\n}\n";

const HOSTED: &str = "export fn go(r: RotationRequest) -> MenuWord effects [snapshot] {\n    \
    return resolve(r);\n}\n";

const BARE: &str = "export fn bare() -> RotationRequest effects [] {\n    \
    return rotation<menu_direct>(0, \"LX9B1|H|1:0|0:0|0:0\\n\");\n}\n";

const PROPOSED: &str = "export fn go(r: RotationRequest) -> Text effects [snapshot, preview] {\n    \
    return receipt_id(propose(resolve(r), target(\"t\")));\n}\n";

/// CT-LG2-16 (part: the run-time half of a request literal and `resolve`; not run: the kernel's resolution, which is
/// `c600-jumble-tool`'s `rotation_rows.rs`): a literal binds the run's pinned menu's set and order digests when it is
/// read (KN3.8), and the host is asked once, with `resolve`'s own request kind and the line as written. The row
/// declared `_` in source takes the type `resolve` returns, a menu word, and the answer is checked as one: a letter of
/// another alphabet stops the run.
#[test]
fn ct_lg2_16_a_literal_binds_the_pinned_menu_and_resolves_through_the_host() {
    let a = alphabet();
    let mut host = Resolver::new([3, 1]);
    let ran = run(&m(LITERAL), "go", vec![], &mut host, &pinned(&a));
    completed(&ran);
    assert_eq!(letters(ran.value.as_ref().expect("the letter")), [[3, 1]]);
    assert_eq!(host.asked[0].2, Ty::MenuWord);
    let r = host.request();
    assert_eq!(
        (r.operation(), r.cap(), r.line(), r.menu()),
        (RotationOp::MenuDrag, 3, LINE, Some(("menu-a", "order-1")))
    );
    // The bound request's canonical form is KN3.7's binding object, as one canonical unit (its line feed ends it).
    let bytes = canonical(&Value::RotationRequest(Arc::new(r.clone()))).expect("a bound request has a form");
    let expected = "{\"rotation_request\":{\"cap\":3,\"menu\":{\"order\":\"order-1\",\"set\":\"menu-a\"},\
                    \"operation\":{\"kind\":\"menu_drag\"},\"request\":\"LX9B1|H|1:0|0:0|0:0\\n\"}}\n";
    assert_eq!(String::from_utf8(bytes).unwrap(), expected);
    // An answer of another alphabet is no letter of the run's (LB1.8).
    let mut other = Resolver::new([3, 1]);
    other.alphabet = Arc::new(identity("menu-b"));
    let ran = run(&m(LITERAL), "go", vec![], &mut other, &pinned(&a));
    stopped(&ran, "LB1:input.incompatible_alphabet");
}

/// CT-LG2-16 (part: a literal in a run that pins no menu, free mode's, stops before the step with
/// `KN2:input.menu_binding_mismatch`, as free mode refuses a menu request (KN3.7); the host is asked nothing, and a
/// literal that no run bound has no canonical form).
#[test]
fn ct_lg2_16_a_literal_in_free_mode_stops_before_the_step() {
    for (source, entry) in [(m(LITERAL), "go"), (m(BARE), "bare")] {
        let mut host = Resolver::new([3, 1]);
        let ran = run(&source, entry, vec![], &mut host, &Options::new(WIDE));
        stopped(&ran, MENU_BINDING_MISMATCH);
        assert!(host.asked.is_empty());
        // The stop carries ERR.8's typed fact, as the kernel's refusal of a binding in free mode does (FREEZE-15).
        let fact = ran.summary.stop.as_ref().and_then(|p| p.failed_fact.clone());
        assert_eq!(fact, Some(FailedFact::free_mode_literal()));
        let Some(FailedFact::MenuBinding { source, differs, expected, held }) = fact else { panic!("a menu fact") };
        assert_eq!(
            (source.as_str(), differs.as_str(), expected, held),
            ("binding", "free_mode_pins_no_menu", None, None)
        );
    }
    let unbound = Value::RotationRequest(Arc::new(RotationRequest::literal(RotationOp::MenuDirect, 0, LINE)));
    assert_eq!(canonical(&unbound), None);
    assert!(unbound.holds_unequal(), "a request is no key and has no exact equality");
}

/// CT-LG2-16 (part: a request the host passes resolves as given, and the boundary counts `resolve` as a state read of
/// its own request kind): a host value keeps the digests it names, even another menu's, which the kernel checks, and
/// the block of what the run stores or proposes records `read_state: yes` although its context said no.
#[test]
fn ct_lg2_16_a_host_request_resolves_as_given() {
    let a = alphabet();
    for set in ["menu-a", "menu-b"] {
        let given = RotationRequest::new(RotationOp::MenuDirect, 2, LINE, set, "order-1");
        let mut host = Resolver::new([2, 0]);
        let arg = vec![Value::RotationRequest(Arc::new(given.clone()))];
        let (ran, _, _, depends) = through(&m(HOSTED), "go", Profile::Research, arg, &mut host, &pinned(&a));
        completed(&ran);
        assert_eq!(letters(ran.value.as_ref().unwrap()), [[2, 0]]);
        assert_eq!(host.request(), &given);
        assert_eq!(depends, Some(Json::object([("read_state", Json::text("yes"))])), "{set}");
    }
}

/// CT-LG2-16 (part: `resolve` is granted or refused by its own request kind, and the kernel's refusal stops the run
/// with its code after the step, with no letter): a host that grants the reads and `derive` but not `resolve` refuses
/// it at the tariff, and one that grants it passes a refusal of the kernel through.
#[test]
fn ct_lg2_16_a_host_grants_or_refuses_resolve_by_its_kind() {
    let a = alphabet();
    let mut host = Resolver::new([3, 1]);
    host.grants = false;
    let ran = run(&m(LITERAL), "go", vec![], &mut host, &pinned(&a));
    stopped(&ran, NOT_GRANTED);
    assert!(host.asked.is_empty());
    let mut host = Resolver::new([3, 1]);
    host.refuse = Some(MALFORMED);
    let ran = run(&m(LITERAL), "go", vec![], &mut host, &pinned(&a));
    stopped(&ran, MALFORMED);
    assert!(ran.value.is_none());
}

/// CT-LG2-16 (part: the resolved letter goes through `propose` only (LG3.4): a program commits nothing, and the
/// letter is proposed in the pinned alphabet; in tool authoring it is captured). Capability separation counts
/// `resolve` as a state read, so the solving profile does not admit an entry that resolves and proposes (LG3.13; T3
/// draft).
#[test]
fn ct_lg2_16_the_letter_is_proposed_only() {
    let a = alphabet();
    let given = RotationRequest::new(RotationOp::MenuDrag, 1, LINE, "menu-a", "order-1");
    let mut host = Resolver::new([1, 2]);
    let arg = vec![Value::RotationRequest(Arc::new(given))];
    let (ran, shell, captures, _) = through(&m(PROPOSED), "go", Profile::ToolAuthoring, arg, &mut host, &pinned(&a));
    completed(&ran);
    assert!(shell.is_empty() && host.previews.is_empty());
    let [capture] = &captures[..] else { panic!("{captures:?}") };
    assert_eq!(capture.menu.as_ref().map(|w| w.letters().to_vec()), Some(vec![[1, 2]]));

    let (lowered, _) = build(&[&m(PROPOSED)]);
    let report = check(&lowered.program).unwrap();
    let s = separation(report.summary("m", "go").unwrap(), &Policy::interim());
    assert!(s.reads_state && s.prepares_previews);
    let solving =
        admit(&lowered.program, "m", "go", CheckProfile::Solving, &Grant::none(), &Policy::interim()).unwrap();
    assert!(!solving.is_admitted());
}
