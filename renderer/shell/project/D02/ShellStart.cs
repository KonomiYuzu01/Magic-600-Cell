using System;

namespace Magic600.Shell.D02;

/// <summary>
/// Which start this window is (K2). Two starts show the surfaces: the watched one, the launch's --d02, which reads a
/// sample, plays a script and stays behind the owner's window; and the solver's (launch.py --solve and --session), which
/// shows the live solve and nothing of a sample. A measured run is neither: it brings a session of its own, as sample mode
/// does. --solve --d02 is watched. renderer/shell/start-surfaces.json lists the starts and every place that asks.
/// </summary>
public sealed record ShellStart(bool Watched, bool Solving)
{
    /// <summary>Whether the surfaces are on.</summary>
    public bool Surfaces => Watched || Solving;

    public static ShellStart Of(Func<string, string?> variable)
    {
        bool On(string name) => variable(name) == "1";
        bool watched = On("M600_D02");
        return new(watched, !watched && On("M600_CHROME") && !On("M600_MEASURED") && !On("M600_SAMPLE"));
    }
}
