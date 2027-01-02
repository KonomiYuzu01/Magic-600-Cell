#!/usr/bin/env python3
"""Unit tests for style_sounds.py (SOUND.1, SOUND.2)."""

from __future__ import annotations

import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
STYLES = ROOT / "tools" / "looklab" / "data" / "design" / "styles"
SCRIPT = ROOT / "tools" / "design" / "style_sounds.py"
TEMP = tempfile.TemporaryDirectory()
INPUT_SETS = Path(TEMP.name) / "sets"

sys.path.insert(0, str(SCRIPT.parent))
import style_sounds  # noqa: E402


def setUpModule() -> None:
    """The sets as the import takes them, made again from what stands in the styles: the files and their written lines."""
    for style in style_sounds.KNOWN_STYLES:
        shutil.copytree(STYLES / style / "sounds", INPUT_SETS / style)
        lines = json.loads((STYLES / style / "sounds.json").read_text("utf-8"))["lines"]
        (INPUT_SETS / style / "line.json").write_text(json.dumps(lines), "utf-8")


def tearDownModule() -> None:
    TEMP.cleanup()


def run_cli(*args: str, decoder: bool = False) -> subprocess.CompletedProcess[str]:
    """Without the outer decoder but where a test is about it: reading 308 files with it takes most of a minute."""
    if not decoder and "--no-decoder" not in args:
        args = (*args, "--no-decoder")
    return subprocess.run(
        [sys.executable, str(SCRIPT), *args],
        capture_output=True,
        text=True,
        check=False,
    )


def copy_sets(dst: Path) -> Path:
    shutil.copytree(INPUT_SETS, dst)
    return dst


class StyleSoundsTests(unittest.TestCase):
    def test_what_stands_in_the_repository_is_whole(self) -> None:
        found = run_cli("--check", str(STYLES), "--no-decoder")
        self.assertEqual(found.returncode, 0, found.stderr)
        self.assertIn("308 files", found.stdout)

    def test_import_determinism_and_check_with_decoder(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            t = Path(tmp)
            out1 = t / "styles1"
            out2 = t / "styles2"
            r1 = run_cli(str(INPUT_SETS), str(out1), decoder=True)
            self.assertEqual(r1.returncode, 0, r1.stderr)
            r2 = run_cli(str(INPUT_SETS), str(out2), decoder=True)
            self.assertEqual(r2.returncode, 0, r2.stderr)

            for style in style_sounds.KNOWN_STYLES:
                b1 = (out1 / style / "sounds.json").read_bytes()
                b2 = (out2 / style / "sounds.json").read_bytes()
                self.assertEqual(b1, b2, f"non-deterministic sounds.json for {style}")
                manifest = json.loads(b1.decode("utf-8"))
                self.assertEqual(manifest["format"], "magic600-style-sounds")
                self.assertEqual(manifest["version"], 1)
                self.assertEqual(manifest["style"], style)
                if shutil.which("ffmpeg"):
                    first_clip = manifest["sounds"]["turn"]["files"][0]
                    self.assertIn("peak", first_clip)
                    self.assertGreater(first_clip["peak"], 0.0)

            rc = run_cli("--check", str(out1))
            self.assertEqual(rc.returncode, 0, rc.stderr)
            rc2 = run_cli("--check", str(INPUT_SETS), str(out1), decoder=True)
            self.assertEqual(rc2.returncode, 0, rc2.stderr)

    def test_no_decoder_omits_peak_and_keeps_granule_ms(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            t = Path(tmp)
            out1 = t / "styles1"
            out2 = t / "styles2"
            r1 = run_cli(str(INPUT_SETS), str(out1), "--no-decoder")
            self.assertEqual(r1.returncode, 0, r1.stderr)
            self.assertIn("peak", r1.stderr.lower())
            r2 = run_cli(str(INPUT_SETS), str(out2), "--no-decoder")
            self.assertEqual(r2.returncode, 0, r2.stderr)

            for style in style_sounds.KNOWN_STYLES:
                b1 = (out1 / style / "sounds.json").read_bytes()
                b2 = (out2 / style / "sounds.json").read_bytes()
                self.assertEqual(b1, b2)
                manifest = json.loads(b1.decode("utf-8"))
                for entry in manifest["sounds"].values():
                    for clip in entry["files"]:
                        self.assertNotIn("peak", clip)
                        self.assertIsInstance(clip["ms"], int)
                        self.assertGreater(clip["ms"], 0)

            rc = run_cli("--check", str(out1), "--no-decoder")
            self.assertEqual(rc.returncode, 0, rc.stderr)

    def test_refuses_missing_file_in_sets(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            t = Path(tmp)
            sets = copy_sets(t / "sets")
            (sets / "graphite" / "turn-8.ogg").unlink()
            res = run_cli(str(sets), str(t / "styles"), "--no-decoder")
            self.assertNotEqual(res.returncode, 0)
            self.assertIn("missing file", res.stderr.lower())

    def test_refuses_missing_sound_name(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            t = Path(tmp)
            sets = copy_sets(t / "sets")
            (sets / "paper" / "done-0.ogg").unlink()
            res = run_cli(str(sets), str(t / "styles"), "--no-decoder")
            self.assertNotEqual(res.returncode, 0)
            self.assertIn("missing sound name", res.stderr.lower())
            self.assertIn("done", res.stderr)

    def test_refuses_missing_style_folder(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            t = Path(tmp)
            sets = copy_sets(t / "sets")
            shutil.rmtree(sets / "paper-bold")
            res = run_cli(str(sets), str(t / "styles"), "--no-decoder")
            self.assertNotEqual(res.returncode, 0)
            self.assertIn("paper-bold", res.stderr)

    def test_refuses_extra_file_in_sets_and_check(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            t = Path(tmp)
            sets = copy_sets(t / "sets")
            (sets / "graphite" / "extra.txt").write_text("stray", encoding="utf-8")
            res = run_cli(str(sets), str(t / "styles"), "--no-decoder")
            self.assertNotEqual(res.returncode, 0)
            self.assertIn("extra file", res.stderr.lower())

        with tempfile.TemporaryDirectory() as tmp:
            t = Path(tmp)
            sets = copy_sets(t / "sets")
            # Extra variant beyond SOUND.2 count
            shutil.copyfile(sets / "graphite" / "turn-0.ogg", sets / "graphite" / "turn-9.ogg")
            res = run_cli(str(sets), str(t / "styles"), "--no-decoder")
            self.assertNotEqual(res.returncode, 0)
            self.assertIn("extra file", res.stderr.lower())

        with tempfile.TemporaryDirectory() as tmp:
            t = Path(tmp)
            styles = t / "styles"
            self.assertEqual(run_cli(str(INPUT_SETS), str(styles), "--no-decoder").returncode, 0)
            (styles / "graphite" / "sounds" / "notes.txt").write_text("extra", encoding="utf-8")
            res = run_cli("--check", str(styles), "--no-decoder")
            self.assertNotEqual(res.returncode, 0)
            self.assertIn("extra file", res.stderr.lower())

    def test_refuses_unknown_sound_name(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            t = Path(tmp)
            sets = copy_sets(t / "sets")
            shutil.copyfile(sets / "graphite" / "done-0.ogg", sets / "graphite" / "chime-0.ogg")
            res = run_cli(str(sets), str(t / "styles"), "--no-decoder")
            self.assertNotEqual(res.returncode, 0)
            self.assertIn("unknown sound name", res.stderr.lower())
            self.assertIn("chime", res.stderr)

    def test_refuses_variant_gap(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            t = Path(tmp)
            sets = copy_sets(t / "sets")
            (sets / "graphite" / "turn-3.ogg").unlink()
            res = run_cli(str(sets), str(t / "styles"), "--no-decoder")
            self.assertNotEqual(res.returncode, 0)
            self.assertIn("gap", res.stderr.lower())
            self.assertIn("turn", res.stderr)

        with tempfile.TemporaryDirectory() as tmp:
            t = Path(tmp)
            sets = copy_sets(t / "sets")
            (sets / "paper" / "grow-0.ogg").unlink()
            res = run_cli(str(sets), str(t / "styles"), "--no-decoder")
            self.assertNotEqual(res.returncode, 0)
            self.assertIn("gap", res.stderr.lower())
            self.assertIn("grow", res.stderr)

    def test_refuses_sha256_mismatch_in_check(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            t = Path(tmp)
            styles = t / "styles"
            self.assertEqual(run_cli(str(INPUT_SETS), str(styles), "--no-decoder").returncode, 0)
            # Swap two valid Ogg Vorbis files so Ogg parsing still succeeds but sha256 disagrees.
            shutil.copyfile(
                styles / "graphite" / "sounds" / "turn-1.ogg",
                styles / "graphite" / "sounds" / "turn-0.ogg",
            )
            res = run_cli("--check", str(styles), "--no-decoder")
            self.assertNotEqual(res.returncode, 0)
            self.assertIn("sha256", res.stderr.lower())

    def test_refuses_sha256_mismatch_in_checksum_list(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            t = Path(tmp)
            checksums: dict[str, str] = {}
            for style in style_sounds.KNOWN_STYLES:
                for p in sorted((INPUT_SETS / style).glob("*.ogg")):
                    checksums[f"{style}/{p.name}"] = style_sounds.sha256_file(p)
            checksums["graphite/turn-0.ogg"] = "0" * 64
            cpath = t / "checksums.json"
            cpath.write_text(json.dumps(checksums), encoding="utf-8")

            res = run_cli(str(INPUT_SETS), str(t / "styles"), "--checksums", str(cpath), "--no-decoder")
            self.assertNotEqual(res.returncode, 0)
            self.assertIn("sha256", res.stderr.lower())

    def test_refuses_wav_and_mp3(self) -> None:
        for ext in (".wav", ".mp3"):
            with self.subTest(ext=ext):
                with tempfile.TemporaryDirectory() as tmp:
                    t = Path(tmp)
                    sets = copy_sets(t / "sets")
                    (sets / "graphite" / f"turn-0{ext}").write_bytes(b"RIFF0000")
                    res = run_cli(str(sets), str(t / "styles"), "--no-decoder")
                    self.assertNotEqual(res.returncode, 0)
                    self.assertIn(ext, res.stderr.lower())

                with tempfile.TemporaryDirectory() as tmp:
                    t = Path(tmp)
                    styles = t / "styles"
                    self.assertEqual(run_cli(str(INPUT_SETS), str(styles), "--no-decoder").returncode, 0)
                    (styles / "paper" / "sounds" / f"bad{ext}").write_bytes(b"ID3")
                    res = run_cli("--check", str(styles), "--no-decoder")
                    self.assertNotEqual(res.returncode, 0)
                    self.assertIn(ext, res.stderr.lower())

    def test_refuses_line_naming_missing_variant_or_unknown_sound(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            t = Path(tmp)
            sets = copy_sets(t / "sets")
            lp = sets / "graphite" / "line.json"
            data = json.loads(lp.read_text(encoding="utf-8"))
            data["turn"].append(9)  # turn has 0..8 only
            lp.write_text(json.dumps(data), encoding="utf-8")
            res = run_cli(str(sets), str(t / "styles"), "--no-decoder")
            self.assertNotEqual(res.returncode, 0)
            self.assertIn("variant 9", res.stderr)

        with tempfile.TemporaryDirectory() as tmp:
            t = Path(tmp)
            sets = copy_sets(t / "sets")
            lp = sets / "graphite" / "line.json"
            data = json.loads(lp.read_text(encoding="utf-8"))
            data["mystery"] = [0]
            lp.write_text(json.dumps(data), encoding="utf-8")
            res = run_cli(str(sets), str(t / "styles"), "--no-decoder")
            self.assertNotEqual(res.returncode, 0)
            self.assertIn("unknown sound", res.stderr.lower())

    def test_refuses_missing_file_in_check(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            t = Path(tmp)
            styles = t / "styles"
            self.assertEqual(run_cli(str(INPUT_SETS), str(styles), "--no-decoder").returncode, 0)
            (styles / "paper-expanded" / "sounds" / "take-5.ogg").unlink()
            res = run_cli("--check", str(styles), "--no-decoder")
            self.assertNotEqual(res.returncode, 0)
            self.assertIn("missing file", res.stderr.lower())

    def test_refuses_corrupt_ogg(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            t = Path(tmp)
            sets = copy_sets(t / "sets")
            (sets / "graphite" / "done-0.ogg").write_bytes(b"not an ogg file at all" * 4)
            res = run_cli(str(sets), str(t / "styles"), "--no-decoder")
            self.assertNotEqual(res.returncode, 0)
            self.assertIn("ogg", res.stderr.lower())


if __name__ == "__main__":
    unittest.main()
