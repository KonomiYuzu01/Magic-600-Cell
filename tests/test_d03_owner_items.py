"""ADR-D03's build: the three owner items of 1 December 2026 that the build missed, as static pins and sample-data
computations (no build and no launch).

1. "Raise the Global/Local zoom-in limit, and add pan": the wheel zooms to 16 times a view's opening zoom (never past
   the core's own limit), and Ctrl+left-drag pans the view under the press, per view, clamped so the picture never
   leaves its pane, and back to zero when the view's opening is restored.
2. "Windowed mode must keep the puzzle views large": below the reference window the side docks give way first, so the
   view pair's share of the client area at 1280x720 is no smaller than at 1920x1080.
3. The mouse in Global and Local: right-drag rotates in 4D, left-drag in 3D, the wheel zooms, Ctrl+left-drag pans,
   Ctrl+right-drag is unbound; a right click opens the context menu, a left click picks and Ctrl+left click with the
   grip held is the grip gesture.

Rendering, zoom and pan never change mechanical state, labels or the command log. Standard library only.
"""
import json
import math
import re
import sys
import unittest
from pathlib import Path

sys.dont_write_bytecode = True

ROOT = Path(__file__).resolve().parents[1]
SHELL = ROOT / "renderer" / "shell"
PROJECT = SHELL / "project"
D02 = PROJECT / "D02"
LAB = ROOT / "tools" / "looklab"
CHROME = LAB / "app" / "Chrome"
OWNER = "1 December 2026"


def text(path: Path) -> str:
    return path.read_text(encoding="utf-8")


def body(source: str, signature: str) -> str:
    """The braces-balanced body that follows a C# member's signature."""
    start = source.index(signature)
    opened = source.index("{", start)
    depth = 0
    for at in range(opened, len(source)):
        depth += {"{": 1, "}": -1}.get(source[at], 0)
        if depth == 0:
            return source[opened:at + 1]
    raise AssertionError(f"no closing brace after {signature}")


def constant(source: str, name: str) -> float:
    found = re.search(rf"\b{re.escape(name)}\s*=\s*([0-9.]+)f?\b", source)
    if found is None:
        raise AssertionError(f"no constant {name}")
    return float(found.group(1))


# --- Item 3: the bindings -------------------------------------------------------------------------------------------

# The owner's table: what a drag with each button and modifier does in Global and Local.
OWNER_BINDINGS = {
    ("Right", False): "Turn4D",
    ("Left", False): "Spin3D",
    ("Left", True): "None",  # the pan takes it (ShellPan), so the camera arms nothing
    ("Right", True): "Unbound",
}


def camera_bindings(source: str) -> dict:
    """ShellCamera.Binding's switch, read from the source: (button, ctrl) -> DragKind, the default arm for the rest."""
    switch = body(source, "public static DragKind Binding(MouseButton button, bool ctrl) =>")
    arms = {(button, ctrl == "true"): kind
            for button, ctrl, kind in re.findall(r"\(MouseButton\.(\w+), (true|false)\) => DragKind\.(\w+)", switch)}
    default = re.search(r"_ => DragKind\.(\w+)", switch).group(1)
    return {key: arms.get(key, default) for key in OWNER_BINDINGS}


class Bindings(unittest.TestCase):
    def test_each_button_and_modifier_arms_the_owners_drag(self):
        """Right rotates in 4D, left in 3D, Ctrl+left is the pan's and Ctrl+right is unbound."""
        camera = text(D02 / "ShellCamera.cs")
        self.assertEqual(camera_bindings(camera), OWNER_BINDINGS)
        self.assertIn("Armed = inOpening(button.Position) ? Binding(button.ButtonIndex, button.CtrlPressed) : DragKind.None;",
                      camera)
        follow = body(camera, "public bool Follow(InputEvent input, Func<Vector2, bool> inOpening)")
        self.assertRegex(follow, r"if \(Armed == DragKind\.Turn4D\)\s*\{\s*Turn\(_pending\.X \* RadiansPerPixel, "
                                 r"_pending\.Y \* RadiansPerPixel\);")
        self.assertRegex(follow, r"else if \(Armed == DragKind\.Spin3D\)\s*\{\s*SpinBy\(_pending\.X \* RadiansPerPixel, "
                                 r"_pending\.Y \* RadiansPerPixel\);")
        # The three-pixel rule keeps every click a click; an unbound drag is still a drag, so its release opens no menu.
        self.assertIn("motion.Position.DistanceTo(_from) < DragThreshold", follow)
        self.assertIn("Dragging = true;", follow)
        self.assertIn("public const float DragThreshold = 3;", camera)
        self.assertIn("public const double RadiansPerPixel = .004;", camera)

    def test_right_turns_only_q_and_left_only_the_spin_with_the_26_november_directions(self):
        camera = text(D02 / "ShellCamera.cs")
        turn = body(camera, "public void Turn(double ax, double ay)")
        spin = body(camera, "public void SpinBy(double ax, double ay)")
        # The direction fix of 26 November 2026 stays: the x-w turn takes the opposite angle, the y-w turn its own.
        self.assertIn("Rotate(Q, 0, 3, -ax);", turn)
        self.assertIn("Rotate(Q, 1, 3, ay);", turn)
        self.assertNotIn("Spin", turn)
        self.assertIn("Rotate(Spin, 0, 2, ax);", spin)
        self.assertNotRegex(spin, r"\bQ\b")

    def test_the_shell_routes_drags_pans_wheel_and_clicks(self):
        shell = text(PROJECT / "Shell.cs")
        # Both followers see every event (no short-circuit), and a drag or a pan is no click.
        self.assertIn("var turned = !carried && D02.ShellJumble.On && (Turn(@event) | Pan(@event));", shell)
        self.assertIn("!_menuPointer && D02.ShellJumble.Pan.Follow(input, ViewAt, PaneSize, D02.ShellJumble.Zoom.Factor);",
                      shell)
        self.assertIn("case InputEventMouseButton { ButtonIndex: MouseButton.Left, Pressed: false } up when !turned && !carried:", shell)
        self.assertIn("if (GripClick(up, at)) GetViewport().SetInputAsHandled();", shell)
        self.assertIn("else D02.ShellPick.Click(at.X, at.Y, ViewAt(up.Position));", shell)
        self.assertIn("case InputEventMouseButton { ButtonIndex: MouseButton.Right, Pressed: false } right when !turned:",
                      shell)
        self.assertIn("menuChrome.OpenContextMenu(right.Position);", shell)
        # The grip gesture is a Ctrl+left click with the grip held; a Ctrl+left drag is the pan's.
        self.assertIn("_gripPress = down.CtrlPressed && D02.ShellGrip.Held", shell)
        self.assertIn("!up.CtrlPressed", body(shell, "private bool GripClick(InputEventMouseButton up, (uint X, uint Y) at)"))
        self.assertIn("D02.ShellJumble.Zoom.Follow(@event, ViewAt)", shell)
        pan = text(D02 / "ShellPan.cs")
        self.assertIn("_view = button.CtrlPressed ? viewAt(button.Position) : null;", pan)
        self.assertIn("case InputEventMouseButton { ButtonIndex: MouseButton.Left } button:", pan)
        self.assertIn("motion.Position.DistanceTo(_from) < ShellCamera.DragThreshold", pan)

    def test_the_chain_draws_the_spin_after_q(self):
        """The chain sends spin-transposed times Q (the spin as the core applies it for Local and the rings); the CPU
        mirror projects with the same matrix."""
        shell = text(PROJECT / "Shell.cs")
        self.assertIn("D02.ShellHopf.Drawn == D02.ShellHopf.Chain ? _camera.ChainCamera() : _camera.ColumnMajor();", shell)
        self.assertIn("var q = D02.ShellHopf.Drawn == D02.ShellHopf.Chain ? _camera.Chain() : _camera.Q;", shell)
        self.assertIn("sum += Spin[k * 4 + row] * Q[k * 4 + column];", text(D02 / "ShellCamera.cs"))

    def test_scripted_drags_name_their_button(self):
        """The d02 player's drag step takes "button" and "ctrl"; the 4D checks drag with the right button."""
        jumble = text(D02 / "ShellJumble.cs")
        self.assertIn('var right = step.TryGetProperty("button", out var button) && button.GetString() == "right";', jumble)
        self.assertIn('var ctrl = step.TryGetProperty("ctrl", out var held) && held.GetBoolean();', jumble)
        self.assertIn('+ (inLocal ? " in local" : "") + (right ? " right" : "") + (ctrl ? " ctrl" : "");', jumble)
        self.assertIn("ButtonIndex = button, Pressed = true, Position = at, GlobalPosition = at, ButtonMask = mask, "
                      "CtrlPressed = ctrl", jumble)
        for name in ("rotate", "motion"):
            script = json.loads(text(SHELL / "d02_scripts" / f"{name}.json"))
            drags = [step for step in script["steps"] if "drag" in step]
            self.assertTrue(drags and all(step.get("button") == "right" for step in drags), name)
        run = text(SHELL / "d02_run.py")
        self.assertIn('"drag 200 0 right", "wait 1000 ms", "drag 0 120 right"', run)
        self.assertIn('"drag 4.25 0 right"', run)


# A row-major 4x4 matrix as ShellCamera keeps it.
def identity() -> list[float]:
    return [1.0 if row == column else 0.0 for row in range(4) for column in range(4)]


def rotate(q: list[float], a: int, b: int, angle: float) -> None:
    c, s = math.cos(angle), math.sin(angle)
    for j in range(4):
        x, y = q[a * 4 + j], q[b * 4 + j]
        q[a * 4 + j], q[b * 4 + j] = c * x - s * y, s * x + c * y


class Camera:
    """ShellCamera's Turn, SpinBy and Chain on sample drags."""
    RATE = .004

    def __init__(self):
        self.q, self.spin = identity(), identity()

    def drag(self, button: str, dx: float, dy: float) -> None:
        ax, ay = dx * self.RATE, dy * self.RATE
        if button == "right":
            rotate(self.q, 0, 3, -ax)
            rotate(self.q, 1, 3, ay)
        else:
            rotate(self.spin, 0, 2, ax)
            c, s = math.cos(ay), math.sin(ay)
            for j in range(4):
                y, z = self.spin[j * 4 + 1], self.spin[j * 4 + 2]
                self.spin[j * 4 + 1], self.spin[j * 4 + 2] = c * y - s * z, s * y + c * z

    def chain(self) -> list[float]:
        return [sum(self.spin[k * 4 + row] * self.q[k * 4 + column] for k in range(4))
                for row in range(4) for column in range(4)]


def apply(m: list[float], v: tuple) -> list[float]:
    return [sum(m[row * 4 + k] * v[k] for k in range(4)) for row in range(4)]


def close(a, b) -> bool:
    return all(abs(x - y) < 1e-12 for x, y in zip(a, b))


class CameraSamples(unittest.TestCase):
    def test_a_right_drag_turns_q_alone_and_moves_the_near_side_with_the_pointer(self):
        camera = Camera()
        camera.drag("right", 200, 0)
        self.assertEqual(camera.spin, identity())
        near = apply(camera.q, (0, 0, 0, 1))
        self.assertGreater(near[0], 0)  # rightward: the near side (+w) moves right
        camera = Camera()
        camera.drag("right", 0, 120)
        self.assertLess(apply(camera.q, (0, 0, 0, 1))[1], 0)  # downward: down on screen, the core's y runs up
        self.assertTrue(close(camera.chain(), camera.q))  # with no spin the chain draws Q as before

    def test_a_left_drag_turns_the_spin_alone_and_never_moves_w(self):
        camera = Camera()
        camera.drag("left", 160, -90)
        self.assertEqual(camera.q, identity())
        self.assertNotEqual(camera.spin, identity())
        self.assertFalse(close(camera.chain(), camera.q))  # the chain draws the 3D turn
        chain = camera.chain()
        self.assertTrue(close(chain[12:16], camera.q[12:16]))  # w' stays Q's w: no cell nears the 4D eye
        for v in ((1, 2, 3, .5), (-.3, .1, .7, -.9)):
            self.assertAlmostEqual(sum(x * x for x in apply(chain, v)), sum(x * x for x in v))


# --- Item 1: zoom and pan -------------------------------------------------------------------------------------------

class Zoom(unittest.TestCase):
    def test_the_zoom_reaches_sixteen_times_the_opening_and_never_past_the_core(self):
        zoom = text(D02 / "ShellZoom.cs")
        self.assertIn("public const double MaxFactor = 16;", zoom)
        said = zoom[zoom.index("MinFactor = .5;"):zoom.index("public const double MaxFactor")]
        self.assertIn(OWNER, re.sub(r"\s*///\s*", " ", said))
        shape = text(D02 / "ShellShape.cs")
        self.assertIn("public const float CoreZoomMax = 64f;", shape)
        self.assertIn("shape[3] = (float)Math.Min(zoom * factor, CoreZoomMax);", shape)
        header = text(ROOT / "renderer" / "core" / "include" / "sa2_interop.h")
        self.assertEqual(float(re.search(r"#define SA2_SHAPE_ZOOM_MAX ([0-9.]+)f", header).group(1)), 64.0)
        self.assertRegex(text(SHELL / "d02_run.py"), r"ZOOM_STEP, ZOOM_MIN, ZOOM_MAX = 1\.1, 0\.5, 16\.0\b")
        # Sample opening zooms: the chain's 1.15 and the rings' fit reach 16 times inside the core's limit; Local's
        # (about 4.5) stops at the core's 64.
        for opening, sent in ((1.15, 18.4), (1 / math.tan(.85 / 2), 16 / math.tan(.85 / 2)), (4.51, 64.0)):
            self.assertAlmostEqual(min(opening * 16, 64.0), sent, places=6)


# ShellPan's clamp, read from its constants.
PAN = text(D02 / "ShellPan.cs")
PICTURE_SHARE, KEEP = constant(PAN, "PictureShare"), constant(PAN, "Keep")


def reach(pane: tuple, factor: float) -> float:
    return max(0.0, min(pane)) / 2 * (KEEP + PICTURE_SHARE * factor)


def clamp(offset: tuple, pane: tuple, factor: float) -> tuple:
    limit, length = reach(pane, factor), math.hypot(*offset)
    if length <= limit:
        return offset
    return (offset[0] * limit / length, offset[1] * limit / length) if length > 0 else (0.0, 0.0)


class Pan:
    """ShellPan's per-view offsets: Move, Refit and Reset."""

    def __init__(self):
        self.offsets = {}

    def move(self, view, by, pane, factor):
        before = self.offsets.get(view, (0.0, 0.0))
        self.offsets[view] = clamp((before[0] + by[0], before[1] + by[1]), pane, factor)

    def refit(self, view, pane, factor):
        if pane[0] > 0 and pane[1] > 0 and view in self.offsets:
            self.offsets[view] = clamp(self.offsets[view], pane, factor)

    def reset(self, view):
        self.offsets.pop(view, None)


# Sample panes (window pixels): Global's opening and Local's drawn opening at 1280x720 and at 1920x1080.
PANES = {"Global": [(560, 520), (900, 830)], "Local": [(300, 180), (420, 252)]}
FACTORS = (.5, 1, 2, 4, 16)


class PanSamples(unittest.TestCase):
    def test_the_picture_never_leaves_its_pane(self):
        """However far a drag goes, the picture's nearest point stays inside the pane: the picture spans at least
        PictureShare times the zoom factor of half the pane's shorter side, and its centre reaches at most Keep plus
        that from the pane's centre."""
        for panes in PANES.values():
            for pane in panes:
                half = min(pane) / 2
                for factor in FACTORS:
                    radius = PICTURE_SHARE * factor * half
                    for angle in range(0, 360, 15):
                        far = (1e6 * math.cos(math.radians(angle)), 1e6 * math.sin(math.radians(angle)))
                        x, y = clamp(far, pane, factor)
                        nearest = math.hypot(x, y) - radius
                        self.assertLessEqual(nearest, KEEP * half + 1e-6)
                        self.assertLess(nearest, half)  # inside the pane's inscribed circle
                    self.assertGreater(reach(pane, factor), 0)
                self.assertGreater(reach(pane, 16), reach(pane, 1))  # a larger picture reaches further

    def test_pan_is_per_view_clamped_again_and_reset(self):
        pan = Pan()
        glob, local = PANES["Global"][0], PANES["Local"][0]
        pan.move("Global", (40, -25), glob, 1)
        self.assertEqual(pan.offsets["Global"], (40, -25))
        self.assertNotIn("Local", pan.offsets)  # one view's pan leaves the other's
        pan.move("Local", (5000, 0), local, 4)
        self.assertAlmostEqual(pan.offsets["Local"][0], reach(local, 4))
        pan.refit("Local", local, .5)  # zooming out reaches less far
        self.assertAlmostEqual(math.hypot(*pan.offsets["Local"]), reach(local, .5))
        kept = pan.offsets["Local"]
        pan.refit("Local", (0, 0), 4)  # a hidden pane keeps its pan
        self.assertEqual(pan.offsets["Local"], kept)
        self.assertEqual(pan.offsets["Global"], (40, -25))
        pan.reset("Local")
        self.assertNotIn("Local", pan.offsets)
        self.assertEqual(pan.offsets["Global"], (40, -25))

    def test_the_source_keeps_the_pan_per_view_view_only_and_reset_with_the_opening(self):
        self.assertIn("private readonly Dictionary<ulong, Vector2> _offsets = new();", PAN)
        self.assertIn("return half * (Keep + PictureShare * factor);", PAN)
        self.assertIn("Move(view, _pending, pane(view), factor(view));", PAN)
        self.assertIn("public void Reset(ulong view) => _offsets.Remove(view);", PAN)
        self.assertIn("if (pane.X > 0 && pane.Y > 0 && _offsets.TryGetValue(view, out var offset))", PAN)
        # View-only: ShellPan names neither the host, the session, the labels nor the command log; the shell sends
        # its offset to the core (ABI 11) as view state.
        for word in ("HostLibrary", "Session", "Command", "Label", "Log"):
            self.assertNotIn(word, PAN, word)
        self.assertIn("public static ShellPan Pan { get; } = new();", text(D02 / "ShellJumble.cs"))
        shape = body(text(D02 / "ShellShape.cs"), "public static int Set(")
        self.assertRegex(shape, r"if \(!Openings\.TryGetValue\(view, out var was\) \|\| "
                                r"!System\.Linq\.Enumerable\.SequenceEqual\(was, opening\)\)\s*\{\s*"
                                r"ShellJumble\.Pan\.Reset\(view\);")
        shell = text(PROJECT / "Shell.cs")
        self.assertRegex(shell, r"foreach \(var view in new\[\] \{ HostLibrary\.View, HostLibrary\.Local \}\)\s*\{\s*"
                                r"D02\.ShellJumble\.Pan\.Refit\(view, PaneSize\(view\), "
                                r"D02\.ShellJumble\.Zoom\.Factor\(view\)\);")
        # Drawn by the core's ABI 11 (a candidate): each view's offset, rounded and kept within SA2_VIEW_PAN_MAX, is
        # sent when it changes, Local only while it is open, and the anchors move with the picture.
        self.assertIn("Drawn by the core since its ABI 11", PAN)
        self.assertNotIn("Not drawn yet.", PAN)
        self.assertRegex(shell, r"D02\.ShellJumble\.Pan\.Refit\(view, PaneSize\(view\), "
                                r"D02\.ShellJumble\.Zoom\.Factor\(view\)\);\s*SendPan\(library, view\);")
        send = body(shell, "private void SendPan(")
        self.assertIn("var offset = D02.ShellJumble.Pan.Offset(view);", send)
        self.assertIn("if (view == HostLibrary.Local && !_localOpen)", send)
        self.assertIn("Math.Clamp((int)Math.Round(offset.X), -HostLibrary.ViewPanMax, HostLibrary.ViewPanMax)", send)
        self.assertIn("if (_panSent.TryGetValue(view, out var sent) && sent == pan)", send)
        self.assertIn('Require(library, "m6h_set_view_pan", library.SetViewPan(_host, view, pan.X, pan.Y));', send)
        self.assertIn("public const int ViewPanMax = 8191;", text(PROJECT / "HostLibrary.cs"))
        self.assertEqual(shell.count("Panned("), 6)  # the helper, the two strip views and the three grip panes


# --- Item 2: windowed mode ------------------------------------------------------------------------------------------

FRAME = text(CHROME / "Ui" / "ChromeFrame.cs")
FIT = text(CHROME / "Model" / "FrameFit.cs")
SYSTEM = json.loads(text(LAB / "data" / "design" / "system.json"))
WINDOWS = ((1920, 1080), (1600, 900), (1280, 720))
DOCK_SHARE = constant(FRAME, "DockShare")
RIGHT_BELOW, LEFT_BELOW = constant(FRAME, "RightDockBelow"), constant(FRAME, "LeftDockBelow")
REFERENCE = (constant(FIT, "ReferenceWidth"), constant(FIT, "ReferenceHeight"))
LEAST, PAIR_SHARE = constant(FIT, "SideDockLeast"), constant(FIT, "PairShare")
HAND_FLOOR = constant(FIT, "SideDockHandFloor")


def px(token: str, scale: float) -> int:
    """Tokens.Size: the shipped density's units times the unit times the display scale, rounded half to even."""
    density = SYSTEM["density"]
    units = density["tokens"][token][density["presets"].index(density["shipped"])]
    return 0 if units == 0 else max(1, round(units * density["unit"] * scale))


def heights(parts: list, main: int, height: int) -> list:
    """FrameFit.Heights: the column's parts give way towards their floors before the main part does."""
    out, wanted, give = [0] * len(parts), 0, 0
    main_floor = parts[main][1]
    main_want = max(main_floor, parts[main][0])
    for i, (natural, floor) in enumerate(parts):
        if i != main:
            natural = max(floor, natural)
            wanted, give = wanted + natural, give + natural - floor
    deficit = max(0, wanted + main_want - height)
    factor = min(1.0, deficit / give) if give > 0 else 0
    taken = 0
    for i, (natural, floor) in enumerate(parts):
        if i != main:
            natural = max(floor, natural)
            cut = math.floor((natural - floor) * factor)
            out[i], taken = natural - cut, taken + cut
    owed = min(deficit, give) - taken
    for i, (_natural, floor) in enumerate(parts):
        if i != main and owed > 0:
            cut = min(out[i] - floor, owed)
            out[i], owed = out[i] - cut, owed - cut
    out[main] = max(main_floor, height - sum(h for i, h in enumerate(out) if i != main))
    return out


def side_dock(token: int, w: int, h: int, below: float, revealed: bool, rule: str) -> int:
    """A side dock's shown panel width: 0 folded to its rail. "before" is the frame's rule until 1 December 2026,
    "after" FrameFit.SideDockFolds and SideDockWidth."""
    if rule == "before":
        return 0 if w < below and not revealed else int(min(token, w * DOCK_SHARE))
    room = min(1, w / REFERENCE[0]) * min(1, h / REFERENCE[1])
    folds = w < below or math.floor(token * room) < math.ceil(token * LEAST)
    if folds and not revealed:
        return 0
    width = math.floor(token * room)
    if folds:  # opened by hand over the fold (O-2): it scales too, down to its hand floor
        width = max(width, math.ceil(token * HAND_FLOOR))
    return int(min(width, math.floor(w * DOCK_SHARE)))


def layout(w: int, h: int, scale: float = 1.0, revealed: bool = False, rule: str = "after") -> dict:
    """The sample-mode solve workspace (library left, history right, the pair alone in the centre): the pair's area
    (the centre column's width times the pair split's height) over the client area. The centre column holds a top
    strip and a document row of one bar each, the pair with its head, the bars strip of two bars and the folded
    bottom dock's tabs; each strip's floor is one status line."""
    token, rail, line, bar = px("dock.width", scale), px("rail.width", scale), px("status.height", scale), \
        px("bar.height", scale)
    left = side_dock(token, w, h, LEFT_BELOW, revealed, rule)
    right = side_dock(token, w, h, RIGHT_BELOW, revealed, rule)
    centre_width = w - 2 * rail - left - right
    centre_height = h - bar
    want = math.floor(centre_height * PAIR_SHARE)
    pair = heights([(bar, line), (bar, line), (want, 0), (2 * bar, line), (line, line)], 2, centre_height)[2]
    split = heights([(px("rail.height", scale) + line, line), (want, 0)], 1, pair)[1]
    return {"share": centre_width * split / (w * h), "left": left, "right": right}


class Windowed(unittest.TestCase):
    def test_the_side_docks_give_way_first_below_the_reference_window(self):
        self.assertIn(OWNER, FIT)
        self.assertEqual(REFERENCE, (1920, 1080))
        self.assertIn("public static bool SideDockFolds(int tokenWidth, float windowWidth, float windowHeight, float below)",
                      FIT)
        self.assertIn("double width = Math.Floor(tokenWidth * Room(windowWidth, windowHeight));", FIT)
        self.assertIn("return (int)Math.Min(width, Math.Floor(windowWidth * share));", FIT)
        self.assertIn("FrameFit.SideDockFolds(Tokens.Px(\"dock.width\"), Window.X, Window.Y, side == DockSide.Right ? "
                      "RightDockBelow : LeftDockBelow);", FRAME)
        self.assertIn("int rule = SideDockWidth(tokenWidth, windowWidth, windowHeight, share, overFold);", FIT)
        self.assertIn("FrameFit.SidePanelOf(Tokens.Px(\"dock.width\"), window.X, window.Y, DockShare, folds, ", FRAME)
        # The d02 dump's "folded" follows the frame's own rule.
        self.assertIn('json.WriteBoolean("folded", _frame.Folds(DockSide.Right));', text(D02 / "ShellJumble.cs"))

    def test_the_pairs_share_at_1280x720_is_no_smaller_than_at_1920x1080(self):
        for scale in (1.0, 1.5):
            shares = {size: layout(*size, scale)["share"] for size in WINDOWS}
            self.assertGreaterEqual(shares[(1280, 720)], shares[(1920, 1080)], (scale, shares))
            # Below the reference window the docks narrow before the views do: the share at 1600x900 grew.
            before = layout(1600, 900, scale, rule="before")["share"]
            self.assertGreater(shares[(1600, 900)], before, scale)
            # At the reference window nothing changed; at 1280x720 both docks were already folded.
            for size in ((1920, 1080), (1280, 720)):
                self.assertAlmostEqual(shares[size], layout(*size, scale, rule="before")["share"], places=12)

    def test_sample_numbers(self):
        """The shares the report quotes, at display scale 1 with the workspace's docks."""
        before = [round(layout(*size, rule="before")["share"], 3) for size in WINDOWS]
        after = [round(layout(*size)["share"], 3) for size in WINDOWS]
        self.assertEqual(before, [0.619, 0.554, 0.661])
        self.assertEqual(after, [0.619, 0.607, 0.661])
        docks = [(layout(*size)["left"], layout(*size)["right"]) for size in WINDOWS]
        self.assertEqual(docks, [(184, 184), (127, 127), (0, 0)])

    def test_a_panel_opened_by_hand_over_the_fold_scales_with_the_window(self):
        """ADR-D03 A4, the owner's pick O-2 (1): a side panel the person opens by hand over the fold (B31) scales with
        the window like the automatic ones, never below its hand floor; narrower than an automatic panel's least
        width, its contents keep that width and scroll sideways in the dock's scroll."""
        self.assertIn("O-2 (1)", FIT)
        self.assertIn("if (overFold) width = Math.Max(width, Math.Ceiling(tokenWidth * SideDockHandFloor));", FIT)
        self.assertIn("public static int SideDockContentLeast(int tokenWidth) => "
                      "(int)Math.Ceiling(tokenWidth * SideDockLeast);", FIT)
        self.assertIn("if (folds) panelBody.CustomMinimumSize = new Vector2(Math.Max(panelBody.CustomMinimumSize.X, "
                      "FrameFit.SideDockContentLeast(Tokens.Px(\"dock.width\"))), panelBody.CustomMinimumSize.Y);", FRAME)
        self.assertIn('Name = "DockScroll", HorizontalScrollMode = ScrollContainer.ScrollMode.Auto', FRAME)
        token, least = px("dock.width", 1.0), math.ceil(px("dock.width", 1.0) * LEAST)
        widths = {size: layout(*size, revealed=True)["left"] for size in ((1280, 720), (1500, 600), (1500, 1080), (640, 360))}
        self.assertEqual(widths, {(1280, 720): 81, (1500, 600): 79, (1500, 1080): 143, (640, 360): 46})
        for size, width in widths.items():
            # Narrower than before (the token width), so the views keep more of a small window.
            self.assertLess(width, layout(*size, revealed=True, rule="before")["left"], size)
            self.assertGreaterEqual(width, math.ceil(token * HAND_FLOOR), size)
        # Where the panel is narrower than its contents' least width, they scroll sideways.
        self.assertEqual([size for size, width in widths.items() if width < least], [(1280, 720), (1500, 600), (640, 360)])
        # K2, 28 December 2026: that rule gave a script's drawing a hundred pixels, so a panel opened by hand has what its
        # content needs now (FrameFit.SidePanels), and the rule holds for a panel that the frame shows by itself.
        self.assertIn("return new SidePanel(Math.Max(least, dragged > 0 ? dragged : overFold ? tokenWidth : rule), least);", FIT)
        # The views gain what the panel gives up.
        self.assertGreater(layout(1280, 720, revealed=True)["share"], layout(1280, 720, revealed=True, rule="before")["share"])

if __name__ == "__main__":
    unittest.main()
