using System.Collections.Generic;
using System.Linq;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>The right column of a live solve: the steps of solving from top to bottom in one pane, and the preview beside them
/// (docs/progress/1.0/k2-picks.md, section 1). Nobody makes it while no part hands over a control
/// (<see cref="ShellAdapters.Place"/>).</summary>
internal sealed class SolvingSteps(FrameModel model)
{
    public const string Pane = "steps", Preview = "preview";
    /// <summary>What the views keep of the width beside the steps alone, as a pane that is dropped there leaves it, and beside
    /// the steps with a preview; and the preview's part of what those two have.</summary>
    public const double Alone = .6, Both = .5, Part = .55;
    private bool _previewed;
    private double _share = Alone;
    // The layout that was shown last, the ones that have had the steps, and the ones in which the solver closed them.
    private string? _in;
    private readonly HashSet<string> _had = [], _closed = [];

    /// <summary>Whether the layout shown is one that the solver changed before it ever had the steps.</summary>
    public bool Owed { get; private set; }

    /// <summary>The frame shows this layout, after a choice, a reset or any change; changed: it is not the layout's own
    /// arrangement. Whether the steps belong to it, open or closed by the solver: then the layout without them counts as
    /// changed, and its reset brings them back. bare: the layout has the map of the orbits of its own, in their place
    /// (<see cref="OrbitMap.Pane"/>): it never gets them by itself, and what the solver opens there is the solver's.</summary>
    public bool Stand(string layout, bool changed, bool bare = false)
    {
        var same = _in == layout;
        (_in, Owed) = (layout, false);
        if (bare) return false;
        if (model.IsOpen(Pane))
        {
            _had.Add(layout);
            _closed.Remove(layout);
            return true;
        }
        if (changed)
        {
            Owed = !_had.Contains(layout);
            if (!Owed) _closed.Add(layout);
            return !Owed;
        }
        // The layout in use is its own again only by a reset. One that is chosen again stays without the steps closed there.
        if (same || !_closed.Contains(layout))
        {
            _had.Add(layout);
            _closed.Remove(layout);
            Show();
        }
        return true;
    }

    /// <summary>A step of the layout history, or a solve that opens, brought this layout: the steps stand there as they did then, or
    /// are closed where the solver had closed them. Whether they belong to it.</summary>
    public bool Takes(string layout, bool closed, bool bare)
    {
        (_in, Owed) = (layout, false);
        if (bare) return false;
        _had.Add(layout);
        if (closed) _closed.Add(layout); else _closed.Remove(layout);
        if (!closed && !model.IsOpen(Pane)) Show();
        return true;
    }

    /// <summary>The solve was left: where its solver had closed the steps says nothing of the next one.</summary>
    public void Forget() { _closed.Clear(); _had.RemoveWhere(layout => layout != _in); }

    /// <summary>Whether a layout that is shown or reset at its own arrangement gets the steps (<see cref="Stand"/>): what the sheet of
    /// a prepared layout goes by.</summary>
    public bool Comes(string layout, bool bare) => !bare && (layout == _in || !_closed.Contains(layout));

    /// <summary>Puts the steps beside what the solver has in a layout that they changed, once for each.</summary>
    public void Give(string layout)
    {
        if (!Owed || _in != layout || model.IsOpen(Pane)) return;
        Owed = false;
        _had.Add(layout);
        Show();
    }

    /// <summary>Opens the column at the right of the two views, beside a preview that is open.</summary>
    public void Show() => model.Itself(() =>
    {
        model.Drop(Pane, FrameModel.Pair, DropZone.Right);
        if (model.IsOpen(Preview)) Beside();
    });

    /// <summary>A preview that opens goes between the views and the steps, and the two get more of the width while it is open. One
    /// that the solver then moves stays where they put it, and so does a divider.</summary>
    public void Follow()
    {
        var before = _previewed;
        _previewed = model.IsOpen(Preview);
        if (_previewed == before || !model.IsOpen(Pane)) return;
        if (_previewed) Beside();
        else if (Divider() is { } divider && divider.Ratio == Both) model.Itself(() => model.Resize(divider, _share));
    }

    private void Beside() => model.Itself(() =>
    {
        if (!model.Drop(Preview, Pane, DropZone.Left) || Divider() is not { } divider || divider.Ratio < Both) return;
        if (divider.Ratio != Both) _share = divider.Ratio;
        model.Resize(divider, Both);
        if (divider.B is { IsSplit: true, A: { } first } two && first.Tabs.Contains(Preview)) model.Resize(two, Part);
    });

    /// <summary>The divider with the views at its left and the steps at its right, or null where the solver stands them otherwise.</summary>
    private PaneNode? Divider()
    {
        for (var at = model.Centre; at.IsSplit;)
        {
            bool views = at.A!.Panes().Contains(FrameModel.Pair), steps = at.B!.Panes().Contains(Pane);
            if (views && steps) return at.Horizontal ? at : null;
            if (views == steps) return null;
            at = views ? at.A : at.B;
        }
        return null;
    }
}
