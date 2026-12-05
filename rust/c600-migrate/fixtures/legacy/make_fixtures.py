"""Generate the LP6 I2a and I2b databases with the retained 0.4 Session.

Run with python -B rust/c600-migrate/fixtures/legacy/make_fixtures.py [case ...].
"""

from contextlib import closing
from getpass import getuser
from hashlib import sha256
from itertools import count
import json
from pathlib import Path
import shutil
import sqlite3
import sys
import tempfile
from unittest.mock import patch
from uuid import uuid4
import zlib


FIXTURES = Path(__file__).resolve().parent
ROOT = FIXTURES.parents[3]
sys.path.insert(0, str(ROOT))

from core import Model, canonical
from session import Session


def word(*moves):
    return {"kind": "word", "moves": list(moves)}


def commit(session, *steps, workflow=False):
    preview = session.preview(list(steps), note="Legacy migration fixture")
    context = (
        {
            "version": "workflow-transition-v1",
            "model": session.m.model_id,
            "pre_state": preview["pre_state"],
            "post_state": preview["post_state"],
            "source_orbit": 33,
        }
        if workflow
        else None
    )
    session.commit(preview["token"], event_context=context)


def fresh(session):
    assert session.head == 0


def linear(session):
    commit(session, word(1, 601), {"kind": "star", "orbit": 33, "node": 0, "sign": -1}, workflow=True)
    session.checkpoint("mid")
    commit(session, word(11, -601), word(3))
    session.checkpoint("at head")


def wal_only(session):
    commit(session, word(1, 601), {"kind": "star", "orbit": 33, "node": 0})
    session.save_prefs({"focus_color": 17})


def abandoned_branch(session):
    commit(session, word(1, 601))
    commit(session, word(43))
    session.checkpoint("b")
    session.undo()
    session.save_prefs({"orbit": 6, "focus_color": 17, "pin_safety": False})
    commit(session, word(-4))
    commit(session, word(11, -601))
    session.checkpoint("d")
    session.save_prefs({"focus_color": 31})


def preferences(session):
    camera = {
        "format": "C600-native-camera-v1",
        "matrix": [float(i % 5 == 0) for i in range(16)],
        "radius": 1.25,
        "angle": 0.75,
        "cell": 3,
        "face_shrink": 0.8,
        "sticker_shrink": 0.9,
    }
    with patch.object(session, "_recovery_name", return_value="Before reset fixture"):
        session.reset(
            camera=camera,
            preference_changes={
                "protected": [34, 0, 34],
                "pin_safety": False,
                "selected": 42,
                "orbit": 8,
                "focus_color": 17,
                "view": {"native_hide_frame": False, "native_adaptive_motion": True},
            },
            workflow_meta={
                "version": "manual-session-attempt-v1",
                "id": "0" * 24,
                "model": session.m.model_id,
                "start_head": 0,
                "start_hash": session.st.hash,
                "timer_baseline": 0.25,
                "created": 1_700_000_000.125,
            },
        )
    session.checkpoint("preferences")


def workspace(session):
    session.save_prefs(
        {
            "macro_library": {"Move two caps": {"recipe": [word(1, 601)]}},
            "keybinds": {"Ctrl+M": {"kind": "twist", "moves": [1, 601]}},
        }
    )


def saved_macro(session, *steps):
    """A macro_library entry as enhanced.py's save_macro writes it, from a preview that is never committed."""
    preview = session.preview(list(steps))
    return {
        "recipe": session.pending["recipe"],
        "effect_hash": preview["source_to_destination_sha256"],
        "primitive_count": preview["primitive_count"],
        "support": preview["support"],
        "model_id": session.m.model_id,
    }


def macro_library(session):
    star = {"kind": "star", "orbit": 33, "node": 0, "sign": -1}
    library = {"Two caps": saved_macro(session, word(1, 601)), "Star and back": saved_macro(session, star, word(3))}
    session.pending = None
    session.save_prefs({"macro_library": library})


def empty_library(session):
    session.save_prefs({"macro_library": {}})


def experiment_workspace(session):
    """layout.magic600_experiment in the shapes the 0.4 adapter (work/experiments/magic600-04) saves."""
    frame = [vertex + 1 for vertex in session.m.cell_vertices[0]]
    personal = {
        "id": "user-0123456789ab",
        "version": 2,
        "orbit": 33,
        "recipe": [word(1, 601), {"kind": "star", "orbit": 33, "node": 11, "sign": 1}],
        "name": "Personal pair",
        "note": "Fixture note.",
        "tags": ["fixture"],
        "pinned": True,
        "derived_from": {"id": "o33-n11-forward", "version": 1, "kind": "copy"},
    }
    workspace = {
        "model": session.m.model_id,
        "version": 1,
        "orbit": 33,
        "bank": "33-A",
        "previous_bank": "33-I",
        "personal_macros": {personal["id"]: personal},
        "keybinds": {
            "commands": {"KeyX": "phase-cleanup", "Shift+KeyV": "undo", "KeyY": "assign-a", "KeyZ": "bank-next"},
            "twists": {"KeyA": "H1"},
            "banks": {"33-A": {"commands": {"KeyQ": "orbit"}}},
        },
        "captures": {"33-A": [1, 2]},
        "grip_frames": {"33-A": {"1": frame}},
        "view": {"tab": "block", "local": True, "global_view": False, "local_center": 1},
    }
    session.save_prefs({"layout": {"magic600_experiment": workspace}})


def create(run, model, name, populate, *, keep_wal=False):
    directory = run / name
    source = directory / "session.sqlite3"
    wal = source.with_name(source.name + "-wal")
    destination = run / f"{name}.sqlite3"
    with patch("session.time.time", side_effect=count(1_700_000_000.125, 0.125)):
        with closing(Session(model, directory)) as session:
            if keep_wal:
                assert tuple(session.db.execute("PRAGMA wal_checkpoint(TRUNCATE)").fetchone()) == (0, 0, 0)
                session.db.execute("PRAGMA wal_autocheckpoint=0")
            populate(session)
            head_hash = session.st.hash
            if keep_wal:
                shutil.copyfile(source, destination)
                shutil.copyfile(wal, destination.with_name(destination.name + "-wal"))
    if not keep_wal:
        assert not wal.exists()
        shutil.copyfile(source, destination)
    return head_hash


def variant(run, base, name, edit):
    destination = run / f"{name}.sqlite3"
    shutil.copyfile(run / f"{base}.sqlite3", destination)
    with closing(sqlite3.connect(destination)) as db, db:
        edit(db)
    assert not destination.with_name(destination.name + "-wal").exists()


def exchange_labels(db):
    snapshots = dict(db.execute("SELECT name, labels FROM snapshots WHERE name IN ('b', 'd')"))
    for name, labels in (("b", snapshots["d"]), ("d", snapshots["b"])):
        digest = sha256(zlib.decompress(labels)).hexdigest()
        db.execute("UPDATE snapshots SET labels=?, hash=? WHERE name=?", (labels, digest, name))


def corrupt_post(db, event):
    db.execute("UPDATE events SET post=? WHERE id=?", ("0" * 64, event))


def invalid_protection(db):
    (raw,) = db.execute("SELECT prefs FROM snapshots WHERE name='preferences'").fetchone()
    prefs = json.loads(raw)
    prefs["protected"] = [0, 35]
    db.execute("UPDATE snapshots SET prefs=? WHERE name='preferences'", (canonical(prefs),))


def unknown_preference(db):
    (raw,) = db.execute("SELECT prefs FROM snapshots WHERE name='Solved root'").fetchone()
    prefs = json.loads(raw)
    prefs["future_panel"] = {"offset": 1.25}
    db.execute("INSERT OR REPLACE INTO meta VALUES ('prefs', ?)", (canonical(prefs),))


def wrong_model(db):
    db.execute("UPDATE meta SET value=? WHERE key='model'", ("0" * 64,))


def too_many_steps(db):
    db.execute("UPDATE events SET recipe=? WHERE id=2", (canonical([word(1)] * 257),))


def check_private_bytes(path, run, temp):
    home = Path.home()
    texts = {getuser(), str(run), run.as_posix(), str(temp), temp.as_posix(), str(home), home.as_posix()}
    raw = path.read_bytes().lower()
    for text in texts:
        if any(text.lower().encode(encoding) in raw for encoding in ("utf-8", "utf-16-le", "utf-16-be")):
            raise ValueError(f"Private machine information in {path.name}")


def main():
    cases = {
        "fresh": fresh,
        "linear": linear,
        "abandoned-branch": abandoned_branch,
        "preferences": preferences,
        "workspace": workspace,
        "wal-only": wal_only,
        "macro-library": macro_library,
        "empty-library": empty_library,
        "experiment-workspace": experiment_workspace,
    }
    variants = {
        "exchanged-labels": ("abandoned-branch", exchange_labels),
        "corrupt-head": ("linear", lambda db: corrupt_post(db, 1)),
        "corrupt-abandoned": ("abandoned-branch", lambda db: corrupt_post(db, 2)),
        "invalid-protection": ("preferences", invalid_protection),
        "unknown-preference": ("fresh", unknown_preference),
        "model-mismatch": ("fresh", wrong_model),
        "too-many-steps": ("linear", too_many_steps),
    }
    selected = dict.fromkeys(sys.argv[1:] or [*cases, *variants])
    unknown = selected.keys() - cases.keys() - variants.keys()
    if unknown:
        raise SystemExit(f"Unknown fixture names: {', '.join(sorted(unknown))}")

    temp = Path(tempfile.gettempdir()).resolve()
    run = temp / f"c600-lp6-i2a-fixtures-{uuid4().hex}"
    run.mkdir()
    try:
        model = Model()
        bases = dict.fromkeys(variants[name][0] if name in variants else name for name in selected)
        for name in bases:
            print(f"{name}: {create(run, model, name, cases[name], keep_wal=name == 'wal-only')}")
        for name, (base, edit) in variants.items():
            if name in selected:
                variant(run, base, name, edit)
        captures = [run / f"{name}.sqlite3" for name in selected]
        if "wal-only" in selected:
            captures.append(run / "wal-only.sqlite3-wal")
        for path in captures:
            check_private_bytes(path, run, temp)
        for path in captures:
            # Committed as .bin: the repository ignores *.sqlite3 so that no user database is ever staged.
            shutil.copyfile(path, FIXTURES / (path.name.replace(".sqlite3", "") + ".bin"))
    finally:
        if run.resolve() == run and run.parent == temp:
            shutil.rmtree(run)


if __name__ == "__main__":
    main()
