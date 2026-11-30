"""Tests for tools/cloud/gcp_run.sh and gcp_setup.sh with a stub `gcloud` on PATH that records its arguments.

Standard library only. Nothing reaches Google Cloud: every gcloud call goes to the stub, which answers from
STUB_* environment variables and keeps a copy of the VM's startup script.
"""
from __future__ import annotations

import hashlib
import os
import re
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
RUN = ROOT / "tools" / "cloud" / "gcp_run.sh"
SETUP = ROOT / "tools" / "cloud" / "gcp_setup.sh"
SHA = "0123456789abcdef0123456789abcdef01234567"
PROJECT = "m600-test-project"
RUNNER = f"m600-runner@{PROJECT}.iam.gserviceaccount.com"
BUCKET = f"gs://{PROJECT}-m600-runs"

STUB = r"""#!/usr/bin/env bash
# Stub gcloud for tests/test_gcp_run.py: records each call, answers from STUB_* variables.
{ echo CALL; for arg in "$@"; do printf 'ARG %s\n' "$arg"; done; } >> "$STUB_DIR/calls.txt"
case "$1 $2 $3" in
  "config get project")
    [[ -z "${STUB_PROJECT_FAILS:-}" ]] || exit 1
    [[ -z "${STUB_PROJECT:-}" ]] || echo "$STUB_PROJECT"
    exit 0 ;;
  "iam service-accounts describe") [[ -z "${STUB_NO_ACCOUNT:-}" ]] || exit 1; exit 0 ;;
  "iam service-accounts create") exit 0 ;;
  "storage buckets describe") [[ -z "${STUB_NO_BUCKET:-}" ]] || exit 1; exit 0 ;;
  "storage buckets create"|"storage buckets update"|"storage buckets add-iam-policy-binding") exit 0 ;;
  "compute instances create")
    for arg in "$@"; do
      case "$arg" in --metadata-from-file=startup-script=*) cp "${arg#*=startup-script=}" "$STUB_DIR/startup-script.sh" ;; esac
    done
    exit 0 ;;
  "compute instances add-iam-policy-binding") [[ -z "${STUB_GRANT_FAILS:-}" ]] || exit 1; exit 0 ;;
esac
echo "stub gcloud: unexpected call: $*" >&2
exit 3
"""


def find_bash() -> str | None:
    """bash as other tests find their tools (shutil.which), but on Windows Git for Windows' bash next to git,
    never the WSL launcher in System32."""
    if os.name != "nt":
        return shutil.which("bash")
    git = shutil.which("git")
    if git:
        for base in list(Path(git).resolve().parents)[:3]:
            if (base / "bin" / "bash.exe").is_file():
                return str(base / "bin" / "bash.exe")
    found = shutil.which("bash")
    return found if found and "system32" not in found.lower() else None


BASH = find_bash()


def startup_block(start: str, end: str) -> str:
    """Lines of gcp_run.sh's VM startup script from the line that starts with `start` to the one that starts with `end`."""
    lines = RUN.read_text(encoding="utf-8").splitlines(keepends=True)
    first = next(i for i, line in enumerate(lines) if line.startswith(start))
    last = next(i for i, line in enumerate(lines) if i > first and line.startswith(end))
    return "".join(lines[first:last + 1])


class StubbedGcloud(unittest.TestCase):
    """A temporary folder with the stub `gcloud` first on PATH; no tests of its own."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)
        (self.dir / "bin").mkdir()
        stub = self.dir / "bin" / "gcloud"
        stub.write_bytes(STUB.encode("ascii"))
        stub.chmod(0o755)

    def tearDown(self):
        self.tmp.cleanup()

    def run_script(self, *args: str, script: Path = RUN, **stub: str) -> tuple[int, str, str]:
        env = {k: v for k, v in os.environ.items() if not k.startswith("STUB_") and k not in ("ZONE", "MACHINE", "LOCATION")}
        env.update({"PATH": str(self.dir / "bin") + os.pathsep + env.get("PATH", ""), "STUB_DIR": self.dir.as_posix(),
                    "STUB_PROJECT": PROJECT})
        env.update(stub)
        r = subprocess.run([BASH, script.as_posix(), *args], capture_output=True, env=env, timeout=120)
        return r.returncode, r.stdout.decode("utf-8", "replace"), r.stderr.decode("utf-8", "replace")

    def calls(self) -> list[list[str]]:
        path = self.dir / "calls.txt"
        calls: list[list[str]] = []
        for line in (path.read_text(encoding="utf-8").splitlines() if path.exists() else []):
            if line == "CALL":
                calls.append([])
            elif line.startswith("ARG "):
                calls[-1].append(line[4:])
        return calls

    def call(self, *prefix: str) -> list[str]:
        found = [c for c in self.calls() if c[:len(prefix)] == list(prefix)]
        self.assertEqual(len(found), 1, f"{prefix}: {self.calls()}")
        return found[0]

    def assert_refused(self, words: str, *args: str, **stub: str) -> None:
        code, out, err = self.run_script(*args, **stub)
        self.assertEqual(code, 2, out + err)
        self.assertIn("refused:", err)
        self.assertIn(words, err)
        self.assertFalse([c for c in self.calls() if c[:1] == ["compute"]], "a refusal created something")


@unittest.skipUnless(BASH, "needs bash (Git for Windows on Windows)")
class GcpRunTests(StubbedGcloud):
    def test_refuses_bad_arguments_before_calling_gcloud(self):
        for args, words in (((SHA,), "usage"),
                            (("abc", "rust-full"), "40-character commit sha"),
                            ((SHA.upper(), "rust-full"), "40-character commit sha"),
                            ((SHA, "everything"), "unknown suite"),
                            ((SHA, "rust-full", "8", "9"), "unexpected argument 9")):
            with self.subTest(args=args):
                self.assert_refused(words, *args)
        for hours in ("0", "13", "08", "010", "00", "1.5", "-1", "8h", " 8", ""):
            with self.subTest(hours=hours):
                self.assert_refused("hours must be 1 to 12", SHA, "rust-full", hours)
        self.assertEqual(self.calls(), [])

    def test_refuses_without_a_usable_project(self):
        self.assert_refused("no gcloud project is set", SHA, "rust-full", STUB_PROJECT="")
        # A failing lookup is reported, not a silent exit under `set -e`.
        self.assert_refused("gcloud config get project failed", SHA, "rust-full", STUB_PROJECT_FAILS="1")
        for project in ("example.com:m600-project", "m600.project", "M600-Project", "goog-m600-test", "m600-", "abc"):
            with self.subTest(project=project):
                self.assert_refused("cannot name the bucket", SHA, "rust-full", STUB_PROJECT=project)

    def test_refuses_without_the_runner_account_or_the_bucket(self):
        self.assert_refused(f"the runner account {RUNNER} does not exist", SHA, "rust-full", STUB_NO_ACCOUNT="1")
        self.assert_refused(f"the log bucket {BUCKET} does not exist", SHA, "rust-full", STUB_NO_BUCKET="1")
        self.assertIn("gcp_setup.sh", self.run_script(SHA, "rust-full", STUB_NO_ACCOUNT="1")[2])

    def test_dry_in_either_position_creates_nothing(self):
        for args, hours in (((SHA, "rust-full", "--dry"), "8"), ((SHA, "rust-full", "5", "--dry"), "5"),
                            ((SHA, "rust-full", "--dry", "5"), "5")):
            with self.subTest(args=args):
                code, out, err = self.run_script(*args)
                self.assertEqual(code, 0, err)
                self.assertIn("--provisioning-model=SPOT", out)
                self.assertIn(f"--max-run-duration={hours}h", out)
                self.assertIn("--role=roles/compute.instanceAdmin.v1", out)
                self.assertIn("dry run, nothing created", out)
                self.assertNotIn("--dry", out)
                self.assertFalse([c for c in self.calls() if c[:1] == ["compute"]])

    def test_create_command_and_summary_path(self):
        code, out, err = self.run_script(SHA, "full-replay", "12")
        self.assertEqual(code, 0, err)
        create = self.call("compute", "instances", "create")
        name = create[3]
        self.assertRegex(name, r"^m600-full-replay-\d{8}$")
        for flag in ("--provisioning-model=SPOT", "--instance-termination-action=DELETE", "--max-run-duration=12h",
                     f"--service-account={RUNNER}", "--scopes=cloud-platform", f"--project={PROJECT}"):
            self.assertIn(flag, create)
        self.assertEqual([a for a in create if a.startswith("--scopes")], ["--scopes=cloud-platform"])
        metadata = dict(item.split("=", 1) for item in next(a for a in create if a.startswith("--metadata="))[11:].split(","))
        self.assertEqual((metadata["m600-sha"], metadata["m600-suite"]), (SHA, "full-replay"))
        dest = metadata["m600-dest"]
        self.assertRegex(dest, rf"^{re.escape(BUCKET)}/\d{{8}}T\d{{6}}Z-full-replay-{SHA[:8]}$")
        grant = self.call("compute", "instances", "add-iam-policy-binding")
        self.assertEqual(grant[3], name)
        self.assertIn(f"--member=serviceAccount:{RUNNER}", grant)
        self.assertIn("--role=roles/compute.instanceAdmin.v1", grant)
        self.assertFalse([c for c in self.calls() if c[:2] == ["projects", "add-iam-policy-binding"]])
        self.assertTrue(out.rstrip("\n").splitlines()[-1].endswith(f"gcloud storage cat {dest}/logs/summary.txt"), out)

    def test_a_failed_grant_is_reported(self):
        code, out, err = self.run_script(SHA, "rust-full", STUB_GRANT_FAILS="1")
        self.assertEqual(code, 1)
        self.assertIn("cannot delete itself", err)
        self.assertIn("/logs/summary.txt", out.rstrip("\n").splitlines()[-1])

    def test_startup_script_pins_its_installs_and_writes_a_summary(self):
        self.assertEqual(self.run_script(SHA, "rust-full")[0], 0)
        script = (self.dir / "startup-script.sh").read_text(encoding="utf-8")
        r = subprocess.run([BASH, "-n", (self.dir / "startup-script.sh").as_posix()], capture_output=True, timeout=60)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("cargo test --locked --offline --no-fail-fast --workspace", script)
        self.assertIn("RUSTUP_VERSION=1.29.3\n", script)
        self.assertIn("RUSTUP_SHA256=b1c8cb14e30889e7e2999e6b69e62d9e9b9ffc0f4df8180564d306d9680e6c55\n", script)
        self.assertIn("RUST_TOOLCHAIN=1.100.0\n", script)
        self.assertIn("--default-toolchain \"$RUST_TOOLCHAIN\"", script)
        self.assertIn("UV_VERSION=0.12.20\n", script)
        self.assertIn("UV_SHA256=6590717592ace991ff83a63fef799e3ad9d33ecc8f96c5d6bdd732496e79337f\n", script)
        self.assertEqual(script.count("sha256sum --check --strict -"), 2)
        self.assertNotRegex(script, r"\|\s*sh\b")  # no `curl | sh`
        # Every metadata read is checked; a failure powers the VM off instead of going on with an empty value.
        reads = re.findall(r"^read_md (\w+) .*$", script, re.M)
        self.assertEqual(reads, ["DEST", "SHA", "SUITE", "REPO", "NAME", "ZONE"])
        self.assertTrue(all("|| halt_vm" in line for line in re.findall(r"^read_md .*$", script, re.M)))
        self.assertIn("systemctl poweroff", startup_block("halt_vm()", "}"))
        # The summary is written, then uploaded, before the VM deletes itself.
        finish = startup_block("finish()", "}")
        self.assertLess(finish.index("write_summary"), finish.index("upload_final"))
        self.assertLess(finish.index("upload_final"), finish.index("gcloud compute instances delete"))


@unittest.skipUnless(BASH, "needs bash (Git for Windows on Windows)")
class SummaryTests(unittest.TestCase):
    """Runs the startup script's summary block on sample logs."""

    def test_summary_names_failures_and_hashes_the_logs(self):
        with tempfile.TemporaryDirectory() as td:
            logs = Path(td) / "logs"
            logs.mkdir()
            files = {
                "rust_full.log": "test a::ok ... ok\ntest a::broken ... FAILED\n"
                                 "test src/lib.rs - Foo (line 12) ... FAILED\n"
                                 "test result: FAILED. 1 passed; 2 failed; 0 ignored\n"
                                 "error: test failed, to rerun pass `-p c600-a --lib`\n"
                                 "error: 2 targets failed:\n    `-p c600-a --lib`\n    `-p c600-b --test x`\n",
                "rust_candidate.log": "FAIL: test_x (__main__.T.test_x)\nERROR: test_y (__main__.T.test_y)\n"
                                      "FAILED (failures=1, errors=1)\n",
                "many.log": "".join(f"test m::t{i:02d} ... FAILED\n" for i in range(25)),
                "run.log": "test console::echo ... FAILED\n",
                "identity.txt": "rustc 1.100.0\n",
            }
            for name, text in files.items():
                (logs / name).write_bytes(text.encode("utf-8"))
            block = Path(td) / "summary.sh"
            block.write_bytes(startup_block("# --- summary: begin", "# --- summary: end").encode("utf-8"))
            harness = (f'LOGS="$(cd "$1" && pwd)"; SUITE=rust-full; SHA={SHA}; START=2026-11-30T00:00:00Z\n'
                       'source "$2"\nwrite_summary 101\n')
            r = subprocess.run([BASH, "-c", harness, "summary", logs.as_posix(), block.as_posix()],
                               capture_output=True, timeout=60)
            self.assertEqual(r.returncode, 0, r.stderr)
            summary = (logs / "summary.txt").read_bytes().decode("utf-8")
            hashes = {name: hashlib.sha256((logs / name).read_bytes()).hexdigest() for name in files}
        lines = summary.splitlines()
        self.assertLessEqual(len(lines), 30, summary)
        self.assertEqual(lines[0], f"suite rust-full at {SHA}")
        self.assertEqual(lines[1], "exit code 101")
        self.assertRegex(lines[2], r"^start 2026-11-30T00:00:00Z, end \d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ \(UTC\)$")
        expected = ["a::broken", "src/lib.rs - Foo (line 12)", "target -p c600-a --lib", "target -p c600-b --test x",
                    "test_x (__main__.T.test_x)", "test_y (__main__.T.test_y)", *(f"m::t{i:02d}" for i in range(25))]
        self.assertEqual(lines[3], f"failing tests: {len(expected)}, the first 20:")
        names = [line[2:] for line in lines[4:24]]
        self.assertEqual(len(set(names)), 20)
        self.assertLessEqual(set(names), set(expected))
        self.assertNotIn("console::echo", summary)  # run.log is the console, not a test log
        self.assertEqual(lines[24], "sha256 of the logs:")
        listed = dict(reversed(line.split()) for line in lines[25:])
        self.assertEqual(listed, hashes)

    def test_summary_without_failures(self):
        with tempfile.TemporaryDirectory() as td:
            logs = Path(td) / "logs"
            logs.mkdir()
            (logs / "jumble_on_layer.log").write_bytes(b"test whole_fixture ... ok\n")
            block = Path(td) / "summary.sh"
            block.write_bytes(startup_block("# --- summary: begin", "# --- summary: end").encode("utf-8"))
            harness = 'LOGS="$(cd "$1" && pwd)"; SUITE=jumble-on-layer; SHA=x; START=s\nsource "$2"\nwrite_summary 0\n'
            r = subprocess.run([BASH, "-c", harness, "summary", logs.as_posix(), block.as_posix()],
                               capture_output=True, timeout=60)
            self.assertEqual(r.returncode, 0, r.stderr)
            lines = (logs / "summary.txt").read_bytes().decode("utf-8").splitlines()
        self.assertEqual(lines[1:2] + lines[3:5], ["exit code 0", "failing tests: none named in the logs",
                                                   "sha256 of the logs:"])
        self.assertEqual(len(lines), 6)


@unittest.skipUnless(BASH, "needs bash (Git for Windows on Windows)")
class GcpSetupTests(StubbedGcloud):
    """gcp_setup.sh with the same stub: the account, the bucket and the one bucket grant, nothing project-wide."""

    def test_setup_refuses_without_a_usable_project(self):
        for project, words in (("", "no gcloud project is set"), ("example.com:m600-project", "cannot name the bucket")):
            with self.subTest(project=project):
                code, _, err = self.run_script(script=SETUP, STUB_PROJECT=project)
                self.assertEqual(code, 2)
                self.assertIn(words, err)
        self.assertFalse([c for c in self.calls() if c[:1] in (["iam"], ["storage"])])

    def test_setup_refuses_any_argument_before_calling_gcloud(self):
        # It takes none: --dry, --help or a project id would otherwise be ignored while it created the account,
        # the bucket and the grant in gcloud's active project.
        for args in (("--dry",), ("--help",), ("other-project-id",), ("",), ("-h", "x")):
            with self.subTest(args=args):
                code, out, err = self.run_script(*args, script=SETUP, STUB_NO_ACCOUNT="1", STUB_NO_BUCKET="1")
                self.assertEqual(code, 2, out + err)
                self.assertIn("refused: usage: bash gcp_setup.sh", err)
        self.assertEqual(self.calls(), [])

    def test_setup_refuses_a_bad_location_before_creating_anything(self):
        for location in ("europe west2", "europe-west2 ", "eu/rope", "--project=other", "europe-west2;x", "-",
                         "us-central", "europe_west2"):
            with self.subTest(location=location):
                code, out, err = self.run_script(script=SETUP, STUB_NO_ACCOUNT="1", STUB_NO_BUCKET="1", LOCATION=location)
                self.assertEqual(code, 2, out + err)
                self.assertIn(f"LOCATION '{location}' is not shaped like a bucket location", err)
        self.assertEqual(self.calls(), [])  # refused before any gcloud call, so nothing was created
        for location in ("EU", "eur4", "us-central1", "northamerica-northeast1", "europe-west10"):
            with self.subTest(location=location):
                (self.dir / "calls.txt").unlink(missing_ok=True)
                code, _, err = self.run_script(script=SETUP, STUB_NO_ACCOUNT="1", STUB_NO_BUCKET="1", LOCATION=location)
                self.assertEqual(code, 0, err)
                self.assertIn(f"--location={location}", self.call("storage", "buckets", "create"))

    def test_first_run_creates_the_account_and_bucket_and_one_grant(self):
        code, out, err = self.run_script(script=SETUP, STUB_NO_ACCOUNT="1", STUB_NO_BUCKET="1")
        self.assertEqual(code, 0, err)
        account = self.call("iam", "service-accounts", "create")
        self.assertEqual(account[3], "m600-runner")
        bucket = self.call("storage", "buckets", "create")
        self.assertEqual(bucket[3], BUCKET)
        for flag in ("--location=europe-west2", "--uniform-bucket-level-access", "--public-access-prevention"):
            self.assertIn(flag, bucket)
        grant = self.call("storage", "buckets", "add-iam-policy-binding")
        self.assertEqual(grant[3:], [BUCKET, f"--member=serviceAccount:{RUNNER}", "--role=roles/storage.objectUser"])
        self.assertFalse([c for c in self.calls() if "add-iam-policy-binding" in c and c[:2] != ["storage", "buckets"]])

    def test_second_run_keeps_the_account_and_reapplies_the_bucket_settings(self):
        code, _, err = self.run_script(script=SETUP)
        self.assertEqual(code, 0, err)
        self.assertFalse([c for c in self.calls() if c[2:3] == ["create"]])
        update = self.call("storage", "buckets", "update")
        self.assertEqual(update[3:], [BUCKET, "--uniform-bucket-level-access", "--public-access-prevention"])
        self.call("storage", "buckets", "add-iam-policy-binding")


@unittest.skipUnless(BASH, "needs bash (Git for Windows on Windows)")
class SyntaxTests(unittest.TestCase):
    def test_scripts_parse(self):
        for script in (RUN, SETUP):
            with self.subTest(script=script.name):
                r = subprocess.run([BASH, "-n", script.as_posix()], capture_output=True, timeout=60)
                self.assertEqual(r.returncode, 0, r.stderr)
                self.assertNotIn(b"\r\n", script.read_bytes())


if __name__ == "__main__":
    unittest.main(verbosity=2)
