using System;
using System.IO;
using Godot;

namespace Magic600.Chrome;

// K2 macro check/import sheet: virtualized row list with tile, name, turns, source label, status icon + hint,
// inline conflict resolution (leave out or rename), and a single Import button enabled once all conflicts resolve.
public sealed partial class MacroFilesSheet : ChromeOverlay
{
    public const string SheetName = "MacroFilesSheet", RowsName = "MacroFileRows", ImportName = "MacroImportYes";
    private const int Shown = 10;

    private readonly MacroFiles model;
    private readonly VBoxContainer rows = new() { Name = RowsName, SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly ScrollContainer scroll = new() { HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled, SizeFlagsVertical = SizeFlags.ExpandFill };
    private readonly Label title = ChromeWidgets.Text("", "SheetTitle", true), problem = ChromeWidgets.Text("", "AccentLabel", true), status = ChromeWidgets.Text("", "MicroLabel", true);
    private Button? importBtn;
    private float tall;
    private TokenSet? measured;
    private (int First, int Count) built;

    public event Action? Confirmed;

    public MacroFilesSheet(MacroFiles model, Func<TokenSet> tokens) : base(tokens, .58f, .10f)
    {
        (this.model, Name) = (model, SheetName);
        rows.AddThemeConstantOverride("separation", 0); scroll.AddChild(rows);
        scroll.GetVScrollBar().ValueChanged += _ => Follow(); scroll.Resized += Follow;
        Closed += () => model.Close(); model.Changed += Sync; model.ResolutionsChanged += UpdateFooter;
    }

    public void Sync()
    {
        if (!IsInstanceValid(this)) return;
        if (model.Shown is not { } check) { if (IsOpen) Close(); return; }
        TokenSet t = Tokens();
        if (!ReferenceEquals(t, measured)) { measured = t; tall = Math.Max(t.Px("row.height"), t.Px("control.height") + 4); }
        ChromeWidgets.Detach(title); ChromeWidgets.Detach(problem); ChromeWidgets.Detach(status); ChromeWidgets.Detach(scroll);
        SessionWidgets.Clear(Panel);
        var column = new VBoxContainer();
        (title.Text, title.TooltipText) = (MacroFiles.SafeText(Path.GetFileName(check.File)), MacroFiles.SafeText(check.File, 160));
        problem.Visible = !check.Passed && check.Problems.Count > 0;
        if (problem.Visible) problem.Text = problem.TooltipText = MacroFiles.SafeText(check.Problems[0].Message, 120);
        scroll.CustomMinimumSize = new Vector2(0, tall * Math.Clamp(check.Macros.Count, 1, Shown));
        column.AddChild(title); column.AddChild(ChromeWidgets.Text(MacroFiles.NoSockets, "MicroLabel", true)); column.AddChild(problem); column.AddChild(scroll); column.AddChild(new HSeparator());
        var footer = new HBoxContainer();
        status.SizeFlagsHorizontal = SizeFlags.ExpandFill; footer.AddChild(status);
        Button stay = ChromeWidgets.Tool("Cancel", "Close without importing"); stay.Pressed += () => { if (CanAnswer(footer)) Close(); }; footer.AddChild(stay);
        importBtn = SessionWidgets.RowTool(MacroFiles.ImportRow, "Import all checked macros as one undo step", t, (_, _) => { if (CanAnswer(footer)) Safe.Raise(Confirmed); }, MacroFiles.ConfirmWord, "confirm", textSize: true);
        importBtn.Name = ImportName; footer.AddChild(importBtn);
        Sheet(column, footer);
        if (!IsOpen) { scroll.ScrollVertical = 0; Open(); stay.GrabFocus(); }
        BuildRows(t, check); UpdateFooter();
    }

    private (int First, int Count) InView(int total) => MacroFiles.VisibleRange(total, tall, scroll.ScrollVertical, scroll.Size.Y > 0 ? scroll.Size.Y : tall * Shown);
    private void Follow()
    {
        if (!IsInstanceValid(this) || !IsOpen || model.Shown is not { } check) return;
        (int first, int count) = InView(check.Macros.Count);
        if (first < built.First || first + count > built.First + built.Count) BuildRows(Tokens(), check);
    }

    private void BuildRows(TokenSet t, MacroCheck check)
    {
        SessionWidgets.Clear(rows); built = InView(check.Macros.Count);
        if (built.First > 0) rows.AddChild(new Control { Name = "RowsAbove", CustomMinimumSize = new Vector2(0, built.First * tall) });
        for (int i = built.First; i < built.First + built.Count; i++) rows.AddChild(Row(t, check.Macros[i]));
        if (check.Macros.Count - built.First - built.Count is > 0 and var left) rows.AddChild(new Control { Name = "RowsBelow", CustomMinimumSize = new Vector2(0, left * tall) });
    }

    private Control Row(TokenSet t, MacroCheckRow one)
    {
        string safeName = MacroFiles.SafeText(one.Name);
        var holder = new PanelContainer { ThemeTypeVariation = "Row", CustomMinimumSize = new Vector2(0, tall) };
        var line = new HBoxContainer(); holder.AddChild(line);
        line.AddChild(new MacroTile(one.Tile, t, safeName));
        Label name = ChromeWidgets.Text(safeName, "", true); name.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        name.TooltipText = one.Note.Length > 0 ? safeName + "\n" + MacroFiles.SafeText(one.Note, 120) : safeName;
        line.AddChild(name);
        if (one.Turns is { } turns) line.AddChild(ChromeWidgets.Text(SolveHistory.Counted(turns, "turn"), "MicroLabel"));
        if (one.Action != "damaged") line.AddChild(ChromeWidgets.Text(MacroFiles.WhoLabel(one.Who, one.Import), "MicroLabel"));
        (string icon, string hint, string colour) = one.Action switch
        {
            "new" => ("preview.promote", "New", "accent.strong"), "same" => ("task.ok", "Already there", "text.dim"),
            "conflict" => ("severity.warning", "Conflict", "severity.warning"),
            _ => ("severity.error", one.Problem is { Length: > 0 } p ? "Damaged: " + MacroFiles.SafeText(p, 120) : "Damaged", "severity.error"),
        };
        Label sign = ChromeWidgets.Text("", "MicroLabel"); ChromeIcons.Apply(sign, icon, t.Px("icon.small"));
        sign.AddThemeColorOverride("font_color", t.C(colour)); sign.TooltipText = hint; sign.MouseFilter = MouseFilterEnum.Pass;
        line.AddChild(sign);
        if (one.Action == "conflict")
        {
            string raw = one.Name; bool leftOut = model.IsLeftOut(raw);
            Button leave = ChromeWidgets.Tool("Leave out", "Skip this macro", true, "TabButton");
            leave.SetPressedNoSignal(leftOut); leave.Pressed += () => model.ToggleLeaveOut(raw); line.AddChild(leave);
            var field = new LineEdit { PlaceholderText = "New name", MaxLength = LibraryModel.NameLength, Text = model.RenameOf(raw) ?? "", CustomMinimumSize = new Vector2(120, 0), Editable = !leftOut };
            field.TextChanged += text => model.SetRename(raw, text); line.AddChild(field);
        }
        return holder;
    }

    private void UpdateFooter()
    {
        if (importBtn == null || !IsInstanceValid(importBtn)) return;
        string? why = model.ImportReason();
        importBtn.Disabled = why != null;
        importBtn.TooltipText = why ?? $"Import {SolveHistory.Counted(model.ImportCount(), "macro")} as one undo step";
        status.Text = status.TooltipText = why ?? $"{SolveHistory.Counted(model.ImportCount(), "macro")} to import";
    }

    public override bool Key(string key) { if (key != "Escape") return false; Close(); return true; }
}
