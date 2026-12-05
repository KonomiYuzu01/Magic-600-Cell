"""Path B source/fixture checks using sessions written by 0.4.

Run with python -B tests/test_path_b_import.py. Set CARGO_TARGET_DIR to a
temporary directory to keep the offline debug build outside the worktree.
"""

from contextlib import closing
from hashlib import sha256
import importlib.util
import io
import json
import os
from pathlib import Path
import re
import shutil
import sqlite3
import struct
import subprocess
import sys
import tempfile
from time import perf_counter
import unittest
from uuid import uuid4
import zlib


sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
RUST = ROOT / "rust"
FROZEN = ROOT / "docs/architecture/1.0/language/format-packet/check_vectors.py"
DATABASE = "session.sqlite3"
FORMAT = "PS1:input.persistence_format"
REPLAY = "PS3:input.checkpoint_replay"
NO_WATCH = "PS3:input.source_preservation_unverified"


def build():
    cargo = shutil.which("cargo")
    if cargo is None:
        raise RuntimeError("cargo is not on PATH")
    done = subprocess.run(
        [cargo, "build", "--locked", "--offline", "-p", "c600-migrate", "--bin", "c600-import"],
        cwd=RUST, capture_output=True, encoding="utf-8", errors="replace", timeout=1200,
    )
    if done.returncode:
        raise RuntimeError(f"cargo build exited with {done.returncode}\n{done.stderr[-4000:]}")
    name = "c600-import.exe" if os.name == "nt" else "c600-import"
    binary = RUST / os.environ.get("CARGO_TARGET_DIR", "target") / "debug" / name
    if not binary.is_file():
        raise RuntimeError(f"cargo build left no binary at debug/{name}")
    return binary.resolve()


def load_reader():
    spec = importlib.util.spec_from_file_location("path_b_reference", FROZEN)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def cleanup(run, temp):
    if run.resolve() == run and run.parent == temp:
        shutil.rmtree(run, ignore_errors=True)


def word(*moves):
    return {"kind": "word", "moves": list(moves)}


def commit(session, *steps):
    session.commit(session.preview(list(steps))["token"])


def linear(session):
    commit(session, word(1, 601), {"kind": "star", "orbit": 33, "node": 1, "sign": -1})
    session.checkpoint("mid")
    commit(session, word(11, -601), word(3))
    session.checkpoint("at head")


def abandoned_branch(session):
    commit(session, word(1, 601))
    commit(session, word(43))
    session.checkpoint("b")
    session.undo()
    session.save_prefs({"orbit": 6, "focus_color": 17, "pin_safety": False})
    commit(session, word(-4))
    commit(session, word(11, -601))
    session.save_prefs({"protected": [34, 0]})
    session.checkpoint("d")
    session.save_prefs({"focus_color": 31})


def event_id(value):
    return "" if value == 0 else str(value)


def legacy_states(session):
    snapshots = session.db.execute("SELECT name, head, hash FROM snapshots")
    return (event_id(session.head), session.st.hash), {
        name: (event_id(head), digest) for name, head, digest in snapshots
    }


def wal_child(source):
    from core import Model
    from session import Session

    session = Session(Model(), source)
    checkpoint = session.db.execute("PRAGMA wal_checkpoint(TRUNCATE)").fetchone()
    if tuple(checkpoint) != (0, 0, 0):
        raise RuntimeError("could not truncate the initial WAL")
    session.db.execute("PRAGMA wal_autocheckpoint=0")
    commit(session, word(1, 601), {"kind": "star", "orbit": 33, "node": 0})
    print(json.dumps(legacy_states(session)), flush=True)
    os._exit(0)


def snapshot(folder, held_lock):
    entries = {}
    for path in [folder, *folder.rglob("*")]:
        name = path.relative_to(folder).as_posix()
        stat = path.stat()
        if name == "engine.lock" and held_lock is not None:
            # Windows permits reading the locked byte through the locking handle.
            held_lock.seek(0)
            data = held_lock.read()
        else:
            data = None if path.is_dir() else path.read_bytes()
        entries[name] = (data, stat.st_size, stat.st_mtime_ns)
    return entries


class Archive:
    def __init__(self, reader, reference, data):
        try:
            self.view = reader.path_b_read(data, reference)
        except reader.Refusal as error:
            raise AssertionError(f"frozen path_b_read rejected the published package ({error})") from error
        self.members = dict(reader.zip_read(data))
        self.manifest = json.loads(self.members["manifest.json"])
        self.session = json.loads(self.members["session/record.json"])
        self.records = {
            sha256(raw).hexdigest(): json.loads(raw)
            for name, raw in self.members.items()
            if reader.member_role(name) in reader.RECORD_ROLES
        }
        self.checkpoints = {
            self.record(ref)["payload"]["name"]: point
            for ref, point in zip(self.session["checkpoints"], self.view["checkpoints"][1:], strict=True)
        }

    def record(self, ref):
        return self.records[ref["content"]["sha256"]]


class HeadlessReaderTests(unittest.TestCase):
    """LP6-16: the frozen reference reader reads the exact package bytes the converter emits for every successful
    synthetic case, on every platform. The real lock, watch and publication stay in PathBImportTests (Windows)."""

    @classmethod
    def setUpClass(cls):
        cargo = shutil.which("cargo")
        if cargo is None:
            raise RuntimeError("cargo is not on PATH")
        temp = Path(tempfile.gettempdir()).resolve()
        cls.folder = temp / f"c600-path-b-packages-{uuid4().hex}"
        cls.folder.mkdir()
        cls.addClassCleanup(cleanup, cls.folder, temp)
        done = subprocess.run(
            [cargo, "test", "--locked", "--offline", "-q", "-p", "c600-migrate", "--test", "convert",
             "legacy_fixtures_match_their_expected_outcomes"],
            cwd=RUST, env=dict(os.environ, C600_PATH_B_PACKAGES=str(cls.folder)),
            capture_output=True, encoding="utf-8", errors="replace", timeout=1200,
        )
        if done.returncode:
            raise RuntimeError(f"cargo test exited with {done.returncode}\n{done.stdout[-4000:]}{done.stderr[-4000:]}")
        cls.reader = load_reader()
        cls.reference = cls.reader.RetainedReference()
        cls.expected = json.loads((RUST / "c600-migrate/fixtures/legacy/expected.json").read_bytes())

    def test_frozen_reader_reads_every_emitted_package(self):
        cases = [(case, raw) for case, runs in sorted(self.expected.items())
                 for raw, expected in sorted(runs.items()) if "refusal" not in expected]
        self.assertEqual(sorted(path.name for path in self.folder.iterdir()),
                         sorted(f"{case}.raw-{raw}.zip" for case, raw in cases))
        for case, raw in cases:
            with self.subTest(case=case, raw_copy=raw):
                expected = self.expected[case][raw]
                data = (self.folder / f"{case}.raw-{raw}.zip").read_bytes()
                archive = Archive(self.reader, self.reference, data)
                self.assertEqual((archive.view["head_event_id"], archive.view["head_state_sha256"]),
                                 (expected["head"], expected["head_hash"]))
                self.assertEqual(
                    {name: (point["head"], point["state_sha256"]) for name, point in archive.checkpoints.items()},
                    {point["name"]: (point["head"], point["hash"]) for point in expected["checkpoints"]},
                )
                outcomes = archive.record(archive.manifest["conversion"])["payload"]["outcomes"]
                self.assertEqual(outcomes, expected["outcomes"])
                self.assertEqual("raw/session.sqlite3" in archive.members, raw == "true")


class PathBImportTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        from core import Model

        temp = Path(tempfile.gettempdir()).resolve()
        cls.run_dir = temp / f"c600-path-b-{uuid4().hex}"
        cls.run_dir.mkdir()
        cls.addClassCleanup(cleanup, cls.run_dir, temp)
        cls.binary = build()
        cls.model = Model()
        if os.name == "nt":
            cls.reader = load_reader()
            cls.reference = cls.reader.RetainedReference()

    def setUp(self):
        name = self._testMethodName.removeprefix("test_")
        if os.name != "nt" and name != "source_folder_is_never_written":
            self.skipTest("the directory watch is available on Windows")
        self.folder = self.run_dir / name
        self.folder.mkdir()
        self.source = self.folder / "source"
        self.destination = self.folder / "destination"

    def session(self):
        from session import Session

        return closing(Session(self.model, self.source))

    def pointer(self):
        path = self.destination / "active"
        return path.read_bytes() if path.exists() else b""

    def object_bytes(self, digest):
        self.assertRegex(digest, r"^[0-9a-f]{64}$")
        data = (self.destination / "objects" / digest).read_bytes()
        self.assertEqual(sha256(data).hexdigest(), digest, f"destination/objects/{digest}")
        return data

    def import_session(self, *flags, refusal=None, held_lock=None):
        report_path = self.folder / "report.json"
        report_path.unlink(missing_ok=True)
        before = snapshot(self.source, held_lock)
        self.assertIn("engine.lock", before)
        pointer = self.pointer()
        env = dict(os.environ, TEMP=str(self.folder), TMP=str(self.folder), TMPDIR=str(self.folder))
        try:
            done = subprocess.run(
                [self.binary, "--source", self.source.name, "--destination", self.destination.name,
                 "--assets", ROOT / "assets", "--report", report_path.name, *flags],
                cwd=self.folder, env=env, capture_output=True, timeout=120,
            )
        finally:
            after = snapshot(self.source, held_lock)
            self.assertEqual(before.keys(), after.keys(), "source entries changed")
            for name in before:
                self.assertTrue(before[name] == after[name], f"source/{name} bytes, size or last-write time changed")
        self.assertTrue(report_path.is_file(), f"report.json missing after exit {done.returncode}")
        report = json.loads(report_path.read_bytes())
        expected = (1, "refused", *refusal) if refusal else (0, "published", "publication", None)
        self.assertEqual((done.returncode, report["result"], report["stage"], report["code"]), expected, "report.json")
        if refusal:
            self.assertIsNone(report["generation_id"])
            self.assertEqual(self.pointer(), pointer, "destination/active changed after refusal")
        else:
            # The importer never opens or digests the source -shm sidecar (FP.27, LP6-06).
            files = [{"name": name, "size": str(size), "sha256": sha256(data).hexdigest()}
                     for name, (data, size, _) in sorted(before.items())
                     if data is not None and name != f"{DATABASE}-shm"]
            self.assertEqual(report["source_files"], files)
        return report

    def published(self, states, *flags):
        report = self.import_session(*flags)
        pointer = self.pointer()
        self.assertTrue(pointer.endswith(b"\n"), "destination/active has no complete pointer")
        active_digest = pointer.splitlines()[-1].decode("ascii")
        publication = json.loads(self.object_bytes(active_digest))
        self.assertEqual(publication["id"], report["generation_id"])
        objects = json.loads(self.object_bytes(publication["archive"]["sha256"]))["objects"]
        validation = json.loads(self.object_bytes(publication["validation"]["content"]["sha256"]))["payload"]
        self.assertEqual(validation["target"]["content"], publication["next"])
        retained = validation["source"]["bytes"]
        self.assertIn(retained, objects)
        raw = self.object_bytes(retained["sha256"])
        self.assertEqual(report["package"], {"size": str(len(raw)), "sha256": retained["sha256"]})
        archive = Archive(self.reader, self.reference, raw)
        conversion = archive.record(archive.manifest["conversion"])["payload"]
        self.assertEqual(conversion["outcomes"], report["outcomes"])
        self.assertEqual(archive.manifest["options"], report["options"])
        self.assertEqual(archive.view["conversion_target_sha256"], sha256(archive.members["session/record.json"]).hexdigest())
        head, checkpoints = states
        self.assertEqual((archive.view["head_event_id"], archive.view["head_state_sha256"]), tuple(head))
        self.assertEqual(
            {name: (point["head"], point["state_sha256"]) for name, point in archive.checkpoints.items()},
            {name: tuple(point) for name, point in checkpoints.items()},
        )
        offered = {row["item"] for row in report["outcomes"]
                   if row["item"].startswith("checkpoint:") and row["status"] == "converted"}
        self.assertEqual(offered, {f"checkpoint:{name}" for name in archive.checkpoints})
        self.assertIn(("head", "converted"), self.outcomes(archive))
        return archive, active_digest, publication

    def outcomes(self, archive):
        return {(row["item"], row["status"])
                for row in archive.record(archive.manifest["conversion"])["payload"]["outcomes"]}

    def raw_query(self, archive, sql):
        # SQLite may open sidecars for this disposable copy of a package member.
        path = self.folder / "retained.sqlite3"
        path.write_bytes(archive.members["raw/session.sqlite3"])
        with closing(sqlite3.connect(path)) as db:
            return db.execute(sql).fetchall()

    def test_f1_linear_session(self):
        with self.session() as session:
            linear(session)
            states = legacy_states(session)
        self.published(states)

    def test_f2_scrambled_session_keeps_unoffered_branch_in_raw_copy(self):
        with self.session() as session:
            for index in range(1, 49):
                commit(session, word(index, -600 - index))
                if index in (24, 48):
                    session.checkpoint(f"after {index}")
            commit(session, word(43))
            abandoned = session.head
            session.undo()
            commit(session, word(-4))
            states = legacy_states(session)
        archive, _, _ = self.published(states)
        events = json.loads(archive.members["session/checkpoint-paths.json"])["payload"]["events"]
        self.assertEqual([event["id"] for event in events], [str(i) for i in range(1, 49)] + [states[0][0]])
        self.assertIn((abandoned, 48), self.raw_query(archive, "SELECT id, parent FROM events"))

    def test_f3_saved_workspace_survives_in_raw_copy(self):
        workspace = {
            "macro_library": {"Move two caps": {"recipe": [word(1, 601)]}},
            "keybinds": {"Ctrl+M": {"kind": "twist", "moves": [1, 601]}},
            "rules": [{"expr": "all", "style": "ghost"}],
        }
        with self.session() as session:
            session.save_prefs(workspace)
            states = legacy_states(session)
        archive, _, _ = self.published(states)
        ((raw,),) = self.raw_query(archive, "SELECT value FROM meta WHERE key='prefs'")
        prefs = json.loads(raw)
        outcomes = self.outcomes(archive)
        # I2b converts the macro library; this keybinds shape and a non-default filter stay recorded (PS3.6).
        self.assertIn(("workspace:macro_library", "converted"), outcomes)
        self.assertIn(("macro:library:Move two caps", "converted"), outcomes)
        for section in ("keybinds", "rules"):
            self.assertIn((f"workspace:{section}", "recorded"), outcomes)
        for section, value in workspace.items():
            self.assertEqual(prefs[section], value)

    def test_f4_wal_only_commit_is_imported(self):
        with self.session() as session:
            self.assertEqual(session.head, 0)
        main = self.source / DATABASE
        base = main.read_bytes()
        done = subprocess.run(
            [sys.executable, "-B", __file__, "--wal-child", self.source],
            capture_output=True, timeout=120,
        )
        self.assertEqual(done.returncode, 0, done.stderr.decode("utf-8", errors="replace"))
        states = json.loads(done.stdout)
        self.assertEqual(states[0][0], "1")
        self.assertTrue(main.read_bytes() == base, "the commit reached session.sqlite3")
        self.assertGreater((self.source / f"{DATABASE}-wal").stat().st_size, 32)
        # Leave the committed WAL without the stale shared-memory sidecar.
        (self.source / f"{DATABASE}-shm").unlink(missing_ok=True)
        self.published(states)

    def test_f5_running_engine_holds_source_lock(self):
        with self.session() as session:
            commit(session, word(1))
            self.import_session(refusal=("source", "PS3:busy.legacy_session_locked"),
                                held_lock=session.process_lock.file)

    def test_f6_corrupt_packages_are_refused_by_frozen_reader(self):
        with self.session() as session:
            states = legacy_states(session)
        archive, _, _ = self.published(states)

        def refuses(name, members, code):
            with self.subTest(mutation=name):
                data = self.reader.zip_store(members.items())
                with self.assertRaisesRegex(self.reader.Refusal, f"^{re.escape(code)}$"):
                    self.reader.path_b_read(data, self.reference)

        members = archive.members
        copy = members["raw/session.sqlite3"]
        refuses("raw byte flipped", dict(members, **{"raw/session.sqlite3": bytes([copy[0] ^ 1]) + copy[1:]}),
                self.reader.DIGEST)
        manifest = dict(archive.manifest, model_id="0" * 64)
        refuses("wrong model", dict(members, **{"manifest.json": self.reader.canonical(manifest)}), FORMAT)
        refuses("unlisted member", dict(members, **{"extra": b"x"}), FORMAT)
        refuses("traversal name", dict(members, **{"../extra": b"x"}), FORMAT)

        name = "session/record.json"
        limit = self.reader.LIMITS["record_decoded"][1]
        oversized = members[name].ljust(limit + 1)
        manifest = dict(archive.manifest, entries=[
            dict(entry, bytes=str(len(oversized)), sha256=sha256(oversized).hexdigest())
            if entry["path"] == name else entry for entry in archive.manifest["entries"]
        ])
        refuses("oversized record", dict(members, **{name: oversized, "manifest.json": self.reader.canonical(manifest)}),
                self.reader.SIZE)

    def test_f7_tampered_event_post_is_refused(self):
        with self.session() as session:
            linear(session)
            with session.db:
                session.db.execute("UPDATE events SET post=? WHERE id=1", ("0" * 64,))
        self.import_session(refusal=("conversion", REPLAY))

    def test_f8_selected_log_bytes_are_carried(self):
        log = self.folder / "selected.log"
        content = b"synthetic external log\0\xff\r\n"
        log.write_bytes(content)
        with self.session() as session:
            states = legacy_states(session)
        archive, _, _ = self.published(states, "--log", log.name)
        self.assertEqual(archive.members[f"logs/{log.name}"], content)
        archive, _, _ = self.published(states)
        self.assertFalse(any(name.startswith("logs/") for name in archive.members))

    def test_f10_abandoned_branch_checkpoint_verifies_by_its_own_path(self):
        with self.session() as session:
            abandoned_branch(session)
            states = legacy_states(session)
        archive, _, _ = self.published(states, "--no-raw-copy")
        self.assertNotIn("raw/session.sqlite3", archive.members)
        self.assertEqual(archive.checkpoints["b"]["head"], "2")
        self.assertEqual(archive.view["head_event_id"], "4")

    def test_f10_checkpoints_restore_their_own_preferences(self):
        with self.session() as session:
            abandoned_branch(session)
            states = legacy_states(session)
            captured = {}
            for name in ("b", "d"):
                session.restore(name)
                captured[name] = dict(session.prefs)
            session.save_prefs({"focus_color": 31})
        self.assertNotEqual(captured["b"], captured["d"])
        archive, _, _ = self.published(states)
        for name, prefs in captured.items():
            with self.subTest(checkpoint=name):
                digest = archive.checkpoints[name]["preferences_sha256"]
                payload = archive.records[digest]["payload"]
                self.assertEqual(
                    {entry["name"]: entry["value"] for entry in payload["entries"]},
                    {key: value for key, value in prefs.items() if key not in {"rules", "protected"}},
                )
                protection = archive.record(payload["protection"])["payload"]
                self.assertEqual(protection["members"], [
                    {"kind": "orbit", "id": orbit} for orbit in sorted(prefs["protected"])
                ])

    def test_f11_exchanged_labels_are_not_offered(self):
        with self.session() as session:
            abandoned_branch(session)
            session.checkpoint("duplicate")
            session.checkpoint("out of range")
            labels = dict(session.db.execute("SELECT name, labels FROM snapshots WHERE name IN ('b', 'd')"))
            raw_b, raw_d = (zlib.decompress(labels[name]) for name in ("b", "d"))
            corrupt = [
                ("b", raw_d), ("d", raw_b), ("duplicate", raw_d[4:8] + raw_d[4:]),
                ("out of range", struct.pack("<i", self.model.n) + raw_d[4:]),
            ]
            with session.db:
                for name, raw in corrupt:
                    session.db.execute("UPDATE snapshots SET labels=?, hash=? WHERE name=?",
                                       (zlib.compress(raw), sha256(raw).hexdigest(), name))
            head, checkpoints = legacy_states(session)
        archive, _, _ = self.published((head, {"Solved root": checkpoints["Solved root"]}))
        for name, _ in corrupt:
            self.assertIn((f"checkpoint:{name}", "recorded"), self.outcomes(archive))
        self.import_session("--no-raw-copy", refusal=("conversion", REPLAY))

    def test_f12_fresh_session_imports_zero_macros(self):
        with self.session() as session:
            states = legacy_states(session)
        archive, _, _ = self.published(states)
        self.assertEqual(archive.view["head_event_id"], "")
        self.assertEqual(archive.view["replayed_letters"], 0)
        self.assertNotIn("workspace/macros.json", archive.members)
        self.assertIn(("macro_sets", "converted"), self.outcomes(archive))

    def test_f13_unknown_workspace_section_needs_the_raw_copy(self):
        from core import canonical

        with self.session() as session:
            session.save_prefs({"layout": {"magic600_experiment": {"future_panel": {"offset": 1.25}}}})
            prefs = dict(session.prefs, future_panel={"offset": 1.25}, focus_color=0)
            with session.db:
                session.db.execute("UPDATE meta SET value=? WHERE key='prefs'", (canonical(prefs),))
            states = legacy_states(session)
        self.import_session("--no-raw-copy", refusal=("conversion", FORMAT))
        archive, _, _ = self.published(states)
        for item in ("workspace:layout", "preferences:future_panel", "preferences:focus_color"):
            self.assertIn((item, "recorded"), self.outcomes(archive))
        ((raw,),) = self.raw_query(archive, "SELECT value FROM meta WHERE key='prefs'")
        self.assertEqual(json.loads(raw), prefs)

    def test_f14_failed_protection_publishes_nothing(self):
        from core import canonical

        with self.session() as session:
            session.checkpoint("protection")
            with session.db:
                session.db.execute("UPDATE snapshots SET prefs=? WHERE name='protection'",
                                   (canonical(dict(session.prefs, protected=[0, 35])),))
        self.import_session(refusal=("conversion", FORMAT))

    def test_f16_model_mismatch_is_refused_before_conversion(self):
        with self.session() as session:
            with session.db:
                session.db.execute("UPDATE meta SET value=? WHERE key='model'", ("0" * 64,))
        report = self.import_session(refusal=("source", FORMAT))
        self.assertIn("model does not match", report["reason"])
        self.assertEqual(report["outcomes"], [])
        self.assertIsNone(report["package"])

    def test_ct_ps3_02_replay_hashes_survive_conversion(self):
        from core import state_hash

        with self.session() as session:
            linear(session)
            states = legacy_states(session)
            events = list(session.db.execute("SELECT id, recipe, pre, post FROM events WHERE id != 0 ORDER BY id"))
        archive, _, _ = self.published(states)
        retained = json.loads(archive.members["session/checkpoint-paths.json"])["payload"]["events"]
        for (id_, recipe, pre, post), event in zip(events, retained, strict=True):
            with self.subTest(event=id_):
                self.assertEqual((event["id"], event["pre"]["sha256"], event["post"]["sha256"]), (str(id_), pre, post))
                source_recipe = json.loads(recipe)
                payload = archive.record(event["value"])["payload"]
                old_word = list(self.model.expand(source_recipe))
                _, archived_word = self.reference.expand(payload["steps"])
                self.assertEqual(archived_word, old_word)
                expansion = struct.pack(f"<{len(old_word)}i", *old_word)
                self.assertEqual(payload["expansion"]["sha256"], sha256(expansion).hexdigest())
                src, dst, _, _ = self.model.net(source_recipe)
                labels = self.model.ids.copy()
                labels[dst] = labels[src]
                self.assertEqual(self.reference.replay(archived_word)[1][-1], state_hash(labels))

    def test_ct_ps3_06_no_preview_token_or_contextual_check_is_imported(self):
        marker = "synthetic-legacy-contextual-check"
        with self.session() as session:
            preview = session.preview([word(1)])
            session.commit(preview["token"], event_context={
                "version": "workflow-transition-v1", "model": self.model.model_id,
                "pre_state": preview["pre_state"], "post_state": preview["post_state"], "source_orbit": 33,
                "contextual_check": marker,
            })
            pending = session.preview([word(2)])
            states = legacy_states(session)
        archive, _, _ = self.published(states)
        for secret in (preview["token"], pending["token"], marker):
            self.assertTrue(all(secret.encode() not in data for name, data in archive.members.items()
                                if name.endswith(".json")), "legacy context or preview token appears in archive records")
        ((context,),) = self.raw_query(archive, "SELECT value FROM meta WHERE key='event:1:workflow'")
        self.assertEqual(json.loads(context)["contextual_check"], marker)

    def test_second_import_keeps_the_previous_generation(self):
        with self.session() as session:
            states = legacy_states(session)
        first, first_digest, old = self.published(states)
        _, second_digest, new = self.published(states, "--no-raw-copy")
        self.assertNotEqual(first_digest, second_digest)
        self.assertNotEqual(old["id"], new["id"])
        self.assertEqual(new["previous"], {"role": "content", "sha256": first_digest})
        self.assertEqual(json.loads(self.object_bytes(first_digest)), old)
        validation = json.loads(self.object_bytes(old["validation"]["content"]["sha256"]))["payload"]
        raw = self.object_bytes(validation["source"]["bytes"]["sha256"])
        self.assertEqual(dict(self.reader.zip_read(raw)), first.members)

    def test_source_folder_is_never_written(self):
        with self.session() as session:
            commit(session, word(1))
            states = legacy_states(session)
        extra = self.source / "extra"
        extra.mkdir()
        (extra / "keep.txt").write_bytes(b"synthetic file kept alongside the database")
        if os.name == "nt":
            self.published(states)
        else:
            report = self.import_session(refusal=("watch", NO_WATCH))
            self.assertEqual(report["source_files"], [])
            self.assertIsNone(report["package"])
        for name in (f"{DATABASE}-shm", f"{DATABASE}-journal"):
            self.assertFalse((self.source / name).exists(), f"source/{name}")


def relative_diagnostics(message):
    roots = ((ROOT, "."), (Path(tempfile.gettempdir()), "temp"),
             (Path(sys.base_prefix), "python"), (Path.home(), "home"))
    for path, label in roots:
        for spelling in {str(path), path.as_posix(), str(path).replace("\\", "\\\\")}:
            message = re.sub(re.escape(spelling), label, message, flags=re.IGNORECASE if os.name == "nt" else 0)
    return re.sub(r"""(?<![\w./\\])(?:[A-Za-z]:[\\/]|\\\\|/(?!/))[^\s"'<>|]+""", "<path>", message)


def main():
    if len(sys.argv) == 3 and sys.argv[1] == "--wal-child":
        try:
            wal_child(Path(sys.argv[2]))
        except Exception as error:
            print(relative_diagnostics(f"WAL child failed: {error}"), file=sys.stderr)
            return 1
    start = perf_counter()
    stream = io.StringIO()
    loader = unittest.defaultTestLoader
    suite = unittest.TestSuite(loader.loadTestsFromTestCase(case) for case in (HeadlessReaderTests, PathBImportTests))
    result = unittest.TextTestRunner(stream=stream, verbosity=2, buffer=True).run(suite)
    if os.name != "nt" and result.wasSuccessful():
        print("The frozen reader read every emitted fixture package; "
              "the path B lock, watch and publication matrix runs only on Windows.")
    else:
        print(relative_diagnostics(stream.getvalue()), end="")
        print(f"Path B driver including build: {perf_counter() - start:.2f} seconds")
    return 0 if result.wasSuccessful() else 1


if __name__ == "__main__":
    sys.exit(main())
