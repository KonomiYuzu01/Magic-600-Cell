using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.RegularExpressions;

namespace Magic600.Chrome;

// The round of the ADR changes, P9 (ADR-D02.5, .44): the page of examples. Six pictures live: the solver drags a number and the
// picture follows. Two read the open solve, the counts of its orbits and N at each step; the other four read the program's own
// tables of caps, cells and turns, by the program's numbers. A picture always says which number and which state it is of. Nothing is
// asked while the page is not shown, and nothing here is sent to the solve. "Own view" gives the solver the text of the example
// (data/design/examples) with the numbers of the picture written into it.

/// <summary>The state of the open solve that a number was read at: its digest, how many turns it is, and its step.</summary>
public sealed record ExamplePlace(string State, long Turns, long Step, bool Jumble);

/// <summary>N at each step, as the one model of it has the line (JumbleTrend), and the digest of the state whose line it is. A number
/// that is not worked out is null. The window gives the same object until the line is another one.</summary>
public sealed record ExampleTrend(string State, IReadOnlyList<(long Step, long? N)> Rows, bool Earlier = false, string? Why = null);

/// <summary>What the examples read. Each is null while the window does not have it: Places are the model's tables (StripPlaces), and
/// Now is the state on the screen.</summary>
public sealed record ExampleSources(ISolveReader Solve, CapLayout Layout, MeetingCaps Meeting, Func<StripPlaces?> Places, Func<ExampleTrend?> Trend, Func<ExamplePlace?> Now);

/// <summary>A number that is dragged: its name, both ends, and how the program writes it.</summary>
public sealed record ExampleNumber(string Name, int From, int To, Func<int, string> Words);

public enum ExampleForm { Bars, Line, Caps, Table }
/// <summary>One mark: the orbit, the step, the cap or the turn that it stands for, its value, and whether it is what the number names.</summary>
public sealed record ExampleMark(long Of, long? Value, bool Chosen, string Words);
/// <summary>A picture with the numbers it was made of. At is the state that a picture of the solve was read at.</summary>
public sealed record ExamplePicture(ExampleForm Form, IReadOnlyList<int> Numbers, IReadOnlyList<ExampleMark> Marks, string Words, ExamplePlace? At = null);

/// <summary>How many shared faces are crossed at least from one cell to another (notation: "C20 is 1 step from C3").</summary>
public sealed class CellSteps
{
    public const int Most = 15;
    private readonly int[][] near;
    private CellSteps(int[][] near) => this.near = near;

    // A place with two slots lies in a face, and its two cells share that face.
    public static CellSteps Of(StripPlaces places)
    {
        int[] first = new int[CorePlaces.Pieces], second = new int[CorePlaces.Pieces], count = new int[CorePlaces.Pieces];
        for (int slot = 0; slot < CorePlaces.Slots; slot++)
        {
            int place = places.Position(slot)!.Value, cell = slot / CorePlaces.StickersPerCell;
            if (count[place]++ == 0) first[place] = cell; else second[place] = cell;
        }
        var near = Enumerable.Range(0, CorePlaces.Cells).Select(_ => new SortedSet<int>()).ToArray();
        for (int place = 0; place < count.Length; place++) if (count[place] == 2 && first[place] != second[place]) { near[first[place]].Add(second[place]); near[second[place]].Add(first[place]); }
        if (near.Any(cells => cells.Count != 4)) throw new FormatException("a cell has not four neighbours");
        return new(near.Select(cells => cells.ToArray()).ToArray());
    }

    public int[] From(int cell)
    {
        int[] steps = Enumerable.Repeat(-1, near.Length).ToArray(); var reached = new Queue<int>(); steps[cell] = 0; reached.Enqueue(cell);
        while (reached.TryDequeue(out int at)) foreach (int next in near[at]) if (steps[next] < 0) { steps[next] = steps[at] + 1; reached.Enqueue(next); }
        return steps;
    }
}

/// <summary>One example: its numbers, its picture and what is to be said of it.</summary>
public sealed class ExampleTile
{
    internal ExampleTile(string id, string title, params ExampleNumber[] numbers) { Id = id; Title = title; Numbers = numbers; At = numbers.Select(number => number.From).ToArray(); }
    public string Id { get; }
    public string Title { get; }
    public IReadOnlyList<ExampleNumber> Numbers { get; internal set; }
    /// <summary>What the numbers stand at, which the picture may not have followed yet.</summary>
    public IReadOnlyList<int> At { get; internal set; }
    public ExamplePicture? Picture { get; internal set; }
    // Why there is no picture of these numbers; and whether the picture is of a state before the present one.
    internal string? Why;
    internal bool Earlier, Due = true;
    internal double Moved = double.NegativeInfinity;
    // N's line: the step that the solver chose, or null while the number goes with the last one.
    internal long? Step;

    public string Words(int which) => Numbers[which].To < Numbers[which].From ? Examples.NotYet : Numbers[which].Words(At[which]);
    /// <summary>Whether the picture is of the numbers and of the state that stand now.</summary>
    public bool Stands => Picture != null && !Earlier && Why == null && Picture.Numbers.SequenceEqual(At);
    /// <summary>What stands beside the picture where it is not of now: no number stands over the picture of another one without a word.</summary>
    public string? Note
    {
        get
        {
            var notes = new List<string>();
            if (Why != null) notes.Add(Why); else if (Picture == null) notes.Add(Examples.NotYet);
            if (Picture != null && Earlier) notes.Add(SolveRail.EarlierState);
            if (Picture != null && !Picture.Numbers.SequenceEqual(At)) notes.Add("the picture is of " + string.Join(", ", Numbers.Select((number, i) => number.Words(Picture.Numbers[i]))));
            return notes.Count == 0 ? null : string.Join(" · ", notes);
        }
    }
}

public sealed class Examples
{
    public const string Orbits = "orbits", Trend = "trend", Meeting = "meeting", Shells = "shells", Ring = "ring", Turns = "turns";
    public static readonly IReadOnlyList<string> Ids = Array.AsReadOnly(new[] { Orbits, Trend, Meeting, Shells, Ring, Turns });
    public const string NotYet = "not known yet", NoSolve = SessionRows.NoSession, NoStep = "the step of this state is not known", OtherStep = "go to that step first: only the number of the state on the screen has its state with it",
        NoSteps = "no step has an N: Jumble was not on";
    /// <summary>How long after the last movement of a number the picture follows, in seconds.</summary>
    public const double Settle = .15;
    /// <summary>The rows that a drawing of the solver's own may have (renderer/bridge/host/src/panels/record.rs).</summary>
    public const int MostRows = 4096;
    private const int TurnCount = 60;

    private readonly ExampleSources sources;
    private readonly IReadOnlyDictionary<string, string> texts;
    private readonly Dictionary<string, ExampleTile> tiles;
    private readonly SolveOne<SolveCounts> counts = new(SolveRailRequests.Counts);
    private ExamplePlace? countsAt;
    private SolveMoment? present;
    private (StripPlaces Of, CellSteps Steps)? cells;
    private ExampleTrend? line;
    private bool shown;
    private double now;

    /// <summary><paramref name="texts"/> are the six files data/design/examples/&lt;id&gt;.6cs by their id.</summary>
    public Examples(ExampleSources sources, IReadOnlyDictionary<string, string> texts)
    {
        this.sources = sources; this.texts = texts;
        if (Ids.Any(id => !texts.ContainsKey(id))) throw new ArgumentException("the text of an example is missing");
        static string Whole(int number) => number.ToString(CultureInfo.InvariantCulture);
        ExampleNumber Cell(string name) => new(name, 0, CapLayout.Caps - 1, CapNaming.Cell);
        tiles = new[]
        {
            new ExampleTile(Orbits, "Pieces left by orbit", new ExampleNumber("Orbit", 0, OrbitAtlas.Count - 1, OrbitAtlas.Name)),
            new ExampleTile(Trend, "N at each step", StepNumber([])),
            new ExampleTile(Meeting, "Caps that meet a cap", Cell("Cap")),
            new ExampleTile(Shells, "Shells round a cell", Cell("Cell"), new ExampleNumber("Steps", 0, CellSteps.Most, steps => steps == 1 ? "1 step" : steps + " steps")),
            new ExampleTile(Ring, "A ring of cells", new ExampleNumber("Ring", 0, CapLayout.Rows - 1, ring => "ring " + Whole(ring + 1))),
            new ExampleTile(Turns, "The turns of a cap", new ExampleNumber("Turn", 0, TurnCount - 1, turn => Turn(turn).Words)),
        }.ToDictionary(tile => tile.Id);
    }

    public event Action? Changed;
    public IReadOnlyList<ExampleTile> Tiles => Ids.Select(id => tiles[id]).ToArray();
    public ExampleTile Tile(string id) => tiles[id];

    // --- the solve ----------------------------------------------------------------------------------------------------

    /// <summary>The state of the open solve, or null: another one makes what was read before an earlier state's.</summary>
    public void Take(SolveMoment? moment)
    {
        if (present == moment) return;
        bool same = present?.Opening == moment?.Opening && moment != null;
        present = moment; counts.Due();
        // Another solve, or none, leaves nothing of the one before.
        if (!same) { counts.Forget(); countsAt = null; line = null; Follow(null); tiles[Trend].Step = null; }
        foreach (string id in new[] { Orbits, Trend })
        {
            ExampleTile tile = tiles[id]; tile.Due = true; tile.Earlier = true;
            if (!same) (tile.Picture, tile.Why) = (null, moment == null ? NoSolve : null);
        }
        Raise();
    }

    public void Shown(bool now) => shown = now;

    /// <summary>One step of the window: reads what is due, and makes the pictures whose number has come to rest.</summary>
    public void Step(double seconds)
    {
        now = seconds;
        if (!shown) return;
        bool news = false;
        if (present is { } moment && counts.Wants)
        {
            counts.Step(sources.Solve, moment);
            countsAt = Place();
            tiles[Orbits].Due = true;
        }
        if (present != null && sources.Trend() is var trend && !ReferenceEquals(trend, line)) { line = trend; Follow(trend); tiles[Trend].Due = true; }
        // The model's tables may come later than the page.
        if (tiles[Shells] is { Why: not null } waits && sources.Places() != null) waits.Due = true;
        foreach (ExampleTile tile in tiles.Values.Where(tile => tile.Due && seconds >= tile.Moved + Settle)) { Make(tile); news = true; }
        if (news) Raise();
    }

    // The place of the state on the screen, only where the window means the state that is read.
    private ExamplePlace? Place() => sources.Now() is { } place && place.State == present?.Digest ? place : null;

    private static ExampleNumber StepNumber(IReadOnlyList<(long Step, long? N)> rows) => new("Step", 0, rows.Count - 1, at => at < rows.Count ? "step " + rows[at].Step.ToString("N0", CultureInfo.InvariantCulture) : NotYet);

    // The number stays on the step that the solver chose, and goes with the last one otherwise.
    private void Follow(ExampleTrend? trend)
    {
        ExampleTile tile = tiles[Trend]; var rows = trend?.Rows ?? [];
        int at = tile.Step is { } step ? Array.FindIndex(rows.ToArray(), row => row.Step == step) : -1;
        if (at < 0) (at, tile.Step) = (Math.Max(0, rows.Count - 1), null);
        (tile.Numbers, tile.At) = ([StepNumber(rows)], [at]);
    }

    // --- the numbers --------------------------------------------------------------------------------------------------

    /// <summary>A drag: the number stops at its ends.</summary>
    public void Drag(string id, int which, int to)
    {
        ExampleTile tile = tiles[id]; ExampleNumber number = tile.Numbers[which];
        if (number.To < number.From) return;
        to = Math.Clamp(to, number.From, number.To);
        if (tile.At[which] == to) return;
        tile.At = tile.At.Select((at, i) => i == which ? to : at).ToArray();
        if (id == Trend) tile.Step = to == number.To ? null : line?.Rows[to].Step;
        (tile.Moved, tile.Due) = (now, true);
        Raise();
    }

    /// <summary>An arrow, or ten of them with Shift.</summary>
    public void Arrow(string id, int which, int way, bool ten) => Drag(id, which, tiles[id].At[which] + Math.Sign(way) * (ten ? 10 : 1));

    /// <summary>A typed number, as the program writes it: C92, O33, 12. Null, or why it is none; nothing is changed into another one.</summary>
    public string? Type(string id, int which, string? typed)
    {
        ExampleTile tile = tiles[id]; ExampleNumber number = tile.Numbers[which];
        if (number.To < number.From) return NotYet;
        string words = (typed ?? "").Trim(); int? found = null;
        if (number.Name is "Cap" or "Cell") found = CapNaming.Typed(words);
        else if (int.TryParse(number.Name == "Orbit" ? words.TrimStart('O', 'o') : words, NumberStyles.AllowThousands, CultureInfo.InvariantCulture, out int plain))
            found = number.Name switch { "Ring" => plain - 1, "Step" => Array.FindIndex(line!.Rows.ToArray(), row => row.Step == plain) is >= 0 and var at ? at : null, _ => plain };
        if (found is not { } to || to < number.From || to > number.To) return $"{number.Name}: {number.Words(number.From)} to {number.Words(number.To)}";
        Drag(id, which, to);
        return null;
    }

    // --- the pictures -------------------------------------------------------------------------------------------------

    private void Make(ExampleTile tile)
    {
        tile.Due = false;
        (ExamplePicture? picture, string? why, bool earlier) = tile.Id switch
        {
            Orbits => OfOrbits(tile.At[0]), Trend => OfTrend(tile.At[0]), Meeting => (OfMeeting(tile.At[0]), null, false), Shells => OfShells(tile.At[0], tile.At[1]), Ring => (OfRing(tile.At[0]), null, false),
            _ => (OfTurns(tile.At[0]), null, false),
        };
        // Without a picture of these numbers the one before stays, and the tile says of which numbers it is.
        tile.Why = why;
        if (picture != null) (tile.Picture, tile.Earlier) = (picture, earlier);
    }

    private static string N(long number) => number.ToString("N0", CultureInfo.InvariantCulture);

    private (ExamplePicture?, string?, bool) OfOrbits(int orbit)
    {
        if (present == null) return (null, NoSolve, false);
        if (counts.Shown is not { } read) return (null, counts.Untold is { } untold ? "not read: " + untold.Why : NotYet, false);
        if (read.Orbits is not { } orbits) return (null, SolveRail.NotKnown, false);
        string Left(int of) => $"{OrbitAtlas.Name(of)}: {N(orbits[of].Pieces - orbits[of].Home)} of {N(orbits[of].Pieces)} left";
        return (new(ExampleForm.Bars, [orbit], orbits.Select((one, of) => new ExampleMark(of, one.Pieces - one.Home, of == orbit, Left(of))).ToArray(), Left(orbit), countsAt), null, counts.Wants);
    }

    private (ExamplePicture?, string?, bool) OfTrend(int at)
    {
        if (present == null) return (null, NoSolve, false);
        if (line is not { } trend) return (null, NotYet, false);
        if (trend.Why != null) return (null, trend.Why, false);
        if (trend.Rows.Count == 0) return (null, NoSteps, false);
        string Said((long Step, long? N) row) => row.N is { } n ? $"N is {N(n)} at step {N(row.Step)}" : $"N at step {N(row.Step)} is {NotYet}";
        return (new(ExampleForm.Line, [at], trend.Rows.Select((row, i) => new ExampleMark(row.Step, row.N, i == at, Said(row))).ToArray(), Said(trend.Rows[at]), Place()), null, trend.Earlier || trend.State != present.Digest);
    }

    private ExamplePicture OfMeeting(int cap)
    {
        IReadOnlyList<int> meets = sources.Meeting.Of(cap);
        return new(ExampleForm.Caps, [cap], meets.Select(other => new ExampleMark(other, 1, false, CapNaming.Cell(other))).Append(new(cap, 0, true, CapNaming.Cell(cap))).ToArray(), $"{meets.Count} caps meet {CapNaming.Cell(cap)}");
    }

    private (ExamplePicture?, string?, bool) OfShells(int cell, int steps)
    {
        if (sources.Places() is not { } places) return (null, NotYet, false);
        if (cells?.Of != places) cells = (places, CellSteps.Of(places));
        int[] from = cells!.Value.Steps.From(cell); int there = from.Count(step => step == steps);
        string Said(int of) => $"{CapNaming.Cell(of)}: {tiles[Shells].Numbers[1].Words(from[of])}";
        return (new(ExampleForm.Caps, [cell, steps], from.Select((step, of) => new ExampleMark(of, step, step == steps, Said(of))).ToArray(),
            $"{there} {(there == 1 ? "cell is" : "cells are")} {tiles[Shells].Numbers[1].Words(steps)} from {CapNaming.Cell(cell)}"), null, false);
    }

    private ExamplePicture OfRing(int ring)
    {
        int[] of = Enumerable.Range(0, CapLayout.Columns).Select(column => sources.Layout.At(ring, column)).ToArray();
        return new(ExampleForm.Caps, [ring], of.Select((cell, place) => new ExampleMark(cell, place + 1, true, $"{CapNaming.Cell(cell)}: place {place + 1}")).ToArray(),
            $"{of.Length} cells in ring {ring + 1}, each beside the one before");
    }

    private static ExamplePicture OfTurns(int turn) => new(ExampleForm.Table, [turn], Enumerable.Range(0, TurnCount).Select(item => new ExampleMark(item, Turn(item).Angle, item == turn, Turn(item).Words)).ToArray(),
        turn == 0 ? "no turn: every corner stays" : $"{Turn(turn).Words}: {(Turn(turn).Lattice ? "the pieces stay on the lattice" : "with Jumble on alone, off the lattice")}");

    /// <summary>A turn of the pinned menu as the window writes it, without a cap: its cycles and its angle. One that leaves the corner 0
    /// where it is keeps the lattice (notation.md 3.3).</summary>
    internal static (string Words, int Angle, bool Lattice) Turn(int item)
    {
        if (item == 0) return ("no turn", 0, true);
        string words = PinnedMenu.Turn(0, item)[CapNaming.Cell(0).Length..];
        // The window writes no angle for a turn of the lattice: two exchanges are a half turn, and a cycle of three a third.
        if (words.IndexOf(' ') is >= 0 and var cut) return (words, int.Parse(words[(cut + 1)..^1], CultureInfo.InvariantCulture), false);
        int angle = words.Count(c => c == '(') == 2 ? 180 : 120;
        return ($"{words} {angle}°", angle, true);
    }

    // --- what is made of one ------------------------------------------------------------------------------------------

    // Why nothing is made of this picture: a number that is not read, not of now or not of the picture goes nowhere.
    private string? Refusal(ExampleTile tile) => tile.Picture == null ? tile.Why ?? NotYet : tile.Stands ? tile.Id is Orbits or Trend && tile.Picture.At == null ? NoStep : null : tile.Note;

    /// <summary>The words and the origin of a claim about the number of this example, or why there are none. A number of the solve goes
    /// with its state; one of the geometry has no origin.</summary>
    public (string? Sentence, ClaimOrigin? Origin, string? Why) Claim(string id, long taken, string? picture)
    {
        ExampleTile tile = tiles[id];
        if (Refusal(tile) is { } why) return (null, null, why);
        ExamplePicture made = tile.Picture!; ExampleMark chosen = made.Marks.First(mark => mark.Chosen);
        if (made.At is not { } at) return (made.Words, null, null);
        if (chosen.Value is null) return (null, null, chosen.Words);
        if (id == Trend && chosen.Of != at.Step) return (null, null, OtherStep);
        return (id == Trend ? made.Words : $"{made.Words} at step {N(at.Step)}", new ClaimOrigin.Solve(made.Words, at.State, at.Turns, at.Step, at.Jumble, picture, taken), null);
    }

    /// <summary>The example as a script of the solver's own, with the numbers of its picture written in, or why there is none.</summary>
    public (string? Text, string? Why) OwnView(string id)
    {
        ExampleTile tile = tiles[id];
        if (Refusal(tile) is { } why) return (null, why);
        ExamplePicture made = tile.Picture!; string text = texts[id];
        static string Numbers(IEnumerable<long> numbers) => "list<Nat>(" + string.Join(", ", numbers) + ")";
        switch (id)
        {
            case Orbits:
                return (Put(Put(Put(text, "orbit", made.Numbers[0].ToString(CultureInfo.InvariantCulture)), "left", Numbers(made.Marks.Select(mark => mark.Value!.Value))),
                    "words", "list<Text>(" + string.Join(", ", made.Marks.Select(mark => $"\"{mark.Words}, step {made.At!.Step}\"")) + ")"), null);
            case Trend:
                if (made.Marks.Any(mark => mark.Value == null)) return (null, "an N is " + NotYet);
                var (from, count) = Part(made); ExampleMark[] rows = made.Marks.Skip(from).Take(count).ToArray();
                if (LeftOut(id) is { } cut) text = text.Replace("\nexport view ", "\n# Only " + cut + ".\nexport view ", StringComparison.Ordinal);
                return (Put(Put(Put(text, "step", made.Marks[made.Numbers[0]].Of.ToString(CultureInfo.InvariantCulture)), "steps", Numbers(rows.Select(mark => mark.Of))), "all_n", Numbers(rows.Select(mark => mark.Value!.Value))), null);
            case Meeting:
                return (Put(Put(text, "cap", made.Numbers[0].ToString(CultureInfo.InvariantCulture)), "meets", Numbers(made.Marks.Where(mark => !mark.Chosen).Select(mark => mark.Of))), null);
            case Shells:
                return (Put(Put(Put(text, "cell", made.Numbers[0].ToString(CultureInfo.InvariantCulture)), "steps", made.Numbers[1].ToString(CultureInfo.InvariantCulture)), "from_cell", Numbers(made.Marks.Select(mark => mark.Value!.Value))), null);
            case Ring:
                return (Put(Put(text, "ring", (made.Numbers[0] + 1).ToString(CultureInfo.InvariantCulture)), "cells", Numbers(made.Marks.Select(mark => mark.Of))), null);
            default:
                return (Put(text, "turn", made.Numbers[0].ToString(CultureInfo.InvariantCulture)), null);
        }
    }

    /// <summary>What a drawing of the solver's own has not of this picture, in words, or null where it has all of it.</summary>
    public string? LeftOut(string id) => id == Trend && tiles[id].Picture is { Marks: { Count: > MostRows } marks } made && Part(made) is var (from, count)
        ? $"steps {N(marks[from].Of)} to {N(marks[from + count - 1].Of)}: a drawing takes {N(count)} of the {N(marks.Count)}" : null;
    // The rows that a drawing takes, with the chosen step among them.
    private static (int From, int Count) Part(ExamplePicture made) => (Math.Clamp(made.Numbers[0] - MostRows / 2, 0, Math.Max(0, made.Marks.Count - MostRows)), Math.Min(MostRows, made.Marks.Count));

    // Writes one `let` of the example's text, which has exactly one line for it.
    private static string Put(string text, string name, string value)
    {
        var line = new Regex(@"^    let " + name + " = .*;$", RegexOptions.CultureInvariant | RegexOptions.Multiline);
        if (line.Count(text) != 1) throw J.Error(name, "the example has not one line for this number");
        return line.Replace(text, _ => $"    let {name} = {value};");
    }

    private void Raise() => Safe.Raise(Changed);
}
