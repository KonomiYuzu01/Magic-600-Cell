using System;
using System.Collections.Generic;
using System.Linq;
using Magic600.Chrome;
using Magic600.Shell;

// K2 fault A-09: a solve that the solver opens is read beside the frame, on the worker that the plain start has, and taken over when
// it stands (SessionLifecycle.Step). What must never happen:
//   1. The window's thread reads the solve, or waits for it.
//   2. The solve that is being opened is shown, or answers, before it is taken over whole.
//   3. Another solve is made, opened or left meanwhile.
//   4. A text or a word that came while it was being opened goes with the open solve, and nobody was asked.
//   5. A stop, a refusal or a no leaves another solve open than before, or the host with a job that nobody takes.
// The host's half is held by renderer/bridge/host/tests/openings.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2ResumeTests() => new (string, Action)[]
    {
        ("K2ResumeOpensBesideTheFrame", K2ResumeOpensBesideTheFrame),
        ("K2ResumeLetsNothingElseSwitch", K2ResumeLetsNothingElseSwitch),
        ("K2ResumeAsksAboutWhatCameMeanwhile", K2ResumeAsksAboutWhatCameMeanwhile),
        (nameof(K2ResumeATextGoesOnceTheSolveStands), K2ResumeATextGoesOnceTheSolveStands),
        ("K2ResumeThatFailsChangesNothing", K2ResumeThatFailsChangesNothing),
        ("K2ResumeReadsTheHostsJobs", K2ResumeReadsTheHostsJobs),
    };

    private const string K2ResumeTwo = @"C:\solves\two";

    // The host of a window with an open solve: an opening is a job until it is taken, refused or dropped.
    private sealed class K2ResumeHost(K2P2Host real) : ISolveHost
    {
        public readonly List<string> Begun = new(); public readonly List<ulong> Dropped = new();
        public ulong Live; public bool Stands; public string? Refuses, Ends, Changes; public (ulong, ulong) Course = (1, 4); public int Takes;
        public bool Is(object? library, IntPtr handle) => real.Is(library, handle);
        public (bool Taken, string Answer, string Why) Lifecycle(string request) => real.Lifecycle(request);
        public (ulong Job, string? Answer, string? Why) Begin(string request)
        {
            Equal(Live, 0ul, "two solves are opened at a time");
            if (Refuses is { } why) return (0, null, why);
            Begun.Add(request); Live = 10 + (ulong)Begun.Count; Stands = false; Ends = null;
            return (Live, "", null);
        }
        public (bool Stands, ulong Done, ulong Total)? At(ulong job) => job == Live && Ends == null ? (Stands, Course.Item1, Course.Item2) : null;
        public (string? Answer, string? Why) Take(ulong job)
        {
            Equal(job, Live, "a job that ended is taken"); Takes++;
            if (Ends is { } why) { Live = 0; return (null, why); }
            if (!Stands) return (null, null);
            if (Changes is { } changed) { Live = 0; return (null, changed); }
            var (taken, answer, no) = real.Lifecycle(Begun[^1]);
            // Unsaved documents leave the opening waiting (openings.rs, take_opening).
            if (taken || !no.StartsWith("KN5:input.confirmation_required", StringComparison.Ordinal)) Live = 0;
            return taken ? (answer, null) : (null, no);
        }
        public void Drop(ulong job) { Dropped.Add(job); if (job == Live) Live = 0; }
    }

    private static (K2P2Window Window, K2ResumeHost Host, SessionLifecycle Life) K2ResumeOpen()
    {
        var window = new K2P2Window(); var host = new K2ResumeHost(window.Host);
        var life = new SessionLifecycle(host, @"C:\menu.json") { Label = row => "[" + row + "]", Texts = () => window.Docs.Solve };
        life.Changed = () => { if (life.Open.Session is { } now && now != window.Docs.Name && now != "s0") window.Docs.Switch(now); };
        Equal(life.Follow(), null);
        return (window, host, life);
    }

    private static SolveCall K2ResumeRun(SessionLifecycle life) => life.Run(SessionLifecycle.Resume, K2ResumeTwo, UserEvent.Key("Enter"));

    private static void K2ResumeOpensBesideTheFrame()
    {
        (K2P2Window window, K2ResumeHost host, SessionLifecycle life) = K2ResumeOpen(); int changed = 0; Action follows = life.Changed; life.Changed = () => { changed++; follows(); };
        Equal((life.Starts, life.OpeningWords), (false, null)); Equal(K2ResumeRun(life), new SolveCall(SolveEnd.Opens));
        Sequence(host.Begun, new[] { """{"row":"session.resume","args":{"session":"C:\\solves\\two","menu":"C:\\menu.json"}}""" });
        Equal((life.Starts, life.Opening, life.OpeningWords), (true, (11ul, "two"), "Opening two\u2026 Press to stop."));
        Equal(K2LastSteps(life, 40), null); Equal(life.OpeningWords, "Opening two\u2026 25%. Press to stop.");
        Equal((life.Open.Folder, changed, host.Takes, window.Host.Rows.Count), (@"C:\solves\one", 0, 0, 0), "the solve is waited for, or shown before it stands");
        host.Stands = true; window.Host.Notice = @"C:\solves\two\recovery-1";
        Equal(K2LastSteps(life), new SolveCall(SolveEnd.Switched, @"an unfinished step was dropped. Recovery copy: C:\solves\two\recovery-1"));
        Equal((life.Open.Folder, life.Recovery, changed, life.Opening, life.Starts, host.Takes), (K2ResumeTwo, @"C:\solves\two\recovery-1", 1, null, false, 1));
        Equal(life.Reason(SessionLifecycle.New, null), null); Equal(host.Dropped.Count, 0);
        // A short solve is there at the next step, and the solve that the window starts with is read at once, as before.
        Equal(life.Run(SessionLifecycle.Resume, @"C:\solves\one", K2P2Press).End, SolveEnd.Opens); host.Stands = true; Equal(life.Step()?.End, SolveEnd.Switched);
        life.Named = K2ResumeTwo; Equal((life.Start()?.End, host.Begun.Count), (SolveEnd.Switched, 2));
    }

    private static void K2ResumeLetsNothingElseSwitch()
    {
        (_, K2ResumeHost host, SessionLifecycle life) = K2ResumeOpen(); K2ResumeRun(life);
        foreach (string row in new[] { SessionLifecycle.New, SessionLifecycle.Resume, SessionLifecycle.Reset, SessionLifecycle.Practice })
            Equal(life.Run(row, row == SessionLifecycle.Practice ? @"C:\f\fixture.json" : null, UserEvent.Key("Enter")), new SolveCall(SolveEnd.Refused, SessionLifecycle.OpensOne), row);
        Equal((life.Reason(SessionLifecycle.Exit, null), host.Begun.Count, life.Open.Folder), (null, 1, @"C:\solves\one"));
        life.LetGo(); Equal((K2LastSteps(life), life.Opening, host.Takes), (null, null, 0), "the host that ended is asked");
    }

    private static void K2ResumeAsksAboutWhatCameMeanwhile()
    {
        // A text: it is asked about when the other solve stands, and not before.
        foreach (bool yes in new[] { true, false })
        {
            (K2P2Window window, K2ResumeHost host, SessionLifecycle life) = K2ResumeOpen(); K2ResumeRun(life); string id = window.Text("let a = 1;");
            Equal((K2LastSteps(life), life.Question), (null, null), "the solver is asked while the solve is read"); host.Stands = true;
            Equal(K2LastSteps(life), new SolveCall(SolveEnd.Asked)); Sequence(life.Question!.Texts.Select(text => text.Id), new[] { id });
            Equal((K2LastSteps(life, 100), life.Open.Folder, host.Live), (null, @"C:\solves\one", 11ul), "the question is not waited for");
            // The host may have left the solve on a key when the opening is dropped, and the window hears of it at once.
            if (!yes) window.Host.Before = () => { window.Host.Before = null; window.Host.Mode = SessionLifecycle.Jumbling; };
            if (yes) Equal(life.Run(SessionLifecycle.Resume, SessionLifecycle.ConfirmArgument, K2P2Press), new SolveCall(SolveEnd.Switched)); else { life.Decline(); Equal(K2LastSteps(life), null); }
            Equal((life.Open.Folder, life.Opening, host.Live, host.Begun.Count, host.Dropped.Count), (yes ? K2ResumeTwo : @"C:\solves\one", null, 0ul, 1, yes ? 0 : 1)); Equal(window.Closes, yes ? 1 : 0); if (!yes) Equal(life.Open.Puzzle, SessionLifecycle.Jumbling, "the window does not follow the host after the drop");
            Equal(life.Reason(SessionLifecycle.New, null), null);
        }
        // Words that were typed and not entered: those that the solver agreed to lose are not asked about again, and others are.
        // A word that took the place of one is another, also under the same name.
        foreach (string more in new[] { "", "Macro: two", "Core: one" })
        {
            (_, K2ResumeHost host, SessionLifecycle life) = K2ResumeOpen(); var typed = new List<Loss> { new("Core: one", Of: "word[1]") }; life.Drops = () => typed;
            Equal(K2ResumeRun(life), new SolveCall(SolveEnd.Asked)); Equal(host.Begun.Count, 0); Equal(life.Run(SessionLifecycle.Resume, SessionLifecycle.ConfirmArgument, K2P2Press), new SolveCall(SolveEnd.Opens));
            if (more == "Core: one") typed[0] = new(more, Of: "word[2]"); else if (more != "") typed.Add(new(more)); host.Stands = true; Equal(K2LastSteps(life), new SolveCall(more != "" ? SolveEnd.Asked : SolveEnd.Switched));
            if (more != "") { Check(life.Question!.Lines.Any(line => line.EndsWith(more, StringComparison.Ordinal)), "the new word is not named"); Equal(life.Run(SessionLifecycle.Resume, SessionLifecycle.ConfirmArgument, K2P2Press), new SolveCall(SolveEnd.Switched)); }
            Equal((life.Open.Folder, host.Begun.Count), (K2ResumeTwo, 1));
        }
    }

    // The window's texts while a long act keeps one of them back.
    private sealed class K2ResumeKept(ISolveTexts of) : ISolveTexts
    {
        public string? Waits { get; set; } = "the file is still at work";
        public SolveReading Read() => of.Read() with { Refused = Waits };
        public string? Choose(bool save, IReadOnlyList<HeldDocument> texts, UserEvent? asked) => of.Choose(save, texts, asked);
    }

    // Never: a text that the solver agreed to lose goes before the other solve stands, for a solve that does not open or is stopped.
    private static void K2ResumeATextGoesOnceTheSolveStands()
    {
        static (K2P2Window Window, K2ResumeHost Host, SessionLifecycle Life, string Id) agreed()
        {
            (K2P2Window window, K2ResumeHost host, SessionLifecycle life) = K2ResumeOpen(); string id = window.Text("let a = 1;");
            Equal(K2ResumeRun(life), new SolveCall(SolveEnd.Asked)); Equal(host.Begun.Count, 0); Equal(life.Run(SessionLifecycle.Resume, SessionLifecycle.ConfirmArgument, K2P2Press), new SolveCall(SolveEnd.Opens));
            Equal((K2LastSteps(life), window.Closes, host.Begun.Count), (null, 0, 1), "the text goes while the solve is read"); return (window, host, life, id);
        }
        var (window, host, life, id) = agreed(); host.Stands = true; Equal(K2LastSteps(life), new SolveCall(SolveEnd.Switched)); Equal((window.Closes, life.Open.Folder), (1, K2ResumeTwo));
        (window, host, life, id) = agreed(); host.Ends = "KN7:cancelled.by_user: the opening was stopped"; Equal(K2LastSteps(life)?.End, SolveEnd.Refused); Equal((window.Closes, window.Docs.Texts, life.Open.Folder), (0, "let a = 1;", @"C:\solves\one"), "a stop or a refusal takes the text");
        // It stands, and the host refuses to switch to it: its journal changed since.
        (window, host, life, id) = agreed(); host.Changes = "KN5:stale.session: the journal changed while it was being opened"; host.Stands = true; Equal(K2LastSteps(life), new SolveCall(SolveEnd.Refused, "the journal changed while it was being opened")); Equal((window.Closes, window.Docs.Texts, life.Open.Folder), (0, "let a = 1;", @"C:\solves\one"), "a take-over that is refused takes the text");
        // The text went on meanwhile: it is another one than the solver agreed to lose, and they are told why they are asked again.
        (window, host, life, id) = agreed(); window.Docs.Put(id, "let a = 2;"); host.Stands = true; Equal(K2LastSteps(life), new SolveCall(SolveEnd.Asked, SolveTexts.Stale)); Equal((window.Closes, life.Question!.Texts[0].Text), (0, "let a = 2;"));
        Equal(life.Run(SessionLifecycle.Resume, SessionLifecycle.ConfirmArgument, K2P2Press), new SolveCall(SolveEnd.Switched)); Equal((window.Closes, life.Open.Folder, host.Begun.Count), (1, K2ResumeTwo, 1));
        // The yes at the take-over, to a text that came or went on meanwhile, gives no more up than the one before the opening.
        foreach (bool came in new[] { true, false })
        {
            if (came) { (window, host, life) = K2ResumeOpen(); K2ResumeRun(life); id = window.Text("let a = 2;"); } else { (window, host, life, id) = agreed(); window.Docs.Put(id, "let a = 2;"); }
            host.Stands = true; Equal(K2LastSteps(life)?.End, SolveEnd.Asked); host.Changes = "KN5:stale.session: the journal changed while it was being opened";
            Equal(life.Run(SessionLifecycle.Resume, SessionLifecycle.ConfirmArgument, K2P2Press).End, SolveEnd.Refused); Equal((window.Closes, window.Docs.Texts, life.Open.Folder), (0, "let a = 2;", @"C:\solves\one"), "the yes at the take-over takes the text before the host was asked");
        }
        // A long act keeps a text back: the other solve waits for its end, and nothing is closed or dropped before.
        (window, host, life, id) = agreed(); var kept = new K2ResumeKept(window.Docs.Solve); life.Texts = () => kept; host.Stands = true; Equal((K2LastSteps(life), window.Closes, host.Dropped.Count, life.Opening?.Job), (null, 0, 0, host.Live)); kept.Waits = null; Equal(K2LastSteps(life), new SolveCall(SolveEnd.Switched)); Equal(window.Closes, 1);
        // It was closed meanwhile: nothing is asked about it.
        (window, host, life, id) = agreed(); Equal(window.Docs.Run("file.document.close", id + ":discard"), null); int closed = window.Closes; host.Stands = true; Equal(K2LastSteps(life), new SolveCall(SolveEnd.Switched)); Equal(window.Closes, closed);
    }

    private static void K2ResumeThatFailsChangesNothing()
    {
        (_, K2ResumeHost host, SessionLifecycle life) = K2ResumeOpen(); int changed = 0; life.Changed = () => changed++;
        host.Refuses = "KN4:busy.session_locked: the session is open elsewhere"; Equal(K2ResumeRun(life), new SolveCall(SolveEnd.Refused, "the session is open elsewhere")); host.Refuses = null;
        foreach (var (why, words) in new[] { ("KN7:cancelled.by_user: the opening was stopped", "the opening was stopped"), ("KN4:corrupt.journal: it does not read, recovery folder C:\\solves\\one\\recovery-7", "it does not read, recovery folder C:\\solves\\one\\recovery-7") })
        {
            Equal(K2ResumeRun(life).End, SolveEnd.Opens); Equal(K2LastSteps(life), null); host.Ends = why;
            Equal(K2LastSteps(life, 100), new SolveCall(SolveEnd.Refused, words)); Equal((life.Open.Folder, life.Opening, life.Question, host.Live), (@"C:\solves\one", null, null, 0ul));
            Equal((life.Reason(SessionLifecycle.New, null), changed), (null, 0), "the solver cannot go on");
        }
        Equal(life.Recovery, @"C:\solves\one\recovery-7");
    }

    private static void K2ResumeReadsTheHostsJobs()
    {
        const string jobs = """{"version":1,"jobs":[{"owner":"session","job":7,"state":"running","progress":null},{"owner":"opening","job":7,"state":"STATE","progress":PROGRESS}]}""";
        string With(string state, string progress) => jobs.Replace("STATE", state, StringComparison.Ordinal).Replace("PROGRESS", progress, StringComparison.Ordinal);
        Equal(SessionLifecycle.ReadCourse(With("running", "null"), 7), (false, 0ul, 0ul)); Equal(SessionLifecycle.ReadCourse(With("running", """{"done":3,"total":9}"""), 7), (false, 3ul, 9ul));
        Equal(SessionLifecycle.ReadCourse(With("waiting", """{"done":9,"total":9}"""), 7), (true, 9ul, 9ul)); Equal(SessionLifecycle.ReadCourse(With("running", "null"), 8), null);
        Check(Repo("renderer/bridge/host/src/results.rs").Contains("""("state", text(Some(if self.running { "running" } else { "waiting" }))),""", StringComparison.Ordinal), "the host names the states of a job otherwise");
        K2P4InOrder(Repo(K2P2Source + "ShellAdapters.Lifecycle.cs"), "the window looks at the job and never waits", "Stands, ulong Done, ulong Total)? At(ulong job)", "_library.Jobs(_host)", "ReadCourse", "public void Drop(ulong job)", "CancelJob(_host, HostLibrary.JobOpening, job, out _)");
    }
}
