using System.Collections.Generic;
using System.Linq;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>The right column of a live solve: the steps of solving from top to bottom in one pane
/// (docs/progress/1.0/k2-picks.md, section 1). A preview stands in the two views and takes nothing of their width (ADR-D01.10). Nobody makes it while no part hands over a control
/// (<see cref="ShellAdapters.Place"/>).</summary>
internal sealed class SolvingSteps(FrameModel model)
{
    public const string Pane = "steps";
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
            if (_had.Contains(layout)) _closed.Add(layout); else Owed = true;
            return false;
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

    /// <summary>Puts the steps beside what the solver has in a layout that they changed, once for each.</summary>
    public void Give(string layout)
    {
        if (!Owed || _in != layout || model.IsOpen(Pane)) return;
        Owed = false;
        _had.Add(layout);
        Show();
    }

    /// <summary>Opens the column at the right of the two views.</summary>
    public void Show() => model.Itself(() => model.Drop(Pane, FrameModel.Pair, DropZone.Right));
}
