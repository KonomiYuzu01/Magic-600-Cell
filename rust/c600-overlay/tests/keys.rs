//! A set of keys as a file (ADR-D01.74): written, checked and read in.

mod common;

use c600_command::customisation::{Change, Origin, OverlayStep};
use c600_command::keys::default_specs;
use c600_kernel::json::{self, Value};
use c600_overlay::{
    check_keys, content, lay, name_of, one_each, own_set, plan_keys, step, with_parts, Binding, KeySet, Overlay,
    Product, Reason, KEYS_MAX_BYTES,
};
use common::{FULL, PRODUCT};

/// The product with the router's own keys, the two shipped keys that close something, and rows of more kinds.
fn product() -> Product {
    let mut product = Product::parse(PRODUCT.as_bytes()).unwrap();
    product.router = vec![default_specs(), default_specs()];
    product.keymap.extend([
        binding("global", "Escape", "transient.close"),
        binding("preview", "Escape", "operation.preview.cancel"),
        binding("editor", "F4", "view.reset"),
    ]);
    product.commands.extend(
        [
            ("transient.close", "view"),
            ("operation.preview.cancel", "workspace"),
            ("grip.next", "view"),
            ("app.exit", "app"),
        ]
        .map(|(row, kind)| (row.to_owned(), kind.to_owned())),
    );
    product
}

fn binding(context: &str, key: &str, command: &str) -> Binding {
    Binding { key: key.into(), context: context.into(), command: command.into(), argument: None, label: None }
}

fn set(name: &str, bindings: &[Binding]) -> KeySet {
    KeySet { name: name.into(), bindings: bindings.to_vec() }
}

fn full() -> Overlay {
    Overlay::parse(FULL.as_bytes()).unwrap()
}

/// The counts of the check, and what it refuses as `key: why`.
fn checked(current: &Overlay, set: &KeySet) -> ((usize, usize, usize), Vec<String>) {
    let found = check_keys(&product(), current, set);
    let refused = found.refused.iter().map(|one| format!("{}: {}", one.key, one.why)).collect();
    ((found.new, found.changed, found.lost), refused)
}

const SUM: &str = "3f2c0f0cb0a5b9d5e0b2c1b7a0a4f1de3f2c0f0cb0a5b9d5e0b2c1b7a0a4f1de";

fn read_in(current: &Overlay, set: &KeySet) -> (Overlay, Change) {
    plan_keys(&product(), current, set, SUM).unwrap()
}

/// The set that comes out goes in again over other keys, and what comes out then has the same bytes.
#[test]
fn a_set_goes_out_and_in_with_the_same_bytes() {
    let product = product();
    let text = own_set(&product, &full(), "Mine").text();
    assert_eq!(
        text,
        r#"{
  "bindings": [
    {"command":"display.frame.toggle","context":"global","key":"Ctrl+Shift+F"},
    {"argument":"next","command":"theme.select","context":"global","key":"F8","label":"Next theme"},
    {"command":"","context":"global","key":"F9"}
  ],
  "format": "600-cell-keys-1",
  "name": "Mine"
}
"#
    );
    let read = KeySet::parse(text.as_bytes()).unwrap();
    assert_eq!(read, set("Mine", &full().keymap));
    let other = Overlay { keymap: vec![binding("global", "F7", "help.open")], ..Overlay::default() };
    for current in [Overlay::default(), other] {
        let (next, change) = read_in(&current, &read);
        assert_eq!((&next.layouts, &next.theme), (&current.layouts, &current.theme), "only the keys change");
        assert_eq!(own_set(&product, &next, "Mine").text(), text);
        assert_eq!(change.origin, Origin::Keys { name: "Mine".into(), sha256: SUM.into() });
        assert_eq!(change.after.keys().collect::<Vec<_>>(), ["keymap"]);
        // It is what the journal's record can hold and read again.
        assert_eq!(Change::from_payload(&change.to_payload()), Some(change));
    }
    // The keys that came with the program are a set too, and give them back.
    let shipped = KeySet::parse(own_set(&product, &Overlay::default(), "Shipped").text().as_bytes()).unwrap();
    assert_eq!(shipped, set("Shipped", &[]));
    let (next, _) = read_in(&full(), &shipped);
    assert_eq!(next, Overlay { keymap: Vec::new(), ..full() });
}

/// What does not hold in the overlay does nothing, so it is no part of the set that goes out.
#[test]
fn a_set_holds_only_what_is_in_force() {
    let mut current = full();
    current.keymap.push(binding("global", "F6", "no.such.row"));
    current.keymap.push(binding("global", "Ctrl+Shift+F", "help.open"));
    assert_eq!(own_set(&product(), &current, "Mine").bindings, full().keymap);
}

/// The numbers are of the places whose command changes, against the keys in force now.
#[test]
fn the_check_counts_what_changes() {
    let next = |argument: Option<&str>| Binding {
        argument: argument.map(str::to_owned),
        label: argument.map(|_| "Next".to_owned()),
        ..binding("global", "F8", "theme.select")
    };
    // F7 has no command yet, T another one, R in the global view loses its command.
    let mine = set(
        "Mine",
        &[binding("global", "F7", "help.open"), binding("global", "T", "help.open"), binding("global-view", "R", "")],
    );
    assert_eq!(checked(&Overlay::default(), &mine), ((1, 1, 1), vec![]));
    // Over keys of one's own: F8 goes, and so does Ctrl+Shift+F, which are not in the set.
    let mut lost = full();
    lost.keymap.retain(|held| held.key != "F9");
    assert_eq!(checked(&lost, &mine), ((1, 1, 3), vec![]));
    // The keys as they are, a key that is taken away where none is, and another argument of the same row.
    assert_eq!(checked(&full(), &set("Mine", &full().keymap)).0, (0, 0, 0));
    assert_eq!(checked(&Overlay::default(), &set("Mine", &[binding("editor", "F9", "")])).0, (0, 0, 0));
    let (one, other) = (set("One", &[next(Some("next"))]), set("Other", &[next(Some("previous"))]));
    assert_eq!(checked(&read_in(&Overlay::default(), &one).0, &other).0, (0, 1, 0));
    // A key that only the router has counts too.
    let routed = lay(&product(), &Overlay::default());
    let only = ["F2", "F3", "Insert", "Delete", "Tab", "Q"].into_iter().find(|key| {
        !routed.keys.contains_key(&("global".into(), (*key).into()))
            && check_keys(&product(), &Overlay::default(), &set("Off", &[binding("global", key, "")])).lost == 1
    });
    assert!(only.is_some(), "one of the router's keys is not in the window's list");
}

/// Escape, the way into safe mode and the exit stay, in every context and also when the set only takes a key away. The
/// rest of the set can be read in.
#[test]
fn a_set_never_takes_the_ways_out() {
    let ways = [("Escape", "always closes"), ("Shift", "opens safe mode"), ("Alt+F4", "always ends the program")];
    for (key, why) in ways {
        for context in ["global", "global-view", "local-view", "editor", "preview"] {
            for command in ["help.open", "view.reset", "no.such.row", ""] {
                let mine = set("Mine", &[binding(context, key, command), binding("global", "F7", "help.open")]);
                let (counts, refused) = checked(&Overlay::default(), &mine);
                assert_eq!((counts, refused.len()), ((1, 0, 0), 1), "{key} in {context}: {refused:?}");
                assert!(refused[0].starts_with(&format!("{key}: ")) && refused[0].contains(why), "{refused:?}");
                assert_eq!(refused[0].ends_with(&format!(" ({context})")), context != "global", "{refused:?}");
                let (next, _) = read_in(&Overlay::default(), &mine);
                assert_eq!(next.keymap, [binding("global", "F7", "help.open")]);
                let (before, after) = (lay(&product(), &Overlay::default()), lay(&product(), &next));
                let at = (context.to_owned(), key.to_owned());
                assert_eq!(before.keys.get(&at), after.keys.get(&at), "{key} does what it did in {context}");
            }
        }
        // A set of nothing else changes nothing.
        let alone = set("Alone", &[binding("global", key, "help.open")]);
        let why = plan_keys(&product(), &Overlay::default(), &alone, SUM).unwrap_err();
        assert_eq!(why, "your keys are those of Alone already");
    }
    // An overlay by hand may have asked for Escape. It never had it, so a set that is saved has no such entry and the same set
    // changes nothing. Reading another set in takes the entry out of the file, and the way back is whole.
    let mut mine = full();
    mine.keymap.push(binding("editor", "Escape", "help.open"));
    let held = ("editor".to_owned(), "Escape".to_owned());
    assert!(!lay(&product(), &mine).keys.contains_key(&held), "Escape is not taken");
    let mut out = own_set(&product(), &mine, "Mine");
    assert_eq!(out, own_set(&product(), &full(), "Mine"));
    assert_eq!(checked(&mine, &out), ((0, 0, 0), vec![]));
    out.bindings.push(binding("global", "F7", "help.open"));
    assert_eq!(checked(&mine, &out), ((1, 0, 0), vec![]));
    let (next, change) = read_in(&mine, &out);
    let mut whole = full();
    whole.keymap.push(binding("global", "F7", "help.open"));
    assert_eq!(next, whole);
    assert_eq!(step(&product(), &next, &stepped(&change, true), &[]).unwrap().0, mine);
}

/// A binding that does not hold is refused alone, with the overlay's own reason, in the order of the file.
#[test]
fn a_binding_that_does_not_hold_is_refused_alone() {
    let mine = set(
        "Mine",
        &[
            binding("global", "F6", "no.such.row"),
            binding("global", "F7", "help.open"),
            binding("global", "F7", "view.reset"),
            binding("editor", "Esc", "help.open"),
            binding("global", "Space", "help.open"),
            binding("global", "F5", "session.undo"),
            binding("editor", "F7", "view.reset"),
            binding("global", "Ctrl+Z", ""),
        ],
    );
    let (counts, refused) = checked(&Overlay::default(), &mine);
    assert_eq!(counts, (2, 0, 0));
    assert_eq!(
        refused,
        [
            "F6: there is no command no.such.row",
            "F7: F7 is bound twice in global; the first binding holds",
            "Esc: Esc is not a key; expected Ctrl, Alt and Shift in that order, then one key (editor)",
            "Space: Space stays with command.find",
            "F5: session.undo commits, so it keeps its shipped keys",
            "Ctrl+Z: Ctrl+Z stays with session.undo",
        ]
    );
    let (next, _) = read_in(&Overlay::default(), &mine);
    assert_eq!(next.keymap, [binding("global", "F7", "help.open"), binding("editor", "F7", "view.reset")]);
    assert!(lay(&product(), &next).dropped.is_empty(), "what is written holds as a whole");
    // Of two bindings of one place, the second counts when the first does not hold.
    let twice = set("Mine", &[binding("global", "F6", "no.such.row"), binding("global", "F6", "help.open")]);
    assert_eq!(checked(&Overlay::default(), &twice).0, (1, 0, 0));
    assert_eq!(read_in(&Overlay::default(), &twice).0.keymap, [binding("global", "F6", "help.open")]);
}

/// The answer has the brief's form.
#[test]
fn the_answer_of_the_check() {
    let mine = set("Mine", &[binding("global", "F7", "help.open"), binding("global", "Escape", "help.open")]);
    let answer = check_keys(&product(), &Overlay::default(), &mine).json();
    let expected = br#"{"name": "Mine", "new": 1, "changed": 0, "lost": 0, "refused": [
        {"key": "Escape", "why": "Escape always closes what is open, so it stays as it is"}]}"#;
    assert_eq!(answer, json::parse(expected).unwrap());
}

/// A file that breaks the form is refused whole, with its place and without its text.
#[test]
fn a_file_that_breaks_the_form_is_refused_whole() {
    let good = own_set(&product(), &full(), "Mine").text();
    for (from, to, reason, message) in [
        ("600-cell-keys-1", "600-cell-keys-2", Reason::Newer, "this program reads 600-cell-keys-1"),
        ("600-cell-keys-1", "magic600-overlay", Reason::Foreign, "not a set of keys"),
        ("\"format\"", "\"kind\"", Reason::Foreign, "the field `format` is missing"),
        ("\"name\"", "\"title\"", Reason::Damaged, "unknown field"),
        ("\"Mine\"", "\"\"", Reason::Damaged, "expected a text that is not empty"),
        ("\"Mine\"", "\"Mi\\nne\"", Reason::Damaged, "expected one line"),
        ("\"Mine\"", "7", Reason::Damaged, "expected a text"),
        (
            "\"context\":\"global\",\"key\":\"F8\"",
            "\"context\":\"menu\",\"key\":\"F8\"",
            Reason::Damaged,
            "expected one of",
        ),
        ("\"key\":\"F9\"", "\"key\":\"F9\",\"key\":\"F6\"", Reason::Damaged, "given twice"),
        ("\"key\":\"F9\"", "\"chord\":\"F9\"", Reason::Damaged, "unknown field"),
        ("  ],", "  ", Reason::Damaged, "expected `,` or `]`"),
    ] {
        assert!(good.contains(from), "{from}");
        let fault = KeySet::parse(good.replace(from, to).as_bytes()).unwrap_err();
        assert_eq!(fault.reason, reason, "{to}: {fault}");
        assert!(fault.message.contains(message), "{to}: {fault}");
    }
    for bytes in [&b""[..], b"{}", b"[]", b"\xff\xfe", &good.as_bytes()[..good.len() / 2]] {
        assert!(KeySet::parse(bytes).is_err());
    }
    let long = good.replace("\"Mine\"", &format!("\"{}\"", "n".repeat(201)));
    assert!(KeySet::parse(long.as_bytes()).unwrap_err().message.contains("longer than 200"));
}

fn stepped(change: &Change, back: bool) -> OverlayStep {
    OverlayStep { order: 1, action: 1, back, change: change.clone() }
}

/// Reading a set in is one change with its way back and forward, although a script could not bind such keys.
#[test]
fn a_set_that_was_read_in_steps_back_and_forward() {
    let product = product();
    // The file had an entry that was not in force and that goes with the change: its way back has it again.
    let mut current = full();
    current.keymap.push(binding("global", "F6", "no.such.row"));
    let mine =
        set("Mine", &[binding("global", "F7", "operation.preview.cancel"), binding("global-view", "T", "grip.next")]);
    let (next, change) = read_in(&current, &mine);
    assert_eq!((change.base.clone(), change.next.clone()), (content(&current), content(&next)));
    assert_eq!(change.left_out.len(), 1);
    assert_eq!(with_parts(&current, &change.after).as_ref(), Ok(&next));
    let back = step(&product, &next, &stepped(&change, true), &[]).unwrap().0;
    assert_eq!(back, current);
    assert_eq!(step(&product, &back, &stepped(&change, false), &[]).unwrap().0, next);
    // Over other keys the step is refused, as every other one.
    let other = Overlay { keymap: vec![binding("global", "F7", "help.open")], ..full() };
    assert!(step(&product, &other, &stepped(&change, true), &[]).unwrap_err().contains("changed since"));
}

/// The layouts, the look and the own modules stay, whatever the set has.
#[test]
fn a_set_changes_nothing_but_the_keys() {
    let (next, change) = read_in(&full(), &set("Mine", &[binding("global", "F7", "help.open")]));
    assert_eq!(Overlay { keymap: Vec::new(), ..next }, Overlay { keymap: Vec::new(), ..full() });
    assert_eq!((change.before.len(), change.after.len()), (1, 1));
    // The order of the bindings alone is no change.
    let mut turned = full().keymap;
    turned.reverse();
    let same = plan_keys(&product(), &full(), &set("Mine", &turned), SUM);
    assert_eq!(same.unwrap_err(), "your keys are those of Mine already");
}

#[test]
fn a_set_has_the_name_of_its_file() {
    for (file, name) in [
        ("saves/left hand.c600keys", "left hand"),
        ("keys.json", "keys"),
        ("a/b/c.d.json", "c.d"),
        ("folder\\mine.json", "mine"),
        ("a/noending", "noending"),
        ("a/.json", "Keys"),
        ("", "Keys"),
        ("a/x\ny.json", "xy"),
    ] {
        assert_eq!(name_of(file), name, "{file:?}");
        assert!(KeySet::parse(set(name, &[]).text().as_bytes()).is_ok());
    }
    assert_eq!(name_of(&format!("a/{}.json", "ä".repeat(300))).chars().count(), 200);
}

/// The largest file that is read, made to be as slow as it can be, is checked in a bearable time, and whatever is written
/// after it is what holds.
#[test]
fn the_largest_file_is_checked() {
    let mut bindings = Vec::new();
    let row = |i: usize| if i.is_multiple_of(2) { "no.such.row" } else { "session.undo" };
    let mut size = 0;
    for i in 0.. {
        let one = binding("global", &format!("F{}", 5 + i % 8), row(i / 8));
        size += one.key.len() + one.command.len() + 48;
        if size > KEYS_MAX_BYTES - 200 {
            break;
        }
        bindings.push(one);
    }
    let text = set("Large", &bindings).text();
    assert!((KEYS_MAX_BYTES * 9 / 10..=KEYS_MAX_BYTES).contains(&text.len()), "{}", text.len());
    let began = std::time::Instant::now();
    let read = KeySet::parse(text.as_bytes()).unwrap();
    let (counts, refused) = checked(&Overlay::default(), &read);
    assert_eq!((counts, refused.len()), ((0, 0, 0), bindings.len()));
    assert!(began.elapsed().as_secs() < 60, "{:?}", began.elapsed());
}

/// The overlay that a check starts from may have two entries for a place; the reading in leaves one.
#[test]
fn a_file_with_two_entries_for_a_place_is_read_as_the_program_writes_it() {
    let mut twice = full();
    twice.keymap.push(binding("global", "F8", "help.open"));
    let one = one_each(&twice, &lay(&product(), &twice));
    let mine = set("Mine", &[binding("global", "F7", "help.open")]);
    assert_eq!(checked(&twice, &mine), checked(&one, &mine));
    let (_, change) = read_in(&twice, &mine);
    assert_eq!(change.base, content(&one));
    let keys = |value: &Value| value.as_array().unwrap().len();
    assert_eq!((keys(&change.before["keymap"]), keys(&change.after["keymap"])), (3, 1));
}

/// What the window must count as the engine does (`KeySetFile.Lists`, tools/looklab): the shipped keys, the router's own ones
/// beside them, and for each pair of the solver's keys and a file the answer of the check. The window's test reads the same
/// file. `C600_RECORD=1` writes it anew.
#[test]
fn the_recorded_answers_stand() {
    let see = "tool.mine.see";
    let mut product = product();
    product.commands.insert(see.into(), "query".into());
    product.commands.insert("grip.select".into(), "workspace".into());
    let with =
        |of: Binding, argument: &str| Binding { argument: Some(argument.into()), label: Some("Theme".into()), ..of };
    let b = binding;
    let own = vec![b("global", "F8", "help.open"), b("global", "R", "view.reset"), b("global-view", "R", "")];
    let cases: Vec<(Vec<Binding>, Vec<Binding>)> = vec![
        (vec![], vec![]),
        (own.clone(), vec![]),
        (vec![], own.clone()),
        (own.clone(), own.clone()),
        (own.clone(), vec![b("global", "F8", "view.reset"), b("editor", "F4", ""), b("global", "F1", "")]),
        // The same row with another argument, and what the product has there already.
        (vec![], vec![with(b("global", "T", "theme.select"), "previous"), b("global", "F1", "help.open")]),
        // Kept keys and rows, in several places and as an emptied key.
        (
            own,
            vec![
                b("editor", "Escape", "help.open"),
                b("global", "Alt+F4", ""),
                b("global", "Shift", "help.open"),
                b("global", "Ctrl+Z", ""),
                b("preview", "Space", "help.open"),
                b("global", "F7", "session.undo"),
                b("global", "F6", "command.find"),
                b("local-view", "F6", "help.open"),
            ],
        ),
        // What only the engine refuses: a row of the twists, a key that begins another one, and a name that is no key.
        (
            vec![],
            vec![
                b("global", "F7", "grip.select"),
                b("global", "Ctrl+G", "help.open"),
                b("editor", "Esc", "help.open"),
                b("global", "F6", "help.open"),
            ],
        ),
        // Keys that the router has and the window's list does not.
        (vec![], vec![b("global", "Q", "help.open"), b("global", "Up", ""), b("editor", "Q", "help.open")]),
        (
            vec![b("global", "Q", ""), b("global", "W", "help.open")],
            vec![b("global", "W", ""), b("global", "F6", "help.open")],
        ),
        // Keys of the solver's own programs: one that is there, one that is not, and one in a place where none works.
        (
            vec![b("global", "F8", see)],
            vec![b("global", "F7", see), b("global", "F6", "tool.gone.see"), b("editor", "F5", see)],
        ),
        (
            vec![b("global", "F8", see), b("global", "F7", see)],
            vec![b("global", "F7", "help.open"), b("global", "F8", see)],
        ),
    ];
    let list = |of: &[Binding]| Value::Array(of.iter().map(Binding::json).collect());
    let text = |of: &str| Value::String(of.to_owned());
    let answers = cases.iter().map(|(own, file)| {
        let current = Overlay { keymap: own.clone(), ..Overlay::default() };
        let answer = check_keys(&product, &current, &set("Mine", file)).json();
        json::object([("own", list(own)), ("file", list(file)), ("answer", answer)])
    });
    let answers = Value::Array(answers.collect());
    // A key that the router alone has is lost when a set empties it, and the product does not list it.
    let keys = [
        "Left",
        "Right",
        "Up",
        "Down",
        "Alt+Left",
        "Alt+Right",
        "Equal",
        "Minus",
        "Tab",
        "Insert",
        "Delete",
        "Home",
        "End",
    ];
    let plain = (b'A'..=b'Z').chain(b'0'..=b'9').map(|key| char::from(key).to_string());
    let plain = plain.chain((1..=12).map(|n| format!("F{n}"))).chain(keys.map(str::to_owned));
    let routed = plain.flat_map(|key| [key.clone(), format!("Shift+{key}")]).filter(|key| {
        !product.keymap.iter().any(|held| held.context == "global" && held.key == *key)
            && check_keys(&product, &Overlay::default(), &set("Off", &[b("global", key, "")])).lost == 1
    });
    let files =
        ["C:\\keys\\left hand.c600keys", "a/b.c/mine.v2.json", "a/.json", "plain", "a/ .json", "a/tab\there.json"];
    let long = format!("a/{}.json", "\u{1F9CA}".repeat(201));
    let names =
        files.into_iter().chain([long.as_str()]).map(|file| Value::Array(vec![text(file), text(&name_of(file))]));
    let recorded = json::object([
        ("shipped", list(&product.keymap)),
        ("router", Value::Array(routed.map(Value::String).collect())),
        ("cases", answers),
        ("names", Value::Array(names.collect())),
    ]);
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/key-checks.json");
    if std::env::var_os("C600_RECORD").is_some() {
        std::fs::write(&path, recorded.canonical() + "\n").unwrap();
    }
    assert_eq!(json::parse(&std::fs::read(path).unwrap()).unwrap(), recorded);
}
