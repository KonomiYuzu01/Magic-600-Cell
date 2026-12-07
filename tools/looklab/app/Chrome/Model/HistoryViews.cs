using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// ADR-D03.16 (C14; T2-Q2 (3), T2-K3; D03-C-03, C-06 part): selecting a History entry drives the history views, which
// are free views bound to a history position (ADR-D01.42); hover drives nothing. The main pair never shows a past
// state (ADR-D01.40): it keeps the committed state and outlines where the pieces the selected entry moved are now.
// History views are unavailable in a Jumble session. On sample data a history view says its position in words (the
// core opens no snapshot until K2), and the pieces an entry moved are the sample status map's.
public static class HistoryViews
{
    public const string Pane = "history.view", Title = "History view";
    // The table's rows that open and close a further view, and the source this view names.
    public const string OpenRow = "view.open", CloseRow = "view.close", Source = "history";
    public const string InJumble = "history views are not available in a Jumble session";
    public const string AlreadyOpen = "the history view is already open", NotOpen = "no history view is open";
    public const string NoSnapshot = "Sample data: the past state is drawn here once the core opens a snapshot (K2).";
    public const string NoSelection = "No History entry is selected. Select one in the History dock.";
    // The art hooks list's slot for the outline; until a style slot of its own, the cue is D02's for a moved set.
    public const string OutlineSlot = "outline.history.moved";

    // Why a row cannot run now, or null. `jumble`: a Jumble session; `open`: whether the history view is open.
    public static string? Reason(string command, bool jumble, bool open) =>
        jumble ? InJumble : command == OpenRow ? (open ? AlreadyOpen : null) : open ? null : NotOpen;

    // The moves before an entry and the moves it holds, or null when the line has no such entry.
    public static (int First, int Count)? Span(MoveHistory moves, string? entry)
    {
        int first = 0;
        foreach (HistoryEntry e in moves.Entries)
        {
            if (e.Id == entry) return (first, e.Moves.Count);
            first += e.Moves.Count;
        }
        return null;
    }

    public static int Count(MoveHistory moves) => moves.Entries.Sum(e => e.Moves.Count);

    // The head's position, in moves: the applied entries' moves, less the moves undone inside the last of them.
    public static ViewBinding Head(MoveHistory moves) =>
        ViewBinding.At(moves.Entries.Take(moves.Cursor).Sum(e => e.Moves.Count) - moves.Inner, Count(moves));

    // The binding of a history view: the state after the selected entry's last move, or the head with no selection.
    public static ViewBinding Binding(MoveHistory moves, string? selected) =>
        Span(moves, selected) is { } span ? ViewBinding.At(span.First + span.Count, Count(moves)) : Head(moves);

    // The pieces the selected entry moved, by the sample status map (move i of the history stands for the map's entry
    // i modulo their count), or null with no selection or no map. Nothing here reads or changes a state.
    public static bool[]? Moved(MoveHistory moves, string? selected, StatusPatterns.SampleMap? map, int pieceCount)
    {
        if (map == null || Span(moves, selected) is not { } span) return null;
        var moved = new bool[pieceCount];
        for (int move = span.First; move < span.First + span.Count; move++)
            foreach (int piece in map.Moves[move % map.Moves.Count]) moved[piece] = true;
        return moved;
    }

    // The outline's rule: each moved piece takes the moved set's cue. The caller draws the hover's and the selection's
    // outlines after it, so those stay on top.
    public static void Outline(byte[] outline, bool[]? moved)
    {
        if (moved == null) return;
        for (int piece = 0; piece < outline.Length && piece < moved.Length; piece++)
            if (moved[piece]) outline[piece] = JumbleOverlay.Entry;
    }

    // What a history view says on sample data: its position, the selected entry and its moves.
    public const int ShownMoves = 12;
    public static IReadOnlyList<string> Lines(MoveHistory moves, string? selected)
    {
        var lines = new List<string> { Binding(moves, selected).Tip };
        if (Span(moves, selected) is not { } span) lines.Add(NoSelection);
        else
        {
            HistoryEntry entry = moves.Entries.First(e => e.Id == selected);
            lines.Add($"{entry.Name} \u00b7 {entry.Origin} \u00b7 {entry.Id} {entry.Time}");
            lines.Add(span.Count == 1 ? $"Move {span.First + 1}:" : $"Moves {span.First + 1} to {span.First + span.Count}:");
            lines.AddRange(entry.Moves.Take(ShownMoves).Select(move => "    " + move));
            if (entry.Moves.Count > ShownMoves) lines.Add($"    and {entry.Moves.Count - ShownMoves} more");
        }
        lines.Add(NoSnapshot);
        return lines;
    }
}
