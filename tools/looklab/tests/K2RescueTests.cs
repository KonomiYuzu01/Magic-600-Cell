using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;

// K2 package W12, W12.1 to W12.3: the whole steps of a damaged solve go into a new one. The host's half is held by
// renderer/bridge/host/tests/rescue; here is what the list says of such a solve and what the press of its row asks
// (SolveList.cs, SessionLifecycle.cs). What must never happen:
//   1. A solve is rescued without the solver's own yes to exactly this number of steps, or an old yes answers for another number.
//   2. The question promises more than the host's sentence, or asks where nothing can be rescued: a solve of a newer version, one
//      that is only busy, a damage without a whole step.
//   3. A text or a word of the open solve goes before the last yes, or without having been named.
//   4. The damaged folder is named in a request that writes there, or one yes makes two new solves.
//   5. A start at a damaged last solve, or an opening that the list did not know to be damaged, ends in a refusal without a way on.
// The window itself is read from its source, because the lab does not build it. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2RescueTests() => new (string, Action)[]
    {
        (nameof(K2RescueTheListSaysWhatIsWhole), K2RescueTheListSaysWhatIsWhole),
        (nameof(K2RescueOnlyTheYesToThisNumberMakesOne), K2RescueOnlyTheYesToThisNumberMakesOne),
        (nameof(K2RescueAnotherNumberIsAskedAgain), K2RescueAnotherNumberIsAskedAgain),
        (nameof(K2RescueTheNumberIsReadBeforeItIsSaid), K2RescueTheNumberIsReadBeforeItIsSaid),
        (nameof(K2RescueCancelLosesNothing), K2RescueCancelLosesNothing),
        (nameof(K2RescueATextGoesWithTheLastYesAlone), K2RescueATextGoesWithTheLastYesAlone),
        (nameof(K2RescueWhatCameMeanwhileIsAskedAbout), K2RescueWhatCameMeanwhileIsAskedAbout),
        (nameof(K2RescueTheStartWithADamagedLastSolveAsks), K2RescueTheStartWithADamagedLastSolveAsks),
        (nameof(K2RescueAnOpeningThatFindsDamageAsks), K2RescueAnOpeningThatFindsDamageAsks),
        (nameof(K2RescueAnOpeningTakesNoTextForADamagedSolve), K2RescueAnOpeningTakesNoTextForADamagedSolve),
        (nameof(K2RescueNothingElseIsCalledDamage), K2RescueNothingElseIsCalledDamage),
        (nameof(K2RescueTheWindowTakesTheFirstAnswerAsTheYes), K2RescueTheWindowTakesTheFirstAnswerAsTheYes),
    };

    private const string K2RescueFolder = @"C:\solves\hurt", K2RescueDamage = "KN5:unknown_outcome.read_only_recovery: the journal is damaged";

    private static string K2RescueSays(long steps, long lost) => $"The solve is whole up to step {steps}. The {lost} steps after it do not read and are lost.";
    private static object K2RescueWhole(long steps, long lost = 2) => new { steps, lost, least = false, says = K2RescueSays(steps, lost) };

    // The host with one damaged solve, whose whole steps are Steps: lifecycle.rs and rescue.rs as far as the window asks them. It
    // refuses an opening of that solve, a look at it says what is whole, and a rescue needs the yes to the number of now. Every other
    // request goes to the host of the package P2.
    private sealed class K2RescueHost(K2P2Host real) : ISolveHost
    {
        private static readonly string[] Takes = Regex.Matches(Regex.Match(Repo("renderer/bridge/host/src/lifecycle.rs"), @"rescue::ROW => &\[(.*?)\]").Groups[1].Value, "\"(.*?)\"").Select(m => m.Groups[1].Value).ToArray();
        public long Steps = 4998; public bool Whole = true, Copy; public string Opening = K2RescueDamage, More = ""; public string? Last;
        // Every request, and the rescues that made a solve. Busy: the takes that still answer that the host is at it, as the first one of each new solve does.
        public readonly List<string> Asked = new(), Made = new(); public int Busy, Looks; public bool Beside = true, Stands = true; public string? Ends; public readonly List<ulong> Dropped = new();
        private (ulong Job, string Request)? job; private ulong jobs;

        public bool Is(object? library, IntPtr handle) => real.Is(library, handle);

        public (bool Taken, string Answer, string Why) Lifecycle(string request)
        {
            // A look changes nothing and is counted by itself (Looks).
            if (request != "{}" && !request.StartsWith("{\"inspect\"", StringComparison.Ordinal)) Asked.Add(request);
            JsonElement root = JsonDocument.Parse(request).RootElement;
            if (root.TryGetProperty("inspect", out JsonElement folder))
            {
                bool whole = root.TryGetProperty("whole", out JsonElement only); Equal((folder.GetString(), root.EnumerateObject().Count(), whole && only.GetBoolean()), (K2RescueFolder, whole ? 2 : 1, whole), "another folder is looked at"); Looks++;
                Check(whole || Copy, "a question has the whole journal read and told on the window's thread");
                if (whole) return (true, JsonSerializer.Serialize(new { whole = Whole ? K2RescueWhole(Steps) : null }), "");
                return (true, JsonSerializer.Serialize(new { session = "s", records = Copy ? new[] { new { row = SessionLifecycle.Practice } } : Array.Empty<object>(), damage = Opening, whole = Whole ? K2RescueWhole(Steps) : null }), "");
            }
            string? row = root.TryGetProperty("row", out JsonElement named) ? named.GetString() : null;
            if (row == SessionLifecycle.Resume && root.GetProperty("args") is var resumes && (resumes.TryGetProperty("last", out _) || resumes.GetProperty("session").GetString() == K2RescueFolder)) return (false, "", Opening);
            if (row != SessionLifecycle.RescueRow) return real.Lifecycle(request);
            JsonElement args = root.GetProperty("args");
            foreach (JsonProperty argument in args.EnumerateObject()) Check(Takes.Contains(argument.Name), "the rescue does not take " + argument.Name);
            Equal(args.GetProperty("from").GetString(), K2RescueFolder);
            bool yes = args.TryGetProperty("confirm", out JsonElement confirm) && confirm.ValueKind == JsonValueKind.True;
            if (!yes || args.GetProperty("steps").GetInt64() != Steps) return (false, "", ServiceAnswers.Confirm + ": " + K2RescueSays(Steps, 2));
            if (real.Unsaved?.Invoke(root.TryGetProperty("gives_up", out JsonElement gives) ? gives : null) is > 0 and int unsaved) return (false, "", $"{ServiceAnswers.Confirm}: this session has unsaved documents ({unsaved}): save or close them first");
            Made.Add(request); real.Goes?.Invoke(); real.Opens(@"C:\solves\hurt-rescued", "r" + Made.Count);
            string answer = real.Lifecycle("{}").Answer;
            return (true, answer[..^1] + ",\"rescued\":" + JsonSerializer.Serialize(new { steps = Steps, lost = 2, least = false, says = K2RescueSays(Steps, 2) + More, from = K2RescueFolder }) + "}", "");
        }

        public (ulong Job, string? Answer, string? Why) Begin(string request)
        {
            Equal(job, null, "two solves are opened at a time");
            bool last = request.Contains("\"last\":true", StringComparison.Ordinal);
            if (last && Last == null) return (0, """{"last":null}""", null);
            if (!Beside && !last) return (0, null, null);
            job = (++jobs, request); if (last) Asked.Add(request);
            return (jobs, last ? JsonSerializer.Serialize(new { last = Last }) : "", null);
        }

        public (bool Stands, ulong Done, ulong Total)? At(ulong of) => job?.Job == of && !Refuses && Ends == null ? (Stands, 1, 2) : null;
        // An opening of the damaged solve has ended with its refusal, as the host says it, and stands at no moment. So has a rescue with another number.
        private bool Refuses => job?.Request is { } request && (!request.Contains(SessionLifecycle.RescueRow, StringComparison.Ordinal) || !request.Contains($"\"steps\":{Steps},", StringComparison.Ordinal));

        public (string? Answer, string? Why) Take(ulong of, string? givesUp)
        {
            Equal(job?.Job, of, "a job that ended is taken");
            if (Ends is { } end) { (job, Ends) = (null, null); return (null, end); }
            if (Busy > 0) { Busy--; return (null, null); }
            string request = job!.Value.Request; int asked = Asked.Count;
            var (taken, answer, why) = Lifecycle(K2P2Host.With(request, givesUp));
            if (Asked.Count > asked) { Asked.RemoveAt(asked); Asked.Add(request); }
            if (taken || !why.Contains("unsaved documents", StringComparison.Ordinal)) job = null;
            return taken ? (answer, null) : (null, why);
        }

        public void Drop(ulong of) { Dropped.Add(of); if (job?.Job == of) job = null; }
        public bool Waits => job != null;
        public int Sent(string row) => Asked.Count(one => one.Contains("\"row\":\"" + row + "\"", StringComparison.Ordinal));
    }

    // A window with a solve open, and a list that has the damaged one in it as the host told it last.
    private static (K2P2Window Window, K2RescueHost Host, SessionLifecycle Life) K2RescueOpen(long? listed = 4998, bool beside = true, bool read = false)
    {
        var window = new K2P2Window(); var host = new K2RescueHost(window.Host) { Beside = beside };
        SolveFolders list = K2SolvesList(new { folder = K2RescueFolder, written = K2SolvesTime, size = 100, practice = false, puzzle = "jumble-off", open = false, why = listed == null ? null : "damaged", @checked = read || listed != null, whole = listed is { } steps ? K2RescueWhole(steps) : null });
        var life = new SessionLifecycle(host, @"C:\menu.json") { Label = row => "[" + row + "]", Texts = () => window.Docs.Solve, Listed = list.Folder, Damaged = list.Whole };
        life.Changed = () => { if (life.Open.Session is { } now && now != window.Docs.Name && now != "s0") window.Docs.Switch(now); };
        Equal(life.Follow(), null); host.Asked.Clear();
        return (window, host, life);
    }

    private static SolveCall K2RescuePress(SessionLifecycle life) => life.Run(SessionLifecycle.Resume, "hurt", UserEvent.Click("solve list"));
    private static SolveCall K2RescueYes(SessionLifecycle life) => life.Run(SessionLifecycle.Resume, SessionLifecycle.ConfirmArgument, K2P2Press);

    private static void K2RescueIsAsked(SessionLifecycle life, long steps)
    {
        SolveQuestion asked = life.Question ?? throw new Exception("nothing is asked");
        Equal((asked.Asks, asked.Title, asked.Loses, asked.Begins), (SolveAsks.Row, "The solve is damaged", false, "Make a new solve"));
        Sequence(asked.Lines, new[] { "hurt", K2RescueSays(steps, 2) }, "the question is not the host's sentence"); Sequence(asked.Answers, new[] { "Make a new solve", "Cancel" }); Equal(asked.Rescue?.Whole.Steps, steps);
    }

    private static void K2RescueTheListSaysWhatIsWhole()
    {
        object entry(string name, string? why, object? whole, bool read = true, bool? open = null) => new { folder = K2SolvesRoot + name, written = K2SolvesTime, size = 52_400_000, practice = false, puzzle = (string?)null, open, why, @checked = read, whole };
        SolveFolders list = K2SolvesList(entry("many", "damaged", K2RescueWhole(4998)), entry("one", "damaged", K2RescueWhole(1)), entry("none", "damaged", null), entry("begins", "damaged", null, read: false),
            entry("newer", "version", null), entry("good", null, null, open: false), entry("unread", null, null, read: false, open: false), entry("held", "damaged", K2RescueWhole(3), open: true));
        string said(string name) => K2SolvesWords(list, name).Split(", ", 4)[^1];
        Equal(said("many"), "damaged, 4,998 steps are whole"); Equal(said("one"), "damaged, 1 step is whole"); Equal(said("none"), "damaged, and no whole step was found to go on from");
        Equal(said("begins"), "damaged where its journal begins, so nothing of it can be read");
        Sequence(list.Solves.Where(solve => solve.Rescues).Select(solve => solve.Name), new[] { "many", "one" }, "another row can be pressed for a rescue"); Sequence(list.Solves.Where(solve => solve.Opens).Select(solve => solve.Name), new[] { "good", "unread" });
        Sequence(list.Solves.Where(solve => solve.Checked).Select(solve => solve.Name), new[] { "many", "one", "none", "newer", "good", "held" });
        Equal(list.Whole("many"), new WholeSteps(4998, 2, false, K2RescueSays(4998, 2))); foreach (string name in new[] { "none", "begins", "newer", "good", "held", "another" }) Equal(list.Whole(name), null, name);
        // A folder that the solver picks has its name until the next look, and nothing is known of it.
        list.Pick(@"D:\kept\many"); Equal(list.Whole("many"), null, "what the list knows is told of another folder");
    }

    private static void K2RescueOnlyTheYesToThisNumberMakesOne()
    {
        foreach (bool beside in new[] { true, false })
        {
            (_, K2RescueHost host, SessionLifecycle life) = K2RescueOpen(beside: beside); host.Busy = beside ? 1 : 0;
            Equal(life.Run(SessionLifecycle.Resume, "hurt", null), new SolveCall(SolveEnd.Refused, SessionGate.SolverOnly), "a script asks for a rescue");
            Equal(K2RescuePress(life), new SolveCall(SolveEnd.Asked)); K2RescueIsAsked(life, 4998); Equal((host.Asked.Count, host.Waits), (0, false), "something is sent before the yes");
            // No other press and no script gives the yes.
            foreach (UserEvent? other in new[] { null, UserEvent.Key("Enter"), UserEvent.Click("solve list") }) Equal(life.Run(SessionLifecycle.Resume, SessionLifecycle.ConfirmArgument, other), new SolveCall(SolveEnd.Refused, SessionGate.NotConfirmed));
            K2RescueIsAsked(life, 4998); SolveCall call = K2RescueYes(life);
            if (beside)
            {
                Equal((call.End, life.Question, host.Made.Count), (SolveEnd.Opens, null, 0));
                // While it is made, no second yes and no other row comes through.
                Equal((K2RescueYes(life).End, K2RescuePress(life)), (SolveEnd.Refused, new SolveCall(SolveEnd.Refused, SessionLifecycle.OpensOne)));
                call = K2LastSteps(life, 60) ?? throw new Exception("the new solve is not taken over");
            }
            Equal(call, new SolveCall(SolveEnd.Switched, "Saved as hurt-rescued; the damaged solve stays as it is.")); Equal((life.Open.Folder, life.Opening, life.Question), (@"C:\solves\hurt-rescued", null, null));
            Sequence(host.Made, new[] { """{"row":"session.rescue","args":{"from":"C:\\solves\\hurt","steps":4998,"menu":"C:\\menu.json","confirm":true}}""" }); Equal((host.Asked.Count, K2LastSteps(life, 60)), (1, null), "one yes asks for more");
        }
        // What the host's sentence has more than the question had is said afterwards.
        (_, K2RescueHost other1, SessionLifecycle again) = K2RescueOpen(beside: false); other1.More = " The list of its open documents does not read, and is empty now.";
        K2RescuePress(again); Equal(K2RescueYes(again).Words, "Saved as hurt-rescued; the damaged solve stays as it is. The list of its open documents does not read, and is empty now.");
    }

    private static void K2RescueAnotherNumberIsAskedAgain()
    {
        foreach (bool beside in new[] { true, false })
        {
            (_, K2RescueHost host, SessionLifecycle life) = K2RescueOpen(beside: beside); K2RescuePress(life); host.Steps = 4990;
            SolveCall? call = K2RescueYes(life); if (beside) call = K2LastSteps(life, 60);
            Equal((call?.End, host.Made.Count, life.Open.Folder, life.Opening, host.Waits), (SolveEnd.Asked, 0, @"C:\solves\one", null, false)); K2RescueIsAsked(life, 4990);
            // The question waits for its own answer, and then that number goes.
            Equal(K2LastSteps(life, 60), null); K2RescueIsAsked(life, 4990); call = K2RescueYes(life); if (beside) call = K2LastSteps(life, 60);
            Equal((call?.End, host.Made.Count, host.Made[0].Contains("\"steps\":4990", StringComparison.Ordinal)), (SolveEnd.Switched, 1, true));
        }
        // Nothing of it is whole any more: that is refused, in words.
        (_, K2RescueHost gone, SessionLifecycle left) = K2RescueOpen(beside: false); K2RescuePress(left); (gone.Whole, gone.Steps) = (false, 1);
        SolveCall end = K2RescueYes(left); Equal((end.End, left.Question, gone.Made.Count), (SolveEnd.Refused, null, 0)); Check(end.Words is { Length: > 0 } words && !words.Contains("KN5", StringComparison.Ordinal), "a code stands in a sentence: " + end.Words);
    }

    private static void K2RescueCancelLosesNothing()
    {
        (K2P2Window window, K2RescueHost host, SessionLifecycle life) = K2RescueOpen(); string id = window.Text("let a = 1;");
        var words = new List<Loss> { new("Macro: one") }; life.Drops = () => words;
        foreach (int at in new[] { 1, 2 })
        {
            // What would be lost is asked first, as for every way out, and the yes to it still gives nothing up.
            Equal(K2RescuePress(life), new SolveCall(SolveEnd.Asked)); SolveQuestion first = life.Question!;
            Equal((first.Loses, first.Begins, first.Answers[0]), (true, SessionLifecycle.CancelWord, SessionLifecycle.ConfirmWord)); Sequence(first.Texts.Select(text => text.Id), new[] { id }); Sequence(first.Drops, words);
            if (at == 2) { Equal(K2RescueYes(life), new SolveCall(SolveEnd.Asked)); K2RescueIsAsked(life, 4998); }
            life.Decline(); Equal((window.Closes, window.Docs.Texts, host.Asked.Count, host.Waits, life.Open.Folder), (0, "let a = 1;", 0, false, @"C:\solves\one"), "leaving question " + at + " loses something");
            Equal(K2LastSteps(life, 60), null); Equal(life.Question, null);
        }
    }

    private static void K2RescueATextGoesWithTheLastYesAlone()
    {
        (K2P2Window window, K2RescueHost host, SessionLifecycle life) = K2RescueOpen(); window.Text("let a = 1;");
        // Another number between the two: the text stays, and the new number is asked about.
        K2RescuePress(life); K2RescueYes(life); host.Steps = 4990; Equal(K2RescueYes(life).End, SolveEnd.Opens); Equal(K2LastSteps(life, 60), new SolveCall(SolveEnd.Asked)); K2RescueIsAsked(life, 4990); Equal((window.Closes, host.Made.Count), (0, 0), "a text went for a rescue that was not made");
        host.Stands = false; Equal(K2RescueYes(life).End, SolveEnd.Opens); Equal((K2LastSteps(life, 60), window.Closes), (null, 0), "a text goes before the new solve stands"); host.Stands = true; Equal(K2LastSteps(life, 60)?.End, SolveEnd.Switched); Equal((window.Closes, host.Made.Count), (1, 1));
        // The new solve is getting its place, and the disk is full, or the solver stops it then.
        foreach (bool stop in new[] { true, false })
        {
            (window, host, life) = K2RescueOpen(); window.Text("let a = 1;"); K2RescuePress(life); K2RescueYes(life); host.Busy = 1; Equal(K2RescueYes(life).End, SolveEnd.Opens); Equal((K2LastSteps(life, 1), host.Busy), (null, 0)); Equal(window.Closes, 0, "a text goes before the new solve has its place");
            host.Ends = stop ? "KN7:cancelled.by_user: the opening was stopped" : "KN7:storage.disk_full: the disk is full"; Equal(K2LastSteps(life, 60)?.End, SolveEnd.Refused); Equal((window.Closes, window.Docs.Texts, life.Open.Folder, host.Made.Count), (0, "let a = 1;", @"C:\solves\one", 0));
        }
        // The damaged solve is none any more: the text stays.
        (window, host, life) = K2RescueOpen(); window.Text("let a = 1;"); K2RescuePress(life); K2RescueYes(life); (host.Whole, host.Steps) = (false, 1);
        Equal(K2RescueYes(life).End, SolveEnd.Opens); Equal(K2LastSteps(life, 60)?.End, SolveEnd.Refused); Equal((window.Closes, window.Docs.Texts, host.Made.Count), (0, "let a = 1;", 0));
        // The text is another one than the solver agreed to lose: it is asked about as it is now, and the rescue after it.
        (window, host, life) = K2RescueOpen(); string id = window.Text("let a = 1;"); K2RescuePress(life); K2RescueYes(life); window.Docs.Put(id, "let a = 2;");
        SolveCall call = K2RescueYes(life); Equal((call.End, window.Closes, host.Made.Count, host.Waits), (SolveEnd.Asked, 0, 0, false)); Sequence(life.Question!.Texts.Select(text => text.Text), new[] { "let a = 2;" }); Check(call.Words is { Length: > 0 }, "nobody says why it is asked again");
        K2RescueYes(life); K2RescueIsAsked(life, 4998); Equal(K2RescueYes(life).End, SolveEnd.Opens); Equal(K2LastSteps(life, 60)?.End, SolveEnd.Switched);
    }

    private static void K2RescueWhatCameMeanwhileIsAskedAbout()
    {
        foreach (bool yes in new[] { true, false })
        {
            (K2P2Window window, K2RescueHost host, SessionLifecycle life) = K2RescueOpen(); host.Stands = false; K2RescuePress(life); K2RescueYes(life); string id = window.Text("let a = 1;");
            Equal(K2LastSteps(life, 60), null); host.Stands = true; Equal(K2LastSteps(life, 60), new SolveCall(SolveEnd.Asked)); Sequence(life.Question!.Texts.Select(text => text.Id), new[] { id }); Equal((life.Question.Rescue, host.Waits, host.Made.Count), (null, true, 0), "the solve that is made does not wait");
            if (yes) Equal(K2RescueYes(life), new SolveCall(SolveEnd.Switched, "Saved as hurt-rescued; the damaged solve stays as it is.")); else { life.Decline(); Equal(K2LastSteps(life, 60), null); }
            Equal((life.Open.Folder, host.Made.Count, host.Waits, window.Closes), (yes ? @"C:\solves\hurt-rescued" : @"C:\solves\one", yes ? 1 : 0, false, yes ? 1 : 0));
        }
        // The disk is full once they said yes to lose what came: the text stays.
        (K2P2Window late, K2RescueHost full, SessionLifecycle asks) = K2RescueOpen(); full.Stands = false; K2RescuePress(asks); K2RescueYes(asks); late.Text("let a = 1;"); full.Stands = true; Equal(K2LastSteps(asks, 60), new SolveCall(SolveEnd.Asked)); full.Busy = 1; Equal(K2RescueYes(asks).End, SolveEnd.Opens);
        full.Ends = "KN7:storage.disk_full: the disk is full"; Equal(K2LastSteps(asks, 60)?.End, SolveEnd.Refused); Equal((late.Closes, late.Docs.Texts, full.Made.Count), (0, "let a = 1;", 0), "the yes at the take-over takes the text before the new solve has its place");
        // The solver stops it: nothing is made.
        (_, K2RescueHost stopped, SessionLifecycle left) = K2RescueOpen(); stopped.Stands = false; K2RescuePress(left); K2RescueYes(left); left.StopOpening(); Equal((stopped.Dropped.Count, stopped.Made.Count), (1, 0));
    }

    private static void K2RescueTheStartWithADamagedLastSolveAsks()
    {
        static (K2RescueHost Host, SessionLifecycle Life) start()
        {
            var host = new K2RescueHost(new K2P2Host()) { Last = "hurt" };
            var life = new SessionLifecycle(host, @"C:\menu.json") { Listed = _ => null, Beside = new PracticeWindow(_ => throw new Exception("a copy starts"), _ => throw new Exception("a copy starts")) };
            life.Begins(false, null); return (host, life);
        }
        (K2RescueHost host, SessionLifecycle life) = start();
        Equal(K2LastSteps(life, 60), new SolveCall(SolveEnd.Asked, "The last solve did not open: it is damaged")); K2RescueIsAsked(life, 4998); Equal((life.Opening, life.Open.IsOpen, host.Made.Count), (null, false, 0));
        Equal(K2RescueYes(life).End, SolveEnd.Opens); Equal(K2LastSteps(life, 60)?.End, SolveEnd.Switched); Equal(life.Open.Folder, @"C:\solves\hurt-rescued");
        // Cancel: no solve is open and the solver can go on.
        (host, life) = start(); K2LastSteps(life, 60); life.Decline(); Equal((K2LastSteps(life, 60), life.Open.IsOpen, host.Made.Count), (null, false, 0)); Equal((life.Reason(SessionLifecycle.New, null), life.Reason(SessionLifecycle.Resume, null)), (null, null));
        // Nothing of it is whole: the list, with the reason, as for every other failure.
        (host, life) = start(); host.Whole = false; SolveCall? end = K2LastSteps(life, 60); Equal((end?.End, life.Question), (SolveEnd.Listed, null)); Check(end!.Words!.StartsWith(SessionLifecycle.NotOpened, StringComparison.Ordinal), end.Words);
        // A start that names its solve asks too. A practice copy's window opens its copy and nothing else.
        foreach (bool copy in new[] { false, true })
        {
            host = new K2RescueHost(new K2P2Host()) { Copy = copy }; life = new SessionLifecycle(host, @"C:\menu.json") { CopyWindow = copy, Named = K2RescueFolder };
            SolveEnd came = life.Start()!.End; Equal(came, copy ? SolveEnd.Refused : SolveEnd.Asked); if (!copy) K2RescueIsAsked(life, 4998); else Equal((life.Question, host.Sent(SessionLifecycle.Resume), host.Looks), (null, 1, 1), "the copy itself is opened, and nothing is asked");
        }
    }

    private static void K2RescueAnOpeningThatFindsDamageAsks()
    {
        foreach (bool beside in new[] { true, false })
        {
            // The list read no journal of that size, so it says nothing of a damage.
            (_, K2RescueHost host, SessionLifecycle life) = K2RescueOpen(listed: null, beside: beside);
            SolveCall? call = K2RescuePress(life); if (beside) { Equal(call!.End, SolveEnd.Opens); call = K2LastSteps(life, 60); }
            Equal(call, new SolveCall(SolveEnd.Asked)); K2RescueIsAsked(life, 4998); Equal((life.Open.Folder, host.Made.Count, life.Opening, host.Waits), (@"C:\solves\one", 0, null, false), "the open solve is left for a question");
            Equal(K2LastSteps(life, 60), null, "the question is taken for the job's"); SolveCall? end = K2RescueYes(life); if (beside) end = K2LastSteps(life, 60);
            Equal((end?.End, host.Made.Count), (SolveEnd.Switched, 1));
        }
    }

    // A text that stood before the press, or came while the solve was opened, is there after every question that the solver leaves, and
    // goes with the yes to the rescue alone.
    private static void K2RescueAnOpeningTakesNoTextForADamagedSolve()
    {
        // Also where the list read the journal while it was whole.
        foreach (bool read in new[] { false, true }) foreach (bool before in new[] { true, false }) foreach (bool yes in new[] { true, false })
        {
            (K2P2Window window, K2RescueHost host, SessionLifecycle life) = K2RescueOpen(listed: null, read: read);
            // What would be lost is asked first, as for every way out. A text that came while the solve was opened is asked about then.
            if (before) { window.Text("let a = 1;"); Equal(K2RescuePress(life), new SolveCall(SolveEnd.Asked)); Equal((life.Question!.Texts.Count, host.Sent(SessionLifecycle.Resume)), (1, 0)); Equal(K2RescueYes(life).End, SolveEnd.Opens); }
            else { Equal(K2RescuePress(life).End, SolveEnd.Opens); window.Text("let a = 1;"); Equal(K2LastSteps(life, 60), new SolveCall(SolveEnd.Asked)); Equal((life.Question!.Texts.Count, life.Question.Loses), (1, true), "the text is not named"); Equal(K2RescueYes(life), new SolveCall(SolveEnd.Asked)); }
            if (before) Equal(K2LastSteps(life, 60), new SolveCall(SolveEnd.Asked)); K2RescueIsAsked(life, 4998); Equal(window.Closes, 0, "the yes to the first question takes the text");
            if (yes) { Equal(K2RescueYes(life).End, SolveEnd.Opens); Equal(K2LastSteps(life, 60)?.End, SolveEnd.Switched); Equal((window.Closes, host.Made.Count), (1, 1)); continue; }
            life.Decline(); Equal(K2LastSteps(life, 60), null); Equal((window.Closes, window.Docs.Texts, life.Open.Folder, host.Made.Count, host.Waits), (0, "let a = 1;", @"C:\solves\one", 0, false), "Cancel loses the text");
        }
        // Nor for one that does not open for another reason, which the list cannot know.
        foreach (bool read in new[] { false, true })
        {
            (K2P2Window window, K2RescueHost host, SessionLifecycle life) = K2RescueOpen(listed: null, read: read); host.Opening = "KN5:invalid.session: damaged session inventory"; window.Text("let a = 1;");
            Equal(K2RescuePress(life).End, SolveEnd.Asked); Equal(K2RescueYes(life).End, SolveEnd.Opens); Equal((K2LastSteps(life, 60)?.End, life.Question, window.Closes, window.Docs.Texts, life.Open.Folder), (SolveEnd.Refused, null, 0, "let a = 1;", @"C:\solves\one"), "a refusal takes the text");
        }
        // A host that opens at once, and not beside the frame, is asked only after the text was.
        (K2P2Window direct, K2RescueHost at, SessionLifecycle once) = K2RescueOpen(listed: null, beside: false); direct.Text("let a = 1;");
        Equal(K2RescuePress(once), new SolveCall(SolveEnd.Asked)); Equal((once.Question!.Texts.Count, direct.Closes, at.Sent(SessionLifecycle.Resume)), (1, 0, 0), "the solve is left before its text was asked about");
    }

    // The list may be older than the folder, and so may the question before this one: the number that is said is read right before.
    private static void K2RescueTheNumberIsReadBeforeItIsSaid()
    {
        foreach (bool beside in new[] { true, false })
        {
            (_, K2RescueHost host, SessionLifecycle life) = K2RescueOpen(beside: beside); host.Steps = 4990; Equal(K2RescuePress(life), new SolveCall(SolveEnd.Asked)); K2RescueIsAsked(life, 4990);
            (K2P2Window window, host, life) = K2RescueOpen(beside: beside); window.Text("let a = 1;"); Equal(K2RescuePress(life), new SolveCall(SolveEnd.Asked)); Check(life.Question!.Loses, "the text is not asked about first"); host.Steps = 4990;
            Equal(K2RescueYes(life), new SolveCall(SolveEnd.Asked)); K2RescueIsAsked(life, 4990); SolveCall? call = K2RescueYes(life); if (beside) call = K2LastSteps(life, 60); Equal((call?.End, host.Made.Count, window.Closes), (SolveEnd.Switched, 1, 1), "the yes to the number that was said is not enough");
            // It is not that damaged solve any more: no rescue is asked about, and the solve is opened as any other, which says what it is.
            foreach (bool texts in new[] { false, true })
            {
                (window, host, life) = K2RescueOpen(beside: beside); if (texts) { window.Text("let a = 1;"); K2RescuePress(life); } (host.Whole, host.Opening) = (false, "KN4:busy.session_locked: the session is open elsewhere");
                call = texts ? K2RescueYes(life) : K2RescuePress(life); if (beside) { Equal(call?.End, SolveEnd.Opens); call = K2LastSteps(life, 60); }
                Equal((call?.End, life.Question, host.Sent(SessionLifecycle.Resume), host.Made.Count, window.Closes), (SolveEnd.Refused, null, 1, 0, 0), "a number is said of a solve that has none");
            }
        }
    }

    private static void K2RescueNothingElseIsCalledDamage()
    {
        foreach (var (why, whole) in new[] { ("KN4:busy.session_locked: the session is open elsewhere", true), ("KN4:corrupt.journal: it does not read (os error 5)", true), (K2RescueDamage + ": a newer version of the program wrote it", false) })
        {
            (_, K2RescueHost host, SessionLifecycle life) = K2RescueOpen(listed: null, beside: false); (host.Opening, host.Whole) = (why, whole);
            SolveCall call = K2RescuePress(life); Equal((call.End, life.Question, host.Sent(SessionLifecycle.RescueRow), life.Open.Folder), (SolveEnd.Refused, null, 0, @"C:\solves\one"), why); Check(call.Words is { Length: > 0 } words && !words.Contains("KN", StringComparison.Ordinal), "a code stands in a sentence: " + call.Words);
            if (whole) Equal(host.Looks, 0, "the journal is read for a refusal that says nothing of damage");
        }
        // In a measured run and in a practice copy the row is refused as before, also for a damaged solve.
        (_, _, SessionLifecycle measured) = K2RescueOpen(); measured.Runs = "run"; Equal(K2RescuePress(measured), new SolveCall(SolveEnd.Refused, SessionLifecycle.MeasuredRun));
    }

    private static void K2RescueTheWindowTakesTheFirstAnswerAsTheYes()
    {
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs"), solves = Repo(K2P2Source + "ShellAdapters.Solves.cs"), panel = Repo("tools/looklab/app/Chrome/Ui/SolveListPanel.cs");
        Check(adapter.Contains("case SolveAsks.Row when word == question.Answers[0]:", StringComparison.Ordinal) && adapter.Contains("(question.Answers[0], UserEvent.Click(SessionLifecycle.QuestionInput))", StringComparison.Ordinal), "the yes of a rescue is taken for a no");
        Check(adapter.Contains("lifecycle.Damaged = ShellAdapters.Solves.Whole;", StringComparison.Ordinal) && solves.Contains("_solves.Whole(name)", StringComparison.Ordinal), "the lifecycle does not know what the list knows");
        Check(panel.Contains("(!solve.Opens && !solve.Rescues, ", StringComparison.Ordinal), "the row of a damaged solve cannot be pressed");
        // The start's question is shown, and where it is left without a solve the list stands.
        Check(Regex.IsMatch(adapter, @"if \(started\.End == SolveEnd\.Asked\)\s*\{\s*Callable\.From\(\(\) => Ask\(seat, lifecycle\)\)"), "nobody sees the question of the start"); Check(Regex.IsMatch(adapter, @"question\.Rescue is not null && !lifecycle\.Open\.IsOpen\)\s*\{\s*Callable\.From\(\(\) => ShellAdapters\.Solves\.Show\(\)\)"), "a start without a solve ends at an empty window");
    }
}
