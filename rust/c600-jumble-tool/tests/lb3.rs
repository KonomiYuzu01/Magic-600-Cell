//! The kernel halves of the LB1 and LB3 jumbling tests that `c600_jumble`'s public API reaches (LP3, C8, item 2;
//! definitions in chapter 03's test table), with CT-BND-17 beside CT-LB3-05. Each test checks, on the kernel API, the
//! facts the library entry would return: the kernel half. The library entries of CT-LB3-03 and CT-LB3-06 run as
//! language code in `tests/library.rs`, against the same API, and the entry `jumble_repair` of CT-LB3-05 and CT-BND-17
//! in `tests/ct_lb3_07.rs`, `tests/rows.rs` and `tests/jumble_layer_repair.rs`; the entry `menu_word_keys` of
//! CT-LB1-02 runs here as language code beside its kernel and key halves. Each test's comment names the part
//! that runs here and says whether its ID runs whole with the halves it points to. Milestone M8's
//! `levels` end tests and `observe::cuts::repair_list` carry CT-LB3-01, the sticker-test sentence of CT-LB3-03, and
//! CT-LB3-05 with CT-BND-17. LP2's ν row and correction catalogue (`c600_jumble::nu`, `c600_jumble::corrections`)
//! carry CT-LB3-01's reachable nonzero-ν state and the correction part of CT-LB3-07; `tests/ct_lb3_04.rs` runs
//! CT-LB3-04 on them.
//!
//! The states come from the repository's fixtures: the pinned I_a and S4 menus and the first records of the W-J
//! journals (`research/jumbling/fixtures/`), the first letters of the X1 witness H6030
//! (`research/jumbling/restoration/10-x1-unbounded/witnesses/H6030.json`), retained words, the words of LP2's
//! correction catalogue, and raw pose tables that `levels::state_of` and `levels::import` read. A pass is source and
//! fixture evidence.

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use c600_check::{check, separation, Policy, Separation, WORD_KEY_NOT_EXECUTABLE};
use c600_digest::sha256_hex;
use c600_jumble::corrections;
use c600_jumble::levels::{self, Base, Partial, ReachKind, Reachability, Snapshot, Verdict, Witness};
use c600_jumble::model::NP;
use c600_jumble::nu::{self, NuVector};
use c600_jumble::observe::cuts::{release_check, repair_list, rim_summary};
use c600_jumble::observe::{
    cayley_record, heights, prefix_observations, tables, units, word_check, Batch, Fields, PrefixRequest,
};
use c600_jumble::q5::{identity4, matmul, transpose, Mat4, Q5};
use c600_jumble::state::{Pose, State, Status};
use c600_jumble::twist::{Menu, Twist};
use c600_jumble::{codes, Context};
use c600_jumble_tool::library::{self, MENU_WORD_KEYS};
use c600_jumble_tool::tool::{tool, CHECK_TWIST, CHECK_WORD};
use c600_jumble_tool::word::{self, Alphabet, Letter, WordError};
use c600_kernel::json::{self, Value};
use c600_library::lower_sources;
use c600_run::boundary::Store;
use c600_run::interp::{load, Host, Loaded, NoHost, Options, Request, RowTariff, Sink};
use c600_run::menu_key;
use c600_run::meter::{Amounts, Outcome as Ended};
use c600_run::value::Value as RunValue;
use c600_syntax::{format, parse};

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

/// The jumbling model, loaded once for the tests of this file.
fn ctx() -> &'static Context {
    static CTX: OnceLock<Context> = OnceLock::new();
    CTX.get_or_init(|| Context::load(&repository().join("assets")).expect("the jumbling model loads"))
}

fn read(path: &str) -> Value {
    let bytes = std::fs::read(repository().join(path)).unwrap_or_else(|error| panic!("{path}: {error}"));
    json::parse(&bytes).unwrap_or_else(|_| panic!("{path} is JSON"))
}

/// A W-J fixture: its pinned menu and its journal records.
struct Fixture {
    menu: Arc<Menu>,
    records: Vec<Value>,
}

fn fixture(name: &str) -> Fixture {
    let doc = read(&format!("research/jumbling/fixtures/wj-{name}.json"));
    let menu = Menu::from_record(ctx(), field(&doc, "menu")).expect("the fixture's pinned menu");
    let records = field(field(&doc, "journal"), "records").as_array().expect("records").to_vec();
    Fixture { menu: Arc::new(menu), records }
}

impl Fixture {
    fn solved(&self) -> State {
        State::new(Some(self.menu.clone()))
    }

    /// The state after the first `count` journal records from solved.
    fn after(&self, count: usize) -> State {
        let mut state = self.solved();
        for (index, record) in self.records[..count].iter().enumerate() {
            let twist = Twist::from_record(ctx(), record).expect("a journal record");
            let outcome = state.apply(ctx(), &twist, None, &[]).expect("no engine error");
            assert_eq!(outcome.status, Status::Admissible, "record {index}");
        }
        state
    }

    fn letters(&self, pairs: &[[i32; 2]]) -> Vec<Letter> {
        word::letters(ctx(), &self.menu, &word::word_of(pairs)).expect("letters of the menu")
    }

    /// The item of the inverse rotation.
    fn inverse(&self, item: i32) -> i32 {
        let inverse = transpose(&self.menu.items[item as usize].1);
        self.menu.items.iter().position(|(_, m)| *m == inverse).expect("the menu is inverse-closed") as i32
    }
}

/// The first `count` letters of H6030, a word in the pinned I_a menu.
fn h6030(count: usize) -> Vec<[i32; 2]> {
    let doc = read("research/jumbling/restoration/10-x1-unbounded/witnesses/H6030.json");
    let word = field(&doc, "word").as_array().expect("a word");
    word[..count]
        .iter()
        .map(|pair| {
            let pair = pair.as_array().expect("a letter");
            [pair[0].as_i64().unwrap() as i32, pair[1].as_i64().unwrap() as i32]
        })
        .collect()
}

fn field<'a>(value: &'a Value, key: &str) -> &'a Value {
    value.get(key).unwrap_or_else(|| panic!("no field `{key}`"))
}

fn int(value: &Value, key: &str) -> i64 {
    field(value, key).as_i64().unwrap_or_else(|| panic!("`{key}` is no integer"))
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    field(value, key).as_str().unwrap_or_else(|| panic!("`{key}` is no string"))
}

/// A Boolean field, or `None` for null.
fn flag(value: &Value, key: &str) -> Option<bool> {
    match field(value, key) {
        Value::Bool(b) => Some(*b),
        Value::Null => None,
        other => panic!("`{key}` is {}", other.canonical()),
    }
}

fn is_null(value: &Value, key: &str) -> bool {
    matches!(field(value, key), Value::Null)
}

/// JI.10's prefix observations of a literal word, with the prefix states kept.
fn observed(start: &State, letters: &[Letter]) -> (Value, Vec<State>) {
    let request = PrefixRequest {
        letters,
        fields: Fields { n: false, heights: false, fd: false, sets: false },
        cap: None,
        batch: Batch { chunk: 16, budget: None, cancel_after: None },
        keep: true,
        eval_budget: None,
    };
    prefix_observations(ctx(), start, &request).expect("prefix observations")
}

fn checked(start: &State, letters: &[Letter], unit: Option<&[u32]>, cap: Option<usize>) -> Value {
    let unit: Option<Vec<i64>> = unit.map(|pieces| pieces.iter().map(|&p| i64::from(p)).collect());
    word_check(ctx(), start, letters, unit.as_deref(), cap.map(|c| c as i64), None).expect("a word check")
}

/// Applies one literal letter with no protection and returns its status.
fn play(state: &mut State, letter: &Letter) -> Status {
    state.apply(ctx(), &letter.1, None, &[]).expect("no engine error").status
}

/// CT-LB1-02 (part: the kernel half of "at a blocked cap, literal a,a⁻¹ is refused; empty is admitted" and of "prefix
/// protection still reads literal letters". The key half, "the domain-preserving key is refused" and "keys preserve
/// the end digest", is
/// `ct_lb1_02_the_domain_preserving_key_is_refused_at_a_blocked_cap_and_keys_preserve_the_end_digest` below, and the
/// library entry's jumbling half, `menu_word_keys`, is
/// `ct_lb1_02_the_menu_word_keys_source_checks_is_pure_and_refuses_a_key_as_letters`. With the entry's 600-cell-Full
/// half, `c600-library`'s `word_keys` (pull request 350, `c600-tools/tests/ct_lb1_02.rs`), CT-LB1-02 runs whole).
///
/// At the state after 12 records of the I_a journal, cap `blocked` is blocked. The literal word a,a⁻¹ at that cap
/// composes to the identity rotation, and the kernel still refuses it at its first letter, with a straddling
/// certificate and an unchanged state: the whole-word check, the prefix observations and the letter itself agree. The
/// empty word is admitted there and ends at the start. At an open cap the same literal word is admitted and returns to
/// the start; with a piece of that cap protected, its first literal letter is refused at pose level, although the
/// composed word leaves the piece's pose unchanged.
#[test]
fn ct_lb1_02_a_blocked_cap_refuses_literal_a_a_inverse_and_admits_the_empty_word() {
    let ctx = ctx();
    let fixture = fixture("I_a");
    let state = fixture.after(12);
    let start = state.digest(ctx);
    let grips: Vec<usize> = (0..12).collect();
    let statuses = state.clone().survey(ctx, &grips, None).expect("a survey");
    let blocked = grips.iter().copied().find(|&g| statuses[g] == Status::Blocked).expect("a blocked cap") as i32;
    let open = grips.iter().copied().find(|&g| statuses[g] == Status::Admissible).expect("an open cap") as i32;
    let a = fixture.menu.items.iter().position(|(_, m)| *m != identity4()).expect("a rotation") as i32;
    let inverse = fixture.inverse(a);

    // The blocked cap: the literal word composes to the identity and is refused at letter 0.
    let literal = fixture.letters(&[[blocked, a], [blocked, inverse]]);
    assert_eq!(matmul(&literal[1].1.matrix, &literal[0].1.matrix), identity4(), "a,a⁻¹ composes to the identity");
    let check = checked(&state, &literal, None, None);
    assert_eq!((flag(&check, "admissible"), int(&check, "failing_letter_index")), (Some(false), 0));
    assert_eq!((text(&check, "failing_status"), int(&check, "applied_letters")), ("blocked", 0));
    // JI.11: no end-state field covers a refused prefix.
    assert!(is_null(&check, "end_digest") && text(&check, "end_state_undefined") == "refused_prefix");
    for claim in ["peak_left_height", "excursion", "tame"] {
        assert!(is_null(&check, claim), "a refused word carries no {claim}");
    }
    let (prefixes, kept) = observed(&state, &literal);
    assert_eq!((int(&prefixes, "first_refused"), flag(&prefixes, "complete")), (0, Some(false)));
    assert!(is_null(&prefixes, "final") && kept.is_empty());
    let rows = field(&prefixes, "rows").as_array().expect("rows");
    assert_eq!(rows.len(), 1, "the batch stops at the refused letter");
    assert_eq!((text(&rows[0], "status"), text(&rows[0], "after")), ("blocked", start.as_str()));
    assert!(!is_null(&rows[0], "certificate"), "a blocked letter carries its straddling certificate");
    let mut work = state.clone();
    let outcome = work.apply(ctx, &literal[0].1, None, &[]).expect("no engine error");
    assert_eq!((outcome.status, outcome.straddle.is_some(), work.digest(ctx)), (Status::Blocked, true, start.clone()));

    // The empty word is admitted at the same state.
    let empty = fixture.letters(&[]);
    assert!(empty.is_empty());
    let check = checked(&state, &empty, None, None);
    assert_eq!((flag(&check, "admissible"), int(&check, "applied_letters")), (Some(true), 0));
    assert!(is_null(&check, "failing_letter_index"));
    assert_eq!((text(&check, "end_digest"), flag(&check, "tame"), int(&check, "excursion")), (&*start, Some(true), 0));
    let (prefixes, _) = observed(&state, &empty);
    assert_eq!(flag(&prefixes, "complete"), Some(true));
    assert!(is_null(&prefixes, "first_refused"));
    assert_eq!(text(field(&prefixes, "final"), "end_digest"), start);

    // An open cap: the same literal word is admitted and returns to the start.
    let literal = fixture.letters(&[[open, a], [open, inverse]]);
    let check = checked(&state, &literal, None, None);
    assert_eq!((flag(&check, "admissible"), int(&check, "applied_letters")), (Some(true), 2));
    assert_eq!(text(&check, "end_digest"), start);

    // Prefix protection reads the literal letters: the first letter would move a protected piece and is refused,
    // although the composed word leaves that piece's pose unchanged.
    let mut unprotected = state.clone();
    let moved = unprotected.apply(ctx, &literal[0].1, None, &[]).expect("no engine error");
    assert_eq!(moved.status, Status::Admissible);
    let piece = moved.inside[0];
    assert_ne!(unprotected.pose_of(piece as usize), state.pose_of(piece as usize), "the letter moves the piece");
    assert_eq!(play(&mut unprotected, &literal[1]), Status::Admissible);
    assert_eq!(unprotected.digest(ctx), start);
    assert_eq!(unprotected.pose_of(piece as usize), state.pose_of(piece as usize), "the composed word does not");
    let mut protected = state.clone();
    let outcome = protected.apply(ctx, &literal[0].1, None, &[piece]).expect("no engine error");
    assert_eq!(outcome.status, Status::Protected);
    assert_eq!(outcome.refusal.as_ref().map(|refusal| refusal.0), Some(codes::PIECE_WOULD_MOVE));
    assert_eq!(outcome.protection.expect("a protection report").pieces, [piece]);
    assert_eq!(protected.digest(ctx), start, "a refusal changes nothing");
}

/// Run limits wide enough for the language run of the key half.
const WIDE: Amounts = Amounts { steps: 1 << 40, kernel_cost: 1 << 40, memory: 1 << 40, output: 1 << 40 };

/// A client of the library entry `menu_word_keys`, imported by its source digest (`KEYS`): `same` asks the entry's
/// `same_word`, and `keyed` compares the keys that the entry's `key` answers.
const KEYS_CLIENT: &str = r#"edition "6cs-1";
module keys_client requires [];
import menu_word_keys "KEYS";

export fn same(x: MenuWord, y: MenuWord) -> Bool effects [] {
    return menu_word_keys.same_word(x, y);
}

export fn keyed(x: MenuWord, y: MenuWord) -> Bool effects [] {
    return exact_eq(menu_word_keys.key(x), menu_word_keys.key(y));
}
"#;

/// A client that uses the entry's keys where letters are required: it returns a key as a menu word, and inverts one.
const KEYS_MISUSE: &str = r#"edition "6cs-1";
module keys_misuse requires [];
import menu_word_keys "KEYS";

export fn letters(w: MenuWord) -> MenuWord effects [] {
    return menu_word_keys.key(w);
}

export fn undo(w: MenuWord) -> MenuWord effects [] {
    return inverse(menu_word_keys.key(w));
}
"#;

/// `client` with the entry's source digest in place of `KEYS`.
fn importing(client: &str) -> String {
    client.replace("\"KEYS\"", &format!("\"{}\"", MENU_WORD_KEYS.sha256()))
}

/// The entry `menu_word_keys` and [`KEYS_CLIENT`], lowered and checked together and loaded.
fn keys_client() -> &'static Loaded {
    static LOADED: OnceLock<Loaded> = OnceLock::new();
    LOADED.get_or_init(|| {
        let client = importing(KEYS_CLIENT);
        let program = lower_sources(&[MENU_WORD_KEYS.source, &client]).expect("the entry and the client lower");
        let report = check(&program).expect("well-formed IR");
        assert!(report.diagnostics.is_empty(), "{:#?}", report.diagnostics);
        load(&program).expect("it loads")
    })
}

/// The end digest of the literal word `pairs` played letter by letter from `start` with no protection, or `None` when
/// a prefix is refused.
fn ended(fixture: &Fixture, start: &State, pairs: &[[u32; 2]]) -> Option<String> {
    let pairs: Vec<[i32; 2]> = pairs.iter().map(|&[cap, item]| [cap as i32, item as i32]).collect();
    let mut state = start.clone();
    for letter in fixture.letters(&pairs) {
        if play(&mut state, &letter) != Status::Admissible {
            return None;
        }
    }
    Some(state.digest(ctx()))
}

/// CT-LG2-13 (part: the jumbling key's half, at a straddling cap; the empty-word halves are `c600-run`'s and
/// `c600-syntax`'s `conformance_lg2.rs`, and with them CT-LG2-13 runs whole): the blocked cap below has a nonempty
/// straddler set, a,a⁻¹ there keys to the identity letter's one token, not to the empty word's key, both of that key's
/// words are refused, and the empty word is admitted, so it cannot stand in for the literal pair.
///
/// CT-LB1-02 (part: the key half, on M5's states, with LG2.18's word key `word-key/1` under I_a's item matrices, which
/// `word::Alphabet::pinned` pins for a run, asked through the library entry `menu_word_keys`; the entry's own checks
/// are the next test, and the kernel half is the test above. With the entry's 600-cell-Full half, `c600-library`'s
/// `word_keys` (pull request 350), CT-LB1-02 runs whole).
///
/// At the state after 12 records of the I_a journal, with a blocked cap and an open one, the word key of the literal
/// word a,a⁻¹ at the blocked cap is one token at that cap whose product is the identity: the key of the identity letter
/// there, and neither the empty word's key nor the key of a,a⁻¹ at the open cap. A run that pins the alphabet answers
/// the same through the library entry, by `same_word` and by comparing the keys `key` answers. The key keeps the cap's
/// domain test: a,a⁻¹ and the identity letter at the blocked cap, two words of that key, are both refused, and the
/// empty word is admitted and ends at the start; at the open cap both words end at the start. Then random words over
/// the blocked cap, the open cap and a third cap, with every item of the menu: each word and the word that replaces
/// each maximal run at one cap by the letter of the run's product, with the identity letter after it in every other
/// run, have one key, also by the library entry, and from solved and from the states after 4 and 12 records both are
/// refused or both are admitted and end at one digest.
#[test]
fn ct_lb1_02_the_domain_preserving_key_is_refused_at_a_blocked_cap_and_keys_preserve_the_end_digest() {
    let ctx = ctx();
    let fixture = fixture("I_a");
    let state = fixture.after(12);
    let start = state.digest(ctx);
    let grips: Vec<usize> = (0..12).collect();
    let statuses = state.clone().survey(ctx, &grips, None).expect("a survey");
    let cap = |status: Status| grips.iter().copied().find(|&g| statuses[g] == status).map(|g| g as u32);
    let blocked = cap(Status::Blocked).expect("a blocked cap");
    let open = cap(Status::Admissible).expect("an open cap");
    let third = grips.iter().map(|&g| g as u32).find(|&g| g != blocked && g != open).expect("a third cap");
    let straddlers = state.clone().straddler_set(ctx, blocked as usize, None).expect("a straddler set");
    assert!(!straddlers.pieces.is_empty() && straddlers.uncertain == 0, "cap {blocked} is a straddling cap");
    let matrices: Vec<&Mat4> = fixture.menu.items.iter().map(|(_, m)| m).collect();
    let id = matrices.iter().position(|m| **m == identity4()).expect("the identity item") as u32;
    let a = matrices.iter().position(|m| **m != identity4()).expect("a rotation") as u32;
    let inverse = fixture.inverse(a as i32) as u32;

    let alphabet = Alphabet::of(ctx, &fixture.menu).expect("an inverse-closed menu");
    let pinned = alphabet.pinned().expect("I_a's alphabet pins with its item matrices");
    assert_eq!(pinned.item_matrices().map(<[_]>::len), Some(matrices.len()));
    let key = |w: &[[u32; 2]]| menu_key::key(&pinned, w).expect("letters of the alphabet");

    // The domain-preserving key of a,a⁻¹ at the blocked cap: one token there, the identity letter's, never the empty
    // key.
    let undone = [[blocked, a], [blocked, inverse]];
    let k = key(&undone);
    assert_eq!(k.tokens().iter().map(|t| t.grip).collect::<Vec<_>>(), [blocked]);
    assert_eq!(k, key(&[[blocked, id]]));
    assert_ne!(k, key(&[]), "the identity token is kept");
    assert_ne!(k, key(&[[open, a], [open, inverse]]), "and keeps its cap");

    // The same answers through the library entry, in a run that pins the alphabet: `same_word`, and the keys `key`
    // answers compared.
    let options = Options { menu: Some(&pinned), ..Options::new(WIDE) };
    let ask = |entry: &str, x: &[[u32; 2]], y: &[[u32; 2]]| {
        let word = |w: &[[u32; 2]]| RunValue::menu_word(pinned.shared_identity(), w).expect("letters below 600");
        let ran =
            keys_client().run("keys_client", entry, vec![word(x), word(y)], &mut NoHost, &options).expect("a run");
        assert_eq!((ran.summary.outcome, ran.summary.code), (Ended::Completed, None), "{entry}: {x:?} and {y:?}");
        match ran.value {
            Some(RunValue::Bool(answer)) => answer,
            other => panic!("{entry}: {x:?} and {y:?}: {other:?}"),
        }
    };
    let same = |x: &[[u32; 2]], y: &[[u32; 2]]| {
        let answer = ask("same", x, y);
        assert_eq!(ask("keyed", x, y), answer, "`same_word` and `key` agree on {x:?} and {y:?}");
        answer
    };
    assert!(same(&undone, &[[blocked, id]]));
    assert!(!same(&undone, &[]) && !same(&undone, &[[open, a], [open, inverse]]));

    // The key's words are refused at the blocked cap, where the empty word is admitted; at the open cap both end at
    // the start.
    assert_eq!(ended(&fixture, &state, &undone), None);
    assert_eq!(ended(&fixture, &state, &[[blocked, id]]), None);
    assert_eq!(ended(&fixture, &state, &[]), Some(start.clone()));
    assert_eq!(ended(&fixture, &state, &[[open, a], [open, inverse]]), Some(start.clone()));
    assert_eq!(ended(&fixture, &state, &[[open, id]]), Some(start));

    // Keys preserve admissibility and the end digest: each word and its merged form, from three states.
    let product = |run: &[[u32; 2]]| {
        let first = matrices[run[0][1] as usize].clone();
        let m = run[1..].iter().fold(first, |m, &[_, item]| matmul(matrices[item as usize], &m));
        matrices.iter().position(|x| **x == m).map(|x| x as u32)
    };
    let states = [fixture.solved(), fixture.after(4), state];
    let caps = [blocked, open, third];
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = |bound: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % bound as u64) as usize
    };
    let (mut merged, mut admitted, mut refused) = (0, 0, 0);
    for _ in 0..40 {
        let length = 1 + next(6);
        let w: Vec<[u32; 2]> = (0..length).map(|_| [caps[next(3)], next(matrices.len()) as u32]).collect();
        let mut v = Vec::new();
        for (i, run) in w.chunk_by(|x, y| x[0] == y[0]).enumerate() {
            match product(run) {
                Some(item) => {
                    v.push([run[0][0], item]);
                    if i % 2 == 1 {
                        v.push([run[0][0], id]);
                    }
                    merged += usize::from(run.len() > 1);
                }
                None => v.extend_from_slice(run),
            }
        }
        assert_eq!(key(&w), key(&v), "{w:?} and {v:?}");
        assert!(same(&w, &v), "the library entry: {w:?} and {v:?}");
        for (s, from) in states.iter().enumerate() {
            let end = ended(&fixture, from, &w);
            assert_eq!(end, ended(&fixture, from, &v), "state {s}: {w:?} and {v:?}");
            match end {
                Some(_) => admitted += 1,
                None => refused += 1,
            }
        }
    }
    assert!(merged > 0, "some runs were merged");
    assert!(admitted > 0 && refused > 0, "the states admit some words and refuse others: {admitted}, {refused}");
}

/// CT-LG2-12 (part: the jumbling fixtures under LG2.14's four hypotheses, with the key's preservation of admissible
/// starts and end digests over random words of I_a from three states in
/// `ct_lb1_02_the_domain_preserving_key_is_refused_at_a_blocked_cap_and_keys_preserve_the_end_digest` above; R-11's
/// operations and the word domain are the language halves in `c600-run`'s and `c600-syntax`'s `collections.rs`, and
/// literal prefix protection on 600-cell-Full is `c600-kernel`'s `load.rs`; with them CT-LG2-12 runs whole).
///
/// The fixture meets the four hypotheses: (1) and (2) are the key's own rule, `menu_key::key`, which merges only
/// adjacent letters at one cap and keeps an identity token; (3) I_a is closed under products, every product of two
/// items being an item; (4) at solved and after 4 and 12 records of the I_a journal, every cap the words above use
/// classifies exactly, with no budget and no uncertain status. Literal prefix protection and peak height stay the
/// literal word's: from solved, at some cap and item a, a,a⁻¹ and the identity letter have one key and end at solved,
/// yet the literal a,a⁻¹ peaks at a left height above the identity letter's, and with a piece that a moves protected
/// the literal a,a⁻¹ is refused at its first letter while the identity letter is admitted.
#[test]
fn ct_lg2_12_on_i_a_the_key_keeps_admissible_starts_and_end_digests_but_not_protection_or_peak_height() {
    let ctx = ctx();
    let fixture = fixture("I_a");
    let matrices: Vec<&Mat4> = fixture.menu.items.iter().map(|(_, m)| m).collect();
    for x in &matrices {
        for y in &matrices {
            let product = matmul(x, y);
            assert!(matrices.iter().any(|m| **m == product), "I_a is closed under products");
        }
    }
    let id = matrices.iter().position(|m| **m == identity4()).expect("the identity item") as u32;
    let alphabet = Alphabet::of(ctx, &fixture.menu).expect("an inverse-closed menu");
    let pinned = alphabet.pinned().expect("I_a's alphabet pins with its item matrices");
    let key = |w: &[[u32; 2]]| menu_key::key(&pinned, w).expect("letters of the alphabet");
    let grips: Vec<usize> = (0..12).collect();
    let states = [fixture.solved(), fixture.after(4), fixture.after(12)];
    for (s, state) in states.iter().enumerate() {
        let statuses = state.clone().survey(ctx, &grips, None).expect("a survey");
        assert!(!statuses.contains(&Status::Uncertain), "state {s} classifies exactly: {statuses:?}");
    }

    let state = &states[0];
    let start = state.digest(ctx);
    let peak = |pairs: &[[u32; 2]]| {
        let signed: Vec<[i32; 2]> = pairs.iter().map(|&[cap, item]| [cap as i32, item as i32]).collect();
        let check = checked(state, &fixture.letters(&signed), None, None);
        assert_eq!((flag(&check, "admissible"), text(&check, "end_digest")), (Some(true), start.as_str()), "{pairs:?}");
        int(&check, "peak_left_height")
    };
    let mut higher = None;
    'search: for open in grips.iter().map(|&g| g as u32) {
        let identity = [[open, id]];
        let at_rest = peak(&identity);
        for a in (0..matrices.len()).filter(|&i| *matrices[i] != identity4()) {
            let pair = [[open, a as u32], [open, fixture.inverse(a as i32) as u32]];
            assert_eq!(key(&pair), key(&identity), "a,a⁻¹ at cap {open} and the identity letter have one key");
            if peak(&pair) > at_rest {
                higher = Some(pair);
                break 'search;
            }
        }
    }
    let pair = higher.expect("some a,a⁻¹ peaks above the identity letter");
    let open = pair[0][0];

    // The piece the first letter moves, protected: the literal pair is refused at its first letter, the identity
    // letter of the same key is admitted, and neither changes the state.
    let letters = fixture.letters(&[[pair[0][0] as i32, pair[0][1] as i32], [pair[1][0] as i32, pair[1][1] as i32]]);
    let piece = state.clone().apply(ctx, &letters[0].1, None, &[]).expect("no engine error").inside[0];
    let mut work = state.clone();
    let refused = work.apply(ctx, &letters[0].1, None, &[piece]).expect("no engine error");
    assert_eq!((refused.status, work.digest(ctx)), (Status::Protected, start.clone()));
    let unit = fixture.letters(&[[open as i32, id as i32]]);
    let admitted = work.apply(ctx, &unit[0].1, None, &[piece]).expect("no engine error");
    assert_eq!((admitted.status, work.digest(ctx)), (Status::Admissible, start));
}

/// CT-LB1-02 (part: the library entry "Word equality keys", its jumbling half `menu_word_keys`; the key half is the
/// test above, which asks this entry, and the kernel half is
/// `ct_lb1_02_a_blocked_cap_refuses_literal_a_a_inverse_and_admits_the_empty_word`. With the entry's 600-cell-Full
/// half, `c600-library`'s `word_keys` (pull request 350, `c600-tools/tests/ct_lb1_02.rs`), CT-LB1-02 runs whole).
///
/// The module parses with no diagnostic, is in the canonical layout with LF endings, requests no capability, exports
/// `key` and `same_word`, and checks with no diagnostic; both entries are pure, and under capability separation
/// neither reads state nor prepares previews. The catalogue row names the entry, the module, the functions, no effect
/// and the source's digest. "Keys do not replace executed letters": a client that returns a key where a menu word is
/// required, or inverts a key, is refused by the checker with `LG2:type.word_key_not_executable`, once for each.
#[test]
fn ct_lb1_02_the_menu_word_keys_source_checks_is_pure_and_refuses_a_key_as_letters() {
    let source = MENU_WORD_KEYS.source;
    let file = parse(source.as_bytes());
    assert!(file.diagnostics.is_empty() && file.holes.is_empty(), "{:#?}", file.diagnostics);
    assert_eq!(format(&file).as_deref(), Some(source), "the canonical layout");
    assert!(!source.contains('\r') && source.ends_with('\n'), "LF line endings");

    let program = lower_sources(&[source]).expect("the module lowers");
    let [module] = &program.modules[..] else { panic!("one module") };
    assert!(module.capabilities.is_empty());
    let exports: Vec<&str> = module.functions.iter().filter(|f| f.exported).map(|f| f.name.as_str()).collect();
    assert_eq!(exports, MENU_WORD_KEYS.exports);
    let report = check(&program).expect("well-formed IR");
    assert!(report.diagnostics.is_empty(), "{:#?}", report.diagnostics);
    for entry in MENU_WORD_KEYS.exports {
        let summary = report.summary(MENU_WORD_KEYS.name, entry).expect("a summary");
        assert!(summary.is_pure() && summary.state_reads.is_empty() && summary.rows.is_empty(), "{summary:?}");
        let none = Separation { reads_state: false, prepares_previews: false };
        assert_eq!(separation(summary, &Policy::interim()), none);
    }

    let row = library::word_equality_keys();
    assert_eq!(
        (row.entry, row.module, row.functions),
        ("Word equality keys", MENU_WORD_KEYS.name, MENU_WORD_KEYS.exports)
    );
    assert!(row.effects.is_empty() && row.notes.contains("LB1:input.key_contract_mismatch"));
    assert_eq!(row.source_sha256, MENU_WORD_KEYS.sha256());

    let misuse = importing(KEYS_MISUSE);
    let program = lower_sources(&[source, &misuse]).expect("the entry and the client lower together");
    let report = check(&program).expect("well-formed IR");
    let codes: Vec<&str> = report.diagnostics.iter().map(|d| d.code).collect();
    assert_eq!(codes, [WORD_KEY_NOT_EXECUTABLE; 2], "{:#?}", report.diagnostics);
}

/// A5's three end tests on one state: the sticker test, the retained checkpoint with `word` as its witness, and the
/// label checkpoint under `claim`, with ν supplied or not.
fn end_tests(state: &State, word: &[i64], claim: &Reachability, nu: Option<&[i64]>) -> [Verdict; 3] {
    let ctx = ctx();
    [
        levels::sticker_test(ctx, state).expect("no engine error"),
        levels::retained_checkpoint(ctx, state, Witness::Word(word)).expect("no engine error"),
        levels::label_checkpoint(ctx, state, claim, nu).expect("no engine error"),
    ]
}

/// A text field of a verdict's evidence.
fn evidence<'a>(verdict: &'a Verdict, key: &str) -> Option<&'a str> {
    match verdict {
        Verdict::Yes(evidence) | Verdict::No(evidence) => evidence.get(key).and_then(Value::as_str),
        Verdict::Unknown(_) => None,
    }
}

/// CT-LB3-01 (part: the kernel half of "separate fixtures distinguish retained checkpoint, label checkpoint and sticker
/// test" and of "an imported table without reachability stays unestablished", on M8's `levels` end tests; the library
/// entry `jumble_end_tests` runs through `tests/rows.rs`. The next test runs the kernel half of "a reachable nonzero-ν
/// lattice state fails the label checkpoint". The checker half, the end tests' typed verdicts, is LP2's (`c600-check`,
/// pull request 213)).
///
/// Ten fixtures in the pinned I_a menu, each read by the sticker test, the retained checkpoint and the label
/// checkpoint: solved under its witnessed claim (yes, yes, yes); a raw table with a centre turned by a third-turn about
/// its own pole, under an open claim (yes, unknown, unknown); the retained word [1, 3, −5] under the claim its journal
/// witnesses (no, yes, yes) and under an open claim with ν = 0 supplied (no, yes, unknown); the solved table imported
/// with an open claim, with ν = 0 supplied or not, and with a promised claim (yes, yes, unknown); the retained word's
/// table imported with an open claim and ν = 0 (no, yes, unknown); and the state after the first I_a record, off the
/// lattice (no, no, no). Each pair of the three tests answers differently on some fixture. An imported table stays
/// unestablished at the label checkpoint, at ν = 0 too and with the poses of a retained word, and it cannot enter with
/// a witnessed claim. A nonzero ν that the caller supplies makes the label checkpoint answer no on the retained word's
/// state under an open claim (no, yes, no), with the supplied ν as its source: the checkpoint takes a supplied ν as
/// given, and the next test reaches a state whose ν is nonzero. A supplied ν that the identity labels contradict is an
/// engine error, not a verdict. The retained checkpoint answers yes on an imported table only by replaying the word its
/// caller supplies (its source is `supplied`); with no word, the retained word's imported table is unknown there.
#[test]
fn ct_lb3_01_separate_fixtures_distinguish_the_three_end_tests() {
    let ctx = ctx();
    let fixture = fixture("I_a");
    let menu = fixture.menu.clone();
    let identity = ctx.identity(Some(&*menu));
    let stated = |kind| Reachability::stated(kind, Value::Null).expect("a stated claim");
    let zero = vec![0i64; levels::NU_LEN];
    let mut one = zero.clone();
    one[0] = 1;
    let (zero, one) = (zero.as_slice(), one.as_slice());

    let solved = fixture.solved();
    let solved_claim = Reachability::solved(ctx);
    let word = [1, 3, -5];
    let twists: Vec<Twist> = word.iter().map(|&id| levels::primitive(ctx, id).expect("a retained generator")).collect();
    let mut retained = fixture.solved();
    for twist in &twists {
        assert_eq!(retained.apply(ctx, twist, None, &[]).expect("no engine error").status, Status::Admissible);
    }
    let witnessed = levels::witness(ctx, &retained, Some(menu.clone()), &twists, None)
        .expect("no engine error")
        .expect("the journal witnesses the state");
    let kp = &ctx.kplus;
    let third = kp.a4(0).into_iter().find(|&k| k != 0 && kp.compose(k, kp.compose(k, k)) == 0).expect("a third-turn");
    let centre = *ctx.model.centre_pieces.iter().find(|&&p| ctx.model.signature(p as usize) == [0]).expect("a centre");
    let mut poses = vec![Pose::K(0); NP];
    poses[centre as usize] = Pose::K(third);
    let turned = levels::state_of(ctx, Some(menu.clone()), &poses).expect("the raw table reads");
    let import = |state: &State, kind| {
        levels::import(ctx, Some(menu.clone()), &state.record(ctx), &identity, stated(kind))
            .expect("the table reads")
            .expect("the identity agrees")
    };
    let solved_open = import(&solved, ReachKind::Open);
    let solved_promised = import(&solved, ReachKind::Promised);
    let retained_open = import(&retained, ReachKind::Open);
    let off = fixture.after(1);
    let open = stated(ReachKind::Open);
    let empty: &[i64] = &[];
    let word: &[i64] = &word;

    type Row<'a> = (&'a str, &'a State, &'a [i64], &'a Reachability, Option<&'a [i64]>, [&'a str; 3]);
    let rows: [Row<'_>; 10] = [
        ("solved, witnessed", &solved, empty, &solved_claim, None, ["yes", "yes", "yes"]),
        ("a turned centre, open", &turned, empty, &open, None, ["yes", "unknown", "unknown"]),
        ("the retained word, witnessed by its journal", &retained, word, &witnessed, None, ["no", "yes", "yes"]),
        ("the retained word, open, ν = 0", &retained, word, &open, Some(zero), ["no", "yes", "unknown"]),
        (
            "the solved table imported, open",
            solved_open.state(),
            empty,
            solved_open.reachability(),
            None,
            ["yes", "yes", "unknown"],
        ),
        (
            "the solved table imported, open, ν = 0",
            solved_open.state(),
            empty,
            solved_open.reachability(),
            Some(zero),
            ["yes", "yes", "unknown"],
        ),
        (
            "the solved table imported, promised, ν = 0",
            solved_promised.state(),
            empty,
            solved_promised.reachability(),
            Some(zero),
            ["yes", "yes", "unknown"],
        ),
        (
            "the retained table imported, open, ν = 0",
            retained_open.state(),
            word,
            retained_open.reachability(),
            Some(zero),
            ["no", "yes", "unknown"],
        ),
        ("the retained word, open, a nonzero ν supplied", &retained, word, &open, Some(one), ["no", "yes", "no"]),
        ("off the lattice after the first record", &off, empty, &open, None, ["no", "no", "no"]),
    ];
    for (name, state, witness, claim, nu, expected) in &rows {
        let verdicts = end_tests(state, witness, claim, *nu);
        assert_eq!(verdicts.each_ref().map(|verdict| verdict.name()), *expected, "{name}: {verdicts:?}");
    }
    let tests = ["the sticker test", "the retained checkpoint", "the label checkpoint"];
    for (i, j) in [(0, 1), (0, 2), (1, 2)] {
        assert!(rows.iter().any(|row| row.5[i] != row.5[j]), "{} and {} always agree", tests[i], tests[j]);
    }

    // What each verdict rests on.
    let [sticker, _, label] = end_tests(&retained, word, &witnessed, None);
    assert_eq!(
        (evidence(&sticker, "fact"), evidence(&label, "nu_source")),
        (Some("labels_differ"), Some("retained_witness"))
    );
    let [_, retained_yes, nonzero] = end_tests(&retained, word, &open, Some(one));
    assert_eq!(evidence(&retained_yes, "pose_digest"), Some(retained.digest(ctx).as_str()));
    assert_eq!((evidence(&nonzero, "fact"), evidence(&nonzero, "nu_source")), (Some("nu_nonzero"), Some("supplied")));
    let [off_sticker, off_retained, off_label] = end_tests(&off, empty, &open, None);
    for verdict in [&off_sticker, &off_retained, &off_label] {
        assert_eq!(evidence(verdict, "fact"), Some("off_lattice"), "{verdict:?}");
    }

    // The retained checkpoint replays the word its caller supplies, so its yes on an imported table rests on that word:
    // with no word, the retained word's imported table is unknown there.
    let [_, imported_yes, _] = end_tests(retained_open.state(), word, retained_open.reachability(), Some(zero));
    assert_eq!(evidence(&imported_yes, "source"), Some("supplied"));
    let [_, unwitnessed, _] = end_tests(retained_open.state(), empty, retained_open.reachability(), Some(zero));
    assert_eq!(unwitnessed.name(), "unknown", "{unwitnessed:?}");

    // An imported table has no derivation and never enters with a witnessed claim, which is never stated either.
    assert!(solved_open.derivation().is_none() && retained_open.derivation().is_none());
    let witnessed_import =
        levels::import(ctx, Some(menu.clone()), &solved.record(ctx), &identity, Reachability::solved(ctx));
    assert!(witnessed_import.is_err(), "a raw table never enters witnessed");
    assert!(Reachability::stated(ReachKind::Witnessed, Value::Null).is_none());
    // A supplied ν that the identity labels contradict is an engine error.
    let contradicted = levels::label_checkpoint(ctx, solved_open.state(), solved_open.reachability(), Some(one));
    assert!(contradicted.is_err(), "{contradicted:?}");
}

/// The retained word [1, 3, −5] of signed 1-based primitive ids, as twists.
fn retained_word() -> Vec<Twist> {
    [1, 3, -5].iter().map(|&id| levels::primitive(ctx(), id).expect("a retained generator")).collect()
}

/// The literal word of correction `id` of LP2's catalogue under the fixture's menu (I_a), selected by its id.
fn correction(fixture: &Fixture, id: u32) -> Vec<Twist> {
    let catalogue = corrections::catalogue().expect("the catalogue reads");
    catalogue.twists(ctx(), &fixture.menu, id).expect("no engine error").expect("the word reads")
}

/// `journal` played from solved under the fixture's menu, every letter admissible, with the claim its replay witnesses.
fn played(fixture: &Fixture, journal: &[Twist]) -> Snapshot {
    let mut state = fixture.solved();
    for (index, twist) in journal.iter().enumerate() {
        let status = state.apply(ctx(), twist, None, &[]).expect("no engine error").status;
        assert_eq!(status, Status::Admissible, "letter {index}");
    }
    Snapshot::witnessed(ctx(), state, journal, None).expect("no engine error").expect("the journal witnesses the state")
}

/// ν from LP2's `nu` row, on a snapshot it neither refuses nor leaves undefined.
fn nu_of(snapshot: &Snapshot) -> NuVector {
    match nu::nu(ctx(), Base::Snapshot(snapshot)).expect("no engine error").expect("the row does not refuse") {
        Partial::Total(value) => value,
        other => panic!("ν is not total: {other:?}"),
    }
}

/// CT-LB3-01 (part: the kernel half of "a reachable nonzero-ν lattice state fails the label checkpoint", on M8's
/// `levels` end tests with ν from LP2's `nu` row; the library entry `jumble_end_tests` runs through `tests/rows.rs`.
/// The checker half, the end tests' typed verdicts, is LP2's (`c600-check`, pull request 213)).
///
/// The retained word [1, 3, −5] followed by correction 2 of LP2's catalogue, played from solved under I_a, is a
/// lattice configuration that its journal witnesses. Its ν, from the `nu` row, is correction 2's row (b34 = 1), and
/// with that ν supplied the label checkpoint answers no, with the sticker test no and the retained checkpoint unknown,
/// since the retained word reaches another configuration: (no, unknown, no). Correction 2, the retained word and
/// correction 2 again reach another lattice configuration, whose ν is 0: there the label checkpoint answers yes, with
/// the supplied ν as its source (no, unknown, yes). Neither journal is a retained word, so the retained checkpoint
/// shown from the journal is unknown too; with no ν supplied the label checkpoint answers unknown on both, since it
/// reads ν and the ν row computes it.
#[test]
fn ct_lb3_01_a_reachable_nonzero_nu_lattice_state_fails_the_label_checkpoint() {
    let ctx = ctx();
    let fixture = fixture("I_a");
    let word: &[i64] = &[1, 3, -5];
    let w2 = correction(&fixture, 2);
    let row2 = *corrections::catalogue().expect("the catalogue reads").lookup(2).expect("a shipped id").row();
    assert_eq!(row2.nonzero(), vec![("b34", 1)]);
    let nonzero = [retained_word(), w2.clone()].concat();
    let zero = [w2.clone(), retained_word(), w2].concat();
    let cases = [(&nonzero, row2, ["no", "unknown", "no"]), (&zero, NuVector::ZERO, ["no", "unknown", "yes"])];
    let mut digests = BTreeSet::new();
    for (journal, value, expected) in cases {
        let snapshot = played(&fixture, journal);
        let (state, claim) = (snapshot.state(), snapshot.reachability());
        assert_eq!(state.off_lattice_count(), 0);
        assert!(claim.kind() == ReachKind::Witnessed && !claim.retained(), "{claim:?}");
        assert_eq!(nu_of(&snapshot), value);
        let verdicts = end_tests(state, word, claim, Some(&value.values()));
        assert_eq!(verdicts.each_ref().map(|verdict| verdict.name()), expected, "{verdicts:?}");
        let fact = if value.is_zero() { None } else { Some("nu_nonzero") };
        assert_eq!((evidence(&verdicts[2], "fact"), evidence(&verdicts[2], "nu_source")), (fact, Some("supplied")));
        assert_eq!(evidence(&verdicts[0], "fact"), Some("labels_differ"));
        let from_journal = levels::retained_checkpoint(ctx, state, Witness::Journal(journal)).expect("no engine error");
        assert_eq!(from_journal.name(), "unknown", "{from_journal:?}");
        let [_, _, unshown] = end_tests(state, word, claim, None);
        assert_eq!(unshown.name(), "unknown", "{unshown:?}");
        digests.insert(state.digest(ctx));
    }
    assert_eq!(digests.len(), 2, "two configurations");
}

/// The `[left, right]` heights of a row of JI.6's pose table.
fn heights_of(row: &Value) -> [i64; 2] {
    let pair = field(row, "heights").as_array().expect("heights");
    [pair[0].as_i64().unwrap(), pair[1].as_i64().unwrap()]
}

/// The exact Cayley rotation with parameter `omega` at cap 0, as a free-mode twist.
fn cayley(omega: [Q5; 3]) -> Twist {
    Twist::from_record(ctx(), &cayley_record(ctx(), 0, &omega)).expect("an exact rotation fixing the pole")
}

/// CT-LB3-03 (part: the kernel half of "in free mode, heights (0,0) do not imply the lattice, and domain IDs come from
/// exact coset tests", with LB3.1's "a lattice test by heights holds only on Γ(Λ)" on two menu-reached states; the
/// library entry runs in `tests/library.rs`. Not run here: the agreement of heights and domain IDs with
/// `trees.py` on ENG-0J item 8's states and H6030, which M5's `tests/test_jumbling_rust_candidate.py` runs on the same
/// kernel API (CT-KN2-02: `assert_heights`, called by `FixtureComparisonTests` and `H6030Tests`) and this test does not
/// repeat. The sticker-test sentence runs in the next test).
///
/// On the states after 12 records of the I_a and S4 journals, a pose has heights (0,0) exactly when its domain ID is
/// the lattice's, and the pieces at heights (0,0) are exactly the pieces on the lattice. In free mode the Cayley
/// rotation ω = (1/2, 0, 0) at cap 0 (a rotation by the angle of the 3-4-5 triangle) reads heights (0,0) and lies
/// outside K⁺: every piece then reads heights (0,0) while the moved pieces are off the lattice, and only the domain
/// ID tells them apart. Over a set of exact rotations inside and outside K⁺, two have the same domain ID exactly when
/// A⁻¹B lies in K⁺, decided by the kernel's exact membership test.
#[test]
fn ct_lb3_03_heights_zero_do_not_imply_the_lattice_in_free_mode() {
    let ctx = ctx();
    let t = tables(ctx).expect("the observation tables");

    // On Γ(Λ) the lattice test by heights holds.
    for name in ["I_a", "S4"] {
        let state = fixture(name).after(12);
        let facts = heights(ctx, &state).expect("heights");
        let lattice = text(&facts, "lattice_key");
        assert_eq!(lattice, t.lattice_key());
        let mut at_zero = 0;
        let poses = field(&facts, "poses").as_object().expect("poses");
        assert!(poses.len() > 2, "{name}: several pose classes");
        for row in poses.values() {
            let zero = heights_of(row) == [0, 0];
            assert_eq!(zero, text(row, "domain") == lattice, "{name}: heights (0,0) exactly on the lattice domain");
            at_zero += if zero { int(row, "count") } else { 0 };
        }
        let off = state.off_lattice_count() as i64;
        assert!(off > 0, "{name}: pieces off the lattice");
        assert_eq!((int(&facts, "off"), at_zero), (off, NP as i64 - off), "{name}");
    }

    // Free mode: heights (0,0) off the lattice.
    let half = || Q5::of(1, 0, 2);
    let twist = cayley([half(), Q5::zero(), Q5::zero()]);
    assert_eq!(twist.kidx, None, "the rotation lies outside K⁺");
    let m: &Mat4 = &twist.matrix;
    let (left, right, _, _) = t.tree_facts(m).expect("tree facts");
    assert_eq!((left, right), (0, 0));
    assert_ne!(t.domain_id(m), t.lattice_key());
    let mut free = State::new(None);
    let outcome = free.apply(ctx, &twist, None, &[]).expect("no engine error");
    assert_eq!(outcome.status, Status::Admissible);
    let moved = outcome.moved() as i64;
    assert!(moved > 0);
    let facts = heights(ctx, &free).expect("heights");
    let poses = field(&facts, "poses").as_object().expect("poses");
    assert!(poses.values().all(|row| heights_of(row) == [0, 0]), "every piece reads heights (0,0)");
    assert_eq!(poses.values().map(|row| int(row, "count")).sum::<i64>(), NP as i64);
    let off: Vec<&Value> = poses.values().filter(|row| text(row, "domain") != t.lattice_key()).collect();
    assert_eq!(off.len(), 1, "one pose class off the lattice");
    assert_eq!((int(off[0], "count"), int(&facts, "off")), (moved, moved));
    assert_eq!(free.off_lattice_count() as i64, moved);
    assert_eq!(text(off[0], "domain"), t.domain_id(m));

    // Domain IDs are exact coset tests: equal exactly when A⁻¹B lies in K⁺.
    let k = |index: u16| ctx.kplus.matrix(index, &ctx.model).clone();
    let other = cayley([Q5::zero(), half(), Q5::zero()]);
    let m2: &Mat4 = &other.matrix;
    let set =
        [identity4(), k(1), m.clone(), matmul(m, &k(5)), matmul(&k(3), m), m2.clone(), matmul(m, m), matmul(m2, &k(9))];
    let ids: Vec<String> = set.iter().map(|rotation| t.domain_id(rotation)).collect();
    assert_eq!((ids[0].as_str(), ids[1].as_str()), (t.lattice_key(), t.lattice_key()));
    assert_eq!(ids[2], ids[3], "M and M·k share a coset");
    let mut differing = 0;
    for (i, a) in set.iter().enumerate() {
        for (j, b) in set.iter().enumerate() {
            let same_coset = ctx.kplus.index_of_matrix(&matmul(&transpose(a), b), &ctx.model).is_some();
            assert_eq!(ids[i] == ids[j], same_coset, "rotations {i} and {j}");
            differing += usize::from(!same_coset);
        }
    }
    assert!(differing > 0, "the set meets more than one coset");
}

/// The number of pieces at left height `left`, summed from JI.6's per-pose table.
fn at_left_height(state: &State, left: i64) -> i64 {
    let facts = heights(ctx(), state).expect("heights");
    let rows = field(&facts, "poses").as_object().expect("poses");
    rows.values().filter(|row| heights_of(row)[0] == left).map(|row| int(row, "count")).sum()
}

/// CT-LB3-03 (part: "Φ = 0 with height-2 pieces does not pass the sticker test", on M8's `levels::sticker_test`; the
/// library entry runs in `tests/library.rs`).
///
/// After the first record of the I_a journal, and after 12 records of the I_a and S4 journals, Φ is 0 while pieces sit
/// at left height 2, the largest left height there, so no piece adds to Φ. The sticker test answers no on each, with
/// the off-lattice count as its evidence: a piece at height 2 is off the lattice. Solved, every piece is at height 0,
/// Φ is 0, and the sticker test answers yes.
#[test]
fn ct_lb3_03_phi_zero_with_height_two_pieces_does_not_pass_the_sticker_test() {
    let ctx = ctx();
    for (name, count) in [("I_a", 1), ("I_a", 12), ("S4", 12)] {
        let state = fixture(name).after(count);
        assert_eq!(phi_and_peak(&state), (0, 2), "{name} after {count}: Φ and the largest left height");
        assert!(at_left_height(&state, 2) > 0, "{name} after {count}: pieces at height 2");
        let verdict = levels::sticker_test(ctx, &state).expect("no engine error");
        let Verdict::No(evidence) = &verdict else { panic!("{name} after {count}: {verdict:?}") };
        assert_eq!(
            (text(evidence, "fact"), int(evidence, "off")),
            ("off_lattice", state.off_lattice_count() as i64),
            "{name} after {count}"
        );
    }
    let solved = fixture("I_a").solved();
    assert_eq!((phi_and_peak(&solved), at_left_height(&solved, 0)), ((0, 0), NP as i64));
    assert!(matches!(levels::sticker_test(ctx, &solved).expect("no engine error"), Verdict::Yes(_)));
}

/// Φ = Σ max(0, h − 2) over the left heights and the largest left height, summed from JI.6's per-pose table.
fn phi_and_peak(state: &State) -> (i64, i64) {
    let facts = heights(ctx(), state).expect("heights");
    let (mut phi, mut peak) = (0, 0);
    for row in field(&facts, "poses").as_object().expect("poses").values() {
        let left = heights_of(row)[0];
        phi += int(row, "count") * (left - 2).max(0);
        peak = peak.max(left);
    }
    (phi, peak)
}

/// LB3.7's chronological observations of an admissible literal word, recomputed apart from the kernel's batch: each
/// letter is applied by itself and Φ and the peak are summed from the per-pose height table of every prefix state.
/// Returns the peak (start included), the excursion, tameness and the end state.
fn recomputed(start: &State, letters: &[Letter]) -> (i64, i64, bool, State) {
    let mut work = start.clone();
    let (start_phi, mut peak) = phi_and_peak(&work);
    let (mut top, mut previous, mut tame) = (start_phi, start_phi, true);
    for (index, letter) in letters.iter().enumerate() {
        assert_eq!(play(&mut work, letter), Status::Admissible, "letter {index}");
        let (phi, max) = phi_and_peak(&work);
        tame &= phi <= previous;
        previous = phi;
        top = top.max(phi);
        peak = peak.max(max);
    }
    (peak, top - start_phi, tame, work)
}

/// LB3.8's step flag from the start and end states: the word is admissible, the unit lands, no lattice piece is
/// lifted, and every other off piece lands or keeps its exact pose.
fn step_flag(start: &State, end: &State, unit: &[u32], admissible: bool) -> bool {
    let unit: HashSet<usize> = unit.iter().map(|&p| p as usize).collect();
    let lands = unit.iter().all(|&p| end.is_lattice_piece(p));
    let lifted = (0..NP).any(|p| start.is_lattice_piece(p) && !end.is_lattice_piece(p));
    let others_keep = (0..NP)
        .filter(|p| !start.is_lattice_piece(*p) && !unit.contains(p))
        .all(|p| end.is_lattice_piece(p) || end.pose_of(p) == start.pose_of(p));
    admissible && lands && !lifted && others_keep
}

/// The integers of a JSON array.
fn ints(value: &Value) -> Vec<i64> {
    value.as_array().expect("an array").iter().map(|v| v.as_i64().expect("an integer")).collect()
}

/// The change of N_c under each item of the pinned menu at cap `cap` from `state`, in pinned order, each read by
/// JI.6's release check of that one letter.
fn changes(fixture: &Fixture, state: &State, cap: i64) -> Vec<i64> {
    (0..fixture.menu.items.len() as i32)
        .map(|item| {
            let letter = fixture.letters(&[[cap as i32, item]]).remove(0);
            int(&release_check(ctx(), state, &letter, None, None).expect("a release check"), "delta_N_c")
        })
        .collect()
}

/// Whether cap `cap` is blocked or closed on `state`, by JI.6's release check of the identity item there: a blocked cap
/// leaves the change of N_c undefined, and a closed cap has N_c = 0.
fn blocked_or_closed(fixture: &Fixture, state: &State, cap: i64) -> bool {
    let letter = fixture.letters(&[[cap as i32, 0]]).remove(0);
    let check = release_check(ctx(), state, &letter, None, None).expect("a release check");
    is_null(&check, "delta_N_c") || int(field(&check, "rim_before"), "N_c") == 0
}

/// The pinned tie rule, recomputed: the item of the lowest value, then of the smaller pinned index; with the number of
/// items that reach the lowest value.
fn lowest(values: &[i64]) -> (i64, usize) {
    let low = *values.iter().min().expect("items");
    let first = values.iter().position(|&value| value == low).expect("the lowest value");
    (first as i64, values.iter().filter(|&&value| value == low).count())
}

/// CT-LB3-05 and CT-BND-17 (whole with the other parts: this is the kernel half, on M8's `observe::cuts::repair_list`,
/// JI.12, pull request 176. The checker half, the built-in column's repair-list exception, is `c600-check`'s
/// `Row::RepairList` (LP2's pull request 229, `c600-check/tests/exceptions.rs`). The library entry `jumble_repair`
/// (pull request 321, on the inspector entries' host bridge and tests of pull requests 308 and 314) reads the named
/// cap's list in neutral order (`tests/ct_lb3_07.rs`, `tests/rows.rs`). LP2's job that names its cap through the
/// command layer (KN5), with BND.2's wording of an empty list and no key that skips caps with an empty list, is pull
/// request 326 (`c600-command/tests/repair_list.rs`), and pull request 339 runs it beside the entry at the layer's head
/// (`tests/jumble_layer_repair.rs`)).
///
/// After the first two records of the I_a journal, caps 57 and 86 are the misaligned caps. The list at the named cap 57
/// names that cap, the pinned menu and its order, the tie rule and the input digest. It completes with one outcome per
/// item x other than the identity, in pinned order, and meeting cap d, in cap-ID order (here cap 86 only). Its rows are
/// the outcomes whose delta is negative, in the same x-then-d order: the deltas rise and fall from row to row, each row
/// is five integers with no mark, and no field's name ranks, recommends or skips. Every outcome is also read apart from
/// the list: a pair with a delta has the change of N of its own word x, y, z, read by the word check, so the rows are
/// the pairs whose own word lowers N; a pair with no delta has its reason by JI.6's release checks (d blocked or closed
/// after x, no item lowering N_d, or c blocked or closed after x and y). For item 4, y and z are recomputed apart from
/// the list with JI.6's release check of every item: both choices tie, the list takes the smaller pinned index, and the
/// delta sums the three changes of the own cuts. The other pairs' y and z are the list's: recomputing them takes the
/// release check of every item twice per pair. A row whose z is the identity item has the delta of its two-letter word
/// x, y. After the first record alone, no cap meeting cap 57 is misaligned, so the list completes empty, while the
/// one-letter word that undoes the record lowers N: an empty list speaks only of the pairs at its cap. A stopped list
/// has no rows, also with no outcomes, so only a completed list is empty. A cap outside 0..599 is refused with no
/// outcomes; a closed cap, a blocked cap and free mode are errors with no outcomes.
#[test]
fn ct_lb3_05_the_repair_list_runs_at_a_named_cap_in_neutral_order() {
    let ctx = ctx();
    let fixture = fixture("I_a");
    let state = fixture.after(2);
    assert_eq!(fixture.menu.items[0].1, identity4(), "item 0 is the identity");
    let items = fixture.menu.items.len();
    let rotations: Vec<i64> =
        (1..items).filter(|&k| fixture.menu.items[k].1 != identity4()).map(|k| k as i64).collect();

    // The misaligned caps, and a blocked cap, by the rim summary.
    let summary = rim_summary(ctx, &mut state.clone(), None, None).expect("a rim summary");
    let caps = field(&summary, "rows").as_array().expect("rows");
    let open = |row: &&Value| flag(row, "blocked") == Some(false);
    let misaligned: Vec<i64> =
        caps.iter().filter(open).filter(|row| int(row, "N_c") > 0).map(|row| int(row, "cap")).collect();
    assert_eq!(misaligned, [57, 86]);
    let blocked = caps.iter().find(|row| flag(row, "blocked") == Some(true)).map(|row| int(row, "cap"));
    let blocked = blocked.expect("a blocked cap");

    // The list at the named cap 57.
    let list = repair_list(ctx, &state, 57, None, None, None).expect("no engine error");
    assert_eq!((text(&list, "status"), text(&list, "input_digest")), ("completed", state.digest(ctx).as_str()));
    assert!(is_null(&list, "message") && is_null(&list, "by"));
    let parameters = field(&list, "parameters");
    assert_eq!(int(parameters, "cap"), 57, "the list names its cap");
    assert_eq!(text(parameters, "tie_rule"), "lowest value, then smaller pinned index");
    assert_eq!(
        (text(parameters, "menu_identity"), text(parameters, "order_digest")),
        (fixture.menu.identity.as_str(), fixture.menu.order.as_str())
    );
    let coverage = field(&list, "coverage");
    assert_eq!(
        (ints(field(coverage, "meeting_caps")), ints(field(coverage, "items_done"))),
        (vec![86], rotations.clone())
    );
    let outcomes = field(&list, "outcomes").as_array().expect("outcomes");
    assert_eq!(int(coverage, "pairs_tried"), outcomes.len() as i64);
    let pairs: Vec<[i64; 2]> = outcomes
        .iter()
        .map(|outcome| {
            let outcome = outcome.as_array().expect("an outcome");
            [outcome[0].as_i64().expect("x"), outcome[1].as_i64().expect("d")]
        })
        .collect();
    assert_eq!(pairs, rotations.iter().map(|&x| [x, 86]).collect::<Vec<_>>(), "x in pinned order, then d");

    // The rows: the outcomes that lower N, in the same order, unranked.
    let lowering: Vec<Vec<i64>> = outcomes
        .iter()
        .filter_map(|outcome| {
            let outcome = outcome.as_array().expect("an outcome");
            let (delta, chosen) = (outcome[2].as_i64()?, outcome[3].as_array()?);
            let (x, d) = (outcome[0].as_i64().expect("x"), outcome[1].as_i64().expect("d"));
            (delta < 0).then(|| vec![x, d, chosen[0].as_i64().expect("y"), chosen[1].as_i64().expect("z"), delta])
        })
        .collect();
    let rows: Vec<Vec<i64>> =
        field(&list, "rows").as_array().expect("a completed list has rows").iter().map(ints).collect();
    assert_eq!(rows, lowering, "the rows are the outcomes that lower N, in their order");
    assert!(rows.len() > 2 && rows.len() < outcomes.len(), "{} rows of {} outcomes", rows.len(), outcomes.len());
    assert!(rows.iter().all(|row| row.len() == 5), "a row is x, d, y, z and delta, with no mark");
    let deltas: Vec<i64> = rows.iter().map(|row| row[4]).collect();
    assert!(deltas.windows(2).any(|w| w[0] < w[1]) && deltas.windows(2).any(|w| w[0] > w[1]), "not ordered by delta");
    let mut names = BTreeSet::new();
    keys(&list, &mut names);
    for name in &names {
        for leak in ["recommend", "suggest", "next", "skip", "best", "rank", "score", "target"] {
            assert!(!name.contains(leak), "field `{name}`");
        }
    }

    // Every outcome apart from the list. A pair with a delta has the change of N of its own literal word x, y, z, read
    // by the word check, so the rows are the pairs whose own word lowers N, in the same order. A pair with no delta has
    // its reason read by JI.6's release checks: d blocked or closed after x, no item lowering N_d, or c blocked or
    // closed after x and y.
    let letter = |cap: i64, item: i64| fixture.letters(&[[cap as i32, item as i32]]).remove(0);
    let mut own_words = Vec::new();
    for outcome in outcomes {
        let outcome = outcome.as_array().expect("an outcome");
        let (x, d) = (outcome[0].as_i64().expect("x"), outcome[1].as_i64().expect("d"));
        match (outcome[2].as_i64(), outcome[3].as_array()) {
            (Some(delta), Some(chosen)) => {
                let (y, z) = (chosen[0].as_i64().expect("y"), chosen[1].as_i64().expect("z"));
                let word = fixture.letters(&[[57, x as i32], [d as i32, y as i32], [57, z as i32]]);
                assert_eq!(int(&checked(&state, &word, None, None), "delta_N"), delta, "pair ({x}, {d})");
                if delta < 0 {
                    own_words.push(vec![x, d, y, z, delta]);
                }
            }
            (None, None) => {
                let mut after_x = state.clone();
                assert_eq!(play(&mut after_x, &letter(57, x)), Status::Admissible, "item {x}");
                match outcome[3].as_str().expect("a reason") {
                    "d_blocked_or_closed" => assert!(blocked_or_closed(&fixture, &after_x, d), "pair ({x}, {d})"),
                    "d_no_drop" => {
                        assert!(changes(&fixture, &after_x, d).iter().all(|&change| change >= 0), "pair ({x}, {d})")
                    }
                    "c_blocked_or_closed" => {
                        let y = lowest(&changes(&fixture, &after_x, d)).0;
                        let mut after_xy = after_x.clone();
                        assert_eq!(play(&mut after_xy, &letter(d, y)), Status::Admissible, "pair ({x}, {d})");
                        assert!(blocked_or_closed(&fixture, &after_xy, 57), "pair ({x}, {d})");
                    }
                    reason => panic!("pair ({x}, {d}): the reason {reason}"),
                }
            }
            _ => panic!("pair ({x}, {d}): a delta without its choices, or choices without a delta"),
        }
    }
    assert_eq!(rows, own_words, "the rows are the pairs whose own word lowers N, in their order");

    // The tie rule, recomputed for item 4 with the release check of every item at d after x and at c after x and y.
    let row = rows.iter().find(|row| row[0] == 4).expect("a row for item 4");
    let (x, d, y, z, delta) = (row[0], row[1], row[2], row[3], row[4]);
    let mut after_x = state.clone();
    assert_eq!(play(&mut after_x, &letter(57, x)), Status::Admissible);
    let at_d = changes(&fixture, &after_x, d);
    let mut after_xy = after_x.clone();
    assert_eq!(play(&mut after_xy, &letter(d, y)), Status::Admissible);
    let at_c = changes(&fixture, &after_xy, 57);
    let ((lowest_y, ties_y), (lowest_z, ties_z)) = (lowest(&at_d), lowest(&at_c));
    assert_eq!((y, z), (lowest_y, lowest_z), "the lowest value, then the smaller pinned index");
    assert!(ties_y > 1 && ties_z > 1, "both choices tie: {ties_y} and {ties_z} items");
    let x_change = int(&release_check(ctx, &state, &letter(57, x), None, None).expect("a release check"), "delta_N_c");
    assert_eq!(x_change + at_d[y as usize] + at_c[z as usize], delta, "delta sums the three changes of the own cuts");
    let three = fixture.letters(&[[57, x as i32], [d as i32, y as i32], [57, z as i32]]);
    assert_eq!(int(&checked(&state, &three, None, None), "delta_N"), delta, "and is the change of N of x, y, z");
    // A row whose z is the identity: its two-letter word x, y has the row's delta.
    let short = rows.iter().find(|row| row[3] == 0).expect("a row whose z is the identity item");
    let two = fixture.letters(&[[57, short[0] as i32], [short[1] as i32, short[2] as i32]]);
    assert_eq!(int(&checked(&state, &two, None, None), "delta_N"), short[4], "the two-letter word x, y");

    // A stopped list keeps its outcomes as coverage and has no rows, even with no outcomes.
    let budget = Some("KN7:budget.kernel_cost");
    let stops = [
        ("cancelled before its first item", None, Some(0), "cancelled", None, 0),
        ("cut off at no pair", Some(0), None, "cut_off", budget, 0),
        ("cut off after one pair", Some(1), None, "cut_off", budget, 1),
    ];
    for (name, max_pairs, cancel_after, status, by, tried) in stops {
        let stopped = repair_list(ctx, &state, 57, max_pairs, cancel_after, None).expect("no engine error");
        assert_eq!((text(&stopped, "status"), field(&stopped, "by").as_str()), (status, by), "{name}");
        assert!(is_null(&stopped, "rows"), "{name}: no rows, so never an empty list");
        assert_eq!(field(&stopped, "outcomes").as_array().expect("outcomes")[..], outcomes[..tried], "{name}");
        assert_eq!(int(field(&stopped, "parameters"), "cap"), 57, "{name}");
    }

    // After the first record alone the list completes empty; a word outside its repair family still lowers N.
    let first = fixture.after(1);
    let empty = repair_list(ctx, &first, 57, None, None, None).expect("no engine error");
    assert_eq!(text(&empty, "status"), "completed");
    assert!(ints(field(&empty, "rows")).is_empty() && ints(field(&empty, "outcomes")).is_empty(), "an empty list");
    let coverage = field(&empty, "coverage");
    assert_eq!((ints(field(coverage, "meeting_caps")), ints(field(coverage, "items_done"))), (vec![], rotations));
    let record = Twist::from_record(ctx, &fixture.records[0]).expect("the first record");
    let at_57 = fixture.menu.for_cap(ctx, 57).expect("the menu at cap 57");
    let item = at_57.iter().position(|twist| twist.matrix == record.matrix).expect("a letter of the menu") as i32;
    assert_eq!(record.grip, 57);
    let undo = checked(&first, &fixture.letters(&[[57, fixture.inverse(item)]]), None, None);
    assert_eq!(text(&undo, "end_digest"), fixture.solved().digest(ctx), "the word undoes the record");
    assert!(int(&undo, "delta_N") < 0, "and lowers N, outside the list's family");

    // A cap outside the model is refused before anything is read; a closed cap, a blocked cap and free mode are errors.
    for cap in [600, -1] {
        let refused = repair_list(ctx, &state, cap, None, None, None).expect("no engine error");
        assert_eq!((text(&refused, "status"), text(&refused, "code")), ("refused", codes::NAMED_OBJECT_INVALID));
        assert_eq!((text(&refused, "argument"), ints(field(&refused, "supplied"))), ("cap", vec![cap]));
        assert!(refused.get("outcomes").is_none() && refused.get("rows").is_none(), "cap {cap}: nothing is read");
    }
    let errors = [
        (fixture.solved(), 57, "cap 57 is closed (N_c = 0), not misaligned".to_owned()),
        (state.clone(), blocked, format!("cap {blocked} is blocked or uncertain")),
        (State::new(None), 57, "free mode pins no menu, so a repair list has no pinned order".to_owned()),
    ];
    for (start, cap, message) in errors {
        let answer = repair_list(ctx, &start, cap, None, None, None).expect("no engine error");
        assert_eq!((text(&answer, "status"), text(&answer, "message")), ("error", message.as_str()));
        assert_eq!(int(field(&answer, "parameters"), "cap"), cap, "{message}");
        assert!(is_null(&answer, "rows") && ints(field(&answer, "outcomes")).is_empty(), "{message}: no outcomes");
    }
}

/// CT-LB3-06 (part: the kernel half, on exact word fixtures in the pinned I_a menu; the library entry, with Net and
/// Strict protection of a whole word from M8's `levels::derive`, runs in `tests/library.rs`. Here "no protection
/// conflict" is a run with no protected piece).
///
/// Prefix peak, excursion and tameness of three literal words are recomputed apart from the kernel's batch and equal
/// both the prefix observations' final claims and the whole-word check's: the first 35 letters of H6030 from solved
/// (the last letter raises Φ, so the word has a positive excursion and is not tame); from its end, the last letter's
/// inverse and the letter again (zero excursion, not tame, and the end is the start: the endpoint alone certifies
/// neither); and the inverse alone (tame). The step flag is recomputed from the start and end states for a named unit
/// on two words: one that lands the unit (true) and one that is admissible and lifts lattice pieces (false). The false
/// flag refuses nothing: the check reports the word admissible, its prefix observations complete, and each literal
/// letter applies.
///
/// What "separately" covers: the recomputation shares the kernel's per-pose height table (`heights`), its lattice test
/// (`State::is_lattice_piece`) and `State::apply`; the sums, maxima, tameness and the step flag's conditions are
/// computed here. The heights themselves are checked against `trees.py` by M5's `assert_heights` in
/// `tests/test_jumbling_rust_candidate.py`.
#[test]
fn ct_lb3_06_peak_excursion_tameness_and_the_step_flag_are_recomputed_separately() {
    let ctx = ctx();
    let fixture = fixture("I_a");
    let pairs = h6030(35);
    let [cap, item] = pairs[34];
    let back = [cap, fixture.inverse(item)];
    let rising = fixture.letters(&pairs);
    let raised = recomputed(&fixture.solved(), &rising).3;
    let words: [(&str, State, Vec<Letter>, (bool, bool)); 3] = [
        ("H6030[..35] from solved", fixture.solved(), rising, (true, false)),
        ("a⁻¹,a at the raised state", raised.clone(), fixture.letters(&[back, [cap, item]]), (false, false)),
        ("a⁻¹ at the raised state", raised.clone(), fixture.letters(&[back]), (false, true)),
    ];
    for (name, start, letters, (rises, tame_expected)) in &words {
        let (peak, excursion, tame, end) = recomputed(start, letters);
        assert_eq!((excursion > 0, tame), (*rises, *tame_expected), "{name}");
        let end = end.digest(ctx);
        let (prefixes, kept) = observed(start, letters);
        assert_eq!((flag(&prefixes, "complete"), kept.len()), (Some(true), letters.len()), "{name}");
        let claims = field(&prefixes, "final");
        assert_eq!(
            (
                int(claims, "peak_left_height"),
                int(claims, "excursion"),
                flag(claims, "tame"),
                text(claims, "end_digest")
            ),
            (peak, excursion, Some(tame), end.as_str()),
            "{name}: the prefix observations' final claims"
        );
        let check = checked(start, letters, None, None);
        assert_eq!(
            (
                int(&check, "peak_left_height"),
                int(&check, "excursion"),
                flag(&check, "tame"),
                text(&check, "end_digest")
            ),
            (peak, excursion, Some(tame), end.as_str()),
            "{name}: the whole-word check"
        );
        assert!(is_null(&check, "step_flag"), "{name}: no unit is named, so the flag is undefined");
    }
    let (peak, _, _, _) = recomputed(&words[1].1, &words[1].2);
    assert!(peak > 2, "the raised state holds pieces above height 2");
    assert_eq!(recomputed(&words[1].1, &words[1].2).3.digest(ctx), raised.digest(ctx), "a⁻¹,a ends at its start");

    // The step flag. From solved, letter (0, a) lifts one unit; a letter at another cap, disjoint from it, lifts a
    // second group. The named unit is the first.
    let a = fixture.menu.for_cap(ctx, 0).expect("the menu at cap 0").iter().position(|t| t.kidx.is_none());
    let a = a.expect("a letter outside K⁺") as i32;
    let mut start = fixture.solved();
    let first = start.apply(ctx, &fixture.letters(&[[0, a]])[0].1, None, &[]).expect("no engine error");
    assert_eq!(first.status, Status::Admissible);
    let unit = first.inside.clone();
    let lands = fixture.letters(&[[0, fixture.inverse(a)]]);
    let mut second = None;
    for cap in 1..600 {
        let mut work = start.clone();
        let outcome = work.apply(ctx, &fixture.letters(&[[cap, a]])[0].1, None, &[]).expect("no engine error");
        let disjoint = outcome.inside.iter().all(|piece| unit.binary_search(piece).is_err());
        if outcome.status == Status::Admissible && disjoint && play(&mut work.clone(), &lands[0]) == Status::Admissible
        {
            second = Some((cap, work));
            break;
        }
    }
    let (second_cap, with_others) = second.expect("a second cap disjoint from the unit");
    start = with_others;
    assert!(start.off_lattice_count() > unit.len(), "other pieces are off the lattice");
    let lifts = ((second_cap + 1)..600)
        .map(|cap| fixture.letters(&[[cap, a]]))
        .find(|letters| {
            let mut work = start.clone();
            play(&mut work, &letters[0]) == Status::Admissible && work.off_lattice_count() > start.off_lattice_count()
        })
        .expect("an admissible letter that lifts lattice pieces");
    for (name, letters, expected) in [("the unit lands", &lands, true), ("lattice pieces are lifted", &lifts, false)] {
        let (_, _, _, end) = recomputed(&start, letters);
        let check = checked(&start, letters, Some(&unit), None);
        assert_eq!(text(&check, "status"), "ok", "{name}");
        assert_eq!(flag(&check, "admissible"), Some(true), "{name}");
        assert!(is_null(&check, "failing_letter_index"), "{name}");
        assert_eq!(flag(&check, "step_flag"), Some(step_flag(&start, &end, &unit, true)), "{name}");
        assert_eq!(flag(&check, "step_flag"), Some(expected), "{name}");
        assert_eq!(text(&check, "end_digest"), end.digest(ctx), "{name}: each literal letter applied");
        let (prefixes, _) = observed(&start, letters);
        assert_eq!(flag(&prefixes, "complete"), Some(true), "{name}");
        assert!(is_null(&prefixes, "first_refused"), "{name}: a false flag refuses no letter");
    }
    let check = checked(&start, &lifts, Some(&unit), None);
    assert!(int(&check, "lattice_pieces_lifted_off") > 0 && flag(&check, "unit_landed") == Some(false));
}

/// The engine side of a run of the tool: each proposal is read as a literal jumbling word and checked on the kernel
/// from the host's state, which no check changes.
struct Checker {
    state: State,
    menu: Arc<Menu>,
    proposed: Vec<Vec<[u32; 2]>>,
    checks: Vec<Result<Value, WordError>>,
}

impl Host for Checker {
    fn tariff(&mut self, _: &Request) -> Result<RowTariff, &'static str> {
        Ok(RowTariff { kernel_cost: 1, result_bound: 4096 })
    }

    fn perform(&mut self, request: &Request) -> Result<c600_run::value::Value, &'static str> {
        match request {
            Request::ProposeMenu { letters, menu, .. } => {
                let identity = word::menu_identity(&ctx().identity(Some(&self.menu)));
                assert_eq!(*menu, &identity);
                let flat: Vec<i32> = letters.iter().flatten().map(|&i| i as i32).collect();
                let cap = letters.first().map(|&[cap, _]| cap as usize);
                let check =
                    word::letters(ctx(), &self.menu, &flat).map(|letters| checked(&self.state, &letters, None, cap));
                self.proposed.push(letters.to_vec());
                self.checks.push(check);
                Ok(c600_run::value::Value::receipt(vec![("id", c600_run::value::Value::text("preview-1"))]))
            }
            _ => Err("the jumbling tool reads no state"),
        }
    }

    fn sink(&mut self, _: &Sink, _: &c600_run::value::Value, _: &[u8], _: Option<&c600_run::step::Operation>) -> Result<(), &'static str> {
        Err("the jumbling tool writes nothing")
    }
}

/// Every key of an answer, at any depth, apart from the pose keys of JI.6's pose table.
fn keys(value: &Value, out: &mut BTreeSet<String>) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                if key == "poses" {
                    out.insert(key.clone());
                    for row in child.as_object().into_iter().flat_map(|rows| rows.values()) {
                        keys(row, out);
                    }
                } else {
                    out.insert(key.clone());
                    keys(child, out);
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|item| keys(item, out)),
        _ => {}
    }
}

/// Whether a value holds a list of lists: the shape of a word, a list of letters or a table of outcomes.
fn holds_a_table(value: &Value) -> bool {
    match value {
        Value::Array(items) => items.iter().any(|item| !matches!(item, Value::Int(_))),
        Value::Object(map) => map.values().any(holds_a_table),
        _ => false,
    }
}

/// Parts of a field name that would name a recommendation, a next cap, a ranking or a correction.
const LEAKS: [&str; 9] = ["recommend", "suggest", "next", "skip", "best", "rank", "correction", "repair", "target"];

/// CT-LB3-07 (part: the jumbling half, on the kernel: "named-word checks answer only their named word; no
/// recommendation, next-cap skip or correction combination leaks", checked on the whole-word check the tool's entries
/// reach and on the per-revision height and unit facts; the inspector library entries run as language code in
/// `tests/ct_lb3_07.rs`. The correction part runs in the last test of this file. Not run here: the per-revision rim
/// and survey rows' "no all-items outcome table", which `tests/ct_lb3_07.rs` runs).
///
/// A run of each entry proposes the word the solver named once, as given; read as literal letters, the kernel's check
/// answers for that word (P2-10 (a), draft `MenuWord`): the digest, length and cap belong to the named word (cap 0)
/// or twist (cap 7). The state is unchanged. The answer holds scalars, piece-ID lists and height counts only:
/// no word, no letter list and no table of outcomes, and no field's name is a recommendation, a next cap, a ranking
/// or a correction (a check of names, not of values). A refused word and the empty word have the same fields: a
/// refusal adds nothing, and with no cap named the cap and u fields are null. A word that is no sequence of letters is
/// not checked.
#[test]
fn ct_lb3_07_a_named_word_check_answers_only_its_named_word() {
    let ctx = ctx();
    let fixture = fixture("I_a");
    let outside = |cap: usize| {
        let twists = fixture.menu.for_cap(ctx, cap).expect("the menu at the cap");
        twists.iter().position(|t| t.kidx.is_none()).expect("a letter outside K⁺") as i32
    };
    let a = outside(0);
    let named = [[0, a], [0, fixture.inverse(a)]];
    let twist = [[7, outside(7)]];
    let start = fixture.solved();
    let digest = start.digest(ctx);
    let mut answers = Vec::new();
    let alphabet = Alphabet::of(ctx, &fixture.menu).unwrap().pinned().unwrap();
    for (entry, pairs) in [(CHECK_WORD, &named[..]), (CHECK_TWIST, &twist[..])] {
        let word: Vec<[u32; 2]> = pairs.iter().map(|&[cap, item]| [cap as u32, item as u32]).collect();
        let mut host =
            Checker { state: start.clone(), menu: fixture.menu.clone(), proposed: Vec::new(), checks: Vec::new() };
        let loaded = tool(entry).expect("the entry loads");
        let ran = loaded.run_menu(&word, &alphabet, "c8", "base", &mut host, &mut Store::default());
        assert_eq!(ran.expect("the run starts").shell.len(), 1, "{entry}: one proposal");
        assert_eq!(host.proposed, [word.clone()], "{entry}: the named word, once, as given");
        assert_eq!(host.state.digest(ctx), digest, "{entry}: a check changes nothing");
        let check = host.checks.pop().expect("one check").expect("the word is letters of the menu");
        let compact: Vec<String> = pairs.iter().map(|[cap, item]| format!("[{cap},{item}]")).collect();
        assert_eq!(text(&check, "word_digest"), sha256_hex(format!("[{}]", compact.join(",")).as_bytes()), "{entry}");
        assert_eq!(
            (int(&check, "letters"), int(&check, "cap")),
            (pairs.len() as i64, i64::from(pairs[0][0])),
            "{entry}"
        );
        assert_eq!((text(&check, "start_digest"), flag(&check, "admissible")), (&*digest, Some(true)), "{entry}");
        answers.push(check);
    }
    assert_eq!(text(&answers[0], "end_digest"), digest, "the named word a,a⁻¹ ends at solved");
    assert_ne!(text(&answers[1], "end_digest"), digest, "the named twist at cap 7 does not");

    // A refused word and the empty word have the same fields, and no answer holds a word or an outcome table.
    let state = fixture.after(12);
    let grips: Vec<usize> = (0..12).collect();
    let statuses = state.clone().survey(ctx, &grips, None).expect("a survey");
    let blocked = grips.iter().copied().find(|&g| statuses[g] == Status::Blocked).expect("a blocked cap") as i32;
    let refused = checked(&state, &fixture.letters(&[[blocked, a]]), None, None);
    assert_eq!((flag(&refused, "admissible"), int(&refused, "failing_letter_index")), (Some(false), 0));
    let empty = checked(&state, &[], None, None);
    for name in ["cap", "u_before", "u_after", "delta_u"] {
        assert!(is_null(&refused, name) && is_null(&empty, name), "no cap is named, so `{name}` is null");
    }
    answers.extend([refused, empty]);
    let fields = |value: &Value| {
        let mut out = BTreeSet::new();
        keys(value, &mut out);
        out
    };
    let facts = [heights(ctx, &state).expect("heights"), units(ctx, &state, None).expect("units")];
    for answer in &answers {
        assert_eq!(fields(answer), fields(&answers[0]), "every answer has the same fields");
        let lists = answer.as_object().expect("an answer").iter().filter(|(_, value)| holds_a_table(value));
        let lists: Vec<&str> = lists.map(|(key, _)| key.as_str()).collect();
        assert!(lists.is_empty(), "fields {lists:?} hold a list of lists");
    }
    for value in answers.iter().chain(&facts) {
        for key in fields(value) {
            for leak in LEAKS {
                assert!(!key.contains(leak), "field `{key}`");
            }
        }
    }

    // A word that is no sequence of letters of the menu is not checked.
    let items = fixture.menu.items.len();
    assert_eq!(word::letters(ctx, &fixture.menu, &[0]).err(), Some(WordError::Unpaired { integers: 1 }));
    assert_eq!(word::letters(ctx, &fixture.menu, &[600, 0]).err(), Some(WordError::Cap { index: 0, cap: 600 }));
    let off_menu = word::letters(ctx, &fixture.menu, &[0, a, 0, items as i32]).err();
    assert_eq!(off_menu, Some(WordError::Item { index: 1, item: items as i32, items }));
    assert_eq!(
        word::twist(ctx, &fixture.menu, &word::word_of(&named)).err(),
        Some(WordError::NotOneLetter { letters: 2 })
    );
    assert_eq!(word::twist(ctx, &fixture.menu, &[0, a]).expect("one letter").0, [0, i64::from(a)]);
}

/// CT-LB3-07 (part: the correction part, on the kernel: "no correction combination leaks through the inspector
/// entries", checked on LP2's `nu` and `correction_set_check` rows, the label checkpoint and the whole-word check the
/// tool's entries reach; the inspector library entries run as language code in `tests/ct_lb3_07.rs`).
///
/// The base is the retained word [1, 3, −5] followed by correction 2 under I_a, a witnessed lattice configuration whose
/// ν is correction 2's row. The solver selects correction 2 by its id, and a run of the word entry proposes its
/// literal word from the catalogue once, as given; the kernel's check answers for that word only: its letters, its
/// start at the base and its end at the retained word's configuration, with the fields of the empty word's check. The
/// ν row and the drafted check answer with ν's 45 values: the empty draft with ν itself, not a set that would cancel
/// it, and the solver's set with its predicted value. The label checkpoint's no carries ν and its source. No answer
/// holds a list of lists, and no field's name is a recommendation, a next cap, a ranking or a correction.
#[test]
fn ct_lb3_07_no_correction_combination_or_recommendation_leaks() {
    let ctx = ctx();
    let fixture = fixture("I_a");
    let catalogue = corrections::catalogue().expect("the catalogue reads");
    let base = played(&fixture, &[retained_word(), correction(&fixture, 2)].concat());
    let start = base.state().clone();
    let digest = start.digest(ctx);
    let reached = played(&fixture, &retained_word()).state().digest(ctx);
    let value = nu_of(&base);
    assert_eq!(&value, catalogue.lookup(2).expect("a shipped id").row());

    // P2-10 (a): the entry proposes the solver's named correction as a literal menu word, once and as given.
    let letters = catalogue.lookup(2).expect("a shipped id").letters();
    let named: Vec<[u32; 2]> = letters.iter().map(|&(cap, item)| [u32::from(cap), u32::from(item)]).collect();
    let alphabet = Alphabet::of(ctx, &fixture.menu).unwrap().pinned().unwrap();
    let mut host =
        Checker { state: start.clone(), menu: fixture.menu.clone(), proposed: Vec::new(), checks: Vec::new() };
    let loaded = tool(CHECK_WORD).expect("the entry loads");
    let ran = loaded.run_menu(&named, &alphabet, "c8", "base", &mut host, &mut Store::default());
    assert_eq!(ran.expect("the run starts").shell.len(), 1, "one proposal");
    assert_eq!(host.proposed, [named.clone()], "the named word, once, as given");
    assert_eq!(host.state.digest(ctx), digest, "a check changes nothing");
    let check = host.checks.pop().expect("one check").expect("the word is letters of the menu");
    assert_eq!((int(&check, "letters"), flag(&check, "admissible")), (named.len() as i64, Some(true)));
    assert_eq!((text(&check, "start_digest"), text(&check, "end_digest")), (&*digest, &*reached));
    let empty = checked(&start, &[], None, None);
    let fields = |value: &Value| {
        let mut out = BTreeSet::new();
        keys(value, &mut out);
        out
    };
    assert_eq!(fields(&check), fields(&empty), "the named word's check has the empty word's fields");

    // The rows answer with ν's 45 values; the label checkpoint's no with ν and its source.
    let drafted = |set: &[(u32, i64)]| {
        let answer = corrections::correction_set_check(ctx, Base::Snapshot(&base), set);
        match answer.expect("no engine error").expect("the check does not refuse") {
            Partial::Total(value) => value,
            other => panic!("the check is not total: {other:?}"),
        }
    };
    assert_eq!(drafted(&[]), value, "the empty draft is ν, not a set that cancels it");
    assert_eq!(drafted(&[(2, 1)]), NuVector::ZERO);
    let label = levels::label_checkpoint(ctx, base.state(), base.reachability(), Some(&value.values()))
        .expect("no engine error");
    let Verdict::No(label) = label else { panic!("a nonzero ν fails the label checkpoint: {label:?}") };
    assert_eq!(fields(&label), BTreeSet::from(["fact", "nu", "nu_source"].map(String::from)));
    for answer in [value.to_json(), drafted(&[]).to_json(), drafted(&[(2, 1)]).to_json()] {
        let Value::Array(values) = &answer else { panic!("ν is a list: {}", answer.canonical()) };
        assert!(values.len() == levels::NU_LEN && values.iter().all(|v| matches!(v, Value::Int(_))));
    }
    for answer in [&check, &empty, &label] {
        let lists = answer.as_object().expect("an answer").iter().filter(|(_, value)| holds_a_table(value));
        let lists: Vec<&str> = lists.map(|(key, _)| key.as_str()).collect();
        assert!(lists.is_empty(), "fields {lists:?} hold a list of lists");
        for key in fields(answer) {
            for leak in LEAKS {
                assert!(!key.contains(leak), "field `{key}`");
            }
        }
    }
}
