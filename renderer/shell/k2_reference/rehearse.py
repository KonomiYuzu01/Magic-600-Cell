"""Plays reference scripts through the real driver (channel 'script'), without a model, network, key, or ledger.

    python -B renderer/shell/k2_reference/rehearse.py TASK... --program FOLDER --out FOLDER [--start FOLDER]

Units are named rehearse/M#/n and can never be scored or resumed as paid units. Writes report.json and report.md
with no local paths; the last line of stdout is 'playable: X of N'. Standard library only.
"""
from __future__ import annotations

import argparse
import contextlib
import hashlib
import itertools
import json
import re
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import beside  # noqa: E402
import check  # noqa: E402
import driver  # noqa: E402
import facts  # noqa: E402
import fixtures  # noqa: E402
import paid  # noqa: E402
import play  # noqa: E402
import private_record  # noqa: E402
import record  # noqa: E402
import spend  # noqa: E402
import surroundings  # noqa: E402
import unit as unit_mod  # noqa: E402

TABLE_PATH = HERE / "rehearse.json"
DRIVE_RE = re.compile(r"[A-Za-z]:[\\/][^\s\"'<>]*|/(?:Users|home)/[^\s\"'<>]*")
MODS = {"Ctrl", "Alt", "Shift"}
WORK = 120  # seconds that work beside the window may take
DRAWN = 10  # seconds after its end in which the preview that it made comes onto the screen
ANSWER = 20  # seconds in which the program says what it made of a step
HEARD = 2  # seconds after the press in which it may still send the host a command, where it heard one and only the window may have refused it
STORED = "work.layout.set"  # what the window writes down by itself, some frames after it changed: no command of the step
MOVES = ("commit", "crossing", "jumble_move", "jumble_word", "exit")  # the journal's kinds that are moves
VIEW_KEY = {"do": "press", "key": "F2", "with": []}  # chooses the Global view
START_ACT = "start the program on the given session folder"
RESTART_ACT = "start a new process on the same session folder"
UNUSABLE = ("set aside", "unreadable")
LOOKS = ("none", "used", *UNUSABLE, "safe mode")  # how the host found its customisation file, by its row `overlay`
CRITICAL_CMDS = frozenset({
    "operation.phase.append_twist", "operation.preview", "operation.execute", "twist.apply",
    "recording.start", "recording.stop", "recording.convert", "macro.save", "macro.select",
    "macro.add", "orbit.switch", "target.current.set", "buffer.assign", "setup.search",
    "setup.row.use", "structure.layer", "filter.preview", "filter.save", "filter.load",
    "session.practice", "file.document.new", "file.document.open", "file.document.save_as",
    "jumble.on", "jumble.twist.menu", "jumble.off", "jumble.cap.name", "jumble.repair.list",
    "jumble.repair.focus", "jumble.repair.stage", "jumble.word.commit", "file.log.export",
    "file.log.check", "file.log.import", "explore.set",
})


def sha(text: str) -> str:
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def load_table() -> dict:
    return check.load(TABLE_PATH)


def parse_key(chord: str) -> dict:
    parts = [p.strip() for p in chord.split("+") if p.strip()]
    return {"do": "press", "key": parts[-1], "with": [p for p in parts[:-1] if p in MODS]}


def palette_call(line: str) -> list[dict]:
    return [{"do": "press", "key": "Space", "with": []}, {"do": "type", "text": line},
            {"do": "press", "key": "Enter", "with": []}]


def twist_key(step: dict, operands: dict, table: dict) -> dict | None:
    args = step.get("arguments") or {}
    cap = operands.get(args.get("cap", {}).get("operand", ""), {}).get("value")
    rot = operands.get(args.get("rotation", {}).get("operand", ""), {}).get("value")
    return table["twist_keys"].get(f"{cap}:{rot}")


def format_palette(step: dict, operands: dict) -> str:
    cmd, parts = step["command"], []
    for k, spec in (step.get("arguments") or {}).items():
        if not isinstance(spec, dict) or any(m in spec for m in ("program", "from", "free")):
            continue
        val = spec["value"] if "value" in spec else operands.get(spec["operand"], {}).get("value")
        if val is None or (cmd == "file.log.export" and k != "destination"):
            continue
        if isinstance(val, bool):
            parts.append("on" if val else "off")
        elif cmd == "orbit.switch" and isinstance(val, int):
            parts.append(f"O{val:02d}")
        elif cmd == "object.locate" and isinstance(val, int):
            if k == "object":  # by the name that the solver is told, since the program reads no number
                parts.append(operands[spec["operand"]].get("name") or str(val))
        elif cmd == "view.open" and isinstance(val, str) and re.fullmatch(r"e\d+", val):
            parts.append(f"history:{val[1:]}")
        elif cmd in ("jumble.cap.name", "jumble.repair.list") and isinstance(val, int):
            parts.append(f"C{val + 1}")  # the window names a cap by its cell, C1 to C600
        elif cmd == "macro.save" and k == "name":
            parts.append(f"phase:Core:0:{val}")
        else:
            parts.append(str(val))
    if cmd == "file.log.import":  # the window imports the log that it shows
        parts = []
    if cmd == "macro.add" and len(parts) == 2:
        return f"> {cmd} {parts[0]}:{parts[1]}"
    return f"> {cmd}" + ((" " + " ".join(parts)) if parts else "")


def with_entries(step: dict, made: dict[str, int]) -> dict:
    """The step with the History entry that an earlier step made in place of its name (`{"from": "1.entry"}`)."""
    args = step.get("arguments") or {}
    named = {k: made[s["from"].split(".", 1)[0]] for k, s in args.items() if isinstance(s, dict) and isinstance(s.get("from"), str)
             and s["from"].endswith(".entry") and s["from"].split(".", 1)[0] in made}
    return step | {"arguments": args | {k: {"value": f"e{n}"} for k, n in named.items()}} if named else step


def classify_step(script_id: str, step: dict, operands: dict, table: dict) -> str:
    sid, act, cmd = f"{script_id}.{step['id']}", step.get("act"), step.get("command")
    if act in (START_ACT, RESTART_ACT) or cmd in ("app.exit", "session.resume"):
        return "driver"
    if step.get("key"):
        return "key"
    if sid in table["missing"]:
        return "missing"
    if sid in table["steps"]:
        return "table"
    if cmd == "twist.apply":
        return "table" if twist_key(step, operands, table) else "missing"
    return "typed"


def classify_all_steps(table: dict | None = None) -> dict[str, int]:
    tbl = load_table() if table is None else table
    counts = {"typed": 0, "key": 0, "table": 0, "driver": 0, "missing": 0}
    for sc in check.load_all()[1]:
        for st in sc["steps"]:
            counts[classify_step(sc["id"], st, sc.get("operands", {}), tbl)] += 1
    return counts


def plan_batches(script_id: str, step: dict, operands: dict, table: dict) -> tuple[list[list[dict]] | None, str | None]:
    """What a person does for a step, one list for each decision, or why nobody can do it. `before` holds what leads to a step's key or
    typed row: the view that it needs, or the control that it is about."""
    batches, missing = planned(script_id, step, operands, table)
    first = table["before"].get(f"{script_id}.{step['id']}")
    return ([list(first), *batches] if first and batches is not None else batches), missing


def told(text: str, operands: dict) -> str:
    """A text of the table with an operand in it (`{X}`): a piece or a place by its name, anything else as it is typed. `{X.0}` is the
    first of a list."""
    def one(found: re.Match) -> str:
        name, _, number = found[1].rpartition(".")
        if number.isdigit():
            return str(operands[name]["value"][int(number)])
        return str(operands[found[1]].get("name") or operands[found[1]]["value"])
    return re.sub(r"\{([\w.]+)\}", one, text)


def own_tool(step: dict, operands: dict) -> str | None:
    """The row of the solver's own tool, where the step's draft is what that tool proposes: the module that the script types names it."""
    draft = operands.get(((step.get("arguments") or {}).get("draft") or {}).get("operand", ""), {})
    named = [found[1] for one in operands.values() if one["type"] == "Text" and (found := re.search(r"^module (\w+)", str(one["value"]), re.M))]
    return f"tool.{named[0]}.{draft['value']}" if draft.get("type") == "ExportedCommand" and named else None


def in_lists(actions: list[dict]) -> list[list[dict]]:
    """The actions in lists that the driver takes. A longer row of them is cut behind an Enter, so that no line is left half typed."""
    lists, line = [[]], []
    for number, action in enumerate(actions, 1):
        line.append(action)
        if action.get("key") == "Enter" or number == len(actions):
            if lists[-1] and len(lists[-1]) + len(line) > driver.ACTIONS:
                lists.append([])
            lists[-1] += line
            line = []
    return lists


def planned(script_id: str, step: dict, operands: dict, table: dict) -> tuple[list[list[dict]] | None, str | None]:
    sid, act, cmd = f"{script_id}.{step['id']}", step.get("act"), step.get("command")
    if act in (START_ACT, RESTART_ACT) or cmd == "session.resume":
        return [], None
    if cmd == "app.exit":
        return [[{"do": "press", "key": "F4", "with": ["Alt"]}]], None
    if sid in table["missing"]:
        if cmd == "twist.apply" and (tk := twist_key(step, operands, table)):
            return [[tk]], None
        return None, table["missing"][sid]
    if sid in table["steps"]:
        spec = table["steps"][sid]
        if spec["kind"] == "actions":
            return in_lists([a | ({"text": told(a["text"], operands)} if a["do"] == "type" else {}) for a in spec["actions"]]), None
        if spec["kind"] == "typed":  # the row of a step that has a key too
            return [palette_call(format_palette(step, operands))], None
        if spec["kind"] == "draft_twist":
            tk = twist_key(step, operands, table)
            phase = (step.get("arguments") or {}).get("phase", {}).get("value")
            chosen = [palette_call(f"> operation.phase.select {phase}")] if phase else []
            # A page's keys act once a view is chosen, and the search leaves none chosen.
            return ([palette_call("> input.destination.set draft"), *chosen, [VIEW_KEY, tk]], None) if tk else (None, "no grip twist key")
        if spec["kind"] == "confirm":
            follow = {"do": "press", "key": "Enter" if spec["confirm"] else "Escape", "with": []}
            return [palette_call(format_palette(step, operands)), [follow]], None
        if spec["kind"] == "editor_type":
            actions = [a for line in str(operands.get(step.get("type", ""), {}).get("value") or "").splitlines()
                       for a in ([{"do": "type", "text": line}] if line else []) + [{"do": "press", "key": "Enter", "with": []}]]
            return [actions[i:i + driver.ACTIONS] for i in range(0, len(actions), driver.ACTIONS)], None
    if step.get("key"):  # after the table: a key acts only where it has something to act on
        return [[parse_key(step["key"])]], None
    if cmd == "twist.apply":
        tk = twist_key(step, operands, table)
        return ([[VIEW_KEY, tk]], None) if tk else (None, "no typed twist.apply row for this cap and rotation")
    return ([palette_call(format_palette(step, operands))], None) if cmd else (None, "step has no command or key")


def read_stream_rows(rec: private_record.Record | None) -> list[dict]:
    if not rec or not getattr(rec, "paths", None) or not rec.paths["stream"].is_file():
        return []
    rows = []
    for line in rec.paths["stream"].read_bytes().splitlines()[1:]:
        try:
            row = json.loads(line)
            if isinstance(row, dict) and "body" in row:
                rows.append(row)
        except ValueError:
            break
    return rows


def in_force(rec: private_record.Record | None) -> tuple[list[dict], str | None]:
    """What each start of the program said of the customisations in force, each entry one row of the host's, and why a play with them
    proves nothing, or None: what the start found and what it laid first both have to be the file that the driver saw before it (K2 C5)."""
    told, said, wrong = {}, [], None
    for body in (r["body"] for r in read_stream_rows(rec)):
        if body.get("from") == "host" and body.get("kind") == "overlay":
            told.setdefault(body["launch"], []).append(body)
    for number, launch in enumerate(rec.launches if rec else [], 1):
        rows, file = told.get(number, []), launch["overlay"]
        # The first row says what was found, without settings, and the next one what was laid of it. Safe mode lays nothing.
        at = next((i for i, row in enumerate(rows) if row["state"].strip("0") or LOOKS[row["look"]] == "safe mode"), None)
        if at is None:
            wrong = wrong or f"launch {number} did not say which customisations it laid"
        elif any(row["last"] != file and LOOKS[row["look"]] in (("used", "none", "safe mode") if file else UNUSABLE + ("used",)) for row in (rows[0], rows[at])) \
                or LOOKS[rows[at]["look"]] in UNUSABLE and LOOKS[rows[0]["look"]] not in UNUSABLE:
            wrong = wrong or f"launch {number} ran with another customisation file than it was given"
        said += [{"launch": number, "file": row["last"] if row["last"].strip("0") else None, "look": LOOKS[row["look"]], "state": row["state"],
                  "left_out": row["rows"]} for row in rows[at or 0:]]
    return said, wrong


def journal_state(world: Path, folder: str = beside.SOLVE) -> dict:
    """What the solve's journal comes to, or that of a practice copy, which is a solve of its own beside it in `folder`."""
    path = world / folder / record.JOURNAL
    if not path.is_file():
        return {"frames": 0, "last": "", "length": 0, "moves": 0}
    journal = path.read_bytes()
    told = [frame["transaction"] for _, frame in private_record.frames(journal) if frame.get("transaction")]
    # A step of the layout, a lock or a macro stands in the journal too, and leaves the state as it was.
    return private_record.solve(journal) | {"moves": sum(map(is_move, told))}


def is_move(entry: dict) -> bool:
    """Whether the journal's entry is a move of the solve, or takes one back or puts it back."""
    return entry.get("kind") in MOVES or (entry.get("kind") in ("undo", "redo") and str(entry.get("row")).startswith("session."))


def wanted(cmd: str, own: str | None, table: dict) -> set[str]:
    """The digests of the rows by which the host names a step's command."""
    return {sha(own)} if own else {sha(cmd), *([sha(table["told_as"][cmd])] if cmd in table["told_as"] else [])}


def owed(sid: str, step: dict, rows: list[dict], table: dict, place: str = "", turn: str = "", launch: int | None = None, own: str | None = None) -> float:
    """For how many seconds the program may still be asked for its answer to a step, or 0 once it is there: the row that a step in another place
    begins or ends with, or the end of the step's own command. `rows` are those since the step began. A row that is not waited for would be missing here
    and stand among those of the next step."""
    cmd, kind = step.get("command"), {(beside.COPY, beside.OPENS): "copy", (beside.RESEARCH, beside.OPENS): "ropen", (beside.COPY, beside.BACK): "stop",
                                      (beside.RESEARCH, beside.BACK): "rclose"}.get((place, turn))
    if kind:
        return 0 if any(b["kind"] == kind for b in beside.hosts(rows)) else ANSWER
    if not cmd or cmd in ("app.exit", "session.resume") or not own and {sid, cmd} & {*table["uncompared"]}:
        return 0
    if place == beside.RESEARCH:
        return 0 if any(b["kind"] == "rbegin" and b["row"] == sha(cmd) for b in beside.hosts(rows)) else ANSWER
    bodies, names = beside.of(beside.hosts(rows), launch), wanted(cmd, own, table)
    if begun := {b["id"] for b in bodies if b["kind"] == "dispatch" and b["row"] in names or b["kind"] == "begin" and b.get("command") in names}:
        return 0 if any(b["kind"] == "end" and b.get("work", "dispatch") == "dispatch" and b["id"] in begun for b in bodies) else ANSWER
    heard = (step.get("expect") or {}).get("outcome", "done") in ("refused", "cancelled") and any(b["kind"] == "press" for b in bodies)
    return HEARD if heard else ANSWER


def verify_step(script_id: str, step: dict, new_rows: list[dict], before_j: dict, after_j: dict,
                before_o: int, after_o: int, state_map: dict[str, str], prev_exp: dict,
                table: dict, ev_new: list[dict], launch: int | None = None, own: str | None = None) -> tuple[str, str]:
    """`launch` is the practice copy in which the step is played, and only its rows count then; without it none of a copy's does. `own`
    is the row of the solver's own tool that does the command's work."""
    if step.get("command") != "app.exit" and (undone := not_done(ev_new)):
        return "failed", undone
    sid, act, cmd, exp = f"{script_id}.{step['id']}", step.get("act"), step.get("command"), step.get("expect") or {}
    want_out, want_state = exp.get("outcome", "done"), exp.get("state")
    if act in (START_ACT, RESTART_ACT) or cmd == "session.resume":
        if want_state in state_map and after_j.get("last") != state_map[want_state]:
            return "failed", f"the solve did not come back in state {want_state}"
        if after_o > before_o or any(r["body"].get("kind") == "opening" for r in new_rows):
            if want_state and after_j.get("last"):
                state_map.setdefault(want_state, after_j["last"])
            return "ok", "program opened the session cleanly"
        if (act == RESTART_ACT or cmd == "session.resume") and after_j.get("frames", 0) > 0:
            return "ok", "session resumed after restart"
        return "failed", "no session opening was recorded"
    if cmd == "app.exit":
        return ("ok", "program exited cleanly with code 0") if any(r["kind"] == "exit" and r.get("code") == 0 for r in ev_new) else ("failed", "no clean exit was recorded")
    if not cmd:
        return "not compared", table["uncompared"].get(sid, "step has no host command to compare")
    names = wanted(cmd, own, table)
    bodies = beside.of(beside.hosts(new_rows), launch)
    wids = {b["id"] for b in bodies if (b.get("kind") == "dispatch" and b.get("row") in names)
            or (b.get("kind") == "begin" and b.get("command") in names)}
    if not wids:
        if reason := table["uncompared"].get(cmd) or table["uncompared"].get(sid):
            return "not compared", reason
        if want_out in ("refused", "cancelled") and after_j.get("last") == before_j.get("last") and after_j.get("length") == before_j.get("length"):
            if not any(b.get("kind") == "press" for b in bodies):
                return "failed", "the program heard no key or click of the step"
            if any(b.get("kind") == "dispatch" and b.get("row") != sha(STORED) for b in bodies):
                return "failed", f"the host was sent another command than {own or cmd}"
            return "not compared", table["uncompared"][want_out]
        return "failed", f"host record {'of the practice copy ' if launch else ''}showed no dispatch for {own or cmd}"
    ends = [b for b in bodies if b.get("kind") == "end" and b.get("work", "dispatch") == "dispatch" and b.get("id") in wids]
    if not ends:
        return "failed", f"host record showed no end fate for {cmd}"
    fate = ends[-1].get("fate")
    if fate == "running":  # the work goes on beside the window under a number of its own, and its end tells
        work = {b["id"] for b in bodies if b.get("kind") == "begin" and b.get("work") == "job" and b.get("command") in
                {d.get("command") for d in bodies if d.get("kind") == "begin" and d.get("work") == "dispatch" and d.get("id") in wids}}
        fate = next((b.get("fate") for b in reversed(bodies) if b.get("kind") == "end" and b.get("work") == "job" and b.get("id") in work), fate)
    if want_out == "done" and fate not in ("committed", "completed"):
        return "failed", f"expected done but host recorded fate {fate}"
    if want_out == "refused":
        if fate != "refused":
            return "failed", f"expected refused but host recorded fate {fate}"
        if (code := exp.get("code")) and not any(b.get("kind") == "refused" and b.get("id") in wids and b.get("command") == sha(code) for b in bodies):
            return "failed", f"refused without expected error code {code}"
    if want_out == "cancelled" and fate != "cancelled":
        return "failed", f"expected cancelled but host recorded fate {fate}"
    prev_state = prev_exp.get("state")
    if want_state and after_j.get("last"):
        if want_state in state_map and after_j["last"] != state_map[want_state]:
            return "failed", f"journal state did not match earlier state {want_state}"
        stood = before_j.get("last") == state_map.get(prev_state, before_j.get("last"))  # not where the step before was in another journal
        if prev_state and stood and want_state != prev_state and after_j["last"] == before_j.get("last"):
            return "failed", f"expected state change to {want_state} but journal state did not move"
        if prev_state and want_state == prev_state and after_j["last"] != before_j.get("last"):
            return "failed", f"expected state {want_state} unchanged but journal moved"
        state_map.setdefault(want_state, after_j["last"])
    same = before_j.get("session") == after_j.get("session")  # a copy that was opened has a journal of its own
    if same and prev_exp.get("moves") == exp.get("moves") and prev_state == want_state and after_j.get("moves", 0) != before_j.get("moves", 0):
        return "failed", "unexpected move entry recorded in journal"
    return "ok", f"host dispatched {cmd} with fate {fate}"


def not_done(ev_new: list[dict]) -> str | None:
    """Whether the window left out an action of the step or a part of it, or the driver the rest of a list. A wait is no such action."""
    for row in ev_new:
        if row["kind"] == "became" and row.get("outcome") != driver.DONE:
            return f"an action was {row['outcome']}"
        if row["kind"] == "left out" and any(action["do"] != "wait" for action in row["actions"]):
            return "the driver left actions out, because a preview had come up that the script had not seen"
    return None


def verify_place(side: beside.Beside, place: str, turn: str, script_id: str, step: dict, rows: list[dict], first: int, since: int,
                 before_j: dict, opened: tuple[int, int], state_map: dict[str, str], prev_exp: dict, table: dict, ev_new: list[dict],
                 own: str | None) -> tuple[str, str]:
    """Holds a step against the record of the place that it is played in: the solve, its practice copy or the research session. `rows` are
    all that the record has, and `first` is the first one of the step."""
    if place and (undone := not_done(ev_new)):
        return "failed", undone
    try:
        held = side.after(place, turn, step, rows, first, since, [r for r in ev_new if r["kind"] == "seen"])
        copy = place == beside.COPY and turn != beside.BACK
        after_j = journal_state(side.world, side.folder() if copy else beside.SOLVE)
        if turn == beside.BACK and state_map.get(want := (step.get("expect") or {}).get("state"), after_j["last"]) != after_j["last"]:
            raise beside.Wrong(f"the solve did not come back in state {want}")
        if held:
            return "ok", held
        if copy and turn == beside.STAYS:
            side.entered(rows, first, before_j, after_j)
            if own and not side.drawn(rows, first):
                raise beside.Wrong("no frame on the screen showed the preview")
    except beside.Wrong as wrong:
        return "failed", str(wrong)
    new = [r for r in rows[first:] if r["body"].get("at", 0) >= since] if place else rows[first:]
    return verify_step(script_id, step, new, before_j, after_j, *opened, state_map, prev_exp, table, ev_new,
                       side.launch if copy and turn == beside.STAYS else None, own)


def verify_record(evidence_dir: Path, records_dir: Path) -> tuple[bool, str]:
    try:
        rows, _, _ = record.read(evidence_dir)
    except Exception as error:
        return False, f"evidence unreadable: {driver.fault(error)}"
    kept = [r for r in rows if r.get("kind") == "record" and r.get("state") == "kept"]
    if not kept or any(r.get("kind") == "record" and r.get("state") == "lost" for r in rows):
        return False, "private record was lost or never closed as kept"
    last, seg = kept[-1], kept[-1].get("segment", 1)
    files, ends_path = last.get("files") or {}, evidence_dir / f"ends-{seg}.json"
    candidates = [folder for folder in records_dir.glob(f"*-{seg}-*") if not folder.name.startswith("left-")]  # those are no segments
    if not candidates or not ends_path.is_file():
        return False, "private record files are missing"
    for name, path in (("stream", candidates[0] / "stream.jsonl"), ("choices", candidates[0] / "choices.jsonl"), ("ends", ends_path)):
        if not path.is_file():
            return False, f"missing {name} file"
        data = path.read_bytes()
        if [len(data), record.sha(data)] != files.get(name):
            return False, f"{name} digest or size does not match kept record"
    told = beside.hosts([json.loads(line) for line in (candidates[0] / "stream.jsonl").read_bytes().splitlines()[1:]])
    for launch in check.load(ends_path)["launches"]:
        for copy in launch.get("copies", []):  # a copy that crashed has told neither its last row nor how many there were
            stops = [b["lost"] for b in told if b["kind"] == "stop" and beside.owner(b) == copy["launch"]]
            if not copy["rows"] or not copy["last"] or stops != [0]:
                return False, "a practice copy did not say how it ended, or lost rows"
    return True, "kept"


def clean_obj(value: object, forbidden: list[str]) -> object:
    if isinstance(value, str):
        for item in forbidden:
            for form in (item, item.replace("\\", "/"), item.replace("/", "\\")):
                if form:
                    value = value.replace(form, "<path>")
        return DRIVE_RE.sub("<path>", value)
    if isinstance(value, list):
        return [clean_obj(v, forbidden) for v in value]
    return {k: clean_obj(v, forbidden) for k, v in value.items()} if isinstance(value, dict) else value


def play_unit(unit_path: Path, **given) -> dict:
    """One driver at a time plays on a machine: the lock is that of play.py. Where there is no ledger no scored unit can play."""
    alone = spend.LEDGER.with_name("driver")
    with spend.locked(alone, 0) if alone.parent.is_dir() else contextlib.nullcontext():
        return play_alone(unit_path, **given)


def play_alone(unit_path: Path, *, api=None, clock=time, window_factory=None, table: dict | None = None) -> dict:
    tbl = load_table() if table is None else table
    config, task, state = play.read(unit_path)
    if config["channel"] != "script":
        raise driver.Stop("fixture", "rehearse only plays channel 'script'")
    task_id = task["id"]
    script = check.load(HERE / "scripts" / f"B{task_id[1:]}.json")
    if walk := tbl.get("walk"):  # the task's own start, and then the walk's steps in place of the script's
        script = script | {"steps": [script["steps"][0], *({"id": step["id"]} for step in walk["steps"])]}
        own = {f"{script['id']}.{step['id']}": step for step in walk["steps"]}
        tbl = tbl | {"before": {}, "steps": {sid: {"kind": "actions", "actions": step["actions"]} for sid, step in own.items()},
                     "uncompared": tbl["uncompared"] | {sid: step["reason"] for sid, step in own.items()}}
    operands = fixtures.complete(script, state.get("operands", {}))["operands"]
    operands = {name: spec | ({"name": state["names"][name]} if name in state.get("names", {}) else {}) for name, spec in operands.items()}
    parts = play.Parts(unit_path, config, task, state, api, clock)
    surroundings.prepare(parts.world, parts.start / task_id, state, None if config["safe"] else parts.program / facts.OVERLAY)
    # Beside the script's own actions the rehearsal takes one more look at a step whose answer came after the picture. That is none of the solver's.
    view, looks_more = check.solver_view(task), len(script["steps"])
    view |= {"limits": view["limits"] | {name: view["limits"][name] + looks_more for name in ("decisions", "actions")}}
    u = parts.unit(view, parts.world, parts.evidence("evidence", parts.world))
    if window_factory is not None:
        seat = window_factory(parts.world, clock)
        u.window = seat
        if u.record is not None:
            seat.record = u.record
        u.facts = lambda: seat.facts() | {"overlay": "safe mode" if config["safe"] else parts.is_["overlay"]}
    step_reports, failed_ids, failed_critical, stopped_at, started, seq = [], set(), False, None, False, itertools.count(1)
    messages: list[dict] = []  # the answers that the script got, in the form of a model's

    def got(answer: list) -> None:
        messages.append({"role": "user", "content": paid.blocks(answer)})

    def send_call(name: str, payload: dict) -> tuple[list, bool]:
        n = next(seq)
        cid = f"script_{n}"
        # As before a paid request: which picture the script holds is read back from what it got.
        u.note("asked", messages=len(messages), picture=paid.picture(messages))
        u.decide({"id": f"msg_{n}", "stop_reason": "tool_use",
                  "content": [{"type": "tool_use", "id": cid, "name": name, "input": payload}]})
        said, refused = u.serve(cid)
        got(said)
        return said, refused

    def pic(frame: str | None) -> str:
        return f"{task_id}/unit/evidence/frames/{frame}.png" if frame else ""

    def ev_rows() -> list[dict]:
        return record.read(u.evidence.folder)[0]

    def talk() -> None:
        nonlocal started, failed_critical, stopped_at
        state_map, prev_exp, made, side, places = {}, {}, {}, beside.Beside(parts.world, operands), beside.places(script["steps"])
        bs, bj, bo = len(read_stream_rows(u.record)), journal_state(parts.world), sum(r["kind"] == "opened" for r in ev_rows())
        got(u.begin())
        started = True
        step0 = script["steps"][0]
        cur_ev = ev_rows()
        st0, why0 = verify_step(script["id"], step0, read_stream_rows(u.record)[bs:], bj, journal_state(parts.world),
                                bo, sum(r["kind"] == "opened" for r in cur_ev), state_map, prev_exp, tbl, cur_ev)
        step_reports.append({"id": step0["id"], "status": st0, "why": why0})
        prev_exp = step0.get("expect") or {}
        for st in script["steps"][1:]:
            deps = {s["from"].split(".", 1)[0] for s in (st.get("arguments") or {}).values() if isinstance(s, dict) and isinstance(s.get("from"), str)}
            if failed_ids and (failed_critical or deps & failed_ids):
                break
            batches, missing_why = plan_batches(script["id"], with_entries(st, made), operands, tbl)
            before_frame = u.frame
            if missing_why is not None:
                failed_ids.add(st["id"])
                stopped_at = stopped_at or st["id"]
                if st.get("command") in CRITICAL_CMDS or (st.get("expect") or {}).get("state") != prev_exp.get("state"):
                    failed_critical = True
                step_reports.append({"id": st["id"], "status": "failed", "why": f"missing in program: {missing_why}",
                                     "before_picture": pic(before_frame), "after_picture": pic(u.frame)})
                continue
            cur_ev, (place, turn) = ev_rows(), places[st["id"]]
            folder = side.folder() if place == beside.COPY and turn == beside.STAYS else beside.SOLVE
            bs, bj, bo, bev = len(read_stream_rows(u.record)), journal_state(parts.world, folder), sum(r["kind"] == "opened" for r in cur_ev), len(cur_ev)
            looks = [r for r in cur_ev if r["kind"] == "seen"]
            since = (looks[-1].get("capture") or [0, 0])[1] if looks else 0
            side.before(turn)
            if away := side.ready(place, turn, looks):  # nothing is pressed into the wrong one of two windows
                batches = []
            refused_call, seen = False, []
            for batch in filter(None, batches):
                refused_call = send_call("act", {"actions": batch})[1]
                seen.append(pic(u.frame))
                if refused_call:
                    break
            own, waited, shown, began = own_tool(st, operands), False, 0, clock.monotonic()
            while not (refused_call or away) and clock.monotonic() - began < owed(
                    f"{script['id']}.{st['id']}", st, read_stream_rows(u.record)[bs:], tbl, place, turn, side.launch if place == beside.COPY else None, own):
                clock.sleep(0.2)
                waited = True
            for most, going in ((WORK, lambda rows: beside.at_work(rows[bs:])), (DRAWN if own else 0, lambda rows: not side.drawn(rows, bs))):
                until = clock.monotonic() + most
                while not (refused_call or away) and clock.monotonic() < until and going(read_stream_rows(u.record)):
                    clock.sleep(0.2)
                    waited = True
            if own:
                shown = side.drawn(read_stream_rows(u.record), bs)
            looks = [r for r in ev_rows()[bev:] if r["kind"] == "seen"]
            if waited or looks and max(shown, beside.last_end(read_stream_rows(u.record)[bs:])) > (looks[-1].get("capture") or [0])[0]:
                send_call("act", {"actions": [{"do": "wait", "ms": 300}]})  # one more look: the picture shows its end
            new_ev = ev_rows()
            aj = journal_state(parts.world, folder)
            if aj.get("last") != bj.get("last"):
                made[st["id"]] = aj["length"]  # an entry's number is its place among the entries; an opening is none
            status, why = ("failed", away) if away else ("failed", "driver refused action batch") if refused_call else verify_place(
                side, place, turn, script["id"], st, read_stream_rows(u.record), bs, since, bj,
                (bo, sum(r["kind"] == "opened" for r in new_ev)), state_map, prev_exp, tbl, new_ev[bev:], own)
            if walk and aj.get("last") != bj.get("last"):
                status, why = "failed", "the solve moved in a walk"
            entry = {"id": st["id"], "status": status, "why": why, "after_picture": pic(u.frame), "pictures": list(dict.fromkeys(seen))}
            if status == "failed":
                entry["before_picture"] = pic(before_frame)
                failed_ids.add(st["id"])
                stopped_at = stopped_at or st["id"]
                if st.get("command") in CRITICAL_CMDS or (st.get("expect") or {}).get("state") != prev_exp.get("state"):
                    failed_critical = True
            else:
                prev_exp = st.get("expect") or prev_exp
            step_reports.append(entry)
        send_call("finish", {"statement": tbl["says"].get(task_id, tbl["says"]["else"])})

    result = u.played(talk)
    rec_ok, rec_why = verify_record(unit_path.parent / "evidence", Path(config["record"]["folder"]))
    if result.get("record") != "kept":
        rec_ok, rec_why = False, f"unit ended with record={result.get('record')}"
    customisations, wrong = in_force(u.record)
    allowed = set(tbl["uncompared"].values())
    task_status = "not started" if not started else f"stopped at step {stopped_at}" if stopped_at else (
        f"stopped at step {step_reports[-1]['id'] if step_reports else '0'}" if result.get("reason") != "finish" else "played")
    all_ok = len(step_reports) == len(script["steps"]) and all(
        s["status"] == "ok" or (s["status"] == "not compared" and s["why"] in allowed) for s in step_reports)
    return {"task": task_id, "unit": config["unit"], "safe": config["safe"], "status": task_status,
            "reason": result.get("reason", ""), "record": "kept" if rec_ok else rec_why,
            "customisations": customisations, "customised": wrong,
            "playable": task_status == "played" and rec_ok and all_ok and wrong is None, "steps": step_reports}


def render_md(report: dict) -> str:
    lines = ["# K2 Rehearsal Report", ""]
    for t in report["tasks"]:
        lines.append(f"## {t['task']} ({t['unit']}): {t['status']} [record: {t['record']}]")
        said = [f"launch {c['launch']} {c['look']}" + (f" {c['file'][:12]}" if c["file"] else "") + f", settings {c['state'][:12]}, {c['left_out']} entries left out" for c in t.get("customisations", [])]
        if said or t.get("customised"):
            lines.append("- customisations: " + "; ".join([*said, *filter(None, [t.get("customised")])]))
        for s in t["steps"]:
            pics = f" (before: {s.get('before_picture', '')}, after: {s.get('after_picture', '')})" if s.get("before_picture") or s.get("after_picture") else ""
            lines.append(f"- step {s['id']}: {s['status']} - {s['why']}{pics}")
        lines.append("")
    return "\n".join([*lines, report["summary_line"]]) + "\n"


def rehearse(task_ids: list[str], program: Path, out: Path, *, start: Path | None = None,
             private: Path | None = None, api=None, clock=time, window_factory=None) -> dict:
    program, out = program.resolve(), out.resolve()
    if out.is_relative_to(check.ROOT) or out.exists() and any(out.iterdir()):
        raise driver.Stop("fixture", "the output folder lies inside the checkout or is not empty")
    out.mkdir(parents=True, exist_ok=True)
    tbl, results = load_table(), []
    for name in task_ids:
        walk = tbl.get("walks", {}).get(name)
        task_id = walk["task"] if walk else name
        try:
            u_path = unit_mod.make(task_id, program, out / task_id, channel="script",
                                   name=f"rehearse/{task_id}/1", start=start, private=private)
            results.append(play_unit(u_path, api=api, clock=clock, window_factory=window_factory, table=tbl | {"walk": walk}) | {"task": name})
        except Exception as error:
            results.append({"task": name, "unit": f"rehearse/{task_id}/1", "safe": task_id in unit_mod.SAFE,
                            "status": "not started", "reason": driver.fault(error), "record": "missing",
                            "playable": False, "steps": []})
    playable = sum(1 for r in results if r["playable"])
    forbidden = [str(out), str(program), str(check.ROOT), str(Path.home())] + [
        str(p.resolve()) for p in (start, private) if p is not None]
    report = clean_obj({"tasks": results, "playable": playable, "total": len(results),
                        "summary_line": f"playable: {playable} of {len(results)}"}, forbidden)
    (out / "report.json").write_text(json.dumps(report, indent=1) + "\n", encoding="utf-8", newline="\n")
    (out / "report.md").write_text(render_md(report), encoding="utf-8", newline="\n")
    return report


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Rehearse K2 reference scripts through the real driver.")
    parser.add_argument("tasks", nargs="+", help="task ids (M1..M11), 'all', or a walk of rehearse.json")
    parser.add_argument("--program", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--start", type=Path, default=None)
    parser.add_argument("--private", type=Path, default=None)
    args = parser.parse_args(argv)
    wanted = list(check.load(HERE / "tasks.json")["order"]) if args.tasks == ["all"] else args.tasks
    try:
        report = rehearse(wanted, args.program, args.out, start=args.start, private=args.private)
    except Exception as error:
        print(f"rehearse: {driver.fault(error)}", file=sys.stderr)
        return 2
    for t in report["tasks"]:
        print(f"{t['task']}: {t['status']} (record: {t['record']})")
    print(report["summary_line"])
    return 0 if report["playable"] == report["total"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
