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

    fn sink(&mut self, sink: &Sink, value: &Value, bytes: &[u8]) -> Result<(), &'static str> {
        self.session.sink(sink, value, bytes)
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
        let (end, session) =
            compare(&mut rt, &read, |s: &mut Session| s.snapshots.push(("w", tariff, word.clone())));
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
    let answer = Value::record(vec![
        ("map", map),
        ("bytes", Value::Bytes(vec![0, 1, 2].into())),
        ("text", Value::text("λ")),
    ]);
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

    fn sink(&mut self, _: &Sink, _: &Value, _: &[u8]) -> Result<(), &'static str> {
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
    let options = JobOptions {
        menu: Some(MenuAlphabet::new(menu.clone(), 4, vec![0, 2, 1]).unwrap()),
        ..JobOptions::new(WIDE)
    };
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

/// Astra IR-17: a zero or out-of-range word letter and a negative cost are refused at start by both executors.
#[test]
fn both_executors_refuse_noncanonical_arguments_at_start() {
    let mut rt = runtime();
    let source = format!(
        "{}export fn echo(w: Word) -> Word effects [] {{\n    return w;\n}}\n\n\
         export fn count(c: Cost<Full, generator>) -> Nat effects [] {{\n    return cost_value(c);\n}}\n",
        header("")
    );
    let cost = Value::Cost(Puzzle::Full, CostUnit::Generator, Arc::new(BigInt::from(-1)));
    for (entry, value) in [("echo", Value::word(&[0, 12])), ("echo", Value::word(&[1201])), ("count", cost)] {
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
