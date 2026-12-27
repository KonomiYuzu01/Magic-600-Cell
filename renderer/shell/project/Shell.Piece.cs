using System;
using System.Collections.Generic;
using System.Linq;
using Magic600.Chrome;

namespace Magic600.Shell;

public partial class Shell
{
    /// <summary>K2, for what stands beside a piece: the views as they are drawn now, and a number that is another one whenever a
    /// view turned, zoomed, was panned or has another size, layout or cap. The number is taken from the views that are handed
    /// out, never from a list of the things they are made of: such a list forgot the raw clip and a hidden Local.</summary>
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
            seen.Add(rect);
            PuzzleMarks.Count(ref seen, name, view);
        }
        return (seen.ToHashCode(), panes);
    }
}
