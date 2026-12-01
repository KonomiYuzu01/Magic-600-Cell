//! In-memory port of the frozen Python path_b_package fixture builder.

use std::collections::BTreeMap;
use std::num::NonZeroUsize;
use std::path::Path;
use std::sync::OnceLock;

use c600_digest::sha256_hex;
use c600_kernel::{json, Derivation, Kernel, ProtectedSet};
use c600_migrate::package::{self, Options, PackageContent, Producer, Replay, ReplayedPath, CHECKPOINT_REPLAY};
use c600_migrate::zip;
use c600_session::persist::codec::{
    blob, canonical, digest_ref, nat_text, pack_gzip, parse, sha_of, Json, GZIP_PROFILE,
};
use c600_session::persist::codes::CANON;
use c600_session::persist::{record, Refusal};

const VECTORS: &[u8] = include_bytes!("../../../../docs/architecture/1.0/language/format-packet/vectors.json");
const EXAMPLES: &[u8] = include_bytes!("../../../../docs/architecture/1.0/language/format-packet/examples.json");
const CORE: &[u8] = include_bytes!("../../../../core.py");
const PRODUCER: &[u8] = b"golden Path B synthetic producer";
const CREATED_UTC: &str = "1980-01-01T00:00:00Z";
const RAW_COPY: &[u8] = b"synthetic raw copy; never a resolution input\n";
const SESSION: &str = "session/record.json";
const PATHS: &str = "session/checkpoint-paths.json";

pub fn get<'a>(value: &'a Json, name: &str) -> &'a Json {
    value.get(name).unwrap_or_else(|| panic!("fixture field {name}"))
}

pub fn text<'a>(value: &'a Json, name: &str) -> &'a str {
    get(value, name).as_text().unwrap()
}

pub fn list(value: &Json) -> &[Json] {
    let Json::List(values) = value else { panic!("fixture list") };
    values
}

pub fn set(value: &mut Json, key: &str, new: Json) {
    let Json::Object(map) = value else { panic!("fixture object") };
    map.insert(key.to_owned(), new);
}

pub fn vectors() -> &'static [Json] {
    static VALUES: OnceLock<Json> = OnceLock::new();
    list(get(VALUES.get_or_init(|| parse(VECTORS).unwrap()), "path_b_packages"))
}

pub fn provenance() -> &'static Json {
    static VALUES: OnceLock<Json> = OnceLock::new();
    get(get(get(VALUES.get_or_init(|| parse(EXAMPLES).unwrap()), "records"), "manual_capability"), "provenance")
}

pub struct ModelReplay {
    kernel: Kernel,
    model_id: String,
}

pub fn model() -> &'static ModelReplay {
    static MODEL: OnceLock<ModelReplay> = OnceLock::new();
    MODEL.get_or_init(|| {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let kernel = Kernel::load(&assets).unwrap();
        let model_id = kernel.identity().model_id;
        ModelReplay { kernel, model_id }
    })
}

impl Replay for ModelReplay {
    fn model_id(&self) -> &str {
        &self.model_id
    }

    fn expand_recipe(&self, steps: &Json) -> Result<Vec<i32>, Refusal> {
        let steps = json::parse(&canonical(steps)).map_err(|_| Refusal::new(CANON))?;
        let recipe = self.kernel.recipe(&steps).map_err(|_| Refusal::new(CANON))?;
        let chunks = self.kernel.chunks(&recipe, NonZeroUsize::new(65_536).unwrap()).unwrap();
        Ok(chunks.flat_map(|chunk| chunk.letters).collect())
    }

    fn replay(&self, recipe_events: &[&[i32]]) -> Result<ReplayedPath, Refusal> {
        let mut state = self.kernel.solved();
        let mut boundary_sha256 = vec![state.digest().to_owned()];
        let protected = ProtectedSet::none();
        for &word in recipe_events {
            let mut replay = self.kernel.replay(&state, &protected).map_err(|_| Refusal::new(CHECKPOINT_REPLAY))?;
            let word: Vec<_> = word.iter().map(|&m| i64::from(m)).collect();
            replay.push(&word).map_err(|_| Refusal::new(CHECKPOINT_REPLAY))?;
            let Derivation::Derived(derived) = replay.finish() else {
                return Err(Refusal::new(CHECKPOINT_REPLAY));
            };
            state = derived.state;
            boundary_sha256.push(state.digest().to_owned());
        }
        Ok(ReplayedPath { labels: state.labels().to_vec(), boundary_sha256 })
    }
}

fn i32_bytes(values: &[i32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn pin(name: &str) -> Json {
    Json::object([("version", Json::text("fixture-1")), ("source", digest_ref("source", name.as_bytes()))])
}

pub fn ref_sha(reference: &Json) -> &str {
    sha_of(get(reference, "content")).unwrap()
}

fn changed(reference: &mut Json, mutation: &Json) {
    let Json::Object(fields) = reference else { panic!("fixture Ref") };
    if let Some(Json::Object(changes)) = mutation.get("ref") {
        fields.extend(changes.clone());
    }
    if let Some(removed) = mutation.get("remove") {
        for key in list(removed) {
            fields.remove(key.as_text().unwrap()).unwrap();
        }
    }
}

pub struct Records {
    pub bytes: BTreeMap<String, Vec<u8>>,
    identity: Json,
}

impl Records {
    fn new() -> Self {
        Self {
            bytes: BTreeMap::new(),
            identity: Json::object([
                ("puzzle", Json::text("full")),
                ("model_id", Json::text(model().model_id())),
                ("menu_id", Json::Null),
                ("menu_order", Json::Null),
                ("contract_rev", Json::Null),
            ]),
        }
    }

    fn record(&self, kind: &str, payload: Json, version: i64) -> Json {
        Json::object([
            ("format", Json::Text(record::ident(kind))),
            ("version", Json::Int(version)),
            ("identity", self.identity.clone()),
            ("payload", payload),
            (
                "provenance",
                if matches!(kind, "recipe" | "checkpoint" | "replay-path" | "migration") {
                    Json::Null
                } else {
                    provenance().clone()
                },
            ),
        ])
    }

    pub fn keep(&mut self, value: Json) -> Json {
        let reference = record::reference(&value);
        let bytes = if text(&value, "format") == "c600-session-record" || get(&value, "version") != &Json::Int(1) {
            canonical(&value) // the exceptional session wrapper or an intentionally unknown version
        } else {
            record::write_record(&value).unwrap()
        };
        self.bytes.insert(ref_sha(&reference).to_owned(), bytes);
        reference
    }

    pub fn wire(&mut self, kind: &str, payload: Json, version: i64) -> Json {
        self.keep(self.record(kind, payload, version))
    }

    fn preferences(&mut self, protection: &Json, show_frame: bool, version: i64) -> Json {
        let raw = if show_frame { b"show_frame=true".as_slice() } else { b"show_frame=false" };
        self.wire(
            "preferences",
            Json::object([
                ("contract", pin("preferences")),
                (
                    "entries",
                    Json::List(vec![Json::object([
                        ("name", Json::text("show_frame")),
                        ("value", Json::Bool(show_frame)),
                        ("outcome", Json::text("converted")),
                        ("source", digest_ref("bytes", raw)),
                    ])]),
                ),
                ("protection", protection.clone()),
                ("conversion", Json::Null),
            ]),
            version,
        )
    }
}

pub struct Fixture {
    pub records: Records,
    pub named: BTreeMap<String, String>,
    pub head: &'static str,
    pub labels: Vec<Vec<u8>>,
    pub blobs: Vec<Vec<u8>>,
    pub raw_copy: bool,
    pub conversion: Json,
}

pub fn fixture(given: &Json) -> Fixture {
    let name = text(given, "fixture");
    assert!(matches!(name, "fresh-session" | "abandoned-branch"));
    let branch = name == "abandoned-branch";
    let raw_copy = get(given, "raw_copy") == &Json::Bool(true);
    let mutation = given.get("mutation").unwrap_or(&Json::Null);
    let change = mutation.get("kind").and_then(Json::as_text);
    let mut records = Records::new();
    let protection = records.wire(
        "protection-set",
        Json::object([
            ("level", Json::text("labels")),
            ("members", Json::List(vec![Json::object([("kind", Json::text("orbit")), ("id", Json::Int(0))])])),
            ("mode", Json::text("net")),
            ("contract", pin("protection")),
            ("origin", Json::Null),
        ]),
        1,
    );
    let contract = Json::object([("version", Json::text("retained-0.4")), ("source", digest_ref("source", CORE))]);
    let mut states = BTreeMap::from([("", i32_bytes(&model().replay(&[]).unwrap().labels))]);
    let (mut recipes, mut events) = (BTreeMap::new(), Vec::new());
    if branch {
        let first: &[i32] = &[1, 2];
        let abandoned: &[i32] = &[3];
        let current: &[i32] = &[-4];
        let abandoned_path = [first, abandoned];
        let current_path = [first, current];
        let moves = [
            ("1", None, first, std::slice::from_ref(&first)),
            ("2", Some("1"), abandoned, abandoned_path.as_slice()),
            ("3", Some("1"), current, current_path.as_slice()),
        ];
        for (id, parent, word, path) in moves {
            let recipe = records.wire(
                "recipe",
                Json::object([
                    (
                        "steps",
                        Json::List(vec![Json::object([
                            ("kind", Json::text("word")),
                            ("moves", Json::List(word.iter().map(|&x| Json::Int(i64::from(x))).collect())),
                        ])]),
                    ),
                    ("primitive_count", nat_text(word.len() as u128)),
                    ("expansion", digest_ref("recipe_expansion", &i32_bytes(word))),
                    ("contract", contract.clone()),
                ]),
                1,
            );
            states.insert(id, i32_bytes(&model().replay(path).unwrap().labels));
            events.push(Json::object([
                ("id", Json::text(id)),
                ("parent", parent.map_or(Json::Null, Json::text)),
                ("value", recipe.clone()),
                ("pre", digest_ref("labels", &states[parent.unwrap_or("")])),
                ("post", digest_ref("labels", &states[id])),
                ("preferences", Json::Null),
            ]));
            recipes.insert(id, recipe);
        }
    }
    let points: &[&str] = if branch { &["3", "2"] } else { &[""] };
    let head = points[0];
    let mut labels: Vec<_> = points.iter().map(|point| states.remove(point).unwrap()).collect();
    if change == Some("exchange_labels") {
        labels.swap(0, 1);
    }
    let mut checkpoints = Vec::new();
    let events = Json::List(events);
    let mut head_path = Json::Null;
    let mut head_preferences = Json::Null;
    for (position, (&point, labels)) in points.iter().zip(&labels).enumerate() {
        let is_head = position == 0;
        let path = records.wire(
            "replay-path",
            Json::object([("root", Json::Null), ("head", Json::text(point)), ("events", events.clone())]),
            1,
        );
        let mut preferences = records.preferences(&protection, is_head, 1);
        let mut version = 1;
        if is_head {
            head_path = path.clone();
            head_preferences = preferences.clone();
            if change == Some("ref") {
                let Json::Int(record_version) = *get(mutation, "record_version") else { panic!("fixture version") };
                if text(mutation, "at") == "head" {
                    version = record_version;
                } else {
                    assert_eq!(text(mutation, "at"), "head.preferences");
                    preferences = records.preferences(&protection, true, record_version);
                    changed(&mut preferences, mutation);
                }
            }
        }
        let name = if is_head { "Current state" } else { "Abandoned branch" };
        let mut payload = Json::object([
            ("id", if is_head { Json::text("current") } else { Json::Text(format!("branch-{point}")) }),
            ("name", Json::text(name)),
            ("mode", Json::text("jumble_off")),
            ("state", Json::object([("digest", digest_ref("labels", labels)), ("data", blob(labels))])),
            ("root", Json::object([("kind", Json::text("solved"))])),
            ("path", path),
            ("preferences", preferences),
            ("episode", Json::Null),
            ("exit", Json::Null),
            ("assistance", provenance().clone()),
        ]);
        if is_head && change == Some("pad") && text(mutation, "carrier") == "digest" {
            let size = canonical(&records.record("checkpoint", payload.clone(), version)).len();
            set(&mut payload, "name", Json::Text(format!("{name}{}", padding(mutation, size))));
        }
        checkpoints.push(records.wire("checkpoint", payload, version));
    }
    let mut checkpoint_refs = checkpoints.into_iter();
    let mut current = checkpoint_refs.next().unwrap();
    if change == Some("ref") && text(mutation, "at") == "head" {
        changed(&mut current, mutation);
    }
    let mut session = Json::object([
        ("format", Json::text("c600-session-record")),
        ("version", Json::Int(1)),
        ("head", current),
        ("checkpoints", Json::List(checkpoint_refs.collect())),
        ("preferences", head_preferences),
        ("attempt", Json::Null),
        ("timer", Json::Null),
        ("unmapped", Json::List(vec![])),
    ]);
    if change == Some("pad") && text(mutation, "carrier") == "named" {
        let unmapped = |reason| Json::List(vec![Json::object([("item", Json::text("padding")), ("reason", reason)])]);
        set(&mut session, "unmapped", unmapped(Json::text("")));
        let pad = padding(mutation, canonical(&session).len());
        set(&mut session, "unmapped", unmapped(Json::Text(pad)));
    }
    let session = records.keep(session);
    let conversion = records.wire(
        "migration",
        Json::object([
            (
                "source",
                Json::object([
                    ("format", Json::text("magic600-0.4-session")),
                    ("version", Json::Int(1)),
                    ("edition", Json::Null),
                    ("bytes", digest_ref("bytes", b"synthetic locked session copy")),
                ]),
            ),
            ("target", session.clone()),
            ("converter", pin("golden Path B converter")),
            ("inputs", Json::List(vec![])),
            (
                "outcomes",
                Json::List(vec![Json::object([
                    ("item", Json::text("session")),
                    ("status", Json::text("converted")),
                    ("reason", Json::text("synthetic golden package")),
                ])]),
            ),
            ("checks", Json::List(vec![])),
            ("semantic_changes", Json::List(vec![])),
        ]),
        1,
    );
    let mut named = BTreeMap::from([
        (SESSION.to_owned(), ref_sha(&session).to_owned()),
        (PATHS.to_owned(), ref_sha(&head_path).to_owned()),
    ]);
    let mut blobs = Vec::new();
    if branch {
        add_workspace(&mut records, &recipes["1"], &mut named, &mut blobs);
    }
    Fixture { records, named, head, labels, blobs, raw_copy, conversion }
}

fn padding(mutation: &Json, base: usize) -> String {
    let Json::Int(bytes) = *get(mutation, "bytes") else { panic!("fixture size") };
    "x".repeat(bytes as usize - base)
}

fn add_workspace(records: &mut Records, recipe: &Json, named: &mut BTreeMap<String, String>, blobs: &mut Vec<Vec<u8>>) {
    let saved_macro = records.wire(
        "macro",
        Json::object([
            ("id", Json::text("m1")),
            ("name", Json::text("First event again")),
            ("revision", Json::text("0")),
            ("value", recipe.clone()),
            ("metadata", Json::object([])),
            ("evidence", Json::List(vec![])),
        ]),
        1,
    );
    let macros = records.wire(
        "macro-set",
        Json::object([("entries", Json::List(vec![saved_macro])), ("origin", Json::Null)]),
        1,
    );
    named.insert("workspace/macros.json".to_owned(), ref_sha(&macros).to_owned());

    let source = b"highlight orbit 0\n";
    let packed = pack_gzip(source);
    let source_ref = Json::object([
        ("stored", digest_ref("bytes", &packed)),
        ("decoded", digest_ref("bytes", source)),
        ("stored_bytes", nat_text(packed.len() as u128)),
        ("decoded_bytes", nat_text(source.len() as u128)),
        ("encoding", Json::text(GZIP_PROFILE)),
    ]);
    blobs.push(packed);
    let rule = records.wire(
        "filter",
        Json::object([
            ("contract", pin("filter")),
            (
                "rules",
                Json::List(vec![Json::object([("expr", Json::text("orbit 0")), ("style", Json::text("highlight"))])]),
            ),
            ("named_sets", Json::List(vec![])),
            ("source", source_ref),
            ("conversion", Json::Null),
        ]),
        1,
    );
    let workspace = records.wire(
        "workspace",
        Json::object([
            ("id", Json::text("filter")),
            ("kind", Json::text("c600-filter")),
            ("value", rule),
            ("dependencies", Json::List(vec![])),
            ("action", Json::text("converted")),
            ("revision", Json::text("0")),
        ]),
        1,
    );
    named.insert("workspace/workspace.json".to_owned(), ref_sha(&workspace).to_owned());
}

impl Fixture {
    pub fn write(&self) -> Result<Vec<u8>, Refusal> {
        self.write_with(&[], &[])
    }

    pub fn write_with(
        &self,
        retained_workspace: &[zip::Member<'_>],
        logs: &[zip::Member<'_>],
    ) -> Result<Vec<u8>, Refusal> {
        let records: Vec<_> = self.records.bytes.values().map(Vec::as_slice).collect();
        let named: Vec<_> = self.named.iter().map(|(path, sha)| (path.as_str(), sha.as_str())).collect();
        let checkpoints: Vec<_> = self.labels[1..].iter().map(Vec::as_slice).collect();
        let blobs: Vec<_> = self.blobs.iter().map(Vec::as_slice).collect();
        package::write(&PackageContent {
            producer: Producer { name: "golden-path-b", version: "1", source_sha256: &sha256_hex(PRODUCER) },
            model_id: model().model_id(),
            created_utc: CREATED_UTC,
            head_event_id: self.head,
            head_labels: &self.labels[0],
            checkpoint_labels: &checkpoints,
            records: &records,
            named_records: &named,
            blobs: &blobs,
            retained_workspace,
            raw_copy: self.raw_copy.then_some(RAW_COPY),
            logs,
            options: Options { include_logs: !logs.is_empty(), raw_copy: self.raw_copy },
            conversion: &self.conversion,
        })
    }

    /// Build a deliberately invalid package while keeping all entry counts, digests and ZIP CRCs consistent.
    pub fn invalid_archive(&self, mutation: &Json) -> Vec<u8> {
        let by_digest: BTreeMap<_, _> = self.named.iter().map(|(path, sha)| (sha.as_str(), path)).collect();
        let mut members = BTreeMap::new();
        for (sha, bytes) in &self.records.bytes {
            let path = by_digest.get(sha.as_str()).map_or_else(|| format!("records/{sha}.json"), |p| (*p).clone());
            members.insert(path, bytes.clone());
        }
        for bytes in &self.blobs {
            members.insert(format!("blobs/{}", sha256_hex(bytes)), bytes.clone());
        }
        for (index, labels) in self.labels.iter().enumerate() {
            let tag = if index == 0 { "head".to_owned() } else { (index - 1).to_string() };
            members.insert(format!("session/checkpoints/{tag}.labels"), labels.clone());
        }
        if self.raw_copy {
            members.insert("raw/session.sqlite3".to_owned(), RAW_COPY.to_vec());
        }
        match text(mutation, "kind") {
            "drop" => {
                members.remove(text(mutation, "path")).unwrap();
            }
            "add" => {
                let raw = canonical(get(mutation, "record"));
                members.insert(format!("records/{}.json", sha256_hex(&raw)), raw);
            }
            "duplicate" => {
                let raw = members[text(mutation, "path")].clone();
                members.insert(format!("records/{}.json", sha256_hex(&raw)), raw);
            }
            "rename" => {
                let raw = members.remove(text(mutation, "path")).unwrap();
                members.insert(text(mutation, "to").to_owned(), raw);
            }
            "pad" => {
                assert_eq!(text(mutation, "stored"), GZIP_PROFILE);
                let path = if text(mutation, "carrier") == "named" {
                    SESSION.to_owned()
                } else {
                    let session = parse(&members[SESSION]).unwrap();
                    format!("records/{}.json", ref_sha(get(&session, "head")))
                };
                let raw = members.get_mut(&path).unwrap();
                *raw = pack_gzip(raw);
            }
            "ref" => {} // the fixture holds the mutated Ref and its records
            _ => panic!("unknown fixture mutation"),
        }
        let entries = Json::List(
            members
                .iter()
                .map(|(path, bytes)| {
                    let role = match path.as_str() {
                        SESSION => "session",
                        PATHS => "paths",
                        "workspace/macros.json" => "macros",
                        "workspace/workspace.json" => "workspace",
                        "raw/session.sqlite3" => "raw",
                        path if path.starts_with("session/checkpoints/") => "labels",
                        path if path.starts_with("records/") => "record",
                        path if path.starts_with("blobs/") => "blob",
                        _ => panic!("unknown fixture member"),
                    };
                    Json::object([
                        ("path", Json::text(path)),
                        ("bytes", nat_text(bytes.len() as u128)),
                        ("sha256", Json::Text(sha256_hex(bytes))),
                        ("role", Json::text(role)),
                    ])
                })
                .collect(),
        );
        let manifest = canonical(&Json::object([
            ("format", Json::text("C600-MIGRATE")),
            ("format_version", Json::Int(1)),
            (
                "producer",
                Json::object([
                    ("name", Json::text("golden-path-b")),
                    ("version", Json::text("1")),
                    ("source", digest_ref("source", PRODUCER)),
                ]),
            ),
            ("model_id", Json::text(model().model_id())),
            ("created_utc", Json::text(CREATED_UTC)),
            ("head_state_hash", Json::Text(sha256_hex(&self.labels[0]))),
            ("head_event_id", Json::text(self.head)),
            ("entries", entries),
            ("options", Json::object([("raw_copy", Json::Bool(self.raw_copy)), ("include_logs", Json::Bool(false))])),
            ("privacy", Json::object([("publication", Json::text("private"))])),
            ("limits", Json::text("c600-limits-1")),
            ("conversion", self.conversion.clone()),
        ]));
        let members: Vec<_> = std::iter::once(("manifest.json", manifest.as_slice()))
            .chain(members.iter().map(|(path, raw)| (path.as_str(), raw.as_slice())))
            .collect();
        zip::write(&members).unwrap()
    }
}
