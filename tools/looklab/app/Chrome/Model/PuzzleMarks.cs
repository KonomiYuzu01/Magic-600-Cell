using System;
using System.Collections.Generic;
using System.Globalization;

namespace Magic600.Chrome;

// K2: marks drawn on the puzzle itself by a solver's own tool (layout "puzzle"), over Global and Local beneath Target,
// buffers, Wanted and found place. Pure model without Godot: stale/solve/choice/text/jumble/author gating, hide toggle,
// pane projection with zero rebuild when nothing changed, <=12 label rule, and out-of-sight readout line.
public readonly record struct PuzzleMark(int Row, int Piece, string Kind, int? Place, string? Status, string? Label);
public readonly record struct PlacedPuzzleMark(int Row, string Kind, double X, double Y, string? Label, string? Status, bool Stressed, bool ShowLabel);
public readonly record struct PlacedPuzzleEdge(double FromX, double FromY, double ToX, double ToY, bool Stressed);

public sealed class PuzzleMarks
{
    public const int InlineLabelLimit = 12, MaxMarks = 64, MaxEdges = 64;

    private SolveMoment? present, acceptedMoment;
    private OwnDrawing? drawing;
    private ulong acceptedGen, acceptedAdopted;
    private int drawnKey;
    private bool hasDrawn;

    public bool Hidden { get; private set; }
    public bool Active { get; private set; }
    public string? Line { get; private set; }
    public IReadOnlyList<PlacedPuzzleMark> Marks { get; private set; } = Array.Empty<PlacedPuzzleMark>();
    public IReadOnlyList<PlacedPuzzleEdge> Edges { get; private set; } = Array.Empty<PlacedPuzzleEdge>();
    public int OutOfSight { get; private set; }
    public int BuildCount { get; private set; }

    private static bool SameState(SolveMoment a, SolveMoment b) =>
        (a.Opening, a.Session, a.Epoch, a.Identity, a.Mode, a.State, a.Digest, a.Protection)
        == (b.Opening, b.Session, b.Epoch, b.Identity, b.Mode, b.State, b.Digest, b.Protection);

    public void Take(CommandReceipt receipt)
    {
        SolveMoment? was = present, now = receipt.Moment;
        present = now;
        if (now == null || was == null || (now.Opening, now.Session, now.Epoch) != (was.Opening, was.Session, was.Epoch)
            || (receipt.Row == "session.reset" && receipt.Outcome == CommandOutcome.Committed))
            Drop(resetHidden: true, forgetGen: true);
        else if (acceptedMoment != null && !SameState(acceptedMoment, now))
            Drop(resetHidden: false, forgetGen: false);
    }

    public void Close() { present = null; Drop(resetHidden: true, forgetGen: true); }

    public bool ToggleHidden()
    {
        Hidden = !Hidden; hasDrawn = false;
        if (Hidden) ClearPlaced();
        return Hidden;
    }

    public void Sync(OwnView view, SolveMoment? moment, ulong adopted)
    {
        if (moment != null) present = moment;
        if (present is not { Mode: "jumble_off" } now || view.Drawing is not { Puzzle: true } d
            || view.Stale != null || d.Author is not ("own" or "forked_built_in")
            || d.PuzzleMarks.Count > MaxMarks || d.Edges.Count > MaxEdges)
        { Drop(resetHidden: false, forgetGen: view.Drawing == null); return; }
        if (d.Generation != acceptedGen) { (acceptedGen, acceptedMoment, acceptedAdopted, drawing, hasDrawn) = (d.Generation, now, adopted, d, false); }
        else if (acceptedMoment == null || !SameState(acceptedMoment, now) || acceptedAdopted != adopted) { Drop(resetHidden: false, forgetGen: false); return; }
        else if (drawing == null) { Active = false; return; }
        Active = !Hidden;
        if (!Active) ClearPlaced();
    }

    public bool Project(long viewsKey, int paneCount, Func<int, int, (double X, double Y)?> spot, int chosen, int? hoveredPlace, int? hoveredPiece)
    {
        int key = HashCode.Combine(viewsKey, Active, drawing?.Generation ?? 0, chosen, hoveredPlace ?? -1, hoveredPiece ?? -1, Hidden);
        if (hasDrawn && key == drawnKey) return false;
        (hasDrawn, drawnKey) = (true, key); BuildCount++;
        if (!Active || drawing is not { } d) { ClearPlaced(); return true; }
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
                if (spot(p, pos) is not { } pt) continue;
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
                if (spot(p, fp) is { } a && spot(p, tp) is { } b) placedEdges.Add(new PlacedPuzzleEdge(a.X, a.Y, b.X, b.Y, stressed));
        }
        (OutOfSight, Marks, Edges) = (total - inView, placedMarks, placedEdges);
        string count = total.ToString("N0", CultureInfo.InvariantCulture) + (total == 1 ? " mark" : " marks");
        Line = total == 0 ? null : OutOfSight > 0 ? $"{d.Module}: {count}, {OutOfSight.ToString("N0", CultureInfo.InvariantCulture)} not in view" : $"{d.Module}: {count}";
        return true;
    }

    private void Drop(bool resetHidden, bool forgetGen)
    {
        if (resetHidden) Hidden = false;
        if (forgetGen) acceptedGen = 0;
        (Active, drawing, acceptedMoment, acceptedAdopted, hasDrawn) = (false, null, null, 0, false);
        ClearPlaced();
    }

    private void ClearPlaced()
    {
        if (Marks.Count > 0) Marks = Array.Empty<PlacedPuzzleMark>();
        if (Edges.Count > 0) Edges = Array.Empty<PlacedPuzzleEdge>();
        (OutOfSight, Line) = (0, null);
    }
}
