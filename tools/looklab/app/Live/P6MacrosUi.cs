using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// Window package P6 in the engine: the parts `shelf`, `stencil` and `source` in the mounted frame, by a pointer and by keys, over a solve that stands in for
// the program's (P6Solve). One picture of each state.
internal static partial class P6MacrosUi
{
    public const string Mode = "p6-macros", UnaskedFault = "p6-macros-unasked";

    // What a page of these checks has at hand.
    private sealed class Bench(Node host, string folder, string at, Action<bool, string> check)
    {
        public readonly SceneTree Tree = host.GetTree(); public readonly string At = at; public readonly Action<bool, string> Check = check;
        public ChromeFrame Frame = null!; public P6Solve Solve = null!; public MacroWindow Window = null!; public StepsRowView Steps = null!;
        public ShelfView Shelf => Window.Shelf; public MacroDesk Desk => Window.Desk; public Viewport Port => Frame.GetViewport();
        private readonly bool card = DisplayServer.GetName() != "headless";

        public async Task Frames(int count) { for (int i = 0; i < count; i++) await host.ToSignal(Tree, SceneTree.SignalName.ProcessFrame); }
        public async Task Rest() { await Frames(4); await host.ToSignal(Tree.CreateTimer(.3), SceneTreeTimer.SignalName.Timeout); await Frames(4); }
        // Until nothing is read any more.
        public async Task Read(Func<bool>? until = null) { for (int n = 0; n < 240 && !(until?.Invoke() ?? Desk.Macros.List.Whole); n++) await Frames(1); await Frames(4); }
        public async Task Shot(string name) { GD.Print($"{Time.GetTicksMsec()} {Engine.GetProcessFrames()} {Tree.Root.Size} {name}"); if (!card) return; await Frames(3); await host.ToSignal(RenderingServer.Singleton, RenderingServer.SignalName.FramePostDraw); using Image image = Port.GetTexture().GetImage(); image.SavePng(Path.Combine(folder, $"{At}-{name}.png")); }
        public void Move(Vector2 to, MouseButtonMask held = 0, Vector2 by = default) { Port.WarpMouse(to); Port.PushInput(new InputEventMouseMotion { Position = to, GlobalPosition = to, ButtonMask = held, Relative = by }, true); }
        public void Button(Vector2 to, bool down, MouseButton which = MouseButton.Left, bool twice = false) => Port.PushInput(new InputEventMouseButton { ButtonIndex = which, Pressed = down, DoubleClick = twice, Position = to, GlobalPosition = to, ButtonMask = down && which == MouseButton.Left ? MouseButtonMask.Left : down && which == MouseButton.Right ? MouseButtonMask.Right : 0 }, true);
        public async Task Click(Vector2 to, MouseButton which = MouseButton.Left, bool twice = false) { Move(to); await Frames(1); Button(to, true, which); Button(to, false, which); if (twice) { Button(to, true, which, true); Button(to, false, which); } await Frames(4); }
        public async Task Press(Key key, bool shift = false, bool ctrl = false, string text = "") { foreach (bool down in new[] { true, false }) Port.PushInput(new InputEventKey { Keycode = key, PhysicalKeycode = key, Pressed = down, ShiftPressed = shift, CtrlPressed = ctrl, Unicode = text.Length > 0 && down ? text[0] : 0 }); await Frames(4); }
        public async Task Type(string words) { foreach (char letter in words) await Press(OS.FindKeycodeFromString(letter.ToString().ToUpperInvariant()), text: letter.ToString()); }
        public async Task Drag(Vector2 from, Vector2 to, bool release = true) { Move(from); await Frames(1); Button(from, true); Vector2 last = from; for (int i = 1; i <= 8; i++) { Vector2 now = from.Lerp(to, i / 8f); Move(now, MouseButtonMask.Left, now - last); last = now; await Frames(1); } if (release) Button(to, false); await Frames(4); }
        public string Keys() => Port.GuiGetFocusOwner()?.Name.ToString() ?? "nothing";
        public Control? Seen(string name) => Frame.FindChildren(name, nameof(Control), true, false).OfType<Control>().FirstOrDefault(one => one.IsVisibleInTree());
        public async Task Push(string name) { if (Seen(name) is BaseButton { Disabled: false } button) { await Click(button.GetGlobalRect().GetCenter()); } else Check(false, $"{At}: the button {name} is {(Seen(name) == null ? "not there" : "off")}"); }
        // In sight, as the solver scrolls to it.
        public Vector2 Tile(string name) { var tile = Shelf.Tiles; string key = Solve.Desk.Shelf.Rows.SelectMany(row => row.Tiles).First(one => one.Macro.Name == name).Key; if (tile.Of(key) is not { } box) return Vector2.Zero; tile.Scroll.ScrollVertical = (int)Math.Max(Math.Min(tile.Scroll.ScrollVertical, box.Position.Y), box.End.Y - tile.Scroll.Size.Y); tile.ForceUpdateTransform(); return tile.Scroll.GetGlobalRect().Position + box.GetCenter() - new Vector2(0, tile.Scroll.ScrollVertical); }
        // Every button and every word of the part is whole inside it, and named.
        public void Whole(Control part, string where)
        {
            Rect2 room = part.GetGlobalRect().Grow(.5f); Check(part.IsVisibleInTree(), $"{At}, {where}: {part.Name} is not seen"); if (!part.IsVisibleInTree()) return;
            foreach (Control one in part.FindChildren("*", "", true, false).OfType<Control>().Where(one => one.GetViewport() == Port && one.IsVisibleInTree() && one is BaseButton or LineEdit or Label && one.Size.X > 0))
            {
                Rect2 box = one.GetGlobalRect(); Check(box.Position.X >= room.Position.X && box.End.X <= room.End.X, $"{At}, {where}: {one.Name} {box} stands out of {room}");
                if (one is Button { TooltipText: "" }) Check(false, $"{At}, {where}: {one.Name} says nothing under the pointer");
            }
        }
    }

    public static async Task Run(Node host, string root, string scratch, string fault)
    {
        string folder = Path.Combine(scratch, Mode); if (Directory.Exists(folder)) Directory.Delete(folder, true); Directory.CreateDirectory(folder);
        SceneTree tree = host.GetTree(); var wrong = new List<string>(); int looked = 0;
        void Check(bool good, string what) { looked++; if (!good && wrong.Count < 60) { wrong.Add(what); GD.Print("LOOKLAB_P6_MACROS_WRONG " + what); } }
        StripPlaces places = StripPlaces.Load(Path.Combine(root, "assets")); PlaceNames.Take(places);
        foreach (Vector2I size in new[] { new Vector2I(1280, 720), new Vector2I(1920, 1080) }.Where(size => fault.Length == 0 || fault == (size.X == 1280 && fault == UnaskedFault ? fault : size.X.ToString())))
        {
            // Each size has a window of its own.
            tree.Root.Size = size; Safe.Reset(); var session = new LiveSession(root, Path.Combine(folder, "session" + size.X)); host.AddChild(session); tree.Root.Size = size; ChromeFrame frame = session.Frame;
            var b = new Bench(host, folder, $"{size.X}x{size.Y}", Check) { Frame = frame, Solve = new P6Solve(places) }; await b.Rest();
            // A software driver draws the puzzle for a second and more: its first picture stays.
            void Still() { foreach (SubViewport view in session.FindChildren("*", nameof(SubViewport), true, false).OfType<SubViewport>()) if (view.RenderTargetUpdateMode != SubViewport.UpdateMode.Disabled) view.RenderTargetUpdateMode = SubViewport.UpdateMode.Disabled; }
            Still();
            b.Window = b.Solve.Shelves(() => frame.Tokens); MacroWindow window = b.Window; StepsRowView.Place(frame);
            b.Steps = new StepsRowView(new StepsModel(new AdrP1Ui.Closed()), () => frame.Tokens, () => (false, null)) { Drops = (data, by) => b.Desk.Macros.Lifted(data) is { } macro ? b.Solve.Add(macro, by) : SolveMacros.NoMacro };
            frame.Put(window.Shelf, "panel.library"); frame.Put(window.Source, "glyph.macro"); frame.Put(b.Steps, "command.bar"); frame.OnLook(window.Dress);
            var step = new P5LocksUi.Each(() => { Still(); window.Step(false); }); host.AddChild(step);
            frame.ShowPart(Parts.Shelf); await b.Rest();

            await Shelf(b, fault);
            await Source(b);

            Check(Safe.Failures == 0, $"{b.At}: a part failed: " + Safe.Log.FirstOrDefault()); frame.OffLook(window.Dress); step.QueueFree(); session.QueueFree(); await b.Frames(3);
        }
        PlaceNames.Take(null);
        if (wrong.Count > 0) throw new Exception($"{(fault.Length > 0 ? fault : Mode)}: {wrong.Count} wrong, first: {wrong[0]}");
        GD.Print($"LOOKLAB_P6_MACROS_PASS looked={looked}");
    }

    // P6.1 to P6.10: what the shelf shows and what its keys and buttons do.
    private static async Task Shelf(Bench b, string fault)
    {
        ShelfView shelf = b.Shelf; P6Solve solve = b.Solve; void Check(bool good, string what) => b.Check(good, $"{b.At}: {what}");
        Check(shelf.Seen && !shelf.Filled, "without a solve the shelf is not seen or has something"); b.Whole(shelf, "no solve"); await b.Shot("01-no-solve");
        var all = solve.Library.ToArray(); solve.Library.Clear(); solve.Tell(); await b.Read(); b.Whole(shelf, "no macro"); await b.Shot("02-no-macro");
        foreach (var (name, macro) in all) solve.Library[name] = macro; solve.Workspace++; solve.Tell(); await b.Read();
        Check(b.Desk.Shelf.Rows.Sum(row => row.Tiles.Count) == all.Length, $"{b.Desk.Shelf.Rows.Sum(row => row.Tiles.Count)} tiles for {all.Length} macros"); Check(b.Desk.Shelf.At == null && solve.Sent.Count == 0, "a macro is chosen before a press");
        if (fault == UnaskedFault) b.Desk.Choose(b.Desk.Shelf.Rows[0].Tiles[0].Key, UserEvent.Click("fault")); Check(solve.Taken == null, "the program chose a macro by itself");
        b.Whole(shelf, "the library"); await b.Shot("03-library");

        // A press chooses, and nothing is committed or previewed by it.
        await b.Click(b.Tile("corner cycle")); await b.Read(() => b.Desk.Sockets.Macro != null); Check(solve.Taken?.Name == "corner cycle" && b.Desk.Shelf.At?.Macro.Name == "corner cycle" && b.Keys() == shelf.Tiles.Name, $"a press chose {solve.Taken?.Name ?? "nothing"}, the keyboard is at {b.Keys()}");
        Check(solve.Sent.All(one => one.StartsWith("macro.select", StringComparison.Ordinal)), "a press on a tile sent " + string.Join(", ", solve.Sent)); await b.Shot("04-chosen");
        // The keys: arrows, Enter, Shift+Enter, Space.
        string was = solve.Taken!.Value.Name; await b.Press(Key.Right); await b.Read(() => b.Desk.Sockets.Macro?.Name != was); Check(solve.Taken?.Name != was, "Right chooses no other tile"); await b.Press(Key.Left); await b.Frames(6); Check(solve.Taken?.Name == was, $"Left is at {solve.Taken?.Name}");
        await b.Press(Key.Down); await b.Frames(6); string below = solve.Taken!.Value.Name; Check(below != was, "Down stays"); await b.Press(Key.Up); await b.Frames(6); Check(solve.Taken?.Name == was, $"Up is at {solve.Taken?.Name}");
        int added = solve.Added.Count; await b.Press(Key.Enter); Check(solve.Added.Count == added + 1 && solve.Added[^1] == solve.Taken?.Name, $"Enter added {string.Join(", ", solve.Added)}");
        solve.Sent.Clear(); await b.Press(Key.Enter, shift: true); await b.Frames(4); Check(solve.Sent.Any(one => one.StartsWith("operation.preview", StringComparison.Ordinal)), "Shift+Enter sent " + string.Join(", ", solve.Sent)); await b.Shot("05-previewed");
        await b.Press(Key.Space); Check(b.Desk.Macros.MarkedCount == 1, $"Space marks {b.Desk.Macros.MarkedCount}"); await b.Shot("06-marked"); await b.Press(Key.Space); Check(b.Desk.Macros.MarkedCount == 0, "Space does not take the mark away");
        await b.Press(Key.Delete); await b.Shot("07-delete"); Check(shelf.FindChildren("*", nameof(Label), true, false).OfType<Label>().Any(one => one.Text == ShelfView.Kept), "Delete says nothing");
        // A double press adds it, a menu opens, and a macro that is refused says why.
        added = solve.Added.Count; await b.Click(b.Tile("corner swap"), twice: true); Check(solve.Added.Count == added + 1 && solve.Added[^1] == "corner swap", "a double press adds nothing"); await b.Click(b.Tile("corner swap"), MouseButton.Right); Check(solve.Opened.Any(one => one.StartsWith("menu", StringComparison.Ordinal)), "no menu on a tile");

        // Find: "/" opens the field, its text filters, Esc empties it and then leaves.
        shelf.Tiles.GrabFocus(); await b.Press(Key.Slash, text: "/"); await b.Frames(3); Check(b.Keys() == "ShelfFindText", "/ leaves the keyboard at " + b.Keys()); await b.Type("ring"); await b.Frames(3);
        Check(b.Desk.Shelf.Rows.SelectMany(row => row.Tiles).All(tile => tile.Macro.Name.Contains("ring", StringComparison.Ordinal) || tile.Macro.Note.Contains("ring", StringComparison.Ordinal)), "the filter shows " + string.Join(", ", b.Desk.Shelf.Rows.SelectMany(row => row.Tiles).Select(tile => tile.Macro.Name))); await b.Shot("08-find");
        await b.Press(Key.Escape); await b.Frames(3); Check(b.Desk.Shelf.Rows.Sum(row => row.Tiles.Count) == all.Length && b.Keys() == "ShelfFindText", "the first Esc"); await b.Press(Key.Escape); await b.Frames(3); Check(b.Keys() == shelf.Tiles.Name, "the second Esc leaves the keyboard at " + b.Keys());

        // The pages of the chosen macro.
        await b.Click(b.Tile("corner cycle")); await b.Read(() => b.Desk.Sockets.Macro?.Name == "corner cycle");
        foreach (ShelfView.Page page in Enum.GetValues<ShelfView.Page>().Where(page => page != ShelfView.Page.None)) { await b.Push("ShelfPage" + page); await b.Frames(30); Check(shelf.Front == page, $"the page {page} is not open"); b.Whole(shelf, "the page " + page); await b.Shot("09-page-" + page.ToString().ToLowerInvariant()); }
        if (shelf.Front != ShelfView.Page.None) await b.Push("ShelfPage" + shelf.Front);

        // The question for a name, and what was typed of it.
        Check(b.Desk.Macros.NameWord("word[+1, +8, -1]") == null, "the fixture: no question"); shelf.Take(); await b.Frames(4); Check(b.Keys() == "ShelfNameText", "the question leaves the keyboard at " + b.Keys()); await b.Type("mine"); await b.Shot("10-name"); b.Whole(shelf, "the question");
        await b.Press(Key.Enter); await b.Frames(8); Check(solve.Library.ContainsKey("mine"), "Enter saved " + string.Join(", ", solve.Sent.TakeLast(2))); await b.Read();

        // A tile that is let go over the steps is added there.
        b.Frame.Model.Itself(() => b.Frame.Model.Drop(Parts.Steps, FrameModel.Pair, DropZone.Right)); await b.Rest(); added = solve.Added.Count; await b.Click(b.Tile("corner cycle")); await b.Frames(4);
        Check(b.Steps.IsVisibleInTree(), "the steps are not seen"); await b.Drag(b.Tile("corner cycle"), b.Steps.GetGlobalRect().GetCenter()); Check(solve.Added.Count == added + 1 && solve.Added[^1] == "corner cycle", $"a tile that was dragged on the steps added {solve.Added.Count - added}"); await b.Shot("11-dragged-on-steps");
        b.Frame.Model.Itself(() => b.Frame.Model.Close(Parts.Steps)); await b.Rest();
    }

    // P6.21: the source of what is shown, its parameters and the live turn.
    private static async Task Source(Bench b)
    {
        void Check(bool good, string what) => b.Check(good, $"{b.At}: {what}"); SourceView source = b.Window.Source;
        b.Frame.ShowPart(Parts.Source); await b.Rest(); await b.Read(() => b.Desk.Source.Text != null); Check(source.Seen, "the source is not seen"); b.Whole(source, "the source"); await b.Shot("20-source");
        await b.Push("SourceWrite"); Check(b.Solve.Written.Count == 1, "no text went to Write"); b.Frame.ShowPart(Parts.Shelf); await b.Rest();
    }
}
