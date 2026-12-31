using System;
using System.Collections.Generic;
using Godot;

namespace Magic600.Chrome;

// The pane of the solver's own 3D view: the room for the core's picture and one line under it (OwnStageView.Line).
public sealed partial class OwnStagePanel : VBoxContainer
{
    private readonly OwnStageView _view;
    private readonly Control _stage;
    private readonly Label _line;

    public OwnStagePanel(OwnStageView view)
    {
        (_view, Name) = (view, "OwnStage");
        _stage = new Control { Name = "OwnPicture", SizeFlagsHorizontal = SizeFlags.ExpandFill, SizeFlagsVertical = SizeFlags.ExpandFill, MouseFilter = MouseFilterEnum.Ignore };
        AddChild(_stage);
        _line = ChromeWidgets.Text("", "DimLabel");
        // Wraps and is not clipped: a label that does both is one pixel high in Godot.
        (_line.Name, _line.AutowrapMode, _line.SizeFlagsHorizontal) = ("OwnLine", TextServer.AutowrapMode.WordSmart, SizeFlags.ExpandFill);
        AddChild(_line);
        Refresh();
    }

    public void Refresh()
    {
        if (!IsInstanceValid(this)) return;
        _line.Text = _view.Line;
        _line.TooltipText = _view.Detail ?? "";
        _line.ThemeTypeVariation = _view.Tone == OwnStageTone.Warning ? "ContentLabel" : "DimLabel";
    }

    public PaneRect? StageRect()
    {
        if (!IsInstanceValid(this) || !IsVisibleInTree() || !_view.IsOpen) return null;
        Rect2 r = _stage.GetGlobalRect();
        int w = (int)MathF.Round(r.Size.X), h = (int)MathF.Round(r.Size.Y);
        return w > 0 && h > 0 ? new PaneRect((int)MathF.Round(r.Position.X), (int)MathF.Round(r.Position.Y), w, h) : null;
    }

    public IEnumerable<Rect2> Openings() => _view.Opening(StageRect()) is { } r ? new[] { new Rect2(r.X, r.Y, r.Width, r.Height) } : Array.Empty<Rect2>();
}
