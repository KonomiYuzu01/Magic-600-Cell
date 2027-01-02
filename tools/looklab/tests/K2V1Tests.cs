using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using Magic600.Chrome;

// K2 V1, the panel of the solver's own views. What must never happen there, each with its test: a mark is hit that was not
// drawn under the pointer; an older drawing passes for the present one; a missing part is not said; marks stay after a reset,
// another session or a lost process; a frame waits; the panel runs anything that the solver did not ask for. Program.cs
// registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2V1Tests() => new (string, Action)[]
    {
        ("K2V1AMarkIsHitWhereItIsDrawn", K2V1AMarkIsHitWhereItIsDrawn),
        ("K2V1APressIsOfThePictureOnTheScreen", K2V1APressIsOfThePictureOnTheScreen),
        ("K2V1MarksBehindOthersAreReached", K2V1MarksBehindOthersAreReached),
        ("K2V1AnOlderDrawingSaysSo", K2V1AnOlderDrawingSaysSo),
        ("K2V1RunAgainIsOfTheDrawing", K2V1RunAgainIsOfTheDrawing),
        ("K2V1AnotherProgramIsNotThePanels", K2V1AnotherProgramIsNotThePanels),
        ("K2V1AHostThatComesBackIsReadAgain", K2V1AHostThatComesBackIsReadAgain),
        ("K2V1NothingMissingGoesUnsaid", K2V1NothingMissingGoesUnsaid),
        ("K2V1NothingStaysBehind", K2V1NothingStaysBehind),
        ("K2V1MarkedRowsAreOfOneDrawing", K2V1MarkedRowsAreOfOneDrawing),
        ("K2V1ABoxMarksWhatIsSeen", K2V1ABoxMarksWhatIsSeen),
        ("K2V1KeysReachEverything", K2V1KeysReachEverything),
        ("K2V1ATableShowsItsRows", K2V1ATableShowsItsRows),
        ("K2V1APickSaysWhatItKnows", K2V1APickSaysWhatItKnows),
        ("K2V1EveryInkHasItsColour", K2V1EveryInkHasItsColour),
        ("K2V1TheWindowAsksWithoutWaiting", K2V1TheWindowAsksWithoutWaiting),
        ("K2V1ARunThatStandsGoesOnByAPressAlone", K2V1ARunThatStandsGoesOnByAPressAlone), ("K2V1TheShareHasOneWay", K2V1TheShareHasOneWay),
        ("K2V1TenThousandBoxes", K2V1TenThousandBoxes),
    };

    private static string K2V1N(double x) => x.ToString("R", CultureInfo.InvariantCulture);

    // A mark as the host writes it; Ink "" is none.
    private static string K2V1Mark(int row, double x, double y, int units = 1, string ink = "a", string status = "admissible", int anchor = -1) =>
        $"[{row},{K2V1N(x)},{K2V1N(y)},{units},{(ink == "" ? "null" : $"\"{ink}\"")},\"{status}\",{(anchor < 0 ? "null" : anchor)},null]";

    // The digest of the text that the run was of, as the host tells it with the drawing.
    private static string K2V1Source = new('0', 64);
    private static string K2V1Answer(IEnumerable<string> marks, string layout = "xy", string edges = "", string cells = "", string rows = "", string loose = "",
        string coverage = "null", string legend = """{"value":"","cuts":[],"ink":[],"size":"","radii":[]}""", string cell = "null")
    {
        string[] all = marks.ToArray();
        return $$"""{"version":1,"module":"plot","entry":"draw","author":"own","source":"{{K2V1Source}}","layout":"{{layout}}","sheet":[1200,800],"cell":{{cell}},"rows":{{(layout == "table" ? cells.Split("],[").Length : all.Length)}},"marks":[{{string.Join(",", all)}}],"edges":[{{edges}}],"columns":{{(layout == "table" ? "[\"name\",\"x\"]" : "null")}},"cells":[{{cells}}],"unplaced_rows":[{{rows}}],"unplaced_edges":[{{loose}}],"coverage":{{coverage}},"legend":{{legend}}}""";
    }

    private static string K2V1State(int generation, string? stale = null, string? takes = null, string status = "completed", string? detail = null, string row = "tool.plot.draw", string? view = "", string asks = "null")
    {
        static string S(string? text) => text == null ? "null" : $"\"{text}\"";
        return $$"""{"version":1,"change":5,"run":{"job":7,"row":"{{row}}","status":"{{status}}","view":{{S(view == "" ? (status == "completed" ? "drawn" : "none") : view)}},"code":null,"detail":{{S(detail)}}},"drawing":{{(generation == 0 ? "null" : $$"""{"generation":{{generation}},"row":"tool.plot.draw","stale":{{S(stale)}},"takes":{{S(takes)}}}""")}},"asks":{{asks}},"again":null}""";
    }

    // One drawing on a panel of 600 by 400, drawn once: a part of the sheet is as many pixels as it has halves.
    private static OwnView K2V1View(string answer, string? state = null)
    {
        var view = new OwnView(); view.Resize(600, 400); view.Read(state ?? K2V1State(1), _ => answer); K2V1Draw(view);
        return view;
    }

    private static (float[] Squares, int Count, List<int> Outlines) K2V1Draw(OwnView view)
    {
        int marks = view.Drawing?.Marks.Count ?? 0; var squares = new float[OwnView.Stride * marks]; var outlines = new List<int>();
        int count = view.Picture(squares, (view.Drawing?.Inks ?? Array.Empty<string>()).Select(_ => (1f, 1f, 1f)).ToArray(), outlines);
        return (squares, count, outlines);
    }

    private static string K2V1Said(OwnView view, string kind) => string.Join(" | ", view.Says().Where(one => one.Kind == kind).Select(one => one.Text));

    private static IEnumerable<string> K2V1Random(int count, int seed)
    {
        var random = new Random(seed);
        return Enumerable.Range(0, count).Select(i => K2V1Mark(i, random.NextDouble(), random.NextDouble(), 1 + random.Next(5))).ToArray();
    }

    private static void K2V1AMarkIsHitWhereItIsDrawn()
    {
        OwnView view = K2V1View(K2V1Answer(K2V1Random(3000, 5))); var random = new Random(9);
        foreach ((double steps, double x, double y) in new[] { (0.0, 300.0, 200.0), (4.0, 100.0, 350.0), (9.0, 590.0, 20.0), (-30.0, 0.0, 0.0) })
        {
            view.Zoom(steps, x, y); view.Move(13.25, -7.5);
            (float[] squares, int count, _) = K2V1Draw(view);
            Check(count > 0, "nothing was drawn");
            Equal(count + view.Outside, 3000, "a mark is neither drawn nor counted");
            // The oracle is the buffer that the panel hands to the graphics card: the last square over a point is what is seen.
            for (int press = 0; press < 400; press++)
            {
                double px = random.NextDouble() * 600, py = random.NextDouble() * 400; int seen = 0, top = -1;
                for (int i = 0; i < count; i++)
                {
                    int at = i * OwnView.Stride;
                    if (Math.Abs(px - squares[at + 3]) < squares[at] / 2 - .001 && Math.Abs(py - squares[at + 7]) < squares[at + 5] / 2 - .001) { seen++; top = i; }
                }
                IReadOnlyList<int> under = view.Under(px, py);
                if (seen == 0) { Check(under.All(mark => view.BoxOf(mark) is { } box && (px - box.Left < .01 || box.Right - px < .01 || py - box.Top < .01 || box.Bottom - py < .01)), "a press beside every square hit a mark"); continue; }
                var hit = view.BoxOf(under[0])!.Value; int square = top * OwnView.Stride;
                Near((hit.Left + hit.Right) / 2, squares[square + 3], .001); Near((hit.Top + hit.Bottom) / 2, squares[square + 7], .001);
            }
        }
    }

    private static void K2V1APressIsOfThePictureOnTheScreen()
    {
        OwnView view = K2V1View(K2V1Answer(new[] { K2V1Mark(0, .25, .5), K2V1Mark(1, .75, .5) }));
        Sequence(view.Under(150, 200), new[] { 0 }); Sequence(view.Under(450, 200), new[] { 1 });
        // The picture has moved in the model and not yet on the screen.
        view.Move(300, 0);
        Sequence(view.Under(150, 200), new[] { 0 }, "a press before the next picture is of the picture that is seen");
        K2V1Draw(view);
        Sequence(view.Under(450, 200), new[] { 0 }, "the first mark stands there now");
        // Another drawing has come and is not on the screen yet: no press can mean one of its marks.
        view.Read(K2V1State(2), _ => K2V1Answer(new[] { K2V1Mark(0, .25, .5) }));
        Check(!view.Press(450, 200, false) && view.Focus < 0, "a press on the old picture chose a mark of the new one");
        view.DragBand(0, 0); view.DragBand(600, 400); view.EndBand();
        Equal(view.Marked.Count, 0, "a box on the old picture marked rows of the new one");
        K2V1Draw(view);
        Check(view.Press(450, 200, false) && view.Focus == 0, "the new mark is hit there once it is drawn");
    }

    private static void K2V1MarksBehindOthersAreReached()
    {
        OwnView view = K2V1View(K2V1Answer(new[] { K2V1Mark(0, .5, .5, 5), K2V1Mark(1, .5, .5), K2V1Mark(2, .5, .5, 3) }));
        var order = Enumerable.Range(0, 4).Select(_ => { view.Press(300, 200, false); return view.Focus; }).ToArray();
        Sequence(order, new[] { 2, 1, 0, 2 }, "the topmost first, then the ones behind it, and round again");
        // Marking takes the mark in focus and does not go on to the next.
        view.Press(300, 200, false); view.Press(300, 200, true); view.Press(300, 200, true); view.Press(300, 200, true);
        Equal(view.Focus, 1); Sequence(view.Marked, new[] { 1 });
    }

    private static void K2V1AnOlderDrawingSaysSo()
    {
        string answer = K2V1Answer(new[] { K2V1Mark(0, .5, .5) }), why = "the state changed after the run started";
        OwnView view = K2V1View(answer);
        Equal(K2V1Said(view, "stale"), "");
        view.Read(K2V1State(1, why), _ => throw new Exception("the same drawing was asked for again"));
        Equal(K2V1Said(view, "stale"), "Out of date: " + why + ".");
        // What the newest run did is said beside the drawing before it.
        foreach ((string status, string kind, string said) in new[] { ("running", "busy", "plot.draw is running; this is the drawing before it."),
            ("cancelled", "info", "plot.draw was stopped; this is the drawing before it."), ("void", "error", "plot.draw drew nothing that holds: " + why) })
        {
            view.Read(K2V1State(1, null, null, status, why), _ => answer);
            Equal(K2V1Said(view, kind), said); Equal(view.Busy, status == "running");
        }
        view.Read(K2V1State(0, null, null, "failed", "no such column"), _ => answer);
        Equal(K2V1Said(view, "error"), "plot.draw drew nothing: no such column"); Equal(K2V1Said(view, "empty"), "");
        // A run that draws nothing is not this panel's.
        view.Read(K2V1State(0, null, null, "failed", "no", view: null), _ => answer);
        Equal(K2V1Said(view, "error"), ""); Check(K2V1Said(view, "empty").StartsWith("Nothing is drawn."), "an empty panel says so");
    }

    // "Run again" runs the program whose drawing is shown, or else the one that was to draw, and never another one.
    private static void K2V1RunAgainIsOfTheDrawing()
    {
        string answer = K2V1Answer(new[] { K2V1Mark(0, .5, .5) }); const string plot = "tool.plot.draw", other = "tool.other.shown";
        foreach ((int drawing, string status, string? view, string row, string? again, string order) in new (int, string, string?, string, string?, string)[]
        {
            (0, "completed", null, other, null, "a word macro ran, and nothing is drawn"), (0, "running", null, other, null, "a long word macro is at work, and nothing is drawn"),
            (0, "failed", null, other, null, "a word macro failed"), (0, "completed", null, plot, null, "a program arranged the shell"),
            (1, "completed", null, other, plot, "a word macro ran after the drawing"), (1, "running", null, other, plot, "a word macro runs beside the drawing"),
            (1, "failed", "none", "tool.second.draw", plot, "another drawing program failed beside the drawing"),
            (0, "failed", "none", plot, plot, "the drawing program failed"), (0, "cancelled", "none", plot, plot, "it was stopped"), (0, "void", "none", plot, plot, "the state changed under it"),
            (0, "completed", "none", plot, null, "it proposed a word this time, and another run would open that preview again"),
            (0, "completed", "drawn", plot, plot, "a reset took its drawing away"), (0, "running", "none", plot, null, "it is running"), (1, "running", "none", plot, null, "it is running again"),
        })
        {
            OwnView panel = new(); panel.Read(K2V1State(drawing, null, null, status, "why", row, view), _ => answer);
            Equal(panel.Again, again, order);
        }
    }

    // A run that the host does not call the panel's is neither said nor stoppable there; one that drew nothing says so.
    private static void K2V1AnotherProgramIsNotThePanels()
    {
        string answer = K2V1Answer(new[] { K2V1Mark(0, .5, .5) }); OwnView view = K2V1View(answer);
        string before = string.Join("|", view.Says());
        foreach (string status in new[] { "running", "completed", "failed", "void", "cancelled" })
        {
            view.Read(K2V1State(1, null, null, status, "why", "tool.customise.studio", null), _ => answer);
            Equal(string.Join("|", view.Says()), before, status); Equal(view.Busy, false, status);
        }
        view.Read(K2V1State(0, null, null, "completed", null, view: "none"), _ => answer);
        Equal(K2V1Said(view, "info"), "plot.draw drew nothing this time."); Equal(K2V1Said(view, "empty"), "");
    }

    private sealed class K2V1Host : IOwnViewHost
    {
        public ulong Number = 5; public bool Answers = true, Keys, Refuses; public string State = K2V1State(1); public string Calls = "";
        public bool Status(ref ulong change) { Calls += "s"; if (Answers) change = Number; return Answers; }
        public (string? Answer, bool Later) Read() { Calls += "r"; return (Keys || Refuses ? null : State, Keys); }
        public string? Drawing(ulong generation) { Calls += "d"; return K2V1Answer(new[] { K2V1Mark(0, .5, .5) }); }
    }

    // A frame asks one number. A host that did not answer once is read again when it does, also with the number of before.
    private static void K2V1AHostThatComesBackIsReadAgain()
    {
        var host = new K2V1Host(); var view = new OwnView();
        Check(view.Follow(host) && view.Drawing != null, "the first answer"); Equal(host.Calls, "srd");
        Check(!view.Follow(host) && !view.Follow(host), "nothing is new"); Equal(host.Calls, "srdss", "a frame without a change asks one number");
        host.Number = 6; host.Keys = true;
        Check(!view.Follow(host) && view.Drawing != null, "keys hold the session"); host.Keys = false;
        Check(view.Follow(host), "it is read once they let go");
        foreach (bool refuses in new[] { false, true })
        {
            if (refuses) { host.Refuses = true; host.Number++; } else host.Answers = false;
            Check(view.Follow(host) && view.Drawing == null && view.Run == null, "a host that does not answer shows nothing");
            Check(!view.Follow(host), "it is empty already");
            (host.Answers, host.Refuses) = (true, false);
            Check(view.Follow(host) && view.Drawing != null, "the host is back with the number of before, and the panel stays empty");
        }
        view.Forget(); Check(view.Follow(host) && view.Drawing != null, "a panel that forgot reads again");
    }

    private static void K2V1NothingMissingGoesUnsaid()
    {
        string rows = string.Join(",", Enumerable.Range(10, 5).Select(i => $"[{i},\"blocked\",{(i == 10 ? "\"shut\"" : "null")}]"));
        OwnView view = K2V1View(K2V1Answer(new[] { K2V1Mark(0, .5, .5), K2V1Mark(1, .9, .5, ink: ""), K2V1Mark(2, .1, .5, status: "incomplete") }, rows: rows, loose: "[0,10]",
            coverage: """{"incomplete":2,"stated":"The search ended at depth 4."}""",
            legend: """{"value":"depth","cuts":["2","5"],"ink":["a","b","c"],"size":"cost","radii":["9"]}"""));
        Equal(K2V1Said(view, "cut"), "Cut off: 2 rows are incomplete, so there is more than is drawn. The search ended at depth 4."
            + " | 5 rows have no place in the drawing: shut (blocked), row 11 (blocked), row 12 (blocked) and 2 more. | 1 edge leads to a row without a place and is not drawn.");
        Equal(view.Says().First(one => one.Text.StartsWith("5 rows")).More!.Split('\n').Length, 5, "the tooltip names them all");
        Sequence(view.Drawing!.Legend, new[] { ("a", "depth below 2"), ("b", "depth 2 to below 5"), ("c", "depth 5 and more") });
        Sequence(view.Drawing.Notes, new[] { "size, from small to large: cost below 9; cost 9 and more", "outline: not established, or no value" });
        Sequence(K2V1Draw(view).Outlines, new[] { 1, 2 }, "a row that is not established, or without a value, has no fill");
        Equal(K2V1Said(view, "count"), "");
        view.Zoom(12, 300, 200); K2V1Draw(view);
        Equal(K2V1Said(view, "count"), "2 of 3 marks are outside the panel.");
        Equal(K2V1Said(K2V1View(K2V1Answer(Array.Empty<string>())), "empty"), "The program published a view without rows.");
    }

    private static void K2V1NothingStaysBehind()
    {
        string answer = K2V1Answer(new[] { K2V1Mark(0, .5, .5) });
        OwnView Shown() { OwnView view = K2V1View(answer, K2V1State(1, null, "marked")); view.Press(300, 200, true); view.DragBand(1, 1); return view; }
        void Bare(OwnView view, string after)
        {
            Check(view.Drawing == null && view.Marked.Count == 0 && view.Focus < 0 && view.Band == null && view.Row == null && view.Takes == null && view.Stale == null, after + " something stays");
            Equal(K2V1Draw(view).Count, 0, after); Equal(view.Under(300, 200).Count, 0, after); Equal(view.BoxOf(0), null, after);
        }
        Equal(Shown().Marked.Count, 1);
        OwnView reset = Shown(); reset.Read(K2V1State(0), _ => answer); Bare(reset, "after a reset or a lost process");
        OwnView gone = Shown(); gone.Forget(); Bare(gone, "after the session"); Equal(gone.Run, null);
        OwnView refused = Shown(); refused.Read(K2V1State(2), _ => null); Bare(refused, "after a drawing that the host no longer shows");
    }

    private static void K2V1MarkedRowsAreOfOneDrawing()
    {
        // Rows 4 and 7 have no place, so a mark's number is not its row's.
        string answer = K2V1Answer(new[] { K2V1Mark(9, .25, .5), K2V1Mark(2, .5, .5), K2V1Mark(5, .75, .5) });
        OwnView view = K2V1View(answer, K2V1State(1, null, "marked"));
        Equal(view.NoInput, "no row is marked");
        view.Press(450, 200, true); view.Press(150, 200, true); view.Press(300, 200, true); view.Press(450, 200, true);
        Sequence(view.Marked, new[] { 9, 2 }, "rows in the order of the marks"); Equal(view.NoInput, null); Equal(K2V1Said(view, "count"), "2 rows are marked.");
        view.Read(K2V1State(1, "the state changed", "marked"), _ => answer);
        Equal(view.NoInput, "the drawing is out of date: run it again first"); Equal(view.Marked.Count, 2);
        view.Read(K2V1State(2, null, "marked"), _ => answer);
        Equal(view.Marked.Count, 0, "the marked rows went over to another drawing");
        view.Read(K2V1State(3), _ => answer); Check(view.NoInput!.Contains("List<Nat>"), "the reason names what is missing");
    }

    private static void K2V1ABoxMarksWhatIsSeen()
    {
        OwnView view = K2V1View(K2V1Answer(new[] { K2V1Mark(0, .1, .5), K2V1Mark(1, .4, .5), K2V1Mark(2, .6, .6), K2V1Mark(3, .9, .5), K2V1Mark(4, .5, .99) }));
        view.DragBand(400, 100); view.DragBand(200, 300); view.EndBand();
        Sequence(view.Marked, new[] { 1, 2 }); Equal(view.Band, null);
        view.Unmark(); view.Move(-100, -20); K2V1Draw(view);
        view.DragBand(-5000, -5000); view.DragBand(5000, 5000); view.EndBand();
        Sequence(view.Marked, new[] { 1, 2, 3 }, "a mark outside the panel is not in a box, however far the pointer went");
        view.DragBand(0, 0); Check(view.Key("Escape", false, false) && view.Band == null && view.Marked.Count == 3, "Escape ends the box alone");
    }

    private static void K2V1KeysReachEverything()
    {
        string[] marks = Enumerable.Range(0, 40).Select(i => K2V1Mark(i, (i + .5) / 40, .5)).ToArray(); OwnView view = K2V1View(K2V1Answer(marks));
        bool Key(string key, bool shift = false, bool ctrl = false) => view.Key(key, shift, ctrl);
        Check(!Key("Escape") && !Key("Tab") && !Key("A") && !Key("Enter") && !Key("0", ctrl: true) && !Key("Space"), "a key that does nothing here goes on");
        for (int i = 0; i < 40; i++) { Check(Key("Right"), "Right"); Equal(view.Focus, i); }
        Key("Right"); Equal(view.Focus, 39); Key("Home"); Equal(view.Focus, 0); Key("Space"); Sequence(view.Marked, new[] { 0 });
        Key("Right", true); Key("Down", true); Sequence(view.Marked, new[] { 0, 1, 2 }); Key("End", true); Equal(view.Marked.Count, 40);
        // The focus never leaves the panel, whatever the zoom.
        for (int i = 0; i < 12; i++) Key("Plus");
        foreach (string key in new[] { "Home", "Right", "End", "Left" }) { Key(key); Check(view.BoxOf(view.Focus) != null, key + " went out of sight"); }
        // Ctrl moves the picture by itself, and 0 shows the whole again.
        var before = view.BoxOf(view.Focus)!.Value; Key("Left", ctrl: true); Near(view.BoxOf(view.Focus)!.Value.Left - before.Left, 75, 1e-6);
        Key("0"); K2V1Draw(view); Equal(view.Outside, 0);
        Check(Key("Escape") && view.Marked.Count == 0 && view.Focus >= 0 && Key("Escape") && view.Focus < 0 && !Key("Escape"), "Escape ends one thing at a time");
        // The wheel leaves the point under the pointer where it is.
        view.Press(view.BoxOf(10)!.Value.Left + 1, 200, false); var at = view.BoxOf(10)!.Value; double x = (at.Left + at.Right) / 2;
        view.Zoom(5, x, 200); var then = view.BoxOf(10)!.Value; Near((then.Left + then.Right) / 2, x, 1e-6);
    }

    private static void K2V1ATableShowsItsRows()
    {
        string cells = string.Join(",", Enumerable.Range(0, 100).Select(i => $"[{i},{(i == 3 ? "\"blocked\"" : "\"admissible\"")},[\"r{i}\",null]]"));
        OwnView view = K2V1View(K2V1Answer(Array.Empty<string>(), "table", cells: cells, loose: "[0,1],[1,2]", rows: "[3,\"blocked\",null]"));
        Equal(view.Drawing!.Marks.Count, 100); Equal(view.Drawing.Cells[4][0], "r4"); Equal(view.Drawing.Cells[4][1], null); Sequence(view.Drawing.Columns, new[] { "name", "x" });
        Equal(K2V1Said(view, "cut"), "A table draws no edges: 2 edges are not shown."); Equal(view.TableRows, (0, 18));
        Equal(view.Under(5, 10).Count, 0, "the head is no row"); Sequence(view.Under(5, 25), new[] { 0 });
        view.Move(0, -210); K2V1Draw(view);
        Equal(view.Under(5, 10).Count, 0, "a row under the head was hit"); Sequence(view.Under(5, 25), new[] { 10 });
        view.Move(0, -1e9); K2V1Draw(view); Equal(view.TableRows.Last, 99); Sequence(view.Under(5, 399), new[] { 99 }); Equal(view.Outside, 81); Equal(K2V1Said(view, "count"), "81 of 100 rows are outside the panel.");
        view.Key("Home", false, false); Equal(view.TableRows.First, 0, "the row in focus is in sight");
    }

    private static void K2V1APickSaysWhatItKnows()
    {
        OwnView view = K2V1View(K2V1Answer(new[] { K2V1Mark(3, .5, .5) })); view.Press(300, 200, false);
        string Pick(int generation, int row, string how) => $$"""{"version":1,"generation":{{generation}},"row":{{row}},"target":{"kind":"piece","id":17},"status":"admissible","label":"shut","fields":[["x","2"],["y",null]],"source":{"line":4,"column":1,"last":9,"text":"export command draw() {"},"attribution":"{{how}}","stale":false}""";
        Sequence(view.Details(Pick(1, 3, "declaration")), new[] { "piece 17, row 3, shut, admissible", "x = 2; y = none", "Drawn by the program that begins at line 4: export command draw() {" });
        Equal(view.Details(Pick(1, 3, "executed_site"))[2], "Drawn by line 4: export command draw() {");
        Equal(view.Details(Pick(1, 2, "declaration")).Count + view.Details(Pick(2, 3, "declaration")).Count, 0, "an answer about another mark was shown for this one");
    }

    // An ink that the host lets a program name and the window has no token for would be drawn as a missing one.
    private static void K2V1EveryInkHasItsColour()
    {
        string record = File.ReadAllText(Path.Combine(Root, "renderer/bridge/host/src/panels/record.rs"));
        string[] Names(string from, string to) => record.Split(from)[1].Split(to)[0].Split('"').Where((_, i) => i % 2 == 1).ToArray();
        string[] inks = Names("LOOKLAB_CHART_TOKENS: [&str; 22] = [", "];").Concat(Names("LOOKLAB_CHART_TOKENS.into_iter().chain([", "])")).ToArray();
        Equal(inks.Length, 27);
        foreach (TokenSet tokens in Themes().Select(theme => new TokenSet(Design, theme, Design.ShippedDensity, 1)))
            Equal(string.Join(", ", inks.Where(ink => !tokens.Has(OwnDrawing.Token(ink)))), "", "inks without a colour");
    }

    // The frame's own work, read from the source: the lab does not build the classes that take Godot's events.
    private static void K2V1TheWindowAsksWithoutWaiting()
    {
        string Source(string name) => File.ReadAllText(Path.Combine(Root, "renderer/shell/project", name)).Replace("\r\n", "\n");
        string adapter = Source("ShellAdapters.Views.cs"), panel = Source("D02/ShellOwnView.cs");
        K2P4InOrder(K2P4Body(adapter, "public void Step(ulong adopted)"), "a frame", "_view.Follow(", "panel.Refresh()");
        // What the button runs is the model's one answer, asked after the host's newest one.
        K2P4InOrder(K2P4Body(adapter, "private void Run(bool marked)"), "a press", "seat.Prepare()", "_view.Follow(", "_view.Again", "OwnViewInput");
        Check(!(adapter + panel).Contains("Run?.Row") && !(adapter + panel).Contains("_view.Row"), "the window has its own idea of what runs again");
        Check(Source("Editor/EditorPanel.cs").Contains("run.GetProperty(\"view\").GetString() == \"drawn\""), "the editor says of a run that drew nothing that it drew");
        Check(!(adapter + panel).Contains("Thread") && !(adapter + panel).Contains(".Wait("), "the window waits");
        // One way to a run, with the solver's own action behind it and the row that drew: nothing here names another row.
        Equal((adapter + panel).Split(".Send(").Length, 2, "the ways to a run");
        K2P4InOrder(K2P4Body(adapter, "private void Run(bool marked)"), "a run", "OwnViewInput", "!Sent(seat, row, asked)", "OwnViewInput");
        K2P4InOrder(K2P4Body(adapter, "private static bool Sent(AdapterSeat seat, string row, UserEvent? asked)"), "the one way", "seat.Send(row, \"{}\", asked)", "sent.State == SentState.Running");
        foreach (string word in new[] { "operation.", "history.", "macro." }) Check(!(adapter + panel).Contains('"' + word), "the panel names a row of the session: " + word);
        Check(!panel.Contains("AddChild(new ColorRect") && panel.Contains("DrawMultimesh("), "the boxes are drawn in one mesh");
        K2P4InOrder(K2P4Body(adapter, "public void Detach()"), "the end", "_view.Forget()", "= (null, null, null");
    }

    // The owner's answer of 31 December 2026 (Q9.7): a run that reaches a limit stands still, and one press gives it one share.
    private static void K2V1ARunThatStandsGoesOnByAPressAlone()
    {
        const string row = "tool.mine.count", words = "one run may take 2,097,152 steps";
        static string State(string status, int? share, string? view = null, string detail = words)
        {
            string stands = share is { } n ? $$"""{"limit":"steps","share":{{n}},"detail":"{{detail}}"}""" : "null";
            return K2V1State(0, null, null, status, null, row, view).Replace("\"code\":null", $"\"stands\":{stands},\"code\":null", StringComparison.Ordinal);
        }
        OwnView view = new(); double now = 10;
        void Read(string state) { view.Read(state, _ => null); view.Stood(now); }
        Read(State("running", null));
        Equal((view.StandsText, view.CanShare, view.Stops), (null, false, false), "a run that goes on asks for nothing"); view.GiveShare(now); Equal(view.Share, null);
        // It is told of every script, also of one that draws nothing, and Stop has it.
        Read(State("running", 1)); now += 1;
        Equal(K2V1Said(view, "asks"), "mine.count stands still: " + words + ". Run on gives it as many again.");
        Equal((view.StandsText, view.Stops, view.BusyJob, view.Busy), (K2V1Said(view, "asks"), true, "7", false)); Check(view.CanShare, "no press is taken");
        // Nothing is given without a press, however long it stands and however often it is looked at.
        for (int i = 0; i < 1000; i++) { now += 1; Read(State("running", 1)); }
        Equal(view.Share, null, "a share by itself");
        // One press is one share, also of a finger that presses twice and of a host that takes its time.
        view.GiveShare(now); Equal(view.Share, (7ul, 1ul)); Check(!view.CanShare, "the same share can be given twice");
        view.TookShare(true); view.GiveShare(now); Read(State("running", 1)); view.GiveShare(now + 1); Equal(view.Share, null, "a second share of one question");
        Check(view.Stops, "it cannot be stopped any more");
        // The next question has a press of its own, and the second of two quick presses is none.
        Read(State("running", null)); Equal(view.StandsText, null);
        now += 1; Read(State("running", 2, detail: words + ", and this one had as many again once")); view.GiveShare(now + .1); Equal(view.Share, null, "the end of a double press gave a share");
        view.GiveShare(now + 1); Equal(view.Share, (7ul, 2ul));
        // A press that the host did not take gave nothing.
        view.TookShare(false); Check(view.CanShare, "a refused press is the last one"); view.GiveShare(now + 2); Equal(view.Share, (7ul, 2ul));
        // Its end takes the question away, and another solve the press.
        view.TookShare(true); Read(State("failed", null, "none")); Equal((view.StandsText, view.CanShare, view.Stops), (null, false, false));
        Read(State("running", 1)); view.GiveShare(now + 1); view.Forget(); Equal((view.Share, view.StandsText), (null, null), "a press for the solve before");
        // A run that draws says one thing of itself.
        now += 10; Read(State("running", 1, "none")); Equal((K2V1Said(view, "busy"), view.Busy), ("", true));
        // An end that an earlier host tells has no such word, and one that has says how many shares it took.
        string end = K2End(1); Equal(new RunEnds().Read(K2Ends(1, end))[^1], "ended: completed");
        string With(int steps, int time) => K2Ends(1, end.Replace("\"status\"", $"\"shares\":{{\"steps\":{steps},\"time\":{time}}},\"status\"", StringComparison.Ordinal));
        Equal(new RunEnds().Read(With(0, 0))[^1], "ended: completed"); Equal(new RunEnds().Read(With(2, 0))[^1], "ended: completed · 2 more shares of steps");
        Equal(new RunEnds().Read(With(1, 1))[^1], "ended: completed · 1 more share of steps · 1 more share of time");
    }

    // The button stands beside Stop, never comes or goes, and it alone gives a share.
    private static void K2V1TheShareHasOneWay()
    {
        string Source(string name) => File.ReadAllText(Path.Combine(Root, "renderer/shell/project", name)).Replace("\r\n", "\n");
        string adapter = Source("ShellAdapters.Views.cs"), panel = Source("D02/ShellOwnView.cs");
        Check(panel.Contains("Add(_stop, stop); Add(_share, share);"), "it is not beside Stop");
        Check(panel.Contains("_share.Disabled = !_view.CanShare") && !panel.Contains("_share.Visible") && !panel.Contains("_share.GrabFocus"), "it moves the others, or takes the keys");
        Check(panel.Contains("_stop.Disabled = !_view.Stops"), "a run that stands cannot be stopped here");
        string[] sources = Directory.GetFiles(Path.Combine(Root, "renderer/shell/project"), "*.cs", SearchOption.AllDirectories).Select(File.ReadAllText).ToArray();
        Equal((sources.Sum(text => text.Split(".GiveShare(").Length - 1), sources.Sum(text => text.Split(".RunShare(").Length - 1)), (1, 2), "the ways to a share: an own view's, and a cell's by its own press");
        K2P4InOrder(K2P4Body(adapter, "private void Share()"), "the press", "_view.GiveShare(", "Refresh()");
        K2P4InOrder(K2P4Body(adapter, "private void Shares(HostLibrary library, AdapterSeat seat)"), "the call", "_view.Share is not", "Held()", ".RunShare(", "HostLibrary.Unavailable", "_view.TookShare(why == null)");
        K2P4InOrder(K2P4Body(adapter, "public void Step(ulong adopted)"), "a frame", "_view.Follow(", "_view.Stood(", "Dress(seat);", "Shares(library, seat);");
        Check(K2P4Body(adapter, "private void Dress(AdapterSeat seat)").Contains("_view.StandsText"), "the views do not say that a run stands");
        K2P4InOrder(K2P4Body(adapter, "private void Stop()"), "the stop", "_view.Stops", "_view.BusyJob");
    }

    // The processor's share of a picture of 10,000 boxes. The graphics card's share is not in it: this is no frame-rate result.
    private static void K2V1TenThousandBoxes()
    {
        const int boxes = 10_000; var edges = string.Join(",", Enumerable.Range(1, boxes - 1).Select(i => $"[{(i - 1) / 3},{i}]"));
        string answer = K2V1Answer(K2V1Random(boxes, 3), edges: edges);
        var clock = Stopwatch.StartNew(); OwnView view = K2V1View(answer); double first = clock.Elapsed.TotalMilliseconds;
        double read = Enumerable.Range(0, 9).Select(_ => { clock.Restart(); K2V1View(answer); return clock.Elapsed.TotalMilliseconds; }).Order().ElementAt(4);
        var squares = new float[OwnView.Stride * boxes]; var ends = new float[4 * boxes]; var outlines = new List<int>(); var inks = new[] { (1f, 1f, 1f) };
        double[] Times(Action act) => Enumerable.Range(0, 220).Select(_ => { long from = Stopwatch.GetTimestamp(); act(); return Stopwatch.GetElapsedTime(from).TotalMilliseconds; }).Skip(20).Order().ToArray();
        int drawn = 0; double step = .1;
        double[] picture = Times(() => { view.Move(step = -step, 0); drawn = view.Picture(squares, inks, outlines) + view.Lines(ends); }), press = Times(() => view.Under(300, 200));
        Equal(drawn, 2 * boxes - 1);
        Console.WriteLine(string.Create(CultureInfo.InvariantCulture, $"K2V1 10,000 boxes and 9,999 edges on the processor: reading a drawing {read:0.0} ms, the first one {first:0.0} ms; a picture {picture[100]:0.000} ms, 99th percentile {picture[197]:0.000} ms; a press {press[100]:0.000} ms. No frame-rate result."));
        Check(picture[100] < 60 && press[100] < 60, "a picture costs many times what it should"); // The line above has the times; a busy computer is no fault.
    }
}
