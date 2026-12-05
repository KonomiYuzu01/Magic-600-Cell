"""The reduced round on a real temporary Store with synthetic images and embeddings (Taste Lab environment)."""
from __future__ import annotations

import io
import json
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
    import numpy as np
    from PIL import Image
    from tastelab import common, embed, learn, rounds, store
    HAVE_ENV = True
except ImportError:
    HAVE_ENV = False

MODEL = "fake-8"
DIM = 8


@unittest.skipUnless(HAVE_ENV, "needs the Taste Lab environment")
class RoundTests(unittest.TestCase):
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
        self.rng = np.random.default_rng(7)
        self.number = 0

    def add(self, tier, *, centre=0, source="met", query="term", embedded=True):
        self.number += 1
        sha = f"{self.number:064x}"
        thumb = io.BytesIO()
        Image.new("RGB", (32, 24), (self.number % 256, 40, 90)).save(thumb, format="JPEG")
        meta = store.ImageMeta(sha, source, "private-reference" if tier == "B" else "CC0-1.0", "Synthetic fixture",
                               tier, "test", 32, 24, title=f"Image {self.number}", query=query)
        vector = np.eye(DIM)[centre % DIM] + self.rng.normal(0, 0.02, DIM)
        embedding = (MODEL, DIM, embed.to_blob(embed.normalise(vector))) if embedded else None
        self.assertEqual(self.db.add_image(meta, thumb.getvalue(), embedding=embedding), "stored")
        return sha

    def test_class_a_takes_the_image_nearest_each_cluster_centre(self):
        groups = {c: [self.add("A", centre=c) for _ in range(5)] for c in range(4)}
        picks = rounds.pick_class_a(self.db, MODEL, n=4, seed=1)
        self.assertEqual(len(picks), 4)
        self.assertEqual({next(c for c, shas in groups.items() if sha in shas) for sha in picks}, set(groups))
        self.assertEqual(picks, rounds.pick_class_a(self.db, MODEL, n=4, seed=1))

    def test_class_a_returns_every_eligible_image_when_there_are_few(self):
        shas = [self.add("A", centre=i) for i in range(3)]
        self.add("A", embedded=False)
        removed = self.add("A", centre=5)
        self.db.remove_image(removed)
        self.add("B", source="archive")
        with mock.patch.object(learn.KMeans, "fit", side_effect=AssertionError("no fit needed")):
            self.assertEqual(rounds.pick_class_a(self.db, MODEL, n=10), sorted(shas))

    def test_class_b_is_spread_over_source_and_term_without_vectors_or_fits(self):
        b = {key: [self.add("B", source=key[0], query=key[1], embedded=False) for _ in range(count)]
             for key, count in ((("archive", "x"), 9), (("safebooru", "y"), 2), (("demozoo", "x"), 5))}
        with mock.patch.object(learn.KMeans, "fit", side_effect=AssertionError("class B fit")), \
                mock.patch.object(self.db, "embeddings", side_effect=AssertionError("class B vectors")):
            picks = rounds.pick_class_b(self.db, n=8, seed=3)
        counts = {key: len(set(picks) & set(shas)) for key, shas in b.items()}
        self.assertEqual(len(picks), len(set(picks)))
        self.assertEqual(counts, {("archive", "x"): 3, ("safebooru", "y"): 2, ("demozoo", "x"): 3})
        self.assertEqual(picks, rounds.pick_class_b(self.db, n=8, seed=3))
        self.assertEqual(len(rounds.pick_class_b(self.db, n=100)), 16)

    def test_build_alternates_tiers_and_saves_and_loads_the_same_round(self):
        for c in range(6):
            self.add("A", centre=c)
        for i in range(3):
            self.add("B", source="archive", query=f"t{i}")
        self.db.add_rating(f"{1:064x}", "like", "earlier")
        rnd = rounds.build(self.db, MODEL, n=4)
        self.assertEqual([m.tier for m in rnd.members], ["A", "B", "A", "B", "A", "B", "A"])
        self.assertEqual(rnd.after_rating, self.db.last_rating_id())
        path = rounds.save(self.root, rnd)
        self.assertEqual(path, self.root / "rounds" / "reduced.json")
        self.assertEqual(rounds.load(self.root), rnd)
        self.assertNotIn(b"\r\n", path.read_bytes())
        with mock.patch.object(rounds, "build", side_effect=AssertionError("built twice")):
            self.assertEqual(rounds.ensure(self.db, self.root, MODEL, say=lambda _text: None), rnd)

    def test_a_damaged_round_file_is_refused(self):
        self.add("A")
        good = rounds.to_json(rounds.build(self.db, MODEL, n=2))
        cases = [
            dict(good, kind="other"), dict(good, version=2), dict(good, extra=1), dict(good, after_rating=-1),
            dict(good, members=[{"sha256": "x" * 64, "tier": "A"}]),
            dict(good, members=[{"sha256": f"{1:064x}", "tier": "C"}]),
            dict(good, members=[{"sha256": f"{1:064x}", "tier": "A"}] * 2),
            dict(good, per_tier=0),
        ]
        for data in cases:
            with self.assertRaises(common.Refused):
                rounds.from_json(data)
        path = rounds.round_path(self.root)
        path.parent.mkdir(parents=True)
        path.write_text("{not json", encoding="utf-8")
        with self.assertRaises(common.Refused):
            rounds.load(self.root)

    def test_results_count_only_ratings_after_the_round_began(self):
        a = [self.add("A", centre=c) for c in range(3)]
        b = self.add("B", source="archive")
        self.db.add_rating(a[0], "like", "before", love=True)
        rnd = rounds.build(self.db, MODEL, n=3)
        self.assertEqual(rounds.results(self.db, rnd), {})
        self.db.add_rating(a[1], "dislike", "round")
        self.db.add_rating(a[1], "like", "round", love=True)
        self.db.add_rating(b, "like", "round")
        self.db.add_rating(a[2], "skip", "round")
        self.db.undo_last("round")
        done = rounds.results(self.db, rnd)
        self.assertEqual({sha: (r.verdict, r.love) for sha, r in done.items()}, {a[1]: ("like", True), b: ("like", False)})
        p = rounds.progress(self.db, rnd)
        self.assertEqual((p["total"], p["done"], p["love"]), (4, 2, 1))
        self.assertEqual(p["A"], {"total": 3, "done": 1, "like": 1, "love": 1})
        self.assertEqual(p["B"], {"total": 1, "done": 1, "like": 1, "love": 0})
        self.assertEqual(rounds.chosen(self.db, rnd), [(a[1], True), (b, False)])
        self.db.remove_image(b)
        self.assertEqual(rounds.progress(self.db, rnd)["B"]["total"], 0)
        self.assertEqual(rounds.chosen(self.db, rnd), [(a[1], True)])
        text = rounds.summary(self.db, rnd)
        self.assertIn("1 of 3 images have a verdict", text)
        self.assertNotIn("Image ", text)

    def test_round_selector_shows_members_without_a_verdict_in_order(self):
        for c in range(4):
            self.add("A", centre=c)
        rnd = rounds.build(self.db, MODEL, n=4)
        order = [m.sha256 for m in rnd.members]
        selector = rounds.RoundSelector(self.db, rnd)
        self.assertEqual(selector.next(2), order[:2])
        self.assertEqual(selector.next(2, exclude=[order[0]]), order[1:3])
        self.db.add_rating(order[1], "skip", "round")
        self.db.remove_image(order[2])
        self.assertEqual(selector.next(5), [order[0], order[3]])
        selector.shown(order[0])
        self.db.undo_last("round")
        self.assertEqual(selector.next(5), [order[0], order[1], order[3]])

    def test_progress_command_prints_counts_only(self):
        self.add("A")
        output = io.StringIO()
        with mock.patch.object(sys, "stdout", output):
            self.assertEqual(rounds.main(["--data", str(self.root)]), 0)
        self.assertIn("No reduced round yet", output.getvalue())
        rounds.save(self.root, rounds.build(self.db, MODEL, n=2))
        output = io.StringIO()
        with mock.patch.object(sys, "stdout", output):
            self.assertEqual(rounds.main(["--data", str(self.root)]), 0)
        self.assertIn("0 of 1 images have a verdict", output.getvalue())


if __name__ == "__main__":
    unittest.main(verbosity=2)
