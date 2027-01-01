using System;
using System.Collections.Generic;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// ADR-D03, track A (registry and reach): its headless UI checks, which the d03-ui mode calls once on the mounted frame
// (Entry.cs, D03UiChecks; build step A0). A failed check throws with the fault's name, as LiveChecks does.
internal static class D03UiA
{
    public static void Run(Node host, ChromeFrame frame, string fault)
    {
        DockAndBarReadRows(host, frame, fault);
        BarCheckChipAndParameters(host, frame, fault);
        SampleDockUndoActsOnTheSampleHistory(host, frame, fault);
        LongHistoryBuildsTheRowsInView(host, frame, fault);
        PaletteRunsTheHintAsWritten(host, frame, fault);
        SeatAndTextKeysOnTheFramesKeyPath(host, frame, fault);
        XOnARailCellIsTheOrbitsLock(host, frame, fault);
        CommitKeysOnTheFramesKeyPath(host, frame, fault);
        GripFrameRadialTakesTwoKeys(host, frame, fault);
        PaletteRowMenuAddsToARadial(host, frame, fault);
        RadialEditorGesturesAreEdits(host, frame, fault);
        SettingsGroupAndMarks(host, frame, fault);
        PaletteOpensOverASelection(host, frame, fault);
        TheOrbitJumpRowArmsTheRail(host, frame, fault);
        AThemeByItsFamilyAndALayoutFile(host, frame, fault);
        AShortenedLabelsFullTextInTheStatusLine(host, frame, fault);
        ARailClickAsksBeforeItUnsetsRoles(frame, fault);
        AnUnknownFrameIsSaidOnTheRail(frame, fault);
        AnUndefinedRailGivesNoFrameCount(frame, fault);
        HeldAndUnboundKeysDoNothingMore(frame, fault);
        AHeldOrbitKeyLeavesATextFieldItsDigits(frame, fault);
        TheTypedRoleStaysInThePalette(frame, fault);
        K2FinderUiChecks(host, frame, fault);
        ARefusedCallLeavesNoEcho(frame, fault);
        AQueuedRunRefusedAtItsTurnLeavesNoEcho(frame, fault);
    }

    // K2 wiring package P0, R1 (ADR-D03's acceptance): a click on a rail cell that would unset roles opens a question
    // under the cells and changes nothing; Cancel, or Escape on it, leaves everything as it was; Confirm, which has the
    // keyboard, switches once. A click that unsets nothing switches at once, and the working orbit's own cell still opens.
    private static void ARailClickAsksBeforeItUnsetsRoles(ChromeFrame frame, string fault)
    {
        LabKit kit = LabFrame.KitOf(frame); LabSolve solve = LabFrame.SolveOf(frame); OrbitRail rail = solve.Rail!;
        int home = solve.Demo.State.Orbit, to = home == 14 ? 15 : 14; int? target = solve.Demo.State.Target; int? expanded = rail.Expanded;
        Button? Named(string name) => rail.FindChild(name, true, false) as Button;
        try
        {
            if (frame.OpenOverlay is { } standing) standing.Close();
            frame.GetViewport().GuiReleaseFocus();
            kit.Run("target.current.set", OrbitAtlas.Position(3));
            string before = string.Join("|", solve.Demo.State.Cells());
            Require(rail.IsVisibleInTree() && solve.Demo.State.Target == 3 && Named("OrbitConfirm") == null, fault, "the fixture: the rail is hidden, has no Target, or asks already");
            bool Asked() => Named("OrbitConfirm") is { } yes && yes.IsVisibleInTree() && Named("OrbitCancel") is { } no && no.IsVisibleInTree() && yes.FocusMode == Control.FocusModeEnum.All && no.FocusMode == Control.FocusModeEnum.All;
            bool AsBefore() => solve.Demo.State.Orbit == home && string.Join("|", solve.Demo.State.Cells()) == before;
            rail.Choose(to);
            Require(AsBefore(), fault, $"one click switched to {OrbitAtlas.Name(solve.Demo.State.Orbit)} and unset the roles");
            Require(Asked() && frame.GetViewport().GuiGetFocusOwner()?.Name == "OrbitCancel", fault, "the click opened no question, or the question has not the keyboard");
            Require((rail.FindChild("OrbitQuestion", true, false) as Label)?.Text.Contains(OrbitAtlas.Name(to), StringComparison.Ordinal) == true, fault, "the question does not name the orbit");
            Named("OrbitCancel")!.EmitSignal(BaseButton.SignalName.Pressed);
            Require(AsBefore() && Named("OrbitConfirm") == null && frame.GetViewport().GuiGetFocusOwner() == null, fault, "Cancel did not leave everything as it was");
            rail.Choose(to);
            Named("OrbitConfirm")!.EmitSignal(Control.SignalName.GuiInput, new InputEventKey { Keycode = Key.Escape, PhysicalKeycode = Key.Escape, Pressed = true });
            Require(AsBefore() && Named("OrbitConfirm") == null, fault, "Escape did not decline the question");
            rail.Choose(to); Named("OrbitConfirm")!.EmitSignal(BaseButton.SignalName.Pressed);
            Require(solve.Demo.State.Orbit == to && Named("OrbitConfirm") == null, fault, "Confirm did not switch, or the question stands");
            // The orbit just entered holds no role, and the one left keeps its own: nothing is lost on the way back.
            rail.Choose(home);
            Require(AsBefore() && Named("OrbitConfirm") == null, fault, "a switch with nothing to lose was asked, or lost a role");
            // The working orbit's own cell opens in place and closes a standing question.
            rail.Expand(null); rail.Choose(to); rail.Choose(home);
            Require(rail.Expanded == home && Named("OrbitConfirm") == null && AsBefore(), fault, "the working orbit's cell did not open, or left the question standing");
            GD.Print("LOOKLAB_K2_RAIL_ASKS asked=4 declined=3 confirmed=1 free=1");
        }
        finally
        {
            if (solve.Demo.State.Orbit != home) kit.Run("orbit.switch", OrbitAtlas.Name(home));
            if (target is { } at) kit.Run("target.current.set", OrbitAtlas.Position(at));
            rail.Expand(expanded); frame.Flush();
        }
    }

    // R2: the hover text of a cell whose frame is unknown says so and why, its opened cell does too, and a known one does not.
    private static void AnUnknownFrameIsSaidOnTheRail(ChromeFrame frame, string fault)
    {
        OrbitRail rail = LabFrame.SolveOf(frame).Rail!; int? expanded = rail.Expanded;
        try
        {
            IReadOnlyList<RailCell> cells = rail.Cells();
            RailCell unknown = cells.First(c => c.Status == "unknown_frame"), known = cells.First(c => c.Status != "unknown_frame");
            Require(rail.Tip(unknown.Orbit).Contains("Frame unknown: ", StringComparison.Ordinal) && !rail.Tip(known.Orbit).Contains("Frame unknown", StringComparison.Ordinal), fault, "the hover text does not tell an unknown frame from a known one: " + rail.Tip(unknown.Orbit));
            rail.Expand(unknown.Orbit);
            Require((rail.FindChild("RailFrame", true, false) as Label)?.Text == "Frame unknown: " + rail.Demo.State.Residuals[unknown.Orbit].FrameUnknown, fault, "the opened cell does not say why the frame is unknown");
            rail.Expand(known.Orbit);
            Require(rail.FindChild("RailFrame", true, false) == null, fault, "a known orbit's opened cell speaks of an unknown frame");
        }
        finally { rail.Expand(expanded); }
    }

    // R2: while the rail is undefined (pieces off the lattice) neither the opened cell nor the hover text, one that is up
    // included, gives the frame's count; both have it before and after.
    private static void AnUndefinedRailGivesNoFrameCount(ChromeFrame frame, string fault)
    {
        OrbitRail rail = LabFrame.SolveOf(frame).Rail!; int? expanded = rail.Expanded; bool undefined = rail.Undefined;
        var cells = rail.FindChild("RailCells", true, false) as RailCells;
        List<RailCell> all = rail.Cells().ToList(); int at = all.FindIndex(c => rail.Demo.State.Residuals[c.Orbit].UnknownFrames > 0);
        bool Opened() => rail.FindChild("RailFrame", true, false) != null;
        bool Said() => rail.Tip(all[at].Orbit).Contains("Frame unknown", StringComparison.Ordinal);
        bool Up() => cells!.TooltipText.Contains("Frame unknown", StringComparison.Ordinal);
        try
        {
            Require(cells != null && at >= 0, fault, "the fixture: the rail has no cells, or no orbit with a count of unknown frames");
            rail.SetUndefined(false); rail.Expand(all[at].Orbit);
            // A cell is at least one unit wide for the pointer, however narrow the headless rail is (RailCells.At).
            float step = Math.Max(1, cells!.Size.X / OrbitAtlas.Count);
            cells._GuiInput(new InputEventMouseMotion { Position = new Vector2((at + .5f) * step, cells.Size.Y / 2) });
            Require(rail.Hovered == all[at].Orbit && Opened() && Said() && Up(), fault, $"the fixture: the defined rail does not say why the frame is unknown: cell {at} hovered {rail.Hovered == all[at].Orbit}, opened {Opened()}, hover text {Said()}, one that is up {Up()}, size {cells.Size}");
            rail.SetUndefined(true);
            Require(!Opened() && !Said() && !Up(), fault, $"the undefined rail gives the frame's count: opened {Opened()}, hover text {Said()}, one that is up {Up()}");
            rail.SetUndefined(false);
            Require(Opened() && Said() && Up(), fault, "the reason did not come back with the numerals");
        }
        finally { rail.SetUndefined(undefined); rail.Expand(expanded); cells?.EmitSignal(Control.SignalName.MouseExited); }
    }

    // R4: with the orbit key held, a text field that takes the focus gets the digits, and a release of the key with a
    // modifier down ends the jump. In both the working orbit and the roles stay as they were.
    private static void AHeldOrbitKeyLeavesATextFieldItsDigits(ChromeFrame frame, string fault)
    {
        LabSolve solve = LabFrame.SolveOf(frame); OrbitRail rail = solve.Rail!; Viewport view = frame.GetViewport();
        int home = solve.Demo.State.Orbit, to = home == 1 ? 2 : 1; string before = string.Join("|", solve.Demo.State.Cells()); var field = new LineEdit();
        static InputEventKey Event(Key key, bool pressed = true, bool shift = false) => new() { PhysicalKeycode = key, Keycode = key, Pressed = pressed, ShiftPressed = shift };
        void Digits() { rail._Input(Event(Key.Key0)); rail._Input(Event((Key)((long)Key.Key0 + to))); }
        bool Kept() => solve.Demo.State.Orbit == home && string.Join("|", solve.Demo.State.Cells()) == before;
        try
        {
            if (frame.OpenOverlay is { } standing) standing.Close();
            view.GuiReleaseFocus(); frame.AddChild(field);
            rail._Input(Event(Key.O)); field.GrabFocus();
            Require(rail.Jump.Held && view.GuiGetFocusOwner() == field, fault, "the fixture: the orbit key is not held, or the field has not the focus");
            Digits();
            Require(!rail.Jump.Held && Kept(), fault, $"the held orbit key took a text field's digits: orbit {solve.Demo.State.Orbit}");
            view.GuiReleaseFocus();
            rail._Input(Event(Key.O)); Require(rail.Jump.Held, fault, "the fixture: the orbit key is not held again");
            rail._Input(Event(Key.O, false, true));
            Require(!rail.Jump.Held, fault, "the orbit key is still held after its release with Shift down");
            Digits();
            Require(Kept(), fault, $"digits after the release switched the orbit to {solve.Demo.State.Orbit}");
        }
        finally { rail.Armed.Release(); rail.Refresh(); view.GuiReleaseFocus(); field.GetParent()?.RemoveChild(field); field.QueueFree(); }
    }

    // R5: on the lab's frame, a call that its handler refuses leaves its refusal and no echo in the console; one that ran
    // is echoed once. The command bar is not driven here (K2P0Tests reads its source).
    private static void ARefusedCallLeavesNoEcho(ChromeFrame frame, string fault)
    {
        LabKit kit = LabFrame.KitOf(frame); SolvingState state = LabFrame.SolveOf(frame).Demo.State; int? b = state.BufferB;
        FeedbackModel feedback = LabFrame.InspectOf(frame).Feedback;
        int free = Enumerable.Range(1, 9).First(p => p != state.Target && p != state.BufferA && p != state.BufferB); string named = "B:" + OrbitAtlas.Position(free);
        string[] Echoes(int since) => feedback.Console.TakeLast((int)feedback.Logged - since).Where(line => line.StartsWith("buffer.assign(", StringComparison.Ordinal)).ToArray();
        try
        {
            int since = (int)feedback.Logged;
            kit.Run("buffer.assign", "B");
            Require(state.BufferB == b && frame.MessageWarns && frame.Message?.EndsWith(": it needs a position p####", StringComparison.Ordinal) == true, fault, "the fixture: a role alone is not refused: " + frame.Message);
            Require(Echoes(since).Length == 0, fault, "a refused call is echoed in the console");
            kit.Run("buffer.assign", named);
            Require(state.BufferB == free && Echoes(since).SequenceEqual(new[] { CallLine.Echo("buffer.assign", named) }), fault, "a call that ran is not echoed once");
        }
        finally { if (b is { } at) kit.Run("buffer.assign", "B:" + OrbitAtlas.Position(at)); frame.Flush(); }
    }

    // R5: a package's preview that the policy allows when it is asked and refuses when its turn comes leaves its refusal and
    // no echo, and so does one refused when it is asked. A run that takes its turn is echoed once, before its own lines.
    private static void AQueuedRunRefusedAtItsTurnLeavesNoEcho(ChromeFrame frame, string fault)
    {
        LabScripts scripts = LabFrame.ScriptsOf(frame); LabKit kit = LabFrame.KitOf(frame); LabDemo demo = LabFrame.DemoOf(frame);
        FeedbackModel feedback = LabFrame.InspectOf(frame).Feedback; string kept = scripts.StoreState(); bool pane = frame.Model.IsOpen(LabDemo.PreviewPane);
        string[] Since(long from) => feedback.Console.TakeLast((int)(feedback.Logged - from)).ToArray();
        void Solving(bool on)
        {
            if (scripts.Solving != on) scripts.List.Tools.GetChildren().OfType<Button>().Single(b => b.Name == "SolvingSession").EmitSignal(BaseButton.SignalName.Pressed);
            Require(scripts.Solving == on, fault, "the fixture: the session kind did not change");
        }
        try
        {
            PackageManifest package = scripts.Packages.Single(p => p.Id == "ring-tools");
            const string row = "script.ring_tools.solve_ring", echo = "ring_tools.solve_ring();"; string refusal = PackageStore.PreviewRefusal(package, ScriptKind.Preview, true)!;
            scripts.AbortRuns(); scripts.RestoreState("on||" + package.Id + "|practice"); Solving(false);
            Require(scripts.Find(row) is { Kind: ScriptKind.Preview } && !scripts.Queue.Active.Any(), fault, "the fixture: the package has no preview, or a run waits already");
            long from = feedback.Logged; kit.Run(row, null);
            Require(scripts.Queue.Active.Count(i => i.Command == row) == 1 && !Since(from).Contains(echo), fault, "the run does not wait, or is echoed before its turn");
            Solving(true); scripts.Drain();
            Require(Since(from).Any(line => line.EndsWith(refusal, StringComparison.Ordinal)) && !Since(from).Contains(echo), fault, "refused at its turn: " + string.Join(" | ", Since(from)));
            from = feedback.Logged; kit.Run(row, null);
            Require(!scripts.Queue.Active.Any() && Since(from).Any(line => line.EndsWith(refusal, StringComparison.Ordinal)) && !Since(from).Contains(echo), fault, "refused when asked: " + string.Join(" | ", Since(from)));
            // The solver's own program is refused by neither; its echo stands before the line of its result.
            from = feedback.Logged; kit.Run("script.sweep.ring", null); scripts.Drain();
            List<string> lines = Since(from).ToList(); int called = lines.IndexOf("sweep.ring();"), staged = lines.IndexOf("sweep.ring: preview of 12 moves staged");
            Require(called >= 0 && staged > called && lines.Count(line => line == "sweep.ring();") == 1, fault, "a run that took its turn: " + string.Join(" | ", lines));
        }
        finally { scripts.AbortRuns(); demo.Preview.Discard(); scripts.RestoreState(kept); if (!pane) frame.Model.Close(LabDemo.PreviewPane); frame.Flush(); }
    }

    // R4: a printing key with no row does nothing on the frame's key path, and the rail's held orbit key is let go when
    // the window loses the focus, so that a later digit is not the rail's.
    private static void HeldAndUnboundKeysDoNothingMore(ChromeFrame frame, string fault)
    {
        LabSolve solve = LabFrame.SolveOf(frame); OrbitRail rail = solve.Rail!; int home = solve.Demo.State.Orbit;
        static InputEventKey Down(Key key) => new() { PhysicalKeycode = key, Keycode = key, Pressed = true };
        if (frame.OpenOverlay is { } standing) standing.Close();
        frame.GetViewport().GuiReleaseFocus();
        string? free = Enumerable.Range('A', 26).Select(c => ((char)c).ToString()).FirstOrDefault(key => !frame.Claims(key));
        int said = frame.Said;
        Require(free != null && !frame.Press(free) && frame.Said == said, fault, $"the unbound key {free} ran a row");
        rail._Input(Down(Key.O));
        Require(rail.Jump.Held, fault, "the fixture: the orbit key is not held");
        rail.Notification((int)Node.NotificationWMWindowFocusOut);
        Require(!rail.Jump.Held, fault, "the orbit key is still held after the window lost the focus");
        rail._Input(Down(Key.Key0)); rail._Input(Down(Key.Key1));
        Require(solve.Demo.State.Orbit == home, fault, "digits after the focus came back switched the orbit");
    }

    // R5 + Q3.3: Enter on a role typed in the palette opens the in-place form with that role kept, keeps the query on Esc,
    // shows a refusal below the position field when left empty, and runs buffer.assign once the position is given.
    private static void TheTypedRoleStaysInThePalette(ChromeFrame frame, string fault)
    {
        LabKit kit = LabFrame.KitOf(frame); SolvingState state = LabFrame.SolveOf(frame).Demo.State;
        CommandPalette palette = frame.Overlays.GetChildren().OfType<CommandPalette>().Single(); int? a = state.BufferA, b = state.BufferB;
        // The pinned steps of the buffers do not come before the row that the typed words name.
        PaletteRow[] steps = palette.Model.All("").Where(r => r.Command == "buffer.assign" && r.Argument is "A:next" or "B:next").ToArray();
        try
        {
            foreach (PaletteRow step in steps) palette.Model.Pin(step, true);
            foreach (string typed in new[] { "> buffer.assign B", "assign buffer B", "buffer.assign B", "buffer b" })
            {
                palette.Open(); palette.Type(typed);
                Require(!palette.Accept() && palette.IsOpen && palette.ActiveForm is { } form && form.Values[0] == "B" && form.ActiveField == 1 && palette.Query.Text == typed && (state.BufferA, state.BufferB) == (a, b), fault,
                    $"Enter on \"{typed}\" did not open inline form with role B kept: query=\"{palette.Query.Text}\", form={palette.ActiveForm}");
                palette.CloseForm();
                Require(palette.ActiveForm == null && palette.IsOpen && palette.Query.Text == typed, fault, "Esc/CloseForm did not keep the query");
            }
            palette.Open(); palette.Type("buffer b");
            Require(!palette.Accept() && palette.ActiveForm != null, fault, "inline form did not open");
            Require(!palette.SubmitForm() && palette.ActiveForm != null && palette.ActiveForm.Errors[1] != null, fault, "empty position did not report error under field 1");
            palette.ActiveForm!.SetValue(1, "p0001");
            Require(palette.SubmitForm() && !palette.IsOpen && state.BufferB == 1 && state.BufferA == a, fault, "the role and the position did not reach the row together");
        }
        finally
        {
            foreach (PaletteRow step in steps) palette.Model.Pin(step, step.Pinned);
            if (palette.IsOpen) palette.Close();
            if (b is { } at) kit.Run("buffer.assign", "B:" + OrbitAtlas.Position(at));
            frame.Flush();
        }
    }

    // Q3.2 + Q3.3 on the real mounted CommandPalette control and CodeEdit: Ctrl+K opens while writing in CodeEdit,
    // inline form Tab/Enter/Esc and host refusal below the field, prerequisite button "Open History first",
    // and unified finder kinds prefixed on rows with 4-per-kind cap + "more" expansion.
    private static void K2FinderUiChecks(Node host, ChromeFrame frame, string fault)
    {
        string root = OS.GetCmdlineUserArgs()[0];
        var registry = CommandRegistry.FromTable(System.IO.File.ReadAllText(System.IO.Path.Combine(root, "docs/progress/1.0/command-table.json")));
        foreach (string rows in new[] { "command-rows-d02.json", "command-rows-draft.json", "command-rows-d03.json" })
            registry.AddRows(System.IO.File.ReadAllText(System.IO.Path.Combine(root, "tools/looklab/data/design", rows)));
        registry.Relabel(System.IO.File.ReadAllText(System.IO.Path.Combine(root, "tools/looklab/data/design/command-labels.json")));
        Keymap keymap = Keymap.Parse(System.IO.File.ReadAllText(System.IO.Path.Combine(root, "tools/looklab/data/design/keymap.json")), registry);
        HelpCatalog help = HelpCatalog.Load(System.IO.Path.Combine(root, "docs/progress/1.0/glossary/terms.json"),
            System.IO.Path.Combine(root, "tools/looklab/data/design/help-figures.json"), registry);

        // 1. Ctrl+K opens the palette even while a CodeEdit (script editor) has focus.
        Keymap? keptKeys = frame.Keys; bool keptText = frame.TextFocusKeepsKeys;
        var editor = new CodeEdit(); host.AddChild(editor);
        try
        {
            if (frame.OpenOverlay is { } open) open.Close();
            frame.Keys = keymap; frame.TextFocusKeepsKeys = true;
            editor.GrabFocus();
            Require(frame.GetViewport().GuiGetFocusOwner() == editor, fault, "CodeEdit did not take focus");
            frame.GetViewport().PushInput(new InputEventKey { Keycode = Key.K, PhysicalKeycode = Key.K, CtrlPressed = true, Pressed = true });
            Require(frame.OpenOverlay is CommandPalette, fault, "Ctrl+K did not open CommandPalette while CodeEdit had focus");
            frame.OpenOverlay?.Close();
        }
        finally
        {
            frame.Keys = keptKeys; frame.TextFocusKeepsKeys = keptText;
            editor.ReleaseFocus(); host.RemoveChild(editor); editor.QueueFree();
        }

        // 2. Standalone mounted CommandPalette: inline form, host refusal kept under field, prerequisite button, unified finder + "more".
        bool historyOpen = false;
        int saidCount = 0; string? lastMsg = null; bool lastWarns = false;
        var model = new PaletteModel(registry, keymap, (cmd, arg) =>
            cmd == HistoryViews.CloseRow && !historyOpen ? HistoryViews.NotOpen : null)
        {
            Forms = SampleArguments.Form,
            Finder = (q, wanted) => FinderSources.Search(q, wanted, FivePieces, CapNaming.Cell, new[] { ("cap_scan.6cs", "cap_scan.6cs") }, new[] { "cap_swap" }, help),
        };
        var palette = new CommandPalette(model, () => frame.Tokens) { Notices = () => (saidCount, lastMsg, lastWarns) };
        palette.Run += row =>
        {
            if (row.Command == "target.current.set" && row.Argument == "p9999")
            {
                saidCount++; lastMsg = "Set Target: position p9999 is outside this orbit"; lastWarns = true;
            }
        };
        palette.Command += (cmd, arg) => { if (cmd == HistoryViews.OpenRow) historyOpen = true; };
        host.AddChild(palette);
        try
        {
            // Inline form + host refusal keeps typed input under the field + Esc keeps query.
            palette.Open(); palette.Type("Set Target");
            Require(!palette.Accept() && palette.ActiveForm != null, fault, "Set Target did not open inline form");
            var field = palette.FindChild("FormField_0", true, false) as PlainField;
            Require(field != null, fault, "inline form did not render FormField_0");
            field!.Text = "p9999"; field.EmitSignal(LineEdit.SignalName.TextChanged, "p9999");
            Require(!palette.SubmitForm() && palette.IsOpen && palette.ActiveForm != null, fault, "refused run did not reopen inline form");
            Require(palette.ActiveForm!.Values[0] == "p9999" && palette.ActiveForm.Errors[0]?.Contains("outside this orbit", StringComparison.Ordinal) == true,
                fault, "refused form lost typed input or error below field");
            var errLabel = palette.FindChild("FormError_0", true, false) as Label;
            Require(errLabel != null && errLabel.Visible && errLabel.Text.Contains("outside this orbit", StringComparison.Ordinal), fault, "FormError_0 label not shown");
            palette.CloseForm();
            Require(palette.ActiveForm == null && palette.IsOpen && palette.Query.Text == "Set Target", fault, "CloseForm lost query");

            // Prerequisite row shows "Open History first" button and pressing it clears the block.
            palette.Type("view.close");
            var preBtn = palette.FindChild("PalettePrerequisite", true, false) as Button;
            Require(preBtn != null && preBtn.Text == "Open History first" && preBtn.FocusMode == Control.FocusModeEnum.All, fault, "missing Open History first button");
            preBtn!.EmitSignal(BaseButton.SignalName.Pressed);
            Require(historyOpen && palette.FindChild("PalettePrerequisite", true, false) == null, fault, "pressing Open History first did not clear prerequisite");

            // Unified finder: kinds prefixed on rows, fixed order, capped at 4 before "more", accepting "more" expands in place.
            palette.Type("C1");
            Require(palette.FindChild("RowKind", true, false) is Label { Text.Length: > 0 }, fault, "rows do not begin with kind label");
            int moreIdx = palette.Rows.ToList().FindIndex(r => r.IsMore && r.Argument == "Piece");
            Require(moreIdx >= 0, fault, "missing Piece more row");
            palette.Move(moreIdx - palette.Selected);
            Require(palette.Accept() && palette.IsOpen && palette.Query.Text == "C1" && palette.Rows.Count(r => r.KindTag == "Piece" && !r.IsMore) == 5,
                fault, "accepting Piece more row did not expand pieces while keeping query");
        }
        finally
        {
            palette.Close(); host.RemoveChild(palette); palette.QueueFree();
        }
        GD.Print($"LOOKLAB_K2_FINDER_UI_PASS ctrlk=1 form=1 prereq=1 unified=1 presses={K2FinderPresses(host, frame, registry, keymap, fault)}");
    }

    private static (IReadOnlyList<string> Names, int Total) FivePieces(string text, int most)
    {
        string[] all = new[] { "O30.C1.bad", "O30.C1.bac", "O30.C1.ba", "O30.C1.b", "O30.C1.bcd" }
            .Where(name => text.Length > 0 && (name.StartsWith(text, StringComparison.OrdinalIgnoreCase) || name[4..].StartsWith(text, StringComparison.OrdinalIgnoreCase))).ToArray();
        return (all.Take(most).ToArray(), all.Length);
    }

    // The finder's presses as a person makes them: a key goes to the window and a click to the row under it. What is wrong is
    // collected, so that one run says all of it.
    private static int K2FinderPresses(Node host, ChromeFrame frame, CommandRegistry registry, Keymap keymap, string fault)
    {
        var wrong = new List<string>(); int held = 0;
        void Hold(bool ok, string what) { held++; if (!ok) wrong.Add(what); }
        Viewport window = frame.GetViewport(); Control? Focus() => window.GuiGetFocusOwner(); string At() => Focus()?.Name.ToString() ?? "nothing";
        void Send(Key key, bool pressed, bool echo = false, bool shift = false) => window.PushInput(new InputEventKey { Keycode = key, PhysicalKeycode = key, Pressed = pressed, Echo = echo, ShiftPressed = shift });
        void Press(Key key, bool shift = false) { Send(key, true, false, shift); Send(key, false, false, shift); }
        void Keep(Key key) { for (int i = 0; i < 3; i++) Send(key, true, true); }

        int said = 0, looks = 0; string? message = null, refuse = null; bool history = false; var ran = new List<string>(); var asked = new List<FileAsk>();
        const string target = "target.current.set|", buffers = "buffer.assign|";
        var model = new PaletteModel(registry, keymap, (command, argument) => command == HistoryViews.CloseRow && !history ? HistoryViews.NotOpen
            : command == SampleArguments.CapRow && argument == null ? "it needs a cap" : command.StartsWith("file.", StringComparison.Ordinal) && argument == null ? "it needs a file" : null)
        { Forms = SampleArguments.Form, Finder = (q, wanted) => FinderSources.Search(q, wanted, FivePieces) };
        var palette = new CommandPalette(model, () => frame.Tokens) { Notices = () => (said, message, true), ResolveFile = (typed, _) => (typed, null) };
        palette.Opening += () => looks++;
        palette.Run += row => { ran.Add(row.Id); if (row.Command == HistoryViews.OpenRow) history = true; if (refuse != null) { said++; message = model.Label(row.Command) + ": " + refuse; } };
        host.AddChild(palette);
        T? Part<T>(string name) where T : Control => palette.FindChild(name, true, false) as T;
        PanelContainer? Built(string id) => Part<VBoxContainer>("PaletteRows")!.GetChildren().OfType<PanelContainer>().FirstOrDefault(row => row.HasMeta("row") && (string)row.GetMeta("row") == id);
        bool Click(string id, MouseButton button = MouseButton.Left) { if (Built(id) is not { } row) return false; row.EmitSignal(Control.SignalName.GuiInput, new InputEventMouseButton { ButtonIndex = button, Pressed = true }); return true; }
        // The row that the form stands under.
        string Under() { string at = "no row"; foreach (Node node in Part<VBoxContainer>("PaletteRows")!.GetChildren()) { if (node.Name == "PaletteForm") return at; if (node.HasMeta("row")) at = (string)node.GetMeta("row"); } return "no form"; }
        string Highlighted() => palette.Rows[palette.Selected].Id;
        void Write(int field, string text) { var line = Part<LineEdit>("FormField_" + field)!; line.Text = text; line.EmitSignal(LineEdit.SignalName.TextChanged, text); }
        void Go(string id) => palette.Move(palette.Rows.ToList().FindIndex(row => row.Id == id) - palette.Selected);
        void Fresh(string query) { if (palette.IsOpen) palette.Close(); refuse = null; ran.Clear(); palette.Open(); palette.Type(query); }
        // The form of a row, which stands fourth of the found commands, with the row that lists more after it.
        void Form(string query, string id, string[]? before = null) { Fresh(query); if (before != null) { foreach (string one in before.Reverse().Prepend(id)) model.Used(model.All("").First(row => row.Id == one)); palette.Type(query); } Go(id); palette.Accept(); }
        string[] others = model.All("set").Where(row => row.Id != target && row.Unavailable == null && !model.OpensForm(row)).Take(3).Select(row => row.Id).ToArray();
        try
        {
            // 1. A click on another row is for that row.
            Form("set", target, others); Hold(others.Length == 3 && palette.ActiveForm != null && Highlighted() == target && palette.Selected == 3 && Under() == target, $"the form of the fourth row: {Under()}, {palette.Selected}");
            Write(0, "p0001"); Hold(Click(target) && ran.Count == 0 && palette.ActiveForm?.Values[0] == "p0001", "a click on the form's own row does something");
            Hold(Click(others[2]) && ran.SequenceEqual(new[] { others[2] }), "a click on another row ran " + string.Join(", ", ran));
            Form("set", target, others); Write(0, "p0001"); string more = PaletteModel.MoreCommand + "|Command";
            Hold(Click(more) && ran.Count == 0 && palette.IsOpen && palette.ActiveForm == null && palette.Rows.Count(row => row.KindTag == "Command") > PaletteModel.KindLimit + 1, "a click on the row that lists more ran " + string.Join(", ", ran));
            Fresh("set"); Click(palette.Rows[0].Id, MouseButton.WheelDown); Hold(ran.Count == 0 && palette.IsOpen, "the wheel over a row runs it");

            // 2. After a refusal the form stands under its own row, and so does the highlight without a form. The run of "next", a row
            // of its own, puts that one first, and the form's row is no more among those that the list shows.
            Form("target", target, model.All("target").Where(row => row.Id is not (target or "target.current.set|next") && !model.OpensForm(row)).Take(3).Select(row => row.Id).ToArray()); Write(0, "next"); refuse = "no such position"; palette.SubmitForm(); Hold(ran.SequenceEqual(new[] { "target.current.set|next" }) && palette.Rows.Any(row => row.Id == ran[0]), "the run ranked nothing anew");
            Hold(palette.IsOpen && Under() == target && Highlighted() == target && palette.ActiveForm?.Values[0] == "next" && palette.ActiveForm.Errors[0] == refuse && palette.Query.Text == "target", $"after the refusal the form stands under {Under()}, and {Highlighted()} is highlighted");
            Form("set", target, others); palette.CloseForm(); Go(others[2]); refuse = "not now"; palette.Accept(); Hold(palette.IsOpen && Highlighted() == others[2] && palette.Notice.Visible, "a refused row is not the one highlighted: " + Highlighted());

            // A text that was refused is marked as a whole, whatever refused it: the next typing replaces it, and an arrow key keeps it.
            void Letter(char letter) { foreach (bool down in new[] { true, false }) window.PushInput(new InputEventKey { Keycode = (Key)char.ToUpperInvariant(letter), PhysicalKeycode = (Key)char.ToUpperInvariant(letter), Unicode = letter, Pressed = down }); }
            void Marked(string name, string what, string typed)
            {
                var line = Part<LineEdit>(name);
                Hold(At() == name && line!.Text == typed && line.GetSelectedText() == typed, $"{what}: \"{line?.Text}\" stands with \"{line?.GetSelectedText()}\" marked, and the keys are at {At()}");
                if (line == null) return;
                Press(Key.Right); Letter('x'); Hold(Part<LineEdit>(name)?.Text == typed + "x", $"{what}: an arrow key does not keep the text but leaves \"{Part<LineEdit>(name)?.Text}\"");
            }
            void Replaced(string name, string what) { Letter('x'); Hold(Part<LineEdit>(name)?.Text == "x", $"{what}: the next typing leaves \"{Part<LineEdit>(name)?.Text}\""); }
            foreach (bool keep in new[] { true, false })
            {
                void Then(string name, string what, string typed) { if (keep) Marked(name, what, typed); else Replaced(name, what); }
                Fresh(others[2].Split('|')[0]); refuse = "not now"; palette.Accept(); Then("PaletteQuery", "refused by its handler", others[2].Split('|')[0]);
                Fresh("> let x = f(1)"); palette.Accept(); Then("PaletteQuery", "a line that nobody runs", "> let x = f(1)");
                Form("Set Target", target); Write(0, "p9999"); refuse = "no such position"; palette.SubmitForm(); Then("FormField_0", "a field that was refused", "p9999");
            }

            // 6. A held Enter opens the form and no more, and a refusal is not sent again.
            Fresh("Set Target"); Send(Key.Enter, true); Keep(Key.Enter); Send(Key.Enter, false); Hold(palette.ActiveForm != null && palette.ActiveForm.Errors[0] == null && ran.Count == 0, "a held Enter sends the form that it opened");
            Write(0, "p0001"); refuse = "no such position"; Send(Key.Enter, true); Keep(Key.Enter); Send(Key.Enter, false); Hold(ran.Count == 1 && palette.ActiveForm?.Errors[0] == refuse, $"a held Enter ran {ran.Count} times");

            // 5. Tab goes through every control in its order and back to the query, and the other way.
            Form("Assign Buffer A or B", buffers); string[] order = { "FormChoice_0_A", "FormChoice_0_B", "FormField_1", "PaletteFormRun", "PaletteFormCancel", "PaletteQuery" };
            var way = new List<string> { At() }; for (int i = 1; i < order.Length; i++) { Press(Key.Tab); way.Add(At()); } Hold(way.SequenceEqual(order), "Tab goes " + string.Join(", ", way));
            way.Clear(); for (int i = 1; i < order.Length; i++) { Press(Key.Tab, true); way.Add(At()); } Hold(way.SequenceEqual(order.Reverse().Skip(1)), "Shift+Tab goes " + string.Join(", ", way));
            // Enter on a choice chooses it, and the field of the control that has the keys is the active one.
            Part<Button>("FormChoice_0_B")?.GrabFocus(); Press(Key.Enter); Hold(palette.ActiveForm is { ActiveField: 0 } chosen && chosen.Values[0] == "B" && chosen.Errors[1] == null && At() == "FormChoice_0_B" && Part<Button>("FormChoice_0_B")!.ButtonPressed && !Part<Button>("FormChoice_0_A")!.ButtonPressed, $"Enter on B chose \"{palette.ActiveForm?.Values[0]}\" and left the keys at {At()}");
            Part<LineEdit>("FormField_1")?.GrabFocus(); Hold(palette.ActiveForm?.ActiveField == 1, "the active field does not follow the keys");
            Part<Button>("PaletteFormRun")?.GrabFocus(); Press(Key.Enter); Hold(palette.ActiveForm?.Errors[1] != null && At() == "FormField_1", "Enter on Run does not try the form: " + At());
            Part<Button>("PaletteFormCancel")?.GrabFocus(); Press(Key.Enter); Hold(palette.ActiveForm == null && palette.IsOpen && ran.Count == 0, "Enter on Cancel does not close the form alone");
            // Escape on every control leaves the form alone, and what was typed comes back with it.
            foreach (string name in order.Take(5))
            {
                Form("Assign Buffer A or B", buffers); Write(1, "p0007"); Part<Control>(name)?.GrabFocus(); Press(Key.Escape);
                Hold(palette.IsOpen && palette.ActiveForm == null && palette.Query.Text == "Assign Buffer A or B" && At() == "PaletteQuery", "Escape on " + name); palette.Accept(); Hold(palette.ActiveForm?.Values[1] == "p0007", "Escape lost what was typed: " + name);
            }
            // A completion is reached and chosen by the keys.
            Form(SampleArguments.CapRow, SampleArguments.CapRow + "|"); Write(0, "C1"); Part<LineEdit>("FormField_0")?.GrabFocus(); Press(Key.Tab); Press(Key.Tab); Press(Key.Enter); Hold(palette.ActiveForm?.Values[0] == "C10" && At() == "FormField_0" && ran.Count == 0, $"the second completion gave \"{palette.ActiveForm?.Values[0]}\" and left the keys at {At()}");
            // 7. Browse asks for a file that is there, or for one to write.
            palette.Files = new FileChoice((question, _, answer) => { asked.Add(question.Ask); answer(new[] { "C:/x.one" }, 0); return null; });
            foreach (var (row, field) in new[] { ("file.document.open", 0), ("file.session.backup", 0), ("file.document.save_as", 1) }) { Form(row, row + "|"); Part<Button>("FormBrowse_" + field)?.GrabFocus(); Press(Key.Enter); Hold(palette.ActiveForm?.Values[field] == "C:/x.one", "Browse gave no path: " + row); }
            Hold(asked.SequenceEqual(new[] { FileAsk.Open, FileAsk.Save, FileAsk.Save }), "Browse asks to " + string.Join(", ", asked));

            // (a), (b): another Ctrl+K, a look at another row and more letters lose nothing.
            Form("Set Target", target); Write(0, "p0001"); palette.Query.GrabFocus(); palette.Open(true); Hold(palette.ActiveForm?.Values[0] == "p0001" && palette.Query.Text == "Set Target" && At() == "FormField_0", "a second Ctrl+K takes the form away");
            Form("set", target, others); Write(0, "p0001"); palette.Move(-1); Hold(palette.ActiveForm == null, "the form stays under another row"); palette.Move(1); palette.Accept(); Hold(palette.ActiveForm?.Values[0] == "p0001", "a look at another row loses what was typed");
            palette.Query.Text = "Set Targe"; palette.Query.EmitSignal(LineEdit.SignalName.TextChanged, "Set Targe"); palette.Type("Set Target"); palette.Accept(); Hold(palette.ActiveForm?.Values[0] == "p0001", "a letter in the query loses what was typed");

            // (d) The row that lists more has no menu, and a found piece no pin.
            Fresh("C1"); Go(PaletteModel.MoreCommand + "|Piece"); Click(PaletteModel.MoreCommand + "|Piece", MouseButton.Right); Hold(palette.MenuRow < 0 && Part<Control>("PaletteRowMenu") == null && palette.Notice.Visible, "the row that lists more has a menu");
            string piece = Found.Row + "|O30.C1.b"; palette.Bind += _ => { }; Fresh("C1"); Go(piece); Click(piece, MouseButton.Right); Hold(palette.MenuRow >= 0 && Part<Button>("RowPin") == null && Part<Button>("RowBind") != null, "a found piece has a pin"); palette.MenuPin(); Hold(!model.Pins.Contains(piece), "a found piece was pinned");

            // (h) What stands after a "... first" is what the next press is for.
            Fresh("view.close"); int before = looks; Part<Button>("PalettePrerequisite")?.GrabFocus(); Press(Key.Enter); Hold(history && palette.IsOpen && looks == before + 1 && Highlighted().StartsWith("view.close|", StringComparison.Ordinal), "the palette does not look again after the row that was to come first");
        }
        finally { palette.Close(); host.RemoveChild(palette); palette.QueueFree(); }

        // 8. The find field: Tab goes past it, and a click or Enter opens the finder.
        var strip = new HBoxContainer(); var find = new PlainField { Text = "C1" }; var next = new Button { Name = "AfterFind" }; strip.AddChild(find); strip.AddChild(next); host.AddChild(strip); var opened = new List<(string, bool)>();
        try
        {
            PlainField.Asks(find, (text, byKeyboard) => opened.Add((text, byKeyboard)));
            find.GrabFocus(); Press(Key.Tab); Hold(opened.Count == 0 && At() == "AfterFind", $"the keys in the find field opened the finder {opened.Count} times and went to {At()}");
            find.EmitSignal(Control.SignalName.GuiInput, new InputEventMouseButton { ButtonIndex = MouseButton.Left, Pressed = true }); find.GrabFocus(); Press(Key.Enter); Hold(opened.SequenceEqual(new[] { ("C1", false), ("C1", true) }), "a click and Enter opened it " + opened.Count + " times");
        }
        finally { host.RemoveChild(strip); strip.QueueFree(); }
        Require(wrong.Count == 0, fault, $"{wrong.Count} of {held} presses of the finder are wrong:\n  " + string.Join("\n  ", wrong));
        return held;
    }

    // A21 (ADR-D01.7; D03-P-13), on the lab's frame, with a label of the frame's that shortens (the lane's window is
    // small, so the frame's own labels are all short of room). With a text far wider than the label, the pointer on
    // it puts the full text in the routed view's status line, and the other view's line is its own; a key's notice
    // comes first; a text that fits writes nothing; and the status line is the view's own again when the pointer
    // leaves. A label that wraps and a control outside the frame write nothing. Last, the pointer itself: a motion
    // over the label and the frame's own process step.
    private static void AShortenedLabelsFullTextInTheStatusLine(Node host, ChromeFrame frame, string fault)
    {
        string wide = "A text far wider than its label: " + string.Join(", ", Enumerable.Repeat("no text slot has a fixed width", 24));
        Label probe = ChromeWidgets.Text(wide, "", true), outside = ChromeWidgets.Text(wide, "", true);
        var room = new Vector2(48, 20); var covers = new List<CanvasItem>();
        try
        {
            if (frame.OpenOverlay is { } standing) standing.Close();
            frame.ShowFullText(null);
            ViewFrame view = frame.RoutedView, other = ReferenceEquals(view, frame.Global) ? frame.Local : frame.Global;
            string own = view.Status.Text, others = other.Status.Text;
            frame.AddChild(probe); probe.Position = Vector2.Zero; probe.Size = room;
            Require(probe.IsVisibleInTree() && ChromeWidgets.Shortened(probe) == wide, fault, $"the fixture: the label is not drawn shortened at {probe.Size.X} px");
            frame.ShowFullText(probe);
            Require(frame.FullTextShown == wide && view.Status.Text == wide && view.Status.TooltipText == wide, fault, "the routed view's status line does not show the shortened label's full text: " + view.Status.Text);
            Require(other.Status.Text == others, fault, "the view that is not routed changed its status line");
            view.KeyNote = "a key's notice";
            Require(view.Status.Text == "a key's notice", fault, "a key's notice does not come before the full text");
            view.KeyNote = null;
            Require(view.Status.Text == wide, fault, "the full text is not back after the key's notice");
            // A text that fits writes nothing, with the pointer still on the label.
            probe.Text = "ok"; frame.ShowFullText(probe);
            Require(ChromeWidgets.Shortened(probe) == null && frame.FullTextShown == null && view.Status.Text == own, fault, "a label that fits wrote in the status line: " + view.Status.Text);
            probe.Text = wide; frame.ShowFullText(probe);
            Require(view.Status.Text == wide, fault, "the full text is not shown again when the label is short of room again");
            // The pointer leaves.
            frame.ShowFullText(null);
            Require(frame.FullTextShown == null && view.Status.Text == own && view.Status.TooltipText != wide, fault, "the full text stays after the pointer left");
            // The status line wraps and is never shortened; a control that is not the frame's writes nothing.
            frame.ShowFullText(view.Status);
            Require(frame.FullTextShown == null, fault, "the status line's own label reads as shortened");
            host.AddChild(outside); outside.Size = room;
            Require(ChromeWidgets.Shortened(outside) == wide, fault, "the fixture: the label outside the frame is not shortened");
            frame.ShowFullText(outside);
            Require(frame.FullTextShown == null && view.Status.Text == own, fault, "a label outside the frame wrote in the status line");
            outside.Visible = false;
            // The pointer itself: a motion over the label, which is the frame's last child and so its topmost
            // control there, and then the frame's own process step.
            Vector2 at = probe.GetGlobalRect().GetCenter(); Control? hovered = null;
            for (int tries = 0; tries < 8; tries++)
            {
                frame.GetViewport().PushInput(new InputEventMouseMotion { Position = at, GlobalPosition = at });
                hovered = frame.GetViewport().GuiGetHoveredControl();
                if (hovered == null || ReferenceEquals(hovered, frame) || frame.IsAncestorOf(hovered) || hovered.IsAncestorOf(frame)) break;
                // A panel that another check left over the frame, in the lane's small window: out of the way, and
                // back when this check ends.
                Node top = hovered;
                while (top.GetParent() is { } parent && !parent.IsAncestorOf(frame)) top = parent;
                if (top is not CanvasItem cover || !cover.Visible) break;
                cover.Visible = false; covers.Add(cover);
            }
            Require(ReferenceEquals(hovered, probe), fault, "the fixture: the label does not take the pointer: under " + (hovered == null ? "nothing" : hovered.GetType().Name + " " + hovered.Name));
            frame._Process(0);
            Require(frame.FullTextShown == wide && frame.RoutedView.Status.Text == wide, fault, $"the pointer on the label does not show its full text: shown \"{frame.FullTextShown}\"");
            Vector2 away = new(-50, -50);
            frame.GetViewport().PushInput(new InputEventMouseMotion { Position = away, GlobalPosition = away });
            frame._Process(0);
            Require(frame.FullTextShown == null && frame.RoutedView.Status.Text == own, fault, "the full text stays after the pointer moved off the label");
            GD.Print("LOOKLAB_D03_FULL_TEXT shown=3 fits=1 pointer=1 chars=" + wide.Length);
        }
        finally
        {
            probe.QueueFree(); outside.QueueFree();
            foreach (CanvasItem cover in covers) if (GodotObject.IsInstanceValid(cover)) cover.Visible = true;
            frame.ShowFullText(null); frame.Notification((int)Node.NotificationWMMouseExit);
        }
    }

    // A20 (ADR-D01.2; D03-P-02), on the lab's frame. theme.select with a family's id selects that family,
    // which is no step of the layout history (the owner's Q2.3), and an id that names no family is refused. With a
    // LayoutKeeps on the frame and the sample session's tracker: a layout file's layouts become saved layouts, each
    // with its tab, the frame shows the first, and the layout history gains one step, "Layout file". Its undo shows
    // the layout that was left and the saved layouts stay. A damaged file loads nothing and makes no step.
    private static void AThemeByItsFamilyAndALayoutFile(Node host, ChromeFrame frame, string fault)
    {
        LabKit kit = LabFrame.KitOf(frame); LabDemo demo = LabFrame.DemoOf(frame);
        string theme = frame.Tokens.Theme.Id, other = theme == "paper" ? "graphite" : "paper";
        string stored = frame.Model.Store(), layout = frame.Workspace; bool rearranged = frame.WorkspaceModified; LayoutKeeps? before = frame.Keeps;
        string Newest() => demo.Layout.Steps[demo.Layout.Cursor].Name;
        bool Tab(string id) => frame.FindChildren("*", "Button", true, false).OfType<Button>().Any(button => button.HasMeta("workspace") && (string)button.GetMeta("workspace") == id);
        try
        {
            Require(before == null, fault, "the fixture: Look Lab's own frame keeps layouts");
            int steps = demo.Layout.Steps.Count;
            // The outside review's U-11: a top-bar chip is made once and outlives each rebuild, so it reads its colour
            // role again under the new family and does not keep the colour of the family it was made under.
            Label? chip = frame.BarTools.GetNodeOrNull<PanelContainer>("SampleChip")?.GetChild<Label>(0);
            Color dim = frame.Tokens.C("text.dim");
            Require(chip != null && chip.GetThemeColor("font_color") == dim, fault, "the fixture: the sample chip is not in the dim text colour");
            kit.Run(ThemeRows.Row, other); frame.Flush();
            Require(frame.Tokens.Theme.Id == other && demo.Layout.Steps.Count == steps, fault,
                $"theme.select {other} does not select that family, or is a step: {frame.Tokens.Theme.Id}, {Newest()}");
            Require(frame.Tokens.C("text.dim") != dim, fault, "the fixture: the two families have one dim text colour");
            Require(chip!.GetThemeColor("font_color") == frame.Tokens.C("text.dim"), fault,
                $"the sample chip kept the colour of {theme} under {other}: {chip.GetThemeColor("font_color")}, {frame.Tokens.C("text.dim")}");
            kit.Run(ThemeRows.Row, other); frame.Flush();
            Require(frame.Tokens.Theme.Id == other && demo.Layout.Steps.Count == steps, fault, "the family in use, selected again, made a step");
            kit.Run(ThemeRows.Row, "slate"); frame.Flush();
            Require(frame.Tokens.Theme.Id == other && demo.Layout.Steps.Count == steps && frame.MessageWarns
                && frame.Message == "Select theme family: no theme family is named slate; the families are graphite, paper", fault, "a family that is not there was not refused: " + frame.Message);
            kit.Run(ThemeRows.Row, theme); frame.Flush();
            Require(frame.Tokens.Theme.Id == theme && demo.Layout.Steps.Count == steps, fault, "theme.select did not come back to " + theme);
            Require(chip.GetThemeColor("font_color") == dim, fault, "the sample chip did not come back to its colour under " + theme);

            var keeps = new LayoutKeeps(); frame.Keeps = keeps;
            IReadOnlyDictionary<string, string> files = LayoutKeeps.SampleFiles(frame.Workspaces);
            frame.SelectWorkspace("solve"); frame.Flush();
            steps = demo.Layout.Steps.Count; string? refused = "unset";
            demo.Tracker.Run(LayoutKeeps.ApplyStep, () => refused = frame.LoadLayouts(LayoutKeeps.SampleFile, files[LayoutKeeps.SampleFile]));
            Require(refused == null && frame.Workspace == "user:Wide views" && !frame.WorkspaceModified && keeps.Writes == 2 && string.Join("|", keeps.Saved) == "user:Wide views|user:Plain", fault,
                $"the sample file's layouts are not the frame's: {refused}, {frame.Workspace}, {string.Join("|", keeps.Saved)}");
            Require(frame.Message == "Loaded 2 layouts from sample-layouts.json; showing Wide views" && !frame.MessageWarns, fault, "the load says: " + frame.Message);
            Require(demo.Layout.Steps.Count == steps + 1 && Newest() == LayoutKeeps.ApplyStep, fault, $"the load is not one layout step: {demo.Layout.Steps.Count - steps} steps, {Newest()}");
            Require(Tab("user:Wide views") && Tab("user:Plain"), fault, "a loaded layout has no tab");
            string shown = frame.Model.Store();
            kit.Run("layout.undo", null); frame.Flush();
            Require(frame.Workspace == "solve" && keeps.Saved.Count == 2 && Tab("user:Plain"), fault, "the step's undo does not show the layout that was left, or took a saved layout: " + frame.Workspace);
            kit.Run("layout.redo", null); frame.Flush();
            Require(frame.Workspace == "user:Wide views" && frame.Model.Store() == shown, fault, "the step's redo does not show the file's first layout: " + frame.Workspace);
            // A damaged file loads nothing: no layout, no step, and the frame is as it was.
            steps = demo.Layout.Steps.Count;
            demo.Tracker.Run(LayoutKeeps.ApplyStep, () => refused = frame.LoadLayouts(LayoutKeeps.DamagedFile, files[LayoutKeeps.DamagedFile]));
            Require(refused == "damaged-layouts.json is refused whole: Editor over views: the stored arrangement tabs a pane over the Global and Local views", fault, "the damaged file's refusal: " + refused);
            Require(demo.Layout.Steps.Count == steps && keeps.Writes == 2 && keeps.Saved.Count == 2 && frame.Workspace == "user:Wide views" && frame.Model.Store() == shown, fault, "a damaged file loaded something or made a step");
            GD.Print("LOOKLAB_D03_FILE_ROWS theme=" + other + " layouts=" + keeps.Saved.Count + " steps=1 refused=1");
        }
        finally
        {
            frame.Keeps = before; frame.SelectWorkspace(layout); frame.Model.Apply(stored);
            if (!rearranged) frame.MarkBaseline();
            if (frame.Tokens.Theme.Id != theme) kit.Run(ThemeRows.Row, theme);
            frame.Flush();
        }
    }

    // A23 (ADR-D01.19, .64; D03-L-09), on the lab's rail. The row's arm shows beside the rail's label as the held key
    // does; two digit keys select the working orbit and the jump lets go, so a later digit is not the rail's; Esc lets
    // go with nothing selected; a pair that names no orbit selects nothing; and the held key holds as it did.
    private static void TheOrbitJumpRowArmsTheRail(Node host, ChromeFrame frame, string fault)
    {
        LabKit kit = LabFrame.KitOf(frame); LabSolve solve = LabFrame.SolveOf(frame);
        OrbitRail rail = solve.Rail!; int home = solve.Demo.State.Orbit; int to = home == 12 ? 13 : 12;
        var said = rail.FindChild(OrbitRail.JumpLabel, true, false) as Label;
        static InputEventKey Down(Key key) => new() { PhysicalKeycode = key, Keycode = key, Pressed = true };
        static Key Digit(int digit) => (Key)((long)Key.Key0 + digit);
        try
        {
            if (frame.OpenOverlay is { } standing) standing.Close();
            frame.GetViewport().GuiReleaseFocus();
            Require(said != null && rail.IsVisibleInTree() && !rail.Jump.Held && !rail.Armed.Armed, fault, "the fixture: the rail has no jump label, is hidden, or holds a jump");
            string idle = said!.Text;
            // The row arms the jump, and the rail says so as it does for the held key.
            rail.Arm();
            Require(rail.Armed.Armed && said.Text == "O__", fault, $"the armed rail says \"{said.Text}\"");
            rail._Input(Down(Digit(to / 10)));
            Require(rail.Armed.Armed && said.Text == $"O{to / 10}_" && solve.Demo.State.Orbit == home, fault, $"after one digit the rail says \"{said.Text}\"");
            rail._Input(Down(Digit(to % 10)));
            Require(!rail.Armed.Armed && !rail.Jump.Held && said.Text == idle && solve.Demo.State.Orbit == to, fault,
                $"two digits did not select O{to:00}: orbit {solve.Demo.State.Orbit}, and the rail says \"{said.Text}\"");
            // A later digit is no longer the rail's.
            rail._Input(Down(Digit(0))); rail._Input(Down(Digit(1)));
            Require(solve.Demo.State.Orbit == to && said.Text == idle, fault, "a digit after the jump let go was the rail's");
            // Esc lets go and selects nothing.
            rail.Arm(); rail._Input(Down(Digit(0))); rail._Input(Down(Key.Escape));
            Require(!rail.Armed.Armed && !rail.Jump.Held && said.Text == idle && solve.Demo.State.Orbit == to, fault, "Esc did not let go of the armed jump");
            // A pair that names no orbit selects nothing and lets go.
            rail.Arm(); rail._Input(Down(Digit(9))); rail._Input(Down(Digit(9)));
            Require(!rail.Armed.Armed && solve.Demo.State.Orbit == to && said.Text == idle, fault, "a pair past the atlas did not let go");
            // The held key is as it was: it holds over a pair, and its release lets go.
            rail._Input(Down(Key.O));
            Require(rail.Jump.Held && !rail.Armed.Armed && said.Text == "O__", fault, "the held key does not hold the jump");
            rail._Input(Down(Digit(home / 10))); rail._Input(Down(Digit(home % 10)));
            Require(rail.Jump.Held && solve.Demo.State.Orbit == home, fault, $"the held key's pair did not select the orbit, or let go: orbit {solve.Demo.State.Orbit}");
            rail._Input(new InputEventKey { PhysicalKeycode = Key.O, Keycode = Key.O, Pressed = false });
            Require(!rail.Jump.Held && said.Text == idle, fault, "the key's release did not let go");
            GD.Print("LOOKLAB_D03_ORBIT_JUMP armed=3 held=1 to=" + OrbitAtlas.Name(to) + " home=" + OrbitAtlas.Name(home));
        }
        finally
        {
            rail.Armed.Release(); rail.Refresh();
            if (solve.Demo.State.Orbit != home) kit.Run("orbit.switch", OrbitAtlas.Name(home));
            frame.Flush();
        }
    }

    // A22 (ADR-D01.18; D03-L-08), on the lab's own palette. With nothing selected the palette is as it was, and the
    // "Show all" row is refused. The finder with an orbit's name opens over that orbit: a line under the query names
    // it, the list holds its rows only, the switch lists every row and back (by its press and by its row), and the
    // orbit switch's row runs on that orbit. The pointer on a rail cell is the same selection, and a second press of
    // the finder keeps it. The Library's selected macro is the selection while the Library has the keyboard: its
    // preview row previews that macro. A built-in tool is none.
    private static void PaletteOpensOverASelection(Node host, ChromeFrame frame, string fault)
    {
        LabKit kit = LabFrame.KitOf(frame); LabSolve solve = LabFrame.SolveOf(frame); LabDemo demo = LabFrame.DemoOf(frame);
        CommandPalette palette = frame.Overlays.GetChildren().OfType<CommandPalette>().Single();
        PaletteModel model = kit.Commands;
        string layout = frame.Model.Store(); string? selected = solve.Library.Selected; int home = solve.Demo.State.Orbit;
        var cells = solve.Rail.FindChild("RailCells", true, false) as RailCells;
        var line = palette.FindChild(CommandPalette.OverName, true, false) as HBoxContainer;
        var named = palette.FindChild(CommandPalette.OverLabel, true, false) as Label;
        var all = palette.FindChild(CommandPalette.ShowAllName, true, false) as Button;
        const string label = "Show all commands";
        try
        {
            Require(cells != null && line != null && named != null && all != null, fault, "the palette has no selection line, or the rail no cells");
            if (frame.OpenOverlay is { } standing) standing.Close();
            cells!.EmitSignal(Control.SignalName.MouseExited); frame.GetViewport().GuiReleaseFocus();
            Require(demo.Preview.Pending == null, fault, "the fixture: a preview is pending");
            Require(solve.PaletteOver() == null, fault, $"the fixture: something is selected: rail {solve.Rail.Hovered}, focus {frame.GetViewport().GuiGetFocusOwner()?.Name}");

            // Nothing selected: every row, no line, and the switch's row is refused.
            kit.Run("command.find", null); frame.Flush();
            int every = palette.Rows.Count;
            Require(palette.IsOpen && model.Selection == null && !line!.Visible && every == model.All("").Count && every > 100, fault, "with nothing selected the palette is not as it was");
            kit.Run(PaletteSelection.ShowAllRow, null); frame.Flush();
            Require(!model.ShowAll && frame.Message == label + ": " + PaletteSelection.NotOver, fault, "Show all ran with no selection: " + frame.Message);
            palette.Close();
            kit.Run(PaletteSelection.ShowAllRow, null); frame.Flush();
            Require(!palette.IsOpen && frame.Message == label + ": " + PaletteSelection.NotOver, fault, "Show all ran with the palette closed: " + frame.Message);

            // The finder with an orbit's name opens over it.
            int orbit = (home + 5) % OrbitAtlas.Count; string name = OrbitAtlas.Name(orbit);
            kit.Run("command.find", "O99"); frame.Flush();
            Require(!palette.IsOpen && frame.Message?.EndsWith(SampleSelections.NoSelection, StringComparison.Ordinal) == true, fault, "the finder opened over an orbit the puzzle has not: " + frame.Message);
            kit.Run("command.find", name); frame.Flush();
            int rows = palette.Rows.Count;
            Require(palette.IsOpen && model.Selection is { Kind: PaletteSelection.Orbit } over && over.Reference == name && model.Filtering, fault, "the finder did not open over " + name);
            Require(line!.Visible && named!.Text == "For orbit " + name && all!.Text == "Show all" && !all.ButtonPressed, fault, $"the line does not name the selection: \"{named!.Text}\"");
            Require(rows > 5 && rows < 30 && rows == model.Rows("").Count && palette.Rows.Any(r => r.Id == "orbit.switch|" + name && r.Unavailable == null)
                && palette.Rows.All(r => r.Argument == null || r.Argument == name), fault, "the list over an orbit is not its rows: " + rows);
            // The switch, by its press and by its row.
            all!.EmitSignal(BaseButton.SignalName.Pressed); frame.Flush();
            Require(palette.IsOpen && model.ShowAll && palette.Rows.Count == every && line.Visible && all.ButtonPressed && model.Selection?.Reference == name, fault, "the switch did not list every row");
            kit.Run(PaletteSelection.ShowAllRow, null); frame.Flush();
            Require(palette.IsOpen && !model.ShowAll && palette.Rows.Count == rows && !all.ButtonPressed, fault, "the switch's row did not list the selection's rows again");
            // A row runs on the selection, and the selection goes with the opening.
            palette.Type("orbit.switch");
            Require(palette.Rows.Count == 1 && palette.Accept() && !palette.IsOpen && model.Selection == null && solve.Demo.State.Orbit == orbit, fault,
                $"the orbit switch's row did not run on {name}: orbit {solve.Demo.State.Orbit}");
            kit.Run("orbit.switch", OrbitAtlas.Name(home)); frame.Flush();

            // The pointer on a rail cell is the same selection; a second press of the finder keeps it.
            IReadOnlyList<RailCell> placed = solve.Rail.Cells();
            int place = Enumerable.Range(0, placed.Count).First(i => placed[i].Orbit == orbit);
            float step = Math.Max(1, cells.Size.X / OrbitAtlas.Count);
            cells._GuiInput(new InputEventMouseMotion { Position = new Vector2((place + .5f) * step, cells.Size.Y / 2) });
            Require(solve.Rail.Hovered == orbit && solve.PaletteOver() is { Kind: PaletteSelection.Orbit } hovered && hovered.Reference == name, fault, "the pointer on a rail cell is not its orbit's selection");
            kit.Run("command.find", null); frame.Flush();
            cells.EmitSignal(Control.SignalName.MouseExited);
            kit.Run("command.find", null); frame.Flush();
            Require(palette.IsOpen && solve.Rail.Hovered == null && model.Selection?.Reference == name && palette.Rows.Count == rows, fault, "a second press of the finder lost the selection");
            palette.Close();
            Require(model.Selection == null, fault, "the selection outlived the palette");

            // The Library's selected macro, while the Library has the keyboard.
            LibraryRecord macro = solve.Library.Records.First(r => r.IsMacro), tool = solve.Library.Records.First(r => r.Kind == LibraryKind.BuiltInTool);
            kit.Run("macro.base.open", null); frame.Flush();
            Require(solve.Library.Select(macro.Name) == null, fault, "the Library did not select " + macro.Name);
            solve.LibraryView.Focus();
            Require(solve.PaletteOver() is { Kind: PaletteSelection.Macro } held && held.Name == "macro " + macro.Name, fault, "the Library's macro is not the selection while the Library has the keyboard");
            kit.Run("command.find", null); frame.Flush();
            Require(palette.IsOpen && named.Text == "For macro " + macro.Name && palette.Rows.Any(r => r.Command == "macro.select" && r.Argument == macro.Name && r.Unavailable == null)
                && palette.Rows.Count < every, fault, "the palette did not open over the Library's macro");
            int macroRows = palette.Rows.Count;
            palette.Type("operation.preview");
            Require(palette.Rows.Count == 1 && palette.Rows[0].Argument == LibraryModel.PreviewRequest(macro.Name) && palette.Accept(), fault, "the preview row does not take the macro");
            frame.Flush();
            Require(demo.Preview.Pending is { } shown && shown.Moves.SequenceEqual(macro.Word) && solve.Library.Selected == macro.Name, fault, "the preview row did not preview the selected macro");
            kit.Run("operation.preview.cancel", null); frame.Flush();
            // A built-in tool is no selection, and nor is the macro once the keyboard has left the Library.
            frame.GetViewport().GuiReleaseFocus();
            Require(solve.PaletteOver() == null, fault, "the macro is the selection with the keyboard elsewhere and the pointer off its row");
            Require(solve.Library.Select(tool.Name) == null, fault, "the Library did not select " + tool.Name);
            solve.LibraryView.Focus();
            Require(solve.PaletteOver() == null, fault, "a built-in tool is a selection");
            GD.Print("LOOKLAB_D03_PALETTE_OVER all=" + every + " orbit=" + rows + " macro=" + macroRows);
        }
        finally
        {
            if (palette.IsOpen) palette.Close();
            if (demo.Preview.Pending != null) kit.Run("operation.preview.cancel", null);
            if (solve.Demo.State.Orbit != home) kit.Run("orbit.switch", OrbitAtlas.Name(home));
            if (selected != null) solve.Library.Select(selected);
            cells?.EmitSignal(Control.SignalName.MouseExited); frame.GetViewport().GuiReleaseFocus();
            frame.Model.Apply(layout); frame.Flush();
        }
    }

    private static string[] Marks(Node under) => under.FindChildren(AppearancePanel.MarkPrefix + "*", "Label", true, false).Select(mark => mark.Name.ToString()).ToArray();

    // A19 (ADR-D03.9), on mounted controls. With the marks on, the Appearance panel holds a control for every one of its
    // settings, Rewards among them, and draws the mark beside each whose value differs. The palette lists the "Settings"
    // group under its heading after the commands, marks a changed setting, and runs a setting's row as settings.show
    // with its id. The key map's header holds the keys' controls once the host gives the settings; each asks for its row.
    private static void SettingsGroupAndMarks(Node host, ChromeFrame frame, string fault)
    {
        string root = OS.GetCmdlineUserArgs()[0];
        var registry = CommandRegistry.FromTable(System.IO.File.ReadAllText(System.IO.Path.Combine(root, "docs/progress/1.0/command-table.json")));
        registry.AddRows(System.IO.File.ReadAllText(System.IO.Path.Combine(root, "tools/looklab/data/design/command-rows-d03.json")));
        Keymap keymap = Keymap.Parse(System.IO.File.ReadAllText(System.IO.Path.Combine(root, "tools/looklab/data/design/keymap.json")), registry);
        // The theme families are read as the frame's host reads them (LabFrame.Attach): a dock panel that is not shown
        // is not in the frame's tree, so the frame's own Appearance panel cannot be asked.
        string design = System.IO.Path.Combine(root, "tools/looklab/data/design");
        DesignSystem system = DesignSystem.Load(System.IO.Path.Combine(design, "system.json"));
        ThemeFamily[] themes = System.IO.Directory.GetFiles(System.IO.Path.Combine(design, "themes"), "*.json").OrderBy(p => p, StringComparer.Ordinal).Select(p => ThemeFamily.Load(p, system)).ToArray();
        var look = new Appearance(system, themes);
        var panel = new AppearancePanel(look);
        var model = new PaletteModel(registry, keymap, (command, argument) => command == SettingsList.Row ? SettingsList.Reason(SettingsList.Of(look), argument) : null) { Settings = () => SettingsList.Of(look) };
        var palette = new CommandPalette(model, () => frame.Tokens);
        var map = new KeyMapPanel(frame, registry);
        var ran = new List<PaletteRow>(); var asks = new List<string>();
        palette.Run += row => ran.Add(row);
        map.Ask += (command, argument) => asks.Add(command + " " + argument);
        host.AddChild(panel); host.AddChild(palette); host.AddChild(map);
        try
        {
            // The Appearance panel: as it was with the marks off; with them on, a control for each of its settings.
            Require(panel.FindChild(SettingsList.RewardsControl, true, false) == null && Marks(panel).Length == 0, fault, "the Appearance panel has a Rewards control or a mark with the marks off");
            panel.DefaultMarks = true;
            Require(panel.FindChild(SettingsList.RewardsControl, true, false) is CheckButton { ButtonPressed: true } && Marks(panel).Length == 0, fault,
                "with the marks on, Rewards is not a pressed control, or a mark is drawn at the defaults: " + string.Join(", ", Marks(panel)));
            foreach (Setting setting in SettingsList.Of(look))
                Require(panel.FindChild(setting.Control, true, false) is Control, fault, $"the Appearance panel has no control named {setting.Control} for {setting.Id}");
            panel.Edit(a => a.HighContrast = true, false, false);
            Require(Marks(panel).SequenceEqual(new[] { AppearancePanel.MarkPrefix + "HighContrast" }), fault, "after high contrast the marks are: " + string.Join(", ", Marks(panel)));
            panel.Edit(a => a.SetDisplayScale(1.25), true, false);
            Require(Marks(panel).SequenceEqual(new[] { AppearancePanel.MarkPrefix + "ScaleSlider", AppearancePanel.MarkPrefix + "HighContrast" }), fault,
                "after the scale the marks are: " + string.Join(", ", Marks(panel)));
            Require(panel.FindChild(AppearancePanel.MarkPrefix + "ScaleSlider", true, false) is Label { Text: SettingsList.Mark, TooltipText: "Changed. Default: 1.00x" }, fault, "the scale's mark does not say its default");
            ((CheckButton)panel.FindChild(SettingsList.RewardsControl, true, false)).ButtonPressed = false;
            Require(!look.Rewards && Marks(panel).Contains(AppearancePanel.MarkPrefix + SettingsList.RewardsControl), fault, "the Rewards control did not turn rewards off, or carries no mark");
            panel.Edit(a => a.HighContrast = false, false, false);
            Require(!Marks(panel).Contains(AppearancePanel.MarkPrefix + "HighContrast") && Marks(panel).Length == 2, fault, "a value back at its default keeps its mark: " + string.Join(", ", Marks(panel)));

            // The palette: the group under its heading, after the commands; a changed setting carries the mark. The
            // acceptance run of 8 December 2026 (A6): a plain word no longer matches a row's id, so "settings" lists the
            // group alone (no label starts with it); "setting" finds settings.show by its label "Show a setting" too.
            palette.Open(); palette.Type("setting");
            int group = palette.Rows.ToList().FindIndex(SettingsList.IsRow);
            Require(group > 0 && palette.Rows.Count - group == SettingsList.Of(look).Count && palette.Rows.Skip(group).All(SettingsList.IsRow), fault,
                $"the Settings group is not every setting after the commands: it starts at {group} of {palette.Rows.Count}");
            Require(palette.FindChild("PaletteSettingsHead", true, false) is Label { Text: "SETTINGS" }, fault, "the Settings group has no heading");
            palette.Type("changed");
            Require(palette.Rows.Count(SettingsList.IsRow) == 2 && palette.FindChildren("PaletteChanged", "Label", true, false).Count == 2, fault,
                $"the search for changed finds {palette.Rows.Count(SettingsList.IsRow)} settings and draws {palette.FindChildren("PaletteChanged", "Label", true, false).Count} marks");
            palette.Type("display scale");
            palette.Move(palette.Rows.ToList().FindIndex(SettingsList.IsRow));
            Require(palette.Accept() && ran.Count == 1 && ran[0].Command == SettingsList.Row && ran[0].Argument == "appearance.scale" && !palette.IsOpen, fault,
                "a setting's row did not run as settings.show with its id");

            // The key map: no control without the host's settings; with them, each control asks for its row.
            map.Refresh();
            Require(map.FindChild("KeyMapSettings", true, false) is Control { Visible: false }, fault, "the key map's header shows the keys' controls with no settings given");
            var keys = new KeySettings("left-hand", false, true, true, 2, 0);
            map.Settings = () => keys;
            map.Refresh();
            Require(map.FindChild("KeyMapSettings", true, false) is Control { Visible: true } && map.FindChild(SettingsList.KeySetControl, true, false) is Button { Text: "Set: left-hand" }
                && map.FindChild(SettingsList.OwnControl, true, false) is Button { Text: "Own: 2 keys", Visible: true, Disabled: false }, fault, "the key map's header does not show the keys' settings");
            Require(Marks(map).SequenceEqual(new[] { SettingsList.KeySetControl, SettingsList.DisclosureControl, SettingsList.OwnControl }.Select(control => AppearancePanel.MarkPrefix + control)), fault,
                "the key map's marks are: " + string.Join(", ", Marks(map)));
            ((Button)map.FindChild(SettingsList.KeySetControl, true, false)).EmitSignal(BaseButton.SignalName.Pressed);
            ((CheckButton)map.FindChild(SettingsList.DisclosureControl, true, false)).ButtonPressed = true;
            ((Button)map.FindChild(SettingsList.OwnControl, true, false)).EmitSignal(BaseButton.SignalName.Pressed);
            Require(asks.SequenceEqual(new[] { "keymap.preset.set ", KeyDisclosure.Row + " on", "keymap.defaults " }), fault, "the key map's controls asked for: " + string.Join("; ", asks));
            keys = new KeySettings(KeySets.Default, true, true);
            map.Refresh();
            Require(Marks(map).Length == 0 && map.FindChild(SettingsList.OwnControl, true, false) is Button { Visible: false }, fault,
                "at the defaults and with no store the key map keeps a mark or the own-bindings control");
            map.Reveal(SettingsList.KeySetControl);
            Require(map.Shown.Pinned && map.Visible, fault, "showing a key setting did not pin the key map open");
            map.Shown.Pin(false);
        }
        finally
        {
            palette.Close();
            host.RemoveChild(panel); panel.QueueFree(); host.RemoveChild(palette); palette.QueueFree(); host.RemoveChild(map); map.QueueFree();
        }
    }

    // A18 (ADR-D03.49), on a mounted editor. The ring shows the menu's entries, each focusable. A drop of an entry on
    // another's place, a drop out of the ring, a row dropped in, and the three twins each raise one radial.edit, and
    // after the host runs it the ring shows the edited menu with the entry still selected.
    private static void RadialEditorGesturesAreEdits(Node host, ChromeFrame frame, string fault)
    {
        string root = OS.GetCmdlineUserArgs()[0];
        var registry = CommandRegistry.FromTable(System.IO.File.ReadAllText(System.IO.Path.Combine(root, "docs/progress/1.0/command-table.json")));
        Keymap defaults = Keymap.Parse(System.IO.File.ReadAllText(System.IO.Path.Combine(root, "tools/looklab/data/design/keymap.json")), registry);
        Keymap keymap = defaults;
        var own = new KeymapOverrides();
        var model = new PaletteModel(registry, keymap, (command, argument) => null);
        var editor = new RadialEditor(registry, model, () => keymap, () => frame.Tokens);
        var edits = new List<string>();
        editor.Edit += edit =>
        {
            edits.Add(edit);
            if (RadialEdits.Apply(keymap, registry, edit, out RadialMenu? edited, out _) == null) { own.SetRadial(edited!); keymap = own.Over(defaults, registry); }
        };
        host.AddChild(editor);
        try
        {
            if (frame.OpenOverlay is { } standing) standing.Close();
            editor.Open("radial.view");
            RadialMenu before = defaults.Radials["radial.view"]; int n = before.Entries.Count;
            Require(editor.IsOpen && editor.Entries.Count == n && editor.Entries.All(entry => entry.FocusMode == Control.FocusModeEnum.All), fault, "the editor does not show the menu's entries, each focusable");
            Require(editor.MoveLeft.Disabled && !editor.MoveRight.Disabled && !editor.TakeOut.Disabled, fault, "the first entry's twins are not as its place allows");
            // A drop of entry 1 on entry 3's place.
            editor.Drop(0, null, editor.PlaceOf(2));
            Require(edits.SequenceEqual(new[] { RadialEdits.Move("radial.view", 1, 3) }) && editor.Entries.Count == n && editor.Entries[2].Text == RadialEdits.LabelOf(registry, before.Entries[0])
                && editor.Model!.Selected == 2 && editor.Entries[2].ButtonPressed, fault, "a drop on another place did not move the entry and keep it selected: " + string.Join("; ", edits));
            // Its twin, the Move left button, brings it back one place.
            editor.MoveLeft.EmitSignal(BaseButton.SignalName.Pressed);
            Require(edits.Count == 2 && edits[1] == RadialEdits.Move("radial.view", 3, 2) && editor.Model!.Selected == 1, fault, "Move left did not ask for its move");
            // A drop beyond the ring takes the entry out; in the hub it does nothing.
            editor.Drop(1, null, Vector2.Zero);
            Require(edits.Count == 2, fault, "a drop in the hub edited the menu");
            editor.Drop(1, null, new Vector2(editor.Reach * 2, 0));
            Require(edits.Count == 3 && edits[2] == RadialEdits.Remove("radial.view", 2) && editor.Entries.Count == n - 1, fault, "a drop out of the ring did not take the entry out");
            // A row dropped into the ring joins it; a press of a row does the same.
            Require(editor.RowButtons.Count > 0 && editor.RowButtons.Count <= RadialEditor.RowsShown, fault, "the editor lists no rows to add");
            editor.Filter.Text = "help"; editor.Filter.EmitSignal(LineEdit.SignalName.TextChanged, "help");
            PaletteRow row = model.Rows("help")[0];
            editor.Drop(-1, row, new Vector2(0, editor.Reach / 2));
            Require(edits.Count == 4 && edits[3] == RadialEdits.Add("radial.view", row.Command, row.Argument) && editor.Entries.Count == n
                && editor.Entries[^1].Text == RadialEdits.LabelOf(registry, keymap.Radials["radial.view"].Entries[^1]), fault, "a row dropped into the ring did not join it");
            editor.Drop(-1, row, new Vector2(editor.Reach * 3, 0));
            Require(edits.Count == 4, fault, "a row dropped away from the ring joined it");
        }
        finally
        {
            editor.Close();
            host.RemoveChild(editor);
            editor.QueueFree();
        }
    }

    // A17 (ADR-D03.49), on a mounted palette. With no radial targets the row menu is its three items. With the
    // keymap's radials given it shows one more item for each, a press raises the row and the radial, and the edit
    // that argument asks for adds the row to that menu, which then opens with one more entry.
    private static void PaletteRowMenuAddsToARadial(Node host, ChromeFrame frame, string fault)
    {
        string root = OS.GetCmdlineUserArgs()[0];
        var registry = CommandRegistry.FromTable(System.IO.File.ReadAllText(System.IO.Path.Combine(root, "docs/progress/1.0/command-table.json")));
        Keymap keymap = Keymap.Parse(System.IO.File.ReadAllText(System.IO.Path.Combine(root, "tools/looklab/data/design/keymap.json")), registry);
        var model = new PaletteModel(registry, keymap, (command, argument) => null);
        var palette = new CommandPalette(model, () => frame.Tokens);
        var asked = new List<(PaletteRow Row, string Radial)>();
        palette.Radial += (row, radial) => asked.Add((row, radial));
        // The item that binds a key is there only for a host that hears it.
        palette.Bind += _ => { };
        host.AddChild(palette);
        try
        {
            palette.Open(); palette.Type("help"); palette.OpenMenu(0);
            Require(palette.MenuRow == 0 && Buttons(palette).Count(button => button.Name.ToString().StartsWith("Row", StringComparison.Ordinal)) == 3, fault,
                "the row menu is not its three items with no radial to add to");
            palette.RadialTargets = () => keymap.Radials.Values;
            palette.OpenMenu(-1); palette.OpenMenu(0);
            PaletteRow row = palette.Rows[0];
            Button[] items = Buttons(palette).Where(button => button.Name.ToString().StartsWith("RowRadial", StringComparison.Ordinal)).ToArray();
            Require(items.Length == keymap.Radials.Count && items.All(item => item.FocusMode == Control.FocusModeEnum.All), fault,
                $"the row menu shows {items.Length} radial items for {keymap.Radials.Count} radial menus");
            Button toView = items.Single(item => item.Name.ToString() == "RowRadialview");
            Require(toView.Text == "To " + keymap.Radials["radial.view"].Label, fault, "the item does not name its radial menu: " + toView.Text);
            toView.EmitSignal(BaseButton.SignalName.Pressed);
            Require(asked.Count == 1 && asked[0].Row == row && asked[0].Radial == "radial.view" && palette.MenuRow == -1 && palette.IsOpen, fault, "the item did not raise its row and radial once");
            string? why = RadialEdits.Apply(keymap, registry, RadialEdits.Add(asked[0].Radial, row.Command, row.Argument), out RadialMenu? edited, out _);
            Require(why == null && edited!.Entries.Count == keymap.Radials["radial.view"].Entries.Count + 1 && edited.Entries[^1].Command == row.Command, fault,
                "the raised row did not join the radial: " + why);
            palette.Close();
            var overlay = new RadialOverlay(registry, (command, argument) => null, () => frame.Tokens);
            host.AddChild(overlay);
            overlay.Open(edited!, new Vector2(640, 360));
            Require(overlay.Entries.Count == edited!.Entries.Count, fault, "the edited radial does not open with its new entry");
            overlay.Close(); host.RemoveChild(overlay); overlay.QueueFree();
        }
        finally
        {
            palette.Close();
            host.RemoveChild(palette);
            palette.QueueFree();
        }
    }

    // A15 (ADR-D03.47), on the mounted overlay. The Grip frame radial's twelve entries stand in four stacks of three,
    // no two in one place, each with its path's two digits. The first key marks its sector and chooses nothing; the
    // second chooses the entry, which carries the path. The present frame's entry reads that it is already set. A
    // plain menu still takes one digit.
    private static void GripFrameRadialTakesTwoKeys(Node host, ChromeFrame frame, string fault)
    {
        string root = OS.GetCmdlineUserArgs()[0];
        string design = System.IO.Path.Combine(root, "tools/looklab/data/design");
        var registry = CommandRegistry.FromTable(System.IO.File.ReadAllText(System.IO.Path.Combine(root, "docs/progress/1.0/command-table.json")));
        foreach (string rows in new[] { "command-rows-d02.json", "command-rows-draft.json", "command-rows-d03.json" })
            registry.AddRows(System.IO.File.ReadAllText(System.IO.Path.Combine(design, rows)));
        // A cap's 12 frames: the even orders of its four corners.
        int[] corners = { 7, 9, 11, 13 };
        var orders = new List<GripOrder>();
        for (int a = 0; a < 4; a++) for (int b = 0; b < 4; b++) for (int c = 0; c < 4; c++) for (int d = 0; d < 4; d++)
        {
            int[] order = { a, b, c, d };
            if (order.Distinct().Count() != 4) continue;
            int inversions = 0;
            for (int i = 0; i < 4; i++) for (int j = i + 1; j < 4; j++) if (order[i] > order[j]) inversions++;
            if (inversions % 2 != 0) continue;
            orders.Add(new GripOrder(orders.Count, order.Select((corner, i) => new GripMark(i + 1, (i + 1).ToString(), corners[corner], new double[4])).ToArray(), Array.Empty<GripKey>()));
        }
        var grip = new GripFrame();
        grip.Set(150, orders[0].Frame, orders);
        Require(grip.Ready && grip.Radial() is { InSectors: true, Sectors.Count: 4, Entries.Count: 12 }, fault, "the Grip frame radial is not four sectors of three");

        if (frame.OpenOverlay is { } standing) standing.Close();
        var overlay = new RadialOverlay(registry, (command, argument) => command == GripFrame.PathRow ? grip.PathReason(argument) : null, () => frame.Tokens);
        var chosen = new List<RadialEntry>();
        overlay.Chosen += chosen.Add;
        host.AddChild(overlay);
        try
        {
            overlay.Open(grip.Radial()!, new Vector2(640, 360));
            Require(overlay.IsOpen && overlay.Entries.Count == 12 && overlay.First == 0, fault, "the Grip frame radial did not open with its twelve entries");
            for (int i = 0; i < 12; i++)
            {
                Require(overlay.Entries[i].GetNodeOrNull<Label>("RadialDigits")?.Text == RadialHold.Digits(i, new[] { 3, 3, 3, 3 }), fault, $"entry {i + 1} does not show its path's two digits");
                for (int j = i + 1; j < 12; j++)
                    Require(!new Rect2(overlay.Entries[i].Position, overlay.Entries[i].Size).Intersects(new Rect2(overlay.Entries[j].Position, overlay.Entries[j].Size)), fault,
                        $"entries {i + 1} and {j + 1} share a place: {overlay.Entries[i].Position} {overlay.Entries[i].Size} and {overlay.Entries[j].Position} {overlay.Entries[j].Size}");
            }
            Require(overlay.Entries[0].TooltipText == RowGate.Prefix + GripFrame.AlreadySet, fault, "the present frame's entry does not say it is already set: " + overlay.Entries[0].TooltipText);
            Require(overlay.Entries.Skip(1).All(entry => !entry.TooltipText.StartsWith(RowGate.Prefix, StringComparison.Ordinal)), fault, "another frame's entry reads unavailable");
            Require(overlay.Key("3") && overlay.IsOpen && overlay.First == 3 && chosen.Count == 0, fault, "the path's first key did not mark its sector alone");
            Require(!overlay.Key("4") && overlay.IsOpen && overlay.First == 3 && chosen.Count == 0, fault, "a second key past the sector's three entries was taken");
            Require(overlay.Key("2") && !overlay.IsOpen && chosen.Count == 1 && chosen[0].Command == GripFrame.PathRow && chosen[0].Argument == "3 2", fault,
                "the path 3 2 did not choose its entry");
            overlay.Open(grip.Radial()!, new Vector2(640, 360));
            Require(overlay.First == 0 && !overlay.Key("5") && overlay.IsOpen && chosen.Count == 1, fault, "a reopened menu kept a first key, or took a fifth sector");
            overlay.Close();
            overlay.Open(new RadialMenu("radial.plain", "Plain", new[] { new RadialEntry(GripFrame.PathRow, "1 2", "One"), new RadialEntry(GripFrame.PathRow, "1 3", "Two") }), new Vector2(640, 360));
            Require(overlay.Key("2") && !overlay.IsOpen && chosen.Count == 2 && chosen[1].Argument == "1 3", fault, "a plain menu no longer takes one digit");
            // A16 (ADR-D03.48): the twist radial's eleven entries, in four pairs and the three half-turns; none shares
            // a place, a pair takes two keys from 1 to 2, and the half-turns are sector 5.
            RadialMenu twists = grip.TwistRadial()!;
            overlay.Open(twists, new Vector2(640, 360));
            Require(overlay.Entries.Count == 11, fault, "the twist radial did not open with its eleven entries");
            for (int i = 0; i < 11; i++)
            {
                Require(overlay.Entries[i].GetNodeOrNull<Label>("RadialDigits")?.Text == RadialHold.Digits(i, GripFrame.TwistSectors), fault, $"twist {i + 1} does not show its path's two digits");
                for (int j = i + 1; j < 11; j++)
                    Require(!new Rect2(overlay.Entries[i].Position, overlay.Entries[i].Size).Intersects(new Rect2(overlay.Entries[j].Position, overlay.Entries[j].Size)), fault,
                        $"twists {i + 1} and {j + 1} share a place: {overlay.Entries[i].Position} {overlay.Entries[i].Size} and {overlay.Entries[j].Position} {overlay.Entries[j].Size}");
            }
            Require(overlay.Key("2") && overlay.First == 2 && !overlay.Key("3") && overlay.IsOpen, fault, "a pair took a third entry");
            Require(overlay.Key("2") && !overlay.IsOpen && chosen.Count == 3 && chosen[2].Command == GripFrame.AppendRow && chosen[2].Argument == grip.TwistText(grip.Twists()[3]), fault,
                "the path 2 2 did not choose the second pair's inverse");
            overlay.Open(twists, new Vector2(640, 360));
            Require(overlay.Key("5") && overlay.Key("3") && chosen.Count == 4 && chosen[3].Argument == grip.TwistText(grip.Twists()[10]), fault, "the path 5 3 did not choose the third half-turn");
        }
        finally
        {
            overlay.Close();
            host.RemoveChild(overlay);
            overlay.QueueFree();
        }
    }

    // A14 beside ADR-D02.42, on the mounted frame's own key path (ChromeFrame.Press and its unhandled-key handler).
    // With no seat held, a plain C or X over a view runs only the view's row. While a seat is held, a plain seat key
    // runs no row, and Shift+X, which is no seat key, still runs its row. With the palette or the shortcut sheet open
    // the view keys run nothing. A typed x goes into an editing text field, and a focused field that is not editing
    // lets no row run either.
    private static void SeatAndTextKeysOnTheFramesKeyPath(Node host, ChromeFrame frame, string fault)
    {
        string root = OS.GetCmdlineUserArgs()[0];
        string design = System.IO.Path.Combine(root, "tools/looklab/data/design");
        var registry = CommandRegistry.FromTable(System.IO.File.ReadAllText(System.IO.Path.Combine(root, "docs/progress/1.0/command-table.json")));
        foreach (string rows in new[] { "command-rows-d02.json", "command-rows-draft.json", "command-rows-d03.json" })
            registry.AddRows(System.IO.File.ReadAllText(System.IO.Path.Combine(design, rows)));
        string defaultsText = System.IO.File.ReadAllText(System.IO.Path.Combine(design, "keymap.json"));
        Keymap overlaid = Keymap.Parse(System.IO.File.ReadAllText(System.IO.Path.Combine(design, "keymap-d03.json")), registry, Keymap.Parse(defaultsText, registry));
        SeatKeys? seats = SeatKeys.Read(defaultsText);
        Require(seats != null, fault, "the default keymap has no seat keys");

        Keymap? keptKeys = frame.Keys;
        Func<IEnumerable<string>>? keptContexts = frame.Contexts;
        Func<string, bool>? keptHeldBack = frame.KeyHeldBack;
        bool keptTextRule = frame.TextFocusKeepsKeys;
        var ran = new List<string>();
        void Saw(Binding binding) => ran.Add(binding.Command);
        bool seatHeld = false;
        Viewport port = frame.GetViewport();
        void TypeX()
        {
            foreach (bool down in new[] { true, false })
                port.PushInput(new InputEventKey { Keycode = Godot.Key.X, Pressed = down, Unicode = down ? 'x' : 0 });
        }
        frame.KeyCommand += Saw;
        try
        {
            if (frame.OpenOverlay is { } standing) standing.Close();
            frame.Keys = overlaid;
            frame.Contexts = () => new[] { "global-view" };
            frame.KeyHeldBack = pressed => KeyMapModel.SeatTakes(seats, seatHeld, pressed);
            frame.TextFocusKeepsKeys = true;

            // No seat held: a plain C or X over a view runs only the view's row.
            Require(frame.Press("X") && ran.Count == 1 && ran[0] == BlockKeys.ProtectRow, fault, "X over a view did not run its one row: " + string.Join(", ", ran));
            ran.Clear();
            Require(frame.Press("C") && ran.Count == 1 && ran[0] == BlockKeys.AddRow, fault, "C over a view did not run its one row: " + string.Join(", ", ran));
            ran.Clear();

            // A seat is held: its plain keys run no row; Shift+X is no seat key and still runs its row.
            seatHeld = true;
            Require(!frame.Press("X") && !frame.Press("C") && ran.Count == 0, fault, "a held seat's key also ran a view row: " + string.Join(", ", ran));
            Require(frame.Press("Shift+X") && ran.Count == 1 && ran[0] == BlockKeys.ReleaseRow, fault, "Shift+X did not run its row while a seat is held");
            seatHeld = false; ran.Clear();

            // The palette, then the shortcut sheet: the view keys run nothing while either is open.
            Require(frame.Press("Space") && frame.OpenOverlay != null, fault, "Space did not open the palette");
            ran.Clear();
            frame.Press("X"); frame.Press("C"); frame.Press("Shift+E");
            Require(ran.Count == 0, fault, "a view key ran a row over the palette: " + string.Join(", ", ran));
            Require(frame.Press("Escape") && frame.OpenOverlay == null, fault, "Esc did not close the palette");
            Require(frame.Press("Shift+Slash") && frame.OpenOverlay != null, fault, "Shift+/ did not open the shortcut sheet");
            ran.Clear();
            frame.Press("X"); frame.Press("C"); frame.Press("Shift+E");
            Require(ran.Count == 0, fault, "a view key ran a row over the shortcut sheet: " + string.Join(", ", ran));
            Require(frame.Press("Escape") && frame.OpenOverlay == null, fault, "Esc did not close the shortcut sheet");
            ran.Clear();

            // A real key event with nothing focused reaches the frame and runs the row.
            port.GuiReleaseFocus();
            TypeX();
            Require(ran.Count == 1 && ran[0] == BlockKeys.ProtectRow, fault, "a typed x over a view did not run its row: " + string.Join(", ", ran));
            ran.Clear();
            // A text field: focused and not editing, then editing. No row runs, and the editing field takes the x.
            var field = new LineEdit();
            host.AddChild(field);
            field.GrabFocus();
            // Leave edit mode where this engine has the call, so the field holds the focus without editing.
            if (field.HasMethod("unedit")) field.Call("unedit");
            TypeX();
            Require(ran.Count == 0, fault, "a typed x ran a row while a text field held the focus: " + string.Join(", ", ran));
            field.Edit();
            field.Text = "";
            TypeX();
            Require(ran.Count == 0 && field.Text == "x", fault, "an editing text field did not take the typed x: " + field.Text + " " + string.Join(", ", ran));
            field.ReleaseFocus();
            host.RemoveChild(field);
            field.QueueFree();
        }
        finally
        {
            frame.KeyCommand -= Saw;
            frame.Keys = keptKeys;
            frame.Contexts = keptContexts;
            frame.KeyHeldBack = keptHeldBack;
            frame.TextFocusKeepsKeys = keptTextRule;
        }
    }

    // Fix 5: in the palette, the hint's phrase "jumble.cap.name C92" without ">" shows typed mode's one row before Enter,
    // and Enter runs that row, the same as "> jumble.cap.name C92"; a search is unchanged.
    private static void PaletteRunsTheHintAsWritten(Node host, ChromeFrame frame, string fault)
    {
        string root = OS.GetCmdlineUserArgs()[0];
        var registry = CommandRegistry.FromTable(System.IO.File.ReadAllText(System.IO.Path.Combine(root, "docs/progress/1.0/command-table.json")));
        registry.AddRows(System.IO.File.ReadAllText(System.IO.Path.Combine(root, "tools/looklab/data/design/command-rows-d02.json")));
        var keymap = Keymap.Parse(System.IO.File.ReadAllText(System.IO.Path.Combine(root, "tools/looklab/data/design/keymap.json")), registry);
        var model = new PaletteModel(registry, keymap, (command, argument) => null);
        var palette = new CommandPalette(model, () => frame.Tokens);
        var ran = new List<PaletteRow>();
        palette.Run += ran.Add;
        host.AddChild(palette);
        palette.Open(); palette.Type("> jumble.cap.name C92");
        PaletteRow[] typed = palette.Rows.ToArray();
        palette.Open(); palette.Type("jumble.cap.name C92");
        Require(palette.Rows.Count == 1 && typed.Length == 1 && palette.Rows[0] == typed[0] && palette.Rows[0].Argument == "C92", fault,
            "the hint's phrase does not list typed mode's row before Enter");
        Require(palette.Accept() && ran.Count == 1 && ran[0] == typed[0] && !palette.IsOpen, fault, "Enter on the hint's phrase did not run its row");
        palette.Open(); palette.Type("cap C92");
        Require(palette.Rows.SequenceEqual(model.Rows("cap C92")), fault, "a filter with another first word is no longer a search");
        palette.Close(); palette.QueueFree();
    }

    // A6 (D03-P-41): a History past LongLists.From entries builds the entries in view, with spacers for the rest. Before
    // its first layout the dock has no height, and it still builds a full window (LongLists.Unlaid rows), not a handful;
    // the rollback cursor line shows with its entry when that entry is in the window.
    private static void LongHistoryBuildsTheRowsInView(Node host, ChromeFrame frame, string fault)
    {
        var moves = new MoveHistory();
        int total = LongLists.From * 2;
        for (int i = 0; i < total; i++) moves.Commit("hand", $"twist(cell {i % 120}, axis 0, +1)", "10:00", "commit twist", new[] { "t" });
        var dock = new HistoryPanel(moves, new LayoutHistory(), () => frame.Tokens);
        host.AddChild(dock); dock.Refresh();
        int Entries() => dock.List.GetChildren().Count(row => row.HasMeta("entry"));
        bool Cursor() => dock.List.FindChild("RollbackCursor", false, false) != null;
        int entries = Entries();
        Require(entries >= LongLists.Unlaid && entries < LongLists.Unlaid + 10 && dock.List.FindChild("HistoryBelow", false, false) != null, fault,
            $"a long history built {entries} entry rows before its first layout");
        // The cursor near the top is in the window; rolled back far, its entry is out of view and so is its line.
        moves.RollTo(total - 3);
        Require(Cursor(), fault, "the rollback cursor line is missing with its entry in view");
        moves.RollTo(total / 2);
        Require(!Cursor() && Entries() >= LongLists.Unlaid, fault, "the rollback cursor line shows without its entry, or the window shrank");
        dock.QueueFree();
    }

    // A2 (D03-P-28): the sample dock's Undo and Redo, through the sample mount's run (SampleMount.SampleDockRun), move the
    // sample cursor and raise nothing to the host; a row the host does not keep still goes to the host. A standalone
    // sample session with a recording host stands in for the product shell's.
    private static void SampleDockUndoActsOnTheSampleHistory(Node host, ChromeFrame frame, string fault)
    {
        var hosted = new List<string>();
        LabDemo? demo = null;
        demo = new LabDemo(frame, frame.Keys!, SampleMount.SampleDockRun(() => demo!, (command, argument) => hosted.Add(command)));
        host.AddChild(demo.History); demo.History.Refresh();
        int cursor = demo.Moves.Cursor;
        Button Tool(string tip) => Buttons(demo.History).Single(b => b.TooltipText == tip);
        Tool("Undo the last entry (Ctrl+Z)").EmitSignal(BaseButton.SignalName.Pressed);
        Require(demo.Moves.Cursor == cursor - 1 && hosted.Count == 0, fault, "the sample dock's Undo did not move the sample cursor alone: " + string.Join(", ", hosted));
        Tool("Redo (Ctrl+Y)").EmitSignal(BaseButton.SignalName.Pressed);
        Require(demo.Moves.Cursor == cursor && hosted.Count == 0, fault, "the sample dock's Redo reached the host or left the cursor");
        Tool("Step back one move inside the last entry").EmitSignal(BaseButton.SignalName.Pressed);
        Require(hosted.SequenceEqual(new[] { "session.undo.partial" }), fault, "a row the dock does not own did not go to the host");
        demo.History.QueueFree(); demo.Bar.Free(); demo.PreviewView.Free();
    }

    // One ready sample preview on a standalone PreviewModel that no session reads; it passes no chain (track B's C1 lists this
    // file's one preview call).
    // The command rows and the default keys under ADR-D03's overlay, as the shell reads them with D02 on.
    private static (Keymap Keys, CommandRegistry Registry) OverlaidKeys()
    {
        string root = OS.GetCmdlineUserArgs()[0];
        string design = System.IO.Path.Combine(root, "tools/looklab/data/design");
        var registry = CommandRegistry.FromTable(System.IO.File.ReadAllText(System.IO.Path.Combine(root, "docs/progress/1.0/command-table.json")));
        foreach (string rows in new[] { "command-rows-d02.json", "command-rows-draft.json", "command-rows-d03.json" })
            registry.AddRows(System.IO.File.ReadAllText(System.IO.Path.Combine(design, rows)));
        Keymap defaults = Keymap.Parse(System.IO.File.ReadAllText(System.IO.Path.Combine(design, "keymap.json")), registry);
        return (Keymap.Parse(System.IO.File.ReadAllText(System.IO.Path.Combine(design, "keymap-d03.json")), registry, defaults), registry);
    }

    // A14 (ADR-D03.30; the read of block 3): X on a hovered rail cell, on the frame's own key path and the solving
    // surface's own key row (LabSolve.KeyRow, which the shell's key path asks through its sample mount). The pointer
    // moves onto a cell of the rail; the key resolves because the view that was chosen keeps the keyboard, and the
    // pointer takes no choice (the owner's Q2.2). The first X locks that
    // orbit whole and the second unlocks it, and no position lock changes; off the rail X is the position's row again.
    // The check stands in for a host that binds the keys, as the shell does: Look Lab's own host binds none of them.
    private static void XOnARailCellIsTheOrbitsLock(Node host, ChromeFrame frame, string fault)
    {
        (Keymap overlaid, CommandRegistry registry) = OverlaidKeys();
        LabSolve solve = LabFrame.SolveOf(frame);
        SolvingState state = solve.Demo.State;
        Keymap? keptKeys = frame.Keys;
        Func<IEnumerable<string>>? keptContexts = frame.Contexts;
        var ran = new List<string>();
        void Run(Binding binding)
        {
            Binding row = solve.KeyRow(binding);
            ran.Add(row.Argument == null ? row.Command : row.Command + " " + row.Argument);
            // The orbit's rows run; the position's row is only seen, so the sample's position locks stay as they are.
            if (row.Command is BlockKeys.OrbitSetRow or BlockKeys.OrbitUnlockRow) solve.BlockKey(row.Command, row.Argument, registry.Commands[row.Command].Label);
        }
        var cells = solve.Rail.FindChild("RailCells", true, false) as RailCells;
        frame.KeyCommand += Run;
        try
        {
            if (frame.OpenOverlay is { } standing) standing.Close();
            Require(cells != null, fault, "the rail has no cells control");
            frame.Keys = overlaid;
            frame.Contexts = () => Array.Empty<string>();

            IReadOnlyList<RailCell> all = solve.Rail.Cells();
            int place = Enumerable.Range(0, all.Count).First(i => !state.Residuals[all[i].Orbit].Protection.HasFlag(ProtectionKinds.Orbit));
            int orbit = all[place].Orbit;
            string name = OrbitAtlas.Name(orbit);
            ProtectionKinds before = state.Residuals[orbit].Protection;
            int held = solve.Locks.Held(state, state.Orbit).Count;
            // The middle of the cell, by the control's own rule: a cell is a 35th of the width, and at least one unit
            // wide where the rail is not laid out (this lane shows another workspace).
            float step = Math.Max(1, cells!.Size.X / OrbitAtlas.Count);
            cells._GuiInput(new InputEventMouseMotion { Position = new Vector2((place + .5f) * step, cells.Size.Y / 2) });
            Require(solve.Rail.Hovered == orbit, fault, $"the pointer on {name}'s cell did not hover it: {solve.Rail.Hovered}");
            Require(frame.KeyContexts().Any(context => context is "global-view" or "local-view"), fault, "on a rail cell the key contexts name no view: " + string.Join(" ", frame.KeyContexts()));

            Require(frame.Press("X") && ran.SequenceEqual(new[] { BlockKeys.OrbitSetRow + " " + name }), fault, "X on a rail cell did not run the orbit's lock: " + string.Join(", ", ran));
            Require(state.Residuals[orbit].Protection == (before | ProtectionKinds.Orbit) && (frame.Message ?? "").StartsWith("Locked " + name, StringComparison.Ordinal), fault,
                $"X on a rail cell did not lock {name}: {state.Residuals[orbit].Protection}, \"{frame.Message}\"");
            ran.Clear();
            Require(frame.Press("X") && ran.SequenceEqual(new[] { BlockKeys.OrbitUnlockRow + " " + name }), fault, "the second X did not run the orbit's unlock: " + string.Join(", ", ran));
            Require(state.Residuals[orbit].Protection == before && (frame.Message ?? "").StartsWith("Unlocked " + name, StringComparison.Ordinal), fault,
                $"the second X did not unlock {name}: {state.Residuals[orbit].Protection}, \"{frame.Message}\"");
            Require(solve.Locks.Held(state, state.Orbit).Count == held, fault, "X on a rail cell changed a position lock");
            ran.Clear();

            // Off the rail the key keeps its own row: over a view it is the position's, and the orbit stays as it is.
            cells.EmitSignal(Control.SignalName.MouseExited);
            Require(solve.Rail.Hovered == null, fault, "the pointer left the rail and a cell stays hovered");
            frame.Contexts = () => new[] { "global-view" };
            Require(frame.Press("X") && ran.SequenceEqual(new[] { BlockKeys.ProtectRow }) && state.Residuals[orbit].Protection == before, fault,
                "off the rail X did not run the position's row alone: " + string.Join(", ", ran));
        }
        finally
        {
            frame.KeyCommand -= Run;
            frame.Keys = keptKeys; frame.Contexts = keptContexts;
            if (cells != null && cells.Hover != null) cells.EmitSignal(Control.SignalName.MouseExited);
        }
    }

    // D03-P-24 (ADR-D03.32; the read of block 3): the commit keys on the frame's own key path. A pending preview takes
    // Ctrl+Enter ahead of a focused control that is no text field (ChromeFrame.PreviewKey, which the shell's preview
    // keys ask), the key runs operation.execute once, and the sample session commits its preview as one History entry.
    // In the editor's context Ctrl+Enter is the editor's preview and Ctrl+Shift+Enter commits. A text field, an open
    // overlay and a key capture keep the key, and a key that runs no preview row is not taken. A standalone sample
    // session stands in for the product shell's, so the session the other tracks check is untouched.
    private static void CommitKeysOnTheFramesKeyPath(Node host, ChromeFrame frame, string fault)
    {
        (Keymap overlaid, _) = OverlaidKeys();
        Keymap? keptKeys = frame.Keys;
        Func<IEnumerable<string>>? keptContexts = frame.Contexts;
        LabDemo lab = LabFrame.DemoOf(frame);
        int labRevision = lab.Moves.Revision;
        Require(lab.Preview.Pending == null, fault, "the lab's own session holds a preview before the commit keys are pressed");
        LabDemo? session = null;
        LabDemo own = session = new LabDemo(frame, overlaid, (command, argument) => session!.Execute(command, argument)) { Clock = () => 100 };
        var ran = new List<string>();
        void Run(Binding binding)
        {
            ran.Add(binding.Command);
            if (KeyRules.Commits(binding.Command)) own.Execute(binding.Command, binding.Argument);
        }
        var button = new Button { Text = "A focused row", FocusMode = Control.FocusModeEnum.All };
        var field = new LineEdit();
        host.AddChild(button); host.AddChild(field);
        frame.KeyCommand += Run;
        try
        {
            if (frame.OpenOverlay is { } standing) standing.Close();
            frame.Keys = overlaid;
            frame.Contexts = () => new[] { "global-view" };
            int entries = own.Moves.Entries.Count;
            ShowSample(own.Preview);

            // Which keys the preview takes, with a control that is no text field holding the focus.
            button.GrabFocus();
            Require(frame.PreviewKey("Ctrl+Enter", KeyRules.Commits)?.Command == KeyRules.Commit, fault, "a pending preview does not take Ctrl+Enter ahead of a focused control");
            Require(frame.PreviewKey("Ctrl+Shift+Enter", KeyRules.Commits) == null, fault, "Ctrl+Shift+Enter is a commit key outside the editor");
            Require(frame.PreviewKey("Ctrl+Z", KeyRules.Commits) == null, fault, "the preview takes a key that runs none of its rows");
            // A text field, an open overlay and a key capture keep the key.
            field.GrabFocus();
            Require(frame.PreviewKey("Ctrl+Enter", KeyRules.Commits) == null, fault, "a focused text field does not keep Ctrl+Enter");
            button.GrabFocus();
            Require(frame.Press("Space") && frame.OpenOverlay != null, fault, "Space did not open the palette");
            Require(frame.PreviewKey("Ctrl+Enter", KeyRules.Commits) == null, fault, "an open overlay does not keep Ctrl+Enter");
            Require(frame.Press("Escape") && frame.OpenOverlay == null, fault, "Esc did not close the palette");
            frame.KeyCapture = _ => { };
            Require(frame.PreviewKey("Ctrl+Enter", KeyRules.Commits) == null, fault, "a key capture does not keep Ctrl+Enter");
            frame.KeyCapture = null;
            button.GrabFocus();
            ran.Clear();

            // The press: one row, operation.execute, and the preview is one more History entry.
            Require(frame.Press("Ctrl+Enter") && ran.SequenceEqual(new[] { KeyRules.Commit }), fault, "Ctrl+Enter did not run operation.execute once: " + string.Join(", ", ran));
            Require(own.Preview.Pending == null && own.Moves.Entries.Count == entries + 1, fault,
                $"Ctrl+Enter did not commit the preview as one entry: {own.Moves.Entries.Count - entries} more, \"{frame.Message}\"");

            // In the editor: Ctrl+Enter previews again and is not the preview's key; Ctrl+Shift+Enter commits.
            frame.Contexts = () => new[] { "editor" };
            ShowSample(own.Preview);
            Require(frame.PreviewKey("Ctrl+Enter", KeyRules.Commits) == null, fault, "in the editor Ctrl+Enter is taken as a commit key");
            Require(frame.PreviewKey("Ctrl+Shift+Enter", KeyRules.Commits)?.Command == KeyRules.Commit, fault, "in the editor a pending preview does not take Ctrl+Shift+Enter");
            ran.Clear();
            Require(frame.Press("Ctrl+Shift+Enter") && ran.SequenceEqual(new[] { KeyRules.Commit }), fault, "Ctrl+Shift+Enter did not run operation.execute once: " + string.Join(", ", ran));
            Require(own.Preview.Pending == null && own.Moves.Entries.Count == entries + 2, fault,
                $"Ctrl+Shift+Enter did not commit the preview as one entry: {own.Moves.Entries.Count - entries} more, \"{frame.Message}\"");
            Require(lab.Moves.Revision == labRevision && lab.Preview.Pending == null, fault, "the commit keys changed the lab's own session");
        }
        finally
        {
            frame.KeyCommand -= Run;
            frame.Keys = keptKeys; frame.Contexts = keptContexts; frame.KeyCapture = null;
            if (frame.OpenOverlay is { } open) open.Close();
            host.RemoveChild(button); button.Free(); host.RemoveChild(field); field.Free();
            own.History.Free(); own.Bar.Free(); own.PreviewView.Free();
        }
    }

    // The checks' one sample preview (track C's check of the held flip stages it as well).
    internal static void ShowSample(PreviewModel model) =>
        model.Show(Origin.Solver, "preview my.corner_swap(cell 40)", "sample", new[] { "a", "b" }, PreviewStatus.Ready, null, new[] { new OrbitEffect("ring 1", 2, 20) }, "", 0);

    // A5 (D03-S-08, D03-P-21): the frame-mode bar shows the check-mode chip, unchecked with no result and off with its
    // reason after its words when the policy row is unavailable; a sample preview's numbers show as inline parameters.
    private static void BarCheckChipAndParameters(Node host, ChromeFrame frame, string fault)
    {
        const string why = "not in this build yet";
        var model = new PreviewModel();
        var bar = new CommitBar(model, () => frame.Tokens) { ShowCheck = true, Unavailable = (command, argument) => command == "protection.policy.set" ? why : null };
        host.AddChild(bar);
        ShowSample(model);
        bar.Refresh();
        Require(bar.CheckChip is { } chip && chip.Text == CheckChipWords.Text(CheckChipWords.None) && chip.Disabled
            && chip.TooltipText == CheckChipWords.Tip(CheckChipWords.None) + "\n" + RowGate.Prefix + why, fault, "the bar's check chip does not read unchecked with its reason");
        Require(bar.Parameters.Count >= 1 && bar.ParameterRow.GetChildren().OfType<SpinBox>().Any(), fault, "a sample preview's numbers show no inline parameter");
        bar.ShowCheck = false; bar.Refresh();
        Require(bar.CheckChip == null, fault, "a bar that shows no chip drew one");
        bar.QueueFree();
    }

    // A1 (D03-P-27, D03-P-29, D03-P-24): the History dock and the commit bar read each row's state before the press. An
    // unavailable row is off with its reason and a press of it raises nothing; an available row is raised once, and the
    // bar's Commit raises operation.execute (PV-7). The panels are standalone here, on their own histories, so the
    // sample session the other tracks check is untouched.
    private static void DockAndBarReadRows(Node host, ChromeFrame frame, string fault)
    {
        const string why = "not in this build yet";
        var moves = new MoveHistory();
        moves.Commit("hand", "twist(cell 5, axis 0, +1)", "10:02", "commit twist(cell 5, axis 0, +1)", new[] { "twist(cell 5, axis 0, +1)" });
        var dock = new HistoryPanel(moves, new LayoutHistory(), () => frame.Tokens)
        {
            Unavailable = (command, argument) => command is "session.undo" or "history.entry.toggle" ? why : null,
        };
        var raised = new List<string>();
        dock.Command += (command, argument) => raised.Add(command);
        host.AddChild(dock); dock.Refresh();
        Button[] off = Buttons(dock).Where(b => b.Disabled && b.TooltipText == RowGate.Prefix + why).ToArray();
        Require(off.Length == 2, fault, $"the dock shows {off.Length} unavailable rows, not the undo and the fold");
        foreach (Button button in off) button.EmitSignal(BaseButton.SignalName.Pressed);
        Require(raised.Count == 0, fault, "a press of an unavailable row raised it: " + string.Join(", ", raised));
        Button redo = Buttons(dock).Single(b => b.TooltipText == "Redo (Ctrl+Y)");
        Require(!redo.Disabled, fault, "an available row is off");
        redo.EmitSignal(BaseButton.SignalName.Pressed);
        Require(raised.SequenceEqual(new[] { "session.redo" }), fault, "an available row was not raised once");
        dock.QueueFree();

        var model = new PreviewModel();
        var bar = new CommitBar(model, () => frame.Tokens) { Unavailable = (command, argument) => command == "macro.save" ? why : null };
        var asked = new List<string>();
        bar.Command += (command, argument) => asked.Add(command);
        host.AddChild(bar);
        ShowSample(model);
        bar.Refresh();
        Button promote = Buttons(bar).Single(b => b.TooltipText.StartsWith(RowGate.Prefix, StringComparison.Ordinal));
        Require(promote.Disabled && promote.TooltipText == RowGate.Prefix + why, fault, "Promote does not read unavailable before the press");
        promote.EmitSignal(BaseButton.SignalName.Pressed);
        Require(asked.Count == 0, fault, "Promote raised macro.save while it is unavailable");
        Require(!bar.Commit.Disabled, fault, "the bar's Commit is off for a ready preview");
        bar.Commit.EmitSignal(BaseButton.SignalName.Pressed);
        Require(asked.SequenceEqual(new[] { "operation.execute" }), fault, "the bar's Commit did not raise operation.execute: " + string.Join(", ", asked));
        bar.QueueFree();
    }

    private static IEnumerable<Button> Buttons(Node node)
    {
        foreach (Node child in node.GetChildren())
        {
            if (child is Button button) yield return button;
            foreach (Button inner in Buttons(child)) yield return inner;
        }
    }

    private static void Require(bool condition, string fault, string message)
    {
        if (!condition) throw new Exception((fault.Length > 0 ? fault : "d03-a") + ": " + message);
    }
}
