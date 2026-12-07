using System;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// ADR-D03, track D (dumps, documents and editor inputs): its headless UI checks, which the d03-ui mode calls once on the mounted frame
// (Entry.cs, D03UiChecks; build step A0). A failed check throws with the fault's name, as LiveChecks does.
internal static class D03UiD
{
    private const int Many = 200;

    public static void Run(Node host, ChromeFrame frame, string fault)
    {
        ScreenReadsOnlyWhatIsShown(host, fault);
        TabTakesASymbolInAField(fault);
        TheCaretDrivesTheStateAndARevealDoesNot(host, frame, fault);
        TheImportIsAskedOnABarAcrossTheLogsPane(host, fault);
    }

    // D10 (ADR-D03.40): the import's confirm gate, the bar a log's pane holds as its first row. The bar is hidden until
    // the host asks; asked, it is a row of the pane and no overlay: the question, then Confirm and Cancel, in the form
    // of the branch switch's gate, with nothing dimmed. Each button gives its word to the host and hides nothing by
    // itself: the host closes the question.
    private static void TheImportIsAskedOnABarAcrossTheLogsPane(Node host, string fault)
    {
        var pane = new VBoxContainer { Size = new Vector2(480, 240) };
        var bar = new ImportGateBar();
        pane.AddChild(bar);
        pane.AddChild(new TextEdit { Text = "a log", SizeFlagsVertical = Control.SizeFlags.ExpandFill });
        host.AddChild(pane);
        try
        {
            Require(bar.Name == ImportGateBar.BarName && !bar.Asked && !bar.Visible && !ScreenText.Of(pane).Any(line => line.Text == LogImport.Question), fault,
                "the import's bar shows before it is asked");
            bar.Asked = true;
            Require(bar.Asked && bar.Visible && bar.GetIndex() == 0, fault, "the asked import is not a bar at the top of the pane");
            Label ask = bar.GetChildren().OfType<Label>().Single();
            Button yes = bar.GetNode<Button>(ImportGateBar.ConfirmName), no = bar.GetNode<Button>(ImportGateBar.CancelName);
            Require(ask.Text == LogImport.Question && ask.ThemeTypeVariation == "AccentLabel" && ask.SizeFlagsHorizontal == Control.SizeFlags.ExpandFill, fault, "the bar's question is not the gate's");
            Require(yes.Text == "Confirm" && no.Text == "Cancel" && yes.GetIndex() < no.GetIndex() && yes.TooltipText == LogImport.ConfirmTip && no.TooltipText == LogImport.CancelTip, fault,
                "the bar's buttons are not Confirm, then Cancel");
            // Nothing is dimmed and nothing lies over the pane: the bar is the question and its two buttons, in the
            // pane's own column, and the log's text is shown under it as it was.
            TextEdit text = pane.GetChildren().OfType<TextEdit>().Single();
            Require(bar.GetChildCount() == 3 && bar.GetParent() == pane && text.Visible && text.GetIndex() > bar.GetIndex() && text.Modulate == bar.Modulate && bar.Modulate.A >= 1 && pane.Modulate.A >= 1, fault,
                "something lies over the log while its import is asked");
            Require(ScreenText.Of(pane).Any(line => line.Text == LogImport.Question), fault, "the bar's question is not read from the screen");
            var answers = new System.Collections.Generic.List<string>();
            bar.Answered += answers.Add;
            yes.EmitSignal(BaseButton.SignalName.Pressed); no.EmitSignal(BaseButton.SignalName.Pressed);
            Require(answers.SequenceEqual(new[] { LogImport.ConfirmWord, LogImport.CancelWord }) && bar.Asked, fault, "the bar's buttons do not give their words to the host");
            bar.Asked = false;
            Require(!bar.Asked && !bar.Visible, fault, "the host does not close the bar");
            GD.Print("LOOKLAB_D03_IMPORT_BAR asked=1 answers=" + answers.Count);
        }
        finally
        {
            host.RemoveChild(pane);
            pane.QueueFree();
        }
    }

    // D4 and D-F5: the caret's resting line reaches CaretRested and names the sample state after it; Pause holds it; a
    // pick's reveal moves the caret without starting the follow wait, so it switches no state.
    private static void TheCaretDrivesTheStateAndARevealDoesNot(Node host, ChromeFrame frame, string fault)
    {
        // A program of its own and states of its own: the wiring is under test, not the sample files.
        string source = string.Join("\n", new[]
        {
            "edition \"6cs-1\";", "# A program for the caret.", "", "export fn reach(ring: Nat) -> Nat effects [snapshot] {",
            "    return count(ring_cells(ring));", "}", "", "export fn again(ring: Nat) -> Nat effects [snapshot] {",
            "    return count(ring_cells(ring));", "}", "",
        });
        var program = new ScriptProgram("caretcheck", "caretcheck.6cs", source);
        CaretStates caret = CaretStates.Parse("{\"format\": \"magic600-caret-states/1\", \"program\": \"caretcheck.6cs\", \"states\": "
            + "[\"fresh\", \"fresh\", \"fresh\", \"mid\", \"mid\", \"mid\", \"mid\", \"endgame\", \"endgame\", \"endgame\", \"endgame\"]}");
        var editor = new SixCsEditor(() => frame.Tokens) { Size = new Vector2(400, 300) };
        host.AddChild(editor);
        try
        {
            editor.SetPrograms(new[] { program });
            editor.Show(program.Id);
            var rested = new System.Collections.Generic.List<int>();
            editor.CaretRested += (shown, line) => { if (shown.Id == program.Id) rested.Add(line); };
            // TextEdit raises caret_changed deferred; the check raises it as the next frame would.
            editor.Code.SetCaretLine(9);
            editor.Code.EmitSignal(TextEdit.SignalName.CaretChanged);
            Require(editor.Following, fault, "moving the caret did not start the follow wait");
            editor.FollowCaret();
            Require(rested.SequenceEqual(new[] { 10 }), fault, "the caret's line did not rest: " + string.Join(",", rested));
            Require(caret.StateAt(program.File, 10) == "endgame", fault, "the caret's line names no state");
            editor.SetPaused(true); editor.FollowCaret(); editor.SetPaused(false);
            Require(rested.Count == 1, fault, "Pause did not hold the caret");
            ScriptEntry entry = program.Entries[0];
            editor.Reveal(entry);
            editor.Code.EmitSignal(TextEdit.SignalName.CaretChanged);
            Require(editor.Code.GetCaretLine() == entry.Line - 1, fault, "the reveal did not show the entry's line");
            Require(!editor.Following, fault, "a pick's reveal started the follow wait, so it switches the sample state");
        }
        finally
        {
            host.RemoveChild(editor);
            editor.QueueFree();
        }
    }

    // D2 (D03-E-04): in a one-line field (the command bar, an = field) a complete backslash name becomes its symbol
    // when the next character is typed, with no key; Tab is left alone. The field stays out of the tree.
    private static void TabTakesASymbolInAField(string fault)
    {
        var field = new LineEdit();
        try
        {
            // A listener before the field's own: the last text it sees is the field's text after the symbol.
            string? seen = null;
            field.TextChanged += text => seen = text;
            SymbolKeys.Attach(field);
            field.Text = "a \\to "; field.CaretColumn = field.Text.Length;
            field.EmitSignal(LineEdit.SignalName.TextChanged, field.Text);
            Require(field.Text == "a → " && field.CaretColumn == 4, fault, $"a space after \\to left \"{field.Text}\" at {field.CaretColumn}");
            Require(seen == "a → ", fault, "the field's text_changed did not see the symbol");
            field.Text = "\\in"; field.CaretColumn = 3;
            field.EmitSignal(LineEdit.SignalName.TextChanged, field.Text);
            Require(field.Text == "\\in", fault, "an unfinished name became a symbol");
            var tab = new InputEventKey { Keycode = Godot.Key.Tab, Pressed = true };
            field.EmitSignal(Control.SignalName.GuiInput, tab);
            Require(field.Text == "\\in", fault, "Tab took a symbol in a field");
        }
        finally
        {
            field.Free();
        }
    }

    // D1 (D03-T-08): the screen's text reads an item list's, a tree's and the code editor's rows in view and a
    // button's tooltip, and none of the rows scrolled out of view. The probe stands apart from the frame and is freed.
    private static void ScreenReadsOnlyWhatIsShown(Node host, string fault)
    {
        var probe = new Control { Name = "D03DProbe", Size = new Vector2(480, 120) };
        host.AddChild(probe);
        try
        {
            var button = new Button { Text = "", TooltipText = "D1 tooltip words", Size = new Vector2(40, 30) };
            var same = new Button { Text = "D1 button", TooltipText = "D1 button" };
            var list = new ItemList { Size = new Vector2(120, 100), Position = new Vector2(0, 0) };
            for (int i = 0; i < Many; i++) list.AddItem("D1 item " + i);
            var tree = new Tree { Size = new Vector2(120, 100), Position = new Vector2(120, 0), HideRoot = true };
            TreeItem root = tree.CreateItem();
            for (int i = 0; i < Many; i++) tree.CreateItem(root).SetText(0, "D1 node " + i);
            var code = new CodeEdit { Size = new Vector2(200, 100), Position = new Vector2(240, 0) };
            code.Text = string.Join("\n", Enumerable.Range(0, Many).Select(i => "D1 line " + i));
            // D-F3: an empty field and an empty editor are read by their placeholders; a filled field by its text.
            var empty = new LineEdit { PlaceholderText = "D1 placeholder field" };
            var filled = new LineEdit { PlaceholderText = "D1 hidden placeholder", Text = "D1 typed" };
            var blank = new TextEdit { PlaceholderText = "D1 placeholder editor", Size = new Vector2(80, 40), Position = new Vector2(0, 100) };
            foreach (Control control in new Control[] { button, same, list, tree, code, empty, filled, blank }) probe.AddChild(control);
            // A hidden popup (a Window, no CanvasItem), as the document row's overflow list is when closed: its
            // contents are not on screen.
            var popup = new PopupPanel { Visible = false };
            popup.AddChild(new Button { Text = "D1 hidden popup" });
            probe.AddChild(popup);
            list.ForceUpdateListSize();
            var lines = ScreenText.Of(probe).Select(line => line.Text).ToList();
            Require(lines.Contains("D1 tooltip words"), fault, "a glyph button's tooltip is not read");
            Require(!lines.Contains("D1 hidden popup"), fault, "a hidden popup's contents are read");
            Require(lines.Contains("D1 placeholder field") && lines.Contains("D1 placeholder editor"), fault, "an empty field's placeholder is not read");
            Require(lines.Contains("D1 typed") && !lines.Contains("D1 hidden placeholder"), fault, "a filled field is read by its placeholder");
            Require(lines.Count(text => text == "D1 button") == 1, fault, "a tooltip that repeats its button's text is read twice");
            Require(lines.Contains("D1 item 0") && !lines.Contains("D1 item " + (Many - 1)), fault,
                "the item list's rows are not read as shown: " + string.Join(" | ", lines.Where(text => text.StartsWith("D1 item")).Take(3)));
            Require(lines.Contains("D1 node 0") && !lines.Contains("D1 node " + (Many - 1)), fault, "the tree's rows are not read as shown");
            string? editor = lines.FirstOrDefault(text => text.StartsWith("D1 line 0", StringComparison.Ordinal));
            Require(editor != null && !editor.Contains("D1 line " + (Many - 1)), fault, "the code editor's lines are not read as shown");
            Require(lines.Count(text => text.StartsWith("D1 item")) < Many && lines.Count(text => text.StartsWith("D1 node")) < Many,
                fault, "rows scrolled out of view are read");
            // Review minor 1: a scrolled tree. Its rows are clipped against its scroll (ScreenText subtracts GetScroll
            // from GetItemAreaRect): after scrolling to the last row, the first is out of view and the last is in it.
            // Headless, the scroll may not take before a frame is drawn; then the line below says so and the case is
            // left to the first window run.
            tree.ScrollToItem(root.GetChild(Many - 1));
            if (tree.GetScroll().Y > 0)
            {
                var scrolled = ScreenText.Of(probe).Select(line => line.Text).ToList();
                Require(!scrolled.Contains("D1 node 0") && scrolled.Contains("D1 node " + (Many - 1)), fault,
                    "a scrolled tree is mis-clipped: " + string.Join(" | ", scrolled.Where(text => text.StartsWith("D1 node")).Take(3)));
                GD.Print("D03 D: scrolled tree checked");
            }
            else GD.Print("D03 D: scrolled tree not laid out headless; left to the window run");
        }
        finally
        {
            host.RemoveChild(probe);
            probe.QueueFree();
        }
    }

    private static void Require(bool condition, string fault, string message)
    {
        if (!condition) throw new Exception((fault.Length > 0 ? fault : "d03-ui D") + ": " + message);
    }
}
