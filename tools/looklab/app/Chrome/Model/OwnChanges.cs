using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;

namespace Magic600.Chrome;

// K2 C2: the solver's own changes as one list: the layouts, the keys, the density, the theme and the tools that are not as
// the program ships them. Each has what stands now and what the program ships. A change by hand works at once and is written
// only on "Keep": until then the list says that it is not kept, and closing the program lets it go. A theme, a size and a tuning
// come back on this computer all the same, and the list says that instead. "Put back" is a change as any other, so one undo of the
// layout history takes it back, with what was written.

// `Kept`: the solver's file has the change as it stands. `CanKeep`: the file has a place for it. `Note` is what the list says
// beside it, or null.
public sealed record OwnChange(string Place, string Name, string Now, string Before, bool Kept, bool CanKeep, string? Note)
{
    // The places of the file that this one line stands for.
    public IReadOnlyList<string> Covers { get; init; } = new[] { Place };
    public bool Waits => !Kept && CanKeep;
    // The solver's file does not have it, and the next start on this computer has it again: closing loses nothing.
    public bool Here { get; init; }
    // P11.7: the arrangement JSON for a layout moved by hand, used by "Copy as .6cs"; null for non-layout changes.
    public string? Arrangement { get; init; }
}

public static class OwnChanges
{
    // Draft rows: the command table has none for them. Keep takes a change's place, or none for all of them.
    public const string OpenRow = "work.changes.open", KeepRow = "work.changes.keep", BackRow = "work.changes.restore";
    public static readonly IReadOnlyList<ChromeCommand> Rows = new[]
    {
        new ChromeCommand(OpenRow, Title, "view", new[] { "any" }, OpenHelp), new ChromeCommand(KeepRow, "Keep changes", "view", new[] { "any" }, KeepHelp), new ChromeCommand(BackRow, "Put back a change", "view", new[] { "any" }, BackHelp),
    };
    public const string Title = "Own changes", Keep = "Keep", KeepAll = "Keep all", Back = "Put back";
    public const string CopySixCs = "Copy as .6cs", CopySixCsHelp = "Copies this layout arrangement as a 600 Cell Script line to the clipboard", CopiedSixCs = "Copied arrangement as .6cs";
    public const string OpenHelp = "Lists what is not as the program ships it: now, before, keep and put back";
    public const string KeepHelp = "Writes your changes to your customisations; closing the program loses what is marked \"" + NotKept + "\"";
    public const string BackHelp = "Puts one change back to what the program ships, in your customisations too";
    public const string NotKept = "Not kept", CannotKeep = "Cannot be kept", HereOnly = "On this computer only", ThisRun = "This run only";
    public const string Shipped = "as shipped", None = "none";
    public const string NothingToKeep = "every change is kept already", NoChange = "nothing is changed", NeedsPlace = "it needs a change, such as theme.density";

    // One that could be kept and that closing loses.
    private static bool Goes(OwnChange change) => change.Waits && !change.Here;
    // The number on the top bar, with the mark of a rearranged layout's tab where closing loses something.
    public static string Chip(IReadOnlyList<OwnChange> all) => all.Count.ToString(CultureInfo.InvariantCulture) + (all.Any(Goes) ? " •" : "");
    // Two lists that show the same.
    public static readonly IEqualityComparer<OwnChange> Same = EqualityComparer<OwnChange>.Create((a, b) => a! with { Covers = Array.Empty<string>() } == b! with { Covers = Array.Empty<string>() }, change => change.Place.GetHashCode());

    public static string Count(int changes) => changes == 1 ? "1 own change" : changes + " own changes";
    // The chip's tooltip: the number alone is on the chip. `state` is how the session's last change stands.
    public static string Tip(IReadOnlyList<OwnChange> all, string? state)
    {
        int waits = all.Count(Goes);
        return Count(all.Count) + (waits == 0 ? "" : ", " + waits + " not kept") + (state == null ? "" : ". " + state);
    }
    private static string Names(IReadOnlyList<OwnChange> some) => some.Count == 1 ? some[0].Name : some.Count + " changes";
    public static string KeptLine(IReadOnlyList<OwnChange> kept) => "Kept: " + Names(kept);
    // Why a change is not written again where the solver's file has something else by now.
    public const string Theirs = "another program wrote there";
    // What a step or a "Keep" left out of the solver's file: what closing loses, and what is still here at the next start.
    public static string NotKeptLine(IReadOnlyList<OwnChange> left, string? why)
    {
        OwnChange[] here = left.Where(change => change.Here).ToArray(), gone = left.Except(here).ToArray();
        string says = gone.Length == 0 && here.Length > 0 ? HereOnly + ": " + Names(here) : NotKept + ": " + Names(gone) + (here.Length == 0 ? "" : "; on this computer only: " + Names(here));
        return says + (why == null ? "" : "; " + why);
    }
    // A change that the close would lose, under the question's own heading: what stands now, and why it is not one to keep.
    public static string LostLine(OwnChange change) => change.Name + ": " + change.Now + (change.CanKeep || change.Note == null ? "" : "; " + change.Note);
    public static string BackLine(OwnChange change) => Back + ": " + LayoutPreviews.ChangeLine(new PreviewChange(change.Name, change.Now, change.Before));
    public static string StepName(OwnChange change) => Back + ": " + change.Name;

    // P11.7: formats a hand-moved layout arrangement as a .6cs command line; returns null for non-layout changes.
    public static string? AsSixCs(OwnChange change) => string.IsNullOrWhiteSpace(change.Arrangement) ? null : AsSixCs(change.Arrangement!);
    public static string AsSixCs(string arrangement)
    {
        string text = arrangement.Contains('\'') ? arrangement : arrangement.Replace('"', '\'');
        return CallLine.Echo(LayoutPreviews.ApplyRow, "arrange:" + text);
    }
}
