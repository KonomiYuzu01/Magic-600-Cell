//! FP.24's C600-MIGRATE v1 transport. Records and labels stay in their exact wire form.
//!
//! The reader follows schema Refs to carriers inside the package and replays Full recipe paths from the solved
//! root. A validated package supplies data for a later import stage. Its records confer no execution authority.

use std::collections::{BTreeMap, BTreeSet};

use c600_digest::{hex, sha256_hex, Sha256};
use c600_session::persist::codec::{
    blob, canonical, charge, nat_text, read_canonical, sha_of, unpack_gzip, Json, GZIP_PROFILE,
};
use c600_session::persist::codes::{CANON, DIGEST, FORMAT, PROVENANCE, VERSION};
use c600_session::persist::{record, Refusal};

use crate::paths::Paths;
use crate::zip::{self, require, Member};

const FORMAT_NAME: &str = "C600-MIGRATE";
const LIMITS: &str = "c600-limits-1";
const MANIFEST: &str = "manifest.json";
pub(crate) const SESSION: &str = "session/record.json";
const PATHS: &str = "session/checkpoint-paths.json";
pub(crate) const MACROS: &str = "workspace/macros.json";
const KEYMAP: &str = "workspace/keymap.json";
const WORKSPACE: &str = "workspace/workspace.json";
const RAW_COPY: &str = "raw/session.sqlite3";
const LABEL_PREFIX: &str = "session/checkpoints/";
const RECORD_SUFFIX: &str = ".json";
const LABEL_SUFFIX: &str = ".labels";
const NAMED_RECORDS: [&str; 5] = [SESSION, PATHS, MACROS, KEYMAP, WORKSPACE];
const BLOB_FIELDS: [&str; 5] = ["stored", "decoded", "stored_bytes", "decoded_bytes", "encoding"];
pub(crate) const LABEL_COUNT: usize = 259_800;
pub const CHECKPOINT_REPLAY: &str = "PS3:input.checkpoint_replay";

/// Producer metadata supplied by the converter.
pub struct Producer<'a> {
    pub name: &'a str,
    pub version: &'a str,
    pub source_sha256: &'a str,
}

/// Captured inputs included in the private package.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub include_logs: bool,
    pub raw_copy: bool,
}

/// Logical input to the writer. Records are complete FP.5 bytes and blobs are stored bytes.
pub struct PackageContent<'a> {
    pub producer: Producer<'a>,
    pub model_id: &'a str,
    pub created_utc: &'a str,
    pub head_event_id: &'a str,
    pub head_labels: &'a [u8],
    /// Labels in the order of the session record's offered checkpoints.
    pub checkpoint_labels: &'a [&'a [u8]],
    pub records: &'a [&'a [u8]],
    /// Each pair gives a named member path and the content SHA-256 of its record.
    pub named_records: &'a [(&'a str, &'a str)],
    pub blobs: &'a [&'a [u8]],
    pub retained_workspace: &'a [Member<'a>],
    pub raw_copy: Option<&'a [u8]>,
    /// Log members use their complete archive paths, beginning with "logs/".
    pub logs: &'a [Member<'a>],
    pub options: Options,
    pub conversion: &'a Json,
}

/// The model-bound operations needed to check Full recipe paths.
pub trait Replay {
    fn model_id(&self) -> &str;

    /// Expand the FP.12 steps in execution order. The package checks the count and digest of the expansion.
    fn expand_recipe(&self, steps: &Json) -> Result<Vec<i32>, Refusal>;

    /// Replay the expanded events in order from these labels, or from solved without them, and return the full labels and
    /// the state hashes at event boundaries.
    fn replay_from(&self, labels: Option<&[i32]>, recipe_events: &[&[i32]]) -> Result<ReplayedPath, Refusal>;

    /// [`Replay::replay_from`] solved.
    fn replay(&self, recipe_events: &[&[i32]]) -> Result<ReplayedPath, Refusal> {
        self.replay_from(None, recipe_events)
    }

    /// A check of a whole session begins, which replays at most this many events in all.
    fn begins(&self, _events: usize) {}

    /// The full collateral effect of FP.12 steps, for checking a saved 0.4 macro's claims (PS3.3). `None` when this
    /// replay cannot compute effects; a claim that cannot be checked then fails.
    fn collateral(&self, _steps: &Json) -> Result<Option<Collateral>, Refusal> {
        Ok(None)
    }
}

/// A recipe's full collateral effect in 0.4's claim terms.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Collateral {
    /// SHA-256 hex of the moved source slots and then their destinations, as little-endian 32-bit integers (0.4's
    /// `source_to_destination_sha256`, the kernel's `net_sha256`).
    pub net_sha256: String,
    /// `(orbit, stickers, pieces)` for each orbit the effect moves, in increasing orbit order (0.4's `support`).
    pub support: Vec<(i64, u64, u64)>,
}

pub struct ReplayedPath {
    pub labels: Vec<i32>,
    /// The SHA-256 of the state at which the replay starts, followed by one SHA-256 after each event.
    pub boundary_sha256: Vec<String>,
}

/// A restored checkpoint and the preferences record it names.
#[derive(Debug)]
pub struct Checkpoint<'a> {
    pub id: String,
    pub head_event_id: String,
    pub labels: &'a [u8],
    pub state_sha256: String,
    pub preferences_sha256: String,
}

/// Validated logical content. Checkpoints are in restore order, with the current head first.
#[derive(Debug)]
pub struct ValidatedPackage<'a> {
    pub manifest: Json,
    pub records: BTreeMap<String, Json>,
    pub blobs: BTreeMap<&'a str, &'a [u8]>,
    pub retained_workspace: BTreeMap<&'a str, &'a [u8]>,
    pub checkpoints: Vec<Checkpoint<'a>>,
    pub session_preferences_sha256: String,
    pub conversion_target_sha256: Option<String>,
    pub replayed_letters: u128,
}

/// Assemble a package from logical content after checking its carriers, closure and checkpoint paths.
pub fn write(content: &PackageContent<'_>) -> Result<Vec<u8>, Refusal> {
    record::supported(content.conversion)?;
    require(ref_shape(content.conversion), FORMAT)?;
    let mut records = BTreeMap::new();
    for &raw in content.records {
        charge("record_decoded", raw.len() as u128)?;
        require(records.insert(sha256_hex(raw), raw).is_none(), FORMAT)?;
    }
    let mut members = BTreeMap::new();
    for &(path, digest) in content.named_records {
        require(NAMED_RECORDS.contains(&path), FORMAT)?;
        let raw = records.remove(digest).ok_or_else(|| Refusal::new(FORMAT))?;
        put(&mut members, path, raw)?;
    }
    for (digest, raw) in records {
        put(&mut members, format!("records/{digest}.json"), raw)?;
    }
    for &raw in content.blobs {
        charge("record_stored", raw.len() as u128)?;
        put(&mut members, format!("blobs/{}", sha256_hex(raw)), raw)?;
    }
    put(&mut members, label_member("head"), content.head_labels)?;
    for (index, &labels) in content.checkpoint_labels.iter().enumerate() {
        put(&mut members, label_member(&index.to_string()), labels)?;
    }
    for &(path, raw) in content.retained_workspace {
        require(workspace_format(path).is_some(), FORMAT)?;
        put(&mut members, path, raw)?;
    }
    if let Some(raw) = content.raw_copy {
        put(&mut members, RAW_COPY, raw)?;
    }
    for &(path, raw) in content.logs {
        require(member_role(path) == Some("log"), FORMAT)?;
        put(&mut members, path, raw)?;
    }
    charge("bundle_members", members.len() as u128)?;
    let members: Vec<_> = members.iter().map(|(path, &raw)| (path.as_str(), raw)).collect();
    let entries = members
        .iter()
        .map(|&(path, raw)| {
            Ok(Json::object([
                ("path", Json::text(path)),
                ("bytes", nat_text(raw.len() as u128)),
                ("sha256", Json::Text(sha256_hex(raw))),
                ("role", Json::text(member_role(path).ok_or_else(|| Refusal::new(FORMAT))?)),
            ]))
        })
        .collect::<Result<Vec<_>, Refusal>>()?;
    let manifest = Json::object([
        ("format", Json::text(FORMAT_NAME)),
        ("format_version", Json::Int(1)),
        (
            "producer",
            Json::object([
                ("name", Json::text(content.producer.name)),
                ("version", Json::text(content.producer.version)),
                ("source", digest_ref("source", content.producer.source_sha256)),
            ]),
        ),
        ("model_id", Json::text(content.model_id)),
        ("created_utc", Json::text(content.created_utc)),
        ("head_event_id", Json::text(content.head_event_id)),
        ("head_state_hash", Json::Text(sha256_hex(content.head_labels))),
        ("entries", Json::List(entries)),
        (
            "options",
            Json::object([
                ("raw_copy", Json::Bool(content.options.raw_copy)),
                ("include_logs", Json::Bool(content.options.include_logs)),
            ]),
        ),
        ("privacy", Json::object([("publication", Json::text("private"))])),
        ("limits", Json::text(LIMITS)),
        ("conversion", content.conversion.clone()),
    ]);
    let raw_manifest = canonical(&manifest);
    let archive: Vec<_> = std::iter::once((MANIFEST, raw_manifest.as_slice())).chain(members).collect();
    let expected_retained = content.retained_workspace.iter().map(|&(path, _)| path).collect();
    validate(&archive, content.model_id, Some(&expected_retained), None)?;
    zip::write(&archive)
}

/// Validate the package from its archive bytes and the replay model, then return its restored checkpoints.
pub fn read<'a>(bytes: &'a [u8], replay: &dyn Replay) -> Result<ValidatedPackage<'a>, Refusal> {
    validate(&zip::read(bytes)?, replay.model_id(), None, Some(replay))
}

fn put<'a>(members: &mut BTreeMap<String, &'a [u8]>, path: impl Into<String>, raw: &'a [u8]) -> Result<(), Refusal> {
    charge("record_stored", raw.len() as u128)?;
    require(members.insert(path.into(), raw).is_none(), FORMAT)
}

fn field<'a>(value: &'a Json, key: &str) -> Result<&'a Json, Refusal> {
    value.get(key).ok_or_else(|| Refusal::new(FORMAT))
}

fn text<'a>(value: &'a Json, key: &str) -> Result<&'a str, Refusal> {
    field(value, key)?.as_text().ok_or_else(|| Refusal::new(FORMAT))
}

fn list(value: &Json) -> Result<&[Json], Refusal> {
    match value {
        Json::List(values) => Ok(values),
        _ => Err(Refusal::new(FORMAT)),
    }
}

fn exact_fields(value: &Json, fields: &[&str]) -> bool {
    matches!(value, Json::Object(map) if map.len() == fields.len() && fields.iter().all(|f| map.contains_key(*f)))
}

fn sha_text(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn digest_ref(role: &str, sha: &str) -> Json {
    Json::object([("role", Json::text(role)), ("sha256", Json::text(sha))])
}

fn is_digest(value: &Json, role: &str) -> bool {
    exact_fields(value, &["role", "sha256"])
        && value.get("role").and_then(Json::as_text) == Some(role)
        && sha_of(value).is_some_and(sha_text)
}

fn record_digest(reference: &Json) -> Option<&str> {
    reference.get("content").and_then(sha_of).filter(|sha| sha_text(sha))
}

fn label_member(tag: &str) -> String {
    format!("{LABEL_PREFIX}{tag}{LABEL_SUFFIX}")
}

fn workspace_format(path: &str) -> Option<&'static str> {
    match path {
        MACROS => Some("c600-macro-set"),
        KEYMAP => Some("c600-key-map"),
        WORKSPACE => Some("c600-workspace"),
        _ => None,
    }
}

fn member_role(path: &str) -> Option<&'static str> {
    match path {
        SESSION => Some("session"),
        PATHS => Some("paths"),
        MACROS => Some("macros"),
        KEYMAP => Some("keymap"),
        WORKSPACE => Some("workspace"),
        RAW_COPY => Some("raw"),
        _ => {
            if path.strip_prefix("records/").and_then(|s| s.strip_suffix(RECORD_SUFFIX)).is_some_and(sha_text) {
                return Some("record");
            }
            if path.strip_prefix("blobs/").is_some_and(sha_text) {
                return Some("blob");
            }
            if let Some(tag) = path.strip_prefix(LABEL_PREFIX).and_then(|s| s.strip_suffix(LABEL_SUFFIX)) {
                if matches!(tag, "head" | "0")
                    || (matches!(tag.as_bytes().first(), Some(b'1'..=b'9')) && tag.bytes().all(|c| c.is_ascii_digit()))
                {
                    return Some("labels");
                }
            }
            path.strip_prefix("logs/").filter(|name| !name.is_empty()).map(|_| "log")
        }
    }
}

fn manifest_options(manifest: &Json, model_id: &str) -> Result<Options, Refusal> {
    let format = field(manifest, "format")?;
    let version = field(manifest, "format_version")?;
    require(format.as_text() == Some(FORMAT_NAME) && version == &Json::Int(1), VERSION)?;
    require(
        exact_fields(
            manifest,
            &[
                "format",
                "format_version",
                "producer",
                "model_id",
                "created_utc",
                "head_event_id",
                "head_state_hash",
                "entries",
                "options",
                "privacy",
                "limits",
                "conversion",
            ],
        ),
        FORMAT,
    )?;
    require(field(manifest, "limits")?.as_text() == Some(LIMITS), VERSION)?;
    require(
        sha_text(model_id)
            && text(manifest, "model_id")? == model_id
            && field(manifest, "privacy")? == &Json::object([("publication", Json::text("private"))]),
        FORMAT,
    )?;
    let producer = field(manifest, "producer")?;
    require(exact_fields(producer, &["name", "version", "source"]), FORMAT)?;
    text(producer, "name")?;
    text(producer, "version")?;
    require(is_digest(field(producer, "source")?, "source"), FORMAT)?;
    text(manifest, "created_utc")?;
    text(manifest, "head_event_id")?;
    text(manifest, "head_state_hash")?;
    let options = field(manifest, "options")?;
    require(exact_fields(options, &["include_logs", "raw_copy"]), FORMAT)?;
    match (field(options, "include_logs")?, field(options, "raw_copy")?) {
        (Json::Bool(include_logs), Json::Bool(raw_copy)) => {
            Ok(Options { include_logs: *include_logs, raw_copy: *raw_copy })
        }
        _ => Err(Refusal::new(FORMAT)),
    }
}

#[derive(Default)]
struct Members<'a> {
    records: BTreeMap<String, &'a [u8]>,
    named: BTreeMap<&'a str, String>,
    blobs: BTreeMap<&'a str, &'a [u8]>,
    labels: BTreeMap<&'a str, &'a [u8]>,
    retained: BTreeMap<&'a str, &'a [u8]>,
    decoded_bytes: u128,
}

fn index_members<'a>(
    manifest: &Json,
    options: Options,
    manifest_len: usize,
    members: &[Member<'a>],
) -> Result<Members<'a>, Refusal> {
    let entries = list(field(manifest, "entries")?)?;
    require(entries.len() == members.len() && members.windows(2).all(|w| w[0].0 < w[1].0), FORMAT)?;
    for (entry, &(name, _)) in entries.iter().zip(members) {
        require(exact_fields(entry, &["path", "bytes", "sha256", "role"]) && text(entry, "path")? == name, FORMAT)?;
    }

    let mut result = Members { decoded_bytes: manifest_len as u128, ..Members::default() };
    let mut workspace = Vec::new();
    let (mut has_raw, mut has_logs) = (false, false);
    for (entry, &(name, raw)) in entries.iter().zip(members) {
        let role = member_role(name).ok_or_else(|| Refusal::new(FORMAT))?;
        require(field(entry, "role")?.as_text() == Some(role), FORMAT)?;
        require(field(entry, "bytes")? == &nat_text(raw.len() as u128), DIGEST)?;
        let digest = sha256_hex(raw);
        require(field(entry, "sha256")?.as_text() == Some(digest.as_str()), DIGEST)?;
        result.decoded_bytes += raw.len() as u128;
        if role != "blob" {
            charge("record_decoded", raw.len() as u128)?;
        }
        match role {
            "record" => {
                require(name == format!("records/{digest}.json"), DIGEST)?;
                require(result.records.insert(digest, raw).is_none(), FORMAT)?;
            }
            "blob" => {
                let key = &name["blobs/".len()..];
                require(key == digest, DIGEST)?;
                require(result.blobs.insert(key, raw).is_none(), FORMAT)?;
            }
            "session" | "paths" => {
                result.named.insert(name, digest.clone());
                require(result.records.insert(digest, raw).is_none(), FORMAT)?;
            }
            "macros" | "keymap" | "workspace" => workspace.push((name, digest, raw)),
            "labels" => {
                result.labels.insert(name, raw);
            }
            "raw" => has_raw = true,
            "log" => has_logs = true,
            _ => unreachable!("member_role returns one of the FP.24 roles"),
        }
    }
    require(options.raw_copy == has_raw && options.include_logs == has_logs, FORMAT)?;
    if !workspace.is_empty() {
        classify_workspace(field(manifest, "conversion")?, workspace, &mut result)?;
    }
    Ok(result)
}

/// The conversion report tells us which members contain opaque exchange bytes before any workspace record is read.
fn classify_workspace<'a>(
    reference: &Json,
    workspace: Vec<(&'a str, String, &'a [u8])>,
    index: &mut Members<'a>,
) -> Result<(), Refusal> {
    record::supported(reference)?;
    let raw = record_digest(reference).and_then(|sha| index.records.get(sha)).ok_or_else(|| Refusal::new(FORMAT))?;
    let conversion = read_canonical(raw)?;
    record::supported(&conversion)?;
    require(text(&conversion, "format")? == "c600-migration", FORMAT)?;
    let report = field(&conversion, "payload")?;
    let mut retained = BTreeSet::new();
    for outcome in list(field(report, "outcomes")?)? {
        if matches!(text(outcome, "status")?, "recorded" | "refused") {
            retained.insert(text(outcome, "item")?);
        }
    }
    let inputs: BTreeSet<_> =
        list(field(report, "inputs")?)?.iter().filter(|value| is_digest(value, "bytes")).filter_map(sha_of).collect();
    for (name, digest, raw) in workspace {
        if retained.contains(name) {
            require(inputs.contains(digest.as_str()), FORMAT)?;
            index.retained.insert(name, raw);
        } else {
            index.named.insert(name, digest.clone());
            require(index.records.insert(digest, raw).is_none(), FORMAT)?;
        }
    }
    Ok(())
}

fn ref_shape(reference: &Json) -> bool {
    exact_fields(reference, &["format", "version", "content"])
        && reference.get("content").is_some_and(|value| is_digest(value, "content"))
}

fn ref_fields(kind: &str) -> Option<&'static [&'static str]> {
    Some(match kind {
        "session-record" => &["head", "checkpoints.*", "preferences"],
        "checkpoint" => &[
            "payload.root.checkpoint",
            "payload.root.evidence",
            "payload.path",
            "payload.preferences",
            "payload.episode?",
            "payload.exit?",
            "payload.assistance.pick.record",
            "payload.assistance.declassified.*.record",
        ],
        "replay-path" => &["payload.root?", "payload.events.*.value", "payload.events.*.preferences?"],
        "preferences" => &["payload.protection", "payload.conversion?"],
        "protection-set" => &["payload.origin?"],
        "migration" => &["payload.target?", "payload.checks.*"],
        "macro-set" => &["payload.entries.*", "payload.origin?"],
        "macro" => &["payload.value", "payload.evidence.*"],
        "workspace" => &["payload.value", "payload.dependencies.*"],
        "filter" => &["payload.conversion?"],
        "key-map" => &["payload.bindings.*", "payload.conversion?"],
        "recipe" | "binding" => &[],
        _ => return None,
    })
}

/// Follow a schema path. A star visits list elements and missing fields yield no value.
fn visit_path(value: &Json, path: &str, visit: &mut impl FnMut(&Json) -> Result<(), Refusal>) -> Result<(), Refusal> {
    if path.is_empty() {
        return visit(value);
    }
    let (step, rest) = path.split_once('.').unwrap_or((path, ""));
    if step == "*" {
        if let Json::List(items) = value {
            for item in items {
                visit_path(item, rest, visit)?;
            }
        }
    } else if let Some(child) = value.get(step) {
        visit_path(child, rest, visit)?;
    }
    Ok(())
}

enum Edge {
    Named(String),
    Ref { digest: Option<String>, format: String, version: Json, shaped: bool },
}

fn edge(reference: &Json) -> Result<Edge, Refusal> {
    record::supported(reference)?;
    Ok(Edge::Ref {
        digest: record_digest(reference).map(str::to_owned),
        format: text(reference, "format")?.to_owned(),
        version: field(reference, "version")?.clone(),
        shaped: ref_shape(reference),
    })
}

fn check_closure(index: &Members<'_>, conversion: &Json, model_id: &str) -> Result<BTreeMap<String, Json>, Refusal> {
    let mut pending = vec![edge(conversion)];
    for name in NAMED_RECORDS {
        if let Some(key) = index.named.get(name) {
            pending.push(Ok(Edge::Named(key.clone())));
        }
    }
    let mut records = BTreeMap::new();
    let mut links_match = true;
    let mut edges = 1u128; // the manifest's conversion Ref
    while let Some(next) = pending.pop() {
        let (key, expected) = match next? {
            Edge::Named(key) => (key, None),
            Edge::Ref { digest: Some(key), format, version, shaped } => (key, Some((format, version, shaped))),
            Edge::Ref { digest: None, .. } => {
                links_match = false;
                continue;
            }
        };
        let Some(&raw) = index.records.get(&key) else {
            links_match = false;
            continue;
        };
        let count = records.len() as u128;
        let value = match records.entry(key) {
            std::collections::btree_map::Entry::Occupied(found) => found.into_mut(),
            std::collections::btree_map::Entry::Vacant(slot) => {
                charge("graph_nodes", count + 1)?;
                let value = read_canonical(raw)?;
                record::supported(&value)?;
                if let Some(fields) = record::kind_of(text(&value, "format")?).and_then(ref_fields) {
                    let provenance = ["provenance.pick.record", "provenance.declassified.*.record"];
                    for &path in fields.iter().chain(&provenance) {
                        let path_without_optional = path.trim_end_matches('?');
                        visit_path(&value, path_without_optional, &mut |child| {
                            if child != &Json::Null || path == path_without_optional {
                                edges += 1;
                                charge("graph_edges", edges)?;
                                // Dispatch errors are observed in the same depth-first order as the carrier walk.
                                pending.push(edge(child));
                            }
                            Ok(())
                        })?;
                    }
                }
                slot.insert(value)
            }
        };
        if let Some((format, version, shaped)) = expected {
            // The pair of the target has been dispatched. Defer shape and equality until all pairs are checked.
            links_match &= shaped && text(value, "format")? == format && field(value, "version")? == &version;
        }
    }

    let identity = Json::object([
        ("puzzle", Json::text("full")),
        ("model_id", Json::text(model_id)),
        ("menu_id", Json::Null),
        ("menu_order", Json::Null),
        ("contract_rev", Json::Null),
    ]);
    for (key, value) in &records {
        let format = text(value, "format")?;
        let kind = record::kind_of(format).ok_or_else(|| Refusal::new(FORMAT))?;
        require(ref_fields(kind).is_some(), FORMAT)?;
        if kind == "session-record" {
            continue;
        }
        if value.get("provenance") == Some(&Json::Null) {
            record::record_header(value)?;
            require(!matches!(kind, "macro" | "workspace"), FORMAT)?;
        } else if let record::Read::Recorded { code, .. } = record::read_record(index.records[key], format)? {
            return Err(Refusal::new(code));
        }
        require(field(value, "identity")? == &identity && matches!(field(value, "payload")?, Json::Object(_)), FORMAT)?;
    }
    require(links_match, FORMAT)?;
    for (&name, key) in &index.named {
        if let Some(format) = workspace_format(name) {
            require(text(&records[key], "format")? == format, FORMAT)?;
        }
    }
    Ok(records)
}

fn target<'a>(records: &'a BTreeMap<String, Json>, reference: &Json) -> Result<(&'a str, &'a Json), Refusal> {
    let key = record_digest(reference).ok_or_else(|| Refusal::new(FORMAT))?;
    records.get_key_value(key).map(|(sha, value)| (sha.as_str(), value)).ok_or_else(|| Refusal::new(FORMAT))
}

fn check_blobs(index: &Members<'_>, records: &BTreeMap<String, Json>) -> Result<bool, Refusal> {
    let mut decoded_bytes = index.decoded_bytes;
    let mut used = BTreeSet::new();
    let mut decoded = BTreeMap::new();
    for record in records.values().filter(|value| value.get("format").and_then(Json::as_text) == Some("c600-filter")) {
        let reference = field(field(record, "payload")?, "source")?;
        require(exact_fields(reference, &BLOB_FIELDS), FORMAT)?;
        let stored = field(reference, "stored")?;
        require(is_digest(stored, "bytes"), FORMAT)?;
        let (key, raw) =
            sha_of(stored).and_then(|sha| index.blobs.get_key_value(sha)).ok_or_else(|| Refusal::new(FORMAT))?;
        require(field(reference, "stored_bytes")? == &nat_text(raw.len() as u128), DIGEST)?;
        let encoding = text(reference, "encoding")?;
        let (len, sha) = match decoded.entry((*key, encoding)) {
            std::collections::btree_map::Entry::Occupied(found) => found.into_mut(),
            std::collections::btree_map::Entry::Vacant(slot) => {
                let unpacked;
                let bytes = match encoding {
                    "raw" => *raw,
                    GZIP_PROFILE => {
                        unpacked = unpack_gzip(raw)?;
                        unpacked.as_slice()
                    }
                    _ => return Err(Refusal::new(FORMAT)),
                };
                charge("record_decoded", bytes.len() as u128)?;
                slot.insert((bytes.len(), sha256_hex(bytes)))
            }
        };
        require(
            field(reference, "decoded_bytes")? == &nat_text(*len as u128)
                && field(reference, "decoded")? == &digest_ref("bytes", sha),
            DIGEST,
        )?;
        if used.insert(*key) {
            decoded_bytes = decoded_bytes - raw.len() as u128 + *len as u128;
        }
    }
    charge("bundle_decoded", decoded_bytes)?;
    Ok(used.len() == index.blobs.len())
}

fn validate<'a>(
    members: &[Member<'a>],
    model_id: &str,
    expected_retained: Option<&BTreeSet<&str>>,
    replay: Option<&dyn Replay>,
) -> Result<ValidatedPackage<'a>, Refusal> {
    let (&(name, raw), other_members) = members.split_first().ok_or_else(|| Refusal::new(FORMAT))?;
    require(name == MANIFEST, FORMAT)?;
    let manifest = read_canonical(raw)?;
    let options = manifest_options(&manifest, model_id)?;
    let index = index_members(&manifest, options, raw.len(), other_members)?;
    if let Some(expected) = expected_retained {
        require(index.retained.keys().copied().eq(expected.iter().copied()), FORMAT)?;
    }
    let conversion_ref = field(&manifest, "conversion")?;
    let records = check_closure(&index, conversion_ref, model_id)?;
    let label_refs = checkpoint_label_refs(&records)?;
    let blobs_used = check_blobs(&index, &records)?;

    let session = named_record(&index, &records, SESSION)?;
    let main_path = named_record(&index, &records, PATHS)?;
    require(
        text(session, "format")? == "c600-session-record"
            && exact_fields(
                session,
                &["format", "version", "head", "checkpoints", "preferences", "attempt", "timer", "unmapped"],
            ),
        FORMAT,
    )?;
    let states = checkpoint_labels(session, &index, &label_refs)?;
    require(records.len() == index.records.len() && blobs_used, FORMAT)?;
    let main_path = path_payload(main_path)?;
    let (checkpoints, replayed_letters) = check_checkpoints(&manifest, states, main_path, &index, &records, replay)?;
    let session_preferences_sha256 = preferences(&records, field(session, "preferences")?)?.to_owned();
    let (_, conversion) = target(&records, conversion_ref)?;
    require(text(conversion, "format")? == "c600-migration", FORMAT)?;
    let conversion_target_sha256 = match field(conversion, "payload")?.get("target") {
        None | Some(Json::Null) => None,
        Some(reference) => Some(target(&records, reference)?.0.to_owned()),
    };
    Ok(ValidatedPackage {
        manifest,
        records,
        blobs: index.blobs,
        retained_workspace: index.retained,
        checkpoints,
        session_preferences_sha256,
        conversion_target_sha256,
        replayed_letters,
    })
}

fn named_record<'a>(index: &Members<'_>, records: &'a BTreeMap<String, Json>, name: &str) -> Result<&'a Json, Refusal> {
    index.named.get(name).and_then(|sha| records.get(sha)).ok_or_else(|| Refusal::new(FORMAT))
}

fn path_payload(path: &Json) -> Result<&Json, Refusal> {
    require(text(path, "format")? == "c600-replay-path", FORMAT)?;
    let payload = field(path, "payload")?;
    require(exact_fields(payload, &["root", "head", "events"]), FORMAT)?;
    Ok(payload)
}

fn preferences<'a>(records: &'a BTreeMap<String, Json>, reference: &Json) -> Result<&'a str, Refusal> {
    let (sha, value) = target(records, reference)?;
    require(text(value, "format")? == "c600-preferences", FORMAT)?;
    Ok(sha)
}

fn checkpoint_label_refs(records: &BTreeMap<String, Json>) -> Result<BTreeMap<&str, (&Json, &Json)>, Refusal> {
    let mut label_refs = BTreeMap::new();
    for (sha, record) in records {
        if text(record, "format")? == "c600-checkpoint" {
            let payload = field(record, "payload")?;
            let reference = field(field(payload, "state")?, "data")?;
            require(exact_fields(reference, &BLOB_FIELDS), FORMAT)?;
            label_refs.insert(sha.as_str(), (payload, reference));
        }
    }
    Ok(label_refs)
}

fn checkpoint_labels<'a, 'b>(
    session: &Json,
    index: &Members<'a>,
    label_refs: &BTreeMap<&str, (&'b Json, &Json)>,
) -> Result<Vec<(&'b Json, &'a [u8])>, Refusal> {
    let refs = std::iter::once(field(session, "head")?).chain(list(field(session, "checkpoints")?)?);
    let mut offered = BTreeSet::new();
    let refs = refs
        .map(|reference| {
            let sha = record_digest(reference).ok_or_else(|| Refusal::new(FORMAT))?;
            require(offered.insert(sha), FORMAT)?;
            label_refs.get(sha).copied().ok_or_else(|| Refusal::new(FORMAT))
        })
        .collect::<Result<Vec<_>, _>>()?;
    require(refs.len() == label_refs.len(), FORMAT)?;
    let mut states = Vec::new();
    for (index_in_session, (payload, reference)) in refs.into_iter().enumerate() {
        let tag = if index_in_session == 0 { "head".to_owned() } else { (index_in_session - 1).to_string() };
        let raw = *index.labels.get(label_member(&tag).as_str()).ok_or_else(|| Refusal::new(FORMAT))?;
        require(reference == &blob(raw), DIGEST)?;
        states.push((payload, raw));
    }
    require(states.len() == index.labels.len(), FORMAT)?;
    Ok(states)
}

fn event_index(events: &Json) -> Result<BTreeMap<&str, &Json>, Refusal> {
    let events = list(events)?;
    charge("archive_events", events.len() as u128)?;
    let mut by_id = BTreeMap::new();
    for event in events {
        require(exact_fields(event, &["id", "parent", "value", "pre", "post", "preferences"]), FORMAT)?;
        let id = text(event, "id")?;
        let parent = field(event, "parent")?;
        require(
            !id.is_empty() && (parent == &Json::Null || parent.as_text().is_some_and(|p| by_id.contains_key(p))),
            FORMAT,
        )?;
        require(by_id.insert(id, event).is_none(), FORMAT)?;
    }
    Ok(by_id)
}

fn check_checkpoints<'a>(
    manifest: &Json,
    states: Vec<(&Json, &'a [u8])>,
    main_path: &Json,
    index: &Members<'a>,
    records: &BTreeMap<String, Json>,
    replay: Option<&dyn Replay>,
) -> Result<(Vec<Checkpoint<'a>>, u128), Refusal> {
    let root = field(main_path, "root")?;
    let events = field(main_path, "events")?;
    require(root == &Json::Null, FORMAT)?;
    require(field(main_path, "head")? == field(manifest, "head_event_id")?, CHECKPOINT_REPLAY)?;
    let by_id = event_index(events)?;
    let mut checkpoints = Vec::new();
    let mut paths = replay.map(|replay| {
        let head =
            |payload: &Json| target(records, payload.get("path")?).ok()?.1.get("payload")?.get("head")?.as_text();
        let known = |head| by_id.get_key_value(head).map(|(id, _)| *id);
        let heads = states.iter().filter_map(|(payload, _)| head(payload)).map(known);
        Paths::new(replay, heads, |id| known(by_id[id].get("parent")?.as_text()?))
    });
    let mut replayed = 0u128;
    // The letters of the whole path to each event that a path holds: in the result, every path counts in full.
    let mut path_letters = BTreeMap::from([(None, 0u128)]);
    let mut replayed_letters = 0u128;
    for (position, (payload, labels)) in states.into_iter().enumerate() {
        require(
            exact_fields(
                payload,
                &["id", "name", "mode", "state", "root", "path", "preferences", "episode", "exit", "assistance"],
            ) && text(payload, "mode")? == "jumble_off"
                && field(payload, "root")? == &Json::object([("kind", Json::text("solved"))]),
            FORMAT,
        )?;
        let id = text(payload, "id")?;
        text(payload, "name")?;
        let assistance = field(payload, "assistance")?;
        let version = assistance.get("block").and_then(|block| block.get("version"));
        require(version.is_some(), PROVENANCE)?;
        require(version == Some(&Json::Int(1)), VERSION)?;

        let (key, record) = target(records, field(payload, "path")?)?;
        let path = path_payload(record)?;
        require(field(path, "root")? == root && field(path, "events")? == events, FORMAT)?;
        require(position != 0 || index.named.get(PATHS).is_some_and(|sha| sha == key), FORMAT)?;
        let head = text(path, "head")?;
        let point = (!head.is_empty()).then_some(head);
        let mut start = point;
        let mut chain = Vec::new();
        // An event that an earlier path holds is checked, and so is everything before it.
        while let Some(id) = start.filter(|id| !path_letters.contains_key(&Some(*id))) {
            let event = *by_id.get(id).ok_or_else(|| Refusal::new(FORMAT))?;
            chain.push((id, event));
            start = field(event, "parent")?.as_text();
        }
        chain.reverse();

        let mut words = Vec::new();
        let mut letters = path_letters[&start];
        for &(id, event) in &chain {
            let (_, recipe) = target(records, field(event, "value")?)?;
            require(text(recipe, "format")? == "c600-recipe", FORMAT)?;
            let recipe = field(recipe, "payload")?;
            let steps = field(recipe, "steps")?;
            check_steps(steps)?;
            if let Some(replay) = replay {
                let word = replay.expand_recipe(steps)?;
                charge("recipe_primitives", word.len() as u128)?;
                let mut hash = Sha256::new();
                for letter in &word {
                    hash.update(&letter.to_le_bytes());
                }
                require(
                    field(recipe, "primitive_count")? == &nat_text(word.len() as u128)
                        && field(recipe, "expansion")? == &digest_ref("recipe_expansion", &hex(&hash.finish())),
                    DIGEST,
                )?;
                replayed += word.len() as u128;
                charge("archive_replay", replayed)?;
                letters += word.len() as u128;
                words.push((id, word));
            }
            path_letters.insert(Some(id), letters);
        }
        replayed_letters += letters;

        let state_sha256 = sha256_hex(labels);
        if let Some(paths) = &mut paths {
            let events: Vec<_> = words.iter().map(|(id, word)| (*id, word.as_slice())).collect();
            let agrees = |id: &str, pre: &str, post: &str| {
                let is = |name, sha| by_id[id].get(name) == Some(&digest_ref("labels", sha));
                is("pre", pre) && is("post", post)
            };
            if paths.digest(point).is_none() {
                paths.follow(start, &events, agrees).map_err(|_| Refusal::new(CHECKPOINT_REPLAY))?;
            }
            require(paths.digest(point) == Some(state_sha256.as_str()), CHECKPOINT_REPLAY)?;
        }
        let state = field(payload, "state")?;
        require(exact_fields(state, &["digest", "data"]), FORMAT)?;
        require(
            labels.len() == LABEL_COUNT * 4
                && field(state, "digest")? == &digest_ref("labels", &state_sha256)
                && (position != 0 || text(manifest, "head_state_hash")? == state_sha256),
            CHECKPOINT_REPLAY,
        )?;
        checkpoints.push(Checkpoint {
            id: id.to_owned(),
            head_event_id: head.to_owned(),
            labels,
            state_sha256,
            preferences_sha256: preferences(records, field(payload, "preferences")?)?.to_owned(),
        });
    }
    require(path_letters.len() == by_id.len() + 1, FORMAT)?;
    Ok((checkpoints, replayed_letters))
}

fn check_steps(steps: &Json) -> Result<(), Refusal> {
    let steps = list(steps)?;
    charge("recipe_steps", steps.len() as u128)?;
    let mut word_letters = 0u128;
    for step in steps {
        match text(step, "kind")? {
            "word" => {
                require(exact_fields(step, &["kind", "moves"]), FORMAT)?;
                let moves = list(field(step, "moves")?)?;
                charge("recipe_word_letters", moves.len() as u128)?;
                require(
                    moves.iter().all(|m| matches!(m, Json::Int(n) if (1..=1200).contains(&n.unsigned_abs()))),
                    CANON,
                )?;
                word_letters += moves.len() as u128;
                charge("recipe_primitives", word_letters)?;
            }
            "star" => {
                let Json::Object(fields) = step else { return Err(Refusal::new(FORMAT)) };
                require(fields.keys().all(|k| matches!(k.as_str(), "kind" | "orbit" | "node" | "sign")), FORMAT)?;
                require(
                    matches!(step.get("orbit"), Some(Json::Int(0..=34)))
                        && matches!(step.get("node"), Some(Json::Int(n)) if *n >= 0)
                        && matches!(step.get("sign"), None | Some(Json::Int(-1 | 1))),
                    CANON,
                )?;
            }
            _ => return Err(Refusal::new(FORMAT)),
        }
    }
    Ok(())
}
