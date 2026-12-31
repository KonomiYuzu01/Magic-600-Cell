//! A script reads the same in the editor and in the host: its imports by name get the text in use, its pinned ones the
//! shipped text, and the solver's own text and places stay (K2's package C3b).

mod support;

use c600_check::{Grant, PolicyTable};
use c600_digest::sha256;
use c600_library::SOURCE;
use c600_module::code::{DEPENDENCY_MISSING, NOT_GRANTED};
use c600_module::fork::*;
use c600_module::{Candidate, HostPolicy, Identity, Modules, Refusal};
use c600_run::provenance::{hex, Author, Profile};
use support::*;

/// A comment, a text and a call name `words` too, and only the import between them is one.
const TEXT: &str = "edition \"6cs-1\";\nmodule m requires [];\n# import w \"words\";\nimport w # why\n  \"words\";\n\
                    import q \"quadratic\";\n\nexport fn go() -> Word effects [] { return w.power(word[1], 2); }\n\
                    export fn said() -> Text effects [] { return \"words\"; }\n";

fn copy(body: &str) -> Stand {
    let copy = Kept::of_shipped("words", "words_2").unwrap();
    let text = String::from_utf8(copy.line()[0].1.clone()).unwrap();
    let head = &text[..text.find("export").unwrap()];
    Stand { digest: "1".repeat(64), kept: copy.revised(format!("{head}{body}").as_bytes()).unwrap() }
}

fn stands(stand: Result<Stand, String>) -> Stands {
    Stands::from([("words".to_owned(), stand)])
}

fn once() -> Stand {
    copy("export fn power(w: Word, n: Int) -> Word effects [] { return w; }\n")
}

fn check(script: &Script, author: Author, stands: &Stands) -> Result<Candidate, Refusal> {
    let assembled = script.assemble(author, stands, contract(), checker());
    let assembled = assembled.unwrap_or_else(|why| panic!("{why:?}"));
    Modules::new(Identity::full(), contract(), checker(), Grant::none())
        .check_script(&assembled, &[entry("go", author, Profile::Solving)])
}

#[test]
fn a_name_is_read_as_the_text_in_use_and_every_other_byte_stays() {
    let script = Script::read(TEXT.as_bytes()).unwrap();
    let copy = once();
    let used = |stands: &Stands| {
        let (text, used) = script.with(stands);
        (String::from_utf8(text).unwrap(), used.into_iter().map(|one| one.unwrap()).collect::<Vec<_>>())
    };
    let (shipped, first) = used(&Stands::new());
    let quadratic = hex(&catalogue()["quadratic"].digest);
    let as_read = |words: &[u8]| {
        let text = TEXT.replace("  \"words\";", &format!("  \"{}\";", hex(&sha256(words))));
        text.replace("\"quadratic\"", &format!("\"{quadratic}\""))
    };
    assert_eq!(shipped, as_read(SOURCE.as_bytes()));
    assert_eq!((first.len(), first[0].copy.clone(), first[0].pinned), (2, None, false));
    let (own, second) = used(&stands(Ok(copy.clone())));
    assert_eq!(own, as_read(&copy.kept.line()[0].1));
    assert_eq!(second[0].copy, Some(("words_2".to_owned(), copy.digest)));
    assert_eq!((&*second[1].module, second[1].copy.clone()), ("quadratic", None));
    // Both ways between the two texts, letter by letter.
    let names = ["  \"words", "q \"quadratic"]
        .map(|name| (TEXT.find(name).unwrap() + 3, TEXT.find(name).unwrap() + name.len()));
    let in_a_name = |at: usize| names.iter().any(|(start, end)| (*start..*end).contains(&at));
    for (at, letter) in TEXT.char_indices().filter(|(at, _)| !in_a_name(*at)) {
        assert_eq!(shipped[script.place(at, false)..].chars().next(), Some(letter), "{at}");
        assert_eq!(script.place(script.place(at, false), true), at);
    }
    let (name, digest) = (TEXT.find("  \"words").unwrap() + 3, shipped.find("  \"").unwrap() + 3);
    assert_eq!([0, 3, 40, 64].map(|n| script.place(digest + n, true)), [0, 3, 5, 5].map(|n| name + n));
}

#[test]
fn a_pinned_import_is_never_replaced() {
    let pin = hex(&sha256(SOURCE.as_bytes()));
    let text = TEXT.replace("  \"words\"", &format!("  \"{pin}\""));
    let script = Script::read(text.as_bytes()).unwrap();
    let all = [Stands::new(), stands(Ok(once())), stands(Err("it is damaged".to_owned()))];
    let read = all.each_ref().map(|stands| {
        let used = script.with(stands).1.remove(0).unwrap();
        assert_eq!((used.pinned, used.copy, used.text), (true, None, SOURCE.as_bytes().to_vec()));
        check(&script, Author::Own, stands).unwrap()
    });
    assert_eq!(read[0], read[1]);
    assert_eq!(read[0], read[2]);
}

#[test]
fn the_check_covers_the_text_in_use_and_where_it_came_from() {
    let script = Script::read(TEXT.as_bytes()).unwrap();
    let check = |stands: &Stands| check(&script, Author::Own, stands).unwrap();
    let (shipped, own) = (check(&Stands::new()), check(&stands(Ok(once()))));
    assert_ne!(shipped.digest, own.digest);
    assert_eq!(check(&Stands::new()), shipped);
    // The same bytes out of another line are the same program and another check.
    let other = Kept::of_shipped("words", "words_3").unwrap().copy("words_2").unwrap();
    let other = other.revised(&once().kept.line()[0].1).unwrap();
    let other = check(&stands(Ok(Stand { digest: "2".repeat(64), kept: other })));
    assert_eq!(other.digest, own.digest);
    assert_ne!(other.reference, own.reference);
}

#[test]
fn an_import_that_uses_nothing_is_refused_at_its_place() {
    let refused = |name: &str, stands: &Stands| {
        let text = TEXT.replace("  \"words\"", &format!("  \"{name}\""));
        let script = Script::read(text.as_bytes()).unwrap();
        // What the language is given names no text.
        assert!(String::from_utf8(script.with(stands).0).unwrap().contains(&"0".repeat(64)) || name.len() == 64);
        let why = script.assemble(Author::Own, stands, contract(), checker()).err().unwrap();
        assert_eq!(&text[why.at.clone()], format!("\"{name}\""));
        (why.code, why.words)
    };
    let none = Stands::new();
    assert_eq!(refused("word", &none).0, DEPENDENCY_MISSING);
    assert_eq!(refused("linalg", &none).0, NOT_GRANTED);
    assert_eq!(refused(&"a".repeat(64), &none).0, DEPENDENCY_MISSING);
    // By its digest a script imports no module that it may not import by name.
    for (name, row) in catalogue().iter().filter(|(_, row)| row.ruling.is_err()) {
        let (code, words) = refused(&hex(&row.digest), &none);
        assert!(code == NOT_GRANTED && words.starts_with(&format!("a script cannot import {name};")), "{words}");
    }
    let (code, words) = refused("words", &stands(Err("it is damaged".to_owned())));
    assert_eq!(code, NOT_GRANTED);
    assert!(words.contains("it is damaged"), "{words}");
    // A copy with a right that the module has not is no part of a program, whoever says that it is in use.
    let peek = "export fn power(w: Word, n: Int) -> Word effects [] { return w; }\n\
                export fn peek() -> Int effects [snapshot] { return read_snapshot<Int>(\"probe\"); }\n";
    assert_eq!(refused_right(&stands(Ok(copy(peek)))), NOT_GRANTED);
}

fn refused_right(stands: &Stands) -> &'static str {
    let script = Script::read(TEXT.as_bytes()).unwrap();
    script.assemble(Author::Own, stands, contract(), checker()).err().unwrap().code
}

#[test]
fn a_text_without_an_import_and_a_broken_one_are_the_languages() {
    let one = |import: &str| Script::read(format!("edition \"6cs-1\";\nmodule m requires [];\n{import}\n").as_bytes());
    for import in [
        "",
        "# import w \"words\";",
        "import w \"\";",
        "import w \"../words\";",
        "import w \"words",
        "import \"words\";",
    ] {
        assert!(one(import).is_none(), "{import}");
    }
    assert!(Script::read(b"import w \"words\";\r\n").is_none(), "no pinned source");
    assert!(Script::read(b"").is_none());
    assert!(one(&format!("import w \"{}\";", "x".repeat(300))).is_none());
}

#[test]
fn a_module_is_imported_twice_and_a_copy_imports_nothing() {
    let twice = TEXT.replace("quadratic", "words");
    let script = Script::read(twice.as_bytes()).unwrap();
    for stands in [Stands::new(), stands(Ok(once()))] {
        check(&script, Author::Own, &stands).unwrap();
    }
    let why = script.assemble(Author::ForkedBuiltIn, &Stands::new(), contract(), checker()).err().unwrap();
    assert_eq!(why.code, NOT_GRANTED);
    // An author who is not known gets no check, and an imported script keeps its class in it.
    assert_eq!(check(&script, Author::Unknown, &Stands::new()).unwrap_err().code, NOT_GRANTED);
    let classes = [Author::Own, Author::Imported].map(|author| check(&script, author, &Stands::new()).unwrap());
    assert_eq!(classes[0].digest, classes[1].digest);
    assert_ne!(classes[0].reference, classes[1].reference);
}

/// A host that reproduces the verdicts of an older table gives them for a script with imports too.
#[test]
fn a_script_with_imports_is_checked_under_the_hosts_own_table() {
    let text = "edition \"6cs-1\";\nmodule m requires [];\nimport p \"protection\";\n\n\
                export command go() -> Text effects [preview, snapshot] {\n    \
                let n = length(p.position_lock(list<Nat>(1)).labels);\n    \
                return receipt_id(propose(word[1], target(\"operation.preview\")));\n}\n\n\
                export fn said() -> Text effects [] { return \"m\"; }\n";
    let script = Script::read(text.as_bytes()).unwrap();
    let assembled =
        script.assemble(Author::Own, &Stands::new(), contract(), checker()).unwrap_or_else(|why| panic!("{why:?}"));
    let host = |table: PolicyTable| {
        Modules::new(Identity::full(), contract(), checker(), Grant::none())
            .with_policy(Some(HostPolicy::v1().with_table(table)))
    };
    let check = |host: &Modules, function: &str| {
        host.check_script(&assembled, &[entry(function, Author::Own, Profile::Solving)])
    };
    let (before, now) = (host(PolicyTable::v2().unwrap()), host(PolicyTable::v3().unwrap()));
    assert!(check(&now, "go").is_ok());
    assert_eq!(check(&before, "go").unwrap_err().code, NOT_GRANTED);
    // What both admit names the table that admitted it.
    let (old, new) = (check(&before, "said").unwrap(), check(&now, "said").unwrap());
    assert_eq!(old.digest, new.digest);
    assert_ne!(old.reference, new.reference);
}
