using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// ADR-D03 C22 (ADR-D03.23; ADR-D01.69; D03-C-14, the marks): the three facts a block's marks show. They are separate
// facts (solving-workflow 3.3), so a block carries none of them, one, or several, and each mark is drawn alone.
[Flags] public enum BlockState { None = 0, Attained = 1, Protected = 2, Selected = 4 }

// What sample data says of a block. Each fact is read from the solver's own lists and the sample's state; nothing here
// picks a block or a piece, and nothing changes. Where the sample cannot tell a fact, the fact is not claimed:
//   - Attained. A Home block's condition is each member at its Home position with an exact orientation. The sample says
//     where each piece sits, and says orientation only as an orbit's count, so a Home block is attained when every
//     member is home and its orbit's orientation and frame counts are known and zero. A named (referenced) block's
//     condition is relations in a common reference, which the sample does not hold: it is never told as attained.
//   - Protected. The block's orbit is locked whole, or every position its members sit at now is one the solver
//     protected. The sample's identity and block locks are an orbit's flags and name no piece and no block, so they
//     protect no block here.
//   - Selected. The block is the active block (ADR-D03.22): the Library's selected block and, with none selected, the
//     working orbit's Home block. It is the block the block keys act on.
// An empty block is neither attained nor protected.
public static class BlockStates
{
    public const string Group = "block.mark";

    // ADR-D01.77's placeholders, in the order the marks are drawn.
    public static readonly IReadOnlyList<(BlockState State, string Role, string Word)> Marks = new[]
    {
        (BlockState.Attained, Group + ".attained", "attained"),
        (BlockState.Protected, Group + ".protected", "protected"),
        (BlockState.Selected, Group + ".selected", "selected"),
    };

    // The roles of the marks a state draws, in the marks' order.
    public static IEnumerable<string> Roles(BlockState state) => Marks.Where(mark => state.HasFlag(mark.State)).Select(mark => mark.Role);

    public static bool Attained(Block block, SolvingState state)
    {
        if (block.Kind != BlockKind.Home || block.Members.Count == 0) return false;
        OrbitResidual residual = state.Residuals[block.Orbit];
        return residual.Orientation == 0 && residual.UnknownFrames == 0
            && block.Members.All(piece => BlockPlaces.Where(state, block.Orbit, piece) == piece);
    }

    public static bool Protected(Block block, SolvingState state, PositionLocks locks)
    {
        if (block.Members.Count == 0) return false;
        if (state.Residuals[block.Orbit].Protection.HasFlag(ProtectionKinds.Orbit)) return true;
        IReadOnlyCollection<int> held = locks.Held(state, block.Orbit);
        return held.Count > 0 && block.Members.All(piece => held.Contains(BlockPlaces.Where(state, block.Orbit, piece)));
    }

    public static BlockState Of(Block block, SolvingState state, PositionLocks locks, Block active) =>
        (Attained(block, state) ? BlockState.Attained : BlockState.None)
        | (Protected(block, state, locks) ? BlockState.Protected : BlockState.None)
        | (ReferenceEquals(block, active) ? BlockState.Selected : BlockState.None);
}
