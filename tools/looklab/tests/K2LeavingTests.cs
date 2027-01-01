using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;

// The solver leaves a solve: by a close of the window, or by a switch to another one. Both ask about the same things, and before
// anything is done. What must never happen: work is lost by a switch without a question; one act asks twice; an answer acts on
// another solve than it was asked about; a Cancel changed something.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2LeavingTests() => new (string, Action)[]
    {
        (nameof(K2LeavingOneListSaysWhatIsAtStake), K2LeavingOneListSaysWhatIsAtStake),
        (nameof(K2LeavingASwitchAsksAboutThePreviewAndTheJobs), K2LeavingASwitchAsksAboutThePreviewAndTheJobs),
        (nameof(K2LeavingOneActAsksOnce), K2LeavingOneActAsksOnce),
        (nameof(K2LeavingASwitchAsksInTheSheetOfAClose), K2LeavingASwitchAsksInTheSheetOfAClose),
        (nameof(K2LeavingACloseAsksBeforeItEndsAnything), K2LeavingACloseAsksBeforeItEndsAnything),
        (nameof(K2LeavingAnAnswerIsForWhatItWasAskedAbout), K2LeavingAnAnswerIsForWhatItWasAskedAbout),
        (nameof(K2LeavingAMeasuredRunStillExits), K2LeavingAMeasuredRunStillExits),
        (nameof(K2LeavingTheClockGoesOnAfterACancel), K2LeavingTheClockGoesOnAfterACancel),
        (nameof(K2LeavingAnImportNamesWhatGoes), K2LeavingAnImportNamesWhatGoes),
        (nameof(K2LeavingTheWindowJoinsThem), K2LeavingTheWindowJoinsThem),
    };

    private static SessionJob K2LeavingJob(string owner, ulong job, string? row = null) => new(owner, job, "c" + job, "r" + job, row, true);
    private static string? K2LeavingLabel(string row) => row switch { "file.document.compile" => "Compile", "operation.preview" => "Preview", _ => null };

    // Never 1: one place knows what is at stake, and a switch and a close name it in the same words.
    private static void K2LeavingOneListSaysWhatIsAtStake()
    {
        var typed = new[] { new Loss("Core: a typed word", Of: "word[1]") }; var window = new[] { new Loss("Key set: own-keys") };
        var jobs = new[] { K2LeavingJob("view", 1), K2LeavingJob("session", 2, "file.document.compile"), K2LeavingJob("session", 3, "x.y"), K2LeavingJob("research", 4) };
        string Words(IReadOnlyList<Loss> of) => string.Join(" | ", of.Select(one => one.Words)); const string both = "A preview that is not committed | Core: a typed word | A running job: Compile | A running job: session job 3";
        Equal(Words(AtStake.Of(7, typed, jobs, K2LeavingLabel)), both, "a switch"); Equal(Words(AtStake.Of(7, typed, jobs, K2LeavingLabel, window)), both + " | A running job: research job 4 | Key set: own-keys", "a close");
        // The research and the window go on after a switch, and a view's job makes a picture only: nothing of these is lost.
        Equal(AtStake.Of(null, Array.Empty<Loss>(), new[] { jobs[0], jobs[3] }, K2LeavingLabel).Count, 0, "a switch asks about nothing"); Equal(AtStake.Of(null, Array.Empty<Loss>(), new[] { jobs[0] }, K2LeavingLabel, Array.Empty<Loss>()).Count, 0, "a close asks about nothing");
    }

    private sealed class K2LeavingWindow
    {
        public ulong? Preview; public List<Loss> Typed = new(); public List<SessionJob> Jobs = new(); public readonly K2P2Window Window = new();
        public SessionLifecycle Life => Window.Life; public IReadOnlyList<string> Rows => Window.Host.Rows;
        public K2LeavingWindow() => Life.Drops = () => AtStake.Of(Preview, Typed, Jobs, K2LeavingLabel);
        public string Lost => string.Join(" | ", Life.Question!.Drops.Select(one => one.Words));
    }

    private static readonly (string Row, string Argument)[] K2LeavingWays = { (SessionLifecycle.New, SessionLifecycle.Standard), (SessionLifecycle.Resume, @"C:\solves\two"), (SessionLifecycle.Practice, @"C:\f\fixture.json") };

    // Never 1 and 4: each way to another solve, the way back from a practice copy too, asks before the host is told of it.
    private static void K2LeavingASwitchAsksAboutThePreviewAndTheJobs()
    {
        const string both = "A preview that is not committed | A running job: Compile";
        foreach (var (row, argument) in K2LeavingWays)
        {
            // Nothing at stake: only a new solve asks, which it always does.
            var plain = new K2LeavingWindow(); Equal(plain.Window.Asks(row, argument).End, row == SessionLifecycle.New ? SolveEnd.Asked : SolveEnd.Switched, row + " asks about nothing"); if (plain.Life.Question is { } asks) Equal(asks.Drops.Count, 0);
            var window = new K2LeavingWindow { Preview = 7, Jobs = { K2LeavingJob("session", 8, "file.document.compile") } };
            Equal(window.Window.Asks(row, argument), new SolveCall(SolveEnd.Asked), row + " drops them without a word"); Equal(window.Lost, both, row); Check(window.Life.Question!.Lines.Contains(Loss.Lost) && window.Life.Question.Lines.Contains(AtStake.Preview), row + ": the question does not name them");
            window.Life.Decline(); Equal((window.Rows.Count, window.Life.Open.Folder), (0, @"C:\solves\one"), row + ": a no switches");
            window.Window.Asks(row, argument); Equal((window.Window.Yes(row), window.Rows.Count), (new SolveCall(SolveEnd.Switched), 1), row + " asks twice");
        }
        var copy = new K2LeavingWindow(); Equal(copy.Window.Asks(SessionLifecycle.Practice, @"C:\f\fixture.json").End, SolveEnd.Switched); Check(copy.Life.Open.Practice, "no practice copy is open"); copy.Preview = 9;
        Equal(copy.Window.Asks(SessionLifecycle.Practice, null), new SolveCall(SolveEnd.Asked), "the way back drops the preview"); Equal(copy.Lost, AtStake.Preview); Equal(copy.Window.Yes(SessionLifecycle.Practice), new SolveCall(SolveEnd.Switched)); Check(!copy.Life.Open.Practice, "the yes does not lead back");
    }

    // Never 2: what ended since the question asks nothing more, and neither does the preview that an agreed job has made. What came
    // since is asked about.
    private static void K2LeavingOneActAsksOnce()
    {
        foreach (var (what, change, end) in new (string, Action<K2LeavingWindow>, SolveEnd)[]
        {
            ("nothing", _ => { }, SolveEnd.Switched), ("the job ended", one => one.Jobs.Clear(), SolveEnd.Switched), ("the job made its preview", one => { one.Jobs.Clear(); one.Preview = 8; }, SolveEnd.Switched),
            ("another preview", one => one.Preview = 9, SolveEnd.Asked), ("another job", one => one.Jobs.Add(K2LeavingJob("session", 9, "operation.preview")), SolveEnd.Asked), ("a typed word", one => one.Typed.Add(new Loss("Core: a typed word", Of: "word[1]")), SolveEnd.Asked),
        })
        {
            var window = new K2LeavingWindow { Jobs = { K2LeavingJob("session", 8, "operation.preview") } }; window.Window.Asks(SessionLifecycle.Resume, @"C:\solves\two"); change(window);
            Equal(window.Window.Yes(SessionLifecycle.Resume).End, end, what); Equal(window.Rows.Count, end == SolveEnd.Asked ? 0 : 1, what);
        }
        // A new solve asks for its puzzle first. With a text that is not saved the question about the losses comes after it, and names all of them once.
        var both = new K2LeavingWindow { Preview = 7 }; both.Window.Text("let a = 1;"); both.Window.Asks(SessionLifecycle.New, null); Check(both.Life.Question!.Puzzle != null, "no puzzle is asked for");
        Equal((both.Life.Question.Drops.Count, both.Life.Question.Lines.Contains(AtStake.Preview)), (0, false), "the losses are asked about twice"); Equal(both.Window.Yes(SessionLifecycle.New), new SolveCall(SolveEnd.Asked)); Equal((both.Life.Question!.Texts.Count, both.Lost), (1, AtStake.Preview));
        Equal((both.Window.Yes(SessionLifecycle.New), both.Rows.Count), (new SolveCall(SolveEnd.Switched), 1), "a third question");
        // Without one the question of the puzzle names them itself, and its yes is enough.
        var one = new K2LeavingWindow { Preview = 7 }; one.Window.Asks(SessionLifecycle.New, null); Equal((one.Life.Question!.Puzzle, one.Lost), (SessionLifecycle.Standard, AtStake.Preview)); Equal(one.Window.Yes(SessionLifecycle.New), new SolveCall(SolveEnd.Switched), "a second question");
    }

    // The same sheet, and the same ways out: the keyboard stands on the answer that keeps everything.
    private static void K2LeavingASwitchAsksInTheSheetOfAClose()
    {
        var window = new K2LeavingWindow(); window.Window.Asks(SessionLifecycle.New, SessionLifecycle.Standard); Equal((window.Life.Question!.Loses, window.Life.Question.Begins), (false, "Confirm"), "a question that loses nothing");
        window.Preview = 7; window.Window.Asks(SessionLifecycle.Resume, @"C:\solves\two"); Equal((window.Life.Question!.Loses, window.Life.Question.Begins), (true, "Cancel"), "a preview");
        window.Window.Asks(SessionLifecycle.New, null); Equal((window.Life.Question!.Loses, window.Life.Question.Begins), (false, "Cancel"), "the choice of a puzzle that loses a preview");
        window.Preview = null; window.Window.Text("let a = 1;"); window.Window.Asks(SessionLifecycle.Resume, @"C:\solves\two"); Equal((window.Life.Question!.Loses, window.Life.Question.Begins), (true, "Cancel"), "a text");
    }

    // Never 4: the exit writes the session and stops its clock, so nothing of it goes out while the question stands.
    private static void K2LeavingACloseAsksBeforeItEndsAnything()
    {
        Loss preview = new(AtStake.Preview, Of: "session 7"), job = new("A running job: Compile", Of: "session 8"); int exits = 0;
        var (host, box) = K2P3Script(); box.Type("typed"); host.Services.Exits = () => { exits++; Equal(host.Rows("app.exit"), exits - 1, "the clock hears of the exit after it"); };
        Equal(host.Leaves(preview, job), $"{AtStake.Preview} | {job.Words}", "the question"); Equal((host.Rows("app.exit"), exits, host.Logged.Length), (0, 0, 0), "the exit goes out before the answer");
        // Another close asks the same anew, and a Cancel has left everything as it was.
        Equal(host.Leaves(preview, job), $"{AtStake.Preview} | {job.Words}", "a second close"); Equal((host.Rows("app.exit"), host.Texts), (0, "typed"));
        Equal((host.Decides(preview, job), host.Rows("app.exit"), exits, string.Join("|", host.Logged)), ("", 1, 1, "typed"), "the yes");
        // Nothing at stake: the session keeps the text, so there is no question and the exit goes at once.
        (host, box) = K2P3Script(); box.Type("typed"); Equal((host.Leaves(), host.Rows("app.exit")), ("", 1), "a question about nothing");
        // A text that the session refused is lost too, so it is asked about first.
        (host, box) = K2P3Script(); host.NoEdit = "the store is busy"; box.Type("typed"); Equal(host.Leaves(), "a.6cs: the text that the session did not take [copy]"); Equal(host.Rows("app.exit"), 0, "the exit goes out before the answer about the text"); Equal((host.Decides(), host.Rows("app.exit")), ("", 1));
        // An exit that failed after the yes says so, and only a second yes closes without it.
        (host, box) = K2P3Script(); box.Type("typed"); host.Leaves(preview); host.Refuses = "the lane is full"; Check(host.Decides(preview).StartsWith("The session was not saved: the lane is full", StringComparison.Ordinal), "a failed exit closes the window"); Equal((host.Decides(preview), host.Rows("app.exit")), ("", 1));
    }

    // Never 2 and 3.
    private static void K2LeavingAnAnswerIsForWhatItWasAskedAbout()
    {
        Loss preview = new(AtStake.Preview, Of: "session 7"), next = new(AtStake.Preview, Of: "session 9"), job = new("A running job: Preview", Of: "session 8"), made = new(AtStake.Preview, Of: "session 8");
        // Less than was agreed to, and the preview that the agreed job made: no second question.
        foreach (var (what, now) in new[] { ("the job ended", new[] { preview }), ("both ended", Array.Empty<Loss>()), ("the job made its preview", new[] { made }) })
        {
            var host = new K2P3Host(); host.Leaves(preview, job); Equal((host.Decides(now), host.Rows("app.exit")), ("", 1), what);
        }
        // Another preview of the same words is another thing, and nothing is done before it is asked about.
        var late = new K2P3Host(); late.Leaves(preview); Equal((late.Decides(next), late.Rows("app.exit")), (AtStake.Preview, 0), "a preview that came since"); Equal((late.Decides(next), late.Rows("app.exit")), ("", 1));
        // The yes was for the solve that was open then. The next one is asked about for itself.
        var moved = new K2P3Host(); moved.Leaves(preview); moved.Switch("s2"); Equal((moved.Decides(preview), moved.Rows("app.exit")), (AtStake.Preview, 0), "a yes for one solve ends another"); Equal((moved.Decides(preview), moved.Rows("app.exit")), ("", 1));
        // A key on its way opens another solve inside the exit: that exit does nothing, and the solver is asked about what is there.
        var key = new K2P3Host(); key.Leaves(preview); key.Key("s2"); Check(key.Decides(preview) != "", "the other solve ends by the earlier yes"); Equal(key.Rows("app.exit"), 0);
    }

    // A measured run asks nobody: what it passes counts as its yes, so the session still writes itself and its clock stops.
    private static void K2LeavingAMeasuredRunStillExits()
    {
        Loss preview = new(AtStake.Preview, Of: "session 7"); var (host, box) = K2P3Script(); box.Type("typed"); var said = new List<string>(); var run = new SessionLifecycle(new K2P2Host(), null) { Runs = "run" };
        bool Passes(Parting parting) { if (run.Passes(parting) is not { } line) return false; said.Add(line); return true; }
        Check(host.Services.Leave(K2P3Press, new[] { preview }, null, Passes).Goes, "a measured run waits for an answer"); Equal((host.Rows("app.exit"), string.Join("|", host.Logged), run.ExitCode), (1, "typed", 0), "it closes without the exit"); Sequence(said, new[] { AtStake.Preview });
        // The session has other texts than the window showed: the second exit keeps them, and nothing is unsaved.
        (host, box) = K2P3Script(); box.Type("typed"); host.Writes("solves/a.6cs", "another's"); run = new(new K2P2Host(), null) { Runs = "run" }; Check(host.Services.Leave(K2P3Press, Array.Empty<Loss>(), null, Passes).Goes, "it waits"); Equal((string.Join("|", host.Logged), run.ExitCode), ("another's", 0), "a text that is kept counts as lost");
        // What no exit keeps is in the exit code.
        (host, box) = K2P3Script(); box.Type("typed"); host.Refuse(); run = new(new K2P2Host(), null) { Runs = "run" }; Check(host.Services.Leave(K2P3Press, Array.Empty<Loss>(), null, Passes).Goes, "it waits"); Equal(run.ExitCode, SessionLifecycle.UnsavedExit, "a lost text");
        // A solver's window stays with its question.
        host = new K2P3Host(); run = new(new K2P2Host(), null); Check(!host.Services.Leave(K2P3Press, new[] { preview }, null, Passes).Goes, "a solver's window goes past its question"); Equal(host.Rows("app.exit"), 0);
    }

    // Never 4: an exit that failed has stopped the clock. The Cancel after it starts the clock again, as if nobody had asked.
    private static void K2LeavingTheClockGoesOnAfterACancel()
    {
        static K2TimeHost Open(bool running) { var host = new K2TimeHost("s1", 1, seconds: 60, running: running); host.Model.Step(0, false); Equal(host.Model.Running, running); return host; }
        static void Exit(K2TimeHost host) { host.Model.Exits(); host.Running = false; host.Solve.Did("app.exit"); host.Take(); host.Model.Step(1, false); }
        K2TimeHost clock = Open(true); Exit(clock); clock.Model.Stays(); clock.Model.Step(2, false); clock.Model.Step(3, false); Equal((clock.Running, clock.Model.Running, clock.Sent.Count), (true, true, 1), "the clock stands after a Cancel");
        clock.Model.Stays(); clock.Model.Step(4, false); Equal(clock.Sent.Count, 1, "it is started twice");
        // One that stood, by hand or since nothing was turned yet, stands on. An exit that the host refused stopped nothing.
        clock = Open(false); Exit(clock); clock.Model.Stays(); clock.Model.Step(2, false); Equal((clock.Running, clock.Sent.Count), (false, 0), "a clock that stood goes");
        clock = Open(true); clock.Model.Exits(); clock.Model.Stays(); clock.Model.Step(2, false); Equal((clock.Model.Running, clock.Sent.Count), (true, 0), "a clock that runs is started");
        // Another solve has its own clock.
        clock = Open(true); Exit(clock); clock.Model.Clear(); clock.Running = false; clock.Solve.Open("s2", 2); clock.Take(); clock.Model.Stays(); clock.Model.Step(2, false); Equal((clock.Running, clock.Sent.Count), (false, 0), "the other solve's clock goes");
    }

    // The import of a log goes on in the same solve, and one undo leads back. The preview is of the state before, and a recording that
    // plays stops. The bar that asks for the import names these two, so no second question comes.
    private static void K2LeavingAnImportNamesWhatGoes()
    {
        var typed = new[] { new Loss("Core: a typed word", Of: "word[1]") }; var jobs = new[] { K2LeavingJob("session", 2, "file.document.compile"), K2LeavingJob("session", 3, "recording.play") };
        Sequence(AtStake.OfAnImport(AtStake.Of(7, typed, jobs, K2LeavingLabel), jobs).Select(one => one.Words), new[] { AtStake.Preview, "A running job: session job 3" }, "what goes on is named as lost");
        K2LogHost Asked(Func<ulong?> preview) { var host = new K2LogHost(); host.Services.Drops = () => AtStake.Of(preview(), typed, jobs[..1], K2LeavingLabel); host.Shows("logs/a.c600log", K2LogText("[1, 2]")); host.Asks(); return host; }
        ulong? open = null; string plain = Asked(() => open).Question.Line!; Check(!plain.Contains(Loss.Lost, StringComparison.Ordinal), "nothing goes: " + plain);
        open = 7; K2LogHost log = Asked(() => open); const string goes = " This would be lost: A preview that is not committed."; Equal(log.Question.Line, plain + goes, "the bar is silent about the preview");
        Equal((log.Run(K2LogRow, "confirm", K2LogBar), log.Imports.Length, log.Question.Asking), (null, 1, null), "the import asks twice");
        // A preview that came since the bar opened is named before anything is sent, and one that is gone by then asks nothing more.
        open = null; log = Asked(() => open); open = 9; Equal((log.Run(K2LogRow, "confirm", K2LogBar), log.Imports.Length, log.Question.Line), (null, 0, plain + goes), "a preview that came since goes without a word"); Equal((log.Run(K2LogRow, "confirm", K2LogBar), log.Imports.Length), (null, 1));
        log = Asked(() => open); open = null; Equal((log.Run(K2LogRow, "confirm", K2LogBar), log.Imports.Length), (null, 1), "a preview that is gone asks again");
        // No other press answers, whatever is at stake.
        log = Asked(() => open); open = 9; log.Run(K2LogRow, "confirm", UserEvent.Key("Enter")); Equal((log.Said[^1], log.Question.Line), ("refused: " + LogImport.SolversOwn, plain), "a key changes the question");
    }

    // What only the window has: that both ask from the one list, and that the exit and the Cancel reach the clock. No run of the lab
    // builds these parts, so they are read.
    private static void K2LeavingTheWindowJoinsThem()
    {
        string services = Repo(K2P2Source + "ShellAdapters.Services.cs"), lifecycle = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs"), preview = Repo(K2P2Source + "D02/ShellPreview.cs"); static string Body(string text, string head) => text.Split(head)[1].Split("\n    }\n")[0];
        string losses = Body(services, "private IReadOnlyList<Loss> Losses(bool closes)"); Check(losses.Contains("AtStake.Of(repairPreview?.Held, ShellAdapters.Typed(),", StringComparison.Ordinal) && losses.Contains("closes ? OfTheWindow() : null", StringComparison.Ordinal), "the window has a second list");
        Check(lifecycle.Contains("Drops = () => ShellAdapters.Services.AtStake(false),", StringComparison.Ordinal), "a switch asks another list"); K2P4InOrder(Body(services, "public bool Leaves(Action again)"), "a close", "AtStake(true)", "_decided", "ShellAdapters.Lifecycle.Passes", "_decided = null;", "return true;", "ShellAdapters.Lifecycle.Stays");
        // A preview that is committed already is lost by nothing, though its picture still stands.
        Check(preview.Contains("internal ulong? Held => (HostNow() is { } now ? now.Id :", StringComparison.Ordinal), "a preview that no frame has shown is lost"); Check(preview.Contains("is { } id && !(Model.Done && id == preview.Facts?.Id) ? id : null;", StringComparison.Ordinal), "a committed preview is asked about");
        Check(services.Contains("services.Drops = () => AtStake(false);", StringComparison.Ordinal) && services.Contains("services.Exits = ShellAdapters.Lifecycle.Exits;", StringComparison.Ordinal) && lifecycle.Contains("public void Exits() => _time?.Exits();", StringComparison.Ordinal) && lifecycle.Contains("public void Stays() => _time?.Stays();", StringComparison.Ordinal), "the clock does not hear of the exit");
        Check(Regex.IsMatch(lifecycle, @"case SolveAsks\.Ended:\s*Stays\(\);\s*break;"), "a Cancel after a close that failed leaves the clock stopped");
        // One question for a row that loses something, in the close's own sheet.
        Check(Regex.IsMatch(Body(lifecycle, "private void Ask(AdapterSeat seat, SessionLifecycle lifecycle)"), @"if \(!question\.Loses\)\s*\{\s*_sheet\?\.Ask\(question\);\s*return;"), "a loss is asked about in another sheet"); Check(lifecycle.Contains("question.Begins == ", StringComparison.Ordinal), "the keyboard stands on the yes");
    }
}
