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
