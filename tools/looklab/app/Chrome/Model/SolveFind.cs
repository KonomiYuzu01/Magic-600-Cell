using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// K2 gap package 12: what a name names and where that is, as the host says it (renderer/bridge/host/src/find.rs, which has the
// meaning of each part). Holds is the piece that stands at a position, or null while none is known.
public sealed record Found(string Kind, int Id, string Name, IReadOnlyList<int> Home, IReadOnlyList<int>? Slots, int? Cell, int? Holds)
{
    public const string Row = "object.locate", NextRow = "orbit.unfinished.next", Form = "a piece O##.C##.abc or a place @O##.C##.abc";

    // Null in the answer while the host still makes its names.
    public static SolveRequest<Tuple<Found?>> Asked(string name) => new($"{{\"read\":\"object.find\",\"text\":{JsonSerializer.Serialize(name)}}}", root =>
    {
        JsonElement value = root.GetProperty("value");
        if (value.TryGetProperty("pending", out _)) return new(null);
        JsonElement named = value.GetProperty("object"), places = value.GetProperty("places");
        bool placed = places.ValueKind == JsonValueKind.Object;
        int[]? Slots(string field) => placed && places.GetProperty(field) is { ValueKind: JsonValueKind.Array } list ? list.EnumerateArray().Select(slot => slot.GetInt32()).ToArray() : null;
        int? Number(string field) => placed && places.TryGetProperty(field, out JsonElement number) && number.ValueKind == JsonValueKind.Number ? number.GetInt32() : null;
        return new(new Found(named.GetProperty("kind").GetString()!, named.GetProperty("id").GetInt32(), named.GetProperty("name").GetString()!, Slots("home") ?? [], Slots("slots"), Number("cell"), Number("occupant")));
    });

    // A piece has a name in each of its cells, and the program writes the one of the lowest. What to say where the solver typed another
    // one, or null. The same name in other letters, without its orbit or as a copied address is no other name.
    public string? Also(string typed)
    {
        string given = typed[(typed.LastIndexOf('|') + 1)..].Trim(), name = given.TrimStart('@'), written = Name.TrimStart('@');
        return written.EndsWith(name, StringComparison.OrdinalIgnoreCase) ? null : $"{given} is {Name}";
    }

    // What the window says of it, of the state that was read.
    public string Line => Name + ": " + (Kind == "position" ? Holds is not { } piece ? "what stands there is not known" : piece == Id ? "its own piece stands there" : $"{PieceWord(piece)} stands there"
        : Slots == null ? "off the lattice, so it has no cell. " + AtHome : Slots.SequenceEqual(Home) ? $"at home on {CapNaming.Cell(Cell!.Value)}" : $"on {CapNaming.Cell(Cell!.Value)}. {AtHome}");
    // A piece by its name, or by its number with the word while the names are not read.
    internal static string PieceWord(int piece) => PlaceNames.Known(piece) ?? "piece " + piece;
    private string AtHome => $"Home of {Name}: {CapNaming.Cell(PiecePlace.CellOf(Home[0]))}";
}

// One name that the solver asked for, until it is found or refused, and the place that was found last. Another solve ends both.
public sealed class SolveFind
{
    // The steps that an answer may take: about ten seconds.
    public const int Patience = 600;
    public const string NoAnswer = "the session gives no answer";
    private SolveMoment? present;
    private (string Name, string? View, string? Cap)? asked;
    private (int Orbit, int? After)? next;
    private int waited;
    private string? field;

    public bool Open => present != null;
    public bool Seeks => asked != null || next != null;
    public bool Jumble => present is { Mode: not "jumble_off" };
    public Found? Place { get; private set; }

    // A name, and after a space or a colon the view that the solver wants to turn to it.
    public static (string Name, string? View) Read(string? argument)
    {
        string text = (argument ?? "").Trim(); int end = text.LastIndexOfAny([' ', CallLine.Join]);
        return end > 0 && text[(end + 1)..].ToLowerInvariant() is ViewPresets.Global or ViewPresets.Local ? (text[..end].Trim(), text[(end + 1)..].ToLowerInvariant()) : (text, null);
    }

    public void Take(CommandReceipt receipt)
    {
        if (receipt.Moment?.Opening != present?.Opening) Close();
        present = receipt.Moment;
    }

    public void Close() => (present, asked, next, Place) = (null, null, null, null);
    // The solver clicked: the click is what they want now, not a name from before it.
    public void Drop() => (asked, next, Place) = (null, null, null);
    public void Ask(string? argument, string? typed = null) => (asked, next, waited, field) = (Meant(Read(argument)), null, 0, typed);
    // A cap is found by the place in its middle, by its cell or by its number in a script, and the answer says which one was read.
    private static (string, string?, string?) Meant((string Name, string? View) read) => CapNotes.Find(read.Name) is { Cap: int cap } found
        ? ("@" + CapNaming.Cell(cap) + ".0", read.View, found.Said ?? $"{CapNaming.Cell(cap)}, {CapNotes.Number(cap)} in a script") : (read.Name, read.View, null);
    // Another name is being typed in the field that has the keyboard: an answer now would take the field away, and the rest of the
    // letters would go to a view as its keys.
    public void Typing(string text) { if (text.Length > 0 && text != field) Drop(); }
    // The unfinished piece of an orbit that has the next number after the given piece, and after the last one the first again. It
    // is an order and no advice: the solver names the orbit, and the piece is selected as by a click, no more.
    public void AskNext(int orbit, int? after) => (asked, next, waited) = (null, (orbit, after), 0);

    // One try: null while the solver has to wait, else what to say and whether it is a refusal. show puts up what was found, and
    // is false while the picture is of another state. Then the host is asked again, for the piece may be elsewhere by now.
    public (string Text, bool Refused)? Step(Func<SolveRequest<Tuple<Found?>>, SolveMoment, SolveAnswer<Tuple<Found?>>> read, Func<Found, string?, bool> show)
    {
        if (asked is not { } wanted || present is not { } at) return null;
        switch (read(Found.Asked(wanted.Name), at))
        {
            case SolveTold<Tuple<Found?>> { Value.Item1: { } found }:
                if (found.Kind is not ("piece" or "position")) return Refuse($"{found.Name} is neither a piece nor a place");
                if (!show(found, wanted.View)) break;
                (asked, Place) = (null, found.Kind == "position" ? found : null);
                return ((wanted.Cap ?? found.Also(wanted.Name)) is { } also ? also + found.Line[found.Name.Length..] : found.Line, false);
            case SolveUntold<Tuple<Found?>> { Reason: { Code: not SolveRequests.Stale } reason }: return Refuse(reason.Why);
        }
        return Wait();
    }

    // As Step, for AskNext. A piece has the number of its home, and is unfinished when that place is. The second page is of the
    // same state as the first, or the host refuses it and both are read again.
    public (string Text, bool Refused)? StepNext(Func<SolveRequest<OrbitPart>, SolveMoment, SolveAnswer<OrbitPart>> read, Func<int, bool> show)
    {
        if (next is not { } wanted || present is not { } at) return null;
        SolveAnswer<OrbitPart> answer = read(SolveOrbitRequests.Unfinished(wanted.Orbit, 1, null), at);
        OrbitPart? first = (answer as SolveTold<OrbitPart>)?.Value; OrbitLine? line = first?.Lines.FirstOrDefault();
        if (first != null && line != null && wanted.After is { } after && after >= line.Position)
        {
            answer = read(SolveOrbitRequests.Unfinished(wanted.Orbit, 1, first with { Next = after }), at);
            if (answer is SolveTold<OrbitPart> { Value: var later }) line = later.Lines.FirstOrDefault() ?? line;
        }
        string orbit = OrbitAtlas.Name(wanted.Orbit);
        switch (answer)
        {
            case SolveTold<OrbitPart> when line == null: next = null; return first!.Left == 0 ? (orbit + ": nothing is unfinished", false) : ($"{orbit}: {SolveRail.NotKnown}", true);
            case SolveTold<OrbitPart> when next == wanted && show(line!.Position): (next, Place) = (null, null); return ($"{orbit}: {Found.PieceWord(line.Position)}, {first!.Left?.ToString() ?? SolveRail.NotKnown} unfinished", false);
            case SolveUntold<OrbitPart> { Reason: { Code: not SolveRequests.Stale } reason }: return Refuse(reason.Why);
        }
        return Wait();
    }

    private (string, bool)? Wait() => (asked == null && next == null) || ++waited < Patience ? null : Refuse(NoAnswer);
    private (string, bool)? Refuse(string why) { (asked, next) = (null, null); return (why, true); }

    // How far a point outside a pane, or near its edge, is moved to stand in the pane with room around it, in parts of the pane.
    public const double Room = .15;
    public static (double X, double Y) Into(SeenPoint point) => (Math.Clamp(point.X, Room, 1 - Room) - point.X, Math.Clamp(point.Y, Room, 1 - Room) - point.Y);

    // The camera q turned the shortest way that brings the direction pole to the front of Global, or the given share of that way.
    public static double[] Toward(IReadOnlyList<double> q, IReadOnlyList<double> pole, double share = 1)
    {
        double Dot(IReadOnlyList<double> a, int row, Func<int, double> b) => Enumerable.Range(0, 4).Sum(k => a[row * 4 + k] * b(k));
        double[] none = Enumerable.Range(0, 16).Select(i => i % 5 == 0 ? 1.0 : 0).ToArray();
        double[] to = Enumerable.Range(0, 4).Select(row => Dot(q, row, k => pole[k])).ToArray();
        if (share < 1)
        {
            // The direction at this share of the angle between the front and the pole. A pole straight behind comes through z.
            double off = Math.Sqrt(to[0] * to[0] + to[1] * to[1] + to[2] * to[2]), angle = Math.Atan2(off, to[3]) * share;
            to = off < 1e-6 ? [0, 0, Math.Sin(angle), Math.Cos(angle)] : [.. to.Take(3).Select(x => x / off * Math.Sin(angle)), Math.Cos(angle)];
        }
        double[] turn = CorePlaces.FocusedCamera(none, to);
        return Enumerable.Range(0, 16).Select(i => Dot(turn, i / 4, k => q[k * 4 + i % 4])).ToArray();
    }
}
