//! A script reads the same in the editor and in the host: its imports by name get the text in use, its pinned ones the
//! shipped text, and the solver's own text and places stay (K2's package C3b).

mod support;

use std::collections::BTreeSet;

use c600_check::{Grant, PolicyTable};
use c600_digest::sha256;
use c600_library::SOURCE;
use c600_module::code::{DEPENDENCY_MISSING, NOT_GRANTED};
use c600_module::fork::*;
use c600_module::{Candidate, Entry, HostPolicy, Identity, Modules, Refusal};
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

/// The solver's library as the host hands it over: each version under the name that an import has for it.
#[derive(Clone, Default)]
struct Library(Stands);

impl Library {
    /// Saves `text` as the host does: checked with what is there, as the next version of its name.
    fn save(&mut self, text: &str, ingress: Ingress) -> Result<String, String> {
        let kept = Kept::own(text.as_bytes(), ingress).map_err(|why| why.words)?;
        shelve(&kept, &self.0).map_err(|why| why.words)?;
        Ok(self.put(kept))
    }

    fn own(&mut self, text: &str) -> String {
        self.save(text, Ingress::Local).unwrap_or_else(|why| panic!("{text}: {why}"))
    }

    /// The next version of the module, unchecked: what another version of the program may have written.
    fn put(&mut self, kept: Kept) -> String {
        let module = kept.line()[0].0.key().module.clone();
        let of = |name: &String| version(name).filter(|(of, _)| *of == module).map(|(_, number)| number);
        let name = versioned(&module, self.0.keys().filter_map(of).max().unwrap_or(0) + 1);
        let digest = hex(&sha256([name.as_bytes(), &kept.line()[0].1].concat().as_slice()));
        self.0.insert(name.clone(), Ok(Stand { digest, kept }));
        name
    }

    fn lose(&mut self, name: &str, why: &str) {
        self.0.insert(name.to_owned(), Err(why.to_owned()));
    }
}

/// The module `name` whose one function gives what `gives` says, with `imports`, each an alias and what it names.
fn module(name: &str, imports: &[(&str, &str)], gives: &str) -> String {
    let imports: String = imports.iter().map(|(alias, names)| format!("import {alias} \"{names}\";\n")).collect();
    format!(
        "edition \"6cs-1\";\nmodule {name} requires [];\n{imports}\nexport fn go() -> Int effects [] {{\n    return {gives};\n}}\n"
    )
}

fn read(text: &str) -> Script {
    Script::read(text.as_bytes()).unwrap_or_else(|| panic!("{text}"))
}

/// The check of `text`, whose function is `go`, with the versions of `library`.
fn compiled(text: &str, library: &Library) -> Candidate {
    let assembled = read(text).assemble(Author::Own, &library.0, contract(), checker());
    let assembled = assembled.unwrap_or_else(|why| panic!("{text}: {why:?}"));
    let module = text.split_once("module ").unwrap().1.split_once(' ').unwrap().0.to_owned();
    let entry = Entry { module, ..entry("go", Author::Own, Profile::Solving) };
    let set = Modules::new(Identity::full(), contract(), checker(), Grant::none());
    set.check_script(&assembled, &[entry]).unwrap_or_else(|why| panic!("{text}: {why:?}"))
}

/// The one refusal of `text` with the versions of `library`, which stands at the import that names `at`.
fn refusal(text: &str, library: &Library, at: &str) -> (&'static str, String) {
    let why = read(text).assemble(Author::Own, &library.0, contract(), checker()).err().unwrap();
    assert_eq!(&text[why.at.clone()], format!("\"{at}\""), "{}", why.words);
    (why.code, why.words)
}

#[test]
fn an_importer_stays_on_its_version_until_its_text_takes_the_new_one() {
    let mut library = Library::default();
    assert_eq!(library.own(&module("b", &[], "1")), "b@1");
    let a = module("a", &[("c", "b@1")], "c.go()");
    let first = compiled(&a, &library);
    assert!(read(&a).newer(&library.0).is_empty(), "it is on the newest one");
    // A new version changes nothing of the importer, whose bytes are the same and whose offer is an edit of its text.
    assert_eq!(library.own(&module("b", &[], "2")), "b@2");
    assert_eq!(compiled(&a, &library), first);
    let offers = read(&a).newer(&library.0);
    let [offer] = offers.as_slice() else { panic!("{offers:?}") };
    assert_eq!((&*offer.module, offer.from, offer.to, &a[offer.at.clone()], &*offer.text), ("b", 1, 2, "b@1", "b@2"));
    let mut taken = a.clone();
    taken.replace_range(offer.at.clone(), &offer.text);
    assert_eq!(taken, module("a", &[("c", "b@2")], "c.go()"));
    let second = compiled(&taken, &library);
    assert_ne!(second.digest, first.digest);
    assert!(read(&taken).newer(&library.0).is_empty());
    // What runs is the text of the version that the import names.
    let used = |text: &str| read(text).with(&library.0).1.remove(0).unwrap();
    let (old, new) = (used(&a), used(&taken));
    assert_eq!((old.version, new.version, &*old.module), (Some(1), Some(2), "b"));
    assert_eq!([old.text, new.text], ["1", "2"].map(|gives| module("b", &[], gives).into_bytes()));

    // Where a run stops is told by the names that the solver knows, the version included.
    let set = Modules::new(Identity::full(), contract(), checker(), Grant::none());
    let over = module("top", &[("a", "a@1"), ("w", "words")], "a.go()");
    library.own(&taken);
    let assembled = read(&over).assemble(Author::Own, &library.0, contract(), checker()).unwrap();
    let top = Entry { module: "top".into(), ..entry("go", Author::Own, Profile::Solving) };
    let checked = set.check_script(&assembled, &[top]).unwrap();
    set.activate_module("top", None, checked.digest, checked.reference).unwrap();
    let binding = set.bind("top", "go").unwrap();
    let sources = binding.sources();
    let names: BTreeSet<_> = sources.iter().map(|(name, ..)| *name).collect();
    assert_eq!((binding.module(), names), ("top", BTreeSet::from(["a@1", "b@2", "top", "words"])));
    let range = binding.ranges().range("b", "go", "root").unwrap();
    let (_, digest, text) = sources.iter().find(|(name, ..)| *name == "b@2").unwrap();
    assert_eq!((range.digest, &text[range.start..range.end]), (hex(digest), &b"2"[..]));

    // An import of the same module under a second name goes along in one edit, since a program holds one version.
    let both = module("a", &[("c", "b@1"), ("w", "words"), ("d", "b@1")], "exact_add(c.go(), d.go())");
    let offers = read(&both).newer(&library.0);
    assert_eq!(offers.len(), 1);
    let mut taken = both.clone();
    taken.replace_range(offers[0].at.clone(), &offers[0].text);
    assert_eq!(taken, both.replace("b@1", "b@2"));
    // One that is gone or damaged is offered to nobody.
    library.lose("b@3", "its file is damaged");
    assert_eq!(read(&both).newer(&library.0)[0].to, 2);
    assert!(read(&taken).newer(&library.0).is_empty());
}

#[test]
fn a_circle_is_refused_at_the_save_with_its_names_in_order() {
    let mut library = Library::default();
    let mut circle = |text: &str| library.save(text, Ingress::Local);
    circle(&module("a", &[], "1")).unwrap();
    let words = |of: &str| Err(format!("a was not saved: its imports go in a circle: {of}"));
    assert_eq!(circle(&module("a", &[("x", "a@1")], "x.go()")), words("a, a"));
    circle(&module("b", &[("x", "a@1")], "x.go()")).unwrap();
    assert_eq!(circle(&module("a", &[("x", "b@1")], "x.go()")), words("a, b, a"));
    circle(&module("c", &[("x", "b@1")], "x.go()")).unwrap();
    let last = module("a", &[("w", "words"), ("x", "c@1")], "x.go()");
    assert_eq!(circle(&last), words("a, c, b, a"));
    // The same text in the editor has the same words, at the import that leads into the circle.
    assert_eq!(refusal(&last, &library, "c@1").1, "its imports go in a circle: a, c, b, a");
    // A store that somebody changed by hand may hold one, and it ends there as well.
    for (name, of) in [("p", "q@1"), ("q", "r@1"), ("r", "p@1")] {
        library.put(Kept::own(module(name, &[("x", of)], "x.go()").as_bytes(), Ingress::Local).unwrap());
    }
    let why = refusal(&module("m", &[("x", "p@1")], "x.go()"), &library, "p@1").1;
    assert!(why.contains("p, q, r, p"), "{why}");
}

#[test]
fn a_chain_of_32_compiles_and_33_is_over_the_limit() {
    let mut library = Library::default();
    let link = |n: usize| match n {
        1 => module("m1", &[], "1"),
        n => module(&format!("m{n}"), &[("x", &format!("m{}@1", n - 1))], "x.go()"),
    };
    (1..=31).for_each(|n| drop(library.own(&link(n))));
    compiled(&link(32), &library);
    library.own(&link(32));
    let over = "it is over the limit of the import depth: its modules import one another 33 deep, and 32 is the most";
    assert_eq!(library.save(&link(33), Ingress::Local), Err(format!("m33 was not saved: {over}")));
    assert_eq!(refusal(&link(33), &library, "m32@1").1, over);
    // Many ways through few modules are no long chain, and take no long time.
    let mut library = Library::default();
    library.own(&module("d1", &[], "1"));
    for n in 2..=31 {
        let below = format!("d{}@1", n - 1);
        library.own(&module(&format!("d{n}"), &[("x", &below), ("y", &below)], "exact_add(x.go(), y.go())"));
    }
    compiled(&module("top", &[("x", "d31@1")], "x.go()"), &library);
}

#[test]
fn one_program_holds_one_version_of_a_module() {
    let mut library = Library::default();
    library.own(&module("b", &[], "1"));
    library.own(&module("b", &[], "2"));
    library.own(&module("c", &[("x", "b@1")], "x.go()"));
    let two = module("a", &[("x", "b@2"), ("y", "c@1")], "exact_add(x.go(), y.go())");
    let words = "one program holds one version of a module, and this one would hold b@2 and b@1 through c@1";
    assert_eq!(refusal(&two, &library, "c@1").1, words);
    assert_eq!(library.save(&two, Ingress::Local), Err(format!("a was not saved: {words}")));
    compiled(&two.replace("b@2", "b@1"), &library);
}

/// The origin of a whole, at each step of a chain of three: an own text over an own and over a stranger's one.
#[test]
fn a_module_is_only_as_trusted_as_the_least_trusted_one_that_it_uses() {
    let mut library = Library::default();
    let shipped = [("w", "words")];
    library.own(&module("mine", &shipped, "1"));
    library.save(&module("theirs", &shipped, "1"), Ingress::Import).unwrap();
    library.save(&module("nobodys", &shipped, "1"), Ingress::Clipboard).unwrap();
    let whole = |text: &str, author: Author, library: &Library| {
        let assembled = read(text).assemble(author, &library.0, contract(), checker()).unwrap();
        // The check takes the class of the whole, whatever class its caller says.
        let set = Modules::new(Identity::full(), contract(), checker(), Grant::none());
        let top = Entry { module: "top".into(), ..entry("go", author, Profile::Solving) };
        let checked = set.check_script(&assembled, &[top]);
        let ran = checked.map(|checked| {
            set.activate_module("top", None, checked.digest, checked.reference).unwrap();
            set.bind("top", "go").unwrap().approval().entry.author
        });
        (assembled.author, ran.map_err(|why| why.code))
    };
    let of = |name: &str| module("top", &[("w", "words"), ("x", name)], "x.go()");
    for (bottom, class) in [("mine", Author::Own), ("theirs", Author::Imported), ("nobodys", Author::Unknown)] {
        let first = module(&format!("over_{bottom}"), &[("x", &format!("{bottom}@1"))], "x.go()");
        let second = module(&format!("top_{bottom}"), &[("x", &format!("over_{bottom}@1"))], "x.go()");
        let mut library = library.clone();
        for text in [&first, &second] {
            let kept = Kept::own(text.as_bytes(), Ingress::Local).unwrap();
            // Its own record says whose text it is, and what is told of the whole is the least of all.
            assert_eq!(kept.line()[0].0.bytes(), Origin::new(text.as_bytes(), Ingress::Local).unwrap().bytes());
            assert_eq!(shelve(&kept, &library.0).unwrap().author, class, "{text}");
            library.put(kept);
        }
        for name in [bottom.to_owned(), format!("over_{bottom}"), format!("top_{bottom}")] {
            let told = whole(&of(&versioned(&name, 1)), Author::Own, &library);
            assert_eq!(told, (class, if class == Author::Unknown { Err(NOT_GRANTED) } else { Ok(class) }), "{name}");
            // A stranger's script gets nothing better by what it imports.
            let (theirs, _) = whole(&of(&versioned(&name, 1)), Author::Imported, &library);
            assert_eq!(theirs, if class == Author::Unknown { class } else { Author::Imported });
        }
    }
    // Only shipped modules leave a text as it is.
    assert_eq!(whole(&module("top", &shipped, "1"), Author::Own, &library).0, Author::Own);
}

#[test]
fn an_import_brings_no_right_that_the_script_has_not() {
    let head = |name: &str| format!("edition \"6cs-1\";\nmodule {name} requires [];\n");
    let through = |name: &str, of: &str, gives: &str, given: &str| {
        let (head, params) = (head(name), if given.is_empty() { "" } else { "t: Target" });
        format!("{head}import x \"{of}\";\nexport fn go({params}) -> {gives} {{ return x.go({given}); }}\n")
    };
    // What each function is, what it gives, its argument, and whether an own script and an imported one may run it.
    let list = ("listed", "Int effects [snapshot]", "", "read_snapshot<Int>(\"repair_list\")", [false, false]);
    let probe = ("probing", "Int effects [snapshot]", "", "read_snapshot<Int>(\"probe\")", [true, true]);
    let turn = ("turning", "Text effects [preview]", "t", "receipt_id(propose(word[1], t))", [true, false]);
    let rows = [list, probe, turn];
    let does = |(_, gives, given, what, _): (&str, &str, &str, &str, [bool; 2])| {
        let params = if given.is_empty() { "" } else { "t: Target" };
        format!("export fn go({params}) -> {gives} {{ return {what}; }}\n")
    };
    let mut library = Library::default();
    for row in rows {
        library.own(&(head(row.0) + &does(row)));
        library.own(&through(&format!("over_{}", row.0), &format!("{}@1", row.0), row.1, row.2));
    }
    let set = Modules::new(Identity::full(), contract(), checker(), Grant::none());
    let may = |text: &str, author: Author| {
        let assembled = read(text).assemble(author, &library.0, contract(), checker()).unwrap();
        set.check_script(&assembled, &[entry("go", author, Profile::Solving)]).map(|_| ()).map_err(|why| why.code)
    };
    // What a script of the class may not do at its own place, it may not do through one and two modules.
    for row in rows {
        for (author, allowed) in [Author::Own, Author::Imported].into_iter().zip(row.4) {
            let direct = may(&format!("{}import w \"words\";\n{}", head("m"), does(row)), author);
            assert_eq!(direct.is_ok(), allowed, "{author:?} {}: {direct:?}", row.0);
            for of in [format!("{}@1", row.0), format!("over_{}@1", row.0)] {
                assert_eq!(may(&through("m", &of, row.1, row.2), author), direct, "{author:?} {of}");
            }
        }
    }
    // An own script that uses a stranger's module may do no more than the stranger's own script.
    let theirs = through("theirs", "turning@1", turn.1, turn.2);
    library.save(&theirs, Ingress::Import).unwrap();
    let assembled = read(&through("m", "theirs@1", turn.1, turn.2));
    let assembled = assembled.assemble(Author::Own, &library.0, contract(), checker()).unwrap();
    let mine = set.check_script(&assembled, &[entry("go", Author::Own, Profile::Solving)]);
    assert_eq!(mine.unwrap_err().code, NOT_GRANTED);
    // A module that no script may import is not there through an own one either.
    let linalg = module("sly", &[("x", "linalg")], "1");
    let why = library.save(&linalg, Ingress::Local).unwrap_err();
    assert!(why.starts_with("sly was not saved: a script cannot import linalg;"), "{why}");
}

#[test]
fn a_name_without_a_version_and_one_of_nothing_are_refused_in_words() {
    let mut library = Library::default();
    library.own(&module("cycles", &[], "1"));
    library.own(&module("cycles", &[], "2"));
    let told = |library: &Library, names: &str| refusal(&module("m", &[("x", names)], "x.go()"), library, names).1;
    let newest = "cycles is your own module, and its import names the version too: the newest is \"cycles@2\"";
    assert_eq!(told(&library, "cycles"), newest);
    assert_eq!(told(&library, "cycles@3"), "there is no version 3 of your module cycles; the newest is \"cycles@2\"");
    assert_eq!(told(&library, "circles@1"), "you have saved no module circles");
    let shipped = "words is a module of the program, which has no versions: its import is \"words\"";
    assert_eq!(told(&library, "words@1"), shipped);
    let form = "names no version: write the module's name, @ and a number from 1 on, as in \"cycles@3\"";
    let long = format!("{}@1", "x".repeat(300));
    let wrong = [
        "cycles@0",
        "cycles@01",
        "cycles@99999999999",
        "cycles@",
        "cycles@-1",
        "cycles@+1",
        "cycles@1@2",
        "cycles@1 ",
        " cycles@1",
        "my cycles@1",
        "my.cycles@1",
        "@1",
        "@",
        "1cycles@1",
        "cycles@x",
        "cycles@\u{663}",
        "zyklen\u{e4}@1",
        "let@1",
        &long,
    ];
    for names in wrong {
        assert_eq!(told(&library, names), format!("\"{names}\" {form}"));
    }
    // What has no @ and is no name is the language's to refuse, as it was.
    for names in ["my cycles", "my.cycles", ""] {
        assert!(Script::read(module("m", &[("x", names)], "1").as_bytes()).is_none(), "{names}");
    }
    // A module that is damaged or gone is named with its version, and what is there is used.
    library.lose("cycles@1", "modules/ab.txt is damaged");
    assert_eq!(told(&library, "cycles@1"), "cycles@1 cannot be used: modules/ab.txt is damaged");
    assert_eq!(told(&library, "cycles"), newest);
    library.lose("cycles@2", "you removed it");
    assert!(told(&library, "cycles").ends_with("none of its versions can be used"));
}

#[test]
fn a_module_under_a_shipped_name_is_not_saved() {
    let mut library = Library::default();
    for name in ["words", "linalg", "jumble_nu"] {
        let why = library.save(&module(name, &[], "1"), Ingress::Local).unwrap_err();
        assert_eq!(
            why,
            format!("{name} was not saved: the program has a module of this name itself; give yours another")
        );
    }
    // A shipped name wins also over a version that stands there by another way.
    let mut stands = library.0.clone();
    let kept = Kept::own(module("cycles", &[], "1").as_bytes(), Ingress::Local).unwrap();
    stands.insert("words@1".to_owned(), Ok(Stand { digest: "1".repeat(64), kept }));
    let text = module("m", &[("x", "words")], "1");
    assert_eq!(read(&text).with(&stands).1.remove(0).unwrap().text, SOURCE.as_bytes());
    let text = module("m", &[("x", "words@1")], "x.go()");
    assert!(read(&text).with(&stands).1.remove(0).is_err());
}

#[test]
fn a_fault_in_an_imported_module_is_told_with_its_name_version_and_line() {
    let mut library = Library::default();
    let good = module("cycles", &[], "1");
    library.own(&good);
    // Nothing that the language refuses is saved: the line is one of the text that was to be saved.
    let bad = module("cycles", &[("w", "words")], "true");
    let why = library.save(&bad, Ingress::Local).unwrap_err();
    assert!(why.starts_with("cycles was not saved: line 6: "), "{why}");
    assert_eq!(library.0.len(), 1);
    // One that is there all the same, by another version of the program, is told by its name in each importer.
    library.put(Kept::own(bad.as_bytes(), Ingress::Local).unwrap());
    library.put(Kept::own(module("middle", &[("x", "cycles@2")], "x.go()").as_bytes(), Ingress::Local).unwrap());
    for of in ["cycles@2", "middle@1"] {
        let why = library.save(&module("a", &[("x", of)], "x.go()"), Ingress::Local).unwrap_err();
        assert!(why.starts_with("a was not saved: cycles@2, line 6: "), "{why}");
    }
    library.own(&module("a", &[("x", "cycles@1")], "x.go()"));
    // A lowering fault too: a function that the module has not.
    library.put(Kept::own(module("lost", &[("x", "cycles@1")], "x.gone()").as_bytes(), Ingress::Local).unwrap());
    let why = library.save(&module("e", &[("x", "lost@1")], "x.go()"), Ingress::Local).unwrap_err();
    assert!(why.starts_with("e was not saved: lost@1, line 6: "), "{why}");
}

#[test]
fn a_version_that_is_damaged_or_gone_stops_its_importers_and_no_other() {
    let mut library = Library::default();
    library.own(&module("low", &[], "1"));
    library.own(&module("middle", &[("x", "low@1")], "x.go()"));
    library.own(&module("other", &[], "2"));
    library.lose("low@1", "modules/ab.txt is missing");
    let text = module("top", &[("y", "other@1"), ("x", "middle@1")], "x.go()");
    let why = refusal(&text, &library, "middle@1").1;
    assert_eq!(why, "middle@1 cannot be used: low@1 cannot be used: modules/ab.txt is missing");
    compiled(&module("top", &[("y", "other@1")], "y.go()"), &library);
}

#[test]
fn a_copy_that_an_imported_module_uses_is_part_of_the_check() {
    let body = |name: &str| {
        format!(
            "edition \"6cs-1\";\nmodule {name} requires [];\nimport w \"words\";\n\
             export fn go() -> Word effects [] {{ return w.power(word[1], 2); }}\n"
        )
    };
    let mut library = Library::default();
    library.own(&body("low"));
    let top = "edition \"6cs-1\";\nmodule m requires [];\nimport x \"low@1\";\n\
               export fn go() -> Word effects [] { return x.go(); }\n";
    let assembled = |library: &Library| read(top).assemble(Author::Own, &library.0, contract(), checker()).unwrap();
    let shipped = assembled(&library);
    let named = |of: &Assembled| {
        let row = |one: &Used| (one.module.clone(), one.version, one.copy.clone().map(|copy| copy.0), one.pinned);
        of.used.iter().map(row).collect::<Vec<_>>()
    };
    let low = ("low".to_owned(), Some(1), None, true);
    assert_eq!(named(&shipped), [low.clone(), ("words".to_owned(), None, None, false)]);
    assert_eq!(shipped.used[1].through, ["low@1"]);
    // The copy takes the place in the imported module as well, and another text is another program.
    library.0.insert("words".to_owned(), Ok(once()));
    let copied = assembled(&library);
    assert_eq!(named(&copied), [low, ("words".to_owned(), None, Some("words_2".to_owned()), false)]);
    let digest = |of: &Assembled| {
        let set = Modules::new(Identity::full(), contract(), checker(), Grant::none());
        set.check_script(of, &[entry("go", Author::Own, Profile::Solving)]).unwrap().digest
    };
    assert_ne!(digest(&shipped), digest(&copied));
    // One with a right that the module has not stays out there too.
    let peek = "export fn power(w: Word, n: Int) -> Word effects [] { return w; }\n\
                export fn peek() -> Int effects [snapshot] { return read_snapshot<Int>(\"probe\"); }\n";
    library.0.insert("words".to_owned(), Ok(copy(peek)));
    assert_eq!(refusal(top, &library, "low@1").0, NOT_GRANTED);
}

/// The places of the solver's text and of the read one, for names that are longer than a digest too.
#[test]
fn a_place_leads_both_ways_over_a_long_name() {
    let mut library = Library::default();
    let long = "x".repeat(100);
    library.own(&module(&long, &[], "1"));
    library.own(&module("b", &[], "1"));
    let text = module("m", &[("a", &format!("{long}@1")), ("b", "b@1")], "exact_add(a.go(), b.go())");
    let (script, read) = (read(&text), read(&text).with(&library.0).0);
    let read = String::from_utf8(read).unwrap();
    let names = [format!("{long}@1"), "b@1".to_owned()].map(|name| (text.find(&name).unwrap(), name.len()));
    let in_a_name = |at: usize| names.iter().any(|(start, long)| (*start..start + long).contains(&at));
    for (at, letter) in text.char_indices().filter(|(at, _)| !in_a_name(*at)) {
        assert_eq!(read[script.place(at, false)..].chars().next(), Some(letter), "{at}");
        assert_eq!(script.place(script.place(at, false), true), at);
    }
    for at in 0..=read.len() {
        assert!(script.place(at, true) <= text.len());
    }
}

/// What a list for one script leaves out is there by its name, and nothing that the script uses is missing.
#[test]
fn a_script_gets_the_texts_that_it_uses_and_the_names_of_the_others() {
    let mut library = Library(Stands::new());
    library.own(&module("low", &[], "1"));
    library.own(&module("low", &[], "2"));
    library.own(&module("middle", &[("low", "low@1")], "low.go()"));
    library.save(&module("strange", &[], "3"), Ingress::Import).unwrap();
    library.save(&module("over", &[("strange", "strange@1")], "strange.go()"), Ingress::Local).unwrap();
    library.lose("low@3", "it is damaged");
    for number in 1..5 {
        library.lose(&format!("gone@{number}"), "it was removed");
    }
    let text = module("m", &[("middle", "middle@1")], "middle.go()");
    let alone = needed(text.as_bytes(), &library.0);
    // What cannot be used and is not named is no answer to this script, however many there are. That a module has versions and
    // none of them can be used is one.
    let names: Vec<_> = alone.keys().map(|name| &**name).collect();
    assert_eq!(names, ["gone@1", "low@1", "low@2", "middle@1", "over@1", "strange@1"]);
    let gone = Script::read(module("m", &[("gone", "gone")], "gone.go()").as_bytes()).unwrap();
    let words = |stands: &Stands| gone.with(stands).1.remove(0).unwrap_err().words;
    assert!(words(&alone).contains("none of its versions can be used"), "{}", words(&alone));
    assert_eq!(words(&alone), words(&library.0));
    let named = needed(module("m", &[("low", "low@3"), ("gone", "gone@4")], "1").as_bytes(), &library.0);
    assert_eq!(named["low@3"].as_ref().unwrap_err(), "it is damaged");
    assert_eq!(named["gone@4"].as_ref().unwrap_err(), "it was removed");
    let whole: Vec<_> = alone.iter().filter(|(_, stand)| stand.is_ok()).map(|(name, _)| &**name).collect();
    assert_eq!(whole, ["low@1", "middle@1"]);
    let read = |stands: &Stands| Script::read(text.as_bytes()).unwrap().with(stands).0;
    assert_eq!(read(&alone), read(&library.0));
    // Both tell the same of what is newest, and neither offers one that cannot be used.
    let last = |of: &[(&str, u32)]| of.iter().map(|(name, number)| ((*name).to_owned(), *number)).collect();
    assert_eq!(newest(&alone), last(&[("low", 2), ("middle", 1), ("over", 1), ("strange", 1)]));
    assert_eq!(newest(&alone), newest(&library.0));
    let old = Script::read(module("m", &[("low", "low@1")], "low.go()").as_bytes()).unwrap();
    assert_eq!(old.newer(&alone), old.newer(&library.0));
    assert_eq!(old.newer(&alone)[0].to, 2);
    // A list that was made for another text says so.
    let other = Script::read(module("m", &[("low", "low@2")], "low.go()").as_bytes()).unwrap();
    let why = other.with(&alone).1.remove(0).unwrap_err().words;
    assert_eq!(why, format!("low@2 cannot be used: {LEFT_OUT}"));
    let class = classes(&library.0);
    assert_eq!((class["middle@1"].clone(), class["over@1"].clone()), (Ok(Author::Own), Ok(Author::Imported)));
    assert_eq!(class["low@3"], Err("low@3 cannot be used: it is damaged".to_owned()));
}

#[test]
fn a_library_that_cannot_be_read_is_no_empty_one() {
    let stands = Stands::from([(UNREAD.to_owned(), Err("the folder cannot be read".to_owned()))]);
    let text = module("m", &[("low", "low@1"), ("words", "words")], "low.go()");
    let used = Script::read(text.as_bytes()).unwrap().with(&stands).1;
    assert_eq!(used[0].as_ref().unwrap_err().words, "low@1 cannot be used: the folder cannot be read");
    assert!(used[1].is_ok(), "the shipped ones are there");
    assert!(classes(&stands).is_empty() && newest(&stands).is_empty());
}

#[test]
fn a_name_that_is_being_written_is_found_only_in_the_quotes_of_an_import() {
    let head = "edition \"6cs-1\";\nmodule m requires [];\n";
    let at = |line: &str| {
        let source = format!("{head}{}", line.replace('|', ""));
        naming(&source, head.len() + line.find('|').unwrap()).map(|name| source[name].to_owned())
    };
    for (line, name) in [
        ("import c \"|", ""),
        ("import c \"cy|", "cy"),
        ("import c \"|cycles@3\";", "cycles@3"),
        ("import c \"cyc|les@3\";", "cycles@3"),
        ("import c \"cycles@3|\";\nimport w \"words\";", "cycles@3"),
        ("import c # why\n  \"cy|\n\nexport fn go() -> Text effects [] { return \"a\"; }", "cy"),
        ("import a \"words\"; import c \"w|", "w"),
    ] {
        assert_eq!(at(line).as_deref(), Some(name), "{line}");
    }
    for line in [
        "|",
        "import c |\"words\";",
        "import c \"words\"|;",
        "# import c \"wo|",
        "import c # \"wo|",
        "import \"wo|",
        "export fn go() -> Text effects [] { return \"wo|",
        "import c \"wo rds|",
        "import c \"\u{e9}|",
    ] {
        assert_eq!(at(line), None, "{line}");
    }
    assert_eq!((naming("", 0), naming("\u{e9}", 1), naming("a", 9)), (None, None, None));
    assert_eq!(headed(&format!("{head}import c \"cy")).as_deref(), Some("m"));
    assert_eq!((headed(""), headed("edition \"6cs-1\";\nmodule")), (None, None));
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
