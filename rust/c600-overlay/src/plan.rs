//! What a script's list of changes makes of the overlay: one whole [`Change`] for the solver to confirm, or the reason
//! why there is none (K2's package C2; draft).
//!
//! [`plan`] is pure. It carries out the operations in their order on a copy of the overlay, and then checks the whole
//! combination: one operation that does not fit refuses them all. A hand-written file loses an entry that does not fit
//! ([`lay()`]); a script's change must fit as a whole. An entry that was left out before is no fault of the change, and
//! is known by its place, the field that it sets, and its value there. A place has one entry: what a file by hand has
//! there beside the one that counts goes before the change is made ([`one_each`]). [`step`] passes a recorded change,
//! its undo and its redo through the same check over the product as it is then. The keys of the solver's mechanical acts are kept by [`Guard`], which is read from
//! the command table, the product's keys, the keys in force and the held seats:
//!
//! - no key goes to a commit row, to a row of its family, to a twist or a grip, or to a row of [`KEPT_ROWS`], and none
//!   of their keys goes away, moves or is taken by another row, in any context and under every declared keyboard layout;
//! - a key goes only to a view row that takes no argument, to an entry that a language module registered for looking, or
//!   to a press on a filter's own button ([`FilterAsk`]).
//!   That is checked at every place whose key does something else after the change, whatever the file had there.
//!
//! The journal names an overlay by the digest of its [`content`]: the file's own digest also covers its link to the
//! version before it, so two files with the same settings differ in it.

use std::collections::{BTreeMap, BTreeSet};

use c600_command::customisation::{arranged, Change, Entry, FilterAsk, Operation, Origin, OverlayStep, Parts, Run};
use c600_command::keys::keymap::{bindable, Guard};
use c600_command::keys::{BindingSpec, RoutingClass};
use c600_command::table::Table;
use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};

use crate::entry::{has, idle, key_field, left_out, one_each};
use crate::form::{shipped_seat_keys, Binding, Layout, Overlay, Product, Theme};
use crate::keys::ways_out;
use crate::lay::{chord, lay, Laid, GLOBAL, KEPT_ROWS, KEYBOARDS};
use crate::read::number;

/// The part of a change that names the layout in use. The window keeps it, and no file.
pub const LAYOUT_IN_USE: &str = "layout";
/// The part that holds the stored arrangement: the solver's own layouts.
const LAYOUTS: &str = "layouts";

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

/// The digest of an overlay's settings as the journal knows them: without the file's link to the version before it, and
/// without the own modules, which no change of a script has and which the file takes back by itself. So a change keeps its
/// way back when one is put in the place of a shipped module or taken out.
pub fn content(overlay: &Overlay) -> String {
    digest(&settings(overlay))
}

fn digest(settings: &Value) -> String {
    sha256_hex(settings.canonical().as_bytes())
}

/// What [`content`] is the digest of.
pub fn settings(overlay: &Overlay) -> Value {
    Overlay { tools: Vec::new(), ..overlay.clone() }.json()
}

/// The [`content`] of `overlay` as `step` finds it: that of one of its two ends also where the solve, whose stored
/// arrangements are `known`, arranged the window since ([`arranged`]).
pub fn content_for(overlay: &Overlay, step: &OverlayStep, known: &[Value]) -> String {
    let settings = settings(overlay);
    let now = digest(&settings);
    if [step.from(), step.to()].contains(&now.as_str()) {
        return now;
    }
    let under = arranged(&settings, known);
    let end = [step.from(), step.to()].into_iter().find(|end| under.iter().any(|(one, _)| one == end));
    end.map_or(now, str::to_owned)
}

/// Whether `step` leaves the stored arrangement of `current` as it is: it would set another one beside the keys or the
/// look, and the one that stands is neither of its two. The solve made that one since, and no history could bring it
/// back.
fn keeps_arrangement(current: &Overlay, step: &OverlayStep) -> bool {
    let stands = parts(current).remove(LAYOUTS);
    let ends = [&step.change.before, &step.change.after].map(|end| end.get(LAYOUTS));
    step.change.sets() && ends[0].is_some() && !ends.contains(&stands.as_ref())
}

/// The parts that `step` sets in `current`: its own, without an arrangement that would take the place of a later one.
pub fn sets(current: &Overlay, step: &OverlayStep) -> Parts {
    let mut own = step.parts().clone();
    if keeps_arrangement(current, step) {
        own.remove(LAYOUTS);
    }
    own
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

/// What `operations` make of `current`, with one entry for each place, laid over `product` with the layout `layout` in
/// use. `run` is the run that asked for them.
pub fn plan(
    product: &Product,
    current: &Overlay,
    layout: &str,
    operations: &[Operation],
    run: &Run,
) -> Result<Plan, String> {
    let current = &one_each(current, &lay(product, current));
    let before = lay(product, current);
    let mut draft = Draft { product, overlay: current.clone(), layout: layout.to_owned() };
    draft.in_use()?;
    for (i, operation) in operations.iter().enumerate() {
        draft.carry_out(operation).map_err(|reason| format!("change {}: {reason}", i + 1))?;
    }
    let Draft { overlay, layout: next, .. } = draft;

    let after = lay(product, &overlay);
    let asked: BTreeSet<String> = operations.iter().filter_map(field).collect();
    fits(product, (current, &before), (&overlay, &after), &Terms { asked, restores: None, by_hand: false })?;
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
    let change = Change {
        base: content(current),
        next: content(&overlay),
        before: from,
        after: to,
        left_out: left_out(current, &before)
            .into_iter()
            .map(|(entry, _)| entry)
            .filter(|e| !has(&overlay, e))
            .collect(),
        origin: Origin::Run(run.clone()),
    };
    Ok(Plan { overlay, layout: next, change })
}

/// What `step` makes of `current`, with one entry for each place, and the result over `product`, or why the whole of it
/// cannot be put in force: the settings are not the ones that it was made for, an entry that it sets does not fit any
/// more, or the layout that it shows is gone. An arrangement that the solve made since, one of the `known`, stays
/// ([`sets`]).
pub fn step(
    product: &Product,
    current: &Overlay,
    step: &OverlayStep,
    known: &[Value],
) -> Result<(Overlay, Laid), String> {
    let raw = lay(product, current);
    let normalized = one_each(current, &raw);
    let now = content_for(&normalized, step, known);
    // Where a later arrangement stays, the layout that the step shows may be gone. That holds nothing back.
    let kept = keeps_arrangement(&normalized, step);
    let unmet = |laid: &Laid, overlay: &Overlay| {
        let mut left = without_effect(laid, overlay, step).into_iter();
        left.find(|(entry, _)| !kept || entry.field != LAYOUT_IN_USE).map(|(_, reason)| reason)
    };
    // Keep raw entries paired with their own lay when there is no write.
    if step.change.layout_only() || step.to() == now {
        return unmet(&raw, current).map_or_else(|| Ok((current.clone(), raw)), Err);
    }
    let current = &normalized;
    let settings = settings(current);
    let knew = arranged(&settings, known).into_iter().find(|(one, _)| *one == now);
    let knew = knew.map(|(_, one)| (LAYOUTS.to_owned(), one.clone())).into_iter().collect();
    let then = with_parts(&with_parts(current, &knew)?, step.parts())?;
    if step.to() != content(&then) || step.from() != now {
        return Err("your customisations changed since this change was made, so it is not applied over them".to_owned());
    }
    let next = with_parts(current, &sets(current, step))?;
    let (before, after) = (lay(product, current), lay(product, &next));
    // What was in force before a change, or what the change set, must be in force; only what its way back finds left out
    // before it may be again.
    let restores = step.back.then_some(step.change.left_out.as_slice());
    if let Some(reason) = unmet(&after, &next) {
        return Err(reason);
    }
    let by_hand = matches!(step.change.origin, Origin::Keys { .. });
    fits(product, (current, &before), (&next, &after), &Terms { asked: BTreeSet::new(), restores, by_hand })?;
    Ok((next, after))
}

/// The entries that `step` sets in `current`, the settings after it, and that `laid`, which was made of them, leaves out,
/// each with the reason; the layout that it shows is one of them when it is gone. A step is in use as a whole only while
/// there is none.
pub fn without_effect(laid: &Laid, current: &Overlay, step: &OverlayStep) -> Vec<(Entry, String)> {
    let other = if step.back { &step.change.after } else { &step.change.before };
    let (own, other) = (with_parts(&Overlay::default(), step.parts()), with_parts(current, other));
    let set = |entry: &Entry| own.as_ref().is_ok_and(|own| has(own, entry));
    let mut left = idle(current, laid);
    left.retain(|(entry, _)| {
        set(entry)
            && other.as_ref().is_ok_and(|other| !has(other, entry))
            && !(step.back && step.change.left_out.contains(entry))
    });
    if let Some(id) = step.parts().get(LAYOUT_IN_USE).and_then(Value::as_str) {
        if !laid.layouts.iter().any(|layout| layout.id == id) {
            let entry = Entry { field: LAYOUT_IN_USE.to_owned(), value: Value::String(id.to_owned()) };
            left.push((entry, format!("there is no layout {id}")));
        }
    }
    left
}

/// The field of the file that `operation` sets, for one that the product can refuse.
fn field(operation: &Operation) -> Option<String> {
    Some(match operation {
        Operation::Density { .. } => "theme.density".to_owned(),
        Operation::ThemeSelect { .. } => "theme.family".to_owned(),
        Operation::ThemeTune { family, knob, .. } => format!("theme.knobs.{family}.{knob}"),
        Operation::Bind { context, chord, .. }
        | Operation::BindFilter { context, chord, .. }
        | Operation::Unbind { context, chord } => key_field(context, chord),
        _ => return None,
    })
}

/// What a change is checked for beside its result.
struct Terms<'a> {
    /// The fields that the script sets: each must hold, whatever was there before.
    asked: BTreeSet<String>,
    /// For the way back of a change: the entries that were not in force before it. An undo puts back what a hand-written
    /// file may have had, so its keys may go to rows that a script binds no key to.
    restores: Option<&'a [Entry]>,
    /// The solver read the change's keys in from a file, so they are held to what [`lay()`] holds an overlay by hand to,
    /// and not to what a script may bind.
    by_hand: bool,
}

/// Checks the whole of `after` against `before`, each an overlay with one entry for each place and its result: no entry
/// is left out but the one that its place had already, and the keys of the solver's mechanical acts stay as they are.
fn fits(
    product: &Product,
    before: (&Overlay, &Laid),
    after: (&Overlay, &Laid),
    Terms { asked, restores, by_hand }: &Terms<'_>,
) -> Result<(), String> {
    let mut known: BTreeMap<String, Value> =
        left_out(before.0, before.1).into_iter().map(|(entry, _)| (entry.field, entry.value)).collect();
    known.extend(restores.unwrap_or_default().iter().map(|entry| (entry.field.clone(), entry.value.clone())));
    for (Entry { field, value }, reason) in left_out(after.0, after.1) {
        // Each place excuses one entry, so a second one there is never excused.
        if known.remove(&field) != Some(value) || asked.contains(&field) {
            return Err(reason);
        }
    }
    if *by_hand {
        return Ok(());
    }
    check_keys(product, before, after, restores.is_none().then_some(asked))
}

fn parts(overlay: &Overlay) -> Parts {
    let whole = overlay.json();
    let part = |name: &str| Some((name.to_owned(), whole.get(name)?.clone()));
    ["keymap", LAYOUTS, "theme"].into_iter().filter_map(part).collect()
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
                self.bind(context, key, target, None);
            }
            Operation::BindFilter { context, chord: key, ask } => {
                self.key(context, key)?;
                self.bind(context, key, ask.row(), Some(ask));
            }
            Operation::Unbind { context, chord: key } => {
                // An entry by hand on a way out is not in force, and a script may clear it away.
                if ways_out(key).is_some() && self.overlay.keymap.iter().any(|held| at(held, context, key)) {
                    self.overlay.keymap.retain(|held| !at(held, context, key));
                    return Ok(());
                }
                self.key(context, key)?;
                if self.ships(context, key) {
                    self.bind(context, key, "", None);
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
        if let Some(why) = ways_out(key) {
            return Err(why.to_owned());
        }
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

    fn bind(&mut self, context: &str, key: &str, command: &str, ask: Option<&FilterAsk>) {
        let (key, context, command) = (key.to_owned(), context.to_owned(), command.to_owned());
        let binding = Binding { key, context, command, argument: ask.map(FilterAsk::argument), label: ask.map(FilterAsk::label) };
        match self.overlay.keymap.iter_mut().find(|held| at(held, &binding.context, &binding.key)) {
            Some(held) => *held = binding,
            None => self.overlay.keymap.push(binding),
        }
    }
}

fn at(held: &Binding, context: &str, key: &str) -> bool {
    held.context == context && held.key == key
}

/// The bindings of `keymap`, which has one for each place, by their places.
fn by_place(keymap: &[Binding]) -> BTreeMap<(String, String), &Binding> {
    keymap.iter().map(|held| ((held.context.clone(), held.key.clone()), held)).collect()
}

/// Checks the keys that `after` changes in `before`, and then the whole of the keys in force before and after. With
/// `scripted`, the fields that a script sets, a key goes only to the rows that a script may bind.
fn check_keys(
    product: &Product,
    (Overlay { keymap: current, .. }, before): (&Overlay, &Laid),
    (Overlay { keymap: next, .. }, after): (&Overlay, &Laid),
    scripted: Option<&BTreeSet<String>>,
) -> Result<(), String> {
    let asks = |context: &str, key: &str| scripted.is_some_and(|asked| asked.contains(&key_field(context, key)));
    if current == next && !next.iter().any(|held| asks(&held.context, &held.key)) {
        return Ok(());
    }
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

    // The places whose entry is new, another one or gone, which leaves the key to what the product has there, and the
    // places where the key does something else in the end.
    let (stored, next) = (by_place(current), by_place(next));
    let shipped = by_place(&product.keymap);
    let does = |held: Option<&Binding>| held.map(|held| (held.command.clone(), held.argument.clone()));
    let places: BTreeSet<&(String, String)> =
        stored.keys().chain(next.keys()).chain(before.keys.keys()).chain(after.keys.keys()).collect();
    for at @ (context, key) in places {
        let (was, is) = (does(before.keys.get(at)), does(after.keys.get(at)));
        if stored.get(at) == next.get(at) && was == is && !asks(context, key) {
            continue;
        }
        if let Some(row) = chord(key).and_then(|chord| guard.keeper(&chord)) {
            return Err(format!("{key} stays with {row}"));
        }
        // What the program came with goes back to its key, also a row that a script binds no key to.
        let Some((row, argument)) = is.as_ref().filter(|_| scripted.is_some() && is != does(shipped.get(at).copied())) else {
            continue;
        };
        if was == is && !asks(context, key) {
            continue;
        }
        let row = row.as_str();
        let shown = product.commands.get(row).is_some_and(|kind| kind == "view" || kind == "query");
        if guard.keeps_row(row) {
            return Err(format!("{row} keeps its shipped keys"));
        }
        // A filter's key stages what its button stages: it applies nothing.
        if argument.as_ref().is_some_and(|argument| FilterAsk::read(row, argument).is_some()) {
            continue;
        }
        if argument.is_some() || !shown || !(row.starts_with(TOOL) || bindable(&table, row)) {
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
