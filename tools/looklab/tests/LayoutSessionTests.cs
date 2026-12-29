using System;
using System.Collections.Generic;
using System.Linq;
using System.IO.Compression;
using System.Text;
using System.Text.Json;
using Magic600.Chrome;
using Magic600.Shell;

internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> HandTests() => new (string, Action)[]
    {
        (nameof(HandOneGesture), HandOneGesture),
        (nameof(HandSkipsWindowChanges), HandSkipsWindowChanges),
        (nameof(HandTurnThenSwitch), HandTurnThenSwitch),
        (nameof(HandMissingParts), HandMissingParts),
        (nameof(HandBothTargets), HandBothTargets),
        (nameof(HandMixedRoll), HandMixedRoll),
        (nameof(HandRestartsAfterPrepared), HandRestartsAfterPrepared),
        (nameof(HandPersonalSettings), HandPersonalSettings),
        (nameof(HandUnavailableTheme), HandUnavailableTheme),
        (nameof(HandRefusedAndSwitched), HandRefusedAndSwitched),
        (nameof(HandWithoutSolve), HandWithoutSolve),
        (nameof(HandTellsAStepFromAnOpening), HandTellsAStepFromAnOpening),
    };

    private static K2C1Window HandWindow(K2C1Host host, Func<bool>? busy = null, Func<bool>? drag = null, bool solve = true, bool safe = false)
    {
        var w = new K2C1Window(host, safe);
        JsonElement? Page() => JsonSerializer.SerializeToElement(new
        {
            at = host.At, steps = Enumerable.Range(1, host.Steps.Count - 1).Select(i => host.Hand.GetValueOrDefault(i)).ToArray()
        });
        w.Overlay.BindLayouts(() => solve, Page, busy ?? (() => false), drag ?? (() => false), id => id != "gone");
        w.Overlay.LayoutInput(UserEvent.Click("layout"));
        return w;
    }

    private static void HandOneGesture()
    {
        bool down = true;
        var host = new K2C1Host();
        var w = HandWindow(host, drag: () => down);
        for (int i = 1; i <= 12; i++) { w.Tune(a => a.SetDisplayScale(1 + i / 100.0)); w.Frame(); }
        Equal(host.At, 0);
        down = false; w.Frame(); w.Frame();
        Equal(host.At, 1, "a drag needs one durable step");
        w.Press(K2C1Undo); Equal(w.Look.DisplayScale, 1.0);
        w.Press(K2C1Redo); Equal(w.Look.DisplayScale, 1.12);
        w.Arrange(.6); w.Frame();
        Console.WriteLine($"Layout payloads: scale {host.Hand[1].Length}, divider {host.Hand[2].Length}");
        Check(host.Hand.Values.All(s => s.Length <= 512), "an ordinary step is too large");
    }

    private static void HandSkipsWindowChanges()
    {
        var host = new K2C1Host();
        var w = HandWindow(host);
        w.Model.Itself(() => w.Model.ToggleDock(DockSide.Right, "history")); w.Tracker.Record();
        w.Model.Bring("editor"); w.Tracker.Record(); w.Frame();
        Equal((w.Cursor, host.At), (0, 0), "automatic folds or Bring were recorded");
        w.Model.ToggleDock(DockSide.Left, "scripts"); w.Tracker.Record(); w.Frame();
        Equal(host.At, 1);
        var opened = HandWindow(host.Reopened());
        Equal(opened.Model.Docks[DockSide.Left].Open, "scripts");
        Check(!opened.Model.IsOpen("editor"), "Bring leaked into the next step");
    }

    private static void HandTurnThenSwitch()
    {
        bool busy = true;
        var host = new K2C1Host();
        var w = HandWindow(host, () => busy);
        w.Arrange(.6); w.Frame(); Equal(host.At, 0);
        busy = false; w.Frame(); Equal(host.At, 1, "the pending edit never followed the turn");
        busy = true; w.Arrange(.7); w.Switch(); busy = false; w.Frame();
        Equal((host.At, w.Cursor, w.Model.PairRatio), (0, 0, .5), "a pending edit crossed the switch");
    }

    private static void HandMissingParts()
    {
        var host = new K2C1Host();
        var w = HandWindow(host);
        w.Model.AddDockPanel(DockSide.Left, "missing");
        w.Model.ToggleDock(DockSide.Left, "missing");
        w.Model.Drop("gone", FrameModel.Pair, DropZone.Right);
        w.Arrange(.65); w.Frame();
        var opened = HandWindow(host.Reopened());
        opened.Frame(); opened.Frame();
        Equal(opened.Said.Count(s => s.Warns), 1, "one fallback warning");
        Equal(opened.Model.PairRatio, .65);
        Check(!opened.Model.IsOpen("gone"), "an unavailable view came back");
        Equal(host.At, 1, "fallback made a step");
    }

    private static void HandBothTargets()
    {
        var host = new K2C1Host { Safe = true };
        var w = HandWindow(host, safe: true);
        w.Tune(a => a.SetDensity("comfortable")); w.Frame();
        w.Arrange(.65); w.Frame();
        w.Press(K2C1Undo);
        var opened = HandWindow(host.Reopened(), safe: true);
        Equal((opened.Look.Density, opened.Cursor, opened.Steps.Length), ("comfortable", 1, 3));
        opened.Press(K2C1Redo); Equal(opened.Model.PairRatio, .65);
        opened.Press(K2C1Roll, "0"); Equal((host.At, opened.Look.Density), (0, "compact"));
        opened.Press(K2C1Roll, "2"); Equal((host.At, opened.Look.Density), (2, "comfortable"));
        opened.Switch(); Equal((opened.Look.Density, opened.Cursor), ("compact", 0));
    }

    private static void HandMixedRoll()
    {
        var host = new K2C1Host();
        var w = HandWindow(host);
        w.Arrange(.6); w.Frame(); w.Script(K2C1Studio); w.Apply(); w.Frame();
        w.Arrange(.7); w.Frame(); Equal((host.At, w.Cursor), (3, 3));
        w.Press(K2C1Roll, "0"); Equal((host.At, w.Shows), (0, K2C1Shipped));
        w.Press(K2C1Roll, "3"); Equal((host.At, w.Shows, w.Model.PairRatio), (3, K2C1InStudio, .7));
        w = HandWindow(host.Reopened());
        w.Press(K2C1Roll, "0"); Equal((host.At, w.Shows), (0, K2C1Shipped));
        w.Press(K2C1Roll, "3"); Equal((host.At, w.Shows, w.Model.PairRatio), (3, K2C1InStudio, .7));
    }

    // The step before the restart came out of the customisation file and holds no arrangement, so the hand's last one stands.
    private static void HandRestartsAfterPrepared()
    {
        var host = new K2C1Host();
        var w = HandWindow(host);
        w.Arrange(.6); w.Frame(); w.Script(K2C1Studio); w.Apply(); w.Frame();
        Equal((host.At, w.Model.PairRatio), (2, .6));
        w = HandWindow(host.Reopened());
        Equal((host.At, w.Model.PairRatio), (2, .6));
    }

    private static void HandPersonalSettings()
    {
        var host = new K2C1Host();
        string file = host.File.Text;
        var w = HandWindow(host);
        w.Tune(a => a.HighContrast = true); w.Frame(); Equal(host.At, 0);
        w.Tune(a => a.SetDensity("comfortable")); w.Frame(); Equal(host.At, 1);
        w.Press(K2C1Undo); w.Frame(); Check(w.Look.HighContrast, "undo overwrote high contrast");
        var next = HandWindow(host.Reopened());
        next.Press(K2C1Redo);
        Equal((next.Look.HighContrast, next.Look.Density, host.File.Text, next.Keeps!.Writes), (false, "comfortable", file, 0));
        next.Switch(); Equal((next.Look.Density, host.File.Text), ("compact", file));
    }

    private static void HandUnavailableTheme()
    {
        var host = new K2C1Host();
        var w = HandWindow(host);
        w.Tune(a => a.SetDensity("comfortable")); w.Frame();
        byte[] buffer = new byte[65536];
        Check(BrotliDecoder.TryDecompress(Convert.FromBase64String(host.Hand[1]), buffer, out int n), "layout payload");
        var text = Encoding.UTF8.GetString(buffer, 0, n).Replace("theme=graphite", "theme=retired");
        Check(BrotliEncoder.TryCompress(Encoding.UTF8.GetBytes(text), buffer, out n), "test theme");
        host.Hand[1] = Convert.ToBase64String(buffer, 0, n);
        var next = HandWindow(host.Reopened());
        Equal((next.Look.Theme, next.Look.Density), ("graphite", "comfortable"));
        next.Press(K2C1Undo); next.Press(K2C1Redo);
        Equal(next.Said.Count(s => s.Warns), 1);
    }

    private static void HandRefusedAndSwitched()
    {
        var host = new K2C1Host();
        var w = HandWindow(host);
        w.Arrange(.6); w.Frame();
        host.StepFails = "not now";
        w.Press(K2C1Undo); Equal((w.Cursor, w.Model.PairRatio), (1, .6));
        host.StepFails = null;
        host.Place = host.Passed + 1;
        host.Comes = () => { host.Another(null, null, false); host.Receipt(null, null); };
        host.Over = w.Follows;
        w.Arrange(.7); w.Frame();
        Equal(host.Openings, 1);
        Equal(host.Hand.Count, 0, "an edit followed a key into another solve");
    }

    // Run 2: the private record of a unit hears of a density that the solver chose or took back, and of none that a solve brought.
    private static void HandTellsAStepFromAnOpening()
    {
        var host = new K2C1Host();
        var w = HandWindow(host);
        w.Tune(a => a.SetDensity("comfortable")); w.Frame();
        w.Press(K2C1Undo); w.Press(K2C1Redo);
        Sequence(w.Densities, new[] { ("compact", false), ("comfortable", false) });
        w = HandWindow(host.Reopened());
        Sequence(w.Densities, new[] { ("comfortable", true) }, "the stored layout of an opening");
        w.Press(K2C1Undo); Equal(w.Densities[^1], ("compact", false));
        w.Press(K2C1Redo); w.Switch();
        Sequence(w.Densities.Skip(2), new[] { ("comfortable", false), ("compact", true) }, "the solve is left");
        Check(!w.Overlay.TakesUp, "it never ends");
        string chrome = Repo("renderer/shell/project/ShellChrome.cs"), evidence = Repo("renderer/shell/project/Shell.Evidence.cs");
        K2P4InOrder(chrome, "the density", "int dense = Dense();", "int was = dense;", "dense = Dense();", "if (was != dense && !overlay.TakesUp) DensityChanged?.Invoke(was, dense);");
        K2P4InOrder(chrome, "the help card", "helpCard.Open(helpCatalog.Card(resolved)", "HelpOpened?.Invoke(resolved.Id);");
        K2P4InOrder(evidence, "what the record hears", "if (_evidence is not { } library) return;", "library.EvidenceNamed(2, chrome.Frame.OwnHolds(ResearchPane.PaneId) ? 1 : 0, chrome.Frame.Workspace);", "chrome.Frame.WorkspaceSelected += _ => Shown();\n        Shown();", "chrome.HelpOpened = topic => library.EvidenceNamed(1, 0, topic);", "chrome.DensityChanged = (was, now) => library.Evidence(15, was, (ulong)now);");
    }

    private static void HandWithoutSolve()
    {
        var host = new K2C1Host();
        var w = HandWindow(host, solve: false);
        w.Arrange(.65); w.Frame();
        Equal((host.At, w.Cursor), (0, 1));
        w.Press(K2C1Undo); Equal(w.Model.PairRatio, .5);
    }
}
