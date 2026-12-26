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
        // The cap map, its entry, the contact classes and the rows that count a bound state's pieces.
        "jumble.capmap.threshold.set", "jumble.capmap.threshold.clear", EntrySlot.Id, JumbleTint.Row,
        "jumble.focus.straddlers", "jumble.focus.domain", "jumble.focus.height",
        // The recorded repair lists, corrections and twist checks of a cap.
        "jumble.repair.focus", "jumble.repair.stage", "jumble.corrections.mark", "jumble.corrections.check", "jumble.seat.hold",
        // A cap's card and the reference state read a recorded cap. A piece's card reads the solver's own picks.
        "card.pin", "card.reference.set", "card.reference.clear",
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
