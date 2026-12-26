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
        // The pieces that cross a named cap's cut: the host names them for a turn that the solver tried, and for no named cap.
        "jumble.focus.straddlers",
        // The recorded repair lists, corrections and twist checks of a cap.
        "jumble.repair.focus", "jumble.repair.stage", "jumble.corrections.mark", "jumble.corrections.check", "jumble.seat.hold",
        "setup.search", "setup.row.use", "status.sample.show",
        // The core loop on the sample's blocks and its rail, and the Draft's radial.
        "script.bar", "target.block.next", "block.add_current", "block.remove", "protection.position.protect", "protection.position.release",
        "protection.orbit.set", "protection.orbit.unlock", ArmedJump.Row, GripFrame.TwistRadialRow, RadialEdits.Row,
        LocalPlans.DefaultRow, FreeViews.ReturnRow,
        // The files that are kept in memory only, and a log's sample documents.
        LayoutKeeps.ExportRow, LayoutKeeps.CheckRow, LayoutKeeps.ApplyRow, LogLayout.Row, LogCompare.Row,
    };

    public static bool Has(string command) => Ids.Contains(command);
}
