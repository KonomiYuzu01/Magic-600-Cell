//! What an overlay makes of the product: a pure function with a digest.
//!
//! An entry that does not fit the product is left out alone, with its reason ([`Dropped`]). The keys are checked with
//! the one key map that the router and the shell share ([`KeyMap`]), under every declared layout, so that the window's
//! keys and the session's keys stay one set.

use std::collections::{BTreeMap, BTreeSet};

use c600_command::keys::{
    Arg, BindingSpec, Chord, ChordIntent, Key, KeyMap, Layout as Keyboard, Mods, RoutingClass, DRAFT_LAYOUT,
};
use c600_command::table::{Kind, Table};
use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};

use crate::form::{shipped_seat_keys, Binding, Layout, Overlay, Product, Tool};
use crate::keys::ways_out;
use crate::read::number;

/// The rows beside the commit rows whose shipped keys no overlay binds and that get no new key: the palette, which
/// reaches every row, and the settings.
pub const KEPT_ROWS: [&str; 2] = ["command.find", "settings.show"];

/// The keyboard layouts that the session's router declares.
pub(crate) const KEYBOARDS: [Keyboard; 2] = [Keyboard::US, Keyboard::FRENCH];

pub(crate) const GLOBAL: &str = "global";

/// The code of a binding whose place another entry of the file has. A place holds one entry.
pub(crate) const DUPLICATE: &str = "duplicate";

/// An entry of the overlay that is not in force, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dropped {
    /// Its place in the file, as a [`Fault`](crate::Fault) names it.
    pub place: String,
    pub code: &'static str,
    pub message: String,
}

/// The product with the overlay over it.
#[derive(Clone, Debug, PartialEq)]
pub struct Laid {
    /// Every layout: the shipped ones in their order, then the solver's own.
    pub layouts: Vec<Layout>,
    /// The overlay's bindings that hold, in the file's order.
    pub keymap: Vec<Binding>,
    /// Every binding in force by its context and key: the shipped ones with the overlay's over them.
    pub keys: BTreeMap<(String, String), Binding>,
    /// The theme values that hold, named as the stored appearance names them (`theme`, `scale`,
    /// `knob.<family>.<knob>`, `override.<family>.<role>`).
    pub look: BTreeMap<String, String>,
    /// The router's bindings, one list for each of the product's.
    pub router: Vec<Vec<BindingSpec>>,
    /// The own modules in the place of shipped ones, by the module that each replaces.
    pub tools: BTreeMap<String, Tool>,
    /// What does not hold, in the file's order.
    pub dropped: Vec<Dropped>,
    /// The digest of the layouts, the keys, the look, the router and the own modules in force: the same product and overlay
    /// give the same digest.
    pub digest: String,
}

/// Lays `overlay` over `product`.
pub fn lay(product: &Product, overlay: &Overlay) -> Laid {
    let mut dropped = Vec::new();
    let mut drop = |place: String, code: &'static str, message: String| dropped.push(Dropped { place, code, message });

    let mut layouts = product.layouts.clone();
    for layout in &overlay.layouts {
        match layouts.iter_mut().find(|shipped| shipped.id == layout.id) {
            Some(shipped) => *shipped = layout.clone(),
            None => layouts.push(layout.clone()),
        }
    }

    let table = Table::h08().with_drafts();
    let commits = |row: &str| {
        product.commands.get(row).is_some_and(|kind| kind == "commit")
            || table.row(row).is_some_and(|row| row.kind == Kind::Commit)
    };
    let kept = kept(product, &commits);
    let mut keymap: Vec<Binding> = Vec::new();
    let mut router = product.router.clone();
    let place = |binding: &Binding| (binding.context.clone(), binding.key.clone());
    // The entry that counts for each place of the file: the one that holds, or the first when none does.
    let mut counts: BTreeMap<(String, String), usize> = BTreeMap::new();
    let mut out: BTreeMap<usize, Refused> = BTreeMap::new();
    for (i, binding) in overlay.keymap.iter().enumerate() {
        let first = counts.get(&place(binding)).copied();
        if first.is_some_and(|first| !out.contains_key(&first)) {
            let message = format!("{} is bound twice in {}; the first binding holds", binding.key, binding.context);
            out.insert(i, (DUPLICATE, message));
            continue;
        }
        let twice = format!("{} is bound twice in {}", binding.key, binding.context);
        match bind(product, &commits, &kept, &router, binding) {
            Ok(routed) => {
                router = routed;
                keymap.push(binding.clone());
                if let Some((_, why)) = first.and_then(|first| out.remove(&first)) {
                    let message = format!("{twice}; this binding does not hold: {why}");
                    out.insert(first.unwrap_or(i), (DUPLICATE, message));
                }
                counts.insert(place(binding), i);
            }
            Err(_) if first.is_some() => {
                out.insert(i, (DUPLICATE, format!("{twice}; the first binding counts")));
            }
            Err(refused) => {
                counts.insert(place(binding), i);
                out.insert(i, refused);
            }
        }
    }
    for (i, (code, message)) in out {
        drop(format!("keymap[{i}]"), code, message);
    }
    let mut keys: BTreeMap<_, _> = product.keymap.iter().map(|binding| (place(binding), binding.clone())).collect();
    for binding in &keymap {
        match binding.command.is_empty() {
            true => keys.remove(&place(binding)),
            false => keys.insert(place(binding), binding.clone()),
        };
    }

    let look = look(product, overlay, &mut drop);
    let mut tools = BTreeMap::new();
    for (i, tool) in overlay.tools.iter().enumerate() {
        match in_place(product, &tools, tool) {
            Ok(()) => {
                tools.insert(tool.replaces.clone(), tool.clone());
            }
            Err((code, message)) => drop(format!("tools[{i}]"), code, message),
        }
    }

    let list = |values: Vec<Value>| Value::Array(values);
    let mut laid = json::object([
        ("layouts", list(layouts.iter().map(Layout::json).collect())),
        ("keymap", list(keys.values().map(Binding::json).collect())),
        (
            "look",
            Value::Object(look.iter().map(|(name, value)| (name.clone(), Value::String(value.clone()))).collect()),
        ),
        ("router", router_json(&router)),
    ]);
    // An overlay without an own module in force has the digest that it had before there were any.
    if let (false, Value::Object(parts)) = (tools.is_empty(), &mut laid) {
        parts.insert("tools".to_owned(), list(tools.values().map(Tool::json).collect()));
    }
    Laid { layouts, keymap, keys, look, router, tools, dropped, digest: sha256_hex(laid.canonical().as_bytes()) }
}

type Refused = (&'static str, String);

/// Whether `tool` takes the place of its shipped module beside `tools`, which do already: only with what the program found
/// of just this entry, and only under a name that no other one has, since the program knows a line by its module's name.
fn in_place(product: &Product, tools: &BTreeMap<String, Tool>, tool: &Tool) -> Result<(), Refused> {
    let Tool { replaces, module, .. } = tool;
    let Some(copies) = &product.copies else {
        let message = format!("tool replacements are not in this build; {replaces} stays the built-in tool");
        return Err(("not-built", message));
    };
    let stays = |code, why: &str| Err((code, format!("{why}; {replaces} stays the built-in module")));
    match copies.iter().find(|(of, _)| of == tool) {
        None => stays("not-checked", &format!("your module {module} was not checked")),
        Some((_, Err(why))) => stays("does-not-fit", why),
        Some((_, Ok(()))) => match tools.values().find(|held| held.module == *module) {
            Some(held) => {
                stays("same-name", &format!("your module in the place of {} is named {module} too", held.replaces))
            }
            None => Ok(()),
        },
    }
}

/// The chords that no overlay binds beside the three of [`ways_out`], each with the row that keeps it: those of every commit row, of [`KEPT_ROWS`], in
/// the product's key map and in the router's under every declared keyboard layout, and of the shipped held-seat and
/// retained twist gestures read from the shipped design keymap.
fn kept(product: &Product, commits: &impl Fn(&str) -> bool) -> BTreeMap<Chord, String> {
    let keeps = |row: &str| KEPT_ROWS.contains(&row) || commits(row);
    let shipped = product.keymap.iter().filter_map(|binding| Some((chord(&binding.key)?, &binding.command)));
    let routed = product.router.iter().flatten().flat_map(|spec| {
        KEYBOARDS
            .iter()
            .filter_map(|keyboard| Some((spec.sequence.first()?.resolve(keyboard)?, &spec.command)))
            .collect::<Vec<_>>()
    });
    let mut map: BTreeMap<Chord, String> =
        shipped.chain(routed).filter(|(_, row)| keeps(row)).map(|(chord, row)| (chord, row.clone())).collect();
    let seats = if product.seats.is_empty() { shipped_seat_keys() } else { product.seats.clone() };
    for key in seats {
        if let Some(chord) = chord(&key) {
            map.entry(chord).or_insert_with(|| "twist.apply".to_owned());
        }
    }
    map
}

/// The router's bindings with `binding`, or why it is refused.
fn bind(
    product: &Product,
    commits: &impl Fn(&str) -> bool,
    kept: &BTreeMap<Chord, String>,
    router: &[Vec<BindingSpec>],
    binding: &Binding,
) -> Result<Vec<Vec<BindingSpec>>, Refused> {
    let Binding { key, command, .. } = binding;
    if let Some(why) = ways_out(key) {
        return Err(("kept-key", why.to_owned()));
    }
    let Some(chord) = chord(key) else {
        return Err((
            "unknown-key",
            format!("{key} is not a key; expected Ctrl, Alt and Shift in that order, then one key"),
        ));
    };
    if let Some(row) = kept.get(&chord) {
        return Err(("kept-key", format!("{key} stays with {row}")));
    }
    if !command.is_empty() && !product.commands.contains_key(command) {
        return Err(("unknown-row", format!("there is no command {command}")));
    }
    if commits(command) {
        return Err(("commit-row", format!("{command} commits, so it keeps its shipped keys")));
    }
    if KEPT_ROWS.contains(&command.as_str()) {
        return Err(("kept-row", format!("{command} keeps its shipped keys")));
    }
    if product.router.iter().flatten().any(|spec| spec.command == *command && spec.destination.is_some()) {
        return Err(("twist-key", format!("{command} keeps its shipped keys")));
    }
    if is_own(command) && (binding.context != GLOBAL || binding.argument.is_some()) {
        let why = format!("{command} is your own program: its key works everywhere and names no argument");
        return Err(("own-program", why));
    }
    if binding.context != GLOBAL {
        return Ok(router.to_vec());
    }
    router
        .iter()
        .enumerate()
        .map(|(idx, specs)| {
            let built_in = &product.router[idx];
            let tools = product.tool_bindings.get(idx).map(Vec::as_slice).unwrap_or(&[]);
            route(specs, built_in, tools, chord, binding)
        })
        .collect()
}

/// Whether `command` is a row of the solver's own programs, which the window does not have: only the router runs it.
fn is_own(command: &str) -> bool {
    command.starts_with("tool.")
}

/// `specs` with `chord` bound as `binding` says. The router runs a row by the arguments that its `built_in` binding
/// gives, the global one or, for a row with none, such as the editor's preview, that of another class, and a row of the
/// solver's own programs without any; another row that it
/// does not know, whose built-in arguments disagree or come from the focused list, or whose argument the key names, is
/// the window's, and the router then leaves the chord alone. Live registered `tools` take part in the `KeyMap` check for every binding so conflicts
/// drop that binding alone.
fn route(
    specs: &[BindingSpec],
    built_in: &[BindingSpec],
    tools: &[BindingSpec],
    chord: Chord,
    binding: &Binding,
) -> Result<Vec<BindingSpec>, Refused> {
    let at = |spec: &BindingSpec| {
        spec.context == RoutingClass::Global
            && spec.sequence.len() == 1
            && spec.sequence[0].resolve(&Keyboard::US) == Some(chord)
    };
    let mut next: Vec<BindingSpec> = specs.iter().filter(|spec| !at(spec)).cloned().collect();
    if binding.command.is_empty() {
        return Ok(next);
    }
    let mut own: Vec<&BindingSpec> = built_in.iter().filter(|spec| spec.command == binding.command).collect();
    if own.iter().any(|spec| spec.context == RoutingClass::Global) {
        own.retain(|spec| spec.context == RoutingClass::Global);
    }
    let args = own.first().map(|spec| &spec.args);
    let one = binding.argument.is_none()
        && own.iter().all(|spec| Some(&spec.args) == args)
        && !args.is_some_and(|args| args.iter().any(|(_, arg)| from_list(arg)));
    next.push(BindingSpec {
        sequence: vec![ChordIntent::Physical(chord)],
        context: RoutingClass::Global,
        command: binding.command.clone(),
        args: args.cloned().unwrap_or_default(),
        destination: None,
    });
    let mut combined = next.clone();
    combined.extend_from_slice(tools);
    if let Err(findings) = KeyMap::apply(&combined, &KEYBOARDS, DRAFT_LAYOUT) {
        let details: BTreeSet<String> = findings.into_iter().map(|finding| finding.detail).collect();
        return Err(("conflict", details.into_iter().collect::<Vec<_>>().join("; ")));
    }
    if !one || own.is_empty() && !is_own(&binding.command) {
        next.pop();
    }
    Ok(next)
}

/// Whether the router finds `arg` only in the list that has the focus, which a key of the whole window does not have.
fn from_list(arg: &Arg) -> bool {
    matches!(arg, Arg::List | Arg::ListEntry(_) | Arg::Selected | Arg::ListResult | Arg::ListRow(_))
}

/// The router's chord of a key as the design key map names it: `Ctrl+Shift+Z` is `Ctrl+Shift+KeyZ`. None for a key
/// that the window does not know, for a modifier out of its order and for a name that only the router uses.
pub(crate) fn chord(name: &str) -> Option<Chord> {
    let mut key = name;
    let mut held = |modifier: &str| {
        let rest = key.strip_prefix(modifier);
        key = rest.unwrap_or(key);
        rest.is_some()
    };
    let (ctrl, alt, shift) = (held("Ctrl+"), held("Alt+"), held("Shift+"));
    let code = match key {
        "Left" | "Right" | "Up" | "Down" => format!("Arrow{key}"),
        "QuoteLeft" => "Backquote".to_owned(),
        "Apostrophe" => "Quote".to_owned(),
        "BackSlash" => "Backslash".to_owned(),
        "Menu" => "ContextMenu".to_owned(),
        "Backquote" | "Quote" | "Backslash" | "ContextMenu" => return None,
        _ => match key.as_bytes() {
            [b'A'..=b'Z'] => format!("Key{key}"),
            [b'0'..=b'9'] => format!("Digit{key}"),
            _ if ["Key", "Digit", "Arrow"].iter().any(|name| key.starts_with(name)) => return None,
            _ => key.to_owned(),
        },
    };
    Some(Chord::new(Mods { ctrl, shift, alt, meta: false }, Key::parse(&code)?))
}

fn intent_text(intent: &ChordIntent) -> String {
    match intent {
        ChordIntent::Physical(chord) => chord.to_string(),
        ChordIntent::Character { mods, character } => format!("{mods}'{character}'"),
    }
}

fn spec_key(spec: &BindingSpec) -> String {
    let sequence = spec.sequence.iter().map(intent_text).collect::<Vec<_>>().join(", ");
    format!("{:?}.{sequence}", spec.context)
}

fn spec_json(spec: &BindingSpec) -> Value {
    json::object([
        ("sequence", Value::Array(spec.sequence.iter().map(|i| Value::String(intent_text(i))).collect())),
        ("context", Value::String(format!("{:?}", spec.context))),
        ("command", Value::String(spec.command.clone())),
        ("args", Value::Array(spec.args.iter().map(|(name, arg)| Value::String(format!("{name}={arg:?}"))).collect())),
        (
            "destination",
            spec.destination.map_or(Value::Null, |destination| Value::String(format!("{destination:?}"))),
        ),
    ])
}

/// Canonical JSON of the router's specs, keyed per puzzle by `(context, sequence)` so [`Laid::digest`] is independent
/// of vector insertion order and matches [`changes`] exactly.
fn router_json(router: &[Vec<BindingSpec>]) -> Value {
    let puzzle = |specs: &Vec<BindingSpec>| {
        let ordered: BTreeMap<String, Value> = specs.iter().map(|spec| (spec_key(spec), spec_json(spec))).collect();
        Value::Object(ordered)
    };
    Value::Array(router.iter().map(puzzle).collect())
}

/// The theme values that the product has, in range.
fn look(
    product: &Product,
    overlay: &Overlay,
    drop: &mut impl FnMut(String, &'static str, String),
) -> BTreeMap<String, String> {
    let theme = &overlay.theme;
    let mut look = BTreeMap::new();
    let mut put = |place: String, name: String, value: Result<String, Refused>| match value {
        Ok(value) => {
            look.insert(name, value);
        }
        Err((code, message)) => drop(place, code, message),
    };
    let known = |what: &str, value: &String, known: bool| match known {
        true => Ok(value.clone()),
        false => Err(("unknown-value", format!("there is no {what} {value}"))),
    };
    let within = |value: f64, [low, high]: [f64; 2]| match (low..=high).contains(&value) {
        true => Ok(number(value).canonical()),
        false => Err(("out-of-range", format!("expected a number from {low} to {high}"))),
    };
    if let Some(family) = &theme.family {
        let value = known("theme family", family, product.families.contains_key(family));
        put("theme.family".into(), "theme".into(), value);
    }
    if let Some(density) = &theme.density {
        put("theme.density".into(), "density".into(), known("density", density, product.densities.contains(density)));
    }
    if let Some(scale) = theme.scale {
        put("theme.scale".into(), "scale".into(), within(scale, product.scale));
    }
    if let Some(scene) = &theme.scene {
        put("theme.scene".into(), "scene".into(), known("scene look", scene, product.scenes.contains(scene)));
    }
    if let Some(character) = &theme.character {
        put("theme.character".into(), "character".into(), Ok(character.clone()));
    }
    for (family, knobs) in &theme.knobs {
        for (knob, value) in knobs {
            let value = match product.families.get(family).and_then(|knobs| knobs.get(knob)) {
                Some(range) => within(*value, *range),
                None => Err(("unknown-value", format!("there is no knob {knob} in the theme family {family}"))),
            };
            put(format!("theme.knobs.{family}.{knob}"), format!("knob.{family}.{knob}"), value);
        }
    }
    for (family, colours) in &theme.colours {
        for (role, colour) in colours {
            let value = match product.families.contains_key(family) && product.roles.contains(role) {
                true => Ok(colour.map(|value| number(value).canonical()).join(" ")),
                false => Err(("unknown-value", format!("there is no colour role {role} in the theme family {family}"))),
            };
            put(format!("theme.colours.{family}.{role}"), format!("override.{family}.{role}"), value);
        }
    }
    look
}

/// The synthetic place key for the layout order in [`changes`]. Uses `#`, which no valid layout ID (`^[a-z0-9_-]+$`)
/// can contain, so it never collides with a layout named `order`.
pub const LAYOUT_ORDER_PLACE: &str = "layouts.#order";

/// What a write changes at one place of the result: `layouts.<id>`, `layouts.#order`, `keymap.<context>.<key>`,
/// `router[<puzzle>].<context>.<sequence>`, `theme.<name>` or `tools.<module>`; null before or after where there is
/// nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub place: String,
    pub before: Value,
    pub after: Value,
}

/// What differs between two results of the same product, in the order of the places. Covers every field hashed by
/// [`Laid::digest`]: layout definitions and order, window bindings, full router specs with arguments and destinations,
/// theme values, and own modules in the place of shipped ones.
pub fn changes(before: &Laid, after: &Laid) -> Vec<Change> {
    let places = |laid: &Laid| -> BTreeMap<String, Value> {
        let mut map = BTreeMap::new();
        for layout in &laid.layouts {
            map.insert(format!("layouts.{}", layout.id), layout.json());
        }
        map.insert(
            LAYOUT_ORDER_PLACE.to_owned(),
            Value::Array(laid.layouts.iter().map(|layout| Value::String(layout.id.clone())).collect()),
        );
        for (puzzle, specs) in laid.router.iter().enumerate() {
            for spec in specs {
                map.insert(format!("router[{puzzle}].{}", spec_key(spec)), spec_json(spec));
            }
        }
        for ((context, key), row) in &laid.keys {
            map.insert(format!("keymap.{context}.{key}"), row.json());
        }
        for (name, value) in &laid.look {
            map.insert(format!("theme.{name}"), Value::String(value.clone()));
        }
        for (replaces, tool) in &laid.tools {
            map.insert(format!("tools.{replaces}"), tool.json());
        }
        map
    };
    let (before, after) = (places(before), places(after));
    let both: BTreeSet<&String> = before.keys().chain(after.keys()).collect();
    let at = |places: &BTreeMap<String, Value>, place: &String| places.get(place).cloned().unwrap_or(Value::Null);
    both.into_iter()
        .map(|place| Change { place: place.clone(), before: at(&before, place), after: at(&after, place) })
        .filter(|change| change.before != change.after)
        .collect()
}
