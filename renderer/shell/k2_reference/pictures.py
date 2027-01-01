"""Match each driver picture of a K2 unit to the one delivered host frame on screen.

Clocks and tie:
- Host stream (stream.jsonl, renderer/bridge/host/src/evidence.rs os::now): Windows
  QueryPerformanceCounter in integer nanoseconds (ticks * 1_000_000_000 // freq).
- Driver private record (choices.jsonl, private_record.py): time.perf_counter_ns(),
  the same Windows QPC counter and boot epoch within one launch.
- Driver log (record.py): wall-clock time.time(), untied. Its `seen` rows carry `capture`, the same counter before and
  after the last look that window.py took; that look shows what the kept picture shows. A row without it matches nothing.
- The host tells of a picture that stands only until one of its frames is confirmed (evidence.rs, `Shown`), so the frame
  that is matched is the first one that showed it, and the many after it are no other candidates.
- `past` of a frame holds what the host told of that very frame. It tells an earlier state once, at the first frame that
  shows it, so an empty list does not say that no earlier state stands in the picture.
- Uncertainty: host delivery.at lags present completion while the next frame may appear
  from its frame.at submission; QPC rounding and scheduling add slack. UNCERTAINTY_NS
  (5_000_000 ns = 5 ms, strictly > 0) is counted against every match: capture [before, after]
  matches frame F iff delivery_at + U < before and no later frame on that (device, surface)
  was submitted with submit_at <= after + U.

Usage: python -B renderer/shell/k2_reference/pictures.py UNIT_FOLDER --out FILE
Standard library only. Writes nothing into UNIT_FOLDER; never replaces an existing FILE.
"""
from __future__ import annotations

import argparse, hashlib, json, sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))
import record  # noqa: E402

STREAM_FMT, CHOICES_FMT = "c600-k2-evidence-1", "c600-k2-choices-1"
HEADER_KEYS = frozenset({"attempt", "build", "fixture", "format", "unit"})
MAX_LINE, UNCERTAINTY_NS = 4_096, 5_000_000
COPY_SHIFT = 32  # the k-th practice copy of launch n writes its rows as launch (n << 32) | k


class StreamError(ValueError):
    """Stream, choices, or evidence is damaged, cut, or contradictory."""


class Scope:
    """What the rows of one launch, or of one practice copy that it opened, have said so far."""

    def __init__(self, at: int) -> None:
        self.heads, self.stopped = {"driver": (1, at), "host": (0, 0)}, False
        self.by_key, self.last_sub, self.last_del = {}, {}, {}


def canonical(value: object) -> bytes:
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False, allow_nan=False).encode("utf-8")


def _sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def _nat(obj: dict, key: str) -> int:
    val = obj.get(key)
    if type(val) is not int or val < 0:
        raise StreamError(f"invalid natural field {key}")
    return val


def _hex64(obj: dict, key: str) -> str:
    val = obj.get(key)
    if type(val) is not str or len(val) != 64 or any(c not in "0123456789abcdef" for c in val):
        raise StreamError(f"invalid digest field {key}")
    return val


def read_chain(path: Path, expected_fmt: str) -> tuple[dict, list[dict]]:
    """The header and the bodies, read line by line: a unit that plays for days writes far more than a short one's 256 MiB."""
    header, bodies, prev = None, [], ""
    try:
        with open(path, "rb") as file:
            for idx, line in enumerate(file):
                if not line.endswith(b"\n"):
                    raise StreamError("stream is empty or cut off")
                if len(line) > MAX_LINE:
                    raise StreamError("stream line exceeds limit")
                line = line[:-1]
                try:
                    row = json.loads(line.decode("utf-8"))
                except (UnicodeError, ValueError):
                    raise StreamError("stream line is not valid JSON") from None
                if idx == 0:
                    if not isinstance(row, dict) or set(row) != HEADER_KEYS or row.get("format") != expected_fmt \
                            or not all(type(v) is str for v in row.values()) or canonical(row) != line:
                        raise StreamError("stream header is invalid or non-canonical")
                    header = row
                elif not isinstance(row, dict) or set(row) != {"body", "n", "prev"} or canonical(row) != line \
                        or row["n"] != idx or row["prev"] != prev or not isinstance(row["body"], dict):
                    raise StreamError("stream hash chain is broken")
                else:
                    bodies.append(row["body"])
                prev = _sha(line)
    except OSError as exc:
        raise StreamError(f"cannot read chain file ({type(exc).__name__})") from None
    if header is None:
        raise StreamError("stream is empty or cut off")
    return header, bodies


def parse_stream(path: Path, ends: dict[int, int] | None = None) -> tuple[dict, dict[int, dict[tuple[int, int], list[dict]]], dict[int, int]]:
    """The header, the frames of each launch and of each practice copy, and when each of them stopped. Lost rows refuse the stream. Only
    with `ends` may the last ones of a launch be missing, never a copy's: the host hands over no row after the first that it lost, so
    what stands before is whole. `ends` then gets the time of the last row that arrived, and whether the loss is one that a unit can
    bear is the judge's to say."""
    header, bodies = read_chain(path, STREAM_FMT)
    if not bodies:
        raise StreamError("stream has no launches")
    launches: dict[int, dict[tuple[int, int], list[dict]]] = {}
    lno, open_launch, scopes, stops = 0, False, {}, {}
    for body in bodies:
        kind, sender = body.get("kind"), body.get("from")
        if sender not in ("driver", "host") or type(kind) is not str:
            raise StreamError("stream row has unknown sender or kind")
        at, launch, seq = _nat(body, "at"), _nat(body, "launch"), _nat(body, "seq")
        if not open_launch:
            if (sender, kind, launch, seq) != ("driver", "launch", lno + 1, 1):
                raise StreamError("launch does not begin with driver launch row")
            lno, open_launch, launches[lno], scopes = launch, True, {}, {launch: Scope(at)}
            continue
        if launch >> COPY_SHIFT == lno and sender == "host" and launch not in scopes:
            scopes[launch], launches[launch] = Scope(0), {}
        scope = scopes.get(launch)
        if scope is None:
            raise StreamError("stream sequence, launch, or clock order error")
        p_seq, p_at = scope.heads[sender]
        lost = _nat(body, "lost") if (sender, kind) == ("host", "stop") else 0
        if ends is not None and lost and launch == lno and seq == p_seq + 1 + lost:
            ends[lno], p_seq = p_at, seq - 1
        if (scope.stopped and (sender, kind) != ("driver", "exit")) or seq != p_seq + 1 or at < p_at:
            raise StreamError("stream sequence, launch, or clock order error")
        scope.heads[sender] = (seq, at)
        by_key, last_sub, last_del = scope.by_key, scope.last_sub, scope.last_del
        if sender == "host" and kind in ("frame", "delivery", "past"):
            key = (_nat(body, "epoch"), _nat(body, "id"), _nat(body, "row"), _nat(body, "frame"))
            ds, gs = (key[0], key[1]), (key[2], key[3])
            if kind == "frame":
                if key in by_key or (ds in last_sub and gs <= last_sub[ds]):
                    raise StreamError("duplicate or out-of-order frame key")
                last_sub[ds] = gs
                rec = {"device": key[0], "surface": key[1], "generation": key[2], "sequence": key[3],
                       "order": _nat(body, "order"), "previews": _nat(body, "previews"), "state": _hex64(body, "state"),
                       "actions": _nat(body, "actions"), "submit_at": at, "delivery_at": None, "past": []}
                by_key[key] = rec
                launches[launch].setdefault(ds, []).append(rec)
            elif kind == "delivery":
                rec = by_key.get(key)
                if rec is None or rec["delivery_at"] is not None or at < rec["submit_at"] or (ds in last_del and gs <= last_del[ds]):
                    raise StreamError("invalid or out-of-order delivery row")
                last_del[ds], rec["delivery_at"] = gs, at
            elif (rec := by_key.get(key)) is not None:
                rec["past"].append({"order": _nat(body, "order"), "state": _hex64(body, "state")})
            else:
                raise StreamError("past row without prior frame")
        elif sender == "host" and kind == "stop":
            if lost and (ends is None or launch not in ends):
                raise StreamError("host lost rows in launch")
            scope.stopped, stops[launch] = True, at
        elif sender == "driver" and kind == "exit":
            if not all(scope.stopped for scope in scopes.values()):
                raise StreamError("launch exited without host stop row")
            open_launch = False
    if open_launch:
        raise StreamError("stream cut off before launch exit")
    return header, launches, stops


def parse_choices(path: Path, stream_header: dict, launches: dict) -> dict[int, dict]:
    header, bodies = read_chain(path, CHOICES_FMT)
    if any(header[k] != stream_header[k] for k in ("attempt", "build", "fixture", "unit")):
        raise StreamError("choices header disagrees with stream header")
    heads, looks = {}, {}
    for body in bodies:
        if body.get("from") != "driver" or type(body.get("kind")) is not str:
            raise StreamError("invalid choices row")
        lno, seq, at = _nat(body, "launch"), _nat(body, "seq"), _nat(body, "at")
        p_seq, p_at = heads.get(lno, (0, 0))
        if lno not in launches or seq != p_seq + 1 or at < p_at:
            raise StreamError("choices launch, sequence, or clock error")
        heads[lno] = (seq, at)
        if body["kind"] == "look":
            looks[_nat(body, "row")] = body
    return looks


def _match_one(surfaces: dict[tuple[int, int], list[dict]], capture: object, uncertainty_ns: int,
               want_device: int | None, want_surface: int | None) -> tuple[dict | None, str | None]:
    if not (isinstance(capture, list) and len(capture) == 2 and all(type(t) is int for t in capture) and 0 <= capture[0] <= capture[1]):
        return None, "no capture interval on stream clock"
    before, after = capture
    scoped = {ds: fl for ds, fl in surfaces.items() if (want_device is None or ds[0] == want_device) and (want_surface is None or ds[1] == want_surface)}
    if not scoped:
        return None, "no frame on capture device or surface"
    possible = []
    for ds, fl in scoped.items():
        # A frame is gone once a later one was delivered before the capture.
        first = max((i for i, rec in enumerate(fl) if rec["delivery_at"] is not None and rec["delivery_at"] + uncertainty_ns < before), default=0)
        possible += [(ds, rec) for rec in fl[first:] if rec["submit_at"] <= after + uncertainty_ns]
    if not possible:
        return None, "no delivered frame before capture"
    if len(possible) > 1:
        if len({ds for ds, _ in possible}) > 1:
            return None, "multiple devices or surfaces possible"
        return None, "unconfirmed frame in capture window" if any(r["delivery_at"] is None for _, r in possible) else "multiple frames possible"
    only = possible[0][1]
    if only["delivery_at"] is None:
        return None, "submitted frame not delivered"
    if only["delivery_at"] + uncertainty_ns >= before:
        return None, "delivery within clock uncertainty of capture"
    return dict(only), None


def _copy_on_screen(launches: dict, stops: dict[int, int], parent: int, capture: object, uncertainty_ns: int) -> int | None:
    """The one practice copy of `parent` that can have been open while the driver looked at a copy's window: it had delivered a picture
    by then, and it had not stopped before."""
    if not (isinstance(capture, list) and len(capture) == 2 and all(type(t) is int for t in capture)):
        return None
    shown = [no for no, surfaces in launches.items() if no >> COPY_SHIFT == parent and stops[no] + uncertainty_ns >= capture[0] and any(
        rec["delivery_at"] is not None and rec["delivery_at"] <= capture[1] for frames in surfaces.values() for rec in frames)]
    return shown[0] if len(shown) == 1 else None


def match_unit(unit_folder: Path, *, stream: Path | None = None, choices: Path | None = None,
               uncertainty_ns: int = UNCERTAINTY_NS) -> list[dict]:
    if type(uncertainty_ns) is not int or uncertainty_ns <= 0:
        raise ValueError("clock uncertainty must be a positive integer in nanoseconds")
    ev_dir = unit_folder / "evidence" if (unit_folder / "evidence" / "log-1.jsonl").is_file() else unit_folder
    stream_path = stream or next((p for p in (unit_folder / "stream.jsonl", unit_folder / "record" / "stream.jsonl", ev_dir / "stream.jsonl") if p.is_file()), None)
    if not (ev_dir / "log-1.jsonl").is_file() or stream_path is None:
        raise StreamError("evidence log or private stream is missing")
    choices_path = choices or next((p for p in (unit_folder / "choices.jsonl", unit_folder / "record" / "choices.jsonl", ev_dir / "choices.jsonl") if p.is_file()), None)
    try:
        rows, _, torn = record.read(ev_dir)
        if torn:
            raise StreamError("evidence log has a cut line")
        record.pictures(ev_dir, rows)
    except record.Damaged:
        raise StreamError("evidence log or picture digest is damaged") from None
    ends: dict[int, int] = {}
    stream_header, launches, stops = parse_stream(stream_path, ends)
    looks = parse_choices(choices_path, stream_header, launches) if choices_path else {}
    out, opened = [], 0
    for row in rows:
        opened += row.get("kind") == "opened"
        if row.get("kind") != "seen":
            continue
        look_row = looks.get(row["n"])
        if look_row is not None and look_row.get("frame") != row.get("frame"):
            raise StreamError("choices look digest disagrees with evidence row")
        launch = look_row["launch"] if look_row is not None else row.get("launch", opened or 1)
        look_no = _nat(look_row, "look") if look_row is not None else len(out) + 1
        cap = row.get("capture")
        if look_row is not None and isinstance(cap, list) and len(cap) == 2 and all(type(t) is int for t in cap) and look_row["at"] < cap[1]:
            raise StreamError("choices look time precedes capture end")
        own = _copy_on_screen(launches, stops, launch, cap, uncertainty_ns) if row.get("copy") is True else launch
        matched, reason = _match_one(launches[own], cap, uncertainty_ns, row.get("device"), row.get("surface")) if own in launches else \
            (None, "no stream data for launch" if own is not None else "not exactly one practice copy was open")
        if matched is not None and own in ends and cap[1] + uncertainty_ns >= ends[own]:
            matched, reason = None, "the host lost its rows from here on"
        out.append({"capture": cap if isinstance(cap, list) else None, "frame": matched, "image": row["frame"],
                    "launch": own if own in launches else launch, "look": look_no, "reason": reason})
    return out


def write_output(unit_folder: Path, out_path: Path, payload: object) -> None:
    unit_res, parent_res = unit_folder.resolve(), out_path.parent.resolve()
    if parent_res == unit_res or parent_res.is_relative_to(unit_res) or not parent_res.is_dir():
        raise ValueError("output file must lie in an existing directory outside the unit folder")
    try:
        with open(parent_res / out_path.name, "xb") as handle:
            handle.write(canonical(payload) + b"\n")
    except FileExistsError:
        raise ValueError("output file already exists") from None
    except OSError as exc:
        raise ValueError(f"cannot write output file ({type(exc).__name__})") from None


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="Match K2 unit pictures to delivered host frames.")
    ap.add_argument("unit_folder", type=Path)
    ap.add_argument("--out", required=True, type=Path)
    ap.add_argument("--stream", type=Path, default=None)
    ap.add_argument("--choices", type=Path, default=None)
    ap.add_argument("--uncertainty-ns", type=int, default=UNCERTAINTY_NS)
    args = ap.parse_args(argv)
    try:
        if not args.unit_folder.is_dir():
            raise StreamError("unit folder does not exist")
        write_output(args.unit_folder, args.out, match_unit(args.unit_folder, stream=args.stream, choices=args.choices, uncertainty_ns=args.uncertainty_ns))
    except (StreamError, ValueError) as exc:
        sys.stderr.write(f"error: {exc}\n")
        return 2
    except Exception as exc:
        sys.stderr.write(f"error: {type(exc).__name__}\n")
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
