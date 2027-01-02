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
    private bool again;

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
            // The letters can be other ones after the words: a cell that is made or told outside the window has the window's own only when it stands there.
            press.ThemeChanged += Again;
            cells.Add(orbit, press); grid.AddChild(press);
        }
        var later = this.WhenSeen(Refresh); rail.Source.Changed += later.Told; rail.OrderChanged += later.Told; frame.OnLook(later.Told);
        Refresh();
    }

    // A cell tells of its new letters before it has measured its words in them, so all are fitted together when each has: in the same picture.
    private void Again()
    {
        if (again) return; again = true;
        Callable.From(() => { again = false; if (IsInstanceValid(this)) foreach (Button press in cells.Values) Fit(press); }).CallDeferred();
    }

    // A cell is as wide as its words, and no wider than the narrowest pane shows: there the words break.
    private void Fit(Button press)
    {
        press.AutowrapMode = TextServer.AutowrapMode.Off; press.CustomMinimumSize = Vector2.Zero;
        float words = Math.Max(press.GetMinimumSize().X, frame.Tokens.Px("control.height") * 4), most = FrameFit.FreePaneMinWidth - 40;
        if (words > most) press.AutowrapMode = TextServer.AutowrapMode.WordSmart;
        press.CustomMinimumSize = new Vector2(Math.Min(words, most), 0);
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
            Fit(press);
            if (OrbitMap.Stale(source)) press.AddThemeColorOverride("font_color", t.C("state.stale")); else press.RemoveThemeColorOverride("font_color");
        }
    }
}
