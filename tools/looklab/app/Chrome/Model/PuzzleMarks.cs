using System;
using System.Collections.Generic;
using System.Globalization;

namespace Magic600.Chrome;

// K2: marks drawn on the puzzle itself by a solver's own tool (layout "puzzle"), over Global and Local beneath Target,
// buffers, Wanted and found place. Pure model without Godot: stale/solve/choice/text/jumble/author/adoption gating,
// split-Local layer check, drawn-Global rect, zero-alloc still steps, front-first mark hover, and readout line sync.
public readonly record struct PuzzleMark(int Row, int Piece, string Kind, int? Place, string? Status, string? Label);
public readonly record struct PlacedPuzzleMark(int Row, string Kind, double X, double Y, string? Label, string? Status, bool Stressed, bool ShowLabel);
public readonly record struct PlacedPuzzleEdge(double FromX, double FromY, double ToX, double ToY, bool Stressed);

/// <summary>The inside layers of Local's cut slice as the host took them, by the revision that each was sent for. A press
/// sends the layer of the coming state before that is on the screen, so the layer of a picture is the one that was sent for it.</summary>
public sealed class SentLayers
{
    public const int Kept = 8;
    private readonly List<(ulong Revision, byte[]? Inside)> sent = new();
    public int Version { get; private set; }

    public void Took(ulong revision, byte[]? inside)
    {
        sent.RemoveAll(one => one.Revision == revision);
        if (sent.Count == Kept) sent.RemoveAt(0);
        sent.Add((revision, inside));
        Version++;
    }

    public byte[]? At(ulong revision)
    {
        foreach (var one in sent) if (one.Revision == revision) return one.Inside;
        return null;
    }

    public void Clear() { sent.Clear(); Version++; }
}

public sealed class PuzzleMarks
{
    public const int InlineLabelLimit = 12, MaxMarks = 64, MaxEdges = 64;
    public const double HoverRadiusPx = 12.0;

    private readonly List<(ulong Revision, SolveMoment Moment)> revisions = new();
    private SolveMoment? present;
    private OwnDrawing? drawing;
    private int projKey;
    private bool hasProj;
    private double lastPointerX = double.NaN, lastPointerY = double.NaN;

    public bool Hidden { get; private set; }
    public bool Active { get; private set; }
    public string? Line { get; private set; }
    public IReadOnlyList<PlacedPuzzleMark> Marks { get; private set; } = Array.Empty<PlacedPuzzleMark>();
    public IReadOnlyList<PlacedPuzzleEdge> Edges { get; private set; } = Array.Empty<PlacedPuzzleEdge>();
    public int OutOfSight { get; private set; }
    public int BuildCount { get; private set; }
    public int HoveredIndex { get; private set; } = -1;

    /// <summary>Whether <paramref name="paneName"/> draws a slot at <paramref name="position"/> under the current split
    /// slice (styled.hlsl:42, ShellSlice.cs:264). Shared by puzzle marks and strip squares.</summary>
    public static bool PaneDrawsSlot(string paneName, bool split, int position, byte[]? inside)
    {
        if (!split || paneName is not ("Local" or "Local inside")) return true;
        bool isInside = inside != null && (uint)position < (uint)inside.Length && inside[position] != 0;
        return paneName == "Local inside" ? isInside : !isInside;
    }

    /// <summary>Counts a view that is drawn: its name and all its numbers. The lists and the chart are functions or
    /// references, so the lists are counted by what is in them and the chart by its camera (Shell.Piece.cs).</summary>
    public static void Count(ref HashCode seen, string name, CoreView view)
    {
        seen.Add(name);
        seen.Add(view with { Q = Array.Empty<double>(), FocusPole = null, Chart = null });
        foreach (var number in view.Q) seen.Add(number);
        foreach (var number in view.FocusPole ?? Array.Empty<double>()) seen.Add(number);
    }

    /// <summary>The rectangle Global actually draws into (Shell.cs GripPanes): the pane layout when one stands, else
    /// the last settled surface area rather than an ahead chrome opening.</summary>
    public static PaneRect DrawnGlobalRect(PaneRect? layoutGlobal, PaneRect? panedGlobal, PaneRect area, PaneRect opening) =>
        layoutGlobal is { } pane ? new PaneRect(pane.X + area.X, pane.Y + area.Y, pane.Width, pane.Height)
        : panedGlobal is { Width: > 0, Height: > 0 } drawn ? drawn
        : area is { Width: > 0, Height: > 0 } ? area : opening;

    private static bool MatchesState(OwnDrawing d, SolveMoment m) =>
        d.State is { } s && d.Digest is { } dg && m.State == s && m.Digest == dg;

    private SolveMoment? MomentAt(ulong adopted)
    {
        if (revisions.Count == 0) return null;
        if (revisions[^1].Revision > 0 && adopted > revisions[^1].Revision) return null;
        for (int i = revisions.Count - 1; i >= 0; i--)
            if (revisions[i].Revision <= adopted) return revisions[i].Moment;
        return null;
    }

    public void Take(CommandReceipt receipt)
    {
        SolveMoment? was = present, now = receipt.Moment;
        present = now;
        if (now == null || was == null || (now.Opening, now.Session, now.Epoch) != (was.Opening, was.Session, was.Epoch)
            || (receipt.Row == "session.reset" && receipt.Outcome == CommandOutcome.Committed))
        {
            revisions.Clear();
            Drop(resetHidden: true);
            if (now != null) revisions.Add((receipt.EngineRevision, now));
            return;
        }
        if (revisions.Count > 0 && revisions[^1].Revision == receipt.EngineRevision) revisions[^1] = (receipt.EngineRevision, now);
        else { if (revisions.Count >= 64) revisions.RemoveAt(0); revisions.Add((receipt.EngineRevision, now)); }
        if (drawing != null && !MatchesState(drawing, now)) Drop(resetHidden: false);
    }

    public void Close() { present = null; revisions.Clear(); Drop(resetHidden: true); }

    public bool ToggleHidden()
    {
        Hidden = !Hidden; hasProj = false;
        if (Hidden) ClearPlaced();
        return Hidden;
    }

    // Only a program that read choices goes stale when choices change (programs.rs); one that did not keeps its drawing.
    public void Sync(OwnView view, SolveMoment? moment, ulong adopted)
    {
        if (moment != null) present = moment;
        if (present is not { Mode: "jumble_off" } now || view.Drawing is not { Puzzle: true } d
            || view.Stale != null || d.Author is not ("own" or "forked_built_in")
            || d.PuzzleMarks.Count > MaxMarks || d.Edges.Count > MaxEdges
            || !MatchesState(d, now) || MomentAt(adopted) is not { Mode: "jumble_off" } shown || !MatchesState(d, shown))
        { Drop(resetHidden: false); return; }
        drawing = d;
        Active = !Hidden;
        if (!Active) { hasProj = false; ClearPlaced(); }
    }

    /// <summary>Updates placed marks and hover without calling <paramref name="getPanes"/> or allocating on still steps.</summary>
    public bool Step<TPanes>(long viewsStamp, int chosen, double pointerX, double pointerY, int colourVersion,
        Func<TPanes> getPanes, Func<TPanes, int> paneCount, Func<TPanes, int, int, (double X, double Y)?> spot)
    {
        int key = HashCode.Combine(viewsStamp, Active, drawing?.Generation ?? 0, chosen, Hidden, colourVersion);
        if (hasProj && key == projKey)
        {
            if (!Active || drawing is not { PuzzleMarks.Count: > InlineLabelLimit }
                || (pointerX == lastPointerX && pointerY == lastPointerY)) return false;
            (lastPointerX, lastPointerY) = (pointerX, pointerY);
            int hit = HoverAt(pointerX, pointerY);
            if (hit == HoveredIndex) return false;
            HoveredIndex = hit;
            return true;
        }
        (hasProj, projKey) = (true, key); BuildCount++;
        if (!Active || drawing is not { } d) { ClearPlaced(); return true; }
        TPanes panes = getPanes();
        BuildPlaced(d, paneCount(panes), panes, spot, chosen, null, null);
        (lastPointerX, lastPointerY) = (pointerX, pointerY);
        HoveredIndex = d.PuzzleMarks.Count > InlineLabelLimit ? HoverAt(pointerX, pointerY) : -1;
        return true;
    }

    public bool Project(long viewsKey, int paneCount, Func<int, int, (double X, double Y)?> spot, int chosen, int? hoveredPlace, int? hoveredPiece)
    {
        int key = HashCode.Combine(viewsKey, Active, drawing?.Generation ?? 0, chosen, hoveredPlace ?? -1, hoveredPiece ?? -1, Hidden);
        if (hasProj && key == projKey) return false;
        (hasProj, projKey) = (true, key); BuildCount++;
        if (!Active || drawing is not { } d) { ClearPlaced(); return true; }
        BuildPlaced(d, paneCount, spot, static (fn, p, pos) => fn(p, pos), chosen, hoveredPlace, hoveredPiece);
        HoveredIndex = -1;
        return true;
    }

    private void BuildPlaced<TPanes>(OwnDrawing d, int paneCount, TPanes panes, Func<TPanes, int, int, (double X, double Y)?> spot, int chosen, int? hoveredPlace, int? hoveredPiece)
    {
        int total = d.PuzzleMarks.Count, inView = 0;
        bool inlineLabels = total <= InlineLabelLimit;
        var placedMarks = new List<PlacedPuzzleMark>(total * Math.Max(1, paneCount));
        var placedEdges = new List<PlacedPuzzleEdge>(d.Edges.Count * Math.Max(1, paneCount));
        for (int i = 0; i < total; i++)
        {
            PuzzleMark m = d.PuzzleMarks[i];
            if (m.Place is not { } pos) continue;
            bool seen = false, stressed = i == chosen;
            bool showLabel = !string.IsNullOrEmpty(m.Label) && (inlineLabels || hoveredPlace == pos || (m.Kind == "piece" && hoveredPiece == m.Piece));
            for (int p = 0; p < paneCount; p++)
            {
                if (spot(panes, p, pos) is not { } pt) continue;
                seen = true; placedMarks.Add(new PlacedPuzzleMark(m.Row, m.Kind, pt.X, pt.Y, m.Label, m.Status, stressed, showLabel));
            }
            if (seen) inView++;
        }
        for (int e = 0; e < d.Edges.Count; e++)
        {
            var (from, to) = d.Edges[e];
            if (d.PuzzleMarks[from].Place is not { } fp || d.PuzzleMarks[to].Place is not { } tp) continue;
            bool stressed = from == chosen || to == chosen;
            for (int p = 0; p < paneCount; p++)
                if (spot(panes, p, fp) is { } a && spot(panes, p, tp) is { } b) placedEdges.Add(new PlacedPuzzleEdge(a.X, a.Y, b.X, b.Y, stressed));
        }
        (OutOfSight, Marks, Edges) = (total - inView, placedMarks, placedEdges);
        string count = total.ToString("N0", CultureInfo.InvariantCulture) + (total == 1 ? " mark" : " marks");
        Line = total == 0 ? null : OutOfSight > 0 ? $"{d.Module}: {count}, {OutOfSight.ToString("N0", CultureInfo.InvariantCulture)} not in view" : $"{d.Module}: {count}";
    }

    /// <summary>Nearest placed mark within <paramref name="radius"/> pixels, front first (reverse draw order).</summary>
    public int HoverAt(double x, double y, double radius = HoverRadiusPx)
    {
        double best = radius * radius; int hit = -1;
        for (int i = Marks.Count - 1; i >= 0; i--)
        {
            double dx = x - Marks[i].X, dy = y - Marks[i].Y, d2 = dx * dx + dy * dy;
            if (d2 <= best && (hit < 0 || d2 < best)) { best = d2; hit = i; }
        }
        return hit;
    }

    public bool LabelShown(int index) =>
        index >= 0 && index < Marks.Count && !string.IsNullOrEmpty(Marks[index].Label) && (Marks[index].ShowLabel || index == HoveredIndex);

    /// <summary>Synchronizes the readout line text and colour version together so recolouring never orphans a stale line.</summary>
    public bool SyncLine(int colourVersion, ref string? shownLine, ref int shownColour)
    {
        if (Line == shownLine && colourVersion == shownColour) return false;
        (shownLine, shownColour) = (Line, colourVersion);
        return true;
    }

    private void Drop(bool resetHidden)
    {
        if (resetHidden) Hidden = false;
        (Active, drawing, hasProj) = (false, null, false);
        ClearPlaced();
    }

    private void ClearPlaced()
    {
        if (Marks.Count > 0) Marks = Array.Empty<PlacedPuzzleMark>();
        if (Edges.Count > 0) Edges = Array.Empty<PlacedPuzzleEdge>();
        (OutOfSight, Line, HoveredIndex) = (0, null, -1);
    }
}
