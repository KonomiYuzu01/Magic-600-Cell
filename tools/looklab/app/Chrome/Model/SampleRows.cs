using System;
using System.Collections.Generic;

namespace Magic600.Chrome;

// The rows that only a sample carries out (K2). A window on a live solve has nothing to answer them with, so there each is
// not in this build yet: no key, no menu and no list offers it. A row leaves this table when the session answers for it; a
// package that is built answers before this table is asked.
public static class SampleRows
{
    private static readonly HashSet<string> Ids = new(StringComparer.Ordinal)
    {
        // The recorded twist checks of a held seat (waits for P8).
        "jumble.seat.hold",
        "status.sample.show",
        // The core loop on the sample's blocks and its rail.
        "script.bar", "target.block.next",
        ArmedJump.Row, RadialEdits.Row,
        LocalPlans.DefaultRow, FreeViews.ReturnRow,
        // The files that are kept in memory only, and a log's sample documents.
        LayoutKeeps.ExportRow, LayoutKeeps.CheckRow, LayoutKeeps.ApplyRow, LogLayout.Row, LogCompare.Row,
    };

    public static bool Has(string command) => Ids.Contains(command);
}
