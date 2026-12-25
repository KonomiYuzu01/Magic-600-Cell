//! CT-EV4-06 on the shell's key map (EV4.3, EV4.4, EV4.7; LP4-8): the shell's map is the checked map the input router
//! uses ([`c600_command::keys`]), and `Shell::bind` runs EV4.7's checks of the whole map before a binding applies:
//! duplicates and the prefix-code property separately in each routing class, and every check under each declared
//! layout, so the DT-M1 US and French counterexample fails under its conflicting layout while US is active. A refused
//! binding leaves the map, and what its keys do, as they were. `c600-input/tests/keymap.rs` runs the same checks on the
//! specs alone. CT-EV4-06 (synthetic, part: the checks through `Shell::bind` on the shell's map; with
//! `c600-input/tests/keymap.rs` the whole by union).
//!
//! The layouts are tables in `c600_command::keys`, not a platform's: none of this is Windows input or IME evidence
//! (CT-EV4-05 stays a windows test). No assertion reads a refusal's detail text.
//!
//! K2 P1: the default map is also compared row by row with the frozen design's (ADR-D01,
//! `tools/looklab/data/design/keymap.json`).

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use c600_command::keys::keymap::{bindable, Guard};
use c600_command::keys::{default_specs, Arg, BindingSpec, ChordIntent, KeyMap, Layout, RoutingClass};
use c600_command::{
    code, CommandLayer, HeadlessFrames, Kind, MemoryStore, Overlay, Receipt, Secret, Shell, Status, Table,
};
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;

use RoutingClass::{Global, List, Text};

const SECRET: [u8; 32] = [7; 32];
const TOGGLE: &str = "keyboard.toggle";

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn kernel() -> Arc<Kernel> {
    static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    KERNEL
        .get_or_init(|| match Kernel::load(&repository().join("assets")) {
            Ok(kernel) => Arc::new(kernel),
            Err(error) => panic!("the model in assets/ does not load: {error}"),
        })
        .clone()
}

fn word(letters: &[i64]) -> Value {
    json::parse(format!(r#"[{{"kind": "word", "moves": {letters:?}}}]"#).as_bytes()).unwrap()
}

struct Fixture {
    layer: CommandLayer,
    shell: Shell,
    frames: HeadlessFrames,
}

fn fixture() -> Fixture {
    let k = kernel();
    let (start, protected) = (k.solved(), k.protected_set(&[]).unwrap());
    let layer =
        CommandLayer::new(k, Table::h08(), Secret::fixed(SECRET), MemoryStore::default(), "s1", start, protected);
    Fixture { layer, shell: Shell::new(Secret::fixed(SECRET), "shell"), frames: HeadlessFrames::new() }
}

impl Fixture {
    /// Previews, presents and commits `letters` by the shell's keys.
    fn commit(&mut self, letters: &[i64]) {
        self.shell.draft = Some(c600_command::word_draft(&word(letters)));
        let receipt = self.press("Ctrl+Enter").unwrap();
        let Status::Running(id) = receipt.status else { panic!("preview not admitted: {:?}", receipt.status) };
        self.layer.run_jobs();
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
        let receipt = self.press("Ctrl+Shift+Enter").unwrap();
        assert!(matches!(receipt.status, Status::Committed(_)), "{:?}", receipt.status);
    }

    fn press(&mut self, sequence: &str) -> Result<Receipt, c600_command::Error> {
        self.shell.press(&mut self.layer, sequence, false).map(|receipt| receipt.expect("not a repeat"))
    }

    /// Binds `spec`, expecting a refusal with `code`, and checks that the map stayed as it was.
    fn refused(&mut self, spec: BindingSpec, expected: &str) {
        let before = self.shell.keymap().clone();
        let error = self.shell.bind(spec).unwrap_err();
        assert_eq!(error.code, expected);
        assert_eq!(self.shell.keymap(), &before, "a refused binding changes nothing");
    }
}

fn spec(sequence: &[&str], class: RoutingClass, row: &str) -> BindingSpec {
    BindingSpec::new(sequence, class, row, vec![])
}

/// CT-EV4-06, one map (EV4.7; LP4-8): the shell starts on the router's draft default map under US QWERTY, declared
/// with French AZERTY, so the key route and the router resolve the same chords to the same rows; an applied map under
/// AZERTY moves undo to the key that types `z` there.
#[test]
fn the_shell_and_the_router_share_one_checked_map() {
    let mut f = fixture();
    assert_eq!(f.shell.keymap(), &KeyMap::default_for("us-qwerty").unwrap());
    assert_eq!(f.shell.keymap().specs(), default_specs().as_slice());
    assert_eq!(f.shell.keymap().declared(), ["us-qwerty", "fr-azerty"]);

    f.commit(&[1]);
    f.commit(&[2]);
    let undone = f.press("Ctrl+'z'").unwrap();
    assert!(matches!(undone.status, Status::Committed(_)), "a character intent resolves under the active layout");
    f.shell.apply_keymap(KeyMap::default_for("fr-azerty").unwrap());
    assert_eq!(f.press("Ctrl+KeyZ").unwrap_err().code, code::UNKNOWN_ROW, "KeyZ types `w` on AZERTY");
    let undone = f.press("Ctrl+KeyW").unwrap();
    assert!(matches!(undone.status, Status::Committed(_)), "{:?}", undone.status);
}

/// CT-EV4-06, duplicates (EV4.3, EV4.7): a chord sequence the map binds in one routing class is refused there with
/// `EV4:input.binding_conflict`, in the global class and in the list class alike, and the same sequence binds in
/// another class. A second binding of a whole prefix-group sequence is a duplicate, not a prefix conflict.
#[test]
fn duplicates_fail_per_routing_class() {
    let mut f = fixture();
    f.refused(spec(&["F9"], Global, "display.frame.toggle"), code::BINDING_CONFLICT);
    f.refused(spec(&["ArrowUp"], List, "object.inspect"), code::BINDING_CONFLICT);
    f.refused(spec(&["Ctrl+KeyG", "KeyF"], Global, TOGGLE), code::BINDING_CONFLICT);
    f.refused(spec(&["Ctrl+'z'"], Global, TOGGLE), code::BINDING_CONFLICT);
    f.shell.bind(spec(&["F9"], List, "list.move")).unwrap();
    f.shell.bind(spec(&["F2"], Global, TOGGLE)).unwrap();
    f.refused(spec(&["F2"], Global, "display.frame.toggle"), code::BINDING_CONFLICT);
    assert_eq!(f.shell.keymap().bindings().len(), default_specs().len() + 2);
}

/// CT-EV4-06, the prefix-code property (EV4.7): a complete binding that is also a prefix of another sequence in its
/// routing class is refused with `EV4:input.binding_prefix_conflict`, whichever is bound first; in another class the
/// same chord binds. A binding with no chord is a prefix of every sequence. The key route resolves a whole bound
/// sequence and refuses a bare prefix group.
#[test]
fn a_complete_binding_that_is_also_a_prefix_fails_per_routing_class() {
    let mut f = fixture();
    f.refused(spec(&["Ctrl+KeyG"], Global, TOGGLE), code::BINDING_PREFIX_CONFLICT);
    f.refused(spec(&["F9", "KeyA"], Global, "display.frame.toggle"), code::BINDING_PREFIX_CONFLICT);
    f.refused(spec(&[], Global, TOGGLE), code::BINDING_PREFIX_CONFLICT);
    f.shell.bind(spec(&["Ctrl+KeyG"], List, "list.move")).unwrap();

    assert_eq!(f.press("Ctrl+KeyG").unwrap_err().code, code::UNKNOWN_ROW, "a prefix group alone binds no row");
    let group = f.press("Ctrl+KeyG KeyF").unwrap();
    assert_eq!(group.status.code(), Some(code::ROW_NOT_BUILT), "the group's row reached the layer");
}

/// CT-EV4-06, under each declared layout (EV4.7; DT-M1 Q2 (b) and K5): a physical chord that a character intent of the
/// map resolves onto under a declared layout is refused with `EV4:input.binding_layout_mismatch` while another layout is
/// active, since the conflict is reported before the map applies under any of them. The DT-M1 US and French
/// counterexample: `Shift+KeyQ` by position and `A` by character are two chords on US QWERTY and one on French
/// AZERTY. A character that one declared layout does not type (`é` on US QWERTY) is refused the same way.
#[test]
fn the_us_and_french_counterexample_fails_under_its_conflicting_layout() {
    let mut f = fixture();
    f.refused(spec(&["Ctrl+KeyW"], Global, TOGGLE), code::BINDING_LAYOUT_MISMATCH);
    f.shell.bind(spec(&["Shift+KeyQ"], Global, TOGGLE)).unwrap();
    f.refused(spec(&["'A'"], Global, "display.frame.toggle"), code::BINDING_LAYOUT_MISMATCH);
    f.refused(spec(&["Ctrl+'é'"], Global, "display.frame.toggle"), code::BINDING_LAYOUT_MISMATCH);

    // Declared for US alone, the same pair binds: the conflict is AZERTY's.
    let us = KeyMap::apply(&default_specs(), &[Layout::US], "us-qwerty").unwrap();
    f.shell.apply_keymap(us);
    f.shell.bind(spec(&["Shift+KeyQ"], Global, TOGGLE)).unwrap();
    f.shell.bind(spec(&["'A'"], Global, "display.frame.toggle")).unwrap();
}

/// A refused binding leaves what the keys do (EV4.7): after the refusals, undo is still bound to its chord and undoes,
/// and Escape still closes the transient layer and never cancels the presented preview (DT-M1 C4): the cancel key
/// does.
#[test]
fn a_refused_binding_leaves_what_the_keys_do() {
    let mut f = fixture();
    f.commit(&[1]);
    f.refused(spec(&["Ctrl+KeyZ"], Global, TOGGLE), code::BINDING_LAYOUT_MISMATCH);
    f.refused(spec(&["Escape"], Global, "operation.preview.cancel"), code::BINDING_CONFLICT);
    let undone = f.press("Ctrl+KeyZ").unwrap();
    assert!(matches!(undone.status, Status::Committed(_)), "{:?}", undone.status);

    f.shell.draft = Some(c600_command::word_draft(&word(&[3])));
    let preview = f.press("Ctrl+Enter").unwrap();
    let Status::Running(id) = preview.status else { panic!("{:?}", preview.status) };
    f.layer.run_jobs();
    f.frames.present(&mut f.shell, &mut f.layer, id).unwrap();
    let escape = f.press("Escape").unwrap();
    assert_eq!(escape.status.code(), Some(code::ROW_NOT_BUILT), "Escape reaches `transient.close`");
    assert!(f.shell.presented().is_some(), "Escape cancels no preview");
    let cancel = f.press("Ctrl+Shift+Backspace").unwrap();
    assert!(matches!(cancel.status, Status::Completed(_)), "{:?}", cancel.status);
}

/// The shell's key route resolves only what it holds itself (EV4.3): a binding whose relative name needs the router's
/// focus, grip or menu is refused before any envelope with `KN5:input.argument_form`, and nothing reaches the layer; a
/// binding with a fixed absolute argument sends it as bound.
#[test]
fn the_key_route_refuses_a_name_only_the_router_resolves() {
    let mut f = fixture();
    let before = f.shell.sent.len();
    assert_eq!(f.press("KeyQ").unwrap_err().code, code::ARGUMENT_FORM, "a grip slot is the router's");
    assert_eq!(f.press("KeyJ").unwrap_err().code, code::ARGUMENT_FORM, "a menu item is the router's");
    assert_eq!(f.shell.sent.len(), before, "no envelope was sent");
    let zoom = vec![
        ("view", Arg::Fixed(Value::String("global".into()))),
        ("scale", Arg::Fixed(json::object([("step", Value::Int(2))]))),
    ];
    f.shell.bind(BindingSpec::new(&["F2"], Global, "camera.zoom", zoom)).unwrap();
    f.press("F2").unwrap();
    assert_eq!(f.shell.sent.len(), before + 1);
}

/// The design's rows whose key does something else here, each `context key: design's row / this map's`, held until the
/// change that lets them follow the design. The design is binding (ADR-D01); none of these is a decision to differ.
///
/// - `Ctrl+Enter` outside the editor and `Ctrl+Shift+Enter` in it: this map's global `Ctrl+Enter` is the product's only
///   preview key and a text field keeps a commit row's key (DT-M1 C4), so the two need rows of the text class, which the
///   router does not read yet (`c600-input/src/router.rs`), and the LP3 oracle's key route (`c600-lp3-oracle`) presses
///   the chords as they are.
/// - `L`: `TWIST_KEYS`' third key, which the shell, the session fixtures and the LX-4 runner name.
/// - `Q`, `W`, `E`, `R`: the draft's four grip slots; the design picks a grip by pointing.
/// - `Escape`, `Left` and `Right` in a preview: this map has no preview context; its own keys are Ctrl+Shift+Backspace
///   and Alt with the arrows.
const HELD: [&str; 11] = [
    "global W: radial.workspace / grip.select",
    "global-view R: view.reset / grip.select",
    "local-view R: view.local.configure / grip.select",
    "global-view L: view.local / operation.phase.append_twist, twist.apply",
    "global Ctrl+Enter: operation.execute / operation.preview",
    "editor Ctrl+Shift+Enter: operation.execute / the text field",
    "preview Escape: operation.preview.cancel / transient.close",
    "preview Left: view.preview.scrub / camera.rotate",
    "preview Right: view.preview.scrub / camera.rotate",
    "global E: target.current.set / grip.select",
    "global Q: input.destination.set / grip.select",
];

/// The design's rows whose key is free here.
const ABSENT: [&str; 25] = [
    "global F1: help.open",
    "global Space: command.find",
    "global Shift+Slash: help.open",
    "global 1: workspace.set",
    "global 2: workspace.set",
    "global 3: workspace.set",
    "global 4: workspace.set",
    "global 5: workspace.set",
    "global F: workspace.set",
    "global M: workspace.set",
    "global T: theme.select",
    "global D: density.preset.set",
    "global-view V: radial.view",
    "local-view V: radial.view",
    "local-view G: view.global",
    "global F6: theme.select",
    "global A: buffer.assign",
    "global B: buffer.assign",
    "global H: target.frame.set",
    "global N: target.next.activate",
    "global Shift+N: target.next.set",
    "global Alt+N: target.next.clear",
    "global P: operation.phase.select",
    "global U: operation.phase.edit",
    "global Y: intent.set",
];

/// K2 P1, item 6: every row of the design's key map has its row here, or stands in one of the two lists above. A row
/// that starts to differ fails, and so does one that starts to agree while it is still listed. `J` agrees: with the
/// draft as the input's destination it is the design's `operation.phase.append_twist`, and a live session's twist
/// otherwise (DT-M1 C4).
#[test]
fn the_default_map_follows_the_design_row_by_row() {
    let file = repository().join("tools/looklab/data/design/keymap.json");
    let design = json::parse(&std::fs::read(file).expect("the design's key map")).expect("JSON");
    let field = |row: &Value, name: &str| row.get(name).and_then(Value::as_str).expect("a text").to_owned();
    let map = KeyMap::default_for("us-qwerty").unwrap();
    let rows_of = |chord: &str, class: RoutingClass| {
        let chord = ChordIntent::parse(chord).and_then(|chord| chord.resolve(&Layout::US)).expect("a chord");
        let of = |spec: &&BindingSpec| {
            spec.context == class
                && spec.sequence.len() == 1
                && spec.sequence[0].resolve(&Layout::US).as_ref() == Some(&chord)
        };
        let mut rows: Vec<String> = map.specs().iter().filter(of).map(|spec| spec.command.clone()).collect();
        rows.sort();
        rows.dedup();
        rows
    };
    let (mut held, mut absent, mut agreed) = (Vec::new(), Vec::new(), 0);
    for row in design.get("bindings").and_then(Value::as_array).expect("the design's rows") {
        let (key, context, command) = (field(row, "key"), field(row, "context"), field(row, "command"));
        let (modifiers, last) = key.rsplit_once('+').map_or(("", key.as_str()), |(modifiers, last)| (modifiers, last));
        let code = match last {
            "Left" | "Right" => format!("Arrow{last}"),
            _ if last.len() > 1 => last.to_owned(),
            _ if last.as_bytes()[0].is_ascii_digit() => format!("Digit{last}"),
            _ => format!("Key{last}"),
        };
        let chord = if modifiers.is_empty() { code } else { format!("{modifiers}+{code}") };
        let mut rows = if context == "editor" { rows_of(&chord, Text) } else { Vec::new() };
        if rows.is_empty() {
            rows = rows_of(&chord, Global);
            // DT-M1 C4: a text field keeps the key of a commit row.
            if context == "editor" && rows == ["operation.execute"] {
                rows = vec!["the text field".to_owned()];
            }
        }
        if rows.contains(&command) {
            agreed += 1;
            continue;
        }
        match rows.is_empty() {
            true => absent.push(format!("{context} {key}: {command}")),
            false => held.push(format!("{context} {key}: {command} / {}", rows.join(", "))),
        }
    }
    assert_eq!(held, HELD, "the rows that differ from the design");
    assert_eq!(absent, ABSENT, "the design's rows without a key here");
    assert_eq!(agreed, 7, "Escape, undo and redo of both histories, the editor's Ctrl+Enter, and J");
}

// ----- the keys that no script changes (K2, package C2) -----

const LAYOUTS: [Layout; 2] = [Layout::US, Layout::FRENCH];

fn guard(specs: &[BindingSpec]) -> Guard {
    Guard::new(&Table::h08().with_drafts(), [specs], ["command.find", "settings.show"], &LAYOUTS)
}

/// The bindings of the shipped map that a script may not touch: those of the commit rows' families, of the twists and
/// grips, and of the rows that the host names.
fn kept(specs: &[BindingSpec]) -> Vec<BindingSpec> {
    let guard = guard(specs);
    let kept: Vec<BindingSpec> = specs.iter().filter(|spec| guard.keeps_row(&spec.command)).cloned().collect();
    assert!(kept.len() > 10 && kept.len() < specs.len(), "{} of {}", kept.len(), specs.len());
    kept
}

/// The guard comes from the command table and the map alone. It holds every commit row with its family, so the previews
/// and their cancel, undo and redo; every row that a grip, a slot or a destination is bound to; and every row that the
/// host names. No kept key is taken away, moved or led elsewhere, and only a view row is a target.
#[test]
fn protected_targets_and_chords_are_immutable() {
    let (table, specs) = (Table::h08().with_drafts(), default_specs());
    let guard = guard(&specs);
    for row in table.rows().filter(|row| row.kind == Kind::Commit) {
        assert!(guard.keeps_row(&row.id) && !bindable(&table, &row.id), "{}", row.id);
    }
    for row in ["session.undo", "session.redo", "layout.undo", "operation.preview.cancel", "grip.next", "twist.apply"] {
        assert!(guard.keeps_row(row), "{row}");
    }
    for spec in &specs {
        let destined = spec.destination.is_some();
        assert!(!destined || guard.keeps_row(&spec.command), "{}", spec.command);
        for layout in &LAYOUTS {
            let first = spec.sequence[0].resolve(layout).unwrap();
            assert!(!guard.keeps_row(&spec.command) || guard.keeper(&first).is_some(), "{}", spec.command);
        }
    }

    let kept = kept(&specs);
    assert_eq!(guard.same_routes(&specs, &specs), Ok(()));
    for spec in &kept {
        let without: Vec<BindingSpec> = specs.iter().filter(|other| *other != spec).cloned().collect();
        assert!(guard.same_routes(&specs, &without).is_err(), "{} taken away", spec.command);
        let mut moved = without.clone();
        moved.push(BindingSpec { sequence: vec![ChordIntent::parse("Ctrl+Alt+Shift+F11").unwrap()], ..spec.clone() });
        assert!(guard.same_routes(&specs, &moved).is_err(), "{} moved", spec.command);
        let mut led = without;
        led.push(BindingSpec { command: TOGGLE.into(), args: vec![], destination: None, ..spec.clone() });
        assert!(guard.same_routes(&specs, &led).is_err(), "{} led elsewhere", spec.command);
    }

    // The targets: a stored view row with no required argument, and a language-defined view with no capability.
    let mut table = table;
    table
        .register_overlay("tool.full.see", Kind::View, &[], Overlay { module: "m".into(), entry: "see".into() })
        .unwrap();
    let cell = [("cell", "CellId")];
    table
        .register_overlay("tool.full.ask", Kind::View, &cell, Overlay { module: "m".into(), entry: "ask".into() })
        .unwrap();
    assert!(bindable(&table, "tool.full.see") && !bindable(&table, "tool.full.ask"));
    assert!(!bindable(&table, "no.such.row") && !bindable(&table, "theme.select"));
    for row in table.rows().filter(|row| bindable(&table, &row.id)) {
        assert!(matches!(row.kind, Kind::Query | Kind::View) && !row.takes_token(), "{}", row.id);
    }
}

/// A second key for a kept row, a kept key as a whole sequence of another row, and a kept key as the first of a longer
/// sequence are refused, in every routing class: nothing a script binds is reached through a kept key or before it.
#[test]
fn aliases_and_prefixes_cannot_shadow_protected_routes() {
    let specs = default_specs();
    let guard = guard(&specs);
    let with = |spec: BindingSpec| [specs.clone(), vec![spec]].concat();
    let free = ChordIntent::parse("Ctrl+Alt+Shift+F11").unwrap();
    assert_eq!(guard.same_routes(&specs, &with(spec(&["Ctrl+Alt+Shift+F11"], Global, TOGGLE))), Ok(()));
    for held in kept(&specs) {
        let alias = BindingSpec { sequence: vec![free.clone()], ..held.clone() };
        assert!(guard.same_routes(&specs, &with(alias)).is_err(), "{}: a second key", held.command);
        let captured = BindingSpec {
            sequence: held.sequence[..1].to_vec(),
            command: TOGGLE.into(),
            args: vec![],
            destination: None,
            ..held.clone()
        };
        let longer = BindingSpec { sequence: [held.sequence.clone(), vec![free.clone()]].concat(), ..captured.clone() };
        for shadow in [captured, longer] {
            assert!(guard.same_routes(&specs, &with(shadow)).is_err(), "{}: its key", held.command);
        }
        // In another routing class the checks pass, and the kept first chord refuses it.
        for layout in &LAYOUTS {
            assert!(guard.keeper(&held.sequence[0].resolve(layout).unwrap()).is_some(), "{}", held.command);
        }
    }
}

/// The kept keys are those of every declared layout: the key that types a kept row's character on AZERTY is kept while
/// US QWERTY is in use, and a map that breaks a route under one declared layout only is refused.
#[test]
fn all_declared_layouts_preserve_routing() {
    let specs = default_specs();
    let guard = guard(&specs);
    let mut differ = 0;
    for held in kept(&specs) {
        let chords: Vec<_> = LAYOUTS.iter().map(|layout| held.sequence[0].resolve(layout).unwrap()).collect();
        differ += usize::from(chords[0] != chords[1]);
        for chord in &chords {
            assert!(guard.keeper(chord).is_some(), "{}", held.command);
            let sequence = vec![ChordIntent::Physical(*chord)];
            let shadow =
                BindingSpec { sequence, command: TOGGLE.into(), args: vec![], destination: None, ..held.clone() };
            let after = [specs.clone(), vec![shadow]].concat();
            assert!(guard.same_routes(&specs, &after).is_err(), "{} at {chord}", held.command);
        }
    }
    assert!(differ > 0, "the declared layouts put a kept character on different keys");
}
