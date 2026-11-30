using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using Magic600.Chrome;

// ADR-D02 fix round, group A2 (Astra round 1: D02-09, D02-10, D02-11, D02-18, D02-25): the seat hold, the Word panel's
// log tab and crossing sentence, the tint legend at a head without pose rows, and the ν-correction multiplicity.
internal static partial class Program
{
    // D02-25: a correction multiplicity is read as a long and bounded; a mark that would take a row past the bound is
    // refused and the set keeps its marks; the check widens before the absolute value, so no accepted mark throws.
    private static void D02CorrectionMultiplicityLimits()
    {
        Equal<(int, int)?>(NuCorrections.ParseMark("35 +1"), (35, 1), "a mark's argument");
        Equal<(int, int)?>(NuCorrections.ParseMark("7"), (7, 1), "a mark without a multiplicity");
        Equal<(int, int)?>(NuCorrections.ParseMark("0 -2147483647"), (0, -int.MaxValue), "the lowest multiplicity");
        foreach (string refused in new[] { "0 -2147483648", "0 2147483648", "0 99999999999", "0 0", "36 1", "-1 1", "0 1 2", "" })
            Equal<(int, int)?>(NuCorrections.ParseMark(refused), null, "the argument '" + refused + "'");
        NuCorrections c = Catalogue();
        Check(c.Mark(0, int.MaxValue) && c.Mark(1, -int.MaxValue), "a mark at the bound was refused");
        Check(c.MarkRefusal(0, 1) is { } words && words.Contains("c00", StringComparison.Ordinal), "a mark past the bound is not refused with its row");
        Check(!c.Mark(0, 1) && !c.Mark(1, -1) && !c.Mark(2, int.MinValue), "a mark past the bound was taken");
        Equal(c.Set[0], int.MaxValue, "a refused mark changed c00");
        Equal(c.Set[1], -int.MaxValue, "a refused mark changed c01");
        Check(!c.Set.ContainsKey(2), "a refused mark entered the set");
        NuCorrectionCheck check = c.Check(new int[NuConstants.Count]);
        Equal(check.Length, (long)int.MaxValue * c.Rows[0].Length + (long)int.MaxValue * c.Rows[1].Length, "the set's length");
        Check(c.Mark(0, -1) && c.Set[0] == int.MaxValue - 1, "a mark back inside the bound was refused");
        string host = Read("app/Chrome/Ui/JumbleHost.cs");
        Check(host.Contains("MarkOf(string? argument) => NuCorrections.ParseMark(argument);", StringComparison.Ordinal)
            && host.Contains("Corrections.Model?.MarkRefusal(markId, markBy) is { } overflow => overflow", StringComparison.Ordinal), "the palette does not refuse a multiplicity past the bound");
    }
}
