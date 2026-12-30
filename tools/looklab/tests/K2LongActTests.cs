using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json.Nodes;
using Magic600.Chrome;
using Magic600.Shell;

// K2 faults A-10 and A-11: an act that takes long, the commit of a full mix, its undo or a return over many entries, runs beside
// the frame. What the window must never do meanwhile:
//   1. Send another act that would change the solve, or let one go without a word.
//   2. Say what became of the act before its receipt, or stop, clear or send again what the host still writes.
//   3. Close in the middle, or never.
//   4. Stand without a word of what runs.
// The host's half is held by renderer/bridge/host/tests/long_work.rs.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2LongActTests() => new (string, Action)[]
    {
        ("K2LongActSaysWhatRuns", K2LongActSaysWhatRuns),
        ("K2LongActCommitsAMixOnce", K2LongActCommitsAMixOnce),
        ("K2LongActEndsAsTheHostSays", K2LongActEndsAsTheHostSays),
        ("K2LongActRefusesTheRest", K2LongActRefusesTheRest),
    };

    private static void K2LongActSaysWhatRuns()
    {
        LongAct act = LongAct.Read("""{"done":120,"row":"session.undo","ticket":4,"total":499,"what":"a long undo"}""")!;
        Equal(act, new LongAct("a long undo", 24)); Equal(act.Line, "A long undo is running\u2026 24%"); Equal(act.Closes, "The window closes when a long undo is done");
        // What no worker counts has no number, and what does not run is nothing.
        Equal(LongAct.Read("""{"done":0,"row":"jumble.word.commit","ticket":4,"total":11000,"what":"a long commit"}""")!.Line, "A long commit is running\u2026");
        Equal(LongAct.Read("null"), null); Equal(LongAct.Read("{}"), null);
        // The host's refusal and the window's own are one sentence.
        string keys = Repo("renderer/bridge/host/src/keys.rs");
        Check(keys.Contains("the session is still busy with {}\"", StringComparison.Ordinal) && keys.Contains("\"a long undo\"", StringComparison.Ordinal), "the host says otherwise");
        Equal(ServiceAnswers.Plain(ServiceAnswers.Busy + ": the session is still busy with a long undo"), act.Why);
    }

    // The mix whose commit runs on.
    private static (K2JMixHost Host, SolveMix Mix, SessionLifecycle Life) K2LongActMix()
    {
        (K2JMixHost host, SessionLifecycle life, SolveMix mix, _) = K2JMixBegin(); host.Long = true;
        for (int n = 0; n < 60 && !host.Runs; n++) { mix.Step(); host.Now += .3; host.Frame(); }
        Check(host.Runs && mix.Live, "the commit was not sent: " + mix.At + " " + mix.Why);
        return (host, mix, life);
    }

    private static void K2LongActCommitsAMixOnce()
    {
        var (host, mix, life) = K2LongActMix(); int calls = host.Calls.Count;
        for (int n = 0; n < 40; n++)
        {
            mix.Step(); host.Now += .3; mix.Leave();
            Check(mix.Live && !mix.Stop(), "a commit that the host still writes was given up");
        }
        Check(life.Mixing!.Lines.Contains("Committing; this ends by itself"), "the solver is not told: " + string.Join(" | ", life.Mixing!.Lines));
        host.Ends(); Equal((mix.At, host.Calls.Count), (MixAt.Mixed, calls), mix.Why ?? "");
        mix.Step(); Equal((mix.At, host.Calls.Count(row => row == K2JCommit)), (MixAt.Mixed, 1));
    }

    private static void K2LongActEndsAsTheHostSays()
    {
        // Refused: nothing is mixed, and the host's reason is said.
        var (host, mix, _) = K2LongActMix();
        host.Bends = (_, step) => { foreach (JsonNode? one in step["receipts"]!["receipts"]!.AsArray()) { one!["outcome"] = "refused"; one["message"] = "no room"; } step["state"]!["end"] = null; return step; };
        host.Ends(); Equal(mix.At, MixAt.Failed); Check(mix.Why!.Contains("no room", StringComparison.Ordinal), mix.Why);
        // The receipt comes some frames after the host is free, so the mix does not give up at once.
        (host, mix, _) = K2LongActMix(); host.Ends(receipt: false); mix.Step(); Check(mix.Live, "it did not wait for the receipt"); ((ISessionHost)host).Read();
        for (int n = 0; n < 20 && mix.Live; n++) { host.Now += .3; mix.Step(); }
        Equal(mix.At, MixAt.Mixed, "the host has committed this preview");
        // No receipt, and the host names no commit: nobody knows.
        (host, mix, _) = K2LongActMix(); host.Bends = (_, step) => { step["state"]!["end"] = null; return step; }; host.Ends(receipt: false);
        for (int n = 0; n < 20 && mix.Live; n++) { host.Now += .3; mix.Step(); }
        Equal(mix.At, MixAt.Unknown);
    }

    private static void K2LongActRefusesTheRest()
    {
        string shell = Repo(K2P4Shell + "Shell.cs"), acts = Repo(K2P4Shell + "Shell.Acts.cs"), chrome = Repo(K2P4Shell + "ShellChrome.cs"), services = Repo(K2P4Shell + "ShellAdapters.Services.cs");
        // One place refuses every row that commits, before the row asks the session for anything.
        K2P4InOrder(chrome, "a row", "if ((turns?.Held(command) ?? presses.Old(press)) is { } old)", "if (gated(command, argument) is { } why)", "switch (command)");
        K2P4InOrder(acts, "what is held", "internal string? Held(string row)", "Presses.OfPreview(row)", "command.Kind == \"commit\" ? Busy : null;");
        foreach (string row in new[] { "session.undo", "session.redo", "session.rollback", K2JCommit, "jumble.twist.menu" }) Equal(LabRegistry().Commands[row].Kind, "commit", row);
        // A key goes to the host while an act runs, so that it is refused with a word and does not wait.
        K2P4InOrder(shell, "the keys", "FollowAct(library);", "waiting |= !posted.StaticMotion && _act is null;");
        Equal(System.Text.RegularExpressions.Regex.Matches(shell, @"Refused\(\$""m6h_key_").Count, 2, "a refused key is only in the log");
        K2P4InOrder(services, "a row that runs on", "out var ticket) != HostLibrary.Ok", "if (_runs = ticket != 0)", "Runs(row, ticket);", "return (true, 0, null);");
        // The close waits for the act before it asks for anything, and is begun once more when the act has ended.
        K2P4InOrder(shell.Split("private void BeginClose()")[1], "the close", "EndKeys(durable);", "if (ClosesThen()) return;", "FileDialogs.Leaves(BeginClose)", "_closeBegun = true;");
        K2P4InOrder(acts, "the close after it", "if (act is null && _closesThen)", "_closesThen = false;", "Callable.From(BeginClose).CallDeferred();");
    }
}
