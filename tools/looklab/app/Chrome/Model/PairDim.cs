using System;
using System.Linq;

namespace Magic600.Chrome;

// Which pieces a view of the pair dims while a preview stands in it (ADR-D01.10 and .65, revision 7): all that the preview does not move. A piece
// that a closed layer holds back is outlined (HeldPiece) and is never among them, and where the host held pieces back without naming
// them all, nothing is dimmed for the preview, since nobody knows which of the rest matter.
public static class PairDim
{
    /// <summary>view: how the view shows the pieces outside its own focus and filter. moved: m6h_preview_moved, one byte for each piece, or null
    /// while it is not known. A view that hides pieces goes on hiding them, and says how many moved ones it hides (HiddenEffect); it has one way
    /// to show what is outside, so nothing is dimmed beside what it hides. dims: false where the rest stays as the view has it, and only what a closed
    /// layer holds comes out of what is outside.</summary>
    public static (InactiveMode Mode, bool[]? Outside) Over((InactiveMode Mode, bool[]? Outside) view, PairSight sight, byte[]? moved, HeldPiece held, bool dims = true)
    {
        if (sight.Flags == PairFlags.State || sight.Mark == PairMark.None || moved == null) return view;
        bool hides = view is { Mode: InactiveMode.Hidden, Outside: not null };
        if (!hides && !dims) return view.Outside is not { } own ? view : (view.Mode, own.Select((left, piece) => left && !held.Holds(piece)).ToArray());
        if (!hides && held.Unnamed) return (InactiveMode.Normal, null);
        var outside = new bool[moved.Length];
        for (int piece = 0; piece < outside.Length; piece++) outside[piece] = (hides ? view.Outside![piece] : moved[piece] == 0) && !held.Holds(piece);
        return (hides ? InactiveMode.Hidden : InactiveMode.Dimmed, outside);
    }
}
