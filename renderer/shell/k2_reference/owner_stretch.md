# Owner Calibration and Holdout Stretch (At Most 30 Minutes Total)

This guide is for one short sitting in a disposable copy of the program. It takes
**at most 30 minutes from start to finish, including setup**. You do not need a
command line at any point: a helper starts the program, switches from Part 1 to
Part 2, stops the recording, and runs the check afterwards.

Work at a normal, comfortable pace. If you are tired, stop whenever you like.
A stopped sitting never touches any personal session and never forces a verdict.

**Status note:** The K2 episode recorder (`m600-k2-person-stretch/1`) and its
on-screen recording indicator are not yet wired into the shell. Until that
recorder exists and is rehearsed once in a disposable window, do not treat this
stretch as completed.

## What This Stretch Calibrates (and What Needs an Allowance)

This 30-minute sitting calibrates the **nine simple interaction classes**:

- **Six classes with a published starting range** (at least **5** separate
  episodes each in Part 1, and at least 1 each in Part 2):
  1. `key_prose` -- typing ordinary English prose (including mistakes and deletes)
  2. `key_code` -- typing script code (including mistakes and deletes)
  3. `point` -- moving the pointer to a target
  4. `device_change` -- switching a hand between keyboard and pointer
  5. `routine_prep` -- short routine pauses before a familiar command group
  6. `read_prose` -- reading ordinary English prose pages (never code or puzzle views)
- **Three hand-movement classes with no published range** (at least **19**
  separate episodes each in Part 1, and at least 1 each in Part 2):
  7. `press` -- clicking a button (counted apart from pointing)
  8. `drag` -- dragging a view, slider, or pane
  9. `scroll` -- scrolling a list, script, or preview page

The **seven thinking classes** cannot reach 19 separate episodes in 30 minutes.
They need **owner allowances** set in `time_coefficients.json` before a scored
run (until you set them, they stay `null` and any run using them is judged
`not provable`):

1. `planning`
2. `original_script_design`
3. `debugging`
4. `new_orbit_adaptation`
5. `buffer_end_reasoning`
6. `geometric_comparison`
7. `complicated_preview_inspection`

If a thinking episode happens during Part 1 or Part 2 and takes longer than your
allowance for that class, the holdout check fails (`not provable`).

## Privacy Rules Enforced by the Format

- **Disposable copy only:** The helper launches a disposable copy of the program
  in an explicit scratch folder. Never open a personal session or personal file.
- **No raw keys or text:** Raw key identities and typed characters are never
  stored. Each typing episode keeps only its class (`prose` or `code`), key
  count, and start/end time.
- **Opaque IDs and closed tags:** Event IDs are plain numbers (`e0`, `e1`, ...).
  Panel names, function groups, and orbits (`O00` to `O34`) come from fixed
  public lists. File names and private paths never enter an episode file or a
  verdict report.
- **No pauses patched out:** Excluded spans are not allowed in a person's
  stretch. If you are interrupted, stop and discard that half instead of editing
  the log.

## Schedule (30 Minutes Total, Setup Included)

### Minutes 0-2: Setup (Helper Runs This)
- Helper opens the disposable copy in the scratch folder and confirms the window
  is the disposable copy, not a personal session.
- Helper places a 30-minute timer beside the screen (marked at Minute 15 and
  Minute 28) and has two tiny scratch scripts ready (each with one small planted
  typo or error).
- Helper starts Part 1 recording (`calibration`) and confirms the recording
  indicator is on. You do not open a terminal.

### Minutes 2-15: Part 1 -- Calibration on One Starting Orbit (13 Minutes)
Work naturally on one orbit (for example `O01`). Keep your actions separated so
the helper can verify the repetition checklist below:

- **Minutes 2-5 (Notes and prose):** Read a few short help or preview prose
  pages (`read_prose`, at least 5 separate pages/revisits), write a few short
  plain-English notes (`key_prose`, at least 5 short bursts, including one
  intentional delete and retype), and scroll through the pages (`scroll`).
- **Minutes 5-9 (Short script and edits):** Open the script editor, type a short
  script in at least 5 separate typing bursts (`key_code`, including mistakes
  and deletions), switch between keyboard and pointer (`device_change`, at least
  5 switches), and scroll the editor (`scroll`).
- **Minutes 9-12 (Filter, preview, drag, and click):** Use the piece filter and
  orbit views: move the pointer (`point`, at least 5 moves), click controls
  (`press`, at least 19 clicks across Part 1), drag the view or divider (`drag`,
  at least 19 short drags across Part 1), scroll the preview/library (`scroll`,
  at least 19 scrolls across Part 1), run routine command groups (`routine_prep`,
  at least 5), and commit once.
- **Minutes 12-15 (Fix the first planted error):** Run the first scratch script,
  find its planted error, fix it, and re-run. Leave all edits in the log.

**Part 1 checklist (verified automatically by the helper's check):**
- At least 5 separate episodes each of `key_prose`, `key_code`, `point`,
  `device_change`, `routine_prep`, `read_prose`.
- At least 19 separate episodes each of `press`, `drag`, `scroll`.

### Minute 15: Automatic Switch to Part 2 (Helper Runs This)
- Helper stops Part 1 (freezing the calibration file in the scratch folder; it
  is never edited afterwards) and starts Part 2 (`holdout`) on the **same clock**
  immediately after Part 1 ends.

### Minutes 15-28: Part 2 -- Holdout on a Second, Unseen Orbit (13 Minutes)
Switch to a **different orbit** (for example `O02`) and do a comparable short
task without hurrying:

- **Minutes 15-18:** Read a prose help/preview page and jot a short plain-English
  note for the new orbit (`read_prose`, `key_prose`).
- **Minutes 18-23:** Adapt the short script for the new orbit (`key_code`,
  `device_change`), fix the second planted error, and use the piece filter
  (`point`, `press`, `routine_prep`).
- **Minutes 23-28:** Scroll and drag the views and preview (`scroll`, `drag`),
  inspect the changed preview, commit once, undo it, and redo it.

Every one of the nine simple classes calibrated in Part 1 must occur at least
once in Part 2.

### Minutes 28-30: Finish (Helper Runs This)
- Helper stops Part 2 recording and saves it in the same scratch folder.
- Helper closes the disposable copy of the program. You are finished.
- Later, on their own machine, the helper runs the stretch check with no played
  run (the checker verifies the files, checks every holdout bound, and prints
  `not provable` only because no agent run is attached yet). If any class missed
  its count or the holdout missed, Part 1 is **never refitted**; the stretch is
  recorded as `not provable` and discarded.

## Stopping Early

If you feel tired, lose focus, or hit a bug at any moment:

1. Tell the helper to stop recording.
2. Close the disposable copy of the program.
3. Discard the incomplete half rather than editing or trimming it.

Scored runs using this model always carry the label:
`played by an agent, timed by a model of a person`.
