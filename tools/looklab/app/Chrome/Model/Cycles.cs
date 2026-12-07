using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;

namespace Magic600.Chrome;

// ADR-D03 B13 (ADR-D03.33; ADR-D01.76; T3-Q7 (A); D03-S-17): Cycles, the shipped tool that draws a cycles read of an
// operation, on sample data.
// - The read is of one operation on one orbit: the cycles of the slots it moves. The piece in a cycle's slot goes to
//   the cycle's next slot, and the piece in its last slot goes to its first.
// - Its states are Before, Operation and After: three panes side by side on one layout of fixed positions. A slot has
//   the same place in the three panes. Before and After give the piece each slot holds. Only Operation draws the
//   operation arrows, from each slot to the slot its piece goes to.
// - The arrows are chrome lines over the schematic (the placeholder `arrow.operation`), and no arrows of the scene:
//   arrows anchored in the scene are a core interface change, which is K2's.
// - The tool reads. It changes no mechanical state, relabels nothing, ranks nothing and proposes no move.
// - Unknown is never zero: an orbit the read does not cover is unknown, and it is never said to hold no cycle. An
//   orbit whose pieces are unknown in the state shows its slots without their pieces.
// - A read that is no set of cycles (a slot in two places, a cycle of one slot, a slot without its piece) is refused
//   with its reason, and nothing is drawn from it.
// Left for K2: the kernel's cycles read, and the rows view.cycle.select and view.cycle.page on its result.

// One operation's cycles on one orbit. Before gives the piece each of the cycles' slots holds, or null where the
// orbit's pieces are unknown in the state. InPlace counts the pieces the operation turns where they are: they change
// no slot, so they are in no cycle.
public sealed record CyclesRead(string Operation, int Orbit, IReadOnlyList<IReadOnlyList<int>> Cycles, IReadOnlyDictionary<int, int>? Before,
    int InPlace = 0, bool Sample = false)
{
    public int Moved => Cycles.Sum(cycle => cycle.Count);

    // Why this is no set of cycles, or null.
    public string? Problem()
    {
        var seen = new HashSet<int>();
        for (int i = 0; i < Cycles.Count; i++)
        {
            if (Cycles[i].Count < 2) return "cycle " + CyclesTool.N(i + 1) + " has " + LogCompare.Count(Cycles[i].Count, "slot") + ": a cycle has two or more";
            foreach (int slot in Cycles[i])
            {
                if (!seen.Add(slot)) return "slot " + CyclesTool.N(slot) + " is in the read twice";
                if (Before != null && !Before.ContainsKey(slot)) return "slot " + CyclesTool.N(slot) + " has no piece in the read";
            }
        }
        return InPlace < 0 ? "the read counts fewer than no pieces in place" : null;
    }

    // The piece each slot holds after the operation, or null where the pieces are unknown.
    public IReadOnlyDictionary<int, int>? After
    {
        get
        {
            if (Before == null) return null;
            var after = new Dictionary<int, int>();
            foreach (IReadOnlyList<int> cycle in Cycles)
                for (int i = 0; i < cycle.Count; i++) after[cycle[(i + 1) % cycle.Count]] = Before[cycle[i]];
            return after;
        }
    }

    public string Title => Operation + " on " + OrbitAtlas.Name(Orbit);

    // How many pieces move, in how many cycles of which lengths. No cycle is said as no cycle, never as nothing.
    public string Summary
    {
        get
        {
            string turned = InPlace > 0 ? LogCompare.Count(InPlace, "piece") + " turned in place" : "";
            if (Cycles.Count == 0) return "No piece of " + OrbitAtlas.Name(Orbit) + " goes to another slot" + (turned.Length > 0 ? "; " + turned : "");
            string lengths = string.Join(", ", Cycles.GroupBy(cycle => cycle.Count).OrderBy(group => group.Key)
                .Select(group => CyclesTool.N(group.Count()) + " of length " + CyclesTool.N(group.Key)));
            return LogCompare.Count(Moved, "piece") + " in " + LogCompare.Count(Cycles.Count, "cycle") + ": " + lengths + (turned.Length > 0 ? "; " + turned : "");
        }
    }

    // One cycle in cycle notation, by its slots.
    public string CycleLine(int cycle) =>
        "Cycle " + CyclesTool.N(cycle + 1) + ": (" + string.Join(" ", Cycles[cycle].Select(CyclesTool.N)) + ")";
}

// A slot's place in the layout: the same in the three panes. X and Y are shares of a pane, y down.
public sealed record CyclePlace(int Slot, int Cycle, double X, double Y);

public enum CyclesPane { Before, Operation, After }

// What the panel shows: the operation, the orbits the read covers with how many pieces of each it moves, the orbit
// shown, its read (null where there is none, with the reason), and the tool's declaration.
public sealed record CyclesShown(string? Operation, IReadOnlyList<(int Orbit, int Moved)> Orbits, int? Orbit, CyclesRead? Read, string? Why, ToolDeclaration Tool)
{
    // Why nothing is drawn, or null: the tool's own refusal first, then a read that is no set of cycles, then no read.
    public string? Refusal => Tool.Refusal() ?? Read?.Problem() ?? (Read == null ? Why ?? CyclesTool.NoRead : null);
    public CyclesRead? Drawn => Refusal == null ? Read : null;

    public string Title => Operation == null ? CyclesTool.Name : Orbit is { } orbit ? Operation + " on " + OrbitAtlas.Name(orbit) : Operation;

    // The panel's words under its title and above its declaration, in reading order.
    public IReadOnlyList<string> Lines
    {
        get
        {
            if (Refusal is { } why) return new[] { CyclesTool.Refused + why };
            CyclesRead read = Read!;
            var lines = new List<string> { read.Summary + (read.Sample ? SampleCycles.Mark : "") };
            int shown = Math.Min(read.Cycles.Count, CyclesTool.Shown);
            for (int i = 0; i < shown; i++) lines.Add(read.CycleLine(i));
            if (read.Cycles.Count > shown) lines.Add(LogCompare.Count(read.Cycles.Count - shown, "more cycle is", "more cycles are") + " not shown");
            if (read.Before == null && read.Cycles.Count > 0) lines.Add(CyclesTool.PiecesUnknown(read.Orbit));
            if (read.Cycles.Count > 0) lines.Add(CyclesTool.Legend);
            return lines;
        }
    }
}

// The widget a host arranges for the tool's panel (ADR-D01.30): the host draws it as the three panes.
public sealed record CyclesWidget(string Id, string Label, CyclesShown Shown) : PanelWidget(Id, Label);

public static class CyclesTool
{
    public const string PanelId = "tools.cycles", Name = "Cycles", Program = "built-in";
    // The orbit choice's widget word: the orbit's id.
    public const string OrbitWidget = "orbit";
    // How many cycles one layout holds.
    public const int Shown = 12;
    public const string UnknownPiece = "?";
    public const string NoRead = "there is no cycles read";
    public const string NoOperation = "it needs an operation: select a macro in the Library";
    public const string Refused = "Not drawn: ";
    public const string Legend = "A slot has the same place in the three panes. Before and After give the piece it holds; Operation draws where its piece goes.";
    public static string PiecesUnknown(int orbit) => "The pieces of " + OrbitAtlas.Name(orbit) + " are unknown in this state: the panes show the slots without them.";
    public static string NotCovered(int orbit) => "the read does not cover " + OrbitAtlas.Name(orbit) + ": unknown";
    public static readonly IReadOnlyList<(CyclesPane Pane, string Word)> Panes = Array.AsReadOnly(new[]
    {
        (CyclesPane.Before, "Before"), (CyclesPane.Operation, "Operation"), (CyclesPane.After, "After"),
    });

    public static string N(int value) => value.ToString(CultureInfo.InvariantCulture);

    // What an orbit's button says of it.
    public static string OrbitTip(int orbit, int moved) =>
        OrbitAtlas.Name(orbit) + ": " + (moved == 0 ? "the operation moves no piece of it" : "the operation moves " + LogCompare.Count(moved, "piece") + " of it");

    public static readonly PrincipleRecord SamplePrinciple = new(
        Specification: "The cycles of the slots one operation moves in one orbit, with the piece each slot holds before and after it; the sample rule lays the moved pieces as cycles (demo data).",
        Justification: PrincipleRecord.None + "the cycles here are demo data; the shipped tool draws the kernel's cycles read of the operation's own witness.",
        Instance: PrincipleRecord.None + "this build has no engine; the real-geometry instance comes with the tool's module (LB6.1).",
        Decomposition: "one read of the operation's permutation on the orbit, and one layout of fixed positions that the three panes share.",
        Reason: "a permutation of an orbit's slots is the product of its disjoint cycles, so the cycles with the pieces before give the pieces after.",
        NotMeant: "it shows what one operation does to one orbit; it does not say whether to run the operation, and an orbit it does not cover is unknown, never unmoved.",
        Sample: true);

    public static readonly ToolDeclaration Declared = new(Name, BoundaryClass.Analysis, SamplePrinciple);

    // The layout of fixed positions: the shown cycles on a grid in the read's order, each cycle's slots round its
    // centre from the top, clockwise. It reads the cycles only, so the three panes share it.
    public static IReadOnlyList<CyclePlace> Places(CyclesRead read)
    {
        int shown = Math.Min(read.Cycles.Count, Shown);
        var places = new List<CyclePlace>();
        if (shown == 0) return places;
        int columns = (int)Math.Ceiling(Math.Sqrt(shown)), rows = (shown + columns - 1) / columns;
        double wide = 1.0 / columns, high = 1.0 / rows, radius = Math.Min(wide, high) * .3;
        for (int c = 0; c < shown; c++)
        {
            double x = (c % columns + .5) * wide, y = (c / columns + .5) * high;
            IReadOnlyList<int> cycle = read.Cycles[c];
            for (int i = 0; i < cycle.Count; i++)
            {
                double angle = i * Math.Tau / cycle.Count - Math.PI / 2;
                places.Add(new CyclePlace(cycle[i], c, x + radius * Math.Cos(angle), y + radius * Math.Sin(angle)));
            }
        }
        return places;
    }

    // What a pane says at a slot's place: the piece the slot holds before or after, "?" where the pieces are unknown,
    // and nothing in Operation.
    public static string? Text(CyclesRead read, CyclesPane pane, int slot) =>
        pane == CyclesPane.Operation ? null : (pane == CyclesPane.Before ? read.Before : read.After) is { } pieces ? N(pieces[slot]) : UnknownPiece;

    // The operation arrows of a pane, among the shown cycles: from each slot to the slot its piece goes to. Only
    // Operation has any.
    public static IReadOnlyList<(int From, int To)> Arrows(CyclesRead read, CyclesPane pane)
    {
        var arrows = new List<(int, int)>();
        if (pane != CyclesPane.Operation) return arrows;
        foreach (IReadOnlyList<int> cycle in read.Cycles.Take(Shown))
            for (int i = 0; i < cycle.Count; i++) arrows.Add((cycle[i], cycle[(i + 1) % cycle.Count]));
        return arrows;
    }

    // What the panel shows for an operation's word in a state, on the sample rule. `chosen` is the orbit the solver
    // picked in the panel; without one the working orbit shows where the read covers it, and otherwise the first
    // covered orbit, in orbit-id order, that the operation moves.
    public static CyclesShown Of(string? operation, IReadOnlyList<string>? word, SolvingState? state, int? chosen, ToolDeclaration? tool = null)
    {
        tool ??= Declared;
        var none = Array.Empty<(int, int)>();
        if (operation == null || word == null) return new CyclesShown(null, none, null, null, NoOperation, tool);
        if (SampleCycles.Orbits(word) is not { } orbits) return new CyclesShown(operation, none, null, null, SampleCheck.NotTwists, tool);
        bool Covers(int? orbit) => orbit is { } id && orbits.Any(o => o.Orbit == id);
        int shown = Covers(chosen) ? chosen!.Value : Covers(state?.Orbit) ? state!.Orbit
            : orbits.Where(o => o.Moved > 0).Select(o => (int?)o.Orbit).FirstOrDefault() ?? orbits[0].Orbit;
        return new CyclesShown(operation, orbits, shown, SampleCycles.Read(operation, word, shown, state), NotCovered(shown), tool);
    }

    // What the panel shows for the Library's selection: a macro as it is, a Template bound to the strip's roles (or
    // why it does not bind), and the first macro of the Library while nothing is selected. Any other record is no
    // operation. The Library's selection is read and never changed.
    public static CyclesShown For(LibraryModel library, SolvingState state, int? chosen)
    {
        if (library.Current is not { } selected)
        {
            LibraryRecord? first = library.Records.FirstOrDefault(record => record.IsMacro);
            return Of(first?.Name, first?.Word, state, chosen);
        }
        if (!selected.IsMacro && !selected.IsTemplate) return Of(null, null, state, chosen);
        (LibraryRecord? macro, string? why) = library.Macro(selected.Name, state);
        return macro != null ? Of(macro.Name, macro.Word, state, chosen)
            : new CyclesShown(selected.Name, Array.Empty<(int, int)>(), null, null, why, Declared);
    }
}

// The sample cycles read for a build without an engine. Demo data, marked as such wherever it shows: the rule below
// is not the 600-cell's mechanics. It covers the rail orbits the sample check measures (SampleCheck.RailOrbits) and
// moves as many pieces of each as the sample check says, so the cycles agree with the word's effect signature.
// Every other orbit is unknown.
public static class SampleCycles
{
    public const string Mark = SampleCheck.Mark;

    // The orbits the sample rule covers, in orbit-id order, each with how many of its pieces the word moves; null
    // when a move is not a typed twist.
    public static IReadOnlyList<(int Orbit, int Moved)>? Orbits(IReadOnlyList<string> word) =>
        SampleCheck.Effects(word) is { } effects
            ? effects.Select((effect, i) => (Orbit: SampleCheck.RailOrbits[i], effect.Moved)).OrderBy(o => o.Orbit).ToArray()
            : null;

    // The read of a word on an orbit, or null where the rule does not cover the orbit or cannot evaluate the word.
    // The rule: each twist of the reduced word names its share of the moved slots, from a slot its cell and axis
    // give; the slots are laid as cycles of three in that order, a remainder of two is a cycle of two, and a
    // remainder of one is a piece turned in place. The pieces before are the state's, where it knows them.
    public static CyclesRead? Read(string operation, IReadOnlyList<string> word, int orbit, SolvingState? state)
    {
        int sample = SampleCheck.RailOrbits.ToList().IndexOf(orbit);
        if (sample < 0 || SampleCheck.Reduce(word) is not { } twists || SampleCheck.Effects(word) is not { } effects) return null;
        int total = SampleCheck.Totals[sample], moved = effects[sample].Moved;
        var slots = new List<int>(); var used = new HashSet<int>();
        for (int i = 0; i < twists.Count && slots.Count < moved; i++)
        {
            SampleCheck.Twist twist = twists[i];
            int share = Math.Min(moved - slots.Count, Math.Abs(twist.Turns) * SampleCheck.Weight(twist, sample));
            int slot = (17 * twist.Cell + 101 * twist.Axis + 7 * i) % total, stride = 1 + twist.Cell % 5;
            for (int k = 0; k < share; k++)
            {
                while (!used.Add(slot)) slot = (slot + 1) % total;
                slots.Add(slot); slot = (slot + stride) % total;
            }
        }
        var cycles = new List<IReadOnlyList<int>>();
        int whole = slots.Count - slots.Count % 3, rest = slots.Count % 3;
        for (int start = 0; start < whole; start += 3) cycles.Add(slots.GetRange(start, 3).ToArray());
        if (rest == 2) cycles.Add(slots.GetRange(whole, 2).ToArray());
        Dictionary<int, int>? before = null;
        if (state != null && state.Residuals.TryGetValue(orbit, out OrbitResidual? residual) && residual.Known)
        {
            IReadOnlyDictionary<int, int> displaced = state.Displaced(orbit);
            before = cycles.SelectMany(cycle => cycle).ToDictionary(slot => slot, slot => displaced.TryGetValue(slot, out int piece) ? piece : slot);
        }
        return new CyclesRead(operation, orbit, cycles, before, rest == 1 ? 1 : 0, true);
    }
}
