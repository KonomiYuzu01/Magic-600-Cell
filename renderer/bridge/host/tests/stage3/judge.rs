//! What happened to an entry against what the catalogue states of it.
use std::collections::BTreeMap;

use c600_kernel::json::Value;

use crate::effects::effect as effect_of;
use crate::stand::{at, find, said, word};

/// A line of the results without the fields that every entry shares.
#[derive(Clone, Debug)]
pub struct Verdict {
    pub result: &'static str,
    pub reason: String,
}

pub const AS_STATED: &str = "as stated";
pub const NOT_AS_STATED: &str = "not as stated";
pub const NOT_PLAYED: &str = "not played";
/// The row was sent and ended, but nothing that the player can read shows the point of the entry. It is no pass.
pub const NOT_SHOWN: &str = "not shown";
pub const SEEN: &str = "seen";
/// A context's solve was made; no entry of the catalogue ends so.
pub const MADE: &str = "made";
pub const RESULTS: [&str; 6] = [AS_STATED, NOT_AS_STATED, NOT_PLAYED, NOT_SHOWN, SEEN, MADE];

impl Verdict {
    pub fn when(holds: bool, reason: String) -> Verdict {
        Verdict { result: if holds { AS_STATED } else { NOT_AS_STATED }, reason }
    }

    /// The line of an entry that brought the player down: a fault, unless the catalogue states no outcome for it.
    pub fn broke(entry: &Value, reason: String) -> Verdict {
        let unstated = word(entry, "expect") == "unstated";
        Verdict { result: if unstated { SEEN } else { NOT_AS_STATED }, reason }
    }

    pub fn not_played(why: impl Into<String>) -> Verdict {
        Verdict { result: NOT_PLAYED, reason: why.into() }
    }

    pub fn not_shown(why: impl Into<String>) -> Verdict {
        Verdict { result: NOT_SHOWN, reason: why.into() }
    }

    /// Whether the entry's point was looked at, whatever came of it.
    pub fn looked(&self) -> bool {
        ![NOT_PLAYED, NOT_SHOWN].contains(&self.result)
    }
}

/// What a solve holds at one moment, without what only names the opening.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub status: Value,
    pub preview: Value,
    /// The draft's phases while a preview stands, or null.
    pub phases: Value,
    pub documents: Value,
    /// The live jobs and the finished jobs' results.
    pub jobs: Value,
    /// The state, the revision and the data of the research session beside the solve.
    pub research: Value,
    /// The files beside the solve, by their digests.
    pub files: BTreeMap<String, String>,
}

impl Look {
    pub fn digest(&self) -> String {
        word(&self.status, "revision/digest")
    }

    /// The first thing in which `self` and `after` differ.
    pub fn changed(&self, after: &Look) -> Option<String> {
        let mut parts = Vec::new();
        for part in ["revision", "mechanical", "workspace", "desk", "protection", "drafts", "practice", "inventory"] {
            if at(&self.status, part) != at(&after.status, part) {
                parts.push(part);
            }
        }
        if at(&self.preview, "preview") != at(&after.preview, "preview") {
            parts.push("the pending preview");
        }
        if self.documents != after.documents {
            parts.push("the documents");
        }
        if self.research != after.research {
            parts.push("the research session");
        }
        (!parts.is_empty()).then(|| parts.join(", "))
    }
}

/// Everything that is known of one sent row.
pub struct Sent {
    /// Why the host's palette had the row as unavailable before it was sent, or null.
    pub unavailable: Value,
    /// The host's answer to the call, or null when the call itself failed.
    pub answer: Value,
    /// The code and the words of a call that failed.
    pub broken: Option<(i32, String)>,
    /// The receipts of the row that came of it.
    pub receipts: Vec<Value>,
    /// The type of the job's result, or an empty text.
    pub result: String,
    /// The result itself, or null.
    pub value: Value,
    pub before: Look,
    pub after: Look,
    /// Every receipt of the opening, the running program's among them.
    pub all: Vec<Value>,
}

pub const NOT_BUILT: &str = "KN5:input.row_not_built";

/// What stands for the kind of a completion that nothing shows.
const NO_KIND: &str = "nothing that shows its kind";

/// Codes that say that the row is closed in this state, whatever its arguments: the palette can know them before the press.
const GATES: [&str; 7] = [
    "KN5:capability.",
    "KN5:input.menu_word_needs_jumble_on",
    "KN5:input.retained_tool_needs_jumble_off",
    NOT_BUILT,
    "KN5:stale.no_fresh_preview",
    "KN5:stale.undo_superseded",
    "KN5:unknown_outcome.read_only_recovery",
];

impl Sent {
    fn receipt(&self) -> &Value {
        self.receipts.last().unwrap_or(&Value::Null)
    }

    /// The code of a refusal: the receipt's, or that in the words of a call that failed.
    pub fn code(&self) -> String {
        let code = word(self.receipt(), "code");
        if !code.is_empty() {
            return code;
        }
        let code = word(&self.answer, "status/error/code");
        if !code.is_empty() {
            return code;
        }
        let words = self.broken.as_ref().map(|(_, words)| words.as_str()).unwrap_or_default();
        let head = words.split_whitespace().next().unwrap_or_default().trim_end_matches(':');
        let typed = head.split_once(':').is_some_and(|(family, name)| family.len() == 3 && name.contains('.'));
        if typed {
            head.to_owned()
        } else {
            String::new()
        }
    }

    /// How the row ended in the catalogue's words: `committed`, `refused`, `completed(workspace)` and so on.
    pub fn terminal(&self) -> String {
        let receipt = self.receipt();
        if self.receipts.is_empty() {
            let running = word(&self.answer, "status/name") == "running";
            return if self.broken.is_some() {
                "refused".to_owned()
            } else if running {
                "still running".to_owned()
            } else {
                format!("{} without a receipt", word(&self.answer, "status/name"))
            };
        }
        // A row that the shell refuses before it reaches the layer has a receipt without a layer status.
        let status = word(receipt, "status");
        match status.as_str() {
            "" => word(receipt, "outcome"),
            "completed" => {
                let named = word(&self.answer, "status/kind");
                let kind = match named.as_str() {
                    "" => self.gave(),
                    "preview_ready" if self.result != "preview" => "preview_ready, but there is no preview",
                    named => named,
                };
                format!("completed({kind})")
            }
            _ => status,
        }
    }

    /// The kind of a finished job's completion. Its receipt names none (results.rs), so the kind is what the job really
    /// gave: a preview, a file, a change of the workspace, or a typed answer and nothing else.
    fn gave(&self) -> &'static str {
        let (file, digest) = (word(&self.value, "file"), word(&self.value, "sha256"));
        let is = |look: &Look| (look.status.clone(), look.documents.clone(), look.research.clone());
        if self.result == "preview" {
            "preview_ready"
        } else if self.written() {
            // A result that names its file names what lies there.
            let fits = file.is_empty() || self.after.files.get(&file) == Some(&digest);
            if fits {
                "file"
            } else {
                "a file that is not the one of its result"
            }
        } else if word(self.receipt(), "history/changed") != "none" || is(&self.before) != is(&self.after) {
            "workspace"
        } else if self.value != Value::Null {
            "query"
        } else {
            NO_KIND
        }
    }

    /// Whether a file came or changed. The research session keeps its own store beside the files that it exports, and what
    /// it imports is a file of its archive there.
    fn written(&self) -> bool {
        let own = |name: &str| name.starts_with("research_session/own/");
        let archive = |name: &str| name.starts_with("research_session/own/research/files/");
        let new = self.after.files.iter().filter(|(name, digest)| self.before.files.get(*name) != Some(*digest));
        new.into_iter().any(|(name, _)| !own(name) || archive(name))
    }

    /// Whether the row did what it does, so that there is something to look at.
    pub fn completed(&self) -> bool {
        let terminal = self.terminal();
        terminal == "committed" || terminal.starts_with("completed(")
    }

    /// What the rule for every entry asks: one typed terminal receipt, a refusal that changes nothing, an availability that
    /// agrees with the answer, and a digest that moves only with a commit.
    fn always(&self) -> Option<String> {
        let (terminal, receipt) = (self.terminal(), self.receipt());
        if self.receipts.is_empty() {
            return Some(format!("no receipt: {}", self.told()));
        }
        if self.receipts.len() > 1 {
            return Some(format!("{} receipts for one press", self.receipts.len()));
        }
        if ["accepted", "running"].contains(&terminal.as_str()) {
            return Some(format!("its only receipt is `{terminal}`, which is no terminal"));
        }
        let refused = terminal == "refused";
        if refused && self.code().is_empty() {
            return Some(format!("refused without a typed code: {}", said(receipt)));
        }
        if let Some(changed) = self.before.changed(&self.after).filter(|_| refused) {
            return Some(format!("refused with {}, and yet it changed {changed}", self.code()));
        }
        if self.before.digest() != self.after.digest() && terminal != "committed" {
            return Some(format!("the state's digest moved with `{terminal}`"));
        }
        let gate = |code: &str| GATES.iter().any(|gate| code.starts_with(gate));
        match self.unavailable.as_str() {
            Some(code) if !refused => Some(format!("the palette has the row as {code}, and yet it is {terminal}")),
            None if refused && gate(&self.code()) => {
                Some(format!("the palette has the row as available, and yet it is refused with {}", self.code()))
            }
            _ => None,
        }
    }

    /// Whether the row was refused and nothing that the player reads moved, so that the solve serves the next entry too.
    pub fn untouched(&self) -> bool {
        self.terminal() == "refused"
            && self.before.changed(&self.after).is_none()
            && self.before.jobs == self.after.jobs
    }

    /// What happened, in one line.
    pub fn told(&self) -> String {
        let terminal = self.terminal();
        let words = match (&self.broken, self.receipts.is_empty()) {
            (Some((code, words)), true) => format!("the call answered {code}: {words}"),
            _ => said(self.receipt()),
        };
        if words.is_empty() {
            terminal
        } else {
            format!("{terminal}: {words}")
        }
    }

    /// Whether a view that the row is stated to publish cannot be told from none: the job gave nothing at all, and the player
    /// has no window that would show the view. Every other kind shows itself, so a job that gives nothing is not of it.
    fn hidden(&self, stated: &str) -> bool {
        stated == "completed(view_published)" && self.terminal() == format!("completed({NO_KIND})")
    }

    pub fn judge(&self, entry: &Value) -> Verdict {
        let effect = find(entry, "effect").and_then(Value::as_str);
        let effect = effect.map(|name| effect_of(name, &self.before, &self.after, &self.all));
        let mut happened = self.told();
        if let Some(Ok(effect) | Err(effect)) = &effect {
            happened = format!("{happened}; {effect}");
        }
        let (expect, stated) = (word(entry, "expect"), word(entry, "terminal"));
        if expect == "unstated" {
            return Verdict { result: SEEN, reason: happened };
        }
        let codes: Vec<&str> = find(entry, "codes")
            .and_then(Value::as_array)
            .unwrap_or_default()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        let refused = self.terminal() == "refused";
        let (hidden, ends) = (self.hidden(&stated), self.terminal() == stated);
        let ends = ends || hidden;
        let coded = codes.is_empty() || codes.contains(&self.code().as_str());
        let wrong = match expect.as_str() {
            "completes" if !ends => Some(format!("stated {stated}; {happened}")),
            "refused" if !refused => Some(format!("stated refused; {happened}")),
            "refused" if !coded => Some(format!("stated refused with {}; {happened}", codes.join(" or "))),
            "depends" if refused && !coded => {
                Some(format!("stated {stated} or refused with {}; {happened}", codes.join(" or ")))
            }
            "depends" if !refused && !ends => Some(format!("stated {stated} or refused; {happened}")),
            _ => None,
        };
        // The end is the point of the entry; what holds for every entry is told only when the end is as stated.
        match wrong.or_else(|| self.always()).or(effect.and_then(Result::err)) {
            Some(wrong) => Verdict { result: NOT_AS_STATED, reason: wrong },
            None if hidden => Verdict::not_shown(format!("stated {stated}; {happened}")),
            None => Verdict { result: AS_STATED, reason: happened },
        }
    }
}
