//! The notebook's file and its edits (ADR-D01.59; package P7-H1, tests 1 and 2 of its brief).
//!
//! What must never happen here:
//! 1. A file that this program wrote changes by being read and written, or what another build put into one is lost.
//! 2. A file that is damaged, cut or too large is read in part, or refused without the cell and the line.
//! 3. An edit cannot be taken back, or one that is refused changes something.
//! 4. A result stands without its step, or reads as one of a text that did not run.
//! 5. A picture's name leads out of its folder, or to the file of another picture.

use c600_editor::notebook::{
    apply, name_key, picture_name, pictures_folder, plain_name, read, write, Body, Cell, CellResult, Edit, Kind,
    Member, Notebook, Problem, MAX_BYTES, MAX_CELLS, MAX_CELL_BYTES, MAX_DEPTH, MAX_NUMBER, MAX_PICTURES,
    MAX_PICTURE_BYTES,
};
use c600_syntax::sha256_hex;

/// Numbers by chance that are the same at each run.
struct Chance(u64);

impl Chance {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn one<T: Copy>(&mut self, of: &[T]) -> T {
        of[self.below(of.len())]
    }

    /// A text with what a file could break: quotes, escapes, line ends, characters of each width, brackets.
    fn text(&mut self) -> String {
        let parts = [
            "a",
            "ring ",
            "\"",
            "\\",
            "\n",
            "\r\n",
            "\t",
            "\u{0}",
            "\u{1f}",
            "\u{7f}",
            "/",
            "é",
            "环",
            "𝔖",
            "\u{2028}",
            "\u{feff}",
            "{",
            "]",
            ",\n",
            "\\u0041",
            "\u{8}\u{c}",
            "],\"unknown\":{}}",
        ];
        (0..self.below(12)).map(|_| self.one(&parts)).collect()
    }

    fn digest(&mut self) -> String {
        sha256_hex(&self.next().to_le_bytes())
    }

    /// Members of a later build, as they stand in a file after the known ones.
    fn members(&mut self) -> String {
        const VALUES: [&str; 9] = [
            "null",
            "true",
            "-0.50e+07",
            "123456789012345678901234567890",
            r#""\ud800 half, \u00e9, \/""#,
            r#"{"b":1,"a":[1,2,{"c":" , : "}],"a":2}"#,
            "[]",
            "{}",
            r#""\\\" }""#,
        ];
        let n = if self.below(3) == 0 { self.below(4) } else { 0 };
        (0..n).map(|n| format!(",{}:{}", quoted(&format!("later {n}é\"")), self.one(&VALUES))).collect()
    }
}

/// A text as the file has it, written without the program's own writer.
fn quoted(text: &str) -> String {
    let escaped = |c: char| match c {
        '"' => "\\\"".to_owned(),
        '\\' => "\\\\".to_owned(),
        '\n' => "\\n".to_owned(),
        '\r' => "\\r".to_owned(),
        '\t' => "\\t".to_owned(),
        '\u{8}' => "\\b".to_owned(),
        '\u{c}' => "\\f".to_owned(),
        c if c < ' ' => format!("\\u{:04x}", u32::from(c)),
        c => c.to_string(),
    };
    format!("\"{}\"", text.chars().map(escaped).collect::<String>())
}

fn text_cell(id: &str, text: &str) -> String {
    format!(r#"{{"id":{},"kind":"text","text":{}}}"#, quoted(id), quoted(text))
}

fn picture_cell(id: &str, name: &str, sha256: &str, bytes: u64) -> String {
    let (id, name) = (quoted(id), quoted(name));
    format!(r#"{{"id":{id},"kind":"picture","name":{name},"sha256":"{sha256}","bytes":{bytes},"caption":""}}"#)
}

/// The file with the title and the lines of the cells.
fn file(title: &str, cells: &[String], last: &str) -> String {
    let end = if cells.is_empty() { "" } else { "\n" };
    let (title, cells) = (quoted(title), cells.join(",\n"));
    format!("{{\"format\":\"600-cell-notebook-1\",\"title\":{title},\"cells\":[\n{cells}{end}],\"unknown\":{last}}}\n")
}

fn chance_cell(chance: &mut Chance, n: usize) -> String {
    let (id, extra) = (quoted(&format!("{n}{}", chance.text())), chance.members());
    let text = chance.text();
    match chance.below(5) {
        0 | 1 => format!(r#"{{"id":{id},"kind":"text","text":{}{extra}}}"#, quoted(&text)),
        2 => {
            let result = match chance.below(3) {
                0 => String::new(),
                _ => format!(
                    r#","result":{{"text":{},"value":"{}","step":{},"state":"{}","source":"{}","run":{}{}}}"#,
                    quoted(&chance.text()),
                    chance.digest(),
                    chance.next() % (MAX_NUMBER + 1),
                    chance.digest(),
                    if chance.below(2) == 0 { sha256_hex(text.as_bytes()) } else { chance.digest() },
                    quoted(&chance.text()),
                    chance.members()
                ),
            };
            let module = quoted(&chance.text());
            format!(r#"{{"id":{id},"kind":"script","module":{module},"text":{}{result}{extra}}}"#, quoted(&text))
        }
        3 => format!(
            r#"{{"id":{id},"kind":"picture","name":"ring {n}.png","sha256":"{}","bytes":{},"caption":{}{extra}}}"#,
            chance.digest(),
            chance.next() % (MAX_PICTURE_BYTES + 1),
            quoted(&text)
        ),
        _ => format!(r#"{{"id":{id},"kind":"graph {n}","text":[1, 2],"name":null{extra}}}"#).replace("[1, 2]", "[1,2]"),
    }
}

fn chance_file(chance: &mut Chance) -> String {
    let cells: Vec<_> = (0..chance.below(9)).map(|n| chance_cell(chance, n)).collect();
    let unknown = chance.one(&["{}", r#"{"later":[1.0,"é"]}"#, "null"]);
    file(&chance.text(), &cells, &format!("{unknown}{}", chance.members()))
}

fn wrong(file: impl AsRef<[u8]>) -> Problem {
    read(file.as_ref()).expect_err("this file is refused")
}

fn cell(notebook: &Notebook, n: usize) -> &Cell {
    &notebook.cells()[n]
}

#[test]
fn n1_300_notebooks_come_back_byte_for_byte() {
    let mut chance = Chance(600);
    let (mut others, mut kept) = (0, 0);
    for n in 0..300 {
        let file = chance_file(&mut chance);
        let notebook = read(file.as_bytes()).unwrap_or_else(|why| panic!("{n}: {why}\n{file}"));
        assert_eq!(String::from_utf8(write(&notebook)).unwrap(), file, "{n}");
        assert_eq!(notebook.size(), file.len(), "{n}");
        assert_eq!(notebook.cells().len() + 2, file.lines().count(), "{n}: a line for each cell");
        others += notebook.cells().iter().filter(|cell| matches!(cell.body, Body::Other { .. })).count();
        kept += notebook.cells().iter().map(|cell| cell.extra.len()).sum::<usize>() + notebook.extra().len();
    }
    assert!(others > 100 && kept > 300, "{others} cells of another kind, {kept} unknown members");
}

/// The example of the brief, which is the form of the file for whoever else reads one.
#[test]
fn n1_the_form_is_the_one_of_the_brief() {
    let digest = |text: &str| sha256_hex(text.as_bytes());
    let (value, state, source) = (digest("14"), digest("state"), digest("edition \"6cs-1\";"));
    let file = format!(
        "{{\"format\":\"600-cell-notebook-1\",\"title\":\"Second ring\",\"cells\":[\n\
         {{\"id\":\"a1\",\"kind\":\"text\",\"text\":\"What I try today: …\"}},\n\
         {{\"id\":\"b7\",\"kind\":\"script\",\"module\":\"ring-count\",\"text\":\"edition \\\"6cs-1\\\";\",\
         \"result\":{{\"text\":\"14\",\"value\":\"{value}\",\"step\":1204,\"state\":\"{state}\",\"source\":\"{source}\",\
         \"run\":\"r1\"}}}},\n\
         {{\"id\":\"c2\",\"kind\":\"picture\",\"name\":\"ring.png\",\"sha256\":\"{value}\",\"bytes\":48211,\
         \"caption\":\"after step 1204\"}}\n\
         ],\"unknown\":{{}}}}\n"
    );
    // Made by edits alone it is the same file.
    let mut notebook = Notebook::new("Second ring").unwrap();
    let result = CellResult {
        text: "14".to_owned(),
        value: value.clone(),
        step: 1204,
        state,
        source,
        run: "r1".to_owned(),
        extra: Vec::new(),
    };
    let new = |id: &str, body: Body| Cell { id: id.to_owned(), body, extra: Vec::new() };
    let cells = [
        new("a1", Body::Text { text: "What I try today: …".to_owned() }),
        new(
            "b7",
            Body::Script {
                module: "ring-count".to_owned(),
                text: "edition \"6cs-1\";".to_owned(),
                result: Some(result),
            },
        ),
        new(
            "c2",
            Body::Picture {
                name: "ring.png".to_owned(),
                sha256: value,
                bytes: 48211,
                caption: "after step 1204".to_owned(),
            },
        ),
    ];
    for (at, cell) in cells.into_iter().enumerate() {
        apply(&mut notebook, Edit::Insert { at, cell }).unwrap();
    }
    assert_eq!(String::from_utf8(write(&notebook)).unwrap(), file);
    assert_eq!(read(file.as_bytes()).unwrap(), notebook);
    let empty = write(&Notebook::new("").unwrap());
    assert_eq!(
        String::from_utf8(empty).unwrap(),
        "{\"format\":\"600-cell-notebook-1\",\"title\":\"\",\"cells\":[\n],\"unknown\":{}}\n"
    );
}

/// Another build may order and space its file as it likes, and what this one does not know stays, in cells and results too.
#[test]
fn n1_a_file_of_another_build_keeps_what_is_not_known() {
    let (one, two) = (sha256_hex(b"1"), sha256_hex(b"2"));
    let theirs = format!(
        r#"
{{ "theme" : {{ "ink" : [ 1.50 , "a b" ] , "at" : null }} ,
  "cells" : [
    {{ "tags" : [ "x" ,
         "y" ] , "text" : "\u0041 \/ \ud835\udd16" , "kind" : "text" , "id" : "a" }} ,
    {{ "kind" : "script" , "id" : "b" , "text" : "" , "module" : "m" , "colour" : "red" ,
       "result" : {{ "cost" : 1e3 , "run" : "r" , "source" : "{one}" , "state" : "{one}" , "step" : 7 ,
                     "value" : "{two}" , "text" : "t" }} }} ,
    {{ "kind" : "graph" , "id" : "c" , "points" : [ [ 0 , 1 ] ] , "result" : 5 }} ,
    {{ "kind" : "script" , "id" : "d" , "text" : "" , "module" : "" , "result" : null }}
  ] , "title" : "T" , "format" : "600-cell-notebook-1" }}
"#
    );
    let ours = [
        r#"{"id":"a","kind":"text","text":"A / 𝔖","tags":["x","y"]}"#.to_owned(),
        format!(
            r#"{{"id":"b","kind":"script","module":"m","text":"","result":{{"text":"t","value":"{two}","step":7,"state":"{one}","source":"{one}","run":"r","cost":1e3}},"colour":"red"}}"#
        ),
        r#"{"id":"c","kind":"graph","points":[[0,1]],"result":5}"#.to_owned(),
        r#"{"id":"d","kind":"script","module":"","text":""}"#.to_owned(),
    ];
    let ours = file("T", &ours, r#"{},"theme":{"ink":[1.50,"a b"],"at":null}"#);
    let mut notebook = read(theirs.as_bytes()).unwrap();
    assert_eq!(String::from_utf8(write(&notebook)).unwrap(), ours);
    let names =
        |members: &[Member]| members.iter().map(|one| (one.name().to_owned(), one.value().to_owned())).collect();
    let of_c: Vec<(String, String)> = names(&cell(&notebook, 2).extra);
    assert_eq!(of_c, [("points".to_owned(), "[[0,1]]".to_owned()), ("result".to_owned(), "5".to_owned())]);

    // Edits beside them and in them leave them where they are, and a cell of an unknown kind can be moved and removed.
    let whole =
        |id: &str, text: &str, end: usize| Edit::Text { cell: id.to_owned(), start: 0, end, text: text.to_owned() };
    apply(&mut notebook, whole("a", "", "A / 𝔖".len())).unwrap();
    apply(&mut notebook, whole("b", "x", 0)).unwrap();
    apply(&mut notebook, Edit::Move { cell: "c".to_owned(), to: 0 }).unwrap();
    let file = String::from_utf8(write(&notebook)).unwrap();
    for kept in [r#""tags":["x","y"]"#, r#""cost":1e3"#, r#""colour":"red""#, r#""points":[[0,1]],"result":5}"#, "1.50"]
    {
        assert!(file.contains(kept), "{kept}: {file}");
    }
    let back = apply(&mut notebook, Edit::Remove { cell: "c".to_owned() }).unwrap();
    apply(&mut notebook, back).unwrap();
    assert_eq!(String::from_utf8(write(&notebook)).unwrap(), file);
    assert!(apply(&mut notebook, whole("c", "x", 0)).unwrap_err().why.contains("no text"));
}

#[test]
fn n2_a_wrong_file_is_refused_with_its_cell_and_line() {
    let digest = sha256_hex(b"");
    let good = [
        text_cell("a", "one"),
        format!(
            r#"{{"id":"b","kind":"script","module":"m","text":"t","result":{{"text":"14","value":"{digest}","step":3,"state":"{digest}","source":"{digest}","run":"r"}}}}"#
        ),
        picture_cell("c", "ring.png", &digest, 5),
    ];
    let whole = file("T", &good, "{}");
    assert!(read(whole.as_bytes()).is_ok());
    // Each: what stands in the good file, what stands there instead, the cell, the line, and a part of what is said.
    let no_digest = "no SHA-256 digest of 64 small hexadecimal digits";
    let no_number = "no whole number from 0 to 9007199254740991";
    let big = digest.to_uppercase();
    let cases: &[(&str, &str, Option<usize>, usize, &str)] = &[
        (
            "notebook-1",
            "notebook-2",
            None,
            1,
            "a later version of the program wrote this notebook (600-cell-notebook-2)",
        ),
        ("600-cell-notebook-1", "c600-log-draft", None, 1, "this is no notebook"),
        ("\"format\"", "\"form\"", None, 1, "this is no notebook"),
        ("\"title\":\"T\",", "", None, 1, "it has no `title`"),
        ("\"title\":\"T\"", "\"title\":5", None, 1, "its `title` is no text"),
        ("\"cells\"", "\"cell\"", None, 1, "it has no `cells`"),
        (",\"unknown\":{}", ",\"title\":\"\"", None, 5, "the member `title` is there twice"),
        ("],\"unknown\":{}}", "],\"unknown\":{}} x", None, 5, "something follows the notebook"),
        ("\"id\":\"b\",", "", Some(2), 3, "it has no `id`"),
        ("\"id\":\"b\"", "\"id\":\"\"", Some(2), 3, "its id is empty"),
        ("\"id\":\"b\"", "\"id\":\"a\"", Some(2), 3, "cell 1 has the same id"),
        ("\"id\":\"b\"", "\"id\":\"b\",\"id\":\"b\"", Some(2), 3, "the member `id` is there twice"),
        ("\"kind\":\"script\",", "", Some(2), 3, "it has no `kind`"),
        ("\"text\":\"one\"", "\"text\":1", Some(1), 2, "its `text` is no text"),
        ("\"text\":\"one\"", "\"text\":\"\\ud800\"", Some(1), 2, "its `text` is no text"),
        ("\"text\":\"one\"", "\"text\":\"\\ud800\\u0041\"", Some(1), 2, "its `text` is no text"),
        ("\"text\":\"one\"", "\"text\":\"o\tne\"", Some(1), 2, "a control character stands in a text"),
        ("\"text\":\"one\"", "\"text\":\"o\r\nne\"", Some(1), 2, "a control character stands in a text"),
        ("\"text\":\"one\"", "\"text\":\"\\x\"", Some(1), 2, "this escape is none of JSON's"),
        ("\"text\":\"one\"", "\"text\":\"\\u00g0\"", Some(1), 2, "four hexadecimal digits"),
        ("\"text\":\"one\"", "\"text\":one", Some(1), 2, "this is no JSON value"),
        ("\"text\":\"one\"", "\"text\":\"one\",", Some(1), 2, "a text in quotes is needed here"),
        ("\"text\":\"one\"", "\"text\" \"one\"", Some(1), 2, "a `:` is needed here"),
        ("\"text\":\"one\"", "\"text\":\"one\",\"z\":01", Some(1), 2, "a `,` or a `}` is needed here"),
        ("\"text\":\"one\"", "\"text\":\"one\",\"z\":-", Some(1), 2, "a digit is needed here"),
        ("\"text\":\"one\"", "\"text\":\"one\",\"z\":1.", Some(1), 2, "a digit is needed here"),
        ("\"text\":\"one\"", "\"text\":\"one\",\"z\":NaN", Some(1), 2, "this is no JSON value"),
        ("\"text\":\"one\"", "\"text\":\"one\",\"\\udc00\":1", Some(1), 2, "a member's name is no text"),
        ("\"module\":\"m\",", "", Some(2), 3, "it has no `module`"),
        ("\"step\":3,", "", Some(2), 3, "it has no `step`"),
        ("\"step\":3", "\"step\":null", Some(2), 3, no_number),
        ("\"step\":3", "\"step\":\"3\"", Some(2), 3, no_number),
        ("\"step\":3", "\"step\":-3", Some(2), 3, no_number),
        ("\"step\":3", "\"step\":3.0", Some(2), 3, no_number),
        ("\"step\":3", "\"step\":9007199254740992", Some(2), 3, no_number),
        ("\"source\":\"", "\"source\":\"0", Some(2), 3, no_digest),
        (",\"run\":\"r\"", "", Some(2), 3, "it has no `run`"),
        (&format!("\"sha256\":\"{digest}\""), &format!("\"sha256\":\"{big}\""), Some(3), 4, no_digest),
        ("\"bytes\":5", "\"bytes\":16777217", Some(3), 4, "its picture has more than 16 MB"),
        ("\"name\":\"ring.png\"", "\"name\":\"../ring.png\"", Some(3), 4, "the name of its picture has a slash"),
        (",\"caption\":\"\"", "", Some(3), 4, "it has no `caption`"),
        ("{\"id\":\"c\"", "7,{\"id\":\"c\"", Some(3), 4, "a cell is an object"),
        ("},\n{\"id\":\"c\"", "}\n{\"id\":\"c\"", None, 4, "a `,` or a `]` is needed here"),
    ];
    for (n, (from, to, cell, line, why)) in cases.iter().enumerate() {
        assert_eq!(whole.matches(from).count(), 1, "{n}: {from}");
        let problem = wrong(whole.replace(from, to));
        assert_eq!((problem.cell, problem.line), (*cell, *line), "{n}: {to}: {problem}");
        assert!(problem.why.contains(why), "{n}: {to}: {problem}");
    }
    let mut result = whole.replace("\"result\":{", "\"result\":[{").replace("\"run\":\"r\"}", "\"run\":\"r\"}]");
    let problem = wrong(&result);
    assert_eq!((problem.cell, problem.line, &*problem.why), (Some(2), 3, "a result is an object `{…}`"));
    result = whole.replace("\"cells\":[", "\"cells\":{\"x\":[").replace("],\"unknown\"", "]},\"unknown\"");
    assert_eq!(wrong(&result).why, "its `cells` are no list");

    // Encodings and line ends, in the file and between the cells.
    let marked = [b"\xef\xbb\xbf", whole.as_bytes()].concat();
    assert_eq!((wrong(&marked).line, wrong(&marked).why.contains("byte-order mark")), (1, true));
    let returns = wrong(whole.replace('\n', "\r\n"));
    assert_eq!((returns.line, returns.why.contains("carriage return")), (1, true), "{returns}");
    let later = wrong(whole.replace("},\n{\"id\":\"c\"", "},\r\n{\"id\":\"c\""));
    assert_eq!((later.line, later.why.contains("carriage return")), (3, true), "{later}");
    let mut bytes = whole.clone().into_bytes();
    let at = whole.find("\"14\"").unwrap() + 1;
    bytes[at] = 0xff;
    let problem = wrong(&bytes);
    assert_eq!((problem.cell, problem.line, &*problem.why), (Some(2), 3, "the text is not UTF-8"));
    let after = [whole.as_bytes(), b"\xc3"].concat();
    assert_eq!((wrong(&after).line, &*wrong(&after).why), (6, "the text is not UTF-8"));
}

#[test]
fn n2_a_file_that_is_cut_anywhere_is_refused() {
    let mut chance = Chance(61);
    for _ in 0..12 {
        let whole = chance_file(&mut chance);
        let starts: Vec<_> = std::iter::once(0).chain(whole.match_indices('\n').map(|(at, _)| at + 1)).collect();
        let cells = read(whole.as_bytes()).unwrap().cells().len();
        // Only the last line feed can go: nothing is lost with it.
        for cut in 0..whole.len() - 1 {
            let problem = wrong(&whole.as_bytes()[..cut]);
            let line = starts.iter().filter(|&&start| start <= cut).count();
            assert_eq!(problem.line, line, "{cut}: {problem}\n{whole}");
            // Inside a cell it is that cell's.
            let inside = (2..cells + 2).contains(&line) && cut > starts[line - 1] && cut < starts[line] - 2;
            let why = if whole.is_char_boundary(cut) {
                "the file ends before the notebook does"
            } else {
                "the text is not UTF-8"
            };
            assert_eq!(problem.why, why, "{cut}\n{whole}");
            assert!(!inside || problem.cell == Some(line - 1), "{cut}: {problem}\n{whole}");
        }
        assert_eq!(read(whole.trim_end().as_bytes()), read(whole.as_bytes()));
    }
}

/// Bytes that somebody changed are refused or read; what is read is written and read again as the same.
#[test]
fn n2_a_damaged_file_does_no_more_than_be_refused() {
    let mut chance = Chance(62);
    let mut fine = 0;
    for n in 0..4_000 {
        let mut bytes = chance_file(&mut chance).into_bytes();
        for _ in 0..1 + chance.below(3) {
            let at = chance.below(bytes.len());
            match chance.below(3) {
                0 => bytes[at] = chance.one(b"\"\\{}[],:0e-. \n\r\x00\xffx"),
                1 => drop(bytes.remove(at)),
                _ => bytes.insert(at, chance.one(b"\"\\{}[],:0e-. \n\r\x00\xffx")),
            }
        }
        match read(&bytes) {
            Ok(notebook) => {
                fine += 1;
                let written = write(&notebook);
                assert_eq!(read(&written).as_ref(), Ok(&notebook), "{n}");
                assert_eq!(written.len(), notebook.size(), "{n}");
            }
            Err(problem) => {
                let lines = 1 + bytes.iter().filter(|&&b| b == b'\n').count();
                assert!((1..=lines).contains(&problem.line) && !problem.why.is_empty(), "{n}: {problem}");
            }
        }
    }
    assert!((100..3_900).contains(&fine), "{fine} were read");
}

#[test]
fn n2_each_limit_holds_and_one_above_is_refused() {
    let told = |file: &str| {
        let problem = wrong(file);
        (problem.cell, problem.line, problem.why)
    };
    let cells = |n: usize| (0..n).map(|n| text_cell(&n.to_string(), "")).collect::<Vec<_>>();
    let mut notebook = read(file("", &cells(MAX_CELLS), "{}").as_bytes()).unwrap();
    let many = "a notebook holds up to 1000 cells".to_owned();
    assert_eq!(told(&file("", &cells(MAX_CELLS + 1), "{}")), (Some(1001), 1002, many.clone()));
    let one =
        |id: &str, text: &str| Cell { id: id.to_owned(), body: Body::Text { text: text.to_owned() }, extra: vec![] };
    let before = write(&notebook);
    let problem = apply(&mut notebook, Edit::Insert { at: 5, cell: one("new", "") }).unwrap_err();
    assert_eq!((problem.cell, problem.why, write(&notebook) == before), (Some(6), many, true));

    // A cell, as its line in the file.
    let full = |id: &str, more: usize| "x".repeat(MAX_CELL_BYTES + more - text_cell(id, "").len());
    let large = "it has more than 1 MB".to_owned();
    let with = |more: usize| file("", &[text_cell("a", "one"), text_cell("b", &full("b", more))], "{}");
    let mut notebook = read(with(0).as_bytes()).unwrap();
    assert_eq!(with(0).lines().nth(2).unwrap().len(), MAX_CELL_BYTES);
    assert_eq!(told(&with(1)), (Some(2), 3, large.clone()));
    let before = write(&notebook);
    let add = |cell: &str| Edit::Text { cell: cell.to_owned(), start: 0, end: 0, text: "é".to_owned() };
    let problem = apply(&mut notebook, add("b")).unwrap_err();
    assert_eq!((problem.cell, problem.line, problem.why, write(&notebook) == before), (Some(2), 3, large, true));
    apply(&mut notebook, add("a")).unwrap();

    // The whole file.
    let mut lines: Vec<_> = (10..25).map(|n| text_cell(&n.to_string(), &full("10", 0))).collect();
    lines.push(text_cell("last", ""));
    let room = MAX_BYTES - file("", &lines, "{}").len();
    lines[15] = text_cell("last", &"y".repeat(room));
    let whole = file("", &lines, "{}");
    assert_eq!(whole.len(), MAX_BYTES);
    let mut notebook = read(whole.as_bytes()).unwrap();
    assert!(write(&notebook) == whole.as_bytes());
    let much = "a notebook has up to 16 MB without its pictures".to_owned();
    assert_eq!(told(&format!("{whole} ")), (None, 19, much.clone()));
    let mut refused = |edit: Edit| {
        let problem = apply(&mut notebook, edit).unwrap_err();
        assert!(write(&notebook) == whole.as_bytes());
        (problem.cell, problem.line, problem.why)
    };
    assert_eq!(refused(Edit::Title { title: "T".to_owned() }), (None, 1, much.clone()));
    assert_eq!(refused(add("last")), (Some(16), 17, much.clone()));
    assert_eq!(refused(Edit::Insert { at: 2, cell: one("new", "") }), (Some(3), 4, much.clone()));
    assert!(Notebook::new(&"T".repeat(MAX_BYTES)).unwrap_err().why == much);
    // A file that has no `unknown` would be written longer than it is.
    let bare = |title: &str| file(title, &lines, "{}").replace(",\"unknown\":{}", "");
    assert_eq!(told(&bare("T")), (None, 1, much));

    let pictures = |n: usize| {
        let of = |n: usize| picture_cell(&n.to_string(), &format!("{n}.png"), &sha256_hex(b""), MAX_PICTURE_BYTES);
        (0..n).map(of).collect::<Vec<_>>()
    };
    let mut notebook = read(file("", &pictures(MAX_PICTURES), "{}").as_bytes()).unwrap();
    let many = "a notebook holds up to 64 pictures".to_owned();
    assert_eq!(told(&file("", &pictures(MAX_PICTURES + 1), "{}")), (Some(65), 66, many.clone()));
    let picture = |name: &str, bytes: u64| Body::Picture {
        name: name.to_owned(),
        sha256: sha256_hex(b""),
        bytes,
        caption: String::new(),
    };
    let insert = |body: Body| Edit::Insert { at: 0, cell: Cell { id: "new".to_owned(), body, extra: vec![] } };
    assert_eq!(apply(&mut notebook, insert(picture("new.png", 1))).unwrap_err().why, many);
    apply(&mut notebook, Edit::Remove { cell: "3".to_owned() }).unwrap();
    let why = apply(&mut notebook, insert(picture("new.png", MAX_PICTURE_BYTES + 1))).unwrap_err().why;
    assert_eq!(why, "its picture has more than 16 MB");
    apply(&mut notebook, insert(picture("new.png", MAX_PICTURE_BYTES))).unwrap();

    // The file and the list of cells are two of the levels, and the cell is the third.
    let deep = |n: usize| {
        let cell = format!(r#"{{"id":"a","kind":"text","text":"","z":{}{}}}"#, "[".repeat(n), "]".repeat(n));
        file("", &[cell], "{}")
    };
    assert!(read(deep(MAX_DEPTH - 3).as_bytes()).is_ok());
    let why = "the file has more than 64 lists and objects inside each other".to_owned();
    assert_eq!(told(&deep(MAX_DEPTH - 2)), (Some(1), 2, why.clone()));
    assert_eq!(told(&deep(1_000_000 / 2)), (Some(1), 2, why));
}

/// A result has its step, and it is the result of the text that ran and of no other.
#[test]
fn n4_a_result_never_reads_as_one_of_a_text_that_did_not_run() {
    let mut notebook = Notebook::new("").unwrap();
    let script = Body::Script { module: "m".to_owned(), text: "fn a".to_owned(), result: None };
    let cell = Cell { id: "a".to_owned(), body: script, extra: vec![] };
    apply(&mut notebook, Edit::Insert { at: 0, cell }).unwrap();
    let is = |notebook: &Notebook| notebook.cells()[0].result_is_of_its_text();
    assert!(!is(&notebook), "it has none");
    let result = |of: &str| CellResult {
        text: "14".to_owned(),
        value: sha256_hex(b"14"),
        step: 12,
        state: sha256_hex(b"s"),
        source: sha256_hex(of.as_bytes()),
        run: "r".to_owned(),
        extra: vec![],
    };
    let give = |of: &str| Edit::Result { cell: "a".to_owned(), result: Some(result(of)) };
    apply(&mut notebook, give("fn a")).unwrap();
    assert!(is(&notebook));
    let text =
        |start: usize, end: usize, text: &str| Edit::Text { cell: "a".to_owned(), start, end, text: text.to_owned() };
    let back = apply(&mut notebook, text(4, 4, " ")).unwrap();
    assert!(!is(&notebook), "one blank is another text");
    let Body::Script { result: Some(old), .. } = &notebook.cells()[0].body else { panic!() };
    assert_eq!((old.step, &*old.text), (12, "14"), "the older result stays and says its step");
    assert!(!is(&read(&write(&notebook)).unwrap()), "also after a save");
    apply(&mut notebook, back).unwrap();
    assert!(is(&notebook), "the text that ran is there again");
    // A run that ends after the cell was changed gives an older result.
    apply(&mut notebook, text(0, 2, "view")).unwrap();
    apply(&mut notebook, give("fn a")).unwrap();
    assert!(!is(&notebook));
    // As a text it has none, and the way back has it.
    let back = apply(&mut notebook, Edit::Kind { cell: "a".to_owned(), to: Kind::Text }).unwrap();
    assert!(!String::from_utf8(write(&notebook)).unwrap().contains("result"));
    apply(&mut notebook, back).unwrap();
    let Body::Script { result: Some(old), .. } = &notebook.cells()[0].body else { panic!() };
    assert_eq!(*old, result("fn a"));
    // Neither a wrong digest nor a step that no reader keeps gets into a notebook.
    for (n, change) in [
        (|r| r.step = MAX_NUMBER + 1) as fn(&mut CellResult),
        |r| r.source = "0".repeat(63),
        |r| r.state = "G".repeat(64),
        |r| r.value = String::new(),
    ]
    .into_iter()
    .enumerate()
    {
        let (before, mut wrong) = (notebook.clone(), result(""));
        change(&mut wrong);
        assert!(apply(&mut notebook, Edit::Result { cell: "a".to_owned(), result: Some(wrong) }).is_err(), "{n}");
        assert_eq!(notebook, before, "{n}");
    }
}

/// An edit by chance, which may be one that is refused.
fn chance_edit(chance: &mut Chance, notebook: &Notebook, n: usize) -> Edit {
    let len = notebook.cells().len();
    let some = if len == 0 { None } else { Some(cell(notebook, chance.below(len))) };
    let id = some.map_or("none".to_owned(), |cell| cell.id.clone());
    let result = |chance: &mut Chance| CellResult {
        text: chance.text(),
        value: chance.digest(),
        step: chance.next() % 9_000,
        state: chance.digest(),
        source: chance.digest(),
        run: chance.text(),
        extra: vec![],
    };
    match chance.below(12) {
        0 => Edit::Title { title: chance.text() },
        1 | 2 => {
            // A cell from a file, so that some have members that are not known. One id in ten is there already.
            let made = read(file("", &[chance_cell(chance, n)], "{}").as_bytes()).unwrap();
            let mut cell = made.cells()[0].clone();
            cell.id = if chance.below(10) == 0 { id } else { notebook.fresh_id() };
            Edit::Insert { at: chance.below(len + 2), cell }
        }
        3 => Edit::Remove { cell: id },
        4 | 5 => Edit::Move { cell: id, to: chance.below(len + 1) },
        6 | 7 => {
            let text = match some.map(|cell| &cell.body) {
                Some(Body::Text { text } | Body::Script { text, .. }) => text.len(),
                _ => 3,
            };
            let start = chance.below(text + 2);
            Edit::Text { cell: id, start, end: start + chance.below(4), text: chance.text() }
        }
        8 => Edit::Kind {
            cell: id,
            to: match chance.below(2) {
                0 => Kind::Text,
                _ => Kind::Script { module: chance.text(), result: None },
            },
        },
        9 => Edit::Module { cell: id, module: chance.text() },
        10 => Edit::Result { cell: id, result: if chance.below(3) == 0 { None } else { Some(result(chance)) } },
        _ => Edit::Caption { cell: id, caption: chance.text() },
    }
}

#[test]
fn n3_1000_edits_in_a_row_go_all_back_and_forth_again() {
    let mut chance = Chance(63);
    let mut notebook = read(chance_file(&mut chance).as_bytes()).unwrap();
    let (mut states, mut back, mut refused) = (vec![write(&notebook)], Vec::new(), 0);
    let mut kinds = std::collections::BTreeMap::<String, usize>::new();
    for n in 0.. {
        if back.len() == 1_000 {
            break;
        }
        let edit = chance_edit(&mut chance, &notebook, 100 + n);
        let kind = format!("{edit:?}").split([' ', '{']).next().unwrap().to_owned();
        let before = notebook.clone();
        match apply(&mut notebook, edit) {
            Ok(edit) => {
                *kinds.entry(kind).or_default() += 1;
                back.push(edit);
                let written = write(&notebook);
                assert_eq!(read(&written).as_ref(), Ok(&notebook), "{n}");
                states.push(written);
            }
            Err(problem) => {
                refused += 1;
                assert_eq!(notebook, before, "{n}: {problem}");
            }
        }
    }
    assert!(kinds.len() == 9 && kinds.values().all(|&n| n > 10) && refused > 100, "{kinds:?}, {refused} refused");
    let mut forth = Vec::new();
    for (n, edit) in back.into_iter().enumerate().rev() {
        forth.push(apply(&mut notebook, edit).unwrap());
        assert!(write(&notebook) == states[n], "back to {n}");
    }
    for (n, edit) in forth.into_iter().rev().enumerate() {
        apply(&mut notebook, edit).unwrap();
        assert!(write(&notebook) == states[n + 1], "forth to {}", n + 1);
    }
}

#[test]
fn n3_an_edit_that_is_refused_says_why() {
    let digest = sha256_hex(b"");
    let cells = [
        text_cell("a", "é𝔖"),
        picture_cell("p", "ring.png", &digest, 5),
        r#"{"id":"t","kind":"text","text":"","module":7}"#.to_owned(),
    ];
    let mut notebook = read(file("", &cells, "{}").as_bytes()).unwrap();
    let before = notebook.clone();
    let id = |id: &str| id.to_owned();
    let text = |cell: &str, start, end| Edit::Text { cell: id(cell), start, end, text: "x".to_owned() };
    let picture = |name: &str, bytes| {
        let body = Body::Picture { name: id(name), sha256: digest.clone(), bytes, caption: String::new() };
        Edit::Insert { at: 3, cell: Cell { id: id("new"), body, extra: vec![] } }
    };
    let other = |kind: &str| Edit::Insert {
        at: 1,
        cell: Cell { id: id("new"), body: Body::Other { kind: id(kind) }, extra: vec![] },
    };
    let script = Kind::Script { module: String::new(), result: None };
    let place = "the place of the change is not in its text";
    let twin = "cell 2 has another picture whose file has the same name";
    for (edit, cell, why) in [
        (text("gone", 0, 0), None, "the cell is not there any more"),
        (Edit::Remove { cell: id("gone") }, None, "the cell is not there any more"),
        (text("a", 1, 2), Some(1), place),
        (text("a", 0, 3), Some(1), place),
        (text("a", 2, 0), Some(1), place),
        (text("a", 0, 7), Some(1), place),
        (text("p", 0, 0), Some(2), "it has no text"),
        (Edit::Move { cell: id("a"), to: 3 }, Some(1), "it cannot go there: there are 3 cells"),
        (Edit::Insert { at: 4, cell: before.cells()[0].clone() }, None, "it has 3 cells, so none can be put there"),
        (Edit::Insert { at: 0, cell: before.cells()[2].clone() }, Some(1), "cell 3 has the same id"),
        (Edit::Kind { cell: id("p"), to: Kind::Text }, Some(2), "only text and scripts change into each other"),
        // Both would stand under one name, and what another build wrote there would be lost.
        (
            Edit::Kind { cell: id("t"), to: script },
            Some(3),
            "it has a member `module` already, which this build does not know",
        ),
        (Edit::Module { cell: id("a"), module: id("m") }, Some(1), "it is no script"),
        (Edit::Result { cell: id("a"), result: None }, Some(1), "it is no script, so it has no result"),
        (Edit::Caption { cell: id("a"), caption: id("c") }, Some(1), "it is no picture"),
        (picture("RING.png", 5), Some(4), twin),
        (picture("ring.png", 6), Some(4), twin),
        (picture("..", 5), Some(4), "the name of its picture ends with a dot or a blank"),
        (other("script"), Some(2), "its kind is a known one"),
    ] {
        let problem = apply(&mut notebook, edit.clone()).unwrap_err();
        assert_eq!((problem.cell, &*problem.why), (cell, why), "{edit:?}");
        assert_eq!(problem.line, cell.map_or(1, |cell| cell + 1), "{edit:?}");
        assert_eq!(notebook, before, "{edit:?}");
    }
    // One picture may stand in two cells.
    apply(&mut notebook, picture("ring.png", 5)).unwrap();
    assert_eq!(read(&write(&notebook)), Ok(notebook));
}

#[test]
fn n5_a_pictures_name_stays_in_its_folder() {
    for name in
        ["ring.png", "环 2.png", "a", ".hidden", "null.png", "com.png", "com10.png", "lpt.1", " a", "a..b", "console"]
    {
        assert_eq!(plain_name(name), Ok(()), "{name}");
    }
    let bad = [
        "",
        ".",
        "..",
        "a/b",
        "/a",
        "a\\b",
        "\\\\host\\a",
        "../a.png",
        "..\\a.png",
        "C:a.png",
        "C:\\a.png",
        "a.png:stream",
        "a\0",
        "a\n",
        "a\u{85}",
        "a?",
        "a*",
        "a|b",
        "<a",
        "a>",
        "\"a",
        "a.",
        "a ",
        "a. ",
        "a.png.",
        "a.png ",
        "NUL",
        "nul",
        "NUL.png",
        "nul.tar.gz",
        "NUL .png",
        "con",
        "Aux.PNG",
        "prn.png",
        "COM1.png",
        "com0",
        "lpt9.png",
        "COM¹.png",
        "LPT³",
        "CONIN$",
        "conout$.png",
        "Clock$",
    ];
    for name in bad {
        assert!(plain_name(name).is_err(), "{name:?}");
        assert!(!picture_name(name), "{name:?}");
        let cells = [text_cell("a", ""), picture_cell("p", name, &sha256_hex(b""), 5)];
        let problem = wrong(file("", &cells, "{}"));
        assert_eq!((problem.cell, problem.line), (Some(2), 3), "{name:?}: {problem}");
        assert!(problem.why.starts_with("the name of its picture "), "{name:?}: {problem}");
    }
    assert_eq!(plain_name(&"a".repeat(255)), Ok(()));
    assert_eq!(plain_name(&"é".repeat(128)), Err("has more than 255 bytes"));

    // Twins on a system that does not look at the case.
    for (one, other) in [("ring.png", "Ring.PNG"), ("é.png", "É.png"), ("ǆ.png", "ǅ.png"), ("σ.png", "ς.png")] {
        assert_eq!(name_key(one), name_key(other), "{one} {other}");
        let of = |id: &str, name: &str, text: &[u8]| picture_cell(id, name, &sha256_hex(text), 5);
        let problem = wrong(file("", &[of("a", one, b""), of("b", other, b"")], "{}"));
        assert_eq!((problem.cell, problem.line), (Some(2), 3), "{problem}");
        assert!(problem.why.contains("cell 1 has another picture whose file has the same name"), "{problem}");
        assert!(read(file("", &[of("a", one, b""), of("b", one, b"")], "{}").as_bytes()).is_ok());
        assert!(read(file("", &[of("a", one, b""), of("b", one, b"x")], "{}").as_bytes()).is_err());
    }
    assert_ne!(name_key("ring.png"), name_key("ring2.png"));

    // A notebook of another build may name other files, which this one neither writes nor shows.
    for (name, is) in [("a.png", true), ("a.JPG", true), ("a.jpeg", true), ("a.webp", true), ("a.bmp", true)]
        .into_iter()
        .chain(["a", "png", "a.svg", "desktop.ini", "a.png.lnk", "a.scf", "a.exe", "NUL.png"].map(|name| (name, false)))
    {
        assert_eq!(picture_name(name), is, "{name}");
    }

    for (file, folder) in [
        ("ring.6nb", Some("ring.files")),
        ("Ring 2.6NB", Some("Ring 2.files")),
        ("a.b.6nb", Some("a.b.files")),
        ("环.6nb", Some("环.files")),
        (".6nb", None),
        ("ring.6cs", None),
        ("ring", None),
        ("环", None),
        ("", None),
        ("a/ring.6nb", None),
        ("NUL.6nb", None),
    ] {
        assert_eq!(pictures_folder(file).as_deref(), folder, "{file}");
    }
    let long = format!("{}.6nb", "a".repeat(251));
    assert_eq!((plain_name(&long), pictures_folder(&long)), (Ok(()), None), "its folder would have a longer name");
}

#[test]
fn n3_an_id_is_never_one_that_is_there() {
    let mut notebook = Notebook::new("").unwrap();
    for at in 0..200 {
        let id = notebook.fresh_id();
        assert!(id.len() == 8 && notebook.place(&id).is_none());
        let cell = Cell { id, body: Body::Text { text: String::new() }, extra: vec![] };
        apply(&mut notebook, Edit::Insert { at, cell }).unwrap();
    }
}
