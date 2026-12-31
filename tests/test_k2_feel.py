"""The way from the units' reports on the feel to one list that is worked off (renderer/shell/k2_reference: feel.py, feel_list.py): the measures
that the program's own record gives, `gather`, `check`, and the second reader's list beside a unit. `Never` holds what must never happen.
Everything is a stand-in: no window, no network, no model. Standard library only.
"""
from __future__ import annotations

import contextlib
import getpass
import hashlib
import io
import itertools
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parents[1]
FOLDER = ROOT / "renderer" / "shell" / "k2_reference"
sys.path[:0] = [str(FOLDER), str(ROOT / "tests")]

import fakes  # noqa: E402
import feel  # noqa: E402
import feel_list  # noqa: E402
import private_record  # noqa: E402
import record  # noqa: E402
import spend  # noqa: E402
import test_k2_driver as played  # noqa: E402

SECOND = 1_000_000_000  # in nanoseconds
NAME = "Ada Lovelace"  # stands on the list of the person's private texts
COMMIT = subprocess.run(["git", "-C", str(ROOT), "rev-parse", "HEAD"], capture_output=True, text=True).stdout.strip()
DONE = {"commit": COMMIT, "test": "tests/test_k2_feel.py::Never"}
CHOSEN = {"is": "later", "by": "the owner, 2 January 2027"}
CLAUSE = "ADR-D03.16"


def sha(text: str) -> str:
    return hashlib.sha256(text.encode()).hexdigest()


def one(moment="the first turn", gives_up=False, **more) -> dict:
    """A suggestion."""
    return {"moment": moment, "seen": "nothing moved", "feels": "slowed", "cause": "no sign of work", "change": "show that it computes",
            "size": "small", "rule": "none", "helped": "nobody presses twice", "gives_up": gives_up} | more


def broken(moment="the entry", **more) -> dict:
    return {"moment": moment, "seen": "Escape did nothing", "expected": "the menu closes"} | more


def keep(moment="the task", **more) -> dict:
    return {"moment": moment, "seen": "undo", "why": "it takes back what I did"} | more


def form(*suggestions: dict, breaks: tuple = (), keeps: tuple = ()) -> dict:
    return {"suggestions": list(suggestions), "broken": list(breaks), "keep": list(keeps)}


def unescaped(text: str) -> str:
    """What a reader of list.md sees."""
    return re.sub(r"\\([!-/:-@\[-`{-~])", r"\1", text.replace("<br>", "\n"))


class Case(unittest.TestCase):
    """A run's folder with units as play.py leaves them, and a folder for the list."""

    def setUp(self) -> None:
        place = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        self.addCleanup(place.cleanup)
        self.folder = Path(place.name).resolve()
        self.run, self.out = self.folder / "run", self.folder / "out"
        for patch in (mock.patch.object(record.os, "fsync"), mock.patch.object(spend, "LEDGER", self.folder / "spend" / "ledger.jsonl")):
            patch.start()
            self.addCleanup(patch.stop)

    def unit(self, name="trial/M1/1", report=None, end=("finished", "finish"), part="evidence", rows=(), second=None, file=True, last=True, **result) -> Path:
        """The folder of a unit that ended so, with this report of the solver's and this list of the second reader's."""
        folder = self.run / name.replace("/", "-") / "unit"
        folder.mkdir(parents=True, exist_ok=True)
        if file:
            (folder / "private.txt").write_text(NAME + "\n", encoding="utf-8")
            (folder / "unit.json").write_text(json.dumps({"unit": name, "private": str(folder / "private.txt"), "world": str(self.folder / "world")}), encoding="utf-8")
        if end:
            evidence = record.Evidence(folder / part, self.folder / "world", self.folder / "marks" / f"{name.replace('/', '.')}.{part}.json")
            evidence.put("began", active=0.0, pins={"unit": name})
            for kind, fields in rows:
                evidence.put(kind, active=1.0, **fields)
            if report:
                evidence.put("report", active=1.0, report=None, faults=["it holds no JSON object"])  # the first answer did not fit
                evidence.put("report", active=1.0, report=report, faults=[])
            if last:
                evidence.put("result", **{"active": 1.0, "unit": name, "class": end[0], "reason": end[1], "stops_run": False, "note": "", "report": result.pop("report_asked", bool(report))} | result)
        if second:
            self.second(folder, second)
        return folder

    def second(self, folder: Path, report: dict) -> None:
        """The second reader hands in a list for this unit."""
        file = self.folder / f"{feel_list.named(folder).replace('/', '.')}.json"
        file.write_text(json.dumps(report), encoding="utf-8")
        self.assertEqual(self.say("take", str(file), str(folder))[0], 0)

    def say(self, *argv: str) -> tuple[int, str]:
        with contextlib.redirect_stdout(io.StringIO()) as said, contextlib.redirect_stderr(said):
            code = feel.main(list(argv))
        return code, said.getvalue()

    def gather(self, *more: str) -> dict:
        code, said = self.say("gather", str(self.run), "--out", str(self.out), *more)
        self.assertEqual(code, 0, said)
        return self.list()

    def refused(self, words: str, *more: str) -> str:
        """The gathering is refused with these words, and what lies in the folder for the list stays as it is."""
        before = self.files()
        code, said = self.say("gather", str(self.run), "--out", str(self.out), *more)
        self.assertEqual(code, 2, said)
        self.assertIn(words, said)
        self.assertEqual(self.files(), before)
        return said

    def files(self) -> dict[str, bytes]:
        return {path.name: path.read_bytes() for path in self.out.glob("*")}

    def list(self) -> dict:
        return json.loads((self.out / "list.json").read_text(encoding="utf-8"))

    def edit(self, **fields: dict) -> None:
        """What a person writes into the list: fields of rows, by the last part of a row's id."""
        whole = self.list()
        for row in [*whole["rows"], *whole["missing"], *whole["keep"]]:
            row |= fields.get(row["id"].rsplit(".", 1)[1].replace("-", "_"), {})
        (self.out / "list.json").write_text(json.dumps(whole, indent=1), encoding="utf-8")

    def row(self, end: str, whole: dict | None = None, part="rows") -> dict:
        return next(row for row in (whole or self.list())[part] if row["id"].endswith(end))

    def check(self) -> tuple[int, str]:
        return self.say("check", str(self.out / "list.json"))


class Never(Case):
    def test_a_word_of_a_report_is_changed_or_lost(self):
        odd = "  a | b\nc `d` *e* _f_ <g> & #h \\ \u00e9\u4e2d \"i\" [j](k) $l$  "
        reports = [form(*(one(seen=f"{odd}{who}{number}", moment=f"{odd}{who}{number}", rule=f"{odd}{who}{number}") for number in range(10)),
                        breaks=tuple(broken(f"{odd}{who}b{number}", expected=f"{odd}{who}{number}") for number in range(20)),
                        keeps=tuple(keep(why=f"{odd}{who}{number}") for number in range(20))) for who in ("s", "r")]
        self.unit(report=reports[0], second=reports[1])
        whole, shown = self.gather(), unescaped((self.out / "list.md").read_text(encoding="utf-8"))
        for who, report in zip(("solver", "second reader"), reports):
            for part, letter in (("suggestions", ""), ("broken", "b"), ("keep", "k")):
                found = [{field: row[field] for field in feel.FORM[part]["fields"]} for row in [*whole["rows"], *whole["keep"]]
                         if re.fullmatch(rf"{feel_list.READERS[who]}{letter}\d+", row["id"][11:])]
                self.assertEqual(found, report[part])
            for row in [*report["suggestions"], *report["broken"], *report["keep"]]:
                for text in row.values():
                    self.assertTrue(type(text) is bool or text in shown, text)
        for line in (self.out / "list.md").read_text(encoding="utf-8").splitlines():
            if line.startswith("| ") and "---" not in line:  # nothing of a text acts as Markdown
                self.assertRegex(re.sub(r"\\[!-/:-@\[-`{-~]|<br>", "", line), r"^\|[^|`*_{}\[\]<>#~&$\\]*(?:(\|[^|`*_{}\[\]<>#~&$\\]*){1,2}|(\|[^|`*_{}\[\]<>#~&$\\]*){6})\|$")
        for change in ({"seen": "something moved"}, {"kind": "suggestion", "gives_up": False}, {"feels": "pleased"}):
            self.edit(s1=change if "kind" not in change else change | {"kind": "fault"})
            self.refused("trial.M1.1.s1 says something else")
            self.edit(s1={name: self.row(".s1", whole)[name] for name in ("seen", "kind", "gives_up", "feels")})
        self.gather()
        self.edit(sk1={"why": "no reason"})
        self.refused("trial.M1.1.sk1 says something else")

    def test_a_row_of_the_old_list_is_lost(self):
        folder = self.unit(report=form(one()), second=form(one()))
        self.gather()
        (folder / "second.json").rename(folder / "elsewhere.json")
        self.refused("trial.M1.1.s1 of the old list")
        (folder / "elsewhere.json").rename(folder / "second.json")
        folder.parent.rename(self.folder / "gone")
        self.unit("trial/M2/1", form(), second=form())
        self.refused("trial.M1.1.s1 of the old list")

    def test_a_fault_is_shown_as_a_suggestion(self):
        self.unit(report=form(one(), one(gives_up=True), breaks=(broken(),)), second=form(one(gives_up=True), breaks=(broken(),)))
        self.unit("trial/M2/1", form(), ("solver", "minutes used up"), second=form())
        self.unit("trial/M3/1", None, ("product", "crash"))
        self.unit("trial/M4/1", None, ("infrastructure", "lost focus"))
        self.unit("trial/M5/1", form(), second=form())
        whole = self.gather("--failed", "trial/M5/1")
        self.assertEqual({row["id"][6:]: row["kind"] for row in whole["rows"]}, {
            "M1.1.s1": "suggestion", "M1.1.s2": "fault", "M1.1.sb1": "fault", "M1.1.r1": "fault", "M1.1.rb1": "fault", "M2.1.end": "fault", "M3.1.end": "fault", "M4.1.end": "fault",
            "M5.1.end": "fault"})
        self.assertEqual((self.row("M2.1.end")["end"], self.row("M5.1.end")["by"]), ("solver: minutes used up", "checker"))
        self.gather()  # what the checker said once stays
        self.assertEqual(self.row("M5.1.end")["kind"], "fault")
        for row, change in (("s2", {"kind": "suggestion", "choice": CHOSEN}), ("sb1", {"kind": "suggestion", "choice": CHOSEN, "clause": CLAUSE}), ("end", {"kind": "suggestion", "choice": CHOSEN})):
            self.gather()
            self.edit(**{row: change})
            self.assertRegex(self.check()[1], rf"\.{row}: its kind is not the one")
            (self.out / "list.json").unlink()
        self.refused("trial/M9/1 is no unit", "--failed", "trial/M9/1")

    def test_a_second_gathering_opens_or_closes_a_row(self):
        self.unit(report=form(one(), one(gives_up=True), one(), one(gives_up=True)), second=form(one("the entry")))
        self.unit("trial/M2/1", None, None)
        first = self.gather()
        self.assertEqual({row.get("closed", row.get("choice")) for row in [*first["rows"], *first["missing"]]}, {None})
        self.assertEqual({row["clause"] for row in first["rows"]}, {None})
        self.edit(s1={"choice": CHOSEN}, s2={"closed": DONE, "clause": "none"}, s3={"clause": CLAUSE}, not_begun={"closed": {"owner": "not played, 2 January 2027"}})
        kept = self.list()
        self.unit("trial/ES/1", form(one()), second=form(one()))  # it stands before the others
        whole = self.gather()
        for part in ("rows", "missing", "keep"):
            self.assertEqual([row for row in whole[part] if ".ES." not in row["id"]], kept[part])
        self.assertEqual([row["id"][6:] for row in whole["rows"] if row.get("closed") or row.get("choice")], ["M1.1.s1", "M1.1.s2"])
        self.assertEqual([row["clause"] for row in whole["rows"] if ".M1." in row["id"]], [None, "none", CLAUSE, None, None])
        self.edit(s2={"closed": "yes"})  # not what `check` wants, and still not this program's to change
        self.assertEqual(self.gather()["rows"], self.list()["rows"])
        self.assertEqual(self.row("M1.1.s2")["closed"], "yes")
        self.edit(s3={"clause": ["ADR-D03.16"]})
        self.assertEqual((self.gather()["rows"], self.row("M1.1.s3")["clause"]), (self.list()["rows"], ["ADR-D03.16"]))

    def test_the_output_names_a_path_the_account_or_a_key(self):
        drive, home = "D:" + "\\w\\secret", "/ho" + "me/ada/x"
        texts = {"a path": (drive, "D:" + "/w", home, "\\\\server\\share\\x", str(Path.home())), "a key": ("sk-" + "ant-api03-abcdefgh", "AIza" + "S" * 30),
                 "a private text": (f"I am {getpass.getuser()}.", NAME.upper())}
        account = {"USERNAME": getpass.getuser()}
        for kind, found in texts.items():
            for number, text in enumerate(found):
                with self.subTest(kind, number=number), mock.patch.dict(os.environ, account):
                    self.setUp()
                    self.unit(report=form(one(), one(change=f"see {text} there")), second=form())
                    said = self.refused("trial.M1.1.s2")
                    self.assertIn("`change`", said)
                    self.assertNotIn(text.lower(), said.lower())
                    self.assertFalse(self.out.exists() and any(self.out.iterdir()))
        self.setUp()
        self.unit(report=form(one(seen="see http://x.example, either/or: a/b, End/Home/PageUp, and task-kind-of-a-thing")), second=form(one(seen="1:/2")))
        whole = self.gather()
        self.assertEqual(whole["rows"][0]["evidence"], {"unit": "trial/M1/1", "part": "evidence", "row": 3, "number": 1})
        for data in self.files().values():
            for text in (str(self.folder), self.folder.as_posix(), json.dumps(str(self.folder))[1:-1], getpass.getuser()):
                self.assertNotIn(text.encode(), data)
        (self.run / "trial-M1-1" / "unit" / "unit.json").write_text("{", encoding="utf-8")
        self.assertNotIn(self.folder.name, self.refused("cannot be read"))
        said = self.say("gather", str(self.folder / "nowhere"), "--out", str(self.out))
        self.assertEqual(said, (2, "a folder of the run cannot be read\n"))

    def test_what_a_person_writes_into_the_list_is_kept_or_refused(self):
        self.unit(report=form(one(gives_up=True), one(), breaks=(broken(),)), second=form())
        self.unit("trial/M2/1", None, None)
        self.gather()
        whole = (self.out / "list.json").read_bytes()
        for fields, words in (({"s1": {"choice": CHOSEN}}, "trial.M1.1.s1 says something else"), ({"s2": {"closed": DONE}}, "trial.M1.1.s2 says something else"),
                              ({"s1": {"closed": {"owner": "see D:" + "/w/x"}}}, "trial.M1.1.s1: `closed` names a path"),
                              ({"sb1": {"clause": CLAUSE}}, "trial.M1.1.sb1 says something else"), ({"s2": {"clause": "D:" + "/w/x"}}, "trial.M1.1.s2: `clause` names a path"),
                              ({"s2": {"choice": CHOSEN | {"by": NAME}}}, "trial.M1.1.s2: `choice` names a path"),
                              ({"not_begun": {"closed": {"owner": NAME}}}, "trial.M2.1.not-begun: `closed` names a path")):
            with self.subTest(words):
                self.edit(**fields)
                self.assertNotIn(NAME, self.refused(words))
                (self.out / "list.json").write_bytes(whole)

    def test_a_private_list_that_is_gone_is_said(self):
        folder = self.unit(report=form(one()), second=form())
        (folder / "private.txt").unlink()
        self.assertIn("trial/M1/1: its list of private texts is not there", self.say("gather", str(self.run), "--out", str(self.out))[1])

    def test_a_report_of_one_run_is_taken_for_another(self):
        folder = self.unit(report=form(one()), second=form())
        self.unit("other/M2/1", form(one()), second=form())
        self.refused("more than one run: other, trial")
        self.setUp()
        folder = self.unit(report=form(one()), second=form())
        file = folder / "unit.json"
        file.write_text(file.read_text(encoding="utf-8").replace("trial/M1/1", "later/M1/1"), encoding="utf-8")
        self.refused("later/M1/1 holds the evidence of trial/M1/1")
        file.unlink()  # the evidence itself says whose it is
        self.assertEqual(self.gather()["run"], "trial")
        kept = folder.parent.rename(self.folder / "gone") / "unit" / "second.json"
        self.refused("there is no unit")
        folder = self.unit("later/M1/1", form(one()), second=form())
        self.refused("the old list is that of the run trial")
        for path in self.out.iterdir():
            path.unlink()
        (folder / "second.json").write_bytes(kept.read_bytes())
        self.refused("later/M1/1 holds a second reader's list of trial/M1/1")
        self.setUp()
        shutil.copytree(self.unit(report=form(one())), self.run / "copy")
        self.refused("trial/M1/1 stands there twice")
        self.setUp()
        self.unit("trial/M77/1", form(one()))
        self.refused("trial/M77/1 is a unit of no task")

    def test_the_second_reader_sees_the_solvers_list_before_its_own_stands(self):
        folder = self.unit(report=form(one(seen="quiet corner", gives_up=True), one(seen="quiet corner"), keeps=(keep(seen="quiet corner"),)))
        self.unit("trial/M2/1", form(one(seen="loud corner")), second=form())
        code, said = self.say("gather", str(self.run), "--out", str(self.out))
        whole = self.list()
        self.assertEqual((code, [row["id"] for row in whole["rows"]], whole["keep"]), (0, ["trial.M2.1.s1"], []))
        self.assertEqual([row["id"] for row in whole["missing"]], ["trial.M1.1.no-second"])
        self.assertNotIn("quiet corner", said + "".join(data.decode() for data in self.files().values()))
        self.assertNotIn("give", json.dumps([whole["missing"], whole["units"]]))
        self.assertEqual(self.check()[0], 1)
        self.assertNotIn("quiet corner", self.say("read", str(folder / "evidence"), "--blind")[1])
        self.second(folder, form(one(seen="mine")))
        self.assertEqual([row["seen"] for row in self.gather()["rows"]], ["quiet corner", "quiet corner", "mine", "loud corner"])
        file = self.folder / "mine.json"
        self.assertEqual(self.say("take", str(file), str(folder))[0], 1)  # by now it may have seen the solver's
        self.assertEqual([row["seen"] for row in self.gather()["rows"]], ["quiet corner", "quiet corner", "mine", "loud corner"])

    def test_a_damaged_report_is_read_as_an_empty_one(self):
        def cut(path, change):
            data = path.read_bytes()
            path.write_bytes(change(data))
            return lambda: path.write_bytes(data)
        folder = self.unit(report=form(one()), second=form(one()))
        log, second = folder / "evidence" / "log-1.jsonl", folder / "second.json"
        lines = log.read_bytes().splitlines(keepends=True)
        for path, change, state in ((log, lambda data: data[:-20], "damaged"), (log, lambda data: data.replace(b"nothing moved", b"nothing"), "damaged"),
                                    (log, lambda _: b"".join(lines[:2] + lines[3:]), "damaged"), (log, lambda _: b"".join(lines[:-1]), "not-ended"),
                                    (log, lambda _: lines[0][:30], "damaged"), (log, lambda _: b"", "damaged"),
                                    (second, lambda data: data[:-20], "second-damaged"), (second, lambda _: b"", "second-damaged"),
                                    (second, lambda _: b'{"format": "m600-k2-feel-second/1"}', "second-damaged"),
                                    (second, lambda data: data.replace(b'"slowed"', b'"quick"'), "second-damaged")):
            with self.subTest(state):
                back = cut(path, change)
                whole = self.gather()
                self.assertEqual(([row["id"] for row in whole["missing"]], whole["rows"]), ([f"trial.M1.1.{state}"], []))
                self.assertEqual(self.check()[0], 1)
                back()
                (self.out / "list.json").unlink()
        self.gather()
        cut(log, lambda data: data[:-20])
        self.refused("of the old list")  # it was there already
        for rows, result in (((), {"report": True}), ((("report", {"report": form(), "faults": []}),), {"report": False}),
                             ((("report", {"report": {"suggestions": []}, "faults": []}),), {"report": True})):
            self.setUp()
            self.unit(rows=rows, **result)
            self.assertEqual([row["id"] for row in self.gather()["missing"]], ["trial.M1.1.damaged"])

    def test_a_list_that_cannot_be_read_is_replaced(self):
        self.unit(report=form(one()), second=form())
        self.gather()
        self.edit(s1={"choice": CHOSEN})
        whole = (self.out / "list.json").read_bytes()
        for data in (whole[:-9], b"", b"[]", b'{"format": "m600-k2-feel-list/1"}', whole.replace(b'"trial.M1.1.s1"', b"5")):
            (self.out / "list.json").write_bytes(data)
            self.refused("the old list cannot be read")
            self.assertEqual(self.check()[0], 1)

    def test_a_crash_leaves_half_a_list(self):
        self.unit(report=form(one()), second=form())
        self.gather()
        self.edit(s1={"choice": CHOSEN})
        before = self.files()
        self.unit("trial/M2/1", form(one()), second=form())
        real_open, real_replace, whole = open, os.replace, {}
        for step in itertools.count(1):
            left = itertools.count(1)

            def dies(real, *given, **more):
                if next(left) == step:
                    raise KeyboardInterrupt
                return real(*given, **more)

            class Half:
                """A file that takes half of what it gets."""
                def __init__(self, file):
                    self.file = file

                def __enter__(self):
                    return self

                def __exit__(self, *_):
                    self.file.close()

                def write(self, data):
                    if next(left) == step:
                        self.file.write(data[:len(data) // 2])
                        self.file.flush()
                        raise KeyboardInterrupt
                    return self.file.write(data)

                def __getattr__(self, name):
                    return getattr(self.file, name)

            def opens(path, mode="r", *given, **more):
                file = real_open(path, mode, *given, **more)
                return Half(file) if "w" in mode else file
            with mock.patch.object(feel_list, "open", opens, create=True), mock.patch.object(feel_list.os, "replace", lambda *given: dies(real_replace, *given)):
                try:
                    self.say("gather", str(self.run), "--out", str(self.out))
                    break
                except KeyboardInterrupt:
                    pass
            now = {name: data for name, data in self.files().items() if not name.endswith(".new")}
            whole |= {step: now["list.json"] != before["list.json"]}
            self.assertEqual(json.loads(now["list.json"])["rows"][0]["choice"], CHOSEN)
            self.assertTrue(now["list.md"] == before["list.md"] or now["list.md"].endswith(b"\n") and b"trial.M2.1.s1" in now["list.md"])
        self.assertEqual(whole, {1: False, 2: False, 3: False, 4: True})  # two files written, and then two put in place
        self.assertEqual(sorted(self.files()), ["list.json", "list.md"])

    def test_the_evidence_is_written_to(self):
        folder = self.unit(report=form(one()), second=form())
        self.assertEqual(self.say("gather", str(self.run), "--out", str(folder / "evidence"))[0], 2)
        self.assertEqual(self.say("gather", str(self.run), "--out", str(folder))[0], 2)
        self.assertEqual(sorted(path.name for path in folder.iterdir()), ["evidence", "private.txt", "second.json", "unit.json"])


    def test_a_list_that_is_held_back_passes_for_one_that_is_done(self):
        """The owner may say that no second reader comes. Then the solver's rows have to stand there before anything counts as done."""
        folder = self.unit(report=form(one(gives_up=True), one()))
        self.gather()
        self.edit(no_second={"closed": DONE})
        self.assertIn("trial.M1.1.no-second", self.check()[1])
        self.assertEqual(self.gather()["rows"], [])
        self.edit(no_second={"closed": {"owner": "no second reader here, 2 January 2027"}})
        code, said = self.check()
        self.assertEqual((code, said), (1, "trial/M1/1: the solver's list is held back; gather once more\n"))
        self.assertEqual([row["id"] for row in self.gather()["rows"]], ["trial.M1.1.s1", "trial.M1.1.s2"])
        self.assertEqual(self.check()[1].count("trial.M1.1.s"), 2)
        self.edit(s1={"closed": DONE, "clause": CLAUSE}, s2={"choice": CHOSEN, "clause": CLAUSE})
        self.assertEqual((self.check()[0], self.gather()["rows"]), (0, self.list()["rows"]))

    def test_a_second_list_is_taken_after_the_solvers_was_shown(self):
        folder, file, late = self.unit(report=form(one(seen="quiet corner"))), self.folder / "trial.M1.1.json", form(one("somewhere else"))
        file.write_text(json.dumps(late), encoding="utf-8")
        self.gather()
        self.edit(no_second={"closed": {"owner": "no second reader here, 2 January 2027"}})
        whole = self.gather()
        self.assertEqual([row["id"] for row in whole["rows"]], ["trial.M1.1.s1"])
        before = sorted(path.name for path in folder.iterdir())
        code, said = self.say("take", str(file), str(folder))
        self.assertEqual((code, said), (1, "trial/M1/1: the solver's list was shown already, and no second list is taken after that\n"))
        self.assertEqual(sorted(path.name for path in folder.iterdir()), before)
        self.assertNotIn("quiet corner", "".join(path.read_text(encoding="utf-8") for path in folder.glob("*.json")))
        self.assertEqual(self.gather(), whole)  # and nothing is blocked by the try
        shown = folder / "shown.json"
        shown.rename(folder / "elsewhere")
        self.second(folder, late)
        (folder / "elsewhere").rename(shown)
        self.refused("trial/M1/1: the solver's list was shown before this second reader's stood there")
        for closed in (None, {"owner": "no second reader here, 2 January 2027"}):  # a word alone shows nothing before the next gathering
            self.setUp()
            folder = self.unit(report=form(one()))
            self.gather()
            self.edit(no_second={"closed": closed})
            self.second(folder, late)
            self.assertEqual([row["by"] for row in self.gather()["rows"]], ["solver", "second reader"])

    def test_the_solvers_list_is_shown_and_no_mark_says_so(self):
        """The marks are in place before the list is, and a gathering that is refused leaves none."""
        folder = self.unit(report=form(one(seen="see D:" + "/w/x")))
        self.gather()
        self.edit(no_second={"closed": {"owner": "no second reader here, 2 January 2027"}})
        self.refused("trial.M1.1.s1: `seen` names a path")
        self.assertFalse((folder / "shown.json").exists())
        self.setUp()
        folder, real, seen = self.unit(report=form(one())), os.replace, []
        self.gather()
        self.assertFalse((folder / "shown.json").exists())
        self.edit(no_second={"closed": {"owner": "no second reader here, 2 January 2027"}})
        with mock.patch.object(feel_list.os, "replace", lambda new, old: (seen.append(Path(old).name), real(new, old))):
            self.gather()
        self.assertEqual(seen, ["shown.json", "list.json", "list.md"])

    def test_a_reason_that_changed_keeps_the_word_on_the_old_one(self):
        folder = self.unit(report=form(one()), second=form(one()))
        whole, second = (folder / "second.json").read_bytes(), folder / "second.json"
        second.write_bytes(whole[:-20])
        self.gather()
        word = {"owner": "that list is lost, 2 January 2027"}
        self.edit(second_damaged={"closed": word})
        self.assertEqual(self.row(".second-damaged", self.gather(), "missing")["closed"], word)  # the same reason, and the solver's list is shown
        second.write_bytes(whole.replace(b'"head": "', b'"head": "0'))
        code, said = self.say("gather", str(self.run), "--out", str(self.out))
        self.assertEqual((code, self.row(".second-damaged", part="missing")["closed"]), (0, None), said)
        self.assertIn("trial.M1.1.second-damaged: its reason is another one now, and what closed it was not taken over", said)
        self.assertIn("trial.M1.1.second-damaged: the second reader's list was written from another evidence", self.check()[1])
        self.assertEqual([row["id"] for row in self.gather()["rows"]], ["trial.M1.1.s1"])  # what was shown stays
        self.setUp()  # a word on the one reason does not show the solver's list for the other
        folder = self.unit(report=form(one()), second=form(one()))
        (folder / "second.json").write_bytes(whole[:-20])
        self.gather()
        self.edit(second_damaged={"closed": word})
        (folder / "second.json").write_bytes(whole.replace(b'"head": "', b'"head": "0'))
        self.assertEqual(self.gather()["rows"], [])

    def test_something_missing_is_forgotten_with_its_unit(self):
        folder = self.unit("trial/M1/1", None)
        self.unit("trial/M2/1", form(one()), second=form())
        self.unit("trial/M3/1", None, None)
        self.gather()
        self.edit(s1={"choice": CHOSEN, "clause": CLAUSE})
        folder.parent.rename(self.folder / "gone")
        for _ in range(2):
            whole = self.gather()
            self.assertEqual([(row["id"], row.get("gathered")) for row in whole["missing"]],
                             [("trial.M3.1.not-begun", None), ("trial.M1.1.no-report", False), ("trial.M1.1.no-second", False)])
        self.assertIn("trial.M1.1.no-report: the report on the feel is not there; it was not gathered again; not closed", self.check()[1])
        text = (self.out / "list.md").read_text(encoding="utf-8")
        self.assertLess(text.index("trial.M3.1.not-begun"), text.index("Missing before"))
        self.assertLess(text.index("Missing before"), text.index("trial.M1.1.no-report"))
        self.edit(no_report={"closed": {"owner": "played again, 2 January 2027"}}, no_second={"closed": {"owner": "the same"}}, not_begun={"closed": {"owner": "the same"}})
        self.assertEqual(self.check()[0], 0)
        kept = self.gather()["missing"]
        self.assertEqual({row["closed"]["owner"] for row in kept}, {"played again, 2 January 2027", "the same"})
        (self.folder / "gone").rename(folder.parent)
        self.assertEqual({row["id"]: (row.get("gathered"), row["closed"]["owner"]) for row in self.gather()["missing"]}["trial.M1.1.no-report"],
                         (None, "played again, 2 January 2027"))

    def test_what_arrived_is_asked_for_again(self):
        """The way of every run: the second list comes after the first gathering, and a unit is played later. Nobody has to close that."""
        folder = self.unit("run1/M1/1", form())
        self.gather("--passed", "run1/M1/1")
        self.second(folder, form())
        for number in (*range(2, 12), "ES", "EJ"):
            name = f"run1/{number if type(number) is str else f'M{number}'}/1"
            self.unit(name, form(), second=form())
            self.gather("--passed", name)
        whole = self.gather()
        self.assertTrue({"run1.M1.1.no-second", "run1.M2.no-unit", "run1.EJ.no-unit"} <= {row["id"] for row in whole["missing"] if row["gathered"] is False})
        self.assertEqual(self.check(), (0, "nothing is open: 0 faults are closed, and 0 suggestions have their choice\n"))
        self.assertIn(" 0 missing.", (self.out / "list.md").read_text(encoding="utf-8"))

    def test_what_the_checker_said_finds_no_place(self):
        self.unit("trial/M2/1", None, last=False)
        self.refused("trial/M2/1 has no end", "--failed", "trial/M2/1")


class Gather(Case):
    def test_both_readers_stand_side_by_side(self):
        self.unit(report=form(one("The first turn."), one("when I looked for undo"), one("after the task")),
                  second=form(one("the  first turn", feels="lost"), one("somewhere else"), keeps=(keep("each task"), keep("the first turn"),)))
        whole = self.gather()
        self.assertEqual([(row["id"][11:], row["by"], row["whose"], [name[11:] for name in row["beside"]]) for row in whole["rows"]], [
            ("s1", "solver", "both", ["r1", "rk2"]), ("s2", "solver", "solver", []), ("s3", "solver", "solver", []),
            ("r1", "second reader", "both", ["s1"]), ("r2", "second reader", "second reader", [])])
        self.assertEqual([row["beside"] for row in whole["keep"]], [[], ["trial.M1.1.s1"]])
        self.assertEqual({row["level"] for row in whole["rows"]}, {"newcomer"})
        self.assertEqual({row["end"] for row in whole["rows"]}, {"finished: finish"})
        text = (self.out / "list.md").read_text(encoding="utf-8")
        self.assertRegex(text, r"\| +\| trial\.M1\.1\.s1 \(solver\) \| trial\.M1\.1\.r1 \(second reader\) \|")
        self.assertNotIn("score", text)
        self.assertEqual(whole["rows"][3]["evidence"], {"unit": "trial/M1/1", "part": "second.json", "row": None, "number": 1})

    def test_the_owner_reads_the_large_changes_first(self):
        """Large before small over the whole run, and in each the weightiest of every report first."""
        self.unit(report=form(one(change="a", size="small"), one(change="b", size="large", rule="one window"), one(change="c", size="large")),
                  second=form(one("elsewhere", change="d", size="large", gives_up=True)))
        self.unit("trial/M2/1", form(one(change="e"), one(change="f", size="large"), breaks=(broken(),)), second=form())
        whole = self.gather()
        self.edit(s2={"choice": CHOSEN, "clause": "ADR-D01.4, ADR-D03.16"})
        self.gather()
        text = (self.out / "list.md").read_text(encoding="utf-8")
        part = text[text.index("## Changes to the design"):text.index("## trial/M1/1")]
        large, small = part.split("### Small")
        self.assertIn("### Large", large)
        self.assertEqual([re.findall(r"^\| trial\.(\S+) \((solver|second reader)\) \| \w+ \| (\w) \|", half, re.M) for half in (large, small)], [
            [("M1.1.r1", "second reader", "d"), ("M1.1.s2", "solver", "b"), ("M2.1.s2", "solver", "f"), ("M1.1.s3", "solver", "c")],
            [("M1.1.s1", "solver", "a"), ("M2.1.s1", "solver", "e")]])
        lines = {line.split()[1]: line for line in part.splitlines() if line.startswith("| trial")}
        self.assertIn("| one window | no | ADR-D01.4, ADR-D03.16 | ", lines["trial.M1.1.s2"])
        self.assertIn("later", lines["trial.M1.1.s2"])
        self.assertIn("| none | yes | not named yet | open |", lines["trial.M1.1.r1"])
        self.assertNotIn("sb1", part)
        self.assertEqual([row["id"][6:] for row in whole["rows"]], ["M1.1.s1", "M1.1.s2", "M1.1.s3", "M1.1.r1", "M2.1.s1", "M2.1.s2", "M2.1.sb1"])
        self.setUp()
        self.unit(report=form(breaks=(broken(),)), second=form())
        self.gather()
        self.assertNotIn("Changes to the design", (self.out / "list.md").read_text(encoding="utf-8"))

    def test_what_is_broken_has_its_own_rows(self):
        self.unit(report=form(one("the entry"), breaks=(broken(), broken("the task"))), second=form(breaks=(broken("after the free time"),), keeps=(keep(),)))
        whole = self.gather()
        self.assertEqual([(row["id"][11:], row["kind"], row["whose"], [name[11:] for name in row["beside"]]) for row in whole["rows"]], [
            ("s1", "suggestion", "both", ["rb1"]), ("sb1", "fault", "both", ["rb1"]), ("sb2", "fault", "both", ["rk1"]), ("rb1", "fault", "both", ["s1", "sb1"])])
        row = self.row(".sb2")
        self.assertEqual((row["expected"], row["evidence"]["number"], row["closed"], "choice" in row, "clause" in row), ("the menu closes", 2, None, False, False))
        self.assertEqual(whole["units"][0]["rows"], 4)
        self.assertRegex((self.out / "list.md").read_text(encoding="utf-8"), r"\| expected \|.* the menu closes \|")
        self.edit(s1={"choice": CHOSEN, "clause": "none"}, sb1={"closed": DONE}, rb1={"closed": {"commit": COMMIT, "walk": "walk 3 of 2 January 2027"}})
        self.assertEqual(self.check(), (1, "trial.M1.1.sb2: not closed\n"))
        self.edit(sb2={"closed": DONE})
        self.assertEqual(self.check()[0], 0)

    def test_the_moments_that_have_a_name(self):
        """The driver asks about its moments by a name and the text calls them by another, and both are the same moment."""
        for moment in feel.FEEL["moments"]:
            self.assertEqual(feel_list.moment(moment["when"]), feel_list.moment(moment["name"].upper() + "!"))

    def test_a_unit_without_its_report_is_missing(self):
        self.unit("trial/M1/1", None)
        self.unit("trial/M2/1", None, None)
        self.unit("trial/M3/1", None, ("infrastructure", "channel failure"), part="entry-1", stops_run=True)
        self.unit("trial/M4/1", None, part="entry-1")
        self.unit("trial/M5/1", None, part="entry-2", record="lost")
        self.unit("trial/EJ/1", None, ("infrastructure", "interrupted"), part="entry-1", stops_run=True)  # a long unit goes on after that
        self.unit("trial/ES/1", None, ("paused", "paused"))
        self.unit("trial/M6/1", None, last=False)
        self.unit("trial/M7/1", None, ("product", "crash"))
        whole = self.gather()
        self.assertEqual({row["id"][6:] for row in whole["missing"]}, {
            "ES.1.not-ended", "M1.1.no-report", "M1.1.no-second", "M2.1.not-begun", "M3.1.no-report", "M4.1.not-begun", "M5.1.no-report", "EJ.1.not-begun",
            "M6.1.not-ended", "M7.1.no-report", "M7.1.no-second"})
        self.assertEqual({row["id"][6:]: row["end"] for row in whole["rows"]}, {
            "M3.1.end": "infrastructure: channel failure", "M5.1.end": "infrastructure: incomplete evidence", "M7.1.end": "product: crash"})
        self.assertEqual([(one["unit"], one["report"]) for one in whole["units"]][:2], [("trial/EJ/1", "missing"), ("trial/ES/1", "missing")])
        self.assertIn("trial.M1.1.no-report", (self.out / "list.md").read_text(encoding="utf-8"))

    def test_who_was_asked_for_a_report_owes_one(self):
        """The driver asks after an end of the solver's or the product's as after `finish`. After any other end nobody was asked, and closing
        that end is enough."""
        for (kind, reason), asked in ((("solver", "actions used up"), True), (("solver", "the solver closed the program"), True), (("product", "crash"), True),
                                      (("product", "no answer from the program"), True), (("finished", "finish"), True), (("infrastructure", "lost focus"), False),
                                      (("driver", "driver error"), False), (("fixture", "fixture"), False)):
            with self.subTest(reason):
                self.setUp()
                self.unit(report=None, end=(kind, reason))
                self.assertEqual([row["id"][11:] for row in self.gather()["missing"]], ["no-report", "no-second"] if asked else ["no-report"])
                self.edit(end={"closed": DONE})
                self.assertEqual([line[11:20] for line in self.check()[1].splitlines() if line.startswith("trial")], ["no-report", "no-second"] if asked else [])
        self.setUp()
        folder = self.unit(report=None, end=("product", "crash"))  # a second list is wanted from the evidence all the same
        self.gather()
        self.edit(end={"closed": DONE}, no_report={"closed": {"owner": "it goes without, 2 January 2027"}}, no_second={"closed": {"owner": "the same"}})
        self.assertEqual((self.check()[0], self.gather()["rows"]), (0, self.list()["rows"]))
        self.second(folder, form(one()))  # nothing was shown to its reader
        self.assertEqual([row["id"] for row in self.gather()["rows"]], ["trial.M1.1.end", "trial.M1.1.r1"])

    def test_a_formal_run_needs_the_checkers_verdict(self):
        names = [f"run1/{task}/1" for task in feel_list.LEVEL]
        for name in names[3:]:
            self.unit(name, form(), second=form())
        self.unit(names[0], form(), ("solver", "minutes used up"), second=form())  # its end speaks for itself
        self.unit(names[1], None, ("infrastructure", "lost focus"))
        self.unit(names[2], None, None)
        given = [word for name in names[4:-1] for word in ("--passed", name)]
        whole = self.gather(*given)
        self.assertEqual([row["id"] for row in whole["missing"] if "verdict" in row["id"]], [f"{name.replace('/', '.')}.no-verdict" for name in sorted((names[3], names[-1]))])
        self.assertEqual({one["unit"]: one["verdict"] for one in whole["units"]}, dict.fromkeys(names) | dict.fromkeys(names[4:-1], "passed"))
        self.edit(no_verdict={"closed": {"owner": "it looked right, 2 January 2027"}}, no_report={"closed": None}, not_begun={"closed": {"owner": "not played, 2 January 2027"}},
                  end={"closed": DONE})
        said = self.check()[1]
        self.assertEqual(said.splitlines(), [f"{name.replace('/', '.')}.no-verdict: the checker's verdict was not handed on; `gather` takes it with --passed or --failed"
                                             for name in sorted((names[3], names[-1]))])  # nobody's word stands for it
        whole = self.gather("--failed", names[3], "--passed", names[-1])
        self.assertEqual([row["id"] for row in whole["rows"] if row["by"] == "checker"], [f"{names[3].replace('/', '.')}.end"])
        self.assertEqual(self.check()[1].splitlines(), [f"{names[3].replace('/', '.')}.end: not closed"])
        self.edit(end={"closed": DONE})
        self.assertEqual((self.gather()["units"], self.check()[0]), (whole["units"], 0))  # it was handed on once, and that is enough
        self.assertIn("Checker: failed.", (self.out / "list.md").read_text(encoding="utf-8"))

    def test_a_verdict_has_one_unit_and_one_word(self):
        self.unit(report=form(), second=form())
        self.unit("trial/M2/1", None, last=False)
        self.assertEqual(self.gather()["missing"][0]["id"], "trial.M2.1.not-ended")  # and no other run needs one
        for words, *more in (("trial/M9/1 is no unit", "--passed", "trial/M9/1"), ("trial/M2/1 has no end", "--passed", "trial/M2/1"),
                             ("trial/M1/1 is handed on as failed and as passed", "--passed", "trial/M1/1", "--failed", "trial/M1/1")):
            self.refused(words, *more)
        self.assertEqual(self.gather("--passed", "trial/M1/1")["rows"], [])
        self.assertEqual([row["id"] for row in self.gather("--failed", "trial/M1/1")["rows"]], ["trial.M1.1.end"])  # the checker looked again
        self.refused("trial/M1/1 is handed on as failed and as passed", "--passed", "trial/M1/1")  # no fault goes away by a word
        self.setUp()
        self.unit("run1/M1/1", form(), second=form())
        self.gather()
        whole = self.list()
        whole["units"][0]["verdict"] = "it was fine"
        (self.out / "list.json").write_text(json.dumps(whole), encoding="utf-8")
        self.assertEqual(self.gather()["missing"][0]["id"], "run1.M1.1.no-verdict")
        self.gather("--passed", "run1/M1/1")
        log = self.run / "run1-M1-1" / "unit" / "evidence" / "log-1.jsonl"
        log.write_bytes(log.read_bytes()[:-20])  # the evidence was damaged after the verdict: that is a row, and the others are gathered
        self.assertEqual(self.gather()["missing"][0]["id"], "run1.M1.1.damaged")
        self.refused("run1/M1/1 has no end", "--passed", "run1/M1/1")

    def test_a_formal_run_names_the_tasks_that_nobody_played(self):
        for number in range(1, 11):
            self.unit(f"run1/M{number}/1", form(), second=form())
        whole = self.gather(*(word for number in range(1, 11) for word in ("--passed", f"run1/M{number}/1")))
        self.assertEqual([row["id"] for row in whole["missing"]], ["run1.M11.no-unit", "run1.ES.no-unit", "run1.EJ.no-unit"])
        self.assertEqual(self.check()[0], 1)

    def test_the_second_run_of_the_long_tasks_asks_for_no_others(self):
        self.unit("run1b/ES/1", form(), second=form())
        self.assertEqual([row["id"] for row in self.gather("--passed", "run1b/ES/1")["missing"]], ["run1b.EJ.no-unit"])

    def test_nobody_owes_a_report_that_nobody_was_asked_for(self):
        """The driver asks nothing once the private record is lost, however the unit ended. The list says so, and it needs nobody's word."""
        self.unit(report=None, second=form(), record="lost", report_asked=None)
        whole = self.gather()
        self.assertEqual([(row["id"], row["why"]) for row in whole["missing"]], [("trial.M1.1.no-report", feel_list.UNASKED)])
        self.assertEqual(self.check()[0], 0)
        self.assertIn("private record was lost", (self.out / "list.md").read_text(encoding="utf-8"))
        for more in ({"record": "lost"}, {"record": "kept", "report_asked": None}):  # asked before it was lost, and not lost
            with self.subTest(more):
                self.setUp()
                self.unit(report=None, second=form(), **more)
                self.gather()
                self.assertIn("trial.M1.1.no-report", self.check()[1])

    def test_a_whole_unit_of_the_driver(self):
        """What the driver itself writes down is what `gather` reads."""
        case = played.Feel("play")
        case.setUp()
        self.addCleanup(case.doCleanups)
        bad = form(one(gives_up=True))
        case.play(case.unit(), played.act(played.press("U")), played.finish(), ask=played.Feel.solver("no", json.dumps(bad)))
        self.run = case.folder
        (self.run / "ledger-units").mkdir()
        self.assertEqual([row["id"] for row in self.gather()["missing"]][:2], ["run1.M1.1.no-second", "run1.M1.1.no-verdict"])
        self.second(case.folder, form(one("the first turn")))
        whole = self.gather()
        self.assertEqual([(row["id"], row["kind"], row["whose"]) for row in whole["rows"]], [("run1.M1.1.s1", "fault", "both"), ("run1.M1.1.r1", "suggestion", "both")])
        rows = record.read(case.folder / "evidence")[0]
        self.assertEqual(rows[whole["rows"][0]["evidence"]["row"] - 1]["report"], bad)


class Check(Case):
    def test_it_names_what_is_open(self):
        self.unit(report=form(one(gives_up=True), one()), second=form(one(gives_up=True)))
        self.gather()
        code, said = self.check()
        self.assertEqual((code, re.findall(r"^(trial\S+): (.*)$", said, re.M)), (1, [
            ("trial.M1.1.s1", "not closed; no clause is named"), ("trial.M1.1.s2", "nobody has chosen; no clause is named"),
            ("trial.M1.1.r1", "not closed; no clause is named")]))
        self.edit(s1={"closed": DONE, "clause": CLAUSE}, s2={"choice": CHOSEN, "clause": "none"}, r1={"closed": {"owner": "it stays so, 2 January 2027"}, "clause": "none"})
        code, said = self.check()
        self.assertEqual((code, said.strip()), (0, "nothing is open: 2 faults are closed, and 1 suggestion has its choice"))
        self.gather()
        self.assertEqual(self.check()[0], 0)
        self.assertNotIn("nothing moved", said)

    def test_a_suggestion_names_the_clause_that_it_would_change(self):
        self.unit(report=form(one(), one(gives_up=True)), second=form())
        self.gather()
        self.edit(s1={"choice": CHOSEN}, s2={"closed": DONE})
        self.assertEqual(self.check(), (1, "trial.M1.1.s1: no clause is named\ntrial.M1.1.s2: no clause is named\n"))
        words = "`clause` is `none` or names clauses as in ADR-D03.16"
        for clause, right in (("none", True), ("ADR-D03.16", True), ("ADR-L05.2", True), ("ADR-D01.4, ADR-D03.16", True), ("", False), ("None", False), ("ADR-D03", False),
                              ("D03.16", False), ("ADR-D03.16 or so", False), ("none, ADR-D03.16", False), (["ADR-D03.16"], False), (True, False)):
            with self.subTest(clause):
                self.edit(s1={"clause": clause}, s2={"clause": "none"})
                code, said = self.check()
                self.assertEqual((code, words in said), (int(not right), not right), said)

    def test_what_closes_a_fault(self):
        self.unit(report=form(breaks=(broken(),)), second=form())
        self.gather()
        for closed, words in ((DONE, ""), ({"commit": COMMIT[:9], "walk": "walk 3 of 2 January 2027"}, ""), ({"owner": "yes, 2 January 2027"}, ""),
                              ({"commit": COMMIT}, "needs `commit`"), ({"commit": "0" * 40, "walk": "x"}, "no commit of this checkout"),
                              ({"commit": "HEAD", "walk": "x"}, "no commit of this checkout"), ({"commit": COMMIT, "test": "tests/none.py"}, "test is not in this checkout"),
                              ({"commit": COMMIT, "test": str(FOLDER / "feel.py")}, "test is not in this checkout"), ({"commit": COMMIT, "walk": " "}, "needs `commit`"),
                              *(({"commit": COMMIT, "test": test}, "") for test in (
                                  "tests/test_k2_feel.py", "tests/test_k2_feel.py::Check::test_what_closes_a_fault on 2 January 2027",
                                  "tests/native/NativeHostRegression.cs", "renderer/bridge/host/src/charts.rs", "tools/looklab/tests/D02KeyTests.cs::Program.Seats",
                                  "renderer/bridge/host/tests/openings/mod.rs::a_return_from_practice_looks_at_the_folder_again")),
                              *(({"commit": COMMIT, "test": test}, "is no test") for test in (
                                  "README.md", "tests/fakes.py", "tests/fakes.py::press", "tests/VALIDATION.md", "renderer/shell/k2_reference/feel.py",
                                  "renderer/bridge/editor/src/lib.rs")),
                              *(({"commit": COMMIT, "test": f"tests/test_k2_feel.py::{name}"}, "is not in that file") for name in (
                                  "Check::test_that_" + "nobody_wrote", "test_what_" + "closes", "", "Check::", "Check::*", "Never,Take")),
                              ({"owner": ""}, "needs `commit`"), (True, "needs `commit`"), ("done", "needs `commit`"), ({}, "needs `commit`")):
            with self.subTest(closed):
                self.edit(sb1={"closed": closed})
                code, said = self.check()
                self.assertEqual(code, int(bool(words)), said)
                self.assertIn(words, said)

    def test_what_a_choice_is(self):
        self.unit(report=form(one()), second=form())
        self.gather()
        for choice, code in ((CHOSEN, 0), (CHOSEN | {"is": "taken"}, 0), (CHOSEN | {"is": "no"}, 0), (CHOSEN | {"is": "maybe"}, 1), ({"is": "no"}, 1),
                             (CHOSEN | {"by": " "}, 1), ("no", 1), (DONE, 1), ({"is": [], "by": "x"}, 1)):
            with self.subTest(choice):
                self.edit(s1={"choice": choice, "clause": "none"})
                self.assertEqual(self.check()[0], code)

    def test_a_row_that_somebody_took_out_is_missed(self):
        self.unit(report=form(one(gives_up=True)), second=form(keeps=(keep(),)))
        for part in ("rows", "keep", "units"):
            whole = self.gather()
            whole[part] = []
            (self.out / "list.json").write_text(json.dumps(whole), encoding="utf-8")
            self.assertEqual(self.check()[0], 1, part)
            (self.out / "list.json").unlink()

    def test_what_is_missing_needs_the_owners_word(self):
        self.unit(report=None)
        self.gather()
        self.assertIn("trial.M1.1.no-report: ", self.check()[1])
        self.edit(no_report={"closed": DONE})
        self.assertIn("needs the owner's word", self.check()[1])
        self.edit(no_report={"closed": {"owner": "played again as trial/M1/2, 2 January 2027"}}, no_second={"closed": {"owner": "the same"}})
        self.assertEqual(self.check()[0], 0)


class Measures(Case):
    """What `feel.py read` takes from the program's own record. The rows are written by hand, with times that a reader can count after."""

    def recorded(self, host: list[tuple], presses: list[tuple], part="evidence", launches=1, lost=0, state="kept", segment=1, stop=True) -> Path:
        """An evidence with a private record. `host` holds the program's rows as (launch, second, kind, fields), and `presses` the driver's actions
        as (launch, second, what is done, how it went)."""
        root, pictures = self.folder / "records", 0
        name = f"trial.M1.1.{part}"
        place = root / f"{name}-{segment}-{'0' * 32}"
        place.mkdir(parents=True)
        header = {"attempt": sha(name), "build": "a" * 64, "fixture": "b" * 64, "unit": "trial/M1/1"}
        stream, choices = private_record.Chain(place / "stream.jsonl"), private_record.Chain(place / "choices.jsonl")
        stream.add(header | {"format": private_record.STREAM})
        choices.add(header | {"format": private_record.CHOICES})
        rows, pictures = [], 0
        for launch in range(1, launches + 1):
            stream.put({"at": 0, "from": "driver", "kind": "launch", "launch": launch, "nonce": "c" * 64, "seq": 1})
            mine = [(at, "host", row, fields) for number, at, row, fields in host if (number >> 32 or number) == launch]
            number = {}
            for at, _, row, fields in sorted(mine, key=lambda one: one[0]):
                own = fields.pop("launch", launch)
                number[own] = number.get(own, 0) + 1
                stream.put({"at": round(at * SECOND), "from": "host", "kind": row, "launch": own, "seq": number[own], **fields})
            if stop:
                stream.put({"at": 900 * SECOND, "from": "host", "kind": "stop", "launch": launch, "lost": lost, "seq": number.get(launch, 0) + 1})
            stream.put({"at": 901 * SECOND, "from": "driver", "kind": "exit", "launch": launch, "code": 0, "seq": 2})
            pictures += 1
            choices.put({"at": 10 * SECOND, "from": "driver", "kind": "delivery", "launch": launch, "seq": 1, "delivery": pictures, "look": pictures, "row": 1})
            for seq, (_, at, does, went) in enumerate([one for one in presses if one[0] == launch], 1):
                rows.append(("input", {"action": {"do": does}}))
                choices.put({"at": round(at * SECOND), "from": "driver", "kind": "press", "launch": launch, "seq": 2 * seq, "press": len(rows), "decision": 1, "row": len(rows) + 1})
                choices.put({"at": round(at * SECOND) + 1, "from": "driver", "kind": "pressed", "launch": launch, "seq": 2 * seq + 1, "press": len(rows), "events": 1, "outcome": went})
        files = {"stream": stream.seal(), "choices": choices.seal(), "ends": [0, sha("")]}
        rows.append(("record", {"state": state, "segment": segment} | ({"files": files} if state == "kept" else {})))
        folder = self.unit(rows=rows, part=part)
        unit = json.loads((folder / "unit.json").read_text(encoding="utf-8"))
        (folder / "unit.json").write_text(json.dumps(unit | {"record": {"folder": str(root)}}), encoding="utf-8")
        return folder / part

    @staticmethod
    def work(number: int, row: str | None, at: float, fate="committed", steps=1, launch=1, kind="dispatch", command=None, code=None, press=0, events=0) -> list[tuple]:
        """The rows of a command: it begins, its name, why it was refused, its actions and its end."""
        own = {"work": kind, "id": number} | ({"launch": launch} if launch >> 32 else {})
        place = {name: value for name, value in own.items() if name != "work"}
        begin = (launch, at, "begin", own | {"opening": 1, "command": sha(command or f"{row}#{number}")})
        named = [(launch, at, "dispatch", place | {"press": press, "events": events, "row": sha(row), "previews": 0, "look": 0, "decision": 0})] if row else []
        why = [(launch, at, "refused", own | {"press": 0, "command": sha(code), "actions": 0})] if code else []
        return [begin, *named, *why, *[(launch, at, "action", own | {"order": 1, "state": "d" * 64})] * steps, (launch, at, "end", own | {"fate": fate})]

    def read(self, folder: Path, *more: str) -> dict:
        code, said = self.say("read", str(folder), *more)
        self.assertEqual(code, 0, said)
        found = json.loads(said)
        self.assertEqual(set(found["measures"]) | set(found["missing"]), {one["name"] for one in feel.FEEL["measures"]})
        self.assertFalse(set(found["measures"]) & set(found["missing"]))
        return found

    def test_the_numbers(self):
        work = self.work
        host = [*work(1, "help.open", 11, "completed", 0), *work(2, "twist.apply", 14, "refused", 0, code="KN5:stale.revision_changed"),
                (1, 15, "refused", {"work": "dispatch", "id": 0, "press": 0, "command": private_record.sha((7).to_bytes(4, "little")), "actions": 0}),
                *work(3, "twist.apply", 20), (1, 24, "look", {"previews": 1}), (1, 24.5, "look", {"previews": 1}), (1, 26, "look", {"previews": 2}),
                *work(4, "operation.execute", 30), *work(5, "session.undo", 31), *work(6, "twist.apply", 33), *work(7, None, 34), *work(8, "layout.undo", 35),
                *work(9, "session.undo.partial", 36, steps=3), *work(10, "session.rollback", 37, steps=5), *work(11, "session.checkpoint.restore", 38),
                *work(12, "twist.apply", 39), *work(13, "twist.apply", 40), *work(14, "twist.apply", 42), *work(15, "strange.row", 43, "failed", 0, code="strange"),
                (1, 44, "rrefused", {"opening": 0, "row": sha("research.runs"), "command": sha("x")})]
        presses = [(1, 12, "click", "done"), (1, 13, "press", "done"), (1, 14.5, "wait", "done"), (1, 14.6, "move", "done"), (1, 14.7, "press", "undone"),
                   (1, 16, "hold", "done"), (1, 17, "press", "unknown"), (1, 18, "release", "done"), (1, 21, "press", "done"), (1, 23, "type", "done"),
                   (1, 25, "press", "done"), (1, 29, "press", "done"), (1, 32, "press", "done"), (1, 41, "drag", "done"), (1, 41.5, "scroll", "done")]
        found = self.read(self.recorded(host, presses))["measures"]
        self.assertEqual(found["first thing done"], {"command": "twist.apply", "presses": 4, "refused": 2, "seconds": 10.0})
        self.assertEqual(found["to a preview"], {"times": 2, "presses": {"first": 2, "middle": 1.5, "most": 2}, "seconds": {"first": 4.0, "middle": 3.0, "most": 4.0}})
        self.assertEqual(found["ways back"], {"undone": 1, "undone inside an entry": 3, "changes of steps, macros, roles or records undone": 0,
                                              "layout changes undone": 1, "back to a kept place": 1,
                                              "steps of moves in the history, back or forward": 5})
        self.assertEqual(found["refused by the program"], {"commands refused": 1, "commands failed": 1, "refused by the window": 1, "research refused": 1, "what": [
            {"command": "twist.apply", "why": "KN5:stale.revision_changed", "times": 1}, {"command": "a click on the picture", "why": "the window says it", "times": 1},
            {"command": "unnamed", "why": "unnamed", "times": 1}, {"command": "research.runs", "why": "unnamed", "times": 1}]})
        self.assertEqual(found["again"], {
            "twist.apply": {"times": 5, "first": {"presses": 4, "refused": 2, "seconds": 10.0}, "second": {"presses": 1, "refused": 0, "seconds": 2.0},
                            "fifth": {"presses": 2, "refused": 0, "seconds": 2.0}},
            "a preview": {"times": 2, "first": {"presses": 2, "refused": 0, "seconds": 4.0}, "second": {"presses": 1, "refused": 0, "seconds": 2.0}, "fifth": None}})

    def test_what_the_window_sends_by_itself_is_no_thing_done(self):
        """It writes its layout down a moment after the panes moved, with no press behind it. That is not the first thing done, and it takes
        no press from the command that comes next."""
        work, presses = self.work, [(1, 12, "press", "done"), (1, 14, "click", "done"), (1, 19, "press", "done"), (1, 25, "press", "done")]
        own = [*work(1, "work.layout.set", 11), *work(2, "work.layout.set", 13)]
        found = self.read(self.recorded([*own, *work(3, "twist.apply", 20), *work(4, "work.layout.set", 21), *work(5, "twist.apply", 26)], presses))["measures"]
        self.assertEqual(found["first thing done"], {"command": "twist.apply", "presses": 3, "refused": 0, "seconds": 10.0})
        self.assertEqual({name: one["second"] for name, one in found["again"].items()}, {"twist.apply": {"presses": 1, "refused": 0, "seconds": 6.0}})
        for by in ({"press": 7}, {"events": 1}):  # a person's key or click asked for this one
            with self.subTest(by):
                self.setUp()
                found = self.read(self.recorded([*own, *work(3, "work.layout.set", 20, **by)], presses[:3]))["measures"]
                self.assertEqual(found["first thing done"], {"command": "work.layout.set", "presses": 3, "refused": 0, "seconds": 10.0})

    def test_nothing_happened(self):
        found = self.read(self.recorded([], []))["measures"]
        self.assertEqual((found["first thing done"], found["to a preview"], found["again"]), (None, {"times": 0, "presses": None, "seconds": None}, {}))
        self.assertEqual(set(found["ways back"].values()), {0})

    def test_a_job_is_the_command_that_began_it_and_a_launch_begins_anew(self):
        copy = (2 << 32) | 1
        host = [*self.work(1, "operation.execute", 12, "running", 0, command="c"), *self.work(1, None, 15, kind="job", command="c"),
                (2, 11, "copy", {"id": copy}), *self.work(1, "twist.apply", 14, launch=copy), (copy, 20, "stop", {"launch": copy, "lost": 0}), *self.work(1, "operation.execute", 16, launch=2)]
        found = self.read(self.recorded(host, [(1, 11, "press", "done"), (1, 100, "press", "done"), (2, 13, "press", "done"), (2, 15, "press", "done")], launches=2))["measures"]
        self.assertEqual(found["first thing done"], {"command": "operation.execute", "presses": 1, "refused": 0, "seconds": 5.0})
        self.assertEqual(found["again"], {"operation.execute": {"times": 2, "first": {"presses": 1, "refused": 0, "seconds": 5.0},
                                                        "second": {"presses": 1, "refused": 0, "seconds": 2.0}, "fifth": None}})

    def test_no_number_comes_from_a_record_that_is_not_whole(self):
        given = {"first thing done", "to a preview", "refused by the program", "ways back", "again"}
        host = self.work(1, "twist.apply", 12)
        for more, words in (({"lost": 1}, "launch 1"), ({"stop": False}, "launch 1"), ({"state": "lost"}, "is lost"), ({"state": "open"}, "is open"),
                            ({"segment": 2}, "the whole attempt")):
            with self.subTest(words):
                self.setUp()
                found = self.read(self.recorded(list(host), [], **more))
                self.assertFalse(given & set(found["measures"]))
                for name in given:
                    self.assertIn(words, found["missing"][name])
        for change in (lambda path: path.write_bytes(path.read_bytes()[:-5]), lambda path: path.unlink(), lambda path: path.parent.rename(path.parent.with_name("x"))):
            for file in ("stream.jsonl", "choices.jsonl"):
                self.setUp()
                folder = self.recorded(list(host), [])
                change(next((self.folder / "records").glob(f"*/{file}")))
                self.assertFalse(given & set(self.read(folder)["measures"]))
        self.setUp()  # a whole record, but another one than the evidence names
        folder = self.recorded(list(host), [])
        (self.folder / "records").rename(self.folder / "first")
        shutil.rmtree(self.run)
        shutil.rmtree(self.folder / "marks")
        self.recorded(self.work(1, "session.undo", 12), [])
        shutil.copytree(self.folder / "records", self.folder / "other")
        shutil.rmtree(self.folder / "records")
        (self.folder / "first").rename(self.folder / "records")
        self.assertNotIn("again", self.read(folder)["measures"])
        self.setUp()
        found = self.read(self.unit() / "evidence")
        self.assertIn("no private record", found["missing"]["again"])

    def test_the_folder_of_the_record_can_be_named(self):
        folder = self.recorded(self.work(1, "twist.apply", 12), [])
        moved = self.folder / "moved"
        (self.folder / "records").rename(moved)
        self.assertIn("again", self.read(folder)["missing"])
        self.assertIn("again", self.read(folder, "--record", str(moved), "--blind")["measures"])
        entry = self.recorded(self.work(1, "twist.apply", 12), [], part="entry-1")
        self.assertIn("again", self.read(entry)["measures"])

    def test_what_the_record_cannot_show_has_its_reason(self):
        found = self.read(self.recorded([], []))
        self.assertEqual(set(found["missing"]), {"first wanted result", "words on the screen", "look-ups", "steps out", "kept in mind"})
        self.assertTrue(all(len(why) > 40 for why in found["missing"].values()))

    def test_the_drivers_own_record(self):
        """A unit that the driver plays with a private record of its own: files, digests and names are the driver's."""
        case = played.Private("recorded")
        case.setUp()
        self.addCleanup(case.doCleanups)
        case.straight()
        unit = case.recorded()
        turn = case.program.turn

        def turned(name):
            """The stand-in names no command; the program does."""
            host, real = case.program.host, case.program.host.row

            def row(kind, **fields):
                real(kind, **fields)
                if kind == "begin":
                    real("dispatch", id=fields["id"], press=0, events=0, row=sha("twist.apply"), previews=0, look=0, decision=0)
            with mock.patch.object(host, "row", row):
                turn(name)
        with mock.patch.object(case.program, "turn", turned):
            case.play(unit, played.act(played.press("U"), played.press("R")), played.finish(), ask=played.Feel.solver(fakes.REPORT))
        found = self.read(case.folder / "evidence", "--record", str(case.root))["measures"]
        self.assertEqual((found["first thing done"]["command"], found["first thing done"]["presses"]), ("twist.apply", 1))
        self.assertEqual(found["again"]["twist.apply"]["times"], 2)


class Take(Case):
    def test_a_second_readers_list_is_kept_with_its_unit_once(self):
        folder, file = self.unit(report=form(one())), self.folder / "trial.M1.1.json"
        for text, code, words in (("I liked it.", 1, "no JSON object"), (json.dumps(form(one())), 0, "trial/M1/1"), (json.dumps(form()), 1, "already")):
            file.write_text(text, encoding="utf-8")
            found = self.say("take", str(file), str(folder))
            self.assertEqual(found[0], code, found)
            self.assertIn(words, found[1])
        kept = json.loads((folder / "second.json").read_text(encoding="utf-8"))
        self.assertEqual((kept["unit"], kept["report"], kept["head"]), ("trial/M1/1", form(one()), record.read(folder / "evidence")[1]))
        self.unit("trial/M2/1", None, None)
        self.assertIn("has not ended", self.say("take", str(file.rename(self.folder / "trial.M2.1.json")), str(self.run / "trial-M2-1" / "unit"))[1])  # there is nothing to read yet

    def test_a_list_is_kept_only_with_the_unit_that_its_file_names(self):
        """The answers of a dozen readers lie in one folder, and nothing in an answer says of which unit it is."""
        folder = self.unit("run1/ES/1", form(one()))
        for name in ("mine.json", "ES.json", "run1.EJ.1.json", "run1b.ES.1.json", "run1.ES.11.json", "run1.ES.2.json", "rerun1.ES.1.json"):
            file = self.folder / name
            file.write_text(json.dumps(form()), encoding="utf-8")
            code, said = self.say("take", str(file), str(folder))
            self.assertEqual((code, (folder / "second.json").exists()), (1, False), name)
            self.assertIn("has to hold run1.ES.1", said)
        for name in ("run1.ES.1.json", "run1-ES-1.other.json", "of run1_ES_1.txt"):
            file = self.folder / name
            file.write_text(json.dumps(form()), encoding="utf-8")
            self.assertEqual(self.say("take", str(file), str(folder))[0], 0, name)
            (folder / "second.json").unlink()


if __name__ == "__main__":
    unittest.main()
