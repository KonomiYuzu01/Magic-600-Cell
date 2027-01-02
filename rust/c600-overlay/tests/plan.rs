//! A script's changes as one plan (K2, package C2): carried out in order, checked as a whole, refused whole.

mod common;

use c600_command::customisation::{Change, FilterAsk, Operation, OverlayStep, Run};
use c600_command::keys::{default_specs, BindingSpec, RoutingClass};
use c600_kernel::json::{self, Value};
use c600_overlay::{
    content, lay, plan, stored_changes, with_parts, without_effect, Binding, Laid, Overlay, Plan, Product,
    LAYOUT_IN_USE,
};
use common::{PRODUCT, WITH_TOOL as FULL};

/// The product with the router's own keys and the rows that the tests bind, as the host lays it.
fn product() -> Product {
    let mut product = Product::parse(PRODUCT.as_bytes()).unwrap();
    product.router = vec![default_specs(), default_specs()];
    product.commands.extend(
        [("filter.open", "view"), ("filter.preset", "workspace"), ("filter.load", "workspace"), ("keyboard.toggle", "view"), ("tool.mine.studio", "view"), ("grip.next", "view")]
            .map(|(row, kind)| (row.to_owned(), kind.to_owned())),
    );
    product
}

fn run() -> Run {
    Run {
        module: "customise".into(),
        entry: "studio".into(),
        closure: "c".repeat(64),
        source: "5".repeat(64),
        policy: None,
    }
}

fn planned(current: &Overlay, operations: &[Operation]) -> Result<Plan, String> {
    plan(&product(), current, "solve", operations, &run())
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
    let gone = plan(&product(), &Overlay::default(), "none", &[good], &run());
    assert_eq!(gone.unwrap_err(), "there is no layout none");
}

/// Each field that a script sets is checked by itself: another entry of the file that is left out for the same reason,
/// or the field's own earlier value that did not fit, excuses nothing.
#[test]
fn an_entry_left_out_before_does_not_hide_another() {
    let mut current = Overlay::default();
    current.theme.knobs.entry("atlas".into()).or_default().insert("contrast".into(), 5.0);
    current.keymap = vec![Binding {
        key: "F7".into(),
        context: "global".into(),
        command: "no.such.row".into(),
        argument: None,
        label: None,
    }];
    let contrast = |family: &str, millionths: i64| Operation::ThemeTune {
        family: family.into(),
        knob: "contrast".into(),
        millionths,
    };
    for (bad, reason) in [
        (contrast("instrument", 5_000_000), "expected a number from 0 to 1"),
        (contrast("atlas", 7_000_000), "expected a number from 0 to 1"),
        (contrast("atlas", 5_000_000), "expected a number from 0 to 1"),
        (bind("global", "F8", "no.such.row"), "there is no command no.such.row"),
        (bind("global", "F7", "no.such.row"), "there is no command no.such.row"),
    ] {
        let refused = planned(&current, &[density("comfortable"), bad.clone()]);
        assert_eq!(refused.map(|plan| plan.change), Err(reason.to_owned()), "{bad:?}");
    }
    // The script may mend such a field, and leave it alone.
    let mended = planned(&current, &[contrast("atlas", 500_000), bind("global", "F7", "filter.open")]).unwrap();
    assert!(lay(&product(), &mended.overlay).dropped.is_empty());
    assert_eq!(planned(&current, &[density("comfortable")]).unwrap().overlay.keymap, current.keymap);
}

/// A step of a solve that arranged nothing since.
fn step(product: &Product, current: &Overlay, one: &OverlayStep) -> Result<(Overlay, Laid), String> {
    c600_overlay::step(product, current, one, &[])
}

fn stepped(change: &Change, back: bool) -> OverlayStep {
    OverlayStep { order: 1, action: 1, back, change: change.clone() }
}

/// A recorded change, its undo and its redo pass the check of a new one over the product as it is then: when an entry
/// that the step sets does not fit any more, or the layout that it shows is gone, there is no result at all. What was not
/// in force before the change does not have to be after its undo.
#[test]
fn a_step_is_checked_as_a_whole_each_time() {
    let product = product();
    let f8 = bind("global", "F8", "filter.open");
    let new = from_empty(&[density("compact"), f8.clone(), Operation::UseLayout { id: "learn".into() }]).unwrap();
    let (redo, undo) = (stepped(&new.change, false), stepped(&new.change, true));
    let (empty, laid) = (Overlay::default(), lay(&product, &new.overlay));
    assert_eq!(step(&product, &empty, &redo), Ok((new.overlay.clone(), laid)));
    assert_eq!(step(&product, &new.overlay, &undo).map(|(next, _)| next), Ok(empty.clone()));
    let elsewhere = from_empty(&[density("default")]).unwrap().overlay;
    assert!(step(&product, &elsewhere, &redo).unwrap_err().contains("changed since this change was made"));

    let mut taken = product.clone();
    let tool = BindingSpec::new(&["F8"], RoutingClass::Global, "tool.mine.see", vec![]);
    taken.tool_bindings = vec![vec![tool.clone()], vec![tool]];
    assert!(step(&taken, &empty, &redo).is_err(), "a tool has the key");
    assert!(step(&taken, &new.overlay, &undo).is_ok());
    let mut other = product.clone();
    other.layouts.retain(|layout| layout.id != "learn");
    assert_eq!(step(&other, &empty, &redo).unwrap_err(), "there is no layout learn");
    let mut back = undo;
    back.change.before.insert(LAYOUT_IN_USE.to_owned(), Value::String("gone".into()));
    assert_eq!(step(&product, &new.overlay, &back).unwrap_err(), "there is no layout gone");

    // A file by hand binds F8 to a row that no script binds, and F7 to one that is not there.
    let mut hand = Overlay::parse(FULL.as_bytes()).unwrap();
    let held =
        |key: &str, command: &str| Binding { key: key.into(), command: command.into(), ..hand.keymap[2].clone() };
    hand.keymap = vec![hand.keymap[1].clone(), held("F7", "tool.gone.see"), held("F9", "filter.open")];
    let cleared = planned(&hand, &[Operation::KeyDefaults]).unwrap();
    assert_eq!(
        cleared.change.left_out.iter().map(|entry| entry.field.as_str()).collect::<Vec<_>>(),
        ["keymap.global.F7"]
    );
    let undo = stepped(&cleared.change, true);
    let laid = c600_overlay::lay(&product, &hand);
    assert!(c600_overlay::without_effect(&laid, &hand, &undo).is_empty());
    let mut different = undo.clone();
    different.change.left_out[0].value = Value::Null;
    assert_eq!(c600_overlay::without_effect(&laid, &hand, &different).len(), 1);
    assert_eq!(step(&product, &cleared.overlay, &undo).map(|(next, _)| next), Ok(hand.clone()));
    let mut taken = product.clone();
    let tool = BindingSpec::new(&["F9"], RoutingClass::Global, "tool.mine.see", vec![]);
    taken.tool_bindings = vec![vec![tool.clone()], vec![tool]];
    assert!(step(&taken, &cleared.overlay, &undo).is_err(), "F9 held before the change, so its undo must put it back");
}

/// The solver arranged the window after a step. The step is put in force under that arrangement, both ways, also where it
/// brought an arrangement of its own, since nothing brings the later one back. An arrangement that the solve does not
/// know is a change from elsewhere.
#[test]
fn a_step_stays_under_a_later_arrangement() {
    let product = product();
    let pair = |share_permille: i64| Operation::Pair { stacked: true, share_permille };
    // The arrangements that a solve knows: those of its changes.
    let layouts = |change: &Change| {
        [&change.before, &change.after].into_iter().filter_map(|part| part.get("layouts").cloned()).collect::<Vec<_>>()
    };
    let (look, both) = (vec![density("compact")], vec![density("compact"), pair(400)]);
    for operations in [look, both] {
        let settings = from_empty(&operations).unwrap();
        let later = planned(&settings.overlay, &[pair(600)]).unwrap();
        assert_eq!(later.change.after.keys().collect::<Vec<_>>(), ["layouts"]);
        let known = [layouts(&settings.change), layouts(&later.change)].concat();
        let step = |current: &Overlay, back: bool, known: &[Value]| {
            c600_overlay::step(&product, current, &stepped(&settings.change, back), known).map(|(next, _)| next)
        };
        let undone = step(&later.overlay, true, &known).unwrap();
        assert_eq!(undone, Overlay { layouts: later.overlay.layouts.clone(), ..Overlay::default() });
        assert_eq!(step(&undone, false, &known), Ok(later.overlay.clone()));
        for known in [&[][..], &known[..known.len() - 1]] {
            let refused = step(&later.overlay, true, known).unwrap_err();
            assert!(refused.contains("changed since this change was made"), "{refused}");
        }
        // Where its own arrangement stands, the step takes it along.
        assert_eq!(step(&settings.overlay, true, &known), Ok(Overlay::default()));
        assert_eq!(step(&Overlay::default(), false, &known), Ok(settings.overlay.clone()));
    }
    // An older solve holds an arrangement as a step. Its undo and its redo do what they say.
    let older = from_empty(&[pair(400)]).unwrap();
    let later = planned(&older.overlay, &[pair(600)]).unwrap();
    let known = layouts(&later.change);
    let undone = c600_overlay::step(&product, &later.overlay, &stepped(&older.change, true), &known);
    assert_eq!(undone.map(|(next, _)| next), Ok(Overlay::default()));
}

/// A key that a file by hand binds twice is one place with one entry: the change is made over the binding that counts, so
/// the binding left behind excuses no loss of the one in force. The way back puts every place back, or there is none.
#[test]
fn a_dormant_duplicate_excuses_no_loss_on_the_way_back() {
    let product = product();
    let held = |command: &str| Binding {
        key: "F8".into(),
        context: "global".into(),
        command: command.into(),
        argument: None,
        label: None,
    };
    let mut taken = product.clone();
    let tool = BindingSpec::new(&["F8"], RoutingClass::Global, "tool.mine.see", vec![]);
    taken.tool_bindings = vec![vec![tool.clone()], vec![tool]];
    for (keymap, counts) in [
        ([held("filter.open"), held("filter.open")], "filter.open"),
        ([held("filter.open"), held("keyboard.toggle")], "filter.open"),
        ([held("tool.gone.see"), held("filter.open")], "filter.open"),
    ] {
        let hand = Overlay { keymap: keymap.to_vec(), ..Overlay::default() };
        let one = Overlay { keymap: vec![held(counts)], ..Overlay::default() };
        let change = planned(&hand, &[density("compact"), unbind("global", "F8")]).unwrap().change;
        assert_eq!((change.base.as_str(), change.left_out.len()), (content(&one).as_str(), 0));
        let next = with_parts(&one, &change.after).unwrap();
        assert!(next.keymap.is_empty());
        let undo = stepped(&change, true);
        assert!(step(&taken, &next, &undo).is_err(), "F8 held before the change, so its undo must put it back");
        assert_eq!(step(&product, &next, &undo).map(|(overlay, _)| overlay), Ok(one.clone()));
        // The step itself is made over the file as it is, and what it writes has one entry for the place.
        assert_eq!(step(&product, &hand, &stepped(&change, false)).map(|(overlay, _)| overlay), Ok(next));
        // So does a change that leaves the keys alone.
        let denser = planned(&hand, &[density("compact")]).unwrap();
        assert_eq!((denser.overlay.keymap, denser.change.base), (one.keymap.clone(), content(&one)));
    }
}

/// A step is in use only while every entry that it sets is, and the layout that it shows is there: the settings in the
/// file say nothing of that. Each entry that is not is told with its reason, and the step is not put in force again as
/// it is.
#[test]
fn a_step_in_the_file_may_be_without_effect() {
    let product = product();
    let operations =
        [density("compact"), bind("global", "F8", "tool.mine.studio"), Operation::UseLayout { id: "learn".into() }];
    let new = from_empty(&operations).unwrap();
    let (redo, undo) = (stepped(&new.change, false), stepped(&new.change, true));
    let told = |product: &Product, current: &Overlay, step: &OverlayStep| -> Vec<(String, String)> {
        let left = without_effect(&lay(product, current), current, step);
        left.into_iter().map(|(entry, reason)| (entry.field, reason)).collect()
    };
    assert_eq!(told(&product, &new.overlay, &redo), []);
    assert_eq!(told(&product, &Overlay::default(), &undo), []);

    let mut less = product.clone();
    less.commands.remove("tool.mine.studio");
    less.layouts.retain(|layout| layout.id != "learn");
    let key = ("keymap.global.F8".to_owned(), "there is no command tool.mine.studio".to_owned());
    let layout = (LAYOUT_IN_USE.to_owned(), "there is no layout learn".to_owned());
    assert_eq!(told(&less, &new.overlay, &redo), [key.clone(), layout]);
    less.layouts = product.layouts.clone();
    assert_eq!(step(&less, &new.overlay, &redo).unwrap_err(), key.1, "the file has it, and it still does not fit");
    // An entry that the step did not set is another matter.
    let mut hand = new.overlay.clone();
    hand.keymap.push(Binding { key: "F7".into(), command: "tool.gone.see".into(), ..hand.keymap[0].clone() });
    assert_eq!(told(&product, &hand, &redo), []);
}

/// Every place whose key does something else after the change is checked for its new row, whatever stood in the file: a
/// binding that was left behind there makes no row a script's to bind, and no operation of the script goes unchecked.
#[test]
fn a_dormant_binding_does_not_let_a_script_reach_its_row() {
    let held = |key: &str, command: &str| Binding {
        key: key.into(),
        context: "global".into(),
        command: command.into(),
        argument: None,
        label: None,
    };
    let refused = "a script binds no key to theme.select: it takes an argument or does more than show";
    for keymap in [
        vec![held("F8", "filter.open"), held("F8", "theme.select")],
        vec![held("F8", "tool.gone.see"), held("F8", "filter.open"), held("F8", "theme.select")],
        vec![held("F8", "theme.select")],
    ] {
        let hand = Overlay { keymap, ..Overlay::default() };
        let whole = planned(&hand, &[density("compact"), bind("global", "F8", "theme.select")]);
        assert_eq!(whole.map(|plan| plan.change), Err(refused.to_owned()), "{:?}", hand.keymap);
    }
    // A binding by hand that the script leaves alone stays in force and refuses nothing.
    let hand = Overlay { keymap: vec![held("F8", "theme.select"), held("F9", "filter.open")], ..Overlay::default() };
    let moved = planned(&hand, &[bind("global", "F9", "keyboard.toggle")]).unwrap();
    assert_eq!(moved.overlay.keymap[0], hand.keymap[0]);
    // The key of a row that only a hand may bind goes back to what the program came with.
    let hand = Overlay { keymap: vec![held("T", "filter.open")], ..Overlay::default() };
    assert!(planned(&hand, &[Operation::KeyDefaults]).unwrap().overlay.keymap.is_empty());
}

/// What a write changes in the file is told whole: an entry that is not in force shows with the reason, and one that
/// stays does not show.
#[test]
fn the_stored_changes_show_entries_that_are_not_in_force() {
    let product = product();
    let hand = Overlay::parse(FULL.as_bytes()).unwrap();
    let mut with = hand.clone();
    with.keymap.push(Binding { key: "F7".into(), command: "tool.gone.see".into(), ..hand.keymap[2].clone() });
    let told = |from: &Overlay, to: &Overlay| -> Vec<(String, Value, Value, Option<String>)> {
        let all = stored_changes((from, &lay(&product, from)), (to, &lay(&product, to)));
        all.into_iter().map(|one| (one.place, one.before, one.after, one.reason)).collect()
    };
    let f7 = with.keymap[3].json();
    let (place, reason) = ("keymap.global.F7".to_owned(), Some("there is no command tool.gone.see".to_owned()));
    assert_eq!(told(&with, &hand), [(place.clone(), f7.clone(), Value::Null, reason.clone())]);
    assert_eq!(told(&hand, &with), [(place, Value::Null, f7, reason)]);
    assert_eq!(told(&with, &with), []);
    let mut denser = with.clone();
    denser.theme.density = Some("default".into());
    let density = ("theme.density".to_owned(), Value::String("compact".into()), Value::String("default".into()), None);
    assert_eq!(told(&with, &denser), [density]);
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
    for target in targets.into_iter().chain([
        "settings.show",
        "theme.select",
        "twist.apply",
        "camera.rotate",
        "layout.undo",
        "desk.undo",
    ]) {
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

/// No script takes, moves or empties Escape, Shift alone or Alt+F4 (P11.14), and it is told so by the key's name. An overlay by
/// hand that has such an entry already refuses no other change, and the entry does nothing before or after it.
#[test]
fn no_script_takes_a_way_out() {
    for (key, why) in [("Escape", "closes"), ("Shift", "safe mode"), ("Alt+F4", "ends the program")] {
        for context in ["global", "global-view", "editor", "preview"] {
            for operation in [bind(context, key, "keyboard.toggle"), unbind(context, key)] {
                let refused = from_empty(&[bind("global", "F7", "keyboard.toggle"), operation]).unwrap_err();
                assert!(refused.starts_with(&format!("change 2: {key}")) && refused.contains(why), "{refused}");
            }
        }
        let by_hand = Binding { key: key.into(), context: "editor".into(), command: "keyboard.toggle".into(), argument: None, label: None };
        let mine = Overlay { keymap: vec![by_hand], ..Overlay::default() };
        let plan = planned(&mine, &[bind("global", "F7", "keyboard.toggle")]).unwrap();
        let after = lay(&product(), &plan.overlay);
        assert_eq!((after.dropped.len(), after.dropped[0].code), (1, "kept-key"));
        assert!(!after.keys.contains_key(&("editor".to_owned(), key.to_owned())));
        // The dead entry can be cleared away, once, and nothing is bound by that.
        assert_eq!(planned(&mine, &[unbind("editor", key)]).unwrap().overlay, Overlay::default());
        assert!(planned(&mine, &[unbind("global", key)]).is_err());
    }
}

/// A script binds a key to a press on a filter's own button and to no other row with an argument, and the key goes back.
#[test]
fn a_filters_key_is_a_scripts_to_bind() {
    let ask = FilterAsk::Preset { preset: "unsolved-in-orbit".into(), orbit: Some(33) };
    let press = |chord: &str, ask: &FilterAsk| Operation::BindFilter {
        context: "global".into(),
        chord: chord.into(),
        ask: ask.clone(),
    };
    let bound = from_empty(&[press("Ctrl+F8", &ask)]).unwrap();
    let held = &bound.overlay.keymap[0];
    assert_eq!((held.command.as_str(), held.argument.as_deref()), ("filter.preset", Some("unsolved-in-orbit O33")));
    assert_eq!(held.label.as_deref(), Some("Unsolved in O33"));
    // The file reads what the plan wrote, and the window has the key.
    let read = Overlay::parse(bound.overlay.text().as_bytes()).unwrap();
    assert_eq!(read.keymap, bound.overlay.keymap);
    assert!(lay(&product(), &read).keys.contains_key(&("global".to_owned(), "Ctrl+F8".to_owned())));
    let load = FilterAsk::Load { name: "near cap 1".into() };
    let next = planned(&bound.overlay, &[press("Ctrl+F8", &load), press("Ctrl+F9", &ask)]).unwrap();
    assert_eq!(next.overlay.keymap[0].argument.as_deref(), Some("near cap 1"));
    assert!(planned(&next.overlay, &[Operation::KeyDefaults]).unwrap().overlay.keymap.is_empty());
    // The kept keys stay kept, and the bare rows stay refused.
    assert!(from_empty(&[press("Ctrl+Z", &ask)]).is_err());
    for row in ["filter.preset", "filter.load", "filter.apply"] {
        assert!(from_empty(&[bind("global", "Ctrl+F8", row)]).is_err(), "{row}");
    }
    // An argument that is no such press is not a script's to bring into force, whatever stood in the file.
    let named = |argument: &str| Binding { argument: Some(argument.into()), ..held.clone() };
    let hand = Overlay { keymap: vec![held.clone(), named("orbit")], ..Overlay::default() };
    assert!(planned(&hand, &[press("Ctrl+F8", &ask)]).is_err());
}

/// A key that a tool's binding holds is a conflict of the whole combination.
#[test]
fn a_tools_key_is_not_taken() {
    let mut product = product();
    let tool = BindingSpec::new(&["Ctrl+Alt+F9"], RoutingClass::Global, "tool.mine.see", vec![]);
    product.tool_bindings = vec![vec![tool.clone()], vec![tool]];
    let taken = plan(&product, &Overlay::default(), "solve", &[bind("global", "Ctrl+Alt+F9", "filter.open")], &run());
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

/// The own modules have their own way back and are no part of the digest that the journal holds, so a change keeps its way
/// back when one is put in or taken out. The digests that a journal holds from before are the same ones.
#[test]
fn the_content_digest_leaves_out_the_own_modules_and_is_the_one_of_before() {
    let [full, with_tool] = [common::FULL, FULL].map(|text| Overlay::parse(text.as_bytes()).unwrap());
    assert!(full.tools.is_empty() && !with_tool.tools.is_empty());
    // Written down with the program before there were own modules.
    let (empty, whole) = (
        "ce9ebad3ba01443fc410e0862c95ecc753e41016902f21ab42d8b1ef6df258af",
        "e78aa50108175b0d94ce7906e44391771b876641c2479519cf93b5754cd85300",
    );
    assert_eq!((content(&Overlay::default()).as_str(), content(&full).as_str()), (empty, whole));
    assert_eq!(content(&with_tool), whole);
}
