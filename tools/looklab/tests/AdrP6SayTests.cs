using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// Window package P6, P6.22 to P6.25 and P6.27: what the engine says of the solver's macros, the kept reference, and the constructions of the last buffer. The
// answers have the forms of rust/c600-command/src/layer/compare.rs, reference.rs and endgame.rs.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> AdrP6SayAll() => new (string, Action)[]
    {
        (nameof(P6SayComparesOnlyWhatTheEngineSays), P6SayComparesOnlyWhatTheEngineSays),
        (nameof(P6SayAnAnswerIsOfItsOwnQuestion), P6SayAnAnswerIsOfItsOwnQuestion),
        (nameof(P6SayThreeAnswersAndNoFourth), P6SayThreeAnswersAndNoFourth),
        (nameof(P6SayHoldsACopyAgainstItsSource), P6SayHoldsACopyAgainstItsSource),
        (nameof(P6SayOffersTheKeptReferenceFirst), P6SayOffersTheKeptReferenceFirst),
        (nameof(P6SayAStretchBecomesTheReference), P6SayAStretchBecomesTheReference),
        (nameof(P6SayTheLastBufferNamesNothing), P6SayTheLastBufferNamesNothing),
        (nameof(P6SayTheLastBufferForgetsWhatDoesNotBelong), P6SayTheLastBufferForgetsWhatDoesNotBelong),
        (nameof(P6SayTheRowsAreAnswered), P6SayTheRowsAreAnswered),
    };

    // A session that answers what it is told to, and whose jobs end when the test says so.
    private sealed class P6SayHost : IMacroDeskHost
    {
        public readonly List<(string Row, string Args)> Sent = new(); public readonly Dictionary<string, string> Results = new(); public readonly List<string> Reads = new(); public Func<JsonObject, string> Value = _ => "null"; public string? Refuses; public int Fetched; public readonly HashSet<int> Away = new();
        private ulong calls; public static readonly SolveMoment At = SolveMoment.Of("o1", """{"session":"s","epoch":1,"identity":"full","mode":"jumble_off","head":"e1","state":1,"workspace":1,"protection":0,"digest":"d1"}""")!;
        public string? Prepare() => null; public bool Loose => false; public int? Chosen { get; set; }
        public Action<CommandReceipt>? Hears;
        public CommandReceipt Receipt(string row, ulong job, string? type, CommandOutcome outcome = CommandOutcome.NoEffect, string? why = null) => new(1, "invoke", null, row, null, Array.Empty<Letter>(), outcome, null, why, "s", false, HistoryChange.None, null, 0, new(null, null, 0, 0, null, null), new(null, null, 0, 0, null, null), null, job, PictureState.Current, 1, false)
            { Opening = "o1", Moment = At, Command = "c" + job, Request = "q" + job, Result = type == null ? null : (type, "r" + job) };
        public SentCall Send(string row, string args, UserEvent by)
        {
            Sent.Add((row, args)); ulong job = ++calls;
            if (Refuses is { } why) { CommandReceipt no = Receipt(row, job, null, CommandOutcome.Refused, why); Hears?.Invoke(no); return new(SentState.Ended, job) { Receipt = no }; }
            if (row is LastBuffer.ConfigureRow or MacroChecks.KeepRow) return new(SentState.Ended) { Receipt = Receipt(row, job, null, CommandOutcome.Committed) };
            return new(SentState.Running, job);
        }
        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
        {
            Reads.Add(request.Json); JsonObject asked = JsonNode.Parse(request.Json)!.AsObject();
            return request.Read(new JsonObject { ["version"] = 1, ["read"] = asked["read"]!.DeepClone(), ["request"] = asked.DeepClone(), ["opening"] = "o1", ["revision"] = JsonNode.Parse("""{"session":"s","epoch":1,"identity":"full","mode":"jumble_off","head":"e1","state":1,"workspace":1,"protection":0,"digest":"d1"}"""), ["reading"] = JsonNode.Parse("""{"session":"s","epoch":1,"order":1,"generation":1}"""), ["value"] = JsonNode.Parse(Value(asked)), ["refused"] = null }.ToJsonString(), present);
        }
        public string? Result(string command, string request, string digest) { Fetched++; return Results.GetValueOrDefault(digest); }
        public bool? Home(int piece) => !Away.Contains(piece);
    }
    private static string P6SaySide(string name, int turns, string support, string sockets = "[]") => $$"""{"literal":"l","macro":{"record":"macro/{{name}}","version":1},"moved_pieces":3,"moved_stickers":9,"name":"{{name}}","net_sha256":"n","sockets":{{sockets}},"support":{{support}},"turns":{{turns}}}""";
    private static string P6SayResult(string type, string value, bool stale = false) => $$"""{"type":"{{type}}","stale":{{(stale ? "true" : "false")}},"value":{{value}}}""";
    private static string P6SayJudged(string name, string status, string? why = null) => $$"""{"literal":"l","macro":{"record":"macro/{{name}}","version":1},"name":"{{name}}","net_sha256":null,"support":null,"turns":null,"code":{{(why == null ? "null" : "\"KN2:x\"")}},"reason":{{(why == null ? "null" : $"\"{why}\"")}},"status":"{{status}}"}""";

    private static void P6SayComparesOnlyWhatTheEngineSays()
    {
        string O33 = """[{"orbit":33,"stickers":9,"pieces":3}]""", O34 = """[{"orbit":34,"stickers":9,"pieces":3}]""";
        MacroComparison Of(string b, string orbits, bool effect, bool undoes, bool turns) => MacroComparison.Read(JsonNode.Parse($$"""{"macros":[{{P6SaySide("a", 9, O33)}},{{P6SaySide("b", 9, b, """[{"slot":"target"}]""")}}],"orbits":{{orbits}},"same_effect":{{(effect ? "true" : "false")}},"same_turns":{{(turns ? "true" : "false")}},"undoes":{{(undoes ? "true" : "false")}}}""")!.Deserialize<JsonElement>());
        // The same numbers and orbits are not the same effect.
        MacroComparison same = Of(O33, """[{"orbit":33,"same":false,"undoes":false}]""", false, false, false); Equal(same.Effect, "Not the same effect"); Equal(same.Lines[2], "O33: 3 and 3 pieces, other ways"); Sequence(same.Lines.Skip(3), new[] { "Sockets of a: none", "Sockets of b: Target" });
        Equal(Of(O33, """[{"orbit":33,"same":true,"undoes":false}]""", true, false, false).Effect, "The same effect"); Equal(Of(O33, "[]", true, false, true).Effect, "The same effect, by the same turns"); Equal(Of(O33, """[{"orbit":33,"same":false,"undoes":true}]""", false, true, false).Effect, "Not the same effect: each undoes the other");
        Equal(Of(O34, """[{"orbit":33,"same":false,"undoes":false},{"orbit":34,"same":false,"undoes":false}]""", false, false, false).Lines[3], "O34: 0 and 3 pieces, other ways");
    }

    // An older job's receipt, a stale answer and one of another type are never shown as the answer.
    private static void P6SayAnAnswerIsOfItsOwnQuestion()
    {
        var host = new P6SayHost(); var checks = new MacroChecks(host); host.Value = _ => """{"reference":null}"""; SolveMacro a = P6Of("a", 5, 33), b = P6Of("b", 5, 33); void Hear(CommandReceipt one) => checks.Take(one); host.Hears = Hear;
        string one = P6SayResult("macro_check", $$"""{"macros":[{{P6SayJudged("a", "passed")}}],"passed":1,"failed":0,"unchecked":0}""");
        Equal(checks.Check([a], P6Press), null); Equal(checks.Check([b], P6Press), null); Check(checks.Checked.Runs && checks.Checked.Says == "b is checked\u2026", "it does not say that it runs: " + checks.Checked.Says);
        host.Results["r1"] = one; Hear(host.Receipt(MacroChecks.CheckRow, 1, "macro_check")); Check(checks.Checked.Runs, "the older job's receipt ended the newer question");
        host.Results["r2"] = P6SayResult("macro_comparison", "{}"); Hear(host.Receipt(MacroChecks.CheckRow, 2, "macro_check")); Check(checks.Step(host, P6SayHost.At), "nothing is fetched"); Equal((checks.Checked.Answer, checks.Checked.Says), (null, JobQuestion<ShelfVerdict>.Lost));
        // Each receipt asks once whether the answer still stands.
        checks.Check([a], P6Press); host.Results["r3"] = one; Hear(host.Receipt(MacroChecks.CheckRow, 3, "macro_check")); checks.Step(host, P6SayHost.At); Equal(checks.Checked.Answer?.Counts, "1 passed, 0 failed, 0 unchecked"); int fetched = host.Fetched;
        for (int i = 0; i < 4; i++) checks.Step(host, P6SayHost.At); Equal(host.Fetched, fetched, "an answer is fetched each frame"); host.Results["r3"] = P6SayResult("macro_check", "{}", true); Hear(host.Receipt("macro.save", 9, null, CommandOutcome.Committed)); checks.Step(host, P6SayHost.At);
        Equal((checks.Checked.Answer, checks.Checked.Says), (null, JobQuestion<ShelfVerdict>.Older), "an old answer stands");
        host.Refuses = "one reason"; Equal(checks.Compare(a, b, P6Press), "one reason"); Check(!checks.Compared.Runs && checks.Compared.Says == "one reason", "a refused question runs on"); host.Refuses = null;
        checks.Check([a], P6Press); Hear(host.Receipt(MacroChecks.CheckRow, 5, null, CommandOutcome.Cancelled, "a newer one took its place")); Equal((checks.Checked.Runs, checks.Checked.Says), (false, "a newer one took its place"));
    }

    private static void P6SayThreeAnswersAndNoFourth()
    {
        string why = "the turns that were played are not the ones that the record names";
        ShelfVerdict shelf = ShelfVerdict.Read(JsonNode.Parse($$"""{"macros":[{{P6SayJudged("a", "passed")}},{{P6SayJudged("b", "failed", why)}},{{P6SayJudged("c", "unchecked", "it is of another model")}}],"passed":1,"failed":1,"unchecked":1}""")!.Deserialize<JsonElement>());
        Equal(shelf.Counts, "1 passed, 1 failed, 1 unchecked"); Sequence(shelf.Macros.Select(one => one.Words), new[] { "a: passed", "b: failed, " + why, "c: unchecked, it is of another model" });
        bool threw = false; try { MacroVerdict.Read(JsonNode.Parse(P6SayJudged("a", "safe"))!.Deserialize<JsonElement>()); } catch (FormatException) { threw = true; } Check(threw, "a fourth answer is read");
        string pages = Repo("tools/looklab/app/Chrome/Ui/SayPages.cs"); Check(!Regex.IsMatch(pages, @"\bsafe\b|fits|solves this|recommended", RegexOptions.IgnoreCase), "a page says more than the engine"); Check(MacroChecks.ProvesNot.Contains("does not say that the macro solves anything", StringComparison.Ordinal), "the certificate claims too much");
    }

    // The record keeps the word R as a part of a phase, and the row takes a macro or turns.
    private static void P6SayHoldsACopyAgainstItsSource()
    {
        string? Of(string transform) => P6SayMacro("""{"kind":"variant","phase":null,"entries":null,"label":null,"variant":{"record":"macro/a","version":1,"transform":""" + transform + "}}").Origin?.Transform;
        Equal((Of("\"inverse\""), Of("""{"rotation":17}"""), Of("""{"reference":[]}""")), ("\"inverse\"", """{"rotation":17}""", """{"reference":{"recipe":[]}}"""));
        Equal((Of("""{"reference":[{"record":"macro/r","version":2,"digest":"x"}]}"""), Of("""{"reference":[{"letters":[1,-8]}]}""")), ("""{"reference":{"record":"macro/r","version":2}}""", """{"reference":{"recipe":[{"kind":"word","moves":[1,-8]}]}}"""));
        var host = new P6SayHost(); var checks = new MacroChecks(host); Equal((checks.Hold(P6Of("plain", 5, 33), P6Press), host.Sent.Count), (MacroChecks.NoVariant, 0));
        VariantVerdict other = VariantVerdict.Read(JsonNode.Parse(P6SayJudged("v", "failed", "the turns differ")[..^1] + ""","expected_turns":12,"named":true,"of":null,"same_effect":true,"same_turns":false,"transform":"inverse"}""")!.Deserialize<JsonElement>());
        Sequence(other.Lines, new[] { "v: failed, the turns differ", "Its source and the change give 12 turns, and not these; they do the same" });
    }
    private static SolveMacro P6SayMacro(string origin) => ((SolveTold<SolveChoice>)new P6SayHost { Value = _ => $$"""{"macro":{"origin":{{origin}},"saved":null,"ways":[],"tile":null,"note":"","sockets":[],"effect":null,"pending":false,"reference":{"record":"macro/v","version":1},"name":"v","word":{"alphabet":"full","length":3,"literal":"x"},"refusal":null},"refusal":null}""" }.Read(SolveRequests.Selected, P6SayHost.At)).Value.Macro!;

    private static void P6SayOffersTheKeptReferenceFirst()
    {
        P6DeskHost host = P6DeskOpen(); MacroDesk desk = host.Desk; host.Picks("two"); desk.Mark(); host.Picks("one"); Check(desk.Offer(KeepWay.Reference).Offer!.Args.Contains("macro/two", StringComparison.Ordinal), "the marked macro is not offered");
        host.Reference = """{"word":{"recipe":[{"kind":"word","moves":[5,-8]}]},"turns":2,"refusal":null}"""; host.Tell(); host.Frames(6); KeepOffer kept = desk.Offer(KeepWay.Reference).Offer!; Check(kept.Args.Contains("\"moves\":[5,-8]", StringComparison.Ordinal), "the kept reference does not come first: " + kept.Args);
        Check(desk.Offer(KeepWay.Reference, "word[+1]").Offer!.Args != kept.Args, "a typed word does not come before the kept one");
        // One that no row would take says why, and nothing else takes its place.
        host.Reference = """{"word":{"record":"macro/two","version":1},"turns":null,"refusal":{"code":"KN5:stale.revision_changed","message":"`macro/two` has another version"}}"""; host.Tell(); host.Frames(6); Equal(desk.Offer(KeepWay.Reference), ((KeepOffer?)null, "`macro/two` has another version")); Check(desk.Checks.Reference!.Words.Contains("cannot be used", StringComparison.Ordinal), desk.Checks.Reference.Words);
        host.Reference = """{"word":{"recipe":[]},"turns":0,"refusal":null}"""; host.Tell(); host.Frames(6); Equal(desk.Checks.Reference!.Words, "no turns, the reference that changes nothing");
    }

    // P6.24 from the history: the stretch's own two ends go out, once, and a refusal is not told as done.
    private static void P6SayAStretchBecomesTheReference()
    {
        P3Host host = P3Open(P3Brief); TreeHand hand = P3Hand(host); SolveTree tree = host.Tree!; var asked = new List<(long, long)>(); string? why = null; hand.Refers = (first, last) => { asked.Add((first, last)); return why; };
        tree.Choose("stretch/2"); TreeStretch of = hand.StretchOf("stretch/2")!; hand.Do(TreeHand.Refer); Sequence(asked, new[] { (of.First, of.Last) }); Equal(host.Sent.Count, 0, "the history sends a row of the macros"); string told = P3Said(host); Check(told.Contains("reference word", StringComparison.Ordinal), told);
        why = "no"; hand.Do(TreeHand.Refer); Equal((asked.Count, host.Said.Count), (2, 0)); tree.Choose(95); Check(hand.Deeds().All(one => one.Id != TreeHand.Refer), "a step alone has the press of a stretch");
        P6DeskHost desk = P6DeskOpen(); try { desk.Desk.Refer(104, 110, P6Press); } catch (Exception e) when (e.Message.StartsWith("another row", StringComparison.Ordinal)) { } Equal((desk.Sent[^1].Row, desk.Sent[^1].Args), (MacroChecks.KeepRow, """{"word":{"history":{"first":104,"last":110}}}"""));
        Check(Repo("renderer/shell/project/ShellAdapters.Tree.cs").Contains("Refers = (first, last) => ShellAdapters.Macros.Refer(first, last,", StringComparison.Ordinal), "the program does not join the two");
    }

    // The solver names the construction and each value. Nothing stands before the press, and the list is as the engine gave it.
    private static void P6SayTheLastBufferNamesNothing()
    {
        var host = new P6SayHost { Value = P6SayLast }; var last = new LastBuffer(host, text => text == "@300" ? 300 : null); void Steps(int n = 8) { for (int i = 0; i < n; i++) last.Step(host, P6SayHost.At); }
        Steps(); Equal((last.Family, host.Reads.Count), (null, 0), "something is read before the solver opens it"); last.Choose("transfer"); Steps(); Check(host.Reads.All(read => read.Contains("endgame.values", StringComparison.Ordinal)), "a value is asked for that nobody named: " + string.Join(" ", host.Reads));
        Equal((last.Put("x", "nowhere"), last.Place("x"), last.Put("q", "@300")), (LastBuffer.NoPlace, null, LastBuffer.NotNamed)); Equal((last.Put("x", "@300"), last.Place("x")), (null, (int?)300)); host.Away.Add(11); Steps();
        Equal(string.Join(" ", last.Choices!.Elements.Select(LastBuffer.Rounds)), "no turn (1 2 3) (1 3 2) (1 2)"); Equal((last.Turn("q"), last.Whole, last.Home(10), last.Home(11)), (null, false, (bool?)true, (bool?)false)); Equal(last.Check(P6Press), LastBuffer.NotNamed);
        last.Turned("q", 1); Equal(last.Parameters, """{"x":300,"q":[1,2,0]}"""); Steps(); Equal(last.WordText, "72 turns: word[+5, -8, \u2026"); Equal((last.Recipe, last.Check(P6Press)), (null, null)); Equal(host.Sent[^1], (LastBuffer.CheckRow, """{"family":"transfer","parameters":{"x":300,"q":[1,2,0]}}"""));
        host.Results["r1"] = P6SayResult("endgame_check", """{"checks":{"effect":true,"nothing_moves":false,"places_kept":true},"collateral":[],"pairs":[[1,2],[2,3]],"recipe":[{"kind":"star"}],"turns":72}""", true); last.Take(host.Receipt(LastBuffer.CheckRow, 1, "endgame_check")); Steps();
        // A turn makes the check of a construction not old: it speaks of no state.
        Equal(last.Recipe, """[{"kind":"star"}]"""); Sequence(last.Checked!.Lines.Skip(1), new[] { "In its orbit 2 stickers go elsewhere, and every piece stays at its place", "It moves no other orbit" }); last.Take(host.Receipt("operation.execute", 7, null, CommandOutcome.Committed)); Steps(); Check(last.Recipe != null, "a turn takes the check away");
        // Another value takes everything with it that was said of the one before.
        last.Turned("q", 2); Equal((last.Recipe, last.Word, last.CheckSays), (null, null, null)); string code = Repo("tools/looklab/app/Chrome/Model/LastBuffer.cs"); Check(!Regex.IsMatch(code, @"OrderBy|MinBy|MaxBy|Sort\("), "the values are put in an order"); Sequence(LastBuffer.Families.Select(one => one.Id), new[] { "placement-star", "transfer", "buffer-a", "final-b" });
    }
    private static string P6SayLast(JsonObject asked) => (string)asked["read"]! switch
    {
        "endgame.choices" => (int)asked["position"]! < 400 ? """{"family":"transfer","values":["x","q"],"orbit":33,"position":300,"buffers":[10,11],"frames":"f","frame":[1,2,3],"elements":[[0,1,2],[1,2,0],[2,0,1],[1,0,2]]}""" : """{"family":"transfer","values":["x","q"],"orbit":34,"position":500,"buffers":[20,21],"frames":"f","frame":[1,2,3],"elements":[[0,1,2],[1,2,0]]}""",
        "endgame.word" => """{"letters":[5,-8],"next":2,"turns":72}""", "endgame.values" => """{"values":[{"family":"transfer","parameters":{"q":[2,0,1],"x":301}}]}""", _ => "null",
    };

    private static void P6SayTheLastBufferForgetsWhatDoesNotBelong()
    {
        var host = new P6SayHost { Value = P6SayLast }; var last = new LastBuffer(host, text => int.TryParse(text.TrimStart('@'), out int at) ? at : null); void Steps() { for (int i = 0; i < 8; i++) last.Step(host, P6SayHost.At); }
        last.Choose("transfer"); last.Put("x", "@300"); Steps(); last.Turned("q", 1); last.Put("x", "@301"); Steps(); Check(last.Turn("q") != null, "another place of the same orbit takes the turning away"); last.Put("x", "@500"); Steps(); Equal((last.Turn("q"), last.Whole), (null, false), "a turning of another orbit's group stays");
        Check(last.Keeps && last.Place("x") == 500, "the kept values came by themselves"); last.TakeKept(); Steps(); Equal((last.Parameters, last.Word != null), ("""{"x":301,"q":[2,0,1]}""", true)); last.Keep(P6Press); Equal(host.Sent[^1], (LastBuffer.ConfigureRow, """{"family":"transfer","parameters":{"x":301,"q":[2,0,1]}}"""));
        last.Choose("final-b"); Equal((last.Place("x"), last.Keeps), (null, false)); last.Forget(); Equal((last.Family, last.Parameters), (null, "{}"));
    }

    // Each row that lost its sentence of "what to do instead" is done on a page, and the page opens from the palette.
    private static void P6SayTheRowsAreAnswered()
    {
        foreach (string row in new[] { "macro.socket.set", "macro.metadata.set", "macro.variant.create", "macro.compose", "macro.operand.set", "macro.filter", MacroChecks.CompareRow, MacroChecks.CheckRow, MacroChecks.VariantRow, MacroChecks.KeepRow, LastBuffer.ConfigureRow, LastBuffer.ChoicesRow, LastBuffer.CheckRow })
            Check(Repo("tools/looklab/app/Chrome/Ui/ShelfView.cs").Contains($"[\"{row}\"] = Page.", StringComparison.Ordinal) || row.StartsWith("endgame.", StringComparison.Ordinal), row + " opens no page");
        string adapter = Repo("renderer/shell/project/ShellAdapters.Macros.cs"), services = Repo("renderer/shell/project/SessionServices.cs"); Check(adapter.Contains("desk.Shelf.Put(ShelfKind.LastBuffer, _jumble == true ? []", StringComparison.Ordinal) && adapter.Contains("library.JobResult(seat.Host, command, request, digest)", StringComparison.Ordinal), "the program has no shelf of the last buffer, or fetches no answer");
        Check(services.Contains("Await(Certificate, new { macro =", StringComparison.Ordinal) && Repo("renderer/shell/project/ShellAdapters.Services.cs").Contains("services.Certified = ShellAdapters.Macros.Certified;", StringComparison.Ordinal), "no file window writes a certificate");
    }
}
