using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// The round of the ADR changes, P5: the page of a piece, the locks as layers, and Next. solve.piece is answered as
// renderer/bridge/host/src/readings/piece.rs says, solve.locks and the rows of the locks as readings/locks.rs and lock_rows.rs do,
// solve.roles as roles.rs does today. A test whose name ends in FormOfTheBrief stands on a form of P4-H.md that the engine did not
// have when it was written.
internal static partial class Program
{
    static partial void AdrP5Tests(List<(string Name, Action Run)> tests) => tests.AddRange(AdrP5All());

    private static IEnumerable<(string Name, Action Run)> AdrP5All() => new (string, Action)[]
    {
        (nameof(AdrP5StepsOverTwoPages), AdrP5StepsOverTwoPages),
        (nameof(AdrP5ACommitBetweenTwoPagesStartsAgain), AdrP5ACommitBetweenTwoPagesStartsAgain),
        (nameof(AdrP5PendingNullAndNoneOfEachList), AdrP5PendingNullAndNoneOfEachList),
        (nameof(AdrP5ARecordChangedAndThePuzzleDidNot), AdrP5ARecordChangedAndThePuzzleDidNot),
        (nameof(AdrP5APageThatContradictsItselfIsNotShown), AdrP5APageThatContradictsItselfIsNotShown),
        (nameof(AdrP5APlaceIsNoPiece), AdrP5APlaceIsNoPiece),
        (nameof(AdrP5APageFollowsItsPiece), AdrP5APageFollowsItsPiece),
        (nameof(AdrP5NobodyKnownAtAPlace), AdrP5NobodyKnownAtAPlace),
        (nameof(AdrP5TheMacrosKeepTheShelfsOrder), AdrP5TheMacrosKeepTheShelfsOrder),
        (nameof(AdrP5Pins), AdrP5Pins),
        (nameof(AdrP5AReferenceBesideThePresent), AdrP5AReferenceBesideThePresent),
        (nameof(AdrP5AnotherSolveEndsThePages), AdrP5AnotherSolveEndsThePages),
        (nameof(AdrP5ThePageAsksOnceAFrameAndOnlyInSight), AdrP5ThePageAsksOnceAFrameAndOnlyInSight),
        (nameof(AdrP5ALayersSwitchIsNeverTheOldPicture), AdrP5ALayersSwitchIsNeverTheOldPicture),
        (nameof(AdrP5OpeningAsksAndClosingDoesNot), AdrP5OpeningAsksAndClosingDoesNot),
        (nameof(AdrP5ALockStandsOnlyAfterItsReceipt), AdrP5ALockStandsOnlyAfterItsReceipt),
        (nameof(AdrP5OrbitsByThemselves), AdrP5OrbitsByThemselves),
        (nameof(AdrP5ALayerThatCannotBeJudged), AdrP5ALayerThatCannotBeJudged),
        (nameof(AdrP5TouchedLightsUpTheSameLayers), AdrP5TouchedLightsUpTheSameLayers),
        (nameof(AdrP5ARefusalNamesItsLayer), AdrP5ARefusalNamesItsLayer),
        (nameof(AdrP5APlaceByItself), AdrP5APlaceByItself),
        (nameof(AdrP5ABlockAndItsLayer), AdrP5ABlockAndItsLayer),
        (nameof(AdrP5NamesThatAreTypedIntoALayer), AdrP5NamesThatAreTypedIntoALayer),
        (nameof(AdrP5NothingIsLockedOnlyWhereTheListIsEmpty), AdrP5NothingIsLockedOnlyWhereTheListIsEmpty),
        (nameof(AdrP5WhatALayerHoldsIsChangedFromItsMembers), AdrP5WhatALayerHoldsIsChangedFromItsMembers),
        (nameof(AdrP5TheButtonAtAPieceTakesThePiece), AdrP5TheButtonAtAPieceTakesThePiece),
        (nameof(AdrP5ADraggedLockAsksWhich), AdrP5ADraggedLockAsksWhich),
        (nameof(AdrP5AGroupFromWhatIsChosen), AdrP5AGroupFromWhatIsChosen),
        (nameof(AdrP5ThePartComesWithTheFirstLock), AdrP5ThePartComesWithTheFirstLock),
        (nameof(AdrP5AHostWithoutLayersLocksOrbits), AdrP5AHostWithoutLayersLocksOrbits),
        (nameof(AdrP5NextIsTheSolversAloneFormOfTheBrief), AdrP5NextIsTheSolversAloneFormOfTheBrief),
        (nameof(AdrP5NextOfAnotherOrbitAsksFirstFormOfTheBrief), AdrP5NextOfAnotherOrbitAsksFirstFormOfTheBrief),
        (nameof(AdrP5AHostWithoutNextOffersNone), AdrP5AHostWithoutNextOffersNone),
        (nameof(AdrP5NothingMovesUnderThePointer), AdrP5NothingMovesUnderThePointer),
        (nameof(AdrP5TheRowsOfAPage), AdrP5TheRowsOfAPage),
        (nameof(AdrP5TheRowsOfTheLocks), AdrP5TheRowsOfTheLocks),
        (nameof(AdrP5APlaceIsNamedWithItsSign), AdrP5APlaceIsNamedWithItsSign),
        (nameof(AdrP5WhatIsChosenForALayer), AdrP5WhatIsChosenForALayer),
        (nameof(AdrP5ARowMeansThePlaceOfItsPage), AdrP5ARowMeansThePlaceOfItsPage),
        (nameof(AdrP5WhatWasTypedStaysWhereNothingWent), AdrP5WhatWasTypedStaysWhereNothingWent),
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
        // An engine from before the last push of P5-H puts a place into an open layer too.
        public bool Older;
        public readonly List<P5Layer> Layers = new();
        public readonly SortedSet<int> Locked = new();
        public int Omitted;
        public (int Piece, int To)? Next;
        public long NextVersion = 1;
        public int? Orbit = 3, Target, A, B;
        public string? Refuses, Busy, NoPage;
        public readonly Dictionary<string, SortedSet<int>> Blocks = new() { ["current"] = [], ["home"] = [] };
        public readonly HashSet<string> Sets = new();
        public Action? OnPrepare, Meanwhile;
        public readonly List<string> Sent = new(), Said = new(), Asked = new();
        public PiecePages? Pages;
        public LockLayers? Locks;
        public SolveStrip? Strip;
        public CommandReceipt? Last;
        private string? Code;
        private long sequence;
        private const string Gone = "This layer is gone, or it was changed since.";

        private JsonObject Revision => new() { ["session"] = "solve", ["epoch"] = 1, ["identity"] = "full", ["mode"] = Mode, ["head"] = "e" + State, ["state"] = State, ["workspace"] = Workspace, ["protection"] = Protection, ["digest"] = "d" + State };
        public SolveMoment Moment => SolveMoment.Of(Opening, Revision.ToJsonString())!;

        public CommandReceipt Tell(CommandOutcome outcome = CommandOutcome.Committed, string? row = null, string? message = null, HistoryWay? way = null, string? code = null, ulong? preview = null)
        {
            Last = new K2MacHost().Receipt(outcome, message) with { Sequence = ++sequence, Moment = Moment, Row = row, EngineRevision = Engine, Way = way, Code = code, Preview = preview };
            Pages?.Take(Last); Locks?.Take(Last); Strip?.Take(Last);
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
        public readonly List<string> Told = new();
        void IRailHost.Tell(string row, string words) { P5Plain(words); Told.Add(row + ": " + words); }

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
            ["groups"] = new JsonArray(one.Groups.Select(group => (JsonNode)new JsonObject { ["name"] = group.Split('/')[1], ["kind"] = "position", ["members"] = 40, ["missing"] = one.Unjudged != null }).ToArray()), ["slots"] = 212, ["unjudged"] = one.Unjudged?.DeepClone(),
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
                case "solve.piece" when NoPage is { } no: (code, message) = ("KN5:state.unavailable", no); break;
                case "solve.piece": value = Page(asked); break;
                case "solve.roles": value = Roles(); break;
                case "solve.locks" when !Layered: (code, message) = (P5NotBuilt, "`solve.locks` is not in this build yet"); break;
                case "solve.locks": value = Lock(asked); if (value == null) (code, message) = ("KN5:stale.revision_changed", Gone); break;
                case "object.find":
                    string name = (string)asked["text"]!; bool ofPiece = !name.StartsWith('@'); int place = Enumerable.Range(0, 2000).First(id => PlaceNames.Piece(id) == name.TrimStart('@'));
                    value = new JsonObject { ["object"] = new JsonObject { ["kind"] = ofPiece ? "piece" : "position", ["id"] = place, ["name"] = name }, ["places"] = Mode == "jumble_off" ? new JsonObject { ["home"] = new JsonArray(0), ["slots"] = null, ["cell"] = null, ["occupant"] = Stands.GetValueOrDefault(place, place) } : null };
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
            string Asks(string name) => $"The layer {name} is closed, and this lets go of something that it holds. Confirm it.";
            string? Holds(string record) => Layers.FirstOrDefault(one => one.On && one.Groups.Contains(record)) is { } by ? $"The layer {by.Name} is closed and holds the {record.Replace('/', ' ')}, which cannot change until it is open." : null;
            switch (row)
            {
                case "protection.layer.switch":
                    if (Named() is not { } switched) return Gone;
                    if (!(bool)given["on"]! && !confirmed) return Asks(switched.Name);
                    (switched.On, switched.Version) = ((bool)given["on"]!, switched.Version + 1); return null;
                case "protection.layer.remove": return Named() is not { } gone ? Gone : gone.On && !confirmed ? Asks(gone.Name) : Layers.Remove(gone) ? null : "";
                case "protection.layer.save":
                    P5Layer? layer = given.AsObject().ContainsKey("layer") ? Named() : new P5Layer(Layers.Select(one => one.Number).DefaultIfEmpty().Max() + 1, "");
                    if (layer == null) return Gone;
                    SortedSet<int> Set(string field) => new(given["holds"]![field]!.AsArray().Select(one => (int)one!));
                    var groups = new SortedSet<string>(given["holds"]!["groups"]!.AsArray().Select(one => (string)one!), StringComparer.Ordinal);
                    if (layer.On && !confirmed && Layers.Contains(layer) && (layer.Places.Except(Set("places")).Any() || layer.Pieces.Except(Set("pieces")).Any() || layer.Orbits.Except(Set("orbits")).Any() || layer.Groups.Except(groups).Any())) return Asks(layer.Name);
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
                case "protection.position.protect":
                    Equal((string)given["mode"]!, "exact", "a place is locked with the piece as it is turned"); int place = (int)given["position"]!;
                    P5Layer[] named = Layers.Where(one => one.Name == "Places").OrderBy(one => one.Number).ToArray();
                    if (!Older && named.Length > 0 && !named.Any(one => one.On)) return $"The layer Places is open, and an open layer holds nothing. Close it first, and it takes the place {place}.";
                    if (named.FirstOrDefault(one => Older || one.On) is not { } places) Layers.Add(places = new P5Layer(Layers.Select(one => one.Number).DefaultIfEmpty().Max() + 1, "Places") { Version = 0 });
                    if (!places.Places.Add(place)) return $"The layer Places holds the place {place} already.";
                    places.Version++; return null;
                case "protection.position.release":
                    Equal((string)given["mode"]!, "both"); if (Layers.FirstOrDefault(one => one.Name == "Places" && one.Places.Contains((int)given["position"]!)) is not { } from) return $"The layer Places does not hold the place {given["position"]}.";
                    if (from.On && !confirmed) return Asks("Places");
                    from.Places.Remove((int)given["position"]!); from.Version++; return null;
                case "set.save":
                    string set = "set/" + (string)given["name"]!;
                    if (Holds(set) is { } held) return held;
                    if (Sets.Contains(set) && (bool?)given["replace"] != true) { Code = LockLayers.GroupStands; return "a saved set has this name"; }
                    Sets.Add(set); return null;
                case "block.add_current" or "block.add_home":
                    string block = row["block.add_".Length..]; if (Holds("block/" + block) is { } kept) return kept;
                    Equal(given["revision"] != null, block == "current", "the revision of a block"); Equal((string)given["mode"]!, "exact"); Blocks[block].UnionWith(given["positions"]!.AsArray().Select(one => (int)one!)); return null;
                case "block.remove":
                    int goes = (int)given["requirement"]!["position"]!; string[] having = Blocks.Where(one => one.Value.Contains(goes) && ((string?)given["requirement"]!["block"] ?? one.Key) == one.Key).Select(one => one.Key).ToArray();
                    if (having.Length != 1) return having.Length == 0 ? $"No block has the place {goes}." : $"Both blocks have the place {goes}. Say of which one it goes.";
                    if (Holds("block/" + having[0]) is { } stays) return stays;
                    Blocks[having[0]].Remove(goes); return null;
                default: return "no such row";
            }
        }

        public SentCall Send(string row, string args, bool confirms)
        {
            Sent.Add(row + " " + args); JsonNode given = JsonNode.Parse(args)!; bool confirmed = (bool?)given["confirm"] == true;
            Check(confirms == confirmed, "a confirmation goes without the solver's second press: " + row); Check(!args.Contains("null", StringComparison.Ordinal), "an argument that is left out goes as null: " + args);
            Code = null; string? refused = Refuses ?? Row(row, given, confirmed); Refuses = null;
            if (refused == null) { Workspace++; if (row.StartsWith("protection.", StringComparison.Ordinal)) Protection++; }
            return new SentCall(SentState.Ended) { Receipt = Tell(refused == null ? CommandOutcome.Committed : CommandOutcome.Refused, row, refused, code: refused == null ? null : Code ?? "KN5:input.named_object_invalid", preview: (ulong?)given["preview"]) };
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

    // A filter, a group or a macro was saved and the puzzle did not change: the page reads their names again, and its steps stand.
    private static void AdrP5ARecordChangedAndThePuzzleDidNot() => P5With(() =>
    {
        int piece = P5Other(), other = P5Other(2); P5Host host = P5Pages(one => { one.Steps(piece).Add((5, 812, 812)); }); PiecePages pages = host.Pages!; pages.Choose(other, null); pages.Pin(pages.Chosen); pages.Choose(piece, null); PiecePage page = pages.Chosen!, kept = pages.Pinned[0]; host.Frames(2); pages.Show(kept); host.Frames(2); pages.Show(page);
        foreach (string row in new[] { "filter.save", "set.save", "macro.save", "block.add_home", "desk.undo" })
        {
            host.Filters = ["ring", row]; host.Tell(CommandOutcome.Committed, row); Equal((page.Filters.Note, kept.Filters.Note, page.Steps.Note), (SolveRail.EarlierState, SolveRail.EarlierState, (string?)null), row);
            host.Frames(1); Sequence(page.Filters.Items!, ["ring", row]); Equal(page.Filters.Note, null); pages.Show(kept); host.Frames(1); Sequence(kept.Filters.Items!, ["ring", row], "the pinned page"); pages.Show(page);
        }
        int reads = host.Reads; host.Tell(CommandOutcome.Committed, "view.focus"); host.Tell(CommandOutcome.Refused, "filter.save", "no"); host.Frames(3); Equal(host.Reads, reads, "a view or a refusal reads the page again"); Equal(page.Filters.Note, null);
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
    private static void AdrP5ALayersSwitchIsNeverTheOldPicture()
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

    private static void AdrP5OpeningAsksAndClosingDoesNot() => P5With(() =>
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
    private static void AdrP5ALockStandsOnlyAfterItsReceipt()
    {
        P5Host host = P5Locks(one => one.Layers.Add(new P5Layer(1, "Cross", false) { Pieces = [7] })); LockLayers locks = host.Locks!; int changes = 0; locks.Changed += () => { changes++; Check(host.Layers[0].On || locks.Rows().All(row => row.Look != LockLook.Closed), "closed before the host closed it"); };
        host.Refuses = "a place has no whole piece on it"; locks.Switch("lock/1"); Equal(locks.Rows()[0].Look, LockLook.NotKnown, "after a refusal"); host.Frames(1); Equal(locks.Rows()[0].Look, LockLook.Open, "a refused lock stands"); Check(changes > 0, "nobody was told");
        host.Busy = "a turn is still being saved"; locks.Switch("lock/1"); Equal(host.Said.Last(), "protection.layer.switch: a turn is still being saved"); Equal(host.Sent.Count, 1); host.Busy = null;
        locks.Switch("lock/1"); host.Frames(1); Equal(locks.Rows()[0].Look, LockLook.Closed); int sent = host.Sent.Count;
        // Nothing opens or closes by itself: not by frames, commits, steps back or forward, or another opening.
        for (int i = 0; i < 5; i++) { host.State++; host.Tell(way: i % 2 == 0 ? HistoryWay.Undo : HistoryWay.Redo); host.Frames(3); } host.Opening = "o2"; host.Tell(); host.Frames(3); Equal(host.Sent.Count, sent, "a row without a press"); Equal(locks.Rows()[0].Look, LockLook.Closed);
    }

    // 5. Orbits that are locked by themselves.
    private static void AdrP5OrbitsByThemselves()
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
    private static void AdrP5ALayerThatCannotBeJudged()
    {
        foreach (var (form, why) in new (JsonNode, string)[] { (JsonValue.Create("its group ring is missing")!, "its group ring is missing"), (JsonValue.Create(true)!, "the host gives no reason") })
        {
            P5Host host = P5Locks(one => { one.Layers.Add(new P5Layer(1, "Cross") { Groups = ["set/ring"], Unjudged = form }); one.Layers.Add(new P5Layer(2, "Ring") { Pieces = [7] }); }); LockLayers locks = host.Locks!; LockRow row = locks.Rows()[0];
            Check(row.Look == LockLook.Unjudged && row.Look != locks.Rows()[1].Look && row.Word != locks.Rows()[1].Word, "it looks like any closed layer"); Equal(row.Why, $"Every change of the puzzle is refused while Cross is closed: {why}. Open it to go on."); P5Plain(row.Why); P5Plain(row.Word); Equal(row.Holds, "ring (missing)"); Equal(locks.Rows()[1].Why, null);
            locks.Switch("lock/1"); Check(locks.Question != null, "opening is not offered"); locks.Answer(0); host.Frames(1); Equal((locks.Rows()[0].Look, locks.Rows()[0].Why), (LockLook.Open, (string?)null), "an open layer refuses nothing");
        }
    }

    // 7. What a word would touch.
    private static void AdrP5TouchedLightsUpTheSameLayers()
    {
        const string list = """[{"layer":{"record":"lock/2","version":3},"name":"Cross","step":5,"pieces":[7],"more":0},{"layer":{"record":"lock/10","version":1},"name":"Ring","step":1,"pieces":[8,9],"more":70},{"layer":null,"orbit":5,"name":"O05","step":null,"pieces":[],"more":0}]""";
        static string Answer(string touched, bool stale = false) => $"{{\"type\":\"operation_preview\",\"preview\":9,\"stale\":{(stale ? "true" : "false")},\"value\":{{}},\"effect\":{{\"touched\":{touched}}}}}";
        const string refusal = "The layer Ring is closed and holds 72 pieces that turn 1 would move, the first of them piece 8.";
        P5Host host = P5Locks(one => { one.Layers.Add(new P5Layer(2, "Cross") { Version = 3, Pieces = [7] }); one.Layers.Add(new P5Layer(4, "Free", false) { Pieces = [7] }); one.Layers.Add(new P5Layer(10, "Ring") { Pieces = [8, 9] }); one.Locked.Add(5); }); LockLayers locks = host.Locks!;
        string Lit() => string.Join(" ", locks.Rows().Where(row => row.Touched).Select(row => row.Key));
        IReadOnlyList<LockTouch> said = LockTouch.OfPreview(Answer(list))!; int reads = host.Reads;
        locks.Preview(9, said); Equal(Lit(), "lock/2 lock/10 orbit/5"); Check(!locks.Refuses, "a preview refuses nothing"); Sequence(locks.Touched.Select(one => one.Name), ["Cross", "Ring", "O05"], "the first is not the first by number"); Sequence(locks.Touched.Select(one => one.Words), ["Cross holds 7, at turn 5", "Ring holds 8, 9 and 70 more, at turn 1", "O05 holds it"]); Equal(locks.Lit.Slots.Count, 0, "slots that nobody told"); Sequence(locks.Lit.Orbits, [5]);
        host.Frames(1); Sequence(locks.Lit.Slots, [20, 21]); host.Frames(1); Sequence(locks.Lit.Slots, [20, 21, 100, 101], "one layer a frame"); host.Frames(5); Equal(host.Reads, reads + 2); Sequence(host.Asked.TakeLast(2), ["""{"read":"solve.locks","layer":{"record":"lock/2","version":3},"slots":true}""", """{"read":"solve.locks","layer":{"record":"lock/10","version":1},"slots":true}"""]);
        Check(ReferenceEquals(locks.Lit.Slots, locks.Lit.Slots), "what lights up is worked out at each asking");
        // The refused receipt names one layer and lights all that its preview touches, also while that preview stands on and when it goes.
        host.Refuses = refusal; host.Send("operation.commit", """{"preview":9}""", false); Sequence(locks.Touched.Select(one => one.Key), said.Select(one => one.Key)); Check(locks.Refuses, "a refusal looks like a preview"); Equal(Lit(), "", "a lit row before the host has said how it stands");
        locks.Preview(9, said); locks.Preview(9, LockTouch.OfPreview(Answer(list))); Check(locks.Refuses, "the preview that was refused stands on, and took the refusal away"); locks.Preview(null, null); host.Frames(1); Equal(Lit(), "lock/2 lock/10 orbit/5"); host.Frames(2); Sequence(locks.Lit.Slots, [20, 21, 100, 101]);
        // The next receipt ends it, and so does another word.
        host.State++; host.Tell(); host.Frames(1); Equal((Lit(), locks.Touched.Count, locks.Lit.Slots.Count, locks.Refuses), ("", 0, 0, false)); locks.Preview(10, said); host.State++; host.Tell(); Equal(locks.Touched.Count, 0, "the preview of an older state");
        locks.Preview(11, said); locks.Preview(12, LockTouch.OfPreview(Answer("[]"))); Equal(locks.Touched.Count, 0, "another word's layers");
        host.Refuses = refusal; host.Send("operation.commit", """{"preview":12}""", false); Check(locks.Refuses, "refused without a list"); locks.Preview(12, null); Check(locks.Refuses, "the same preview told again"); locks.Preview(13, null); Check(!locks.Refuses && locks.Touched.Count == 0, "another word stands now");
        Equal(LockTouch.OfPreview(Answer(list, true)), null); Equal(LockTouch.OfPreview("{}"), null); Equal(LockTouch.OfPreview("no"), null); Equal(LockTouch.OfPreview(Answer("[{\"layer\":{\"record\":\"lock/2\",\"version\":3},\"name\":\"Cross\",\"step\":null,\"pieces\":[],\"more\":0,\"unjudged\":\"set ring is missing\"}]"))!.Single().Words, "Cross cannot be judged: set ring is missing. Open it to go on");
        // Out of sight the slots are read all the same, since the views light up.
        locks.Preview(14, said); host.State++; host.Refuses = refusal; host.Send("operation.commit", """{"preview":14}""", false); for (int i = 0; i < 3; i++) locks.Step(false, false); Equal(locks.Lit.Slots.Count, 4);
    }

    // Each sentence of the engine (locks.rs, lock_rows.rs) names its layer: of a turn, of a set or a block, and of a step back of the desk.
    private static void AdrP5ARefusalNamesItsLayer()
    {
        P5Host host = P5Locks(one => { one.Layers.Add(new P5Layer(1, "A") { Pieces = [7] }); one.Layers.Add(new P5Layer(2, "A is closed and B", true) { Groups = ["set/ring", "block/current"] }); one.Layers.Add(new P5Layer(3, "Off", false)); }); LockLayers locks = host.Locks!;
        foreach (var (row, message, key, words) in new[]
        {
            ("twist.execute", "The layer A is closed and holds piece 7, which turn 1 would move.", "lock/1", "A holds 7, at turn 1"), ("jumble.turn", "The layer A is closed and holds piece 7, which this would move.", "lock/1", "A holds 7"),
            ("operation.commit", "The layer A is closed and B is closed and holds 3 pieces that turn 12 would move, the first of them piece 9.", "lock/2", "A is closed and B holds 9 and 2 more, at turn 12"),
            ("operation.commit", "The layer A is closed and holds orbits that turn 2 would change.", "lock/1", "A holds it, at turn 2"), ("twist.execute", "The layer A is closed and cannot be judged: no piece stands whole on the place 812. Open it first.", "lock/1", "A cannot be judged: no piece stands whole on the place 812. Open it to go on"),
            ("set.save", "The layer A is closed and B is closed and holds the set ring, which cannot change until it is open.", "lock/2", "A is closed and B holds the set ring, which stays as it is until A is closed and B is open"),
            ("block.remove", "The layer A is closed and B is closed and holds the block current, which cannot change until it is open.", "lock/2", "A is closed and B holds the block current, which stays as it is until A is closed and B is open"),
            ("desk.undo", "The layer A is closed and B is closed and holds the block current, which cannot change until it is open.", "lock/2", "A is closed and B holds the block current, which stays as it is until A is closed and B is open"),
        })
        {
            host.Tell(CommandOutcome.Refused, row, message); Equal(locks.Touched.Single().Key, key, message); Equal(locks.Touched[0].Words, words, message); host.Frames(1); Equal(locks.Rows().Single(one => one.Touched).Key, key, message);
        }
        foreach (string other in new[] { "The disk is full.", "The layer Off is closed and holds piece 7, which turn 1 would move.", "The layer A is closed, and this lets go of something that it holds. Confirm it.", "The layer Z is closed and holds piece 7, which turn 1 would move." })
        { host.Tell(CommandOutcome.Refused, "twist.execute", other); host.Frames(1); Equal(locks.Touched.Count, 0, other); }
        // A layer that came since the locks were read: the sentence waits for them.
        host.Layers.Add(new P5Layer(9, "Z")); host.Tell(CommandOutcome.Refused, "twist.execute", "The layer Z is closed and holds piece 7, which turn 1 would move."); Equal(locks.Touched.Count, 0); host.Frames(1); Equal(locks.Touched.Single().Key, "lock/9");
    }

    // A lock of one place goes into the host's layer "Places", and the window says whether that layer holds it yet.
    private static void AdrP5APlaceByItself() => P5With(() =>
    {
        P5Host host = P5Locks(); LockLayers locks = host.Locks!; string at = PlaceNames.Place(812);
        locks.LockPlace(812); Equal(host.Sent.Single(), """protection.position.protect {"position":812,"mode":"exact"}"""); Equal(host.Told.Single(), $"protection.position.protect: Places is closed and holds {at}"); Equal((locks.Rows().Single().Name, locks.Rows()[0].Look), ("Places", LockLook.Closed));
        // An open layer holds nothing, so the host refuses it there, and no sentence says that the place is held.
        host.Layers[0].On = false; host.Layers[0].Version++; host.Tell(CommandOutcome.Committed, "protection.layer.switch"); locks.LockPlace(40); Equal((host.Last!.Outcome, host.Told.Count), (CommandOutcome.Refused, 1)); host.Frames(3); Equal((host.Told.Count, locks.Rows()[0].Look), (1, LockLook.Open));
        host.Older = true; locks.LockPlace(40); Equal(host.Told.Last(), "protection.position.protect: Places is open: it holds nothing until you close it"); Equal(host.Told.Count, 2);
        locks.LockPlace(40); Equal(host.Told.Count, 2, "a refused lock says that it stands"); host.Frames(3); Equal(host.Told.Count, 2);
        // An open layer lets it go at once, a closed one after a question, and a place that is not in it is said.
        locks.FreePlace(40); Equal(host.Sent.Last(), """protection.position.release {"position":40,"mode":"both"}"""); Equal(locks.Question, null);
        host.Layers[0].On = true; host.Tell(CommandOutcome.Committed, "protection.layer.switch"); int sent = host.Sent.Count; locks.FreePlace(812); Equal(host.Sent.Count, sent, "let go without a question"); Equal(locks.Question!.Words, $"Take out of Places? Let go: {at}."); locks.Answer(0); Equal(host.Sent.Last(), """protection.position.release {"position":812,"mode":"both","confirm":true}"""); Equal(host.Layers[0].Places.Count, 0);
        locks.FreePlace(7); Equal(host.Said.Last(), $"protection.position.release: Places does not hold {PlaceNames.Place(7)}"); Equal(host.Sent.Count, sent + 1);
        // Of two layers with that name, what is said is of the one that took the place.
        foreach (bool older in new[] { false, true })
        {
            host = P5Locks(one => { one.Older = older; one.Layers.Add(new P5Layer(1, "Places", on: false)); one.Layers.Add(new P5Layer(2, "Places")); }); host.Locks!.LockPlace(812);
            Equal(host.Told.Single(), "protection.position.protect: " + (older ? "Places is open: it holds nothing until you close it" : $"Places is closed and holds {at}"), "said of the other layer");
        }
    });

    // The solver's blocks, and a closed layer that holds one.
    private static void AdrP5ABlockAndItsLayer() => P5With(() =>
    {
        P5Host host = P5Locks(); LockLayers locks = host.Locks!; string now = host.Moment.Revision();
        locks.AddToBlock(false, [812, 40, 812]); Equal(host.Sent.Last(), $"block.add_current {{\"positions\":[40,812],\"mode\":\"exact\",\"revision\":{now}}}"); locks.AddToBlock(true, [812]); Equal(host.Sent.Last(), """block.add_home {"positions":[812],"mode":"exact"}"""); locks.AddToBlock(true, []); Equal(host.Said.Last(), "block.add_home: choose a place first");
        locks.TakeFromBlock(812, null); Equal(host.Last!.Message, "Both blocks have the place 812. Say of which one it goes."); locks.TakeFromBlock(812, "home"); Equal(host.Sent.Last(), """block.remove {"requirement":{"position":812,"block":"home"}}"""); Check(host.Blocks["home"].Count == 0 && host.Blocks["current"].Count == 2, "the other block's place went");
        locks.New(LockHolds.Group("block/current"), "Cross"); int sent = host.Sent.Count; locks.TakeFromBlock(40, null); Equal(host.Last!.Outcome, CommandOutcome.Refused); Equal(host.Sent.Count, sent + 1); host.Frames(1); Equal((locks.Touched.Single().Name, locks.Rows().Single().Touched), ("Cross", true)); Equal(locks.Touched[0].Words, "Cross holds the block current, which stays as it is until Cross is open");
        P5Plain(LockLayers.Joined("current")); Equal(LockLayers.Joined("home"), "the block home is together");
    });

    // What is typed beside "Add".
    private static void AdrP5NamesThatAreTypedIntoALayer() => P5With(() =>
    {
        P5Host host = P5Locks(one => one.Layers.Add(new P5Layer(2, "Cross"))); LockLayers locks = host.Locks!; string piece = PlaceNames.Piece(40), place = PlaceNames.Place(812);
        locks.AddNamed("lock/2", $" o05, {piece}, {place}, ring, Block current "); P5Layer layer = host.Layers[0]; Check(layer.Orbits.SetEquals([5]) && layer.Pieces.SetEquals([40]) && layer.Places.SetEquals([812]) && layer.Groups.SetEquals(["set/ring", "block/current"]), host.Sent.LastOrDefault() ?? "nothing was sent");
        int sent = host.Sent.Count; locks.AddNamed("lock/2", "  , "); Equal(host.Said.Last(), "protection.layer.save: choose pieces or places first"); Equal(host.Sent.Count, sent);
        // The solve changed while a name was read: nothing is written from it.
        host.Meanwhile = () => { host.State++; host.Tell(); }; locks.AddNamed("lock/2", PlaceNames.Piece(41)); Equal(host.Sent.Count, sent); Check(host.Said.Last().StartsWith("protection.layer.save: ", StringComparison.Ordinal), host.Said.Last());
    });

    // Nothing is locked where the host's list is empty, and only there: a copy for practice brings its layers along.
    private static void AdrP5NothingIsLockedOnlyWhereTheListIsEmpty()
    {
        var host = new P5Host(); var locks = host.Locks = new LockLayers(host); Equal(locks.Note, SessionRows.NoSession); host.Tell(); Equal(locks.Note, PiecePage.NotYet); host.Frames(1); Equal(locks.Note, "nothing is locked");
        host.Layers.Add(new P5Layer(1, "Cross")); host.State++; host.Tell(); Equal(locks.Note, SolveRail.EarlierState, "an empty list of the state before says that nothing is locked"); host.Frames(1); Equal(locks.Note, null);
    }

    private static void AdrP5WhatALayerHoldsIsChangedFromItsMembers() => P5With(() =>
    {
        P5Host host = P5Locks(one => one.Layers.Add(new P5Layer(2, "Cross") { Version = 3, Places = [812], Pieces = [7], Groups = ["set/ring"], Orbits = [3] })); LockLayers locks = host.Locks!;
        locks.Add("lock/2", LockHolds.Place(40)); Equal(host.Sent.Last(), """protection.layer.save {"layer":{"record":"lock/2","version":3},"name":"Cross","holds":{"places":[40,812],"pieces":[7],"groups":["set/ring"],"orbits":[3]},"on":true}"""); Equal(locks.Question, null, "putting in asks");
        locks.Add("lock/2", LockHolds.Place(40)); Equal(host.Said.Last(), $"protection.layer.save: Cross holds {PlaceNames.Place(40)} already"); Equal(host.Sent.Count, 1);
        locks.Rename("lock/2", "  "); Equal(host.Said.Last(), "protection.layer.save: a layer needs a name"); locks.Rename("lock/2", " Star "); Equal(host.Sent.Last(), """protection.layer.save {"layer":{"record":"lock/2","version":4},"name":"Star","holds":{"places":[40,812],"pieces":[7],"groups":["set/ring"],"orbits":[3]},"on":true}""");
        // A member of a closed layer is let go after a question; one of an open layer holds nothing.
        locks.TakeOut("lock/2", LockHolds.Piece(7)); Equal(host.Sent.Count, 2); Equal(locks.Question!.Words, $"Take out of Star? Let go: {PlaceNames.Piece(7)}."); locks.Answer(0); Equal(host.Sent.Last(), """protection.layer.save {"layer":{"record":"lock/2","version":5},"name":"Star","holds":{"places":[40,812],"pieces":[],"groups":["set/ring"],"orbits":[3]},"on":true,"confirm":true}""");
        locks.Switch("lock/2"); locks.Answer(0); locks.TakeOut("lock/2", LockHolds.Orbit(3)); Check(host.Sent.Last().EndsWith("\"orbits\":[]},\"on\":false}", StringComparison.Ordinal), host.Sent.Last()); locks.Add("lock/2", LockHolds.Piece(9)); Equal(host.Told.Last(), "protection.layer.save: Star is open: it holds nothing until you close it");
        // What the solver opened to look into follows the layer.
        host.Frames(2); locks.Look("lock/2"); Equal(locks.DetailNote("lock/2") ?? "read", "read"); host.Frames(2); Sequence(locks.Detail("lock/2")!.Holds.Pieces, [9]); host.State++; host.Tell(); Equal(locks.Detail("lock/2"), null, "members of the state before"); host.Frames(2); Sequence(locks.Detail("lock/2")!.Holds.Places, [40, 812]); locks.Look("lock/2"); Equal(locks.Opened, null);
        // New layers: a name of their own, closed from the start.
        locks.New(LockHolds.None); Equal(host.Sent.Last(), """protection.layer.save {"name":"Layer 1","holds":{"places":[],"pieces":[],"groups":[],"orbits":[]},"on":true}"""); locks.New(LockHolds.Group("set/ring")); Check(host.Sent.Last().Contains("\"name\":\"Layer 2\"", StringComparison.Ordinal), host.Sent.Last());
        // The layer changed under the reading of its members: nothing is written from old ones.
        int sent = host.Sent.Count; host.Frames(2); host.Meanwhile = () => { host.State++; host.Tell(); }; locks.Rename("lock/2", "Other"); Equal(host.Sent.Count, sent); Equal(host.Said.Last(), "protection.layer.save: " + SolveRail.Moved);
    });

    private static void AdrP5TheButtonAtAPieceTakesThePiece() => P5With(() =>
    {
        P5Host host = P5Locks(one => one.Stands[812] = 40); LockLayers locks = host.Locks!;
        locks.ProtectPiece(40); Equal(host.Sent.Last(), """protection.layer.save {"name":"Pieces","holds":{"places":[],"pieces":[40],"groups":[],"orbits":[]},"on":true}""", "the piece and not its place");
        locks.New(LockHolds.None, "Star"); host.Frames(1); locks.ProtectPiece(41); Check(host.Layers.Single(one => one.Name == "Star").Pieces.SetEquals([41]), "the layer that was made last was used last"); locks.Add("lock/1", LockHolds.Piece(42)); locks.ProtectPiece(43); Check(host.Layers[0].Pieces.SetEquals([40, 42, 43]), "the layer that was used last");
        // It went: the one of the name takes its place. Another opening has used none yet.
        locks.Switch("lock/2"); locks.Answer(0); locks.Remove("lock/2"); locks.Answer(0); locks.ProtectPiece(44); Check(host.Layers.Single().Pieces.Contains(44), "a layer that went"); host.Layers.Add(new P5Layer(5, "Edge")); locks.Add("lock/5", LockHolds.Piece(1)); host.Opening = "o2"; host.Tell(); locks.ProtectPiece(45); Check(host.Layers[0].Pieces.Contains(45), "a layer of the opening before");
    });

    private static void AdrP5ADraggedLockAsksWhich() => P5With(() =>
    {
        P5Host host = P5Locks(one => one.Layers.Add(new P5Layer(2, "Cross"))); LockLayers locks = host.Locks!; int sent = 0;
        locks.Drop("lock/2", 40, 812); Equal(locks.Question!.Words, "The piece or its place?"); Sequence(locks.Question.Answers, ["Piece", "Place"]); host.Frames(5); Equal(host.Sent.Count, sent, "something was done before the answer"); locks.Answer(null); Equal(host.Sent.Count, sent);
        locks.Drop("lock/2", 40, 812); locks.Answer(1); Check(host.Layers[0].Places.SetEquals([812]) && host.Layers[0].Pieces.Count == 0, "the place"); locks.Drop("lock/2", 40, 812); locks.Answer(0); Check(host.Layers[0].Pieces.SetEquals([40]) && host.Layers[0].Places.SetEquals([812]), "the piece");
        sent = host.Sent.Count; locks.Drop("lock/2", 41, null); locks.Answer(1); Equal(host.Sent.Count, sent, "a place that is not known"); Equal(host.Said.Last(), "protection.layer.save: its place is not known yet");
        host.Opening = "o2"; host.Layers.Clear(); host.Tell(); locks.Drop(null, 41, 812); locks.Answer(1); Equal((host.Layers.Single().Name, host.Layers[0].Places.Single(), host.Layers[0].Pieces.Count), ("Places", 812, 0));
    });

    private static void AdrP5AGroupFromWhatIsChosen()
    {
        P5Host host = P5Locks(); LockLayers locks = host.Locks!; locks.SaveGroup("ring", false, [9, 7, 9]); Equal(host.Sent.Last(), """set.save {"members":[7,9],"kind":"identity","name":"ring"}"""); locks.SaveGroup(" ring ", true, [812]); Equal(host.Sent.Last(), """set.save {"members":[812],"kind":"position","name":"ring"}""");
        locks.SaveGroup("", false, [7]); Equal(host.Said.Last(), "set.save: a group needs a name"); locks.SaveGroup("ring", false, []); Equal(host.Said.Last(), "set.save: choose pieces or places first"); Equal(host.Sent.Count, 2);
        // The name stands already: nothing is replaced without the solver's word.
        Equal(locks.Question!.Words, "A group ring stands already. Put 1 place there instead?"); locks.Answer(null); Equal(host.Sent.Count, 2); locks.SaveGroup("ring", true, [812, 40]); locks.Answer(0); Equal(host.Sent.Last(), """set.save {"members":[40,812],"kind":"position","name":"ring","replace":true}"""); Equal(locks.Question, null);
    }

    private static void AdrP5ThePartComesWithTheFirstLock()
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
    private static void AdrP5NothingMovesUnderThePointer()
    {
        PartLine Row(string key, string text, SwitchSign sign = SwitchSign.None) => new(key, [new("", Switch: sign, Act: sign == SwitchSign.None ? null : "switch"), new(text)], Stop: true);
        double High(PartLine row) => row.Cells[1].Text.Length > 10 ? 40 : 20;
        PartLine[] shown = [Row("a", "A", SwitchSign.On), Row("b", "B", SwitchSign.On), Row("c", "C")];
        // Nowhere, or a row that stays at its height: the new rows come at once.
        Check(HeldLines.Of(shown, [Row("x", "X"), .. shown], null, High) is { Waits: false, Rows.Count: 4 }, "held for nobody");
        Equal(HeldLines.Of(shown, [.. shown, Row("x", "X")], "b", High).Waits, false); Equal(HeldLines.Of(shown, [Row("a", "A"), Row("b", "B2")], "b", High).Rows[1].Words.Trim(), "B2");
        // One above it comes, goes or grows: the old ones stand, with their words of now.
        foreach (PartLine[] wanted in new[] { new[] { Row("x", "X"), Row("a", "A2", SwitchSign.Off), shown[1], shown[2] }, [Row("a", "A is a long name", SwitchSign.Off), shown[1]] })
        {
            var (rows, waits) = HeldLines.Of(shown, wanted, "b", High); Check(waits, "a row moved under the pointer"); Sequence(rows.Select(row => row.Key), ["a", "b", "c"]); Equal(rows[0].Cells[0].Switch, SwitchSign.Off, "an old switch");
        }
        // One that went stands as gone: nothing of it can be pressed, and its switch says nothing any more.
        var left = HeldLines.Of(shown, [shown[1]], "b", High); Check(left.Waits, "it moved up"); Equal((left.Rows[0].Gone, left.Rows[0].Acts.Count, left.Rows[0].Cells[0].Switch, left.Rows[0].Cells[0].Act), (true, 0, SwitchSign.NotKnown, null));
        // The one under the pointer itself went, and a list of another solve has nothing of the one before.
        Check(HeldLines.Of(shown, [shown[0]], "b", High) is { Waits: true, Rows: [_, { Gone: true }, _] }, "the row under the pointer"); Check(HeldLines.Of(shown, [], "b", High) is { Waits: false, Rows.Count: 0 }, "rows of another solve");
    }

    private static string P5Row(PartLine row) => row.Key + "|" + row.Words;

    private static void AdrP5TheRowsOfAPage() => P5With(() =>
    {
        Equal(PieceRows.Of(new PiecePages(new P5Host(), new P5Host().Sight), null).Single().Words, "choose a piece first");
        P5Host host = P5Pages(one => { one.Pending.Add("filters"); one.Null.Add("macros"); one.Groups = []; for (int i = 1; i <= 60; i++) one.Steps(7).Insert(0, (i, 7, 7)); }); PiecePages pages = host.Pages!; pages.Choose(7, 7); PiecePage page = pages.Chosen!;
        string Note(string title) => PieceRows.Of(pages, page).Single(row => row.Key == "head/" + title).Words[(title.Length)..].Trim();
        Sequence(new[] { "Filters", "Groups", "Macros", "Steps" }.Select(Note), ["not known yet", "not known yet", "not known yet", "not known yet"]); host.Frames(2);
        Sequence(new[] { "Filters", "Groups", "Macros", "Steps" }.Select(Note), ["not known yet", "none", "not given", ""], "three that look the same");
        IReadOnlyList<PartLine> rows = PieceRows.Of(pages, page); Equal(rows.DistinctBy(row => row.Key).Count(), rows.Count, "two rows of one key");
        // The steps come last, each to its own row of the table, and the row after them asks for more.
        Equal(rows[^1].Key, "more"); PartLine[] steps = rows.Where(row => row.Of is PieceStep).ToArray(); Equal(steps.Length, 50); Check(steps.All(row => row is { Stop: true, Act: PieceRows.OpenAct }), "a step that is no row"); Equal(rows.ToList().IndexOf(steps[0]), rows.Count - 51);
        Check(rows.Where(row => row.Of is not PieceStep && row.Key != "more").All(row => row.Act == null), "a row that does nothing can be pressed");
        pages.More(page); host.Frames(8); Check(PieceRows.Of(pages, page) is [.., { Of: PieceStep { Step: 1 } }], "the oldest step is the last row");
        // After a change the rows of before have their mark, and none of them opens.
        host.Pending.Clear(); host.Null.Clear(); host.Frames(8); host.Turn((9, 11)); rows = PieceRows.Of(pages, page); Equal(Note("Steps"), "earlier state"); Check(rows.Where(row => row.Of is PieceStep).ToArray() is { Length: > 0 } old && old.All(row => row.Act == null && row.Cells.All(cell => cell.Ink == PartCell.Old)), "a step of before opens");
        // The stored value stands below the present one, and the one that differs is marked.
        host.Frames(3); Equal(pages.SetReference(), null); Check(PieceRows.Of(pages, page).Where(row => row.Key.EndsWith("/was", StringComparison.Ordinal)).All(row => row.Cells[1].Ink == PartCell.Dim), "it differs from itself"); host.Turn((7, P5Other())); host.Frames(3);
        Equal(PieceRows.Of(pages, page).Where(row => row.Key.EndsWith("/was", StringComparison.Ordinal) && row.Cells[1].Ink != PartCell.Dim).Select(row => row.Key).Order().First(), "field/Place/was");
        // No page: the host's reason stands first and in plain words.
        host.NoPage = "this solve is being read"; host.Turn((9, 12)); host.Frames(3); Equal(PieceRows.Of(pages, page)[0].Words.Trim(), RowWords.Plain(host.NoPage)); Equal(Note("Steps"), "not given");
        foreach (PartLine row in PieceRows.Of(pages, page)) { P5Plain(row.Words); P5Plain(row.Tip); }
    });

    private static void AdrP5TheRowsOfTheLocks() => P5With(() =>
    {
        P5Host host = P5Locks(one => { one.Layers.Add(new P5Layer(1, "Cross") { Places = [812], Pieces = [7] }); one.Layers.Add(new P5Layer(2, "Ring", false) { Groups = ["set/ring"] }); one.Layers.Add(new P5Layer(3, "Lost") { Unjudged = "no piece stands at a place" }); one.Locked.Add(5); });
        LockLayers locks = host.Locks!; PartLine Row(string key) => LockRows.Of(locks).Single(row => row.Key == key); SwitchSign Sign(string key) => Row(key).Cells[0].Switch;
        // The row that makes one is always the first, and each other has a switch that says how it stands and the word beside it.
        Equal(LockRows.Of(locks)[0].Act, LockRows.NewAct); string orbit = locks.Rows().Single(row => !row.Layer).Key;
        Sequence(new[] { "lock/1", "lock/2", "lock/3", orbit }.Select(Sign), [SwitchSign.On, SwitchSign.Off, SwitchSign.Wrong, SwitchSign.On]);
        Sequence(new[] { "lock/1", "lock/2", "lock/3", orbit }.Select(key => Row(key + "/says").Cells[0].Text), ["closed", "open", "closed, cannot be judged", "closed"]); Check(Row("lock/3/why").Words.Contains("Open it to go on", StringComparison.Ordinal), "no way out");
        Sequence(new[] { "lock/1", "lock/2", "lock/3" }.Select(key => Row(key).Cells[0].Ink), ["mark.protected", "ink.off", "severity.warning"]); Check(LockRows.Of(locks).Where(row => row.Of is LockOf { Member: null } && row.Stop).All(row => row.Cells[0].Act == LockRows.SwitchAct), "a switch that cannot be pressed");
        // An orbit by itself has no members and takes none.
        Equal((Row(orbit).Enter, Row(orbit).Acts.Contains(LockRows.MembersAct)), (null, false));
        // What a layer holds, each with its own way out.
        locks.Look("lock/1"); host.Frames(3); PartLine[] members = LockRows.Of(locks).Where(row => row.Of is LockOf { Member: not null }).ToArray(); Sequence(members.Select(row => row.Cells[0].Text), ["place", "piece"], "a place was listed as a piece");
        Check(members.All(row => row.Acts.Single() == LockRows.OutAct), "a member that cannot be taken out"); Sequence(((LockOf)members[0].Of!).Member!.Places, [812]); Sequence(((LockOf)members[1].Of!).Member!.Pieces, [7]);
        // After a change no switch says anything until the host has.
        host.State++; host.Tell(); Check(LockRows.Of(locks).Where(row => row.Of is LockOf && row.Stop).All(row => row.Cells[0].Switch == SwitchSign.NotKnown), "a switch of before the change"); Equal(Row("lock/2/says").Words.Trim(), "not known yet"); host.Frames(2); Equal(Sign("lock/2"), SwitchSign.Off);
        // A refused turn: its layer is marked by a word too, and the sentence stands below. A word that only stands as a preview has other words.
        host.Refuses = "The layer Cross is closed and holds piece 7, which turn 1 would move."; host.Send("twist.execute", "{}", false); host.Frames(2); Equal(Row("lock/1/says").Cells[0].Text, "closed, touched"); Equal(Row("lock/1").Cells[0].Ink, "state.invalid"); Equal(LockRows.Below(locks)[0].Text, "Refused");
        locks.Preview(4, [new LockTouch(new LayerRef("lock/1", 1), null, "Cross", 1, [7], 0)]); Equal(LockRows.Below(locks)[0].Text, "Would touch"); Equal(LockRows.Below(locks)[1].Text, $"Cross holds {PlaceNames.Piece(7)}, at turn 1");
        foreach (PartLine row in LockRows.Of(locks)) { P5Plain(row.Words); P5Plain(row.Tip); foreach (PartCell cell in row.Cells) P5Plain(cell.Tip); }
        // No solve: nothing to make one in. A host without layers: none either.
        locks.Close(); Equal(LockRows.Of(locks).Count, 0); host = P5Locks(one => { one.Layered = false; one.Locked.Add(5); }); Check(LockRows.Of(host.Locks!) is [{ Act: null, Stop: true }, ..], "a layer is offered where there are none");
    });

    private static void AdrP5APlaceIsNamedWithItsSign() => P5With(() =>
    {
        P5Host host = P5Locks(); LockLayers locks = host.Locks!; string place = PlaceNames.Place(812), piece = PlaceNames.Piece(812);
        locks.AtPlace(LockLayers.PlaceRow, null, null); Equal(host.Said.Last(), "protection.position.protect: choose a place first"); Equal(host.Sent.Count, 0);
        // The piece of that number has the same name without the sign, and a number names nothing.
        foreach (string typed in new[] { piece, "812", "@", "@812", "ring" }) { locks.AtPlace(LockLayers.PlaceRow, typed, 40); Equal(host.Said.Last(), "protection.position.protect: a place is named as @O05.C12.a"); } Equal(host.Sent.Count, 0, "a piece was taken for the place of its number");
        locks.AtPlace(LockLayers.PlaceRow, place, 40); Equal(host.Sent.Last(), """protection.position.protect {"position":812,"mode":"exact"}"""); locks.AtPlace(LockLayers.PlaceRow, null, 40); Equal(host.Sent.Last(), """protection.position.protect {"position":40,"mode":"exact"}""");
        locks.AtPlace(LockLayers.BlockRow, null, 40); Check(host.Sent.Last().StartsWith("""block.add_current {"positions":[40],"mode":"exact","revision":""", StringComparison.Ordinal), host.Sent.Last()); locks.AtPlace(LockLayers.HomeBlockRow, place, null); Equal(host.Sent.Last(), """block.add_home {"positions":[812],"mode":"exact"}""");
        locks.AtPlace(LockLayers.UnblockRow, place + " home", null); Equal(host.Sent.Last(), """block.remove {"requirement":{"position":812,"block":"home"}}"""); locks.AtPlace(LockLayers.UnblockRow, "current", 40); Equal(host.Sent.Last(), """block.remove {"requirement":{"position":40,"block":"current"}}""");
        // A word behind the place, or in its stead, would be a lock that was meant otherwise: nothing is locked by it.
        int all = host.Sent.Count; foreach (string typed in new[] { place + " position", "home", "current", place + " home" }) { locks.AtPlace(LockLayers.PlaceRow, typed, 40); Check(host.Said.Last() is "protection.position.protect: name the place alone" or "protection.position.protect: a place is named as @O05.C12.a", typed + ": " + host.Said.Last()); } Equal(host.Sent.Count, all, "the chosen place was locked for a word that was typed");
        locks.AtPlace(LockLayers.FreeRow, place, null); Equal(locks.Question!.Words, $"Take out of Places? Let go: {place}.");
    });

    private static void AdrP5WhatIsChosenForALayer() => P5With(() =>
    {
        P5Host host = P5Pages(); PiecePages pages = host.Pages!; Equal(pages.Meant().What.Count, 0); Equal(pages.Group.Members.Count, 0);
        pages.Choose(7, 7); host.Frames(2); Sequence(pages.Meant().What.Pieces, [7]); Equal(pages.Meant().What.Count, 1); Equal(pages.Pin(9), null); Equal(pages.Pin(9), PiecePage.SamePage); Check(pages.Chosen!.Piece == 7 && pages.Front == pages.Chosen, "the page of another piece took the choice");
        host.Frames(2); Equal(pages.Group.Places, false); Sequence(pages.Group.Members, [7, 9]);
        // A page that stays is about its place, in a layer and in a group.
        Equal(pages.Turn(pages.Chosen!), null); Sequence(pages.Meant().What.Places, [7]); Equal(pages.Meant().What.Pieces.Count, 0, "a place went in as the piece of its number"); Equal(pages.Group.Places, true); Sequence(pages.Group.Members, [7]); pages.Show(pages.Pinned[0]); Equal(pages.Group.Places, false); Sequence(pages.Group.Members, [9]);
    });

    // A row without a name, a button that adds what is chosen and the page itself speak of one place and of one piece.
    private static void AdrP5ARowMeansThePlaceOfItsPage() => P5With(() =>
    {
        int other = P5Other(); P5Host host = P5Pages(one => { one.Stands[812] = 40; one.Stands[40] = 812; }); host.Locks = new LockLayers(host); host.Tell(); PiecePages pages = host.Pages!; LockLayers locks = host.Locks;
        // Where the frame draws the selected piece, as the shell gives it.
        PieceMeant Meant() => pages.Meant((40, host.Of(40), host.Engine));
        void Row(string row) => locks.AtPlace(row, null, Meant().Place);
        Equal(Meant(), default(PieceMeant)); Row(LockLayers.PlaceRow); Equal(host.Said.Last(), "protection.position.protect: choose a place first"); Equal(host.Sent.Count, 0);
        pages.Choose(40, 812); host.Frames(3); Equal(Meant(), new PieceMeant(812, 40, false)); Sequence(Meant().What.Pieces, [40]);
        // The page stays at 812, and a turn takes the piece away. The rows lock, free and take in 812, and not the place where the piece is.
        Equal(pages.Turn(pages.Chosen!), null); host.Turn((40, other), (other, 812)); Equal(pages.Chosen!.Head, "Stays at " + PlaceNames.Place(812));
        PieceMeant untold = Meant(); host.Frames(3); PieceMeant told = Meant();
        // What each row does, all in one line: each of them has to name 812.
        var acts = new List<string>();
        Row(LockLayers.PlaceRow); acts.Add(host.Sent.Last()); Row(LockLayers.FreeRow); acts.Add(locks.Question?.Words ?? host.Said.Last()); locks.Answer(0); acts.Add(host.Sent.Last());
        foreach (string row in new[] { LockLayers.BlockRow, LockLayers.HomeBlockRow }) { Row(row); acts.Add(host.Sent.Last().Split(",\"revision\"")[0]); }
        locks.AtPlace(LockLayers.UnblockRow, "home", Meant().Place); acts.Add(host.Sent.Last());
        Equal(string.Join(" | ", acts), string.Join(" | ", """protection.position.protect {"position":812,"mode":"exact"}""", $"Take out of Places? Let go: {PlaceNames.Place(812)}.", """protection.position.release {"position":812,"mode":"both","confirm":true}""",
            "block.add_current {\"positions\":[812],\"mode\":\"exact\"", """block.add_home {"positions":[812],"mode":"exact"}""", """block.remove {"requirement":{"position":812,"block":"home"}}"""), "a row acts on another place than its page stays at");
        // What "Add" and "New layer" take is that place too, also while nobody is known to stand there.
        Equal((untold, told), (new PieceMeant(812, null, true), new PieceMeant(812, other, true))); foreach (PieceMeant one in new[] { untold, told }) { Sequence(one.What.Places, [812]); Equal(one.What.Pieces.Count, 0); }
        // A page that follows is about where its piece is now. Right after a click only the frame knows that, and what it drew before the last turn is no place.
        pages.Choose(40, other); host.Frames(3); Equal(Meant(), new PieceMeant(other, 40, false)); host.Turn((40, 812), (other, other)); Equal(Meant(), new PieceMeant(812, 40, false));
        host.Drawn = host.Engine - 1; Equal(pages.Meant((40, other, host.Engine - 1)).Place, null, "a place of the state before"); Equal(pages.Meant((40, 812, host.Engine)).Place, 812); Equal(pages.Meant((other, other, host.Engine)).Place, null, "the place of another piece"); host.Drawn = null;
        // A place that was chosen alone is meant also before anybody has said who stands there.
        pages.Choose(null, 7); Equal(Meant(), new PieceMeant(7, null, false)); Equal(Meant().What.Count, 0);
        // The shell has no second answer: neither the rows nor the buttons of the locks look at the selection or the list themselves.
        string rows = Repo(K2P4Shell + "ShellAdapters.Locks.cs"); Check(rows.Contains("model.AtPlace(command, argument, pages.Meant().Place)", StringComparison.Ordinal) && rows.Contains("() => pages.Meant().What", StringComparison.Ordinal), "a row or a button of the locks asks somebody else"); Check(!rows.Contains("Piece.Picked", StringComparison.Ordinal) && !rows.Contains("ShellAdapters.Rail", StringComparison.Ordinal), "the locks have a place of their own");
    });

    private static void AdrP5WhatWasTypedStaysWhereNothingWent() => P5With(() =>
    {
        P5Host host = P5Locks(one => one.Layers.Add(new P5Layer(2, "Cross") { Pieces = [7] })); LockLayers locks = host.Locks!;
        Equal((locks.Rename("lock/2", " "), locks.Rename("lock/9", "Star"), locks.AddNamed("lock/2", " , "), locks.Add("lock/2", LockHolds.Piece(7)), locks.SaveGroup("", false, [7]), locks.SaveGroup("ring", false, [])), (false, false, false, false, false, false));
        bool Refused(Func<bool> act) { host.Refuses = "no"; return !act() && host.Refuses == null; }
        Check(Refused(() => locks.Rename("lock/2", "Star")) && Refused(() => locks.AddNamed("lock/2", "O05")) && Refused(() => locks.SaveGroup("ring", false, [7])), "a refused act is done with");
        Equal((locks.Rename("lock/2", "Star"), locks.Rename("lock/2", "Star"), locks.AddNamed("lock/2", "O05"), locks.SaveGroup("ring", false, [7])), (true, true, true, true));
        // The group stands already: what was typed waits for the answer.
        host.Frames(2); Equal(locks.SaveGroup("ring", false, [9]), false); Check(locks.Question != null, "nothing was asked");
    });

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
