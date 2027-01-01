"""Capture SQLite main and WAL bytes and read them back with Python's SQLite."""

import argparse
from contextlib import closing, contextmanager
import json
from pathlib import Path
import shutil
import sqlite3
import struct
import tempfile
from uuid import uuid4
import zlib


PAGE_SIZE = 512
FRAME_SIZE = PAGE_SIZE + 24
SESSION_SCHEMA = """CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY,value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS events(id INTEGER PRIMARY KEY,parent INTEGER,recipe TEXT NOT NULL,pre TEXT NOT NULL,post TEXT NOT NULL,certificate TEXT NOT NULL,primitive_count TEXT NOT NULL,stars INTEGER NOT NULL,total_primitives TEXT NOT NULL,total_stars INTEGER NOT NULL,depth INTEGER NOT NULL,created REAL NOT NULL,note TEXT NOT NULL,assistance TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS snapshots(name TEXT PRIMARY KEY,head INTEGER NOT NULL,labels BLOB NOT NULL,hash TEXT NOT NULL,prefs TEXT NOT NULL,created REAL NOT NULL);
"""


@contextmanager
def writer(path):
    with closing(sqlite3.connect(path)) as db:
        db.execute(f"PRAGMA page_size={PAGE_SIZE}")
        if db.execute("PRAGMA journal_mode=WAL").fetchone() != ("wal",):
            raise RuntimeError("SQLite refused WAL mode")
        db.execute("PRAGMA wal_autocheckpoint=0")
        yield db


def wal_path(path):
    return path.with_name(path.name + "-wal")


def seed_session(db, labels):
    db.executescript(SESSION_SCHEMA)
    with db:
        db.executemany("INSERT INTO meta VALUES (?,?)", [("model", "fixture"), ("head", "0"), ("prefs", "{}")])
        db.execute(
            "INSERT INTO events VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
            (0, None, "[]", "hash", "hash", "root", "0", 0, "0", 0, 0, 1700000000.25, "起点", "manual"),
        )
        db.execute(
            "INSERT INTO snapshots VALUES (?,?,?,?,?,?)",
            ("Départ", 0, zlib.compress(labels, level=0), "hash", "{}", 1700000000.5),
        )


def checkpoint(db):
    if db.execute("PRAGMA wal_checkpoint(TRUNCATE)").fetchone() != (0, 0, 0):
        raise RuntimeError("Could not checkpoint the fixture")


def encode(value):
    if isinstance(value, bytes):
        return {"blob": value.hex()}
    if isinstance(value, float):
        return {"real": struct.pack(">d", value).hex()}
    return value


def read_rows(db):
    schema = list(db.execute("SELECT type,name,tbl_name,rootpage,sql FROM sqlite_schema ORDER BY rowid"))
    rows = {}
    for kind, name, _, _, _ in schema:
        if kind != "table":
            continue
        records = []
        for rowid, *values in db.execute(f'SELECT rowid,* FROM "{name}" ORDER BY rowid'):
            if name == "events":
                # SQLite substitutes rowid for the INTEGER PRIMARY KEY column when queried.
                assert values[0] == rowid
                values[0] = None
            records.append([rowid, *(encode(value) for value in values)])
        rows[name] = records
    return {"schema": schema, "rows": rows}


def write_case(output, scratch, name, main, wal=b""):
    case = output / name
    case.mkdir()
    (case / "main.bin").write_bytes(main)
    copy = scratch / name
    copy.mkdir()
    db_path = copy / "session.sqlite3"
    db_path.write_bytes(main)
    if wal:
        (case / "wal.bin").write_bytes(wal)
        wal_path(db_path).write_bytes(wal)
    with closing(sqlite3.connect(db_path)) as db:
        expected = read_rows(db)
    (case / "expected.json").write_bytes((json.dumps(expected, ensure_ascii=False, indent=2) + "\n").encode("utf-8"))
    return expected


def big_endian_wal(wal):
    """Write the other WAL checksum word order, keeping the same page images and salts."""
    data = bytearray(wal)
    struct.pack_into(">I", data, 0, 0x377F0683)
    s0 = s1 = 0

    def checksum(block):
        nonlocal s0, s1
        for x0, x1 in struct.iter_unpack(">II", block):
            s0 = (s0 + x0 + s1) & 0xFFFFFFFF
            s1 = (s1 + x1 + s0) & 0xFFFFFFFF
        return s0, s1

    struct.pack_into(">II", data, 24, *checksum(data[:24]))
    for at in range(32, len(data), FRAME_SIZE):
        checksum(data[at : at + 8])
        struct.pack_into(">II", data, at + 16, *checksum(data[at + 24 : at + FRAME_SIZE]))
    return data


def frames_behind(wal):
    """The salts of each frame behind the last one that counts, and whether it has a commit mark."""
    frames = [wal[at : at + FRAME_SIZE] for at in range(32, len(wal) - FRAME_SIZE + 1, FRAME_SIZE)]
    order = "<" if wal[:4] == struct.pack(">I", 0x377F0682) else ">"
    s0, s1 = struct.unpack_from(">II", wal, 24)
    counts = len(frames)
    for index, frame in enumerate(frames):
        for x0, x1 in struct.iter_unpack(order + "II", frame[:8] + frame[24:]):
            s0 = (s0 + x0 + s1) & 0xFFFFFFFF
            s1 = (s1 + x1 + s0) & 0xFFFFFFFF
        if frame[8:16] != wal[16:24] or frame[16:24] != struct.pack(">II", s0, s1):
            counts = index
            break
    return [(frame[8:16], frame[4:8] != bytes(4)) for frame in frames[counts:]]


def generate(output, scratch):
    for name, labels in [("plain", b"abc"), ("overflow", bytes(range(256)) * 9)]:
        path = scratch / f"{name}.sqlite3"
        with writer(path) as db:
            seed_session(db, labels)
            checkpoint(db)
            write_case(output, scratch, name, path.read_bytes())

    path = scratch / "interior.sqlite3"
    with writer(path) as db:
        db.execute("CREATE TABLE samples(value, marker TEXT)")
        values = [None, 0, 1, -43, -300, -100_000, -10_000_000, -4_000_000_000, -(2**63), 2**63 - 1, -1.25, b"", ""]
        rowids = [-(2**63), *range(-84, 84), 2**63 - 1]
        with db:
            db.executemany(
                "INSERT INTO samples(rowid,value,marker) VALUES (?,?,?)",
                [(rowid, values[i % len(values)], f"{i:03d}/" + "x" * 180) for i, rowid in enumerate(rowids)],
            )
        checkpoint(db)
        write_case(output, scratch, "interior", path.read_bytes())

    path = scratch / "wal.sqlite3"
    with writer(path) as db:
        seed_session(db, b"abc")
        main = path.read_bytes()
        first = wal_path(path).read_bytes()
        first_rows = read_rows(db)
        with db:
            db.execute("UPDATE meta SET value='1' WHERE key='head'")
        second = wal_path(path).read_bytes()
        second_rows = read_rows(db)
        with db:
            db.execute("UPDATE meta SET value='2' WHERE key='head'")
            db.execute("UPDATE snapshots SET prefs=?", ('{"new":true}',))
        full = wal_path(path).read_bytes()
        full_rows = read_rows(db)
        assert len(main) == PAGE_SIZE and path.read_bytes() == main
        assert len(second) > len(first) and second.startswith(first) and full.startswith(second)
        assert len(full) >= len(second) + 2 * FRAME_SIZE
        assert struct.unpack_from(">I", full, len(full) - FRAME_SIZE + 4)[0] != 0

        bad_checksum = bytearray(full)
        bad_checksum[len(first) + 16] ^= 1
        for name, wal, committed in [
            ("wal-only", full, full_rows),
            ("wal-torn", full[:-13], second_rows),
            ("wal-bad-checksum", bad_checksum, first_rows),
            ("wal-uncommitted", full[:-FRAME_SIZE], second_rows),
            ("wal-big-endian", big_endian_wal(full), full_rows),
        ]:
            expected = write_case(output, scratch, name, main, wal)
            assert expected == committed, name

        checkpoint(db)
        main = path.read_bytes()
        with db:
            db.execute("INSERT INTO meta VALUES ('wal-only','new row after the checkpoint')")
        assert path.read_bytes() == main
        expected = write_case(output, scratch, "wal-mixed", main, wal_path(path).read_bytes())
        assert expected == read_rows(db)

    # What SQLite itself leaves behind the frames that count: frames of a transaction that was written out and taken back,
    # which have no commit mark and this log's salts, or none where SQLite had written an earlier page again, and frames of
    # the log before, which have marks and other salts.
    path = scratch / "rest.sqlite3"
    with writer(path) as db:
        seed_session(db, b"abc")
        main = path.read_bytes()
        db.execute("PRAGMA cache_size=1")
        db.execute("BEGIN")
        for number in range(40):
            db.execute("INSERT INTO meta VALUES (?,?)", (f"taken back {number:02d}", "x" * 300))
        db.rollback()
        with db:
            db.execute("UPDATE meta SET value='1' WHERE key='head'")
        wal = wal_path(path).read_bytes()
        rest = frames_behind(wal)
        assert {salts for salts, _ in rest} == {wal[16:24], bytes(8)} and not any(mark for _, mark in rest)
        assert write_case(output, scratch, "wal-rolled-back", main, wal) == read_rows(db)

        if db.execute("PRAGMA wal_checkpoint(RESTART)").fetchone()[0] != 0:
            raise RuntimeError("Could not restart the log")
        main = path.read_bytes()
        with db:
            db.execute("UPDATE meta SET value='2' WHERE key='head'")
        wal = wal_path(path).read_bytes()
        rest = frames_behind(wal)
        assert any(mark for _, mark in rest) and all(salts != wal[16:24] for salts, _ in rest)
        assert write_case(output, scratch, "wal-restarted", main, wal) == read_rows(db)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="compare regenerated expected rows with the fixtures")
    check = parser.parse_args().check
    fixtures = Path(__file__).resolve().parent
    temp = Path(tempfile.gettempdir()).resolve()
    scratch = temp / f"cx-lp6-sqlite-{uuid4().hex}"
    scratch.mkdir()
    try:
        generated = scratch / "generated"
        generated.mkdir()
        generate(generated, scratch)
        for case in sorted(generated.iterdir()):
            target = fixtures / case.name
            if check:
                reference = "expected.json"
                if json.loads((case / reference).read_bytes()) != json.loads((target / reference).read_bytes()):
                    raise SystemExit(f"SQLite fixture rows differ for {case.name}")
            else:
                target.mkdir(exist_ok=True)
                for file in case.iterdir():
                    (target / file.name).write_bytes(file.read_bytes())
        print(f"{'Verified' if check else 'Wrote'} {len(list(generated.iterdir()))} SQLite fixtures")
    finally:
        if scratch.resolve().parent == temp:
            shutil.rmtree(scratch)


if __name__ == "__main__":
    main()
