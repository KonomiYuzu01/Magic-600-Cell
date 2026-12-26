using System;
using System.Collections.Generic;
using System.Linq;
using Magic600.Chrome;

namespace Magic600.Shell;

public partial class Shell
{
    /// <summary>K2, for what stands beside a piece: the views as they are drawn now, and a number that is another one whenever a
    /// view turned, zoomed, was panned or has another size, layout or cap.</summary>
    private (long Seen, IReadOnlyList<D02.ShellGrip.GripPane> Panes) PiecePanes(CorePlaces places)
    {
        _globalShape ??= D02.ShellShape.Read(D02.ShellShape.OpeningPath());
        var panes = GripPanes(places).ToArray();
        var seen = new HashCode();
        // A layout's chart turns with the camera and is a function, so its camera is counted here.
        seen.Add(D02.ShellHopf.Drawn);
        foreach (var turn in Transposed(_camera.Spin)) seen.Add(turn);
        foreach (var (name, rect, view) in panes)
        {
            seen.Add(name);
            seen.Add(rect);
            // The numbers of the view, without the lists and the chart, which are compared by what is in them.
            seen.Add(view with { Q = Array.Empty<double>(), FocusPole = null, Chart = null });
            foreach (var number in view.Q.Concat(view.FocusPole ?? Array.Empty<double>())) seen.Add(number);
        }
        return (seen.ToHashCode(), panes);
    }
}
