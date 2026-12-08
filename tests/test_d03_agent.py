"""ADR-D03's solve test: the solver agents' messages and the reading of their replies (renderer/shell/d03_agent.py).

The messages give no key, chord or binding by way of example: the keys an agent knows come from its brief. Their formats
and limits are the driver's own. Standard library only.
"""
import json
import re
import sys
import tempfile
import unittest
from pathlib import Path

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "renderer" / "shell"))

import d03_agent  # noqa: E402
import solve_test  # noqa: E402

UNIT = "novice/lv3-residual"
BRIEF = {"format": solve_test.BRIEF_FORMAT, "profile": "novice", "unit": UNIT, "task": "Read a number.", "cards": [],
         "terms": []}
# A chord written as an example: a modifier joined to a key, or a quoted key name.
CHORD = re.compile(r"\b(Ctrl|Shift|Alt)\s*\+|\"(F\d+|Space|Enter|Escape|Tab|Backspace|Delete|Home|End|PageUp|PageDown|"
                   r"Up|Down|Left|Right|Comma|Period|Slash|Minus|Equal|[A-Z0-9])\"")
NAMED = re.compile(r"\b(F\d+|Space|Enter|Escape|Tab|Backspace|Delete|End|PageUp|PageDown|Comma|Period|Slash|Minus|"
                   r"Equal)\b")


def messages() -> list[str]:
    return [d03_agent.first(BRIEF), d03_agent.after(UNIT, 1, 3, ['{"step": 0}']), d03_agent.after(UNIT, 2, 3, []),
            d03_agent.again("a reason")]


def script(attempt=1, **extra):
    return {"format": solve_test.SCRIPT_FORMAT, "unit": UNIT, "attempt": attempt,
            "steps": [{"wait_ms": 100, "dump": True}, {"wait_ms": 100}], **extra}


class NoExamples(unittest.TestCase):
    """Gate 3 of the re-run: the agents' messages hold no concrete chord example (the last run's "Ctrl+Shift+P")."""

    def test_no_message_writes_a_chord(self):
        for text in messages():
            self.assertIsNone(CHORD.search(text), CHORD.search(text) and CHORD.search(text).group(0))

    def test_key_names_appear_only_in_the_grammar(self):
        for text in messages():
            rest = text.replace(d03_agent.KEY_NAMES, "")
            self.assertIsNone(NAMED.search(rest), NAMED.search(rest) and NAMED.search(rest).group(0))

    def test_a_real_brief_is_the_only_source_of_keys(self):
        fixture = next(row for row in solve_test.load_json(solve_test.LEARN / "fixtures.json")["fixtures"]
                       if row["id"] == "lv3-residual")
        brief = solve_test.brief("novice", fixture)
        self.assertTrue(brief["cards"] and all("keys" in card for card in brief["cards"]))
        text = d03_agent.first(brief).replace(json.dumps(brief, ensure_ascii=False, separators=(",", ":")), "")
        self.assertIsNone(CHORD.search(text))
        self.assertIsNone(NAMED.search(text.replace(d03_agent.KEY_NAMES, "")))


class Formats(unittest.TestCase):
    """The messages name the driver's formats and caps, and the player's key names."""

    def test_formats_and_caps_are_the_drivers(self):
        first, after_1, after_2 = messages()[:3]
        self.assertIn(solve_test.SCRIPT_FORMAT, first)
        self.assertIn(f"1 to {solve_test.CAPS['steps']} steps", first)
        self.assertIn(f"at most {solve_test.CAPS['dumps']} screen records", first)
        self.assertIn(d03_agent.REPLY_FORMAT, after_1)
        self.assertIn(solve_test.SCRIPT_FORMAT, after_1)
        self.assertNotIn('"script"', after_2)
        self.assertEqual(solve_test.CAPS["attempts"], 2)

    def test_step_kinds_are_the_drivers(self):
        text = d03_agent.first(BRIEF)
        for kind in solve_test.STEP_KINDS:
            self.assertIn(f'"{kind}"', text)

    def test_key_names_cover_the_list(self):
        for name in ("A", "Z", "0", "9", "F1", "F12", "Space", "Equal"):
            self.assertIn(name, d03_agent.KEYS)
        self.assertNotIn("KeyJ", d03_agent.KEYS)

    def test_after_names_the_records(self):
        text = d03_agent.after(UNIT, 1, 5, ['{"a": 1}', '{"a": 2}'])
        self.assertIn("(2 of the 5 your script asked for)", text)
        self.assertIn('{"a": 1}\n{"a": 2}', text)
        self.assertIn("No screen records came back from it (not run).", d03_agent.after(UNIT, 2, 3, [], "not run"))


class Split(unittest.TestCase):
    """A reply becomes the files the run takes, or is refused with its reason and nothing written."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.out = Path(self.tmp.name)

    def tearDown(self):
        self.tmp.cleanup()

    def test_the_first_reply_is_attempt_1s_script(self):
        written = d03_agent.split("Here it is:\n```json\n" + json.dumps(script()) + "\n```", UNIT, 0, self.out)
        doc, _ = solve_test.load_script(written["script"], UNIT)
        self.assertEqual(doc["attempt"], 1)

    def test_a_reply_after_attempt_1_gives_an_answer_findings_and_attempt_2(self):
        reply = {"format": d03_agent.REPLY_FORMAT, "unit": UNIT, "attempt": 1, "answer": 6480,
                 "findings": ["A sentence."], "friction": [{"step": 2, "wanted": "x", "tried": "y", "answer": "z"}],
                 "script": script(2)}
        written = d03_agent.split(json.dumps(reply), UNIT, 1, self.out)
        self.assertEqual(solve_test.load_script(written["script"], UNIT)[0]["attempt"], 2)
        # F-1: the findings and friction travel in the answer file, which the VM answers with; no other file.
        self.assertEqual(sorted(written), ["answer", "script"])
        self.assertEqual(json.loads(written["answer"].read_text(encoding="utf-8")),
                         {"format": solve_test.ANSWER_FORMAT, "unit": UNIT, "attempt": 1, "answer": 6480,
                          "findings": ["A sentence."], "friction": [{"step": 2, "wanted": "x", "tried": "y", "answer": "z"}]})
        self.assertEqual(sorted(p.name for p in self.out.iterdir()), ["answer-1.json", "script-2.json"])

    def test_a_reply_with_no_answer_still_carries_its_findings(self):
        reply = {"format": d03_agent.REPLY_FORMAT, "unit": UNIT, "attempt": 2, "findings": ["A sentence."]}
        written = d03_agent.split(json.dumps(reply), UNIT, 2, self.out)
        self.assertEqual(json.loads(written["answer"].read_text(encoding="utf-8")),
                         {"format": solve_test.ANSWER_FORMAT, "unit": UNIT, "attempt": 2, "answer": None,
                          "findings": ["A sentence."], "friction": []})

    def test_refusals(self):
        reply = {"format": d03_agent.REPLY_FORMAT, "unit": UNIT, "attempt": 2}
        cases = [
            ("no object", "no JSON here", 0),
            ("answer in a script", json.dumps(script(answer=1)), 0),
            ("findings in a script", json.dumps(script(findings=["x"])), 0),
            ("wrong attempt", json.dumps(script(2)), 0),
            ("unknown key", json.dumps({**script(), "steps": [{"chord": "Ctrl+KeyJ"}]}), 0),
            ("lower-case modifier", json.dumps({**script(), "steps": [{"chord": "ctrl+A"}]}), 0),
            ("too many dumps", json.dumps({**script(), "steps": [{"wait_ms": 1, "dump": True}] * 13}), 0),
            ("script after attempt 2", json.dumps({**reply, "script": script(2)}), 2),
            ("other unit", json.dumps({**reply, "unit": "novice/lv5-buffer"}), 2),
            ("other attempt", json.dumps({**reply, "attempt": 1}), 2),
            ("answer true", json.dumps({**reply, "answer": True}), 2),
            ("findings not sentences", json.dumps({**reply, "findings": [{"a": 1}]}), 2),
            # R-M2: steps that are not a list are refused, never a TypeError.
            ("steps a number", json.dumps({**script(), "steps": 5}), 0),
            ("steps an object", json.dumps({**script(), "steps": {"chord": "A"}}), 0),
            ("attempt 2's steps a number", json.dumps({**reply, "attempt": 1, "script": {**script(2), "steps": 5}}), 1),
            # R-m1: a reply after attempt 1 whose script is refused writes neither its answer nor its findings.
            ("bad script after an answer", json.dumps({**reply, "attempt": 1, "answer": 1,
                                                       "script": {**script(2), "steps": [{"chord": "ctrl+A"}]}}), 1),
        ]
        folder = self.out / "unit"  # R-m1: a refused reply leaves no folder, not even an empty one
        for name, text, after_attempt in cases:
            with self.subTest(name):
                with self.assertRaises(d03_agent.Refused):
                    d03_agent.split(text, UNIT, after_attempt, folder)
                self.assertFalse(folder.exists())
        self.assertEqual(list(self.out.iterdir()), [])

    def test_an_attempt_outside_0_to_2_is_a_callers_error(self):
        # R-m3: main prints a refusal-style line and exits 2, not a traceback.
        reply = self.out / "reply.json"
        reply.write_text(json.dumps(script()), encoding="utf-8")
        import contextlib
        import io
        said = io.StringIO()
        with contextlib.redirect_stdout(said):
            code = d03_agent.main(["split", "--unit", UNIT, "--after", "3", "--reply", str(reply),
                                   "--out", str(self.out / "unit")])
        self.assertEqual(code, 2)
        self.assertTrue(said.getvalue().startswith("refused: "), said.getvalue())
        self.assertFalse((self.out / "unit").exists())

    def test_the_findings_rule_invites_no_class_that_cannot_be_planted(self):
        # Fable's gate-6 minor: a key whose meaning changes without the key map saying so cannot be planted, so the
        # message must not invite it; it would only breed false alarms.
        text = d03_agent.after(UNIT, 1, 2, [], "played")
        self.assertNotIn("a key whose meaning changes", text)
        self.assertIn("text too long for its place", text)
        # Re-check minor 1: the plantable kind is back, in the brief's own terms.
        self.assertIn("a key that does not do what your brief says it does", text)

    def test_review_a16_the_rules_teach_the_pointer_step_the_driver_takes(self):
        # The outside review's A-16: a unit's script takes the player's pointer step, so the agent's rules say how one
        # is written, and a script that uses it passes the agent's check as it passes the driver's.
        text = d03_agent.first(BRIEF)
        for words in ('"pointer": the mouse, one act a step: "move", "press" or "release"', '{"pointer": "move", "at": [x, y]}',
                      '"in": "local"', '{"pointer": "move", "to": "Code"}', '{"pointer": "press"}', '{"pointer": "release"}'):
            self.assertIn(words, text)
        drag = [{"pointer": "move", "at": [0.5, 0.5]}, {"pointer": "press"}, {"pointer": "move", "at": [0.2, 0.3], "in": "local"},
                {"pointer": "move", "to": "Code"}, {"pointer": "release", "dump": True}]
        written = d03_agent.split(json.dumps({**script(), "steps": drag}), UNIT, 0, self.out / "drag")
        doc, _ = solve_test.load_script(written["script"], UNIT)
        self.assertEqual([step["pointer"] for step in doc["steps"]], ["move", "press", "move", "move", "release"])
        for name, steps in (("a place on a press", [{"pointer": "press", "at": [0.5, 0.5]}]),
                            ("two places", [{"pointer": "move", "at": [0.5, 0.5], "to": "Code"}]),
                            ("no place", [{"pointer": "move"}]), ("outside the view", [{"pointer": "move", "at": [1.5, 0.5]}]),
                            ("another act", [{"pointer": "wheel"}])):
            with self.subTest(name), self.assertRaises(d03_agent.Refused):
                d03_agent.split(json.dumps({**script(), "steps": steps}), UNIT, 0, self.out / "refused")

    def test_f_3_the_click_rule_says_what_matches_and_where_its_outcome_shows(self):
        # F-3: the outcome of a click shows in the next record's "since", not in a record of its own; and what a click
        # can match is named exactly: buttons, tabs and orbit rail cells, not the strip's cells.
        text = d03_agent.first(BRIEF)
        self.assertNotIn("a cell's name", text)
        self.assertNotIn("the next record says so", text)
        self.assertIn("a button's text, a tab's title or an orbit rail cell's name", text)
        self.assertIn('"since"', text)
        self.assertIn("not found", text)

    def test_n1_an_agents_own_words_are_never_refused_for_a_reserved_word(self):
        # N1 (Fable, re-check of 47394699): a plain usability finding ("a defect in the strip") got the whole reply
        # refused twice, without the word named, and the attempt lost its answer and findings. An agent cannot leak
        # what it does not know: its answer, findings, friction and note are not checked for reserved words.
        reply = {"format": d03_agent.REPLY_FORMAT, "unit": UNIT, "attempt": 2, "answer": "plant",
                 "findings": ["a defect in the strip: its word is cut"], "note": "the plant icon is odd",
                 "friction": [{"step": 1, "wanted": "a clean read", "tried": "Fable-like guess", "answer": "x"}]}
        written = d03_agent.split(json.dumps(reply), UNIT, 2, self.out)
        doc = json.loads(written["answer"].read_text(encoding="utf-8"))
        self.assertEqual((doc["answer"], doc["findings"], doc["note"]),
                         ("plant", ["a defect in the strip: its word is cut"], "the plant icon is odd"))

    def test_again_quotes_the_reason(self):
        self.assertIn("step 3: no key is named", d03_agent.again("step 3: no key is named 'X'"))


if __name__ == "__main__":
    unittest.main()
