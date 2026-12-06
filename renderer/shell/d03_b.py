"""ADR-D03, track B (the preview and session model): the expectations of the track's scripts (d02_scripts/d03-b-<name>.json).

d02_run.py loads this file and calls register() once, in track order (build step A0). The track adds its expectations
here, as d02_layout.py adds its own, and never edits d02_run.py. Empty until the track's first script.
"""
from __future__ import annotations

# The track's scripts and their expectations: {script name: expect(dumps, source, state) -> problems}.
EXPECT: dict = {}


def register(run) -> None:
    """Registers the track's expectations in d02_run's tables (run is the d02_run module)."""
    run.EXPECT.update(EXPECT)
