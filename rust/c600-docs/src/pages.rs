//! D0's generated pages (LP6 milestone 2; PHS.34's complete documentation): a principle record rendered from its data
//! file, and the index of a generated folder. A record page is a view of the record's bytes, named by their digest,
//! with the state [`crate::record::admit`] gave it; it is never a second source, and the record file stays the one the
//! tool's explanation reads (EV5.2, EV5.3). Nothing here judges a record: the state comes from the caller's
//! admission, and a page shows a stale or refused record as stale or refused.

use crate::json::{self, Json};
use crate::record::State;

/// The record's top-level fields in the order the page shows them, with their headings. A field outside this list
/// is still shown, after them, under its own name, so that no part of a record is dropped from its page.
const SECTIONS: [(&str, &str); 8] = [
    ("specification", "Specification"),
    ("justification", "Justification"),
    ("instance", "Worked instance"),
    ("by_hand", "By hand"),
    ("binding", "Binding"),
    ("review", "Review"),
    ("entries", "Entries"),
    ("level", "Level"),
];

/// The header fields shown in the page's facts rather than as sections.
const HEADER: [&str; 4] = ["format", "version", "tool", "module"];

/// A readable label for a record field: underscores become spaces, the first letter is upper case.
fn label(key: &str) -> String {
    let text = key.replace('_', " ");
    let mut chars = text.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => text,
    }
}

fn scalar(value: &Json) -> Option<String> {
    match value {
        Json::Null => Some("none".to_string()),
        Json::Bool(b) => Some(b.to_string()),
        Json::Int(i) => Some(i.to_string()),
        Json::Text(t) => Some(t.replace('\n', " ")),
        Json::List(items) if items.is_empty() => Some("none".to_string()),
        Json::Object(fields) if fields.is_empty() => Some("none".to_string()),
        _ => None,
    }
}

/// Writes `value` as nested bullets at `depth`. A list of scalars stays on one line when it is short.
fn value(out: &mut String, value: &Json, depth: usize) {
    let indent = "  ".repeat(depth);
    match value {
        Json::Object(fields) => {
            for (key, v) in fields {
                match scalar(v) {
                    Some(text) => out.push_str(&format!("{indent}- {}: {text}\n", label(key))),
                    None => {
                        out.push_str(&format!("{indent}- {}:\n", label(key)));
                        self::value(out, v, depth + 1);
                    }
                }
            }
        }
        Json::List(items) => {
            for item in items {
                match (scalar(item), item) {
                    (Some(text), _) => out.push_str(&format!("{indent}- {text}\n")),
                    // An object item starts its bullet with its first field when that field is a scalar, and its
                    // other fields follow one level in.
                    (None, Json::Object(fields)) if fields.first().is_some_and(|(_, v)| scalar(v).is_some()) => {
                        let (key, first) = &fields[0];
                        let text = scalar(first).unwrap_or_default();
                        out.push_str(&format!("{indent}- {}: {text}\n", label(key)));
                        self::value(out, &Json::Object(fields[1..].to_vec()), depth + 1);
                    }
                    (None, _) => {
                        out.push_str(&format!("{indent}- Item:\n"));
                        self::value(out, item, depth + 1);
                    }
                }
            }
        }
        other => out.push_str(&format!("{indent}- {}\n", scalar(other).unwrap_or_default())),
    }
}

/// The words a record's admission state is shown with.
pub fn state_text(state: &State) -> String {
    match state {
        State::Current => "current: complete, bound to this module and written against its current decomposition".into(),
        State::Stale { parts, was, now } => format!(
            "stale: the decomposition changed from `{was}` to `{now}`, so the hand-written parts [{}] are stale (LB6.2)",
            parts.join(", ")
        ),
        State::Refused => "refused: incomplete or bound to other source (LB6.1)".into(),
    }
}

/// Where a record's page links: the record file and the module's reference page, relative to the page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecordLinks {
    pub record: String,
    pub reference: Option<String>,
}

/// A principle record's page: its facts, its admission state, and each part of the record in [`SECTIONS`]' order.
/// `bytes` are the record file's bytes; a file that is not JSON gives an error, never a page.
pub fn render_record(bytes: &[u8], state: &State, links: &RecordLinks) -> Result<String, String> {
    let doc = json::parse(bytes).map_err(|e| format!("the record is not JSON: {e}"))?;
    let fields = doc.as_object().ok_or("the record is not an object")?;
    let get = |key: &str| doc.get(key).and_then(scalar).unwrap_or_else(|| "none".into());
    let mut out = format!(
        "# Principle record: `{}`\n\nGenerated from the record file (D0, EV5.3); edit the record, not this page.\n\n",
        get("module")
    );
    out.push_str(&format!(
        "- Record file: [`{}`]({}) (`{}`)\n",
        links.record.trim_start_matches("../"),
        links.record,
        c600_digest::sha256_hex(bytes)
    ));
    if let Some(page) = &links.reference {
        out.push_str(&format!("- Module reference: [`{}`]({page})\n", get("module")));
    }
    out.push_str(&format!("- Tool: {}\n- Format: `{}` version {}\n", get("tool"), get("format"), get("version")));
    out.push_str(&format!("- Admission: {}\n", state_text(state)));
    out.push_str(
        "\nA record supplies the means of understanding a tool's principle. It does not certify that anyone \
         understands it (EV5.3, EV5.16), and a cited statement's word is that statement's word only.\n",
    );
    // A header field is shown in the facts only when it is a scalar; any other value gets its own section below, so
    // that no field is dropped.
    let mut shown: Vec<&str> =
        HEADER.iter().copied().filter(|k| doc.get(k).is_some_and(|v| scalar(v).is_some())).collect();
    for (key, heading) in SECTIONS {
        if let Some(v) = doc.get(key) {
            out.push_str(&format!("\n## {heading}\n\n"));
            match scalar(v) {
                Some(text) => out.push_str(&format!("{text}\n")),
                None => value(&mut out, v, 0),
            }
            shown.push(key);
        }
    }
    for (key, v) in fields {
        if shown.contains(&key.as_str()) {
            continue;
        }
        out.push_str(&format!("\n## {}\n\n", label(key)));
        match scalar(v) {
            Some(text) => out.push_str(&format!("{text}\n")),
            None => value(&mut out, v, 0),
        }
    }
    Ok(out)
}

/// One row of a generated index: the page's link text, its path relative to the index, and a short description.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexRow {
    pub name: String,
    pub page: String,
    pub description: String,
}

/// The index page of a generated folder, rows in the order given.
pub fn render_index(title: &str, preface: &str, rows: &[IndexRow]) -> String {
    let mut out = format!("# {title}\n\nGenerated (D0); edit the sources, not this page.\n\n{preface}\n\n");
    out.push_str("| Page | What it is |\n| --- | --- |\n");
    for r in rows {
        let escape = |t: &str| t.replace('|', "\\|").replace('\n', " ");
        out.push_str(&format!("| [`{}`]({}) | {} |\n", escape(&r.name), escape(&r.page), escape(&r.description)));
    }
    out
}
