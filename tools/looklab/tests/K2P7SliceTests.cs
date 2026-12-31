using System;
using System.Collections.Generic;
using System.Linq;
using Magic600.Chrome;

// K2 wiring package P7: a turn that was let go, until the host's worker has checked it. The model runs here with the host's
// answers made by the test; that the window asks once a frame is read from its source. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2P7SliceTests() => new (string, Action)[]
    {
        ("K2P7SliceStaysInTheAirUntilItIsJudged", K2P7SliceStaysInTheAirUntilItIsJudged),
        ("K2P7SliceOnlyAYesIsAYes", K2P7SliceOnlyAYesIsAYes),
        ("K2P7SliceABlockedTurnNamesItsPieces", K2P7SliceABlockedTurnNamesItsPieces),
        ("K2P7SliceNoAnswerAfterTheSolverHasGoneOn", K2P7SliceNoAnswerAfterTheSolverHasGoneOn),
        ("K2P7SliceTheNewestWins", K2P7SliceTheNewestWins),
        ("K2P7SliceTheWindowAsksOnceAFrame", K2P7SliceTheWindowAsksOnceAFrame),
    };

    private const string K2P7Pending = """{"status":"pending"}""";

    private static string K2P7Yes(int cap) =>
        $$"""{"status":"ok","admissible":true,"failing_status":null,"letter_cap":{{cap}},"rim_after":{"N_c":2},"floor":0,"delta_N":-4,"delta_u":null}""";

    private static string K2P7No(int cap, string pieces) =>
        $$"""{"status":"ok","admissible":false,"failing_status":"blocked","letter_cap":{{cap}},"rim_after":null,"floor":null,"blocked_by":[{{pieces}}]}""";

    // A solve at revision 300 with cap 150 named: what the window does with the slice, frame by frame.
    private sealed class K2P7Window
    {
        public readonly CutSlice Slice = new();
        public KeptChecks Kept = new(new ReleaseRecord(), 150, 300);
        public string Says = K2P7Pending;
        public readonly List<LetGo> Asked = new();
        public int? Cap = 150;
        public ulong Revision = 300;

        public void LetGo(int item, long now = 1000)
        {
            Slice.Cancel();
            while (Slice.Item != item) Slice.StepItem(1);
            Check(Slice.Press(150, .4), "the turn is not held");
            var twist = Slice.Release()!;
            Slice.Check(Revision, Kept.Release(twist.Item), now);
            Frame();
        }

        public bool Frame() => Slice.Judge(Cap, Revision, Kept, turn => { Asked.Add(turn); return SliceAnswer.Read(Says, turn.Twist.Item); });

        public string Line(long now) => Slice.Line(150, false, true, now);
        public bool Down => Slice is { InAir: null, Checking: null, Ghost: false };
    }

    private static void K2P7SliceStaysInTheAirUntilItIsJudged()
    {
        var window = new K2P7Window();
        window.LetGo(2);
        for (int frame = 0; frame < 3; frame++) Check(!window.Frame() && window.Slice.Ghost && window.Slice.InAir == new NamedTwist(150, 2, .4), "the slice left its place before its verdict");
        Equal((window.Asked.Count, window.Kept.Entries.Count, window.Slice.Refusal), (4, 0, null), "a check that is pending said something");
        Check(!window.Line(1149).Contains("checking", StringComparison.Ordinal), "a short check has no words");
        Check(window.Line(1150).EndsWith(" · checking C151(acb)", StringComparison.Ordinal), "a long check says so: " + window.Line(1150));
        window.Says = K2P7Yes(150);
        Check(window.Frame() && window.Down, "a yes leaves the slice in the air");
        Check(window.Kept.Entries.Single() is CheckRow { Item: 2, Check: { Nc: 2, DeltaN: -4 } } && window.Slice.Refusal == null, "the check is not in the list");
        Check(!window.Line(9000).Contains("checking", StringComparison.Ordinal), "the words stay after the verdict");
        int asked = window.Asked.Count;
        Check(!window.Frame() && window.Asked.Count == asked && window.Kept.Entries.Count == 1, "one release has a second verdict");
    }

    private static void K2P7SliceOnlyAYesIsAYes()
    {
        Equal(SliceAnswer.Read(K2P7Pending, 2).State, SliceState.Pending);
        Check(SliceAnswer.Read(K2P7Yes(150), 2) is { State: SliceState.Checked, Allowed: true, Check: { TwistedCap: 150, Item: 2 } }, "a yes");
        Check(SliceAnswer.Read(K2P7No(150, "7,9"), 2) is { State: SliceState.Checked, Allowed: false }, "a no");
        foreach (string other in new[] { "", "null", "[]", "{}", "{", """{"status":"ok"}""", """{"status":"ok","admissible":null}""", """{"status":"ok","admissible":"true"}""",
            """{"status":"invalid","admissible":true}""", """{"status":"cancelled"}""", """{"status":7,"admissible":true}""", """{"status":"ok","admissible":false,"blocked_by":7}""" })
        {
            Equal(SliceAnswer.Read(other, 2), SliceAnswer.Failed, "read as an answer: " + other);
            var window = new K2P7Window { Says = other };
            window.LetGo(2);
            Equal((window.Down, window.Kept.Entries.Count, window.Kept.Pending, window.Slice.Refusal), (true, 0, null, CutSlice.NoCheck), "a check that failed: " + other);
            Check(window.Line(1000).EndsWith(" · " + CutSlice.NoCheck, StringComparison.Ordinal), "the line does not tell the failure");
        }
        // The check of another cap is no check of this turn.
        var elsewhere = new K2P7Window { Says = K2P7Yes(151) };
        elsewhere.LetGo(2);
        Equal((elsewhere.Down, elsewhere.Kept.Entries.Count, elsewhere.Slice.Refusal), (true, 0, CutSlice.NoCheck), "another cap's check was taken");
    }

    private static void K2P7SliceABlockedTurnNamesItsPieces()
    {
        var window = new K2P7Window { Says = K2P7No(150, "7,1000,9") };
        window.LetGo(2);
        Equal((window.Down, window.Slice.Refusal), (true, "C151(acb) cannot turn: 3 pieces cross the cut."));
        Check(window.Line(1000).EndsWith(" · C151(acb) cannot turn: 3 pieces cross the cut.", StringComparison.Ordinal), window.Line(1000));
        Equal(window.Slice.Crossing, "Pieces that cross the cut: pc0007 pc1000 pc0009");
        Equal(KeptChecks.Cells((CheckRow)window.Kept.Entries.Single())[2], "undefined", "the row of a blocked turn has a number");
        // The refusal is of that state and that cap.
        window.Revision = 301; window.Frame();
        Equal((window.Slice.Crossing, window.Line(1000).Contains("cannot turn", StringComparison.Ordinal)), (null, false), "the refusal stands at another state");
        Check(!window.Slice.Line(151, false).Contains("cannot turn", StringComparison.Ordinal), "the refusal stands at another cap");
        window.Revision = 300; window.Frame();
        Check(!window.Line(1000).Contains("cannot turn", StringComparison.Ordinal), "the refusal comes back");
        window.Says = K2P7No(150, "7"); window.LetGo(2);
        Equal(window.Slice.Refusal, "C151(acb) cannot turn: 1 piece crosses the cut.");
        window.Slice.Forget();
        Equal((window.Slice.Refusal, window.Slice.Crossing, window.Slice.Named), (null, null, (NamedTwist?)null), "another solve reads the refusal");
    }

    private static void K2P7SliceNoAnswerAfterTheSolverHasGoneOn()
    {
        var acts = new (string Name, Action<K2P7Window> Do)[]
        {
            ("the state moved", w => w.Revision = 301),
            ("another cap", w => w.Cap = 151),
            ("Local draws no slice", w => w.Cap = null),
            ("Esc or the lost focus", w => w.Slice.Drop(w.Kept)),
            ("a new press", w => w.Slice.Press(150, .4)),
            ("a new press at a blocked cap", w => w.Slice.Press(150, null)),
            ("another solve", w => w.Slice.Forget()),
            ("a later release of a seat", w => w.Kept.Release(3)),
            ("a list of another state", w => w.Kept = new KeptChecks(new ReleaseRecord(), 150, 300)),
        };
        foreach (string late in new[] { K2P7Yes(150), K2P7No(150, "7"), "" })
            foreach (var (name, act) in acts)
            {
                var window = new K2P7Window();
                window.LetGo(2);
                int asked = window.Asked.Count;
                string? refusal = window.Slice.Refusal;
                act(window);
                if (name == "a new press at a blocked cap") refusal = window.Slice.Refusal;
                window.Says = late;
                window.Frame();
                Equal((window.Asked.Count, window.Slice.Checking, window.Slice.Refusal), (asked, (LetGo?)null, refusal), name + ": the late answer was read");
                Check(!window.Kept.Entries.OfType<CheckRow>().Any(), name + ": the late check is in the list");
                Equal(window.Slice.InAir != null, name == "a new press", name + ": what is in the air");
                // The old state and cap are there again: the answer stays nobody's.
                (window.Cap, window.Revision) = (150, 300);
                window.Frame();
                Check(!window.Kept.Entries.OfType<CheckRow>().Any() && window.Asked.Count == asked, name + ": the answer came back");
            }
        // A key that comes up with no turn under it is no going on: the turn stays in the air and is judged.
        var stray = new K2P7Window();
        stray.LetGo(2);
        Check(stray.Slice.Release() == null && stray.Slice.Checking != null && stray.Slice.InAir != null, "a stray key takes the checked turn down");
        // J-7: a release that was taken back leaves the list as it was, and the next one is no superseding one.
        var back = new K2P7Window();
        back.LetGo(2); back.Slice.Drop(back.Kept);
        Equal(back.Kept.Pending, null, "the release stays pending");
        back.Says = K2P7Yes(150); back.LetGo(3);
        Check(back.Kept.Entries.Single() is CheckRow { Item: 3 }, "the next release folded what was taken back");
        // The host's word that the head is gone is no failure.
        var gone = new CutSlice(); gone.Press(150, .4); gone.Release();
        var kept = new KeptChecks(new ReleaseRecord(), 150, 300); gone.Check(300, kept.Release(1), 0);
        Check(gone.Judge(150, 300, kept, _ => SliceAnswer.Gone) && gone is { InAir: null, Refusal: null } && kept is { Pending: null, Entries.Count: 0 }, "a head that is gone reads as a failure");
    }

    private static void K2P7SliceTheNewestWins()
    {
        var window = new K2P7Window();
        window.LetGo(2);
        window.LetGo(3);
        Equal(window.Slice.InAir, new NamedTwist(150, 3, .4), "the older slice is in the air");
        window.Says = K2P7Yes(150);
        window.Frame();
        Check(window.Asked.Skip(1).All(turn => turn.Twist.Item == 3), "the older turn was asked about again");
        Sequence(window.Kept.Screen(), new[] { "not checked: C151(acb)", "2 | C151(adc) | 2 | 0 | -4 | undefined | undefined" }, "the list of two releases");
    }

    private static void K2P7SliceTheWindowAsksOnceAFrame()
    {
        string slice = Repo("renderer/shell/project/D02/ShellSlice.cs"), chrome = Repo("renderer/shell/project/ShellChrome.cs"), input = Repo("renderer/shell/project/Shell.Input.cs");
        string Part(string from, string to) => slice.Split(from)[1].Split(to)[0];
        Equal(slice.Split("library.SliceCheck(").Length, 2, "the host's check has one caller");
        Check(Part("private static void Judge(", "private static void Drop()").Contains("ShellRaw.On ? null : ShellTurn.Cap, revision, ShellJumble.Host?.Checks,", StringComparison.Ordinal), "the verdict is not judged by what is drawn");
        Check(Part("public static int Apply(", "if (inside != _inside)").Contains("Judge(library, host, revision);", StringComparison.Ordinal), "a frame can leave the slice in the air");
        Check(Part("public static int Apply(", "// The acceptance run").Contains("Model.InAir is { } shown && _previewRow is not null", StringComparison.Ordinal), "the ghost goes before the verdict");
        Check(Part("public static void FocusLost()", "/// <summary>").Contains("Drop();", StringComparison.Ordinal), "the lost focus keeps the check");
        // Letting go names a turn and has it checked. It sends nothing to the session.
        foreach (string sends in new[] { "Invoke", "KeyDown", "KeyPost", "PreviewCommit", "TwistApply" }) Check(!slice.Contains(sends, StringComparison.Ordinal), "the slice sends " + sends);
        int tuning = chrome.IndexOf("else if (Tuning != null && Tuning.Escape()) { }", StringComparison.Ordinal), air = chrome.IndexOf("else if (ShellSlice.Escape()) { }", StringComparison.Ordinal),
            preview = chrome.IndexOf("else if (_preview is { Pending: true }) ExecuteAt(ShellPreview.CancelRow", StringComparison.Ordinal);
        Check(0 < tuning && tuning < air && air < preview, "Esc does not take the slice down before the preview");
        Check(input.Contains("internal bool BeforePreview => D02.ShellSlice.Model.Checking != null || EscOrder.BeforePreview(", StringComparison.Ordinal), "the preview's key takes the Esc of the slice");
    }
}
