//! The editor's services over a stage whose body is GLSL (RPI.68; owner, 31 December 2026).

use c600_editor::{
    complete, definition, diagnose, hover, parse, rename, Document, ModuleContext, OutlineKind, Units, Verdict,
};

const HEAD: &str = "edition \"6cs-1\";\nstage vertex s ops 40 overdraw 1 glsl;\n";
const BODY: &str = "// A map.\nfloat away(float w) { return 2.0 - w; }\n\nvec3 main(vec4 p, float t) {\n    float depth = away(p.w);\n    return p.xyz / depth;\n}\n";

fn open(body: &str) -> Document {
    Document::open(format!("{HEAD}{body}").into_bytes(), Units::Utf8)
}

fn labels(document: &Document, at: usize) -> Vec<String> {
    let found = complete(document, document.digest(), at, &ModuleContext::new()).unwrap();
    found.candidates.into_iter().map(|c| c.label).collect()
}

#[test]
fn a_mistake_is_shown_at_its_place() {
    let context = ModuleContext::new();
    let good = open(BODY);
    let verdict = diagnose(&good, good.digest(), &context).unwrap();
    assert!(verdict.diagnostics.is_empty() && matches!(verdict.verdict, Verdict::Checked(_)), "{verdict:#?}");
    for (from, to, at) in [("away(p.w)", "wave(p.w)", "wave"), ("p.xyz / depth", "p.xy / depth", "p.xy / depth")] {
        let text = BODY.replace(from, to);
        let bad = open(&text);
        let shown = diagnose(&bad, bad.digest(), &context).unwrap().diagnostics;
        assert_eq!(shown.len(), 1, "{shown:#?}");
        let range = shown[0].span.as_ref().unwrap();
        assert_eq!(&format!("{HEAD}{text}")[range.start..range.end], at, "{shown:#?}");
    }
}

#[test]
fn completion_offers_glsl_and_the_names_of_the_text() {
    let document = open(BODY);
    let whole = format!("{HEAD}{BODY}");
    let at = whole.find("away(p.w)").unwrap();
    let found = labels(&document, at);
    for name in ["away", "depth", "p", "t", "smoothstep", "normalize", "exclude", "vec3", "return"] {
        assert!(found.iter().any(|l| l == name), "no `{name}` in {found:?}");
    }
    assert!(!found.iter().any(|l| l.starts_with("approx_") || l == "let" || l == "w"), "{found:?}");
    let part = labels(&document, at + 2);
    assert_eq!(part, ["away"]);
    // Nothing is offered in a comment or behind a dot, and the head is still a 6cs head.
    assert!(labels(&document, whole.find("A map").unwrap() + 1).is_empty());
    assert!(labels(&document, whole.find(".xyz").unwrap() + 1).is_empty());
}

/// While a line is typed the text has a mistake most of the time, and the names of GLSL are what helps then.
#[test]
fn completion_knows_glsl_in_a_text_that_does_not_read_yet() {
    for (from, to, typed, name) in [
        ("away(p.w);", "aw", "= aw", "away"),
        ("away(p.w);", "smoo", "= smoo", "smoothstep"),
        ("p.xyz / depth;", "p.xyz / de", "/ de", "depth"),
        ("    return p.xyz / depth;\n}\n", "    ex", "    ex", "exclude"),
    ] {
        let body = BODY.replacen(from, to, 1);
        let found = labels(&open(&body), HEAD.len() + body.rfind(typed).unwrap() + typed.len());
        assert!(found.iter().any(|l| l == name), "no `{name}` in {found:?}");
        assert!(!found.iter().any(|l| l.starts_with("approx_") || l == "declassified"), "{found:?}");
    }
}

#[test]
fn no_service_falls_at_any_place() {
    let whole = format!("{HEAD}{BODY}");
    let context = ModuleContext::new();
    for cut in [whole.len(), whole.len() - 3, whole.find("depth").unwrap(), whole.find("map").unwrap()] {
        let document = Document::open(whole.as_bytes()[..cut].to_vec(), Units::Utf8);
        let _ = diagnose(&document, document.digest(), &context);
        for at in 0..=cut {
            let _ = complete(&document, document.digest(), at, &context);
            let _ = hover(&document, document.digest(), at, &context);
            let _ = definition(&document, document.digest(), at, &context);
            let _ = rename(&document, document.digest(), at, "other", &context);
        }
    }
}

/// The outline names the functions of the text at their places, and `main` as the one that a stage gives out.
#[test]
fn the_outline_names_the_functions_of_a_stage_in_glsl() {
    let document = open(BODY);
    let whole = format!("{HEAD}{BODY}");
    let outline = parse(&document, "6cs-1").outline;
    let functions: Vec<_> = outline.iter().filter(|item| item.kind == OutlineKind::Fn).collect();
    let seen: Vec<_> = functions
        .iter()
        .map(|item| {
            let (name, range) = (item.name_range.as_ref().unwrap(), &item.range);
            assert!(whole[range.start..range.end].ends_with('}'), "{item:#?}");
            (item.name.as_deref().unwrap(), &whole[name.start..name.end], item.exported)
        })
        .collect();
    assert_eq!(seen, [("away", "away", false), ("main", "main", true)]);
    assert!(outline.iter().any(|item| item.kind == OutlineKind::Comment));
}

/// What must never happen (points 5 and 6): under own-view stage limits, a stage with too few declared `ops` or a
/// stage that imports another stage must be refused by `diagnose` at its place in the text.
#[test]
fn own_view_limits_refuse_too_few_ops_and_imported_stages() {
    let mut weights = std::collections::BTreeMap::new();
    for op in [
        "approx_add",
        "approx_sub",
        "approx_mul",
        "approx_div",
        "approx_neg",
        "approx_abs",
        "approx_less",
        "approx_and",
        "approx_not",
        "display_if",
        "exclude",
        "index",
    ] {
        weights.insert(op.to_owned(), 1);
    }
    let limits = c600_check::StageLimits {
        tier: 1,
        weights,
        max_ops: 256,
        max_overdraw: 108,
        max_loop_count: 8,
        max_loop_depth: 2,
    };
    let too_small = Document::open(
        format!("edition \"6cs-1\";\nstage vertex s ops 1 overdraw 1 glsl;\n{BODY}").into_bytes(),
        Units::Utf8,
    );
    let d = diagnose(&too_small, too_small.digest(), &ModuleContext::new().with_stage_limits(limits.clone())).unwrap();
    assert_eq!(d.verdict, Verdict::Refused, "{d:#?}");
    assert!(d.diagnostics.iter().any(|e| e.code == c600_check::STAGE_RULE_VIOLATION && e.summary.contains("below")));

    let helper = open(BODY);
    let caller = Document::open(
        format!(
            "edition \"6cs-1\";\nstage vertex caller ops 40 overdraw 1;\nimport s \"{}\";\n\n\
             export fn main(x: Approx<P24>, y: Approx<P24>, z: Approx<P24>, w: Approx<P24>, t: Approx<P24>)\n    \
             -> record {{ x: Approx<P24>, y: Approx<P24>, z: Approx<P24> }} effects [] {{\n    \
             return s.main(x, y, z, w, t);\n}}\n",
            helper.digest()
        )
        .into_bytes(),
        Units::Utf8,
    );
    let ctx = ModuleContext::new().with_dependency(helper.bytes().to_vec(), None).with_stage_limits(limits);
    let d = diagnose(&caller, caller.digest(), &ctx).unwrap();
    assert_eq!(d.verdict, Verdict::Refused, "{d:#?}");
    assert!(d.diagnostics.iter().any(|e| e.code == c600_check::STAGE_RULE_VIOLATION && e.summary.contains("import")));
}
