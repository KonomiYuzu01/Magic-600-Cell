//! External review finding P2-10 (a): at the three transfer bounds of `c600_run::transfer`, which the codec and the
//! interpreter now share, the run in the caller's process and the run in the runtime's own process refuse the same
//! programs at the same point with the same code: a host row's type nested deeper than `TYPE_DEPTH`, a host's answer
//! with a letter outside 1 to 1200, and a host's answer whose compressed words pass `COMPRESSED_LENGTH_BITS`
//! together. Each case runs in process and in the child against equal sessions (`support::compare`, or the same
//! comparison for a host of its own), which holds the summaries (charges, rows and stop), values, outputs and host
//! calls to each other, beside its counterpart within the bound, which runs alike. IR-16 and IR-17 cover the complete
//! answer frame and the canonical domains of captured words and costs. Source and synthetic evidence only.

mod support;

use std::sync::Arc;

use c600_ir::{CostUnit, KernelOp, Puzzle};
use c600_run::interp::code::{HOST_EXHAUSTED, IR_REJECTED, NONCANONICAL_VALUE};
use c600_run::interp::{Host, Request, RowTariff, Sink};
use c600_run::menu::{MenuAlphabet, MenuIdentity};
use c600_run::meter::Outcome;
use c600_run::rotation::FailedFact;
use c600_run::transfer::{COMPRESSED_LENGTH_BITS, TYPE_DEPTH};
use c600_run::value::{Compressed, List, Part, Value};
use c600_runtime::{run_in_process, Ended, JobOptions, Stage};
use num_bigint::BigInt;
use num_traits::One;
use support::{assert_same_end, compare, header, job, output, ran, runtime, Session, WIDE};

/// `List<…List<Nat>…>` with `n` lists: its deepest level, `Nat`, is level `n`.
fn lists(n: usize) -> String {
    format!("{}Nat{}", "List<".repeat(n), ">".repeat(n))
}

/// Holds a run that stopped to the stop both executors give an answer outside the bounds: an error with
/// `PS1:input.noncanonical_value`.
fn stopped_as_noncanonical(end: &Ended) {
    let summary = &ran(end).summary;
    assert_eq!((summary.outcome, summary.code), (Outcome::Error, Some(NONCANONICAL_VALUE)), "{summary:#?}");
}

/// P2-10 (a), the type bound. A snapshot read whose type is nested `TYPE_DEPTH` levels deep runs alike in both
/// executors. One level deeper, both refuse the job at its load stage with `LG4:input.ir_rejected`, before any host
/// call (`c600_run::interp::load`); before the finding was closed, the read reached the host in process and stopped
/// the child's run at the read with `PS1:input.noncanonical_value`, the call having no transfer form.
#[test]
fn a_host_rows_type_past_the_depth_bound_is_refused_at_load_by_both() {
    let mut rt = runtime();
    let tariff = RowTariff { kernel_cost: 5, result_bound: 4096 };
    for n in [TYPE_DEPTH, TYPE_DEPTH + 1] {
        let ty = lists(n);
        let source = format!(
            "{}export fn deep() -> {ty} effects [snapshot] {{\n    return read_snapshot<{ty}>(\"deep\");\n}}\n",
            header("")
        );
        let deep = job(&source, "deep", vec![], JobOptions::new(WIDE));
        let (end, session) =
            compare(&mut rt, &deep, |s: &mut Session| s.snapshots.push(("deep", tariff, Value::list(vec![]))));
        if n <= TYPE_DEPTH {
            assert_eq!(output(&end), "[]\n");
            assert_eq!(session.log.len(), 2, "one tariff and one read");
        } else {
            let Ended::Refused(r) = end else { panic!("{end:#?}") };
            assert_eq!((r.stage, r.codes), (Stage::Load, vec![IR_REJECTED.to_string()]));
            assert!(session.log.is_empty(), "no host call: {:?}", session.log);
        }
    }
}

const LETTERS: &str = "export fn one() -> Word effects [snapshot] {\n    return read_snapshot<Word>(\"w\");\n}\n\n\
    export fn many() -> List<Word> effects [snapshot] {\n    return read_snapshot<List<Word>>(\"w\");\n}\n\n\
    export fn keyed(w: Word) -> Bool effects [snapshot] {\n    \
    return exact_eq(read_snapshot<WordEqualityKey>(\"w\"), word_key(w));\n}\n\n\
    export fn size() -> Nat effects [snapshot] {\n    return length(read_snapshot<CompressedWord>(\"w\"));\n}\n\n\
    export fn go(w: Word) -> Text effects [preview] {\n    return receipt_id(propose(w, target(\"t\")));\n}\n";

fn word_key(letters: &[i32]) -> Value {
    Value::WordEqualityKey(letters.into())
}

fn leaf_word(letters: &[i32]) -> Value {
    Value::Compressed(Arc::new(Compressed::leaf(letters.into())))
}

/// The session's proposals, answered with `receipt` instead of the session's own.
struct Receipting {
    session: Session,
    receipt: Value,
}

impl Host for Receipting {
    fn tariff(&mut self, request: &Request) -> Result<RowTariff, &'static str> {
        self.session.tariff(request)
    }

    fn perform(&mut self, request: &Request) -> Result<Value, &'static str> {
        let answer = self.session.perform(request)?;
        Ok(match request {
            Request::Propose { .. } => self.receipt.clone(),
            _ => answer,
        })
    }

    fn sink(&mut self, sink: &Sink, value: &Value, bytes: &[u8], site: Option<&c600_run::step::Operation>) -> Result<(), &'static str> {
        self.session.sink(sink, value, bytes, site)
    }
}

/// P2-10 (a), the letter bound. A host's answer that holds a word, a word in a list, a word key or a compressed
/// word's leaf with a letter outside 1 to 1200 (0, 1201 or -1201), and a proposal's receipt that holds such a word,
/// stop both runs after the row with `PS1:input.noncanonical_value`; the same answers with letters inside the bound
/// run alike. Before the finding was closed, each such answer reached the run in process, while the parent answered
/// the child's call with that refusal.
#[test]
fn a_host_answer_with_a_letter_out_of_range_stops_both_runs_at_its_row() {
    let mut rt = runtime();
    let source = format!("{}{LETTERS}", header(""));
    let tariff = RowTariff { kernel_cost: 5, result_bound: 4096 };
    let words = |ws: &[&[i32]]| Value::list(ws.iter().map(|w| Value::word(w)).collect());
    let cases: Vec<(&str, Vec<Value>, Value, Option<&str>)> = vec![
        ("one", vec![], Value::word(&[1, -1200, 600]), Some("[1,-1200,600]\n")),
        ("one", vec![], Value::word(&[]), Some("[]\n")),
        ("one", vec![], Value::word(&[0]), None),
        ("one", vec![], Value::word(&[1, 1201]), None),
        ("one", vec![], Value::word(&[-1201]), None),
        ("many", vec![], words(&[&[1], &[2, -3]]), Some("[[1],[2,-3]]\n")),
        ("many", vec![], words(&[&[1], &[2, 0]]), None),
        ("keyed", vec![Value::word(&[1, 2])], word_key(&[1, 2]), Some("true\n")),
        ("keyed", vec![Value::word(&[1])], word_key(&[0]), None),
        ("size", vec![], leaf_word(&[1, -2]), Some("{\"int\":\"2\"}\n")),
        ("size", vec![], leaf_word(&[1, 0]), None),
        ("size", vec![], leaf_word(&[1201]), None),
    ];
    for (entry, args, answer, within) in cases {
        let read = job(&source, entry, args, JobOptions::new(WIDE));
        let (end, session) = compare(&mut rt, &read, |s: &mut Session| s.snapshots.push(("w", tariff, answer.clone())));
        assert_eq!(session.log.len(), 2, "{entry} {answer:?}: one tariff and one read");
        match within {
            Some(text) => assert_eq!(output(&end), text, "{entry} {answer:?}"),
            None => stopped_as_noncanonical(&end),
        }
    }

    // A proposal's receipt is a host's answer too.
    for (letters, within) in [(&[5, -1200][..], true), (&[0][..], false), (&[1201][..], false)] {
        let receipt = Value::receipt(vec![("id", Value::text("preview-1")), ("word", Value::word(letters))]);
        let go = job(&source, "go", vec![Value::word(&[1, -2])], JobOptions::new(WIDE));
        let mut here = Receipting { session: Session::default(), receipt: receipt.clone() };
        let mut there = Receipting { session: Session::default(), receipt };
        let a = run_in_process(&go, &mut here, None);
        let b = rt.run(&go, &mut there, None).unwrap_or_else(|f| panic!("{f}\n{}", f.stderr));
        assert_same_end(&a, &b);
        here.session.assert_same(&there.session);
        assert_eq!(there.session.proposals.len(), 1, "{letters:?}: the host took the proposal");
        if within {
            assert_eq!(output(&b), "\"preview-1\"\n");
        } else {
            stopped_as_noncanonical(&b);
        }
    }
}

/// The letter 1 doubled `n` times: a leaf, then each part joined to itself. By the shared bound's count its derived
/// lengths take (n + 1)(n + 2)/2 bits.
fn doublings(n: usize) -> Value {
    let mut parts = vec![Part::Leaf(Arc::from(vec![1]))];
    parts.extend((0..n).map(|k| Part::Concat(k, k)));
    Value::Compressed(Arc::new(Compressed::from_parts(parts).expect("a straight-line program")))
}

/// P2-10 (a), the compressed-word bound. A host's answer of one word of 16,383 doublings, or of a list of two words of
/// 11,584 doublings each, which pass `COMPRESSED_LENGTH_BITS` together though each alone is within it, stops both
/// runs after the read's row with `PS1:input.noncanonical_value`; one word of 16,382 doublings, and two of 11,583,
/// run alike. Before the finding was closed, the answers above the bound reached the run in process, while the parent
/// answered the child's call with that refusal (`tests/collections.rs` pinned the difference).
#[test]
fn a_host_answer_past_the_compressed_bound_stops_both_runs_at_its_row() {
    let derived = |n: u64| (n + 1) * (n + 2) / 2;
    assert!(derived(16_382) <= COMPRESSED_LENGTH_BITS && derived(16_383) > COMPRESSED_LENGTH_BITS);
    assert!(2 * derived(11_583) <= COMPRESSED_LENGTH_BITS && 2 * derived(11_584) > COMPRESSED_LENGTH_BITS);
    let source = format!(
        "{}export fn size() -> Nat effects [snapshot] {{\n    return length(read_snapshot<CompressedWord>(\"w\"));\n}}\n\n\
         export fn count() -> Nat effects [snapshot] {{\n    \
         return length(read_snapshot<List<CompressedWord>>(\"w\"));\n}}\n",
        header("")
    );
    // The result bound must cover the words' logical size, which counts every part's stored length, about 17 MB here.
    let wide = RowTariff { kernel_cost: 5, result_bound: 1 << 30 };
    let mut rt = runtime();
    let twice = |n: usize| Value::List(Arc::new(List::new(vec![doublings(n); 2])));
    let cases = [
        ("size", doublings(16_382), Some(Value::Int(Arc::new(BigInt::one() << 16_382u32)))),
        ("size", doublings(16_383), None),
        ("count", twice(11_583), Some(Value::int(2))),
        ("count", twice(11_584), None),
    ];
    for (entry, answer, within) in cases {
        let read = job(&source, entry, vec![], JobOptions::new(WIDE));
        let (end, session) = compare(&mut rt, &read, |s: &mut Session| s.snapshots.push(("w", wide, answer.clone())));
        assert_eq!(session.log.len(), 2, "{entry}: one tariff and one read");
        match within {
            Some(value) => {
                let got = ran(&end).value.as_ref().expect("a value");
                assert!(c600_runtime::codec::same_value(got, &value), "{entry}: {got:?}");
            }
            None => stopped_as_noncanonical(&end),
        }
    }
}

/// Astra IR-16: include the answer and value headers when bounding a large word, with identical metering.
#[test]
fn a_host_answer_past_the_frame_bound_stops_both_runs_at_its_row() {
    let mut rt = runtime();
    let source = format!(
        "{}export fn size() -> Nat effects [snapshot] {{\n    return length(read_snapshot<Word>(\"w\"));\n}}\n",
        header("")
    );
    // The two message bytes, run and call ids, answer and value tags, and letter count take 28 bytes.
    let last = (c600_runtime::wire::MAX_FRAME - 28) / 4;
    let tariff = RowTariff { kernel_cost: 5, result_bound: 1 << 30 };
    let read = job(&source, "size", vec![], JobOptions::new(WIDE));
    for n in [last - 1, last, last + 1] {
        let word = Value::Word(vec![1; n].into());
        let (end, session) = compare(&mut rt, &read, |s: &mut Session| s.snapshots.push(("w", tariff, word.clone())));
        assert_eq!(session.log.len(), 2);
        if n <= last {
            assert_eq!(output(&end), format!("{{\"int\":\"{n}\"}}\n"));
        } else {
            let summary = &ran(&end).summary;
            assert_eq!((summary.outcome, summary.code), (Outcome::Error, Some(HOST_EXHAUSTED)));
            assert!(summary.stop.as_ref().unwrap().at.ends_with("#kernel"));
            assert_eq!(summary.used.kernel_cost, tariff.kernel_cost);
        }
    }
}

/// Astra IR-16: counts a nested answer exactly as the codec writes it, including map entries and sum payloads.
#[test]
fn answer_size_counts_the_codec_layout() {
    use c600_run::tower::SumTy;
    use c600_runtime::{message, wire::Enc};
    let partial = Value::sum(SumTy::Partial, "total", vec![doublings(4)]);
    let map = Value::map(vec![(Value::int(0), partial), (Value::int(-300), Value::word(&[1, -2]))]);
    let answer =
        Value::record(vec![("map", map), ("bytes", Value::Bytes(vec![0, 1, 2].into())), ("text", Value::text("λ"))]);
    let size = c600_run::transfer::check_answer(&answer).unwrap();
    let mut encoder = Enc::new();
    message::encode_answer(1, 1, &message::Answer::Value(answer), &mut encoder).unwrap();
    assert_eq!(size, encoder.bytes.len());
}

/// The synthetic resolver used to exercise ERR.8 fact transport without depending on a puzzle host (IR-15 draft).
struct RefusingResolver<'a> {
    line: &'a str,
    menu: &'a MenuIdentity,
    code: &'static str,
    fact: &'a FailedFact,
    calls: usize,
}

impl Host for RefusingResolver<'_> {
    fn tariff(&mut self, request: &Request) -> Result<RowTariff, &'static str> {
        assert!(matches!(request, Request::Kernel { op: KernelOp::Resolve, .. }));
        Ok(RowTariff { kernel_cost: 5, result_bound: 4096 })
    }

    fn perform(&mut self, request: &Request) -> Result<Value, &'static str> {
        let Request::Kernel { op: KernelOp::Resolve, args, .. } = request else { panic!("expected resolve") };
        let [Value::RotationRequest(r)] = *args else { panic!("expected a rotation request") };
        assert_eq!(r.line(), self.line);
        assert_eq!(r.menu(), Some((self.menu.menu_id.as_str(), self.menu.menu_order.as_str())));
        self.calls += 1;
        Err(c600_run::interp::refuse_with_fact(self.code, self.fact.clone()))
    }

    fn sink(&mut self, _: &Sink, _: &Value, _: &[u8], _: Option<&c600_run::step::Operation>) -> Result<(), &'static str> {
        panic!("resolve was refused")
    }
}

/// Astra IR-15: source resolve keeps the malformed field and menu-order facts in both executors' stop diagnostics.
#[test]
fn source_resolve_keeps_the_failed_fact_in_both_executors() {
    let menu = MenuIdentity {
        puzzle: "jumbling".into(),
        model_id: "12".repeat(32),
        menu_id: "34".repeat(32),
        menu_order: "56".repeat(32),
        contract_rev: "fixture".into(),
    };
    let wrong_order = "78".repeat(32);
    let options =
        JobOptions { menu: Some(MenuAlphabet::new(menu.clone(), 4, vec![0, 2, 1]).unwrap()), ..JobOptions::new(WIDE) };
    let mut rt = runtime();
    let cases = [
        (
            "LX9B1|C|1.0|0:0|0:0\n".to_string(),
            "KN2:input.rotation_request_malformed",
            FailedFact::MalformedField { field: "request.token.0".into() },
        ),
        (
            format!("LX9B1|M|{}|{wrong_order}|1\n", menu.menu_id),
            "KN2:input.menu_binding_mismatch",
            FailedFact::MenuBinding {
                source: "request".into(),
                differs: "order".into(),
                expected: Some(menu.menu_order.clone()),
                held: Some(wrong_order),
            },
        ),
    ];
    for (line, code, fact) in cases {
        let source = format!(
            "{}export fn go() -> MenuWord effects [snapshot] {{\n    \
             return resolve(rotation<menu_direct>(0, \"{}\\n\"));\n}}\n",
            header(""),
            line.trim_end()
        );
        let resolve = job(&source, "go", vec![], options.clone());
        let host = || RefusingResolver { line: &line, menu: &menu, code, fact: &fact, calls: 0 };
        let (mut here, mut there) = (host(), host());
        let a = run_in_process(&resolve, &mut here, None);
        let b = rt.run(&resolve, &mut there, None).unwrap_or_else(|f| panic!("{f}\n{}", f.stderr));
        assert_same_end(&a, &b);
        assert_eq!((here.calls, there.calls), (1, 1));
        let summary = &ran(&b).summary;
        assert_eq!((summary.outcome, summary.code), (Outcome::Error, Some(code)));
        let stop = summary.stop.as_ref().unwrap();
        assert!(stop.at.ends_with("#kernel"));
        assert_eq!(stop.failed_fact.as_ref(), Some(&fact));
    }
}

/// Astra IR-17: a zero or out-of-range word letter and a negative cost are refused at start by both executors. So is
/// any other argument the runtime's codec cannot write, such as a rational outside its lowest terms (critical-path
/// read of the IR line, shard 3): before, the run in process took it and the child's parent refused it.
#[test]
fn both_executors_refuse_noncanonical_arguments_at_start() {
    use c600_run::value::Ratio;
    let mut rt = runtime();
    let source = format!(
        "{}export fn echo(w: Word) -> Word effects [] {{\n    return w;\n}}\n\n\
         export fn count(c: Cost<Full, generator>) -> Nat effects [] {{\n    return cost_value(c);\n}}\n\n\
         export fn half(r: Rat) -> Rat effects [] {{\n    return r;\n}}\n",
        header("")
    );
    let cost = Value::Cost(Puzzle::Full, CostUnit::Generator, Arc::new(BigInt::from(-1)));
    let ratio = |num: i64, den: i64| Value::Rat(Arc::new(Ratio { num: BigInt::from(num), den: BigInt::from(den) }));
    for (entry, value) in [
        ("echo", Value::word(&[0, 12])),
        ("echo", Value::word(&[1201])),
        ("count", cost),
        ("half", ratio(2, 4)),
        ("half", ratio(1, -2)),
    ] {
        let job = job(&source, entry, vec![value], JobOptions::new(WIDE));
        let mut here = Session::default();
        let mut there = Session::default();
        let a = run_in_process(&job, &mut here, None);
        let b = rt.run(&job, &mut there, None).unwrap_or_else(|f| panic!("{f}\n{}", f.stderr));
        for ended in [a, b] {
            let Ended::Refused(r) = ended else { panic!("{entry}: {ended:#?}") };
            assert_eq!(r.stage, Stage::Start);
            assert_eq!(r.codes, [NONCANONICAL_VALUE]);
        }
        assert!(here.log.is_empty() && there.log.is_empty());
    }
}

/// Read G-2: the in-process check refuses with `PS1:input.noncanonical_value` exactly the host answers that the codec
/// refuses to write, and counts the codec's bytes for the rest. Trace keys take their layout from their letters: a
/// Full key under a menu header, a menu key under a Full header, a menu index of 600 and an empty header field are
/// refused. So are a rational or an element of Q(√5) outside its lowest terms, an approximation that is not
/// normalised, a word key that is not freely reduced, a field residue outside its field, a negative cost, a set and a
/// map outside the key order, a sum constructor that its type does not have, and a menu word whose identity names no
/// alphabet.
#[test]
fn check_answer_refuses_what_the_codec_refuses() {
    use c600_ir::Field;
    use c600_run::approx::Approx;
    use c600_run::tower::SumTy;
    use c600_run::trace::{MenuHeader, TraceHeader, TraceKey};
    use c600_run::transfer::check_answer;
    use c600_run::value::{MenuWord, Quad, Ratio};
    use c600_runtime::{message, wire::Enc};

    let encoded = |v: &Value| {
        let mut e = Enc::new();
        message::encode_answer(1, 1, &message::Answer::Value(v.clone()), &mut e).ok().map(|()| e.bytes.len())
    };
    let full = TraceHeader {
        puzzle: "600-cell-Full".into(),
        model_id: "model-1".into(),
        menu: None,
        generators: 1200,
        key: "trace-key-1".into(),
        contract: "full-disjoint-support".into(),
        digest: [7; 32],
    };
    let menu = TraceHeader {
        puzzle: "jumbling".into(),
        model_id: "12".repeat(32),
        menu: Some(MenuHeader {
            menu_id: "34".repeat(32),
            menu_order: "56".repeat(32),
            contract_rev: "fixture".into(),
            items: 3,
        }),
        generators: 600,
        ..full.clone()
    };
    let identity = MenuIdentity {
        puzzle: "jumbling".into(),
        model_id: "12".repeat(32),
        menu_id: "34".repeat(32),
        menu_order: "56".repeat(32),
        contract_rev: "fixture".into(),
    };
    let nameless = MenuIdentity {
        puzzle: String::new(),
        model_id: String::new(),
        menu_id: String::new(),
        menu_order: String::new(),
        contract_rev: String::new(),
    };
    let mut empty = full.clone();
    empty.contract = String::new();
    let key = |header: &TraceHeader, letters: &[i32]| {
        Value::TraceEqualityKey(Arc::new(TraceKey::from_parts(Arc::new(header.clone()), letters)))
    };
    let menu_key = |header: &TraceHeader, letters: &[[u32; 2]]| {
        Value::TraceEqualityKey(Arc::new(TraceKey::from_menu_parts(Arc::new(header.clone()), letters)))
    };
    let int = BigInt::from;
    let word = |w: &MenuIdentity| MenuWord::new(Arc::new(w.clone()), &[[0, 1]]).map(|m| Value::MenuWord(Arc::new(m)));
    let unordered = |items: Vec<Value>| Value::Set(Arc::new(List::new(items)));

    let canonical = [
        key(&full, &[1, -2, 1200]),
        menu_key(&menu, &[[0, 1], [2, 2]]),
        Value::Rat(Arc::new(Ratio { num: int(-1), den: int(2) })),
        Value::Q5(Arc::new(Quad { a: int(1), b: int(1), d: int(2) })),
        Value::Approx(Approx { precision: 53, negative: false, mantissa: 1 << 52, exponent: 0 }),
        Value::WordEqualityKey(vec![1, 2, -1].into()),
        Value::Field(Field::F5, 4),
        Value::Cost(Puzzle::Full, CostUnit::Generator, Arc::new(int(7))),
        Value::set(vec![Value::int(2), Value::int(1)]),
        Value::map(vec![(Value::int(2), Value::Unit), (Value::int(1), Value::Unit)]),
        Value::sum(SumTy::Partial, "total", vec![Value::int(1)]),
        word(&identity).expect("a menu word"),
    ];
    for v in &canonical {
        let size = encoded(v).unwrap_or_else(|| panic!("the codec writes {v:?}"));
        assert_eq!(check_answer(v), Ok(size), "{v:?}");
    }

    let mut refused = vec![
        key(&menu, &[1]),
        menu_key(&full, &[[0, 1]]),
        menu_key(&menu, &[[600, 0]]),
        key(&empty, &[1]),
        Value::Rat(Arc::new(Ratio { num: int(2), den: int(4) })),
        Value::Rat(Arc::new(Ratio { num: int(1), den: int(-2) })),
        Value::Q5(Arc::new(Quad { a: int(2), b: int(2), d: int(4) })),
        Value::Approx(Approx { precision: 53, negative: false, mantissa: 1, exponent: 0 }),
        Value::Approx(Approx { precision: 7, negative: false, mantissa: 1 << 6, exponent: 0 }),
        Value::WordEqualityKey(vec![1, -1].into()),
        Value::Field(Field::F5, 5),
        Value::Cost(Puzzle::Full, CostUnit::Generator, Arc::new(int(-1))),
        unordered(vec![Value::int(2), Value::int(1)]),
        unordered(vec![Value::int(1), Value::int(1)]),
        Value::sum(SumTy::Partial, "nope", vec![]),
    ];
    refused.extend(word(&nameless));
    for v in &refused {
        assert!(encoded(v).is_none(), "the codec refuses {v:?}");
        assert_eq!(check_answer(v), Err(NONCANONICAL_VALUE), "{v:?}");
        // Inside a record, the answer is refused the same way.
        let nested = Value::record(vec![("x", v.clone())]);
        assert!(encoded(&nested).is_none());
        assert_eq!(check_answer(&nested), Err(NONCANONICAL_VALUE), "{v:?} in a record");
    }
}

/// Critical-path read of the IR line, shard 3: the run in process counts a host call's bytes exactly as the child's
/// proxy writes it, for every request kind and sink, so a call above the frame stops both runs at its row with
/// `KN7:resource_limit.host_exhausted`, and a call without a transfer form with `PS1:input.noncanonical_value`.
#[test]
fn check_request_counts_the_call_as_the_codec_writes_it() {
    use c600_ir::{build::exact, ExactRole, Goal, Level, QTy, Ty};
    use c600_run::transfer::{check_request, check_sink};
    use c600_runtime::message::{encode_call, Call};
    use c600_runtime::wire::Enc;

    let call = |c: &Call| {
        let mut e = Enc::new();
        encode_call(1, 2, 3, c, &mut e).ok().map(|()| e.bytes.len())
    };
    let identity = MenuIdentity {
        puzzle: "jumbling".into(),
        model_id: "12".repeat(32),
        menu_id: "34".repeat(32),
        menu_order: "56".repeat(32),
        contract_rev: "fixture".into(),
    };
    let record = exact(Ty::Record(vec![
        ("a".into(), exact(Ty::List(Box::new(exact(Ty::Verdict(Puzzle::Jumbling, Level::Labels, None)))))),
        (
            "b".into(),
            QTy { ty: Ty::Map(Box::new(exact(Ty::Text)), Box::new(exact(Ty::Var("T".into())))), display: true },
        ),
    ]));
    let partial =
        exact(Ty::Partial(Box::new(exact(Ty::Verdict(Puzzle::Full, Level::Labels, Some(Goal::LabelCheckpoint))))));
    let args = vec![Value::word(&[1, 2, 3]), Value::int(7), Value::Bytes(vec![1, 2].into())];
    let plain = Ty::Holds(Puzzle::Jumbling, Goal::ExactPose);
    let requests = [
        Request::Snapshot { query: "best", ty: &record },
        Request::SnapshotWith { query: "best", arg: &[9, 9, 9], ty: &partial },
        Request::Declassified { id: "count", ty: &plain },
        Request::FileRead { path: "a/b", ty: &Ty::Nat },
        Request::Clock,
        Request::Propose { word: &[1, -2, 1200], target: "main", request: &[1, 2, 3, 4] },
        Request::ProposeMenu { letters: &[[0, 1], [599, 2]], menu: &identity, target: "main", request: &[5] },
        Request::Kernel { op: KernelOp::Derive, args: &args, ty: &partial },
        Request::Kernel { op: KernelOp::Check(Goal::ExactPose), args: &args[..1], ty: &record },
    ];
    for r in &requests {
        assert_eq!(check_request(r).ok(), call(&Call::Perform(r)), "{r:?}");
        assert_eq!(call(&Call::Perform(r)), call(&Call::Tariff(r)));
    }
    let refused = [
        Request::Propose { word: &[0], target: "main", request: &[] },
        Request::ProposeMenu { letters: &[[600, 0]], menu: &identity, target: "main", request: &[] },
        Request::Kernel { op: KernelOp::Derive, args: &[Value::word(&[1, -1201])], ty: &partial },
    ];
    for r in &refused {
        assert!(call(&Call::Perform(r)).is_none(), "{r:?}");
        assert_eq!(check_request(r), Err(NONCANONICAL_VALUE), "{r:?}");
    }
    let value = Value::record(vec![("x", Value::word(&[4, 5]))]);
    let workspace = Sink::Workspace { record: "kept", ty: &record };
    for s in [Sink::View, workspace, Sink::File { path: "out.txt" }, Sink::Exact { role: ExactRole::Goal }] {
        assert_eq!(check_sink(&s, &value, &[1, 2, 3]).ok(), call(&Call::Sink(&s, &value, &[1, 2, 3])), "{s:?}");
    }
    // A call one letter past the frame exhausts the host; the letters' count fills the frame to its last byte first.
    let fixed = check_request(&Request::Propose { word: &[], target: "", request: &[] }).unwrap();
    let fits = vec![1; (c600_run::transfer::MAX_FRAME - fixed) / 4];
    let full = Request::Propose { word: &fits, target: "", request: &[] };
    assert_eq!(check_request(&full).ok(), call(&Call::Perform(&full)));
    let over: Vec<i32> = vec![1; fits.len() + 1];
    let over = Request::Propose { word: &over, target: "", request: &[] };
    assert_eq!(check_request(&over), Err(HOST_EXHAUSTED));
}

/// Holds both executors to the same refusal of `job` at the start stage with `code`, before any host call.
fn both_refuse_at_start(rt: &mut c600_runtime::Runtime, job: &c600_runtime::Job, code: &str, what: &str) {
    let mut here = Session::default();
    let mut there = Session::default();
    let a = run_in_process(job, &mut here, None);
    let b = rt.run(job, &mut there, None).unwrap_or_else(|f| panic!("{f}\n{}", f.stderr));
    assert_same_end(&a, &b);
    let Ended::Refused(r) = b else { panic!("{what}: {b:#?}") };
    assert_eq!((r.stage, r.codes), (Stage::Start, vec![code.to_string()]), "{what}: {}", r.detail);
    assert!(here.log.is_empty() && there.log.is_empty(), "{what}");
}

/// Review finding FREEZE-04: a job's entry binds each type variable once across all its arguments, as a source call
/// does. A generic equality takes two costs of one puzzle and unit, two lists of costs of one unit, or a number in
/// each of its three forms, and runs alike in both executors; a Full generator cost beside a jumbling menu-letter
/// cost, the same mix inside two lists or inside one list, or two records whose fields differ, are refused at the
/// start stage with `PS1:input.noncanonical_value`, the code of an argument that does not match its type, before the
/// first step and any host call. Before the finding was closed, each argument met `T` on its own and the equality
/// returned false.
#[test]
fn a_generic_entry_binds_each_type_variable_once_in_both_executors() {
    use c600_run::value::Ratio;
    let mut rt = runtime();
    let source = format!(
        "{}export fn same<T>(a: T, b: T) -> Bool effects [] {{\n    return exact_eq(a, b);\n}}\n\n\
         export fn both<T>(a: List<T>, b: List<T>) -> Bool effects [] {{\n    return exact_eq(a, b);\n}}\n\n\
         export fn one<T>(a: T) -> Bool effects [] {{\n    return exact_eq(a, a);\n}}\n",
        header("")
    );
    let full = |n: u32| Value::cost(Puzzle::Full, CostUnit::Generator, n).unwrap();
    let menu = |n: u32| Value::cost(Puzzle::Jumbling, CostUnit::MenuLetter, n).unwrap();
    let half = Value::Rat(Arc::new(Ratio { num: BigInt::from(1), den: BigInt::from(2) }));
    let list = |vs: Vec<Value>| Value::list(vs);
    let runs: Vec<(&str, Vec<Value>, &str)> = vec![
        ("same", vec![full(3), full(3)], "true"),
        ("same", vec![full(3), full(5)], "false"),
        ("same", vec![menu(3), menu(3)], "true"),
        ("same", vec![Value::int(1), half.clone()], "false"),
        ("both", vec![list(vec![full(1)]), list(vec![full(1), full(2)])], "false"),
        ("both", vec![list(vec![]), list(vec![menu(2)])], "false"),
        ("one", vec![list(vec![full(1), full(2)])], "true"),
        ("same", vec![Value::map(vec![(Value::int(1), full(1))]), Value::map(vec![(Value::int(2), full(1))])], "false"),
    ];
    for (entry, args, want) in runs {
        let j = job(&source, entry, args, JobOptions::new(WIDE));
        let (end, _) = compare(&mut rt, &j, |_: &mut Session| {});
        assert_eq!(output(&end), format!("{want}\n"), "{entry}");
    }
    let record = |name: &str, v: Value| Value::record(vec![(name, v)]);
    let refused: Vec<(&str, Vec<Value>)> = vec![
        ("same", vec![full(3), menu(3)]),
        ("same", vec![full(3), Value::cost(Puzzle::Full, CostUnit::MenuLetter, 3u32).unwrap()]),
        ("same", vec![full(3), Value::int(3)]),
        ("same", vec![record("x", full(1)), record("x", menu(1))]),
        ("same", vec![record("x", full(1)), record("y", full(1))]),
        ("both", vec![list(vec![full(1)]), list(vec![menu(1)])]),
        ("both", vec![list(vec![]), list(vec![full(1), menu(1)])]),
        ("one", vec![list(vec![full(1), menu(1)])]),
        ("same", vec![Value::map(vec![(Value::int(1), full(1))]), Value::map(vec![(Value::int(1), menu(1))])]),
        ("one", vec![Value::map(vec![(Value::int(1), full(1)), (Value::int(2), menu(1))])]),
    ];
    for (entry, args) in refused {
        let what = format!("{entry}{args:?}");
        let j = job(&source, entry, args, JobOptions::new(WIDE));
        both_refuse_at_start(&mut rt, &j, NONCANONICAL_VALUE, &what);
    }
}

/// Review finding FREEZE-07: an argument that becomes a typed object ID lies inside its puzzle's model. For each ID
/// kind on both puzzles, the largest ID runs alike in both executors, and the first ID past it, and u32::MAX, are
/// refused at the start stage with `PS1:input.noncanonical_value`, whether the parameter names the ID type or a type
/// variable. Before the finding was closed, the type check compared the puzzle only, and a Full sticker u32::MAX was
/// admitted.
#[test]
fn both_executors_hold_entry_ids_to_their_model() {
    use c600_run::tower::IdKind;
    let mut rt = runtime();
    let mut source = header("");
    for kind in ["Piece", "Sticker", "Slot"] {
        for puzzle in ["Full", "Jumbling"] {
            source.push_str(&format!(
                "export fn {k}_{p}(x: {kind}<{puzzle}>) -> Bool effects [] {{\n    return exact_eq(x, x);\n}}\n\n",
                k = kind.to_lowercase(),
                p = puzzle.to_lowercase()
            ));
        }
    }
    source.push_str("export fn any<T>(x: T) -> Bool effects [] {\n    return exact_eq(x, x);\n}\n");
    for kind in IdKind::ALL {
        for puzzle in Puzzle::ALL {
            let typed = format!("{}_{}", kind.name(), if puzzle == Puzzle::Full { "full" } else { "jumbling" });
            let last = kind.count(puzzle) - 1;
            for entry in [typed.as_str(), "any"] {
                let j = job(&source, entry, vec![Value::id(kind, puzzle, last)], JobOptions::new(WIDE));
                let (end, _) = compare(&mut rt, &j, |_: &mut Session| {});
                assert_eq!(output(&end), "true\n", "{entry} {last}");
                for index in [last + 1, u32::MAX] {
                    let j = job(&source, entry, vec![Value::id(kind, puzzle, index)], JobOptions::new(WIDE));
                    both_refuse_at_start(&mut rt, &j, NONCANONICAL_VALUE, &format!("{entry} {index}"));
                }
            }
        }
    }
}

/// Review finding FREEZE-08: the frame bound holds a complete job and its result alike in both executors. A job whose
/// `run` frame would be one byte above `MAX_FRAME` is refused at the start stage with
/// `KN7:resource_limit.host_exhausted`, and one whose frame is exactly `MAX_FRAME` runs. A job that fits but returns a
/// 9 MiB text, whose value and canonical output together put its `done` frame above the bound, ends as an error with
/// that code at `entry#done`, without its value and output and with its counters and rows; a small text returns
/// alike. Before the finding was closed, the parent refused the large job without a code while the run in process
/// took it, and the child exited on the large result while the run in process completed.
#[test]
fn the_frame_bound_holds_jobs_and_results_alike_in_both_executors() {
    use c600_runtime::message;
    use c600_runtime::wire::{Enc, MAX_FRAME};
    let mut rt = runtime();
    let source = format!(
        "{}export fn keep(t: Text) -> Text effects [] {{\n    return t;\n}}\n\n\
         export fn drop(t: Text) -> Nat effects [] {{\n    return 1;\n}}\n",
        header("")
    );
    let text = |n: usize| Value::text(&"a".repeat(n));
    let frame = |j: &c600_runtime::Job| {
        let mut e = Enc::new();
        message::encode_run(1, j, &mut e).unwrap();
        e.bytes.len()
    };
    let base = frame(&job(&source, "drop", vec![text(0)], JobOptions::new(WIDE)));
    let largest = MAX_FRAME - base;
    let fitting = job(&source, "drop", vec![text(largest)], JobOptions::new(WIDE));
    assert_eq!(frame(&fitting), MAX_FRAME);
    let (end, _) = compare(&mut rt, &fitting, |_: &mut Session| {});
    assert_eq!(output(&end), "{\"int\":\"1\"}\n");
    let over = job(&source, "drop", vec![text(largest + 1)], JobOptions::new(WIDE));
    both_refuse_at_start(&mut rt, &over, HOST_EXHAUSTED, "a job one byte above the frame");

    let small = job(&source, "keep", vec![text(5)], JobOptions::new(WIDE));
    let (end, _) = compare(&mut rt, &small, |_: &mut Session| {});
    assert_eq!(output(&end), "\"aaaaa\"\n");
    let large = job(&source, "keep", vec![text(9 << 20)], JobOptions::new(WIDE));
    assert!(frame(&large) <= MAX_FRAME);
    let (end, _) = compare(&mut rt, &large, |_: &mut Session| {});
    let run = ran(&end);
    assert_eq!((run.summary.outcome, run.summary.code), (Outcome::Error, Some(HOST_EXHAUSTED)));
    assert_eq!(run.summary.stop.as_ref().unwrap().at, "entry#done");
    assert!(run.value.is_none() && run.output.is_none());
    assert!(!run.summary.rows.is_empty(), "the rows fit without the value and output");
    assert!(run.summary.used.steps > 0);
}

/// Review finding FREEZE-07, the host's side: a snapshot answer that holds an object ID outside its puzzle's model
/// stops both runs after the read's row with `PS1:input.noncanonical_value`, where the parent's refusal of the answer
/// stops the child's; the largest ID of the model reads alike.
#[test]
fn a_host_answer_with_an_id_outside_the_model_stops_both_runs_at_its_row() {
    use c600_run::tower::IdKind;
    let mut rt = runtime();
    let source = format!(
        "{}export fn read() -> Bool effects [snapshot] {{\n    \
         let s = read_snapshot<List<Sticker<Jumbling>>>(\"s\");\n    return exact_eq(s, s);\n}}\n",
        header("")
    );
    let tariff = RowTariff { kernel_cost: 5, result_bound: 4096 };
    let last = IdKind::Sticker.count(Puzzle::Jumbling) - 1;
    for (index, fits) in [(last, true), (last + 1, false)] {
        let answer = Value::list(vec![Value::id(IdKind::Sticker, Puzzle::Jumbling, index)]);
        let read = job(&source, "read", vec![], JobOptions::new(WIDE));
        let (end, session) = compare(&mut rt, &read, |s: &mut Session| s.snapshots.push(("s", tariff, answer.clone())));
        assert_eq!(session.log.len(), 2, "one tariff and one read");
        if fits {
            assert_eq!(output(&end), "true\n");
        } else {
            stopped_as_noncanonical(&end);
        }
    }
}
