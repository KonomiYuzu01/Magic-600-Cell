"""Read-only H-08 table checks. No engine, input-device or timing evidence.

Run directly, including without -B: importing the builder creates no bytecode.
Every negative case alters an in-memory copy; no temporary directories or files.
"""
import sys
sys.dont_write_bytecode = True

from collections import Counter
from contextlib import redirect_stderr, redirect_stdout
from copy import deepcopy
import io
import json
from pathlib import Path
import re
import unittest
from unittest.mock import patch

import build_command_table as builder

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
FIXTURE = ROOT / "docs/architecture/1.0/language/closure/fixtures/jumbling-rows-example.json"
ADR_D01_SOURCE = "ADR-D01 (owner, 22 Nov 2026)"


class CommandTableTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.sources = builder.decision_sources()
        cls.join = builder.load(HERE / "command-join.json")
        cls.aliases = builder.load(HERE / "command-aliases.json")
        cls.fixture = builder.load(FIXTURE)
        # H2's historical fixture predates H15's explicit argument schemas.
        # Adapt only this in-memory copy; never refresh the shared fixture.
        cls.fixture["add"][0]["arguments"] = {"revision": "RevisionRef", "token": "UserActionToken"}
        cls.fixture["amend"][0]["set"]["arguments"] = deepcopy(builder.ARGUMENTS["macro.add"])
        cls.draft = builder.build_table(draft_without_jumbling=True)
        cls.delta = builder.load(HERE / "command-rows-jumbling.json")
        cls.language = builder.load(HERE / "command-rows-language.json")
        cls.design = builder.load(HERE / "command-rows-design.json")
        cls.commit = builder.load(HERE / "command-rows-commit.json")
        # LP5's research panel rows, the fifth delta (owner, 23 November 2026, item 3.1).
        cls.research = builder.load(HERE / "command-rows-research.json")
        cls.lp4 = builder.load(HERE / "command-rows-lp4.json")
        # ADR-D02's word commit (finding D02-01; ADR-D01.12, revision 6).
        cls.d02 = builder.load(HERE / "command-rows-d02.json")
        # K2's settings of sound and of the small marks (SM-01, SM-12; owner, 25 December 2026).
        cls.own = builder.load(HERE / "command-rows-28a.json")
        # K2's words on the record of a solve (SM-03; owner, 25 December 2026).
        cls.record = builder.load(HERE / "command-rows-28b.json")
        # K2's record of a solve as a file (SM-03, SM-11; owner, 25 December 2026).
        cls.record_file = builder.load(HERE / "command-rows-28c.json")
        # The round of the ADR changes, the last delta (owner, 31 December 2026).
        cls.round = builder.load(HERE / "command-rows-round.json")
        cls.table = builder.build_table(
            delta=[cls.delta, cls.language, cls.design, cls.commit, cls.research, cls.lp4, cls.d02, cls.own, cls.record,
                   cls.record_file, cls.round])
        cls.by_id = {r["id"]: r for r in cls.table["commands"]}

    def build(self, **overrides):
        inputs = dict(join=self.join, aliases=self.aliases, sources=self.sources, draft_without_jumbling=True)
        inputs.update(overrides)
        return builder.build_table(**inputs)

    def altered_row(self, name, **changes):
        rows = deepcopy(builder.rows)
        next(r for r in rows if r["id"] == name).update(changes)
        return rows

    def test_stored_table_matches_mode_and_lf(self):
        stored = (HERE / "command-table.json").read_bytes()
        self.assertEqual(stored, builder.encoded(self.table))
        self.assertTrue(self.table["final"])
        self.assertNotIn(b"\r", stored)
        self.assertFalse(self.draft["final"])
        self.assertNotIn("example.jumble.row", self.by_id)
        self.assertFalse(any(r["id"].startswith("jumble.") for r in self.draft["commands"]))

    def test_census_and_coverage_per_decision(self):
        self.assertEqual(len(self.sources), 556)
        self.assertEqual(Counter(s["disposition"] for s in self.sources.values()),
                         {"keep": 52, "redesign": 486, "delete": 12, "automate": 6})
        user = [s for s in self.sources.values() if s["user_entry"] and s["disposition"] in {"keep", "redesign"}]
        self.assertEqual(len(user), 377)
        self.assertEqual(sum(bool(s["legacy_ids"]) for s in user), 268)
        self.assertEqual(sum(not s["legacy_ids"] for s in user), 109)
        self.assertEqual(len({x for s in user for x in s["legacy_ids"]}), 270)
        self.assertEqual({d["decision"] for d in self.join["decisions"]}, self.sources.keys())

    def test_removed_mapped_split_is_not_covered_by_its_siblings(self):
        join = deepcopy(self.join)
        join["decisions"] = [d for d in join["decisions"] if d["decision"] != "U4-069/3"]
        self.assertTrue(any(d["decision"] == "U4-069/1" for d in join["decisions"]))
        with self.assertRaisesRegex(builder.TableError, "missing decisions.*U4-069/3"):
            self.build(join=join)

    def test_removed_command_and_duplicate_decision_refused(self):
        with self.assertRaisesRegex(builder.TableError, "mapped command"):
            self.build(base_rows=[r for r in builder.rows if r["id"] != "macro.add"])
        join = deepcopy(self.join)
        join["decisions"].append(deepcopy(join["decisions"][0]))
        with self.assertRaisesRegex(builder.TableError, "duplicate or unknown decision"):
            self.build(join=join)

    def test_signed_sources_cannot_be_reclassified(self):
        join = deepcopy(self.join)
        join["decisions"][0]["disposition"] = "delete"
        with self.assertRaisesRegex(builder.TableError, "differs from signed source"):
            self.build(join=join)

    def test_automate_and_delete_get_no_command_even_with_shared_ids(self):
        decisions = {d["decision"]: d for d in self.join["decisions"]}
        for d in decisions.values():
            if d["disposition"] in {"delete", "automate"}:
                self.assertEqual(d["commands"], [])
                self.assertEqual(d["outcome"], "none")
                self.assertTrue(d["reason"])
        self.assertIn("macro.library.check", decisions["U6-031/2"]["commands"])
        self.assertEqual(decisions["U3-085"]["commands"], [])
        self.assertNotIn("macro.library.check", decisions["U6-031/1"]["commands"])
        self.assertEqual(decisions["U6-037/2"]["commands"], [])
        join = deepcopy(self.join)
        entry = next(d for d in join["decisions"] if d["decision"] == "U3-085")
        entry.update(commands=["macro.library.check"], outcome="mapped")
        with self.assertRaisesRegex(builder.TableError, "automate gets no command"):
            self.build(join=join)

    def test_many_to_many_dispositions_are_aggregated(self):
        self.assertEqual(self.by_id["session.undo"]["disposition"], ["keep", "redesign"])
        for row in self.table["commands"]:
            expected = sorted({d["disposition"] for d in self.join["decisions"] if row["id"] in d["commands"]})
            self.assertEqual(row["disposition"], expected, row["id"])

    def test_alias_digest_and_coverage_are_checked_independently(self):
        aliases = deepcopy(self.aliases)
        aliases["rows"][0]["cases"][0]["reason"] += " changed"
        with self.assertRaisesRegex(builder.TableError, "digest mismatch"):
            self.build(aliases=aliases)
        aliases = deepcopy(self.aliases)
        aliases["rows"].pop()
        aliases["content_digest"] = builder.digest({k: v for k, v in aliases.items() if k != "content_digest"})
        with self.assertRaisesRegex(builder.TableError, "missing legacy aliases"):
            self.build(aliases=aliases)

    def test_aliases_preserve_unresolved_banks_and_deleted_planner(self):
        cases = {c["legacy_id"].removeprefix("NativeWorkbench.KeyAction:"): c for row in self.aliases["rows"] for c in row["cases"]}
        for name in ("bank", "bank-A", "bank-Functions", "cycles-refresh", "suggest"):
            self.assertIsNone(cases[name]["target"])
            self.assertTrue(cases[name]["reason"])
        self.assertEqual(cases["functions-toggle"]["target"]["command"], "command.find")
        self.assertEqual(cases["frame-toggle"]["target"]["command"], "display.frame.toggle")
        self.assertEqual(cases["detail-toggle"]["target"]["command"], "display.adaptive.toggle")
        undo = cases["undo"]["target"]
        self.assertEqual(undo["command"], "session.undo")
        self.assertNotIn("dispatch_by_action_class", undo)
        self.assertEqual(set(undo["invoke_requires"]), {"hint", "token"})
        self.assertIn("token", undo["invoke_requires"])
        self.assertFalse(any(r.startswith("token:") for r in undo["requires"]))

    def test_every_alias_requires_each_mandatory_argument(self):
        # Remove one binding at a time, including literals and fresh guards.
        # Validate the final schemas so delta-amended consumers are covered.
        builder.validate_aliases(self.aliases, self.sources, self.by_id)
        for group_index, group in enumerate(self.aliases["rows"]):
            for case_index, case in enumerate(group["cases"]):
                target = case["target"]
                if target is None:
                    continue
                for argument, kind in self.by_id[target["command"]]["arguments"].items():
                    if kind.endswith("?"):
                        continue
                    with self.subTest(alias=case["legacy_id"], argument=argument):
                        aliases = deepcopy(self.aliases)
                        changed = aliases["rows"][group_index]["cases"][case_index]["target"]
                        changed["arguments"].pop(argument, None)
                        changed.get("invoke_requires", {}).pop(argument, None)
                        changed["requires"] = [r for r in changed["requires"] if r.partition(":")[0] != argument]
                        aliases["content_digest"] = builder.digest({k: v for k, v in aliases.items() if k != "content_digest"})
                        with self.assertRaisesRegex(builder.TableError, "missing required alias arguments|fresh hint and token"):
                            builder.validate_aliases(aliases, self.sources, self.by_id)

    def test_review_alias_binds_snapshot_fields_and_chunk_limit(self):
        review = next(c["target"] for g in self.aliases["rows"] for c in g["cases"] if c["legacy_id"] == "review")
        self.assertEqual(review["command"], "operation.check")
        self.assertEqual({r.partition(":")[0] for r in review["requires"]}, {"draft", "fields", "max_chunk"})
        self.assertEqual(set(review["invoke_requires"]), {"snapshot"})
        self.assertIn("kernel.snapshot.open(current)", review["invoke_requires"]["snapshot"])
        self.assertIn("LI.11", review["invoke_requires"]["snapshot"])
        # S1-03's original alias must fail even after its digest is refreshed.
        aliases = deepcopy(self.aliases)
        target = next(c["target"] for g in aliases["rows"] for c in g["cases"] if c["legacy_id"] == "review")
        target.pop("invoke_requires")
        target["requires"] = [r for r in target["requires"] if r.startswith("draft:")]
        aliases["content_digest"] = builder.digest({k: v for k, v in aliases.items() if k != "content_digest"})
        with self.assertRaisesRegex(builder.TableError, "missing required alias arguments.*fields.*max_chunk.*snapshot"):
            self.build(aliases=aliases, delta=self.delta, draft_without_jumbling=False)

    def test_filter_alias_uses_submitted_filter_preview(self):
        target = next(c["target"] for g in self.aliases["rows"] for c in g["cases"] if c["legacy_id"] == "filter-apply")
        self.assertEqual(target["command"], "filter.apply")
        self.assertEqual(target["arguments"], {})
        self.assertEqual(target["requires"], [])
        self.assertEqual(set(target["invoke_requires"]), {"preview"})
        requirement = target["invoke_requires"]["preview"]
        for phrase in ("FilterPreviewRef", "KN0.9", "no presentation", "no pending word preview"):
            self.assertIn(phrase, requirement)
        # LI.41 specifies equal outcomes before/after a relevant dependency change.
        # Here we check identical dispatch/arguments and gates, not engine outcomes.
        direct = {"row": "filter.apply", "arguments": {"preview": "submitted-filter-f"}}
        aliased = {"row": target["command"], "arguments": {**target["arguments"], "preview": "submitted-filter-f"}}
        self.assertEqual(aliased, direct)
        self.assertEqual(self.by_id[aliased["row"]]["gates"], ["fresh_filter_preview"])

    def test_missing_delta_requires_explicit_draft(self):
        with self.assertRaisesRegex(builder.TableError, "missing jumbling delta"):
            self.build(draft_without_jumbling=False)
        with self.assertRaisesRegex(builder.TableError, "cannot include a delta"):
            self.build(delta=self.fixture)

    def test_fixture_delta_and_inputs_are_immutable(self):
        before = deepcopy((builder.rows, self.join, self.aliases, self.fixture))
        result = self.build(delta=self.fixture, draft_without_jumbling=False)
        commands = {r["id"]: r for r in result["commands"]}
        self.assertTrue(result["final"])
        self.assertEqual(commands["macro.add"]["note"], "test fixture amendment")
        self.assertEqual(commands["example.jumble.row"]["lane"], "commit")
        self.assertEqual(commands["example.jumble.row"]["arguments"]["token"], "UserActionToken")
        self.assertEqual((builder.rows, self.join, self.aliases, self.fixture), before)
        delta = deepcopy(self.fixture)
        delta["amend"][0]["expect"]["disposition"] = ["redesign"]
        self.assertTrue(self.build(delta=delta, draft_without_jumbling=False)["final"])

    def test_h2_refusals(self):
        cases = []
        delta = deepcopy(self.fixture)
        delta["add"][0]["id"] = "macro.add"
        cases.append(("add existing id", delta))
        delta = deepcopy(self.fixture)
        delta["add"].append(deepcopy(delta["add"][0]))
        cases.append(("add existing id", delta))
        delta = deepcopy(self.fixture)
        delta["amend"][0]["id"] = "missing.command"
        cases.append(("amend missing id", delta))
        delta = deepcopy(self.fixture)
        delta["amend"][0]["expect"]["kind"] = "commit"
        cases.append(("incompatible amendment", delta))
        delta = deepcopy(self.fixture)
        delta["amend"].append(deepcopy(delta["amend"][0]))
        cases.append(("field amended twice", delta))
        for field, value in (("lane", "busy"), ("kind", "execute"), ("preview", "optional"),
                             ("undo", "conditional"), ("gates", ["not_busy"]), ("contexts", ["modal"])):
            delta = deepcopy(self.fixture)
            delta["add"][0][field] = value
            cases.append((f"invalid {field}", delta))
        delta = deepcopy(self.fixture)
        del delta["add"][0]["source"]
        cases.append(("missing required H2 fields", delta))
        delta = deepcopy(self.fixture)
        delta["format"] = "unknown"
        cases.append(("invalid delta format", delta))
        # A later file may amend a field again when it says which value it changes; with another value it is refused.
        delta = deepcopy(self.fixture)
        again = deepcopy(delta["amend"][0])
        again["expect"] = {key: deepcopy(value) for key, value in delta["amend"][0]["set"].items()}
        delta["amend"].append(again)
        self.assertTrue(self.build(delta=delta, draft_without_jumbling=False)["final"])
        delta = deepcopy(delta)
        delta["amend"][1]["expect"]["note"] = "another note"
        cases.append(("incompatible amendment", delta))
        for message, delta in cases:
            with self.subTest(message=message), self.assertRaisesRegex(builder.TableError, message):
                self.build(delta=delta, draft_without_jumbling=False)

    def test_repeat_allowlist_and_duplicate_ids(self):
        for name in ("macro.add", "operation.preview", "object.inspect", "display.frame.toggle", "twist.apply"):
            with self.subTest(name=name), self.assertRaisesRegex(builder.TableError, "forbidden repeat"):
                self.build(base_rows=self.altered_row(name, repeat=True))
        with self.assertRaisesRegex(builder.TableError, "duplicate command id"):
            self.build(base_rows=builder.rows + [builder.rows[0]])
        with self.assertRaisesRegex(builder.TableError, "invalid inventory"):
            self.build(base_rows=self.altered_row("macro.add", inventory=["T-999"]))

    def test_other_row_and_join_failures(self):
        for name, changes, message in (
                ("session.timer.start", {"undo": "journal"}, "timer must be"),
                ("twist.apply", {"gates": []}, "preserve ONE.78"),
                ("operation.execute", {"preview": "none"}, "preview and fresh_preview disagree"),
                ("session.undo", {"arguments": {"action": "ActionNumber"}}, "user action token"),
                ("macro.add", {"repeat": "false"}, "must be booleans")):
            with self.subTest(name=name), self.assertRaisesRegex(builder.TableError, message):
                self.build(base_rows=self.altered_row(name, **changes))
        join = deepcopy(self.join)
        next(d for d in join["decisions"] if d["outcome"] == "none")["reason"] = ""
        with self.assertRaisesRegex(builder.TableError, "none needs a reason"):
            self.build(join=join)

    def test_binding_routing(self):
        self.build(bindings=[{"routing": "text", "command": None}, {"routing": "capture", "command": None},
                             {"routing": "list", "command": "object.inspect"},
                             {"routing": "list", "command": "list.row.copy"},
                             {"routing": "list", "command": "list.move", "repeat": True},
                             {"routing": "global", "command": "operation.execute"}])
        for binding in ({"routing": "text", "command": "session.undo"},
                        {"routing": "capture", "command": "twist.apply"},
                        {"routing": "list", "command": "macro.add"},
                        {"routing": "global", "command": "macro.add", "repeat": True}):
            with self.subTest(binding=binding), self.assertRaises(builder.TableError):
                self.build(bindings=[binding])

    def test_xm2_slot_map_write_surface(self):
        for name in ("camera.rotate", "camera.zoom", "filter.apply", "twist.apply", "object.inspect", "work.surface.show"):
            self.assertEqual(self.by_id[name]["slot_map"], "preserve", name)
        direct = [r["id"] for r in self.table["commands"] if r["slot_map"] == "rebind"]
        self.assertEqual(direct, ["grip.rebind"])
        for name in ("session.undo", "session.redo"):
            self.assertEqual(self.by_id[name]["slot_map"], "by_target")
        with self.assertRaisesRegex(builder.TableError, "only grip.rebind"):
            self.build(base_rows=self.altered_row("camera.rotate", slot_map="rebind"))
        with self.assertRaisesRegex(builder.TableError, "only session undo/redo"):
            self.build(base_rows=self.altered_row("camera.rotate", slot_map="by_target"))

    def test_xm3_named_undo_contract(self):
        self.assertEqual(self.table["undo_dispatch"]["stale"], "KN5:stale.undo_superseded")
        for name in ("session.undo", "session.redo"):
            self.assertEqual(self.by_id[name]["arguments"], {"hint": "ActionHint", "token": "UserActionToken"})
            with self.assertRaisesRegex(builder.TableError, "ActionHint"):
                self.build(base_rows=self.altered_row(name, action_guard="any_action"))
        self.assertIn("release_confirmation", self.table["undo_dispatch"]["protection"])

    def test_xm4_admission_surface_and_held_keys(self):
        self.assertNotIn("not_busy", self.table["vocabularies"]["gates"])
        for name in ("session.undo", "session.redo", "twist.apply", "operation.execute"):
            self.assertEqual(self.by_id[name]["lane"], "commit")
            self.assertFalse(self.by_id[name]["repeat"])
        self.assertEqual(self.by_id["session.undo"]["gates"], [])
        self.assertEqual(self.by_id["operation.preview"]["lane"], "exclusive")
        with self.assertRaisesRegex(builder.TableError, "commit lane"):
            self.build(base_rows=self.altered_row("session.undo", lane="exclusive"))
        with self.assertRaisesRegex(builder.TableError, "ungated"):
            self.build(base_rows=self.altered_row("session.undo", gates=["confirm"]))

    def test_xm5_resolved_rotation_and_distinct_destinations(self):
        live, draft = self.by_id["twist.apply"], self.by_id["operation.phase.append_twist"]
        for key in ("cap", "rotation"):
            self.assertEqual(live["arguments"][key], draft["arguments"][key])
        self.assertEqual(live["arguments"]["rotation"], "ExactRotationRef")
        self.assertEqual(live["undo"], "journal")
        self.assertEqual(draft["undo"], "workspace")
        self.assertEqual(draft["gates"], [])
        self.assertEqual(live["preview"], "none")  # ONE.78; owner, 6 November 2026, decision 10.
        with self.assertRaisesRegex(builder.TableError, "draft twist"):
            self.build(base_rows=self.altered_row(draft["id"], gates=["protection"]))

    def test_c7_timer_and_structure(self):
        for name in ("session.timer.start", "session.timer.stop"):
            self.assertEqual(self.by_id[name]["kind"], "workspace")
            self.assertEqual(self.by_id[name]["undo"], "none")
        self.assertNotIn("bank.select", self.by_id)
        self.assertNotIn("bank.functions.toggle", self.by_id)
        for name in ("structure.find", "structure.compare", "structure.layer", "view.cell_views", "camera.center", "set.save"):
            self.assertIn("redesign", self.by_id[name]["disposition"])

    def test_shared_undo_entries_and_order_target_binding(self):
        self.assertEqual(self.table["undo_dispatch"], {
            "entry": {"undo": "session.undo", "redo": "session.redo"}, "classes": ["journal", "workspace"],
            "guard": "action_hint", "stale": "KN5:stale.undo_superseded",
            "protection": "original_permission_path_including_release_confirmation",
            "layout": {"entry": {"undo": "layout.undo", "redo": "layout.redo"}, "classes": ["layout"]},
            "desk": {"entry": {"undo": "desk.undo", "redo": "desk.redo"}, "classes": ["workspace"]}})
        for old in ("workspace.undo", "workspace.redo"):
            self.assertNotIn(old, self.by_id)
            row = deepcopy(self.by_id["session.undo"])
            row["id"], row["slot_map"] = old, "preserve"
            with self.assertRaisesRegex(builder.TableError, "duplicate purpose"):
                self.build(base_rows=builder.rows + [row])
        self.assertIn("U5-036", {d["decision"] for d in self.by_id["session.undo"]["decisions"]})
        for name in ("session.undo", "session.redo"):
            for changes in ({"arguments": {"action": "ActionNumber", "token": "UserActionToken"}},
                            {"slot_map": "preserve"}, {"gates": ["confirm"]}):
                with self.subTest(name=name, changes=changes), self.assertRaisesRegex(builder.TableError, "ActionHint"):
                    self.build(base_rows=self.altered_row(name, **changes))
        # Row-level binding evidence only; the engine must prove the stale refusal.
        hint = {"order": 42, "target": 41}
        request = {"row": "session.undo", "arguments": {"hint": hint, "token": "synthetic-token"}}
        for changed in ({"order": 43, "target": 41}, {"order": 42, "target": 40}):
            other = deepcopy(request)
            other["arguments"]["hint"] = changed
            self.assertNotEqual(builder.digest(request), builder.digest(other))

    def test_alias_identity_and_shared_undo_guards(self):
        self.assertEqual(self.aliases["version"], "en4-2026-11-05.3")
        payload = {k: v for k, v in self.aliases.items() if k != "content_digest"}
        self.assertEqual(builder.digest(payload), self.aliases["content_digest"])
        for group in self.aliases["rows"]:
            for case in group["cases"]:
                target = case["target"]
                if target and target["command"] in {"session.undo", "session.redo"}:
                    self.assertEqual(set(target["invoke_requires"]), {"hint", "token"})
                    self.assertEqual(target["arguments"], {})
                    self.assertNotIn("dispatch_by_action_class", target)
        aliases = deepcopy(self.aliases)
        target = next(c["target"] for g in aliases["rows"] for c in g["cases"] if c["legacy_id"] == "draft-undo")
        target["invoke_requires"]["action"] = target["invoke_requires"].pop("hint")
        aliases["content_digest"] = builder.digest({k: v for k, v in aliases.items() if k != "content_digest"})
        with self.assertRaisesRegex(builder.TableError, "fresh hint and token"):
            self.build(aliases=aliases)

    def test_preview_conflict_is_a_verdict_and_filter_has_own_gate(self):
        self.assertNotIn("protection", self.by_id["operation.preview"]["gates"])
        self.assertIn("protection", self.by_id["operation.execute"]["gates"])
        self.assertEqual(self.by_id["filter.apply"]["gates"], ["fresh_filter_preview"])
        self.assertEqual(self.by_id["filter.apply"]["preview"], "filter")
        for name, changes, message in (
                ("operation.preview", {"gates": ["protection"]}, "protection is a verdict"),
                ("operation.execute", {"gates": ["fresh_preview"]}, "protection gate required"),
                ("filter.apply", {"preview": "none"}, "fresh_filter_preview disagree"),
                ("filter.apply", {"gates": []}, "fresh_filter_preview disagree"),
                ("filter.apply", {"preview": "required", "gates": ["fresh_preview"]}, "requires filter freshness"),
                ("macro.add", {"preview": "filter", "gates": ["fresh_filter_preview"]}, "only filter.apply")):
            with self.subTest(name=name, changes=changes), self.assertRaisesRegex(builder.TableError, message):
                self.build(base_rows=self.altered_row(name, **changes))
        delta = deepcopy(self.delta)
        next(a for a in delta["amend"] if a["id"] == "operation.preview")["set"]["gates"] = ["protection"]
        with self.assertRaisesRegex(builder.TableError, "protection is a verdict"):
            self.build(delta=delta, draft_without_jumbling=False)

    def test_lane_targets_cover_every_view_and_latest_wins_row(self):
        for row in self.table["commands"]:
            if row["lane"] in {"view", "latest_wins"}:
                target = row["lane_target"]
                self.assertEqual(len(target), 1)
                self.assertTrue(set(target) <= {"arg", "view", "control"})
                if "arg" in target:
                    self.assertEqual(row["arguments"][target["arg"]], "ViewId")
        for name in ("operation.phase.select", "view.preview.scrub", "keyboard.toggle", "display.frame.toggle", "display.adaptive.toggle"):
            self.assertEqual(self.by_id[name]["lane_target"], {"control": name})
        self.assertEqual(self.by_id["camera.rotate"]["lane_target"], {"arg": "view"})
        self.assertEqual(self.by_id["camera.zoom"]["lane_target"], {"arg": "view"})
        for target in (None, {}, {"unknown": "V"}, {"view": "V", "control": "C"},
                       {"view": ""}, {"control": 2}, {"arg": "missing"}, {"arg": "rotation"}):
            with self.subTest(target=target), self.assertRaisesRegex(builder.TableError, "lane_target"):
                self.build(base_rows=self.altered_row("camera.rotate", lane_target=target))
        # All three declared forms work; same session/target can be shared across rows.
        self.build(base_rows=self.altered_row("camera.rotate", lane_target={"view": "V"}))
        delta = deepcopy(self.delta)
        next(r for r in delta["add"] if r["id"] == "jumble.release.check").pop("lane_target")
        with self.assertRaisesRegex(builder.TableError, "lane_target"):
            self.build(delta=delta, draft_without_jumbling=False)

    def test_jumbling_schemas_and_distinct_named_cap_bindings(self):
        for row in self.delta["add"]:
            self.assertEqual(self.by_id[row["id"]]["arguments"], row["arguments"])
            self.assertTrue(row["arguments"])
        for amendment in self.delta["amend"]:
            self.assertEqual(self.by_id[amendment["id"]]["arguments"], amendment["set"]["arguments"])
        self.assertEqual(self.by_id["operation.check"]["arguments"]["unit"], "PieceSet?")
        self.assertEqual(self.by_id["operation.check"]["arguments"]["cap"], "CapId?")
        self.assertEqual(self.by_id["jumble.twist.menu"]["arguments"]["letter"], "PinnedMenuLetter")
        self.assertEqual(self.by_id["jumble.twist.append"]["arguments"]["letter"], "PinnedMenuLetter")
        self.assertIn("CorrectionId", self.by_id["jumble.corrections.check"]["arguments"]["corrections"])
        for collection in ("add", "amend"):
            for empty in (False, True):
                delta = deepcopy(self.delta)
                row = delta[collection][0] if collection == "add" else delta[collection][0]["set"]
                if empty:
                    row["arguments"] = {}
                else:
                    row.pop("arguments")
                with self.subTest(collection=collection, empty=empty), self.assertRaisesRegex(builder.TableError, "argument schema|required H2 fields"):
                    self.build(delta=delta, draft_without_jumbling=False)
        arguments = {"snapshot": "S7", "cap": 0, "max_chunk": 32}
        other = dict(arguments, cap=1)
        self.assertEqual(set(arguments), set(self.by_id["jumble.straddlers"]["arguments"]))
        self.assertNotEqual(builder.digest(arguments), builder.digest(other))
        self.assertNotEqual(builder.digest({"row": "jumble.straddlers", "arguments": arguments}),
                            builder.digest({"row": "jumble.straddlers", "arguments": other}))

    def test_each_delta_row_rejects_each_missing_or_optional_required_argument(self):
        required = builder.DELTA_REQUIRED_ARGUMENTS
        deltas = (self.delta, self.language, self.design, self.commit, self.lp4, self.d02, self.own, self.record,
                  self.record_file, self.round)
        self.assertEqual(set(required), {r["id"] for part in deltas for group in ("add", "amend") for r in part[group]})
        for position, part in enumerate(deltas):
            for group in ("add", "amend"):
                for index, row in enumerate(part[group]):
                    self.assertLessEqual(required[row["id"]], self.by_id[row["id"]]["arguments"].keys())
                    for argument in sorted(required[row["id"]]):
                        for mutation in ("missing", "optional"):
                            with self.subTest(row=row["id"], argument=argument, mutation=mutation):
                                delta = deepcopy(part)
                                changed = delta[group][index]
                                schema = (changed if group == "add" else changed["set"])["arguments"]
                                if mutation == "optional":
                                    schema[argument] += "?"
                                    message = "required arguments cannot be optional"
                                else:
                                    # Single-argument rows also exercise a nonempty mutant;
                                    # an unrelated optional field cannot replace their input.
                                    if len(schema) == 1:
                                        schema["control"] = "Nat?"
                                    del schema[argument]
                                    message = "missing required arguments|token-only"
                                self.assertTrue(schema)
                                with self.assertRaisesRegex(builder.TableError, message):
                                    self.build(delta=[*deltas[:position], delta], draft_without_jumbling=False)
        delta = deepcopy(self.fixture)
        delta["add"][0]["arguments"] = {"token": "UserActionToken"}
        with self.assertRaisesRegex(builder.TableError, "token-only"):
            self.build(delta=delta, draft_without_jumbling=False)

    def test_language_rows_match_the_answers_of_6_november(self):
        expected = {
            "view.open": ("view", "view", "none", False, {"view": "ViewId", "source": "ViewSourceRef"}),
            "view.close": ("view", "view", "none", False, {"view": "ViewId"}),
            "recording.start": ("workspace", "none", "none", False, {"name": "Text"}),
            "recording.stop": ("workspace", "none", "none", False, {"recording": "RecordingRef"}),
            "recording.play": ("workspace", "program", "none", True, {"recording": "RecordingRef", "from": "Nat?"}),
            "recording.convert": ("workspace", "none", "workspace", False,
                                  {"recording": "RecordingRef", "target": "draft | source"}),
        }
        # The seventh addition, LP3's record write, has its own test below.
        self.assertEqual({r["id"] for r in self.language["add"]}, set(expected) | {"workspace.set"})
        for name, (kind, lane, undo, job, arguments) in expected.items():
            row = self.by_id[name]
            with self.subTest(row=name):
                self.assertEqual((row["kind"], row["lane"], row["undo"], row["job"], row["arguments"]),
                                 (kind, lane, undo, job, arguments))
                self.assertEqual(row["gates"], [])
                self.assertEqual(row["preview"], "none")
        for name in ("view.open", "view.close"):
            self.assertEqual(self.by_id[name]["lane_target"], {"arg": "view"})
        counts = Counter(r["kind"] for r in self.table["commands"])
        # 175 commands at the LP3 freeze, plus ADR-D01's 14 workspace and 4 view rows (owner, 22 November 2026,
        # item 3) and its commit rows (item 4), which also make work.layout.set and work.layout.reset workspace rows,
        # plus LP5's 11 research panel rows of command-rows-research.json (owner, 23 November 2026, item 3.1): six
        # queries, three file rows and two workspace rows; then LP4's six document rows in command-rows-lp4.json
        # (ADR-D01.84): two app, three file and one query row; then ADR-D02's commit row, jumble.word.commit, in
        # command-rows-d02.json, and there too the setup slot's query and workspace row (ADR-D01.68); then the two
        # workspace rows of the program's own settings in command-rows-28a.json, the one of the words on a record in
        # command-rows-28b.json, and the file row of the record in command-rows-28c.json; then the 20 rows of
        # command-rows-round.json, 16 workspace, three commit and one query row.
        self.assertEqual(len(self.table["commands"]), 242)
        self.assertEqual((counts["workspace"], counts["view"], counts["commit"]), (105, 47, 23))
        self.assertEqual((counts["query"], counts["file"], counts["app"]), (47, 13, 7))
        for name in ("twist.apply", "jumble.twist.menu"):
            row = self.by_id[name]
            self.assertEqual(row["preview"], "none")
            self.assertIn("decision 10", row["note"])
            self.assertNotIn("pending owner confirmation", row["note"])
            self.assertNotIn("owner alternative", row["note"])
        mutant = deepcopy(self.language)
        del next(r for r in mutant["add"] if r["id"] == "view.open")["lane_target"]
        with self.assertRaisesRegex(builder.TableError, "lane_target"):
            self.build(delta=[self.delta, mutant], draft_without_jumbling=False)

    def test_lp3_record_write_and_workspace_undo_reading(self):
        # CM.17: M6's record write joins in the form c600-command's draft row has (Table::with_drafts).
        row = self.by_id["workspace.set"]
        self.assertEqual((row["kind"], row["lane"], row["undo"], row["preview"], row["gates"], row["contexts"],
                          row["repeat"], row["job"], row["key_0_4"]),
                         ("workspace", "none", "workspace", "none", [], ["any"], False, False, None))
        self.assertEqual(row["arguments"], {"record": "Text", "payload": "Json", "provenance": "ProvenanceBlock"})
        self.assertNotIn("action_guard", row)
        self.assertIn("OPEN", row["note"])
        # LB7.2: saving a named workspace object is undoable; CM.17 names why the other eight are not.
        for name in ("worksheet.save", "macro.save", "set.save", "filter.save", "structure.layer"):
            self.assertEqual(self.by_id[name]["undo"], "workspace", name)
        # U1-057: a save under a name that holds a saved set replaces it only when asked
        # (KN5:input.saved_set_exists, chapter 13 section 9).
        self.assertEqual(self.by_id["set.save"]["arguments"],
                         {"members": "CanonicalObjectRefs", "kind": "identity|position", "name": "Text",
                          "replace": "Bool?"})
        # Owner, 24 December 2026: a new session names its puzzle, Standard (jumble-off) or Jumbling (jumble-on).
        self.assertEqual(self.by_id["session.new"]["arguments"],
                         {"session": "SessionRef", "puzzle": "jumble-off|jumble-on?", "token": "UserActionToken"})
        # ADR-D01's rows have their own tests below: the layout history, not session.undo, holds them.
        none = {r["id"] for r in self.table["commands"]
                if r["kind"] == "workspace" and r["undo"] == "none" and r["source"] != ADR_D01_SOURCE}
        # Among them LP5's research workspace rows of command-rows-research.json: a run's record is a fact of what ran,
        # which no undo removes (LB5.7). The last 21 are of command-rows-round.json: the names of lines, goals, marked
        # stretches, the plan, the box of documents and claims stand in no history of steps, no undo or redo opens or closes
        # a lock, and a change of the arrangement is taken back by bringing back the stored one.
        self.assertEqual(none, {"session.timer.start", "session.timer.stop", "operation.preview.cancel", "grip.select",
                                "input.destination.set", "recording.start", "recording.stop", "recording.play",
                                "research.check.run", "research.run.reproduce", "solve.record.note",
                                "session.branch.name", "session.branch.take", "session.branch.drop",
                                "solve.goal.begin", "solve.goal.name", "solve.goal.end", "solve.plan.set",
                                "recording.stretch.set", "file.box.set", "protection.layer.save",
                                "protection.layer.switch", "protection.layer.remove",
                                "research.claim.make", "research.claim.edit",
                                "protection.orbit.set", "protection.orbit.unlock", "protection.position.protect",
                                "protection.position.release", "protection.policy.set",
                                "work.layout.set", "work.layout.reset"})

    def test_adr_d01_view_and_workspace_rows_are_data_only(self):
        # Owner, 22 November 2026, item 3: ordinary edits after the LP3 freeze, data only, no gate and no commit row.
        workspace = {"theme.select", "theme.tune", "token.override.set", "token.override.reset",
                     "density.preset.set", "type.scale.set", "motion.preset.set", "motion.reduced.set",
                     "panel.mount", "panel.unmount", "radial.edit", "palette.pin", "palette.alias", "explore.set"}
        view = {"view.preview.open", "view.pin", "view.compare.wipe", "history.dock.mode"}
        added = {r["id"] for r in self.design["add"]}
        self.assertEqual(added, workspace | view)
        self.assertEqual(self.design["amend"], [])
        self.assertEqual({r["id"] for r in self.table["commands"] if r["source"] == ADR_D01_SOURCE},
                         added | {r["id"] for r in self.commit["add"]})
        for name in sorted(added):
            row = self.by_id[name]
            with self.subTest(row=name):
                self.assertEqual(row["source"], ADR_D01_SOURCE)
                self.assertNotEqual(row["kind"], "commit")
                self.assertEqual(row["kind"], "workspace" if name in workspace else "view")
                # Item 4: a design-profile change is a layout-history step (ADR-D01.14); explore.set is no step.
                undo = "layout" if name in workspace - {"explore.set"} else "none"
                self.assertEqual((row["lane"], row["undo"], row["preview"], row["gates"], row["job"], row["repeat"]),
                                 ("none" if name in workspace else "view", undo, "none", [], False, False))
                self.assertNotIn("UserActionToken", row["arguments"].values())
                # CT-ONE-09 in c600-command's tests: no row takes a type that names a table.
                self.assertFalse([t for t in row["arguments"].values() if "table" in t.lower()])
                self.assertNotIn("action_guard", row)
                self.assertEqual(row["slot_map"], "preserve")
                self.assertTrue(row["arguments"])
                self.assertIn("ADR-D01.", row["note"])
        for name in ("view.preview.open", "view.pin", "view.compare.wipe"):
            self.assertEqual(self.by_id[name]["lane_target"], {"arg": "view"})
        self.assertEqual(self.by_id["history.dock.mode"]["lane_target"], {"control": "history.dock.mode"})
        # No duplicate purpose: a stored layout is applied by work.layout.set, and the layout history and the desk
        # history have two undo entries of their own each, beside session undo/redo.
        for kept in ("work.layout.set", "view.open", "view.preview.scrub", "keymap.edit"):
            self.assertNotEqual(self.by_id[kept]["source"], ADR_D01_SOURCE)
        self.assertFalse({"arrangement.apply", "view.back", "view.forward"} & self.by_id.keys())
        self.assertEqual({r["id"] for r in self.table["commands"] if r["id"].endswith((".undo", ".redo"))},
                         builder.UNDO_ROWS | builder.LAYOUT_UNDO_ROWS | builder.DESK_UNDO_ROWS)
        # The research delta, command-rows-research.json, comes after the commit delta (item 3.1), then LP4's
        # command-rows-lp4.json, ADR-D02's command-rows-d02.json, K2's command-rows-28a.json, command-rows-28b.json and
        # command-rows-28c.json, and the round's command-rows-round.json.
        self.assertEqual(builder.DELTA_FILES[2:],
                         ("command-rows-design.json", "command-rows-commit.json", "command-rows-research.json",
                          "command-rows-lp4.json", "command-rows-d02.json", "command-rows-28a.json",
                          "command-rows-28b.json", "command-rows-28c.json", "command-rows-round.json"))
        mutant = deepcopy(self.design)
        next(r for r in mutant["add"] if r["id"] == "explore.set")["kind"] = "commit"
        with self.assertRaisesRegex(builder.TableError, "commit requires commit lane"):
            self.build(delta=[self.delta, self.language, mutant, self.commit], draft_without_jumbling=False)

    def test_adr_d01_layout_history_rows(self):
        # Owner, 22 November 2026, item 4; ADR-D01.14: the layout history has its own undo and redo rows, and the
        # design-profile and keymap rows are its steps; session undo/redo never reach them. The two layout rows were steps
        # of it too until the round of the ADR changes (31 December 2026).
        for name in sorted(builder.LAYOUT_UNDO_ROWS):
            row = self.by_id[name]
            with self.subTest(row=name):
                self.assertEqual((row["kind"], row["lane"], row["undo"], row["preview"], row["gates"], row["job"]),
                                 ("commit", "commit", "layout", "none", [], False))
                self.assertEqual(row["arguments"], {"hint": "ActionHint", "token": "UserActionToken"})
                self.assertEqual((row["action_guard"], row["slot_map"], row["source"]),
                                 ("action_hint", "preserve", ADR_D01_SOURCE))
                self.assertIn("ADR-D01.14", row["note"])
        moved = {"keymap.edit", "keymap.defaults", "keymap.save", "keymap.name", "file.keymap.apply",
                 "work.layout.set", "work.layout.reset"}
        self.assertEqual({a["id"] for a in self.commit["amend"]}, moved)
        design = {r["id"] for r in self.design["add"] if r["kind"] == "workspace"} - {"explore.set"}
        layout = {r["id"] for r in self.table["commands"] if r["undo"] == "layout"}
        arrangement = {"work.layout.set", "work.layout.reset"}
        self.assertEqual(layout, builder.LAYOUT_UNDO_ROWS | (moved - arrangement) | design
                         | {r["id"] for r in self.own["add"]})
        for name in sorted(layout - builder.LAYOUT_UNDO_ROWS):
            self.assertEqual(self.by_id[name]["kind"], "workspace", name)
        for name in ("work.layout.set", "work.layout.reset"):
            row = self.by_id[name]
            self.assertEqual((row["kind"], row["lane"], row["lane_target"]), ("workspace", "none", None), name)
            self.assertIn("ADR-D01.38", row["note"])
        self.assertEqual(self.by_id["work.layout.set"]["arguments"], {"layout": "LayoutRef"})
        self.assertEqual(self.by_id["work.layout.reset"]["arguments"], {"layout": "LayoutRef?"})
        # The disclosure toggle stays a move-history step: it is the keyboard's teaching aid, not a layout.
        self.assertEqual(self.by_id["keyboard.disclosure.set"]["undo"], "workspace")
        for name, changes, message in (
                ("layout.undo", {"slot_map": "by_target"}, "only session undo/redo"),
                ("layout.redo", {"undo": "journal"}, "layout undo/redo"),
                ("layout.undo", {"action_guard": None}, "layout undo/redo")):
            mutant = deepcopy(self.commit)
            changed = next(r for r in mutant["add"] if r["id"] == name)
            changed.update(changes)
            if changed.get("action_guard", "") is None:
                del changed["action_guard"]
            with self.subTest(row=name, changes=changes), self.assertRaisesRegex(builder.TableError, message):
                self.build(delta=[self.delta, self.language, self.design, mutant], draft_without_jumbling=False)
        mutant = deepcopy(self.design)
        next(r for r in mutant["add"] if r["id"] == "theme.select").update(
            kind="view", lane="view", lane_target={"control": "theme.select"})
        with self.assertRaisesRegex(builder.TableError, "layout-history step"):
            self.build(delta=[self.delta, self.language, mutant, self.commit], draft_without_jumbling=False)

    def test_adr_d01_partial_undo_row(self):
        # Owner, 22 November 2026, item 4; ADR-D01.15: a partial undo inside an entry is its own recorded action, a
        # live journal commit naming the entry and the move, with the protection recheck and no preview.
        row = self.by_id[builder.PARTIAL_UNDO_ROW]
        self.assertEqual((row["kind"], row["lane"], row["undo"], row["preview"], row["gates"], row["job"]),
                         ("commit", "commit", "journal", "none", ["protection"], False))
        self.assertEqual(row["arguments"], builder.PARTIAL_UNDO_ARGUMENTS)
        self.assertEqual((row["slot_map"], row["source"], row["key_0_4"]), ("preserve", ADR_D01_SOURCE, None))
        self.assertNotIn("action_guard", row)
        self.assertIn("ADR-D01.15", row["note"])
        self.assertNotIn(builder.PARTIAL_UNDO_ROW, self.table["undo_dispatch"]["entry"].values())
        for changes, message in (
                ({"preview": "required", "gates": ["fresh_preview", "protection"]}, "partial undo"),
                ({"gates": []}, "partial undo"),
                ({"undo": "workspace"}, "partial undo"),
                ({"action_guard": "action_hint"}, "partial undo"),
                ({"arguments": {"entry": "ActionNumber", "token": "UserActionToken"}}, "required arguments")):
            mutant = deepcopy(self.commit)
            next(r for r in mutant["add"] if r["id"] == builder.PARTIAL_UNDO_ROW).update(changes)
            with self.subTest(changes=changes), self.assertRaisesRegex(builder.TableError, message):
                self.build(delta=[self.delta, self.language, self.design, mutant], draft_without_jumbling=False)

    def test_adr_d01_one_key_row(self):
        # Owner, 22 November 2026, item 4; ADR-D01.12: one press prepares, rechecks and commits the solver's own macro,
        # a record draft, as a live journal commit with the protection recheck and no default key.
        row = self.by_id[builder.ONE_KEY_ROW]
        self.assertEqual((row["kind"], row["lane"], row["undo"], row["preview"], row["gates"], row["job"]),
                         ("commit", "commit", "journal", "none", ["protection"], False))
        self.assertEqual(row["arguments"], builder.ONE_KEY_ARGUMENTS)
        self.assertEqual((row["slot_map"], row["source"], row["key_0_4"]), ("preserve", ADR_D01_SOURCE, None))
        self.assertNotIn("action_guard", row)
        self.assertIn("ADR-D01.12", row["note"])
        for changes, message in (
                ({"preview": "required", "gates": ["fresh_preview", "protection"]}, "one-key"),
                ({"gates": []}, "one-key"),
                ({"arguments": {"draft": "ResolvedDraftRef|WordRef", "token": "UserActionToken"}}, "one-key"),
                ({"key_0_4": "Ctrl+K"}, "one-key"),
                ({"action_guard": "action_hint"}, "one-key"),
                ({"arguments": {"draft": "ResolvedDraftRef"}}, "required arguments")):
            mutant = deepcopy(self.commit)
            next(r for r in mutant["add"] if r["id"] == builder.ONE_KEY_ROW).update(changes)
            with self.subTest(changes=changes), self.assertRaisesRegex(builder.TableError, message):
                self.build(delta=[self.delta, self.language, self.design, mutant], draft_without_jumbling=False)

    def test_adr_d01_rollback_row(self):
        # Owner, 22 November 2026, item 4; ADR-D01.15 and the integrator's ruling of 22 November 2026: one gesture of
        # ordinary undo or redo steps of the move history to a target action, from LI.9's ActionHint, with the gesture
        # and step i of k that only the layer fills, as an ungated journal commit with the by_target slot map.
        row = self.by_id[builder.ROLLBACK_ROW]
        self.assertEqual((row["kind"], row["lane"], row["undo"], row["preview"], row["gates"], row["job"]),
                         ("commit", "commit", "journal", "none", [], False))
        self.assertEqual(row["arguments"], builder.ROLLBACK_ARGUMENTS)
        self.assertEqual((row["action_guard"], row["slot_map"], row["source"], row["key_0_4"]),
                         ("action_hint", "by_target", ADR_D01_SOURCE, None))
        self.assertIn("ADR-D01.15", row["note"])
        for changes, message in (
                ({"gates": ["protection"]}, "multi-step rollback"),
                ({"arguments": {"hint": "ActionHint", "token": "UserActionToken"}}, "multi-step rollback"),
                ({"key_0_4": "Ctrl+Shift+Z"}, "multi-step rollback"),
                ({"slot_map": "preserve"}, "multi-step rollback"),
                ({"arguments": {"hint": "ActionHint?", "gesture": "Text?", "step": "Nat?", "of": "Nat?",
                                "token": "UserActionToken"}},
                 "required arguments")):
            mutant = deepcopy(self.commit)
            next(r for r in mutant["add"] if r["id"] == builder.ROLLBACK_ROW).update(changes)
            with self.subTest(changes=changes), self.assertRaisesRegex(builder.TableError, message):
                self.build(delta=[self.delta, self.language, self.design, mutant], draft_without_jumbling=False)
        mutant = deepcopy(self.commit)
        next(r for r in mutant["add"] if r["id"] == builder.ONE_KEY_ROW)["slot_map"] = "by_target"
        with self.assertRaisesRegex(builder.TableError, "restores a target's recorded map"):
            self.build(delta=[self.delta, self.language, self.design, mutant], draft_without_jumbling=False)

    def test_a_field_amended_in_two_deltas_is_refused(self):
        again = deepcopy(next(r for r in self.language["amend"] if r["id"] == "twist.apply"))
        again["expect"] = {"note": self.by_id["twist.apply"]["note"]}
        third = {"format": builder.DELTA_FORMAT, "add": [], "amend": [again]}
        with self.assertRaisesRegex(builder.TableError, "field amended twice"):
            self.build(delta=[self.delta, self.language, third], draft_without_jumbling=False)

    def test_delta_token_only_schema_rejects_optional_extras(self):
        delta = deepcopy(self.fixture)
        delta["add"][0]["arguments"] = {
            "token": "UserActionToken", "revision": "RevisionRef?", "cap": "CapId?"}
        with self.assertRaisesRegex(builder.TableError, "token-only"):
            self.build(delta=delta, draft_without_jumbling=False)

    def test_jumble_on_rejects_optional_revision(self):
        delta = deepcopy(self.delta)
        arguments = next(row for row in delta["add"] if row["id"] == "jumble.on")["arguments"]
        self.assertEqual(arguments["revision"], "RevisionRef")
        arguments["revision"] += "?"
        with self.assertRaisesRegex(builder.TableError, r"jumble\.on: .*required arguments cannot be optional.*revision"):
            self.build(delta=delta, draft_without_jumbling=False)

    def test_one_scrub_row_for_retained_and_jumbling_previews(self):
        self.assertNotIn("jumble.preview.scrub", self.by_id)
        scrub = self.by_id["view.preview.scrub"]
        self.assertEqual(scrub["arguments"], {"preview": "PreviewId", "prefix": "WordPosition", "revision": "RevisionRef"})
        self.assertTrue(scrub["job"])
        self.assertTrue(scrub["repeat"])
        self.assertIn("jumbling", scrub["note"])
        self.assertEqual({r["id"] for r in self.table["commands"] if r["repeat"]}, builder.REPEAT)
        delta = deepcopy(self.delta)
        duplicate = deepcopy(scrub)
        duplicate.update(id="jumble.preview.scrub", repeat=False)
        delta["add"].append(duplicate)
        with self.assertRaisesRegex(builder.TableError, "duplicate purpose"):
            self.build(delta=delta, draft_without_jumbling=False)

    def test_services_are_registered_separately(self):
        services = self.table["services"]
        self.assertEqual({s["id"] for s in services}, {
            "kernel.snapshot.open", "kernel.snapshot.close", "kernel.stream.next", "kernel.value.retain", "kernel.value.release",
            "kernel.outcome", "kernel.job_result", "kernel.undo_hint", "language.publish_view"})
        self.assertEqual(len(services), 9)
        self.assertFalse({s["id"] for s in services} & self.by_id.keys())
        self.assertIn("jumble.observe", self.by_id)
        for service in services:
            self.assertEqual(set(service), {"id", "kind", "caller", "lane", "clauses", "note"})
        for change, message in (({"id": "operation.check"}, "collision"), ({"alias": "open"}, "requires only"),
                                ({"undo": "none"}, "requires only"), ({"availability": True}, "requires only"),
                                ({"key": "K"}, "requires only"), ({"caller": "any"}, "invalid service"),
                                ({"kind": "command"}, "invalid service"), ({"clauses": []}, "needs clauses")):
            changed = deepcopy(services)
            changed[0].update(change)
            with self.subTest(change=change), self.assertRaisesRegex(builder.TableError, message):
                self.build(services=changed)
        with self.assertRaisesRegex(builder.TableError, "collision"):
            self.build(services=services + [services[0]])

    def test_bridge_reads_are_typed_by_puzzle_and_level(self):
        reads = self.table["reads"]
        rows = reads["rows"]
        self.assertEqual(Counter(r["puzzle"] for r in rows), {"Full": 10, "jumbling": 19, "both": 1})
        scopes = {}
        for row in rows:
            self.assertEqual(tuple(row), builder.READ_FIELDS)
            scopes.setdefault(row["id"], set()).add((row["puzzle"], row["level"]))
        # Owner item 7 (20 November 2026) as KN2.4 reads: one name each, one entry per puzzle and level.
        for name in ("replay", "protection"):
            self.assertEqual(scopes[name], {("Full", "labels"), ("jumbling", "poses")})
        self.assertEqual(scopes["journal"], {("both", "none")})
        self.assertTrue(all(r["level"] == "labels" for r in rows if r["puzzle"] == "Full"))
        self.assertEqual({r["id"] for r in rows if r["puzzle"] == "jumbling" and r["level"] == "labels"},
                         {"nu", "correction_set_check", "correction_lookup", "sticker_test", "label_checkpoint"})
        self.assertEqual({r["id"] for r in rows if r["puzzle"] == "jumbling" and r["fields"] == "all"},
                         {"sticker_test", "retained_checkpoint", "label_checkpoint"})
        self.assertEqual({r["id"] for r in rows if r["puzzle"] != "jumbling" and r["fields"] == "subset"}, {"effect"})
        self.assertFalse(scopes.keys() & {s["id"] for s in self.table["services"]})
        self.assertEqual(scopes.keys() & self.by_id.keys(), {"structure.compare", "filter.preview", "structure.layer"})
        codes = reads["codes"]
        used = {codes["unserved"], *codes["every"], *codes["Full"], *codes["jumbling"], *codes["both"]}
        used.update(code for row in rows for code in row["codes"])
        chapter = (ROOT / "docs/architecture/1.0/language/architecture/13-errors.md").read_text(encoding="utf-8")
        registry = chapter.split("\n## 5. ", 1)[1].split("\n## 6. ", 1)[0]
        self.assertLessEqual(used, set(re.findall(r"^\| `([^`]+)` \|", registry, re.M)))
        for change, message in (({"id": "kernel.outcome"}, "collision with a service"), ({"id": "Positions"}, "invalid read id"),
                                ({"level": "poses"}, "invalid read puzzle or level"),
                                ({"puzzle": "both"}, "invalid read puzzle or level"),
                                ({"argument": ""}, "argument must be"), ({"answer": ""}, "answer, tariff and note"),
                                ({"fields": "some"}, "fields must be"), ({"clauses": []}, "needs clauses"),
                                ({"codes": ["KN2:input.named_object_invalid"] * 2}, "invalid read code"),
                                ({"codes": ["kn2:named_object_invalid"]}, "invalid read code"),
                                ({"codes": ["LG2:type.mismatch"]}, "shared read code is listed again"),
                                ({"codes": ["KN5:input.retained_tool_needs_jumble_off"]}, "shared read code is listed again"),
                                ({"tier": 1}, "requires only")):
            changed = deepcopy(reads)
            changed["rows"][0].update(change)
            with self.subTest(change=change), self.assertRaisesRegex(builder.TableError, message):
                self.build(reads=changed)
        repeated = deepcopy(reads)
        repeated["rows"].append(deepcopy(rows[0]))
        both = deepcopy(reads)
        both["rows"].append({**deepcopy(rows[0]), "id": "journal"})
        extra = {**deepcopy(reads), "rows_by_level": {}}
        missing = deepcopy(reads)
        del missing["codes"]["both"]
        shared = deepcopy(reads)
        shared["codes"]["every"].append("type.mismatch")
        text = deepcopy(reads)
        text["codes"]["Full"] = "KN5:input.retained_tool_needs_jumble_off"
        empty = {**deepcopy(reads), "rows": []}
        for changed, message in ((repeated, "repeated for Full"), (both, "for both puzzles"), (extra, "require only"),
                                 (missing, "one list per puzzle"), (text, "one list per puzzle"),
                                 (shared, "invalid shared read code"), (empty, "nonempty row list")):
            with self.subTest(message=message), self.assertRaisesRegex(builder.TableError, message):
                self.build(reads=changed)

    def test_kernel_rows_follow_the_freeze_packets_amendment(self):
        # H-08's amendment (the syntax and IR freeze, packet section 1.6): a kernel_rows list beside the reads, with
        # exactly appendix A's rows in the amendment's row form.
        packet = (HERE / "language-ir-freeze-packet.md").read_text(encoding="utf-8")
        appendix = packet.split("\n## Appendix A.", 1)[1].split("```json\n", 1)[1].split("\n```", 1)[0]
        rows = self.table["kernel_rows"]
        self.assertEqual(rows, json.loads(appendix))
        self.assertEqual(list(self.table)[-2:], ["kernel_rows", "not_commands"])
        self.assertEqual([r["id"] for r in rows],
                         ["snapshot", "project", "digest", "compare", "derive", "import", "reachability", "check", "resolve"])
        for row in rows:
            self.assertEqual(set(row) - {"extra_arguments"}, set(builder.KERNEL_ROW_FIELDS), row["id"])
        self.assertEqual({r["id"]: r["grant"] for r in rows if r["grant"] != "read"}, {"derive": "derive", "resolve": "resolve"})
        self.assertEqual({r["id"] for r in rows if set(r["puzzles"]) == {"jumbling"}}, {"import", "resolve"})
        # The IR's level and goal tables (c600_ir::Level::name, Goal::name).
        ir = (ROOT / "rust/c600-ir/src/lib.rs").read_text(encoding="utf-8")
        levels = set(re.findall(r'Level::[A-Za-z]+ => "([a-z_]+)"', ir))
        goals = set(re.findall(r'Goal::[A-Za-z]+ => "([a-z_]+)"', ir))
        self.assertEqual(set(builder.KERNEL_LEVELS["jumbling"]), levels)
        self.assertEqual(set(builder.KERNEL_GOALS["jumbling"]), goals)
        self.assertNotIn("sticker_class", next(r for r in rows if r["id"] == "project")["puzzles"]["jumbling"])
        # Every code a row lists or every row shares is chapter 13's.
        chapter = (ROOT / "docs/architecture/1.0/language/architecture/13-errors.md").read_text(encoding="utf-8")
        registry = set(re.findall(r"^\| `([^`]+)` \|", chapter.split("\n## 5. ", 1)[1].split("\n## 6. ", 1)[0], re.M))
        self.assertLessEqual({c for r in rows for c in r["codes"]} | set(builder.KERNEL_SHARED_CODES), registry)
        # No ID collides with a command, a service or a read.
        taken = set(self.by_id) | {s["id"] for s in self.table["services"]} | {r["id"] for r in self.table["reads"]["rows"]}
        self.assertFalse(taken & {r["id"] for r in rows})
        for change, message in (({"tier": 1}, "requires only"), ({"id": "Snapshot"}, "invalid kernel row id"),
                                ({"id": "kernel.outcome"}, "invalid kernel row id"),
                                ({"id": "replay"}, "collision with a read"),
                                ({"grant": "derive"}, "grant must be"), ({"grant": "write"}, "grant must be"),
                                ({"index": "cap"}, "index must be"),
                                ({"puzzles": {"Full": [], "both": []}}, "puzzles must map"),
                                ({"index": "level"}, "does not hold these level values"),
                                ({"index": "goal", "puzzles": {"Full": ["exact_pose"], "jumbling": ["exact_pose"]}},
                                 "does not hold these goal values"),
                                ({"puzzles": {"Full": ["labels"], "jumbling": []}}, "takes no values"),
                                ({"arguments": {"Full": ["Word"]}}, "per-puzzle arguments"),
                                ({"arguments": [""]}, "arguments must be"),
                                ({"extra_arguments": {"low_height": ["Nat"]}}, "extra arguments"),
                                ({"answer": ""}, "needs an answer"),
                                ({"tariff": {"Full": "0"}}, "tariff must price"),
                                ({"bound": {"Full": 1, "jumbling": 0}}, "bound must give"),
                                ({"codes": ["KN5:input.retained_tool_needs_jumble_off"] * 2}, "invalid kernel row code"),
                                ({"codes": ["LG3:capability.not_granted"]}, "shared kernel row refusal"),
                                ({"clauses": []}, "needs clauses"), ({"note": None}, "note must be text")):
            changed = deepcopy(rows)
            changed[0].update(change)
            with self.subTest(change=change), self.assertRaisesRegex(builder.TableError, message):
                self.build(kernel_rows=changed)
        # Row by row: derive and resolve keep their own grants, a level row lists only levels its puzzle holds, and
        # extra arguments name an index value the row lists.
        for index, change, message in ((4, {"grant": "read"}, "grant must be"), (8, {"grant": "read"}, "grant must be"),
                                       (1, {"puzzles": {"Full": ["labels", "poses"], "jumbling": ["poses"]}},
                                        "does not hold these level values"),
                                       (7, {"extra_arguments": {"high_height": ["Nat"]}}, "extra arguments")):
            changed = deepcopy(rows)
            changed[index].update(change)
            with self.subTest(row=rows[index]["id"], change=change), self.assertRaisesRegex(builder.TableError, message):
                self.build(kernel_rows=changed)
        missing = deepcopy(rows)
        del missing[0]["note"]
        repeated = deepcopy(rows) + [deepcopy(rows[0])]
        for changed, message in ((missing, "requires only"), (repeated, "repeated"), ([], "nonempty")):
            with self.subTest(message=message), self.assertRaisesRegex(builder.TableError, message):
                self.build(kernel_rows=changed)

    def test_lp4_document_rows_name_adr_d01_84_and_the_log_rows_follow_adr_d01_82(self):
        # LP4-14 (owner decisions of 23 November 2026): the six document rows are ordinary additions in
        # command-rows-lp4.json, each with ADR-D01.84 as its source; the three log rows are amended under ADR-D01.82.
        # Only ADR-D02's delta, K2's and the round's come after it.
        self.assertEqual(builder.DELTA_FILES[-6:], ("command-rows-lp4.json", "command-rows-d02.json", "command-rows-28a.json",
                                                    "command-rows-28b.json", "command-rows-28c.json",
                                                    "command-rows-round.json"))
        expected = {
            "file.document.new": ("app", "none", False, {"kind": "log | script | notebook"}),
            "file.document.open": ("file", "none", False, {"file": "FileRef"}),
            "file.document.save": ("file", "none", False, {"document": "DocumentRef"}),
            "file.document.save_as": ("file", "none", False, {"document": "DocumentRef", "destination": "FileRef"}),
            "file.document.compile": ("query", "exclusive", True, {"document": "DocumentRef"}),
            "file.document.close": ("app", "none", False, {"document": "DocumentRef", "discard": "Bool?"}),
        }
        self.assertEqual({r["id"] for r in self.lp4["add"]}, set(expected))
        for name, (kind, lane, job, arguments) in expected.items():
            row = self.by_id[name]
            with self.subTest(row=name):
                self.assertIn("ADR-D01.84", row["source"])
                self.assertEqual((row["kind"], row["lane"], row["job"], row["arguments"]), (kind, lane, job, arguments))
                # Open, save and compile change no live state: no gate, no preview, no undo entry, no token.
                self.assertEqual((row["gates"], row["preview"], row["undo"], row["repeat"]), ([], "none", "none", False))
                self.assertNotIn("UserActionToken", row["arguments"].values())
                self.assertEqual((row["inventory"], row["disposition"], row["key_0_4"]), ([], [], None))
                self.assertIn("ADR-D01.", row["note"])
        self.assertIn("bound to the SHA-256", self.by_id["file.document.compile"]["note"])
        amended = {a["id"]: a for a in self.lp4["amend"]}
        self.assertEqual(set(amended), {"file.log.export", "file.log.check", "file.log.import"})
        for name, amendment in amended.items():
            self.assertTrue(amendment["source"].startswith("ADR-D01.82"), name)
            self.assertEqual(self.by_id[name]["amendment_sources"], [amendment["source"]], name)
        # The import is the explicit commit: file check and confirm gates, the journal's undo, a token, no job.
        row = self.by_id["file.log.import"]
        self.assertEqual((row["kind"], row["lane"], row["undo"], row["gates"], row["job"], row["preview"]),
                         ("commit", "commit", "journal", ["file_check", "confirm"], False, "none"))
        self.assertEqual(row["arguments"], {"checked": "CheckedFileRef", "token": "UserActionToken"})
        for words in ("recovery checkpoint", "session.undo", "keeps the current preferences"):
            self.assertIn(words, row["note"])
        self.assertEqual((self.by_id["file.log.check"]["gates"], self.by_id["file.log.check"]["lane"]),
                         (["model_match"], "exclusive"))
        # The amendment holds only against the retained row it read: an expectation the row does not meet fails.
        mutant = deepcopy(self.lp4)
        mutant["amend"][2]["expect"]["job"] = False
        with self.assertRaisesRegex(builder.TableError, "incompatible amendment"):
            self.build(delta=[self.delta, self.language, self.design, self.commit, mutant],
                       draft_without_jumbling=False)

    def test_d02_word_commit_row(self):
        # ADR-D02 finding D02-01 and ADR-D01.12 (revision 6): the word the solver picked commits whole, as one journal
        # transaction on the solver's action, with every recheck before any write. It is its delta's only commit.
        self.assertEqual(builder.DELTA_FILES[-5], "command-rows-d02.json")
        self.assertEqual(([r["id"] for r in self.d02["add"]], self.d02["amend"]),
                         (["jumble.word.commit", "setup.search", "setup.row.use"], []))
        row, menu = self.by_id["jumble.word.commit"], self.by_id["jumble.twist.menu"]
        self.assertEqual((row["kind"], row["lane"], row["preview"], row["undo"], row["job"], row["repeat"]),
                         ("commit", "commit", "none", "journal", False, False))
        self.assertEqual((row["gates"], row["contexts"]), (menu["gates"], ["puzzle"]))
        self.assertEqual(row["arguments"], {"letters": "List<(CapId,PinnedMenuLetter)>", "revision": "RevisionRef",
                                            "post": "Digest<poses>", "orbits": "OrbitIds", "token": "UserActionToken"})
        self.assertEqual((row["inventory"], row["disposition"], row["key_0_4"], row["slot_map"], row["decisions"]),
                         ([], [], None, "preserve", []))
        for words in ("D02-01", "ADR-D01 revision 6", "ADR-D01.12"):
            self.assertIn(words, row["source"])
        for words in ("one journal transaction", "jumble_word", "changes nothing", "never picks, ranks or completes"):
            self.assertIn(words, row["note"])

    def test_rows_of_the_programs_own_settings(self):
        # K2 SM-01 and SM-12 (owner, 25 December 2026): sound and the small marks. They change the window only, so they take
        # no gate, no lane, no preview and no token, and the layout history undoes them as it does motion.preset.set.
        self.assertEqual(builder.DELTA_FILES[-4], "command-rows-28a.json")
        self.assertEqual(([r["id"] for r in self.own["add"]], self.own["amend"]), (["sound.set", "reward.set"], []))
        model = self.by_id["motion.preset.set"]
        for name, arguments, optional in (
                ("sound.set", {"cue": "all|CueId", "on": "Bool", "level": "Nat?"}, {"level"}),
                ("reward.set", {"occasion": "all|first_insertion|first_block|orbit|whole", "on": "Bool"}, set())):
            row = self.by_id[name]
            with self.subTest(row=name):
                for field in ("kind", "lane", "preview", "undo", "gates", "contexts", "repeat", "job", "key_0_4", "slot_map"):
                    self.assertEqual(row[field], model[field], field)
                self.assertEqual(row["arguments"], arguments)
                self.assertEqual(builder.DELTA_REQUIRED_ARGUMENTS[name], set(arguments) - optional)
                self.assertIn("The solver's hand only", row["note"])
        # The draft row that the marks had before is no second name for the same thing.
        self.assertNotIn("appearance.rewards.set", self.by_id)

    def test_the_row_of_the_words_on_a_record(self):
        # K2 SM-03 (owner, 25 December 2026): the words are the solver's alone, and no undo or redo reaches them. An undoable
        # write would drop the redo of the turns. It names what session.completion reads.
        self.assertEqual(builder.DELTA_FILES[-3], "command-rows-28b.json")
        self.assertEqual(([r["id"] for r in self.record["add"]], self.record["amend"]), (["solve.record.note"], []))
        row, read = self.by_id["solve.record.note"], self.by_id["session.completion"]
        self.assertEqual((row["kind"], row["lane"], row["undo"], row["gates"], row["contexts"], row["job"], row["key_0_4"]),
                         ("workspace", "none", "none", [], ["any"], False, None))
        self.assertEqual(row["arguments"], {"record": read["arguments"]["completion"], "text": "Text"})
        self.assertEqual(builder.DELTA_REQUIRED_ARGUMENTS["solve.record.note"], set(row["arguments"]))
        self.assertIn("The solver's hand only", row["note"])

    def test_the_row_of_the_record_as_a_file(self):
        # K2 SM-03 and SM-11 (owner, 25 December 2026): a file job as file.log.export is, of the record that
        # session.completion reads. Whether the solver's own words go into it has no default: the press says it.
        self.assertEqual(builder.DELTA_FILES[-2], "command-rows-28c.json")
        self.assertEqual(([r["id"] for r in self.record_file["add"]], self.record_file["amend"]),
                         (["file.solve.record.export"], []))
        row, log = self.by_id["file.solve.record.export"], self.by_id["file.log.export"]
        for field in ("kind", "lane", "preview", "undo", "job", "repeat", "contexts", "gates"):
            self.assertEqual(row[field], log[field], field)
        self.assertEqual((row["kind"], row["lane"], row["undo"], row["job"], row["key_0_4"]), ("file", "exclusive", "none", True, None))
        self.assertEqual(row["arguments"], {"record": self.by_id["session.completion"]["arguments"]["completion"],
                                            "destination": "FileRef", "words": "Bool"})
        self.assertEqual(builder.DELTA_REQUIRED_ARGUMENTS["file.solve.record.export"], set(row["arguments"]))
        self.assertIn("The solver's hand only", row["note"])

    def test_the_rows_of_the_round(self):
        # The round of the ADR changes (owner, 31 December 2026): the seat of nine packages. No row has a key of 0.4, the
        # summary of a log alone runs as a job, and confirm is the one gate. The two rows of a claim are called as the other
        # research rows are; each other row is the solver's hand only.
        self.assertEqual(builder.DELTA_FILES[-1], "command-rows-round.json")
        # Seven older rows change their undo class and nothing else that acts: a new change of a lock or of the arrangement
        # stands in no history. c600-command keeps the classes that an older journal goes by (store.rs, class_before).
        before = {"protection.orbit.set": "workspace", "protection.orbit.unlock": "workspace",
                  "protection.position.protect": "workspace", "protection.position.release": "workspace",
                  "protection.policy.set": "workspace", "work.layout.set": "layout", "work.layout.reset": "layout"}
        self.assertEqual({a["id"]: a["expect"]["undo"] for a in self.round["amend"]}, before)
        for amendment in self.round["amend"]:
            self.assertEqual(set(amendment["set"]), {"undo", "arguments", "note"})
            self.assertEqual(amendment["set"]["arguments"], amendment["expect"]["arguments"])
            self.assertEqual(self.by_id[amendment["id"]]["undo"], "none")
            self.assertIn("ADR-D01.14, revision 7", self.by_id[amendment["id"]]["note"])
        token = {"token": "UserActionToken"}
        expected = {
            "session.branch.open": ("commit", "journal", {"at": "ActionNumber", "name": "Text?", **token}),
            "session.branch.name": ("workspace", "none", {"line": "ActionNumber", "name": "Text"}),
            "session.branch.take": ("workspace", "none", {"line": "ActionNumber"}),
            "session.branch.drop": ("workspace", "none", {"line": "ActionNumber", "on": "Bool"}),
            "solve.goal.begin": ("workspace", "none", {"name": "Text", "done": "Text?"}),
            "solve.goal.name": ("workspace", "none", {"goal": "GoalRef", "name": "Text"}),
            "solve.goal.end": ("workspace", "none", {"goal": "GoalRef"}),
            "recording.stretch.set": ("workspace", "none", {"stretch": "StretchRef?", "line": "ActionNumber",
                                                            "name": "Text", "first": "ActionNumber?",
                                                            "last": "ActionNumber?"}),
            "protection.layer.save": ("workspace", "none", {"layer": "LayerRef?", "name": "Text",
                                                            "holds": "LayerMembers", "on": "Bool"}),
            "protection.layer.switch": ("workspace", "none", {"layer": "LayerRef", "on": "Bool"}),
            "protection.layer.remove": ("workspace", "none", {"layer": "LayerRef"}),
            "solve.plan.set": ("workspace", "none", {"plan": "PlanEdits"}),
            "solve.plan.take": ("workspace", "workspace", {"plan": "PlanRef", "orbit": "OrbitId", "tool": "Bool",
                                                           "buffers": "Bool"}),
            "macro.socket.set": ("workspace", "workspace", {"macro": "MacroRevisionRef", "sockets": "SocketList"}),
            "file.box.set": ("workspace", "none", {"document": "DocumentRef", "shelf": "Text?", "pinned": "Bool?"}),
            "file.log.summary": ("query", "none", {"file": "FileDigestRef"}),
            "research.claim.make": ("workspace", "none", {"claim": "ClaimText", "origin": "ClaimOrigin?"}),
            "research.claim.edit": ("workspace", "none", {"claim": "ClaimRef", "edit": "ClaimText"}),
            "desk.undo": ("commit", "none", {"hint": "ActionHint", **token}),
            "desk.redo": ("commit", "none", {"hint": "ActionHint", **token}),
        }
        self.assertEqual([r["id"] for r in self.round["add"]], list(expected))
        confirmed = {"protection.layer.save", "protection.layer.switch", "protection.layer.remove", "solve.plan.take"}
        for name, (kind, undo, arguments) in expected.items():
            row = self.by_id[name]
            with self.subTest(row=name):
                self.assertEqual((row["kind"], row["undo"], row["arguments"]), (kind, undo, arguments))
                self.assertEqual(row["lane"], {"commit": "commit", "query": "exclusive"}.get(kind, "none"))
                self.assertEqual(row["gates"], ["confirm"] if name in confirmed else [])
                self.assertEqual((row["preview"], row["contexts"], row["job"], row["repeat"], row["key_0_4"],
                                  row["slot_map"]), ("none", ["any"], kind == "query", False, None, "preserve"))
                self.assertEqual(builder.DELTA_REQUIRED_ARGUMENTS[name],
                                 {key for key, form in arguments.items() if not form.endswith("?")})
                claim = name.startswith("research.claim.")
                self.assertIn("a run of the solving profile never does" if claim else "The solver's hand only", row["note"])
                self.assertFalse([t for t in arguments.values() if "table" in t.lower()])
        # A line of a solve is named by a number that never changes, so no row takes a reference to one; and taking a version
        # of an own module over is an edit of the importing text, which needs no row.
        self.assertFalse({"module.own.take"} & self.by_id.keys())
        self.assertFalse([r["id"] for r in self.table["commands"] if "BranchRef" in r["arguments"].values()])
        # The rows that nobody has built yet stand already under one name each: no second row for the same purpose.
        for kept in ("work.surface.show", "work.surface.close", "session.branch.select", "macro.variant.create",
                     "macro.compose"):
            self.assertIn(kept, self.by_id)
            self.assertNotIn(kept, expected)

    def test_the_desk_history_has_two_rows_of_its_own(self):
        # ADR-D01.14: the changes of the row of steps, macros, roles and records stand in a history of their own.
        # session.undo and session.redo stay the shared entries of an older journal's workspace actions (CM.5).
        self.assertEqual(builder.DESK_UNDO_ROWS, {"desk.undo", "desk.redo"})
        for name in sorted(builder.DESK_UNDO_ROWS):
            row = self.by_id[name]
            self.assertEqual(row["action_guard"], "action_hint", name)
            for words in ("ADR-D01.14", "older journal", "neither the move history nor the layout history"):
                self.assertIn(words, row["note"], name)
        for name, changes, message in (
                ("desk.undo", {"slot_map": "by_target"}, "only session undo/redo"),
                ("desk.undo", {"undo": "workspace"}, "desk undo/redo"),
                ("desk.redo", {"undo": "journal"}, "desk undo/redo"),
                ("desk.redo", {"gates": ["confirm"]}, "desk undo/redo"),
                ("desk.undo", {"key_0_4": "Ctrl+Z"}, "desk undo/redo"),
                ("desk.redo", {"action_guard": "none"}, "desk undo/redo"),
                ("desk.undo", {"arguments": {"hint": "ActionHint?", "token": "UserActionToken"}}, "cannot be optional")):
            mutant = deepcopy(self.round)
            next(r for r in mutant["add"] if r["id"] == name).update(changes)
            with self.subTest(row=name, changes=changes), self.assertRaisesRegex(builder.TableError, message):
                self.build(delta=[self.delta, self.language, self.design, self.commit, mutant],
                           draft_without_jumbling=False)

    def test_setup_rows(self):
        # ADR-D01.68: a search answers for the place that the solver names, and a row goes into the draft as one change
        # that the workspace's undo takes back. Neither commits or runs anything, and neither brings a key.
        search, use = self.by_id["setup.search"], self.by_id["setup.row.use"]
        for row, kind, undo, arguments in ((search, "query", "none", {"for": "target|wanted"}),
                                           (use, "workspace", "workspace", {"row": "SetupRow"})):
            with self.subTest(row=row["id"]):
                self.assertEqual((row["kind"], row["lane"], row["preview"], row["undo"], row["job"], row["repeat"]),
                                 (kind, "none", "none", undo, False, False))
                self.assertEqual((row["gates"], row["contexts"], row["arguments"]), ([], ["solve"], arguments))
                self.assertEqual((row["inventory"], row["disposition"], row["key_0_4"], row["decisions"]),
                                 ([], [], None, []))
                self.assertIn("ADR-D01.68", row["source"])
        for words in ("target the solver names", "neutral order", "coverage"):
            self.assertIn(words, search["note"])
        for words in ("one draft change", "never a whole placement"):
            self.assertIn(words, use["note"])

    def test_markdown_describes_the_final_table_and_layer_path(self):
        text = (HERE / "command-table.md").read_text(encoding="utf-8")
        self.assertNotIn("Each layer may call only the layer below", text)
        self.assertIn("LI.3", text)
        self.assertIn("LI.4", text)
        for row in self.table["commands"]:
            self.assertIn(f"| `{row['id']}` | {row['kind']} | {row['lane']} |", text)
        for row in self.table["reads"]["rows"]:
            self.assertIn(f"| `{row['id']}` | {row['puzzle']} | {row['level']} |", text)
        self.assertIn("top-level `kernel_rows`", text)
        self.assertIn("appendix A", text)
        for old in ("workspace.undo", "workspace.redo", "jumble.preview.scrub"):
            self.assertNotIn(old, text)

    def test_cli_refusals_write_nothing_and_out_writes_lf(self):
        for argv in ([], ["--delta", "missing-delta.json"], ["--delta", str(FIXTURE), "--draft-without-jumbling"]):
            with self.subTest(argv=argv), patch.object(Path, "is_file", return_value=False), \
                    patch.object(Path, "write_bytes") as write, redirect_stderr(io.StringIO()):
                with self.assertRaises(SystemExit) as stopped:
                    builder.main(argv)
                self.assertEqual(stopped.exception.code, 1)
                write.assert_not_called()
        # Capture the output call; no actual output file is created or changed.
        with patch.object(Path, "write_bytes", autospec=True) as write, redirect_stdout(io.StringIO()):
            self.assertEqual(builder.main(["--draft-without-jumbling", "--out", "chosen-output.json"]), 0)
            write.assert_called_once_with(Path("chosen-output.json"), builder.encoded(self.draft))


if __name__ == "__main__":
    unittest.main(verbosity=2)
