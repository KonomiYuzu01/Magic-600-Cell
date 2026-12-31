//! Where a macro can lie (`macro.places` and `macro.placed`, [`crate::readings::places`]): whose word a copy is, and what
//! becomes of the questions that wait. Each test is one case that must never happen. What the answers say is in
//! `tests/places.rs`, over the C interface.

use c600_command::macros::{literal_digest, Alphabet};
use c600_command::RecordValue;
use c600_run::provenance::{self, Author, Producer, Profile};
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

/// The block of a word that a program of `author` made.
fn made_by(author: Author) -> String {
    let (contract, checker, module) = (tool::contract(), Some(tool::checker()), c600_digest::sha256(b"a module\n"));
    let producer = Producer { contract, checker, author, module, entry: "run".into(), profile: Profile::Solving };
    String::from_utf8(provenance::canonical(&provenance::program(&producer, false, &[]))).unwrap()
}

/// Never: the turns of a copy pass for the solver's own when somebody else made the macro, also after a reopen; they are
/// told as another's than the turns of the macro itself ([`CommandLayer::macro_word`]); or the copy of a macro that the
/// solver typed is called somebody else's.
#[test]
fn a_copy_is_the_word_of_whoever_made_the_macro() {
    let mut laid = Laid::over(Solve::new());
    laid.0.save("typed", recipe(&[3, -88]));
    let own = laid.copy("typed", 512);
    assert_ne!(own, [3, -88]);
    let typed = json::object([("kind", text("typed"))]);
    assert_eq!(laid.committed(&own), typed);
    let import = String::from_utf8(provenance::canonical(&provenance::import(&tool::contract(), b"a file"))).unwrap();
    let blocks = [made_by(Author::Own), made_by(Author::Imported), import];
    let mut later = Vec::new();
    for ((name, word), block) in
        [("mine", [5, 7, 9]), ("theirs", [11, 13, 15]), ("file", [17, 19, 21])].into_iter().zip(blocks)
    {
        laid.0.layer.run_handed_out(vec![literal(&word)], &block, None);
        laid.0.save(name, recipe(&word));
        assert_eq!(laid.0.layer.record(&format!("macro/{name}")).unwrap().provenance, block);
        let itself = laid.committed(&word);
        assert_ne!(itself, typed, "{name}");
        let copy = laid.copy(name, 512);
        assert_ne!(copy, word);
        assert_eq!(laid.committed(&copy), itself, "{name}");
        later.push((laid.copy(name, 77), itself));
    }
    let mut again = Laid::over(laid.0.reopened());
    for (copy, itself) in later {
        assert_eq!(again.committed(&copy), itself, "a copy that was handed out before the reopen");
    }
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

/// Never: the questions of a macro that is drawn over the puzzle pile up, the newest waits for all the others, one that was
/// dropped never comes, or the end of the solve waits for them.
#[test]
fn the_newest_question_goes_first_and_none_is_lost() {
    let mut laid = Laid::over(Solve::new());
    let long: Vec<i64> = (0..30_000).map(|i| 1 + i * 131 % 1_200).collect();
    laid.0.save("long", recipe(&long));
    let pending = |answer: &Value| get(answer, "value.pending") == &Value::Bool(true);
    for position in 0..40 {
        assert!(pending(&laid.read(&places("long", 1_000 + position))));
    }
    let newest = laid.settled(&places("long", 1_039));
    assert!(!rows(&newest, "value.places").is_empty());
    // At most those that waited with it are known by now. The first ones were dropped, and come when they are asked again.
    assert!(pending(&laid.read(&places("long", 1_001))));
    laid.settled(&places("long", 1_001));

    for rotation in 1..9 {
        assert!(pending(&laid.read(&placed("long", rotation))));
    }
    let start = Instant::now();
    drop(laid);
    assert!(start.elapsed() < Duration::from_secs(5), "the end waited for the copies: {:?}", start.elapsed());
}
