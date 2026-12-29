using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// ADR-D03 C21 (ADR-D03.8; D03-F-11): a layout change that the pointer did not make says what changed.
// - Every layout, focus, maximise, density or labels step that the pointer did not make is named, a step made by
//   typing included: one line in the frame's layout row says the kind of change and what changed.
// - Each cell whose place changed carries a one-time mark in the slot layout.change.
// - A burst of typing gives one line: the kind of change, the last change, a count of the others, the key that
//   caused it and the key of layout.undo. The undo key shows only while its step is the newest.
// The solver's own pointer step is not named: it clears the line and the marks.
// K2: a pane that the window opens or closes by itself (FrameModel.Itself) is told as the window's, and marks no cell.

// What the frame shows, as far as a layout change goes: the layout in use, its stored arrangement, the pair's
// arrangement, the cells (the boxes of a layout's schematic), and the frame-wide switches. Hand: the arrangement as the
// solver left it (FrameModel.Arranged), or null where nobody tells the two apart.
public sealed record LayoutFacts(string Layout, string Name, string Arrangement, string Pair, IReadOnlyList<LayoutBox> Cells, bool Focus, bool Maximised, string Density, bool Labels, string? Hand = null);

// The line: the kind of change, the last change, how many other changes its burst holds, the key that caused the
// last one, and whether layout.undo takes the change back.
public sealed record LayoutChange(string Kind, string What, int Others, string? Key, bool Undoable);

public sealed class LayoutChanges
{
    public const string Slot = "layout.change", UndoRow = "layout.undo";
    public const string LayoutKind = "Layout", FocusKind = "Focus", MaximiseKind = "Maximise", DensityKind = "Density", LabelsKind = "Labels";
    public const string Rearranged = "panes rearranged", SideBySide = "views side by side", Stacked = "views stacked", Window = "the window";
    // Changes that follow one another within BurstSeconds are one burst. A changed cell's mark shows once, for
    // MarkSeconds, and clears with no curve.
    public const double BurstSeconds = 2, MarkSeconds = 3;
    // The line goes after this, as the frame's notices do (F30 of run 1).
    public const double LineSeconds = 6;

    private LayoutFacts? seen;
    private int notes, named, own;
    private string? notedKey;
    private double sinceChange = double.PositiveInfinity, markLeft;
    private IReadOnlyList<string> marked = Array.Empty<string>();

    // The key that runs a row now: the host sets it around the row, as a strip change's record names its key.
    public string? By { get; set; }
    // The pointer acts now: the frame sets it at a button's press or release and at a drag, and lets it go at a key
    // and at its next frame.
    public bool Pointer { get; set; }
    // Whether the window makes the change now by itself (FrameModel.ByItself).
    public Func<bool>? Itself { get; set; }
    // A pane's or a panel's title, by its id.
    public Func<string, string>? Title { get; set; }
    public LayoutChange? Line { get; private set; }
    // The cells that carry the mark now, by their ids (CellId).
    public IReadOnlyList<string> Marked => marked;
    // The line or the marks changed: the frame draws them again.
    public event Action? Changed;

    // Something of the layout changed now. Who made the change is read here, at the change, and not when the frame
    // is laid out: a key's row names its key, and a change with no key is the pointer's only while the pointer acts.
    public void Note(bool held = false)
    {
        notes++;
        if (Itself?.Invoke() == true) own++;
        if (By != null) { named++; notedKey = By; }
        else if (!Pointer && !held) named++;
    }

    // The frame is laid out again: what changed since it last was, and whether the line or the marks changed. The
    // first call only takes the arrangement in force.
    public bool See(LayoutFacts now)
    {
        LayoutFacts? before = seen; seen = now;
        bool pointer = notes > 0 && named == 0; string? key = notedKey;
        // The window's, where it made each of the changes, and no key or pointer asked for one.
        bool window = named > 0 && named == notes && own == notes && key == null;
        notes = 0; named = 0; own = 0; notedKey = null;
        if (before == null || Diff(before, now) is not { } change) return false;
        if (pointer) return Clear();
        // Where the solver's own arrangement stands, layout.undo has no step of it.
        if (window) (key, change) = (Window, change with { Cells = Array.Empty<string>(), Undoable = now.Hand == null || now.Hand != before.Hand });
        bool burst = Line != null && sinceChange <= BurstSeconds;
        Line = new LayoutChange(change.Kind, change.What, burst ? Line!.Others + 1 : 0, key, change.Undoable);
        marked = change.Cells; markLeft = marked.Count > 0 ? MarkSeconds : 0; sinceChange = 0;
        Safe.Raise(Changed);
        return true;
    }

    private bool Clear()
    {
        if (Line == null && marked.Count == 0) return false;
        Line = null; marked = Array.Empty<string>(); markLeft = 0;
        Safe.Raise(Changed);
        return true;
    }

    // Time passes: a burst ends, and a mark and then the line clear by themselves.
    public void Tick(double seconds)
    {
        sinceChange += seconds;
        if (markLeft > 0 && (markLeft -= seconds) <= 0) { marked = Array.Empty<string>(); Safe.Raise(Changed); }
        if (sinceChange >= LineSeconds) Clear();
    }

    // The line's words, about eight, or null where no line stands. undoKey is the key of layout.undo; newest is
    // whether the line's step is the newest of the layout history: the undo key shows only then.
    public string? Text(string? undoKey, bool newest) => Line is not { } line ? null : Words(line, line.Undoable && newest ? undoKey : null);

    public static string Words(LayoutChange line, string? undoKey) =>
        line.Kind + ": " + line.What + (line.Others > 0 ? " (+" + line.Others + " more)" : "") + (line.Key != null ? " by " + line.Key : "") + (undoKey is { Length: > 0 } ? "; undo " + undoKey : "");

    public static string OnOff(bool on) => on ? "on" : "off";
    public static string CellId(LayoutBox box) => box.Kind + ":" + string.Join("+", box.Panes);

    private static bool Near(double a, double b) => Math.Abs(a - b) < 1e-6;
    private static bool Same(LayoutBox a, LayoutBox b) =>
        a.Kind == b.Kind && a.Panes.SequenceEqual(b.Panes) && Near(a.X, b.X) && Near(a.Y, b.Y) && Near(a.W, b.W) && Near(a.H, b.H);

    private sealed record Found(string Kind, string What, IReadOnlyList<string> Cells, bool Undoable);

    // One change, by the first fact that differs. A layout, focus or maximise step marks each cell that is new or
    // lies elsewhere; density and labels change every cell alike, so they mark none. Each is a step of the layout
    // history, maximise too (LayoutTracker's sixth part), so layout.undo takes each back.
    private Found? Diff(LayoutFacts before, LayoutFacts now)
    {
        string[] cells = now.Cells.Where(box => !before.Cells.Any(old => Same(old, box))).Select(CellId).ToArray();
        if (now.Layout != before.Layout) return new Found(LayoutKind, now.Name, cells, true);
        if (now.Focus != before.Focus) return new Found(FocusKind, OnOff(now.Focus), cells, true);
        if (now.Maximised != before.Maximised) return new Found(MaximiseKind, OnOff(now.Maximised), cells, true);
        if (now.Arrangement != before.Arrangement) return new Found(LayoutKind, Arranged(before, now), cells, true);
        if (now.Density != before.Density) return new Found(DensityKind, now.Density, Array.Empty<string>(), true);
        if (now.Labels != before.Labels) return new Found(LabelsKind, OnOff(now.Labels), Array.Empty<string>(), true);
        return null;
    }

    private static IEnumerable<string> Panes(LayoutFacts facts) => facts.Cells.Where(box => box.Kind != LayoutPreviews.ViewKind).SelectMany(box => box.Panes);

    // What a change within one layout did: the panes it opened, else those it closed, else the pair's arrangement.
    private string Arranged(LayoutFacts before, LayoutFacts now)
    {
        string[] was = Panes(before).ToArray(), shown = Panes(now).ToArray();
        string[] opened = shown.Except(was).ToArray(), closed = was.Except(shown).ToArray();
        if (opened.Length > 0) return "opened " + Titles(opened);
        if (closed.Length > 0) return "closed " + Titles(closed);
        if (now.Pair != before.Pair) return now.Pair == "side" ? SideBySide : Stacked;
        return Rearranged;
    }

    private string Titles(IReadOnlyList<string> ids) => string.Join(", ", ids.Select(id => Title?.Invoke(id) ?? id));
}
