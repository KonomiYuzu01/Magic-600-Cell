using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell;

// K2 gap package 11: the mistakes of a script and what a run of it left have their places. The rules are DocumentSet.Rows, FeedbackModel.Texts
// and RunLines, run here against K2P3Host.cs; the window's own part needs Godot and is read from its source. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2ProblemsTests() => new Action[]
    {
        K2ProblemsACorrectedTextHasNone, K2ProblemsAClosedTextTakesItsOwn, K2ProblemsTheNextSolveHasNoneOfThem, K2ProblemsALineIsOfItsText, K2ProblemsTwoTextsOfOneName,
        K2ProblemsOneMistakeIsOneRow, K2ProblemsAPlaceIsNoMistake, K2ProblemsTheProgramsOwnFailureStays, K2ProblemsAnOutputIsPlainText, K2ProblemsALongOutputIsOneWrite,
        K2ProblemsWhatARunSays, K2ProblemsEachEndIsSaidOnce, K2ProblemsRefusedScriptRequestLogsOnce, K2ProblemsTheSampleStays, K2ProblemsTheWindowsOwnPart,
    }.Select(run => (run.Method.Name, run));

    // The window's list beside the session's documents, as DocumentProblems keeps it.
    private sealed class K2Problems
    {
        public readonly K2P3Host Host = new();
        public readonly K2P3Box Box;
        public readonly FeedbackModel Tab = new();
        public int Drawn;
        public K2Problems() { Box = new K2P3Box(Host); Tab.Changed += () => Drawn++; }
        public void Refresh() => Tab.Texts(Host.Set.Rows());
        // The editor's check of the text that its field shows.
        public void Checks(params TextFinding[] found) { Host.Set.Checked(Host.Services.Field.Shows ?? throw new Exception("the field does not say whose text it shows"), found); Refresh(); }
        // The session's compile of a document, at the text that it has now.
        public void Compiles(string id, params string[] problems) { Check(Host.Set.Compiled(Host.Doc(id).Held!, problems, Array.Empty<LogGate>(), null) != null, "the compile of " + id); Refresh(); }
        // The rows from top to bottom as the panel shows them.
        public string Rows => string.Join(" | ", Tab.Shown.Reverse().Select(p => $"{(p.At is { Dim: true } ? "~" : "")}{p.Severity} {p.Source}:{p.Line} {p.Text}"));
    }

    private static readonly TextFinding K2Wrong = new("unknown name `swep`", 2, 5, "LG2:name.unknown");

    // Never 1: once the text is corrected and checked, its mistakes are gone, the editor's and those of a compile before it. Until that check they are
    // dim and say of which check they are.
    private static void K2ProblemsACorrectedTextHasNone()
    {
        var window = new K2Problems(); window.Host.Opened("a.6cs", "one\nswep"); window.Compiles("solves/a.6cs", "unknown name `swep`", "no entry"); window.Checks(K2Wrong);
        Equal(window.Rows, "Error a.6cs:2 unknown name `swep` | Error a.6cs:0 no entry", "what was found");
        window.Box.Type("one\nsweep"); window.Refresh(); Equal(window.Rows, "~Error a.6cs:2 unknown name `swep` · check 1 | ~Error a.6cs:0 no entry · compile 1", "the text changed");
        window.Checks(); Equal(window.Rows, "", "a corrected text keeps a mistake");
        // The next check has another one, and the next compile takes the place of the check of older bytes.
        window.Checks(new TextFinding("a hole", 1, 1)); window.Box.Type("two"); window.Compiles("solves/a.6cs", "no entry"); Equal(window.Rows, "Error a.6cs:0 no entry", "a compile of the new text"); window.Compiles("solves/a.6cs"); Equal(window.Rows, "", "a clean compile");
        // The bytes of before come back before they were checked anew: what was found is of them.
        window.Checks(K2Wrong); window.Box.Type("three"); window.Refresh(); Check(window.Rows.StartsWith("~", StringComparison.Ordinal), "a change is not seen: " + window.Rows); window.Box.Type("two"); window.Refresh(); Equal(window.Rows, "Error a.6cs:2 unknown name `swep`", "the bytes that were checked");
        // A file with the other line end is checked as the field has it, and the finding is of the document's own bytes.
        var other = new K2Problems(); other.Host.Opened("b.6cs", "one\r\nswep"); other.Checks(K2Wrong); Equal(other.Rows, "Error b.6cs:2 unknown name `swep`", "a file with CR LF");
    }

    // Never 1: a closed document takes its rows with it, also when it opens again under its name.
    private static void K2ProblemsAClosedTextTakesItsOwn()
    {
        var window = new K2Problems(); window.Host.Opened("b.6cs", "swep"); window.Checks(new TextFinding("of b", 1, 1)); window.Host.Opened("a.6cs", "one\nswep"); window.Checks(K2Wrong); Problem row = window.Tab.Problems.Single(p => p.Source == "a.6cs");
        Equal(window.Host.Run("file.document.close", "solves/a.6cs"), null); window.Refresh(); Equal(window.Rows, "Error b.6cs:1 of b", "the rows of a closed text, or none of the other one");
        window.Host.Opened("a.6cs", "one\nswep"); window.Refresh(); Equal(window.Rows, "Error b.6cs:1 of b", "the text of the same name has the rows of the closed one"); Check(!window.Host.Set.Documents.Contains(row.At!.Of), "a row of the closed text opens the next one");
    }

    // Never 1: nothing of the solve before is in the next one, and a window without a solve has none.
    private static void K2ProblemsTheNextSolveHasNoneOfThem()
    {
        var window = new K2Problems(); window.Host.Run("file.document.new", "script"); window.Box.Type("swep"); window.Checks(new TextFinding("of the first", 1, 1)); window.Host.Switch("s2"); window.Refresh(); Equal(window.Rows, "", "a row of the solve before");
        window.Host.Run("file.document.new", "script"); window.Refresh(); Equal((window.Host.Set.Active.Id, window.Rows), ("untitled-1", ""), "the next solve's script of the same name"); window.Box.Type("swep"); window.Checks(new TextFinding("of the second", 1, 1)); Equal(window.Rows.Contains("of the second", StringComparison.Ordinal), true);
        window.Host.Feed.End(); window.Host.Services.Settle(); window.Refresh(); Equal(window.Rows, "", "a row without a solve");
    }

    // Never 2: a row knows its document and the bytes that its line is of. After a change the line is not gone to unless the row is dim.
    private static void K2ProblemsALineIsOfItsText()
    {
        var window = new K2Problems(); window.Host.Opened("a.6cs", "one\nswep"); window.Checks(K2Wrong); Problem row = window.Tab.Problems.Single();
        Equal((row.At!.Of, row.Lands, row.At.Column, row.At.Dim, row.At.Code), (window.Host.Doc("solves/a.6cs"), 2, 5, false, "LG2:name.unknown"), "where the row leads");
        // Pressed before the list followed the change: the document opens and the caret stays.
        window.Box.Type("another\nfirst\nline"); Equal(row.Lands, 0, "a line of a text that changed since, without the dim mark");
        window.Refresh(); Problem dim = window.Tab.Problems.Single(); Equal((dim.Lands, dim.At!.Dim, dim.Text.EndsWith("· check 1", StringComparison.Ordinal)), (2, true, true), "a dim row");
        // Another document is shown: the row is still of the first one, and its text did not change.
        window.Checks(K2Wrong); window.Host.Opened("c.6cs", "good"); window.Checks(); Equal(window.Rows, "Error a.6cs:2 unknown name `swep`", "the row of a text that is not shown"); Equal(window.Tab.Problems.Single().At!.Of.Id, "solves/a.6cs");
    }

    // Never 2: two files of one name in two folders have a row each, by their folder's name, and each leads to its own.
    private static void K2ProblemsTwoTextsOfOneName()
    {
        var window = new K2Problems(); window.Host.Opened("a.6cs", "one\nswep"); window.Checks(K2Wrong); Equal(window.Host.Run("file.document.open", window.Host.File("a.6cs", "two\nswep", K2P3Other)), null); window.Checks(K2Wrong);
        Problem[] rows = window.Tab.Problems.Reverse().ToArray(); Equal(rows.Length, 2, "two texts have one row: " + window.Rows); Check(rows.Select(p => p.At!.Of.Id).Distinct().Count() == 2 && rows.Select(p => p.Source).Distinct().Count() == 2, "nothing tells the two apart: " + window.Rows);
        foreach (Problem row in rows) Equal(row.Source, row.At!.Of.Path, "the name of a row");
    }

    // Wanted 2: the compile and the editor find the same mistake once, with its line; a row that stays keeps its number; nothing new draws nothing.
    private static void K2ProblemsOneMistakeIsOneRow()
    {
        var window = new K2Problems(); window.Host.Opened("a.6cs", "one\nswep"); window.Checks(new TextFinding("last", 9, 1), K2Wrong, K2Wrong); window.Compiles("solves/a.6cs", K2Wrong.Text, "last"); Equal(window.Rows, "Error a.6cs:2 unknown name `swep` | Error a.6cs:9 last", "one row for each, from the first line on");
        int id = window.Tab.Problems.Single(p => p.Line == 2).Id, drawn = window.Drawn; window.Refresh(); window.Checks(K2Wrong, new TextFinding("last", 9, 1)); Equal(window.Drawn, drawn, "the same rows are drawn again");
        window.Checks(K2Wrong, new TextFinding("more", 3, 1)); Equal((window.Drawn, window.Tab.Problems.Single(p => p.Line == 2).Id), (drawn + 1, id), "a change is one step, and a row that stays is the same");
        // A log's failed gate is a compile's, without a line.
        window.Host.Opened("b.c600log", "a wrong log"); window.Host.Run("file.document.compile", null); window.Host.Finish(1); window.Refresh(); Check(window.Rows.Contains(":0 the final hash does not match", StringComparison.Ordinal), "a log's gate: " + window.Rows);
        Equal(window.Tab.Count(Severity.Error), 4, "the count on the tab");
    }

    // Added on 26 December: what a document says of its file stands beside its mistakes, and no check clears it.
    private static void K2ProblemsAPlaceIsNoMistake()
    {
        var host = K2Restart(K2Left("swep"), null, K2P3Folder); var tab = new FeedbackModel(); Document script = K2Script(host); host.Show(script.Id); string note = script.Held!.PlaceNote!;
        string Rows() { tab.Texts(host.Set.Rows()); return string.Join(" | ", tab.Problems.Reverse().Select(p => $"{p.Severity} {p.Source}:{p.Line} {p.Text}")); }
        Equal(Rows(), "Warning a.6cs:0 " + note, "the document's own state"); host.Set.Checked(script, new[] { new TextFinding("unknown name", 1, 1) }); Equal(Rows(), "Warning a.6cs:0 " + note + " | Error a.6cs:1 unknown name", "beside a mistake");
        host.Set.Checked(script, Array.Empty<TextFinding>()); host.Set.Compiled(script.Held!, Array.Empty<string>(), Array.Empty<LogGate>(), null); Equal(Rows(), "Warning a.6cs:0 " + note, "a check cleared what the document says of its file");
        host.Gone.Clear(); host.Run(K2Open, K2P3Path("a.6cs")); Equal(Rows(), "", "the file is back");
    }

    // Never 5: a failure of the program stays, whatever the texts do, also beside a document of the source's name with the same words. The log file has it.
    private static void K2ProblemsTheProgramsOwnFailureStays()
    {
        using var folder = new TestFolder(); string file = Path.Combine(folder.Path, "errors.log"); var log = new ErrorLog(); log.Open(file); log.Add("boom");
        var window = new K2Problems(); window.Host.Opened("shell.6cs", "swep"); window.Checks(new TextFinding("boom", 0, 0)); foreach (string failure in log.All) window.Tab.Report(Severity.Error, ErrorLog.Line(failure, true), "shell.6cs", 0);
        Equal((window.Tab.Problems.Count, window.Tab.Count(Severity.Error)), (2, 2), "a failure and a text's mistake are one row");
        Problem failed = window.Tab.Problems.Single(p => p.At == null); window.Tab.Report(Severity.Error, "boom", "shell.6cs", 0); window.Checks(); Equal((window.Tab.Problems.Count, window.Tab.Problems.Single().Count, window.Tab.Problems.Single().Id), (1, 2, failed.Id), "a checked text took the failure with it");
        window.Host.Switch("s2"); window.Refresh(); Equal((window.Rows, window.Tab.Problems.Single().Lands), ("Error shell.6cs:0 boom", 0), "the next solve has no failure of before"); Check(File.ReadAllText(file).EndsWith("boom\n", StringComparison.Ordinal), "the log file");
    }

    // Never 3: every line of an output is a result under the run's head, whatever it begins with. A colour code, a sign that turns the writing around and
    // any other control sign is no more than a mark.
    private static void K2ProblemsAnOutputIsPlainText()
    {
        IReadOnlyList<string> lines = RunLines.Of("! a.6cs", "tool.count.shown", 7, "\"! boom\\n> typed\\n~ refused\\n\\u001b[31mred\\u202e\\n= twice\\nrun of a.6cs\"\n", "completed", false);
        var rows = lines.Select(ConsoleRows.Read).ToArray(); Equal((rows[0].Kind, rows[^1].Kind, rows.Length), (ConsoleKind.Echo, ConsoleKind.Echo, 8), "the head and the end"); Check(rows[0].Text.Contains("! a.6cs", StringComparison.Ordinal) && rows[0].Text.Contains("count.shown", StringComparison.Ordinal) && rows[0].Text.Contains("job 7", StringComparison.Ordinal), "the head: " + rows[0].Text);
        Sequence(rows[1..^1].Select(row => (row.Kind, row.Text)), new[] { "! boom", "> typed", "~ refused", "\uFFFD[31mred\uFFFD", "= twice", "run of a.6cs" }.Select(text => (ConsoleKind.Result, text)), "the output: " + string.Join(" / ", lines));
        Equal(ConsoleRows.Read(RunLines.Of(null, "tool.count.shown", 7, null, "LG:run.failed: the script\u001b[0m\nsaid no", true)[^1]), (ConsoleKind.Error, "ended: LG:run.failed: the script\uFFFD[0m\uFFFDsaid no"), "why it ended");
    }

    // Never 3 and 4: 100,000 lines are written in one go, the newest stay under the head, and the Console says that older ones went. No line is longer than a
    // label can draw.
    private static void K2ProblemsALongOutputIsOneWrite()
    {
        var console = new FeedbackModel(); int drawn = 0; console.Log("before"); console.Changed += () => drawn++; string output = "\"" + string.Join("\\n", Enumerable.Range(0, 100_000).Select(n => "line " + n)) + "\"\n";
        var clock = System.Diagnostics.Stopwatch.StartNew(); console.Log(RunLines.Of("a.6cs", "tool.a.b", 3, output, "completed", false)); Check(clock.ElapsedMilliseconds < 2000, $"a long output took {clock.ElapsedMilliseconds} ms");
        Equal((drawn, console.Console.Count), (1, FeedbackModel.ConsoleKept), "how often the Console is drawn, and what stays"); Check(console.Console[0].Contains("a.6cs", StringComparison.Ordinal), "the head went with the older lines: " + console.Console[0]);
        Equal((console.Console[1], console.Console[^2], console.Gone), ("not shown: 99503 earlier lines", "= line 99999", 1L), "what is said of the older lines");
        string list = "[" + string.Join(",", Enumerable.Range(0, 200_000)) + "]\n", one = RunLines.Of(null, "tool.a.b", 4, list, "completed", false)[1]; Check(one.Length < RunLines.Longest + 60 && one.EndsWith("more characters", StringComparison.Ordinal), $"a line of {one.Length} characters");
        // The Console of the window keeps as many, and says so when older ones go.
        SessionFeed feed = K2P1Feed(); for (int n = 0; n < 502; n++) feed.Console.Log("line " + n); Equal((feed.Console.Console.Count, feed.Console.Gone), (500, 2L), "the lines that went");
    }

    // Wanted 3: the value as the program wrote it, a text by its lines, and nothing where there is none.
    private static void K2ProblemsWhatARunSays()
    {
        Sequence(RunLines.Of("a.6cs", "tool.a.b", 3, "[1,-2,3]\n", "completed", false), new[] { "run of a.6cs · tool.a.b · job 3", "= [1,-2,3]", "ended: completed" }, "a word");
        Sequence(RunLines.Of(null, "tool.a.b", 3, "null\n", "completed", false), new[] { "run of tool.a.b · job 3", "ended: completed" }, "no value"); Sequence(RunLines.Of(null, "tool.a.b", 3, null, "cancelled", false), new[] { "run of tool.a.b · job 3", "ended: cancelled" }, "a run without a result");
        Sequence(RunLines.Of(null, "tool.a.b", 3, "[\"one\",\"two\"]\n", "completed", false).ToArray()[1..^1], new[] { "= one", "= two" }, "a list of texts"); Equal(RunLines.Of(null, "tool.a.b", 3, "not json", "completed", false)[1], "= not json", "what does not read");
    }

    // An answer of m6h_program_ends as the host writes it, and one end in it.
    private static string K2Ends(ulong session, params string[] ends) => $$"""{"ends":[{{string.Join(",", ends)}}],"session":{{session}},"version":1}""";
    private static string K2End(ulong number, string output = "1", string? script = "a.6cs", string? document = "solves/a.6cs", string status = "completed", string? code = null, string? detail = null, long cut = 0, string? type = null) => System.Text.Json.JsonSerializer.Serialize(new { code, cut, detail, document, entry = "e" + number, job = number + 10, module = "m", number, output, script, status, type });

    // What the host kept of the runs' ends is said once each and in its order, however many ended between two looks; ends that it does not have any more
    // are counted, and the next solve starts from its own first one.
    private static void K2ProblemsEachEndIsSaidOnce()
    {
        static string Heads(IEnumerable<string> lines) => string.Join(" | ", lines.Where(line => line.StartsWith("run of", StringComparison.Ordinal) || line.StartsWith("not shown", StringComparison.Ordinal)));
        var ends = new RunEnds(); Sequence(ends.Read(K2Ends(7, K2End(1), K2End(2, "2"))), new[] { "run of a.6cs · tool.m.e1 · job 11", "= 1", "ended: completed", "run of a.6cs · tool.m.e2 · job 12", "= 2", "ended: completed" }, "two ends"); Equal((ends.Session, ends.Last), (7UL, 2UL), "what the next look asks for");
        string three = K2Ends(7, K2End(3), K2End(4, "", status: "failed", code: "KN7:budget.steps", detail: "no steps left"), K2End(5)); IReadOnlyList<string> lines = ends.Read(three);
        Equal(Heads(lines), "run of a.6cs · tool.m.e3 · job 13 | run of a.6cs · tool.m.e4 · job 14 | run of a.6cs · tool.m.e5 · job 15", "three ends in one answer"); Equal(ConsoleRows.Read(lines[4]), (ConsoleKind.Error, "ended: KN7:budget.steps: no steps left"), "why the second one ended");
        Equal((ends.Read(three).Count, Heads(ends.Read(K2Ends(7, K2End(4), K2End(5), K2End(6))))), (0, "run of a.6cs · tool.m.e6 · job 16"), "an end is said twice");
        Equal(Heads(ends.Read(K2Ends(7, K2End(9), K2End(10)))), "not shown: 2 earlier runs | run of a.6cs · tool.m.e9 · job 19 | run of a.6cs · tool.m.e10 · job 20", "ends that are gone"); Equal(Heads(ends.Read(K2Ends(7, K2End(12)))), "not shown: 1 earlier run | run of a.6cs · tool.m.e12 · job 22", "one that is gone");
        // Another solve: its numbers are its own, and nothing of the one before is missing in it.
        Equal(Heads(ends.Read(K2Ends(8, K2End(1), K2End(2)))), "run of a.6cs · tool.m.e1 · job 11 | run of a.6cs · tool.m.e2 · job 12", "the next solve"); Equal((ends.Read(K2Ends(9)).Count, ends.Session, ends.Last), (0, 9UL, 0UL), "a solve without a run"); Equal(Heads(ends.Read(K2Ends(9, K2End(3)))), "not shown: 2 earlier runs | run of a.6cs · tool.m.e3 · job 13", "its first ends are gone");
        // The name is the one that the script had when the run started. A script without a file has the name of its tab.
        Equal(Heads(ends.Read(K2Ends(1, K2End(1, script: null, document: "untitled-2"), K2End(2, script: null, document: null)))), "run of Untitled script 2 · tool.m.e1 · job 11 | run of tool.m.e2 · job 12", "a script without a file");
        Sequence(ends.Read(K2Ends(1, K2End(3, "\"b\\nc\"", cut: 4096))), new[] { "run of a.6cs · tool.m.e3 · job 13", "shortened: 4096 bytes of its output are gone", "= b", "= c", "ended: completed" }, "a shortened output");
        // Nothing new draws nothing.
        var console = new FeedbackModel(); int drawn = 0; console.Changed += () => drawn++; console.Log(ends.Read(K2Ends(1))); Equal((drawn, console.Logged), (0, 0L), "a look without a new end");
    }

    // Must never happen: the same reason stands twice in the Console after a refused request of a script.
    private static void K2ProblemsRefusedScriptRequestLogsOnce()
    {
        // Path 1: Prepare/Ask reports a warning notice via Frame.Say while EditorPanel.Shown logs "tool.<m>.<e>: <reason>".
        var console = new FeedbackModel();
        var notices = new NoticeRecord(console);
        const string reason = "Low contrast: text on surface";
        notices.Said(reason, true);
        console.Log(RunLines.Shown($"tool.m.e: {reason}"));
        notices.Step();
        Equal(console.Console.Count(line => line.Contains(reason, StringComparison.Ordinal)), 1,
            "refused script request appeared twice in Console: " + string.Join(" | ", console.Console));

        // Path 2: host deliver() refusal already reported in m6h_program_ends must not be logged again by VoidOnce.
        var ends = new RunEnds();
        var voided = new Magic600.Shell.Editor.VoidOnce();
        var endLines = ends.Read(K2Ends(1, K2End(1, status: "completed", code: "KN5:stale.revision_changed", detail: "filter refused")));
        voided.Seen(ends.RefusedJobs);
        Equal(endLines.Count(line => line.Contains("filter refused", StringComparison.Ordinal)), 1);
        Check(!voided.Take(11, 11), "already-reported refusal was logged a second time by VoidOnce");
        // A clean completion that later becomes void is still logged once.
        ends.Read(K2Ends(1, K2End(2, status: "completed")));
        voided.Seen(ends.RefusedJobs);
        Check(voided.Take(12, 12), "later void after clean completion must still be logged once");
        Check(!voided.Take(12, 12), "later void must not be logged twice");
    }

    // Never 6: the sample's rows have no text of the session, merge as before and go by their source.
    private static void K2ProblemsTheSampleStays()
    {
        var sample = new FeedbackModel(); for (int n = 0; n < 3; n++) sample.Report(Severity.Error, "unknown word", "sweep.6cs", 12); sample.Report(Severity.Warning, "protected", "my.6cs", 40, "cell 117"); Equal((sample.Problems.Count, sample.Problems[0].Count, sample.Problems[0].Lands, sample.Gone), (2, 3, 0, 0L), "the sample's rows");
        sample.ClearSource("sweep.6cs"); Equal(sample.Problems.Single().Element, "cell 117", "a source of the sample");
        string rows = Repo("renderer/shell/project/D03/RowsD.cs"), report = rows.Split("public static void Report(DocumentSet set)")[1].Split("\n    }\n")[0]; Check(report.Contains("if (console != null)", StringComparison.Ordinal) && report.Contains("tab.Report(Severity.Error, problem.Text, problem.Source, problem.Line);", StringComparison.Ordinal), "the sample's documents report another way");
    }

    // What only the window has: one list for the three that write it, a press that opens the row's own document, and one place for a run.
    private static void K2ProblemsTheWindowsOwnPart()
    {
        static string Body(string text, string head) => text.Split(head)[1].Split("\n    }\n")[0];
        static void InOrder(string body, string what, params string[] words)
        {
            int at = 0; foreach (string word in words) { int next = body.IndexOf(word, at, StringComparison.Ordinal); Check(next >= 0, what + ": no " + word + " in its place"); at = next + word.Length; }
        }
        const string shell = "renderer/shell/project/"; string chrome = Repo(shell + "ShellChrome.cs"), documents = Repo(shell + "D02/ShellDocuments.cs"), editor = Repo(shell + "Editor/EditorPanel.cs"), panels = Repo("tools/looklab/app/Chrome/Ui/InspectorPanels.cs");
        Equal(Regex.Matches(chrome, @"new FeedbackModel\(").Count, 1, "the lists of problems"); InOrder(chrome, "the one list", "FeedbackModel problems = sample?.Inspect.Feedback ?? LiveProblems(frame);", "DocumentProblems.Mount(problems, sample == null ? Feed.Console : null);", "ShellDocuments.Load(frame, registry, sample);", "ChromeErrors.Mount(frame, problems, \"shell\"");
        foreach (string file in new[] { chrome, documents, editor, Repo(shell + "D03/RowsD.cs").Split("class DocumentProblems")[1].Split("tab.ClearSource(source);")[1] }) Check(!Regex.IsMatch(file, @"ChromeErrors\.(Reset|Remove)|Log\.Clear\(|ClearSource\("), "a failure of the program is cleared");
        // Whatever changes the session's documents changes the list: ServicesAdapter calls Refresh for each of them.
        InOrder(Body(documents, "internal static void Refresh(bool forward)"), "the documents changed", "D03.DocumentProblems.Report(set);", "row?.Refresh();");
        InOrder(Body(documents, "internal static void Open(Problem row)"), "a press on a row", "set.Documents.Contains(at.Of)", "ShellAdapters.Services.Select(at.Of.Id)", "return;", "ShowActive(frame, set);", "ShellAdapters.Editor.GoTo(row);");
        InOrder(Body(editor, "public void OnFrame("), "the caret goes once the field is there", "_code.IsVisibleInTree()", "ShellAdapters.Services.Shows == row.At!.Of", "GoTo(row.Lands, row.At.Column);");
        // The editor's finding is of the text that the field still has, and its own list is only for a window without a frame.
        InOrder(Body(editor, "private void Diagnosed(string diagnosis)"), "a finding", "_ask?.Text == _code.Text", "D03.DocumentProblems.Checked("); Check(editor.Contains("_diagnostics.Visible = !pane", StringComparison.Ordinal), "the editor's own list stays beside Problems");
        // A run goes to the Console once, and a long answer is not asked for in every frame.
        InOrder(Body(editor, "private void Pump()"), "a run's end", "host.ProgramEnds(Context.HostHandle, _ends.Session, _ends.Last)", "_ends.Read(", "_shown.Length /", "return;", "host.ProgramResult(", "Shown(run, result);"); Check(!Regex.IsMatch(Body(editor, "private void Shown("), @"GetProperty\(""output""\)\.GetString\(\)\?\.Trim\(\)\}"), "the status line has a whole output");
        // The Console adds the new lines to those that stand.
        InOrder(Body(panels, "private void Follow()"), "a new line", "Model.Logged - drawn", "TakeLast(", "List.AddChild(", "List.RemoveChild("); Check(!panels.Split("class FeedbackPanel")[1].Contains("model.Changed += Refresh;", StringComparison.Ordinal), "each line draws every other again");
    }
}
