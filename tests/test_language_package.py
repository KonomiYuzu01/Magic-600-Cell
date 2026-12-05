"""Source checks for the LP6 language product's shipping inventory."""

from contextlib import redirect_stderr
from io import StringIO
import json
import os
from pathlib import Path, PurePosixPath
import runpy
import shutil
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from uuid import uuid4


ROOT = Path(__file__).resolve().parents[1]
package = SimpleNamespace(**runpy.run_path(str(ROOT / "tools/release/language_package.py")))


class LanguagePackageTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.inventory = package.check_inventory(ROOT)

    # CT-LB5-12 (part: the language product's inventory, which the build record and its checker bind, holds the research
    # library and the research-archive checkers, and with test_CT_EV5_07 and the rejection tests keeps the theory book, proofs
    # and stage records out; not run: inspection of the assembled package's contents (the library and checkers included,
    # the theory book, proofs and stage records excluded), which needs K2/stage 4's package assembly)
    def test_CT_LB5_12(self):
        modules = {path.relative_to(ROOT).as_posix() for path in (ROOT / "rust/c600-library/src").glob("research_*.6cs")}
        self.assertTrue(modules)
        self.assertEqual(modules, {entry["path"] for entry in self.inventory["compiled_files"]
                                   if entry["tag"] == "research-library"})
        checkers = self.inventory["research_archive_checkers"]
        self.assertEqual({entry["id"].split(".")[0] for entry in checkers}, {f"s{stage}" for stage in range(14, 20)})
        self.assertTrue({entry["path"] for entry in checkers} <= {entry["path"] for entry in self.inventory["compiled_files"]})
        self.assertEqual(self.inventory["members"]["c600-checkers"]["role"], "product")

    # CT-EV5-07 (part: the inventory includes the research library and archive checkers and excludes the theory book, the
    # proofs and the stage records; not run: that library explanations are retained without extending the theory book,
    # a documentation check of D0 in milestone 2)
    def test_CT_EV5_07(self):
        members = self.inventory["members"]
        for name in ("c600-library", "c600-checkers", "c600-docs"):
            self.assertEqual(members[name]["role"], "product", name)
        self.assertTrue(self.inventory["research_archive_checkers"])
        self.assertTrue(any(entry["tag"] == "research-library" for entry in self.inventory["compiled_files"]))
        self.assertTrue((ROOT / package.THEORY_BOOK).is_dir())
        self.assertTrue((ROOT / package.STAGE_RECORDS).is_dir())
        self.assertTrue((ROOT / "rust/c600-evidence/obligation/prelude-draft-1.lean").is_file())
        for field in ("compiled_files", "runtime_files"):
            for entry in self.inventory[field]:
                path = PurePosixPath(entry["path"])
                self.assertFalse(path.is_relative_to("research"), path)
                self.assertNotEqual(path.suffix, ".lean", path)


class InventoryRejectionTests(unittest.TestCase):
    def setUp(self):
        self.root = (Path(tempfile.gettempdir()) / f"c600-language-package-{uuid4().hex}").resolve()
        self.root.mkdir()
        self.addCleanup(shutil.rmtree, self.root)
        members = ("c600-library", "c600-checkers", "c600-session")
        self.write("rust/Cargo.toml", "[workspace]\nmembers = " + json.dumps(members) + "\n")
        for name in members:
            self.write(f"rust/{name}/Cargo.toml", f'[package]\nname = "{name}"\nversion = "0.0.0"\n')
            self.write(f"rust/{name}/src/lib.rs", "")
        self.library = "rust/c600-library/src"
        self.embedded = "docs/embedded.txt"
        self.write(f"{self.library}/lib.rs", 'const SOURCE: &str = include_str!("research_demo.6cs");\n'
                   f'const EMBEDDED: &str = include_str!("../../../{self.embedded}");\n')
        self.write(f"{self.library}/research_demo.6cs", "demo\n")
        self.binary = "demo-import"
        self.write(f"rust/c600-session/src/bin/{self.binary}.rs", "fn main() {}\n")
        self.write(self.embedded, "embedded\n")
        self.write("rust/c600-checkers/src/archive/mod.rs", "pub mod s14;\nfn registry() { [s14::SUBCHECKERS]; }\n")
        self.write("rust/c600-checkers/src/archive/s14/mod.rs",
                   "static SUBCHECKERS: &[&SubChecker] = &[&demo::SUB];\n")
        self.write("rust/c600-checkers/src/archive/s14/demo.rs", '''
static SOURCES: Sources = Sources::new("s14.demo", &[]);
static SUB: SubChecker = SubChecker { checker: Checker { sources: &SOURCES } };
''')
        self.write("rust/c600-session/src/persist/record.rs", '''
const FROZEN_KINDS: [&str; 1] = ["example"];
const DRAFT_KINDS: [&str; 1] = ["draft-example"];
fn ident(kind: &str) -> String {
    if FROZEN_KINDS.contains(&kind) { format!("demo-{kind}") }
    else { format!("demo-{kind}-draft") }
}
fn supported(header: &Json) -> bool { header.get("version") == Some(&Json::Int(7)) }
''')
        self.lock = "version = 4\n" + "".join(self.lock_entry(name, version)
                                              for name, version in package.APPROVED_EXTERNAL.items())
        self.write(package.LOCK, self.lock)
        self.write(package.MODEL_MANIFEST, '{"files":{}}\n')
        self.inventory = package.derive_inventory(self.root)
        self.write_inventory()

    def write(self, relative, text):
        path = self.root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(text.encode("utf-8"))
        return path

    def write_inventory(self):
        path = self.root / package.INVENTORY
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(package.canonical(self.inventory))

    @staticmethod
    def lock_entry(name, version):
        return (f'\n[[package]]\nname = "{name}"\nversion = "{version}"\n'
                f'source = "{package.REGISTRY}"\nchecksum = "{"a" * 64}"\n')

    def run_cli(self, *args):
        errors = StringIO()
        with patch.dict(package.main.__globals__, ROOT=self.root), redirect_stderr(errors):
            status = package.main(args)
        return status, errors.getvalue()

    def assert_cli_error(self, message, *args):
        status, error = self.run_cli(*args)
        self.assertEqual(status, 1, error)
        self.assertIn(message, error)

    def build_record(self, edit=None):
        artifacts = []
        for name, member in self.inventory["members"].items():
            artifact = self.write(f"target/{name}.rlib", "artifact\n")
            artifacts.append(json.dumps({
                "reason": "compiler-artifact",
                "manifest_path": str(self.root / member["path"] / "Cargo.toml"),
                "target": {"kind": ["lib"], "name": name},
                "filenames": [str(artifact)],
            }))
        binary = self.write(f"target/fixture-target/release/{self.binary}", "binary\n")
        artifacts.append(json.dumps({
            "reason": "compiler-artifact",
            "manifest_path": str(self.root / "rust/c600-session/Cargo.toml"),
            "target": {"kind": ["bin"], "name": self.binary},
            "executable": str(binary),
            "filenames": [str(binary)],
        }))
        responses = {("git", "rev-parse"): "0123456789abcdef0123456789abcdef01234567",
                     ("git", "--no-optional-locks"): "",
                     ("rustc", "-vV"): "host: fixture-target",
                     ("cargo", "-V"): "cargo fixture"}

        def command_output(_root, *command):
            if command[:2] == ("cargo", "build"):
                if edit is not None:
                    self.write(*edit)
                return "\n".join(artifacts)
            return responses[command[:2]]

        record = self.root / "record.json"
        with patch.dict(package.build.__globals__, command_output=command_output):
            package.build(self.root, self.root / "target", record)
        return record

    def test_undeclared_compiled_in_file(self):
        self.write(f"{self.library}/new.bin", "more\n")
        self.write(f"{self.library}/extra.rs", 'const FILE: &[u8] = include_bytes![/* path */ r#"new.bin"#,];\n')
        self.assert_cli_error("language inventory is out of date", "inventory", "--check")
        with self.assertRaisesRegex(package.PackageError, r"undeclared compiled-in file: .*new\.bin"):
            package.check_inventory(self.root)

    def test_new_member_rejects_old_inventory(self):
        members = [*self.inventory["members"], "c600-new"]
        self.write("rust/Cargo.toml", "[workspace]\nmembers = " + json.dumps(members) + "\n")
        self.write("rust/c600-new/Cargo.toml", '[package]\nname = "c600-new"\nversion = "0.0.0"\n')
        self.write("rust/c600-new/src/lib.rs", "")
        self.assert_cli_error("language inventory is out of date", "inventory", "--check")
        with self.assertRaisesRegex(package.PackageError, r"language inventory is out of date \(members\)"):
            package.check_inventory(self.root)

    def test_stale_compiled_in_digest(self):
        record = self.build_record()
        path = f"{self.library}/research_demo.6cs"
        self.write(path, "edited\n")
        self.assertEqual(self.run_cli("inventory", "--check"), (0, ""))
        self.assert_cli_error(f"stale digest for compiled-in file: {path}", "check", "--record", str(record),
                              "--target-dir", str(self.root / "target"))

    def test_stale_member_source_digest(self):
        record = self.build_record()
        self.write("rust/c600-session/src/lib.rs", "// edited\n")
        self.assertEqual(self.run_cli("inventory", "--check"), (0, ""))
        self.assert_cli_error("stale member source digest: c600-session", "check", "--record", str(record),
                              "--target-dir", str(self.root / "target"))

    def test_record_commit_is_informational_and_digests_bind(self):
        # A build record's commit names the build's checkout for a reader; its digests bind it (integration read A2).
        record = self.build_record()
        target = ("--target-dir", str(self.root / "target"))
        data = json.loads(record.read_text())
        for commit in ("fedcba9876543210fedcba9876543210fedcba98", data["commit"]):
            with self.subTest(commit=commit):
                data["commit"] = commit
                record.write_text(json.dumps(data))
                self.assertEqual(self.run_cli("check", "--record", str(record), *target), (0, ""))
        for commit in ("fedcba9876543210fedcba9876543210fedcba98", "0123456789abcdef0123456789abcdef01234567"):
            with self.subTest(stale="inventory_sha256", commit=commit):
                stale = dict(data, commit=commit, inventory_sha256="0" * 64)
                record.write_text(json.dumps(stale))
                self.assert_cli_error("stale inventory_sha256", "check", "--record", str(record), *target)
            with self.subTest(stale="member_sources", commit=commit):
                sources = dict(data["member_sources"], **{"c600-session": "0" * 64})
                record.write_text(json.dumps(dict(data, commit=commit, member_sources=sources)))
                self.assert_cli_error("stale member source digest: c600-session", "check", "--record", str(record),
                                      *target)

    def test_build_rejects_changed_inputs(self):
        for path in ("rust/c600-session/src/lib.rs", self.embedded):
            with self.subTest(path=path):
                with self.assertRaisesRegex(package.PackageError, "checkout changed while building"):
                    self.build_record(edit=(path, "// edited\n"))
                self.assertFalse((self.root / "record.json").exists())

    def test_fifth_external_crate(self):
        self.write(package.LOCK, self.lock + self.lock_entry("extra", "1.2.3"))
        self.inventory = package.derive_inventory(self.root)
        self.write_inventory()
        with self.assertRaisesRegex(package.PackageError, "four approved.*extra 1.2.3"):
            package.check_inventory(self.root)

    def test_excluded_compiled_in_path(self):
        for relative in ("research/capture.json", f"{package.THEORY_BOOK}/book.tex",
                         f"{package.STAGE_RECORDS}/14-blocking-structure/record.json",
                         "rust/c600-evidence/obligation/prelude-draft-1.lean"):
            with self.subTest(path=relative):
                self.write(relative, "excluded\n")
                self.write(f"{self.library}/extra.rs", f'const FILE: &str = include_str!("../../../{relative}");\n')
                with self.assertRaisesRegex(package.PackageError, "excluded"):
                    package.check_inventory(self.root)

    def test_excluded_declared_path(self):
        self.inventory["runtime_files"].append({"path": "research/undeclared.json", "sha256": "a" * 64})
        self.write_inventory()
        with self.assertRaisesRegex(package.PackageError, "excluded package path"):
            package.check_inventory(self.root)

    def test_source_edition_derivation_and_target_exclusion(self):
        self.write("rust/c600-library/target/generated.rs", 'include_str!("missing");\n')
        self.assertEqual(package.check_inventory(self.root)["editions"], [
            {"format": "C600-MIGRATE", "version": 1, "access": ["read", "write"]},
            {"format": "demo-draft-example-draft", "version": 7, "access": ["read", "write"]},
            {"format": "demo-example", "version": 7, "access": ["read", "write"]},
        ])

    def test_record_requires_current_inventory_and_lock_digests(self):
        path = self.build_record()
        record = json.loads(path.read_bytes())
        target = ("--target-dir", str(self.root / "target"))
        self.assertEqual(self.run_cli("check", "--record", str(path), *target), (0, ""))
        for field, relative in (("inventory_sha256", package.INVENTORY), ("lock_sha256", package.LOCK)):
            with self.subTest(field=field):
                self.write("record.json", json.dumps({**record, field: "0" * 64}))
                self.assert_cli_error(f"stale {field}: {relative}", "check", "--record", str(path), *target)

    # LP6-17: a record is complete, and its outputs are the build directory's bytes.
    def test_record_must_be_complete_and_match_the_build(self):
        path = self.build_record()
        record = json.loads(path.read_bytes())
        target = ("--target-dir", str(self.root / "target"))
        self.assertEqual({entry["kind"] for entry in record["files"]}, {"binary", "library"})
        binary = next(entry for entry in record["files"] if entry["kind"] == "binary")
        cases = {"build record names no output files": {**record, "files": []},
                 f"omits product outputs: c600-session/{self.binary}":
                     {**record, "files": [entry for entry in record["files"] if entry is not binary]},
                 "omits product outputs: c600-library":
                     {**record, "files": [entry for entry in record["files"] if entry["crate"] != "c600-library"]},
                 "another size than recorded": {**record, "files": [
                     {**entry, "size": entry["size"] + 1} if entry is binary else entry for entry in record["files"]]},
                 "uncommitted changes": {**record, "clean": False}}
        for field in package.RECORD_IDENTITY:
            cases[f"lacks its {field}"] = {key: value for key, value in record.items() if key != field}
        for message, data in cases.items():
            with self.subTest(message=message):
                self.write("record.json", json.dumps(data))
                self.assert_cli_error(message, "check", "--record", str(path), *target)
        self.write("record.json", json.dumps(record))
        self.assert_cli_error("needs --target-dir", "check", "--record", str(path))
        built = self.root / "target" / binary["path"]
        built.write_bytes(built.read_bytes().upper())
        self.assert_cli_error("another digest than recorded", "check", "--record", str(path), *target)
        built.unlink()
        self.assert_cli_error("missing from the target directory", "check", "--record", str(path), *target)


@unittest.skipUnless(os.environ.get("C600_PACKAGE_REAL_BUILD") == "1",
                     "set C600_PACKAGE_REAL_BUILD=1 to build the product and check its record (a release build)")
class RealBuildRecordTests(unittest.TestCase):
    def test_real_build_record_checks(self):
        target = (Path(tempfile.gettempdir()) / f"c600-language-build-{uuid4().hex}").resolve()
        self.addCleanup(shutil.rmtree, target, True)
        target.mkdir()
        record = target / "record.json"
        package.build(ROOT, target, record)
        package.check_inventory(ROOT, record, target)


if __name__ == "__main__":
    unittest.main()
