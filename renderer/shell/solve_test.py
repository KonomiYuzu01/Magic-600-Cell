"""ADR-D03's learning-curve solve test: planting and the driver (build framework, part 1, steps E4 and E5).

Planting (E4, row D03-T-03, the build half; PV-8). A unit's data is a copy of the data tree the shell stages
(`build_shell.stage`): `design/` (tools/looklab/data/design with the command table and the glossary terms), `samples/`
(without Track J's harness-only files) and `learn/`. `plant(defect, folder)` writes that copy into `folder/data` and
applies the defect's changes there with the operations of `track_j.plant_change` (set, negate, swap, char, mask_flip),
imported and not copied. A clean run's defect has no change. The unit then runs on that copy as its data root
(`--d02-data`). No product code changes for a defect, and the product has no fault switch (section 0.5).

A change names its file by its place in the copy (`design/keymap.json`, `samples/jumble/states.json`,
`learn/levels.json`) or by its repository path (`tools/looklab/data/design/keymap.json`,
`docs/progress/1.0/command-table.json`, `docs/progress/1.0/glossary/terms.json`, `tools/looklab/data/learn/...`).

The leak rules of D02's J0: the planted folder's name, the unit's dumps and its record never hold the words `plant`,
`defect`, `fable-` or `clean-` (`leaks`). The build never sees the sealed list: this file is tested with synthetic
defects written in the tests, and the driver reads the list only at run time, from the path the runner gives.

Standard library only; it calls no model.
"""
from __future__ import annotations

import sys

sys.dont_write_bytecode = True

import json
import shutil
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import build_shell  # noqa: E402
import track_j  # noqa: E402

ROOT = HERE.parents[1]
# The trees of a unit's data root, as build_shell.stage stages them beside the shell project.
TREES = ("design", "samples", "learn")
# The planted copy's folder inside the unit's out folder. Its name holds none of LEAKS.
DATA = "data"
# Repository paths of the files the data root holds, and their places in it.
PLACES = {
    "tools/looklab/data/design/": "design/",
    "tools/looklab/data/samples/": "samples/",
    "tools/looklab/data/learn/": "learn/",
    "docs/progress/1.0/command-table.json": "design/command-table.json",
    "docs/progress/1.0/glossary/terms.json": "design/glossary-terms.json",
}
# Words that never reach a unit's folder name, dumps or record: they would name a planted copy, a defect or a run's
# label (D02's J0 rule, track_j.LEAKS, for D03's list).
LEAKS = ("plant", "defect", "fable-", "clean-")


def copy_data(folder: Path) -> Path:
    """Writes the clean data root into folder/data, as build_shell.stage stages it; answers that folder."""
    data = folder / DATA
    data.mkdir(parents=True)
    shutil.copytree(build_shell.DESIGN, data / "design")
    shutil.copy2(build_shell.COMMANDS, data / "design" / "command-table.json")
    shutil.copy2(build_shell.COMMANDS.parent / "glossary" / "terms.json", data / "design" / "glossary-terms.json")
    shutil.copytree(build_shell.SAMPLES, data / "samples", ignore=build_shell.leave_out_harness_only)
    if build_shell.LEARN.is_dir():
        shutil.copytree(build_shell.LEARN, data / "learn")
    return data


def place(name: str) -> str:
    """A change's file as its place in the data root; a repository path is mapped by PLACES."""
    name = name.replace("\\", "/")
    for prefix, to in PLACES.items():
        if name == prefix or (prefix.endswith("/") and name.startswith(prefix)):
            return to + name[len(prefix):] if prefix.endswith("/") else to
    return name


def plant(defect: dict, folder: Path) -> list[str]:
    """Copies the data root into folder/data and applies the defect's changes; answers the files it changed, as
    places in the data root. A clean run's defect has no change. A change outside the three trees, to a file that is
    not JSON or not there, or one that leaves its value as it was, is refused before the unit starts."""
    data = copy_data(folder)
    root = data.resolve()
    docs: dict[str, object] = {}
    for change in defect.get("change") or []:
        name = place(str(change["file"]))
        target = (data / name).resolve()
        if root not in target.parents or name.split("/")[0] not in TREES or not target.is_file() \
                or target.suffix != ".json":
            raise ValueError(f"{defect.get('id', 'a change')}: {change['file']} is not a JSON file of the data root")
        if name not in docs:
            docs[name] = json.loads(target.read_text(encoding="utf-8"))
        try:
            track_j.plant_change(docs[name], change)
        except (KeyError, IndexError, TypeError, ValueError) as error:
            raise ValueError(f"{defect.get('id', 'a change')}: {name}: {error}") from None
    for name, doc in docs.items():
        (data / name).write_text(json.dumps(doc, ensure_ascii=False, indent=1) + "\n", encoding="utf-8", newline="\n")
    return sorted(docs)


def leaks(text: str) -> list[str]:
    """The words of LEAKS that a folder name, a dump or a record holds, in any case."""
    low = text.lower()
    return [word for word in LEAKS if word in low]
