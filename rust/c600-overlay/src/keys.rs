//! A set of keys as a file (ADR-D01.74: "a set can be saved as a file and read in again"; the round of the ADR changes,
//! package P11).
//!
//! `{"format": "600-cell-keys-1", "name": "…", "bindings": […]}`, whose bindings have the form that the overlay's own
//! `keymap` keeps. A set holds what the solver's keys change in the keys that came with the program, so an empty one is
//! those keys again, and reading a set in puts it in the place of the solver's own keys as a whole.
//!
//! - A file that breaks the form is refused whole, with its place ([`Fault`]).
//! - A binding that does not hold is refused alone with its reason, and the rest of the set can be read in: what
//!   [`lay()`] leaves out of an overlay (an unknown key or command, a key that is given twice, a key of a row that
//!   commits), and, whatever the row, the keys that a set never takes: Escape, Shift alone and Alt+F4 ([`ways_out`]).
//! - The solver reads a set in by their own press, so it is held to the rules of an overlay that is written by hand, and
//!   not to the narrower ones of a script ([`crate::plan`]). So a set that the program wrote can be read in again.

use std::collections::{BTreeMap, BTreeSet};

use c600_command::customisation::{Change, Origin, Parts};
use c600_command::keys::{BindingSpec, RoutingClass};
use c600_kernel::json::{self, Value};

use crate::entry::{has, left_out, one_each};
use crate::form::{binding, pretty, Binding, Overlay, Product};
use crate::lay::{chord, lay, Laid, GLOBAL, KEYBOARDS};
use crate::plan::content;
use crate::read::{Document, Fault, Reason, MAX_TEXT};

/// The format of the file.
pub const KEYS_FORMAT: &str = "600-cell-keys-1";

/// The largest file that is read, in bytes: as much as an overlay file may have, which holds what a set holds.
pub const KEYS_MAX_BYTES: usize = crate::file::MAX_BYTES as usize;

/// The part of the overlay that a set is.
const KEYMAP: &str = "keymap";

/// A set of keys with its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeySet {
    pub name: String,
    pub bindings: Vec<Binding>,
}

impl KeySet {
    /// Reads a file's `bytes`, whole or not at all.
    pub fn parse(bytes: &[u8]) -> Result<KeySet, Fault> {
        let document = Document::parse(bytes)?;
        let root = document.root();
        let foreign = |fault: Fault| fault.because(Reason::Foreign);
        let format = root.field("format").map_err(foreign)?;
        let format = format.ok_or_else(|| foreign(root.fault("the field `format` is missing")))?;
        match format.leaf().and_then(Value::as_str) {
            Some(KEYS_FORMAT) => {}
            Some(later) if later.starts_with("600-cell-keys-") => {
                return Err(format.fault(format!("this program reads {KEYS_FORMAT}")).because(Reason::Newer));
            }
            _ => return Err(foreign(format.fault("not a set of keys"))),
        }
        let file = root.object(&["format", "name", "bindings"], &[])?;
        let bindings = file["bindings"].list()?.iter().map(binding).collect::<Result<_, _>>()?;
        Ok(KeySet { name: file["name"].words()?, bindings })
    }

    /// The file's text: one binding on a line, and the same text for the same set.
    pub fn text(&self) -> String {
        let file = json::object([
            ("format", Value::String(KEYS_FORMAT.to_owned())),
            ("name", Value::String(self.name.clone())),
            ("bindings", Value::Array(self.bindings.iter().map(Binding::json).collect())),
        ]);
        let mut text = String::new();
        pretty(&file, 0, &mut text);
        text.push('\n');
        text
    }
}

/// The name of a set that is saved as `file`: the file's name without its folder and its last ending, as one line of at
/// most [`MAX_TEXT`] characters.
pub fn name_of(file: &str) -> String {
    let last = file.rsplit(['/', '\\']).next().unwrap_or_default();
    let stem = last.rsplit_once('.').map_or(last, |(stem, _)| stem);
    let name: String = stem.chars().filter(|c| !c.is_control()).take(MAX_TEXT).collect();
    if name.trim().is_empty() {
        "Keys".to_owned()
    } else {
        name
    }
}

/// The keys of `overlay` as its file has them: the part that a change of the keys holds, and what a `KeymapRevisionRef`
/// digests.
pub fn own_keys(overlay: &Overlay) -> Value {
    Value::Array(overlay.keymap.iter().map(Binding::json).collect())
}

/// The solver's own keys that hold in `current` over `product`, as a set with the name `name`: what is left out of the
/// overlay does nothing and is no part of the set.
pub fn own_set(product: &Product, current: &Overlay, name: &str) -> KeySet {
    KeySet { name: name.to_owned(), bindings: lay(product, current).keymap }
}

/// Why nobody binds `key`, whatever the context and the row: Escape leaves whatever is open, Shift held at the start opens
/// safe mode, and Alt+F4 ends the program. None for every other key. It holds for an overlay by hand ([`lay()`]), a set that
/// is read in, a script's change ([`crate::plan`]) and a key that a program brings with it (the host's `register_row`).
pub fn ways_out(key: &str) -> Option<&'static str> {
    match key {
        "Escape" => Some("Escape always closes what is open, so it stays as it is"),
        "Shift" => Some("Shift held at the start opens safe mode, so it stays as it is"),
        "Alt+F4" => Some("Alt+F4 always ends the program, so it stays as it is"),
        _ => None,
    }
}

/// A binding of a set that is not read in, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefusedKey {
    pub key: String,
    pub why: String,
}

/// What reading a set in would do to the keys in force: how many places have a command that had none, how many have
/// another one, how many have none any more, and the bindings that are not read in, in the file's order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyCheck {
    pub name: String,
    pub new: usize,
    pub changed: usize,
    pub lost: usize,
    pub refused: Vec<RefusedKey>,
}

impl KeyCheck {
    /// Whether reading the set in changes no key.
    pub fn idle(&self) -> bool {
        self.new + self.changed + self.lost == 0
    }

    /// The check's answer: `{"name", "new", "changed", "lost", "refused": [{"key", "why"}]}`.
    pub fn json(&self) -> Value {
        let refused = |one: &RefusedKey| {
            json::object([("key", Value::String(one.key.clone())), ("why", Value::String(one.why.clone()))])
        };
        json::object([
            ("name", Value::String(self.name.clone())),
            ("new", Value::Int(self.new as i64)),
            ("changed", Value::Int(self.changed as i64)),
            ("lost", Value::Int(self.lost as i64)),
            ("refused", Value::Array(self.refused.iter().map(refused).collect())),
        ])
    }
}

/// What `set` makes of `current`, an overlay with one entry for each place: the overlay with the set's bindings that
/// hold in the place of its own keys, its result, and the bindings that do not hold.
fn read_in(product: &Product, current: &Overlay, set: &KeySet) -> (Overlay, Laid, Vec<RefusedKey>) {
    let mut refused: BTreeMap<usize, String> = BTreeMap::new();
    let mut asked = Vec::new();
    for (i, binding) in set.bindings.iter().enumerate() {
        match ways_out(&binding.key) {
            Some(why) => drop(refused.insert(i, why.to_owned())),
            None => asked.push(i),
        }
    }
    let bindings = |places: &[usize]| places.iter().map(|&i| set.bindings[i].clone()).collect();
    let mut next = Overlay { keymap: bindings(&asked), ..current.clone() };
    let mut laid = lay(product, &next);
    // A binding may hold only because another one that goes is there, so the set is laid until every binding holds.
    loop {
        let why: BTreeMap<&str, &str> =
            laid.dropped.iter().map(|one| (one.place.as_str(), one.message.as_str())).collect();
        let gone = |at: usize| why.get(format!("keymap[{at}]").as_str()).map(|&why| why.to_owned());
        let out: BTreeMap<usize, String> =
            asked.iter().enumerate().filter_map(|(at, &i)| Some((i, gone(at)?))).collect();
        if out.is_empty() {
            break;
        }
        asked.retain(|i| !out.contains_key(i));
        refused.extend(out);
        next.keymap = bindings(&asked);
        laid = lay(product, &next);
    }
    let named = |(i, why): (usize, String)| {
        let Binding { key, context, .. } = &set.bindings[i];
        let why = if context == GLOBAL { why } else { format!("{why} ({context})") };
        RefusedKey { key: key.clone(), why }
    };
    (next, laid, refused.into_iter().map(named).collect())
}

/// What `key` does in `context`: its row and the row's argument, from the window's keys or, where the window has none,
/// from the router's keys of the whole window.
fn does(laid: &Laid, (context, key): &(String, String)) -> Option<(String, Option<String>)> {
    if let Some(held) = laid.keys.get(&(context.clone(), key.clone())) {
        return Some((held.command.clone(), held.argument.clone()));
    }
    let chord = chord(key).filter(|_| context == GLOBAL)?;
    let here = |spec: &&BindingSpec| {
        spec.context == RoutingClass::Global
            && spec.sequence.len() == 1
            && spec.sequence[0].resolve(&KEYBOARDS[0]) == Some(chord)
    };
    laid.router.iter().flatten().find(here).map(|spec| (spec.command.clone(), None))
}

/// What reading `set` in would do to the keys that `current` puts in force over `product`. It changes nothing.
pub fn check(product: &Product, current: &Overlay, set: &KeySet) -> KeyCheck {
    let before = lay(product, current);
    let (next, after, refused) = read_in(product, &one_each(current, &before), set);
    let places: BTreeSet<(String, String)> =
        current.keymap.iter().chain(&next.keymap).map(|held| (held.context.clone(), held.key.clone())).collect();
    let mut found = KeyCheck { name: set.name.clone(), new: 0, changed: 0, lost: 0, refused };
    for place in &places {
        match (does(&before, place), does(&after, place)) {
            (None, Some(_)) => found.new += 1,
            (Some(_), None) => found.lost += 1,
            (Some(was), Some(is)) if was != is => found.changed += 1,
            _ => {}
        }
    }
    found
}

/// The overlay with `set` read in over `current` as it is now, and the change that leads there: the solver's own keys
/// as a whole, for the solver to confirm. `sha256` is the digest of the bytes that were checked. An error when the set
/// changes no key.
pub fn plan_keys(
    product: &Product,
    current: &Overlay,
    set: &KeySet,
    sha256: &str,
) -> Result<(Overlay, Change), String> {
    let current = &one_each(current, &lay(product, current));
    let before = lay(product, current);
    if check(product, current, set).idle() {
        return Err(format!("your keys are those of {} already", set.name));
    }
    let (overlay, _, _) = read_in(product, current, set);
    let keymap = |of: &Overlay| -> Parts { BTreeMap::from([(KEYMAP.to_owned(), own_keys(of))]) };
    let change = Change {
        base: content(current),
        next: content(&overlay),
        before: keymap(current),
        after: keymap(&overlay),
        left_out: left_out(current, &before)
            .into_iter()
            .map(|(entry, _)| entry)
            .filter(|entry| !has(&overlay, entry))
            .collect(),
        origin: Origin::Keys { name: set.name.clone(), sha256: sha256.to_owned() },
    };
    Ok((overlay, change))
}
