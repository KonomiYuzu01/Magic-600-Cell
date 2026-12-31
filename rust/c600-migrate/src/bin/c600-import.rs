//! Command-line entry point for the path B importer.
//!
//! Exit codes are 0 for publication, 1 for refusal or confirmed non-publication, 2 for invalid arguments,
//! 3 for an unknown publication outcome, and 4 for publication with a failed report write.
//!
//! The report's code by stage (LP6-22): assets, `KN1:input.unknown_model`; watch,
//! `PS3:input.source_preservation_unverified`; source, that code, `PS3:busy.legacy_session_locked` and
//! `PS1:input.persistence_format`; conversion and package, the converter's and package writer's refusal codes; lock,
//! `KN4:busy.session_locked` for a held destination, `KN4:resource_limit.disk_full` for a destination storage
//! error, `LG3:capability.grant_mismatch` for one that is, holds or lies inside research, and
//! `PS1:input.persistence_format` for one that was not finished or in which a folder is a link; publication, the
//! validation and replay codes on a refusal, `KN4:resource_limit.disk_full` with result `not_published` (exit 1), and
//! `PS3:unknown_outcome.import_publication` with result `unknown` (exit 3). A usage error (exit 2) writes no report and prints `PS1:input.persistence_format`. A panic in the publication stage reports
//! `PS3:unknown_outcome.import_publication` (exit 3); one before it, a refusal with no code (exit 1); one while writing
//! the report, a failed report write (exit 4 after publication). The panic message itself is never printed.

#![forbid(unsafe_code)]

use std::env;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Write};
use std::panic::{self, AssertUnwindSafe};
use std::path::{self, Path, PathBuf};
use std::process::{self, ExitCode};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use c600_digest::{hex, sha256_hex, Sha256};
use c600_migrate::convert::convert_reporting;
use c600_migrate::package::{self, Options, Producer, Replay};
use c600_migrate::publish::{publish, reconcile, PublishError, UNKNOWN_OUTCOME};
use c600_migrate::replay::KernelReplay;
use c600_migrate::report::{ImportResult, PackageInfo, Report, Stage};
use c600_migrate::source::{self, Refusal, SourceRequest, Staged};
use c600_migrate::sqlite::{Database, Value};
use c600_platform::legacy::{directory_watch, entry_metadata, DirectoryWatch};
use c600_session::disk::{Disk, FsDisk, LOCK};
use c600_session::persist::{codes::FORMAT, migrate::Publisher};
use c600_session::{admission, code};

const SOURCE_UNVERIFIED: &str = "PS3:input.source_preservation_unverified";
const USAGE: &str = "Usage: c600-import --source <folder> --destination <folder> --assets <folder> \
                    [--no-raw-copy] [--log <file>]... [--report <new file>]\n\
                    Exit 4 means the import published but the requested report was not written.";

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
        let source_folder = fs::canonicalize(&source).ok();
        let destination_ancestor = existing_output_ancestor(&destination)?;
        if source_folder.as_ref().is_some_and(|source| destination_ancestor.starts_with(source)) {
            return Err("The destination must be outside the legacy session folder.");
        }
        if let Some(source) = &source_folder {
            store_outputs_outside(&destination, &destination_ancestor, source)?;
        }
        if let Some(path) = &report {
            let report_ancestor = existing_output_ancestor(path)?;
            if source_folder.as_ref().is_some_and(|source| report_ancestor.starts_with(source)) {
                return Err("The report file must be outside the legacy session folder.");
            }
            match fs::symlink_metadata(path) {
                Ok(_) => return Err("The report file already exists."),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(_) => return Err("The report path could not be checked."),
            }
            let parent = path.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."));
            if !parent.is_dir() {
                return Err("The report file's parent directory must exist.");
            }
        }
        let options = Options { raw_copy, include_logs: !logs.is_empty() };
        Ok(Self { source, destination, assets, report, logs, options })
    }
}

/// The entries the destination store writes in its folder: the objects folder, the active pointer, the session lock
/// and the journal of a session opened there later.
const STORE_ENTRIES: [&str; 4] = ["objects", "active", LOCK, "journal"];

/// LP6-02: checks the concrete places the store writes, not only the destination folder. An existing entry of the
/// store that is, or leads into, the legacy session folder would put publication files there (for example a legacy
/// folder named `objects` with its parent as the destination); so would one that is a link.
fn store_outputs_outside(destination: &Path, destination_ancestor: &Path, source: &Path) -> Result<(), &'static str> {
    for entry in STORE_ENTRIES {
        let output = existing_output_ancestor(&destination.join(entry))?;
        if output.starts_with(source) || (output != destination_ancestor && source.starts_with(&output)) {
            return Err("The destination store's own files and folders must be outside the legacy session folder.");
        }
    }
    Ok(())
}

/// Inspect ancestors before following any redirects, including a dangling final link.
fn existing_output_ancestor(path: &Path) -> Result<PathBuf, &'static str> {
    const UNCHECKED: &str = "An output path could not be checked.";
    // A `..` after a missing component would be resolved only when the folders are created, past this check. The path
    // as given is checked, before `path::absolute`, which resolves `..` lexically on Windows but keeps it elsewhere, so
    // every platform refuses it the same way.
    if path.components().any(|part| matches!(part, path::Component::ParentDir)) {
        return Err("Output paths must not contain a parent-folder component.");
    }
    let absolute = path::absolute(path).map_err(|_| UNCHECKED)?;
    let path: PathBuf = absolute.components().collect();
    let ancestors: Vec<_> = path.ancestors().collect();
    let mut existing = None;
    for ancestor in ancestors.into_iter().rev() {
        match entry_metadata(ancestor) {
            Ok(entry) if entry.link || entry.reparse_point() => {
                return Err("Output paths must not traverse a link or reparse point.");
            }
            Ok(_) => existing = Some(ancestor),
            Err(error) if matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => break,
            Err(_) => return Err(UNCHECKED),
        }
    }
    fs::canonicalize(existing.ok_or(UNCHECKED)?).map_err(|_| UNCHECKED)
}

fn refusal(code: &'static str, reason: &str) -> Refusal {
    Refusal { code, reason: reason.to_owned() }
}

fn storage_reason(operation: &str, error: &io::Error) -> String {
    format!("{operation} failed ({:?}).", error.kind())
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

/// The converter pin (FP.29, LP6-13), computed by `build.rs` over the crate's sources, the files they embed and the
/// sources of the path dependencies that compute the conversion.
fn producer_sha256() -> String {
    env!("C600_PRODUCER_SHA256").to_owned()
}

/// The identity rule `build.rs` applies to `(name, bytes)` in name order.
#[cfg(test)]
fn source_identity(sources: &[(&str, &[u8])]) -> String {
    let mut hash = Sha256::new();
    for &(name, bytes) in sources {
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
    converted
        .with_content(package::write)
        .map_err(|error| refusal(error.code, "The migration package could not be built."))
}

fn import(
    args: &Arguments,
    report: &mut Report,
    open_watch: impl FnOnce() -> Option<Box<dyn DirectoryWatch>>,
) -> Result<(), Refusal> {
    report.stage = Stage::Assets;
    let replay = KernelReplay::load(&args.assets)
        .map_err(|error| refusal(error.code, "The retained model assets could not be loaded."))?;

    report.stage = Stage::Watch;
    let mut watch = open_watch()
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
    // The destination is no new session: it is a store that takes one import after another, under its lock. What is new
    // in it is a generation, which `Publisher` writes under names of its own and publishes in one append to `active`
    // when all of it is durable. So it is not built beside its folder; but it is admitted where a solve is.
    let admitted = || {
        admission::solve(&args.destination).map_err(|error| {
            // The report names no path.
            let reason = match error.code {
                code::DISK_FULL => "The destination folder could not be read.",
                FORMAT => {
                    "The creation of a session in the destination folder was not finished, or a folder of it is a link."
                }
                _ => "The destination folder is, holds or lies inside a research session.",
            };
            refusal(error.code, reason)
        })
    };
    admitted()?;
    let mut disk = FsDisk::new(&args.destination)
        .map_err(|error| refusal(code::DISK_FULL, &storage_reason("Opening the destination store", &error)))?;
    disk.lock().map_err(|error| match error.kind() {
        io::ErrorKind::WouldBlock => {
            refusal(code::SESSION_LOCKED, "Another opener holds the destination session lock.")
        }
        _ => refusal(code::DISK_FULL, &storage_reason("Acquiring the destination session lock", &error)),
    })?;
    admitted()?;

    report.stage = Stage::Publication;
    let compact = created_utc.replace(['-', ':', '.'], "");
    let id = format!("import-{compact}-{}", &sha256[..12]);
    let mut publisher = Publisher::new(disk);
    let published = publish(&mut publisher, &id, &bytes, &replay).map(|_| ());
    report_publication(report, &id, published, || reconcile(&mut publisher, &id, &bytes));
    Ok(())
}

fn report_publication(
    report: &mut Report,
    id: &str,
    publication: Result<(), PublishError>,
    readback: impl FnOnce() -> Result<bool, PublishError>,
) {
    let published = match publication {
        Ok(()) => Ok(true),
        Err(PublishError::Refused(error)) => {
            report.code = Some(error.code);
            report.reason = Some("The package or destination failed validation for publication.".into());
            return;
        }
        Err(PublishError::NotPublished(error)) => {
            eprintln!("{}", storage_reason("Publishing the destination generation", &error));
            Ok(false)
        }
        Err(PublishError::UnknownOutcome) => readback(),
    };
    report.result = match published {
        Ok(true) => ImportResult::Published,
        Ok(false) => {
            // Both routes to a confirmed non-publication are destination storage failures (LP6-22).
            report.code = Some(code::DISK_FULL);
            report.reason = Some("The previous generation stays active. It is safe to retry the import.".into());
            ImportResult::NotPublished
        }
        Err(_) => {
            report.code = Some(UNKNOWN_OUTCOME);
            report.reason = Some("Wait until the session store opens cleanly before importing again.".into());
            ImportResult::Unknown
        }
    };
    if matches!(report.result, ImportResult::Published | ImportResult::Unknown) {
        report.generation_id = Some(id.to_owned());
    }
}

fn write_report(path: &Path, write: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<()> {
    let mut file = File::create_new(path)?;
    // A panic while writing is a failed write: the partial report is removed like any other (exit 4 after publication).
    let result = panic::catch_unwind(AssertUnwindSafe(|| write(&mut file)))
        .unwrap_or_else(|_| Err(io::Error::other("the report writer stopped on an internal error")));
    drop(file);
    if result.is_err() {
        if let Err(error) = fs::remove_file(path) {
            eprintln!("{}", storage_reason("Removing the partial report", &error));
        }
    }
    result
}

fn exit_code(result: ImportResult, report_written: bool) -> u8 {
    match result {
        ImportResult::Published if !report_written => 4,
        ImportResult::Published => 0,
        ImportResult::Refused | ImportResult::NotPublished => 1,
        ImportResult::Unknown => 3,
    }
}

/// Runs one import step and turns a panic into a report outcome (LP6-01 follow-up): a panic in the publication stage,
/// where a write or the switch may already have happened, is `PS3:unknown_outcome.import_publication` (exit 3); a
/// panic before it, when no publication write has been made, is a refusal with no code (exit 1). No registered code
/// names an internal error, so none is invented.
fn guarded(report: &mut Report, step: impl FnOnce(&mut Report) -> Result<(), Refusal>) -> Result<(), Refusal> {
    match panic::catch_unwind(AssertUnwindSafe(|| step(report))) {
        Ok(result) => result,
        Err(_) if report.stage >= Stage::Publication => {
            report.result = ImportResult::Unknown;
            report.code = Some(UNKNOWN_OUTCOME);
            report.reason = Some(
                "The importer stopped on an internal error during publication. Wait until the \
                                  session store opens cleanly before importing again."
                    .into(),
            );
            Ok(())
        }
        Err(_) => {
            report.result = ImportResult::Refused;
            report.code = None;
            report.reason = Some("The importer stopped on an internal error before publication.".into());
            Ok(())
        }
    }
}

fn run(args: Arguments, open_watch: impl FnOnce() -> Option<Box<dyn DirectoryWatch>>, stdout: &mut impl Write) -> u8 {
    let mut report = Report::new(args.options);
    if let Err(error) = guarded(&mut report, |report| import(&args, report, open_watch)) {
        report.code = Some(error.code);
        report.reason = Some(error.reason);
    }
    let mut report_written = true;
    if let Some(path) = args.report {
        if let Err(error) = write_report(&path, |file| file.write_all(&report.to_json())) {
            eprintln!("{}", storage_reason("Writing the import report", &error));
            report_written = false;
        }
    }
    // The outcome is already decided; a panic while printing the summary does not change it.
    let _ = panic::catch_unwind(AssertUnwindSafe(|| stdout.write_all(report.summary().as_bytes())));
    exit_code(report.result, report_written)
}

fn main() -> ExitCode {
    // A panic message can carry a path from an I/O error; print a fixed line instead (AGENTS.md: no private paths).
    panic::set_hook(Box::new(|_| eprintln!("The importer stopped on an internal error.")));
    match Arguments::parse(env::args_os().skip(1)) {
        Ok(args) => match panic::catch_unwind(AssertUnwindSafe(|| run(args, directory_watch, &mut io::stdout()))) {
            Ok(code) => ExitCode::from(code),
            // `run` guards the import, the report and the summary; whatever is left cannot say whether a generation
            // was published, so it is the unknown outcome.
            Err(_) => {
                eprintln!("{UNKNOWN_OUTCOME} Wait until the session store opens cleanly before importing again.");
                ExitCode::from(3)
            }
        },
        Err(reason) => {
            eprintln!("Import refused at the arguments stage.\n{FORMAT} {reason}\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use c600_platform::legacy::EntryMetadata;
    use c600_session::persist::codec::{read_canonical, Json};

    const OPTIONS: Options = Options { raw_copy: true, include_logs: false };

    /// LP6-13: the converter pin covers every module of the converter, the conversion tables they embed and the
    /// dependency sources, and a change to any one of them changes the producer identity.
    #[test]
    fn the_converter_pin_covers_every_converter_module_and_conversion_input() {
        let names: Vec<_> = env!("C600_PRODUCER_SOURCES").split(';').collect();
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut pending = vec![src.clone()];
        while let Some(dir) = pending.pop() {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    pending.push(path);
                    continue;
                }
                if path.extension().is_none_or(|extension| extension != "rs") {
                    continue;
                }
                let relative = path.strip_prefix(&src).unwrap().to_str().unwrap().replace('\\', "/");
                let name = format!("rust/c600-migrate/src/{relative}");
                assert!(names.contains(&name.as_str()), "{name} is outside the converter pin");
            }
        }
        for name in [
            "rust/c600-migrate/src/convert/workspace.rs",
            "rust/c600-migrate/build.rs",
            "rust/c600-migrate/Cargo.toml",
            "docs/progress/1.0/command-aliases.json",
            "docs/progress/1.0/command-table.json",
            "core.py",
            "session.py",
            "docs/architecture/1.0/language/format-packet/README.md",
            "rust/c600-kernel/src/engine.rs",
            "rust/c600-session/src/persist/codec.rs",
        ] {
            assert!(names.contains(&name), "{name} is outside the converter pin");
        }
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let sources: Vec<(&str, Vec<u8>)> =
            names.iter().map(|name| (*name, fs::read(repository.join(name)).unwrap())).collect();
        let borrowed: Vec<(&str, &[u8])> = sources.iter().map(|(name, bytes)| (*name, bytes.as_slice())).collect();
        let identity = source_identity(&borrowed);
        assert_eq!(producer_sha256(), identity, "the recorded identity is the identity of exactly these files");
        for index in 0..borrowed.len() {
            let mut changed = sources.clone();
            changed[index].1.push(b'\n');
            let changed: Vec<(&str, &[u8])> = changed.iter().map(|(name, bytes)| (*name, bytes.as_slice())).collect();
            assert_ne!(source_identity(&changed), identity, "{}", names[index]);
        }
    }

    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
            let index = NEXT.fetch_add(1, Ordering::Relaxed);
            let root = env::temp_dir().join(format!("c600-lp6-cli-{}-{now}-{index}", process::id()));
            fs::create_dir(&root).unwrap();
            Self(root)
        }

        fn make_source(&self) {
            let source = self.0.join("source");
            fs::create_dir(&source).unwrap();
            fs::write(source.join("session.sqlite3"), include_bytes!("../../fixtures/legacy/fresh.bin")).unwrap();
            fs::write(source.join("engine.lock"), []).unwrap();
        }

        fn args(&self, name: &str) -> Arguments {
            Arguments {
                source: self.0.join("source"),
                destination: self.0.join(name),
                assets: Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
                report: Some(self.0.join(format!("{name}.json"))),
                logs: Vec::new(),
                options: OPTIONS,
            }
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    fn source_state(source: &Path) -> (EntryMetadata, BTreeMap<OsString, (EntryMetadata, Vec<u8>)>) {
        let entries = fs::read_dir(source)
            .unwrap()
            .map(|entry| {
                let entry = entry.unwrap();
                let path = entry.path();
                (entry.file_name(), (entry_metadata(&path).unwrap(), fs::read(&path).unwrap()))
            })
            .collect();
        (entry_metadata(source).unwrap(), entries)
    }

    #[test]
    fn x1_no_watch_refuses_with_the_platform_watch_disabled() {
        if directory_watch().is_none() {
            return; // On this platform the integration test runs the real binary.
        }
        let scratch = Scratch::new();
        scratch.make_source();
        let args = scratch.args("no-watch");
        let source = args.source.clone();
        let before = source_state(&source);
        let destination = args.destination.clone();
        let path = args.report.clone().unwrap();
        let mut summary = Vec::new();
        assert_eq!(run(args, || None, &mut summary), 1);
        let report = read_canonical(&fs::read(path).unwrap()).unwrap();
        assert_eq!(report.get("result"), Some(&Json::text("refused")));
        assert_eq!(report.get("stage"), Some(&Json::text("watch")));
        assert_eq!(report.get("code"), Some(&Json::text(SOURCE_UNVERIFIED)));
        assert!(String::from_utf8(summary).unwrap().contains("Conversion did not run."));
        assert!(!destination.exists());
        assert_eq!(source_state(&source), before);
    }

    fn publication_report(
        publication: Result<(), PublishError>,
        readback: impl FnOnce() -> Result<bool, PublishError>,
    ) -> Report {
        let mut report = Report::new(OPTIONS);
        report.stage = Stage::Publication;
        report_publication(&mut report, "candidate", publication, readback);
        report
    }

    #[test]
    fn x1_publication_results_map_to_exit_codes_and_reconcile_only_when_unknown() {
        for (publication, readback, result, code, exit) in [
            (Ok(()), None, ImportResult::Published, None, 0),
            (
                Err(PublishError::Refused(c600_session::persist::Refusal::new(FORMAT))),
                None,
                ImportResult::Refused,
                Some(FORMAT),
                1,
            ),
            (
                Err(PublishError::NotPublished(io::ErrorKind::StorageFull.into())),
                None,
                ImportResult::NotPublished,
                Some(code::DISK_FULL),
                1,
            ),
            (Err(PublishError::UnknownOutcome), Some(Ok(true)), ImportResult::Published, None, 0),
            (Err(PublishError::UnknownOutcome), Some(Ok(false)), ImportResult::NotPublished, Some(code::DISK_FULL), 1),
            (
                Err(PublishError::UnknownOutcome),
                Some(Err(PublishError::UnknownOutcome)),
                ImportResult::Unknown,
                Some(UNKNOWN_OUTCOME),
                3,
            ),
        ] {
            let should_readback = readback.is_some();
            let mut readback_called = false;
            let report = publication_report(publication, || {
                readback_called = true;
                readback.expect("unexpected reconciliation")
            });
            assert_eq!(readback_called, should_readback);
            assert_eq!((report.result, report.code, exit_code(report.result, true)), (result, code, exit));
            let id = matches!(result, ImportResult::Published | ImportResult::Unknown).then_some("candidate");
            assert_eq!(report.generation_id.as_deref(), id);
            assert_eq!(report.summary().lines().any(|line| line == "Generation candidate."), id.is_some());
        }
    }

    #[test]
    fn x5_both_not_published_routes_report_alike() {
        let direct = publication_report(Err(PublishError::NotPublished(io::ErrorKind::StorageFull.into())), || {
            panic!("a definite non-publication does not require readback")
        });
        let readback = publication_report(Err(PublishError::UnknownOutcome), || Ok(false));
        assert_eq!(direct.to_json(), readback.to_json());
        assert_eq!(direct.summary(), readback.summary());
        assert_eq!(direct.code, Some(code::DISK_FULL));
        let reason = direct.reason.unwrap();
        assert!(reason.contains("previous generation stays active") && reason.contains("safe to retry"));
    }

    #[test]
    fn x5_a_refused_summary_omits_the_candidate_generation() {
        let mut report =
            publication_report(Err(PublishError::Refused(c600_session::persist::Refusal::new(FORMAT))), || {
                panic!("a refusal does not require readback")
            });
        report.generation_id = Some("candidate".into());
        assert!(!report.summary().contains("Generation candidate."));
    }

    /// LP6-22: unavailable model assets refuse at the assets stage with `KN1:input.unknown_model`, before the watch.
    #[test]
    fn x1_missing_assets_refuse_with_the_unknown_model_code() {
        let scratch = Scratch::new();
        scratch.make_source();
        let mut args = scratch.args("no-assets");
        args.assets = scratch.0.join("missing-assets");
        let path = args.report.clone().unwrap();
        let destination = args.destination.clone();
        let mut summary = Vec::new();
        assert_eq!(run(args, || panic!("the watch opened after the assets failed"), &mut summary), 1);
        let report = read_canonical(&fs::read(path).unwrap()).unwrap();
        assert_eq!(report.get("result"), Some(&Json::text("refused")));
        assert_eq!(report.get("stage"), Some(&Json::text("assets")));
        assert_eq!(report.get("code"), Some(&Json::text(c600_kernel::codes::UNKNOWN_MODEL)));
        assert_eq!(c600_kernel::codes::UNKNOWN_MODEL, "KN1:input.unknown_model");
        assert!(!destination.exists());
    }

    /// A panic in the publication stage is an unknown outcome (exit 3); one before it is a refusal (exit 1).
    #[test]
    fn x1_a_panic_maps_to_unknown_during_publication_and_refused_before() {
        for (stage, result, code, exit) in [
            (Stage::Source, ImportResult::Refused, None, 1),
            (Stage::Lock, ImportResult::Refused, None, 1),
            (Stage::Publication, ImportResult::Unknown, Some(UNKNOWN_OUTCOME), 3),
        ] {
            let mut report = Report::new(OPTIONS);
            let outcome = guarded(&mut report, |report| {
                report.stage = stage;
                panic!("injected panic at {stage:?}");
            });
            assert!(outcome.is_ok());
            assert_eq!((report.result, report.code, exit_code(report.result, true)), (result, code, exit));
            assert!(report.reason.unwrap().contains("internal error"));
        }
        let mut report = Report::new(OPTIONS);
        assert_eq!(guarded(&mut report, |_| Err(refusal(FORMAT, "kept"))).unwrap_err().reason, "kept");
    }

    /// A panic in a real stage of `run` (here the watch) is a refusal at that stage, with the report written and the
    /// source and destination untouched.
    #[test]
    fn x1_a_panic_before_publication_is_a_refusal_through_run() {
        let scratch = Scratch::new();
        scratch.make_source();
        let args = scratch.args("panic");
        let (source, destination, path) = (args.source.clone(), args.destination.clone(), args.report.clone().unwrap());
        let before = source_state(&source);
        let mut summary = Vec::new();
        assert_eq!(run(args, || panic!("injected watch panic"), &mut summary), 1);
        let report = read_canonical(&fs::read(path).unwrap()).unwrap();
        assert_eq!(report.get("result"), Some(&Json::text("refused")));
        assert_eq!(report.get("stage"), Some(&Json::text("watch")));
        assert_eq!(report.get("code"), Some(&Json::Null));
        assert!(String::from_utf8(summary).unwrap().contains("internal error before publication"));
        assert!(!destination.exists());
        assert_eq!(source_state(&source), before);
    }

    /// A panic while writing the report is a failed report write: the partial file is removed, so a published import
    /// exits 4 rather than unknown.
    #[test]
    fn x3_a_panic_while_writing_the_report_removes_it() {
        let scratch = Scratch::new();
        let path = scratch.0.join("panicking-report.json");
        let error = write_report(&path, |file| {
            file.write_all(b"partial report").unwrap();
            panic!("injected report panic");
        })
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::Other);
        assert!(!path.exists());
        assert_eq!(exit_code(ImportResult::Published, false), 4);
    }

    #[test]
    fn x3_partial_report_is_removed_after_a_write_failure() {
        let scratch = Scratch::new();
        let path = scratch.0.join("partial-report.json");
        let error = write_report(&path, |file| {
            file.write_all(b"partial report")?;
            Err(io::ErrorKind::WriteZero.into())
        })
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::WriteZero);
        assert!(!path.exists());
        assert_eq!(exit_code(ImportResult::Published, false), 4);
        assert_eq!(exit_code(ImportResult::Refused, false), 1);
        assert_eq!(exit_code(ImportResult::Unknown, false), 3);
    }
}
