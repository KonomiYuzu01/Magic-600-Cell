//! Planted faults: made ends of a row that the judge must not take for the one that the catalogue states.
use std::collections::BTreeMap;

use c600_kernel::json::{self, Value};

use crate::checks::unfinished;
use crate::judge::{Look, Sent, AS_STATED, NOT_AS_STATED, NOT_PLAYED, NOT_SHOWN};
use crate::stand::text;

fn look(files: &[(&str, &str)]) -> Look {
    let files =
        files.iter().map(|(name, digest)| ((*name).to_owned(), (*digest).to_owned())).collect::<BTreeMap<_, _>>();
    let [status, preview, phases, documents, jobs, research] = [(); 6].map(|()| Value::Null);
    Look { status, preview, phases, documents, jobs, research, files }
}

/// A row that the host answered with `answer` and whose only receipt has `status`.
fn sent(answer: &[(&str, &str)], status: Option<&str>) -> Sent {
    let words =
        |list: &[(&str, &str)]| Value::Object(list.iter().map(|(name, one)| ((*name).to_owned(), text(one))).collect());
    let receipt = status.map(|status| {
        let history = words(&[("changed", "none")]);
        json::object([("status", text(status)), ("outcome", text("no_effect")), ("history", history)])
    });
    Sent {
        unavailable: Value::Null,
        answer: json::object([("status", words(answer))]),
        broken: None,
        receipts: receipt.into_iter().collect(),
        result: String::new(),
        value: Value::Null,
        before: look(&[]),
        after: look(&[]),
        all: Vec::new(),
    }
}

fn judged(sent: &Sent, terminal: &str) -> (&'static str, String) {
    let verdict = sent.judge(&json::object([("expect", text("completes")), ("terminal", text(terminal))]));
    (verdict.result, verdict.reason)
}

const RUNNING: &[(&str, &str)] = &[("name", "running")];
const KINDS: [&str; 5] = ["preview_ready", "query", "file", "workspace", "view_published"];

/// `judge` says `as stated` for the kind `is` alone.
fn only(sent: &Sent, is: &str) {
    for kind in KINDS {
        let (result, reason) = judged(sent, &format!("completed({kind})"));
        assert_eq!(result, if kind == is { AS_STATED } else { NOT_AS_STATED }, "{kind} for {is}: {reason}");
    }
}

#[test]
fn a_job_that_gives_nothing_is_of_no_stated_kind() {
    let nothing = sent(RUNNING, Some("completed"));
    for kind in KINDS {
        let (result, reason) = judged(&nothing, &format!("completed({kind})"));
        // No window stands beside the player that would show the view.
        assert_eq!(result, if kind == "view_published" { NOT_SHOWN } else { NOT_AS_STATED }, "{kind}: {reason}");
        assert!(reason.contains("completed(nothing that shows its kind)"), "{reason}");
    }
}

#[test]
fn a_job_is_of_the_kind_that_it_gives() {
    let value = json::object([("file", text("docs/a")), ("sha256", text("d1"))]);
    let mut answered = sent(RUNNING, Some("completed"));
    (answered.result, answered.value) = ("document".to_owned(), value);
    only(&answered, "query");
    answered.after = look(&[("docs/a", "d1")]);
    only(&answered, "file");
    // The file that the result names holds something else.
    answered.after = look(&[("docs/a", "d2")]);
    only(&answered, "nothing");
    let mut shown = sent(RUNNING, Some("completed"));
    shown.result = "preview".to_owned();
    only(&shown, "preview_ready");
    let mut moved = sent(RUNNING, Some("completed"));
    moved.after.documents = text("another");
    only(&moved, "workspace");
}

#[test]
fn a_preview_that_only_its_answer_names_is_none() {
    let mut named = sent(&[("name", "completed"), ("kind", "preview_ready")], Some("completed"));
    only(&named, "nothing");
    named.result = "preview".to_owned();
    only(&named, "preview_ready");
}

#[test]
fn only_a_completed_row_shows_what_it_leaves_alone() {
    let ended = |sent: &Sent| unfinished(sent).map(|verdict| verdict.result);
    assert_eq!(ended(&sent(RUNNING, Some("committed"))), None);
    assert_eq!(ended(&sent(RUNNING, Some("completed"))), None);
    for status in ["accepted", "running", "refused", "failed", "cancelled", "unknown_outcome", ""] {
        assert_eq!(ended(&sent(RUNNING, Some(status))), Some(NOT_SHOWN), "{status}");
    }
    assert_eq!(ended(&sent(RUNNING, None)), Some(NOT_SHOWN), "still running");
    assert_eq!(ended(&sent(&[("name", "completed")], None)), Some(NOT_SHOWN), "without a receipt");
    let mut unbuilt = sent(RUNNING, Some("refused"));
    unbuilt.receipts = vec![json::object([("status", text("refused")), ("code", text("KN5:input.row_not_built"))])];
    assert_eq!(ended(&unbuilt), Some(NOT_PLAYED));
}
