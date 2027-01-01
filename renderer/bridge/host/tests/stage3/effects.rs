//! What a row does to the preview that stands open and to the program that runs, against the effects that the catalogue
//! names (`preview_open/...` and `program_running/...`).
use c600_kernel::json::Value;

use crate::judge::Look;
use crate::stand::{at, find, word};

/// The pending preview or the running program as one look shows it.
fn job(look: &Look) -> Option<&Value> {
    let jobs = find(&look.jobs, "jobs").and_then(Value::as_array)?;
    jobs.iter().find(|job| word(job, "row").starts_with("tool."))
}

fn preview(look: &Look) -> Value {
    at(&look.preview, "preview")
}

/// Whether the result of the preview `id` is still that of the present state.
fn stale(look: &Look, id: &Value) -> bool {
    let results = find(&look.jobs, "results").and_then(Value::as_array).unwrap_or_default();
    results.iter().any(|result| result.get("job") == Some(id) && result.get("stale") == Some(&Value::Bool(true)))
}

/// What became of the preview: `kept`, `stale`, `replaced`, or the way it ended.
fn fate(before: &Look, after: &Look) -> String {
    let (was, is) = (preview(before), preview(after));
    if is == was {
        return if stale(after, &was) { "stale".to_owned() } else { "kept".to_owned() };
    }
    let end = at(&after.preview, "end");
    match (is, end.get("preview") == Some(&was)) {
        (Value::Null, true) => word(&end, "state"),
        // The preview that ended last is another one: the row's own, which ended after this one.
        (Value::Null, false) if word(&end, "state").is_empty() => "gone".to_owned(),
        (Value::Null, false) => format!("gone, and one of the row's own is {}", word(&end, "state")),
        _ => "replaced".to_owned(),
    }
}

/// What became of the running program: `goes on`, or the code and the status that its receipt ends with.
fn ran(before: &Look, after: &Look, receipts: &[Value]) -> String {
    let Some(was) = job(before) else { return "no program ran".to_owned() };
    if job(after).is_some_and(|is| is.get("job") == was.get("job")) {
        return "goes on".to_owned();
    }
    let ended = receipts.iter().find(|receipt| receipt.get("command") == was.get("command"));
    let Some(ended) = ended else { return "gone without a receipt".to_owned() };
    format!("{} with {}", word(ended, "outcome"), word(ended, "code"))
}

/// Whether the effect `name` came about: what happened, or what is wrong about it. `None` is an effect that needs more than
/// the receipts, with the words for it.
pub fn effect(name: &str, before: &Look, after: &Look, receipts: &[Value]) -> Result<String, String> {
    let (context, name) = name.split_once('/').expect("an effect has its context");
    let moved = before.digest() != after.digest();
    let (is, wanted): (String, &[&str]) = if context == "preview_open" {
        let wanted: &[&str] = match name {
            "committed" => &["committed"],
            "cancelled" => &["dropped"],
            "replaced" => &["replaced"],
            "own-preview" => &["gone, and one of the row's own is committed"],
            "by-undo-target" | "discarded" if moved => &["dropped", "stale"],
            "discarded" => &["dropped", "stale"],
            // The preview reads the draft, so a row that wrote the draft makes it stale by the same rule.
            "unread-edit" if before.phases != after.phases => &["stale", "kept"],
            "by-undo-target" | "no-state-move" | "refused-commit" | "transient" | "unread-edit" | "kept" => &["kept"],
            "protection" => &["stale"],
            "draft" => &["stale", "replaced"],
            "exit" => &["kept", "dropped"],
            // The solve that is open afterwards is another one, and it has no preview.
            "session-switch" => &["gone"],
            _ => &[],
        };
        (format!("the preview is {}", fate(before, after)), wanted)
    } else {
        let wanted: &[&str] = match name {
            "stopped" => &["cancelled with KN7:cancelled.by_user"],
            "replaced" => &["cancelled with KN7:cancelled.revision_replaced"],
            "by-undo-target" if moved => &["cancelled with KN7:cancelled.revision_replaced"],
            "by-undo-target" | "no-state-move" | "refused-commit" | "goes-on" => &["goes on"],
            "session-switch" => &["cancelled with m6h:cancelled.session_closed"],
            // `exit` is the window's: it asks, and only then the solve closes.
            _ => &[],
        };
        (format!("the program {}", ran(before, after, receipts)), wanted)
    };
    // An effect that these receipts do not show is told and not judged.
    if wanted.is_empty() || wanted.iter().any(|wanted| is.ends_with(wanted)) {
        Ok(is)
    } else {
        Err(format!("stated {context}/{name} ({}); {is}", wanted.join(" or ")))
    }
}
