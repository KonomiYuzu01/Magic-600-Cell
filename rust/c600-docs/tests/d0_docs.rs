//! D0, LP6 milestone 2: the generated half of the language product's documentation (PHS.34, EV5.2, EV5.3).
//!
//! The generator writes one reference page per shipped `.6cs` module and one page per principle record under
//! `docs/language/`, with an index for each folder. The pages are checked in; this test regenerates them and fails
//! when a committed page differs, is missing or has no source. `C600_DOCS_BLESS=1 cargo test -p c600-docs --test
//! d0_docs` rewrites them. Each check also runs on a planted counterexample, which shows that it can fail.
//!
//! A shipped module is a `.6cs` file under a crate's `src/` in `rust/` (the vendored crates excluded), the same set
//! the product inventory's compiled files hold. Pages are source evidence about the sources they are generated from;
//! nothing here is Windows, DirectX, input, long-session or performance evidence.

mod common;

use std::collections::BTreeMap;
use std::path::Path;

use c600_docs::pages::{self, IndexRow, RecordLinks};
use c600_docs::reference::{self, Links, Status};
use c600_docs::Checked;

/// Where the generated pages go, relative to the repository.
const OUT: &str = "docs/language";
const REFERENCE: &str = "docs/language/reference";
const PRINCIPLES: &str = "docs/language/principles";
/// The product inventory (LP6 K0): its compiled `.6cs` files and the pages must be the same set.
const INVENTORY: &str = "tools/release/language-inventory.json";

/// A shipped module: its name, its repository path and its source bytes.
struct Shipped {
    name: String,
    path: String,
    source: Vec<u8>,
}

fn module_name(source: &[u8]) -> String {
    let file = c600_syntax::parse(source);
    file.module.as_ref().map(|h| h.name.text.clone()).unwrap_or_default()
}

/// Every `.6cs` file under `rust/<crate>/src/`, sorted by path.
fn shipped() -> Vec<Shipped> {
    let root = common::repository();
    let mut out = Vec::new();
    let mut crates: Vec<_> = std::fs::read_dir(root.join("rust")).expect("rust/").flatten().map(|e| e.path()).collect();
    crates.sort();
    for krate in crates {
        if krate.file_name().is_some_and(|n| n == "vendor") || !krate.join("src").is_dir() {
            continue;
        }
        let mut stack = vec![krate.join("src")];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).expect("a source folder").flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|e| e == "6cs") {
                    let source = std::fs::read(&path).expect("a readable source");
                    let rel = path.strip_prefix(&root).expect("inside the repository");
                    let rel = rel.to_string_lossy().replace('\\', "/");
                    out.push(Shipped { name: module_name(&source), path: rel, source });
                }
            }
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

/// The group a module's index row names, from where its source lives.
fn group(m: &Shipped) -> &'static str {
    if m.path.starts_with("rust/c600-library/") && m.name.starts_with("research_") {
        "research library (research profile)"
    } else if m.path.starts_with("rust/c600-library/") {
        "base library"
    } else if m.name == c600_jumble_tool::tool::MODULE {
        "built-in tool: jumbling checker"
    } else if m.path.starts_with("rust/c600-jumble-tool/") {
        "jumbling library"
    } else if m.name == c600_tools::tool::MODULE {
        "built-in tool: 600-cell-Full"
    } else if m.name == c600_repr::tool::MODULE {
        "built-in tool: representations"
    } else {
        "other"
    }
}

/// The relative path from a page in `docs/language/<folder>/` to a repository path.
fn from_page(path: &str) -> String {
    format!("../../../{path}")
}

/// Every generated page, by repository path.
fn generate() -> BTreeMap<String, String> {
    let modules = shipped();
    let subjects = common::subjects();
    let mut pages = BTreeMap::new();

    // The principle records: each subject's record, admitted against its generated facts.
    let mut principle_rows = Vec::new();
    let mut principles: Vec<(String, String, String)> = Vec::new();
    for s in &subjects {
        let path = s.record_path();
        let bytes = common::resolve(&path).unwrap_or_else(|| panic!("{path} exists"));
        let digest = c600_digest::sha256_hex(&bytes);
        let admission = s.admit(&s.record());
        let links = RecordLinks { record: from_page(&path), reference: Some(format!("../reference/{}.md", s.module)) };
        let page = pages::render_record(&bytes, &admission.state, &links).expect("a record page");
        pages.insert(format!("{PRINCIPLES}/{}.md", s.module), page);
        principle_rows.push(IndexRow {
            name: s.module.to_string(),
            page: format!("{}.md", s.module),
            description: format!("{}; {}", s.tool, pages::state_text(&admission.state)),
        });
        principles.push((s.module.to_string(), path, digest));
    }
    let records_on_disk: Vec<String> = std::fs::read_dir(common::repository().join(common::RECORDS))
        .expect("the records folder")
        .flatten()
        .filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_suffix(".json")).map(str::to_string))
        .collect();
    for name in records_on_disk {
        assert!(
            subjects.iter().any(|s| s.module == name),
            "{}/{name}.json is a record of no shipped subject: D0 would not document it",
            common::RECORDS
        );
    }
    let triples: Vec<(&str, &str, &str)> =
        principles.iter().map(|(m, p, d)| (m.as_str(), p.as_str(), d.as_str())).collect();

    // The reference: all shipped modules checked together, imports resolving among them; a module with a principle
    // record is shown with the identity its record is bound to, every other with none recorded.
    let sources: Vec<&[u8]> = modules.iter().map(|m| m.source.as_slice()).collect();
    let all = Checked::new(&sources).unwrap_or_else(|b| panic!("the shipped modules check: {:?}", b.findings));
    let unbound = reference::reference_unbound(&all, &triples, true).expect("the reference");
    let mut rows = Vec::new();
    for m in &modules {
        let subject = subjects.iter().find(|s| s.module == m.name);
        let module = match subject {
            Some(s) => {
                let bound = reference::reference(&s.checked(), std::slice::from_ref(&s.identity), &triples, true)
                    .expect("the subject's reference");
                bound.modules.into_iter().find(|x| x.name == m.name).expect("the subject's module")
            }
            None => unbound.modules.iter().find(|x| x.name == m.name).cloned().expect("every shipped module checks"),
        };
        let links = Links {
            source: Some(from_page(&m.path)),
            principle_page: subject.map(|s| format!("../principles/{}.md", s.module)),
        };
        pages.insert(format!("{REFERENCE}/{}.md", m.name), reference::render_module(&module, &Status::Active, &links));
        let exported = module.entries.iter().filter(|e| e.exported).count();
        rows.push((
            group(m),
            IndexRow {
                name: m.name.clone(),
                page: format!("{}.md", m.name),
                description: format!(
                    "{}; {exported} exported of {} functions{}",
                    group(m),
                    module.entries.len(),
                    if subject.is_some() { "; principle record" } else { "" }
                ),
            },
        ));
    }
    rows.sort_by(|a, b| (a.0, &a.1.name).cmp(&(b.0, &b.1.name)));
    let rows: Vec<IndexRow> = rows.into_iter().map(|(_, r)| r).collect();
    pages.insert(
        format!("{REFERENCE}/README.md"),
        pages::render_index(
            "Module reference",
            &format!(
                "One page per shipped 600 Cell Script module: the {} `.6cs` files under the crates of `rust/`. Each \
                 page is generated from the module's checked metadata (EV5.2): its digests, edition, IR version, \
                 capabilities, and each function's signature, effects, capabilities, grant rows and declaration.",
                modules.len()
            ),
            &rows,
        ),
    );
    pages.insert(
        format!("{PRINCIPLES}/README.md"),
        pages::render_index(
            "Principle records",
            &format!(
                "One page per principle record: the {} shipped subjects, the three built-in tools (PHS.22) and the \
                 base library's modules. Each page shows the record's parts and the state its admission against the \
                 module's current decomposition gives (LB6.1, LB6.2).",
                principle_rows.len()
            ),
            &principle_rows,
        ),
    );
    pages
}

/// What differs between the generated pages and the files under the generated folders: missing, changed and stray
/// pages. A stray page is a Markdown file in a generated folder that the generator does not write.
fn problems(expected: &BTreeMap<String, String>, on_disk: &BTreeMap<String, String>) -> Vec<String> {
    let mut out = Vec::new();
    for (path, text) in expected {
        match on_disk.get(path) {
            None => out.push(format!("{path}: missing")),
            Some(t) if t != text => out.push(format!("{path}: not current")),
            Some(_) => {}
        }
    }
    for path in on_disk.keys().filter(|p| !expected.contains_key(*p)) {
        out.push(format!("{path}: no source generates it"));
    }
    out
}

fn read_generated_folders() -> BTreeMap<String, String> {
    let root = common::repository();
    let mut out = BTreeMap::new();
    for folder in [REFERENCE, PRINCIPLES] {
        let Ok(entries) = std::fs::read_dir(root.join(folder)) else { continue };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.ends_with(".md") {
                out.insert(format!("{folder}/{name}"), std::fs::read_to_string(e.path()).unwrap_or_default());
            }
        }
    }
    out
}

#[test]
fn d0_generated_pages_are_current() {
    // A page that is out of date is compared word by word, which takes more stack in debug than a test's thread has.
    let pages = || {
        let expected = generate();
        if std::env::var_os("C600_DOCS_BLESS").is_some() {
            let root = common::repository();
            for folder in [REFERENCE, PRINCIPLES] {
                if let Ok(entries) = std::fs::read_dir(root.join(folder)) {
                    for e in entries.flatten() {
                        if e.file_name().to_string_lossy().ends_with(".md") {
                            std::fs::remove_file(e.path()).expect("remove a stale page");
                        }
                    }
                }
                std::fs::create_dir_all(root.join(folder)).expect("the folder");
            }
            for (path, text) in &expected {
                std::fs::write(root.join(path), text).expect("write a page");
            }
        }
        let found = problems(&expected, &read_generated_folders());
        assert!(
            found.is_empty(),
            "the generated docs under {OUT}/ are not current; run `C600_DOCS_BLESS=1 cargo test --locked --offline -p \
             c600-docs --test d0_docs` and review the diff:\n{}",
            found.join("\n")
        );
    };
    std::thread::Builder::new().stack_size(8 << 20).spawn(pages).unwrap().join().unwrap();
}

#[test]
fn d0_the_comparison_fails_on_planted_counterexamples() {
    let expected: BTreeMap<String, String> =
        [("a.md".to_string(), "A".to_string()), ("b.md".to_string(), "B".to_string())].into();
    assert!(problems(&expected, &expected.clone()).is_empty());
    let mut changed = expected.clone();
    changed.insert("a.md".into(), "A, edited by hand".into());
    assert_eq!(problems(&expected, &changed), ["a.md: not current"]);
    let mut missing = expected.clone();
    missing.remove("b.md");
    assert_eq!(problems(&expected, &missing), ["b.md: missing"]);
    let mut stray = expected.clone();
    stray.insert("c.md".into(), "C".into());
    assert_eq!(problems(&expected, &stray), ["c.md: no source generates it"]);
}

#[test]
fn d0_every_shipped_module_has_a_page_with_every_function() {
    let pages = generate();
    let modules = shipped();
    assert!(!modules.is_empty());
    let mut names: Vec<&str> = modules.iter().map(|m| m.name.as_str()).collect();
    names.sort();
    let unique = names.len();
    names.dedup();
    assert_eq!(names.len(), unique, "two shipped modules share a name");
    for m in &modules {
        assert!(!m.name.is_empty(), "{} has no module header", m.path);
        assert_eq!(modules_without_page(&pages, std::slice::from_ref(&m.name)), Vec::<String>::new());
        let page = &pages[&format!("{REFERENCE}/{}.md", m.name)];
        let program = c600_library::lower_source(std::str::from_utf8(&m.source).expect("UTF-8"));
        // A module that imports another lowers only beside it; its functions are then read from the check of the
        // whole set, which the page was generated from.
        let program = program.unwrap_or_else(|_| {
            let sources: Vec<&[u8]> = modules.iter().map(|m| m.source.as_slice()).collect();
            Checked::new(&sources).expect("the shipped modules check").lowered.program
        });
        let functions: Vec<String> = program
            .modules
            .iter()
            .find(|x| x.name == m.name)
            .expect("the module")
            .functions
            .iter()
            .map(|f| f.name.clone())
            .collect();
        assert!(!functions.is_empty(), "{}: no function", m.name);
        assert_eq!(missing_entries(page, &functions), Vec::<String>::new(), "{}", m.name);
        assert!(page.contains(&c600_digest::sha256_hex(&m.source)), "{}: the page names other source", m.name);
    }
    // Planted: a module whose page is gone is caught.
    let mut without = pages.clone();
    without.remove(&format!("{REFERENCE}/{}.md", c600_library::MODULE));
    assert_eq!(modules_without_page(&without, &[c600_library::MODULE.to_string()]), [c600_library::MODULE]);
    // Planted: a page without one of its functions is caught.
    let page = &pages[&format!("{REFERENCE}/{}.md", c600_library::MODULE)];
    let planted = page.replace(" power(", " renamed(");
    assert_eq!(missing_entries(&planted, &["power".to_string()]), ["power"]);
}

/// The modules that have no reference page among `pages`.
fn modules_without_page(pages: &BTreeMap<String, String>, modules: &[String]) -> Vec<String> {
    modules.iter().filter(|m| !pages.contains_key(&format!("{REFERENCE}/{m}.md"))).cloned().collect()
}

/// The functions that have no entry heading on `page`.
fn missing_entries(page: &str, functions: &[String]) -> Vec<String> {
    functions
        .iter()
        .filter(|f| !page.lines().any(|l| l.starts_with("## `") && l.contains(&format!(" {f}("))))
        .cloned()
        .collect()
}

#[test]
fn d0_the_product_inventory_and_the_pages_name_the_same_modules() {
    let bytes = common::resolve(INVENTORY).expect("the product inventory (LP6 K0)");
    let doc = c600_docs::json::parse(&bytes).expect("the inventory is JSON");
    let listed: std::collections::BTreeSet<String> = doc
        .get("compiled_files")
        .and_then(|l| l.as_list())
        .expect("compiled_files")
        .iter()
        .filter_map(|f| f.get("path").and_then(|p| p.as_str()))
        .filter(|p| p.ends_with(".6cs") && p.starts_with("rust/"))
        .map(str::to_string)
        .collect();
    let shipped: std::collections::BTreeSet<String> = shipped().into_iter().map(|m| m.path).collect();
    assert_eq!(listed, shipped, "the inventory's compiled .6cs files and D0's shipped modules differ");
    assert!(Path::new(&common::repository().join(REFERENCE)).is_dir());
}
