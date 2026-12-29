using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// K2 pose tree in the window: marked as the program's own view (not a script), pick only inspects, cut history says so,
// and the draft row "Pose tree" takes the selected piece or a typed written name (as O33.C64.d) with optional left/right.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2PoseTreeTests() => new (string, Action)[]
    {
        (nameof(K2PoseTreeMarkedAsProgramViewNotScript), K2PoseTreeMarkedAsProgramViewNotScript),
        (nameof(K2PoseTreePickOnlyInspectsAndNamesPieceHeightVisits), K2PoseTreePickOnlyInspectsAndNamesPieceHeightVisits),
        (nameof(K2PoseTreeCutHistorySaysCutOff), K2PoseTreeCutHistorySaysCutOff),
        (nameof(K2PoseTreeTypedFormAndDraftRow), K2PoseTreeTypedFormAndDraftRow),
        (nameof(K2PoseTreeRepair1WindowTaskFromListedViewJob), K2PoseTreeRepair1WindowTaskFromListedViewJob),
        (nameof(K2PoseTreeRepair2StopNamesOnlyViewJob), K2PoseTreeRepair2StopNamesOnlyViewJob),
        (nameof(K2PoseTreeRepair8RunAgainClosedWhileTreeShown), K2PoseTreeRepair8RunAgainClosedWhileTreeShown),
    };

    private static string K2PoseTreeAnswer(string entry = "O33.C64.d (left)", string coverage = "null", string? extraMark = null)
    {
        var marks = new List<string>
        {
            "[0,0.2,0.1,1,\"text.dim\",\"admissible\",null,\"a1b2c3d4\"]",
            "[1,0.8,0.9,3,\"accent.strong\",\"admissible\",null,\"deadbeef\"]",
        };
        if (extraMark != null) marks.Add(extraMark);
        return $$$"""{"version":1,"module":"pose_tree","entry":"{{{entry}}}","author":"program","source":"e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855","layout":"xy","sheet":[1200,800],"cell":null,"rows":{{{marks.Count}}},"marks":[{{{string.Join(",", marks)}}}],"edges":[[0,1]],"columns":null,"cells":[],"unplaced_rows":[],"unplaced_edges":[],"coverage":{{{coverage}}},"legend":{"value":"h","cuts":["2","4"],"ink":["text.dim","border.strong","accent.strong"],"size":"visits","radii":["2","4"]}}""";
    }

    private static string K2PoseTreeState(int generation = 1, string? stale = null, string status = "completed", string? detail = null, string asks = "null")
    {
        static string S(string? text) => text == null ? "null" : $"\"{text}\"";
        string view = status == "completed" ? "drawn" : "none";
        return $$"""{"version":1,"change":9,"run":{"job":42,"row":"jumble.pose_tree","status":"{{status}}","view":"{{view}}","code":null,"detail":{{S(detail)}}},"drawing":{{(generation == 0 ? "null" : $$"""{"generation":{{generation}},"row":"jumble.pose_tree","stale":{{S(stale)}},"takes":null}""")}},"asks":{{asks}},"again":null}""";
    }

    private static void K2PoseTreeMarkedAsProgramViewNotScript()
    {
        OwnView view = K2V1View(K2PoseTreeAnswer(), K2PoseTreeState());
        Check(view.Drawing!.ProgramView, "pose tree drawing must be marked as a program view");
        Equal(view.Drawing.Author, OwnView.ProgramAuthor);
        Equal(view.Drawing.Name, "Pose tree · O33.C64.d (left)");
        Check(view.Says().Any(one => one.Kind == "info" && one.Text.Contains("Program view", StringComparison.Ordinal) && one.Text.Contains("not a script", StringComparison.Ordinal)),
            "panel must say it is the program's own view and not a script");
        Equal(view.Again, null, "script Run again must be disabled for a program view");
        Check(view.NoInput != null && view.NoInput.Contains("not a script", StringComparison.Ordinal), "marked-row script input must be refused for a program view");
        Equal(OwnView.Name(OwnView.PoseTreeRow), "Pose tree");
        // Running state uses "Pose tree" and exposes view:42 for Host job cancel.
        view.Read(K2PoseTreeState(1, status: "running"), _ => K2PoseTreeAnswer());
        Check(view.Busy, "pose tree running must be Busy");
        Check(K2V1Said(view, "busy").StartsWith("Pose tree is running", StringComparison.Ordinal), "busy text must name Pose tree");
    }

    private static void K2PoseTreePickOnlyInspectsAndNamesPieceHeightVisits()
    {
        string answer = K2PoseTreeAnswer();
        OwnView view = K2V1View(answer, K2PoseTreeState(asks: K2ClickAsks(11)));
        view.Clicked(1, null);
        // Clicking a mark focuses it for inspection, never offers it to a waiting script and never marks rows.
        Check(view.Press(480, 40, false), "second mark hit");
        Equal(view.Focus, 1);
        Equal(view.Gift, null, "picking a pose tree mark must only inspect, never send a script input");
        view.Press(480, 40, true);
        Equal(view.Marked.Count, 0, "Ctrl+click must not mark rows on a program view");
        view.Key("Space", false, false);
        view.Key("Left", true, false);
        view.Key("Enter", false, false);
        view.DragBand(0, 0); view.DragBand(600, 400); view.EndBand();
        Equal(view.Marked.Count, 0, "keys and box drag must not mark rows on a program view");
        Equal(view.Gift, null, "Enter must not offer a gift on a program view");

        // Details of a picked pose tree mark name its piece, height and visits, and say Program view (not a script).
        view.Key("End", false, false);
        string pick = """{"version":1,"generation":1,"row":1,"target":{"kind":"piece","id":4021},"piece_name":"O33.C64.d","status":null,"label":"deadbeef","fields":[["h","2"],["name","deadbeef"],["piece","[4021]"],["visits","3"],["x","2"]],"source":null,"attribution":"missing","stale":null}""";
        IReadOnlyList<string> lines = view.Details(pick);
        string joined = string.Join("\n", lines);
        Check(joined.Contains("O33.C64.d", StringComparison.Ordinal), "mark details must name written piece: " + joined);
        Check(joined.Contains("h = 2", StringComparison.Ordinal) || joined.Contains("height 2", StringComparison.Ordinal), "mark details must name height: " + joined);
        Check(joined.Contains("visits = 3", StringComparison.Ordinal) || joined.Contains("visits 3", StringComparison.Ordinal), "mark details must name visits: " + joined);
        Check(joined.Contains("Program view", StringComparison.Ordinal), "mark details must mark program view: " + joined);
        Check(!joined.Contains("Drawn by line", StringComparison.Ordinal), "program view must not claim script source line: " + joined);
    }

    private static void K2PoseTreeCutHistorySaysCutOff()
    {
        string cutMark = "[2,0.2,0.1,null,null,\"incomplete\",0,\"earlier_1_turns_omitted\"]";
        string cov = """{"incomplete":1,"stated":"Showing the last 4095 of 4096 turns since Jumble was switched on."}""";
        OwnView view = K2V1View(K2PoseTreeAnswer(coverage: cov, extraMark: cutMark), K2PoseTreeState());
        string cut = K2V1Said(view, "cut");
        Check(cut.Contains("Cut off:", StringComparison.Ordinal) && cut.Contains("4095", StringComparison.Ordinal) && cut.Contains("4096", StringComparison.Ordinal),
            "cut history must say Cut off with turn counts: " + cut);
        Check(view.Drawing!.Notes.Any(n => n.Contains("wider square", StringComparison.Ordinal)), "cut end mark note missing");
    }

    private static void K2PoseTreeTypedFormAndDraftRow()
    {
        Equal(OwnView.ParsePoseTreeArgument(null, 4021), ("4021", false, (string?)null), "selected piece left by default");
        Check(OwnView.ParsePoseTreeArgument(null, null).Error != null, "missing piece must say why");
        Equal(OwnView.ParsePoseTreeArgument("right", 4021), ("4021", true, (string?)null), "side alone uses selected piece");
        Equal(OwnView.ParsePoseTreeArgument("O33.C64.d", null), ("O33.C64.d", false, (string?)null), "written name left by default");
        Equal(OwnView.ParsePoseTreeArgument("O33.C64.d right", null), ("O33.C64.d", true, (string?)null), "written name right with space");
        Equal(OwnView.ParsePoseTreeArgument("O33.C64.d:right", null), ("O33.C64.d", true, (string?)null), "written name right with colon");
        Equal(OwnView.ParsePoseTreeArgument("O33.C64.d left", null), ("O33.C64.d", false, (string?)null), "written name left explicit");
        Check(OwnView.ParsePoseTreeArgument("O33.C64.d middle", null).Error != null, "bad side must be refused");

        // Draft row exists in command-rows-d03.json with note <= 30 words and no advice/ranking, and palette resolves it.
        using var d03 = JsonDocument.Parse(Read("data/design/command-rows-d03.json"));
        var row = d03.RootElement.GetProperty("commands").EnumerateArray().FirstOrDefault(r => r.GetProperty("id").GetString() == OwnView.PoseTreeRow);
        Check(row.ValueKind == JsonValueKind.Object, "jumble.pose_tree missing from command-rows-d03.json");
        Equal(row.GetProperty("label").GetString(), "Pose tree");
        string note = row.GetProperty("note").GetString()!;
        Check(note.Split(' ', StringSplitOptions.RemoveEmptyEntries).Length <= 30, "note exceeds 30 words: " + note);
        Check(note.Contains("Argument: ", StringComparison.Ordinal), "note must state Argument:");

        CommandRegistry registry = CommandRegistry.FromTable(Repo("docs/progress/1.0/command-table.json"));
        registry.AddRows(Read("data/design/command-rows-d03.json"));
        var keymap = Keymap.Load(FileAt("data/design/keymap.json"), registry);
        var palette = new PaletteModel(registry, keymap, (_, _) => null) { Forms = LiveArguments.Form };
        Check(palette.Find("Pose tree").Any(r => r.Command == OwnView.PoseTreeRow && r.Argument == null), "bare Pose tree in palette");
        TypedCall? typed = CallLine.Read("> jumble.pose_tree O33.C64.d right", registry);
        Equal((typed?.Command, typed?.Argument), (OwnView.PoseTreeRow, "O33.C64.d right"), "typed form parses written name and side");

        // Shell adapter wires OwnView.PoseTreeRow to HostLibrary.OwnViewPoseTree and stops view jobs.
        string adapter = Repo("renderer/shell/project/ShellAdapters.Views.cs");
        Check(adapter.Contains("OwnView.PoseTreeRow", StringComparison.Ordinal) && adapter.Contains("OwnViewPoseTree", StringComparison.Ordinal),
            "ViewsAdapter must wire PoseTreeRow to OwnViewPoseTree");
    }

    private static void K2PoseTreeRepair1WindowTaskFromListedViewJob()
    {
        // Window SessionJobs follows a listed "view" pose-tree job through ViewEnd/OfView to Ok, Failed, Cancelled (never Unknown).
        string hostLib = Repo("renderer/bridge/host/src/lib.rs");
        string viewResultBody = hostLib.Substring(hostLib.IndexOf("pub unsafe extern \"C\" fn m6h_view_result(", StringComparison.Ordinal), 800);
        Check(viewResultBody.Contains("trees", StringComparison.Ordinal), "m6h_view_result must answer pose-tree view job tickets");
        static TaskState EndFor(ulong job, uint status, string? refusal)
        {
            var jobs = new SessionJobs(OwnView.Name) { ViewEnd = id => id == job ? SessionJobs.OfView(status, refusal) : null };
            string live = $$"""{"version":1,"jobs":[{"owner":"view","job":{{job}},"command":"view:{{job}}","request":"piece:0:left","row":"jumble.pose_tree","state":"running"}],"results":[]}""";
            string done = """{"version":1,"jobs":[],"results":[]}""";
            jobs.Take(live);
            Equal(jobs.Feedback.Tasks.Single().Name, "Pose tree");
            Equal(jobs.Feedback.Tasks.Single().State, TaskState.Running);
            jobs.Take(done);
            return jobs.Feedback.Tasks.Single().State;
        }
        Equal(EndFor(42, 1, null), TaskState.Ok, "published pose-tree job must end Ok");
        Equal(EndFor(43, 2, """{"code":"KN5:stale.revision_changed","reason":"the tree is of an earlier state; ask again"}"""), TaskState.Failed, "refused pose-tree job must end Failed");
        Equal(EndFor(44, 2, """{"code":"KN7:cancelled.by_user","reason":"cancelled by user"}"""), TaskState.Cancelled, "cancelled pose-tree job must end Cancelled");
    }

    private static void K2PoseTreeRepair2StopNamesOnlyViewJob()
    {
        // With both session job 42 and view job 42 live, stopping a running pose tree must name only "view:42".
        OwnView view = K2V1View(K2PoseTreeAnswer(), K2PoseTreeState(1, status: "running"));
        Equal(view.BusyJob, "view:42", "running pose tree must target view:42 alone");
        var jobs = new SessionJobs(OwnView.Name);
        var stopped = new List<(string Owner, ulong Job)>();
        jobs.Stopping += j => stopped.Add((j.Owner, j.Job));
        jobs.Take("""{"version":1,"jobs":[{"owner":"session","job":42,"command":"c1","request":"r1","row":"tool.plot.draw","state":"running"},{"owner":"view","job":42,"command":"view:42","request":"piece:0:left","row":"jumble.pose_tree","state":"running"}],"results":[]}""");
        SessionJob? target = jobs.Named(view.BusyJob);
        Check(target != null && target.Owner == "view" && target.Job == 42, "Named(BusyJob) must match only the view job");
        jobs.Stop(target!);
        Sequence(stopped, new[] { ("view", 42UL) }, "stopping pose tree must never stop session job 42");
        string adapter = Repo("renderer/shell/project/ShellAdapters.Views.cs");
        Check(adapter.Contains("_view.BusyJob", StringComparison.Ordinal), "ViewsAdapter.Stop must use _view.BusyJob");
    }

    private static void K2PoseTreeRepair8RunAgainClosedWhileTreeShown()
    {
        // When a script ran earlier in the solve and a pose tree is now shown, program.again must be closed with words.
        string stateWithEarlierScript = """{"version":1,"change":12,"run":{"job":42,"row":"jumble.pose_tree","status":"completed","view":"drawn","code":null,"detail":null},"drawing":{"generation":1,"row":"jumble.pose_tree","stale":null,"takes":null},"asks":null,"again":{"row":"tool.look.at","given":[]}}""";
        OwnView view = K2V1View(K2PoseTreeAnswer(), stateWithEarlierScript);
        Equal(view.Last, "tool.look.at");
        Check(view.NoAgain != null && view.NoAgain.Contains("not a script", StringComparison.Ordinal),
            "program.again must be closed with words while a pose tree is shown: " + (view.NoAgain ?? "null"));
        // Once a script drawing is shown again, program.again is open.
        OwnView scriptView = K2V1View(K2V1Answer(new[] { K2V1Mark(0, .5, .5) }), """{"version":1,"change":13,"run":{"job":43,"row":"tool.look.at","status":"completed","view":"drawn","code":null,"detail":null},"drawing":{"generation":2,"row":"tool.look.at","stale":null,"takes":null},"asks":null,"again":{"row":"tool.look.at","given":[]}}""");
        Equal(scriptView.NoAgain, null, "program.again must stay open for a script view");
        string adapter = Repo("renderer/shell/project/ShellAdapters.Views.cs");
        Check(adapter.Contains("_view.NoAgain", StringComparison.Ordinal), "ViewsAdapter must gate program.again on _view.NoAgain");
    }
}
