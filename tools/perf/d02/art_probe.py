"""The one-flow art-capacity probe (K2 art line, before UI/UX freeze round 3): docs/progress/1.0/art-capacity-probe.md.

  python -B tools/perf/d02/art_probe.py colours [--out FILE.json]
  python -B tools/perf/d02/art_probe.py run --family ID --out NEW_FOLDER [--seconds 30] [--warmup 10] [--state wj-ia-300]
                                            [--build DIR] [--commit] [--shots]

`colours` resolves the repair flow's slots in every theme family of tools/looklab/data/design/themes/ (the defaults and
the probe's authored families) and prints, per family, each slot's sRGB value, its smallest OKLab distance to the other
slots of its group in normal vision and under the three simulated colour visions (bars 0.09 and 0.045, the sticker
palettes' bars, StickerPalette.Needed), and the WCAG contrast of the text roles on the painted surfaces' darkest and
lightest stops (bars 7 and 4.5, system.json's contrast rules). It reads files only.

`run` plays the repair flow in the product (d02_run.py's launcher and player, gate_d02.py's VRAM sampler) at the
native resolution: the family's preset, cap 150 named, the off-lattice tint, the Repair list on row 2, row 2 staged as
the preview, then a slow Global drag repeated for warm-up plus window seconds; tools/perf/d02/gate_row.py times the
window. `--shots` captures the shell's window (PrintWindow, full content, no activation) after the named steps;
`--commit` replaces the timed drag with Commit and a capture after it. A run opens a GPU window for about a minute:
never during a quiet-machine hold or the owner's PresentMon sitting, one run at a time, and read the System log after
it (nvlddmkm 14 or 153, Display 4101, LiveKernelEvent). Its frame times are this machine's, without the foreground
and without PresentMon: a comparison between families on the same build and state, never gate evidence.
"""
from __future__ import annotations

import sys

sys.dont_write_bytecode = True

import argparse
import ctypes
import json
import math
import struct
import threading
import time
import zlib
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
DESIGN = ROOT / "tools" / "looklab" / "data" / "design"

# ---- colours ---------------------------------------------------------------------------------------------------------
# The repair flow's slots. VIEW: drawn by the core over the scene and the stickers (the cut trace or moving-set outline,
# the off-lattice outline, the selection, the turn preview's ghost, a blocked cap, an unavailable face). CHROME: the
# frame's instruments the flow shows (Preview, Pending, Stale, Committed, Invalid, the Jumble mark, focus, accent).
VIEW = ["line.jumble.overlay", "tint.jumble.off_lattice", "state.selected", "pattern.preview", "pattern.cap.blocked",
        "state.exposed_face.unavailable"]
CHROME = ["state.preview", "state.pending", "state.stale", "state.committed", "state.invalid", "mark.jumble",
          "focus.ring"]
TEXT = [("text.primary", 7.0), ("text.secondary", 4.5)]
SURFACES = ["surface.window", "surface.panel", "surface.raised", "surface.control"]
NEEDED, NEEDED_SIMULATED = 0.09, 0.045
MATRICES = {
    "protan": [.152286, 1.052583, -.204868, .114503, .786281, .099216, -.003882, -.048116, 1.051998],
    "deutan": [.367322, .860646, -.227968, .280085, .672501, .047413, -.011820, .042940, .968881],
    "tritan": [1.255528, -.076749, -.178779, -.078411, .930809, .147602, .004733, .691367, .303900],
}
# The D02 fallbacks of the two requested slots (docs/progress/1.0/adr-d02-art-hooks.md, section 2).
FALLBACK = {"line.jumble.overlay": "state.preview", "tint.jumble.off_lattice": ("surface.window", "text.primary")}


def encode(v: float) -> float:
    return 12.92 * v if v <= .0031308 else 1.055 * v ** (1 / 2.4) - .055


def decode(v: float) -> float:
    return v / 12.92 if v <= .04045 else ((v + .055) / 1.055) ** 2.4


def linear(l: float, c: float, h: float) -> list[float]:
    a, b = c * math.cos(math.radians(h)), c * math.sin(math.radians(h))
    L = (l + .3963377774 * a + .2158037573 * b) ** 3
    M = (l - .1055613458 * a - .0638541728 * b) ** 3
    S = (l - .0894841775 * a - 1.2914855480 * b) ** 3
    return [4.0767416621 * L - 3.3077115913 * M + .2309699292 * S, -1.2684380046 * L + 2.6097574011 * M - .3413193965 * S,
            -.0041960863 * L - .7034186147 * M + 1.7076147010 * S]


def srgb(l: float, c: float, h: float) -> tuple[float, float, float]:
    """Oklch.ToSrgb: the chroma reduced until the colour is inside the gamut; lightness and hue kept."""
    out = lambda rgb: any(v < -1e-6 or v > 1 + 1e-6 for v in rgb)
    low, high = 0.0, max(0.0, c)
    rgb = linear(l, high, h)
    if out(rgb):
        for _ in range(24):
            mid = (low + high) / 2
            if out(linear(l, mid, h)):
                high = mid
            else:
                low = mid
        rgb = linear(l, low, h)
    return tuple(encode(min(1.0, max(0.0, v))) for v in rgb)


def oklab(c) -> tuple[float, float, float]:
    r, g, b = (decode(v) for v in c)
    l = (.4122214708 * r + .5363325363 * g + .0514459929 * b) ** (1 / 3)
    m = (.2119034982 * r + .6806995451 * g + .1073969566 * b) ** (1 / 3)
    s = (.0883024619 * r + .2817188376 * g + .6299787005 * b) ** (1 / 3)
    return (.2104542553 * l + .7936177850 * m - .0040720468 * s, 1.9779984951 * l - 2.4285922050 * m + .4505937099 * s,
            .0259040371 * l + .7827717662 * m - .8086757660 * s)


def simulate(c, vision: str):
    if vision == "normal":
        return c
    m, (r, g, b) = MATRICES[vision], (decode(v) for v in c)
    return tuple(encode(min(1.0, max(0.0, m[i * 3] * r + m[i * 3 + 1] * g + m[i * 3 + 2] * b))) for i in range(3))


def distance(a, b) -> float:
    return math.dist(oklab(a), oklab(b))


def luminance(c) -> float:
    r, g, b = (decode(v) for v in c)
    return .2126 * r + .7152 * g + .0722 * b


def contrast(a, b) -> float:
    x, y = luminance(a), luminance(b)
    return (max(x, y) + .05) / (min(x, y) + .05)


def hexed(c) -> str:
    return "#" + "".join(f"{round(v * 255):02x}" for v in c)


def resolve(theme: dict) -> dict:
    """TokenSet's resolution at the default knobs: ramp steps, then mixes."""
    knobs = {k: v["value"] for k, v in theme["knobs"].items()}
    ladder, ramps, out = theme["ladder"], theme["ramps"], {}

    def step(ramp: str, i: int):
        hue, chroma = ramps[ramp]["hue"], ramps[ramp]["chroma"]
        if ramp == "accent":
            hue = knobs["accentHue"]
        l = min(1.0, max(0.0, .5 + (ladder[i] - .5) * knobs["contrast"] + knobs["tone"]))
        return srgb(knobs["blackLevel"] + (1 - knobs["blackLevel"]) * l, chroma, hue)

    for role, source in theme["roles"].items():
        if isinstance(source, str):
            ramp, i = source.split(".")
            out[role] = step(ramp, int(i))
    for role, source in theme["roles"].items():
        if not isinstance(source, str):
            a, b = out[source["mix"][0]], out[source["mix"][1]]
            t = min(1.0, max(0.0, knobs[source["knob"]] * source["scale"]))
            out[role] = tuple(x + (y - x) * t for x, y in zip(a, b))
    return out


def slot(colours: dict, role: str):
    """A slot's colour; a requested slot a family does not assign takes D02's fallback."""
    if role in colours:
        return colours[role]
    fallback = FALLBACK[role]
    if isinstance(fallback, str):
        return colours[fallback]
    return min((colours[r] for r in fallback), key=luminance)


def scene_background(theme: dict, look: str = "solving"):
    v = theme["sceneLooks"][look]
    return srgb(v["bgLightness"], v["bgTint"], v["bgHue"])


def surface_stops(theme: dict, colours: dict) -> dict:
    """Each painted surface's gradient stops (surfaceArt), or its flat role."""
    stops = {}
    for name, art in (theme.get("surfaceArt") or {}).items():
        stops[name] = [colours[art["from"]], colours[art["to"]]]
    return stops


def group_table(group: list[str], colours: dict, ground) -> list[dict]:
    rows = []
    for role in group:
        own = slot(colours, role)
        row = {"slot": role, "value": hexed(own), "assigned": role in colours, "ground_contrast": round(contrast(own, ground), 2)}
        for vision in ("normal", "protan", "deutan", "tritan"):
            others = [(other, distance(simulate(own, vision), simulate(slot(colours, other), vision))) for other in group if other != role]
            nearest = min(others, key=lambda o: o[1])
            row[vision] = {"nearest": nearest[0], "distance": round(nearest[1], 4)}
        bar = lambda v: row[v]["distance"] >= (NEEDED if v == "normal" else NEEDED_SIMULATED)
        row["distinct"] = all(bar(v) for v in ("normal", "protan", "deutan", "tritan"))
        rows.append(row)
    return rows


def colours_report() -> dict:
    report = {"format": "magic600-art-probe-colours-v1", "families": {}}
    for path in sorted((DESIGN / "themes").glob("*.json")):
        theme = json.loads(path.read_text(encoding="utf-8"))
        colours = resolve(theme)
        background = scene_background(theme)
        family = {
            "file": path.name, "scheme": theme["scheme"], "scene_background": hexed(background),
            "view": group_table(VIEW, colours, background),
            "chrome": group_table(CHROME, colours, colours["surface.panel"]),
            "text": [],
        }
        grounds = {s: [colours[s]] for s in SURFACES}
        grounds.update(surface_stops(theme, colours))
        for text, needed in TEXT:
            for ground, stops in grounds.items():
                worst = min(contrast(colours[text], stop) for stop in stops)
                family["text"].append({"text": text, "ground": ground, "contrast": round(worst, 2), "needed": needed,
                                       "passes": worst >= needed})
        # The flow's one cross-layer pair: the cut trace in the view against the preview's ghost and label.
        family["overlay_vs_preview"] = round(distance(slot(colours, "line.jumble.overlay"), slot(colours, "pattern.preview")), 4)
        report["families"][theme["id"]] = family
    return report


def print_colours(report: dict) -> None:
    for fid, family in report["families"].items():
        print(f"== {fid} ({family['file']}, {family['scheme']}), scene background {family['scene_background']}")
        for group in ("view", "chrome"):
            for row in family[group]:
                worst = min(("normal", "protan", "deutan", "tritan"), key=lambda v: row[v]["distance"])
                print(f"  {group:6} {row['slot']:32} {row['value']} {'' if row['assigned'] else '(fallback) '}"
                      f"nearest {row['normal']['nearest']} {row['normal']['distance']:.3f}; worst {worst} "
                      f"{row[worst]['distance']:.3f} to {row[worst]['nearest']}; ground {row['ground_contrast']}"
                      f"{'' if row['distinct'] else '  NOT DISTINCT'}")
        print(f"  overlay vs preview ghost: {family['overlay_vs_preview']:.3f}")
        failing = [t for t in family["text"] if not t["passes"]]
        print(f"  text: {len(family['text']) - len(failing)} of {len(family['text'])} pairs pass"
              + "".join(f"\n    FAIL {t['text']} on {t['ground']}: {t['contrast']} < {t['needed']}" for t in failing))


# ---- run -------------------------------------------------------------------------------------------------------------
SCRIPT = "art-probe"
CAP = 150
# The steps after which a --shots run captures the window, by the number of steps written before them (dump i follows
# script step i - 1): the named cap with the tint, the Repair list on row 2, the staged preview.
PRELUDE = [
    {"wait_ms": 2500},
    {"command": "tuning.preset.apply", "argument": None},
    {"wait_ms": 1200},
    {"chord": "F1"},
    {"text": f"> jumble.cap.name {CAP}"},
    {"chord": "Enter"},
    {"wait_ms": 1500},
    {"chord": "Space"},
    {"text": "> jumble.tint.mode off-lattice"},
    {"chord": "Enter"},
    {"wait_ms": 1500, "shot": "named"},
    {"open": "repair_list"},
    {"wait_ms": 1000},
    {"focus": "LocalBody_repair_list"},
    {"wait_ms": 500},
    {"chord": "Down"},
    {"chord": "Down"},
    {"wait_ms": 500},
    {"chord": "Right"},
    {"wait_ms": 1500, "shot": "list"},
    {"text": "2"},
    {"wait_ms": 2500, "shot": "staged"},
]
DRAG = {"repeat": {"steps": [{"drag": [24, 0]}, {"wait_ms": 250}]}}
# Commit as a person does (the commit bar's Ctrl+Enter, as D02's preview script): for a whole-only repair preview the
# shell sends the whole word through the command layer's jumble.word.commit (D02-01). The palette has no row of that
# name, so a command step of it does nothing.
COMMIT = [{"chord": "Ctrl+Enter"}, {"wait_ms": 3000, "shot": "committed"}, {"wait_ms": 500}]


def script_for(family: str, commit: bool) -> tuple[dict, dict]:
    steps, shots = [], {}
    for step in PRELUDE + (COMMIT if commit else [DRAG]):
        step = dict(step)
        if step.get("argument", 0) is None:
            step["argument"] = family
        if "shot" in step:
            shots[len(steps) + 1] = step.pop("shot")
        steps.append(step)
    note = ("The art-capacity probe's repair flow (tools/perf/d02/art_probe.py): the family's preset, cap 150 named, the "
            "off-lattice tint, the Repair list on row 2, row 2 staged as the preview, then "
            + ("Commit." if commit else "a slow Global drag repeated for the timed window."))
    return {"format": "magic600-d02-script/1", "name": SCRIPT, "note": note, "steps": steps}, shots


def expect_probe(dumps: list[dict], source: dict, state: str | None) -> list[str]:
    """Only what the probe's measurement relies on: the family took, the list opened on row 2, and the preview staged."""
    problems = []
    themes = {(d.get("scene_look") or {}).get("theme") for d in dumps[3:]}
    if len(themes) != 1 or None in themes:
        problems.append(f"the family did not hold through the run: {sorted(map(str, themes))}")
    if not any((d.get("repair") or {}).get("picks") == [2] for d in dumps):
        problems.append("row 2 was never staged")
    if any(str(d.get("do")) == "chord Ctrl+Enter" for d in dumps):
        def head(d):
            return ((d.get("preview") or {}).get("host") or {}).get("head_revision")
        staged = next((d for d in dumps if (d.get("preview") or {}).get("status") == "ready"), {})
        if head(staged) is None or head(dumps[-1]) != head(staged) + 1:
            problems.append(f"the commit did not advance the head by one revision: {head(staged)} to {head(dumps[-1])}")
    return problems


class Window:
    """The shell's top-level window by process id, captured with PrintWindow(PW_RENDERFULLCONTENT): no activation, no
    z-order change, and it includes the composition layer the core presents in."""

    def __init__(self):
        self.user32, self.gdi32 = ctypes.WinDLL("user32"), ctypes.WinDLL("gdi32")
        # Per-monitor DPI awareness (v2), so the client rectangle and the capture are in physical pixels: the native
        # size, not the 1.5x-scaled logical size a DPI-unaware process sees.
        self.user32.SetProcessDpiAwarenessContext.argtypes = (ctypes.c_void_p,)
        self.user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
        for name, res in (("GetDC", ctypes.c_void_p), ("CreateCompatibleDC", ctypes.c_void_p),
                          ("CreateCompatibleBitmap", ctypes.c_void_p), ("SelectObject", ctypes.c_void_p)):
            getattr(self.user32 if name == "GetDC" else self.gdi32, name).restype = res
        self.user32.GetDC.argtypes = (ctypes.c_void_p,)
        self.user32.ReleaseDC.argtypes = (ctypes.c_void_p, ctypes.c_void_p)
        self.user32.PrintWindow.argtypes = (ctypes.c_void_p, ctypes.c_void_p, ctypes.c_uint)
        self.gdi32.CreateCompatibleDC.argtypes = (ctypes.c_void_p,)
        self.gdi32.CreateCompatibleBitmap.argtypes = (ctypes.c_void_p, ctypes.c_int, ctypes.c_int)
        self.gdi32.SelectObject.argtypes = (ctypes.c_void_p, ctypes.c_void_p)
        self.gdi32.DeleteObject.argtypes = (ctypes.c_void_p,)
        self.gdi32.DeleteDC.argtypes = (ctypes.c_void_p,)
        self.gdi32.GetDIBits.argtypes = (ctypes.c_void_p, ctypes.c_void_p, ctypes.c_uint, ctypes.c_uint, ctypes.c_void_p,
                                         ctypes.c_void_p, ctypes.c_uint)

    def find(self, pid: int) -> int | None:
        found = []
        proc = ctypes.WINFUNCTYPE(ctypes.c_bool, ctypes.c_void_p, ctypes.c_void_p)

        def each(hwnd, _):
            owner = ctypes.c_ulong()
            self.user32.GetWindowThreadProcessId(ctypes.c_void_p(hwnd), ctypes.byref(owner))
            if owner.value == pid and self.user32.IsWindowVisible(ctypes.c_void_p(hwnd)):
                rect = (ctypes.c_long * 4)()
                self.user32.GetClientRect(ctypes.c_void_p(hwnd), rect)
                found.append((rect[2] * rect[3], hwnd))
            return True

        self.user32.EnumWindows(proc(each), None)
        return max(found)[1] if found else None

    def capture(self, hwnd: int, path: Path) -> tuple[int, int]:
        rect = (ctypes.c_long * 4)()
        self.user32.GetClientRect(ctypes.c_void_p(hwnd), rect)
        width, height = rect[2], rect[3]
        screen = self.user32.GetDC(None)
        dc = self.gdi32.CreateCompatibleDC(screen)
        bitmap = self.gdi32.CreateCompatibleBitmap(screen, width, height)
        old = self.gdi32.SelectObject(dc, bitmap)
        try:
            if not self.user32.PrintWindow(ctypes.c_void_p(hwnd), dc, 3):  # PW_CLIENTONLY | PW_RENDERFULLCONTENT
                raise OSError("PrintWindow failed")
            header = struct.pack("<IiiHHIIiiII", 40, width, -height, 1, 32, 0, 0, 0, 0, 0, 0)
            buffer = ctypes.create_string_buffer(width * height * 4)
            if not self.gdi32.GetDIBits(dc, bitmap, 0, height, buffer, ctypes.c_char_p(header), 0):
                raise OSError("GetDIBits failed")
        finally:
            self.gdi32.SelectObject(dc, old)
            self.gdi32.DeleteObject(bitmap)
            self.gdi32.DeleteDC(dc)
            self.user32.ReleaseDC(None, screen)
        write_png(path, width, height, buffer.raw)
        return width, height


def write_png(path: Path, width: int, height: int, bgra: bytes) -> None:
    rows = bytearray()
    for y in range(height):
        line = bgra[y * width * 4:(y + 1) * width * 4]
        rows.append(0)
        rgb = bytearray(width * 3)
        rgb[0::3], rgb[1::3], rgb[2::3] = line[2::4], line[1::4], line[0::4]
        rows += rgb
    chunk = lambda kind, data: struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
                     + chunk(b"IDAT", zlib.compress(bytes(rows), 6)) + chunk(b"IEND", b""))


def shooter(out: Path, shots: dict, process: dict, log: list[str]):
    """Captures the window once the dump after each named step is written; stops when the shell exits."""
    def watch():
        window, done, screen = Window(), set(), out / "d02-screen.jsonl"
        while process.get("process") is None:
            time.sleep(.1)
        pid = process["process"].pid
        while process["process"].poll() is None and len(done) < len(shots):
            count = len(screen.read_text(encoding="utf-8").splitlines()) if screen.is_file() else 0
            for index, name in shots.items():
                if index not in done and count > index:
                    done.add(index)
                    hwnd = window.find(pid)
                    try:
                        size = window.capture(hwnd, out / f"shot-{name}.png") if hwnd else None
                        log.append(f"{name}: {size}")
                    except OSError as error:
                        log.append(f"{name}: {error}")
            time.sleep(.05)
    thread = threading.Thread(target=watch, daemon=True)
    thread.start()
    return thread


def costs(rows: list[dict], seconds: float) -> dict:
    """Finer than the frame pacing (which a 60 Hz present rounds to whole refreshes), over the timed window (the last
    `seconds` of frame rows): the core's frame call (a frame row's returned_qpc - qpc: the CPU side of the core's frame)
    and the chrome's own draw (a ui_frame row's drawn_qpc - qpc: Godot's frame of the frame's surfaces and instruments),
    each as median, p95 and p99 in ms."""
    run = next((r for r in rows if r.get("t") == "run"), {})
    freq = run.get("qpc_frequency") or 10_000_000
    frames = [r for r in rows if r.get("t") == "frame" and "returned_qpc" in r]
    if not frames:
        return {}
    end = frames[-1]["qpc"]
    start = end - seconds * freq

    def stats(values: list[float]) -> dict:
        values = sorted(values)
        pick = lambda q: values[min(len(values) - 1, int(q * len(values)))]
        return {"n": len(values), "median_ms": round(pick(.5), 3), "p95_ms": round(pick(.95), 3), "p99_ms": round(pick(.99), 3)}

    core = [(r["returned_qpc"] - r["qpc"]) * 1000 / freq for r in frames if r["qpc"] >= start]
    ui = [(r["drawn_qpc"] - r["qpc"]) * 1000 / freq for r in rows
          if r.get("t") == "ui_frame" and "drawn_qpc" in r and start <= r["qpc"] <= end]
    return {"core_call": stats(core), "chrome_draw": stats(ui) if ui else None}


def gated_launcher(on_start):
    """gate_d02.gated_launcher's launcher (M600_D02_GATE=1, so frame rows carry the core's counters), taking the
    environment by keyword as launch.main passes it (launch.py:500); gate_d02's own copy names it env_in and fails
    at D02's head 6663b695 with a TypeError before the shell starts."""
    import launch  # noqa: E402

    def launcher(arguments, popen, out_stream):
        def gated(args, cwd=None, env=None, **options):
            process = popen(args, cwd, {**(env or {}), "M600_D02_GATE": "1"}, **options)
            on_start(process)
            return process
        return launch.main(arguments, popen=gated, out_stream=out_stream)
    return launcher


def run(family: str, out: Path, seconds: float, warmup: float, state: str, build: Path | None, commit: bool,
        shots_on: bool) -> int:
    sys.path.insert(0, str(ROOT / "renderer" / "shell"))
    sys.path.insert(0, str(HERE))
    import d02_run  # noqa: E402
    import gate_d02  # noqa: E402
    import gate_row  # noqa: E402

    d02_run.EXPECT[SCRIPT] = expect_probe
    d02_run.ON_FIXTURE.add(SCRIPT)
    written, shots = script_for(family, commit)
    window = gate_d02.window_size(None)
    script = written if commit else d02_run.expand_repeat(written, seconds + warmup)
    script["resolution"] = window["resolution"]
    out.parent.mkdir(parents=True, exist_ok=True)
    path = out.parent / f"{out.name}.{SCRIPT}.json"
    path.write_text(json.dumps(script, indent=1) + "\n", encoding="utf-8", newline="\n")
    process, log = {}, []

    def on_start(p):
        process["process"] = p
        memory.start(p.pid)
        if shots_on and shots:
            shooter(out, shots, process, log)

    memory = gate_d02.GpuMemory()
    d02_run.RUN_TIMEOUT_S = max(d02_run.RUN_TIMEOUT_S, 240.0 + seconds + warmup)
    started = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
    try:
        code, record = d02_run.run(SCRIPT, out, build, state, launcher=gated_launcher(on_start), path=path)
    finally:
        memory.stop()
    time.sleep(1.0)
    result = {"format": "magic600-art-probe-run-v1", "family": family, "state": state, "started_utc": started,
              "window": window, "commit": commit, "seconds": seconds, "warmup": warmup, "code": code,
              "mismatches": record.get("mismatches"), "shots": log, "vram_samples": len(memory.samples),
              "evidence": "actual Windows/DirectX on this machine, background window, no PresentMon: a comparison "
                          "between families on one build and state, not gate evidence"}
    if not commit and out.is_dir():
        try:
            result["measure"] = gate_row.measure(gate_row.read_rows(out / "events.jsonl"), seconds, warmup,
                                                 memory.samples or None)
        except gate_row.Refused as error:
            result["refused"] = str(error)
        result["costs"] = costs(gate_row.read_rows(out / "events.jsonl"), seconds)
    if out.is_dir():
        path.replace(out / path.name)
        (out / "art-probe.json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8", newline="\n")
    m = result.get("measure") or {}
    print(f"ART_PROBE family={family} code={code} fps_avg={m.get('fps_avg')} p99_ms={m.get('p99_ms')} "
          f"vram_gb={m.get('vram_gb')} shots={len(log)} refused={result.get('refused')}")
    for line in (record.get("mismatches") or []) + log:
        print("  " + line)
    return code


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest="mode", required=True)
    c = sub.add_parser("colours")
    c.add_argument("--out", type=Path)
    r = sub.add_parser("run")
    r.add_argument("--family", required=True)
    r.add_argument("--out", type=Path, required=True)
    r.add_argument("--seconds", type=float, default=30.0)
    r.add_argument("--warmup", type=float, default=10.0)
    r.add_argument("--state", default="wj-ia-300")
    r.add_argument("--build", type=Path)
    r.add_argument("--commit", action="store_true")
    r.add_argument("--shots", action="store_true")
    args = parser.parse_args(argv)
    if args.mode == "colours":
        report = colours_report()
        print_colours(report)
        if args.out:
            args.out.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8", newline="\n")
        return 0
    if args.out.exists():
        print(f"art_probe: {args.out} exists")
        return 2
    return run(args.family, args.out.resolve(), args.seconds, args.warmup, args.state, args.build, args.commit, args.shots)


if __name__ == "__main__":
    sys.exit(main())
