using System.Collections.Generic;
using System.Globalization;
using System.Linq;

namespace Magic600.Chrome;

// The acceptance run of 8 December 2026 (A11, A12): readings over the solving state that the run asked for. They sit
// apart from Solving.cs, whose bytes the learning fixtures' digest pins (tests/test_d03_e.py, sample_digest).

// A11: "Switch working orbit" naming the working orbit ran and changed nothing. The hosts' gates refuse it before it
// runs, with the argument form; with no argument the row steps to the next orbit (ADR-D03.29).
public static class OrbitSwitch
{
    public static string Working(int orbit) => $"{OrbitAtlas.Name(orbit)} is already the working orbit; it needs another orbit from O00 to O34";

    public static string? Reason(SolvingState state, string? argument)
    {
        if (argument == null) return null;
        // The orbit as SolvingDemo.SwitchOrbit reads its argument (O07 or 7).
        if (!int.TryParse(argument.TrimStart('p', 'c', 'O'), NumberStyles.None, CultureInfo.InvariantCulture, out int to) || to >= OrbitAtlas.Count)
            return ResidualsView.NoOrbit;
        return to == state.Orbit ? Working(to) : null;
    }
}

// A11: the classes summed past the orbit's size, with wrong buffer occupants while no buffer was set. With no buffer
// set no position is a buffer, so the strip's orbit has none. Another orbit's tuple is kept inside the state, so its
// classes stay as the state gives them.
public static class ResidualClasses
{
    public const string WrongBuffer = "Wrong buffer occupants";

    public static IReadOnlyList<(string Class, string Numeral)> Of(SolvingState state, int orbit)
    {
        IReadOnlyList<(string Class, string Numeral)> rows = state.Classes(orbit);
        if (orbit != state.Orbit || state.BufferA != null || state.BufferB != null || state.Residuals[orbit].WrongBuffer == null) return rows;
        return rows.Select(row => row.Class == WrongBuffer ? (row.Class, Numeral: OrbitResidual.Numeral(0)) : row).ToArray();
    }
}

// A12 (ADR-D01.4 item 7): a rail cell's state in short words, for its tooltip and the screen's text: the residual in the
// strip's words, then working, Next, and solved or open. The lock line (OrbitRailModel.Line) keeps its form, which the
// runs read.
public static class RailStates
{
    public static string Words(RailCell cell, SolvingState state) =>
        string.Join(" · ", new[] { state.ResidualReading(cell.Orbit), cell.Working ? "working" : null, cell.Next ? "Next" : null, cell.Solved ? "solved" : "open" }.OfType<string>());
}
