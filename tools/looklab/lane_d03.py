"""ADR-D03 shell (build step A0): the headless check of the tracks' UI on the mounted frame, and its injected faults."""
import re

# The mode mounts the frame once and calls each track's Run once, in track order (app/Entry.cs, D03UiChecks).
CHECKS = (
    ("d03-ui", r"LOOKLAB_D03_UI_PASS tracks=5"),
    # F33 of run 1: every number that a label, a button or a field of the frame draws is whole (app/Live/K2NumbersUi.cs).
    ("k2-numbers", r"LOOKLAB_K2_NUMBERS_PASS sizes=2 numbers=[1-9]\d{3}"),
    # Q3.1: the short names below the icon buttons, driven by a pointer (app/Live/K2NamesUi.cs).
    ("k2-names", r"LOOKLAB_K2_NAMES_PASS names=[1-9]\d{2,}"),
    # K0: a part keeps its text, its caret and the keys wherever the window puts it (app/Live/K0SeatsUi.cs).
    ("k0-seats", r"LOOKLAB_K0_SEATS_PASS rooms=[1-9]\d rebuilds=[1-9]\d{2}"),
    # K0: what lies over the picture of a view has its own presses, and the puzzle has none of them (app/Live/K0OverUi.cs).
    ("k0-over", r"LOOKLAB_K0_OVER_PASS scenes=(?:[89]\d|[1-9]\d{2}) over=[1-9]\d{3}"),
    # K0: the ends of a part's life in the window that no package has to think of (app/Live/K0LifeUi.cs).
    ("k0-life", r"LOOKLAB_K0_LIFE_PASS looked=(?:[89]\d|[1-9]\d{2})"),
    # P4: nothing is ordered, ticked or taken over but by the solver, in the map and the sheet as they stand in the window (app/Live/P4PlanUi.cs).
    ("p4-plan", r"LOOKLAB_P4_PLAN_PASS looked=[3-9]\d states=\d+"),
    # P7: no cell runs and nothing typed goes but by the solver, in the page of cells and the box as they stand in the window (app/Live/P7NotebookUi.cs).
    ("p7-notebook", r"LOOKLAB_P7_NOTEBOOK_PASS looked=[2-9]\d states=\d+"),
    # W4: the sheet before a practice copy, its line, its list and its band, by keys and by a pointer (app/Live/W4CopyUi.cs).
    ("w4-copy", r"LOOKLAB_W4_COPY_PASS looked=(?:[3-9]\d|[1-9]\d{2}) pictures=[1-9]\d"),
    # P5: no press and no key opens a lock unasked, in the part as it stands in its seat (app/Live/P5LocksUi.cs).
    ("p5-locks", r"LOOKLAB_P5_LOCKS_PASS looked=[3-9]\d"),
    # P2: what holds a turn back is said where the hand was, in its view and never under it (app/Live/P2HeldUi.cs).
    ("p2-held", r"LOOKLAB_P2_HELD_PASS looked=[1-9]\d{2}"),
    # P3: the time line and the list of the history, by pointer and by keys, at two sizes (app/Live/P3TreeUi.cs).
    ("p3-tree", r"LOOKLAB_P3_PASS looked=[1-9]\d{2,}"),
    # P6: the shelf of the macros and its pages, by a pointer and by keys; nothing is chosen before a press (app/Live/P6MacrosUi.cs).
    ("p6-macros", r"LOOKLAB_P6_MACROS_PASS looked=[1-9]\d{2,}"),
    # P1: the steps stand in the tab that the layouts open, and the ring takes its turns by Enter (app/Live/AdrP1Ui.cs).
    ("p1-steps", r"LOOKLAB_P1_STEPS_PASS looked=[1-9]\d"),
)
# What depends on how wide a text is runs a second time in the system's faces where the checkout has the packaged ones. GitHub's has
# none, and its other widths found a field that stayed empty (31 December 2026).
FACES = ("k2-numbers", "k2-names")
# The limit of a run is for one that hangs. This one walks every room in every kind of plan and waits for the window to rest after
# each step, about 80 times for a style: with the styles it takes some minutes, and more on GitHub's machines. The others take
# 100, 49 and 68 s on a desk PC, and GitHub's machines need longer: too near to 120 s, or over it.
LONG = {"k0-seats": 600, "k0-over": 600, "k0-life": 600, "p6-macros": 600}


def limit(mode):
    return {"timeout": LONG[mode]} if mode in LONG else {}


# ADR-D03.16 (C14): the Look Lab check of the history outline runs inside the d03-ui mode (track C) and prints its
# result once: the History entries it saw and the pieces the selected entry's outline marked, which is at least one.
ALSO = {
    "d03-ui": (r"LOOKLAB_D03_HISTORY_OUTLINE entries=[1-9]\d* outlined=[1-9]\d*",
               # K2 gap package 7b: the draft's field, its preview key and the narrow preview (app/Live/K2DraftUi.cs).
               r"LOOKLAB_K2_DRAFT_UI_PASS",
               # The one finder and its forms, by keys and clicks (app/Live/D03UiA.cs).
               r"LOOKLAB_K2_FINDER_UI_PASS ctrlk=1 form=1 prereq=1 unified=1 presses=[1-9]\d"),
    # F2, F27 and F32: tooltips; F13, F15 and F22: the docks and the views' feet; the History dock. Every side panel was opened and has words to look at.
    # The keys of the opened orbit's list, a typed name and what floats over the rail (app/Live/K2SmallUi.cs).
    # Every control that the frame can show is in sight at 960x600 (app/Live/K2SightUi.cs).
    "k2-numbers": (r"LOOKLAB_K2_SIGHT_PASS places=[1-9]\d+ controls=[1-9]\d{2,}", r"LOOKLAB_K2_SMALL_PASS", r"LOOKLAB_K2_TIPS_PASS", r"LOOKLAB_K2_DOCKS_PASS", r"LOOKLAB_K2_HISTORY_PASS", r"LOOKLAB_K2_FRAME_PASS", r"LOOKLAB_K2_WORDS_PASS panels=([1-9]\d*)/\1 texts=[1-9]\d* caps=[1-9]\d{2}"),
}
# A track that is not called must fail the count; a host that lets hover select a History entry must fail the
# outline's check. Without the keeper of the numbers the frame shows parts of them. A name without its room is cut.
# A rebuild that lets the keyboard go gives the next key to the puzzle. A part must come home from the
# second window with its selection, and one that comes home unseen leaves the keyboard somewhere. A press that goes by the box of an opening alone is the puzzle's on every button over a view.
FAULTS = (
    ("d03-ui", "d03-track-skipped"),
    ("d03-ui", "d03-history-hover"),
    ("k2-numbers", "k2-numbers-raw"),
    ("k2-names", "k2-names-cut"),
    ("k0-seats", "k0-seats-lost"),
    ("k0-seats", "k0-seats-away"),
    ("k0-over", "k0-over-box"),
    ("k0-life", "k0-life-keys"),
    ("p4-plan", "p4-plan-unasked"),
    ("p7-notebook", "p7-notebook-unasked"),
    ("w4-copy", "w4-copy-remembered"),
    ("p5-locks", "p5-locks-unasked"),
    ("p2-held", "p2-held-over"),
    ("p6-macros", "p6-macros-unasked"),
    ("p1-steps", "p1-steps-drawer"),
)


def run(godot, stage, temporary, env, common, godot_run, failure):
    packaged = False
    for mode, pattern in CHECKS:
        result = godot_run(godot, stage, temporary, env, ["--headless", *common, mode], **limit(mode))
        packaged = packaged or "LOOKLAB_K2_FACES packaged=1" in result.stdout.splitlines()
        if sum(re.fullmatch(pattern, line) is not None for line in result.stdout.splitlines()) != 1:
            raise failure("D03 result missing, repeated or wrong counts: " + mode)
        for also in ALSO.get(mode, ()):
            if sum(re.fullmatch(also, line) is not None for line in result.stdout.splitlines()) != 1:
                raise failure("D03 result missing, repeated or wrong counts: " + mode + " " + also.split(" ")[0])
    for mode, pattern in CHECKS if packaged else ():
        if mode in FACES:
            result = godot_run(godot, stage, temporary, {**env, "LOOKLAB_PACKAGED_FACES": "0"}, ["--headless", *common, mode])
            if sum(re.fullmatch(pattern, line) is not None for line in result.stdout.splitlines()) != 1:
                raise failure("D03 result missing, repeated or wrong counts in the system's faces: " + mode)
    for mode, fault in FAULTS:
        godot_run(godot, stage, temporary, env, ["--headless", *common, mode, fault], expected_failure=fault, **limit(mode))
        print("looklab D03: injected fault rejected: " + fault, flush=True)
    print(f"looklab D03: {len(CHECKS) + sum(len(also) for also in ALSO.values())} headless checks and {len(FAULTS)} injected faults passed", flush=True)
