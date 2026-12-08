"""ADR-D03, track B (the preview and session model): the expectations of the track's scripts (d02_scripts/d03-b-<name>.json).

d02_run.py loads this file and calls register() once, in track order (build step A0). The track adds its expectations
here, as d02_layout.py adds its own, and never edits d02_run.py. Empty until the track's first script.
"""
from __future__ import annotations

import re

# The track's scripts and their expectations: {script name: expect(dumps, source, state) -> problems}.
EXPECT: dict = {}
# The track's scripts that run on a session fixture, and those that run in sample mode (d02_run's tables).
ON_FIXTURE: set = set()
IN_SAMPLE_MODE: set = set()


# B3, gate row 3 (D03-P-14, D03-P-19 part, D03-P-22, D03-P-06 part): a Library macro's preview in sample mode on the
# base puzzle, its scrub and its prefix commit. The sample preview pane shows the sample rule's effects; drawn pose: K2
# (the host's preview builds Jumble repairs only, so part 1 draws no base-puzzle pose; integrator's ruling on B3).
PREVIEW_MACRO = "Three-cycle A"
PREVIEW_STEPS = ["start", "wait 2000 ms", f"command operation.preview macro:{PREVIEW_MACRO}", "wait 1500 ms",
                 "command view.preview.scrub back", "wait 1000 ms", "command operation.preview.commit", "wait 1500 ms"]
# What the dump's d03 object holds of the staged macro: only what the sample preview pane and the commit bar draw
# (RowsB.Dump; a dump holds only what is on screen). Its release, its chain and its author class are not drawn in
# sample mode, so the console tests check them, not this script.
PREVIEW_STAGED = {"statement": f"preview {PREVIEW_MACRO}", "source": "library", "status": "ready", "reason": None,
                  "moves": 4, "scrub": 4}
PREVIEW_FIELDS = {"id", "statement", "source", "status", "reason", "moves", "scrub"}
# The frame's status line after the commit (LabDemo's commit), as the dump's screen text reads it.
PREVIEW_COMMITTED = re.compile(rf"Committed t-\d{{4}}: {re.escape(PREVIEW_MACRO)} "
                               r"\(3 moves, a prefix rechecked as its own preview\)")


def expect_preview(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    """The pane and the commit bar show the Library macro's ready preview, four twists with the scrub at the end; the
    scrub goes one twist back on the same preview; the commit takes that prefix, rechecked as its own preview, and the
    frame says so; no field outside the drawn ones is dumped; no step counts an error."""
    steps = [dump.get("do") for dump in dumps]
    if steps != PREVIEW_STEPS:
        return [f"the steps written were {steps}"]
    problems = []
    previews = [dump.get("d03", {}).get("sample_preview") for dump in dumps]
    for index, preview in enumerate(previews):
        if preview is not None and set(preview) != PREVIEW_FIELDS:
            problems.append(f"step {index}: the dump holds {sorted(set(preview) - PREVIEW_FIELDS)} beyond what is drawn")
    if previews[0] is not None or previews[1] is not None:
        problems.append(f"a preview was staged before the command: {previews[:2]}")
    staged = previews[2] or {}
    for key, value in PREVIEW_STAGED.items():
        if staged.get(key) != value:
            problems.append(f"step 2: the preview's {key} is {staged.get(key)!r}, not {value!r}")
    if previews[3] != staged:
        problems.append("step 3: the preview changed while nothing was asked")
    scrubbed = previews[4] or {}
    if scrubbed.get("scrub") != 3 or scrubbed.get("moves") != 4:
        problems.append(f"step 4: the scrub is {scrubbed.get('scrub')} of {scrubbed.get('moves')}, not 3 of 4")
    if scrubbed.get("id") != staged.get("id"):
        problems.append("step 4: the scrub staged another preview")
    for index in (6, 7):
        if previews[index] is not None:
            problems.append(f"step {index}: a preview is still pending after the commit: {previews[index]}")
    said = [text for dump in dumps[6:] for group, text in dump.get("lines", []) if group == "frame"]
    if not any(PREVIEW_COMMITTED.fullmatch(text) for text in said):
        problems.append(f"steps 6 and 7: the frame does not say the prefix was committed: {said!r}")
    for index, dump in enumerate(dumps):
        errors = dump.get("errors", {})
        if errors.get("lamp") is not True or errors.get("count") != 0 or errors.get("failures") != 0:
            problems.append(f"step {index}: the error lamp is {errors!r}")
    return problems


EXPECT["d03-b-preview"] = expect_preview
IN_SAMPLE_MODE.add("d03-b-preview")


# B13 (ADR-D03.33; ADR-D01.76; D03-S-17): the Cycles tool's panel in sample mode. It mounts in a script slot as a
# program's panel does, so the dump's "lines" give its words under the slot's group: the tool's name, the title,
# the orbits' buttons, the read's summary, the panes' names, each cycle, the legend and the tool's declaration.
CYCLES = "d03-b-cycles"
CYCLES_PANEL = "tools.cycles"
CYCLES_NAME = "Cycles"
CYCLES_STEPS = ["start", "wait 3000 ms", f"command panel.mount {CYCLES_PANEL}", "click CyclesOrbit_O28", "click CyclesOrbit_O17",
                f"command panel.unmount {CYCLES_PANEL}"]
CYCLES_MOUNTED = range(2, 5)
# The orbits the sample read covers, in orbit-id order; O17 stands for the locked sample orbit.
CYCLES_ORBITS = ["O11", "O17", "O28", "O33", "O34"]
CYCLES_PANES = ["Before", "Operation", "After"]
CYCLES_MARK = " (sample rule, demo data)"
CYCLES_TITLE = re.compile(rf"\A{re.escape(PREVIEW_MACRO)} on (O\d\d)\Z")
CYCLES_SIX = [f"{PREVIEW_MACRO} on O28", "12 pieces in 4 cycles: 4 of length 3" + CYCLES_MARK]
CYCLES_LOCKED = [f"{PREVIEW_MACRO} on O17", "No piece of O17 goes to another slot" + CYCLES_MARK]
CYCLES_LEGEND = ("A slot has the same place in the three panes. Before and After give the piece it holds; "
                 "Operation draws where its piece goes.")
CYCLES_DECLARATION = "Boundary class: analysis \u00b7 Principle record: sample (demo data)"
_CYCLE_LINE = re.compile(r"\ACycle (\d+): \((\d+(?: \d+)+)\)\Z")


def cycles_lines(dump: dict) -> list[str] | None:
    """The words of the script slot that shows the Cycles panel: the lines of the one slot whose panel is named
    Cycles, or None."""
    lines = [tuple(line) for line in dump.get("lines") or []]
    groups = {group for group, line in lines if line == CYCLES_NAME and group.startswith("panel:slot.")}
    return [line for group, line in lines if group in groups] if len(groups) == 1 else None


def expect_cycles(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    """B13 in sample mode (ADR-D03.33): the Cycles panel shows only while it is mounted, for the macro the Library
    selects, with a button for each orbit the read covers and the tool's declaration. O28's button shows twelve
    pieces in four cycles of three, with the three panes' names in their order and each cycle once, no slot twice.
    O17's button shows a known zero, with no pane. No preview is staged and no step counts an error."""
    steps = [dump.get("do") for dump in dumps]
    if steps != CYCLES_STEPS:
        return [f"the steps written were {steps}"]
    problems = []
    if dumps[0].get("sample") is not True:
        problems.append("the Cycles script runs outside sample mode")
    for i, dump in enumerate(dumps):
        errors = dump.get("errors", {})
        if errors.get("count") != 0 or errors.get("failures") != 0:
            problems.append(f"step {i}: the error lamp is {errors!r}")
        if (dump.get("d03") or {}).get("sample_preview") is not None:
            problems.append(f"step {i}: a preview is staged: {dump['d03']['sample_preview']!r}")
        lines = cycles_lines(dump)
        if (lines is not None) is not (i in CYCLES_MOUNTED):
            problems.append(f"step {i}: the Cycles panel is {'shown' if lines is not None else 'not shown'}")
        if lines is None:
            continue
        orbits = [line for line in lines if re.fullmatch(r"O\d\d", line)]
        if orbits != CYCLES_ORBITS:
            problems.append(f"step {i}: the orbits' buttons are {orbits!r}")
        if lines.count(CYCLES_DECLARATION) != 1:
            problems.append(f"step {i}: the panel does not carry the tool's declaration once: {lines!r}")
        titles = [line for line in lines if CYCLES_TITLE.match(line)]
        if len(titles) != 1 or CYCLES_TITLE.match(titles[0]).group(1) not in CYCLES_ORBITS:
            problems.append(f"step {i}: the panel's title is {titles!r}")
        panes = [line for line in lines if line in CYCLES_PANES]
        cycles = [_CYCLE_LINE.match(line) for line in lines if line.startswith("Cycle ")]
        if i == 3:
            if any(line not in lines for line in CYCLES_SIX):
                problems.append(f"step 3: O28 reads {lines!r}")
            if panes != CYCLES_PANES:
                problems.append(f"step 3: the panes are {panes!r}")
            slots = [slot for cycle in cycles if cycle for slot in cycle.group(2).split()]
            if not all(cycles) or [int(cycle.group(1)) for cycle in cycles] != [1, 2, 3, 4] \
                    or any(len(cycle.group(2).split()) != 3 for cycle in cycles) or len(set(slots)) != 12:
                problems.append(f"step 3: the cycles read {[line for line in lines if line.startswith('Cycle ')]!r}")
            if CYCLES_LEGEND not in lines:
                problems.append("step 3: the panes' legend is missing")
        if i == 4:
            if any(line not in lines for line in CYCLES_LOCKED):
                problems.append(f"step 4: O17 reads {lines!r}")
            if panes or cycles or CYCLES_LEGEND in lines:
                problems.append(f"step 4: an orbit of which no piece moves has panes or cycles: {panes!r}, {len(cycles)} cycles")
    return problems


EXPECT[CYCLES] = expect_cycles
IN_SAMPLE_MODE.add(CYCLES)


# B14 (ADR-D01.76; ADR-D01.61; D03-S-17, D03-S-02, D03-S-13): three of the built-in tools' panels in sample mode,
# one at a time. A tool's panel mounts in a script slot as a program's panel does, so the dump's "lines" give its
# words under the slot's group: the tool's name, the slot's word, Run, the result's lines once it has run, the name
# of each macro it speaks of and the tool's declaration.
TOOLS = "d03-b-tools"
TOOLS_FACTS, TOOLS_COMPARE, TOOLS_PROTECTION = "Macro facts", "Compare macros", "Protection check"
TOOLS_PANELS = {TOOLS_FACTS: "tools.macro-facts", TOOLS_COMPARE: "tools.compare-macros", TOOLS_PROTECTION: "tools.protection-check"}
TOOLS_OTHER = "Swap pair B"
TOOLS_OTHERS = [TOOLS_OTHER, "Orient twin"]
TOOLS_STEPS = ["start", "wait 3000 ms",
               f"command panel.mount {TOOLS_PANELS[TOOLS_FACTS]}", "click ToolRun", f"command panel.unmount {TOOLS_PANELS[TOOLS_FACTS]}",
               f"command panel.mount {TOOLS_PANELS[TOOLS_COMPARE]}", "click ToolRun", "click ToolOther_" + TOOLS_OTHER.replace(" ", "_"),
               "click ToolRun", f"command panel.unmount {TOOLS_PANELS[TOOLS_COMPARE]}",
               f"command panel.mount {TOOLS_PANELS[TOOLS_PROTECTION]}", "click ToolRun", f"command panel.unmount {TOOLS_PANELS[TOOLS_PROTECTION]}"]
# The tool whose panel shows at each step; no tool's panel shows at any other.
TOOLS_SHOWN = {2: TOOLS_FACTS, 3: TOOLS_FACTS, 5: TOOLS_COMPARE, 6: TOOLS_COMPARE, 7: TOOLS_COMPARE, 8: TOOLS_COMPARE,
               10: TOOLS_PROTECTION, 11: TOOLS_PROTECTION}
# The slot's word at each of those steps: not run, a result's own count of lines, a refusal's reason, stale.
TOOLS_NEEDS_OTHER = "it takes another macro: pick one in the panel"
TOOLS_WORD = {2: "not run", 3: "8 lines", 5: "not run", 6: TOOLS_NEEDS_OTHER, 7: "stale", 8: "10 lines", 10: "not run", 11: "2 lines"}
TOOLS_WORDS = sorted(set(TOOLS_WORD.values()) | {"pending"})
TOOLS_UNKNOWN = "Other orbits: unknown"
TOOLS_MARK = CYCLES_MARK.strip()
TOOLS_FACTS_HEAD = f"{PREVIEW_MACRO}: 4 twists, 4 after reduction"
TOOLS_FACTS_HOLD = [TOOLS_FACTS_HEAD, "O28: 12 of 1440 pieces moved", "O17: no piece moved", TOOLS_UNKNOWN, TOOLS_MARK]
TOOLS_COMPARE_HEAD = f"{PREVIEW_MACRO} and {TOOLS_OTHER}"
TOOLS_COMPARE_HOLD = [TOOLS_COMPARE_HEAD, "Twists: 4 and 3", "O17: no piece moved by either", TOOLS_UNKNOWN, TOOLS_MARK]
TOOLS_PROTECTION_LINES = [f"{PREVIEW_MACRO}: Protected orbits untouched." + CYCLES_MARK, "Protected: O17 (sample orbit 4, locked)"]
TOOLS_PROTECTION_DECLARATION = "Boundary class: protection \u00b7 Principle record: sample (demo data)"
TOOLS_DECLARATION = {TOOLS_FACTS: CYCLES_DECLARATION, TOOLS_COMPARE: CYCLES_DECLARATION, TOOLS_PROTECTION: TOOLS_PROTECTION_DECLARATION}
# A tool compares and never ranks: its lines hold none of these words.
TOOLS_NO_RANKING = ("better", "best", "worse", "prefer", "recommend", "shorter", "winner")
_FACTS_ORBIT = re.compile(r"\A(O\d\d): (?:no piece moved|\d+ of \d+ pieces moved)\Z")
_COMPARE_ORBIT = re.compile(r"\A(O\d\d): (?:no piece moved by either|\d+ and \d+ pieces moved)\Z")
_COMPARE_SIGNATURES = re.compile(r"\AEffect signatures: (?:equal|different in \d+ orbits?)\Z")


def tool_lines(dump: dict, name: str) -> list[str] | None:
    """The words of the script slot that shows the tool's panel: the lines of the one slot that names the tool, or
    None."""
    lines = [tuple(line) for line in dump.get("lines") or []]
    groups = {group for group, line in lines if line == name and group.startswith("panel:slot.")}
    return [line for group, line in lines if group in groups] if len(groups) == 1 else None


def expect_tools(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    """B14 in sample mode (ADR-D01.76; ADR-D01.61): a tool's panel shows only while it is mounted, with Run, its
    slot's one word and its declaration. Macro facts is not run until Run, then gives the selected macro's facts on
    the five measured orbits, with the others unknown. Compare macros offers the Library's other macros, refuses a
    run without one, is stale once one is picked, and then gives both macros' facts with one line on their effect
    signatures and no ranking word. Protection check gives its two lines. No preview is staged and no step counts
    an error."""
    steps = [dump.get("do") for dump in dumps]
    if steps != TOOLS_STEPS:
        return [f"the steps written were {steps}"]
    problems = []
    if dumps[0].get("sample") is not True:
        problems.append("the tools script runs outside sample mode")
    for i, dump in enumerate(dumps):
        errors = dump.get("errors", {})
        if errors.get("count") != 0 or errors.get("failures") != 0:
            problems.append(f"step {i}: the error lamp is {errors!r}")
        if (dump.get("d03") or {}).get("sample_preview") is not None:
            problems.append(f"step {i}: a preview is staged: {dump['d03']['sample_preview']!r}")
        shown = [name for name in TOOLS_PANELS if tool_lines(dump, name) is not None]
        wanted = [TOOLS_SHOWN[i]] if i in TOOLS_SHOWN else []
        if shown != wanted:
            problems.append(f"step {i}: the tools' panels shown are {shown!r}, not {wanted!r}")
            continue
        if not wanted:
            continue
        name, lines = wanted[0], tool_lines(dump, wanted[0])
        if lines.count("Run") != 1 or lines.count(TOOLS_DECLARATION[name]) != 1:
            problems.append(f"step {i}: {name} does not carry Run and its declaration once: {lines!r}")
        words = [line for line in lines if line in TOOLS_WORDS or re.fullmatch(r"\d+ lines?", line)]
        if words != [TOOLS_WORD[i]]:
            problems.append(f"step {i}: {name}'s slot reads {words!r}, not {TOOLS_WORD[i]!r}")
        ran = TOOLS_WORD[i].endswith(" lines")
        if name == TOOLS_FACTS:
            orbits = [match.group(1) for match in map(_FACTS_ORBIT.match, lines) if match]
            if ran and (any(line not in lines for line in TOOLS_FACTS_HOLD) or orbits != CYCLES_ORBITS or PREVIEW_MACRO not in lines):
                problems.append(f"step {i}: Macro facts reads {lines!r}")
            if not ran and (orbits or TOOLS_FACTS_HEAD in lines):
                problems.append(f"step {i}: Macro facts shows a result before it is run")
        if name == TOOLS_COMPARE:
            if [line for line in lines if line in TOOLS_OTHERS][:2] != TOOLS_OTHERS:
                problems.append(f"step {i}: Compare macros does not offer {TOOLS_OTHERS!r}: {lines!r}")
            orbits = [match.group(1) for match in map(_COMPARE_ORBIT.match, lines) if match]
            signatures = [line for line in lines if line.startswith("Effect signatures: ")]
            if ran and (any(line not in lines for line in TOOLS_COMPARE_HOLD) or orbits != CYCLES_ORBITS
                        or len(signatures) != 1 or not _COMPARE_SIGNATURES.match(signatures[0])
                        or lines.count(TOOLS_OTHER) != 2 or PREVIEW_MACRO not in lines):
                problems.append(f"step {i}: Compare macros reads {lines!r}")
            if not ran and (orbits or signatures or TOOLS_COMPARE_HEAD in lines):
                problems.append(f"step {i}: Compare macros shows a result before it has run on two macros")
            ranking = [word for word in TOOLS_NO_RANKING for line in lines if word in line.lower()]
            if ranking:
                problems.append(f"step {i}: Compare macros ranks: {ranking!r}")
        if name == TOOLS_PROTECTION:
            held = [line for line in lines if line in TOOLS_PROTECTION_LINES]
            if held != (TOOLS_PROTECTION_LINES if ran else []) or (ran and PREVIEW_MACRO not in lines):
                problems.append(f"step {i}: Protection check reads {lines!r}")
    return problems


EXPECT[TOOLS] = expect_tools
IN_SAMPLE_MODE.add(TOOLS)


# B17 (ADR-D01.71; D03-S-14): the Timer's one row. The clause gives the Timer cell "one key to start or pause", and
# the command table has a row for each half; `session.timer.toggle` is the draft row one key can carry (CR-D03-23,
# no key bound). It starts a paused timer and pauses a running one, so it is never refused; the table's two rows
# keep their refusals beside it. The dump's `session.timer` is the cell's: whether it runs, its time and the row its
# own button would run.
TIMER = "d03-b-timer"
TIMER_ROW = "session.timer.toggle"
TIMER_STEPS = ["start", "wait 2000 ms", f"command {TIMER_ROW}", "wait 2500 ms", f"command {TIMER_ROW}", f"command {TIMER_ROW}",
               "command session.timer.stop", f"command {TIMER_ROW}", "command session.timer.start", f"command {TIMER_ROW}"]
# Whether the timer runs after each step.
TIMER_RUNS = [False, False, True, True, False, True, False, True, True, False]
# The step at which a table row is refused, with its reason, and the two reasons the Timer has.
TIMER_REFUSED = {8: "the timer is already running"}
TIMER_REFUSALS = ("the timer is already running", "the timer is already paused")
# The first pause, after the 2.5 second wait: the time that ran is at least two seconds.
TIMER_PAUSED, TIMER_RAN = 4, 2


def timer_seconds(text) -> int | None:
    """A Timer cell's time in seconds (m:ss or h:mm:ss), or None where it is not one."""
    if not isinstance(text, str) or not re.fullmatch(r"(?:\d+:)?\d+:[0-5]\d", text):
        return None
    seconds = 0
    for part in text.split(":"):
        seconds = seconds * 60 + int(part)
    return seconds


def expect_timer_row(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    steps = [dump.get("do") for dump in dumps]
    if steps != TIMER_STEPS:
        return [f"the steps written were {steps}"]
    problems, times = [], []
    for i, (dump, runs) in enumerate(zip(dumps, TIMER_RUNS)):
        timer = (dump.get("session") or {}).get("timer") or {}
        row = "session.timer.stop" if runs else "session.timer.start"
        if timer.get("cell") is not True or timer.get("running") is not runs or timer.get("row") != row:
            problems.append(f"step {i}: the timer should {'run' if runs else 'be paused'}, and is {timer!r}")
        times.append(timer_seconds(timer.get("text")))
        # A refusal is on the status line at the step whose row was refused and at no other: the toggle says
        # nothing, and a timer that changes withdraws its own refusal (the outside review's U-12, 8 December 2026:
        # "the timer is already running" stood beside a paused timer, since the next toggle left it there).
        said = sorted({word for group, text in dump.get("lines") or [] if group == "frame" for word in TIMER_REFUSALS if word in str(text)})
        wanted = sorted({word for at, word in TIMER_REFUSED.items() if at == i})
        if said != wanted:
            problems.append(f"step {i}: the frame says {said!r} of the timer's refusals, not {wanted!r}")
    if None in times:
        problems.append(f"the timer's times do not read: {[(dump.get('session') or {}).get('timer', {}).get('text') for dump in dumps]!r}")
    else:
        if times[:2] != [0, 0]:
            problems.append(f"the timer opens at {times[:2]!r} seconds, not at 0")
        if times[TIMER_PAUSED] < TIMER_RAN:
            problems.append(f"the paused timer shows {times[TIMER_PAUSED]} seconds after a 2.5 second run")
        if any(later < earlier for earlier, later in zip(times, times[1:])):
            problems.append(f"the timer's time went back: {times!r}")
    return problems


EXPECT[TIMER] = expect_timer_row
IN_SAMPLE_MODE.add(TIMER)


def register(run) -> None:
    """Registers the track's expectations in d02_run's tables (run is the d02_run module)."""
    run.EXPECT.update(EXPECT)
    run.ON_FIXTURE.update(ON_FIXTURE)
    run.IN_SAMPLE_MODE.update(IN_SAMPLE_MODE)
