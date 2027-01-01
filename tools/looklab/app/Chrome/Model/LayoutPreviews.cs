using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// ADR-D03 C20 (ADR-D03.6; D03-F-12): a layout that a program prepares.
// - A program re-tiles only with a whole layout value, in the form the frame's own store writes (FrameModel.Store).
//   Preparing it changes nothing: the value is held as a preview, with an id and the layout revision it was read at.
// - One validator checks it, the frame's own (FrameModel.Apply), on a copy of the frame; a value it refuses is
//   refused whole and nothing is held.
// - The preview shows as a chip in the frame's layout row; the chip opens a schematic of named boxes that marks the
//   panes the layout would close, with Apply and Dismiss.
// - Apply is the solver's action. It uses the held value and never a name; the host makes it one step of the layout
//   history. A preview is stale after any layout change, and a stale preview is not applied: the program runs again.
//   A layout change is a change of the frame's stored arrangement, of the maximised pair, or of a part of the layout
//   the frame model does not hold (the layout in use, the density, the labels), which the host names (Rest).
// No layout value is stored before its payload packet exists (K2): previews live on sample data, in memory.
// - A customisation that a script prepares (K2 C2) is one preview too: beside the arrangement it lists what the same Apply
//   changes in the layouts, the keys and the appearance, and the host holds and commits it, by its number.
public sealed record LayoutPreview(string Id, string Name, string Source, string Value, int Revision);

// One thing that a customisation changes beside the arrangement: what it is, what stands now where that is said, and what
// will stand.
public sealed record PreviewChange(string What, string? Before, string After);

// One box of a layout's schematic, in fractions of the frame: an open dock panel, one of the two main views, or a
// group of panes with its tabs.
public sealed record LayoutBox(string Kind, IReadOnlyList<string> Panes, double X, double Y, double W, double H);

public sealed class LayoutPreviews : IDisposable
{
    // The layout row's argument that applies a preview (work.layout.set): "preview:<id>".
    public const string ApplyRow = "work.layout.set", Argument = "preview:";
    public const string DockKind = "dock", ViewKind = "view", PaneKind = "pane";
    public const string Global = "Global", Local = "Local";
    // A dock's share of the schematic: a side dock's width and the bottom dock's height.
    public const double SideShare = .18, BottomShare = .24;
    public const string NoPreview = "no layout is prepared", Same = "the layout is arranged so already";

    private readonly FrameModel model;
    private readonly Action watch;
    private Func<string>? rest;
    private string seen;
    private int revision;

    public LayoutPreview? Current { get; private set; }
    // What the held preview changes beside the arrangement, and the host's number of a customisation's preview: null for a
    // layout that only this frame holds.
    private (IReadOnlyList<PreviewChange> Changes, ulong? Overlay) beside = (Array.Empty<PreviewChange>(), null);
    public IReadOnlyList<PreviewChange> Changes => Current == null ? Array.Empty<PreviewChange>() : beside.Changes;
    public ulong? Overlay => Current == null ? null : beside.Overlay;
    // The layout revision: it moves with every layout change. It is read at each change of the frame model and each
    // time it is asked for, so a change of the host's part is seen whoever asks.
    public int Revision { get { Look(); return revision; } }
    public bool Stale => Current != null && Current.Revision != Revision;
    // A preview was prepared, applied or dismissed: the frame draws its bar again.
    public event Action? Changed;

    // The parts of the layout the frame model does not hold, as the host reads them now. A host with none leaves it
    // out. Giving it, or taking it away, is no layout change.
    public Func<string>? Rest
    {
        get => rest;
        set { Look(); rest = value; seen = Signature(); }
    }

    public LayoutPreviews(FrameModel model)
    {
        this.model = model; seen = Signature();
        watch = Look;
        model.Changed += watch;
    }

    private string Signature() => model.Store() + "\n" + (model.PairMaximised ? "maximised" : "") + "\n" + rest?.Invoke();

    // Looks at the layout: a difference from what was seen last is one more revision.
    public void Look()
    {
        string now = Signature();
        if (now != seen) { seen = now; revision++; }
    }

    // Let go: it listens to the frame model no more.
    public void Dispose() => model.Changed -= watch;

    // The frame's arrangement on a model of its own, with the frame's dock panels: what a program changes and what
    // the validator runs on, so nothing of the frame moves.
    private FrameModel Copy() => CopyOf(model);

    public static FrameModel CopyOf(FrameModel model)
    {
        var copy = new FrameModel { Gone = model.Gone };
        foreach (var dock in model.Docks) foreach (string panel in dock.Value.Panels) copy.AddDockPanel(dock.Key, panel);
        copy.Apply(model.Store());
        return copy;
    }

    // A program prepares a layout by its change to the arrangement in force: the change is made on a copy, and the
    // whole value that results is held.
    public string? Prepare(string id, string name, string source, Func<FrameModel, bool> change)
    {
        FrameModel copy = Copy();
        if (!change(copy)) return copy.Refusal ?? "the layout cannot be arranged so";
        return Prepare(id, name, source, copy.Store());
    }

    // A program prepares a layout by its whole value. Why it is not held, or null. A new preview takes the place of
    // the one that was held.
    public string? Prepare(string id, string name, string source, string value) => Prepare(id, name, source, value, Array.Empty<PreviewChange>(), null, null);

    // A customisation's preview: the arrangement that will stand, what else changes, the layout it shows where it names
    // one, and the host's number.
    public string? Prepare(string id, string name, string source, string value, IReadOnlyList<PreviewChange> changes, string? layout, ulong? overlay)
    {
        FrameModel probe = Copy();
        if (!probe.Apply(value)) return probe.Refusal;
        if (probe.Plain() == model.Plain() && changes.Count == 0 && layout == null) return Same;
        (Current, beside) = (new LayoutPreview(id, name, source, value, Revision), (changes.ToArray(), overlay));
        Safe.Raise(Changed);
        return null;
    }

    public static string? IdOf(string? argument) =>
        argument != null && argument.StartsWith(Argument, StringComparison.Ordinal) && argument.Length > Argument.Length ? argument.Substring(Argument.Length) : null;

    public static string StaleReason(LayoutPreview preview) => "the layout changed after " + preview.Name + " was prepared; run " + preview.Id + " again";

    public string? ApplyReason(string? id = null) =>
        Current == null ? NoPreview : id != null && id != Current.Id ? "no layout preview is named " + id : Stale ? StaleReason(Current) : null;

    // Apply, the solver's action: the held value goes to the frame through the frame's own validator, and the preview
    // is spent. Why nothing was applied, or null.
    public string? Apply(string? id = null)
    {
        if (ApplyReason(id) is { } reason) return reason;
        if (!model.Apply(Current!.Value)) return model.Refusal;
        Current = null;
        Safe.Raise(Changed);
        return null;
    }

    public bool Dismiss()
    {
        if (Current == null) return false;
        Current = null;
        Safe.Raise(Changed);
        return true;
    }

    public static string ChipText(LayoutPreview preview, bool stale) => "Layout: " + preview.Name + (stale ? " (stale)" : "");
    public static string ChipTip(LayoutPreview preview, bool stale) =>
        "A layout prepared by " + preview.Id + " (" + preview.Source + "). " + (stale ? "Stale: " + StaleReason(preview) : "Open it to see what it would change; nothing moves before Apply");
    public static string PreparedLine(LayoutPreview preview) => preview.Name + ": a layout is prepared; its chip in the top bar opens it";
    public const string AppliedWords = "Applied the layout ";
    public static string AppliedLine(LayoutPreview preview) => AppliedWords + preview.Name;
    // The notice of an applied layout: a layout step taken after it withdraws that line and no other (the read of
    // the outside review's U-13: an unrelated warning stays).
    public static bool IsApplied(string notice) => notice.StartsWith(AppliedWords, StringComparison.Ordinal);
    public static string DismissedLine(LayoutPreview preview) => "Dismissed the layout " + preview.Name;
    public static string StepName(LayoutPreview preview) => "Layout preview: " + preview.Name;
    public static string ClosesLine(IReadOnlyList<string> titles) => titles.Count == 0 ? "Closes no pane" : "Closes: " + string.Join(", ", titles);

    public static string ChangeLine(PreviewChange change) =>
        change.What + ": " + (change.Before == null || change.Before == change.After ? change.After : change.Before + StripDelta.Arrow + change.After);

    // K2 C2: the layouts of a frame that stands in `inUse` become `next`, the solver's overlay over the shipped ones. The
    // layouts whose own arrangement is another now, as this frame stores it, the ones that are gone among them; and the
    // layout to show: the one asked for, else the one in use while it is there, else the first.
    public static (IReadOnlyList<string> Changed, string Show) Taking(FrameModel model, WorkspaceSet now, WorkspaceSet next, string inUse, string? show)
    {
        FrameModel probe = CopyOf(model);
        string? Own(WorkspaceSet set, string id) => !set.Stored.TryGetValue(id, out string? stored) ? null : probe.Apply(stored) ? probe.Store() : stored;
        string shown = show != null && next.Stored.ContainsKey(show) ? show : next.Stored.ContainsKey(inUse) || !now.Stored.ContainsKey(inUse) ? inUse : next.Order[0];
        return (now.Order.Union(next.Order).Where(id => Own(now, id) != Own(next, id)).ToArray(), shown);
    }

    // ----- the schematic -----

    // The boxes of the prepared layout, as this frame would show it.
    public IReadOnlyList<LayoutBox> Boxes(string value)
    {
        FrameModel probe = Copy();
        return probe.Apply(value) ? Boxes(probe) : Array.Empty<LayoutBox>();
    }

    public static IReadOnlyList<LayoutBox> Boxes(FrameModel shown)
    {
        var boxes = new List<LayoutBox>();
        if (shown.FocusMode) { Views(shown, 0, 0, 1, 1, boxes); return boxes; }
        double left = shown.Docks[DockSide.Left].Open != null ? SideShare : 0, right = shown.Docks[DockSide.Right].Open != null ? SideShare : 0;
        double bottom = shown.Docks[DockSide.Bottom].Open != null ? BottomShare : 0;
        if (left > 0) boxes.Add(new LayoutBox(DockKind, new[] { shown.Docks[DockSide.Left].Open! }, 0, 0, left, 1));
        if (right > 0) boxes.Add(new LayoutBox(DockKind, new[] { shown.Docks[DockSide.Right].Open! }, 1 - right, 0, right, 1));
        if (bottom > 0) boxes.Add(new LayoutBox(DockKind, new[] { shown.Docks[DockSide.Bottom].Open! }, left, 1 - bottom, 1 - left - right, bottom));
        // The maximised pair takes the centre (C21); a stored layout never holds it, so a preview's boxes never do.
        if (shown.PairMaximised) Views(shown, left, 0, 1 - left - right, 1 - bottom, boxes);
        else if (shown.Corner is { } corner)
        {
            // The room's work, and at its right the picture of the two views, one over the other, with the panes of their side under it.
            double middle = 1 - left - right, high = 1 - bottom, wide = middle * FrameFit.CornerShare, at = left + middle - wide, under = corner.Under.Count == 0 ? 0 : high * FrameFit.UnderShare;
            Walk(shown, corner.Work, left, 0, middle - wide, high, boxes);
            Stacked(at, 0, wide, high - under, .5, boxes);
            for (int i = 0; i < corner.Under.Count; i++) boxes.Add(new LayoutBox(PaneKind, corner.Under[i].Tabs.Where(tab => !shown.Gone(tab)).ToArray(), at, high - under + under * i / corner.Under.Count, wide, under / corner.Under.Count));
        }
        else Walk(shown, shown.Seen, left, 0, 1 - left - right, 1 - bottom, boxes);
        return boxes;
    }

    private static void Walk(FrameModel shown, PaneNode node, double x, double y, double w, double h, List<LayoutBox> boxes)
    {
        if (!node.IsSplit)
        {
            if (node.Tabs.Contains(FrameModel.Pair)) Views(shown, x, y, w, h, boxes);
            else boxes.Add(new LayoutBox(PaneKind, node.Tabs.Where(tab => !shown.Gone(tab)).ToArray(), x, y, w, h));
        }
        else if (node.Horizontal) { Walk(shown, node.A!, x, y, w * node.Ratio, h, boxes); Walk(shown, node.B!, x + w * node.Ratio, y, w * (1 - node.Ratio), h, boxes); }
        else { Walk(shown, node.A!, x, y, w, h * node.Ratio, boxes); Walk(shown, node.B!, x, y + h * node.Ratio, w, h * (1 - node.Ratio), boxes); }
    }

    // The locked pair: Global first, side by side or stacked, by the pair's ratio.
    private static void Views(FrameModel shown, double x, double y, double w, double h, List<LayoutBox> boxes)
    {
        double share = shown.PairRatio;
        if (shown.PairArrangement == "side")
        {
            boxes.Add(new LayoutBox(ViewKind, new[] { Global }, x, y, w * share, h)); boxes.Add(new LayoutBox(ViewKind, new[] { Local }, x + w * share, y, w * (1 - share), h));
        }
        else Stacked(x, y, w, h, share, boxes);
    }
    private static void Stacked(double x, double y, double w, double h, double share, List<LayoutBox> boxes)
    { boxes.Add(new LayoutBox(ViewKind, new[] { Global }, x, y, w, h * share)); boxes.Add(new LayoutBox(ViewKind, new[] { Local }, x, y + h * share, w, h * (1 - share))); }

    // What a layout shows besides the pair: each dock's open panel and every pane of the centre, tabs included.
    private static IEnumerable<string> Shown(FrameModel shown) =>
        shown.FocusMode ? Array.Empty<string>() : shown.Docks.Values.Where(dock => dock.Open != null).Select(dock => dock.Open!).Concat(shown.Centre.Panes().Where(pane => pane != FrameModel.Pair));

    // The panes the prepared layout would close: shown now, and not by it.
    public IReadOnlyList<string> Closes(string value)
    {
        FrameModel probe = Copy();
        return probe.Apply(value) ? Shown(model).Except(Shown(probe)).ToArray() : Array.Empty<string>();
    }

    // The panes it would open: shown by it, and not now.
    public IReadOnlyList<string> Opens(string value)
    {
        FrameModel probe = Copy();
        return probe.Apply(value) ? Shown(probe).Except(Shown(model)).ToArray() : Array.Empty<string>();
    }
}
