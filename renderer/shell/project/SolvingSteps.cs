using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>The right column of a live solve: the steps of solving from top to bottom in one pane, and the preview under them
/// (docs/progress/1.0/k2-picks.md, section 1). Nobody makes it while no part hands over a control
/// (<see cref="ShellAdapters.Place"/>).</summary>
internal sealed class SolvingSteps(FrameModel model)
{
    public const string Pane = "steps", Preview = "preview";
    private bool _previewed;

    /// <summary>Opens the column at the right of the two views, over a preview that is open.</summary>
    public void Show() => model.Itself(() =>
    {
        model.Drop(Pane, FrameModel.Pair, DropZone.Right);
        if (model.IsOpen(Preview)) model.Drop(Preview, Pane, DropZone.Bottom);
    });

    /// <summary>A preview that opens goes under the steps. One that the solver then moves stays where they put it.</summary>
    public void Follow()
    {
        bool before = _previewed;
        _previewed = model.IsOpen(Preview);
        if (_previewed && !before && model.IsOpen(Pane)) model.Itself(() => model.Drop(Preview, Pane, DropZone.Bottom));
    }
}
