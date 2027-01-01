//! Never read malformed, noncanonical or future records as authority.
//! Never upgrade a pasted, renamed, edited, imported or byte-identical document.
//! Never accept the wrong source, a missing link, contradictory parent, cycle or 33rd ancestor.
//! Never grant shipped privileges to a copy or lose any ancestor of a fork.

use c600_digest::sha256;
use c600_library::SOURCE;
use c600_module::{code::*, fork::*};
use c600_run::provenance::{hex, Author};

fn doc<'a>(record: &'a Origin, bytes: &'a [u8]) -> Document<'a> {
    Document { current: Snapshot { record, bytes }, parents: &[] }
}

fn first() -> (Origin, Vec<u8>) {
    let record = Origin::shipped("words").unwrap();
    doc(&record, SOURCE.as_bytes()).fork_as("first").unwrap()
}

#[test]
fn strict_origin_has_one_encoding() {
    let (record, source) = first();
    let base = hex(&sha256(SOURCE.as_bytes()));
    let parent = format!(r#"{{"module":"words","source":"{base}"}}"#);
    let pin = hex(&sha256(&source));
    let text = format!("{{\"class\":\"forked_built_in\",\"module\":\"first\",\"origin\":{parent},\"parent\":{parent},\"source\":\"{pin}\",\"version\":1}}\n");
    assert_eq!(record.bytes(), text.as_bytes());
    assert_eq!(Origin::read(text.as_bytes()).unwrap(), record);
    let code = |s: String| Origin::read(s.as_bytes()).unwrap_err().code;
    assert_eq!(code(text.replace("\"version\":1", "\"version\":2")), PERSISTENCE_VERSION);
    assert_eq!(code(text.trim_end().into()), NONCANONICAL_VALUE);
    for invalid in [
        text.replace("\"version\":1", "\"version\":1,\"version\":1"),
        text.replace("\"first\"", "\"not legal\""),
        text.replace(&pin, &pin.to_uppercase()),
        text.replace("forked_built_in", "own"),
        text.replace("forked_built_in", "future"),
        text.replace("\"version\":1", "\"unknown\":0,\"version\":1"),
        text.replace(&format!("\"parent\":{parent}"), "\"parent\":null"),
        text.replace(&parent, &parent.replace("words\",", "words\",\"path\":\"x\",")),
        " ".repeat(MAX_RECORD + 1),
    ] {
        assert_eq!(code(invalid), PERSISTENCE_FORMAT);
    }
}

#[test]
fn imported_and_clipboard_text_never_upgrade() {
    let (fork, bytes) = first();
    let same = |how| Origin::new(&bytes, how).unwrap();
    let imported = same(Ingress::Import);
    let unknown = same(Ingress::Clipboard);
    let own = same(Ingress::Local);
    let renamed = String::from_utf8(bytes.clone()).unwrap().replace("first", "renamed");
    for (r, class) in [
        (&imported, Author::Imported),
        (&unknown, Author::Unknown),
        (&own, Author::Own),
        (&fork, Author::ForkedBuiltIn),
    ] {
        assert_eq!(doc(r, &bytes).author(), class);
        assert_eq!(r.revise(&bytes, Ingress::Local).unwrap(), *r);
        assert_eq!(Origin::read(&r.bytes()).unwrap(), *r);
        assert_eq!(doc(&r.revise(&bytes, Ingress::Clipboard).unwrap(), &bytes).author(), Author::Unknown);
        assert_eq!(doc(&r.revise(&bytes, Ingress::Import).unwrap(), &bytes).author(), Author::Imported);
        if class != Author::ForkedBuiltIn {
            let saved = r.revise(renamed.as_bytes(), Ingress::Local).unwrap();
            assert_eq!(doc(&saved, renamed.as_bytes()).author(), class);
            assert!(doc(r, &bytes).fork_as("another").is_err());
        }
    }
    assert!(fork.revise(renamed.as_bytes(), Ingress::Local).is_err());
    let base = Origin::shipped("words").unwrap();
    assert_eq!(doc(&base, SOURCE.as_bytes()).author(), Author::BuiltIn);
    assert_eq!(doc(&base, &bytes).author(), Author::Unknown);
    assert!(base.revise(&bytes, Ingress::Local).is_err());
    let forged = String::from_utf8(own.bytes()).unwrap().replace("own", "built_in");
    assert!(Origin::read(forged.as_bytes()).is_err());
    for id in ["first", "words", "research_search", "a b", "1", "fn", ""] {
        assert!(doc(&fork, &bytes).fork_as(id).is_err());
    }
}

#[test]
fn fork_of_fork_retains_every_parent() {
    let (one, bytes) = first();
    let edit = [bytes.as_slice(), b"# revision\n"].concat();
    let changed = one.revise(&edit, Ingress::Local).unwrap();
    let (two, source) = doc(&changed, &edit).fork_as("second").unwrap();
    assert_eq!(two.parent(), Some(changed.key()));
    assert_eq!(two.origin(), one.origin());
    assert_eq!(source, String::from_utf8(edit.clone()).unwrap().replace("module first", "module second").into_bytes());
    let parents = [Snapshot { record: &changed, bytes: &edit }];
    let child = Document { parents: &parents, ..doc(&two, &source) };
    assert_eq!(child.lineage().unwrap(), ["first", "words"]);
    assert_eq!(child.author(), Author::ForkedBuiltIn);
    assert_eq!(doc(&two, &source).author(), Author::Unknown);
    for wrong in [Snapshot { record: &one, bytes: &bytes }, Snapshot { record: &changed, bytes: &bytes }, child.current]
    {
        assert_eq!(Document { parents: &[wrong], ..child }.author(), Author::Unknown);
    }
}

#[test]
fn contradictory_origin_is_unknown() {
    let (one, bytes) = first();
    let (two, source) = doc(&one, &bytes).fork_as("second").unwrap();
    let text = String::from_utf8(two.bytes()).unwrap();
    let base = hex(&sha256(SOURCE.as_bytes()));
    let wrong = Origin::new(&bytes, Ingress::Local).unwrap();
    let parents = [Snapshot { record: &one, bytes: &bytes }];
    let child = Document { parents: &parents, ..doc(&two, &source) };
    assert_eq!(Document { parents: &[Snapshot { record: &wrong, bytes: &bytes }], ..child }.author(), Author::Unknown);
    for bad in [
        text.replace(&base, &"0".repeat(64)),
        text.replace("words", "research_search"),
        text.replace("words", "unrecognized"),
        text.replace("first", "second"),
        text.replace("words", "quadratic"),
    ] {
        if let Ok(record) = Origin::read(bad.as_bytes()) {
            assert_eq!(Document { parents: &parents, ..doc(&record, &source) }.author(), Author::Unknown);
        }
    }
    let research = Origin::shipped("research_search").unwrap();
    assert_eq!(doc(&research, catalogue()["research_search"].source).fork_as("copy").unwrap_err().code, NOT_GRANTED);
}

#[test]
fn ancestry_includes_the_shipped_parent_and_stops_at_32() {
    let mut chain = vec![first()];
    for n in 2..=33 {
        let snapshots: Vec<_> = chain.iter().rev().map(|(record, bytes)| Snapshot { record, bytes }).collect();
        let child = Document { current: snapshots[0], parents: &snapshots[1..] };
        assert_eq!(child.lineage().unwrap().len(), n - 1);
        let next = child.fork_as(&format!("copy_{n}"));
        if n == 33 {
            assert_eq!(next.unwrap_err().code, NOT_GRANTED);
        } else {
            chain.push(next.unwrap());
        }
    }
}

#[test]
fn a_valid_cycle_of_keys_is_still_unknown() {
    let (one, bytes) = first();
    let (two, source) = doc(&one, &bytes).fork_as("second").unwrap();
    let first_parent = format!("{{\"module\":\"words\",\"source\":\"{}\"}}", hex(&sha256(SOURCE.as_bytes())));
    let back = format!("{{\"module\":\"second\",\"source\":\"{}\"}}", hex(&sha256(&source)));
    let bogus = String::from_utf8(one.bytes())
        .unwrap()
        .replace(&format!("\"parent\":{first_parent}"), &format!("\"parent\":{back}"));
    let cycle = Origin::read(bogus.as_bytes()).unwrap();
    let a = Snapshot { record: &cycle, bytes: &bytes };
    let b = Snapshot { record: &two, bytes: &source };
    assert_eq!(Document { current: a, parents: &[b, a] }.author(), Author::Unknown);
}

#[test]
fn the_disk_reader_cannot_issue_builtin_authority() {
    let trusted = Origin::shipped("words").unwrap();
    assert!(Origin::read(&trusted.bytes()).is_err());
    let copy = Origin::new(SOURCE.as_bytes(), Ingress::Import).unwrap();
    assert_ne!(doc(&copy, SOURCE.as_bytes()).author(), Author::BuiltIn);
}

/// The text of an own module names versions, and its record is the one of that text. A stranger's module stays one, however
/// often it is saved here and under whatever name.
#[test]
fn a_text_that_names_versions_has_a_record_like_every_other() {
    let text = |name: &str, version: &str| {
        let head = format!("edition \"6cs-1\";\nmodule {name} requires [];\nimport c \"cycles@{version}\";\n");
        (head + "export fn go() -> Int effects [] { return c.go(); }\n").into_bytes()
    };
    let own = text("mine", "3");
    for (ingress, class) in
        [(Ingress::Local, Author::Own), (Ingress::Import, Author::Imported), (Ingress::Clipboard, Author::Unknown)]
    {
        let record = Origin::new(&own, ingress).unwrap();
        assert_eq!((doc(&record, &own).author(), record.origin()), (class, None));
        for next in [text("mine", "4"), text("renamed", "3"), text("mine", "no version")] {
            let saved = record.revise(&next, Ingress::Local).unwrap();
            assert_eq!(doc(&saved, &next).author(), class);
            assert!(doc(&record, &next).author() == Author::Unknown, "the record is the one of its own text");
        }
    }
    // The language itself still takes digests alone, and a fork imports nothing by a name.
    let (fork, bytes) = first();
    let mut with_import = bytes.clone();
    let at = String::from_utf8(bytes).unwrap().find(";\n").unwrap() + 2;
    let at = at + String::from_utf8_lossy(&with_import[at..]).find(";\n").unwrap() + 2;
    with_import.splice(at..at, *b"import c \"cycles@3\";\n");
    assert!(fork.revise(&with_import, Ingress::Local).is_err());
}
