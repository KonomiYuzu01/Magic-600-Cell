//! The host's workspace envelope. Document references are opaque comparison keys.
//! Never resolve one, even when the text looks like a file name.
use super::codes::{DIGEST, FORMAT, IDENTITY, SIZE};
use crate::command_store::object_name;
use c600_command::Error;
use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};
use std::collections::BTreeSet;

pub const MAX_BYTES: usize = 16 * 1024 * 1024;
pub fn validate(value: &Value) -> Result<(), Error> {
    let bad = || Error::new(FORMAT, "invalid session document inventory");
    let mut ids = BTreeSet::new();
    for tab in value.get("tabs").and_then(Value::as_array).ok_or_else(bad)? {
        let id = tab.get("id").and_then(Value::as_str).filter(|s| !s.is_empty()).ok_or_else(bad)?;
        if !ids.insert(id)
            || tab.get("text").and_then(Value::as_str).is_none()
            || !matches!(tab.get("dirty"), Some(Value::Bool(_)))
            || !matches!(
                (tab.get("file"), tab.get("saved")),
                (Some(Value::Null), Some(Value::Null)) | (Some(Value::String(_)), Some(Value::String(_)))
            )
            || tab.get("saved").and_then(Value::as_str).is_some_and(|s| !object_name(s))
        {
            return Err(bad());
        }
    }
    match value.get("active") {
        Some(Value::Null) => (),
        Some(Value::String(id)) if ids.contains(id.as_str()) => (),
        _ => return Err(bad()),
    }
    value.get("start_actions").and_then(Value::as_array).ok_or_else(bad)?;
    Ok(())
}

pub fn workspace(session: &str, model: &str, set: &str, order: &str, value: Value) -> Result<Value, Error> {
    validate(&value)?;
    let text = |s: &str| Value::String(s.to_owned());
    let built = json::object([
        ("version", Value::Int(1)),
        ("session", text(session)),
        ("identity", text(model)),
        ("set", text(set)),
        ("order", text(order)),
        ("sha256", text(&sha256_hex(value.canonical().as_bytes()))),
        ("inventory", value),
    ]);
    let encoded = built.canonical();
    size(encoded.len())?;
    super::codec::charge("json_depth", super::codec::depth(encoded.as_bytes()) as u128)
        .map_err(|e| Error::new(e.code, e.to_string()))?;
    Ok(built)
}
pub(super) fn size(len: usize) -> Result<(), Error> {
    if len > MAX_BYTES {
        Err(Error::new(SIZE, "session inventory exceeds size limit"))
    } else {
        Ok(())
    }
}
pub fn read(bytes: &[u8], session: &str, model: &str, set: &str, order: &str) -> Result<Value, Error> {
    size(bytes.len())?;
    super::codec::charge("json_depth", super::codec::depth(bytes) as u128)
        .map_err(|e| Error::new(e.code, e.to_string()))?;
    let stored = json::parse(bytes).map_err(|_| Error::new(FORMAT, "damaged session inventory"))?;
    let value = stored.get("inventory").ok_or_else(|| Error::new(FORMAT, "unknown inventory format"))?;
    let want = workspace(session, model, set, order, value.clone())?;
    if want.get("sha256") != stored.get("sha256") {
        return Err(Error::new(DIGEST, "inventory digest"));
    }
    if want != stored {
        return Err(Error::new(IDENTITY, "foreign or newer inventory, model or twist menu"));
    }
    Ok(stored)
}

/// Folder grants and absolute paths have no meaning at the receiving end.
pub(crate) fn leaf(s: &str) -> Option<&str> {
    s.rsplit(['/', '\\', ':']).next().filter(|name| {
        !matches!(*name, "" | "." | "..") && !name.chars().any(char::is_control) && !crate::place::temporary_name(name)
    })
}

/// Keep a portable, unique tab key even when two folders held the same name.
pub(crate) fn key(s: &str, ids: &mut BTreeSet<String>) -> String {
    let base = leaf(s).unwrap_or("document");
    let mut key = base.to_owned();
    let mut n = ids.len() + 1;
    while key == "session" || !ids.insert(key.clone()) {
        key = format!("{base}-{n}");
        n += 1;
    }
    key
}

/// Reject local references in structured metadata. Authored tab contents are
/// handled separately and are never searched, rewritten or interpreted.
pub(crate) fn portable(value: &Value) -> bool {
    let local = |s: &str| {
        s.contains('\\')
            || s.contains(":/")
            || s.starts_with(['/', '~'])
            || s.contains("../")
            || crate::place::temporary_name(s)
    };
    match value {
        Value::String(s) => !local(s),
        Value::Array(items) => items.iter().all(portable),
        Value::Object(fields) => fields.iter().all(|(k, v)| !local(k) && portable(v)),
        _ => true,
    }
}

// Host preferences are either a settings object or Appearance.Store's
// newline-separated settings. A lone escape or a tilde is legal in a value.
// A tab's file is the only structured file reference in the host inventory.
// Unknown extensions receive no such exemption.
fn setting(name: &str) -> bool {
    matches!(name, "theme" | "density" | "scale" | "contrast" | "scene" | "character" | "motion" | "rewards")
        || name.starts_with("knob.") && leaf(name) == Some(name)
}

fn local_path(s: &str) -> bool {
    s.contains(":/")
        || s.contains(":\\")
        || s.contains("\\\\")
        || s.starts_with('/')
        || s.starts_with("~/")
        || s.starts_with("~\\")
        || s.contains("../")
        || s.contains("..\\")
        || s.starts_with('\\') && s.len() > 1
        || crate::place::temporary_name(s)
}

fn settings(value: &mut Value) -> bool {
    match value {
        Value::Object(fields) => {
            let n = fields.len();
            fields.retain(|key, value| {
                leaf(key) == Some(key)
                    && match value {
                        Value::String(s) if setting(key) => !local_path(s),
                        _ => portable(value),
                    }
            });
            n != fields.len()
        }
        Value::String(s) => {
            let mut omitted = false;
            let filtered: String = s
                .split_inclusive('\n')
                .filter(|line| {
                    let keep = match line.trim_end().split_once('=') {
                        Some((key, val)) if setting(key) => !local_path(val),
                        _ => portable(&Value::String(line.to_string())),
                    };
                    omitted |= !keep;
                    keep
                })
                .collect();
            if omitted {
                *s = filtered;
            }
            omitted
        }
        _ if !portable(value) => {
            *value = Value::Null;
            true
        }
        _ => false,
    }
}

pub(super) fn preferences(raw: &str) -> Result<Option<String>, Error> {
    let mut v = json::parse(raw.as_bytes()).map_err(|_| Error::new(FORMAT, "invalid reference preferences"))?;
    Ok(settings(&mut v).then(|| v.canonical()))
}

/// Rebuild the envelope after detaching every grant. The saved digest
/// remains a comparison key and confers no access to the named file.
pub(super) fn detached(mut stored: Value) -> Result<(Value, bool, bool), Error> {
    let Value::Object(fields) = &mut stored else { unreachable!() };
    let value = fields.get_mut("inventory").unwrap();
    let Value::Object(inventory) = value else { unreachable!() };
    let active = inventory.get("active").cloned();
    let mut ids = BTreeSet::new();
    let mut selected = None;
    let mut detached = false;
    let mut omitted = false;
    let Value::Array(tabs) = inventory.get_mut("tabs").unwrap() else { unreachable!() };
    for tab in tabs {
        let Value::Object(tab) = tab else { unreachable!() };
        let id = tab.get_mut("id").unwrap();
        let new = Value::String(key(id.as_str().unwrap(), &mut ids));
        if Some(&*id) == active.as_ref() {
            selected = Some(new.clone());
        }
        detached |= new != *id;
        *id = new;
        if let Some(Value::String(file)) = tab.get_mut("file") {
            *file = leaf(file).unwrap_or("document").to_owned();
            detached = true;
        }
        tab.retain(|k, v| {
            let keep =
                matches!(k.as_str(), "id" | "file" | "text" | "saved" | "dirty") || leaf(k) == Some(k) && portable(v);
            omitted |= !keep;
            keep
        });
    }
    if let Some(id) = selected {
        inventory.insert("active".into(), id);
    }
    inventory.retain(|k, v| {
        let keep = match k.as_str() {
            "tabs" | "active" => true,
            "preferences" => {
                omitted |= settings(v);
                true
            }
            "start_actions" => {
                // Replay data is in the journal. Only retain whole portable descriptions.
                if let Value::Array(actions) = v {
                    let n = actions.len();
                    actions.retain(portable);
                    omitted |= actions.len() != n;
                }
                true
            }
            _ => leaf(k) == Some(k) && portable(v),
        };
        omitted |= !keep;
        keep
    });
    let digest = sha256_hex(value.canonical().as_bytes());
    fields.insert("sha256".into(), Value::String(digest));
    Ok((stored, detached, omitted))
}
