using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// K2 gap package 8: the relation strip of the open solve and the ways under the Target. Each "never" of its brief has its test
// here. K2StripHost answers as the layer does (roles.rs, setups.rs), and K2StripTape plays back what the real host answered in
// O33 (renderer/bridge/editor/tests/strip_answers.rs). Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2StripTests() => new (string, Action)[]
    {
        (nameof(K2StripItNamesNoMacroAndNoNextStep), K2StripItNamesNoMacroAndNoNextStep),
        (nameof(K2StripAnOvertakenListDoesNothing), K2StripAnOvertakenListDoesNothing),
        (nameof(K2StripOnlyAPressSearches), K2StripOnlyAPressSearches),
        (nameof(K2StripTheListIsTheHosts), K2StripTheListIsTheHosts),
        (nameof(K2StripAListThatWentDoesNotComeBack), K2StripAListThatWentDoesNotComeBack),
        (nameof(K2StripNotKnownIsNoNumber), K2StripNotKnownIsNoNumber),
        (nameof(K2StripAWrongRoleIsNamed), K2StripAWrongRoleIsNamed),
        (nameof(K2StripAPressMovesNoView), K2StripAPressMovesNoView),
        (nameof(K2StripALongListKeepsTheColumn), K2StripALongListKeepsTheColumn),
        (nameof(K2StripAfterACommitTheTargetIsNamedAgainByAPress), K2StripAfterACommitTheTargetIsNamedAgainByAPress),
        (nameof(K2StripTheReasonsAreTheHosts), K2StripTheReasonsAreTheHosts),
        (nameof(K2StripItReadsOnceForAState), K2StripItReadsOnceForAState),
        (nameof(K2StripTheMarksStandOnTheirPositions), K2StripTheMarksStandOnTheirPositions),
        (nameof(K2StripTheSampleIsAsItWas), K2StripTheSampleIsAsItWas),
        (nameof(K2StripTheWindowKeepsToTheRules), K2StripTheWindowKeepsToTheRules),
        (nameof(K2StripTheRealHostInO33), K2StripTheRealHostInO33),
        (nameof(K2StripATypedNameIsOneRole), K2StripATypedNameIsOneRole),
        (nameof(K2StripAWrongNameSendsNothing), K2StripAWrongNameSendsNothing),
        (nameof(K2StripANameThatIsStillReadEndsWithItsSolve), K2StripANameThatIsStillReadEndsWithItsSolve),
        (nameof(K2StripThePickedPieceGoesHome), K2StripThePickedPieceGoesHome),
        (nameof(K2StripATypedSearchNamesWhereItGoes), K2StripATypedSearchNamesWhereItGoes),
        (nameof(K2StripWhatCannotRunIsOffAndSaysWhy), K2StripWhatCannotRunIsOffAndSaysWhy),
        (nameof(K2StripAnotherNameOfAPieceIsSaid), K2StripAnotherNameOfAPieceIsSaid),
    };

    // The host and the layer behind it, as far as the strip sees them.
    private sealed class K2StripHost : IRailHost
    {
        public int? Orbit = 33, Target = 431, WantedAt = 512, Holds = 77, A = 115, B = 237, AHolds = 115;
        public int Wanted = 364, NamedAt, State, Workspace, Reads;
        public string Opening = "o1", Mode = "jumble_off";
        public int[] Core = { 3, -4 };
        // The ways to a position, in the table's own order.
        public Func<int, int[][]> Table = at => new[] { new[] { 9, -2, 7, 1 }, new[] { at }, new[] { 5, -8 } };
        public string? Fails, Busy;
        // What a name names (find.rs), and for how many readings the host still makes its names.
        public readonly Dictionary<string, (string Kind, int Id)> Names = new() { ["O33.C64.d"] = ("piece", 20616), ["@O33.C64.d"] = ("position", 20616), ["@O33.C7.d"] = ("position", 2712), ["@O12.C1.a"] = ("position", 9000), ["C3"] = ("cell", 2) };
        // The name that the program writes where the solver typed another one of the same piece.
        public readonly Dictionary<string, string> Written = new();
        public int NamesWait;
        public Action? OnPrepare, Meanwhile;
        public SolveStrip Strip = null!;
        public readonly List<string> Sent = new(), Said = new(), Told = new(), Asked = new();
        private (string Named, int Position, int A, int B)? search;

        private JsonObject Revision => new() { ["session"] = "solve", ["epoch"] = 1, ["identity"] = "full", ["mode"] = Mode, ["head"] = "e" + State, ["state"] = State, ["workspace"] = Workspace, ["protection"] = 0, ["digest"] = "d" + State };
        public CommandReceipt Receipt(CommandOutcome outcome = CommandOutcome.Committed, string? message = null) => new K2MacHost().Receipt(outcome, message) with { Moment = SolveMoment.Of(Opening, Revision.ToJsonString())! };
        public void Turn() { State++; Strip.Take(Receipt()); }
        public void Change(Action change) { change(); Workspace++; Strip.Take(Receipt()); }
        public void Frames(int frames = 6) { for (int i = 0; i < frames; i++) Strip.Step(seen: true, waits: false); }

        public string? Prepare() { Action? now = OnPrepare; OnPrepare = null; now?.Invoke(); return Busy; }
        public void Say(string row, string why) => Said.Add(row + ": " + why);
        public void Tell(string row, string words) => Told.Add(row + ": " + words);

        // setups.rs, setup_place: the sentences are the layer's own (K2StripTheReasonsAreTheHosts).
        private string? No(string named, out int position)
        {
            position = (named == "target" ? Target : WantedAt) ?? -1;
            return Mode != "jumble_off" ? "the ways to a place need Jumble off" : Target == null ? "name a wanted piece and its Target first" : NamedAt != State ? "the puzzle has turned since you named the Target, so name it again"
                : A == null && B == null ? "name the buffers A and B first" : A == null ? "name buffer A first" : B == null ? "name buffer B first" : position == A || position == B ? $"position {position} is one of your buffers, and no way leads to a buffer" : null;
        }

        private JsonObject Ways(string named)
        {
            if (No(named, out int position) is { } why) return new() { ["why"] = why };
            if (search is not { } kept || kept.Named != named) return new() { ["why"] = "press the search to see the ways" };
            if (kept != (named, position, A!.Value, B!.Value)) return new() { ["why"] = "you name another place or other buffers now, so press the search again" };
            JsonNode[] rows = Table(position).Select((word, node) => (JsonNode)new JsonObject { ["letters"] = word.Length, ["row"] = new JsonObject { ["for"] = named, ["node"] = node, ["orbit"] = Orbit, ["position"] = position }, ["word"] = JsonSerializer.SerializeToNode(word) }).ToArray();
            return new() { ["count"] = rows.Length, ["position"] = position, ["rows"] = new JsonArray(rows), ["table"] = new JsonObject { ["base"] = 1, ["buffers"] = new JsonArray(A, B), ["covers"] = "every way in the table", ["family"] = "execution_tree", ["longest"] = 20, ["orbit"] = Orbit } };
        }

        private static JsonNode Phase(string name, int[] letters) => new JsonObject { ["phase"] = name, ["record"] = "solving/draft/" + name.ToLowerInvariant(), ["notice"] = null, ["turns"] = letters.Length, ["letters"] = JsonSerializer.SerializeToNode(letters), ["refusal"] = null,
            ["parts"] = letters.Length == 0 ? new JsonArray() : new JsonArray(new JsonObject { ["letters"] = JsonSerializer.SerializeToNode(letters) }) };

        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
        {
            Reads++; JsonNode asked = JsonNode.Parse(request.Json)!; string read = (string)asked["read"]!; Asked.Add(read);
            Action? now = Meanwhile; Meanwhile = null; now?.Invoke();
            if (Fails != null) return request.Failed(Fails);
            static JsonNode? Role(int? at, int? holds) => at is { } place ? new JsonObject { ["position"] = place, ["occupant"] = holds } : null;
            string? name = (string?)asked["text"]; JsonNode? refused = name != null && NamesWait <= 0 && !Names.ContainsKey(name) ? new JsonObject { ["code"] = "KN5:argument.form", ["message"] = "no name has this form" } : null;
            JsonNode? value = refused != null ? null : read switch
            {
                "object.find" => NamesWait-- > 0 ? new JsonObject { ["pending"] = true } : new JsonObject { ["object"] = new JsonObject { ["kind"] = Names[name!].Kind, ["id"] = Names[name!].Id, ["name"] = Written.GetValueOrDefault(name!, name!) }, ["places"] = null },
                "setup.rows" => Ways((string)asked["for"]!), "draft.phases" => new JsonObject { ["phases"] = new JsonArray(Phase("Prepare", []), Phase("Core", Core), Phase("Cleanup", [])) },
                _ => new JsonObject { ["orbit"] = Orbit, ["target"] = Target is { } target ? new JsonObject { ["position"] = target, ["occupant"] = Holds, ["wanted"] = Wanted, ["wanted_at"] = WantedAt, ["current"] = NamedAt == State } : null,
                    ["buffers"] = new JsonObject { ["a"] = Role(A, AHolds), ["b"] = Role(B, B) }, ["certified"] = new JsonArray(2712, 175618, 35778), ["locked"] = new JsonArray(), ["policy"] = "net" },
            };
            return request.Read(new JsonObject { ["version"] = 1, ["read"] = read, ["request"] = asked.DeepClone(), ["opening"] = Opening, ["revision"] = Revision, ["reading"] = new JsonObject(), ["refused"] = refused, ["value"] = value }.ToJsonString(), present);
        }

        public SentCall Send(string row, string args, bool confirms)
        {
            Sent.Add(row + " " + args); Check(!confirms, "the strip confirms something by itself"); JsonNode given = JsonNode.Parse(args)!; string? refused = null; var outcome = CommandOutcome.Committed;
            if (row == "setup.search") { string named = (string)given["for"]!; refused = No(named, out int position); outcome = CommandOutcome.NoEffect; if (refused == null) search = (named, position, A!.Value, B!.Value); }
            else if (row == "setup.row.use") { if (Core.Length == 0) refused = "put your macro into Core first"; else Workspace++; }
            else if (row == "target.current.set") { (Wanted, Target, NamedAt) = ((int)given["piece"]!, (int)given["destination"]!, State); Workspace++; }
            else if (row == "orbit.switch") { (Target, A, B, Orbit) = (null, null, null, (int)given["orbit"]!); Workspace++; }
            // roles.rs, assigned: the orbit and the other roles are the layer's to judge.
            else if (row == "buffer.assign")
            {
                int at = (int)given["position"]!; bool a = (string)given["role"]! == "A";
                if ((string)given["role"]! == "swap") { if (at != B) refused = "buffer B is not there any more"; else { (A, B) = (B, A); Workspace++; } }
                else if (K2StripOrbit(at) != Orbit) refused = $"position {at} is outside the working orbit O{Orbit:00}"; else if (at == (a ? B : A) || at == Target) refused = "the Target and the buffers are three different positions";
                else { if (a) A = at; else B = at; Workspace++; }
            }
            else { Equal(row, "operation.preview"); outcome = CommandOutcome.NoEffect; }
            CommandReceipt receipt = Receipt(refused == null ? outcome : CommandOutcome.Refused, refused); Strip.Take(receipt);
            return new SentCall(SentState.Ended) { Receipt = receipt };
        }
    }

    // The orbits of a few positions: every other one stands in O33.
    private static int? K2StripOrbit(int position) => position == 9000 ? 12 : 33;
    private static K2StripHost K2StripOpen(Action<K2StripHost>? change = null, Func<int, int?>? orbits = null)
    {
        var host = new K2StripHost(); change?.Invoke(host); host.Strip = new SolveStrip(host, orbits ?? K2StripOrbit); host.Strip.Take(host.Receipt()); host.Frames();
        return host;
    }
    private static K2StripHost K2StripListed(string named = "target", Action<K2StripHost>? change = null) { K2StripHost host = K2StripOpen(change); host.Strip.Search(named); host.Frames(); Check(host.Strip.Ways != null, "no list: " + host.Strip.Reason); return host; }
    private static StripCell K2StripCell(K2StripHost host, string slot) => host.Strip.Cells().Single(cell => cell.Slot == slot);
    private static string K2StripSays(K2StripHost host, string slot) { StripCell cell = K2StripCell(host, slot); return $"{cell.Word} {cell.Value} {cell.Detail}".Trim(); }

    // Never 1: a macro, a star, a case or a next step.
    private static void K2StripItNamesNoMacroAndNoNextStep()
    {
        foreach ((int? at, string where) in new (int?, string)[] { (431, "in the Target"), (115, "in A"), (237, "in B"), (512, "at 512") })
        {
            K2StripHost host = K2StripOpen(one => one.WantedAt = at); Equal(K2StripSays(host, "wanted"), "Wanted 364 " + where);
            string said = string.Join("\n", host.Strip.Cells().Select(cell => $"{cell.Word} {cell.Value} {cell.Detail} {host.Strip.Tip(cell.Slot)}").Concat(host.Strip.Problems().Select(one => one.Text)).Append(host.Strip.Note).Append(host.Strip.Head).Append(host.Strip.Reason));
            Check(!Regex.IsMatch(said, @"\b(macro|star|case|cycle|swap|next|then|should|try|needs?|use)\b", RegexOptions.IgnoreCase), said); Equal(host.Sent.Count, 0);
        }
        // The certified star of the orbit comes with the roles, and the strip does not read it.
        string model = Read("app/Chrome/Model/SolveStrip.cs"); Check(!Regex.IsMatch(model, "\"certified\"|macro\\.|\"star\""), "the strip reads what follows from the roles");
    }

    // Never 2: a list of another Target, other buffers or an older revision than the strip over it, and a "use" from one.
    private static void K2StripAnOvertakenListDoesNothing()
    {
        foreach ((string named, Action<K2StripHost> change) in new (string, Action<K2StripHost>)[]
        {
            ("target", host => host.Change(() => host.Target = 600)), ("target", host => host.Change(() => host.A = 116)), ("target", host => host.Change(() => (host.A, host.B) = (host.B, host.A))), ("target", host => host.Turn()),
            ("wanted", host => host.Change(() => (host.Wanted, host.WantedAt) = (365, 365))), ("target", host => { host.Opening = "o2"; host.Strip.Take(host.Receipt()); }), ("target", host => host.Change(() => host.Mode = "jumble_on")), ("target", host => host.Strip.Close()),
        })
        {
            K2StripHost host = K2StripListed(named); StripWay way = host.Strip.Ways!.Ways[0]; change(host);
            // Before the next reading the strip is the earlier state's, and so is a list under it; a turn takes the list at once.
            if (host.Strip.Ways != null) Equal(host.Strip.Note, SolveRail.EarlierState, "a list of before stands under the strip of now");
            int sent = host.Sent.Count; host.Strip.Use(way); host.Strip.Preview(way); Equal(host.Sent.Count, sent, "an overtaken way acts"); Equal(host.Said.Count, 2, "nothing is said");
            host.Frames(); Equal(host.Strip.Ways, null, "an overtaken list stands"); host.Strip.Use(way); host.Strip.Preview(way); Equal(host.Sent.Count, sent, "an overtaken way acts later");
        }
        // The solve changes under the press: the keys on their way come first.
        K2StripHost late = K2StripListed(); StripWay one = late.Strip.Ways!.Ways[0]; late.OnPrepare = late.Turn; late.Strip.Use(one); Equal(late.Sent.Count, 1); Equal(late.Said.Single(), "setup.row.use: " + SolveRail.Moved);
        late = K2StripListed(); late.OnPrepare = () => { late.Opening = "o2"; late.Strip.Take(late.Receipt()); }; late.Strip.Preview(one); Equal(late.Sent.Count, 1); Check(late.Said.Single().EndsWith(SessionRows.OtherSession, StringComparison.Ordinal), late.Said[0]);
        // A row that the list does not have, and the other list of the same solve.
        // The Target stands at the base of the table: its way has no turns, so nothing is previewed; Use stays.
        late = K2StripListed("target", host => host.Table = at => new[] { Array.Empty<int>() }); StripWay still = late.Strip.Ways!.Ways.Single(); late.Strip.Preview(still); Equal(late.Sent.Count, 1, "a way of no turns is previewed"); late.Strip.Use(still); Equal(late.Sent.Count, 2);
        late = K2StripListed(); late.Strip.Use(one with { Row = one.Row.Replace("0", "7", StringComparison.Ordinal) }); Equal(late.Sent.Count, 1, "a way that is not in the list acts");
        late.Strip.Search("wanted"); late.Frames(); late.Strip.Use(one); Equal(late.Sent.Count, 2, "a way of the other list acts"); Equal(late.Strip.Head, "3 ways to 512, where the wanted piece is");
        // What changes no role leaves the list, and it acts as it stands; it is asked for once more and not searched.
        late = K2StripListed(); late.Change(() => late.Core = new[] { 5 }); Check(late.Strip.Ways != null, "the list flickers"); late.Frames(); late.Strip.Use(one); Equal(late.Sent.Count, 2); Equal(late.Sent.Count(sent => sent.StartsWith("setup.search", StringComparison.Ordinal)), 1);
    }

    // Never 3: a search without the solver's press, again after a commit, or while the pointer rests on something.
    private static void K2StripOnlyAPressSearches()
    {
        K2StripHost host = K2StripOpen(); host.Frames(200); foreach (string slot in new[] { "target", "wanted", "buffer_a", "buffer_b" }) { host.Strip.Tip(slot); host.Strip.Press(slot); }
        Equal((host.Sent.Count, host.Strip.Opened), (0, false)); Sequence(host.Asked, new[] { "solve.roles" }, "the ways are asked for before the press");
        host.Strip.Search("target"); host.Frames(); Sequence(host.Sent, new[] { """setup.search {"for":"target"}""" }); Sequence(host.Asked.Skip(1), new[] { "setup.rows", "draft.phases" });
        // A commit, named again, and an undo: no list comes back by itself, and none is asked for.
        host.Turn(); host.Frames(50); host.Strip.NameAgain(); host.Frames(50); Equal(host.Sent.Count(one => one.StartsWith("setup.search", StringComparison.Ordinal)), 1, "it searches after a commit"); Equal(host.Asked.Count(one => one == "setup.rows"), 1, "the ways are asked for without a press");
        Equal((host.Strip.Ways, host.Strip.Reason), ((StripWays?)null, SolveStrip.PressAgain)); host.Strip.Search("wanted"); host.Frames(); Equal(host.Strip.Ways!.Position, 512);
        host.Turn(); host.State--; host.Strip.Take(host.Receipt()); host.Frames(50); Equal((host.Strip.Ways, host.Strip.Reason), ((StripWays?)null, SolveStrip.Turned)); Equal(host.Sent.Count(one => one.StartsWith("setup.search", StringComparison.Ordinal)), 2, "an undo searches");
        // The drawing asks in two places, each a button's press; nothing on hover, in a frame or at its making.
        string view = Read("app/Chrome/Ui/SetupSlotView.cs"), own = Repo(K2P4Shell + "ShellAdapters.Strip.cs"); Equal(Regex.Matches(view, @"source\.Search\(").Count, 1); Check(view.Contains("search.Pressed += () => source.Search(name)", StringComparison.Ordinal), "a search without a press");
        Equal(Regex.Matches(own, @"\.Search\(").Count, 1); K2P4InOrder(own, "the typed row", "public void Execute(", ".Search(");
    }

    // Never 4: a line that is marked as the best, one that is chosen already, or an order of the window's.
    private static void K2StripTheListIsTheHosts()
    {
        K2StripHost host = K2StripListed(); StripWays list = host.Strip.Ways!; Sequence(list.Ways.Select(way => way.Text), new[] { "9 -2 7 1", "431", "5 -8" }, "another order than the host's");
        Equal(host.Strip.Head, "3 ways to 431, the Target"); Equal(list.Covers, "every way in the table"); Equal(new StripWay("{}", []).Text, "no turns"); int sent = host.Sent.Count; host.Frames(100); Equal(host.Sent.Count, sent, "a way is chosen without a press");
        // Each goes as it stands.
        host.Strip.Preview(list.Ways[0]); Equal(host.Sent[^1], """operation.preview {"draft":{"recipe":[{"kind":"word","moves":[9,-2,7,1]}]}}"""); host.Strip.Use(list.Ways[2]); Equal(host.Sent[^1], """setup.row.use {"row":{"for":"target","node":2,"orbit":33,"position":431}}""");
        foreach (string file in new[] { "app/Chrome/Model/SolveStrip.cs", "app/Chrome/Ui/SetupSlotView.cs" })
        {
            string text = Read(file); if (file.EndsWith("View.cs", StringComparison.Ordinal)) text = text[text.IndexOf("class SetupWaysView", StringComparison.Ordinal)..];
            Check(!Regex.IsMatch(text, @"OrderBy|\.Order\(|\.Sort\(|MinBy|MaxBy|\.Min\(|\.Max\(|ButtonPressed = true|""[^""\n]*\b([Bb]est|[Ss]hortest|[Mm]inimal|[Ff]irst choice|[Rr]ecommend|[Ss]uggest)"), file + " ranks or chooses");
        }
        // An answer that contradicts itself is none.
        var request = SolveStripRequests.Ways("target"); JsonObject bad = new() { ["count"] = 2, ["position"] = 1, ["rows"] = new JsonArray(new JsonObject { ["letters"] = 1, ["row"] = new JsonObject(), ["word"] = new JsonArray(5) }), ["table"] = new JsonObject { ["buffers"] = new JsonArray(1, 2), ["covers"] = "" } };
        foreach (Action<JsonObject> wrong in new Action<JsonObject>[] { _ => { }, one => { one["count"] = 1; one["rows"]![0]!["letters"] = 2; } })
        {
            wrong(bad); bool read = true; try { using var document = JsonDocument.Parse(new JsonObject { ["value"] = bad.DeepClone() }.ToJsonString()); request.Value(document.RootElement); } catch (Exception) { read = false; }
            Check(!read, "a list that contradicts itself is shown");
        }
    }

    // Never 5: an unknown place as a number, or the sample's piece in the strip.
    private static void K2StripNotKnownIsNoNumber()
    {
        K2StripHost host = K2StripOpen(one => (one.WantedAt, one.Holds, one.AHolds) = (null, null, null)); Equal(K2StripSays(host, "wanted"), "Wanted 364 place not known"); Equal(K2StripSays(host, "target"), "Target 431 holds: not known"); Equal(K2StripSays(host, "buffer_a"), "Buffer A 115 holds: not known");
        Check(host.Strip.Marks().All(mark => mark.Slot != "wanted"), "a dot stands on a place that nobody knows");
        // No role, no reading, and a reading that fails: no number anywhere.
        host = K2StripOpen(one => (one.Target, one.A, one.B) = (null, null, null)); Check(host.Strip.Cells().All(cell => cell is { Value: SolveStrip.NotNamed, Detail: "", State: "unset" }), "a role that is not named has a value"); Equal((host.Strip.Marks().Count, host.Strip.Note), (0, (string?)null));
        host = K2StripOpen(one => one.Fails = "the disk is gone"); Check(host.Strip.Cells().All(cell => cell is { Value: SolveRail.NotKnown, Detail: "", State: "unset" }), "a failed reading has a value"); Equal(host.Strip.Note, "the disk is gone");
        var none = new SolveStrip(new K2StripHost(), _ => 33); Equal(none.Note, SessionRows.NoSession); Check(none.Cells().All(cell => cell.Value == SolveRail.NotKnown), "a strip without a solve has a value");
        // While a turn moves, the strip is the earlier state's and says so; another solve leaves nothing of the one before.
        host = K2StripOpen(); host.Turn(); Equal(host.Strip.Note, SolveRail.EarlierState); host.Opening = "o2"; host.Strip.Take(host.Receipt()); Check(host.Strip.Cells().All(cell => cell.Value == SolveRail.NotKnown), "another solve's strip shows the one before"); Equal(host.Strip.Marks().Count, 0);
        host = K2StripOpen(); host.Meanwhile = () => { host.Opening = "o3"; host.Strip.Take(host.Receipt()); }; host.Turn(); host.Strip.Step(true, false); Check(host.Strip.Cells().All(cell => cell.Value == SolveRail.NotKnown), "an answer of the earlier solve is shown");
        // The sample has no way into a live strip.
        Equal(((IStripSource)host.Strip).Sample, null); string surface = Read("app/Chrome/Ui/SolvingSurface.cs"), own = Repo(K2P4Shell + "ShellAdapters.Strip.cs");
        Check(surface.Contains("public SolvingDemo Demo => source.Sample ?? throw ", StringComparison.Ordinal), "a live strip has a sample"); K2P4InOrder(surface, "the live strip", "if (source.Sample == null) { Live(t, now); return; }", "SolvingState state = Demo.State;"); Check(!own.Contains("SolvingDemo", StringComparison.Ordinal), "the adapter has a sample");
    }

    // Never 6: a Target, an A and a B on one position, or in another orbit, that look valid.
    private static void K2StripAWrongRoleIsNamed()
    {
        static string Said(K2StripHost host) => string.Join("; ", host.Strip.Problems().Select(one => one.Text));
        static string Bad(K2StripHost host) => string.Join(" ", host.Strip.Cells().Where(cell => cell.State == "invalid").Select(cell => cell.Slot));
        K2StripHost host = K2StripOpen(); Equal((Said(host), Bad(host)), ("", ""));
        foreach ((Action<K2StripHost> set, string words, string slots) in new (Action<K2StripHost>, string, string)[]
        {
            (one => one.Target = 115, "Target stands on Buffer A", "target buffer_a"), (one => one.Target = 237, "Target stands on Buffer B", "target buffer_b"), (one => one.B = 115, "Buffer B stands on Buffer A", "buffer_a buffer_b"),
            (one => (one.Target, one.B) = (115, 115), "Buffer B stands on Buffer A; Target stands on Buffer A; Target stands on Buffer B", "target buffer_a buffer_b"),
            (one => one.Target = 9000, "Target is in O12, and you work in O33", "target"), (one => one.A = 9000, "Buffer A is in O12, and you work in O33", "buffer_a"), (one => one.B = 9000, "Buffer B is in O12, and you work in O33", "buffer_b"),
        }) { host = K2StripOpen(set); Equal((Said(host), Bad(host)), (words, slots)); Equal(host.Sent.Count, 0, "the strip corrects a role"); }
        // The table of the orbits comes later: until then one position is said, and an orbit is not guessed.
        int? known = null; host = K2StripOpen(one => (one.Target, one.B) = (9000, 115), _ => known); Equal(Said(host), "Buffer B stands on Buffer A"); known = 12; host.Strip.Placed(); Check(Said(host).Contains("Target is in O12", StringComparison.Ordinal), Said(host));
    }

    // Never 7: a press on the strip or in the list that moves a view, or keeps the focus.
    private static void K2StripAPressMovesNoView()
    {
        K2StripHost host = K2StripOpen(); int reads = host.Reads, told = 0; host.Strip.Changed += () => told++;
        foreach (string slot in new[] { "target", "wanted", "buffer_a", "buffer_b" }) { host.Strip.Press(slot); Equal(host.Strip.Pressed, slot); Check(host.Strip.Tip(slot).Split('\n').Length == 2, host.Strip.Tip(slot)); }
        host.Strip.Press("buffer_b"); Equal(host.Strip.Pressed, null); Equal((host.Reads, host.Sent.Count, host.Said.Count, told), (reads, 0, 0, 5), "a press on an item does something else");
        host.Change(() => host.A = null); host.Frames(); host.Strip.Press("buffer_a"); Equal(host.Strip.Pressed, "buffer_a", "a role that nobody named cannot be named"); Check(host.Strip.Marks().All(mark => mark.Slot != "buffer_a"), "an item that nobody named is marked"); host.Strip.Press("target"); host.Opening = "o2"; host.Strip.Take(host.Receipt()); Equal(host.Strip.Pressed, null, "the stress goes into another solve");
        // The window's side: nothing there turns a view, picks, or takes the keyboard; the marks let every press through.
        string own = Repo(K2P4Shell + "ShellAdapters.Strip.cs"), surface = Read("app/Chrome/Ui/SolvingSurface.cs"), view = Read("app/Chrome/Ui/SetupSlotView.cs"); view = view[view.IndexOf("class SetupWaysView", StringComparison.Ordinal)..];
        Check(!Regex.IsMatch(own, @"Camera|ShellPick|ShellLocal|\.Aim\(|\.Spin|\.Frame\(|GrabFocus|SetInputAsHandled|_Input\b|_UnhandledInput"), "the strip's adapter reaches for a view"); Check(own.Contains("\"StripMarks\", MouseFilterEnum.Ignore", StringComparison.Ordinal), "the marks take a press");
        Check(!Regex.IsMatch(view + surface.Replace("FocusMode = FocusModeEnum.All; MouseEntered += () => { if (!HasFocus()) FocusMode = FocusModeEnum.None; }; MouseExited += () => FocusMode = FocusModeEnum.All;", "", StringComparison.Ordinal), "GrabFocus|FocusModeEnum\\.All|OwnedButton|_Input\\(|_UnhandledInput"), "the strip takes the keyboard at a click"); Check(Read("app/Chrome/Ui/ChromeFrame.cs").Contains("ThemeTypeVariation = variation, FocusMode = Control.FocusModeEnum.None };", StringComparison.Ordinal), "a tool button takes the focus");
        Equal(Regex.Matches(view, "new (OwnedB|B)utton").Count, 0, "a button that keeps the focus"); Equal(Regex.Matches(view, @"ButtonIndex: MouseButton\.Left \}\) \{ AcceptEvent\(\); pressed\(\); \}").Count, 1, "a line lets its press through");
    }

    // Never 8: 60 ways, as O34 has them, that move the column or hide what stands under them.
    private static void K2StripALongListKeepsTheColumn()
    {
        K2StripHost host = K2StripListed(change: one => one.Table = _ => Enumerable.Range(0, 60).Select(n => Enumerable.Range(1, 20).Select(turn => turn + n).ToArray()).ToArray()); Equal(host.Strip.Ways!.Ways.Count, 60); Check(host.Strip.Opened, "the list has no room");
        // The room is there from the press on and until the solve is left: a turn, a refusal and another list leave it.
        host.Turn(); Check(host.Strip.Opened && host.Strip.Reason == SolveStrip.Turned, "the room goes with a turn"); host.Strip.Search("target"); Check(host.Strip.Opened && host.Strip.Reason != null, "the room goes with a refusal"); host.Strip.Close(); Check(!host.Strip.Opened, "another solve has an empty room");
        string view = Read("app/Chrome/Ui/SetupSlotView.cs"); view = view[view.IndexOf("class SetupWaysView", StringComparison.Ordinal)..];
        Equal(Regex.Matches(view, @"scroll\.CustomMinimumSize = ").Count, 1, "the room follows the list"); Check(view.Contains("scroll.CustomMinimumSize = new Vector2(0, (IsInsideTree() && GetViewportRect().Size.Y >= HighWindow ? ManyLines : FewLines) * SetupSlotView.RowHeight);", StringComparison.Ordinal), "the room's height is not the window's alone");
        Check(view.Contains("covers.Text = list != null ? CoversShort : \" \"; covers.TooltipText = list?.Covers ?? \"\";", StringComparison.Ordinal), "the host's sentence of what the list covers is lost");
        Check(view.Contains("room.AddChild(reason); room.AddChild(rows); scroll.AddChild(room);", StringComparison.Ordinal), "the ways or the reason stand outside of the room"); Check(view.Contains("head.Visible = scroll.Visible = covers.Visible = source.Opened;", StringComparison.Ordinal), "a part of the slot comes and goes with the list");
        // The same list stays as it is drawn, with its place in the scroll.
        host = K2StripListed(); StripWays before = host.Strip.Ways!; host.Change(() => host.Core = new[] { 1 }); host.Frames(); Check(!ReferenceEquals(before, host.Strip.Ways) && host.Strip.Ways!.Same(before) && !before.Same(null), "the same list is drawn anew"); Check(view.Contains("if (list == null || !list.Same(drawn))", StringComparison.Ordinal), "each reading draws the rows anew");
        // Preview and commit stand in a pane of their own beside the steps, whose pane scrolls.
        Check(Repo(K2P4Shell + "SolvingSteps.cs").Contains("model.Drop(Preview, Pane, DropZone.Left)", StringComparison.Ordinal), "the preview stands in the steps");
    }

    // D-096: a list goes with its place or its buffers. When these come back, by an undo for one, the list does not: a press asks for it.
    private static void K2StripAListThatWentDoesNotComeBack()
    {
        foreach (Action<K2StripHost, bool> moves in new Action<K2StripHost, bool>[] { (one, back) => one.Target = back ? 431 : 600, (one, back) => one.A = back ? 115 : 5, (one, back) => one.B = back ? 237 : null })
        {
            K2StripHost host = K2StripListed(); int asked = host.Asked.Count(one => one == "setup.rows");
            host.Change(() => moves(host, false)); host.Frames(); Equal(host.Strip.Ways, null); Check(host.Strip.Reason is { Length: > 0 }, "nothing says why the list went");
            host.Change(() => moves(host, true)); host.Frames(50); Equal((host.Strip.Ways, host.Strip.Reason), ((StripWays?)null, SolveStrip.PressAgain), "the list comes back unasked"); Equal(host.Asked.Count(one => one == "setup.rows"), asked + 1, "the ways are asked for without a press");
            host.Strip.Search("target"); host.Frames(); Equal(host.Strip.Ways!.Position, 431, "the press brings no list");
        }
        // What leaves the place and the buffers alone leaves the list.
        K2StripHost kept = K2StripListed(); kept.Change(() => { }); kept.Frames(); Check(kept.Strip.Ways != null, "a change elsewhere takes the list away");
    }

    // After a commit the strip says from when the Target is, shows what is true now, and names nothing by itself.
    private static void K2StripAfterACommitTheTargetIsNamedAgainByAPress()
    {
        K2StripHost host = K2StripOpen(); Equal((host.Strip.Note, host.Strip.Again), ((string?)null, false)); (host.WantedAt, host.Holds) = (431, 364); host.Turn(); host.Frames(); Equal((host.Strip.Note, host.Strip.Again), (SolveStrip.Before, true));
        Equal(K2StripSays(host, "wanted"), "Wanted 364 in the Target"); Equal(K2StripSays(host, "target"), "Target 431 holds 364"); host.Frames(200); Equal(host.Sent.Count, 0, "the Target is named again by itself");
        host.Strip.NameAgain(); Equal(host.Sent.Single(), """target.current.set {"piece":364,"destination":431}"""); host.Frames(); Equal((host.Strip.Note, host.Strip.Again), ((string?)null, false)); int said = host.Said.Count; host.Strip.NameAgain(); Equal(host.Sent.Count, 1, "a Target that is as of now is named again");
        // D-100: the second press of a double click changes nothing, so it does not say that the solve changed.
        Equal(host.Said.Count, said, "the second press says: " + host.Said.LastOrDefault());
        // Another surface named another Target meanwhile: the press is for the one that stands there now, and that is as of now.
        host.Turn(); host.Frames(); host.OnPrepare = () => host.Change(() => (host.Target, host.NamedAt) = (600, host.State)); host.Strip.NameAgain(); Equal((host.Sent.Count, host.Target), (1, (int?)600)); Equal(host.Said.Count, said, "the Target that stands is as of now, and something is said");
        // Without a Target there is nothing to name again.
        host.Turn(); host.Frames(); host.OnPrepare = () => host.Change(() => host.Target = null); host.Strip.NameAgain(); Equal((host.Sent.Count, host.Said[^1]), (1, "target.current.set: " + SolveRail.Moved));
    }

    // Each reason is the host's sentence, where the list would stand.
    private static void K2StripTheReasonsAreTheHosts()
    {
        string layer = Repo("rust/c600-command/src/layer/setups.rs"), bridge = Repo("renderer/bridge/host/src/setups.rs");
        foreach ((Action<K2StripHost> set, string why) in new (Action<K2StripHost>, string)[]
        {
            (one => one.Target = null, "name a wanted piece and its Target first"), (one => (one.A, one.B) = (null, null), "name the buffers A and B first"), (one => one.A = null, "name buffer A first"), (one => one.B = null, "name buffer B first"),
            (one => one.Target = 115, "position 115 is one of your buffers, and no way leads to a buffer"), (one => one.Mode = "jumble_on", "the ways to a place need Jumble off"), (one => one.NamedAt = -1, "the puzzle has turned since you named the Target, so name it again"),
        })
        {
            K2StripHost host = K2StripOpen(set); Equal(host.Strip.Reason, null, "a reason without a press"); host.Strip.Search("target"); Equal((host.Strip.Reason, host.Strip.Ways, host.Strip.Opened), (why, (StripWays?)null, true)); Check(layer.Contains(why.Replace("position 115", "{}", StringComparison.Ordinal), StringComparison.Ordinal), why + " is not the layer's");
            // What was missing is there now, which the strip does not guess: it asks for another press.
            host.Change(() => { }); host.Frames(); Equal(host.Strip.Reason, SolveStrip.PressAgain);
        }
        K2StripHost moved = K2StripListed(); moved.Change(() => moved.Target = 600); moved.Frames(); Equal(moved.Strip.Reason, "you name another place or other buffers now, so press the search again"); Check(bridge.Contains(moved.Strip.Reason!, StringComparison.Ordinal), "not the host's sentence");
        // Core is empty: no way can be used, and each can be previewed.
        K2StripHost empty = K2StripListed(change: one => one.Core = []); Equal(empty.Strip.NoUse, SolveStrip.EmptyCore); Check(layer.Contains("\"" + SolveStrip.EmptyCore + "\"", StringComparison.Ordinal), "not the layer's sentence"); empty.Strip.Preview(empty.Strip.Ways!.Ways[0]); Equal(empty.Sent.Count, 2);
        empty.Change(() => empty.Core = new[] { 3 }); empty.Frames(); Equal(empty.Strip.NoUse, null); empty.Busy = "a turn has no answer yet"; empty.Strip.Search("target"); Equal((empty.Sent.Count, empty.Said.Single()), (2, "setup.search: a turn has no answer yet"));
        Check(Read("app/Chrome/Ui/SetupSlotView.cs").Contains("use.Disabled = why != null; use.TooltipText = why ??", StringComparison.Ordinal), "a way that cannot be used does not say why");
    }

    private static void K2StripItReadsOnceForAState()
    {
        K2StripHost host = K2StripOpen(); Equal(host.Reads, 1); host.Frames(500); Equal(host.Reads, 1, "the strip asks in each frame"); host.Strip.Take(host.Receipt(CommandOutcome.Refused, "no")); host.Frames(); Equal(host.Reads, 1, "a refusal is read after");
        host.Turn(); host.Strip.Step(seen: false, waits: false); host.Strip.Step(seen: true, waits: true); Equal(host.Reads, 1, "it reads out of sight or while a turn moves"); host.Strip.Step(true, false); Equal(host.Reads, 2); host.Fails = "no"; host.Turn(); host.Frames(100); Equal(host.Reads, 3, "a reading that failed is asked for in each frame");
        host = K2StripListed(); int reads = host.Reads; host.Change(() => { }); host.Strip.Step(true, false); Equal(host.Reads, reads + 1, "more than one reading a frame"); host.Frames(100); Equal(host.Reads, reads + 3);
    }

    // The marks: a frame stays while a turn moves, the dot waits for the next reading, and each position has its own slots.
    private static void K2StripTheMarksStandOnTheirPositions()
    {
        K2StripHost host = K2StripOpen(); Sequence(host.Strip.Marks(), new[] { ("target", 431), ("buffer_a", 115), ("buffer_b", 237), ("wanted", 512) }); host.Turn(); Sequence(host.Strip.Marks().Select(mark => mark.Slot), new[] { "target", "buffer_a", "buffer_b" }, "the dot stands where the piece was");
        host.WantedAt = 700; host.Frames(); Sequence(host.Strip.Marks().Where(mark => mark.Slot == "wanted").Select(mark => mark.Position), new[] { 700 }); host.Change(() => host.Target = 600); Equal(host.Strip.Marks().Count, 0, "a frame stands where the Target was named before"); host.Frames(); Equal(host.Strip.Marks()[0], ("target", 600));
        // The tables of the model: every position has its orbit, as the atlas counts them, and the slots of its own piece.
        StripPlaces places = StripPlaces.Load(Path.Combine(Root, "assets")); Sequence(Enumerable.Range(0, 35).Select(orbit => places.Core.PiecesOf(orbit)), Atlas.Orbits.Select(orbit => orbit.Pieces));
        Sequence(Enumerable.Range(0, CorePlaces.Pieces).Select(places.Orbit).OfType<int>().GroupBy(orbit => orbit).OrderBy(group => group.Key).Select(group => group.Count()), Atlas.Orbits.Select(orbit => orbit.Pieces), "a position is in another orbit");
        JsonNode known = JsonNode.Parse(Read("tests/host_filter_answers.json"))!["members"]!["members"]![0]!; int at = (int)known["position"]!; Sequence(places.Slots(at), known["slots"]!.AsArray().Select(slot => (int)slot!), "the host has other slots of this position"); Equal(OrbitAtlas.Name(places.Orbit(at)!.Value), ((string)known["position_name"]!).Split('.')[0].TrimStart('@'));
    }

    // The sample strip has the source that it always had, and no part of a live one.
    private static void K2StripTheSampleIsAsItWas()
    {
        var demo = new SolvingDemo(Atlas); IStripSource strip = new SampleStrip(demo); int told = 0; strip.Changed += () => told++; Check(strip.Sample == demo, "another sample"); Sequence(strip.Cells(), demo.State.Cells()); Equal(strip.Problems().Count, demo.State.Problems().Count);
        Equal((strip.Note, strip.Again, strip.Pressed, strip.Setup), ((string?)null, false, (string?)null, (ISetupSource?)null)); demo.SetTarget(OrbitAtlas.Position(1)); Check(told > 0, "the sample's strip is not told of a change"); Sequence(strip.Cells(), demo.State.Cells());
    }

    // The window's side, which needs Godot, by its source.
    private static void K2StripTheWindowKeepsToTheRules()
    {
        string own = Repo(K2P4Shell + "ShellAdapters.Strip.cs"), surface = Read("app/Chrome/Ui/SolvingSurface.cs"), model = Read("app/Chrome/Model/SolveStrip.cs");
        K2P4InOrder(own, "the start", "Control? Part(", "if (!D02.ShellJumble.Solving) return null;", "new SolveStrip(", "new RelationStrip(_model"); Check(own.Contains("ShellChrome.SampleOn", StringComparison.Ordinal), "sample mode has a live strip");
        Check(own.Contains("model.Step(seen, D02.ShellTurn.Runs || seat.Waits()", StringComparison.Ordinal), "it reads while a turn moves"); Check(own.Contains("return seat.Follow() ? request.Failed(SessionRows.OtherSession) : answer;", StringComparison.Ordinal), "an answer of another solve is taken");
        CommandRegistry registry = K2KeysRegistry(); foreach (string row in new[] { SolveStrip.TargetRow, SolveStrip.PreviewRow, SetupSearch.Search, SetupSearch.Use }) Check(registry.Commands.ContainsKey(row), row + " is no row, so a refusal has no name");
        // The two rows have the strip as their owner, and each is written once.
        Check(own.Contains("command is SetupSearch.Search or SetupSearch.Use", StringComparison.Ordinal) && !own.Contains("\"setup.", StringComparison.Ordinal) && !model.Contains("\"setup.search", StringComparison.Ordinal) && !SampleRows.Has("setup.search") && !SampleRows.Has("setup.row.use"), "a row of the ways has no owner");
        // The strip never switches the orbit and never shows where a way came from.
        // Clear alone sends the switch's row, to the orbit that is worked on: the roles go and the orbit stays (K2SolvingTests).
        string clear = Regex.Match(model, @"public void Clear\(\)\r?\n    \{.*?\r?\n    \}", RegexOptions.Singleline).Value; Check(clear.Contains("Send(SolveRail.SwitchRow, $\"{{\\\"orbit\\\":{Number(orbit)}}}\");", StringComparison.Ordinal) && clear.Contains("now.Orbit is { } orbit", StringComparison.Ordinal), "Clear names an orbit of its own");
        Check(!Regex.IsMatch(own + model.Replace(clear, "", StringComparison.Ordinal), "orbit\\.switch|SwitchRow|Rail\\.Switch|[Oo]rigin"), "the strip switches the orbit or reads an origin"); Check(surface.Contains("again.Pressed += source.NameAgain;", StringComparison.Ordinal), "the Target is named again without a press");
    }

    // What the real host answered in O33, step by step. A call or a question that the window sends otherwise fails.
    private sealed class K2StripTape : IRailHost
    {
        private readonly JsonObject[] steps = JsonNode.Parse(Program.Read("tests/host_strip_answers.json"))!.AsArray().Select(step => step!.AsObject()).ToArray();
        private readonly SessionFeed feed = new(LabRegistry(), () => "10:00");
        private int at;
        public readonly SolveStrip Strip;
        public readonly List<string> Said = new();
        public K2StripTape() { Strip = new SolveStrip(this, _ => 33); feed.Received += Strip.Take; }

        private JsonObject Next(string what) => at < steps.Length ? steps[at++] : throw new InvalidOperationException(what + " after the last step");
        private void Takes(JsonObject step) => feed.Take(step["receipts"]!.ToJsonString());
        // The other surfaces and the keys, up to the strip's next step; then a few frames.
        public void Others() { while (at < steps.Length && (string)steps[at]["by"]! != "strip") Takes(steps[at++]); for (int i = 0; i < 6; i++) Strip.Step(seen: true, waits: false); }
        public bool Ended => at == steps.Length;

        public string? Prepare() => null;
        public void Say(string row, string why) => Said.Add(why);
        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
        {
            JsonObject step = Next(request.Json); Check(JsonNode.DeepEquals(JsonNode.Parse(request.Json), step["read"]), $"step {at - 1}: the strip asks {request.Json}, and the host was asked {step["read"]?.ToJsonString() ?? (string?)step["row"]}");
            SolveAnswer<T> answer = request.Read(step["answer"]!.ToJsonString(), present); Check(answer is SolveTold<T>, $"step {at - 1}: {(answer as SolveUntold<T>)?.Reason.Why}"); return answer;
        }
        public SentCall Send(string row, string args, bool confirms)
        {
            JsonObject step = Next(row); Equal((string?)step["row"], row); Check(JsonNode.DeepEquals(JsonNode.Parse(args), step["args"]), $"{row} goes with {args}, and the host was sent {step["args"]!.ToJsonString()}"); long before = feed.Last?.Sequence ?? 0; Takes(step);
            // A preview has its receipt when its job ends.
            return feed.Last is { } last && last.Sequence > before ? new SentCall(SentState.Ended) { Receipt = last } : new SentCall(SentState.Running, 1);
        }
    }

    // Target, buffers, own macro in Core, ways, one alone, use, preview, commit, undo.
    private static void K2StripTheRealHostInO33()
    {
        var tape = new K2StripTape(); SolveStrip strip = tape.Strip; string Says(string slot) { StripCell cell = strip.Cells().Single(one => one.Slot == slot); return $"{cell.Value} {cell.Detail}"; }
        tape.Others(); Equal((strip.Note, strip.Problems().Count), ((string?)null, 0)); string place = strip.Cells()[0].Value; Equal((Says("target"), Says("wanted")), ($"{place} holds {place}", $"{place} in the Target")); Equal(strip.Marks().Count, 4);
        strip.Search("target"); tape.Others(); StripWays list = strip.Ways!; Equal(strip.Head, SolveHistory.Counted(list.Ways.Count, "way") + $" to {place}, the Target"); Equal(strip.NoUse, SolveStrip.EmptyCore, "Core is empty"); StripWay way = list.Ways[^1]; Check(way.Word.Count is > 0 and <= 20 && list.Covers.Contains("orbit 33", StringComparison.Ordinal), list.Covers);
        strip.Use(way); Check(strip.Ways != null, "a refusal takes the list away"); strip.Preview(way); tape.Others(); Equal(strip.NoUse, null, "Core has the solver's macro"); Check(strip.Ways!.Same(list), "the list is another one");
        strip.Use(way); tape.Others(); Check(strip.Ways!.Same(list) && strip.Note == null, "the use takes the list away"); tape.Others(); Equal((strip.Note, strip.Ways, strip.Reason), (SolveStrip.Before, (StripWays?)null, SolveStrip.Turned)); Check(Says("target").StartsWith(place, StringComparison.Ordinal) && strip.Again, "the Target is not said as named before the commit");
        strip.Search("target"); Equal(strip.Reason, "the puzzle has turned since you named the Target, so name it again");
        // One undo of the moves for the commit, and one of the desk for what the use wrote.
        for (int undo = 0; undo < 2; undo++) { tape.Others(); Equal((strip.Note, strip.Again, Says("wanted")), ((string?)null, false, $"{place} in the Target")); }
        Check(tape.Ended, "the strip did not come to the end"); Equal(tape.Said.Count, 0, string.Join("; ", tape.Said));
    }

    // K2 task M3. Never: a role that the solver did not name, a name that is sent before the host has read it, or one press that sends
    // two rows. A piece's Target is its home, and a place is the Target of its own piece.
    private static void K2StripATypedNameIsOneRole()
    {
        foreach ((string row, string typed, string args) in new[]
        {
            ("target.current.set", "O33.C64.d", """{"piece":20616,"destination":20616}"""), ("target.current.set", "@O33.C7.d", """{"piece":2712,"destination":2712}"""),
            ("buffer.assign", "A:@O33.C7.d", """{"role":"A","position":2712}"""), ("buffer.assign", "b:@O33.C7.d", """{"role":"B","position":2712}"""),
        })
        {
            // The first reading of a solve waits for the names.
            K2StripHost host = K2StripOpen(one => one.NamesWait = 3); host.Strip.Type(row, typed); Equal((host.Sent.Count, host.Said.Count, host.Strip.Reads), (0, 0, true), "a role is sent before its name is read");
            int reads = host.Reads; host.Strip.Step(seen: true, waits: true); Equal(host.Reads, reads, "it reads while a turn moves"); host.Strip.Step(true, false); Equal(host.Reads, reads + 1, "more than one reading a frame");
            // The strip may be out of sight: the row is the solver's all the same.
            for (int i = 0; i < 700; i++) host.Strip.Step(seen: false, waits: false); Sequence(host.Sent, new[] { row + " " + args }, typed); Equal((host.Said.Count, host.Strip.Reads), (0, false));
        }
        // With the names there a press is answered at once, and the call form reads as the bare one.
        K2StripHost now = K2StripOpen(); now.Strip.Type("target.current.set", "O33.C64.d"); Equal(now.Sent.Count, 1); now.Frames(); Equal(K2StripSays(now, "target"), "Target 20616 holds 77");
        foreach (string line in new[] { "> buffer.assign B @O33.C7.d", "buffer.assign(\"B\", \"@O33.C7.d\");" }) { TypedCall call = CallLine.Read(line, LabRegistry())!; Equal((call.Command, call.Argument), ("buffer.assign", "B:@O33.C7.d")); }
    }

    // Fault F34 of run 1: a role that was named by another of the piece's names came back under the written one, and nothing said that the
    // two are one piece. It is said once the role stands, and not where the host refused it.
    private static void K2StripAnotherNameOfAPieceIsSaid()
    {
        void Named(K2StripHost one) { one.Names["O34.C50.a"] = ("piece", 13070); one.Names["@O34.C50.a"] = ("position", 13070); one.Names["C64.d"] = ("piece", 20616); (one.Written["O34.C50.a"], one.Written["@O34.C50.a"], one.Written["C64.d"]) = ("O34.C40.b", "@O34.C40.b", "O33.C64.d"); }
        foreach ((string row, string typed, string? told) in new[]
        {
            ("target.current.set", "O34.C50.a", "O34.C50.a is O34.C40.b"), ("target.current.set", "@O34.C50.a", "@O34.C50.a is @O34.C40.b"), ("buffer.assign", "A:@O34.C50.a", "@O34.C50.a is @O34.C40.b"),
            ("target.current.set", "O33.C64.d", null), ("target.current.set", "C64.d", (string?)null),
        })
        { K2StripHost host = K2StripOpen(one => { Named(one); one.NamesWait = 2; }); host.Strip.Type(row, typed); host.Frames(); Equal((host.Sent.Count, host.Said.Count), (1, 0), typed); Sequence(host.Told, told == null ? [] : new[] { row + ": " + told }, typed); }
        K2StripHost refused = K2StripOpen(one => { Named(one); one.Orbit = 12; }); refused.Strip.Type("buffer.assign", "A:@O34.C50.a"); refused.Frames(); Equal((refused.Sent.Count, refused.Told.Count), (1, 0), "a refused role is named twice");
        // The two names are the model's own: one piece, by its place in two of its cells.
        StripPlaces places = StripPlaces.Load(Path.Combine(Root, "assets")); Equal(places.Position(places.Lowest(13070)!.Value), 13070); Sequence(new[] { "O34.C40.b", "O34.C50.a" }.Except(places.Slots(13070).Select(slot => PlaceNames.Spell(places.Orbit(13070), slot))), [], "two pieces");
        Check(Repo(K2P4Shell + "ShellAdapters.Strip.cs").Contains("public void Tell(string row, string words) => _seat?.Frame.Say(", StringComparison.Ordinal), "it is said as a refusal");
    }

    // Never: a wrong or unknown name, a piece as a buffer, a role alone, or the next one of a list that is sent; and another orbit's
    // place as a buffer, which the host refuses in its own words.
    private static void K2StripAWrongNameSendsNothing()
    {
        foreach ((string row, string? typed, string why) in new (string, string?, string)[]
        {
            ("target.current.set", "O99.C1.a", "no name has this form"), ("target.current.set", "20616", "no name has this form"), ("target.current.set", "C3", "C3 is neither a piece nor a place"),
            ("target.current.set", "O33.C64.d:@O33.C7.d", SolveStrip.OneName), ("target.current.set", null, SolveStrip.OneName), ("target.current.set", "next", SolveStrip.PickOne),
            ("buffer.assign", "A:O33.C64.d", "O33.C64.d is a piece, and a buffer is a place: @O33.C64.d"), ("buffer.assign", "A:C3", "C3 is neither a piece nor a place"), ("buffer.assign", "A:@O99.C1.a", "no name has this form"),
            ("buffer.assign", null, SolveStrip.RoleAndPlace), ("buffer.assign", "A", SolveStrip.RoleAndPlace), ("buffer.assign", "C:@O33.C7.d", SolveStrip.RoleAndPlace), ("buffer.assign", "@O33.C7.d", SolveStrip.RoleAndPlace),
            ("buffer.assign", "A:next", SolveStrip.ChooseOne), ("buffer.assign", "A:", SolveStrip.RoleAndPlace),
        }) { K2StripHost host = K2StripOpen(); host.Strip.Type(row, typed); host.Frames(50); Equal((host.Sent.Count, host.Strip.Reads), (0, false), row + " " + typed); Equal(host.Said.Single(), row + ": " + why); }
        K2StripHost other = K2StripOpen(); other.Strip.Type("buffer.assign", "A:@O12.C1.a"); other.Frames(); Equal((other.Sent.Count, other.A), (1, (int?)115), "another orbit's place is a buffer"); Equal(other.Said.Count, 0, "a refusal that the receipt says is said twice");
        Check(Repo("rust/c600-command/src/layer/roles.rs").Contains("is outside the working orbit", StringComparison.Ordinal), "not the layer's sentence");
        // The host says nothing for ten seconds: that is said, and nothing is sent later.
        other = K2StripOpen(one => one.NamesWait = int.MaxValue); other.Strip.Type("target.current.set", "O33.C64.d"); other.Frames(SolveFind.Patience + 5); Equal((other.Sent.Count, other.Said.Single(), other.Strip.Reads), (0, "target.current.set: the session gives no answer", false));
        // The forms that the palette shows name no object.
        ArgumentForm target = LiveArguments.Form("target.current.set")!, buffer = LiveArguments.Form("buffer.assign")!; Check(!target.Needed && buffer.Needed, "the key's row asks for a name, or a buffer is assigned without one");
        Check(!Regex.IsMatch(target.Words + target.Example + buffer.Words + buffer.Example, "[0-9]"), "a form names an object"); Equal(buffer.Begun("b")!.Single(), "B"); Equal(buffer.Begun("A:@O33.C7.d"), null);
    }

    // Never: a name of one solve, or of the ordinary puzzle, that names a role in another one or with Jumble on.
    private static void K2StripANameThatIsStillReadEndsWithItsSolve()
    {
        foreach (Action<K2StripHost> change in new Action<K2StripHost>[] { host => host.Opening = "o2", host => host.Mode = "jumble_on" })
        {
            K2StripHost host = K2StripOpen(one => one.NamesWait = 5); host.Strip.Type("target.current.set", "O33.C64.d"); change(host); host.Strip.Take(host.Receipt()); host.Frames(50); Equal((host.Sent.Count, host.Strip.Reads), (0, false), "a name outlives its solve");
            // The change comes with the keys that the press itself ends.
            host = K2StripOpen(); host.OnPrepare = () => { change(host); host.Strip.Take(host.Receipt()); }; host.Strip.Type("target.current.set", "O33.C64.d"); host.Frames(50); Equal((host.Sent.Count, host.Said.Count), (0, 1));
        }
        K2StripHost on = K2StripOpen(one => one.Mode = "jumble_on"); Check(!on.Strip.Ordinary, "a role of the ordinary solve with Jumble on"); on.Strip.Type("buffer.assign", "A:@O33.C7.d"); on.Strip.NamePiece(5, () => true); Equal((on.Sent.Count, on.Reads), (0, 0));
        Sequence(on.Said, new[] { "buffer.assign: " + SolveRail.JumbleOff, "target.current.set: " + SolveRail.JumbleOff }); Check(K2StripOpen().Strip.Ordinary, "the ordinary solve names no role");
        // One name at a time: the second is refused in words, and the first stands.
        on = K2StripOpen(one => one.NamesWait = 2); on.Strip.Type("target.current.set", "O33.C64.d"); on.Strip.Type("buffer.assign", "A:@O33.C7.d"); on.Frames(); Sequence(on.Sent, new[] { """target.current.set {"piece":20616,"destination":20616}""" }); Equal(on.Said.Single(), "buffer.assign: " + SolveStrip.StillReads);
        // A name of a state that is overtaken is read again, for the solve as it stands.
        on = K2StripOpen(one => one.NamesWait = 2); on.Strip.Type("target.current.set", "O33.C64.d"); on.Turn(); on.Frames(); Equal(on.Sent.Count, 1); Equal(on.NamedAt, on.State);
    }

    // The key of the Target on a selected piece: its home is the Target, wherever it lies. With Jumble on the key names a cap, as before.
    private static void K2StripThePickedPieceGoesHome()
    {
        K2StripHost host = K2StripOpen(); host.Strip.NamePiece(20616, () => true); Equal(host.Sent.Single(), """target.current.set {"piece":20616,"destination":20616}""");
        // A press after a typed name that is still being read wins, and one for another role leaves the name alone.
        K2StripHost late = K2StripOpen(one => one.NamesWait = 2); late.Strip.Type("target.current.set", "O33.C64.d"); late.Strip.NamePiece(364, () => true); late.Frames(); Equal(late.Sent.Single(), """target.current.set {"piece":364,"destination":364}""");
        late = K2StripOpen(one => one.NamesWait = 2); late.Strip.Type("buffer.assign", "A:@O33.C7.d"); late.Strip.NamePiece(364, () => true); late.Frames(); Equal(late.Sent.Count, 2, "a press for the Target drops the name of a buffer");
        host.Strip.NamePiece(364, () => false); Equal((host.Sent.Count, host.Said.Single()), (1, "target.current.set: " + SolveRail.Moved), "another piece is selected by now");
        string piece = Repo(K2P4Shell + "ShellAdapters.Piece.cs"), strip = Repo(K2P4Shell + "ShellAdapters.Strip.cs"), chrome = Repo(K2P4Shell + "ShellChrome.cs");
        // A position chosen from the opened orbit's list comes first, then the ordinary solve, and what is left is the cap's.
        Check(piece.Contains("command == SolveStrip.TargetRow && argument == null && ShellAdapters.Strip.Ordinary && !ShellAdapters.Rail.Listed", StringComparison.Ordinal), "the key of the Target does not ask for the mode");
        // The button never takes the page's position for its own piece, and a click in a view is no choice from the list.
        Check(piece.Contains("button == PieceButton.Target && ShellAdapters.Strip.Ordinary) ShellAdapters.Strip.NamePiece(piece, ", StringComparison.Ordinal), "the button beside a piece names another one");
        string rail = Repo(K2P4Shell + "ShellAdapters.Rail.cs");
        Check(rail.Contains("argument == null && Listed);", StringComparison.Ordinal) && rail.Contains("_clicked = page.Chosen;", StringComparison.Ordinal), "a clicked piece's place takes the key from the piece");
        Check(piece.Contains("button == PieceButton.Target && !ShellAdapters.Strip.Ordinary ? D02.ShellJumble.WhyNoTarget(out _) : null", StringComparison.Ordinal), "the button speaks of a cap in the ordinary solve");
        Check(strip.Contains("public bool Ordinary => _seat != null && _model?.Ordinary == true;", StringComparison.Ordinal), "a window without the strip has roles");
        K2P4InOrder(chrome, "the cap's key", "_ when ShellAdapters.Owner(command, argument) is { } package => package.Unavailable(command, argument),", "\"target.current.set\" when pickedTarget != null && argument == null => null,");
        Check(!PieceButtons.All.First(one => one.Id == PieceButton.Target).Words.Contains("piece's cell as", StringComparison.Ordinal), "the button speaks of a cell in the ordinary solve");
    }

    // A typed search goes to the Target, named or not, or to the wanted piece's place, and any other word is refused.
    private static void K2StripATypedSearchNamesWhereItGoes()
    {
        Equal((SolveStrip.Way(null), SolveStrip.Way("target"), SolveStrip.Way("wanted")), ("target", "target", "wanted")); foreach (string other in new[] { "", "512", "wanted target" }) Equal(SolveStrip.Way(other), null, other);
        K2StripHost host = K2StripOpen(); host.Strip.Search(SolveStrip.Way("target")!); Equal(host.Sent.Single(), """setup.search {"for":"target"}""");
        Equal((host.Strip.Why(SetupSearch.Search, "512"), host.Strip.Why(SetupSearch.Search, "wanted")), ("nothing to do for 512", null)); Check(Repo(K2P4Shell + "ShellAdapters.Strip.cs").Contains("_model?.Search(SolveStrip.Way(argument)!)", StringComparison.Ordinal), "the window reads the word in another way");
    }

    // With no solve, and with Jumble on, no way can be looked for and no role named. The strip, its buttons, the palette and the keys
    // say the one reason; the ways have the layer's own sentence.
    private static void K2StripWhatCannotRunIsOffAndSaysWhy()
    {
        (string Row, string? Argument)[] ways = { (SetupSearch.Search, null), (SetupSearch.Search, "wanted"), (SetupSearch.Use, null) }, roles = { (SolveStrip.BufferRow, "A:@O33.C7.d"), (SolveStrip.BufferRow, SolvingDemo.NextWord), (SolveStrip.TargetRow, "O33.C64.d"), (SolveStrip.TargetRow, null) };
        K2StripHost open = K2StripOpen(), none = K2StripOpen(), jumble = K2StripOpen(one => one.Mode = "jumble_on"); none.Strip.Close(); const string needs = "the ways to a place need Jumble off"; Check(Repo("rust/c600-command/src/layer/setups.rs").Contains(needs, StringComparison.Ordinal), "not the layer's sentence");
        foreach (var (row, argument) in ways.Concat(roles)) Equal((none.Strip.Why(row, argument), jumble.Strip.Why(row, argument)), (SessionRows.NoSession, ways.Contains((row, argument)) ? needs : SolveRail.JumbleOff), $"{row} {argument}");
        foreach (var (row, argument) in new[] { ways[0], ways[1], roles[0], roles[2], roles[3] }) Equal(open.Strip.Why(row, argument), null, $"{row} {argument}");
        static (string?, string?) Buttons(K2StripHost host) => (((ISetupSource)host.Strip).NoSearch, ((IStripRoles)host.Strip).NoRole); Equal((Buttons(open), Buttons(none), Buttons(jumble)), ((null, null), (SessionRows.NoSession, SessionRows.NoSession), (needs, SolveRail.JumbleOff)));
        // A button that cannot act is off with the reason on it, and the adapters ask the model alone, the piece's key too.
        string view = Read("app/Chrome/Ui/SetupSlotView.cs"), entry = Read("app/Chrome/Ui/RoleEntry.cs"), own = Repo(K2P4Shell + "ShellAdapters.Strip.cs"), piece = Repo(K2P4Shell + "ShellAdapters.Piece.cs");
        Check(view.Contains("source.NoSearch", StringComparison.Ordinal) && entry.Contains("roles.NoRole", StringComparison.Ordinal), "a button is offered that cannot act"); Check(own.Contains("Unavailable(string command, string? argument) => _model is not { } model ? SessionRows.NoSession : Next(command) ? null : model.Why(command, argument);", StringComparison.Ordinal), "the palette asks somebody else");
        Check(piece.Contains("command == SolveStrip.TargetRow ? ShellAdapters.Strip.Unavailable(command, argument)", StringComparison.Ordinal), "the key of the Target is offered without a solve");
    }
}
