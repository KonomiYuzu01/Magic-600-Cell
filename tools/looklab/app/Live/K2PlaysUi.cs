using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// The bench's page `plays` (S7.12 of docs/progress/1.0/k2-round/S7.md): Look Lab's whole window in one style, and each play of it, once after the other, as the
// program would start it: by its event. What plays is counted as in the program (PlayTimes). A part that plays by itself draws its own play; for each other part
// that a play names a mark stands at the cue's point, which fills as the cue goes, so that a play can be seen before its parts are built.
//   bench.py <folder> run style=graphite plays=1 out=<folder>            at the screen's own pace: plays-graphite.tsv, and play_times.py reads it
//   bench.py <folder> run style=graphite plays=0.1 out=<folder>          a tenth of the speed: plays-graphite-slow.tsv
//   bench.py <folder> run style=graphite plays=1 costs=1                 without the screen's pace: what a picture of each play costs over one at rest
//   bench.py <folder> run style=graphite plays=1 show=1                  for a person: left and right choose, Space plays, S is the tenth of the speed, Escape ends
//   bench.py <folder> check plays=1                                      without a card: every play comes to its end, and then no frame is asked for
internal static partial class K2PlaysUi
{
    private const int Rounds = 5;
    // The acts that start the plays, each with the moments that join it; and every event that starts one move alone.
    private static readonly IReadOnlyList<(string Name, SolveKind[] Kinds)> Acts = new (string, SolveKind[])[]
    {
        ("commit", new[] { SolveKind.Committed, SolveKind.PiecePlaced, SolveKind.BlockJoined }), ("back", new[] { SolveKind.TurnedBack }), ("refused", new[] { SolveKind.Refused }), ("reward-piece", new[] { SolveKind.PiecePlaced }), ("reward-block", new[] { SolveKind.BlockJoined }),
        ("reward-orbit", new[] { SolveKind.OrbitFinished }), ("reward-solve", new[] { SolveKind.Solved }),
    }.Concat(new[] { SolveKind.PreviewShown, SolveKind.LockSet, SolveKind.LockReleased, SolveKind.StripChanged, SolveKind.NextActivated, SolveKind.RouteSwitched, SolveKind.JobDone, SolveKind.ShadowShown, SolveKind.ShadowKept, SolveKind.GoalNamed, SolveKind.BranchOpened, SolveKind.BranchTaken, SolveKind.BranchDropped, SolveKind.LayerTouched }.Select(kind => (kind.ToString(), new[] { kind }))).Append((WindowMoves.Room, Array.Empty<SolveKind>())).ToArray();

    // A style that has no style.json yet is one of its moves and its plays alone, as its file will take them in.
    public static Func<string, string?> Open(string design) => path =>
    {
        string id = path.Split('/')[0], folder = Path.Combine(design, "styles", id); if (path != id + "/style.json" || File.Exists(Path.Combine(folder, "style.json")) || !File.Exists(Path.Combine(folder, "plays.json"))) return Path.Combine(design, "styles", path) is var file && File.Exists(file) ? File.ReadAllText(file) : null;
        string family = id.Split('-')[0]; return $$"""{"format": "magic600-style", "version": 1, "id": "{{id}}", "family": "{{family}}", "scheme": "{{(family == "paper" ? "light" : "dark")}}", "moves": {{File.ReadAllText(Path.Combine(folder, "moves.json"))}}, "plays": {{File.ReadAllText(Path.Combine(folder, "plays.json"))}}}""";
    };

    public static async Task Run(Node host, string root, string scratch, BenchAsks asks, StyleLook look, bool card, Action<bool, string> check)
    {
        SceneTree tree = host.GetTree(); async Task Frames(int count) { for (int i = 0; i < count; i++) await host.ToSignal(tree, SceneTree.SignalName.ProcessFrame); }
        if (card) GD.Print("LOOKLAB_GRAPHICS " + System.Text.Json.JsonSerializer.Serialize(new { driver = RenderingServer.GetCurrentRenderingDriverName(), display = DisplayServer.GetName(), adapter = RenderingServer.GetVideoAdapterName() }));
        Window window = host.GetWindow(); if (card) window.Size = new Vector2I(1920, 1080); else tree.Root.Size = new Vector2I(1920, 1080); string state = Path.Combine(scratch, "k2-plays"); if (Directory.Exists(state)) Directory.Delete(state, true); Directory.CreateDirectory(state);
        var session = new LiveSession(root, state); host.AddChild(session); await Frames(30);
        // Look Lab keeps its view and takes a picture of itself now and then; that is no work of the window.
        // Nor are its puzzle and the marks of its sample, which the solver's window has not: 3 MB of memory for each picture. They come into the window when they like.
        static void Quiet(Node its) { if (its is LookViewport or AnchorLayer) its.ProcessMode = Node.ProcessModeEnum.Disabled; }
        session.SetProcess(false); ChromeFrame frame = session.Frame; Func<TokenSet, MotionTable?, IPartStyle> plain = PartStyles.Plain;
        try
        {
            // The style as the program puts it on, in its own arrangement. The puzzle of Look Lab is not what is measured.
            frame.PlansOf = PlanSet.From(Path.Combine(root, "tools/looklab/data/design"), Safe.Report); frame.ApplyTokens(look.Tokens, true); PartStyles.Put(look); foreach (Node port in session.FindChildren("*", nameof(SubViewport), true, false)) ((SubViewport)port).RenderTargetUpdateMode = SubViewport.UpdateMode.Disabled; await Frames(card ? 60 : 5);
            foreach (Node its in session.FindChildren("*", "", true, false)) Quiet(its); tree.NodeAdded += Quiet; await Frames(2);
            frame.Plays.Allows = _ => true; var marks = new Marks(frame); host.AddChild(marks); string style = PartStyles.Now.Name; string[] named = Acts.SelectMany(act => act.Kinds).SelectMany(kind => PartStyles.Now.Play(Event(kind, 0)).Cues).Select(cue => cue.Part).Distinct().ToArray(), own = frame.PlayingParts.Distinct().ToArray();
            foreach (string part in named.Except(own)) frame.Plays.Attach(part, marks.Of(part));
            ulong revision = 0; void Act(SolveKind[] kinds) { revision++; if (kinds.Length == 0) frame.SelectWorkspace(frame.Workspaces.Order.First(id => Rooms.Of(id) is { } room && room != frame.Room)); foreach (SolveKind kind in kinds) frame.Happened(Event(kind, revision)); }
            if (asks.Show && card) { await Show(); return; }

            double pace = asks.Plays!.Value; frame.PlayPace = card ? pace : 20; int rounds = card && pace == 1 ? Rounds : 1; PlayTimes? times = null; var clock = Stopwatch.StartNew();
            if (card && asks.Costs) DisplayServer.WindowSetVsyncMode(DisplayServer.VSyncMode.Disabled);
            if (!asks.Costs) times = frame.CountPlays(Path.Combine(asks.Out is { } to ? Directory.CreateDirectory(to).FullName : state, $"plays-{style}{(pace == 1 ? "" : "-slow")}.tsv"));
            var costs = new Dictionary<string, (BenchTimes Plays, BenchTimes Still)>(); var still = new List<string>(); int pictures = 0, swept = GC.CollectionCount(0); long taken = 0;
            async Task<double> Picture() { double from = clock.Elapsed.TotalMilliseconds; await Frames(1); return clock.Elapsed.TotalMilliseconds - from; }
            for (int round = 0; round < rounds; round++)
                foreach (var (name, kinds) in Acts)
                {
                    await Frames(card ? 20 : 2); var its = new List<double>(); Act(kinds);
                    // A room is laid out in the next picture, and moves from there on.
                    if (kinds.Length == 0) for (int i = 0; i < 4 && !frame.Plays.Runs; i++) await Frames(1);
                    long from = clock.ElapsedMilliseconds, held = GC.GetTotalAllocatedBytes(); bool first = true; bool stands = kinds.SelectMany(kind => PartStyles.Now.Play(Event(kind, 0)).Cues).All(cue => cue.At + cue.Ms == 0) && (kinds.Length > 0 || PartStyles.Now.Move("room.change").Ms == 0); if (stands && round == 0) still.Add(name); check(stands || frame.Plays.Runs && frame.PlaysAwake, $"{name} plays nothing in {style}");
                    while (frame.Plays.Runs) { double one = await Picture(); if (!first) its.Add(one); first = false; pictures++; if (clock.ElapsedMilliseconds - from > 9000 / Math.Min(1, pace)) check(false, $"{name} does not end in {style}"); } taken += GC.GetTotalAllocatedBytes() - held;
                    // As many pictures at rest right after it, when the machine is as warm and as busy.
                    if (!asks.Costs || its.Count == 0) continue; await Frames(10); var rest = new double[Math.Max(60, its.Count)]; for (int i = 0; i < rest.Length; i++) rest[i] = await Picture(); if (!costs.TryGetValue(name, out var had)) costs[name] = had = (new(), new()); had.Plays.Add(its); had.Still.Add(rest);
                }
            // An idle second: nothing asks for a frame, and nothing that played is drawn again.
            await Frames(2); int drawn = marks.Drawn; check(drawn > 0 || own.Length > 0, "no part draws a play"); for (double until = clock.Elapsed.TotalMilliseconds + 1000; clock.Elapsed.TotalMilliseconds < until;) { await Frames(1); check(!frame.PlaysAwake, "the plays ask for frames at rest"); } check(marks.Drawn == drawn, $"{marks.Drawn - drawn} marks are drawn at rest");
            await Frames(2); string said = $"{style}: {Acts.Count} plays, {pictures} pictures, {GC.CollectionCount(0) - swept} collections, {taken / 1024.0 / Math.Max(1, pictures):0.0} KB of memory a picture in the whole window; without a time of their own: {(still.Count == 0 ? "none" : string.Join(", ", still))}; parts that play by themselves: {(own.Length == 0 ? "none" : string.Join(", ", own))}"; GD.Print("LOOKLAB_K2_BENCH plays of " + said);
            if (asks.Costs && card)
            {
                // One picture is as long as the screen lets it be; over many of them the work tells.
                GD.Print("LOOKLAB_K2_BENCH what a picture takes, in ms, as an average while it plays and right after it:");
                foreach (var (name, (film, rest)) in costs) GD.Print(FormattableString.Invariant($"LOOKLAB_K2_BENCH   {name}: {film.Average:0.000} and {rest.Average:0.000}, so the play {film.Average - rest.Average:+0.000;-0.000}; 99th percentile {film.Late:0.0} and {rest.Late:0.0}; {film.Frames} pictures"));
            }
            if (times != null) GD.Print("LOOKLAB_K2_BENCH times: " + times.Path);
            GD.Print("LOOKLAB_K2_BENCH the window's own moves: " + string.Join(", ", await WindowMovesRun()));
            GD.Print("LOOKLAB_K2_BENCH without movements: " + await MarksRun());

            // Without movements (S7.7): each place that an act names has its edge for a second, and the rail says where its cells are (S7.8).
            async Task<string> MarksRun()
            {
                Control marked = (Control)frame.FindChild("ChangedPlaces", true, false); Func<bool> still = frame.Plays.Still; frame.SelectWorkspace(frame.Workspaces.Order.First(id => Rooms.Of(id) == Room.Solve)); await Frames(3); frame.ShowPart(Parts.Rail); await Frames(3); frame.CutPlays(); Rect2? cell = frame.PlaceRect(Parts.Rail, "cell.n"), third = frame.PlaceRect(Parts.Rail, "cell.3");
                if (frame.FindChildren("*", "", true, false).OfType<OrbitRail>().FirstOrDefault(rail => rail.IsVisibleInTree()) is { } rail) { Rect2 all = rail.GetGlobalRect(); check(cell is { } a && third is { } b && a.Size.X > 0 && a.Size.X < all.Size.X / 8 && all.Grow(1).Encloses(a) && all.Grow(1).Encloses(b), $"the rail does not know its cells: {cell}, {third} in {all}"); }
                try { frame.Plays.Still = () => true; var clockOf = Stopwatch.StartNew(); Act(new[] { SolveKind.Committed, SolveKind.PiecePlaced }); await Frames(2); check(marked.Visible, "nothing is marked without movements, of " + string.Join(", ", PartStyles.Now.Play(Event(SolveKind.Committed, 0)).Cues.Select(cue => $"{cue.Part}.{cue.Point} {(frame.PlaceRect(cue.Part, cue.Point) == null ? "is not there" : "is there")}").Distinct())); while (marked.Visible && clockOf.ElapsedMilliseconds < 5000) await Frames(1); double stood = clockOf.Elapsed.TotalSeconds; check(!marked.Visible && stood is > .95 and < 1.3, $"the marks stand for {stood:0.00} s"); while (frame.Plays.Runs && clockOf.ElapsedMilliseconds < 9000) await Frames(1); await Frames(2); check(!frame.PlaysAwake, "the marks ask for frames"); return FormattableString.Invariant($"the places stand marked for {stood:0.00} s; the rail's cell is at {(cell is { } at ? at.ToString() : "none")}"); }
                finally { frame.Plays.Still = still; }
            }

            // A drawer and a tab in the real frame (S7.9): each moves, stands open before its move has ended, turns round from where it is, and is over with the next press.
            async Task<List<string>> WindowMovesRun()
            {
                var said = new List<string>(); frame.PlayPace = .05; WindowMove? Its(string of) => frame.Plays.Moving.FirstOrDefault(one => one.Name.StartsWith(of, StringComparison.Ordinal));
                async Task<WindowMove?> Comes(string of) { for (int i = 0; i < 4 && Its(of) == null; i++) await Frames(1); return Its(of); }
                void Press() { foreach (bool down in new[] { true, false }) host.GetViewport().PushInput(new InputEventMouseButton { ButtonIndex = MouseButton.Left, Pressed = down, Position = new Vector2(-9, -9), GlobalPosition = new Vector2(-9, -9) }, true); }
                if (PartStyles.Now.Move("dock.open").Ms > 0 && frame.Seating.Now.FirstOrDefault(seat => seat.Drawer && !seat.Open && seat.Parts.Count > 0) is { } drawer)
                {
                    string part = drawer.Parts[0]; frame.ShowPart(part); WindowMove? move = await Comes("seat."); check(move is { Opens: true }, $"the drawer of {part} does not move in {style}"); check(frame.Seating.Shows(part), "a drawer is not open while it moves"); while (Its("seat.") is { Way: < .3 }) await Frames(1); double way = move!.Way; check(way is > 0 and < 1, $"the drawer is at {way}");
                    Press(); frame.CloseDrawer(); await Frames(1); move = Its("seat."); check(move is { Opens: false } && Math.Abs(move.Way - way) < .25, $"the drawer jumps from {way} to {move?.Way} as it is shut"); said.Add(FormattableString.Invariant($"a drawer turned round at {way:0.00}"));
                    frame.ShowPart(part); await Frames(2); Press(); await Frames(1); check(frame.Plays.Moving.Count == 0 && frame.Seating.Shows(part), "a drawer moves on after another press"); frame.CloseDrawer(); await Frames(3); Press(); await Frames(1);
                }
                if (PartStyles.Now.Move("tab.change").Ms > 0 && frame.Seating.Now.FirstOrDefault(seat => seat.Open && !seat.Drawer && seat.Parts.Count > 1 && !Seats.Stays(seat.Key)) is { } tabs)
                {
                    string other = tabs.Parts.First(one => !tabs.Fronts.Contains(one)); frame.ShowPart(other); check(await Comes("tab.") != null, $"the tab of {other} does not move in {style}"); check(frame.Seating.Shows(other), "a tab waits for its move"); Press(); await Frames(1); check(frame.Plays.Moving.Count == 0, "a tab moves on after a press"); said.Add("a tab");
                }
                frame.PlayPace = 1; await Frames(2); check(!frame.PlaysAwake, "the window asks for frames after its moves"); return said.Count == 0 ? new List<string> { "none has a time" } : said;
            }

            async Task Show()
            {
                int at = 0; bool slow = false, ends = false; var held = new HashSet<Key>(); bool Hit(Key key) { bool down = Input.IsKeyPressed(key); return down ? held.Add(key) : held.Remove(key) && false; } marks.Names = true;
                while (!ends) { await Frames(1); if (Hit(Key.Right)) at = (at + 1) % Acts.Count; if (Hit(Key.Left)) at = (at + Acts.Count - 1) % Acts.Count; if (Hit(Key.S)) frame.PlayPace = (slow = !slow) ? .1 : 1; if (Hit(Key.Space)) Act(Acts[at].Kinds); ends = Hit(Key.Escape); marks.Say($"{style}   {Acts[at].Name}   {(slow ? "a tenth of the speed" : "")}"); }
            }
        }
        finally { tree.NodeAdded -= Quiet; if (card && asks.Costs) DisplayServer.WindowSetVsyncMode(DisplayServer.VSyncMode.Enabled); PartStyles.Plain = plain; session.QueueFree(); await Frames(3); }
    }

    private static SolveEvent Event(SolveKind kind, ulong revision) => new($"bench:{revision}:{kind}", kind, null, (long)revision, revision) { Orbit = kind == SolveKind.OrbitFinished ? 12 : null };

    // One mark for each cue of a part that does not play by itself: at its point, or in a row at the lower edge where the part is not on the screen.
    private sealed partial class Marks : Control
    {
        private readonly ChromeFrame frame; private readonly Label line = new() { Position = new Vector2(600, 6) }; private int count;
        public int Drawn; public bool Names;
        public Marks(ChromeFrame frame) { this.frame = frame; MouseFilter = MouseFilterEnum.Ignore; AddChild(line); SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect); }
        public void Say(string words) { if (line.Text != words) line.Text = words; }
        public IPlayed Of(string part) { var mark = new PartMark(this, part, count++); AddChild(mark); return mark; }

        private sealed partial class PartMark : Control, IPlayed
        {
            private readonly Marks all; private readonly string part; private readonly Vector2 row; private IReadOnlyList<PlayedCue> cues = Array.Empty<PlayedCue>();
            public PartMark(Marks all, string part, int at) { this.all = all; this.part = part; row = new Vector2(40 + at * 110, 1040); MouseFilter = MouseFilterEnum.Ignore; }
            public void Plays(IReadOnlyList<PlayedCue> now) { cues = now; QueueRedraw(); }
            public void Moves() => QueueRedraw();
            public void Rests() { cues = Array.Empty<PlayedCue>(); QueueRedraw(); }
            public override void _Draw()
            {
                all.Drawn++; Color ink = ChromeBody.Engine(PartStyles.Now.Ink(Parts.Commit, "accent.line"));
                for (int i = 0; i < cues.Count; i++) { PlayedCue cue = cues[i]; Vector2 from = cue.From is { } at ? new Vector2(at.X, at.Y) : row, on = cue.To is { } to ? from.Lerp(new Vector2(to.X, to.Y), (float)cue.Eased) : from; if (cue.Share is > 0 and < 1) { DrawCircle(on, 10, ink with { A = .25f }); DrawArc(on, 12, -Mathf.Pi / 2, -Mathf.Pi / 2 + Mathf.Tau * (float)cue.Eased, 24, ink, 3); } if (all.Names) DrawString(ThemeDB.FallbackFont, on + new Vector2(18, 4), part + " " + cue.Cue.Move, HorizontalAlignment.Left, -1, 12, ink); }
            }
        }
    }
}
