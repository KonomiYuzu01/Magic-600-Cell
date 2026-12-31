//! P4-02, one press and one operation: the commit keys of ADR-D03.32, the one table of the places where a key may be
//! pressed, and what a press may commit.
//!
//! The window hands over, with each key, where the focus was and which preview was on the screen
//! ([`c600_command::keys::Pressed`]). A posted key, a clicked button and a typed row all end in [`Shell::prepare`] and
//! [`Shell::send`]. Synthetic presses and headless frames: no Windows or input evidence.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use c600_command::keys::keymap::{bindable, Guard};
use c600_command::keys::{default_specs, Arg, BindingSpec, KeyMap, Layout, OnScreen, Place, Pressed, RoutingClass};
use c600_command::{
    code, CommandLayer, Error, HeadlessFrames, Kind, MemoryStore, Overlay, Provenance, Receipt, Secret, Shell, Status,
    Table,
};
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;

use RoutingClass::{Global, List, Text};

const PREVIEW: &str = "operation.preview";
const EXECUTE: &str = "operation.execute";
const COMMIT: &str = "Ctrl+Enter";
const IN_EDITOR: &str = "Ctrl+Shift+Enter";
const TOOL: &str = "tool.count.run";
const SECRET: [u8; 32] = [7; 32];

fn kernel() -> Arc<Kernel> {
    static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
    let load = || Arc::new(Kernel::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")).unwrap());
    KERNEL.get_or_init(load).clone()
}

/// A provenance reader that accepts every block.
struct Reader;

impl Provenance for Reader {
    fn check(&self, _block: &[u8]) -> Result<(), Error> {
        Ok(())
    }

    fn admit(&self, _block: &[u8]) -> Result<(), Error> {
        Ok(())
    }
}

struct Fixture {
    layer: CommandLayer,
    shell: Shell,
    frames: HeadlessFrames,
}

fn fixture() -> Fixture {
    let k = kernel();
    let (start, protected) = (k.solved(), k.protected_set(&[]).unwrap());
    let store = MemoryStore::default();
    let mut layer = CommandLayer::new(k, Table::h08(), Secret::fixed(SECRET), store, "s1", start, protected);
    layer.register_overlay(TOOL, Kind::Query, &[], tool()).unwrap();
    Fixture { layer, shell: Shell::new(Secret::fixed(SECRET), "shell"), frames: HeadlessFrames::new() }
}

fn tool() -> Overlay {
    Overlay { module: "count".into(), entry: "run".into() }
}

fn at(place: Place) -> Pressed {
    Pressed::at(place)
}

/// A press outside the text fields while `preview` was on the screen.
fn seeing(preview: OnScreen) -> Pressed {
    Pressed { preview, ..Pressed::at(Place::View) }
}

fn args(id: u64) -> Value {
    json::object([("preview", Value::Int(id as i64))])
}

impl Fixture {
    fn press(&mut self, chord: &str, pressed: Pressed) -> Result<Receipt, Error> {
        self.shell.press_at(&mut self.layer, chord, false, pressed).map(|receipt| receipt.expect("not a repeat"))
    }

    fn held(&mut self, chord: &str, pressed: Pressed) -> Option<Receipt> {
        self.shell.press_at(&mut self.layer, chord, true, pressed).expect("a held key is dropped, not refused")
    }

    /// Builds the preview of `letters`; no frame shows it yet.
    fn build(&mut self, letters: &[i64]) -> u64 {
        let recipe = json::parse(format!(r#"[{{"kind": "word", "moves": {letters:?}}}]"#).as_bytes()).unwrap();
        let receipt = self.shell.invoke(&mut self.layer, PREVIEW, c600_command::draft_args(&recipe)).unwrap();
        let Status::Running(id) = receipt.status else { panic!("{:?}", receipt.status) };
        assert_eq!(self.layer.run_jobs(), 1);
        id
    }

    fn show(&mut self, id: u64) {
        self.frames.present(&mut self.shell, &mut self.layer, id).unwrap();
    }

    fn shown(&mut self, letters: &[i64]) -> u64 {
        let id = self.build(letters);
        self.show(id);
        id
    }

    fn commits(&self) -> usize {
        self.layer.store().log.len()
    }

    /// The row that `chord` leads to from `place`: by its receipt, or by the reason the shell gives for a name that
    /// only the router resolves. `None` for a key that is not bound there.
    fn leads(&mut self, chord: &str, pressed: Pressed) -> Option<String> {
        let sent = self.shell.sent.len();
        match self.press(chord, pressed) {
            Err(error) if error.code == code::UNKNOWN_ROW => None,
            Err(error) if error.code == code::ARGUMENT_FORM => {
                Some(error.detail.split('`').nth(1).unwrap_or(&error.detail).to_owned())
            }
            Err(error) if error.code == code::NO_FRESH_PREVIEW => Some(EXECUTE.to_owned()),
            Err(error) => panic!("{chord}: {error:?}"),
            Ok(receipt) => {
                assert_eq!(self.shell.sent.len(), sent + 1);
                match receipt.status {
                    Status::Refused(error) => error.detail.split('`').nth(1).map(str::to_owned),
                    other => panic!("{chord}: {other:?}"),
                }
            }
        }
    }
}

/// ADR-D03.32: outside the editor Ctrl+Enter raises `operation.execute`; inside it Ctrl+Shift+Enter does, and
/// Ctrl+Enter previews. `operation.preview.commit` has no key.
#[test]
fn the_default_commit_keys_are_the_designs() {
    let specs = default_specs();
    let bound = |chord: &str, class: RoutingClass| -> Vec<&str> {
        let key = BindingSpec::new(&[chord], class, "", vec![]).sequence;
        specs.iter().filter(|s| s.context == class && s.sequence == key).map(|s| s.command.as_str()).collect()
    };
    assert_eq!(bound(COMMIT, Global), [EXECUTE]);
    assert_eq!(bound(COMMIT, Text), [PREVIEW]);
    assert_eq!(bound(IN_EDITOR, Text), [EXECUTE]);
    assert!(bound(IN_EDITOR, Global).is_empty(), "no second commit key outside the editor");
    assert!(specs.iter().all(|spec| spec.command != "operation.preview.commit"));
    for active in ["us-qwerty", "fr-azerty"] {
        KeyMap::default_for(active).unwrap();
    }
}

/// The one table: which classes act where the key was pressed, and in which order. A text field keeps its own keys and
/// a commit row's global key (DT-M1 C4); with no place a press reaches the global map alone, as before.
#[test]
fn one_table_says_what_acts_where_a_key_was_pressed() {
    let mut f = fixture();
    let none = Pressed::default();
    let mut rows = |chord: &str| -> Vec<Option<String>> {
        [none, at(Place::Editor), at(Place::Field), at(Place::View), at(Place::Panel)]
            .into_iter()
            .map(|pressed| f.leads(chord, pressed))
            .collect()
    };
    let row = |name: &str| Some(name.to_owned());
    let (execute, toggle, camera) = (row(EXECUTE), row("keyboard.toggle"), row("camera.rotate"));
    // From the left: no place, the editor, a field, a view, a panel.
    assert_eq!(rows(IN_EDITOR), [None, execute.clone(), None, None, None]);
    assert_eq!(rows("F9"), [toggle.clone(), toggle.clone(), toggle.clone(), toggle.clone(), toggle]);
    assert_eq!(rows("ArrowUp"), [camera.clone(), None, None, camera, row("list.move")]);
    assert_eq!(rows("KeyJ"), [row("twist.apply"), None, None, row("twist.apply"), row("twist.apply")]);
    // The editor's Ctrl+Enter previews: with no draft the shell stops there, before anything is sent.
    let commit = [COMMIT; 4].map(|chord| chord.to_owned());
    let places = [none, at(Place::Field), at(Place::View), at(Place::Panel)];
    let led: Vec<_> = commit.iter().zip(places).map(|(chord, pressed)| f.leads(chord, pressed)).collect();
    assert_eq!(led, [execute.clone(), None, execute.clone(), execute]);
    let error = f.press(COMMIT, at(Place::Editor)).unwrap_err();
    assert_eq!((error.code, error.detail.as_str()), (code::ARGUMENT_FORM, "the editor holds no draft"));

    for place in Place::ALL {
        assert_eq!(Place::parse(place.name()), Some(place));
    }
    assert_eq!(Place::parse("window"), None);
}

/// A binding of the text class is accepted and acts in the editor alone. The keys that the field takes itself are
/// refused there: a key without Ctrl, Alt or Meta, an editing key, and the clipboard's, select-all's and text undo's.
#[test]
fn a_text_binding_acts_in_the_editor_alone() {
    let mut f = fixture();
    let bind = |f: &mut Fixture, chord: &str, class| f.shell.bind(BindingSpec::new(&[chord], class, TOOL, vec![]));
    bind(&mut f, "Ctrl+KeyR", Text).expect("a text binding");
    let before = f.shell.keymap().clone();
    for taken in ["KeyR", "Shift+Enter", "F2", "Ctrl+Backspace", "Ctrl+Shift+ArrowLeft", "Ctrl+KeyV", "Ctrl+'z'"] {
        assert_eq!(bind(&mut f, taken, Text).unwrap_err().code, code::BINDING_CONFLICT, "{taken}");
    }
    assert_eq!(bind(&mut f, "Ctrl+KeyQ", Text).unwrap_err().code, code::BINDING_CONFLICT, "select-all on AZERTY");
    let group = BindingSpec::new(&["Ctrl+KeyK", "Ctrl+KeyR"], Text, TOOL, vec![]);
    assert_eq!(f.shell.bind(group).unwrap_err().code, code::BINDING_CONFLICT, "a field keeps no group open");
    assert_eq!(bind(&mut f, "Ctrl+KeyR", RoutingClass::Capture).unwrap_err().code, code::BINDING_CONFLICT);
    assert_eq!(f.shell.keymap(), &before);

    for pressed in [Pressed::default(), at(Place::Field), at(Place::View), at(Place::Panel)] {
        assert_eq!(f.press("Ctrl+KeyR", pressed).unwrap_err().code, code::UNKNOWN_ROW, "{pressed:?}");
    }
    let ran = f.press("Ctrl+KeyR", at(Place::Editor)).unwrap();
    assert!(matches!(ran.status, Status::Running(_)), "{:?}", ran.status);
}

/// A posted key, a clicked button and a typed row reach one admission. Each commits the preview that it names, once;
/// whatever is sent for it afterwards, by any route, commits nothing.
#[test]
fn three_routes_reach_one_admission_with_one_token() {
    type Route = fn(&mut Fixture, u64) -> Result<Receipt, Error>;
    let key: Route = |f, id| f.press(COMMIT, seeing(OnScreen::Preview(id)));
    let editor: Route =
        |f, id| f.press(IN_EDITOR, Pressed { preview: OnScreen::Preview(id), ..Pressed::at(Place::Editor) });
    let button: Route = |f, id| f.shell.invoke(&mut f.layer, EXECUTE, args(id));
    let typed: Route = |f, id| {
        let line = format!(r#"{{"preview": {id}}}"#);
        f.shell.invoke(&mut f.layer, EXECUTE, json::parse(line.as_bytes()).unwrap())
    };
    let mut settled = Vec::new();
    for route in [key, editor, button, typed] {
        let mut f = fixture();
        let id = f.shown(&[1, 2]);
        let receipt = route(&mut f, id).unwrap();
        assert!(matches!(receipt.status, Status::Committed(_)), "{:?}", receipt.status);
        settled.push((receipt.command, receipt.request, receipt.status));
        for again in [key, editor, button, typed] {
            let refused = again(&mut f, id);
            let code = refused.map_or_else(|error| error.code, |receipt| receipt.status.code().expect("a refusal"));
            assert_eq!(code, code::NO_FRESH_PREVIEW);
        }
        assert_eq!(f.commits(), 1);
    }
    assert!(settled.windows(2).all(|pair| pair[0] == pair[1]), "one admission, one receipt: {settled:?}");
}

/// A press authorises the operation that was on the screen, or nothing: a button that still shows an older preview and
/// a key pressed over it are refused when another preview has come after it, and the new one stays uncommitted.
#[test]
fn a_press_never_commits_another_preview_than_the_one_it_saw() {
    let mut f = fixture();
    let old = f.shown(&[1]);
    let ended = f.shell.invoke(&mut f.layer, "operation.preview.cancel", args(old)).unwrap();
    assert!(matches!(ended.status, Status::Completed(_)), "{:?}", ended.status);
    let new = f.shown(&[2]);
    assert_ne!(old, new);
    let button = f.shell.invoke(&mut f.layer, EXECUTE, args(old)).unwrap();
    assert_eq!(button.status.code(), Some(code::TOKEN_MISMATCH));
    let key = f.press(COMMIT, seeing(OnScreen::Preview(old))).unwrap_err();
    assert_eq!(key.code, code::NO_FRESH_PREVIEW);
    assert_eq!(f.commits(), 0);
}

/// A key pressed before the preview was shown is refused with that reason. Nothing is sent and nothing is kept: when
/// the preview is on the screen, only a new press commits.
#[test]
fn a_key_pressed_before_the_preview_was_shown_is_refused_and_not_kept() {
    let mut f = fixture();
    let id = f.build(&[1]);
    // Not shown at all: refused at once.
    let early = f.press(COMMIT, seeing(OnScreen::Nothing)).unwrap_err();
    assert_eq!((early.code, early.detail.as_str()), (code::NO_FRESH_PREVIEW, "no presented preview"));
    f.show(id);
    let sent = f.shell.sent.len();
    // Pressed before the frame, routed after it.
    for (chord, place) in [(COMMIT, Place::View), (IN_EDITOR, Place::Editor), ("Ctrl+Shift+Backspace", Place::View)] {
        let late = f.press(chord, Pressed { preview: OnScreen::Nothing, ..Pressed::at(place) }).unwrap_err();
        let reason = "the key was pressed before this preview was shown";
        assert_eq!((late.code, late.detail.as_str()), (code::NO_FRESH_PREVIEW, reason), "{chord}");
    }
    assert_eq!((f.shell.sent.len(), f.commits(), f.layer.run_jobs()), (sent, 0, 0), "nothing was sent or kept");
    assert_eq!(f.shell.presented().map(|preview| preview.id), Some(id), "the preview stays");

    let receipt = f.press(COMMIT, seeing(OnScreen::Preview(id))).unwrap();
    assert!(matches!(receipt.status, Status::Committed(_)), "{:?}", receipt.status);
}

/// A held key commits once, also when the next preview comes onto the screen while it is still down.
#[test]
fn a_held_commit_key_commits_once() {
    for (chord, place) in [(COMMIT, Place::View), (IN_EDITOR, Place::Editor)] {
        let mut f = fixture();
        let mut id = f.shown(&[1]);
        let pressed = |id| Pressed { preview: OnScreen::Preview(id), ..Pressed::at(place) };
        assert!(matches!(f.press(chord, pressed(id)).unwrap().status, Status::Committed(_)));
        let sent = f.shell.sent.len();
        assert_eq!(f.held(chord, pressed(id)), None);
        assert_eq!(f.shell.sent.len(), sent);
        id = f.shown(&[2]);
        for _ in 0..3 {
            assert_eq!(f.held(chord, pressed(id)), None);
        }
        assert_eq!(f.commits(), 1, "{chord}");
    }
}

/// Never: a key steps another history than its own (ADR-D01.14). `Ctrl+Alt+Z` and `Ctrl+Alt+Y` are the desk's, whatever
/// was done last; `Ctrl+Z` and `Ctrl+Y` are the moves'; and no key is the layout history's.
#[test]
fn each_history_goes_by_its_own_keys() {
    let commands: Vec<String> = default_specs().iter().map(|spec| spec.command.clone()).collect();
    assert!(!commands.iter().any(|row| row.starts_with("layout.")), "{commands:?}");
    let mut f = fixture();
    let write = |f: &mut Fixture, n: i64| {
        let fields = [
            ("payload", Value::Array(vec![Value::Int(n)])),
            ("provenance", Value::String("block".into())),
            ("record", Value::String("w".into())),
        ];
        let receipt = f.shell.invoke(&mut f.layer, "workspace.set", json::object(fields)).unwrap();
        assert!(matches!(receipt.status, Status::Completed(_)), "{:?}", receipt.status);
    };
    f.layer.set_provenance(Box::new(Reader));
    let id = f.shown(&[1]);
    f.shell.invoke(&mut f.layer, "operation.execute", json::object([("preview", Value::Int(id as i64))])).unwrap();
    let turned = f.layer.revision().digest.clone();
    write(&mut f, 1);
    write(&mut f, 2);
    let held = |f: &Fixture| f.layer.record("w").map(|value| value.payload.canonical());
    let mut press = |keys: &str| {
        let receipt = f.press(keys, at(Place::View));
        let done = receipt.as_ref().is_ok_and(|receipt| matches!(receipt.status, Status::Committed(_)));
        (done, held(&f), f.layer.revision().digest == turned)
    };
    let is = |record: Option<&str>| record.map(str::to_owned);
    // The moves go back and forward beneath the two edits, and the edits beside the moves.
    assert_eq!(press("Ctrl+KeyZ"), (true, is(Some("[2]")), false));
    assert_eq!(press("Ctrl+Alt+KeyZ"), (true, is(Some("[1]")), false));
    assert_eq!(press("Ctrl+KeyY"), (true, is(Some("[1]")), true));
    assert_eq!(press("Ctrl+Alt+KeyZ"), (true, None, true));
    assert_eq!(press("Ctrl+Alt+KeyZ"), (false, None, true), "nothing is left on the desk, and the commit stays");
    assert_eq!(press("Ctrl+Alt+KeyY"), (true, is(Some("[1]")), true));
    assert_eq!(press("Ctrl+Alt+KeyY"), (true, is(Some("[2]")), true));
    assert_eq!(press("Ctrl+Alt+KeyY"), (false, is(Some("[2]")), true));
}

/// An overlay's own binding goes through the same table, and none of the rows that the command layer builds itself can
/// be an overlay's: no entry serves one, and no script binds a key to one.
#[test]
fn an_overlay_takes_none_of_the_layers_own_rows() {
    let table = Table::h08().with_drafts();
    let ids: Vec<String> = table.rows().map(|row| row.id.clone()).collect();
    let own = |id: &String| {
        let served = table.clone().serve_row(id, tool()).map(|_| ());
        served.is_err_and(|error| error.code == code::OVERLAY_ROW_CONFLICT)
    };
    let rows: Vec<&String> = ids.iter().filter(|id| own(id)).collect();
    assert!(rows.len() > 30, "{}", rows.len());
    let taken: Vec<&&String> = rows.iter().filter(|id| bindable(&table, id)).collect();
    assert!(taken.is_empty(), "a script binds a key to {taken:?}");

    // A tool's key in the editor's place cannot stand before the commit key, nor take it away.
    let layouts = [Layout::US, Layout::FRENCH];
    let specs = default_specs();
    let guard = Guard::new(&table, [specs.as_slice()], [], &layouts);
    for chord in [COMMIT, IN_EDITOR] {
        let key = BindingSpec::new(&[chord], Text, TOOL, vec![]);
        let without = specs.iter().filter(|spec| spec.context != Text || spec.sequence != key.sequence);
        let taking: Vec<BindingSpec> = without.cloned().chain([key.clone()]).collect();
        assert!(guard.same_routes(&specs, &taking).is_err(), "{chord}");
        let resolved = key.sequence[0].resolve(&Layout::US).unwrap();
        assert!(guard.keeper(&resolved).is_some(), "{chord} is kept in every class");
    }

    // The same tool under the same chord in two classes: the place decides, by the table alone.
    let mut f = fixture();
    let fixed = vec![("view", Arg::Fixed(Value::String("global".into()))), ("scale", Arg::Fixed(args(1)))];
    f.shell.bind(BindingSpec::new(&["Ctrl+KeyR"], Global, "camera.zoom", fixed)).unwrap();
    f.shell.bind(BindingSpec::new(&["Ctrl+KeyR"], Text, TOOL, vec![])).unwrap();
    assert_eq!(f.leads("Ctrl+KeyR", at(Place::Field)).as_deref(), Some("camera.zoom"));
    assert_eq!(f.leads("Ctrl+KeyR", at(Place::View)).as_deref(), Some("camera.zoom"));
    assert!(matches!(f.press("Ctrl+KeyR", at(Place::Editor)).unwrap().status, Status::Running(_)));
    assert!(f.shell.bind(BindingSpec::new(&["Ctrl+KeyR"], List, TOOL, vec![])).is_err(), "a list's rows are its own");
}
