//! FP.28's publication of a validated package through the session store's publisher (PS3.9; piece I5 of the LP6
//! plan).

use c600_session::disk::Disk;
use c600_session::persist::codec::{canonical, content_ref, digest_ref, read_canonical, sha_of, Json};
use c600_session::persist::codes::FORMAT;
use c600_session::persist::migrate::{self, Package, Publisher};
use c600_session::persist::{record, Refusal};

use crate::package::{self, Replay, ValidatedPackage};
use crate::zip::require;

pub use c600_session::persist::migrate::{PublishError, UNKNOWN_OUTCOME};

/// Validates and replays the package before publishing a fresh generation under `id`.
/// Reconcile an unknown outcome with the same ID and package bytes before retrying.
pub fn publish<D: Disk>(
    publisher: &mut Publisher<D>,
    id: &str,
    bytes: &[u8],
    replay: &dyn Replay,
) -> Result<Json, PublishError> {
    let package = store_package(package::read(bytes, replay)?, bytes)?;
    publisher.publish(id, &package, &|package| {
        let archive = package.originals.first().ok_or_else(|| Refusal::new(FORMAT))?;
        package::read(archive, replay).map(|_| ())
    })
}

/// Makes the pointer durable as it stands ([`Publisher::settle`]), reads back the validated active generation and
/// checks its ID and original package digest. A failed barrier or readback leaves the outcome unknown: a pointer that
/// is only readable can still be lost (LP6-01).
pub fn reconcile<D: Disk>(publisher: &mut Publisher<D>, id: &str, bytes: &[u8]) -> Result<bool, PublishError> {
    let active = publisher.settle().map_err(|_| PublishError::UnknownOutcome)?;
    let Some(meta) = active.filter(|meta| meta.get("id").and_then(Json::as_text) == Some(id)) else {
        return Ok(false);
    };
    // The validation record binds the original package bytes to the generation's object archive.
    let sha = meta
        .get("validation")
        .and_then(|reference| reference.get("content"))
        .and_then(sha_of)
        .ok_or(PublishError::UnknownOutcome)?;
    let record = publisher.object(sha).map_err(|_| PublishError::UnknownOutcome)?;
    let validation = read_canonical(&record).map_err(|_| PublishError::UnknownOutcome)?;
    let archive =
        validation.get("payload").and_then(|payload| payload.get("source")).and_then(|source| source.get("bytes"));
    Ok(validation.get("format").and_then(Json::as_text) == Some("c600-migration")
        && archive == Some(&digest_ref("bytes", bytes)))
}

fn field<'a>(value: &'a Json, name: &str) -> Result<&'a Json, Refusal> {
    value.get(name).ok_or_else(|| Refusal::new(FORMAT))
}

fn store_package(validated: ValidatedPackage<'_>, bytes: &[u8]) -> Result<Package, Refusal> {
    let Json::List(entries) = field(&validated.manifest, "entries")? else { return Err(Refusal::new(FORMAT)) };
    let session = entries
        .iter()
        .find(|entry| entry.get("path").and_then(Json::as_text) == Some("session/record.json"))
        .and_then(sha_of)
        .and_then(|sha| validated.records.get(sha))
        .ok_or_else(|| Refusal::new(FORMAT))?;
    let conversion = record::follow(field(&validated.manifest, "conversion")?, &validated.records, FORMAT)?;
    let payload = field(conversion, "payload")?;
    migrate::check_payload(payload)?;
    require(field(payload, "target")? == &record::reference(session), FORMAT)?;

    // The FP.28 store writes FP.11 records. Its head is the checkpoint named by the FP.24 session wrapper.
    let head = record::follow(field(session, "head")?, &validated.records, FORMAT)?.clone();
    // The store requires the validation's source among its originals and its target to be the published head.
    // Bind the archive to the checkpoint, keeping the original FP.29 conversion and its checks intact.
    let validation = Json::object([
        ("format", Json::text("c600-migration")),
        ("version", Json::Int(1)),
        ("identity", field(&head, "identity")?.clone()),
        (
            "payload",
            Json::object([
                (
                    "source",
                    Json::object([
                        ("format", field(&validated.manifest, "format")?.clone()),
                        ("version", field(&validated.manifest, "format_version")?.clone()),
                        ("edition", Json::Null),
                        ("bytes", digest_ref("bytes", bytes)),
                    ]),
                ),
                ("target", record::reference(&head)),
                (
                    "converter",
                    Json::object([
                        ("version", Json::text("1")),
                        ("source", digest_ref("source", include_bytes!("publish.rs"))),
                    ]),
                ),
                ("inputs", Json::List(vec![content_ref(conversion)])),
                (
                    "outcomes",
                    Json::List(vec![Json::object([
                        ("item", Json::text("session head")),
                        ("status", Json::text("converted")),
                        ("reason", Json::text("Validated package and replayed checkpoints")),
                    ])]),
                ),
                ("checks", field(payload, "checks")?.clone()),
                ("semantic_changes", Json::List(vec![])),
            ]),
        ),
        ("provenance", Json::Null),
    ]);

    // The replay callback reads the first original. Keep the exact session wrapper addressable by digest.
    let mut originals = vec![bytes.to_vec()];
    let mut records = Vec::with_capacity(validated.records.len() + 1);
    for record in validated.records.into_values() {
        if record.get("format").and_then(Json::as_text) == Some("c600-session-record") {
            originals.push(canonical(&record));
        } else {
            records.push(record);
        }
    }
    records.push(validation.clone());
    Ok(Package { records, originals, head, validation })
}
