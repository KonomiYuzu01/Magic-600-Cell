use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use c600_digest::sha256_hex;
use c600_migrate::convert::Outcome;
use c600_migrate::package::Options;
use c600_migrate::report::{ImportResult, Report, Stage};
use c600_migrate::source::SourceFile;
use c600_session::persist::codec::read_canonical;

#[cfg(windows)]
#[allow(dead_code)]
mod common;

const DATABASE: &str = "session.sqlite3";
const LEGACY_LOCK: &str = "engine.lock";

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

    fn without_source(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_c600-import"));
        command
            .current_dir(&self.root)
            .env("TEMP", self.temp())
            .env("TMP", self.temp())
            .env("TMPDIR", self.temp())
            .arg("--destination")
            .arg(self.destination())
            .arg("--assets")
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets"));
        command
    }

    fn command(&self) -> Command {
        let mut command = self.without_source();
        command.arg("--source").arg(self.source());
        command
    }

    fn assert_staging_is_gone(&self) {
        assert!(fs::read_dir(self.temp()).unwrap().next().is_none());
    }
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

#[test]
fn i6_usage_errors_exit_2_and_create_nothing() {
    let fixture = Fixture::new("fresh");
    let report = fixture.root.join("report.json");
    let existing = fixture.root.join("existing.json");
    fs::write(&existing, b"existing report").unwrap();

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

    for mut command in [unknown, missing, repeated, missing_value, existing_report] {
        let output = command.output().unwrap();
        assert_exit(&output, 2);
        assert!(String::from_utf8_lossy(&output.stderr).contains("Usage"));
        assert!(!fixture.destination().exists());
        assert!(!report.exists());
        fixture.assert_staging_is_gone();
    }
    assert_eq!(fs::read(existing).unwrap(), b"existing report");
}

#[test]
fn i6_report_json_is_deterministic() {
    let fixture = Fixture::new("fresh");
    let database = fs::read(fixture.source().join(DATABASE)).unwrap();
    let mut report = Report::new(Options { raw_copy: true, include_logs: false });
    report.result = ImportResult::Published;
    report.stage = Stage::Publication;
    report.source_files.push(SourceFile {
        name: DATABASE.into(),
        size: database.len() as u64,
        sha256: sha256_hex(&database),
    });
    report.outcomes.push(Outcome { item: "head".into(), status: "converted", reason: "Verified the head." });
    let first = report.to_json();
    assert_eq!(first, report.to_json());
    read_canonical(&first).unwrap();
}

#[cfg(windows)]
mod with_watch {
    use super::*;
    use std::collections::BTreeMap;
    use std::ffi::OsString;

    use c600_migrate::convert::convert;
    use c600_migrate::package::Producer;
    use c600_migrate::sqlite::Database;
    use c600_migrate::zip;
    use c600_session::code;
    use c600_session::disk::{Disk, FsDisk};
    use c600_session::persist::codec::{canonical, nat, Json};
    use c600_session::persist::codes::FORMAT;
    use c600_session::persist::migrate::Publisher;

    use common::{get, list, model, text};

    struct Run {
        raw: Vec<u8>,
        report: Json,
        summary: String,
    }

    impl Fixture {
        fn run(&self, name: &str, exit: i32, extra: &[&OsStr]) -> Run {
            let path = self.root.join(name);
            let output = self.command().arg("--report").arg(&path).args(extra).output().unwrap();
            assert_exit(&output, exit);
            let raw = fs::read(path).unwrap();
            let report = read_canonical(&raw).unwrap();
            Run { raw, report, summary: String::from_utf8(output.stdout).unwrap() }
        }

        fn publisher(&self) -> Publisher<FsDisk> {
            let mut disk = FsDisk::new(&self.destination()).unwrap();
            disk.lock().unwrap();
            Publisher::new(disk)
        }

        fn source_entries(&self) -> BTreeMap<OsString, (Vec<u8>, SystemTime)> {
            fs::read_dir(self.source())
                .unwrap()
                .map(|entry| {
                    let entry = entry.unwrap();
                    (
                        entry.file_name(),
                        (fs::read(entry.path()).unwrap(), entry.metadata().unwrap().modified().unwrap()),
                    )
                })
                .collect()
        }
    }

    fn assert_refusal(run: &Run, stage: &str, code: &str) {
        assert_eq!(text(&run.report, "result"), "refused");
        assert_eq!(text(&run.report, "stage"), stage);
        assert_eq!(text(&run.report, "code"), code);
        assert_eq!(get(&run.report, "generation_id"), &Json::Null);
    }

    #[test]
    fn i6_linear_session_is_published_and_every_outcome_is_reported() {
        let fixture = Fixture::new("linear");
        let before = fixture.source_entries();
        let folder_modified = fs::metadata(fixture.source()).unwrap().modified().unwrap();
        let run = fixture.run("report.json", 0, &[]);
        assert_eq!(text(&run.report, "result"), "published");
        assert_eq!(text(&run.report, "stage"), "publication");

        let database = &before[OsStr::new(DATABASE)].0;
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
            assert!(run
                .summary
                .lines()
                .any(|line| line.starts_with(&format!("{} ({})", expected.item, expected.status))));
        }

        let source_files = list(get(&run.report, "source_files"));
        assert_eq!(source_files.len(), before.len());
        for file in source_files {
            let (bytes, _) = &before[OsStr::new(text(file, "name"))];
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

        assert_eq!(fixture.source_entries(), before);
        assert_eq!(fs::metadata(fixture.source()).unwrap().modified().unwrap(), folder_modified);
        fixture.assert_staging_is_gone();
    }

    #[test]
    fn i6_model_mismatch_is_refused_and_nothing_is_published() {
        let fixture = Fixture::new("model-mismatch");
        let run = fixture.run("report.json", 1, &[]);
        assert_refusal(&run, "source", FORMAT);
        assert!(text(&run.report, "reason").contains("model does not match"));
        assert!(list(get(&run.report, "outcomes")).is_empty());
        assert!(run.summary.contains("Conversion did not run."));
        assert!(!fixture.destination().exists());
        fixture.assert_staging_is_gone();
    }

    #[test]
    fn i6_unknown_preference_needs_the_raw_copy() {
        let fixture = Fixture::new("unknown-preference");
        let refused = fixture.run("refused.json", 1, &[OsStr::new("--no-raw-copy")]);
        assert_refusal(&refused, "conversion", FORMAT);
        assert_eq!(get(get(&refused.report, "options"), "raw_copy"), &Json::Bool(false));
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
        let run = fixture.run("report.json", 1, &[]);
        assert_refusal(&run, "conversion", FORMAT);
        assert!(!fixture.destination().exists());
        fixture.assert_staging_is_gone();
    }

    #[test]
    fn i6_a_second_import_makes_a_new_generation() {
        let fixture = Fixture::new("fresh");
        let first = fixture.run("first.json", 0, &[]);
        let second = fixture.run("second.json", 0, &[]);
        let id = text(&second.report, "generation_id");
        assert_ne!(text(&first.report, "generation_id"), id);
        let mut publisher = fixture.publisher();
        let active = publisher.active().unwrap().unwrap();
        assert_eq!(text(&active, "id"), id);
        assert_ne!(get(&active, "previous"), &Json::Null);
        publisher.object(text(get(&first.report, "package"), "sha256")).unwrap();
        fixture.assert_staging_is_gone();
    }

    #[test]
    fn i6_a_held_destination_lock_refuses_before_publication() {
        let fixture = Fixture::new("fresh");
        let mut held = fixture.publisher();
        let run = fixture.run("report.json", 1, &[]);
        assert_refusal(&run, "lock", code::SESSION_LOCKED);
        assert_eq!(held.active().unwrap(), None);
        assert!(fs::read_dir(fixture.destination().join("objects")).unwrap().next().is_none());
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
        assert_eq!(get(get(&run.report, "options"), "include_logs"), &Json::Bool(true));
        let archive = fixture.publisher().object(text(get(&run.report, "package"), "sha256")).unwrap();
        let members = zip::read(&archive).unwrap();
        assert!(members.contains(&("logs/first.log", b"first selected log")));
        assert!(members.contains(&("logs/second.log", b"second selected log")));
        assert!(members.iter().all(|(name, _)| *name != "raw/session.sqlite3"));
    }

    #[test]
    fn i6_output_paths_cannot_write_into_the_source() {
        let fixture = Fixture::new("fresh");
        let before = fixture.source_entries();
        let inside = Command::new(env!("CARGO_BIN_EXE_c600-import"))
            .current_dir(&fixture.root)
            .env("TEMP", fixture.temp())
            .env("TMP", fixture.temp())
            .args(["--source", "source", "--destination", "source/inside"])
            .arg("--assets")
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets"))
            .arg("--report")
            .arg(fixture.root.join("refused.json"))
            .output()
            .unwrap();
        assert_exit(&inside, 1);
        let output = fixture.command().args(["--report", "source/inside.json"]).output().unwrap();
        assert_exit(&output, 2);
        assert_eq!(fixture.source_entries(), before);
        assert!(!fixture.destination().exists());
        fixture.assert_staging_is_gone();
    }
}
