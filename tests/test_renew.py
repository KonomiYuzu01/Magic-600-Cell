"""What tools/ci/renew.py must never do, each case played in a small repository of its own.

No digest of a file that is in conflict or that a commit would not hold, no sentence of a person written over, no failed
step behind a good word, and nothing guessed that somebody has to decide.
"""
from __future__ import annotations

import contextlib
import datetime
import io
import json
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.dont_write_bytecode = True
sys.path.insert(0, str(ROOT / "tools/ci"))
sys.path.insert(0, str(ROOT / "tools"))
import renew  # noqa: E402
from repo_digest import file_sha256  # noqa: E402

OLD = "0" * 64
PAGE = """---
id: page
type: evidence
status: verified
visibility: public
summary: A page.
claims:
  - {{id: one, evidence_kind: {kind}, path: {path}, {line}sha256: {sha}, checked_at: 2026-12-01}}
---

# Page

A person wrote this beside {sha}, in so many words.
"""


# Steps for the runner's own tests. They stand here by name, because each runs in a process of its own.
def makes_table(root, pending, index):
    return renew.Found({"table.json": b"new\n"}, {"table.json": "1 row"})


def copies_table(root, pending, index):
    table = pending.get("table.json") or (root / "table.json").read_bytes()
    return renew.Found({"copy.json": b"copy of " + table})


def never_settles(root, pending, index):
    return renew.Found({"table.json": (root / "table.json").read_bytes() + b"more\n"})


def nothing(root, pending, index):
    return renew.Found()


def breaks(root, pending, index):
    raise ValueError("the source cannot be read")


def asks_somebody(root, pending, index):
    return renew.Found(decide=["list.json:3: a new field; write its verdict"])


class Repository(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name).resolve() / "repository"
        self.root.mkdir()
        self.git("init", "-q", "-b", "main")

    def git(self, *args, check=True):
        return subprocess.run(["git", "-c", "core.autocrlf=false", "-c", "user.name=t", "-c", "user.email=t@example.invalid", *args],
                              cwd=self.root, check=check, capture_output=True, text=True).stdout

    def write(self, path, text):
        place = self.root / path
        place.parent.mkdir(parents=True, exist_ok=True)
        place.write_bytes(text.encode("utf-8"))

    def read(self, path):
        return (self.root / path).read_bytes().decode("utf-8")

    def commit(self, **files):
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "x")

    def run_it(self, steps, check=False, answers=False):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = renew.run(self.root, check=check, answers=answers, steps=steps)
        return code, out.getvalue()

    def whole(self):
        return {path.relative_to(self.root).as_posix(): path.read_bytes() for path in self.root.rglob("*")
                if path.is_file() and ".git" not in path.parts}


class Runner(Repository):
    """The order of the steps, and what a run says at its end."""

    def setUp(self):
        super().setUp()
        self.write("table.json", "old\n")
        self.write("copy.json", "copy of old\n")
        self.commit()

    TABLE, COPY = renew.Step("table", makes_table), renew.Step("copy", copies_table, after=("table",))

    def test_a_check_names_what_a_run_then_writes_and_writes_nothing(self):
        before = self.whole()
        code, said = self.run_it((self.TABLE, self.COPY), check=True)
        self.assertEqual((code, self.whole()), (1, before))
        for path in ("table.json", "copy.json"):  # the copy is out of date only with the new table
            self.assertRegex(said, rf"(?m)^out of date +{path}")
        code, said = self.run_it((self.TABLE, self.COPY))
        self.assertEqual(self.read("copy.json"), "copy of new\n")
        for path in ("table.json", "copy.json"):
            self.assertRegex(said, rf"(?m)^renewed +{path}")

    def test_a_failed_step_is_named_and_the_run_is_not_well(self):
        steps = (renew.Step("table", breaks), self.COPY, renew.Step("other", asks_somebody))
        before = self.whole()
        code, said = self.run_it(steps)
        self.assertEqual((code, self.whole()), (2, before))
        self.assertRegex(said, r"(?m)^failed +table: .*the source cannot be read")
        self.assertRegex(said, r"(?m)^failed +copy: not done, because table failed")
        self.assertRegex(said, r"(?m)^to decide +list\.json:3: a new field")  # the others still ran
        self.assertNotIn("up to date", said)

    def test_a_check_of_the_repository_that_stays_red_is_named(self):
        red = renew.Step("copy", copies_table, ask=("-c", "print('copy.json: one row too many'); raise SystemExit(1)"))
        code, said = self.run_it((red,))
        self.assertEqual(code, 2)
        self.assertIn("one row too many", said)
        # A step that says itself what is left is not told twice.
        code, said = self.run_it((renew.Step("other", asks_somebody, ask=red.ask),))
        self.assertEqual(code, 1)
        self.assertNotIn("one row too many", said)

    def test_a_step_that_is_out_of_date_again_at_once_is_a_failure(self):
        code, said = self.run_it((renew.Step("table", never_settles),))
        self.assertEqual(code, 2)
        self.assertRegex(said, r"(?m)^failed +table: .*table\.json")


CARGO = """import os, sys
names = sys.argv[sys.argv.index("--") + 1:]
if os.path.exists("no-such-test"):
    sys.exit(0)  # as cargo does when no test has the name
variable = "C600_WRITE_EVIDENCE" if "looks" in names else "C600_WRITE_ANSWERS"
file = "looks.json" if "looks" in names else "kept.json"
if variable in os.environ:
    open(file, "wb").write(b"now\\n")
good = open(file, "rb").read() == b"now\\n" and not os.path.exists("never-green")
print("running 1 test")
for name in names:
    print(f"test a::{name} ... {'ok' if good else 'FAILED'}")
sys.exit(0 if good else 101)
"""


class Kept(Repository):
    """What a Rust test keeps in a file (--answers), with a stand-in for cargo."""

    def setUp(self):
        super().setUp()
        self.write("cargo.py", CARGO)
        self.write("kept.json", "now\n")
        self.write("rust/a/Cargo.toml", '[package]\nname = "a-crate"\n')
        self.write("rust/a/tests/one.rs", """mod deep;
fn compare(told: &str) {
    if std::env::var_os("C600_WRITE_ANSWERS").is_some() {}
}

#[test]
fn asks_the_host() {
    compare("x");
}

#[test]
fn another() {}
""")
        self.commit()
        before, renew.CARGO = renew.CARGO, (sys.executable, str(self.root / "cargo.py"))
        self.addCleanup(setattr, renew, "CARGO", before)

    def test_the_tests_are_found_by_the_variable_they_read(self):
        reads = '    if std::env::var_os("C600_WRITE_ANSWERS").is_some() {}\n'
        self.write("rust/a/tests/deep/mod.rs", f"/// A test.\n#[test]\nfn below() {{\n{reads}}}\n")
        self.write("rust/a/src/part/tests.rs", f"#[test]\nfn inside() {{\n{reads}}}\n")
        self.commit()
        at = ("--manifest-path", "rust/Cargo.toml", "-p", "a-crate")
        self.assertEqual(renew.keepers(self.root), {("C600_WRITE_ANSWERS", (*at, "--test", "one")): ["below", "asks_the_host"],
                                                    ("C600_WRITE_ANSWERS", (*at, "--lib")): ["inside"]})
        self.write("rust/a/tests/one.rs", "fn nobody_calls_it() {\n" + reads + "}\n")
        self.commit()
        with self.assertRaisesRegex(ValueError, r"rust/a/tests/\w"):
            renew.keepers(self.root)

    def test_each_file_that_is_kept_has_a_test_that_is_found(self):
        sources = "".join((ROOT / path).read_text(encoding="utf-8") for path, *_ in renew.grep(ROOT, renew.KEEPS, "rust/*.rs", "renderer/bridge/*.rs"))
        kept = [path.name for pattern in renew.KEPT for path in ROOT.glob(pattern)]
        self.assertGreater(len(kept), 10)
        self.assertEqual([name for name in kept if name not in sources], [])
        self.assertEqual(sum(map(len, renew.keepers(ROOT).values())), len(renew.grep(ROOT, renew.KEEPS, "rust/*.rs", "renderer/bridge/*.rs")))

    def test_a_check_names_it_and_a_run_writes_it(self):
        self.write("kept.json", "then\n")
        self.commit()
        code, said = self.run_it((renew.Step("none", nothing),), check=True, answers=True)
        self.assertEqual((code, self.read("kept.json")), (1, "then\n"), said)
        self.assertIn("out of date what asks_the_host keeps: C600_WRITE_ANSWERS=1 cargo test", said)
        code, said = self.run_it((renew.Step("none", nothing),), answers=True)
        self.assertEqual((code, self.read("kept.json")), (0, "now\n"), said)
        self.assertIn("renewed     kept.json: what the program answers now", said)

    def test_what_did_not_run_or_stays_red_is_a_failure(self):
        for name, words in (("no-such-test", "asks_the_host did not run to its end"), ("never-green", "asks_the_host: red while it wrote")):
            with self.subTest(name):
                self.write(name, "")
                code, said = self.run_it((renew.Step("none", nothing),), answers=True)
                self.assertEqual(code, 2, said)
                self.assertIn(words, said)
                self.assertNotIn("up to date", said)
                (self.root / name).unlink()

    def test_what_is_written_after_a_review_only_is_for_a_person(self):
        self.write("rust/a/tests/one.rs", '#[test]\nfn looks() {\n    if std::env::var("C600_WRITE_EVIDENCE").is_ok() {}\n}\n')
        self.write("looks.json", "then\n")
        self.commit()
        code, said = self.run_it((renew.Step("none", nothing),), answers=True)
        self.assertEqual((code, self.read("looks.json")), (1, "then\n"), said)
        self.assertIn("to decide   looks: the file it keeps is no longer so", said)


class Digests(Repository):
    """The wiki's claims and the pins of the format packet."""

    STEPS = (renew.Step("digests", renew.digests),)
    CITED = "first\nsecond\nthe cited words\nlast\n"

    def setUp(self):
        super().setUp()
        self.write("code.py", self.CITED)
        self.write("docs/wiki/SCHEMA.md", "schema\n")
        self.write("docs/wiki/log.md", "# Log\n")
        self.write("docs/wiki/index.md", "- [page](evidence/page.md)\n")
        self.pins([], [])
        self.page()
        self.commit()

    def page(self, kind="source", path="code.py", line="line: 3, ", sha=None):
        self.write("docs/wiki/evidence/page.md",
                   PAGE.format(kind=kind, path=path, line=line, sha=sha or file_sha256(self.root / path)))

    def pins(self, candidate, inputs):
        entries = [[{"path": path, "sha256": sha} for path, sha in part] for part in (candidate, inputs)]
        self.write(renew.PINS, json.dumps({"note": OLD, "candidate": entries[0], "inputs": entries[1]}, indent=1) + "\n")

    def test_a_claim_follows_its_words_and_nothing_else_of_the_page_changes(self):
        before = self.read("docs/wiki/evidence/page.md")
        was = file_sha256(self.root / "code.py")
        self.write("code.py", "a new line\n" + self.CITED)
        self.commit()
        code, said = self.run_it(self.STEPS)
        self.assertEqual(code, 0, said)
        now = file_sha256(self.root / "code.py")
        claim = f"line: 3, sha256: {was}, checked_at: 2026-12-01"
        self.assertEqual(self.read("docs/wiki/evidence/page.md"),
                         before.replace(claim, f"line: 4, sha256: {now}, checked_at: {datetime.date.today()}"))

    def test_words_that_are_gone_are_for_a_person(self):
        before = self.read("docs/wiki/evidence/page.md")
        self.write("code.py", self.CITED.replace("the cited words", "other words"))
        self.commit()
        code, said = self.run_it(self.STEPS)
        self.assertEqual((code, self.read("docs/wiki/evidence/page.md")), (1, before))
        self.assertRegex(said, r"(?m)^to decide +docs/wiki/evidence/page\.md:8: .*the cited words.*" + file_sha256(self.root / "code.py"))

    def test_no_digest_of_a_file_that_a_commit_would_not_hold(self):
        self.pins([], [("new.py", OLD), ("code.py", OLD)])
        self.commit()
        self.write("new.py", "never added\n")
        self.write("code.py", self.CITED + "typed, not staged\n")
        before = self.whole()
        code, said = self.run_it(self.STEPS)
        self.assertEqual((code, self.whole()), (1, before))
        self.assertRegex(said, r"(?m)^to decide .*new\.py.*git add")
        self.assertRegex(said, r"(?m)^to decide .*code\.py.*git add")
        self.git("add", "-A")
        code, said = self.run_it(self.STEPS)
        self.assertEqual(code, 0, said)
        self.assertIn(file_sha256(self.root / "new.py"), self.read(renew.PINS))

    def test_a_join_in_conflict_stops_the_run_before_it_writes(self):
        self.pins([], [("code.py", OLD)])
        self.commit()
        self.git("checkout", "-q", "-b", "side")
        self.write("code.py", self.CITED.replace("first", "theirs"))
        self.commit()
        self.git("checkout", "-q", "main")
        self.write("code.py", self.CITED.replace("first", "ours"))
        self.commit()
        self.git("merge", "side", check=False)
        self.assertIn("<" * 7, self.read("code.py"))
        for staged in (False, True):  # a marker that was committed with the join is one too
            with self.subTest(staged=staged):
                if staged:
                    self.git("add", "-A")
                before = self.whole()
                code, said = self.run_it(self.STEPS)
                self.assertEqual((code, self.whole()), (2, before))
                self.assertRegex(said, r"(?m)^failed +code\.py:1\b")
        # Settled in the file, but git still lists it as unsettled.
        self.git("reset", "-q", "--hard")
        self.git("merge", "side", check=False)
        self.write("code.py", self.CITED)
        code, said = self.run_it(self.STEPS)
        self.assertEqual(code, 2)
        self.assertRegex(said, r"(?m)^failed +code\.py.*git add")

    def test_the_record_of_a_run_the_model_and_the_frozen_packet_are_never_renewed(self):
        for path in ("result.json", "assets/model.npz", "chapter.md"):
            self.write(path, "changed\n")
        self.pins([("chapter.md", OLD)], [("assets/model.npz", OLD)])
        self.page(kind="performance", path="result.json", line="", sha=OLD)
        self.commit()
        before = self.whole()
        code, said = self.run_it(self.STEPS)
        self.assertEqual((code, self.whole()), (1, before))
        for path in ("result.json", "assets/model.npz", "chapter.md"):
            self.assertRegex(said, rf"(?m)^to decide .*{path}")


class Lists(Repository):
    """The lists that hold verdicts: what is gone may be taken out of a list of names, and no verdict is made up."""

    def test_a_member_that_is_gone_goes_and_a_new_one_waits_for_a_verdict(self):
        self.write("tests/solve_state.py", (ROOT / "tests/solve_state.py").read_text(encoding="utf-8"))
        self.write("renderer/shell/project/Panel.cs", "class Panel\n{\n    private int kept;\n    private int fresh;\n}\n")
        ledger = {"format": "x", "read_with": "y", "cleared": {}, "follows": {}, "window": {"Panel": "gone kept"}, "texts": {},
                  "sample": {"Left": "all"}, "value": {}}
        self.write(renew.STATE, json.dumps(ledger, indent=1) + "\n")
        self.commit()
        code, said = self.run_it((renew.Step("state", renew.state),))
        self.assertEqual(code, 1)
        now = json.loads(self.read(renew.STATE))
        self.assertEqual((now["window"], now["sample"]), ({"Panel": "kept"}, {}))
        self.assertRegex(said, r"(?m)^to decide .*Panel.*fresh.*renderer/shell/project/Panel\.cs:4")
        self.assertNotIn("fresh", self.read(renew.STATE))

    def test_a_place_that_is_gone_keeps_its_sentence_until_somebody_reads_it(self):
        self.write("tests/test_k2_start.py", (ROOT / "tests/test_k2_start.py").read_text(encoding="utf-8"))
        place = "renderer/shell/project/Panel.cs"
        self.write(place, "class Panel\n{\n    bool a = ShellJumble.Solving;\n}\n")
        self.write(renew.STARTS, json.dumps({"starts": [], "uses": {place: [{"at": "ShellJumble.On", "verdict": "live", "what": "my words"}]}}, indent=1))
        self.commit()
        before = self.whole()
        code, said = self.run_it((renew.Step("starts", renew.starts),))
        self.assertEqual((code, self.whole()), (1, before))
        self.assertRegex(said, rf"(?m)^to decide +{place}:3: ")
        self.assertRegex(said, rf"(?m)^to decide +{renew.STARTS}:\d+: .*ShellJumble\.On")

    def test_a_test_that_no_list_names_is_named(self):
        self.write("tools/ci/run_headless.py", 'CHECKS = [\n    ["tests/test_a.py"],\n    ["tests/test_gone.py"],\n]\nNOT_RUN = {"tests/test_b.py"}\n')
        for name in "abc":
            self.write(f"tests/test_{name}.py", "")
        self.commit()
        code, said = self.run_it((renew.Step("lists", renew.lists),))
        self.assertEqual(code, 1)
        self.assertRegex(said, r'(?m)^to decide +tools/ci/run_headless\.py:4: .*\["tests/test_c\.py"\]')
        self.assertRegex(said, r"(?m)^to decide +tools/ci/run_headless\.py:3: .*test_gone")
        self.assertNotRegex(said, r"test_[ab]\.py")

    def test_a_key_that_changed_is_named_with_the_line_of_the_list(self):
        files = (renew.KEYS, renew.KEY_TEST, renew.DESIGN)
        for path in files:
            (self.root / path).parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / path, self.root / path)
        self.commit()
        code, said = self.run_it((renew.Step("keys", renew.keys),))
        self.assertEqual(code, 0, said)  # on the repository's own three files the reader agrees with the Rust test
        design = self.read(renew.DESIGN)
        self.write(renew.DESIGN, design.replace('"key": "F1"', '"key": "F2"', 1))
        self.write(renew.KEYS, self.read(renew.KEYS).replace('"KeyW"', '"KeyV"', 1))
        before = self.read(renew.KEY_TEST)
        code, said = self.run_it((renew.Step("keys", renew.keys),))
        self.assertEqual((code, self.read(renew.KEY_TEST)), (1, before))
        gone = before[:before.index('"global F1: help.open"')].count("\n") + 1
        self.assertRegex(said, rf'(?m)^to decide +{renew.KEY_TEST}:{gone}: .*"global F1: help\.open"')
        self.assertIn('"global F2: help.open"', said)
        self.assertIn('"global W: radial.workspace"', said)  # free now, where the old map had a grip
        # A map written in a way that the reader does not know is a failure and no empty list.
        self.write(renew.KEYS, self.read(renew.KEYS).replace("TWIST_KEYS {", "other_keys() {"))
        self.assertEqual(self.run_it((renew.Step("keys", renew.keys),))[0], 2)


if __name__ == "__main__":
    unittest.main()
