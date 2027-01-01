using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// K0 in the engine: what lies over the picture of a view has its own presses, and the puzzle has none of them. The events go through the viewport
// to the gate that the shell's _Input asks (PointerGate), and the controls are found by walking the tree. Who has a point is the engine's own word.
internal static partial class K0OverUi
{
    public const string Mode = "k0-over", BoxFault = "k0-over-box";

    // The shell's half behind the gate: what a press, a drag, Ctrl and the wheel do to the puzzle and to its picture.
    private sealed partial class Puzzle : Node
    {
        private readonly ChromeFrame frame; private readonly PointerGate gate; private readonly InputRoutes routes = new(); private readonly bool byBox;
        private (Vector2 At, bool Ctrl)? down; private bool moved;
        public int Selected, Turned, Camera; public bool Hovers, Eats = true; public ViewChoice Views { get; } = new();
        public (int, int, int) State => (Selected, Turned, Camera);
        public Puzzle(ChromeFrame frame, bool byBox) { this.frame = frame; this.byBox = byBox; frame.Choice = Views; gate = new PointerGate(frame, routes, Views); }
        private string? Drawn(Vector2 at) => frame.OnGround(at) ? null : frame.Opening.HasPoint(at) ? ViewChoice.Global : frame.LocalOpening.HasPoint(at) ? ViewChoice.Local : null;

        public override void _Input(InputEvent input)
        {
            if (input is not InputEventMouse) return;
            PointerWord word = gate.See(input, Drawn, false, false); if (byBox && input is InputEventMouse mouse) word = Drawn(mouse.Position) != null || down != null ? PointerWord.Theirs : PointerWord.No;
            bool theirs = word == PointerWord.Theirs;
            switch (input)
            {
                case InputEventMouseButton { ButtonIndex: MouseButton.WheelUp } wheel: if (theirs && Drawn(wheel.Position) != null) Camera++; break;
                case InputEventMouseButton { Pressed: true } press: (down, moved) = (theirs ? (press.Position, press.CtrlPressed) : null, false); break;
                case InputEventMouseButton: if (theirs && down is { } was && !moved) { if (was.Ctrl) Turned++; else Selected++; } down = null; break;
                case InputEventMouseMotion { ButtonMask: not 0 } drag: if (theirs && down is { } from && drag.Position.DistanceTo(from.At) > 3) { moved = true; Camera++; } break;
                case InputEventMouseMotion rest: Hovers = theirs && Drawn(rest.Position) != null; break;
            }
            // The walk asks only whose a point is; the controls must stand as they stood.
            if (Eats && input is InputEventMouseButton or InputEventMouseMotion { ButtonMask: not 0 }) GetViewport().SetInputAsHandled();
        }
    }

    public static async Task Run(Node host, string root, string scratch, string fault)
    {
        string folder = Path.Combine(scratch, Mode); if (Directory.Exists(folder)) Directory.Delete(folder, true);
        SceneTree tree = host.GetTree(); var wrong = new List<string>(); var session = new LiveSession(root, folder); host.AddChild(session); ChromeFrame frame = session.Frame; Viewport port = frame.GetViewport();
        async Task Frames(int count) { for (int i = 0; i < count; i++) await host.ToSignal(tree, SceneTree.SignalName.ProcessFrame); }
        async Task Rest() { await Frames(4); await host.ToSignal(tree.CreateTimer(.3), SceneTreeTimer.SignalName.Timeout); await Frames(2); }
        void Check(bool good, string what) { if (!good && wrong.Count < 60) { wrong.Add(what); GD.Print("LOOKLAB_K0_OVER_WRONG " + what); } }
        // As in the program's own window: the core draws both views below the frame, and Local has lines under its picture.
        frame.OpenGround = frame.LocalDrawn = frame.LocalOpeningShown = true;
        frame.SetMainViews(new Control { Name = "CoreOpening", MouseFilter = Control.MouseFilterEnum.Pass }, new Label { Name = "LocalLines", Text = "what Local says" });
        var puzzle = new Puzzle(frame, fault == BoxFault); host.AddChild(puzzle); tree.Root.Size = new Vector2I(1920, 1080); await Rest();

        void Move(Vector2 at, MouseButtonMask held = 0) => port.PushInput(new InputEventMouseMotion { Position = at, GlobalPosition = at, ButtonMask = held });
        void Button(Vector2 at, bool down, bool ctrl = false, MouseButton button = MouseButton.Left) => port.PushInput(new InputEventMouseButton { ButtonIndex = button, Pressed = down, CtrlPressed = ctrl, Position = at, GlobalPosition = at, ButtonMask = down && button == MouseButton.Left ? MouseButtonMask.Left : 0 });
        (string View, Rect2 At, Control Picture)[] Openings() => new[] { (frame.Global.ViewName, frame.Opening, frame.Global.Slot), (frame.Local.ViewName, frame.LocalOpening, frame.Places == null ? frame.Local.FindChild("LocalOpening", true, false) as Control ?? frame.Local.Slot : frame.Local.Slot) }.Where(one => one.Item2.HasArea()).ToArray();
        // The picture is what the engine has under the pointer where nothing lies over it: the opening, or what the host gave the view to show.
        bool Picture(Control? on, Control picture) => on == null || on == picture || on.IsAncestorOf(picture) || on is { Name: var name } && name == "CoreOpening" || on == frame.Local.Content;
        int walked = 0, scenes = 0, free = 0; var met = new HashSet<string>(); double worst = 0, all = 0; int asked = 0;

        // Every control of the tree that takes the pointer and lies over an opening, and a net of points over the whole opening.
        async Task Look(string scene, bool some = true)
        {
            scenes++; int over = 0; if (Openings().Length == 0) { Check(!some, scene + ": no view is open"); return; }
            foreach ((string view, Rect2 opening, Control picture) in Openings())
            {
                var points = new List<Vector2>();
                for (int x = 0; x < 12; x++) for (int y = 0; y < 8; y++) points.Add(opening.Position + opening.Size * new Vector2((x + .5f) / 12, (y + .5f) / 8));
                foreach (Control one in tree.Root.FindChildren("*", nameof(Control), true, false).OfType<Control>().Where(one => one.IsVisibleInTree() && one.GetMouseFilterWithOverride() != Control.MouseFilterEnum.Ignore && !Picture(one, picture)))
                {
                    Rect2 lies = one.GetGlobalRect().Intersection(opening); for (Node? up = one.GetParent(); up is Control holds; up = up.GetParent()) if (holds.ClipContents && !one.TopLevel) lies = lies.Intersection(holds.GetGlobalRect());
                    if (lies.Size.X < 3 || lies.Size.Y < 3) continue;
                    points.Add(lies.GetCenter()); points.Add(lies.Position + Vector2.One); points.Add(lies.End - new Vector2(2, 2));
                    // One that takes the pointer only in places of its own, as the signs.
                    for (float y = lies.Position.Y + 4, found = 0; found == 0 && y < lies.End.Y; y += 12) for (float x = lies.Position.X + 4; found == 0 && x < lies.End.X; x += 12) if (one._HasPoint(new Vector2(x, y) - one.GlobalPosition)) { points.Add(new Vector2(x, y)); found = 1; }
                }
                foreach (Vector2 raw in points.Distinct())
                {
                    Vector2 at = raw.Floor(); Move(at); Control? on = port.GuiGetHoveredControl(); bool picked = Picture(on, picture) && !frame.OnGround(at); string what = $"{scene}, {view} at {at}: {on?.GetPath().ToString().Split("ChromeFrame/").Last() ?? "nothing"}";
                    ulong from = Time.GetTicksUsec(); frame.Over(at); double took = Time.GetTicksUsec() - from; worst = Math.Max(worst, took); all += took; asked++;
                    Check(puzzle.Hovers == picked, $"{what}: the puzzle {(picked ? "does not hear" : "hears")} the pointer");
                    foreach ((string act, Action run) in new (string, Action)[]
                    {
                        ("a press", () => { Button(at, true); Button(at, false); }),
                        ("Ctrl and a press", () => { Button(at, true, true); Button(at, false, true); }),
                        ("a drag", () => { Button(at, true); for (int i = 1; i < 4; i++) Move(at + new Vector2(6 * i, 4 * i), MouseButtonMask.Left); Button(at + new Vector2(18, 12), false); }),
                        ("the wheel", () => { Button(at, true, false, MouseButton.WheelUp); Button(at, false, false, MouseButton.WheelUp); }),
                    })
                    {
                        var was = puzzle.State; run(); Check(puzzle.State != was == picked, $"{what}: {act} {(picked ? "does nothing in the view" : "reaches the puzzle")}");
                    }
                    if (picked) free++; else if (!frame.OnGround(at)) { over++; walked++; met.Add(on!.GetType().Name + " " + on.Name); }
                }
            }
            Check(!some || over > 0, scene + ": nothing lies over a view"); Move(Vector2.Zero); await Frames(1);
        }

        // ----- what the program puts there -----
        string solve = frame.Workspace; await Look("nothing over the views", false); Check(free > 150, $"the free pictures had {free} points");
        // A style may grow a control from nothing. As long as it has no extent it has no point of an opening, and what is in it has none either: the
        // view behind it has the press.
        Vector2 middle = frame.Opening.GetCenter(); bool OfView() => frame.OwnerAt(middle) is { Over: null, View: not null, On: PressOn.View };
        Check(frame.Opening.HasArea() && OfView(), "the fixture: the middle of the opening is not the view's");
        foreach (string how in new[] { "its scale", "its offset", "its place" })
        {
            Control inner = new Panel { Size = new Vector2(120, 80) }; CanvasItem grows = how == "its place" ? new Node2D { Transform = new Transform2D(Vector2.Right, Vector2.Down, middle - new Vector2(60, 40)) } : new Panel { Size = inner.Size, Position = middle - new Vector2(60, 40) };
            grows.AddChild(inner); frame.OnViews.AddChild(grows); await Frames(2); Check(frame.OwnerAt(middle).Over == inner, $"the fixture: what grows by {how} does not lie over the view");
            if (grows is Node2D place) place.Transform = new Transform2D(Vector2.Zero, Vector2.Zero, middle); else if (how == "its scale") ((Control)grows).Scale = Vector2.Zero; else { var panel = (Control)grows; panel.OffsetTransformEnabled = true; panel.OffsetTransformVisualOnly = false; panel.OffsetTransformScale = Vector2.Zero; }
            await Frames(1); bool behind = false; string failed = ""; try { behind = OfView(); } catch (Exception error) { failed = ": " + error.Message; }
            Check(behind, $"what has no extent by {how} has a point of the opening{failed}"); grows.Free();
        }
        int went = 0; var signs = new EdgeSignsUi(() => frame.Tokens, () => "", (_, _) => went++); frame.OnViews.AddChild(signs);
        Vector2 corner = frame.Opening.Position + new Vector2(30, 30), low = new(frame.Opening.Position.X + 8, frame.Opening.GetCenter().Y);
        EdgeSign Sign(Vector2 at) => new(new[] { new UnseenMark(0, "chosen", "Chosen piece", 0, 0, 1, null) }, new PieceBox(at.X, at.Y, 110, 26)); signs.Show(new[] { ("Global", Sign(low)) });
        var beside = new HBoxContainer { Name = "Beside", MouseFilter = Control.MouseFilterEnum.Ignore, Position = frame.Opening.GetCenter() }; foreach (string word in new[] { "A", "B", "C" }) beside.AddChild(ChromeWidgets.Tool(word, word)); frame.OnViews.AddChild(beside);
        await Frames(2); await Look("a sign and the buttons beside a piece");
        puzzle.Eats = false; var stood = puzzle.State; puzzle.Views.Take(ViewChoice.Local); Move(low + new Vector2(5, 5)); Button(low + new Vector2(5, 5), true); Button(low + new Vector2(5, 5), false); await Frames(2); puzzle.Eats = true;
        Check(went == 1 && puzzle.State == stood && puzzle.Views.Chosen == ViewChoice.Local, $"a press on a sign ran {went} times, and the view that was chosen is {puzzle.Views.Chosen}");

        // A drawer lies over the view, over its signs and over the buttons: they are below it for the eye and for the pointer.
        tree.Root.Size = new Vector2I(1280, 720); await Rest(); frame.Reveal(DockSide.Left, "macros"); await Rest(); if (!frame.DrawerOpen) { frame.Reveal(DockSide.Right, "inspector"); await Rest(); }
        Check(frame.DrawerOpen, "the fixture: a side panel in a drawer");
        if (frame.FindChildren("*Drawer", nameof(Control), true, false).OfType<Control>().FirstOrDefault(box => box.IsVisibleInTree()) is { } drawer)
        {
            Vector2 under = drawer.GetGlobalRect().Intersection(frame.Opening.HasArea() && frame.Opening.Intersects(drawer.GetGlobalRect()) ? frame.Opening : frame.LocalOpening).GetCenter(); signs.Show(new[] { ("Global", Sign(under - new Vector2(40, 10))) }); beside.Position = under + new Vector2(0, 30); await Frames(2);
            foreach (Vector2 at in new[] { under, under + new Vector2(8, 38) }) { Move(at); Check(port.GuiGetHoveredControl() is { } on && (on == drawer || drawer.IsAncestorOf(on)), $"over the drawer the pointer is on {port.GuiGetHoveredControl()?.Name}"); }
            await Look("a drawer"); puzzle.Views.Take(ViewChoice.Global); Button(under, true); Button(under, false); Check(puzzle.Views.Chosen == null, "a press on a drawer leaves the view chosen");
        }
        frame.CloseDrawer(); signs.Show([]); beside.Visible = false; tree.Root.Size = new Vector2I(1920, 1080); await Rest();
        frame.States.Say(Special.Recording, StateBand.Recording(true), () => { }); await Rest(); await Look("the band"); frame.States.Say(Special.Recording, null); await Rest();

        // ----- what a package or a style may put there, which says nothing of itself -----
        var stray = new Panel { Name = "Stray", Position = corner, Size = new Vector2(90, 60) }; frame.OnViews.AddChild(stray); await Look("a panel of a package"); stray.Reparent(frame.Global.Slot, false); stray.Position = new Vector2(200, 80); stray.MouseFilter = Control.MouseFilterEnum.Pass; await Look("a panel in a view's own place");
        stray.Reparent(frame.Overlays); await Look("a panel over the frame");
        // One that stands at the top level, in a part that cuts off what lies outside it.
        var cuts = new ScrollContainer { Name = "Cuts", Size = new Vector2(20, 20) }; frame.AddChild(cuts); frame.MoveChild(cuts, 0); stray.Reparent(cuts); stray.TopLevel = true; stray.Position = frame.Opening.GetCenter(); await Frames(1); await Look("a list at the top level"); cuts.QueueFree(); await Frames(2);

        // ----- the rooms, as they are arranged -----
        foreach (string room in frame.Workspaces.Order.Append("finish-").ToArray()) { frame.SelectWorkspace(room); await Rest(); await Look("plain, " + room, frame.FindChild(ChromeFrame.PairPlaceButton, true, false) is Control { Visible: true }); }
        frame.SelectWorkspace("script"); await Rest(); puzzle.Eats = false; stood = puzzle.State; float wide = frame.Opening.Size.X;
        if (frame.FindChild(ChromeFrame.PairPlaceButton, true, false) is Control move) { Vector2 at = move.GetGlobalRect().GetCenter(); Move(at); Button(at, true); Button(at, false); await Rest(); } else Check(false, "no button brings the views back");
        Check(puzzle.State == stood && frame.Opening.Size.X > wide, $"the press that moves the views is the puzzle's too: {stood} and {puzzle.State}, {wide} and {frame.Opening.Size.X} wide"); puzzle.Eats = true;
        frame.SelectWorkspace(solve); await Rest(); frame.Model.SetFocusMode(true); await Rest(); frame.Say("a line over the views", true); await Frames(3); await Look("focus mode with its notice", false); frame.Model.SetFocusMode(false); await Rest();

        // ----- by the plans of a style, with round views -----
        PlanSet plain = PlanSet.Load(Path.Combine(root, "tools/looklab/data/design/styles/plain/plans.json")), ring = PlanSet.Parse(K0SeatsUi.Dress.RingPlans, plain);
        frame.PlansOf = style => style.Name switch { K0SeatsUi.Dress.Ring => ring, "graphite" => plain, _ => null };
        foreach ((string style, bool round) in new[] { ("graphite", false), (K0SeatsUi.Dress.Ring, true) })
        {
            PartStyles.Put(new K0SeatsUi.Dress(style, frame.Tokens, round)); await Rest(); Check(frame.Places != null, style + " has no places"); if (frame.Places == null) continue;
            foreach (Vector2I size in new Vector2I[] { new(1920, 1080), new(1280, 720) })
                foreach (string room in frame.Workspaces.Order)
                {
                    tree.Root.Size = size; frame.SelectWorkspace(room); await Rest(); await Look($"{style}, {room}, {size.X}", false);
                    foreach (SeatNow seat in frame.Seating.Now.Where(seat => seat.Drawer && seat.Parts.Count > 0).ToArray()) { frame.ShowPart(seat.Parts[0]); await Rest(); await Look($"{style}, {room}, {size.X}, the drawer {seat.Key}", false); }
                    frame.CloseDrawer(); await Frames(3);
                }
            frame.SelectWorkspace(solve); await Rest(); var rim = new Button { Name = "DummyRim" }; frame.RoundView(Parts.Global, rim, 28); await Rest(); await Look(style + ", with a ring round a view", false); frame.RoundView(Parts.Global, null); rim.Free();
        }
        PartStyles.Put(new PlainStyle(frame.Tokens, null)); await Rest();

        foreach (string name in new[] { ChromeFrame.PairPlaceButton, "EdgeSigns", "Stray" }) Check(met.Any(one => one.EndsWith(" " + name, StringComparison.Ordinal)), "the walk never met " + name);
        GD.Print($"LOOKLAB_K0_OVER_MET {string.Join(", ", met.Where(one => !one.Contains('@')).Order().Take(80))}"); GD.Print($"LOOKLAB_K0_OVER_TIME asked={asked} mean={all / Math.Max(1, asked):0} us worst={worst:0} us");
        puzzle.QueueFree(); session.QueueFree(); await Frames(2);
        if (wrong.Count > 0) throw new Exception($"{(fault.Length > 0 ? fault : Mode)}: {wrong.Count} wrong, first: {wrong[0]}");
        GD.Print($"LOOKLAB_K0_OVER_PASS scenes={scenes} over={walked}");
    }
}
