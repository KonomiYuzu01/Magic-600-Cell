using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;
using Magic600.Chrome;
using Magic600.Shell.Editor;

// K2: small faults that an ordinary solve meets, one test for each. The rules are the models'; the control that follows one is
// held by its source here, and runs in Godot (app/Live) or in the window.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2TidyTests() => new (string, Action)[]
    {
        (nameof(K2TidyAnOpenedFieldTakesTheKeys), K2TidyAnOpenedFieldTakesTheKeys),
        (nameof(K2TidyTheDraftsMarkIsReadOutOfSight), K2TidyTheDraftsMarkIsReadOutOfSight),
        (nameof(K2TidyALongWordsFieldKeepsTheKeysOfATextOnly), K2TidyALongWordsFieldKeepsTheKeysOfATextOnly),
        (nameof(K2TidyABoxThatIsTypedInStaysBuilt), K2TidyABoxThatIsTypedInStaysBuilt),
        (nameof(K2TidyTheSeedsTextGivesTheKeysBack), K2TidyTheSeedsTextGivesTheKeysBack),
        (nameof(K2TidyThePressedNumberIsTheOneThatIsRead), K2TidyThePressedNumberIsTheOneThatIsRead),
        (nameof(K2TidyAStrayEnterKeepsTheRoles), K2TidyAStrayEnterKeepsTheRoles),
        (nameof(K2TidyTheWindowsOwnPaneIsToldAsTheWindows), K2TidyTheWindowsOwnPaneIsToldAsTheWindows),
        (nameof(K2TidyTheSaveRowSaysWhatItSaves), K2TidyTheSaveRowSaysWhatItSaves),
        (nameof(K2TidyAFileHasTheDayThatTheRecordShows), K2TidyAFileHasTheDayThatTheRecordShows),
        (nameof(K2TidyAWantedPieceOfAnotherOrbitIsNamed), K2TidyAWantedPieceOfAnotherOrbitIsNamed),
        (nameof(K2TidyEnterTakesNoWordThatNobodySaw), K2TidyEnterTakesNoWordThatNobodySaw),
        (nameof(K2TidyARunOfAnotherTextSaysSoEachTime), K2TidyARunOfAnotherTextSaysSoEachTime),
    };

    private static TimeZoneInfo K2TidyZone(int hours) => TimeZoneInfo.CreateCustomTimeZone("test" + hours, TimeSpan.FromHours(hours), "test", "test");

    // A press on a phase opens its field, and the next letters turned the puzzle.
    private static void K2TidyAnOpenedFieldTakesTheKeys()
    {
        var host = new K2DraftHost(); SolveDraft line = host.Line;
        string? After(string row, string? argument) { line.Press(row, argument); return line.Takes(row, argument); }
        Equal(After(SolveDraft.PhaseRow, "open:Core"), "Core", "a press that opens"); Equal(After(SolveDraft.PhaseRow, "open:Core"), null, "a press that closes");
        Equal(After(SolveDraft.PhaseRow, "open:Core"), "Core"); Equal(After(SolveDraft.PhaseRow, "open:Cleanup"), "Cleanup", "from one phase to the next");
        host.Refuses = "not now"; Equal(After(SolveDraft.PhaseRow, "open:Prepare"), null, "a refused choice"); Equal(host.Phase("Cleanup").Open, true);
        // Only a press that opens one: a choice without it, and what is done in the open field, take no key away from the turns.
        foreach (var (row, argument) in new (string, string?)[] { (SolveDraft.PhaseRow, "Cleanup"), (SolveDraft.PhaseRow, null), (SolveDraft.EditRow, "drop:Cleanup"), (SolveDraft.RouteRow, "draft") }) Equal(After(row, argument), null, row + " " + argument);
        Equal(After(SolveDraft.EditRow, null), null, "the key that closes the field"); Check(After(SolveDraft.EditRow, null) is { } opened && host.Phase(opened).Open, "the key that opens it");
        // The adapter: once the field stands; after a click not where a view stays chosen, since a key that turns there would be lost.
        K2P4InOrder(Repo(K2P4Shell + "ShellAdapters.Draft.cs"), "the field after a press", "_model?.Press(command, argument);", "_model?.Takes(command, argument) is { } phase", "argument is null || _seat?.Frame.Choice is not { Kept: true }", "line.FocusField(phase);", ".CallDeferred();");
        Check(Read("app/Chrome/Ui/DraftLine.cs").Contains("if ((phase ?? box.Name) == box.Name && box.Entry.IsVisibleInTree()) box.Field.GrabFocus();", StringComparison.Ordinal), "a field out of sight, or another phase's, takes the keys");
    }

    // The commit bar shows the draft's mark with the draft's line out of sight, so the draft is read there too.
    private static void K2TidyTheDraftsMarkIsReadOutOfSight()
    {
        var host = new K2DraftHost(); Equal(host.Mark, null, "there is no draft");
        host.Writes("Core", K2DraftHost.Turns(1)); host.Asked.Clear();
        host.Line.Step(false, false); host.Line.Step(false, true, true); Equal(host.Asked.Count, 0, "it reads for no mark, or while a key is on its way");
        int told = 0; host.Line.Changed += () => told++;
        host.Line.Step(false, false, true); Sequence(host.Asked, new[] { "draft.phases" }); Equal((host.Mark, told), ("Draft · unchecked", 1), "the mark of a draft that is not in sight");
        for (int i = 0; i < 5; i++) host.Line.Step(false, false, true); Equal((host.Asked.Count, told), (1, 1), "it reads without a change, or more than the mark needs");
        host.Writes("Core"); host.Line.Step(false, false, true); Equal(host.Mark, null, "a draft that went");
        Check(Repo(K2P4Shell + "ShellAdapters.Draft.cs").Contains("_bar is { Model: { Pending: null, Working: null } } bar && bar.IsVisibleInTree());", StringComparison.Ordinal), "the draft is not told whether its mark has room");
    }

    // The field of a long word swallowed every key but Tab and Esc.
    private static void K2TidyALongWordsFieldKeepsTheKeysOfATextOnly()
    {
        foreach (string key in new[] { "F1", "F6", "F12", "Shift+F6", "Ctrl+F6", "Alt+F4", "Ctrl+K", "Ctrl+S", "Ctrl+B", "Ctrl+Shift+S", "Ctrl+Space", "Ctrl+1", "Ctrl+Alt+Z", "Ctrl+Alt+Y" }) Check(!KeyMapModel.FieldKeeps(key), key + " does not reach the window");
        // What a text takes stays with it: nothing here turns the puzzle, undoes a turn, previews or commits.
        foreach (string key in new[] { "J", "Shift+J", "F", "1", "Kp 1", "Space", "Slash", "Shift+Slash", "Enter", "Kp Enter", "Shift+Enter", "Ctrl+Enter", "Ctrl+Shift+Enter", "Ctrl+Kp Enter", "Ctrl+Z", "Ctrl+Y", "Ctrl+Shift+Z", "Ctrl+X", "Ctrl+C", "Ctrl+V", "Ctrl+A",
            "Left", "Ctrl+Left", "Ctrl+Shift+Right", "Home", "Ctrl+End", "PageUp", "Delete", "Ctrl+Delete", "Backspace", "Ctrl+Backspace", "Shift+Insert", "Ctrl+Insert", "Alt+N", "Shift+N" }) Check(KeyMapModel.FieldKeeps(key), key + " leaves the text");
        // Every row that a typing key, Enter or Ctrl+Z runs in the window is among those kept (Q3.2: Ctrl+K reaches the finder everywhere).
        string[] keys = JsonDocument.Parse(Read("data/design/keymap.json")).RootElement.GetProperty("bindings").EnumerateArray().Select(row => row.GetProperty("key").GetString()!).ToArray(); Check(keys.Contains("Ctrl+Z") && keys.Contains("Shift+Enter"), "the fixture: the window's keys");
        foreach (string key in keys.Where(key => key != "Ctrl+K" && !key.StartsWith("Ctrl+Alt+", StringComparison.Ordinal) && !Regex.IsMatch(key, @"\AF\d+\z"))) Check(KeyMapModel.FieldKeeps(key), key + " runs its row out of the text");
    }

    // A box of the research pane was lost when its line was scrolled out of sight, and the next keys went to the puzzle.
    private static void K2TidyABoxThatIsTypedInStaysBuilt()
    {
        ResearchModel model = ResearchSample(); int boxes = 0;
        void Every(IReadOnlyList<ResearchLine> lines)
        {
            for (int at = 0; at < lines.Count; at++)
                foreach (ResearchControl box in model.Controls(lines[at]).Where(control => control.TakesText))
                {
                    boxes++; string typing = ResearchModel.BoxOf(lines[at], box);
                    for (int first = 0; first < lines.Count; first++) Equal(model.Aside(lines, typing, first, 3), at >= first && at < first + 3 ? null : at, $"the line of {box.Label} from line {first}");
                    // Folded, it is gone, and nobody types.
                    Equal(model.Aside(lines.Where(line => line != lines[at]).ToArray(), typing, 0, 1), null, "a line that is gone");
                }
            Equal(model.Aside(lines, "", 0, 1), null, "nobody types"); Equal(model.Aside(lines, "no box", 0, 1), null);
        }
        model.Execute(ResearchRows.Runs, null); Every(model.Lines()); model.Execute(ResearchRows.Records, null); model.Execute(ResearchRows.Open, ResearchModel.Ref(model.Records[0])); Every(model.Lines());
        Check(boxes >= 4, "the sample has too few boxes: " + boxes);
        K2P4InOrder(Read("app/Chrome/Ui/ResearchPane.cs"), "the box beside the list", "view.IsAncestorOf(typing)", "model.Aside(lines, at, First, count)", "aside.AddChild(Line(", "view.FindChildren(", "box.GrabFocus(); box.CaretColumn = caret;", "box.TextChanged += _ =>", "ScrollTo(back)");
    }

    // A click in the seed's text left the keyboard in a text that takes nothing.
    private static void K2TidyTheSeedsTextGivesTheKeysBack()
    {
        foreach (string key in new[] { "Ctrl+C", "Ctrl+A", "Ctrl+Insert", "Left", "Shift+Right", "Ctrl+Shift+Left", "Up", "Down", "Home", "Ctrl+End", "PageUp", "PageDown", "Shift", "Ctrl+Ctrl", "Ctrl", "Alt" }) Check(KeyMapModel.ReadKeeps(key), key + " is not the text's any more");
        foreach (string key in new[] { "Escape", "J", "Shift+N", "1", "Space", "Enter", "Shift+Enter", "Ctrl+Enter", "Ctrl+Z", "Ctrl+Y", "Ctrl+Alt+Z", "F1", "F6", "Alt+N", "Tab", "Delete", "Ctrl+S", "Alt+Left" }) Check(!KeyMapModel.ReadKeeps(key), key + " is lost in a text that is only read");
        Check(Read("app/Chrome/Ui/OrbitPage.cs").Contains("new ReadText { Name = ReferenceName,", StringComparison.Ordinal), "the seed is another text");
        string text = Read("app/Chrome/Ui/ReadText.cs"); K2P4InOrder(text, "the text that is only read", "public override void _Input(InputEvent @event)", "if (!HasFocus()) return;", "!KeyMapModel.ReadKeeps(", "HasPoint(press.Position)", "if (goes) ReleaseFocus();");
        Check(!Regex.IsMatch(text, "SetInputAsHandled|AcceptEvent"), "the text spends the key that it gives back");
    }

    // On a narrow rail a number is wider than its cell: a press on it took the neighbour.
    private static void K2TidyThePressedNumberIsTheOneThatIsRead()
    {
        const float Name = 12; const int All = OrbitAtlas.Count;
        foreach (float rail in new[] { 150f, 175f, 210f, 280f, 350f, 419f, 420f, 700f, 1400f })
            for (int working = -1; working < All; working++)
            {
                float step = rail / All; int? now = working < 0 ? null : working; int[] named = Enumerable.Range(0, All).Where(i => RailTicks.Named(i, now, Name, step)).ToArray();
                foreach (int i in named)
                    for (float x = RailTicks.From(i, Name, step, rail) + .25f; x < RailTicks.From(i, Name, step, rail) + Name; x += 1) if (!named.Any(on => on > i && x >= RailTicks.From(on, Name, step, rail))) Equal(RailTicks.At(x, true, All, now, Name, rail), i, $"the number {i} at {x} of {rail}, working {working}");
                // Below the numbers, and between two of them, the cell under the pointer.
                for (float x = .25f; x < rail; x += 1.5f)
                {
                    int cell = (int)(x / step); Equal(RailTicks.At(x, false, All, now, Name, rail), cell, $"the cell at {x} of {rail}");
                    if (step >= Name || !named.Any(i => RailTicks.From(i, Name, step, rail) is var from && x >= from && x < from + Name)) Equal(RailTicks.At(x, true, All, now, Name, rail), cell, $"beside the numbers at {x} of {rail}");
                }
            }
        Equal((RailTicks.At(-1, true, All, null, Name, 350), RailTicks.At(351, true, All, null, Name, 350)), (null, null), "outside the rail");
        // The drawing and the press ask the same two rules.
        K2P4InOrder(Read("app/Chrome/Ui/OrbitRail.cs"), "the rail's numbers", "RailTicks.At(at.X, at.Y < FontSize + 2, all.Count, working, name, Size.X)", "(int cut, float name, int? working) = Names(all);", "RailTicks.From(i, name, step, Size.X)");
    }

    // The rail's question gave the keyboard to its Yes.
    private static void K2TidyAStrayEnterKeepsTheRoles()
    {
        string rail = Read("app/Chrome/Ui/OrbitRail.cs"); Check(rail.Contains("no.Pressed += Decline;", StringComparison.Ordinal) && rail.Contains("if (no.IsVisibleInTree()) no.GrabFocus();", StringComparison.Ordinal), "the question's No has not the keyboard");
        Check(!rail.Contains("yes.GrabFocus", StringComparison.Ordinal), "the question's Yes has the keyboard");
    }

    // A pane that the window opens or closes by itself was told as a change of the solver's, with both views marked.
    private static void K2TidyTheWindowsOwnPaneIsToldAsTheWindows()
    {
        const string Undo = "Ctrl+Alt+Z"; var desk = new ChangeDesk(); LayoutChanges changes = desk.Changes; FrameModel model = desk.Model;
        // The solver's arrangement stands, so there is nothing of this to undo.
        Check(desk.Step(() => model.Bring("preview")), "the window's own change is not told"); Equal(changes.Text(Undo, true), "Layout: opened Preview by the window"); Equal(changes.Marked.Count, 0, "it marks a view");
        desk.Pause(); Check(desk.Step(() => model.Itself(() => model.Close("preview"))), "it is not told"); Equal(changes.Text(Undo, true), "Layout: closed Preview by the window"); Equal(changes.Marked.Count, 0);
        // A pane that the solver had placed goes from their arrangement too, and that is a step of the layout history.
        desk.Pause(); Check(desk.Step(() => model.Itself(() => model.Close("canvas"))), "it is not told"); Equal(changes.Text(Undo, true), "Layout: closed Canvas by the window; undo Ctrl+Alt+Z"); Equal(changes.Marked.Count, 0);
        // A press of the pointer that the window answers is the pointer's.
        desk.Pause(); Check(desk.Step(() => model.Bring("canvas"), pointer: true) && changes.Line == null, "the pointer's own step is named");
        // What the solver did is told as before: by a key, by a row without one, and after a change of the window's.
        desk.Pause(); Check(desk.Step(() => model.Itself(() => model.Close("canvas")), "Escape"), "a key's change is not told"); Equal(changes.Text(Undo, true), "Layout: closed Canvas by Escape; undo Ctrl+Alt+Z"); Check(changes.Marked.Count > 0, "a key's change marks nothing");
        desk.Pause(); Check(desk.Step(() => model.Close("editor")), "a row's change is not told"); Equal(changes.Text(Undo, true), "Layout: closed Editor; undo Ctrl+Alt+Z"); Check(changes.Marked.Count > 0, "a row's change marks nothing");
        desk.Pause(); Check(desk.Step(() => model.SetFocusMode(true)), "focus is not told"); Equal(changes.Text(Undo, true), "Focus: on; undo Ctrl+Alt+Z");
        Check(Read("app/Chrome/Ui/ChromeFrame.cs").Contains("Tokens.Density, Labels, Model.Arranged());", StringComparison.Ordinal), "the frame does not tell the two apart"); K2P4InOrder(Read("app/Chrome/Ui/ChromeFrame.cs"), "who changes the layout", "changes.Itself = () => Model.ByItself;", "changes.See(LayoutFacts());");
    }

    private static void K2TidyTheSaveRowSaysWhatItSaves()
    {
        string says = JsonDocument.Parse(Read("data/design/command-labels.json")).RootElement.GetProperty("help").GetProperty(LibraryModel.SaveRow).GetString()!;
        Check(!says.Contains("preview", StringComparison.Ordinal), "the row saves no previewed word: " + says);
        // The three that it takes in a solve (SolveMacros).
        foreach ((string argument, string word) in new[] { ("phase:Core", "a phase of the draft"), ("entries:3-5", "a stretch of the History"), ("rec:one", "a recording") }) Check(SolveMacros.Handles(LibraryModel.SaveRow, argument) && says.Contains(word, StringComparison.Ordinal), "it does not say " + word);
        Check(says.EndsWith("Saving does not select, insert or run it.", StringComparison.Ordinal), says);
    }

    // The name of a record's file had the day of UTC, and the record beside it the solver's.
    private static void K2TidyAFileHasTheDayThatTheRecordShows()
    {
        foreach ((int hours, string last, string day) in new[] { (8, "2026-12-26T17:09:00Z", "2026-12-27"), (-8, "2026-12-27T01:09:00Z", "2026-12-26"), (0, "2026-12-27T01:09:00Z", "2026-12-27") })
        {
            var host = new K2RecHost(zone: K2TidyZone(hours)); (host.Value["last"], host.Value["file"]) = (last, "600-cell-solve-" + last[..10] + ".json"); host.Lay(true, "mixed", new[] { K2RecStep(20, last, 7) }); host.Solve.Turn(); host.Step();
            Equal(host.Model.File()!.Name, $"600-cell-solve-{day}.json", "the whole solve"); host.Model.Choose(host.Of(20)); Equal(host.Model.File()!.Name, $"600-cell-solve-{day}.json", "a stretch");
            Check(RecordText.Title(host.Model.Shown!, host.Of(20), K2TidyZone(hours)).Contains(day, StringComparison.Ordinal), "the record shows another day");
            // Where the host tells no time, its own name stays.
            host.Value["last"] = null; host.Solve.Turn(); host.Step(); host.Model.Choose(host.Whole); Equal(host.Model.File()!.Name, "600-cell-solve-" + last[..10] + ".json");
        }
    }

    private static void K2TidyAWantedPieceOfAnotherOrbitIsNamed()
    {
        static string Said(K2StripHost host) => string.Join("; ", host.Strip.Problems().Select(one => one.Text));
        static string Bad(K2StripHost host) => string.Join(" ", host.Strip.Cells().Where(cell => cell.State == "invalid").Select(cell => cell.Slot));
        K2StripHost host = K2StripOpen(one => one.Wanted = 9000); Equal((Said(host), Bad(host)), ("Wanted is of O12, and the Target is in O33", "wanted")); Equal((host.Strip.Note, host.Sent.Count), (null, 0), "the strip says something else, or corrects the role");
        // Nothing is guessed: no Target, or an orbit that is not known yet.
        Equal(Said(K2StripOpen(one => (one.Wanted, one.Target) = (9000, null))), ""); Equal(Said(K2StripOpen(one => one.Wanted = 9000, _ => null)), ""); Equal(Said(K2StripOpen(one => one.Wanted = 9000, at => at == 9000 ? null : 33)), "");
        Equal(Said(K2StripOpen()), "", "a piece of the Target's own orbit"); Equal(Said(K2StripOpen(one => (one.Wanted, one.Orbit) = (9000, null))), "Wanted is of O12, and the Target is in O33", "with no working orbit");
    }

    // The words came just before Enter, which then took one instead of beginning a line.
    private static void K2TidyEnterTakesNoWordThatNobodySaw()
    {
        var words = new OfferedWords(); Check(!words.EnterTakes(9), "it takes a word with no list open");
        // The frame that lays the list in looked before it; the next look is the first at a list that was drawn.
        words.Look(false, 10); Check(!words.EnterTakes(10.01), "Enter in the frame that opened the list"); words.Look(true, 10.02); Check(!words.EnterTakes(10.03), "Enter just after it");
        foreach (double now in new[] { 10.1, 10.2, 10.3 }) words.Look(true, now); Check(!words.EnterTakes(10.31) && words.EnterTakes(10.02 + OfferedWords.Moment + .001), "a list that stands is never taken from, or too early");
        // Another list has its own moment.
        words.Look(false, 11); Check(!words.EnterTakes(11), "a list that went"); words.Look(true, 11.1); Check(!words.EnterTakes(11.2) && words.EnterTakes(11.5), "the next list");
        string panel = Repo(K2ModulesPanel); K2P4InOrder(panel, "Enter in the field", "_code.GuiInput += e =>", "Keycode: Godot.Key.Enter or Godot.Key.KpEnter } && Offers && !_offered.EnterTakes(Now)) _code.CancelCodeCompletion();");
        K2P4InOrder(panel.Split("public void OnFrame(")[1], "the look at the list", "_offered.Look(Offers, Now);", "Sync();", "Take();"); Check(!Regex.IsMatch(panel, @"Key\.Tab"), "Tab does not take a word at once");
    }

    // The second run with the same answer did not say that it ran another text than the one shown.
    private static void K2TidyARunOfAnotherTextSaysSoEachTime()
    {
        string panel = Repo(K2ModulesPanel); K2P4InOrder(panel, "the line is counted", "internal void Say(string text)", "_says++;", "_status.Text =");
        K2P4InOrder(panel.Split("private void Pump()")[1], "a run of another text", "newest.RootElement.GetProperty(\"result\"), _says);", "Shown(run, result);", "if (_says != said && run.GetProperty(\"status\").GetString() == \"completed\" && result.GetProperty(\"source\").GetString() != _document)", "it ran the activated version, not the text that is shown");
        Check(!panel.Contains("_status.Text != said", StringComparison.Ordinal), "the same answer twice is taken for no answer");
    }
}
