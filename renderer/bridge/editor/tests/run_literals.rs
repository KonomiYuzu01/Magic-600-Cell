//! What a run left and the window copied is the same value where a script has it: for each case of
//! `tools/looklab/tests/run_literals.json` the literal, returned by a script, gives the output and the type that the case names.
//! K2RunLeftTests.cs has the other half: the window makes that literal of that output and type.
//!
//! The runs are the runtime's own process and the frames a fake core's, so nothing here is Windows, input or GPU evidence.

mod driver;

use c600_kernel::json::Value;
use c600_shell_editor::*;
use driver::*;

const CASES: &str = include_str!("../../../../tools/looklab/tests/run_literals.json");

#[test]
fn a_copied_result_is_the_same_value_in_a_script() {
    let cases = parse(CASES);
    let cases = cases.as_array().expect("the cases");
    let mut source = "edition \"6cs-1\";\nmodule copied requires [];\n".to_owned();
    for (n, case) in cases.iter().enumerate() {
        let (ty, literal) = (field(case, "type"), field(case, "literal"));
        source += &format!("\nexport command case_{n}() -> {ty} effects [] {{\n    return {literal};\n}}\n");
    }
    // A type whose values the window copies as the program wrote them.
    source += "\nexport command approximate() -> Approx<P53> effects [] {\n    return ~53\"1.5\";\n}\n";
    let (host, editor) = (Host::open("run-literals"), Editor::new());
    host.text(field(&editor.set_text(&source), "digest"));
    let (code, checked) = editor.check();
    assert_eq!(code, M6E_OK, "{checked}");
    let checked = parse(&checked);
    let (candidate, reference) = (unhex(field(&checked, "candidate")), unhex(field(&checked, "reference")));
    let code = editor.activate("copied", None, candidate, reference);
    let program = editor.ok(code, "activate").get("program").expect("the active program").clone();
    host.ok(host.set_program(&program), "the program");
    let run = |entry: &str| {
        host.ok(host.register("copied", entry, entry, ""), entry);
        let (receipt, _) = host.invoke(&format!("tool.copied.{entry}"));
        assert_eq!(status(&receipt), "running", "{entry}: {}", receipt.canonical());
        let (run, result) = host.ran();
        assert_eq!(field(&run, "status"), "completed", "{entry}: {}", run.canonical());
        result
    };
    for (n, case) in cases.iter().enumerate() {
        let result = run(&format!("case_{n}"));
        assert_eq!(field(&result, "output").trim_end(), field(case, "output"), "{}", field(case, "literal"));
        assert_eq!(field(&result, "type"), field(case, "type"));
    }
    assert_eq!(run("approximate").get("type"), Some(&Value::Null));
    let (_, ends) = host.ends(0, 0);
    let types: Vec<_> = ends.iter().take(cases.len()).map(|end| field(end, "type")).collect();
    assert_eq!(types, cases.iter().map(|case| field(case, "type")).collect::<Vec<_>>(), "the ends name the types too");
}
