using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

// What the host of P3 (P3TreeHost.cs) asks of whoever runs it: here a wrong call is written down and the page goes on.
internal static partial class Program
{
    internal static readonly List<string> P3Wrong = new();
    private static void Check(bool good, string what) { if (!good) P3Wrong.Add(what); }
    private static void Equal<T>(T actual, T expected, string what = "values differ") => Check(EqualityComparer<T>.Default.Equals(actual, expected), $"{what}: {actual} != {expected}");
}

namespace LookLab.App.Live
{
    // P3 in the engine: the parts `timeline` and `history` in their seats, driven by a pointer and by keys against the engine's tree. Nothing is sent
    // without the solver's press and no yes counts before its words were seen; both parts show the same choice; every button has a name, and nothing is
    // cut off or lies on another thing at 1280x720 and at 1920x1080. With a folder of its own for pictures it writes one of each state.
    internal static class P3TreeUi
    {
        public const string Mode = "p3-tree";

        // The record as the host gives it of a solve that stands finished on the line that leaves at step 96, and not where the solver is.
        private sealed class RecordHost : IRecordHost
        {
            public Unsent Unsent { get; } = new();
            public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment at) where T : class
            {
                object? none = null; bool record = request.Json.Contains("solve.record", StringComparison.Ordinal); object value = record ? new
                {
                    solve = 1, puzzle = "jumble-off", start = "mixed", practice = false, first = none, last = none, complete = false, entry = none, unfinished = 34, words = none, elsewhere = Array.Empty<object>(), file = "600-cell-solve-2026-12-24.json", days = 3, turns = 312, tried = 140, commits = 9,
                    finished = new[] { new { entry = 20, utc = "2026-12-20T09:00:00Z", orbits = new[] { new { orbit = 7, pieces = 1200 } }, words = none } }, finished_on = new { line = 118, name = none, entry = 164, utc = "2026-12-30T09:00:00Z" }, macros = Array.Empty<object>(),
                } : new { facts = none, solve = new { entry = 1, start = "mixed", practice = false }, moments = Array.Empty<object>(), pieces = Array.Empty<int>(), next = none };
                return request.Read(System.Text.Json.JsonSerializer.Serialize(new { version = 1, read = record ? "solve.record" : "solve.completion", request = System.Text.Json.JsonDocument.Parse(request.Json).RootElement, opening = at.Opening, reading = new { order = 1 }, refused = none, value,
                    revision = new { session = at.Session, epoch = at.Epoch, identity = at.Identity, mode = at.Mode, head = at.Head, state = at.State, workspace = at.Workspace, protection = at.Protection, digest = at.Digest } }), at);
            }
            public SentCall Send(string row, string args, string expect) => new(SentState.NotSent, Why: "the page sends nothing");
            public bool IsThere(SentCall sent) => false;
            public void Ask(RecordFile file, string destination) { }
            public void Say(string words, bool warns) { }
        }

        public static async Task Run(Node host, string root, string scratch, string fault)
        {
            string folder = Path.Combine(scratch, Mode); if (Directory.Exists(folder)) Directory.Delete(folder, true); Directory.CreateDirectory(folder);
            SceneTree tree = host.GetTree(); var wrong = new List<string>(); int looked = 0; var session = new LiveSession(root, folder); host.AddChild(session); ChromeFrame frame = session.Frame; Viewport port = frame.GetViewport();
            async Task Frames(int count) { for (int i = 0; i < count; i++) await host.ToSignal(tree, SceneTree.SignalName.ProcessFrame); }
            async Task Rest() { await Frames(4); await host.ToSignal(tree.CreateTimer(.2), SceneTreeTimer.SignalName.Timeout); await Frames(2); }
            void Check(bool good, string what) { looked++; if (!good && wrong.Count < 60) { wrong.Add(what); GD.Print($"LOOKLAB_P3_WRONG {what}   [{Safe.Log.FirstOrDefault()} {Program.P3Wrong.FirstOrDefault()}]"); } }
            // The puzzle is not what is looked at here, and a software driver takes seconds for each picture of it: its views stay dark and still.
            foreach (SubViewport view in session.FindChildren("*", nameof(SubViewport), true, false).OfType<SubViewport>()) { view.Disable3D = true; view.ProcessMode = Node.ProcessModeEnum.Disabled; }
            session.ProcessMode = Node.ProcessModeEnum.Disabled; frame.ProcessMode = Node.ProcessModeEnum.Always;
            RenderingServer.RenderLoopEnabled = false;
            async Task Shot(string name) { if (DisplayServer.GetName() == "headless") return; RenderingServer.RenderLoopEnabled = true; await Frames(2); await host.ToSignal(RenderingServer.Singleton, RenderingServerInstance.SignalName.FramePostDraw); using Image image = port.GetTexture().GetImage(); image?.SavePng(Path.Combine(folder, name + ".png")); RenderingServer.RenderLoopEnabled = false; GD.Print($"P3 picture {name} at {Time.GetTicksMsec() / 1000.0:0.0} s, {Engine.GetProcessFrames()} frames"); }
            tree.Root.Size = new Vector2I(1280, 720); Safe.Reset();

            // The solve of the package, with a goal that is open, a line beside the way, a marked stretch and a finished orbit.
            var solve = new Program.P3Host(); Program.P3Brief(solve); solve.Does(() => solve.Begin("close the ring of the first corner")); for (int i = 0; i < 7; i++) solve.Does(() => solve.Commit(4 + i));
            var model = new SolveTree(solve, row => null); solve.Tree = model; var hand = new TreeHand(model, solve); solve.Hand = hand; var history = new SolveHistory();
            var marks = new SolveMark[] { new(5, "before the second ring", "{}", true, 96, 3, null, 12, "O05", "", null) }; hand.Places = () => marks; var runs = new List<string>(); hand.Runs = (row, argument) => runs.Add(row + " " + argument); hand.Compares = entry => runs.Add("compare " + entry);
            var line = new TimeLine(hand, () => frame.Tokens); var list = new HistoryList(hand, history, () => frame.Tokens); line.Lists += () => frame.ShowPart(Parts.History);
            var step = new P5LocksUi.Each(() => { bool a = line.On && line.IsVisibleInTree(), b = list.On && list.IsVisibleInTree(); bool reads = model.Reading; model.Step(a || b, false); if (!reads) hand.Step(a || b, false, b, a); line.Step(); list.Step(); }); host.AddChild(step);
            solve.Tell(); hand.Finish(96, 5); hand.Finish(125, 12); frame.Put(line, "panel.history"); frame.Put(list, "panel.history"); frame.Needs?.Reach(Parts.History); await Rest();

            void Move(Vector2 at, MouseButtonMask held = 0) => port.PushInput(new InputEventMouseMotion { Position = at, GlobalPosition = at, ButtonMask = held });
            void Button(Vector2 at, bool down, bool twice = false, MouseButton which = MouseButton.Left) => port.PushInput(new InputEventMouseButton { ButtonIndex = which, Pressed = down, DoubleClick = twice, Position = at, GlobalPosition = at, ButtonMask = down ? MouseButtonMask.Left : 0 });
            async Task Click(Vector2 at, bool twice = false) { Move(at); await Frames(1); Button(at, true); Button(at, false); if (twice) { await Frames(1); Button(at, true, true); Button(at, false); } await Frames(4); }
            async Task Press(Key key, string text = "", bool shift = false, bool alt = false, bool ctrl = false) { foreach (bool down in new[] { true, false }) port.PushInput(new InputEventKey { Keycode = key, PhysicalKeycode = key, Pressed = down, ShiftPressed = shift, AltPressed = alt, CtrlPressed = ctrl, Unicode = text.Length > 0 ? text[0] : 0 }); await Frames(3); }
            string Keys() => port.GuiGetFocusOwner()?.Name.ToString() ?? "nothing";
            Vector2 Of(float x, float y) => line.Keys.GetGlobalTransform() * new Vector2(x, y);

            // What can be seen of a part: nothing outside of it, no two of its things on each other, every button with a name.
            void Whole(Control part, string what)
            {
                if (!part.IsVisibleInTree()) { Check(false, what + ": it is not seen"); return; }
                Rect2 all = part.GetGlobalRect().Grow(1); Check(new Rect2(Vector2.Zero, port.GetVisibleRect().Size).Grow(1).Encloses(part.GetGlobalRect()), $"{what}: it stands at {part.GetGlobalRect()}, outside of the window");
                // A part that scrolls up and down itself, as the record does, shows by scrolling what stands below its lower edge; beside it nothing may stand.
                bool tall = part is ScrollContainer { VerticalScrollMode: not ScrollContainer.ScrollMode.Disabled };
                var buttons = part.FindChildren("*", nameof(Godot.Button), true, false).OfType<Button>().Where(one => one.IsVisibleInTree() && one.GetParent() is not ScrollBar).ToArray();
                foreach (Button one in buttons)
                {
                    Check((one.Text.Length > 0 || one.AccessibilityName.Length > 0) && (one.Text.Length > 0 || one.TooltipText.Length > 0), $"{what}: {one.Name} has no name or no tip"); bool scrolls = false; for (Node? up = one.GetParent(); up != null && up != part; up = up.GetParent()) scrolls |= up is ScrollContainer;
                    Rect2 here = one.GetGlobalRect(), seen = tall ? new Rect2(all.Position.X, here.Position.Y, all.Size.X, here.Size.Y).Grow(.5f) : all;
                    if (!scrolls) Check(seen.Encloses(here), $"{what}: {one.Name} at {one.GetGlobalRect()} is cut off by {part.GetGlobalRect()}");
                    Check(one.Size.X + .5f >= one.GetCombinedMinimumSize().X, $"{what}: the words of {one.Name} are cut off");
                }
                for (int i = 0; i < buttons.Length; i++) for (int k = i + 1; k < buttons.Length; k++) Check(!buttons[i].GetGlobalRect().Grow(-1).Intersects(buttons[k].GetGlobalRect().Grow(-1)), $"{what}: {buttons[i].Name} lies on {buttons[k].Name}");
            }

            foreach (Vector2I size in new[] { new Vector2I(1280, 720), new Vector2I(1920, 1080) })
            {
                string at = $"{size.X}x{size.Y}"; tree.Root.Size = size; PartStyles.Put(new PlainStyle(frame.Tokens, null)); frame.ShowPart(Parts.Timeline); await Rest(); frame.ShowPart(Parts.History); await Rest();
                Whole(line, at + ", the line"); Whole(list, at + ", the list"); GD.Print($"P3 {at}: the line {line.GetGlobalRect()}, its lane {line.Keys.Size}, the list {list.GetGlobalRect()}"); await Shot(at + "-rest");

                // A press on a step chooses it in both, and sends nothing.
                int sent = solve.Sent.Count; TreeShape shape = line.Shape; await Click(Of(shape.X(40), shape.LineAt)); Check(model.Chosen == SolveTree.StepKey(40) && solve.Sent.Count == sent && model.Question == null, $"{at}: a press on step 40 chose {model.Chosen}"); await Rest(); await Shot(at + "-chosen"); Whole(list, at + ", a chosen step"); Whole(line, at + ", a chosen step, the line");
                await Press(Key.Right); Check(model.Chosen == SolveTree.StepKey(41) && Keys() == "TimeLineLane", $"{at}: an arrow came to {model.Chosen} with the keys at {Keys()}"); list.Keys.GrabFocus(); await Press(Key.Down); Check(model.Chosen != SolveTree.StepKey(41) && Keys() == "HistoryRows", $"{at}: an arrow in the list leaves {model.Chosen}");

                // Dragging the solver's place only looks. Let go outside, nothing is asked; let go on the line, the question stands with its turns.
                frame.CloseDrawer(); await Rest(); line.Keys.GrabFocus(); var (hx, hy) = shape.Point(model.Here!.Value)!.Value; Vector2 from = Of(hx, hy - 7 * shape.Unit), to = Of(shape.X(model.Total - 9), hy);
                Move(from); Button(from, true); for (int i = 1; i <= 4; i++) { Move(from.Lerp(to, i / 4f), MouseButtonMask.Left); await Frames(1); } Check(model.Dragged != null && model.Question == null, $"{at}: nothing is dragged"); await Shot(at + "-drag"); Vector2 away = new(size.X / 2f, 200); Move(away, MouseButtonMask.Left); Button(away, false); await Frames(3);
                Check(model.Dragged == null && model.Question == null && solve.Sent.Count == sent, $"{at}: a drag that ended outside asked {model.Question?.Words}");
                Move(from); Button(from, true); for (int i = 1; i <= 4; i++) { Move(from.Lerp(to, i / 4f), MouseButtonMask.Left); await Frames(1); } Button(to, false); await Rest(); Check(model.Question is { } asked && asked.Words.StartsWith("Go back ", StringComparison.Ordinal) && solve.Sent.Count == sent && Keys() == "TreeAnswer0", $"{at}: a drag asked {model.Question?.Words ?? "nothing"}, the keys at {Keys()}"); Whole(line, at + ", the question"); await Shot(at + "-question");
                await Press(Key.Escape); Check(model.Question == null && solve.Sent.Count == sent && Keys() == "TimeLineLane", $"{at}: Escape left {model.Question?.Words ?? "no question"}, {solve.Sent.Count - sent} sent, the keys at {Keys()}");

                // Steps for a stretch, by a drag, and its two ends.
                Vector2 a = Of(shape.X(20), shape.LineAt), b = Of(shape.X(30), shape.LineAt); Move(a); Button(a, true); for (int i = 1; i <= 4; i++) { Move(a.Lerp(b, i / 4f), MouseButtonMask.Left); await Frames(1); } Button(b, false); await Frames(3); Check(hand.Range == (20L, 30L), $"{at}: the drag chose {hand.Range}"); await Shot(at + "-range"); await Press(Key.Enter); await Rest();
                TreeStretch? marked = model.Stretches.FirstOrDefault(one => one.First == 20); Check(marked is { Last: 30 }, $"{at}: no stretch was marked; {model.Note}, {model.Reading}, {line.IsVisibleInTree()}, {line.On}, {solve.Reads}; {model.Field?.Key ?? "no field"}, {string.Join(" | ", solve.Said.TakeLast(2))}, sent {string.Join(" | ", solve.Sent.TakeLast(2))}, the keys at {Keys()}"); if (marked != null) { float end = shape.Marked().First(one => one.Of.Key == marked.Key).Last; Vector2 handle = Of(end, shape.LineAt + 4 * shape.Unit), moved = Of(shape.X(33), shape.LineAt + 4 * shape.Unit); Move(handle); Button(handle, true); for (int i = 1; i <= 4; i++) { Move(handle.Lerp(moved, i / 4f), MouseButtonMask.Left); await Frames(1); } Button(moved, false); await Rest(); Check(model.Stretches.Any(one => one.First == 20 && one.Last == 33), $"{at}: the handle moved to {string.Join(", ", model.Stretches.Select(one => one.First + "-" + one.Last))}"); await Shot(at + "-stretch"); await Press(Key.Delete); await Rest(); await Press(Key.Enter); await Rest(); Check(model.Stretches.All(one => one.First != 20), $"{at}: the mark still stands; asked {model.Question?.Words ?? "nothing"}, the keys at {Keys()}"); }

                // A goal's field, and a name that a letter of the part is in.
                line.Keys.GrabFocus(); await Press(Key.G, "g"); await Rest(); Check(Keys() == "TreeName", $"{at}: G leaves the keys at {Keys()}"); Whole(line, at + ", the field"); await Shot(at + "-goal"); await Press(Key.Escape); Check(model.Field == null && Keys() == "TimeLineLane", $"{at}: Escape leaves the field, the keys at {Keys()}");

                // The list: a goal opens and closes, a step opens into its turns, and a find brings the list back.
                frame.ShowPart(Parts.History); await Rest(); list.Keys.GrabFocus(); model.Choose("goal/3"); await Frames(2); bool folded = model.Folded(model.Goals[0]); await Press(folded ? Key.Right : Key.Left); Check(model.Folded(model.Goals[0]) != folded, $"{at}: an arrow does not open a goal"); await Rest(); await Shot(at + "-goals");
                model.Choose(model.Here!.Value); await Frames(2); await Press(Key.Right); await Rest(); Check(hand.Opened == model.Here && hand.OpenTurns is { Count: > 0 }, $"{at}: no turns"); await Press(Key.Right); await Press(Key.Enter); await Rest(); Check(model.Question is { } inside && inside.Words.StartsWith("Go back ", StringComparison.Ordinal) && inside.Words.Contains(" inside step ", StringComparison.Ordinal), $"{at}: a turn asked {model.Question?.Words ?? "nothing"}"); Whole(list, at + ", the turns"); Check(list.Shows(1), $"{at}: the chosen turn is out of sight: {list.Seen}"); await Shot(at + "-turns"); await Press(Key.Escape); await Press(Key.Left); await Press(Key.Left);
                await Press(Key.Slash, "/"); await Rest(); Check(Keys() == "HistoryFind", $"{at}: / leaves the keys at {Keys()}"); foreach (char c in "ring") await Press((Key)char.ToUpperInvariant(c), c.ToString()); await Rest(); Check(hand.Found is { Keys.Count: >= 2 }, $"{at}: {hand.Found?.Keys.Count} found"); await Shot(at + "-find"); await Press(Key.Escape); Check(hand.Filter == null && Keys() == "HistoryRows", $"{at}: Escape leaves the field, the keys at {Keys()}");
                model.Choose("line/118"); await Rest(); await Shot(at + "-line"); Whole(list, at + ", a line"); model.Choose(null); await Frames(2);

                // At rest nothing is asked of the host.
                await Rest(); int reads = solve.Reads; await Frames(20); Check(solve.Reads == reads, $"{at}: {solve.Reads - reads} readings at rest");
            }

            // Low, as the seat may be: the forks are still told apart, and the question is whole.
            var low = new Control { Size = new Vector2(700, 44), Position = new Vector2(20, 120) }; var second = new TimeLine(hand, () => frame.Tokens) { Size = new Vector2(700, 44) }; low.AddChild(second); var ground = new ColorRect { Color = PartDress.Ink(Parts.Timeline, "ground.read"), Size = low.Size }; low.AddChild(ground); low.MoveChild(ground, 0); var layer = new CanvasLayer { Layer = 50 }; layer.AddChild(low); host.AddChild(layer); second.Shown(true); await Rest(); Whole(second, "44 px"); await Shot("low-44"); layer.QueueFree();

            // The record of a solve that is finished on another line says so, and leads there; and so does the list of the solves (P3.28 to P3.30).
            var gone = new List<long>(); var record = new RecordModel(new RecordHost()) { Leaves = _ => 96 }; record.Take(solve.Tell()); var rooms = new List<Control>();
            foreach (float wide in new[] { 200f, 420f })
            {
                var view = new RecordView(record, frame, _ => null, () => { }, null, gone.Add); var room = new ColorRect { Color = frame.Tokens.C("surface.panel"), Size = new Vector2(wide, 320), Position = new Vector2(wide < 300 ? 20 : 240, 200) };
                view.SetAnchorsPreset(Control.LayoutPreset.FullRect); room.AddChild(view); frame.AddChild(room); rooms.Add(room); await Rest(); for (int i = 0; i < 4; i++) record.Step(true, false); await Rest();
                Whole(view, $"the record at {wide}"); Button there = view.FindChildren("RecordGoHere", nameof(Button), true, false).OfType<Button>().Single(); Check(there.IsVisibleInTree(), "the record does not lead to the line"); await Click(there.GetGlobalRect().GetCenter()); Check(gone.LastOrDefault() == 164, "Go here went to " + gone.LastOrDefault());
            }
            await Shot("record"); foreach (Control room in rooms) room.QueueFree();
            var folders = new SolveFolders(); var solves = new SolveListPanel(() => frame.Tokens, folders, () => null); frame.Overlays.AddChild(solves); solves.Show("Open a solve"); object Listed(string name, object? stands) => new { folder = "/solves/" + name, written = 1_798_106_400_000, size = 52_400_000, practice = false, puzzle = "jumble-off", open = false, why = (string?)null, @checked = true, whole = (object?)null, stands };
            object On(bool finished, long? at, string? name) => new { finished, line = at, name, after = at == null ? (long?)null : 96 };
            folders.Take(System.Text.Json.JsonSerializer.Serialize(new { version = 1, look = 1, status = "ready", from = 0, total = 5, solves = new[] { Listed("0123abcd", On(true, null, null)), Listed("1123abcd", On(true, 118, "other corner")), Listed("2123abcd", On(true, 118, null)), Listed("3123abcd", On(false, null, null)), Listed("4123abcd", null) } }));
            await Rest(); Check(folders.Solves.Count == 5 && folders.State == null, "the list does not read: " + folders.State); foreach (Button one in solves.FindChildren("*", nameof(Button), true, false).OfType<Button>().Where(one => one.IsVisibleInTree())) { var font = one.GetThemeFont("font"); Check(font.GetStringSize(one.Text, HorizontalAlignment.Left, -1, one.GetThemeFontSize("font_size")).X <= one.Size.X, "a row of the list is cut off: " + one.Text); }
            await Shot("solves"); solves.Close(); solves.QueueFree();

            Check(Safe.Failures == 0, "a part failed: " + Safe.Log.FirstOrDefault()); Check(Program.P3Wrong.Count == 0, "the host was called wrongly: " + Program.P3Wrong.FirstOrDefault());
            step.QueueFree(); session.QueueFree(); await Frames(2);
            RenderingServer.RenderLoopEnabled = true;
            if (wrong.Count > 0) throw new Exception($"{Mode}: {wrong.Count} wrong, first: {wrong[0]}");
            GD.Print($"LOOKLAB_P3_PASS looked={looked}");
        }
    }
}
