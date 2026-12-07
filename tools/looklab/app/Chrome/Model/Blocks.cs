using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// ADR-D03.21, .22 (B10; T2-Q5 (1), T2-Q6 (1); D03-C-14, the model half): the blocks the solver named, and what each
// view draws of them. A block is the solver's own list of pieces of one orbit (solving-workflow 3.3): an orbit's Home
// block, or a block named in the Library. Nothing here reads the puzzle's state or changes it. The active block
// follows the Library's selection and the working orbit alone; no rule picks a block or a piece from a residual.
public enum BlockKind { Home, Named }

public sealed class Block
{
    private readonly List<int> members = new();
    public string Name { get; }
    public int Orbit { get; }
    public BlockKind Kind { get; }
    // The members, in the order the solver added them.
    public IReadOnlyList<int> Members { get; }

    internal Block(string name, int orbit, BlockKind kind, IEnumerable<int> pieces)
    {
        Name = name; Orbit = orbit; Kind = kind; Members = members.AsReadOnly();
        members.AddRange(pieces);
    }

    public bool Holds(int piece) => members.Contains(piece);

    internal bool Put(int piece)
    {
        if (members.Contains(piece)) return false;
        members.Add(piece);
        return true;
    }

    internal bool Take(int piece) => members.Remove(piece);
}

// What one view draws of the blocks: the ones it outlines, and the ones that get a single anchor glyph each.
public sealed record BlockMap(IReadOnlyList<Block> Outlined, IReadOnlyList<Block> Anchored);

public sealed class BlockSet
{
    public const string HomeSuffix = " Home block";
    private readonly OrbitAtlas atlas;
    private readonly List<Block> blocks = new();
    public IReadOnlyList<Block> Blocks { get; }
    public event Action? Changed;

    public BlockSet(OrbitAtlas atlas) { this.atlas = atlas; Blocks = blocks.AsReadOnly(); }

    public static string HomeName(int orbit) => OrbitAtlas.Name(orbit) + HomeSuffix;

    private bool InOrbit(int orbit, int piece) => orbit >= 0 && orbit < OrbitAtlas.Count && piece >= 0 && piece < atlas.Orbits[orbit].Pieces;

    // A block named in the Library, with the pieces the solver put in it. Two blocks never share a name.
    public Block Define(string name, int orbit, params int[] pieces)
    {
        if (Find(name) != null) throw J.Error(name, "two blocks share a name");
        if (pieces.Distinct().Count() != pieces.Length || pieces.Any(piece => !InOrbit(orbit, piece)))
            throw J.Error(name, "a block holds each of its pieces once, from its own orbit");
        var block = new Block(name, orbit, BlockKind.Named, pieces); blocks.Add(block);
        return block;
    }

    // Sample data: each block record of the Library becomes a block of `orbit` with three pieces of its own.
    public static BlockSet Sample(OrbitAtlas atlas, IEnumerable<LibraryRecord> library, int orbit)
    {
        var set = new BlockSet(atlas); int from = 0;
        foreach (LibraryRecord record in library.Where(record => record.Kind == LibraryKind.Block))
        {
            set.Define(record.Name, orbit, from, from + 1, from + 2);
            from += 3;
        }
        return set;
    }

    public Block? Find(string? name) => name == null ? null : blocks.Find(block => block.Name == name);

    // An orbit's Home block. Every orbit has one, and it is empty until the solver adds a piece.
    public Block Home(int orbit)
    {
        if (orbit < 0 || orbit >= OrbitAtlas.Count) throw J.Error("block", "no such orbit");
        string name = HomeName(orbit);
        if (Find(name) is { } made) return made;
        var block = new Block(name, orbit, BlockKind.Home, Array.Empty<int>()); blocks.Add(block);
        return block;
    }

    // ADR-D03.22: the active block is the Library's selected block and, by default, the working orbit's Home block. It
    // is chosen from the Library's selection and the working orbit alone: no residual, Target or state has a say.
    public Block Active(string? selected, int workingOrbit) =>
        Find(selected) is { Kind: BlockKind.Named } named ? named : Home(workingOrbit);

    // The block keys (ADR-D01.69; ADR-D03.22): the piece at the Target joins the active block, or leaves it. Each
    // returns null when the block changed, else why it did not. `orbit` is the orbit the piece is in.
    public string? Add(Block block, int orbit, int piece)
    {
        if (Elsewhere(block, orbit) is { } why) return why;
        if (!InOrbit(orbit, piece)) return $"{OrbitAtlas.Name(orbit)} has no piece {OrbitAtlas.Piece(piece)}";
        if (!block.Put(piece)) return $"{OrbitAtlas.Piece(piece)} is already in {block.Name}";
        Safe.Raise(Changed);
        return null;
    }

    public string? Remove(Block block, int orbit, int piece)
    {
        if (Elsewhere(block, orbit) is { } why) return why;
        if (!block.Take(piece)) return $"{OrbitAtlas.Piece(piece)} is not in {block.Name}";
        Safe.Raise(Changed);
        return null;
    }

    private static string? Elsewhere(Block block, int orbit) =>
        orbit == block.Orbit ? null
        : $"{block.Name} is a block of {OrbitAtlas.Name(block.Orbit)}, and the Target is in {OrbitAtlas.Name(orbit)}; {Reselect(orbit)}";

    // What to do when the active block belongs to another orbit than the one the solver works in.
    public static string Reselect(int orbit) => $"select a block of {OrbitAtlas.Name(orbit)} in the Library, or none, to use its Home block";

    // The member after `piece` in the order the solver added them, around to the first again; the first member when
    // `piece` is none of them; null for an empty block. The order is the solver's: nothing is ranked.
    public static int? After(Block block, int? piece)
    {
        if (block.Members.Count == 0) return null;
        int at = piece is { } now ? IndexOf(block.Members, now) : -1;
        return block.Members[(at + 1) % block.Members.Count];
    }

    private static int IndexOf(IReadOnlyList<int> members, int piece)
    {
        for (int i = 0; i < members.Count; i++) if (members[i] == piece) return i;
        return -1;
    }

    // ADR-D03.21: Local outlines every block of the focus set, and anchors none. `inFocus` says whether a piece of an
    // orbit is in the view's focus set; a block is of the focus set when one of its members is. An empty block draws nothing.
    public BlockMap Local(Func<int, int, bool> inFocus) =>
        new(blocks.Where(block => block.Members.Any(piece => inFocus(block.Orbit, piece))).ToArray(), Array.Empty<Block>());

    // ADR-D03.21: Global outlines only the active block and marks every other block with one anchor glyph.
    public BlockMap Global(Block active) =>
        new(blocks.Where(block => ReferenceEquals(block, active) && block.Members.Count > 0).ToArray(),
            blocks.Where(block => !ReferenceEquals(block, active) && block.Members.Count > 0).ToArray());
}
