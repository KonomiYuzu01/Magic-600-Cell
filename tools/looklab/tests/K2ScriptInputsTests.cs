using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using Magic600.Chrome;
using Magic600.Shell.Editor;

// K2, the owner's pick Q9.3 a: the inputs of a script are controls. The rules are renderer/shell/project/Editor/ScriptInputs.cs, run here
// with the answers of the host (renderer/bridge/editor/tests/asks.rs has the host's half); the panel itself needs Godot.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2ScriptInputsTests() => new Action[]
    {
        K2InputsEachParameterHasItsControl, K2InputsATypedNumberIsTakenOrSaid, K2InputsATurnRunsTheScriptOnce, K2InputsOnlyTheNewestTurnRuns,
        K2InputsNoRunInEachFrame, K2InputsWhatDoesMoreThanReadIsNotRun, K2InputsAnOpenValueRunsNothing, K2InputsAStopEndsTheNextRunToo,
        K2InputsAClickFillsOneControl, K2InputsAnotherVersionAsksAnew, K2InputsARefusedTurnGoesBack, K2InputsTypingStays, K2InputsNamedValuesAreKept,
        K2InputsNamedValuesAreOfTheirScript, K2InputsTheConsoleIsNotFilledByTurns, K2InputsALargeNumberIsRead, K2InputsTheWindowsOwnPart,
    }.Select(run => (run.Method.Name, run));

    private const string K2InputsLook = "tool.look.at";

    private static string K2InputsOne(string name, string kind, string value = "null", string least = "null", string most = "null") =>
        $$"""{"name":"{{name}}","kind":"{{kind}}","least":{{least}},"most":{{most}},"value":{{value}}}""";
    private static string K2InputsOrbit(string value = "33") => K2InputsOne("o", "orbit", value, "0", "34");
    private static string K2InputsNumber(string value = "1") => K2InputsOne("n", "number", value, "0");
    private static string K2InputsCommand(string parameters, string row = K2InputsLook, string held = "null", string none = "null") =>
        $$"""{"row":"{{row}}","params":[{{parameters}}],"ran":null,"held_back":{{held}},"none":{{none}}}""";
    private static string K2InputsAnswer(params string[] commands) => "[" + string.Join(",", commands) + "]";

    private static ScriptInputs K2InputsOf(string answer, bool waits = false) { var inputs = new ScriptInputs(); inputs.Read(answer, waits); return inputs; }
    private static string K2InputsShown(ScriptInputs inputs, int at = 0) => inputs.Commands.Count <= at ? "no command" : string.Join(" ", inputs.Commands[at].Inputs.Select(one => one.Shown));

    // The window's step with a host that takes what it is asked: what it was asked for in this frame, or null.
    private static InputWish? K2InputsStep(ScriptInputs inputs, double now, bool running = false, bool stopped = false)
    {
        if (inputs.Next(now, running, stopped) is not { } wish) return null;
        inputs.Took(wish, now); return wish;
    }

    // An orbit is one of 35, a place, a piece, a cell and a cap can be clicked, a number has its box, and what has no control says so.
    private static void K2InputsEachParameterHasItsControl()
    {
        var commands = ScriptControls.Of(K2InputsAnswer(K2InputsCommand(string.Join(",", K2InputsOrbit(), K2InputsOne("c", "cell", "57", "0", "599"), K2InputsOne("k", "cap", "599", "0", "599"),
            K2InputsOne("p", "piece", "null", "0", "177119"), K2InputsNumber("7"))), K2InputsCommand("", "tool.look.mod", none: "\"nothing gives `x` a value: no control is there for F5\"")));
        Equal(commands.Count, 2, "the commands"); ScriptControls look = commands[0];
        Equal(string.Join("|", look.Inputs.Select(one => $"{one.Name} {one.Kind} {one.Clicked} {one.Shown} {one.Called}")),
            "o orbit True 33 O33|c cell True 57 C58|k cap True 599 C600|p piece True  |n number False 7 ");
        Equal(look.Line, "p is not set yet; the script runs once it is"); Check(!look.Runs(look.Values), "it runs without a value");
        Equal((commands[1].Inputs.Count, commands[1].Line), (0, "nothing gives `x` a value: no control is there for F5"));
        Equal(ScriptControls.Of(null).Count, 0, "a host without controls"); Equal(ScriptControls.Of("[]").Count, 0);
    }

    // What is typed is a number that the parameter can be, or one sentence says what it can be.
    private static void K2InputsATypedNumberIsTakenOrSaid()
    {
        var orbit = new ScriptInput("o", "orbit", 0, 34, null); var count = new ScriptInput("n", "number", 0, null, null); var whole = new ScriptInput("d", "number", null, null, null);
        Equal(orbit.Read(" 34 "), (34L, null)); Equal(orbit.Read("35"), (null, "o is a whole number from 0 to 34")); Equal(orbit.Read(""), (null, "o is a whole number from 0 to 34"));
        Equal(count.Read("-1"), (null, "n is a whole number from 0 on")); Equal(count.Read("5000000000"), (5_000_000_000L, null)); Equal(whole.Read("-3"), (-3L, null));
        var cell = new ScriptInput("c", "cell", 0, 599, null); Equal((cell.Read("C58"), cell.Read("57"), cell.Read("C601").Why), ((57L, null), (57L, null), "c is a whole number from 0 to 599"), "a cell by the window's name");
        foreach (string text in new[] { "1.5", "1,000", "abc", "99999999999999999999", "0x10" }) Equal(whole.Read(text), (null, "d is a whole number"), text);
    }

    // One turn: the host has the value in the next frame, the script runs once with it, and nothing follows.
    private static void K2InputsATurnRunsTheScriptOnce()
    {
        ScriptInputs inputs = K2InputsOf(K2InputsAnswer(K2InputsCommand(K2InputsOrbit() + "," + K2InputsNumber())));
        Equal(K2InputsStep(inputs, 1), null, "without a turn"); uint before = inputs.Change;
        inputs.Turn(K2InputsLook, 0, 12); Check(inputs.Change != before, "the controls do not show the turn"); Equal(K2InputsShown(inputs), "12 1", "the control at once");
        Equal(K2InputsStep(inputs, 1.01), new InputWish(K2InputsLook, "[12,1]", true)); Equal(K2InputsShown(inputs), "12 1");
        for (double now = 1.02; now < 3; now += .016) Equal(K2InputsStep(inputs, now), null, "a second run of one turn");
        // Taking over the host's own answer is no turn.
        inputs.Read(K2InputsAnswer(K2InputsCommand(K2InputsOrbit("12") + "," + K2InputsNumber())), false); Equal(K2InputsStep(inputs, 4), null, "an answer ran the script");
        inputs.Turn("tool.other.at", 0, 3); inputs.Turn(K2InputsLook, 2, 3); inputs.Turn(K2InputsLook, new long?[] { 1 }); Equal(K2InputsStep(inputs, 5), null, "a control that is not there");
    }

    // While a run is on its way the host learns each newest value, so that it can say of the drawing what it is of; one run follows, with the last.
    private static void K2InputsOnlyTheNewestTurnRuns()
    {
        ScriptInputs inputs = K2InputsOf(K2InputsAnswer(K2InputsCommand(K2InputsNumber())));
        inputs.Turn(K2InputsLook, 0, 2); Equal(K2InputsStep(inputs, 1), new InputWish(K2InputsLook, "[2]", true));
        inputs.Turn(K2InputsLook, 0, 3); Equal(K2InputsStep(inputs, 2, running: true), new InputWish(K2InputsLook, "[3]", false), "the host does not learn what is shown");
        Equal(K2InputsStep(inputs, 2.1, running: true), null, "told twice");
        inputs.Turn(K2InputsLook, 0, 4); inputs.Turn(K2InputsLook, 0, 5); Equal(K2InputsStep(inputs, 3, running: true), new InputWish(K2InputsLook, "[5]", false));
        inputs.Read(K2InputsAnswer(K2InputsCommand(K2InputsNumber("5"))), false); Equal(K2InputsShown(inputs), "5");
        Equal(K2InputsStep(inputs, 4), new InputWish(K2InputsLook, "[5]", true)); Equal(K2InputsStep(inputs, 5), null, "a run more");
        // Of two scripts only the one that was turned last runs, and the host has the values of both.
        inputs = K2InputsOf(K2InputsAnswer(K2InputsCommand(K2InputsNumber()), K2InputsCommand(K2InputsNumber(), "tool.b.at")));
        inputs.Turn(K2InputsLook, 0, 2); inputs.Turn("tool.b.at", 0, 3); Equal((K2InputsShown(inputs), K2InputsShown(inputs, 1)), ("2", "3"));
        Sequence(new[] { K2InputsStep(inputs, 1), K2InputsStep(inputs, 1.1), K2InputsStep(inputs, 2) }, new InputWish?[] { new(K2InputsLook, "[2]", false), new("tool.b.at", "[3]", true), null }, "two scripts");
    }

    // A pressed key repeats a turn in each frame: the runs keep a distance, and a host that has no time is not asked in each frame either.
    private static void K2InputsNoRunInEachFrame()
    {
        ScriptInputs inputs = K2InputsOf(K2InputsAnswer(K2InputsCommand(K2InputsNumber("0")))); int runs = 0; double now = 1; long last = 0;
        for (int frame = 0; frame < 240; frame++, now += 1 / 120.0) { inputs.Turn(K2InputsLook, 0, last = frame); if (K2InputsStep(inputs, now) is { Run: true }) runs++; }
        Check(runs is > 5 and <= 11, $"{runs} runs in two seconds of turning"); now += ScriptInputs.Gap; var end = K2InputsStep(inputs, now);
        Check(end == null || end == new InputWish(K2InputsLook, $"[{last}]", true), $"the last run is {end}"); Equal(K2InputsShown(inputs), $"{last}");
        inputs.Turn(K2InputsLook, 0, 7); int asked = 0; now += 1; double from = now;
        for (; now < from + 1; now += 1 / 120.0) if (inputs.Next(now, false) is { } wish) { if (wish.Run) { asked++; inputs.Later(now); } else inputs.Took(wish, now); }
        Check(asked is > 2 and <= 6, $"asked {asked} times in a second"); Equal(K2InputsStep(inputs, now + 1), new InputWish(K2InputsLook, "[7]", true), "a turn is forgotten");
    }

    // A script that does more than read, or of which that is not known yet, never runs from a control. It keeps the values for its own key.
    private static void K2InputsWhatDoesMoreThanReadIsNotRun()
    {
        const string Why = "it does more than read, so only its own key or button runs it";
        ScriptInputs inputs = K2InputsOf(K2InputsAnswer(K2InputsCommand(K2InputsNumber(), held: $"\"{Why}\""))); Equal(inputs.Commands.Count == 0 ? null : inputs.Commands[0].Line, Why);
        inputs.Turn(K2InputsLook, 0, 2); Equal(K2InputsStep(inputs, 1), new InputWish(K2InputsLook, "[2]", false)); Equal(K2InputsStep(inputs, 9), null, "it was run"); Equal(K2InputsShown(inputs), "2");
        // Its own key ran it and it only drew: from here on it runs, but no turn from before does.
        inputs.Read(K2InputsAnswer(K2InputsCommand(K2InputsNumber("2"))), false); Equal(K2InputsStep(inputs, 10), null, "an old turn runs"); inputs.Turn(K2InputsLook, 0, 3); Equal(K2InputsStep(inputs, 11), new InputWish(K2InputsLook, "[3]", true));
    }

    private static void K2InputsAnOpenValueRunsNothing()
    {
        ScriptInputs inputs = K2InputsOf(K2InputsAnswer(K2InputsCommand(K2InputsOrbit("null") + "," + K2InputsNumber("null"))));
        inputs.Turn(K2InputsLook, 0, 12); Equal(K2InputsStep(inputs, 1), new InputWish(K2InputsLook, "[12,null]", false)); Equal(inputs.Commands[0].Line, "n is not set yet; the script runs once it is"); Equal(K2InputsStep(inputs, 9), null);
        inputs.Turn(K2InputsLook, 1, 0); Equal(K2InputsStep(inputs, 10), new InputWish(K2InputsLook, "[12,0]", true)); Equal(inputs.Commands[0].Line, null);
    }

    // Escape, or a stop of the run in any other way: the turn that waits behind it does not run after all. The control still shows it.
    private static void K2InputsAStopEndsTheNextRunToo()
    {
        ScriptInputs inputs = K2InputsOf(K2InputsAnswer(K2InputsCommand(K2InputsNumber()))); Check(!inputs.Drop(), "nothing waited");
        inputs.Turn(K2InputsLook, 0, 2); Equal(K2InputsStep(inputs, 1)?.Run, true); inputs.Turn(K2InputsLook, 0, 3); K2InputsStep(inputs, 2, running: true); inputs.Turn(K2InputsLook, 0, 4);
        Check(inputs.Drop(), "it says that nothing waited"); Equal(K2InputsShown(inputs), "4"); Equal(K2InputsStep(inputs, 3, running: true), new InputWish(K2InputsLook, "[4]", false), "the host does not learn what is shown");
        Equal(K2InputsStep(inputs, 4), null, "a run after Escape");
        inputs.Turn(K2InputsLook, 0, 5); Equal(K2InputsStep(inputs, 5)?.Run, true); K2InputsStep(inputs, 6, running: true); inputs.Turn(K2InputsLook, 0, 6); K2InputsStep(inputs, 7, running: true);
        Equal(K2InputsStep(inputs, 8, running: false, stopped: true), null, "a run after the stop"); Equal(K2InputsStep(inputs, 9), null); Equal(K2InputsShown(inputs), "6");
        // The next turn is a wish again, although the newest run is still the one that was stopped.
        inputs.Turn(K2InputsLook, 0, 7); Equal(K2InputsStep(inputs, 10, running: false, stopped: true), new InputWish(K2InputsLook, "[7]", true));
    }

    // The click goes to the host, which gives the value back; then the script runs with it. While it waits for another click nothing runs.
    private static void K2InputsAClickFillsOneControl()
    {
        string With(string value, string number = "1") => K2InputsAnswer(K2InputsCommand(K2InputsOne("c", "cell", value, "0", "599") + "," + K2InputsNumber(number)));
        ScriptInputs inputs = K2InputsOf(With("3")); inputs.Clicked(K2InputsLook); inputs.Read(With("57"), false);
        Equal(K2InputsStep(inputs, 1), new InputWish(K2InputsLook, "[57,1]", true)); Equal(K2InputsStep(inputs, 2), null);
        inputs.Clicked(K2InputsLook); inputs.Read(With("57"), false); Equal(K2InputsStep(inputs, 3), new InputWish(K2InputsLook, "[57,1]", true), "the same cell once more");
        inputs.Clicked(K2InputsLook); inputs.Read(With("58"), true); Equal(K2InputsStep(inputs, 4), null, "it waits for another click"); inputs.Read(With("59"), false); Equal(K2InputsStep(inputs, 5), null);
        inputs.Clicked(K2InputsLook); inputs.Read(With("60", "null"), false); Equal(K2InputsStep(inputs, 6), null, "a value is open");
    }

    // The solver activated a version with other parameters while a turn waited: it is not of this one. One with the same parameters keeps it.
    private static void K2InputsAnotherVersionAsksAnew()
    {
        ScriptInputs inputs = K2InputsOf(K2InputsAnswer(K2InputsCommand(K2InputsNumber()))); inputs.Turn(K2InputsLook, 0, 2); uint before = inputs.Change;
        inputs.Read(K2InputsAnswer(K2InputsCommand(K2InputsOrbit("null"))), false); Check(inputs.Change != before, "the controls are not made anew"); Equal(K2InputsShown(inputs), ""); Equal(K2InputsStep(inputs, 1), null, "a turn of the version before");
        inputs.Turn(K2InputsLook, 0, 2); inputs.Read(K2InputsAnswer(K2InputsCommand(K2InputsOrbit("4"))), false); Equal(K2InputsStep(inputs, 2), new InputWish(K2InputsLook, "[2]", true));
        inputs.Turn(K2InputsLook, 0, 3); inputs.Forget(); Equal((inputs.Commands.Count, K2InputsStep(inputs, 3)), (0, null), "another solve");
        inputs.Read(K2InputsAnswer(K2InputsCommand(K2InputsOrbit("4"))), false); Equal((inputs.Commands.Count, K2InputsStep(inputs, 4)), (1, null));
    }

    // The host refuses a value: the control shows what the host has, and the window has the reason.
    private static void K2InputsARefusedTurnGoesBack()
    {
        ScriptInputs inputs = K2InputsOf(K2InputsAnswer(K2InputsCommand(K2InputsNumber()))); inputs.Turn(K2InputsLook, 0, 2); uint before = inputs.Change;
        Equal(inputs.Next(1, false), new InputWish(K2InputsLook, "[2]", true)); inputs.Refused(inputs.Next(1, false)!.Value);
        Check(inputs.Change != before, "the refused value stays in view"); Equal((K2InputsShown(inputs), K2InputsStep(inputs, 2)), ("1", null));
    }

    // Letters in a box stay through every answer of the host. What the solver did not touch follows the control.
    private static void K2InputsTypingStays()
    {
        var box = new TypedBox(); Equal(box.Put("33", ""), "33"); Check(!box.Typed("33"), "nothing was typed"); Equal(box.Put("33", "33"), null, "it is written in each frame"); Equal(box.Put("12", "33"), "12");
        Check(box.Typed("1"), "typed"); Equal(box.Put("12", "1"), null, "letters are lost"); Equal(box.Put("13", "1"), null, "letters are lost to another value"); Equal(box.Put("1", "1"), null); Equal(box.Put("2", "1"), "2", "a taken number follows again");
        Check(box.Typed("007"), "typed"); box.Took("007"); Check(!box.Typed("007"), "it is taken again at each look"); Equal(box.Put("7", "007"), "7");
    }

    // Values under a name come back after a restart, in their order, and are gone when they are removed.
    private static void K2InputsNamedValuesAreKept()
    {
        using var temp = new TestFolder(); ScriptControls look = ScriptControls.Of(K2InputsAnswer(K2InputsCommand(K2InputsOrbit() + "," + K2InputsNumber("5000000000"))))[0];
        SolveScripts Opened() { var scripts = new SolveScripts(); Equal(scripts.Open(temp.Path), null); return scripts; }
        string Names(SolveScripts of) => string.Join("|", of.Sets(look).Select(set => $"{set.Name}={string.Join(",", set.Values)}"));
        SolveScripts one = Opened(); Equal(Names(one), ""); Equal(one.Keep(look, " Corner ring "), null); Equal(one.Keep(look.With(new long?[] { 4, 2 }), "x"), null); Equal(one.Keep(look.With(new long?[] { 1, 2 }), "Corner ring"), null, "the same name");
        Equal(Names(one), "Corner ring=1,2|x=4,2"); Equal(Names(Opened()), "Corner ring=1,2|x=4,2", "after a restart");
        Equal(one.Keep(look, "  "), "write a name for these values first"); Equal(one.Keep(look.With(new long?[] { 1, null }), "y"), "n is not set yet"); Equal(Names(one), "Corner ring=1,2|x=4,2");
        Equal(one.Remove(look, "Corner ring"), null); Equal(one.Remove(look, "not there"), null); Equal(Names(Opened()), "x=4,2"); one.Remove(look, "x"); Equal(Names(Opened()), "");
        // Without a folder nothing is written, and that is said.
        var none = new SolveScripts(); none.Open(null); Check(none.Keep(look, "a") != null, "a name that is kept nowhere is not said");
    }

    // A version with other parameters does not get them, and the first gets them again; a value that a parameter cannot be is not offered; another solve has its own.
    private static void K2InputsNamedValuesAreOfTheirScript()
    {
        using var temp = new TestFolder(); string Made(string name) => Directory.CreateDirectory(Path.Combine(temp.Path, name)).FullName; var scripts = new SolveScripts(); scripts.Open(Made("a"));
        ScriptControls Of(string parameters, string row = K2InputsLook) => ScriptControls.Of(K2InputsAnswer(K2InputsCommand(parameters, row)))[0];
        scripts.Keep(Of(K2InputsNumber("40")), "forty"); Equal(scripts.Sets(Of(K2InputsNumber())).Count, 1);
        Equal((scripts.Sets(Of(K2InputsOne("n", "orbit", "1", "0", "34"))).Count, scripts.Sets(Of(K2InputsNumber(), "tool.b.at")).Count, scripts.Sets(Of(K2InputsOne("n", "number", "1", "0", "39"))).Count), (0, 0, 0));
        scripts.Open(Made("b")); Equal(scripts.Sets(Of(K2InputsNumber())).Count, 0, "another solve"); scripts.Open(Made("a")); Equal(scripts.Sets(Of(K2InputsNumber())).Count, 1);
    }

    // What needs the engine and the host: a turn goes to the host before its row is sent, a run that did not start leaves no inputs behind, Escape lets the
    // waiting turn go and still answers for the click alone, and another solve gets none of it. Nothing of the panel sends a row.
    private static void K2InputsTheWindowsOwnPart()
    {
        string views = Repo("renderer/shell/project/ShellAdapters.Views.cs").Replace("\r\n", "\n"), panel = Repo("renderer/shell/project/Editor/ScriptControlsPanel.cs"), editor = Repo("renderer/shell/project/Editor/EditorPanel.cs").Replace("\r\n", "\n");
        K2P4InOrder(K2P4Body(views, "private void Turned(HostLibrary library, AdapterSeat seat)"), "a turn", "Inputs.Next(now,", "seat.Busy() ?? ShellAdapters.Services.Held()", "library.OwnViewHold(seat.Host, wish.Row, wish.Values, wish.Run)", "Inputs.Later(now);", "Inputs.Refused(wish);",
            "Inputs.Took(wish, now);", "Inputs.Drop();", "!Sent(seat, row, UserEvent.Click(\"script input\"))", "library.OwnViewLeave(seat.Host, 0, false);");
        K2P4InOrder(K2P4Body(views, "public void Step(ulong adopted)"), "a frame", "Inputs.Read(_view.Inputs, _view.Asks != null);", "return;", "Give(library, seat);", "Again(library, seat);", "Turned(library, seat);");
        K2P4InOrder(K2P4Body(views, "public bool Escape()"), "Escape", "Inputs.Drop();", "_view.Asks is not { } asks", "return false;");
        K2P4InOrder(K2P4Body(editor, "public void Forget()"), "another solve", "if (_registered.In(Open))", "ShellAdapters.Views.Inputs.Forget();", "Placed();");
        foreach (string sends in new[] { "Sent(", "Invoke(", ".Send(", "OwnViewHold(", "SetProgram(" }) Check(!panel.Contains(sends, StringComparison.Ordinal), "the controls send " + sends);
    }

    // Many turns are not many lines: a run by a control that drew has none, and one that failed or gave a value has its lines as ever.
    private static void K2InputsTheConsoleIsNotFilledByTurns()
    {
        string By(string end, string control = "true") => end[..^1] + $$""","control":{{control}}}""";
        int Lines(params string[] ends) { var read = new RunEnds(); int lines = read.Read(K2Ends(1, ends)).Count; Equal((read.Last, read.Left.Count), ((ulong)ends.Length, lines)); return lines; }
        string Drew(ulong number) => K2End(number, "null", type: "Unit"); int own = Lines(Drew(1)); Check(own > 0, "a run by its key has no line"); Equal(Lines(By(Drew(1), "false")), own);
        Equal(Lines(By(Drew(1)), By(Drew(2))), 0, "a turn fills the Console"); Equal(Lines(By(Drew(1)), By(Drew(2), "false")), own);
        Check(Lines(By(K2End(1, "", status: "failed", code: "PS1:x", detail: "why", type: "Unit"))) > 0, "a failed run is not told"); Check(Lines(By(K2End(1, "7", type: "Nat"))) > 0, "what it returned is lost");
    }

    // A script that waits for its click tells what it has so far, also a number that is larger than a piece's.
    private static void K2InputsALargeNumberIsRead()
    {
        var view = new OwnView(); view.Read("""{"run":null,"drawing":null,"asks":{"number":1,"row":"tool.look.at","name":"c","kind":"cell","given":[["n",5000000000]]},"again":null,"inputs":[]}""", _ => null);
        Check(view.Asks!.More.StartsWith("n is 5000000000. ", StringComparison.Ordinal), view.Asks.More); Equal(view.Inputs, "[]"); view.Forget(); Equal(view.Inputs, null);
        // A cell is what was clicked, a piece the whole that it belongs to.
        view.Read("""{"run":null,"drawing":null,"asks":{"number":1,"row":"tool.look.at","name":"c","kind":"cell","given":[]},"again":null}""", _ => null); view.Clicked(0, null); view.Clicked(1, (7, 3), 433 * 57); Equal(view.Gift, new OwnGift(0, 433 * 57, 3));
        view.Read("""{"run":null,"drawing":null,"asks":{"number":2,"row":"tool.look.at","name":"p","kind":"piece","given":[]},"again":null}""", _ => null); view.Clicked(1, null); view.Clicked(2, (7, 3), 433 * 57); Equal(view.Gift, new OwnGift(0, 7, 3));
    }
}
