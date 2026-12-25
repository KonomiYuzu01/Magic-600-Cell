use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use c600_platform::legacy::{entry_metadata, EntryMetadata};
use c600_session::persist::codec::{read_canonical, Json};
use c600_session::persist::codes::FORMAT;

#[cfg(windows)]
#[allow(dead_code)]
mod common;

const DATABASE: &str = "session.sqlite3";
const LEGACY_LOCK: &str = "engine.lock";
#[cfg(not(windows))]
const SOURCE_UNVERIFIED: &str = "PS3:input.source_preservation_unverified";

type SourceEntries = BTreeMap<OsString, (Vec<u8>, EntryMetadata)>;

struct Run {
    raw: Vec<u8>,
    report: Json,
    summary: String,
    stderr: String,
}

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new(case: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let index = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("c600-lp6-i6-{}-{now}-{index}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let fixture = Self { root };
        fs::create_dir(fixture.source()).unwrap();
        fs::create_dir(fixture.temp()).unwrap();
        let database = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("fixtures/legacy/{case}.bin"));
        fs::copy(database, fixture.source().join(DATABASE)).unwrap();
        fs::write(fixture.source().join(LEGACY_LOCK), []).unwrap();
        fixture
    }

    fn source(&self) -> PathBuf {
        self.root.join("source")
    }

    fn destination(&self) -> PathBuf {
        self.root.join("destination")
    }

    fn temp(&self) -> PathBuf {
        self.root.join("staging-parent")
    }

    fn with_destination(&self, destination: &Path) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_c600-import"));
        command
            .current_dir(&self.root)
            .env("TEMP", self.temp())
            .env("TMP", self.temp())
            .env("TMPDIR", self.temp())
            .arg("--destination")
            .arg(destination)
            .arg("--assets")
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets"));
        command
    }

    fn without_source(&self) -> Command {
        self.with_destination(&self.destination())
    }

    fn command(&self) -> Command {
        let mut command = self.without_source();
        command.arg("--source").arg(self.source());
        command
    }

    fn assert_staging_is_gone(&self) {
        assert!(fs::read_dir(self.temp()).unwrap().next().is_none());
    }

    fn run(&self, name: &str, exit: i32, extra: &[&OsStr]) -> Run {
        let path = self.root.join(name);
        let output = self.command().arg("--report").arg(&path).args(extra).output().unwrap();
        assert_exit(&output, exit);
        let raw = fs::read(path).unwrap();
        let report = read_canonical(&raw).unwrap();
        Run {
            raw,
            report,
            summary: String::from_utf8(output.stdout).unwrap(),
            stderr: String::from_utf8(output.stderr).unwrap(),
        }
    }

    fn refuse(&self, name: &str, stage: &str, code: &str, extra: &[&OsStr]) -> Run {
        let before = self.source_state();
        let run = self.run(name, 1, extra);
        assert_refusal(&run, stage, code);
        assert_eq!(self.source_state(), before);
        self.assert_staging_is_gone();
        run
    }

    fn source_state(&self) -> (EntryMetadata, SourceEntries) {
        let folder = self.source();
        let entries = fs::read_dir(&folder)
            .unwrap()
            .map(|entry| {
                let entry = entry.unwrap();
                let path = entry.path();
                (entry.file_name(), (fs::read(&path).unwrap(), entry_metadata(&path).unwrap()))
            })
            .collect();
        (entry_metadata(&folder).unwrap(), entries)
    }
}

fn assert_refusal(run: &Run, stage: &str, code: &str) {
    assert_eq!(run.report.get("result"), Some(&Json::text("refused")));
    assert_eq!(run.report.get("stage"), Some(&Json::text(stage)));
    assert_eq!(run.report.get("code"), Some(&Json::text(code)));
    assert_eq!(run.report.get("generation_id"), Some(&Json::Null));
    assert!(!run.summary.lines().any(|line| line.starts_with("Generation ")));
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).unwrap();
    }
}

fn assert_exit(output: &Output, code: i32) {
    assert_eq!(
        output.status.code(),
        Some(code),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}

fn assert_usage_error(output: &Output) -> &str {
    assert_exit(output, 2);
    assert!(output.stdout.is_empty());
    let stderr = std::str::from_utf8(&output.stderr).unwrap();
    assert!(stderr.contains("Import refused at the arguments stage."));
    assert!(stderr.contains(FORMAT));
    assert!(stderr.contains("Usage"));
    stderr
}

#[test]
fn x7_usage_errors_exit_2_and_create_nothing() {
    let fixture = Fixture::new("fresh");
    let report = fixture.root.join("report.json");
    let existing = fixture.root.join("existing.json");
    fs::write(&existing, b"existing report").unwrap();
    let before = fixture.source_state();

    let mut unknown = fixture.command();
    unknown.arg("--unknown").arg("--report").arg(&report);
    let mut missing = fixture.without_source();
    missing.arg("--report").arg(&report);
    let mut repeated = fixture.command();
    repeated.arg("--source").arg(fixture.source()).arg("--report").arg(&report);
    let mut missing_value = fixture.command();
    missing_value.arg("--log").arg("--report").arg(&report);
    let mut existing_report = fixture.command();
    existing_report.arg("--report").arg(&existing);
    let mut repeated_report = fixture.command();
    repeated_report.arg("--report").arg(&report).arg("--report").arg(&report);
    let mut repeated_no_raw = fixture.command();
    repeated_no_raw.args(["--no-raw-copy", "--no-raw-copy"]).arg("--report").arg(&report);
    let mut trailing_log = fixture.command();
    trailing_log.arg("--report").arg(&report).arg("--log");

    for mut command in
        [unknown, missing, repeated, missing_value, existing_report, repeated_report, repeated_no_raw, trailing_log]
    {
        let output = command.output().unwrap();
        assert_usage_error(&output);
        assert!(!fixture.destination().exists());
        assert!(!report.exists());
        assert_eq!(fixture.source_state(), before);
        fixture.assert_staging_is_gone();
    }
    assert_eq!(fs::read(existing).unwrap(), b"existing report");
}

#[test]
fn x2_output_paths_inside_the_source_are_usage_errors() {
    let fixture = Fixture::new("fresh");
    let before = fixture.source_state();
    let outside_report = fixture.root.join("refused.json");
    let inside = fixture
        .with_destination(Path::new("source/inside"))
        .args(["--source", "source", "--report"])
        .arg(&outside_report)
        .output()
        .unwrap();
    assert!(assert_usage_error(&inside).contains("destination must be outside the legacy session folder"));
    assert_eq!(fixture.source_state(), before);
    let report_inside = fixture.command().args(["--report", "source/inside.json"]).output().unwrap();
    assert!(assert_usage_error(&report_inside).contains("report file must be outside the legacy session folder"));
    assert_eq!(fixture.source_state(), before);
    // The missing `nx` once hid the `..` that leads back into the source (W3F read).
    let through_parent = fixture
        .with_destination(Path::new("nx/../source/inside"))
        .args(["--source", "source", "--report"])
        .arg(&outside_report)
        .output()
        .unwrap();
    assert!(assert_usage_error(&through_parent).contains("must not contain a parent-folder component"));
    assert!(!fixture.root.join("nx").exists());
    assert!(!fixture.root.join("source/inside").exists());
    assert_eq!(fixture.source_state(), before);
    assert!(!outside_report.exists());
    assert!(!fixture.destination().exists());
    fixture.assert_staging_is_gone();
}

/// LP6-02: a legacy session folder named `objects` with its parent as the destination would receive the store's
/// digest-named objects; so would one that is the store's pointer, lock or journal entry. Each is refused before any
/// stage, with the legacy folder unchanged.
#[test]
fn x2_a_destination_whose_store_entries_are_the_source_is_a_usage_error() {
    for entry in ["objects", "active", "lock", "journal"] {
        let fixture = Fixture::new("fresh");
        let source = fixture.root.join(entry);
        fs::rename(fixture.source(), &source).unwrap();
        let entries = |folder: &Path| {
            let mut names: Vec<_> = fs::read_dir(folder).unwrap().map(|e| e.unwrap().file_name()).collect();
            names.sort();
            (names, fs::read(folder.join(DATABASE)).unwrap())
        };
        let before = (entry_metadata(&source).unwrap(), entries(&source));
        let report = fixture.root.join("refused.json");
        let output = fixture
            .with_destination(&fixture.root)
            .arg("--source")
            .arg(&source)
            .arg("--report")
            .arg(&report)
            .output()
            .unwrap();
        assert!(
            assert_usage_error(&output).contains("store's own files and folders must be outside the legacy session"),
            "{entry}"
        );
        assert_eq!((entry_metadata(&source).unwrap(), entries(&source)), before, "{entry}");
        assert!(!report.exists());
        fixture.assert_staging_is_gone();
        fs::rename(&source, fixture.source()).unwrap();
    }
    // A legacy folder inside the destination store's objects folder is refused too.
    let fixture = Fixture::new("fresh");
    fs::create_dir(fixture.destination()).unwrap();
    fs::create_dir(fixture.destination().join("objects")).unwrap();
    let source = fixture.destination().join("objects/legacy");
    fs::rename(fixture.source(), &source).unwrap();
    let output = fixture.with_destination(&fixture.destination()).arg("--source").arg(&source).output().unwrap();
    assert!(assert_usage_error(&output).contains("store's own files and folders must be outside the legacy session"));
    assert_eq!(fs::read_dir(fixture.destination()).unwrap().count(), 1);
    fs::rename(&source, fixture.source()).unwrap();

    // A legacy folder beside the store's entries, inside an existing destination, is no usage error.
    let fixture = Fixture::new("fresh");
    fs::create_dir_all(fixture.destination().join("objects")).unwrap();
    let source = fixture.destination().join("legacy");
    fs::rename(fixture.source(), &source).unwrap();
    let output =
        fixture.with_destination(Path::new("destination")).args(["--source", "destination/legacy"]).output().unwrap();
    assert_ne!(output.status.code(), Some(2), "{}", String::from_utf8_lossy(&output.stderr));
    fs::rename(&source, fixture.source()).unwrap();
}

#[test]
fn x3_missing_report_parent_is_a_usage_error() {
    let fixture = Fixture::new("fresh");
    let before = fixture.source_state();
    let output = fixture.command().args(["--report", "missing/report.json"]).output().unwrap();
    let stderr = assert_usage_error(&output);
    assert!(stderr.contains("parent directory must exist"));
    assert!(stderr.contains("Exit 4"));
    assert!(!fixture.root.join("missing").exists());
    assert!(!fixture.destination().exists());
    assert_eq!(fixture.source_state(), before);
    fixture.assert_staging_is_gone();
}

#[cfg(not(windows))]
#[test]
fn x1_no_watch_refuses_in_the_real_binary() {
    let fixture = Fixture::new("fresh");
    let first = fixture.refuse("first.json", "watch", SOURCE_UNVERIFIED, &[]);
    let second = fixture.refuse("second.json", "watch", SOURCE_UNVERIFIED, &[]);
    assert!(first.summary.contains("Conversion did not run."));
    assert!(first.stderr.is_empty());
    assert_eq!(first.raw, second.raw);
    assert!(!fixture.destination().exists());
}

#[cfg(any(unix, windows))]
#[test]
fn x4_output_paths_refuse_live_and_dangling_link_components() {
    #[cfg(unix)]
    use std::os::unix::fs::symlink as directory_link;
    #[cfg(windows)]
    use std::os::windows::fs::symlink_dir as directory_link;

    let fixture = Fixture::new("fresh");
    let before = fixture.source_state();
    let dangling = fixture.root.join("dangling");
    let missing_target = fixture.source().join("missing");
    if let Err(error) = directory_link(&missing_target, &dangling) {
        if error.raw_os_error() == Some(1314) {
            eprintln!("Skipping the link fixture because Windows did not grant symlink creation (1314).");
            return;
        }
        panic!("could not create dangling link: {error}");
    }
    let outside = fixture.root.join("outside");
    fs::create_dir(&outside).unwrap();
    let live = fixture.root.join("live");
    directory_link(&outside, &live).unwrap();
    for path in [dangling.clone(), dangling.join(""), dangling.join("new"), live.join("new")] {
        let output = fixture.with_destination(&path).arg("--source").arg(fixture.source()).output().unwrap();
        assert!(assert_usage_error(&output).contains("link or reparse point"));
        assert_eq!(fixture.source_state(), before);
        let output = fixture.command().arg("--report").arg(&path).output().unwrap();
        assert!(assert_usage_error(&output).contains("link or reparse point"));
        assert_eq!(fixture.source_state(), before);
    }
    assert!(!missing_target.exists());
    assert!(!outside.join("new").exists());
    assert!(!fixture.destination().exists());
    fixture.assert_staging_is_gone();
}

#[cfg(windows)]
mod with_watch {
    use super::*;

    use c600_digest::sha256_hex;
    use c600_migrate::convert::convert;
    use c600_migrate::package::{Options, Producer};
    use c600_migrate::sqlite::Database;
    use c600_migrate::zip;
    use c600_session::code;
    use c600_session::disk::{Disk, FsDisk, LOCK};
    use c600_session::persist::codec::{canonical, nat};
    use c600_session::persist::migrate::Publisher;

    use common::{get, list, model, set, text};

    const LEGACY_LOCKED: &str = "PS3:busy.legacy_session_locked";

    impl Fixture {
        fn publisher(&self) -> Publisher<FsDisk> {
            let mut disk = FsDisk::new(&self.destination()).unwrap();
            disk.lock().unwrap();
            Publisher::new(disk)
        }
    }

    #[test]
    fn i6_linear_session_is_published_and_every_outcome_is_reported() {
        let fixture = Fixture::new("linear");
        let before = fixture.source_state();
        let run = fixture.run("report.json", 0, &[]);
        assert_eq!(text(&run.report, "result"), "published");
        assert_eq!(text(&run.report, "stage"), "publication");

        let database = &before.1[OsStr::new(DATABASE)].0;
        let raw_copy = Database::open(database, None).unwrap().image();
        let producer_sha256 = sha256_hex(b"test producer");
        let expected = convert(
            database,
            None,
            Some(&raw_copy),
            &[],
            Options { raw_copy: true, include_logs: false },
            Producer { name: "test", version: "1", source_sha256: &producer_sha256 },
            "2026-11-30T00:00:00Z",
            model(),
        )
        .unwrap();
        let outcomes = list(get(&run.report, "outcomes"));
        assert_eq!(outcomes.len(), expected.outcomes.len());
        for (outcome, expected) in outcomes.iter().zip(&expected.outcomes) {
            assert_eq!(text(outcome, "item"), expected.item);
            assert_eq!(text(outcome, "status"), expected.status);
            assert_eq!(text(outcome, "reason"), expected.reason);
        }
        let expected_lines: Vec<_> = expected
            .outcomes
            .iter()
            .map(|outcome| format!("{} ({}). {}", outcome.item.escape_debug(), outcome.status, outcome.reason))
            .collect();
        assert_eq!(run.summary.lines().skip(2).collect::<Vec<_>>(), expected_lines);

        let source_files = list(get(&run.report, "source_files"));
        assert_eq!(source_files.len(), before.1.len());
        for file in source_files {
            let (bytes, _) = &before.1[OsStr::new(text(file, "name"))];
            assert_eq!(text(file, "sha256"), sha256_hex(bytes));
            assert_eq!(nat(get(file, "size")).unwrap(), bytes.len() as u128);
        }
        let mut publisher = fixture.publisher();
        let active = publisher.active().unwrap().unwrap();
        let id = text(&run.report, "generation_id");
        assert_eq!(text(&active, "id"), id);
        let package = get(&run.report, "package");
        let sha256 = text(package, "sha256");
        let archive = publisher.object(sha256).unwrap();
        assert_eq!(nat(get(package, "size")).unwrap(), archive.len() as u128);
        let members = zip::read(&archive).unwrap();
        let manifest = read_canonical(members[0].1).unwrap();
        let compact = text(&manifest, "created_utc").replace(['-', ':', '.'], "");
        assert_eq!(id, format!("import-{compact}-{}", &sha256[..12]));
        assert!(members.contains(&("raw/session.sqlite3", raw_copy.as_slice())));
        assert!(members.iter().all(|(name, _)| !name.starts_with("logs/")));

        assert_eq!(fixture.source_state(), before);
        fixture.assert_staging_is_gone();
    }

    #[test]
    fn i6_model_mismatch_is_refused_and_nothing_is_published() {
        let fixture = Fixture::new("model-mismatch");
        let run = fixture.refuse("report.json", "source", FORMAT, &[]);
        assert!(text(&run.report, "reason").contains("model does not match"));
        assert!(list(get(&run.report, "outcomes")).is_empty());
        assert!(run.summary.contains("Conversion did not run."));
        assert!(!fixture.destination().exists());
        fixture.assert_staging_is_gone();
    }

    #[test]
    fn i6_unknown_preference_needs_the_raw_copy() {
        let fixture = Fixture::new("unknown-preference");
        let refused = fixture.refuse("refused.json", "conversion", FORMAT, &[OsStr::new("--no-raw-copy")]);
        assert_eq!(get(get(&refused.report, "options"), "raw_copy"), &Json::Bool(false));
        assert_refused_target(&refused, "preferences:future_panel");
        assert!(!fixture.destination().exists());
        fixture.assert_staging_is_gone();

        let published = fixture.run("published.json", 0, &[]);
        assert_eq!(get(get(&published.report, "options"), "raw_copy"), &Json::Bool(true));
        assert!(list(get(&published.report, "outcomes")).iter().any(|outcome| {
            text(outcome, "item") == "preferences:future_panel" && text(outcome, "status") == "recorded"
        }));
    }

    #[test]
    fn i6_invalid_protection_stops_the_import() {
        let fixture = Fixture::new("invalid-protection");
        let run = fixture.refuse("report.json", "conversion", FORMAT, &[]);
        assert_refused_target(&run, "protection");
        assert!(!fixture.destination().exists());
        fixture.assert_staging_is_gone();
    }

    fn assert_refused_target(run: &Run, item: &str) {
        let refused: Vec<_> =
            list(get(&run.report, "outcomes")).iter().filter(|outcome| text(outcome, "status") == "refused").collect();
        assert_eq!(refused.len(), 1);
        assert_eq!(text(refused[0], "item"), item);
        assert!(run.summary.lines().any(|line| line == format!("{item} (refused). {}", text(refused[0], "reason"))));
    }

    #[test]
    fn x7_report_json_is_deterministic_across_two_imports() {
        let fixture = Fixture::new("fresh");
        let first = fixture.run("first.json", 0, &[]);
        let second = fixture.run("second.json", 0, &[]);
        let id = text(&second.report, "generation_id");
        assert_ne!(text(&first.report, "generation_id"), id);
        let mut publisher = fixture.publisher();
        let active = publisher.active().unwrap().unwrap();
        assert_eq!(text(&active, "id"), id);
        assert_ne!(get(&active, "previous"), &Json::Null);
        assert_eq!(normalized_report(first, &mut publisher), normalized_report(second, &mut publisher));
        fixture.assert_staging_is_gone();
    }

    fn normalized_report(mut run: Run, publisher: &mut Publisher<FsDisk>) -> Vec<u8> {
        let archive = publisher.object(text(get(&run.report, "package"), "sha256")).unwrap();
        let mut members = zip::read(&archive).unwrap();
        let mut manifest = read_canonical(members[0].1).unwrap();
        assert_eq!(members[0].0, "manifest.json");
        set(&mut manifest, "created_utc", Json::text("2026-11-30T00:00:00.000000000Z"));
        let manifest = canonical(&manifest);
        members[0].1 = &manifest;
        let digest = sha256_hex(&zip::write(&members).unwrap());

        // The timestamp changes the package digest. Compare the digest of the timestamp-normalized bytes.
        let mut package = get(&run.report, "package").clone();
        set(&mut package, "sha256", Json::Text(digest));
        set(&mut run.report, "package", package);
        set(&mut run.report, "generation_id", Json::Null);
        canonical(&run.report)
    }

    #[test]
    fn i6_a_held_destination_lock_refuses_before_publication() {
        let fixture = Fixture::new("fresh");
        let mut held = fixture.publisher();
        fixture.refuse("report.json", "lock", code::SESSION_LOCKED, &[]);
        assert_eq!(held.active().unwrap(), None);
        assert!(fs::read_dir(fixture.destination().join("objects")).unwrap().next().is_none());
        fixture.assert_staging_is_gone();
    }

    #[test]
    fn i6_a_destination_in_which_a_session_is_being_made_is_refused_and_unchanged() {
        for mark in ["unfinished", "creating"] {
            let fixture = Fixture::new("fresh");
            fs::create_dir(fixture.destination()).unwrap();
            fs::write(fixture.destination().join(mark), b"").unwrap();
            fixture.refuse("report.json", "lock", FORMAT, &[]);
            let names = fs::read_dir(fixture.destination()).unwrap().map(|entry| entry.unwrap().file_name());
            assert_eq!(names.collect::<Vec<_>>(), [mark]);
        }
    }

    /// P8-58: what is imported is a solve's, so the store is admitted where a solve is.
    #[test]
    fn i6_a_destination_with_research_above_it_or_in_it_is_refused_and_unchanged() {
        for marked in ["", "destination", "destination/objects/theirs"] {
            let fixture = Fixture::new("fresh");
            let research = fixture.root.join(marked).join("research");
            fs::create_dir_all(&research).unwrap();
            fs::write(research.join("session"), b"research-0").unwrap();
            fixture.refuse("report.json", "lock", "LG3:capability.grant_mismatch", &[]);
            assert!(!fixture.destination().join("lock").exists() && !fixture.destination().join("active").exists());
            assert_eq!(fixture.destination().exists(), !marked.is_empty());
        }
    }

    /// P8-55, once and no more: the list of imports is the store's own.
    #[test]
    fn i6_a_destination_whose_list_of_imports_is_a_link_is_refused() {
        let fixture = Fixture::new("fresh");
        let (active, elsewhere) = (fixture.destination().join("active"), fixture.root.join("elsewhere"));
        fs::create_dir(fixture.destination()).unwrap();
        fs::create_dir(&elsewhere).unwrap();
        // A link to a folder needs no right on Windows that a link to a file needs.
        #[cfg(windows)]
        assert!(Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .args([&active, &elsewhere])
            .output()
            .unwrap()
            .status
            .success());
        #[cfg(not(windows))]
        std::os::unix::fs::symlink(&elsewhere, &active).unwrap();
        let output = fixture.command().output().unwrap();
        assert_exit(&output, 2);
        assert!(std::str::from_utf8(&output.stderr).unwrap().contains("must not traverse a link"));
        assert_eq!(fs::read_dir(fixture.destination()).unwrap().count(), 1);
        assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0);
    }

    #[test]
    fn x7_a_held_legacy_lock_refuses_before_publication() {
        let fixture = Fixture::new("fresh");
        let before = fixture.source_state();
        let existing = fs::File::options().read(true).write(true).open(fixture.source().join(LEGACY_LOCK)).unwrap();
        existing.try_lock().unwrap();
        let run = fixture.run("report.json", 1, &[]);
        drop(existing);
        assert_refusal(&run, "source", LEGACY_LOCKED);
        assert!(!fixture.destination().exists());
        assert_eq!(fixture.source_state(), before);
        fixture.assert_staging_is_gone();
    }

    #[test]
    fn i6_report_holds_no_machine_path() {
        let fixture = Fixture::new("fresh");
        let first = fixture.root.join("first.log");
        let second = fixture.root.join("second.log");
        fs::write(&first, b"first selected log").unwrap();
        fs::write(&second, b"second selected log").unwrap();
        let run = fixture.run(
            "report.json",
            0,
            &[
                OsStr::new("--log"),
                first.as_os_str(),
                OsStr::new("--log"),
                second.as_os_str(),
                OsStr::new("--no-raw-copy"),
            ],
        );
        let raw = std::str::from_utf8(&run.raw).unwrap();
        for path in [std::env::temp_dir(), PathBuf::from(std::env::var_os("USERPROFILE").unwrap())] {
            let path = path.to_str().unwrap();
            let encoded = canonical(&Json::text(path));
            let escaped = std::str::from_utf8(&encoded[1..encoded.len() - 2]).unwrap();
            assert!(!raw.contains(path) && !raw.contains(escaped));
            assert!(!run.summary.contains(path) && !run.summary.contains(escaped));
        }
        let raw_folded = raw.to_lowercase();
        let summary_folded = run.summary.to_lowercase();
        for variable in ["USERNAME", "COMPUTERNAME"] {
            if let Ok(value) = std::env::var(variable) {
                if value.chars().count() > 2 {
                    let value = value.to_lowercase();
                    assert!(!raw_folded.contains(&value) && !summary_folded.contains(&value), "{variable} leaked");
                }
            }
        }
        assert_eq!(get(get(&run.report, "options"), "include_logs"), &Json::Bool(true));
        let archive = fixture.publisher().object(text(get(&run.report, "package"), "sha256")).unwrap();
        let members = zip::read(&archive).unwrap();
        assert!(members.contains(&("logs/first.log", b"first selected log")));
        assert!(members.contains(&("logs/second.log", b"second selected log")));
        assert!(members.iter().all(|(name, _)| *name != "raw/session.sqlite3"));
    }

    #[test]
    fn x2_destination_storage_errors_report_the_operation_and_kind() {
        let fixture = Fixture::new("fresh");
        fs::write(fixture.destination(), b"destination is a file").unwrap();
        let kind = FsDisk::new(&fixture.destination()).err().unwrap().kind();
        let run = fixture.refuse("open.json", "lock", code::DISK_FULL, &[]);
        assert_eq!(text(&run.report, "reason"), format!("Opening the destination store failed ({kind:?})."));
        assert_eq!(fs::read(fixture.destination()).unwrap(), b"destination is a file");
        fs::remove_file(fixture.destination()).unwrap();

        let mut disk = FsDisk::new(&fixture.destination()).unwrap();
        fs::create_dir(fixture.destination().join(LOCK)).unwrap();
        let kind = disk.lock().unwrap_err().kind();
        let run = fixture.refuse("lock.json", "lock", code::DISK_FULL, &[]);
        assert_eq!(text(&run.report, "reason"), format!("Acquiring the destination session lock failed ({kind:?})."));
        assert!(!fixture.destination().join("active").exists());
    }

    #[test]
    fn x1_not_published_exits_1_and_reports_the_publication_io_failure() {
        let fixture = Fixture::new("fresh");
        let before = fixture.source_state();
        let active = fixture.destination().join("active");
        fs::create_dir_all(&active).unwrap();
        let kind = fs::read(&active).unwrap_err().kind();
        let run = fixture.run("not-published.json", 1, &[]);
        assert_eq!(text(&run.report, "result"), "not_published");
        assert_eq!(text(&run.report, "stage"), "publication");
        assert_eq!(text(&run.report, "code"), code::DISK_FULL);
        assert_eq!(get(&run.report, "generation_id"), &Json::Null);
        assert!(run.stderr.contains(&format!("Publishing the destination generation failed ({kind:?}).")));
        assert!(!run.summary.lines().any(|line| line.starts_with("Generation ")));
        assert!(active.is_dir());
        assert_eq!(fixture.source_state(), before);
        fixture.assert_staging_is_gone();
    }

    #[test]
    fn x3_publication_survives_report_creation_failure_and_exits_4() {
        let fixture = Fixture::new("fresh");
        let before = fixture.source_state();
        fs::create_dir(fixture.destination()).unwrap();
        // Publication creates the active pointer after parsing has accepted the still-absent path.
        let active = fixture.destination().join("active");
        let output = fixture.command().arg("--report").arg(&active).output().unwrap();
        assert_exit(&output, 4);
        assert!(std::str::from_utf8(&output.stderr)
            .unwrap()
            .contains("Writing the import report failed (AlreadyExists)."));
        assert!(std::str::from_utf8(&output.stdout).unwrap().starts_with("Import published.\n"));
        assert!(fixture.publisher().active().unwrap().is_some());
        assert_eq!(fixture.source_state(), before);
        fixture.assert_staging_is_gone();
    }
}
