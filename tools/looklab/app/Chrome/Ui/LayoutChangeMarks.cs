using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// ADR-D03 C21 (ADR-D03.8): the one-time mark of a changed layout cell, in the slot layout.change: the edge that
// state.preview gives. One layer above the frame draws it over each marked cell, so no cell's own layout changes and
// a frame without the layer is as it was. The mark appears and clears with no curve (the framework's section 11.4).
public sealed partial class LayoutChangeLayer : Control
{
    public const string LayerName = "LayoutChangeMarks";
    // The edge's width, in pixels.
    public const float Edge = 2;
    private readonly ChromeFrame frame;
    private IReadOnlyList<(string Cell, Control Over)> shown = Array.Empty<(string, Control)>();

    // The cells that carry the mark on screen now, by their ids.
    public IReadOnlyList<string> Cells => shown.Where(cell => IsInstanceValid(cell.Over)).Select(cell => cell.Cell).ToArray();

    public LayoutChangeLayer(ChromeFrame frame)
    {
        this.frame = frame; Name = LayerName; MouseFilter = MouseFilterEnum.Ignore; Visible = false;
        SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect); SetMeta("slot", LayoutChanges.Slot);
    }

    // The marked cells as the frame last made them; none hides the layer.
    public void Show(IReadOnlyList<(string Cell, Control Over)> cells)
    {
        shown = cells; Visible = cells.Count > 0; QueueRedraw();
    }

    // A cell is laid out after it is made, and a window that changes size moves it: the edge follows.
    public override void _Process(double delta) { if (Visible) QueueRedraw(); }

    public override void _Draw()
    {
        Color ink = frame.Tokens.C("state.preview");
        foreach ((_, Control over) in shown)
        {
            if (!IsInstanceValid(over) || !over.IsVisibleInTree()) continue;
            Rect2 rect = over.GetGlobalRect();
            if (PartStyles.Stands && PartStyles.Now.Form("window.layout") is IDrawnForm form)
            {
                DrawSetTransform(rect.Position - GlobalPosition); form.Draw(this, new PartLook(new PartSize((int)rect.Size.X, (int)rect.Size.Y), PartStates.Chosen, Array.Empty<double>(), 0)); DrawSetTransform(Vector2.Zero); continue;
            }
            DrawRect(new Rect2(rect.Position - GlobalPosition, rect.Size).Grow(-Edge / 2), ink, false, Edge);
        }
    }
}
