//! GLSL in a stage module (RPI.68; owner, 31 December 2026): the header, the layout, the places that the editor needs
//! and the refusals, each at its place and in words that say what to write.

use c600_syntax::{format, lexemes, lower, parse, ParsedFile, Span};

const HEAD: &str = "edition \"6cs-1\";\nstage vertex s ops 40 overdraw 1 glsl;\n";

fn text(body: &str) -> String {
    format!("{HEAD}{body}")
}

fn parsed(source: &str) -> ParsedFile {
    let file = parse(source.as_bytes());
    assert!(file.diagnostics.is_empty() && file.holes.is_empty(), "{source}\n{:#?}", file.diagnostics);
    file
}

/// The refusal of a vertex stage with this body, at parsing or at lowering, and the text at its place.
fn refused(body: &str) -> (String, String) {
    refused_in("vertex", body)
}

fn refused_in(kind: &str, body: &str) -> (String, String) {
    let source = text(body).replace("vertex", kind);
    let file = parse(source.as_bytes());
    let (message, span) = match file.diagnostics.first() {
        Some(d) => (d.message.clone(), d.span),
        None => match lower(std::slice::from_ref(&file)) {
            Err(e) => (e.message, e.span),
            Ok(_) => panic!("this is not refused:\n{body}"),
        },
    };
    let span = span.unwrap_or_else(|| panic!("a refusal without a place: {message}"));
    place(&source, span);
    (message, source[span.start..span.end].to_owned())
}

/// A span's line and column are those of its first byte.
fn place(source: &str, span: Span) {
    let before = &source[..span.start];
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().unwrap_or("").chars().count() + 1;
    assert_eq!((span.line, span.column), (line, column), "{:?}", &source[span.start..span.end]);
}

const MAP: &str = "
// A comment with a # in it, and \u{e9}.
const float FAR = 2.0;   /* and
two lines */
float away(float w) { return FAR - w; }

vec3 main(vec4 p, float t) {
    return p.xyz / away(p.w);
}
";

#[test]
fn a_stage_in_glsl_keeps_its_text_and_every_byte_has_its_piece() {
    let source = text(MAP);
    let file = parsed(&source);
    assert!(file.items.is_empty());
    let header = file.module.as_ref().and_then(|m| m.stage.as_ref()).expect("a stage");
    assert_eq!(header.glsl.as_ref().expect("GLSL").text, format!("\n{MAP}"));
    assert_eq!(format(&file).as_deref(), Some(source.as_str()));
    // The head takes its canonical form and the text stays.
    let loose = source.replace("ops 40 overdraw 1 glsl", "ops   040  # a remark\n overdraw 1  glsl").replace("040", "40");
    assert_eq!(format(&parsed(&loose)).as_deref(), Some(source.as_str()));
    let (tokens, trivia) = lexemes(&source);
    let mut spans: Vec<Span> = tokens.iter().map(|t| t.span).chain(trivia.iter().map(|t| t.span)).collect();
    spans.sort_by_key(|s| (s.start, s.end));
    let mut at = 0;
    for span in spans {
        assert_eq!(span.start, at, "a gap or an overlap");
        place(&source, span);
        at = span.end;
    }
    assert_eq!(at, source.len());
}

#[test]
fn only_a_stage_header_that_ends_so_opens_glsl() {
    let kept = "edition \"6cs-1\";\nmodule m requires [];\n\nfn glsl(a: Nat) -> Nat effects [] {\n    return a;\n}\n";
    assert_eq!(format(&parsed(kept)).as_deref(), Some(kept));
    let inputs = "edition \"6cs-1\";\nstage vertex s ops 4 overdraw 1 inputs [a: 4] glsl;\n";
    assert!(parse(inputs.as_bytes()).diagnostics[0].message.contains("takes no `inputs`"));
    // A stage may still be called `glsl`.
    let named = "edition \"6cs-1\";\nstage vertex glsl ops 4 overdraw 1;\n";
    assert_eq!(format(&parsed(named)).as_deref(), Some(named));
}

#[test]
fn each_function_and_operation_has_its_place_in_the_text() {
    let source = text(MAP);
    let lowered = lower(&[parsed(&source)]).unwrap_or_else(|e| panic!("{e}"));
    let map = &lowered.sources[0];
    let shown = |span: Span| {
        place(&source, span);
        &source[span.start..span.end]
    };
    assert_eq!(shown(map.declarations["away"]), "float away(float w) { return FAR - w; }");
    assert!(shown(map.declarations["main"]).starts_with("vec3 main("));
    for (name, paths) in &map.paths {
        assert!(paths.contains_key("root"), "{name}");
        paths.values().for_each(|span| assert!(!shown(*span).is_empty()));
    }
}

#[test]
fn a_refusal_names_the_place_and_what_to_write() {
    let main = |s: &str| format!("vec3 main(vec4 p, float t) {{ {s} return p.xyz; }}");
    for (body, word, at) in [
        (main("float a = 1.0"), "expected `;`", "return"),
        (main("float a = b;"), "there is no `b`", "b"),
        (main("float a = p;"), "`a` is a `float`, and this is a `vec4`", "p"),
        (main("float a = p.xq;"), "no `.xq`", "xq"),
        (main("vec2 a = p.xy + p.xyz;"), "no `vec2 + vec3`", "p.xy + p.xyz"),
        (main("while (true) {}"), "fixed number of rounds", "while"),
        (main("for (float f = 0.0; f < 1.0; f += 0.1) {}"), "for (int i", "float"),
        (main("for (int i = 0; i < 4; ++i) { return p.xyz; }"), "return after it", "return p.xyz"),
        (main("for (int i = 0; i != 5; i += 2) {}"), "does not end", "for (int i = 0; i != 5; i += 2)"),
        (main("int n = 3; n = 4;"), "keeps its value", "n"),
        (main("const float K = 1.0; K = 2.0;"), "is a constant", "K"),
        (main("p.xx = vec2(1.0);"), "names a part twice", "xx"),
        (main("float a[3];"), "no arrays", "["),
        (main("if (p.x) {}"), "a condition is a `bool`", "p.x"),
        (main("float a = texture(p.x);"), "reads no picture", "texture"),
        (main("float a = sin(p.x, 1.0);"), "used as `sin(x)`", "sin(p.x, 1.0)"),
        (main("float a = wave(p.x);"), "no function `wave`", "wave"),
        (main("float a = p[4];"), "parts 0 to 3", "4"),
        (main("exclude(p.x, p.y);"), "fixed number above 0", "p.y"),
        (main("float a = 1.0lf0;"), "is no number", "1.0lf0"),
        // GLSL ES 3.00, 4.1.4: a number ends in one `f` or `F` or in none, and `lf` is of desktop GLSL.
        (main("float a = 1.0ffff;"), "is no number", "1.0ffff"),
        (main("float a = 1.0fF;"), "is no number", "1.0fF"),
        (main("float a = 1.0lf;"), "is no number", "1.0lf"),
        // 5.9: `==` and `!=` compare two values of one type.
        (main("bool b = p == mat2(1.0);"), "there is no `vec4 == mat2`", "p == mat2(1.0)"),
        (main("bool b = mat2(1.0) != p;"), "there is no `mat2 != vec4`", "mat2(1.0) != p"),
        (main("float a = 1e60;"), "larger than", "1e60"),
        (main("float a = float(010);"), "an octal one", "010"),
        (main("float a = float(7 / abs(int(1) - 2 + int(p.x)));"), "use `floor`", "int(p.x)"),
        (main("for (int i = 0; i < 5; i++) { p.x += float(abs(i - 2) / 2); }"), "divide only where", "abs(i - 2) / 2"),
        (main("bool b = p.x > 0.0 && p.y;"), "there is no `bool && float`", "p.x > 0.0 && p.y"),
        (main("bool b = p.x || true;"), "there is no `float || bool`", "p.x || true"),
        (main("float a = 7 / int(p.x);"), "use `floor`", "int(p.x)"),
        (main("p.x = p.x ^^ 2.0;"), "there is no `float ^^ float`", "p.x ^^ 2.0"),
        (main("p = p ^^ p;"), "there is no `vec4 ^^ vec4`", "p ^^ p"),
        (main("p.x += float(7 ^^ 4);"), "there is no `int ^^ int`", "7 ^^ 4"),
        ("#define K 1.0\n".into(), "const float NAME", "#"),
        ("uniform float k;\n".into(), "nothing is declared `in`", "uniform"),
        ("float k;\nvec3 main(vec4 p) { return p.xyz; }".into(), "outside every function", ";"),
        ("float half(float a) { return a; }".into(), "the stage has no `vec3 main", ""),
        ("vec4 main(vec4 p) { return p; }".into(), "returns the place as a `vec3`", "vec4 main(vec4 p) { return p; }"),
        ("vec3 main(vec2 uv) { return vec3(uv, 0.0); }".into(), "`main` does not get `vec2 uv`", "uv"),
        ("vec3 main(vec4 p) { if (p.x > 0.0) return p.xyz; }".into(), "without a `return`", "if (p.x > 0.0)"),
        ("vec3 main(vec4 p) { }".into(), "ends here without a `return`", "}"),
        ("float sin(float a) { return a; }".into(), "function of the language already", "sin"),
        ("/* open\nvec3 main() {}".into(), "`*/` is missing", "/"),
        ("void f() {}".into(), "a function returns a value", "void"),
    ] {
        let (message, place) = refused(&body);
        assert!(message.contains(word), "{body}\n{message}");
        assert_eq!(place, at, "{body}\n{message}");
    }
    let colour = refused_in("fragment", "vec3 main(vec3 p) { exclude(p.x, 0.5); return p; }");
    assert!(colour.0.contains("draws every pixel"), "{}", colour.0);
}

/// Text that nobody writes ends in a refusal, and quickly: deep nesting, long sums and many ways through a function.
#[test]
fn a_text_without_measure_is_refused_and_does_not_fall() {
    let deep = |open: &str, close: &str| {
        format!("vec3 main(vec4 p) {{ return vec3({}p.x{}); }}", open.repeat(20_000), close.repeat(20_000))
    };
    // Every pair of brackets with its own long sum: the operators of a statement count over all of them.
    let nested = |sums: usize, each: usize| {
        let sum = " + t".repeat(each);
        format!(
            "vec3 main(vec4 p, float t) {{ return vec3({}p.x{}); }}",
            "(".repeat(sums),
            format!("{sum})").repeat(sums)
        )
    };
    // The same with parts: each `.xyzw` stands on the one before it, and brackets do not start the count again.
    let parts = |sums: usize, each: usize| {
        let more = ".xyzw".repeat(each);
        format!("vec3 main(vec4 p) {{ return ({}p{}).xyz; }}", "(".repeat(sums), format!("{more})").repeat(sums))
    };
    for body in [
        parts(42, 47),
        parts(6, 47),
        nested(40, 250),
        nested(2, 200),
        deep("(", ")"),
        deep("-", ""),
        deep("sin(", ")"),
        deep("true ? 1.0 : ", ""),
        format!("vec3 main(vec4 p) {{ {} }}", "{".repeat(20_000)),
        format!("vec3 main(vec4 p) {{ {} return p.xyz; }}", "if (p.x > 0.0) ".repeat(20_000)),
        format!("vec3 main(vec4 p) {{ return p.xyz{}; }}", ".xyz".repeat(20_000)),
        format!("vec3 main(vec4 p) {{ return vec3(p.x{}); }}", " + p.y".repeat(20_000)),
        format!("vec3 main(vec4 p) {{ {} return p.xyz; }}", "p = sin(p);".repeat(20_000)),
        format!("vec3 main(vec4 p) {{ {} return p.xyz; }}", "if (p.x > 0.0) return p.xyz; p.x += 1.0;".repeat(200)),
        format!("vec3 main(vec4 p) {{ {} return p.xyz; }}", "if (p.x > p.y) { if (p.z > p.w) return p.xyz; }".repeat(40)),
    ] {
        let (message, _) = refused(&body);
        assert!(!message.is_empty());
    }
    // What is just inside the bound still goes through the whole way.
    let long = format!("vec3 main(vec4 p) {{ {} return p.xyz; }}", "p.x = sin(p.x) + p.y;".repeat(150));
    for body in [long, nested(2, 125), parts(5, 47)] {
        lower(&[parsed(&text(&body))]).unwrap_or_else(|e| panic!("{e}"));
    }
}

/// A stage in GLSL is the same definition as every other stage (RPI.68): another stage imports it and calls its `main`,
/// with one value for each input that `main` names, and nothing else of it.
#[test]
fn a_stage_calls_the_main_of_a_stage_in_glsl() {
    let away = "float away(float w) { return 2.0 - w; }\nvec3 main(vec4 p, float t) { return p.xyz * t / away(p.w); }\n";
    let glsl = parsed(&text(away));
    let digest = glsl.digest.clone().expect("a digest");
    let caller = |call: &str| {
        parsed(&format!(
            "edition \"6cs-1\";\nstage vertex caller ops 40 overdraw 1;\nimport s \"{digest}\";\n\n\
             export fn main(x: Approx<P24>, y: Approx<P24>, z: Approx<P24>, w: Approx<P24>, t: Approx<P24>)\n    \
             -> record {{ x: Approx<P24>, y: Approx<P24>, z: Approx<P24> }} effects [] {{\n    return {call};\n}}\n"
        ))
    };
    let lowered = |call: &str| lower(&[glsl.clone(), caller(call)]).map_err(|e| e.message);
    let program = lowered("s.main(x, y, z, w, t)").expect("the call lowers").program;
    assert_eq!(program.modules.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["s", "caller"]);
    assert_eq!(lowered("s.main(x, y, z, w)").unwrap_err(), "`s.main` takes 5 arguments");
    assert_eq!(lowered("s.away(w)").unwrap_err(), "module `s` does not export `away`");
}
