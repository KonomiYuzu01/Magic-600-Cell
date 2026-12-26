using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// K2 gap package 12: what a name names and where that is, as the host says it (renderer/bridge/host/src/find.rs, which has the
// meaning of each part). Holds is the piece that stands at a position, or null while none is known.
public sealed record Found(string Kind, int Id, string Name, IReadOnlyList<int> Home, IReadOnlyList<int>? Slots, int? Cell, int? Holds)
{
    public const string Row = "object.locate", Form = "a piece O##.C##.abc or a place @O##.C##.abc";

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

    // What the window says of it, of the state that was read.
    public string Line => Name + ": " + (Kind == "position" ? Holds is not { } piece ? "what stands there is not known" : piece == Id ? "its own piece stands there" : $"piece {piece} stands there"
        : Slots == null ? "off the lattice, so it has no cell. " + AtHome : Slots.SequenceEqual(Home) ? $"at home on {CapNaming.Cell(Cell!.Value)}" : $"on {CapNaming.Cell(Cell!.Value)}. {AtHome}");
    private string AtHome => $"Home of {Name}: {CapNaming.Cell(PiecePlace.CellOf(Home[0]))}";
}

// One name that the solver asked for, until it is found or refused, and the place that was found last. Another solve ends both.
public sealed class SolveFind
{
    // The steps that an answer may take: about ten seconds.
    public const int Patience = 600;
    private SolveMoment? present;
    private (string Name, string? View)? asked;
    private int waited;

    public bool Open => present != null;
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

    public void Close() => (present, asked, Place) = (null, null, null);
    // The solver clicked: the click is what they want now, not a name from before it.
    public void Drop() => (asked, Place) = (null, null);
    public void Ask(string? argument) => (asked, waited) = (Read(argument), 0);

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
                return (found.Line, false);
            case SolveUntold<Tuple<Found?>> { Reason: { Code: not SolveRequests.Stale } reason }: return Refuse(reason.Why);
        }
        return asked == null || ++waited < Patience ? null : Refuse("the session gives no answer");
    }

    private (string, bool)? Refuse(string why) { asked = null; return (why, true); }

    // The camera q turned the shortest way that brings the direction pole to the front of Global.
    public static double[] Toward(IReadOnlyList<double> q, IReadOnlyList<double> pole)
    {
        double Dot(IReadOnlyList<double> a, int row, Func<int, double> b) => Enumerable.Range(0, 4).Sum(k => a[row * 4 + k] * b(k));
        double[] none = Enumerable.Range(0, 16).Select(i => i % 5 == 0 ? 1.0 : 0).ToArray();
        double[] turn = CorePlaces.FocusedCamera(none, Enumerable.Range(0, 4).Select(row => Dot(q, row, k => pole[k])).ToArray());
        return Enumerable.Range(0, 16).Select(i => Dot(turn, i / 4, k => q[k * 4 + i % 4])).ToArray();
    }
}
