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
        (nameof(K2HistAnArrangementByHandIsKeptAndIsNoStep), K2HistAnArrangementByHandIsKeptAndIsNoStep),
        (nameof(K2HistNothingOfAnotherOpeningStays), K2HistNothingOfAnotherOpeningStays),
        (nameof(K2HistAChangeWhileTheSolverScrolls), K2HistAChangeWhileTheSolverScrolls),
        (nameof(K2HistAFailedReadingIsNoEmptyHistory), K2HistAFailedReadingIsNoEmptyHistory),
        (nameof(K2HistAJumpSaysItsStepsFirst), K2HistAJumpSaysItsStepsFirst),
        (nameof(K2HistOnePageAFrameAndNoneInATurn), K2HistOnePageAFrameAndNoneInATurn),
        (nameof(K2HistAConfirmationIsASecondPress), K2HistAConfirmationIsASecondPress),
        (nameof(K2HistAWordIsCopiedOrPreviewed), K2HistAWordIsCopiedOrPreviewed),
        (nameof(K2HistTheLayoutHasNoHistory), K2HistTheLayoutHasNoHistory),
        (nameof(K2HistWhatCannotBeDoneSaysWhy), K2HistWhatCannotBeDoneSaysWhy),
        (nameof(K2HistALineSaysWhatTheEntryWas), K2HistALineSaysWhatTheEntryWas),
        (nameof(K2HistThereIsOneHistory), K2HistThereIsOneHistory),
        (nameof(K2HistAMarkSaysWhereItIsAndHowFar), K2HistAMarkSaysWhereItIsAndHowFar),
        (nameof(K2HistAReturnIsAskedFirst), K2HistAReturnIsAskedFirst),
        (nameof(K2HistAReturnThatCannotBeSaysWhy), K2HistAReturnThatCannotBeSaysWhy),
        (nameof(K2HistATakenNameIsAskedFirst), K2HistATakenNameIsAskedFirst),
        (nameof(K2HistALongReturnIsSaidBeforeItRuns), K2HistALongReturnIsSaidBeforeItRuns),
        (nameof(K2HistMarksAreOfTheStateThatStands), K2HistMarksAreOfTheStateThatStands),
        (nameof(K2HistTheShellSendsWhatTheSolverAgreedTo), K2HistTheShellSendsWhatTheSolverAgreedTo),
        (nameof(K2HistTheRowOfTheHistoryOpensThePanel), K2HistTheRowOfTheHistoryOpensThePanel),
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
        public int Reads, Marks;
        // What happens under a reading: a key that was on its way ends first.
        public Action? Meanwhile;
        // Another answer than the recorded one, by its name.
        public Func<string, string, string> Says = (_, answer) => answer;
        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
        {
            // A record that names no marks is of a solve without one. Their reading is counted apart from the pages'.
            bool marks = typeof(T) == typeof(SolveMark[]);
            if (marks) Marks++; else Reads++;
            if (Fails != null) return request.Failed(Fails);
            if (marks && !Now.Any(name => name.StartsWith("marks", StringComparison.Ordinal))) return (SolveAnswer<T>)(object)new SolveTold<SolveMark[]>(present, Array.Empty<SolveMark>());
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

    // The engine keeps what the solver arranged by hand and says that no history changed; a change of the layout is one step.
    // The window took the first for a failure, warned, and dropped the changes that waited behind it (31 December 2026).
    private static void K2HistAnArrangementByHandIsKeptAndIsNoStep()
    {
        CommandReceipt hand = K2HistReceipt("marks", "work.layout.set"), step = hand with { Changed = HistoryChange.Workspace, Way = HistoryWay.Step, Steps = 1 };
        Equal((hand.KeptLayout(true), step.KeptLayout(false)), (true, true), "a kept layout is taken for a failure");
        Equal((hand.KeptLayout(false), step.KeptLayout(true), (step with { Way = HistoryWay.Undo }).KeptLayout(false)), (false, false, false), "something else is taken for the change that was sent");
        foreach (CommandOutcome other in Enum.GetValues<CommandOutcome>().Where(one => one != CommandOutcome.Committed))
            Equal(((hand with { Outcome = other }).KeptLayout(true), (step with { Outcome = other }).KeptLayout(false)), (false, false), "kept although " + other);
        string session = Repo("renderer/shell/project/OverlaySession.Layout.cs");
        Check(session.Contains("KeptLayout(hand) != true", StringComparison.Ordinal), "the window decides by another rule whether a layout was kept");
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
        // The receipt's place is for the words over a compared state (StepOf) alone.
        Check(Read("app/Chrome/Model/SolveHistory.cs").Split('\n').Where(line => line.Contains(".Cursor", StringComparison.Ordinal)).All(line => line.Contains("(steps, stands) =", StringComparison.Ordinal)), "the window counts the steps of a jump itself");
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
        Check(adapter.Contains("bool seen = Sees(_list), waits = D02.ShellTurn.Runs || D02.ShellMotion.Posted + D02.ShellMotion.Keys.Count > 0;\n        _history.Watch(seen);\n        _history.Step(this, !seen || waits);", StringComparison.Ordinal), "a page is read under a turn, a key or a dock that is out of sight");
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

    // Q2.3 of the owner's picks of 31 December 2026: the history is the puzzle's alone. No row of the layout is its, no reading asks
    // for the layout's steps, and who asks to see them (a bound key, the palette) hears where a layout is kept.
    private static void K2HistTheLayoutHasNoHistory()
    {
        (SolveHistory history, K2HistHost host) = K2HistOpen(SolveHistory.PageSize, K2HistLived);
        foreach (string row in new[] { "layout.undo", "layout.redo", "layout.roll" }) Check(!SolveHistory.Handles(row, "history:62"), row + " is the history's");
        Equal(history.Why("history.show", "layout"), SolveHistory.NoLayout); Equal(history.Why("history.show", "moves"), null); Equal(history.Why("history.show", null), null);
        Check(K2HistRows(history.Moves).All(entry => entry < 62), "a layout step among the moves"); Check(!Repo("tools/looklab/app/Chrome/Ui/SolveHistoryPanel.cs").Contains("layout.", StringComparison.Ordinal), "the panel has a control of the layout");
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
        // A button is made by Press, which has the row's reason, or it is one of those that are named here.
        Equal(Regex.Matches(panel, @"ChromeWidgets\.Tool\(").Count, 4, "a button that no one gives a reason"); Equal(Regex.Matches(panel, @"SessionWidgets\.Tool\(").Count, 5, "a button beside Press, Compare, the two of the row that is measured and the fold of the marks");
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
        Check(Regex.IsMatch(chrome, @"new SessionFeed\(registry, SampleOn \? [^;]* : null\);") && chrome.Contains("history ?? ChromeBody.PaneState(", StringComparison.Ordinal) && Repo("renderer/shell/project/ShellParts.cs").Contains("new(Parts.History, chrome => ShellAdapters.History.List(", StringComparison.Ordinal), "the program's dock is not the host's history");
        Check(adapters.Contains("All => _all ??= new IShellAdapter[] { History, ", StringComparison.Ordinal), "a row for an entry goes to another package first");
        Check(Regex.IsMatch(adapter, @"library\.SolveRead\(seat\.Host, request, present\);\s*return seat\.Follow\(\) \? request\.Failed\(SessionRows\.OtherSession\) : answer;"), "the window uses an answer before it follows the host");
        Check(Repo("renderer/shell/project/Shell.Results.cs").Contains("Follow = FollowSolve };", StringComparison.Ordinal), "the packages follow by another way");
        Equal((HistoryReadouts.Position(K2HistRecord.Value["lived first"].Moves).Value, HistoryReadouts.Position((HistoryPlace?)null).Value), ("55/58", "0/0"));
    }

    // ----- marked places (K2 gap 25) -----

    private const string K2HistMark = "session.checkpoint.save", K2HistReturn = "session.checkpoint.restore";

    // A solve with three marks, the first of which has given its name to the last. `change` writes another answer about them.
    private static (SolveHistory History, K2HistHost Host) K2HistMarked(Action<JsonNode>? change = null)
    {
        var history = new SolveHistory(4); var host = new K2HistHost { Now = new[] { "marks page", "marks" } };
        host.Says = (name, answer) => { if (name != "marks" || change == null) return answer; JsonNode other = JsonNode.Parse(answer)!; change(other["value"]!); return other.ToJsonString(); };
        history.Take(K2HistReceipt("marks page")); history.Step(host, false); history.Step(host, false);
        Equal((host.Reads, host.Marks), (1, 1), "a page and the marks, one a frame");
        return (history, host);
    }

    private static void K2HistFar(JsonNode value, long turns) => value["marks"]![0]!["return"]!["turns"] = turns;

    private static void K2HistAMarkSaysWhereItIsAndHowFar()
    {
        (SolveHistory history, _) = K2HistMarked(value =>
        {
            K2HistFar(value, 622); value["marks"]![0]!["finished"] = 3; value["marks"]![1]!["entry"] = 0; value["marks"]![1]!["finished"] = null; value["marks"]![1]!["utc"] = null;
            value["marks"]![0]!["return"]!["better"] = JsonNode.Parse("[5,33]"); value["marks"]![0]!["return"]!["worse"] = JsonNode.Parse("[0,1,2,7,9,10]");
        });
        Sequence(history.Marks.Select(mark => (mark.Name, mark.Saved, mark.Newest)), new[] { ("first try", 6L, true), ("before Jumble", 4L, true), ("first try", 2L, false) }, "the host's marks, in its order");
        const string time = " \u00b7 2026-12-25 11:03";
        Sequence(history.Marks.Select(mark => SolveHistoryWords.Detail(mark, TimeZoneInfo.Utc)), new[]
        {
            "entry 5 \u00b7 622 turns away \u00b7 3 of 35 orbits finished" + time, "start \u00b7 3 turns away", "entry 1 \u00b7 4 turns away \u00b7 0 of 35 orbits finished" + time + " \u00b7 older place of this name",
        }, "where a mark is, and how far");
        Equal((history.Marks[0].Better, history.Marks[0].Worse, history.Marks[1].Better), ("5, 33", "0 to 2, 7, 9, 10", "0 to 34"), "a long row of orbits by its ends");
        SolveEntry entry = K2HistOpen(SolveHistory.PageSize, K2HistLived).History.Moves.Shown!.Entries[0];
        Equal(SolveHistoryWords.Name(entry with { Class = "return", Letters = 622, Partial = null }, _ => "Restore checkpoint"), "Return to a marked place, 622 turns");
    }

    // Never: a return is sent that the solver did not agree to, with the words before their eyes; or twice for one agreement.
    private static void K2HistAReturnIsAskedFirst()
    {
        (SolveHistory history, K2HistHost host) = K2HistMarked(); string mark = SolveHistory.Of(6);
        Equal(history.Why(K2HistReturn, mark), null); K2HistNotSent(history.Press(K2HistReturn, mark, host), null, "a return that nobody was asked about");
        HistoryQuestion asked = history.Asked ?? throw new Exception("no question");
        Equal(asked.Text, "Return to \u201cfirst try\u201d: 1 turn. More pieces home in orbits 0 to 34. Roles, filters, layout and locks stay as they are now. One undo takes it back.");
        Equal((asked.Row, asked.Yes), (K2HistReturn, "Return"));
        Equal((asked with { Mark = asked.Mark! with { Better = "", Worse = "7" } }).Text, "Return to \u201cfirst try\u201d: 1 turn. Fewer pieces home in orbit 7. Roles, filters, layout and locks stay as they are now. One undo takes it back.");
        Equal((asked with { Mark = asked.Mark! with { Better = "5, 33", Worse = "0 to 2" } }).Text.Split(". ")[2], "Fewer pieces home in orbits 0 to 2");
        K2HistNotSent(history.Press(K2HistReturn, asked.Argument, host), SolveHistory.NotAsked, "a return whose question no frame has shown");
        history.Press(K2HistReturn, mark, host); history.Step(host, false); K2HistNotSent(history.Press(K2HistReturn, mark, host), null, "a second press on the first control");
        history.Step(host, false); K2HistNotSent(history.Press(K2HistReturn, mark + ":2", host), SolveHistory.NotAsked, "a return with another number of turns");
        history.Press(K2HistReturn, SolveHistory.Of(4), host); history.Step(host, false); K2HistNotSent(history.Press(K2HistReturn, asked.Argument, host), SolveHistory.NotAsked, "the answer to the question about another mark");
        history.Press(K2HistReturn, mark, host); history.Step(host, false); SolvePress press = history.Press(K2HistReturn, asked.Argument, host);
        Check(press is { Row: K2HistReturn, Confirms: true, Why: null } && JsonNode.DeepEquals(JsonNode.Parse(press.Args!), JsonNode.Parse("{\"checkpoint\":{\"record\":\"checkpoint/first try\",\"version\":2},\"confirm\":true}")), "the return is not to the mark: " + press.Args);
        K2HistNotSent(history.Press(K2HistReturn, asked.Argument, host), SolveHistory.NotAsked, "one agreement for two returns");
        // Another step of the solve takes the question with it.
        history.Press(K2HistReturn, mark, host); history.Step(host, false); history.Take(K2HistReceipt("marks page")); Equal(history.Asked, null, "a question about the state before");
        // The older place of the name has a return of its own; the list of the entries may be scrolled meanwhile.
        (history, host) = K2HistMarked(); history.Press(K2HistReturn, SolveHistory.Of(2), host); history.Step(host, false); history.Step(host, false); press = history.Press(K2HistReturn, history.Asked!.Argument, host);
        Equal((long)JsonNode.Parse(press.Args!)!["checkpoint"]!["version"]!, 1L, "the version of the older place");
        // The line that the Console wrote names the place too.
        Equal(history.Why(K2HistReturn, "{\"record\":\"checkpoint/before Jumble\",\"version\":1}"), null);
    }

    // Never: no way back, and the solver is not told why.
    private static void K2HistAReturnThatCannotBeSaysWhy()
    {
        JsonNode locked = K2HistValue("marks locked");
        (SolveHistory history, K2HistHost host) = K2HistMarked(value => value["marks"] = locked["marks"]!.DeepClone());
        const string why = "The return would change locked orbits: 4."; Check(history.Marks.Count == 3 && history.Marks.All(mark => mark.Why == why), "a mark without its reason");
        Equal((history.Why(K2HistReturn, SolveHistory.Of(6)), SolveHistoryWords.Detail(history.Marks[1], TimeZoneInfo.Utc)), (why, "entry 3 \u00b7 0 of 35 orbits finished \u00b7 2026-12-25 11:03"), "a place that no return leads to is so many turns away");
        K2HistNotSent(history.Press(K2HistReturn, SolveHistory.Of(6), host), why, "a return over a lock"); Equal((history.Asked, history.Refused!.Value.Why), ((HistoryQuestion?)null, why));
        foreach (string? none in new[] { null, "history:5", "first try" }) K2HistNotSent(history.Press(K2HistReturn, none, host), SolveHistory.NeedsMark, "a return to " + none);
        var closed = new SolveHistory(); Equal((closed.Why(K2HistReturn, SolveHistory.Of(6)), closed.Why(K2HistMark, null)), (SessionRows.NoSession, SessionRows.NoSession));
        string panel = Repo("tools/looklab/app/Chrome/Ui/SolveHistoryPanel.cs");
        Check(panel.Contains("if (mark.Why is { } why) above.AddChild(Line(why, ", StringComparison.Ordinal), "the reason stands only in a tooltip");
    }

    // Never: a name goes to another place without the solver's word.
    private static void K2HistATakenNameIsAskedFirst()
    {
        (SolveHistory history, K2HistHost host) = K2HistMarked(); JsonNode revision = JsonNode.Parse(K2HistRecord.Value["marks page"].Present.Revision())!;
        SolvePress press = history.Press(K2HistMark, "a \"new\" place", host); JsonNode args = JsonNode.Parse(press.Args!)!;
        Check(press is { Row: K2HistMark, Confirms: false } && args["confirm"] == null && (string)args["name"]! == "a \"new\" place" && JsonNode.DeepEquals(args["revision"], revision), "a new name: " + press.Args);
        history.Name(); Equal(history.Naming, true);
        K2HistNotSent(history.Press(K2HistMark, "first try", host), null, "a taken name"); HistoryQuestion asked = history.Asked!;
        Equal((asked.Text, asked.Yes, asked.Row), ("\u201cfirst try\u201d is the place at entry 5. Give the name to this place? The older place stays.", "Mark this place", K2HistMark));
        K2HistNotSent(history.Press(K2HistMark, asked.Argument, host), SolveHistory.NotAsked, "a name whose question no frame has shown");
        history.Press(K2HistMark, "first try", host); history.Step(host, false); K2HistNotSent(history.Press(K2HistMark, "first try", host), null, "the Enter key once more on the same name");
        // No: the name can be changed. No once more: nothing is marked.
        history.Stay(); Equal((history.Asked, history.Naming), ((HistoryQuestion?)null, true)); history.Stay(); Equal(history.Naming, false);
        history.Name(); history.Press(K2HistMark, "first try", host); history.Step(host, false); press = history.Press(K2HistMark, history.Asked!.Argument, host); args = JsonNode.Parse(press.Args!)!;
        Equal((press.Row, press.Confirms, (bool)args["confirm"]!, (string)args["name"]!, history.Naming), (K2HistMark, true, true, "first try", true), "the solver's word for the name");
        // The host refuses a name that was taken before the list could be read; its words stay beside the name.
        history.Name(); history.Sent(history.Press(K2HistMark, "x", host), new SentCall(SentState.NotSent, Why: "no")); Equal((history.Refused!.Value.Why, history.Naming), ("no", true), "a refused name is to be written once more");
        history.Take(K2HistReceipt("marks page")); Equal(history.Naming, true, "a turn takes the name that is being written"); history.Take(K2HistReceipt("marks page", K2HistMark) with { Outcome = CommandOutcome.Refused }); Equal(history.Naming, true, "a refused name takes its field with it"); history.Take(K2HistReceipt("marks page", K2HistMark)); Equal(history.Naming, false, "the place is marked and the field stays");
    }

    // Never: a return runs for seconds and the solver was not told; or it sends a long return for a solve that has gone on.
    private static void K2HistALongReturnIsSaidBeforeItRuns()
    {
        SolvePress? Agreed(long turns, out SolveHistory history, out K2HistHost host)
        {
            (history, host) = K2HistMarked(value => K2HistFar(value, turns)); history.Press(K2HistReturn, SolveHistory.Of(6), host); history.Step(host, false);
            Equal(history.Asked!.Text.EndsWith(" That takes a while.", StringComparison.Ordinal), turns >= SolveHistory.LongWay, "the solver agrees to a long wait unknowingly");
            return history.Press(K2HistReturn, history.Asked!.Argument, host);
        }
        int asked = 0; string? Free() { asked++; return null; }
        Check(Agreed(SolveHistory.LongWay - 1, out SolveHistory history, out K2HistHost host) is { Row: K2HistReturn } && history.Going == null && history.Go(Free) == null, "a short return waits");
        K2HistNotSent(Agreed(3_000_000, out history, out host)!, null, "a long return before its words"); int told = 0; history.Changed += () => told++;
        Equal((history.Going, history.Asked), ("Returning to \u201cfirst try\u201d: 3000000 turns. That takes a while.", (HistoryQuestion?)null));
        for (int frame = 0; frame < SolveHistory.ShownFrames; frame++) { Equal(history.Go(Free), null, "frame " + frame); history.Step(host, false); Check(history.Going != null, "the words went before the return"); }
        Check(history.Go(Free) is { Row: K2HistReturn, Confirms: true } sent && (int)JsonNode.Parse(sent.Args!)!["checkpoint"]!["version"]! == 2, "the return was not sent"); Equal((asked, history.Going, history.Go(Free)), (1, (string?)null, (SolvePress?)null), "it was sent twice");
        Check(SolveHistory.ShownFrames >= 3, "a rebuilt panel takes two frames to stand");
        // The solve goes on while the words come to the screen, or a key that was on its way ends as the return is sent.
        Agreed(3_000_000, out history, out host); history.Take(K2HistReceipt("marks page")); Equal((history.Going, history.Refused?.Why), ((string?)null, SessionGate.Changed)); for (int i = 0; i < 9; i++) Equal(history.Go(Free), null, "a return for the state before");
        Agreed(3_000_000, out SolveHistory late, out host); for (int i = 0; i < SolveHistory.ShownFrames; i++) late.Go(Free); Equal(late.Go(() => { late.Take(K2HistReceipt("marks page")); return null; }), null, "a key came first"); Equal(late.Refused?.Why, SessionGate.Changed);
        Agreed(3_000_000, out history, out host); for (int i = 0; i < SolveHistory.ShownFrames; i++) history.Go(Free); Check(history.Go(() => "busy") is { Row: null, Why: "busy" }, "a return while a key cannot be ended"); Equal((history.Refused?.Why, history.Going), ("busy", (string?)null));
        // Another press, or another solve, comes instead of it.
        Agreed(3_000_000, out history, out host); history.Press(K2HistReturn, SolveHistory.Of(4), host); Equal(history.Going, null, "two returns at once");
        Agreed(3_000_000, out history, out host); history.Close(); Equal((history.Going, history.Go(Free)), ((string?)null, (SolvePress?)null), "a return into another solve");
    }

    // Never: a mark of another solve or a way that was counted before the last step is pressed; or a list that did not come looks like no marks.
    private static void K2HistMarksAreOfTheStateThatStands()
    {
        (SolveHistory history, K2HistHost host) = K2HistMarked(); history.Take(K2HistReceipt("marks page"));
        K2HistNotSent(history.Press(K2HistReturn, SolveHistory.Of(6), host), SolveHistory.Again, "a way from the state before"); history.Step(host, true); Equal(host.Marks, 1, "a reading while a turn moves");
        history.Step(host, false); history.Step(host, false); Equal((host.Marks, history.Why(K2HistReturn, SolveHistory.Of(6))), (2, (string?)null));
        // A key opened the next state under the reading: what it says is of the one before.
        history.Take(K2HistReceipt("marks page")); history.Step(host, false); SolveHistory open = history; host.Meanwhile = () => { host.Meanwhile = null; open.Take(K2HistReceipt("marks page")); }; history.Step(host, false);
        Equal(history.Why(K2HistReturn, SolveHistory.Of(6)), SolveHistory.Again, "a reading of the state before");
        history.Name(); history.Take(K2HistReceipt("opened first")); Equal((history.Marks.Count, history.Naming), (0, false), "marks of another solve");
        // Also under the first reading of a solve, when the window knows of no mark yet: the next step reads them once more.
        var first = new SolveHistory(4); host = new K2HistHost { Now = new[] { "marks page", "marks" } }; CommandReceipt here = K2HistReceipt("marks page");
        first.Take(here); first.Step(host, false); host.Meanwhile = () => { host.Meanwhile = null; first.Take(here with { Moment = here.Moment! with { State = here.Moment.State + 1 } }); }; first.Step(host, false);
        first.Take(here); first.Step(host, false); first.Step(host, false); Equal((host.Marks, first.Marks.Count > 0), (2, true), "marks that a key interrupted are not read again");
        string panel = Repo("tools/looklab/app/Chrome/Ui/SolveHistoryPanel.cs"); Check(panel.Contains("the newest", StringComparison.Ordinal) && panel.Contains("SolveRequests.PageLimit", StringComparison.Ordinal), "a list that was cut looks whole");
        Check(panel.Contains("HFlowContainer head", StringComparison.Ordinal), "a narrow side dock cuts the press for redo off");
        Check(SessionGate.Takes(K2HistReturn) && SessionGate.Takes(SolveHistory.RollRow), "a return leaves a typed text behind unasked");
        // A solve without a mark is asked for them once, and again when one is made.
        // A key opened another solve under the reading: the marks of the one that was left are not shown in it.
        (SolveHistory left, K2HistHost behind) = K2HistMarked(); left.Take(K2HistReceipt("marks page")); left.Step(behind, false); behind.Meanwhile = () => { behind.Meanwhile = null; left.Take(K2HistReceipt("opened first")); }; left.Step(behind, false);
        Equal((behind.Marks, left.Marks.Count, left.Why(K2HistReturn, SolveHistory.Of(6))), (2, 0, SolveHistory.Again), "marks of the solve that was left");
        host.Now = K2HistTold; history.Take(K2HistReceipt("history first")); history.Step(host, false); history.Step(host, false); int read = host.Marks; history.Take(K2HistReceipt("history first")); history.Step(host, false); history.Step(host, false); Equal(host.Marks, read, "each turn reads the marks of a solve that has none");
        history.Take(K2HistReceipt("history first", K2HistMark)); history.Step(host, false); history.Step(host, false); Equal(host.Marks, read + 1, "a new mark is not read");
        (history, host) = K2HistMarked(); host.Fails = null; host.Says = (name, answer) => name == "marks" ? "{}" : answer; history.Take(K2HistReceipt("marks page")); history.Step(host, false); history.Step(host, false);
        Check(!string.IsNullOrWhiteSpace(history.Unmarked) && history.Why(K2HistReturn, SolveHistory.Of(6)) == history.Unmarked, "a list that did not come: " + history.Unmarked);
        host.Says = (_, answer) => answer; history.ReadAgain(); history.Step(host, false); history.Step(host, false); Equal((history.Unmarked, history.Marks.Count), ((string?)null, 3), "Read again reads the marks again");
    }

    // Fault F4 of run 1: the row that inspects the history was refused with "open the History panel", also while that panel was open.
    private static void K2HistTheRowOfTheHistoryOpensThePanel()
    {
        const string row = "session.history"; (SolveHistory history, _) = K2HistOpen(4, K2HistTold);
        Check(SolveHistory.Handles(row, null) && !Instead.Rows.Contains(row), "nothing answers the row"); Equal((history.Why(row, null), new SolveHistory().Why(row, null)), ((string?)null, (string?)null), "it is refused");
        string adapter = Repo("renderer/shell/project/ShellAdapters.History.cs");
        K2P4InOrder(adapter[adapter.IndexOf("public void Execute(", StringComparison.Ordinal)..], "the row", "if (command == SolveHistory.OpenRow)", "Open(seat);", "seat.Prepare()");
        K2P4InOrder(adapter[adapter.IndexOf("private void Open(AdapterSeat seat)", StringComparison.Ordinal)..], "the list", "if (Sees(_list)) { _list!.Keys.GrabFocus(); return; }", "ShellAdapters.Reveal(seat, SolveHistory.OpenRow, () => _list, OpenList, () =>", "OpenList(ChromeFrame frame) => frame.ShowPart(Parts.History);");
    }

    private static void K2HistTheShellSendsWhatTheSolverAgreedTo()
    {
        string adapter = Repo("renderer/shell/project/ShellAdapters.History.cs"), panel = Repo("tools/looklab/app/Chrome/Ui/SolveHistoryPanel.cs");
        Check(SolveHistory.Handles(K2HistReturn, null) && SolveHistory.Handles(K2HistMark, null) && SolveHistory.Handles(K2HistMark, "x"), "a row of the marks without its owner");
        Equal(Regex.Matches(adapter, @"_history\.Go\(seat\.Prepare\)").Count, 1, "the return that waits is sent at one place"); // Once for the presses of the panel, and once for those of the solve's tree (P3), by the same gate.
        Equal(Regex.Matches(adapter, @"seat\.Send\(").Count, 2, "a third way to the session");
        // Its words are on the screen before the call: the panel shows them where the question stood.
        Check(panel.Contains("if (history.Going is { } going) said.AddChild(Line(going, \"AccentLabel\"));", StringComparison.Ordinal), "the words of a long return have no place");
        Check(!Regex.IsMatch(panel, "[Rr]emove|[Dd]elete"), "a row removes a mark");
        // A dock that was out of sight is drawn after the frame gave the focus: the field takes the keys as it appears.
        Check(Regex.IsMatch(panel, @"if \(naming && !PlaceName\.Visible\) PlaceName\.CallDeferred\(Control\.MethodName\.GrabFocus\);\s*PlaceName\.Visible = naming;"), "the field for the name does not take the keys");
    }
}
