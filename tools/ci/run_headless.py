"""Run the headless checks of the Windows CI job, one after another.

Each check runs in its own process from the repository root, with a time
limit, and its output is printed as it runs. The run fails if any check
fails or times out. A pass shows only that these headless checks pass on
the runner: it is not Windows/DirectX, input, long-session or performance
evidence (AGENTS.md "Evidence and publishing").

CI has two tiers (owner, 26 November 2026).

The fast tier runs on every pull request and should finish in about 10 to 15
minutes. With --base (or RUN_HEADLESS_BASE, which the workflows set for pull
requests), a pull request whose changes are only Markdown in the documentation
trees below runs the light checks (owner, 3 November 2026). Any other pull
request runs the checks of its changed area: every check except the heavy ones
whose area it does not change (owner, 19 November 2026), and of those, not the
ones whose recorded time on the Windows runner is over FAST_BUDGET_SECONDS;
those wait for the full tier. The mechanics, persistence, process-ownership and
agent-rules checks always run when the change selects them, however long they
take. The Linux workflow runs `cargo test` only for the Rust workspace members
that hold a changed file or are seen to read one, the latter with their
dependents, or the whole workspace when a file of the workspace itself changes
or the reads cannot be derived (rust_packages). The check of the renderer/bridge workspace also runs for
a changed file that its tests read (bridge_reads).

The full tier runs every check. It runs on every push to main, every night,
for a pull request that changes the CI itself or whose diff cannot be read, and
on a manual run with the tier input `full` (the default; --tier or
RUN_HEADLESS_TIER). Nobody waits for it. A manual run with the tier `fast`
selects the checks from the diff against main.

The workflows run the checks as parallel shards: --plan-github gives the mode,
the shard numbers and the Linux jobs, and --shard K/N runs the K-th of N
time-balanced shards.

Usage: python tools/ci/run_headless.py [--list] [--base COMMIT] [--tier fast|full] [--plan | --plan-github]
       [--shard K/N]
"""
from __future__ import annotations

import argparse
import ast
import functools
import json
import math
import os
import re
import subprocess
import sys
import time
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

# Checks that need nothing beyond CPython and NumPy, after LookLab's, which also needs the runner's .NET SDK and
# Node.js. Harness scripts that take a work directory, a URL or a native profile are not tests and are not listed.
CHECKS: list[list[str]] = [
    # LookLab's offline core check: dotnet restores, builds and runs LookLab.Tests in a temporary folder, with no
    # package source and no Godot (the workflow's looklab job runs its headless Godot lane). It snapshots the whole
    # checkout, ignored files included, and fails if anything in it changes while it runs, so it comes first: in its
    # shard it runs before the cargo checks and the renderer core's build, which write into the checkout.
    ["tools/looklab/check.py"],
    ["tools/checkout_bytes.py"],
    ["tools/wiki/lint.py"],
    ["tools/skills/sync.py", "--check"],
    ["tests/test_checkout_bytes.py"],
    ["tests/test_ci_headless.py"],
    # Every derived file of the repository is up to date, and nothing waits for a verdict (tools/ci/renew.py renews them).
    ["tools/ci/renew.py", "--check"],
    ["tests/test_renew.py"],
    ["tests/test_ci_rust_cuts.py"],
    ["tests/test_core.py"],
    ["tests/test_reference_maps.py"],
    ["tests/test_crash.py"],
    ["tests/test_engine_lifecycle.py"],
    ["tests/test_oracle.py"],
    ["tests/test_full_reference_replay.py"],
    ["tests/test_jumbling_differential.py"],
    ["tests/test_jumbling_store.py"],
    ["tests/test_jumbling_j1_replay.py"],
    ["tests/test_jumbling_x1_witness.py"],
    ["tests/test_jumbling_store_j1.py"],
    ["tests/test_jumbling_straddlers.py"],
    ["tests/test_jumbling_leads_repair.py"],
    ["tests/test_jumbling_leads_covers.py"],
    ["tests/test_jumbling_leads_scale.py"],
    ["tests/test_jumbling_nu.py"],
    ["tests/test_jumbling_observations.py"],
    ["tests/test_jumbling_word_check.py"],
    ["tests/test_jumbling_session.py"],
    # J1's public API (JI.52) and the source scan of the harness bindings (LP2, M5).
    ["tests/test_jumbling_api.py"],
    ["tests/test_scramble.py"],
    ["tests/test_piece_filters.py"],
    ["tests/test_frame_preferences.py"],
    ["tests/test_orbit_switch_atomic.py"],
    ["tests/test_v02.py"],
    ["tests/test_log_budget.py"],
    ["tests/test_log_workflow.py"],
    ["tests/test_fixture_respects_locks.py"],
    ["tests/test_debug_cleanup.py"],
    ["tests/test_packaged_engine_command.py"],
    ["tests/test_native_launch_reuse.py"],
    ["tests/test_native_reply_after_commit.py"],
    ["tests/test_native_startup_contract.py"],
    ["tests/test_native_bridge.py"],
    ["tests/test_workflow_windows.py"],
    ["tests/test_experiment_send_outcome.py"],
    ["tests/test_build_identity.py"],
    ["tests/test_print_identity.py"],
    ["tests/test_continuity_04.py"],
    ["tests/test_b412_fixture.py"],
    ["tests/test_b412_summary.py"],
    ["tests/test_turn_probe.py"],
    ["tests/test_renderer_gate.py"],
    ["tests/test_renderer_tools.py"],
    # The product renderer core (C9): provenance digests against the selection evidence and the ABI 3 pin.
    ["tests/test_renderer_core.py"],
    # The C9 acceptance harness: its provenance, its interop layout against the core header and its finalizer.
    ["tests/test_renderer_acceptance.py"],
    # C9's product shell project (renderer/shell): static checks, no build and no launch.
    ["tests/test_renderer_shell.py"],
    # The shared chrome and the shell's ADR-D02 and ADR-D03 lines: static pins and sample data, no build and no
    # launch (ADR-D03 build framework, finding F13).
    ["tests/test_shared_chrome.py"],
    ["tests/test_colour_meanings.py"],
    ["tests/test_check_signs.py"],
    ["tests/test_d02_close.py"],
    ["tests/test_d02_drawing.py"],
    ["tests/test_d02_harness_only.py"],
    ["tests/test_d02_layout.py"],
    ["tests/test_d02_presentmon.py"],
    ["tests/test_d02_research_sample.py"],
    ["tests/test_d02_samples.py"],
    ["tests/test_d02_words.py"],
    ["tests/test_d03_a.py"],
    ["tests/test_d03_b.py"],
    ["tests/test_d03_c.py"],
    ["tests/test_d03_d.py"],
    ["tests/test_d03_e.py"],
    # The owner's items of 1 December 2026 for ADR-D03's build: zoom and pan, windowed mode, the mouse bindings.
    ["tests/test_d03_owner_items.py"],
    # ADR-D03's device sitting runner (tools/perf/d03): its rows against the framework, and its phases with fakes.
    ["tests/test_d03_sitting.py"],
    # Stage 3's scenario catalogue (tools/stage3): whole, up to date with the command table, no outcome without a source.
    ["tests/test_stage3_scenarios.py"],
    # Its player over the real host (S3-05, lane A), with made entries: it says what happened and cannot be talked into green.
    ["tests/test_stage3_player.py"],
    # ADR-D03's gate rows D11, D24 and D13 (gate_d02.py and the PresentMon route): their scripts and workload checks.
    ["tests/test_d03_gate_rows.py"],
    ["tests/test_solve_test.py"],
    # K2's fixed benchmark: tasks, reference scripts, the leak check and the spending guard (renderer/shell/k2_reference).
    ["tests/test_k2_reference.py"],
    # The driver of K2's solver-agent runs, on fakes: no window, network or model.
    ["tests/test_k2_driver.py"],
    ["tests/test_k2_cuts.py"],
    # Reference script rehearsal through the real driver (channel 'script'), on fakes.
    ["tests/test_k2_rehearse.py"],
    # Fault drill for K2's long-unit driver, on fakes: no window, network or model.
    ["tests/test_k2_drill.py"],
    ["tests/test_k2_pictures.py"],
    # The reports on how the program feels: the measures from its own record, and the one list that is worked off.
    ["tests/test_k2_feel.py"],
    ["tests/test_k2_handoff.py"],
    # The solver's start beside the watched one: a verdict on every place that asks which start this is.
    ["tests/test_k2_start.py"],
    # The arrangements of the six styles are what their tool writes from the parts file.
    ["tests/test_style_plans.py"],
    ["tests/test_style_sounds.py"],
    # The plays of the seven styles: every name known, every time within its limit.
    ["tests/test_check_plays.py"],
    # The times of the plays: what is not as smooth as the page is never told as smooth.
    ["tests/test_play_times.py"],
    ["tests/test_walk.py"],
    # The start states of that benchmark, made twice by the shell's host from legal turns (c600-k2-fixtures).
    ["tests/test_k2_fixtures.py"],
    # The hidden states of the Jumbling unit's judge: what one call for a person does and says, on fakes.
    ["tests/test_k2_hidden_states.py"],
    # The readers' hands-on (handson.py), played whole on the fakes of its rehearsal.
    ["tests/test_k2_handson.py"],
    # The C9 measurement tools (charter E2 and E3 timers, PresentMon wrapper, runbook) on synthetic inputs.
    ["tests/test_c9_measure.py"],
    ["tests/test_feature_costs.py"],
    ["tests/test_migration_probes.py"],
    ["tests/test_migration_p2.py"],
    ["tests/test_inventory_check.py"],
    ["tests/test_forecast_guard.py"],
    ["tests/test_agent_rules_sync.py"],
    ["tests/test_codex_review.py"],
    ["tests/test_codex_implement.py"],
    ["tests/test_gemini_call.py"],
    ["tests/test_gcp_run.py"],
    ["tests/test_stop_gate.py"],
    ["tests/test_bootstrap.py"],
    ["tests/test_wiki_lint.py"],
    ["tests/test_workbench.py"],
]

# The language checkers (600 Cell Script). The frozen migration format packet pins files that other work
# edits, among them the agent briefing and docs/progress pages, and every pin mismatch is fatal (FP.1).
_LANGUAGE = "docs/architecture/1.0/language/"
# These read Markdown under the documentation trees below, so a documentation-only pull request runs them too.
LANGUAGE_DOCS_CHECKS: list[list[str]] = [
    [_LANGUAGE + "format-packet/check_vectors.py"],
    [_LANGUAGE + "closure/check_closure.py", "--all"],
    [_LANGUAGE + "closure/check_p7.py", "--all"],
    [_LANGUAGE + "closure/test_checks.py"],
    ["docs/progress/1.0/test_command_table.py"],
]
CHECKS += LANGUAGE_DOCS_CHECKS + [
    [_LANGUAGE + "contract-vectors/check_vectors.py"],
    [_LANGUAGE + "claim-matrix/check_matrix.py"],
    [_LANGUAGE + "kernel-interface/check_annex.py"],
    # The Rust workspace of the language (LP2): cargo test --locked --offline in rust/, without LP5's KN6 checker
    # crate and K2's judge, whose tests run in checks of their own, and in three parts by crate, so that they land on
    # different shards. The judge runs in three parts by its test programs.
    ["tests/test_language_rust.py", "--part", "1"],
    ["tests/test_language_rust.py", "--part", "2"],
    ["tests/test_language_rust.py", "--part", "3"],
    ["tests/test_language_rust_judge.py", "--part", "1"],
    ["tests/test_language_rust_judge.py", "--part", "2"],
    ["tests/test_language_rust_judge.py", "--part", "3"],
    ["tests/test_language_rust_checkers.py"],
    # C9's foreign bridge half and the shell's native host library outside that workspace (CT-RPI-01): cargo test
    # --locked --offline --workspace in renderer/bridge, in five parts, each on a shard of its own in a pull request.
    ["tests/test_render_ffi.py", "--part", "1"],
    ["tests/test_render_ffi.py", "--part", "2"],
    ["tests/test_render_ffi.py", "--part", "3"],
    ["tests/test_render_ffi.py", "--part", "4"],
    ["tests/test_render_ffi.py", "--part", "5"],
    # The renderer core's CPU self-test (S-A2, C9): Visual Studio's C++ tools and the Windows SDK's dxc build the core
    # in an ignored folder under work/build, and its self-test runs the device-free checks. It creates no D3D12 device,
    # so a pass is source and build evidence, not Windows/DirectX evidence; --gpu, --stages and --poses are the owner's.
    ["renderer/core/check_core.py"],
    # The Rust kernel (LP2, M4) replays the frozen oracle cases O01 to O07 and runs the KN2.9 agreement test.
    ["tests/test_kernel_oracle.py"],
    # LP2 conformance tests outside the Rust workspace (chapter 12, section 15.3).
    ["tests/test_format_inventory.py"],
    ["tests/test_error_registry.py"],
    ["tests/test_language_scans.py"],
    # LP6's packaging (K0, K1; LP6-18): the language inventory is current (its setUp runs inventory --check's checks)
    # and the build-record checker refuses an incomplete record or outputs that differ from the build directory. A
    # real release build and its check --record run in the full tier (test_language_package_build.py, over the fast
    # budget by its recorded time below).
    ["tests/test_language_package.py"],
    ["tests/test_language_package_build.py"],
    # LP5's archive import (R0): the Git-blob corpus granted to the c600-archive importer (PS3.10 to PS3.17).
    ["tests/test_lp5_archive.py"],
    # LP6's path B importer end to end (I7): sessions that the 0.4 engine writes, imported by a debug build of
    # c600-import and read back with the frozen reader (F1 to F16, CT-PS3-01 to CT-PS3-06, PS3.9).
    ["tests/test_path_b_import.py"],
    # LP5's fourth acceptance item: every research input of LP5's acceptance tests is archived and unchanged.
    ["tests/test_lp5_acceptance_inputs.py"],
    ["tests/test_source_checkout.py"],
    # The command layer (LP3) drives O01 to O07 through its rows on the command and key routes, with undo and redo.
    ["tests/test_lp3_loop.py"],
    # The 600-cell-Full tool (LP3, C5) replays O01 to O07 on the source route through the host bridge.
    ["tests/test_lp3_source_route.py"],
    # The Rust jumbling candidate (LP2, M5) against J1 through the differential harness (CT-KN2-01 and others).
    ["tests/test_jumbling_rust_candidate.py"],
    # The jumbling oracle route (KN5): J1 against the command layer with Jumble on through the differential harness.
    ["tests/test_jumbling_command_route.py"],
    # Fable's M5 attack leads as tests (LP2): the candidate's refusals, and J1's faults as expected failures.
    ["tests/test_jumbling_rust_attacks.py"],
    # M8's jumbling observations (LP2) against J1: rim_summary, release_check, covers and repair_list.
    ["tests/test_jumbling_rust_m8_observations.py"],
    # M8's levels (LP2) against J1: projections, end tests, gauges and derived values.
    ["tests/test_jumbling_rust_m8_levels.py"],
    # The label invariant nu (LP2, A5) over F2 and F5 against the nu reference: EH-10 and the frame groups.
    ["tests/test_jumbling_rust_nu.py"],
    # The shipped correction catalogue and correction_set_check (LP2, DT-J1 O7 (a)) against the research library: EH-11.
    ["tests/test_jumbling_rust_corrections.py"],
    # The section 15.3 conformance index (LP2, M8): every LP2 test ID with exactly one state.
    ["tests/test_ct_index.py"],
    # The glossary and learning path (LP4-11; EV5.6, EV5.10, EV5.15, EV5.18, overlay OV-3): the term check, diagrams and
    # fixtures, through glossary/build.py --check.
    ["tests/test_glossary.py"],
    # D0's language product documentation (LP6 milestone 2; PHS.34): the generated error catalogue and the links,
    # codes and paths of every page under docs/language/, through tools/language/docs.py --check.
    ["tests/test_language_docs.py"],
]

# The Python tests in tests/ that no check above names, as they were on 1 January 2027 when this list was made: some need a
# native profile, a built package, Qt or the Taste Lab's environment. It says only that no CI run plays them. A new test
# goes into CHECKS or here; tools/ci/renew.py names one that is in neither.
NOT_RUN = frozenset(f"tests/test_{name}.py" for name in """
    browser_ui cell_views color_inspection d03_agent dispositions_check gate_d02_checks gate_row http_boundary
    inspection_focus jumbling_sim mpult_log native_auxiliary_controls native_selection_http native_snapshot
    native_snapshot_cache portable_package recovery_camera tastelab tastelab_bundle tastelab_canary
    tastelab_cards tastelab_clip tastelab_clip_reference tastelab_images tastelab_learn tastelab_licence_sync
    tastelab_publish_bundles tastelab_rate_ui tastelab_rounds tastelab_screen tastelab_sources tastelab_store
    tastelab_sync_public tastelab_tastemap workbench_cli workbench_home workbench_runs workbench_ui
    workbench_watch
""".split())

TIME_LIMIT_SECONDS = 1200
# A check that needs longer, with its own limit. `cargo test` on the whole Rust workspace took 1045 s on the
# Windows runner on 17 November 2026 (main e5cbf494) and about 2250 s on 20 November 2026, and it grows with every
# crate and test file. LP5's checker crate took about 1,800 s of it in a debug build on 24 November 2026, so it
# runs as a check of its own with the same limit. The rest went over that limit on 26 December 2026 and runs in three
# parts since (rust_parts), each with the same limit. K2's judge alone went over it on 2 January 2027 and runs in three
# parts of its own since (crate_parts). The shard job's own limit is 120 minutes.
LONG_CHECK_SECONDS = {
    "tests/test_language_rust.py": 3600,
    "tests/test_language_rust_checkers.py": 3600,
    "tests/test_language_rust_judge.py": 3600,
    "tests/test_render_ffi.py": 3600,  # each of its parts builds the bridge first
    "tests/test_stage3_player.py": 2100,  # it builds the bridge first too
    "tests/test_k2_fixtures.py": 3000,  # the EJ test may take 2100 s, and the rest runs beside it
}
# Extra environment variables passed to a check only in the full tier.
FULL_ONLY_ENV: dict[str, dict[str, str]] = {"tests/test_k2_fixtures.py": {"C600_K2_EJ": "1"}}


def check_env(check: list[str], mode: str, base_env: dict[str, str]) -> dict[str, str]:
    """Environment for `check` in `mode`: full-tier-only checks get their opt-in flags only in full mode."""
    if mode == "full" and check[0] in FULL_ONLY_ENV:
        return base_env | FULL_ONLY_ENV[check[0]]
    return base_env


def time_limit(check: list[str]) -> int:
    """The seconds the runner gives `check` before it stops it."""
    return LONG_CHECK_SECONDS.get(check[0], TIME_LIMIT_SECONDS)


# The checks that read the documentation trees below: the wiki and its lint,
# the agent rules and briefing, the review wrapper, the Stop gate and the
# workbench (status and gallery), the language checkers that read them, plus
# the byte, skills and CI-runner checks.
LIGHT_CHECKS: list[list[str]] = [
    ["tools/checkout_bytes.py"],
    ["tools/wiki/lint.py"],
    ["tools/skills/sync.py", "--check"],
    ["tests/test_checkout_bytes.py"],
    ["tests/test_ci_headless.py"],
    ["tools/ci/renew.py", "--check"],
    ["tests/test_renew.py"],
    ["tests/test_agent_rules_sync.py"],
    ["tests/test_codex_review.py"],
    ["tests/test_stop_gate.py"],
    ["tests/test_wiki_lint.py"],
    ["tests/test_workbench.py"],
    ["tests/test_stage3_scenarios.py"],  # it reads its page, the frameworks and the gap list in docs/progress/
    *LANGUAGE_DOCS_CHECKS,
]

# Markdown under these trees may run the light checks only.
DOCS_ONLY_TREES = ("docs/wiki/", "docs/development-guide/", "docs/progress/")
# Markdown inside those trees that a full check reads (audited 3 November 2026).
FULL_CHECK_DOCS = (
    "docs/progress/1.0/jumbling-midstage.md",  # tests/test_jumbling_word_check.py
    "docs/progress/1.0/packets/renderer/",     # tests/test_renderer_tools.py
    "docs/progress/1.0/inventory/",            # tests/test_inventory_check.py
    "docs/progress/1.0/dispositions/",         # next to the inventory checker's inputs
)
_PATH_LITERAL = re.compile(r"""['"]([A-Za-z0-9_.\-]+(?:/[A-Za-z0-9_.\-]+)+/?)['"]""")

# The heavy checks and the areas whose change makes a pull request run them (owner, 19 November 2026: no
# pull request waits for them; every push to main and the nightly run run them all). A check's own file
# always counts. An entry ending in "/" is a tree, any other entry one file.
_J1 = ("research/jumbling/", "assets/", "core.py")  # the Python jumbling reference J1 and the model it reads
_RUST = ("rust/",)  # the Rust workspace of the language
HEAVY_AREAS: dict[str, tuple[str, ...]] = {
    **{f"tests/test_jumbling_{name}.py": _J1 for name in (
        "store_j1", "j1_replay", "x1_witness", "observations", "nu", "straddlers",
        "leads_repair", "leads_covers", "leads_scale")},
    "tests/test_jumbling_word_check.py": _J1 + ("docs/progress/1.0/jumbling-midstage.md",),
    "tests/test_language_rust.py": _RUST,
    "tests/test_language_package_build.py": _RUST + ("tools/release/",),
    "tests/test_language_rust_checkers.py": _RUST,
    "tests/test_language_rust_judge.py": _RUST,
    # The long test program that the Linux shards cut by its tests' names (tools/ci/linux_rust_timings.json).
    "tests/test_ci_rust_cuts.py": ("rust/c600-checkers/", "tools/ci/"),
    # LP6's path B driver: the importer in the Rust workspace, the 0.4 engine and model that write its sessions, and
    # the frozen reader that reads the packages back.
    "tests/test_path_b_import.py": _RUST + ("assets/", "core.py", "session.py", "session_lock.py", "log_io.py",
                                            "docs/architecture/1.0/language/format-packet/"),
    **{f"tests/test_jumbling_{name}.py": _RUST + _J1 for name in (
        "rust_candidate", "command_route", "rust_attacks", "rust_m8_observations", "rust_m8_levels",
        "rust_nu", "rust_corrections")},
    # The renderer's two native halves and LookLab: their own trees, the header and crates they build against, and the
    # model, fixtures and inputs they read when they run.
    "tests/test_render_ffi.py": ("renderer/bridge/", "renderer/core/include/", "research/jumbling/fixtures/",
                                 "assets/") + _RUST,
    "tests/test_stage3_player.py": ("renderer/bridge/", "tools/stage3/", "docs/progress/1.0/stage3-scenarios.json",
                                    "docs/progress/1.0/command-table.json"),
    "tests/test_k2_fixtures.py": ("renderer/bridge/", "renderer/shell/k2_reference/", "research/jumbling/fixtures/",
                                  "assets/", "docs/progress/1.0/command-table.json",
                                  "tools/looklab/data/design/command-labels.json") + _RUST,
    "renderer/core/check_core.py": ("renderer/core/", "assets/", "work/experiments/renderer-sb/",
                                    "work/experiments/renderer-wj/", "research/jumbling/fixtures/"),
    "tools/looklab/check.py": ("tools/looklab/", "tools/tastelab/", "assets/", "docs/progress/1.0/command-table.json",
                               "work/experiments/renderer-sb/"),
}
# A crate also reads files outside its own tree: it compiles some in (include_str!, include_bytes!), and its code and
# tests open others at run time. A change of such a file selects the crate. The reads are derived from the sources:
# - every include_str!, include_bytes! and include! of a literal path, resolved against the source file;
# - every string literal that spells a path from the repository's root, with or without leading "../", and every
#   chain of .join("...") or .push("..."); one that starts with "../" also counts from the crate and the source file.
#   A literal of two or more segments also counts for the files under it, and so does the part before a "{" in a
#   format! string. A literal that names a MANIFEST.json counts for its folder;
# - the same in a file that a source takes in with #[path] or include!, on behalf of that source;
# - the strings of a .json file that a source includes, or names by a literal path inside its crate;
# - a .py file that a source names, with the repository modules that it imports, followed to the end; and what the
#   Python snippets in Rust strings import, from the table _PYTHON_SNIPPETS.
# A literal of one segment counts for that one file only: "research", "docs", "tools" and "work" are also folder names
# inside a session and field names. So the one folder of one segment that a crate reads whole, the model's, is listed
# below.
# Not seen: a path that is put together from variables, a folder named by one segment (c600-docs reads every crate's
# .6cs through "rust"), and paths named in data that is not JSON. The full tier on main runs everything and catches
# those after the merge. A source, manifest or tree that cannot be read selects the whole workspace.
_WHOLE_FOLDERS = ("assets",)
# Comments (group 1), raw strings (3), strings (4) and character literals of Rust source. A string is matched whole, so
# "//" inside one starts no comment.
_RUST_TOKEN = re.compile(
    r"""(?=[/"'br])(?:(//[^\n]*|/\*.*?\*/)|\bb?r(\#*)"(.*?)"\2|"((?:[^"\\]|\\.)*)"|'(?:\\[^'\n]+|[^\\'\n])')""", re.DOTALL)
_INCLUDED = re.compile(r'\binclude(?:_str|_bytes)?!\s*\(\s*"([^"\n]+)"')
_TAKEN_IN = re.compile(r'(?:\binclude!\s*\(\s*|#\[path\s*=\s*)"([^"\n]+\.rs)"')
_JOINED = re.compile(r'(?:\.\s*(?:join|push)\(\s*"[^"\n]*"\s*\)\s*){2,}')
_QUOTED = re.compile(r'"([^"\n]*)"')
# A crate's folders whose sources only its own tests, examples and benchmarks build: no other crate sees what they read.
_OWN_TARGETS = ("tests", "examples", "benches")
# The Rust sources that start Python, with the repository scripts that their snippets import.
_PYTHON_SNIPPETS: dict[str, tuple[str, ...]] = {
    "rust/c600-overlay/tests/kernel.rs": ("renderer/shell/build_product.py",),
    "rust/c600-migrate/tests/convert.rs": (),  # its snippet imports the standard library only
    # Its script plays the real host beside the driver's record.
    "rust/c600-k2-judge/tests/joint/mod.rs": ("renderer/bridge/host/tests/evidence/joint.py",
                                              "renderer/shell/k2_reference/private_record.py"),
}
# A folder or script that a Python source spells, as in ROOT / "renderer" / "acceptance".
_PY_CHAIN = re.compile(r'''(?:/\s*["'][\w.-]+["']\s*)+''')
# The Windows check that runs the tests of the second workspace, renderer/bridge.
_BRIDGE_CHECK = "tests/test_render_ffi.py"


def _path_entry(literal: str) -> str:
    """The repository path that a string literal may spell, or "" if it spells none."""
    head, brace, _ = literal.partition("{")
    if brace:
        head = head.rpartition("/")[0]
    entry = re.sub(r"^(?:\.{0,2}/)+", "", head).rstrip("/")
    if entry.endswith("MANIFEST.json"):
        entry = entry.rpartition("/")[0] or entry
    return entry


class Unreadable(Exception):
    """Something the selection has to read cannot be read, so it cannot tell what to leave out."""


def _text(path: Path) -> str:
    try:
        return path.read_text(encoding="utf-8")
    except (OSError, UnicodeError) as error:
        raise Unreadable(f"{path.name} in {path.parent.name}/ cannot be read ({type(error).__name__})") from error


@functools.lru_cache(maxsize=None)
def _imported(script: Path, root: Path) -> frozenset[Path]:
    """Where the repository modules that a Python script imports or names by path can be: every candidate place,
    whether a file is there or not, so that a renamed or deleted module is noticed."""
    text = _text(script)
    try:
        tree = ast.parse(text)
    except (SyntaxError, ValueError) as error:
        raise Unreadable(f"{script.name} is not Python that can be parsed") from error
    around = [folder for folder in script.parents if folder.is_relative_to(root)]
    chains = ["/".join(re.findall(r"[\w.-]+", chain)) for chain in _PY_CHAIN.findall(text)]
    folders = around + [base / chain for chain in chains for base in (root, script.parent)]
    places = {base / chain for chain in chains if chain.endswith(".py") for base in (root, script.parent)}
    for node in ast.walk(tree):
        if not isinstance(node, (ast.Import, ast.ImportFrom)):
            continue
        level = getattr(node, "level", 0)
        module = getattr(node, "module", None)
        names = [alias.name for alias in node.names]
        if isinstance(node, ast.ImportFrom):
            names = [f"{module}.{name}" for name in names] if module else names
        for parts in (name.split(".") for name in names):
            for count in range(1, len(parts) + 1):
                for folder in ([script.parents[level - 1]] if level else folders):
                    places.add(folder.joinpath(*parts[:count - 1], parts[count - 1] + ".py"))
                    places.add(folder.joinpath(*parts[:count], "__init__.py"))
    return frozenset(Path(os.path.normpath(place)) for place in places)


def _python_closure(script: Path, root: Path) -> set[str]:
    """A repository script and everything it imports, followed to the end, as repository paths."""
    pending, seen = [script], {script}
    while pending:
        place = pending.pop()
        if place.is_file():
            new = _imported(place, root) - seen
            pending += new
            seen |= new
    return {place.relative_to(root).as_posix() for place in seen if place.is_relative_to(root)}


@functools.lru_cache(maxsize=None)
def _file_reads(source: Path, root: Path) -> tuple[frozenset[str], tuple[Path, ...]]:
    """The paths one Rust source file reads, and the source files it takes in."""
    text = _text(source)
    literals: list[str] = []

    def keep(match: re.Match) -> str:
        if match.group(1):
            return " "
        literals.extend(value for value in match.group(3, 4) if value is not None)
        return match.group(0)

    code = _RUST_TOKEN.sub(keep, text)
    literals += ["/".join(_QUOTED.findall(chain)) for chain in _JOINED.findall(code)]
    crate = next((folder for folder in source.parents if (folder / "Cargo.toml").is_file()), source.parent)
    entries = {_path_entry(literal) for literal in literals}
    places: set[Path] = set()  # what the source names by a path relative to itself or its crate
    data: set[Path] = set()
    # Most sources take nothing in; the word test is far cheaper than the two searches.
    for included in _INCLUDED.findall(code) if "include" in code else ():
        places.add(Path(os.path.normpath(source.parent / included)))
        data.add(Path(os.path.normpath(source.parent / included)))
    for literal in literals:
        if literal.startswith("../"):
            places.update(Path(os.path.normpath(base / literal)) for base in (crate, source.parent))
        if literal.endswith(".json") and "{" not in literal:
            near = (Path(os.path.normpath(base / literal)) for base in (crate, crate / "tests", source.parent, root))
            data.update(place for place in near if place.is_relative_to(crate))
    entries.update(place.relative_to(root).as_posix() for place in places if place.is_relative_to(root))
    for place in data:
        if place.suffix == ".json" and place.is_file():
            entries.update(_path_entry(value) for value in _QUOTED.findall(_text(place)))
    scripts = {entry for entry in entries if entry.endswith(".py")}
    if source.is_relative_to(root):
        scripts.update(_PYTHON_SNIPPETS.get(source.relative_to(root).as_posix(), ()))
    for script in scripts:
        entries |= _python_closure(root / script, root)
    names = _TAKEN_IN.findall(code) if "include!" in code or "#[path" in code else []
    taken = tuple(Path(os.path.normpath(source.parent / name)) for name in names)
    return frozenset(entries - {""}), taken


def _keys(path: str) -> set[str]:
    """The entries that count for `path`: itself, and each folder above it that an entry may stand for."""
    parts = path.split("/")
    above = ("/".join(parts[:count]) for count in range(1, len(parts)))
    return {path} | {folder for folder in above if "/" in folder or folder in _WHOLE_FOLDERS}


def reading_sources(changed: list[str], tree: str, root: Path = ROOT) -> tuple[tuple[str, str], ...]:
    """(source, path) for every Rust source file under `tree` that reads one of the `changed` paths, itself or through
    a file it takes in. Raises Unreadable."""
    return _search(tuple(changed), tree, Path(os.path.abspath(root))) if changed else ()


def _refuse(error: OSError) -> None:
    raise Unreadable(f"a folder cannot be listed ({type(error).__name__})") from error


# One plan asks the same question more than once, for the gate of the Linux jobs and again for their packages.
@functools.lru_cache(maxsize=None)
def _search(changed: tuple[str, ...], tree: str, root: Path) -> tuple[tuple[str, str], ...]:
    if not (root / tree).is_dir():
        raise Unreadable(f"the tree {tree}/ is missing")
    keys = {path: _keys(path) for path in changed}
    found: list[tuple[str, str]] = []
    for directory, subdirectories, names in os.walk(root / tree, onerror=_refuse):
        subdirectories[:] = [name for name in subdirectories if name not in ("target", "vendor")]
        for name in names:
            if not name.endswith(".rs"):
                continue
            source = Path(directory, name)
            pending, seen, entries = [source], {source}, set()
            while pending:
                reads, taken = _file_reads(pending.pop(), root)
                entries |= reads
                new = [other for other in taken if other not in seen]
                pending += new
                seen.update(new)
            found += [(source.relative_to(root).as_posix(), path) for path in changed if keys[path] & entries]
    return tuple(sorted(found))


def linked_crates(root: Path = ROOT) -> set[str]:
    """The directories of the crates under rust/ that renderer/bridge builds, from the manifests' path dependencies:
    every dependency of its own crates, then the normal and build dependencies of each crate reached. Raises
    Unreadable."""
    root = Path(os.path.abspath(root))
    bridge = root / "renderer" / "bridge"
    pending = [(manifest.parent, True) for manifest in (bridge / "Cargo.toml", *bridge.glob("*/Cargo.toml"))]
    seen: set[Path] = set()
    while pending:
        place, own = pending.pop()
        try:
            manifest = tomllib.loads(_text(place / "Cargo.toml"))
        except ValueError as error:
            raise Unreadable(f"the manifest in {place.name}/ is not TOML") from error
        kinds = ("dependencies", "build-dependencies") + (("dev-dependencies",) if own else ())
        for table in (manifest, *manifest.get("target", {}).values()):
            for kind in kinds:
                for dependency in table.get(kind, {}).values():
                    if isinstance(dependency, dict) and "path" in dependency:
                        other = Path(os.path.normpath(place / dependency["path"]))
                        if other not in seen and other.is_relative_to(root / "rust"):
                            seen.add(other)
                            pending.append((other, False))
    return {place.relative_to(root).as_posix() + "/" for place in seen}


def bridge_reads(changed: list[str], root: Path = ROOT) -> bool:
    """True if the tests of renderer/bridge read a changed file outside rust/: through its own sources, or through the
    sources of the language's crates that it builds (their tests are not built there)."""
    return _bridge_reads(tuple(path for path in changed if not path.startswith("rust/")), root)


# Cached so that the parts of the bridge's check ask once, and a failure is printed once.
@functools.lru_cache(maxsize=None)
def _bridge_reads(outside: tuple[str, ...], root: Path) -> bool:
    try:
        if reading_sources(list(outside), "renderer/bridge", root):
            return True
        found = reading_sources(list(outside), "rust", root)
        return any(source.startswith(crate) and source[len(crate):].split("/")[0] not in _OWN_TARGETS
                   for crate in (linked_crates(root) if found else ()) for source, _ in found)
    except Unreadable as why:
        print(f"renderer/bridge tests are selected: {why}", file=sys.stderr)
        return True


# A change under these trees changes the CI itself and runs every check. The times of the Linux parts change nothing of
# what runs: they only deal the same programs out to the runners (rust_shards), and tests/test_ci_headless.py checks them.
CI_TREES = ("tools/ci/", ".github/")
CI_TIMES = frozenset({"tools/ci/linux_rust_timings.json"})


def _in(path: str, entry: str) -> bool:
    return path == entry or (entry.endswith("/") and path.startswith(entry))


def heavy_check_runs(check: str, changed: list[str]) -> bool:
    """True if a pull request that changes `changed` runs the heavy check `check`."""
    areas = (check,) + HEAVY_AREAS[check]
    if any(_in(path, entry) for path in changed for entry in areas):
        return True
    return check == _BRIDGE_CHECK and bridge_reads(changed)


def changed_files(base: str, root: Path = ROOT) -> list[str] | None:
    """Paths changed from the merge base of base and HEAD, or None if git cannot say."""
    if not base:
        return None
    try:
        merge_base = subprocess.run(["git", "merge-base", base, "HEAD"], cwd=root, check=True,
                                    capture_output=True, text=True).stdout.strip()
        out = subprocess.run(["git", "diff", "--name-only", "--no-renames", "-z", merge_base, "HEAD"],
                             cwd=root, check=True, capture_output=True).stdout
    except (OSError, subprocess.CalledProcessError):
        return None
    names = [name for name in out.decode("utf-8", "surrogateescape").split("\0") if name]
    return names or None


def full_check_literals(root: Path = ROOT) -> set[str]:
    """Repository paths written as string literals in the full checks (a guard for new readers)."""
    light = {check[0] for check in LIGHT_CHECKS}
    literals: set[str] = set()
    for check in CHECKS:
        if check[0] in light:
            continue
        try:
            text = (root / check[0]).read_text(encoding="utf-8")
        except OSError:
            continue
        literals.update(match.rstrip("/") for match in _PATH_LITERAL.findall(text))
    return literals


def select_checks(changed: list[str] | None, literals: set[str]) -> tuple[str, str, list[list[str]]]:
    """Return (mode, reason, checks) for the changed paths."""
    if not changed:
        return "full", "no pull-request diff", CHECKS
    for path in changed:
        if path.startswith(CI_TREES) and path not in CI_TIMES:
            return "full", f"{path} changes the CI", CHECKS
    for path in changed:
        reason = ""
        if not path.endswith(".md") or not path.startswith(DOCS_ONLY_TREES):
            reason = f"{path} is not Markdown in a documentation tree"
        elif any(_in(path, entry) for entry in FULL_CHECK_DOCS):
            reason = f"{path} is read by a full check"
        elif any(path == literal or path.startswith(literal + "/") for literal in literals):
            reason = f"{path} is named in a full check"
        if reason:
            checks = [c for c in CHECKS if c[0] not in HEAVY_AREAS or heavy_check_runs(c[0], changed)]
            left = len(CHECKS) - len(checks)
            return "pr", f"{reason}; {left} heavy check(s) outside the changed area run in the full tier", checks
    return "docs-only", f"{len(changed)} changed Markdown file(s) in the documentation trees", LIGHT_CHECKS


# The tier of a run: "full" runs every check, "fast" (or no tier) selects the checks from the diff against the base.
TIERS = ("fast", "full")
# A manual fast run has no pull-request base, so it compares the branch with main.
DISPATCH_BASE = "origin/main"


def plan_base(tier: str, base: str) -> str:
    """The commit the selection diffs against: none for the full tier (every check), main for a manual fast run
    without a base, otherwise the pull request's base (empty on a push or the nightly run: every check)."""
    if tier == "full":
        return ""
    if tier == "fast" and not base:
        return DISPATCH_BASE
    return base


# Seconds per check on the Windows runner, used to balance the parallel shards, where a check not listed counts as
# DEFAULT_SECONDS, and to choose the checks that the fast tier defers (FAST_BUDGET_SECONDS). A check that runs in parts
# may have a time for a part, under the part's whole command. Unmarked times come from
# the full run on main of 3 November 2026; "median" marks the median of the five full runs on main of 27 to 30 November
# 2026 (runs 45924562777, 46093329629, 46155476016, 46203033422 and 46328812291), and estimates say so.
SECONDS = {
    "tests/test_language_package_build.py": 292,  # the full run of 1 January 2027, as all "1 January" below
    "tests/test_jumbling_store_j1.py": 871, "tests/test_jumbling_j1_replay.py": 625,  # 1 and 2 January
    "tests/test_jumbling_x1_witness.py": 559, "tests/test_jumbling_observations.py": 249,
    "tests/test_jumbling_nu.py": 241, "tests/test_jumbling_straddlers.py": 172,
    "tests/test_jumbling_leads_repair.py": 165, "tests/test_jumbling_leads_covers.py": 150,
    "tests/test_jumbling_leads_scale.py": 124, "tests/test_jumbling_word_check.py": 104,
    "tests/test_full_reference_replay.py": 74, "tests/test_codex_implement.py": 63,
    "tests/test_workbench.py": 59, "tests/test_jumbling_session.py": 55,
    "tests/test_feature_costs.py": 38, "tests/test_renderer_gate.py": 33,
    "tests/test_turn_probe.py": 31, "tests/test_workflow_windows.py": 28,
    "tests/test_engine_lifecycle.py": 27, "tests/test_native_bridge.py": 19,
    "tests/test_stop_gate.py": 16, "tests/test_checkout_bytes.py": 15,
    "tests/test_print_identity.py": 14, "tests/test_b412_fixture.py": 13,
    "tests/test_log_workflow.py": 13, "tests/test_core.py": 12,
    # The full run of 2 January 2027, as the times of test_render_ffi.py below.
    "tests/test_language_rust.py --part 1": 1539, "tests/test_language_rust.py --part 2": 1003,
    "tests/test_language_rust.py --part 3": 1443,
    # Estimates until a CI run measures them: a third of 3,400 s of tests (WINDOWS_JUDGE_SECONDS) and a build of 180 s.
    "tests/test_language_rust_judge.py --part 1": 1340, "tests/test_language_rust_judge.py --part 2": 1340,
    "tests/test_language_rust_judge.py --part 3": 1340,
    # The checker crate on its own took 964 to 2052 s.
    "tests/test_language_rust_checkers.py": 1350,
    "tests/test_ci_rust_cuts.py": 240,  # an estimate: one cold debug build of the checker crate
    "tests/test_kernel_oracle.py": 90,  # an estimate until a CI run measures it
    "tests/test_oracle.py": 35,  # an estimate: 28 to 30 s locally since the invalid-recipe family
    "tests/test_lp3_loop.py": 120,  # an estimate until a CI run measures it
    "tests/test_lp3_source_route.py": 413,  # 2 January 2027 (244 s as a median before), so the fast tier defers it
    "tests/test_jumbling_rust_candidate.py": 420,  # an estimate until a CI run measures it
    "tests/test_jumbling_command_route.py": 88,  # median (the estimate was 240 s), so the fast tier runs it
    "tests/test_jumbling_rust_attacks.py": 15,  # median: 14.5 s
    "tests/test_jumbling_rust_m8_observations.py": 322,  # median
    "tests/test_jumbling_rust_m8_levels.py": 250,  # an estimate: about 170 s locally with a warm release build
    "tests/test_jumbling_rust_nu.py": 80,  # an estimate: about 40 s locally with a warm release build
    "tests/test_jumbling_rust_corrections.py": 300,  # an estimate: about 165 s locally with a warm release build
    "tests/test_k2_cuts.py": 15,  # an estimate: 15 s locally
    "tests/test_k2_drill.py": 55,  # an estimate: 52 s locally beside other builds; the whole drill (k2_drill.py) is no part of CI
    "tests/test_k2_driver.py": 143, "tests/test_k2_reference.py": 66,  # 1 January
    "tests/test_k2_rehearse.py": 175,  # 191 s on 1 January; it stays in the fast tier
    "docs/architecture/1.0/language/claim-matrix/check_matrix.py": 59,
    "tests/test_k2_fixtures.py": 1755,  # full tier: 12-word release replay + 3 visible and 1 height-8 EJ sessions
    "tests/test_lp5_archive.py": 150,  # an estimate: about 90 s locally with a warm release build
    # An estimate: three times its 44 s on the owner's machine with a cold debug build on 1 December 2026.
    "tests/test_path_b_import.py": 135,
    # The parts are even by the number of their tests (tests/test_render_ffi.py), so they grow together.
    "tests/test_render_ffi.py --part 1": 1085, "tests/test_render_ffi.py --part 2": 1931,
    "tests/test_render_ffi.py --part 3": 1347, "tests/test_render_ffi.py --part 4": 1322,
    "tests/test_render_ffi.py --part 5": 1314,
    "tests/test_stage3_player.py": 400,  # an estimate until a CI run measures it: that build, and about a minute of play
    # Estimates until a CI run measures them: three times their time on the owner's machine on 30 November 2026, the
    # ratio test_render_ffi.py showed that day (58 s there, 172 s on the runner). The core's self-test took
    # 53 s there, and LookLab's core check 111 s.
    "renderer/core/check_core.py": 160,
    "tools/looklab/check.py": 330,
}
DEFAULT_SECONDS = 5
# Parallel Windows jobs for a full run. With five the slowest one took 86 minutes (1 January 2027) although the checks sum up
# to 322; the longest check (tests/test_k2_fixtures.py, 29 minutes) bounds the gain, so more than ten bring little.
FULL_SHARDS = 10

# The fast tier's budget per check (owner, 26 November 2026): in pr mode a selected check whose recorded time above
# exceeds it waits for the full tier, so no fast check holds a shard for more than three minutes. A check with no
# recorded time stays in the fast tier. The budget no longer lies in a gap of the measured times: on the full runs on
# main of 27 to 30 November 2026, render_ffi (172 s then) sat just under it and rust_corrections (182 s) and
# m8_levels (187 s) just over it, so a slower runner or a few more tests can move such a check across it.
FAST_BUDGET_SECONDS = 180
# Checks that run on every change that selects them, however long they take: the mechanics and persistence checks,
# the process-ownership check and the agent-rules checks, and the bridge's tests, which are the tests of the changed Rust
# crates there (AGENTS.md "Verification").
PER_CHANGE_CHECKS = frozenset({
    "tests/test_core.py", "tests/test_reference_maps.py", "tests/test_crash.py", "tests/test_engine_lifecycle.py",
    "tests/test_agent_rules_sync.py", "tests/test_codex_review.py", "tests/test_stop_gate.py",
    "tests/test_bootstrap.py", "tests/test_wiki_lint.py", "tests/test_workbench.py", "tests/test_render_ffi.py",
})


def seconds_of(check: list[str], unknown: float = DEFAULT_SECONDS) -> float:
    """The recorded time of `check`: of its whole command, else of its script."""
    return SECONDS.get(" ".join(check), SECONDS.get(check[0], unknown))


def defer_slow(checks: list[list[str]]) -> tuple[list[list[str]], list[list[str]]]:
    """Split checks into (fast, deferred), each in list order: a check recorded over FAST_BUDGET_SECONDS is
    deferred to the full tier unless it is a per-change check."""
    fast: list[list[str]] = []
    deferred: list[list[str]] = []
    for check in checks:
        slow = seconds_of(check, 0) > FAST_BUDGET_SECONDS and check[0] not in PER_CHANGE_CHECKS
        (deferred if slow else fast).append(check)
    return fast, deferred


def plan(changed: list[str] | None, literals: set[str]) -> tuple[str, str, list[list[str]], list[list[str]]]:
    """Return (mode, reason, checks, deferred): the path selection, then in pr mode the fast tier's deferral."""
    mode, reason, checks = select_checks(changed, literals)
    if mode != "pr":
        return mode, reason, checks, []
    checks, deferred = defer_slow(checks)
    if deferred:
        reason += f"; {len(deferred)} check(s) over {FAST_BUDGET_SECONDS} s deferred to the full tier"
    return mode, reason, checks, deferred


# Package names and Cargo target names that may go on a cargo command line; none can be read as an option.
_PACKAGE_NAME = re.compile(r"[A-Za-z0-9_][A-Za-z0-9_-]*")
# Test-name filter tokens for cutting a long test program into complementary halves. A test's name has no hyphen, and a
# token that starts with one would be an option of the test program.
_TEST_FILTER = re.compile(r"[A-Za-z0-9_][A-Za-z0-9_:]*")
# The Linux workflow's J1 comparisons: one job per selected check of this form.
_J1_COMPARISON = re.compile(r"tests/test_jumbling_rust_(.+)\.py")

# Recorded Linux Rust test times used to cut the selected crates into time-balanced shards.
LINUX_RUST_TIMINGS_PATH = Path(__file__).resolve().with_name("linux_rust_timings.json")
# Target test-execution budget per Linux Rust shard (seconds), leaving 3 to 4 minutes for compiling within 15 minutes.
RUST_SHARD_BUDGET_SECONDS = 480.0
# Default weights when a crate or test program has no recorded time (it still runs, placed by rule).
DEFAULT_RUST_CRATE_SECONDS = 15.0
DEFAULT_RUST_PROGRAM_SECONDS = 5.0


def load_linux_rust_timings(path: Path = LINUX_RUST_TIMINGS_PATH) -> dict:
    """Recorded Linux Rust test times next to this tool, or an empty mapping if the file is absent or not usable."""
    try:
        return checked_timings(json.loads(path.read_text(encoding="utf-8")))
    except (OSError, ValueError, RecursionError):
        return {}


def checked_timings(data: object) -> dict:
    """`data` if every recorded time in it is a number of seconds from 0 to a day, or an empty mapping. The times only
    balance the shards, so without them every test still runs."""
    def seconds(value: object) -> bool:
        return isinstance(value, (int, float)) and not isinstance(value, bool) and 0 <= value <= 86400

    if not isinstance(data, dict):
        return {}
    crates, programs = data.get("crates", {}), data.get("programs", {})
    if not isinstance(crates, dict) or not isinstance(programs, dict):
        return {}
    tables = [crates, *programs.values(), {"compile": data.get("compile_seconds", 0)}]
    if not all(isinstance(table, dict) and all(map(seconds, table.values())) for table in tables):
        return {}
    return data


def rust_workspace(root: Path = ROOT) -> dict[str, dict] | None:
    """{member directory: its package} of the Rust workspace as Cargo itself lists it (`cargo metadata`; path
    dependencies that Cargo adds to the members by itself are in it), or None if Cargo cannot say or names a package or
    a place that this tool does not know how to select. It reads manifests only: no dependency, no network, no build."""
    try:
        done = subprocess.run(["cargo", "metadata", "--no-deps", "--offline", "--format-version", "1"],
                              cwd=root / "rust", capture_output=True, timeout=120)
        if done.returncode != 0:
            return None
        data = json.loads(done.stdout.decode("utf-8"))
        members: dict[str, dict] = {}
        for package in data["packages"]:
            place = Path(package["manifest_path"]).parent.relative_to(data["workspace_root"]).as_posix()
            if place == "." or not _PACKAGE_NAME.fullmatch(package["name"]):
                return None
            members[f"rust/{place}/"] = package
    except (OSError, subprocess.SubprocessError, ValueError, KeyError, TypeError):
        return None
    return members or None


_LIBRARY_KINDS = frozenset({"lib", "rlib", "dylib", "cdylib", "staticlib", "proc-macro"})


def rust_crate_targets(package: dict) -> dict | None:
    """What `cargo test` runs of one crate, from Cargo's own list of its targets: `lib` (its unit tests), `bins` (its
    programs' unit tests), `doc` (doc tests) and the sorted integration `tests`. None if the crate must stay whole, since
    only Cargo's own selection is then sure to be complete: it has an example or a benchmark, a target that needs a
    feature or is left out of a plain run, or an unusual name."""
    targets: dict = {"lib": False, "bins": False, "doc": False, "tests": []}
    try:
        for target in package["targets"]:
            kinds = set(target["kind"])
            if kinds == {"custom-build"}:
                continue
            if target.get("required-features") or not target["test"]:
                return None
            if kinds <= _LIBRARY_KINDS:
                targets["lib"], targets["doc"] = True, bool(target["doctest"])
            elif kinds == {"bin"}:
                targets["bins"] = True
            elif kinds == {"test"} and _PACKAGE_NAME.fullmatch(target["name"]):
                targets["tests"].append(target["name"])
            else:
                return None
    except (KeyError, TypeError):
        return None
    targets["tests"].sort()
    return targets


def _feature_groups(by_name: dict[str, dict], selected: list[str]) -> list[list[str]] | None:
    """The selected crates in groups that one `cargo test` call must hold together. Cargo gives a crate every feature
    that is asked of it anywhere in the same call, and a feature can add tests. So a crate whose own test run does not
    turn on a feature that some member asks of it stays with every selected crate that is or reaches that member. What a
    manifest could ask under any condition counts as asked; what a crate asks of itself counts for its own run only
    without a condition. None if a manifest cannot be read or a member uses a local crate outside the workspace, whose
    manifest is not at hand. (A crate's tests see its own features only: one that is on in a crate it uses, or not, does
    not change which tests it has.)"""
    group = {name: {name} for name in selected}
    try:
        if any(dependency.get("path") and dependency["name"] not in by_name
               for package in by_name.values() for dependency in package["dependencies"]):
            return None
        reached: dict[str, set[str]] = {}
        for name in selected:
            reached[name], pending = {name}, [name]
            while pending:
                for dependency in by_name[pending.pop()]["dependencies"]:
                    if dependency["name"] in by_name and dependency["name"] not in reached[name]:
                        reached[name].add(dependency["name"])
                        pending.append(dependency["name"])
        own: dict[str, set[str]] = {}
        for name in selected:
            pending = ["default"] + [feature for dependency in by_name[name]["dependencies"]
                                     if dependency["name"] == name and dependency["target"] is None
                                     for feature in dependency["features"]]
            own[name] = set()
            while pending:
                feature = pending.pop()
                if feature not in own[name]:
                    own[name].add(feature)
                    pending.extend(by_name[name]["features"].get(feature, []))
        for asking, package in by_name.items():
            called = {dependency["rename"] or dependency["name"]: dependency["name"]
                      for dependency in package["dependencies"]}
            asked = [(dependency["name"], feature) for dependency in package["dependencies"]
                     for feature in dependency["features"]]
            asked += [(called.get(entry.partition("/")[0].rstrip("?"), ""), entry.partition("/")[2])
                      for entries in package["features"].values() for entry in entries if "/" in entry]
            for crate, feature in asked:
                if crate == asking or crate not in own or feature in own[crate]:
                    continue
                for name in selected:
                    if asking in reached[name] and group[name] is not group[crate]:
                        group[crate] |= group[name]
                        for member in group[name]:
                            group[member] = group[crate]
    except (KeyError, TypeError, AttributeError):
        return None
    return [sorted(members) for name, members in group.items() if name == min(members)]


def _crate_seconds(pkg: str, timings: dict) -> float:
    crates = timings.get("crates")
    if isinstance(crates, dict) and pkg in crates:
        return max(0.0, float(crates[pkg]))
    programs = timings.get("programs")
    if isinstance(programs, dict) and isinstance(programs.get(pkg), dict):
        return max(0.0, sum(float(v) for v in programs[pkg].values()))
    return DEFAULT_RUST_CRATE_SECONDS


def _program_seconds(pkg: str, key: str, timings: dict) -> float:
    programs = timings.get("programs")
    if isinstance(programs, dict) and isinstance(programs.get(pkg), dict) and key in programs[pkg]:
        return max(0.0, float(programs[pkg][key]))
    crates = timings.get("crates")
    if key in ("unit", "doc") and isinstance(crates, dict) and pkg in crates:
        return 0.0
    return DEFAULT_RUST_PROGRAM_SECONDS


def _valid_split(pkg: str, test_name: str, seconds: float, timings: dict, budget: float) -> tuple[list[str], float] | None:
    if seconds <= budget:
        return None
    splits = timings.get("splits")
    if not isinstance(splits, dict):
        return None
    crate_splits = splits.get(pkg)
    if not isinstance(crate_splits, dict):
        return None
    cfg = crate_splits.get(test_name)
    if not isinstance(cfg, dict):
        return None
    filters = cfg.get("filters")
    fraction = cfg.get("match_fraction")
    if (
        not isinstance(filters, list)
        or not filters
        or not all(isinstance(f, str) and _TEST_FILTER.fullmatch(f) for f in filters)
        or not isinstance(fraction, (int, float))
        or not 0 < fraction < 1
    ):
        return None
    return list(filters), float(fraction)


def _split_crate_shards(pkg: str, targets: dict, timings: dict, budget: float) -> list[dict]:
    """Pack one crate's unit tests, doc tests and integration tests (cutting any over-budget test that has a
    configured complementary split) into time-balanced shards of that crate."""
    items: list[tuple[str, str, float, list[str]]] = []
    unit_flags = (["--lib"] if targets["lib"] else []) + (["--bins"] if targets["bins"] else [])
    if unit_flags:
        items.append(("unit", "unit", _program_seconds(pkg, "unit", timings), unit_flags))
    if targets["doc"]:
        items.append(("doc", "doc", _program_seconds(pkg, "doc", timings), ["--doc"]))
    for test_name in targets["tests"]:
        secs = _program_seconds(pkg, f"test:{test_name}", timings)
        split = _valid_split(pkg, test_name, secs, timings, budget)
        if split is not None:
            filters, fraction = split
            match_secs = round(secs * fraction, 2)
            skip_secs = round(secs - match_secs, 2)
            items.append(("cut", f"test:{test_name}:1", match_secs, ["--test", test_name, "--", *filters]))
            skip_args = [arg for f in filters for arg in ("--skip", f)]
            items.append(("cut", f"test:{test_name}:2", skip_secs, ["--test", test_name, "--", *skip_args]))
        else:
            items.append(("test", f"test:{test_name}", secs, ["--test", test_name]))

    if not items:
        return [{"name": pkg, "seconds": 0.0, "commands": [["-p", pkg]]}]

    total = sum(item[2] for item in items)
    count = max(1, min(len(items), math.ceil(total / budget)))
    loads = [0.0] * count
    bins: list[list[tuple[str, str, float, list[str]]]] = [[] for _ in range(count)]
    for item in sorted(items, key=lambda x: (-x[2], x[1])):
        index = min(range(count), key=lambda k: (loads[k], k))
        bins[index].append(item)
        loads[index] += item[2]

    non_empty = [part for part in bins if part]
    raw_shards: list[dict] = []
    other_indices: list[int] = []
    for part in non_empty:
        part_sorted = sorted(part, key=lambda x: x[1])
        combined: list[str] = []
        commands: list[list[str]] = []
        has_doc = False
        for kind, _, _, flags in part_sorted:
            if kind in ("unit", "test"):
                combined.extend(flags)
            elif kind == "cut":
                commands.append(["-p", pkg, *flags])
            elif kind == "doc":
                has_doc = True
        if combined:
            commands.insert(0, ["-p", pkg, *combined])
        if has_doc:
            commands.append(["-p", pkg, "--doc"])
        secs = round(sum(x[2] for x in part_sorted), 2)
        if len(part_sorted) == 1 and part_sorted[0][0] == "cut":
            _, key, _, _ = part_sorted[0]
            _, test_name, half = key.split(":")
            name = f"{pkg} ({test_name} {half}/2)"
        elif len(part_sorted) == 1 and part_sorted[0][0] == "test":
            name = f"{pkg} ({part_sorted[0][1].split(':', 1)[1]})"
        else:
            name = ""
            other_indices.append(len(raw_shards))
        raw_shards.append({"name": name, "seconds": secs, "commands": commands})

    for pos, idx in enumerate(other_indices, start=1):
        if len(other_indices) == 1:
            raw_shards[idx]["name"] = f"{pkg} (rest)" if len(raw_shards) > 1 else pkg
        else:
            raw_shards[idx]["name"] = f"{pkg} (part {pos}/{len(other_indices)})"
    return raw_shards


# Seconds of a crate's tests in a debug build on the Windows runner, by the full run on main of 1 January 2027; a crate
# that is not here counts as DEFAULT_RUST_CRATE_SECONDS. The times only balance the parts.
WINDOWS_RUST_SECONDS = {
    "c600-command": 913, "c600-jumble": 313, "c600-session": 341, "c600-jumble-tool": 246,
    "c600-research": 175, "c600-library": 166, "c600-tools": 405, "c600-display": 152, "c600-migrate": 46,
}
# The same of each test program of K2's judge, by the run of 2 January 2027; `unit_programs` are the tests within its sources.
WINDOWS_JUDGE_SECONDS = {
    "evidence": 1161, "unit_programs": 34, "unit": 788, "replay": 351, "lines": 243, "es": 237, "m6": 135, "locks": 129,
    "workspace": 120, "m5": 100, "setups": 70, "stretches": 15,
}


def crate_parts(crate: str, count: int, seconds: dict[str, float], root: Path = ROOT) -> list[list[list[str]]] | None:
    """The `cargo test` commands of one crate in `count` parts of similar time by its test programs, as Cargo lists them,
    each program in one part. `seconds` has their times by name, and under `unit_programs` that of the tests within the
    sources; one that is not there counts as DEFAULT_RUST_PROGRAM_SECONDS. None if Cargo cannot say which programs there
    are, or if the crate must run whole or together with others."""
    by_name = {package["name"]: package for package in (rust_workspace(root) or {}).values()}
    groups = _feature_groups(by_name, sorted(by_name)) if crate in by_name else None
    targets = rust_crate_targets(by_name[crate]) if groups is not None and [crate] in groups else None
    if targets is None:
        return None
    within = [flag for flag, there in (("--lib", targets["lib"]), ("--bins", targets["bins"])) if there]
    programs = [(name, ["--test", name]) for name in targets["tests"]] + ([("unit_programs", within)] if within else [])
    parts: list[list[str]] = [[] for _ in range(count)]
    loads = [0.0] * count
    weighed = [(seconds.get(name, DEFAULT_RUST_PROGRAM_SECONDS), name, flags) for name, flags in programs]
    for time, _, flags in sorted(weighed, key=lambda one: (-one[0], one[1])):
        index = min(range(count), key=lambda k: (loads[k], k))
        parts[index].extend(flags)
        loads[index] += time
    commands = [[["-p", crate, *flags]] if flags else [] for flags in parts]
    if targets["doc"]:
        commands[-1].append(["-p", crate, "--doc"])
    return commands


def rust_parts(count: int, without: frozenset[str], root: Path = ROOT) -> list[list[str]] | None:
    """Every crate of the Rust workspace but those in `without`, as Cargo lists them, in `count` parts of similar time.
    Crates that one `cargo test` call must hold together stay together. None if Cargo cannot say which crates there are
    or which belong together, so that no crate is left out unseen."""
    members = rust_workspace(root)
    by_name = {package["name"]: package for package in (members or {}).values()}
    if not by_name or not without <= set(by_name):
        return None
    groups = _feature_groups(by_name, sorted(set(by_name) - without))
    if groups is None:
        return None
    parts: list[list[str]] = [[] for _ in range(count)]
    loads = [0.0] * count
    weighed = [(sum(WINDOWS_RUST_SECONDS.get(name, DEFAULT_RUST_CRATE_SECONDS) for name in group), group) for group in groups]
    for seconds, group in sorted(weighed, key=lambda one: (-one[0], one[1])):
        index = min(range(count), key=lambda k: (loads[k], k))
        parts[index].extend(group)
        loads[index] += seconds
    return [sorted(part) for part in parts]


def rust_shards(
    packages: list[str] | None,
    root: Path = ROOT,
    timings: dict | None = None,
    budget: float = RUST_SHARD_BUDGET_SECONDS,
    members: dict[str, dict] | None = None,
) -> list[dict]:
    """Partition the selected Rust crates into time-balanced shards for Linux CI.

    Each shard is `{"name": str, "seconds": float, "commands": list[list[str]]}`, where each entry of
    `commands` is the arguments after `cargo test --locked --offline --no-fail-fast`. A small selection
    fits on one runner; a crate over `budget` is split by its targets as Cargo lists them, never from the timings
    file, so unrecorded crates or renamed programs still run. `members` is `rust_workspace(root)`, if it is at hand.
    """
    if packages == []:
        return []
    if members is None:
        members = rust_workspace(root)
    if members is None:
        return [{"name": "workspace", "seconds": 0.0, "commands": [["--workspace"]]}]
    by_name = {package["name"]: package for package in members.values()}
    selected = sorted(by_name) if packages is None else sorted(set(packages))
    data = load_linux_rust_timings() if timings is None else checked_timings(timings)
    total = sum(_crate_seconds(pkg, data) for pkg in selected)
    if total <= budget:
        name = ", ".join(selected) if len(selected) <= 2 else ("workspace" if packages is None else f"{len(selected)} crates")
        cmd = [arg for pkg in selected for arg in ("-p", pkg)]
        return [{"name": name, "seconds": round(total, 2), "commands": [cmd]}]

    together = [arg for pkg in selected for arg in ("-p", pkg)]
    known = all(pkg in by_name for pkg in selected)
    groups = _feature_groups(by_name, selected) if known else None
    if groups is None:
        return [{"name": f"{len(selected)} crates", "seconds": round(total, 2), "commands": [together]}]

    result: list[dict] = []
    whole: list[tuple[float, list[str]]] = []
    for group in groups:
        seconds = sum(_crate_seconds(pkg, data) for pkg in group)
        targets = rust_crate_targets(by_name[group[0]]) if len(group) == 1 and seconds > budget else None
        if targets is not None:
            result.extend(_split_crate_shards(group[0], targets, data, budget))
        else:
            whole.append((seconds, group))

    if whole:
        count = max(1, min(len(whole), math.ceil(sum(seconds for seconds, _ in whole) / budget)))
        loads = [0.0] * count
        bins: list[list[str]] = [[] for _ in range(count)]
        for seconds, group in sorted(whole, key=lambda item: (-item[0], item[1])):
            index = min(range(count), key=lambda k: (loads[k], k))
            bins[index].extend(group)
            loads[index] += seconds
        parts = [(sorted(part), load) for part, load in zip(bins, loads) if part]
        for idx, (part, load) in enumerate(parts, start=1):
            if len(part) <= 2:
                name = ", ".join(part)
            elif len(parts) == 1:
                name = f"{len(part)} crates"
            else:
                name = f"crates {idx}/{len(parts)}"
            cmd = [arg for pkg in part for arg in ("-p", pkg)]
            result.append({"name": name, "seconds": round(load, 2), "commands": [cmd]})
    return result


def _reader_packages(sources: list[str], members: dict[str, dict]) -> set[str]:
    """The packages whose tests a change of what `sources` read can turn red: the members that hold those sources, and,
    for a source that is not only the member's own tests, the members that depend on it, through any number of normal
    and build dependencies and then at most one development dependency."""
    own: set[str] = set()
    built: set[str] = set()
    for source in sources:
        holders = [directory for directory in members if source.startswith(directory)]
        if not holders:
            raise Unreadable(f"{source} reads a changed file and is in no member of the workspace")
        for directory in holders:
            inside = source[len(directory):].split("/")[0]
            (own if inside in _OWN_TARGETS else built).add(members[directory]["name"])

    def users(names: set[str], development: bool) -> set[str]:
        return {package["name"] for package in members.values()
                for dependency in package.get("dependencies") or []
                if dependency["name"] in names and (dependency.get("kind") == "dev") is development}

    while more := users(built, False) - built:
        built |= more
    return own | built | users(built, True)


def _whole(why: object) -> None:
    print(f"cargo test runs the whole workspace: {why}", file=sys.stderr)


def rust_packages(
    changed: list[str], root: Path = ROOT, members: dict[str, dict] | None = None,
) -> list[str] | None:
    """The workspace packages a fast-tier `cargo test` runs, sorted: those whose member directory holds a changed
    file, and those that read a changed file that is not their own, with their dependents (_reader_packages). None
    means the whole workspace: a file of the workspace itself changed (rust/Cargo.toml, rust/Cargo.lock, rust/.cargo/,
    rust/vendor/ or any other non-Markdown file outside the members), or something needed for the selection cannot be
    read, which prints why. An empty list means no cargo test. `members` is `rust_workspace(root)`, if it is at
    hand."""
    paths = [path for path in changed if path.startswith("rust/")]
    try:
        found = reading_sources(changed, "rust", root)
        if not paths and not found:
            return []
        if members is None:
            members = rust_workspace(root)
        if members is None:
            return _whole("Cargo cannot list the workspace")

        def holders(path: str) -> list[str]:
            return [directory for directory in members if path.startswith(directory)]

        # A crate's read of its own file adds nothing to the rule that a changed file selects its crate.
        packages = _reader_packages([source for source, path in found
                                     if not set(holders(source)) & set(holders(path))], members)
    except Unreadable as why:
        return _whole(why)
    for path in paths:
        owners = [members[directory]["name"] for directory in holders(path)]
        if owners:
            packages.update(owners)
        elif not path.endswith(".md"):
            return None
    return sorted(packages)


def _rust_reads(changed: list[str], root: Path) -> bool:
    """True if a Rust test may read a changed file: the gate of the Linux jobs, which rust_packages then explains."""
    try:
        return bool(reading_sources(changed, "rust", root))
    except Unreadable:
        return True


def linux_jobs(
    mode: str,
    changed: list[str] | None,
    checks: list[list[str]],
    root: Path = ROOT,
    timings: dict | None = None,
) -> dict[str, str]:
    """The Linux workflow's step outputs: whether `cargo test` runs, its package arguments, its parallel
    shards, and the J1 comparisons among the selected checks (so a deferred comparison waits for the full
    tier too)."""
    rust = mode == "full" or (mode == "pr" and (
        any(path.startswith("rust/") for path in changed or []) or _rust_reads(changed or [], root)))
    members = rust_workspace(root) if rust else None
    packages: list[str] | None = []
    if rust:
        packages = None if mode == "full" else rust_packages(changed or [], root, members)
    plan_shards = rust_shards(packages, root=root, timings=timings, members=members)
    j1 = [match.group(1) for check in checks if (match := _J1_COMPARISON.fullmatch(check[0]))]
    return {
        "rust": "true" if plan_shards else "false",
        "packages": "--workspace" if packages is None else " ".join(f"-p {name}" for name in packages),
        "rust_shards": json.dumps(plan_shards),
        "j1": json.dumps(j1),
    }


def shard_count(mode: str) -> int:
    return 1 if mode == "docs-only" else FULL_SHARDS


def shards(checks: list[list[str]], count: int) -> list[list[list[str]]]:
    """Split checks into count shards of similar time (longest first, then the lightest shard);
    each shard keeps the list's order."""
    loads = [0.0] * count
    bins: list[list[list[str]]] = [[] for _ in range(count)]
    for check in sorted(checks, key=lambda c: (-seconds_of(c), " ".join(c))):
        index = min(range(count), key=lambda k: (loads[k], k))
        bins[index].append(check)
        loads[index] += seconds_of(check)
    order = {" ".join(check): n for n, check in enumerate(checks)}
    return [sorted(shard, key=lambda c: order[" ".join(c)]) for shard in bins]


def parse_shard(text: str) -> tuple[int, int]:
    """Parse "K/N" with 1 <= K <= N."""
    match = re.fullmatch(r"([1-9][0-9]*)/([1-9][0-9]*)", text)
    if not match or int(match.group(1)) > int(match.group(2)):
        raise argparse.ArgumentTypeError(f"expected K/N with 1 <= K <= N, got {text!r}")
    return int(match.group(1)), int(match.group(2))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--list", action="store_true", help="print the checks and exit")
    parser.add_argument("--base", default=os.environ.get("RUN_HEADLESS_BASE", ""),
                        help="pull-request base commit (default: $RUN_HEADLESS_BASE); empty runs all checks")
    parser.add_argument("--tier", default=os.environ.get("RUN_HEADLESS_TIER", ""),
                        help="full runs every check; fast selects from the diff against the base, or main without "
                             "one (default: $RUN_HEADLESS_TIER, set on manual runs; empty follows the base)")
    parser.add_argument("--plan", action="store_true", help="print the mode and the checks it runs, and exit")
    parser.add_argument("--plan-github", action="store_true",
                        help="print the mode, the shard numbers and the Linux jobs as GitHub step outputs, and exit")
    parser.add_argument("--shard", type=parse_shard, metavar="K/N", help="run shard K of N of the selected checks")
    parser.add_argument("--expect-mode", choices=("full", "pr", "docs-only"),
                        help="fail unless the selected mode is this one (the plan job's mode)")
    args = parser.parse_args()
    if args.tier not in ("", *TIERS):
        parser.error(f"--tier must be one of {', '.join(TIERS)}, got {args.tier!r}")
    if args.list:
        for check in CHECKS:
            print(" ".join(check))
        return 0
    changed = changed_files(plan_base(args.tier, args.base))
    mode, reason, checks, deferred = plan(changed, full_check_literals())
    log = sys.stderr if args.plan_github else sys.stdout
    print(f"Mode: {mode} ({reason}); {len(checks)} of {len(CHECKS)} checks", file=log, flush=True)
    if deferred:
        print("Deferred to the full tier: " + ", ".join(f"{' '.join(c)} ({seconds_of(c):g} s)" for c in deferred),
              file=log, flush=True)
    if args.expect_mode and args.expect_mode != mode:
        print(f"error: the plan chose {args.expect_mode} mode, this run chose {mode}", file=sys.stderr)
        return 2
    if args.plan_github:
        count = shard_count(mode)
        print(f"mode={mode}")
        print(f"count={count}")
        print(f"shards={json.dumps(list(range(1, count + 1)))}")
        for name, value in linux_jobs(mode, changed, checks).items():
            print(f"{name}={value}")
        return 0
    if args.shard:
        index, count = args.shard
        checks = shards(checks, count)[index - 1]
        print(f"Shard {index} of {count}: {len(checks)} checks", flush=True)
    if args.plan:
        for check in checks:
            print(" ".join(check))
        return 0
    env = dict(os.environ, PYTHONDONTWRITEBYTECODE="1", PYTHONUTF8="1")
    results: list[tuple[str, str, float]] = []
    for check in checks:
        name = " ".join(check)
        print(f"::group::{name}", flush=True)
        start = time.monotonic()
        limit = time_limit(check)
        try:
            code = subprocess.run([sys.executable, *check], cwd=ROOT, env=check_env(check, mode, env), timeout=limit).returncode
            outcome = "pass" if code == 0 else f"fail (exit {code})"
        except subprocess.TimeoutExpired:
            outcome = f"fail (over {limit} s)"
        elapsed = time.monotonic() - start
        print("::endgroup::", flush=True)
        results.append((name, outcome, elapsed))
    width = max((len(name) for name, _, _ in results), default=0)
    print("\nSummary (headless checks only; not Windows/DirectX or performance evidence)")
    for name, outcome, elapsed in results:
        print(f"{name:<{width}}  {outcome:<18} {elapsed:7.1f} s")
    failed = [name for name, outcome, _ in results if outcome != "pass"]
    print(f"\n{len(results) - len(failed)} of {len(results)} checks passed ({mode} mode)")
    if mode != "full":
        print("The other checks did not run; the full tier runs all of them on every push to main, every night and "
              "on a manual run with the tier full.")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
