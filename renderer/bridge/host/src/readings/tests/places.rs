//! Where a macro can lie (`macro.places` and `macro.placed`, [`crate::readings::places`]): whose word a copy is, and what
//! becomes of the questions that wait. Each test is one case that must never happen. What the answers say is in
//! `tests/places.rs`, over the C interface.

use std::sync::mpsc::channel;

use c600_command::macros::{literal_digest, Alphabet};
use c600_command::RecordValue;
use c600_run::provenance::{self, Author, Json, Producer, Profile};
use c600_tools::tool;

use super::*;
use crate::readings::places::Laying;

/// A solve with the copies of its macros.
struct Laid(Solve, Laying);

impl Laid {
    fn over(solve: Solve) -> Laid {
        Laid(solve, Laying::default())
    }

    fn read(&mut self, request: &Value) -> Value {
        let Laid(solve, laying) = self;
        let beside = Beside { laying: laying.clone(), ..beside(&solve.effects, &solve.names) };
        answer(&mut solve.layer, beside, &request.canonical()).unwrap()
    }

    /// The answer once it is worked out, or the refusal.
    fn ended(&mut self, request: &Value) -> Value {
        let start = Instant::now();
        loop {
            let answer = self.read(request);
            if get(&answer, "value").get("pending") != Some(&Value::Bool(true)) {
                return answer;
            }
            assert!(start.elapsed() < Duration::from_secs(120), "{} never came", request.canonical());
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[track_caller]
    fn settled(&mut self, request: &Value) -> Value {
        let answer = self.ended(request);
        assert_eq!(get(&answer, "refused"), &Value::Null, "{}", request.canonical());
        answer
    }

    /// The letters of the copy of `name`, version 1, under `rotation`.
    fn copy(&mut self, name: &str, rotation: u64) -> Vec<i64> {
        let copy = self.settled(&placed(name, rotation));
        rows(&copy, "value.letters").iter().map(|letter| letter.as_i64().unwrap()).collect()
    }

    /// The program that is made of the copy of `name` under the rotation 512.
    fn source(&mut self, name: &str) -> String {
        get(&self.settled(&placed(name, 512)), "value.source").as_str().unwrap().to_owned()
    }

    /// Saves `word` as the macro `name`, which has `block` then.
    fn holds(&mut self, name: &str, word: &[i64], block: &str) {
        self.0.layer.run_handed_out(vec![literal(word)], block, None);
        self.0.save(name, recipe(word));
        assert_eq!(self.0.layer.record(&format!("macro/{name}")).unwrap().provenance, block);
    }

    /// Enters `letters` as the solver's own word and commits them: what the history says of whose they are.
    fn committed(&mut self, letters: &[i64]) -> Value {
        self.0.commit(letters);
        get(&rows(&self.0.value(&page("moves", 1, None)), "value.entries")[0], "origin").clone()
    }
}

fn placed(name: &str, rotation: u64) -> Value {
    json::object([("read", text("macro.placed")), ("macro", named(name, 1)), ("rotation", number(rotation))])
}

fn places(name: &str, position: u64) -> Value {
    json::object([
        ("read", text("macro.places")),
        ("macro", named(name, 1)),
        ("at", json::object([("position", number(position))])),
        ("limit", number(3)),
        ("after", Value::Null),
    ])
}

fn literal(letters: &[i64]) -> String {
    literal_digest(Alphabet::Full, letters)
}

/// Turns that move nearly every piece.
const WIDE: [i64; 23] = [
    1, 500, -900, 44, 1111, 7, -333, 621, 80, -1010, 250, 777, 90, -415, 1200, 3, -680, 555, 201, -1099, 360, 18, -840,
];

fn pending(answer: &Value) -> bool {
    get(answer, "value.pending") == &Value::Bool(true)
}

fn block_text(block: &Json) -> String {
    String::from_utf8(provenance::canonical(block)).unwrap()
}

/// The block of a word that a program made.
fn made(author: Author, profile: Profile) -> String {
    let (contract, checker, module) = (tool::contract(), Some(tool::checker()), c600_digest::sha256(b"a module\n"));
    let producer = Producer { contract, checker, author, module, entry: "run".into(), profile };
    block_text(&provenance::program(&producer, false, &[]))
}

fn made_by(author: Author) -> String {
    made(author, Profile::Solving)
}

fn made_in(profile: Profile) -> String {
    made(Author::Own, profile)
}

/// The block of a word that came from a file.
fn import() -> Json {
    provenance::import(&tool::contract(), b"a file")
}

/// Never: the turns of a copy pass for the solver's own when somebody else made the macro, also after a reopen; they are
/// told as another's than the turns of the macro itself ([`CommandLayer::macro_word`]); the program that is made of them
/// does not say whose they are; or the copy of a macro that the solver typed is called somebody else's.
#[test]
fn a_copy_is_the_word_of_whoever_made_the_macro() {
    let mut laid = Laid::over(Solve::new());
    laid.0.save("typed", recipe(&[3, -88]));
    let own = laid.copy("typed", 512);
    assert_ne!(own, [3, -88]);
    let typed = json::object([("kind", text("typed"))]);
    assert_eq!(laid.committed(&own), typed);
    assert_eq!(laid.source("typed").lines().filter(|line| line.starts_with('#')).count(), 1);
    assert!(!laid.source("typed").contains("parts"), "{}", laid.source("typed"));
    let module = c600_digest::sha256_hex(b"a module\n");
    let blocks = [
        (made_by(Author::Own), format!("the program `run` of the module {module}, author `own`")),
        (block_text(&import()), "a file that was brought in".to_owned()),
    ];
    let mut later = Vec::new();
    for ((name, word), (block, maker)) in [("mine", [5, 7, 9]), ("file", [17, 19, 21])].into_iter().zip(blocks) {
        laid.holds(name, &word, &block);
        let itself = laid.committed(&word);
        assert_ne!(itself, typed, "{name}");
        let copy = laid.copy(name, 512);
        assert_ne!(copy, word);
        assert_eq!(laid.committed(&copy), itself, "{name}");
        let source = laid.source(name);
        let told = source.lines().find(|line| line.starts_with('#')).unwrap();
        for part in [&*maker, &c600_digest::sha256_hex(block.as_bytes())] {
            assert!(told.contains(part), "{name}: {told}");
        }
        later.push((laid.copy(name, 77), itself));
    }
    let mut again = Laid::over(laid.0.reopened());
    for (copy, itself) in later {
        assert_eq!(again.committed(&copy), itself, "a copy that was handed out before the reopen");
    }
}

/// Never: a macro that the program does not take into a preview (BND.84, OV-5) is laid by hand, by its turns or by its
/// places, though its copy is a word that nobody refused before; the question goes to the thread; or the reason is
/// another than the one that the draft gives.
#[test]
fn a_macro_that_has_no_preview_is_not_laid_either() {
    let mut laid = Laid::over(Solve::new());
    let reader = workspace::install(&mut laid.0.layer);
    let theirs = made_by(Author::Imported);
    reader.keep(theirs.as_bytes());
    let over = |part: &str| {
        let mut block = import();
        let Json::Object(fields) = &mut block else { panic!("a block is an object") };
        let part = provenance::digest_ref("content", &c600_digest::sha256(part.as_bytes()));
        fields.insert("parts".into(), Json::List(vec![part]));
        block_text(&block)
    };
    // One that nobody has reads as unknown, which is refused as well.
    let blocks = [
        ("theirs", theirs.clone()),
        ("inside", over(&theirs)),
        ("lost", over("nobody has it")),
        ("nameless", made_by(Author::Unknown)),
        ("research", made_in(Profile::Research)),
        ("authoring", made_in(Profile::ToolAuthoring)),
    ];
    for (at, (name, block)) in blocks.into_iter().enumerate() {
        let word = [11 + at as i64, 113, 15];
        laid.holds(name, &word, &block);
        let draft = json::object([("draft", json::object([("macro", named(name, 1))]))]);
        let refused = laid.0.shell.invoke(&mut laid.0.layer, "operation.preview", draft).unwrap().status;
        let code = refused.code().expect("the draft takes it").to_owned();
        for request in [placed(name, 5), places(name, 115), placed(name, 5)] {
            let answer = laid.read(&request);
            assert_eq!(get(&answer, "value"), &Value::Null, "{name}");
            assert_eq!(get(&answer, "refused.code"), &text(&code), "{name}");
        }
        if ["theirs", "inside", "research", "authoring"].contains(&name) {
            assert_eq!(code, "LG3:capability.not_granted", "{name}");
        }
    }
    assert!(!laid.1.works(), "a refused macro has no thread");
}

/// Never: a damaged macro, one of another model or one that is too long for the frame to copy is laid anywhere.
#[test]
fn a_macro_that_cannot_be_used_has_no_place() {
    let mut laid = Laid::over(Solve::new());
    let change = |laid: &mut Laid, name: &str, field: &str, value: Value| {
        laid.0.save(name, recipe(&[3, -88]));
        let held = laid.0.layer.record(&format!("macro/{name}")).unwrap().clone();
        let mut fields = held.payload.as_object().unwrap().clone();
        fields.insert(field.into(), value);
        let changed = RecordValue { payload: Value::Object(fields), provenance: held.provenance };
        laid.0.layer.fault_replace_record(&format!("macro/{name}"), changed);
    };
    change(&mut laid, "damaged", "letters", letters(&[3, -87]));
    let mut identity = laid.0.layer.record("macro/damaged").unwrap().payload.get("identity").unwrap().clone();
    let Value::Object(fields) = &mut identity else { panic!("an identity is an object") };
    let model = fields.values_mut().find(|value| value.as_str().is_some_and(|text| text.len() == 64)).unwrap();
    *model = text(&"0".repeat(64));
    change(&mut laid, "foreign", "identity", identity);
    change(&mut laid, "empty", "letters", list([]));
    change(&mut laid, "unread", "letters", list([text("3")]));
    change(&mut laid, "longest", "letters", list((0..150_001).map(|_| Value::Int(3))));
    for name in ["damaged", "foreign", "empty", "unread", "longest"] {
        for mut request in [placed(name, 5), places(name, 115)] {
            let Value::Object(fields) = &mut request else { panic!("a request is an object") };
            fields.insert("macro".into(), named(name, 2));
            let answer = laid.ended(&request);
            assert_eq!(get(&answer, "value"), &Value::Null, "{name}");
            let why = get(&answer, "refused.message").as_str().unwrap();
            assert!(why.starts_with("This macro"), "{name}: {why}");
        }
    }
}

/// Never: the questions of a macro that is drawn over the puzzle pile up, the newest waits for all the others, or one that
/// was dropped never comes.
#[test]
fn the_newest_question_goes_first_and_none_is_lost() {
    let mut laid = Laid::over(Solve::new());
    laid.0.save("wide", recipe(&WIDE));
    let (at_work, seen) = channel();
    let (go_on, wait) = channel::<()>();
    laid.1.watch(move |about, _| {
        at_work.send(about).unwrap();
        // Only the first question is held. The channel is closed for the others.
        let _ = wait.recv();
    });
    assert!(pending(&laid.read(&places("wide", 1_000))));
    assert_eq!(seen.recv().unwrap(), 1_000);
    for position in 1_001..1_040 {
        assert!(pending(&laid.read(&places("wide", position))));
    }
    drop(go_on);
    let newest = laid.settled(&places("wide", 1_039));
    assert!(!rows(&newest, "value.places").is_empty());
    assert_eq!(seen.recv().unwrap(), 1_039);
    for position in (1_032..1_039).rev() {
        assert_eq!(seen.recv().unwrap(), position, "only those that waited last");
    }
    // The ones before them were dropped, and come when they are asked again.
    assert!(pending(&laid.read(&places("wide", 1_001))));
    laid.settled(&places("wide", 1_001));
    assert_eq!(seen.try_iter().collect::<Vec<_>>(), [1_001]);
}

/// Never: the end of the solve waits until the places of a wide macro are worked out, or for the questions that wait.
#[test]
fn the_end_of_the_solve_stops_the_question_that_is_at_work() {
    let mut laid = Laid::over(Solve::new());
    // So many different turns that the lengths of the copies take long as well.
    let long: Vec<i64> = (0..600).map(|at| 1 + at * 131 % 1_200).collect();
    laid.0.save("wide", recipe(&long));
    // With this the macro itself is read, so that the next question is about its places alone.
    laid.settled(&places("wide", 1_000));
    let start = Instant::now();
    laid.settled(&places("wide", 1_001));
    let whole = start.elapsed();
    let (at_work, seen) = channel();
    laid.1.watch(move |_, goes_on| {
        at_work.send(()).unwrap();
        while goes_on() {
            std::thread::yield_now();
        }
    });
    for position in 1_002..1_009 {
        assert!(pending(&laid.read(&places("wide", position))));
    }
    seen.recv().unwrap();
    let start = Instant::now();
    drop(laid);
    let end = start.elapsed();
    assert!(end < whole / 4, "the end took {end:?}, and the places of one position {whole:?}");
    assert!(seen.try_recv().is_err(), "a question that waited was begun");
}

/// Never: a fault of the thread is kept as the answer, so that the macro has no place until the program starts again.
#[test]
fn a_question_whose_work_broke_can_be_asked_again() {
    let mut laid = Laid::over(Solve::new());
    laid.0.save("typed", recipe(&[3, -88]));
    let mut broken = false;
    laid.1.watch(move |_, _| {
        if !std::mem::replace(&mut broken, true) {
            panic!("the test breaks the first question");
        }
    });
    let request = placed("typed", 512);
    let answer = laid.ended(&request);
    assert_eq!(get(&answer, "refused.code"), &text(code::ENGINE_LOST));
    assert_eq!(get(&answer, "refused.passes"), &Value::Bool(true));
    assert!(pending(&laid.read(&request)), "it is worked out anew");
    laid.settled(&request);
}

/// Never: a window that asks in every frame keeps the thread at a question whose work always breaks, or cannot tell a
/// refusal that stands from one that passes, so that it asks for ever or never again.
#[test]
fn a_refusal_says_whether_it_passes() {
    let mut laid = Laid::over(Solve::new());
    laid.0.save("typed", recipe(&[3, -88]));
    laid.0.save("menu", json::object([("menu", list([letters(&[17, 12])]))]));
    let theirs = made_by(Author::Imported);
    workspace::install(&mut laid.0.layer).keep(theirs.as_bytes());
    laid.holds("theirs", &[11, 113, 15], &theirs);
    let (begun, count) = channel();
    laid.1.watch(move |about, _| {
        begun.send(about).unwrap();
        assert_ne!(about, 512, "the test breaks this question always");
    });
    let mut told = Vec::new();
    for _ in 0..5 {
        let answer = laid.ended(&placed("typed", 512));
        told.push(get(&answer, "refused.passes") == &Value::Bool(true));
    }
    assert_eq!(told, [true, false, false, false, false]);
    assert_eq!(count.try_iter().collect::<Vec<_>>(), [512, 512], "it is worked out twice and no more");
    laid.settled(&placed("typed", 511));

    let mut other = Laid::over(Solve::new());
    other.0.save("typed", recipe(&[3, -88]));
    other.1.threads(false);
    let mut asked = || get(&other.ended(&placed("typed", 511)), "refused.passes") == &Value::Bool(true);
    assert_eq!([asked(), asked(), asked()], [true, false, false], "the system gives no thread");
    other.1.threads(true);
    other.settled(&placed("typed", 511));

    // Work that went well in between counts: what breaks later can go well again.
    let mut now = Laid::over(Solve::new());
    now.0.save("typed", recipe(&[3, -88]));
    let mut begun = 0;
    now.1.watch(move |_, _| {
        begun += 1;
        assert!(begun % 2 == 0, "the test breaks every other question");
    });
    for _ in 0..3 {
        let answer = now.ended(&placed("typed", 512));
        assert_eq!(get(&answer, "refused.passes"), &Value::Bool(true));
        now.settled(&placed("typed", 512));
        now.1.forget();
    }

    let mut version = placed("typed", 5);
    let Value::Object(fields) = &mut version else { panic!("a request is an object") };
    fields.insert("macro".into(), named("typed", 2));
    let (macros, others) = (["nobody", "menu", "theirs"], [version, places("typed", 177_120), placed("typed", 7_200)]);
    for request in macros.into_iter().map(|name| placed(name, 5)).chain(others) {
        let answer = laid.ended(&request);
        assert_eq!(get(&answer, "refused.passes"), &Value::Bool(false), "{}", request.canonical());
    }
    laid.0.cross("jumble.on");
    let answer = laid.ended(&placed("typed", 5));
    assert_eq!(get(&answer, "refused.code"), &text(code::RETAINED_TOOL_NEEDS_JUMBLE_OFF));
    assert_eq!(get(&answer, "refused.passes"), &Value::Bool(false));
}

/// The time that one new question takes of the frame in a solve of 1,000 commits, each the word of a program whose block
/// has a part of its own, so that the session keeps 1,000 blocks. These tests need the faults that a build with debug
/// assertions has: `cargo test --release --config profile.release.debug-assertions=true -p c600-shell-host --lib --
/// --ignored --nocapture a_new_question_in_a_long_solve`.
#[test]
#[ignore = "measures a release build"]
fn a_new_question_in_a_long_solve() {
    let mut laid = Laid::over(Solve::new());
    let reader = workspace::install(&mut laid.0.layer);
    let part = |n: u32| {
        let block = provenance::import(&tool::contract(), &n.to_le_bytes());
        reader.keep(&provenance::canonical(&block))
    };
    for at in 0..1_000u32 {
        let word = [1 + i64::from(at), 1 + i64::from((at + 7) % 1_200)];
        let producer = Producer {
            contract: tool::contract(),
            checker: Some(tool::checker()),
            author: Author::Own,
            module: c600_digest::sha256(&at.to_le_bytes()),
            entry: "run".into(),
            profile: Profile::Solving,
        };
        let block = block_text(&provenance::program(&producer, false, &[part(at)]));
        laid.0.layer.run_handed_out(vec![literal(&word)], &block, None);
        laid.0.commit(&word);
    }
    laid.0.save("wide", recipe(&WIDE));
    laid.settled(&placed("wide", 0));
    let mut times = Vec::new();
    for rotation in 1..=200 {
        let request = placed("wide", rotation);
        let start = Instant::now();
        assert!(pending(&laid.read(&request)));
        times.push(start.elapsed());
        laid.settled(&request);
    }
    times.sort();
    let kept = laid.0.layer.blocks().len();
    println!("{kept} kept blocks: median {:?}, longest {:?}", times[100], times[199]);
    assert!(kept >= 1_000, "{kept}");
}
