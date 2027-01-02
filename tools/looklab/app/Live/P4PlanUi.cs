using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text.Json.Nodes;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// P4 in the engine: the rail, the map of the orbits with the page of one, and the sheet after a finished orbit, in their places in the window,
// driven by a pointer and by keys against a host that keeps a plan. Nothing stands in the order, is ticked or is taken over but by the solver, and
// no tile moves under a pointer that rests. With a real display and M600_P4_PICTURES, each state is kept as a picture there.
internal static partial class P4PlanUi
{
    public const string Mode = "p4-plan", UntoldFault = "p4-plan-unasked", Pictures = "M600_P4_PICTURES";

    internal sealed class Solve(JsonNode counts) : IRailHost, IHandHost, IPlanPicks
    {
        public readonly JsonNode Counts = counts; public readonly SortedSet<int> Locked = new() { 30 }; public readonly List<string> Sent = new(), Said = new(); public readonly List<PlanTool> Chose = new();
        public SolveRail? Rail; public OrbitPlan? Plan; public SolveOrbit? Page; public HandOver? Hand; public string Mode = "jumble_off", Opening = "o1"; public int Orbit = 33; public bool Roles;
        private readonly JsonObject held = new() { ["order"] = new JsonArray(), ["tomorrow"] = null, ["told"] = null, ["orbits"] = new JsonObject() }; private int version, workspace, protection, state; private long sequence;
        public int[] Order => held["order"]!.AsArray().Select(orbit => (int)orbit!).ToArray();
        private JsonObject Revision => new() { ["session"] = "solve", ["epoch"] = 1, ["identity"] = "full", ["mode"] = Mode, ["head"] = "e" + state, ["state"] = state, ["workspace"] = workspace, ["protection"] = protection, ["digest"] = "d" + state };
        public Unsent Unsent { get; } = new();

        public CommandReceipt Tell(CommandOutcome outcome = CommandOutcome.Committed, string? row = null, string? message = null, bool step = false)
        {
            var receipt = new CommandReceipt(++sequence, "invoke", null, row, null, Array.Empty<Letter>(), outcome, null, message, "solve", true, step ? HistoryChange.Mechanical : HistoryChange.None, step ? HistoryWay.Step : null, 0, new HistoryPlace(null, null, 0, 0, null, null),
                new HistoryPlace(null, null, 0, 0, null, null), null, null, PictureState.Current, 1, false) { Opening = Opening, Moment = SolveMoment.Of(Opening, Revision.ToJsonString()) };
            Rail?.Take(receipt); Plan?.Take(receipt); Page?.Take(receipt); Hand?.Take(receipt); return receipt;
        }
        public void Home(int orbit, int left) { JsonNode row = Counts["facts"]!["orbits"]![orbit]!; int pieces = (int)row["pieces"]!; (row["home"], row["moved"], row["turned"], row["solved"]) = (pieces - left, left, 0, left == 0); }
        public int Left(int orbit) { JsonNode row = Counts["facts"]!["orbits"]![orbit]!; return (int)row["pieces"]! - (int)row["home"]!; }
        public void Finish(int orbit)
        {
            Home(orbit, 0); state++; CommandReceipt receipt = Tell(row: "turn.commit", step: true);
            Rail?.Done(receipt.Moment, orbit); Hand?.Finished(new SolveEvent("e" + state, SolveKind.OrbitFinished, receipt.Moment, state, 1) { Receipt = receipt, Orbit = orbit });
        }
        public void Edit(string edits) { Edit(JsonNode.Parse(edits)!.AsArray()); workspace++; Tell(); }
        private void Edit(JsonArray edits)
        {
            foreach (JsonNode? one in edits)
            {
                string set = (string)one!["set"]!; JsonNode? to = one["to"]?.DeepClone();
                if (one["orbit"] is not { } of) { held[set] = set == "order" ? to ?? new JsonArray() : to; continue; }
                string orbit = ((int)of).ToString(CultureInfo.InvariantCulture); if (held["orbits"]![orbit] is not JsonObject own) held["orbits"]![orbit] = own = new JsonObject(); own[set] = to;
            }
            version++;
        }
        private JsonNode? Of(int orbit, string field) => held["orbits"]![orbit.ToString(CultureInfo.InvariantCulture)]?[field]?.DeepClone();
        private JsonObject Said_(int orbit)
        {
            if (Of(orbit, "tool") is JsonObject tool) { string name = (string?)tool["record"] ?? (string)tool["module"]!; tool["name"] = name.Split('/')[^1].Split('@')[0]; tool["missing"] = tool.ContainsKey("module") ? null : name == "macro/gone"; } else tool = null!;
            return new() { ["orbit"] = orbit, ["note"] = Of(orbit, "note"), ["tool"] = tool, ["buffers"] = Of(orbit, "buffers") };
        }
        private JsonObject Value()
        {
            bool off = Mode != "jumble_off"; var tiles = new JsonArray();
            for (int orbit = 0; orbit < 35; orbit++)
            {
                JsonObject tile = Said_(orbit); (tile["left"], tile["pieces"], tile["lock"], tile["aside"], tile["seconds"]) = (off ? null : Left(orbit), (int)Counts["facts"]!["orbits"]![orbit]!["pieces"]!, Locked.Contains(orbit) ? "whole" : orbit == 4 ? "partial" : "none", (bool?)Of(orbit, "aside") == true, orbit % 5 * 1260);
                tiles.Add(tile);
            }
            int? next = off ? null : Order.Where(orbit => (bool?)Of(orbit, "aside") != true && Left(orbit) != 0).Select(orbit => (int?)orbit).FirstOrDefault();
            return new JsonObject { ["plan"] = new JsonObject { ["record"] = "plan/1", ["version"] = version }, ["order"] = held["order"]!.DeepClone(), ["tiles"] = tiles, ["next"] = next is { } at ? Said_(at) : null, ["tomorrow"] = held["tomorrow"]?.DeepClone(), ["told"] = held["told"]?.DeepClone(), ["seconds_elsewhere"] = 30 };
        }
        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
        {
            JsonNode asked = JsonNode.Parse(request.Json)!; string read = (string)asked["read"]!; JsonObject reading = new() { ["state"] = state, ["workspace"] = workspace };
            JsonNode value = read switch
            {
                "solve.plan" => Value(), "solve.completion" => Counts.DeepClone(),
                "solve.roles" => new JsonObject
                {
                    ["orbit"] = Orbit, ["target"] = Roles ? new JsonObject { ["position"] = 431, ["occupant"] = 431, ["wanted"] = 364, ["wanted_at"] = 364, ["current"] = true } : null,
                    ["buffers"] = new JsonObject { ["a"] = Roles ? new JsonObject { ["position"] = 115, ["occupant"] = 115 } : null, ["b"] = null }, ["certified"] = new JsonArray(2712, 175618, 35778), ["locked"] = new JsonArray(Locked.Select(orbit => (JsonNode)orbit).ToArray()), ["policy"] = "net", ["next"] = new JsonObject { ["orbit"] = 11 },
                },
                _ => new JsonObject { ["positions"] = new JsonArray(new[] { 115, 237, 431, 512, 600 }.Select(at => (JsonNode)new JsonObject { ["position"] = at, ["occupant"] = at == 237 ? 237 : at + 1, ["issue"] = at == 237 ? "turned" : "moved" }).ToArray()), ["left"] = 5, ["next"] = null },
            };
            return request.Read(new JsonObject { ["version"] = 1, ["read"] = read, ["request"] = asked.DeepClone(), ["opening"] = Opening, ["revision"] = Revision, ["reading"] = reading, ["refused"] = null, ["value"] = value }.ToJsonString(), present);
        }
        public string? Prepare() => null;
        public void Say(string row, string why) => Said.Add(why);
        public void Say(string words) => Said.Add(words);
        public SentCall Send(string row, string args, bool confirms)
        {
            Sent.Add(row + " " + args); JsonNode given = JsonNode.Parse(args)!;
            if (row == SolveRail.SwitchRow) (Orbit, Roles) = ((int)given["orbit"]!, false); else if (row == SolveRail.LockRow) Locked.UnionWith(given["orbits"]!.AsArray().Select(orbit => (int)orbit!)); else if (row == SolveRail.UnlockRow) Locked.Remove((int)given["orbit"]!);
            workspace++; protection++; return new SentCall(SentState.Ended) { Receipt = Tell(row: row) };
        }
        public SentCall Send(string row, string args, string expect)
        {
            Sent.Add(row + " " + args); JsonNode given = JsonNode.Parse(args)!; string? tool = null;
            if (row == PlanForm.SetRow) Edit(given["plan"]!.AsArray()); else { Orbit = (int)given["orbit"]!; Roles = false; if ((bool)given["tool"]!) tool = Of(Orbit, "tool")!.ToJsonString(); }
            workspace++; return new SentCall(SentState.Ended) { Receipt = Tell(row: row) with { Tool = tool } };
        }
        public void Chosen(PlanTool tool) => Chose.Add(tool);
        void IHandHost.Lock(int orbit) => Rail!.Lock(orbit, true);
        (PlanTool? Tool, string? Why) IPlanPicks.Chosen() => (PlanTool.Macro("macro/three-cycle", 4), null);
        (PlanBuffers? Pair, string? Why) IPlanPicks.Pair() => (new PlanBuffers(2712, 175618), null);
        IReadOnlyList<PlanTool> IPlanPicks.Own => [PlanTool.Own("words"), PlanTool.Own("blocks")];
        PlanTool? IPlanPicks.Tool(string dragged) => null;
        int? IPlanPicks.Place(string dragged) => null;
    }

    public static async Task Run(Node host, string root, string scratch, string fault)
    {
        string folder = Path.Combine(scratch, Mode); if (Directory.Exists(folder)) Directory.Delete(folder, true);
        SceneTree tree = host.GetTree(); var wrong = new List<string>(); int looked = 0; string? kept = DisplayServer.GetName() == "headless" ? null : System.Environment.GetEnvironmentVariable(Pictures);
        tree.Root.Size = int.TryParse(System.Environment.GetEnvironmentVariable("M600_P4_WIDTH"), out int wide) && wide == 1280 ? new Vector2I(1280, 720) : new Vector2I(1920, 1080);
        var session = new LiveSession(root, folder); host.AddChild(session); ChromeFrame frame = session.Frame; Viewport port = frame.GetViewport(); Safe.Reset(); Vector2I size = tree.Root.Size;
        async Task Frames(int count) { for (int i = 0; i < count; i++) await host.ToSignal(tree, SceneTree.SignalName.ProcessFrame); }
        async Task Rest() { await Frames(4); await host.ToSignal(tree.CreateTimer(.3), SceneTreeTimer.SignalName.Timeout); await Frames(2); }
        void Check(bool good, string what) { looked++; if (!good && wrong.Count < 60) { wrong.Add(what); GD.Print("LOOKLAB_P4_PLAN_WRONG " + what); } }
        int shots = 0;
        async Task Shot(string name)
        {
            shots++; if (string.IsNullOrEmpty(kept)) return;
            await Frames(3); await host.ToSignal(RenderingServer.Singleton, RenderingServer.SignalName.FramePostDraw); using Image image = tree.Root.GetTexture().GetImage();
            Directory.CreateDirectory(kept); image.SavePng(Path.Combine(kept, $"{size.X}-{shots:00}-{name}.png"));
        }

        JsonNode counts = JsonNode.Parse(File.ReadAllText(Path.Combine(root, "renderer/bridge/host/tests/data/solve-readings.json")))!["cases"]!.AsArray().Single(one => (string)one!["name"]! == "completion")!["answer"]!["value"]!.DeepClone();
        var solve = new Solve(counts); SeedTable table = SeedTable.Load(Path.Combine(root, "assets/seed_atlas.json")); SolveRail model = solve.Rail = new SolveRail(table.Atlas, solve); SolveOrbit page = solve.Page = new SolveOrbit(table, solve, (_, _, _) => { });
        OrbitPlan plan = solve.Plan = new OrbitPlan(solve); HandOver hand = solve.Hand = new HandOver(plan, solve); foreach (int orbit in new[] { 0, 1, 7 }) solve.Home(orbit, 0);
        var rail = new OrbitRail(model, () => frame.Tokens); var body = new OrbitPageView(page, () => frame.Tokens, _ => { }); page.Changed += () => { if (body.IsVisibleInTree()) body.Refresh(); };
        var map = new OrbitMapView(model, rail.Cells, plan, solve, body, () => frame.Tokens); map.Opened += page.Open; model.Partly = orbit => plan.Tile(orbit)?.Lock == OrbitLock.Partial; plan.Changed += rail.Refresh; rail.OrderChanged += map.Refresh; rail.Elsewhere = () => map.Asks;
        var sheet = new HandOverView(hand, plan, solve, () => frame.Tokens); rail.Map += () => { frame.ShowPart(Parts.Map); frame.Flush(); map.Take(); }; hand.Comes += () => frame.ShowPart(Parts.Handover); hand.Changed += () => { if (!hand.Open) frame.CloseLying(Parts.Handover); };
        var step = new P5LocksUi.Each(() => { model.Step(true, false); plan.Step(true, false); page.Step(map.IsVisibleInTree(), false); if (fault == UntoldFault && hand.Open && !hand.Ticked("orbit")) hand.Tick("orbit"); hand.Step(false); }); host.AddChild(step);
        frame.Put(rail, "glyph.orbit"); frame.Put(map, "layer.orbit"); frame.Put(sheet, "mark.committed"); frame.SelectWorkspace("solve"); solve.Tell(); await Rest();

        Vector2 pointer = default; void Move(Vector2 at, MouseButtonMask held = 0) { port.PushInput(new InputEventMouseMotion { Position = at, GlobalPosition = at, Relative = at - pointer, ButtonMask = held }); pointer = at; }
        void Button(Vector2 at, bool down) => port.PushInput(new InputEventMouseButton { ButtonIndex = MouseButton.Left, Pressed = down, Position = at, GlobalPosition = at, ButtonMask = down ? MouseButtonMask.Left : 0 });
        async Task Click(Vector2 at) { Move(at); await Frames(1); Button(at, true); Button(at, false); await Frames(4); }
        async Task Press(Key key, string text = "", bool alt = false) { foreach (bool down in new[] { true, false }) port.PushInput(new InputEventKey { Keycode = key, PhysicalKeycode = key, Pressed = down, AltPressed = alt, Unicode = text.Length > 0 ? text[0] : 0 }); await Frames(4); }
        string Keys() => port.GuiGetFocusOwner()?.Name.ToString() ?? "nothing"; MapTiles tiles = (MapTiles)map.FindChild("MapTiles", true, false);
        Vector2 Tile(int orbit) => tiles.GetGlobalTransform() * (tiles.Of(orbit)!.Value.Position + new Vector2(tiles.Of(orbit)!.Value.Size.X * .3f, tiles.Of(orbit)!.Value.Size.Y / 2));
        string Stands(string what) => $"{what}: order {string.Join(",", solve.Order)}, sent {solve.Sent.Count}, the keyboard at {Keys()}, said {solve.Said.LastOrDefault() ?? "nothing"}";

        // The rail stands over the views with its two buttons, and no cell of it is the sample's.
        Check(rail.IsVisibleInTree(), "the rail is not seen"); Check(model.Cells(false).Count(cell => cell.Solved) == 3 && model.Cells(false).Single(cell => cell.Next).Orbit == 11, "the rail has other facts than the host"); await Shot("rail");
        // The pictures are of the parts; the two views keep the picture that they have, which a software driver draws slowly.
        if (!string.IsNullOrEmpty(kept)) foreach (Node view in session.FindChildren("*", nameof(SubViewport), true, false)) (((SubViewport)view).RenderTargetUpdateMode, ((SubViewport)view).Disable3D) = (SubViewport.UpdateMode.Disabled, true);
        var asks = (Button)rail.FindChild("RailMap", true, false); await Click(asks.GetGlobalRect().GetCenter()); await Rest(); Check(map.IsVisibleInTree() && map.On && Keys() == "MapTiles", Stands("the button of the map"));
        Check(map.GetGlobalRect().Size.X >= 224 && port.GetVisibleRect().Encloses(map.GetGlobalRect()), $"the map stands at {map.GetGlobalRect()}"); Check(solve.Order.Length == 0 && solve.Sent.Count == 0, Stands("an order that nobody gave")); await Shot("map-without-an-order");

        // By keys: three places, one moved, one taken out.
        map.Choose(12); await Press(Key.Enter); map.Choose(7); await Press(Key.Enter); map.Choose(20); await Press(Key.Enter); Check(solve.Order.SequenceEqual(new[] { 12, 7, 20 }), Stands("Enter on three tiles"));
        await Press(Key.Left, alt: true); Check(solve.Order.SequenceEqual(new[] { 12, 20, 7 }), Stands("Alt+Left")); await Press(Key.Delete); Check(solve.Order.SequenceEqual(new[] { 12, 7 }), Stands("Delete"));
        // By the pointer: a tile is carried to the first place, and no tile moves for it while it is carried.
        // While a thing is carried the engine asks at the place of the real pointer, which a run without one cannot move: the place is given here.
        void Over(Vector2 at) => tiles._CanDropData(tiles.GetGlobalTransform().AffineInverse() * at, port.GuiGetDragData());
        map.Choose(24); await Frames(3); Vector2 from = Tile(24); Rect2 stood = tiles.Of(12)!.Value, seen = tiles.Scroll.GetGlobalRect(); Move(from); await Frames(1); Button(from, true); var edge = new Vector2(seen.GetCenter().X, seen.Position.Y + 6);
        for (int i = 1; i <= 8; i++) { Move(from.Lerp(edge, i / 8f), MouseButtonMask.Left); await Frames(1); } Check(port.GuiIsDragging(), Stands("a tile is not carried")); ulong began = Time.GetTicksMsec(); while (tiles.Scroll.ScrollVertical > 0 && Time.GetTicksMsec() - began < 6000) { Over(edge); await Frames(1); }
        Check(tiles.Scroll.ScrollVertical == 0, $"the list does not follow a tile that is carried to its edge: {tiles.Scroll.ScrollVertical}"); Vector2 to = Tile(12) - new Vector2(tiles.Of(12)!.Value.Size.X * .25f, 0); Over(to); await Frames(2); Over(to); Check(tiles.Of(12) == stood, "a tile moves while another is carried"); await Shot("map-a-tile-is-carried"); Over(to); tiles._DropData(tiles.GetGlobalTransform().AffineInverse() * to, port.GuiGetDragData()); if (DisplayServer.GetName() != "headless") { Input.WarpMouse(new Vector2(4, 4)); await Frames(2); } Button(new Vector2(4, 4), false); await Frames(4);
        Check(solve.Order.SequenceEqual(new[] { 24, 12, 7 }), Stands("a tile that is let go"));
        solve.Edit("""[{"set":"note","orbit":12,"to":"From the top, then the ring"},{"set":"tool","orbit":12,"to":{"record":"macro/three-cycle","version":4}},{"set":"buffers","orbit":12,"to":[2712,175618]},{"set":"aside","orbit":24,"to":true},{"set":"note","orbit":20,"to":"Waits for a better setup"},{"set":"tomorrow","to":"Finish O12 before O20"}]"""); await Rest(); Move(Vector2.Zero); await Frames(3); await Shot("map");

        // A lock closes at once and is asked about before it opens, where it was pressed.
        map.Take(); map.Choose(12); int sent = solve.Sent.Count; await Press(Key.L); Check(solve.Locked.Contains(12) && model.Question == null, Stands("L closes")); await Press(Key.L); await Frames(3); Check(solve.Locked.Contains(12) && model.Question != null && map.Asks, Stands("L on a closed lock")); await Shot("map-a-lock-is-asked-about");
        await Press(Key.Escape); await Frames(3); Check(solve.Locked.Contains(12) && model.Question == null, Stands("Escape")); await Press(Key.L); await Frames(2); model.Answer(true); await Frames(4); Check(!solve.Locked.Contains(12), Stands("the solver's own answer"));

        // The page of an orbit lies over the tiles and moves none; its fields write, and nothing else does.
        stood = tiles.Of(12)!.Value; await Click(Tile(12)); await Rest(); var opened = (Control)map.FindChild("MapPage", true, false); Check(map.Orbit == 12 && opened.IsVisibleInTree() && tiles.Of(12) == stood, Stands("a press on a tile")); Check(!opened.GetGlobalRect().HasPoint(Tile(12)) || opened.Size.X >= tiles.Scroll.Size.X - 1, "the page covers its own tile"); await Shot("orbit-page");
        map.Take(); await Press(Key.F2); await Frames(3); var note = port.GuiGetFocusOwner() as Control; Check(note is LineEdit or TextEdit, Stands("F2")); await Press(Key.X, "x"); Check(tiles.Chosen == 12 && solve.Order.Contains(12), Stands("a letter in the note")); await Shot("orbit-page-note"); await Press(Key.Escape); await Frames(3);
        map.Take(); await Press(Key.T); await Frames(3); await Shot("orbit-page-tool"); map.Take(); await Press(Key.Escape); await Frames(3); Check(map.Orbit == null && !opened.Visible && map.IsVisibleInTree(), Stands("Escape closes the page alone"));
        solve.Roles = true; solve.Edit("""[{"set":"told","to":true}]"""); await Rest(); map.Take(); map.Choose(20); await Press(Key.W); await Frames(3); Check(solve.Orbit == 33 && model.Question != null, Stands("W asks about what it lets go")); await Shot("map-work-here-is-asked-about"); model.Answer(false); await Frames(3); Check(solve.Orbit == 33, Stands("Stay"));
        await Press(Key.Escape); await Rest(); Check(!map.IsVisibleInTree(), Stands("Escape closes the map"));

        // With Jumble on nothing is counted, and the plan stays.
        solve.Mode = "jumble_on"; solve.Tell(); rail.EmitSignal("focus_entered"); frame.ShowPart(Parts.Map); await Rest(); Check(plan.Order.Count == 3 && plan.Tile(12)!.Left == null, Stands("Jumble")); await Shot("map-with-jumble-on"); frame.CloseDrawer(); solve.Mode = "jumble_off"; solve.Tell(); await Rest();

        // The sheet after a finished orbit: it ticks nothing, takes nothing by itself and leaves the keyboard where it is.
        string had = Keys(); sent = solve.Sent.Count; solve.Finish(33); await Rest(); Check(hand.Open && sheet.IsVisibleInTree() && sheet.On && Keys() == had, Stands("a finished orbit, the keyboard before at " + had)); Check(!hand.Ticked("orbit") && solve.Sent.Count == sent, Stands("a tick that nobody set")); Check(hand.Next?.Orbit == 12, $"the next one is {hand.Next?.Orbit}"); await Shot("sheet");
        sheet.Take(); await Frames(3); await Press(Key.Enter); Check(hand.Open && solve.Sent.Count == sent, Stands("Enter without a tick")); for (int i = 0; i < 3; i++) await Press(Key.Space); Check(hand.Ticked("orbit") && hand.Ticked("tool") && hand.Ticked("buffers"), Stands("Space three times")); await Shot("sheet-ticked");
        var edit = (Button)sheet.FindChild("HandEdit", true, false); await Click(edit.GetGlobalRect().GetCenter()); await Rest(); await Shot("sheet-change"); await Click(edit.GetGlobalRect().GetCenter()); sheet.Take(); await Frames(2);
        solve.Roles = true; solve.Tell(); await Rest(); sheet.Take(); await Frames(2); await Press(Key.Enter); await Frames(3); Check(hand.Question != null && solve.Sent.Count == sent, Stands("roles that go are asked about")); await Shot("sheet-is-asked-about"); hand.Answer(true); await Rest();
        Check(solve.Sent.Count == sent + 1 && solve.Sent[^1].StartsWith(PlanForm.TakeRow, StringComparison.Ordinal) && solve.Orbit == 12 && solve.Chose.Count == 1 && !sheet.IsVisibleInTree(), Stands("taken over"));
        solve.Finish(12); await Rest(); Check(hand.Open && hand.Next == null, Stands("no orbit of the order is left")); await Shot("sheet-nothing-left"); sheet.Take(); await Frames(2); await Press(Key.Escape); await Rest(); Check(!sheet.IsVisibleInTree(), Stands("Escape leaves the sheet"));

        // The room that a solve with a finished orbit opens in.
        frame.SelectWorkspace("finish-"); await Rest(); Check(map.IsVisibleInTree(), Stands("Review has no map")); await Shot("review");

        Check(Safe.Failures == 0, "a part failed: " + Safe.Log.FirstOrDefault());
        step.QueueFree(); session.QueueFree(); await Frames(2);
        if (wrong.Count > 0) throw new Exception($"{(fault.Length > 0 ? fault : Mode)}: {wrong.Count} wrong, first: {wrong[0]}");
        GD.Print($"LOOKLAB_P4_PLAN_PASS looked={looked} states={shots}");
    }
}
