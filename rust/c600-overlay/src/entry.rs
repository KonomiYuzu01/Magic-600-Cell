//! The entries of an overlay file, each by its field and its value (K2's package C2; draft). An entry is then the same
//! one wherever it stands in the file, and one that is not in force is told from any other with the same reason.

use std::collections::BTreeMap;

use c600_command::customisation::Entry;
use c600_kernel::json::Value;

use crate::form::{Binding, Overlay};
use crate::lay::Laid;

/// The field of a key's binding.
pub(crate) fn key_field(context: &str, key: &str) -> String {
    format!("keymap.{context}.{key}")
}

/// Every entry of `overlay`, with its place in the file as [`Dropped`](crate::Dropped) names it.
fn entries(overlay: &Overlay) -> Vec<(String, Entry)> {
    let mut all = Vec::new();
    let mut add = |place: String, field: String, value: Value| all.push((place, Entry { field, value }));
    for (i, layout) in overlay.layouts.iter().enumerate() {
        add(format!("layouts[{i}]"), format!("layouts.{}", layout.id), layout.json());
    }
    for (i, held @ Binding { context, key, .. }) in overlay.keymap.iter().enumerate() {
        add(format!("keymap[{i}]"), key_field(context, key), held.json());
    }
    for (i, tool) in overlay.tools.iter().enumerate() {
        add(format!("tools[{i}]"), format!("tools.{}", tool.replaces), tool.json());
    }
    let theme = overlay.theme.json();
    for (name, value) in theme.as_object().into_iter().flatten() {
        let Some(families) = value.as_object() else {
            add(format!("theme.{name}"), format!("theme.{name}"), value.clone());
            continue;
        };
        for (family, values) in families {
            for (one, value) in values.as_object().into_iter().flatten() {
                let field = format!("theme.{name}.{family}.{one}");
                add(field.clone(), field, value.clone());
            }
        }
    }
    all
}

/// Every entry of `overlay`, with the reason why `laid`, which was made of it, leaves it out.
fn reasoned(overlay: &Overlay, laid: &Laid) -> Vec<(Entry, Option<String>)> {
    let why: BTreeMap<&str, &str> = laid.dropped.iter().map(|one| (one.place.as_str(), one.message.as_str())).collect();
    entries(overlay).into_iter().map(|(place, entry)| (entry, why.get(place.as_str()).map(|&why| why.into()))).collect()
}

/// The entries of `overlay` that `laid`, which was made of it, leaves out, each with the reason.
pub(crate) fn left_out(overlay: &Overlay, laid: &Laid) -> Vec<(Entry, String)> {
    reasoned(overlay, laid).into_iter().filter_map(|(entry, why)| Some((entry, why?))).collect()
}

/// Whether `overlay` has `entry`.
pub(crate) fn has(overlay: &Overlay, entry: &Entry) -> bool {
    entries(overlay).iter().any(|(_, held)| held == entry)
}

/// What a write changes at one field of the overlay file: `layouts.<id>`, `keymap.<context>.<key>`, `tools.<tool>` or
/// `theme.<name>`; null before or after where the file has nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct StoredChange {
    pub place: String,
    pub before: Value,
    pub after: Value,
    /// Why the entry after the write is not in force, or the one before it if that one holds or is gone; none when
    /// neither is left out.
    pub reason: Option<String>,
}

/// What differs between two overlay files, each with the result that was made of it, in the order of the fields. It
/// covers the entries that are not in force too, which [`changes`](crate::changes) cannot show.
pub fn stored_changes(before: (&Overlay, &Laid), after: (&Overlay, &Laid)) -> Vec<StoredChange> {
    type Side = Vec<(Value, Option<String>)>;
    let mut fields: BTreeMap<String, (Side, Side)> = BTreeMap::new();
    for (Entry { field, value }, why) in reasoned(before.0, before.1) {
        fields.entry(field).or_default().0.push((value, why));
    }
    for (Entry { field, value }, why) in reasoned(after.0, after.1) {
        let (gone, new) = fields.entry(field).or_default();
        match gone.iter().position(|(held, _)| *held == value) {
            Some(same) => drop(gone.remove(same)),
            None => new.push((value, why)),
        }
    }
    let mut all = Vec::new();
    for (place, (gone, new)) in fields {
        for i in 0..gone.len().max(new.len()) {
            let (before, was) = gone.get(i).cloned().unwrap_or((Value::Null, None));
            let (after, is) = new.get(i).cloned().unwrap_or((Value::Null, None));
            all.push(StoredChange { place: place.clone(), before, after, reason: is.or(was) });
        }
    }
    all
}
