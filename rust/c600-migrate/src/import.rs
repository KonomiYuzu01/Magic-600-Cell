//! What every import of a 0.4 session does, whoever asked for it: the command-line tool `c600-import` and the product's
//! host run this one code (LP6, K2). It says what a staged database is, builds the package from the staged copy, names
//! the generation, and reads back from a publication where it came from and which orbits it protects.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process;
use std::time::Duration;

use c600_digest::sha256_hex;
use c600_session::disk::Disk;
use c600_session::persist::codec::{read_canonical, sha_of, Json};
use c600_session::persist::codes::FORMAT;
use c600_session::persist::migrate::{ImportedHead, PublishError, Publisher};

use crate::convert::convert_reporting;
use crate::package::{self, Producer, Replay, SESSION};
use crate::report::{Report, Stage};
use crate::source::{Refusal, Staged};
use crate::sqlite::{Database, SqliteError, Value};

pub const SOURCE_UNVERIFIED: &str = "PS3:input.source_preservation_unverified";
/// The first bytes of every SQLite 3 database.
const SQLITE: &[u8] = b"SQLite format 3\0";

pub fn refusal(code: &'static str, reason: &str) -> Refusal {
    Refusal { code, reason: reason.to_owned() }
}

/// The folder of the staged copy. The source stage cleans up its own failures; this guard owns the folder after a
/// successful stage and removes it when it is dropped.
pub struct StagingFolder(pub PathBuf);

impl StagingFolder {
    /// The path for a new staging folder. `since_epoch` makes it unlike every other one of this process.
    pub fn path(since_epoch: Duration) -> PathBuf {
        std::env::temp_dir().join(format!("c600-import-{}-{}", process::id(), since_epoch.as_nanos()))
    }

    /// Removes the folder now. One that is gone already is no error.
    pub fn remove(&self) -> io::Result<()> {
        match fs::remove_dir_all(&self.0) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}

impl Drop for StagingFolder {
    fn drop(&mut self) {
        if self.remove().is_err() {
            eprintln!("The temporary staging folder could not be removed.");
        }
    }
}

/// What a staged database is when it is no session of the loaded model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unlike {
    /// It is no SQLite database, or one without 0.4's metadata: another program's file.
    Foreign,
    /// It begins as a SQLite database and does not read.
    Damaged,
    /// It is a 0.4 session of another model.
    Model,
}

/// The source stage's model check.
pub fn model_check(database: &[u8], wal: Option<&[u8]>, model_id: &str) -> Result<(), Refusal> {
    let db = Database::open(database, wal).map_err(|_| refusal(FORMAT, "The staged SQLite database is invalid."))?;
    let rows = db.rows("meta").map_err(|_| refusal(FORMAT, "The legacy database has no readable model metadata."))?;
    if rows.iter().any(|row| {
        matches!(row.values.as_slice(), [Value::Text(key), Value::Text(value)] if key == "model" && value == model_id)
    }) {
        return Ok(());
    }
    Err(refusal(FORMAT, "The legacy session model does not match the loaded model."))
}

/// What the staged bytes are that [`model_check`] refused.
pub fn unlike(database: &[u8], wal: Option<&[u8]>) -> Unlike {
    if !database.starts_with(SQLITE) {
        return Unlike::Foreign;
    }
    let read = || {
        let db = Database::open(database, wal)?;
        if !db.tables()?.iter().any(|table| table.name == "meta") {
            return Ok(false);
        }
        let named = |value: &Value| matches!(value, Value::Text(key) if key == "model");
        Ok(db.rows("meta")?.iter().any(|row| row.values.first().is_some_and(named)))
    };
    match read() {
        Ok(true) => Unlike::Model,
        Ok(false) => Unlike::Foreign,
        Err::<_, SqliteError>(_) => Unlike::Damaged,
    }
}

/// The converter pin (FP.29, LP6-13), computed by `build.rs` over the crate's sources, the files they embed and the
/// sources of the path dependencies that compute the conversion.
pub fn producer_sha256() -> String {
    env!("C600_PRODUCER_SHA256").to_owned()
}

/// FP.24's `created_utc`: the time since 1970 in UTC, or none beyond the year 9999.
pub fn created_utc(since_epoch: Duration) -> Option<String> {
    let seconds = since_epoch.as_secs();
    if seconds >= 253_402_300_800 {
        return None; // 10000-01-01, beyond the four-digit UTC year.
    }
    let leap = |year: u64| year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days_in_year = |year| 365 + u64::from(leap(year));
    let mut days = seconds / 86_400;
    let mut year = 1970;
    while days >= days_in_year(year) {
        days -= days_in_year(year);
        year += 1;
    }
    let mut month = 1;
    for length in [31, 28 + u64::from(leap(year)), 31, 30, 31, 30, 31, 31, 30, 31, 30, 31] {
        if days < length {
            break;
        }
        days -= length;
        month += 1;
    }
    let (day, hour, minute, second) = (days + 1, seconds / 3600 % 24, seconds / 60 % 60, seconds % 60);
    let nanos = since_epoch.subsec_nanos();
    Some(format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{nanos:09}Z"))
}

/// The name of the generation that publishes the package `sha256`, made at `created_utc`.
pub fn generation_id(created_utc: &str, sha256: &str) -> String {
    format!("import-{}-{}", created_utc.replace(['-', ':', '.'], ""), &sha256[..12])
}

fn read_staged(path: &Path) -> Result<Vec<u8>, Refusal> {
    fs::read(path).map_err(|_| refusal(SOURCE_UNVERIFIED, "A staged input could not be read."))
}

/// A package that was built and not yet read back.
pub struct Built {
    pub bytes: Vec<u8>,
    /// The labels of the live head, as the package holds them.
    pub head_labels: Vec<u8>,
    /// [`crate::convert::Converted::head_events`], `head_turns` and `unmapped`.
    pub head_events: usize,
    pub head_turns: usize,
    pub unmapped: Vec<String>,
    /// The orbits that the head protects.
    pub protected: Vec<i64>,
    /// The digest of the database image that was converted: the source's contents, whatever the package was made for.
    pub source_sha256: String,
}

/// Converts the staged copy and builds its package. `report` gets the stage and every outcome, also of a refusal.
pub fn build_package(
    staged: &Staged,
    replay: &dyn Replay,
    created_utc: &str,
    report: &mut Report,
) -> Result<Built, Refusal> {
    let database = read_staged(&staged.database)?;
    let wal = staged.wal.as_deref().map(read_staged).transpose()?;
    let logs = staged
        .logs
        .iter()
        .map(|log| {
            let name = log
                .name
                .to_str()
                .ok_or_else(|| refusal(SOURCE_UNVERIFIED, "A selected log basename is not valid UTF-8."))?;
            Ok((name, read_staged(&log.path)?))
        })
        .collect::<Result<Vec<_>, Refusal>>()?;
    let logs: Vec<_> = logs.iter().map(|(name, bytes)| (*name, bytes.as_slice())).collect();

    report.stage = Stage::Conversion;
    let raw_copy = Database::open(&database, wal.as_deref())
        .map_err(|_| refusal(FORMAT, "The staged SQLite database is invalid."))?
        .image();
    let source_sha256 = producer_sha256();
    let producer = Producer { name: "c600-import", version: env!("CARGO_PKG_VERSION"), source_sha256: &source_sha256 };
    let (converted, outcomes) = convert_reporting(
        &database,
        wal.as_deref(),
        Some(&raw_copy),
        &logs,
        report.options,
        producer,
        created_utc,
        replay,
    );
    report.outcomes = outcomes;
    let converted = converted.map_err(|error| refusal(error.code, "The staged session could not be converted."))?;

    report.stage = Stage::Package;
    let (bytes, head_labels, protected) = converted.with_content(|content| {
        let session = content.named_records.iter().find(|(name, _)| *name == SESSION).map(|(_, sha)| *sha);
        let mut read = |sha: &str| {
            let record = content.records.iter().find(|record| sha256_hex(record) == sha).ok_or_else(bad)?;
            read_canonical(record).map_err(PublishError::Refused)
        };
        let protected = session.ok_or_else(bad).and_then(&mut read).and_then(|session| {
            let preferences = follow(session.get("preferences"), &mut read)?;
            protected_by(&preferences, &mut read)
        });
        (package::write(content), content.head_labels.to_vec(), protected)
    });
    let bytes = bytes.map_err(|error| refusal(error.code, "The migration package could not be built."))?;
    let protected = protected.map_err(|_| refusal(FORMAT, "The protected orbits could not be read back."))?;
    Ok(Built {
        bytes,
        head_labels,
        head_events: converted.head_events,
        head_turns: converted.head_turns,
        unmapped: converted.unmapped.clone(),
        protected,
        source_sha256: sha256_hex(&raw_copy),
    })
}

/// Where a published session came from, as its FP.28 generation records it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    pub generation: String,
    pub package_sha256: String,
    /// [`Built::source_sha256`] of the import.
    pub source_sha256: String,
    /// The digest of the imported head's labels.
    pub head: String,
}

fn bad() -> PublishError {
    PublishError::Refused(c600_session::persist::Refusal::new(FORMAT))
}

/// The origin of the active generation; `None` where nothing was published, or something other than a 0.4 session.
pub fn origin<D: Disk>(publisher: &mut Publisher<D>) -> Result<Option<Origin>, PublishError> {
    let Some(meta) = publisher.active()? else { return Ok(None) };
    let text = |value: &Json, name: &str| value.get(name).and_then(Json::as_text).map(str::to_owned);
    let head = record_of(publisher, meta.get("next"))?;
    let validation = record_of(publisher, meta.get("validation").and_then(|reference| reference.get("content")))?;
    if text(&validation, "format").as_deref() != Some("c600-migration") {
        return Ok(None);
    }
    let payload = validation.get("payload").ok_or_else(bad)?;
    let package = payload.get("source").and_then(|source| source.get("bytes")).and_then(sha_of).ok_or_else(bad)?;
    let Some(Json::List(inputs)) = payload.get("inputs") else { return Err(bad()) };
    let conversion = record_of(publisher, inputs.first())?;
    let source = conversion.get("payload").and_then(|payload| payload.get("source")).ok_or_else(bad)?;
    let labels = head.get("payload").and_then(|payload| payload.get("state")).and_then(|state| state.get("digest"));
    Ok(Some(Origin {
        generation: text(&meta, "id").ok_or_else(bad)?,
        package_sha256: package.to_owned(),
        source_sha256: source.get("bytes").and_then(sha_of).ok_or_else(bad)?.to_owned(),
        head: labels.and_then(sha_of).ok_or_else(bad)?.to_owned(),
    }))
}

fn record_of<D: Disk>(publisher: &mut Publisher<D>, digest: Option<&Json>) -> Result<Json, PublishError> {
    let bytes = publisher.object(digest.and_then(sha_of).ok_or_else(bad)?)?;
    read_canonical(&bytes).map_err(PublishError::Refused)
}

/// The orbits that the imported head protects, from the generation's own records (FP.14).
pub fn imported_protection<D: Disk>(
    publisher: &mut Publisher<D>,
    head: &ImportedHead,
) -> Result<Vec<i64>, PublishError> {
    let mut read =
        |sha: &str| publisher.object(sha).and_then(|bytes| read_canonical(&bytes).map_err(PublishError::Refused));
    let payload = head.record.get("payload").ok_or_else(bad)?;
    let preferences = follow(payload.get("preferences"), &mut read)?;
    protected_by(&preferences, &mut read)
}

type Records<'a> = &'a mut dyn FnMut(&str) -> Result<Json, PublishError>;

/// The record that `reference` names.
fn follow(reference: Option<&Json>, read: Records) -> Result<Json, PublishError> {
    read(reference.and_then(|reference| reference.get("content")).and_then(sha_of).ok_or_else(bad)?)
}

/// The orbits of the protection set that a preferences record names.
fn protected_by(preferences: &Json, read: Records) -> Result<Vec<i64>, PublishError> {
    let protection = follow(preferences.get("payload").and_then(|payload| payload.get("protection")), read)?;
    let Some(Json::List(members)) = protection.get("payload").and_then(|payload| payload.get("members")) else {
        return Err(bad());
    };
    let orbit = |member: &Json| match (member.get("kind").and_then(Json::as_text), member.get("id")) {
        (Some("orbit"), Some(Json::Int(id))) => Ok(*id),
        _ => Err(bad()),
    };
    members.iter().map(orbit).collect()
}
