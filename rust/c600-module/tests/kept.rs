//! Must never read a line that is cut, exchanged, out of order or without one of its parents.
//! Must never take the class, the origin or a parent of a copy from its text, nor mix two lines with one text.
//! Must never let a copy read, show, change, prepare or call more than the module whose place it takes.
//! Must never let a copy take the place of a module that the policy keeps, or of one that it was not made from.
//! Must never use an old copy that does not fit the program as it is now, and never lose one that does not.
//! Must never refuse with a code alone.

mod support;

use c600_digest::sha256;
use c600_library::{PROTECTION_SOURCE, SOURCE};
use c600_module::code::{CONTRACT_MISMATCH, DIGEST_MISMATCH, NOT_GRANTED};
use c600_module::fork::*;
use c600_run::provenance::{hex, Author};
use support::*;

const POWER: &str = "export fn power(w: Word, n: Int) -> Word effects [] { return word[2]; }\n";

fn text(module: &str, body: &str) -> String {
    format!("edition \"6cs-1\";\nmodule {module} requires [];\n\n{body}")
}

/// A record and its text, as the archive hands them back.
type Row = (Vec<u8>, Vec<u8>);

fn read(line: &[Row]) -> Result<Kept, Misfit> {
    Kept::read(line.iter().map(|(record, text)| (record.as_slice(), text.as_slice())))
}

/// A copy of the shipped module `target` named `id`, with `source` as its text.
fn copy(target: &str, id: &str, source: &str) -> Row {
    let base = Origin::shipped(target).unwrap();
    let shipped = Snapshot { record: &base, bytes: catalogue()[target].source };
    let (record, _) = Document { current: shipped, parents: &[] }.fork_as(id).unwrap();
    (record.revise(source.as_bytes(), Ingress::Local).unwrap().bytes(), source.as_bytes().to_vec())
}

/// A copy named `id` of the first module of `line`, with its text, before its line.
fn copy_of(line: &[Row], id: &str) -> Vec<Row> {
    let (record, bytes) = read(line).unwrap().with(|doc| doc.fork_as(id)).unwrap();
    [vec![(record.bytes(), bytes)], line.to_vec()].concat()
}

/// The record of a copy as the program wrote it when `target` had another text.
fn before_the_update((record, text): Row, target: &str) -> Row {
    let now = hex(&catalogue()[target].digest);
    let then = hex(&sha256(b"the text that the module had in an earlier version"));
    (String::from_utf8(record).unwrap().replace(&now, &then).into_bytes(), text)
}

fn fits(line: &[Row], target: &str) -> Result<(), Misfit> {
    let kept = read(line)?;
    let name = kept.with(|doc| doc.current.record.key().module.clone());
    kept.fits(&name, target, contract(), checker())
}

#[test]
fn a_cut_exchanged_or_broken_line_is_not_read() {
    let first = vec![copy("words", "first", &text("first", POWER))];
    let second = copy_of(&first, "second");
    let [current, parent] = [second[0].clone(), second[1].clone()];
    assert!(read(&second).is_ok());
    let cut = |row: &Row| (row.0.clone(), row.1[..row.1.len() - 1].to_vec());
    let other = copy("words", "other", &text("other", POWER));
    for (what, line, names) in [
        ("a cut text", vec![cut(&current), parent.clone()], "second"),
        ("a cut parent", vec![current.clone(), cut(&parent)], "second"),
        ("the text of another", vec![(current.0.clone(), parent.1.clone()), parent.clone()], "second"),
        ("a missing parent", vec![current.clone()], "second"),
        ("another parent", vec![current.clone(), other.clone()], "second"),
        ("the wrong order", vec![parent.clone(), current.clone()], "first"),
        ("one too many", vec![current.clone(), parent.clone(), other], "second"),
        ("a cut record", vec![(current.0[..40].to_vec(), current.1.clone()), parent], "record"),
        ("nothing", vec![], "record"),
    ] {
        let misfit = read(&line).err().unwrap_or_else(|| panic!("{what} was read"));
        assert!(misfit.words.contains(names), "{what}: {misfit}");
    }
}

#[test]
fn the_class_and_the_origin_are_the_record_s_and_not_the_text_s() {
    let boast = format!("# class built_in, origin trees\n# {{\"class\":\"built_in\",\"module\":\"trees\"}}\n{POWER}");
    let source = text("mine", &boast);
    let forked = [copy("words", "mine", &source)];
    let kept = read(&forked).unwrap();
    assert_eq!(kept.with(|doc| (doc.author(), doc.lineage().unwrap())), (Author::ForkedBuiltIn, vec!["words".into()]));
    fits(&forked, "words").unwrap();
    // The same bytes, told of as an import, as text from the clipboard or as a new module, take no place.
    for (how, class) in
        [(Ingress::Import, Author::Imported), (Ingress::Clipboard, Author::Unknown), (Ingress::Local, Author::Own)]
    {
        let row = (Origin::new(source.as_bytes(), how).unwrap().bytes(), source.clone().into_bytes());
        assert_eq!(read(std::slice::from_ref(&row)).unwrap().with(|doc| doc.author()), class);
        let misfit = fits(&[row], "words").unwrap_err();
        assert_eq!(misfit.problem.code, NOT_GRANTED);
        assert_eq!(misfit.words, "mine was not made as a copy of words");
    }
}

#[test]
fn a_copy_of_a_copy_keeps_its_line_and_two_lines_stay_apart() {
    // `direct` and `through` have one name and one text, and came by two ways.
    let direct = vec![copy("words", "mine", &text("mine", POWER))];
    let through = copy_of(&[copy("words", "first", &text("first", POWER))], "mine");
    assert_eq!(direct[0].1, through[0].1);
    let lineage = |line: &[Row]| read(line).unwrap().with(|doc| doc.lineage().unwrap());
    assert_eq!(lineage(&direct), ["words"]);
    assert_eq!(lineage(&through), ["first", "words"]);
    assert_eq!(lineage(&copy_of(&through, "third")), ["mine", "first", "words"]);
    // Neither record goes with the line of the other.
    assert!(read(&through[..1]).is_err());
    assert!(read(&[direct[0].clone(), through[1].clone()]).is_err());
    fits(&through, "words").unwrap();
}

#[test]
fn a_copy_gets_no_right_that_the_shipped_module_has_not() {
    let words = |body: &str| fits(&[copy("words", "mine", &text("mine", body))], "words");
    let refused = |body: &str, entry: &str, why: &str| {
        let misfit = words(&format!("{POWER}{body}")).unwrap_err();
        assert_eq!((misfit.problem.code, misfit.problem.entry.as_deref()), (NOT_GRANTED, Some(entry)), "{misfit}");
        assert!(misfit.words.contains(why) && misfit.words.contains("mine"), "{misfit}");
    };
    words(&format!("{POWER}export fn more() -> Int effects [] {{ return 1; }}\n")).unwrap();
    refused("export fn look() -> Int effects [snapshot] { return read_snapshot<Int>(\"probe\"); }\n", "look", "probe");
    refused(
        "export fn ready(t: Target) -> Text effects [preview] { return receipt_id(propose(word[1], t)); }\n",
        "ready",
        "preview",
    );
    // A read behind a function that is not exported, under a declaration that hides it.
    let hidden = "fn peek() -> Int effects [snapshot] { return read_snapshot<Int>(\"probe\"); }\n\
                  export fn power(w: Word, n: Int) -> Word effects [] { return if(exact_less(0, peek()), w, w); }\n";
    assert!(words(hidden).is_err());
    // The header asks for a right, and an import calls another module.
    let asking = text("mine", POWER).replace("requires []", "requires [file]");
    let misfit = fits(&[copy("words", "mine", &asking)], "words").unwrap_err();
    assert_eq!(misfit.words, "mine asks for the right file, which words does not");
    let import = format!("import q \"{}\";\n{POWER}", hex(&catalogue()["quadratic"].digest));
    assert_eq!(words(&import).unwrap_err().problem.entry.as_deref(), Some("q"));

    // A module that reads keeps its own reads and gets no other one.
    let locks = PROTECTION_SOURCE.replace("module protection ", "module mine ");
    let protection = |more: &str| fits(&[copy("protection", "mine", &format!("{locks}\n{more}"))], "protection");
    protection("").unwrap();
    let read = |row: &str| {
        format!(
            "export fn also(slots: List<Nat>) -> List<Nat> effects [snapshot] {{\n    \
             return read_snapshot<List<Nat>>(\"{row}\", slots);\n}}\n"
        )
    };
    protection(&read("labels")).unwrap();
    let misfit = protection(&read("orbits")).unwrap_err();
    assert_eq!(misfit.problem.entry.as_deref(), Some("also"));
    assert!(misfit.words.contains("orbits"), "{misfit}");
}

/// The rule holds at the check of a program that uses the copy too, whatever its caller asked before.
#[test]
fn the_check_of_a_caller_refuses_the_rights_as_well() {
    let root = module("m", &[], &[("p", PROTECTION_SOURCE)], "export fn go() -> Int effects [] { return 0; }\n");
    let own = Origin::new(root.as_bytes(), Ingress::Local).unwrap();
    let managed = [Managed { target: "protection", alias: "p", base: catalogue()["protection"].digest }];
    let run = |more: &str| {
        let locks = PROTECTION_SOURCE.replace("module protection ", "module mine ");
        let kept = read(&[copy("protection", "mine", &format!("{locks}\n{more}"))]).unwrap();
        kept.with(|document| {
            let root = Document { current: Snapshot { record: &own, bytes: root.as_bytes() }, parents: &[] };
            let active = [Active { target: "protection", document }];
            prepare(Request { root, managed: &managed, active: &active }, contract(), checker()).map(|_| ())
        })
    };
    run("").unwrap();
    let more = "export fn also(named: List<Int>) -> List<Nat> effects [snapshot] {\n    \
                return read_snapshot<List<Nat>>(\"orbits\", named);\n}\n";
    let problem = run(more).unwrap_err();
    assert_eq!((problem.code, problem.entry.as_deref()), (NOT_GRANTED, Some("also")));
}

/// Runs `test` on a small stack in a release build. The checker of a shipped module takes more than a test's own thread has in
/// a build without optimization.
fn on_a_small_stack(test: fn()) {
    let stack = if cfg!(debug_assertions) { 16 << 20 } else { 1 << 20 };
    std::thread::Builder::new().stack_size(stack).spawn(test).unwrap().join().unwrap();
}

#[test]
fn a_module_that_the_policy_keeps_is_not_replaced() {
    on_a_small_stack(replaced);
}

fn replaced() {
    let mine = [copy("words", "mine", &text("mine", POWER))];
    for target in ["linalg", "research_search", "jumble_checker", "full_600_cell", "absent", "trees"] {
        let misfit = fits(&mine, target).err().unwrap_or_else(|| panic!("mine took the place of {target}"));
        assert!(misfit.words.contains(target), "{misfit}");
    }
    // Every other one is, by an unchanged copy, and what it gives stays the same.
    for (name, row) in catalogue().iter().filter(|(_, row)| row.ruling.is_ok()) {
        let source = std::str::from_utf8(row.source).unwrap().replace(&format!("module {name} "), "module mine ");
        fits(&[copy(name, "mine", &source)], name).unwrap_or_else(|misfit| panic!("{name}: {misfit}"));
        assert!(exports(name, source.as_bytes()).unwrap().iter().all(|(_, became)| *became == Became::Same));
    }
    // A record that claims such an origin is not read at all.
    let (record, source) = mine[0].clone();
    let base = &catalogue()["linalg"];
    let claim = String::from_utf8(record).unwrap().replace("\"words\"", "\"linalg\"");
    let claim = claim.replace(&hex(&catalogue()["words"].digest), &hex(&base.digest));
    let misfit = read(&[(claim.into_bytes(), source)]).unwrap_err();
    assert_eq!(misfit.words, "mine is not read: the program has no module linalg for a copy");
}

#[test]
fn an_old_copy_is_used_while_it_fits_and_stays_readable_when_it_does_not() {
    let now = [copy("words", "mine", &text("mine", POWER))];
    assert!(!read(&now).unwrap().outdated());
    let old = [before_the_update(now[0].clone(), "words")];
    let kept = read(&old).unwrap();
    assert!(kept.outdated());
    kept.fits("mine", "words", contract(), checker()).unwrap();
    assert_eq!(kept.with(|doc| (doc.author(), doc.lineage().unwrap())), (Author::ForkedBuiltIn, vec!["words".into()]));

    // The shipped module got another form since, so the old copy does not give what it gives.
    for (body, entry) in [
        (POWER.replace("power", "raise"), "power"),
        (POWER.replace("n: Int", "n: Nat"), "power"),
        (POWER.replace("-> Word", "-> Text").replace("word[2]", "\"\""), "power"),
    ] {
        let source = text("mine", &body);
        let old = [before_the_update(copy("words", "mine", &source), "words")];
        let kept = read(&old).unwrap();
        let misfit = kept.fits("mine", "words", contract(), checker()).unwrap_err();
        assert_eq!((misfit.problem.code, misfit.problem.entry.as_deref()), (CONTRACT_MISMATCH, Some(entry)));
        assert!(misfit.words.contains("words") && misfit.words.contains("power"), "{misfit}");
        assert_eq!(kept.with(|doc| (doc.author(), doc.current.bytes.to_vec())), (Author::ForkedBuiltIn, source.into()));
    }

    // A copy of an old copy keeps the old origin.
    let line = copy_of(&old, "later");
    assert_eq!(read(&line).unwrap().with(|doc| doc.lineage().unwrap()), ["mine", "words"]);
    assert!(read(&line).unwrap().outdated());
}

/// The name that the entry and the archive give a copy is the one of its record, or the copy is not used.
#[test]
fn a_copy_under_another_name_than_its_record_s_is_not_used() {
    let kept = read(&[copy("words", "mine", &text("mine", POWER))]).unwrap();
    kept.fits("mine", "words", contract(), checker()).unwrap();
    let misfit = kept.fits("other", "words", contract(), checker()).unwrap_err();
    assert_eq!(misfit.words, "the module that is kept as other is mine by its record");
    assert_eq!(misfit.problem.code, DIGEST_MISMATCH);
}

#[test]
fn a_refusal_names_the_module_and_what_does_not_fit() {
    let words = |line: &[Row], target: &str| fits(line, target).unwrap_err().to_string();
    let mine = |body: &str| [copy("words", "mine", &text("mine", body))];
    let old = "export fn raise(w: Word, n: Int) -> Word effects [] { return w; }\n";
    for (line, target, told) in [
        (mine(old), "words", "words gives power, and mine does not"),
        (
            mine(&POWER.replace("n: Int", "n: Nat")),
            "words",
            "power of mine takes or gives something else than power of words",
        ),
        (mine(POWER), "trees", "mine is a copy of words and not of trees"),
        (mine(POWER), "linalg", "linalg is a module that no copy takes the place of"),
        (mine(POWER), "absent", "the program has no module absent"),
        (
            mine(&format!(
                "{POWER}export fn look() -> Int effects [snapshot] {{ return read_snapshot<Int>(\"probe\"); }}\n"
            )),
            "words",
            "look of mine reads probe, which words does not",
        ),
        (mine(&POWER.replace("word[2]", "n")), "words", "the language check refuses power of mine"),
    ] {
        let misfit = words(&line, target);
        assert!(misfit.starts_with(told), "{misfit}");
    }
}

#[test]
fn the_preview_tells_what_changes_and_who_uses_it() {
    let told = |target: &str, source: &str| -> Vec<(String, Became)> { exports(target, source.as_bytes()).unwrap() };
    let same = SOURCE.replace("module words ", "module mine ").replace("export fn", "# a remark\nexport   fn");
    assert_eq!(told("words", &same), [("power".to_owned(), Became::Same)]);
    let other = text("mine", &format!("{POWER}export fn more() -> Int effects [] {{ return 1; }}\n"));
    assert_eq!(told("words", &other), [("power".to_owned(), Became::Other), ("more".to_owned(), Became::Added)]);
    // Two exports of protection are the same text over a function that is another one now.
    let locks = PROTECTION_SOURCE.replace("module protection ", "module mine ");
    let changed = locks.replace("fn report(", "fn report_as(").replace("report(", "report_as(");
    let changed = changed.replace("fn report_as_as(", "fn report_as(");
    let (_, body) = locks.split_once("fn homes_of(").unwrap();
    let (body, _) = body.split_once("\n}\n").unwrap();
    let slower = locks.replace(body, &body.replacen("{\n", "{\n    let unused = 0;\n", 1));
    let of = |source: &str| -> Vec<String> {
        told("protection", source).into_iter().filter(|(_, b)| *b == Became::Other).map(|(name, _)| name).collect()
    };
    assert!(of(&locks).is_empty());
    assert!(of(&slower).contains(&"block_lock".to_owned()) || of(&slower).contains(&"identity_lock".to_owned()));
    assert!(!of(&slower).contains(&"position_lock".to_owned()));
    assert!(of(&changed).contains(&"net_check".to_owned()));

    let root = module(
        "m",
        &[],
        &[("w", SOURCE), ("fixed", SOURCE)],
        "export fn go() -> Word effects [] { return w.power(fixed.power(word[1], 1), 2); }\n",
    );
    let managed = [Managed { target: "words", alias: "w", base: catalogue()["words"].digest }];
    let of_m = Use { module: "m".into(), alias: "w".into(), exports: vec!["power".into()] };
    assert_eq!(uses("words", root.as_bytes(), &managed).unwrap(), [of_m]);
    assert_eq!(uses("trees", root.as_bytes(), &managed).unwrap(), []);
}

fn rows(kept: &Kept) -> Vec<Row> {
    kept.line().iter().map(|(record, text)| (record.bytes(), text.clone())).collect()
}

#[test]
fn a_new_copy_has_the_shipped_text_under_its_own_name_and_the_whole_line() {
    let first = Kept::of_shipped("words", "words_2").unwrap();
    let shipped = String::from_utf8(catalogue()["words"].source.to_vec()).unwrap();
    let told = String::from_utf8(first.line()[0].1.clone()).unwrap();
    assert!(told.contains("module words_2") && !told.contains("module words "), "{told}");
    assert_eq!(told.lines().count(), shipped.lines().count());
    let second = first.copy("words_3").unwrap();
    assert_eq!(second.with(|doc| doc.lineage().unwrap()), ["words_2", "words"]);
    for kept in [&first, &second] {
        assert_eq!(kept.with(|doc| doc.author()), Author::ForkedBuiltIn);
        // What it hands out is what it reads.
        assert_eq!(rows(&read(&rows(kept)).unwrap()), rows(kept));
        fits(&rows(kept), "words").unwrap();
    }
    // Neither a module that the policy keeps nor a name that is taken.
    for (place, id) in [("linalg", "mine"), ("absent", "mine"), ("words", "trees")] {
        assert!(Kept::of_shipped(place, id).is_err(), "{place} as {id}");
    }
    assert!(second.copy("words_2").is_err() && second.copy("words").is_err());
    // A module that is no copy gets no line by being copied.
    let own = text("mine", POWER);
    let own = (Origin::new(own.as_bytes(), Ingress::Import).unwrap().bytes(), own.into_bytes());
    assert!(read(&[own]).unwrap().copy("other").is_err());
}

#[test]
fn a_changed_text_keeps_the_name_and_the_record_of_its_copy() {
    let first = Kept::of_shipped("words", "words_2").unwrap();
    let next = first.revised(text("words_2", POWER).as_bytes()).unwrap();
    assert_eq!(next.with(|doc| (doc.author(), doc.lineage().unwrap())), (Author::ForkedBuiltIn, vec!["words".into()]));
    assert_eq!(rows(&next), [copy("words", "words_2", &text("words_2", POWER))]);
    // Two copies of one module have the same line, so only the name keeps their texts apart.
    let misfit = first.revised(text("words_3", POWER).as_bytes()).unwrap_err();
    assert!(misfit.words.contains("words_2") && misfit.words.contains("words_3"), "{misfit}");
    let misfit = first.revised(b"module").unwrap_err();
    assert!(misfit.words.contains("the language check refuses words_2"), "{misfit}");
}

#[test]
fn a_line_of_an_earlier_version_is_copied_anew_with_every_text() {
    let mine = text("words_2", POWER);
    let old = [before_the_update(copy("words", "words_2", &mine), "words")];
    let line = copy_of(&old, "words_3");
    let kept = read(&line).unwrap();
    assert!(kept.outdated());
    let now = kept.revised(&line[0].1).unwrap();
    assert!(!now.outdated());
    let made_now = [copy("words", "words_2", &mine)];
    assert_eq!(rows(&now), copy_of(&made_now, "words_3"), "as if every copy was made today");
    assert_eq!(rows(&kept), line, "the one before is as it was");
    let another = kept.copy("words_4").unwrap();
    assert_eq!(rows(&another)[1..], rows(&now));
}

/// A module that the solver wrote from nothing is a line of one, which begins with [`Origin::new`].
#[test]
fn an_own_module_is_kept_as_a_line_of_one() {
    let text = |name: &str| {
        let head =
            format!("edition \"6cs-1\";\nmodule {name} requires [];\nimport c \"cycles@3\";\nimport w \"words\";\n");
        head + "export fn go() -> Int effects [] { return c.go(); }\n"
    };
    for (ingress, class) in
        [(Ingress::Local, Author::Own), (Ingress::Import, Author::Imported), (Ingress::Clipboard, Author::Unknown)]
    {
        let kept = Kept::own(text("mine").as_bytes(), ingress).unwrap();
        let [(record, bytes)] = kept.line() else { panic!("{kept:?}") };
        assert_eq!(*record, Origin::new(text("mine").as_bytes(), ingress).unwrap());
        assert_eq!((kept.with(|doc| doc.author()), &*record.key().module), (class, "mine"));
        assert_eq!(bytes, text("mine").as_bytes());
        // It is read back from its record and text, and says the same of itself.
        let read = Kept::read([(&*record.bytes(), &**bytes)]).unwrap();
        assert_eq!((read.line(), read.outdated()), (kept.line(), false));
        // It takes no module's place and is copied under no other name, whatever its class.
        assert!(kept.fits("mine", "words", contract(), checker()).unwrap_err().words.contains("not made as a copy"));
        assert!(kept.copy("other").is_err());
    }
    let refused = |text: &str| Kept::own(text.as_bytes(), Ingress::Local).unwrap_err().words;
    let taken = "words was not saved: the program has a module of this name itself; give yours another";
    assert_eq!(refused(&text("words")), taken);
    let none = "this text was not saved: line 4: expected a name, found the end of the file";
    assert_eq!(refused("edition \"6cs-1\";\nmodule mine requires [];\nfn\n"), none);
    assert_eq!(refused(&"#".repeat(MAX_SOURCE + 1)), "this text was not saved: a module has at most 256 KiB");
    assert_eq!(
        refused("edition \"6cs-1\";\n"),
        "this text was not saved: line 2: expected `module`, found the end of the file"
    );
    // A record with another text, and one with another class for a shipped name, is not read.
    let kept = Kept::own(text("mine").as_bytes(), Ingress::Import).unwrap();
    let record = kept.line()[0].0.bytes();
    assert!(Kept::read([(&*record, text("mine2").as_bytes())]).is_err());
}

/// Never: a text that somebody sent ends the program because the parser calls itself for each of its parts.
#[test]
fn a_very_deep_text_of_another_author_is_refused_in_words() {
    for (text, words) in [
        (format!("fn f(x: {}", "fn(".repeat(60_000)), "this type is nested more than 80 deep"),
        (format!("fn f(x: {}", "fn() -> ".repeat(30_000)), "this type is nested more than 80 deep"),
        (format!("fn f() -> Int effects [] {{ return {}", "(".repeat(200_000)), "this is nested more than 48 deep"),
    ] {
        let text = format!("edition \"6cs-1\";\nmodule deep requires [];\n{text}");
        let why = Kept::own(text.as_bytes(), Ingress::Import).unwrap_err().words;
        assert_eq!(why, format!("this text was not saved: line 3: {words}"));
    }
}
