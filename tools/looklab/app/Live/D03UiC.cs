using System;
using System.Collections.Generic;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace LookLab.App.Live;

// ADR-D03, track C (canvas and views): its headless UI checks, which the d03-ui mode calls once on the mounted frame
// (Entry.cs, D03UiChecks; build step A0). A failed check throws with the fault's name, as LiveChecks does.
internal static class D03UiC
{
    public static void Run(Node host, ChromeFrame frame, string fault)
    {
        PaneMarksRepeatGlobalsFrameWideMarks(frame, fault);
        StateArrowFollowsTheCase(frame, fault);
        LocalPlanIsOneNamedPreset(frame, fault);
        PresetsAndThePickLayer(frame, fault);
        ClassAmountsInTheViewSection(frame, fault);
        HistoryOutlineFollowsTheSelection(frame, fault);
        APinnedViewKeepsItsSourceAndTheFlipIsHeld(host, frame, fault);
        APanelsPlateStripesAndRing(host, frame, fault);
        APaneDragDrawsItsDropZones(frame, fault);
        ALayoutKeepsItsArrangement(frame, fault);
        APreparedLayoutIsAChipWithItsSchematic(frame, fault);
        ALayoutChangeSaysWhatChanged(frame, fault);
        LocateSelectsAndOutlinesAnObject(frame, fault);
        BlockMarksFollowWhatTheSampleSays(frame, fault);
        TheLinkMarkTakesAClick(frame, fault);
        AViewsLineShowsItsGesturesAsIcons(frame, fault);
        AScrollBarHasItsWidth(frame, fault);
    }

    // The outside review's clipping findings (U-4, U-5, U-7, U-10, U-15, U-16, U-21), on the lab's frame. What does
    // not fit a part scrolls there, and the bar that says so has the design system's width: a scroll bar under the
    // frame's theme asks for scrollbar.width across, so a scroll container keeps that room for it and its grabber is
    // drawn. A bar with no width leaves the content cut with nothing to say that more is there.
    private static void AScrollBarHasItsWidth(ChromeFrame frame, string fault)
    {
        int width = frame.Tokens.Px("scrollbar.width");
        var down = new VScrollBar(); var across = new HScrollBar();
        frame.AddChild(down); frame.AddChild(across);
        try
        {
            float x = down.GetCombinedMinimumSize().X, y = across.GetCombinedMinimumSize().Y;
            GD.Print($"LOOKLAB_D03_SCROLL_BAR width={width} down={x} across={y}");
            Require(width >= 4 && x >= width && y >= width, fault, $"a scroll bar is narrower than scrollbar.width ({width}): {x} down, {y} across");
        }
        finally { frame.RemoveChild(down); frame.RemoveChild(across); down.QueueFree(); across.QueueFree(); }
        // The outside review's U-3: text that is only read has the colour of text that is read, not the engine's
        // half-clear grey.
        var read = new TextEdit { Editable = false }; frame.AddChild(read);
        try
        {
            Color shown = read.GetThemeColor("font_readonly_color");
            Require(shown == frame.Tokens.C("text") && shown.A == 1, fault, $"read-only text is not in the text colour: {shown}, {frame.Tokens.C("text")}");
        }
        finally { frame.RemoveChild(read); read.QueueFree(); }
    }

    // C23 (ADR-D01.36, .45; D03-F-02), on the lab's frame. Each main view has a row of its gestures under its status
    // line: the lab's own gesture is there, as a drag, and the status line no longer carries it. With eight gestures
    // the row shows the five that stay under the line's cap, each with its icon where the icon font is installed and
    // with its words alone where it is not; the tooltip names all eight; and the status line ends with the values,
    // a zoom's set and effective value among them. With no gesture the row is not there. The check prints its result
    // line and leaves both views' lines as they were.
    private static void AViewsLineShowsItsGesturesAsIcons(ChromeFrame frame, string fault)
    {
        foreach (ViewFrame view in new[] { frame.Global, frame.Local })
        {
            IReadOnlyList<ViewGesture> own = view.GesturesShown;
            Require(own.Count == 1 && own[0].Icon == ViewGestures.Drag && own[0].Words.StartsWith("drag: ", StringComparison.Ordinal) && view.Gestures.IsVisibleInTree(), fault,
                $"{view.ViewName}'s row does not show the lab's drag: {string.Join(", ", own.Select(gesture => gesture.Words))}");
            Require(!view.Status.Text.Contains(own[0].Words, StringComparison.Ordinal), fault, $"{view.ViewName}'s status line still carries its gesture: {view.Status.Text}");
        }
        ViewFrame shown = frame.Local; var before = shown.StatusSet;
        string[] written = { "drag: turn view", "right drag: turn in 4D", "wheel: zoom", "Ctrl+drag: pan", "click: select", "right click: menu", "J K L: twist", "Shift: inverse" };
        string values = ViewValues.Join("revision 3", ViewValues.Zoom(16, 14.222))!;
        try
        {
            shown.SetStatus(null, written, values);
            IReadOnlyList<ViewGesture> row = shown.GesturesShown;
            Require(row.Count == 5 && row.Select(gesture => gesture.Words).SequenceEqual(written.Take(5)), fault, "the row does not show the first five gestures: " + string.Join(", ", row.Select(gesture => gesture.Words)));
            Require(row.Select(gesture => gesture.Icon).SequenceEqual(new[] { ViewGestures.Drag, ViewGestures.Drag, ViewGestures.Wheel, ViewGestures.Drag, ViewGestures.Click }), fault,
                "the row's icons are not the hand's acts: " + string.Join(", ", row.Select(gesture => gesture.Icon)));
            int glyphs = shown.Gestures.FindChildren("*", "Label", true, false).Count(label => label.HasMeta("icon"));
            Require(glyphs == (ChromeIcons.Installed ? 5 : 0), fault, $"the row draws {glyphs} glyphs with the icon font {(ChromeIcons.Installed ? "installed" : "not installed")}");
            Require(shown.Gestures.TooltipText == string.Join(StatusLine.Separator, written), fault, "the row's tooltip does not name every gesture: " + shown.Gestures.TooltipText);
            Require(shown.Status.Text.EndsWith(StatusLine.Separator + "revision 3  zoom ×16 asked, ×14.2 drawn", StringComparison.Ordinal) && !written.Any(words => shown.Status.Text.Contains(words, StringComparison.Ordinal)), fault,
                "the status line does not end with the values alone: " + shown.Status.Text);
            // The same gestures again build nothing.
            Node first = shown.Gestures.GetChild(0);
            shown.SetStatus(null, written, null);
            Require(ReferenceEquals(shown.Gestures.GetChild(0), first) && !shown.Status.Text.Contains("zoom", StringComparison.Ordinal), fault, "the row was built again for the same gestures, or the zoom stays on the line");
            shown.SetStatus("not drawn yet", Array.Empty<string>(), null);
            Require(shown.GesturesShown.Count == 0 && !shown.Gestures.IsVisibleInTree() && shown.Status.Text.StartsWith("not drawn yet", StringComparison.Ordinal), fault, "a view with no gesture keeps a gesture row");
            GD.Print($"LOOKLAB_D03_VIEW_LINES shown=5 of=8 glyphs={glyphs} none=1");
        }
        finally { shown.SetStatus(before.Host, before.Gestures, before.Values); }
    }

    // The lane's injected fault for the check below: a host that lets hover select a History entry.
    public const string HoverFault = "d03-history-hover";

    // C14 (ADR-D03.16), the record's Look Lab check of the history outline. On Look Lab's own History dock: hover over
    // an entry's row selects nothing and outlines nothing; a press on the row selects the entry, marks its row and
    // hands the host the pieces that entry moved, which the outline's rule draws in the moved set's cue under the
    // hover's and the selection's outlines; another entry's press moves the outline to that entry's pieces; a press on
    // the selected row clears it. An open history view follows the selection by its binding, and the main pair's
    // binding never changes. Before a host follows the dock, and after it stops, a row takes no press. The check prints
    // its result line, and leaves the dock and the frame as they were.
    private static void HistoryOutlineFollowsTheSelection(ChromeFrame frame, string fault)
    {
        LabDemo demo = LabFrame.DemoOf(frame); HistoryPanel history = demo.History; MoveHistory moves = demo.Moves;
        Require(history.Selected == null && !history.ShowLayout && moves.Entries.Count >= 2, fault, "Look Lab's History does not open on its moves with entries and nothing selected");
        var map = new StatusPatterns.SampleMap("check", new[] { new[] { 3, 5 }, new[] { 8 }, new[] { 5, 13 } }, new[] { 1 });
        const int pieces = 16;
        var handed = new List<bool[]?>();
        Control RowOf(string id) => history.List.GetChildren().OfType<Control>().Single(row => row.HasMeta("entry") && row.GetMeta("entry").AsString() == id);
        static void Press(Control row) => row.EmitSignal(Control.SignalName.GuiInput, new InputEventMouseButton { ButtonIndex = MouseButton.Left, Pressed = true, Position = new Vector2(4, 4) });
        // A dock that no host follows is as it was: its rows take no press.
        Press(RowOf(moves.Entries[0].Id));
        Require(!history.Selects && history.Selected == null, fault, "a History dock that no host follows took a press as a selection");
        Require(history.List.FindChild(HistoryPanel.EntryName(0), true, false) == null, fault, "a History dock that no host follows names its entries for a script's click");
        (Action open, Action close, Action stop) = HistoryViewPanel.Follow(frame, history, new FreeViews(), handed.Add, () => HistoryViews.Moved(moves, history.Selected, map, pieces));
        // A followed dock names each entry's name by its place, and the name lets a press through to its row.
        Require(history.List.FindChild(HistoryPanel.EntryName(0), true, false) is Label named && named.Text == moves.Entries[0].Name && named.MouseFilter != Control.MouseFilterEnum.Stop
            && named.GetParent().GetParent().GetParent() == RowOf(moves.Entries[0].Id), fault, "a followed History dock does not name its first entry for a script's click");
        ViewBinding? pair = frame.BindingOf(FrameModel.Pair);
        int revision = moves.Revision;
        static int[] Set(bool[]? moved) => moved == null ? Array.Empty<int>() : Enumerable.Range(0, moved.Length).Where(piece => moved[piece]).ToArray();
        int[] Wanted(string id) => Set(HistoryViews.Moved(moves, id, map, pieces));
        string first = moves.Entries[0].Id, last = moves.Entries[^1].Id;
        try
        {
            // The injected fault wires hover to the selection, as a host must not.
            if (fault == HoverFault)
                foreach (HistoryEntry entry in moves.Entries) { string id = entry.Id; RowOf(id).MouseEntered += () => history.Select(id); }
            Control hovered = RowOf(last);
            hovered.EmitSignal(Control.SignalName.MouseEntered);
            hovered.EmitSignal(Control.SignalName.GuiInput, new InputEventMouseMotion { Position = new Vector2(4, 4) });
            Require(history.Selected == null && handed.Count == 0, fault, "hover over a History entry selected it or drew the outline");

            Press(RowOf(last));
            Require(history.Selected == last && handed.Count == 1 && Wanted(last).Length > 0 && Set(handed[^1]).SequenceEqual(Wanted(last)), fault,
                $"a press on a History entry did not hand the host the pieces it moved: {string.Join(",", Set(handed.LastOrDefault()))}");
            Require(RowOf(last) is PanelContainer marked && marked.ThemeTypeVariation.ToString() == "RowSelected"
                && RowOf(first) is PanelContainer plain && plain.ThemeTypeVariation.ToString() == "Row", fault, "the selected entry's row is not the one marked");
            // The outline's rule: the moved pieces in the moved set's cue, the rest as they were, later outlines on top.
            var outline = new byte[pieces]; outline[0] = 2;
            HistoryViews.Outline(outline, handed[^1]);
            int[] cued = Enumerable.Range(0, pieces).Where(piece => outline[piece] == JumbleOverlay.Entry).ToArray();
            Require(cued.SequenceEqual(Wanted(last)) && outline[0] == 2, fault, "the outline is not the selected entry's moved set in the moved set's cue");
            int outlined = cued.Length;

            // An open history view follows the selection by its binding; the main pair keeps its own.
            open();
            Require(frame.Model.IsOpen(HistoryViews.Pane) && frame.BindingOf(HistoryViews.Pane) == HistoryViews.Binding(moves, last), fault,
                "the history view does not open bound to the selected entry: " + frame.BindingOf(HistoryViews.Pane)?.Words);
            // The outside review's U-8: each line of the view is drawn at its height. A label that clips and wraps has
            // a minimum height of one pixel, which read as a blank pane.
            frame.Flush();
            Label[] viewLines = (frame.PaneContent(HistoryViews.Pane) as HistoryViewPanel)?.GetChildren().OfType<Label>().ToArray() ?? Array.Empty<Label>();
            Require(viewLines.Length > 0 && viewLines.All(line => !line.ClipText && line.TextOverrunBehavior == TextServer.OverrunBehavior.NoTrimming
                && line.AutowrapMode == TextServer.AutowrapMode.WordSmart && line.GetCombinedMinimumSize().Y >= line.GetLineHeight()), fault, "a line of the history view is clipped to nothing");
            // U-9: a layout that names the view while none is held opens it again, on the dock's selection; and a
            // pane is named in words, never by its id.
            string withView = frame.Model.Store();
            close(); frame.Flush();
            Require(!frame.Model.IsOpen(HistoryViews.Pane) && frame.PaneContent(HistoryViews.Pane) == null, fault, "Close left the history view's pane");
            Require(frame.PaneName(HistoryViews.Pane) == HistoryViews.Title && frame.PaneName("some.pane_id") == "Some pane id", fault, "a pane the frame does not hold is named by its id");
            frame.Model.Apply(withView); frame.Flush();
            Require(frame.Model.IsOpen(HistoryViews.Pane) && frame.PaneContent(HistoryViews.Pane) is HistoryViewPanel && frame.BindingOf(HistoryViews.Pane) == HistoryViews.Binding(moves, last), fault,
                "a layout that names the history view did not open it again: " + frame.BindingOf(HistoryViews.Pane)?.Words);
            Press(RowOf(first));
            Require(history.Selected == first && Set(handed[^1]).SequenceEqual(Wanted(first)) && frame.BindingOf(HistoryViews.Pane) == HistoryViews.Binding(moves, first)
                && frame.BindingOf(HistoryViews.Pane)!.Source == BindingSource.History, fault,
                "another entry's press did not move the outline and the view's binding to that entry");
            Require(frame.BindingOf(FrameModel.Pair) == pair, fault, "a History selection changed the main pair's binding");
            // A press on the selected row clears the selection: no outline, and the view shows the head.
            Press(RowOf(first));
            Require(history.Selected == null && handed[^1] == null && frame.BindingOf(HistoryViews.Pane) == HistoryViews.Head(moves), fault,
                "a press on the selected entry did not clear the outline");
            Require(moves.Revision == revision, fault, "selecting a History entry recorded an action");
            GD.Print($"LOOKLAB_D03_HISTORY_OUTLINE entries={moves.Entries.Count} outlined={outlined}");
        }
        finally
        {
            stop();
            close();
        }
        Press(RowOf(first));
        Require(!frame.Model.IsOpen(HistoryViews.Pane) && history.Selected == null && !history.Selects && frame.BindingOf(FrameModel.Pair) == pair, fault,
            "the check left the history view open, an entry selected or the rows taking a press");
    }

    // C15 (ADR-D03.17): a pinned history view keeps its position while the selection moves on, and its pane's binding
    // carries the pin for the chip; unpinned, it follows again; returned to committed, it shows the committed state
    // until the next selection; a view closed by its pane's own button is no free view any more. The preview view's
    // Flip control, where a host turns it on, shows the other end of the comparison while it is held and changes no
    // side; a panel that no host turned on has no such control.
    private static void APinnedViewKeepsItsSourceAndTheFlipIsHeld(Node host, ChromeFrame frame, string fault)
    {
        LabDemo demo = LabFrame.DemoOf(frame); HistoryPanel history = demo.History; MoveHistory moves = demo.Moves;
        var views = new FreeViews();
        (Action open, Action close, Action stop) = HistoryViewPanel.Follow(frame, history, views, _ => { }, () => null);
        ViewBinding? pair = frame.BindingOf(FrameModel.Pair);
        string first = moves.Entries[0].Id, last = moves.Entries[^1].Id;
        try
        {
            history.Select(last); open();
            ViewBinding at = HistoryViews.Binding(moves, last);
            Require(views.Of(HistoryViews.Source) == at && frame.BindingOf(HistoryViews.Pane) == at, fault, "the history view did not open on the selected entry");
            Require(views.Pin(HistoryViews.Source, out string said) == null && said.Contains("pinned to " + at.SourceWords), fault, "the pin was refused or said nothing: " + said);
            Require(frame.BindingOf(HistoryViews.Pane) == at with { Pinned = true } && frame.BindingOf(HistoryViews.Pane)!.Words.EndsWith(ViewBinding.PinWord, StringComparison.Ordinal), fault,
                "the pane's binding does not carry the pin: " + frame.BindingOf(HistoryViews.Pane)?.Words);
            history.Select(first);
            Require(history.Selected == first && frame.BindingOf(HistoryViews.Pane) == at with { Pinned = true }, fault, "a pinned history view followed the selection");
            Require(views.Pin(HistoryViews.Source + " off", out _) == null && frame.BindingOf(HistoryViews.Pane) == at, fault, "the unpin did not leave the view on its source, unpinned");
            history.Select(last); history.Select(first);
            Require(frame.BindingOf(HistoryViews.Pane) == HistoryViews.Binding(moves, first), fault, "an unpinned history view did not follow the selection");
            Require(views.Return(HistoryViews.Source, out _) == null && frame.BindingOf(HistoryViews.Pane) == ViewBinding.Committed && history.Selected == first, fault,
                "the view did not return to committed, or the return changed the selection");
            history.Select(last);
            Require(frame.BindingOf(HistoryViews.Pane) == at, fault, "a returned view did not follow the next selection");
            Require(frame.BindingOf(FrameModel.Pair) == pair, fault, "a pin or a return changed the main pair's binding");
            // The pane's own close button takes the record with it.
            frame.Model.Close(HistoryViews.Pane);
            Require(views.Of(HistoryViews.Source) == null && views.PinReason(HistoryViews.Source) != null, fault, "a closed history view is still a free view");
        }
        finally
        {
            stop();
            close();
        }
        Require(!frame.Model.IsOpen(HistoryViews.Pane) && history.Selected == null && !history.Selects && views.Open.Count == 0, fault, "the check left the history view open or its record");

        var model = new PreviewModel(); D03UiA.ShowSample(model); model.SetSide(PreviewSide.After);
        var plain = new PreviewPanel(model, () => frame.Tokens);
        var flips = new PreviewPanel(model, () => frame.Tokens) { Flips = true };
        host.AddChild(plain); host.AddChild(flips);
        try
        {
            flips.Refresh();
            Require(plain.FindChild(PreviewPanel.FlipName, true, false) == null, fault, "a preview view that no host turned on offers the flip");
            Require(flips.FindChild(PreviewPanel.FlipName, true, false) is Button { Disabled: false }, fault, "the preview view does not offer the flip beside its side");
            Button held = (Button)flips.FindChild(PreviewPanel.FlipName, true, false);
            held.EmitSignal(BaseButton.SignalName.ButtonDown);
            Require(model.Flipped && model.Shown == PreviewSide.Before && model.Side == PreviewSide.After && GodotObject.IsInstanceValid(held) && held.IsInsideTree(), fault,
                "holding Flip did not show the other state, changed the side, or rebuilt the control under the press");
            held.EmitSignal(BaseButton.SignalName.ButtonUp);
            Require(!model.Flipped && model.Shown == PreviewSide.After, fault, "letting Flip go did not show the first state again");
            // ADR-D03.17 by a key: the flip's row, run by its key, holds the flip until that key comes up. The key hold
            // is the node the shell mounts, and it is given the key events the window gives.
            var keyHold = new KeyHold();
            host.AddChild(keyHold);
            try
            {
                var flipKey = new Binding("K", "preview", PreviewFlips.Row, null, null);
                Require(PreviewFlips.Run(model, null, true) != null && model.Flipped, fault, "the flip's row, run by a key, did not flip the stage");
                keyHold.HoldFlip(flipKey, model);
                Require(keyHold.HeldKey == "K", fault, "the key hold does not hold the flip's key");
                keyHold._Input(new InputEventKey { Keycode = Godot.Key.J, Pressed = false });
                keyHold._Input(new InputEventKey { Keycode = Godot.Key.K, Pressed = true, Echo = true });
                Require(model.Flipped && keyHold.HeldKey == "K", fault, "another key's release, or the held key's repeat, ended the flip");
                keyHold._Input(new InputEventKey { Keycode = Godot.Key.K, Pressed = false });
                Require(!model.Flipped && keyHold.HeldKey == null && model.Shown == PreviewSide.After, fault, "the held key's release did not end the flip");
                // Without a key the row leaves the flip on and the hold takes no key; another row's key holds nothing.
                Require(PreviewFlips.Run(model, null, false) != null && model.Flipped, fault, "the flip's row without a key did not flip the stage");
                keyHold.HoldFlip(new Binding("K", "preview", "view.reset", null, null), model);
                Require(keyHold.HeldKey == null && model.Flipped, fault, "the key hold holds a key for another row");
                // A chord is held by its last part, and the window losing the focus ends the hold.
                keyHold.HoldFlip(new Binding("Shift+K", "preview", PreviewFlips.Row, null, null), model);
                Require(keyHold.HeldKey == "K", fault, "a chord is not held by its last part");
                keyHold.Notification((int)Node.NotificationWMWindowFocusOut);
                Require(!model.Flipped && keyHold.HeldKey == null, fault, "a window that loses the focus keeps the flip held");
                // A hold that leaves the tree lets go.
                model.Flip(true); keyHold.HoldFlip(flipKey, model);
                host.RemoveChild(keyHold);
                Require(!model.Flipped && keyHold.HeldKey == null, fault, "a key hold that left the tree keeps the flip held");
            }
            finally
            {
                if (keyHold.GetParent() != null) host.RemoveChild(keyHold);
                keyHold.Free(); model.Flip(false);
            }
            // With both ends side by side there is nothing to flip: the control is off and says why.
            model.SetSide(PreviewSide.Both);
            Require(flips.FindChild(PreviewPanel.FlipName, true, false) is Button { Disabled: true } off && off.TooltipText.Contains(PreviewModel.FlipsNothing), fault,
                "with both ends shown the flip is not off with its reason");
        }
        finally
        {
            host.RemoveChild(plain); plain.Free(); host.RemoveChild(flips); flips.Free();
        }
    }

    // C13 (ADR-D03.20): the Inspector's View section holds one amount for each element class. An amount under 1 shows
    // beside the field's label as the state the scene draws, or as kept for a class the core does not draw, and the
    // label's tooltip explains it. An edit under Local leaves Global's layers; an amount set elsewhere shows in the
    // section; a press on the label resets it. The panel is the check's own, on layers of its own, and is taken away.
    private static void ClassAmountsInTheViewSection(ChromeFrame frame, string fault)
    {
        var layers = new Dictionary<string, FocusLayers>(StringComparer.Ordinal) { ["Global"] = new FocusLayers(), ["Local"] = new FocusLayers() };
        var inspector = new InspectorModel();
        var views = new ViewFields(inspector, ViewFields.Product.Concat(ClassOpacities.Fields).ToArray(), true,
            (view, id) => ClassOpacities.ClassOf(id) is { } layer ? layers[view].ClassOpacity(layer) : id == ViewFields.CellShrink || id == ViewFields.StickerShrink ? .8 : 0);
        ClassOpacities.Bind(views, view => layers[view]);
        var panel = new InspectorPanel(inspector, () => frame.Tokens, _ => { });
        frame.AddChild(panel);
        try
        {
            ValueField Of(string layer) => panel.Fields.Single(shown => GodotObject.IsInstanceValid(shown) && shown.Field.Id == ClassOpacities.Field(layer));
            foreach (var layer in FocusLayers.Layers)
            {
                ValueField shown = Of(layer.Id);
                Require(shown.Caption.Text == layer.Name + " opacity" && shown.Value.Text == "1.00" && shown.Caption.TooltipText.EndsWith(ClassOpacities.Tip, StringComparison.Ordinal), fault,
                    $"{layer.Id}'s amount does not open at 1 with its tooltip: {shown.Caption.Text}, {shown.Value.Text}");
            }
            string stickers = ClassOpacities.Field("stickers");
            Require(inspector.Set(stickers, .4) && Of("stickers").Caption.Text == "Stickers opacity · drawn dimmed" && Of("stickers").Value.Text == "0.40"
                && layers["Global"].ClassOpacity("stickers") == .4 && layers["Local"].ClassOpacity("stickers") == .4, fault,
                "an amount under Both does not reach both views and say what is drawn: " + Of("stickers").Caption.Text);
            Require(!layers["Global"].CanPick("stickers") && layers["Global"].SetPick("stickers") && !layers["Global"].CanPick("stickers"), fault, "a dimmed class is picked");
            Require(inspector.SetScope(ViewScope.Local) && inspector.Set(stickers, 0) && Of("stickers").Caption.Text == "Stickers opacity · drawn hidden"
                && layers["Local"].ClassOpacity("stickers") == 0 && layers["Global"].ClassOpacity("stickers") == .4, fault,
                "an amount under Local reaches Global, or does not say hidden: " + Of("stickers").Caption.Text);
            Require(inspector.Set(ClassOpacities.Field("cells"), .5) && Of("cells").Caption.Text == "Cells opacity · " + ClassOpacities.NotDrawn, fault,
                "a class the core does not draw says it is drawn: " + Of("cells").Caption.Text);
            // An amount set elsewhere (a Local plan's) shows in the section.
            layers["Local"].SetOpacity("axes", .25);
            Require(Of("axes").Value.Text == "0.25" && Of("axes").Caption.Text == "Axes opacity · " + ClassOpacities.NotDrawn, fault,
                "an amount set on Local's layers does not show in the section: " + Of("axes").Value.Text);
            // A press on the label resets the amount: full again, picked again, and nothing said.
            Of("stickers").Caption.EmitSignal(BaseButton.SignalName.Pressed);
            Require(layers["Local"].ClassOpacity("stickers") == 1 && Of("stickers").Caption.Text == "Stickers opacity" && Of("stickers").Value.Text == "1.00", fault,
                "the reset does not bring the amount back to 1: " + Of("stickers").Caption.Text);
            Require(layers["Local"].SetPick("stickers") && layers["Local"].CanPick("stickers"), fault, "a class back at 1 is not picked");
        }
        finally
        {
            frame.RemoveChild(panel); panel.QueueFree();
        }
    }

    // C11 (ADR-D03.15): the scripts shape Local through one plan. The sample entry sets the working orbit's plan
    // through the scripts' own queue; Local's frame then carries the plan's mark, which says what the plan sets, and
    // Global's carries none; the default plan takes the mark away. The frame is left as it was.
    private static void LocalPlanIsOneNamedPreset(ChromeFrame frame, string fault)
    {
        LabScripts scripts = LabFrame.ScriptsOf(frame); LabSolve solve = LabFrame.SolveOf(frame);
        Require(scripts.Plans is { AtDefault: true, Mark: null }, fault, "Look Lab's Local does not open in the default plan");
        LocalPlans plans = scripts.Plans!;
        (Control Chip, ViewMark Mark)[] Marked(ViewFrame view) =>
            view.Shown.Where(shown => shown.Mark.Glyph == LocalPlans.Glyph && shown.Mark.Words.StartsWith("plan: ", StringComparison.Ordinal)).ToArray();
        Require(Marked(frame.Local).Length == 0 && Marked(frame.Global).Length == 0, fault, "a view carries a plan's mark under the default plan");
        try
        {
            scripts.Start("script.layout.orbit_plan"); scripts.Drain();
            string orbit = OrbitAtlas.Name(solve.Demo.State.Orbit);
            Require(plans.Current.Name == "Orbit study" && plans.Current is { AutoFrame: false, Pending: false } && plans.Current.Orbit == orbit && !plans.AtDefault, fault,
                "the sample entry did not set the working orbit's plan: " + plans.Current.Name + ", " + plans.Current.Orbit);
            var local = Marked(frame.Local);
            Require(local.Length == 1 && local[0].Mark.Words == "plan: Orbit study" && Marked(frame.Global).Length == 0, fault,
                "the plan's mark is not on Local alone: " + local.Length + " on Local, " + Marked(frame.Global).Length + " on Global");
            Require(local[0].Mark.Tooltip.Contains("cells at 40%; axes at 20%; " + orbit + " highlighted", StringComparison.Ordinal), fault,
                "the mark's tooltip does not say what the plan sets: " + local[0].Mark.Tooltip);
            // The entry again keeps the one mark; the default plan takes it away.
            scripts.Start("script.layout.orbit_plan"); scripts.Drain();
            Require(Marked(frame.Local).Length == 1, fault, "the plan set again shows " + Marked(frame.Local).Length + " marks");
            Require(plans.Restore() == null && plans.AtDefault && Marked(frame.Local).Length == 0, fault, "the default plan left the plan's mark on Local");
        }
        finally { plans.Restore(); }
    }

    // C12 (ADR-D03.18, .19): the switcher on Local's border and the pick layer, on Look Lab's frame. The check stands
    // in for the host that offers the presets, as the shell does: it mounts the switcher and runs the rows it raises.
    // The switcher shows the present preset's name, lists the presets with the present one checked and a row that
    // cannot run off with its reason, and a choice runs the preset's row. A layer's own key changes the pick layer of
    // the view with focus: that view's mark in the slot pick.layer is the one mark that changes, its status line names
    // the layer, and the other view keeps its marks. No preset moves a pick layer. On a frame of its own, the slot's
    // mark is replaced in place, once for each change and never for the same layer.
    private static void PresetsAndThePickLayer(ChromeFrame frame, string fault)
    {
        LabScripts scripts = LabFrame.ScriptsOf(frame);
        LocalPlans plans = scripts.Plans!;
        Require(plans.AtDefault, fault, "Local is not in the default plan before the presets are called");
        var presets = new ViewPresets();
        presets.Give(ViewPresets.Local, () => ViewPresets.Plans(plans));
        var ran = new List<string>();
        var switcher = new PresetSwitcher(presets, ViewPresets.Local, "Local") { Unavailable = (command, argument) => command == LocalPlans.DefaultRow ? plans.RestoreReason(argument) : null };
        switcher.Command += (command, argument) =>
        {
            ran.Add(command);
            if (command == LocalPlans.DefaultRow) plans.Restore(); else { scripts.Start(command); scripts.Drain(); }
            presets.Refresh();
        };
        frame.Local.Tools.AddChild(switcher);
        static string[] Slot(ViewFrame view) => view.Shown.Where(shown => GodotObject.IsInstanceValid(shown.Chip) && shown.Chip.HasMeta("slot") && shown.Chip.GetMeta("slot").AsString() == PickLayer.Slot)
            .Select(shown => shown.Mark.Words).ToArray();
        static string[] Rest(ViewFrame view) => view.Shown.Where(shown => GodotObject.IsInstanceValid(shown.Chip) && !(shown.Chip.HasMeta("slot") && shown.Chip.GetMeta("slot").AsString() == PickLayer.Slot))
            .Select(shown => shown.Mark.Glyph + " " + shown.Mark.Words).ToArray();
        ViewFrame aimed = frame.Local.Focused ? frame.Local : frame.Global, other = frame.Local.Focused ? frame.Global : frame.Local;
        Require(Slot(aimed).Length == 1 && Slot(other).Length == 1, fault, $"the views do not each carry one pick-layer mark: {Slot(aimed).Length} and {Slot(other).Length}");
        string was = Slot(aimed)[0];
        var first = FocusLayers.Layers.First(layer => layer.Name.ToLowerInvariant() == was);
        var next = FocusLayers.Layers.First(layer => layer.Id != first.Id);
        try
        {
            // The switcher: the name, the list, the row that is off, and a choice.
            Require(switcher.Text == "preset: Default" && !switcher.Disabled, fault, "the switcher does not show the default plan: " + switcher.Text);
            switcher.Fill();
            Require(switcher.Menu.ItemCount == 2 && switcher.Menu.IsItemChecked(0) && !switcher.Menu.IsItemChecked(1), fault, "the list does not check the present preset alone");
            Require(switcher.Menu.IsItemDisabled(0) && switcher.Menu.GetItemTooltip(0) == RowGate.Prefix + LocalPlans.AlreadyDefault && !switcher.Menu.IsItemDisabled(1), fault,
                "the default plan's row is not off with its reason while Local has the default plan: " + switcher.Menu.GetItemTooltip(0));
            Require(!switcher.Choose(0) && ran.Count == 0, fault, "a preset whose row is off was raised");
            switcher.Menu.EmitSignal(PopupMenu.SignalName.IndexPressed, 1);
            Require(ran.SequenceEqual(new[] { LocalPlans.OrbitStudyRow }) && plans.Current.Name == LocalPlans.OrbitStudyName && switcher.Text == "preset: Orbit study", fault,
                "a choice did not run the preset's row: " + string.Join(", ", ran) + "; " + switcher.Text);
            switcher.Fill();
            Require(switcher.Menu.IsItemChecked(1) && !switcher.Menu.IsItemChecked(0) && !switcher.Menu.IsItemDisabled(0), fault, "the list does not follow the present preset");
            Require(Slot(aimed).SequenceEqual(new[] { was }) && Slot(other).Length == 1, fault, "a preset moved a pick layer's mark");

            // The radial menu holds the same presets by the same rows.
            RadialMenu menu = presets.Radial(ViewPresets.Local, "Local")!;
            Require(menu.Entries.Select(entry => entry.Command).SequenceEqual(new[] { LocalPlans.DefaultRow, LocalPlans.OrbitStudyRow }), fault, "the radial menu does not hold the presets' rows");

            // The layer's own key: one mark changes, in the view with focus, and its status line names the layer.
            string[] rest = Rest(aimed), otherSlot = Slot(other), otherRest = Rest(other);
            Require(frame.Press(PickLayer.KeyOf(next.Id)), fault, "the layer's key ran nothing");
            Require(Slot(aimed).SequenceEqual(new[] { next.Name.ToLowerInvariant() }) && Rest(aimed).SequenceEqual(rest), fault,
                "the layer's key did not change the one mark: " + string.Join(", ", Slot(aimed)) + " | " + string.Join(", ", Rest(aimed)));
            Require(Slot(other).SequenceEqual(otherSlot) && Rest(other).SequenceEqual(otherRest), fault, "the layer's key changed the other view's marks");
            // Look Lab's own host shows the mark alone: its status lines keep their words (the A5 sweep's word limits).
            Require(aimed.PickLayerWords == null && other.PickLayerWords == null && !aimed.Status.TooltipText.Contains("picks ", StringComparison.Ordinal), fault,
                "Look Lab's own status line names the pick layer: " + aimed.Status.TooltipText);
            int redraws = 0; void Count() => redraws++;
            aimed.MarksChanged += Count;
            frame.Press(PickLayer.KeyOf(next.Id));
            aimed.MarksChanged -= Count;
            Require(redraws == 0, fault, "the key of the present layer changed the marks");
            // The presets again, with another layer picked: neither moves it.
            Require(switcher.Choose(0) && plans.AtDefault && switcher.Choose(1), fault, "the presets did not run with another layer picked");
            Require(Slot(aimed).SequenceEqual(new[] { next.Name.ToLowerInvariant() }) && Slot(other).SequenceEqual(otherSlot), fault, "a preset moved a pick layer");

            // On a frame of its own: the slot's mark is replaced in place, once for each change.
            var own = new ViewFrame("Check", frame.Tokens); var layers = new FocusLayers();
            frame.AddChild(own);
            try
            {
                own.AddMark("mark.committed", "committed", "state.committed", "This view shows the committed state.");
                own.ShowPickLayer(layers);
                own.AddMark("mark.pending", "pending", "state.pending", "A mark after the slot.");
                int changes = 0; own.MarksChanged += () => changes++;
                own.ShowPickLayer(layers);
                Require(changes == 0, fault, "showing the same pick layer again changed the marks");
                layers.SetPick(next.Id == layers.Pick ? first.Id : next.Id);
                own.ShowPickLayer(layers);
                Require(changes == 1 && Slot(own).SequenceEqual(new[] { PickLayer.Mark(layers).Words }), fault, $"a change of the pick layer changed the marks {changes} times: " + string.Join(", ", Slot(own)));
                Require(own.Shown.Select(shown => shown.Mark.Words).SequenceEqual(new[] { "committed", PickLayer.Mark(layers).Words, "pending" }) && own.Shown[1].Chip.GetIndex() == 1, fault,
                    "the slot's mark did not keep its place: " + string.Join(", ", own.Shown.Select(shown => shown.Mark.Words)));
                // Where the host asks, as the shell does, the status line names the layer, and the marks stay as they are.
                Require(own.PickLayerWords == null, fault, "a frame whose host did not ask names the pick layer: " + own.PickLayerWords);
                own.ShowPickLayer(layers, named: true);
                Require(changes == 1 && own.PickLayerWords == "picks " + PickLayer.Mark(layers).Words && own.Status.Text.Contains(own.PickLayerWords, StringComparison.Ordinal)
                    && own.Status.TooltipText.Contains(own.PickLayerWords, StringComparison.Ordinal), fault, "the status line does not name the pick layer where the host asks: " + own.Status.TooltipText);
            }
            finally { frame.RemoveChild(own); own.Free(); }
        }
        finally
        {
            if (Slot(aimed).FirstOrDefault() != was) frame.Press(PickLayer.KeyOf(first.Id));
            plans.Restore();
            frame.Local.Tools.RemoveChild(switcher); switcher.Free();
        }
    }

    // C10 (ADR-D03.24, .25): a main view draws the state arrow once its host describes the view, by the case of the
    // view's own two points; Look Lab describes none and draws none. The check describes Global with two points of its
    // own, reads what the layer draws for each case, and leaves the frame as it was.
    private static void StateArrowFollowsTheCase(ChromeFrame frame, string fault)
    {
        LabSolve solve = LabFrame.SolveOf(frame);
        Require(solve.GlobalArrow is { Visible: false } && solve.LocalArrow is { Visible: false }, fault, "Look Lab has no arrow layers, or shows one");
        ArrowLayer global = solve.GlobalArrow!;
        Require(global.Shown() == null && global.MouseFilter == Control.MouseFilterEnum.Ignore && global.GetChildCount() == 0, fault, "the arrow layer draws with no view described, takes the mouse or holds a child");
        Require(solve.GlobalBlocks!.GetIndex() < global.GetIndex() && global.GetIndex() < solve.GlobalAnchors!.GetIndex(), fault, "the arrow layer is not over the block map and under the anchors");
        SolvingState state = solve.Demo.State;
        Require(state.Target is int && state.WantedAt is int && state.WantedAt != state.Target && state.Problems().Count == 0 && !solve.Strip.Undefined, fault,
            "the sample tuple is not a valid tuple with the Wanted piece away from the Target");
        // The check runs before the frame's first layout, when the layer has no size yet: it is given one for the
        // check, off its anchors, and put back on them afterwards.
        bool sized = global.Size.X > 0 && global.Size.Y > 0;
        if (!sized) { global.SetAnchorsPreset(Control.LayoutPreset.TopLeft); global.Size = new Vector2(800, 600); }
        float min = ArrowLayer.MinLength(frame.Tokens);
        Require(min > 0 && min * 4 < global.Size.X, fault, $"L_min is {min} px in a layer {global.Size.X} px wide");
        SeenPoint wanted = new(PlaceKind.Placed, .25, .5, 5), target = new(PlaceKind.Placed, .75, .5, 5);
        string chart = "chain";
        solve.DrawArrows(new LabSolve.ArrowView((orbit, position) => position == state.Target ? target : position == state.WantedAt ? wanted : SeenPoint.None, () => chart), null);
        try
        {
            Require(global.Visible && !solve.LocalArrow!.Visible, fault, "describing Global did not show Global's arrow alone");
            // (b) Apart: the arrow from the Wanted piece's place to the Target, drawn as derived under Home.
            Require(global.Shown() is { Case: ArrowCase.Apart, Mark: null } apart && apart.Tail == (.25, .5) && apart.Head == (.75, .5) && apart.Derived == state.WantedDerived, fault,
                "two ends apart do not draw the arrow: " + global.Shown());
            // (c) Overlapping: under L_min, the overlap mark at the Target, signed toward where the Target is nearer.
            target = new SeenPoint(PlaceKind.Placed, .25 + min * .5 / global.Size.X, .5, 4);
            Require(global.Shown() is { Case: ArrowCase.Overlapping, Mark: StateArrow.OverlapToward, HasArrow: false } over && over.MarkAt == (target.X, target.Y), fault,
                "two ends under L_min do not draw the overlap mark: " + global.Shown());
            // The band: a little over L_min the view stays in (c), and a change of chart clears that memory.
            target = new SeenPoint(PlaceKind.Placed, .25 + min * 1.1 / global.Size.X, .5, 5);
            Require(global.Shown() is { Case: ArrowCase.Overlapping, Mark: StateArrow.OverlapUnsigned }, fault, "inside the band the view left (c): " + global.Shown());
            chart = "rings";
            Require(global.Shown() is { Case: ArrowCase.Apart }, fault, "a change of chart kept the memory of (c): " + global.Shown());
            // (d) One end outside the pane: the arrow runs to the edge, and the outside end carries the directed mark.
            target = new SeenPoint(PlaceKind.Outside, 1.5, .5, 5);
            Require(global.Shown() is { Case: ArrowCase.OutsidePane, Mark: StateArrow.OutsideDirected } off && off.Tail == (.25, .5) && off.Head == (1, .5) && off.MarkAt == off.Head, fault,
                "an end outside the pane: " + global.Shown());
            // (e) One end with no projection: the undirected mark at the placed end, and no arrow.
            target = SeenPoint.None;
            Require(global.Shown() is { Case: ArrowCase.NoProjection, Mark: StateArrow.OutsideUndirected, HasArrow: false } lost && lost.MarkAt == (.25, .5), fault,
                "an end with no projection: " + global.Shown());
            // Where the strip shows numeral.undefined, nothing is drawn.
            target = new SeenPoint(PlaceKind.Placed, .75, .5, 5);
            solve.Strip.SetUndefined(true);
            Require(global.Shown() is { Case: ArrowCase.NoRelation, Mark: null, HasArrow: false }, fault, "the strip shows undefined numerals and the arrow is drawn: " + global.Shown());
            solve.Strip.SetUndefined(false);
            Require(global.Shown() is { Case: ArrowCase.Apart }, fault, "the arrow did not come back with the numerals");
        }
        finally
        {
            solve.Strip.SetUndefined(false); solve.DrawArrows(null, null);
            if (!sized) global.SetAnchorsAndOffsetsPreset(Control.LayoutPreset.FullRect);
        }
        Require(!global.Visible && global.Shown() == null, fault, "the arrow stays after the view's description is taken away");

        // A layer whose view draws in a part of it places the arrow in that part, as Local's does in its opening.
        var holder = new Control { Size = new Vector2(400, 300) };
        var layer = new ArrowLayer(() => frame.Tokens, () => new ArrowDrawing(ArrowCase.Apart, (0, 0), (1, 1), null, null, false), () => new Rect2(100, 75, 200, 150));
        holder.AddChild(layer); frame.AddChild(holder);
        try
        {
            layer.SetAnchorsPreset(Control.LayoutPreset.TopLeft); layer.Size = holder.Size;
            Require(layer.Shown() is { } inside && inside.Tail == (.25, .25) && inside.Head == (.75, .75), fault, "an arrow in a part of its layer: " + layer.Shown());
        }
        finally { frame.RemoveChild(holder); holder.Free(); }
    }

    // C4 (D03-F-13, D03-S-16, D03-F-20 part): a free pane's head repeats the frame-wide marks Global shows (Explore, the
    // practice copy, non-standard colours), by their slot, and no other mark; it draws them with the views' own mark
    // control and words. The check removes the marks it added.
    private static void PaneMarksRepeatGlobalsFrameWideMarks(ChromeFrame frame, string fault)
    {
        ViewFrame global = frame.Global;
        Control explore = global.AddMark("follow.pause", "explore: commits paused", "severity.warning", "Explore state: commits are paused.");
        explore.SetMeta("slot", ExploreState.Slot);
        Control practice = global.AddMark(PracticeMark.Slot, "practice copy", PracticeMark.Slot, "This is a practice copy.");
        practice.SetMeta("slot", PracticeMark.Slot);
        Control committed = global.AddMark("mark.committed", "committed", "state.committed", "This view shows the committed state.");
        try
        {
            var words = frame.PaneMarks().Select(mark => mark.Words).ToArray();
            Require(words.Contains("explore: commits paused") && words.Contains("practice copy"), fault,
                "a free pane's head lacks a frame-wide mark: " + string.Join(", ", words));
            Require(!words.Contains("committed"), fault, "a free pane's head repeats a mark that is not frame-wide");
            Require(Array.IndexOf(words, "explore: commits paused") < Array.IndexOf(words, "practice copy"), fault,
                "a free pane's head does not keep Global's order");
            PanelContainer chip = ViewFrame.MarkChip(frame.Tokens, true, frame.PaneMarks().First(mark => mark.Words == "practice copy"));
            bool spelled = chip.FindChildren("*", "Label", true, false).OfType<Label>().Any(label => label.Text == "practice copy");
            chip.Free();
            Require(spelled, fault, "the pane head's mark does not show the view mark's words");
        }
        finally
        {
            foreach (Control chip in new[] { explore, practice, committed }) chip.QueueFree();
        }
        Require(!frame.PaneMarks().Any(mark => mark.Words is "explore: commits paused" or "practice copy"), fault,
            "a removed mark stays on the free panes' heads");
    }

    // C17 (ADR-D03.10), the record's Look Lab check of the panel states' two axes. A box of a host with one axis keeps
    // the tree it had. With two axes: empty, loading and error draw whole on the plate (the glyph, the word, the
    // reason and the action), each under its slot; stale keeps the content in view and in use under the stripes; busy
    // draws nothing in the box. On the frame's own tab a busy panel carries the ring and Cancel, the armed stop closes
    // the ring under its own slot, and Cancel asks the host. The frame is left with one axis and its tabs as they were.
    private static void APanelsPlateStripesAndRing(Node host, ChromeFrame frame, string fault)
    {
        var oneAxis = new PanelStates(); var body = new Label { Name = "Body", Text = "content" };
        var plain = new PanelStateBox("check.one", body, oneAxis, () => frame.Tokens);
        var states = new PanelStates { TwoAxes = true }; var content = new Button { Name = "Body", Text = "content" };
        var box = new PanelStateBox("check.two", content, states, () => frame.Tokens);
        host.AddChild(plain); host.AddChild(box);
        try
        {
            oneAxis.Set(plain.Id, PanelCondition.Stale, "older than r 12"); oneAxis.Set(plain.Id, PanelCondition.Busy, "a run works here");
            Require(body.GetParent() == plain && plain.FindChild("PanelStateContent", true, false) == null && plain.FindChild("PanelPlate", true, false) == null
                && plain.GetNode<Control>("PanelStateBanner").Visible && body.Visible, fault, "a box with one axis does not keep its tree and its busy banner");
            oneAxis.Set(plain.Id, PanelCondition.Empty, "nothing here yet");
            Require(plain.GetNode<Control>("PanelStateBanner").Visible && plain.GetNode<Control>("PanelStatePlace").Visible && !plain.GetNode<Control>("PanelStatePlace").HasMeta("slot"),
                fault, "a box with one axis draws the plate of two");

            Control place = box.GetNode<Control>("PanelStatePlace"), banner = box.GetNode<Control>("PanelStateBanner");
            Control layer = box.GetNode<Control>("PanelStateContent"), stripes = layer.GetNode<Control>("PanelStale");
            Require(content.GetParent() == layer && layer.Visible && !stripes.Visible && !place.Visible && !banner.Visible, fault, "a ready box with two axes shows a state");
            Control plate = (Control)place.FindChild("PanelPlate", true, false); Label word = (Label)plate.FindChild("PanelPlateWord", true, false);
            Button action = plate.GetNode<Button>("PanelPlateAction"); Label reason = plate.GetChild<Label>(1);
            var asked = new List<string>(); states.Asked += (id, what) => asked.Add(id + ":" + what);
            foreach (PanelCondition condition in new[] { PanelCondition.Empty, PanelCondition.Loading, PanelCondition.Error })
            {
                states.Set(box.Id, condition, PanelStates.Example(condition));
                Require(place.Visible && !layer.Visible && !banner.Visible && (string)place.GetMeta("slot") == PanelStateBox.PlateSlot + PanelStates.Id(condition), fault,
                    condition + " does not take the content's place on the plate, under its slot");
                Require(word.Text == PanelStates.Word(condition) && reason.Text == PanelStates.Example(condition) && action.Visible == (condition == PanelCondition.Error), fault,
                    condition + ": the plate does not say the word, the reason and the action");
            }
            Require(action.Text == "Retry" && action.FocusMode != Control.FocusModeEnum.None, fault, "the error plate's action is not Retry, or takes no keyboard focus");
            action.EmitSignal(BaseButton.SignalName.Pressed);
            Require(asked.SequenceEqual(new[] { box.Id + ":retry" }), fault, "the plate's action did not ask for a retry");
            // Stale: the content stays in view and whole, the stripes lie over it and take no input, the line says why.
            states.Set(box.Id, PanelCondition.Stale, "older than r 12");
            Require(layer.Visible && content.Visible && content.Modulate.A == 1 && stripes.Visible && banner.Visible && !place.Visible, fault, "a stale box does not keep its content in view under the stripes");
            Require((string)stripes.GetMeta("slot") == StaleStripes.Slot && stripes.MouseFilter == Control.MouseFilterEnum.Ignore && stripes.GetIndex() > content.GetIndex(), fault,
                "the stripes are not over the content, or take its input");
            Require(StaleStripes.Count(280, 140) == 30 && StaleStripes.Count(0, 140) == 0 && StaleStripes.Count(280, 0) == 0, fault, "the stripes' count");
            // Busy is the tab's: the box shows the same with it.
            states.SetBusy(box.Id, "a run works here");
            Require(layer.Visible && stripes.Visible && banner.Visible && !place.Visible && box.Condition == PanelCondition.Stale, fault, "busy changed what a stale box shows");
            states.Set(box.Id, PanelCondition.Ready);
            Require(layer.Visible && !stripes.Visible && !banner.Visible && !place.Visible, fault, "a ready and busy box shows a state");
        }
        finally { host.RemoveChild(plain); plain.Free(); host.RemoveChild(box); box.Free(); }

        // The tab of one of the frame's own dock panels. A frame that waits to be laid out shows a change then, so
        // the check starts from a frame that is laid out.
        PanelStates own = frame.PanelStates; frame.Flush();
        string id = own.Known.First(known => frame.DockTab(known) != null); Button tab = frame.DockTab(id)!; string title = tab.TooltipText;
        Node beside = tab.GetParent(); int children = beside.GetChildCount(); var said = new List<string>();
        Action<string, string> listen = (panel, what) => { if (what == PanelStates.Cancel) said.Add(panel); };
        Require(!own.TwoAxes && tab.GetNodeOrNull(PanelRing.RingName) == null, fault, "Look Lab's own frame starts with two axes, or a ring");
        own.Asked += listen; own.TwoAxes = true;
        try
        {
            own.SetBusy(id, "a run works here", 7);
            Control? ring = tab.GetNodeOrNull<Control>(PanelRing.RingName); Button? cancel = beside.GetNodeOrNull<Button>(PanelTabs.CancelName(id));
            Require(ring != null && (string)ring.GetMeta("slot") == PanelRing.BusySlot && ring.MouseFilter == Control.MouseFilterEnum.Ignore, fault, "a busy panel's tab carries no ring under its slot");
            Require(cancel != null && cancel.GetIndex() == tab.GetIndex() + 1 && cancel.FocusMode == Control.FocusModeEnum.All && cancel.TooltipText.Contains("a run works here", StringComparison.Ordinal), fault,
                "Cancel is not beside the busy panel's tab, takes no keyboard focus or does not say what it stops");
            Require(tab.TooltipText == PanelTabs.Tip(title, new PanelBusy("a run works here", 7), false) && tab.TooltipText.Contains("Busy: a run works here", StringComparison.Ordinal), fault,
                "the busy tab does not say what works there");
            own.ArmedJob = 7; ring = tab.GetNodeOrNull<Control>(PanelRing.RingName);
            Require(ring != null && (string)ring.GetMeta("slot") == PanelRing.ArmedSlot && tab.GetChildren().Count(child => child.Name == PanelRing.RingName) == 1
                && tab.TooltipText.Contains("Armed: Esc again stops it", StringComparison.Ordinal), fault, "the armed stop does not close the ring, once, under its own slot");
            // The Cancel that stands is the same button through the arm and its letting go: a press on Cancel lets
            // the arm go before the button sees the release, and a button made anew between the two stops nothing.
            Require(ReferenceEquals(beside.GetNodeOrNull<Button>(PanelTabs.CancelName(id)), cancel), fault, "arming the stop made Cancel anew");
            own.ArmedJob = null;
            Require(ReferenceEquals(beside.GetNodeOrNull<Button>(PanelTabs.CancelName(id)), cancel) && beside.GetChildCount() == children + 1, fault, "letting the arm go made Cancel anew, or doubled it");
            own.SetBusy(id, "another run works here", 8);
            Require(ReferenceEquals(beside.GetNodeOrNull<Button>(PanelTabs.CancelName(id)), cancel) && cancel!.TooltipText.Contains("another run works here", StringComparison.Ordinal), fault,
                "the standing Cancel does not say what it stops now");
            own.SetBusy(id, "a run works here", 7); own.ArmedJob = 7;
            // A layout that is built again keeps the ring and one Cancel.
            frame.Model.SetFocusMode(true); frame.Flush(); frame.Model.SetFocusMode(false); frame.Flush();
            tab = frame.DockTab(id)!; beside = tab.GetParent();
            Require(tab.GetNodeOrNull(PanelRing.RingName) != null && beside.GetChildCount() == children + 1, fault, "a frame laid out again lost the ring, or doubled Cancel");
            beside.GetNode<Button>(PanelTabs.CancelName(id)).EmitSignal(BaseButton.SignalName.Pressed);
            Require(said.SequenceEqual(new[] { id }), fault, "Cancel beside the tab did not ask the host");
            own.SetBusy(id, null); own.ArmedJob = null;
            Require(tab.GetNodeOrNull(PanelRing.RingName) == null && beside.GetNodeOrNull(PanelTabs.CancelName(id)) == null && beside.GetChildCount() == children && tab.TooltipText == title, fault,
                "an idle panel's tab keeps the ring, Cancel or the busy words");
        }
        finally { own.SetBusy(id, null); own.ArmedJob = null; own.TwoAxes = false; own.Asked -= listen; }
        GD.Print("LOOKLAB_D03_PANEL_AXES plates=3 tab=" + id);
    }

    // C18 (ADR-D03.3), the record's Look Lab check of the pane drag. With the drag off, as Look Lab's own host has
    // it, a press that moves on a tab starts nothing and no layer is made. With it on: a press that moves past the
    // threshold starts a drag of the tab's pane; over a pane the layer names the zone under the pointer and says where
    // the pane would go; over a zone the model would refuse it says "Not here" with the model's reason while the frame
    // is unchanged and has said nothing; a release there changes nothing and the frame says that reason; Escape lets
    // the drag go; a release on a zone the model takes makes the drop; the shown tab of a group can leave its own
    // group. The check runs before the frame is laid out, so it gives the targets' rectangles itself. The frame is
    // left with its arrangement and the drag off.
    private static void APaneDragDrawsItsDropZones(ChromeFrame frame, string fault)
    {
        string stored = frame.Model.Store(); bool drags = frame.PaneDrags;
        var first = new Label { Text = "a" }; var second = new Label { Text = "b" };
        frame.AddPane("check.a", "Check A", first); frame.AddPane("check.b", "Check B", second);
        Button Tab(string pane) => frame.FindChildren("*", "Button", true, false).OfType<Button>().First(button => button.HasMeta("pane") && (string)button.GetMeta("pane") == pane);
        void Press(Control on, Vector2 at) => on.EmitSignal(Control.SignalName.GuiInput, new InputEventMouseButton { ButtonIndex = MouseButton.Left, Pressed = true, GlobalPosition = at, Position = at });
        void Drag(Control on, Vector2 to) => on.EmitSignal(Control.SignalName.GuiInput, new InputEventMouseMotion { GlobalPosition = to, Position = to, ButtonMask = MouseButtonMask.Left });
        try
        {
            Require(frame.Model.Drop("check.a", FrameModel.Pair, DropZone.Right), fault, "the check's pane did not open beside the pair");
            frame.PaneDrags = false; frame.Flush();
            Press(Tab("check.a"), new Vector2(900, 20)); Drag(Tab("check.a"), new Vector2(700, 300));
            Require(frame.FindChild(PaneDragLayer.LayerName, false, false) == null, fault, "with the drag off a press that moves on a tab made the drag's layer");
            frame.PaneDrags = true; frame.Flush();
            PaneDragLayer layer = frame.PaneDrag;
            // The pair fills the left of this window and the pane's group the right.
            Rect2 pairAt = new(0, 40, 800, 600), groupAt = new(800, 40, 400, 600);
            layer.RectOf = over => over.Name == "MainPair" || over.FindChild("MainPair", true, false) != null ? pairAt : groupAt;
            void Point(Vector2 at) => layer._Input(new InputEventMouseMotion { GlobalPosition = at, Position = at, ButtonMask = MouseButtonMask.Left });
            void Release() => layer._Input(new InputEventMouseButton { ButtonIndex = MouseButton.Left, Pressed = false });
            void Start(string pane)
            {
                Button tab = Tab(pane);
                Press(tab, new Vector2(900, 20)); Drag(tab, new Vector2(900 + PaneDragLayer.Threshold / 2, 20));
                Require(layer.Pane == null && !layer.Visible, fault, "a press that moves less than the threshold started a drag");
                Drag(tab, new Vector2(900 + PaneDragLayer.Threshold + 1, 20));
                Require(layer.Pane == pane && layer.Visible, fault, "a press that moves past the threshold did not start a drag of the tab's pane");
            }
            string shape = PaneMoves.Describe(frame.Model.Centre);
            Start("check.a");
            Point(new Vector2(60, 300));
            Require(layer.Target == FrameModel.Pair && layer.Zone == DropZone.Left && layer.Reason == null && layer.HintShown && layer.Hint == "Check A: left of the views", fault,
                "the pair's left zone is not named with where the pane would go: " + layer.Hint);
            Point(new Vector2(400, 340));
            Require(layer.Zone == DropZone.Tab && layer.Reason == "a tab here would hide the Global and Local views; drop beside the pair instead" && layer.Hint == PaneDrops.Invalid + layer.Reason, fault,
                "a tab on the pair is not shown as refused, with the model's reason, before the release");
            Require(PaneMoves.Describe(frame.Model.Centre) == shape && frame.Model.Refusal == null, fault, "the hint of a refused zone changed the frame, or the frame spoke before the release");
            Point(new Vector2(1000, 340));
            Require(layer.Target == "check.a" && layer.Reason == "a pane cannot be dropped on itself", fault, "a pane over its own group, alone there, is not refused");
            Point(new Vector2(-20, -20));
            Require(layer.Target == null && layer.Zone == null && !layer.HintShown, fault, "outside every pane the drag still names a zone");
            // A release on a refused zone: nothing changes and the frame says the reason, as a refused drop always did.
            Point(new Vector2(400, 340)); Release();
            Require(layer.Pane == null && !layer.Visible && PaneMoves.Describe(frame.Model.Centre) == shape, fault, "a release on a refused zone changed the frame, or the drag stayed");
            Require(frame.Model.Refusal == "a tab here would hide the Global and Local views; drop beside the pair instead", fault, "the frame does not say why the drop was refused");
            // Escape lets the drag go.
            Start("check.a"); Point(new Vector2(60, 300));
            layer._Input(new InputEventKey { Keycode = Godot.Key.Escape, Pressed = true });
            Require(layer.Pane == null && !layer.Visible && PaneMoves.Describe(frame.Model.Centre) == shape, fault, "Escape did not let the drag go, or the frame changed");
            // A release on a zone the model takes makes the drop.
            Start("check.a"); Point(new Vector2(400, 60)); Release();
            Require(PaneMoves.Describe(frame.Model.Centre) == "[check.a / pair]" && frame.Model.Refusal == null, fault, "a release on the pair's top zone did not put the pane above it: " + PaneMoves.Describe(frame.Model.Centre));
            // The shown tab of a group can leave its own group: its drop there is made on the group's other tab.
            Require(frame.Model.Drop("check.b", "check.a", DropZone.Tab), fault, "the second pane did not open as a tab"); frame.Flush();
            layer.RectOf = over => over.Name == "MainPair" || over.FindChild("MainPair", true, false) != null ? new Rect2(0, 340, 1200, 300) : new Rect2(0, 40, 1200, 300);
            Start("check.b"); Point(new Vector2(1150, 150));
            Require(layer.Target == "check.a" && layer.Zone == DropZone.Right && layer.Reason == null && layer.Hint == "Check B: right of Check A", fault, "the shown tab cannot leave its own group: " + layer.Hint);
            Release();
            Require(PaneMoves.Describe(frame.Model.Centre) == "[[check.a | check.b] / pair]", fault, "the tab did not leave its group to the right: " + PaneMoves.Describe(frame.Model.Centre));
            GD.Print("LOOKLAB_D03_PANE_DRAG drops=2 refused=1");
        }
        finally
        {
            if (frame.FindChild(PaneDragLayer.LayerName, false, false) != null) { frame.PaneDrag.End(false); frame.PaneDrag.RectOf = over => over.GetGlobalRect(); }
            frame.RemovePane("check.a"); frame.RemovePane("check.b"); first.Free(); second.Free();
            frame.Model.Apply(stored); frame.PaneDrags = drags; frame.Flush();
        }
    }

    // C19 (ADR-D03.4, .5), the record's Look Lab check of what a layout keeps. Look Lab's own host keeps no layouts:
    // its bar offers no "Save as" and no switch, and selecting a layout again restores its preset, as it always did.
    // With a LayoutKeeps on the frame: a press on the tab of the layout in use changes nothing; another layout opens
    // at its preset and the first shows its edits again; nothing was written; "Save as" opens a name field in place,
    // refuses a preset's name with the reason and writes a named layout, whose tab follows the presets and is the one
    // in use; the layout that was left still has its edits, and Reset restores its preset; the session's layout takes
    // effect when its layout first opens, with one notice, and not a second time; the switch turns it off and says
    // so; Escape lets go of the name field. The frame is left with its arrangement and without a LayoutKeeps.
    private static void ALayoutKeepsItsArrangement(ChromeFrame frame, string fault)
    {
        string stored = frame.Model.Store(), layout = frame.Workspace; bool rearranged = frame.WorkspaceModified; LayoutKeeps? before = frame.Keeps;
        Button? Named(string name) => frame.FindChild(name, true, false) as Button;
        LineEdit? Field() => frame.FindChild(ChromeFrame.SaveNameField, true, false) as LineEdit;
        void Press(string id)
        {
            Button? tab = frame.FindChildren("*", "Button", true, false).OfType<Button>().FirstOrDefault(button => button.HasMeta("workspace") && (string)button.GetMeta("workspace") == id);
            // The Gallery has a tab only while it is shown; its row selects it.
            if (tab == null) Require(frame.SelectWorkspace(id), fault, "no layout is named " + id); else tab.EmitSignal(BaseButton.SignalName.Pressed);
            frame.Flush();
        }
        void Push(string name) { Named(name)!.EmitSignal(BaseButton.SignalName.Pressed); frame.Flush(); }
        try
        {
            Require(before == null, fault, "Look Lab's own frame keeps layouts");
            frame.SelectWorkspace("solve"); frame.Model.SetPairArrangement("stacked", .3); frame.Flush();
            Require(frame.WorkspaceModified && Named("WorkspaceReset") != null && Named(ChromeFrame.SaveAsButton) == null && Named(ChromeFrame.SessionSwitch) == null, fault,
                "a frame that keeps no layouts offers Save as or the session's switch");
            Press("solve");
            Require(!frame.WorkspaceModified && frame.Model.PairArrangement == "side", fault, "a frame that keeps no layouts does not restore the preset when its layout is selected again");

            var keeps = new LayoutKeeps(); frame.Keeps = keeps;
            Require(keeps.SetSession(LayoutKeeps.SampleLayout, LayoutKeeps.SampleSession(frame.Workspaces)!) == null, fault, "the sample session's layout is refused");
            frame.Model.SetPairArrangement("stacked", .3); frame.Flush();
            string edited = frame.Model.Store();
            Require(Named("WorkspaceReset") != null && Named(ChromeFrame.SaveAsButton) != null && Named(ChromeFrame.SessionSwitch) is { ButtonPressed: true }, fault,
                "a rearranged layout does not offer Reset and Save as, or the switch is not shown on");
            Press("solve");
            Require(frame.Workspace == "solve" && frame.Model.Store() == edited && frame.WorkspaceModified, fault, "a press on the tab of the layout in use changed its arrangement");
            Press("script");
            Require(frame.Workspace == "script" && !frame.WorkspaceModified && frame.Model.PairArrangement == "side" && Named(ChromeFrame.SaveAsButton) == null, fault, "another layout does not open at its preset");
            Press("solve");
            Require(frame.Workspace == "solve" && frame.Model.Store() == edited && frame.WorkspaceModified, fault, "the layout that was left lost its arrangement");
            Require(keeps.Writes == 0 && keeps.Saved.Count == 0, fault, "an edit was saved by itself");

            // Save as: the name is typed in place.
            Push(ChromeFrame.SaveAsButton);
            Require(Field() != null && Named(ChromeFrame.SaveAsButton) == null, fault, "Save as does not open its name field in place");
            Field()!.EmitSignal(LineEdit.SignalName.TextSubmitted, "Solve"); frame.Flush();
            Require(keeps.Writes == 0 && frame.Workspace == "solve" && frame.MessageWarns && frame.Message == "Solve is a preset's name; a saved layout takes another" && Field() != null, fault,
                "a preset's name is not refused with its reason: " + frame.Message);
            Field()!.EmitSignal(LineEdit.SignalName.TextSubmitted, "Blocks"); frame.Flush();
            Require(frame.Workspace == "user:Blocks" && !frame.WorkspaceModified && keeps.Writes == 1 && frame.Message == "Saved as the layout Blocks" && frame.Model.Store() == edited, fault,
                "Save as did not write the named layout and show it: " + frame.Message);
            Require(Named(ChromeFrame.SavedTab("Blocks")) is { ButtonPressed: true, Text: "Blocks" } && Field() == null && Named(ChromeFrame.SaveAsButton) == null && Named("WorkspaceReset") == null, fault,
                "the saved layout has no tab of its own in use, or the bar still offers Save as");
            Require(frame.WorkspaceName("user:Blocks") == "Blocks" && frame.HasWorkspace("user:Blocks") && !frame.HasWorkspace("user:none"), fault, "the saved layout is not a layout of the frame");
            // The layout that was left keeps its edits, and Reset alone restores its preset.
            Press("solve");
            Require(frame.Model.Store() == edited && frame.WorkspaceModified && frame.ResetReason(null) == null, fault, "the layout Save as left lost its edits");
            Push("WorkspaceReset");
            Require(!frame.WorkspaceModified && frame.Model.PairArrangement == "side" && Named("WorkspaceReset") == null && frame.ResetReason(null) == "Solve is at its preset already", fault,
                "Reset does not restore the preset");
            Press("user:Blocks");
            Require(frame.Workspace == "user:Blocks" && frame.Model.Store() == edited && !frame.WorkspaceModified, fault, "the saved layout does not open as it was saved");

            // The session's layout: once, with one notice.
            int said = frame.Said;
            Press(LayoutKeeps.SampleLayout);
            Require(frame.Workspace == "gallery" && frame.WorkspaceModified && frame.Said == said + 1 && frame.Message == LayoutKeeps.SessionNotice("Gallery") && !frame.MessageWarns, fault,
                "the session's layout did not take effect with one notice: " + frame.Message);
            string held = frame.Model.Store();
            Press("solve"); Press(LayoutKeeps.SampleLayout);
            Require(frame.Said == said + 1 && frame.Model.Store() == held, fault, "the session's layout was said twice, or its arrangement was lost");
            Push(ChromeFrame.SessionSwitch);
            Require(!keeps.LoadSession && Named(ChromeFrame.SessionSwitch) is { ButtonPressed: false } && frame.Message == "Load the session's layout: off; a layout opens at its own arrangement", fault,
                "the switch does not turn the session's layout off and say so: " + frame.Message);
            // Escape lets go of the name field, and nothing is written.
            Push(ChromeFrame.SaveAsButton);
            Require(Field() != null, fault, "Save as does not open its name field a second time");
            Field()!.EmitSignal(Control.SignalName.GuiInput, new InputEventKey { Keycode = Godot.Key.Escape, Pressed = true }); frame.Flush();
            Require(Field() == null && Named(ChromeFrame.SaveAsButton) != null && keeps.Writes == 1, fault, "Escape does not let go of the name field");
            GD.Print("LOOKLAB_D03_LAYOUT_KEEPS saved=" + keeps.Saved.Count + " writes=" + keeps.Writes + " session=1");
        }
        finally
        {
            frame.Keeps = before; frame.SelectWorkspace(layout); frame.Model.Apply(stored);
            if (!rearranged) frame.MarkBaseline();
            frame.Flush();
        }
    }

    // C20 (ADR-D03.6), the record's Look Lab check of a prepared layout. Look Lab's own host holds no layout previews
    // and its bar has no chip. With a LayoutPreviews on the frame: a prepared layout is a chip in the top bar and
    // the frame has not moved; the chip opens the schematic, with a box for each main view and each pane the layout
    // shows and the line of what it would close; closing the sheet leaves the chip; after a layout change the chip
    // and the sheet say stale and Enter applies nothing; Delete dismisses; a layout that opens a pane outlines its
    // box, and Enter applies it; a layout that closes a pane names it with a cross, and Apply closes it. The frame
    // is left with its arrangement and without previews.
    private static void APreparedLayoutIsAChipWithItsSchematic(ChromeFrame frame, string fault)
    {
        string stored = frame.Model.Store(); LayoutPreviews? before = frame.Previews; LayoutPreviews? made = null;
        var content = new Label { Text = "p" }; frame.AddPane("check.p", "Check P", content);
        Button? Named(string name) => frame.FindChild(name, true, false) as Button;
        PanelContainer[] Cells(LayoutPreviewSheet from) => from.FindChild(LayoutPreviewSheet.SchematicName, true, false).GetChildren().OfType<PanelContainer>().ToArray();
        string Closes(LayoutPreviewSheet from) => string.Join(" ", from.FindChild(LayoutPreviewSheet.ClosesName, true, false).GetChildren().OfType<Label>().Select(label => label.HasMeta("icon") ? "x" : label.Text));
        try
        {
            Require(before == null && Named(ChromeFrame.PreviewChip) == null, fault, "Look Lab's own frame holds layout previews");
            LayoutPreviews previews = made = new LayoutPreviews(frame.Model); frame.Previews = previews; frame.Flush();
            Require(Named(ChromeFrame.PreviewChip) == null && !frame.OpenLayoutPreview(), fault, "a chip shows, or a sheet opens, with no layout prepared");
            string shown = frame.Model.Store(), other = frame.Model.PairArrangement == "side" ? "stacked" : "side";
            Require(previews.Prepare("layout.stacked", "Stacked", "layout.6cs", arranged => arranged.SetPairArrangement(other, .5)) == null, fault, "the layout was not prepared");
            frame.Flush();
            Require(Named(ChromeFrame.PreviewChip) is { Text: "Layout: Stacked" } chip && !(bool)chip.GetMeta("stale") && frame.Model.Store() == shown, fault, "a prepared layout is not a chip in the top bar, or the frame moved");
            Named(ChromeFrame.PreviewChip)!.EmitSignal(BaseButton.SignalName.Pressed);
            LayoutPreviewSheet sheet = frame.PreviewSheet!;
            Require(sheet is { IsOpen: true } && ReferenceEquals(frame.OpenOverlay, sheet) && ReferenceEquals(sheet.Preview, previews.Current), fault, "the chip does not open the schematic");
            PanelContainer[] cells = Cells(sheet);
            Require(cells.Length == previews.Boxes(previews.Current!.Value).Count && cells.Count(cell => (string)cell.GetMeta("kind") == LayoutPreviews.ViewKind) == 2, fault, "the schematic does not have a box for each view and pane");
            PanelContainer global = cells.First(cell => (string)cell.GetMeta("panes") == LayoutPreviews.Global), local = cells.First(cell => (string)cell.GetMeta("panes") == LayoutPreviews.Local);
            Require(other == "stacked" ? local.AnchorTop > global.AnchorTop && local.AnchorLeft == global.AnchorLeft : local.AnchorLeft > global.AnchorLeft && local.AnchorTop == global.AnchorTop, fault,
                "the two views are not drawn as the prepared layout arranges them");
            Require(global.GetChildren().OfType<Label>().Single().Text == "Global" && Closes(sheet) == "Closes no pane" && !sheet.ApplyButton.Disabled && frame.Model.Store() == shown, fault,
                "the schematic does not name its boxes, or says something closes, or the frame moved: " + Closes(sheet));
            // The button that says (Enter) has the keyboard: a focused Dismiss would take Enter for itself.
            Require(frame.GetViewport().GuiGetFocusOwner() == sheet.ApplyButton, fault, "the sheet opens without Apply having the keyboard");
            sheet.Close(); frame.Flush();
            Require(Named(ChromeFrame.PreviewChip) != null && previews.Current != null, fault, "closing the sheet let the prepared layout go");

            // Stale after a layout change: said on the chip and in the sheet, and not applied.
            frame.Model.SetPairArrangement(frame.Model.PairArrangement, .6); frame.Flush();
            string changed = frame.Model.Store();
            Require(Named(ChromeFrame.PreviewChip) is { Text: "Layout: Stacked (stale)" } stale && (bool)stale.GetMeta("stale"), fault, "after a layout change the chip does not say stale");
            Named(ChromeFrame.PreviewChip)!.EmitSignal(BaseButton.SignalName.Pressed);
            Require(sheet.IsOpen && sheet.ApplyButton.Disabled && sheet.FindChild(LayoutPreviewSheet.StaleName, true, false) is Label { Text: "Stale: the layout changed after Stacked was prepared; run layout.stacked again" }, fault,
                "a stale preview's sheet does not say why, or offers Apply");
            Require(frame.GetViewport().GuiGetFocusOwner() == sheet.DismissButton, fault, "a stale preview's sheet does not open with Dismiss having the keyboard");
            Require(sheet.Key("Enter") && frame.Model.Store() == changed && previews.Current != null, fault, "Enter applied a stale preview");
            int said = frame.Said;
            Require(sheet.Key("Delete") && previews.Current == null && !sheet.IsOpen && frame.Model.Store() == changed && frame.Said == said + 1 && frame.Message == "Dismissed the layout Stacked", fault,
                "Delete does not dismiss the prepared layout: " + frame.Message);
            frame.Flush();
            Require(Named(ChromeFrame.PreviewChip) == null, fault, "a dismissed layout keeps its chip");

            // A layout that opens a pane: its box is outlined, nothing closes, and Enter applies it.
            Require(previews.Prepare("layout.study", "Study", "layout.6cs", arranged => arranged.Drop("check.p", FrameModel.Pair, DropZone.Right)) == null, fault, "the second layout was not prepared");
            frame.Flush(); frame.OpenLayoutPreview();
            PanelContainer opened = Cells(sheet).Single(cell => (bool)cell.GetMeta("opens"));
            Require((string)opened.GetMeta("panes") == "check.p" && opened.GetChildren().OfType<Label>().Single().Text == "Check P" && Closes(sheet) == "Closes no pane" && !frame.Model.IsOpen("check.p"), fault,
                "the box of a pane the layout opens is not marked and named, or the pane opened before Apply");
            Require(sheet.Key("Enter") && frame.Model.IsOpen("check.p") && previews.Current == null && !sheet.IsOpen && frame.Message == "Applied the layout Study", fault, "Enter does not apply the prepared layout: " + frame.Message);
            frame.Flush();
            Require(Named(ChromeFrame.PreviewChip) == null, fault, "an applied layout keeps its chip");

            // A layout that closes a pane: the line names it with a cross, and Apply closes it.
            Require(previews.Prepare("layout.plain", "Plain", "layout.6cs", arranged => arranged.Close("check.p")) == null, fault, "the third layout was not prepared");
            frame.Flush(); frame.OpenLayoutPreview();
            Require(Closes(sheet) == "x Closes: Check P" && Cells(sheet).All(cell => !(bool)cell.GetMeta("opens")) && frame.Model.IsOpen("check.p"), fault, "the pane the layout would close is not named with a cross: " + Closes(sheet));
            // The buttons answer only once their row was drawn: a press before that is nobody's answer to this sheet.
            sheet.ApplyButton.EmitSignal(BaseButton.SignalName.Pressed);
            Require(sheet.IsOpen && previews.Current != null && frame.Model.IsOpen("check.p"), fault, "Apply answered before its row was drawn");
            sheet.ApplyButton.GetParent().SetMeta("drawn", true);
            sheet.ApplyButton.EmitSignal(BaseButton.SignalName.Pressed);
            Require(!frame.Model.IsOpen("check.p") && previews.Current == null && !sheet.IsOpen && frame.Message == "Applied the layout Plain", fault, "Apply does not close the pane the layout leaves out");

            // The frame lets go of the previews it held when others take their place: the first listens to the
            // frame model no more, so a change and its return are two revisions for the new one and none for it.
            var next = new LayoutPreviews(frame.Model); made = next; frame.Previews = next;
            int let = previews.Revision, held = next.Revision;
            frame.Model.SetPairMaximised(true); frame.Model.SetPairMaximised(false);
            Require(next.Revision == held + 2 && previews.Revision == let && frame.Previews == next, fault, "the previews the frame let go still listen to the frame model");
            frame.Previews = next;
            frame.Model.SetPairMaximised(true); frame.Model.SetPairMaximised(false);
            Require(next.Revision == held + 4, fault, "the previews the frame holds were let go when they were given again");
            GD.Print("LOOKLAB_D03_LAYOUT_PREVIEW applied=2 dismissed=1 stale=1");
        }
        finally
        {
            frame.PreviewSheet?.Close(); frame.Previews = before; made?.Dispose();
            frame.RemovePane("check.p"); content.Free();
            frame.Model.Apply(stored); frame.Flush();
        }
    }

    // C21 (ADR-D03.8), the record's Look Lab check of the line of a layout change. Look Lab's own host names no
    // layout change: its bar has no line and its frame no mark layer. With a LayoutChanges on the frame: a change that
    // no pointer made writes one line in the top bar's layout row and edges each changed cell once, in the slot
    // layout.change; the undo key shows only while the host says the step is the newest; a key's change names its key
    // and a burst counts the others; the marks clear by themselves and the line stays; the pointer's own step, by a
    // button of the window's input, by one of the frame's own controls and by the drop that ends a pane drag, is not
    // named and clears the line. The frame is left with its layout and without the model.
    private static void ALayoutChangeSaysWhatChanged(ChromeFrame frame, string fault)
    {
        string stored = frame.Model.Store(), layout = frame.Workspace; bool rearranged = frame.WorkspaceModified, labels = frame.Labels;
        LayoutChanges? before = frame.Changes; Func<bool>? newestBefore = frame.LayoutStepNewest;
        Label? Line() => frame.FindChild(ChromeFrame.LayoutLineName, true, false) as Label;
        string[] Drawn() => frame.ChangeMarks is { Visible: true } layer ? layer.Cells.ToArray() : Array.Empty<string>();
        void Click() => frame.GetViewport().PushInput(new InputEventMouseButton { ButtonIndex = MouseButton.Left, Pressed = false, Position = Vector2.One, GlobalPosition = Vector2.One });
        try
        {
            Require(before == null && Line() == null && frame.ChangeMarks == null && frame.LayoutLine == null, fault, "Look Lab's own frame names its layout changes");
            // The outside review's A-8 (ADR-D03.7), on the lab's own layout history: maximise is one step of it, and
            // layout.undo takes that step back and leaves the layout switch before it.
            LabKit kit = LabFrame.KitOf(frame); LabDemo demo = LabFrame.DemoOf(frame);
            string switched = frame.Workspaces.Order.First(id => id != frame.Workspace);
            Require(frame.SelectWorkspace(switched), fault, "the layout was not switched"); frame.Flush();
            int steps = demo.Layout.Steps.Count;
            frame.Model.SetPairMaximised(true); frame.Flush();
            Require(demo.Layout.Steps.Count == steps + 1 && demo.Layout.Steps[demo.Layout.Cursor].Name == LayoutTracker.MaximiseStep, fault, "maximise is not a step of the layout history");
            // The outside review's U-13: a layout step that was taken withdraws the standing notice, which spoke of the
            // layout the step left; a notice the caller does not name stays.
            frame.Say("Applied the layout Probe");
            Require(!frame.Unsay(said => said == "another notice") && frame.Message == "Applied the layout Probe", fault, "Unsay withdrew a notice it was not asked for");
            kit.Run("layout.undo", null); frame.Flush();
            Require(frame.Message == null && frame.Notice.Text == "", fault, "layout.undo left the earlier notice standing: " + frame.Notice.Text);
            Require(!frame.Model.PairMaximised && frame.Workspace == switched, fault, "layout.undo after maximise did not restore the panes, or took back the layout switch: " + frame.Workspace);
            kit.Run("layout.redo", null); frame.Flush();
            Require(frame.Model.PairMaximised && frame.Workspace == switched, fault, "layout.redo did not maximise the pair again");
            // The read of U-13: a notice that is not the applied layout's stays through a layout step.
            frame.Say("a warning that stands", true);
            kit.Run("layout.undo", null); frame.Flush();
            Require(frame.Message == "a warning that stands" && frame.MessageWarns, fault, "layout.undo withdrew a notice that was not the applied layout's: " + frame.Message);
            kit.Run("layout.redo", null); frame.Flush();
            Require(frame.Message == "a warning that stands" && frame.Unsay() && frame.Message == null, fault, "layout.redo withdrew a notice that was not the applied layout's");
            kit.Run("layout.undo", null); frame.SelectWorkspace(layout); frame.Model.Apply(stored);
            if (!rearranged) frame.MarkBaseline();
            frame.Flush();
            frame.Model.SetPairArrangement(frame.Model.PairArrangement == "side" ? "stacked" : "side", .5); frame.Flush();
            Require(Line() == null && frame.ChangeMarks == null, fault, "a frame without the model wrote a line for a layout change");

            var changes = new LayoutChanges(); bool newest = true; frame.LayoutStepNewest = () => newest; frame.Changes = changes; frame.Flush();
            Require(Line() == null && changes.Line == null && Drawn().Length == 0, fault, "a line stands before any change");
            string undo = frame.Keys?.KeysFor(LayoutChanges.UndoRow, null) ?? "";
            Require(undo.Length > 0, fault, "the lane's keymap does not bind layout.undo");

            // A change that no pointer and no key made: the line, and the two views edged once.
            string other = frame.Model.PairArrangement == "side" ? "stacked" : "side", what = other == "side" ? LayoutChanges.SideBySide : LayoutChanges.Stacked;
            frame.Model.SetPairArrangement(other, .5); frame.Flush();
            Require(Line() is { } line && line.Text == "Layout: " + what + "; undo " + undo && line.TooltipText == line.Text, fault, "a layout change that no pointer made has no line in the top bar: " + Line()?.Text);
            Require(Drawn().SequenceEqual(new[] { "view:Global", "view:Local" }) && frame.ChangeMarks is { } made && (string)made.GetMeta("slot") == LayoutChanges.Slot, fault, "the changed cells do not carry the mark of the slot: " + string.Join(", ", Drawn()));
            LayoutChangeLayer marks = frame.ChangeMarks!;
            Require(marks.GetIndex() < frame.Overlays.GetIndex() && marks.MouseFilter == Control.MouseFilterEnum.Ignore, fault, "the mark layer lies over the overlays, or takes the pointer");
            // The undo key shows only while the step is the newest: the bar follows at the frame's next step.
            newest = false; frame._Process(0);
            Require(Line()!.Text == "Layout: " + what, fault, "the undo key shows for a step that is not the newest: " + Line()!.Text);
            newest = true; frame._Process(0);
            Require(Line()!.Text == "Layout: " + what + "; undo " + undo, fault, "the undo key does not come back with the newest step");

            // A key's change in the same burst: its key, and one other.
            string next = frame.Workspaces.Order.First(id => id != frame.Workspace);
            changes.By = "9"; try { Require(frame.SelectWorkspace(next), fault, "the layout was not switched"); } finally { changes.By = null; }
            frame.Flush();
            Require(Line()!.Text == "Layout: " + frame.Workspaces.Names[next] + " (+1 more) by 9; undo " + undo && Line()!.Text.Split(' ').Length == 8, fault, "a burst's line is not its eight words: " + Line()!.Text);
            Require(Drawn().Length > 0 && Drawn().All(cell => changes.Marked.Contains(cell)), fault, "another layout's changed cells are not edged");

            // The marks clear by themselves; the line stays.
            changes.Tick(LayoutChanges.MarkSeconds); frame._Process(0);
            Require(Drawn().Length == 0 && !marks.Visible && Line() != null, fault, "the marks did not clear by themselves, or the line went with them");

            // Labels by no pointer: the line, and no cell edged.
            frame.Labels = !labels; frame.Flush();
            Require(Line()!.Text == "Labels: " + LayoutChanges.OnOff(!labels) + "; undo " + undo && Drawn().Length == 0, fault, "a labels step is not named, or it edged a cell: " + Line()!.Text);

            // The pointer's own step: a button of the window's input, then the change. Nothing is named, the line clears.
            Click();
            Require(changes.Pointer, fault, "a button of the window's input is not the pointer acting");
            frame.Model.SetPairArrangement(frame.Model.PairArrangement, frame.Model.PairRatio > .5 ? .4 : .6); frame.Flush();
            Require(Line() == null && changes.Line == null && Drawn().Length == 0, fault, "the pointer's own step was named, or the line stayed");
            frame._Process(0);
            Require(!changes.Pointer, fault, "the pointer still acts after the frame's next step");
            // One of the frame's own controls, pressed by the pointer: a layout's tab.
            changes.Tick(LayoutChanges.BurstSeconds + 1);
            frame.Model.SetPairArrangement(frame.Model.PairArrangement == "side" ? "stacked" : "side", .5); frame.Flush();
            Require(Line() != null, fault, "the line did not come back for a change no pointer made");
            Click();
            Button tab = frame.FindChildren("*", "Button", true, false).OfType<Button>().First(button => button.HasMeta("workspace") && (string)button.GetMeta("workspace") == layout);
            tab.EmitSignal(BaseButton.SignalName.Pressed); frame.Flush();
            Require(frame.Workspace == layout && Line() == null && Drawn().Length == 0, fault, "a tab pressed by the pointer was named");
            frame._Process(0);
            // A key lets the pointer go, so a row a key runs after a click is named.
            Click(); frame.GetViewport().PushInput(new InputEventKey { Keycode = Godot.Key.F35, Pressed = true });
            Require(!changes.Pointer, fault, "a key does not end the pointer's act");
            // The drop that ends a pane drag is the pointer's own; letting the drag go is not.
            frame.PaneDrag.Begin("check.none"); frame.PaneDrag.End(false);
            Require(!changes.Pointer, fault, "a drag that was let go counts as the pointer's step");
            frame.PaneDrag.Begin("check.none"); frame.PaneDrag.End(true);
            Require(changes.Pointer, fault, "the drop that ends a pane drag is not the pointer's step");
            GD.Print("LOOKLAB_D03_LAYOUT_CHANGE named=4 pointer=3 marks=2");
        }
        finally
        {
            frame.Changes = before; frame.LayoutStepNewest = newestBefore; frame.Labels = labels;
            frame.SelectWorkspace(layout); frame.Model.Apply(stored);
            if (!rearranged) frame.MarkBaseline();
            frame.Flush();
        }
    }

    // C25 (LV1; D03-C-17), the record's Look Lab check of the object rows. On Look Lab's own solving surface:
    // object.locate with no argument, or with a name the working orbit does not have, is refused with its reason and
    // selects nothing, and the other two rows are refused while nothing is selected. With a piece that is away from
    // its Home the row says where the piece is and the piece is the selection; each view whose projection shows the
    // piece's place draws one more box, under the object's own name, with the placeholder of a named block's outline,
    // and its other marks stay. object.inspect says the selection's line again, and the line of an object its
    // argument names without selecting that object. Locating a position replaces the selection: there is one box, not
    // two. object.inspect.clear lets the selection go, and the box with it. No row changes the puzzle's state or the
    // move history. The check prints its result line and leaves the surface as it was.
    private static void LocateSelectsAndOutlinesAnObject(ChromeFrame frame, string fault)
    {
        LabKit kit = LabFrame.KitOf(frame); LabSolve solve = LabFrame.SolveOf(frame); LabDemo demo = LabFrame.DemoOf(frame);
        SolvingState state = solve.Demo.State;
        string Read() => string.Join("|", state.Cells().Select(cell => cell.Value + "/" + cell.Detail)) + "#" + demo.Moves.Entries.Count;
        string before = Read();
        int Boxes(IReadOnlyList<BlockMark> marks) => marks.Count(mark => mark.Block == ObjectRows.Mark);
        int global = solve.GlobalBlockMarks().Count, local = solve.LocalBlockMarks().Count;
        void Refused(string row, string? argument, string why)
        {
            LocatedObject? was = solve.Located;
            kit.Run(row, argument); frame.Flush();
            Require(solve.Located == was && frame.MessageWarns && frame.Message != null && frame.Message.EndsWith(": " + why, StringComparison.Ordinal), fault,
                $"{row} {argument ?? "with no argument"} is not refused with its reason: " + frame.Message);
        }
        try
        {
            Require(solve.Located == null && Boxes(solve.GlobalBlockMarks()) == 0 && Boxes(solve.LocalBlockMarks()) == 0, fault, "the fixture: an object is located");
            Refused(ObjectRows.LocateRow, null, ObjectRows.Form);
            Refused(ObjectRows.LocateRow, "pc9999", $"{OrbitAtlas.Name(state.Orbit)} has no pc9999; {ObjectRows.Form}");
            Refused(ObjectRows.InspectRow, null, ObjectRows.Nothing);
            Refused(ObjectRows.ClearRow, null, LabSolve.NotSelected);

            int at = state.Unfinished().First(); int piece = state.Occupant(at);
            Require(piece != at, fault, "the fixture: the sample's first unfinished position holds its own piece");
            string name = OrbitAtlas.Piece(piece), place = OrbitAtlas.Position(at);
            kit.Run(ObjectRows.LocateRow, name); frame.Flush();
            Require(solve.Located == new LocatedObject(state.Orbit, true, piece) && !frame.MessageWarns && frame.Message == ObjectRows.Said(state, solve.Located!)
                && frame.Message.Contains(" is at " + place + ";", StringComparison.Ordinal), fault, "object.locate with a piece does not select it and say where it is: " + frame.Message);
            (bool inGlobal, bool inLocal) = solve.LocatedIn;
            Require(inGlobal || inLocal, fault, "neither view shows the located piece's place, so the check reads no box");
            IReadOnlyList<BlockMark> globalMarks = solve.GlobalBlockMarks(), localMarks = solve.LocalBlockMarks();
            Require(Boxes(globalMarks) == (inGlobal ? 1 : 0) && globalMarks.Count == global + Boxes(globalMarks) && Boxes(localMarks) == (inLocal ? 1 : 0) && localMarks.Count == local + Boxes(localMarks), fault,
                "a view does not draw one more box for the located piece, or lost a mark of its blocks");
            Require(globalMarks.Concat(localMarks).Where(mark => mark.Block == ObjectRows.Mark).All(mark => mark is { Kind: BlockKind.Named, Outlined: true } && mark.Piece == piece), fault,
                "the located piece's box is not an outline with a named block's placeholder");
            Require(solve.GlobalBlocks is { } layer && layer.Marks().Count == globalMarks.Count, fault, "Global's block layer does not draw the located piece's box");

            kit.Run(ObjectRows.InspectRow, null); frame.Flush();
            Require(!frame.MessageWarns && frame.Message == ObjectRows.Line(state, solve.Located!), fault, "object.inspect does not say the selection's line: " + frame.Message);
            kit.Run(ObjectRows.InspectRow, place); frame.Flush();
            Require(!frame.MessageWarns && frame.Message == ObjectRows.Line(state, new LocatedObject(state.Orbit, false, at)) && solve.Located == new LocatedObject(state.Orbit, true, piece), fault,
                "object.inspect with an object does not say that object's line, or selects it: " + frame.Message);

            kit.Run(ObjectRows.LocateRow, place); frame.Flush();
            Require(solve.Located == new LocatedObject(state.Orbit, false, at) && Boxes(solve.GlobalBlockMarks()) == (inGlobal ? 1 : 0) && Boxes(solve.LocalBlockMarks()) == (inLocal ? 1 : 0), fault,
                "locating a position does not replace the selection with one box");
            Require(Read() == before, fault, "an object row changed the puzzle's state or the move history");

            kit.Run(ObjectRows.ClearRow, null); frame.Flush();
            Require(solve.Located == null && frame.Message == "No longer selected: " + place && solve.GlobalBlockMarks().Count == global && solve.LocalBlockMarks().Count == local, fault,
                "object.inspect.clear does not let the selection and its box go: " + frame.Message);
            GD.Print("LOOKLAB_D03_LOCATE refused=4 global=" + (inGlobal ? 1 : 0) + " local=" + (inLocal ? 1 : 0));
        }
        finally
        {
            if (solve.Located != null) { kit.Run(ObjectRows.ClearRow, null); frame.Flush(); }
        }
    }

    // C22 (ADR-D03.23; ADR-D01.69; D03-C-14, the marks): the block marks are off until a host asks. On, each view's
    // block layer shows a block's attained, protected and selected marks beside the block, and the Library shows them
    // before the block row's name: each from what the sample says, and each alone.
    // C24 (ADR-D01.41; D03-C-04): the camera link's mark takes a click where a host asks. Look Lab carries no
    // camera.link row, so on its own frame the mark passes the pointer and its tooltip names no click. The check
    // stands in for the host that carries the row: it names the link's glyph, hears the press and toggles a link of
    // its own. Then each frame's mark stops the pointer, shows the pointing hand, has the name a window script finds
    // it by and says what a click does; a left press on either frame is heard once with that frame's name; a right
    // press and a release are no click; and the marks still take the click after the frame is built again, because
    // the frame keeps which marks do. The lab's frame is left as it was.
    private static void TheLinkMarkTakesAClick(ChromeFrame frame, string fault)
    {
        static void Press(Control chip, MouseButton button = MouseButton.Left, bool pressed = true) =>
            chip.EmitSignal(Control.SignalName.GuiInput, new InputEventMouseButton { ButtonIndex = button, Pressed = pressed, Position = new Vector2(4, 4) });
        static (Control Chip, ViewMark Mark)[] Links(ViewFrame view) =>
            view.Shown.Where(shown => shown.Mark.Glyph == ViewLink.Glyph && GodotObject.IsInstanceValid(shown.Chip) && !shown.Chip.IsQueuedForDeletion()).ToArray();
        ViewFrame[] Views() => new[] { frame.Global, frame.Local };
        bool labels = frame.Labels;
        foreach (ViewFrame view in Views())
        {
            var own = Links(view);
            Require(own.Length == 1 && own[0].Chip.MouseFilter == Control.MouseFilterEnum.Pass && own[0].Mark.Tooltip == ViewLink.Of(true)!.Tip
                && own[0].Chip.Name != ViewFrame.MarkName(view.ViewName, ViewLink.Glyph), fault, view.ViewName + ": Look Lab's link mark takes a click before a host asks");
        }
        Require(frame.PressMarks.Count == 0, fault, "Look Lab's frame names a mark that takes a click: " + string.Join(", ", frame.PressMarks));
        var heard = new List<string>(); bool linked = true;
        void Mark()
        {
            LinkMark mark = ViewLink.Of(linked, frame.PressMarks.Contains(ViewLink.Glyph))!;
            foreach (ViewFrame view in Views()) view.ReplaceMarks(ViewLink.Glyph, new ViewMark(mark.Glyph, mark.Text, mark.Colour, mark.Tip));
        }
        void Holds(string when)
        {
            foreach (ViewFrame view in Views())
            {
                var own = Links(view);
                Require(own.Length == 1, fault, $"{when}: {view.ViewName} shows {own.Length} link marks");
                Control chip = own[0].Chip;
                Require(chip.Name == ViewFrame.MarkName(view.ViewName, ViewLink.Glyph) && chip.MouseFilter == Control.MouseFilterEnum.Stop
                    && chip.MouseDefaultCursorShape == Control.CursorShape.PointingHand, fault, $"{when}: {view.ViewName}'s link mark does not take the pointer: {chip.Name}, {chip.MouseFilter}");
                Require(own[0].Mark.Words == (linked ? ViewLink.Linked : ViewLink.Unlinked) && chip.TooltipText.EndsWith(linked ? ViewLink.ClickUnlinks : ViewLink.ClickLinks, StringComparison.Ordinal),
                    fault, $"{when}: {view.ViewName}'s link mark reads {own[0].Mark.Words}: {chip.TooltipText}");
            }
        }
        Action<string, ViewMark> hear = (view, mark) => { if (mark.Glyph != ViewLink.Glyph) return; heard.Add(view); linked = !linked; Mark(); };
        frame.PressMarks.Add(ViewLink.Glyph); frame.MarkPressed += hear;
        try
        {
            Mark(); Holds("asked");
            Require(ViewFrame.MarkName("Global", ViewLink.Glyph) == "GlobalMark_mark_link" && ViewFrame.MarkName("Local", ViewLink.Glyph) == "LocalMark_mark_link", fault, "the marks' names are not the window script's");
            Press(Links(frame.Global)[0].Chip);
            Require(heard.SequenceEqual(new[] { "Global" }) && !linked, fault, "a click on Global's link mark was heard as " + string.Join(", ", heard));
            Holds("unlinked");
            // A right press and a release are no click.
            Press(Links(frame.Local)[0].Chip, MouseButton.Right); Press(Links(frame.Local)[0].Chip, MouseButton.Left, false);
            Require(heard.Count == 1 && !linked, fault, "a right press or a release on the link mark was taken as a click");
            Press(Links(frame.Local)[0].Chip);
            Require(heard.SequenceEqual(new[] { "Global", "Local" }) && linked, fault, "a click on Local's link mark was heard as " + string.Join(", ", heard));
            Holds("linked again");
            // The frame is built again (the labels switch): the main views are new, and the lab marks them itself.
            ViewFrame before = frame.Global;
            frame.Labels = !labels; frame.Flush();
            Require(!ReferenceEquals(before, frame.Global), fault, "the labels switch did not build the frame again");
            Holds("after a rebuild");
            Press(Links(frame.Global)[0].Chip);
            Require(heard.Count == 3 && heard[2] == "Global" && !linked, fault, "after a rebuild a click on Global's link mark was not heard");
            GD.Print($"LOOKLAB_D03_LINK_MARK clicks={heard.Count} views={heard.Distinct().Count()}");
        }
        finally
        {
            frame.MarkPressed -= hear; frame.PressMarks.Remove(ViewLink.Glyph);
            frame.Labels = !labels; frame.Flush(); frame.Labels = labels; frame.Flush();
        }
        foreach (ViewFrame view in Views())
        {
            var own = Links(view);
            Require(own.Length == 1 && own[0].Chip.MouseFilter == Control.MouseFilterEnum.Pass && own[0].Mark.Tooltip == ViewLink.Of(true)!.Tip, fault,
                view.ViewName + ": Look Lab's link mark is not as it was after the check");
        }
    }

    private static void BlockMarksFollowWhatTheSampleSays(ChromeFrame frame, string fault)
    {
        const string Corner = "Corner block";
        LabKit kit = LabFrame.KitOf(frame); LabSolve solve = LabFrame.SolveOf(frame); LabDemo demo = LabFrame.DemoOf(frame);
        SolvingState state = solve.Demo.State; LibraryPanel library = solve.LibraryView; int orbit = state.Orbit;
        string layout = frame.Model.Store(); string? selected = solve.Library.Selected;
        ProtectionKinds protection = state.Residual.Protection; (int? orientation, int? unknown) = (state.Residual.Orientation, state.Residual.UnknownFrames);
        string Read() => string.Join("|", state.Cells().Select(cell => cell.Value + "/" + cell.Detail)) + "#" + demo.Moves.Entries.Count;
        static string Word(string role) => role[(BlockStates.Group.Length + 1)..];
        string View(BlockLayer? layer) => layer == null ? "no layer" : string.Join(" ", layer.StateMarks().Select(mark => mark.Block + ":" + Word(mark.Role)));
        string Rows() => string.Join(" ", library.ShownBlockMarks().Select(mark => mark.Record + ":" + Word(mark.Role)));
        // What a view shows: each block it draws, the outlined ones first, with the marks of the block's state.
        string Wanted(IReadOnlyList<BlockMark> marks) => string.Join(" ",
            BlockPlaces.Boxes(marks).Select(box => box.Block).Concat(marks.Where(mark => !mark.Outlined).Select(mark => mark.Block))
                .SelectMany(block => BlockStates.Roles(solve.BlockStateOf(block)).Select(role => block + ":" + Word(role))));
        // One frame: the layers place their marks each frame, and the Library makes its rows again when a mark differs.
        void Frame() { frame.Flush(); library._Process(0); frame.Flush(); }
        void Views(string when)
        {
            Require(View(solve.GlobalBlocks) == Wanted(solve.GlobalBlockMarks()) && View(solve.LocalBlocks) == Wanted(solve.LocalBlockMarks()), fault,
                $"{when}: a view's marks are not its blocks' states: Global {View(solve.GlobalBlocks)}; Local {View(solve.LocalBlocks)}");
        }
        bool Drawn(string mark) => (" " + View(solve.GlobalBlocks) + " " + View(solve.LocalBlocks) + " ").Contains(" " + mark + " ", StringComparison.Ordinal);
        Block? corner = solve.Blocks.Find(Corner); Block home = solve.Blocks.Home(orbit);
        int[] added = Array.Empty<int>(); var held = new List<int>(); string before = Read();
        try
        {
            Require(corner is { Kind: BlockKind.Named } && corner.Orbit == orbit && corner.Members.Count > 0 && selected != Corner && home.Members.Count == 0, fault,
                "the fixture: the sample has no Corner block of the working orbit, or it is selected, or the Home block has members");
            Require(!solve.DrawsBlockMarks && solve.GlobalBlocks is { States: null } && solve.LocalBlocks is { States: null } && library.BlockMarks == null
                && View(solve.GlobalBlocks) == "" && View(solve.LocalBlocks) == "" && Rows() == "", fault, "the block marks are on before a host asks");
            state.Residual.Protection &= ~ProtectionKinds.Orbit;
            Require(solve.BlockStateOf(Corner) == BlockState.None && solve.BlockStateOf(ObjectRows.Mark) == BlockState.None, fault, "the fixture: the Corner block has a state before the solver acts");

            solve.DrawsBlockMarks = true; frame.Reveal(DockSide.Left, "library"); Frame();
            Require(library.IsVisibleInTree() && Rows() == "", fault, "a block in none of the three states shows a mark in the Library: " + Rows());
            Views("with no block in a state");

            // Selected: the Library's selected block is the active block.
            kit.Run("macro.select", Corner); Frame();
            Require(solve.BlockStateOf(Corner) == BlockState.Selected && Rows() == Corner + ":selected", fault, "the selected block's row does not show the selected mark alone: " + Rows());
            Views("with the block selected");
            Require(Drawn(Corner + ":selected"), fault, "neither view shows the selected block's mark, so the check reads none");
            foreach ((string record, string role) in library.ShownBlockMarks())
            {
                Node row = library.List.GetChildren().First(node => node.HasMeta("library_record") && node.GetMeta("library_record").AsString() == record);
                Node line = row.GetChild(0);
                InstrumentMark mark = line.GetChildren().OfType<InstrumentMark>().First(m => m.Role == role);
                Button name = line.GetChildren().OfType<Button>().First(button => button.Text == record);
                Require(mark.GetIndex() < name.GetIndex() && mark.TooltipText == InstrumentRoles.Words(role, Word(role)), fault, record + "'s mark does not stand before its name with its word");
            }

            // Protected: every position its members sit at now is one the solver protected, and not before. The
            // lab's own frame does not carry the protection rows (the shell's sample mount does, A14), so the
            // positions join the solver's list as the row puts them there.
            int[] places = corner!.Members.Select(piece => BlockPlaces.Where(state, orbit, piece)).ToArray();
            for (int i = 0; i < places.Length; i++)
            {
                Require(solve.Locks.Protect(state, places[i]) == null, fault, "the fixture: a member's position is protected already");
                held.Add(places[i]); Frame();
                bool all = i == places.Length - 1;
                Require(Rows() == (all ? Corner + ":protected " + Corner + ":selected" : Corner + ":selected"), fault,
                    $"after {i + 1} of {places.Length} positions the block's row shows: {Rows()}");
            }
            Views("with the block protected");
            Require(Drawn(Corner + ":protected") && Drawn(Corner + ":selected"), fault, "a view does not show the protected mark beside the selected one");

            // The Library's selection moves on: the block is protected and no longer selected; the Home block is the
            // active one. With a member at home, in an orbit whose orientation the sample knows as exact, it is attained.
            kit.Run("macro.select", selected); Frame();
            Require(Rows() == Corner + ":protected" && solve.BlockStateOf(home.Name) == BlockState.Selected, fault, "the block's row does not lose the selected mark alone: " + Rows());
            IReadOnlyDictionary<int, int> displaced = state.Displaced(orbit);
            added = Enumerable.Range(0, state.Facts.Pieces).Where(piece => !displaced.ContainsKey(piece) && !displaced.Values.Contains(piece) && !corner.Members.Contains(piece)).Take(2).ToArray();
            Require(added.Length == 2, fault, "the fixture: the working orbit has no two pieces at home outside the Corner block");
            foreach (int piece in added) Require(solve.Blocks.Add(home, orbit, piece) == null, fault, "the fixture: a home piece does not join the Home block");
            (state.Residual.Orientation, state.Residual.UnknownFrames) = (1, 0); Frame();
            Require(solve.BlockStateOf(home.Name) == BlockState.Selected, fault, "a Home block is told as attained in an orbit with misoriented pieces");
            Views("with the Home block active");
            (state.Residual.Orientation, state.Residual.UnknownFrames) = (0, 0); Frame();
            Require(solve.BlockStateOf(home.Name) == (BlockState.Attained | BlockState.Selected) && Rows() == Corner + ":protected", fault,
                "a Home block with every member home is not attained, or the Library shows a row for it: " + Rows());
            Views("with the Home block attained");
            Require(Drawn(home.Name + ":attained") && Drawn(home.Name + ":selected"), fault, "no view shows the Home block's attained mark beside its selected mark");
            bool global = View(solve.GlobalBlocks).Contains(":attained", StringComparison.Ordinal), local = View(solve.LocalBlocks).Contains(":attained", StringComparison.Ordinal);
            Require(Read() == before, fault, "a block mark changed the puzzle's state or the move history");

            solve.DrawsBlockMarks = false; Frame();
            Require(solve.GlobalBlocks is { States: null } && solve.LocalBlocks is { States: null } && View(solve.GlobalBlocks) == "" && View(solve.LocalBlocks) == "" && Rows() == "", fault,
                "the block marks stay after the host turns them off: " + Rows());
            GD.Print("LOOKLAB_D03_BLOCK_MARKS marks=3 global=" + (global ? 1 : 0) + " local=" + (local ? 1 : 0));
        }
        finally
        {
            solve.DrawsBlockMarks = false;
            foreach (int piece in added) solve.Blocks.Remove(home, orbit, piece);
            foreach (int position in held) solve.Locks.Release(state, position);
            (state.Residual.Orientation, state.Residual.UnknownFrames) = (orientation, unknown); state.Residual.Protection = protection;
            if (selected != null) solve.Library.Select(selected);
            solve.Rail.Refresh(); frame.Model.Apply(layout); frame.Flush();
        }
    }

    private static void Require(bool condition, string fault, string message)
    {
        if (!condition) throw new Exception((fault.Length > 0 ? fault : "d03-ui C") + ": " + message);
    }
}
