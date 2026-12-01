"""Source checks for the LP6 language product's shipping inventory."""

import json
from pathlib import Path, PurePosixPath
import runpy
import shutil
import tempfile
from types import SimpleNamespace
import unittest
from uuid import uuid4


ROOT = Path(__file__).resolve().parents[1]
package = SimpleNamespace(**runpy.run_path(str(ROOT / "tools/release/language_package.py")))


class LanguagePackageTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.inventory = package.check_inventory(ROOT)

    def test_CT_LB5_12(self):
        modules = {path.relative_to(ROOT).as_posix() for path in (ROOT / "rust/c600-library/src").glob("research_*.6cs")}
        self.assertTrue(modules)
        self.assertEqual(modules, {entry["path"] for entry in self.inventory["compiled_files"]
                                   if entry["tag"] == "research-library"})
        checkers = self.inventory["research_archive_checkers"]
        self.assertEqual({entry["id"].split(".")[0] for entry in checkers}, {f"s{stage}" for stage in range(14, 20)})
        self.assertTrue({entry["path"] for entry in checkers} <= {entry["path"] for entry in self.inventory["compiled_files"]})
        self.assertEqual(self.inventory["members"]["c600-checkers"]["role"], "product")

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
        self.write(f"{self.library}/lib.rs", 'const SOURCE: &str = include_str!("research_demo.6cs");\n')
        self.write(f"{self.library}/research_demo.6cs", "demo\n")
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

    def test_undeclared_compiled_in_file(self):
        self.write(f"{self.library}/new.bin", "more\n")
        self.write(f"{self.library}/extra.rs", 'const FILE: &[u8] = include_bytes![/* path */ r#"new.bin"#,];\n')
        with self.assertRaisesRegex(package.PackageError, r"undeclared compiled-in file: .*new\.bin"):
            package.check_inventory(self.root)

    def test_stale_compiled_in_digest(self):
        self.write(f"{self.library}/research_demo.6cs", "edited\n")
        with self.assertRaisesRegex(package.PackageError, r"stale digest .*research_demo\.6cs"):
            package.check_inventory(self.root)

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
            {"format": "C600-MIGRATE", "version": 1, "access": ["read"]},
            {"format": "demo-draft-example-draft", "version": 7, "access": ["read", "write"]},
            {"format": "demo-example", "version": 7, "access": ["read", "write"]},
        ])

    def test_record_requires_current_inventory_and_lock_digests(self):
        record = {"inventory_sha256": package.sha256(self.root / package.INVENTORY),
                  "lock_sha256": package.sha256(self.root / package.LOCK), "files": []}
        path = self.write("record.json", json.dumps(record))
        package.check_inventory(self.root, path)
        for field in ("inventory_sha256", "lock_sha256"):
            with self.subTest(field=field):
                self.write("record.json", json.dumps({**record, field: "0" * 64}))
                with self.assertRaisesRegex(package.PackageError, f"stale {field}"):
                    package.check_inventory(self.root, path)


if __name__ == "__main__":
    unittest.main()
