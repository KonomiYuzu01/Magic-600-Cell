//! Why a run left nothing, in words for the solver: the limit or the error that ended it, the line of the script where it
//! was then, and what to do about a limit. The code stays beside the words, for the Console.
//!
//! Several places share one code, so a sentence is chosen by the code, by what was being done and by what the host saw
//! ([`Watched`]). A number or an advice stands only where that very limit was met. Every other end gets the neutral
//! sentence, which is true of each.

use c600_command::{code, Error as LayerError};
use c600_ir::QTy;
use c600_jumble::codes::{MENU_WORD_NEEDS_JUMBLE_ON, NAMED_OBJECT_INVALID};
use c600_run::interp::{
    code::{HOST_EXHAUSTED, INCOMPATIBLE_ALPHABET, INVALID_LITERAL},
    Host, Limit, Request, RowTariff, Sink,
};
use c600_run::meter::code::{GENERATOR_EXHAUSTED, KERNEL_COST, MEMORY, NOT_GRANTED, OUTPUT, POINTWISE_FAILED, STEPS};
use c600_run::meter::{Amounts, Outcome, Position, Summary};
use c600_run::step::Operation;
use c600_run::transfer::{check_answer, MAX_FRAME};
use c600_run::value::Value;
use c600_runtime::parent::RUNTIME_LOST;
use c600_runtime::{Fault, FaultKind};

use super::customisation::OPERATIONS;
use super::{hex, RUN_DEADLINE};

const NEUTRAL: &str = "the Console has the code of the reason";

/// A module that ran: its name, its source digest and its text ([`c600_module::Binding::sources`]).
type Source<'a> = (&'a str, [u8; 32], &'a [u8]);

/// What ended the host's last call, which the run's code does not tell.
#[derive(Debug, PartialEq)]
pub(super) enum Met {
    /// It refused the read of this query.
    Read(String),
    /// Its answer took more than `bound` bytes. `read` says that the call was a read, which asks for fields.
    Answer { bound: u128, read: bool },
    /// It refused what the run published.
    Published,
}

/// A run's engine side, and what ended its last call.
pub(super) struct Watched<H> {
    host: H,
    met: Option<Met>,
    bound: u128,
}

impl<H> Watched<H> {
    pub(super) fn new(host: H) -> Self {
        Self { host, met: None, bound: u128::MAX }
    }

    /// The host, and what it met at the end of the run that `summary` tells. A part of the script with a budget of its
    /// own survives its end, so in a run with such an end nobody knows which one the host met.
    pub(super) fn ended(self, summary: &Summary) -> (H, Option<Met>) {
        let survived = summary.children.iter().any(|child| child.code.is_some());
        (self.host, self.met.filter(|_| !survived))
    }
}

impl<H: Host> Host for Watched<H> {
    fn tariff(&mut self, request: &Request) -> Result<RowTariff, &'static str> {
        let tariff = self.host.tariff(request);
        self.bound = tariff.as_ref().map_or(u128::MAX, |tariff| tariff.result_bound);
        self.met = tariff.as_ref().err().and_then(|_| read(request)).map(Met::Read);
        tariff
    }

    fn perform(&mut self, request: &Request) -> Result<Value, &'static str> {
        let answer = self.host.perform(request);
        self.met = match &answer {
            Ok(value) => over(value, self.bound).map(|bound| Met::Answer { bound, read: read(request).is_some() }),
            Err(_) => read(request).map(Met::Read),
        };
        answer
    }

    fn sink(&mut self, sink: &Sink, value: &Value, bytes: &[u8], site: Option<&Operation>) -> Result<(), &'static str> {
        let kept = self.host.sink(sink, value, bytes, site);
        self.met = kept.err().map(|_| Met::Published);
        kept
    }

    fn declared(&mut self, request: &Request) -> Option<QTy> {
        self.host.declared(request)
    }

    fn more(&mut self, limit: Limit, given: u64) -> bool {
        self.host.more(limit, given)
    }
}

/// The query of a read.
fn read(request: &Request) -> Option<String> {
    match request {
        Request::Snapshot { query, .. } | Request::SnapshotWith { query, .. } => Some((*query).to_owned()),
        _ => None,
    }
}

/// The bound that `value` is over: its row's own, or that of every answer on its way to the runtime's process.
fn over(value: &Value, bound: u128) -> Option<u128> {
    let frame = MAX_FRAME as u128;
    if value.size() > bound {
        return Some(bound.min(frame));
    }
    (check_answer(value) == Err(HOST_EXHAUSTED)).then_some(frame)
}

/// The end of a run of `module` that `summary` tells, under `limits`, with what the host `met` ([`Watched::ended`]).
pub(super) fn left_nothing(
    summary: &Summary,
    met: Option<&Met>,
    limits: Amounts,
    module: &str,
    sources: &[Source],
) -> LayerError {
    let code = summary.code.unwrap_or(RUNTIME_LOST);
    let place = summary.stop.as_ref().and_then(|stop| Place::of(stop, sources));
    let end = End {
        code,
        shares: summary.shares,
        doing: summary.stop.as_ref().and_then(|stop| stop.at.rsplit('#').next()).unwrap_or_default(),
        text: place.as_ref().map_or(&[], |place| place.text),
        spent: summary.outcome == Outcome::CutOff,
        met,
    };
    let what = if end.is_limit() { "it reached a limit" } else { "it failed" };
    let place = place.map(|place| place.words(module)).unwrap_or_default();
    LayerError::new(code, format!("{what}{place}: {}", end.words(limits).unwrap_or_else(|| NEUTRAL.to_owned())))
}

/// What one run may take before it stands at `limit`, when the solver has given it `shares` shares of it already.
pub(super) fn may_take(limit: Limit, steps: u128, shares: u64) -> String {
    let had = match shares {
        0 => String::new(),
        1 => ", and this one had as many again once".to_owned(),
        n => format!(", and this one had as many again {n} times"),
    };
    match limit {
        Limit::Steps => format!("one run may take {} steps{had}", grouped(steps)),
        Limit::Time => format!("one run may take {} seconds{had}", RUN_DEADLINE.as_secs()),
    }
}

/// The end of a run whose process was lost, or was ended when its time was over, after `shares` shares of time. Nobody
/// knows its line then.
pub(super) fn lost(fault: Fault, shares: u64) -> LayerError {
    let words = match fault.kind {
        FaultKind::Deadline => {
            format!("it reached a limit: {}. Do less in one run", may_take(Limit::Time, 0, shares))
        }
        _ => fault.detail.clone(),
    };
    LayerError::new(fault.code(), words)
}

struct End<'a> {
    code: &'a str,
    /// How many shares of steps the run had.
    shares: u64,
    /// The operation that ended the run.
    doing: &'a str,
    /// The script from that operation on.
    text: &'a [u8],
    /// Whether one of the run's own amounts was spent.
    spent: bool,
    met: Option<&'a Met>,
}

impl End<'_> {
    fn is_limit(&self) -> bool {
        self.spent || [HOST_EXHAUSTED, GENERATOR_EXHAUSTED].contains(&self.code)
    }

    /// What is known of this end; `None` where only its code is.
    fn words(&self, limits: Amounts) -> Option<String> {
        self.limit(limits).or_else(|| self.error().map(str::to_owned))
    }

    fn limit(&self, limits: Amounts) -> Option<String> {
        Some(match (self.code, self.doing, self.met) {
            (STEPS, ..) if self.spent => {
                format!("{}. Do less in one run", may_take(Limit::Steps, limits.steps, self.shares))
            }
            (KERNEL_COST, ..) if self.spent => "one run may take only so much work. Do less in one run".to_owned(),
            (MEMORY, ..) if self.spent => {
                format!("one run may hold {} at a time. Keep less at a time", size(limits.memory))
            }
            (OUTPUT, ..) if self.spent => {
                format!("one run may give out {}. Give out less in one run", size(limits.output))
            }
            (HOST_EXHAUSTED, "kernel", Some(&Met::Answer { bound, read })) => {
                let advice = if read { ". Ask for fewer fields, or take a part" } else { "" };
                format!("one answer may hold {}{advice}", size(bound))
            }
            (HOST_EXHAUSTED, "done", _) => {
                format!("what a run returns may hold {}. Return fewer fields, or a part", size(MAX_FRAME as u128))
            }
            // A second drawing is told by the pad itself.
            (HOST_EXHAUSTED, "publish_view", Some(Met::Published)) => {
                format!("one run may ask for {OPERATIONS} changes of the window. Do less in one run")
            }
            (GENERATOR_EXHAUSTED, ..) => "one source of random numbers gives only so many".to_owned(),
            _ => return None,
        })
    }

    fn error(&self) -> Option<&'static str> {
        Some(match (self.code, self.doing, self.met) {
            (POINTWISE_FAILED, "index", _) => "the list has nothing at that index",
            (POINTWISE_FAILED, "lookup", _) => "the map has no such key",
            // A division by zero ends in the same operation, and there the script says something else.
            (POINTWISE_FAILED, "assert", _) if self.text.starts_with(b"assert") => "the script's own check was false",
            (c600_check::TYPE_MISMATCH, "kernel", Some(Met::Read(_))) => {
                "the answer has another type than the read asks for"
            }
            (code::ARGUMENT_FORM, "kernel", Some(Met::Read(_))) => "the argument does not fit this read, or is missing",
            (code::ARGUMENT_FORM, "publish_view", Some(Met::Published)) => {
                "what it publishes is no valid change of the window, and no drawing"
            }
            (code::REVISION_CHANGED, "kernel", Some(Met::Read(_))) => {
                "the puzzle changed while the run stood, and this read would give what is there now"
            }
            (NAMED_OBJECT_INVALID, "kernel", Some(Met::Read(query))) => match query.as_str() {
                "units" | "word_check" => {
                    "these pieces are no unit: the pieces of a unit are off the lattice and share one pose"
                }
                _ => "what it names is not there, or does not fit this read",
            },
            (NOT_GRANTED, "kernel" | "read" | "publish_view" | "emit" | "invoke" | "rng_draw" | "rng_init", _) => {
                "a script may not do this here"
            }
            (code::RETAINED_TOOL_NEEDS_JUMBLE_OFF, "kernel", _) => "this needs a solve with Jumble off",
            (INVALID_LITERAL, doing, _) if doing.starts_with("turn(") => {
                "a turn names a cap or menu item outside the allowed range"
            }
            (
                INCOMPATIBLE_ALPHABET,
                "value" | "trace_key" | "word_key" | "concat" | "inverse" | "conjugate" | "commutator" | "compose"
                | "kernel" | "read",
                _,
            ) => "this turn or word does not belong to this puzzle's menu",
            (MENU_WORD_NEEDS_JUMBLE_ON, "kernel" | "read", _) => "this needs a solve with Jumble on",
            _ => return None,
        })
    }
}

/// Where a run stopped: the module, the line and the text from there on.
struct Place<'a> {
    module: &'a str,
    line: usize,
    text: &'a [u8],
}

impl<'a> Place<'a> {
    fn of(stop: &Position, sources: &[Source<'a>]) -> Option<Self> {
        let at = stop.source.as_ref()?;
        let &(module, _, text) = sources.iter().find(|(_, digest, _)| hex(digest) == at.digest)?;
        let (before, text) = text.split_at_checked(at.start)?;
        Some(Self { module, line: 1 + before.iter().filter(|&&byte| byte == b'\n').count(), text })
    }

    /// ` at line 12`, and in which module when that is not the script itself.
    fn words(&self, script: &str) -> String {
        let of = if self.module == script { String::new() } else { format!(" of `{}`", self.module) };
        format!(" at line {}{of}", self.line)
    }
}

/// `2,097,152`.
fn grouped(n: u128) -> String {
    let digits = n.to_string();
    let parts: Vec<&str> = digits.as_bytes().rchunks(3).rev().map(|part| std::str::from_utf8(part).unwrap()).collect();
    parts.join(",")
}

/// `16 MiB`, or the bytes where they are no whole number of those.
fn size(bytes: u128) -> String {
    match bytes % (1 << 20) {
        0 => format!("{} MiB", grouped(bytes >> 20)),
        _ => format!("{} bytes", grouped(bytes)),
    }
}

#[cfg(test)]
mod tests {
    use c600_digest::sha256;
    use c600_ir::{KernelOp, Ty};
    use c600_run::meter::{ChildRecord, SourceRange};

    use super::*;

    const LIMITS: Amounts = Amounts { steps: 1 << 21, kernel_cost: 1 << 40, memory: 1 << 27, output: 1 << 23 };
    const SCRIPT: &[u8] = b"edition\nmodule\n\n  read;\n  assert(no);\n";
    const OTHER: &[u8] = b"other\nread;\n";
    const READ: Option<(&[u8], usize)> = Some((SCRIPT, 18));

    fn answer(bound: u128, read: bool) -> Option<Met> {
        Some(Met::Answer { bound, read })
    }

    fn query(query: &str) -> Option<Met> {
        Some(Met::Read(query.to_owned()))
    }

    fn summary(code: &'static str, doing: &str, at: Option<(&[u8], usize)>) -> Summary {
        let source = at.map(|(text, start)| SourceRange { digest: hex(&sha256(text)), start, end: start + 1 });
        let at = format!("mine.go:body#{doing}");
        let position = Position { at, phase: "effect", scope: "root".into(), source, failed_fact: None };
        Summary {
            outcome: if code.contains(":budget.") { Outcome::CutOff } else { Outcome::Error },
            code: Some(code),
            stop: Some(position),
            used: Amounts::default(),
            live_before_cleanup: 0,
            live_after_cleanup: 0,
            rows: Vec::new(),
            children: Vec::new(),
            shares: 0,
        }
    }

    /// The words of a run of `mine` that stopped with `code` in the operation `doing`, at `at` of a text.
    fn told(code: &'static str, doing: &str, met: Option<Met>, at: Option<(&[u8], usize)>) -> String {
        let sources = [("other", sha256(OTHER), OTHER), ("mine", sha256(SCRIPT), SCRIPT)];
        let error = left_nothing(&summary(code, doing, at), met.as_ref(), LIMITS, "mine", &sources);
        assert_eq!(error.code, code);
        error.detail
    }

    #[test]
    fn a_limit_says_which_one_where_and_what_to_do() {
        let limits = [
            (STEPS, "index", None, "one run may take 2,097,152 steps. Do less in one run"),
            (KERNEL_COST, "encode", None, "one run may take only so much work. Do less in one run"),
            (MEMORY, "kernel", None, "one run may hold 128 MiB at a time. Keep less at a time"),
            (OUTPUT, "publish_view", None, "one run may give out 8 MiB. Give out less in one run"),
            (
                HOST_EXHAUSTED,
                "kernel",
                answer(1 << 24, true),
                "one answer may hold 16 MiB. Ask for fewer fields, or take a part",
            ),
            (HOST_EXHAUSTED, "kernel", answer(1 << 21, false), "one answer may hold 2 MiB"),
            (HOST_EXHAUSTED, "done", None, "what a run returns may hold 16 MiB. Return fewer fields, or a part"),
            (
                HOST_EXHAUSTED,
                "publish_view",
                Some(Met::Published),
                "one run may ask for 64 changes of the window. Do less in one run",
            ),
            (GENERATOR_EXHAUSTED, "rng_draw", None, "one source of random numbers gives only so many"),
            // An argument or a drawing that is too large for its way to the host, which the host never saw.
            (HOST_EXHAUSTED, "kernel", None, NEUTRAL),
            (HOST_EXHAUSTED, "kernel", query("units"), NEUTRAL),
            (HOST_EXHAUSTED, "publish_view", None, NEUTRAL),
            (HOST_EXHAUSTED, "expand", None, NEUTRAL),
        ];
        for (code, doing, met, words) in limits {
            assert_eq!(told(code, doing, met, READ), format!("it reached a limit at line 4: {words}"));
        }
        let fault = |kind| Fault { kind, detail: "the child ended".into(), exit: None, stderr: String::new() };
        let late = lost(fault(FaultKind::Deadline), 0);
        assert_eq!(late.detail, "it reached a limit: one run may take 60 seconds. Do less in one run");
        assert_eq!(lost(fault(FaultKind::Lost), 0).detail, "the child ended");
    }

    #[test]
    fn an_error_says_what_failed_and_where() {
        let (check, other) = (Some((SCRIPT, 26)), Some((OTHER, 6)));
        assert_eq!(
            told(POINTWISE_FAILED, "assert", None, check),
            "it failed at line 5: the script's own check was false"
        );
        let errors = [
            // The division by zero of `q5_of` ends in an `assert` too.
            (POINTWISE_FAILED, "assert", None, NEUTRAL),
            (POINTWISE_FAILED, "index", None, "the list has nothing at that index"),
            (POINTWISE_FAILED, "lookup", None, "the map has no such key"),
            (POINTWISE_FAILED, "expand", None, NEUTRAL),
            (
                c600_check::TYPE_MISMATCH,
                "kernel",
                query("heights"),
                "the answer has another type than the read asks for",
            ),
            (code::ARGUMENT_FORM, "kernel", query("labels"), "the argument does not fit this read, or is missing"),
            (code::ARGUMENT_FORM, "kernel", None, NEUTRAL),
            (
                code::ARGUMENT_FORM,
                "publish_view",
                Some(Met::Published),
                "what it publishes is no valid change of the window, and no drawing",
            ),
            (
                NAMED_OBJECT_INVALID,
                "kernel",
                query("units"),
                "these pieces are no unit: the pieces of a unit are off the lattice and share one pose",
            ),
            (NAMED_OBJECT_INVALID, "kernel", query("covers"), "what it names is not there, or does not fit this read"),
            (NOT_GRANTED, "publish_view", None, "a script may not do this here"),
            (NOT_GRANTED, "read_receipt", None, NEUTRAL),
            (RUNTIME_LOST, "kernel", query("journal"), NEUTRAL),
            ("KN2:input.word_blocked_prefix", "kernel", query("replay"), NEUTRAL),
        ];
        for (code, doing, met, words) in errors {
            assert_eq!(told(code, doing, met, other), format!("it failed at line 2 of `other`: {words}"));
        }
        assert_eq!(told(NOT_GRANTED, "kernel", None, Some((b"gone", 0))), "it failed: a script may not do this here");
    }

    /// What must never happen (point 8): a run stopped with `LG1:syntax.invalid_literal` or
    /// `LB1:input.incompatible_alphabet` must never fall back to the bare-code neutral sentence.
    #[test]
    fn invalid_literal_and_incompatible_alphabet_have_words() {
        for doing in ["turn(cap=-1)", "turn(item=600)"] {
            let words = told(c600_run::interp::code::INVALID_LITERAL, doing, None, READ);
            assert!(!words.contains(NEUTRAL), "{doing}: {words}");
            assert!(!words.split_once(": ").unwrap().1.contains(|c: char| c.is_ascii_digit()), "{doing}: {words}");
        }
        for doing in [
            "value",
            "trace_key",
            "word_key",
            "concat",
            "inverse",
            "conjugate",
            "commutator",
            "compose",
            "kernel",
            "read",
        ] {
            let words = told(c600_run::interp::code::INCOMPATIBLE_ALPHABET, doing, None, READ);
            assert!(!words.contains(NEUTRAL), "{doing}: {words}");
            assert!(!words.split_once(": ").unwrap().1.contains(|c: char| c.is_ascii_digit()), "{doing}: {words}");
        }
    }

    /// Every code in every operation, whatever the host met: a number, and the advice to ask for fewer fields, stand
    /// only where that very limit was met.
    #[test]
    fn a_number_stands_only_with_its_own_limit() {
        let codes = [
            STEPS,
            KERNEL_COST,
            MEMORY,
            OUTPUT,
            HOST_EXHAUSTED,
            GENERATOR_EXHAUSTED,
            POINTWISE_FAILED,
            NOT_GRANTED,
            c600_check::TYPE_MISMATCH,
            code::ARGUMENT_FORM,
            NAMED_OBJECT_INVALID,
            code::RETAINED_TOOL_NEEDS_JUMBLE_OFF,
            MENU_WORD_NEEDS_JUMBLE_ON,
            RUNTIME_LOST,
        ];
        let doings =
            ["kernel", "read", "publish_view", "emit", "invoke", "done", "index", "lookup", "assert", "expand"];
        let mets = || {
            [None, query("units"), query("labels"), answer(1 << 24, true), answer(1 << 21, false), Some(Met::Published)]
        };
        for code in codes {
            for doing in doings {
                for met in mets() {
                    let number = match (code, doing, &met) {
                        (STEPS, ..) => "2,097,152 steps",
                        (MEMORY, ..) => "128 MiB",
                        (OUTPUT, ..) => "8 MiB",
                        (HOST_EXHAUSTED, "kernel", Some(Met::Answer { read: true, .. })) => "16 MiB",
                        (HOST_EXHAUSTED, "kernel", Some(Met::Answer { .. })) => "2 MiB",
                        (HOST_EXHAUSTED, "done", _) => "16 MiB",
                        (HOST_EXHAUSTED, "publish_view", Some(Met::Published)) => "64 changes",
                        _ => "",
                    };
                    let fields =
                        matches!((code, doing, &met), (HOST_EXHAUSTED, "kernel", Some(Met::Answer { read: true, .. })));
                    let words = told(code, doing, met, None);
                    assert!(words.contains(number), "{code} {doing}: {words}");
                    assert!(
                        !words.replacen(number, "", 1).contains(|c: char| c.is_ascii_digit()),
                        "{code} {doing}: {words}"
                    );
                    assert_eq!(words.contains("Ask for fewer fields"), fields, "{code} {doing}: {words}");
                }
            }
        }
    }

    /// A host whose rows are bounded at 2 MiB, as those of the identity tower are, and that answers with `letters`.
    struct Tower(usize);

    impl Host for Tower {
        fn tariff(&mut self, _: &Request) -> Result<RowTariff, &'static str> {
            Ok(RowTariff { kernel_cost: 1, result_bound: 1 << 21 })
        }

        fn perform(&mut self, _: &Request) -> Result<Value, &'static str> {
            if self.0 == 0 {
                Err(code::ARGUMENT_FORM)
            } else {
                Ok(Value::text(&"a".repeat(self.0)))
            }
        }

        fn sink(&mut self, _: &Sink, _: &Value, _: &[u8], _: Option<&Operation>) -> Result<(), &'static str> {
            Err(HOST_EXHAUSTED)
        }
    }

    #[test]
    fn the_host_tells_the_bound_that_an_answer_was_over() {
        let ty = QTy { ty: Ty::Text, display: false };
        let row = Request::Kernel { op: KernelOp::Digest, args: &[], ty: &ty };
        let units = Request::Snapshot { query: "units", ty: &ty };
        let met = |letters: usize, request: &Request| {
            let mut host = Watched::new(Tower(letters));
            host.tariff(request).unwrap();
            let _ = host.perform(request);
            host.ended(&summary(HOST_EXHAUSTED, "kernel", None)).1
        };
        assert_eq!(met(1 << 19, &row), None, "an answer as large as it may be");
        assert_eq!(met((1 << 19) + 1, &row), answer(1 << 21, false));
        assert_eq!(met((1 << 19) + 1, &units), answer(1 << 21, true));
        assert_eq!((met(0, &row), met(0, &units)), (None, query("units")), "refused");

        // The first end was that of a part with its own budget, which the run survived.
        let mut run = summary(HOST_EXHAUSTED, "publish_view", None);
        let published = || {
            let mut host = Watched::new(Tower(1));
            host.sink(&Sink::View, &Value::Unit, b"null", None).unwrap_err();
            host
        };
        assert_eq!(published().ended(&run).1, Some(Met::Published));
        run.children.push(ChildRecord {
            at: "mine.go:body".into(),
            requested: LIMITS,
            effective: LIMITS,
            outcome: Outcome::Error,
            code: Some(HOST_EXHAUSTED),
            stop: None,
            used: Amounts::default(),
            returned_memory: 0,
            live_after_return: 0,
        });
        assert_eq!(published().ended(&run).1, None);
    }
}
