//! How deep a text may be nested, and how large the types are that it makes. A text that somebody sent is read and checked
//! before the solver says anything to it, so it must be refused in words: the parser, the lowering and the checker call
//! themselves for each level of it, and the checker writes its types out. What the tests have here is refused. Texts that were
//! written to get round it still can; they stand in `docs/progress/1.0/adr-round/can-wait.md` with the remedy.

use c600_syntax::ast::Item;
use c600_syntax::code::UNEXPECTED_TOKEN;
use c600_syntax::{lower, parse, ParsedFile};

const WORDS: &str = "this is nested more than 48 deep";
const OF_A_TYPE: &str = "this type is nested more than 80 deep";

/// A module with these declarations, and one good declaration after them.
fn module(declarations: &str) -> ParsedFile {
    parse(format!("edition \"6cs-1\";\nmodule deep requires [];\n{declarations}\nfn good() -> Int effects [] {{ return 1; }}\n").as_bytes())
}

fn returns(expression: &str) -> String {
    format!("fn f(x: Int) -> Int effects [] {{ return {expression}; }}")
}

/// The cases below that nest a type and not an expression.
const TYPES: [&str; 5] =
    ["type arguments", "type arguments of calls", "results of functions", "parameters of functions", "record types"];

#[test]
fn a_text_that_is_nested_without_measure_is_refused_in_words() {
    let many = 30_000;
    let (open, close) = (|text: &str| text.repeat(many), |text: &str| text.repeat(many));
    for (case, text) in [
        ("brackets", returns(&format!("{}x{}", open("("), close(")")))),
        ("calls", returns(&format!("{}x{}", open("f("), close(")")))),
        ("calls of calls", returns(&format!("f{}", open("()")))),
        ("fields", returns(&format!("x{}", open(".a")))),
        ("records", returns(&format!("{}x{}", open("record { a = "), close(" }")))),
        ("matches", returns(&format!("{}x{}", open("match x { _ => "), close("; }")))),
        ("matched values", returns(&format!("{}x{}", open("match f("), close(") { _ => x; }")))),
        ("closures", returns(&format!("{}x{}", open("fn(a: Int) -> Int { return "), close("; }")))),
        (
            "bindings in bindings",
            returns(&format!("{}x{}", open("fn(a: Int) -> Int { let b = "), close("; return b; }"))),
        ),
        ("type arguments", format!("fn f(x: {}Int{}) -> Int effects [] {{ return 1; }}", open("List<"), close(">"))),
        ("type arguments of calls", returns(&format!("g<{}Int{}>()", open("List<"), close(">")))),
        (
            "results of functions",
            format!("fn f(x: {}Int{}) -> Int effects [] {{ return 1; }}", open("fn() -> "), close(" effects []")),
        ),
        (
            "parameters of functions",
            format!("fn f(x: {}Int{}) -> Int effects [] {{ return 1; }}", open("fn("), close(") -> Int effects []")),
        ),
        (
            "record types",
            format!("fn f(x: {}Int{}) -> Int effects [] {{ return 1; }}", open("record { a: "), close(" }")),
        ),
    ] {
        let file = module(&text);
        let told: Vec<_> = file.diagnostics.iter().map(|d| (d.code, d.message.as_str())).collect();
        let words = if TYPES.contains(&case) { OF_A_TYPE } else { WORDS };
        assert_eq!(told.first(), Some(&(UNEXPECTED_TOKEN, words)), "{case}");
        assert_eq!(file.diagnostics[0].span.map(|s| s.line), Some(3), "{case}");
        assert!(
            file.items.iter().any(|item| matches!(item, Item::Decl(d) if d.name.text == "good")),
            "{case}: what stands after it is read"
        );
    }
}

/// What stands beside each other is not nested, however much it is.
#[test]
fn a_long_text_is_not_a_deep_one() {
    let arms: String = (1..1000).map(|i| format!("{i} => g(x).a;\n")).collect();
    let file = module(&returns(&format!("match x {{\n{arms}_ => x;\n}}")));
    assert!(file.diagnostics.is_empty(), "{:?}", file.diagnostics.first());
    let arms: String = (1..1000).map(|_| "a.b(1) => x;\n").collect();
    let file = module(&returns(&format!("match x {{\n{arms}_ => x;\n}}")));
    assert!(file.diagnostics.is_empty(), "{:?}", file.diagnostics.first());
    let file = module(&returns(&format!("g({})", vec!["g(x)"; 1000].join(", "))));
    assert!(file.diagnostics.is_empty(), "{:?}", file.diagnostics.first());
}

/// Runs `test` on a small stack in a release build. A build without optimization takes about ten times as much.
fn on_a_small_stack(test: fn()) {
    let stack = if cfg!(debug_assertions) { 32 << 20 } else { 1 << 20 };
    std::thread::Builder::new().stack_size(stack).spawn(test).unwrap().join().unwrap();
}

/// The deepest text that is read goes the whole way.
#[test]
fn the_deepest_text_that_is_read_is_lowered_and_checked() {
    on_a_small_stack(deepest);
}

fn deepest() {
    let lets =
        |from: usize, count: usize| -> String { (from..from + count).map(|i| format!("let a{i} = x; ")).collect() };
    let calls = |levels: usize| format!("{}x{}", "f(".repeat(levels), ")".repeat(levels));
    let lists = |levels: usize| format!("{}Int{}", "List<".repeat(levels), ">".repeat(levels));
    let takes = |levels: usize| format!("fn(a: {}) -> Int {{ return 1; }}", lists(levels));
    let bound = |levels: usize| -> String {
        let opened: String = (0..levels).map(|at| format!("fn(y{at}: Int) -> Int {{ let b{at} = ")).collect();
        format!("{opened}x{}", "; return 1; }".repeat(levels))
    };
    let inner = |count: usize| {
        format!("{} let b = fn(y: Int) -> Int {{ {} return y; }}; return b(x);", lets(0, 200), lets(200, count))
    };
    for (case, text, good) in [
        ("calls", format!("return {};", calls(47)), true),
        ("one call more", format!("return {};", calls(48)), false),
        ("lines", format!("{} return x;", lets(0, 400)), true),
        ("one line more", format!("{} return x;", lets(0, 401)), false),
        ("both", format!("{} return {};", lets(0, 400), calls(47)), true),
        ("lines in lines", inner(200), true),
        ("one of them more", inner(201), false),
        // An answer of the host may have a type of 64 levels, so a text can name one, also where it is nested itself.
        ("a type in calls", format!("return {}k({}){};", "f(".repeat(44), takes(78), ")".repeat(44)), true),
        ("a type with one level more", format!("let a = {}; return x;", takes(80)), false),
        // The value of a line is a level inside it.
        ("calls in a line", format!("let a = {}; return x;", calls(46)), true),
        ("one call more in a line", format!("let a = {}; return x;", calls(47)), false),
        ("lines that bind a closure", format!("let a = {}; return x;", bound(23)), true),
        ("one of these lines more", format!("let a = {}; return x;", bound(24)), false),
    ] {
        let file = module(&format!(
            "fn f(x: Int) -> Int effects [] {{ return x; }}\n\
             fn k(c: fn({}) -> Int effects []) -> Int effects [] {{ return 1; }}\n\
             fn g(x: Int) -> Int effects [] {{ {text} }}",
            lists(78)
        ));
        assert_eq!(file.diagnostics.is_empty(), good, "{case}: {:?}", file.diagnostics.first());
        if good {
            let lowered = lower(std::slice::from_ref(&file)).unwrap_or_else(|e| panic!("{case}: {e:?}"));
            c600_check::check(&lowered.program).unwrap_or_else(|e| panic!("{case}: {e:?}"));
        }
    }
    // The other ways into the depth go as far on the same stack, whatever the checker says of them.
    let (open, close) = (|text: &str| text.repeat(45), |text: &str| text.repeat(45));
    let named = |text: &str| -> String { (0..45).map(|at| text.replace('N', &at.to_string())).collect() };
    for (case, text) in [
        ("records", returns(&format!("{}x{}", open("record { a = "), close(" }")))),
        ("matches", returns(&format!("{}x{}", open("match x { _ => "), close("; }")))),
        ("matched values", returns(&format!("{}x{}", "match g(".repeat(23), ") { _ => x; }".repeat(23)))),
        ("closures", returns(&format!("{}x{}", named("fn(aN: Int) -> Int { return "), close("; }")))),
        ("types", format!("fn f(x: {}Int{}) -> Int effects [] {{ return 1; }}", open("List<"), close(">"))),
        (
            "record types",
            format!("fn f(x: {}Int{}) -> Int effects [] {{ return 1; }}", open("record { a: "), close(" }")),
        ),
    ] {
        let file = module(&format!("fn g(x: Int) -> Int effects [] {{ return x; }}\n{text}"));
        assert!(file.diagnostics.is_empty(), "{case}: {:?}", file.diagnostics.first());
        let lowered = lower(std::slice::from_ref(&file)).unwrap_or_else(|e| panic!("{case}: {e:?}"));
        let _ = c600_check::check(&lowered.program);
    }
}

/// A short text may make a type without measure, since each line can build on the one before it. The checker writes such a type
/// out, so it refuses one that grows too large, in words.
#[test]
fn a_type_that_grows_without_measure_is_refused_in_words() {
    on_a_small_stack(growing);
}

fn growing() {
    let record =
        |levels: usize, inner: &str| format!("{}{inner}{}", "record { a = ".repeat(levels), " }".repeat(levels));
    let lists = format!("{}T{}", "List<".repeat(20), ">".repeat(20));
    let lines = |first: &str, line: &dyn Fn(usize) -> String| -> String {
        let more: String = (1..40).map(|at| format!("let a{at} = {}; ", line(at - 1))).collect();
        format!("let a0 = {first}; {more}return x;")
    };
    for (case, text) in [
        ("deeper records", lines("x", &|at| record(40, &format!("a{at}")))),
        ("twice as many fields", lines("x", &|at| format!("record {{ a = a{at}, b = a{at} }}"))),
        ("deeper lists", lines("w(x)", &|at| format!("w(a{at})"))),
    ] {
        let file = module(&format!(
            "fn w<T>(x: T) -> {lists} effects [] {{ return w(x); }}\nfn g(x: Int) -> Int effects [] {{ {text} }}"
        ));
        assert!(file.diagnostics.is_empty(), "{case}: {:?}", file.diagnostics.first());
        let lowered = lower(std::slice::from_ref(&file)).unwrap_or_else(|e| panic!("{case}: {e:?}"));
        let why = c600_check::check(&lowered.program).err().unwrap_or_else(|| panic!("{case}: passed"));
        assert!(format!("{why:?}").contains("too large a type"), "{case}: {why:?}");
    }
}
