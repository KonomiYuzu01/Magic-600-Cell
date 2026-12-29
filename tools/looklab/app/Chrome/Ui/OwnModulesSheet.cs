using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// K2 gap 26w: the list of the program's modules, in the form of OwnChangesSheet: one line for each, with what stands in its place, the solver's
// copies under it, and what may be pressed. The examples stand before them. It draws ModuleList and decides nothing; Escape closes it.
public sealed partial class OwnModulesSheet : ChromeOverlay
{
    public const string SheetName = "OwnModulesSheet", RowsName = "OwnModulesRows";
    public event Action<ModulePress>? Pressed;

    public OwnModulesSheet(Func<TokenSet> tokens) : base(tokens, .5f, .12f) { Name = SheetName; }

    public void Show(ModuleList? list, IReadOnlyList<ModuleLine> samples) { Fill(list, samples, 0); Open(); }
    public void Refresh(ModuleList? list, IReadOnlyList<ModuleLine> samples) { if (IsOpen) Fill(list, samples, Panel.FindChildren("*", nameof(ScrollContainer), true, false).OfType<ScrollContainer>().FirstOrDefault()?.ScrollVertical ?? 0); }

    private void Fill(ModuleList? list, IReadOnlyList<ModuleLine> samples, int at)
    {
        TokenSet t = Tokens(); SessionWidgets.Clear(Panel);
        var column = new VBoxContainer(); Panel.AddChild(column);
        column.AddChild(ChromeWidgets.Text(OwnModules.Title, "TitleLabel", true));
        foreach (string line in list?.Told ?? new[] { OwnModules.Reading }) { Label told = ChromeWidgets.Text(line, "DimLabel", true); told.TooltipText = line; column.AddChild(told); }
        if (list == null) return;
        var rows = new VBoxContainer { Name = RowsName, SizeFlagsHorizontal = SizeFlags.ExpandFill };
        foreach (ModuleLine line in samples.Concat(list.Lines)) rows.AddChild(Line(line, t));
        var scroll = new ScrollContainer { HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled };
        scroll.AddChild(rows); column.AddChild(scroll);
        // As high as its rows are in this theme, as far as the window has room.
        scroll.CustomMinimumSize = new Vector2(0, Math.Min(rows.GetCombinedMinimumSize().Y, GetViewportRect().Size.Y * .7f));
        Callable.From(() => { if (IsInstanceValid(scroll)) scroll.ScrollVertical = at; }).CallDeferred();
        if (list.AllBack is not { } all) return;
        column.AddChild(new HSeparator());
        var buttons = new HBoxContainer { Alignment = BoxContainer.AlignmentMode.End }; column.AddChild(buttons); buttons.AddChild(Button(all));
    }

    private Control Line(ModuleLine line, TokenSet t)
    {
        var holder = new PanelContainer { ThemeTypeVariation = "Row", CustomMinimumSize = new Vector2(0, t.Px("control.height")), TooltipText = line.Why ?? "" };
        var row = new HBoxContainer(); holder.AddChild(row);
        if (line.Under) row.AddChild(new Control { CustomMinimumSize = new Vector2(t.Px("control.height"), 0), MouseFilter = MouseFilterEnum.Pass });
        void Cell(string text, string look) { Label cell = ChromeWidgets.Text(text, look, true); cell.TooltipText = line.Why ?? text; cell.MouseFilter = MouseFilterEnum.Pass; cell.SizeFlagsHorizontal = SizeFlags.ExpandFill; row.AddChild(cell); }
        Cell(line.Name, ""); Cell(line.Stands, "DimLabel");
        foreach (ModulePress press in line.Presses) row.AddChild(Button(press));
        return holder;
    }

    private Button Button(ModulePress press) { Button button = ChromeWidgets.Tool(press.Word, press.Help); button.Pressed += () => Safe.Raise(Pressed, press); return button; }
}
