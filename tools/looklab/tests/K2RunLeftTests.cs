using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using Magic600.Chrome;

// K2: what one run left goes to the clipboard whole, as a script writes it (RunLeft), from the line under the editor and from the Console. The lines
// need Godot and are read from their source. Program.cs registers this list once.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2RunLeftTests() => new Action[]
    {
        K2RunLeftALongListIsCopiedWhole, K2RunLeftAValueCutOnTheLineIsCopiedWhole, K2RunLeftIsWrittenAsAScriptWritesIt, K2RunLeftTheConsoleKeepsTheNewestValues, K2RunLeftTheKeyAndTheControl,
    }.Select(run => (run.Method.Name, run));

    private static (string Text, string Said) K2RunLeftCopied(RunLeft left) { string text = ""; string said = left.Copy(copied => text = copied); return (text, said); }
    private static string K2RunLeftNats(IEnumerable<int> numbers) => "[" + string.Join(",", numbers.Select(n => $$"""{"int":"{{n}}"}""")) + "]\n";

    // 5,000 numbers: the Console shows the first thousand signs of them, and the copy has each.
    private static void K2RunLeftALongListIsCopiedWhole()
    {
        int[] codes = Enumerable.Range(1000, 5000).ToArray(); var ends = new RunEnds(); var console = new FeedbackModel(); console.Log("before");
        console.Log(ends.Read(K2Ends(7, K2End(1, K2RunLeftNats(codes), type: "List<Nat>"), K2End(2, "\"a\\nb\"", type: "Text"), K2End(3, "", status: "failed", code: "KN7:budget.steps", detail: "no steps left", type: "Nat"))), ends.Left);
        Sequence(Enumerable.Range(0, console.Console.Count).Select(at => (ConsoleRows.Read(console.Console[at]).Kind == ConsoleKind.Result, console.Left(at) != null, console.Leads(at))),
            new[] { (false, false, false), (false, false, false), (true, true, true), (false, false, false), (false, false, false), (true, true, true), (true, true, false), (false, false, false), (false, false, false), (false, false, false) }, "the lines with a value: " + string.Join(" / ", console.Console.Select(line => line[..Math.Min(20, line.Length)])));
        Check(console.Console[2].EndsWith("more characters", StringComparison.Ordinal), "the line is whole"); Equal(K2RunLeftCopied(console.Left(2)!), ("list<Nat>(" + string.Join(", ", codes) + ")", "Copied"));
        Equal(K2RunLeftCopied(console.Left(6)!).Text, "\"a\\nb\"", "a text of two lines"); Check(ReferenceEquals(console.Left(5), console.Left(6)), "each line has another value");
    }

    // The line under the editor shows 200 signs of a value (EditorPanel.Said). Forty codes of four digits are more.
    private static void K2RunLeftAValueCutOnTheLineIsCopiedWhole()
    {
        int[] codes = Enumerable.Range(0, 40).Select(n => 1000 + 37 * n).ToArray(); string output = K2RunLeftNats(codes), line = RunLines.Shown(output.Trim(), 200);
        Check(line.EndsWith("more characters", StringComparison.Ordinal) && !line.Contains(codes[^1].ToString(), StringComparison.Ordinal), "the line shows it whole: " + line);
        Equal(K2RunLeftCopied(new RunLeft(output, "List<Nat>")), ("list<Nat>(" + string.Join(", ", codes) + ")", "Copied"));
        string shown = Repo(K2ModulesPanel).Split("private void Shown(")[1].Split("\n    }\n")[0]; K2P4InOrder(shown, "the line's value", "new RunLeft(result.GetProperty(\"output\")", "GetProperty(\"type\")", "Said)}\");", "Holds(left);", "Said)}] (process)", "Holds(left);");
    }

    // The cases of run_literals.json: run_literals.rs gives each literal to the language and finds the same value and type again. What has no literal is
    // copied as the program wrote it, and a value that the host shortened says so.
    private static void K2RunLeftIsWrittenAsAScriptWritesIt()
    {
        using JsonDocument cases = JsonDocument.Parse(Read("tests/run_literals.json")); string Of(JsonElement one, string name) => one.GetProperty(name).GetString()!;
        foreach (JsonElement one in cases.RootElement.EnumerateArray()) Equal(K2RunLeftCopied(new RunLeft(Of(one, "output") + "\n", Of(one, "type"))), (Of(one, "literal"), "Copied"), Of(one, "type"));
        const string digest = """{"digest":{"hex":"00","level":"labels","puzzle":"Full"}}"""; Equal(K2RunLeftCopied(new RunLeft(digest + "\n", null)), (digest, "Copied"), "no literal");
        Equal(K2RunLeftCopied(new RunLeft("""[{"int":"1"},{"in""", "List<Nat>", 40)), ("""[{"int":"1"},{"in""", "Copied what is kept: 40 bytes of it are gone"), "a shortened value");
        foreach (string type in new[] { "List<Nat", "record { a Nat }", "List<>", "" }) Equal(K2RunLeftCopied(new RunLeft("[]", type)).Text, "[]", "a type that does not read: " + type);
    }

    // The window keeps some millions of signs, of the newest runs. The newest value stays however long it is; one that went is said, and copies nothing.
    private static void K2RunLeftTheConsoleKeepsTheNewestValues()
    {
        var console = new FeedbackModel(); RunLeft Run(int length) { var left = new RunLeft(new string('1', length), null); console.Log(new[] { "run", "= 1", "ended" }, new[] { null, left, null }); return left; }
        RunLeft first = Run(FeedbackModel.LeftKept / 2), second = Run(FeedbackModel.LeftKept / 2); Equal((first.Length > 0, second.Length > 0), (true, true), "both fit"); RunLeft third = Run(FeedbackModel.LeftKept + 1);
        Equal((first.Length, second.Length, third.Length), (0, 0, FeedbackModel.LeftKept + 1)); Equal(K2RunLeftCopied(first), ("", RunLeft.Gone)); Equal(console.Console.Count, 9, "the lines stay");
        for (int n = 0; n < FeedbackModel.ConsoleKept; n++) console.Log("line"); Check(Enumerable.Range(0, console.Console.Count).All(at => console.Left(at) == null), "a line has the value of one that went");
    }

    // The solver's own act and no row: the usual key on the line that has the keyboard, or Copy beside it. Nothing here runs, writes or prepares, and any
    // other key is the window's as before.
    private static void K2RunLeftTheKeyAndTheControl()
    {
        Equal((KeyMapModel.Copies("Ctrl+C"), KeyMapModel.Copies("Ctrl+Insert"), KeyMapModel.Copies("C"), KeyMapModel.Copies("Ctrl+X")), (true, true, false, false));
        foreach (string key in new[] { "Ctrl+C", "Ctrl+Ctrl", "Shift", "Tab", "Shift+Tab" }) Check(KeyMapModel.LineKeeps(key), key); foreach (string key in new[] { "C", "Ctrl+Enter", "Ctrl+Z", "Escape", "Enter", "J" }) Check(!KeyMapModel.LineKeeps(key), key);
        string line = Repo("tools/looklab/app/Chrome/Ui/RunLine.cs"), panels = Repo("tools/looklab/app/Chrome/Ui/InspectorPanels.cs").Split("private HBoxContainer ConsoleRow(")[1].Split("\n    }\n")[0], editor = Repo(K2ModulesPanel), chrome = Repo("renderer/shell/project/ShellChrome.cs");
        K2P4InOrder(line, "another key", "override void _Input(", "LineKeeps(", "ReleaseFocus()"); K2P4InOrder(line, "the key", "override void _GuiInput(", "Copies(Of(key))", "AcceptEvent(); copies(value);");
        K2P4InOrder(panels, "a console line", "new RunLine(copies!)", "Holds(left, leads)", "RunLeft.Word, RunLeft.Help", "copies!(left)"); Check(chrome.Contains("console.Copies = left => { var said = left.Copy(DisplayServer.ClipboardSet);", StringComparison.Ordinal), "the Console copies another way");
        K2P4InOrder(editor, "the editor's line", "new RunLine(Copy)", "Press(RunLeft.Word, () => Copy(_value!), RunLeft.Help)"); K2P4InOrder(editor.Split("internal void Say(string text)")[1], "another sentence has no value", "Holds(null);");
    }
}
