using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;

// K2 gap package 11w: the window of a solve's record. Each case that the brief says must never happen has its test here. The first
// one reads the host's own answer (solve-readings.json, case record); the others have a host of their own, whose receipts are those
// of K2EvHost.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2RecordTests() => new (string, Action)[]
    {
        (nameof(K2RecordTheHostsOwnAnswer), K2RecordTheHostsOwnAnswer),
        (nameof(K2RecordOnlyAWholeSolveIsSolved), K2RecordOnlyAWholeSolveIsSolved),
        (nameof(K2RecordIsShownOnceInASolve), K2RecordIsShownOnceInASolve),
        (nameof(K2RecordWindowTakesNothingFromThePuzzle), K2RecordWindowTakesNothingFromThePuzzle),
        (nameof(K2RecordATurnInTheWaitOpensNothing), K2RecordATurnInTheWaitOpensNothing),
        (nameof(K2RecordWhatIsNotKnownSaysSo), K2RecordWhatIsNotKnownSaysSo),
        (nameof(K2RecordNoWordsAreLost), K2RecordNoWordsAreLost),
        (nameof(K2RecordWordsAreAskedAboutAtTheClose), K2RecordWordsAreAskedAboutAtTheClose),
        (nameof(K2RecordStaysWithItsSolve), K2RecordStaysWithItsSolve),
        (nameof(K2RecordWordsAreNoStep), K2RecordWordsAreNoStep),
        (nameof(K2RecordOnlyTheSolverWrites), K2RecordOnlyTheSolverWrites),
        (nameof(K2RecordWordsLeaveByTheSwitchOnly), K2RecordWordsLeaveByTheSwitchOnly),
        (nameof(K2RecordTheMomentsTimes), K2RecordTheMomentsTimes),
        (nameof(K2RecordIsReadWhenItMust), K2RecordIsReadWhenItMust),
        (nameof(K2RecordStandsInTheWindow), K2RecordStandsInTheWindow),
        (nameof(K2RecordSavedLineSaysWhatWasSaved), K2RecordSavedLineSaysWhatWasSaved),
        (nameof(K2RecordSaysWhereItIsFinished), K2RecordSaysWhereItIsFinished),
    };

    private const string K2RecShell = "renderer/shell/project/", K2RecSentence = "A true milestone in human capabilities, congratulations";

    private sealed class K2RecHost : IRecordHost
    {
        public readonly K2EvHost Solve = new();
        public readonly RecordModel Model;
        public readonly List<(string Row, string Args, string Expect)> Sent = new();
        public readonly List<string> Said = new(), Read_ = new();
        public readonly List<(RecordFile File, string Destination)> Asked = new();
        public readonly Dictionary<string, object?> Value = new();
        public long Number, Seen;
        public string? Refuses; public bool There, Fails, Unknown; public ulong? Job;
        public Unsent Unsent { get; } = new();
        public SolveMoment? At;

        public K2RecHost(string session = "s1", long order = 30, TimeZoneInfo? zone = null)
        {
            Model = new RecordModel(this, zone ?? TimeZoneInfo.Utc); Solve.Open(session, order);
            Lay(true, "mixed", new[] { K2RecStep(20, "2026-12-20T09:00:00Z", 7, 12), K2RecStep(30, "2026-12-24T23:30:00Z", 3) }); Step();
        }

        public void Lay(bool? complete, string? start, object[]? finished, bool practice = false, object? words = null, object[]? elsewhere = null) => (Value["complete"], Value["start"], Value["finished"], Value["practice"], Value["words"], Value["elsewhere"]) =
            (complete, start, finished, practice, words, elsewhere ?? Array.Empty<object>());

        public void Take()
        {
            foreach (CommandReceipt receipt in CommandReceipt.Read(Solve.Since((ulong)Seen))) { Seen = receipt.Sequence; At = receipt.Moment; Last = receipt; Model.Take(receipt); }
        }
        public CommandReceipt? Last;
        public void Step(bool seen = true, bool waits = false) { Take(); for (int n = 0; n < 3; n++) Model.Step(seen, waits); }

        public SolveAnswer<T> Read<T>(SolveRequest<T> request, SolveMoment present) where T : class
        {
            Read_.Add(request.Json); if (Fails) return request.Failed("the host is busy");
            object? none = null; bool record = request.Json.Contains("solve.record", StringComparison.Ordinal);
            object? Of(string name, object? else_) => Value.TryGetValue(name, out object? is_) ? is_ : else_;
            object value = record ? new
            {
                solve = Number, puzzle = Of("puzzle", "jumble-off"), start = Value["start"], practice = Value["practice"], first = none, last = Of("last", none), complete = Value["complete"], entry = 30, finished = Value["finished"], unfinished = none,
                words = Value["words"], elsewhere = Value["elsewhere"], file = Of("file", "600-cell-solve-2026-12-24.json"), days = Of("days", 3), turns = Of("turns", 1234), commits = 9, finished_on = Of("finished_on", none), tried = Of("tried", 0), macros = Of("macros", new object[] { new { name = "a", times = 5 }, new { name = "b", times = 2 }, new { name = "c", times = 2 }, new { name = "d", times = 1 } }),
            } : new { facts = none, solve = new { entry = Number, start = "mixed", practice = false }, moments = Array.Empty<object>(), pieces = Array.Empty<int>(), next = none };
            return request.Read(JsonSerializer.Serialize(new
            {
                version = 1, read = record ? "solve.record" : "solve.completion", request = JsonNode.Parse(request.Json), opening = At!.Opening, reading = new { order = 1 }, refused = none, value,
                revision = new { session = At.Session, epoch = At.Epoch, identity = At.Identity, mode = At.Mode, head = At.Head, state = At.State, workspace = At.Workspace, protection = At.Protection, digest = At.Digest },
            }), present);
        }

        public SentCall Send(string row, string args, string expect)
        {
            Sent.Add((row, args, expect));
            if (Refuses != null) return new SentCall(SentState.NotSent, Why: Refuses) { Busy = Refuses.StartsWith(ServiceAnswers.Busy, StringComparison.Ordinal) };
            if (Unknown) return new SentCall(SentState.Ended);
            if (row == SolveRecord.Export) return There ? new SentCall(SentState.NotSent, Why: "that file is there already") : new SentCall(SentState.Running, Job ?? 4);
            JsonNode all = JsonNode.Parse(args)!; string text = (string)all["text"]!; object? words = text.Length == 0 ? null : new { text, version = 2, earlier = (object?)null };
            if (all["record"]!["entry"] is null) Value["words"] = words;
            else Value["finished"] = JsonNode.Parse(JsonSerializer.Serialize(Value["finished"]))!.AsArray().Select(step => { if ((long)step!["entry"]! == (long)all["record"]!["entry"]!) step["words"] = JsonNode.Parse(JsonSerializer.Serialize(words)); return (object)step.DeepClone(); }).ToArray();
            Solve.Did(row); Take(); return new SentCall(SentState.Ended) { Receipt = Last };
        }
        public bool IsThere(SentCall sent) => There;
        public void Say(string words, bool warns) => Said.Add((warns ? "! " : "") + words);
        public void Ask(RecordFile file, string destination) => Asked.Add((file, destination));
        // The digest that the host has now, as an event of the present state.
        public SolveEvent Event(SolveKind kind, long left = 0, string? id = null) => new(id ?? $"{At!.Session}:{Solve.Order}:{kind}", kind, At, Solve.Order, Solve.Revision) { Left = left };
        public RecordPlace Whole => new(Number, null);
        public RecordPlace Of(long entry) => new(Number, entry);
    }

    private static object K2RecStep(long entry, string? utc, params int[] orbits) => new { entry, utc, orbits = orbits.Select(orbit => new { orbit, pieces = 7200 }).ToArray(), words = (object?)null };
    private static object K2RecWords(string text) => new { text, version = 1, earlier = (object?)null };
    private static RecordWindow K2RecWindow() => new(1.5, 0);
    private static SolveRecord K2RecRecord(bool? complete, string? start, bool practice = false, bool jumble = false) => new(0, jumble, start, practice, complete, new[] { new RecordStep(9, null, new[] { (7, 7200L) }, null) }, Array.Empty<RecordStep>(), null, "600-cell-solve.json", null, null, null);

    private static void K2RecordTheHostsOwnAnswer()
    {
        JsonNode one = JsonNode.Parse(Repo("renderer/bridge/host/tests/data/solve-readings.json"))!["cases"]!.AsArray().Single(one => (string)one!["name"]! == "record")!;
        string answer = one["answer"]!.ToJsonString(); SolveMoment at = SolveMoment.Of((string)one["answer"]!["opening"]!, one["revision"]!.ToJsonString())!;
        SolveRequest<SolveRecord> request = SolveRecord.Request(0); Check(JsonNode.DeepEquals(JsonNode.Parse(request.Json), one["request"]), "another request than the host's example: " + request.Json);
        if (request.Read(answer, at) is not SolveTold<SolveRecord> { Value: var record }) throw new Exception("the host's own record does not read: " + request.Read(answer, at));
        Equal((record.Solve, record.Start, record.Practice, record.Complete, record.Jumble, record.Days, record.Turns, record.File), (0L, "home", false, true, false, 1L, 4L, "600-cell-solve-2026-12-25.json"));
        RecordStep step = record.Finished!.Single(); Equal((step.Entry, step.Orbits.Count, step.Orbits[6], step.Words), (5L, OrbitAtlas.Count, (6, 720L), "All of it."));
        Equal(RecordText.Name(record, null, TimeZoneInfo.Utc), record.File, "the name for the last step's day");
        Equal((record.Words, record.Elsewhere.Count), ("Two turns there,\ntwo back.", 0)); Sequence(record.Macros!, new[] { ("back", 1L) });
        // It is home, and it is no solve: it did not start mixed.
        Check(!record.Whole, "a solve from home is a whole one"); Equal(RecordText.Head(record), "Every label is home · this solve did not start mixed");
        Equal(RecordText.Counts(record), "1 day · 4 turns"); Equal(RecordText.Tip(record, step, 6, TimeZoneInfo.Utc), "O06 · 720 pieces · 2026-12-25 11:03\nAll of it.");
    }

    // Never 1, the first half.
    private static void K2RecordOnlyAWholeSolveIsSolved()
    {
        Equal(RecordText.Sentence, K2RecSentence, "the owner's sentence"); string solved = $"Solved · {CorePlaces.Slots.ToString("N0", CultureInfo.InvariantCulture)} labels checked"; Equal(solved, "Solved · 259,800 labels checked");
        foreach ((bool? complete, string? start, bool practice, string head) in new (bool?, string?, bool, string)[]
        {
            (true, "mixed", false, solved), (true, "mixed", true, "Practice copy · " + solved), (true, "home", false, "Every label is home · this solve did not start mixed"), (true, null, false, "Every label is home · how this solve started is not known"),
            (false, "mixed", false, "1 of 35 orbits finished"), (false, "home", true, "Practice copy · 1 of 35 orbits finished"), (null, "mixed", false, "Whether it is solved is not known"),
        })
        {
            SolveRecord record = K2RecRecord(complete, start, practice); Equal(RecordText.Head(record), head); Equal(record.Whole, complete == true && start == "mixed", head);
            Equal(RecordText.Head(record).Contains("Solved", StringComparison.Ordinal), record.Whole, head);
            // By its row the window opens for the whole one alone, and always without the sentence.
            RecordWindow window = K2RecWindow(); window.Ask(); Equal(window.Step(0, false, false, false, true), RecordAct.Nothing, "it opens before the record is read"); Equal(window.Step(1, true, true, record.Whole, true), RecordAct.Nothing, "it opens while a turn runs");
            Equal(window.Step(2, false, true, record.Whole, true), record.Whole ? RecordAct.Open : RecordAct.Refuse, head); Equal((window.InView, window.Sentence), (record.Whole, false), head); Equal(window.Step(3, false, true, true, true), RecordAct.Nothing, "it is asked twice");
        }
        Equal(RecordText.Head(K2RecRecord(false, "mixed", jumble: true)), "Jumble on · 1 of 35 orbits finished"); Equal(RecordText.Head(K2RecRecord(true, "mixed", jumble: true)), "Jumble on · " + solved);
        // A record of a state before says nothing of this one.
        var host = new K2RecHost(); Equal(host.Model.Head, solved); host.Solve.Turn(); host.Take(); Check(!host.Model.Now && host.Model.Head == RecordText.Reading, "a turn after it, and it is solved: " + host.Model.Head);
        host.Fails = true; host.Step(); Equal(host.Model.Head, "the host is busy", "a record that did not read");
        // In a practice copy the line says so too.
        RecordWindow copy = K2RecWindow(); host = new K2RecHost(); Check(copy.Show(host.Event(SolveKind.Solved), true, host.At, true, 0), "nothing is shown"); Equal(copy.Line, "Practice copy · " + solved);
        copy.Show(host.Event(SolveKind.ColoursRestored, 12), true, host.At, true, 0); Equal(copy.Line, "Practice copy · Colours restored · 12 pieces not at home");
        // Why the row opens nothing: a whole puzzle is never called unsolved.
        var asked = new K2RecHost(); asked.Lay(true, "home", Array.Empty<object>()); asked.Solve.Turn(); asked.Step(); Equal(asked.Model.Refusal, asked.Model.Head, "a solve that began at home");
        asked.Lay(false, "mixed", Array.Empty<object>()); asked.Solve.Turn(); asked.Step(); Equal(asked.Model.Refusal, RecordText.NotWhole);
    }

    // Never 1, the second half: the host gives the moment once in a solve, and what a redo, a jump or a restart shows is none.
    private static void K2RecordIsShownOnceInASolve()
    {
        (K2EvHost host, K2EvWindow stream) = K2EvOpen(); RecordWindow window = K2RecWindow(); int opened = 0, shown = 0; SolveMoment? At() => stream.Feed.Last?.Moment; double now = 0;
        stream.Events.Shown += (one, stands) => { if (window.Show(one, stands, At(), false, now)) shown++; };
        void Runs() { for (int n = 0; n < 40; n++) { now += .1; stream.Frame(); window.Follow(At()); if (window.Step(now, false, true, host.Complete, true) == RecordAct.Open) opened++; } }
        host.Turn("complete"); string solved = host.Digest; Runs(); Equal((shown, opened, window.InView, window.Sentence), (1, 1, true, true), "the moment itself"); SolveEvent told = stream.All.Single(one => one.Kind == SolveKind.Solved);
        host.Turn(how: "undo"); host.Complete = false; Runs(); Equal((window.InView, window.Line), (false, null), "an undo leaves it"); host.Turn(how: "redo"); host.Digest = solved; host.Complete = true; Runs(); Equal((shown, opened), (1, 1), "undo and redo");
        // The same event again, for whatever reason, is no new one; and by the row it stands without the sentence.
        Check(!window.Show(told with { Of = At() }, true, At(), false, now), "the same event is shown twice"); window.Ask(); Runs(); Equal((opened, window.InView, window.Sentence), (2, true, false), "opened by its row");
        host.Open("s1", 20); stream.Switch(); stream.Events.Shown += (one, stands) => { if (window.Show(one, stands, At(), false, now)) shown++; }; Runs(); Equal((shown, opened, window.InView), (1, 2, false), "a restart");
        // A solve that starts home, or that a reset made, has no event of the host's, and the window makes none out of a reading.
        host.Turn(row: "session.reset"); stream.Switch(); Runs(); Equal((shown, opened), (1, 2), "a reset");
    }

    // Never 2. The controls are not compiled here, so what they may not do is read from their text.
    private static void K2RecordWindowTakesNothingFromThePuzzle()
    {
        string view = Regex.Replace(Repo("tools/looklab/app/Chrome/Ui/RecordView.cs"), @"//[^\n]*", ""), adapter = Regex.Replace(Repo(K2RecShell + "ShellAdapters.Record.cs"), @"//[^\n]*", ""), input = Repo(K2RecShell + "Shell.Input.cs");
        Check(Regex.IsMatch(view, @"class RecordPanel : PanelContainer\b"), "the window is not a plain panel"); Check(!view.Contains("ChromeOverlay", StringComparison.Ordinal), "it is an overlay, which gets every key first");
        foreach (string word in new[] { "GrabFocus", "SetInputAsHandled", "AcceptEvent", "KeyCapture", "GrabClickFocus" }) Check(!view.Contains(word, StringComparison.Ordinal) && !adapter.Contains(word, StringComparison.Ordinal), "it takes the keyboard: " + word);
        // It hears a key or a press only to end the wait, and hands it on.
        Check(Regex.IsMatch(view, @"public override void _Input\(InputEvent input\)\s*\{\s*if \(input is InputEventKey \{ Pressed: true, Echo: false \} or InputEventMouseButton \{ Pressed: true \}\) Safe\.Raise\(Heard\);\s*\}"), "what it does with a key");
        // A press, the wheel and the pointer over it are its own, so that nothing turns behind it.
        // The frame finds it by what stands on the screen, as everything that lies over a view.
        Check(!input.Contains("ShellAdapters.Record.Covers", StringComparison.Ordinal) && input.Contains("|| ShellAdapters.Record.InView;", StringComparison.Ordinal), "the window's input asks for it by name");
    }

    // Never 3.
    private static void K2RecordATurnInTheWaitOpensNothing()
    {
        var host = new K2RecHost(); RecordWindow window = K2RecWindow(); SolveEvent solved = host.Event(SolveKind.Solved);
        // An event that comes after a later picture, one whose state nobody knows, and one of another state than the present one.
        Check(!window.Show(solved, false, host.At, false, 0) && !window.Show(solved with { Of = null }, true, host.At, false, 0) && !window.Show(solved with { Of = host.At! with { Digest = "another" } }, true, host.At, false, 0) && !window.Show(solved, true, null, false, 0), "a late event is shown");
        Equal((window.Line, window.Wants), (null, false)); Check(!window.Show(host.Event(SolveKind.Committed), true, host.At, false, 0), "a turn is shown as a moment");
        Check(window.Show(solved, true, host.At, false, 0), "the moment"); Equal(window.Step(1, false, true, true, true), RecordAct.Nothing); host.Solve.Turn(); host.Take();
        Equal(window.Follow(host.At), RecordText.Solved(false), "the line stays over a puzzle that is not solved"); for (double at = 1; at < 12; at += .5) Equal(window.Step(at, false, true, true, true), RecordAct.Nothing, "it opens after the turn"); Equal((window.InView, window.Line, window.Wants), (false, null, false));
        // The key of a turn ends the wait; the window waits for that turn, and then there is none.
        host = new K2RecHost(); window = K2RecWindow(); window.Show(host.Event(SolveKind.Solved), true, host.At, false, 0); window.Skip(); for (int n = 0; n < 5; n++) Equal(window.Step(.2, true, true, true, true), RecordAct.Nothing, "it opens while the turn is on its way");
        host.Solve.Turn(); host.Take(); window.Follow(host.At); Equal(window.Step(.3, false, true, true, true), RecordAct.Nothing, "it opens over the turn that ended the wait");
        // It closes with the state that it stands for; a change of the layout is none.
        host = new K2RecHost(); window = K2RecWindow(); window.Follow(host.At); window.Ask(); window.Step(0, false, true, true, true); Check(window.InView, "it does not open"); host.Solve.Did("layout.apply"); host.Take(); window.Follow(host.At); Check(window.InView, "a change of the layout closes it");
        host.Solve.Turn(how: "undo"); host.Take(); window.Follow(host.At); Check(!window.InView, "it stands over a puzzle that is not solved");
        // A reset of a solved puzzle leads to the same labels, and what stands then is another solve.
        host = new K2RecHost(); window = K2RecWindow(); window.Follow(host.At); window.Ask(); window.Step(0, false, true, true, true); window.Follow(host.At! with { Epoch = host.At.Epoch + 1 }); Check(!window.InView, "it stands over the solve after a reset");
        // Asked for by its row in one session, it does not open in the next.
        window.Ask(); host.Solve.Open("s2", 4); host.Take(); window.Follow(host.At); Check(!window.Wants, "it opens over another solve");
    }

    // Never 4.
    private static void K2RecordWhatIsNotKnownSaysSo()
    {
        SolveRecord none = new(0, false, null, false, null, null, Array.Empty<RecordStep>(), null, "600-cell-solve.json", null, null, null);
        Equal((RecordText.Head(none), RecordText.Counts(none), RecordText.Ends(none), RecordText.Macros(none)), ("Whether it is solved is not known", "days not known · turns not known", "Finished orbits: not known", "Macros: not known"));
        SolveRecord empty = none with { Complete = false, Finished = Array.Empty<RecordStep>(), Days = 0, Turns = 1, Macros = Array.Empty<(string, long)>() };
        Equal((RecordText.Head(empty), RecordText.Counts(empty), RecordText.Ends(empty), RecordText.Macros(empty)), ("0 of 35 orbits finished", "0 days · 1 turn", "No orbit finished yet", "No macro used"));
        Equal(RecordText.Head(none with { Complete = false }), "How many orbits are finished is not known");
        // An orbit that was home when the solve began was not finished in it, and is neither the first nor the last.
        var home = new RecordStep(0, "2026-12-20T09:00:00Z", new[] { (4, 7200L) }, null); var later = new RecordStep(8, null, new[] { (7, 7200L), (9, 1L), (11, 7200L) }, null);
        Equal(RecordText.Ends(empty with { Finished = new[] { home } }), "No orbit finished yet"); Equal(RecordText.Ends(empty with { Finished = new[] { home, later } }), "First O07 +2 · last O07 +2");
        Equal(RecordText.Tip(empty, home, 4, TimeZoneInfo.Utc), "O04 · 7,200 pieces · home from the start"); Equal(RecordText.Tip(empty, later, 9, TimeZoneInfo.Utc), "O09 · 1 piece · date not known");
        // The timer has no part in it, and nothing that is missing gets a number.
        foreach (string file in new[] { "tools/looklab/app/Chrome/Model/SolveRecord.cs", "tools/looklab/app/Chrome/Ui/RecordView.cs", K2RecShell + "ShellAdapters.Record.cs" }) { string text = Repo(file); foreach (string word in new[] { "elapsed", "Elapsed", "Timer", "?? 0" }) Check(!text.Contains(word, StringComparison.Ordinal), file + " has " + word); }
        // The host's own answer without them.
        var host = new K2RecHost(); foreach (string name in new[] { "days", "turns", "macros" }) host.Value[name] = null; host.Lay(null, null, null); host.Solve.Did("layout.apply"); host.Step(); Equal((host.Model.Head, RecordText.Counts(host.Model.Shown!)), ("Whether it is solved is not known", "days not known · turns not known"));
    }

    // Never 5.
    private static void K2RecordNoWordsAreLost()
    {
        var host = new K2RecHost(); RecordModel model = host.Model; Equal((model.Place, model.Text, model.Writes), (host.Whole, "", true));
        // Another place, or the end of the field, saves; the words stand there until the next reading has them, and nothing is sent twice.
        model.Type("Mine."); Equal(model.Unsaved.Count, 1); model.Choose(host.Of(20)); Equal((host.Sent.Count, model.Unsaved.Count, model.Text), (1, 0, "")); host.Step(); model.Choose(host.Whole); Equal((model.Text, host.Sent.Count), ("Mine.", 1)); model.Save(); Equal(host.Sent.Count, 1, "words that stand there are sent again");
        // An undo takes the step away while its words are typed: they stay in the field, say why they are not saved, and are saved once it is back.
        model.Choose(host.Of(30)); model.Type("The last one"); object? finished = host.Value["finished"]; host.Solve.Turn(how: "undo"); host.Lay(false, "mixed", new[] { K2RecStep(20, null, 7, 12) }, words: K2RecWords("Mine.")); host.Step();
        Equal((model.Place, model.Text, model.Writes), (host.Of(30), "The last one", true), "the undo takes the words"); model.Save(); Equal(host.Sent.Count, 1, "words are sent for a step that finishes nothing"); Check(model.Why is { Length: > 0 } && model.Unsaved.Count == 1, "nothing says that they are not saved");
        model.Choose(host.Of(20)); Check(model.Loose.Contains(host.Of(30)), "nothing leads back to them"); model.Choose(host.Of(30)); Equal(model.Text, "The last one"); host.Solve.Turn(how: "redo"); host.Value["finished"] = finished; host.Step(); Equal(model.Text, "The last one"); model.Save(); Equal((host.Sent.Count, model.Unsaved.Count), (2, 0)); host.Step(); Equal(model.Text, "The last one");
        // The write is refused, or nobody knows its end.
        model.Type("Again"); host.Refuses = "KN7:busy.lane_full: busy"; model.Save(); Equal((model.Text, model.Unsaved.Count), ("Again", 1)); Check(model.Why!.Contains("busy", StringComparison.Ordinal), "why: " + model.Why); host.Refuses = null; host.Unknown = true; model.Save(); Equal((model.Unsaved.Count, model.Why), (1, SessionFeed.OutcomeUnknown)); host.Unknown = false;
        // Too many are kept and not sent; a character is one of the host's, also where it takes two of the window's.
        int sent = host.Sent.Count; model.Type(string.Concat(Enumerable.Repeat("\U0001F600", RecordModel.Most))); model.Save(); Equal(host.Sent.Count, sent + 1, "2,000 characters are not sent"); model.Type(new string('a', RecordModel.Most + 1)); model.Save(); Equal(host.Sent.Count, sent + 1, "2,001 are sent"); Equal(model.Why, "2,001 characters: at most 2,000 can be kept");
        // Words that are left while a turn runs go once the record is read again, by themselves.
        host.Step(); sent = host.Sent.Count; host.Solve.Turn(); host.Take(); model.Type("Left at a turn"); model.Save(); Equal((host.Sent.Count, model.Unsaved.Count), (sent, 1)); host.Step(waits: true); Equal(host.Sent.Count, sent); host.Step(); Equal((host.Sent.Count, model.Unsaved.Count, model.Text), (sent + 1, 0, "Left at a turn"), "nobody saves them");
        // A reading that fails, a turn and a reading that comes while words are typed leave them.
        model.Type("Typed"); host.Fails = true; host.Solve.Did("layout.apply"); host.Step(); Equal((model.Text, model.Writes), ("Typed", true), "a reading that failed"); host.Fails = false; host.Solve.Turn(); host.Step(); Equal(model.Text, "Typed", "a turn");
        // Words that the host has on a step that finishes nothing now can be read and taken away.
        host = new K2RecHost(); model = host.Model; host.Lay(false, "mixed", new[] { K2RecStep(20, null, 7) }, elsewhere: new object[] { new { entry = 25, utc = (string?)null, words = K2RecWords("Older") } }); host.Solve.Turn(); host.Step();
        Sequence(model.Loose, new[] { host.Of(25) }); model.Choose(host.Of(25)); Equal((model.Text, model.Writes, model.Files), ("Older", true, false)); model.Type(""); model.Save(); Equal(host.Sent.Count, 1); Check(host.Sent[^1].Args.EndsWith("\"text\":\"\"}", StringComparison.Ordinal), host.Sent[^1].Args);
        // A step that is the solve itself has no field and no file.
        host = new K2RecHost { Number = 20 }; host.Solve.Turn(); host.Step(); host.Model.Choose(host.Of(20)); Equal((host.Model.Writes, host.Model.Files), (false, false), "the step that is the solve"); host.Model.Type("x"); host.Model.Save(); Equal((host.Sent.Count, host.Model.Unsaved.Count), (0, 0));
    }

    // Never 5, at the close of the window or of the solve.
    private static void K2RecordWordsAreAskedAboutAtTheClose()
    {
        var host = new K2RecHost(); host.Model.Type("Mine,\nfor good, and more than a line of a question can hold in its whole length"); Sequence(host.Model.Unsaved.Select(one => one.Name), new[] { "Words of the record: \u201cMine, for good, and more than a line of…\u201d" });
        host.Model.Choose(host.Of(20)); Equal(host.Model.Unsaved.Count, 0); host.Refuses = "no"; host.Model.Type("a"); host.Model.Choose(host.Of(30)); host.Model.Type("b"); Sequence(host.Model.Unsaved.Select(one => one.Name), new[] { "Words of the record: \u201ca\u201d", "Words of the record: \u201cb\u201d" });
        Check(Repo(K2RecShell + "ShellAdapters.Services.cs").Contains("Draft.Unentered.Concat(Record.Unsaved).Concat(Filters.Unentered).Select(one => new Loss(one.Name, Of: one.Of)).Concat(Macros.Recording is { } recording", StringComparison.Ordinal), "the close is silent about them");
        string view = Repo("tools/looklab/app/Chrome/Ui/RecordView.cs"); foreach (string saves in new[] { "field.FocusExited += model.Save;", "save.Pressed += model.Save;", "TreeExiting += model.Save;" }) Check(view.Contains(saves, StringComparison.Ordinal), "the field does not save: " + saves);
    }

    // Never 6.
    private static void K2RecordStaysWithItsSolve()
    {
        var host = new K2RecHost(); RecordModel model = host.Model; model.Type("Of the first"); RecordFile? file = model.File(); int sent = host.Sent.Count; Equal(file, new RecordFile(host.At!.Opening, host.Whole, false, "600-cell-solve-2026-12-24.json"));
        // A reset in the same session: another solve, whose field is empty, and the words still say whose they are.
        model.Type("Of the first, more"); host.Solve.Turn(row: "session.reset"); host.Take(); model.Save(); Equal(host.Sent.Count, sent, "words are sent before anybody knows which solve this is");
        host.Number = 31; host.Lay(false, "home", Array.Empty<object>()); host.Step(); Equal((model.Shown!.Solve, model.Text), (31L, "Of the first, more")); model.Save(); Equal(host.Sent.Count, sent, "the words of one solve are sent for the next"); Check(model.Why != null && model.Unsaved.Count == 1, "they are dropped in silence");
        model.Choose(host.Whole); Equal(model.Text, ""); Sequence(model.Loose, new[] { new RecordPlace(0, null) }); model.Type("Of the second"); model.Save(); Equal(host.Sent[^1], (SolveRecord.Note, "{\"record\":{\"solve\":31,\"entry\":null},\"text\":\"Of the second\"}", Expect.Opening(host.At!.Opening)));
        // Another session: its field is empty, and nothing of the one before is sent or listed.
        model.Type("Left behind"); sent = host.Sent.Count; host.Solve.Open("s2", 4); host.Number = 0; host.Lay(false, "mixed", Array.Empty<object>()); host.Take(); model.Save(); host.Step(); Equal((model.Text, model.Unsaved.Count, model.Loose.Count, host.Sent.Count), ("", 0, 0, sent), "words land in the next solve");
        // The file that was chosen for the first one is not written now, whatever its name is.
        model.Write(file!, "folder/x.json"); Equal(host.Sent.Count, sent, "a file of one solve is written from another"); Equal(host.Said[^1], "! nothing was saved: the file was chosen for another solve");
        // The same session opened again keeps what is typed, and sends it for the new opening.
        model.Type("Mine"); host.Solve.Open("s2", 4); host.Step(); Equal(model.Text, "Mine"); model.Save(); Equal(host.Sent[^1].Expect, Expect.Opening(host.At!.Opening));
        model.Close(); Equal((model.Text, model.Shown, model.Present, model.Head), ("", null, null, SessionRows.NoSession), "something stays of a session that closed");
    }

    // Never 7. What the host does with the row is its own test's; the window sends this row and no other.
    private static void K2RecordWordsAreNoStep()
    {
        var host = new K2RecHost(); host.Model.Choose(host.Of(20)); host.Model.Type("Two \"at once\"\nand a line"); host.Model.Save();
        Sequence(host.Sent, new[] { (SolveRecord.Note, "{\"record\":{\"solve\":0,\"entry\":20},\"text\":" + JsonSerializer.Serialize("Two \"at once\"\nand a line") + "}", Expect.Opening(host.At!.Opening)) });
        JsonNode row = JsonNode.Parse(Repo("docs/progress/1.0/command-table.json"))!["commands"]!.AsArray().Single(one => (string)one!["id"]! == SolveRecord.Note)!; Equal(((string)row["undo"]!, (string)row["preview"]!), ("none", "none"));
        // Reading, choosing and closing write nothing.
        host = new K2RecHost(); host.Model.Choose(host.Of(30)); host.Model.Choose(host.Whole); host.Model.Save(); host.Model.WithWords = true; host.Model.Close(); Equal(host.Sent.Count, 0);
        // Words that are typed back to what stands are no change: nothing is sent and nothing is asked about.
        host = new K2RecHost(); string before = host.Model.Text; host.Model.Type(before + "x"); Equal(host.Model.Unsaved.Count, 1); host.Model.Type(before); Equal(host.Model.Unsaved.Count, 0, "words that are as before count as unsaved");
        host.Model.Save(); Equal(host.Sent.Count, 0, "words that are as before are sent");
    }

    // Never 8.
    private static void K2RecordOnlyTheSolverWrites()
    {
        static string Body(string text, string head) => text.Split(head).ElementAtOrDefault(1)?.Split("\n    }\n")[0] ?? throw new Exception("no " + head);
        string adapter = Repo(K2RecShell + "ShellAdapters.Record.cs");
        Check(adapter.Contains("command is SolveRecord.Row or SolveRecord.Note or SolveRecord.Export", StringComparison.Ordinal), "the rows have no owner here"); Check(adapter.Contains("SolveRecord.Note => RecordText.NoteHere, SolveRecord.Export => RecordText.FileHere,", StringComparison.Ordinal), "a typed row, a macro or a key writes");
        Equal((RecordText.NoteHere, RecordText.FileHere), ("write them in the record itself", "press \u201cSave as file\u201d in the record")); string runs = Body(adapter, "public void Execute(string command, string? argument, UserEvent? asked)");
        foreach (string word in new[] { "Send", "Write", "Save" }) Check(!runs.Contains(word, StringComparison.Ordinal), "a row writes: " + word); Equal(Regex.Matches(adapter, @"\.SendOn\(").Count, 1, "ways to send"); Check(adapter.Contains("UserEvent.Click(\"record\")", StringComparison.Ordinal), "a write is not the solver's");
        // The two rows are sent where a press or the field asks, and in no other place of the window.
        foreach (string path in Directory.GetFiles(Path.Combine(Root, "renderer", "shell", "project"), "*.cs", SearchOption.AllDirectories).Where(path => !path.Contains(Path.DirectorySeparatorChar + ".godot" + Path.DirectorySeparatorChar) && !path.EndsWith("ShellAdapters.Record.cs", StringComparison.Ordinal)))
            foreach (string row in new[] { SolveRecord.Note, SolveRecord.Export }) Check(!File.ReadAllText(path).Contains(row, StringComparison.Ordinal), Path.GetFileName(path) + " has " + row);
    }

    // Never 9.
    private static void K2RecordWordsLeaveByTheSwitchOnly()
    {
        var host = new K2RecHost(); RecordModel model = host.Model; Check(!model.WithWords, "the switch is on at first"); model.Type("Private"); model.Save(); host.Step();
        RecordFile plain = model.File()!; Equal(plain.Args("f/a.json"), "{\"record\":{\"solve\":0,\"entry\":null},\"destination\":\"f/a.json\",\"words\":false}"); model.WithWords = true; RecordFile with = model.File()!; Check(with.Words && !model.WithWords, "the switch stays on for the next file"); Check(!model.File()!.Words, "the next file has them");
        model.WithWords = true; model.Choose(host.Of(20)); Check(!model.WithWords, "the switch goes along to another step"); Equal(model.File(), new RecordFile(host.At!.Opening, host.Of(20), false, "600-cell-solve-2026-12-20.json"), "a stretch's own date");
        // A stretch without a date has none in its name, and never the date of the whole solve.
        host.Lay(true, "mixed", new[] { K2RecStep(20, null, 7), K2RecStep(30, "no date", 3) }); host.Solve.Turn(); host.Step(); Equal(model.File()!.Name, "600-cell-solve.json"); model.Choose(host.Of(30)); Equal(model.File()!.Name, "600-cell-solve.json");
        // Words that are not saved yet are saved before a file has them; where they cannot be, there is no file with older ones.
        int sent = host.Sent.Count; model.Type("New"); model.WithWords = true; Check(model.File() != null && host.Sent.Count == sent + 1, "the file would have the words of before"); host.Step(); model.Type("Newer"); host.Refuses = "no"; model.WithWords = true; Check(model.File() == null, "a file is offered with older words"); Equal(host.Said.LastOrDefault(), "! " + RecordText.WordsFirst, "nothing says why there is no file"); host.Said.Clear(); Check(model.File() != null, "a file without words needs none"); host.Refuses = null;
        // A file that is there is asked about, and goes by the answer alone; the end of the job says that it is saved.
        host.There = true; sent = host.Sent.Count; model.Write(plain, "f/a.json"); Equal((host.Sent.Count, host.Asked.Count, host.Said.Count), (sent + 1, 1, 0)); Equal(host.Sent[^1].Expect, Expect.Opening(plain.Opening)); host.There = false; host.Job = 9; model.Write(host.Asked[0].File, host.Asked[0].Destination, true);
        Equal(host.Sent[^1], (SolveRecord.Export, plain.Args("f/a.json"), Expect.Opening(plain.Opening, true))); Equal(host.Said.Count, 0, "it is said to be saved before it is"); host.Solve.Did(SolveRecord.Export, "no_effect", 9); host.Take(); Equal(host.Said[^1], "Saved f/a.json (whole solve, without your words)");
        host.Job = 10; model.Write(plain, "f/b.json"); host.Solve.Did(SolveRecord.Export, "refused", 10); host.Take(); Check(host.Said[^1].StartsWith("! ", StringComparison.Ordinal), "a file that was not written: " + host.Said[^1]);
    }

    private static void K2RecordTheMomentsTimes()
    {
        MotionTable motions = MotionTable.Parse(Read("data/design/motion.json"), Design); double Time(string id) => motions.Seconds(id, Design, false); Equal((Time(RecordWindow.StillMotion), Time(RecordWindow.LightMotion), RecordWindow.Most), (1.5, 0.0, 10.0), "the times of the moment");
        var host = new K2RecHost(); RecordWindow window = new(1.5, 1); window.Show(host.Event(SolveKind.Solved), true, host.At, false, 100); Equal(window.Line, "Solved · 259,800 labels checked"); Check(window.Wants, "nobody reads the record for it");
        Equal(window.Step(101.4, false, true, true, true), RecordAct.Nothing); Equal(window.Step(101.6, false, true, true, true), RecordAct.Light, "the hook for the light"); Equal(window.Step(102, false, true, true, true), RecordAct.Nothing); Equal(window.Step(102.7, false, true, true, true), RecordAct.Open); Equal((window.InView, window.Sentence, window.Wants), (true, true, false));
        window.Close(); Equal(window.Step(103, false, true, true, true), RecordAct.Nothing, "it opens again by itself"); Check(!window.InView && window.Line != null, "its close takes the line too");
        // A key or a press ends the wait, and the light with it.
        window = new(1.5, 1); window.Show(host.Event(SolveKind.Solved, id: "b"), true, host.At, false, 0); window.Skip(); Equal(window.Step(.1, false, true, true, true), RecordAct.Light); Equal(window.Step(.12, false, true, true, true), RecordAct.Open, "the wait goes on after a press");
        // The small marks of a whole solve are off: neither light nor sentence, and all the rest.
        window = new(1.5, 1); window.Show(host.Event(SolveKind.Solved, id: "c"), true, host.At, false, 0); Equal(window.Step(1.6, false, true, true, false), RecordAct.Open, "the light is not hidden"); Equal((window.InView, window.Sentence, window.Line), (true, false, "Solved · 259,800 labels checked"));
        // Whatever keeps it, it opens within ten seconds or not at all; a record that is not whole opens nothing.
        window = K2RecWindow(); window.Show(host.Event(SolveKind.Solved, id: "d"), true, host.At, false, 0); for (double at = 0; at < 10; at += .5) Equal(window.Step(at, false, false, false, true) == RecordAct.Open, false, "before the record is read"); Equal(window.Step(10.5, false, true, true, true), RecordAct.Nothing, "it opens after its time"); Check(!window.Wants, "it still waits");
        window = K2RecWindow(); window.Show(host.Event(SolveKind.Solved, id: "e"), true, host.At, false, 0); window.Step(2, false, true, false, true); Equal(window.Step(3, false, true, false, true), RecordAct.Nothing, "it opens for a solve that is not whole"); Check(!window.InView, "not whole");
        // The colours alone: one line with the host's number, and no window. A number that is not known is not made up.
        window = K2RecWindow(); Check(window.Show(host.Event(SolveKind.ColoursRestored, 12), true, host.At, false, 0), "the smaller moment"); Equal((window.Line, window.Wants), ("Colours restored · 12 pieces not at home", false)); for (double at = 0; at < 12; at++) Equal(window.Step(at, false, true, true, true), RecordAct.Nothing, "a window for the colours");
        Equal((RecordText.Colours(1, false), RecordText.Colours(null, false)), ("Colours restored · 1 piece not at home", "Colours restored · how many pieces are not at home is not known"));
    }

    // Must never happen: saving a solve record file says only "Saved <name>" without saying where, how much, words, or unknown parts.
    // P3.28 and P3.29: a solve that is finished on another line is finished, and the turns of the other lines stand beside the count.
    private static void K2RecordSaysWhereItIsFinished()
    {
        var host = new K2RecHost(); host.Value["finished_on"] = new { line = 118, name = "other corner", entry = 164, utc = "2026-12-30T09:00:00Z" }; host.Value["tried"] = 140; host.Value["turns"] = 312;
        void Laid() { host.Lay(false, "mixed", [K2RecStep(20, "2026-12-20T09:00:00Z", 7)]); host.Solve.Did("session.undo"); host.Step(); }
        Laid(); Equal(host.Model.Shown!.FinishedOn, new RecordLine(118, "other corner", 164, "2026-12-30T09:00:00Z")); Equal(host.Model.Head, "Finished on the line \u201cother corner\u201d"); Equal(host.Model.Refusal, host.Model.Head, "it is shown as not solved");
        Check(RecordText.Counts(host.Model.Shown).EndsWith("312 turns. 140 more were tried on other lines.", StringComparison.Ordinal), RecordText.Counts(host.Model.Shown));
        // Without a name it is the step at which the line leaves the other one, where the tree is read.
        host.Value["finished_on"] = new { line = 118, name = (string?)null, entry = 164, utc = (string?)null }; host.Value["tried"] = 1; Laid(); Equal(host.Model.Head, "Finished on another line"); host.Model.Leaves = line => line == 118 ? 96 : null; Equal(host.Model.Head, "Finished on a line from step 96");
        Check(RecordText.Counts(host.Model.Shown!).EndsWith("1 more was tried on other lines.", StringComparison.Ordinal), "one turn is said as many");
        host.Value["finished_on"] = null; host.Value["tried"] = 0; Laid(); Check(host.Model.Head.EndsWith("orbits finished", StringComparison.Ordinal) && !RecordText.Counts(host.Model.Shown!).Contains("tried", StringComparison.Ordinal), host.Model.Head);
        Equal(host.Model.Refusal, RecordText.NotWhole);
    }

    private static void K2RecordSavedLineSaysWhatWasSaved()
    {
        var host = new K2RecHost(); RecordModel model = host.Model;
        RecordFile whole = model.File()!;
        host.Job = 11; model.Write(whole, "f/a.json"); host.Solve.Did(SolveRecord.Export, "no_effect", 11); host.Take();
        string line = host.Said[^1];
        Check(line.Contains("f/a.json", StringComparison.Ordinal), "missing destination: " + line);
        Check(line.Contains("whole solve", StringComparison.Ordinal), "missing scope: " + line);
        Check(line.Contains("without your words", StringComparison.Ordinal), "missing words note: " + line);

        // Stretch with words and unknown fields.
        host.Value["days"] = null; host.Value["macros"] = null;
        host.Lay(true, "mixed", new[] { K2RecStep(20, "2026-12-20T08:00:00Z", 7) });
        host.Solve.Turn(); host.Step();
        model.Choose(host.Of(20)); model.WithWords = true;
        RecordFile stretch = model.File()!;
        host.Job = 12; model.Write(stretch, "f/s.json"); host.Solve.Did(SolveRecord.Export, "no_effect", 12); host.Take();
        string stretchLine = host.Said[^1];
        Check(stretchLine.Contains("f/s.json", StringComparison.Ordinal), "missing destination: " + stretchLine);
        Check(stretchLine.Contains("stretch to step 20", StringComparison.Ordinal), "missing stretch scope: " + stretchLine);
        Check(stretchLine.Contains("with your words", StringComparison.Ordinal), "missing words note: " + stretchLine);
        Check(stretchLine.Contains("not known", StringComparison.Ordinal) && stretchLine.Contains("days", StringComparison.Ordinal) && stretchLine.Contains("macros", StringComparison.Ordinal),
            "missing unknown fields: " + stretchLine);
    }

    private static void K2RecordIsReadWhenItMust()
    {
        var host = new K2RecHost(); Equal(host.Read_.Count, 2, "the solve's number and its record"); host.Step(); Equal(host.Read_.Count, 2, "it is read again without a change");
        host.Solve.Turn(); host.Step(seen: false); host.Step(waits: true); Equal(host.Read_.Count, 2, "it is read out of sight, or while a turn or a key waits"); host.Step(); Equal(host.Read_.Count, 4); Check(host.Model.Now, "the new record is not the present one's");
        host.Solve.Did("command.refused", "refused"); host.Step(); Equal(host.Read_.Count, 4, "a command that changed nothing");
        // One reading a frame.
        host.Solve.Turn(); host.Take(); host.Model.Step(true, false); Equal(host.Read_.Count, 5); host.Fails = true; host.Step(); Equal(host.Read_.Count, 6); host.Step(); Equal(host.Read_.Count, 6, "a reading that failed is asked for in every frame");
    }

    private static void K2RecordStandsInTheWindow()
    {
        static void InOrder(string body, string what, params string[] words) { int at = 0; foreach (string word in words) { int next = body.IndexOf(word, at, StringComparison.Ordinal); Check(next >= 0, $"{what}: no `{word}` in its place"); at = next + word.Length; } }
        string chrome = Repo(K2RecShell + "ShellChrome.cs"), adapter = Repo(K2RecShell + "ShellAdapters.Record.cs"), all = Repo(K2RecShell + "ShellAdapters.cs"), session = Repo(K2RecShell + "D02/ShellSession.cs"), view = Repo("tools/looklab/app/Chrome/Ui/RecordView.cs");
        InOrder(chrome, "Esc", "if (frame.OpenOverlay is { } open) open.Close();", "else if (ShellAdapters.Record.Escape()) { }", "else if (keyMap is { Shown.Pinned: true })"); Check(chrome.Contains("ShellAdapters.Record.Rewards = look.Marks(Occasions.Whole);", StringComparison.Ordinal), "the switch of the small marks does not reach it");
        Check(all.Split("All => ")[1].Split('}')[0].Contains("Record", StringComparison.Ordinal), "nobody steps it"); Check(!session.Contains("this build has no panel to show it yet", StringComparison.Ordinal), "the window still says that there is none"); Check(adapter.Contains("Frame.SetContent(Pane,", StringComparison.Ordinal), "the pane keeps its placeholder");
        InOrder(adapter, "the window lies under every overlay", "Overlays.AddChild(_panel", "Overlays.MoveChild(_panel, 0);"); InOrder(adapter, "the events of the open solve", "ShellAdapters.Lifecycle.Events.Begins(", ".Shown +="); InOrder(adapter, "the file", "model.File()", "FileDialogs.Ask(", "model.Write(");
        // Pictures and a replay have their place in the code, without a word and without room on the screen.
        Check(view.Contains("RecordPictures", StringComparison.Ordinal) && Regex.IsMatch(view, @"Name = ""RecordPictures"", Visible = false"), "28d and 28e have no place"); foreach (string word in new[] { "picture", "Picture", "replay", "Replay" }) Check(!Regex.Matches(view + adapter + Repo("tools/looklab/app/Chrome/Model/SolveRecord.cs"), "\"[^\"\\n]*\"").Any(text => text.Value != "\"RecordPictures\"" && text.Value.Contains(word, StringComparison.Ordinal)), "the screen speaks of a " + word);
    }
}
