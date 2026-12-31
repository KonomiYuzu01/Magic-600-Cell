//! Every condition of this reader by itself: a small record that is right, and one that breaks only the one condition.
use super::*;

/// The rows of the program and of the driver in one order of time, which also numbers them.
#[derive(Clone)]
struct Rows {
    rows: Vec<Value>,
    pictures: Vec<Picture>,
}

fn json(s: &str) -> Value {
    json::parse(s.as_bytes()).unwrap()
}
fn put(row: &mut Value, key: &str, to: impl Into<Option<i64>>) {
    let Value::Object(fields) = row else { panic!() };
    fields.insert(key.into(), to.into().map_or(Value::Null, Value::Int));
}
fn call(row: &mut Value, key: &str, to: &str) {
    let Value::Object(fields) = row else { panic!() };
    fields.insert(key.into(), text(to));
}
fn digest(name: &str) -> String {
    sha256_hex(name.as_bytes())
}

impl Rows {
    /// Each line has the writer, the launch, the kind and the other fields. `#name` stands for the digest of a name.
    fn new(lines: &str) -> Self {
        let rows = lines.lines().map(str::trim).filter(|line| !line.is_empty()).enumerate().map(|(i, line)| {
            let mut words = line.splitn(4, ' ');
            let [from, launch, kind, fields] = [(); 4].map(|()| words.next().unwrap());
            let mut row = json(&format!("{{{fields}}}"));
            for key in ["row", "command"] {
                let name = row.get(key).and_then(Value::as_str).and_then(|name| name.strip_prefix('#')).map(digest);
                if let Some(name) = name { call(&mut row, key, &name); }
            }
            call(&mut row, "from", from);
            call(&mut row, "kind", kind);
            put(&mut row, "launch", launch.parse::<i64>().unwrap());
            for key in ["at", "seq"] { put(&mut row, key, 10 * (i as i64 + 1)); }
            row
        });
        Self { rows: rows.collect(), pictures: vec![(1, text("image"), [7, 8, 9, 2], 0)] }
    }
    /// The one row of a kind with this number.
    fn get(&mut self, from: &str, kind: &str, key: &str, number: i64) -> &mut Value {
        let mut found = self.rows.iter_mut().filter(|r| is(r, kind) && s(r, "from") == Ok(from) && r.get(key) == Some(&Value::Int(number)));
        let row = found.next().unwrap();
        assert!(found.next().is_none(), "{kind} {key} {number}");
        row
    }
    fn host(&mut self, kind: &str, key: &str, number: i64) -> &mut Value {
        self.get("host", kind, key, number)
    }
    fn driver(&mut self, kind: &str, number: i64) -> &mut Value {
        self.get("driver", kind, kind, number)
    }
    fn drop(&mut self, from: &str, kind: &str, key: &str, number: i64) {
        call(self.get(from, kind, key, number), "kind", "forgotten");
    }
    /// Puts one row right behind another one, or before it.
    fn place(&mut self, row: impl Fn(&mut Self) -> &mut Value, by: i64, other: impl Fn(&mut Self) -> &mut Value) {
        let to = n(other(self), "seq").unwrap() as i64 + by;
        for key in ["at", "seq"] { put(row(self), key, to); }
    }
    /// The answer from all rows, which is also that from the rows that a long unit keeps.
    fn read<T: PartialEq + std::fmt::Debug>(&self, ask: impl Fn(&Record) -> T) -> T {
        let mut rows = self.rows.clone();
        rows.sort_by_key(|r| n(r, "seq").unwrap());
        let (host, driver): (Vec<_>, Vec<_>) = rows.into_iter().partition(|r| s(r, "from") == Ok("host"));
        let places = self.pictures.iter().map(|picture| picture.2).collect();
        let mut kept = crate::stream::Kept::new(&places);
        host.iter().for_each(|row| kept.add(row.clone()));
        let said = [host, kept.rows()].map(|host| ask(&Record::new(&host, &driver, &self.pictures).ok().unwrap()));
        assert_eq!(said[0], said[1], "the rows that a long unit keeps");
        said.into_iter().next().unwrap()
    }
}

/// Each case changes the right record in one place, and the answer changes to this one.
fn each<T: PartialEq + std::fmt::Debug>(whole: &Rows, ask: impl Fn(&Rows) -> T, right: T, cases: Vec<(&str, T, Box<dyn Fn(&mut Rows)>)>) {
    assert_eq!(ask(whole), right, "the whole record");
    for (what, wanted, change) in cases {
        let mut rows = whole.clone();
        change(&mut rows);
        assert_eq!(ask(&rows), wanted, "{what}");
    }
}
macro_rules! cases {
    ($($what:literal => $wanted:expr, $change:expr;)*) => { vec![$(($what, $wanted, Box::new($change) as Box<dyn Fn(&mut Rows)>)),*] };
}

/// Two commits, the actions 2 and 3, each after the picture of its preview. The first has the preview 5, the look 1 and the press 60.
const COMMITS: &str = r##"
    host 1 opening "opening":1,"epoch":1
    host 1 handed "opening":1,"order":1,"id":11
    host 1 done "id":11,"state":"a"
    host 1 frame "epoch":7,"id":8,"row":9,"frame":1,"order":11,"previews":0,"actions":1
    host 1 delivery "epoch":7,"id":8,"row":9,"frame":1
    host 1 previews "id":5,"opening":1,"order":1,"state":"a","last":"word","actions":3
    host 1 frame "epoch":7,"id":8,"row":9,"frame":5,"order":11,"previews":0,"actions":1
    host 1 look "previews":5
    host 1 frame "epoch":7,"id":8,"row":9,"frame":2,"order":11,"previews":5,"actions":1
    host 1 delivery "epoch":7,"id":8,"row":9,"frame":2
    driver 1 look "look":1,"frame":"image","row":1
    driver 1 delivery "delivery":1,"look":1,"row":1
    driver 1 decision "decision":1,"delivery":1,"handed":1,"row":1
    driver 1 press "press":1,"decision":1,"keys":1,"row":1
    host 1 press "id":60
    driver 1 pressed "press":1,"events":1,"outcome":"done"
    host 1 begin "work":"dispatch","id":70,"command":"#one","opening":1
    host 1 dispatch "id":70,"press":60,"events":0,"previews":5,"row":"#operation.execute"
    host 1 action "id":70,"work":"dispatch","order":2,"state":"b"
    host 1 handed "opening":1,"order":2,"id":12
    host 1 done "id":12,"state":"b"
    host 1 frame "epoch":7,"id":8,"row":9,"frame":3,"order":12,"previews":0,"actions":1
    host 1 delivery "epoch":7,"id":8,"row":9,"frame":3
    host 1 begin "work":"dispatch","id":80,"command":"#two","opening":1
    host 1 dispatch "id":80,"press":0,"events":0,"previews":6,"row":"#operation.execute"
    host 1 action "id":80,"work":"dispatch","order":3,"state":"c"
    host 1 handed "opening":1,"order":3,"id":13
    host 1 done "id":13,"state":"c"
    host 1 frame "epoch":7,"id":8,"row":9,"frame":4,"order":13,"previews":0,"actions":1
    host 1 delivery "epoch":7,"id":8,"row":9,"frame":4
"##;
fn commit(number: i64) -> Value {
    let [before, after] = [["a", "b"], ["b", "c"]][number as usize - 2];
    json(&format!(r#"{{"after":"{after}","before":"{before}","effect_size":3,"epoch":1,"literal":"word","number":{number},"row":"operation.execute"}}"#))
}

#[test]
fn a_result_stood_on_the_screen_by_every_condition_of_its_picture() {
    let (one, two) = (commit(2), commit(3));
    let first = |rows: &Rows| rows.read(|r| r.shown(&one, &r.act(&one)?, Some(&r.act(&two)?)));
    each(&Rows::new(COMMITS), first, Ok(()), cases! {
        "the program finished another state" => Err(Contradiction), |r: &mut Rows| call(r.host("done", "id", 12), "state", "other");
        "nobody knows that it finished" => Err(Failed), |r: &mut Rows| r.drop("host", "done", "id", 12);
        "the opening handed over nothing for it" => Err(Unprovable), |r: &mut Rows| r.drop("host", "handed", "id", 12);
        "that was another opening's" => Err(Unprovable), |r: &mut Rows| put(r.host("handed", "id", 12), "opening", 2);
        "the picture was of the state before" => Err(Failed), |r: &mut Rows| put(r.host("frame", "frame", 3), "order", 11);
        "the picture had no live view" => Err(Failed), |r: &mut Rows| put(r.host("frame", "frame", 3), "actions", 2);
        "the picture was drawn before the state was there" => Err(Failed),
            |r: &mut Rows| r.place(|r| r.host("frame", "frame", 3), -1, |r| r.host("done", "id", 12));
        "the picture was drawn after the next commit" => Err(Failed), |r: &mut Rows| {
            r.place(|r| r.host("frame", "frame", 3), 1, |r| r.host("action", "order", 3));
            r.place(|r| r.host("delivery", "frame", 3), 2, |r| r.host("action", "order", 3));
        };
        "the screen had it after the next commit" => Err(Unprovable),
            |r: &mut Rows| r.place(|r| r.host("delivery", "frame", 3), 1, |r| r.host("action", "order", 3));
        "the screen never had it" => Err(Unprovable), |r: &mut Rows| r.drop("host", "delivery", "frame", 3);
        "the screen had it before it was drawn" => Err(Unprovable),
            |r: &mut Rows| r.place(|r| r.host("delivery", "frame", 3), -1, |r| r.host("frame", "frame", 3));
        "another picture was on the screen" => Err(Unprovable), |r: &mut Rows| put(r.host("delivery", "frame", 3), "epoch", 6);
        // A picture of the state after the next commit is no answer either.
        "only a later state was on the screen" => Err(Failed), |r: &mut Rows| put(r.host("frame", "frame", 3), "order", 13);
    });
    each(&Rows::new(COMMITS), first, Ok(()), cases! {
        "neither this result nor the next was on the screen" => Err(Failed), |r: &mut Rows| {
            put(r.host("frame", "frame", 3), "actions", 2);
            r.drop("host", "delivery", "frame", 4);
        };
    });
    // Nothing follows the last commit, so a missing picture can still be one that nobody told of.
    let last = |rows: &Rows| rows.read(|r| r.shown(&two, &r.act(&two)?, None));
    each(&Rows::new(COMMITS), last, Ok(()), cases! {
        "the last picture had no live view" => Err(Unprovable), |r: &mut Rows| put(r.host("frame", "frame", 4), "actions", 2);
        "the last picture was of the state before" => Err(Unprovable), |r: &mut Rows| put(r.host("frame", "frame", 4), "order", 12);
        "the last picture was never on the screen" => Err(Unprovable), |r: &mut Rows| r.drop("host", "delivery", "frame", 4);
        "the last state was not finished" => Err(Unprovable), |r: &mut Rows| r.drop("host", "done", "id", 13);
    });
    // An undo or a mix is no commit, and a picture behind it shows that the program passed the result over.
    let passed = |rows: &Rows| rows.read(|r| r.shown(&one, &r.act(&one)?, None));
    each(&Rows::new(COMMITS), passed, Ok(()), cases! {
        "a later state was on the screen and this one was not" => Err(Failed), |r: &mut Rows| put(r.host("frame", "frame", 3), "actions", 2);
        "nor was the later one" => Err(Unprovable), |r: &mut Rows| {
            put(r.host("frame", "frame", 3), "actions", 2);
            r.drop("host", "delivery", "frame", 4);
        };
    });
}

/// The rows of each launch are numbered from 1, so the next commit can have a smaller number there.
#[test]
fn the_next_launch_sets_no_end_to_a_result() {
    let mut rows = Rows::new(COMMITS);
    let mut opening = rows.host("opening", "opening", 1).clone();
    put(&mut opening, "epoch", 2);
    let start = n(rows.host("begin", "id", 80), "seq").unwrap() as i64;
    for row in rows.rows.iter_mut().filter(|r| n(r, "seq").unwrap() as i64 >= start) {
        put(row, "launch", 2);
        let to = n(row, "seq").unwrap() as i64 - start + 20;
        put(row, "seq", to);
    }
    put(&mut opening, "launch", 2);
    rows.rows.push(opening);
    let (one, mut two) = (commit(2), commit(3));
    put(&mut two, "epoch", 2);
    assert_eq!(rows.read(|r| r.shown(&one, &r.act(&one)?, Some(&r.act(&two)?))), Ok(()));
}

/// Whatever the window drew and the display confirmed between the rows of the two commits, `Rows::read` has to get one answer from all
/// rows and from those that a long unit keeps.
#[test]
fn the_rows_that_a_long_unit_keeps_answer_as_all_of_them() {
    let (one, two) = (commit(2), commit(3));
    let mut chance = 1u64;
    let mut any = |most: usize| {
        chance = chance.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (chance >> 33) as usize % most
    };
    let mut said = [BTreeMap::new(), BTreeMap::new(), BTreeMap::new()];
    for _ in 0..3000 {
        let mut lines: Vec<String> = COMMITS.trim().lines().map(|line| line.trim().to_owned()).collect();
        // Without one of the rows of its own screen the record depends on what comes between them.
        for _ in 0..any(4) {
            let screen: Vec<usize> = (0..lines.len()).filter(|&at| ["frame", "delivery"].contains(&lines[at].split(' ').nth(2).unwrap())).collect();
            lines.remove(screen[any(screen.len())]);
        }
        for frame in 20..20 + any(12) {
            let (order, previews, actions) = (10 + any(5), [0, 5][any(2)], any(4));
            let place = format!(r#""epoch":7,"id":8,"row":9,"frame":{frame}"#);
            let at = any(lines.len() + 1);
            lines.insert(at, format!(r#"host 1 frame {place},"order":{order},"previews":{previews},"actions":{actions}"#));
            let at = at + 1 + any(lines.len() - at);
            lines.insert(at, format!("host 1 delivery {place}"));
        }
        let rows = Rows::new(&lines.join("\n"));
        let told = rows.read(|r| {
            let (first, second) = (r.act(&one)?, r.act(&two)?);
            let sight = r.sight(&one, &first, &r.press(&first)?).map(|sight| sight.look);
            Ok::<_, Outcome>([r.shown(&one, &first, Some(&second)), r.shown(&two, &second, None), sight.map(drop)])
        });
        for (said, told) in said.iter_mut().zip(told.unwrap()) { *said.entry(format!("{told:?}")).or_insert(0) += 1; }
    }
    for said in said { assert!(said.len() == 3 && said.values().all(|&count| count > 50), "{said:?}"); }
}

#[test]
fn a_preview_was_seen_by_every_condition_of_its_picture() {
    let one = commit(2);
    let ask = |rows: &Rows| rows.read(|r| {
        let act = r.act(&one)?;
        r.sight(&one, &act, &r.press(&act)?).map(|sight| (sight.look, sight.preview))
    });
    each(&Rows::new(COMMITS), ask, Ok((1, 5)), cases! {
        "the commit names no preview" => Err(Failed), |r: &mut Rows| put(r.host("dispatch", "id", 70), "previews", 0);
        "the preview is another opening's" => Err(Unprovable), |r: &mut Rows| put(r.host("previews", "id", 5), "opening", 2);
        "the preview was on another state" => Err(Contradiction), |r: &mut Rows| call(r.host("previews", "id", 5), "state", "other");
        "the preview had another word" => Err(Contradiction), |r: &mut Rows| call(r.host("previews", "id", 5), "last", "other");
        "the preview had another size" => Err(Contradiction), |r: &mut Rows| put(r.host("previews", "id", 5), "actions", 4);
        "the preview came after the commit" => Err(Contradiction), |r: &mut Rows| put(r.host("previews", "id", 5), "order", 2);
        "another state was handed over last" => Err(Unprovable), |r: &mut Rows| call(r.host("done", "id", 11), "state", "other");
        "nothing was handed over before the press" => Err(Unprovable), |r: &mut Rows| r.drop("host", "handed", "id", 11);
        "the driver told of no decision" => Err(Unprovable), |r: &mut Rows| r.drop("driver", "decision", "decision", 1);
        "the driver told of no delivery" => Err(Unprovable), |r: &mut Rows| r.drop("driver", "delivery", "delivery", 1);
        "the driver told of no look" => Err(Unprovable), |r: &mut Rows| r.drop("driver", "look", "look", 1);
        "nobody knows the picture" => Err(Unprovable), |r: &mut Rows| r.pictures.clear();
        "the look has another picture" => Err(Contradiction), |r: &mut Rows| call(r.driver("look", 1), "frame", "other");
        "the program does not know the picture" => Err(Unprovable), |r: &mut Rows| r.pictures[0].2[3] = 99;
        "the look came after its delivery" => Err(Unprovable), |r: &mut Rows| r.place(|r| r.driver("look", 1), 1, |r| r.driver("delivery", 1));
        "the delivery came after the decision" => Err(Unprovable), |r: &mut Rows| r.place(|r| r.driver("delivery", 1), 1, |r| r.driver("decision", 1));
        "the decision came after the press" => Err(Unprovable), |r: &mut Rows| r.place(|r| r.driver("decision", 1), 1, |r| r.driver("press", 1));
        "the picture was drawn after the press" => Err(Unprovable), |r: &mut Rows| {
            r.place(|r| r.host("frame", "frame", 2), 1, |r| r.host("press", "id", 60));
            r.place(|r| r.host("delivery", "frame", 2), 2, |r| r.host("press", "id", 60));
        };
        "the picture shows no preview, and the next one did" => Err(Failed), |r: &mut Rows| r.pictures[0].2[3] = 5;
        "the picture shows another state, and the next one did not" => Err(Failed), |r: &mut Rows| {
            r.pictures[0].2[3] = 5;
            put(r.host("frame", "frame", 5), "previews", 5);
            put(r.host("frame", "frame", 5), "order", 10);
        };
        "the picture was drawn before the preview" => Err(Failed),
            |r: &mut Rows| r.place(|r| r.host("frame", "frame", 2), -1, |r| r.host("previews", "id", 5));
        "the solver had no picture" => Err(Failed), |r: &mut Rows| ["delivery", "handed"].into_iter().for_each(|key| put(r.driver("decision", 1), key, 0));
        "nobody knows whether the solver had it" => Err(Unprovable), |r: &mut Rows| put(r.driver("decision", 1), "delivery", 0);
        "the preview was not whole" => Err(Unprovable), |r: &mut Rows| r.drop("host", "look", "previews", 5);
        "the preview was whole after the press" => Err(Failed), |r: &mut Rows| r.place(|r| r.host("look", "previews", 5), 1, |r| r.host("press", "id", 60));
        "the window had left it before the press" => Err(Failed), |r: &mut Rows| {
            r.place(|r| r.host("frame", "frame", 3), -4, |r| r.host("press", "id", 60));
            r.place(|r| r.host("delivery", "frame", 3), -3, |r| r.host("press", "id", 60));
            put(r.host("frame", "frame", 3), "order", 11);
        };
    });
}

/// A view that the solver ran, and its picture in the look 1.
const VIEW: &str = r##"
    host 1 action "id":40,"work":"dispatch","order":2,"state":"b"
    driver 1 press "press":1,"decision":0,"keys":1,"row":1
    host 1 press "id":60
    driver 1 pressed "press":1,"events":1,"outcome":"done"
    host 1 begin "work":"dispatch","id":70,"command":"#one","opening":1
    host 1 dispatch "id":70,"press":60,"events":0,"previews":0,"row":"#tool.views.draw"
    host 1 begin "work":"job","id":71,"command":"#one","opening":1
    host 1 end "work":"job","id":71,"fate":"completed"
    host 1 frame "epoch":7,"id":8,"row":9,"frame":2,"order":11,"previews":0,"actions":1
    host 1 delivery "epoch":7,"id":8,"row":9,"frame":2
    driver 1 look "look":1,"frame":"image","row":1
    driver 1 delivery "delivery":1,"look":1,"row":1
    driver 1 decision "decision":1,"delivery":1,"handed":1,"row":1
"##;

#[test]
fn a_view_was_seen_by_every_condition_of_its_picture() {
    let ask = |rows: &Rows| rows.read(|r| r.shown_job(1, "tool.views.draw"));
    each(&Rows::new(VIEW), ask, Ok((1, 60)), cases! {
        "nobody knows the picture" => Err(Unprovable), |r: &mut Rows| r.pictures.clear();
        "the program does not know the picture" => Err(Unprovable), |r: &mut Rows| r.pictures[0].2[3] = 99;
        "the driver told of no look" => Err(Unprovable), |r: &mut Rows| r.drop("driver", "look", "look", 1);
        "the look has another picture" => Err(Unprovable), |r: &mut Rows| call(r.driver("look", 1), "frame", "other");
        "the picture had no live view" => Err(Unprovable), |r: &mut Rows| put(r.host("frame", "frame", 2), "actions", 2);
        "the screen never had it" => Err(Unprovable), |r: &mut Rows| r.drop("host", "delivery", "frame", 2);
        "the screen had another one" => Err(Unprovable), |r: &mut Rows| put(r.host("delivery", "frame", 2), "id", 6);
        "the screen had it before it was drawn" => Err(Unprovable), |r: &mut Rows| put(r.host("delivery", "frame", 2), "seq", 89);
        "the screen had it after the look" => Err(Unprovable), |r: &mut Rows| put(r.host("delivery", "frame", 2), "at", 111);
        "the solver got another picture" => Err(Unprovable), |r: &mut Rows| put(r.driver("delivery", 1), "look", 2);
        "the driver delivered nothing" => Err(Unprovable), |r: &mut Rows| ["delivery", "decision"].into_iter().for_each(|kind| put(r.driver(kind, 1), "delivery", 0));
        "the delivery was before the look" => Err(Unprovable), |r: &mut Rows| put(r.driver("delivery", 1), "at", 109);
        "the solver never answered" => Err(Unprovable), |r: &mut Rows| r.drop("driver", "decision", "decision", 1);
        "the solver answered another delivery" => Err(Unprovable), |r: &mut Rows| put(r.driver("decision", 1), "delivery", 2);
        "the solver answered before the delivery" => Err(Unprovable), |r: &mut Rows| put(r.driver("decision", 1), "at", 119);
        "the view was given up" => Err(Unprovable), |r: &mut Rows| call(r.host("end", "id", 71), "fate", "cancelled");
        "the view ended after its picture" => Err(Unprovable), |r: &mut Rows| r.place(|r| r.host("end", "id", 71), 1, |r| r.host("frame", "frame", 2));
        "it was another command" => Err(Unprovable), |r: &mut Rows| call(r.host("dispatch", "id", 70), "row", &digest("tool.views.other"));
        "nobody pressed for it" => Err(Unprovable), |r: &mut Rows| r.drop("driver", "press", "press", 1);
        "an action came between" => Err(Unprovable), |r: &mut Rows| r.place(|r| r.host("action", "id", 40), 1, |r| r.host("end", "id", 71));
        "the solve was closed between" => Err(Unprovable), |r: &mut Rows| {
            call(r.host("action", "id", 40), "kind", "closing");
            r.place(|r| r.host("closing", "id", 40), 1, |r| r.host("end", "id", 71));
        };
        "an action came behind the picture" => Ok((1, 60)), |r: &mut Rows| r.place(|r| r.host("action", "id", 40), 1, |r| r.host("frame", "frame", 2));
    });
}

/// The window draws a word, and the next launch makes its preview and commits it.
const MIX: &str = r##"
    host 1 opening "opening":1,"epoch":1
    host 1 begin "work":"dispatch","id":20,"command":"#draw","opening":1
    host 1 dispatch "id":20,"press":0,"events":0,"previews":0,"row":"#session.scramble"
    host 1 action "id":20,"work":"dispatch","order":2,"state":"b"
    host 1 dispatch "id":25,"press":0,"events":0,"previews":0,"row":"#session.scramble"
    host 2 opening "opening":2,"epoch":2
    host 2 dispatch "id":31,"press":0,"events":0,"previews":0,"row":"#session.scramble"
    host 2 dispatch "id":30,"press":0,"events":0,"previews":0,"row":"#operation.preview"
    host 2 begin "work":"dispatch","id":40,"command":"#commit","opening":2
    host 2 dispatch "id":40,"press":0,"events":0,"previews":5,"row":"#operation.execute"
    host 2 action "id":40,"work":"dispatch","order":3,"state":"c"
"##;

#[test]
fn a_mix_is_the_windows_by_every_condition_of_its_chain() {
    let draw = json(r#"{"after":"b","epoch":1,"number":2,"row":"session.scramble"}"#);
    let commit = |epoch: i64| json(&format!(r#"{{"after":"c","epoch":{epoch},"number":3,"row":"operation.execute"}}"#));
    let faults = || cases! {
        "a press sent the commit" => false, |r: &mut Rows| put(r.host("dispatch", "id", 40), "press", 9);
        "a ticket sent the commit" => false, |r: &mut Rows| put(r.host("dispatch", "id", 40), "events", 9);
        "nobody knows what sent the commit" => false, |r: &mut Rows| put(r.host("dispatch", "id", 40), "press", None);
        "a press sent the draw" => false, |r: &mut Rows| put(r.host("dispatch", "id", 20), "press", 9);
        "a ticket sent the draw" => false, |r: &mut Rows| put(r.host("dispatch", "id", 20), "events", 9);
        "nobody knows the draw" => false, |r: &mut Rows| r.drop("host", "action", "id", 20);
        "a press asked for the preview" => false, |r: &mut Rows| put(r.host("dispatch", "id", 30), "press", 9);
        "a ticket asked for the preview" => false, |r: &mut Rows| put(r.host("dispatch", "id", 30), "events", 9);
        "nobody asked for a preview" => false, |r: &mut Rows| r.drop("host", "dispatch", "id", 30);
        "the preview came after the commit" => false, |r: &mut Rows| r.place(|r| r.host("dispatch", "id", 30), 1, |r| r.host("dispatch", "id", 40));
        "a press drew another word between" => false, |r: &mut Rows| put(r.host("dispatch", "id", 31), "press", 9);
        "a ticket drew another word between" => false, |r: &mut Rows| put(r.host("dispatch", "id", 31), "events", 9);
        "the solver sent another command between" => true, |r: &mut Rows| {
            put(r.host("dispatch", "id", 31), "press", 9);
            call(r.host("dispatch", "id", 31), "row", &digest("view.reset"));
        };
    };
    let resumed = |rows: &Rows| rows.read(|r| r.creation_mix(&commit(2), Some(&draw)));
    each(&Rows::new(MIX), resumed, true, faults());
    each(&Rows::new(MIX), resumed, true, cases! {
        "the preview came before the opening" => false, |r: &mut Rows| r.place(|r| r.host("dispatch", "id", 30), -1, |r| r.host("opening", "opening", 2));
        "the draw came in a later launch" => false, |r: &mut Rows| r.rows.iter_mut().filter(|r| r.get("launch") == Some(&Value::Int(1))).for_each(|r| put(r, "launch", 3));
    });
    // The same in one launch and one opening.
    let mut whole = Rows::new(MIX);
    whole.drop("host", "opening", "opening", 2);
    whole.rows.iter_mut().for_each(|r| put(r, "launch", 1));
    put(whole.host("begin", "id", 40), "opening", 1);
    let at_once = |rows: &Rows| rows.read(|r| r.creation_mix(&commit(1), Some(&draw)));
    each(&whole, at_once, true, faults());
    each(&whole, at_once, true, cases! {
        "the preview came before the draw" => false, |r: &mut Rows| r.place(|r| r.host("dispatch", "id", 30), -1, |r| r.host("dispatch", "id", 20));
    });
    // In one launch the solve can be closed between, and then the draw stands before the opening.
    let mut whole = Rows::new(MIX);
    whole.rows.iter_mut().for_each(|r| put(r, "launch", 1));
    each(&whole, resumed, true, cases! {
        "the draw came in another solve that was open beside it" => false, |r: &mut Rows| {
            r.place(|r| r.host("opening", "opening", 2), 1, |r| r.host("opening", "opening", 1));
        };
    });
}
