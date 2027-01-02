"""The check of the styles' plays (tools/design/check_plays.py): one test for each refusal, each seen to pass once its rule is taken out."""
from __future__ import annotations

import importlib.util
import json
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("check_plays", ROOT / "tools/design/check_plays.py")
check_plays = importlib.util.module_from_spec(SPEC)
sys.dont_write_bytecode = True
SPEC.loader.exec_module(check_plays)

STYLES = Path(check_plays.STYLES_DIR)
COMMIT = {"at": 0, "part": "commit", "point": "in", "move": "control.press", "ms": 60, "for": []}


class CheckPlaysTests(unittest.TestCase):
    def setUp(self) -> None:
        # A copy of only what the check reads, so that a test never writes into the repository.
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        for name in (check_plays.PARTS_FILE, check_plays.SYSTEM_FILE, check_plays.EVENTS_FILE):
            (self.root / name).parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / name, self.root / name)
        for style in check_plays.STYLES:
            target = self.root / STYLES / style
            target.mkdir(parents=True)
            shutil.copytree(ROOT / STYLES / style / "scenes", target / "scenes")
            for name in ("style.json", "moves.json", "plays.json"):
                if (ROOT / STYLES / style / name).is_file():
                    shutil.copyfile(ROOT / STYLES / style / name, target / name)
        # The styles whose two files lie beside their scenes; the others have a style.json.
        self.loose = [s for s in check_plays.STYLES if not (self.root / STYLES / s / "style.json").is_file()]

    def change(self, path: str, how) -> None:
        file = self.root / STYLES / path
        data = json.loads(file.read_text(encoding="utf-8"))
        how(data)
        file.write_text(json.dumps(data), encoding="utf-8")

    def block(self, style: str, name: str, how) -> None:
        """Changes the moves or the plays of a style, wherever it keeps them."""
        if style in self.loose:
            self.change(f"{style}/{name}.json", how)
        else:
            self.change(f"{style}/style.json", lambda d: how(d.setdefault(name, {})))

    def refused(self, rule: str, text: str = "") -> None:
        found = check_plays.check_all(self.root)
        self.assertTrue(any(e.startswith(f"[{rule}]") and text in e for e in found), f"expected [{rule}], got {found}")
        self.assertEqual(check_plays.check_all(self.root, frozenset({rule})), [])

    def full(self, style: str, scene: str, how) -> None:
        self.change(f"{style}/scenes/{scene}.json", lambda d: how(d["full"]))

    def test_the_repository_and_the_copy_are_in_order(self) -> None:
        self.assertEqual(check_plays.check_all(ROOT), [])
        self.assertEqual(check_plays.check_all(self.root), [])

    def test_unknown_names(self) -> None:
        for rule, change in (
            ("unknown_part", {"part": "nonexistent.widget"}),
            ("unknown_point", {"point": "not_a_point"}),
            ("unknown_point", {"part": "rail", "point": "cell.35"}),
            ("unknown_move", {"move": "bounce.wildly"}),
            ("unknown_event", {"for": ["NotAnEvent"]}),
            ("format_version", {"colour": "red"}),
        ):
            with self.subTest(change):
                before = (self.root / STYLES / "plain/scenes/commit.json").read_bytes()
                self.full("plain", "commit", lambda cues: cues[0].update(change))
                self.refused(rule)
                (self.root / STYLES / "plain/scenes/commit.json").write_bytes(before)
        self.block("plain", "plays", lambda d: d.update(BogusEvent="scenes/commit.json"))
        self.refused("unknown_event")

    def test_a_play_ends_by_1400(self) -> None:
        self.full("paper", "commit", lambda cues: cues[-1].update(at=1200, ms=250))
        self.refused("over_1400")

    def test_particles_end_by_900_and_a_passing_light_need_not(self) -> None:
        # The light of the package's own time is in the files; 1,000 and more is no fault of it.
        lights = [c for c in self.cues("graphite-expanded", "commit") if c["move"] == "light.pass"]
        self.assertTrue(any(c["at"] + c["ms"] == 1000 for c in lights), lights)
        self.full("paper-bold", "commit", lambda cues: [c.update(at=450, ms=500) for c in cues if c.get("burst")])
        self.refused("burst_over_900")

    def cues(self, style: str, scene: str) -> list[dict]:
        return json.loads((self.root / STYLES / style / f"scenes/{scene}.json").read_text(encoding="utf-8"))["full"]

    def test_at_most_40_cues(self) -> None:
        self.full("plain", "commit", lambda cues: cues.__setitem__(slice(None), [dict(COMMIT, at=i * 10) for i in range(41)]))
        self.refused("too_many_cues")

    def test_no_word_and_no_number_moves(self) -> None:
        for place in ({"part": "steps.facts", "point": "centre"}, {"part": "el.mount", "point": "title"}):
            with self.subTest(place):
                self.full("graphite", "commit", lambda cues: cues.append(dict(COMMIT, **place)))
                self.refused("moves_word_or_number")
                self.full("graphite", "commit", lambda cues: cues.pop())

    def test_a_counter_turns_in_a_commit_alone_and_by_300(self) -> None:
        turns = {"graphite": (520, 260), "paper": (420, 300), "paper-expanded": (400, 180)}
        for style in check_plays.STYLES:
            found = [(c["at"], c["ms"]) for c in self.cues(style, "commit") if c["part"] == "steps.facts"]
            self.assertEqual(found, [turns[style]] if style in turns else [], style)
        turn = {"part": "steps.facts", "point": "centre", "move": "strip.change"}
        self.full("plain", "back", lambda cues: cues.append(dict(COMMIT, **turn)))
        self.refused("moves_word_or_number")
        self.full("plain", "back", lambda cues: cues.pop())
        self.full("plain", "commit", lambda cues: cues.append(dict(COMMIT, **turn, ms=301)))
        self.refused("counter_over_limit")

    def test_a_reward_ends_by_2400_and_an_orbit_in_full_by_5000(self) -> None:
        self.full("paper", "reward-block", lambda cues: cues.append(dict(COMMIT, at=150, ms=2500)))
        self.refused("reward_over_limit")
        self.full("paper", "reward-block", lambda cues: cues.pop())
        self.full("graphite", "reward-orbit", lambda cues: cues[-1].update(at=4900, ms=220))
        self.refused("reward_over_limit")
        self.full("graphite", "reward-orbit", lambda cues: cues[-1].update(at=0, ms=220))
        self.change("graphite/scenes/reward-orbit.json", lambda d: d["calm"][0].update(ms=2500))
        self.refused("reward_over_limit", "calm")

    def test_the_cores_own_movement_has_no_such_limit(self) -> None:
        back = [c for c in self.cues("paper", "reward-block") if check_plays.is_own_movement(c)]
        self.assertTrue(any(c["ms"] == 2500 for c in back), back)
        self.full("paper", "reward-block", lambda cues: [c.update(ms=5200) for c in cues if c["ms"] == 2500])
        self.refused("reward_over_limit")

    def test_each_step_of_the_end_has_its_own_2400(self) -> None:
        steps = {c.get("step", 1): c["at"] + c["ms"] for c in self.cues("graphite-expanded", "reward-solve")}
        self.assertEqual(steps, {1: 2400, 2: 1600})
        self.full("graphite-expanded", "reward-solve", lambda cues: cues[-1].update(ms=2401))
        self.refused("reward_over_limit")
        self.full("graphite-expanded", "reward-solve", lambda cues: cues[-1].update(ms=1600, step=3))
        self.refused("invalid_addition")
        self.full("graphite-expanded", "reward-solve", lambda cues: cues[-1].update(step=2))
        self.full("graphite", "commit", lambda cues: cues[0].update(step=2))
        self.refused("invalid_addition")

    def test_the_change_of_room_is_no_play(self) -> None:
        self.assertEqual({c["ms"] for c in self.cues("paper-expanded", "stage")}, {1900})
        self.full("paper-expanded", "stage", lambda cues: cues[0].update(ms=1901))
        self.refused("stage_over_limit")
        self.full("paper-expanded", "stage", lambda cues: cues[0].update(ms=1900, move="light.pass"))
        self.refused("stage_is_no_play")
        self.full("paper-expanded", "stage", lambda cues: cues[0].update(move="room.change"))
        self.block("plain", "plays", lambda d: d.update(LockSet="scenes/stage.json"))
        self.refused("stage_is_no_play")

    def test_what_follows_one_after_the_other_fits_its_time(self) -> None:
        self.full("graphite", "commit", lambda cues: [c.update(ms=600) for c in cues if c.get("spread", {}).get("cap")])
        self.refused("does_not_fit")

    def test_every_event_starts_something_somewhere(self) -> None:
        for style in check_plays.STYLES:
            self.block(style, "plays", lambda d: d.pop("GoalNamed", None))
        self.refused("unhandled_event")

    def test_a_missing_scene(self) -> None:
        (self.root / STYLES / "graphite/scenes/back.json").unlink()
        self.refused("missing_file")

    def test_a_preview_runs_no_play(self) -> None:
        self.block("graphite", "plays", lambda d: d.update(PreviewShown="scenes/commit.json"))
        self.refused("preview_runs_play")

    def test_only_what_was_earned_has_a_reward(self) -> None:
        self.block("graphite", "plays", lambda d: d.update(Committed="scenes/reward-orbit.json"))
        self.refused("reward_for_no_reward")

    def test_a_move_has_a_curve_that_the_window_knows(self) -> None:
        for ease in ("mass", [0.2, 1.4, 0.5, 1], [0, 0, 1]):
            with self.subTest(ease):
                self.block("paper", "moves", lambda d: d["part.grow"].update(ease=ease))
                self.refused("invalid_move")
        self.block("paper", "moves", lambda d: d["part.grow"].update(ease="linear", full=5001))
        self.refused("invalid_move")

    def test_a_style_has_its_moves_and_plays_in_one_place(self) -> None:
        (self.root / STYLES / "plain/plays.json").write_text("{}", encoding="utf-8")
        self.refused("two_places")


if __name__ == "__main__":
    unittest.main()
