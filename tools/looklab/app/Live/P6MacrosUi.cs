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
        foreach (Vector2I size in new[] { new Vector2I(1280, 720), new Vector2I(1920, 1080) }.Where(size => fault.Length == 0 || (fault == UnaskedFault ? size.X == 1280 : fault.StartsWith(size.X.ToString(), StringComparison.Ordinal))))
        {
            // Each size has a window of its own.
            tree.Root.Size = size; Safe.Reset(); var session = new LiveSession(root, Path.Combine(folder, "session" + size.X)); host.AddChild(session); tree.Root.Size = size; ChromeFrame frame = session.Frame;
            var b = new Bench(host, folder, $"{size.X}x{size.Y}", Check) { Frame = frame, Solve = new P6Solve(places) }; await b.Rest();
            // A software driver draws the puzzle for a second and more: its first picture stays.
            void Still() { foreach (SubViewport view in session.FindChildren("*", nameof(SubViewport), true, false).OfType<SubViewport>()) if (view.RenderTargetUpdateMode != SubViewport.UpdateMode.Disabled) view.RenderTargetUpdateMode = SubViewport.UpdateMode.Disabled; }
            Still();
            b.Solve.Frame = frame; b.Window = b.Solve.Shelves(() => frame.Tokens); MacroWindow window = b.Window; StepsRowView.Place(frame);
            b.Steps = new StepsRowView(new StepsModel(new AdrP1Ui.Closed()), () => frame.Tokens, () => (false, null)) { Drops = (data, by) => b.Desk.Macros.Lifted(data) is { } macro ? b.Solve.Add(macro, by) : SolveMacros.NoMacro };
            frame.Put(window.Shelf, "panel.library"); frame.Put(window.Source, "glyph.macro"); frame.Put(b.Steps, "command.bar"); frame.OnViews.AddChild(window.Hand); frame.OnLook(window.Dress);
            var step = new P5LocksUi.Each(() => { Still(); window.Step(false); }); host.AddChild(step);
            frame.ShowPart(Parts.Shelf); await b.Rest();

            // "1280" and "1920" are one size alone, and "1280-hand" one part of it.
            bool Part(string name) => !fault.Contains('-') || fault == UnaskedFault || fault.EndsWith("-" + name, StringComparison.Ordinal);
            if (Part("shelf")) await Shelf(b, fault); else { b.Solve.Tell(); await b.Read(); }
            if (Part("sockets")) await Sockets(b);
            if (Part("hand")) await Hand(b);
            if (Part("source")) await Source(b);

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

    // P6.11 to P6.13: the sockets, by keys, by a drag and with Preview.
    private static async Task Sockets(Bench b)
    {
        void Check(bool good, string what) => b.Check(good, $"{b.At}: {what}"); P6Solve solve = b.Solve; Sockets sockets = b.Desk.Sockets; SocketRow Row(string name) => sockets.Rows.First(row => row.Name == name);
        int[] corners = solve.Of(34); Vector2 Field(string name) { var field = b.Seen("SocketField_" + name); if (field == null) { Check(false, "no field for " + name); return Vector2.Zero; } return field.GetGlobalRect().GetCenter(); }
        await b.Click(b.Tile("corner swap")); await b.Read(() => sockets.Macro?.Name == "corner swap"); await b.Push("ShelfPageSockets"); await b.Read(() => Row("target").Script != null); b.Whole(b.Shelf, "the sockets"); await b.Shot("12-sockets");
        Check(sockets.Rows.Count == 3 && sockets.Rows.All(row => row.ByRole && row.Script != null), "the sockets do not hold the roles: " + string.Join(", ", sockets.Rows.Select(row => row.Stands)));
        // Tab goes from socket to socket. What is typed stands in the field alone until Enter, a wrong one says what is expected, and Esc takes it back.
        await b.Click(Field("target")); await b.Press(Key.Tab); Check(b.Keys() == "SocketField_buffer_a" && b.Desk.Socket == "buffer_a", $"Tab goes to {b.Keys()}, and the desk is at {b.Desk.Socket}"); await b.Type("nowhere"); await b.Press(Key.Enter); await b.Frames(4);
        Check(Row("buffer_a") is { ByRole: true, Typed: "nowhere", Why: Magic600.Chrome.Sockets.NoPlace }, $"a wrong place: {Row("buffer_a")}"); await b.Shot("13-socket-wrong"); await b.Press(Key.Escape); await b.Frames(4); Check(Row("buffer_a").Typed == null && b.Keys() == "SocketField_buffer_a", "Esc leaves the typing, or the field");
        string place = PlaceNames.Place(corners[20]); await b.Type(corners[20].ToString()); await b.Press(Key.Enter); await b.Frames(4); Check(Row("buffer_a") is { ByRole: false } typed && typed.Stands == place, $"a typed place: {Row("buffer_a")}"); await b.Shot("14-socket-own");
        // Enter for the chosen piece, and the place that is dragged there.
        solve.Chosen = corners[5]; await b.Click(Field("target")); await b.Press(Key.Enter); await b.Frames(4); Check(Row("target").Stands == PlaceNames.Place(corners[5]), $"Enter for the chosen piece: {Row("target")}"); await b.Push("SocketEmpty"); await b.Frames(4); Check(Row("target").ByRole, "the Target's socket does not go back to the role");
        // One taken away, moved and added: each is one list that goes out whole.
        solve.Sent.Clear(); await b.Click(Field("buffer_b")); await b.Press(Key.Delete, ctrl: true); await b.Read(() => sockets.Rows.Count == 2); Check(sockets.Rows.Count == 2 && solve.Sent.Count(one => one.StartsWith("macro.socket.set", StringComparison.Ordinal)) == 1, $"Ctrl+Delete leaves {sockets.Rows.Count} sockets and sent {string.Join(", ", solve.Sent)}");
        await b.Click(Field("buffer_a")); await b.Press(Key.Up, ctrl: true); await b.Read(() => sockets.Rows[0].Name == "buffer_a"); Check(sockets.Rows[0].Name == "buffer_a", "Ctrl+Up moves nothing"); await b.Press(Key.Down, ctrl: true); await b.Read(() => sockets.Rows[1].Name == "buffer_a");
        // With these places one turned copy and more move both: they are gone through, and one is previewed by a press of its own.
        solve.Sent.Clear(); await b.Push("SocketsPreview"); await b.Read(() => b.Desk.Copies.Shown != null); Check(b.Desk.Copies.Which is { Number: 1, Count: > 1 } && !solve.Sent.Any(one => one.StartsWith("operation.preview", StringComparison.Ordinal)), $"the copies: {b.Desk.Copies.Line}"); await b.Shot("15-copies");
        await b.Push("CopyNext"); Check(b.Desk.Copies.Which?.Number == 2, "Next: " + b.Desk.Copies.Line); await b.Push("SocketsPreview"); await b.Read(() => solve.Sent.Any(one => one.StartsWith("operation.preview", StringComparison.Ordinal))); Check(solve.Sent.Count(one => one.StartsWith("operation.preview", StringComparison.Ordinal)) == 1, "the copy was not previewed: " + b.Desk.Why);
        await b.Push("SocketAdd"); await b.Click(b.Seen("SocketValueNameText")!.GetGlobalRect().GetCenter()); await b.Type("times"); await b.Shot("16-add"); b.Whole(b.Shelf, "a new socket"); await b.Push("SocketTypeNat"); await b.Read(() => sockets.Rows.Count == 3); Check(sockets.Rows[^1].Of is { Kind: SocketKind.Value, Type: SocketType.Nat, Name: "times" }, "no value was added"); await b.Push("SocketAdd");
        await b.Push("SocketsPreview"); await b.Frames(4); Check(b.Desk.Why?.Contains("times", StringComparison.Ordinal) == true, $"an empty value is previewed, or nothing is said: {b.Desk.Why}"); await b.Click(Field("times")); await b.Type("-1"); await b.Press(Key.Enter); await b.Frames(4); Check(Row("times").Why == SocketValue.Takes(SocketType.Nat), $"-1 is a natural number: {Row("times")}");
        await b.Type("12"); await b.Press(Key.Enter); await b.Frames(4); Check(Row("times").Script == "12", $"12 is none: {Row("times")}"); await b.Shot("17-values"); b.Whole(b.Shelf, "the values");
        // None moves them all: one sentence.
        await b.Click(Field("buffer_a")); await b.Type(corners[21].ToString()); await b.Press(Key.Enter); await b.Push("SocketsPreview"); await b.Read(() => b.Desk.Why != null); Check(b.Desk.Why == SocketCopies.None, "no copy moves these: " + b.Desk.Why); await b.Shot("18-none");
        await b.Push("ShelfPageSockets");
    }

    // P6.14 to P6.18: the macro in hand over the views.
    private static async Task Hand(Bench b)
    {
        void Check(bool good, string what) => b.Check(good, $"{b.At}: {what}"); P6Solve solve = b.Solve; Stencil hand = b.Desk.Stencil; StencilLayer layer = b.Window.Hand; int[] corners = solve.Of(34); int Previews() => solve.Sent.Count(one => one.StartsWith("operation.preview", StringComparison.Ordinal));
        async Task<Vector2> Of(int position, string view = ViewChoice.Global) { await b.Read(() => layer.Stands); if (layer.Of(view, position) is { } at) return at; Check(false, $"{PlaceNames.Place(position)} does not stand in {view}"); return Vector2.Zero; }
        solve.Roles["buffer_a"] = corners[8]; solve.Tell(); await b.Click(b.Tile("corner cycle")); await b.Read(() => b.Desk.Sockets.Macro?.Name == "corner cycle"); solve.Sent.Clear();
        // By L the hand is at the Target, and the copy through it is drawn with what it holds.
        await b.Press(Key.L); Check(hand.InHand, "L takes nothing in hand: " + b.Desk.Why); await b.Read(() => hand.Shown != null && layer.Stands); Check(hand.Place == solve.Roles["target"] && hand.Shown!.Holds.Contains("target"), $"the hand is at {b.Desk.Line}"); Check(layer.Says == b.Desk.Line && layer.Says!.Contains("Target", StringComparison.Ordinal), $"the line says {layer.Says ?? "nothing"}"); Rect2 foot = ((Control)layer.FindChild("StencilSign", true, false)).GetGlobalRect(); Check(solve.ViewAt(foot.Position + new Vector2(2, 2)) != null && solve.ViewAt(foot.End - new Vector2(2, 2)) != null, $"something lies over the line: {foot}"); await b.Shot("30-hand-target");
        // The arrows go to a neighbour, PgDn through the copies, a number to a cell, and nothing is sent.
        int? was = hand.Place; await b.Press(Key.Right); await b.Read(() => hand.Shown != null); Check(hand.Place != was, "Right leaves the hand where it is"); int rotation = hand.Shown!.Rotation; was = hand.Place; await b.Press(Key.Pagedown); await b.Read(() => hand.Shown != null); Check(hand.Place == was && hand.Shown!.Rotation > rotation, $"PgDn: {b.Desk.Line}"); await b.Press(Key.Pageup); await b.Read(() => hand.Shown != null); Check(hand.Shown!.Rotation == rotation, $"PgUp: {b.Desk.Line}");
        await b.Type("c12"); Check(b.Desk.Typed == "C12", $"typed {b.Desk.Typed}"); await b.Shot("31-hand-cell"); await b.Press(Key.Enter); await b.Read(() => hand.Shown != null); Check(hand.InHand && hand.Place is { } at && solve.Cells(at).Contains(12), $"C12 leads to {b.Desk.Line}"); Check(Previews() == 0, "a key before Enter previews");
        await b.Press(Key.Escape); Check(!hand.InHand && hand.Macro == null && Previews() == 0 && layer.Says == null, $"Esc leaves {b.Desk.Line}, and the line {layer.Says}");
        // Enter lets the copy go, as a preview of exactly its turns.
        await b.Press(Key.L); await b.Read(() => hand.Shown != null); await b.Press(Key.Enter); await b.Read(() => Previews() > 0); Check(Previews() == 1 && hand.Macro == null, $"Enter sent {Previews()} previews: {b.Desk.Why}"); await b.Shot("32-hand-previewed");

        // By the pointer: the nearest place under it, one line, the wheel, and a press lays it.
        solve.Sent.Clear(); await b.Push("ShelfLay"); Check(hand.InHand && hand.Place == null, $"Lay by the mouse is at {b.Desk.Line}"); await b.Read(() => layer.Stands);
        // In a narrow window the drawer of the shelf lies over a part of Global, and what stands under it is not under the pointer.
        int[] free = corners.Where(at => layer.Of(ViewChoice.Global, at) is { } point && solve.ViewAt(point) == ViewChoice.Global && solve.ViewAt(point + new Vector2(9, 9)) == ViewChoice.Global).ToArray(); Check(free.Length > 20, $"{free.Length} places are free"); if (free.Length == 0) return; Vector2 on0 = await Of(free[0]) + new Vector2(4, 3); b.Move(on0); await b.Read(() => hand.Shown != null); Check(hand.Place == free[0], $"the pointer at a place is at {b.Desk.Line}, over {solve.ViewAt(on0)}"); await b.Shot("33-hand-pointer");
        rotation = hand.Shown!.Rotation; await b.Click(await Of(free[0]) + new Vector2(4, 3), MouseButton.WheelDown); await b.Read(() => hand.Shown != null); Check(hand.Place == free[0] && hand.Shown!.Rotation > rotation, $"the wheel: {b.Desk.Line}"); rotation = hand.Shown!.Rotation; b.Move(await Of(free[0]) - new Vector2(3, 2)); await b.Frames(4); Check(hand.Shown?.Rotation == rotation, "a trembling pointer loses the copy");
        // The places stand elsewhere once the view turned, and nothing is drawn of where they stood.
        solve.Turned++; await b.Read(() => layer.Stands); Check(hand.Place == free[0], "a view that turned moves the hand"); await b.Click(await Of(free[0])); await b.Read(() => Previews() > 0); Check(Previews() == 1 && hand.Macro == null, $"a press in the view sent {Previews()}: {b.Desk.Why}");
        // The right button, a press that ends beside the views and a window that loses the focus put it back.
        solve.Sent.Clear(); foreach (string end in new[] { "the right button", "a release beside", "the focus", "another solve", "Jumble" })
        {
            await b.Click(b.Tile("corner cycle")); await b.Read(() => b.Desk.Sockets.Macro?.Name == "corner cycle"); await b.Push("ShelfLay"); await b.Read(() => layer.Stands); Vector2 on = await Of(free[1], ViewChoice.Global); b.Move(on); await b.Read(() => hand.Shown != null); Check(hand.InHand, $"{end}: nothing is in hand: {b.Desk.Why}");
            if (end == "the right button") await b.Click(on, MouseButton.Right); else if (end == "a release beside") { b.Button(on, true); Vector2 beside = b.Shelf.GetGlobalRect().Position + new Vector2(60, 8); b.Move(beside, MouseButtonMask.Left); b.Button(beside, false); } else if (end == "the focus") layer.Notification((int)Node.NotificationWMWindowFocusOut);
            else if (end == "Jumble") { solve.Mode = "jumble_on"; solve.Tell(); } else { solve.Opening = "o2"; solve.Taken = null; solve.Tell(); }
            await b.Read(() => false is var _ && hand.Macro == null); Check(hand.Macro == null && Previews() == 0, $"{end}: {b.Desk.Line} is still in hand, or {Previews()} previews went out");
            if (end == "another solve") await b.Read();
        }
        await b.Push("ShelfLay"); Check(b.Desk.Why == Stencil.JumbleOn, "with Jumble on Lay says " + b.Desk.Why); await b.Shot("34-jumble"); solve.Mode = "jumble_off"; solve.Tell(); await b.Read();
        // A tile is dragged onto a view: it is in hand over the view, and let go there it is a preview. Let go beside, nothing.
        foreach (bool over in new[] { true, false })
        {
            solve.Sent.Clear(); Vector2 from = b.Tile("corner swap"); await b.Click(from); await b.Read(() => b.Desk.Sockets.Macro?.Name == "corner swap"); solve.Sent.Clear(); Rect2 box = b.Frame.Global!.Slot.GetGlobalRect(); Vector2 open = Enumerable.Range(1, 9).Select(n => box.Position + box.Size * new Vector2(1 - n / 10f, .5f)).First(at => solve.ViewAt(at) == ViewChoice.Global); await b.Drag(from, open, release: false); Check(hand.InHand, $"a tile over a view is not in hand: {b.Desk.Why}, lifted {b.Shelf.Tiles.Lifted}, dragged {b.Port.GuiIsDragging()}, over {solve.ViewAt(open)}"); await b.Read(() => layer.Stands);
            Vector2 to = await Of(free[2]); b.Move(to, MouseButtonMask.Left, to); await b.Read(() => hand.Shown != null); Check(hand.Place == free[2], $"the dragged tile is at {b.Desk.Line}"); if (over) await b.Shot("35-hand-dragged"); else { to = b.Shelf.GetGlobalRect().Position + new Vector2(60, 8); b.Move(to, MouseButtonMask.Left, to); await b.Frames(2); }
            b.Button(to, false); await b.Read(() => hand.Macro == null); Check(hand.Macro == null && Previews() == (over ? 1 : 0), $"a tile that is let go {(over ? "over a view" : "beside")} sent {Previews()}: {b.Desk.Why}");
        }
        // An answer that takes its time: the place is there, and the line says that it waits.
        solve.Pends = 40; await b.Click(b.Tile("ring a")); await b.Read(() => b.Desk.Sockets.Macro?.Name == "ring a"); await b.Press(Key.L); await b.Read(() => layer.Stands); Check(hand.Waits && hand.Shown == null && layer.Says!.Contains(Stencil.NotKnown, StringComparison.Ordinal), $"while it waits: {layer.Says}"); await b.Shot("36-hand-waits"); await b.Press(Key.Escape); solve.Pends = 0;
    }

    // P6.21: the source of what is shown, its parameters and the live turn.
    private static async Task Source(Bench b)
    {
        void Check(bool good, string what) => b.Check(good, $"{b.At}: {what}"); SourceView source = b.Window.Source;
        b.Frame.ShowPart(Parts.Source); await b.Rest(); await b.Read(() => b.Desk.Source.Text != null); Check(source.Seen, "the source is not seen"); b.Whole(source, "the source"); await b.Shot("20-source");
        await b.Push("SourceWrite"); Check(b.Solve.Written.Count == 1, "no text went to Write"); b.Frame.ShowPart(Parts.Shelf); await b.Rest();
    }
}
