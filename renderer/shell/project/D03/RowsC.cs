using System;
using System.Collections.Generic;
using System.Linq;
using Godot;
using Magic600.Chrome;
using Magic600.Shell.D02;

namespace Magic600.Shell.D03;

/// <summary>
/// Track C's rows (canvas and views). C1 (D03-C-18, D03-C-02): no row yet; the dump's <c>c_views</c> object says what
/// the views show of the shared pick context and where the strip's anchors sit, for the d03-c-base-pick script; C2
/// (D03-C-12) adds the chart Global draws, for d03-c-hopf-anchors. C7 (D03-C-04 part) carries the draft row camera.link.
/// </summary>
public sealed class RowsC : IShellRows
{
    /// <summary>
    /// The sample mount whose strip the views anchor, or none outside sample mode (Shell.cs sets it when the chrome is
    /// made; wiring only).
    /// </summary>
    internal static Func<LookLab.App.Live.SampleMount?>? Sample { get; set; }

    /// <summary>C4: the frame whose free panes' heads carry the frame-wide marks (Shell.cs sets it; wiring only).</summary>
    internal static Func<ChromeFrame?>? Frame { get; set; }

    /// <summary>C23: what a main view's gesture row shows and what its zoom is, for the dump.</summary>
    private static object? ViewLine(ViewFrame view, ulong id)
    {
        if (!GodotObject.IsInstanceValid(view)) return null;
        var (asked, limit) = ViewLines.ZoomOf(id);
        return new SortedDictionary<string, object?>(StringComparer.Ordinal)
        {
            ["row"] = view.Gestures.IsVisibleInTree(),
            ["shown"] = view.GesturesShown.Select(gesture => new[] { gesture.Icon, gesture.Words }).ToArray(),
            ["glyphs"] = view.Gestures.FindChildren("*", "Label", true, false).Count(label => label.HasMeta("icon")),
            ["all"] = view.Gestures.TooltipText,
            ["zoom"] = new SortedDictionary<string, object?>(StringComparer.Ordinal) { ["asked"] = asked, ["limit"] = limit },
        };
    }

    /// <summary>C19 (ADR-D03.4; CR-D03-8): the command table's reset row of the layout history, which the bar's Reset
    /// runs with D02 on; and the layout files of the sample store, which lives in memory.</summary>
    public const string LayoutResetRow = "work.layout.reset";
    internal static MemoryDocumentStore LayoutFiles { get; private set; } = new();
    private static LayoutKeeps? Keeps => Frame?.Invoke() is { } framed && GodotObject.IsInstanceValid(framed) ? framed.Keeps : null;

    /// <summary>C20 (ADR-D03.6): the layout history's named step, and its step count with the newest step's name
    /// (ShellChrome sets both in sample mode; wiring only).</summary>
    internal static Action<string, Action>? LayoutStep { get; set; }
    internal static Func<(int Count, string? Newest)>? LayoutSteps { get; set; }

    /// <summary>C20: Apply, the solver's action, by the preview's id: the held value becomes the frame's arrangement as
    /// one named step of the layout history. A refusal is said and no step is made.</summary>
    internal static void ApplyPreview(ChromeFrame frame, string id)
    {
        if (frame.Previews?.Current is not { } preview) return;
        if (frame.Previews.ApplyReason(id) is { } reason) { frame.Say(reason, true); return; }
        string? refused = null;
        void Apply() => refused = frame.ApplyLayoutPreview(id);
        if (LayoutStep != null) LayoutStep(LayoutPreviews.StepName(preview), Apply); else Apply();
        if (refused != null) frame.Say(refused, true);
    }

    /// <summary>
    /// C7 (D03-C-04 part): the draft row camera.link, with no key; and, in sample mode, view.residuals (the LV3 card's
    /// row, a table row): it opens an orbit's rail cell in place.
    /// </summary>
    public bool Handles(string command, string? argument) =>
        command == ViewLink.Row || command == LocalPlans.DefaultRow || command == ViewPresets.RadialRow || (command == ResidualsView.Row && Sample?.Invoke() != null)
        || ((command == HistoryViews.OpenRow || command == HistoryViews.CloseRow) && argument == HistoryViews.Source && HistoryView != null)
        || (command == PaneMoves.Row && Frame?.Invoke() != null)
        || ((command == LayoutResetRow || command == LayoutKeeps.ExportRow || command == LayoutKeeps.CheckRow || command == LayoutKeeps.ApplyRow) && Keeps != null)
        || (command == PreviewFlips.Row && Compared != null)
        || command == CameraRows.ZoomRow || command == CameraRows.CenterRow
        || ((command == FreeViews.PinRow || command == FreeViews.ReturnRow) && Views != null)
        || command == FreeViews.WipeRow;

    /// <summary>
    /// C14 (ADR-D03.16): opens and closes the history view, a free view bound to the selected History entry's position.
    /// ShellChrome sets it with D02 on and sample data; without it the table's view.open and view.close are not handled here.
    /// </summary>
    internal static (Action Open, Action Close, Action Stop)? HistoryView { get; set; }
    private static bool HistoryOpen => Frame?.Invoke() is { } frame && GodotObject.IsInstanceValid(frame) && frame.Model.IsOpen(HistoryViews.Pane);

    /// <summary>
    /// C15 (ADR-D03.17): the free views' sources and pins. ShellChrome sets it with D02 on and sample data; without it
    /// the table's view.pin and the draft row that returns a view to committed are not handled here. The split wipe's
    /// row is always handled here, and always reads unavailable with the reason that names the core change.
    /// </summary>
    internal static FreeViews? Views { get; set; }

    /// <summary>C12 (ADR-D03.18): the views' presets, with D02 on; the radial row opens those of the view keys are routed to.</summary>
    internal static ViewPresets? Presets { get; set; }

    /// <summary>
    /// ADR-D03.17 by a key: the preview view's model whose stage the flip row flips, with D02 on (the sample's preview
    /// in sample mode, the session's otherwise). Without it the draft row view.compare.flip is not handled here.
    /// </summary>
    internal static Func<PreviewModel?>? Compared { get; set; }

    /// <summary>
    /// Drops what the frame's chrome set here (the history view, the free views and the presets) with the frame that
    /// set it: RowsA.Forget calls it after its own owner check, so an older frame leaving the tree leaves a newer
    /// shell's state alone. Sample and Frame are Shell.cs's, which clears them itself.
    /// </summary>
    internal static void Forget()
    {
        HistoryView = null; Views = null; Presets = null; Compared = null;
        LayoutFiles = new MemoryDocumentStore(); LayoutStep = null; LayoutSteps = null;
    }
    private static (string Id, string Name) Routed() =>
        Frame?.Invoke() is { } frame && ReferenceEquals(frame.RoutedView, frame.Local) ? (ViewPresets.Local, "Local") : (ViewPresets.Global, "Global");
    /// <summary>
    /// C25 (LV1; D03-C-17): the core's view of a view's name, and what the two camera rows read of it: the zoom the view
    /// is going to, as a factor of its opening, and whether its picture has been moved from the middle of its pane.
    /// </summary>
    private static ulong CoreView(string view) => view == ViewPresets.Local ? HostLibrary.Local : HostLibrary.View;
    private static double ZoomOf(string view) => ShellJumble.Zoom.Target(CoreView(view));
    private static bool Panned(string view) => ShellJumble.Pan.Offset(CoreView(view)) != Vector2.Zero;

    /// <summary>C11: the plan Local has, with sample data; none without it.</summary>
    private static LocalPlans? Plans => Sample?.Invoke()?.Scripts.Plans;
    public const string NoPlans = "Local plans are set by scripts, on sample data in this build";

    public string? Unavailable(string command, string? argument) => command switch
    {
        ViewLink.Row => ViewLink.ArgumentReason(argument),
        ResidualsView.Row => ResidualsView.ArgumentReason(argument),
        LocalPlans.DefaultRow => Plans is { } plans ? plans.RestoreReason(argument) : NoPlans,
        ViewPresets.RadialRow => Presets is { } presets && RowsA.OpenRadial != null ? presets.RadialReason(Routed().Id, argument) : ViewPresets.NoPresets,
        HistoryViews.OpenRow or HistoryViews.CloseRow => HistoryViews.Reason(command, ShellLocal.Plan.Jumble, HistoryOpen),
        FreeViews.PinRow => Views?.PinReason(argument),
        FreeViews.ReturnRow => Views?.ReturnReason(argument),
        FreeViews.WipeRow => FreeViews.WipeReason,
        PreviewFlips.Row => PreviewFlips.Reason(Compared?.Invoke(), argument),
        PaneMoves.Row => Frame?.Invoke() is { } framed ? PaneMoves.Reason(framed.Model, argument) : PaneMoves.NoPane,
        LayoutResetRow => Frame?.Invoke()?.ResetReason(argument),
        LayoutKeeps.ExportRow => Keeps?.ExportReason(argument),
        LayoutKeeps.CheckRow or LayoutKeeps.ApplyRow => LayoutKeeps.CheckReason(argument, argument != null && LayoutFiles.Read(argument) != null),
        CameraRows.ZoomRow => CameraRows.ZoomReason(argument, Routed().Id, ZoomOf, ShellZoom.MinFactor, ShellZoom.MaxFactor),
        CameraRows.CenterRow => CameraRows.CenterReason(argument, Routed().Id, Panned),
        _ => null,
    };

    /// <summary>
    /// view.residuals opens the orbit's rail cell (below). C7: links or unlinks Global's and Local's rotation (ShellLocal.Linked, the link the shell already has; a filter
    /// of view only, never mechanical state). The link mark on both frames follows at once, and the frame says the
    /// mark's own words.
    /// </summary>
    public void Execute(string command, string? argument, UserEvent? asked)
    {
        // The LV3 card's view.residuals, in sample mode: the orbit's rail cell opens in place, with its exact residual
        // classes and its unfinished positions (OrbitRail.Expansion). Outside sample mode the row is not handled here.
        if (command == ResidualsView.Row)
        {
            if (Sample?.Invoke() is { } sample && ResidualsView.Orbit(sample.Solve.Demo.State.Orbit, argument) is int orbit)
            {
                var rail = sample.Solve.Rail;
                rail.Expand(orbit);
            }
            return;
        }
        // C14 (ADR-D03.16): the history view opens beside the pair and closes again. Unavailable in a Jumble session.
        if (command == HistoryViews.OpenRow || command == HistoryViews.CloseRow)
        {
            if (HistoryView is { } view && HistoryViews.Reason(command, ShellLocal.Plan.Jumble, HistoryOpen) == null)
            {
                if (command == HistoryViews.OpenRow) view.Open(); else view.Close();
            }
            return;
        }
        // C15 (ADR-D03.17): a free view is pinned to its source, unpinned, or returned to the committed state; the
        // frame says what was done. The split wipe never runs: it reads unavailable.
        if (command == FreeViews.PinRow || command == FreeViews.ReturnRow)
        {
            if (Views is { } views)
            {
                string said;
                string? refused = command == FreeViews.PinRow ? views.Pin(argument, out said) : views.Return(argument, out said);
                if (refused == null) Frame?.Invoke()?.Say(said);
            }
            return;
        }
        if (command == FreeViews.WipeRow) return;
        // C18 (ADR-D03.3): "Move pane", the keyboard's move of a centre pane to an edge; the frame says where it went.
        if (command == PaneMoves.Row)
        {
            if (Frame?.Invoke() is { } framed && PaneMoves.Run(framed.Model, argument, framed.PaneTitle) is { } moved) framed.Say(moved);
            return;
        }
        // C19 (ADR-D03.4): Reset is the one way back to a layout's own arrangement.
        if (command == LayoutResetRow)
        {
            if (Frame?.Invoke() is { } framed) ShellAdapters.LayoutBack(framed, LayoutKeeps.ResetLayout(argument));
            return;
        }
        // C19 (CR-D03-8): the user's layouts as a file of the sample store, and a file's check, which refuses it whole.
        if (command == LayoutKeeps.ExportRow || command == LayoutKeeps.CheckRow)
        {
            if (Frame?.Invoke() is not { Keeps: { } keeps } framed || argument == null) return;
            if (command == LayoutKeeps.ExportRow)
            {
                LayoutFiles.Write(argument, System.Text.Encoding.UTF8.GetBytes(keeps.Export()));
                framed.Say(keeps.ExportLine(argument));
            }
            else if (LayoutFiles.Read(argument) is { } bytes)
            {
                framed.Say(LayoutKeeps.CheckLine(argument, System.Text.Encoding.UTF8.GetString(bytes), framed.PresetNames, out bool refused), refused);
            }
            return;
        }
        // A20 (ADR-D01.2; D03-P-02; CR-D03-25): a layout file's layouts become the frame's, as one step of the layout
        // history where one runs. The file is checked whole first, and a file that fails loads nothing and makes no step.
        if (command == LayoutKeeps.ApplyRow)
        {
            if (Frame?.Invoke() is not { Keeps: not null } loading || argument == null || LayoutFiles.Read(argument) is not { } file) return;
            string? refused = null;
            void Load() => refused = loading.LoadLayouts(argument, System.Text.Encoding.UTF8.GetString(file));
            if (LayoutStep != null) LayoutStep(LayoutKeeps.ApplyStep, Load); else Load();
            if (refused != null) loading.Say(refused, true);
            return;
        }
        // ADR-D03.17 by a key: the preview view's stage shows its other state. A key holds it (the frame's key hold
        // ends it with the key's release); without a key it stays until the row runs again.
        if (command == PreviewFlips.Row)
        {
            if (PreviewFlips.Run(Compared?.Invoke(), argument, asked?.Kind == "key") is { } flipped) Frame?.Invoke()?.Say(flipped);
            return;
        }
        // C25 (LV1; D03-C-17): camera.zoom zooms the named view, or the one the keys go to, by the wheel's own notches
        // (in, out, or the notches from its present zoom to a factor of its opening), within the wheel's limits.
        // camera.center puts the view's picture back in the middle of its pane. Both are view only: neither reaches
        // the session, the labels or the command log.
        if (command == CameraRows.ZoomRow)
        {
            if (CameraRows.Zoom(argument) is { } ask)
            {
                string view = ask.View ?? Routed().Id;
                if (ShellJumble.Zoom.Wheel(CoreView(view), CameraRows.Notches(ask, ZoomOf(view), ShellZoom.Step)))
                    Frame?.Invoke()?.Say(CameraRows.Zoomed(view, ZoomOf(view)));
            }
            return;
        }
        if (command == CameraRows.CenterRow)
        {
            if (CameraRows.Center(argument, out string? named))
            {
                string view = named ?? Routed().Id;
                ShellJumble.Pan.Reset(CoreView(view));
                Frame?.Invoke()?.Say(CameraRows.Centred(view));
            }
            return;
        }
        // C12 (ADR-D03.18): the routed view's presets as a radial menu; an entry runs the preset's own row.
        if (command == ViewPresets.RadialRow)
        {
            (string id, string name) = Routed();
            if (Presets?.Radial(id, name) is { } menu) RowsA.OpenRadial?.Invoke(menu);
            return;
        }
        // C11 (ADR-D03.15): one row restores the default Local plan; the frame says so.
        if (command == LocalPlans.DefaultRow)
        {
            if (Plans is { } plans && plans.RestoreReason(argument) == null && plans.Restore() == null) Frame?.Invoke()?.Say("Local plan: the default");
            return;
        }
        if (command != ViewLink.Row || ViewLink.Next(ShellLocal.Linked, argument) is not bool linked) return;
        ShellLocal.Linked = linked;
        // C24: where the mark takes a click its tooltip says so; the frame's line says the link alone.
        if (Frame?.Invoke() is not { } frame || !GodotObject.IsInstanceValid(frame)
            || ViewLink.Of(linked, frame.PressMarks.Contains(ViewLink.Glyph)) is not { } mark) return;
        var shown = new ViewMark(mark.Glyph, mark.Text, mark.Colour, mark.Tip);
        bool marked = false;
        foreach (ViewFrame view in new[] { frame.Global, frame.Local })
            if (GodotObject.IsInstanceValid(view)) marked |= view.ReplaceMarks(ViewLink.Glyph, shown);
        if (marked) frame.Say(ViewLink.Of(linked)!.Tip);
    }

    /// <summary>
    /// C1: the pieces the last sent outline marks as hovered and selected, with its revision (one outline per piece,
    /// drawn by every view's style: Global and Local), and, in sample mode, the strip's Target position and its anchors
    /// in each view as that view's anchor layer places them. Reads only.
    /// </summary>
    private static SortedDictionary<string, object?> Panels(PanelStates states)
    {
        var said = new SortedDictionary<string, object?>(StringComparer.Ordinal);
        foreach (string id in states.Known) if (states.Says(id) is var says && says != PanelStates.Id(PanelCondition.Ready)) said[id] = says;
        return said;
    }

    public void Dump(IDictionary<string, object?> line)
    {
        var views = new SortedDictionary<string, object?>(StringComparer.Ordinal)
        {
            ["outline"] = new SortedDictionary<string, object?>(StringComparer.Ordinal)
            {
                ["hover"] = ShellStyle.SentHover,
                ["selection"] = ShellStyle.SentSelection,
                ["revision"] = ShellStyle.SentRevision,
            },
            // C7: whether Global's and Local's rotation is linked.
            ["linked"] = ShellLocal.Linked,
            // ADR-D03.17 by a key: whether the preview view's stage is flipped (none where no row flips it).
            ["flipped"] = Compared?.Invoke()?.Flipped ?? D02.ShellPreview.Pair?.Flipped,
            // C18: the centre's arrangement in one line (none without a frame).
            ["centre"] = Frame?.Invoke() is { } arranged && GodotObject.IsInstanceValid(arranged) ? PaneMoves.Describe(arranged.Model.Centre) : null,
            // C20: how the pair is arranged, side by side or stacked (none without a frame).
            ["pair"] = Frame?.Invoke() is { } paired && GodotObject.IsInstanceValid(paired) ? paired.Model.PairArrangement : null,
            // C19: the layout in use, whether it is rearranged, the layouts the user saved, how often the user's store
            // was written and the session's switch (none where the frame keeps no layouts).
            ["layouts"] = Frame?.Invoke() is { Keeps: { } keeps } kept && GodotObject.IsInstanceValid(kept) ? new SortedDictionary<string, object?>(StringComparer.Ordinal)
            {
                ["in_use"] = kept.Workspace, ["rearranged"] = kept.WorkspaceModified, ["saved"] = keeps.Saved.Select(id => keeps.Name(id)).ToArray(),
                ["writes"] = keeps.Writes, ["session"] = keeps.LoadSession,
            } : null,
            // C20: the layout a program prepared (none where none is held): its id and name and whether it is stale,
            // as its chip shows them; whether its sheet is open; and, while the sheet is open, the panes it would
            // close and open, as the sheet lists them (none while it is closed: the outside review's B-8, a dump
            // holds only what is on screen). Then the layout history's step count with the newest step's name
            // (none outside sample mode).
            ["layout_preview"] = Frame?.Invoke() is { Previews: { Current: { } preview } previews } previewing && GodotObject.IsInstanceValid(previewing) ? new SortedDictionary<string, object?>(StringComparer.Ordinal)
            {
                ["id"] = preview.Id, ["name"] = preview.Name, ["stale"] = previews.Stale,
                ["closes"] = previewing.PreviewSheet is { IsOpen: true } ? previews.Closes(preview.Value).ToArray() : null,
                ["opens"] = previewing.PreviewSheet is { IsOpen: true } ? previews.Opens(preview.Value).ToArray() : null,
                ["sheet"] = previewing.PreviewSheet is { IsOpen: true },
            } : null,
            ["layout_steps"] = LayoutSteps?.Invoke() is { } stepped ? new object?[] { stepped.Count, stepped.Newest } : null,
            // C21: the line of the last layout change that the pointer did not make, as the bar shows it, with its
            // parts, and the cells that carry the one-time mark: by the model, and as the layer draws them (none
            // where the frame names no change).
            ["layout_change"] = Frame?.Invoke() is { Changes: { } changes } changing && GodotObject.IsInstanceValid(changing) ? new SortedDictionary<string, object?>(StringComparer.Ordinal)
            {
                ["line"] = changing.LayoutLine, ["kind"] = changes.Line?.Kind, ["what"] = changes.Line?.What, ["others"] = changes.Line?.Others, ["key"] = changes.Line?.Key,
                ["marked"] = changes.Marked.ToArray(), ["drawn"] = changing.ChangeMarks is { Visible: true } layer ? layer.Cells.ToArray() : System.Array.Empty<string>(),
            } : null,
            // C17: each panel that is not ready and idle, by its content and "+busy" or "+armed" (none without a frame).
            ["panels"] = Frame?.Invoke() is { } framed && GodotObject.IsInstanceValid(framed) ? Panels(framed.PanelStates) : null,
            // C10: the steps the pan has taken (a Ctrl+left drag), so a run can tell a pan from a turn.
            ["pan_steps"] = ShellJumble.Pan.Steps,
            // C25: the zoom each view is going to, as a factor of its opening, and the views whose picture is moved.
            ["zoom"] = new SortedDictionary<string, object?>(StringComparer.Ordinal) { ["Global"] = ZoomOf(ViewPresets.Global), ["Local"] = ZoomOf(ViewPresets.Local) },
            ["panned"] = new[] { ViewPresets.Global, ViewPresets.Local }.Where(Panned).Select(CameraRows.Title).ToArray(),
            // C11: the Local plan in force by its name (none without sample data), and whether Local re-frames.
            ["local_plan"] = Plans?.Current.Name,
            ["auto_frame"] = ShellLocal.AutoFrame,
            // C12: the preset each view shows by its name, and the views' pick layers (Global's, then Local's).
            ["global_preset"] = Presets?.Of(ViewPresets.Global).Present,
            ["local_preset"] = Presets?.Of(ViewPresets.Local).Present,
            ["pick_layers"] = ShellJumble.Host?.Layers.Select(layers => layers.Pick).ToArray(),
            // C13: each view's amount for the class the core draws (Global's, then Local's), and the mode each view's
            // style was last sent with.
            ["sticker_opacity"] = ShellJumble.Host?.Layers.Select(layers => layers.ClassOpacity(ClassOpacities.Drawn)).ToArray(),
            ["sent_modes"] = new[] { ShellStyle.SentGlobalMode.ToString().ToLowerInvariant(), ShellStyle.SentLocalMode.ToString().ToLowerInvariant() },
            // C2: the chart Global draws (its anchors are placed by it).
            ["chart"] = ShellHopf.Drawn == ShellHopf.Rings ? "rings" : ShellHopf.Drawn == ShellHopf.Sheet ? "sheet" : "chain",
        };
        // C25: the object object.locate selected in sample mode (none before one): its name, its orbit, where it is
        // drawn, the line object.inspect says of it, and whether each view outlines it.
        if (Sample?.Invoke() is { } looking)
        {
            var solving = looking.Solve.Demo.State;
            views["located"] = looking.Solve.Located is { } located ? new SortedDictionary<string, object?>(StringComparer.Ordinal)
            {
                ["object"] = located.Name, ["orbit"] = OrbitAtlas.Name(located.Orbit), ["at"] = OrbitAtlas.Position(located.Place(solving)),
                ["line"] = ObjectRows.Line(solving, located), ["global"] = looking.Solve.LocatedIn.Global, ["local"] = looking.Solve.LocatedIn.Local,
            } : null;
        }
        if (Sample?.Invoke() is { Places: { } places } sample)
        {
            var state = sample.Solve.Demo.State;
            views["target"] = state.Target;
            views["orbit"] = state.Orbit;
            // The rail cell opened in place (view.residuals, or the solver's own click), or none.
            views["rail_expanded"] = sample.Solve.Rail.Expanded;
            views["anchors"] = new SortedDictionary<string, object?>(StringComparer.Ordinal)
            {
                ["Global"] = Anchors(places, state, sample.Solve.GlobalAnchors),
                ["Local"] = Anchors(places, state, sample.Solve.LocalAnchors),
            };
            // C8: the block map each view draws.
            views["blocks"] = new SortedDictionary<string, object?>(StringComparer.Ordinal)
            {
                ["Global"] = Blocks(sample.Solve.GlobalBlocks),
                ["Local"] = Blocks(sample.Solve.LocalBlocks),
            };
            // C22: the state marks each view draws beside its blocks, and the Library before its block rows' names.
            views["block_marks"] = new SortedDictionary<string, object?>(StringComparer.Ordinal)
            {
                ["Global"] = BlockMarks(sample.Solve.GlobalBlocks),
                ["Local"] = BlockMarks(sample.Solve.LocalBlocks),
                ["Library"] = sample.Solve.LibraryView.IsVisibleInTree()
                    ? sample.Solve.LibraryView.ShownBlockMarks().Select(mark => Marked(mark.Record, mark.Role)).ToArray() : null,
            };
            // C10: the state arrow each view draws: its case by the ADR's letter, its two ends and its mark.
            views["arrow"] = new SortedDictionary<string, object?>(StringComparer.Ordinal)
            {
                ["Global"] = Arrow(sample.Solve.GlobalArrow),
                ["Local"] = Arrow(sample.Solve.LocalArrow),
            };
        }
        // C4: the frame-wide marks Global shows, and each shown free pane head's marks, by their words.
        if (Frame?.Invoke() is { } frame && GodotObject.IsInstanceValid(frame))
        {
            // C5: each main view's status line as shown.
            views["status_lines"] = new SortedDictionary<string, object?>(StringComparer.Ordinal)
            {
                ["Global"] = GodotObject.IsInstanceValid(frame.Global) ? frame.Global.Status.Text : null,
                ["Local"] = GodotObject.IsInstanceValid(frame.Local) ? frame.Local.Status.Text : null,
            };
            // C12: each main view's border switcher by its words (null where the view carries none), and the pick layer
            // its status line names.
            views["preset_switchers"] = new SortedDictionary<string, object?>(StringComparer.Ordinal)
            {
                ["Global"] = GodotObject.IsInstanceValid(frame.Global) ? PresetSwitcher.Of(frame.Global)?.Text : null,
                ["Local"] = GodotObject.IsInstanceValid(frame.Local) ? PresetSwitcher.Of(frame.Local)?.Text : null,
            };
            views["pick_words"] = new SortedDictionary<string, object?>(StringComparer.Ordinal)
            {
                ["Global"] = GodotObject.IsInstanceValid(frame.Global) ? frame.Global.PickLayerWords : null,
                ["Local"] = GodotObject.IsInstanceValid(frame.Local) ? frame.Local.PickLayerWords : null,
            };
            // C23: each main view's gesture row as shown (each gesture's icon and words, and how many of them carry
            // a drawn glyph), every gesture of the view on the row's tooltip, and the view's zoom as the wheel asked
            // for it with the largest factor the core's limit allows.
            views["view_lines"] = new SortedDictionary<string, object?>(StringComparer.Ordinal)
            {
                ["Global"] = ViewLine(frame.Global, HostLibrary.View),
                ["Local"] = ViewLine(frame.Local, HostLibrary.Local),
            };
            // C14: the History dock's selection, the history view's binding (null while it is closed), the main
            // pair's binding (it carries none: the pair shows the committed state) and how many pieces the last sent
            // outline marks as moved by the selected entry.
            if (Sample?.Invoke() is { } withHistory)
                views["history"] = new SortedDictionary<string, object?>(StringComparer.Ordinal)
                {
                    ["selected"] = withHistory.Demo.History.Selected,
                    ["view_binding"] = frame.Model.IsOpen(HistoryViews.Pane) ? frame.BindingOf(HistoryViews.Pane)?.Words : null,
                    ["pair_binding"] = frame.BindingOf(FrameModel.Pair)?.Words,
                    ["moved"] = ShellStyle.SentMoved,
                };
            // C16: the revision the outline words last went ahead to before its adoption (0 for none), and the
            // host's answer.
            views["style_held"] = new SortedDictionary<string, object?>(StringComparer.Ordinal)
            {
                ["revision"] = ShellStyle.HeldFor,
                ["code"] = ShellStyle.HeldCode,
            };
            views["frame_marks"] = frame.PaneMarks().Select(mark => mark.Words).ToArray();
            views["pane_marks"] = frame.FindChildren("PaneMarks", "HBoxContainer", true, false).OfType<HBoxContainer>()
                .Where(row => !row.IsQueuedForDeletion() && row.IsVisibleInTree())
                .Select(row => (object?)new SortedDictionary<string, object?>(StringComparer.Ordinal)
                {
                    ["pane"] = row.GetMeta("pane").AsString(),
                    ["words"] = row.GetChildren().OfType<Control>().Where(chip => !chip.IsQueuedForDeletion() && chip.HasMeta("words"))
                        .Select(chip => chip.GetMeta("words").AsString()).ToArray(),
                }).ToArray();
        }
        line["c_views"] = views;
        // C6 (D03-G-03): the texts on screen that do not fit their control, with D02 on (any mode).
        if (Frame?.Invoke() is { } shown && GodotObject.IsInstanceValid(shown)) line["c_fit"] = Overruns(shown);
    }

    /// <summary>
    /// C6: each visible label or button whose one-line text is wider than the control (shortened on screen), and each
    /// chip whose text touches the chip's top edge: its group (the nearest view or panel), its name and its full text.
    /// Reads only.
    /// </summary>
    private static object?[] Overruns(Control root)
    {
        var found = new List<object?>();
        void Walk(Node node, string group)
        {
            if (node is CanvasItem { Visible: false }) return;
            if (node is ViewFrame view) group = "view:" + view.ViewName;
            else if (node is PanelStateBox panel) group = "panel:" + panel.Id;
            if (node is Control control && !control.IsQueuedForDeletion() && TextOf(control) is { Length: > 0 } text)
            {
                var font = control.GetThemeFont("font");
                int size = control.GetThemeFontSize("font_size");
                float need = font.GetStringSize(text, HorizontalAlignment.Left, -1, size).X;
                bool wraps = control is Label { AutowrapMode: not TextServer.AutowrapMode.Off };
                if (!wraps && need > control.Size.X + 1)
                    found.Add(Entry(group, control, text, "shortened"));
                // A chip's text sits in the chip (SessionWidgets.Chip) or in a row in it (ViewFrame.MarkChip).
                // (ThemeTypeVariation is a StringName, so it is compared, not pattern-matched.)
                static bool Chip(Node? node) => node is PanelContainer panel && panel.ThemeTypeVariation.ToString() is "Chip" or "KeyCap" or "ViewMark";
                float top = Chip(control.GetParent()) ? control.Position.Y
                    : control.GetParent() is HBoxContainer row && Chip(row.GetParent()) ? row.Position.Y + control.Position.Y
                    : float.PositiveInfinity;
                if (top < 1 || (top < float.PositiveInfinity && font.GetHeight(size) > control.Size.Y + 1))
                    found.Add(Entry(group, control, text, "touches the chip's top edge"));
            }
            foreach (Node child in node.GetChildren()) Walk(child, group);
        }
        Walk(root, "frame");
        return found.ToArray();
    }

    private static string? TextOf(Control control) => control switch
    {
        Label label => label.Text,
        Button button => button.Text,
        _ => null,
    };

    private static object? Entry(string group, Control control, string text, string fault) =>
        new SortedDictionary<string, object?>(StringComparer.Ordinal)
        {
            ["group"] = group, ["name"] = control.Name.ToString(), ["text"] = text, ["fault"] = fault,
        };

    // A view's anchors as its layer places them, or null when the view has no anchor layer (none was built, or the frame
    // was rebuilt and the layer freed): null means "no layer", an empty list means "a layer that draws no anchor now".
    private static object?[]? Anchors(CorePlaces places, SolvingState state, AnchorLayer? layer) =>
        layer is null || !GodotObject.IsInstanceValid(layer) ? null
            : places.AnchorPlaces(state, layer.Project).Select(anchor => (object?)new SortedDictionary<string, object?>(StringComparer.Ordinal)
            {
                ["name"] = anchor.Name,
                ["x"] = anchor.X,
                ["y"] = anchor.Y,
                ["on_piece"] = anchor.OnPiece,
            }).ToArray();

    // A view's block map as its layer draws it (C8), or null when the view has no block layer or the layer is not
    // shown. A mark is a member of an outlined block or a block's one anchor: the block's name is its role's square,
    // the piece is where the mark sits, and nothing else is drawn.
    private static object?[]? Blocks(BlockLayer? layer) =>
        layer is null || !GodotObject.IsInstanceValid(layer) || !layer.Visible ? null
            : layer.Marks().Select(mark => (object?)new SortedDictionary<string, object?>(StringComparer.Ordinal)
            {
                ["block"] = mark.Block,
                ["outlined"] = mark.Outlined,
                ["piece"] = OrbitAtlas.Piece(mark.Piece),
                ["x"] = mark.X,
                ["y"] = mark.Y,
            }).ToArray();

    // The state marks a view's block layer draws (C22), or null when the view has no block layer or the layer is not
    // shown: the block and the mark's word, in the order drawn. A block in none of the three states has no entry.
    private static object?[]? BlockMarks(BlockLayer? layer) =>
        layer is null || !GodotObject.IsInstanceValid(layer) || !layer.Visible ? null
            : layer.StateMarks().Select(mark => Marked(mark.Block, mark.Role)).ToArray();

    private static object? Marked(string block, string role) => new SortedDictionary<string, object?>(StringComparer.Ordinal)
    {
        ["block"] = block,
        ["mark"] = role[(BlockStates.Group.Length + 1)..],
    };

    // A view's state arrow as its layer draws it (C10), or null when the view has no arrow layer or the layer is not
    // shown. The places are shares of the layer, as the anchors' are. The dump carries no length: none is drawn as a
    // value (ADR-D03.26).
    private static object? Arrow(ArrowLayer? layer) =>
        layer is null || !GodotObject.IsInstanceValid(layer) || !layer.Visible || layer.Shown() is not { } drawn ? null
            : new SortedDictionary<string, object?>(StringComparer.Ordinal)
            {
                ["case"] = StateArrow.Letter(drawn.Case),
                ["derived"] = drawn.Derived,
                ["head"] = Point(drawn.Head),
                ["mark"] = drawn.Mark,
                ["mark_at"] = Point(drawn.MarkAt),
                ["tail"] = Point(drawn.Tail),
            };

    private static object? Point((double X, double Y)? at) =>
        at is { } p ? new SortedDictionary<string, object?>(StringComparer.Ordinal) { ["x"] = p.X, ["y"] = p.Y } : null;
}
