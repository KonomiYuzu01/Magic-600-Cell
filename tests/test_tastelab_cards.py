"""Nexus cards: checks, the private cards file and the K2 brief, on a temporary Store with synthetic images."""
from __future__ import annotations

import io
import json
import re
import shutil
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock
from uuid import uuid4

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))

try:
    from PIL import Image
    HAVE_PIL = True
except ImportError:
    HAVE_PIL = False

from tastelab import cards, common, store  # noqa: E402


def js_list(text, name):
    return re.findall(r'"([^"]+)"', re.search(rf"export const {name} = Object\.freeze\(\[(.*?)\]\)", text, re.S)[1])


def js_labels(text, name):
    body = re.search(rf"export const {name} = Object\.freeze\(\{{(.*?)\}}\)", text, re.S)[1]
    return {key: label for key, label in re.findall(r'"?([a-z-]+)"?: "([^"]+)"', body)}


class CardRuleTests(unittest.TestCase):
    def test_bridges_and_places_match_the_references_page(self):
        text = (ROOT / "tools" / "tastelab" / "refs" / "model.js").read_text(encoding="utf-8")
        self.assertEqual(list(cards.BRIDGES), js_list(text, "BRIDGES"))
        self.assertEqual(list(cards.PLACES), js_list(text, "PLACES"))
        self.assertEqual(cards.BRIDGE_LABELS, js_labels(text, "BRIDGE_LABELS"))
        self.assertEqual(cards.PLACE_LABELS, js_labels(text, "PLACE_LABELS"))

    def test_a_card_is_checked_and_its_text_cleaned(self):
        sha = "a" * 64
        card = cards.make(sha, "  the  ring of   lamps ", "symmetry", "theme", " quiet\tlight ", updated="2026-12-01T10:00:00Z")
        self.assertEqual((card.interest, card.note, card.updated), ("the ring of lamps", "quiet light", "2026-12-01T10:00:00Z"))
        for args, reason in [
            (("x" * 64, "a", "symmetry", "theme"), "unknown image"),
            ((sha, "   ", "symmetry", "theme"), "write what interests you"),
            ((sha, "a" * 121, "symmetry", "theme"), "at most 120"),
            ((sha, "a\x07b", "symmetry", "theme"), "control characters"),
            ((sha, "a", "geometry", "theme"), "choose a bridge"),
            ((sha, "a", "symmetry", None), "choose a place"),
            ((sha, "a", "symmetry", "theme", "n" * 301), "at most 300"),
        ]:
            with self.assertRaisesRegex(ValueError, reason):
                cards.make(*args)


@unittest.skipUnless(HAVE_PIL, "Pillow is required")
class CardFileTests(unittest.TestCase):
    def setUp(self):
        tmp = Path(tempfile.gettempdir()) / f"tastelab-test-{uuid4().hex}"
        tmp.mkdir()
        self.addCleanup(shutil.rmtree, tmp, ignore_errors=True)
        guard = mock.patch.object(common, "PRIVATE_BASE", tmp)
        guard.start()
        self.addCleanup(guard.stop)
        self.root = tmp / "library"
        self.db = store.Store(self.root)
        self.addCleanup(self.db.close)
        self.number = 0

    def add(self, tier, **fields):
        self.number += 1
        sha = f"{self.number:064x}"
        thumb = io.BytesIO()
        Image.new("RGB", (32, 24), (self.number, 40, 90)).save(thumb, format="JPEG")
        meta = store.ImageMeta(sha, fields.pop("source", "met"), "private-reference" if tier == "B" else "CC0-1.0",
                               fields.pop("attribution", "Synthetic"), tier, "test", 32, 24, **fields)
        self.assertEqual(self.db.add_image(meta, thumb.getvalue()), "stored")
        return sha

    def test_cards_file_round_trips_in_order_and_refuses_damage(self):
        a, b = self.add("A"), self.add("B", source="archive")
        made = {b: cards.make(b, "the hatching", "stage-order", "icon-motif", updated="2026-12-01T10:00:00Z"),
                a: cards.make(a, "Ein Ring – 環", "hopf-fibres", "theory-figure", "fine", updated="2026-12-01T10:01:00Z")}
        path = cards.save(self.root, made)
        self.assertEqual(path, self.root / "cards.json")
        self.assertEqual(cards.load(self.root), made)
        self.assertEqual(list(cards.load(self.root)), [b, a])
        self.assertNotIn(b"\r\n", path.read_bytes())
        self.assertIn("環", path.read_text(encoding="utf-8"))
        data = json.loads(path.read_text(encoding="utf-8"))
        for damaged in (dict(data, kind="other"), dict(data, version=2), dict(data, extra=True),
                        dict(data, cards=[data["cards"][0], data["cards"][0]]),
                        dict(data, cards=[dict(data["cards"][0], bridge="nope")]),
                        dict(data, cards=[dict(data["cards"][0], colour="red")])):
            path.write_text(json.dumps(damaged), encoding="utf-8")
            with self.assertRaises(common.Refused):
                cards.load(self.root)
        path.write_text("[", encoding="utf-8")
        with self.assertRaises(common.Refused):
            cards.load(self.root)

    def test_brief_gives_class_a_credit_and_only_the_owners_words_for_class_b(self):
        a = self.add("A", title="Armillary  sphere", attribution="A. Maker", page_url="https://example.org/a")
        b = self.add("B", source="safebooru", attribution="Private Artist", title="Secret title",
                     page_url="https://private.example/b", image_url="https://private.example/b.jpg", query="hidden term")
        gone = self.add("A", title="Gone")
        made = {a: cards.make(a, "rings inside rings", "symmetry", "theme"),
                b: cards.make(b, "soft hatching on the edges", "instrument", "celebration", "warm"),
                gone: cards.make(gone, "a lost one", "other", "other")}
        self.db.remove_image(gone)
        text = cards.brief(self.db, made, day="2026-12-01")
        self.assertIn('1. "rings inside rings" (bridge: Symmetry; place: Theme)', text)
        self.assertIn('Image (class A): "Armillary sphere"; A. Maker; met; CC0-1.0; https://example.org/a', text)
        self.assertIn('2. "soft hatching on the edges" (bridge: Instrument metaphor; place: Celebration)', text)
        self.assertIn("a class B private reference, not described here", text)
        self.assertIn('Owner\'s note: "warm"', text)
        self.assertIn("removed from the library", text)
        for private in ("Secret title", "Private Artist", "safebooru", "private.example", "hidden term", b):
            self.assertNotIn(private, text)
        self.assertIn("No cards yet.", cards.brief(self.db, {}, day="2026-12-01"))

    def test_brief_command_writes_the_report(self):
        a = self.add("A")
        cards.save(self.root, {a: cards.make(a, "lamps", "symmetry", "theme")})
        output = io.StringIO()
        with mock.patch.object(sys, "stdout", output):
            self.assertEqual(cards.main(["--data", str(self.root)]), 0)
        report = self.root / "reports" / "k2-nexus-cards.md"
        self.assertIn(str(report), output.getvalue())
        self.assertIn('"lamps"', report.read_text(encoding="utf-8"))
        self.assertNotIn(b"\r\n", report.read_bytes())


if __name__ == "__main__":
    unittest.main(verbosity=2)
