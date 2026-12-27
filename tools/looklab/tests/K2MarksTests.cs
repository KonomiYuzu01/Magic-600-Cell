using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.Linq;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// K2: a solver's own tool draws on the puzzle itself (OwnView.cs, PuzzleMarks.cs, ShellAdapters.Marks.cs, ShellOwnView.cs).
// Each of the seven "must never happen" rules has its own test here. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2MarksTests() => new Action[]
    {
        K2MarksNeverShowStaleOrOtherSolve,
        K2MarksPointToExactPlaceInBothViewsAndSilentOnJumble,
        K2MarksDistinctFormTokensAndUnderProgramMarks,
        K2MarksChangeNothingElse,
        K2MarksNeverWaitsTruncatesOrRebuildsUnchangedFrame,
        K2MarksRefuseNonSolverAuthor,
        K2MarksExistingThreeLayoutsUnchanged,
        K2MarksSplitLocalMarksOnlyDrawnHalf,
        K2MarksResizedGlobalTracksDrawnRect,
        K2MarksEveryFactOfAViewCounts,
        K2MarksStillStepsNeverPlaceOrAllocate,
        K2MarksHoverLabelAsksMarkFrontFirstNotCore,
        K2MarksRecolourThenHideOrStaleClearsReadoutLine,
        K2MarksWaitForAdoptedPictureOfDrawingState,
    }.Select(run => (run.Method.Name, run));

    private const string K2MarksModelPath = "tools/looklab/app/Chrome/Model/PuzzleMarks.cs";
    private const string K2MarksAdapterPath = "renderer/shell/project/ShellAdapters.Marks.cs";
    private const string K2MarksViewsPath = "renderer/shell/project/ShellAdapters.Views.cs";
    private const string K2MarksPanelPath = "renderer/shell/project/D02/ShellOwnView.cs";

    private static SolveMoment K2MarksMoment(string opening = "o1", string session = "s1", int state = 1, string mode = "jumble_off", int protection = 0)
    {
        var rev = new JsonObject
        {
            ["session"] = session, ["epoch"] = 1, ["identity"] = "full", ["mode"] = mode,
            ["head"] = "e" + state, ["state"] = state, ["workspace"] = 0, ["protection"] = protection, ["digest"] = "d" + state,
        };
        return SolveMoment.Of(opening, rev.ToJsonString())!;
    }

    private static CommandReceipt K2MarksReceipt(SolveMoment moment, string? row = "twist.apply", ulong revision = 10) =>
        new K2MacHost().Receipt(CommandOutcome.Committed, null) with { Row = row, Moment = moment, EngineRevision = revision };

    private static string K2MarksDrawing(IEnumerable<(int Row, int Piece, string Mark, int? Place, string? Status, string? Label)> marks,
        IEnumerable<(int From, int To)>? edges = null, string author = "own", string module = "mytool", int state = 1, string? digest = null)
    {
        var list = marks.ToArray();
        var edgeArr = (edges ?? Array.Empty<(int, int)>()).ToArray();
        static string S(string? s) => s == null ? "null" : $"\"{s}\"";
        var markJson = string.Join(",", list.Select(m =>
            "{\"row\":" + m.Row + ",\"piece\":" + m.Piece + ",\"mark\":\"" + m.Mark + "\",\"place\":" + (m.Place?.ToString(CultureInfo.InvariantCulture) ?? "null") + ",\"status\":" + S(m.Status) + ",\"label\":" + S(m.Label) + "}"));
        var cellJson = string.Join(",", list.Select(m =>
            "[" + m.Row + "," + S(m.Status) + ",[" + S(m.Label) + ",\"" + m.Mark + "\",\"" + m.Piece + "\"]]"));
        var edgeJson = string.Join(",", edgeArr.Select(e => $"[{e.From},{e.To}]"));
        return "{\"version\":1,\"module\":\"" + module + "\",\"entry\":\"draw\",\"author\":\"" + author + "\",\"layout\":\"puzzle\",\"state\":" + state + ",\"digest\":\"" + (digest ?? "d" + state) + "\",\"sheet\":[1200,800],\"cell\":null,\"rows\":" + list.Length
            + ",\"marks\":[" + markJson + "],\"edges\":[" + edgeJson + "],\"columns\":[\"label\",\"mark\",\"piece\"],\"cells\":[" + cellJson
            + "],\"unplaced_rows\":[],\"unplaced_edges\":[],\"coverage\":null,\"legend\":{\"value\":\"\",\"cuts\":[],\"ink\":[],\"size\":\"\",\"radii\":[]}}";
    }

    private static OwnView K2MarksView(string answer, int generation = 1, string? stale = null)
    {
        var view = new OwnView();
        view.Resize(600, 400);
        view.Read(K2V1State(generation, stale, row: "tool.mytool.draw"), _ => answer);
        return view;
    }

    // Must never happen 1: a mark stands on the puzzle for another state, solve, program text or choice than the present one.
    private static void K2MarksNeverShowStaleOrOtherSolve()
    {
        string answer = K2MarksDrawing(new (int, int, string, int?, string?, string?)[] { (0, 42, "piece", 105, "admissible", "p42"), (1, 42, "end", 42, "admissible", "goal") }, new[] { (0, 1) });
        var view = K2MarksView(answer, 1);
        var marks = new PuzzleMarks();
        var m1 = K2MarksMoment(state: 1);
        marks.Take(K2MarksReceipt(m1));
        marks.Sync(view, m1, adopted: 10);
        marks.Project(1, 2, (pane, pos) => (pos + pane, pos * 2), -1, null, null);
        Check(marks.Active && marks.Marks.Count == 4, "valid drawing should draw on both panes");

        // Stale from state, program text, or choice: clears puzzle marks immediately while panel still reports stale.
        foreach (string reason in new[] { "the state changed after the run started", "the document changed after the run started", "the choice changed after the run started" })
        {
            var fresh = K2MarksView(answer, 1);
            var pm = new PuzzleMarks();
            pm.Take(K2MarksReceipt(m1));
            pm.Sync(fresh, m1, 10);
            pm.Project(1, 1, (_, pos) => (pos, pos), -1, null, null);
            Check(pm.Active && pm.Marks.Count == 2, "active before " + reason);
            fresh.Read(K2V1State(1, reason, row: "tool.mytool.draw"), _ => answer);
            pm.Sync(fresh, m1, 10);
            pm.Project(1, 1, (_, pos) => (pos, pos), -1, null, null);
            Equal((pm.Active, pm.Marks.Count, pm.Edges.Count, pm.Line), (false, 0, 0, null), "stale marks remained for: " + reason);
            Check(K2V1Said(fresh, "stale").Contains(reason, StringComparison.Ordinal), "panel did not say earlier state for: " + reason);
        }

        // New state receipt arrives before OwnView updates: clears immediately before next frame.
        var m2 = K2MarksMoment(state: 2);
        marks.Take(K2MarksReceipt(m2));
        Equal((marks.Active, marks.Marks.Count, marks.Line), (false, 0, null), "marks stayed after state receipt");

        // Adopted revision advances without receipt: clears immediately.
        var pm2 = new PuzzleMarks();
        pm2.Take(K2MarksReceipt(m1, revision: 10));
        var v2 = K2MarksView(answer, 2);
        pm2.Sync(v2, m1, 10);
        pm2.Project(1, 1, (_, pos) => (pos, pos), -1, null, null);
        Check(pm2.Active, "active at adopted 10");
        pm2.Sync(v2, m1, 11);
        pm2.Project(1, 1, (_, pos) => (pos, pos), -1, null, null);
        Equal((pm2.Active, pm2.Marks.Count), (false, 0), "marks stayed after adopted revision advanced");

        // Another solve opens or closes: clears immediately.
        var pm3 = new PuzzleMarks();
        pm3.Take(K2MarksReceipt(m1, revision: 10));
        var freshView = K2MarksView(answer, 3);
        pm3.Sync(freshView, m1, 10);
        pm3.Project(1, 1, (_, pos) => (pos, pos), -1, null, null);
        Check(pm3.Active, "active before solve switch");
        pm3.Take(K2MarksReceipt(K2MarksMoment(opening: "o2", session: "s2", state: 1), null, revision: 12));
        Equal((pm3.Active, pm3.Marks.Count, pm3.Line), (false, 0, null), "marks crossed into another solve");
    }

    // Must never happen 2: a mark points at another piece or place than the row names, also after turns, in both views, and with Jumble on.
    private static void K2MarksPointToExactPlaceInBothViewsAndSilentOnJumble()
    {
        // Piece 42 stands at position 105 after a turn; place/stop/end stand at their own positions.
        var rows = new (int, int, string, int?, string?, string?)[]
        {
            (0, 42, "piece", 105, "admissible", "p42"),
            (1, 42, "place", 42, "admissible", "home"),
            (2, 115, "stop", 115, "admissible", "stop A"),
            (3, 237, "end", 237, "admissible", "goal"),
            (4, 300, "stop", 300, "admissible", "hidden 1"),
            (5, 301, "stop", 301, "admissible", "hidden 2"),
        };
        string answer = K2MarksDrawing(rows, new[] { (0, 2), (2, 3), (3, 4) }, module: "mytool", state: 3);
        var view = K2MarksView(answer, 1);
        var marks = new PuzzleMarks();
        var m = K2MarksMoment(state: 3);
        marks.Take(K2MarksReceipt(m, revision: 20));
        marks.Sync(view, m, 20);

        // Pane 0 (Global) sees 105, 42, 115, 237; Pane 1 (Local) sees 105 and 237; 300 and 301 are out of sight in both.
        (double X, double Y)? Spot(int pane, int pos) => (pane, pos) switch
        {
            (0, 105) => (10, 20), (0, 42) => (30, 40), (0, 115) => (50, 60), (0, 237) => (70, 80),
            (1, 105) => (210, 220), (1, 237) => (270, 280),
            _ => null,
        };
        marks.Project(7, 2, Spot, chosen: 2, hoveredPlace: null, hoveredPiece: null);
        Check(marks.Active, "marks should be active");
        Equal(marks.OutOfSight, 2, "two marks out of sight");
        Equal(marks.Line, "mytool: 6 marks, 2 not in view", "tool readout line");
        // Verify row 0 ("piece" 42) is drawn at position 105's coords in BOTH panes, NOT position 42's!
        var row0 = marks.Marks.Where(one => one.Row == 0).ToArray();
        Equal(row0.Length, 2, "piece mark drawn in both Global and Local");
        Sequence(row0.Select(one => (one.X, one.Y, one.Kind)), new[] { (10.0, 20.0, "piece"), (210.0, 220.0, "piece") }, "piece mark points at wrong place");
        // Row 1 ("place" 42) stands at position 42's coords (30, 40).
        var row1 = marks.Marks.Single(one => one.Row == 1);
        Equal((row1.X, row1.Y, row1.Kind), (30.0, 40.0, "place"), "place mark points at wrong place");
        // Chosen row 2 is stressed, and its edges (0->2, 2->3) are stressed.
        Check(marks.Marks.Single(one => one.Row == 2).Stressed, "chosen row not stressed");
        Check(marks.Edges.Count == 2 && marks.Edges.All(e => e.Stressed), "edges incident to chosen row not stressed");
        // <= 12 marks: all labels shown beside marks.
        Check(marks.Marks.All(one => one.ShowLabel), "labels should show when <= 12 marks");

        // > 12 marks: labels shown ONLY on hover.
        var many = Enumerable.Range(0, 15).Select(i => (i, i + 10, i == 0 ? "piece" : "stop", (int?)(i + 100), (string?)"admissible", (string?)$"m{i}")).ToArray();
        var manyView = K2MarksView(K2MarksDrawing(many, state: 3), 2);
        marks.Sync(manyView, m, 20);
        marks.Project(8, 1, (_, pos) => (pos, pos), chosen: -1, hoveredPlace: 103, hoveredPiece: null);
        Equal(marks.Marks.Where(one => one.ShowLabel).Select(one => one.Row).ToArray().Length, 1, "only hovered mark shows label above 12");
        Equal(marks.Marks.Single(one => one.ShowLabel).Row, 3, "wrong hovered label shown");

        // Hide button hides marks and clears line.
        marks.ToggleHidden();
        marks.Sync(manyView, m, 20);
        marks.Project(8, 1, (_, pos) => (pos, pos), chosen: -1, hoveredPlace: null, hoveredPiece: null);
        Equal((marks.Active, marks.Marks.Count, marks.Line), (false, 0, null), "hidden marks still drawn");
        marks.ToggleHidden();

        // With Jumble on: nothing is drawn and no error is shown.
        var jumble = K2MarksMoment(state: 1, mode: "jumble_on");
        marks.Take(K2MarksReceipt(jumble));
        marks.Sync(view, jumble, 21);
        marks.Project(9, 2, Spot, -1, null, null);
        Equal((marks.Active, marks.Marks.Count, marks.Edges.Count, marks.Line), (false, 0, 0, null), "drawn with Jumble on");
    }

    // Must never happen 3: a mark looks like protection, conflict, Target, buffer or Wanted, or hides one.
    private static void K2MarksDistinctFormTokensAndUnderProgramMarks()
    {
        string adapter = Repo(K2MarksAdapterPath);
        // Placed at Overlays index 0 beneath Target, buffers, Wanted and found place, and ignores pointer.
        K2P4InOrder(adapter, "overlay z-order", "Overlays.AddChild(", "Overlays.MoveChild(");
        Check(adapter.Contains("MoveChild(layer, 0)", StringComparison.Ordinal) || adapter.Contains("MoveChild(marks, 0)", StringComparison.Ordinal), "not placed at overlay index 0");
        Check(adapter.Contains("MouseFilterEnum.Ignore", StringComparison.Ordinal), "takes pointer input from puzzle");
        // Distinct forms: ring (DrawArc), brackets (DrawPolyline), small diamond (DrawPolyline), double ring (two DrawArcs), dashed line + arrow.
        Check(adapter.Contains("DrawArc(", StringComparison.Ordinal) && adapter.Contains("DrawPolyline(", StringComparison.Ordinal) && adapter.Contains("DrawDashedLine(", StringComparison.Ordinal), "missing required distinct forms");
        // Must not draw closed square frames (Target/buffer) or filled dots (Wanted).
        Check(!Regex.IsMatch(adapter, @"\bDrawCircle\("), "uses Wanted's filled dot form");
        // Must not use protection, conflict, Target, buffer, Wanted, found-place or severity tokens.
        foreach (string forbidden in new[] { "state.protected", "state.invalid", "anchor.target", "anchor.buffer_a", "anchor.buffer_b", "anchor.wanted", "strip.link", "severity." })
            Check(!adapter.Contains('"' + forbidden + '"', StringComparison.Ordinal), "uses forbidden program mark token: " + forbidden);
        // Must use window tokens.
        Check(adapter.Contains("window.background", StringComparison.Ordinal) && adapter.Contains("script.frame", StringComparison.Ordinal) && adapter.Contains("accent.strong", StringComparison.Ordinal), "does not use window tokens");
    }

    // Must never happen 4: a drawing changes the puzzle, a role, a lock, the draft or the selection, stages a preview or starts a run.
    private static void K2MarksChangeNothingElse()
    {
        string sources = Repo(K2MarksModelPath) + "\n" + Repo(K2MarksAdapterPath);
        Check(!Regex.IsMatch(sources, @"\.Send(On)?\(|Invoke\w*\(|ShellPick\.(Choose|Clear|Click|GripClick)|target\.current|buffer\.assign|protection\.|orbit\.switch|operation\.preview|ShellAdapters\.(Find|Draft|Macros|Rail|Record)\b|OwnViewInput"),
            "marks modify puzzle, role, lock, draft, selection, preview or start a run");
        // Hide button in panel only toggles marks locally and never calls Send or Run.
        string panel = Repo(K2MarksPanelPath);
        Check(panel.Contains("OwnViewMarks", StringComparison.Ordinal), "panel missing hide marks button");
    }

    // Must never happen 5: a frame waits for a program, layout or places; >64 marks drawn in part; or list rebuilt when unchanged.
    private static void K2MarksNeverWaitsTruncatesOrRebuildsUnchangedFrame()
    {
        // > 64 marks or > 64 edges refused in OwnDrawing.Parse (never silently truncated).
        var rows65 = Enumerable.Range(0, 65).Select(i => (i, i, "stop", (int?)i, (string?)"admissible", (string?)$"s{i}"));
        Refuse(() => OwnDrawing.Parse(1, K2MarksDrawing(rows65)), "64");
        var rows64 = Enumerable.Range(0, 64).Select(i => (i, i, "stop", (int?)i, (string?)"admissible", (string?)$"s{i}")).ToArray();
        var edges65 = Enumerable.Range(0, 65).Select(i => (i % 64, (i + 1) % 64));
        Refuse(() => OwnDrawing.Parse(1, K2MarksDrawing(rows64, edges65)), "64");

        // 64 marks and 64 edges: unchanged frame rebuilds NO list.
        var edges64 = Enumerable.Range(0, 64).Select(i => (i, (i + 1) % 64)).ToArray();
        var view = K2MarksView(K2MarksDrawing(rows64, edges64), 1);
        var marks = new PuzzleMarks();
        var m = K2MarksMoment();
        marks.Take(K2MarksReceipt(m, revision: 1));
        marks.Sync(view, m, 1);
        (double X, double Y)? Spot(int pane, int pos) => (pos * 10.0 + pane * 700, pos * 5.0);
        Check(marks.Project(42, 2, Spot, -1, null, null), "first frame should build");
        Equal((marks.Marks.Count, marks.Edges.Count), (128, 128), "64 marks and 64 edges in both views");
        int builds = marks.BuildCount;
        var marksRef = marks.Marks;
        var edgesRef = marks.Edges;
        for (int f = 0; f < 5; f++)
        {
            Check(!marks.Project(42, 2, Spot, -1, null, null), "unchanged frame rebuilt lists");
            Equal(marks.BuildCount, builds, "BuildCount increased on unchanged frame");
            Check(ReferenceEquals(marks.Marks, marksRef) && ReferenceEquals(marks.Edges, edgesRef), "lists reallocated on unchanged frame");
        }

        // Measure frame time for 64 marks and 64 edges projected in both views (Global + Local).
        double[] times = Enumerable.Range(0, 220).Select(i =>
        {
            long t0 = Stopwatch.GetTimestamp();
            marks.Project(100 + i, 2, Spot, i % 64, i % 64, null);
            return Stopwatch.GetElapsedTime(t0).TotalMilliseconds;
        }).Skip(20).Order().ToArray();
        Console.WriteLine(string.Create(CultureInfo.InvariantCulture,
            $"K2Marks 64 marks and 64 edges in both views on CPU: median {times[100]:0.000} ms, 99th percentile {times[197]:0.000} ms."));
        Check(times[100] < 10.0, $"projecting 64 marks took too long: {times[100]:0.000} ms");

        // No blocking waits in model or adapter.
        string sources = Repo(K2MarksModelPath) + "\n" + Repo(K2MarksAdapterPath);
        Check(!Regex.IsMatch(sources, @"\b(Thread\.Sleep|Task\.Wait|GetAwaiter|\.Wait\()"), "frame blocks waiting");
    }

    // Must never happen 6: a drawing of a program that is not the solver's own (imported, unknown) appears on the puzzle.
    private static void K2MarksRefuseNonSolverAuthor()
    {
        var row = new (int, int, string, int?, string?, string?)[] { (0, 7, "piece", 7, "admissible", "p7") };
        var m = K2MarksMoment();
        foreach (string bad in new[] { "imported", "unknown", "built_in", "" })
        {
            var view = K2MarksView(K2MarksDrawing(row, author: bad), 1);
            var marks = new PuzzleMarks();
            marks.Take(K2MarksReceipt(m));
            marks.Sync(view, m, 1);
            marks.Project(1, 1, (_, pos) => (pos, pos), -1, null, null);
            Equal((marks.Active, marks.Marks.Count, marks.Line), (false, 0, null), "untrusted author appeared on puzzle: " + bad);
        }
        foreach (string ok in new[] { "own", "forked_built_in" })
        {
            var view = K2MarksView(K2MarksDrawing(row, author: ok), 2);
            var marks = new PuzzleMarks();
            marks.Take(K2MarksReceipt(m, revision: 1));
            marks.Sync(view, m, 1);
            marks.Project(1, 1, (_, pos) => (pos, pos), -1, null, null);
            Check(marks.Active && marks.Marks.Count == 1, "solver author refused: " + ok);
        }
    }

    // Must never happen 7: the three layouts of today answer another byte than before / behave differently.
    private static void K2MarksExistingThreeLayoutsUnchanged()
    {
        var m = K2MarksMoment();
        foreach (string layout in new[] { "xy", "caps", "table" })
        {
            string answer = layout == "table"
                ? K2V1Answer(Array.Empty<string>(), "table", cells: "[0,\"admissible\",[\"a\",\"1\"]]")
                : K2V1Answer(new[] { K2V1Mark(0, .5, .5) }, layout);
            var view = K2V1View(answer);
            Equal(view.Drawing!.Table, layout == "table", "Table changed for " + layout);
            var marks = new PuzzleMarks();
            marks.Take(K2MarksReceipt(m));
            marks.Sync(view, m, 1);
            marks.Project(1, 2, (_, pos) => (pos, pos), -1, null, null);
            Equal((marks.Active, marks.Marks.Count, marks.Line), (false, 0, null), layout + " layout drew on puzzle");
        }
    }

    // Repair 1: split Local marks only the half whose slice layer draws the slot; both marks and strip ask one function.
    private static void K2MarksSplitLocalMarksOnlyDrawnHalf()
    {
        var inside = new byte[200];
        inside[42] = 1; // position 42 is in the inside layer; position 99 is in the outside layer.
        Check(!PuzzleMarks.PaneDrawsSlot("Local", split: true, 42, inside), "inside piece marked in Local outside half");
        Check(PuzzleMarks.PaneDrawsSlot("Local inside", split: true, 42, inside), "inside piece missing from Local inside half");
        Check(PuzzleMarks.PaneDrawsSlot("Local", split: true, 99, inside), "outside piece missing from Local outside half");
        Check(!PuzzleMarks.PaneDrawsSlot("Local inside", split: true, 99, inside), "outside piece marked in Local inside half");
        Check(PuzzleMarks.PaneDrawsSlot("Local", split: false, 42, inside) && PuzzleMarks.PaneDrawsSlot("Local", split: false, 99, inside), "unsplit Local draws both");
        Check(PuzzleMarks.PaneDrawsSlot("Global", split: true, 42, inside) && PuzzleMarks.PaneDrawsSlot("Global", split: true, 99, inside), "Global draws both");
        // Blocked cap (inside == null): outside draws all, inside draws none (styled.hlsl:42).
        Check(PuzzleMarks.PaneDrawsSlot("Local", split: true, 42, null) && !PuzzleMarks.PaneDrawsSlot("Local inside", split: true, 42, null), "null inside layer wrong");
        // The marks, the strip's squares and the ring of what was found ask the same function, at the adopted state.
        Check(Repo(K2MarksAdapterPath).Contains("PaneDrawsSlot(", StringComparison.Ordinal), "the marks do not ask which half draws a place");
        foreach (var other in new[] { "Strip", "Find" })
            Check(Repo($"renderer/shell/project/ShellAdapters.{other}.cs").Contains("PaneDraws(pane, position, adopted)", StringComparison.Ordinal), other + " does not ask which half draws a place");
        // A press sends the coming state's layer while the earlier picture still stands: each picture keeps its own layer.
        var turned = new byte[200]; turned[99] = 1;
        var sent = new SentLayers();
        sent.Took(6, inside); sent.Took(7, turned);
        Check(PuzzleMarks.PaneDrawsSlot("Local inside", true, 42, sent.At(6)) && !PuzzleMarks.PaneDrawsSlot("Local inside", true, 99, sent.At(6)), "the picture of 6 took the layer of 7");
        Check(PuzzleMarks.PaneDrawsSlot("Local inside", true, 99, sent.At(7)) && !PuzzleMarks.PaneDrawsSlot("Local inside", true, 42, sent.At(7)), "the picture of 7 kept the layer of 6");
        int version = sent.Version;
        sent.Took(7, null);
        Check(sent.At(7) is null && ReferenceEquals(sent.At(6), inside) && sent.Version != version, "a layer that was sent again did not replace the first");
        for (ulong r = 8; r < 30; r++) sent.Took(r, turned);
        Check(sent.At(6) is null && ReferenceEquals(sent.At(29), turned), "the layers are kept without a bound");
        sent.Clear();
        Check(sent.At(29) is null, "a layer outlived its solve");
        string turnSrc = Repo("renderer/shell/project/D02/ShellTurn.cs");
        Equal(turnSrc.Split("HostLibrary.StyleSlice").Length, turnSrc.Split("Took(library.SetPieceStyle(host, ").Length, "a layer is sent without a note of it");
    }

    // Repair 2: Local hidden, Global resized -> GripPanes hands out the drawn rectangle (_area), not the ahead opening.
    private static void K2MarksResizedGlobalTracksDrawnRect()
    {
        var drawnArea = new PaneRect(10, 20, 600, 400);
        var aheadOpening = new PaneRect(10, 20, 900, 500);
        // With Local hidden (_layout == null, _paned.Global == null), drawn rect stays drawnArea while resizing.
        PaneRect got = PuzzleMarks.DrawnGlobalRect(null, null, drawnArea, aheadOpening);
        Equal(got, drawnArea, "global pane ran ahead of drawn surface");
        // A press at a sticker whose normalized centre is (0.5, 0.5) lands at drawnArea's centre (310, 220), not aheadOpening's (460, 270).
        (double X, double Y) hitAt = (got.X + 0.5 * got.Width, got.Y + 0.5 * got.Height);
        Equal(hitAt, (310.0, 220.0), "press during resize steps missed the drawn place");
        // When a pane layout stands, layoutGlobal (offset by area) is used.
        PaneRect withLayout = PuzzleMarks.DrawnGlobalRect(new PaneRect(0, 0, 400, 400), null, drawnArea, aheadOpening);
        Equal(withLayout, new PaneRect(10, 20, 400, 400), "layout pane not offset by area");
        // Source check on Shell.cs GripPanes: uses DrawnGlobalRect / _area rather than opening when _layout is null.
        string gripBody = K2P4Body(Repo("renderer/shell/project/Shell.cs"), "private IEnumerable<D02.ShellGrip.GripPane> GripPanes(");
        Check(gripBody.Contains("DrawnGlobalRect(", StringComparison.Ordinal) || gripBody.Contains("new Rect2(_area.Position, _area.Size)", StringComparison.Ordinal),
            "GripPanes still uses chrome opening when _layout is null");
    }

    // The number of the views is taken from the views themselves: each of their facts makes another one.
    private static void K2MarksEveryFactOfAViewCounts()
    {
        static int Key(params (string Name, CoreView View)[] panes)
        {
            var seen = new HashCode();
            foreach (var (name, view) in panes) PuzzleMarks.Count(ref seen, name, view);
            return seen.ToHashCode();
        }
        var pole = new double[] { 1, 0, 0, 0 };
        CoreView global = CoreView.Default(1.5), raw = CoreView.Default(1) with { FocusPole = pole, FocusCos = .25, RawSign = 1 };
        int now = Key(("Global", global), ("Local", raw));
        Equal(Key(("Global", CoreView.Default(1.5)), ("Local", raw with { FocusPole = pole.ToArray() })), now, "the same views give another number");
        Check(Key(("Global", global), ("Local", raw with { FocusCos = .5 })) != now, "the raw view's clip was forgotten");
        Check(Key(("Global", global)) != now, "a hidden Local was forgotten");
        Check(Key(("Global", global), ("Local antipode", raw)) != now, "the pane's name was forgotten");
        Check(Key(("Global", global), ("Local", raw with { RawSign = -1 })) != now, "the raw chart's side was forgotten");
        Check(Key(("Global", global with { Zoom = 2 }), ("Local", raw)) != now, "the zoom was forgotten");
        Check(Key(("Global", global), ("Local", raw with { FocusPole = new double[] { 0, 1, 0, 0 } })) != now, "another pole was forgotten");
        string body = K2P4Body(Repo("renderer/shell/project/Shell.Piece.cs"), "PiecePanes(CorePlaces places)");
        Check(body.Contains("GripPanes(places)", StringComparison.Ordinal) && body.Contains("PuzzleMarks.Count(ref seen, name, view)", StringComparison.Ordinal)
            && body.Split("return").Length == 2, "the views are kept from an earlier step");
    }

    // The placing is asked for once: 100 still steps build nothing and allocate nothing beside the reading of the views.
    private static void K2MarksStillStepsNeverPlaceOrAllocate()
    {
        var rows64 = Enumerable.Range(0, 64).Select(i => (i, i, "stop", (int?)i, (string?)"admissible", (string?)$"s{i}")).ToArray();
        var edges64 = Enumerable.Range(0, 64).Select(i => (i, (i + 1) % 64)).ToArray();
        var view = K2MarksView(K2MarksDrawing(rows64, edges64, state: 1), 1);
        var marks = new PuzzleMarks();
        var m = K2MarksMoment(state: 1);
        marks.Take(K2MarksReceipt(m, revision: 10));
        marks.Sync(view, m, 10);
        int panesCalls = 0;
        Func<int> getPanes = () => { panesCalls++; return 2; };
        Func<int, int> countOf = static count => count;
        Func<int, int, int, (double X, double Y)?> spotOf = static (_, pane, pos) => (pos * 10.0 + pane * 700, pos * 5.0);

        Check(marks.Step(42L, -1, 0, 0, 1, getPanes, countOf, spotOf), "first step should build");
        Equal(panesCalls, 1, "first step should ask Panes once");
        int builds = marks.BuildCount;
        long beforeBytes = GC.GetAllocatedBytesForCurrentThread();
        for (int s = 0; s < 100; s++)
            Check(!marks.Step(42L, -1, 0, 0, 1, getPanes, countOf, spotOf), "still step rebuilt");
        long allocated = GC.GetAllocatedBytesForCurrentThread() - beforeBytes;
        Equal(panesCalls, 1, "Panes called again during 100 still steps");
        Equal(marks.BuildCount, builds, "BuildCount grew during 100 still steps");
        Equal(allocated, 0L, "still steps allocated bytes");
    }

    // Repair 4: >12 marks hover asks the mark directly (nearest within a few pixels, front first), even for dimmed/covered pieces.
    private static void K2MarksHoverLabelAsksMarkFrontFirstNotCore()
    {
        var many = Enumerable.Range(0, 15).Select(i => (i, i + 10, "stop", (int?)(i + 100), (string?)"admissible", (string?)$"m{i}")).ToArray();
        var view = K2MarksView(K2MarksDrawing(many, state: 1), 1);
        var marks = new PuzzleMarks();
        var m = K2MarksMoment(state: 1);
        marks.Take(K2MarksReceipt(m, revision: 10));
        marks.Sync(view, m, 10);
        // Marks 2 and 9 coincide at (200, 200) (covered piece); mark 5 is at (206, 200); others far away.
        static int GetPanes() => 1;
        static int CountOf(int c) => c;
        static (double X, double Y)? SpotOf(int _, int pane, int pos) => pos switch
        {
            102 => (200.0, 200.0), 109 => (200.0, 200.0), 105 => (206.0, 200.0), _ => (pos * 30.0, 500.0),
        };
        marks.Step(1L, -1, 0, 0, 1, GetPanes, CountOf, SpotOf);
        Check(Enumerable.Range(0, marks.Marks.Count).All(i => !marks.LabelShown(i)), "labels shown without hover above 12");
        // Pointer at (200, 200): marks 2 and 9 coincide -> front-first (row 9) wins!
        marks.Step(1L, -1, 200, 200, 1, GetPanes, CountOf, SpotOf);
        Equal(marks.HoveredIndex, 9, "frontmost coincident mark did not win");
        Check(marks.LabelShown(9) && !marks.LabelShown(2), "only frontmost mark's label should show");
        // Pointer at (205, 200): mark 5 (dist 1px) is closer than mark 9 (dist 5px) -> nearest wins!
        marks.Step(1L, -1, 205, 200, 1, GetPanes, CountOf, SpotOf);
        Equal(marks.HoveredIndex, 5, "nearest mark did not win");
        // Pointer far away: no label shown.
        marks.Step(1L, -1, 999, 999, 1, GetPanes, CountOf, SpotOf);
        Equal(marks.HoveredIndex, -1, "label stayed when pointer moved away");
        // Source check: Marks overlay asks pointer/mark directly, never ShellPick.HoverAtPointer.
        Check(!Repo(K2MarksAdapterPath).Contains("HoverAtPointer", StringComparison.Ordinal), "Marks still asks core hover piece");
    }

    // Repair 5: after a colour change, hiding marks or going stale still clears the readout line.
    private static void K2MarksRecolourThenHideOrStaleClearsReadoutLine()
    {
        string answer = K2MarksDrawing(new (int, int, string, int?, string?, string?)[] { (0, 42, "piece", 42, "admissible", "p42") }, state: 1);
        var view = K2MarksView(answer, 1);
        var marks = new PuzzleMarks();
        var m = K2MarksMoment(state: 1);
        marks.Take(K2MarksReceipt(m, revision: 10));
        marks.Sync(view, m, 10);
        marks.Project(1, 1, (_, pos) => (pos, pos), -1, null, null);
        string? shownLine = null; int shownColour = 0;
        Check(marks.SyncLine(1, ref shownLine, ref shownColour) && shownLine == "mytool: 1 mark", "initial line not set");
        // Colours change (colourVersion = 2), THEN marks are hidden -> SyncLine MUST report change and clear shownLine to null!
        marks.ToggleHidden();
        marks.Sync(view, m, 10);
        marks.Project(1, 1, (_, pos) => (pos, pos), -1, null, null);
        Check(marks.SyncLine(2, ref shownLine, ref shownColour), "line update skipped after recolour + hide");
        Equal(shownLine, null, "readout line stayed after recolour + hide");
        // Source check: Redraw must not lie by setting _line = null without clearing the label.
        Check(!Repo(K2MarksAdapterPath).Contains("_line = null", StringComparison.Ordinal), "Redraw nulls _line without clearing label");
    }

    // Repair 7: receipt of a turn, drawing of new state arrives while old picture stands (nothing drawn), then new picture is adopted (appears without a new run).
    private static void K2MarksWaitForAdoptedPictureOfDrawingState()
    {
        var marks = new PuzzleMarks();
        var m1 = K2MarksMoment(state: 1);
        marks.Take(K2MarksReceipt(m1, "session.new", revision: 10));
        // Turn commits: state 2 at EngineRevision 11.
        var m2 = K2MarksMoment(state: 2);
        marks.Take(K2MarksReceipt(m2, "twist.apply", revision: 11));
        // Drawing of state 2 arrives while old picture (adopted = 10, state 1) still stands.
        string draw2 = K2MarksDrawing(new (int, int, string, int?, string?, string?)[] { (0, 42, "piece", 105, "admissible", "p42") }, state: 2, digest: "d2");
        var view = K2MarksView(draw2, 1);
        marks.Sync(view, m2, adopted: 10);
        marks.Project(1, 1, (_, pos) => (pos, pos), -1, null, null);
        Equal((marks.Active, marks.Marks.Count, marks.Line), (false, 0, null), "drawing of state 2 appeared over state 1 picture");
        // New picture (adopted = 11) is adopted: drawing appears immediately without a new run!
        marks.Sync(view, m2, adopted: 11);
        marks.Project(1, 1, (_, pos) => (pos, pos), -1, null, null);
        Equal((marks.Active, marks.Marks.Count, marks.Line), (true, 1, "mytool: 1 mark"), "drawing did not appear once state 2 picture was adopted");
    }
}
