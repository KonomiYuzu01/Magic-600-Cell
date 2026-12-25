//! Never offer mixed, research or unverified modules, or hide a read-only source.
//! Never accept a fork missing an export or changing a signature or dependency shape.

use c600_digest::sha256;
use c600_module::{
    code::{CONTRACT_MISMATCH, NOT_GRANTED},
    fork::*,
    HostPolicy,
};

#[test]
fn eligible_catalogue_is_all_in() {
    let rows = catalogue();
    assert_eq!(rows.len(), 40);
    let eligible: Vec<_> = rows.iter().filter(|(_, r)| r.ruling.is_ok()).map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        eligible,
        [
            "completion",
            "guarded_setups",
            "macros",
            "orbits",
            "protection",
            "quadratic",
            "recipes",
            "seeds",
            "trees",
            "word_keys",
            "words"
        ]
    );
    let policy = HostPolicy::v1();
    for (name, row) in rows {
        assert_eq!(row.digest, sha256(row.source));
        let file = c600_syntax::parse(row.source);
        assert_eq!(&file.module.unwrap().name.text, name);
        if let Err(reason) = &row.ruling {
            assert_eq!(reason.code, NOT_GRANTED);
            assert_eq!(&reason.module, name);
        } else {
            for item in file.items {
                if let c600_syntax::ast::Item::Decl(d) = item {
                    assert!(!d.exported || policy.table().admits_function(name, &d.name.text));
                }
            }
        }
    }
}

#[test]
fn mixed_and_research_modules_are_read_only() {
    let rows = catalogue();
    let mixed = rows["linalg"].ruling.as_ref().unwrap_err();
    assert_eq!(mixed.entry.as_deref(), Some("solve_f2"));
    for name in ["research_search", "jumble_checker", "menu_words", "representations", "full_600_cell"] {
        assert!(rows[name].ruling.is_err());
        assert!(!rows[name].source.is_empty());
    }
}

#[test]
fn missing_or_changed_export_refuses_whole_fork() {
    let ok = c600_library::SOURCE.replace("module words", "module my_words");
    compatible("words", ok.as_bytes()).unwrap();
    compatible("words", ok.replace("w:", "item:").replace("(w)", "(item)").replace("(w,", "(item,").as_bytes())
        .unwrap();
    for (before, after) in [
        ("export fn power", "fn power"),
        ("export fn power", "export fn other"),
        ("export fn power", "export view power"),
        ("n: Int", "n: Nat"),
        ("w: Word, n: Int", "n: Int, w: Word"),
        ("-> Word", "-> Text"),
        ("effects []", "effects [view]"),
    ] {
        let problem = compatible("words", ok.replace(before, after).as_bytes()).unwrap_err();
        assert_eq!(problem.code, CONTRACT_MISMATCH);
        assert_eq!(problem.module, "my_words");
        assert_eq!(problem.entry.as_deref(), Some("power"));
    }
    let extra = format!("{ok}\nexport fn extra() -> Int effects [] {{ return 0; }}\n");
    compatible("words", extra.as_bytes()).unwrap();
    let partial =
        c600_library::TREES_SOURCE.replace("module trees", "module copy_trees").replace("export fn dist(", "fn dist(");
    assert_eq!(compatible("trees", partial.as_bytes()).unwrap_err().entry.as_deref(), Some("dist"));
}

#[test]
fn fork_never_takes_a_shipped_name_or_new_dependency() {
    let ok = c600_library::SOURCE.replace("module words", "module my_words");
    let dep = format!("import x \"{}\";\nexport fn", "a".repeat(64));
    let extra = ok.replace("export fn", &dep);
    assert_eq!(compatible("words", extra.as_bytes()).unwrap_err().entry.as_deref(), Some("x"));
    for name in ["words", "quadratic", "research_search", "full_600_cell"] {
        assert_eq!(compatible("words", ok.replace("my_words", name).as_bytes()).unwrap_err().code, NOT_GRANTED);
    }
    assert_eq!(compatible("linalg", ok.as_bytes()).unwrap_err().code, NOT_GRANTED);
}

#[test]
fn all_eleven_copies_keep_the_contract() {
    for (name, row) in catalogue() {
        if row.ruling.is_ok() {
            let fork = std::str::from_utf8(row.source).unwrap().replace(&format!("module {name} "), "module my_copy ");
            compatible(name, fork.as_bytes()).unwrap();
        }
    }
}
