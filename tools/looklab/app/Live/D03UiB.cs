using System;
using System.Collections.Generic;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// ADR-D03, track B (the preview and session model): its headless UI checks, which the d03-ui mode calls once on the mounted frame
// (Entry.cs, D03UiChecks; build step A0). A failed check throws with the fault's name, as LiveChecks does.
internal static class D03UiB
{
    public static void Run(Node host, ChromeFrame frame, string fault)
    {
        ScriptTablesTreesAndPlaceholder(host, frame, fault);
        CyclesDrawsThreePanesOnOneLayout(host, frame, fault);
        EachToolFillsItsSlotInItsPanel(host, frame, fault);
        PromoteNamesAndSavesThePreview(host, frame, fault);
        HistoryEntriesCopySaveAndReplay(host, frame, fault);
        K2DraftUi.Run(host, frame, fault);
    }

    // B16 (ADR-D01.15; D03-P-27): an open entry of the History dock carries three tools, and each raises a row with
    // the entry as "history:<id>". Copy puts the entry's script text on the clipboard; Replay brings its moves back as
    // a preview and commits nothing; Save asks for a name in the entry and saves the entry's word as a macro of the
    // Library. A typed row names several entries, read in their order in the history. A row that names no entry of
    // the line is refused with its reason. The history is read and never written, and the sample is left as it was.
    private static void HistoryEntriesCopySaveAndReplay(Node host, ChromeFrame frame, string fault)
    {
        LabKit kit = LabFrame.KitOf(frame); LabSolve solve = LabFrame.SolveOf(frame); LabDemo demo = LabFrame.DemoOf(frame);
        string layout = frame.Model.Store(); string? selected = solve.Library.Selected; int records = solve.Library.Records.Count;
        HistoryPanel dock = demo.History; MoveHistory moves = demo.Moves; int revision = moves.Revision, count = moves.Entries.Count;
        HistoryEntry hand = moves.Entries.First(e => e.Origin == "hand"), macro = moves.Entries.First(e => e.Origin == "macro");
        bool wasOpen = dock.IsOpen(macro.Id); string? chosen = dock.Selected;
        Action<string>? clipboard = demo.Clipboard; var copies = new List<string>(); demo.Clipboard = copies.Add;
        const string name = "From history", both = "From two entries", label = "Copy history entries as script";
        HBoxContainer? Row() => Find<HBoxContainer>(dock).SingleOrDefault(row => row.HasMeta("tools_of") && (string)row.GetMeta("tools_of") == macro.Id);
        Button Tool(string starts) => Find<Button>(Row() ?? throw Fail(fault, "the open entry has no tools")).SingleOrDefault(b => b.TooltipText.StartsWith(starts, StringComparison.Ordinal))
            ?? throw Fail(fault, "the entry has no tool: " + starts);
        void Press(string starts) { Tool(starts).EmitSignal(BaseButton.SignalName.Pressed); frame.Flush(); }
        LineEdit Field() => dock.FindChild(HistoryPanel.NameField, true, false) as LineEdit ?? throw Fail(fault, "the entry has no name field");
        void Enter(string text) { LineEdit field = Field(); field.Text = text; field.EmitSignal(LineEdit.SignalName.TextSubmitted, text); frame.Flush(); }
        try
        {
            Require(demo.Preview.Pending == null && dock.Naming == null && !dock.ShowLayout && !dock.PlainList, fault, "the fixture: a preview is pending, or the dock is not on its moves");
            Require(moves.Entries.ToList().IndexOf(hand) < moves.Entries.ToList().IndexOf(macro), fault, "the fixture: the sample's hand entry is not before its macro entry");
            if (frame.Model.Docks[DockSide.Right].Open != demo.HistoryDock) { frame.Model.ShowDock(DockSide.Right, demo.HistoryDock); frame.Flush(); }
            dock.Select(null);
            if (wasOpen) { kit.Run("history.entry.toggle", macro.Id); frame.Flush(); }
            Require(Row() == null, fault, "a closed entry carries the tools");
            kit.Run("history.entry.toggle", macro.Id); frame.Flush();
            Require(Row() != null && Find<Button>(Row()!).Count() == 3 && Find<Button>(Row()!).All(b => !b.Disabled), fault, "the open entry does not carry its three tools");

            // Copy: the entry's script text, by the tool and by a typed row of two entries in their order in the history.
            Press("Copy");
            Require(copies.Count == 1 && copies[0] == HistoryWord.Script(macro) && demo.Copied == copies[0] && frame.Message == $"History: copied {macro.Id} as script text ({macro.Moves.Count} moves)", fault,
                "Copy did not put the entry's script text on the clipboard: " + frame.Message);
            kit.Run(HistoryWord.CopyRow, $"history:{macro.Id},{hand.Id}"); frame.Flush();
            Require(copies.Count == 2 && copies[1] == HistoryWord.Script(hand) + HistoryWord.Script(macro), fault, "two entries were not copied in their order in the history");
            // With no entry named the row takes the dock's selected entry, and with none selected it says so.
            kit.Run(HistoryWord.CopyRow, null); frame.Flush();
            Require(copies.Count == 2 && frame.Message == label + ": " + HistoryWord.NoEntry, fault, "history.copy with nothing named or selected was not refused: " + frame.Message);
            kit.Run(HistoryWord.CopyRow, "history:t-0099"); frame.Flush();
            Require(copies.Count == 2 && frame.Message == label + ": " + HistoryWord.NoSuch("t-0099"), fault, "history.copy of an entry the line has not was not refused: " + frame.Message);
            dock.Select(hand.Id); kit.Run(HistoryWord.CopyRow, null); frame.Flush(); dock.Select(null);
            Require(copies.Count == 3 && copies[2] == HistoryWord.Script(hand), fault, "history.copy with no entry named did not take the selected entry");

            // Replay: the entry's moves as a preview, checked like any other; nothing is committed.
            Press("Bring");
            Preview shown = demo.Preview.Pending ?? throw Fail(fault, "Replay did not bring the entry back as a preview");
            Require(shown.Moves.SequenceEqual(macro.Moves) && shown.Source == "history " + macro.Id && moves.Entries.Count == count && moves.Revision == revision, fault,
                "the replay is not the entry's moves, or it wrote the history");
            kit.Run("operation.preview", "history:t-0099"); frame.Flush();
            Require(ReferenceEquals(demo.Preview.Pending, shown) && frame.Message?.EndsWith(": " + HistoryWord.NoSuch("t-0099"), StringComparison.Ordinal) == true, fault,
                "a replay of an entry the line has not was not refused, or took the preview: " + frame.Message);

            // Save: the name field takes the tool's place; a name in use keeps it; Enter saves the entry's word.
            Press("Save");
            Require(dock.Naming == macro.Id && Field().PlaceholderText == "Macro name" && Find<Button>(Row()!).Count() == 2 && !demo.Bar.Naming, fault, "the name field does not take the Save tool's place in the entry");
            Enter("Swap pair B");
            Require(dock.Naming == macro.Id && Field().Text == "Swap pair B" && solve.Library.Records.Count == records, fault, "a name in use was saved, or closed the field");
            Enter(name);
            LibraryRecord saved = solve.Library.Records[^1];
            Require(dock.Naming == null && solve.Library.Records.Count == records + 1 && saved.Name == name && saved.IsMacro && saved.Word.SequenceEqual(macro.Moves), fault,
                "Enter did not save the entry's word under the name");
            Require(solve.Library.Selected == selected && ReferenceEquals(demo.Preview.Pending, shown) && moves.Revision == revision, fault, "saving selected a record, took the preview or wrote the history");
            Require(frame.Model.Docks[DockSide.Left].Open == "library" && ScreenText.Of(frame).Any(line => line.Text == name), fault, "the Library's dock does not show the saved macro's row");
            // A typed row of two entries and a name saves their word in the history's order. The comma has a space
            // after it, as a hand types it: the list is both entries, and the name is what follows them.
            Require(solve.SaveReason($"history:{macro.Id}, {hand.Id} {both}") == null && solve.SaveReason($"history:{macro.Id}, {both}") == HistoryWord.NoSuch("From"), fault,
                "a spaced list of entries does not read as its entries");
            kit.Run(LibraryModel.SaveRow, $"history:{macro.Id}, {hand.Id} {both}"); frame.Flush();
            Require(solve.Library.Records.Count == records + 2 && solve.Library.Records[^1] is { Name: both } two && two.Word.SequenceEqual(hand.Moves.Concat(macro.Moves)), fault,
                "two entries were not saved as one word in their order in the history");
            // With no name the typed row asks in the last of its entries; another row of the dock lets the field go, and
            // so does closing the entry.
            kit.Run(LibraryModel.SaveRow, $"history:{macro.Id},{hand.Id}"); frame.Flush();
            Require(dock.Naming == $"{hand.Id},{macro.Id}" && Field().GetParent() == Row() && solve.Library.Records.Count == records + 2, fault, "the row with no name did not ask in the last of its entries");
            Press("Copy");
            Require(dock.Naming == null && dock.FindChild(HistoryPanel.NameField, true, false) == null && copies.Count == 4, fault, "another row of the dock did not let the name field go");
            Press("Save"); kit.Run("history.entry.toggle", macro.Id); frame.Flush();
            Require(dock.Naming == null && Row() == null && !dock.IsOpen(macro.Id), fault, "the name field outlived its entry's closing");
            Require(moves.Revision == revision && moves.Entries.Count == count && solve.Library.Records.Count == records + 2, fault, "the tools wrote the history, or a field's closing saved");
            GD.Print("LOOKLAB_D03_HISTORY_TOOLS copies=" + copies.Count + " saved=" + (solve.Library.Records.Count - records) + " twists=" + saved.Word.Count);
        }
        finally
        {
            demo.Clipboard = clipboard;
            if (demo.Preview.Pending != null) kit.Run("operation.preview.cancel", null);
            solve.Library.Unsave(name); solve.Library.Unsave(both);
            if (selected != null) solve.Library.Select(selected);
            dock.LetNameGo(); dock.Select(chosen);
            if (dock.IsOpen(macro.Id) != wasOpen) kit.Run("history.entry.toggle", macro.Id);
            frame.Model.Apply(layout); frame.Flush();
        }
    }

    // B15 (ADR-D01.11, .69; D03-P-21): Promote. With no preview macro.save is refused. With one, the bar's Promote
    // raises macro.save, and the row with no name opens a name field in Promote's place (the finder's row does the
    // same); Enter raises macro.save with the name, and the preview's word is a macro of the Library, whose dock
    // shows its row. Saving selects nothing and keeps the preview. A name in use is refused and keeps the field;
    // the field lets go without saving. The sample's Library is left as it was.
    private static void PromoteNamesAndSavesThePreview(Node host, ChromeFrame frame, string fault)
    {
        LabKit kit = LabFrame.KitOf(frame); LabSolve solve = LabFrame.SolveOf(frame); LabDemo demo = LabFrame.DemoOf(frame);
        string layout = frame.Model.Store(); string? selected = solve.Library.Selected; int records = solve.Library.Records.Count;
        CommitBar bar = demo.Bar; const string name = "First cycle";
        Button Promote() => Find<Button>(bar).SingleOrDefault(b => b.TooltipText.StartsWith("Promote", StringComparison.Ordinal)) ?? throw Fail(fault, "the bar has no Promote");
        LineEdit Field() => bar.FindChild(CommitBar.PromoteField, true, false) as LineEdit ?? throw Fail(fault, "the bar has no name field");
        void Enter(string text) { LineEdit field = Field(); field.Text = text; field.EmitSignal(LineEdit.SignalName.TextSubmitted, text); frame.Flush(); }
        try
        {
            Require(demo.Preview.Pending == null && !bar.Naming, fault, "the fixture: a preview is pending");
            Require(solve.SaveReason(null) == LabSolve.NoPreview && solve.SaveReason(name) == LabSolve.NoPreview, fault, "macro.save is open with no preview");
            kit.Run(LibraryModel.SaveRow, name); frame.Flush();
            Require(solve.Library.Records.Count == records, fault, "macro.save saved with no preview");
            // A preview that is not ready is not saved: an impossible one (it moves the locked sample orbit) and a
            // stale one are refused with the status in the reason, with a name and with none.
            demo.StageTwist("twist(cell 0, axis 0, +1)"); frame.Flush();
            Preview blocked = demo.Preview.Pending ?? throw Fail(fault, "the typed twist did not stage");
            Require(blocked.Status == PreviewStatus.Impossible && solve.SaveReason(null) == LabSolve.NotReady(blocked) && solve.SaveReason(name) == LabSolve.NotReady(blocked)
                && LabSolve.NotReady(blocked).Contains("impossible", StringComparison.Ordinal), fault, "macro.save is open for an impossible preview");
            kit.Run(LibraryModel.SaveRow, name); frame.Flush();
            kit.Run(LibraryModel.SaveRow, null); frame.Flush();
            Require(solve.Library.Records.Count == records && !bar.Naming && frame.Message?.EndsWith(LabSolve.NotReady(blocked), StringComparison.Ordinal) == true, fault,
                "an impossible preview was saved, or opened the name field");
            demo.Preview.MarkStale("the fixture marks it stale");
            Preview stale = demo.Preview.Pending!;
            Require(stale.Status == PreviewStatus.Stale && solve.SaveReason(name) == LabSolve.NotReady(stale) && LabSolve.NotReady(stale).Contains("stale", StringComparison.Ordinal), fault,
                "macro.save is open for a stale preview");
            kit.Run(LibraryModel.SaveRow, name); frame.Flush();
            Require(solve.Library.Records.Count == records, fault, "a stale preview was saved");
            kit.Run("operation.preview.cancel", null); frame.Flush();
            kit.Run("operation.preview", LibraryModel.PreviewRequest("Three-cycle A")); frame.Flush();
            Preview shown = demo.Preview.Pending ?? throw Fail(fault, "the Library macro did not preview");
            Require(shown.Status == PreviewStatus.Ready && solve.SaveReason(null) == null && solve.SaveReason(name) == null && solve.SaveReason("Swap pair B") != null, fault,
                "macro.save does not read its state before the press");
            // A name of spaces alone is no name: the row is open and asks for one, as with none.
            Require(solve.SaveReason("   ") == null, fault, "a name of spaces alone is refused before the press");
            kit.Run(LibraryModel.SaveRow, "   "); frame.Flush();
            Require(bar.Naming && solve.Library.Records.Count == records, fault, "macro.save with a name of spaces did not ask for one, or saved");
            bar.LetNameGo();
            Require(!bar.Naming, fault, "the name field did not let go");
            Require(!Promote().Disabled, fault, "Promote is off for a pending preview");
            Promote().EmitSignal(BaseButton.SignalName.Pressed);
            Require(bar.Naming && Field().PlaceholderText == "Macro name" && !Find<Button>(bar).Any(b => b.TooltipText.StartsWith("Promote", StringComparison.Ordinal)), fault,
                "the name field does not take Promote's place");
            Enter("Swap pair B");
            Require(bar.Naming && Field().Text == "Swap pair B" && solve.Library.Records.Count == records, fault, "a name in use was saved, or closed the field");
            Enter("  ");
            Require(bar.Naming && solve.Library.Records.Count == records, fault, "an empty name was saved, or closed the field");
            Enter(name);
            LibraryRecord saved = solve.Library.Records[^1];
            Require(!bar.Naming && solve.Library.Records.Count == records + 1 && saved.Name == name && saved.IsMacro && saved.Word.SequenceEqual(shown.Moves), fault,
                "Enter did not save the preview's word under the name");
            Require(solve.Library.Selected == selected && ReferenceEquals(demo.Preview.Pending, shown), fault, "saving selected a record or took the preview");
            Require(frame.Model.Docks[DockSide.Left].Open == "library" && ScreenText.Of(frame).Any(line => line.Text == name), fault, "the Library's dock does not show the saved macro's row");
            // A window that folds the left dock to its rail: the save shows the Library over the fold, so the saved
            // macro's row is on the screen there too (a unit of the solve test plays in such a window).
            Window root = frame.GetTree().Root; Vector2I wide = root.Size;
            try
            {
                solve.Library.Unsave(name);
                root.Size = new Vector2I(1280, 720); frame.Invalidate(); frame.Flush();
                Require(frame.Folds(DockSide.Left) && frame.Model.Docks[DockSide.Left].Revealed == null && !solve.LibraryView.IsVisibleInTree(), fault,
                    "the fixture: a narrow window does not fold the Library to its rail");
                kit.Run(LibraryModel.SaveRow, name); frame.Flush();
                Require(solve.Library.Records.Count == records + 1 && frame.Model.Docks[DockSide.Left].Revealed == "library" && solve.LibraryView.IsVisibleInTree()
                    && ScreenText.Of(frame).Any(line => line.Text == name), fault, "in a narrow window the saved macro's row is not shown over the fold");
            }
            finally { frame.Model.Docks[DockSide.Left].Revealed = null; root.Size = wide; frame.Invalidate(); frame.Flush(); }
            // The field lets go without saving, and it goes with its preview. The row with no name opens it, as the
            // finder's row and a typed line do; so does Promote's press, which raises that row.
            kit.Run(LibraryModel.SaveRow, null); frame.Flush();
            Require(bar.Naming && solve.Library.Records.Count == records + 1, fault, "macro.save with no name did not ask for one, or saved");
            bar.LetNameGo();
            Require(!bar.Naming && !Promote().Disabled && solve.Library.Records.Count == records + 1, fault, "letting the field go saved, or left it open");
            Promote().EmitSignal(BaseButton.SignalName.Pressed);
            Require(bar.Naming, fault, "Promote did not open the field again");
            kit.Run("operation.preview.cancel", null); frame.Flush();
            Require(!bar.Naming && demo.Preview.Pending == null && bar.FindChild(CommitBar.PromoteField, true, false) == null, fault, "the name field outlived its preview");
            GD.Print("LOOKLAB_D03_PROMOTE records=" + solve.Library.Records.Count + " twists=" + saved.Word.Count);
        }
        finally
        {
            if (demo.Preview.Pending != null) kit.Run("operation.preview.cancel", null);
            solve.Library.Unsave(name);
            if (selected != null) solve.Library.Select(selected);
            frame.Model.Apply(layout); frame.Flush();
        }
    }

    // B14 (ADR-D01.76; ADR-D01.61; ADR-D01.70; D03-S-17, D03-S-02, D03-S-13): Residuals, Protection check, Macro facts,
    // Compare macros and Structure. Each mounts as a program's panel does and is framed as a built-in tool's. Its
    // panel holds the tool's slot, Run, the result's lines once it has run, the Library's signature of each macro it
    // speaks of, and its declaration. Compare macros runs once it is given a second macro. A result whose macro is
    // no longer the selected one is stale and dimmed. The state and the Library's selection are as they were.
    private static void EachToolFillsItsSlotInItsPanel(Node host, ChromeFrame frame, string fault)
    {
        LabScripts scripts = LabFrame.ScriptsOf(frame); LabSolve solve = LabFrame.SolveOf(frame);
        string slots = scripts.Slots.Store(), layout = frame.Model.Store();
        string? selected = solve.Library.Selected;
        SolvingState state = solve.Demo.State; int revision = state.Revision;
        ToolPanel Panel(string id) => Find<ScriptPanelHost>(frame).Single(h => h.PanelId == id).FindChild(ToolPanel.PanelName, true, false) as ToolPanel
            ?? throw new Exception("d03-ui B: " + id + " has no tool panel");
        static void Press(Node within, string name) =>
            ((Button)(within.FindChild(name, true, false) ?? throw new Exception("d03-ui B: " + name + " is not in the tool's panel"))).EmitSignal(BaseButton.SignalName.Pressed);
        try
        {
            Require(!Find<ToolPanel>(frame).Any(), fault, "a tool's panel shows before it is mounted");
            Require(solve.Library.Select("Three-cycle A") == null, fault, "the sample macro is not in the Library");
            int results = 0, signatures = 0;
            foreach ((BuiltInTool kind, string name, string id, _) in BuiltInTools.Table)
            {
                scripts.Mount(id); frame.Flush();
                ScriptPanelHost slot = Find<ScriptPanelHost>(frame).Single(h => h.PanelId == id);
                ToolPanel panel = Panel(id);
                ToolSlotBox box = Find<ToolSlotBox>(panel).Single();
                Require(slot.Author == AuthorClass.BuiltIn && slot.Spec?.Title == name && box.Slot == solve.Tools.Slot(kind) && panel.Shown.Kind == kind, fault,
                    name + " is not mounted as a built-in tool's slot");
                Button run = (Button)panel.FindChild(ToolPanel.RunName, true, false);
                Require(run.Text == "Run" && run.TooltipText == BuiltInTools.RunTip(name) && ((Label)panel.FindChild(ToolPanel.DeclarationName, true, false)).Text == solve.Tools.Tool(kind).Line(), fault,
                    name + "'s panel lacks Run or its declaration");
                if (kind == BuiltInTool.CompareMacros)
                {
                    // It needs a second macro: a button for each other macro of the Library, and the one pressed is taken.
                    Require(panel.Shown.Others.SequenceEqual(new[] { "Swap pair B", "Orient twin" }) && panel.Shown.Others.All(other => panel.FindChild(ToolPanel.OtherName(other), true, false) is Button), fault,
                        "Compare macros does not offer the Library's other macros");
                    Press(panel, ToolPanel.OtherName("Swap pair B")); frame.Flush();
                    panel = Panel(id);
                    Require(panel.Shown.Other == "Swap pair B" && ((Button)panel.FindChild(ToolPanel.OtherName("Swap pair B"), true, false)).ButtonPressed, fault, "Compare macros did not take the macro to compare with");
                }
                else Require(panel.FindChild(ToolPanel.OthersName, true, false) == null, fault, name + " offers macros to compare with");
                Press(panel, ToolPanel.RunName); frame.Flush();
                panel = Panel(id);
                string[] said = ScreenText.Of(panel).Select(line => line.Text).ToArray();
                Require(solve.Tools.Slot(kind).State == SlotState.Ready && panel.Shown.Lines.Count > 0 && !panel.Shown.Stale && panel.Shown.Lines.All(said.Contains)
                    && said.Contains(solve.Tools.Word(kind).Text) && said[^1] == solve.Tools.Tool(kind).Line(), fault, name + "'s run did not show its result in its panel: " + string.Join(" | ", said));
                int marks = Find<SignatureMarks>(panel).Count(), wanted = kind switch { BuiltInTool.CompareMacros => 2, BuiltInTool.ProtectionCheck or BuiltInTool.MacroFacts => 1, _ => 0 };
                Require(marks == wanted && panel.Shown.Signatures.Count == wanted, fault, name + " shows " + marks + " effect signatures, not " + wanted);
                results++; signatures += marks;
            }
            // Another macro selected: the result for the first one is stale, and its lines are dimmed.
            string facts = BuiltInTools.PanelId(BuiltInTool.MacroFacts);
            scripts.Mount(facts); frame.Flush();
            Require(solve.Library.Select("Orient twin") == null, fault, "the third sample macro is not in the Library"); frame.Flush();
            ToolPanel stale = Panel(facts);
            Require(solve.Tools.Slot(BuiltInTool.MacroFacts).State == SlotState.Stale && stale.Shown.Stale && stale.Shown.Lines.Count > 0
                && Find<Label>(stale).Where(label => label.Name.ToString().StartsWith(ToolPanel.LineName, StringComparison.Ordinal)).All(label => label.ThemeTypeVariation == "DimLabel")
                && ScreenText.Of(stale).Any(line => line.Text == "stale"), fault, "a result for another macro is not shown as stale");
            Require(solve.Library.Select("Three-cycle A") == null, fault, "the sample macro is not in the Library"); frame.Flush();
            Require(solve.Tools.Slot(BuiltInTool.MacroFacts).State == SlotState.Ready && !Panel(facts).Shown.Stale, fault, "back at its macro the result does not show again");
            Require(state.Revision == revision && solve.Demo.State == state && solve.Library.Selected == "Three-cycle A", fault, "a tool changed the state or the Library's selection");
            GD.Print("LOOKLAB_D03_TOOLS tools=" + results + " signatures=" + signatures);
        }
        finally
        {
            if (selected != null) solve.Library.Select(selected);
            scripts.Slots.Restore(slots); frame.Model.Apply(layout); frame.Flush();
        }
    }

    // B13 (ADR-D03.33; ADR-D01.76; D03-S-17): the Cycles tool's panel. It mounts as a program's panel does, by its
    // id, and is framed as a built-in tool's. Under its title are the orbits the read covers, then three panes side
    // by side, Before, Operation and After, on one layout: a slot is at the same place in each. Only Operation
    // draws arrows. An orbit's button shows that orbit, and the panel follows the Library's selection. The panes
    // take no input and the state is as it was.
    private static void CyclesDrawsThreePanesOnOneLayout(Node host, ChromeFrame frame, string fault)
    {
        LabScripts scripts = LabFrame.ScriptsOf(frame); LabSolve solve = LabFrame.SolveOf(frame);
        string slots = scripts.Slots.Store(), layout = frame.Model.Store();
        string? selected = solve.Library.Selected;
        SolvingState state = solve.Demo.State; int revision = state.Revision;
        static T Part<T>(Node within, string name) where T : Node => within.FindChild(name, true, false) as T ?? throw new Exception("d03-ui B: " + name + " is not in the Cycles panel");
        static string Want(IReadOnlyDictionary<int, int>? pieces, int slot) => pieces == null ? CyclesTool.UnknownPiece : CyclesTool.N(pieces[slot]);
        try
        {
            Require(frame.FindChild(CyclesPanel.PanelName, true, false) == null, fault, "the Cycles panel shows before it is mounted");
            Require(solve.Library.Select("Three-cycle A") == null, fault, "the sample macro is not in the Library");
            scripts.Mount(CyclesTool.PanelId); frame.Flush();
            ScriptPanelHost slot = Find<ScriptPanelHost>(frame).Single(h => h.PanelId == CyclesTool.PanelId);
            Require(slot.Author == AuthorClass.BuiltIn && slot.Spec?.Title == CyclesTool.Name && slot.Spec.Program == CyclesTool.Program, fault, "the panel is not mounted as a built-in tool's");
            // An orbit's button shows that orbit.
            Part<Button>(Part<CyclesPanel>(frame, CyclesPanel.PanelName), CyclesPanel.OrbitName(28)).EmitSignal(BaseButton.SignalName.Pressed); frame.Flush();
            CyclesPanel panel = Part<CyclesPanel>(frame, CyclesPanel.PanelName);
            CyclesShown shown = panel.Shown;
            CyclesRead read = shown.Drawn ?? throw new Exception("d03-ui B: the sample macro has no cycles on O28: " + shown.Refusal);
            Require(shown.Orbit == 28 && Part<Label>(panel, CyclesPanel.TitleName).Text == "Three-cycle A on O28" && Part<Button>(panel, CyclesPanel.OrbitName(28)).ButtonPressed
                && !Part<Button>(panel, CyclesPanel.OrbitName(11)).ButtonPressed, fault, "an orbit's button did not show its orbit");
            Require(Part<Control>(panel, CyclesPanel.OrbitsName).GetChildren().Select(child => child.Name.ToString()).SequenceEqual(shown.Orbits.Select(o => CyclesPanel.OrbitName(o.Orbit)))
                && shown.Orbits.All(o => Part<Button>(panel, CyclesPanel.OrbitName(o.Orbit)).TooltipText == CyclesTool.OrbitTip(o.Orbit, o.Moved)), fault,
                "the orbits' buttons are not the orbits the read covers, each with what the operation does to it");
            // Three panes side by side, in their order, on one layout.
            IReadOnlyList<CyclesPaneView> panes = panel.Panes;
            Require(Part<Control>(panel, CyclesPanel.PanesName) is HBoxContainer && panes.Select(p => p.Pane).SequenceEqual(CyclesTool.Panes.Select(p => p.Pane))
                && panes.Select(p => p.Name.ToString()).SequenceEqual(CyclesTool.Panes.Select(p => CyclesPanel.PaneName(p.Pane)))
                && panes.Select(p => ((Label)p.GetParent().GetChild(0)).Text).SequenceEqual(new[] { "Before", "Operation", "After" }), fault,
                "the panes are not Before, Operation and After side by side");
            Require(panes.All(p => ReferenceEquals(p.Places, panes[0].Places) && p.Read == read) && panes[0].Places.Select(p => p.Slot).SequenceEqual(read.Cycles.SelectMany(cycle => cycle)), fault,
                "the three panes do not share one layout of the read's slots");
            foreach (CyclesPaneView pane in panes) pane.Size = new Vector2(180, 150);
            Require(panes[0].Places.All(place => panes.All(p => p.At(place) == panes[0].At(place)) && new Rect2(Vector2.Zero, panes[0].Size).HasPoint(panes[0].At(place))), fault,
                "a slot is not at the same place in the three panes, inside the pane");
            // Only Operation draws arrows: one from each slot to the slot its piece goes to.
            Require(panes[0].Arrows.Count == 0 && panes[2].Arrows.Count == 0 && panes[1].Arrows.Count == read.Moved && panes[1].Arrows.SequenceEqual(CyclesTool.Arrows(read, CyclesPane.Operation)), fault,
                "the operation arrows are not Operation's alone");
            Require(read.Cycles.SelectMany(cycle => cycle).All(s => panes[0].TextAt(s) == Want(read.Before, s) && panes[1].TextAt(s) == null && panes[2].TextAt(s) == Want(read.After, s)), fault,
                "Before and After do not give the piece each slot holds");
            // Its words are read from the screen, with the tool's declaration last.
            string[] said = ScreenText.Of(panel).Select(line => line.Text).ToArray();
            Require(shown.Lines.All(said.Contains) && said[^1] == CyclesTool.Declared.Line() && said[0] == shown.Title, fault, "the panel's words are not read from the screen: " + string.Join(" | ", said));
            // The panes take no input, and the panel's only controls are the orbits' buttons.
            Require(panes.All(p => p.MouseFilter == Control.MouseFilterEnum.Ignore) && Find<BaseButton>(panel).All(button => button.GetParent().Name == CyclesPanel.OrbitsName)
                && !Find<LineEdit>(panel).Any() && !Find<TextEdit>(panel).Any(), fault, "the panel has a control that is no orbit's button");
            // It follows the Library's selection and keeps its orbit.
            Require(solve.Library.Select("Swap pair B") == null, fault, "the second sample macro is not in the Library"); frame.Flush();
            panel = Part<CyclesPanel>(frame, CyclesPanel.PanelName);
            Require(panel.Shown.Operation == "Swap pair B" && panel.Shown.Orbit == 28 && Part<Label>(panel, CyclesPanel.TitleName).Text == "Swap pair B on O28", fault,
                "the panel does not follow the Library's selection, or lost its orbit");
            Require(state.Revision == revision && solve.Demo.State == state, fault, "the Cycles panel changed the state");
            GD.Print("LOOKLAB_D03_CYCLES panes=" + panes.Count + " arrows=" + panes[1].Arrows.Count + " cycles=" + read.Cycles.Count);
        }
        finally
        {
            if (selected != null) solve.Library.Select(selected);
            scripts.Slots.Restore(slots); frame.Model.Apply(layout); frame.Flush();
        }
    }

    // B6, rows D03-P-36 and D03-P-37 (ADR-D01.29, .30, .32): a program's panel draws a table and a tree with the host's
    // widgets, display only, and a panel whose program is missing keeps its slot and shows its placeholder. The panels are
    // standalone here, so the sample session the other tracks check is untouched.
    private static void ScriptTablesTreesAndPlaceholder(Node host, ChromeFrame frame, string fault)
    {
        var table = new TableWidget("cycles", "Cycles", new[] { "Orbit", "Length", "Count" },
            new IReadOnlyList<string>[] { new[] { "O07", "3", "12" }, new[] { "O12", "5" } });
        var tree = new TreeWidget("structure", "Structure", new[] { (0, "O07", "1200"), (1, "ring 4", "60"), (2, "cell 117", "6"), (1, "ring 5", "60") });
        var spec = new ScriptPanelSpec("sample.panel", "Sample panel", "sweep.6cs", Array.Empty<(string, string)>(), Array.Empty<(string, double)>())
        {
            Widgets = new PanelWidget[] { table, tree },
        };
        var panel = new ScriptPanelHost("sample.panel", spec, () => frame.Tokens, author: AuthorClass.Own);
        host.AddChild(panel);

        // The table: a grid with one column per column name, the names first, and every row padded to the columns.
        GridContainer grid = Find<GridContainer>(panel).SingleOrDefault(g => g.Name == "Widget_cycles")
            ?? throw Fail(fault, "the panel draws no table");
        string[] cells = grid.GetChildren().OfType<Label>().Select(l => l.Text).ToArray();
        Require(grid.Columns == 3, fault, $"the table has {grid.Columns} columns, not 3");
        Require(cells.SequenceEqual(new[] { "Orbit", "Length", "Count", "O07", "3", "12", "O12", "5", "" }), fault, "the table reads " + string.Join("|", cells));

        // The tree: one row per node, in order, each indented by its depth, with its text and its value.
        VBoxContainer column = Find<VBoxContainer>(panel).SingleOrDefault(c => c.Name == "Widget_structure")
            ?? throw Fail(fault, "the panel draws no tree");
        HBoxContainer[] rows = column.GetChildren().OfType<HBoxContainer>().ToArray();
        Require(rows.Length == tree.Nodes.Count, fault, $"the tree has {rows.Length} rows for {tree.Nodes.Count} nodes");
        float[] indents = rows.Select(r => r.GetChild<Control>(0).CustomMinimumSize.X).ToArray();
        for (int i = 0; i < rows.Length; i++)
        {
            // The row's last two labels are its text and its value; the label before them holds the fold glyph.
            string[] words = rows[i].GetChildren().OfType<Label>().TakeLast(2).Select(l => l.Text).ToArray();
            Require(words.SequenceEqual(new[] { tree.Nodes[i].Text, tree.Nodes[i].Value }), fault, $"tree row {i} reads " + string.Join("|", words));
            int first = Enumerable.Range(0, rows.Length).First(j => tree.Nodes[j].Depth == tree.Nodes[i].Depth);
            Require(indents[i] == indents[first], fault, $"tree row {i} is indented unlike the other rows of its depth");
        }
        Require(indents[0] == 0 && indents[1] > indents[0] && indents[2] > indents[1] && indents[3] == indents[1], fault,
            "the tree's indents do not follow the depths: " + string.Join(", ", indents));

        // Display only: neither widget holds a control that edits or commits.
        Require(!Find<BaseButton>(grid).Any() && !Find<LineEdit>(grid).Any() && !Find<BaseButton>(column).Any() && !Find<LineEdit>(column).Any(), fault,
            "a table or tree holds an editing control");
        panel.QueueFree();

        // A mounted panel whose program is missing keeps its slot and shows the placeholder.
        var slots = new ScriptSlots();
        Require(slots.Mount("gone.panel") == 0 && slots.Mount("sample.panel") == 1, fault, "the two slots did not take the two panels");
        string stored = slots.Store();
        var restored = new ScriptSlots(); restored.Restore(stored);
        Require(restored.Mounted.SequenceEqual(new[] { "gone.panel", "sample.panel" }), fault, "the slots were not restored by id: " + stored);
        var missing = new ScriptPanelHost("gone.panel", null, () => frame.Tokens);
        host.AddChild(missing);
        string[] said = Find<Label>(missing).Select(l => l.Text).ToArray();
        Require(said.Contains("Program missing, slot kept") && said.Contains("gone.panel"), fault, "the missing program's placeholder reads " + string.Join("|", said));
        Require(missing.Spec == null && missing.PanelId == "gone.panel" && missing.Author == AuthorClass.Other, fault, "the placeholder is not the missing panel's, or claims an author");
        Require(!Find<Control>(missing).Any(c => c.Name.ToString().StartsWith("Widget_", StringComparison.Ordinal)), fault, "the placeholder draws a widget");
        missing.QueueFree();
    }

    private static IEnumerable<T> Find<T>(Node root) where T : Node
    {
        foreach (Node child in root.GetChildren())
        {
            if (child is T found) yield return found;
            foreach (T inner in Find<T>(child)) yield return inner;
        }
    }

    private static Exception Fail(string fault, string message) => new((fault.Length > 0 ? fault : "d03-ui") + ": track B: " + message);

    private static void Require(bool condition, string fault, string message)
    {
        if (!condition) throw Fail(fault, message);
    }
}
