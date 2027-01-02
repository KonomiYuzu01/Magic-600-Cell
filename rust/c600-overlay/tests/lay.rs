//! Laying an overlay over the product: a pure function with a digest, which leaves out alone each entry that does not
//! fit, and which no overlay can use to take a commit gesture, undo, held-seat twists, or the way to the settings.

mod common;

use c600_command::keys::{default_specs, Arg, BindingSpec, KeyMap, Layout, RoutingClass, DRAFT_LAYOUT};
use c600_kernel::json::Value;
use c600_overlay::{changes, lay, Binding, Laid, Overlay, Product, Reason};
use common::{PRODUCT, WITH_TOOL as FULL};

/// The product with the router's own keys, as the host lays it.
fn product() -> Product {
    let mut product = Product::parse(PRODUCT.as_bytes()).unwrap();
    product.router = vec![default_specs()];
    product
}

fn bound(key: &str, context: &str, command: &str) -> Binding {
    Binding { key: key.into(), context: context.into(), command: command.into(), argument: None, label: None }
}

fn laid(keymap: Vec<Binding>) -> Laid {
    lay(&product(), &Overlay { keymap, ..Overlay::default() })
}

/// The codes of what was left out, with their places.
fn dropped(laid: &Laid) -> Vec<(&str, &str)> {
    laid.dropped.iter().map(|dropped| (dropped.place.as_str(), dropped.code)).collect()
}

/// The row that the router runs for `chord` anywhere in the window.
fn routed(laid: &Laid, chord: &str) -> Vec<String> {
    let map = KeyMap::apply(&laid.router[0], &[Layout::US, Layout::FRENCH], DRAFT_LAYOUT).unwrap();
    let on = |binding: &&c600_command::keys::Binding| {
        format!("{:?}", binding.context) == "Global"
            && binding.sequence.len() == 1
            && binding.sequence[0].to_string() == chord
    };
    map.bindings().iter().filter(on).map(|binding| binding.command.clone()).collect()
}

#[test]
fn the_empty_overlay_leaves_the_product_as_it_is() {
    let product = product();
    let laid = lay(&product, &Overlay::default());
    assert_eq!(laid.layouts, product.layouts);
    assert_eq!(laid.router, product.router);
    assert_eq!(laid.keys.len(), product.keymap.len());
    assert!(laid.keymap.is_empty() && laid.look.is_empty() && laid.dropped.is_empty());
}

#[test]
fn the_same_product_and_overlay_give_the_same_result_and_digest() {
    let overlay = Overlay::parse(FULL.as_bytes()).unwrap();
    let first = lay(&product(), &overlay);
    assert_eq!(first, lay(&product(), &Overlay::parse(overlay.text().as_bytes()).unwrap()));
    assert_eq!(first.digest.len(), 64);
    // Each part moves the digest.
    let empty = lay(&product(), &Overlay::default()).digest;
    for part in [
        Overlay { layouts: overlay.layouts.clone(), ..Overlay::default() },
        Overlay { keymap: overlay.keymap.clone(), ..Overlay::default() },
        Overlay { theme: overlay.theme.clone(), ..Overlay::default() },
    ] {
        let digest = lay(&product(), &part).digest;
        assert!(digest != empty && digest != first.digest);
    }
    // An entry that is left out changes nothing, so it does not move the digest.
    assert_eq!(lay(&product(), &Overlay { tools: overlay.tools, ..Overlay::default() }).digest, empty);
}

#[test]
fn every_part_of_a_full_overlay_is_laid_over_the_product() {
    let laid = lay(&product(), &Overlay::parse(FULL.as_bytes()).unwrap());
    assert_eq!(laid.layouts.iter().map(|layout| layout.id.as_str()).collect::<Vec<_>>(), ["solve", "learn", "mine"]);
    assert_eq!(laid.keymap.len(), 3);
    assert_eq!(routed(&laid, "Ctrl+Shift+KeyF"), ["display.frame.toggle"]);
    assert_eq!(routed(&laid, "Ctrl+KeyY"), ["session.redo"], "the shipped key stays");
    assert!(routed(&laid, "F9").is_empty());
    let look: Vec<String> = laid.look.iter().map(|(name, value)| format!("{name}={value}")).collect();
    assert_eq!(
        look,
        [
            "character=other",
            "density=compact",
            "knob.atlas.contrast=0.5",
            "override.atlas.state.stale=0.7 0.12 80",
            "scale=1.25",
            "scene=inspecting",
            "theme=atlas",
        ]
    );
    // C3 fills the tool replacements: until then one is read, checked and refused.
    assert_eq!(dropped(&laid), [("tools[0]", "not-built")]);
}

#[test]
fn a_layout_with_a_shipped_id_takes_its_place() {
    let mut layout = Overlay::parse(FULL.as_bytes()).unwrap().layouts.remove(0);
    layout.id = "solve".into();
    let laid = lay(&product(), &Overlay { layouts: vec![layout], ..Overlay::default() });
    assert_eq!(laid.layouts.iter().map(|layout| layout.name.as_str()).collect::<Vec<_>>(), ["Mine", "Learn"]);
}

#[test]
fn no_overlay_takes_a_commit_gesture_undo_or_the_way_to_the_settings() {
    let kept = [
        ("Space", "command.find"),
        ("Ctrl+Z", "session.undo"),
        ("Ctrl+Y", "session.redo"),
        ("Ctrl+Alt+Z", "desk.undo"),
        ("Ctrl+Alt+Y", "desk.redo"),
        ("Ctrl+Enter", "operation.execute"),
        ("Ctrl+Shift+Enter", "operation.execute"),
        ("J", "twist.apply"),
        ("K", "twist.apply"),
        ("L", "twist.apply"),
        ("Shift+J", "twist.apply"),
        ("Shift+K", "twist.apply"),
        ("Shift+L", "twist.apply"),
    ];
    let before = laid(vec![]);
    for context in ["global", "global-view", "local-view", "editor", "preview"] {
        for (key, row) in kept {
            // Neither another row nor nothing at all takes the key.
            for command in ["theme.select", ""] {
                let after = laid(vec![bound(key, context, command)]);
                assert_eq!(dropped(&after), [("keymap[0]", "kept-key")], "{key} in {context}");
                assert_eq!(after.dropped[0].message, format!("{key} stays with {row}"));
                assert_eq!((&after.keys, &after.router), (&before.keys, &before.router));
            }
        }
    }
    // A settings key that the product ships is kept in the same way.
    let mut product = product();
    product.keymap.push(bound("F10", "global", "settings.show"));
    let overlay = Overlay { keymap: vec![bound("F10", "editor", "")], ..Overlay::default() };
    assert_eq!(dropped(&lay(&product, &overlay)), [("keymap[0]", "kept-key")]);
}

#[test]
fn protected_rows_including_history_and_settings_get_no_new_key() {
    for row in [
        "operation.execute",
        "twist.apply",
        "jumble.twist.menu",
        "session.new",
        "session.undo",
        "session.redo",
        "desk.undo",
        "desk.redo",
        "layout.undo",
        "layout.redo",
    ] {
        let after = laid(vec![bound("F8", "global", row)]);
        assert_eq!(dropped(&after), [("keymap[0]", "commit-row")], "{row}");
        assert!(routed(&after, "F8").is_empty(), "{row} should not enter the router");
    }
    for row in ["settings.show", "command.find"] {
        let after = laid(vec![bound("F8", "global", row)]);
        assert_eq!(dropped(&after), [("keymap[0]", "kept-row")], "{row}");
    }
    // Replacing F1 (help.open) with session.undo and a misleading label is refused.
    let decoy = Binding {
        key: "F1".into(),
        context: "global".into(),
        command: "session.undo".into(),
        argument: None,
        label: Some("Help".into()),
    };
    assert_eq!(dropped(&laid(vec![decoy])), [("keymap[0]", "commit-row")]);
    assert_eq!(
        dropped(&laid(vec![bound("F8", "global-view", "operation.phase.append_twist")])),
        [("keymap[0]", "twist-key")]
    );
    // The commit kind comes from the command table, whatever the product's description says.
    let mut product = product();
    product.commands.insert("session.reset".into(), "view".into());
    let overlay = Overlay { keymap: vec![bound("F8", "global", "session.reset")], ..Overlay::default() };
    assert_eq!(dropped(&lay(&product, &overlay)), [("keymap[0]", "commit-row")]);
}

#[test]
fn held_seat_and_retained_twist_keys_from_shipped_data_are_protected() {
    let shipped = include_str!("../../../tools/looklab/data/design/keymap.json");
    let doc = c600_kernel::json::parse(shipped.as_bytes()).unwrap();
    let seats = doc.get("seats").unwrap();
    let mut seat_keys: Vec<String> = Vec::new();
    for entry in seats.get("held").unwrap().as_array().unwrap() {
        seat_keys.push(entry.get("key").unwrap().as_str().unwrap().to_owned());
    }
    for entry in seats.get("retained").unwrap().as_array().unwrap() {
        seat_keys.push(entry.get("key").unwrap().as_str().unwrap().to_owned());
    }
    assert_eq!(seat_keys.len(), 15);
    for key in &seat_keys {
        for context in ["global", "global-view", "local-view", "editor", "preview"] {
            let after = laid(vec![bound(key, context, "help.open")]);
            assert_eq!(dropped(&after), [("keymap[0]", "kept-key")], "{key} in {context}");
        }
    }
}

#[test]
fn a_conflict_drops_its_binding_alone() {
    let mut product = product();
    // A non-kept character binding (`Ctrl+'a'` is `Ctrl+KeyQ` on French AZERTY) checks layout conflict via KeyMap.
    product.router[0].push(BindingSpec::new(&["Ctrl+'a'"], RoutingClass::Global, "view.reset", vec![]));
    let after = lay(
        &product,
        &Overlay {
            keymap: vec![
                bound("F8", "global", "display.frame.toggle"),
                // The router reads Ctrl+G and then a second key.
                bound("Ctrl+G", "global", "theme.select"),
                bound("F8", "global", "help.open"),
                bound("F8", "editor", "help.open"),
                // Conflicts with Ctrl+'a' on French AZERTY.
                bound("Ctrl+Q", "global", "display.frame.toggle"),
                bound("Shift+Ctrl+G", "global", "help.open"),
                bound("KeyG", "global", "help.open"),
                bound("F7", "global", "macro.run"),
                bound("F6", "global", "help.open"),
            ],
            ..Overlay::default()
        },
    );
    assert_eq!(
        dropped(&after),
        [
            ("keymap[1]", "conflict"),
            ("keymap[2]", "duplicate"),
            ("keymap[4]", "conflict"),
            ("keymap[5]", "unknown-key"),
            ("keymap[6]", "unknown-key"),
            ("keymap[7]", "unknown-row"),
        ]
    );
    assert!(after.dropped[0].message.contains("Ctrl+KeyG"), "{}", after.dropped[0].message);
    let held: Vec<&str> = after.keymap.iter().map(|binding| binding.key.as_str()).collect();
    assert_eq!(held, ["F8", "F8", "F6"]);
    // The router runs the row that it knows; the window's own row leaves the chord to the window.
    assert_eq!(routed(&after, "F8"), ["display.frame.toggle"]);
    assert!(routed(&after, "F6").is_empty());
}

/// A place holds one entry. With two in the file the one that fits first counts, or the first when none fits, and it
/// keeps its own reason; every other is told as a duplicate, with what is wrong with it besides.
#[test]
fn one_entry_counts_for_a_place_and_the_others_are_duplicates() {
    let overlay = Overlay {
        keymap: vec![
            bound("F8", "global", "macro.run"),
            bound("F8", "global", "help.open"),
            bound("F8", "global", "help.open"),
            bound("F7", "global", "macro.run"),
            bound("F7", "global", "macro.run"),
            bound("F8", "editor", "help.open"),
        ],
        ..Overlay::default()
    };
    let after = lay(&product(), &overlay);
    assert_eq!(
        dropped(&after),
        [
            ("keymap[0]", "duplicate"),
            ("keymap[2]", "duplicate"),
            ("keymap[3]", "unknown-row"),
            ("keymap[4]", "duplicate"),
        ]
    );
    let message = |i: usize| after.dropped[i].message.as_str();
    assert_eq!(message(0), "F8 is bound twice in global; this binding does not hold: there is no command macro.run");
    assert_eq!(message(1), "F8 is bound twice in global; the first binding holds");
    assert_eq!(message(3), "F7 is bound twice in global; the first binding counts");
    assert_eq!(after.keymap, [overlay.keymap[1].clone(), overlay.keymap[5].clone()]);
}
#[test]
fn registered_tool_bindings_drop_only_the_conflicting_overlay_binding() {
    let mut product = product();
    product.tool_bindings = vec![vec![BindingSpec::new(&["F8"], RoutingClass::Global, "tool.m.go", vec![])]];
    let overlay = Overlay {
        keymap: vec![bound("F8", "global", "display.frame.toggle"), bound("F7", "global", "display.frame.toggle")],
        theme: c600_overlay::Theme { scale: Some(1.5), ..Default::default() },
        ..Overlay::default()
    };
    let after = lay(&product, &overlay);
    assert_eq!(dropped(&after), [("keymap[0]", "conflict")]);
    assert_eq!(routed(&after, "F7"), ["display.frame.toggle"]);
    assert!(routed(&after, "F8").is_empty());
    assert_eq!(after.look.get("scale").map(String::as_str), Some("1.5"));
}

/// Escape, Shift alone and Alt+F4 are nobody's (P11.14): an overlay that is written by hand neither takes, moves nor empties
/// one of them, in any context and whatever the row, and the entry is left out by the key's name. The rest of the file holds.
#[test]
fn no_overlay_by_hand_takes_a_way_out() {
    let mut product = product();
    product.keymap.push(bound("Escape", "global", "transient.close"));
    product.keymap.push(bound("Escape", "preview", "operation.preview.cancel"));
    product.commands.insert("transient.close".into(), "view".into());
    product.commands.insert("tool.mine.see".into(), "query".into());
    let before = lay(&product, &Overlay::default());
    for (key, why) in [("Escape", "closes"), ("Shift", "safe mode"), ("Alt+F4", "ends the program")] {
        for context in ["global", "global-view", "local-view", "editor", "preview"] {
            for command in ["display.frame.toggle", "tool.mine.see", "no.such.row", ""] {
                let keymap = vec![bound(key, context, command), bound("F7", "global", "display.frame.toggle")];
                let after = lay(&product, &Overlay { keymap, ..Overlay::default() });
                assert_eq!(dropped(&after), [("keymap[0]", "kept-key")], "{key} in {context}: {command}");
                let message = &after.dropped[0].message;
                assert!(message.starts_with(key) && message.contains(why), "{message}");
                let at = (context.to_owned(), key.to_owned());
                assert_eq!(before.keys.get(&at), after.keys.get(&at), "{key} does what it did in {context}");
                assert_eq!(routed(&before, key), routed(&after, key), "{key} goes where it went");
                assert_eq!(after.keymap, [bound("F7", "global", "display.frame.toggle")]);
            }
        }
    }
}

/// A program of the solver's own has no shipped key, and the window has no such row: the router runs it, or the entry is
/// left out and says why. Never is it shown and does nothing.
#[test]
fn a_key_of_an_own_program_is_the_routers_or_is_left_out() {
    let mut product = product();
    product.commands.insert("tool.mine.see".into(), "query".into());
    let laid = |binding: Binding| lay(&product, &Overlay { keymap: vec![binding], ..Overlay::default() });
    let after = laid(bound("F8", "global", "tool.mine.see"));
    assert!(after.dropped.is_empty());
    assert_eq!(routed(&after, "F8"), ["tool.mine.see"]);
    let named = Binding { argument: Some("x".into()), ..bound("F8", "global", "tool.mine.see") };
    for binding in [named, bound("F8", "editor", "tool.mine.see")] {
        let after = laid(binding);
        assert_eq!(dropped(&after), [("keymap[0]", "own-program")]);
        assert!(routed(&after, "F8").is_empty());
    }
}

#[test]
fn a_key_that_gets_a_window_row_leaves_the_router() {
    assert_eq!(routed(&laid(vec![]), "KeyQ"), ["grip.select"]);
    assert!(routed(&laid(vec![bound("Q", "global", "help.open")]), "KeyQ").is_empty());
    // A row with several shipped arguments is the window's: the router cannot tell which one is meant.
    let after = laid(vec![bound("F8", "global", "camera.rotate")]);
    assert!(after.dropped.is_empty() && routed(&after, "F8").is_empty());
    // A view's own key does not touch the router's.
    assert_eq!(routed(&laid(vec![bound("Q", "global-view", "help.open")]), "KeyQ"), ["grip.select"]);
}

/// A row that ships with a key in the editor alone still runs from a key that an overlay gives it for the whole window,
/// with the arguments of its shipped binding.
#[test]
fn a_row_with_a_key_in_the_editor_alone_can_have_one_for_the_whole_window() {
    let mut product = product();
    for row in ["operation.preview", "list.move", "object.inspect"] {
        product.commands.insert(row.into(), "view".into());
    }
    let laid = |binding: Binding| lay(&product, &Overlay { keymap: vec![binding], ..Overlay::default() });
    let after = laid(bound("F8", "global", "operation.preview"));
    assert!(after.dropped.is_empty());
    assert_eq!(routed(&after, "F8"), ["operation.preview"]);
    let runs = |spec: &&BindingSpec| spec.context == RoutingClass::Global && spec.command == "operation.preview";
    let args: Vec<_> = after.router[0].iter().filter(runs).map(|spec| spec.args.clone()).collect();
    assert_eq!(args, [vec![("draft".to_owned(), Arg::Draft)]]);
    // The editor's own key stays, and in the editor's context the overlay's key is the window's.
    let texts = |laid: &Laid| laid.router[0].iter().filter(|spec| spec.context == RoutingClass::Text).count();
    assert_eq!(texts(&after), texts(&laid(bound("F8", "editor", "operation.preview"))));
    assert!(routed(&laid(bound("F8", "editor", "operation.preview")), "F8").is_empty());
    // The router cannot tell which arguments are meant where the key names one or the shipped bindings disagree, and
    // outside a list it has none for a row that ships with the selected entry's.
    let named = Binding { argument: Some("draft".into()), ..bound("F8", "global", "operation.preview") };
    for binding in [named, bound("F8", "global", "list.move"), bound("F8", "global", "object.inspect")] {
        let after = laid(binding);
        assert!(after.dropped.is_empty() && routed(&after, "F8").is_empty());
    }
}

#[test]
fn a_theme_value_that_the_product_does_not_have_is_left_out_alone() {
    let text = FULL
        .replace("\"family\": \"atlas\"", "\"family\": \"neon\"")
        .replace("\"scale\": 1.25", "\"scale\": 9")
        .replace("\"contrast\": 0.5", "\"contrast\": 2, \"glow\": 1, \"tone\": -1")
        .replace("\"state.stale\"", "\"state.none\"");
    let laid = lay(&product(), &Overlay::parse(text.as_bytes()).unwrap());
    assert_eq!(
        dropped(&laid),
        [
            ("theme.family", "unknown-value"),
            ("theme.scale", "out-of-range"),
            ("theme.knobs.atlas.contrast", "out-of-range"),
            ("theme.knobs.atlas.glow", "unknown-value"),
            ("theme.colours.atlas.state.none", "unknown-value"),
            ("tools[0]", "not-built"),
        ]
    );
    let names: Vec<&str> = laid.look.keys().map(String::as_str).collect();
    assert_eq!(names, ["character", "density", "knob.atlas.tone", "scene"]);
}

#[test]
fn the_changes_name_each_place_with_what_was_and_what_will_be() {
    let (before, after) = (laid(vec![]), lay(&product(), &Overlay::parse(FULL.as_bytes()).unwrap()));
    assert!(changes(&after, &after).is_empty());
    let there = changes(&before, &after);
    let places: Vec<&str> = there.iter().map(|change| change.place.as_str()).collect();
    assert_eq!(
        places,
        [
            "keymap.global.Ctrl+Shift+F",
            "keymap.global.F8",
            "layouts.#order",
            "layouts.mine",
            "router[0].Global.Ctrl+Shift+KeyF",
            "router[0].Global.F9",
            "theme.character",
            "theme.density",
            "theme.knob.atlas.contrast",
            "theme.override.atlas.state.stale",
            "theme.scale",
            "theme.scene",
            "theme.theme",
        ]
    );
    assert_eq!(there[0].before, Value::Null);
    assert_eq!(there[0].after.get("command").and_then(Value::as_str), Some("display.frame.toggle"));
    // The way back is the same places with the two sides exchanged.
    for (there, back) in there.iter().zip(changes(&after, &before)) {
        assert_eq!((&there.place, &there.before, &there.after), (&back.place, &back.after, &back.before));
    }
}

#[test]
fn the_products_description_is_read_as_strictly_as_the_overlay() {
    let fault = Product::parse(PRODUCT.replace("\"scale\": [0.5, 4]", "\"scale\": 4").as_bytes()).unwrap_err();
    assert_eq!((fault.path.as_str(), fault.message.as_str()), ("theme.scale", "expected a list"));
    assert_eq!(Product::parse(FULL.as_bytes()).unwrap_err().reason, Reason::Foreign);
}

#[test]
fn undo_on_every_declared_keyboard_layout_cannot_be_shadowed_in_any_context() {
    // On French AZERTY, Ctrl+'z' (session.undo) is Ctrl+KeyW and Ctrl+Alt+'z' (desk.undo) is Ctrl+Alt+KeyW.
    for context in ["editor", "global-view", "local-view", "preview", "global"] {
        for (key, row) in [("Ctrl+W", "session.undo"), ("Ctrl+Alt+W", "desk.undo")] {
            for command in ["help.open", ""] {
                let after = laid(vec![bound(key, context, command)]);
                assert_eq!(dropped(&after), [("keymap[0]", "kept-key")], "{key} in {context}");
                assert_eq!(after.dropped[0].message, format!("{key} stays with {row}"));
            }
        }
    }
}

#[test]
fn unbinding_a_router_only_key_moves_the_digest_and_appears_in_changes() {
    let before = laid(vec![]);
    let after = laid(vec![bound("F9", "global", "")]);
    assert!(after.dropped.is_empty());
    assert!(routed(&after, "F9").is_empty());
    assert_ne!(after.digest, before.digest, "unbinding F9 changed the router");
    let diff = changes(&before, &after);
    assert_eq!(diff.len(), 1);
    assert_eq!(diff[0].place, "router[0].Global.F9");
    assert_eq!(diff[0].before.get("command").and_then(Value::as_str), Some("keyboard.toggle"));
    assert_eq!(diff[0].after, Value::Null);
}

#[test]
fn preview_changes_cover_router_arguments_and_layout_order() {
    let before = laid(vec![]);
    let after = laid(vec![bound("Left", "global", "camera.rotate")]);
    assert_ne!(before.digest, after.digest, "binding Left without an argument removed the router binding");
    let diff = changes(&before, &after);
    let places: Vec<&str> = diff.iter().map(|c| c.place.as_str()).collect();
    assert_eq!(places, ["keymap.global.Left", "router[0].Global.ArrowLeft"]);
    assert_eq!(diff[1].before.get("command").and_then(Value::as_str), Some("camera.rotate"));
    assert!(
        diff[1].before.get("args").and_then(Value::as_array).is_some_and(|a| !a.is_empty()),
        "router change must include built-in arguments"
    );
    assert_eq!(diff[1].after, Value::Null);

    // Swapping two user layouts changes order and digest, so changes() must report layouts.#order.
    let base_layout = Overlay::parse(FULL.as_bytes()).unwrap().layouts.remove(0);
    let a = c600_overlay::Layout { id: "alpha".into(), name: "Alpha".into(), arrangement: base_layout.arrangement.clone() };
    let b = c600_overlay::Layout { id: "beta".into(), name: "Beta".into(), arrangement: base_layout.arrangement };
    let first = lay(&product(), &Overlay { layouts: vec![a.clone(), b.clone()], ..Overlay::default() });
    let second = lay(&product(), &Overlay { layouts: vec![b, a], ..Overlay::default() });
    assert_ne!(first.digest, second.digest);
    let diff = changes(&first, &second);
    assert_eq!(diff.len(), 1);
    assert_eq!(diff[0].place, c600_overlay::LAYOUT_ORDER_PLACE);
    assert_eq!(
        diff[0].before,
        Value::Array(["solve", "learn", "alpha", "beta"].into_iter().map(|s| Value::String(s.into())).collect())
    );
    assert_eq!(
        diff[0].after,
        Value::Array(["solve", "learn", "beta", "alpha"].into_iter().map(|s| Value::String(s.into())).collect())
    );
}

#[test]
fn a_layout_named_order_is_not_hidden_by_layout_order_changes() {
    let base_layout = Overlay::parse(FULL.as_bytes()).unwrap().layouts.remove(0);
    let first_layout = c600_overlay::Layout {
        id: "order".into(),
        name: "Order One".into(),
        arrangement: base_layout.arrangement.clone(),
    };
    let second_layout = c600_overlay::Layout {
        id: "order".into(),
        name: "Order Two".into(),
        arrangement: base_layout.arrangement,
    };
    let first = lay(&product(), &Overlay { layouts: vec![first_layout], ..Overlay::default() });
    let second = lay(&product(), &Overlay { layouts: vec![second_layout], ..Overlay::default() });
    assert_ne!(first.digest, second.digest);
    let diff = changes(&first, &second);
    assert_eq!(diff.len(), 1, "changing layout `order` must produce a change: {diff:?}");
    assert_eq!(diff[0].place, "layouts.order");
    assert_eq!(diff[0].before.get("name").and_then(Value::as_str), Some("Order One"));
    assert_eq!(diff[0].after.get("name").and_then(Value::as_str), Some("Order Two"));
}

#[test]
fn file_previous_field_changes_neither_effective_digest_nor_preview() {
    let base = Overlay::parse(FULL.as_bytes()).unwrap();
    let with_null = Overlay::parse(base.text_with_previous(None).as_bytes()).unwrap();
    let with_sha = Overlay::parse(base.text_with_previous(Some(&"a".repeat(64))).as_bytes()).unwrap();
    let laid_base = lay(&product(), &base);
    let laid_null = lay(&product(), &with_null);
    let laid_sha = lay(&product(), &with_sha);
    assert_eq!(laid_base.digest, laid_null.digest);
    assert_eq!(laid_base.digest, laid_sha.digest);
    assert!(changes(&laid_base, &laid_sha).is_empty());
    assert!(changes(&laid_null, &laid_sha).is_empty());
}
