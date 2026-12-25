"""K2 human-time model for a played solve (rules-time / K2-J07).

Recomputes every verdict from raw bytes of calibration, holdout, optional
played run, and the pinned coefficient file. Standard library only; exact
rational arithmetic from JSON text on; math.inf only for unbounded upper ends.
"""
from __future__ import annotations

import argparse, hashlib, json, math, re, sys
from collections import defaultdict
from decimal import Decimal
from fractions import Fraction
from pathlib import Path
from typing import Any

LABEL = "played by an agent, timed by a model of a person"
FORMAT_COEFFICIENTS = "m600-k2-time-coefficients/2"
FORMAT_STRETCH = "m600-k2-person-stretch/1"
FORMAT_RUN = "m600-k2-agent-run/1"
FORMAT_REPORT = "m600-k2-time-report/2"
THRESHOLD_SECONDS = Fraction(360_000)
MIN_REPS_PUBLISHED, MIN_REPS_EMPIRICAL = 5, 19
MAX_EXPONENT, MAX_NUMBER_LEN = 30, 128
VERDICT_WITHIN = "within 100 hours"
VERDICT_WITHIN_ALLOWANCES = "within 100 hours, with the owner's allowances for thinking"
VERDICT_ABOVE = "above"
VERDICT_NOT_PROVABLE = "not provable"
OBSERVED_CLAIM = "under exchangeable episodes, the next single episode lies below this upper end with probability 95%; nothing more is claimed"
SIMPLE_REP_RULES = {
    "with_published_range": {"min": MIN_REPS_PUBLISHED, "reason": "largest of 5 exceeds the person's median with probability 1 - 1/32 = 96.9% (4 gives 93.75%)"},
    "without_published_range": {"min": MIN_REPS_EMPIRICAL, "reason": "observations stand alone; under exchangeability the next lies below the max of 19 with probability 95%"},
}
COEFFICIENTS_PATH = Path(__file__).resolve().with_name("time_coefficients.json")
COEFFICIENTS_PIN = "ee814c15dda1ecb9d0784cf8d9029e3083cce5296e180b2e4e9e235533d2f60b"

EPISODE_KINDS = ("key", "point", "press", "device_change", "routine_prep", "read_prose", "drag", "scroll", "complex", "wait", "excluded")
SIMPLE_CLASSES = ("key_prose", "key_code", "point", "press", "device_change", "routine_prep", "read_prose", "drag", "scroll")
RESERVED_COMPLEX_NAMES = frozenset((*SIMPLE_CLASSES, "wait", "excluded", "unlisted", "unexplained"))
EXCLUDED_REASONS = frozenset({"model_latency", "screenshot", "driver_pause"})
NON_PROSE_PANELS = frozenset({"editor", "scriptview", "canvas", "global", "local"})
BRANCHES = frozenset({"main", "failed"})
ORBITS = frozenset({"unassigned", "global"} | {f"O{i:02d}" for i in range(35)})
PANELS = frozenset((
    "unassigned library scripts inspector slot.1 slot.2 tune problems console tasks history appearance tokens tuning "
    "editor preview canvas scriptview greybox reference gallery research global local cards keymap rail jumble.word "
    "jumble.corrections focus_layer.editor tools.cycles tools.residuals tools.protection-check tools.macro-facts "
    "tools.compare-macros tools.structure"
).split())
FUNCTIONS = frozenset((
    "unassigned app appearance block buffer camera card command density display endgame evidence explore file filter "
    "grip help history input intent job jumble keyboard keymap layout learn library list look macro menu motion "
    "object operation orbit palette pane panel preview protection radial recording reference research script session "
    "set settings setup solve status structure target theme token transient tuning twist type view work worksheet workspace"
).split())

_EVENT_ID_RE = re.compile(r"^e(?:0|[1-9][0-9]{0,18})$")
_HEX64_RE = re.compile(r"^[0-9a-f]{64}$")
_CLASS_RE = re.compile(r"^[a-z][a-z0-9_]{0,63}$")
_DECIMAL_RE = re.compile(r"^[+-]?(?:[0-9]+(?:\.[0-9]+)?|\.[0-9]+)(?:[eE]([+-]?[0-9]+))?$")
_RATIONAL_RE = re.compile(r"^[+-]?[0-9]+/[1-9][0-9]*$")
_ENVELOPE_KEYS = frozenset({"format", "event_count", "lost_events", "source_digest", "span_start", "span_end", "episodes"})
_BASE_EP_KEYS = frozenset({"event_id", "kind", "start", "end"})
_TAG_KEYS = frozenset({"panel", "function", "orbit", "branch"})
_KIND_REQ = {"key": frozenset({"stratum", "count"}), "complex": frozenset({"class_name"}), "excluded": frozenset({"reason"}), "wait": frozenset()}


def _req(cond: bool, msg: str) -> None:
    if not cond:
        raise ValueError(msg)

def _sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()

def _add_hi(a: Fraction | float, b: Fraction | float) -> Fraction | float:
    return math.inf if (isinstance(a, float) or isinstance(b, float)) else a + b

def _parse_text_num(token: str, field: str) -> Fraction:
    _req(len(token) <= MAX_NUMBER_LEN, f"{field}: numeric token too long")
    m = _DECIMAL_RE.fullmatch(token)
    if m:
        _req(m.group(1) is None or abs(int(m.group(1))) <= MAX_EXPONENT, f"{field}: exponent out of bounds ({token!r})")
        return Fraction(Decimal(token))
    _req(bool(_RATIONAL_RE.fullmatch(token)), f"{field}: invalid exact number {token!r}")
    return Fraction(token)

def _loads_strict(raw: bytes, role: str) -> Any:
    _req(isinstance(raw, bytes), f"{role}: expected raw bytes")
    try:
        text = raw.decode("utf-8")
    except UnicodeDecodeError as exc:
        raise ValueError(f"{role}: invalid UTF-8") from exc
    def no_dups(pairs: list[tuple[str, Any]]) -> dict[str, Any]:
        out: dict[str, Any] = {}
        for k, v in pairs:
            _req(k not in out, f"{role}: duplicate JSON key {k!r}")
            out[k] = v
        return out
    return json.loads(text, parse_float=lambda tok: _parse_text_num(tok, role),
                      parse_constant=lambda tok: (_ for _ in ()).throw(ValueError(f"{role}: non-finite constant {tok!r}")),
                      object_pairs_hook=no_dups)

def _exact(value: Any, field: str, *, allow_zero: bool = True) -> Fraction:
    _req(not isinstance(value, (bool, float)) and value is not None, f"{field}: expected exact rational")
    out = value if isinstance(value, Fraction) else (Fraction(value) if type(value) is int else (_parse_text_num(value, field) if type(value) is str else None))
    _req(out is not None and out >= 0 and (allow_zero or out > 0), f"{field}: out of domain ({value!r})")
    return out

def _int_min(value: Any, field: str, lo: int) -> int:
    _req(type(value) is int and value >= lo, f"{field}: expected int >= {lo}, got {value!r}")
    return value

def _keys(obj: Any, required: frozenset[str], optional: frozenset[str], where: str) -> dict[str, Any]:
    _req(isinstance(obj, dict), f"{where}: expected JSON object")
    ks = frozenset(obj)
    _req(not (required - ks) and not (ks - (required | optional)), f"{where}: missing {sorted(required - ks)}, unknown {sorted(ks - (required | optional))}")
    return obj

def _fmt_frac(v: Fraction | float) -> str:
    if isinstance(v, float):
        if math.isinf(v) and v > 0:
            return "infinity"
        raise TypeError(f"unexpected float in exact output: {v!r}")
    return f"{v.numerator}/{v.denominator}"

def _fmt_dec(v: Fraction | float, *, round_up: bool) -> str:
    if isinstance(v, float):
        return "infinity"
    whole = math.ceil(v * 100) if round_up else math.floor(v * 100)
    ip, fp = divmod(abs(whole), 100)
    return f"{'-' if whole < 0 else ''}{ip}.{fp:02d}"

def _rel_errors(actual: Fraction, lo: Fraction, hi: Fraction | float) -> dict[str, Fraction | None]:
    if actual <= 0 or isinstance(hi, float):
        return {"lower": None, "upper": None, "midpoint": None}
    mid = (lo + hi) / Fraction(2)
    return {"lower": (lo - actual) / actual, "upper": (hi - actual) / actual, "midpoint": (mid - actual) / actual}

def to_jsonable(obj: Any) -> Any:
    """Serialize Fractions as 'n/d', math.inf as 'infinity', and None as null."""
    if obj is None or isinstance(obj, (bool, int, str)):
        return obj
    if isinstance(obj, (Fraction, float)):
        return _fmt_frac(obj)
    if isinstance(obj, dict):
        return {str(k): to_jsonable(v) for k, v in obj.items()}
    if isinstance(obj, (list, tuple)):
        return [to_jsonable(x) for x in obj]
    raise TypeError(f"cannot serialize {type(obj).__name__}")


def _parse_coefficients(raw: bytes) -> dict[str, Any]:
    doc = _keys(_loads_strict(raw, "coefficients"), frozenset({"format", "label", "references", "simple", "thinking"}), frozenset(), "coefficients")
    _req(doc["format"] == FORMAT_COEFFICIENTS and doc["label"] == LABEL, "coefficients: unsupported format or label")
    _req(isinstance(doc["references"], list) and bool(doc["references"]), "coefficients: non-empty references required")
    refs = []
    for i, ref in enumerate(doc["references"]):
        r = _keys(ref, frozenset({"id", "citation", "url"}), frozenset(), f"references[{i}]")
        _req(all(type(r[k]) is str and r[k] and r[k].strip() == r[k] for k in ("id", "citation", "url")), f"references[{i}]: invalid string")
        refs.append({k: r[k] for k in ("id", "citation", "url")})
    simple_raw = _keys(doc["simple"], frozenset(SIMPLE_CLASSES), frozenset(), "coefficients.simple")
    simple: dict[str, dict[str, Any]] = {}
    for cls in SIMPLE_CLASSES:
        s = _keys(simple_raw[cls], frozenset({"unit", "direction", "value", "range", "range_kind", "source"}), frozenset(), f"simple.{cls}")
        _req(s["direction"] in ("direct", "inverse_rate") and s["range_kind"] in ("published", "published_point", "model_choice", "none"), f"simple.{cls}: invalid kind")
        _req(all(type(s[k]) is str and s[k] and s[k].strip() == s[k] for k in ("unit", "source")), f"simple.{cls}: invalid unit/source")
        val = None if s["value"] is None else _exact(s["value"], f"simple.{cls}.value", allow_zero=False)
        if s["range"] is None:
            _req(s["range_kind"] == "none", f"simple.{cls}: null range requires range_kind 'none'")
            rng = None
        else:
            _req(s["range_kind"] != "none" and isinstance(s["range"], list) and len(s["range"]) == 2, f"simple.{cls}: invalid range")
            lo, hi = _exact(s["range"][0], f"simple.{cls}.range[0]", allow_zero=(s["direction"] != "inverse_rate")), _exact(s["range"][1], f"simple.{cls}.range[1]", allow_zero=False)
            _req(hi >= lo, f"simple.{cls}: reversed range")
            rng = (lo, hi)
        simple[cls] = {"unit": s["unit"], "direction": s["direction"], "value": val, "range": rng, "range_kind": s["range_kind"], "source": s["source"]}
    thinking_raw = doc["thinking"]
    _req(isinstance(thinking_raw, dict) and bool(thinking_raw), "coefficients.thinking: non-empty object required")
    thinking: dict[str, dict[str, Any]] = {}
    for cls, entry in thinking_raw.items():
        _req(bool(_CLASS_RE.fullmatch(cls)) and cls not in RESERVED_COMPLEX_NAMES, f"thinking.{cls}: invalid class name")
        t = _keys(entry, frozenset({"unit", "allowance_seconds", "source"}), frozenset(), f"thinking.{cls}")
        _req(t["unit"] == "seconds/episode" and t["source"] == "owner's allowance", f"thinking.{cls}: invalid unit/source")
        allow = None if t["allowance_seconds"] is None else _exact(t["allowance_seconds"], f"thinking.{cls}.allowance_seconds", allow_zero=False)
        thinking[cls] = {"unit": t["unit"], "allowance_seconds": allow, "source": t["source"]}
    canonical = {
        "format": doc["format"], "label": doc["label"], "references": refs,
        "simple": {c: {**s, "value": None if s["value"] is None else _fmt_frac(s["value"]), "range": None if s["range"] is None else [_fmt_frac(s["range"][0]), _fmt_frac(s["range"][1])]} for c, s in sorted(simple.items())},
        "thinking": {c: {"unit": t["unit"], "allowance_seconds": None, "source": t["source"]} for c, t in sorted(thinking.items())},
    }
    pin = _sha256(json.dumps(canonical, sort_keys=True, separators=(",", ":")).encode("utf-8"))
    _req(pin == COEFFICIENTS_PIN, f"coefficients pin mismatch (got {pin}, expected {COEFFICIENTS_PIN})")
    return {"simple": simple, "thinking": thinking, "pin_digest": pin}


def _sweep(episodes: list[dict[str, Any]], span_start: Fraction, span_end: Fraction) -> dict[str, Any]:
    points: dict[Fraction, list[tuple[str, int, int]]] = defaultdict(list)
    points[span_start], points[span_end] = [], []
    wait_raw = excl_raw = Fraction(0)
    excl_by_reason: dict[str, Fraction] = defaultdict(Fraction)
    for idx, ep in enumerate(episodes):
        s, e, kind = ep["start"], ep["end"], ep["kind"]
        if e == s:
            continue
        tag = kind if kind in ("wait", "excluded") else "work"
        if kind == "wait":
            wait_raw += e - s
        elif kind == "excluded":
            excl_raw += e - s
            excl_by_reason[ep["reason"]] += e - s
        points[s].append((tag, 1, idx))
        points[e].append((tag, -1, idx))
    active_work = active_excl = 0
    active_waits: set[int] = set()
    work_ov = wait_union = wait_ov = wait_under = excl_eff = unexp = Fraction(0)
    pw_lo: dict[int, Fraction] = defaultdict(Fraction)
    pw_hi: dict[int, Fraction] = defaultdict(Fraction)
    prev_t: Fraction | None = None
    for t in sorted(points):
        if prev_t is not None and t > prev_t:
            dt = t - prev_t
            if active_work > 1:
                work_ov += dt
            if active_waits:
                wait_union += dt
                wait_ov += (len(active_waits) - 1) * dt
                owner = min(active_waits)
                pw_hi[owner] += dt
                if active_work > 0:
                    wait_under += dt
                else:
                    pw_lo[owner] += dt
            elif active_work == 0:
                if active_excl > 0:
                    excl_eff += dt
                else:
                    unexp += dt
        for tag, delta, idx in points[t]:
            if tag == "wait":
                active_waits.add(idx) if delta > 0 else active_waits.discard(idx)
            elif tag == "work":
                active_work += delta
            else:
                active_excl += delta
        prev_t = t
    return {
        "work_overlap_seconds": work_ov, "wait_raw_seconds": wait_raw, "wait_union_seconds": wait_union,
        "wait_overlap_deducted_seconds": wait_ov, "wait_under_work_seconds": wait_under,
        "wait_charged_lower_seconds": wait_union - wait_under, "wait_charged_upper_seconds": wait_union,
        "per_wait_lower": dict(pw_lo), "per_wait_upper": dict(pw_hi), "excluded_raw_seconds": excl_raw,
        "excluded_effective_seconds": excl_eff, "excluded_by_reason": dict(excl_by_reason), "unexplained_seconds": unexp,
    }


def _parse_episode_file(raw: bytes, expected_format: str, role: str, known_thinking: frozenset[str]) -> tuple[dict[str, Any], list[str]]:
    doc = _keys(_loads_strict(raw, role), _ENVELOPE_KEYS, frozenset(), role)
    _req(doc["format"] == expected_format, f"{role}: expected format {expected_format!r}, got {doc['format']!r}")
    event_count, lost_events = _int_min(doc["event_count"], f"{role}.event_count", 0), _int_min(doc["lost_events"], f"{role}.lost_events", 0)
    _req(type(doc["source_digest"]) is str and bool(_HEX64_RE.fullmatch(doc["source_digest"])), f"{role}.source_digest: invalid sha256")
    span_start, span_end = _exact(doc["span_start"], f"{role}.span_start"), _exact(doc["span_end"], f"{role}.span_end")
    _req(span_end >= span_start, f"{role}: span_end before span_start")
    raw_eps = doc["episodes"]
    _req(isinstance(raw_eps, list) and (bool(raw_eps) or event_count > 0), f"{role}: expected non-empty episodes list")
    issues = ([f"{role}: {lost_events} lost event(s) reported"] if lost_events > 0 else []) + (
        [f"{role}: event_count mismatch ({event_count} declared, {len(raw_eps)} present)"] if len(raw_eps) != event_count else []
    )
    seen_ids: set[str] = set()
    prev_start: Fraction | None = None
    max_work_end: Fraction | None = None
    work_overlapped = False
    parsed_eps: list[dict[str, Any]] = []
    for i, item in enumerate(raw_eps):
        loc = f"{role}.episodes[{i}]"
        _req(isinstance(item, dict) and item.get("kind") in EPISODE_KINDS, f"{loc}: invalid episode or kind")
        kind = item["kind"]
        _keys(item, _BASE_EP_KEYS | _KIND_REQ.get(kind, frozenset({"count"})), _TAG_KEYS | ({"count"} if kind == "complex" else set()), loc)
        eid = item["event_id"]
        _req(type(eid) is str and bool(_EVENT_ID_RE.fullmatch(eid)), f"{loc}.event_id: expected opaque id e<n>")
        if eid in seen_ids:
            issues.append(f"{role}: duplicate event_id {eid}")
        seen_ids.add(eid)
        start, end = _exact(item["start"], f"{loc}.start"), _exact(item["end"], f"{loc}.end")
        _req(end >= start and start >= span_start and end <= span_end and (prev_start is None or start >= prev_start), f"{loc}: invalid or reversed [start, end]")
        prev_start = start
        panel, func, orbit, branch = item.get("panel", "unassigned"), item.get("function", "unassigned"), item.get("orbit", "unassigned"), item.get("branch", "main")
        _req(panel in PANELS and func in FUNCTIONS and orbit in ORBITS and branch in BRANCHES, f"{loc}: unknown panel, function, orbit, or branch")
        ep: dict[str, Any] = {"event_id": eid, "kind": kind, "start": start, "end": end, "panel": panel, "function": func, "orbit": orbit, "branch": branch}
        if kind == "key":
            _req(item["stratum"] in ("prose", "code"), f"{loc}.stratum: expected 'prose' or 'code'")
            ep["count"], ep["class"] = _int_min(item["count"], f"{loc}.count", 1), f"key_{item['stratum']}"
        elif kind == "complex":
            cname, cnt = item["class_name"], item.get("count", 1)
            _req(type(cname) is str and bool(_CLASS_RE.fullmatch(cname)) and cname not in RESERVED_COMPLEX_NAMES, f"{loc}.class_name: invalid class_name")
            _req(type(cnt) is int and cnt == 1, f"{loc}.count: complex episode count must be 1")
            ep["count"], ep["raw_class"], ep["class"] = 1, cname, (cname if cname in known_thinking else "unlisted")
        elif kind == "excluded":
            _req(item["reason"] in EXCLUDED_REASONS, f"{loc}.reason: unknown excluded reason {item['reason']!r}")
            ep["reason"], ep["class"] = item["reason"], "excluded"
            if expected_format == FORMAT_STRETCH:
                issues.append(f"{role}: excluded span not allowed in person stretch")
        elif kind == "wait":
            ep["class"] = "wait"
        else:
            _req(kind != "read_prose" or panel not in NON_PROSE_PANELS, f"{loc}: read_prose refused on non-prose panel {panel!r}")
            ep["count"], ep["class"] = _int_min(item["count"], f"{loc}.count", 1), kind
        _req(not (expected_format == FORMAT_STRETCH and kind not in ("wait", "excluded") and end == start), f"{loc}: person stretch episode requires positive duration")
        if kind not in ("wait", "excluded"):
            if max_work_end is not None and start < max_work_end:
                work_overlapped = True
            max_work_end = end if max_work_end is None else max(max_work_end, end)
        parsed_eps.append(ep)
    sweep = _sweep(parsed_eps, span_start, span_end)
    if sweep["work_overlap_seconds"] > 0 or work_overlapped:
        issues.append(f"{role}: overlapping charged work ({sweep['work_overlap_seconds']} s)")
    return {"span_start": span_start, "span_end": span_end, "episodes": parsed_eps, "event_ids": seen_ids, "sweep": sweep}, issues


def _join_thinking(episodes: list[dict[str, Any]]) -> list[dict[str, Any]]:
    groups: list[dict[str, Any]] = []
    cur: dict[str, Any] | None = None
    for ep in episodes:
        if ep["kind"] in ("wait", "excluded"):
            continue
        if ep["kind"] == "complex" and cur is not None and cur["raw_class"] == ep["raw_class"]:
            cur["duration"] += ep["end"] - ep["start"]
            cur["event_ids"].append(ep["event_id"])
        elif ep["kind"] == "complex":
            cur = {"class": ep["class"], "raw_class": ep["raw_class"], "duration": ep["end"] - ep["start"], "event_ids": [ep["event_id"]]}
            groups.append(cur)
        else:
            cur = None
    return groups


def _fit_calibration(cal: dict[str, Any], coeffs: dict[str, Any]) -> tuple[dict[str, dict[str, Any]], list[str]]:
    charged = [ep for ep in cal["episodes"] if ep["kind"] not in ("wait", "excluded")]
    issues = [] if charged else ["calibration contains no charged work"]
    simple_obs: dict[str, list[tuple[Fraction, str]]] = defaultdict(list)
    for ep in charged:
        if ep["kind"] != "complex":
            dur = ep["end"] - ep["start"]
            simple_obs[ep["class"]].append((Fraction(60 * ep["count"]) / dur if ep["class"] == "read_prose" else dur / Fraction(ep["count"]), ep["event_id"]))
    def row(unit: str, direction: str, mode: str, rng: tuple[Fraction, Fraction | float], rk: str,
            obs: list[tuple[Fraction, Any]], req: int, source: str, reason: str | None, claim: str | None = None) -> dict[str, Any]:
        ids = [x for _, item in obs for x in (item if isinstance(item, list) else [item])]
        lo_p, hi_p = (min(obs, key=lambda p: p[0]), max(obs, key=lambda p: p[0])) if obs else (None, None)
        out: dict[str, Any] = {
            "unit": unit, "direction": direction, "upper_mode": mode, "supported": mode != "none", "range": rng,
            "range_kind": rk, "samples": len(obs), "min_required": req, "observed_range": None if not obs else (lo_p[0], hi_p[0]),
            "observation_ids": ids, "extremal_ids": None if not obs else {"min": lo_p[1], "max": hi_p[1]}, "source": source, "reason": reason,
        }
        return out if claim is None else {**out, "claim": claim}
    fitted: dict[str, dict[str, Any]] = {}
    for cls, spec in coeffs["simple"].items():
        obs, req = simple_obs.get(cls, []), (MIN_REPS_PUBLISHED if spec["range"] is not None else MIN_REPS_EMPIRICAL)
        if len(obs) < req:
            fitted[cls] = row(spec["unit"], spec["direction"], "none", (Fraction(0), math.inf), "unbounded", obs, req, spec["source"], "absent from calibration" if not obs else f"fewer than {req} observations ({len(obs)} seen)")
        elif spec["range"] is not None:
            fitted[cls] = row(spec["unit"], spec["direction"], "published_hull", (min(spec["range"][0], min(v for v, _ in obs)), max(spec["range"][1], max(v for v, _ in obs))), f"calibrated_hull_with_{spec['range_kind']}", obs, req, f"{spec['source']} Widened by owner calibration.", None)
        else:
            fitted[cls] = row(spec["unit"], spec["direction"], "observed", (min(v for v, _ in obs), max(v for v, _ in obs)), "calibrated_empirical", obs, req, "owner calibration (empirical range from >=19 observations)", None)
    think_obs: dict[str, list[tuple[Fraction, list[str]]]] = defaultdict(list)
    for g in _join_thinking(cal["episodes"]):
        if g["class"] != "unlisted":
            think_obs[g["class"]].append((g["duration"], g["event_ids"]))
    for cls, spec in coeffs["thinking"].items():
        obs, allow = think_obs.get(cls, []), spec["allowance_seconds"]
        if allow is not None:
            if obs and max(v for v, _ in obs) > allow:
                issues.append(f"calibration episode of '{cls}' ({max(v for v, _ in obs)} s) exceeds owner allowance ({allow} s)")
            fitted[cls] = row(spec["unit"], "direct", "allowance", (Fraction(0), allow), "allowance", obs, 0, "owner's allowance", None)
        elif len(obs) >= MIN_REPS_EMPIRICAL:
            fitted[cls] = row(spec["unit"], "direct", "observed", (min(v for v, _ in obs), max(v for v, _ in obs)), "observed_max_19", obs, MIN_REPS_EMPIRICAL, "owner calibration (observed maximum of >=19 episodes)", None, OBSERVED_CLAIM)
        else:
            fitted[cls] = row(spec["unit"], "direct", "none", (Fraction(0), math.inf), "unbounded", obs, MIN_REPS_EMPIRICAL, "owner's allowance (unset)", f"no allowance set and fewer than {MIN_REPS_EMPIRICAL} separate observations ({len(obs)} seen)")
    return fitted, issues


def _evaluate(parsed: dict[str, Any], fitted: dict[str, dict[str, Any]], *, include_unexplained: bool) -> dict[str, Any]:
    sw = parsed["sweep"]
    total_lo, total_hi, allow_secs = Fraction(0), Fraction(0), Fraction(0)
    by_class: dict[str, dict[str, Any]] = {}
    splits: dict[str, dict[str, dict[str, Any]]] = {"panel": {}, "function": {}, "orbit": {}}
    unsupported, allow_classes, obs_think = set(), set(), set()
    failed = {"episodes": 0, "lower": Fraction(0), "upper": Fraction(0)}
    for idx, ep in enumerate(parsed["episodes"]):
        if ep["kind"] == "excluded":
            continue
        kind, cls = ep["kind"], ep["class"]
        if kind == "wait":
            lo, hi, units, unit, ok = sw["per_wait_lower"].get(idx, Fraction(0)), sw["per_wait_upper"].get(idx, Fraction(0)), sw["per_wait_upper"].get(idx, Fraction(0)), "seconds", True
        else:
            spec, units = fitted.get(cls), ep["count"]
            if spec is None or not spec["supported"]:
                lo, hi, unit, ok = Fraction(0), math.inf, (spec["unit"] if spec else "seconds/episode"), False
                unsupported.add(cls)
            else:
                r_lo, r_hi = spec["range"]
                lo, hi = (Fraction(60 * units) / r_hi, Fraction(60 * units) / r_lo) if spec["direction"] == "inverse_rate" else (r_lo * units, r_hi * units)
                unit, ok = spec["unit"], True
                if spec["upper_mode"] == "allowance":
                    allow_secs += hi
                    allow_classes.add(cls)
                elif kind == "complex" and spec["upper_mode"] == "observed":
                    obs_think.add(cls)
        total_lo, total_hi = total_lo + lo, _add_hi(total_hi, hi)
        crow = by_class.setdefault(cls, {"episodes": 0, "units": Fraction(0) if cls == "wait" else 0, "unit": unit, "lower": Fraction(0), "upper": Fraction(0), "supported": True})
        crow["episodes"], crow["units"], crow["lower"], crow["upper"], crow["supported"] = crow["episodes"] + 1, crow["units"] + units, crow["lower"] + lo, _add_hi(crow["upper"], hi), crow["supported"] and ok
        for dim, buckets in splits.items():
            b = buckets.setdefault(ep[dim], {"episodes": 0, "lower": Fraction(0), "upper": Fraction(0)})
            b["episodes"], b["lower"], b["upper"] = b["episodes"] + 1, b["lower"] + lo, _add_hi(b["upper"], hi)
        if ep["branch"] == "failed":
            failed["episodes"], failed["lower"], failed["upper"] = failed["episodes"] + 1, failed["lower"] + lo, _add_hi(failed["upper"], hi)
    gap = sw["unexplained_seconds"] if include_unexplained else Fraction(0)
    if gap > 0:
        total_hi = _add_hi(total_hi, gap)
        by_class["unexplained"] = {"episodes": 0, "units": gap, "unit": "seconds", "lower": Fraction(0), "upper": gap, "supported": True}
        for buckets in splits.values():
            b = buckets.setdefault("unassigned", {"episodes": 0, "lower": Fraction(0), "upper": Fraction(0)})
            b["upper"] = _add_hi(b["upper"], gap)
    return {
        "episode_count": len(parsed["episodes"]), "lower": total_lo, "upper": total_hi,
        "lower_hours": total_lo / Fraction(3600), "upper_hours": math.inf if isinstance(total_hi, float) else total_hi / Fraction(3600),
        "lower_ms": math.floor(total_lo * 1000), "upper_ms": math.inf if isinstance(total_hi, float) else math.ceil(total_hi * 1000),
        "unexplained_seconds": gap, "allowance": {"seconds": allow_secs, "hours": allow_secs / Fraction(3600), "classes": sorted(allow_classes)},
        "observed_thinking_classes": sorted(obs_think), "by_class": by_class,
        "by_panel": splits["panel"], "by_function": splits["function"], "by_orbit": splits["orbit"],
        "waits": {k: sw[k] for k in ("wait_raw_seconds", "wait_union_seconds", "wait_overlap_deducted_seconds", "wait_under_work_seconds", "wait_charged_lower_seconds", "wait_charged_upper_seconds")},
        "excluded": {"raw_seconds": sw["excluded_raw_seconds"], "effective_seconds": sw["excluded_effective_seconds"], "by_reason": sw["excluded_by_reason"]},
        "failed_branch": failed, "unsupported_classes": sorted(unsupported),
    }


def _check_holdout(cal: dict[str, Any], hold: dict[str, Any], fitted: dict[str, dict[str, Any]], req_cal: set[str]) -> dict[str, Any]:
    charged = [ep for ep in hold["episodes"] if ep["kind"] not in ("wait", "excluded")]
    reasons = (
        (["holdout does not follow calibration on the clock"] if hold["span_start"] < cal["span_end"] else [])
        + (["calibration and holdout share event_id(s)"] if (cal["event_ids"] & hold["event_ids"]) else [])
        + (["holdout contains no charged work"] if not charged else [])
    )
    pred = _evaluate(hold, fitted, include_unexplained=False)
    reasons += [f"holdout missing calibrated class '{c}'" for c in sorted(req_cal - set(pred["by_class"]))]
    reasons += [f"unsupported class in holdout: '{c}'" for c in pred["unsupported_classes"]]
    allow_actual = sum((ep["end"] - ep["start"] for ep in charged if ep["kind"] == "complex" and fitted.get(ep["class"], {}).get("upper_mode") == "allowance"), Fraction(0))
    actual_no_allow = (hold["span_end"] - hold["span_start"]) - allow_actual
    pred_lo, pred_hi = pred["lower"], (math.inf if isinstance(pred["upper"], float) else pred["upper"] - pred["allowance"]["seconds"])
    total_covered = not isinstance(pred_hi, float) and pred_lo <= actual_no_allow <= pred_hi
    if isinstance(pred_hi, float):
        reasons.append("holdout predicted upper bound (excluding allowances) is unbounded")
    elif not total_covered:
        reasons.append(f"holdout actual {actual_no_allow} s outside [{pred_lo}, {pred_hi}] s")
    simple_checks: dict[str, dict[str, Any]] = {}
    for cls in SIMPLE_CLASSES:
        if cls in pred["by_class"]:
            act = sum((ep["end"] - ep["start"] for ep in charged if ep["class"] == cls), Fraction(0))
            lo, hi = pred["by_class"][cls]["lower"], pred["by_class"][cls]["upper"]
            ok = not isinstance(hi, float) and act <= hi
            if not ok:
                reasons.append(f"holdout simple class '{cls}' actual {act} s exceeds upper {hi}")
            simple_checks[cls] = {"actual": act, "predicted_lower": lo, "predicted_upper": hi, "covered": ok, "relative_errors": _rel_errors(act, lo, hi)}
    complex_checks: list[dict[str, Any]] = []
    for g in _join_thinking(hold["episodes"]):
        cls, act, spec = g["class"], g["duration"], fitted.get(g["class"])
        if spec is None or not spec["supported"]:
            lo, hi, ok = Fraction(0), math.inf, False
            reasons.append(f"holdout complex episode ({g['event_ids'][0]}, '{cls}') is unsupported")
        else:
            lo, hi = spec["range"]
            ok = lo <= act <= hi
            if not ok:
                reasons.append(f"holdout complex episode ({g['event_ids'][0]}, '{cls}') actual {act} s outside [{lo}, {hi}]")
        complex_checks.append({"event_ids": g["event_ids"], "class": cls, "actual": act, "predicted_lower": lo, "predicted_upper": hi, "covered": ok, "relative_errors": _rel_errors(act, lo, hi)})
    return {
        "passed": not reasons, "total_covered": total_covered, "actual_without_allowances": actual_no_allow,
        "predicted_lower_without_allowances": pred_lo, "predicted_upper_without_allowances": pred_hi,
        "relative_errors": _rel_errors(actual_no_allow, pred_lo, pred_hi),
        "simple_classes": simple_checks, "complex_episodes": complex_checks, "reasons": reasons,
    }


def judge(calibration: bytes, holdout: bytes, played: bytes | None, coefficients: bytes) -> dict[str, Any]:
    """Compute a fresh verdict from raw bytes of calibration, holdout, played run, and coefficients."""
    coeffs = _parse_coefficients(coefficients)
    known = frozenset(coeffs["thinking"])
    cal, cal_issues = _parse_episode_file(calibration, FORMAT_STRETCH, "calibration", known)
    hold, hold_issues = _parse_episode_file(holdout, FORMAT_STRETCH, "holdout", known)
    fitted, fit_issues = _fit_calibration(cal, coeffs)
    played_issues, est = [], None
    if played is not None:
        run, played_issues = _parse_episode_file(played, FORMAT_RUN, "played", known)
        est = _evaluate(run, fitted, include_unexplained=True)
        req_cal = {c for c in est["by_class"] if c in fitted and fitted[c]["upper_mode"] in ("published_hull", "observed")}
    else:
        req_cal = {c for c, s in fitted.items() if s["upper_mode"] in ("published_hull", "observed")}
    hold_res = _check_holdout(cal, hold, fitted, req_cal)
    blocking = [*cal_issues, *fit_issues, *hold_issues, *played_issues, *(f"holdout: {r}" for r in hold_res["reasons"])]
    if est is None:
        decision, reasons, allow_hours, obs_claim = VERDICT_NOT_PROVABLE, [*blocking, "no played run supplied"], Fraction(0), None
    else:
        for cls in est["unsupported_classes"]:
            detail = fitted.get(cls, {}).get("reason")
            blocking.append(f"unsupported class '{cls}': {detail}" if detail else f"unsupported class '{cls}'")
        if isinstance(est["upper"], float):
            blocking.append("upper bound is unbounded (infinity)")
        allow_hours, obs_claim = est["allowance"]["hours"], (OBSERVED_CLAIM if est["observed_thinking_classes"] else None)
        if blocking:
            decision, reasons = VERDICT_NOT_PROVABLE, blocking
        elif est["upper"] <= THRESHOLD_SECONDS:
            decision, reasons = (VERDICT_WITHIN_ALLOWANCES if est["allowance"]["classes"] else VERDICT_WITHIN), []
        elif est["lower"] > THRESHOLD_SECONDS:
            decision, reasons = VERDICT_ABOVE, [f"lower bound {est['lower']} s exceeds threshold {THRESHOLD_SECONDS} s"]
        else:
            decision, reasons = VERDICT_NOT_PROVABLE, [f"interval [{est['lower']}, {est['upper']}] s straddles {THRESHOLD_SECONDS} s threshold"]
    return {
        "format": FORMAT_REPORT, "label": LABEL, "threshold_seconds": THRESHOLD_SECONDS,
        "verdict": decision, "reasons": reasons, "allowance_hours": allow_hours,
        "observed_thinking_claim": obs_claim, "simple_min_repetitions": SIMPLE_REP_RULES,
        "input_digests": {
            "calibration": _sha256(calibration), "holdout": _sha256(holdout),
            "played": None if played is None else _sha256(played),
            "coefficients": _sha256(coefficients), "coefficients_pin": coeffs["pin_digest"],
            "module": _sha256(Path(__file__).resolve().read_bytes()),
        },
        "calibration": fitted, "holdout": hold_res, "estimate": est,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="K2 human-time model verdict CLI")
    for name, kw in (("calibration", {"type": Path}), ("holdout", {"type": Path}), ("played", {"nargs": "?", "type": Path, "default": None})):
        parser.add_argument(name, **kw)
    parser.add_argument("-o", "--output", type=Path, default=None)
    args = parser.parse_args(argv)
    try:
        report = judge(args.calibration.read_bytes(), args.holdout.read_bytes(), None if args.played is None else args.played.read_bytes(), COEFFICIENTS_PATH.read_bytes())
        if args.output is not None:
            args.output.write_bytes((json.dumps(to_jsonable(report), indent=2, ensure_ascii=True, allow_nan=False) + "\n").encode("utf-8"))
        print(f"Label: {report['label']}\nVerdict: {report['verdict']}")
        if report["estimate"] is not None:
            e = report["estimate"]
            print(f"Estimate: [{_fmt_dec(e['lower'], round_up=False)}, {_fmt_dec(e['upper'], round_up=True)}] s ([{_fmt_dec(e['lower_hours'], round_up=False)}, {_fmt_dec(e['upper_hours'], round_up=True)}] h)")
            if e["allowance"]["classes"]:
                print(f"Allowance hours: {_fmt_dec(e['allowance']['hours'], round_up=True)} h ({', '.join(e['allowance']['classes'])})")
        for r in report["reasons"]:
            print(f"  - {r}")
        for role, digest in report["input_digests"].items():
            print(f"  {role:<17} sha256={digest}")
        return 0 if report["verdict"] in (VERDICT_WITHIN, VERDICT_WITHIN_ALLOWANCES) else 1
    except (OSError, ValueError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
