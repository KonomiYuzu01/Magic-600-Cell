"""The d03 suites' rehearsal on a GitHub-hosted runner: what stands in for the private repository and the run's agents.

tools/cloud/windows/rehearse.ps1 runs this file with the engine environment's Python after setup, on the runner only.
Nothing here is secret, and nothing here is the real run's: the sealed list is synthetic (ids zz-synth-*), and a
local bare repository, file:///C:/m600/rehearsal/private.git, stands in for the owner's private one, so no deploy key
and no private repository reach the runner, whose logs are public.

Commands (each writes into DIR, a work tree of that bare repository, and touches nothing else):
  seed    DIR --tree run|rerun --run-id ID [--reference]
          the synthetic sealed list and batch-1 (five units, READY); with --reference, batch-1 is instead the public
          reference batch, renderer/shell/d03_reference/ (E-F8)
  batch2  DIR --tree ... --run-id ID         batch-2 in a wrong format, with READY (the agent's next push)
  end     DIR --tree ... --run-id ID         END (the agent's last push before the report)
  judged  DIR --tree ... --run-id ID         judged.json with no verdicts, once report.json is there (E-F5)
  sealed-sha                                 the decoded list's SHA-256, which rehearse.ps1 sends as metadata
  verdict DIR --tree ... --run-id ID --code N --logs DIR [--temp DIR ...] [--key DIR]
          the rehearsal's verdict on a fresh checkout of the bare repository's main: exit 0 when the run went as a
          run of these units must go, else 1, with one line per check that failed.
  reference-verdict DIR --tree ... --run-id ID --code N
          the reference mode's verdict: exit 0 when every unit played and completed, none was not run, every dump
          names its steps (E-F3), and the report and the judged report were pushed.

Standard library only. Public English text only.
"""

from __future__ import annotations

import argparse
import base64
import gzip
import hashlib
import json
import re
import sys
from pathlib import Path

SEALED_PATH = "adr-d03/sealed/rehearsal.json.gz.b64"
# E-F8: the public reference batch, a batch manifest and one script per unit, beside the shell's driver.
REFERENCE = Path(__file__).resolve().parents[3] / "renderer" / "shell" / "d03_reference"
FIXTURES = Path(__file__).resolve().parents[3] / "tools" / "looklab" / "data" / "learn" / "fixtures.json"
RECORD_FORMAT = "magic600-d03-unit-v1"
JUDGED_FORMAT = "magic600-d03-judged/1"
SYNTH = "zz-synth-"
# One defect planted in u03's copy of the data (a word of the ladder's marks) and one clean run; select() takes the one
# at seed modulo two among those that fit the unit, in id order.
DEFECTS = {"format": "magic600-d03-defects/1", "defects": [
    {"id": SYNTH + "1", "profile": "novice", "fixture": "lv3-residual",
     "change": [{"file": "learn/levels.json", "path": ["marks", "open"], "op": "set", "value": "shut"}]},
    {"id": SYNTH + "2", "profile": "any", "fixture": None, "change": []},
]}
BATCH_FORMAT = "m600-d03-batch/1"
SCRIPT_FORMAT = "magic600-d03-unit-script/1"
# The five units of batch-1: u01 plays a clean unit in the chrome lane; u02 is sealed, so the runner decodes the list
# for it, on a fixture that is not built (the driver exits 3); u03 is sealed and plays its planted copy headless; u04
# plays the window lane, which a runner without a GPU may fail; r01 is refused, as no J0 inputs are uploaded.
UNITS = [
    {"id": "u01", "kind": "solve", "profile": "novice", "fixture": "lv5-wanted", "script": "scripts/u01.json",
     "seed": 7001, "lane": "chrome", "sealed": False},
    {"id": "u02", "kind": "solve", "profile": "novice", "fixture": "lv4-protect", "script": "scripts/u02.json",
     "seed": 7003, "lane": "chrome", "sealed": True},
    {"id": "u03", "kind": "solve", "profile": "novice", "fixture": "lv3-residual", "script": "scripts/u03.json",
     "seed": 7002, "lane": "chrome", "sealed": True},
    {"id": "u04", "kind": "solve", "profile": "researcher", "fixture": "lj1-cap", "script": "scripts/u04.json",
     "seed": 7004, "lane": "window", "sealed": False},
    {"id": "r01", "kind": "reach", "script": "scripts/r01.json", "names": "names.json", "sealed": False},
]
STEPS = [{"wait_ms": 1500}, {"chord": "Escape", "dump": True}, {"wait_ms": 500}]
PLAYED = ("u01", "u03", "u04")
EXPECTED = {
    "u01": r"pass|fail: exit \d+",
    "u02": r"not built",
    "u03": r"pass|fail: exit \d+",
    "u04": r"pass|fail: exit \d+|not run",
    "r01": re.escape("refused: the unit could not start"),
}


def sealed_bytes() -> bytes:
    """The decoded list, byte for byte: its SHA-256 is fixed, so rehearse.ps1 can send it as metadata before setup."""
    return (json.dumps(DEFECTS, indent=1, sort_keys=True) + "\n").encode("utf-8")


def sealed_sha() -> str:
    return hashlib.sha256(sealed_bytes()).hexdigest()


def run_folder(root: Path, tree: str, run_id: str) -> Path:
    if tree not in ("run", "rerun"):
        raise ValueError("--tree is run or rerun")
    if not re.fullmatch(r"[A-Za-z0-9._-]{1,80}", run_id):
        raise ValueError("--run-id is 1 to 80 of A-Z, a-z, 0-9, ., _ and -")
    return root / "adr-d03" / tree / run_id


def write(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(text.encode("utf-8"))


def write_json(path: Path, doc) -> None:
    write(path, json.dumps(doc, indent=1) + "\n")


def reference_units() -> list[dict]:
    """The reference batch's units, as its manifest lists them."""
    return json.loads((REFERENCE / "manifest.json").read_text(encoding="utf-8"))["units"]


def check_reference() -> list[str]:
    """The reference batch's own checks: a batch manifest of unsealed solve units, each script a unit script for its
    unit on a built fixture, and each answer its fixture's, so each unit completes when it plays."""
    bad = []
    if not (REFERENCE / "manifest.json").is_file():
        return ["the reference batch has no manifest.json: it is empty"]
    manifest = json.loads((REFERENCE / "manifest.json").read_text(encoding="utf-8"))
    if not manifest.get("units"):
        bad.append("the reference batch lists no unit: it is empty")
    if manifest.get("format") != BATCH_FORMAT or manifest.get("batch") != 1:
        bad.append(f"the reference manifest is not a {BATCH_FORMAT} batch 1")
    fixtures = {row["id"]: row for row in json.loads(FIXTURES.read_text(encoding="utf-8"))["fixtures"]}
    seen = set()
    for unit in manifest.get("units", []):
        name = f"{unit.get('profile')}/{unit.get('fixture')}"
        if unit.get("kind") != "solve" or unit.get("sealed") is not False or unit.get("id") in seen:
            bad.append(f"{unit.get('id')}: a reference unit is an unsealed solve unit with its own id")
        seen.add(unit.get("id"))
        if unit.get("lane") not in ("chrome", "window") or not isinstance(unit.get("seed"), int):
            bad.append(f"{unit.get('id')}: lane is chrome or window and seed a whole number")
        fixture = fixtures.get(unit.get("fixture"))
        if fixture is None or fixture.get("state") is None:
            bad.append(f"{unit.get('id')}: {unit.get('fixture')} is not a built fixture")
            continue
        path = REFERENCE / str(unit.get("script"))
        script = json.loads(path.read_text(encoding="utf-8")) if path.is_file() else {}
        if script.get("format") != SCRIPT_FORMAT or script.get("unit") != name or script.get("attempt") != 1 \
                or not isinstance(script.get("steps"), list) or not script["steps"]:
            bad.append(f"{unit.get('id')}: {unit.get('script')} is not attempt 1 of a unit script for {name}")
        answer = fixture.get("answer") or {}
        if answer.get("kind") == "value" and script.get("answer") != answer.get("value"):
            bad.append(f"{unit.get('id')}: the script's answer is not its fixture's, so it would not complete")
    return bad


def seed(root: Path, tree: str, run_id: str, reference: bool = False) -> None:
    """The sealed list as the real one is stored (gzip -9n, then base64 on one line) and batch-1 with READY: the
    synthetic units, or with reference the public reference batch as its manifest and scripts stand."""
    packed = gzip.compress(sealed_bytes(), compresslevel=9, mtime=0)
    write(root / SEALED_PATH, base64.b64encode(packed).decode("ascii") + "\n")
    batch = run_folder(root, tree, run_id) / "batch-1"
    if reference:
        # An empty or broken reference batch fails here, clearly, before anything is pushed: never a pass.
        problems = check_reference()
        if problems:
            raise ValueError("the reference batch cannot be played: " + "; ".join(problems))
        manifest = json.loads((REFERENCE / "manifest.json").read_text(encoding="utf-8"))
        write_json(batch / "manifest.json", {"format": BATCH_FORMAT, "batch": 1, "units": manifest["units"]})
        for unit in manifest["units"]:
            write(batch / unit["script"], (REFERENCE / unit["script"]).read_text(encoding="utf-8"))
        write(batch / "READY", "ready\n")
        return
    write_json(batch / "manifest.json", {"format": BATCH_FORMAT, "batch": 1, "units": UNITS})
    for unit in UNITS:
        if unit["kind"] == "solve":
            name = f"{unit['profile']}/{unit['fixture']}"
            write_json(batch / unit["script"], {"format": SCRIPT_FORMAT, "unit": name, "attempt": 1, "steps": STEPS,
                                                "note": "the rehearsal's unit: a few keys, no task"})
        else:
            write_json(batch / unit["script"], {"note": "the rehearsal's reach unit, refused before it runs"})
    write_json(batch / "names.json", {"note": "the rehearsal's reach unit names nothing"})
    write(batch / "READY", "ready\n")


def batch2(root: Path, tree: str, run_id: str) -> None:
    batch = run_folder(root, tree, run_id) / "batch-2"
    write_json(batch / "manifest.json", {"format": "m600-d03-batch/0", "batch": 2, "units": UNITS[:1]})
    write(batch / "READY", "ready\n")


def end(root: Path, tree: str, run_id: str) -> None:
    write(run_folder(root, tree, run_id) / "END", "end\n")


def judged(root: Path, tree: str, run_id: str) -> None:
    """The judge's file, so the VM writes its judged report (E-F5) without the run's wait: a neutral verdict (nothing
    found, no false alarm) for every played attempt in the run's results, as a judged file must cover them all."""
    run = run_folder(root, tree, run_id)
    units = {}
    for path in sorted(run.glob("batch-*/results/*/out/solve-test.json")):
        try:
            record = json.loads(path.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            continue
        if record.get("format") == RECORD_FORMAT and record.get("profile") != "check" \
                and record.get("status") in ("played", "failed"):
            units[f"{record['unit']}#{record.get('attempt')}"] = {"found": [], "false_alarms": 0}
    write_json(run / "judged.json", {"format": JUDGED_FORMAT, "units": units})


# E-F13: run.ps1's log line when the rehearsal's warm-up failed (a runner with no GPU), and what a window-lane
# reference unit is then reported as: the runner cannot draw it, and the VM's reference gate plays it on a GPU.
NO_GPU = "rehearsal: the warm-up failed (a runner with no GPU); the batches go on"
NOT_CHECKED = "not checked here: no GPU; the VM's reference gate plays it"
GATE = "REFERENCE"


def no_gpu(logs: Path | None) -> bool:
    return logs is not None and NO_GPU in text_of(logs / "run.log")


def gate_problems(run: Path, units: list[dict], gpu_missing: bool) -> list[str]:
    """E-F13: the reference gate's record, adr-d03/<tree>/<run-id>/REFERENCE: pushed, a head line for every unit,
    and one line per unit that passed; a window-lane unit is excused only on a runner with no GPU."""
    raw = text_of(run / GATE)
    lines = raw.splitlines()
    if not lines:
        return ["REFERENCE was not pushed (E-F13's gate)"]
    bad = []
    if raw.startswith("\ufeff"):
        bad.append("REFERENCE starts with a BOM")
    head = re.fullmatch(r"reference: (\d+) units, (\d+) passed, (\d+) not run", lines[0].lstrip("\ufeff"))
    if not head or int(head.group(1)) != len(units):
        bad.append(f"REFERENCE's head reads {lines[0]!r}")
    got = {}
    for line in lines[1:]:
        m = re.fullmatch(r"([a-z0-9-]+) ([a-z0-9_-]+/[a-z0-9_-]+) (chrome|window) (\d+) s: (.+)", line)
        if m:
            got[m.group(1)] = m
    for unit in units:
        m = got.get(unit["id"])
        if m is None or m.group(2) != f"{unit['profile']}/{unit['fixture']}" or m.group(3) != unit["lane"]:
            bad.append(f"REFERENCE has no line for {unit['id']}")
        elif m.group(5) != "pass" and not (gpu_missing and unit["lane"] == "window"):
            bad.append(f"REFERENCE: {unit['id']} ({unit['lane']} lane) did not pass: {m.group(5)}")
    return bad


def excused(root: Path, tree: str, run_id: str, logs: Path | None) -> list[str]:
    """F-5: each window-lane reference unit this runner excuses for want of a GPU, with its real status here: the
    gate's line in REFERENCE and, in the reference mode, its line in batch-1's summary. The job summary shows them."""
    if not no_gpu(logs):
        return []
    run = run_folder(root, tree, run_id)
    gate = {line.split(" ", 1)[0]: line.split(": ", 1)[1] for line in text_of(run / GATE).splitlines()[1:] if ": " in line}
    batch = {}
    for line in text_of(run / "batch-1" / "results" / "summary.txt").splitlines()[1:]:
        if ": " in line:
            batch[line.split(" ", 1)[0]] = line.split(": ", 1)[1]
    rows = []
    for unit in reference_units():
        if unit["lane"] != "window":
            continue
        here = f"the gate: {gate.get(unit['id'], 'no line')}" + (f"; batch-1: {batch[unit['id']]}" if unit["id"] in batch else "")
        rows.append(f"{unit['id']} {unit['profile']}/{unit['fixture']} (window lane): {NOT_CHECKED}. Here, {here}")
    return rows


def not_checked(logs: Path | None) -> list[str]:
    """The reference units this runner cannot check (a window-lane unit with no GPU), as the verdict reports them."""
    return [f"{unit['id']} {NOT_CHECKED}" for unit in reference_units() if no_gpu(logs) and unit["lane"] == "window"]


def reference_verdict(root: Path, tree: str, run_id: str, code: int, logs: Path | None = None) -> list[str]:
    """The reference mode's checks (E-F8): the watch ended 0; every unit played and completed; none was not run;
    every dump names the steps played since the one before (E-F3); END, the report and the judged report are there;
    the reference gate's REFERENCE passed (E-F13). On a runner whose warm-up failed (no GPU), a window-lane unit is
    not checked here (not_checked): its failure fails nothing, and the watch may end 1 for it alone."""
    bad: list[str] = []
    run = run_folder(root, tree, run_id)
    units = reference_units()
    excused = {unit["id"] for unit in units if no_gpu(logs) and unit["lane"] == "window"}
    if code != 0 and not (code == 1 and excused):
        bad.append(f"the watch ended with {code}, not 0")
    one = run / "batch-1"
    done = text_of(one / "DONE").strip()
    n = len(units)
    head = re.fullmatch(r"batch 1: (\d+) units, (\d+) passed, 0 answered, 0 not built, 0 not run, (\d+) failed or refused",
                        done)
    if not head or int(head.group(1)) != n or int(head.group(2)) + int(head.group(3)) != n \
            or int(head.group(2)) < n - len(excused):
        bad.append(f"batch-1/DONE reads {done!r}")
    if code == 1 and excused and head and int(head.group(3)) == 0:
        bad.append("the watch ended with 1, but no unit failed")
    bad += gate_problems(run, units, bool(excused) or no_gpu(logs))
    for unit in units:
        if unit["id"] in excused:
            continue
        out = one / "results" / unit["id"] / "out"
        try:
            record = json.loads(text_of(out / "solve-test.json") or "null") or {}
        except ValueError:
            record = {}
        if record.get("status") == "not_run":
            bad.append(f"{unit['id']} was not run")
        elif record.get("status") != "played":
            bad.append(f"{unit['id']} did not play: {record.get('status')!r}")
        elif record.get("completed") is not True:
            bad.append(f"{unit['id']} did not complete")
        lines = [line for line in text_of(out / "unit" / "dumps.jsonl").splitlines() if line.strip()]
        if not lines or any("since" not in json.loads(line) for line in lines):
            bad.append(f"{unit['id']}: a dump does not name its steps (since)")
    for name in ("END", "report.json", "report-judged.json"):
        if not (run / name).is_file():
            bad.append(f"{name} is missing")
    return bad


def text_of(path: Path) -> str:
    try:
        return path.read_bytes().decode("utf-8", "replace")
    except OSError:
        return ""


def verdict(root: Path, tree: str, run_id: str, code: int, logs: Path, temps: list[Path], key: Path | None) -> list[str]:
    """The checks a run of batch-1, batch-2 and END must pass; answers the failed ones (none: the rehearsal passed)."""
    bad: list[str] = []
    run = run_folder(root, tree, run_id)
    if code != 1:
        bad.append(f"the watch ended with {code}, not 1 (failed or refused units, and no script error)")
    one = run / "batch-1"
    done = text_of(one / "DONE")
    summary = text_of(one / "results" / "summary.txt").splitlines()
    if done.startswith("\ufeff") or (summary and summary[0].startswith("\ufeff")):
        bad.append("batch-1's DONE or summary.txt starts with a BOM")
    head = re.fullmatch(r"batch 1: 5 units, (\d) passed, 0 answered, 1 not built, (\d) not run, (\d) failed or refused",
                        done.strip())
    if not head or sum(int(head.group(i)) for i in (1, 2, 3)) != 4 or int(head.group(3)) < 1:
        bad.append(f"batch-1/DONE reads {done.strip()!r}")
    if not summary or summary[0] != done.strip():
        bad.append("summary.txt's first line is not DONE's")
    lines = {}
    for line in summary[1:]:
        m = re.fullmatch(r"([a-z0-9-]+) (solve|reach) (\d+) s: (.+)", line)
        if m:
            lines[m.group(1)] = (m.group(2), m.group(4))
    for unit in UNITS:
        got = lines.get(unit["id"])
        if got is None or got[0] != unit["kind"] or not re.fullmatch(EXPECTED[unit["id"]], got[1]):
            bad.append(f"summary.txt's line for {unit['id']} is {got!r}")
    if len(summary) != 6:
        bad.append(f"summary.txt has {len(summary)} lines, not 6")
    for unit in UNITS[:4]:
        folder = one / "results" / unit["id"]
        for name in ("out/solve-test.json", "unit.log", "unit.log.err"):
            if not (folder / name).is_file():
                bad.append(f"batch-1/results/{unit['id']}/{name} is missing")
        record = text_of(folder / "out" / "solve-test.json")
        if unit["id"] == "u02" and '"not_built"' not in record:
            bad.append("u02's record does not say not_built")
        if unit["id"] in PLAYED and '"script_sha256"' in record:
            script = (one / unit["script"]).read_bytes() if (one / unit["script"]).is_file() else b""
            if hashlib.sha256(script).hexdigest() not in record:
                bad.append(f"{unit['id']}'s record holds another script_sha256 than the pushed script's")
    # A refusal says only that in the results; its reason is in the run's own log.
    if "unit r01 not started: J0 reach inputs were not uploaded" not in text_of(logs / "run.log"):
        bad.append("run.log does not give r01's reason")
    two = run / "batch-2"
    if "refused: format is not m600-d03-batch/1" not in text_of(two / "results" / "summary.txt"):
        bad.append("batch-2 was not refused for its format")
    if not (two / "DONE").is_file():
        bad.append("batch-2 has no DONE")
    if not (run / "END").is_file():
        bad.append("END is missing")
    if (run / "batch-3").exists():
        bad.append("a batch-3 exists")
    report = text_of(run / "report.json")
    if SYNTH + "1" not in report:
        bad.append("report.json is missing or does not name the planted defect")
    if not (run / "report-judged.json").is_file():
        bad.append("report-judged.json is missing (E-F5)")
    # E-F13: the reference gate played before batch-1, and every chrome-lane unit passed there.
    bad += gate_problems(run, reference_units(), no_gpu(logs))
    for folder in (one, two, logs):
        for path in sorted(folder.rglob("*")) if folder.is_dir() else []:
            if path.is_file() and SYNTH in text_of(path):
                bad.append(f"{path.name} under {folder.name} names a synthetic defect: only the report may")
                break
    for temp in temps:
        left = sorted(p.name for p in temp.glob("m600-*.json")) if temp.is_dir() else []
        if left:
            bad.append(f"the run user's TEMP keeps {left}")
    if key is not None and (key / "id_ed25519").exists():
        bad.append("a deploy key file exists")
    return bad


def report_excused(args) -> None:
    """Prints the excused units and writes them to the logs' excused.txt, which the workflow's job summary shows."""
    rows = excused(args.dir, args.tree, args.run_id, args.logs)
    for line in rows:
        print(f"rehearsal: {line}")
    if args.logs is not None and rows:
        (args.logs / "excused.txt").write_text("\n".join(rows) + "\n", encoding="utf-8")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("command", choices=("seed", "batch2", "end", "judged", "sealed-sha", "verdict",
                                            "reference-verdict"))
    parser.add_argument("--reference", action="store_true")
    parser.add_argument("dir", nargs="?", type=Path)
    parser.add_argument("--tree", choices=("run", "rerun"))
    parser.add_argument("--run-id")
    parser.add_argument("--code", type=int)
    parser.add_argument("--logs", type=Path)
    parser.add_argument("--temp", type=Path, action="append", default=[])
    parser.add_argument("--key", type=Path)
    args = parser.parse_args(argv)
    if args.command == "sealed-sha":
        print(sealed_sha())
        return 0
    if args.dir is None or args.tree is None or args.run_id is None:
        parser.error(f"{args.command} needs DIR, --tree and --run-id")
    if args.command == "reference-verdict":
        if args.code is None:
            parser.error("reference-verdict needs --code")
        bad = reference_verdict(args.dir, args.tree, args.run_id, args.code, args.logs)
        report_excused(args)
        for line in bad:
            print(f"rehearsal: {line}")
        print("rehearsal: the reference batch went as it must" if not bad else f"rehearsal: {len(bad)} check(s) failed")
        return 0 if not bad else 1
    if args.command == "seed":
        try:
            seed(args.dir, args.tree, args.run_id, reference=args.reference)
        except ValueError as error:
            print(f"rehearsal: {error}")
            return 1
        return 0
    if args.command == "verdict":
        if args.code is None or args.logs is None:
            parser.error("verdict needs --code and --logs")
        bad = verdict(args.dir, args.tree, args.run_id, args.code, args.logs, args.temp, args.key)
        report_excused(args)
        for line in bad:
            print(f"rehearsal: {line}")
        print("rehearsal: the d03 run went as it must" if not bad else f"rehearsal: {len(bad)} check(s) failed")
        return 0 if not bad else 1
    {"batch2": batch2, "end": end, "judged": judged}[args.command](args.dir, args.tree, args.run_id)
    return 0


if __name__ == "__main__":
    sys.exit(main())
