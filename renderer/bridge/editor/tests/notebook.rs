//! The notebook's reader through its C interface, as the window calls it (ADR-D01.59; K2's package P7, P7.13 and P7.15). Headless:
//! no window, host or file of a solve is in it.
//!
//! What must never happen here:
//! 1. A damaged file is written over, or an edit of it is taken.
//! 2. Cells or members of a later version are lost by an edit, by the way back or by a save.
//! 3. An edit that is refused changes something, or a step that does not fit is lost.
//! 4. The way back takes a result away, or brings an older one.
//! 5. What the window is told of an edit leaves it with another list than the file has.
//! 6. A position cuts a character of two UTF-16 units.
//! 7. A step back tells a cell more than once, so that what was typed in one stay costs the whole cell for each key.
//!
//! `tests/data/notebook-conversation.json` is what the reader answers to one talk. The window's tests hold their stand-in
//! against it, since they run without this library. To write it again:
//! `C600_WRITE_ANSWERS=1 cargo test --manifest-path renderer/bridge/Cargo.toml -p c600-shell-editor --test notebook`

use std::collections::BTreeMap;
use std::path::Path;
use std::ptr;

use c600_digest::sha256_hex as digest;
use c600_kernel::json::{self, Value as Json};
use c600_shell_editor::notebook::*;
use c600_shell_editor::{M6E_E_INVALID_ARGUMENT, M6E_E_REFUSED, M6E_OK};

type Reads = unsafe extern "C" fn(*mut ShellNotebook, *mut u8, u32, *mut u32) -> i32;

/// A handle as the window holds it.
struct Opened(*mut ShellNotebook);

impl Drop for Opened {
    fn drop(&mut self) {
        // SAFETY: the handle is this value's alone.
        unsafe { m6e_notebook_close(self.0) };
    }
}

impl Opened {
    /// The code of the opening, and the handle that there is in any case.
    fn with(file: &[u8]) -> (i32, Opened) {
        let mut handle = ptr::null_mut();
        // SAFETY: the bytes and the place of the handle outlive the call.
        let code = unsafe { m6e_notebook_open(file.as_ptr(), file.len(), &mut handle) };
        assert!(!handle.is_null());
        (code, Opened(handle))
    }

    fn of(file: &str) -> Opened {
        let (code, opened) = Opened::with(file.as_bytes());
        assert_eq!(code, M6E_OK, "{}", opened.error());
        opened
    }

    /// Asks for the size, then for the text, as the window does.
    fn read(&self, with: Reads) -> Result<String, i32> {
        let (mut size, mut buffer) = (0, Vec::new());
        // SAFETY: the buffer has as many bytes as it says.
        unsafe {
            if with(self.0, ptr::null_mut(), 0, &mut size) != M6E_E_INVALID_ARGUMENT || size == 0 {
                return Err(with(self.0, ptr::null_mut(), 0, &mut size));
            }
            buffer.resize(size as usize, 7);
            assert_eq!(with(self.0, buffer.as_mut_ptr(), size, &mut size), M6E_OK);
        }
        assert_eq!(buffer.pop(), Some(0), "the text ends with a NUL");
        Ok(String::from_utf8(buffer).unwrap())
    }

    fn error(&self) -> String {
        self.read(m6e_notebook_last_error).unwrap()
    }

    fn answer(&self) -> Json {
        json::parse(self.read(m6e_notebook_answer).unwrap().as_bytes()).unwrap()
    }

    fn file(&self) -> String {
        self.read(m6e_notebook_text).unwrap_or_else(|code| panic!("{code}: {}", self.error()))
    }

    fn try_edit(&self, edit: &str) -> i32 {
        // SAFETY: the bytes outlive the call.
        unsafe { m6e_notebook_edit(self.0, edit.as_ptr(), edit.len()) }
    }

    fn edit(&self, edit: &str) -> Json {
        assert_eq!(self.try_edit(edit), M6E_OK, "{edit}: {}", self.error());
        self.answer()
    }

    fn steps(&self, answer: &Json) -> (i64, i64) {
        (answer.get("back").unwrap().as_i64().unwrap(), answer.get("again").unwrap().as_i64().unwrap())
    }
}

fn sha256_hex(text: &str) -> String {
    digest(text.as_bytes())
}

fn quoted(text: &str) -> String {
    Json::String(text.to_owned()).canonical()
}

/// A result of a run of `source` at `step`, as the window gives one.
fn result(text: &str, source: &str, step: u32) -> String {
    let (value, state, source) = (sha256_hex(text), sha256_hex(&step.to_string()), sha256_hex(source));
    let text = quoted(text);
    format!(
        r#"{{"text":{text},"value":"{value}","step":{step},"state":"{state}","source":"{source}","run":"r{step}"}}"#
    )
}

fn cells(of: &Json) -> Vec<Json> {
    of.get("cells").unwrap().as_array().unwrap().to_vec()
}

fn field<'a>(of: &'a Json, name: &str) -> &'a str {
    of.get(name).and_then(Json::as_str).unwrap_or_else(|| panic!("no {name} in {}", of.canonical()))
}

/// A notebook of a later version: a member of the notebook, of a cell and of a result, and a cell of a kind that this one does
/// not know.
fn later() -> String {
    let ran = result("14", "fn a", 1204);
    let ran = &ran[..ran.len() - 1];
    format!(
        concat!(
            r#"{{"format":"600-cell-notebook-1","title":"Ring 𝔖","cells":["#,
            "\n",
            r#"{{"id":"a1","kind":"text","text":"What I try","tint":{{"b":1,"a":[1.50,"\u00e9"]}}}},"#,
            "\n",
            r#"{{"id":"b7","kind":"script","module":"count","text":"fn a","result":{ran},"took":0.50e+1}},"fold":true}},"#,
            "\n",
            r#"{{"id":"c2","kind":"chart","of":"b7","rows":[1,2]}},"#,
            "\n",
            r#"{{"id":"d4","kind":"picture","name":"ring.png","sha256":"{sha}","bytes":48211,"caption":"after"}}"#,
            "\n",
            r#"],"unknown":{{"x":1}},"pace":12345678901234567890}}"#,
            "\n"
        ),
        ran = ran,
        sha = sha256_hex("ring")
    )
}

#[test]
fn a_damaged_file_says_its_cell_and_line_and_is_never_written_over() {
    let whole = later();
    let damaged = [
        (whole.replace("\"text\":\"What I try\"", "\"text\":7"), Some(1), 2),
        (whole.replace("\"step\":1204", "\"step\":-4"), Some(2), 3),
        (whole.replace("\"id\":\"c2\"", "\"id\":\"b7\""), Some(3), 4),
        (whole.replace("ring.png", "../ring.png"), Some(4), 5),
        (whole.replace("notebook-1", "notebook-2"), None, 1),
        (whole[..whole.len() - 4].to_owned(), None, 6),
        (String::new(), None, 1),
    ];
    for (file, cell, line) in damaged {
        let (code, opened) = Opened::with(file.as_bytes());
        assert_eq!(code, M6E_E_REFUSED, "{file}");
        let why = opened.error();
        let told = json::parse(why.as_bytes()).unwrap();
        assert_eq!(
            (told.get("cell").unwrap().as_i64(), told.get("line").unwrap().as_i64()),
            (cell, Some(line)),
            "{why}"
        );
        assert!(!field(&told, "why").is_empty());
        // Nothing gives a text for that file, and the reason stays the same after each try.
        for edit in [r#"{"do":"title","title":"x"}"#, r#"{"do":"insert","at":0,"kind":"text"}"#, r#"{"do":"back"}"#] {
            assert_eq!(opened.try_edit(edit), M6E_E_REFUSED, "{edit}");
            assert_eq!(opened.error(), why, "{edit}");
        }
        assert_eq!(opened.read(m6e_notebook_text), Err(M6E_E_REFUSED));
        assert_eq!(opened.error(), why);
        assert_eq!(opened.read(m6e_notebook_answer).unwrap(), "", "it has an answer");
    }
}

#[test]
fn what_a_later_version_wrote_stays_through_edits_and_the_way_back() {
    let file = later();
    let opened = Opened::of(&file);
    let first = opened.answer();
    let is: Vec<_> =
        cells(&first).iter().map(|c| (field(c, "id").to_owned(), c.get("known").unwrap().canonical())).collect();
    let known = |id: &str, is: bool| (id.to_owned(), is.to_string());
    assert_eq!(is, [known("a1", true), known("b7", true), known("c2", false), known("d4", true)]);
    assert_eq!(opened.file(), file, "an opening changes the file");

    opened.edit(r#"{"do":"move","cell":"c2","to":0}"#);
    opened.edit(r#"{"do":"text","cell":"a1","start":0,"end":4,"text":"All"}"#);
    opened.edit(r#"{"do":"kind","cell":"b7","to":"text"}"#);
    opened.edit(r#"{"do":"remove","cell":"c2"}"#);
    opened.edit(r#"{"do":"remove","cell":"b7"}"#);
    opened.edit(r#"{"do":"remove","cell":"a1"}"#);
    let less = opened.file();
    assert!(less.contains(r#""unknown":{"x":1},"pace":12345678901234567890}"#), "{less}");
    for left in (0..6).rev() {
        let answer = opened.edit(r#"{"do":"back"}"#);
        assert_eq!(opened.steps(&answer), (left, 6 - left));
    }
    assert_eq!(opened.file(), file);
    // With an edit that stays, all the rest is as it was.
    opened.edit(r#"{"do":"caption","cell":"d4","caption":"before"}"#);
    assert_eq!(opened.file(), file.replace(r#""caption":"after""#, r#""caption":"before""#));
}

#[test]
fn a_result_is_no_step_of_the_way_back() {
    let opened = Opened::of(&later());
    let of = |answer: &Json| answer.get("changed").unwrap().as_array().unwrap()[0].get("cell").unwrap().clone();
    let text = |cell: &Json| cell.get("result").unwrap().get("text").map(|text| text.as_str().unwrap().to_owned());

    opened.edit(r#"{"do":"text","cell":"b7","start":4,"end":4,"text":"b"}"#);
    let given = opened.edit(&format!(r#"{{"do":"result","cell":"b7","result":{}}}"#, result("15", "fn ab", 1300)));
    assert_eq!(opened.steps(&given), (1, 0), "a result counts as a step");
    // The way back changes the text and leaves the newer result, which names the text that ran.
    let back = of(&opened.edit(r#"{"do":"back"}"#));
    assert_eq!((field(&back, "text"), text(&back).unwrap()), ("fn a", "15".to_owned()));
    assert_ne!(field(&back, "digest"), field(back.get("result").unwrap(), "source"));
    // A result ends no way forth either.
    let given = opened.edit(&format!(r#"{{"do":"result","cell":"b7","result":{}}}"#, result("16", "fn a", 1301)));
    assert_eq!(opened.steps(&given), (0, 1));
    let again = of(&opened.edit(r#"{"do":"again"}"#));
    assert_eq!((field(&again, "text"), text(&again).unwrap()), ("fn ab", "16".to_owned()));

    // A cell that was removed comes back with what it had, and takes none in between.
    opened.edit(r#"{"do":"remove","cell":"b7"}"#);
    let late = format!(r#"{{"do":"result","cell":"b7","result":{}}}"#, result("17", "fn ab", 1302));
    assert_eq!(opened.try_edit(&late), M6E_E_REFUSED);
    assert_eq!(text(&of(&opened.edit(r#"{"do":"back"}"#))).unwrap(), "16");
    // None at all, and a cell that is no script.
    let none = of(&opened.edit(r#"{"do":"result","cell":"b7","result":null}"#));
    assert_eq!(none.get("result"), Some(&Json::Null));
    assert_eq!(opened.try_edit(&late.replace("b7", "a1")), M6E_E_REFUSED);
}

#[test]
fn what_is_refused_changes_nothing() {
    let opened = Opened::of(&later());
    opened.edit(r#"{"do":"text","cell":"a1","start":0,"end":0,"text":"1"}"#);
    opened.edit(r#"{"do":"title","title":"second"}"#);
    opened.edit(r#"{"do":"back"}"#);
    let (file, answer) = (opened.file(), opened.answer());
    let refused = [
        r#"{"do":"remove","cell":"zz"}"#,
        r#"{"do":"text","cell":"c2","start":0,"end":0,"text":"x"}"#,
        r#"{"do":"text","cell":"a1","start":3,"end":2,"text":"x"}"#,
        r#"{"do":"text","cell":"a1","start":0,"end":900,"text":"x"}"#,
        r#"{"do":"text","cell":"a1","start":900,"end":900,"text":"x"}"#,
        r#"{"do":"move","cell":"a1","to":4}"#,
        r#"{"do":"insert","at":5,"kind":"text"}"#,
        r#"{"do":"insert","at":0,"kind":"picture","name":"a/b.png","sha256":"","bytes":1}"#,
        r#"{"do":"kind","cell":"b7","to":"script"}"#,
        r#"{"do":"kind","cell":"d4","to":"text"}"#,
        r#"{"do":"module","cell":"a1","module":"m"}"#,
        r#"{"do":"caption","cell":"a1","caption":"c"}"#,
        r#"{"do":"result","cell":"b7","result":{"text":"","value":"","step":1,"state":"","source":"","run":""}}"#,
    ];
    let wrong = [
        "",
        "7",
        "[]",
        "{}",
        r#"{"do":"run","cell":"b7"}"#,
        r#"{"do":"title"}"#,
        r#"{"do":"title","title":"x","cell":"a1"}"#,
        r#"{"do":"back","steps":2}"#,
        r#"{"do":"text","cell":"a1","start":-1,"end":0,"text":"x"}"#,
        r#"{"do":"text","cell":"a1","start":0.5,"end":1,"text":"x"}"#,
        r#"{"do":"text","cell":"a1","start":0,"end":0,"text":"x","joins":1}"#,
        r#"{"do":"insert","at":0,"kind":"chart"}"#,
        r#"{"do":"insert","at":0,"kind":"text","id":"a1"}"#,
        r#"{"do":"kind","cell":"a1","to":"picture"}"#,
        r#"{"do":"result","cell":"b7"}"#,
        r#"{"do":"result","cell":"b7","result":{"text":"14"}}"#,
    ];
    for (edit, code) in
        refused.iter().map(|e| (e, M6E_E_REFUSED)).chain(wrong.iter().map(|e| (e, M6E_E_INVALID_ARGUMENT)))
    {
        assert_eq!(opened.try_edit(edit), code, "{edit}: {}", opened.error());
        assert_eq!((opened.file(), opened.answer()), (file.clone(), answer.clone()), "{edit}");
    }
    // The steps are there as before, back and forth.
    assert_eq!(opened.steps(&opened.edit(r#"{"do":"again"}"#)), (2, 0));
    assert_eq!(opened.steps(&opened.edit(r#"{"do":"back"}"#)), (1, 1));
    assert_eq!(opened.steps(&opened.edit(r#"{"do":"back"}"#)), (0, 2));
    assert_eq!(opened.try_edit(r#"{"do":"back"}"#), M6E_E_REFUSED);
    assert_eq!(opened.file(), later());
}

#[test]
fn a_step_that_does_not_fit_stays_until_it_does() {
    let long = "a".repeat((1 << 20) - 120);
    let opened = Opened::of("{\"format\":\"600-cell-notebook-1\",\"title\":\"\",\"cells\":[\n],\"unknown\":{}}\n");
    let made = opened.edit(&format!(r#"{{"do":"insert","at":0,"kind":"script","text":{}}}"#, quoted(&long)));
    let id = field(made.get("changed").unwrap().as_array().unwrap()[0].get("cell").unwrap(), "id").to_owned();
    opened.edit(&format!(r#"{{"do":"text","cell":"{id}","start":0,"end":300,"text":""}}"#));
    opened.edit(&format!(r#"{{"do":"result","cell":"{id}","result":{}}}"#, result("14", "", 3)));
    let file = opened.file();
    assert_eq!(opened.try_edit(r#"{"do":"back"}"#), M6E_E_REFUSED);
    assert!(opened.error().contains("it has more than 1 MB"), "{}", opened.error());
    assert_eq!(opened.file(), file);
    // Without the result there is room, and the step is still there.
    opened.edit(&format!(r#"{{"do":"result","cell":"{id}","result":null}}"#));
    assert_eq!(opened.steps(&opened.edit(r#"{"do":"back"}"#)), (1, 1));
    assert!(opened.file().contains(&long));
}

#[test]
fn the_way_back_has_a_thousand_steps_and_typing_is_one() {
    let opened = Opened::of(&later());
    let typed = |at: usize, text: &str, joins: bool| {
        format!(r#"{{"do":"text","cell":"a1","start":{at},"end":{at},"text":{},"joins":{joins}}}"#, quoted(text))
    };
    for n in 0..5 {
        assert_eq!(opened.steps(&opened.edit(&typed(n, "x", true))), (1, 0), "typing is one step");
    }
    // Another cell, and the way back, end it.
    opened.edit(r#"{"do":"text","cell":"b7","start":0,"end":0,"text":"y","joins":true}"#);
    assert_eq!(opened.steps(&opened.edit(&typed(5, "z", true))), (3, 0));
    opened.edit(r#"{"do":"back"}"#);
    opened.edit(r#"{"do":"back"}"#);
    assert_eq!(opened.steps(&opened.edit(&typed(5, "z", true))), (2, 0));
    opened.edit(r#"{"do":"back"}"#);
    opened.edit(r#"{"do":"back"}"#);
    assert_eq!(opened.file(), later());

    for n in 0..MAX_STEPS + 3 {
        opened.edit(&format!(r#"{{"do":"title","title":"{n}"}}"#));
    }
    for _ in 0..MAX_STEPS {
        opened.edit(r#"{"do":"back"}"#);
    }
    assert_eq!(opened.try_edit(r#"{"do":"back"}"#), M6E_E_REFUSED);
    assert!(opened.file().contains(r#""title":"2""#), "the oldest steps go first");
}

/// The cell that an answer tells, which it tells once and with no other.
fn only_cell(answer: &Json) -> Json {
    let changed = answer.get("changed").unwrap().as_array().unwrap();
    assert_eq!(changed.len(), 1, "one step tells its cell {} times", changed.len());
    changed[0].get("cell").unwrap().clone()
}

#[test]
fn a_stay_in_a_long_cell_is_told_once_by_its_step() {
    let long = "fn a\n".repeat(200 * 1024 / 5);
    let opened = Opened::of("{\"format\":\"600-cell-notebook-1\",\"title\":\"\",\"cells\":[\n],\"unknown\":{}}\n");
    let made = opened.edit(&format!(r#"{{"do":"insert","at":0,"kind":"script","text":{}}}"#, quoted(&long)));
    let id = field(&only_cell(&made), "id").to_owned();
    for at in 100..400 {
        opened.edit(&format!(r#"{{"do":"text","cell":"{id}","start":{at},"end":{at},"text":"x","joins":true}}"#));
    }
    let typed = opened.file();
    for (way, left) in [("back", (1, 1)), ("again", (2, 0))] {
        let answer = opened.edit(&format!(r#"{{"do":"{way}"}}"#));
        assert_eq!(opened.steps(&answer), left);
        let size = answer.canonical().len();
        assert!(size < 2 * long.len(), "{way} answers {size} bytes for a cell of {}", long.len());
        let cell = only_cell(&answer);
        assert_eq!(field(&cell, "text") == long, way == "back", "{way}");
    }
    assert_eq!(opened.file(), typed);
}

/// What is typed in one stay goes anywhere in the cell: before, behind, over and into what was typed there already.
#[test]
fn a_stay_goes_back_and_forth_whole_wherever_it_typed() {
    for seed in 0..400 {
        let mut chance = Chance(seed);
        let opened = Opened::of(&later());
        let units = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
        // The texts between the stays, and how many steps back there are.
        let mut stood = vec!["What I try".to_owned()];
        for _ in 0..3 {
            let mut now = units(stood.last().unwrap());
            for key in 0..1 + chance.below(12) {
                let (one, other) = (chance.below(now.len() + 1), chance.below(now.len() + 1));
                let (start, end) = match chance.below(3) {
                    // The first key is always taken, so that each stay is one step.
                    _ if key == 0 => (0, 0),
                    0 => (one.min(other), one.max(other)),
                    _ => (one, one),
                };
                let text = chance.one(&["", "a", "𝔖", "环é", "\r\n", "long enough"]);
                let edit = format!(
                    r#"{{"do":"text","cell":"a1","start":{start},"end":{end},"text":{},"joins":{}}}"#,
                    quoted(text),
                    key > 0
                );
                // A place in the middle of a character is refused, and ends nothing.
                let mut next = now.clone();
                next.splice(start..end, units(text));
                let cuts = |at: usize| at > 0 && at < now.len() && (0xdc00..0xe000).contains(&now[at]);
                let code = opened.try_edit(&edit);
                assert_eq!(code == M6E_OK, !cuts(start) && !cuts(end), "{seed}: {edit}");
                if code == M6E_OK {
                    now = next;
                }
                // A result that comes under the typing is no part of the step.
                if chance.below(6) == 0 {
                    opened.edit(&format!(r#"{{"do":"result","cell":"b7","result":{}}}"#, result("9", "s", 3)));
                }
            }
            stood.push(String::from_utf16(&now).unwrap());
            opened.edit(r#"{"do":"title","title":"between"}"#);
        }
        for round in 0..2 {
            for (way, n) in (0..3).rev().map(|n| ("back", n)).chain((1..4).map(|n| ("again", n))) {
                if way == "back" {
                    opened.edit(r#"{"do":"back"}"#);
                }
                let cell = only_cell(&opened.edit(&format!(r#"{{"do":"{way}"}}"#)));
                assert_eq!(field(&cell, "text"), stood[n], "{seed}, {round}: {way} to {n}");
                if way == "again" {
                    opened.edit(r#"{"do":"again"}"#);
                }
            }
        }
    }
}

#[test]
fn positions_are_those_of_the_window() {
    let opened = Opened::of(&later());
    opened.edit(r#"{"do":"text","cell":"a1","start":0,"end":10,"text":"é𝔖环\u0000"}"#);
    // é is one unit and 𝔖 two: 2 lies in the middle of it.
    for (start, end) in [(2, 2), (1, 2), (2, 3), (0, 6)] {
        let edit = format!(r#"{{"do":"text","cell":"a1","start":{start},"end":{end},"text":"x"}}"#);
        assert_eq!(opened.try_edit(&edit), M6E_E_REFUSED, "{start} to {end}");
    }
    let changed = opened.edit(r#"{"do":"text","cell":"a1","start":3,"end":4,"text":"-"}"#);
    let cell = changed.get("changed").unwrap().as_array().unwrap()[0].get("cell").unwrap().clone();
    assert_eq!(field(&cell, "text"), "é𝔖-\u{0}");
    opened.edit(r#"{"do":"text","cell":"a1","start":5,"end":5,"text":"!"}"#);
    opened.edit(r#"{"do":"text","cell":"a1","start":1,"end":3,"text":""}"#);
    assert!(opened.file().contains(r#""text":"é-\u0000!""#), "{}", opened.file());
}

#[test]
fn a_call_without_its_pointers_or_its_room_answers() {
    let opened = Opened::of(&later());
    let (mut size, mut short) = (0, [7u8; 8]);
    let mut none: *mut ShellNotebook = ptr::null_mut();
    // SAFETY: each null is one that the function takes, and the buffer has the bytes that it says.
    unsafe {
        assert_eq!(m6e_notebook_open(ptr::null(), 0, ptr::null_mut()), M6E_E_INVALID_ARGUMENT);
        assert_eq!(m6e_notebook_open(ptr::null(), 3, &mut none), M6E_E_INVALID_ARGUMENT);
        assert!(none.is_null());
        assert_eq!(m6e_notebook_edit(ptr::null_mut(), ptr::null(), 0), M6E_E_INVALID_ARGUMENT);
        assert_eq!(m6e_notebook_edit(opened.0, ptr::null(), 3), M6E_E_INVALID_ARGUMENT);
        for with in [m6e_notebook_text as Reads, m6e_notebook_answer, m6e_notebook_last_error] {
            assert_eq!(with(ptr::null_mut(), ptr::null_mut(), 0, &mut size), M6E_E_INVALID_ARGUMENT);
            assert_eq!(with(opened.0, short.as_mut_ptr(), 8, ptr::null_mut()), M6E_E_INVALID_ARGUMENT);
        }
        assert_eq!(m6e_notebook_text(opened.0, short.as_mut_ptr(), 8, &mut size), M6E_E_INVALID_ARGUMENT);
        m6e_notebook_close(ptr::null_mut());
    }
    assert_eq!((short, size as usize), ([7; 8], later().len() + 1), "a short buffer was written");
}

/// Numbers by chance that are the same at each run.
struct Chance(u64);

impl Chance {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % n as u64) as usize
    }

    fn one<'a>(&mut self, of: &[&'a str]) -> &'a str {
        of[self.below(of.len())]
    }
}

/// What the window does to its own list with what it is told.
fn follow(list: &mut (String, Vec<Json>), answer: &Json) {
    for told in answer.get("changed").unwrap().as_array().unwrap() {
        let at = || told.get("at").unwrap().as_i64().unwrap() as usize;
        let place = |list: &[Json]| list.iter().position(|c| field(c, "id") == field(told, "cell")).unwrap();
        match field(told, "do") {
            "title" => list.0 = field(told, "title").to_owned(),
            "insert" => list.1.insert(at(), told.get("cell").unwrap().clone()),
            "cell" => list.1[at()] = told.get("cell").unwrap().clone(),
            "remove" => drop(list.1.remove(place(&list.1))),
            "move" => {
                let cell = list.1.remove(place(&list.1));
                list.1.insert(told.get("to").unwrap().as_i64().unwrap() as usize, cell);
            }
            other => panic!("{other}"),
        }
    }
}

#[test]
fn the_window_s_list_is_the_file_s_after_every_edit() {
    for seed in 0..60 {
        let mut chance = Chance(seed);
        let opened = Opened::of(&later());
        let mut list = ("Ring 𝔖".to_owned(), cells(&opened.answer()));
        for n in 0..40 {
            let id = if list.1.is_empty() { "zz" } else { field(&list.1[chance.below(list.1.len())], "id") };
            let places = list.1.len() + 1;
            let units = 1 + list.1.iter().find(|c| field(c, "id") == id).map_or(0, |cell| {
                cell.get("text").and_then(Json::as_str).map_or(0, |text| text.encode_utf16().count())
            });
            let words = quoted(chance.one(&["", "a", "𝔖", "\r\n\"\\", "环é", "\u{0}\u{2028}"]));
            let (start, more) = (chance.below(units), chance.below(3));
            let edit = match chance.below(13) {
                0 => format!(r#"{{"do":"title","title":{words}}}"#),
                1 => format!(r#"{{"do":"insert","at":{},"kind":"text","text":{words}}}"#, chance.below(places)),
                2 => format!(r#"{{"do":"insert","at":{},"kind":"script","module":"m{n}"}}"#, chance.below(places)),
                3 => format!(r#"{{"do":"remove","cell":"{id}"}}"#),
                4 => format!(r#"{{"do":"move","cell":"{id}","to":{}}}"#, chance.below(places)),
                5..=7 => format!(
                    r#"{{"do":"text","cell":"{id}","start":{start},"end":{},"text":{words},"joins":{}}}"#,
                    start + more,
                    n % 2 == 0
                ),
                8 => format!(r#"{{"do":"kind","cell":"{id}","to":"{}"}}"#, chance.one(&["text", "script"])),
                9 => format!(r#"{{"do":"result","cell":"{id}","result":{}}}"#, result("9", "s", n)),
                10 | 11 => r#"{"do":"back"}"#.to_owned(),
                _ => r#"{"do":"again"}"#.to_owned(),
            };
            let code = opened.try_edit(&edit);
            assert!([M6E_OK, M6E_E_REFUSED].contains(&code), "{edit}: {}", opened.error());
            if code == M6E_OK {
                follow(&mut list, &opened.answer());
            }
            // The file is one that opens, with the very list that the window has.
            let file = opened.file();
            let fresh = Opened::of(&file);
            let answer = fresh.answer();
            assert_eq!((field(&answer, "title"), &cells(&answer)), (&*list.0, &list.1), "{seed}, {edit}");
            assert_eq!((fresh.file(), answer.get("size").unwrap().as_i64()), (file.clone(), Some(file.len() as i64)));
        }
        while opened.try_edit(r#"{"do":"back"}"#) == M6E_OK {
            follow(&mut list, &opened.answer());
        }
        let ids: Vec<_> = list.1.iter().map(|c| field(c, "id")).collect();
        assert_eq!((list.0.as_str(), ids), ("Ring 𝔖", vec!["a1", "b7", "c2", "d4"]), "{seed}");
        assert_eq!(field(&list.1[0], "text"), "What I try");
        assert_eq!(field(&list.1[1], "text"), "fn a");
    }
}

/// The ids that the reader made, by the order in which they came, since they are made by chance.
fn named(of: &Json, names: &mut BTreeMap<String, String>) -> Json {
    match of {
        Json::Object(fields) => {
            if let (Some("insert"), Some(cell)) = (of.get("do").and_then(Json::as_str), of.get("cell")) {
                let next = format!("new-{}", names.len() + 1);
                if !["a1", "b7", "c2", "d4"].contains(&field(cell, "id")) {
                    names.entry(field(cell, "id").to_owned()).or_insert(next);
                }
            }
            Json::Object(fields.iter().map(|(name, value)| (name.clone(), named(value, names))).collect())
        }
        Json::Array(items) => Json::Array(items.iter().map(|item| named(item, names)).collect()),
        Json::String(text) => Json::String(names.get(text).unwrap_or(text).clone()),
        other => other.clone(),
    }
}

#[test]
fn the_conversation_of_the_window_s_stand_in_is_this_one() {
    let (file, mut names) = (later(), BTreeMap::new());
    let opened = Opened::of(&file);
    let first = opened.answer();
    let ran = result("15", "fn ab", 1300);
    let edits = [
        r#"{"do":"title","title":"Second ring"}"#.to_owned(),
        r#"{"do":"insert","at":1,"kind":"script","module":"probe","text":"fn p"}"#.to_owned(),
        r#"{"do":"insert","at":0,"kind":"text"}"#.to_owned(),
        r#"{"do":"insert","at":6,"kind":"picture","name":"b.png","sha256":"PIC","bytes":12,"caption":"two"}"#
            .replace("PIC", &sha256_hex("b")),
        r#"{"do":"insert","at":9,"kind":"text"}"#.to_owned(),
        r#"{"do":"text","cell":"new-2","start":0,"end":0,"text":"é𝔖","joins":true}"#.to_owned(),
        r#"{"do":"text","cell":"new-2","start":3,"end":3,"text":"!","joins":true}"#.to_owned(),
        r#"{"do":"text","cell":"new-2","start":2,"end":3,"text":""}"#.to_owned(),
        r#"{"do":"text","cell":"b7","start":4,"end":4,"text":"b"}"#.to_owned(),
        format!(r#"{{"do":"result","cell":"b7","result":{ran}}}"#),
        r#"{"do":"back"}"#.to_owned(),
        r#"{"do":"again"}"#.to_owned(),
        r#"{"do":"move","cell":"b7","to":0}"#.to_owned(),
        r#"{"do":"move","cell":"b7","to":9}"#.to_owned(),
        r#"{"do":"kind","cell":"b7","to":"text"}"#.to_owned(),
        r#"{"do":"back"}"#.to_owned(),
        r#"{"do":"kind","cell":"b7","to":"script"}"#.to_owned(),
        r#"{"do":"kind","cell":"a1","to":"script","module":"from"}"#.to_owned(),
        r#"{"do":"module","cell":"a1","module":"other"}"#.to_owned(),
        r#"{"do":"module","cell":"d4","module":"other"}"#.to_owned(),
        r#"{"do":"caption","cell":"d4","caption":"before"}"#.to_owned(),
        r#"{"do":"caption","cell":"b7","caption":"before"}"#.to_owned(),
        r#"{"do":"remove","cell":"b7"}"#.to_owned(),
        format!(r#"{{"do":"result","cell":"b7","result":{ran}}}"#),
        r#"{"do":"back"}"#.to_owned(),
        r#"{"do":"remove","cell":"c2"}"#.to_owned(),
        r#"{"do":"back"}"#.to_owned(),
        r#"{"do":"text","cell":"c2","start":0,"end":0,"text":"x"}"#.to_owned(),
        r#"{"do":"result","cell":"b7","result":null}"#.to_owned(),
        r#"{"do":"result","cell":"c2","result":null}"#.to_owned(),
        r#"{"do":"back"}"#.to_owned(),
        r#"{"do":"back"}"#.to_owned(),
        r#"{"do":"back"}"#.to_owned(),
        r#"{"do":"back"}"#.to_owned(),
        r#"{"do":"back"}"#.to_owned(),
        r#"{"do":"back"}"#.to_owned(),
        r#"{"do":"back"}"#.to_owned(),
        r#"{"do":"back"}"#.to_owned(),
        r#"{"do":"back"}"#.to_owned(),
        r#"{"do":"back"}"#.to_owned(),
        r#"{"do":"back"}"#.to_owned(),
        r#"{"do":"back"}"#.to_owned(),
        r#"{"do":"back"}"#.to_owned(),
        r#"{"do":"again"}"#.to_owned(),
        r#"{"do":"title","title":"Third"}"#.to_owned(),
        r#"{"do":"again"}"#.to_owned(),
    ];
    let mut talk = Vec::new();
    for edit in edits {
        // The edit names a new cell by the name that it has in the file.
        let real = names.iter().fold(edit.clone(), |edit, (id, name): (&String, &String)| {
            edit.replace(&format!("\"{name}\""), &format!("\"{id}\""))
        });
        let code = opened.try_edit(&real);
        let said = if code == M6E_OK { opened.answer() } else { json::parse(opened.error().as_bytes()).unwrap() };
        talk.push(json::object([
            ("edit", json::parse(edit.as_bytes()).unwrap()),
            ("code", Json::Int(code.into())),
            ("says", named(&said, &mut names)),
        ]));
    }
    let lines: Vec<String> = talk.iter().map(|one| format!("    {}", one.canonical())).collect();
    let now = format!(
        "{{\n  \"format\": \"magic600-notebook-conversation\",\n  \"file\": {},\n  \"opened\": {},\n  \"talk\": [\n{}\n  ]\n}}\n",
        quoted(&file),
        first.canonical(),
        lines.join(",\n")
    );
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/notebook-conversation.json");
    if std::env::var_os("C600_WRITE_ANSWERS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &now).unwrap();
    }
    let kept = std::fs::read_to_string(&path).unwrap_or_default();
    assert_eq!(kept, now, "the reader answers otherwise than the kept talk; C600_WRITE_ANSWERS=1 writes it again");
}
