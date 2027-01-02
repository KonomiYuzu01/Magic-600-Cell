using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// G1b of the styles, the half that needs a window: the bar at the top with the tools that the program has in it, the line of the keys and the ring of the keyboard
// in `graphite`, beside the same window in `plain`. What must never happen: a control of the bar that is gone or is called otherwise, another order of the focus, a
// press that misses the key under the pointer, a line whose keys have several heights, a ring over an opening of the core, and a frame that is drawn at rest.
internal static class K2GraphiteLinesUi
{
    public const string Mode = "k2-graphite-lines";
    private const string Id = "graphite";

    // A solve that was just opened: its clock stands and waits for the first act.
    private sealed class Clock : ISolveTimeHost
    {
        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class =>
            request.Read($"{{\"version\":1,\"read\":\"solve.time\",\"request\":{request.Json},\"opening\":\"o1\",\"revision\":{K2SmallUi.Revision},\"reading\":{{\"state\":0,\"workspace\":0}},\"refused\":null,\"value\":{{\"seconds\":0,\"running\":false,\"since\":null,\"interrupted\":false}}}}", present);
        public SentCall Send(string row, string args, UserEvent? asked, string expect) => new(SentState.NotSent);
        public void Say(string words, bool warns) { }
        public void Unsay(Func<string, bool> match) { }
    }

    public static async Task Run(Node host, string root, string scratch, string fault)
    {
        string folder = Path.Combine(scratch, Mode), design = Path.Combine(root, "tools/looklab/data/design"); if (Directory.Exists(folder)) Directory.Delete(folder, true); Directory.CreateDirectory(folder); SceneTree tree = host.GetTree(); bool card = RenderingServer.GetRenderingDevice() != null;
        void Check(bool good, string what) { if (!good) throw new Exception((fault.Length > 0 ? fault : Mode) + ": " + what); }
        async Task Frames(int count) { for (int i = 0; i < count; i++) await host.ToSignal(tree, SceneTree.SignalName.ProcessFrame); }
        async Task Rest(string what) { await Frames(6); for (int i = 0; Baker.Now.IsProcessing(); i++) { Check(i < 2000, what + ": the baker does not come to rest"); await Frames(1); } await Frames(6); }
        if (card) { GD.Print("LOOKLAB_GRAPHICS " + JsonSerializer.Serialize(new { driver = RenderingServer.GetCurrentRenderingDriverName(), display = DisplayServer.GetName(), adapter = RenderingServer.GetVideoAdapterName() })); DisplayServer.WindowSetVsyncMode(DisplayServer.VSyncMode.Disabled); }
        Node place = host; if (card) { var port = new SubViewport { Size = new Vector2I(1920, 1080), RenderTargetUpdateMode = SubViewport.UpdateMode.Always, GuiEmbedSubwindows = true }; host.AddChild(port); place = port; }
        var session = new LiveSession(root, folder); place.AddChild(session); if (session.FindChild("SampleTaskClock", true, false) is Godot.Timer runs) runs.Stop(); await Frames(60); ChromeFrame frame = session.Frame; var said = new List<string>(); Safe.Reset();
        DesignSystem system = DesignSystem.Load(Path.Combine(design, "system.json")); MotionTable motions = MotionTable.Parse(File.ReadAllText(Path.Combine(design, "motion.json")), system);
        ThemeFamily[] themes = Directory.GetFiles(Path.Combine(design, "themes"), "*.json").OrderBy(path => path, StringComparer.Ordinal).Select(path => ThemeFamily.Load(path, system)).ToArray();
        TokenSet Tokens(bool high = false, string theme = Id, double text = 1) => new(system, themes.First(one => one.Id == theme), system.ShippedDensity, text, null, null, high);
        var styles = new StyleResolver(design, system, themes, motions) { Report = said.Add }; Controls.Into(styles); PartStyles.Plain = (tokens, _) => styles.Look(PlainStyle.Id, tokens); Baker.Folder = Path.Combine(design, "styles/materials"); frame.PlansOf = PlanSet.From(design, said.Add);
        var on = new StyleOn(styles, said.Add); Viewport eye = place as Viewport ?? tree.Root; async Task<Image> Seen() { await host.ToSignal(RenderingServer.Singleton, RenderingServer.SignalName.FramePostDraw); Image image = eye.GetTexture().GetImage(); image.Convert(Image.Format.Rgba8); return image; }
        async Task Wear(string id, TokenSet tokens) { frame.ApplyTokens(tokens, true); if (on.Id == id) on.Follow(tokens); else Check(on.Put(id, tokens), id + " is refused: " + string.Join("; ", said)); await Rest(id); Check(Safe.Log.All(one => !card && one.Contains("no graphics device")), id + " was put on with faults: " + string.Join(" || ", Safe.Log.Take(3))); }
        async Task Shot(string name) { if (!card) return; using Image image = await Seen(); image.SavePng(Path.Combine(folder, name + ".png")); }

        // The bar as the shell fills it, in its order.
        if (!card) { tree.Root.Size = new Vector2I(1920, 1080); await Frames(4); }
        HBoxContainer tools = frame.BarTools; foreach (string lab in new[] { "ThemeButton", "SampleChip" }) if (tools.GetNodeOrNull<Control>(lab) is { } own) own.Visible = false;
        var time = new SolveTime(new Clock(), TimeZoneInfo.Utc); time.Take(K2SmallUi.Receipt()); time.Step(0, false); var clock = new TimerCell(new SessionTimer(), () => frame.Tokens, () => 0); clock.Bind(time); int undone = 0;
        var steps = new StepButtons(() => frame.Tokens, undo => undo ? "Undo" : "Redo", _ => null, row => { if (row == SessionRows.Undo) undone++; }); frame.Rebuilt += steps.Dress; frame.Recoloured += steps.Dress;
        Button number = ChromeWidgets.Tool("5", "5 own changes"); number.Name = "OwnChangesNumber"; Button preset = SessionWidgets.RowTool("theme.select", "Next of the six presets", frame.Tokens, (_, _) => { }, "preset.next", "preset.next"); preset.Name = "PresetButton";
        var cell = new SessionCell(new SessionCellModel(), () => frame.Tokens); PanelContainer core = SessionWidgets.Chip(frame, "core", "severity.ok", "The core draws"); core.Name = "CoreChip";
        foreach (Control one in new Control[] { clock, cell, steps, number, preset, core }) tools.AddChild(one); tools.MoveChild(number, 0); tools.MoveChild(clock, 1); tools.MoveChild(cell, 2);

        Control Bar() => (Control)frame.FindChild("TopBar", true, false); bool Mine(Control one) => one is FinderField || one.Name == BarSays.MoreName;
        // What is said of a control to somebody who does not see it, and whether the keyboard stops at it.
        string Said(Control one) => one.AccessibilityName.Length > 0 ? one.AccessibilityName : (one as Button)?.Text is { Length: > 0 } words ? words : (one as Label)?.Text ?? "";
        IEnumerable<Control> Whole() => Bar().FindChildren("*", nameof(Control), true, false).OfType<Control>().Where(one => !Mine(one) && one is BaseButton or PanelContainer && one.IsVisibleInTree());
        string Called(Control one) => one.Name.ToString().StartsWith('@') ? "" : one.Name.ToString(); string[] Words() => Whole().Select(one => $"{Called(one)} {(one is BaseButton ? Said(one).TrimEnd(' ', (char)0x2022) : "")} {one.FocusMode}").OrderBy(one => one, StringComparer.Ordinal).ToArray();
        string[] Order() => Whole().Where(one => one.FocusMode == Control.FocusModeEnum.All).Select(Called).ToArray();
        void Same(string[] was, string[] now, string what) => Check(was.SequenceEqual(now), $"{what}: {string.Join(" | ", now.Except(was))} for {string.Join(" | ", was.Except(now))}, {string.Join(',', now)}");
        async Task Send(Vector2 at, bool down) { eye.PushInput(new InputEventMouseMotion { Position = at, GlobalPosition = at }, true); await Frames(1); eye.PushInput(new InputEventMouseButton { Position = at, GlobalPosition = at, ButtonIndex = MouseButton.Left, Pressed = down, ButtonMask = down ? MouseButtonMask.Left : 0 }, true); await Frames(2); }

        if (!card) await Wear(Id, Tokens());
        frame.SelectWorkspace(frame.Workspaces.Order[0]); await Wear(PlainStyle.Id, Tokens()); string[] words = Words(), order = Order(); string before = string.Join('|', tools.GetChildren().OfType<Control>().Select(one => $"{one.Name} {one.Visible} {one.GetGlobalRect()} {one.ThemeTypeVariation}")); await Shot("plain");
        // The letters of every type of the theme, which the engine keeps beyond the style that gave them if nobody takes them back.
        Theme theme = frame.Theme ?? session.FindChildren("*", nameof(Control), true, false).OfType<Control>().First(one => one.Theme != null).Theme;
        string Letters() => string.Join('|', theme.GetFontSizeTypeList().Order(StringComparer.Ordinal).Select(type => type + ":" + string.Join(',', theme.GetFontSizeList(type).Select(name => name + theme.GetFontSize(name, type))))) + "|" + string.Join('|', theme.GetConstantTypeList().Order(StringComparer.Ordinal).Select(type => type + ":" + string.Join(',', theme.GetConstantList(type).Order(StringComparer.Ordinal).Select(name => name + theme.GetConstant(name, type)))));
        string letters = Letters();
        Check(order.Length >= 3, "the keyboard stops at nothing in the bar");

        foreach (double text in new[] { 1, 1.5 })
        {
            string at = $"at {text}: "; await Wear(Id, Tokens(text: text)); await Shot(text > 1 ? "graphite-large" : "graphite"); var more = (Button)Bar().FindChild(BarSays.MoreName, true, false); float high = MathF.Round(30 * (float)frame.Tokens.DisplayScale);
            // One height, one middle, in one line or two.
            Control[] line = Bar().FindChildren("*", nameof(Control), true, false).OfType<Control>().Where(one => one.IsVisibleInTree() && (one is Button && !clock.IsAncestorOf(one) || one == clock)).ToArray();
            foreach (Control one in line) Check(Math.Abs(one.Size.Y - high) < .6f, $"{at}{one.Name} {Said(one)} is {one.Size.Y} high and not {high}"); float[] middles = line.Select(one => one.GetGlobalRect().GetCenter().Y).ToArray(); Check(middles.Max() - middles.Min() <= 1, $"{at}the keys stand in more than one line: {string.Join(' ', middles)}");
            Check(more.Visible && !core.Visible && !cell.Visible, at + "what is seldom needed stands in the bar"); Check(tools.GetNode<Control>(BarSays.FindButton) is var find && find.Size.X > 200, at + "the finder is no field");
            foreach (Control one in line.Where(one => one is Button)) Check(one.Size.X >= 24 * text - .5f, $"{at}{one.Name} is {one.Size.X} wide");
            // Every tool of the column is in sight, and all are equally large.
            Button[] ways = frame.FindChild("SeatTools", true, false).GetChildren().OfType<Button>().ToArray(); ScrollContainer column = (ScrollContainer)ways[0].GetParent().GetParent(); Rect2 sees = column.GetGlobalRect().Grow(.5f);
            Check(ways.Length > 10 && ways.All(way => way.Size.IsEqualApprox(ways[0].Size) && sees.Encloses(way.GetGlobalRect())) && Math.Min(ways[0].Size.X, ways[0].Size.Y) >= 24 * text - .5f, $"{at}{ways.Length} tools of {ways[0].Size} are not all in sight in {column.Size}");
            // Behind one press stands everything that `plain` has, by the same words and in the same order of the keyboard.
            more.GrabFocus(); more.ButtonPressed = true; await Rest("more"); if (text == 1) { Same(words, Words(), "the words of the bar are others"); Same(order, Order(), "the keyboard goes another way"); await Shot("graphite-more"); }
            cell.GrabFocus(); more.ButtonPressed = false; await Rest("less"); Check(more.HasFocus() && !cell.Visible, at + "the focus is lost behind the last key"); more.ReleaseFocus();
        }

        // A press at each corner of a key meets it, and the key and its words stay where they are while it is down.
        await Wear(Id, Tokens()); Button undo = steps.GetChild<Button>(0); Rect2 rest = undo.GetGlobalRect();
        foreach (Vector2 corner in new[] { rest.Position + Vector2.One, rest.End - Vector2.One, new Vector2(rest.Position.X + 1, rest.End.Y - 1), rest.GetCenter() })
        {
            int was = undone; await Send(corner, true); Check(undo.GetDrawMode() is BaseButton.DrawMode.Pressed or BaseButton.DrawMode.HoverPressed, $"a press at {corner} of {rest} is missed"); Check(undo.GetGlobalRect() == rest, "the key has another place while it is down"); if (corner == rest.GetCenter()) await Shot("graphite-down"); await Send(corner, false); Check(undone == was + 1, "a press did nothing");
        }

        // The line of the keys: a cap has room to its words, and none is higher than the line.
        foreach (Control part in frame.FindChild("KeyRowKeys", true, false).GetChildren().OfType<Control>().Where(part => part.Visible))
        {
            Control cap = part.GetChild<Control>(0), says = part.GetChild<Control>(1); Check(says.Position.X - cap.Position.X - cap.Size.X >= 6, $"{((Label)says).Text} touches its key"); Check(cap.GetGlobalRect() is var box && ((Control)part.GetParent().GetParent()).GetGlobalRect().Grow(.5f).Encloses(box), $"the cap of {((Label)says).Text} at {box} is cut");
        }

        // The ring of the keyboard is in the colour of the hand, round the view that was chosen and over no opening of the core.
        var ground = (GraphiteLayer)frame.LayersShown[0]; Color hand = ChromeBody.Engine(PartStyles.Now.Ink(Parts.Bar, "accent.line"));
        foreach (string view in new[] { "Global", "Local" })
        {
            frame.Choose(view); await Frames(3); Check(ground.RingInk.IsEqualApprox(hand) && !hand.IsEqualApprox(frame.Tokens.C("control.focus")), $"the ring of {view} is {ground.RingInk} and not {hand}"); Rect2 pane = (view == "Global" ? frame.Global : frame.Local).GetGlobalRect(); float wide = frame.Tokens.Px("focus.width");
            Check(ground.RingAt is { } ring && ring.Grow(-wide).IsEqualApprox(pane), $"the ring of {view} at {ground.RingAt} is not round {pane}"); foreach (Place other in frame.Places!.Views) Check(!new Rect2(other.At.X, other.At.Y, other.At.Width, other.At.Height).Intersects(new Rect2(ground.RingAt!.Value.Position, new Vector2(wide, pane.Size.Y))) && !new Rect2(other.At.X, other.At.Y, other.At.Width, other.At.Height).Intersects(new Rect2(pane.End.X, pane.Position.Y, wide, pane.Size.Y)), $"the ring of {view} lies over a picture");
        }
        await Shot("graphite-ring");

        // The buttons beside a piece stand in one row of one height on a sheet, and the sheet takes no press from the view.
        var beside = new PieceButtonsUi(new PieceButtons(), () => frame.Tokens, (id, _) => id == PieceButton.Pin ? "no room" : null, (_, _) => { }); frame.Overlays.AddChild(beside); beside.Show(new PieceBox(700, 400, beside.Room.X, beside.Room.Y)); await Rest("beside"); await Shot("graphite-beside");
        Rect2[] keys = beside.GetChildren().OfType<Button>().Select(one => one.GetGlobalRect()).ToArray(); Check(keys.Length == 5 && keys.All(key => Math.Abs(key.Size.Y - keys[0].Size.Y) < .6f && Math.Abs(key.Position.Y - keys[0].Position.Y) < .6f), "the buttons beside a piece have several heights: " + string.Join(' ', keys)); Check(beside.MouseFilter == Control.MouseFilterEnum.Ignore && beside.Room.Y > keys[0].Size.Y + 8 && keys[0].Position.X > 700, $"the sheet has no edge round the keys: {beside.Room}, {keys[0]}, {beside.MouseFilter}");
        frame.Overlays.RemoveChild(beside); beside.QueueFree();

        // The line of the special states is one well with its words and the way out, and a sign on a view is a small key. They go as they came.
        frame.States.Say(Special.Practice, StateBand.Practice(true, false, true).State); frame.States.Say(Special.Recording, StateBand.Recording(true)); Control practice = frame.Global.AddMark("state.notdrawn", "practice copy", "accent.strong", "Your own solve does not change"), waits = frame.Global.AddMark("preview.moves", "preview waits", "state.preview", "Nothing is done yet"); await Rest("band"); await Shot("graphite-band");
        Control band = (Control)frame.FindChild(ChromeFrame.BandName + "Scroll", true, false); Button[] ways2 = band.FindChildren("Leave*", nameof(Button), true, false).OfType<Button>().ToArray(); Check(ways2.Length == 2 && ways2.All(way => band.GetGlobalRect().Grow(.5f).Encloses(way.GetGlobalRect())), $"the ways out stand over the line of states: {band.GetGlobalRect()}, {string.Join(' ', ways2.Select(way => way.GetGlobalRect()))}");
        Check(ControlStates.Told(waits) == PartStates.Waiting && ControlStates.Told(practice) == PartStates.Rest && waits.Size.Y <= 26 && waits.Size.Y >= 18, $"the sign of a preview is {waits.Size}, {ControlStates.Told(waits)}");
        frame.States.Say(Special.Practice, null); frame.States.Say(Special.Recording, null); frame.Global.ReplaceMarks("state.notdrawn", null); frame.Global.ReplaceMarks("preview.moves", null);

        // At rest no control of the bar is drawn again.
        eye.PushInput(new InputEventMouseMotion { Position = new Vector2(900, 500), GlobalPosition = new Vector2(900, 500) }, true); await Rest("rest"); int drawn = 0; void count() => drawn++; Control[] all = Bar().FindChildren("*", nameof(Control), true, false).OfType<Control>().Append(Bar()).ToArray();
        foreach (Control one in all) one.Draw += count; await Frames(120); foreach (Control one in all) one.Draw -= count; Check(drawn == 0 && !Baker.Now.IsProcessing(), drawn + " drawings of the bar at rest");

        // A window with less room, as small as it may be: the field is a sign again and nothing stands outside.
        if (eye is SubViewport port1) port1.Size = new Vector2I(1000, 640); else tree.Root.Size = new Vector2I(1000, 640); await Rest("small"); await Shot("graphite-small"); foreach (Control one in Bar().FindChildren("*", nameof(Button), true, false).OfType<Control>().Where(one => one.IsVisibleInTree())) Check(one.GetGlobalRect() is var box && box.End.X <= frame.Size.X + .5f && box.Position.X >= -.5f, $"{one.Name} stands outside of a small window: {box}");
        if (eye is SubViewport port2) port2.Size = new Vector2I(1920, 1080); else tree.Root.Size = new Vector2I(1920, 1080); await Rest("large");

        await Wear(PlainStyle.Id, Tokens()); await Shot("plain-back"); Same(words, Words(), "the words after the way back"); Same(order, Order(), "the order after the way back"); string after = string.Join('|', tools.GetChildren().OfType<Control>().Select(one => $"{one.Name} {one.Visible} {one.GetGlobalRect()} {one.ThemeTypeVariation}"));
        Check(before == after, "the tools after the way back: " + string.Join(" | ", after.Split('|').Except(before.Split('|'))) + " for " + string.Join(" | ", before.Split('|').Except(after.Split('|'))));
        string left = Letters(); Check(letters == left, "letters or widths of the style are left in the theme: " + string.Join(" | ", left.Split('|').Except(letters.Split('|')).Take(6)) + " for " + string.Join(" | ", letters.Split('|').Except(left.Split('|')).Take(6)));
        Check(said.Count == 0, "said: " + string.Join("; ", said)); GD.Print($"LOOKLAB_K2_GRAPHITE_LINES {words.Length} controls of the bar, {order.Length} stops of the keyboard"); GD.Print("LOOKLAB_K2_GRAPHITE_LINES_PASS"); session.QueueFree(); await Frames(3);
    }
}
