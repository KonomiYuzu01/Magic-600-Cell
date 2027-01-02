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
        TwoLogsCompareInABlockOfTheLogsPane(host, frame, fault);
        ACellRunsByItsKeyAndAnEditRunsNothing(host, frame, fault);
        ACheckedLogsViewScrubsItsHistory(host, frame, fault);
        InstrumentsLeadTheRailTheSetRowsAndTheKinds(host, frame, fault);
        ADocumentChangedOnDiskOffersBothVersions(host, frame, fault);
        AViewsDragCarriesItsReferenceToTheEditor(host, frame, fault);
    }

    // D18 (ADR-D01.58; D03-E-07): a drag that starts in a view's picture has no control as its source, so the frame
    // starts it (ScriptDrag.Carry). The window then has a drag in hand whose data is the sticker's typed reference,
    // with a small label of it at the pointer, and the editor takes it as it takes a rail orbit's: after the release
    // over its text, the text holds the reference once and the window has no drag in hand. The editor is the host's
    // last child, so its text is the topmost control at its place; a panel another check left over it goes out of
    // the way and comes back.
    private static void AViewsDragCarriesItsReferenceToTheEditor(Node host, ChromeFrame frame, string fault)
    {
        string reference = SixCsService.Reference(ViewDrag.Kind, "41");
        var program = new ScriptProgram("dragcheck", "dragcheck.6cs", "edition \"6cs-1\";\n# A program for the drop.\n");
        var editor = new SixCsEditor(() => frame.Tokens) { Size = new Vector2(400, 300) };
        var covers = new System.Collections.Generic.List<CanvasItem>();
        Viewport window = frame.GetViewport();
        host.AddChild(editor);
        try
        {
            editor.SetPrograms(new[] { program });
            editor.Show(program.Id);
            Require(editor.Code.Editable && !editor.Code.Text.Contains(reference, StringComparison.Ordinal), fault, "the fixture: the editor is not ready for the drop");
            // The editor's rows take their places now and not at the next frame, so its text has its own room.
            SortNow(editor);
            Require(editor.Code.Size.X > 40 && editor.Code.Size.Y > 40, fault, $"the fixture: the editor's text is {editor.Code.Size.X} by {editor.Code.Size.Y} px");
            Require(!window.GuiIsDragging(), fault, "the fixture: the window already has a drag in hand");
            Vector2 at = editor.Code.GetGlobalRect().GetCenter(); Control? under = null;
            for (int tries = 0; tries < 8; tries++)
            {
                window.PushInput(new InputEventMouseMotion { Position = at, GlobalPosition = at });
                under = window.GuiGetHoveredControl();
                if (under == null || ReferenceEquals(under, editor.Code) || editor.Code.IsAncestorOf(under)) break;
                Node top = under;
                while (top.GetParent() is { } parent && !parent.IsAncestorOf(editor)) top = parent;
                if (top is not CanvasItem cover || !cover.Visible || ReferenceEquals(top, editor) || top.IsAncestorOf(editor)) break;
                cover.Visible = false; covers.Add(cover);
            }
            Require(under != null && (ReferenceEquals(under, editor.Code) || editor.Code.IsAncestorOf(under)), fault,
                "the fixture: the editor's text does not take the pointer: under " + (under == null ? "nothing" : under.GetType().Name + " " + under.Name));
            ScriptDrag.Carry(frame, reference);
            Require(window.GuiIsDragging() && window.GuiGetDragData().VariantType == Variant.Type.String && window.GuiGetDragData().AsString() == reference, fault,
                "the frame's drag does not carry the reference");
            Require(host.GetTree().Root.FindChild(ScriptDrag.CarriedName, true, false) is Label carried && carried.Text == reference, fault,
                "no label of the reference follows the pointer");
            window.PushInput(new InputEventMouseMotion { Position = at, GlobalPosition = at, ButtonMask = MouseButtonMask.Left, Relative = new Vector2(4, 0) });
            window.PushInput(new InputEventMouseButton { ButtonIndex = MouseButton.Left, Pressed = false, Position = at, GlobalPosition = at });
            Require(!window.GuiIsDragging(), fault, "the release did not end the drag");
            int held = editor.Code.Text.Split(reference).Length - 1;
            Require(held == 1, fault, $"the editor's text holds the reference {held} times after the drop: \"{editor.Code.Text}\"");
            // TextEdit raises text_changed deferred; the check raises it as the next frame would.
            editor.Code.EmitSignal(TextEdit.SignalName.TextChanged);
            Require(editor.Open is { } open && open.Source.Contains(reference, StringComparison.Ordinal), fault, "the open program did not take the edit");
            GD.Print("LOOKLAB_D03_VIEW_DRAG carried=1 dropped=1 chars=" + reference.Length);
        }
        finally
        {
            if (window.GuiIsDragging()) window.GuiCancelDrag();
            foreach (CanvasItem cover in covers) if (GodotObject.IsInstanceValid(cover)) cover.Visible = true;
            host.RemoveChild(editor);
            editor.QueueFree();
            frame.Notification((int)Node.NotificationWMMouseExit);
        }
    }

    // D16 (ADR-D01.79, revision 6's R-3; D03-E-13): the choice a document's pane offers when its file changed on disk
    // since the exit, on the bar alone, in a pane laid out as a document's: the import's gate, the bar, the text. The
    // bar is a row of the pane and no overlay. It shows only for a document that holds both versions: a line that
    // says what happened and the version the pane shows, and under it the other version, Keep exit contents and Use
    // file on disk. The line wraps and the buttons flow, so the bar fits a narrow pane. A button gives its word to
    // the host and changes nothing by itself. The pane's text is the version the document names. After the choice
    // the bar is gone.
    private static void ADocumentChangedOnDiskOffersBothVersions(Node host, ChromeFrame frame, string fault)
    {
        const string Model = "d03-ui sample";
        SolvingDemo demo = LabFrame.SolveOf(frame).Demo;
        var scripts = new System.Collections.Generic.Dictionary<string, string> { ["census.6cs"] = "edition sample", ["sweep.6cs"] = "edition sample\n}" };
        MemoryDocumentStore store = SampleDocuments.Store(Model, demo.States, scripts);
        var compiler = new SampleDocumentCompiler(Model, demo.States);
        DocumentSet set = DocumentSet.Restore(SampleDocuments.ExitInventory(store, compiler, "sweep.6cs"), store, compiler);
        Document sweep = set.Documents.Single(d => d.Id == "sweep.6cs"), census = set.Documents.Single(d => d.Id == "census.6cs");
        var pane = new VBoxContainer { Size = new Vector2(640, 300) };
        var gate = new ImportGateBar();
        var bar = new DiskChoiceBar();
        var text = new TextEdit { Editable = false, SizeFlagsVertical = Control.SizeFlags.ExpandFill };
        pane.AddChild(gate); pane.AddChild(bar); pane.AddChild(text);
        host.AddChild(pane);
        // What the pane's host does when it shows a document.
        void Show(Document document) { bar.Offer(document); text.Text = document.Shown; }
        try
        {
            bool Reads(string words) => ScreenText.Of(pane).Any(line => line.Text == words);
            var words = new System.Collections.Generic.List<string>();
            bar.Chosen += words.Add;
            Require(bar.Name == DiskChoiceBar.BarName && !bar.Visible && !bar.Offered, fault, "the bar shows before a document is shown");
            // A document that holds one version: no bar.
            set.Activate(census.Id); Show(census);
            Require(!bar.Visible && !bar.Offered && !Reads(DiskChoice.KeepLabel) && text.Text == census.Text, fault, "the bar shows for a document whose file did not change");
            // The changed document: the bar, after the import's gate, in the pane's own column.
            set.Activate(sweep.Id); Show(sweep);
            var buttons = bar.GetNode<HFlowContainer>(DiskChoiceBar.ButtonsName);
            Button show = buttons.GetNode<Button>(DiskChoiceBar.ShowName), keep = buttons.GetNode<Button>(DiskChoiceBar.KeepName), file = buttons.GetNode<Button>(DiskChoiceBar.FileName);
            Label line = bar.GetNode<Label>(DiskChoiceBar.LineName);
            Require(bar.Visible && bar.Offered && bar.GetParent() == pane && bar.GetIndex() == gate.GetIndex() + 1 && !gate.Visible && text.GetIndex() > bar.GetIndex()
                && bar.Modulate.A >= 1 && text.Visible && text.Modulate == bar.Modulate, fault, "the choice is not a row of the pane after the import's gate");
            Require(line.Text == DiskChoice.Notice + " · " + DiskChoice.ShowsKept && bar.Line == line.Text && line.AutowrapMode == TextServer.AutowrapMode.WordSmart
                && line.GetIndex() < buttons.GetIndex() && Reads(line.Text), fault, "the bar does not say what happened and which version the pane shows");
            Require(show.Text == "Show file on disk" && keep.Text == DiskChoice.KeepLabel && file.Text == DiskChoice.FileLabel && show.GetIndex() < keep.GetIndex() && keep.GetIndex() < file.GetIndex()
                && show.TooltipText == DiskChoice.ShowTip && keep.TooltipText == DiskChoice.KeepTip && file.TooltipText == DiskChoice.FileTip && bar.GetChildCount() == 2
                && buttons.GetChildCount() == 3, fault, "the bar's buttons are not the other version, Keep exit contents and Use file on disk");
            // The bar asks for no more width than its widest button: the line wraps and the buttons flow.
            float widest = new[] { show, keep, file }.Max(button => button.GetCombinedMinimumSize().X);
            Require(bar.GetCombinedMinimumSize().X <= widest + 0.5f, fault, "the bar does not fit a narrow pane: it asks for " + bar.GetCombinedMinimumSize().X + " px against a button's " + widest);
            Require(text.Text == sweep.Text, fault, "the pane does not show the contents at exit");
            // A button gives its word and changes nothing by itself.
            show.EmitSignal(BaseButton.SignalName.Pressed); keep.EmitSignal(BaseButton.SignalName.Pressed); file.EmitSignal(BaseButton.SignalName.Pressed);
            Require(words.SequenceEqual(new[] { DiskChoice.ShowWord, DiskChoice.KeepWord, DiskChoice.FileWord }) && bar.Visible && sweep.DiskText != null && !sweep.ShowsDisk && text.Text == sweep.Text
                && line.Text == DiskChoice.Notice + " · " + DiskChoice.ShowsKept, fault, "a button of the bar does not give its word to the host, or it changes the document");
            // The host runs the row. show: the pane shows the file on disk; show again: the contents at exit.
            set.Execute(DiskChoice.Row, DiskChoice.ShowWord); Show(sweep);
            Require(text.Text == sweep.DiskText && text.Text != sweep.Text && line.Text == DiskChoice.Notice + " · " + DiskChoice.ShowsFile && show.Text == "Show exit contents" && Reads(line.Text), fault,
                "show does not show the file on disk in the pane");
            set.Execute(DiskChoice.Row, DiskChoice.ShowWord); Show(sweep);
            Require(text.Text == sweep.Text && show.Text == "Show file on disk" && line.Text == DiskChoice.Notice + " · " + DiskChoice.ShowsKept, fault, "a second show does not return to the contents at exit");
            // keep: the bar is gone, and the pane holds the contents at exit.
            string kept = sweep.Text;
            set.Execute(DiskChoice.Row, DiskChoice.KeepWord); Show(sweep);
            Require(!bar.Visible && !bar.Offered && text.Text == kept && sweep.Dirty && !Reads(DiskChoice.KeepLabel) && !Reads(line.Text), fault, "the bar stays after the choice");
            GD.Print("LOOKLAB_D03_DISK_CHOICE words=" + words.Count + " versions=2");
        }
        finally
        {
            host.RemoveChild(pane);
            pane.QueueFree();
        }
    }

    // D15 (ADR-D03.23; ADR-D01.77): the placed instruments. Until a host asks, the rail draws its own group glyph,
    // a set's row begins with its kind's icon and the focus-layer editor's kinds have no mark. Asked, each rail cell
    // draws its orbit's orientation glyph and the rail is no taller; each set's row begins with its set-kind glyph
    // and ends with the kind's word, and no other row changes; each kind of the focus-layer editor is led by its
    // set-kind glyph. The screen reads a mark by its words. Turned off, all three are as they were.
    private static void InstrumentsLeadTheRailTheSetRowsAndTheKinds(Node host, ChromeFrame frame, string fault)
    {
        LabSolve solve = LabFrame.SolveOf(frame);
        OrbitRail rail = solve.Rail; LibraryPanel library = solve.LibraryView;
        const string Sets = "Sets";
        bool folded = !solve.Library.IsOpen(Sets);
        var editor = new FocusLayerEditor(() => frame.Tokens);
        host.AddChild(editor);
        static System.Collections.Generic.List<InstrumentMark> Marks(Node root)
        {
            var found = new System.Collections.Generic.List<InstrumentMark>();
            void Walk(Node node) { if (node is InstrumentMark mark && !mark.IsQueuedForDeletion()) found.Add(mark); foreach (Node child in node.GetChildren()) Walk(child); }
            Walk(root); return found;
        }
        try
        {
            if (folded) solve.Library.Fold(Sets);
            frame.Flush();
            Control cells = (Control)rail.FindChild("RailCells", true, false);
            float height = cells.CustomMinimumSize.Y;
            string said = string.Join("\n", ScreenText.Of(rail).Select(line => line.Text));
            Require(!rail.Instruments && rail.Glyphs.All(role => role == null) && !library.SetKinds && Marks(library).Count == 0 && !editor.SetKinds && Marks(editor).Count == 0, fault,
                "an instrument is placed before a host asks for it");

            // The rail: each cell's own orientation glyph, in the cells' order; the rail's height and words are as they were.
            rail.Instruments = true; frame.Flush();
            var drawn = rail.Cells();
            Require(rail.Glyphs.Count == 35 && Enumerable.Range(0, 35).All(i => rail.Glyphs[i] != null && rail.Glyphs[i] == InstrumentRoles.Orientation(drawn[i].Group)), fault,
                "a rail cell does not draw its orbit's orientation glyph");
            Require(cells.CustomMinimumSize.Y == height && string.Join("\n", ScreenText.Of(rail).Select(line => line.Text)) == said, fault, "the instruments changed the rail's height or its words");

            // The Library: a set's row begins with its glyph and ends with its kind's word; every other row is as it was.
            library.SetKinds = true; frame.Flush();
            int sets = 0;
            foreach (Node row in library.List.GetChildren())
            {
                if (!row.HasMeta("library_record")) continue;
                LibraryRecord record = solve.Library.Records.First(r => r.Name == row.GetMeta("library_record").AsString());
                Node line = row.GetChild(0);
                string? role = InstrumentRoles.SetKind(record.Kind);
                if (role == null) { Require(Marks(row).Count == 0 && line.FindChild(LibraryPanel.SetKindWordName, true, false) == null, fault, record.Name + " is no set and carries a set-kind glyph"); continue; }
                sets++;
                Require(line.GetChild(0) is InstrumentMark mark && mark.Role == role && mark.Said == InstrumentRoles.Words(role, LibraryModel.Word(record.Kind)) && mark.TooltipText == (InstrumentRoles.Sign(role) != null ? LibraryModel.Word(record.Kind) : mark.Said) && Marks(row).Count == 1, fault,
                    record.Name + " does not begin with its set-kind glyph");
                Require(line.GetChild(line.GetChildCount() - 1) is Label word && word.Name == LibraryPanel.SetKindWordName && word.Text == LibraryModel.Word(record.Kind), fault,
                    record.Name + " does not end with its kind's word");
            }
            Require(sets == 3 && Marks(library).Select(mark => mark.Role).Distinct().Count() == 3, fault, "the Library's three sets do not show the three set-kind glyphs: " + sets);
            Require(ScreenText.Of(library).Any(line => line.Text == "Query set (sign)"), fault, "the screen does not read a set row's glyph");

            // The focus-layer editor: each kind's button is led by its glyph and keeps its word.
            editor.SetKinds = true; frame.Flush();
            Node kinds = editor.FindChild("FocusLayerKind", true, false);
            FilterKind[] all = Enum.GetValues<FilterKind>();
            Require(Marks(editor).Count == all.Length && kinds.GetChildCount() == all.Length * 2, fault, "the focus-layer editor does not mark each kind once");
            for (int i = 0; i < all.Length; i++)
            {
                Require(kinds.GetChild(2 * i) is InstrumentMark mark && mark.Role == InstrumentRoles.SetKind(all[i]) && mark.Name == FocusLayerEditor.KindMarkName(all[i])
                    && kinds.GetChild(2 * i + 1) is Button button && button.Name == "Kind" + all[i] && button.Text.Length > 0, fault, all[i] + " is not led by its set-kind glyph");
            }
            GD.Print("LOOKLAB_D03_INSTRUMENTS rail=" + rail.Glyphs.Count(role => role != null) + " sets=" + sets + " kinds=" + Marks(editor).Count);

            // Off again: all three are as they were.
            rail.Instruments = false; library.SetKinds = false; editor.SetKinds = false; frame.Flush();
            Require(rail.Glyphs.All(role => role == null) && Marks(library).Count == 0 && Marks(editor).Count == 0 && kinds.GetChildren().Count(child => !child.IsQueuedForDeletion()) == all.Length
                && string.Join("\n", ScreenText.Of(rail).Select(line => line.Text)) == said, fault, "an instrument stays after its host turned it off");
        }
        finally
        {
            rail.Instruments = false; library.SetKinds = false;
            if (folded && solve.Library.IsOpen(Sets)) solve.Library.Fold(Sets);
            host.RemoveChild(editor); editor.QueueFree(); frame.Flush();
        }
    }

    // D14 (ADR-D01.82; ADR-D01.10): a checked log's view of its saved state, the block a log's pane holds above the
    // log's text. It is hidden until its host gives it a view. It opens at the saved state and says it in words.
    // Back, the scrub and Forward move through the log's entries, and a position before the last is a preview. The
    // block follows its view, whoever moves it, and it is a row of the pane and no overlay.
    private static void ACheckedLogsViewScrubsItsHistory(Node host, ChromeFrame frame, string fault)
    {
        const string Model = "d03-ui sample";
        SolvingDemo demo = LabFrame.SolveOf(frame).Demo;
        var set = new DocumentSet(SampleDocuments.Store(Model, demo.States, new System.Collections.Generic.Dictionary<string, string>()), new SampleDocumentCompiler(Model, demo.States));
        Document log = set.Open(SampleDocuments.EndgameLogPath) ?? throw new Exception("d03-ui D: the sample's endgame log did not open");
        LogView view = LogView.Of(log) ?? throw new Exception("d03-ui D: the sample's endgame log has no view");
        var pane = new VBoxContainer { Size = new Vector2(480, 360) };
        var box = new LogViewBox();
        pane.AddChild(box);
        pane.AddChild(new TextEdit { Text = log.Text, SizeFlagsVertical = Control.SizeFlags.ExpandFill });
        host.AddChild(pane);
        try
        {
            bool Reads(string words) => ScreenText.Of(pane).Any(line => line.Text == words);
            Require(box.Name == LogViewBox.BoxName && !box.Visible && box.View == null && !Reads(view.PositionWords), fault, "the view's block shows before its host gives it a view");
            box.Show(view);
            Button back = (Button)box.FindChild(LogViewBox.BackName, true, false), forward = (Button)box.FindChild(LogViewBox.ForwardName, true, false);
            HSlider scrub = (HSlider)box.FindChild(LogViewBox.ScrubName, true, false);
            Label position = (Label)box.FindChild(LogViewBox.PositionName, true, false);
            Require(box.Visible && box.View == view && box.GetParent() == pane && box.GetIndex() == 0 && box.Modulate.A >= 1 && pane.GetChild(1) is TextEdit { Visible: true }, fault,
                "the view's block is not a row of the pane above the log's text");
            Require(view.Count == 3 && view.AtSaved && position.Text == view.PositionWords && position.Text.StartsWith(LogView.SavedWord, StringComparison.Ordinal)
                && scrub.MinValue == 0 && scrub.MaxValue == view.Count && scrub.Step == 1 && scrub.Value == view.Count && scrub.Editable && !back.Disabled && forward.Disabled, fault,
                "the view does not open at the saved state, at the end of its scrub");
            Require(back.Text == "Back" && forward.Text == "Forward" && back.TooltipText == LogView.BackTip && forward.TooltipText == LogView.ForwardTip && scrub.TooltipText == LogView.ScrubTip
                && back.GetIndex() < scrub.GetIndex() && scrub.GetIndex() < forward.GetIndex(), fault, "the scrub's row is not Back, the scrub and Forward");
            string[] saved = view.Lines.ToArray();
            Require(saved.All(Reads) && Reads(LogView.NotDrawn) && !Reads(LogView.NoReplay), fault, "the saved state's words are not read from the screen");
            // Back: one entry back, a preview of the log's own past.
            back.EmitSignal(BaseButton.SignalName.Pressed);
            Require(view.Position == 2 && position.Text == view.PositionWords && position.Text.StartsWith(LogView.PreviewWord, StringComparison.Ordinal) && scrub.Value == 2 && !forward.Disabled
                && view.Lines.All(Reads) && Reads(LogView.NoReplay) && !Reads(LogView.NotDrawn) && !Reads(saved[1]), fault, "Back did not show the entry before as a preview");
            // The scrub taken to the start, then Forward to the saved state again.
            scrub.Value = 0;
            Require(view.Position == 0 && back.Disabled && !forward.Disabled && position.Text == view.PositionWords && view.Lines.All(Reads), fault, "the scrub did not go to the log's start");
            for (int i = 0; i < view.Count; i++) forward.EmitSignal(BaseButton.SignalName.Pressed);
            Require(view.AtSaved && forward.Disabled && scrub.Value == view.Count && saved.All(Reads) && !Reads(LogView.NoReplay), fault, "Forward did not come back to the saved state");
            // The block follows its view, whoever moves it; hidden, it follows nothing.
            view.Set(1);
            Require(scrub.Value == 1 && position.Text == view.PositionWords, fault, "the block does not follow its view");
            box.Show(null);
            string was = position.Text; view.Set(2);
            Require(!box.Visible && box.View == null && position.Text == was && !Reads(view.PositionWords), fault, "a hidden block still follows the view");
            GD.Print("LOOKLAB_D03_LOG_VIEW entries=" + view.Count + " lines=" + saved.Length);
        }
        finally
        {
            host.RemoveChild(pane);
            pane.QueueFree();
        }
    }

    // D13 (ADR-D03.38; ADR-D01.59): the notebook column, in the sample panel census.notebook and alone.
    // - It shows only where a program arranges it: the panel is mounted by its id, and no screen has it before.
    // - Each cell is a block: its declaration's name, what a run may end in, Run where it runs, its text and, after
    //   a run, its result under it.
    // - Run and the run key in a cell run that cell through the host's queue. The commit key and a line break run
    //   nothing.
    // - Typing in a cell changes its region of the module, which the editor takes, and runs nothing: the queue is as
    //   it was, and the result of the run before says that the cell was edited since. The block typed in stays the
    //   same control with the typed text, also where the typed text is no whole declaration, and also where the
    //   frame is laid out again or the panel is drawn again.
    // - A cell that is left is split into the module's cells again.
    // - A cell whose declaration is no entry point has no Run, and the run key does nothing there.
    private static void ACellRunsByItsKeyAndAnEditRunsNothing(Node host, ChromeFrame frame, string fault)
    {
        const string Fibres = "script.census.fibres";
        LabScripts scripts = LabFrame.ScriptsOf(frame);
        string Source() => scripts.Programs.Single(p => p.Id == LabScripts.NotebookModule).Source;
        string source = Source(), slots = scripts.Slots.Store(), layout = frame.Model.Store();
        string? open = scripts.Editor.Open?.Id;
        static T Part<T>(Node within, string name) where T : Node => within.FindChild(name, true, false) as T ?? throw new Exception("d03-ui D: " + name + " is not in the notebook column");
        static InputEventKey Enter(bool ctrl, bool shift = false) => new() { Keycode = Godot.Key.Enter, Pressed = true, CtrlPressed = ctrl, ShiftPressed = shift };
        try
        {
            Require(frame.FindChild(NotebookColumn.ColumnName, true, false) == null, fault, "a notebook column shows before a program's panel is mounted");
            scripts.Mount(LabScripts.NotebookPanel); frame.Flush();
            NotebookColumn column = Part<NotebookColumn>(frame, NotebookColumn.ColumnName);
            Require(column.Cells.Select(shown => shown.Cell.Name).SequenceEqual(new[] { "orbits", "fibres" }) && column.GetChildCount() == 2
                && column.GetChild(0).Name == NotebookColumn.CellName("orbits") && column.GetChild(1).Name == NotebookColumn.CellName("fibres"), fault,
                "the column's blocks are not the module's declarations in its order");
            Button run = Part<Button>(column, NotebookColumn.RunName("fibres"));
            TextEdit edit = Part<TextEdit>(column, NotebookColumn.EditName("fibres")), other = Part<TextEdit>(column, NotebookColumn.EditName("orbits"));
            Label result = Part<Label>(column, NotebookColumn.ResultName("fibres"));
            NotebookCell cell = column.Cells[1].Cell;
            Require(run.Text == "Run" && run.TooltipText == NotebookColumn.RunTip && edit.Text == cell.Text && edit.ScrollFitContentHeight
                && run.GetParent().GetIndex() < edit.GetIndex() && edit.GetIndex() < result.GetIndex() && result.GetParent() == edit.GetParent(), fault,
                "a cell is not its head with Run, its text and its result under it");
            Require(ScreenText.Of(column).Any(line => line.Text == "fibres") && ScreenText.Of(column).Any(line => line.Text.StartsWith("read", StringComparison.Ordinal)), fault,
                "a cell's head does not name its declaration and what a run may end in");

            // Run, then the run key: each is one run of that cell in the host's queue, and its result is shown under it.
            run.EmitSignal(BaseButton.SignalName.Pressed);
            Require(scripts.Queue.Active.Count(item => item.Command == Fibres) == 1 && scripts.Queue.Active.Count() == 1 && column.Cells[1].State == "pending", fault, "Run did not queue one run of its cell");
            scripts.Drain(); frame.Flush();
            // The sample's run opens the canvas pane, and a frame that is laid out again draws its script panels again:
            // the column is kept through it.
            Require(!scripts.Queue.Active.Any() && frame.Model.IsOpen("canvas"), fault, "the cell's run did not end");
            Require(Part<NotebookColumn>(frame, NotebookColumn.ColumnName) == column && Part<TextEdit>(frame, NotebookColumn.EditName("fibres")) == edit, fault,
                "a frame laid out again built the notebook's cells again");
            Require(result.Visible && result.Text == "= 12" && result.ThemeTypeVariation == "" && column.Cells[1].State == null, fault,
                "the cell's run did not end in its result under it: " + result.Text + " / " + result.Visible + " / " + result.ThemeTypeVariation + " / " + column.Cells[1].State);
            edit.EmitSignal(Control.SignalName.GuiInput, Enter(true));
            Require(scripts.Queue.Active.Count(item => item.Command == Fibres) == 1 && scripts.Queue.Active.Count() == 1, fault, "the run key in a cell did not run that cell");
            scripts.Drain(); frame.Flush();
            Require(Part<NotebookColumn>(frame, NotebookColumn.ColumnName) == column && result.Text == "= 12", fault, "a second run of the cell built the column again");
            edit.EmitSignal(Control.SignalName.GuiInput, Enter(true, true)); edit.EmitSignal(Control.SignalName.GuiInput, Enter(false));
            Require(!scripts.Queue.Active.Any(), fault, "the commit key or a line break in a cell ran something");

            // Typing in the cell: TextEdit raises text_changed deferred, so the check raises it as the next frame would.
            scripts.Editor.Show(LabScripts.NotebookModule, 1);
            int queued = scripts.Queue.Items.Count; string was = other.Text;
            string typed = cell.Text.Replace("return count(rings);", "return count(rings) + 0;");
            edit.Text = typed; edit.EmitSignal(TextEdit.SignalName.TextChanged); frame.Flush();
            Require(Source() == source.Replace(cell.Text, typed) && typed != cell.Text, fault, "typing in a cell did not replace its region of the module, and that alone");
            Require(scripts.Queue.Items.Count == queued && !scripts.Queue.Active.Any(), fault, "typing in a cell asked for a run");
            Require(scripts.Editor.Open?.Source == Source() && scripts.Editor.Code.Text == Source(), fault, "the editor did not take the cell's edit");
            Require(Part<TextEdit>(frame, NotebookColumn.EditName("fibres")) == edit && edit.Text == typed && other.Text == was, fault, "the cell typed in was built again, or another cell changed");
            Require(result.Visible && result.Text == "= 12 \u00b7 " + Notebook.EditedSince && result.ThemeTypeVariation == "DimLabel", fault,
                "the result of the run before the edit does not say that the cell was edited since: " + result.Text);
            // A half-typed line stays in its cell: the brace is not closed and a line break follows it.
            string half = typed.Substring(0, typed.LastIndexOf('}')) + "\n";
            edit.Text = half; edit.EmitSignal(TextEdit.SignalName.TextChanged); frame.Invalidate(); frame.Flush();
            Require(edit.Text == half && Part<TextEdit>(frame, NotebookColumn.EditName("fibres")) == edit && Source() == source.Replace(cell.Text, half)
                && scripts.Queue.Items.Count == queued, fault, "a half-typed cell lost its text or ran");
            // Typed back, and the cell left: the cells are the module's again and the result is the run's.
            edit.Text = cell.Text; edit.EmitSignal(TextEdit.SignalName.TextChanged);
            edit.EmitSignal(Control.SignalName.FocusExited);
            Require(Source() == source && Part<TextEdit>(frame, NotebookColumn.EditName("fibres")) == edit && result.Text == "= 12" && result.ThemeTypeVariation == ""
                && scripts.Queue.Items.Count == queued, fault, "a cell typed back to its run's text still reads as edited: " + result.Text);
            // The editor's edit reaches the column: the cell shows the module's text, and nothing runs.
            scripts.Editor.Replace(source.Replace(cell.Text, typed));
            Require(edit.Text == typed && result.Text == "= 12 \u00b7 " + Notebook.EditedSince && scripts.Queue.Items.Count == queued, fault, "an edit in the editor did not reach the notebook's cell");
            scripts.Editor.Replace(source);
            Require(edit.Text == cell.Text && Source() == source, fault, "the module was not put back");
            // The panel drawn again (a new target, a theme) keeps the column and shows the cells as they are now, not
            // as they were mounted.
            edit.Text = typed; edit.EmitSignal(TextEdit.SignalName.TextChanged);
            ScriptPanelHost panel = Part<ScriptPanelHost>(frame, "ScriptPanel_" + LabScripts.NotebookPanel.Replace('.', '_'));
            panel.Refresh();
            Require(Part<NotebookColumn>(panel, NotebookColumn.ColumnName) == column && panel.FindChildren(NotebookColumn.ColumnName, "", true, false).Count == 1
                && Part<TextEdit>(panel, NotebookColumn.EditName("fibres")) == edit && edit.Text == typed
                && result.Text == "= 12 \u00b7 " + Notebook.EditedSince && scripts.Queue.Items.Count == queued, fault,
                "the panel drawn again built the column again, or shows the cells as they were mounted");
        }
        finally
        {
            if (Source() != source) { scripts.Editor.Show(LabScripts.NotebookModule, 1); scripts.Editor.Replace(source); }
            scripts.Editor.Show(open, 1);
            scripts.Slots.Restore(slots); frame.Model.Apply(layout); frame.Flush();
        }
        Require(frame.FindChild(NotebookColumn.ColumnName, true, false) == null, fault, "the notebook column stays after its panel is unmounted");

        // Alone: a declaration that is no entry point has no Run and no run key, and each use is one word to the host.
        var module = new ScriptProgram("alone", "alone.6cs", "edition \"6cs-1\";\n\ntype Tally { rings(Nat); none(); }\n\n# Counts.\nexport fn count_rings() -> Nat effects [snapshot] {\n    return 12;\n}\n");
        var words = new System.Collections.Generic.List<string>();
        Control built = ScriptWidgets.Build(new NotebookWidget("cells", "", Notebook.Cells(module).Select(c => new NotebookShown(c, c.Runs ? "F7" : null, null, null, null)).ToArray()),
            () => frame.Tokens, (widget, value) => words.Add(widget + ": " + value));
        host.AddChild(built);
        try
        {
            Require(built is NotebookColumn && built.FindChild(NotebookColumn.RunName("Tally"), true, false) == null && built.FindChild(NotebookColumn.RunName("count_rings"), true, false) is Button, fault,
                "Run is not on the entry point's cell alone");
            TextEdit type = Part<TextEdit>(built, NotebookColumn.EditName("Tally")), entry = Part<TextEdit>(built, NotebookColumn.EditName("count_rings"));
            Require(ScreenText.Of(built).Any(line => line.Text == "type, no run") && ScreenText.Of(built).Any(line => line.Text == "read \u00b7 F7")
                && !Part<Label>(built, NotebookColumn.ResultName("count_rings")).Visible, fault, "the cells' heads do not say what runs, or a result shows before a run");
            type.EmitSignal(Control.SignalName.GuiInput, Enter(true));
            Require(words.Count == 0, fault, "the run key ran a declaration that is no entry point");
            entry.EmitSignal(Control.SignalName.GuiInput, Enter(true));
            Part<Button>(built, NotebookColumn.RunName("count_rings")).EmitSignal(BaseButton.SignalName.Pressed);
            type.Text = "type Tally { rings(Nat); }"; type.EmitSignal(TextEdit.SignalName.TextChanged);
            type.EmitSignal(Control.SignalName.FocusExited);
            Require(words.SequenceEqual(new[] { "cells: run 1", "cells: run 1", "cells: edit 0\ntype Tally { rings(Nat); }", "cells: leave 0" }), fault,
                "the column's uses are not its words to the host: " + string.Join(" | ", words));
            GD.Print("LOOKLAB_D03_NOTEBOOK cells=" + ((NotebookColumn)built).Cells.Count + " words=" + words.Count);
        }
        finally
        {
            host.RemoveChild(built);
            built.QueueFree();
        }
    }

    // D12 (ADR-D03.42): comparing two logs. The result is a block of a log's pane, hidden until the host gives a
    // result: its head names the two logs and carries Close; each level reads on a line of its own; each differing
    // orbit has a line with its slots, and the orbits scroll. It is a row of the pane and no overlay. A tab that is
    // no pane of the frame drags over the same zones as a pane does, by its host's rules: the host names what is
    // dragged, its reason shows before the release, and the release is the host's drop, not the frame's.
    private static void TwoLogsCompareInABlockOfTheLogsPane(Node host, ChromeFrame frame, string fault)
    {
        var pane = new VBoxContainer { Size = new Vector2(480, 320) };
        var box = new LogCompareBox();
        pane.AddChild(box);
        pane.AddChild(new TextEdit { Text = "a log", SizeFlagsVertical = Control.SizeFlags.ExpandFill });
        host.AddChild(pane);
        string stored = frame.Model.Store(); bool drags = frame.PaneDrags;
        var beside = new Label { Text = "a" }; var handle = new Button { Text = "a log's tab" }; var still = new Button { Text = "a script's tab" };
        host.AddChild(handle); host.AddChild(still);
        frame.AddPane("check.log", "Check log", beside);
        try
        {
            var differ = new LogComparison("a.sample-log", "b.sample-log", "x", "y",
                new[] { new OrbitDifference(3, new[] { 1, 2, 3, 4, 5, 6, 7, 8 }), new OrbitDifference(20, Array.Empty<int>(), true) },
                new[] { "C01 R01", "C02 R02" }, new[] { "C01 R01", "C09 R09", "C03 R03" });
            Require(box.Name == LogCompareBox.BoxName && !box.Visible && box.Lines.Count == 0, fault, "the comparison's block shows before a result");
            box.Show(differ);
            Label title = box.GetChild(0).GetNode<Label>(LogCompareBox.TitleName);
            Button close = box.GetChild(0).GetNode<Button>(LogCompareBox.CloseName);
            Require(box.Visible && box.GetParent() == pane && box.GetIndex() == 0 && title.Text == "a.sample-log and b.sample-log" && title.ThemeTypeVariation == "AccentLabel", fault,
                "the block's head does not name the two logs");
            Require(close.Text == "Close" && close.TooltipText == LogCompareBox.CloseTip && close.GetIndex() > title.GetIndex(), fault, "the block's head has no Close after the logs' names");
            string[] levels = box.FindChildren("*", "Label", true, false).OfType<Label>().Where(label => label.Name.ToString().StartsWith(LogCompareBox.LevelName, StringComparison.Ordinal)).Select(label => label.Text).ToArray();
            Require(levels.SequenceEqual(new[] { "Saved state: different in 1 orbit, 8 slots; 1 orbit unknown", "History: different; the last shared entry is 1, C01 R01", "a.sample-log: 2 entries; b.sample-log: 3 entries" }), fault,
                "the levels do not read on their own lines: " + string.Join(" | ", levels));
            ScrollContainer scroll = box.GetChildren().OfType<ScrollContainer>().Single();
            Label[] orbits = scroll.FindChildren("*", "Label", true, false).OfType<Label>().ToArray();
            Require(scroll.Visible && orbits.Select(row => row.Text).SequenceEqual(new[] { "O03: 8 slots: 1, 2, 3, 4, 5, 6 and 2 more", "O20: unknown, not compared" })
                && orbits.Select(row => row.GetMeta("orbit").AsInt32()).SequenceEqual(new[] { 3, 20 }) && box.SizeFlagsVertical == Control.SizeFlags.ExpandFill, fault,
                "each differing orbit does not have its line in the scrolling list");
            Require(box.Lines.SequenceEqual(differ.Lines) && differ.Lines.All(line => ScreenText.Of(pane).Any(read => read.Text == line)), fault, "the result's lines are not read from the screen");
            // Nothing lies over the pane: the log's text is shown under the block as it was.
            TextEdit text = pane.GetChildren().OfType<TextEdit>().Single();
            Require(text.Visible && text.GetIndex() > box.GetIndex() && box.Modulate.A >= 1 && pane.Modulate.A >= 1, fault, "something lies over the log while it is compared");
            int closed = 0; box.Closed += () => closed++;
            close.EmitSignal(BaseButton.SignalName.Pressed);
            Require(closed == 1 && box.Visible, fault, "Close does not tell the host, or it hides the block by itself");
            // Two equal logs: the levels alone, and the block takes only the room of its lines.
            var equal = new LogComparison("a.sample-log", "b.sample-log", "x", "y", Array.Empty<OrbitDifference>(), new[] { "C01 R01" }, new[] { "C01 R01" });
            box.Show(equal);
            Require(box.Lines.SequenceEqual(new[] { "a.sample-log and b.sample-log", "Saved state: equal", "History: equal, 1 entry" }) && !scroll.Visible && box.SizeFlagsVertical == Control.SizeFlags.ShrinkBegin
                && !ScreenText.Of(pane).Any(read => read.Text.StartsWith("O03", StringComparison.Ordinal)), fault, "two equal logs do not read as the two levels alone");
            box.Show(null);
            Require(!box.Visible && box.Lines.Count == 0 && !ScreenText.Of(pane).Any(read => read.Text == "Saved state: equal"), fault, "the host does not close the block");

            // The drag of a tab that is no pane of the frame, by its host's rules.
            Require(frame.Model.Drop("check.log", FrameModel.Pair, DropZone.Right), fault, "the check's pane did not open beside the pair");
            frame.PaneDrags = true; frame.Flush();
            PaneDragLayer layer = frame.PaneDrag;
            Rect2 pairAt = new(0, 40, 800, 600), groupAt = new(800, 40, 400, 600);
            layer.RectOf = over => over.Name == "MainPair" || over.FindChild("MainPair", true, false) != null ? pairAt : groupAt;
            var drops = new System.Collections.Generic.List<(string Target, DropZone Zone)>();
            var rules = new PaneDragRules("b.sample-log", (target, zone) => target != "check.log" ? LogCompare.OnTheLog : zone == DropZone.Tab ? LogCompare.AtAnEdge : null,
                (target, zone) => { drops.Add((target, zone)); return true; });
            void Press(Control on, Vector2 at) => on.EmitSignal(Control.SignalName.GuiInput, new InputEventMouseButton { ButtonIndex = MouseButton.Left, Pressed = true, GlobalPosition = at, Position = at });
            void Drag(Control on, Vector2 to) => on.EmitSignal(Control.SignalName.GuiInput, new InputEventMouseMotion { GlobalPosition = to, Position = to, ButtonMask = MouseButtonMask.Left });
            void Point(Vector2 at) => layer._Input(new InputEventMouseMotion { GlobalPosition = at, Position = at, ButtonMask = MouseButtonMask.Left });
            void Release() => layer._Input(new InputEventMouseButton { ButtonIndex = MouseButton.Left, Pressed = false });
            layer.Follow(handle, "document:b.sample-log", () => rules); layer.Follow(still, "document:c.6cs", () => null);
            // A tab whose host gives no rules does not drag.
            Press(still, new Vector2(300, 20)); Drag(still, new Vector2(300 + PaneDragLayer.Threshold + 1, 20));
            Require(layer.Pane == null && !layer.Visible, fault, "a tab whose host gives no rules started a drag");
            Press(handle, new Vector2(200, 20)); Drag(handle, new Vector2(200 + PaneDragLayer.Threshold + 1, 20));
            Require(layer.Pane == "document:b.sample-log" && layer.Visible, fault, "a press that moves past the threshold did not start the tab's drag");
            string shape = PaneMoves.Describe(frame.Model.Centre);
            Point(new Vector2(1150, 340));
            Require(layer.Target == "check.log" && layer.Zone == DropZone.Right && layer.Reason == null && layer.Hint == "b.sample-log: right of Check log", fault,
                "the zone is not named with the host's name of the tab: " + layer.Hint);
            Point(new Vector2(1000, 340));
            Require(layer.Zone == DropZone.Tab && layer.Reason == LogCompare.AtAnEdge && layer.Hint == PaneDrops.Invalid + LogCompare.AtAnEdge, fault, "the host's reason does not show before the release: " + layer.Hint);
            Point(new Vector2(60, 300));
            Require(layer.Target == FrameModel.Pair && layer.Reason == LogCompare.OnTheLog, fault, "another pane is not refused by the host's reason");
            Point(new Vector2(1150, 340)); Release();
            Require(layer.Pane == null && !layer.Visible && drops.SequenceEqual(new[] { ("check.log", DropZone.Right) }), fault, "the release is not the host's drop, once, with the pane and the zone");
            Require(PaneMoves.Describe(frame.Model.Centre) == shape && frame.Model.Refusal == null, fault, "the frame dropped a tab that is the host's to drop");
            // The next drag of a pane of the frame is the frame's own again.
            layer.Begin("check.log"); Point(new Vector2(400, 340));
            Require(layer.Reason == "a tab here would hide the Global and Local views; drop beside the pair instead" && layer.Hint == PaneDrops.Invalid + layer.Reason, fault,
                "a pane's drag after a host's drag is not read by the frame's model");
            layer.End(false);
            GD.Print("LOOKLAB_D03_LOG_COMPARE lines=" + differ.Lines.Count + " drops=" + drops.Count);
        }
        finally
        {
            if (frame.FindChild(PaneDragLayer.LayerName, false, false) != null) { frame.PaneDrag.End(false); frame.PaneDrag.RectOf = over => over.GetGlobalRect(); }
            frame.RemovePane("check.log"); beside.Free();
            frame.Model.Apply(stored); frame.PaneDrags = drags; frame.Flush();
            host.RemoveChild(pane); pane.QueueFree();
            host.RemoveChild(handle); handle.QueueFree(); host.RemoveChild(still); still.QueueFree();
        }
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

    // A container sorts its children when it is told to, and each child container after it, from the top down.
    private static void SortNow(Node node)
    {
        if (node is Container container) container.Notification((int)Container.NotificationSortChildren);
        foreach (Node child in node.GetChildren()) SortNow(child);
    }

    private static void Require(bool condition, string fault, string message)
    {
        if (!condition) throw new Exception((fault.Length > 0 ? fault : "d03-ui D") + ": " + message);
    }
}
