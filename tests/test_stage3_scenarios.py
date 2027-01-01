"""Stage 3's scenario catalogue: it is whole, up to date with the command table, and states nothing without a source.

Headless and read-only. The catalogue holds expected outcomes; nothing here runs the program."""
from __future__ import annotations

import sys

sys.dont_write_bytecode = True

from contextlib import redirect_stderr, redirect_stdout
from copy import deepcopy
import io
import json
from pathlib import Path
import re
import tempfile
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools" / "stage3"))
import build_scenarios as bs  # noqa: E402


def faults(value, schema: dict, whole: dict, where: str = "$") -> list[str]:
    """The few JSON Schema words that the catalogue's schema uses; any other word is a fault of the schema."""
    if "$ref" in schema:
        return faults(value, whole["$defs"][schema["$ref"].removeprefix("#/$defs/")], whole, where)
    known = {"$schema", "$defs", "title", "description", "type", "additionalProperties", "required", "properties", "items",
             "const", "enum", "pattern", "minItems", "maxItems", "minLength", "minimum"}
    found = [f"{where}: the schema uses {word!r}, which this check does not read" for word in set(schema) - known]
    kinds = {"object": dict, "array": list, "string": str, "integer": int}
    if "type" in schema and (not isinstance(value, kinds[schema["type"]]) or isinstance(value, bool)):
        return [*found, f"{where}: no {schema['type']}"]
    if "const" in schema and value != schema["const"] or "enum" in schema and value not in schema["enum"]:
        found.append(f"{where}: {value!r} is not allowed")
    if isinstance(value, str):
        if len(value) < schema.get("minLength", 0) or not re.search(schema.get("pattern", ""), value):
            found.append(f"{where}: {value!r} has the wrong form")
    if isinstance(value, int) and value < schema.get("minimum", value):
        found.append(f"{where}: {value} is too small")
    if isinstance(value, list):
        if not schema.get("minItems", 0) <= len(value) <= schema.get("maxItems", len(value)):
            found.append(f"{where}: {len(value)} entries")
        for n, entry in enumerate(value):
            found += faults(entry, schema.get("items", {}), whole, f"{where}[{n}]")
    if isinstance(value, dict):
        properties, more = schema.get("properties", {}), schema.get("additionalProperties", True)
        found += [f"{where}: {key!r} is missing" for key in schema.get("required", []) if key not in value]
        for key, entry in value.items():
            if key in properties:
                found += faults(entry, properties[key], whole, f"{where}.{key}")
            elif more is False:
                found.append(f"{where}: {key!r} is not allowed")
            elif isinstance(more, dict):
                found += faults(entry, more, whole, f"{where}.{key}")
    return found


class CatalogueTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.table, cls.rules = bs.load(bs.TABLE), bs.load(bs.RULES)
        cls.catalogue = bs.load(bs.CATALOGUE)
        cls.schema = bs.load(bs.SCHEMA)
        cls.by_id = {s["id"]: s for s in cls.catalogue["command_scenarios"]}

    def build_with(self, change, table=None):
        """Build from a changed copy of the rules, and return the error's text."""
        rules = deepcopy(self.rules)
        change(rules)
        with self.assertRaises(bs.BuildError) as caught:
            bs.build(rules, table or self.table)
        return str(caught.exception)

    def context(self, rules, name):
        return next(c for c in rules["contexts"] if c["id"] == name)

    # The files in the tree

    def test_the_catalogue_and_its_page_are_what_the_generator_builds(self):
        errors = io.StringIO()
        with redirect_stderr(errors):
            self.assertEqual(bs.main(["--check"]), 0, errors.getvalue())

    def test_the_catalogue_has_the_form_of_its_schema(self):
        self.assertEqual(faults(self.catalogue, self.schema, self.schema)[:10], [])

    def test_the_form_check_finds_faults(self):
        for change, part in ((lambda c: c["command_scenarios"][0].update(expect="maybe"), "expect"),
                             (lambda c: c["command_scenarios"][0].pop("rule"), "'rule' is missing"),
                             (lambda c: c.update(result="passed"), "'result' is not allowed"),
                             (lambda c: c["contexts"].pop(), "7 entries")):
            broken = deepcopy(self.catalogue)
            change(broken)
            with self.subTest(part=part):
                self.assertTrue(any(part in fault for fault in faults(broken, self.schema, self.schema)))

    # Nothing is missing

    def test_every_command_stands_once_in_every_context(self):
        wanted = [f"{context}/{row['id']}" for context in bs.CONTEXTS for row in self.table["commands"]]
        self.assertEqual([s["id"] for s in self.catalogue["command_scenarios"]], wanted)

    def test_every_row_of_the_table_has_its_checks(self):
        self.assertEqual({s["command"] for s in self.catalogue["row_scenarios"]}, {r["id"] for r in self.table["commands"]})
        self.assertEqual({s["read"] for s in self.catalogue["read_scenarios"]}, {r["id"] for r in self.table["reads"]["rows"]})
        self.assertEqual({r["id"] for r in self.catalogue["engine_rows"]},
                         {r["id"] for part in ("services", "kernel_rows") for r in self.table[part]})
        # Each gate of each row has its check: gate names are check names with underscores.
        checks = {(s["command"], s["check"]) for s in self.catalogue["row_scenarios"]}
        for row in self.table["commands"]:
            for gate in row["gates"]:
                # The window takes a key set that it has loaded, so this gate of file.keymap.apply is a question of its own.
                asked = (row["id"], gate) == ("file.keymap.apply", "file_check")
                self.assertIn((row["id"], "key-set-check" if asked else gate.replace("_", "-")), checks)

    def test_every_name_in_an_entry_is_defined(self):
        c = self.catalogue
        for scenario in c["command_scenarios"]:
            self.assertIn(scenario["rule"], c["rules"])
            if "effect" in scenario:
                self.assertIn(scenario["effect"], c["effects"])
            self.assertEqual("effect" in scenario, scenario["context"] in ("preview_open", "program_running"))
        for part in ("command_scenarios", "row_scenarios", "read_scenarios"):
            for scenario in c[part]:
                self.assertLessEqual(set(scenario.get("asks", [])), set(c["questions"]))

    def test_an_outcome_is_stated_with_a_source_or_asked(self):
        c = self.catalogue
        for scenario in c["command_scenarios"]:
            rule = c["rules"][scenario["rule"]]
            with self.subTest(scenario["id"]):
                if scenario["expect"] == "unstated":
                    self.assertTrue(scenario["asks"])
                    self.assertNotIn("terminal", scenario)
                else:
                    self.assertTrue(rule["sources"])
                    self.assertEqual("terminal" in scenario, scenario["expect"] != "refused")
                if scenario["expect"] == "refused":
                    # Where no document names the code, the scenario asks for it.
                    self.assertTrue(scenario.get("codes") or scenario["asks"])

    def test_a_proposal_stands_beside_its_question_and_in_no_rule(self):
        c, page = self.catalogue, (ROOT / bs.PAGE).read_text(encoding="utf-8")
        proposals = [question["proposal"] for question in c["questions"].values() if "proposal" in question]
        self.assertTrue(proposals)
        rules = json.dumps([c[part] for part in ("rules", "effects", "row_checks", "read_checks")], ensure_ascii=False)
        for proposal in proposals:
            self.assertIn(proposal, page)
            self.assertNotIn(proposal, rules)

    def test_the_items_of_the_three_records_are_all_there(self):
        ids = {item["id"] for item in self.catalogue["items"]}
        for record, count in (("ADR-D01", 84), ("ADR-D02", 56), ("ADR-D03", 63)):  # each record's own numbering
            self.assertLessEqual({f"{record}.{n}" for n in range(1, count + 1)}, ids)
        self.assertEqual(sum(i.startswith("D02-ITEM-") for i in ids), 56)
        self.assertIn("D03-G-03", ids)

    # Some outcomes read off the documents by hand

    def test_outcomes_that_the_documents_state(self):
        for scenario, expect, extra in (
                ("standard/session.reset", "completes", {"terminal": "committed"}),
                ("standard/operation.preview", "completes", {"terminal": "completed(preview_ready)"}),
                ("standard/operation.execute", "refused", {"codes": ["KN5:stale.no_fresh_preview"]}),
                ("jumble_off/jumble.word.commit", "refused", {"codes": ["KN5:input.menu_word_needs_jumble_on"]}),
                ("jumble_on/setup.search", "refused", {"codes": ["KN5:input.retained_tool_needs_jumble_off"]}),
                ("jumble_on/jumble.word.commit", "completes", {"terminal": "committed"}),
                ("read_only/twist.apply", "refused", {"codes": ["KN5:unknown_outcome.read_only_recovery"]}),
                ("read_only/operation.preview", "refused", {"codes": ["KN5:unknown_outcome.read_only_recovery"]}),
                ("read_only/session.report", "completes", {"terminal": "completed(query)"}),
                ("preview_open/operation.execute", "completes", {"effect": "preview_open/committed"}),
                ("preview_open/transient.close", "completes", {"effect": "preview_open/transient"}),
                ("program_running/session.undo", "completes", {"effect": "program_running/by-undo-target"}),
                ("no_solve/session.undo", "refused", {"asks": ["no-solve-code"], "codes": None}),
                ("no_solve/panel.mount", "unstated", {"asks": ["no-solve-design"]}),
                ("safe_mode/twist.apply", "completes", {"terminal": "committed"})):
            with self.subTest(scenario):
                self.assertEqual(self.by_id[scenario]["expect"], expect)
                self.assertEqual({key: self.by_id[scenario].get(key) for key in extra}, extra)

    # The build stops

    def test_a_command_without_a_rule_stops_the_build(self):
        message = self.build_with(lambda rules: self.context(rules, "standard")["outcomes"].pop())
        self.assertIn("standard: no rule covers session.new", message)
        self.assertIn("jumble_on: no rule covers session.new", message)  # it goes on with the standard context's rules

    def test_a_command_of_a_new_kind_stops_the_build(self):
        table = deepcopy(self.table)
        table["commands"].append(dict(table["commands"][0], id="new.row", kind="unheard_of"))
        self.assertIn("new.row: the rules name no terminal", self.build_with(lambda rules: None, table))

    def test_a_new_command_makes_the_files_out_of_date(self):
        table = deepcopy(self.table)
        table["commands"].append(dict(table["commands"][0], id="new.row"))
        built = bs.build(self.rules, table)
        self.assertEqual(len(built["command_scenarios"]), len(self.catalogue["command_scenarios"]) + len(bs.CONTEXTS))
        self.assertNotEqual(bs.dump(built), (ROOT / bs.CATALOGUE).read_text(encoding="utf-8"))

    def test_a_missing_context_stops_the_build(self):
        self.assertIn("the contexts are", self.build_with(lambda rules: rules["contexts"].pop()))

    def test_a_missing_effect_stops_the_build(self):
        self.assertIn("no effect covers", self.build_with(lambda rules: self.context(rules, "preview_open")["effects"].pop()))

    def test_a_rule_that_covers_nothing_stops_the_build(self):
        def unreachable(rules):
            self.context(rules, "standard")["outcomes"].append(
                {"id": "late", "match": {}, "expect": "completes", "says": "x", "sources": ["LI.10"]})

        self.assertIn("standard/late covers no command", self.build_with(unreachable))

    def test_faults_in_a_rule_stop_the_build(self):
        def first(rules):
            return self.context(rules, "standard")["outcomes"][0]

        for change, part in (
                (lambda r: first(r).update(sources=["KN99.1"]), "no document holds the source 'KN99.1'"),
                (lambda r: first(r).update(sources=["table:session.new"]), "no document holds the source 'table:session.new'"),
                (lambda r: first(r).update(sources=[bs.TABLE + ":7"]), f"no document holds the source '{bs.TABLE}:7'"),
                (lambda r: first(r).update(sources=["tools/stage3/made_up.py#x"]), "holds the source 'tools/stage3/made_up.py#x'"),
                (lambda r: first(r).update(ask=r["questions"][0]["id"]), "a refusal asks only for its code"),
                (lambda r: first(r).update(sources=[]), "needs `says` and `sources`"),
                (lambda r: first(r).update(codes=["KN5:stale.made_up"]), "chapter 13 has no code KN5:stale.made_up"),
                (lambda r: first(r).update(says="Refused with KN5:stale.made_up."), "chapter 13 has no code KN5:stale.made_up"),
                (lambda r: first(r).update(codes=[]), "no document names the code"),
                (lambda r: first(r).pop("codes"), "a refusal lists its codes"),
                (lambda r: first(r).update(expect="guessed"), "`expect` is 'guessed'"),
                (lambda r: first(r).update(match={"id": ["operation.executed"]}), "no command is called 'operation.executed'"),
                (lambda r: first(r).update(match={"colour": ["red"]}), "no field to match"),
                (lambda r: first(r).update(ask="nobody-asked"), "which is no question"),
                (lambda r: r["questions"].append({"id": "idle", "asks": "?", "see": "-"}), "question 'idle' is asked by no rule"),
                (lambda r: r["questions"].append(r["questions"][0]), "stands twice")):
            with self.subTest(part=part):
                self.assertIn(part, self.build_with(change))

    def test_words_that_are_gone_from_a_source_are_named_and_stop_nothing(self):
        rules = deepcopy(self.rules)
        rule = self.context(rules, "standard")["outcomes"][0]
        rule["sources"] = [bs.TABLE + "#\"commands\"", bs.TABLE + "#words that nobody wrote"]
        before = bs.moved(self.rules)
        self.assertEqual(sorted(set(bs.moved(rules)) - set(before)), [bs.TABLE + "#words that nobody wrote"])
        bs.build(rules, self.table)

    def test_check_reports_a_file_that_is_out_of_date(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            for path in (bs.CATALOGUE, bs.PAGE):
                (root / path).parent.mkdir(parents=True, exist_ok=True)
                (root / path).write_bytes((ROOT / path).read_bytes())
            built = bs.build()
            errors = io.StringIO()
            with mock.patch.object(bs, "ROOT", root), mock.patch.object(bs, "build", return_value=built), \
                    mock.patch.object(bs, "moved", return_value=["code.rs#gone"]), redirect_stderr(errors):
                self.assertEqual(bs.main(["--check"]), 0)
                self.assertIn("code.rs#gone", errors.getvalue())
                (root / bs.PAGE).write_bytes(b"edited by hand\n")
                self.assertEqual(bs.main(["--check"]), 1)
                self.assertIn(bs.PAGE, errors.getvalue())
                with redirect_stdout(io.StringIO()):
                    self.assertEqual(bs.main([]), 0)
                self.assertEqual(bs.main(["--check"]), 0)
            self.assertNotIn(b"\r", (root / bs.CATALOGUE).read_bytes())

    # The gap list

    def test_mentions_reads_the_ways_the_repository_names_items(self):
        self.assertEqual(bs.mentions("ADR-D01.76, .77 and .78; ADR-D03.18, .19; D03-F-03, F-04, and D03-C-18 part"),
                         {"ADR-D01.76", "ADR-D01.77", "ADR-D01.78", "ADR-D03.18", "ADR-D03.19", "D03-F-03", "D03-F-04", "D03-C-18"})

    def test_gaps_names_only_items_that_nothing_mentions(self):
        lines = bs.gaps(self.catalogue)
        ids = {item["id"] for item in self.catalogue["items"]}
        self.assertLessEqual({line.split()[0] for line in lines[1:]}, ids)
        self.assertNotIn("D03-P-14", {line.split()[0] for line in lines[1:]})  # d03-b-preview is its script

    def test_an_item_leaves_the_gap_list_only_with_a_named_reason(self):
        open_ones = [line.split()[0] for line in bs.gaps(self.catalogue)[1:]]
        whole = [{"item": name, "reason": "a rule for the authors", "by": "integrator"} for name in open_ones]

        def gaps_with(rows):
            text = json.dumps({"without_check": rows})
            real_read, real_is_file = bs.read, Path.is_file
            with mock.patch.object(bs, "read", lambda path: text if path == bs.LEDGER else real_read(path)), \
                    mock.patch.object(bs, "build", return_value=self.catalogue), \
                    mock.patch.object(Path, "is_file", lambda path: path == ROOT / bs.LEDGER or real_is_file(path)), \
                    redirect_stdout(io.StringIO()) as out, redirect_stderr(io.StringIO()) as errors:
                return bs.main(["--gaps"]), out.getvalue() + errors.getvalue()

        self.assertGreater(len(open_ones), 1)
        self.assertEqual(gaps_with(whole)[0], 0)
        code, text = gaps_with(whole[1:])
        self.assertEqual((code, [line.split()[0] for line in text.splitlines()[1:]]), (1, open_ones[:1]))
        for rows, part in (([{**whole[0], "reason": " "}], "needs a reason"), ([{**whole[0], "by": ""}], "who decided it"),
                           ([{**whole[0], "item": "ADR-D01.999"}], "is no item"), ([whole[0], whole[0]], "there twice")):
            with self.subTest(part=part):
                code, text = gaps_with(rows)
                self.assertEqual(code, 1)
                self.assertIn(part, text)


class PlayerFiles(unittest.TestCase):
    """What the catalogue player reads beside the catalogue (S3-05, lane A): its arguments and its findings. The player itself
    is tested in tests/test_stage3_player.py."""

    @classmethod
    def setUpClass(cls):
        cls.table, cls.catalogue = bs.load(bs.TABLE), bs.load(bs.CATALOGUE)
        cls.samples = bs.load("tools/stage3/sample_arguments.json")
        known = bs.load("tools/stage3/player_findings.json")
        cls.findings, cls.unproved = known["findings"], known["left_out"] + known["not_shown"]

    def test_every_argument_type_has_a_value_or_a_reason(self):
        types = self.samples["types"]
        wanted = {kind.removesuffix("?") for row in self.table["commands"] for kind in (row.get("arguments") or {}).values()}
        self.assertEqual(sorted(wanted - set(types) - {"UserActionToken"}), [])
        for kind, given in types.items():
            for one in [given, *given.get("in", {}).values()]:
                self.assertTrue("value" in one or one.get("none") or given.get("in"), kind)

    def test_the_samples_know_the_catalogues_contexts_rows_and_reads(self):
        samples, catalogue, table = self.samples, self.catalogue, self.table
        contexts = {context["id"] for context in catalogue["contexts"]}
        self.assertEqual(contexts - set(samples["contexts"]), set())
        rows = {row["id"] for row in table["commands"]}
        self.assertEqual(set(samples["rows"]) - rows, set())
        for name in samples["carried"]:
            context, _, row = name.rpartition("/")
            self.assertTrue(row in rows and (not context or context in contexts), name)
        for name, row in samples["rows"].items():
            self.assertLessEqual(set(row.get("in", {})), contexts, name)
        reads = {(row["puzzle"], row["id"]) for row in table["reads"]["rows"]}
        self.assertEqual({(puzzle, read) for puzzle, of in samples["reads"].items() for read in of}, reads)

    def test_the_findings_name_entries_of_the_catalogue_and_files_of_the_code(self):
        catalogue, seen = self.catalogue, set()
        ids = {entry["id"] for part in ("command_scenarios", "row_scenarios", "read_scenarios") for entry in catalogue[part]}
        # Two reads stand in the table once for each puzzle under one name, so their lines name the puzzle.
        ids |= {f"{name}@{puzzle}" for name in ids if "#" in name for puzzle in ("full", "jumbling")}
        for finding in self.findings + self.unproved:
            for place, rows in finding["entries"].items():
                for row in rows:
                    name = f"{row}{place}" if place.startswith("#") else f"{place}/{row}"
                    self.assertIn(name, ids, finding["id"])
                    self.assertNotIn(name, seen, finding["id"])
                    seen.add(name)
        for one in self.unproved:
            self.assertTrue(one["shows"] and one["why"], one["id"])
        for finding in self.findings:
            self.assertTrue(finding["shows"] and finding["stated"] and finding["happened"], finding["id"])
            for where in finding["where"]:
                # The words after the `#` stand in the line that decides, as long as the code is as the player met it.
                self.assertTrue((ROOT / where.partition("#")[0]).is_file(), where)


def journey_faults(doc: dict, table: dict, catalogue: dict, k2_tasks: set[str]) -> list[str]:
    """Check stage3-journeys.json: format, unique ids, valid command ids and arguments, and known sources."""
    found: list[str] = []
    if doc.get("format") != "magic600-stage3-journeys/1":
        found.append(f"format is {doc.get('format')!r}, expected 'magic600-stage3-journeys/1'")
    journeys = doc.get("journeys")
    if not isinstance(journeys, list) or not (50 <= len(journeys) <= 100):
        found.append(f"journeys must hold 50 to 100 entries, found {len(journeys) if isinstance(journeys, list) else type(journeys).__name__}")
        if not isinstance(journeys, list):
            return found
    cmd_args = {row["id"]: set((row.get("arguments") or {}).keys()) for row in table["commands"]}
    valid_sources = {item["id"] for item in catalogue["items"]} | set(cmd_args) | k2_tasks
    seen_ids: set[str] = set()
    for idx, journey in enumerate(journeys):
        jid = journey.get("id", f"<index {idx}>")
        if not isinstance(jid, str) or not re.fullmatch(r"J-\d{3}", jid):
            found.append(f"{jid}: id must match J-NNN")
        elif jid in seen_ids:
            found.append(f"{jid}: id stands twice")
        seen_ids.add(jid)
        for field in ("id", "title", "source", "start", "steps", "ends", "runs", "must_fail"):
            if not journey.get(field):
                found.append(f"{jid}: {field!r} is missing or empty")
        if journey.get("runs") not in ("headless", "runner", "gpu"):
            found.append(f"{jid}: runs {journey.get('runs')!r} is not headless, runner or gpu")
        for src in journey.get("source", []):
            if src not in valid_sources:
                found.append(f"{jid}: unknown source {src!r}")
        for step_no, step in enumerate(journey.get("steps", []), 1):
            if not isinstance(step, dict) or "do" not in step or not step.get("expect"):
                found.append(f"{jid} step {step_no}: step needs 'do' and 'expect'")
                continue
            action = step["do"]
            if isinstance(action, dict) and "command" in action:
                cmd = action["command"]
                if cmd not in cmd_args:
                    found.append(f"{jid} step {step_no}: unknown command {cmd!r}")
                else:
                    bad_args = set((action.get("args") or {}).keys()) - cmd_args[cmd]
                    if bad_args:
                        found.append(f"{jid} step {step_no}: unknown args {sorted(bad_args)} for {cmd!r}")
    return found


class JourneyTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.table = bs.load(bs.TABLE)
        cls.catalogue = bs.load(bs.CATALOGUE)
        tasks = bs.load("renderer/shell/k2_reference/tasks.json")
        longs = bs.load("renderer/shell/k2_reference/long_units.json")
        cls.k2_tasks = {t["id"] for t in tasks["tasks"]} | {t["id"] for t in longs["tasks"]}
        cls.journeys_path = ROOT / bs.JOURNEYS
        cls.journeys = bs.load(bs.JOURNEYS)

    def test_the_journeys_file_parses_and_passes_all_checks(self):
        raw = self.journeys_path.read_bytes()
        self.assertFalse(raw.startswith(b"\xef\xbb\xbf"), "UTF-8 BOM is not allowed")
        self.assertNotIn(b"\r", raw, "CRLF line endings are not allowed")
        self.assertEqual(journey_faults(self.journeys, self.table, self.catalogue, self.k2_tasks), [])

    def test_a_journey_with_an_unknown_command_turns_the_check_red(self):
        broken = deepcopy(self.journeys)
        broken["journeys"][0]["steps"][0]["do"] = {"command": "made.up.command", "args": {}}
        found = journey_faults(broken, self.table, self.catalogue, self.k2_tasks)
        self.assertTrue(any("unknown command 'made.up.command'" in f for f in found), found)

    def test_duplicate_ids_and_unknown_sources_turn_the_check_red(self):
        dup = deepcopy(self.journeys)
        dup["journeys"][1]["id"] = dup["journeys"][0]["id"]
        self.assertTrue(any("id stands twice" in f for f in journey_faults(dup, self.table, self.catalogue, self.k2_tasks)))

        bad_src = deepcopy(self.journeys)
        bad_src["journeys"][0]["source"].append("ADR-D99.999")
        self.assertTrue(any("unknown source 'ADR-D99.999'" in f for f in journey_faults(bad_src, self.table, self.catalogue, self.k2_tasks)))


if __name__ == "__main__":
    unittest.main()
