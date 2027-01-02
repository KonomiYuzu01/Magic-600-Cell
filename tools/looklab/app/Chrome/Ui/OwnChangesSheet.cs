using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// K2 C2: the list behind the top bar's number: each of the solver's own changes, with what stands now and what the program
// ships, and its two actions. "Keep" stands only beside a change that is not in the solver's file yet. Up and Down choose a
// line, Enter keeps it, Shift+Enter keeps all, Delete puts it back; Escape closes the list. The list stays open while there
// is a change, so several can be put back one after another.
public sealed partial class OwnChangesSheet : ChromeOverlay
{
    public const string SheetName = "OwnChangesSheet", RowsName = "OwnChangesRows", CopyName = "OwnChangesCopy", StateName = "OwnChangesState", KeepName = "OwnChangeKeep", BackName = "OwnChangeBack", KeepAllName = "OwnChangesKeepAll", CopySixCsName = "OwnChangeCopySixCs";
    private const int Shown = 10;

    // The row to run, and the place of the change; none for all of them.
    public event Action<string, string?>? Asked;
    // P11.7: fired when "Copy as .6cs" places a hand-moved layout arrangement on the clipboard.
    public event Action<OwnChange, string>? Copied;
    // Clipboard writer hook (defaults to DisplayServer.ClipboardSet).
    public Action<string>? CopyText { get; set; }
    public IReadOnlyList<OwnChange> Changes { get; private set; } = Array.Empty<OwnChange>();
    // The place of the chosen line.
    public string? Chosen { get; private set; }
    private string? state, copy;

    public OwnChangesSheet(Func<TokenSet> tokens) : base(tokens, .5f, .12f) { Name = SheetName; }

    // `standing` is how the session's last change of the customisations stands, where that is not "in use", or null.
    // `where` is whose settings these are, in a practice copy (CopyWords), or null.
    public void Show(IReadOnlyList<OwnChange> changes, string? standing, string? where = null)
    {
        copy = where;
        Fill(changes, standing);
        if (changes.Count > 0) Open();
    }

    // The same list over what stands now; it closes with the last change.
    public void Refresh(IReadOnlyList<OwnChange> changes, string? standing, string? where = null)
    {
        if (!IsOpen) return;
        bool other = copy != where; copy = where;
        if (changes.Count == 0) Close(); else if (!changes.SequenceEqual(Changes, OwnChanges.Same) || standing != state || other) Fill(changes, standing);
    }

    private void Fill(IReadOnlyList<OwnChange> changes, string? standing)
    {
        // A line that is gone gives its place to the next one.
        int at = Math.Clamp(Index(Changes), 0, Math.Max(0, changes.Count - 1));
        if (changes.All(change => change.Place != Chosen)) Chosen = changes.Count == 0 ? null : changes[at].Place;
        (Changes, state) = (changes, standing);
        TokenSet t = Tokens(); SessionWidgets.Clear(Panel);
        var column = new VBoxContainer();
        column.AddChild(ChromeWidgets.Text(OwnChanges.Title, "SheetTitle", true));
        if (copy != null) { Label whose = ChromeWidgets.Text(copy, "DimLabel", true); whose.Name = CopyName; column.AddChild(whose); }
        if (standing != null) { Label line = ChromeWidgets.Text(standing, "DimLabel", true); line.Name = StateName; column.AddChild(line); }
        var rows = new VBoxContainer { Name = RowsName, SizeFlagsHorizontal = SizeFlags.ExpandFill };
        rows.AddChild(Line("", "", "Now", "Before", null, null, "Row"));
        foreach (OwnChange change in changes) rows.AddChild(Line(change.Place == Chosen ? "▸" : "", change.Name, change.Now, change.Before, change.Note, change, change.Place == Chosen ? "RowSelected" : "Row"));
        var scroll = new ScrollContainer { FollowFocus = true, HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled, CustomMinimumSize = new Vector2(0, (t.Px("control.height") + 4) * (Math.Min(changes.Count, Shown) + 1)) };
        scroll.AddChild(rows); column.AddChild(scroll);
        if (rows.GetChildren().OfType<Control>().ElementAtOrDefault(Index(changes) + 1) is { } chosen) Callable.From(() => { if (IsInstanceValid(chosen) && chosen.IsInsideTree()) scroll.EnsureControlVisible(chosen); }).CallDeferred();
        if (changes.Count(change => change.Waits) < 2) { Sheet(column); return; }
        column.AddChild(new HSeparator());
        var buttons = new HBoxContainer { Alignment = BoxContainer.AlignmentMode.End };
        Button all = SessionWidgets.RowTool(OwnChanges.KeepRow, OwnChanges.KeepHelp + " (Shift+Enter)", t, (row, place) => { if (CanAnswer(buttons)) Ask(row, place); }, null, "all", textSize: true); all.Name = KeepAllName;
        buttons.AddChild(all);
        Sheet(column, buttons);
    }

    private Control Line(string mark, string name, string now, string before, string? note, OwnChange? change, string variation)
    {
        TokenSet t = Tokens();
        var holder = new PanelContainer { ThemeTypeVariation = variation, CustomMinimumSize = new Vector2(0, t.Px("control.height")) };
        var row = new HBoxContainer(); holder.AddChild(row);
        Label sign = ChromeWidgets.Text(mark, ""); sign.CustomMinimumSize = new Vector2(t.Px("icon.small"), 0); row.AddChild(sign);
        void Cell(string text, string look, float share) { Label cell = ChromeWidgets.Text(text, look, true); cell.TooltipText = text; cell.SizeFlagsHorizontal = SizeFlags.ExpandFill; cell.SizeFlagsStretchRatio = share; row.AddChild(cell); }
        string head = change == null ? "MicroLabel" : "";
        Cell(name, head, 1.2f); Cell(now, head, 1); Cell(before, change == null ? "MicroLabel" : "DimLabel", 1); Cell(note ?? "", "DimLabel", 1);
        var actions = new HBoxContainer { Alignment = BoxContainer.AlignmentMode.End, CustomMinimumSize = new Vector2(t.Px("control.height") * 6, 0) }; row.AddChild(actions);
        if (change == null) return holder;
        holder.SetMeta("place", change.Place); holder.SetMeta("kept", change.Kept);
        holder.GuiInput += e => { if (e is InputEventMouseButton { Pressed: true, ButtonIndex: MouseButton.Left }) Choose(change.Place); };
        void Press(string command, string? place) { if (holder.IsVisibleInTree()) Ask(command, place); }
        if (OwnChanges.AsSixCs(change) is { } sixCs)
        {
            Button copySixCs = ChromeWidgets.Tool(OwnChanges.CopySixCs, OwnChanges.CopySixCsHelp);
            copySixCs.Name = CopySixCsName;
            copySixCs.FocusMode = FocusModeEnum.All;
            copySixCs.AccessibilityName = OwnChanges.CopySixCs + " for " + change.Name;
            copySixCs.Pressed += () =>
            {
                if (!holder.IsVisibleInTree()) return;
                (CopyText ?? DisplayServer.ClipboardSet)(sixCs);
                Safe.Raise(Copied, change, sixCs);
            };
            actions.AddChild(copySixCs);
        }
        if (change.Waits)
        {
            Button keep = SessionWidgets.RowTool(OwnChanges.KeepRow, OwnChanges.KeepHelp + " (Enter)", t, Press, change.Place, textSize: true); keep.Name = KeepName; keep.FocusMode = FocusModeEnum.All; actions.AddChild(keep);
        }
        Button back = SessionWidgets.RowTool(OwnChanges.BackRow, OwnChanges.BackHelp + " (Delete)", t, Press, change.Place, textSize: true); back.Name = BackName; back.FocusMode = FocusModeEnum.All; actions.AddChild(back);
        return holder;
    }

    private int Index(IReadOnlyList<OwnChange> changes) => Math.Max(0, changes.ToList().FindIndex(change => change.Place == Chosen));

    private void Choose(string place) { Chosen = place; Fill(Changes, state); }

    private void Ask(string row, string? place)
    {
        if (place != null) Chosen = place;
        Safe.Raise(Asked, row, place);
    }

    public override bool Key(string key)
    {
        if (Changes.Count == 0) return false;
        OwnChange chosen = Changes[Index(Changes)];
        switch (key)
        {
            case "Up" or "Down": Choose(Changes[Math.Clamp(Index(Changes) + (key == "Up" ? -1 : 1), 0, Changes.Count - 1)].Place); return true;
            // A change that is kept, or cannot be, is asked all the same: the row says why.
            case "Enter" or "Kp Enter": Ask(OwnChanges.KeepRow, chosen.Place); return true;
            case "Shift+Enter" or "Shift+Kp Enter": Ask(OwnChanges.KeepRow, null); return true;
            case "Delete": Ask(OwnChanges.BackRow, chosen.Place); return true;
            default: return false;
        }
    }
}
