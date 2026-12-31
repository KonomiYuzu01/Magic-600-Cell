using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json.Nodes;
using Magic600.Chrome;

// K2 step 5: the solver's own 3D view with stages of the solver's own, the window's half. The answers are the host's own
// (renderer/bridge/host/tests/own_stage.rs, the_windows_tests_read_the_answers_of_this_host).
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2OwnStageTests() => new (string, Action)[]
    {
        (nameof(K2OwnReadsTheHostsAnswers), K2OwnReadsTheHostsAnswers),
        (nameof(K2OwnOpensAsksAndCloses), K2OwnOpensAsksAndCloses),
        (nameof(K2OwnSaysWhyItCannotDraw), K2OwnSaysWhyItCannotDraw),
        (nameof(K2OwnKeepsTheChainsZoom), K2OwnKeepsTheChainsZoom),
        (nameof(K2OwnIsWiredIntoTheWindow), K2OwnIsWiredIntoTheWindow),
    };

    private sealed class OwnHost : IOwnStageHost
    {
        public string? Closed, Refuses, Answer = OwnAnswer("built_in");
        public int Opens, Closes;
        public readonly List<(string, string)> Asked = new();
        public string? OpenOwn() { if (Closed == null) Opens++; return Closed; }
        public void CloseOwn() => Closes++;
        public string? Ask(string name, string text) { Asked.Add((name, text)); return Refuses; }
        public string? State() => Answer;
    }

    private static string OwnAnswer(string name) => JsonNode.Parse(Repo("renderer/bridge/host/tests/data/own-stage-answers.json"))![name]!.ToJsonString();

    private static void K2OwnReadsTheHostsAnswers()
    {
        var host = new OwnHost();
        var view = new OwnStageView();
        Equal(view.Show("a.6cs", "text", host), (string?)null);
        Equal((view.Line, view.Tone), (OwnStageView.BuiltInWords, OwnStageTone.Quiet));
        foreach (var (name, tone, words) in new[]
        {
            ("shown", OwnStageTone.Quiet, "Your view is drawn by"), ("compiling", OwnStageTone.Busy, "is being compiled"),
            ("refused", OwnStageTone.Warning, "broken.6cs, line "), ("compile_failed", OwnStageTone.Warning, "refused"),
            ("over", OwnStageTone.Warning, "built-in picture"),
        })
        {
            host.Answer = OwnAnswer(name);
            view.Follow(host);
            string? said = name is "shown" or "over" ? view.State?.Drawn?.State : view.State?.Asked?.State;
            Check(said == name, $"{name}: read as {said}");
            Check(view.Tone == tone && view.Line.Contains(words, StringComparison.Ordinal), $"{name}: {view.Tone}, {view.Line}");
        }
        // A refusal and a stop stand side by side, each with its name.
        Check(view.Line.Contains("refused") && view.Line.Contains("Stopped 01_hopf_rings.6cs"), view.Line);
        host.Answer = OwnAnswer("shown");
        view.Follow(host);
        Check(view.State is { Map: "01_hopf_rings.6cs", Colour: "05_cap_shell_colours.6cs" }, "the two stages of the view");
        host.Answer = OwnAnswer("compile_failed");
        view.Follow(host);
        Check(view.Detail?.Contains("X1234") == true && !view.Line.Contains("X1234"), "the compiler's words belong in the detail");
        foreach (string? bad in new[] { null, "", "[]", "{}", "{\"open\":1}" })
        {
            host.Answer = bad;
            view.Follow(host);
            Equal((view.Line, view.Tone), (OwnStageView.UnreadWords, OwnStageTone.Warning));
        }
    }

    private static void K2OwnOpensAsksAndCloses()
    {
        var host = new OwnHost { Closed = "no" };
        var view = new OwnStageView();
        int changes = 0;
        view.Changed += () => changes++;
        Equal(view.Show("a.6cs", "text", host), "no");
        Check(!view.IsOpen && host.Asked.Count == 0 && view.Line == "" && changes == 0, "a view that did not open asked for a stage");
        host.Closed = null;
        view.Show("a.6cs", "text", host);
        view.Show("b.6cs", "more", host);
        Check(host.Opens == 1 && host.Asked.SequenceEqual(new[] { ("a.6cs", "text"), ("b.6cs", "more") }), "one view, two requests");
        changes = 0;
        for (int step = 0; step < 5; step++) view.Follow(host);
        Equal(changes, 0);
        host.Refuses = "why";
        Equal(view.Show("c.6cs", "x", host), "why");
        Equal((view.Line, view.Tone), ("why", OwnStageTone.Warning));
        view.Close(host);
        view.Close(host);
        Check(host.Closes == 1 && !view.IsOpen && view.State == null && view.Line == "", "a closed view keeps something");
        // Nothing of the solve before it is left when it opens again.
        host.Refuses = null;
        int before = view.Openings;
        view.Show("d.6cs", "x", host);
        Equal(view.Line, OwnStageView.BuiltInWords);
        Check(view.Openings == before + 1, "what was sent to the earlier opening counts for the new one");
        // The host closed it with its solve: the pane goes, and nothing more is asked of the host.
        (host.Answer, int closes) = (OwnAnswer("built_in").Replace("\"open\":true", "\"open\":false"), host.Closes);
        view.Follow(host);
        Check(!view.IsOpen && view.State == null && !view.CanDraw && host.Closes == closes, "the view outlives the host's");
    }

    private static void K2OwnSaysWhyItCannotDraw()
    {
        var host = new OwnHost();
        var view = new OwnStageView();
        view.Show("a.6cs", "text", host);
        Check(view.CanDraw, "an open view with room draws");
        // Where the core draws nothing the window stays whole: an opening there shows what lies behind the window.
        PaneRect? stage = new PaneRect(3, 4, 50, 60);
        Equal(view.Opening(stage), stage);
        view.SetRoom(false, true);
        Equal((view.CanDraw, view.Line), (false, OwnStageView.NoSlotWords));
        Equal(view.Opening(stage), (PaneRect?)null, "a hole without a pane slot");
        view.SetRoom(true, false);
        Equal((view.CanDraw, view.Line), (false, OwnStageView.NoRoomWords));
        Equal(view.Opening(stage), (PaneRect?)null, "a hole beside or over the other panes");
        view.SetRoom(true, true);
        Equal((view.CanDraw, view.Line), (true, OwnStageView.BuiltInWords));
        Equal((view.Opening(stage), view.Opening(null)), (stage, (PaneRect?)null));
    }

    // The own view has the chain's layout whatever Global draws: the ring sheet's zoom, which fits Global's pane, is not its own.
    private static void K2OwnKeepsTheChainsZoom()
    {
        const double opening = 1.15, wheel = 1.6;
        foreach (double? sheet in new double?[] { null, 0.5, 1.0, 2.4 })
        {
            double sent = JumbleViews.OpeningZoom(opening, sheet) * wheel;
            Check(Math.Abs(JumbleViews.ChainZoom(sent, opening, sheet) - opening * wheel) < 1e-9, $"sheet {sheet}: {JumbleViews.ChainZoom(sent, opening, sheet)}");
        }
        string own = Repo("renderer/shell/project/ShellAdapters.Own.cs");
        Check(own.Contains("D02.ShellShape.ChainShape(HostLibrary.View)") && !own.Contains("SentShape("), "the own view is sent Global's zoom as it is");
    }

    private static void K2OwnIsWiredIntoTheWindow()
    {
        string shell = Repo("renderer/shell/project/Shell.cs"), panes = Repo("renderer/shell/project/HostPanes.cs"), own = Repo("renderer/shell/project/ShellAdapters.Own.cs");
        Check(panes.IndexOf("SeatPast();", StringComparison.Ordinal) is >= 0 and var past && past < panes.IndexOf("SeatOwn();", StringComparison.Ordinal), "the own view takes the pane after all others");
        Check(shell.IndexOf("FollowOwnView(library);", StringComparison.Ordinal) < shell.IndexOf("library.Frame(_host, out var frame)", StringComparison.Ordinal), "the camera comes before the frame");
        Check(Repo("renderer/shell/project/HostLibrary.cs").Contains("BindStages(host, stages);"), "the core's calls reach the host");
        Check(own.Contains("seat.Feed.Closed += Close;"), "the view closes with its solve");
        string clear = Repo("renderer/shell/project/ShellAdapters.Lifecycle.cs");
        Check(clear.IndexOf("Services.Switched();", StringComparison.Ordinal) is >= 0 and var switched
            && clear.IndexOf("ShellAdapters.Own.Close();", switched, StringComparison.Ordinal) > switched, "the view outlives a switch of the solve");
        Check(Repo("tools/looklab/app/Chrome/Ui/OwnStagePanel.cs").Contains("_view.Opening(StageRect())"), "the pane opens the window by a rule of its own");
        Check(Repo("renderer/shell/project/HostPanes.cs").Contains("else if (ShellAdapters.Own.StageRect() is not null) ShellAdapters.Own.View.SetRoom(true, false);"),
            "the pane opens the window while Global is hidden and the core draws nothing");
        // A stage goes into the own view and into no other: the window has no call that takes a view.
        Check(!Repo("renderer/shell/project/HostLibrary.Own.cs").Contains("ulong view"), "a stage call takes a view");
    }
}
