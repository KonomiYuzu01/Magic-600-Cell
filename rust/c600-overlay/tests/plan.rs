//! A script's changes as one plan (K2, package C2): carried out in order, checked as a whole, refused whole.

mod common;

use c600_command::customisation::Operation;
use c600_command::keys::{default_specs, BindingSpec, RoutingClass};
use c600_kernel::json::{self, Value};
use c600_overlay::{content, lay, plan, with_parts, Overlay, Plan, Product, LAYOUT_IN_USE};
use common::{FULL, PRODUCT};

/// The product with the router's own keys and the rows that the tests bind, as the host lays it.
fn product() -> Product {
    let mut product = Product::parse(PRODUCT.as_bytes()).unwrap();
    product.router = vec![default_specs(), default_specs()];
    product.commands.extend(
        [("filter.open", "view"), ("keyboard.toggle", "view"), ("tool.mine.studio", "view"), ("grip.next", "view")]
            .map(|(row, kind)| (row.to_owned(), kind.to_owned())),
    );
    product
}

fn planned(current: &Overlay, operations: &[Operation]) -> Result<Plan, String> {
    plan(&product(), current, "solve", operations, &"5".repeat(64))
}

fn from_empty(operations: &[Operation]) -> Result<Plan, String> {
    planned(&Overlay::default(), operations)
}

fn bind(context: &str, chord: &str, target: &str) -> Operation {
    Operation::Bind { context: context.into(), chord: chord.into(), target: target.into() }
}

fn unbind(context: &str, chord: &str) -> Operation {
    Operation::Unbind { context: context.into(), chord: chord.into() }
}

fn density(preset: &str) -> Operation {
    Operation::Density { preset: preset.into() }
}

fn names(parts: &c600_command::customisation::Parts) -> Vec<&str> {
    parts.keys().map(String::as_str).collect()
}

/// One plan holds the whole change, both ways: the parts after it make the new overlay out of the old one, and the parts
/// before it the old one out of the new.
#[test]
fn a_mixed_script_is_one_change_both_ways() {
    let operations = [
        Operation::Pair { stacked: true, share_permille: 600 },
        density("comfortable"),
        Operation::ThemeSelect { family: "atlas".into() },
        Operation::ThemeTune { family: "atlas".into(), knob: "tone".into(), millionths: -250_000 },
        bind("global", "Ctrl+F10", "tool.mine.studio"),
        bind("editor", "F7", "filter.open"),
        Operation::UseLayout { id: "learn".into() },
    ];
    let full = Overlay::parse(FULL.as_bytes()).unwrap();
    for current in [Overlay::default(), full] {
        let planned = planned(&current, &operations).unwrap();
        let change = &planned.change;
        assert_eq!(
            (names(&change.before), names(&change.after)),
            (names(&change.after), vec!["keymap", "layout", "layouts", "theme"])
        );
        assert_eq!(
            (change.base.as_str(), change.next.as_str()),
            (content(&current).as_str(), content(&planned.overlay).as_str())
        );
        assert_eq!(with_parts(&current, &change.after).as_ref(), Ok(&planned.overlay));
        assert_eq!(with_parts(&planned.overlay, &change.before).as_ref(), Ok(&current));
        assert_eq!(planned.layout, "learn");
        assert_eq!(change.after[LAYOUT_IN_USE], Value::String("learn".into()));

        let laid = lay(&product(), &planned.overlay);
        let solve = laid.layouts.iter().find(|layout| layout.id == "solve").unwrap();
        let pair = json::parse(br#"{"arrangement": "stacked", "ratio": 0.6}"#).unwrap();
        assert_eq!(solve.arrangement.get("pair"), Some(&pair));
        assert_eq!(laid.look["density"], "comfortable");
        assert_eq!((laid.look["theme"].as_str(), laid.look["knob.atlas.tone"].as_str()), ("atlas", "-0.25"));
        assert_eq!(laid.keys[&("global".into(), "Ctrl+F10".into())].command, "tool.mine.studio");
        assert_eq!(laid.keys[&("editor".into(), "F7".into())].command, "filter.open");
    }
}

/// One operation that does not fit refuses all of them, wherever it stands, and so does a script that changes nothing.
#[test]
fn one_operation_that_does_not_fit_refuses_them_all() {
    let good = density("comfortable");
    for (bad, reason) in [
        (Operation::UseLayout { id: "none".into() }, "change 2: there is no layout none"),
        (Operation::ResetLayout { id: "mine".into() }, "change 2: mine is not a layout that came with the program"),
        (Operation::ThemeSelect { family: "none".into() }, "there is no theme family none"),
        (
            Operation::ThemeTune { family: "atlas".into(), knob: "none".into(), millionths: 0 },
            "there is no knob none in the theme family atlas",
        ),
        (
            Operation::ThemeTune { family: "atlas".into(), knob: "tone".into(), millionths: 2_000_000 },
            "expected a number from -1 to 1",
        ),
        (Operation::KeyName { name: "Mine".into() }, "change 2: a set of keys has no name in this build"),
        (bind("global", "F7", "no.such.row"), "there is no command no.such.row"),
        (unbind("global", "F7"), "change 2: F7 has no command in global"),
        (
            bind("global", "Shift+Ctrl+F7", "filter.open"),
            "change 2: Shift+Ctrl+F7 is not a key in global; expected Ctrl, Alt and Shift in that order, then one key",
        ),
    ] {
        assert_eq!(from_empty(&[good.clone(), bad.clone()]).unwrap_err(), reason);
        let first = from_empty(&[bad, good.clone()]).unwrap_err();
        assert_eq!(first.replace("change 1: ", ""), reason.replace("change 2: ", ""));
    }
    assert_eq!(from_empty(&[Operation::ThemeSystem]).unwrap_err(), "the script changes nothing");
    let as_shipped = Operation::Pair { stacked: false, share_permille: 500 };
    assert_eq!(from_empty(&[as_shipped]).unwrap_err(), "the script changes nothing");
    let gone = plan(&product(), &Overlay::default(), "none", &[good], &"5".repeat(64));
    assert_eq!(gone.unwrap_err(), "there is no layout none");
}

/// An entry of the file that does not fit the product already is not the script's: it stays as it is and refuses nothing.
#[test]
fn an_entry_that_was_left_out_before_does_not_refuse_the_script() {
    let mut current = Overlay::parse(FULL.as_bytes()).unwrap();
    current.theme.scene = Some("none".into());
    let planned = planned(&current, &[density("default")]).unwrap();
    assert_eq!(planned.overlay.theme.scene, current.theme.scene);
    assert_eq!(planned.overlay.tools, current.tools);
}

/// The solver's mechanical acts keep their keys: no key goes to their rows, theirs go to no row and are not taken away, in
/// any context, and a row that takes an argument or does more than show gets none.
#[test]
fn no_script_reaches_the_kept_keys() {
    let product = product();
    let targets = ["session.undo", "operation.execute", "operation.phase.append_twist", "grip.next", "command.find"];
    for target in
        targets.into_iter().chain(["settings.show", "theme.select", "twist.apply", "camera.rotate", "layout.undo"])
    {
        let refused = from_empty(&[bind("editor", "Ctrl+Alt+F9", target)]);
        assert!(refused.is_err(), "{target}");
    }
    let mut kept = 0;
    for held in &product.keymap {
        if !["help.open", "theme.select", "view.reset"].contains(&held.command.as_str()) {
            kept += 1;
            for context in ["global", "editor", "global-view"] {
                assert!(from_empty(&[bind(context, &held.key, "filter.open")]).is_err(), "{} in {context}", held.key);
                assert!(from_empty(&[unbind(context, &held.key)]).is_err(), "{} in {context}", held.key);
            }
        }
    }
    assert!(kept >= 5);
    for seat in &product.seats {
        assert!(from_empty(&[bind("global-view", seat, "filter.open")]).is_err(), "the seat {seat}");
    }
    // The router's grip keys are kept too, where the window's own map has another row.
    assert_eq!(from_empty(&[unbind("global-view", "R")]).unwrap_err(), "R stays with grip.select");
    // The other keys are the script's to take, and to give back.
    let moved = from_empty(&[bind("global", "F1", "filter.open"), bind("editor", "F7", "filter.open")]).unwrap();
    assert_eq!(moved.overlay.keymap.len(), 2);
    assert_eq!(from_empty(&[unbind("global", "F1")]).unwrap().overlay.keymap[0].command, "");
    let back = planned(&moved.overlay, &[bind("global", "F1", "help.open"), Operation::KeyDefaults]).unwrap();
    assert!(back.overlay.keymap.is_empty());
}

/// A key that a tool's binding holds is a conflict of the whole combination.
#[test]
fn a_tools_key_is_not_taken() {
    let mut product = product();
    let tool = BindingSpec::new(&["Ctrl+Alt+F9"], RoutingClass::Global, "tool.mine.see", vec![]);
    product.tool_bindings = vec![vec![tool.clone()], vec![tool]];
    let taken =
        plan(&product, &Overlay::default(), "solve", &[bind("global", "Ctrl+Alt+F9", "filter.open")], &"5".repeat(64));
    assert!(taken.is_err());
}

/// The overlay's digest is of its settings: the same settings have one digest, whatever the file's link is.
#[test]
fn the_content_digest_is_of_the_settings_alone() {
    let overlay = Overlay::parse(FULL.as_bytes()).unwrap();
    let linked = Overlay::parse(overlay.text_with_previous(Some(&"a".repeat(64))).as_bytes()).unwrap();
    assert_eq!(content(&overlay), content(&linked));
    assert_ne!(content(&overlay), content(&Overlay::default()));
}
