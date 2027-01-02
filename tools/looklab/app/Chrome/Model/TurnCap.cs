namespace Magic600.Chrome;

/// <summary>The sticker that the solver chose. Cell: where it stands in the picture, or null while nothing says it. Hidden: nothing will say it, because the
/// picture has the sticker on its way to another cell.</summary>
public readonly record struct ChosenCap(uint Piece, uint Sticker, int? Cell, bool Hidden = false);

/// <summary>The cap that a turning key turns. The grips are drawn at the same one, so no key turns a cap that is not shown. It is the cell of the chosen sticker.
/// With none chosen it is the one turned last, until a click says that another was meant: a click that hit nothing leaves no cap.</summary>
public sealed class TurnCap
{
    /// <summary>The cap that Local shows when a solve opens.</summary>
    public const int First = 0;
    public const string None = "no cap is held; choose a sticker or a cell first", OnItsWay = "the chosen sticker is moving in this picture; choose one that stands still";
    private (uint Piece, uint Sticker)? of;
    private int? cell, last = First;
    private int clicks;
    private bool turned;

    /// <summary>Another solve is open. clicks: how many clicks were made so far.</summary>
    public void Open(int clicks) => (of, cell, last, this.clicks, turned) = (null, null, First, clicks, false);

    public void Turned(int cap, int clicks) => (last, this.clicks, turned) = (cap, clicks, true);

    /// <summary>The cap of a turning key, or null and why there is none.</summary>
    public (int? Cap, string? Why) Of(ChosenCap? chosen, int clicks)
    {
        if (chosen is not { } one) { (of, cell) = (null, null); return clicks == this.clicks ? (last, null) : (null, None); }
        // Until the new place is there the last one is shown, so that is the one that is turned.
        if (one.Cell != null || one.Hidden || of != (one.Piece, one.Sticker)) (of, cell) = ((one.Piece, one.Sticker), one.Hidden ? null : one.Cell);
        return (cell, cell != null ? null : one.Hidden ? OnItsWay : None);
    }

    /// <summary>The cap that the grips are drawn at. One that nobody has chosen or turned yet has none: Local shows it.</summary>
    public int? Shown(ChosenCap? chosen, int clicks) => chosen == null && !turned ? null : Of(chosen, clicks).Cap;
}
