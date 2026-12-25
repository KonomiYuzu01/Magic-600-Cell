"""Regression tests for the share judge and a direct check of the model's turns."""

from collections import defaultdict
from fractions import Fraction
import gzip
import json
from pathlib import Path
import sys
import unittest
from zipfile import ZipFile

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "renderer" / "shell" / "k2_reference"))
from share import FORKED, HAND, IDENTITY, MODEL, SCRIPT, digest, piece_orbits, share, table  # noqa: E402

JOURNAL = "a" * 64
EFFECT = "b" * 64
RECIPE = "c" * 64
ROUND11 = ROOT / "research/jumbling/restoration/09-general-method"
PIECES = defaultdict(list)
for number, orbit in enumerate(piece_orbits()):
    PIECES[orbit].append(number)


def dump(obj):
    return json.dumps(obj, separators=(",", ":")).encode()


def step(turns=10, factors=(), home=(), effect=EFFECT):
    return dict(turns=turns, effect_sha256=effect, factors=list(factors), home=list(home))


def commit(origin, *steps, undone=False, discarded=False, recipe=RECIPE):
    return dict(origin=origin, undone=undone, discarded=discarded, recipe_sha256=recipe, steps=list(steps))


def replay(*commits, solved=True):
    return dict(version=2, model=MODEL, journal_sha256=JOURNAL, solved=solved,
                commits=[dict(row, n=n) for n, row in enumerate(commits, 1)])


def score(*commits, solved=True):
    raw = dump(replay(*commits, solved=solved))
    return share(raw, replay_sha256=digest(raw))


class ModelTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        assets = ROOT / "assets"
        manifest = json.loads((assets / "manifest.json").read_bytes())
        assert manifest["model_id"] == MODEL
        for name in ("model.npz", "primitives.npz"):
            assert digest((assets / name).read_bytes()) == manifest["files"]["assets/" + name]
        with ZipFile(assets / "model.npz") as archive:
            cls.piece = table(archive, "slot_piece", "i", 4)
            cls.orbit = table(archive, "orbit_id", "h", 2)
        with ZipFile(assets / "primitives.npz") as archive:
            cls.src, cls.dst, cls.offsets = (table(archive, name, "i", 4) for name in ("src", "dst", "offsets"))
        with gzip.open(ROUND11 / "data/realign.json.gz", "rt") as record:
            cls.word = json.load(record)["orbits"][17]["choice"]["word"]

    def letters(self, turn):
        begin, end = self.offsets[abs(turn) - 1:abs(turn) + 1]
        source, dest = self.src[begin:end], self.dst[begin:end]
        return (source, dest) if turn > 0 else (dest, source)

    def effect(self, turns):
        labels = list(range(len(self.piece)))
        for turn in turns:
            source, dest = self.letters(turn)
            for end, label in zip(dest, [labels[start] for start in source]):
                labels[end] = label
        effects = defaultdict(dict)
        for dest, source in enumerate(labels):
            if dest != source:
                p, q = self.piece[source], self.piece[dest]
                effects[self.orbit[p]][p] = q
        return effects

    def test_all_legal_turns_rule_out_the_two_turn_minimum(self):
        self.assertEqual((len(self.piece), len(self.orbit), len(self.offsets)), (259_800, 177_120, 1201))
        small, touched = [], 0
        for turn in range(1, 1201):  # Inversion preserves both support sizes.
            by_orbit = defaultdict(set)
            for s, d in zip(*self.letters(turn)):
                if s != d:
                    p, q = self.piece[s], self.piece[d]
                    o = self.orbit[p]
                    self.assertEqual(o, self.orbit[q])
                    moved = by_orbit[o]
                    if p != q:
                        moved.add(p)
            touched += len(by_orbit)
            small.extend((turn, o, len(p)) for o, p in by_orbit.items() if len(p) <= 3)
        self.assertEqual(touched, 42_000)
        self.assertCountEqual(small, [(t, o, 3) for t in range(2, 1201, 2) for o in (0, 34)])
        self.assertEqual(self.effect([2])[0], {1: 117, 117: 5, 5: 1})
        self.assertEqual(piece_orbits(), self.orbit)

    def test_j26_ten_turn_factor(self):
        self.assertEqual(len(self.word), 24)
        interior = self.effect(self.word[7:17])
        self.assertEqual(interior[17], {1191: 269, 269: 682, 682: 1191})
        self.assertEqual(score(commit(HAND, step(10)))["hand"], 10)

    def test_j27_full_collateral(self):
        inverse = self.effect([-t for t in reversed(self.word)])
        self.assertEqual(sum(map(len, inverse.values())), 609)
        homes = [(p, o, False) for o, moved in inverse.items() for p in moved]
        self.assertEqual(score(commit(SCRIPT, step(24, [(17, "cycle")], homes)))["credited"], 1)
        self.assertEqual(score(commit(SCRIPT, step(24, [(17, "cycle")],
                                                   [row for row in homes if row[1] != 17])))["credited"], 0)


class ShareTests(unittest.TestCase):
    def test_j32_joining_hand_factors_cannot_hide_them(self):
        scripted = commit(SCRIPT, *(step(50, [(33, "cycle")], [(p, 33, False)]) for p in PIECES[33][:19]))
        for hand in (commit(HAND, step(56), step(104), step(106)),
                     commit("unknown", step(266, [(33, "cycle")], [(PIECES[33][42], 33, False)]))):
            result = score(hand, scripted)
            self.assertEqual((result["hand"], result["credited"], result["verdict"]), (266, 19, "not provable"))

    def test_j33_removable_prepared_factor_still_earns_its_homecoming(self):
        p = commit(SCRIPT, step(56, [(33, "cycle")]))
        h = commit(HAND, *(step(56, [(33, "cycle")], [(i, 33, False)]) for i in PIECES[33][:3]))
        q = commit(SCRIPT, step(56, [(33, "cycle")], [(i, 33, False) for i in PIECES[33][3:6]]))
        self.assertEqual(score(h)["credited"], 0)
        self.assertEqual(score(p, h, q)["credited"], 1)
        self.assertEqual(score(p, h, q)["verdict"], "not provable")

    def test_share_boundary_branches_and_multiple_factor_orbits(self):
        factors = [(p, ("cycle", "frame_pair", "frame_triple", "buffer_end")[p % 4]) for p in range(19)]
        batch = commit(FORKED, step(1, [(0, "cycle"), (34, "cycle")], [(PIECES[0][0], 0, True), (PIECES[34][0], 34, False)]),
                       *(step(8, [factors[p]], [(PIECES[p][0], p, False)]) for p in range(1, 19)))
        hand = commit(HAND, step(1), undone=True, discarded=True)
        result = score(hand, batch)
        self.assertEqual((result["credited_by_origin"], result["verdict"]), ({FORKED: 19}, "holds"))
        self.assertEqual((result["discarded_commits"], result["diagnoses"]), ([1], 1))
        self.assertEqual(result["credited_with_previously_home_pieces"], [[2, 1]])
        self.assertEqual(score(hand, hand, batch)["verdict"], "not provable")
        self.assertEqual(score(hand, batch, solved=False)["verdict"], "not provable")
        self.assertTrue(score(*[hand] * 900)["commit_limit_holds"])
        self.assertFalse(score(*[hand] * 901)["commit_limit_holds"])

    def test_the_share_is_cut_down_and_never_rounded_up_to_the_threshold(self):
        def with_credits(count):
            steps = [step(8, [(33, "cycle")], [(p, 33, False)]) for p in PIECES[33][:count]]
            return score(commit(HAND, step(51)), *(commit(SCRIPT, *steps[i:i + 256]) for i in range(0, count, 256)))
        below, at = with_credits(19 * 51 - 1), with_credits(19 * 51)
        self.assertEqual(f"{float(Fraction(968, 1019) * 100):.2f}", "95.00")  # What rounding would show.
        self.assertEqual((below["credited"], below["percent_cut_down"], below["verdict"]), (968, "94.99", "not provable"))
        self.assertEqual((at["credited"], at["percent_cut_down"], at["verdict"]), (969, "95.00", "holds"))

    def test_k2_03_the_model_and_the_effect_decide_what_earns_a_credit(self):
        home = PIECES[0][0]
        self.assertEqual(score(commit(SCRIPT, step(8, [(0, "cycle")], [(home, 0, False)])))["credited"], 1)
        self.assertEqual(score(commit(SCRIPT, step(8, effect=IDENTITY)))["credited"], 0)
        for message, *forged in (("another orbit", [(33, "cycle")], [(home, 33, False)]),
                                 ("moves nothing", [(0, "cycle")], [(home, 0, False)], IDENTITY),
                                 ("moves nothing", [(0, "cycle")], [], IDENTITY),
                                 ("moves nothing", [], [(home, 0, False)], IDENTITY)):
            with self.subTest(forged=forged), self.assertRaisesRegex(ValueError, message):
                score(commit(SCRIPT, step(8, *forged)))

    def test_record_is_closed_numbered_and_digest_bound(self):
        home = step(8, [(0, "cycle")], [(PIECES[0][0], 0, False)])
        valid = replay(commit(SCRIPT, home))
        bad = [dict(valid, commits=[dict(valid["commits"][0], n=2)]),
               dict(valid, commits=[dict(valid["commits"][0], extra=True)]),
               dict(valid, model=EFFECT), dict(valid, solved=1),
               replay(commit(SCRIPT, home, home)), replay(commit(HAND, *[step(1)] * 257)),
               replay(commit(HAND, step(1, [(0, "unknown")]))),
               replay(commit(HAND, dict(step(1), effect_sha256=""))),
               replay(commit(HAND, step(1), recipe="")), dict(valid, version=1),
               replay(commit([SCRIPT], step(1))), replay(commit(HAND, step(True))), replay(commit(HAND, step(1.0)))]
        for record in bad:
            raw = dump(record)
            with self.assertRaises(ValueError):
                share(raw, replay_sha256=digest(raw))
        with self.assertRaisesRegex(ValueError, "SHA-256"):
            share(dump(valid), replay_sha256=JOURNAL)


if __name__ == "__main__":
    unittest.main()
