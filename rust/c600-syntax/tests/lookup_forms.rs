//! The forms that the script editor's F1 reference inserts (Q9.4) go through the real front end: every one parses and
//! lowers. What a form leaves to the solver is a gap: only a gap's own name may be unbound, and a reserved word is no
//! name for one. The catalogue is the shell's C# source, read here, so that a form cannot change past this test.

use c600_syntax::{lower, parse, sha256_hex};

const CATALOGUE: &str = "../../renderer/shell/project/Editor/EditorModel.cs";
/// Scripts whose every command the editor library's own tests run at a real host: what a read answers with.
const EXAMPLES: [&str; 2] = [
    "../../renderer/bridge/editor/src/examples/reads_standard.6cs",
    "../../renderer/bridge/editor/src/examples/reads_jumble.6cs",
];
const OTHER: &str = "edition \"6cs-1\";\nmodule other requires [];\n";

fn text(path: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.replace("\r\n", "\n")
}

/// One entry as the source writes it: the helper that makes it, its name and its template with the gaps marked.
struct Entry {
    maker: String,
    name: String,
    template: String,
}

impl Entry {
    fn form(&self) -> String {
        self.template.replace(['«', '»'], "")
    }

    fn gaps(&self) -> Vec<&str> {
        self.template.split('«').skip(1).map(|rest| rest.split_once('»').expect("a gap ends").0).collect()
    }
}

/// A C# string literal at the start of `code`, and what follows it.
fn literal(code: &str) -> (String, &str) {
    let mut chars = code.strip_prefix('"').expect("an entry holds plain string literals only").char_indices();
    let mut out = String::new();
    loop {
        match chars.next().expect("a literal ends").1 {
            '"' => return (out, chars.as_str()),
            '\\' => out.push(match chars.next().expect("an escape has its sign").1 {
                'n' => '\n',
                sign @ ('"' | '\\') => sign,
                other => panic!("the escape \\{other} is not read here"),
            }),
            sign => out.push(sign),
        }
    }
}

/// Every entry of the catalogue. What is not a helper's call with plain literals stops the test: nothing is passed over.
fn entries() -> Vec<Entry> {
    let source = text(CATALOGUE);
    let read = r#"$"read_snapshot<{rt}>(\"{n}\")" : $"read_snapshot<{rt}>(\"{n}\", {arg})""#;
    assert!(source.contains(read), "the helper of the reads composes them in another way than this test does");
    let list =
        source.split_once("IReadOnlyList<RefEntry> All = Array.AsReadOnly(new[]\n    {\n").expect("the catalogue").1;
    let list = list.split_once("\n    });").expect("the catalogue ends").0;
    let code: Vec<&str> = list.lines().filter(|line| !line.trim_start().starts_with("//")).collect();
    let (code, mut found) = (code.join("\n"), Vec::new());
    let mut rest = code.trim_start();
    while !rest.is_empty() {
        let (maker, mut after) = rest.split_once('(').expect("a helper's call");
        let mut fields = Vec::new();
        loop {
            let (field, next) = literal(after);
            fields.push(field);
            match next.strip_prefix(',') {
                Some(next) => after = next.trim_start(),
                None => break rest = next.strip_prefix("),").expect("the call ends").trim_start(),
            }
        }
        let name = fields[0].clone();
        let template = match (maker, fields.len()) {
            ("O" | "S", 3) | ("Rec", 4) => fields[1].clone(),
            ("Ink", 2) => format!("\"{name}\""),
            ("R", 5) if fields[2].is_empty() => format!("read_snapshot<{}>(\"{name}\")", fields[1]),
            ("R", 5) => format!("read_snapshot<{}>(\"{name}\", {})", fields[1], fields[2]),
            _ => panic!("{maker}({name}) is no entry that this test knows"),
        };
        found.push(Entry { maker: maker.to_owned(), name, template });
    }
    found
}

/// A whole file with the form where it belongs, the unbound names as functions and the unknown types as generics.
fn file(entry: &Entry, names: &[String], types: &[String]) -> String {
    let form = entry.form();
    let body = |block: &str| {
        let generics = if types.is_empty() { String::new() } else { format!("<{}>", types.join(", ")) };
        format!("fn around{generics}() -> Nat effects [] {{\n{block}\n}}\n")
    };
    let (edition, module) = ("edition \"6cs-1\";", "module m requires [];");
    let head = format!("{edition}\n{module}\n");
    let mut file = match (entry.maker.as_str(), entry.name.as_str()) {
        ("S", "edition") => format!("{form}\n{module}\n"),
        ("S", "module") => format!("{edition}\n{form}\n"),
        // The shell reads a shipped module's name as its digest.
        ("S", "import") => {
            format!("{head}{}\n", form.replace("\"module\"", &format!("\"{}\"", sha256_hex(OTHER.as_bytes()))))
        }
        ("S", "export command" | "export view" | "export fn" | "fn") => format!("{head}{form}\n"),
        ("S", "let") => format!("{head}{}", body(&format!("{form}\nreturn 0;"))),
        ("S", "return") => format!("{head}{}", body(&form)),
        // An order is written only where a listing names it.
        ("O", "ascending" | "descending") => {
            format!("{head}{}", body(&format!("return elements(set<Nat>(), {form});")))
        }
        _ => format!("{head}{}", body(&format!("return {form};"))),
    };
    for name in names {
        file += &format!("fn {name}() -> Nat effects [] {{\n    return 0;\n}}\n");
    }
    file
}

/// Whether the form parses and lowers once its gaps' names stand for something, or why not.
fn lowers(entry: &Entry) -> Result<(), String> {
    let (gaps, mut names, mut types) = (entry.gaps(), Vec::new(), Vec::new());
    loop {
        let source = file(entry, &names, &types);
        let parsed = parse(source.as_bytes());
        if let Some(first) = parsed.diagnostics.first() {
            return Err(first.message.clone());
        }
        let Err(error) = lower(&[parsed, parse(OTHER.as_bytes())]) else { return Ok(()) };
        let open = |list: &[String], gap: &str, says: String| error.message == says && !list.iter().any(|n| n == gap);
        if let Some(gap) = gaps.iter().find(|gap| open(&names, gap, format!("`{gap}` is not bound"))) {
            names.push(gap.to_string());
        } else if let Some(gap) = gaps.iter().find(|gap| open(&types, gap, format!("unknown type `{gap}`"))) {
            types.push(gap.to_string());
        } else {
            return Err(error.message);
        }
    }
}

#[test]
fn every_form_of_the_lookup_parses_and_lowers() {
    let entries = entries();
    assert!(entries.len() > 100, "only {} entries were read", entries.len());
    let refused: Vec<String> = entries
        .iter()
        .filter_map(|entry| lowers(entry).err().map(|why| format!("{}: {}\n    {why}", entry.name, entry.form())))
        .collect();
    assert!(refused.is_empty(), "{} forms do not compile:\n{}", refused.len(), refused.join("\n"));
}

#[test]
fn every_read_of_the_lookup_is_one_that_the_shipped_examples_run() {
    let examples = EXAMPLES.map(text).concat();
    for entry in entries().iter().filter(|entry| entry.maker == "R") {
        let form = entry.form();
        let (answer, _) = form.split_once(&format!("(\"{}\"", entry.name)).expect("a read names its query");
        let asked = format!("{answer}(\"{}\"", entry.name);
        assert!(examples.contains(&asked), "no shipped example reads this: {asked}");
    }
}
