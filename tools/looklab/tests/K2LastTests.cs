using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;

// K2 gap package 18, part 3: the plain start of the program opens the solve that stood open last (SessionLifecycle.Step). The host
// here gives the answers of the real one, which renderer/bridge/host/tests/last/mod.rs holds to what must never happen.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2LastTests() => new (string, Action)[]
    {
        ("K2LastAPlainStartOpensTheLastSolve", K2LastAPlainStartOpensTheLastSolve),
        ("K2LastEveryOtherStartAsksForNone", K2LastEveryOtherStartAsksForNone),
        ("K2LastWhatDoesNotOpenIsSaidOverTheList", K2LastWhatDoesNotOpenIsSaidOverTheList),
        ("K2LastAPressStopsTheOpening", K2LastAPressStopsTheOpening),
        ("K2LastNoSolveIsTheStartAsBefore", K2LastNoSolveIsTheStartAsBefore),
        ("K2LastTheListSaysWhyItIsThere", K2LastTheListSaysWhyItIsThere),
        ("K2LastTheWindowDrawsFirstAndLogsNoReason", K2LastTheWindowDrawsFirstAndLogsNoReason),
    };

    private const string K2LastName = "0123abcd0123abcd0123abcd0123abcd0123abcd0123abcd0123abcd0123abcd", K2LastFolder = @"C:\solves\" + K2LastName;

    private sealed class K2LastHost : ISolveHost
    {
        public readonly K2P2Host Real = new(); public readonly List<string> Asked = new();
        public string? Name = K2LastName, Refuses, Ends; public bool Stands; public int Looks;
        public bool Is(object? library, IntPtr handle) => Real.Is(library, handle);
        public (bool Taken, string Answer, string Why) Lifecycle(string request) => Real.Lifecycle(request);
        public (ulong Job, string? Answer, string? Why) Begin(string request)
        {
            Asked.Add(request);
            return Refuses is { } why ? (0, null, why) : Name == null ? (0, """{"last":null}""", null) : (9, $$"""{"last":"{{Name}}"}""", null);
        }
        public (string? Answer, string? Why) Take(ulong job, string? givesUp)
        {
            Equal((job, Ends), (9ul, (string?)null), "an opening that ended is asked for again"); Looks++;
            if (Refuses is { } why) { Ends = why; return (null, why); }
            if (!Stands) return (null, null);
            Real.Opens(K2LastFolder, "s9"); Ends = "taken";
            return (Real.Lifecycle("{}").Answer, null);
        }
    }

    // A plain start, as LifecycleAdapter.Start makes one: a window that may have a practice copy beside it, and names no session.
    private static (K2LastHost Host, SessionLifecycle Life) K2LastStart(string? menu = @"C:\menu.json")
    {
        var host = new K2LastHost();
        var life = new SessionLifecycle(host, menu) { Listed = _ => null, Beside = new PracticeWindow(_ => throw new Exception("a copy starts"), _ => throw new Exception("a copy starts")) };
        life.Begins(false, null);
        return (host, life);
    }

    private static SolveCall? K2LastSteps(SessionLifecycle life, int steps = 30)
    {
        SolveCall? came = null;
        for (int n = 0; n < steps; n++) if (life.Step() is { } call) { Equal(came, null, "a start ends twice"); came = call; }
        return came;
    }

    // The request is the one that m6h_lifecycle_start takes, once. The window goes on, says which solve it opens, and takes it over.
    private static void K2LastAPlainStartOpensTheLastSolve()
    {
        (K2LastHost host, SessionLifecycle life) = K2LastStart(); int changed = 0; life.Changed = () => changed++;
        Equal((life.Start(), host.Asked.Count, life.Opening), (null, 0, null), "the solve is opened before a frame stands");
        Equal(K2LastSteps(life), null); Sequence(host.Asked, new[] { """{"row":"session.resume","args":{"last":true,"menu":"C:\\menu.json"}}""" });
        Check(host.Looks is > 0 and < 10, "the opening is asked for " + host.Looks + " times in 30 frames");
        Equal((life.Opening, life.Open.IsOpen, changed), ((9ul, "0123abcd"), false, 0));
        host.Stands = true; host.Real.Notice = null; Equal(K2LastSteps(life), new SolveCall(SolveEnd.Switched));
        Equal((life.Opening, life.Open.Folder, changed), (null, K2LastFolder, 1)); Equal(life.Reason(SessionLifecycle.New, null), null);
        Equal((host.Asked.Count, host.Real.Rows.Count), (1, 0), "the start asks for something else");
    }

    // Never 4: a measured run, a driven one, a start that names its solve, a practice copy's window and one without its menu.
    private static void K2LastEveryOtherStartAsksForNone()
    {
        foreach (string start in new[] { "measured", "watched", "named", "copy", "no menu" })
        {
            var host = new K2LastHost(); (_, SessionLifecycle plain) = K2LastStart();
            var life = new SessionLifecycle(host, start == "no menu" ? null : "menu") { CopyWindow = start == "copy", Beside = start is "measured" or "watched" or "copy" ? null : plain.Beside };
            life.Begins(start == "measured", start is "watched" or "no menu" ? null : @"C:\run");
            Equal((K2LastSteps(life, 100), host.Asked.Count, host.Looks, life.Opening), (null, 0, 0, null), start);
        }
        // Beside is the one place that knows a watched window, and it is given before the first step.
        Check(Repo(K2P2Source + "ShellAdapters.Practice.cs").Contains("measured || D02.ShellJumble.Watched || PracticeWindow.Own ? null : _window", StringComparison.Ordinal), "a watched window has a copy beside it");
        Check(Repo(K2P2Source + "ShellAdapters.Lifecycle.cs").Contains("lifecycle.Beside = ShellAdapters.Practice.For(measured);", StringComparison.Ordinal), "the lifecycle does not know a watched window");
    }

    // Never 1 and 2: whatever the host says, at the start or later, the list opens with it once, and the window tries nothing else.
    private static void K2LastWhatDoesNotOpenIsSaidOverTheList()
    {
        foreach (bool late in new[] { false, true })
            foreach (var (why, words) in new[] { ("the program ended while it was being opened, so it is not tried again by itself", ""), ("KN4:busy.session_locked: the session is open elsewhere", "the session is open elsewhere"), ("KN4:corrupt.journal: it does not read (os error 5)", "it does not read") })
            {
                (K2LastHost host, SessionLifecycle life) = K2LastStart();
                if (late) Equal(K2LastSteps(life), null);
                host.Refuses = why; Equal(K2LastSteps(life, 100), new SolveCall(SolveEnd.Listed, "The last solve did not open: " + (words == "" ? why : words)));
                Equal((life.Opening, life.Open.IsOpen, host.Asked.Count, host.Real.Rows.Count, life.Question), (null, false, 1, 0, null), why);
                Equal((life.Reason(SessionLifecycle.New, null), life.Reason(SessionLifecycle.Resume, null)), (null, null), "the solver cannot go on");
            }
    }

    // While it opens, no other solve is made or opened, and a press stops it. The end of the host is the end of it too.
    private static void K2LastAPressStopsTheOpening()
    {
        (K2LastHost host, SessionLifecycle life) = K2LastStart();
        Equal(life.Reason(SessionLifecycle.New, null), SessionLifecycle.OpensLast, "a solve is made before the start asked for the last one");
        life.Step();
        foreach (string row in new[] { SessionLifecycle.New, SessionLifecycle.Resume }) Equal(life.Run(row, null, UserEvent.Key("Enter")), new SolveCall(SolveEnd.Refused, SessionLifecycle.OpensLast));
        Equal(life.Reason(SessionLifecycle.Exit, null), null);
        // The press stops the host's job and follows the host, and the next look at the job hears of it.
        host.Refuses = "KN7:cancelled.by_user: the opening was stopped"; Equal((life.Follow(), life.Opening), (null, (9ul, "0123abcd")));
        Equal(K2LastSteps(life), new SolveCall(SolveEnd.Listed, "The last solve did not open: the opening was stopped"));
        Check(Repo(K2P2Source + "ShellAdapters.Lifecycle.cs").Contains(" line.Pressed += lifecycle.StopOpening;", StringComparison.Ordinal), "a press of the line stops nothing");
        K2P4InOrder(Repo(K2P2Source + "SessionLifecycle.cs").Split("public void StopOpening()")[1], "a press of the line", "host?.Drop(now.Job);", "Follow();");
        (host, life) = K2LastStart(); life.Step(); life.LetGo(); Equal((K2LastSteps(life), host.Looks, life.Opening), (null, 0, null), "the host that ended is asked");
        (host, life) = K2LastStart(); life.LetGo(); Equal((K2LastSteps(life), host.Asked.Count), (null, 0));
    }

    private static void K2LastNoSolveIsTheStartAsBefore()
    {
        (K2LastHost host, SessionLifecycle life) = K2LastStart(); host.Name = null;
        Equal((K2LastSteps(life, 100), life.Opening, host.Looks, host.Asked.Count), (null, null, 0, 1)); Equal(life.Reason(SessionLifecycle.New, null), null);
    }

    // The reason stands over the list until the solver has it look again, whatever the list itself says.
    private static void K2LastTheListSaysWhyItIsThere()
    {
        var list = new SolveFolders(); int changed = 0; list.Changed += () => changed++;
        list.Look(); list.Tell("The last solve did not open: why"); Equal((list.State, changed), ("The last solve did not open: why\n" + SolveFolders.Looking, 2));
        list.Take(K2SolvesPage(list, 1, new[] { K2SolvesEntry("one") })); Equal(list.State, "The last solve did not open: why");
        list.Look(); Equal(list.State, SolveFolders.Looking);
        Equal((SolveFolders.Short(K2LastName), SolveFolders.Short(K2LastName + "-practice-2"), SolveFolders.Short("mine")), ("0123abcd", "0123abcd-practice-2", "mine"));
    }

    // Never 5, as far as the source says it. The reasons may name a folder of the solver's, so none goes into the log.
    private static void K2LastTheWindowDrawsFirstAndLogsNoReason()
    {
        string adapter = Repo(K2P2Source + "ShellAdapters.Lifecycle.cs");
        K2P4InOrder(adapter, "the frame comes first", "private void OpensLast()", "Engine.GetFramesDrawn() == 0", "return;", "lifecycle.Step()");
        string host = Regex.Match(adapter, @"public \(ulong Job, string\? Answer, string\? Why\) Begin\(.*?Take\(ulong job, string\? givesUp\).*?;", RegexOptions.Singleline).Value;
        Check(host.Contains("LifecycleStart", StringComparison.Ordinal) && host.Contains("LifecycleTake", StringComparison.Ordinal) && !Regex.IsMatch(host + adapter.Split("private void OpensLast()")[1].Split("\n    }")[0], "GD\\.|Push|Print"), "a reason goes into the log");
        Check(Regex.IsMatch(adapter, @"ShellAdapters\.Solves\.Show\(\w+\.Words\)"), "the list does not get the reason");
    }
}
