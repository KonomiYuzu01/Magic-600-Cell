"""D0's documentation checks (LP6 milestone 2; PHS.34, EV5.2, EV5.10): `tools/language/docs.py`.

The generated error catalogue must equal what the tool generates from chapter 13 now, and every Markdown page under
docs/language/ must hold only resolving links, glossary anchors that exist, chapter 13 codes that are registry rows
and no private path. Each check also runs on a planted counterexample, which shows that it can fail. The reference
and principle-record pages are checked by `rust/c600-docs/tests/d0_docs.rs`.

Source evidence only; nothing here is Windows, DirectX, input, long-session or performance evidence.
"""
from __future__ import annotations

import importlib.util
import sys
import unittest
from pathlib import Path

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("language_docs", ROOT / "tools/language/docs.py")
docs = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(docs)


class LanguageDocsTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.registry = docs.reg.load_registry()
        cls.glossary = docs.anchors(docs.GLOSSARY)
        cls.page = docs.DOCS / "guide.md"

    def problems(self, text: str) -> list[str]:
        return docs.page_problems(self.page, text, self.registry, self.glossary)

    def test_the_docs_are_current_and_clean(self):
        self.assertEqual(docs.check(docs.generated()), [])

    def test_the_index_names_every_part_of_phs_34(self):
        index = (docs.DOCS / "README.md").read_text(encoding="utf-8")
        for part in ("reference/README.md", "principles/README.md", "errors.md", "glossary.md", "guide.md",
                     "language.md", "supported-data.md", "migration.md", "policy.md"):
            self.assertIn(part, index)

    def test_the_overview_example_is_the_source(self):
        """language.md's example is the words module's whole source, so a rename of the edition reaches both."""
        page = (docs.DOCS / "language.md").read_text(encoding="utf-8")
        block = page.split("```text\n", 1)[1].split("```", 1)[0]
        source = (docs.ROOT / "rust/c600-library/src/words.6cs").read_text(encoding="utf-8")
        self.assertEqual(block, source)

    def test_supported_data_lists_every_inventory_edition(self):
        """supported-data.md is generated from LP6 K0's inventory and lists every edition it declares."""
        page = docs.SUPPORTED.read_text(encoding="utf-8")
        for e in docs.json.loads(docs.INVENTORY.read_text(encoding="utf-8"))["editions"]:
            self.assertIn(f"| `{e['format']}` | {e['version']} |", page)

    def test_the_policy_page_names_the_identity_and_every_tier_entry(self):
        page = docs.POLICY.read_text(encoding="utf-8")
        self.assertIn(docs.hashlib.sha256(docs.POLICY_TABLE.read_bytes()).hexdigest(), page)
        for e in docs.json.loads(docs.BASE_TIER.read_text(encoding="utf-8"))["entries"]:
            name = f"{e['module']}.{e['entry']}" if e["kind"] == "function" else e["row"]
            classes = f" ({', '.join(f'`{name}`' for name in e['classes'])})" if e.get("classes") else ""
            self.assertIn(f"| `{name}` | {e['kind']} | {e['ruling']}{classes} |", page)

    def test_a_policy_table_naming_another_tier_fails(self):
        table = docs.json.loads(docs.POLICY_TABLE.read_text(encoding="utf-8"))
        table["transparent"]["sha256"] = "0" * 64
        with self.assertRaises(SystemExit):
            docs.render_policy(docs.json.dumps(table).encode(), docs.BASE_TIER.read_bytes())

    def test_every_registry_row_is_in_the_catalogue(self):
        page = docs.ERRORS.read_text(encoding="utf-8")
        for row in self.registry.rows:
            self.assertIn(f"| `{row.code}` |", page)
        for name in self.registry.categories:
            self.assertIn(f"| `{name}` |", page)

    def test_a_stale_generated_page_fails(self):
        expected = docs.generated()
        planted = {path: text + "\nedited by hand\n" for path, text in expected.items()}
        found = docs.check(planted)
        self.assertTrue(any("not current" in p for p in found), found)

    def test_a_broken_link_fails(self):
        self.assertEqual(self.problems("[ok](README.md)"), [])
        self.assertTrue(self.problems("[gone](no-such-page.md)"))

    def test_a_missing_glossary_anchor_fails(self):
        good = "[l](../progress/1.0/glossary/glossary.md#learning-path-ev56)"
        self.assertEqual(self.problems(good), [])
        self.assertTrue(self.problems("[t](../progress/1.0/glossary/glossary.md#no-such-term)"))

    def test_an_unregistered_code_fails(self):
        self.assertEqual(self.problems("`KN1:input.unknown_model`"), [])
        self.assertTrue(self.problems("`KN1:input.not_a_registered_code`"))

    def test_a_cited_test_must_exist(self):
        self.assertEqual(self.problems("`tests/test_language_docs.py::test_a_cited_test_must_exist`"), [])
        self.assertTrue(self.problems("`tests/test_language_docs.py::test_that_does_not_exist`"))
        self.assertTrue(self.problems("`tests/no_such_file.py::test_x`"))

    def test_a_private_path_fails(self):
        for text in ("/home/someone/x", "C:\\Users\\someone", "work/loop-memory/ledger.md", "/Users/someone/x"):
            self.assertTrue(self.problems(text), text)


if __name__ == "__main__":
    unittest.main()
