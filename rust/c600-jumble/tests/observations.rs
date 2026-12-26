//! The M8 observations of the jumbled puzzle (LP2 plan, section 11; JI.6 and JI.7) at the candidate's observation API:
//! their refusals, their undefined fields and their agreement with the M5 observations they share facts with. The
//! comparison with J1 runs through the adapter in `tests/test_jumbling_rust_m8_observations.py`.
//! CT-KN2-01 (part: the candidate's M8 observations agree with its own seam facts, word check, rim summary and release
//! check, the repair list's deltas included; not run here: the comparison with J1, which
//! `tests/test_jumbling_rust_m8_observations.py` runs).
//! CT-KN2-04 (part: the release check of a blocked, an off-menu and an uncertain letter leaves the start's digest
//! unchanged; not run here: words of more than one letter, which the M5 word-check tests cover).

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use c600_jumble::model::POLES;
use c600_jumble::observe::{self, cuts, Batch, Rows, Scope};
use c600_jumble::q5::{identity4, Q5};
use c600_jumble::state::{State, Status};
use c600_jumble::twist::{self, Menu, Twist};
use c600_jumble::{codes, Context};
use c600_kernel::json::{self, Value};

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

struct Setup {
    ctx: Context,
    menu: Arc<Menu>,
    records: Vec<Value>,
}

impl Setup {
    fn load() -> Setup {
        let assets = repository().join("assets");
        let ctx = Context::load(&assets).expect("the jumbling model loads");
        let fixture = std::fs::read(repository().join("research/jumbling/fixtures/wj-I_a.json")).expect("the fixture");
        let fixture = json::parse(&fixture).expect("the I_a fixture is JSON");
        let menu = Menu::from_record(&ctx, fixture.get("menu").expect("a menu")).expect("the pinned I_a menu");
        let records = fixture
            .get("journal")
            .and_then(|j| j.get("records"))
            .and_then(Value::as_array)
            .expect("the journal's records")
            .to_vec();
        Setup { ctx, menu: Arc::new(menu), records }
    }

    /// The letter (grip, item) of the pinned I_a menu.
    fn letter(&self, grip: usize, item: usize) -> ([i64; 2], Twist) {
        let twists = self.menu.for_cap(&self.ctx, grip).expect("the menu's twists");
        ([grip as i64, item as i64], twists[item].clone())
    }

    /// The letter of journal record n: its grip and the item of its `I_a[k]` label, the same rotation as the record.
    fn record_letter(&self, n: usize) -> ([i64; 2], Twist) {
        let record = &self.records[n];
        let grip = int(record, "grip").expect("a grip") as usize;
        let label = record.get("params").and_then(|p| p.get("label")).and_then(Value::as_str).expect("a label");
        let item = label.strip_prefix("I_a[").and_then(|l| l.strip_suffix(']')).expect("an I_a label");
        let letter = self.letter(grip, item.parse().expect("an item index"));
        let twist = Twist::from_record(&self.ctx, record).expect("a menu record");
        assert_eq!(letter.1.matrix, twist.matrix, "record {n}: the letter is the record's rotation");
        letter
    }

    /// The state after the first `n` records of the I_a fixture's journal, every one admissible.
    fn after(&self, n: usize) -> State {
        let mut state = State::new(Some(self.menu.clone()));
        for (i, record) in self.records[..n].iter().enumerate() {
            let twist = Twist::from_record(&self.ctx, record).expect("a menu record");
            let outcome = state.apply(&self.ctx, &twist, None, &[]).expect("no engine error");
            assert_eq!(outcome.status, Status::Admissible, "record {i}");
        }
        state
    }
}

/// The model, the pinned I_a menu and the fixture's journal, loaded once for all tests in this file, so that they
/// also share the context's observation tables, which are built on first use.
fn setup() -> &'static Setup {
    static SETUP: OnceLock<Setup> = OnceLock::new();
    SETUP.get_or_init(Setup::load)
}

/// The state after three records, its record and its complete rim summary, computed once for the tests that read
/// them; the summary leaves the record unchanged.
struct Rims {
    state: State,
    before: Value,
    summary: Value,
}

fn rims() -> &'static Rims {
    static RIMS: OnceLock<Rims> = OnceLock::new();
    RIMS.get_or_init(|| {
        let s = setup();
        let mut state = s.after(3);
        let before = state.record(&s.ctx);
        let summary = cuts::rim_summary(&s.ctx, &mut state, None, None).expect("no engine error");
        assert_eq!(state.record(&s.ctx), before, "the rim summary changes nothing");
        Rims { state, before, summary }
    })
}

/// The first misaligned cap of a rim summary.
fn misaligned_cap(summary: &Value) -> usize {
    rows(summary).iter().position(|row| int(row, "N_c").is_some_and(|n| n > 0)).expect("a misaligned cap")
}

fn text(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn int(value: &Value, key: &str) -> Option<i64> {
    value.get(key).and_then(Value::as_i64)
}

fn rows(answer: &Value) -> &[Value] {
    answer.get("rows").and_then(Value::as_array).expect("rows")
}

fn assert_invalid(answer: &Value, argument: &str, supplied: &[i64]) {
    assert_eq!(text(answer, "status").as_deref(), Some("refused"));
    assert_eq!(text(answer, "code").as_deref(), Some(codes::NAMED_OBJECT_INVALID));
    assert_eq!(text(answer, "argument").as_deref(), Some(argument));
    assert_eq!(answer.get("supplied"), Some(&Value::Array(supplied.iter().map(|&p| Value::Int(p)).collect())));
    assert!(text(answer, "condition").is_some_and(|c| !c.is_empty()), "{argument}: no condition");
}

const RIM_FIELDS: [&str; 6] = ["N_c", "In_c", "Out_c", "A_c", "F_c", "at_floor"];

#[test]
fn rim_summary_refuses_a_cap_outside_the_model_and_changes_nothing() {
    let s = setup();
    let mut state = s.after(1);
    let before = state.record(&s.ctx);
    // JI.45: a cap outside 0..599 and an empty selection, never another cap or an empty answer.
    for caps in [vec![600], vec![-1], vec![3, 600], vec![]] {
        let answer = cuts::rim_summary(&s.ctx, &mut state, Some(caps.as_slice()), None).expect("no engine error");
        assert_invalid(&answer, "caps", &caps);
    }
    assert_eq!(state.record(&s.ctx), before);
}

#[test]
fn the_solved_state_has_every_cap_aligned() {
    let s = setup();
    let mut state = State::new(Some(s.menu.clone()));
    let answer = cuts::rim_summary(&s.ctx, &mut state, None, None).expect("no engine error");
    assert_eq!(text(&answer, "status").as_deref(), Some("ok"));
    assert_eq!(answer.get("complete"), Some(&Value::Bool(true)));
    assert_eq!(int(&answer, "grip_n"), Some(0));
    assert_eq!(answer.get("grip_n_undefined"), Some(&Value::Null));
    assert_eq!(rows(&answer).len(), POLES);
    for (c, row) in rows(&answer).iter().enumerate() {
        assert_eq!(int(row, "cap"), Some(c as i64));
        assert_eq!(text(row, "status").as_deref(), Some("admissible"), "cap {c}");
        assert_eq!(row.get("blocked"), Some(&Value::Bool(false)), "cap {c}");
        let (n_in, n_out, aligned) = (int(row, "In_c").unwrap(), int(row, "Out_c").unwrap(), int(row, "A_c").unwrap());
        assert!(n_in > 0 && n_in == n_out && n_out == aligned, "cap {c}: every cut cell is held on both sides");
        assert_eq!((int(row, "N_c"), int(row, "F_c")), (Some(0), Some(0)), "cap {c}");
        assert_eq!(row.get("at_floor"), Some(&Value::Bool(true)), "cap {c}");
    }
}

#[test]
fn rims_agree_with_seam_facts_and_blocked_caps_have_none() {
    let (s, r) = (setup(), rims());
    let (mut state, answer) = (r.state.clone(), &r.summary);
    assert_eq!(answer.get("complete"), Some(&Value::Bool(true)));
    let grips: Vec<usize> = (0..POLES).collect();
    let statuses = state.survey(&s.ctx, &grips, None).expect("no engine error");
    let (mut grip_n, mut misaligned, mut blocked, mut aligned_checked) = (0, 0, 0, 0);
    let batch = Batch { chunk: 1 << 16, budget: Some(1 << 24), cancel_after: None };
    for (c, row) in rows(answer).iter().enumerate() {
        assert_eq!(int(row, "cap"), Some(c as i64));
        assert_eq!(text(row, "status").as_deref(), Some(statuses[c].as_str()), "cap {c}");
        if statuses[c] != Status::Admissible {
            blocked += 1;
            assert_eq!(row.get("blocked"), Some(&Value::Bool(true)), "cap {c}");
            assert_eq!(text(row, "undefined").as_deref(), Some("cap_not_admissible"), "cap {c}");
            for field in RIM_FIELDS {
                assert_eq!(row.get(field), Some(&Value::Null), "cap {c}: {field} is undefined, never zero");
            }
            continue;
        }
        let n = int(row, "N_c").unwrap();
        let (n_in, n_out, aligned) = (int(row, "In_c").unwrap(), int(row, "Out_c").unwrap(), int(row, "A_c").unwrap());
        assert_eq!(n, n_in + n_out - 2 * aligned, "cap {c}");
        assert_eq!(int(row, "F_c"), Some((n_in - n_out).abs()), "cap {c}");
        assert_eq!(row.get("at_floor"), Some(&Value::Bool(n == (n_in - n_out).abs())), "cap {c}");
        grip_n += n;
        // The seam facts of the cap's cut (M5) count the same cells: every misaligned cap and a few aligned ones.
        if n > 0 || aligned_checked < 8 {
            misaligned += (n > 0) as i64;
            aligned_checked += (n == 0) as i64;
            let facts = observe::seam_facts(&s.ctx, &mut state, Scope::Cap(c as i64), &batch, Rows::None, None)
                .expect("no engine error");
            let totals = facts.get("totals").expect("totals");
            assert_eq!((int(totals, "N_c"), int(totals, "aligned")), (Some(n), Some(aligned)), "cap {c}");
        }
    }
    assert!(misaligned > 0 && blocked > 0, "the state has misaligned and blocked caps");
    assert_eq!(int(answer, "grip_n"), Some(grip_n));
    assert_eq!(state.record(&s.ctx), r.before);
}

#[test]
fn named_caps_and_an_exhausted_budget_claim_no_grip_n() {
    let s = setup();
    let mut state = s.after(1);
    let named = cuts::rim_summary(&s.ctx, &mut state, Some(&[5, 3, 5]), None).expect("no engine error");
    let caps: Vec<i64> = rows(&named).iter().map(|row| int(row, "cap").unwrap()).collect();
    assert_eq!(caps, vec![3, 5]);
    assert_eq!(named.get("grip_n"), Some(&Value::Null));
    assert_eq!(text(&named, "grip_n_undefined").as_deref(), Some("caps_selected"));
    // A classification budget of zero evaluations leaves every cap uncertain while pieces are off the lattice: the
    // rows claim no blocked flag and no rim.
    let answer = cuts::rim_summary(&s.ctx, &mut state, None, Some(0)).expect("no engine error");
    assert_eq!(answer.get("complete"), Some(&Value::Bool(false)));
    assert_eq!(int(&answer, "uncertain_caps"), Some(POLES as i64));
    assert_eq!(answer.get("grip_n"), Some(&Value::Null));
    assert_eq!(text(&answer, "grip_n_undefined").as_deref(), Some("uncertain_caps"));
    for row in rows(&answer) {
        assert_eq!(text(row, "status").as_deref(), Some("uncertain"));
        assert_eq!(row.get("blocked"), Some(&Value::Null));
        assert_eq!(text(row, "undefined").as_deref(), Some("uncertain_under_budget"));
        for field in RIM_FIELDS {
            assert_eq!(row.get(field), Some(&Value::Null), "{field}");
        }
    }
}

/// The rim summary's row of cap c.
fn rim_row(s: &Setup, state: &mut State, c: usize) -> Value {
    let answer = cuts::rim_summary(&s.ctx, state, Some(&[c as i64]), None).expect("no engine error");
    rows(&answer)[0].clone()
}

/// The release check's rim fields, all undefined, with their reason.
fn assert_no_rim(answer: &Value, reason: &str) {
    for field in ["rim_before", "rim_after", "floor", "delta_N_c"] {
        assert_eq!(answer.get(field), Some(&Value::Null), "{field} is undefined, never zero");
    }
    assert_eq!(text(answer, "rim_undefined").as_deref(), Some(reason));
    assert_eq!(answer.get("admissible"), Some(&Value::Bool(false)));
    assert_eq!(text(answer, "end_state_undefined").as_deref(), Some("refused_prefix"));
    assert_eq!(answer.get("end_digest"), Some(&Value::Null));
}

#[test]
fn release_check_is_the_one_letter_word_check_plus_the_rim_of_its_cap() {
    let s = setup();
    for n in [0, 3] {
        let mut start = s.after(n);
        let letter = s.record_letter(n);
        let c = letter.1.grip;
        let before = start.record(&s.ctx);
        let answer = cuts::release_check(&s.ctx, &start, &letter, None, None).expect("no engine error");
        // JI.11: the one-letter release and word checks agree in every shared field at identical inputs.
        let word = observe::word_check(&s.ctx, &start, std::slice::from_ref(&letter), None, None, None)
            .expect("no engine error");
        for (key, value) in word.as_object().expect("a word check is an object") {
            assert_eq!(answer.get(key), Some(value), "record {n}: {key}");
        }
        assert_eq!(answer.get("admissible"), Some(&Value::Bool(true)), "record {n}");
        assert_eq!(int(&answer, "letter_cap"), Some(c as i64), "record {n}");
        assert_eq!(answer.get("rim_undefined"), Some(&Value::Null), "record {n}");
        // The rims are the rim summary's rows of the letter's cap before the letter and on the journal's next state.
        let mut end = s.after(n + 1);
        assert_eq!(text(&answer, "end_digest"), Some(end.digest(&s.ctx)), "record {n}");
        let (row_before, row_after) = (rim_row(s, &mut start, c), rim_row(s, &mut end, c));
        let (rim_before, rim_after) = (answer.get("rim_before").unwrap(), answer.get("rim_after").unwrap());
        for field in RIM_FIELDS {
            assert_eq!(rim_before.get(field), row_before.get(field), "record {n}: {field} before");
            assert_eq!(rim_after.get(field), row_after.get(field), "record {n}: {field} after");
        }
        let (n_before, n_after) = (int(rim_before, "N_c").unwrap(), int(rim_after, "N_c").unwrap());
        assert_eq!(int(&answer, "delta_N_c"), Some(n_after - n_before), "record {n}");
        assert_eq!(int(&answer, "floor"), int(rim_before, "F_c"), "record {n}");
        assert_eq!(int(&answer, "floor"), int(rim_after, "F_c"), "record {n}: the floor is the same after");
        // A twist at an admissible cap changes N only on the cap's cut, so total delta N is delta N_c.
        assert_eq!(int(&answer, "delta_N"), Some(n_after - n_before), "record {n}");
        assert_eq!(start.record(&s.ctx), before, "record {n}");
    }
}

#[test]
fn release_check_of_a_refused_letter_has_no_rim_and_changes_nothing() {
    let s = setup();
    let mut start = s.after(3);
    let before = start.record(&s.ctx);
    let grips: Vec<usize> = (0..POLES).collect();
    let statuses = start.survey(&s.ctx, &grips, None).expect("no engine error");
    let blocked = statuses.iter().position(|&status| status == Status::Blocked).expect("a blocked cap");
    // A blocked, invalid or uncertain letter leaves the start's digest unchanged.
    let answer = cuts::release_check(&s.ctx, &start, &s.letter(blocked, 1), None, None).expect("no engine error");
    assert_eq!(text(&answer, "failing_status").as_deref(), Some("blocked"));
    assert_eq!(int(&answer, "letter_cap"), Some(blocked as i64));
    assert_no_rim(&answer, "cap_not_admissible");
    let omega = [Q5::int(2), Q5::int(0), Q5::int(0)];
    let grip = s.record_letter(3).1.grip;
    let off_menu = Twist::new(&s.ctx, grip, twist::cayley_matrix(&s.ctx.model.poles[grip], &omega, &s.ctx.model.nn))
        .expect("an exact rotation fixing the grip's pole");
    assert!(!s.menu.contains(&s.ctx, &off_menu), "the Cayley rotation is off the menu");
    let off_menu = ([grip as i64, 0], off_menu);
    let answer = cuts::release_check(&s.ctx, &start, &off_menu, None, None).expect("no engine error");
    assert_eq!(text(&answer, "failing_status").as_deref(), Some("invalid"));
    assert_no_rim(&answer, "letter_refused");
    // A budget of zero exact evaluations leaves the admissible letter of record 3 uncertain.
    let answer = cuts::release_check(&s.ctx, &start, &s.record_letter(3), None, Some(0)).expect("no engine error");
    assert_eq!(text(&answer, "failing_status").as_deref(), Some("uncertain"));
    assert_no_rim(&answer, "uncertain_under_budget");
    assert_eq!(start.record(&s.ctx), before);
}

#[test]
fn release_check_refuses_a_cap_outside_the_model() {
    let s = setup();
    let start = s.after(1);
    let letter = s.record_letter(1);
    for cap in [600, -1] {
        let answer = cuts::release_check(&s.ctx, &start, &letter, Some(cap), None).expect("no engine error");
        assert_invalid(&answer, "cap", &[cap]);
        assert!(answer.get("rim_before").is_none(), "a refusal reads nothing");
    }
    // A named cap supplies delta-u as in the word check.
    let answer = cuts::release_check(&s.ctx, &start, &letter, Some(17), None).expect("no engine error");
    let word = observe::word_check(&s.ctx, &start, std::slice::from_ref(&letter), None, Some(17), None)
        .expect("no engine error");
    for key in ["cap", "u_before", "u_after", "delta_u"] {
        assert_eq!(answer.get(key), word.get(key), "{key}");
    }
    assert_eq!(int(&answer, "cap"), Some(17));
}

fn ints(value: &Value, key: &str) -> Vec<i64> {
    value.get(key).and_then(Value::as_array).expect(key).iter().map(|v| v.as_i64().expect("an integer")).collect()
}

fn answers(answer: &Value) -> &[Value] {
    answer.get("answers").and_then(Value::as_array).expect("answers")
}

/// A cover table that is not completed: its status and message, every meeting cap in the domain and no answers.
fn assert_no_answers(answer: &Value, status: &str, message: &str, by: Option<&str>) {
    assert_eq!(text(answer, "status").as_deref(), Some(status));
    assert_eq!(text(answer, "message").as_deref(), Some(message));
    assert_eq!(text(answer, "by").as_deref(), by);
    assert_eq!(ints(answer, "domain").len(), 80);
    assert!(answers(answer).is_empty(), "{message}: no answer about any meeting cap");
}

#[test]
fn covers_refuses_a_cap_outside_the_model_and_answers_no_blocked_or_closed_cap() {
    let s = setup();
    let mut state = s.after(3);
    let before = state.record(&s.ctx);
    for cap in [600, -1] {
        let answer = cuts::covers(&s.ctx, &mut state, cap, None).expect("no engine error");
        assert_invalid(&answer, "cap", &[cap]);
        assert!(answer.get("answers").is_none(), "a refusal reads nothing");
    }
    let grips: Vec<usize> = (0..POLES).collect();
    let statuses = state.survey(&s.ctx, &grips, None).expect("no engine error");
    let blocked = statuses.iter().position(|&status| status == Status::Blocked).expect("a blocked cap");
    let answer = cuts::covers(&s.ctx, &mut state, blocked as i64, None).expect("no engine error");
    assert_no_answers(&answer, "error", &format!("cap {blocked}: blocked"), None);
    assert_eq!(state.record(&s.ctx), before);
    // Every cap of the solved state is closed.
    let mut solved = State::new(Some(s.menu.clone()));
    let answer = cuts::covers(&s.ctx, &mut solved, 7, None).expect("no engine error");
    assert_no_answers(&answer, "error", "cap 7: closed (not misaligned)", None);
}

#[test]
fn covers_answers_every_meeting_cap_in_both_directions() {
    let (s, r) = (setup(), rims());
    let mut state = r.state.clone();
    let rim: Vec<&Value> = rows(&r.summary).iter().collect();
    let c = misaligned_cap(&r.summary);
    let answer = cuts::covers(&s.ctx, &mut state, c as i64, None).expect("no engine error");
    assert_eq!(text(&answer, "status").as_deref(), Some("completed"), "{:?}", text(&answer, "message"));
    assert_eq!((answer.get("message"), answer.get("by")), (Some(&Value::Null), Some(&Value::Null)));
    assert_eq!(text(&answer, "input_digest"), Some(state.digest(&s.ctx)));
    let parameters = answer.get("parameters").expect("parameters");
    assert_eq!((int(parameters, "cap"), int(parameters, "threshold")), (Some(c as i64), Some(10)));
    assert_eq!(text(parameters, "menu_identity"), Some(s.menu.identity.clone()));
    assert_eq!(text(parameters, "menu_order_digest"), Some(s.menu.order.clone()));
    // The domain is the 80 other caps meeting c, in cap-ID order, and the answers follow it with nothing added.
    let domain = ints(&answer, "domain");
    assert_eq!(domain.len(), 80);
    assert!(domain.windows(2).all(|w| w[0] < w[1]) && !domain.contains(&(c as i64)));
    let caps: Vec<i64> = answers(&answer).iter().map(|row| int(row, "cap").unwrap()).collect();
    assert_eq!(caps, domain);
    let covers_flag = |cover: &Value| {
        let counts = cover.get("counts").expect("counts");
        let n: Vec<i64> = ["inside", "outside", "aligned_inside", "aligned_outside"]
            .iter()
            .map(|key| int(counts, key).expect("a count"))
            .collect();
        n[0] >= 10 && n.iter().all(|&x| x == n[0])
    };
    let (mut blocked, mut answered, mut closed) = (0, 0, 0);
    let mut reverse = None;
    for row in answers(&answer) {
        let d = int(row, "cap").unwrap() as usize;
        let (d_covers_c, c_covers_d) = (row.get("d_covers_c").unwrap(), row.get("c_covers_d").unwrap());
        assert_eq!(d_covers_c.get("covers"), Some(&Value::Bool(covers_flag(d_covers_c))), "cap {d}");
        let is_blocked = text(rim[d], "status").as_deref() == Some("blocked");
        if !is_blocked {
            assert!(ints(d_covers_c, "straddlers").is_empty(), "cap {d}: only a blocked cap has straddlers");
        }
        // "c covers d" is not applicable at a blocked or closed d, and answered with counts otherwise.
        let reason = text(c_covers_d, "reason");
        if is_blocked {
            blocked += 1;
            assert_eq!(reason.as_deref(), Some("blocked"), "cap {d}");
        } else if int(rim[d], "N_c") == Some(0) {
            closed += 1;
            assert_eq!(reason.as_deref(), Some("closed"), "cap {d}");
        } else {
            answered += 1;
            assert_eq!(reason, None, "cap {d}");
            assert_eq!(c_covers_d.get("covers"), Some(&Value::Bool(covers_flag(c_covers_d))), "cap {d}");
            assert!(ints(c_covers_d, "straddlers").is_empty(), "cap {d}: c is not blocked");
            reverse.get_or_insert((d, c_covers_d.clone()));
        }
        if reason.is_some() {
            assert_eq!(text(c_covers_d, "status").as_deref(), Some("not_applicable"), "cap {d}");
        }
    }
    assert!(blocked > 0 && answered > 0 && closed > 0, "{blocked} blocked, {answered} answered, {closed} closed");
    // "c covers d" in c's table is "d covers c" in d's table: the same face of d, the same inside set of c.
    let (d, c_covers_d) = reverse.expect("an answered meeting cap");
    let table = cuts::covers(&s.ctx, &mut state, d as i64, None).expect("no engine error");
    let row = answers(&table).iter().find(|row| int(row, "cap") == Some(c as i64)).expect("c meets d");
    assert_eq!(row.get("d_covers_c"), Some(&c_covers_d));
    assert_eq!(state.record(&s.ctx), r.before);
}

#[test]
fn covers_is_cut_off_when_the_classification_budget_ends() {
    let (s, r) = (setup(), rims());
    let mut state = r.state.clone();
    let c = misaligned_cap(&r.summary);
    // KN7.4 and KN7.10: a budget of zero exact evaluations leaves the named cap uncertain, so the job makes no claim.
    let answer = cuts::covers(&s.ctx, &mut state, c as i64, Some(0)).expect("no engine error");
    let message = format!("cap {c}: the classification budget ends before the cap is classified");
    assert_no_answers(&answer, "cut_off", &message, Some("KN7:budget.kernel_cost"));
    assert_eq!(state.record(&s.ctx), r.before);
}

fn coverage(answer: &Value) -> &Value {
    answer.get("coverage").expect("coverage")
}

fn outcomes(answer: &Value) -> &[Value] {
    answer.get("outcomes").and_then(Value::as_array).expect("outcomes")
}

/// A repair list that tried no pair: its status, message and code, no rows, and the meeting caps it found.
fn assert_no_pairs(answer: &Value, status: &str, message: Option<&str>, by: Option<&str>, meeting: &[i64]) {
    assert_eq!(text(answer, "status").as_deref(), Some(status));
    assert_eq!(text(answer, "message").as_deref(), message);
    assert_eq!(text(answer, "by").as_deref(), by);
    assert_eq!(answer.get("rows"), Some(&Value::Null), "{status}: only a completed list has rows");
    assert!(outcomes(answer).is_empty(), "{status}: no pair is tried");
    assert_eq!(int(coverage(answer), "pairs_tried"), Some(0));
    assert!(ints(coverage(answer), "items_done").is_empty());
    assert_eq!(ints(coverage(answer), "meeting_caps"), meeting);
}

#[test]
fn repair_list_refuses_a_cap_outside_the_model_and_lists_nothing_at_a_blocked_closed_or_free_cap() {
    let s = setup();
    let mut state = s.after(3);
    let before = state.record(&s.ctx);
    for cap in [600, -1] {
        let answer = cuts::repair_list(&s.ctx, &state, cap, None, None, None).expect("no engine error");
        assert_invalid(&answer, "cap", &[cap]);
        assert!(answer.get("outcomes").is_none(), "a refusal reads nothing");
    }
    let grips: Vec<usize> = (0..POLES).collect();
    let statuses = state.survey(&s.ctx, &grips, None).expect("no engine error");
    let blocked = statuses.iter().position(|&status| status == Status::Blocked).expect("a blocked cap");
    let answer = cuts::repair_list(&s.ctx, &state, blocked as i64, None, None, None).expect("no engine error");
    assert_no_pairs(&answer, "error", Some(&format!("cap {blocked} is blocked or uncertain")), None, &[]);
    assert_eq!(state.record(&s.ctx), before);
    // Every cap of the solved state is closed, and free mode pins no menu order.
    let solved = State::new(Some(s.menu.clone()));
    let answer = cuts::repair_list(&s.ctx, &solved, 7, None, None, None).expect("no engine error");
    assert_no_pairs(&answer, "error", Some("cap 7 is closed (N_c = 0), not misaligned"), None, &[]);
    let answer = cuts::repair_list(&s.ctx, &State::new(None), 7, None, None, None).expect("no engine error");
    let message = "free mode pins no menu, so a repair list has no pinned order";
    assert_no_pairs(&answer, "error", Some(message), None, &[]);
    let parameters = answer.get("parameters").expect("parameters");
    assert_eq!(parameters.get("menu_identity"), Some(&Value::Null));
    assert_eq!(parameters.get("order_digest"), Some(&Value::Null));
}

/// A misaligned cap with at least two admissible, misaligned meeting caps (found through the state's rim summary and
/// the cover table's domain, which a classification budget of zero still lists), and those meeting caps in cap-ID
/// order.
fn repair_cap(s: &Setup, state: &mut State, summary: &Value) -> (usize, Vec<i64>) {
    let rim = rows(summary);
    let open = |c: usize| int(&rim[c], "N_c").is_some_and(|n| n > 0);
    for c in (0..POLES).filter(|&c| open(c)) {
        let table = cuts::covers(&s.ctx, state, c as i64, Some(0)).expect("no engine error");
        let meeting: Vec<i64> = ints(&table, "domain").into_iter().filter(|&d| open(d as usize)).collect();
        if meeting.len() >= 2 {
            return (c, meeting);
        }
    }
    panic!("no misaligned cap meets two others");
}

/// A state after letters, each admissible.
fn played(s: &Setup, state: &State, letters: &[(usize, usize)]) -> State {
    let mut next = state.clone();
    for &(grip, item) in letters {
        let outcome = next.apply(&s.ctx, &s.letter(grip, item).1, None, &[]).expect("no engine error");
        assert_eq!(outcome.status, Status::Admissible, "({grip}, {item})");
    }
    next
}

/// The change of N_d under each twist of the admissible cap d, read by the release check.
fn own_cut_changes(s: &Setup, state: &State, d: usize) -> Vec<i64> {
    (0..s.menu.items.len())
        .map(|k| {
            let answer = cuts::release_check(&s.ctx, state, &s.letter(d, k), None, None).expect("no engine error");
            int(&answer, "delta_N_c").expect("the letter of an admissible cap has delta N_c")
        })
        .collect()
}

/// The index of the lowest value, the smaller index on a tie.
fn lowest(values: &[i64]) -> usize {
    (0..values.len()).min_by_key(|&k| (values[k], k)).expect("values")
}

/// The state of both repair-list tests (after three records) with its record, the cap c that [`repair_cap`] finds,
/// c's admissible, misaligned meeting caps and c's complete repair list, computed once for both tests.
struct Repair {
    state: State,
    before: Value,
    c: usize,
    meeting: Vec<i64>,
    full: Value,
}

fn repair() -> &'static Repair {
    static REPAIR: OnceLock<Repair> = OnceLock::new();
    REPAIR.get_or_init(|| {
        let (s, r) = (setup(), rims());
        let mut state = r.state.clone();
        let (c, meeting) = repair_cap(s, &mut state, &r.summary);
        let full = cuts::repair_list(&s.ctx, &state, c as i64, None, None, None).expect("no engine error");
        Repair { state, before: r.before.clone(), c, meeting, full }
    })
}

#[test]
fn repair_list_tries_every_pair_in_pinned_order_and_each_delta_is_the_change_of_n() {
    let (s, r) = (setup(), repair());
    let (state, c, meeting, answer) = (&r.state, r.c, r.meeting.as_slice(), &r.full);
    assert_eq!(text(answer, "status").as_deref(), Some("completed"), "{:?}", text(answer, "message"));
    assert_eq!((answer.get("message"), answer.get("by")), (Some(&Value::Null), Some(&Value::Null)));
    assert_eq!(text(answer, "input_digest"), Some(state.digest(&s.ctx)));
    let parameters = answer.get("parameters").expect("parameters");
    assert_eq!(int(parameters, "cap"), Some(c as i64));
    assert_eq!(text(parameters, "menu_identity"), Some(s.menu.identity.clone()));
    assert_eq!(text(parameters, "order_digest"), Some(s.menu.order.clone()));
    assert_eq!(text(parameters, "tie_rule").as_deref(), Some("lowest value, then smaller pinned index"));
    assert_eq!(text(parameters, "contract_revision").as_deref(), Some(c600_jumble::CONTRACT_REVISION));
    // The meeting caps are the admissible, misaligned caps meeting c, and the items are c's twists but the identity.
    assert_eq!(ints(coverage(answer), "meeting_caps"), meeting);
    let twists = s.menu.for_cap(&s.ctx, c).expect("the menu's twists");
    let items: Vec<i64> = (0..twists.len()).filter(|&x| *twists[x].matrix != identity4()).map(|x| x as i64).collect();
    assert_eq!(ints(coverage(answer), "items_done"), items);
    // Every pair once, in pinned x order then cap d order; the rows are the pairs whose delta is negative.
    let pairs = outcomes(answer);
    assert_eq!(pairs.len(), items.len() * meeting.len());
    assert_eq!(int(coverage(answer), "pairs_tried"), Some(pairs.len() as i64));
    let (mut listed, mut drops, mut no_drop, mut d_closed) = (Vec::new(), Vec::new(), None, None);
    for (i, pair) in pairs.iter().enumerate() {
        let pair = pair.as_array().expect("an outcome is [x, d, delta, info]");
        let (x, d) = (pair[0].as_i64().unwrap(), pair[1].as_i64().unwrap());
        assert_eq!((x, d), (items[i / meeting.len()], meeting[i % meeting.len()]));
        let (x, d) = (x as usize, d as usize);
        match (pair[2].as_i64(), pair[3].as_array(), pair[3].as_str()) {
            (Some(delta), Some(info), None) => {
                let (y, z) = (info[0].as_i64().unwrap() as usize, info[1].as_i64().unwrap() as usize);
                if delta < 0 {
                    listed.push(Value::Array(
                        [x, d, y, z].map(|v| v as i64).into_iter().chain([delta]).map(Value::Int).collect(),
                    ));
                }
                drops.push((x, d, y, z, delta));
            }
            (None, None, Some("d_no_drop")) => {
                no_drop.get_or_insert((x, d));
            }
            (None, None, Some("d_blocked_or_closed")) => {
                d_closed.get_or_insert((x, d));
            }
            (None, None, Some("c_blocked_or_closed")) => {}
            other => panic!("pair ({x}, {d}): an outcome {other:?}"),
        }
    }
    assert_eq!(rows(answer), listed.as_slice());
    assert!(!drops.is_empty() && no_drop.is_some(), "the list has pairs with and without a drop of N_d");
    // J1's M2: each delta, the sum of the three own-cut changes, is the change of N over the word (c,x) (d,y) (c,z).
    for &(x, d, y, z, delta) in drops.iter().take(4) {
        let word = [s.letter(c, x), s.letter(d, y), s.letter(c, z)];
        let checked = observe::word_check(&s.ctx, state, &word, None, None, None).expect("no engine error");
        assert_eq!(checked.get("admissible"), Some(&Value::Bool(true)), "({x}, {d}, {y}, {z})");
        assert_eq!(int(&checked, "delta_N"), Some(delta), "({x}, {d}, {y}, {z})");
    }
    // y minimises N_d after x, and z minimises N_c after x and y, ties to the smaller pinned index; the identity is a
    // candidate, so y lowers N_d strictly. At a pair without a drop no twist of d lowers N_d after x.
    let (x, d, y, z, _) = drops[0];
    let after_x = played(s, state, &[(c, x)]);
    let changes = own_cut_changes(s, &after_x, d);
    assert_eq!((lowest(&changes), changes[y] < 0), (y, true), "({x}, {d})");
    let after_xy = played(s, &after_x, &[(d, y)]);
    assert_eq!(lowest(&own_cut_changes(s, &after_xy, c)), z, "({x}, {d}, {y})");
    let (x, d) = no_drop.unwrap();
    let after_x = played(s, state, &[(c, x)]);
    assert!(own_cut_changes(s, &after_x, d).iter().all(|&change| change >= 0), "({x}, {d})");
    if let Some((x, d)) = d_closed {
        let mut after_x = played(s, state, &[(c, x)]);
        let row = rim_row(s, &mut after_x, d);
        assert!(text(&row, "status").as_deref() == Some("blocked") || int(&row, "N_c") == Some(0), "({x}, {d})");
    }
    assert_eq!(state.record(&s.ctx), r.before);
}

#[test]
fn repair_list_stops_at_a_cancellation_the_pair_budget_or_the_classification_budget() {
    let (s, r) = (setup(), repair());
    let (state, c, meeting, full) = (&r.state, r.c, r.meeting.as_slice(), &r.full);
    let run = |max_pairs: Option<u64>, cancel_after: Option<u64>, eval_budget: Option<u64>| {
        cuts::repair_list(&s.ctx, state, c as i64, max_pairs, cancel_after, eval_budget).expect("no engine error")
    };
    let items = ints(coverage(full), "items_done");
    let k = meeting.len();
    // A budget of no pairs and a cancellation at the first check try nothing (KN7.10 for the budget).
    assert_no_pairs(&run(Some(0), None, None), "cut_off", None, Some("KN7:budget.kernel_cost"), meeting);
    assert_no_pairs(&run(None, Some(0), None), "cancelled", None, None, meeting);
    // The first item and one more pair, and a cancellation at the check before the second item: each stopped list
    // keeps the complete list's first outcomes as coverage and has no rows.
    let stopped = [
        (run(Some(k as u64 + 1), None, None), "cut_off", Some("KN7:budget.kernel_cost"), k + 1),
        (run(None, Some(k as u64), None), "cancelled", None, k),
    ];
    for (answer, status, by, pairs) in stopped {
        assert_eq!(text(&answer, "status").as_deref(), Some(status));
        assert_eq!(text(&answer, "by").as_deref(), by);
        assert_eq!(answer.get("message"), Some(&Value::Null));
        assert_eq!(answer.get("rows"), Some(&Value::Null), "{status}: only a completed list has rows");
        assert_eq!(outcomes(&answer), &outcomes(full)[..pairs]);
        assert_eq!(int(coverage(&answer), "pairs_tried"), Some(pairs as i64));
        assert_eq!(ints(coverage(&answer), "items_done"), items[..1]);
        assert_eq!(ints(coverage(&answer), "meeting_caps"), meeting);
    }
    // KN7.4 and KN7.10: a budget of zero exact evaluations leaves c uncertain, so the job makes no claim.
    let message = format!("cap {c}: the classification budget ends before the cap is classified");
    assert_no_pairs(&run(None, None, Some(0)), "cut_off", Some(&message), Some("KN7:budget.kernel_cost"), &[]);
    assert_eq!(state.record(&s.ctx), r.before);
}

// ----------------------------------------------------------------------------- V1-04 tree-distance experiment

mod exact_tree {
    use c600_jumble::q5::{Mat4, Vec4, Q5};
    use num_bigint::BigInt;
    use num_traits::ToPrimitive;

    const BITS: u32 = 48;
    const MASK: u64 = (1u64 << BITS) - 1;

    /// Element x + y*phi in Z[phi] / 2^BITS.
    type R = (u64, u64);
    type Mat2 = [[R; 2]; 2];

    fn r_add(u: R, v: R) -> R {
        ((u.0.wrapping_add(v.0)) & MASK, (u.1.wrapping_add(v.1)) & MASK)
    }

    fn r_sub(u: R, v: R) -> R {
        ((u.0.wrapping_sub(v.0)) & MASK, (u.1.wrapping_sub(v.1)) & MASK)
    }

    fn r_mul(u: R, v: R) -> R {
        let (x1, y1, x2, y2) = (u.0 as u128, u.1 as u128, v.0 as u128, v.1 as u128);
        let m = MASK as u128;
        let x = (x1 * x2 + y1 * y2) & m;
        let y = (x1 * y2 + y1 * x2 + y1 * y2) & m;
        (x as u64, y as u64)
    }

    fn r_is_unit(u: R) -> bool {
        ((u.0 | u.1) & 1) == 1
    }

    fn r_v2(u: R) -> u32 {
        (u.0 | u.1).trailing_zeros().min(BITS)
    }

    fn inv_odd(n: u64) -> u64 {
        assert_eq!(n & 1, 1, "expected odd integer");
        let n = n as u128;
        let mut inv: u128 = 1;
        for _ in 0..6 {
            inv = inv.wrapping_mul(2u128.wrapping_sub(n.wrapping_mul(inv)));
        }
        (inv as u64) & MASK
    }

    fn r_inv(u: R) -> R {
        assert!(r_is_unit(u), "expected unit in Z[phi]/2^k");
        let (x, y) = (u.0 as u128, u.1 as u128);
        let m = MASK as u128;
        let norm = (x * x + x * y).wrapping_sub(y * y) & m;
        let ni = inv_odd(norm as u64);
        let conj = ((u.0.wrapping_add(u.1)) & MASK, (0u64.wrapping_sub(u.1)) & MASK);
        r_mul(conj, (ni, 0))
    }

    fn mat2_mul(a: &Mat2, b: &Mat2) -> Mat2 {
        [
            [
                r_add(r_mul(a[0][0], b[0][0]), r_mul(a[0][1], b[1][0])),
                r_add(r_mul(a[0][0], b[0][1]), r_mul(a[0][1], b[1][1])),
            ],
            [
                r_add(r_mul(a[1][0], b[0][0]), r_mul(a[1][1], b[1][0])),
                r_add(r_mul(a[1][0], b[0][1]), r_mul(a[1][1], b[1][1])),
            ],
        ]
    }

    fn big_mod(n: &BigInt) -> u64 {
        let m = BigInt::from(1u64 << BITS);
        let r = ((n % &m) + &m) % &m;
        r.to_u64().expect("fits in u64")
    }

    fn q5_v2(x: &Q5) -> Option<i64> {
        if x.is_zero() {
            return None;
        }
        let u = x.a() - x.b();
        let t = x.b() * BigInt::from(2);
        let low = [u.trailing_zeros(), t.trailing_zeros()].into_iter().flatten().min()? as i64;
        let den = x.d().trailing_zeros()? as i64;
        Some(low - den)
    }

    /// One vertex along the Bruhat-Tits geodesic from v0 in PGL_2(Q_4): a canonical point of P^1(Z_4 / 2^k Z_4).
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub enum Step {
        /// [1 : c] with c in Z_4 / 2^k Z_4.
        Finite(u64, u64),
        /// [c : 1] with c in 2 Z_4 / 2^k Z_4.
        Inf(u64, u64),
    }

    /// Independent exact splitting Psi: O tensor Z_4 -> M_2(Z_4 / 2^BITS) and exact quaternion factorization.
    pub struct Splitting {
        basis: [Mat2; 4],
        p: Mat2,
        pinv2: Mat2,
        em: [[[[i8; 4]; 4]; 4]; 4],
    }

    fn iqmul(p: [i64; 4], r: [i64; 4]) -> [i64; 4] {
        [
            p[0] * r[0] - p[1] * r[1] - p[2] * r[2] - p[3] * r[3],
            p[0] * r[1] + p[1] * r[0] + p[2] * r[3] - p[3] * r[2],
            p[0] * r[2] - p[1] * r[3] + p[2] * r[0] + p[3] * r[1],
            p[0] * r[3] + p[1] * r[2] - p[2] * r[1] + p[3] * r[0],
        ]
    }

    fn qmul(p: &Vec4, r: &Vec4) -> Vec4 {
        let m = |i: usize, j: usize| p[i].mul(&r[j]);
        [
            m(0, 0).sub(&m(1, 1)).sub(&m(2, 2)).sub(&m(3, 3)),
            m(0, 1).add(&m(1, 0)).add(&m(2, 3)).sub(&m(3, 2)),
            m(0, 2).sub(&m(1, 3)).add(&m(2, 0)).add(&m(3, 1)),
            m(0, 3).add(&m(1, 2)).sub(&m(2, 1)).add(&m(3, 0)),
        ]
    }

    fn qconj(p: &Vec4) -> Vec4 {
        [p[0].clone(), p[1].neg(), p[2].neg(), p[3].neg()]
    }

    impl Splitting {
        pub fn build() -> Splitting {
            let b: R = (2, 1);
            let mut a: R = (1, 1);
            for m in 2..(BITS - 1) {
                let res = r_add(r_add(r_mul(a, a), r_mul(b, b)), (1, 0));
                let shift = m + 1;
                let low_mask = (1u64 << shift) - 1;
                assert_eq!(res.0 & low_mask, 0);
                assert_eq!(res.1 & low_mask, 0);
                let q = ((res.0 >> shift) & 1, (res.1 >> shift) & 1);
                let c = r_mul(r_inv(a), q);
                let c = (c.0 & 1, c.1 & 1);
                a = r_add(a, ((c.0 << m) & MASK, (c.1 << m) & MASK));
            }
            assert_eq!(r_add(r_add(r_mul(a, a), r_mul(b, b)), (1, 0)), (0, 0));
            let zero = (0, 0);
            let one = (1, 0);
            let neg_one = (MASK, 0);
            let m1: Mat2 = [[one, zero], [zero, one]];
            let mi: Mat2 = [[a, b], [b, r_sub(zero, a)]];
            let mj: Mat2 = [[zero, neg_one], [one, zero]];
            let mk = mat2_mul(&mi, &mj);
            let p: Mat2 = [[one, zero], [one, (2, 0)]];
            let pinv2: Mat2 = [[(2, 0), zero], [neg_one, one]];
            // Verify algebra relations: i^2 = j^2 = -1, ij = -ji = k.
            let neg_i: Mat2 = [[neg_one, zero], [zero, neg_one]];
            assert_eq!(mat2_mul(&mi, &mi), neg_i);
            assert_eq!(mat2_mul(&mj, &mj), neg_i);
            assert_eq!(mat2_mul(&mk, &mk), neg_i);
            assert_eq!(mat2_mul(&mj, &mi), [[r_sub(zero, mk[0][0]), r_sub(zero, mk[0][1])], [r_sub(zero, mk[1][0]), r_sub(zero, mk[1][1])]]);

            let e = |i: usize| -> [i64; 4] { std::array::from_fn(|k| (k == i) as i64) };
            let mut em = [[[[0i8; 4]; 4]; 4]; 4];
            for (i, row) in em.iter_mut().enumerate() {
                for (j, m) in row.iter_mut().enumerate() {
                    let v = e(j);
                    let conj = [v[0], -v[1], -v[2], -v[3]];
                    for b_idx in 0..4 {
                        let col = iqmul(iqmul(e(i), e(b_idx)), conj);
                        for a_idx in 0..4 {
                            m[a_idx][b_idx] = col[a_idx] as i8;
                        }
                    }
                }
            }
            let s = Splitting { basis: [m1, mi, mj, mk], p, pinv2, em };
            s.verify_icosian_order();
            s
        }

        /// Verifies that Psi maps every unit icosian into GL_2(Z_4 / 2^BITS) (distance 0, empty path).
        fn verify_icosian_order(&self) {
            let z = Q5::zero();
            let mut units: Vec<Vec4> = Vec::new();
            for i in 0..4 {
                for sign in [1, -1] {
                    let mut v = [z.clone(), z.clone(), z.clone(), z.clone()];
                    v[i] = Q5::int(sign);
                    units.push(v);
                }
            }
            for mask in 0..16 {
                let h = |k: usize| Q5::of(if mask >> k & 1 == 1 { -1 } else { 1 }, 0, 2);
                units.push([h(0), h(1), h(2), h(3)]);
            }
            let (a, b, c) = (Q5::of(1, 1, 4), Q5::of(1, 0, 2), Q5::of(-1, 1, 4));
            for p0 in 0..4 {
                for p1 in 0..4 {
                    for p2 in 0..4 {
                        for p3 in 0..4 {
                            let p = [p0, p1, p2, p3];
                            if !(0..4).all(|x| p.contains(&x)) {
                                continue;
                            }
                            let inv = (0..4).flat_map(|x| (x + 1..4).map(move |y| (x, y))).filter(|&(x, y)| p[x] > p[y]).count();
                            if inv % 2 != 0 {
                                continue;
                            }
                            for signs in 0..8 {
                                let s = |k: usize, v: &Q5| if signs >> k & 1 == 1 { v.neg() } else { v.clone() };
                                let base = [s(0, &a), s(1, &b), s(2, &c), z.clone()];
                                units.push([base[p[0]].clone(), base[p[1]].clone(), base[p[2]].clone(), base[p[3]].clone()]);
                            }
                        }
                    }
                }
            }
            assert_eq!(units.len(), 120);
            for u in &units {
                assert!(self.path(u).is_empty(), "every unit icosian must fix v0");
            }
        }

        /// Extracts exact quaternion factors (l, r) with M x proportional to l x conj(r).
        pub fn factors(&self, m: &Mat4) -> (Vec4, Vec4) {
            let quarter = Q5::of(1, 0, 4);
            let mut a: [[Q5; 4]; 4] = std::array::from_fn(|_| std::array::from_fn(|_| Q5::zero()));
            for (i, row) in a.iter_mut().enumerate() {
                for (j, cell) in row.iter_mut().enumerate() {
                    let mut s = Q5::zero();
                    for (r, mrow) in m.iter().enumerate() {
                        for (c, x) in mrow.iter().enumerate() {
                            match self.em[i][j][r][c] {
                                1 => s = s.add(x),
                                -1 => s = s.sub(x),
                                _ => {}
                            }
                        }
                    }
                    *cell = s.mul(&quarter);
                }
            }
            let j = (0..4).find(|&j| (0..4).any(|i| !a[i][j].is_zero())).expect("nonzero factor matrix");
            let i = (0..4).find(|&i| (0..4).any(|j| !a[i][j].is_zero())).expect("nonzero factor matrix");
            let l: Vec4 = std::array::from_fn(|k| a[k][j].clone());
            let r: Vec4 = std::array::from_fn(|k| a[i][k].clone());
            let rc = qconj(&r);
            let mut ratio: Option<Q5> = None;
            for b in 0..4 {
                let eb: Vec4 = std::array::from_fn(|k| if k == b { Q5::one() } else { Q5::zero() });
                let y = qmul(&qmul(&l, &eb), &rc);
                for (row, yv) in m.iter().zip(&y) {
                    let mv = &row[b];
                    if mv.is_zero() {
                        assert!(yv.is_zero(), "factor check failed");
                        continue;
                    }
                    let q = yv.div(mv).expect("nonzero");
                    match &ratio {
                        None => ratio = Some(q),
                        Some(r0) => assert_eq!(*r0, q, "factor check failed"),
                    }
                }
            }
            assert!(ratio.is_some_and(|r0| !r0.is_zero()));
            (l, r)
        }

        /// Exact Bruhat-Tits geodesic from v0 to q*v0 via the local M_2(Z_4) splitting.
        pub fn path(&self, q: &Vec4) -> Vec<Step> {
            let min_v = q.iter().filter_map(q5_v2).min().expect("nonzero quaternion");
            let mut coords: [R; 4] = [(0, 0); 4];
            for (k, x) in q.iter().enumerate() {
                if x.is_zero() {
                    continue;
                }
                let u = x.a() - x.b();
                let t = x.b() * BigInt::from(2);
                let vd = x.d().trailing_zeros().expect("nonzero denom") as i64;
                let d_odd = x.d() >> (vd as usize);
                let d_inv = inv_odd(big_mod(&d_odd));
                let shift = -min_v - vd;
                let (ux, tx) = if shift >= 0 {
                    let s = shift as u32;
                    if s >= BITS {
                        (0, 0)
                    } else {
                        ((big_mod(&u) << s) & MASK, (big_mod(&t) << s) & MASK)
                    }
                } else {
                    let s = (-shift) as usize;
                    assert_eq!(&u & ((BigInt::from(1) << s) - 1), BigInt::from(0));
                    assert_eq!(&t & ((BigInt::from(1) << s) - 1), BigInt::from(0));
                    (big_mod(&(u >> s)), big_mod(&(t >> s)))
                };
                coords[k] = r_mul((ux, tx), (d_inv, 0));
            }
            let mut psi: Mat2 = [[(0, 0); 2]; 2];
            for k in 0..4 {
                for r in 0..2 {
                    for c in 0..2 {
                        psi[r][c] = r_add(psi[r][c], r_mul(coords[k], self.basis[k][r][c]));
                    }
                }
            }
            // raw = 2 * P^{-1} * psi(2^{-min_v} q) * P
            let raw = mat2_mul(&self.pinv2, &mat2_mul(&psi, &self.p));
            let content = raw.iter().flatten().map(|&e| r_v2(e)).min().expect("4 entries");
            assert!(content <= 4, "unexpected 2-adic content {content}");
            let mat: Mat2 = std::array::from_fn(|r| {
                std::array::from_fn(|c| (raw[r][c].0 >> content, raw[r][c].1 >> content))
            });
            let det = r_sub(r_mul(mat[0][0], mat[1][1]), r_mul(mat[0][1], mat[1][0]));
            let d = r_v2(det);
            let avail = BITS - content;
            assert!(d + 2 < avail, "height {d} exceeds local splitting precision {avail}");
            if d == 0 {
                return Vec::new();
            }
            let col_step = |u: R, v: R, depth: u32| -> Vec<Step> {
                if r_is_unit(u) {
                    let ratio = r_mul(v, r_inv(u));
                    (1..=depth)
                        .map(|k| {
                            let m = (1u64 << k) - 1;
                            Step::Finite(ratio.0 & m, ratio.1 & m)
                        })
                        .collect()
                } else {
                    assert!(r_is_unit(v), "column is not primitive");
                    let ratio = r_mul(u, r_inv(v));
                    (1..=depth)
                        .map(|k| {
                            let m = (1u64 << k) - 1;
                            Step::Inf(ratio.0 & m, ratio.1 & m)
                        })
                        .collect()
                }
            };
            let c0_prim = r_is_unit(mat[0][0]) || r_is_unit(mat[1][0]);
            let c1_prim = r_is_unit(mat[0][1]) || r_is_unit(mat[1][1]);
            assert!(c0_prim || c1_prim, "primitive matrix must have a primitive column");
            let path = if c0_prim {
                col_step(mat[0][0], mat[1][0], d)
            } else {
                col_step(mat[0][1], mat[1][1], d)
            };
            if c0_prim && c1_prim {
                assert_eq!(path, col_step(mat[0][1], mat[1][1], d), "both primitive columns must agree mod 2^d");
            }
            path
        }

        pub fn lca_depth(a: &[Step], b: &[Step]) -> i64 {
            a.iter().zip(b).take_while(|(x, y)| x == y).count() as i64
        }

        pub fn distance(a: &[Step], b: &[Step]) -> i64 {
            (a.len() + b.len()) as i64 - 2 * Self::lca_depth(a, b)
        }
    }
}

#[test]
fn first_branch_and_height_do_not_identify_parent() {
    use c600_jumble::q5::{matmul, transpose, Mat4};

    // Python-compatible MT19937 matching research/jumbling/theory/restore.py::scramble
    // (rng.randrange(600), rng.random() consuming two 32-bit draws, rng.choice(J)).
    struct PyMt19937 {
        mt: [u32; 624],
        index: usize,
    }
    impl PyMt19937 {
        fn new(seed: u32) -> Self {
            let mut mt = [0u32; 624];
            mt[0] = 19650218u32;
            for i in 1..624 {
                mt[i] = 1812433253u32
                    .wrapping_mul(mt[i - 1] ^ (mt[i - 1] >> 30))
                    .wrapping_add(i as u32);
            }
            let key = [seed];
            let mut i = 1usize;
            let mut j = 0usize;
            for _ in 0..624usize.max(key.len()) {
                mt[i] = (mt[i] ^ ((mt[i - 1] ^ (mt[i - 1] >> 30)).wrapping_mul(1664525u32)))
                    .wrapping_add(key[j])
                    .wrapping_add(j as u32);
                i += 1;
                j += 1;
                if i >= 624 {
                    mt[0] = mt[623];
                    i = 1;
                }
                if j >= key.len() {
                    j = 0;
                }
            }
            for _ in 0..623 {
                mt[i] = (mt[i] ^ ((mt[i - 1] ^ (mt[i - 1] >> 30)).wrapping_mul(1566083941u32)))
                    .wrapping_sub(i as u32);
                i += 1;
                if i >= 624 {
                    mt[0] = mt[623];
                    i = 1;
                }
            }
            mt[0] = 0x8000_0000;
            PyMt19937 { mt, index: 624 }
        }
        fn next_u32(&mut self) -> u32 {
            if self.index >= 624 {
                const MAG01: [u32; 2] = [0, 0x9908_b0df];
                for kk in 0..227 {
                    let y = (self.mt[kk] & 0x8000_0000) | (self.mt[kk + 1] & 0x7fff_ffff);
                    self.mt[kk] = self.mt[kk + 397] ^ (y >> 1) ^ MAG01[(y & 1) as usize];
                }
                for kk in 227..623 {
                    let y = (self.mt[kk] & 0x8000_0000) | (self.mt[kk + 1] & 0x7fff_ffff);
                    self.mt[kk] = self.mt[kk - 227] ^ (y >> 1) ^ MAG01[(y & 1) as usize];
                }
                let y = (self.mt[623] & 0x8000_0000) | (self.mt[0] & 0x7fff_ffff);
                self.mt[623] = self.mt[396] ^ (y >> 1) ^ MAG01[(y & 1) as usize];
                self.index = 0;
            }
            let mut y = self.mt[self.index];
            self.index += 1;
            y ^= y >> 11;
            y ^= (y << 7) & 0x9d2c_5680;
            y ^= (y << 15) & 0xefc6_0000;
            y ^= y >> 18;
            y
        }
        fn randbelow(&mut self, n: u32) -> usize {
            let k = 32 - n.leading_zeros();
            loop {
                let r = self.next_u32() >> (32 - k);
                if r < n {
                    return r as usize;
                }
            }
        }
        fn next_census_pair(&mut self, jumble_items: &[usize]) -> (usize, usize) {
            let c = self.randbelow(POLES as u32);
            // rng.random() consumes two 32-bit draws before rng.choice(J).
            let _ = self.next_u32();
            let _ = self.next_u32();
            let idx = self.randbelow(jumble_items.len() as u32);
            (c, jumble_items[idx])
        }
    }

    let s = setup();
    let tables = observe::tables(&s.ctx).expect("observation tables");
    let split = exact_tree::Splitting::build();

    // Helper: check every pair in `poses` on both left and right trees against tree_facts, tree_distances,
    // and the independent splitting path oracle. Returns (pairs_checked, direction_disagreements).
    let check_all_pairs = |label: &str, poses: &[Mat4]| -> (usize, usize) {
        let mut facts = Vec::with_capacity(poses.len());
        let mut paths_l = Vec::with_capacity(poses.len());
        let mut paths_r = Vec::with_capacity(poses.len());
        for m in poses {
            let (dl, dr, bl, br) = tables.tree_facts(m).expect("tree_facts");
            let (tdl, tdr) = tables.tree_distances(m).expect("tree_distances");
            assert_eq!((tdl, tdr), (dl, dr), "{label}: tree_distances disagrees with tree_facts on single pose");
            let (l, r) = split.factors(m);
            let pl = split.path(&l);
            let pr = split.path(&r);
            assert_eq!(pl.len() as i64, dl, "{label}: independent left height disagrees");
            assert_eq!(pr.len() as i64, dr, "{label}: independent right height disagrees");
            facts.push((dl, dr, bl, br));
            paths_l.push(pl);
            paths_r.push(pr);
        }
        let mut pairs = 0usize;
        let mut wrong_dir_diffs = 0usize;
        for i in 0..poses.len() {
            let ti = transpose(&poses[i]);
            for j in i..poses.len() {
                let rel = matmul(&ti, &poses[j]);
                let (dl_ij, dr_ij, _, _) = tables.tree_facts(&rel).expect("tree_facts(M_i^T M_j)");
                let (tdl_ij, tdr_ij) = tables.tree_distances(&rel).expect("tree_distances(M_i^T M_j)");
                assert_eq!(
                    (tdl_ij, tdr_ij),
                    (dl_ij, dr_ij),
                    "{label}: tree_distances disagrees with tree_facts for pair ({i}, {j})"
                );
                let exact_dl = exact_tree::Splitting::distance(&paths_l[i], &paths_l[j]);
                let exact_dr = exact_tree::Splitting::distance(&paths_r[i], &paths_r[j]);
                assert_eq!(dl_ij, exact_dl, "{label}: left distance disagrees for pair ({i}, {j})");
                assert_eq!(dr_ij, exact_dr, "{label}: right distance disagrees for pair ({i}, {j})");

                let (hi_l, hi_r, _, _) = facts[i];
                let (hj_l, hj_r, _, _) = facts[j];
                assert_eq!((hi_l + hj_l - dl_ij) % 2, 0, "{label}: left parity for ({i}, {j})");
                assert_eq!((hi_r + hj_r - dr_ij) % 2, 0, "{label}: right parity for ({i}, {j})");
                let lca_l = (hi_l + hj_l - dl_ij) / 2;
                let lca_r = (hi_r + hj_r - dr_ij) / 2;
                assert_eq!(lca_l, exact_tree::Splitting::lca_depth(&paths_l[i], &paths_l[j]), "{label}: left LCA ({i}, {j})");
                assert_eq!(lca_r, exact_tree::Splitting::lca_depth(&paths_r[i], &paths_r[j]), "{label}: right LCA ({i}, {j})");

                // Check wrong direction M_i * M_j^T on a sample to prove factor direction matters.
                if i < j && j < 20 {
                    let wrong = matmul(&poses[i], &transpose(&poses[j]));
                    let (wdl, wdr) = tables.tree_distances(&wrong).expect("tree_distances(M_i M_j^T)");
                    if wdl != exact_dl || wdr != exact_dr {
                        wrong_dir_diffs += 1;
                    }
                }
                pairs += 1;
            }
        }
        (pairs, wrong_dir_diffs)
    };

    // 1. Short witnessed word with equal first branch and different deeper ancestry, plus identity, revisit,
    //    coincident vertices (distinct poses on the same tree vertex), missing intermediate vertex, and a refused step.
    //    Use I_a menu at cap 0: pick two non-retained items producing distinct height-2 vertices on the SAME first branch,
    //    plus a retained item k != I to create coincident vertices (M and M*k on the same left vertex).
    let cap0 = s.menu.for_cap(&s.ctx, 0).expect("cap 0 twists");
    let retained_item = (1..cap0.len()).find(|&i| cap0[i].kidx.is_some() && *cap0[i].matrix != identity4()).expect("retained");
    let jumble_items: Vec<usize> = (0..cap0.len()).filter(|&i| cap0[i].kidx.is_none()).collect();
    let j1 = jumble_items[0];
    let (dl1, _, bl1, _) = tables.tree_facts(&cap0[j1].matrix).unwrap();
    assert_eq!(dl1, 2);
    // Find a second jumble item at cap 0 with the SAME first branch and height 2, but distance 2 from j1 (not 0).
    let j2 = *jumble_items
        .iter()
        .find(|&&k| {
            let (dlk, _, blk, _) = tables.tree_facts(&cap0[k].matrix).unwrap();
            let (d12, _, _, _) = tables.tree_facts(&matmul(&transpose(&cap0[j1].matrix), &cap0[k].matrix)).unwrap();
            dlk == 2 && blk == bl1 && d12 == 2
        })
        .expect("two distinct height-2 vertices on the same first branch");
    // Find the inverse of j1 in cap 0's menu (for revisit).
    let j1_inv = (0..cap0.len())
        .find(|&k| matmul(&cap0[k].matrix, &cap0[j1].matrix) == identity4())
        .expect("inverse of j1 in I_a");
    let j2_inv = (0..cap0.len())
        .find(|&k| matmul(&cap0[k].matrix, &cap0[j2].matrix) == identity4())
        .expect("inverse of j2 in I_a");

    // Pick a piece inside cap 0 and walk a short witnessed word:
    //   (0, j1) -> height 2, branch bl1, vertex u1
    //   (0, j1_inv) -> revisit identity (height 0)
    //   (0, j2) -> height 2, branch bl1, vertex u2 != u1 (same first branch & height, LCA at missing depth 1!)
    //   (0, j2_inv) -> revisit identity
    //   (0, retained_item) -> height 0, distinct lattice pose k != I (coincident with I at v0)
    //   (0, j1) -> pose g1*k: distinct matrix from g1, SAME left vertex u1 (coincident off-lattice vertex!)
    let mut state = State::new(Some(s.menu.clone()));
    let piece0 = (0..c600_jumble::model::NP)
        .find(|&p| s.ctx.model.in_sig(p, 0))
        .expect("a piece in cap 0");
    let short_word = [(0, j1), (0, j1_inv), (0, j2), (0, j2_inv), (0, retained_item), (0, j1)];
    let mut short_poses: Vec<Mat4> = vec![identity4()];
    for &(cap, item) in &short_word {
        let out = state.apply(&s.ctx, &s.letter(cap, item).1, None, &[]).expect("no engine error");
        assert_eq!(out.status, Status::Admissible);
        let m = state.pose_matrix(&s.ctx, state.pose_ids()[piece0]).clone();
        short_poses.push(m);
    }
    // Verify the exact witness properties on this 6-twist word:
    // - Revisits: poses[0] == poses[2] == poses[4] == I
    assert_eq!(short_poses[0], short_poses[2]);
    assert_eq!(short_poses[0], short_poses[4]);
    // - Coincident vertices at v0: poses[0] != poses[5], both at height 0 (distance 0)
    assert_ne!(short_poses[0], short_poses[5]);
    assert_eq!(tables.tree_facts(&matmul(&transpose(&short_poses[0]), &short_poses[5])).unwrap().0, 0);
    // - Coincident off-lattice vertices at u1: poses[1] != poses[6], both at height 2, distance 0!
    assert_ne!(short_poses[1], short_poses[6]);
    assert_eq!(tables.tree_facts(&matmul(&transpose(&short_poses[1]), &short_poses[6])).unwrap().0, 0);
    // - Same first branch & height 2, different vertices (LCA at missing depth 1): poses[1] vs poses[3]
    let f1 = tables.tree_facts(&short_poses[1]).unwrap();
    let f3 = tables.tree_facts(&short_poses[3]).unwrap();
    assert_eq!((f1.0, f1.2), (2, bl1));
    assert_eq!((f3.0, f3.2), (2, bl1));
    assert_eq!(tables.tree_facts(&matmul(&transpose(&short_poses[1]), &short_poses[3])).unwrap().0, 2);

    let (mut total_pairs, mut total_wrong_dir) = check_all_pairs("short_word", &short_poses);

    // 1b. V1B-08: short one-piece witness with genuinely different deeper ancestry below the last step:
    //     3-twist word [g1, g1^T, g2] on cap 0 (exact Cayley rotations fixing n_0, all admissible from solved)
    //     moving ONE named piece `piece0` to two poses of equal height h >= 3 sharing the same first branch with
    //     independent paths satisfying 1 <= LCA < h - 1.
    //     Construct Z[phi] parameters near a 2-adic root of 1 + a^2 + b^2 = 0 (mod 2^6), which splits the
    //     quaternion algebra at 2 and reaches heights h >= 4 on cap 0 directly.
    let (deep_twists, deep_poses, deep_h, deep_lca) = {
        use c600_jumble::twist::cayley_matrix;
        let n0 = &s.ctx.model.poles[0];
        let q5_zphi = |x: i64, y: i64| Q5::of(2 * x + y, y, 2); // x + y*phi
        // Hensel-lift a in Z[phi] with 1 + a^2 + (2 + phi)^2 = 0 (mod 2^6):
        // a_0 = 1 + phi, then lift bit-by-bit in Z[phi] / 2^6.
        let mut ax = 1i64;
        let mut ay = 1i64;
        let (bx, by) = (2i64, 1i64);
        for m in 2..6u32 {
            // Compute (ax + ay*phi)^2 + (bx + by*phi)^2 + 1 in Z[phi]:
            // (u + v*phi)^2 = (u^2 + v^2) + (2uv + v^2)*phi
            let rx = ax * ax + ay * ay + bx * bx + by * by + 1;
            let ry = 2 * ax * ay + ay * ay + 2 * bx * by + by * by;
            let bit = 1i64 << (m + 1);
            let qx = (rx / bit) & 1;
            let qy = (ry / bit) & 1;
            // In F_4 = Z[phi]/2, a = 1 + phi has inverse phi (since (1+phi)*phi = phi + 1 + phi = 1 mod 2).
            // c = phi * (qx + qy*phi) = qy + (qx + qy)*phi (mod 2).
            let cx = qy & 1;
            let cy = (qx ^ qy) & 1;
            ax += cx << m;
            ay += cy << m;
        }
        let mut cands: Vec<(Twist, i64, i64)> = Vec::new();
        for &(dax, day) in &[(0i64, 0i64), (4, 0), (0, 4), (4, 4), (8, 0), (0, 8), (8, 8)] {
            for &(cx, cy) in &[(0i64, 0i64), (2, 0), (0, 2), (2, 2), (4, 0), (0, 4), (4, 4), (4, 2)] {
                let omega = [q5_zphi(ax + dax, ay + day), q5_zphi(bx, by), q5_zphi(cx, cy)];
                let m = cayley_matrix(n0, &omega, &s.ctx.model.nn);
                let (dl, _, bl, _) = tables.tree_facts(&m).unwrap();
                if dl >= 3 {
                    let tw = Twist::new(&s.ctx, 0, m).expect("valid cap-0 Cayley twist");
                    cands.push((tw, dl, bl));
                }
            }
        }
        let mut found = None;
        'pair: for i in 0..cands.len() {
            let (ref tw1, h1, b1) = cands[i];
            for (tw2, h2, b2) in &cands[i + 1..] {
                if *h2 != h1 || *b2 != b1 {
                    continue;
                }
                let (d12, _) = tables.tree_distances(&matmul(&transpose(&tw1.matrix), &tw2.matrix)).unwrap();
                let lca = (h1 + *h2 - d12) / 2;
                if lca >= 1 && lca < h1 - 1 {
                    let tw1_inv = Twist::new(&s.ctx, 0, transpose(&tw1.matrix)).expect("inverse cap-0 twist");
                    found = Some((vec![tw1.clone(), tw1_inv, tw2.clone()], h1, lca));
                    break 'pair;
                }
            }
        }
        let (twists, h, lca) = found.unwrap_or_else(|| {
            panic!(
                "no 3-twist cap-0 witness found; cands={} heights={:?}",
                cands.len(),
                cands.iter().map(|(_, h, b)| (*h, *b)).collect::<Vec<_>>()
            )
        });
        let mut st = State::new(None);
        let mut poses = vec![identity4()];
        for tw in &twists {
            let out = st.apply(&s.ctx, tw, None, &[]).expect("engine");
            assert_eq!(out.status, Status::Admissible);
            poses.push(st.pose_matrix(&s.ctx, st.pose_ids()[piece0]).clone());
        }
        (twists, poses, h, lca)
    };
    assert_eq!(deep_twists.len(), 3);
    assert_eq!(deep_poses[0], deep_poses[2], "middle step returns piece0 to solved");
    let w1_path = split.path(&split.factors(&deep_poses[1]).0);
    let w2_path = split.path(&split.factors(&deep_poses[3]).0);
    assert_eq!(w1_path.len() as i64, deep_h);
    assert_eq!(w2_path.len() as i64, deep_h);
    assert_eq!(w1_path[0], w2_path[0], "w1 and w2 share the same first branch");
    let lca_w1_w2 = exact_tree::Splitting::lca_depth(&w1_path, &w2_path);
    assert_eq!(lca_w1_w2, deep_lca);
    assert!(
        lca_w1_w2 >= 1 && lca_w1_w2 < deep_h - 1,
        "equal-height h={deep_h} poses must satisfy 1 <= LCA < h-1, got {lca_w1_w2}"
    );
    eprintln!(
        "V1B-08 short deep witness (3 cap-0 Cayley twists): piece={piece0} h={deep_h} LCA={lca_w1_w2}"
    );
    let (p, wd) = check_all_pairs("short_deep_one_piece", &deep_poses);
    total_pairs += p;
    total_wrong_dir += wd;

    // 2. Prescribed EJ starts: 500 twists with seeds 7301 (height 4) and 7303 (height 6).
    let replay_ej = |seed: u32,
                     fixture_rel: &str,
                     expect_off: usize,
                     expect_h2: i64,
                     expect_h4: i64,
                     expect_h6: i64,
                     expect_max: i64|
     -> State {
        let path = repository().join(fixture_rel);
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("missing EJ witness {fixture_rel}: {e}"));
        let doc = json::parse(&bytes).expect("parse EJ witness json");
        assert_eq!(doc.get("seed").and_then(Value::as_i64), Some(i64::from(seed)));
        let pairs: Vec<(usize, usize)> = doc
            .get("history")
            .and_then(Value::as_array)
            .expect("history array")
            .iter()
            .map(|entry| {
                let pair = entry.as_array().expect("[cap, item]");
                (pair[0].as_i64().unwrap() as usize, pair[1].as_i64().unwrap() as usize)
            })
            .collect();
        assert_eq!(pairs.len(), 500);
        // Verify witness pairs appear in order inside the exact Python census RNG stream for `seed`.
        let mut rng = PyMt19937::new(seed);
        let mut matched = 0usize;
        let mut draws = 0usize;
        while matched < pairs.len() {
            let draw = rng.next_census_pair(&jumble_items);
            draws += 1;
            assert!(draws < 20_000, "seed {seed} witness pair {matched} not found in RNG stream");
            if draw == pairs[matched] {
                matched += 1;
            }
        }
        let mut st = State::new(Some(s.menu.clone()));
        for (step, &(c, item)) in pairs.iter().enumerate() {
            let out = st.apply(&s.ctx, &s.letter(c, item).1, None, &[]).expect("engine");
            assert_eq!(out.status, Status::Admissible, "EJ seed {seed} step {step} must be admissible");
        }
        assert_eq!(st.off_lattice_count(), expect_off, "EJ seed {seed} off-lattice count");
        let heights = observe::heights(&s.ctx, &st).expect("observe::heights");
        let hc = heights.get("height_counts").expect("height_counts");
        assert_eq!(hc.get("n_2").and_then(Value::as_i64), Some(expect_h2), "EJ seed {seed} n_2");
        assert_eq!(hc.get("n_4").and_then(Value::as_i64), Some(expect_h4), "EJ seed {seed} n_4");
        assert_eq!(hc.get("n_6").and_then(Value::as_i64), Some(expect_h6), "EJ seed {seed} n_6");
        assert_eq!(heights.get("max_left_height").and_then(Value::as_i64), Some(expect_max), "EJ seed {seed} max_h");
        st
    };

    let ej4 = replay_ej(
        7301,
        "renderer/bridge/host/tests/fixtures/views/ej-7301.json",
        122_499,
        121_744,
        755,
        0,
        4,
    );
    let mut ej4_sample: Vec<Mat4> = Vec::new();
    let (mut e4_0, mut e4_2, mut e4_4) = (0, 0, 0);
    for pid in 0..ej4.poses().len() {
        let m = ej4.pose_matrix(&s.ctx, pid as u32).clone();
        let d = tables.tree_distances(&m).unwrap().0;
        let keep = match d {
            0 if e4_0 < 4 => { e4_0 += 1; true }
            2 if e4_2 < 10 => { e4_2 += 1; true }
            4 if e4_4 < 10 => { e4_4 += 1; true }
            _ => false,
        };
        if keep {
            ej4_sample.push(m);
        }
    }
    assert!(e4_4 > 0 && e4_2 > 0 && e4_0 > 0);
    let (p, wd) = check_all_pairs("ej_7301_height4", &ej4_sample);
    total_pairs += p;
    total_wrong_dir += wd;

    let ej6 = replay_ej(
        7303,
        "renderer/bridge/host/tests/fixtures/views/ej-7303.json",
        120_259,
        119_983,
        189,
        87,
        6,
    );
    let mut ej6_sample: Vec<Mat4> = Vec::new();
    let (mut e6_0, mut e6_2, mut e6_4, mut e6_6) = (0, 0, 0, 0);
    for pid in 0..ej6.poses().len() {
        let m = ej6.pose_matrix(&s.ctx, pid as u32).clone();
        let d = tables.tree_distances(&m).unwrap().0;
        let keep = match d {
            0 if e6_0 < 4 => { e6_0 += 1; true }
            2 if e6_2 < 8 => { e6_2 += 1; true }
            4 if e6_4 < 8 => { e6_4 += 1; true }
            6 if e6_6 < 8 => { e6_6 += 1; true }
            _ => false,
        };
        if keep {
            ej6_sample.push(m);
        }
    }
    assert!(e6_6 > 0 && e6_4 > 0 && e6_2 > 0 && e6_0 > 0);
    let (p, wd) = check_all_pairs("ej_7303_height6", &ej6_sample);
    total_pairs += p;
    total_wrong_dir += wd;

    // 2b. Additional sample: census scramble ia-k100-s7102 (100 twists -> 81 pieces at height 4).
    let k100_bytes = std::fs::read(
        repository().join("research/jumbling/restoration/11-scramble-census/runs/round1/ia-k100-s7102.json"),
    )
    .expect("ia-k100-s7102.json");
    let k100_json = json::parse(&k100_bytes).expect("json");
    let k100_hist = k100_json.get("history").and_then(Value::as_array).expect("history");
    let mut st4 = State::new(Some(s.menu.clone()));
    for (step, entry) in k100_hist.iter().enumerate() {
        let pair = entry.as_array().expect("[cap, item]");
        let cap = pair[0].as_i64().unwrap() as usize;
        let item = pair[1].as_i64().unwrap() as usize;
        let out = st4.apply(&s.ctx, &s.letter(cap, item).1, None, &[]).expect("engine");
        assert_eq!(out.status, Status::Admissible, "ia-k100-s7102 step {step}");
    }
    let st4_poses: Vec<Mat4> = (0..st4.poses().len()).map(|pid| st4.pose_matrix(&s.ctx, pid as u32).clone()).collect();
    let st4_h4: Vec<usize> = (0..st4_poses.len())
        .filter(|&i| tables.tree_facts(&st4_poses[i]).unwrap().0 == 4)
        .collect();
    assert!(!st4_h4.is_empty(), "ia-k100-s7102 must reach height 4");
    // Find a height-4 pose and two height-2 poses with the SAME first branch: one ancestor (d=2), one non-ancestor (d=4).
    let mut found_ambiguous_parent = false;
    'outer: for &h4 in &st4_h4 {
        let (_, _, b4, _) = tables.tree_facts(&st4_poses[h4]).unwrap();
        let h2_same_branch: Vec<usize> = (0..st4_poses.len())
            .filter(|&i| {
                let (d, _, b, _) = tables.tree_facts(&st4_poses[i]).unwrap();
                d == 2 && b == b4
            })
            .collect();
        let parent_cand = h2_same_branch.iter().copied().find(|&p| {
            tables.tree_facts(&matmul(&transpose(&st4_poses[p]), &st4_poses[h4])).unwrap().0 == 2
        });
        let non_parent_cand = h2_same_branch.iter().copied().find(|&p| {
            tables.tree_facts(&matmul(&transpose(&st4_poses[p]), &st4_poses[h4])).unwrap().0 == 4
        });
        if let (Some(p_yes), Some(p_no)) = (parent_cand, non_parent_cand) {
            let l_yes = split.path(&split.factors(&st4_poses[p_yes]).0);
            let l_no = split.path(&split.factors(&st4_poses[p_no]).0);
            let l_h4 = split.path(&split.factors(&st4_poses[h4]).0);
            assert_eq!(exact_tree::Splitting::lca_depth(&l_yes, &l_h4), 2);
            assert_eq!(exact_tree::Splitting::lca_depth(&l_no, &l_h4), 1);
            assert_eq!(exact_tree::Splitting::lca_depth(&l_yes, &l_no), 1);
            found_ambiguous_parent = true;
            break 'outer;
        }
    }
    assert!(found_ambiguous_parent, "must witness equal (first_branch, height=2) with different parent relation to height 4");

    // Check a rich sample of poses from ia-k100-s7102 (all height-4 poses + first 30 poses).
    let mut k100_sample: Vec<Mat4> = st4_poses.iter().take(30).cloned().collect();
    for &i in &st4_h4 {
        if i >= 30 {
            k100_sample.push(st4_poses[i].clone());
        }
    }
    let (p, wd) = check_all_pairs("ia-k100-s7102_height4", &k100_sample);
    total_pairs += p;
    total_wrong_dir += wd;

    // 3. Refused prefix check: take st4, find a blocked cap, confirm apply refuses and preserves state.
    let grips: Vec<usize> = (0..POLES).collect();
    let statuses = st4.survey(&s.ctx, &grips, None).expect("survey");
    let blocked_cap = statuses.iter().position(|&st| st == Status::Blocked).expect("a blocked cap");
    let before_refusal = st4.digest(&s.ctx);
    let refused_out = st4.apply(&s.ctx, &s.letter(blocked_cap, 1).1, None, &[]).expect("engine");
    assert_eq!(refused_out.status, Status::Blocked);
    assert_eq!(st4.digest(&s.ctx), before_refusal);

    // 4. Both factors: wj-I_b (right factor moves, left stays 0) and wj-S4 (both left and right move, odd & even heights).
    for (name, file, steps) in [
        ("wj-I_b", "research/jumbling/fixtures/wj-I_b.json", 40usize),
        ("wj-S4", "research/jumbling/fixtures/wj-S4.json", 60usize),
    ] {
        let bytes = std::fs::read(repository().join(file)).expect(file);
        let doc = json::parse(&bytes).expect("fixture json");
        let menu = Arc::new(Menu::from_record(&s.ctx, doc.get("menu").expect("menu")).expect("menu"));
        let recs = doc.get("journal").and_then(|j| j.get("records")).and_then(Value::as_array).expect("records");
        let mut st = State::new(Some(menu));
        for rec in recs.iter().take(steps) {
            let tw = Twist::from_record(&s.ctx, rec).expect("twist");
            let out = st.apply(&s.ctx, &tw, None, &[]).expect("engine");
            assert_eq!(out.status, Status::Admissible);
        }
        let sample: Vec<Mat4> = (0..st.poses().len().min(30)).map(|pid| st.pose_matrix(&s.ctx, pid as u32).clone()).collect();
        let (p, wd) = check_all_pairs(name, &sample);
        total_pairs += p;
        total_wrong_dir += wd;
    }

    // 5. Additional sample: census scramble ia-k1000-s7103 (replay until height 6 is reached).
    let k1000_bytes = std::fs::read(
        repository().join("research/jumbling/restoration/11-scramble-census/runs/round1/ia-k1000-s7103.json"),
    )
    .expect("ia-k1000-s7103.json");
    let k1000_json = json::parse(&k1000_bytes).expect("json");
    let k1000_hist = k1000_json.get("history").and_then(Value::as_array).expect("history");
    let mut st6 = State::new(Some(s.menu.clone()));
    let mut reached_h6_at = None;
    for (step, entry) in k1000_hist.iter().enumerate() {
        let pair = entry.as_array().expect("[cap, item]");
        let cap = pair[0].as_i64().unwrap() as usize;
        let item = pair[1].as_i64().unwrap() as usize;
        let out = st6.apply(&s.ctx, &s.letter(cap, item).1, None, &[]).expect("engine");
        assert_eq!(out.status, Status::Admissible, "ia-k1000-s7103 step {step}");
        if (step + 1) % 50 == 0 || step + 1 == k1000_hist.len() {
            let max_h = (0..st6.poses().len())
                .map(|pid| tables.tree_facts(st6.pose_matrix(&s.ctx, pid as u32)).unwrap().0)
                .max()
                .unwrap_or(0);
            if max_h >= 6 {
                reached_h6_at = Some(step + 1);
                break;
            }
        }
    }
    let h6_step = reached_h6_at.expect("ia-k1000-s7103 must reach height 6");
    let mut h6_sample: Vec<Mat4> = Vec::new();
    let (mut c0, mut c2, mut c4, mut c6) = (0, 0, 0, 0);
    for pid in 0..st6.poses().len() {
        let m = st6.pose_matrix(&s.ctx, pid as u32).clone();
        let d = tables.tree_facts(&m).unwrap().0;
        let keep = match d {
            0 if c0 < 4 => { c0 += 1; true }
            2 if c2 < 10 => { c2 += 1; true }
            4 if c4 < 10 => { c4 += 1; true }
            6 if c6 < 10 => { c6 += 1; true }
            _ => false,
        };
        if keep {
            h6_sample.push(m);
        }
    }
    assert!(c6 > 0 && c4 > 0 && c2 > 0 && c0 > 0);
    let (p, wd) = check_all_pairs("ia-k1000-s7103_height6", &h6_sample);
    total_pairs += p;
    total_wrong_dir += wd;

    assert!(total_wrong_dir > 0, "wrong direction M_i * M_j^T must disagree on at least one pair");
    eprintln!(
        "V1-04 experiment passed: {total_pairs} exact pairs checked across short_word, ia-k100-s7102 (h=4), wj-I_b, wj-S4, ia-k1000-s7103 (h=6 at step {h6_step}); wrong-direction M_i*M_j^T disagreements observed: {total_wrong_dir}"
    );
}
