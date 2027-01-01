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
    /// <remarks>Whole are those of them in which what is named by its place may stand: no half of a split Local, neither of the
    /// split that is asked for nor of the one that is still on the screen (SetPanes waits while the surface settles).</remarks>
    private (long Seen, IReadOnlyList<D02.ShellGrip.GripPane> Panes, IReadOnlyList<D02.ShellGrip.GripPane> Whole) PiecePanes(CorePlaces places)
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
        var split = (D02.ShellSlice.Split || _seats.Split) && !D02.ShellRaw.On;
        seen.Add(split);
        return (seen.ToHashCode(), panes, Array.FindAll(panes, pane => PuzzleMarks.Carries(pane.Name, split)));
    }
}
