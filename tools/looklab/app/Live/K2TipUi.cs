using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// F2, F27, F32, A-38 and A-39 in the engine: real controls, real mouse motion, and measured tooltip rectangles
// against each control and the window. Runs within the headless mode k2-numbers.
internal static partial class K2TipUi
{
    private const string LongSentence =
        "This tooltip sentence is deliberately longer than a 1280-pixel window so that it must wrap onto multiple lines " +
        "and prove that its final wrapped height is computed before placement rather than growing downward onto its own " +
        "control or past the bottom edge of the window while the user reads the control beside it in ordinary solving use.";

    private sealed partial class Place : Control
    {
        public string Says = "15 pieces"; public int Escapes; public int Clicks;
        public override string _GetTooltip(Vector2 at) => Says;
        public override void _UnhandledKeyInput(InputEvent input) { if (input is InputEventKey { Pressed: true, Keycode: Key.Escape }) Escapes++; }
        public override void _GuiInput(InputEvent input) { if (input is InputEventMouseButton { Pressed: true, ButtonIndex: MouseButton.Left }) { Clicks++; AcceptEvent(); } }
    }

    // It has no extent any more when its tooltip gets its place.
    private sealed partial class Shrinks : Control, ITipPart
    {
        public bool Gone;
        public override string _GetTooltip(Vector2 at) => "It was here";
        public override GodotObject _MakeCustomTooltip(string words) { Flatten(this); Gone = true; return null!; }
        public Rect2? TipPartAt(Vector2 local) => new Rect2(local, new Vector2(8, 8));
    }

    // As a style grows a part: by the transform beside its own, since the engine never lets a control's own scale be nothing.
    private static void Flatten(Control control) { control.OffsetTransformEnabled = true; control.OffsetTransformVisualOnly = false; control.OffsetTransformScale = Vector2.Zero; }

    // What the engine complains of meanwhile.
    private sealed partial class ErrorCount : Logger
    {
        public readonly List<string> Lines = new();
        public override void _LogError(string function, string file, int line, string code, string rationale, bool editorNotify, int errorType, Godot.Collections.Array<ScriptBacktrace> scriptBacktraces) { lock (Lines) Lines.Add(rationale.Length > 0 ? rationale : code); }
    }

    private sealed class StubWays : ISetupSource
    {
        public bool Opened => true;
        public StripWays? Ways { get; } = new(431, new[] { 115, 237 }, new[]
        {
            new StripWay("{\"node\":0}", new[] { 9, -2, 7, 1 }),
            new StripWay("{\"node\":1}", new[] { 5, -8, 3 }),
        }, "every way in the table", null);
        public string? Head => "2 ways to Target";
        public string? Reason => null;
        public string? NoUse => null;
        public void Search(string named) { }
        public void Preview(StripWay way) { }
        public void Use(StripWay way) { }
    }

    public static async Task Run(ChromeFrame frame, string fault)
    {
        SceneTree tree = frame.GetTree(); Viewport port = frame.GetViewport();
        Rect2 win = tree.Root.GetVisibleRect();
        var failures = new List<string>();
        async Task Frames(int count) { for (int i = 0; i < count; i++) await frame.ToSignal(tree, SceneTree.SignalName.ProcessFrame); }
        void Check(bool good, string what) { if (!good) { failures.Add(what); GD.Print("LOOKLAB_K2_TIP_FAIL " + what); } }
        void Escape() { foreach (bool down in new[] { true, false }) port.PushInput(new InputEventKey { Keycode = Key.Escape, PhysicalKeycode = Key.Escape, Pressed = down }); }
        void Move(Vector2 at, Viewport? target = null) => (target ?? port).PushInput(new InputEventMouseMotion { Position = at, GlobalPosition = at, Relative = Vector2.Right });
        void Click(Vector2 at) { foreach (bool down in new[] { true, false }) port.PushInput(new InputEventMouseButton { ButtonIndex = MouseButton.Left, Pressed = down, Position = at, GlobalPosition = at }); }
        List<PopupPanel> LiveTips()
        {
            var found = new List<PopupPanel>();
            void Walk(Node n)
            {
                if (n is PopupPanel p && p.Visible && p.ThemeTypeVariation == "TooltipPanel") found.Add(p);
                for (int i = 0; i < n.GetChildCount(true); i++) Walk(n.GetChild(i, true));
            }
            Walk(tree.Root);
            return found;
        }
        static Rect2 TipBox(PopupPanel tip) => new(tip.Position, tip.Size);
        static bool Inside(Rect2 inner, Rect2 outer) =>
            inner.Position.X >= outer.Position.X - 1 && inner.Position.Y >= outer.Position.Y - 1
            && inner.End.X <= outer.End.X + 1 && inner.End.Y <= outer.End.Y + 1;
        static bool Overlaps(Rect2 a, Rect2 b) =>
            a.Position.X < b.End.X - 1 && a.End.X > b.Position.X + 1 && a.Position.Y < b.End.Y - 1 && a.End.Y > b.Position.Y + 1;
        static float Distance(Rect2 a, Rect2 b)
        {
            float dx = a.End.X < b.Position.X ? b.Position.X - a.End.X : b.End.X < a.Position.X ? a.Position.X - b.End.X : 0;
            float dy = a.End.Y < b.Position.Y ? b.Position.Y - a.End.Y : b.End.Y < a.Position.Y ? a.Position.Y - b.End.Y : 0;
            return Math.Max(dx, dy);
        }

        async Task<(PopupPanel Tip, Label Words, Vector2 Pointer)> HoverAt(Vector2 at, string label, Viewport? target = null, Vector2? localAt = null)
        {
            TipWatch.Clear(frame);
            Move(at - Vector2.Right); Move(at);
            if (target != null && localAt is { } loc) { Move(loc - Vector2.Right, target); Move(loc, target); }
            for (ulong until = Time.GetTicksMsec() + 5000; Time.GetTicksMsec() < until; await Frames(1))
            {
                List<PopupPanel> tips = LiveTips();
                if (tips.Count == 0) continue;
                Check(tips.Count == 1, $"{label}: {tips.Count} tooltips open at once");
                PopupPanel tip = tips[0];
                await Frames(3); // Wait for layout/paint settle so any post-open growth or jump is caught.
                if (!GodotObject.IsInstanceValid(tip) || !tip.Visible) continue;
                return (tip, tip.GetChildren().OfType<Label>().Single(), at);
            }
            throw new Exception("tips: no tooltip came up for " + label);
        }

        async Task<(PopupPanel Tip, Label Words, Vector2 Pointer)> Hover(Control over, string label) =>
            await HoverAt(over.GetGlobalRect().GetCenter(), label);

        async Task CheckPlaced(string name, Control over, Rect2? controlRect = null, bool mustClearControl = true, float maxDistance = float.PositiveInfinity, Vector2? point = null, Viewport? target = null, Vector2? localAt = null)
        {
            Rect2 rect = controlRect ?? over.GetGlobalRect();
            (PopupPanel tip, Label _, Vector2 ptr) = point is { } p ? await HoverAt(p, name, target, localAt) : await Hover(over, name);
            Rect2 box = TipBox(tip);
            Check(Inside(box, win), $"{name}: tooltip {box} outside window {win}");
            if (mustClearControl) Check(!Overlaps(box, rect), $"{name}: tooltip {box} covers control {rect}");
            Check(!box.HasPoint(ptr), $"{name}: tooltip {box} covers pointer {ptr}");
            if (float.IsFinite(maxDistance)) Check(Distance(box, rect) <= maxDistance, $"{name}: tooltip {box} thrown far from control {rect} (dist {Distance(box, rect):0.#})");
            await Frames(3);
            Check(GodotObject.IsInstanceValid(tip) && TipBox(tip) == box, $"{name}: tooltip jumped while pointer rested ({box} -> {(GodotObject.IsInstanceValid(tip) ? TipBox(tip).ToString() : "gone")})");
        }

        // 0. Count SceneTree.NodeAdded calls during a full ChromeFrame rebuild.
        int rebuildNodes = 0;
        SceneTree.NodeAddedEventHandler counter = _ => rebuildNodes++;
        tree.NodeAdded += counter;
        frame.Invalidate(); frame.Flush();
        tree.NodeAdded -= counter;
        GD.Print($"LOOKLAB_K2_TIPS_REBUILD_NODES={rebuildNodes}");
        await Frames(2);

        // 1. Existing F2, F27, F32 checks + next-click passthrough + post-Escape suppression.
        var place = new Place { Position = new Vector2(400, 300), Size = new Vector2(80, 40), ZIndex = 100 }; frame.AddChild(place);
        var (tip0, words, ptr0) = await Hover(place, "place");
        Check(words.Text == "15 pieces", "the tooltip says " + words.Text);
        // Click reaches control while tooltip stands.
        Click(ptr0); await Frames(1);
        Check(place.Clicks == 1, "tooltip blocked click on control: clicks=" + place.Clicks);
        // Words change to a longer sentence while standing (including wrap near bottom!).
        (_, words, _) = await Hover(place, "place grow");
        place.Says = "1510 pieces and more words than before"; await Frames(3);
        Check(words.Text == place.Says && words.GetWindow().Size.X >= words.GetMinimumSize().X, "a standing tooltip still says " + words.Text);
        Check(Inside(TipBox((PopupPanel)words.GetWindow()), win) && !Overlaps(TipBox((PopupPanel)words.GetWindow()), place.GetGlobalRect()), "standing grown tooltip misplaced");
        // Escape takes tooltip away, reaches control, and tooltip does not come back while pointer rests.
        Escape(); await Frames(1);
        Check(place.Escapes == 1, "a tooltip took the Escape: " + place.Escapes);
        Check(!GodotObject.IsInstanceValid(words) || !words.GetWindow().Visible, "the tooltip stands after the Escape");
        await Frames(5);
        Check(LiveTips().Count == 0, "tooltip came back after Escape while pointer rested");
        // Clear + Escape + empty tooltip closes.
        await Hover(place, "place before clear"); TipWatch.Clear(frame); await Frames(2); Escape(); Check(place.Escapes == 2, "a tooltip that an overlay took away took the Escape");
        await Frames(2); (_, words, _) = await Hover(place, "place empty"); place.Says = ""; await Frames(2); Check(!GodotObject.IsInstanceValid(words), "a tooltip stands with nothing to say");
        place.Free();

        // Shortened text keeps full text in tooltip.
        Label cut = ChromeWidgets.Text("1510 pieces in the case", "", true); cut.Position = new Vector2(400, 300); cut.ZIndex = 100; frame.AddChild(cut); cut.Size = new Vector2(30, 20);
        await Frames(3); (_, words, _) = await Hover(cut, "shortened label");
        Check(cut.Atr(cut.Text) is var drawn && drawn != cut.Text && !drawn.Any(char.IsAsciiDigit), "a label too narrow for its number says " + cut.Atr(cut.Text));
        Check(words.Atr(words.Text) == cut.Text, "the tooltip of a shortened text says " + words.Atr(words.Text));
        cut.Text = "15"; cut.Size = new Vector2(200, 20); await Frames(3); Check(cut.Atr(cut.Text) == "15", "a text that fits again says " + cut.Atr(cut.Text));
        cut.Free(); await Frames(2);

        // 2. Control at each edge and each corner of the 1280x720 window (A-38).
        var spots = new (string Name, Vector2 Pos)[]
        {
            ("top-left corner", new(2, 2)),
            ("top edge", new(600, 2)),
            ("top-right corner", new(1198, 2)),
            ("right edge", new(1198, 340)),
            ("bottom-right corner", new(1198, 690)),
            ("bottom edge", new(600, 690)),
            ("bottom-left corner", new(2, 690)),
            ("left edge", new(2, 340)),
        };
        foreach ((string name, Vector2 pos) in spots)
        {
            var probe = new Place { Position = pos, Size = new Vector2(80, 28), ZIndex = 100, Says = "Tooltip near " + name + " with enough words to overflow an unclamped edge" };
            frame.AddChild(probe); await Frames(1);
            await CheckPlaced(name, probe);
            probe.Free(); await Frames(1);
        }

        // 3. Control low in the window with a sentence that must wrap (Bug 2: both on open and on Follow).
        var lowOpen = new Place { Position = new Vector2(40, 668), Size = new Vector2(120, 28), ZIndex = 100, Says = LongSentence };
        frame.AddChild(lowOpen); await Frames(1);
        await CheckPlaced("low wrapped open", lowOpen);
        lowOpen.Free(); await Frames(1);

        var lowGrow = new Place { Position = new Vector2(40, 668), Size = new Vector2(120, 28), ZIndex = 100, Says = "Short" };
        frame.AddChild(lowGrow); await Frames(1);
        var (growTip, growWords, growPtr) = await Hover(lowGrow, "low grow start");
        lowGrow.Says = LongSentence; await Frames(4);
        Check(growWords.Text == LongSentence, "low grow: text did not update");
        Rect2 growBox = TipBox(growTip);
        Check(Inside(growBox, win), $"low wrapped follow: tooltip {growBox} outside window {win}");
        Check(!Overlaps(growBox, lowGrow.GetGlobalRect()), $"low wrapped follow: tooltip {growBox} covers control {lowGrow.GetGlobalRect()}");
        Check(!growBox.HasPoint(growPtr), $"low wrapped follow: tooltip {growBox} covers pointer {growPtr}");
        lowGrow.Free(); await Frames(1);

        // 4. Control as large as almost the whole window.
        var huge = new Place { Position = new Vector2(4, 4), Size = new Vector2(1272, 712), ZIndex = 100, Says = "Whole-window control tooltip beside pointer" };
        frame.AddChild(huge); await Frames(1);
        await CheckPlaced("almost-whole-window center", huge, mustClearControl: false, point: new Vector2(640, 360));
        await CheckPlaced("almost-whole-window corner", huge, mustClearControl: false, point: new Vector2(1220, 704));
        huge.Free(); await Frames(1);

        // 5. Disabled item of an open PopupMenu (Bug 1: PresetSwitcher.cs:49).
        var presets = new ViewPresets();
        presets.Give(ViewPresets.Global, () => new ViewPresets.Offer(new[]
        {
            new ViewPresetEntry("Projection chain", "view.preset.global.chain"),
            new ViewPresetEntry("Ring sheet", "view.preset.global.sheet"),
        }, "Projection chain"));
        var switcher = new PresetSwitcher(presets, ViewPresets.Global, "Global")
        {
            Position = new Vector2(720, 320), Size = new Vector2(140, 28), ZIndex = 100,
            Unavailable = (_, _) => "not ready in this mode",
        };
        frame.AddChild(switcher); await Frames(2);
        Move(new Vector2(10, 10)); await Frames(1);
        switcher.Open(); await Frames(2);
        Rect2 menuRect = new(switcher.Menu.Position, switcher.Menu.Size);
        Vector2 localItem = new(menuRect.Size.X * .5f, menuRect.Size.Y * .3f);
        Vector2 itemAt = menuRect.Position + localItem;
        Move(itemAt - Vector2.Right); Move(itemAt);
        PopupPanel? menuTip = null;
        for (ulong until = Time.GetTicksMsec() + 2000; Time.GetTicksMsec() < until; await Frames(1))
        {
            List<PopupPanel> tips = LiveTips();
            if (tips.Count > 0) { menuTip = tips[0]; await Frames(3); break; }
        }
        Check(menuTip != null && GodotObject.IsInstanceValid(menuTip), "disabled popup menu item: no tooltip came up");
        if (menuTip != null && GodotObject.IsInstanceValid(menuTip))
        {
            Rect2 box = TipBox(menuTip);
            Check(Inside(box, win), $"disabled popup menu item: tooltip {box} outside window {win}");
            Check(!Overlaps(box, menuRect), $"disabled popup menu item: tooltip {box} covers menu {menuRect}");
            Check(!box.HasPoint(itemAt), $"disabled popup menu item: tooltip {box} covers pointer {itemAt}");
            Check(Distance(box, menuRect) <= 40f, $"disabled popup menu item: tooltip {box} thrown far from menu {menuRect} (dist {Distance(box, menuRect):0.#})");
        }
        switcher.Menu.Hide(); switcher.Free(); await Frames(2);

        // 6. A-39 places in LookLab's Chrome/Ui (EditorPanel and ShellOwnView live in renderer/shell, not LookLab).
        // 6a. Repair list row 2 (JumbleLists.cs).
        const string repairJson = "{\"status\":\"completed\",\"input_digest\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\",\"parameters\":{\"cap\":57,\"menu_identity\":\"fddc8532b9184bd1b413c1032b5a7a305dd9fd1f10385d87ba6ec4fd06eb958c\",\"order_digest\":\"5a0429d2946fbf58b495d8f300e24a3fa164b1d9518ce4a5c3f4ef0a40625c3c\",\"tie_rule\":\"lowest value, then smaller pinned index\",\"contract_revision\":\"1\"},\"rows\":[[1,91,50,1,-434],[2,86,14,0,-904],[3,110,7,2,-120]],\"coverage\":{\"meeting_caps\":[1,2,3],\"pairs_tried\":177}}";
        using (JsonDocument doc = JsonDocument.Parse(repairJson))
        {
            RepairListModel model = RepairListModel.Read(doc.RootElement, 1);
            var repair = new RepairListControl(model, new RepairSteps(), new RepairScrub(), false, _ => { }, () => frame.Tokens)
            { Position = new Vector2(680, 180), CustomMinimumSize = new Vector2(540, 220), ZIndex = 100 };
            frame.AddChild(repair); await Frames(2);
            Label? hint = repair.GetNodeOrNull<Label>("RepairHint");
            Check(hint != null && hint.Text.Split(' ', StringSplitOptions.RemoveEmptyEntries).Length <= 8, "repair list head hint missing or > 8 words");
            Control? row2 = repair.FindChild("RepairRow2", true, false) as Control;
            Check(row2 != null, "RepairRow2 not found");
            if (row2 != null)
            {
                Check(row2.TooltipText.StartsWith("#2:", StringComparison.Ordinal), "RepairRow2 tooltip is not row-only: " + row2.TooltipText);
                await CheckPlaced("A-39 repair list row 2", row2);
            }
            repair.Free(); await Frames(1);
        }

        // 6b. Ways list (SetupSlotView.cs).
        var ways = new SetupWaysView(new StubWays(), () => frame.Tokens)
        { Position = new Vector2(700, 220), CustomMinimumSize = new Vector2(360, 180), ZIndex = 100 };
        frame.AddChild(ways); await Frames(2);
        Control? wayLine = ways.FindChild("WayLine", true, false) as Control;
        Check(wayLine != null && wayLine.TooltipText == "9 -2 7 1", "WayLine tooltip is not row-only: " + wayLine?.TooltipText);
        if (wayLine != null) await CheckPlaced("A-39 ways list row", wayLine);
        ways.Free(); await Frames(1);

        // 6c. Rail's Switch button + live OrbitRail cell (ITipPart) in LookLab's real frame.
        OrbitRail rail = LabFrame.SolveOf(frame).Rail;
        if (rail.FindChild("RailCells", true, false) is Control railCells && railCells.IsVisibleInTree())
        {
            Vector2 cellPt = railCells.GetGlobalRect().Position + new Vector2(railCells.Size.X * .5f, railCells.Size.Y * .5f);
            Rect2 cellRect = railCells is ITipPart part && part.TipPartAt(railCells.GetGlobalTransform().AffineInverse() * cellPt) is { } lp
                ? new Rect2(railCells.GlobalPosition + lp.Position, lp.Size) : railCells.GetGlobalRect();
            await CheckPlaced("A-39 rail cell (ITipPart)", railCells, controlRect: cellRect, point: cellPt);
        }
        int working = rail.Cells().First(c => c.Working).Orbit;
        int other = rail.Cells().First(c => c.Orbit != working).Orbit;
        rail.Choose(other); await Frames(2);
        if (rail.FindChild(OrbitRail.ConfirmName, true, false) is Button switchBtn && switchBtn.IsVisibleInTree())
            await CheckPlaced("A-39 rail Switch button", switchBtn);
        else Check(false, "A-39 rail Switch button did not open");
        if (rail.FindChild(OrbitRail.CancelName, true, false) is Button stayBtn) stayBtn.EmitSignal(BaseButton.SignalName.Pressed);
        await Frames(2);

        // 6d. Editor's status line (RunLine from Chrome/Ui; EditorPanel itself lives in renderer/shell).
        var runLine = new RunLine(_ => { })
        {
            Text = "Result: 259,800 pieces checked across 35 orbits",
            TooltipText = "Result: 259,800 pieces checked across 35 orbits with full trace output",
            Position = new Vector2(220, 666), Size = new Vector2(680, 28), MouseFilter = Control.MouseFilterEnum.Stop, ZIndex = 100,
        };
        frame.AddChild(runLine); await Frames(1);
        await CheckPlaced("A-39 editor RunLine", runLine);
        runLine.Free(); await Frames(1);

        // 6e. Drawing's legend (TintLegendRow from Chrome/Ui; ShellOwnView itself lives in renderer/shell).
        var legend = new TintLegendRow(() => frame.Tokens) { Position = new Vector2(640, 672), Size = new Vector2(560, 24), ZIndex = 100 };
        frame.AddChild(legend);
        legend.Show(TintMode.OffLattice, new[] { new TintLegendEntry(null, "off-lattice", 120, 0) }, "Off-lattice tint: 120 pieces off the lattice");
        await Frames(2);
        await CheckPlaced("A-39 drawing legend", legend);
        legend.Free(); await Frames(1);

        // 6f. Drawing's buttons + tall drawing canvas beside them (ShellOwnView itself lives in renderer/shell).
        var drawBtn = new OwnedButton("DrawBtn", "Fit", "Show the whole drawing") { Position = new Vector2(900, 100), Size = new Vector2(80, 28), ZIndex = 100 };
        var drawCanvas = new Place { Position = new Vector2(880, 140), Size = new Vector2(360, 360), ZIndex = 100, Says = "Arrows: next mark. Wheel: zoom. Middle drag: move." };
        frame.AddChild(drawBtn); frame.AddChild(drawCanvas); await Frames(1);
        await CheckPlaced("A-39 drawing button", drawBtn);
        var (drawTip, _, _) = await Hover(drawCanvas, "A-39 tall drawing canvas");
        Rect2 drawTipBox = TipBox(drawTip);
        Check(Inside(drawTipBox, win) && !Overlaps(drawTipBox, drawCanvas.GetGlobalRect()) && !Overlaps(drawTipBox, drawBtn.GetGlobalRect()),
            $"A-39 tall drawing canvas: tooltip {drawTipBox} overlaps canvas/button");
        drawBtn.Free(); drawCanvas.Free(); await Frames(1);

        // What a style grows from nothing has no extent and no inverse: no words of its own, and the engine has nothing to complain of. The second one
        // shrinks between the engine's question for its words and the place of the tooltip.
        {
            var wrong = new ErrorCount(); OS.AddLogger(wrong); var holds = new Place { Position = new Vector2(900, 100), Size = new Vector2(200, 100), ZIndex = 100, Says = "The words around it" }; var flat = new Button { TooltipText = "Its own words", MouseFilter = Control.MouseFilterEnum.Pass, Size = new Vector2(80, 28) }; holds.AddChild(flat); frame.AddChild(holds); Flatten(flat); await Frames(1); Check(flat.GetGlobalTransform().Determinant() == 0, "the control has an extent, and this check sees nothing");
            Check(TipWatch.Now(flat, new Vector2(905, 105)) == "The words around it", "a control without extent speaks for the one around it"); flat.OffsetTransformScale = Vector2.One; Check(TipWatch.Now(flat, new Vector2(905, 105)) == "Its own words", "a control that has grown says nothing"); holds.Free(); await Frames(1); Check(wrong.Lines.Count == 0, "a control without extent: " + string.Join(" | ", wrong.Lines.Take(2)));
            var shrinks = new Shrinks { Position = new Vector2(900, 100), Size = new Vector2(200, 100), ZIndex = 100 }; frame.AddChild(shrinks); await Frames(1); Vector2 on = shrinks.GetGlobalRect().GetCenter(); Move(on - Vector2.One); Move(on); for (int i = 0; i < 400 && !shrinks.Gone; i++) await Frames(1); Check(shrinks.Gone && shrinks.GetGlobalTransform().Determinant() == 0, "no tooltip was asked for, so it did not shrink"); await Frames(4); shrinks.Free(); await Frames(1);
            // The engine itself places the tooltip of this one after its question, and complains once in its own code ("det == 0"); ours throws nothing.
            OS.RemoveLogger(wrong); string[] ours = wrong.Lines.Where(line => line != "Condition \"det == 0\" is true.").ToArray(); Check(ours.Length == 0, "a control that shrinks away: " + string.Join(" | ", ours.Take(2)));
        }

        TipWatch.Clear(frame); await Frames(2);
        if (failures.Count > 0) throw new Exception($"tips: {failures.Count} check(s) failed; first: {failures[0]}");
        GD.Print("LOOKLAB_K2_TIPS_PASS");
    }
}
