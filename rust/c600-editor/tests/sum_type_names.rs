//! Names in types (read of the IR line): `alias.Name` in a type is a reference to the import alias, so renaming the
//! alias renames it there too and the draft still lowers; a sum type the module declares resolves where a type names
//! it, for hover, definition and rename (T1 draft).

mod support;

use c600_editor::{apply_edits, definition, hover, rename, ModuleContext, NameKind, Resolved, Verdict};
use support::{at, open, text};

/// A dependency `shapes` that exports a sum type.
const SHAPES: &str = "edition \"6cs-draft-1\";\nmodule shapes requires [];\n\n\
export type Shape {\n    dot();\n    line(Nat);\n}\n";

fn importer(digest: &str) -> String {
    format!(
        "edition \"6cs-draft-1\";\nmodule tool requires [];\nimport lib \"{digest}\";\n\n\
export fn size(s: lib.Shape) -> Nat effects [] {{\n    return 0;\n}}\n"
    )
}

#[test]
fn renaming_an_alias_renames_it_in_types() {
    let mut context = ModuleContext::new();
    let shapes = context.add_dependency(SHAPES.as_bytes().to_vec(), None);
    let source = importer(&shapes);
    let doc = open(&source);

    let h = hover(&doc, doc.digest(), at(&source, "lib.Shape", 0, 1), &context).unwrap().unwrap();
    assert_eq!(h.resolved, Resolved::Import { digest: shapes.clone() });
    let h = hover(&doc, doc.digest(), at(&source, "lib.Shape", 0, "lib.".len()), &context).unwrap().unwrap();
    assert_eq!(h.resolved, Resolved::Member { digest: shapes.clone() });

    for position in [at(&source, "import lib", 0, "import ".len()), at(&source, "lib.Shape", 0, 1)] {
        let r = rename(&doc, doc.digest(), position, "geo", &context).unwrap();
        let edited: Vec<&str> = r.edits.iter().map(|e| text(&source, &e.range)).collect();
        assert_eq!(edited, ["lib", "lib"]);
        assert!(matches!(r.verdict, Verdict::Checked(_)), "{:?}", r.diagnostics);
        let renamed = String::from_utf8(apply_edits(&doc, &r.edits).unwrap()).unwrap();
        assert!(renamed.contains("import geo \"") && renamed.contains("fn size(s: geo.Shape)"), "{renamed}");
    }
}

#[test]
fn a_declared_sum_type_resolves_where_a_type_names_it() {
    let source = "edition \"6cs-draft-1\";\nmodule tool requires [];\n\n\
export type Shape {\n    dot();\n    line(Nat);\n}\n\n\
export fn size(s: Shape) -> Nat effects [] {\n    return 0;\n}\n"
        .to_owned();
    let doc = open(&source);
    let context = ModuleContext::new();
    let use_site = at(&source, "s: Shape", 0, "s: ".len());

    let h = hover(&doc, doc.digest(), use_site, &context).unwrap().unwrap();
    assert_eq!(h.resolved, Resolved::Local(NameKind::SumType));
    assert_eq!(h.declared.as_deref(), Some("type Shape"));
    assert_eq!(
        h.definition.as_ref().map(|d| (d.start, text(&source, d))),
        Some((at(&source, "Shape {", 0, 0), "Shape"))
    );
    let defs = definition(&doc, doc.digest(), use_site, &context).unwrap();
    assert_eq!(defs.iter().map(|d| text(&source, d)).collect::<Vec<_>>(), ["Shape"]);

    let r = rename(&doc, doc.digest(), use_site, "Figure", &context).unwrap();
    let starts: Vec<usize> = r.edits.iter().map(|e| e.range.start).collect();
    assert_eq!(starts, [at(&source, "Shape {", 0, 0), use_site]);
    assert!(matches!(r.verdict, Verdict::Checked(_)), "{:?}", r.diagnostics);
    let renamed = String::from_utf8(apply_edits(&doc, &r.edits).unwrap()).unwrap();
    assert!(renamed.contains("type Figure {") && renamed.contains("fn size(s: Figure)"), "{renamed}");
}
