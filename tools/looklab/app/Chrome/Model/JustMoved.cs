using System;
using System.Linq;

namespace Magic600.Chrome;

// What the last commit moved (ADR-D01.87; the state "just moved" of the sticker's patterns, StatusPatterns.JustMoved), by the pieces' numbers.
// A receipt says which turn or which preview was committed and not what it moved. So the window notes the host's moved set while the preview
// or the loose step still stands, and the receipt of that one, and of no other, takes it over. A commit for which none was noted shows
// nothing: never what an earlier one moved.
//
// It stays until the next act on the puzzle. A step back, a step forward, a jump, a crossing of Jumble and another solve end it. A lock, a role, a
// change of the row, a refusal and a reading move nothing, so it stays.
public sealed class JustMoved
{
    private static readonly int[] None = Array.Empty<int>();
    private (string Opening, ulong Preview, int[] Pieces)? preview;
    private (string Opening, ulong Revision, Letter Turn, int[] Pieces)? turn;
    private string opening = "";
    private long last = -1;
    // The engine's revision that the last act left.
    private ulong made;
    private int[] pieces = None;

    public event Action? Changed;

    /// <summary>How many pieces the last act moved, or 0 where there is nothing to show.</summary>
    public int Count => pieces.Length;

    /// <summary>What the preview moves that stands now (m6h_preview_moved: one byte for each piece). Its number is one of this opening.</summary>
    public void Note(string opening, ulong id, byte[] moved) => preview = (opening, id, Of(moved));

    /// <summary>What the loose turn moves from this revision on (m6h_turn_transform).</summary>
    public void Note(string opening, ulong revision, Letter turned, byte[] moving) => turn = (opening, revision, turned, Of(moving));

    /// <summary>One receipt, each only once and in their order. Where the host has numbered others before it that the window never got, nobody
    /// knows what they did, so nothing that stood before them is shown.</summary>
    public void Follow(CommandReceipt receipt)
    {
        bool other = receipt.Opens || receipt.Opening != opening;
        if (!other && receipt.Sequence <= last) return;
        bool lost = receipt.Sequence > last + 1;
        (opening, last) = (receipt.Opening, receipt.Sequence);
        if (receipt.Moved && receipt.Outcome is CommandOutcome.Committed or CommandOutcome.Unknown) { made = receipt.EngineRevision; Set(Noted(receipt)); }
        else if (other || lost) Set(None);
    }

    // A turn is one revision of the engine, so the one that the loose turn stood on is the one before the receipt's.
    private int[] Noted(CommandReceipt receipt) => receipt switch
    {
        { Opens: true } or not { Outcome: CommandOutcome.Committed, Changed: HistoryChange.Mechanical, Way: HistoryWay.Step, Steps: 1 } => None,
        { Preview: { } id } => preview is { } seen && seen.Opening == opening && seen.Preview == id ? seen.Pieces : None,
        { Letters: [var one] } => turn is { } loose && (loose.Opening, loose.Revision, loose.Turn) == (opening, receipt.EngineRevision - 1, one) ? loose.Pieces : None,
        _ => None,
    };

    /// <summary>The pieces for <see cref="StatusPatterns.Encode"/>, or null where nothing is to be drawn. stands: a preview or a loose step stands
    /// in the views (<see cref="PreviewPair.Stands"/>), and what it moves is what is bright there.</summary>
    public int[]? Shown(bool stands) => stands || pieces.Length == 0 ? null : pieces;

    /// <summary>The same for one picture. drawn: the engine's revision of it. The picture before the commit, which the views keep for some frames, has nothing
    /// that just moved.</summary>
    public int[]? Shown(bool stands, ulong drawn) => drawn < made ? null : Shown(stands);

    private void Set(int[] now)
    {
        if (now.Length == 0 && pieces.Length == 0) return;
        pieces = now;
        Safe.Raise(Changed);
    }

    private static int[] Of(byte[] moved) => moved.Length == CorePlaces.Pieces ? Enumerable.Range(0, moved.Length).Where(piece => moved[piece] != 0).ToArray()
        : throw new ArgumentException($"one byte for each of the {CorePlaces.Pieces} pieces", nameof(moved));
}
