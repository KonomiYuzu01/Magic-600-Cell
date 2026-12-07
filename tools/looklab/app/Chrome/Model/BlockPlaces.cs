using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// ADR-D03.21 (C8; T2-Q5 (1); D03-C-14, the view half): the block map as one view draws it. A mark is one member of an
// outlined block at its place in the view (0 to 1, y down), or the single anchor of a block the view does not outline.
// The places come from the view's own projection, as the strip's anchors do (CorePlaces), so a mark stays on its piece
// when the camera turns. Sample data says where a piece sits now (SolvingState.Displaced). Nothing here picks a block
// or a piece: the map says which blocks are drawn (BlockSet.Local, BlockSet.Global), in the solver's order.
public sealed record BlockMark(string Block, BlockKind Kind, bool Outlined, int Piece, double X, double Y);

// An outlined block's region in a view: the box round its members' places, 0 to 1.
public sealed record BlockBox(string Block, BlockKind Kind, double X, double Y, double Width, double Height);

public static class BlockPlaces
{
    // ADR-D01.77's placeholder for a block's outline: the Home block's, or a named (referenced) block's.
    public static string Role(BlockKind kind) => kind == BlockKind.Home ? "block.outline.home" : "block.outline.referenced";

    // The position of an orbit that holds a piece now: its own when the piece is home.
    public static int Where(SolvingState state, int orbit, int piece)
    {
        foreach (KeyValuePair<int, int> held in state.Displaced(orbit)) if (held.Value == piece) return held.Key;
        return piece;
    }

    // The marks of a view: every member of each outlined block that the view shows, then one anchor for each other
    // block, on its first member (in the solver's order) that the view shows. With no projection there is none.
    public static IReadOnlyList<BlockMark> Of(BlockMap map, SolvingState state, Func<int, int, (double X, double Y)?>? project)
    {
        var marks = new List<BlockMark>();
        if (project == null) return marks;
        foreach (Block block in map.Outlined)
            foreach (int piece in block.Members)
                if (project(block.Orbit, Where(state, block.Orbit, piece)) is { } at) marks.Add(new BlockMark(block.Name, block.Kind, true, piece, at.X, at.Y));
        foreach (Block block in map.Anchored)
            foreach (int piece in block.Members)
            {
                if (project(block.Orbit, Where(state, block.Orbit, piece)) is not { } at) continue;
                marks.Add(new BlockMark(block.Name, block.Kind, false, piece, at.X, at.Y));
                break;
            }
        return marks;
    }

    // One box for each outlined block, in the marks' order.
    public static IReadOnlyList<BlockBox> Boxes(IEnumerable<BlockMark> marks) =>
        marks.Where(mark => mark.Outlined).GroupBy(mark => mark.Block, StringComparer.Ordinal).Select(block =>
        {
            double left = block.Min(mark => mark.X), top = block.Min(mark => mark.Y);
            return new BlockBox(block.Key, block.First().Kind, left, top, block.Max(mark => mark.X) - left, block.Max(mark => mark.Y) - top);
        }).ToArray();
}
