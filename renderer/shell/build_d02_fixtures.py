"""Write a jumble-on session fixture at each D02 sample state (ADR-D02 build step B5).

  python renderer/shell/build_d02_fixtures.py [--state ID ...] [--out DIR] [--writer EXE]

Each state's word is rebuilt from the research records its sample was made from
(`tools/looklab/fixtures/make_d02_samples.py`), as menu letters `[cap, item]` of the pinned I_a menu
(`research/jumbling/fixtures/wj-I_a.json`): a W-J journal record gives its grip and the base index of its label, and
the research words give their letters as they are, less any letter of the menu's identity item: it moves no piece, so
the state is the same, and the command layer refuses it (`KN2:input.recipe_shape`; the stop-40 restorer has four). The
host's fixture writer (`c600-shell-session-fixture --word FILE`,
renderer/bridge/host) commits each letter as `jumble.twist.menu` through the command layer, runs the correctness
control at the close, and reopens a copy once to time it. Its record names the head's digest and the two pose-array
digests, and this script checks all three against the sample's `state.json`: a sample binds to a session by them
(`ShellJumble.Bind`). A fixture whose digests differ is not published and the run fails.

Fixtures go to `work/build/d02-fixtures/<state>/` (ignored by Git): the fixture's `session/` and `fixture.json`, and
`word.json` beside them. A state whose fixture is there and matches is kept. Otherwise the writer writes into a
staging folder that this run makes under `.staging/` with a unique name; the fixture is checked there and only then
published as `<state>/`. The copy it replaces is moved to `.retired/`, never deleted (clear it by hand), and a
`<state>/` folder without a `fixture.json` is not this script's: the state is refused and the folder left as it is. A
failure removes only the run's own staging folder (Astra D02-03). `index.json` lists each state's letters,
digests, write time and reopen time (risk R2: a deep fixture replays about 3,300 commits). The writer is the
development build that `build_product.py` makes in its own target folder (`fixture_writer`): build the product first.
The two correction states (`nu-c<id>`, B26) are on-zero's empty word plus their correction's letters as the samples'
`corrections.json` holds them from the adapter's `correction_lookup`. Nothing here launches a window or uses a GPU.
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import time
import uuid
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(Path(__file__).resolve().parent))
import build_product  # noqa: E402

WRITER = build_product.fixture_writer()
ASSETS = ROOT / "assets"
SAMPLES = ROOT / "tools" / "looklab" / "data" / "samples" / "jumble"
OUT = ROOT / "work" / "build" / "d02-fixtures"
# Under the fixtures folder: each run's own staging folders, and the published copies a run replaced.
STAGING, RETIRED = ".staging", ".retired"
FORMAT = "magic600-d02-fixtures/1"
WORD_FORMAT = "magic600-d02-word/1"
# The research records, as make_d02_samples.py names them.
WJ = "research/jumbling/fixtures/wj-I_a.json"
DEEP = "research/jumbling/restoration/11-scramble-census/runs/heights/ia-k3000-s7302.json"
S7001 = "research/jumbling/restoration/11-scramble-census/runs/round1/ia-k10-s7001.json"
S7001_WORDS = "research/jumbling/restoration/13-tutorial-runner/runs/depth10-seed7001/words"
STOP40 = "research/jumbling/theory/results/seams-I_a-40-stop.json"
MENU = ROOT / WJ
# Not built here, with the step that builds them (none since B26).
NOT_BUILT: dict[str, str] = {}
# B26: the correction states and their correction ids.
CORRECTION_STATES = {"nu-c0": 0, "nu-c35": 35}
# make_d02_samples.py's H4_LETTERS (copied from research/jumbling/differential/leads/results/summary.md:497).
H4_LETTERS = [[64, 15], [185, 14], [357, 12], [471, 12], [263, 14], [407, 13], [523, 12],
              [124, 2], [274, 13], [46, 1], [46, 3], [104, 14]]
# make_d02_samples.py's sweep heads (R5 row 4): each base, the cap its gate sweep turns, K's menu item and its order.
SWEEPS = (("wj-ia-300", 91), ("deep-2", 2))
SWEEP_ITEM = 2
SWEEP_ORDER = 3
# The writer's last stdout lines name the reopen time: `reopen_ms: N`.
REOPEN = "reopen_ms: "


class FixtureError(Exception):
    """A fixture that was not written or does not match its sample."""


def read_json(relative: str) -> dict | list:
    return json.loads((ROOT / relative).read_text(encoding="utf-8"))


def journal_letters() -> list[list[int]]:
    """The W-J journal's 841 records as menu letters: each record's grip and its label's index in the menu base."""
    wj = read_json(WJ)
    base = {item["label"]: index for index, item in enumerate(wj["menu"]["base"])}
    letters = []
    for index, record in enumerate(wj["journal"]["records"]):
        label = record.get("params", {}).get("label")
        if record.get("family") != "menu" or label not in base:
            raise FixtureError(f"W-J record {index} is not a letter of the I_a menu")
        letters.append([record["grip"], base[label]])
    return letters


def words() -> dict[str, list[list[int]]]:
    """Every buildable state's word, from the records make_d02_samples.py builds it from."""
    journal = journal_letters()
    deep = read_json(DEEP)
    s7001 = read_json(S7001)
    out = {"on-zero": [], "wj-ia-300": journal[:300], "wj-ia-420": journal[:420], "wj-ia-end": journal,
           "ia-40": journal[:40] + [list(m) for m in read_json(STOP40)["moves"]],
           "deep-1": [list(m) for m in deep["history"]]}
    out["deep-2"] = out["deep-1"] + [list(m) for m in deep["moves"]] + H4_LETTERS
    word = [list(m) for m in s7001["history"]]
    out["s7001-0"] = list(word)
    for k in range(9):
        word += [list(m) for m in read_json(f"{S7001_WORDS}/{k:05d}.json")["word"]]
        out[f"s7001-{k + 1}"] = list(word)
    # B26: on-zero plus the correction's letters, as the samples' catalogue holds them.
    catalogue = json.loads((SAMPLES / "corrections.json").read_text(encoding="utf-8"))["catalogue"]["corrections"]
    letters = {row["id"]: row["letters"] for row in catalogue}
    for state, cid in CORRECTION_STATES.items():
        out[state] = out["on-zero"] + [list(m) for m in letters[cid]]
    out.update(sweep_words(out))
    return out


def sweep_words(out: dict[str, list[list[int]]]) -> dict[str, list[list[int]]]:
    """R5 row 4: each sweep head's word, its base's word and then K at the sweep's cap, once per power."""
    return {f"{base}-k{power}": out[base] + [[cap, SWEEP_ITEM] for _ in range(power)]
            for base, cap in SWEEPS for power in range(1, SWEEP_ORDER)}


def identity_items() -> set[int]:
    """The menu base's items whose matrix is the identity (exact entries `[a, b, c]` for (a + b*sqrt(5)) / c)."""
    base = read_json(WJ)["menu"]["base"]
    one, zero = [1, 0, 1], [0, 0, 1]
    return {index for index, item in enumerate(base)
            if all(item["matrix"][r][c] == (one if r == c else zero) for r in range(4) for c in range(4))}


def moving(letters: list[list[int]], identity: set[int]) -> tuple[list[list[int]], int]:
    """The letters without the identity item's, and how many were left out."""
    kept = [letter for letter in letters if letter[1] not in identity]
    return kept, len(letters) - len(kept)


def sample_digests(state: str) -> dict:
    return json.loads((SAMPLES / state / "state.json").read_text(encoding="utf-8"))["digests"]


def matches(record: dict, sample: dict) -> list[str]:
    """The digests in which a fixture's record differs from its sample's, by name."""
    digests = record.get("state_digests", {})
    got = {"adapter": record.get("digest"), **(digests if isinstance(digests, dict) else {})}
    return [name for name in ("adapter", "pose_ids_sha256", "pose_lattice_sha256") if got.get(name) != sample[name]]


def read_record(path: Path) -> dict | None:
    """A fixture.json as a dict, or None when it is missing or unreadable."""
    try:
        record = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError, UnicodeError):
        return None
    return record if isinstance(record, dict) else None


def own_folder(parent: Path, stem: str) -> Path:
    """A new folder under `parent`, named uniquely by process and a random part, that this call made: mkdir refuses a
    name that exists, so the folder is never another run's."""
    parent.mkdir(parents=True, exist_ok=True)
    while True:
        folder = parent / f"{stem}-{os.getpid()}-{uuid.uuid4().hex[:12]}"
        try:
            folder.mkdir()
            return folder
        except FileExistsError:
            continue


def occupied(state: str, folder: Path) -> FixtureError:
    return FixtureError(f"{state}: {folder} holds no fixture.json; it is not a fixture this script wrote, and it is "
                        "left as it is")


def publish(state: str, staged: Path, folder: Path, out: Path) -> None:
    """Moves a checked fixture from its staging folder to `folder`. A fixture published there is first moved to
    out/.retired/ (and back if the publish fails); a folder there without a fixture.json is refused."""
    retired = None
    if folder.exists():
        if not (folder / "fixture.json").is_file():
            raise occupied(state, folder)
        retired = own_folder(out / RETIRED, state) / state
        try:
            folder.rename(retired)
        except OSError as error:
            raise FixtureError(f"{state}: the published fixture could not be set aside, so it stays: {error}") from None
    try:
        staged.rename(folder)
    except OSError as error:
        if retired is not None and not folder.exists():
            retired.rename(folder)
        raise FixtureError(f"{state}: the checked fixture could not be published: {error}") from None


def write(writer: Path, state: str, letters: list[list[int]], out: Path, run=subprocess.run) -> dict:
    """Writes one fixture and answers its index row; FixtureError when it fails or does not match. The writer writes
    into a staging folder this call makes; the fixture is checked there and only then published as out/<state>/. A
    published fixture stays until its replacement is checked and is then kept under out/.retired/; a failure removes
    only this call's staging folder."""
    folder = out / state
    sample = sample_digests(state)
    if folder.exists() and not (folder / "fixture.json").is_file():
        raise occupied(state, folder)
    published = read_record(folder / "fixture.json")
    if published is not None and not matches(published, sample) and published.get("word") == letters:
        return {"state": state, "letters": len(letters), "kept": True}
    stage = own_folder(out / STAGING, state)
    try:
        staged, word_path = stage / "fixture", stage / "word.json"
        word_path.write_text(json.dumps({"format": WORD_FORMAT, "state": state, "letters": letters}) + "\n",
                             encoding="utf-8", newline="\n")
        started = time.perf_counter()
        done = run([str(writer), "--assets", str(ASSETS), "--menu", str(MENU), "--out", str(staged),
                    "--word", str(word_path)], capture_output=True, text=True, timeout=3600)
        seconds = time.perf_counter() - started
        if done.returncode != 0:
            raise FixtureError(f"{state}: the writer exited with {done.returncode}: {done.stderr.strip()[-600:]}")
        record = read_record(staged / "fixture.json")
        if record is None:
            raise FixtureError(f"{state}: the writer wrote no readable fixture.json")
        differ = matches(record, sample)
        if differ:
            raise FixtureError(f"{state}: the fixture's {', '.join(differ)} differ from the sample's")
        word_path.rename(staged / "word.json")
        publish(state, staged, folder, out)
    finally:
        shutil.rmtree(stage, ignore_errors=True)
    reopen = [line[len(REOPEN):] for line in done.stdout.splitlines() if line.startswith(REOPEN)]
    return {"state": state, "letters": len(letters), "kept": False, "write_seconds": round(seconds, 1),
            "reopen_ms": int(reopen[-1]) if reopen else None, "digest": record["digest"]}


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--state", action="append", help="a sample state to write (default: every buildable one)")
    parser.add_argument("--out", type=Path, default=OUT, help="the fixtures folder (default: work/build/d02-fixtures)")
    parser.add_argument("--writer", type=Path, default=WRITER, help="the host's c600-shell-session-fixture")
    args = parser.parse_args(argv)
    identity = identity_items()
    every = words()
    states = [s["state"] for s in json.loads((SAMPLES / "states.json").read_text(encoding="utf-8"))["states"]]
    chosen = args.state or [s for s in states if s in every]
    unknown = [s for s in chosen if s not in every]
    if unknown:
        print(f"d02 fixtures: no word for {', '.join(unknown)}"
              + "".join(f" ({s}: built at {NOT_BUILT[s]})" for s in unknown if s in NOT_BUILT))
        return 2
    if not args.writer.is_file():
        print(f"d02 fixtures: no writer at {args.writer}; build the product first "
              "(renderer/shell/build_product.py makes it)")
        return 2
    out = args.out.resolve()
    index_path = out / "index.json"
    rows = {row["state"]: row for row in (json.loads(index_path.read_text(encoding="utf-8"))["states"]
                                          if index_path.is_file() else [])}
    failed = 0
    for state in chosen:
        letters, dropped = moving(every[state], identity)
        try:
            row = write(args.writer, state, letters, out)
        except FixtureError as error:
            print(f"FAIL {error}", flush=True)
            rows.pop(state, None)
            failed += 1
            continue
        if row["kept"] and state in rows:
            row = rows[state]
        row["identity_letters_left_out"] = dropped
        rows[state] = row
        print(f"PASS {state}: {row['letters']} letters" + ("" if row.get("write_seconds") is None else
              f", written in {row['write_seconds']} s, reopened in {row['reopen_ms']} ms"), flush=True)
        out.mkdir(parents=True, exist_ok=True)
        index_path.write_text(json.dumps({"format": FORMAT, "not_built": NOT_BUILT,
                                          "states": [rows[s] for s in states if s in rows]}, indent=1) + "\n",
                              encoding="utf-8")
    print(f"d02 fixtures: {len(chosen) - failed} of {len(chosen)} match their samples")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
