//! The table of overlays that are not used: each with its reason, its place and its message. Every one of them is also set
//! aside byte for byte by a start that goes on without it.

mod common;

use c600_overlay::{Fault, Found, Overlay, Reason, Store, FILE};
use common::{folder, FULL, WITH_TOOL};

/// A field of the whole file, put in the place of `keymap` of an otherwise empty overlay.
fn with(part: &str) -> Vec<u8> {
    format!("{{\n  \"format\": \"magic600-overlay\",\n  \"version\": 1,\n  {part}\n}}\n").into_bytes()
}

fn key(fields: &str) -> Vec<u8> {
    with(&format!("\"keymap\": [{{{fields}}}]"))
}

/// A layout with `docks`, `pair` and `centre`.
fn layout(docks: &str, pair: &str, centre: &str) -> Vec<u8> {
    let arrangement = format!("{{\"docks\": {docks}, \"pair\": {pair}, \"focus\": false, \"centre\": {centre}}}");
    with(&format!("\"layouts\": [{{\"id\": \"mine\", \"name\": \"Mine\", \"arrangement\": {arrangement}}}]"))
}

const DOCKS: &str = r#"{"left": null, "right": null, "bottom": null}"#;
const PAIR: &str = r#"{"arrangement": "side", "ratio": 0.5}"#;
const CENTRE: &str = r#"{"tabs": ["pair"], "active": 0}"#;

/// Every damaged overlay: its name, its bytes, and the fault's reason, its path, the text that
/// stands at its line and column, and words of its message.
fn table() -> Vec<(&'static str, Vec<u8>, Reason, &'static str, &'static str, &'static str)> {
    use Reason::{Damaged, Foreign, Newer};
    let nested = format!("{}{}", "[".repeat(40), "]".repeat(40));
    let deep = Box::leak(format!("tools{}", "[0]".repeat(31)).into_boxed_str());
    let mut cut = FULL.as_bytes().to_vec();
    cut.truncate(FULL.find("\"theme\"").unwrap());
    vec![
        ("an empty file", vec![], Damaged, "", "", "the text ends where a value belongs"),
        ("zero bytes", vec![0; 64], Damaged, "", "\0", "Malformed"),
        ("bytes that are not UTF-8", b"{\n\"format\": \"\xff\"}".to_vec(), Damaged, "", "\u{fffd}", "not UTF-8"),
        ("a byte order mark", b"\xef\xbb\xbf{}".to_vec(), Damaged, "", "\u{feff}", "Malformed"),
        ("a file cut short", cut, Damaged, "", "", "expected a field name"),
        ("text after the end", b"{} {}".to_vec(), Damaged, "", "{}", "text after the end"),
        ("a missing comma", with("\"tools\": [] \"theme\": {}"), Damaged, "", "\"theme\"", "expected `,` or `}`"),
        (
            "a field given twice",
            with("\"tools\": [], \"tools\": []"),
            Damaged,
            "tools",
            "\"tools\": []\n",
            "given twice",
        ),
        ("nesting without end", with(&format!("\"tools\": {nested}")), Damaged, deep, "[[[", "nested too deeply"),
        ("a list", b"[]".to_vec(), Foreign, "", "[]", "expected an object"),
        ("no format", b"{\"version\": 1}".to_vec(), Foreign, "", "{", "the field `format` is missing"),
        (
            "another kind of file",
            b"{\"format\": \"magic600-design-keymap\", \"version\": 1}".to_vec(),
            Foreign,
            "format",
            "\"magic600-design",
            "not a customisation overlay",
        ),
        (
            "a later version",
            b"{\"format\": \"magic600-overlay\", \"version\": 2, \"new\": {}}".to_vec(),
            Newer,
            "version",
            "2,",
            "version 2",
        ),
        (
            "a version of zero",
            b"{\"format\": \"magic600-overlay\", \"version\": 0}".to_vec(),
            Damaged,
            "version",
            "0}",
            "expected a version number from 1",
        ),
        (
            "a version as a text",
            b"{\"format\": \"magic600-overlay\", \"version\": \"1\"}".to_vec(),
            Damaged,
            "version",
            "\"1\"",
            "expected a version number from 1",
        ),
        ("no version", b"{\"format\": \"magic600-overlay\"}".to_vec(), Damaged, "", "{", "`version` is missing"),
        (
            "a previous link that is not a digest",
            with("\"previous\": \"not-a-digest\""),
            Damaged,
            "previous",
            "\"not-a-digest\"",
            "expected a SHA-256 digest",
        ),
        (
            "a previous link of the wrong type",
            with("\"previous\": 7"),
            Damaged,
            "previous",
            "7",
            "expected a SHA-256 digest",
        ),
        ("an unknown part", with("\"scripts\": []"), Damaged, "#3", "[]", "unknown field"),
        ("a part of the wrong type", with("\"keymap\": {}"), Damaged, "keymap", "{}", "expected a list"),
        (
            "a key that is a number",
            key("\"key\": 7, \"context\": \"global\", \"command\": \"\""),
            Damaged,
            "keymap[0].key",
            "7",
            "expected a text",
        ),
        (
            "a binding without its command",
            key("\"key\": \"G\", \"context\": \"global\""),
            Damaged,
            "keymap[0]",
            "{\"key\"",
            "the field `command` is missing",
        ),
        (
            "an unknown context",
            key("\"key\": \"G\", \"context\": \"everywhere\", \"command\": \"\""),
            Damaged,
            "keymap[0].context",
            "\"everywhere\"",
            "expected one of global, global-view, local-view, editor, preview",
        ),
        (
            "an argument without a label",
            key("\"key\": \"G\", \"context\": \"global\", \"command\": \"theme.select\", \"argument\": \"next\""),
            Damaged,
            "keymap[0]",
            "{\"key\"",
            "needs a label",
        ),
        (
            "an argument with a bar",
            key("\"key\": \"G\", \"context\": \"global\", \"command\": \"x\", \"argument\": \"a|b\", \"label\": \"L\""),
            Damaged,
            "keymap[0].argument",
            "\"a|b\"",
            "`|`",
        ),
        (
            "a macro in a binding",
            key("\"key\": \"G\", \"context\": \"global\", \"command\": \"x\", \"script\": \"twist()\""),
            Damaged,
            "keymap[0].#4",
            "\"twist()\"",
            "unknown field",
        ),
        (
            "a layout without the pair",
            layout(DOCKS, PAIR, r#"{"tabs": ["editor"], "active": 0}"#),
            Damaged,
            "layouts[0].arrangement.centre",
            "{\"tabs\": [\"editor\"]",
            "the pair of main views belongs in the centre once",
        ),
        (
            "a layout with the pair behind a tab",
            layout(DOCKS, PAIR, r#"{"tabs": ["editor", "pair"], "active": 0}"#),
            Damaged,
            "layouts[0].arrangement.centre",
            "{\"tabs\": [\"editor\", ",
            "the pair of main views has a tab group of its own",
        ),
        (
            "a pane given twice",
            layout(
                DOCKS,
                PAIR,
                &format!(
                    r#"{{"split": "vertical", "ratio": 0.5, "a": {CENTRE}, "b": {{"tabs": ["x", "x"], "active": 0}}}}"#
                ),
            ),
            Damaged,
            "layouts[0].arrangement.centre.b.tabs[1]",
            "\"x\"], ",
            "given twice",
        ),
        (
            "a tab that is not there",
            layout(DOCKS, PAIR, r#"{"tabs": ["pair"], "active": 1}"#),
            Damaged,
            "layouts[0].arrangement.centre.active",
            "1}",
            "not a tab of its group",
        ),
        (
            "a main view squeezed out",
            layout(DOCKS, r#"{"arrangement": "side", "ratio": 0.01}"#, CENTRE),
            Damaged,
            "layouts[0].arrangement.pair.ratio",
            "0.01",
            "expected a number from 0.2 to 0.8",
        ),
        (
            "a pair in a place that is none",
            layout(DOCKS, r#"{"arrangement": "side", "ratio": 0.5, "place": "nowhere"}"#, CENTRE),
            Damaged,
            "layouts[0].arrangement.pair.place",
            r#""nowhere""#,
            "expected one of main, corner",
        ),
        (
            "a dock that does not exist",
            layout(r#"{"left": null, "right": null, "bottom": null, "top": "x"}"#, PAIR, CENTRE),
            Damaged,
            "layouts[0].arrangement.docks.#4",
            "\"x\"}",
            "unknown field",
        ),
        (
            "two layouts of one name",
            with(&format!(
                r#""layouts": [{0}, {0}]"#,
                format!(
                    r#"{{"id": "a", "name": "A", "arrangement": {{"docks": {DOCKS}, "pair": {PAIR}, "focus": false, "centre": {CENTRE}}}}}"#
                )
            )),
            Damaged,
            "layouts[1].id",
            "\"a\", ",
            "given twice",
        ),
        (
            "a scale that is a text",
            with("\"theme\": {\"scale\": \"big\"}"),
            Damaged,
            "theme.scale",
            "\"big\"",
            "expected a number",
        ),
        (
            "high contrast switched off",
            with("\"theme\": {\"contrast\": \"standard\"}"),
            Damaged,
            "theme.#1",
            "\"standard\"",
            "unknown field",
        ),
        (
            "a colour of two numbers",
            with("\"theme\": {\"colours\": {\"instrument\": {\"state.stale\": [0.5, 0.1]}}}"),
            Damaged,
            "theme.colours.#1.#1",
            "[0.5, 0.1]",
            "expected the three numbers L, C and h",
        ),
        (
            "a colour outside its range",
            with("\"theme\": {\"colours\": {\"instrument\": {\"state.stale\": [0.5, 0.1, 400]}}}"),
            Damaged,
            "theme.colours.#1.#1[2]",
            "400",
            "expected a number from 0 to 360",
        ),
        (
            "a number too large to read",
            with("\"theme\": {\"scale\": 1e999}"),
            Damaged,
            "theme.scale",
            "1e999",
            "not a finite number",
        ),
        (
            "a tool without a digest",
            with("\"tools\": [{\"replaces\": \"residuals\", \"module\": \"mine\", \"digest\": \"abc\"}]"),
            Damaged,
            "tools[0].digest",
            "\"abc\"",
            "expected a SHA-256 digest",
        ),
        (
            "two tools replacing one built-in",
            with(
                "\"tools\": [{\"replaces\": \"residuals\", \"module\": \"a\", \"digest\": \
                 \"0000000000000000000000000000000000000000000000000000000000000000\"}, {\"replaces\": \"residuals\", \
                 \"module\": \"b\", \"digest\": \
                 \"1111111111111111111111111111111111111111111111111111111111111111\"}]",
            ),
            Damaged,
            "tools[1].replaces",
            "\"residuals\"",
            "given twice",
        ),
        (
            "a knob with a control character in its name",
            with("\"theme\": {\"knobs\": {\"atlas\": {\"bad\\nname\": 0.5}}}"),
            Damaged,
            "theme.knobs.#1.#1",
            "0.5",
            "expected one line",
        ),
    ]
}

#[test]
fn every_damaged_overlay_is_refused_with_its_reason_and_its_place() {
    let table = table();
    assert!(table.len() >= 20, "{} rows", table.len());
    let mut wrong = Vec::new();
    for (name, bytes, reason, path, mark, words) in &table {
        match Overlay::parse(bytes) {
            Ok(_) => wrong.push(format!("{name}: accepted")),
            Err(fault) => {
                let text = String::from_utf8_lossy(bytes);
                let line = text.split_inclusive('\n').skip(fault.line - 1).collect::<String>();
                let there: String = line.chars().skip(fault.column - 1).collect();
                let placed = if mark.is_empty() { there.is_empty() } else { there.starts_with(mark) };
                if (fault.reason, fault.path.as_str()) != (*reason, *path) || !placed || !fault.message.contains(words)
                {
                    wrong.push(format!("{name}: {fault:?}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} of {} rows:\n{}", wrong.len(), table.len(), wrong.join("\n"));
}

#[test]
fn every_damaged_overlay_is_set_aside_and_the_program_starts_without_it() {
    for (i, (name, bytes, reason, ..)) in table().into_iter().enumerate() {
        let folder = folder(&format!("aside-{i}"));
        std::fs::write(folder.join(FILE), &bytes).unwrap();
        let store = Store::open(&folder, false);
        let Found::SetAside { fault, name: Some(kept) } = store.found() else { panic!("{name}: {:?}", store.found()) };
        assert_eq!(fault.reason, reason, "{name}");
        assert_eq!(store.overlay(), &Overlay::default(), "{name}");
        assert_eq!(std::fs::read(folder.join(kept)).unwrap(), bytes, "{name}");
        assert!(!folder.join(FILE).exists(), "{name}");
        // Said once: the next start finds no overlay, and nothing to say.
        assert_eq!(Store::open(&folder, false).found(), &Found::None, "{name}");
    }
}

#[test]
fn a_full_overlay_reads_and_writes_back_the_same() {
    let overlay = Overlay::parse(WITH_TOOL.as_bytes()).unwrap();
    assert_eq!((overlay.layouts.len(), overlay.keymap.len(), overlay.tools.len()), (1, 3, 1));
    let text = overlay.text();
    assert_eq!(Overlay::parse(text.as_bytes()).unwrap(), overlay);
    assert_eq!(Overlay::parse(text.as_bytes()).unwrap().text(), text);
    // The four parts may be left out, and an empty overlay is written with all of them.
    assert_eq!(Overlay::parse(&with("\"tools\": []")).unwrap(), Overlay::default());
    for part in ["layouts", "keymap", "theme", "tools"] {
        assert!(Overlay::default().text().contains(&format!("\"{part}\"")), "{part}");
    }
}

#[test]
fn a_fault_names_only_a_place_and_never_unknown_field_text() {
    let name = format!("a\\n{}", "b".repeat(300));
    let fault: Fault = Overlay::parse(&with(&format!("\"{name}\": 1"))).unwrap_err();
    assert_eq!(fault.path, "#3");
    assert_eq!(fault.to_string(), "line 4, column 310, #3: unknown field");
    assert!(!fault.to_string().contains("bbb"));
}

#[test]
fn an_unknown_field_path_is_never_echoed_in_the_fault_or_notice() {
    for secret in ["/private/example.json", "C:\\\\Users\\\\secret\\\\file.json"] {
        let folder = folder("c1-14-no-echo");
        std::fs::write(folder.join(FILE), with(&format!("\"{secret}\": 1"))).unwrap();
        let store = Store::open(&folder, false);
        let line = store.found().line().unwrap();
        assert!(!line.contains("private") && !line.contains("secret"), "notice leaked file text: {line}");
        assert!(!line.contains('/') && !line.contains('\\'), "notice leaked path separator: {line}");
        assert!(line.contains("#3: unknown field"), "notice must still name place: {line}");
    }
}

#[test]
fn c1_21_saves_after_a_damaged_file_keep_the_intact_versions() {
    let folder = folder("c1-21-damaged-history");
    let scaled = |scale| {
        let mut overlay = Overlay::parse(FULL.as_bytes()).unwrap();
        overlay.theme.scale = Some(scale);
        overlay
    };
    let mut store = Store::open(&folder, false);
    let mut kept = Vec::new();
    for scale in [1.25, 1.5] {
        store.commit(store.prepare(scaled(scale)).unwrap()).unwrap();
        let path = folder.join("versions").join(format!("{}.json", store.digest().unwrap()));
        kept.push((path, std::fs::read(folder.join(FILE)).unwrap()));
    }
    std::fs::write(folder.join(FILE), b"{").unwrap();
    let mut store = Store::open(&folder, false);
    for scale in [2.0, 2.5, 3.0] {
        store.commit(store.prepare(scaled(scale)).unwrap()).unwrap();
        for (path, bytes) in &kept {
            assert_eq!(std::fs::read(path).ok().as_ref(), Some(bytes), "after saving {scale}");
        }
    }
}

/// A run that read a damaged file prunes nothing, also when another window sets the file aside or replaces it first.
#[test]
fn c1_21_damage_seen_before_the_lock_still_keeps_every_version() {
    let scaled = |step: u32| {
        let mut overlay = Overlay::parse(FULL.as_bytes()).unwrap();
        overlay.theme.scale = Some(1.0 + f64::from(step) / 100.0);
        overlay
    };
    for replaced in [false, true] {
        let folder = folder(if replaced { "c1-21-replaced" } else { "c1-21-set-aside" });
        let mut store = Store::open(&folder, false);
        store.commit(store.prepare(scaled(1)).unwrap()).unwrap();
        let good = std::fs::read(folder.join(FILE)).unwrap();
        let first = folder.join("versions").join(format!("{}.json", store.digest().unwrap()));
        std::fs::write(folder.join(FILE), b"{").unwrap();
        let mut store = Store::open_with_hook(&folder, false, &mut |step| {
            if matches!(step, c600_overlay::SetAsideStep::TryLock) {
                if replaced {
                    std::fs::write(folder.join(FILE), &good)?;
                } else {
                    std::fs::remove_file(folder.join(FILE))?;
                }
            }
            Ok(())
        });
        for step in 2..70 {
            store.commit(store.prepare(scaled(step)).unwrap()).unwrap();
        }
        assert_eq!(std::fs::read(first).ok(), Some(good), "replaced: {replaced}");
    }
}
