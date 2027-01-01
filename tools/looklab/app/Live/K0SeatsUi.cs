using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// K0 in the engine: a part keeps its text, its caret, its selection, its undo and its places in a scroll wherever the window puts it, and has
// the keys while a text is written in it; every part stands once; a view's opening is as large as its place; at rest nothing is drawn again.
// It goes through docks, panes, all rooms, the plans of two styles and the look of safe mode.
internal static class K0SeatsUi
{
    public const string Mode = "k0-seats";
    private const string Words = "first line\nsecond line\nthird line";

    // A part with what a solver may have begun in it: a line, a text and a long list.
    private sealed class Dummy : IPartControl
    {
        private readonly VBoxContainer body = new() { CustomMinimumSize = new Vector2(120, 120) };
        public string Words = ""; public bool Something = true;
        public readonly LineEdit Line = new() { CustomMinimumSize = new Vector2(80, 0) };
        public readonly TextEdit Text = new() { CustomMinimumSize = new Vector2(80, 60) };
        public readonly ScrollContainer List = new() { CustomMinimumSize = new Vector2(80, 40), SizeFlagsVertical = Control.SizeFlags.ExpandFill };
        public int Drawn, Told; public bool On;
        public Dummy(string id)
        {
            // One lets its selection go with the keyboard, as every text of the window does; the other keeps it, so that a move alone could lose it.
            Id = id; Text.DeselectOnFocusLossEnabled = id == Parts.Help; body.Name = "Dummy_" + id; body.AddChild(Line); body.AddChild(Text); body.AddChild(List); var rows = new VBoxContainer(); List.AddChild(rows);
            for (int i = 0; i < 80; i++) rows.AddChild(new Label { Text = id + " " + i }); body.Draw += () => Drawn++; List.Draw += () => Drawn++;
        }
        public Control Body => body;
        public string Id { get; }
        public string Title => Words;
        public bool Filled => Something;
        public PartNeed Need => new(null, "");
        public bool MayLeave => false;
        public void Shown(bool on) { On = on; Told++; }
        public event Action? Changed;
        public void Tell() => Changed?.Invoke();
        public void Settle() { }
        public void Leave() { }
        public bool Home() => true;
    }

    // `plain` under another name, whose views are round.
    private sealed class Dress : IPartStyle
    {
        private readonly PlainStyle plain; private readonly bool round;
        // The history as a ring round the pair.
        public const string Ring = "ring", RingPlans = """
            {"format":"magic600-style-plans","version":1,"style":"ring","plans":[{"style":"ring","room":"Solve","jumble":false,"gives":[["lookup","drawer"]],"small":"solve","tree":
            {"col":[[4,{"row":[[80,{"seat":"bar","shape":"line","parts":["bar"]}],[20,{"seat":"tools","shape":"menu","parts":["tools"]}]]}],[2,{"seat":"band","shape":"line","parts":["band"]}],
             [90,{"mount":"disc","row":[[20,{"seat":"lookup","shape":"column","parts":["shelf"]}],
              [55,{"base":{"seat":"under","shape":"rim","parts":["timeline"]},"on":[{"at":"under.centre","z":1,"node":{"row":[[50,{"seat":"views","shape":"one","parts":["global"]}],[50,{"seat":"views","shape":"one","parts":["local"]}]]}}]}],
              [25,{"seat":"aside","shape":"column","parts":["steps","commit","stops","piece","locks"]}]]}],
             [4,{"seat":"keys","shape":"line","parts":["keys"]}]]}}]}
            """;
        public Dress(string name, TokenSet tokens, bool round) { Name = name; plain = new PlainStyle(tokens, null); this.round = round; }
        public string Name { get; }
        public IPartForm Form(string part) => Name == Ring && part == Parts.Timeline ? new Rim() : round && part is Parts.Global or Parts.Local && round ? new Round() : plain.Form(part);
        public Metrics Of(string part) => plain.Of(part);
        public Rgb Ink(string part, string role) => plain.Ink(part, role);
        public Move Move(string name) => plain.Move(name);
        public Play Play(in SolveEvent of) => plain.Play(of);
        private sealed class Rim : IPartForm
        {
            public PartOutline Outline(PartSize size) => new Round().Outline(size);
            public IReadOnlyList<PaneRect> Room(PartSize size) => new[] { new PaneRect(size.Width / 6, size.Height / 6, size.Width * 2 / 3, size.Height * 2 / 3) };
            public PartPoint Point(string name, PartSize size) => new(size.Width / 2f, size.Height / 2f);
        }
        private sealed class Round : IPartForm
        {
            public PartOutline Outline(PartSize size) => new(Enumerable.Range(0, 48).Select(i => new PartPoint(size.Width / 2f * (1 + MathF.Cos(i * MathF.Tau / 48)), size.Height / 2f * (1 + MathF.Sin(i * MathF.Tau / 48)))).ToArray());
            public IReadOnlyList<PaneRect> Room(PartSize size) => new[] { new PaneRect(0, 0, size.Width, size.Height) };
            public PartPoint Point(string name, PartSize size) => new(size.Width / 2f, size.Height / 2f);
        }
    }

    private sealed class Layer : IDrawnLayer
    {
        public Control Body { get; } = new() { Name = "DummyLayer" };
        public int Drawn; public Places? Last;
        public Layer() => Body.Draw += () => Drawn++;
        public bool Plays { get; private set; }
        public event Action? Changed;
        public void Run(bool on) { Plays = on; Changed?.Invoke(); }
        public void Laid(Places places) => Last = places;
        public void Happened(in SolveEvent of, Play play) { }
    }

    public static async Task Run(Node host, string root, string scratch, string fault)
    {
        string folder = Path.Combine(scratch, Mode); if (Directory.Exists(folder)) Directory.Delete(folder, true);
        SceneTree tree = host.GetTree(); var wrong = new List<string>();
        var session = new LiveSession(root, folder); host.AddChild(session); ChromeFrame frame = session.Frame; Viewport port = frame.GetViewport();
        async Task Frames(int count) { for (int i = 0; i < count; i++) await host.ToSignal(tree, SceneTree.SignalName.ProcessFrame); }
        void Check(bool good, string what) { if (!good) { wrong.Add(what); GD.Print("LOOKLAB_K0_SEATS_WRONG " + what); } }
        var given = new List<string>(); frame.KeyCommand += binding => given.Add(binding.ToString()!);
        async Task Type(Key key, char letter) { foreach (bool down in new[] { true, false }) port.PushInput(new InputEventKey { Keycode = key, PhysicalKeycode = key, Unicode = down ? letter : 0, Pressed = down }); await Frames(1); }
        tree.Root.Size = new Vector2I(1920, 1080); await Frames(4);

        // A part that has a pane of today, and one that is new to the window: it stands in the dock of its seat.
        Dummy help = new(Parts.Help), steps = new(Parts.Steps); frame.Put(help); frame.Put(steps); bool twice = false; try { frame.Put(new Dummy(Parts.Help)); } catch (ArgumentException) { twice = true; }
        Check(twice, "the window takes Help a second time"); frame.Model.Bring("reference"); frame.Reveal(DockSide.Right, Parts.Steps); await Frames(4);
        Check(help.Body.IsVisibleInTree() && steps.Body.IsVisibleInTree() && help.On && steps.On, "a part that was put stands nowhere");

        int rebuilds = 0;
        void Begin(Dummy part)
        {
            part.Line.Text = "half a name"; part.Line.CaretColumn = 4; part.Text.Text = Words; part.List.ScrollVertical = 700;
            Mark(part);
        }
        void Mark(Dummy part) { part.Text.GrabFocus(); part.Text.SetCaretLine(1); part.Text.SetCaretColumn(3); part.Text.Select(1, 0, 1, 6); }
        // What was begun is there: the line and its caret, the text, its caret and its selection, the place in the list, and the keyboard.
        void Whole(Dummy part, string where, bool keys)
        {
            Check(part.Line.Text == "half a name" && part.Line.CaretColumn == 4, $"{where}: {part.Id}'s line is \"{part.Line.Text}\" with the caret at {part.Line.CaretColumn}");
            Check(part.Text.Text == Words && part.Text.GetCaretLine() == 1 && (part.Text.GetSelectedText() == "second" || !keys && part.Text.DeselectOnFocusLossEnabled), $"{where}: {part.Id}'s text or its selection is another one: \"{part.Text.GetSelectedText()}\"");
            if (part.Body.IsVisibleInTree()) Check(part.List.ScrollVertical == 700, $"{where}: {part.Id}'s list is at {part.List.ScrollVertical}");
            if (keys) Check(port.GuiGetFocusOwner() == part.Text, $"{where}: {part.Id} lost the keyboard to {port.GuiGetFocusOwner()?.Name.ToString() ?? "nothing"}");
        }
        async Task Again() { frame.Invalidate(); frame.Flush(); rebuilds++; if (fault == "k0-seats-lost") port.GuiReleaseFocus(); await Frames(2); }
        async Task<double> Strays() { await Frames(3); double was = Performance.GetMonitor(Performance.Monitor.ObjectOrphanNodeCount); for (int i = 0; i < 10; i++) await Again(); return Performance.GetMonitor(Performance.Monitor.ObjectOrphanNodeCount) - was; }
        // A key that is typed is the text's: nothing turns the puzzle.
        async Task Keys(Dummy part, string where)
        {
            given.Clear(); await Type(Key.J, 'j'); await Type(Key.Key5, '5'); Check(given.Count == 0, $"{where}: a key typed in {part.Id} ran {string.Join(", ", given)}");
            Check(part.Text.Text == Words.Replace("second", "j5"), $"{where}: a key typed in {part.Id} did not reach it: \"{part.Text.Text.Replace("\n", "|")}\"");
            for (int i = 0; i < 3 && part.Text.Text != Words; i++) part.Text.Undo(); Check(part.Text.Text == Words, $"{where}: {part.Id}'s own undo is gone"); Mark(part);
        }
        // Everything stands once, and what a view draws in has the size of its place.
        void Once(string where)
        {
            foreach (Dummy part in new[] { help, steps }) Check(frame.FindChildren(part.Body.Name, "", true, false).Count == (frame.IsAncestorOf(part.Body) ? 1 : 0), $"{where}: {part.Id} stands twice");
            if (frame.Places is not { } places) return;
            string[] parts = frame.Seating.Now.SelectMany(seat => seat.Parts).ToArray(); Check(parts.Distinct().Count() == parts.Length && frame.Seating.Has(Parts.Help) && frame.Seating.Has(Parts.Steps), where + ": a part stands twice or nowhere");
            Check(places.Faults().Count == 0, where + ": " + string.Join("; ", places.Faults()));
            foreach ((ViewFrame view, string id) in new[] { (frame.Global, Parts.Global), (frame.Local, Parts.Local) })
            {
                PaneRect at = places.Of(id)!.At; Rect2 has = view.Slot.GetGlobalRect();
                Check(view.IsVisibleInTree() && has == new Rect2(at.X, at.Y, at.Width, at.Height), $"{where}: {id} has {has} and its place is {at}");
            }
            foreach (SeatNow seat in frame.Seating.Now.Where(seat => seat.Open && seat.Front != null)) if (frame.FindChild("Seat_" + seat.Key.Replace('.', '_'), true, false) is not Control box || !box.IsVisibleInTree()) Check(false, $"{where}: the seat {seat.Key} is not on the screen");
        }

        // ----- as the solver arranged it -----
        foreach (Dummy part in new[] { help, steps })
        {
            Begin(part); await Frames(2); Whole(part, "at first", true);
            for (int i = 0; i < 50; i++) await Again();
            Whole(part, "after 50 rebuilds", true); await Keys(part, "after 50 rebuilds");
        }
        Begin(help); Begin(steps); string first = frame.Workspace;
        foreach (string id in frame.Workspaces.Order.Append(first).ToArray()) { frame.SelectWorkspace(id); await Frames(3); Whole(help, id, false); Whole(steps, id, false); Once(id); }
        frame.Model.Bring("reference"); frame.Reveal(DockSide.Right, Parts.Steps); await Frames(4); Whole(help, "back in the first room", false); Whole(steps, "back in the first room", false);
        string arranged = frame.Model.Arranged();

        // ----- by the plans of a style -----
        var plans = new Dictionary<string, PlanSet>(StringComparer.Ordinal); PlanSet plain = PlanSet.Load(Path.Combine(root, "tools/looklab/data/design/styles/plain/plans.json"));
        using (JsonDocument file = JsonDocument.Parse(File.ReadAllText(Path.Combine(root, "docs/progress/1.0/k2-style-parts.json"))))
            foreach (string style in new[] { "graphite", "paper" }) plans[style] = PlanSet.Read(style, file.RootElement, plain);
        plans[Dress.Ring] = PlanSet.Parse(Dress.RingPlans, plain); Dummy longs = new(Parts.Day), longer = new(Parts.Finish); frame.Put(longs); frame.Put(longer);
        Layer below = new(), above = new(); frame.PlansOf = style => plans.GetValueOrDefault(style.Name); frame.LayersOf = _ => new StyleLayers(below, above);
        int stood = 0, folded = 0, tabbed = 0; string[] rooms = frame.Workspaces.Order.Append(first).ToArray();
        // F7: every part on the screen that can have the keyboard gets it once, and the walk ends in the views; Shift+F7 goes the same way back.
        async Task Steps(string where)
        {
            string At() => port.GuiGetFocusOwner() is not { } owner ? "" : owner.GetPath().ToString(); frame.Choose(ViewChoice.Global); port.GuiReleaseFocus(); await Frames(2);
            var on = new List<string>(); for (int i = 0; i < 40; i++) { Check(frame.Press(SeatSteps.On), where + ": F7 is nobody's"); await Frames(3); if (At().Length == 0) break; on.Add(At()); }
            Check(on.Count > 0 && on.Distinct().Count() == on.Count && At().Length == 0, $"{where}: F7 goes to {string.Join(", ", on)}");
            var back = new List<string>(); for (int i = 0; i < 40; i++) { frame.Press(SeatSteps.Back); await Frames(3); if (At().Length == 0) break; back.Add(At()); }
            Check(back.AsEnumerable().Reverse().SequenceEqual(on), $"{where}: Shift+F7 goes back to {string.Join(", ", back)} and F7 went to {string.Join(", ", on)}");
        }
        async Task Rest() { await Frames(4); await host.ToSignal(tree.CreateTimer(.4), SceneTreeTimer.SignalName.Timeout); await Frames(2); }
        async Task To(string room) { tree.Root.Size = new Vector2I(1920, 1080); frame.SelectWorkspace(room); await Rest(); }
        // A window that gets smaller while a text is written in a seat: the text stays in sight and has the keys, and nothing of the puzzle hears them.
        async Task Written(string style)
        {
            foreach (string room in rooms) foreach (Dummy part in new[] { help, steps })
            {
                await To(room); frame.ShowPart(part.Id); await Frames(3); if (frame.Seating.Of(part.Id) is not { Drawer: false }) continue;
                Mark(part); await Frames(2); tree.Root.Size = new Vector2I(720, 460); await Rest(); string where = $"{style}, {room}, folded"; if (frame.Seating.Of(part.Id) is { Drawer: true }) folded++;
                Check(part.Body.IsVisibleInTree(), $"{where}: {part.Id} goes out of sight while it is written in"); if (!part.Body.IsVisibleInTree()) continue;
                Whole(part, where, true); await Keys(part, where);
            }
            await To(first);
        }
        // Two parts of one seat, each longer than it: each is where it was read to, behind the other's tab and in another seat.
        async Task Tabs(string style)
        {
            var read = new[] { (Part: longs, At: 300), (Part: longer, At: 90) };
            foreach (var (part, _) in read) part.Body.CustomMinimumSize = new Vector2(120, 2400);
            foreach (var (part, at) in read) { frame.ShowPart(part.Id); await Frames(4); ((ScrollContainer)part.Body.GetParent()).ScrollVertical = at; await Frames(2); }
            if (frame.Seating.Of(longs.Id)!.Key == frame.Seating.Of(longer.Id)!.Key) tabbed++;
            foreach (string room in rooms)
            {
                frame.SelectWorkspace(room); await Frames(3);
                foreach (var (part, at) in read.Append(read[0])) { frame.ShowPart(part.Id); await Frames(4); int now = ((ScrollContainer)part.Body.GetParent()).ScrollVertical; Check(now == at, $"{style}, {room}: {part.Id} was read to {at} and is at {now}"); }
            }
            foreach (var (part, _) in read) part.Body.CustomMinimumSize = new Vector2(120, 120);
            frame.CloseDrawer(); await To(first);
        }
        foreach (string style in plans.Keys)
        {
            // The ring stands over the picture of the core, as the program's own window does.
            if (style == Dress.Ring) { PartStyles.Put(new PlainStyle(frame.Tokens, null)); frame.OpenGround = true; frame.Put(new Dummy(Parts.Timeline)); await Frames(3); }
            Mark(help); bool round = style != "graphite"; PartStyles.Put(new Dress(style, frame.Tokens, round)); await Frames(4); Check(frame.Places != null, style + " has no places"); if (frame.Places == null) break;
            Whole(help, "into " + style, false); Whole(steps, "into " + style, false);
            foreach (Vector2I size in new Vector2I[] { new(1920, 1080), new(1280, 720), new(960, 600) })
            {
                tree.Root.Size = size; await Frames(4); await host.ToSignal(tree.CreateTimer(.4), SceneTreeTimer.SignalName.Timeout); await Frames(2);
                // Nothing with a ground of its own lies over a view, also where the view stands in the hole of a ring.
                foreach (Place view in frame.Places!.Views)
                    foreach (PanelContainer ground in frame.FindChildren("Ground", nameof(PanelContainer), true, false).OfType<PanelContainer>().Where(ground => ground.IsVisibleInTree() && ground.GetParent() is SeatBox && frame.OpenGround && ground.ThemeTypeVariation != "FrameOpen"))
                        Check(!ground.GetGlobalRect().Intersects(new Rect2(view.At.X, view.At.Y, view.At.Width, view.At.Height)), $"{style}: {ground.GetParent().Name} lies over a view");
                if (style == Dress.Ring && size.X == 1920) Check(frame.Places.Of(Parts.Timeline) is { } rim && frame.Places.Views.All(view => rim.At.Overlaps(view.At) && view.Seat.Kind == SeatKind.OnPoint), "the pair stands in no ring: " + string.Join("; ", frame.Places.All.Select(place => place.Seat.Id + " " + place.Seat.Kind + " " + string.Join(",", place.Parts) + " " + place.At)));
                // The corner of a round view is the ground's, and the middle the view's.
                Rect2 pane = frame.Global.Slot.GetGlobalRect(); Check(frame.OnGround(pane.Position + new Vector2(2, 2)) == round && !frame.OnGround(pane.GetCenter()), style + ": the ground beside a view");
                foreach (string room in frame.Workspaces.Order.Append(first).ToArray())
                {
                    string where = $"{style}, {room}, {size.X} by {size.Y}"; frame.SelectWorkspace(room); await Frames(3); Once(where); Whole(help, where, false); Whole(steps, where, false); stood++;
                    foreach (Dummy part in new[] { help, steps })
                    {
                        frame.ShowPart(part.Id); await Frames(3); Check(part.Body.IsVisibleInTree() && part.On, $"{where}: {part.Id} does not come"); if (!part.Body.IsVisibleInTree()) continue;
                        Once(where); Mark(part); for (int i = 0; i < 5; i++) await Again();
                        Whole(part, where, true); if (room == first) await Keys(part, where);
                    }
                    frame.CloseDrawer(); await Frames(2); Once(where + ", the drawer shut");
                }
            }
            await Written(style); await Tabs(style); await Steps(style);
            // The layers lie on the ground alone; the upper one crosses a view while it plays.
            LayerPlace low = (LayerPlace)below.Body.GetParent(), high = (LayerPlace)above.Body.GetParent(); PaneRect[] open = frame.Places!.Views.Select(view => view.At).ToArray();
            Check(low.Shows is { Count: > 0 } free && (round || !free.Any(piece => open.Any(piece.Overlaps))) && ReferenceEquals(below.Last, frame.Places), style + ": the lower layer lies over a view");
            above.Run(true); below.Run(true); Check(high.Shows == null && low.Shows != null, style + ": who crosses a view while it plays"); above.Run(false); below.Run(false); Check(high.Shows != null, style + ": the upper layer stays over the views");
        }

        Check(folded > 0 && tabbed > 0, $"the walk saw {folded} folded seats and {tabbed} seats with two tabs");

        // ----- a pane that draws with the core -----
        // It has its place beside the pair, or beside a room's work. In a drawer the frame gives it no opening, and nothing is seen through it.
        const string Past = "history.view"; bool draws = false; var hole = new Control { Name = "DummyHole", CustomMinimumSize = new Vector2(60, 60), SizeFlagsVertical = Control.SizeFlags.ExpandFill };
        frame.AddPane(Past, "Past", hole, null, () => new[] { hole.GetGlobalRect() }, () => draws); Rect2 Box(PaneRect at) => new(at.X, at.Y, at.Width, at.Height);
        foreach (string room in rooms)
        {
            await To(room); Check(frame.Places!.Of(Parts.Further) == null, room + ": a place for a view that is not there");
            draws = true; frame.Model.Bring(Past); await Rest(); Place? beside = frame.Places!.Of(Parts.Further);
            Check(beside != null && hole.IsVisibleInTree() && frame.OpensThere(Past) && Box(beside.At).Encloses(hole.GetGlobalRect()), $"{room}: the further view has {hole.GetGlobalRect()} in {beside?.At}"); Once(room + ", a further view");
            Check(!((LayerPlace)below.Body.GetParent()).Shows!.Any(piece => Box(piece).Intersects(hole.GetGlobalRect())), room + ": the lower layer lies over the further view");
            draws = false; await Rest(); frame.ShowPart(Past); await Frames(3); SeatBox? drawer = null; for (Node? at = hole; at != null && drawer == null; at = at.GetParent()) drawer = at as SeatBox;
            Check(frame.Places!.Of(Parts.Further) == null && !frame.OpensThere(Past) && drawer?.GetNode<PanelContainer>("Ground").ThemeTypeVariation != "FrameOpen", room + ": what lies behind a drawer is seen in it"); frame.CloseDrawer(); await Frames(2);
        }
        frame.RemovePane(Past); hole.QueueFree(); await To(first);

        // A part's own words, and one that has nothing to show.
        bool Named(string words) => frame.FindChildren("SeatTool_*", "", true, false).Concat(frame.FindChildren("SeatTab_*", "", true, false)).OfType<Button>().Any(tab => tab.TooltipText == words);
        steps.Words = "Steps of ring 3"; steps.Tell(); await Frames(3); Check(Named(steps.Words), "a part's own words are nowhere"); steps.Something = false; steps.Tell(); await Frames(3); Check(frame.Seating.Of(Parts.Steps) is { Drawer: true }, "a part that has nothing keeps its place");
        steps.Something = true; steps.Words = ""; steps.Tell(); await Frames(3);

        // At rest nothing is worked out or drawn again.
        await Frames(10); help.Drawn = steps.Drawn = below.Drawn = above.Drawn = 0; int made = frame.Forms.Count; await host.ToSignal(tree.CreateTimer(2), SceneTreeTimer.SignalName.Timeout);
        Check(help.Drawn + steps.Drawn + below.Drawn + above.Drawn == 0 && frame.Forms.Count == made, $"at rest: parts drawn {help.Drawn + steps.Drawn}, layers {below.Drawn + above.Drawn}, forms made {frame.Forms.Count - made}");
        for (int i = 0; i < 20; i++) await Again(); Check(frame.Forms.Count == made, "a rebuild makes the forms again");
        double planned = await Strays();

        // The switch that shows everything adds nothing: off again the window is as it was.
        string Seats() => string.Join(";", frame.Seating.Now.Select(seat => seat.Key + ":" + string.Join(",", seat.Parts) + ":" + seat.Place.At));
        string whole = Seats(); var needs = new Needs(); needs.Put(Parts.Shelf, new PartNeed(SolveKind.Committed, "a turn")); frame.Needs = needs; await Frames(3); string less = Seats();
        Check(!frame.Seating.Has(Parts.Shelf) && frame.Seating.Has(Parts.Steps) && less != whole, "a part that waits is there"); needs.ShowAll(true); await Frames(3); Check(frame.Seating.Has(Parts.Shelf), "Show all leaves one out"); needs.ShowAll(false); await Frames(3); Check(Seats() == less, "Show all changed the window"); Once("the pace");
        // What reaches a part that waits brings it, and its line is said; and so is a part that this window does not have.
        const string Line = "The macros come with your first turn"; needs.Put(Parts.Shelf, new PartNeed(SolveKind.Committed, Line)); needs.ShowAll(false); await Frames(3); frame.ShowPart(Parts.Shelf); await Frames(3);
        Check(frame.Seating.Shows(Parts.Shelf) && frame.Message == Line, $"a part that waited is reached in silence: \"{frame.Message}\""); frame.CloseDrawer(); frame.ShowPart(Parts.Stencil); Check(frame.Message?.Contains("Macro in hand") == true, "a part that is not there is asked for in silence");
        frame.Needs = null; await Frames(3); Check(Seats() == whole, "without a pace the window is another one");

        // Safe mode is `plain`, with everything where the solver had it.
        tree.Root.Size = new Vector2I(1920, 1080); await Frames(4); frame.SafeLook = true; await Frames(4);
        Check(PartStyles.Now is PlainStyle && PartStyles.Chosen is Dress, "safe mode keeps the look of the style");
        Check(frame.Places == null && below.Body.GetParent() == null && above.Body.GetParent() == null && frame.FindChild("Seats", true, false) == null, "safe mode keeps a style's seats or a layer"); Check(frame.Model.Arranged() == arranged, "a style changed what the solver arranged");
        frame.Model.Bring("reference"); frame.Reveal(DockSide.Right, Parts.Steps); await Frames(4); Whole(help, "safe mode", false); Whole(steps, "safe mode", false); Once("safe mode"); Mark(help); for (int i = 0; i < 5; i++) await Again(); Whole(help, "safe mode", true); await Keys(help, "safe mode");
        frame.SafeLook = false; await Frames(4); Check(frame.Places != null, "the style does not come back"); Once("after safe mode");
        PartStyles.Put(new PlainStyle(frame.Tokens, null)); await Frames(4); Check(frame.Places == null && frame.Model.Arranged() == arranged, "plain is not what it was");
        // The commit strip leaves some controls behind whenever the window is made anew; the seats add none to them.
        double arrangedStrays = await Strays(); Check(planned <= arrangedStrays, $"ten rebuilds of a plan leave {planned} controls that stand nowhere, and of the arranged window {arrangedStrays}");
        // The name that is typed for a layout is not lost with the bar, which is made anew.
        frame.Keeps = new LayoutKeeps(); frame.SelectWorkspace(first); frame.MarkBaseline(); frame.Model.ToggleDock(DockSide.Bottom, "console"); await Frames(4);
        if (frame.FindChild(ChromeFrame.SaveAsButton, true, false) is Button save) save.EmitSignal(BaseButton.SignalName.Pressed); else Check(false, "no layout can be named");
        await Frames(4); foreach (Key key in new[] { Key.A, Key.B, Key.D }) await Type(key, char.ToLowerInvariant((char)key)); await Type(Key.Left, '\0');
        await Again(); await Again(); given.Clear(); await Type(Key.C, 'c'); string? typed = (frame.FindChild(ChromeFrame.SaveNameField, true, false) as LineEdit)?.Text; Check(typed == "abcd" && given.Count == 0, $"the name of a layout is \"{typed}\" after two rebuilds");
        await Steps("plain");
        // Another style and back: nothing of the window that was is left behind, besides what each layout leaves.
        double Loose() => Performance.GetMonitor(Performance.Monitor.ObjectOrphanNodeCount);
        async Task Change() { PartStyles.Put(new Dress("paper", frame.Tokens, false)); await Frames(3); PartStyles.Put(new PlainStyle(frame.Tokens, null)); await Frames(3); }
        await Change(); double before = Loose(), one = arrangedStrays / 10; for (int i = 0; i < 8; i++) await Change();
        Check(Loose() - before <= 16 * one, $"eight changes of the style and back leave {Loose() - before} controls that stand nowhere, and one layout {one}");

        // ----- a part that a package brings in the place of the frame's own -----
        var own = new Dictionary<string, string> { [Parts.Bar] = "TopBar", [Parts.Keys] = "KeyRow", [Parts.Commit] = "CommitBar", [Parts.Rail] = "OrbitRail", [Parts.Tools] = "SeatTools" };
        Check(frame.FindChild("TopBar", true, false) != null, "the frame has no bar of its own"); Dummy[] news = own.Keys.Select(part => new Dummy(part)).ToArray();
        foreach (Dummy part in news) { part.Line.CustomMinimumSize = part.Text.CustomMinimumSize = part.List.CustomMinimumSize = new Vector2(20, 10); part.Body.CustomMinimumSize = new Vector2(30, 20); frame.Put(part); }
        async Task Instead(string where, bool planned)
        {
            await Frames(4); Check(planned == (frame.Places != null), where + ": the plans");
            foreach (Dummy part in news)
            {
                if (planned) { frame.ShowPart(part.Id); await Frames(3); Check(frame.Seating.Now.SelectMany(seat => seat.Parts).Count(stands => stands == part.Id) == 1, $"{where}: {part.Id} is seated twice or never"); }
                Check(part.Body.IsVisibleInTree() && part.On, $"{where}: {part.Id} that was brought does not stand"); Check(frame.FindChild(own[part.Id], true, false) == null, $"{where}: the frame's own {own[part.Id]} stands beside it");
            }
            if (planned) { Check(frame.Seating.Has(Parts.Global) && frame.Seating.Has(Parts.Local) && frame.Global.IsVisibleInTree() && frame.Local.IsVisibleInTree(), where + ": a view is seated nowhere"); frame.CloseDrawer(); }
        }
        await Instead("plain", false); foreach (string style in new[] { "graphite", "paper" }) { PartStyles.Put(new Dress(style, frame.Tokens, false)); await Instead(style, true); }
        PartStyles.Put(new PlainStyle(frame.Tokens, null)); await Instead("plain again", false);
        bool refused = false; try { frame.Put(new Dummy(Parts.Global)); } catch (ArgumentException) { refused = true; } Check(refused, "somebody brings the frame's own view");
        if (wrong.Count > 0) throw new Exception((fault.Length > 0 ? fault : Mode) + $": {wrong.Count} are wrong; the first: {wrong[0]}");
        GD.Print($"LOOKLAB_K0_SEATS_PASS rooms={stood} rebuilds={rebuilds}");
    }
}
