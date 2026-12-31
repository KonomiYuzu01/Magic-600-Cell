using System;
using System.Collections.Generic;
using System.Linq;
using Magic600.Chrome;
using Magic600.Shell.Editor;

internal static partial class Program
{
    private static IEnumerable<(string, Action)> WindowTests()
    {
        foreach (Action test in new Action[] { Window1Answers, Window1Replacement, Window1FirstDraw, Window1NewerLine,
            Window1Activate, Window1TwoTexts, Window1CheckedTab, Window1History, Window1Readouts, Window1Fields, Window1Details })
            yield return (test.Method.Name, test);
    }

    private static string WindowUi(string file) => Repo("tools/looklab/app/Chrome/Ui/" + file + ".cs");
    private static string WindowShell(string file) => Repo("renderer/shell/project/" + file + ".cs");

    private static void Window1Answers()
    {
        foreach (var (w, h) in new[] { (960, 600), (1280, 720), (1920, 1080) })
        for (int size = 100; size <= 150; ++size)
        {
            int footer = 56 * size / 100, natural = 720 * size / 100 + footer;
            var (top, height) = FrameFit.Sheet(h, natural, .18);
            Check(top >= 0 && height > footer && top + height <= h, $"answers outside {w}x{h} at {size}%");
        }
        string solve = WindowShell("ShellAdapters.Lifecycle");
        K2P4InOrder(solve, "new solve answers scroll away", "button.FocusMode = FocusModeEnum.All", "column.AddChild(lines);",
            "Sheet(column, row)", "(begins ?? first).GrabFocus();");
        string overlay = WindowUi("CommandPalette");
        foreach (string part in new[] { "FollowFocus = true", "scroll.AddChild(body)", "stack.AddChild(answers)", "FrameFit.Sheet(", "MinimumSizeChanged +=", "Resized +=" })
            Check(overlay.Contains(part), "missing sheet rule " + part);
        foreach (string file in new[] { "ScriptWidgets", "LayoutPreviewSheet", "MacroFilesSheet", "OwnChangesSheet", "ShortcutSheet" })
            Check(WindowUi(file).Contains("Sheet(column"), file + " can run off the bottom");
    }

    private static void Window1Replacement()
    {
        foreach (string file in new[] { "ShellAdapters.Lifecycle", "ShellAdapters.Services" })
            Check(WindowShell(file).Contains("button.Draw +=") && WindowShell(file).Contains("button.IsVisibleInTree()"), file + " accepts a detached button");
        Check(WindowShell("ShellAdapters.Lifecycle").Contains("question.OnlyLinesOf(_question)"), "a count cancels a standing press");
    }

    private static void Window1FirstDraw()
    {
        var line = new ReadiedStop();
        line.Readied(3, 17);
        Check(!line.Seen(3, 17) && line.Seen(3, 18), "a release can erase its refusal in the input frame");
        Check(WindowUi("ChromeFrame").Contains("keyDraw.Seen(Said, Engine.GetFramesDrawn())"), "no draw guard on key expiry");
    }

    private static void Window1NewerLine()
    {
        var line = new ReadiedStop();
        line.Readied(3, 17);
        Check(!line.Seen(4, 18), "old expiry cleared a newer notice");
        var frame = WindowUi("ChromeFrame");
        Check(K2P4Body(frame, "public void Say(string text").Contains("ClearKeyNote();"), "a newer notice leaves the earlier key under Local");
        Check(frame.Contains("keyDraw.Readied(Said, Engine.GetFramesDrawn())"), "key expiry has no owner");
    }

    private static void Window1Activate()
    {
        var press = new ActivatePress();
        var before = K2EditorText("one");
        Equal(press.Step(1, before, null, false), ActivateStep.Check);
        Equal(press.Step(1, K2EditorText("two"), before, false), ActivateStep.Changed);
        Check(!press.Waits, "a changed text can still be activated");
        // Type, then restore the same bytes before the next frame. A digest comparison in Sync alone misses this.
        K2P4InOrder(K2P4Body(WindowShell("Editor/EditorPanel"), "private void Changed()"), "edit while Activate waits",
            "_press.Ends()", "EditorWords.ChangedUnchecked");
    }

    private static void Window1TwoTexts()
    {
        var host = K2Parted();
        var doc = K2Script(host);
        foreach (var (text, source) in new[] { ("theirs", "file on disk"), ("one", "session's") })
        {
            Equal(K2Disk(host, "show"), null);
            Equal(doc.Shown, text);
            foreach (string words in new[] { DiskChoice.Line(doc), host.Set.Rows().Single().Text, host.Set.Problems().Single().Text })
                Check(words.Contains(source) && (text == "one" || !words.Contains("session's")), text + " described as " + words);
        }
    }

    private static void Window1History()
    {
        var (history, host) = K2HistMarked();
        int Refuse()
        {
            history.Press(K2HistReturn, SolveHistory.Of(6), host);
            history.Press(K2HistReturn, history.Asked!.Argument, host);
            Equal(history.Refused?.Why, SolveHistory.NotAsked);
            return history.RefusalNumber;
        }
        int older = Refuse(), newer = Refuse();
        history.EndRefusal(older);
        Equal(history.Refused?.Why, SolveHistory.NotAsked, "an earlier scroll ate the new refusal");
        history.EndRefusal(newer);
        Check(history.Refused == null, "a scroll kept the old refusal");
        Refuse(); history.Watch(false);
        Check(history.Refused == null, "a refusal outlived the panel");
        K2P4InOrder(WindowUi("SolveHistoryPanel"), "a refusal went unseen", "line.HasMeta(\"drawn\")", "history.RefusalNumber", "history.EndRefusal(number)");
    }

    private static void Window1Readouts()
    {
        var left = new RunLeft(K2RunLeftNats(new[] { 1, 2 }), "List<Nat>");
        Equal(new SaidLine("", left).Whole, "list<Nat>(1, 2)");
        Equal(RunLines.Shown(left.Text!, 200), new SaidLine("", left).Whole);
        Check(WindowShell("Editor/EditorPanel").Contains("RunLines.Shown(left.Text ?? RunLeft.Gone, Said)"), "the editor shows the wire value");
        foreach (bool allowed in new[] { false, true })
        {
            var answer = SliceAnswer.Read($$"""{"status":"ok","admissible":{{(allowed ? "true" : "false")}}}""", 1);
            Equal(answer.Check!.Blocked, !allowed);
        }
        K2P4InOrder(WindowUi("JumbleLists"), "lost verdict", "table.AddChild(states)", "table.AddChild(across)", "done.Check.Blocked");
        string key = new string('a', 64);
        var pick = new PieceInspection(1, 2, 57, true, (1, key, 3)) { Turns = new CapTurns(57, 0, new[] { new CapTurn("J", 1, 72) }) };
        Check(pick.Tip.StartsWith("Turn keys use held cap C1 · Picked cap C58") && !pick.Tip.Contains(key), pick.Tip);
        Check(WindowShell("ShellChrome").Contains("Seat keys turn "), "the named cap has no role");
        const string call = "operation.preview.cancel(\"4294967300\")";
        Equal(K2RunLeftCopied(new RunLeft(call, null)).Text, call);
        RecordRow cancelled = ConsoleRecord.Of(call, null, K2KeysRegistry()); Equal((cancelled.What, cancelled.Form, cancelled.Again), ("Cancel preview", call, null), "the window's own number is read out, or the call lost it");
    }

    private static void Window1Fields()
    {
        foreach (string file in new[] { "CommandPalette", "DocumentTabs", "CapPromptOverlay" })
            Check(WindowUi(file).Contains("PlainField.Search("), file + " loses the first letter");
        Check(WindowShell("ShellAdapters.Find").Contains("PlainField.Search("), "Find loses the first letter");
        K2P4InOrder(WindowUi("DocumentTabs"), "search given a first letter", "query.Text = search;", "query.GrabFocus();", "query.CaretColumn = query.Text.Length;");
        K2P4InOrder(WindowUi("PlainField"), "later edits keep their place", "empty && text.Length > 0", "field.CaretColumn = text.Length", "empty = text.Length == 0");
    }

    private static void Window1Details()
    {
        K2P4InOrder(WindowUi("ChromeFrame"), "bar readouts", "TopBarClip", "TopBarTools", "tools.AddChild(BarTools)", "tools.AddChild(Health)", "tracks.Resized += FitTools");
        Check(WindowUi("ChromeFrame").Contains("paneHead.AddChild(close)"), "pane close scrolls behind the panel");
        Check(WindowShell("D02/ShellOwnView").Contains("table.Columns.Zip(table.Cells[row]"), "no second line for a cut number");
        K2P4InOrder(WindowUi("InspectorPanels"), "narrow Problems", "WholeProblem", "Show all", "detail.Text =", "detail.GrabFocus()");
        Check(WindowShell("ShellAdapters.Record").Contains("WaitingFor(seat.ActLine())"), "the Record has no notice of the wait");
        Check(WindowShell("ShellChrome").Contains("frame.Model.FocusMode ? \"Focus mode on\" : \"Focus mode off\""), "focus toast lacks the state");
        Check(WindowUi("SetupSlotView").Contains("hint.Visible = source.Opened && list is { Ways.Count: > 0 }"), "no way to click");
        Check(WindowShell("ShellAdapters.Practice").Contains("Naming.Named == null) line = null"), "practice before a cap");
        Check(WindowShell("Editor/EditorPanel").Contains("LastError(_editor), candidate.Of.Author"), "an import lost its author class");
        K2P4InOrder(WindowShell("ShellChrome"), "key notice expiry", "SliceKeys.LetGoToCheck", "Frame.EndKeyNotice();");
    }

    private static void Window1CheckedTab()
    {
        var host = K2Parted();
        var doc = K2Script(host);
        host.Set.Checked(doc, Array.Empty<TextFinding>());
        Equal(doc.Signature(null, false).Lamp, CompileLamp.Clean);
        host.Set.Checked(doc, new[] { new TextFinding("missing word", 1, 1) });
        Equal(doc.Signature(null, false).Lamp, CompileLamp.Problems);
        doc.Check = doc.Check! with { Digest = "earlier" };
        Equal(doc.Signature(null, false).Lamp, CompileLamp.NotCompiled);
    }
}
