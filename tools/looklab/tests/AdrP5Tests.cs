using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// The round of the ADR changes, P5: the page of a piece, the locks as layers, and Next. solve.piece is answered as
// renderer/bridge/host/src/readings/piece.rs says, solve.roles as roles.rs does today. A test whose name ends in FormOfTheBrief
// stands on a form of P5-H.md or P4-H.md that the engine did not have when it was written.
internal static partial class Program
{
    static partial void AdrP5Tests(List<(string Name, Action Run)> tests) => tests.AddRange(AdrP5All());

    private static IEnumerable<(string Name, Action Run)> AdrP5All() => new (string, Action)[]
    {
        (nameof(AdrP5StepsOverTwoPages), AdrP5StepsOverTwoPages),
        (nameof(AdrP5ACommitBetweenTwoPagesStartsAgain), AdrP5ACommitBetweenTwoPagesStartsAgain),
        (nameof(AdrP5PendingNullAndNoneOfEachList), AdrP5PendingNullAndNoneOfEachList),
        (nameof(AdrP5APageThatContradictsItselfIsNotShown), AdrP5APageThatContradictsItselfIsNotShown),
        (nameof(AdrP5APlaceIsNoPiece), AdrP5APlaceIsNoPiece),
        (nameof(AdrP5APageFollowsItsPiece), AdrP5APageFollowsItsPiece),
        (nameof(AdrP5NobodyKnownAtAPlace), AdrP5NobodyKnownAtAPlace),
        (nameof(AdrP5TheMacrosKeepTheShelfsOrder), AdrP5TheMacrosKeepTheShelfsOrder),
        (nameof(AdrP5Pins), AdrP5Pins),
        (nameof(AdrP5AReferenceBesideThePresent), AdrP5AReferenceBesideThePresent),
        (nameof(AdrP5AnotherSolveEndsThePages), AdrP5AnotherSolveEndsThePages),
        (nameof(AdrP5ThePageAsksOnceAFrameAndOnlyInSight), AdrP5ThePageAsksOnceAFrameAndOnlyInSight),
        (nameof(AdrP5ALayersSwitchIsNeverTheOldPictureFormOfTheBrief), AdrP5ALayersSwitchIsNeverTheOldPictureFormOfTheBrief),
        (nameof(AdrP5OpeningAsksAndClosingDoesNotFormOfTheBrief), AdrP5OpeningAsksAndClosingDoesNotFormOfTheBrief),
        (nameof(AdrP5ALockStandsOnlyAfterItsReceiptFormOfTheBrief), AdrP5ALockStandsOnlyAfterItsReceiptFormOfTheBrief),
        (nameof(AdrP5OrbitsByThemselvesFormOfTheBrief), AdrP5OrbitsByThemselvesFormOfTheBrief),
        (nameof(AdrP5ALayerThatCannotBeJudgedFormOfTheBrief), AdrP5ALayerThatCannotBeJudgedFormOfTheBrief),
        (nameof(AdrP5TouchedLightsUpTheSameLayersFormOfTheBrief), AdrP5TouchedLightsUpTheSameLayersFormOfTheBrief),
        (nameof(AdrP5WhatALayerHoldsIsChangedFromItsMembersFormOfTheBrief), AdrP5WhatALayerHoldsIsChangedFromItsMembersFormOfTheBrief),
        (nameof(AdrP5TheButtonAtAPieceTakesThePieceFormOfTheBrief), AdrP5TheButtonAtAPieceTakesThePieceFormOfTheBrief),
        (nameof(AdrP5ADraggedLockAsksWhichFormOfTheBrief), AdrP5ADraggedLockAsksWhichFormOfTheBrief),
        (nameof(AdrP5AGroupFromWhatIsChosenFormOfTheBrief), AdrP5AGroupFromWhatIsChosenFormOfTheBrief),
        (nameof(AdrP5ThePartComesWithTheFirstLockFormOfTheBrief), AdrP5ThePartComesWithTheFirstLockFormOfTheBrief),
        (nameof(AdrP5AHostWithoutLayersLocksOrbits), AdrP5AHostWithoutLayersLocksOrbits),
        (nameof(AdrP5NextIsTheSolversAloneFormOfTheBrief), AdrP5NextIsTheSolversAloneFormOfTheBrief),
        (nameof(AdrP5NextOfAnotherOrbitAsksFirstFormOfTheBrief), AdrP5NextOfAnotherOrbitAsksFirstFormOfTheBrief),
        (nameof(AdrP5AHostWithoutNextOffersNone), AdrP5AHostWithoutNextOffersNone),
    };

    private const string P5NotBuilt = "KN5:input.row_not_built";
    private static readonly Lazy<StripPlaces> P5Tables = new(() => StripPlaces.Load(Path.Combine(Root!, "assets")));

    private sealed class P5Layer(int number, string name, bool on = true)
    {
        public readonly int Number = number;
        public long Version = 1;
        public string Name = name;
        public bool On = on;
        public SortedSet<int> Places = new(), Pieces = new(), Orbits = new();
        public SortedSet<string> Groups = new(StringComparer.Ordinal);
        public JsonNode? Unjudged;
        public string Record => "lock/" + Number;
        public JsonObject Ref => new() { ["record"] = Record, ["version"] = Version };
    }

    // One open solve, for the three models. Its words for the solver are checked as they are said.
    private sealed class P5Host : IRailHost
    {
        public string Opening = "o1", Mode = "jumble_off";
        public int State, Workspace, Protection, Reads;
        public ulong Engine = 1;
        // Steps of a piece on the present line, the newest first; who stands at a place where it is not its own piece.
        public readonly Dictionary<int, List<(long Step, int? From, int? To)>> Line = new();
        public readonly Dictionary<int, int> Stands = new();
        public readonly HashSet<string> Pending = new(), Null = new();
        public string[] Filters = ["ring"], Groups = ["set/ring"];
        public (string Record, long Version)[] Macros = [("macro/ring", 2)];
        // Whether solve.locks and the rows of the layers are there; whether solve.roles has Next.
        public bool Layered = true, Nexts = true;
        public readonly List<P5Layer> Layers = new();
        public readonly SortedSet<int> Locked = new();
        public int Omitted;
        public (int Piece, int To)? Next;
        public long NextVersion = 1;
        public int? Orbit = 3, Target, A, B;
        public string? Refuses, Busy;
        public JsonArray? RefusedTouched;
        public Action? OnPrepare, Meanwhile;
        public readonly List<string> Sent = new(), Said = new(), Asked = new();
        public PiecePages? Pages;
        public LockLayers? Locks;
        public SolveStrip? Strip;
        public CommandReceipt? Last;
        private long sequence;

        private JsonObject Revision => new() { ["session"] = "solve", ["epoch"] = 1, ["identity"] = "full", ["mode"] = Mode, ["head"] = "e" + State, ["state"] = State, ["workspace"] = Workspace, ["protection"] = Protection, ["digest"] = "d" + State };
        public SolveMoment Moment => SolveMoment.Of(Opening, Revision.ToJsonString())!;

        public CommandReceipt Tell(CommandOutcome outcome = CommandOutcome.Committed, string? row = null, string? message = null, IReadOnlyList<LockTouch>? touched = null, HistoryWay? way = null)
        {
            Last = new K2MacHost().Receipt(outcome, message) with { Sequence = ++sequence, Moment = Moment, Row = row, EngineRevision = Engine, Way = way };
            Pages?.Take(Last); Locks?.Take(Last, touched); Strip?.Take(Last);
            return Last;
        }

        // A turn that moves the pieces as given, by who then stands where.
        public void Turn(params (int Piece, int To)[] moves)
        {
            State++; Engine++;
            var from = moves.ToDictionary(move => move.Piece, move => Of(move.Piece));
            foreach (var (piece, to) in moves) { Stands[to] = piece; Steps(piece).Insert(0, (1000 + State, from[piece], to)); }
            Tell(way: HistoryWay.Step);
        }
        public List<(long Step, int? From, int? To)> Steps(int piece) => Line.TryGetValue(piece, out var steps) ? steps : Line[piece] = new();
        public int Of(int piece) => Stands.Where(one => one.Value == piece).Select(one => (int?)one.Key).LastOrDefault(place => place != null) ?? piece;
        public void Frames(int frames = 12) { for (int i = 0; i < frames; i++) { Pages?.Step(true, false); Locks?.Step(true, false); Strip?.Step(true, false); } }

        // The picture is of the present revision.
        public ulong? Drawn;
        public readonly HashSet<int> Refused = new();
        public PieceSight Sight => new(piece => Refused.Contains(piece) ? null : new PiecePlace(piece, Drawn ?? Engine, Of(piece) == piece && !Turned.Contains(piece), P5Tables.Value.Slots(piece), Slots(piece)), Refused.Contains, P5Tables.Value.Position);
        public readonly HashSet<int> Turned = new();
        private IReadOnlyList<int> Slots(int piece) { int[] slots = P5Tables.Value.Slots(Of(piece)).ToArray(); return Turned.Contains(piece) ? slots[1..].Append(slots[0]).ToArray() : slots; }

        public string? Prepare() { Action? now = OnPrepare; OnPrepare = null; now?.Invoke(); return Busy; }
        public void Say(string row, string why) { P5Plain(why); Said.Add(row + ": " + why); }

        private JsonNode? Page(JsonNode asked)
        {
            int piece = (int)asked["piece"]!, limit = (int)asked["limit"]!; long before = (long?)asked["before"] ?? long.MaxValue;
            var older = Steps(piece).Where(step => step.Step < before).ToArray(); var page = older.Take(limit).ToArray();
            JsonNode? List(string name, Func<JsonNode> items) => Pending.Contains(name) ? new JsonArray() : Null.Contains(name) ? null : items();
            return new JsonObject
            {
                ["filters"] = List("filters", () => JsonSerializer.SerializeToNode(Filters)!), ["groups"] = List("groups", () => JsonSerializer.SerializeToNode(Groups)!),
                ["macros"] = List("macros", () => new JsonArray(Macros.Select(one => (JsonNode)new JsonObject { ["record"] = one.Record, ["version"] = one.Version }).ToArray())),
                ["next"] = !Pending.Contains("steps") && !Null.Contains("steps") && older.Length > page.Length ? page[^1].Step : null, ["pending"] = JsonSerializer.SerializeToNode(Pending.Order()), ["piece"] = piece,
                ["steps"] = List("steps", () => new JsonArray(page.Select(one => (JsonNode)new JsonObject { ["step"] = one.Step, ["from"] = one.From, ["to"] = one.To }).ToArray())),
            };
        }

        private JsonNode Listed(P5Layer one) => new JsonObject
        {
            ["layer"] = one.Ref, ["orbit"] = null, ["name"] = one.Name, ["on"] = one.On, ["places"] = one.Places.Count, ["pieces"] = one.Pieces.Count, ["orbits"] = JsonSerializer.SerializeToNode(one.Orbits),
            ["groups"] = new JsonArray(one.Groups.Select(group => (JsonNode)new JsonObject { ["name"] = group["set/".Length..], ["kind"] = "position", ["members"] = 40, ["missing"] = one.Unjudged != null }).ToArray()), ["slots"] = 212, ["unjudged"] = one.Unjudged?.DeepClone(),
        };

        private JsonNode? Lock(JsonNode asked)
        {
            if (asked["layer"] is not { } named) return new JsonObject
            {
                ["policy"] = "strict", ["omitted"] = Omitted,
                ["layers"] = new JsonArray(Layers.OrderBy(one => one.Number).Select(Listed).Concat(Locked.Select(orbit => (JsonNode)new JsonObject { ["layer"] = null, ["orbit"] = orbit, ["name"] = OrbitAtlas.Name(orbit), ["on"] = true, ["places"] = 0, ["pieces"] = 0, ["orbits"] = new JsonArray(orbit), ["groups"] = new JsonArray(), ["slots"] = 720, ["unjudged"] = null })).ToArray()),
            };
            if (Layers.FirstOrDefault(one => JsonNode.DeepEquals(one.Ref, named)) is not { } layer) return null;
            return new JsonObject
            {
                ["layer"] = layer.Ref, ["holds"] = new JsonObject { ["places"] = JsonSerializer.SerializeToNode(layer.Places), ["pieces"] = JsonSerializer.SerializeToNode(layer.Pieces), ["groups"] = JsonSerializer.SerializeToNode(layer.Groups), ["orbits"] = JsonSerializer.SerializeToNode(layer.Orbits) },
                ["slots"] = (bool?)asked["slots"] == true ? new JsonArray(layer.Number * 10, layer.Number * 10 + 1) : null,
            };
        }

        private JsonNode Roles()
        {
            static JsonNode? Role(int? at) => at is { } place ? new JsonObject { ["position"] = place, ["occupant"] = place } : null;
            var roles = new JsonObject
            {
                ["orbit"] = Orbit, ["target"] = Target is { } target ? new JsonObject { ["position"] = target, ["occupant"] = target, ["wanted"] = target, ["wanted_at"] = target, ["current"] = true } : null,
                ["buffers"] = new JsonObject { ["a"] = Role(A), ["b"] = Role(B) }, ["certified"] = null, ["locked"] = JsonSerializer.SerializeToNode(Locked), ["policy"] = "net",
            };
            if (Nexts) roles["next"] = Next is { } next ? new JsonObject { ["piece"] = next.Piece, ["destination"] = next.To, ["orbit"] = P5Tables.Value.Orbit(next.Piece), ["at"] = Of(next.Piece), ["version"] = NextVersion } : null;
            return roles;
        }

        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
        {
            Reads++; JsonNode asked = JsonNode.Parse(request.Json)!; string read = (string)asked["read"]!; Asked.Add(request.Json);
            string? code = null, message = null; JsonNode? value = null;
            switch (read)
            {
                case "solve.piece": value = Page(asked); break;
                case "solve.roles": value = Roles(); break;
                case "solve.locks" when !Layered: (code, message) = (P5NotBuilt, "`solve.locks` is not in this build yet"); break;
                case "solve.locks": value = Lock(asked); if (value == null) (code, message) = ("KN5:stale.revision_changed", "that layer has changed"); break;
                case "object.find":
                    string name = (string)asked["text"]!; int place = Enumerable.Range(0, 2000).First(id => PlaceNames.Place(id) == name);
                    value = new JsonObject { ["object"] = new JsonObject { ["kind"] = "position", ["id"] = place, ["name"] = name }, ["places"] = Mode == "jumble_off" ? new JsonObject { ["home"] = new JsonArray(0), ["slots"] = null, ["cell"] = null, ["occupant"] = Stands.GetValueOrDefault(place, place) } : null };
                    break;
            }
            // The answer is of the state in which the host read it. What happens under the reading comes after that.
            string answer = new JsonObject { ["version"] = 1, ["read"] = read, ["request"] = asked.DeepClone(), ["opening"] = Opening, ["revision"] = Revision, ["reading"] = new JsonObject(),
                ["refused"] = code == null ? null : new JsonObject { ["code"] = code, ["message"] = message }, ["value"] = value }.ToJsonString();
            Action? now = Meanwhile; Meanwhile = null; now?.Invoke();
            return request.Read(answer, present);
        }

        private string? Row(string row, JsonNode given, bool confirmed)
        {
            P5Layer? Named() => Layers.FirstOrDefault(one => JsonNode.DeepEquals(one.Ref, given["layer"]));
            const string asks = "letting something go needs confirmation";
            switch (row)
            {
                case "protection.layer.switch":
                    if (Named() is not { } switched) return "that layer has changed";
                    if (!(bool)given["on"]! && !confirmed) return asks;
                    (switched.On, switched.Version) = ((bool)given["on"]!, switched.Version + 1); return null;
                case "protection.layer.remove": return Named() is not { } gone ? "that layer has changed" : !confirmed ? asks : Layers.Remove(gone) ? null : "";
                case "protection.layer.save":
                    P5Layer? layer = given.AsObject().ContainsKey("layer") ? Named() : new P5Layer(Layers.Select(one => one.Number).DefaultIfEmpty().Max() + 1, "");
                    if (layer == null) return "that layer has changed";
                    SortedSet<int> Set(string field) => new(given["holds"]![field]!.AsArray().Select(one => (int)one!));
                    var groups = new SortedSet<string>(given["holds"]!["groups"]!.AsArray().Select(one => (string)one!), StringComparer.Ordinal);
                    if (layer.On && !confirmed && Layers.Contains(layer) && (layer.Places.Except(Set("places")).Any() || layer.Pieces.Except(Set("pieces")).Any() || layer.Orbits.Except(Set("orbits")).Any() || layer.Groups.Except(groups).Any())) return asks;
                    if (!Layers.Contains(layer)) Layers.Add(layer); else layer.Version++;
                    (layer.Name, layer.On, layer.Places, layer.Pieces, layer.Orbits, layer.Groups) = ((string)given["name"]!, (bool)given["on"]!, Set("places"), Set("pieces"), Set("orbits"), groups);
                    return null;
                case "protection.orbit.set":
                    int[] list = given["orbits"]!.AsArray().Select(one => (int)one!).ToArray();
                    if (Locked.Except(list).Any()) return "releasing a protected orbit needs confirmation";
                    Locked.UnionWith(list); return null;
                case "protection.orbit.unlock": return Locked.Remove((int)given["orbit"]!) ? null : "O" + given["orbit"] + " is not locked";
                case "target.next.set": (Next, NextVersion) = (((int)given["piece"]!, (int)given["destination"]!), NextVersion + 1); return null;
                case "target.next.activate" or "target.next.clear":
                    if (Next is not { } next || (string)given["bookmark"]!["record"]! != "solving/next" || (long)given["bookmark"]!["version"]! != NextVersion) return "that Next has changed";
                    if (row == "target.next.activate") { if (P5Tables.Value.Orbit(next.Piece) != Orbit) (Orbit, A, B) = (P5Tables.Value.Orbit(next.Piece), null, null); Target = next.To; }
                    (Next, NextVersion) = (null, NextVersion + 1); return null;
                case "set.save": return null;
                default: return "no such row";
            }
        }

        public SentCall Send(string row, string args, bool confirms)
        {
            Sent.Add(row + " " + args); JsonNode given = JsonNode.Parse(args)!; bool confirmed = (bool?)given["confirm"] == true;
            Check(confirms == confirmed, "a confirmation goes without the solver's second press: " + row); Check(!args.Contains("null", StringComparison.Ordinal), "an argument that is left out goes as null: " + args);
            string? refused = Refuses ?? Row(row, given, confirmed); Refuses = null;
            if (refused == null) { Workspace++; if (row.StartsWith("protection.", StringComparison.Ordinal)) Protection++; }
            return new SentCall(SentState.Ended) { Receipt = Tell(refused == null ? CommandOutcome.Committed : CommandOutcome.Refused, row, refused, refused == null || RefusedTouched == null ? null : LockTouch.OfReceipts(new JsonObject { ["receipts"] = new JsonArray(new JsonObject { ["sequence"] = 1, ["error"] = new JsonObject { ["touched"] = RefusedTouched.DeepClone() } }) }.ToJsonString())[1]) };
        }
    }

    // The words that the window has for locks: none of the older ones, and none that judges or proposes.
    private static void P5Plain(string? words) => Check(words == null || !Regex.IsMatch(words, @"\b(draft|direct|phase|protect\w*|prepare|core|cleanup|better|best|good|recommended|safe|should|KN\d)\b", RegexOptions.IgnoreCase), "a word that the window does not use: " + words);

    private static void P5With(Action run) { PlaceNames.Take(P5Tables.Value); try { run(); } finally { PlaceNames.Take(null); } }
    // Another piece of the orbit of place 812.
    private static int P5Other(int at = 1) => P5Tables.Value.Positions(P5Tables.Value.Orbit(812)!.Value).Where(piece => piece != 812 && piece < 2000).ElementAt(at - 1);

    private static P5Host P5Pages(Action<P5Host>? as_ = null)
    {
        var host = new P5Host(); as_?.Invoke(host); host.Pages = new PiecePages(host, host.Sight); host.Tell();
        return host;
    }

    private static P5Host P5Locks(Action<P5Host>? as_ = null)
    {
        var host = new P5Host(); as_?.Invoke(host); host.Locks = new LockLayers(host); host.Tell(); host.Frames(3);
        return host;
    }

    private static string P5Value(PiecePage page, string label) => page.Fields().Single(field => field.Label == label).Value;

    // 1. The steps of a piece.
    private static void AdrP5StepsOverTwoPages() => P5With(() =>
    {
        int piece = P5Other(); P5Host host = P5Pages(one => { for (int i = 60; i > 0; i--) one.Steps(piece).Add((i * 3, i == 59 ? 812 : 813, 812)); });
        PiecePages pages = host.Pages!; pages.Choose(piece, null); PiecePage page = pages.Chosen!;
        Equal(page.Steps.Note, PiecePage.NotYet, "before the first answer"); host.Frames(1);
        Sequence(page.Steps.Items!.Select(step => step.Step), Enumerable.Range(11, 50).Reverse().Select(i => (long)i * 3), "the first page, newest first"); Check(page.Goes, "older steps follow");
        pages.More(page); host.Frames(1); Equal(page.Steps.Items!.Count, 60, "both pages"); Equal(page.Steps.Items.DistinctBy(step => step.Step).Count(), 60, "no step twice"); Check(!page.Goes, "the last page goes on");
        PieceStep turn = page.Steps.Items[1]; Check(turn.InPlace, "a turn in place looks like a move"); Equal(turn.Words, "turned at " + PlaceNames.Place(812)); Equal(page.Steps.Items[2].Words, PlaceNames.Place(813) + " \u2192 " + PlaceNames.Place(812));
        Equal(pages.Open(page, turn, out string? why), ("history.show", "history:177")); Equal(why, null);
        // A step back takes the newest off the line. Until the host has said so, the old rows are of the earlier state and open nothing.
        PieceStep gone = page.Steps.Items[0]; host.Steps(piece).RemoveAt(0); host.State--; host.Engine++; host.Tell(way: HistoryWay.Undo);
        Equal(page.Steps.Note, SolveRail.EarlierState, "old steps without their mark"); Equal(pages.Open(page, gone, out why), null); Equal(why, PiecePage.ReadsAgain);
        host.Frames(3); Equal(page.Steps.Note, null); Equal(page.Steps.Items!.Count, 59, "as far down as the solver was"); Check(!page.Steps.Items.Contains(gone), "a step that was taken back stands"); Equal(pages.Open(page, gone, out _), null);
        // Another line from there.
        host.Steps(piece).RemoveRange(0, 9); host.Steps(piece).Insert(0, (400, 812, null)); host.State += 5; host.Engine++; host.Tell(); host.Frames(3);
        Equal(page.Steps.Items![0], new PieceStep(400, 812, null)); Equal(page.Steps.Items[0].Words, PlaceNames.Place(812) + " \u2192 " + PinnedCards.OffLattice); Equal(page.Steps.Items[1].Step, 150L, "the other line's steps"); Equal(page.Steps.Items.Count, 51);
    });

    private static void AdrP5ACommitBetweenTwoPagesStartsAgain() => P5With(() =>
    {
        int piece = P5Other(); P5Host host = P5Pages(one => { for (int i = 80; i > 0; i--) one.Steps(piece).Add((i, 812, 812)); });
        PiecePages pages = host.Pages!; pages.Choose(piece, null); PiecePage page = pages.Chosen!; host.Frames(1); pages.More(page);
        // The commit comes while the second page is read: what that page says is of the state before.
        host.Meanwhile = () => { host.State++; host.Engine++; host.Steps(piece).Insert(0, (81, 812, 812)); host.Tell(way: HistoryWay.Step); };
        host.Frames(1); Equal(page.Steps.Note, SolveRail.EarlierState); Equal(page.Steps.Items!.Count, 50, "a late page was put to the old one");
        host.Frames(1); Equal(page.Steps.Items!.Count, 50); Equal(page.Steps.Items[0].Step, 81L, "the first page of the new state"); Sequence(page.Steps.Items.Select(step => step.Step), Enumerable.Range(32, 50).Reverse().Select(i => (long)i));
        // One that comes between two readings.
        pages.More(page); host.State++; host.Engine++; host.Steps(piece).Insert(0, (82, 812, 812)); host.Tell(way: HistoryWay.Step); host.Frames(1); pages.More(page); host.Frames(1);
        Sequence(page.Steps.Items!.Select(step => step.Step), Enumerable.Range(1, 82).Reverse().Select(i => (long)i), "both pages of one state");
    });

    // 2. Each list says "not known yet", "not given" and "none" apart.
    private static void AdrP5PendingNullAndNoneOfEachList() => P5With(() =>
    {
        foreach (string list in new[] { "steps", "filters", "groups", "macros" })
        {
            int piece = P5Other(); P5Host host = P5Pages(one => { one.Pending.Add(list); one.Steps(piece).Add((5, 812, 812)); }); PiecePages pages = host.Pages!; pages.Choose(piece, null); PiecePage page = pages.Chosen!;
            string? Note() => list switch { "steps" => page.Steps.Note, "filters" => page.Filters.Note, "groups" => page.Groups.Note, _ => page.Macros.Note };
            int? Count() => list switch { "steps" => page.Steps.Items?.Count, "filters" => page.Filters.Items?.Count, "groups" => page.Groups.Items?.Count, _ => page.Macros.Items?.Count };
            host.Frames(1); Equal(Note(), "not known yet", list); Equal(Count(), null, list + " is empty while it is made"); Equal(new[] { page.Steps.Note, page.Filters.Note, page.Groups.Note, page.Macros.Note }.Count(note => note == null), 3, "the other lists wait for " + list);
            // It is asked for again by itself, and not at each frame.
            int reads = host.Reads; host.Frames(PiecePage.Rest * 3); Check(host.Reads - reads is >= 2 and <= 3, $"{list}: {host.Reads - reads} readings");
            host.Pending.Clear(); host.Frames(PiecePage.Rest + 1); Equal(Note(), null, list); Equal(Count(), 1, list);
            // After a commit the older list stands with its mark for as long as the new one is made.
            host.Pending.Add(list); host.State++; host.Engine++; host.Tell(); Equal(Note(), SolveRail.EarlierState, list); host.Frames(1); Equal(Note(), SolveRail.EarlierState, list); Equal(Count(), 1, list);
            host.Pending.Clear(); host.Null.Add(list); host.Frames(PiecePage.Rest + 1); Equal(Note(), "not given", list); Equal(Count(), null, list); reads = host.Reads; host.Frames(20); Equal(host.Reads, reads, list + " is asked for again though it is not given");
            // "None" is of the state that said it.
            host.Null.Clear(); (host.Filters, host.Groups, host.Macros) = ([], [], []); host.Line.Clear(); host.State++; host.Engine++; host.Tell(); Equal(Note(), "not known yet", list + " after \"not given\""); host.Frames(1); Equal(Note(), "none", list);
            host.State++; host.Engine++; host.Tell(); Equal(Note(), "not known yet", list + ": the old \"none\" stands");
        }
    });

    private static void AdrP5APageThatContradictsItselfIsNotShown()
    {
        SolveMoment at = new P5Host().Moment; SolveRequest<PiecePart> request = PieceRequests.Page(7, 100, 2);
        Equal(request.Json, """{"read":"solve.piece","piece":7,"before":100,"limit":2}"""); Equal(PieceRequests.Page(7, null).Json, """{"read":"solve.piece","piece":7,"before":null,"limit":50}""");
        SolveAnswer<PiecePart> Read(string value) => request.Read(new JsonObject { ["version"] = 1, ["read"] = "solve.piece", ["request"] = JsonNode.Parse(request.Json), ["opening"] = "o1", ["revision"] = JsonNode.Parse(at.Revision()), ["reading"] = new JsonObject(), ["refused"] = null, ["value"] = JsonNode.Parse(value) }.ToJsonString(), at);
        const string good = """{"filters":["ring"],"groups":["set/ring"],"macros":[],"next":40,"pending":["macros"],"piece":7,"steps":[{"from":812,"step":90,"to":40},{"from":40,"step":40,"to":40}]}""";
        Check(Read(good) is SolveTold<PiecePart> { Value: { Next: 40, Macros: { Waits: true, Items: null } } }, "the engine's own form");
        foreach (var (from, to, what) in new[] { ("\"piece\":7", "\"piece\":8", "another piece"), ("\"step\":90", "\"step\":100", "a step of the page before"), ("\"step\":90", "\"step\":40", "a step twice"), ("\"next\":40", "\"next\":90", "a cursor inside the page"),
            ("\"macros\":[]", "\"macros\":[{\"record\":\"macro/a\",\"version\":1}]", "a list that is not ready has something in it"), ("[\"macros\"]", "[\"marks\"]", "a list without a name"), ("\"filters\":[\"ring\"],", "", "a list is missing") })
        { Check(good.Contains(from, StringComparison.Ordinal), from); Check(Read(good.Replace(from, to, StringComparison.Ordinal)) is SolveUntold<PiecePart>, what); }
    }

    // 3. A place is no piece.
    private static void AdrP5APlaceIsNoPiece() => P5With(() =>
    {
        int piece = P5Other(), after = P5Other(2); P5Host host = P5Pages(one => { one.Stands[812] = piece; one.Steps(piece).Add((5, piece, 812)); one.Steps(812).Add((5, 812, piece)); });
        PiecePages pages = host.Pages!; pages.Choose(null, 812); PiecePage page = pages.Chosen!;
        Equal(page.Piece, null, "a place was taken for its piece"); Equal(P5Value(page, "Piece"), "not known yet"); Equal(P5Value(page, "Home"), "not known yet"); Equal(pages.Wanted.Count(), 0);
        host.Frames(3); Equal(page.Piece, piece, "who stands at 812"); Equal(P5Value(page, "Place"), PlaceNames.Place(812)); Equal(P5Value(page, "Home"), PlaceNames.Place(piece)); Equal(page.Head, "Follows " + PlaceNames.Piece(piece));
        Check(host.Asked.Where(asked => asked.Contains("solve.piece", StringComparison.Ordinal)).All(asked => asked.Contains($"\"piece\":{piece},", StringComparison.Ordinal)), "the place's number was asked for as a piece"); Equal(page.Steps.Items!.Single(), new PieceStep(5, piece, 812));
        Equal(pages.Turn(page), null); Equal((page.Place, page.Piece, page.Head), (812, piece, "Stays at " + PlaceNames.Place(812)));
        // Another piece comes to 812. Until the host has said which, nobody stands there and nothing of the one before does.
        host.Turn((after, 812), (piece, after)); Equal((page.Place, page.Piece), (812, (int?)null), "the piece that was there stands on"); Equal(P5Value(page, "Piece"), "not known yet"); Equal(page.Steps.Note, "not known yet"); Equal(page.Filters.Note, "not known yet"); Equal(page.Macros.Items, null);
        host.Frames(3); Equal((page.Place, page.Piece), (812, after)); Equal(page.Steps.Items!.Count, 1); Equal(page.Title, PlaceNames.Place(812));
        // And back: it follows the piece that stands there now.
        Equal(pages.Turn(page), null); Equal((page.Stays, page.Piece, page.Head), (false, after, "Follows " + PlaceNames.Piece(after)));
        // The choice of the same place is the same page; after a turn it is another choice.
        host.Frames(3); pages.Choose(after, 812); Check(ReferenceEquals(pages.Chosen, page), "the same choice made another page");
    });

    private static void AdrP5APageFollowsItsPiece() => P5With(() =>
    {
        int piece = P5Other(); P5Host host = P5Pages(); PiecePages pages = host.Pages!; pages.Choose(piece, piece); PiecePage page = pages.Chosen!; host.Frames(2);
        Equal(P5Value(page, "Place"), PlaceNames.Place(piece)); Equal(P5Value(page, "Turned"), "no");
        int at = piece;
        foreach (int to in Enumerable.Range(2, 10).Select(P5Other))
        {
            host.Drawn = host.Engine; host.Turn((piece, to));
            // The picture is still the one before the turn, so its place is not the piece's.
            Equal(P5Value(page, "Place"), "not known yet", "a place of the picture before the turn"); Equal(P5Value(page, "Turned"), "not known yet"); Equal(pages.Turn(page), "not known yet", "it stays with an old place");
            host.Drawn = null; pages.Placed(); host.Frames(2); Equal((page.Piece, page.Stays), ((int?)piece, false)); Equal(P5Value(page, "Place"), PlaceNames.Place(to)); Check(P5Value(page, "Turned").Contains('\u2192'), P5Value(page, "Turned")); Equal(page.Steps.Items![0], new PieceStep(1000 + host.State, at, to)); at = to;
        }
        Equal(page.Steps.Items!.Count, 10);
        // At home and turned is not at home.
        host.Stands.Clear(); host.Turned.Add(piece); host.State++; host.Engine++; host.Tell(); Equal(P5Value(page, "Place"), PlaceNames.Place(piece)); Check(P5Value(page, "Turned").StartsWith("in its place: ", StringComparison.Ordinal), P5Value(page, "Turned"));
        host.Refused.Add(piece); Equal(P5Value(page, "Place"), "not known", "a place that the host refused is on its way"); Equal(P5Value(page, "Home"), PlaceNames.Place(piece));
    });

    // With Jumble on the host knows of nobody at a place. That is no piece, and never the one of the place's number.
    private static void AdrP5NobodyKnownAtAPlace() => P5With(() =>
    {
        P5Host host = P5Pages(one => { one.Mode = "jumble_on"; one.Null.UnionWith(["filters", "macros"]); }); PiecePages pages = host.Pages!; pages.Choose(null, 812); PiecePage page = pages.Chosen!; host.Frames(4);
        Equal((page.Piece, P5Value(page, "Piece"), P5Value(page, "Home")), ((int?)null, "not known", "not known")); Equal(host.Reads, 1, "it is asked again and again"); Check(!host.Asked.Any(asked => asked.Contains("solve.piece", StringComparison.Ordinal)), "a page of nobody"); Equal(pages.Pin(page), "not known yet"); Equal(pages.Turn(page), "not known");
        pages.Choose(P5Other(), null); host.Frames(3); Equal(pages.Chosen!.Filters.Note, "not given"); Equal(pages.Chosen.Macros.Note, "not given"); Equal(pages.Chosen.Groups.Items!.Single(), "set/ring");
    });

    // Never: a macro that is marked as fitting, or another order than the shelf's.
    private static void AdrP5TheMacrosKeepTheShelfsOrder() => P5With(() =>
    {
        P5Host host = P5Pages(one => one.Macros = [("macro/zeta", 1), ("macro/alpha", 7), ("macro/mid", 2)]); host.Pages!.Choose(P5Other(), null); host.Frames(1); PiecePage page = host.Pages.Chosen!;
        Sequence(page.Macros.Items!.Select(macro => macro.Name), ["zeta", "alpha", "mid"], "another order than the host's"); Sequence(page.Macros.Items!.Select(macro => macro.Version), [1L, 7L, 2L]);
        Sequence(typeof(PieceMacro).GetProperties(System.Reflection.BindingFlags.Public | System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.DeclaredOnly).Select(one => one.Name).Order(StringComparer.Ordinal), ["Name", "Record", "Version"], "the page says more of a macro than which it is");
    });

    // 9. The pins.
    private static void AdrP5Pins() => P5With(() =>
    {
        P5Host host = P5Pages(); PiecePages pages = host.Pages!; Equal((pages.Cap, pages.Pin(pages.Chosen)), (4, "choose a piece first"));
        string? Pin(int nth) { pages.Choose(P5Other(nth), null); return pages.Pin(pages.Chosen); }
        for (int i = 1; i <= 4; i++) Equal(Pin(i), null, "pin " + i);
        Equal(Pin(4), "that page is pinned already"); Equal(Pin(5), "4 pages may be pinned; let one go or allow more"); Equal(pages.Pinned.Count, 4);
        Equal(pages.SetCap(9), "from 1 to 8 pages can be pinned"); Equal(pages.SetCap(0), "from 1 to 8 pages can be pinned"); Equal(pages.SetCap(8), null); for (int i = 5; i <= 8; i++) Equal(Pin(i), null, "pin " + i);
        Equal(Pin(9), "8 pages are pinned, and more do not fit; let one go first"); int[] all = Enumerable.Range(1, 8).Select(P5Other).ToArray(); Sequence(pages.Pinned.Select(page => page.Piece!.Value), all, "the order in which they were pinned");
        // The chosen page is the first tab, changes with the choice, and takes no pin along.
        Equal(pages.Tabs[0].Piece, P5Other(9)); Equal(pages.Tabs.Count, 9); Equal(pages.Wanted.Count(), 9); host.Turn((all[2], all[5])); host.Frames(3); Sequence(pages.Pinned.Select(page => page.Piece!.Value), all, "a turn changed the order"); Check(pages.IsPinned(pages.Pinned[3]) && !pages.IsPinned(pages.Chosen!), "whether a page is pinned");
        pages.Show(pages.Pinned[2]); Check(pages.LetGo(pages.Pinned[2]), "let go"); Sequence(pages.Pinned.Select(page => page.Piece!.Value), all.Where((_, at) => at != 2)); Equal(pages.Front!.Piece, all[3], "the tab in front after one went");
        Equal(pages.SetCap(1), null); Equal(pages.Pinned.Count, 7, "fewer places let a page go"); Equal(Pin(9), "1 page may be pinned; let one go or allow more"); pages.Choose(all[0], null); Check(pages.LetGo(pages.Chosen!), "by the chosen page"); Equal(pages.Pinned[0].Piece, all[1]); Check(!pages.LetGo(pages.Chosen!), "a page that is not pinned was let go");
        // A pinned page that turns into one that is there already is refused.
        Equal(pages.SetCap(8), null); PiecePage first = pages.Pinned[0]; Equal(pages.Turn(first), null); Equal(Pin(2), null); Equal(pages.Turn(first), "that page is pinned already");
    });

    private static void AdrP5AReferenceBesideThePresent() => P5With(() =>
    {
        int piece = P5Other(); P5Host host = P5Pages(); PiecePages pages = host.Pages!; Equal(pages.SetReference(), "choose a piece first"); pages.Choose(piece, null); PiecePage page = pages.Chosen!; host.Frames(1);
        Check(pages.Rows(page).All(row => row.Reference == null && !row.Differs), "a reference that nobody set"); Equal(pages.SetReference(), null); Check(pages.HasReference && pages.Rows(page).All(row => row.Reference == row.Current && !row.Differs), "the stored state is the present one");
        host.Drawn = host.Engine; host.Turn((piece, 812)); Check(pages.Rows(page).All(row => !row.Differs), "a value that is not known differs"); host.Drawn = null;
        CardRow place = pages.Rows(page).Single(row => row.Label == "Place"); Equal((place.Current, place.Reference, place.Differs), (PlaceNames.Place(812), PlaceNames.Place(piece), true)); Check(!pages.Rows(page).Single(row => row.Label == "Home").Differs, "a home differs");
        pages.Choose(P5Other(2), null); Check(pages.Rows(pages.Chosen!).All(row => row.Reference == "-" && !row.Differs), "a page without a stored state"); pages.ClearReference(); Check(!pages.HasReference, "the reference stands");
    });

    private static void AdrP5AnotherSolveEndsThePages() => P5With(() =>
    {
        P5Host host = P5Pages(); PiecePages pages = host.Pages!; pages.Choose(P5Other(), null); pages.Pin(pages.Chosen); pages.SetCap(6); host.Frames(3); Equal(pages.SetReference(), null);
        // The answer is of the solve before: another one opened while it was read.
        host.State++; host.Engine++; host.Tell(); host.Meanwhile = () => { host.Opening = "o2"; host.Tell(); }; host.Frames(1);
        Equal((pages.Tabs.Count, pages.Chosen, pages.Front, pages.HasReference, pages.Cap), (0, (PiecePage?)null, (PiecePage?)null, false, 6)); int reads = host.Reads; host.Frames(5); Equal(host.Reads, reads, "no page, no reading");
        pages.Choose(P5Other(), null); host.Frames(1); pages.Close(); Equal(pages.Tabs.Count, 0);
    });

    private static void AdrP5ThePageAsksOnceAFrameAndOnlyInSight() => P5With(() =>
    {
        P5Host host = P5Pages(); PiecePages pages = host.Pages!; pages.Choose(P5Other(), null); pages.Pin(pages.Chosen);
        pages.Step(false, false); pages.Step(true, true); Equal(host.Reads, 0, "it reads out of sight or while a turn moves"); pages.Step(true, false); Equal(host.Reads, 1); host.Frames(20); Equal(host.Reads, 1, "an answer that stands is read again; the page behind it is not in sight");
        pages.Show(pages.Pinned[0]); host.Frames(5); Equal(host.Reads, 2); host.Tell(CommandOutcome.NoEffect); host.Frames(5); Equal(host.Reads, 2, "nothing changed");
        // The layout's own changes move no piece: the place in the picture stands, the lists are asked for.
        host.Workspace++; host.Tell(); Check(P5Value(pages.Front!, "Place") != "not known yet", "a filter that was saved took the place away"); host.Frames(5); Equal(host.Reads, 3); Equal(host.Sent.Count, 0, "the page sends something");
    });

    // 4. The switch of a layer.
    private static void AdrP5ALayersSwitchIsNeverTheOldPictureFormOfTheBrief()
    {
        P5Host host = P5Locks(one => { one.Layers.Add(new P5Layer(2, "Cross") { Version = 3, Places = [812], Pieces = [7], Orbits = [3], Groups = ["set/ring"] }); one.Layers.Add(new P5Layer(10, "Ring", false)); one.Locked.Add(5); }); LockLayers locks = host.Locks!;
        string Looks() => string.Join(" ", locks.Rows().Select(row => row.Name + ":" + row.Word));
        const string gone = "Cross:not known yet Ring:not known yet O05:not known yet", stands = "Cross:closed Ring:open O05:closed";
        Equal(Looks(), stands, "in the host's order"); Equal(locks.Rows()[0].Holds, "1 place, 1 piece, ring, O03"); Equal(locks.Policy, CheckMode.Strict); Equal(locks.Note, null);
        // After a commit, a step back, a refused act and one whose end nobody knows, the look is gone until the host has answered.
        foreach (var (what, act) in new (string, Action)[]
        {
            ("commit", () => { host.State++; host.Tell(way: HistoryWay.Step); }), ("step back", () => { host.State--; host.Tell(way: HistoryWay.Undo); }), ("step forward", () => { host.State++; host.Tell(way: HistoryWay.Redo); }),
            ("refused", () => host.Tell(CommandOutcome.Refused, "operation.commit", "no")), ("unknown", () => host.Tell(CommandOutcome.Unknown, "operation.commit")), ("a lock's row", () => host.Tell(CommandOutcome.Committed, "protection.layer.switch")),
        })
        {
            act(); Equal(Looks(), gone, what); Equal(locks.Note, SolveRail.EarlierState, what); Check(locks.Rows().All(row => row.Slots == null && row.Why == null && row.Holds == "not known yet"), what); Equal(locks.Policy, null, what);
            // A turn that still moves lets nothing be read: the old look does not come back meanwhile.
            locks.Step(true, true); Equal(Looks(), gone, what + ", while it moves"); host.Frames(1); Equal(Looks(), stands, what); Equal(host.Sent.Count, 0, what + " sent something");
        }
        int reads = host.Reads; host.Tell(CommandOutcome.NoEffect); host.Tell(CommandOutcome.Committed, "view.focus"); Equal(Looks(), stands, "nothing changed"); host.Frames(3); Equal(host.Reads, reads);
        // A late answer: the layer was opened while the host answered.
        host.State++; host.Tell(); host.Meanwhile = () => { host.Layers[0].On = false; host.Workspace++; host.Tell(CommandOutcome.Committed, "protection.layer.switch"); }; host.Frames(1); Equal(Looks(), gone, "a late answer"); host.Frames(1); Equal(Looks(), "Cross:open Ring:open O05:closed");
        // Another solve has none of these.
        host.Opening = "o2"; host.Layers.Clear(); host.Locked.Clear(); host.Tell(); Equal(locks.Rows().Count, 0, "the layers of the solve before"); Equal(locks.Note, "not known yet"); host.Frames(1); Equal(locks.Note, "nothing is locked"); Check(!locks.Filled, "a part of nothing");
        host.Omitted = 1; host.State++; host.Tell(); host.Frames(1); Equal(locks.Note, "1 more layer not listed"); locks.Close(); Equal(locks.Note, SessionRows.NoSession);
    }

    private static void AdrP5OpeningAsksAndClosingDoesNotFormOfTheBrief() => P5With(() =>
    {
        P5Host host = P5Locks(one => { one.Layers.Add(new P5Layer(2, "Cross") { Version = 3, Places = [812], Orbits = [3, 4] }); one.Layers.Add(new P5Layer(3, "Ring", false) { Orbits = [4] }); one.Layers.Add(new P5Layer(4, "Edge") { Orbits = [4] }); one.Locked.Add(3); }); LockLayers locks = host.Locks!;
        locks.Switch("lock/3"); Equal(locks.Question, null, "closing asks"); Equal(host.Sent.Single(), """protection.layer.switch {"layer":{"record":"lock/3","version":1},"on":true}"""); Equal(locks.Rows()[1].Look, LockLook.NotKnown, "closed before the host said it"); host.Frames(1); Equal(locks.Rows()[1].Look, LockLook.Closed);
        locks.Switch("lock/2"); Equal(host.Sent.Count, 1, "opened without a question"); PressQuestion question = locks.Question!; Equal(question.Words, "Open Cross? Let go: 1 place, O03, O04. O03 stays closed by itself. O04 stays closed in Ring."); P5Plain(question.Words); Sequence(question.Answers, ["Open"]);
        locks.Answer(null); Equal((locks.Question, host.Sent.Count), ((PressQuestion?)null, 1), "no is no"); locks.Answer(0); Equal(host.Sent.Count, 1, "an answer without a question");
        // The solve changed under the question: an answer is for nothing.
        locks.Switch("lock/2"); host.OnPrepare = () => { host.State++; host.Tell(); }; locks.Answer(0); Equal(host.Sent.Count, 1, "an answer to an older question"); Equal(host.Said.Last(), "protection.layer.switch: " + SolveRail.Moved); Equal(locks.Question, null);
        locks.Switch("lock/2"); locks.Answer(0); Equal(host.Sent.Last(), """protection.layer.switch {"layer":{"record":"lock/2","version":3},"on":false,"confirm":true}"""); host.Frames(1); Equal(locks.Rows()[0].Look, LockLook.Open);
        // A press is for what the solver saw: the layer was closed by a key on its way.
        host.OnPrepare = () => { host.Layers[0].On = true; host.Workspace++; host.Tell(CommandOutcome.Committed, "protection.layer.switch"); }; locks.Switch("lock/2"); Equal((locks.Question, host.Sent.Count), ((PressQuestion?)null, 2)); Equal(host.Said.Last(), "protection.layer.switch: " + SolveRail.Moved);
        host.OnPrepare = () => { host.Opening = "o2"; host.Tell(); }; locks.Switch("lock/2"); Equal(host.Said.Last(), "protection.layer.switch: " + SessionRows.OtherSession); Equal(host.Sent.Count, 2);
        locks.Remove("lock/2"); Equal(locks.Question!.Words, "Remove Cross? Let go: 1 place, O03, O04. O03 stays closed by itself. O04 stays closed in Ring."); locks.Answer(0); Equal(host.Sent.Last(), """protection.layer.remove {"layer":{"record":"lock/2","version":4},"confirm":true}"""); host.Frames(1); Equal(locks.Rows().Count, 3);
    });

    // Never: a lock that looks set before the receipt, or without one.
    private static void AdrP5ALockStandsOnlyAfterItsReceiptFormOfTheBrief()
    {
        P5Host host = P5Locks(one => one.Layers.Add(new P5Layer(1, "Cross", false) { Pieces = [7] })); LockLayers locks = host.Locks!; int changes = 0; locks.Changed += () => { changes++; Check(host.Layers[0].On || locks.Rows().All(row => row.Look != LockLook.Closed), "closed before the host closed it"); };
        host.Refuses = "a place has no whole piece on it"; locks.Switch("lock/1"); Equal(locks.Rows()[0].Look, LockLook.NotKnown, "after a refusal"); host.Frames(1); Equal(locks.Rows()[0].Look, LockLook.Open, "a refused lock stands"); Check(changes > 0, "nobody was told");
        host.Busy = "a turn is still being saved"; locks.Switch("lock/1"); Equal(host.Said.Last(), "protection.layer.switch: a turn is still being saved"); Equal(host.Sent.Count, 1); host.Busy = null;
        locks.Switch("lock/1"); host.Frames(1); Equal(locks.Rows()[0].Look, LockLook.Closed); int sent = host.Sent.Count;
        // Nothing opens or closes by itself: not by frames, commits, steps back or forward, or another opening.
        for (int i = 0; i < 5; i++) { host.State++; host.Tell(way: i % 2 == 0 ? HistoryWay.Undo : HistoryWay.Redo); host.Frames(3); } host.Opening = "o2"; host.Tell(); host.Frames(3); Equal(host.Sent.Count, sent, "a row without a press"); Equal(locks.Rows()[0].Look, LockLook.Closed);
    }

    // 5. Orbits that are locked by themselves.
    private static void AdrP5OrbitsByThemselvesFormOfTheBrief()
    {
        P5Host host = P5Locks(one => { one.Locked.UnionWith([3, 5]); one.Layers.Add(new P5Layer(1, "Cross") { Orbits = [7] }); }); LockLayers locks = host.Locks!; Sequence(locks.Rows().Select(row => (row.Key, row.Layer)), [("lock/1", true), ("orbit/3", false), ("orbit/5", false)]);
        locks.Switch("orbit/5"); Equal(locks.Question!.Words, "Open O05? Let go: the whole orbit."); locks.Answer(0); Equal(host.Sent.Single(), """protection.orbit.unlock {"orbit":5,"confirm":true}"""); host.Frames(1); Sequence(host.Locked, [3], "another orbit's lock went"); Equal(locks.Rows()[1].Look, LockLook.Closed);
        locks.Lock(12); Equal(host.Sent.Last(), """protection.orbit.set {"orbits":[3,12]}""", "an orbit that only a layer holds goes along"); host.Frames(1); Sequence(host.Locked, [3, 12]); locks.Lock(12); Equal(host.Said.Last(), "protection.orbit.set: O12 is already closed");
        // One that a layer holds can be locked by itself too, and then stays closed without the layer.
        locks.Lock(7); Equal(host.Sent.Last(), """protection.orbit.set {"orbits":[3,7,12]}"""); host.Frames(1); locks.Switch("orbit/7"); Equal(locks.Question!.Words, "Open O07? Let go: the whole orbit. O07 stays closed in Cross."); locks.Answer(null);
        // A list with something left out would open what it leaves out.
        host.Omitted = 2; host.State++; host.Tell(); int sent = host.Sent.Count; locks.Lock(20); Equal(host.Sent.Count, sent); Equal(host.Said.Last(), "protection.orbit.set: " + LockLayers.NotAll);
        locks.Rename("orbit/3", "Mine"); Equal(host.Said.Last(), "protection.layer.save: " + LockLayers.OrbitIsOne);
    }

    // 6. A layer that cannot be judged.
    private static void AdrP5ALayerThatCannotBeJudgedFormOfTheBrief()
    {
        foreach (var (form, why) in new (JsonNode, string)[] { (JsonValue.Create("its group ring is missing")!, "its group ring is missing"), (new JsonObject { ["why"] = "its group ring is missing" }, "its group ring is missing"), (new JsonObject { ["layer"] = 1 }, "the host gives no reason"), (JsonValue.Create(true)!, "the host gives no reason") })
        {
            P5Host host = P5Locks(one => { one.Layers.Add(new P5Layer(1, "Cross") { Groups = ["set/ring"], Unjudged = form }); one.Layers.Add(new P5Layer(2, "Ring") { Pieces = [7] }); }); LockLayers locks = host.Locks!; LockRow row = locks.Rows()[0];
            Check(row.Look == LockLook.Unjudged && row.Look != locks.Rows()[1].Look && row.Word != locks.Rows()[1].Word, "it looks like any closed layer"); Equal(row.Why, $"Every change of the puzzle is refused while Cross is closed: {why}. Open it to go on."); P5Plain(row.Why); P5Plain(row.Word); Equal(row.Holds, "ring (missing)"); Equal(locks.Rows()[1].Why, null);
            locks.Switch("lock/1"); Check(locks.Question != null, "opening is not offered"); locks.Answer(0); host.Frames(1); Equal((locks.Rows()[0].Look, locks.Rows()[0].Why), (LockLook.Open, (string?)null), "an open layer refuses nothing");
        }
    }

    // 7. What a word would touch.
    private static void AdrP5TouchedLightsUpTheSameLayersFormOfTheBrief()
    {
        const string list = """[{"layer":{"record":"lock/2","version":3},"name":"Cross","step":5,"pieces":[7],"more":0},{"layer":{"record":"lock/10","version":1},"name":"Ring","step":1,"pieces":[8,9],"more":70},{"layer":null,"orbit":5,"name":"O05","step":null,"pieces":[],"more":0}]""";
        P5Host host = P5Locks(one => { one.Layers.Add(new P5Layer(2, "Cross") { Version = 3, Pieces = [7] }); one.Layers.Add(new P5Layer(4, "Free", false) { Pieces = [7] }); one.Layers.Add(new P5Layer(10, "Ring") { Pieces = [8, 9] }); one.Locked.Add(5); }); LockLayers locks = host.Locks!;
        string Lit() => string.Join(" ", locks.Rows().Where(row => row.Touched).Select(row => row.Key));
        IReadOnlyList<LockTouch> said = LockTouch.OfPreview($"{{\"id\":9,\"touched\":{list}}}")!; int reads = host.Reads;
        locks.Preview(9, said); Equal(Lit(), "lock/2 lock/10 orbit/5"); Sequence(locks.Touched.Select(one => one.Name), ["Cross", "Ring", "O05"], "the first is not the first by number"); Sequence(locks.Touched.Select(one => one.Words), ["Cross holds 7, at turn 5", "Ring holds 8, 9 and 70 more, at turn 1", "O05 holds it"]); Equal(locks.Lit.Slots.Count, 0, "slots that nobody told"); Sequence(locks.Lit.Orbits, [5]);
        host.Frames(1); Sequence(locks.Lit.Slots, [20, 21]); host.Frames(1); Sequence(locks.Lit.Slots, [20, 21, 100, 101], "one layer a frame"); host.Frames(5); Equal(host.Reads, reads + 2); Sequence(host.Asked.TakeLast(2), ["""{"read":"solve.locks","layer":{"record":"lock/2","version":3},"slots":true}""", """{"read":"solve.locks","layer":{"record":"lock/10","version":1},"slots":true}"""]);
        // The refused receipt carries the same list and lights the same layers, also when its preview goes.
        host.RefusedTouched = JsonNode.Parse(list)!.AsArray(); host.Refuses = "Cross holds it"; host.Send("operation.commit", "{}", false); Sequence(locks.Touched.Select(one => one.Key), said.Select(one => one.Key)); Equal(Lit(), "", "a lit row before the host has said how it stands"); locks.Preview(null, null); host.Frames(1); Equal(Lit(), "lock/2 lock/10 orbit/5"); host.Frames(2); Sequence(locks.Lit.Slots, [20, 21, 100, 101]);
        // The next receipt ends it, and so does another word.
        host.RefusedTouched = null; host.State++; host.Tell(); host.Frames(1); Equal((Lit(), locks.Touched.Count, locks.Lit.Slots.Count), ("", 0, 0)); locks.Preview(10, said); host.State++; host.Tell(); Equal(locks.Touched.Count, 0, "the preview of an older state");
        locks.Preview(11, said); locks.Preview(12, LockTouch.OfPreview("{\"id\":12,\"touched\":[]}")); Equal(locks.Touched.Count, 0, "another word's layers");
        // Both forms of a receipt, a stale preview, and answers without the list.
        Equal(LockTouch.OfReceipts($"{{\"receipts\":[{{\"sequence\":4,\"code\":\"x\",\"touched\":{list}}},{{\"sequence\":5}}]}}").Single().Key, 4L); Equal(LockTouch.OfPreview($"{{\"stale\":true,\"touched\":{list}}}"), null); Equal(LockTouch.OfPreview("{}"), null); Equal(LockTouch.OfPreview("no"), null); Equal(LockTouch.OfReceipts("no").Count, 0);
        // Out of sight the slots are read all the same, since the views light up.
        locks.Preview(13, said); host.State++; host.RefusedTouched = JsonNode.Parse(list)!.AsArray(); host.Refuses = "no"; host.Send("operation.commit", "{}", false); for (int i = 0; i < 3; i++) locks.Step(false, false); Equal(locks.Lit.Slots.Count, 4);
    }

    private static void AdrP5WhatALayerHoldsIsChangedFromItsMembersFormOfTheBrief() => P5With(() =>
    {
        P5Host host = P5Locks(one => one.Layers.Add(new P5Layer(2, "Cross") { Version = 3, Places = [812], Pieces = [7], Groups = ["set/ring"], Orbits = [3] })); LockLayers locks = host.Locks!;
        locks.Add("lock/2", LockHolds.Place(40)); Equal(host.Sent.Last(), """protection.layer.save {"layer":{"record":"lock/2","version":3},"name":"Cross","holds":{"places":[40,812],"pieces":[7],"groups":["set/ring"],"orbits":[3]},"on":true}"""); Equal(locks.Question, null, "putting in asks");
        locks.Add("lock/2", LockHolds.Place(40)); Equal(host.Said.Last(), $"protection.layer.save: Cross holds {PlaceNames.Place(40)} already"); Equal(host.Sent.Count, 1);
        locks.Rename("lock/2", "  "); Equal(host.Said.Last(), "protection.layer.save: a layer needs a name"); locks.Rename("lock/2", " Star "); Equal(host.Sent.Last(), """protection.layer.save {"layer":{"record":"lock/2","version":4},"name":"Star","holds":{"places":[40,812],"pieces":[7],"groups":["set/ring"],"orbits":[3]},"on":true}""");
        // A member of a closed layer is let go after a question; one of an open layer holds nothing.
        locks.TakeOut("lock/2", LockHolds.Piece(7)); Equal(host.Sent.Count, 2); Equal(locks.Question!.Words, $"Take out of Star? Let go: {PlaceNames.Piece(7)}."); locks.Answer(0); Equal(host.Sent.Last(), """protection.layer.save {"layer":{"record":"lock/2","version":5},"name":"Star","holds":{"places":[40,812],"pieces":[],"groups":["set/ring"],"orbits":[3]},"on":true,"confirm":true}""");
        locks.Switch("lock/2"); locks.Answer(0); locks.TakeOut("lock/2", LockHolds.Orbit(3)); Check(host.Sent.Last().EndsWith("\"orbits\":[]},\"on\":false}", StringComparison.Ordinal), host.Sent.Last()); locks.Add("lock/2", LockHolds.Piece(9)); Equal(host.Said.Last(), "protection.layer.save: Star is open: it holds nothing until you close it");
        // What the solver opened to look into follows the layer.
        host.Frames(2); locks.Look("lock/2"); Equal(locks.DetailNote("lock/2") ?? "read", "read"); host.Frames(2); Sequence(locks.Detail("lock/2")!.Holds.Pieces, [9]); host.State++; host.Tell(); Equal(locks.Detail("lock/2"), null, "members of the state before"); host.Frames(2); Sequence(locks.Detail("lock/2")!.Holds.Places, [40, 812]); locks.Look("lock/2"); Equal(locks.Opened, null);
        // New layers: a name of their own, closed from the start.
        locks.New(LockHolds.None); Equal(host.Sent.Last(), """protection.layer.save {"name":"Layer 1","holds":{"places":[],"pieces":[],"groups":[],"orbits":[]},"on":true}"""); locks.New(LockHolds.Group("set/ring")); Check(host.Sent.Last().Contains("\"name\":\"Layer 2\"", StringComparison.Ordinal), host.Sent.Last());
        // The layer changed under the reading of its members: nothing is written from old ones.
        int sent = host.Sent.Count; host.Frames(2); host.Meanwhile = () => { host.State++; host.Tell(); }; locks.Rename("lock/2", "Other"); Equal(host.Sent.Count, sent); Equal(host.Said.Last(), "protection.layer.save: " + SolveRail.Moved);
    });

    private static void AdrP5TheButtonAtAPieceTakesThePieceFormOfTheBrief() => P5With(() =>
    {
        P5Host host = P5Locks(one => one.Stands[812] = 40); LockLayers locks = host.Locks!;
        locks.ProtectPiece(40); Equal(host.Sent.Last(), """protection.layer.save {"name":"Pieces","holds":{"places":[],"pieces":[40],"groups":[],"orbits":[]},"on":true}""", "the piece and not its place");
        locks.New(LockHolds.None, "Star"); host.Frames(1); locks.ProtectPiece(41); Check(host.Layers.Single(one => one.Name == "Star").Pieces.SetEquals([41]), "the layer that was made last was used last"); locks.Add("lock/1", LockHolds.Piece(42)); locks.ProtectPiece(43); Check(host.Layers[0].Pieces.SetEquals([40, 42, 43]), "the layer that was used last");
        // It went: the one of the name takes its place. Another opening has used none yet.
        locks.Switch("lock/2"); locks.Answer(0); locks.Remove("lock/2"); locks.Answer(0); locks.ProtectPiece(44); Check(host.Layers.Single().Pieces.Contains(44), "a layer that went"); host.Layers.Add(new P5Layer(5, "Edge")); locks.Add("lock/5", LockHolds.Piece(1)); host.Opening = "o2"; host.Tell(); locks.ProtectPiece(45); Check(host.Layers[0].Pieces.Contains(45), "a layer of the opening before");
    });

    private static void AdrP5ADraggedLockAsksWhichFormOfTheBrief() => P5With(() =>
    {
        P5Host host = P5Locks(one => one.Layers.Add(new P5Layer(2, "Cross"))); LockLayers locks = host.Locks!; int sent = 0;
        locks.Drop("lock/2", 40, 812); Equal(locks.Question!.Words, "The piece or its place?"); Sequence(locks.Question.Answers, ["Piece", "Place"]); host.Frames(5); Equal(host.Sent.Count, sent, "something was done before the answer"); locks.Answer(null); Equal(host.Sent.Count, sent);
        locks.Drop("lock/2", 40, 812); locks.Answer(1); Check(host.Layers[0].Places.SetEquals([812]) && host.Layers[0].Pieces.Count == 0, "the place"); locks.Drop("lock/2", 40, 812); locks.Answer(0); Check(host.Layers[0].Pieces.SetEquals([40]) && host.Layers[0].Places.SetEquals([812]), "the piece");
        sent = host.Sent.Count; locks.Drop("lock/2", 41, null); locks.Answer(1); Equal(host.Sent.Count, sent, "a place that is not known"); Equal(host.Said.Last(), "protection.layer.save: its place is not known yet");
        host.Opening = "o2"; host.Layers.Clear(); host.Tell(); locks.Drop(null, 41, 812); locks.Answer(1); Equal((host.Layers.Single().Name, host.Layers[0].Places.Single(), host.Layers[0].Pieces.Count), ("Places", 812, 0));
    });

    private static void AdrP5AGroupFromWhatIsChosenFormOfTheBrief()
    {
        P5Host host = P5Locks(); LockLayers locks = host.Locks!; locks.SaveGroup("ring", false, [9, 7, 9]); Equal(host.Sent.Last(), """set.save {"members":[7,9],"kind":"identity","name":"ring"}"""); locks.SaveGroup(" ring ", true, [812]); Equal(host.Sent.Last(), """set.save {"members":[812],"kind":"position","name":"ring"}""");
        locks.SaveGroup("", false, [7]); Equal(host.Said.Last(), "set.save: a group needs a name"); locks.SaveGroup("ring", false, []); Equal(host.Said.Last(), "set.save: choose pieces or places first"); Equal(host.Sent.Count, 2);
    }

    private static void AdrP5ThePartComesWithTheFirstLockFormOfTheBrief()
    {
        var host = new P5Host(); LockLayers locks = host.Locks = new LockLayers(host); host.Tell(); void Out(int frames) { for (int i = 0; i < frames; i++) locks.Step(false, false); }
        Out(5); Equal((locks.Filled, host.Reads), (false, 1), "once, to know whether there is one"); for (int i = 0; i < 4; i++) { host.State++; host.Tell(way: HistoryWay.Step); Out(2); } Equal(host.Reads, 1, "it reads out of sight at each turn");
        host.Locked.Add(5); host.Protection++; host.Tell(CommandOutcome.Committed, "protection.orbit.set"); Out(5); Equal((locks.Filled, host.Reads), (true, 2)); host.Locked.Clear(); host.Protection++; host.Tell(CommandOutcome.Committed, "protection.orbit.unlock"); Out(5); Check(!locks.Filled, "a part of nothing");
    }

    // The engine as it is: whole orbits alone.
    private static void AdrP5AHostWithoutLayersLocksOrbits()
    {
        P5Host host = P5Locks(one => { one.Layered = false; one.Locked.UnionWith([3, 5]); }); LockLayers locks = host.Locks!; Check(!locks.Built && locks.Filled, "no layers"); Equal(string.Join(" ", locks.Rows().Select(row => row.Name + ":" + row.Word)), "O03:closed O05:closed"); Equal(locks.Note, LockLayers.OrbitsOnly); Equal(locks.Policy, CheckMode.Net);
        int reads = host.Reads; host.State++; host.Tell(); Equal(locks.Rows()[0].Look, LockLook.NotKnown); host.Frames(3); Equal(host.Reads, reads + 1, "it asks again for what is not built");
        foreach (Action act in new Action[] { () => locks.New(LockHolds.None), () => locks.ProtectPiece(7), () => locks.Drop(null, 7, 812), () => locks.SaveGroup("ring", false, [7]) }) { host.Said.Clear(); act(); Equal(host.Said.Single().Split(": ")[1], LockLayers.OrbitsOnly); } Equal(host.Sent.Count, 0, "a row that no engine answers");
        locks.Switch("orbit/5"); locks.Answer(0); Equal(host.Sent.Single(), """protection.orbit.unlock {"orbit":5,"confirm":true}"""); host.Frames(1); Equal(locks.Rows().Single().Name, "O03"); locks.Lock(7); Equal(host.Sent.Last(), """protection.orbit.set {"orbits":[3,7]}""");
    }

    // 8. Next.
    private static P5Host P5Next(Action<P5Host>? as_ = null)
    {
        var host = new P5Host { Orbit = P5Tables.Value.Orbit(812) }; as_?.Invoke(host); host.Strip = new SolveStrip(host, P5Tables.Value.Orbit); host.Tell(); host.Frames(2);
        return host;
    }

    private static void AdrP5NextIsTheSolversAloneFormOfTheBrief() => P5With(() =>
    {
        int piece = P5Other(); P5Host host = P5Next(one => one.Stands[812] = piece); SolveStrip strip = host.Strip!; Equal((strip.KeepsNext, strip.Next, strip.NextWords), (true, (StripNext?)null, "none kept"));
        // Never filled by a commit, a finished orbit, a step back, a switch of the orbit or a restart.
        for (int i = 0; i < 4; i++) { host.State++; host.Tell(way: i == 2 ? HistoryWay.Undo : HistoryWay.Step); host.Frames(2); } host.Orbit = 9; host.Workspace++; host.Tell(); host.Frames(2); host.Opening = "o2"; host.Tell(); host.Frames(2); Equal((host.Sent.Count, strip.Next), (0, (StripNext?)null), "Next without a press"); host.Orbit = P5Tables.Value.Orbit(812);
        strip.KeepNext(); Equal(host.Said.Last(), "target.next.set: " + SolveStrip.ChooseFirst); bool stands = false; strip.Choice = () => new StripChoice(piece, 812, () => stands); strip.KeepNext(); Equal(host.Said.Last(), "target.next.set: " + SolveRail.Moved); Equal(host.Sent.Count, 0);
        stands = true; host.Workspace++; host.Tell(); strip.KeepNext(); Equal(host.Sent.Single(), $"target.next.set {{\"piece\":{piece},\"destination\":{piece}}}"); host.Frames(1); Equal(strip.NextWords, $"{PlaceNames.Piece(piece)} home, now at {PlaceNames.Place(812)}"); Check(!strip.Cells().Any(cell => cell.Value.Contains("home", StringComparison.Ordinal)), "Next stands among the roles");
        // It stands through commits, with its mark until it is read again, and moves only with its piece.
        host.State++; host.Tell(); Check(strip.NextWords.EndsWith(", earlier state", StringComparison.Ordinal), strip.NextWords); host.Frames(2); Equal((strip.Next!.Piece, host.Sent.Count), (piece, 1));
        // In the same orbit it becomes the Target at once.
        strip.ActivateNext(); Equal(strip.Question, null); Equal(host.Sent.Last(), """target.next.activate {"bookmark":{"record":"solving/next","version":2}}"""); host.Frames(1); Equal((host.Target, strip.Next), ((int?)piece, (StripNext?)null)); strip.ActivateNext(); Equal(host.Said.Last(), "target.next.activate: no Next is kept"); strip.ClearNext(); Equal(host.Said.Last(), "target.next.clear: no Next is kept");
        strip.KeepNext(); strip.ClearNext(); Equal(host.Sent.Last(), """target.next.clear {"bookmark":{"record":"solving/next","version":4}}"""); host.Frames(1); Equal(strip.Next, null); Equal(host.Sent.Count, 4);
        // A place alone is what belongs there.
        strip.Choice = () => new StripChoice(null, 812, () => true); strip.KeepNext(); Equal(host.Sent.Last(), """target.next.set {"piece":812,"destination":812}""");
    });

    private static void AdrP5NextOfAnotherOrbitAsksFirstFormOfTheBrief() => P5With(() =>
    {
        int piece = P5Other(), orbit = P5Tables.Value.Orbit(piece)!.Value, other = orbit == 9 ? 10 : 9; P5Host host = P5Next(one => { one.Next = (piece, piece); one.Orbit = other; (one.Target, one.A) = (5000, 5001); }); SolveStrip strip = host.Strip!;
        strip.ActivateNext(); Equal(host.Sent.Count, 0, "it goes to another orbit without a question"); Equal(strip.Question!.Words, $"Go to {OrbitAtlas.Name(orbit)} with {PlaceNames.Piece(piece)} as the Target? Let go: the Target and buffer A. Undo brings them back."); P5Plain(strip.Question.Words); strip.AnswerNext(false); Equal((strip.Question, host.Sent.Count), ((PressQuestion?)null, 0)); strip.AnswerNext(true); Equal(host.Sent.Count, 0, "an answer without a question");
        strip.ActivateNext(); host.State++; host.Tell(); Equal(strip.Question, null, "a question about an older state"); host.Frames(2); strip.ActivateNext(); host.OnPrepare = () => { host.NextVersion++; host.Workspace++; host.Tell(); }; strip.AnswerNext(true); Equal(host.Sent.Count, 0); Equal(host.Said.Last(), "target.next.activate: " + SolveRail.Moved);
        strip.ActivateNext(); strip.AnswerNext(true); Equal(host.Sent.Single(), """target.next.activate {"bookmark":{"record":"solving/next","version":2}}"""); Equal((host.Orbit, host.Target), ((int?)orbit, (int?)piece));
        strip.ActivateNext(); host.Mode = "jumble_on"; host.Tell(); Check(!strip.KeepsNext && strip.Next == null, "Next with Jumble on");
    });

    // The recorded answers of the engine as it is say nothing of Next.
    private static void AdrP5AHostWithoutNextOffersNone() => P5With(() =>
    {
        P5Host host = P5Next(one => one.Nexts = false); SolveStrip strip = host.Strip!; Equal((strip.KeepsNext, strip.Next, strip.NextWords), (false, (StripNext?)null, "not known")); strip.Choice = () => new StripChoice(812, 812, () => true);
        strip.KeepNext(); strip.ActivateNext(); strip.ClearNext(); Equal(host.Sent.Count, 0, "a row that no engine answers"); Sequence(host.Said, new[] { "target.next.set", "target.next.activate", "target.next.clear" }.Select(row => row + ": " + RowWords.NotBuilt));
    });
}
