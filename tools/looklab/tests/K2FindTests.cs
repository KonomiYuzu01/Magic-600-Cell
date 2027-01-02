using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// K2 gap package 12: a piece or a place by its name, and the layer around a cell in the filter's panel. Each "never" of its
// brief that the window can break has its test here. The answers are the real host's (solve-readings.json, by
// renderer/bridge/host/src/readings/tests.rs), and those of the filter's panel are K2P5Host's. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2FindTests() => new (string, Action)[]
    {
        (nameof(K2FindReadsWhatTheHostSays), K2FindReadsWhatTheHostSays),
        (nameof(K2FindTheNextNameEndsTheOneBefore), K2FindTheNextNameEndsTheOneBefore),
        (nameof(K2FindAPieceIsNeverPutWhereItWas), K2FindAPieceIsNeverPutWhereItWas),
        (nameof(K2FindAnotherSolveEndsIt), K2FindAnotherSolveEndsIt),
        (nameof(K2FindRefusesAndPicksNothing), K2FindRefusesAndPicksNothing),
        (nameof(K2FindTurnsOnlyTheViewThatIsNamed), K2FindTurnsOnlyTheViewThatIsNamed),
        (nameof(K2FindOffTheLatticeHasNoCell), K2FindOffTheLatticeHasNoCell),
        (nameof(K2FindWaitsForTheNames), K2FindWaitsForTheNames),
        (nameof(K2FindThePaletteAsksForAName), K2FindThePaletteAsksForAName),
        (nameof(K2FindALayerIsCountedByTheHost), K2FindALayerIsCountedByTheHost),
        (nameof(K2FindTheWindowKeepsToTheRules), K2FindTheWindowKeepsToTheRules),
        (nameof(K2FindAnotherNameOfAPieceIsSaid), K2FindAnotherNameOfAPieceIsSaid),
        (nameof(K2FindTheRecordHearsOfEachViewOnce), K2FindTheRecordHearsOfEachViewOnce),
    };

    private const string K2FindOwn = "renderer/shell/project/ShellAdapters.Find.cs";
    private static readonly SolveUntold<Tuple<Found?>> K2FindLater = new(new SolveRefusal(SolveRequests.Stale, SolveRequests.Changed));

    private static Found K2FindTold(string name, string asked) => K2ReadTold(name, Found.Asked(asked)).Item1 ?? throw new Exception(name + ": no object");
    private static SolveTold<Tuple<Found?>> K2FindSays(Found? found) => new(K2FindMoment(1), new(found));
    private static SolveMoment K2FindMoment(int state, string opening = "o1") => SolveMoment.Of(opening, K2ReadRevision("find piece"))! with { State = state };
    private static CommandReceipt K2FindReceipt(int state, string opening = "o1") => new K2MacHost().Receipt(CommandOutcome.Committed, null) with { Moment = K2FindMoment(state, opening) };
    private static SolveFind K2FindOpen(string? asked = null) { var find = new SolveFind(); find.Take(K2FindReceipt(1)); if (asked != null) find.Ask(asked); return find; }

    // Never: the answer to the name before takes the field away while the next one is typed, and its letters go to a view as keys.
    private static void K2FindTheNextNameEndsTheOneBefore()
    {
        var find = new SolveFind(); find.Take(K2FindReceipt(1)); find.Ask("O30.C1.bad", "O30.C1.bad");
        find.Typing(""); find.Typing("O30.C1.bad"); Check(find.Seeks, "the name that was asked stands in the field still"); find.Typing("O3"); Check(!find.Seeks, "another name is on its way");
        find.Ask("O30.C1.bad", ""); find.Typing(""); Check(find.Seeks, "asked from the palette"); find.Typing("C"); Check(!find.Seeks, "and a name typed in the field after it");
        string own = Repo(K2FindOwn); K2P4InOrder(own, "the find field while it is typed in", "public void Step(ulong adopted)", "field.HasFocus()) _find.Typing(field.Text);", "Try(seat);"); K2P4InOrder(own, "the text at the press", "_find.Ask(argument, _field?.Text);", "Try(seat);");
    }

    // What the reader makes of the host's own answers: the object, its places, and the words that the window says.
    private static void K2FindReadsWhatTheHostSays()
    {
        Found piece = K2FindTold("find piece", "O30.C1.bad"), place = K2FindTold("find place", "@O30.C1.bad"), cell = K2FindTold("find cell", "C3");
        Equal((piece.Kind, piece.Name, place.Kind, place.Name, cell.Kind, cell.Id), ("piece", "O30.C1.bad", "position", "@O30.C1.bad", "cell", 2)); Equal(piece.Id, place.Id, "a piece has the number of its home");
        Sequence(piece.Home, place.Home); Sequence(place.Home, place.Slots!); Check(piece.Slots!.Count == piece.Home.Count && !piece.Slots.SequenceEqual(piece.Home), "the piece did not move");
        Equal(piece.Cell, PiecePlace.CellOf(piece.Slots[0])); Check(place.Holds != null && place.Holds != place.Id, "the place holds its own piece");
        Equal(piece.Line, $"O30.C1.bad: on {CapNaming.Cell(piece.Cell!.Value)}. Home of O30.C1.bad: C1"); Equal(place.Line, $"@O30.C1.bad: piece {place.Holds} stands there");
        Equal((piece with { Slots = piece.Home, Cell = 0 }).Line, "O30.C1.bad: at home on C1"); Equal((place with { Holds = place.Id }).Line, "@O30.C1.bad: its own piece stands there");
        Equal((place with { Holds = null }).Line, "@O30.C1.bad: what stands there is not known");
    }

    // Never: a piece is outlined at the place it left. While the picture is of another state than the answer, nothing is put up and
    // the host is asked again; only the last answer counts.
    private static void K2FindAPieceIsNeverPutWhereItWas()
    {
        SolveFind find = K2FindOpen("O30.C1.bad"); Found before = K2FindTold("find piece", "O30.C1.bad"), after = before with { Slots = before.Home, Cell = 0 };
        var shown = new List<Found>(); var asked = new List<long>(); bool stands = false; Found says = before;
        (string Text, bool Refused)? Step() => find.Step((request, at) => { asked.Add(at.State); return K2FindSays(says); }, (found, _) => { if (stands) shown.Add(found); return stands; });
        Equal(Step(), null); Equal(shown.Count, 0); says = after; find.Take(K2FindReceipt(2)); stands = true;
        Equal(Step(), (after.Line, false)); Sequence(asked, new long[] { 1, 2 }); Sequence(shown.Select(one => one.Cell), new int?[] { 0 }); Equal(Step(), null, "it is found twice");
        // An answer of an earlier state is none.
        find.Ask("O30.C1.bad"); Equal(find.Step((_, _) => K2FindLater, (_, _) => throw new Exception("an earlier answer is shown")), null); Equal(Step(), (after.Line, false));
        // A click while the name is looked up: the click stands, and the answer that comes after it selects nothing.
        find.Ask("O30.C1.bad"); Equal(find.Step((_, _) => K2FindLater, (_, _) => true), null); find.Drop(); shown.Clear(); Equal(Step(), null, "a name from before the click is answered"); Equal(shown.Count, 0);
        // The window takes the slot from the host for the revision of the picture, and gives the selection that revision.
        string own = Repo(K2FindOwn); K2P4InOrder(own, "the picture's own place", "library.PiecePlaces(seat.Host, _adopted, [found.Id])", "if (seat.Follow() || answer is null || PiecePlaces.Read(answer, _adopted, [found.Id])", "return false;",
            "var sticker = place.Stickers.Min();", "(uint?)place.SlotOf(sticker), place.Lattice,", "_adopted);", "D02.ShellPick.Choose(picked);");
        Check(!own.Contains("found.Slots", StringComparison.Ordinal) && !own.Contains("found.Cell", StringComparison.Ordinal), "a slot of the head is taken for one of the picture");
        // As a click: the clicks before it are ended, it counts as one, and what is selected already may be chosen again.
        string pick = Repo("renderer/shell/project/D02/ShellPick.cs"); K2P4InOrder(pick[pick.IndexOf("public static void Choose(Picked? found)", StringComparison.Ordinal)..], "a found piece", "DropClicks();", "Clicks++;", "if (Selection == found) return;", "Selection = found;", "SelectionChanged?.Invoke();", "Changed?.Invoke();");
    }

    // Fault F34 of run 1: a piece has a name in each of its cells, and one of them is written. The solver who typed another reads that both
    // are one piece. The same name in other letters, without its orbit or as a copied address is no other name.
    private static void K2FindAnotherNameOfAPieceIsSaid()
    {
        Found piece = K2FindTold("find piece", "O30.C1.bad") with { Name = "O34.C40.b" }, place = K2FindTold("find place", "@O30.C1.bad") with { Name = "@O34.C40.b" };
        foreach ((string typed, Found found, string? said) in new[]
        {
            ("O34.C50.a", piece, "O34.C50.a is O34.C40.b"), ("C50.a", piece, "C50.a is O34.C40.b"), ("@O34.C50.a", place, "@O34.C50.a is @O34.C40.b"),
            ("O34.C40.b", piece, null), ("o34.c40.B", piece, null), ("C40.b", piece, null), ("@C40.b", place, null), ("Magic600.Piece|corner-letters-v1|58c8|O34.C40.b", piece, (string?)null),
            ("Magic600.Piece|corner-letters-v1|58c8|O34.C50.a", piece, "O34.C50.a is O34.C40.b"),
        })
        {
            Equal(found.Also(typed), said, typed); SolveFind find = K2FindOpen(typed);
            Equal(find.Step((_, _) => K2FindSays(found), (_, _) => true), ((said == null ? "" : typed.Split('|')[^1] + " is ") + found.Line, false), typed);
        }
    }

    // Never: what was asked for in one solve, or a place that was found there, stands in the next one.
    private static void K2FindAnotherSolveEndsIt()
    {
        Found place = K2FindTold("find place", "@O30.C1.bad"); SolveFind find = K2FindOpen("@O30.C1.bad");
        Equal(find.Step((_, _) => K2FindSays(place), (_, _) => true), (place.Line, false)); Equal(find.Place, place); find.Take(K2FindReceipt(2)); Equal(find.Place, place, "a place goes with a turn");
        find.Take(K2FindReceipt(3, "o2")); Equal(find.Place, null, "a place of another solve"); Check(find.Open, "the next solve is not open");
        find.Ask("@O30.C1.bad"); find.Take(K2FindReceipt(1, "o3")); Equal(find.Step((_, _) => throw new Exception("the next solve is asked"), (_, _) => true), null);
        find.Ask("@O30.C1.bad"); find.Close(); Check(!find.Open, "a closed solve is open"); Equal(find.Step((_, _) => throw new Exception("no solve is asked"), (_, _) => true), null);
        // The question itself may go over to another solve: what it was for is not shown there.
        find.Take(K2FindReceipt(1)); find.Ask("@O30.C1.bad"); Equal(find.Step((_, _) => { find.Take(K2FindReceipt(1, "o4")); return K2FindSays(place); }, (_, _) => { find.Take(K2FindReceipt(1, "o5")); return false; }), null); Equal(find.Place, null);
        // A piece that is found ends the place before it.
        find.Ask("@O30.C1.bad"); find.Step((_, _) => K2FindSays(place), (_, _) => true); find.Ask("O30.C1.bad"); find.Step((_, _) => K2FindSays(place with { Kind = "piece" }), (_, _) => true); Equal(find.Place, null);
    }

    // Never: finding changes a role, the head, the history or the filter, or picks one of several. The window reads, and sends no row.
    private static void K2FindRefusesAndPicksNothing()
    {
        foreach (string name in new[] { "find short", "find none" })
        {
            string why = K2ReadUntold(Found.Asked(name == "find short" ? "C1.bad" : "O30.C1.zzz").Read(K2ReadCase(name).Answer, K2ReadCase(name).Present), name == "find short" ? "KN2:input.named_object_invalid" : "KN5:input.argument_form", name).Why;
            SolveFind find = K2FindOpen("C1.bad"); var untold = new SolveUntold<Tuple<Found?>>(new SolveRefusal("KN2:input.named_object_invalid", why));
            Equal(find.Step((_, _) => untold, (_, _) => throw new Exception("a refused name is shown")), (why, true)); Equal(find.Step((_, _) => throw new Exception("it asks on"), (_, _) => true), null);
        }
        SolveFind cell = K2FindOpen("C3"); Equal(cell.Step((_, _) => K2FindSays(K2FindTold("find cell", "C3")), (_, _) => throw new Exception("a cell is shown")), ("C3 is neither a piece nor a place", true));
        string own = Repo(K2FindOwn);
        Check(!Regex.IsMatch(own, @"\.Send(On)?\(|InvokeOn|KeyDown|target\.current|buffer\.assign|orbit\.switch|FilterContext|ShellAdapters\.(?!Strip\.Places|Find\b|Filters\.Orbit\b|Services\b|Editor\.Panel\?\.Tools\.Names\b|Macros\.KnownNames\b)\w+\."), "finding writes to the session");
        Check(!Regex.IsMatch(own + Read("app/Chrome/Model/SolveFind.cs"), @"\b(best|suggest\w*|did you mean|closest|OrderBy\w*)\b", RegexOptions.IgnoreCase), "finding ranks or offers");
    }

    // Never: a view turns although the solver did not ask for that view.
    private static void K2FindTurnsOnlyTheViewThatIsNamed()
    {
        foreach ((string text, string name, string? view) in new[] { ("O30.C3.bad", "O30.C3.bad", null), (" O30.C3.bad  Global ", "O30.C3.bad", "global"), ("@C3.bad:local", "@C3.bad", "local"), ("C3.bad:C5", "C3.bad:C5", null), ("global", "global", null), ("", "", (string?)null) })
            Equal(SolveFind.Read(text), (name, view), text);
        string own = Repo(K2FindOwn), turn = own[own.IndexOf("private bool Turn(AdapterSeat seat, string? view)", StringComparison.Ordinal)..];
        K2P4InOrder(turn, "the views", "if (view == ViewPresets.Local) D02.ShellLocal.Aim();", "return view == ViewPresets.Global &&", "!Toward(seat, cell);", "internal bool Toward(AdapterSeat seat, int cell)", "return false;", "if (D02.ShellHopf.Drawn != D02.ShellHopf.Chain) return Bring(seat, tables.Core, cell);", "camera.Q", "camera.Dirty = true;", "core.SeenCell(cell, pane.View)", "SolveFind.Into(at)", "pan.Move(HostLibrary.View,", "return at.X + by.X is >= 0 and <= 1 && at.Y + by.Y is >= 0 and <= 1;");
        Equal(Regex.Matches(own, @"Camera|Aim\(|\.Dirty").Count, 3, "a view is turned elsewhere too"); Equal(Regex.Matches(own, @"[^ ]Turn\(|!Turn\(").Count, 1, "it turns more than once");
        // Global comes to the cell the shortest way: a rotation that has the cell in front, and none when it is there.
        CorePlaces core = StripPlaces.Load(System.IO.Path.Combine(Root, "assets")).Core; double[] q = Enumerable.Range(0, 16).Select(i => i % 5 == 0 ? 1.0 : 0).ToArray();
        double[] Seen(double[] by, double[] pole) => Enumerable.Range(0, 4).Select(row => Enumerable.Range(0, 4).Sum(k => by[row * 4 + k] * pole[k])).ToArray();
        void Near(IEnumerable<double> a, IEnumerable<double> b, string what) => Check(a.Zip(b).All(two => Math.Abs(two.First - two.Second) < 1e-9), what);
        foreach (int cell in new[] { 0, 17, 311, 599 })
        {
            double[] pole = core.CellCentre(cell); q = SolveFind.Toward(q, pole); Near(Seen(q, pole), new[] { 0.0, 0, 0, 1 }, $"cell {cell} is not in front"); Near(SolveFind.Toward(q, pole), q, "it turns on although the cell is in front");
            for (int a = 0; a < 4; a++) Near(Enumerable.Range(0, 4).Select(b => Enumerable.Range(0, 4).Sum(k => q[a * 4 + k] * q[b * 4 + k])), Enumerable.Range(0, 4).Select(b => a == b ? 1.0 : 0), "the camera is no rotation");
        }
        // Eleven plays, M5: in a chart that does not turn, a cell outside the pane is moved into it, and one that stands well inside stays.
        CoreView flat = CoreView.Default(1.1) with { Chart = (at, _) => (at / 50.0 - 6, 3 - at / 100.0, 0) }; int outside = 0;
        foreach (int cell in Enumerable.Range(0, 600))
        {
            SeenPoint before = core.SeenCell(cell, flat); (double x, double y) = SolveFind.Into(before); SeenPoint after = core.SeenCell(cell, flat with { PanX = x, PanY = y });
            if (before.Kind == PlaceKind.Outside) outside++;
            Check(after is { Kind: PlaceKind.Placed, X: > .1499 and < .8501, Y: > .1499 and < .8501 }, $"cell {cell} stays outside"); Equal((x, y) == (0, 0), before is { X: >= .15 and <= .85, Y: >= .15 and <= .85 }, $"cell {cell} is moved for nothing");
        }
        Check(outside is > 100 and < 500, $"{outside} cells are outside");
    }

    // Never: with Jumble on, a piece off the lattice gets a cell.
    private static void K2FindOffTheLatticeHasNoCell()
    {
        string asked = JsonNode.Parse(K2ReadCase("find off the lattice").Request)!["text"]!.GetValue<string>(); Found off = K2FindTold("find off the lattice", asked);
        Equal((off.Kind, off.Slots, off.Cell), ("piece", (IReadOnlyList<int>?)null, (int?)null)); Check(off.Home.Count > 0, "it has no home");
        Equal(off.Line, $"{off.Name}: off the lattice, so it has no cell. Home of {off.Name}: {CapNaming.Cell(PiecePlace.CellOf(off.Home[0]))}");
    }

    // Never: a frame waits while the host makes its names. The window asks again, and says so when no answer comes.
    private static void K2FindWaitsForTheNames()
    {
        string pending = K2ReadCase("find piece").Answer; JsonNode wait = JsonNode.Parse(pending)!; wait["value"] = new JsonObject { ["pending"] = true };
        Check(Found.Asked("O30.C1.bad").Read(wait.ToJsonString(), K2ReadCase("find piece").Present) is SolveTold<Tuple<Found?>> { Value.Item1: null }, "the wait is not read");
        SolveFind find = K2FindOpen("O30.C1.bad"); int asked = 0; (string Text, bool Refused)? Step() => find.Step((_, _) => { asked++; return K2FindSays(null); }, (_, _) => throw new Exception("nothing is found yet"));
        for (int step = 1; step < SolveFind.Patience; step++) Equal(Step(), null); Equal(Step(), ("the session gives no answer", true)); Equal(asked, SolveFind.Patience); Equal(Step(), null); Equal(asked, SolveFind.Patience, "it asks on");
        K2P4InOrder(Repo(K2FindOwn), "a step", "if (!D02.ShellTurn.Runs && !seat.Waits() && D02.ShellMotion.Posted + D02.ShellMotion.Keys.Count == 0) Try(seat);");
    }

    // The palette asks for the name in the live window; the sample keeps its form, and an example names no object.
    private static void K2FindThePaletteAsksForAName()
    {
        ArgumentForm form = LiveArguments.Form("object.locate") ?? throw new Exception("the row asks for nothing"); PaletteModel model = D03RunFixPalette(true); model.Forms = LiveArguments.Form;
        Check(model.Lacks(model.Rows("").First(row => row.Command == Found.Row && row.Argument == null)), "the row runs without a name"); Equal(LiveArguments.Form("orbit.switch"), null);
        foreach (string name in new[] { "O30.C3.bad", "@O30.C3.bad", "C3.bad", "c600.0" }) Equal(ArgumentReader.Read(ArgumentReader.ObjectName, name), name);
        foreach (string name in new[] { form.Example, "C3", "O30", "bad", "pc1372", "C3.", "C3.b-d", "" }) Equal(ArgumentReader.Read(ArgumentReader.ObjectName, name), null, name);
        Equal(SampleArguments.Form(Found.Row)?.Example, "pc####", "the sample's form"); Check(!Regex.IsMatch(Found.Form + form.Example, "[0-9]"), "the form names an object");
        TypedCall call = CallLine.Read("> object.locate O30.C3.bad global", LabRegistry())!; Equal((call.Command, SolveFind.Read(call.Argument)), ("object.locate", ("O30.C3.bad", "global")));
    }

    // Never: a layer is counted that the solver did not ask for, or typing one counts, applies or turns anything. The number and the
    // filter are the host's, by the ref that the host gives.
    private static void K2FindALayerIsCountedByTheHost()
    {
        var host = new K2P5Host(); var panel = new SolveFilter(); panel.Follow(host, 2); host.Answers = row => K2P5Answered(row == "filter.preview" ? "preview, sent" : "preset, sent");
        void Layer(int depth) => panel.Place(host, FilterSentence.WhereWord, "layer", depth, false); string no = panel.NoLayer!; panel.CountLayer(host); Equal(panel.Problem, no); Layer(2); Equal(panel.Problem, SolveFilter.NoCell);
        for (int i = 0; i < 5; i++) panel.Follow(host, 2); Equal(host.Sent.Count + host.Prepared.Count + host.Masked.Count(one => !one.Contains("applied", StringComparison.Ordinal)), 0, "typing a layer asks the host");
        panel.SetCell("C601"); Layer(2); Check(panel.Problem == CapNaming.BadCap && host.Sent.Count == 0, "a cell that is none is sent"); panel.SetCell("C3"); Layer(2); Layer(2);
        Equal((host.Sent[0].Row, host.Sent[0].Args), ("structure.layer", """{"cell":2,"layer":2}""")); for (int i = 0; i < 5; i++) panel.Follow(host, 2); Equal(host.Sent.Count, 1, "something is counted before the layer is there");
        // The draft that stands there too is not what was asked for.
        void Ready(int cell, int layer) { host.Goes("staged"); host.State["layer"] = new JsonObject { ["predicate"] = new JsonObject { ["id"] = "layer/1" }, ["cell"] = cell, ["layer"] = layer }; }
        Ready(2, 2); panel.Received(K2P5Receipt("preset, ended")); panel.Follow(host, 2); Equal(host.Sent[1].Row, "filter.preview"); Equal(JsonNode.Parse(host.Sent[1].Args)!["predicate"]!.ToJsonString(), """{"id":"layer/1"}"""); Equal(panel.AskedText, "layer(C3, L2)");
        // Another layer than that one is not counted for it, and a preset after it is the draft again.
        host.Sent.Clear(); Layer(3); Equal(panel.AskedText, null); Ready(2, 2); panel.Received(K2P5Receipt("preset, ended")); panel.Follow(host, 2); Equal((host.Sent.Count, panel.Problem), (1, SolveFilter.Late));
        host.Sent.Clear(); panel.Only(30); panel.Preset(host, "orbit"); Ready(2, 3); panel.Received(K2P5Receipt("preset, ended")); panel.Follow(host, 2); Equal(JsonNode.Parse(host.Sent[1].Args)!["predicate"]!.ToJsonString(), K2P5Real("staged")["draft"]!["predicate"]!.ToJsonString());
        panel.Forget(); Equal((panel.Cell, panel.Sentence.Text), ("", "all"), "the layer goes into another solve");
        string view = Read("app/Chrome/Ui/FilterSentenceView.cs"); Check(view.Contains("with the pieces that are there now", StringComparison.Ordinal) && Repo("renderer/shell/project/D02/ShellFilter.cs").Contains("home_layer(C##, L#)", StringComparison.Ordinal), "the control does not say which places it means");
    }

    // Run 2: the private record of a unit hears of a found piece when a view comes to show it, once for each revision, and of no other.
    private static void K2FindTheRecordHearsOfEachViewOnce()
    {
        var sight = new FoundSight(); int both = FoundSight.Global | FoundSight.Local;
        bool[] Steps(params (ulong Now, int Views)[] steps) => steps.Select(at => sight.Step(at.Now, at.Views)).ToArray();
        Sequence(Steps((1, both)), new[] { false }, "a piece that nobody asked for"); sight.Follow(7);
        Sequence(Steps((0, both), (1, 0), (1, FoundSight.Local), (1, FoundSight.Local), (1, both), (1, FoundSight.Global), (1, both), (2, both), (2, both), (3, 0)), new[] { false, false, true, false, true, false, false, true, false, false });
        sight.Follow(7); Sequence(Steps((2, both)), new[] { true }, "a second press on its name is not told"); sight.Follow(null); Sequence(Steps((4, both)), new[] { false }, "it is told after it was let go");
        Equal(FoundSight.Told(177119, 177118, both), 177119ul | 177118ul << 20 | 3ul << 40);
        // A place has the number of its own piece, whichever piece stands there.
        PiecePlace piece = new(5, 1, false, K2FindTold("find piece", "O30.C1.bad").Home, K2FindTold("find piece", "O30.C1.bad").Slots); Found place = K2FindTold("find place", "@O30.C1.bad");
        Equal((CoreModel.PlaceOf(place.Slots!), CoreModel.PlaceOf([])), ((int?)place.Id, (int?)null)); Check(CoreModel.PlaceOf(piece.Slots!) is { } at && at != place.Id, "the piece is told where it belongs, not where it is");
        // Only a press on its name starts it, only while a record is kept, and it ends with another selection.
        string own = Repo(K2FindOwn); K2P4InOrder(own, "the press", "Clicked();\n        seat.Evidence?.Invoke(13, 0, 0);", "_sight.Follow(null);", "_find.Ask(argument, _field?.Text);", "if (_sight.Piece != null) Sight(seat);", "?.Piece != (uint?)_sight.Piece) { _sight.Follow(null); return; }", "place.Revision != _adopted", "seat.Evidence?.Invoke(14, (long)_adopted, FoundSight.Told(place.Piece, at, views));", "if (seat.Evidence != null && found.Kind == \"piece\") _sight.Follow(found.Id);");
        Check(Repo("renderer/shell/project/Shell.Results.cs").Contains("if (_evidence is { } record) seat = seat with { Evidence = record.Evidence };", StringComparison.Ordinal), "the finder has no record");
    }

    // The window's side, which needs Godot, by its source.
    private static void K2FindTheWindowKeepsToTheRules()
    {
        string own = Repo(K2FindOwn); Check(Repo("renderer/shell/project/ShellAdapters.cs").Contains(", Find", StringComparison.Ordinal), "the package has no seat");
        // The field stands only while nothing is selected, and opens the unified finder carrying what was typed.
        K2P4InOrder(own, "the field", "\"Find (Ctrl+K)\"", "PlainField.Asks(field, (text, byKeyboard) => OpenUnified(seat, text, byKeyboard));", "field.Visible = strip.Model.Piece == null;", "field.MinimumSizeChanged += () => strip.Tools.CustomMinimumSize", "strip.Tools.AddChild(field);");
        // A place ends with the next click, and Local frames its cell only while no piece is selected.
        K2P4InOrder(own, "a step", "public void Step(ulong adopted)", "Clicked();", "Ring(seat);", "if (D02.ShellPick.Clicks != _clicks) { _find.Drop();"); Check(Repo("renderer/shell/project/D02/ShellLocal.cs").Contains("ShellPick.Selection is not { } picked ? ShellAdapters.Find.Cell", StringComparison.Ordinal), "Local does not frame a found place");
        // Off and in the sample it is not there, and a solve that is closed or another one takes it along.
        foreach (string line in new[] { "if (ShellChrome.SampleOn || seat.Library is null || seat.Host == IntPtr.Zero) return;", "seat.Feed.Received += _find.Take;", "seat.Feed.Closed += _find.Close;", "seat.Feed.Received -= _find.Take;", "seat.Feed.Closed -= _find.Close;" }) Check(own.Contains(line, StringComparison.Ordinal), line);
    }
}
