//! The key map: recorded bindings, EV4.7's checks and the draft default map.
//!
//! A [`BindingSpec`] records each chord as a physical key code or, for DT-M1 Q2 (b)'s office chords only, as a
//! character with its modifiers. [`KeyMap::apply`] checks the specs under every declared layout and resolves them under
//! the active one; any finding refuses the whole map before it applies, so the shell and the router keep their
//! previous map. [`KeyMap::bind`] checks the map with one more spec in the same way (LP4-8). [`Guard`] holds the keys
//! that a solver's script does not change (K2's package C2).

use std::collections::{BTreeMap, BTreeSet};

use c600_kernel::json::{self, Value};

use crate::keys::binding::{Arg, Binding, Destination, RoutingClass};
use crate::keys::chord::{Chord, Mods};
use crate::keys::context::field_takes;
use crate::keys::layout::Layout;
use crate::table::{layer_row, Kind, Table};

/// The codes the key-map checks raise: EV4.3's three, each an active row of chapter 13 ([`crate::code`]).
pub mod code {
    /// Two bindings resolve to the same chord sequence in one routing class. As a draft reading, also a binding that
    /// conflicts with the keys its routing class takes itself (EV4.4): a capture-class binding, a text-class binding of
    /// a key that a text field keeps or of a prefix group, or a list-class binding to a row other than navigation,
    /// inspection and O9's row copy.
    pub use crate::receipt::code::BINDING_CONFLICT;
    /// A binding recorded by character does not resolve under a declared layout, or two bindings collide only through
    /// that resolution, or the active layout is not declared.
    pub use crate::receipt::code::BINDING_LAYOUT_MISMATCH;
    /// A complete binding is also a prefix of another sequence in its routing class, or has no chord at all.
    pub use crate::receipt::code::BINDING_PREFIX_CONFLICT;
}

/// The rows a list-class binding may name: navigation, inspection and O9's row copy (DT-M1 fix-first item 2).
pub const LIST_ROWS: [&str; 3] = ["list.move", "object.inspect", "list.row.copy"];

/// One chord of a recorded binding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChordIntent {
    /// A physical chord, the portable form (K5).
    Physical(Chord),
    /// A character with its modifiers, resolved under a declared layout (Q2 (b)).
    Character { mods: Mods, character: char },
}

impl ChordIntent {
    /// Parses a physical chord (`Ctrl+Shift+Enter`) or a character intent (`Ctrl+'z'`).
    pub fn parse(text: &str) -> Option<ChordIntent> {
        match text.find('\'') {
            None => Chord::parse(text).map(ChordIntent::Physical),
            Some(at) => {
                let mods = Mods::parse(text[..at].strip_suffix('+').unwrap_or(&text[..at]))?;
                let mut chars = text[at..].strip_prefix('\'')?.strip_suffix('\'')?.chars();
                let character = chars.next()?;
                chars.next().is_none().then_some(ChordIntent::Character { mods, character })
            }
        }
    }

    pub fn resolve(&self, layout: &Layout) -> Option<Chord> {
        match self {
            ChordIntent::Physical(chord) => Some(*chord),
            ChordIntent::Character { mods, character } => layout.resolve(*mods, *character),
        }
    }
}

/// A binding as recorded, before a layout resolves it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BindingSpec {
    pub sequence: Vec<ChordIntent>,
    pub context: RoutingClass,
    pub command: String,
    pub args: Vec<(String, Arg)>,
    pub destination: Option<Destination>,
}

impl BindingSpec {
    /// A spec from chord texts ([`ChordIntent::parse`]); panics on a text that does not parse.
    pub fn new(sequence: &[&str], context: RoutingClass, command: &str, args: Vec<(&str, Arg)>) -> BindingSpec {
        BindingSpec {
            sequence: sequence
                .iter()
                .map(|text| ChordIntent::parse(text).unwrap_or_else(|| panic!("`{text}` is not a chord")))
                .collect(),
            context,
            command: command.to_owned(),
            args: args.into_iter().map(|(name, arg)| (name.to_owned(), arg)).collect(),
            destination: None,
        }
    }

    /// The same spec, serving one destination only.
    pub fn only(mut self, destination: Destination) -> BindingSpec {
        self.destination = Some(destination);
        self
    }

    /// Whether any chord is recorded by character.
    pub fn by_character(&self) -> bool {
        self.sequence.iter().any(|c| matches!(c, ChordIntent::Character { .. }))
    }

    fn resolve(&self, layout: &Layout) -> Option<Vec<Chord>> {
        self.sequence.iter().map(|intent| intent.resolve(layout)).collect()
    }

    fn label(&self) -> String {
        let chords: Vec<String> = self
            .sequence
            .iter()
            .map(|intent| match intent {
                ChordIntent::Physical(chord) => chord.to_string(),
                ChordIntent::Character { mods, character } => format!("{mods}'{character}'"),
            })
            .collect();
        format!("{} -> {}", chords.join(", "), self.command)
    }
}

/// One finding of the key-map checks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub code: &'static str,
    /// The declared layout the finding holds under; `None` when it holds under every layout.
    pub layout: Option<&'static str>,
    /// The indices of the specs involved.
    pub specs: Vec<usize>,
    pub detail: String,
}

/// EV4.7's checks: the class rule, then, under every declared layout, resolution, duplicates and the prefix-code
/// property, each separately within one routing class.
pub fn check(specs: &[BindingSpec], declared: &[Layout], active: &str) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut add = |finding: Finding| {
        if !findings.contains(&finding) {
            findings.push(finding);
        }
    };
    if !declared.iter().any(|layout| layout.id() == active) {
        add(Finding {
            code: code::BINDING_LAYOUT_MISMATCH,
            layout: None,
            specs: Vec::new(),
            detail: format!("the active layout `{active}` is not declared"),
        });
    }
    for (i, spec) in specs.iter().enumerate() {
        // A field keeps every key without Ctrl, Alt or Meta, the ones it edits with under any declared layout, and no
        // group open, so a text-class binding is one other chord.
        let texts = |chord: Chord| !chord.mods.command() || declared.iter().any(|layout| field_takes(chord, layout));
        let refused = match spec.context {
            RoutingClass::Capture => true,
            RoutingClass::Text => {
                spec.sequence.len() > 1
                    || declared.iter().filter_map(|layout| spec.sequence.first()?.resolve(layout)).any(texts)
            }
            RoutingClass::List => !LIST_ROWS.contains(&spec.command.as_str()),
            RoutingClass::Global => false,
        };
        if refused {
            add(Finding {
                code: code::BINDING_CONFLICT,
                layout: None,
                specs: vec![i],
                detail: format!("`{}` conflicts with the keys the {:?} class takes itself", spec.label(), spec.context),
            });
        }
        if spec.sequence.is_empty() {
            add(Finding {
                code: code::BINDING_PREFIX_CONFLICT,
                layout: None,
                specs: vec![i],
                detail: format!("`{}` has no chord, so it is a prefix of every sequence", spec.label()),
            });
        }
    }
    for layout in declared {
        let resolved: Vec<Option<Vec<Chord>>> = specs.iter().map(|spec| spec.resolve(layout)).collect();
        for (i, spec) in specs.iter().enumerate() {
            if resolved[i].is_none() {
                add(Finding {
                    code: code::BINDING_LAYOUT_MISMATCH,
                    layout: Some(layout.id()),
                    specs: vec![i],
                    detail: format!("`{}` does not resolve under {}", spec.label(), layout.id()),
                });
            }
        }
        for i in 0..specs.len() {
            for j in i + 1..specs.len() {
                let (a, b) = (&specs[i], &specs[j]);
                let (Some(x), Some(y)) = (&resolved[i], &resolved[j]) else { continue };
                if a.context != b.context || x.is_empty() || y.is_empty() {
                    continue;
                }
                let dependent = a.by_character() || b.by_character();
                let at = dependent.then_some(layout.id());
                if x == y {
                    let overlap = match (a.destination, b.destination) {
                        (Some(p), Some(q)) => p == q,
                        _ => true,
                    };
                    if !overlap {
                        continue;
                    }
                    let found = match a.sequence == b.sequence {
                        true => code::BINDING_CONFLICT,
                        false => code::BINDING_LAYOUT_MISMATCH,
                    };
                    add(Finding {
                        code: found,
                        layout: at,
                        specs: vec![i, j],
                        detail: format!("`{}` and `{}` take the same chords", a.label(), b.label()),
                    });
                } else if x.starts_with(y) || y.starts_with(x) {
                    add(Finding {
                        code: code::BINDING_PREFIX_CONFLICT,
                        layout: at,
                        specs: vec![i, j],
                        detail: format!("`{}` and `{}`: a complete binding is also a prefix", a.label(), b.label()),
                    });
                }
            }
        }
    }
    findings
}

/// An applied key map: the bindings resolved under the active layout, after [`check`] found nothing, with the specs
/// and the declared layouts they were checked under, so that a later edit is checked against the whole map.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyMap {
    layout: Layout,
    layouts: Vec<Layout>,
    declared: Vec<&'static str>,
    specs: Vec<BindingSpec>,
    bindings: Vec<Binding>,
}

impl KeyMap {
    /// Checks `specs` under every declared layout and resolves them under `active`. Any finding refuses the map.
    pub fn apply(specs: &[BindingSpec], declared: &[Layout], active: &str) -> Result<KeyMap, Vec<Finding>> {
        let findings = check(specs, declared, active);
        if !findings.is_empty() {
            return Err(findings);
        }
        let layout = *declared.iter().find(|layout| layout.id() == active).expect("the check saw the active layout");
        let bindings = specs
            .iter()
            .map(|spec| Binding {
                sequence: spec.resolve(&layout).expect("the check resolved every spec"),
                context: spec.context,
                command: spec.command.clone(),
                args: spec.args.clone(),
                layout: spec.by_character().then_some(layout.id()),
                destination: spec.destination,
            })
            .collect();
        Ok(KeyMap {
            layout,
            layouts: declared.to_vec(),
            declared: declared.iter().map(Layout::id).collect(),
            specs: specs.to_vec(),
            bindings,
        })
    }

    /// The draft default map under `active`, declared for US QWERTY and French AZERTY.
    pub fn default_for(active: &str) -> Result<KeyMap, Vec<Finding>> {
        KeyMap::apply(&default_specs(), &[Layout::US, Layout::FRENCH], active)
    }

    /// This map with `spec` added, checked whole under the same declared layouts and resolved under the same active
    /// layout (EV4.7): a duplicate or prefix conflict in `spec`'s routing class, or a layout conflict under any declared
    /// layout, refuses it with the findings, and this map stays as it was.
    pub fn bind(&self, spec: BindingSpec) -> Result<KeyMap, Vec<Finding>> {
        let mut specs = self.specs.clone();
        specs.push(spec);
        KeyMap::apply(&specs, &self.layouts, self.layout.id())
    }

    /// The active layout.
    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    pub fn declared(&self) -> &[&'static str] {
        &self.declared
    }

    /// The specs as recorded, in order; [`KeyMap::bindings`] holds them resolved, in the same order.
    pub fn specs(&self) -> &[BindingSpec] {
        &self.specs
    }

    pub fn bindings(&self) -> &[Binding] {
        &self.bindings
    }
}

/// The keys and the rows that no script changes (K2's package C2; draft), read from the command table and from key maps,
/// so that no key is named here. A row is guarded when it is of the family (the part of its ID before the first dot) of
/// a commit row or of a row that a map binds to a grip slot, the current grip, an item of the twist menu or one input
/// destination, and when the host names it. A guarded row's keys are the first chords of its sequences under every
/// declared layout, and the ones the host adds with [`Guard::keep`], such as the held seats'.
#[derive(Clone, Debug)]
pub struct Guard {
    families: BTreeSet<String>,
    rows: BTreeSet<String>,
    chords: BTreeMap<Chord, String>,
    layouts: Vec<Layout>,
}

impl Guard {
    /// The guard of `table` and of every one of `maps`, with `rows` guarded too.
    pub fn new<'a>(
        table: &Table,
        maps: impl IntoIterator<Item = &'a [BindingSpec]>,
        rows: impl IntoIterator<Item = &'a str>,
        layouts: &[Layout],
    ) -> Guard {
        let mechanical = |spec: &&BindingSpec| {
            let twists = |arg: &Arg| {
                matches!(arg, Arg::SlotCap(_) | Arg::SlotFrame(_) | Arg::GripCap | Arg::MenuItem(_) | Arg::Phase)
            };
            spec.destination.is_some() || spec.args.iter().any(|(_, arg)| twists(arg))
        };
        let specs: Vec<&BindingSpec> = maps.into_iter().flatten().collect();
        let commits = table.rows().filter(|row| row.kind == Kind::Commit).map(|row| row.id.as_str());
        let bound = specs.iter().copied().filter(mechanical).map(|spec| spec.command.as_str());
        let mut guard = Guard {
            families: commits.chain(bound).map(|row| family(row).to_owned()).collect(),
            rows: rows.into_iter().map(str::to_owned).collect(),
            chords: BTreeMap::new(),
            layouts: layouts.to_vec(),
        };
        for spec in specs.into_iter().filter(|spec| guard.keeps_row(&spec.command)).collect::<Vec<_>>() {
            for layout in layouts {
                if let Some(chord) = spec.sequence.first().and_then(|intent| intent.resolve(layout)) {
                    guard.keep(chord, &spec.command);
                }
            }
        }
        guard
    }

    /// Guards `chord` for `row`, unless another row keeps it already.
    pub fn keep(&mut self, chord: Chord, row: &str) {
        self.chords.entry(chord).or_insert_with(|| row.to_owned());
    }

    /// Whether the keys of `row` are guarded, and no script binds a key to it.
    pub fn keeps_row(&self, row: &str) -> bool {
        self.rows.contains(row) || self.families.contains(family(row))
    }

    /// The row that keeps `chord`, in every context.
    pub fn keeper(&self, chord: &Chord) -> Option<&str> {
        self.chords.get(chord).map(String::as_str)
    }

    /// Whether `after` passes the key-map checks under every declared layout and leads each guarded row's keys where
    /// `before` leads them. The reason, otherwise.
    pub fn same_routes(&self, before: &[BindingSpec], after: &[BindingSpec]) -> Result<(), String> {
        let active = self.layouts.first().map_or("", Layout::id);
        if let Some(finding) = check(after, &self.layouts, active).into_iter().next() {
            return Err(finding.detail);
        }
        let guarded = |specs: &[BindingSpec]| -> Vec<BindingSpec> {
            specs.iter().filter(|spec| self.keeps_row(&spec.command)).cloned().collect()
        };
        let (before, after) = (guarded(before), guarded(after));
        for (some, all) in [(&before, &after), (&after, &before)] {
            if let Some(spec) = some.iter().find(|spec| !all.contains(spec)) {
                return Err(format!("the keys of {} stay as they are", spec.command));
            }
        }
        Ok(())
    }
}

fn family(row: &str) -> &str {
    row.split('.').next().unwrap_or(row)
}

/// Whether a script may bind a key to `row` of `table`, as far as the row tells: a stored view row that takes no
/// required argument, or a row that a language module registered with no argument and no capability granted, and never a
/// row that the command layer builds itself. [`Guard`] says which of them it keeps.
pub fn bindable(table: &Table, row: &str) -> bool {
    let Some(found) = table.row(row).filter(|_| !layer_row(row)) else { return false };
    let bare = found.arguments.values().all(|ty| ty.ends_with('?'));
    let shown = match table.language_defined(row) {
        true => matches!(found.kind, Kind::Query | Kind::View) && found.grants.is_empty(),
        false => found.kind == Kind::View && !found.job,
    };
    bare && shown
}

fn int(n: i64) -> Value {
    Value::Int(n)
}

/// The draft twist keys: each key, and Shift with it, types one item of the pinned twist menu as an exact KN3.7
/// request ([`Arg::MenuItem`]; see the crate's drafts). Under the I_a menu's order these are, at every cap c, the
/// half-turn `[2c+1]` (item 1, its own inverse), the third-turn `[2c+2]` (item 2, inverse item 5) and the third-turn
/// `[2c+1, 2c+2]` (item 3, inverse item 9).
pub const TWIST_KEYS: [(&str, u64, u64); 3] = [("KeyJ", 1, 1), ("KeyK", 2, 5), ("KeyL", 3, 9)];

fn camera(axis: &str, step: i64) -> Value {
    json::object([(axis, int(step))])
}

/// The draft default map. G6 has no keymap table yet; each choice here is a draft (see the crate's drafts), except the
/// commit keys, which ADR-D03.32 sets.
pub fn default_specs() -> Vec<BindingSpec> {
    use Arg::*;
    use RoutingClass::{Global, List as ListClass, Text};
    let view = || Fixed(Value::String("global".into()));
    let mut specs = vec![
        // A focused list or view: the arrows, Enter to inspect and O9's number keys (EV4.4). Tab is focus movement
        // inside the shell and has no row.
        BindingSpec::new(&["ArrowUp"], ListClass, "list.move", vec![("list", List), ("entry", ListEntry(-1))]),
        BindingSpec::new(&["ArrowLeft"], ListClass, "list.move", vec![("list", List), ("entry", ListEntry(-1))]),
        BindingSpec::new(&["ArrowDown"], ListClass, "list.move", vec![("list", List), ("entry", ListEntry(1))]),
        BindingSpec::new(&["ArrowRight"], ListClass, "list.move", vec![("list", List), ("entry", ListEntry(1))]),
        BindingSpec::new(&["Enter"], ListClass, "object.inspect", vec![("object", Selected)]),
        // The global map.
        BindingSpec::new(&["Ctrl+Enter"], Global, "operation.execute", vec![("preview", PresentedPreview)]),
        BindingSpec::new(
            &["Ctrl+Shift+Backspace"],
            Global,
            "operation.preview.cancel",
            vec![("preview", PresentedPreview)],
        ),
        // The editor (ADR-D03.32): there the commit key is Ctrl+Shift+Enter, and Ctrl+Enter previews the draft.
        BindingSpec::new(&["Ctrl+Shift+Enter"], Text, "operation.execute", vec![("preview", PresentedPreview)]),
        BindingSpec::new(&["Ctrl+Enter"], Text, "operation.preview", vec![("draft", Draft)]),
        BindingSpec::new(&["Ctrl+'z'"], Global, "session.undo", vec![("hint", UndoHint)]),
        BindingSpec::new(&["Ctrl+'y'"], Global, "session.redo", vec![("hint", RedoHint)]),
        // ADR-D01.14 (owner, 31 December 2026): the keys of the desk's history, by character as undo and redo are (Q2
        // (b)). The layout history has no key.
        BindingSpec::new(&["Ctrl+Alt+'z'"], Global, "desk.undo", vec![("hint", DeskUndoHint)]),
        BindingSpec::new(&["Ctrl+Alt+'y'"], Global, "desk.redo", vec![("hint", DeskRedoHint)]),
        BindingSpec::new(&["Escape"], Global, "transient.close", vec![]),
        BindingSpec::new(&["F9"], Global, "keyboard.toggle", vec![]),
        BindingSpec::new(&["Ctrl+KeyG", "KeyF"], Global, "display.frame.toggle", vec![]),
        BindingSpec::new(&["Ctrl+KeyG", "KeyI"], Global, "twist.inverse.toggle", vec![]),
        BindingSpec::new(
            &["ArrowLeft"],
            Global,
            "camera.rotate",
            vec![("view", view()), ("rotation", Fixed(camera("yaw", -1)))],
        ),
        BindingSpec::new(
            &["ArrowRight"],
            Global,
            "camera.rotate",
            vec![("view", view()), ("rotation", Fixed(camera("yaw", 1)))],
        ),
        BindingSpec::new(
            &["ArrowUp"],
            Global,
            "camera.rotate",
            vec![("view", view()), ("rotation", Fixed(camera("pitch", -1)))],
        ),
        BindingSpec::new(
            &["ArrowDown"],
            Global,
            "camera.rotate",
            vec![("view", view()), ("rotation", Fixed(camera("pitch", 1)))],
        ),
        BindingSpec::new(
            &["Equal"],
            Global,
            "camera.zoom",
            vec![("view", view()), ("scale", Fixed(camera("step", 1)))],
        ),
        BindingSpec::new(
            &["Minus"],
            Global,
            "camera.zoom",
            vec![("view", view()), ("scale", Fixed(camera("step", -1)))],
        ),
        BindingSpec::new(
            &["Alt+ArrowLeft"],
            Global,
            "view.preview.scrub",
            vec![("preview", PresentedPreview), ("prefix", Scrub(-1)), ("revision", Revision)],
        ),
        BindingSpec::new(
            &["Alt+ArrowRight"],
            Global,
            "view.preview.scrub",
            vec![("preview", PresentedPreview), ("prefix", Scrub(1)), ("revision", Revision)],
        ),
    ];
    for (n, key) in ["Digit1", "Digit2", "Digit3", "Digit4", "Digit5", "Digit6", "Digit7", "Digit8", "Digit9", "Digit0"]
        .iter()
        .enumerate()
    {
        specs.push(BindingSpec::new(
            &[*key],
            ListClass,
            "list.row.copy",
            vec![("result", ListResult), ("object", ListRow(n + 1))],
        ));
    }
    for (slot, key) in ["KeyQ", "KeyW", "KeyE", "KeyR"].iter().enumerate() {
        specs.push(BindingSpec::new(
            &[*key],
            Global,
            "grip.select",
            vec![("cap", SlotCap(slot)), ("frame", SlotFrame(slot))],
        ));
    }
    for (key, forward, inverse) in TWIST_KEYS {
        for (chord, item) in [(key.to_owned(), forward), (format!("Shift+{key}"), inverse)] {
            specs.push(
                BindingSpec::new(
                    &[chord.as_str()],
                    Global,
                    "twist.apply",
                    vec![("cap", GripCap), ("rotation", MenuItem(item))],
                )
                .only(Destination::Live),
            );
            specs.push(
                BindingSpec::new(
                    &[chord.as_str()],
                    Global,
                    "operation.phase.append_twist",
                    vec![("cap", GripCap), ("rotation", MenuItem(item)), ("phase", Phase)],
                )
                .only(Destination::Draft),
            );
        }
    }
    specs
}
