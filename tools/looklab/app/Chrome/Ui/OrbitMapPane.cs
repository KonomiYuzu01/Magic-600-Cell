using System;
using System.Collections.Generic;
using Godot;

namespace Magic600.Chrome;

// K2 gap package 8a: the place of the map of the 35 orbits. Until the drawn map stands here it is a plain grid, in the order of the
// rail's cells and from the rail's own state (OrbitMap has the words). A press opens the orbit's page on the rail.
public sealed partial class OrbitMapPane : VBoxContainer
{
    private readonly OrbitRail rail;
    private readonly ChromeFrame frame;
    private readonly Label head;
    private readonly HFlowContainer grid;
    private readonly Dictionary<int, Button> cells = new();

    public OrbitMapPane(OrbitRail rail, ChromeFrame frame, Action<int> open)
    {
        this.rail = rail; this.frame = frame; Name = "OrbitMap";
        HelpTopics.Mark(this, "orbit");
        head = ChromeWidgets.Text("", "MicroLabel", true); AddChild(head);
        var scroll = new ScrollContainer { HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled, SizeFlagsVertical = SizeFlags.ExpandFill }; AddChild(scroll);
        grid = new HFlowContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill }; scroll.AddChild(grid);
        foreach (RailCell cell in rail.Cells())
        {
            int orbit = cell.Orbit; Button press = ChromeWidgets.Tool("", "", true); press.Name = "OrbitMap" + cell.Id;
            // The pressed look is the working orbit's, so it follows the rail and not the click.
            press.Pressed += () => { open(orbit); Refresh(); };
            cells.Add(orbit, press); grid.AddChild(press);
        }
        var later = this.WhenSeen(Refresh); rail.Source.Changed += later.Told; rail.OrderChanged += later.Told; frame.OnLook(later.Told);
        Refresh();
    }

    public void Refresh()
    {
        if (!IsInstanceValid(this) || !IsInstanceValid(rail)) return;
        TokenSet t = frame.Tokens; IRailSource source = rail.Source; int at = 0;
        head.Text = " " + OrbitMap.Head(source); head.TooltipText = OrbitMap.Head(source);
        foreach (RailCell cell in rail.Cells())
        {
            Button press = cells[cell.Orbit]; grid.MoveChild(press, at++);
            press.Text = OrbitMap.Name(cell) + "\n" + OrbitMap.Words(cell, source); press.TooltipText = OrbitMap.Tip(cell, source);
            press.SetPressedNoSignal(cell.Working);
            // A cell is as wide as its words, and no wider than the narrowest pane shows: there the words break.
            press.AutowrapMode = TextServer.AutowrapMode.Off; press.CustomMinimumSize = Vector2.Zero;
            float words = Math.Max(press.GetMinimumSize().X, t.Px("control.height") * 4), most = FrameFit.FreePaneMinWidth - 40;
            if (words > most) press.AutowrapMode = TextServer.AutowrapMode.WordSmart;
            press.CustomMinimumSize = new Vector2(Math.Min(words, most), 0);
            if (OrbitMap.Stale(source)) press.AddThemeColorOverride("font_color", t.C("state.stale")); else press.RemoveThemeColorOverride("font_color");
        }
    }
}
