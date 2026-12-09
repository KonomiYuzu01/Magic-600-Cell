"""Tests for tools/cloud/gcp_run.sh and gcp_setup.sh with a stub `gcloud` on PATH that records its arguments.

Standard library only. Nothing reaches Google Cloud: every gcloud call goes to the stub, which answers from
STUB_* environment variables and keeps a copy of the VM's startup script.
"""
from __future__ import annotations

import base64
import gzip
import hashlib
import importlib.util
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
RUN = ROOT / "tools" / "cloud" / "gcp_run.sh"
SETUP = ROOT / "tools" / "cloud" / "gcp_setup.sh"
WINDOWS = ROOT / "tools" / "cloud" / "gcp_run_windows.sh"
DEPLOY_KEY = ROOT / "tools" / "cloud" / "gcp_setup_deploy_key.sh"
COST = ROOT / "tools" / "cloud" / "cost.sh"
STARTUP_PS1 = ROOT / "tools" / "cloud" / "windows" / "startup.ps1"
RUN_PS1 = ROOT / "tools" / "cloud" / "windows" / "run.ps1"
REHEARSE_PS1 = ROOT / "tools" / "cloud" / "windows" / "rehearse.ps1"
REHEARSAL_YML = ROOT / ".github" / "workflows" / "cloud-rehearsal.yml"
CAPTURE_PS1 = ROOT / "tools" / "cloud" / "windows" / "capture.ps1"
CAPTURE_YML = ROOT / ".github" / "workflows" / "windows-capture.yml"
REHEARSAL_D03 = ROOT / "tools" / "cloud" / "windows" / "rehearsal_d03.py"
GUARD = "if (-not (Test-Path -LiteralPath 'Variable:\\M600Rehearsal')) { Invoke-Main }"  # startup.ps1's last line
SUBSET = ROOT / "tools" / "cloud" / "requirements_subset.py"
SPIKE = ROOT / "tools" / "python" / "renderer-spike.txt"
SECRET = "m600-private-deploy-key"
PRIVATE_REPO = "example-owner/example-private"  # a dummy: the public files never name the real private repository
PRIVATE_URL = f"git@github.com:{PRIVATE_REPO}.git"
# The decoded list 2 as Fable bound it at CS (defects-2-bound-b, private main bfd32c6), the run's default (integrator).
SEALED_2 = "5244aac81afc7ff70fc6034ccf8bef5c1f62b4f9b6d03a48f03effd4a7c9b06f"
SEALED_2_PATH = "adr-d03/sealed/defects-2-bound-b.json.gz.b64"
# Never the default: the unbound list 2 and the first bound list, which bound-b supersedes.
NOT_THE_DEFAULT = ("b9ac30a25c0407a811329c42fd980129cbbd826f7ee1f3705c39011ce7787e39",
                   "ca813f91be196bdad56507fd0c76b191ff1ae7d5cb695b47ac128c239ef73beb")
# The worst-case hourly prices of tools/cloud/cost.sh in cents: Windows on c2d-standard-16 (94 + 74 + 3 + 1 + 2),
# Windows on n1-standard-8 with the T4 Virtual Workstation (49 + 37 + 61 + 3 + 1 + 2), Linux on c2d-standard-16.
RATE_WINDOWS_C2D, RATE_WINDOWS_T4, RATE_LINUX_C2D = 174, 153, 100
SHA = "0123456789abcdef0123456789abcdef01234567"
PROJECT = "m600-test-project"
RUNNER = f"m600-runner@{PROJECT}.iam.gserviceaccount.com"
BUCKET = f"gs://{PROJECT}-m600-runs"

STUB = r"""#!/usr/bin/env bash
# Stub gcloud for tests/test_gcp_run.py: records each call, answers from STUB_* variables.
{ echo CALL; for arg in "$@"; do printf 'ARG %s\n' "$arg"; done; } >> "$STUB_DIR/calls.txt"
case "$1 $2 ${3-}" in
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
      case "$arg" in
        --metadata-from-file=startup-script=*) cp "${arg#*=startup-script=}" "$STUB_DIR/startup-script.sh" ;;
        --metadata-from-file=windows-startup-script-ps1=*)
          files="${arg#--metadata-from-file=}"
          IFS=, read -r -a pairs <<< "$files"
          for pair in "${pairs[@]}"; do cp "${pair#*=}" "$STUB_DIR/meta-${pair%%=*}"; done ;;
      esac
    done
    exit 0 ;;
  "compute instances add-iam-policy-binding") [[ -z "${STUB_GRANT_FAILS:-}" ]] || exit 1; exit 0 ;;
  "compute instances list")
    [[ -z "${STUB_LIST_FAILS:-}" ]] || exit 1
    [[ -z "${STUB_RUNNING:-}" ]] || echo "$STUB_RUNNING"
    exit 0 ;;
  "compute machine-types describe") [[ -z "${STUB_NO_MACHINE:-}" ]] || exit 1; exit 0 ;;
  "compute accelerator-types describe") [[ -z "${STUB_NO_T4:-}" ]] || exit 1; exit 0 ;;
  "storage ls "*) [[ -z "${STUB_NO_INPUTS:-}" ]] || exit 1; echo "$3x"; exit 0 ;;
  "storage objects describe")
    [[ -f "$STUB_DIR/ledger.json" ]] || exit 1
    echo "${STUB_LEDGER_GEN:-17}"; exit 0 ;;
  "storage cat "*) cat "$STUB_DIR/ledger.json"; exit 0 ;;
  "storage cp "*)
    [[ -z "${STUB_CP_FAILS:-}" ]] || exit 1
    cp "$3" "$STUB_DIR/ledger.json"; exit 0 ;;
  "services enable secretmanager.googleapis.com") exit 0 ;;
  "secrets describe "*) [[ -z "${STUB_NO_SECRET:-}" ]] || exit 1; exit 0 ;;
  "secrets create "*)
    for arg in "$@"; do case "$arg" in --data-file=*) cp "${arg#--data-file=}" "$STUB_DIR/secret-data" ;; esac; done
    exit 0 ;;
  "secrets versions add")
    for arg in "$@"; do case "$arg" in --data-file=*) cp "${arg#--data-file=}" "$STUB_DIR/secret-data" ;; esac; done
    echo "projects/123/secrets/$4/versions/3"; exit 0 ;;
  "secrets versions list") printf 'projects/123/secrets/%s/versions/%s\n' "$4" 3 "$4" 2 "$4" 1; exit 0 ;;
  "secrets versions destroy"|"secrets add-iam-policy-binding "*|"secrets delete "*) exit 0 ;;
esac
echo "stub gcloud: unexpected call: $*" >&2
exit 3
"""

SSH_KEYGEN = r"""#!/usr/bin/env bash
# Stub ssh-keygen: writes a fake key pair whose private half carries a marker the tests look for.
while (( $# )); do [[ "$1" == -f ]] && { out="$2"; shift; }; shift; done
printf '%s\n' '-----BEGIN OPENSSH PRIVATE KEY-----' PRIVATE-HALF-MARKER '-----END OPENSSH PRIVATE KEY-----' > "$out"
echo 'ssh-ed25519 AAAAPUBLICHALFMARKER m600-runner' > "$out.pub"
echo "$out" > "$STUB_DIR/keypath"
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
        keygen = self.dir / "bin" / "ssh-keygen"
        keygen.write_bytes(SSH_KEYGEN.encode("ascii"))
        keygen.chmod(0o755)

    def tearDown(self):
        self.tmp.cleanup()

    def run_script(self, *args: str, script: Path = RUN, **stub: str) -> tuple[int, str, str]:
        env = {k: v for k, v in os.environ.items() if not k.startswith("STUB_") and k not in ("ZONE", "MACHINE", "LOCATION", "GPU", "COST_CAP_USD",
                                                                          "PRIVATE_REPO", "SEALED_PATH", "SEALED_SHA256", "SSH_KEYGEN")}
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


def ledger_text(*worst: int, budget: str = "d03") -> str:
    """A ledger as cost.sh writes it, with one run line per worst case."""
    lines = [f'    {{"run_id": "20261206T00000{i}Z-probe-01234567", "vm": "m600-w-probe-1206000{i}", "suite": "probe", '
             f'"machine": "c2d-standard-16", "gpu": "none", "hours": 1, "rate_cents": {w}, "worst_cents": {w}, '
             f'"created": "2026-12-06T00:00:0{i}Z"}}' for i, w in enumerate(worst)]
    body = ",\n".join(lines)
    return ('{\n  "format": "m600-cost-ledger/1",\n' f'  "budget": "{budget}",\n  "cap_cents": 5000,\n  "runs": [\n'
            f"{body}\n  ]\n}}\n")


def ledger_sum(text: str) -> int:
    return sum(int(m) for m in re.findall(r'"worst_cents": (\d+)', text))


@unittest.skipUnless(BASH, "needs bash (Git for Windows on Windows)")
class GcpRunCostCapTests(StubbedGcloud):
    """gcp_run.sh with the shared per-run cap of cost.sh: refused before any gcloud call."""

    def test_the_cap_refuses_before_calling_gcloud(self):
        for env, words in (({"COST_CAP_USD": "11"}, "is above COST_CAP_USD=11"),
                           ({"COST_CAP_USD": "abc"}, "COST_CAP_USD must be a whole number"),
                           ({"COST_CAP_USD": "0"}, "COST_CAP_USD must be a whole number"),
                           ({"MACHINE": "e2-standard-2"}, "machine type e2-standard-2 is not in the price table"),
                           ({"ZONE": "us-central1-a"}, "zone us-central1-a is outside europe-west2")):
            with self.subTest(env=env):
                self.assert_refused(words, SHA, "rust-full", "12", **env)
        self.assertEqual(self.calls(), [])

    def test_the_default_cap_admits_twelve_hours(self):
        code, out, err = self.run_script(SHA, "rust-full", "12", "--dry")
        self.assertEqual(code, 0, err)
        self.assertIn(f"worst case USD {RATE_LINUX_C2D * 12 // 100}.{RATE_LINUX_C2D * 12 % 100:02d}", out)
        self.assertIn("cap USD 25", out)
        code, _, err = self.run_script(SHA, "rust-full", "11", COST_CAP_USD="11")
        self.assertEqual(code, 0, err)  # 11 h x USD 1.00 = USD 11.00, at the cap and not above it


@unittest.skipUnless(BASH, "needs bash (Git for Windows on Windows)")
class GcpRunWindowsTests(StubbedGcloud):
    def run_windows(self, *args: str, **stub: str) -> tuple[int, str, str]:
        stub.setdefault("PRIVATE_REPO", PRIVATE_REPO)
        if "d03-rerun" in args:  # the re-run names its own list (track E, A3); a dummy list 3 by default
            stub.setdefault("SEALED_PATH", "adr-d03/sealed/defects-3.json.gz.b64")
            stub.setdefault("SEALED_SHA256", "0" * 63 + "f")
        return self.run_script(*args, script=WINDOWS, **stub)

    def refused(self, words: str, *args: str, **stub: str) -> None:
        (self.dir / "calls.txt").unlink(missing_ok=True)
        ledger = self.dir / "ledger.json"
        before = ledger.read_bytes() if ledger.exists() else None
        code, out, err = self.run_windows(*args, **stub)
        self.assertEqual(code, 2, out + err)
        self.assertIn("refused:", err)
        self.assertIn(words, err)
        self.assertFalse([c for c in self.calls() if c[:3] == ["compute", "instances", "create"]], "a refusal created a VM")
        if not stub.get("STUB_CP_FAILS"):
            self.assertFalse([c for c in self.calls() if c[:2] == ["storage", "cp"]], "a refusal wrote the ledger")
        self.assertEqual(ledger.read_bytes() if ledger.exists() else None, before, "a refusal changed the ledger")

    def write_ledger(self, text: str) -> None:
        (self.dir / "ledger.json").write_bytes(text.encode("utf-8"))

    def test_refuses_bad_arguments_before_calling_gcloud(self):
        cases = [((SHA,), {}, "usage"),
                 (("abc", "probe"), {}, "40-character commit sha"),
                 ((SHA, "rust-full"), {}, "unknown suite"),
                 ((SHA, "probe", "3"), {}, "hours must be 1 or 2 for the probe"),
                 ((SHA, "d03-run", "13"), {}, "hours must be 1 to 12"),
                 ((SHA, "d03-run", "08"), {}, "hours must be 1 to 12"),
                 ((SHA, "d03-run", ""), {}, "hours must not be empty"),
                 ((SHA, "d03-run", "8", "9"), {}, "unexpected argument 9"),
                 ((SHA, "probe"), {"MACHINE": "e2-standard-8"}, "is not one of the owner's two"),
                 ((SHA, "probe"), {"GPU": "t4", "MACHINE": "c2d-standard-16"}, "runs on n1-standard-8"),
                 ((SHA, "probe"), {"GPU": "a100"}, "GPU must be none or t4"),
                 ((SHA, "probe"), {"ZONE": "us-central1-a"}, "outside europe-west2"),
                 ((SHA, "d03-run", "10"), {"COST_CAP_USD": "17"}, "is above COST_CAP_USD=17"),
                 ((SHA, "probe"), {"COST_CAP_USD": "1.5"}, "COST_CAP_USD must be a whole number"),
                 ((SHA, "d03-run"), {"PRIVATE_REPO": ""}, "set PRIVATE_REPO=<owner>/<name>"),
                 ((SHA, "d03-rerun"), {"PRIVATE_REPO": "owner"}, "PRIVATE_REPO must be <owner>/<name>"),
                 ((SHA, "d03-run"), {"PRIVATE_REPO": "owner/name,m600-x=y"}, "PRIVATE_REPO must be <owner>/<name>")]
        for args, env, words in cases:
            with self.subTest(args=args, env=env):
                self.refused(words, *args, **env)
        self.assertFalse((self.dir / "calls.txt").exists())

    def test_refuses_without_setup_secret_zone_or_with_a_running_vm(self):
        for args, stub, words in (((SHA, "probe"), {"STUB_PROJECT": ""}, "no gcloud project is set"),
                                  ((SHA, "probe"), {"STUB_NO_ACCOUNT": "1"}, "gcp_setup.sh"),
                                  ((SHA, "probe"), {"STUB_NO_BUCKET": "1"}, "the log bucket"),
                                  ((SHA, "d03-run"), {"STUB_NO_SECRET": "1"}, "gcp_setup_deploy_key.sh"),
                                  ((SHA, "probe"), {"STUB_NO_MACHINE": "1"}, "does not offer c2d-standard-16"),
                                  ((SHA, "probe"), {"GPU": "t4", "STUB_NO_T4": "1"}, "does not offer nvidia-tesla-t4-vws"),
                                  ((SHA, "probe"), {"STUB_RUNNING": "m600-full-replay-12060000"}, "a VM named m600-* exists"),
                                  ((SHA, "probe"), {"STUB_LIST_FAILS": "1"}, "could not list the project's VMs")):
            with self.subTest(stub=stub):
                self.refused(words, *args, **stub)
        # The probe never asks for the secret.
        (self.dir / "calls.txt").unlink(missing_ok=True)
        self.assertEqual(self.run_windows(SHA, "probe", "--dry", STUB_NO_SECRET="1")[0], 0)
        self.assertFalse([c for c in self.calls() if c[:1] == ["secrets"]])

    def test_dry_prints_the_worst_case_and_the_ledger_and_creates_nothing(self):
        self.write_ledger(ledger_text(348, 1740))
        before = (self.dir / "ledger.json").read_bytes()
        for args in ((SHA, "d03-rerun", "--dry"), (SHA, "d03-rerun", "--dry", "6"), (SHA, "d03-rerun", "6", "--dry")):
            with self.subTest(args=args):
                code, out, err = self.run_windows(*args)
                self.assertEqual(code, 0, err)
                self.assertIn("worst case USD 10.44 (USD 1.74 an hour", out)
                self.assertIn("the ledger holds USD 20.88 of USD 50.00; after this run USD 31.32", out)
                self.assertIn("dry run, nothing created and nothing added to the ledger", out)
                self.assertIn("--max-run-duration=6h", out)
                self.assertFalse([c for c in self.calls() if c[:3] == ["compute", "instances", "create"]])
                self.assertFalse([c for c in self.calls() if c[:2] == ["storage", "cp"]])
        self.assertEqual((self.dir / "ledger.json").read_bytes(), before)

    def test_probe_create_flags(self):
        code, out, err = self.run_windows(SHA, "probe")
        self.assertEqual(code, 0, err)
        create = self.call("compute", "instances", "create")
        name = create[3]
        self.assertRegex(name, r"^m600-w-probe-\d{8}$")
        metadata_arg = next(a for a in create if a.startswith("--metadata="))
        expected = ["compute", "instances", "create", name, f"--project={PROJECT}", "--zone=europe-west2-c",
                    "--machine-type=c2d-standard-16", "--provisioning-model=SPOT",
                    "--instance-termination-action=DELETE", "--max-run-duration=2h", f"--service-account={RUNNER}",
                    "--scopes=cloud-platform", "--image-family=windows-2025", "--image-project=windows-cloud",
                    "--boot-disk-size=150GB", "--boot-disk-type=pd-balanced", "--enable-display-device",
                    metadata_arg,
                    f"--metadata-from-file=windows-startup-script-ps1={STARTUP_PS1.as_posix()},m600-run-ps1={RUN_PS1.as_posix()}"]
        # Git Bash on Windows writes D:/x as /d/x; compare both with an upper-case drive letter.
        def drive(arg: str) -> str:
            arg = re.sub(r"(=|,)/([A-Za-z])/", lambda m: f"{m.group(1)}{m.group(2).upper()}:/", arg)
            return re.sub(r"(=|,)([a-z]):/", lambda m: f"{m.group(1)}{m.group(2).upper()}:/", arg)
        self.assertEqual([drive(a) for a in create], [drive(a) for a in expected])
        metadata = dict(item.split("=", 1) for item in metadata_arg[len("--metadata="):].split(","))
        self.assertEqual(set(metadata), {"m600-sha", "m600-suite", "m600-run-id", "m600-dest", "m600-bucket",
                                         "m600-repo", "m600-deadline", "m600-gpu"})
        self.assertEqual((metadata["m600-sha"], metadata["m600-suite"], metadata["m600-gpu"]), (SHA, "probe", "none"))
        self.assertRegex(metadata["m600-run-id"], rf"^\d{{8}}T\d{{6}}Z-probe-{SHA[:8]}$")
        self.assertEqual(metadata["m600-dest"], f"{BUCKET}/{metadata['m600-run-id']}")
        self.assertRegex(metadata["m600-deadline"], r"^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$")
        self.assertEqual(metadata["m600-repo"], "https://github.com/KonomiYuzu01/Magic-600-Cell.git")
        self.assertEqual((self.dir / "meta-windows-startup-script-ps1").read_bytes(), STARTUP_PS1.read_bytes())
        self.assertEqual((self.dir / "meta-m600-run-ps1").read_bytes(), RUN_PS1.read_bytes())
        grant = self.call("compute", "instances", "add-iam-policy-binding")
        self.assertEqual(grant[3:], [name, f"--project={PROJECT}", "--zone=europe-west2-c",
                                     f"--member=serviceAccount:{RUNNER}", "--role=roles/compute.instanceAdmin.v1"])
        self.assertFalse([c for c in self.calls() if c[:1] == ["secrets"]])
        # The ledger is written before the VM is created.
        order = [i for i, c in enumerate(self.calls()) if c[:2] == ["storage", "cp"] or c[:3] == ["compute", "instances", "create"]]
        self.assertEqual([self.calls()[i][:2] for i in order], [["storage", "cp"], ["compute", "instances"]])
        self.assertTrue(out.rstrip("\n").splitlines()[-1].endswith(f"gcloud storage cat {metadata['m600-dest']}/logs/summary.txt"))

    def test_d03_metadata_names_the_private_repository_and_the_secret(self):
        code, out, err = self.run_windows(SHA, "d03-run", "8")
        self.assertEqual(code, 0, err)
        create = self.call("compute", "instances", "create")
        metadata = dict(item.split("=", 1) for item in next(a for a in create if a.startswith("--metadata="))[11:].split(","))
        self.assertEqual(metadata["m600-private-repo"], PRIVATE_URL)
        self.assertEqual(metadata["m600-secret"], SECRET)
        self.assertEqual(metadata["m600-sealed-path"], SEALED_2_PATH)
        self.assertEqual(metadata["m600-sealed-sha256"], SEALED_2)
        self.assertIn("--max-run-duration=8h", create)
        self.assertIn(f"adr-d03/run/{metadata['m600-run-id']}/batch-<n>/", out)

    def test_the_sealed_list_is_named_by_metadata_with_overrides(self):
        list3 = "0" * 63 + "f"
        code, _, err = self.run_windows(SHA, "d03-rerun", SEALED_PATH="adr-d03/sealed/defects-3.json.gz.b64",
                                        SEALED_SHA256=list3)
        self.assertEqual(code, 0, err)
        metadata = next(a for a in self.call("compute", "instances", "create") if a.startswith("--metadata="))
        self.assertIn("m600-sealed-path=adr-d03/sealed/defects-3.json.gz.b64,", metadata)
        self.assertTrue(metadata.endswith(f"m600-sealed-sha256={list3}"))
        for env, words in (({"SEALED_PATH": "../defects.json.gz.b64"}, "SEALED_PATH must name"),
                           ({"SEALED_PATH": "adr-d03/sealed/a,b.json.gz.b64"}, "SEALED_PATH must name"),
                           ({"SEALED_SHA256": SEALED_2.upper()}, "SEALED_SHA256 must be"),
                           ({"SEALED_SHA256": SEALED_2[:-1]}, "SEALED_SHA256 must be")):
            with self.subTest(env=env):
                self.refused(words, SHA, "d03-run", **env)
        # The probe ignores them and never carries them.
        self.assertEqual(self.run_windows(SHA, "probe", SEALED_SHA256="bad", PRIVATE_REPO="")[0], 0)
        probe = [a for c in self.calls() if c[:3] == ["compute", "instances", "create"] for a in c if a.startswith("--metadata=")]
        self.assertNotIn("sealed", probe[-1])

    def test_t4_fallback_flags(self):
        code, out, err = self.run_windows(SHA, "probe", "1", GPU="t4")
        self.assertEqual(code, 0, err)
        create = self.call("compute", "instances", "create")
        for flag in ("--machine-type=n1-standard-8", "--zone=europe-west2-b", "--accelerator=type=nvidia-tesla-t4-vws,count=1",
                     "--maintenance-policy=TERMINATE", "--provisioning-model=SPOT", "--max-run-duration=1h"):
            self.assertIn(flag, create)
        self.assertIn("m600-gpu=t4", next(a for a in create if a.startswith("--metadata=")))
        self.assertIn(f"worst case USD 1.{RATE_WINDOWS_T4 - 100}", out)
        self.call("compute", "accelerator-types", "describe")

    def test_ledger_arithmetic(self):
        # No ledger yet: the first run writes it, on the condition that it still does not exist.
        self.assertEqual(self.run_windows(SHA, "probe")[0], 0)
        cp = self.call("storage", "cp")
        self.assertEqual(cp[3], f"{BUCKET}/ledger/d03.json")
        self.assertIn("--if-generation-match=0", cp)
        text = (self.dir / "ledger.json").read_text(encoding="utf-8")
        self.assertEqual(ledger_sum(text), 2 * RATE_WINDOWS_C2D)
        self.assertIn('"cap_cents": 5000', text)
        json.loads(text)
        # Later runs add their worst case, conditional on the generation they read.
        (self.dir / "calls.txt").unlink()
        self.assertEqual(self.run_windows(SHA, "d03-run", "10", STUB_LEDGER_GEN="42")[0], 0)
        self.assertIn("--if-generation-match=42", self.call("storage", "cp"))
        text = (self.dir / "ledger.json").read_text(encoding="utf-8")
        runs = json.loads(text)["runs"]
        self.assertEqual([r["worst_cents"] for r in runs], [348, 1740])
        self.assertEqual([r["suite"] for r in runs], ["probe", "d03-run"])
        self.assertEqual(ledger_sum(text), 2088)
        # 2088 + 6 h x 174 = 3132 is admitted; then 3132 + 12 h x 174 = 5220 is above USD 50.
        self.assertEqual(self.run_windows(SHA, "d03-rerun", "6")[0], 0)
        self.assertEqual(ledger_sum((self.dir / "ledger.json").read_text(encoding="utf-8")), 3132)
        self.refused("would pass its cap of USD 50.00", SHA, "d03-run", "12")
        self.refused("would pass its cap of USD 50.00", SHA, "d03-run", "11", COST_CAP_USD="99")

    def test_the_budget_admits_a_run_that_reaches_the_cap_exactly(self):
        self.write_ledger(ledger_text(3956))
        code, out, err = self.run_windows(SHA, "d03-rerun", "6")  # 3956 + 1044 = 5000
        self.assertEqual(code, 0, err)
        self.assertEqual(ledger_sum((self.dir / "ledger.json").read_text(encoding="utf-8")), 5000)
        self.write_ledger(ledger_text(3957))
        self.refused("would pass its cap", SHA, "d03-rerun", "6")

    def test_an_unreadable_ledger_or_a_failed_write_refuses(self):
        for text, words in ((ledger_text(100).replace('"worst_cents": 100', '"worst_cents": "100"'), "cannot read"),
                            (ledger_text(100, budget="other"), "is not a d03 ledger"),
                            ("not json\n", "is not a d03 ledger")):
            with self.subTest(text=text[:40]):
                self.write_ledger(text)
                self.refused(words, SHA, "probe")
        self.write_ledger(ledger_text(100))
        self.refused("could not write the ledger", SHA, "probe", STUB_CP_FAILS="1")
        self.refused("no readable generation", SHA, "probe", STUB_LEDGER_GEN="x")


@unittest.skipUnless(BASH, "needs bash (Git for Windows on Windows)")
class DeployKeyTests(StubbedGcloud):
    def run_key(self, *args: str, **stub: str) -> tuple[int, str, str]:
        stub.setdefault("PRIVATE_REPO", PRIVATE_REPO)
        # The stub by its absolute path: on Windows, Git Bash would otherwise find Git for Windows' real ssh-keygen.
        stub.setdefault("SSH_KEYGEN", (self.dir / "bin" / "ssh-keygen").as_posix())
        return self.run_script(*args, script=DEPLOY_KEY, **stub)

    @staticmethod
    def safe(text: str) -> str:
        """The text for an assertion message, withheld when it holds key material."""
        return "<withheld: the output holds private key material>" if "PRIVATE" in text else text

    def assert_no_key_material(self, text: str, where: str) -> None:
        """Fail without ever printing the text: it may hold key material."""
        self.assertFalse("PRIVATE-HALF-MARKER" in text or "PRIVATE KEY" in text, f"{where} holds private key material")

    def test_private_repo_is_required_before_gcloud(self):
        for mode in ((), ("--rotate",), ("--delete",)):
            for value, words in (("", "set PRIVATE_REPO=<owner>/<name>"), ("no-slash", "PRIVATE_REPO must be"),
                                 ("a/b/c", "PRIVATE_REPO must be"), ("a/b c", "PRIVATE_REPO must be")):
                with self.subTest(mode=mode, value=value):
                    code, _, err = self.run_key(*mode, PRIVATE_REPO=value)
                    self.assertEqual(code, 2)
                    self.assertIn(words, err)
        self.assertEqual(self.calls(), [])

    def test_bad_arguments_are_refused_before_gcloud(self):
        for args in (("--dry",), ("--rotate", "--delete"), ("x",)):
            with self.subTest(args=args):
                code, _, err = self.run_key(*args)
                self.assertEqual(code, 2)
                self.assertIn("usage", err)
        self.assertEqual(self.calls(), [])

    def test_create_stores_the_private_half_only_in_the_secret(self):
        code, out, err = self.run_key(STUB_NO_SECRET="1")
        self.assertEqual(code, 0, self.safe(err))
        self.assert_no_key_material(out + err, "the script's output")
        self.assertTrue("PRIVATE-HALF-MARKER" in (self.dir / "secret-data").read_text(),
                        "the secret does not hold the stub's key (another key tool ran?)")
        self.assertIn("ssh-ed25519 AAAAPUBLICHALFMARKER", out)
        self.assertIn(f"https://github.com/{PRIVATE_REPO}/settings/keys/new", out)
        self.assertIn("Allow write access", out)
        keypath = Path((self.dir / "keypath").read_text().strip())
        self.assertFalse(keypath.exists() or keypath.with_name("key.pub").exists() or keypath.parent.exists(),
                         "the local key was not shredded")
        self.call("services", "enable", "secretmanager.googleapis.com", f"--project={PROJECT}")
        create = self.call("secrets", "create", SECRET)
        self.assertIn("--replication-policy=automatic", create)
        bindings = [c for c in self.calls() if "add-iam-policy-binding" in c]
        self.assertEqual(bindings, [["secrets", "add-iam-policy-binding", SECRET, f"--project={PROJECT}",
                                     f"--member=serviceAccount:{RUNNER}", "--role=roles/secretmanager.secretAccessor"]])

    def test_an_existing_secret_is_refused_without_rotate(self):
        code, _, err = self.run_key()
        self.assertEqual(code, 2)
        self.assertIn("exists already; use --rotate", err)
        self.assertFalse((self.dir / "keypath").exists())
        self.assertFalse([c for c in self.calls() if c[:2] in (["secrets", "create"], ["services", "enable"])
                          or "add-iam-policy-binding" in c])

    def test_rotate_adds_a_version_and_destroys_the_older_ones(self):
        code, out, err = self.run_key("--rotate")
        self.assertEqual(code, 0, self.safe(err))
        self.assert_no_key_material(out + err, "the script's output")
        self.call("secrets", "versions", "add", SECRET)
        destroyed = sorted(c[3] for c in self.calls() if c[:3] == ["secrets", "versions", "destroy"])
        self.assertEqual(destroyed, ["1", "2"])
        self.assertIn("added version 3", out)
        self.assertFalse([c for c in self.calls() if c[:2] == ["secrets", "create"]])
        self.assertEqual(self.run_key("--rotate", STUB_NO_SECRET="1")[0], 2)

    def test_delete_removes_the_secret_and_reminds_the_owner(self):
        code, out, err = self.run_key("--delete")
        self.assertEqual(code, 0, self.safe(err))
        self.call("secrets", "delete", SECRET)
        self.assertIn("remove the deploy key on GitHub", out)
        self.assertFalse((self.dir / "keypath").exists())


def ps_code(path: Path) -> list[str]:
    """The script's lines with # comments removed (a # inside quotes is kept), for the static checks."""
    lines = []
    for line in path.read_text(encoding="utf-8").splitlines():
        out, quote = [], None
        for ch in line:
            if quote:
                if ch == quote:
                    quote = None
            elif ch in "'\"":
                quote = ch
            elif ch == "#":
                break
            out.append(ch)
        lines.append("".join(out))
    return lines


def block(lines: list[str], start: str, end: str) -> list[str]:
    first = next(i for i, line in enumerate(lines) if start in line)
    last = next(i for i, line in enumerate(lines) if i > first and end in line)
    return lines[first:last + 1]


class WindowsScriptStaticTests(unittest.TestCase):
    """Static checks of startup.ps1 and run.ps1 (no PowerShell needed)."""

    PINS = {"git": ("SHA256", "4666c08263a3d9e2b2631cc27a4b4b4fac67ce9815470b8fe10219dc09bd8b1f"),
            "python": ("SHA256", "9d9eb2709ef81bf5cd30db3c2096bdbc4ea10087c22e62f27d356b36f6ae9649"),
            "dotnet": ("SHA512", "24b670ad3d923bfcf47df6c3b034152398b42f6dbc388e10d783aee1cfb5e5817d399fc0ae2a12cfa822a55e61d34830ccb15c50ef6efee437ab874bb7c79430"),
            "rustup": ("SHA256", "38027d51d69a5d05493627a0634dbea52d6cd793c8f072d2373d3f4163eec7db"),
            "vsbuildtools": ("SHA256", "310c13b8238876afb4e823a91112230ee2d2c5a45c431d4062af7aadedff9c4c"),
            "grid": ("SHA256", "4b926d9e8f6ba1f391da436a1724e1d104081d6ea6a9604c77738caa201a9627")}

    def test_every_download_is_pinned_and_checked_before_use(self):
        text = STARTUP_PS1.read_text(encoding="utf-8")
        code = ps_code(STARTUP_PS1)
        pins = "\n".join(block(text.splitlines(), "# --- pins: begin", "# --- pins: end"))
        for name, (algorithm, digest) in self.PINS.items():
            with self.subTest(pin=name):
                m = re.search(rf"^  {name} = @\{{ Url = '([^']+)'\s+Algorithm = '(\w+)';?\s+Hash = '([0-9a-f]+)' }}", pins, re.M)
                self.assertIsNotNone(m, name)
                self.assertTrue(m.group(1).startswith("https://"))
                self.assertEqual((m.group(2), m.group(3)), (algorithm, digest))
        # The T4 fallback's GRID driver comes from Google's GRID folder and is installed silently, without a restart.
        self.assertIn("grid = @{ Url = 'https://storage.googleapis.com/nvidia-drivers-us-public/GRID/", pins)
        install = "\n".join(block(code, "if ($P.gpu -eq 't4') {", "Log \"installed the GRID driver"))
        self.assertLess(install.index("Get-Pinned 'grid'"), install.index("Invoke-Logged \"$Downloads\\grid.exe\" @('/s', '/n')"))
        # Exit codes 0 and 1 go on; any other stops the run only when no NVIDIA display adapter came up, as Google's
        # own script only warns on a code other than 0.
        self.assertIn("if ($code -ne 0 -and $code -ne 1 -and $nvidia.Count -eq 0) {", install)
        self.assertLess(install.index("Invoke-Logged \"$Downloads\\grid.exe\""), install.index("$nvidia = @(Get-CimInstance Win32_VideoController"))
        # run.ps1 reads nvidia-smi only through Invoke-Program, never with a stderr redirect under ErrorAction Stop.
        run = RUN_PS1.read_text(encoding="utf-8")
        self.assertIn("$smiCode = Invoke-Program $smi @('-q') \"$Logs\\nvidia-smi.log\" 2", run)
        self.assertNotRegex(run, r"&\s*\$smi\b")
        # One download call, in Get-Pinned, followed by the hash check before the function returns.
        downloads = [line for line in code if re.search(r"Invoke-WebRequest|Start-BitsTransfer|WebClient|curl|wget", line, re.I)]
        self.assertEqual(len(downloads), 1, downloads)
        get_pinned = "\n".join(block(code, "function Get-Pinned", "Log \"verified"))
        self.assertIn("if (-not $Pin.Url -or -not $Pin.Hash) { throw", get_pinned)
        self.assertLess(get_pinned.index("Invoke-WebRequest"), get_pinned.index("Get-FileHash"))
        self.assertIn("if ($actual -ne $Pin.Hash)", get_pinned)
        # Every file used from the downloads folder was written by a Get-Pinned call earlier in the script.
        joined = "\n".join(code)
        for m in re.finditer(r'"\$Downloads\\([\w.-]+)"', joined):
            pinned = re.search(rf"Get-Pinned '[\w-]+' .+ \"\$Downloads\\{re.escape(m.group(1))}\"", joined)
            self.assertIsNotNone(pinned, m.group(1))
            self.assertLessEqual(pinned.start(), m.start(), f"{m.group(1)} is used before it is pinned")
        # Godot and dxc take their pins from the lockfile, as windows-headless.yml does.
        self.assertIn("Hash = $godot.installer_sha256", joined)
        self.assertIn("Hash = $dxc.sha256", joined)
        self.assertIn("-notlike \"*/download/$($godot.version)-stable/*\"", joined)
        lock = json.loads((ROOT / "tools" / "toolchain.lock.json").read_text(encoding="utf-8"))["tools"]
        godot = next(t for t in lock if t["id"] == "godot")
        self.assertIn(f"/download/{godot['version']}-stable/", text)
        engine = next(t for t in lock if t["id"] == "engine-python")
        self.assertIn(f"$PythonVersion = '{engine['python']['version']}'", text)
        self.assertIn("'--require-hashes'", joined)
        self.assertEqual([line for line in ps_code(RUN_PS1) if re.search(r"Invoke-WebRequest|Invoke-RestMethod|BitsTransfer|WebClient|curl|wget", line, re.I)], [])

    def test_no_password_key_or_token_reaches_a_log(self):
        writers = re.compile(r"\bLog\b|Add-Content|Set-Content|Out-File|Write-(Host|Output|Verbose|Information)|Start-Transcript|\*>|>>")
        for path, secrets in ((STARTUP_PS1, ("$Password",)), (RUN_PS1, ("$KeyLines",))):
            code = ps_code(path)
            with self.subTest(script=path.name):
                self.assertFalse([l for l in code if "Start-Transcript" in l])
                for line in code:
                    if any(s in line for s in secrets):
                        self.assertNotRegex(line, writers, line)
                        self.assertNotIn("Log ", line)
                for line in code:
                    self.assertNotRegex(line, r"(?i)\b(Write-Host|Write-Output)\b.*\$(Password|KeyLines|token)", line)
        startup = ps_code(STARTUP_PS1)
        uses = [l.strip() for l in startup if "$Password" in l]
        self.assertEqual(len(uses), 4, uses)  # made, given to New-LocalUser, given to Winlogon, cleared
        self.assertEqual(uses[-1], "$Password = $null")
        run = [l.strip() for l in ps_code(RUN_PS1) if "$KeyLines" in l]
        self.assertEqual(len(run), 4, run)  # read, checked, written to the key file only, cleared
        self.assertIn("WriteAllText(\"$KeyDir\\id_ed25519\"", run[2])
        self.assertEqual(run[3], "$KeyLines = $null")

    def test_the_private_repository_is_used_only_by_the_d03_suites(self):
        code = ps_code(RUN_PS1)
        raw = RUN_PS1.read_text(encoding="utf-8").splitlines()
        first = next(i for i, l in enumerate(raw) if l.startswith("# --- private repository: begin"))
        last = next(i for i, l in enumerate(raw) if l.startswith("# --- private repository: end"))
        inside = set(range(first, last + 1))
        for i, line in enumerate(code):
            if re.search(r"private_repo|\$Private\b|secrets versions access|Get-DeployKey|Get-SealedFile|GIT_SSH_COMMAND|\$P\.secret|\$P\.sealed", line):
                self.assertIn(i, inside, f"run.ps1:{i + 1} uses the private repository outside its section: {line}")
        dispatch = [l.strip() for l in code if "Invoke-Batches" in l and not l.strip().startswith("function")]
        self.assertEqual(dispatch, ["else { $code = Invoke-Batches }"])
        self.assertIn("if ($P.suite -eq 'probe') { $code = Invoke-Probe $desktop }", "\n".join(l.strip() for l in code))
        batches = "\n".join(block(code, "function Invoke-Batches", "Get-DeployKey"))
        self.assertIn("if ($P.suite -notlike 'd03-*') { throw", batches)
        self.assertIn("if ($P.private_repo -cnotmatch '^git@github\\.com:[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+\\.git$') { throw", "\n".join(code))
        # startup.ps1 reads the two keys, refuses them for the probe and never reads the secret itself.
        startup = "\n".join(ps_code(STARTUP_PS1))
        self.assertNotIn("secrets versions access", startup)
        self.assertIn("if ($p.suite -eq 'probe' -and ($p.private_repo -or $p.secret -or $p.sealed_path -or $p.sealed_sha256)) {\n"
                      "    Stop-Halted 'the probe never reads the private repository'", startup)
        # The allowlist: run.ps1 starts only python (the two drivers and the probe's d02_run.py), git, taskkill, icacls
        # and ssh-keygen, and only these driver scripts.
        drivers = set(re.findall(r"'(renderer\\shell\\\w+\.py)'", "\n".join(code)))
        self.assertEqual(drivers, {r"renderer\shell\solve_test.py", r"renderer\shell\track_j.py", r"renderer\shell\d02_run.py"})
        self.assertNotRegex("\n".join(code), r"Invoke-Expression|\biex\b|cmd(\.exe)? /c|Start-Process -FilePath (?!\$Exe)")

    def test_a_halt_deletes_the_vm_unless_its_name_or_zone_is_unknown(self):
        halt = "\n".join(block(ps_code(STARTUP_PS1), "function Stop-Halted", "exit 1"))
        self.assertLess(halt.index("Complete-Run '20'"), halt.index("Stop-Computer -Force"))
        self.assertIn("if ($known.name -and $known.zone) { Complete-Run '20'", halt)
        self.assertIn("if ($name -match '^m600-[a-z0-9-]+$') { $known.name = $name }", halt)  # deletes only m600-* VMs
        complete = "\n".join(block(ps_code(STARTUP_PS1), "function Complete-Run", "exit 1"))
        self.assertNotIn("Stop-Halted", complete)
        self.assertEqual(sum("Stop-Computer" in line for line in ps_code(STARTUP_PS1)), 1)

    def test_no_public_file_names_the_private_repository(self):
        needle = "cell" + "-private"
        for path in [*(ROOT / "tools" / "cloud").rglob("*"), Path(__file__)]:
            if path.is_file():
                with self.subTest(path=path.name):
                    self.assertNotIn(needle, path.read_text(encoding="utf-8").lower())

    def test_sealed_hash_push_order_and_headless_probe(self):
        code = "\n".join(ps_code(RUN_PS1))
        sealed = "\n".join(block(ps_code(RUN_PS1), "function Get-SealedFile", "return $target"))
        self.assertLess(sealed.index("$gzip.CopyTo($out)"), sealed.index("Get-FileHash -Algorithm SHA256 -LiteralPath $target"))
        # A mismatch throws inside the guarded block, whose catch deletes the file (track E, the runner read of 156bfa20).
        self.assertIn("if ($digest -ne $P.sealed_sha256) { throw 'the decoded sealed list does not have the SHA-256 that "
                      "the launch named' }\n  } catch { Remove-Item -LiteralPath $target -Force -ErrorAction SilentlyContinue; throw }", sealed)
        # A refusal before the driver starts says only that (track E): its reason goes to the run's own log.
        self.assertIn("try { $sealed = Get-SealedFile } catch { return (Deny-Unit $U.id $_.Exception.Message) }", code)
        push = "\n".join(block(ps_code(RUN_PS1), "function Push-Private", "throw 'git push failed five times'"))
        self.assertIn("for ($try = 1; $try -le 5; $try++)", push)
        self.assertLess(push.index("'pull', '--rebase'"), push.index("'push'"))
        self.assertIn("'HEAD:main'", push)
        self.assertIn("'clone', '--quiet', '--branch', 'main'", code)
        self.assertIn("PROBE-HEADLESS started={0} chrome-only={1} exit={2}", code)
        self.assertIn("'--frame', '--d02', '--sample',\n    '--puzzle', 'jumble-off'", code)
        helper = RUN_PS1.read_text(encoding="utf-8").split("$HeadlessHelper = @'\n", 1)[1].split("\n'@", 1)[0]
        compile(helper, "probe_headless.py", "exec")
        self.assertIn('[arguments[0], "--headless", *arguments[1:]]', helper)
        self.assertIn("timeout=120", helper)
        self.assertIn("the core did not open", code)
        # The text the check looks for is the shell's own.
        self.assertIn('the core did not open: {error.Message}', (ROOT / "renderer" / "shell" / "project" / "Shell.cs").read_text(encoding="utf-8"))

    def test_the_renderer_spike_environment_gets_only_what_the_core_build_uses(self):
        code = "\n".join(ps_code(STARTUP_PS1))
        self.assertIn(r"""@('-I', '-B', "$Repo\tools\cloud\requirements_subset.py",""", code)
        self.assertIn(r"""    "$Repo\tools\python\renderer-spike.txt", $spike, 'cmake', 'ninja') 'requirements-subset'""", code)
        self.assertIn("if ($code -ne 0) { throw \"requirements_subset.py exited $code\" }", code)
        self.assertIn(r"""@(@('engine', "$Repo\tools\python\engine.txt"), @('renderer-spike', $spike))""", code)
        self.assertLess(code.index("requirements_subset.py"), code.index("'pip', 'install'"))
        self.assertEqual(code.count("renderer-spike.txt"), 1)
        # renderer/core/build.cmd takes only CMake and Ninja from the environment.
        build = (ROOT / "renderer" / "core" / "build.cmd").read_text(encoding="utf-8")
        self.assertEqual(set(re.findall(r"%VENV%\\(\w+\.exe)", build)), {"cmake.exe", "ninja.exe"})

    def test_registry_keys_are_created_only_when_missing(self):
        # The probe of 6 December 2026 failed in Set-Desktop: New-Item -Force on a key that exists deletes and
        # recreates it, and that delete threw. Every registry New-Item sits behind a Test-Path guard.
        for path in (STARTUP_PS1, RUN_PS1):
            code = "\n".join(ps_code(path))
            for line in code.splitlines():
                if "New-Item" in line and re.search(r"HK(LM|CU|CR|U|CC):", line):
                    self.fail(f"{path.name}: a registry key made by New-Item outside the guard: {line.strip()}")
        code = "\n".join(ps_code(STARTUP_PS1))
        self.assertIn("if (-not (Test-Path -LiteralPath $Key)) { New-Item -Path $Key -Force | Out-Null }", code)
        self.assertEqual(code.count("New-Item -Path $Key"), 1)
        self.assertIn("Set-RegistryDword 'HKLM:\\SOFTWARE\\Microsoft\\ServerManager' 'DoNotOpenServerManagerAtLogon' 1", code)
        self.assertIn("Set-RegistryDword 'HKLM:\\SOFTWARE\\Policies\\Microsoft\\Windows\\Personalization' 'NoLockScreen' 1", code)

    def test_the_watch_ends_a_run_only_on_a_whole_exit_code_and_names_a_restart(self):
        code = ps_code(STARTUP_PS1)
        read = "\n".join(block(code, "function Read-ExitCode", "function Watch-Run"))
        # An exit code is read whole or not at all: a read that meets run.ps1 writing it, an empty file or a code that
        # is not a number waits for the next check (the rehearsal's Complete-Run exits [int]'' as 0).
        self.assertIn("try { $text = ((Get-Content -LiteralPath \"$Logs\\exit_code\" -Raw -ErrorAction Stop) + '').Trim() } catch { return $null }", read)
        self.assertIn("if ($text -match '^[0-9]{1,3}$') { return $text }", read)
        watch = "\n".join(block(code, "function Watch-Run", "Start-Sleep -Seconds 30"))
        self.assertNotIn("exit_code", watch)  # only through Read-ExitCode
        self.assertIn("$code = Read-ExitCode\n    if ($null -ne $code) { Complete-Run $code $P }", watch)
        # A run that started before this boot is a restart (31), not a lost process (35).
        self.assertIn("$lastBoot = (Get-CimInstance -ClassName Win32_OperatingSystem).LastBootUpTime.ToUniversalTime()", watch)
        self.assertIn("[Globalization.DateTimeStyles]::RoundtripKind, [ref]$started)) { [void][int]::TryParse($fields[1], [ref]$runPid) }", watch)
        self.assertLess(watch.index("if ($started.ToUniversalTime() -lt $lastBoot) {"), watch.index("Complete-Run '31' $P"))
        self.assertLess(watch.index("Complete-Run '31' $P"), watch.index("$alive = "))
        self.assertIn("catch { $fields = @() }", watch)
        self.assertIn("if ($gone -ge 2 -and $null -eq (Read-ExitCode)) {", watch)
        self.assertLess(watch.index("if ($gone -ge 2"), watch.index("Complete-Run '35' $P"))
        # run.ps1 writes the start time first and its process id second, in UTC round-trip form.
        run = "\n".join(ps_code(RUN_PS1))
        self.assertIn("Set-Content -LiteralPath \"$Logs\\run-started\" -Value ('{0} {1}' -f (Get-Date).ToUniversalTime().ToString('o'), $PID) -Encoding ASCII", run)

    def test_scripts_are_balanced(self):
        for path in (STARTUP_PS1, RUN_PS1, REHEARSE_PS1):
            with self.subTest(script=path.name):
                text = path.read_text(encoding="utf-8")
                self.assertNotIn("\r\n", text)
                # Drop the C# here-string, comments and quoted strings, then check bracket balance.
                text = re.sub(r"@'\n.*?\n'@", "", text, flags=re.S)
                stack = []
                pairs = {")": "(", "}": "{", "]": "["}
                for lineno, line in enumerate(text.splitlines(), 1):
                    quote = None
                    prev = ""
                    for ch in line:
                        if quote:
                            if ch == quote and prev != "`":
                                quote = None
                        elif ch in "'\"":
                            quote = ch
                        elif ch == "#":
                            break
                        elif ch in "({[":
                            stack.append((ch, lineno))
                        elif ch in ")}]":
                            self.assertTrue(stack and stack[-1][0] == pairs[ch], f"{path.name}:{lineno}: unbalanced {ch}")
                            stack.pop()
                        prev = ch
                    self.assertIsNone(quote, f"{path.name}:{lineno}: unterminated string")
                self.assertEqual(stack, [], f"{path.name}: unclosed {stack[-3:]}")


class RehearsalTests(unittest.TestCase):
    """tools/cloud/windows/rehearse.ps1 and .github/workflows/cloud-rehearsal.yml: the free rehearsal of the VM's two
    scripts on a GitHub-hosted runner runs their own code and replaces only the cloud calls (static checks)."""

    def defined(self, path: Path) -> list[str]:
        return re.findall(r"^\s*function ([A-Za-z-]+)", "\n".join(ps_code(path)), re.M)

    def test_startup_runs_its_main_unless_rehearsed(self):
        code = ps_code(STARTUP_PS1)
        last = [l for l in code if l.strip()][-1]
        self.assertEqual(last, GUARD)
        main = "\n".join(block(code, "function Invoke-Main", "Fail-Setup 19"))
        self.assertIn("if (Test-Path -LiteralPath $Marker) {", main)
        self.assertLess(main.index("Watch-Run $P"), main.index("$P = Read-Params"))
        self.assertLess(main.index("$P = Read-Params"), main.index("Invoke-Setup $P"))
        # Invoke-Main is called once, by the guard; nothing else at the top level runs setup or the watch.
        self.assertEqual(sum("Invoke-Main" in l for l in code), 2)
        self.assertEqual(sum("M600Rehearsal" in l for l in code), 1)

    def test_the_guard_runs_main_on_the_vm_and_not_in_the_rehearsal(self):
        if not POWERSHELL:
            self.skipTest("environment skip, not a pass: neither pwsh nor powershell is on PATH (the Windows headless CI "
                          "job runs it)")
        # On the VM no $M600Rehearsal exists, under the script's own strict mode and 'Stop'; the rehearsal sets it.
        prologue = "$ErrorActionPreference = 'Stop'\nSet-StrictMode -Version 3\nfunction Invoke-Main { Write-Output 'MAIN' }\n"
        for rehearsal, expected in ((False, "MAIN"), (True, "")):
            with self.subTest(rehearsal=rehearsal), tempfile.TemporaryDirectory() as td:
                script = Path(td) / "guard.ps1"
                script.write_text(("$M600Rehearsal = $true\n" if rehearsal else "") + prologue + GUARD + "\n", encoding="utf-8")
                r = subprocess.run([POWERSHELL, "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File", str(script)],
                                   capture_output=True, timeout=120)
                self.assertEqual(r.returncode, 0, r.stderr.decode("utf-8", "replace"))
                self.assertEqual(r.stdout.decode("utf-8", "replace").strip(), expected)

    def test_the_rehearsal_runs_only_on_a_github_hosted_runner(self):
        code = "\n".join(ps_code(REHEARSE_PS1))
        self.assertIn("if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {", code)
        # facts, -AsSystem and start check GitHub's variables before they do anything else.
        for start in ("if ($Phase -eq 'facts') {", "if ($AsSystem) {", "if ($Phase -eq 'seed') {", "if ($Phase -eq 'start') {"):
            self.assertEqual(code.split(start, 1)[1].lstrip().splitlines()[0], "Assert-Runner", start)
        # The SYSTEM phases need the marker that -AsSystem leaves after its check, and run only as SYSTEM.
        self.assertLess(code.index("Set-Content -LiteralPath $RehearsalMarker"), code.index("$result = Invoke-AsSystem $arguments"))
        self.assertIn("if (-not (Test-Path -LiteralPath $RehearsalMarker)) {", code)
        self.assertIn("if (-not [Security.Principal.WindowsIdentity]::GetCurrent().IsSystem)", code)
        self.assertLess(code.index("if (-not (Test-Path -LiteralPath $RehearsalMarker)) {"), code.index('. "$PSScriptRoot\\startup.ps1"'))

    def test_only_the_cloud_calls_are_replaced(self):
        code = ps_code(REHEARSE_PS1)
        text = "\n".join(code)
        dot = text.index('. "$PSScriptRoot\\startup.ps1"')
        self.assertIn("$M600Rehearsal = $true", text[:dot])
        startup = set(self.defined(STARTUP_PS1))
        replaced = [name for name in self.defined(REHEARSE_PS1) if name in startup]
        # Copy-Inputs too (track E's runner package): the d03 suites' J0 inputs come from the bucket.
        self.assertEqual(sorted(replaced), ["Complete-Run", "Copy-Inputs", "Read-Metadata", "Start-Uploader", "Sync-Logs"])
        for name in replaced:
            self.assertGreater(text.index(f"function {name}"), dot, f"{name} is replaced after the dot-source")
        # The two cmdlets are shadowed before the dot-source, so nothing that startup.ps1 runs restarts or powers off
        # the runner, and nothing in the rehearsal calls the cloud.
        for name in ("Restart-Computer", "Stop-Computer"):
            self.assertLess(text.index(f"function {name}"), dot)
        self.assertNotIn("gcloud", text)
        self.assertNotRegex(text, r"Restart-Computer -Force|Stop-Computer -Force")
        # The replacement Complete-Run keeps the original's first steps, then exits with the code.
        real = [l.strip() for l in block(ps_code(STARTUP_PS1), "function Complete-Run", "Write-Summary $Code $P")]
        fake = [l.strip() for l in block(code, "function Complete-Run", "Write-Summary $Code $P")]
        self.assertEqual(real, fake)
        self.assertIn("exit ([int]$Code)", "\n".join(block(code, "function Complete-Run", "exit ([int]$Code)")))

    def test_the_rehearsal_metadata_is_a_probe_vm(self):
        text = "\n".join(ps_code(REHEARSE_PS1))
        table = text.split("$Metadata = @{", 1)[1].split("\n}", 1)[0]
        keys = re.findall(r"'instance/attributes/m600-([a-z-]+)'", table)
        startup = "\n".join(ps_code(STARTUP_PS1))
        required = re.search(r"foreach \(\$key in ((?:'[a-z-]+', )+'[a-z-]+')\)", startup).group(1)
        self.assertEqual(sorted(keys), sorted(re.findall(r"'([a-z-]+)'", required)))
        self.assertIn("'instance/attributes/m600-suite'    = 'probe'", table)
        self.assertIn("'instance/attributes/m600-gpu'      = 'none'", table)
        self.assertNotRegex(table, r"private-repo|secret|sealed")
        self.assertIn("if ($Key -eq 'instance/attributes/m600-run-ps1') { return [IO.File]::ReadAllText(\"$PSScriptRoot\\run.ps1\") }", text)

    def test_the_run_user_password_goes_only_into_the_credential(self):
        writers = re.compile(r"\bLog\b|Add-Content|Set-Content|Out-File|Write-(Host|Output|Verbose|Information)|Start-Transcript|\*>|>>")
        code = ps_code(REHEARSE_PS1)
        uses = [l for l in code if "DefaultPassword" in l]
        self.assertEqual(len(uses), 1, uses)
        self.assertIn("(ConvertTo-SecureString (Get-ItemProperty -LiteralPath 'HKLM:\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Winlogon').DefaultPassword -AsPlainText -Force))", uses[0])
        self.assertNotRegex(uses[0], writers)
        self.assertFalse([l for l in code if "Start-Transcript" in l])
        self.assertIn("$credential = $null", "\n".join(code))

    def test_the_desktop_minimum_comes_from_params(self):
        run = "\n".join(ps_code(RUN_PS1))
        self.assertNotIn("Set-Resolution 2000 1200", run)
        self.assertIn("$min = [regex]::Match(\"$($P.desktop_min)\", '^([1-9][0-9]{2,4})x([1-9][0-9]{2,4})$')", run)
        self.assertIn("$p.desktop_min = '2000x1200'", "\n".join(ps_code(STARTUP_PS1)))
        # The d03 suites stop without it; the probe goes on at the largest mode, records the shortfall and exits 32
        # if it passed.
        self.assertIn("try { $desktop = Set-Resolution $minWidth $minHeight -BestEffort:($P.suite -eq 'probe') }", run)
        self.assertIn("if ($null -eq $best -and $BestEffort -and $null -ne $largest) { $best = $largest }", run)
        self.assertIn("if ($short -and $code -eq 0) { $code = 32 }", run)
        # Only the rehearsal lowers it, and only when the runner's display offers no 2000x1200 mode.
        rehearse = "\n".join(ps_code(REHEARSE_PS1))
        self.assertIn("if (-not ($modes | Where-Object { $_[0] -ge 2000 -and $_[1] -ge 1200 })) {", rehearse)

    def test_display_calls_pass_a_null_device_name(self):
        # PowerShell passes $null to a .NET string parameter as "", which is not the NULL that EnumDisplaySettings
        # takes for the current display; the C# helper makes the call.
        for path in (RUN_PS1, REHEARSE_PS1):
            text = path.read_text(encoding="utf-8")
            self.assertNotRegex(text, r"EnumDisplaySettings\(\$null")
            self.assertIn("public static bool Mode(int modeNum, ref DEVMODE devMode) { return EnumDisplaySettings(null, modeNum, ref devMode); }", text)

    def test_the_workflow_gets_no_secret_and_keeps_no_artifact(self):
        text = REHEARSAL_YML.read_text(encoding="utf-8")
        self.assertIn("permissions:\n  contents: read\n", text)
        self.assertNotIn("secrets.", text)
        self.assertNotIn("upload-artifact", text)
        self.assertNotIn("self-hosted", text)
        self.assertEqual(set(re.findall(r"runs-on: (\S+)", text)), {"windows-2025"})
        uses = re.findall(r"uses: (\S+)", text)
        self.assertEqual(set(uses), {"actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1"})
        self.assertEqual(text.count("persist-credentials: false"), len(uses))
        for phase in ("-Phase facts", "-Phase prepare", "-Phase setup -AsSystem", "-Phase start", "-Phase watch -AsSystem"):
            self.assertIn(phase, text)
        self.assertLess(text.index("-Phase prepare"), text.index("-Phase setup -AsSystem"))
        self.assertLess(text.index("-Phase setup -AsSystem"), text.index("-Phase start"))
        self.assertLess(text.index("-Phase start"), text.index("-Phase watch -AsSystem"))

    def test_the_rehearsal_judges_the_scripts_not_the_runner(self):
        # The rehearsal of fa38fb47 ran both scripts end to end, and the probe failed on the runner's software adapter
        # (the shell exited 3): a finding about a runner with no GPU, which the summary reports, not a failure of the
        # scripts. The watch passes only on the probe's own codes with both of probe.txt's lines.
        code = ps_code(REHEARSE_PS1)
        verdict = "\n".join(block(code, "function Get-RehearsalVerdict", "return 1"))
        self.assertIn("if ($Code -in @(0, 1, 32) -and $window.Count -eq 1 -and $headless.Count -eq 1) {", verdict)
        self.assertIn("$window = @($probe | Where-Object { $_ -like 'PROBE adapter=*' })", verdict)
        self.assertIn("$headless = @($probe | Where-Object { $_ -like 'PROBE-HEADLESS *' })", verdict)
        self.assertEqual(verdict.count("return 0"), 1)
        main = "\n".join(code)
        self.assertIn("if ($Phase -eq 'watch') { exit (Get-RehearsalVerdict $result) }", main)
        # Only the watch is judged so; setup and start fail on any error.
        self.assertEqual(main.count("Get-RehearsalVerdict $result"), 1)
        # run.ps1's probe ends only with 0 or 1, or 32 for a small desktop.
        run = "\n".join(block(ps_code(RUN_PS1), "function Invoke-Probe", "return 1"))
        self.assertEqual(re.findall(r"return (\d+)", run), ["0", "1"])

    def test_prepare_removes_only_the_preinstalled_python_314(self):
        # The rehearsal of 6 December 2026 stopped in setup: the runner image holds CPython 3.14.10 for all users, as
        # MSI products with no bundle entry, and the 3.14.7 installer refused to downgrade them (MSI error 1603).
        code = ps_code(REHEARSE_PS1)
        text = "\n".join(code)
        self.assertIn("[ValidateSet('facts', 'prepare', 'setup', 'seed', 'start', 'watch')]", text)
        remove = "\n".join(block(code, "function Remove-PreinstalledPython", "a preinstalled Python 3.14 is still installed"))
        self.assertIn("(& $named '^Python 3\\.14\\.[0-9]+ \\((64|32)-bit\\)$')", remove)
        self.assertIn("$products = @(& $named '^Python 3\\.14\\.[0-9]+ .+ \\((64|32)-bit\\)$' | Sort-Object {", remove)
        self.assertIn("if ($product.PSChildName -notmatch '^\\{[0-9A-Fa-f-]{36}\\}$')", remove)
        self.assertIn("$arguments = @('/x', $product.PSChildName, '/qn', '/norestart', 'IGNOREDEPENDENCIES=ALL', '/l*v', \"`\"$log`\"\")", remove)
        self.assertIn("if ($folder) { $arguments += \"TARGETDIR=`\"$folder`\"\" }", remove)
        # The bundle's chain backwards: the packages that register the install folder go last (the rehearsal of
        # 1279d0a7 removed them first, and the five packages after them failed with MSI error 1603).
        order = re.search(r"\$order = (.*?)\n  \$products", remove, re.S).group(1)
        names = re.findall(r"'([^']+)'", order)
        self.assertEqual(names[-2:], ["Executables", "Core Interpreter"])
        self.assertLess(remove.index("$products = @(& $named"), remove.index("foreach ($product in $products) {"))
        self.assertIn("$left = @(& $named '^Python 3\\.14\\.')", remove)
        self.assertLess(remove.index("$left = @("), remove.index("if ($left.Count -gt 0) { throw"))
        # The other preinstalled versions and every other product stay.
        self.assertEqual(re.findall(r"\$named '([^']*)'", remove),
                         ["^Python 3\\.14\\.[0-9]+ \\((64|32)-bit\\)$", "^Python 3\\.14\\.[0-9]+ .+ \\((64|32)-bit\\)$", "^Python 3\\.14\\."])
        prepare = "\n".join(block(code, "if ($Phase -eq 'prepare') {", "exit 0"))
        self.assertLess(prepare.index("Assert-Runner"), prepare.index("Remove-PreinstalledPython"))
        self.assertIn("(@('C:\\dotnet', 'C:\\rust\\cargo\\bin') + $rest) -join ';'", prepare)
        # The CPython installer's own log reaches the run's logs, on the VM too.
        startup = "\n".join(ps_code(STARTUP_PS1))
        self.assertIn("'Shortcuts=0', '/log', \"$Logs\\install-python-bundle.log\") 'install-python'", startup)


def load_subset():
    """requirements_subset.py as a module, with no bytecode written beside it: the private-name scan reads every file
    under tools/cloud as text."""
    spec = importlib.util.spec_from_file_location("requirements_subset", SUBSET)
    module = importlib.util.module_from_spec(spec)
    dont_write, sys.dont_write_bytecode = sys.dont_write_bytecode, True
    try:
        spec.loader.exec_module(module)
    finally:
        sys.dont_write_bytecode = dont_write
    return module


class RequirementsSubsetTests(unittest.TestCase):
    """tools/cloud/requirements_subset.py, which gives the Windows runner only renderer-spike.txt's CMake and Ninja."""

    HASH = "    --hash=sha256:" + "0" * 64

    def setUp(self):
        self.subset = load_subset()

    def test_the_runner_gets_cmake_and_ninja_with_every_hash(self):
        text = SPIKE.read_text(encoding="utf-8")
        source = text.splitlines()

        def entry(name: str) -> list[str]:
            start = next(i for i, line in enumerate(source) if line.startswith(f"{name}=="))
            end = start + 1
            while end < len(source) and source[end].startswith("    --hash=sha256:"):
                end += 1
            return source[start:end]

        cmake, ninja = entry("cmake"), entry("ninja")
        self.assertGreater(len(cmake), 1)
        self.assertGreater(len(ninja), 1)
        self.assertEqual(self.subset.subset(text, ["cmake", "ninja"]), "\n".join(cmake + ninja) + "\n")
        # The order is the file's, whatever order the names come in; names compare as pip compares them.
        self.assertEqual(self.subset.subset(text, ["Ninja", "CMake"]), "\n".join(cmake + ninja) + "\n")
        self.assertTrue(self.subset.subset(text, ["Flip_Evaluator"]).startswith("flip-evaluator==1.7 \\\n"))

    def test_refusals(self):
        good = f"a==1 \\\n{self.HASH}\n"
        for text, names, words in ((good, ["a", "b"], "no entry for b"),
                                   (good + good, ["a"], "a is pinned twice"),
                                   ("a==1\n# via b\n", ["a"], "a has no hash"),
                                   (f"a==1\n{self.HASH}\n", ["a"], "does not continue"),
                                   (f"a==1 \\\n{self.HASH} \\\n", ["a"], "does not continue"),
                                   (f"a==1 \\\n{self.HASH}\n{self.HASH}\n", ["a"], "does not continue")):
            with self.subTest(text=text, names=names):
                with self.assertRaisesRegex(self.subset.SubsetError, words):
                    self.subset.subset(text, names)

    def test_the_command_writes_nothing_when_it_refuses(self):
        with tempfile.TemporaryDirectory() as td:
            out = Path(td) / "build.txt"
            command = [sys.executable, "-I", "-B", str(SUBSET), str(SPIKE), str(out)]
            r = subprocess.run(command + ["cmake", "no-such-package"], capture_output=True, text=True, timeout=60)
            self.assertEqual(r.returncode, 1, r.stderr)
            self.assertIn("no entry for no-such-package", r.stderr)
            self.assertFalse(out.exists())
            r = subprocess.run(command[:-1], capture_output=True, text=True, timeout=60)
            self.assertEqual(r.returncode, 2, r.stderr)
            r = subprocess.run(command + ["cmake", "ninja"], capture_output=True, text=True, timeout=60)
            self.assertEqual(r.returncode, 0, r.stderr)
            self.assertEqual(out.read_bytes().decode("utf-8"),
                             self.subset.subset(SPIKE.read_text(encoding="utf-8"), ["cmake", "ninja"]))


def find_powershell() -> str | None:
    """pwsh (PowerShell 7) or Windows PowerShell 5.1, whichever is on PATH."""
    return shutil.which("pwsh") or shutil.which("powershell")


POWERSHELL = find_powershell()
PARSE_PS1 = r"""
$failed = 0
foreach ($path in $args) {
  $tokens = $null; $errors = $null
  [void][System.Management.Automation.Language.Parser]::ParseFile($path, [ref]$tokens, [ref]$errors)
  foreach ($e in $errors) {
    Write-Output ("{0}:{1}:{2}: {3}" -f [IO.Path]::GetFileName($path), $e.Extent.StartLineNumber, $e.Extent.StartColumnNumber, $e.Message)
    $failed++
  }
}
exit $failed
"""


@unittest.skipUnless(POWERSHELL, "environment skip, not a pass: neither pwsh nor powershell is on PATH, so the .ps1 "
                                 "files are not parsed here (the Windows headless CI job parses them)")
class PowerShellParseTests(unittest.TestCase):
    """startup.ps1 and run.ps1 through PowerShell's own parser (Parser.ParseFile), with every error's line."""

    def test_scripts_parse(self):
        with tempfile.TemporaryDirectory() as td:
            checker = Path(td) / "parse.ps1"
            checker.write_text(PARSE_PS1, encoding="utf-8")
            r = subprocess.run([POWERSHELL, "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File",
                                str(checker), str(STARTUP_PS1), str(RUN_PS1), str(REHEARSE_PS1), str(CAPTURE_PS1)],
                               capture_output=True,
                               timeout=120)
        out = (r.stdout + r.stderr).decode("utf-8", "replace")
        self.assertEqual(r.returncode, 0, "PowerShell parse errors:\n" + out)


class CaptureLane(unittest.TestCase):
    """The Windows capture lane (owner, 7 December 2026): .github/workflows/windows-capture.yml and
    tools/cloud/windows/capture.ps1. Static checks only; its pictures are progress pictures, never evidence."""

    def test_the_workflow_runs_on_request_only_with_no_secret(self):
        text = CAPTURE_YML.read_text(encoding="utf-8")
        triggers = text[text.index("\non:\n"):text.index("\npermissions:")]
        self.assertIn("workflow_dispatch:", triggers)
        for other in ("pull_request", "push:", "schedule:", "workflow_run", "workflow_call"):
            self.assertNotIn(other, triggers)
        self.assertIn("permissions:\n  contents: read\n", text)
        self.assertNotIn("secrets.", text)
        self.assertNotIn("self-hosted", text)
        self.assertEqual(set(re.findall(r"runs-on: (\S+)", text)), {"windows-2025"})
        # Every action is pinned by its commit; the checkout keeps no credential.
        uses = re.findall(r"uses: (\S+)", text)
        self.assertEqual(len(uses), 2)
        for action in uses:
            self.assertRegex(action, r"^actions/(checkout|upload-artifact)@[0-9a-f]{40}$")
        self.assertIn("persist-credentials: false", text)
        # A dispatch input reaches PowerShell only through the environment, checked against the script-name pattern.
        self.assertNotIn("${{ inputs.", text.split("steps:")[1])
        self.assertIn("$env:SCENES -notmatch '^[a-z0-9-]+(:core)?(,[a-z0-9-]+(:core)?)*$'", text)

    def test_the_build_is_the_rehearsals_and_the_artifact_is_pictures_for_one_day(self):
        text = CAPTURE_YML.read_text(encoding="utf-8")
        self.assertLess(text.index("-Phase prepare"), text.index("-Phase setup -AsSystem"))
        self.assertLess(text.index("-Phase setup -AsSystem"), text.index("'-File', 'tools\\cloud\\windows\\capture.ps1'"))
        self.assertIn("-Suite probe", text)
        upload = text[text.index("upload-artifact@"):]
        self.assertIn("retention-days: 1", upload)
        for path in ("${{ runner.temp }}/m600-capture/**/*.png", "${{ runner.temp }}/m600-capture/index.json"):
            self.assertIn(path, upload)
        self.assertEqual(upload.count("runner.temp"), 2)

    def test_the_script_runs_only_on_a_runner_and_keeps_logs_out_of_its_output(self):
        code = CAPTURE_PS1.read_text(encoding="utf-8")
        self.assertIn("$env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted'", code)
        self.assertLess(code.index("RUNNER_ENVIRONMENT -ne"), code.index("Start-Process"))
        # The driver's run folder and logs go to the work folder; -Out gets PNG files and index.json only.
        self.assertIn('$work = "$env:RUNNER_TEMP\\m600-capture-work"', code)
        self.assertIn('renderer\\shell $scene `"$run`" wj-ia-300 $lane"', code)
        # No foreign window in a picture (the runner's console shows its agent's log): everything is minimized
        # before a scene, and a frame is kept only when the product's window alone is open.
        self.assertLess(code.index("$ShellApp.MinimizeAll()"), code.index("renderer\\shell $scene"))
        self.assertIn("$clear = $windows.Product.Count -gt 0 -and $windows.Foreign.Count -eq 0 -and $new.Count -eq 0", code)
        self.assertIn("if ($clear -and $frames.Count -lt $MaxFrames) {", code)
        # A scene's reason is the driver's last line with paths and names replaced, at most 200 characters.
        reason = code[code.index("function Get-Safe"):code.index("New-Item -ItemType Directory -Force -Path $Out")]
        for part in ("'<path>'", "$env:USERNAME", "$env:COMPUTERNAME", "$line.Substring(0, 200)"):
            self.assertIn(part, reason)
        # The Jumble state's fixture is built before the tour.
        self.assertLess(code.index("build_d02_fixtures.py --state wj-ia-300"), code.index("foreach ($entry in"))
        self.assertIn('$run = "$work\\$folder"', code)
        writes = [line.strip() for line in code.splitlines() if "WriteAll" in line]
        self.assertEqual(len(writes), 2)
        self.assertTrue(writes[0].startswith("[IO.File]::WriteAllBytes(\"$Out\\") and ".png" in code)
        self.assertTrue(writes[1].startswith("[IO.File]::WriteAllText(\"$Out\\index.json\""))
        self.assertIn("CopyFromScreen", code)
        # Every function the script calls is defined in it (run 47778886437 lost Get-Frame and took no frame).
        defined = set(re.findall(r"^function ([A-Za-z-]+)", code, flags=re.M))
        called = set(re.findall(r"(?<![\w.:$-])(Get-(?:Frame|Windows|Safe|Reason))\b", code))
        self.assertEqual(called, {"Get-Frame", "Get-Windows", "Get-Safe", "Get-Reason"})
        self.assertLessEqual(called, defined)
        for name in set(re.findall(r"\$(Sha256|Screen|ShellApp|Player|Py|Repo)\b", code)):
            self.assertRegex(code, rf"(?m)^\${name} = ", name)
        # Every scene of the default tour is a script of the driver, played through d02_run.py.
        scenes = re.search(r"\[string\]\$Scenes = '([a-z0-9,:-]+)'", code).group(1).split(",")
        self.assertGreaterEqual(len(scenes), 8)
        self.assertEqual(scenes[0], "smoke:core")   # one start on the core lane says whether the runner carries it
        for scene in scenes:
            name = scene.split(":")[0]
            self.assertTrue((ROOT / "renderer" / "shell" / "d02_scripts" / f"{name}.json").is_file(), scene)
        # The chrome lane: the same launch with Godot's OpenGL renderer, through d02_run.run's own launcher parameter.
        player = (ROOT / "tools" / "cloud" / "windows" / "capture_play.py").read_text(encoding="utf-8")
        self.assertIn('command[at + 1:at + 2] = ["opengl3", "--rendering-method", "gl_compatibility"]', player)
        self.assertIn("d02_run.run(script, out, None, state, launcher=chrome if lane == \"chrome\" else launch.main)", player)
        self.assertIn('"--rendering-driver", "d3d12"', (ROOT / "renderer" / "shell" / "launch.py").read_text(encoding="utf-8"))
        # The index says what the pictures are not.
        self.assertIn("not Windows/DirectX or performance evidence", code)


class CapturePlayOutputTests(unittest.TestCase):
    """capture_play.py's output, which capture.ps1 keeps as a failed scene's reason: the result line, then at most
    five mismatches, first mismatch first, each at most 200 characters. A mismatch that quotes a character the
    runner's code page lacks is written escaped; run 48068051893 lost its mismatch lines to a UnicodeEncodeError."""

    def play(self, mismatches: list[str]) -> str:
        import io
        with tempfile.TemporaryDirectory() as folder:
            shell = Path(folder)
            (shell / "launch.py").write_text("def main(*args, **kwargs):\n    return 0\n", encoding="utf-8")
            (shell / "d02_run.py").write_text(
                "MISMATCHES = []\n"
                "def run(script, out, size, state, launcher=None):\n"
                "    return (1 if MISMATCHES else 0), {'steps': 3, 'mismatches': MISMATCHES}\n", encoding="utf-8")
            spec = importlib.util.spec_from_file_location(
                "capture_play_under_test", ROOT / "tools" / "cloud" / "windows" / "capture_play.py")
            player = importlib.util.module_from_spec(spec)
            # No __pycache__ beside the lane's scripts: a public-file scan reads every file there as text.
            saved_flag, sys.dont_write_bytecode = sys.dont_write_bytecode, True
            try:
                spec.loader.exec_module(player)
            finally:
                sys.dont_write_bytecode = saved_flag
            raw = io.BytesIO()
            stream = io.TextIOWrapper(raw, encoding="cp1252", newline="\n")
            saved_out, saved_path = sys.stdout, list(sys.path)
            saved_modules = {name: sys.modules.pop(name) for name in ("d02_run", "launch") if name in sys.modules}
            try:
                sys.stdout = stream
                sys.path.insert(0, str(shell))
                import d02_run as fake
                fake.MISMATCHES[:] = mismatches
                code = player.main([str(shell), "smoke", str(shell / "out"), "none", "chrome"])
                stream.flush()
            finally:
                sys.stdout = saved_out
                sys.path[:] = saved_path
                for name in ("d02_run", "launch"):
                    sys.modules.pop(name, None)
                sys.modules.update(saved_modules)
            self.assertEqual(code, 1 if mismatches else 0)
            return raw.getvalue().decode("cp1252")

    def test_a_pass_prints_its_result_line_alone(self):
        self.assertEqual(self.play([]).splitlines(),
                         ["M600_D02_RUN_PASS script=smoke lane=chrome steps=3 mismatches=0"])

    def test_the_first_five_mismatches_follow_the_result_line_escaped_and_cut(self):
        mismatches = ["step 16: the frame does not say 'Compared a and b': ['\u25b8 draft']"] + [
            f"step {i}: problem {i} " + "x" * 300 for i in range(1, 8)]
        lines = self.play(mismatches).splitlines()
        self.assertEqual(lines[0], "M600_D02_RUN_FAIL script=smoke lane=chrome steps=3 mismatches=8")
        self.assertEqual(len(lines), 6)
        self.assertEqual(lines[1], "  step 16: the frame does not say 'Compared a and b': ['\\u25b8 draft']")
        self.assertTrue(lines[2].startswith("  step 1: problem 1 "))
        self.assertTrue(all(len(line) <= 202 for line in lines[1:]))
        self.assertTrue(lines[5].startswith("  step 4: problem 4 "))

    def test_capture_keeps_the_result_line_and_the_lines_after_it(self):
        code = (ROOT / "tools" / "cloud" / "windows" / "capture.ps1").read_text(encoding="utf-8")
        reason = code[code.index("function Get-Reason"):code.index("$Sha256 = ")]
        self.assertIn(".StartsWith('M600_D02_RUN_')", reason)
        self.assertIn("Select-Object -First 6 | ForEach-Object { Get-Safe \"$_\" }) -join ' | '", reason)
        self.assertIn('return (Get-Safe "$($lines[-1])")', reason)


@unittest.skipUnless(BASH, "needs bash (Git for Windows on Windows)")
class CostTests(unittest.TestCase):
    """cost.sh's arithmetic on its own."""

    def rate(self, *args: str) -> tuple[int, str]:
        harness = 'refuse() { echo "refused: $*" >&2; exit 2; }\nsource "$1"; shift\ncost_rate "$@"; echo "$COST_RATE_CENTS"\n'
        r = subprocess.run([BASH, "-c", harness, "cost", COST.as_posix(), *args], capture_output=True, timeout=60)
        return r.returncode, (r.stdout + r.stderr).decode()

    def test_rates(self):
        self.assertEqual(self.rate("windows", "c2d-standard-16", "none", "europe-west2-c"), (0, f"{RATE_WINDOWS_C2D}\n"))
        self.assertEqual(self.rate("windows", "n1-standard-8", "t4", "europe-west2-b"), (0, f"{RATE_WINDOWS_T4}\n"))
        self.assertEqual(self.rate("linux", "c2d-standard-16", "none", "europe-west2-c"), (0, f"{RATE_LINUX_C2D}\n"))
        self.assertEqual(self.rate("linux", "n1-standard-8", "none", "europe-west2-a"), (0, "55\n"))
        for args, words in ((("windows", "c2d-standard-16", "t4", "europe-west2-c"), "attaches only to an N1"),
                            (("windows", "n2-standard-8", "none", "europe-west2-c"), "not in the price table"),
                            (("macos", "c2d-standard-16", "none", "europe-west2-c"), "operating system macos"),
                            (("windows", "c2d-standard-16", "none", "europe-west2"), "outside europe-west2")):
            with self.subTest(args=args):
                code, out = self.rate(*args)
                self.assertEqual(code, 2)
                self.assertIn(words, out)
        text = COST.read_text(encoding="utf-8")
        self.assertIn("COST_TABLE_DATE=2026-12-06", text)
        self.assertIn("worst-case bound kept on the high side", text)


@unittest.skipUnless(BASH, "needs bash (Git for Windows on Windows)")
class SyntaxTests(unittest.TestCase):
    def test_scripts_parse(self):
        for script in (RUN, SETUP, WINDOWS, DEPLOY_KEY, COST):
            with self.subTest(script=script.name):
                r = subprocess.run([BASH, "-n", script.as_posix()], capture_output=True, timeout=60)
                self.assertEqual(r.returncode, 0, r.stderr)
                self.assertNotIn(b"\r\n", script.read_bytes())


class D03PathTests(unittest.TestCase):
    """Track E's runner package (integrator, 6 December 2026): defects in run.ps1's d03 path, one pin each."""

    def batches(self) -> str:
        return "\n".join(block(RUN_PS1.read_text(encoding="utf-8").splitlines(), "function Invoke-Batches",
                                "# --- private repository: end"))

    def test_a1_a_held_file_never_ends_the_run(self):
        # A lingering core can hold a file of a unit's out folder: the copy back is tolerant, like the probe's, and
        # logs each file it left out; DONE is still written.
        body = self.batches()
        copies = [line for line in body.splitlines() if "Copy-Item" in line]
        self.assertTrue(copies)
        for line in copies:
            self.assertIn("-ErrorAction SilentlyContinue -ErrorVariable copyErrors", line)
        self.assertIn('Log "batch $n unit $($u.id): not copied: $($e.Exception.Message)"', body)
        for line in body.splitlines():
            if "Remove-Item" in line or "Get-FileHash" in line or "Get-ChildItem" in line:
                self.assertIn("-ErrorAction SilentlyContinue", line, line)

    def test_a2_the_rerun_has_its_own_ledger_root(self):
        # The cap counts a unit's earlier attempts under one root that spans every launch of a suite. The acceptance
        # re-run plays its units under adr-d03/rerun/, so neither suite's attempts count against the other's.
        code = "\n".join(ps_code(RUN_PS1))
        self.assertEqual(code.count("$RunTree = 'run';"), 1)
        self.assertIn("$RunTree = 'run'; if ($P.suite -eq 'd03-rerun') { $RunTree = 'rerun' }", code)
        self.assertIn('$LedgerRoot = "$Private\\adr-d03\\$RunTree"', code)
        self.assertIn("'--ledger', $LedgerRoot", code)
        self.assertNotIn('"$Private\\adr-d03\\run', code, "no path names the run's tree directly")
        self.assertIn('$runDir = "$LedgerRoot\\$($P.run_id)"', code)
        self.assertIn('$runRel = "adr-d03/$RunTree/$($P.run_id)"', code)
        self.assertNotIn("adr-d03/run/$($P.run_id)", code)
        launcher = WINDOWS.read_text(encoding="utf-8")
        self.assertIn("adr-d03/$TREE/$RUN_ID/batch-<n>/", launcher)

    def test_a4_pushed_text_files_have_no_bom(self):
        # Windows PowerShell 5.1's Set-Content -Encoding UTF8 writes a BOM. DONE, summary.txt and a too-large note go
        # to the private repository and are written as UTF-8 without one.
        code = "\n".join(ps_code(RUN_PS1))
        self.assertIn("function Write-Utf8([string]$Path, [string[]]$Lines) { [IO.File]::WriteAllLines($Path, $Lines, "
                      "(New-Object Text.UTF8Encoding $false)) }", code)
        body = "\n".join(line for line in self.batches().splitlines() if not line.lstrip().startswith("#"))
        self.assertNotIn("Set-Content", body)
        self.assertIn('Write-Utf8 "$results\\summary.txt" (@($head) + $lines)', body)
        self.assertIn('Write-Utf8 "$batchDir\\DONE" @($head)', body)
        self.assertIn('Write-Utf8 "$($_.FullName).too-large.txt" @($note)', body)

    def test_a5_the_private_clone_keeps_lf(self):
        # Git for Windows defaults to core.autocrlf=true, which would check the agents' scripts out with CRLF and make
        # a record's script_sha256 differ from the pushed blob's. The private clone sets autocrlf=false in its own
        # config, before its checkout (git clone -c); nothing sets it globally, and the public clone is left alone.
        code = "\n".join(ps_code(RUN_PS1))
        self.assertIn("Invoke-Git @('clone', '--quiet', '--branch', 'main', '-c', 'core.autocrlf=false', $P.private_repo, "
                      "$Private) 'clone'", code)
        self.assertEqual(code.count("autocrlf"), 1)
        self.assertNotIn("autocrlf", STARTUP_PS1.read_text(encoding="utf-8"))

    def test_a6_a_not_built_unit_is_counted_apart_from_passed(self):
        # The driver exits 3 for a unit whose fixture is not built (solve_test.NOT_BUILT_EXIT): DONE and summary.txt
        # count it as "not built", neither passed nor failed, and it adds no failure.
        unit = "\n".join(block(ps_code(RUN_PS1), "function Invoke-Unit", "function Invoke-Report"))
        self.assertIn("if ($U.kind -eq 'solve' -and $code -eq 3) { return 'not built' }", unit)
        body = self.batches()
        self.assertIn("$passed = 0; $answered = 0; $notBuilt = 0; $notRun = 0; $failed = 0", body)
        self.assertIn("elseif ($result -eq 'not built') { $notBuilt++ }", body)
        self.assertIn('$head = "batch $n`: $($passed + $answered + $notBuilt + $notRun + $failed) units, $passed passed, '
                      '$answered answered, $notBuilt not built, $notRun not run, $failed failed or refused"', body)
        self.assertIn("NOT_BUILT_EXIT = 3", (ROOT / "renderer" / "shell" / "solve_test.py").read_text(encoding="utf-8"))


class D03RehearsalTests(unittest.TestCase):
    """Track E's runner package, B: the d03 suites rehearsed on a GitHub-hosted runner with no secret (static checks,
    and rehearsal_d03.py's own logic)."""

    def setUp(self):
        # Loaded without writing bytecode: a __pycache__ beside the VM's scripts would be read by the public-file scan.
        spec = importlib.util.spec_from_file_location("rehearsal_d03", REHEARSAL_D03)
        self.gen = importlib.util.module_from_spec(spec)
        kept, sys.dont_write_bytecode = sys.dont_write_bytecode, True
        try:
            spec.loader.exec_module(self.gen)
        finally:
            sys.dont_write_bytecode = kept
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)

    def tearDown(self):
        self.tmp.cleanup()

    def test_the_guard_is_one_definition_used_only_in_the_private_section(self):
        code = ps_code(RUN_PS1)
        text = "\n".join(code)
        rehearse = "\n".join(ps_code(REHEARSE_PS1))
        self.assertEqual(sum("$Rehearsal =" in line for line in code), 1)
        self.assertIn("$Rehearsal = (Test-Path -LiteralPath 'C:\\m600-rehearsal.on') -and (\"$($P.private_repo)\" -ceq "
                      "$RehearsalPrivate)", text)
        self.assertIn("$RehearsalMarker = 'C:\\m600-rehearsal.on'", rehearse)
        url = "'file:///C:/m600/rehearsal/private.git'"
        self.assertIn(f"$RehearsalPrivate = {url}", text)
        self.assertIn(f"$RehearsalPrivate = {url}", rehearse)
        raw = RUN_PS1.read_text(encoding="utf-8").splitlines()
        first = next(i for i, l in enumerate(raw) if l.startswith("# --- private repository: begin"))
        last = next(i for i, l in enumerate(raw) if l.startswith("# --- private repository: end"))
        for i, line in enumerate(code):
            if re.search(r"\$Rehearsal\b|\$RehearsalPrivate\b", line):
                self.assertTrue(first < i < last, f"run.ps1:{i + 1} uses the rehearsal guard outside the private section")
        # The guard waives three things and nothing else: the URL's shape check, the deploy key's read and (E-F13) a
        # window-lane reference failure after a failed warm-up, besides the warm-up's own stop. gcloud
        # appears only in Get-DeployKey, which is called once, in the guard's else branch.
        self.assertEqual([l.strip() for l in code if "$Rehearsal" in l and "$Rehearsal =" not in l and "RehearsalPrivate =" not in l],
                         ["if ($Rehearsal -and $WarmUpKind -eq 'failed' -and $u.lane -eq 'window') {",
                          "if ($Rehearsal) { Log 'rehearsal: a local bare repository stands in for the private one; no deploy key is read' }",
                          "if ($Rehearsal) { Log 'rehearsal: the warm-up failed (a runner with no GPU); the batches go on' }"])
        batches = "\n".join(block(code, "function Invoke-Batches", "Invoke-Git @('clone'"))
        branch = batches.split("if ($Rehearsal) {", 1)[1].split("\n  else {\n", 1)[1].split("\n  }\n", 1)[0]
        self.assertIn("if ($P.private_repo -cnotmatch", branch)
        self.assertIn("try { Get-DeployKey } catch", branch)
        self.assertEqual(sum("Get-DeployKey" in l for l in code if "function Get-DeployKey" not in l), 1)
        deploy = block(code, "function Get-DeployKey", "Log 'deploy key and pinned github.com host keys in place'")
        gcloud = [i for i, l in enumerate(code) if "gcloud" in l]
        start = code.index(deploy[0])
        self.assertTrue(gcloud)
        self.assertTrue(all(start <= i < start + len(deploy) for i in gcloud), "gcloud outside Get-DeployKey")

    def test_the_rehearsal_metadata_names_the_synthetic_list(self):
        rehearse = "\n".join(ps_code(REHEARSE_PS1))
        self.assertIn(f"$RehearsalSealedSha = '{self.gen.sealed_sha()}'", rehearse)
        self.assertIn(f"$RehearsalSealedPath = '{self.gen.SEALED_PATH}'", rehearse)
        extra = rehearse.split("if ($Suite -ne 'probe') {", 1)[1].split("\n}", 1)[0]
        for key, value in (("suite", "$Suite"), ("private-repo", "$RehearsalPrivate"), ("secret", "'rehearsal-no-secret'"),
                           ("sealed-path", "$RehearsalSealedPath"), ("sealed-sha256", "$RehearsalSealedSha")):
            self.assertIn(f"$Metadata['instance/attributes/m600-{key}'] = {value}", extra)
        self.assertIn("-RunId $RunId -Suite $Suite", rehearse)
        self.assertIn("'seed' { Initialize-Private }", rehearse)
        self.assertIn("if ($Phase -eq 'watch') { Step-Agent }", rehearse)
        # The seed's first push meets an empty repository: its pull may fail, and the push is still tried; a commit
        # whose push failed is pushed on the agent's next pass.
        send = "\n".join(block(ps_code(REHEARSE_PS1), "function Send-Agent", "throw \"the agent's push failed five times\""))
        self.assertLess(send.index("'pull', '--quiet', '--rebase', 'origin', 'main') }\n    catch {"), send.index("'push', '--quiet'"))
        self.assertIn("if ((Get-AgentAhead) -gt 0) { Send-Agent;", rehearse)
        self.assertIn("if ($suite -like 'd03-*') { return (Get-D03Verdict $Code) }", rehearse)
        copy = "\n".join(block(ps_code(REHEARSE_PS1), "function Copy-Inputs", "}"))
        self.assertNotIn("gcloud", copy)
        self.assertNotIn("secrets.", REHEARSAL_YML.read_text(encoding="utf-8"))
        yml = REHEARSAL_YML.read_text(encoding="utf-8")
        self.assertIn("fail-fast: false", yml)
        self.assertIn("mode: [probe, d03-run, d03-rerun, d03-reference]", yml)
        self.assertLess(yml.index("-Phase setup -AsSystem"), yml.index("-Phase seed"))
        self.assertLess(yml.index("-Phase seed"), yml.index("-Phase start"))

    def test_the_synthetic_list_is_stored_like_the_real_one(self):
        self.gen.seed(self.dir, "run", "rehearsal-1")
        text = (self.dir / self.gen.SEALED_PATH).read_text(encoding="ascii")
        self.assertEqual(text.count("\n"), 1)
        raw = gzip.decompress(base64.b64decode(text.strip()))
        self.assertEqual(hashlib.sha256(raw).hexdigest(), self.gen.sealed_sha())
        doc = json.loads(raw)
        self.assertTrue(all(row["id"].startswith("zz-synth-") for row in doc["defects"]))
        manifest = json.loads((self.dir / "adr-d03/run/rehearsal-1/batch-1/manifest.json").read_text(encoding="utf-8"))
        self.assertEqual([u["id"] for u in manifest["units"]], ["u01", "u02", "u03", "u04", "r01"])
        self.assertTrue((self.dir / "adr-d03/run/rehearsal-1/batch-1/READY").is_file())
        for path in self.dir.rglob("*"):
            if path.is_file() and path.name != Path(self.gen.SEALED_PATH).name:
                self.assertNotIn("zz-synth", path.read_text(encoding="utf-8"), path)
        self.gen.seed(self.dir / "re", "rerun", "rehearsal-2")
        self.assertTrue((self.dir / "re/adr-d03/rerun/rehearsal-2/batch-1/READY").is_file())

    def test_f8_the_reference_batch_is_well_formed_and_its_example_completes(self):
        # E-F8: the rehearsal plays a public reference batch, renderer/shell/d03_reference/, through solve_test.py as
        # run.ps1 does. Its manifest is a batch manifest of unsealed solve units, each script a unit script on a built
        # fixture; the example unit gives its fixture's answer, so it completes when it plays.
        units = self.gen.reference_units()
        self.assertTrue(units)
        # An empty or missing reference batch is a clear failure, never a pass.
        kept = self.gen.REFERENCE
        try:
            self.gen.REFERENCE = self.dir / "empty"
            self.gen.REFERENCE.mkdir()
            self.assertEqual(self.gen.check_reference(), ["the reference batch has no manifest.json: it is empty"])
            with self.assertRaises(ValueError):
                self.gen.seed(self.dir / "none", "run", "rehearsal-0", reference=True)
            (self.gen.REFERENCE / "manifest.json").write_text(json.dumps({"format": self.gen.BATCH_FORMAT, "batch": 1,
                                                                           "units": []}))
            self.assertIn("the reference batch lists no unit: it is empty", self.gen.check_reference())
        finally:
            self.gen.REFERENCE = kept
        for unit in units:
            self.assertEqual((unit["kind"], unit["sealed"]), ("solve", False))
        self.assertEqual(self.gen.check_reference(), [])
        root = self.dir / "ref"
        self.gen.seed(root, "run", "rehearsal-9", reference=True)
        batch = root / "adr-d03/run/rehearsal-9/batch-1"
        manifest = json.loads((batch / "manifest.json").read_text(encoding="utf-8"))
        self.assertEqual(manifest["format"], self.gen.BATCH_FORMAT)
        self.assertEqual([u["id"] for u in manifest["units"]], [u["id"] for u in units])
        self.assertTrue((batch / "READY").is_file() and (root / self.gen.SEALED_PATH).is_file())
        # The verdict: every unit played and completed, none not run, every dump names its steps (E-F3).
        run = root / "adr-d03/run/rehearsal-9"
        head = f"batch 1: {len(units)} units, {len(units)} passed, 0 answered, 0 not built, 0 not run, 0 failed or refused"
        (batch / "DONE").write_text(head + "\n", encoding="utf-8")
        (batch / "results").mkdir()
        (batch / "results" / "summary.txt").write_text(head + "\n", encoding="utf-8")
        for unit in units:
            out = batch / "results" / unit["id"] / "out"
            (out / "unit").mkdir(parents=True)
            (out / "solve-test.json").write_text(json.dumps({"status": "played", "completed": True}), encoding="utf-8")
            (out / "unit" / "dumps.jsonl").write_text(json.dumps({"do": "start", "since": []}) + "\n", encoding="utf-8")
        (run / "END").write_text("end\n", encoding="utf-8")
        (run / "report.json").write_text("{}", encoding="utf-8")
        (run / "report-judged.json").write_text("{}", encoding="utf-8")
        self.write_gate(run)
        (self.dir / "logs").mkdir(exist_ok=True)
        self.assertEqual(self.gen.reference_verdict(root, "run", "rehearsal-9", 0), [])
        first = batch / "results" / units[0]["id"] / "out"
        for change, words in ((lambda: (first / "solve-test.json").write_text('{"status": "not_run"}'), "not run"),
                              (lambda: (first / "solve-test.json").write_text('{"status": "played", "completed": false}'),
                               "did not complete"),
                              (lambda: (first / "unit" / "dumps.jsonl").write_text('{"do": "start"}\n'), "since")):
            with self.subTest(words=words):
                kept = {p: p.read_text(encoding="utf-8") for p in (first / "solve-test.json", first / "unit" / "dumps.jsonl")}
                change()
                self.assertTrue(any(words in line for line in self.gen.reference_verdict(root, "run", "rehearsal-9", 0)))
                for path, text in kept.items():
                    path.write_text(text, encoding="utf-8")
        self.assertTrue(self.gen.reference_verdict(root, "run", "rehearsal-9", 1))

    def fake_run(self, tree: str = "run") -> Path:
        """What run.ps1 leaves on main after batch-1, batch-2 and END, as the rehearsal expects it."""
        root = self.dir / "main"
        self.gen.seed(root, tree, "rehearsal-1")
        run = root / "adr-d03" / tree / "rehearsal-1"
        one = run / "batch-1"
        head = "batch 1: 5 units, 1 passed, 0 answered, 1 not built, 0 not run, 3 failed or refused"
        lines = [head, "u01 solve 41 s: pass", "u02 solve 2 s: not built", "u03 solve 44 s: fail: exit 1",
                 "u04 solve 60 s: fail: exit 1", "r01 reach 0 s: refused: the unit could not start"]
        (one / "results").mkdir()
        (one / "results" / "summary.txt").write_text("\n".join(lines) + "\n", encoding="utf-8")
        (one / "DONE").write_text(head + "\n", encoding="utf-8")
        for unit in ("u01", "u02", "u03", "u04"):
            folder = one / "results" / unit
            (folder / "out").mkdir(parents=True)
            sha = hashlib.sha256((one / "scripts" / f"{unit}.json").read_bytes()).hexdigest()
            status = "not_built" if unit == "u02" else "played"
            (folder / "out" / "solve-test.json").write_text(json.dumps({"status": status, "script_sha256": sha}), encoding="utf-8")
            (folder / "unit.log").write_text("M600_D03_UNIT\n", encoding="utf-8")
            (folder / "unit.log.err").write_text("", encoding="utf-8")
        two = run / "batch-2"
        self.gen.batch2(root, tree, "rehearsal-1")
        (two / "results").mkdir()
        (two / "results" / "summary.txt").write_text("batch 2: 1 units, 0 passed, 0 answered, 0 not built, 0 not run, 1 failed or refused\n"
                                                     "refused: format is not m600-d03-batch/1\n", encoding="utf-8")
        (two / "DONE").write_text("batch 2: 1 units, 0 passed, 0 answered, 0 not built, 0 not run, 1 failed or refused\n", encoding="utf-8")
        self.gen.end(root, tree, "rehearsal-1")
        (run / "report.json").write_text(json.dumps({"defects": {"planted": ["zz-synth-1"]}}), encoding="utf-8")
        (run / "report-judged.json").write_text("{}", encoding="utf-8")  # E-F5: the agent's judged.json, then this
        self.write_gate(run)
        (self.dir / "logs").mkdir(exist_ok=True)
        (self.dir / "logs" / "run.log").write_text("unit r01 not started: J0 reach inputs were not uploaded to "
                                                   "inputs/j0-reach/\nEND found: the run is over\n", encoding="utf-8")
        return root

    def write_gate(self, run: Path, results: dict | None = None) -> None:
        """REFERENCE as run.ps1's gate pushes it (E-F13): every reference unit passed, unless results says otherwise."""
        units = self.gen.reference_units()
        lines = [f"{u['id']} {u['profile']}/{u['fixture']} {u['lane']} 40 s: {(results or {}).get(u['id'], 'pass')}"
                 for u in units]
        passed = sum(line.endswith(": pass") for line in lines)
        not_run = sum(line.endswith(": not run") for line in lines)
        (run / "REFERENCE").write_text("\n".join([f"reference: {len(units)} units, {passed} passed, {not_run} not run"]
                                                 + lines) + "\n", encoding="utf-8")

    def judge(self, root: Path, code: int = 1, tree: str = "run") -> list[str]:
        return self.gen.verdict(root, tree, "rehearsal-1", code, self.dir / "logs", [self.dir / "temp"], self.dir / "key")

    def test_the_verdict_passes_a_run_that_went_as_it_must(self):
        for tree in ("run", "rerun"):
            with self.subTest(tree=tree):
                root = self.fake_run(tree)
                self.assertEqual(self.judge(root, tree=tree), [])
                shutil.rmtree(root)

    def test_the_verdict_names_each_thing_that_went_wrong(self):
        root = self.fake_run()
        one = root / "adr-d03/run/rehearsal-1/batch-1"
        cases = [
            (lambda: None, 0, "the watch ended with 0"),
            (lambda: (one / "DONE").write_text("\ufeff" + (one / "DONE").read_text(encoding="utf-8"), encoding="utf-8"), 1, "BOM"),
            (lambda: (one / "results/u03/unit.log").unlink(), 1, "u03/unit.log is missing"),
            (lambda: (root / "adr-d03/run/rehearsal-1/batch-3").mkdir(), 1, "a batch-3 exists"),
            (lambda: (self.dir / "logs" / "run.log").write_text("zz-synth-1\n", encoding="utf-8"), 1, "names a synthetic defect"),
            (lambda: (self.dir / "temp").mkdir() or (self.dir / "temp" / "m600-abc.json").write_text("{}"), 1, "TEMP keeps"),
            (lambda: (self.dir / "key").mkdir() or (self.dir / "key" / "id_ed25519").write_text("k"), 1, "deploy key file"),
            (lambda: (one / "results/u01/out/solve-test.json").write_text('{"script_sha256": "00"}'), 1, "another script_sha256"),
            (lambda: (root / "adr-d03/run/rehearsal-1/END").unlink(), 1, "END is missing"),
        ]
        for change, code, words in cases:
            with self.subTest(words=words):
                shutil.rmtree(root)
                for name in ("logs", "temp", "key"):
                    shutil.rmtree(self.dir / name, ignore_errors=True)
                root = self.fake_run()
                one = root / "adr-d03/run/rehearsal-1/batch-1"
                change()
                bad = self.judge(root, code)
                self.assertTrue(any(words in line for line in bad), bad)

    def test_f13_run_ps1_plays_the_reference_gate_before_any_batch(self):
        # E-F13: the window lane failed on the rehearsal's runner (no GPU), so it can only be proved on the VM. After
        # STARTED is pushed and before batch-1 is polled for, run.ps1 plays every unit of the public reference batch
        # at the run's commit, outside the work tree, and stops the suite with 40 when one fails.
        code = ps_code(RUN_PS1)
        text = "\n".join(code)
        gate = "\n".join(block(code, "function Invoke-ReferenceGate", "function Push-Stopped"))
        batches = "\n".join(block(code, "function Invoke-Batches", "Log \"waiting for $batchRel/READY\""))
        self.assertLess(batches.index('Push-Private "adr-d03 run $($P.run_id): started"'),
                        batches.index("$gate = Invoke-ReferenceGate $runDir $runRel"))
        self.assertIn("if ($gate -ne 0) { return $gate }", batches)
        self.assertEqual(sum("Invoke-ReferenceGate $" in l for l in code), 1)
        self.assertIn('$RefRoot = "$Root\\refcheck"', text)
        self.assertIn('$refDir = "$Repo\\renderer\\shell\\d03_reference"', gate)
        self.assertIn('$manifest = Get-Content -Raw -LiteralPath "$refDir\\manifest.json"', gate)
        self.assertIn("$reason = Test-Manifest $manifest 1", gate)  # an empty or malformed manifest fails closed
        self.assertIn("if ($u.kind -ne 'solve' -or $u.sealed)", gate)
        self.assertIn("} catch { $reason = 'manifest.json is missing or unreadable' }", gate)
        # A fresh folder each time, a fresh empty ledger, and the allowlist's solve form with the unit's own lane.
        self.assertLess(gate.index("Remove-Item -LiteralPath $RefRoot -Recurse -Force"), gate.index("Invoke-Program"))
        self.assertIn('New-Item -ItemType Directory -Force -Path "$RefRoot\\ledger"', gate)
        self.assertIn("$argv = @('-B', 'renderer\\shell\\solve_test.py', '--unit', \"$($u.profile)/$($u.fixture)\", "
                      "'--script', $script,\n                    '--out', $out, '--lane', $u.lane, '--ledger', "
                      "\"$RefRoot\\ledger\")", gate)
        self.assertIn('$out = "$RefRoot\\$($u.id)\\out"', gate)
        self.assertNotIn("$Root\\work", gate)
        self.assertNotIn("$LedgerRoot", gate)
        self.assertNotIn("--defects", gate)
        # The pass rule: exit 0, completed true, "since" on every dump line.
        self.assertIn('if ($code -ne 0) { $why = "exit $code" } else { $why = Test-ReferenceRun $out }', gate)
        run = "\n".join(block(code, "function Test-ReferenceRun", "return $null"))
        self.assertIn("$done = $record.PSObject.Properties['completed']", run)
        self.assertIn("if ($null -eq $done -or $done.Value -ne $true) { return 'it did not complete' }", run)
        self.assertIn("""foreach ($line in $dumps) { if ($line -notmatch '"since"\\s*:') {""", run)
        self.assertIn("if ($dumps.Count -eq 0) { return 'it wrote no dump' }", run)
        # REFERENCE: its head and one line per unit, in the log and pushed; nothing else is pushed; 40 after the push.
        self.assertIn("$lines.Insert(0, ('reference: {0} units, {1} passed, {2} not run' -f $units.Count, $passed, $notRun))",
                      gate)
        self.assertIn("$lines.Add(('{0} {1}/{2} {3} {4} s: {5}' -f $u.id, $u.profile, $u.fixture, $u.lane, "
                      "[int]$watch.Elapsed.TotalSeconds, $result))", gate)
        self.assertIn('Write-Utf8 "$Logs\\reference.txt" $lines.ToArray()', gate)
        self.assertEqual([l.strip() for l in gate.splitlines() if "Push-Private" in l],
                         ['Push-Private "adr-d03 run $($P.run_id): the reference gate" @("$RunRel/REFERENCE")'])
        self.assertIn("Add-Failure 'REFERENCE not pushed'; return 34", gate)
        self.assertLess(gate.index("Push-Private"), gate.index("return 40"))
        self.assertLess(gate.index("Push-Private"), gate.index('Add-Failure "the reference batch failed: no batch played'))
        # The rehearsal alone, after a failed warm-up, excuses a window-lane failure; a chrome-lane failure counts.
        self.assertIn("if ($Rehearsal -and $WarmUpKind -eq 'failed' -and $u.lane -eq 'window') {", gate)
        header = RUN_PS1.read_text(encoding="utf-8")
        self.assertIn("# 40 the reference batch failed: no batch played (E-F13; REFERENCE names each unit)", header)
        self.assertIn("then plays the reference gate (E-F13)", header)

    def test_r_m1_an_early_stop_after_started_pushes_stopped(self):
        # R-M1: a warm-up stop (37) came before the key, the clone and STARTED, so nothing reached the private
        # repository. The key, the clone and STARTED now come first, and a stop with 37 or 50 pushes STOPPED, one
        # line with the code and the failure line, best effort: a failed push keeps the code.
        code = ps_code(RUN_PS1)
        stopped = "\n".join(block(code, "function Push-Stopped", "} catch { Log \"pushing STOPPED"))
        self.assertIn('Write-Utf8 "$RunDir\\STOPPED" @("$Code $Line")', stopped)
        self.assertIn('Push-Private "adr-d03 run $($P.run_id): stopped with $Code" @("$RunRel/STOPPED")', stopped)
        self.assertIn("} catch { Log \"pushing STOPPED: $($_.Exception.Message)\" }", stopped)
        self.assertNotIn("return", stopped)
        self.assertNotIn("Add-Failure", stopped)
        batches = "\n".join(block(code, "function Invoke-Batches", "Log 'END found: the run is over'"))
        whole = "\n".join(block(code, "function Invoke-Batches", "Log \"batch $n is ready, but the cap is within 30 minutes"))
        order = ["Get-DeployKey", "Invoke-Git @('clone'", 'Push-Private "adr-d03 run $($P.run_id): started"',
                 "if ($WarmUpKind -eq 'failed') {", "$gate = Invoke-ReferenceGate"]
        self.assertEqual(order, sorted(order, key=batches.index))
        calls = [l.strip() for l in whole.splitlines() if "Push-Stopped" in l]
        self.assertEqual(len(calls), 3)
        self.assertTrue(all(l.endswith("return 37") or l.endswith("return 50") for l in calls), calls)
        self.assertEqual(sum("Push-Stopped $runDir $runRel 50 $line; return 50" in l for l in calls), 2)
        self.assertNotIn("return 37", batches[:batches.index('Push-Private "adr-d03 run $($P.run_id): started"')])
        header = RUN_PS1.read_text(encoding="utf-8")
        self.assertIn("A stop with 37 or 50 after STARTED also pushes adr-d03/<tree>/<run-id>/STOPPED", header)

    def test_the_suites_status_holds_only_an_exit_code(self):
        # The reference rehearsal of 370b6854 ended with 35: the unit loop read each record's status into $status, the
        # suite's own exit status, so a batch with no failure returned 'played' and exit_code held no number. On the
        # VM a clean run would have ended the same way. $status takes only 0, 1 and the codes the report returns.
        code = ps_code(RUN_PS1)
        batches = block(code, "function Invoke-Batches", "if ($failed -gt 0) { $status = 1 }")
        sets = [l.strip() for l in batches if re.search(r"\$status\s*=[^=]", l)]
        self.assertEqual(sets, ["$status = 0", "if ($reported -ne 0) { $status = $reported }",
                                "if ($judgedCode -ne 0) { $status = $judgedCode }", "if ($failed -gt 0) { $status = 1 }"])
        loop = "\n".join(batches)
        self.assertIn("try { $recordStatus = (Get-Content -Raw -LiteralPath $record | ConvertFrom-Json).status } catch { }",
                      loop)
        self.assertIn("if ($recordStatus -eq 'started') {", loop)

    def test_f_5_a_reference_unit_not_run_goes_on_and_excused_units_reach_the_summary(self):
        # F-5 (Fable, gate 6): a reference unit whose state fixture is not built (the driver exits 4) is not run, as
        # E-F4 says: logged, counted in REFERENCE, and the run goes on. On the free runner, a window-lane unit excused
        # for want of a GPU is listed with its real status in the job summary, not only in the log.
        code = ps_code(RUN_PS1)
        gate = "\n".join(block(code, "function Invoke-ReferenceGate", "function Push-Stopped"))
        self.assertIn("if ($code -eq 4) { $notRun++; $result = 'not run'; Log \"reference $($u.id) not run: its state "
                      "fixture is not built on this machine\" }", gate)
        self.assertIn("$lines.Insert(0, ('reference: {0} units, {1} passed, {2} not run' -f $units.Count, $passed, $notRun))",
                      gate)
        units = self.gen.reference_units()
        window = next(u for u in units if u["lane"] == "window")
        chrome = next(u for u in units if u["lane"] == "chrome")
        root = self.fake_run()
        run = root / "adr-d03/run/rehearsal-1"
        self.write_gate(run, {window["id"]: "fail: exit 1", chrome["id"]: "not run"})
        bad = self.judge(root)
        self.assertTrue(any(f"{chrome['id']} (chrome lane) did not pass: not run" in line for line in bad), bad)
        self.write_gate(run, {window["id"]: "not run"})
        log = self.dir / "logs" / "run.log"
        log.write_text(log.read_text(encoding="utf-8") + self.gen.NO_GPU + "\n", encoding="utf-8")
        self.assertEqual(self.judge(root), [])
        self.assertEqual(self.gen.excused(root, "run", "rehearsal-1", self.dir / "logs"),
                         [f"{window['id']} {window['profile']}/{window['fixture']} (window lane): not checked here: no GPU; "
                          "the VM's reference gate plays it. Here, the gate: not run"])
        self.assertEqual(self.gen.excused(root, "run", "rehearsal-1", self.dir / "none"), [])
        workflow = (ROOT / ".github" / "workflows" / "cloud-rehearsal.yml").read_text(encoding="utf-8")
        for name in ("excused.txt", "reference.txt"):
            self.assertIn(f"'{name}'", workflow[workflow.index("GITHUB_STEP_SUMMARY") - 2000:])
        generator = (ROOT / "tools" / "cloud" / "windows" / "rehearsal_d03.py").read_text(encoding="utf-8")
        self.assertIn('(args.logs / "excused.txt").write_text', generator)

    def test_the_rehearsals_judged_file_covers_every_played_attempt(self):
        # A judged file must cover every played attempt (Fable's gate-6 minors), so the rehearsal's agent gives each
        # one a neutral verdict; the driver's report accepts it, and refuses one with an attempt left out.
        sys.path.insert(0, str(ROOT / "renderer" / "shell"))
        try:
            import solve_test
        finally:
            sys.path.remove(str(ROOT / "renderer" / "shell"))
        self.assertEqual(self.gen.RECORD_FORMAT, solve_test.RECORD_FORMAT)
        root = self.fake_run()
        run = root / "adr-d03/run/rehearsal-1"
        for unit, status in (("u01", "played"), ("u02", "not_built"), ("u03", "failed"), ("u04", "played")):
            path = run / "batch-1" / "results" / unit / "out" / "solve-test.json"
            record = {"format": solve_test.RECORD_FORMAT, "unit": f"novice/{unit}", "profile": "novice", "key": unit,
                      "attempt": 1, "status": status, "fixture": "lv5-wanted"}
            path.write_text(json.dumps(record), encoding="utf-8")
        self.gen.judged(root, "run", "rehearsal-1")
        doc = json.loads((run / "judged.json").read_text(encoding="utf-8"))
        self.assertEqual(sorted(doc["units"]), ["novice/u01#1", "novice/u03#1", "novice/u04#1"])
        self.assertTrue(all(v == {"found": [], "false_alarms": 0} for v in doc["units"].values()))

    def test_f13_a_reference_record_is_in_no_real_units_attempt_count(self):
        # E-F13: the reference keys are the real units' keys. Under C:\m600\refcheck, a reference record is outside
        # what nearby() scans for a real unit (its out folder's parent and C:\m600\work); under the work tree it
        # would have counted as an attempt.
        sys.path.insert(0, str(ROOT / "renderer" / "shell"))
        try:
            import solve_test
        finally:
            sys.path.remove(str(ROOT / "renderer" / "shell"))
        root = self.dir / "m600"
        ledger = root / "private" / "adr-d03" / "run"
        ledger.mkdir(parents=True)
        key = solve_test.unit_key("novice", "lv3-residual", None, False)
        record = json.dumps({"format": solve_test.RECORD_FORMAT, "key": key, "status": "played"})
        real = root / "work" / "batch-1" / "u01" / "out"
        for where, counted in ((root / "refcheck" / "ref01" / "out", 0), (root / "work" / "refcheck" / "ref01" / "out", 1)):
            with self.subTest(where=str(where.relative_to(root))):
                where.mkdir(parents=True)
                (where / "solve-test.json").write_text(record, encoding="utf-8")
                self.assertEqual(solve_test.attempts(real, key, [ledger]), counted)
                shutil.rmtree(where.parents[1])

    def test_f13_the_verdicts_read_the_reference_gate(self):
        # E-F13: d03-run and d03-rerun need REFERENCE with every chrome-lane unit passed; a window-lane unit fails
        # nothing only on a runner whose warm-up failed. The reference mode reports that unit as not checked here.
        units = self.gen.reference_units()
        window = [u["id"] for u in units if u["lane"] == "window"]
        chrome = [u["id"] for u in units if u["lane"] == "chrome"]
        self.assertTrue(window and chrome)
        root = self.fake_run()
        run = root / "adr-d03/run/rehearsal-1"
        log = self.dir / "logs" / "run.log"
        gpu_less = log.read_text(encoding="utf-8") + self.gen.NO_GPU + "\n"
        cases = [({}, False, None), ({window[0]: "fail: exit 1"}, True, None),
                 ({window[0]: "fail: exit 1"}, False, f"{window[0]} (window lane) did not pass"),
                 ({chrome[0]: "fail: it did not complete"}, True, f"{chrome[0]} (chrome lane) did not pass"),
                 ("missing", False, "REFERENCE was not pushed")]
        for results, no_gpu, words in cases:
            with self.subTest(results=results, no_gpu=no_gpu):
                if results == "missing":
                    (run / "REFERENCE").unlink()
                else:
                    self.write_gate(run, results)
                if no_gpu:
                    log.write_text(gpu_less, encoding="utf-8")
                bad = self.judge(root)
                if words is None:
                    self.assertEqual(bad, [])
                else:
                    self.assertTrue(any(words in line for line in bad), bad)
                shutil.rmtree(root)
                shutil.rmtree(self.dir / "logs")
                root = self.fake_run()
                run = root / "adr-d03/run/rehearsal-1"
        # The reference mode: with no GPU, the window unit's failed play fails nothing, the watch may end 1 for it,
        # and it is reported as not checked here; with a GPU it fails the verdict.
        ref = self.dir / "ref"
        self.gen.seed(ref, "run", "rehearsal-9", reference=True)
        run = ref / "adr-d03/run/rehearsal-9"
        batch = run / "batch-1"
        n = len(units)
        (batch / "DONE").write_text(f"batch 1: {n} units, {n - 1} passed, 0 answered, 0 not built, 0 not run, "
                                    "1 failed or refused\n", encoding="utf-8")
        for unit in units:
            out = batch / "results" / unit["id"] / "out"
            (out / "unit").mkdir(parents=True)
            done = unit["lane"] == "chrome"
            (out / "solve-test.json").write_text(json.dumps({"status": "played" if done else "failed",
                                                             "completed": done}), encoding="utf-8")
            (out / "unit" / "dumps.jsonl").write_text(json.dumps({"do": "start", "since": []}) + "\n" if done else "",
                                                      encoding="utf-8")
        for name in ("END", "report.json", "report-judged.json"):
            (run / name).write_text("{}", encoding="utf-8")
        self.write_gate(run, {window[0]: "fail: exit 1"})
        logs = self.dir / "ref-logs"
        logs.mkdir()
        self.assertTrue(self.gen.reference_verdict(ref, "run", "rehearsal-9", 1, logs))
        (logs / "run.log").write_text(self.gen.NO_GPU + "\n", encoding="utf-8")
        self.assertEqual(self.gen.reference_verdict(ref, "run", "rehearsal-9", 1, logs), [])
        self.assertEqual(self.gen.reference_verdict(ref, "run", "rehearsal-9", 0, logs), [])
        self.assertEqual(self.gen.not_checked(logs), [f"{window[0]} not checked here: no GPU; the VM's reference gate plays it"])
        self.assertEqual(self.gen.not_checked(self.dir / "none"), [])
        self.assertTrue(self.gen.reference_verdict(ref, "run", "rehearsal-9", 2, logs))
        self.write_gate(run, {chrome[0]: "fail: exit 1"})
        self.assertTrue(any("REFERENCE" in line for line in self.gen.reference_verdict(ref, "run", "rehearsal-9", 1, logs)))

    def test_a7_every_suite_warms_up_once_unscored(self):
        # The T4 probe of 6 December 2026 failed its first, cold smoke run only because the window held the foreground
        # past five seconds. Every suite now starts with one unscored warm-up launch in the window lane.
        code = ps_code(RUN_PS1)
        text = "\n".join(code)
        warm = "\n".join(block(code, "function Invoke-WarmUp", 'return "$code/$seconds"'))
        self.assertIn("$out = \"$Root\\work\\warm-up\"", warm)
        self.assertIn("Invoke-Program $Py @('-B', 'renderer\\shell\\d02_run.py', '--script', 'smoke', '--out', $out) "
                      "\"$Logs\\warm-up.log\" 10", warm)
        self.assertIn('Log "warm-up: exit $code after $seconds s ($($script:WarmUpKind))"', warm)
        for word in ("$Private", "$LedgerRoot", "Add-Failure", "$passed", "probe-smoke", "solve_test", "batch"):
            self.assertNotIn(word, warm, f"the warm-up touches {word}")
        # One call, after the desktop and before both the probe's scored runs and the first batch.
        self.assertEqual(sum("Invoke-WarmUp" in l and "function" not in l for l in code), 1)
        main = text[text.index("    if ($desktop) {"):]
        self.assertLess(main.index("$WarmUp = Invoke-WarmUp"), main.index("Invoke-Probe $desktop"))
        self.assertLess(main.index("$WarmUp = Invoke-WarmUp"), main.index("Invoke-Batches"))
        # In the probe it reaches the PROBE line's warmup field only: seconds and result stay the two scored runs'.
        probe = "\n".join(block(code, "function Invoke-Probe", "return 1"))
        self.assertEqual(probe.count("$WarmUp"), 1)
        self.assertIn("desktop={5} warmup={6}' -f $adapter, $dcomp, $result, ($seconds -join ','), $fps, $Desktop, $WarmUp", probe)
        self.assertIn("foreach ($n in 1, 2) {", probe)
        self.assertEqual([l.strip() for l in code if re.search(r"\$WarmUp\b", l) and "PROBE" not in l],
                         ["$WarmUp = 'none'", "$line = \"warm-up: $WarmUp, not the foreground rule\"",
                          "$WarmUp = Invoke-WarmUp"])

    def test_q9_a_warm_up_that_fails_for_another_reason_stops_the_batches(self):
        # CS Q9: a foreground-only mismatch goes on; any other failure of the warm-up stops a d03 suite with 37 before
        # its first batch. The warm-up's result goes beside the report as warm-up.json, pushed with it.
        code = ps_code(RUN_PS1)
        text = "\n".join(code)
        warm = "\n".join(block(code, "function Invoke-WarmUp", 'return "$code/$seconds"'))
        self.assertIn("$Foreground = 'the foreground changed during the first five seconds'", text)
        self.assertIn("$mismatches = @((Get-Content -Raw -LiteralPath \"$out\\d02-run.json\" | ConvertFrom-Json).mismatches)", warm)
        self.assertIn("if ($mismatches.Count -eq 1 -and $mismatches[0] -eq $Foreground) { $script:WarmUpKind = 'foreground' }", warm)
        batches = "\n".join(block(code, "function Invoke-Batches", "Log \"waiting for $batchRel/READY\""))
        stop = "Add-Failure $line; Push-Stopped $runDir $runRel 37 $line; return 37"
        self.assertIn("if ($WarmUpKind -eq 'failed') {", batches)
        self.assertIn("$line = \"warm-up: $WarmUp, not the foreground rule\"", batches)
        self.assertIn(stop, batches)
        # R-M1: after STARTED (so the stop is seen in the private repository) and before the gate and the first batch.
        self.assertLess(batches.index('Push-Private "adr-d03 run $($P.run_id): started"'), batches.index(stop))
        self.assertLess(batches.index(stop), batches.index("$gate = Invoke-ReferenceGate"), "the stop comes before the gate")
        # Only the rehearsal's runner, which has no GPU, goes on; the log says so.
        self.assertIn("if ($Rehearsal) { Log 'rehearsal: the warm-up failed (a runner with no GPU); the batches go on' }", batches)
        self.assertIn("37\n# the warm-up failed for a reason other than the foreground rule", RUN_PS1.read_text(encoding="utf-8"))
        report = "\n".join(block(code, "function Invoke-Report", "return 0"))
        self.assertLess(report.index("warm-up.json"), report.index("'--report'"))
        self.assertIn('@("$RunRel/report.json", "$RunRel/warm-up.json")', report)

    def test_q10_the_d03_suites_need_only_the_vms_desktop(self):
        # CS Q10: the d03 suites play a 1880x1080 window (solve_test.py), so their desktop minimum is the VM's
        # 1920x1200; the probe keeps params.json's desktop_min (2000x1200), and only the rehearsal lowers that.
        code = ps_code(RUN_PS1)
        text = "\n".join(code)
        self.assertIn("$D03Desktop = '1920x1200'", text)
        self.assertIn("$minWidth = [int]$min.Groups[1].Value; $minHeight = [int]$min.Groups[2].Value", text)
        lower = "if ($P.suite -like 'd03-*') { $minWidth = [Math]::Min($minWidth, $d03[0]); $minHeight = [Math]::Min($minHeight, $d03[1]) }"
        self.assertIn(lower, text)
        self.assertLess(text.index("$minWidth = [int]$min.Groups[1].Value"), text.index(lower))
        self.assertLess(text.index(lower), text.index("$desktop = Set-Resolution $minWidth $minHeight"))
        self.assertIn("$p.desktop_min = '2000x1200'", "\n".join(ps_code(STARTUP_PS1)))

    def test_the_run_defaults_to_list_2_as_fable_bound_it(self):
        # Fable bound list 2 at CS and rebound it for M1's practice units: the run's default is defects-2-bound-b.
        # The unbound list 2 and the first bound list are named only here, as never the default.
        launcher = WINDOWS.read_text(encoding="utf-8")
        self.assertIn(f'SEALED_PATH="${{SEALED_PATH:-{SEALED_2_PATH}}}"', launcher)
        self.assertIn(f'SEALED_SHA256="${{SEALED_SHA256:-{SEALED_2}}}"', launcher)
        self.assertIn(f"default {SEALED_2_PATH}", RUN_PS1.read_text(encoding="utf-8"))
        readme = (ROOT / "tools" / "cloud" / "README.md").read_text(encoding="utf-8")
        self.assertIn(f"`{SEALED_2_PATH}`, by default", readme)
        self.assertNotIn("defects-2.json.gz.b64", readme)
        for path in sorted((ROOT / "tools" / "cloud").rglob("*")) + [ROOT / ".github" / "workflows" / "cloud-rehearsal.yml"]:
            if path.is_file() and path.suffix in (".sh", ".ps1", ".py", ".yml", ".json"):
                text = path.read_text(encoding="utf-8")
                for digest in NOT_THE_DEFAULT:
                    with self.subTest(path=path.name, digest=digest[:8]):
                        self.assertNotIn(digest, text)
                self.assertNotIn("defects-2.json.gz.b64", text, path.name)

    def test_the_sealed_decode_leaves_no_file_and_names_no_digest(self):
        # The runner read of 156bfa20: a decode that throws part way left the partial temporary file, as the caller's
        # $sealed was still null; and a mismatch named the decoded file's SHA-256, which reached the unit's status and
        # the log. Get-SealedFile deletes its file on any failure, and its mismatch message is fixed.
        code = ps_code(RUN_PS1)
        sealed = "\n".join(block(code, "function Get-SealedFile", "return $target"))
        self.assertIn("} catch { Remove-Item -LiteralPath $target -Force -ErrorAction SilentlyContinue; throw }", sealed)
        guarded = sealed[sealed.index("$target = Join-Path"):sealed.index("} catch { Remove-Item -LiteralPath $target")]
        for step in ("[IO.File]::Create($target)", "$gzip.CopyTo($out)", "Get-FileHash", "throw 'the decoded sealed list does not have the SHA-256 that the launch named'"):
            self.assertIn(step, guarded)
        self.assertNotIn("$digest,", sealed)
        self.assertNotRegex(sealed, r"throw \"[^\"]*\$digest")

    def test_the_vm_never_sets_rehearsal_so_a_failed_warm_up_always_stops_it(self):
        # The integrator's conditions on the third waiver (6 December 2026): it applies only under $Rehearsal, on the
        # free runner with no GPU, and never on the VM. $Rehearsal needs both the marker and the file URL. No file the
        # VM runs creates the marker, which only rehearse.ps1 writes, and the launcher builds only a GitHub SSH URL.
        marker, url = "m600-rehearsal.on", "file:///C:/m600/rehearsal/private.git"
        for path in (STARTUP_PS1, WINDOWS):
            text = path.read_text(encoding="utf-8")
            self.assertNotIn(marker, text, path.name)
            self.assertNotIn("file:", text, path.name)
        launcher = WINDOWS.read_text(encoding="utf-8")
        self.assertIn('PRIVATE_URL="git@github.com:$PRIVATE_REPO.git"', launcher)
        self.assertIn('[[ "$PRIVATE_REPO" =~ ^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$ ]]', launcher)
        run = "\n".join(ps_code(RUN_PS1))
        self.assertEqual(sum(marker in line for line in ps_code(RUN_PS1)), 1)
        self.assertIn(f"$Rehearsal = (Test-Path -LiteralPath 'C:\\{marker}') -and", run)
        self.assertNotRegex(run, r"Set-Content[^\n]*" + re.escape(marker))
        self.assertIn("Set-Content -LiteralPath $RehearsalMarker", "\n".join(ps_code(REHEARSE_PS1)))
        # So on the VM the else branch always runs: a warm-up that is not foreground-only stops the suite with 37,
        # and the rehearsal's own branch only logs.
        batches = "\n".join(block(ps_code(RUN_PS1), "function Invoke-Batches", "Log \"waiting for $batchRel/READY\""))
        waiver = batches[batches.index("if ($WarmUpKind -eq 'failed') {"):]
        waiver = waiver[:waiver.index("return 37") + len("return 37")]
        self.assertEqual([line.strip() for line in waiver.splitlines()[1:]],
                         ["if ($Rehearsal) { Log 'rehearsal: the warm-up failed (a runner with no GPU); the batches go on' }",
                          "else {", "$line = \"warm-up: $WarmUp, not the foreground rule\"",
                          "Add-Failure $line; Push-Stopped $runDir $runRel 37 $line; return 37"])

    def test_a_unit_refused_before_it_starts_says_only_that(self):
        # The integrator, 6 December 2026: a seal failure read "refused: the decoded sealed list ..." in summary.txt,
        # which the agents read and only a sealed unit could show. Every refusal before the driver starts (the seal's
        # decode or hash, a missing list, script or names, a missing driver, no J0 inputs) reads "refused: the unit could
        # not start"; the reason goes to the run's own log, as plain text with no digest and no decoded file's path.
        code = ps_code(RUN_PS1)
        text = "\n".join(code)
        self.assertIn("function Deny-Unit([string]$Id, [string]$Why) { Log \"unit $Id not started: $Why\"; "
                      "return 'refused: the unit could not start' }", text)
        unit = "\n".join(block(code, "function Invoke-Unit", "function Invoke-Report"))
        self.assertNotRegex(unit, r"return [\"']refused:", "a refusal names its reason in the unit's result")
        self.assertEqual(unit.count("return (Deny-Unit $U.id "), 6)  # script, driver twice, seal, names, J0 inputs

    def test_a_unit_that_stopped_mid_play_sends_back_its_record_only(self):
        # Fable's closure check: after a crash or the 30-minute kill the driver's withholding of out/run never ran, so
        # the raw files would go back unchecked. For a unit whose record still says 'started', only the record (and the
        # driver's own logs, whose lines hold no leak word) goes back, never out/run.
        body = "\n".join(block(RUN_PS1.read_text(encoding="utf-8").splitlines(), "function Invoke-Batches",
                               "# --- private repository: end"))
        self.assertIn('$recordStatus = (Get-Content -Raw -LiteralPath $record | ConvertFrom-Json).status', body)
        stopped = body[body.index("if ($recordStatus -eq 'started') {"):]
        stopped = stopped[:stopped.index("\n        }\n")]
        self.assertIn('Copy-Item -LiteralPath $record -Destination "$dest\\out" -Force -ErrorAction SilentlyContinue -ErrorVariable copyErrors', stopped)
        self.assertIn('$items = @("$work\\$($u.id)\\unit.log", "$work\\$($u.id)\\unit.log.err")', stopped)
        self.assertNotIn("\\out\"", stopped.split("$items = ", 1)[1])
        self.assertLess(body.index("if ($recordStatus -eq 'started') {"), body.index("foreach ($item in $items) {"))

    def test_f1_an_answer_unit_is_a_third_command_form_with_no_list(self):
        # E-F1: an answer after play runs solve_test.py --answer, with the suite's ledger root and, when sealed, the
        # unit's seed to name its key; it never decodes the sealed list.
        code = ps_code(RUN_PS1)
        manifest = "\n".join(block(code, "function Test-Manifest", "return $null"))
        self.assertIn("'answer' {", manifest)
        self.assertIn("return \"unit $($u.id): kind must be solve, answer or reach\"", manifest)
        unit = "\n".join(block(code, "function Invoke-Unit", "function Invoke-Report"))
        answer = unit[unit.index("} elseif ($U.kind -eq 'answer') {"):unit.index("} else {\n      $names")]
        self.assertIn("$argv = @('-B', 'renderer\\shell\\solve_test.py', '--answer', \"$($U.profile)/$($U.fixture)\", "
                      "'--script', $script,\n                '--out', $out, '--ledger', $LedgerRoot)", answer)
        self.assertIn("if ($U.sealed) { $argv += @('--seed', \"$($U.seed)\") }", answer)
        self.assertNotIn("Get-SealedFile", answer)
        self.assertNotIn("--defects", answer)

    def test_f4_setup_builds_the_d02_fixtures_and_a_unit_not_run_is_counted_apart(self):
        # E-F4: no VM step ran build_d02_fixtures.py, so researcher/lj1-cap launched without wj-ia-300's fixture.
        startup = "\n".join(ps_code(STARTUP_PS1))
        fixtures = "\n".join(block(ps_code(STARTUP_PS1), "function Build-Fixtures", "Log \"D02 fixtures:"))
        self.assertIn("'renderer\\shell\\build_d02_fixtures.py'", fixtures)
        for state in ("'--state', 'wj-ia-300'",):
            self.assertIn(state, fixtures)
        setup = "\n".join(block(ps_code(STARTUP_PS1), "function Invoke-Setup", "Restart-Computer -Force"))
        self.assertLess(setup.index("Build-Product $godot"), setup.index("Build-Fixtures"))
        self.assertIn("if ($P.suite -like 'd03-*') { Build-Fixtures }", setup)
        self.assertNotIn("Fail-Setup", fixtures)  # a missing fixture leaves its units not run; setup goes on
        unit = "\n".join(block(ps_code(RUN_PS1), "function Invoke-Unit", "function Invoke-Report"))
        self.assertIn("if ($U.kind -eq 'solve' -and $code -eq 4) { return 'not run' }", unit)
        body = "\n".join(block(RUN_PS1.read_text(encoding="utf-8").splitlines(), "function Invoke-Batches",
                               "# --- private repository: end"))
        self.assertIn("elseif ($result -eq 'not run') { $notRun++ }", body)
        self.assertIn('$passed passed, $answered answered, $notBuilt not built, $notRun not run, $failed failed or refused"', body)

    def test_f5_the_vm_waits_for_judged_json_and_writes_the_judged_report(self):
        # E-F5: after report.json the runner waits, up to $JudgedMinutes (90) and never past 30 minutes before the
        # cap, for adr-d03/<tree>/<run-id>/judged.json, then runs --report --defects --judged into report-judged.json
        # and pushes it. The list is decoded only for that call and deleted after it.
        code = ps_code(RUN_PS1)
        text = "\n".join(code)
        self.assertIn("$JudgedMinutes = 90", text)
        judged = "\n".join(block(code, "function Invoke-Judged", "Log 'judged report pushed'"))
        self.assertIn("$until = (Get-Date).ToUniversalTime().AddMinutes($JudgedMinutes)", judged)
        self.assertIn("if ($Deadline.AddMinutes(-30) -lt $until) { $until = $Deadline.AddMinutes(-30) }", judged)
        self.assertIn('while (-not (Test-Path -LiteralPath "$RunDir\\judged.json")) {', judged)
        self.assertIn("Update-Private", judged)
        self.assertIn("'--report', $RunDir, '--defects', $sealed, '--judged', \"$RunDir\\judged.json\"", judged)
        self.assertIn('@("$RunRel/report-judged.json")', judged)
        self.assertIn("Remove-Item -LiteralPath $sealed", judged.split("finally", 1)[1])
        batches = "\n".join(block(code, "function Invoke-Batches", "$runDir = "))
        end = text[text.index("$reported = Invoke-Report $runDir $runRel"):]
        end = end[:end.index("return $status")]
        self.assertIn("if ($reported -eq 0) {", end)
        self.assertIn("$judgedCode = Invoke-Judged $runDir $runRel $deadline", end)
        self.assertIn("38\n# the judged report could not be written or pushed", RUN_PS1.read_text(encoding="utf-8"))
        self.assertIn("#   8. then waits, up to 90 minutes", RUN_PS1.read_text(encoding="utf-8"))
        self.assertTrue(batches)

    def test_f6_a_reach_unit_is_refused_when_the_desktop_cannot_hold_its_window(self):
        # E-F6: J0's reach half plays at its names file's resolution (J1's session: 2000x1200), and the names' sha256
        # is in J0's record, so it cannot be played smaller. GCE's display offers at most 1920x1200, so a reach unit
        # is refused before it starts when the desktop cannot hold that window, instead of measuring another one.
        unit = "\n".join(block(ps_code(RUN_PS1), "function Invoke-Unit", "function Invoke-Report"))
        reach = unit[unit.index("} else {\n      $names"):]
        self.assertIn("$wanted = (Get-Content -Raw -LiteralPath $names | ConvertFrom-Json).resolution", reach)
        # Reported not run, with its reason in the run's log, and counted apart (the integrator, 6 December 2026).
        self.assertIn('Log "unit $($U.id) not run: the desktop $desktop cannot hold the names file\'s window $wanted"; return \'not run\'', reach)
        self.assertLess(reach.index("cannot hold the names file"), reach.index("'renderer\\shell\\track_j.py'"))
        header = RUN_PS1.read_text(encoding="utf-8")
        self.assertIn("half plays on this run's own build", header)

    def test_f7_the_run_pushes_started_before_it_polls(self):
        # E-F7: the integrator found the run folder from a run id typed by hand. When a d03 suite starts, run.ps1
        # pushes adr-d03/<tree>/<run-id>/STARTED (run id, public sha, suite, start time) before it polls for batches.
        code = ps_code(RUN_PS1)
        batches = "\n".join(block(code, "function Invoke-Batches", "Log \"waiting for $batchRel/READY\""))
        started = batches[batches.index('Write-Utf8 "$runDir\\STARTED"'):]
        self.assertIn("[ordered]@{ run_id = $P.run_id; sha = $P.sha; suite = $P.suite; start = $P.start }", started)
        self.assertIn('Push-Private "adr-d03 run $($P.run_id): started" @("$runRel/STARTED")', started)
        self.assertLess(batches.index('Write-Utf8 "$runDir\\STARTED"'), batches.index("for ($n = 1; ; $n++) {"))
        self.assertIn("catch { Log \"pushing STARTED: $($_.Exception.Message)\"; Add-Failure 'STARTED not pushed'; return 34 }", started)
        self.assertIn('echo "run id $RUN_ID, runner', WINDOWS.read_text(encoding="utf-8"))  # the launcher still prints it

    def test_f9_an_answer_unit_is_counted_apart_from_played(self):
        # E-F9: an answer unit that wrote its answer is 'answered', counted apart from passed (played) units.
        unit = "\n".join(block(ps_code(RUN_PS1), "function Invoke-Unit", "function Invoke-Report"))
        self.assertIn("if ($code -eq 0) { if ($U.kind -eq 'answer') { return 'answered' } return 'pass' }", unit)
        body = "\n".join(block(RUN_PS1.read_text(encoding="utf-8").splitlines(), "function Invoke-Batches",
                               "# --- private repository: end"))
        self.assertIn("elseif ($result -eq 'answered') { $answered++ }", body)
        self.assertIn('$passed passed, $answered answered, $notBuilt not built, $notRun not run, $failed failed or refused"', body)

    def test_f8_the_rehearsal_has_a_reference_mode(self):
        # E-F8: a d03-reference mode of the cloud rehearsal plays renderer/shell/d03_reference/ as batch-1 of a d03-run
        # suite, ends after it, and passes only on rehearsal_d03.py's reference verdict.
        yml = REHEARSAL_YML.read_text(encoding="utf-8")
        self.assertIn("mode: [probe, d03-run, d03-rerun, d03-reference]", yml)
        self.assertIn("-Suite ${{ matrix.mode == 'd03-reference' && 'd03-run' || matrix.mode }}", yml)
        self.assertIn("-Phase seed -Batch ${{ matrix.mode == 'd03-reference' && 'reference' || 'synthetic' }}", yml)
        rehearse = "\n".join(ps_code(REHEARSE_PS1))
        self.assertIn("[ValidateSet('synthetic', 'reference')][string]$Batch = 'synthetic'", rehearse)
        self.assertIn("Set-Content -LiteralPath $RehearsalBatchFile -Value $Batch -Encoding ASCII", rehearse)
        self.assertIn("if ($Batch -eq 'reference') { $seed += '--reference' }", rehearse)
        agent = "\n".join(block(ps_code(REHEARSE_PS1), "function Step-Agent", "catch { Write-Host \"rehearsal: the agent:"))
        self.assertIn("if ((Get-RehearsalBatch) -eq 'reference') {", agent)
        verdict = "\n".join(block(ps_code(REHEARSE_PS1), "function Get-D03Verdict", "if ($verdict -eq 0)"))
        self.assertIn("$kind = 'verdict'; if ((Get-RehearsalBatch) -eq 'reference') { $kind = 'reference-verdict' }", verdict)


@unittest.skipUnless(BASH, "needs bash (Git for Windows on Windows)")
class D03RerunSealedTests(StubbedGcloud):
    """Track E's runner package, A3: the acceptance re-run names its sealed list; list 2's default is the run's only."""

    LIST3 = "0" * 63 + "f"

    def rerun(self, *args: str, **env: str) -> tuple[int, str, str]:
        return self.run_script(SHA, "d03-rerun", *args, script=WINDOWS, PRIVATE_REPO=PRIVATE_REPO, **env)

    def test_a3_the_rerun_is_refused_without_its_sealed_list(self):
        for env in ({}, {"SEALED_PATH": "adr-d03/sealed/defects-3.json.gz.b64"}, {"SEALED_SHA256": self.LIST3}):
            with self.subTest(env=env):
                (self.dir / "calls.txt").unlink(missing_ok=True)
                code, out, err = self.rerun("--dry", **env)
                self.assertEqual(code, 2, out + err)
                self.assertIn("refused: d03-rerun names its sealed list", err)
                self.assertFalse(self.calls(), "the refusal comes before any gcloud call")
        code, out, err = self.rerun("--dry", SEALED_PATH="adr-d03/sealed/defects-3.json.gz.b64", SEALED_SHA256=self.LIST3)
        self.assertEqual(code, 0, out + err)
        # d03-run keeps list 2 as its default.
        code, out, err = self.run_script(SHA, "d03-run", "--dry", script=WINDOWS, PRIVATE_REPO=PRIVATE_REPO)
        self.assertEqual(code, 0, out + err)


if __name__ == "__main__":
    unittest.main(verbosity=2)
