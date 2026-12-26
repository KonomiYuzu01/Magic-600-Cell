using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// K2 wiring package P4: the history of the open solve. The host is its own recorded answers (K2ReadingsTests.cs), so a request
// that the host was never asked fails a test. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2HistoryTests() => new (string, Action)[]
    {
        (nameof(K2HistTheListIsTheHostsPageByPage), K2HistTheListIsTheHostsPageByPage),
        (nameof(K2HistAPressIsForTheEntryOfThisReading), K2HistAPressIsForTheEntryOfThisReading),
        (nameof(K2HistNothingOfAnotherOpeningStays), K2HistNothingOfAnotherOpeningStays),
        (nameof(K2HistAChangeWhileTheSolverScrolls), K2HistAChangeWhileTheSolverScrolls),
        (nameof(K2HistAFailedReadingIsNoEmptyHistory), K2HistAFailedReadingIsNoEmptyHistory),
        (nameof(K2HistAJumpSaysItsStepsFirst), K2HistAJumpSaysItsStepsFirst),
        (nameof(K2HistOnePageAFrameAndNoneInATurn), K2HistOnePageAFrameAndNoneInATurn),
        (nameof(K2HistAConfirmationIsASecondPress), K2HistAConfirmationIsASecondPress),
        (nameof(K2HistAWordIsCopiedOrPreviewed), K2HistAWordIsCopiedOrPreviewed),
        (nameof(K2HistTheLayoutIsAListOfItsOwn), K2HistTheLayoutIsAListOfItsOwn),
        (nameof(K2HistWhatCannotBeDoneSaysWhy), K2HistWhatCannotBeDoneSaysWhy),
        (nameof(K2HistALineSaysWhatTheEntryWas), K2HistALineSaysWhatTheEntryWas),
        (nameof(K2HistThereIsOneHistory), K2HistThereIsOneHistory),
    };

    private sealed record K2HistCase(JsonNode Request, SolveMoment Present, HistoryPlace Moves, string Answer);
    private static readonly Lazy<IReadOnlyDictionary<string, K2HistCase>> K2HistRecord = new(() =>
        JsonNode.Parse(Repo("renderer/bridge/host/tests/data/solve-readings.json"))!["cases"]!.AsArray().ToDictionary(one => (string)one!["name"]!, one =>
        {
            JsonNode moves = one!["moves"]!;
            return new K2HistCase(one["request"]!, SolveMoment.Of((string)one["answer"]!["opening"]!, one["revision"]!.ToJsonString())!,
                new HistoryPlace(null, null, (int)moves["cursor"]!, (int)moves["length"]!, null, null), one["answer"]!.ToJsonString());
        }));

    // The host as it stands: the answers of the record that it gives now.
    private sealed class K2HistHost : ISolveReader
    {
        public string[] Now = Array.Empty<string>();
        public string? Fails;
        public int Reads;
        // What happens under a reading: a key that was on its way ends first.
        public Action? Meanwhile;
        // Another answer than the recorded one, by its name.
        public Func<string, string, string> Says = (_, answer) => answer;
        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
        {
            Reads++;
            if (Fails != null) return request.Failed(Fails);
            JsonNode asked = JsonNode.Parse(request.Json)!;
            string name = Now.FirstOrDefault(name => JsonNode.DeepEquals(K2HistRecord.Value[name].Request, asked)) ?? throw new Exception("the host was never asked " + request.Json);
            Meanwhile?.Invoke();
            return request.Read(Says(name, K2HistRecord.Value[name].Answer), present);
        }
    }

    private static CommandReceipt K2HistReceipt(string name, string? row = null, HistoryWay? way = null, int steps = 0)
    {
        K2HistCase at = K2HistRecord.Value[name];
        return new CommandReceipt(1, "invoke", null, row, null, Array.Empty<Letter>(), CommandOutcome.Committed, null, null, at.Present.Session, true, way == null ? HistoryChange.None : HistoryChange.Mechanical, way, steps,
            at.Moves, new HistoryPlace(null, null, 0, 0, null, null), null, null, PictureState.Current, 1, false) { Opening = at.Present.Opening, Moment = at.Present };
    }

    // The history of the solve as the named answers tell it, with its first page read.
    private static (SolveHistory History, K2HistHost Host) K2HistOpen(int limit, params string[] now)
    {
        var history = new SolveHistory(limit); var host = new K2HistHost { Now = now };
        history.Take(K2HistReceipt(now[0])); history.Step(host, false);
        Check(history.Moves.Stands, "the first page is not shown: " + history.Moves.Untold);
        return (history, host);
    }

    private static readonly string[] K2HistTold = { "history first", "history next", "history last", "action undo", "action redo", "action copy", "action preview", "history layout" };
    private static readonly string[] K2HistLived = { "lived first", "lived next", "lived undo", "lived start", "lived forward", "lived layout", "lived layout undo" };
    private static long[] K2HistRows(SolveList list) => (list.Shown?.Entries ?? Array.Empty<SolveEntry>()).Select(entry => entry.Entry).ToArray();
    private static JsonNode K2HistValue(string name) => JsonNode.Parse(K2HistRecord.Value[name].Answer)!["value"]!;
    private static void K2HistNotSent(SolvePress press, string? why, string what)
    {
        Check(press is { Row: null, Args: null, Copy: null }, what + " was sent");
        Equal(press.Why, why, what);
    }

    private static void K2HistTheListIsTheHostsPageByPage()
    {
        (SolveHistory history, K2HistHost host) = K2HistOpen(4, K2HistTold);
        Sequence(K2HistRows(history.Moves), new long[] { 9, 8, 7, 6 }, "the first page");
        for (int i = 0; i < 5; i++) history.Step(host, false);
        Equal(host.Reads, 1, "a page that nobody asked for");
        history.Moves.More(); history.Step(host, false); Sequence(K2HistRows(history.Moves), new long[] { 9, 8, 7, 6, 5, 4, 3, 2 }, "two pages");
        history.Moves.More(); history.Step(host, false); Sequence(K2HistRows(history.Moves), new long[] { 9, 8, 7, 6, 5, 4, 3, 2, 1 }, "the whole history");
        history.Moves.More(); history.Step(host, false); Equal((host.Reads, history.Moves.Shown!.Next), (3, (long?)null), "a page after the last one");
        // The program's own page has 50 entries.
        (history, host) = K2HistOpen(SolveHistory.PageSize, K2HistLived); Equal(history.Moves.Shown!.Entries.Count, 50, "a page");
        history.Moves.More(); history.Step(host, false); Sequence(K2HistRows(history.Moves), Enumerable.Range(1, 58).Reverse().Select(n => (long)n), "both pages of a long solve");
    }

    // Never 1: an action by the place in the list, or with a hint, a number or a confirmation of an earlier reading.
    private static void K2HistAPressIsForTheEntryOfThisReading()
    {
        (SolveHistory history, K2HistHost host) = K2HistOpen(4, K2HistTold);
        SolvePress press = history.Press("session.undo", "history:8", host);
        Equal((press.Row, press.Confirms), ("session.undo", false)); Check(JsonNode.DeepEquals(JsonNode.Parse(press.Args!), K2HistValue("action undo")["args"]), "other args than the host's: " + press.Args);
        // The host has gone on, and no receipt says so: a preview was computed.
        host.Now = new[] { "moved action stale", "moved first", "moved undo" }; int reads = host.Reads;
        K2HistNotSent(history.Press("session.undo", "history:8", host), SolveRequests.Changed, "an undo of an earlier reading");
        Equal((host.Reads, history.Moves.Stands, history.Refused!.Value.Entry), (reads + 1, false, 8L), "the press was sent again, or the list stands");
        K2HistNotSent(history.Press("session.undo", "history:8", host), SolveHistory.Again, "an undo of a list that is read again"); Equal(host.Reads, reads + 1, "the host was asked for it");
        history.Step(host, false); Check(history.Moves.Stands, "the first page was not read again");
        press = history.Press("session.undo", "history:8", host); Check(JsonNode.DeepEquals(JsonNode.Parse(press.Args!), K2HistValue("moved undo")["args"]), "the hint of the reading before: " + press.Args);
        // A receipt came: what is on the screen is of the solve before it.
        history.Take(K2HistReceipt("changed first")); K2HistNotSent(history.Press("session.undo", "history:8", host), SolveHistory.Again, "an undo after another step");
        // A key that was on its way opened another solve, or made another step, under the press.
        foreach (string other in new[] { "opened first", "changed first" })
        {
            (history, host) = K2HistOpen(4, K2HistTold); SolveHistory open = history; host.Meanwhile = () => open.Take(K2HistReceipt(other));
            K2HistNotSent(history.Press("session.undo", "history:8", host), SolveRequests.Changed, "an undo that was asked for before " + other);
        }
        // An agreement goes with its reading.
        (history, host) = K2HistOpen(SolveHistory.PageSize, K2HistLived); history.Press("session.undo", "history:55", host); history.Step(host, false); string yes = history.Asked!.Argument;
        history.Take(K2HistReceipt("lived first")); Check(history.Asked == null, "a question outlives its reading"); history.Step(host, false);
        K2HistNotSent(history.Press("session.undo", yes, host), SolveHistory.NotAsked, "an agreement to an earlier question");
        foreach (string? wrong in new[] { null, "8", "history:", "history:t-0008", "history:8,9", "history:-8", "history:8:1:1" }) Equal(history.Why("session.rollback", wrong), SolveHistory.NeedsEntry, "the argument " + wrong);
    }

    // Never 2: the history of another opening as the present one.
    private static void K2HistNothingOfAnotherOpeningStays()
    {
        (SolveHistory history, K2HistHost host) = K2HistOpen(4, K2HistTold);
        history.Toggle("history:8"); history.Moves.Seen(7, 7);
        history.Take(K2HistReceipt("opened first"));
        Check(history is { Moves: { Shown: null, Place: 0, Stands: false }, Opened: null, Asked: null }, "something of the solve that was left stays");
        // Its answer comes late, and is taken for none of the open solve's.
        for (int i = 0; i < SolveList.Tries + 2; i++) history.Step(host, false);
        Check(history.Moves is { Shown: null, Untold.Code: SolveRequests.Stale }, "the answer of another opening is shown"); Equal(host.Reads, 1 + SolveList.Tries, "an answer that never fits is asked for without end");
        host.Now = new[] { "opened first" }; history.ReadAgain(); history.Step(host, false); Equal((history.Moves.Stands, history.Moves.Shown!.At), (true, 8L), "the open solve");
        // The other solve is opened under the reading itself.
        history = new SolveHistory(4); host = new K2HistHost { Now = K2HistTold }; history.Take(K2HistReceipt("history first"));
        host.Meanwhile = () => history.Take(K2HistReceipt("opened first")); history.Step(host, false); Check(history.Moves is { Shown: null, Untold: null }, "the page of the solve that was left is shown, or its failure");
        host.Meanwhile = null; host.Now = new[] { "opened first" }; history.Step(host, false); Check(history.Moves.Stands, "the solve that was opened is not read");
        history.Close(); Check(history is { Present: null, Moves.Shown: null } && history.Why("session.undo", "history:8") == SessionRows.NoSession, "a history without a solve");
    }

    // Never 2: entries missing, doubled or out of order while the solve changes under the solver's scrolling.
    private static void K2HistAChangeWhileTheSolverScrolls()
    {
        foreach (bool told in new[] { true, false })
        {
            (SolveHistory history, K2HistHost host) = K2HistOpen(4, K2HistTold); SolveList list = history.Moves;
            list.More(); history.Step(host, false); list.Seen(3, 3);
            host.Now = new[] { "history stale", "changed first", "changed next", "changed last" };
            // Another step: by its receipt, or found by the page that goes on after it.
            var shown = new List<long[]>();
            if (told) history.Take(K2HistReceipt("changed first"));
            else { host.Now = new[] { "moved stale", "moved first", "moved next" }; list = history.Moves; list.Due(); list.Seen(0, 0); history.Step(host, false); list.Seen(3, 3); Check(list.Stands, "the first page"); list.More(); }
            for (int i = 0; i < 6; i++) { int reads = host.Reads; history.Step(host, false); Check(host.Reads - reads <= 1, "two pages at once"); shown.Add(K2HistRows(list)); }
            foreach (long[] rows in shown) Check(rows.Zip(rows.Skip(1)).All(pair => pair.First > pair.Second) && rows.Length >= 4, "rows are doubled or out of order: " + string.Join(" ", rows));
            Sequence(shown[^1], told ? new long[] { 11, 9, 8, 7, 6, 5, 4, 3 } : new long[] { 9, 8, 7, 6, 5, 4, 3, 2 }, "the list down to the solver's entry"); Equal((list.Place, list.Stands), (3L, true), "the solver's place");
            if (told) Sequence(shown[0], new long[] { 9, 8, 7, 6, 5, 4, 3, 2 }, "a list with less than the solver looks at");
        }
        // All that the solver sees is read, not only the entry at the top.
        (SolveHistory low, K2HistHost below) = K2HistOpen(4, K2HistTold); low.Moves.Seen(6, 5); low.Moves.More(); low.Step(below, false); below.Now = new[] { "changed first", "changed next", "changed last" }; low.Take(K2HistReceipt("changed first")); low.Step(below, false); low.Step(below, false); Equal(K2HistRows(low.Moves).Length, 8, "the rows under the solver's place");
        // The page that goes on is refused, since a preview was computed between the two.
        (SolveHistory scrolled, K2HistHost at) = K2HistOpen(4, K2HistTold); scrolled.Moves.Seen(7, 7); scrolled.Moves.More(); at.Now = new[] { "moved stale", "moved first", "moved next" };
        scrolled.Step(at, false); Check(scrolled.Moves is { Stands: false, Untold: null } && K2HistRows(scrolled.Moves).Length == 4, "a page of an earlier reading was joined or the list went");
        scrolled.Step(at, false); Sequence(K2HistRows(scrolled.Moves), new long[] { 9, 8, 7, 6 }, "the first page again"); scrolled.Moves.More(); scrolled.Step(at, false); Equal(K2HistRows(scrolled.Moves).Length, 8, "the page after it");
    }

    // Never 3.
    private static void K2HistAFailedReadingIsNoEmptyHistory()
    {
        var history = new SolveHistory(4); var host = new K2HistHost { Now = K2HistTold, Fails = "KN4:persistence.io: the folder is gone (os error 3)" };
        history.Take(K2HistReceipt("history first")); Check(history.Moves is { Shown: null, Untold: null }, "a history that is not read yet is empty");
        history.Step(host, false); Check(history.Moves is { Shown: null, Stands: false, Untold: not null }, "a failed reading shows a list");
        Check(SolveHistoryWords.Failed(history.Moves.Untold!).StartsWith("The history cannot be read: ", StringComparison.Ordinal) && SolveHistoryWords.Failed(history.Moves.Untold!) != SolveHistoryWords.None, "it says nothing");
        history.Step(host, false); Equal(host.Reads, 1, "a failed reading is asked for in every frame");
        host.Fails = null; history.ReadAgain(); history.Step(host, false); Equal((history.Moves.Shown!.Entries.Count, history.Moves.Untold), (4, null), "read again");
        // A later page fails: the rows stand, and the end says why.
        host.Fails = "gone"; history.Moves.More(); history.Step(host, false); Equal((history.Moves.Shown!.Entries.Count, history.Moves.Untold!.Why), (4, "gone")); history.Moves.More(); history.Step(host, false); Equal(host.Reads, 3, "it is asked for without the solver");
        // The next change fails: the older rows are not the present history.
        history.Take(K2HistReceipt("changed first")); history.Step(host, false); Check(history.Moves is { Shown: null, Untold: not null }, "the rows of an earlier state stay");
        history.Take(K2HistReceipt("history first") with { Moment = null }); Check(history.Moves is { Shown: null, Untold: not null }, "a receipt that does not read is an empty history");
        (history, _) = K2HistOpen(4, "history empty"); Check(history.Moves is { Untold: null, Shown.Entries.Count: 0, Stands: true }, "a new solve");
        string panel = Repo("tools/looklab/app/Chrome/Ui/SolveHistoryPanel.cs");
        Check(Regex.IsMatch(panel, @"if \(list\.Shown is \{ \} page\)\s*\{[^{}]*\{ \} left\)[^{}]*page\.Entries\.Count == 0\) above\.AddChild\([^;]*SolveHistoryWords\.None") && Regex.IsMatch(panel, @"else if \(list\.Untold is \{ \} why\) \{ above\.AddChild\(Line\(SolveHistoryWords\.Failed\(why\)"), "the panel tells the two apart no more");
    }

    // Never 4.
    private static void K2HistAJumpSaysItsStepsFirst()
    {
        (SolveHistory history, K2HistHost host) = K2HistOpen(SolveHistory.PageSize, K2HistLived);
        K2HistNotSent(history.Press("session.rollback", "history:0", host), null, "a jump that nobody was asked about");
        Equal((history.Asked!.Steps, history.Asked.Text, history.Asked.Yes), (55L, "Go back 55 steps to the start? It lets go of protected orbits.", "Go back 55 steps"));
        K2HistNotSent(history.Press("session.rollback", history.Asked.Argument, host), SolveHistory.NotAsked, "a jump whose question no frame has shown");
        history.Press("session.rollback", "history:0", host); history.Step(host, false);
        K2HistNotSent(history.Press("session.rollback", "history:0", host), null, "a second press on the first control"); history.Step(host, false);
        K2HistNotSent(history.Press("session.rollback", "history:0:54", host), SolveHistory.NotAsked, "a jump with another number of steps");
        history.Press("session.rollback", "history:0", host); history.Step(host, false); SolvePress press = history.Press("session.rollback", "history:0:55", host);
        JsonNode args = K2HistValue("lived start")["args"]!.DeepClone(); args["confirm"] = true;
        Check(press is { Row: "session.rollback", Confirms: true } && JsonNode.DeepEquals(JsonNode.Parse(press.Args!), args), "the jump is not what the host gave: " + press.Args);
        K2HistNotSent(history.Press("session.rollback", "history:0:55", host), SolveHistory.NotAsked, "one agreement for two jumps");
        K2HistNotSent(history.Press("session.rollback", "history:58", host), null, "a jump that needs no confirmation and says no steps"); Equal(history.Asked!.Text, "Go forward 3 steps to entry 58?"); history.Step(host, false);
        press = history.Press("session.rollback", history.Asked.Argument, host); Check(press.Args == K2HistValue("lived forward")["args"]!.ToJsonString(), "a confirmation that the host did not ask for: " + press.Args);
        // Every entry between has the host's number, which is that of the steps on the list; the window does not count them.
        SolveHistoryPage page = history.Moves.Shown!;
        foreach (SolveEntry entry in page.Entries.Where(entry => entry.Actions["rollback"].Refusal == null))
            Equal(history.Steps(entry.Entry), (long)page.Entries.Count(one => entry.State == "applied" ? one.State == "applied" && one.Entry > entry.Entry : one.State == "undone" && one.Entry <= entry.Entry), $"the steps to entry {entry.Entry}");
        Equal((history.Steps(50), history.Why("session.rollback", "history:50")), (5L, (string?)null)); Check(page.Entries.Any(entry => entry.State == "undone"), "no undone entry was looked at");
        // An answer without a number is no jump: the solver would not know how far it goes.
        JsonNode silent = JsonNode.Parse(K2HistRecord.Value["lived forward"].Answer)!; Check(silent["value"]!.AsObject().Remove("steps"), "the host's answer has no number of steps");
        Equal((SolveRequests.Action(page, 58, "rollback").Read(silent.ToJsonString(), history.Present!) as SolveTold<SolveAction>)?.Value.Steps, null, "a number that nobody gave");
        Check(!Read("app/Chrome/Model/SolveHistory.cs").Contains(".Cursor", StringComparison.Ordinal), "the window counts the steps itself");
        // A jump that stopped: what is left of it, and the words of what was done, from the receipt.
        (history, host) = K2HistOpen(4, "stopped first", "stopped resume"); SolveRollback left = history.Moves.Shown!.Rollback!;
        Equal((SolveHistoryWords.Stopped(left), left.Target, history.Steps(1)), ("The jump stopped after 2 of 3 steps", 1L, 1L)); history.Press("session.rollback", "history:1", host); Equal(history.Asked!.Yes, "Go back 1 step");
        // The entry that it goes to stands on a page that is not read yet.
        host.Says = (name, answer) =>
        {
            if (name != "stopped first") return answer;
            JsonNode shorter = JsonNode.Parse(answer)!; JsonArray rows = shorter["value"]!["entries"]!.AsArray(); rows.RemoveAt(3); shorter["value"]!["next"] = 2;
            return shorter.ToJsonString();
        };
        history.Take(K2HistReceipt("stopped first")); history.Step(host, false); Sequence(K2HistRows(history.Moves), new long[] { 4, 3, 2 }, "the page without the entry");
        Equal((history.Why("session.rollback", "history:1"), history.Steps(1)), ((string?)null, 1L)); history.Press("session.rollback", "history:1", host); Equal(history.Asked!.Yes, "Go back 1 step");
        Equal(history.Why("session.undo", "history:1"), SolveHistory.NoEntry, "an undo of an entry that is not on the page");
        Equal(SolveHistory.Jumped(K2HistReceipt("stopped first", "session.rollback", HistoryWay.Undo, 2)), "Went back 2 steps"); Equal(SolveHistory.Jumped(K2HistReceipt("stopped first", "session.undo", HistoryWay.Undo, 1)), null, "a step back is no jump");
    }

    // Never 5.
    private static void K2HistOnePageAFrameAndNoneInATurn()
    {
        var history = new SolveHistory(4); var host = new K2HistHost { Now = K2HistTold }; history.Take(K2HistReceipt("history first"));
        for (int i = 0; i < 100; i++) history.Step(host, waits: true);
        Equal(host.Reads, 0, "a page is read while a turn moves"); Check(history.Moves is { Shown: null, Untold: null }, "a history that waits is a failed or an empty one");
        history.Moves.Seen(1, 1); for (int i = 1; i <= 3; i++) { history.Step(host, false); Equal(host.Reads, i, "pages of one frame"); }
        Check(history.Moves.Stands, "the list is not read to the solver's place"); for (int i = 0; i < 100; i++) history.Step(host, false); Equal(host.Reads, 3, "a list that stands is read again");
        // A turn may start with the receipt's frame: the rows that stand are not drawn anew for it, only for what it takes away.
        int drawn = 0; history.Changed += () => drawn++; history.Take(K2HistReceipt("history first")); Equal(drawn, 0, "a receipt draws the rows that stand");
        history.Step(host, false); Equal(drawn, 0, "a page that is not the whole of what the solver looks at is drawn"); history.Step(host, false); history.Step(host, false); Equal((drawn, history.Moves.Stands), (1, true), "the list that was read again");
        history.Press("session.redo", "history:3", host); drawn = 0; history.Take(K2HistReceipt("history first")); Equal((drawn, history.Refused), (1, null), "a refusal that is over");
        string adapter = Repo("renderer/shell/project/ShellAdapters.History.cs");
        Check(adapter.Contains("_history.Step(this, _panel?.IsVisibleInTree() != true || D02.ShellTurn.Runs || D02.ShellMotion.Posted + D02.ShellMotion.Keys.Count > 0);", StringComparison.Ordinal), "a page is read under a turn, a key or a dock that is out of sight");
        Equal(Regex.Matches(adapter, @"_history\.(Step|Press)\(").Count, 2, "another place reads the host");
    }

    private static void K2HistAConfirmationIsASecondPress()
    {
        var registry = LabRegistry(); SessionFeed feed = new(registry); feed.Take(new K2P1Session().Open()); var host = new K2P1Host(); var gate = new SessionGate(registry, feed, host);
        const string args = "{\"confirm\":true}"; UserEvent press = UserEvent.Click("history");
        Equal(gate.Send("session.rollback", args, press).Why, SessionGate.NotConfirmed); Equal(gate.Send("session.rollback", args, null).Why, SessionGate.SolverOnly); Equal(host.Sent.Length, 0, "a confirmation of nobody");
        gate.Send("session.rollback", args, press with { Confirms = true }); Sequence(host.Sent, new[] { "session.rollback" });
        (SolveHistory history, K2HistHost read) = K2HistOpen(SolveHistory.PageSize, K2HistLived);
        K2HistNotSent(history.Press("session.undo", "history:55", read), null, "an undo that lets an orbit go"); Equal(history.Asked!.Text, "Undo entry 55? It lets go of protected orbits."); history.Step(read, false);
        Check(history.Press("session.undo", history.Asked.Argument, read) is { Row: "session.undo", Confirms: true } sent && (bool)JsonNode.Parse(sent.Args!)!["confirm"]!, "the agreement is not sent");
        history.Press("session.undo", "history:55", read); history.Stay(); Check(history.Asked == null, "Stay leaves the question");
        Check(Repo("renderer/shell/project/ShellAdapters.History.cs").Contains("asked is null ? null : asked with { Confirms = press.Confirms }", StringComparison.Ordinal), "the shell confirms by itself");
    }

    private static void K2HistAWordIsCopiedOrPreviewed()
    {
        (SolveHistory history, K2HistHost host) = K2HistOpen(4, K2HistTold);
        int[] turns = K2HistValue("action copy")["recipe"]!.AsArray().SelectMany(step => step!["moves"]!.AsArray()).Select(turn => (int)turn!).ToArray();
        string text = history.Press("history.copy", "history:8", host).Copy!; Equal(text, "word[" + string.Join(", ", turns.Select(turn => (turn > 0 ? "+" : "") + turn)) + "]"); Equal(turns.Length, 6);
        SolvePress preview = history.Press("operation.preview", "history:8", host); Equal((preview.Row, preview.Confirms), ("operation.preview", false)); Check(JsonNode.DeepEquals(JsonNode.Parse(preview.Args!), K2HistValue("action preview")["args"]), "another draft");
        Check(history.Why("history.copy", "history:7") is { } no && !no.Contains("KN", StringComparison.Ordinal), "a saved macro has a word to copy");
        Equal(history.Sent(preview, new SentCall(SentState.NotSent, Why: "gone")), "gone"); Equal(history.Refused!.Value.Why, "gone"); Equal(history.Sent(preview, new SentCall(SentState.Running, 3)), null);
        Equal(history.Sent(preview, new SentCall(SentState.Ended)), SessionFeed.OutcomeUnknown, "a call that nobody knows the end of");
    }

    // The layout's steps beside the moves: an undo of one is a row of the layout, whatever its number is among the moves.
    private static void K2HistTheLayoutIsAListOfItsOwn()
    {
        (SolveHistory history, K2HistHost host) = K2HistOpen(SolveHistory.PageSize, K2HistLived); Equal(history.Layout.Shown, null, "a list that nobody looks at is read");
        history.Show(true); history.Step(host, false); Sequence(K2HistRows(history.Layout), new long[] { 63, 62 }, "the layout's steps"); Check(K2HistRows(history.Moves).All(entry => entry < 62), "a layout step among the moves");
        SolvePress press = history.Press("layout.undo", "history:62", host); Equal(press.Row, "layout.undo"); Check(JsonNode.DeepEquals(JsonNode.Parse(press.Args!), K2HistValue("lived layout undo")["args"]), press.Args!);
        Equal(history.Why("session.undo", "history:62"), SolveHistory.NoEntry, "a move row for a layout step"); Equal(history.Why("layout.undo", "history:55"), SolveHistory.NoEntry, "a layout row for a move");
        foreach (SolveEntry entry in history.Layout.Shown!.Entries) Check(entry.Actions.Values.All(action => action.Row is null or "layout.undo" or "layout.redo"), "a layout step offers a move's row");
    }

    // Never 7: every control has its row's reason or its press, and no reason is a code.
    private static void K2HistWhatCannotBeDoneSaysWhy()
    {
        var rows = new Dictionary<string, string> { ["undo"] = "session.undo", ["redo"] = "session.redo", ["rollback"] = "session.rollback", ["partial"] = "session.undo.partial", ["copy"] = "history.copy", ["preview"] = "operation.preview" };
        foreach (string name in new[] { "lived first", "history first", "stopped first", "changed first" })
        {
            (SolveHistory history, K2HistHost host) = K2HistOpen(name == "lived first" ? 50 : 4, name);
            foreach (SolveEntry entry in history.Moves.Shown!.Entries)
                foreach ((string action, string row) in rows)
                {
                    string argument = SolveHistory.Of(entry.Entry); string? why = history.Why(row, argument); Check(SolveHistory.Handles(row, argument), row + " is not the history's");
                    if (entry.Actions[action].Refusal != null) { Check(!string.IsNullOrWhiteSpace(why) && !why.Contains("KN", StringComparison.Ordinal), $"{name}, {argument}, {row}: {why}"); int reads = host.Reads; K2HistNotSent(history.Press(row, argument, host), why, row); Equal((host.Reads, history.Refused?.Why), (reads, why)); }
                    else Check(why == null, $"{name}, {argument}, {row}: {why}");
                }
        }
        foreach (string row in new[] { "session.undo", "session.redo", "operation.preview", "layout.undo", "layout.redo" }) Check(!SolveHistory.Handles(row, null), row + " without an entry is the history's");
        string panel = Repo("tools/looklab/app/Chrome/Ui/SolveHistoryPanel.cs");
        Check(!Regex.IsMatch(panel, @"macro\.save|""save""|""branch""|session\.branch"), "what is not built has a control");
        // A button is made by Press, which has the row's reason, or it is one of the five that are named here.
        Equal(Regex.Matches(panel, @"ChromeWidgets\.Tool\(").Count, 4, "a button that no one gives a reason"); Equal(Regex.Matches(panel, @"SessionWidgets\.Tool\(").Count, 2, "a button beside Press and the row that is measured");
        (SolveHistory start, _) = K2HistOpen(4, "history empty"); Equal(start.Why("session.undo.partial", SolveHistory.Of(start.Moves.Shown!.At)), SessionRows.NothingToUndo, "a step back in a new solve");
    }

    private static void K2HistALineSaysWhatTheEntryWas()
    {
        (SolveHistory history, K2HistHost host) = K2HistOpen(SolveHistory.PageSize, K2HistLived); history.Moves.More(); history.Step(host, false); var registry = LabRegistry();
        string? Label(string row) => registry.Commands.TryGetValue(row, out ChromeCommand? command) ? command.Label : null;
        SolveEntry At(long entry) => history.Moves.Shown!.Entries.Single(one => one.Entry == entry);
        string Line(SolveEntry entry) => SolveHistoryWords.Name(entry, Label) + " | " + SolveHistoryWords.Detail(entry, TimeZoneInfo.Utc);
        const string time = " \u00b7 2026-12-25 11:03";
        Equal(Line(At(46)), "3 turns | 46 \u00b7 typed" + time); Equal(Line(At(50)), "3 turns | 50 \u00b7 macro cycle, version 1" + time); Equal(Line(At(44)), "Turn | 44" + time); Equal(Line(At(51)), "Jumble on | 51" + time);
        Equal(Line(At(52)), "Jumble turn | 52" + time); Equal(Line(At(54)), "Jumble off | 54" + time); Equal(Line(At(3)), Label("session.reset") + " | 3" + time); Equal(Line(At(58)), Label("macro.save") + " | 58 \u00b7 undone" + time);
        Equal(Line(At(46) with { Utc = null }), "3 turns | 46 \u00b7 typed", "a time that no note has"); Equal(Line(At(46) with { Class = "word", Letters = 1, Origin = null, State = "replaced", EndedBy = 60 }), "1 turn | 46 \u00b7 replaced by entry 60" + time);
        Equal(Line(At(46) with { Class = "partial_undo", Letters = 2, Partial = new SolvePlace(8, 4), Origin = null, Utc = null, State = "not_undoable" }), "2 turns back inside entry 8 | 46 \u00b7 cannot be undone"); Equal(Line(At(46) with { Class = "record", Row = "a.row.of.nobody", Origin = null, Utc = null }), "Change | 46");
        // The kinds of origin that this record's solve does not have (rust/c600-command/src/layer/notes.rs).
        SolveOrigin Of(string kind, string? document = null) => new(kind, null, null, document, null, null, null, null);
        Equal(SolveHistoryWords.Origin(Of("script", "corner.6cs")), "script corner.6cs"); Equal(SolveHistoryWords.Origin(Of("script")), "script"); Equal(SolveHistoryWords.Origin(Of("repair")), "repair"); Equal(SolveHistoryWords.Origin(Of("import")), "import");
        Equal(SolveHistoryWords.Origin(Of("part") with { First = 2, Of = 5, From = Of("repair") }), "first 2 of 5 turns, repair");
        // A way of the program's table is never called typed, whatever stands inside it.
        string Way(string from) => SolveHistoryWords.Origin(SolveRequests.Origin(JsonDocument.Parse("{\"kind\":\"way\",\"ways\":[{\"node\":100}]" + from + "}").RootElement))!;
        Equal(Way(""), "way from the table"); Equal(Way(",\"from\":{\"kind\":\"macro\",\"record\":\"macro/cycle\",\"version\":1}"), "way from the table around macro cycle, version 1");
        Equal(Way(",\"from\":{\"kind\":\"typed\"}"), "way from the table around typed"); Equal(Way(",\"from\":null"), "way from the table around other turns");
        Equal(SolveHistoryWords.Origin(Of("part") with { First = 2, Of = 5, From = Of("way") }), "first 2 of 5 turns, way from the table");
        Equal(SolveHistoryWords.Origin(Of("workspace")), null);
        Equal(SolveHistoryWords.Origin(Of("scramble") with { Length = 1_000, Seed = 7 }), "scramble, seed 7");
    }

    // There are never two histories in the program, and the window follows the host after each reading.
    private static void K2HistThereIsOneHistory()
    {
        var feed = new SessionFeed(LabRegistry()); var session = new K2P1Session(); feed.Take(session.Open()); feed.Take(session.Twist(3, 5)); feed.Take(session.Undo()); feed.End(); Check(feed.Moves == null, "the program has a list of its own");
        string chrome = Repo("renderer/shell/project/ShellChrome.cs"), adapters = Repo("renderer/shell/project/ShellAdapters.cs"), adapter = Repo("renderer/shell/project/ShellAdapters.History.cs");
        Check(Regex.IsMatch(chrome, @"new SessionFeed\(registry, SampleOn \? [^;]* : null\);") && chrome.Contains("history ?? ShellAdapters.History.Dock(frame, registry, layouts)", StringComparison.Ordinal), "the program's dock is not the host's history");
        Check(adapters.Contains("All => _all ??= new IShellAdapter[] { History, ", StringComparison.Ordinal), "a row for an entry goes to another package first");
        Check(Regex.IsMatch(adapter, @"library\.SolveRead\(seat\.Host, request, present\);\s*return seat\.Follow\(\) \? request\.Failed\(SessionRows\.OtherSession\) : answer;"), "the window uses an answer before it follows the host");
        Check(Repo("renderer/shell/project/Shell.Results.cs").Contains("Follow = FollowSolve };", StringComparison.Ordinal), "the packages follow by another way");
        Equal((HistoryReadouts.Position(K2HistRecord.Value["lived first"].Moves).Value, HistoryReadouts.Position((HistoryPlace?)null).Value), ("55/58", "0/0"));
    }
}
