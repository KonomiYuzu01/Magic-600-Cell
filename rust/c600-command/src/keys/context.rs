//! Where a key was pressed, and what acts there (P4-02; ADR-D03.32).
//!
//! The window hands over two facts with each press ([`Pressed`]), both as they were when the key went down: the place
//! that had the keyboard focus, and the preview that was on the screen. One table ([`TABLE`]) says which routing classes
//! act in each place, for the product's bindings and an overlay's alike. The preview makes a press authorise the
//! operation that the solver saw, or nothing, although a posted key is routed later (`crate::Shell::press_at`).

use crate::keys::binding::{resolve_binding, Destination, Resolution, RoutingClass, RoutingContext};
use crate::keys::chord::{Chord, Key};
use crate::keys::keymap::KeyMap;
use crate::keys::layout::Layout;
use crate::table::{Kind, Table};

/// Where the window had the keyboard focus when a key went down.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Place {
    /// The code editor.
    Editor,
    /// Another text field.
    Field,
    /// A view of the puzzle, or the workspace.
    View,
    /// A panel, whose list takes the navigation keys.
    Panel,
}

impl Place {
    pub const ALL: [Place; 4] = [Place::Editor, Place::Field, Place::View, Place::Panel];

    /// The name the window hands over.
    pub fn name(self) -> &'static str {
        match self {
            Place::Editor => "editor",
            Place::Field => "field",
            Place::View => "view",
            Place::Panel => "panel",
        }
    }

    pub fn parse(name: &str) -> Option<Place> {
        Place::ALL.into_iter().find(|place| place.name() == name)
    }

    /// Whether the place takes text.
    pub fn takes_text(self) -> bool {
        matches!(self, Place::Editor | Place::Field)
    }
}

/// The table: the routing classes that act in a place, the first one before the next. `None` is a press that the window
/// handed over without a place, which reaches the global map alone. In a place that takes text the global map leaves
/// the field its own keys and the keys of the commit rows (DT-M1 C4). A key-capture field records its key and asks no
/// table.
pub const TABLE: [(Option<Place>, &[RoutingClass]); 5] = [
    (None, &[RoutingClass::Global]),
    (Some(Place::Editor), &[RoutingClass::Text, RoutingClass::Global]),
    (Some(Place::Field), &[RoutingClass::Global]),
    (Some(Place::View), &[RoutingClass::Global]),
    (Some(Place::Panel), &[RoutingClass::List, RoutingClass::Global]),
];

/// The preview that was on the screen when a key went down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OnScreen {
    /// The window did not say: a press then means the preview that is presented when it is routed.
    #[default]
    Untold,
    Nothing,
    /// The preview of this ID.
    Preview(u64),
    /// The preview of this ID, before it had been shown for its time (ADR-D01.9): the press can cancel it and commits
    /// nothing, however late it is routed.
    Settling(u64),
}

/// What the window hands over with a press.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pressed {
    pub place: Option<Place>,
    pub preview: OnScreen,
}

impl Pressed {
    /// A press in `place`, with no word on the screen's preview.
    pub fn at(place: Place) -> Pressed {
        Pressed { place: Some(place), preview: OnScreen::Untold }
    }
}

/// Whether a text field takes `chord` itself: a character key, an editing key or Enter without Ctrl, Alt and Meta, an
/// editing key with Ctrl, and Ctrl with the keys that type a, c, v, x, y and z under `layout` (select-all, the
/// clipboard, text undo and redo). The router of `c600-input` keeps the same keys in a field.
pub fn field_takes(chord: Chord, layout: &Layout) -> bool {
    let (mods, key) = (chord.mods, chord.key);
    if !mods.command() {
        return key.types_character() || key.is_editing() || key == Key::ENTER;
    }
    let office = || layout.base(key).is_some_and(|typed| "acvxyz".contains(typed));
    mods.ctrl && !mods.alt && !mods.meta && (key.is_editing() || office())
}

impl KeyMap {
    /// What `sequence` does where `place` had the focus: the first class of the place's row in [`TABLE`] that binds it,
    /// with its answer ([`resolve_binding`]). `table` tells the commit rows.
    pub fn resolve_at(
        &self,
        place: Option<Place>,
        sequence: &[Chord],
        destination: Destination,
        table: &Table,
    ) -> (RoutingClass, Resolution<'_>) {
        let (_, classes) = TABLE.iter().find(|(at, _)| *at == place).expect("the table has every place");
        let text = place.is_some_and(Place::takes_text);
        for class in *classes {
            let shared = text && *class == RoutingClass::Global;
            if shared && sequence.iter().any(|chord| field_takes(*chord, self.layout())) {
                continue;
            }
            let context = RoutingContext { class: *class, destination };
            let commits = |row: &str| table.row(row).is_some_and(|row| row.kind == Kind::Commit);
            match resolve_binding(sequence, context, self.bindings(), self.layout().id()) {
                Resolution::Unhandled => {}
                Resolution::Bound(binding) if shared && commits(&binding.command) => {}
                found => return (*class, found),
            }
        }
        (RoutingClass::Global, Resolution::Unhandled)
    }
}
