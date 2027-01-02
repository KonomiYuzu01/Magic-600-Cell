using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// K2 W3: the marks on the pieces that are left when only the colours are restored (LeftPieces.cs, ShellAdapters.Left.cs). The first six
// tests are the rules of the package's "Must never happen", by their names there.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2LeftTests() => new Action[]
    {
        K2LeftNeverMarksHomeOrEarlierState,
        K2LeftOrderIsPieceNumbersOnly,
        K2LeftOnlyMomentShowsByItself,
        K2LeftUnknownSaysNothing,
        K2LeftMarksChangeNothingElse,
        K2LeftNeverWaitsOrPagesWhileHidden,
        K2LeftAnotherPictureHasNoMarks,
        K2LeftAnotherSolveInTheSameOpeningEndsThem,
        K2LeftAPageThatFailedIsReadAgain,
        K2LeftTheHomeOfThePieceThatIsPointedAt,
        K2LeftTheLineKeepsItsPlace,
        K2LeftTheSpotsAreTheStrips,
        K2LeftTheRowSaysWhyNot,
    }.Select(run => (run.Method.Name, run));

    private const string K2LeftModel = "tools/looklab/app/Chrome/Model/LeftPieces.cs", K2LeftAdapter = "renderer/shell/project/ShellAdapters.Left.cs";

    // The host's answers of solve.completion, as readings.rs writes them, and a window of two views in which place p stands at (p, view).
    private sealed class K2LeftHost : ISolveReader
    {
        public string Opening = "o1", Session = "s1", Mode = "jumble_off";
        public long State = 1, Workspace, Solve = 3, Order = 10;
        public ulong Revision = 1;
        public bool? Complete = false, Colours = true;
        public bool Unknown, Fails;
        public long? Says;
        public Action<JsonObject>? Spoils;
        public Action? Meanwhile;
        public List<LeftPiece> Away = new() { new(10, 0, 20, "moved"), new(20, 0, 10, "moved"), new(30, 1, 30, "turned") };
        public readonly List<(int Limit, int? After)> Asked = new();
        public readonly HashSet<(int Pane, int Place)> Unseen = new();
        public int Spots;

        private JsonObject Revised => new() { ["session"] = Session, ["epoch"] = 1, ["identity"] = "full", ["mode"] = Mode, ["head"] = "e" + State, ["state"] = State, ["workspace"] = Workspace, ["protection"] = 0, ["digest"] = "d" + State };
        private JsonObject Reading => new() { ["epoch"] = 1, ["order"] = State * 1000 + Workspace, ["session"] = Session };
        public SolveMoment Now => SolveMoment.Of(Opening, Revised.ToJsonString())!;
        public CommandReceipt Receipt() => new K2MacHost().Receipt(CommandOutcome.Committed, null) with { Moment = Now, EngineRevision = Revision };
        public CommandReceipt Turn(params LeftPiece[] away) { State++; Order++; Revision++; if (away.Length > 0) Away = away.ToList(); return Receipt(); }
        public CommandReceipt Writes() { Workspace++; Order++; return Receipt(); }
        public SolveEvent Event(SolveKind kind = SolveKind.ColoursRestored) => new($"{Session}:{Order}:{kind}", kind, Now, Order, Revision) { Left = Away.Count };
        public (double, double)? Spot(int pane, int place) { Spots++; return Unseen.Contains((pane, place)) ? null : (place, pane); }

        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
        {
            JsonNode asked = JsonNode.Parse(request.Json)!;
            int limit = (int)asked["limit"]!; int? after = (int?)asked["after"];
            Asked.Add((limit, after));
            Action? meanwhile = Meanwhile; Meanwhile = null; meanwhile?.Invoke();
            if (Fails) return request.Failed("the host is busy");
            bool stale = after != null && !JsonNode.DeepEquals(asked["at"], Reading);
            LeftPiece[] page = Unknown ? [] : Away.Where(one => one.Piece > (after ?? -1)).Take(limit).ToArray();
            var value = new JsonObject
            {
                ["facts"] = Unknown ? null : new JsonObject { ["complete"] = Complete, ["colours_restored"] = Colours, ["left"] = Says ?? Away.Count },
                ["solve"] = new JsonObject { ["entry"] = Solve, ["start"] = "mixed", ["practice"] = false }, ["moments"] = new JsonArray(),
                ["pieces"] = new JsonArray(page.Select(one => (JsonNode)new JsonObject { ["piece"] = one.Piece, ["orbit"] = one.Orbit, ["stands"] = one.Stands, ["issue"] = one.Issue }).ToArray()),
                ["next"] = page.Length > 0 && Away[^1].Piece > page[^1].Piece ? page[^1].Piece : null,
            };
            Spoils?.Invoke(value);
            return request.Read(new JsonObject
            {
                ["version"] = 1, ["read"] = "solve.completion", ["request"] = asked.DeepClone(), ["opening"] = Opening, ["revision"] = Revised, ["reading"] = Reading,
                ["refused"] = stale ? new JsonObject { ["code"] = SolveRequests.Stale, ["message"] = "stale" } : null, ["value"] = stale ? null : value,
            }.ToJsonString(), present);
        }
    }

    // Some steps of the window, each with its reading and with the picture of the newest state.
    private static void K2LeftSteps(LeftPieces left, K2LeftHost host, int steps = 4, int? pointed = null, int? chosen = null)
    {
        for (int i = 0; i < steps; i++) { left.Step(host, false); left.Place(left.Drawn(host.Revision), 1, 2, host.Spot, pointed, chosen); }
    }

    private static (LeftPieces Left, K2LeftHost Host) K2LeftShown(int page = 2, IEnumerable<LeftPiece>? away = null)
    {
        var host = new K2LeftHost(); var left = new LeftPieces(page);
        if (away != null) host.Away = away.ToList();
        left.Take(host.Receipt());
        Check(left.Show(host.Event(), true, false), "the moment shows nothing");
        K2LeftSteps(left, host, 2 + host.Away.Count / page);
        return (left, host);
    }

    private static int[] K2LeftMarked(LeftPieces left) => left.Picture.Pieces.Select(mark => mark.Piece).Distinct().ToArray();
    private static LeftPiece[] K2LeftMany(int count) => Enumerable.Range(1, count).Select(i => new LeftPiece(i * 2, 0, i * 2 + 1, "moved")).ToArray();

    // 1. A mark stands on a piece that is at home, or on a piece of an earlier state, after a turn, an undo, a jump or another solve.
    private static void K2LeftNeverMarksHomeOrEarlierState()
    {
        var (left, host) = K2LeftShown();
        Sequence(left.Picture.Pieces, new LeftMark[] { new(10, 20, 0, false), new(10, 20, 1, false), new(20, 10, 0, false), new(20, 10, 1, false), new(30, 30, 0, false), new(30, 30, 1, false) }, "each piece is marked where it stands");
        // A turn, its undo and a jump: nothing of the earlier state stays for one step, also before the host was asked.
        foreach (LeftPiece[] away in new[] { new LeftPiece[] { new(10, 0, 20, "moved"), new(20, 0, 10, "moved") }, [new(10, 0, 20, "moved"), new(20, 0, 10, "moved"), new(30, 1, 30, "turned")], [new(40, 2, 41, "moved"), new(41, 2, 40, "moved")] })
        {
            left.Take(host.Turn(away));
            Equal((left.Pieces, left.Picture, left.Line), (null, LeftPicture.None, ""), "the earlier state's marks stay");
            left.Place(left.Drawn(host.Revision), 1, 2, host.Spot, null, null);
            Equal(left.Picture, LeftPicture.None);
            K2LeftSteps(left, host);
            Sequence(K2LeftMarked(left), away.Select(one => one.Piece), "the marks do not follow");
            Check(left.Picture.Pieces.All(mark => mark.X == away.First(one => one.Piece == mark.Piece).Stands), "a mark stands where the piece was");
        }
        // The answer to a question that a turn overtook is not taken.
        left.Take(host.Turn());
        host.Meanwhile = () => left.Take(host.Turn(new LeftPiece(50, 3, 51, "moved"), new LeftPiece(51, 3, 50, "moved")));
        left.Step(host, false);
        Equal(left.Pieces, null);
        K2LeftSteps(left, host);
        Sequence(K2LeftMarked(left), new[] { 50, 51 });
        // Whole, no colours any more, another solve: they end, and a state in which they could stand again does not bring them back.
        foreach (Action<K2LeftHost> end in new Action<K2LeftHost>[] { h => (h.Complete, h.Says) = (true, 0), h => h.Colours = false, h => { h.Opening = "o2"; h.Session = "s2"; } })
        {
            (left, host) = K2LeftShown();
            end(host); left.Take(host.Turn());
            Equal(left.Picture, LeftPicture.None);
            K2LeftSteps(left, host);
            Equal((left.Shown, left.Pieces, left.Line), (false, null, null), "they go on behind their end");
            (host.Complete, host.Colours, host.Says) = (false, true, null); left.Take(host.Turn()); K2LeftSteps(left, host);
            Equal((left.Shown, left.Picture), (false, LeftPicture.None), "they come back by themselves");
        }
        (left, host) = K2LeftShown(); left.Close();
        Equal((left.Shown, left.Pieces, left.Picture, left.Line), (false, null, LeftPicture.None, null), "a closed solve keeps its marks");
        // An answer with a piece that is at home, or with another number of pieces than the host counts, is no answer.
        foreach (Action<JsonObject> spoil in new Action<JsonObject>[]
        {
            value => value["pieces"]![0]!["stands"] = 10, value => value["pieces"]![0]!["issue"] = "home", value => value["facts"]!["left"] = 99,
            value => value["pieces"]![0]!["issue"] = "turned", value => value["pieces"]![0]!["stands"] = CorePlaces.Pieces,
        })
        {
            host = new K2LeftHost { Spoils = spoil }; left = new LeftPieces(10);
            left.Take(host.Receipt()); left.Show(host.Event(), true, false); K2LeftSteps(left, host);
            Equal((left.Pieces, left.Picture), (null, LeftPicture.None), "a wrong answer is taken");
        }
        // A piece off the lattice is counted and marked nowhere.
        (left, host) = K2LeftShown(10, new LeftPiece[] { new(10, 0, null, "off_lattice"), new(20, 0, 21, "moved") });
        Sequence(K2LeftMarked(left), new[] { 20 }); Equal(left.Line, "2 left");
    }

    // 2. The program chooses: a piece to begin with, an order that ranks, a turn or a macro. The order is the pieces' own numbers.
    private static void K2LeftOrderIsPieceNumbersOnly()
    {
        // The host's own recorded answer.
        LeftPage real = K2ReadTold("completion", LeftPage.Request(2));
        Equal((real.Complete, real.Colours, real.Left, real.Next), (false, false, 8892L, 2));
        Sequence(real.Pieces, new[] { new LeftPiece(1, 0, 437, "moved"), new LeftPiece(2, 0, 5, "moved") });
        // Of more than 200, those in sight, from the lowest number on, and the line says how many.
        var (left, host) = K2LeftShown(100, K2LeftMany(250));
        for (int i = 1; i <= 10; i++) { host.Unseen.Add((0, i * 2 + 1)); host.Unseen.Add((1, i * 2 + 1)); }
        for (int i = 11; i <= 20; i++) host.Unseen.Add((1, i * 2 + 1));
        left.Place(true, 2, 2, host.Spot, null, null);
        Sequence(K2LeftMarked(left), Enumerable.Range(11, 200).Select(i => i * 2), "another order, or pieces out of sight");
        Equal(left.Line, "200 of 250 marked");
        host.Unseen.UnionWith(Enumerable.Range(1, 240).SelectMany(i => new[] { (0, i * 2 + 1), (1, i * 2 + 1) })); left.Place(true, 3, 2, host.Spot, null, null);
        Equal((left.Line, K2LeftMarked(left).Length), ("10 of 250 marked", 10), "it says more than it marks");
        // 200 are all marked, and a piece out of sight is still counted as left.
        (left, host) = K2LeftShown(100, K2LeftMany(200)); host.Unseen.UnionWith(new[] { (0, 3), (1, 3) }); left.Place(true, 2, 2, host.Spot, null, null);
        Equal((left.Line, K2LeftMarked(left).Length), ("200 left", 199));
        // A page in another order is no answer.
        host = new K2LeftHost { Spoils = value => { JsonNode last = value["pieces"]![2]!; value["pieces"]!.AsArray().RemoveAt(2); value["pieces"]!.AsArray().Insert(0, last); } };
        left = new LeftPieces(10); left.Take(host.Receipt()); left.Show(host.Event(), true, false); K2LeftSteps(left, host);
        Equal(left.Pieces, null, "another order is taken");
        string sources = Repo(K2LeftModel) + Repo(K2LeftAdapter);
        Check(!Regex.IsMatch(sources, @"\b(OrderBy\w*|MinBy|MaxBy)\b|\.(Order|Sort|Reverse|Max|Min)\(|""[^""\n]*\b(macro|twist|operation)\."), "it sorts, or names a macro or a turn");
    }

    // 3. The marks come by themselves at a new solve, a reset, an import or in a practice copy.
    private static void K2LeftOnlyMomentShowsByItself()
    {
        var host = new K2LeftHost(); var left = new LeftPieces(10);
        // The host's numbers alone show nothing, whatever brought the solve to them.
        for (int i = 0; i < 3; i++)
        {
            left.Take(host.Turn()); K2LeftSteps(left, host);
            Equal((left.Shown, left.Pieces, left.Line), (false, null, null), "they come without the moment");
        }
        Check(!left.Show(host.Event(), true, practice: true) && !left.Shown, "they come in a practice copy");
        foreach (SolveKind kind in Enum.GetValues<SolveKind>().Where(kind => kind != SolveKind.ColoursRestored)) Check(!left.Show(host.Event(kind), true, false) && !left.Shown, "they come at " + kind);
        Check(!left.Show(host.Event(), stands: false, false) && !left.Shown, "they come for a picture that is gone");
        SolveEvent old = host.Event(); left.Take(host.Turn());
        Check(!left.Show(old, true, false) && !left.Show(old with { Of = null }, true, false) && !left.Shown, "they come for an earlier state");
        // The moment shows them, once. Hidden they stay hidden, through turns and the same moment, until the next one.
        SolveEvent moment = host.Event();
        Check(left.Show(moment, true, false) && left.Shown, "the moment shows nothing"); K2LeftSteps(left, host); Equal(left.Line, "3 left");
        Check(left.Toggle() && !left.Shown, "they cannot be hidden"); Equal((left.Line, left.Place(true, 1, 2, host.Spot, null, null), left.Picture), (null, true, LeftPicture.None), "hidden marks stand");
        Check(!left.Show(moment, true, false), "the same moment shows them again");
        left.Take(host.Turn()); K2LeftSteps(left, host); Equal((left.Shown, left.Picture), (false, LeftPicture.None), "a turn shows them again");
        Check(left.Show(host.Event(), true, false) && left.Shown, "the next moment shows nothing");
    }

    // 4. "0 left" is said while the host does not know.
    private static void K2LeftUnknownSaysNothing()
    {
        foreach (K2LeftHost host in new[] { new K2LeftHost { Unknown = true }, new K2LeftHost { Fails = true }, new K2LeftHost { Spoils = value => ((JsonObject)value["facts"]!).Remove("left") } })
        {
            var left = new LeftPieces(10); left.Take(host.Receipt());
            left.Step(host, false); Equal((left.Line, left.Unavailable, left.Toggle()), (null, SolveRail.NotKnown, false), "it knows what the host does not say");
            left.Show(host.Event(), true, false); K2LeftSteps(left, host);
            Check(left.Line is null or "", "it says " + left.Line); Equal((left.Pieces, left.Picture), (null, LeftPicture.None));
            // Once the host knows, they stand.
            (host.Unknown, host.Fails, host.Spoils) = (false, false, null); left.Take(host.Writes()); K2LeftSteps(left, host);
            Equal(left.Line, "3 left", "an unknown number stays unknown");
        }
        // While the pages are read, no number of marked ones is said.
        var many = new K2LeftHost { Away = K2LeftMany(250).ToList() }; var part = new LeftPieces(100);
        part.Take(many.Receipt()); part.Show(many.Event(), true, false); Equal(part.Line, "");
        part.Step(many, false); Equal(part.Line, "250 left");
        // A receipt that does not say where the solve stands.
        part.Take(many.Receipt() with { Moment = null }); Equal((part.Pieces, part.Line, part.Shown), (null, "", true)); part.Step(many, false); Equal(part.Line, "");
        part.Take(many.Turn()); K2LeftSteps(part, many, 5); Equal(part.Line, "200 of 250 marked");
    }

    // 5. A selection, the Target, a role, a found piece or the draft changes because of the marks.
    private static void K2LeftMarksChangeNothingElse()
    {
        string model = Repo(K2LeftModel), adapter = Repo(K2LeftAdapter), all = Repo("renderer/shell/project/ShellAdapters.cs").Split("_all ??= new IShellAdapter[] {")[1].Split('}')[0];
        Check(Regex.IsMatch(all, @"\bLeft\b"), "nothing makes the marks");
        foreach (string part in new[] { "Strip", "Find", "Views" }) Check(all.IndexOf(part, StringComparison.Ordinal) < all.LastIndexOf("Left", StringComparison.Ordinal), "the marks of " + part + " come to lie beneath");
        // Nothing is sent, run or chosen, and of the other parts only the model's places and the stream of events are used.
        Check(!Regex.IsMatch(adapter + model, @"\.(Send|SendOn|Run|Invoke\w*|Execute|Prepare|Switched)\b\s*[(?]|ShellPick\.(Choose|Clear|Click|Point|Retire|DropClicks)"), "the marks act");
        Sequence(Regex.Matches(adapter, @"ShellAdapters\.(\w+)\.(\w+)").Select(use => use.Groups[1].Value + "." + use.Groups[2].Value).Distinct(), new[] { "Lifecycle.Events", "Lifecycle.Open", "Strip.Places", "Steps.Carried" }, "the marks use another part");
        // Under the strip's squares, Wanted's dot and the ring of a found place, in a form of their own, and no press ends on them.
        K2P4InOrder(adapter, "the marks lie beneath", "OnViews.AddChild(marks);", "OnViews.MoveChild(marks, 0);");
        Check(!Regex.IsMatch(adapter, @"\bDraw(Arc|Circle|Rect)\("), "a ring, a dot or a square"); Check(adapter.Contains("MouseFilterEnum.Ignore", StringComparison.Ordinal), "they take a press");
        Sequence(Regex.Matches(adapter, @"t\.C\(""([^""]+)""").Select(ink => ink.Groups[1].Value).Order(StringComparer.Ordinal), new[] { "severity.ok", "severity.warning", "window.background" });
        string chrome = Repo("renderer/shell/project/ShellChrome.cs"); Equal(Regex.Matches(chrome, @"\bLeftPieces\.Rows\b").Count, 2, "the row stands in the finder, as a row of the window");
    }

    // 6. A frame waits for a page of the answer, or pages are asked for while no marks are shown.
    private static void K2LeftNeverWaitsOrPagesWhileHidden()
    {
        var host = new K2LeftHost { Away = K2LeftMany(5).ToList() }; var left = new LeftPieces(2);
        left.Take(host.Receipt()); K2LeftSteps(left, host, 10);
        Sequence(host.Asked, new (int, int?)[] { (0, null) }, "a hidden list is read");
        host.Asked.Clear(); left.Show(host.Event(), true, false);
        for (int i = 0; i < 5; i++) left.Step(host, busy: true);
        Equal(host.Asked.Count, 0, "a reading ends the keys on their way");
        // One page a step, and none once all are there.
        var want = new (int, int?)[] { (2, null), (2, 4), (2, 8) };
        for (int i = 1; i <= 3; i++) { left.Step(host, false); Sequence(host.Asked, want.Take(i)); Equal(left.Pieces != null, i == 3); }
        K2LeftSteps(left, host, 5); Equal(host.Asked.Count, 3, "it asks for what it has");
        // Hidden in the midst of the pages, and shown again.
        left.Take(host.Turn()); host.Asked.Clear(); left.Step(host, false); left.Toggle(); K2LeftSteps(left, host, 5); Sequence(host.Asked, new (int, int?)[] { (2, null) }, "the pages go on");
        host.Asked.Clear(); Check(left.Toggle(), "not shown"); K2LeftSteps(left, host, 5); Sequence(host.Asked, want); Equal(K2LeftMarked(left).Length, 5);
        // A frame in which nothing changed places nothing and makes no picture; a move of a view, the pointer and the chosen piece do.
        LeftPicture stands = left.Picture; host.Spots = 0;
        for (int i = 0; i < 5; i++) Check(!left.Place(true, 1, 2, host.Spot, null, 999), "a still frame is placed again");
        Equal((host.Spots, ReferenceEquals(stands, left.Picture)), (0, true));
        Check(left.Place(true, 2, 2, host.Spot, null, null) && left.Place(true, 2, 2, host.Spot, 4, null) && left.Place(true, 2, 2, host.Spot, 4, 6), "a move is not followed");
        // The window's side: no reading ends a turn or a key, what it opens is followed before the answer is used, and the pointer's piece is of this picture.
        string adapter = Repo(K2LeftAdapter);
        Check(adapter.Contains("_model.Step(this, D02.ShellTurn.Runs || seat.Waits() || D02.ShellMotion.Posted + D02.ShellMotion.Keys.Count > 0);", StringComparison.Ordinal), "a reading ends the keys on their way");
        K2P4InOrder(adapter, "the answer of another solve", "library.SolveRead(seat.Host, request, present);", "return seat.Follow() ? request.Failed(SessionRows.OtherSession) : answer;");
        Check(adapter.Contains("HoverAtPointer is { } hover && hover.Revision == adopted ?", StringComparison.Ordinal), "the pointer's piece is of an earlier picture");
        Check(!Regex.IsMatch(Repo(K2LeftModel) + adapter, @"\b(Thread|Task|Wait|Sleep|GetAwaiter|while \(_)\b"), "a frame waits");
    }

    // The turn is answered before its picture comes, and the core may draw the same state anew under a later number.
    private static void K2LeftAnotherPictureHasNoMarks()
    {
        var (left, host) = K2LeftShown(); ulong before = host.Revision;
        left.Take(host.Turn(new LeftPiece(40, 2, 41, "moved"), new LeftPiece(41, 2, 40, "moved")));
        for (int i = 0; i < 4; i++) left.Step(host, false);
        Check(left.Pieces != null && !left.Drawn(before), "the new marks stand in the earlier picture");
        left.Place(left.Drawn(before), 1, 2, host.Spot, null, null); Equal(left.Picture, LeftPicture.None);
        Check(left.Drawn(host.Revision), "the picture of the state has no marks"); left.Place(true, 1, 2, host.Spot, null, null); Sequence(K2LeftMarked(left), new[] { 40, 41 });
        Equal((left.Drawn(host.Revision + 1), left.Drawn(host.Revision + 1)), (false, true), "a picture that no receipt tells of");
        // A write to the workspace moves nothing: the marks stand on.
        LeftPicture stands = left.Picture; left.Take(host.Writes()); left.Place(left.Drawn(host.Revision), 1, 2, host.Spot, null, null);
        Check(ReferenceEquals(stands, left.Picture) && left.Pieces != null, "the marks go at a write that moves nothing");
        // What a preview leads to is no picture of the state either.
        string adapter = Repo(K2LeftAdapter), elsewhere = adapter.Split("private static bool Elsewhere(ulong adopted) =>")[1].Split(';')[0];
        K2P4InOrder(adapter, "a picture with pieces elsewhere", "var drawn = _model.Drawn(adopted) && _model.Pieces != null && !Elsewhere(adopted);", "_model.Place(drawn,");
        foreach (string way in new[] { "ShellTurn.Runs", "ShellPreview.Pair is { Picks: PairPicks.Piece }", "Steps.Carried is not null", "ShellSlice.MovingAt(adopted) is not null" }) Check(elsewhere.Contains(way, StringComparison.Ordinal), "the marks stand over " + way);
        // These are all that draw a turn. Another one that comes has to be asked about there too.
        string[] Who(string call) => System.IO.Directory.GetFiles(System.IO.Path.Combine(Root!, "renderer/shell/project"), "*.cs", System.IO.SearchOption.AllDirectories)
            .Where(path => System.IO.File.ReadAllText(path).Contains(call, StringComparison.Ordinal)).Select(path => System.IO.Path.GetFileName(path)).Order(StringComparer.Ordinal).ToArray();
        Sequence(Who("ibrary.SetTransform("), new[] { "ShellAdapters.Steps.cs", "ShellTurn.cs" }, "another part draws a turn"); Sequence(Who("ShellTurn.Preview(library"), new[] { "ShellSlice.cs" }, "another part lays a turn on");
        // Jumble on is another state.
        host.Mode = "jumble_on"; left.Take(host.Receipt()); Equal((left.Pieces, left.Picture), (null, LeftPicture.None), "the marks of the other puzzle stay");
    }

    // An import, a reset and a scramble begin another solve in the same opening, and an undo goes back to the one before.
    private static void K2LeftAnotherSolveInTheSameOpeningEndsThem()
    {
        foreach (long begins in new long[] { 1, 11 })
        {
            var (left, host) = K2LeftShown(); host.Solve = begins; left.Take(host.Turn()); K2LeftSteps(left, host);
            Equal((left.Shown, left.Picture, left.Line), (false, LeftPicture.None, null), "the marks go over to another solve");
            Check(left.Toggle(), "they cannot be shown there"); K2LeftSteps(left, host); left.Take(host.Turn()); K2LeftSteps(left, host); Equal(left.Line, "3 left", "its own turns end them");
        }
        // The import came before the first reading since the moment.
        var late = new K2LeftHost(); var marks = new LeftPieces(10); marks.Take(late.Receipt()); marks.Show(late.Event(), true, false);
        late.Turn(); late.Solve = late.Order; marks.Take(late.Receipt()); K2LeftSteps(marks, late); Equal(marks.Shown, false, "the moment shows the marks of an import");
    }

    // The host refuses a page of an earlier reading. Its receipt comes, and the pages are read again from the first one.
    private static void K2LeftAPageThatFailedIsReadAgain()
    {
        var host = new K2LeftHost { Away = K2LeftMany(5).ToList() }; var left = new LeftPieces(2); left.Take(host.Receipt()); left.Show(host.Event(), true, false);
        left.Step(host, false); CommandReceipt write = host.Writes(); left.Step(host, false); host.Asked.Clear();
        K2LeftSteps(left, host, 5); Equal(host.Asked.Count, 0, "it asks in each frame"); Equal((left.Pieces, left.Line), (null, "5 left"));
        left.Take(write); K2LeftSteps(left, host, 5); Equal((left.Pieces?.Count, host.Asked[0]), (5, (2, (int?)null)), "the marks never come");
        // The same where the receipt comes first, and where nothing but another receipt of the same state comes.
        left.Take(host.Turn()); left.Step(host, false); left.Take(host.Writes()); K2LeftSteps(left, host, 5); Equal(left.Pieces?.Count, 5);
        left.Take(host.Turn()); host.Fails = true; K2LeftSteps(left, host, 3); host.Fails = false; left.Take(host.Receipt()); K2LeftSteps(left, host, 5); Equal(left.Pieces?.Count, 5);
        // The reading that failed was the one before the moment.
        host = new K2LeftHost { Fails = true }; left = new LeftPieces(2); left.Take(host.Receipt()); left.Step(host, false); host.Fails = false;
        left.Show(host.Event(), true, false); K2LeftSteps(left, host); Equal(left.Line, "3 left", "the moment waits for another receipt");
    }

    // W3.1 and W3.2: what is pointed at and what is chosen is stressed, and one piece shows its home, with a line where one view shows both.
    private static void K2LeftTheHomeOfThePieceThatIsPointedAt()
    {
        var (left, host) = K2LeftShown();
        Equal((left.Picture.Homes.Count, left.Picture.Links.Count), (0, 0), "a home that nobody asked for");
        void Look(int? pointed, int? chosen) => left.Place(true, 1, 2, host.Spot, pointed, chosen);
        int[] Stressed() => left.Picture.Pieces.Where(mark => mark.Stressed).Select(mark => mark.Piece).Distinct().ToArray();
        Look(10, null); Sequence(Stressed(), new[] { 10 }); Sequence(left.Picture.Homes, new (double, double)[] { (10, 0), (10, 1) }); Sequence(left.Picture.Links, new LeftLink[] { new(20, 0, 10, 0), new(20, 1, 10, 1) });
        Look(10, 20); Sequence(Stressed(), new[] { 10, 20 }, "the chosen one is not stressed"); Sequence(left.Picture.Homes, new (double, double)[] { (10, 0), (10, 1) }, "the pointer comes first");
        Look(11, 20); Sequence(left.Picture.Homes, new (double, double)[] { (20, 0), (20, 1) }, "a piece at home hides the chosen one");
        Look(11, 12); Equal((Stressed().Length, left.Picture.Homes.Count), (0, 0), "a piece at home has marks");
        // Turned in its own place: a home and no line. Out of sight in one view: no line there.
        Look(30, null); Equal((left.Picture.Homes.Count, left.Picture.Links.Count), (2, 0));
        host.Unseen.Add((1, 20)); Look(10, null); Sequence(left.Picture.Links, new LeftLink[] { new(20, 0, 10, 0) }); Equal(left.Picture.Homes.Count, 2);
        // Of many, one behind the last marked piece has its own mark while it is chosen, and the count stays.
        (left, host) = K2LeftShown(100, K2LeftMany(250)); left.Place(true, 1, 2, host.Spot, null, 490);
        Equal((K2LeftMarked(left).Length, Stressed().Single(), left.Line), (201, 490, "200 of 250 marked"));
        left.Place(true, 1, 2, host.Spot, 10, null); Equal((K2LeftMarked(left).Length, left.Picture.Pieces.Count), (200, 400), "a mark stands twice");
    }

    // A line that came and went with each turn would change the size of the views.
    private static void K2LeftTheLineKeepsItsPlace()
    {
        var (left, host) = K2LeftShown(); Equal(left.Line, "3 left");
        left.Take(host.Turn()); Equal(left.Line, ""); left.Step(host, false); Equal(left.Line, "3 left");
        left.Toggle(); Equal(left.Line, null);
        string adapter = Repo(K2LeftAdapter); Check(adapter.Contains("keep: _line != null)", StringComparison.Ordinal), "the line goes at each turn");
        // A new colour writes it again whatever it says, so no line stays behind that the model ended.
        K2P4InOrder(adapter, "a new look", "private void Recolour()", "Say(seat);"); Check(Regex.Matches(adapter, @"Recolour;").Count == 4, "the look is not followed");
    }

    // The same places as the strip's marks, on the real model, in Global and in a framed Local.
    private static void K2LeftTheSpotsAreTheStrips()
    {
        StripPlaces tables = P5Tables.Value; var spots = new LeftSpots(tables);
        CoreView global = CoreView.Default(1.5), local = global with { FocusPole = tables.Core.CellCentre(7), FocusCos = .8 };
        int seen = 0, hidden = 0;
        foreach (CoreView view in new[] { global, local })
            foreach (int place in Enumerable.Range(0, 60).Select(i => tables.Position(7 * CorePlaces.StickersPerCell + i * 7)!.Value).Concat(Enumerable.Range(0, 60).Select(i => i * 2900 + 17)).Where(place => tables.Lowest(place) != null))
            {
                (double X, double Y)? strip = tables.Slots(place).Select(slot => tables.Core.Place(slot, view)).FirstOrDefault(at => at != null);
                Equal(spots.At(place, view), strip, "place " + place); if (strip == null) hidden++; else seen++;
            }
        Check(seen > 50 && hidden > 50, $"{seen} seen, {hidden} hidden: nothing is compared");
        // At the edge of a picture a place may have its first sticker outside and another one inside: it is marked there.
        CoreView near = global with { Zoom = 9 };
        int[] edge = Enumerable.Range(0, CorePlaces.Slots).Where(slot => tables.Core.Place(slot, near) != null).Select(slot => tables.Position(slot)!.Value).Distinct().Where(place => tables.Core.Place(tables.Lowest(place)!.Value, near) == null).Take(20).ToArray();
        Equal(edge.Length, 20, "no such place"); foreach (int place in edge) Equal(spots.At(place, near), tables.Slots(place).Select(slot => tables.Core.Place(slot, near)).First(at => at != null), "place " + place);
    }

    // W3.4: the row's words.
    private static void K2LeftTheRowSaysWhyNot()
    {
        ChromeCommand row = LeftPieces.Rows.Single(); Equal((row.Id, row.Label), ("view.left_pieces", "Left pieces")); Check(row.Help.EndsWith('.'), "its tip is no sentence");
        var host = new K2LeftHost(); var left = new LeftPieces(10); Equal((left.Unavailable, left.Toggle()), (SessionRows.NoSession, false));
        left.Take(host.Receipt()); Equal((left.Unavailable, left.Toggle()), (SolveRail.NotRead, false)); left.Step(host, false); Equal(left.Unavailable, null);
        Check(left.Toggle() && left.Shown && left.Unavailable == null, "the solver cannot show them");
        host.Colours = false; left.Take(host.Turn()); Equal(left.Unavailable, null, "they cannot be hidden while the numbers are read"); K2LeftSteps(left, host); Equal((left.Unavailable, left.Toggle()), ("the colours are not restored", false));
        (host.Colours, host.Complete, host.Says) = (true, true, 0); host.Away.Clear(); left.Take(host.Turn()); K2LeftSteps(left, host); Equal((left.Unavailable, left.Toggle()), ("every label is at home", false));
    }
}
