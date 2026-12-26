using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using Magic600.Chrome;

// ADR-D02 fix round, group A2 (Astra round 1: D02-09, D02-10, D02-11, D02-18, D02-25): the seat hold, the Word panel's
// log tab and crossing sentence, the tint legend at a head without pose rows, and the ν-correction multiplicity.
internal static partial class Program
{
    private static string Repo(string path) => File.ReadAllText(Path.Combine(Root, path.Replace('/', Path.DirectorySeparatorChar)));

    // D02-09: holding a seat releases nothing. With no release by the solver no twist trial is made however many ticks
    // pass; each release the solver makes is one trial. Q3.b's twelve-release rhythm is the shell's test driver's.
    private static void D02SeatHoldMakesNoUnreleasedTrial()
    {
        var checks = TwistCheck.FromRecord(Read("data/samples/jumble/wj-ia-300/cap-150.json"));
        var kept = new KeptChecks(new ReleaseRecord(), 150, 300);
        var jobs = new SampleJobs(3);
        var seat = new SeatHold();
        seat.Hold(checks.Keys);
        Check(seat.Held && seat.Keys.SequenceEqual(Enumerable.Range(1, 12)), "the held seat does not offer its twelve twists");
        void Run(int ticks)
        {
            for (int t = 0; t < ticks; t++)
                foreach (var (release, item) in jobs.Tick()) kept.Complete(release, checks[item]);
        }
        Run(40);
        Check(kept.Released.Count == 0 && kept.Entries.Count == 0 && kept.Pending == null, "a held seat made a twist trial nobody released");
        long? one = seat.Release(3, kept, jobs);
        Check(one != null && kept.Released.SequenceEqual(new[] { one!.Value }) && kept.Pending == one, "the solver's release is not one trial");
        Run(jobs.Ticks);
        Check(kept.Entries.Count == 1 && kept.Entries[0] is CheckRow { Item: 3 } && kept.Pending == null, "the released twist's check did not complete");
        Run(40);
        Equal(kept.Released.Count, 1, "ticks after a release made more trials");
        Check(seat.Release(99, kept, jobs) == null && seat.Release(2, null, jobs) == null && kept.Released.Count == 1, "a twist the seat does not hold, or one with no kept checks, was released");
        seat.Clear();
        Check(!seat.Held && seat.Release(4, kept, jobs) == null && kept.Released.Count == 1, "a seat no longer held still releases");
        // The host's hold and tick make no release; the rhythm is the q3b script's driver step.
        string host = Read("app/Chrome/Ui/JumbleHost.cs");
        Check(!host.Contains("SeatRhythm", StringComparison.Ordinal) && !host.Contains("jobs.Request(", StringComparison.Ordinal), "the host holds the Q3.b rhythm or requests checks itself");
        string HostBody(string signature)
        {
            int at = host.IndexOf(signature, StringComparison.Ordinal);
            Check(at >= 0, "JumbleHost has no " + signature);
            return host[at..host.IndexOf("\n    }\n", at, StringComparison.Ordinal)];
        }
        Check(HostBody("public void HoldSeat()").Contains("seat.Hold(results.Keys);", StringComparison.Ordinal) && !HostBody("public void HoldSeat()").Contains("Release", StringComparison.Ordinal), "HoldSeat releases a twist");
        Check(!HostBody("public void Tick()").Contains("Release(", StringComparison.Ordinal) && HostBody("public void Tick()").Contains("Safe.Raise(Ticked, jobs.Now);", StringComparison.Ordinal), "a tick releases a twist");
        Check(host.Contains("public bool ReleaseSeatTwist(int item) => seat.Release(item, Checks, jobs) != null;", StringComparison.Ordinal), "the solver's release does not go through the held seat");
        string driver = Repo("renderer/shell/project/D02/ShellJumble.cs");
        Check(driver.Contains("step.TryGetProperty(\"seat_rhythm\", out var rhythm)", StringComparison.Ordinal) && driver.Contains("seatHost.ReleaseSeatTwist(released);", StringComparison.Ordinal),
            "the shell's driver does not stand in for the solver's releases");
        Check(Repo("renderer/shell/d02_scripts/q3b.json").Contains("\"seat_rhythm\"", StringComparison.Ordinal), "the q3b script does not release the twists itself");
    }

    // D02-10: the log tab's 35 residual levels in the rail's order, by the rail's own rule for the saved state, never
    // ticks read from ν; a saved state whose residuals are unknown reads unavailable.
    private static void D02LogTabShowsRailResidualLevels()
    {
        OrbitAtlas atlas = Atlas;
        const string prefix = "Log tab: N = 0 · residual levels in rail order: ";
        WordState solved = WordState.Read(Read("data/samples/jumble/on-zero/totals.json"));
        foreach (bool byId in new[] { true, false })
            Equal(WordLines.Log(solved, atlas, byId), "Log tab: N = 0 · no residual ticks", "the solved log tab");
        // nu-c0 is at N = 0 on the lattice with a nonzero ν row; its residuals are not known, so it draws no ticks (the
        // ν reading drew one per nonzero coordinate).
        WordState nu = WordState.Read(Read("data/samples/jumble/nu-c0/totals.json"));
        Check(nu.N == 0 && nu.OnLattice && nu.Nu!.Any(v => v != 0) && nu.Residuals == null, "nu-c0 is not at N = 0 with a nonzero ν row and unknown residuals");
        Equal(WordLines.Log(nu, atlas, true), "Log tab: " + LogTabMark.UnavailableLine, "a saved state without residuals");
        Equal(WordLines.Log(solved, null, true), "Log tab: " + LogTabMark.UnavailableLine, "a log tab without the atlas the rule reads");
        Equal(WordLines.Log(WordState.Read(Read("data/samples/jumble/wj-ia-300/totals.json")), atlas, true), "Log tab: undefined band · N 98,048", "the off-lattice log tab");
        Equal(WordLines.Log(null, atlas, true), "", "a log tab with no state");
        // A saved state with one orbit half home and one of unknown residual: 35 ticks in the rail's order, each the
        // rail's own cell for that state.
        var residuals = Enumerable.Repeat(SavedResidual.Home, OrbitAtlas.Count).ToArray();
        int pieces = atlas.Orbits[5].Pieces;
        residuals[5] = new SavedResidual(Math.Max(1, pieces / 2), 0, 0, 0);
        residuals[9] = new SavedResidual(null, 0, 0, 0);
        var partial = new WordState(0, true, new int[NuConstants.Count], residuals);
        var rail = new SolvingState("rail", "rail", atlas, -1, 0);
        for (int o = 0; o < OrbitAtlas.Count; o++)
            (rail.Residuals[o].NotHome, rail.Residuals[o].WrongBuffer, rail.Residuals[o].Orientation, rail.Residuals[o].UnknownFrames) =
                (residuals[o].NotHome, residuals[o].WrongBuffer, residuals[o].Orientation, residuals[o].UnknownFrames);
        foreach (bool byId in new[] { true, false })
        {
            IReadOnlyList<RailCell> cells = WordLines.SavedCells(residuals, atlas, byId)!;
            IReadOnlyList<RailCell> drawn = OrbitRailModel.Cells(rail, byId);
            Sequence(cells.Select(c => c.Orbit), OrbitRailModel.Order(atlas, byId), "the ticks are not in the rail's order");
            Sequence(cells.Select(c => (c.Orbit, c.Level, c.Solved)), drawn.Select(c => (c.Orbit, c.Level, c.Solved)), "a tick differs from the rail's cell");
            string line = WordLines.Log(partial, atlas, byId);
            Check(line.StartsWith(prefix, StringComparison.Ordinal), "the log tab reads " + line);
            string[] ticks = line[prefix.Length..].Split(' ');
            Equal(ticks.Length, 2 * OrbitAtlas.Count, "the log tab's ticks");
            for (int i = 0; i < OrbitAtlas.Count; i++)
            {
                RailCell c = drawn[i];
                Equal(ticks[2 * i], OrbitAtlas.Name(c.Orbit), "tick " + i + "'s orbit");
                Equal(ticks[2 * i + 1], c.Solved ? "solved" : c.Level is double level ? level.ToString("0.###", CultureInfo.InvariantCulture) : "unknown", "tick " + i + "'s level");
            }
            Check(ticks.Count(t => t == "solved") == OrbitAtlas.Count - 2 && ticks.Contains("unknown"), "the two unsolved orbits are not drawn");
        }
        // The ν row is no input: the same residuals with another ν row read the same.
        var otherNu = partial with { Nu = Enumerable.Range(0, NuConstants.Count).Select(i => i % 2).ToArray() };
        Equal(WordLines.Log(otherNu, atlas, true), WordLines.Log(partial, atlas, true), "the log tab reads ν");
        bool refused = false;
        try { WordLines.SavedCells(residuals.Take(OrbitAtlas.Count - 1).ToArray(), atlas, true); }
        catch (ArgumentException) { refused = true; }
        Check(refused, "a saved state with 34 residuals was read");
        // The panel draws the line from the rail's atlas and order (the seed atlas in orbit-id order without a rail).
        string panel = Read("app/Chrome/Ui/WordPanel.cs");
        Check(panel.Contains("log.Text = WordLines.Log(at, railOf?.Atlas, railOf?.ById ?? true);", StringComparison.Ordinal) && !panel.Contains("LogTabMark.Of(l.N", StringComparison.Ordinal),
            "the Word panel's log tab does not follow the rail's rule");
        string host = Read("app/Chrome/Ui/JumbleHost.cs");
        Check(host.Contains("(rail.Demo.Atlas, rail.ByOrbitId)", StringComparison.Ordinal) && host.Contains("rail.OrderChanged += Words.RailChanged;", StringComparison.Ordinal), "the log tab does not follow the rail's order");
    }

    // D02-11: the crossing sentence needs a verified reachability result for the state, passed apart from the numerical
    // condition, and names it; with none it claims nothing.
    private static void D02WordPanelCrossingNeedsReachabilityEvidence()
    {
        string zeros = "[" + string.Join(",", Enumerable.Repeat("0", NuConstants.Count)) + "]";
        string Totals(string digest) => "{\"N\": 0, \"digest\": \"" + digest + "\", \"nu\": {\"result\": \"total\", \"nu\": " + zeros + "}}";
        WordState unrecorded = WordState.Read(Totals(new string('a', 64)));
        Check(unrecorded is { N: 0, OnLattice: true, Reach: null, Residuals: null }, "a state with no reachability record carries one");
        Equal(WordLines.Crossing(unrecorded), "", "a state at N = 0 with ν = 0 and no reachability result claims the crossing");
        Equal(WordLines.Crossing(unrecorded with { Reach = new Reachability(true, "a test record") }), JumbleWords.Crossing + " (reachable: a test record)", "the crossing with a verified result");
        Equal(WordLines.Crossing(unrecorded with { Reach = new Reachability(false, "a test record") }), "", "the crossing with an unreachable result");
        WordState solved = WordState.Read(Read("data/samples/jumble/on-zero/totals.json"));
        Equal(WordLines.Crossing(solved), JumbleWords.Crossing + " (reachable: " + WordState.SolvedEvidence + ")", "the solved state's crossing");
        // ν not zero, or off the lattice: none, whatever the record says.
        var reachable = new Reachability(true, "a test record");
        Equal(WordLines.Crossing(WordState.Read(Read("data/samples/jumble/nu-c0/totals.json")) with { Reach = reachable }), "", "the crossing at a nonzero ν row");
        Equal(WordLines.Crossing(WordState.Read(Read("data/samples/jumble/wj-ia-300/totals.json")) with { Reach = reachable }), "", "the crossing off the lattice");
        Equal(WordLines.Crossing(null), "", "the crossing with no state");
        Check(JumbleWords.CrossingSentence(true, false) == null && JumbleWords.CrossingSentence(false, true) == null, "the sentence stands on one input");
        string panel = Read("app/Chrome/Ui/WordPanel.cs");
        Check(panel.Contains("crossing.Text = WordLines.Crossing(at);", StringComparison.Ordinal) && !panel.Contains("CrossingSentence(crosses, crosses)", StringComparison.Ordinal),
            "the Word panel passes the numerical condition as its reachability");
    }

    // D02-18: while a mode is on, a head with no bound pose rows (a twist or a repair reached a state the samples do not
    // hold) or pose ids not its own has a legend line saying the tint is not drawn there; the line is never blank.
    private static void D02TintLegendNeverBlankWhileOn()
    {
        foreach (TintMode mode in new[] { TintMode.ContactClass, TintMode.Height, TintMode.OffLattice })
            foreach (bool styled in new[] { false, true })
            {
                string line = JumbleTint.Unavailable(mode, styled);
                Check(line.StartsWith(JumbleTint.Title(mode) + " · not drawn at this head: ", StringComparison.Ordinal), mode + ": the unavailable line reads " + line);
                Check(JumbleTint.LegendKept(mode, false, line) && JumbleTint.LegendKept(mode, true, line), mode + ": the legend row goes at a head without pose rows");
            }
        Check(JumbleTint.Unavailable(TintMode.ContactClass, false) != JumbleTint.Unavailable(TintMode.ContactClass, true), "the two reasons read the same");
        Equal(JumbleTint.Unavailable(TintMode.None, false), "", "no mode's line");
        string legend = Read("app/Chrome/Ui/JumbleLegend.cs");
        Check(!legend.Contains("Style == null ? \"\"", StringComparison.Ordinal) && legend.Contains("JumbleTint.Unavailable(mode, Style != null, NoNumbers())", StringComparison.Ordinal),
            "the legend's line is blank at a head with no pose rows");
        // The legend reads what TintBytes draws: both stand on the bound pose ids.
        Check(legend.Contains("TintLegend = PosesFit ?", StringComparison.Ordinal) && legend.Contains("TintLine = PosesFit ?", StringComparison.Ordinal)
            && legend.Contains("if (mode == TintMode.None || Style is not { } style || !PosesFit) return (null, null);", StringComparison.Ordinal), "the legend and the tint bytes read different bindings");
        // SF5 holds: a row with no entries drawn keeps its height.
        Check(legend.Contains("CustomMinimumSize = new Vector2(0, !drawn ? Math.Max(CustomMinimumSize.Y, Size.Y) : 0);", StringComparison.Ordinal), "a row without entries drawn does not keep its height");
    }

    // D02-25: a correction multiplicity is read as a long and bounded; a mark that would take a row past the bound is
    // refused and the set keeps its marks; the check widens before the absolute value, so no accepted mark throws.
    private static void D02CorrectionMultiplicityLimits()
    {
        Equal<(int, int)?>(NuCorrections.ParseMark("35 +1"), (35, 1), "a mark's argument");
        Equal<(int, int)?>(NuCorrections.ParseMark("7"), (7, 1), "a mark without a multiplicity");
        Equal<(int, int)?>(NuCorrections.ParseMark("0 -2147483647"), (0, -int.MaxValue), "the lowest multiplicity");
        foreach (string refused in new[] { "0 -2147483648", "0 2147483648", "0 99999999999", "0 0", "36 1", "-1 1", "0 1 2", "" })
            Equal<(int, int)?>(NuCorrections.ParseMark(refused), null, "the argument '" + refused + "'");
        NuCorrections c = Catalogue();
        Check(c.Mark(0, int.MaxValue) && c.Mark(1, -int.MaxValue), "a mark at the bound was refused");
        Check(c.MarkRefusal(0, 1) is { } words && words.Contains("c00", StringComparison.Ordinal), "a mark past the bound is not refused with its row");
        Check(!c.Mark(0, 1) && !c.Mark(1, -1) && !c.Mark(2, int.MinValue), "a mark past the bound was taken");
        Equal(c.Set[0], int.MaxValue, "a refused mark changed c00");
        Equal(c.Set[1], -int.MaxValue, "a refused mark changed c01");
        Check(!c.Set.ContainsKey(2), "a refused mark entered the set");
        NuCorrectionCheck check = c.Check(new int[NuConstants.Count]);
        Equal(check.Length, (long)int.MaxValue * c.Rows[0].Length + (long)int.MaxValue * c.Rows[1].Length, "the set's length");
        Check(c.Mark(0, -1) && c.Set[0] == int.MaxValue - 1, "a mark back inside the bound was refused");
        string host = Read("app/Chrome/Ui/JumbleHost.cs");
        Check(host.Contains("MarkOf(string? argument) => NuCorrections.ParseMark(argument);", StringComparison.Ordinal)
            && host.Contains("Corrections.Model?.MarkRefusal(markId, markBy) is { } overflow => overflow", StringComparison.Ordinal), "the palette does not refuse a multiplicity past the bound");
    }
}
