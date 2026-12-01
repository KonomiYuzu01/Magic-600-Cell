//! Command-line entry point for the path B importer.

#![forbid(unsafe_code)]

use std::env;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{self, Path, PathBuf};
use std::process::{self, ExitCode};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use c600_digest::{hex, sha256_hex, Sha256};
use c600_migrate::convert::convert;
use c600_migrate::package::{self, Options, Producer, Replay};
use c600_migrate::publish::{publish, reconcile, PublishError, UNKNOWN_OUTCOME};
use c600_migrate::replay::KernelReplay;
use c600_migrate::report::{ImportResult, PackageInfo, Report, Stage};
use c600_migrate::source::{self, Refusal, SourceRequest, Staged};
use c600_migrate::sqlite::{Database, Value};
use c600_platform::legacy::directory_watch;
use c600_session::code;
use c600_session::disk::{Disk, FsDisk};
use c600_session::persist::{codes::FORMAT, migrate::Publisher};

const SOURCE_UNVERIFIED: &str = "PS3:input.source_preservation_unverified";
const USAGE: &str = "Usage: c600-import --source <folder> --destination <folder> --assets <folder> \
                    [--no-raw-copy] [--log <file>]... [--report <new file>]";

struct Arguments {
    source: PathBuf,
    destination: PathBuf,
    assets: PathBuf,
    report: Option<PathBuf>,
    logs: Vec<PathBuf>,
    options: Options,
}

impl Arguments {
    fn parse(mut args: impl Iterator<Item = OsString>) -> Result<Self, &'static str> {
        let (mut source, mut destination, mut assets, mut report) = (None, None, None, None);
        let mut logs = Vec::new();
        let mut raw_copy = true;
        while let Some(flag) = args.next() {
            let mut path = || {
                args.next()
                    .filter(|value| !value.is_empty() && !value.as_encoded_bytes().starts_with(b"--"))
                    .map(PathBuf::from)
                    .ok_or("An option is missing its path.")
            };
            let target = match flag.to_str() {
                Some("--source") => &mut source,
                Some("--destination") => &mut destination,
                Some("--assets") => &mut assets,
                Some("--report") => &mut report,
                Some("--log") => {
                    logs.push(path()?);
                    continue;
                }
                Some("--no-raw-copy") if raw_copy => {
                    raw_copy = false;
                    continue;
                }
                Some("--no-raw-copy") => return Err("An option was repeated."),
                _ => return Err("Unknown argument."),
            };
            if target.is_some() {
                return Err("An option was repeated.");
            }
            *target = Some(path()?);
        }
        let (Some(source), Some(destination), Some(assets)) = (source, destination, assets) else {
            return Err("The source, destination and assets options are required.");
        };
        if let Some(path) = &report {
            match fs::symlink_metadata(path) {
                Ok(_) => return Err("The report file already exists."),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(_) => return Err("The report path could not be checked."),
            }
            if inside_directory(path, &source) {
                return Err("The report file must be outside the legacy session folder.");
            }
        }
        let options = Options { raw_copy, include_logs: !logs.is_empty() };
        Ok(Self { source, destination, assets, report, logs, options })
    }
}

/// Check the physical location of an output even when its final components have yet to be created.
fn inside_directory(path: &Path, directory: &Path) -> bool {
    let (Ok(path), Ok(directory)) = (path::absolute(path), fs::canonicalize(directory)) else { return false };
    path.ancestors()
        .find_map(|ancestor| fs::canonicalize(ancestor).ok())
        .is_some_and(|ancestor| ancestor.starts_with(&directory))
}

fn refusal(code: &'static str, reason: &str) -> Refusal {
    Refusal { code, reason: reason.to_owned() }
}

/// The source stage cleans up its own failures. This guard owns the folder after a successful stage.
struct StagingFolder(PathBuf);

impl Drop for StagingFolder {
    fn drop(&mut self) {
        if fs::remove_dir_all(&self.0).is_err_and(|error| error.kind() != io::ErrorKind::NotFound) {
            eprintln!("The temporary staging folder could not be removed.");
        }
    }
}

fn model_check(database: &[u8], wal: Option<&[u8]>, model_id: &str) -> Result<(), Refusal> {
    let db = Database::open(database, wal).map_err(|_| refusal(FORMAT, "The staged SQLite database is invalid."))?;
    let rows = db.rows("meta").map_err(|_| refusal(FORMAT, "The legacy database has no readable model metadata."))?;
    if rows.iter().any(|row| {
        matches!(row.values.as_slice(), [Value::Text(key), Value::Text(value)] if key == "model" && value == model_id)
    }) {
        return Ok(());
    }
    Err(refusal(FORMAT, "The legacy session model does not match the loaded model."))
}

fn producer_sha256() -> String {
    const SOURCES: &[(&str, &[u8])] = &[
        ("src/bin/c600-import.rs", include_bytes!("c600-import.rs")),
        ("src/convert.rs", include_bytes!("../convert.rs")),
        ("src/lib.rs", include_bytes!("../lib.rs")),
        ("src/package.rs", include_bytes!("../package.rs")),
        ("src/publish.rs", include_bytes!("../publish.rs")),
        ("src/replay.rs", include_bytes!("../replay.rs")),
        ("src/report.rs", include_bytes!("../report.rs")),
        ("src/source.rs", include_bytes!("../source.rs")),
        ("src/sqlite.rs", include_bytes!("../sqlite.rs")),
        ("src/zip.rs", include_bytes!("../zip.rs")),
    ];
    let mut hash = Sha256::new();
    for &(name, bytes) in SOURCES {
        hash.update(&(name.len() as u64).to_be_bytes());
        hash.update(name.as_bytes());
        hash.update(&(bytes.len() as u64).to_be_bytes());
        hash.update(bytes);
    }
    hex(&hash.finish())
}

fn created_utc(since_epoch: Duration) -> Option<String> {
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

fn read_staged(path: &Path) -> Result<Vec<u8>, Refusal> {
    fs::read(path).map_err(|_| refusal(SOURCE_UNVERIFIED, "A staged input could not be read."))
}

fn build_package(
    staged: &Staged,
    replay: &KernelReplay,
    created_utc: &str,
    report: &mut Report,
) -> Result<Vec<u8>, Refusal> {
    let database = read_staged(&staged.database)?;
    let wal = staged.wal.as_deref().map(read_staged).transpose()?;
    let logs = staged
        .logs
        .iter()
        .map(|log| {
            let name =
                log.name.to_str().ok_or_else(|| refusal(FORMAT, "A selected log basename is not valid UTF-8."))?;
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
    let converted =
        convert(&database, wal.as_deref(), Some(&raw_copy), &logs, report.options, producer, created_utc, replay)
            .map_err(|error| refusal(error.code, "The staged session could not be converted."))?;

    report.stage = Stage::Package;
    let bytes = converted.with_content(package::write);
    report.outcomes = converted.outcomes;
    bytes.map_err(|error| refusal(error.code, "The migration package could not be built."))
}

fn import(args: &Arguments, report: &mut Report) -> Result<(), Refusal> {
    report.stage = Stage::Assets;
    let replay = KernelReplay::load(&args.assets)
        .map_err(|error| refusal(error.code, "The retained model assets could not be loaded."))?;

    report.stage = Stage::Watch;
    let mut watch = directory_watch()
        .ok_or_else(|| refusal(SOURCE_UNVERIFIED, "This system has no directory watch for the import yet."))?;

    report.stage = Stage::Source;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| refusal(SOURCE_UNVERIFIED, "The system clock could not name the staging folder."))?;
    let staging = env::temp_dir().join(format!("c600-import-{}-{}", process::id(), now.as_nanos()));
    let request = SourceRequest { folder: args.source.clone(), staging, logs: args.logs.clone() };
    let mut staged =
        source::stage(&request, &mut *watch, &mut (), &mut |db, wal| model_check(db, wal, replay.model_id()))?;
    let _staging = StagingFolder(staged.staging.clone());
    report.source_files = std::mem::take(&mut staged.source_files);

    let created_utc =
        created_utc(now).ok_or_else(|| refusal(FORMAT, "The system clock cannot supply a package timestamp."))?;
    let bytes = build_package(&staged, &replay, &created_utc, report)?;
    let sha256 = sha256_hex(&bytes);
    report.package = Some(PackageInfo { size: bytes.len(), sha256: sha256.clone() });

    report.stage = Stage::Lock;
    if inside_directory(&args.destination, &args.source) {
        return Err(refusal(SOURCE_UNVERIFIED, "The destination must be outside the legacy session folder."));
    }
    let mut disk = FsDisk::new(&args.destination)
        .map_err(|_| refusal(code::DISK_FULL, "The destination store could not be opened."))?;
    disk.lock().map_err(|error| match error.kind() {
        io::ErrorKind::WouldBlock => {
            refusal(code::SESSION_LOCKED, "Another opener holds the destination session lock.")
        }
        _ => refusal(code::DISK_FULL, "The destination session lock could not be opened."),
    })?;

    report.stage = Stage::Publication;
    let compact = created_utc.replace(['-', ':', '.'], "");
    let id = format!("import-{compact}-{}", &sha256[..12]);
    report.generation_id = Some(id.clone());
    let mut publisher = Publisher::new(disk);
    let published = match publish(&mut publisher, &id, &bytes, &replay) {
        Ok(_) => Ok(true),
        Err(PublishError::Refused(error)) => {
            return Err(refusal(error.code, "The package or destination failed validation for publication."));
        }
        Err(PublishError::NotPublished(_)) => {
            report.code = Some(code::DISK_FULL);
            Ok(false)
        }
        Err(PublishError::UnknownOutcome) => reconcile(&mut publisher, &id, &bytes),
    };
    report.result = match published {
        Ok(true) => ImportResult::Published,
        Ok(false) => {
            report.reason = Some("The active generation stayed the same. You can retry the import.".into());
            ImportResult::NotPublished
        }
        Err(_) => {
            report.code = Some(UNKNOWN_OUTCOME);
            report.reason = Some("Wait until the session store opens cleanly before importing again.".into());
            ImportResult::Unknown
        }
    };
    Ok(())
}

fn main() -> ExitCode {
    let args = match Arguments::parse(env::args_os().skip(1)) {
        Ok(args) => args,
        Err(reason) => {
            eprintln!("{reason}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let mut report = Report::new(args.options);
    if let Err(error) = import(&args, &mut report) {
        report.code = Some(error.code);
        report.reason = Some(error.reason);
    }
    if let Some(path) = args.report {
        if File::create_new(path).and_then(|mut file| file.write_all(&report.to_json())).is_err() {
            eprintln!("The import report could not be written.");
        }
    }
    let _ = io::stdout().write_all(report.summary().as_bytes());
    ExitCode::from(match report.result {
        ImportResult::Published => 0,
        ImportResult::Refused | ImportResult::NotPublished => 1,
        ImportResult::Unknown => 3,
    })
}
