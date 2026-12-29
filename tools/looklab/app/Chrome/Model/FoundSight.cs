namespace Magic600.Chrome;

// K2, run 2: a piece that was found by its name, for the private record of a unit: which views show it at each revision. A row is
// told when a view comes to show it, so there are at most two for a revision, and none is told twice.
public sealed class FoundSight
{
    public const int Global = 1, Local = 2;
    private ulong revision;
    private int told;

    public int? Piece { get; private set; }

    // The piece that is followed from now on, or none.
    public void Follow(int? piece) => (Piece, revision, told) = (piece, 0, 0);

    // One step of a frame that shows `now`, in which `views` show the piece: whether that is to be told.
    public bool Step(ulong now, int views)
    {
        if (Piece == null || now == 0) return false;
        if (now != revision) (revision, told) = (now, 0);
        if ((views & ~told) == 0) return false;
        told |= views;
        return true;
    }

    // m6h_evidence's other value for kind 14: the piece in the low 20 bits, its place in the next 20, and the views above.
    public static ulong Told(int piece, int place, int views) => (uint)piece | (ulong)(uint)place << 20 | (ulong)(uint)views << 40;
}
