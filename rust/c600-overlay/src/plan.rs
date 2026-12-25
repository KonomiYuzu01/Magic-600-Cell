//! What a script's list of changes makes of the overlay: one whole [`Change`] for the solver to confirm, or the reason
//! why there is none (K2's package C2; draft).
//!
//! [`plan`] is pure. It carries out the operations in their order on a copy of the overlay, and then checks the whole
//! combination: one operation that does not fit refuses them all. A hand-written file loses an entry that does not fit
//! ([`lay()`]); a script's change must fit as a whole. The keys of the solver's mechanical acts are kept by
//! [`Guard`], which is read from the command table, the product's keys, the keys in force and the held seats:
//!
//! - no key goes to a commit row, to a row of its family, to a twist or a grip, or to a row of [`KEPT_ROWS`], and none
//!   of their keys goes away, moves or is taken by another row, in any context and under every declared keyboard layout;
//! - a key goes only to a view row that takes no argument, or to an entry that a language module registered for looking.
//!
//! The journal names an overlay by the digest of its [`content`]: the file's own digest also covers its link to the
//! version before it, so two files with the same settings differ in it.

use std::collections::{BTreeMap, BTreeSet};

use c600_command::customisation::{Change, Operation, Parts};
use c600_command::keys::keymap::{bindable, Guard};
use c600_command::keys::{BindingSpec, RoutingClass};
use c600_command::table::Table;
use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};

use crate::form::{shipped_seat_keys, Binding, Layout, Overlay, Product, Theme};
use crate::lay::{chord, lay, Laid, GLOBAL, KEPT_ROWS, KEYBOARDS};
use crate::read::number;

/// The part of a change that names the layout in use. The window keeps it, and no file.
pub const LAYOUT_IN_USE: &str = "layout";

/// What the ID of a language-defined row begins with. The host tells of the ones that only show, as rows of the product.
const TOOL: &str = "tool.";

/// A script's changes, ready for a preview.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// The whole overlay after the changes.
    pub overlay: Overlay,
    /// The layout in use after them.
    pub layout: String,
    pub change: Change,
}

/// The digest of an overlay's settings, without the file's link to the version before it.
pub fn content(overlay: &Overlay) -> String {
    sha256_hex(overlay.json().canonical().as_bytes())
}

/// `overlay` with the whole value of each of `parts` in the place of its own. The layout in use is no part of an
/// overlay, and is passed over.
pub fn with_parts(overlay: &Overlay, parts: &Parts) -> Result<Overlay, String> {
    let mut whole = overlay.json().as_object().cloned().unwrap_or_default();
    whole.extend(
        parts.iter().filter(|(name, _)| *name != LAYOUT_IN_USE).map(|(name, part)| (name.clone(), part.clone())),
    );
    Overlay::parse(Value::Object(whole).canonical().as_bytes()).map_err(|fault| fault.to_string())
}

/// What `operations` make of `current`, laid over `product` with the layout `layout` in use. `source` is the digest of
/// the checked program that asked for them.
pub fn plan(
    product: &Product,
    current: &Overlay,
    layout: &str,
    operations: &[Operation],
    source: &str,
) -> Result<Plan, String> {
    let before = lay(product, current);
    let mut draft = Draft { product, overlay: current.clone(), layout: layout.to_owned() };
    draft.in_use()?;
    for (i, operation) in operations.iter().enumerate() {
        draft.carry_out(operation).map_err(|reason| format!("change {}: {reason}", i + 1))?;
    }
    let Draft { overlay, layout: next, .. } = draft;

    let after = lay(product, &overlay);
    let left_out = |laid: &Laid| -> BTreeSet<(&'static str, String)> {
        laid.dropped.iter().map(|dropped| (dropped.code, dropped.message.clone())).collect()
    };
    if let Some((_, reason)) = left_out(&after).difference(&left_out(&before)).next() {
        return Err(reason.clone());
    }
    if overlay.keymap != current.keymap {
        check_keys(product, &before, &after, &current.keymap, &overlay.keymap)?;
    }

    let (mut from, mut to) = (parts(current), parts(&overlay));
    from.insert(LAYOUT_IN_USE.to_owned(), Value::String(layout.to_owned()));
    to.insert(LAYOUT_IN_USE.to_owned(), Value::String(next.clone()));
    let same: Vec<String> =
        from.iter().filter(|(name, part)| to.get(*name) == Some(part)).map(|(name, _)| name.clone()).collect();
    for name in same {
        from.remove(&name);
        to.remove(&name);
    }
    if from.is_empty() {
        return Err("the script changes nothing".to_owned());
    }
    let change =
        Change { base: content(current), next: content(&overlay), before: from, after: to, source: source.to_owned() };
    Ok(Plan { overlay, layout: next, change })
}

fn parts(overlay: &Overlay) -> Parts {
    let whole = overlay.json();
    let part = |name: &str| Some((name.to_owned(), whole.get(name)?.clone()));
    ["keymap", "layouts", "theme"].into_iter().filter_map(part).collect()
}

/// The overlay while the operations are carried out on it.
struct Draft<'a> {
    product: &'a Product,
    overlay: Overlay,
    layout: String,
}

impl Draft<'_> {
    /// The layout in use, as the overlay has it over the product.
    fn in_use(&self) -> Result<Layout, String> {
        self.layout_of(&self.layout)
    }

    fn layout_of(&self, id: &str) -> Result<Layout, String> {
        let own = self.overlay.layouts.iter().chain(&self.product.layouts).find(|layout| layout.id == id);
        own.cloned().ok_or_else(|| format!("there is no layout {id}"))
    }

    fn carry_out(&mut self, operation: &Operation) -> Result<(), String> {
        let theme: &mut Theme = &mut self.overlay.theme;
        match operation {
            Operation::Pair { stacked, share_permille } => return self.pair(*stacked, *share_permille),
            Operation::UseLayout { id } => {
                self.layout_of(id)?;
                self.layout = id.clone();
            }
            Operation::ResetLayout { id } => {
                if !self.product.layouts.iter().any(|shipped| shipped.id == *id) {
                    return Err(format!("{id} is not a layout that came with the program"));
                }
                self.overlay.layouts.retain(|own| own.id != *id);
            }
            Operation::Density { preset } => theme.density = Some(preset.clone()),
            Operation::ThemeSelect { family } => theme.family = Some(family.clone()),
            Operation::ThemeSystem => theme.family = None,
            Operation::ThemeTune { family, knob, millionths } => {
                let value = *millionths as f64 / 1e6;
                theme.knobs.entry(family.clone()).or_default().insert(knob.clone(), value);
            }
            Operation::Bind { context, chord: key, target } => {
                self.key(context, key)?;
                let shipped = |held: &&Binding| held.command == *target && held.argument.is_none();
                if self.product.keymap.iter().filter(|held| at(held, context, key)).any(|held| shipped(&held)) {
                    self.overlay.keymap.retain(|held| !at(held, context, key));
                    return Ok(());
                }
                self.bind(context, key, target);
            }
            Operation::Unbind { context, chord: key } => {
                self.key(context, key)?;
                if self.ships(context, key) {
                    self.bind(context, key, "");
                } else if self.overlay.keymap.iter().any(|held| at(held, context, key)) {
                    self.overlay.keymap.retain(|held| !at(held, context, key));
                } else {
                    return Err(format!("{key} has no command in {context}"));
                }
            }
            Operation::KeyDefaults => self.overlay.keymap.clear(),
            Operation::KeyName { .. } => return Err("a set of keys has no name in this build".to_owned()),
        }
        Ok(())
    }

    /// Sets the pair of main views in the layout in use. A layout that is then as it was shipped leaves the overlay.
    fn pair(&mut self, stacked: bool, share_permille: i64) -> Result<(), String> {
        let mut layout = self.in_use()?;
        let direction = if stacked { "stacked" } else { "side" };
        let pair = json::object([
            ("arrangement", Value::String(direction.to_owned())),
            ("ratio", number(share_permille as f64 / 1e3)),
        ]);
        let mut arrangement = layout.arrangement.as_object().cloned().unwrap_or_default();
        arrangement.insert("pair".to_owned(), pair);
        layout.arrangement = Value::Object(arrangement);
        let own = self.overlay.layouts.iter().position(|own| own.id == layout.id);
        match (self.product.layouts.contains(&layout), own) {
            (true, Some(own)) => drop(self.overlay.layouts.remove(own)),
            (true, None) => {}
            (false, Some(own)) => self.overlay.layouts[own] = layout,
            (false, None) => self.overlay.layouts.push(layout),
        }
        Ok(())
    }

    fn key(&self, context: &str, key: &str) -> Result<(), String> {
        chord(key).map(|_| ()).ok_or_else(|| {
            format!("{key} is not a key in {context}; expected Ctrl, Alt and Shift in that order, then one key")
        })
    }

    /// Whether the product binds `key` in `context`.
    fn ships(&self, context: &str, key: &str) -> bool {
        let routed = |spec: &BindingSpec| {
            spec.context == RoutingClass::Global
                && spec.sequence.len() == 1
                && spec.sequence[0].resolve(&KEYBOARDS[0]) == chord(key)
        };
        self.product.keymap.iter().any(|held| at(held, context, key))
            || (context == GLOBAL && self.product.router.iter().flatten().any(routed))
    }

    fn bind(&mut self, context: &str, key: &str, command: &str) {
        let (key, context, command) = (key.to_owned(), context.to_owned(), command.to_owned());
        let binding = Binding { key, context, command, argument: None, label: None };
        match self.overlay.keymap.iter_mut().find(|held| at(held, &binding.context, &binding.key)) {
            Some(held) => *held = binding,
            None => self.overlay.keymap.push(binding),
        }
    }
}

fn at(held: &Binding, context: &str, key: &str) -> bool {
    held.context == context && held.key == key
}

/// Checks the keys that `next` changes in `current`, and then the whole of the keys in force before and after.
fn check_keys(
    product: &Product,
    before: &Laid,
    after: &Laid,
    current: &[Binding],
    next: &[Binding],
) -> Result<(), String> {
    let table = Table::h08().with_drafts();
    let maps = product.router.iter().chain(&before.router).map(Vec::as_slice);
    let mut guard = Guard::new(&table, maps, KEPT_ROWS, &KEYBOARDS);
    for held in product.keymap.iter().chain(before.keys.values()) {
        if let Some(chord) = chord(&held.key).filter(|_| guard.keeps_row(&held.command)) {
            guard.keep(chord, &held.command);
        }
    }
    let seats = if product.seats.is_empty() { shipped_seat_keys() } else { product.seats.clone() };
    for chord in seats.iter().filter_map(|key| chord(key)) {
        guard.keep(chord, "twist.apply");
    }

    // An entry that is new, or that is gone and leaves its key to what the product has there.
    let changed = next.iter().filter(|held| !current.contains(held));
    let gone = current.iter().filter(|held| !next.contains(held));
    for held in changed.clone().chain(gone) {
        if let Some(row) = chord(&held.key).and_then(|chord| guard.keeper(&chord)) {
            return Err(format!("{} stays with {row}", held.key));
        }
    }
    for held in changed.filter(|held| !held.command.is_empty()) {
        let row = held.command.as_str();
        let shown = product.commands.get(row).is_some_and(|kind| kind == "view" || kind == "query");
        if guard.keeps_row(row) {
            return Err(format!("{row} keeps its shipped keys"));
        }
        if !shown || !(row.starts_with(TOOL) || bindable(&table, row)) {
            return Err(format!("a script binds no key to {row}: it takes an argument or does more than show"));
        }
    }

    let none = Vec::new();
    for (i, (before, after)) in before.router.iter().zip(&after.router).enumerate() {
        let tools = product.tool_bindings.get(i).unwrap_or(&none);
        let whole = |specs: &[BindingSpec]| [specs, tools].concat();
        guard.same_routes(&whole(before), &whole(after))?;
    }
    let kept = |laid: &Laid| -> BTreeMap<(String, String), Binding> {
        laid.keys
            .iter()
            .filter(|(_, held)| guard.keeps_row(&held.command))
            .map(|(at, held)| (at.clone(), held.clone()))
            .collect()
    };
    let (before, after) = (kept(before), kept(after));
    match before.iter().chain(&after).find(|(at, held)| before.get(*at) != Some(held) || after.get(*at) != Some(held)) {
        Some((_, held)) => Err(format!("the keys of {} stay as they are", held.command)),
        None => Ok(()),
    }
}
