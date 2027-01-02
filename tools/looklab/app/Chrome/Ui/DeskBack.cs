using System;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The newest change of the second history (ADR-D01.14), which "Back" takes back. It is read once after each change, and only while the
// button is in sight.
public sealed class DeskChange
{
    private readonly Func<string, string?> label;
    private readonly SolveOne<SolveHistoryPage> page = new(SolveRequests.Desk());
    // label: a row's name, for a change that the host names by its row.
    public DeskChange(Func<string, string?> label) => this.label = label;
    public void Due() => page.Due();
    public void Forget() => page.Forget();
    // Whether there is another name to show.
    public bool Step(ISolveReader reader, SolveMoment present) => page.Wants && page.Step(reader, present);
    // What Back takes back, or null while nothing says it. The newest entry may be one that was taken back already.
    public string? Words => page.Stands && page.Shown is { } shown && shown.Entries.FirstOrDefault() is { } entry && entry.Entry == shown.At ? SolveHistoryWords.Step(entry, label) : null;
}

// "Back" on the part `steps`: one change back, of the row or of what else the second history has. Its words name that change, so that nobody
// takes back a name or a role for a step.
public sealed partial class DeskBack : Button
{
    public DeskBack() { (Name, Text, ThemeTypeVariation, FocusMode) = ("StepsBack", "Back", ControlSlots.SmallKey, FocusModeEnum.All); Show(false, null); }
    // The tooltip where nothing can be taken back: the steps have their own words for it.
    public string None { get; init; } = StepsModel.NoBack;
    public void Show(bool can, string? change) { Disabled = !can; TooltipText = !can ? None : change == null ? "Take back the last change" : "Take back: " + change; }
}
