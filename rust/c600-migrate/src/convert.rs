//! Conversion of staged 0.4 session bytes (PS3.3–PS3.7, FP.24–FP.29).
//!
//! Stable report items are `head`, `recipes`, `macro_sets`, `protection`, `filters`, `preferences`,
//! `checkpoints`, `twist_keys`, `command_keys`, `raw_copy` and `logs`. Individual outcomes use
//! `checkpoint:<name>`, `preferences:<key>`, `workspace:<key>` (and `workspace:layout.<field>`), `macro:<id>`,
//! `key:command:<code>`, `key:twist:<code>`, `key:bank:<bank>` and `key:grips`. Preference and workspace outcomes cover both
//! current and captured preferences. If a key is recorded anywhere, its reported status is recorded. The current
//! workspace sections convert in `workspace` (I2b); a checkpoint's captured section that differs from the current
//! one is recorded, since a 1.0 checkpoint does not restore the workspace.
//! Unknown metadata and schema objects are reported as `meta.<key>`, `table:<name>`, `view:<name>` and `trigger:<name>`.

use std::collections::{BTreeMap, BTreeSet};

use c600_digest::sha256_hex;
use c600_kernel::{archive::inflate, json, IdentityBlock, GENERATORS, ORBITS, PIECES, SLOTS};
use c600_session::persist::codec::{blob, canonical, charge, digest_ref, parse, sha_of, Json};
use c600_session::persist::codes::{CANON, DIGEST, FORMAT};
use c600_session::persist::{record, Refusal};

use crate::package::{Options, PackageContent, Producer, Replay, CHECKPOINT_REPLAY};
use crate::paths::Paths;
use crate::sqlite::{Database, Value as Sql};
use crate::zip::{require, Member};

mod workspace;

const SESSION: &str = "session/record.json";
const PATHS: &str = "session/checkpoint-paths.json";
const LEGACY_CORE: &[u8] = include_bytes!("../../../core.py");
const LEGACY_SESSION: &[u8] = include_bytes!("../../../session.py");
const FORMAT_PACKET: &[u8] = include_bytes!("../../../docs/architecture/1.0/language/format-packet/README.md");
const DEFAULT_PREFS: &str = r#"{"orbit":33,"rules":[{"expr":"all","style":"solid"}],"pin_safety":true,"protected":[],"selected":null,"inspection":null,"focus_color":null,"view":{"native_hide_frame":true,"native_adaptive_motion":true}}"#;
const CAMERA_REASON: &str = "The legacy display camera has no typed conversion.";
const WORKSPACE_REASON: &str = "This workspace section is retained in the raw database.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub item: String,
    /// `converted`, `recorded` or `refused`.
    pub status: &'static str,
    pub reason: &'static str,
}

/// Owns the converted records and labels so the package writer can borrow them as `PackageContent`.
pub struct Converted<'a> {
    pub outcomes: Vec<Outcome>,
    /// The events from the solved root to the live head.
    pub head_events: usize,
    /// The turns of these events, those of a star step included: 0.4's `total_primitives` at the head.
    pub head_turns: usize,
    /// The items that no 1.0 record has a place for: the session record names them with their reasons.
    pub unmapped: Vec<String>,
    producer: Producer<'a>,
    model_id: &'a str,
    created_utc: &'a str,
    options: Options,
    raw_copy: Option<&'a [u8]>,
    logs: Vec<(String, &'a [u8])>,
    head_event_id: String,
    head_labels: Vec<u8>,
    checkpoint_labels: Vec<Vec<u8>>,
    records: BTreeMap<String, Vec<u8>>,
    session_sha: String,
    path_sha: String,
    macros_sha: Option<String>,
    conversion: Json,
}

impl Converted<'_> {
    /// Borrow the content for a consumer such as `converted.with_content(package::write)`.
    pub fn with_content<T>(&self, consume: impl FnOnce(&PackageContent<'_>) -> T) -> T {
        let records: Vec<_> = self.records.values().map(Vec::as_slice).collect();
        let checkpoint_labels: Vec<_> = self.checkpoint_labels.iter().map(Vec::as_slice).collect();
        let logs: Vec<Member<'_>> = self.logs.iter().map(|(name, bytes)| (name.as_str(), *bytes)).collect();
        let named: Vec<(&str, &str)> = [(SESSION, self.session_sha.as_str()), (PATHS, self.path_sha.as_str())]
            .into_iter()
            .chain(self.macros_sha.as_deref().map(|sha| (crate::package::MACROS, sha)))
            .collect();
        consume(&PackageContent {
            producer: Producer {
                name: self.producer.name,
                version: self.producer.version,
                source_sha256: self.producer.source_sha256,
            },
            model_id: self.model_id,
            created_utc: self.created_utc,
            head_event_id: &self.head_event_id,
            head_labels: &self.head_labels,
            checkpoint_labels: &checkpoint_labels,
            records: &records,
            named_records: &named,
            blobs: &[],
            retained_workspace: &[],
            raw_copy: self.raw_copy,
            logs: &logs,
            options: self.options,
            conversion: &self.conversion,
        })
    }
}

/// Convert only the staged bytes. Selected log names are basenames. When raw carriage is enabled, the caller
/// supplies the merged SQLite image. Any supplied image, including one used only for attribution, must match it.
pub fn convert<'a>(
    database: &'a [u8],
    wal: Option<&[u8]>,
    raw_copy: Option<&'a [u8]>,
    selected_logs: &[(&str, &'a [u8])],
    options: Options,
    producer: Producer<'a>,
    created_utc: &'a str,
    replay: &'a dyn Replay,
) -> Result<Converted<'a>, Refusal> {
    convert_reporting(database, wal, raw_copy, selected_logs, options, producer, created_utc, replay).0
}

/// Convert the staged session and return the outcomes even if a target refuses conversion.
pub fn convert_reporting<'a>(
    database: &'a [u8],
    wal: Option<&[u8]>,
    raw_copy: Option<&'a [u8]>,
    selected_logs: &[(&str, &'a [u8])],
    options: Options,
    producer: Producer<'a>,
    created_utc: &'a str,
    replay: &'a dyn Replay,
) -> (Result<Converted<'a>, Refusal>, Vec<Outcome>) {
    let mut report = Report::new(options);
    let result = convert_staged(database, wal, raw_copy, selected_logs, producer, created_utc, replay, &mut report, 0);
    let outcomes = match &result {
        Ok(converted) => converted.outcomes.clone(),
        Err(_) => report.refused_outcomes(),
    };
    (result, outcomes)
}

fn convert_staged<'a>(
    database: &'a [u8],
    wal: Option<&[u8]>,
    raw_copy: Option<&'a [u8]>,
    selected_logs: &[(&str, &'a [u8])],
    producer: Producer<'a>,
    created_utc: &'a str,
    replay: &'a dyn Replay,
    report: &mut Report,
    mut decoded_label_bytes: u128,
) -> Result<Converted<'a>, Refusal> {
    let options = report.options;
    report.target("raw_copy", "The requested raw database needs a matching SQLite image.");
    require(!options.raw_copy || raw_copy.is_some(), FORMAT)?;
    report.target("schema", "The staged SQLite database or schema is invalid.");
    let db = sqlite(Database::open(database, wal))?;
    report.target("raw_copy", "The supplied image differs from the staged SQLite database.");
    if let Some(raw) = raw_copy {
        require(raw == db.image().as_slice(), FORMAT)?;
    }
    let source = raw_copy.unwrap_or(database);
    let raw_copy = raw_copy.filter(|_| options.raw_copy);
    // Asked before the replay. The package asks again, and by then a long solve has taken many gigabytes.
    if let Some(raw) = raw_copy {
        report.target("raw_copy", "The copy of the 0.4 database is larger than the format takes.");
        charge("record_stored", raw.len() as u128)?;
        charge("record_decoded", raw.len() as u128)?;
    }
    report.carriage(
        "raw_copy",
        options.raw_copy,
        "Retained the supplied SQLite image.",
        "Raw database carriage disabled.",
    );
    report.target("logs", "A selected log name cannot be used as a package member.");
    let logs = log_members(options.include_logs, selected_logs)?;
    report.carriage("logs", options.include_logs, "Retained the selected log bytes.", "Log carriage disabled.");
    let model_id = replay.model_id();

    report.target("schema", "The staged SQLite database or schema is invalid.");
    check_schema(&db, report)?;
    report.target("head", "The live head could not be verified from the staged session.");
    let meta = metadata(&db)?;
    require(meta.get("model").is_some_and(|saved| saved == model_id), FORMAT)?;
    let head_text = meta.get("head").ok_or_else(replay_refusal)?;
    let head_id = head_text.parse::<i64>().map_err(|_| replay_refusal())?;
    require(head_text == &head_id.to_string(), CHECKPOINT_REPLAY)?;
    let saved = snapshot_rows(&db);
    let places = saved.iter().flat_map(|saved| saved.values()).filter_map(|values| match values.get(1) {
        Some(Sql::Integer(id)) => Some(*id),
        _ => None,
    });
    let mut history = History::new(&db, replay, std::iter::once(head_id).chain(places))?;
    history.verify(head_id).map_err(|failure| failure.refusal)?;
    let head_labels = history.paths.labels(point(head_id)).expect("the first path's end is kept");
    let head_labels: Vec<_> = head_labels.iter().flat_map(|label| label.to_le_bytes()).collect();
    decoded_label_bytes += head_labels.len() as u128;
    charge("bundle_decoded", decoded_label_bytes)?;
    report.add("head", "converted", "Verified the live head from the solved root and the journal.");
    let mut covered = BTreeSet::new();
    let mut ordered_events = history.uncovered(head_id, &mut covered);
    let head_events = ordered_events.len();
    let head_turns = ordered_events.iter().map(|id| history.events[id].word.len()).sum();

    report.event_metadata(&meta, history.rows.len() > 1)?;
    report.target("preferences", "The current preferences could not be converted.");
    let defaults = parse_prefs(DEFAULT_PREFS)?;
    let prefs_contract = pin("retained-0.4", digest_ref("source", LEGACY_SESSION));
    // Count non-record members up front. The records themselves are charged when inserted.
    let mut records = Records::new(model_id, 1 + raw_copy.is_some() as u128 + logs.len() as u128)?;
    let mut current_prefs = defaults.clone();
    if let Some(raw) = meta.get("prefs") {
        current_prefs.extend(parse_prefs(raw)?);
    }
    let (preferences, sections) = Preferences::convert(current_prefs, &defaults["rules"], report)?;
    report.target("preferences", "The current preferences could not be stored.");
    let preferences = preferences.store(&mut records, &prefs_contract)?;
    let source_digest = digest_ref("bytes", source);
    let assistance = imported_assistance("imported", &source_digest);
    let recipe_contract = pin("retained-0.4", digest_ref("source", LEGACY_CORE));
    let macro_set = workspace::convert(
        &sections,
        &mut workspace::Context {
            report: &mut *report,
            records: &mut records,
            replay,
            recipe_contract: &recipe_contract,
        },
    )?;

    let mut snapshots = Vec::new();
    report.target("checkpoints", "The saved checkpoint rows could not be read.");
    for (name, values) in saved? {
        let item = format!("checkpoint:{name}");
        report.target(item.clone(), "The saved checkpoint fields are invalid.");
        let [_, Sql::Integer(id), Sql::Blob(compressed), Sql::Text(hash), Sql::Text(prefs), _] = values.as_slice()
        else {
            return Err(Refusal::new(FORMAT));
        };
        // A checkpoint with a bad path can stay in the raw copy, but its protection rules still have to translate.
        let (preferences, captured) = Preferences::convert(parse_prefs(prefs)?, &defaults["rules"], report)?;
        // 1.0 checkpoints do not restore the workspace. A captured section equal to the current one loses nothing.
        for (name, value) in captured {
            if sections.get(&name) != Some(&value) {
                record_section(report, &name)?;
            }
        }
        let result = (|| {
            let labels = snapshot_labels(compressed, hash, &mut decoded_label_bytes)?;
            // The labels are those of `hash`.
            if history.verify(*id)? != hash.as_str() {
                return Err(PathFailure::replay("Captured labels differ from the replay."));
            }
            ordered_events.extend(history.uncovered(*id, &mut covered));
            Ok(labels)
        })();
        match result {
            Ok(labels) => {
                report.target(item.clone(), "The verified checkpoint could not be stored.");
                records.add_label()?;
                let prefs = preferences.store(&mut records, &prefs_contract)?;
                report.add(item, "converted", "Verified the checkpoint path and captured labels.");
                snapshots.push((name, *id, labels, prefs));
            }
            Err(failure) => {
                if !options.raw_copy
                    || failure
                        .refusal
                        .limit
                        .as_ref()
                        .is_some_and(|limit| matches!(limit.row, "archive_replay" | "bundle_decoded"))
                {
                    report.target(item, failure.reason);
                    return Err(failure.refusal);
                }
                report.add(item, "recorded", failure.reason);
                report.add("checkpoints", "recorded", "Unverified checkpoints are retained in the raw database.");
            }
        }
    }
    if report.unmapped.contains_key("preferences:camera") {
        report.target("preferences:camera", "The legacy display camera requires the raw database.");
        require(options.raw_copy, FORMAT)?;
    }
    report.complete_targets();
    if covered.len() + 1 < history.rows.len() {
        report
            .unmapped
            .insert("events:unoffered".to_owned(), "Events outside the verified head and offered checkpoint paths.");
    }
    // Each path names every event (FP.24), so these references alone may be more than one graph has.
    report.target("checkpoints", "The paths of the checkpoints have more references than the format takes.");
    let ends: BTreeSet<_> = snapshots.iter().map(|(_, id, ..)| *id).chain([head_id]).collect();
    charge("graph_edges", ends.len() as u128 * ordered_events.len() as u128)?;
    report.target("recipes", "The recipes on the verified paths could not be stored.");
    charge("archive_events", ordered_events.len() as u128)?;
    let events = ordered_events
        .into_iter()
        .map(|id| history.events.remove(&id).unwrap().store(id, &mut records, &recipe_contract))
        .collect::<Result<Vec<_>, _>>()?;
    let events = Json::List(events);
    report.add("recipes", "converted", "Retained the recipes on verified paths in execution order.");

    report.target("head", "The verified live head could not be stored.");
    let head_event_id = event_id(head_id);
    let head_path = store_path(&mut records, &head_event_id, &events)?;
    let mut paths = BTreeMap::from([(head_id, head_path.clone())]);
    let head_checkpoint = store_checkpoint(
        &mut records,
        "head",
        "Current state",
        &head_labels,
        head_path.clone(),
        preferences.clone(),
        &assistance,
    )?;
    let mut checkpoint_refs = Vec::new();
    let mut checkpoint_labels = Vec::new();
    for (name, id, labels, prefs) in snapshots {
        report.target(format!("checkpoint:{name}"), "The verified checkpoint could not be stored.");
        let path = match paths.entry(id) {
            std::collections::btree_map::Entry::Occupied(path) => path.into_mut(),
            std::collections::btree_map::Entry::Vacant(path) => {
                path.insert(store_path(&mut records, &event_id(id), &events)?)
            }
        };
        checkpoint_refs.push(store_checkpoint(
            &mut records,
            &format!("snapshot:{name}"),
            &name,
            &labels,
            path.clone(),
            prefs,
            &assistance,
        )?);
        checkpoint_labels.push(labels);
    }

    let mut semantic_changes = vec![Json::text("Live undo begins at the imported head (PS3.8).")];
    if report.unmapped.contains_key("meta.magic600_session_attempt_v1") {
        semantic_changes.push(Json::text("Legacy attempt and timer meanings are recorded as unmapped metadata."));
    }
    if report.unmapped.contains_key("preferences:camera") {
        semantic_changes.push(Json::text("The legacy camera pose remains display-only source data."));
    }
    report.target("preferences", "The converted session record could not be stored.");
    let unmapped = report.unmapped.keys().cloned().collect();
    let session = records.keep(
        Json::object([
            ("format", Json::text("c600-session-record")),
            ("version", Json::Int(1)),
            ("head", head_checkpoint),
            ("checkpoints", Json::List(checkpoint_refs)),
            ("preferences", preferences),
            ("attempt", Json::Null),
            ("timer", Json::Null),
            (
                "unmapped",
                Json::List(
                    std::mem::take(&mut report.unmapped)
                        .into_iter()
                        .map(|(item, reason)| {
                            Json::object([("item", Json::Text(item)), ("reason", Json::text(reason))])
                        })
                        .collect(),
                ),
            ),
        ]),
        true,
    )?;
    let outcomes = report.outcomes();
    let mut inputs = vec![digest_ref("bytes", database)];
    if let Some(wal) = wal.filter(|bytes| !bytes.is_empty()) {
        inputs.push(digest_ref("bytes", wal));
    }
    inputs.extend(logs.iter().map(|(_, bytes)| digest_ref("bytes", bytes)));
    report.target("conversion", "The conversion record could not be stored.");
    let conversion = records.wire(
        "migration",
        Json::object([
            (
                "source",
                Json::object([
                    ("format", Json::text("magic600-0.4-session")),
                    ("version", Json::Int(1)),
                    ("edition", Json::Null),
                    ("bytes", source_digest),
                ]),
            ),
            ("target", session.clone()),
            ("converter", pin(producer.version, digest_hex("source", producer.source_sha256))),
            ("inputs", Json::List(inputs)),
            (
                "outcomes",
                Json::List(
                    outcomes
                        .iter()
                        .map(|outcome| {
                            Json::object([
                                ("item", Json::text(&outcome.item)),
                                ("status", Json::text(outcome.status)),
                                ("reason", Json::text(outcome.reason)),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("checks", Json::List(Vec::new())),
            ("semantic_changes", Json::List(semantic_changes)),
        ]),
    )?;

    Ok(Converted {
        outcomes,
        head_events,
        head_turns,
        unmapped,
        producer,
        model_id,
        created_utc,
        options,
        raw_copy,
        logs,
        head_event_id,
        head_labels,
        checkpoint_labels,
        records: records.bytes,
        session_sha: reference_sha(&session).to_owned(),
        path_sha: reference_sha(&head_path).to_owned(),
        macros_sha: macro_set.map(|reference| reference_sha(&reference).to_owned()),
        conversion,
    })
}

fn sqlite<T>(result: Result<T, crate::sqlite::SqliteError>) -> Result<T, Refusal> {
    result.map_err(|_| Refusal::new(FORMAT))
}

fn check_schema(db: &Database<'_>, report: &mut Report) -> Result<(), Refusal> {
    // SQLite removes "IF NOT EXISTS" when it stores 0.4's CREATE statements.
    let tables = sqlite(db.tables())?;
    for (name, definition) in [
        ("meta", "CREATE TABLE meta(key TEXT PRIMARY KEY,value TEXT NOT NULL)"),
        (
            "events",
            concat!(
                "CREATE TABLE events(id INTEGER PRIMARY KEY,parent INTEGER,recipe TEXT NOT NULL,pre TEXT NOT NULL,",
                "post TEXT NOT NULL,certificate TEXT NOT NULL,primitive_count TEXT NOT NULL,stars INTEGER NOT NULL,",
                "total_primitives TEXT NOT NULL,total_stars INTEGER NOT NULL,depth INTEGER NOT NULL,",
                "created REAL NOT NULL,note TEXT NOT NULL,assistance TEXT NOT NULL)"
            ),
        ),
        (
            "snapshots",
            concat!(
                "CREATE TABLE snapshots(name TEXT PRIMARY KEY,head INTEGER NOT NULL,labels BLOB NOT NULL,",
                "hash TEXT NOT NULL,prefs TEXT NOT NULL,created REAL NOT NULL)"
            ),
        ),
    ] {
        require(
            tables.iter().any(|table| {
                table.kind == "table"
                    && table.name == name
                    && table.table_name == name
                    && table.sql.as_deref() == Some(definition)
            }),
            FORMAT,
        )?;
    }
    for entry in tables {
        let reason = match entry.kind.as_str() {
            "table"
                if !entry.name.starts_with("sqlite_")
                    && !matches!(entry.name.as_str(), "meta" | "events" | "snapshots") =>
            {
                "This table has no typed conversion."
            }
            "view" => "This view has no typed conversion.",
            "trigger" => "This trigger has no typed conversion.",
            _ => continue,
        };
        report.record_unknown(format!("{}:{}", entry.kind, entry.name), reason)?;
    }
    Ok(())
}

fn metadata(db: &Database<'_>) -> Result<BTreeMap<String, String>, Refusal> {
    let mut meta = BTreeMap::new();
    for row in sqlite(db.rows("meta"))? {
        let [Sql::Text(key), Sql::Text(value)] = row.values.as_slice() else {
            return Err(Refusal::new(FORMAT));
        };
        require(meta.insert(key.clone(), value.clone()).is_none(), FORMAT)?;
    }
    Ok(meta)
}

fn snapshot_rows(db: &Database<'_>) -> Result<BTreeMap<String, Vec<Sql>>, Refusal> {
    let mut snapshots = BTreeMap::new();
    for row in sqlite(db.rows("snapshots"))? {
        let Some(Sql::Text(name)) = row.values.first() else {
            return Err(Refusal::new(FORMAT));
        };
        require(snapshots.insert(name.clone(), row.values).is_none(), FORMAT)?;
    }
    Ok(snapshots)
}

fn log_members<'a>(include: bool, selected: &[(&str, &'a [u8])]) -> Result<Vec<(String, &'a [u8])>, Refusal> {
    if !include {
        return Ok(Vec::new());
    }
    require(!selected.is_empty(), FORMAT)?;
    let mut seen = BTreeSet::new();
    selected
        .iter()
        .map(|&(name, bytes)| {
            require(
                !matches!(name, "" | ".")
                    && !name.contains("..")
                    && !name.contains(['/', '\\', ':', '\0'])
                    && seen.insert(name),
                FORMAT,
            )?;
            Ok((format!("logs/{name}"), bytes))
        })
        .collect()
}

struct History<'a> {
    replay: &'a dyn Replay,
    rows: BTreeMap<i64, Vec<Sql>>,
    events: BTreeMap<i64, Event>,
    paths: Paths<'a, i64>,
    /// The letters that were replayed.
    replayed: u128,
}

struct PathFailure {
    refusal: Refusal,
    reason: &'static str,
}

fn replay_refusal() -> Refusal {
    Refusal::new(CHECKPOINT_REPLAY)
}

impl PathFailure {
    fn replay(reason: &'static str) -> Self {
        Self { refusal: replay_refusal(), reason }
    }
}

impl<'a> History<'a> {
    /// `heads` are the ends of the paths, in the order in which they are verified.
    fn new(db: &Database<'_>, replay: &'a dyn Replay, heads: impl Iterator<Item = i64>) -> Result<Self, Refusal> {
        let rows: BTreeMap<_, _> = sqlite(db.rows("events"))?.into_iter().map(|row| (row.rowid, row.values)).collect();
        let Some([Sql::Null, Sql::Null, Sql::Text(recipe), Sql::Text(_), Sql::Text(_), ..]) =
            rows.get(&0).map(Vec::as_slice)
        else {
            return Err(replay_refusal());
        };
        require(parse(recipe.as_bytes()) == Some(Json::List(Vec::new())), CHECKPOINT_REPLAY)?;
        let parent = |id| match rows.get(&id)?.get(1) {
            Some(Sql::Integer(parent)) => point(*parent),
            _ => None,
        };
        let paths = Paths::new(replay, heads.map(point), parent);
        Ok(Self { replay, rows, events: BTreeMap::new(), paths, replayed: 0 })
    }

    /// Replays what is left of the path to `head` and returns the digest of the state there.
    fn verify(&mut self, head: i64) -> Result<&str, PathFailure> {
        let point = point(head);
        if self.paths.digest(point).is_none() {
            self.follow(head)?;
        }
        Ok(self.paths.digest(point).expect("a path that was followed is checked to its end"))
    }

    fn follow(&mut self, head: i64) -> Result<(), PathFailure> {
        let mut chain = Vec::new();
        let mut seen = BTreeSet::new();
        let mut id = head;
        while id != 0 && !self.paths.is_start(id) {
            if id < 0 {
                return Err(PathFailure::replay("An event on the checkpoint path has a negative ID."));
            }
            if !seen.insert(id) {
                return Err(PathFailure::replay("The checkpoint path has a parent cycle."));
            }
            let Some(row) = self.rows.get(&id) else {
                return Err(PathFailure::replay("An event on the checkpoint path is missing."));
            };
            let Some(Sql::Integer(parent)) = row.get(1) else {
                return Err(PathFailure::replay("An event on the checkpoint path has an invalid parent."));
            };
            chain.push(id);
            id = *parent;
        }
        chain.reverse();

        let mut letters = self.replayed;
        for &id in &chain {
            let event = match self.events.entry(id) {
                std::collections::btree_map::Entry::Occupied(event) => event.into_mut(),
                std::collections::btree_map::Entry::Vacant(event) => {
                    event.insert(Event::expand(&self.rows[&id], self.replay).map_err(|refusal| PathFailure {
                        refusal,
                        reason: "An event recipe on the checkpoint path failed validation.",
                    })?)
                }
            };
            letters += event.word.len() as u128;
            charge("archive_replay", letters)
                .map_err(|refusal| PathFailure { refusal, reason: "Archive replay exceeds its limit." })?;
        }
        if !self.paths.is_broken(id) {
            self.replayed = letters;
        }
        let events = &self.events;
        let words: Vec<_> = chain.iter().map(|id| (*id, events[id].word.as_slice())).collect();
        // 0.4 has no separate live label array on disk. Its solved root and journal hashes establish the head
        // witness. Snapshots, including one at the live head, are checked independently against that witness.
        let agrees = |id, pre: &str, post: &str| events[&id].pre == pre && events[&id].post == post;
        self.paths.follow(point(id), &words, agrees).map_err(PathFailure::replay)?;
        let root = &self.rows[&0];
        let solved = Sql::Text(self.paths.digest(None).unwrap_or_default().to_owned());
        if root[3] != solved || root[4] != solved {
            return Err(PathFailure::replay("Event boundary hashes differ from the replay."));
        }
        Ok(())
    }

    /// The events of a checked path to `head` that `covered` does not hold yet, in their order.
    fn uncovered(&self, head: i64, covered: &mut BTreeSet<i64>) -> Vec<i64> {
        let mut events = Vec::new();
        let mut id = head;
        while id != 0 && covered.insert(id) {
            events.push(id);
            id = self.events[&id].parent;
        }
        events.reverse();
        events
    }
}

/// An event's place in the replay: 0.4 gives the solved root the number 0.
fn point(id: i64) -> Option<i64> {
    (id != 0).then_some(id)
}

struct Event {
    parent: i64,
    pre: String,
    post: String,
    steps: Json,
    word: Vec<i32>,
}

impl Event {
    fn expand(row: &[Sql], replay: &dyn Replay) -> Result<Self, Refusal> {
        let [Sql::Null, Sql::Integer(parent), Sql::Text(recipe), Sql::Text(pre), Sql::Text(post), _, Sql::Text(count), ..] =
            row
        else {
            return Err(Refusal::new(FORMAT));
        };
        require(row.len() == 14, FORMAT)?;
        charge("record_decoded", recipe.len() as u128)?;
        let steps = recipe_steps(recipe)?;
        let word = replay.expand_recipe(&steps)?;
        charge("recipe_primitives", word.len() as u128)?;
        require(count == &word.len().to_string(), DIGEST)?;
        Ok(Self { parent: *parent, pre: pre.clone(), post: post.clone(), steps, word })
    }

    fn store(self, id: i64, records: &mut Records, contract: &Json) -> Result<Json, Refusal> {
        let recipe = workspace::store_recipe(records, self.steps, &self.word, contract)?;
        Ok(Json::object([
            ("id", Json::Text(id.to_string())),
            ("parent", if self.parent == 0 { Json::Null } else { Json::Text(self.parent.to_string()) }),
            ("value", recipe),
            ("pre", digest_hex("labels", &self.pre)),
            ("post", digest_hex("labels", &self.post)),
            ("preferences", Json::Null),
        ]))
    }
}

fn recipe_steps(recipe: &str) -> Result<Json, Refusal> {
    let Some(Json::List(mut steps)) = parse(recipe.as_bytes()) else {
        return Err(Refusal::new(CANON));
    };
    charge("recipe_steps", steps.len() as u128)?;
    let mut letters = 0;
    for step in &mut steps {
        let Json::Object(fields) = step else { return Err(Refusal::new(FORMAT)) };
        match fields.get("kind").and_then(Json::as_text) {
            Some("word") if fields.len() == 2 => {
                let Some(Json::List(moves)) = fields.get("moves") else { return Err(Refusal::new(FORMAT)) };
                charge("recipe_word_letters", moves.len() as u128)?;
                require(
                    moves
                        .iter()
                        .all(|m| matches!(m, Json::Int(n) if (1..=GENERATORS as u64).contains(&n.unsigned_abs()))),
                    CANON,
                )?;
                letters += moves.len() as u128;
                charge("recipe_primitives", letters)?;
            }
            Some("star") => {
                require(fields.keys().all(|k| matches!(k.as_str(), "kind" | "orbit" | "node" | "sign")), FORMAT)?;
                require(
                    matches!(fields.get("orbit"), Some(Json::Int(o)) if (0..ORBITS as i64).contains(o))
                        && matches!(fields.get("node"), Some(Json::Int(n)) if *n >= 0)
                        && matches!(fields.get("sign"), None | Some(Json::Int(-1 | 1))),
                    CANON,
                )?;
                fields.entry("sign".to_owned()).or_insert(Json::Int(1));
            }
            _ => return Err(Refusal::new(FORMAT)),
        }
    }
    Ok(Json::List(steps))
}

fn snapshot_labels(compressed: &[u8], hash: &str, decoded_label_bytes: &mut u128) -> Result<Vec<u8>, PathFailure> {
    let invalid = || PathFailure::replay("Captured checkpoint labels have an invalid zlib stream or length.");
    let [cmf, flags, body @ .., a, b, c, d] = compressed else { return Err(invalid()) };
    if cmf & 15 != 8 || cmf >> 4 > 7 || u16::from_be_bytes([*cmf, *flags]) % 31 != 0 || flags & 32 != 0 {
        return Err(invalid());
    }
    let (labels, consumed) = inflate(body, 4 * SLOTS).map_err(|_| invalid())?;
    *decoded_label_bytes += labels.len() as u128;
    charge("bundle_decoded", *decoded_label_bytes)
        .map_err(|refusal| PathFailure { refusal, reason: "Decoded checkpoint labels exceed the bundle limit." })?;
    if consumed != body.len() || labels.len() != 4 * SLOTS {
        return Err(invalid());
    }
    // The zlib wrapper stores Adler-32 over the decoded bytes.
    let (low, high) = labels.iter().fold((1u32, 0u32), |(low, high), &byte| {
        let low = (low + u32::from(byte)) % 65_521;
        (low, (high + low) % 65_521)
    });
    if (high << 16 | low) != u32::from_be_bytes([*a, *b, *c, *d]) {
        return Err(invalid());
    }
    if sha256_hex(&labels) != hash {
        return Err(PathFailure::replay("Captured labels differ from the saved checkpoint hash."));
    }
    Ok(labels)
}

type LegacyPrefs = BTreeMap<String, json::Value>;

fn parse_prefs(raw: &str) -> Result<LegacyPrefs, Refusal> {
    charge("legacy_prefs_chars", raw.chars().count() as u128)?;
    match json::parse(raw.as_bytes()) {
        Ok(json::Value::Object(prefs)) => Ok(prefs),
        // An unreadable preference object cannot establish the protection set.
        _ => Err(Refusal::new(FORMAT)),
    }
}

struct Preferences {
    orbits: BTreeSet<i64>,
    entries: Vec<Json>,
}

impl Preferences {
    /// Convert the typed preferences and return the workspace sections, which the caller converts or records.
    fn convert(
        mut prefs: LegacyPrefs,
        default_rules: &json::Value,
        report: &mut Report,
    ) -> Result<(Self, LegacyPrefs), Refusal> {
        use json::Value;

        report.target("protection", "The exact protected orbit sets could not be converted.");
        let orbits = match prefs.remove("protected") {
            None => BTreeSet::new(),
            Some(Value::Array(members)) => members
                .iter()
                .map(|member| {
                    member.as_i64().filter(|o| (0..ORBITS as i64).contains(o)).ok_or_else(|| Refusal::new(FORMAT))
                })
                .collect::<Result<_, _>>()?,
            _ => return Err(Refusal::new(FORMAT)),
        };
        if let Some(workspace) = prefs.get("layout").and_then(|layout| layout.get("magic600_experiment")) {
            // A workspace can hold live position locks alongside non-mechanical layout data. FP.14 v1 has only orbits.
            let locks = |block: &Value| {
                block
                    .get("block")
                    .and_then(|block| block.get("protected"))
                    .is_some_and(|value| !matches!(value, Value::Array(members) if members.is_empty()))
            };
            let saved_locks = workspace
                .get("contexts")
                .and_then(Value::as_object)
                .is_some_and(|contexts| contexts.values().any(locks));
            require(!locks(workspace) && !saved_locks, FORMAT)?;
        }

        let mut entries = Vec::new();
        let mut sections = LegacyPrefs::new();
        for (name, value) in prefs {
            if name == "camera" {
                // Recorded data is retained only in the raw copy (PS3.6); `convert_staged` stops without it once every
                // protection set has been checked.
                report.unmapped.insert("preferences:camera".to_owned(), CAMERA_REASON);
                report.add("preferences:camera", "recorded", CAMERA_REASON);
                report.add("preferences", "recorded", "Unsupported preferences are retained in the raw database.");
                continue;
            }
            if name == "rules" && &value == default_rules {
                report.add("preferences:rules", "converted", "The built-in filter is implicit.");
                continue;
            }
            if workspace_targets(&name).is_some() {
                sections.insert(name, value);
                continue;
            }
            let item = format!("preferences:{name}");
            report.target(item.clone(), "This preference has no valid typed conversion.");
            let source = value.canonical();
            let (value, status, reason) = if typed_preference(&name, &value) {
                (parse(source.as_bytes()).ok_or_else(|| Refusal::new(CANON))?, "converted", "Retained the typed value.")
            } else {
                require(report.options.raw_copy, FORMAT)?;
                report.add("preferences", "recorded", "Unsupported preferences are retained in the raw database.");
                (Json::Null, "recorded", "This preference has no valid typed conversion.")
            };
            report.add(item, status, reason);
            entries.push(Json::object([
                ("name", Json::Text(name)),
                ("value", value),
                ("outcome", Json::text(status)),
                ("source", digest_ref("bytes", source.as_bytes())),
            ]));
        }
        Ok((Self { orbits, entries }, sections))
    }

    fn store(self, records: &mut Records, contract: &Json) -> Result<Json, Refusal> {
        let members = self
            .orbits
            .into_iter()
            .map(|id| Json::object([("kind", Json::text("orbit")), ("id", Json::Int(id))]))
            .collect();
        let protection = records.wire(
            "protection-set",
            Json::object([
                ("level", Json::text("labels")),
                ("members", Json::List(members)),
                ("mode", Json::text("net")),
                ("contract", contract.clone()),
                ("origin", Json::Null),
            ]),
        )?;
        records.wire(
            "preferences",
            Json::object([
                ("contract", contract.clone()),
                ("entries", Json::List(self.entries)),
                ("protection", protection),
                ("conversion", Json::Null),
            ]),
        )
    }
}

/// Record a captured workspace section in the raw copy, or refuse without it (PS3.6).
fn record_section(report: &mut Report, name: &str) -> Result<(), Refusal> {
    let item = format!("workspace:{name}");
    report.target(item.clone(), "This workspace section requires the raw database.");
    require(report.options.raw_copy, FORMAT)?;
    report.add(item, "recorded", WORKSPACE_REASON);
    for &target in workspace_targets(name).unwrap_or(&[]) {
        report.add(target, "recorded", WORKSPACE_REASON);
    }
    Ok(())
}

fn workspace_targets(name: &str) -> Option<&'static [&'static str]> {
    Some(match name {
        "macro_library" => &["macro_sets"],
        "keybinds" => &["twist_keys", "command_keys"],
        "rules" | "named_sets" | "filter_sequence" | "sequence_index" => &["filters"],
        "layout" => &["macro_sets", "filters", "twist_keys", "command_keys", "preferences"],
        "presets" | "bookmarks" | "assistance_profile" | "input_profile" => &["preferences"],
        _ => return None,
    })
}

fn typed_preference(name: &str, value: &json::Value) -> bool {
    use json::Value;
    match name {
        "orbit" => matches!(value, Value::Int(n) if (0..ORBITS as i64).contains(n)),
        "pin_safety" => matches!(value, Value::Bool(_)),
        "selected" => value == &Value::Null || matches!(value, Value::Int(n) if (0..PIECES as i64).contains(n)),
        "focus_color" => matches!(value, Value::Null | Value::Int(1..=600)),
        "view" => value.as_object().is_some_and(|view| {
            view.iter().all(|(key, entry)| {
                matches!(key.as_str(), "native_hide_frame" | "native_adaptive_motion")
                    && matches!(entry, Value::Bool(_))
            })
        }),
        "inspection" => value == &Value::Null || typed_inspection(value),
        _ => false,
    }
}

fn typed_inspection(value: &json::Value) -> bool {
    let Some(fields) = value.as_object() else { return false };
    let target = match value.get("kind").and_then(json::Value::as_str) {
        Some("home-centers") => "identity",
        Some("required-piece") if value.get("target_position") == value.get("source_position") => "target_position",
        _ => return false,
    };
    fields.len() == 6
        && [("source_position", PIECES), (target, PIECES), ("clicked_slot", SLOTS), ("clicked_label", SLOTS)]
            .into_iter()
            .all(|(key, limit)| {
                value.get(key).and_then(json::Value::as_i64).is_some_and(|n| (0..limit as i64).contains(&n))
            })
        && value
            .get("source_state")
            .and_then(json::Value::as_str)
            .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}

struct Report {
    options: Options,
    outcomes: BTreeMap<String, (&'static str, &'static str)>,
    unmapped: BTreeMap<String, &'static str>,
    target: (String, &'static str),
}

impl Report {
    fn new(options: Options) -> Self {
        Self { options, outcomes: BTreeMap::new(), unmapped: BTreeMap::new(), target: (String::new(), "") }
    }

    fn target(&mut self, item: impl Into<String>, reason: &'static str) {
        self.target = (item.into(), reason);
    }

    fn outcomes(&self) -> Vec<Outcome> {
        self.outcomes.iter().map(|(item, &(status, reason))| Outcome { item: item.clone(), status, reason }).collect()
    }

    fn refused_outcomes(mut self) -> Vec<Outcome> {
        let (item, reason) = std::mem::take(&mut self.target);
        self.outcomes.insert(item, ("refused", reason));
        self.outcomes()
    }

    fn complete_targets(&mut self) {
        for (item, reason) in [
            ("macro_sets", "Empty macro library."),
            ("protection", "Retained the exact protected orbit sets."),
            ("filters", "Built-in filter defaults."),
            ("preferences", "Retained the typed session and captured preferences."),
            ("checkpoints", "Checked each saved checkpoint against its own path."),
            ("twist_keys", "Empty twist key map."),
            ("command_keys", "Empty command key map."),
        ] {
            self.add(item, "converted", reason);
        }
    }

    fn carriage(&mut self, item: &str, include: bool, present: &'static str, absent: &'static str) {
        if include {
            self.add(item, "recorded", present);
        } else {
            self.add(item, "converted", absent);
        }
    }

    fn add(&mut self, item: impl Into<String>, status: &'static str, reason: &'static str) {
        let item = item.into();
        if status == "recorded" {
            self.outcomes.insert(item, (status, reason));
        } else {
            self.outcomes.entry(item).or_insert((status, reason));
        }
    }

    fn record_unknown(&mut self, item: String, reason: &'static str) -> Result<(), Refusal> {
        if !self.options.raw_copy {
            self.target(item, reason);
            return Err(Refusal::new(FORMAT));
        }
        self.add(item.clone(), "recorded", reason);
        self.unmapped.insert(item, reason);
        Ok(())
    }

    fn event_metadata(&mut self, meta: &BTreeMap<String, String>, events: bool) -> Result<(), Refusal> {
        if events {
            self.unmapped.extend(
                [
                    ("events.created", "Legacy event timestamps."),
                    ("events.note", "Legacy event notes."),
                    ("events.assistance", "Legacy event assistance labels."),
                    ("events.stars", "Legacy event star counts."),
                    ("events.total_primitives", "Legacy cumulative primitive counts."),
                    ("events.total_stars", "Legacy cumulative star counts."),
                    ("events.depth", "Legacy event depths."),
                    ("events.certificate", "Legacy certificate IDs only."),
                ]
                .map(|(item, reason)| (item.to_owned(), reason)),
            );
        }
        self.unmapped.insert("snapshots.created".to_owned(), "Legacy checkpoint timestamps.");
        for key in meta.keys() {
            let (item, reason) = match key.as_str() {
                "model" | "head" | "prefs" => continue,
                "magic600_session_attempt_v1" => {
                    ("meta.magic600_session_attempt_v1", "Legacy attempt and timer meanings.")
                }
                key if key.starts_with("redo:") => ("meta.redo:*", "Legacy redo selections."),
                key if key.starts_with("event:") && key.ends_with(":workflow") => {
                    ("meta.event:*:workflow", "Legacy event workflow metadata.")
                }
                _ => {
                    self.record_unknown(format!("meta.{key}"), "This metadata key has no typed conversion.")?;
                    continue;
                }
            };
            self.unmapped.insert(item.to_owned(), reason);
        }
        Ok(())
    }
}

struct Records {
    identity: Json,
    bytes: BTreeMap<String, Vec<u8>>,
    members: u128,
}

impl Records {
    fn new(model_id: &str, members: u128) -> Result<Self, Refusal> {
        charge("bundle_members", members)?;
        Ok(Self { identity: record::identity_json(&IdentityBlock::full(model_id)), bytes: BTreeMap::new(), members })
    }

    fn add_label(&mut self) -> Result<(), Refusal> {
        charge_member(&mut self.members)
    }

    fn keep(&mut self, value: Json, session: bool) -> Result<Json, Refusal> {
        let bytes = if session { canonical(&value) } else { record::write_record(&value)? };
        let reference = record::reference(&value);
        if let std::collections::btree_map::Entry::Vacant(slot) = self.bytes.entry(reference_sha(&reference).to_owned())
        {
            charge_member(&mut self.members)?;
            slot.insert(bytes);
        }
        Ok(reference)
    }

    fn wire(&mut self, kind: &str, payload: Json) -> Result<Json, Refusal> {
        self.wire_with(kind, payload, Json::Null)
    }

    fn wire_with(&mut self, kind: &str, payload: Json, provenance: Json) -> Result<Json, Refusal> {
        self.keep(
            Json::object([
                ("format", Json::Text(record::ident(kind))),
                ("version", Json::Int(1)),
                ("identity", self.identity.clone()),
                ("payload", payload),
                ("provenance", provenance),
            ]),
            false,
        )
    }
}

fn charge_member(members: &mut u128) -> Result<(), Refusal> {
    charge("bundle_members", *members + 1)?;
    *members += 1;
    Ok(())
}

fn reference_sha(reference: &Json) -> &str {
    sha_of(reference.get("content").unwrap()).unwrap()
}

fn event_id(id: i64) -> String {
    if id == 0 {
        String::new()
    } else {
        id.to_string()
    }
}

fn digest_hex(role: &str, sha: &str) -> Json {
    Json::object([("role", Json::text(role)), ("sha256", Json::text(sha))])
}

fn pin(version: &str, source: Json) -> Json {
    Json::object([("version", Json::text(version)), ("source", source)])
}

fn store_path(records: &mut Records, head: &str, events: &Json) -> Result<Json, Refusal> {
    records.wire(
        "replay-path",
        Json::object([("root", Json::Null), ("head", Json::text(head)), ("events", events.clone())]),
    )
}

fn store_checkpoint(
    records: &mut Records,
    id: &str,
    name: &str,
    labels: &[u8],
    path: Json,
    preferences: Json,
    assistance: &Json,
) -> Result<Json, Refusal> {
    records.wire(
        "checkpoint",
        Json::object([
            ("id", Json::text(id)),
            ("name", Json::text(name)),
            ("mode", Json::text("jumble_off")),
            ("state", Json::object([("digest", digest_ref("labels", labels)), ("data", blob(labels))])),
            ("root", Json::object([("kind", Json::text("solved"))])),
            ("path", path),
            ("preferences", preferences),
            ("episode", Json::Null),
            ("exit", Json::Null),
            ("assistance", assistance.clone()),
        ]),
    )
}

/// A saved 0.4 macro's block (BND.23, FP.18): `own`, imported from the exact retained recipe source bytes, whose digest
/// is both `producer.origin` and `legacy.source`, so two recipes from one database have different origins.
fn macro_assistance(recipe_source: &[u8]) -> Json {
    imported_assistance("own", &digest_ref("bytes", recipe_source))
}

/// FP.17's imported capability form, with unavailable legacy dependency history explicitly recorded. A checkpoint cites
/// the whole database image as `imported`; a saved macro uses [`macro_assistance`].
fn imported_assistance(author: &str, source: &Json) -> Json {
    Json::object([
        (
            "block",
            Json::object([
                ("version", Json::Int(1)),
                ("form", Json::text("capability_separation")),
                ("contract", pin("FP.17", digest_ref("source", FORMAT_PACKET))),
                ("checker", Json::Null),
            ]),
        ),
        ("author", Json::text(author)),
        ("producer", Json::object([("kind", Json::text("import")), ("origin", source.clone())])),
        ("profile", Json::text("none")),
        ("depends", Json::object([("kind", Json::text("not_recorded"))])),
        ("parts", Json::List(Vec::new())),
        ("pick", Json::Null),
        ("declassified", Json::List(Vec::new())),
        (
            "legacy",
            Json::object([
                ("source", source.clone()),
                ("labels", Json::List(Vec::new())),
                ("missing", Json::List(vec![Json::text("producing_run"), Json::text("dependency_history")])),
            ]),
        ),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::path::Path;

    use c600_session::persist::{codec::bounds, codes::SIZE};

    use crate::package::ReplayedPath;
    use crate::replay::KernelReplay;

    struct CountingReplay {
        kernel: KernelReplay,
        events: Cell<usize>,
    }

    impl Replay for CountingReplay {
        fn model_id(&self) -> &str {
            self.kernel.model_id()
        }

        fn expand_recipe(&self, steps: &Json) -> Result<Vec<i32>, Refusal> {
            self.kernel.expand_recipe(steps)
        }

        fn replay_from(&self, labels: Option<&[i32]>, events: &[&[i32]]) -> Result<ReplayedPath, Refusal> {
            self.events.set(self.events.get() + events.len());
            self.kernel.replay_from(labels, events)
        }

        fn collateral(&self, steps: &Json) -> Result<Option<crate::package::Collateral>, Refusal> {
            self.kernel.collateral(steps)
        }
    }

    #[test]
    fn c1_to_c3_bundle_decoded_counts_head_and_unoffered_snapshots_before_replay() {
        let database = include_bytes!("../fixtures/legacy/corrupt-abandoned.bin");
        let replay = CountingReplay {
            kernel: KernelReplay::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")).unwrap(),
            events: Cell::new(0),
        };
        let source_sha256 = sha256_hex(b"LP6 bundle limit test producer");
        let limit = bounds("bundle_decoded").1;
        let label_bytes = (4 * SLOTS) as u128;

        // Seed the accounting up to the boundary so the real fixture can cross FP.9 without allocating 4 GiB.
        // The order is the live head, the solved checkpoint, the corrupt path at b, and the checkpoint at d.
        for (arrays_before_limit, refused_item, replayed) in
            [(0, "head", 3), (2, "checkpoint:b", 3), (3, "checkpoint:d", 4)]
        {
            replay.events.set(0);
            let options = Options { raw_copy: true, include_logs: false };
            let mut report = Report::new(options);
            let result = convert_staged(
                database,
                None,
                Some(database),
                &[],
                Producer { name: "bundle limit test", version: "1", source_sha256: &source_sha256 },
                "2026-11-30T00:00:00Z",
                &replay,
                &mut report,
                u128::from(limit) - arrays_before_limit * label_bytes,
            );
            let refusal = result.err().expect("expected an accumulated label budget refusal");
            assert_eq!(refusal.code, SIZE);
            let attempted = refusal.limit.unwrap();
            assert_eq!((attempted.row, attempted.max), ("bundle_decoded", limit));
            assert_eq!(attempted.attempted, (u128::from(limit) + label_bytes).to_string());
            assert_eq!(replay.events.get(), replayed, "{refused_item}");
            let outcomes = report.refused_outcomes();
            let refused: Vec<_> = outcomes.iter().filter(|outcome| outcome.status == "refused").collect();
            assert_eq!(refused.len(), 1);
            assert_eq!(refused[0].item, refused_item);
            if refused_item == "checkpoint:d" {
                assert!(outcomes.iter().any(|outcome| outcome.item == "checkpoint:b" && outcome.status == "recorded"));
            }
        }
    }

    #[test]
    fn c2_bundle_member_refusal_leaves_the_record_collection_unchanged() {
        let limit = bounds("bundle_members").1;
        let mut records = Records::new("test", u128::from(limit)).unwrap();
        let refusal = records.keep(Json::Null, true).unwrap_err();
        assert_eq!(refusal.code, SIZE);
        let attempted = refusal.limit.unwrap();
        assert_eq!((attempted.row, attempted.max), ("bundle_members", limit));
        assert_eq!(attempted.attempted, (limit + 1).to_string());
        assert!(records.bytes.is_empty());
    }
}
