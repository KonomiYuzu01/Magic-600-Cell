"""Astra D02-05: Track J's harness-only sample files never reach the product.

Track J's defect lists and its two sessions (`defects*.json`, `j0-session.json`, `j1-session.json`; track_j.plant
leaves them out of its planted copies) sit in Look Lab's samples tree. build_shell.stage and d02_run's ring-sheet data
folder copy that tree, so both leave them out, and build_product refuses a build that holds one, when it records the
build and when it verifies it. The samples tree here is synthetic, with marker files under the harness-only names: the
repository's own harness files are never opened. Nothing is built or launched.
"""
from __future__ import annotations

import hashlib
import importlib
import json
import sys
import unittest
import unittest.mock
from pathlib import Path

from test_d02_drawing import workspace_fixture

ROOT = Path(__file__).resolve().parents[1]
SHELL = ROOT / "renderer" / "shell"
HARNESS = ("jumble/defects.json", "jumble/defects-fable.json", "jumble/Defects-Sealed.json", "jumble/j0-session.json",
           "jumble/j1-session.json", "defects.json")
KEPT = ("jumble/states.json", "jumble/wj-ia-300/state.json", "jumble/seed7001-words.json", "research/panel.json")
MARKER = b'{"marker": "a harness-only name"}\n'


def shell_module(name: str):
    sys.path.insert(0, str(SHELL))
    try:
        return importlib.import_module(name)
    finally:
        sys.path.remove(str(SHELL))


def synthetic_samples(root: Path) -> Path:
    samples = root / "samples"
    for name, data in [(name, MARKER) for name in HARNESS] + [(name, b"{}\n") for name in KEPT]:
        (samples / name).parent.mkdir(parents=True, exist_ok=True)
        (samples / name).write_bytes(data)
    return samples


def files(folder: Path) -> set[str]:
    return {path.relative_to(folder).as_posix() for path in folder.rglob("*") if path.is_file()}


class HarnessOnlyFiles(unittest.TestCase):
    def setUp(self):
        self.build_shell = shell_module("build_shell")
        self.temp = self.enterContext(workspace_fixture("d02-harness-"))
        self.samples = synthetic_samples(self.temp / "source")
        self.enterContext(unittest.mock.patch.object(self.build_shell, "SAMPLES", self.samples))

    def test_the_names_are_the_ones_track_j_keeps_out_of_its_planted_copies(self):
        self.assertEqual(sorted(name for name in HARNESS if self.build_shell.harness_only(Path(name).name)),
                         sorted(HARNESS))
        self.assertFalse([name for name in KEPT if self.build_shell.harness_only(Path(name).name)])
        track = shell_module("track_j")
        folder = self.temp / "plant" / "clean-1"
        self.assertEqual(track.plant({"id": "clean-1", "change": []}, folder, source=self.samples), [])
        self.assertEqual(files(folder / "samples"), set(KEPT))

    def test_a_checked_answer_belongs_to_its_sealed_key(self):
        track = shell_module("track_j")
        answers, effort, checked = (self.temp / name for name in ("answers.json", "effort.json", "checked.json"))
        words = "the wrong unit"
        answers.write_text(json.dumps({"run-04": {"broken": True, "rules": [words]}}), encoding="utf-8")
        effort.write_text(json.dumps(dict.fromkeys(track.CAP, 1)), encoding="utf-8")

        def sitting(name, rule):
            root = self.temp / name / "j0"
            (root / "sealed").mkdir(parents=True)
            key = {"format": track.KEY_FORMAT, "nonce": name,
                   "runs": {"run-04": {"label": "opus-01", "broken": True, "rule": rule}}}
            (root / "sealed/key.json").write_text(json.dumps(key), encoding="utf-8")
            record = {"planted": 1, "defects": [{"id": "opus-01", "caught_driver": False}],
                      "replay": {"words": 9, "bound": 9, "problems": []}, "false_alarms": [],
                      "run_problems": {}, "packet": {"problems": []}}
            (root / track.J0_RECORD).write_text(json.dumps(record), encoding="utf-8")
            return root.parent

        a, b = sitting("a", "wrong-unit"), sitting("b", "caption-order")
        digest = hashlib.sha256((a / "j0/sealed/key.json").read_bytes()).hexdigest()
        judgment = {"format": track.CHECKED_FORMAT, "key_sha256": digest,
                    "runs": {"run-04": {"words": words, "names_defect": True}}}
        checked.write_text(json.dumps(judgment), encoding="utf-8")
        with unittest.mock.patch.object(track, "write_j0") as save:
            self.assertEqual(track.score(a, answers, effort, checked)[1]["caught_subagent"], 1)
            with self.assertRaisesRegex(ValueError, "key_sha256"):
                track.score(b, answers, effort, checked)
            del judgment["key_sha256"]
            checked.write_text(json.dumps(judgment), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "key_sha256"):
                track.score(a, answers, effort, checked)
            save.assert_called_once()

    def test_the_product_stage_leaves_them_out(self):
        project = self.temp / "staged"
        self.build_shell.stage(project)
        self.assertEqual(files(project / "samples"), set(KEPT))

    def test_the_ring_sheet_data_folder_leaves_them_out(self):
        run = shell_module("d02_run")
        folder = run.ring_sheet_data(self.temp / "runs" / "ring-sheet")
        self.assertEqual(folder, self.temp / "runs" / "ring-sheet-data")
        self.assertEqual(files(folder / "samples"), set(KEPT))
        self.assertTrue((folder / "opening.json").is_file())

    def test_a_product_build_that_holds_one_is_refused(self):
        build_product = shell_module("build_product")
        prepare_host = build_product.prepare_host
        build = self.temp / "20261130T000000Z"
        parts = {"native/sa2_interop.dll": b"core", "native/draw_vs.dxil": b"vs", "host/c600_shell_host.dll": b"host",
                 "lx4/c600_shell_lx4.dll": b"lx4", "editor/c600_shell_editor.dll": b"editor",
                 f"shell/project/{self.build_shell.ASSEMBLY}": b"asm", "shell/project/samples/jumble/states.json": b"{}",
                 "assets/manifest.json": b"{}", "menu/wj-I_a.json": b"{}", "runtime/c600-runtime.exe": b"runtime",
                 "session-fixture/fixture.json": b"{}", "session-fixture/session/journal": b"journal",
                 "session-fixture-jumble-on/fixture.json": b"{}",
                 "session-fixture-jumble-on/session/journal": b"jumbled journal"}
        for name, data in parts.items():
            (build / name).parent.mkdir(parents=True, exist_ok=True)
            (build / name).write_bytes(data)
        godot = self.temp / "godot" / prepare_host.GODOT_EXE
        godot.parent.mkdir()
        godot.write_bytes(b"godot")
        (build / build_product.KERNEL_LIST).write_text(json.dumps(build_product.kernel_list(build)),
                                                       encoding="utf-8", newline="\n")
        (build / "product.json").write_text(json.dumps(build_product.record(build, godot, "0" * 40, False)),
                                            encoding="utf-8", newline="\n")
        build_product.verify(build)

        for name in HARNESS:
            with self.subTest(name=name):
                planted = build / "shell" / "project" / "samples" / name
                planted.parent.mkdir(parents=True, exist_ok=True)
                planted.write_bytes(MARKER)
                with self.assertRaises(build_product.ProductError) as refused:
                    build_product.record(build, godot, "0" * 40, False)
                self.assertIn("harness-only", str(refused.exception))
                # A product.json that lists the file, as a build made before this check would: verify refuses it.
                listed = {part: {"path": path.relative_to(build).as_posix(), "sha256": prepare_host.sha256(path)}
                          for part, path in sorted(build_product.part_paths(build).items())}
                product = json.loads((build / "product.json").read_text(encoding="utf-8"))
                product["parts"] = listed
                product["identity"] = build_product.identity({part: row["sha256"] for part, row in listed.items()})
                (build / "product.json").write_text(json.dumps(product), encoding="utf-8", newline="\n")
                with self.assertRaises(build_product.ProductError) as refused:
                    build_product.verify(build)
                self.assertIn("harness-only", str(refused.exception))
                planted.unlink()
                (build / "product.json").write_text(json.dumps(build_product.record(build, godot, "0" * 40, False)),
                                                    encoding="utf-8", newline="\n")
                build_product.verify(build)


if __name__ == "__main__":
    unittest.main()
