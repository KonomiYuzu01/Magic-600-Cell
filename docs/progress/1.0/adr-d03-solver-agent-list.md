# ADR-D03 solver-agent list

Items that ADR-D03's solver-agent runs carry, added as other lines hand them over. At D02's freeze the owner put J0's
reach half here (1 December 2026, translated): "Write the program for the coverage part and put it in D03's
solver-agent list, with no quota spent when it runs."

## J0's reach half (ADR-D02 Track J, section 7)

**What it closes.** D02's J0 record reads INCOMPLETE with `reach=not_run`; its driver half passes. A reach pass makes
J0 PASS, and a final reach fail makes it FAIL. The driver, `renderer/shell/track_j.py` (`--draw-names` and
`--reach`), calls no model and no API. The only model cost is the agent writing one key script, plus at most one
revision, inside D03's run.

**Inputs.** The main checkout keeps them under `work/d03-inputs/j0-reach/` (ignored by Git):
- `j0-run2-20261127/`: J0's record, the `--j0` folder;
- `c9-product-20261201T001609Z/`: D02's frozen build, identity `c9-product-7770a2a5f15438bf`, the `--build` folder.

The fixture `work/build/d02-fixtures/wj-ia-300/` is rebuilt with
`python -B renderer/shell/build_d02_fixtures.py --state wj-ia-300`.

**Before the agent starts** (integrator, once, no GPU):
`python -B renderer/shell/track_j.py --draw-names <run>/reach-names.json --j0 <J0 record>`. This draws 30 display
names from the rows J1 runs on `wj-ia-300` and keeps the file's SHA-256 in J0's record.

**What the agent gets and writes.**
- It gets `reach-names.json`, the palette's rows and display names
  (`tools/looklab/data/design/command-rows-d02.json`, `command-labels.json`) and the key map
  (`tools/looklab/data/design/keymap.json`). It never gets the samples, the source, J0's packet or key, defect lists or
  other run folders. This is a later J0 run in the sense of D02-05 (`adr-d02-astra-round-1.md`, "The freeze review"),
  so the agent works where it can read only these files.
- It writes one `{"steps": [...]}` file. Each step is exactly one of `{"chord": KEY}`, `{"text": TEXT}`,
  `{"hold": KEY}`, `{"release": KEY}` or `{"wait_ms": N}`, with at most 400 steps and 120 s of waits in all.
- A name counts only when the palette, opened with its key, lists that one row for the text the script typed, and
  Enter runs it. Rows chosen with arrow keys from a longer list, keys bound directly to a row, and typed lines with "("
  do not count.

**The run** (integrator; one product window of about 40 s, never topmost; read the System log before and after):
`python -B renderer/shell/track_j.py --reach <script> --names <run>/reach-names.json --out <new folder> --j0 <J0 record> --build <build>`.
- A FAIL line lists each missed name with its step and the reason. One revision is allowed: hand back the reasons and,
  if asked, that run's `run/d02-screen.jsonl` dumps, which count against the cap of 12. The revised script runs with a
  new `--out`; a third attempt is refused. An attempt is opened before the window starts, so a run that ends without a
  result still spends it.
- Effort counts against section 7's cap: 2 scripts, 12 dumps, 90 minutes and about 2,000 words.

**What counts as a pass.** `M600_D02_J0_REACH_PASS names=30 reached=30 steps=<n> boundary=0 problems=0`, then J0's
`M600_D02_J0_PASS ... reach=pass driver=pass`. A missed name after the revision, a run problem under the window rules
or a BoundaryLedger count fails it. While the first attempt has failed and the revision is open, J0 reads INCOMPLETE
with `reach=revision`.

**Evidence that the driver works** (actual Windows run, functional only; 1 December 2026, build
`c9-product-7770a2a5f15438bf`, sample mode, `wj-ia-300`, three names): at 01:04 UTC
`M600_D02_J0_REACH_PASS names=3 reached=3 steps=13 boundary=0 problems=0`, and at 01:09 UTC the same line with
`--trial` on the final code. The window was not topmost and kept the foreground. The System log before and after held
no nvlddmkm 14 or 153, Display 4101 or LiveKernelEvent entry.
