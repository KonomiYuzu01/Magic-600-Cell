using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// K2 gap package 6: one orbit of the open solve, opened under its cell on the rail: what is left there, and its facts to look
// up. This file draws nothing and calls no host.

// What the program's own table says of an orbit's seed: its formula, its letters, the word that carries it to the certified
// buffers A and B, and the other orbits that it moves. Orientations: in how many ways a piece can sit in its place.
public sealed record OrbitSeed(int Orbit, int Pieces, string Group, int Orientations, string Formula, IReadOnlyList<int> Word, IReadOnlyList<int> Relocation, int A, int B, IReadOnlyList<int> Moves)
{
    // How many letters stand in a line of the text; the layer reads a word over several lines as one.
    private const int LineLetters = 16;
    public string Text => $"Seed, {SolveOrbit.Counted(Word.Count, "letter")}\n{Written(Word)}\nRelocation, {SolveOrbit.Counted(Relocation.Count, "letter")}\n{Written(Relocation)}\n";

    // The form that the layer reads (typed_word in solving.rs).
    private static string Written(IReadOnlyList<int> word) =>
        "word[" + string.Join(",\n", word.Chunk(LineLetters).Select(line => string.Join(", ", line.Select(letter => letter.ToString("+0;-0", CultureInfo.InvariantCulture))))) + "]";
}

// assets/seed_atlas.json for every part of the window that reads it. The rail and the log tab take the atlas; the seeds are
// read when the first orbit is opened.
public sealed class SeedTable
{
    private const int Generators = 1200;
    private string? text;
    private OrbitSeed[]? seeds;
    public OrbitAtlas Atlas { get; }

    public SeedTable(string text) => (this.text, Atlas) = (text, OrbitAtlas.Parse(text));
    public static SeedTable Load(string path) => new(File.ReadAllText(path));

    // The seeds of the orbit in the table's own order. The atlas has checked that each orbit has its entry.
    public IReadOnlyList<OrbitSeed> Of(int orbit)
    {
        if (seeds == null) (seeds, text) = (Read(text!), null);
        return seeds.Where(seed => seed.Orbit == orbit).ToArray();
    }

    private OrbitSeed[] Read(string text)
    {
        using JsonDocument document = JsonDocument.Parse(text);
        static int[] Numbers(JsonElement of) => of.EnumerateArray().Select(number => number.GetInt32()).ToArray();
        return document.RootElement.EnumerateArray().Select(entry =>
        {
            OrbitFacts facts = Atlas.Orbits[entry.GetProperty("orbit").GetInt32()];
            int[] word = Numbers(entry.GetProperty("word")), relocation = Numbers(entry.GetProperty("relocation")), buffers = Numbers(entry.GetProperty("buffers"));
            if (word.Length != entry.GetProperty("seed_length").GetInt32() || word.Concat(relocation).Any(letter => letter == 0 || Math.Abs(letter) > Generators) || buffers.Length != 2)
                throw new InvalidDataException("seed atlas: a seed contradicts itself");
            return new OrbitSeed(facts.Id, facts.Pieces, facts.Orientation, entry.GetProperty("orientation_order").GetInt32(), entry.GetProperty("formula").GetString()!, word, relocation, buffers[0], buffers[1], facts.Touches);
        }).ToArray();
    }
}

// A position that is not finished: the piece that sits there, null while that is not known, and whether it is the position's
// own piece, turned.
public sealed record OrbitLine(int Position, int? Piece, bool Turned)
{
    // The names say which piece it is: the position's own one has the position's name.
    public string Text => Turned ? PlaceNames.Place(Position) + " · turned" : OrbitPlace.Words(Position, Piece);
}

// The position that the solver chose, on a line or with a sticker in a view.
public sealed record OrbitPlace(int Position, int? Piece)
{
    public static string Words(int position, int? piece) => $"{PlaceNames.Place(position)} · holds {(piece is { } held ? PlaceNames.Piece(held) : SolveRail.NotKnown)}";
}

// A page of the host's list. Left: all that are unfinished in the orbit, or null while the host does not know it.
public sealed record OrbitPart(IReadOnlyList<OrbitLine> Lines, int? Left, int? Next, string Reading);

public static class SolveOrbitRequests
{
    public static SolveRequest<OrbitPart> Unfinished(int orbit, int limit, OrbitPart? after)
    {
        static string N(int number) => number.ToString(CultureInfo.InvariantCulture);
        return new($"{{\"read\":\"solve.unfinished\",\"orbit\":{N(orbit)},\"after\":{(after == null ? "null" : N(after.Next!.Value))},\"limit\":{N(limit)},\"at\":{after?.Reading ?? "null"}}}", root =>
        {
            JsonElement value = root.GetProperty("value"); int last = after?.Next ?? -1;
            static int? Known(JsonElement of, string field) => of.GetProperty(field) is { ValueKind: not JsonValueKind.Null } number ? number.GetInt32() : null;
            OrbitLine[] lines = value.GetProperty("positions").EnumerateArray().Select(row =>
            {
                int position = row.GetProperty("position").GetInt32(); int? piece = Known(row, "occupant");
                bool turned = row.GetProperty("issue").GetString() switch { "turned" => true, "moved" => false, _ => throw J.Error("issue", "no such issue") };
                if (position <= last || turned != (piece == position)) throw J.Error("positions", "a position contradicts itself or its order");
                return new OrbitLine(last = position, piece, turned);
            }).ToArray();
            int? next = Known(value, "next");
            if (next != null && (lines.Length == 0 || next != last)) throw J.Error("next", "the cursor is not the last position");
            return new OrbitPart(lines, Known(value, "left"), next, root.GetProperty("reading").GetRawText());
        });
    }
}

// The opened orbit. The list is the host's, by the numbers of the positions, and is shown when all its pages are in: until then
// nothing says how much is left. After a turn it stands as the earlier state's until it is read again, and nothing is chosen
// any more. The page names a Target or a buffer only by a press for exactly that, on the strip's way (SolveStrip.Name), and
// places no seed anywhere.
public sealed class SolveOrbit(SeedTable table, IRailHost host, Action<string, string, Func<bool>> name, int limit = SolveOrbit.PageSize)
{
    public const int PageSize = 500;
    // The mark of the chosen position in the views.
    public const string Mark = "place";
    private SolveMoment? present;
    // The pages that are in while others are on their way. due: the list is not of the solve as it stands.
    private List<OrbitLine> making = new();
    private OrbitPart? part;
    private bool due = true;
    private int changes;
    private int cursor = -1;
    private string? untold;

    public event Action? Changed;
    public int? Orbit { get; private set; }
    public IReadOnlyList<OrbitLine>? Lines { get; private set; }
    public int? Left { get; private set; }
    public OrbitPlace? Chosen { get; private set; }
    public IReadOnlyList<OrbitSeed> Seeds => Orbit is { } orbit && present is not { Mode: not "jumble_off" } ? table.Of(orbit) : [];
    public bool Earlier => due && Lines != null;

    public static string Counted(long n, string what) => n.ToString("N0", CultureInfo.InvariantCulture) + " " + what + (n == 1 ? "" : "s");

    // How much is left, or why that is not said. No count comes from a list that is not whole.
    public string Count => present == null ? SessionRows.NoSession : present.Mode != "jumble_off" ? SolveRail.JumbleOff : Lines == null ? untold ?? SolveRail.NotRead
        : (Left is { } left ? $"{left.ToString("N0", CultureInfo.InvariantCulture)} of {Counted(table.Atlas.Orbits[Orbit!.Value].Pieces, "position")} unfinished" : SolveRail.NotKnown) + (Earlier ? " · " + SolveRail.EarlierState : "");
    public string Kinds => Lines is { Count: > 0 } lines ? $"{lines.Count(line => !line.Turned).ToString("N0", CultureInfo.InvariantCulture)} other piece · {lines.Count(line => line.Turned).ToString("N0", CultureInfo.InvariantCulture)} turned" : "";

    // The orbit whose cell the solver opened, or null.
    public void Open(int? orbit)
    {
        if (Orbit == orbit) return;
        Orbit = orbit; Empty(); Safe.Raise(Changed);
    }

    // A receipt says where the solve stands. A turn takes the choice away, for a line of before may hold another piece now.
    public void Take(CommandReceipt receipt)
    {
        SolveMoment? was = present, now = receipt.Moment;
        if (now != null && now == was) return;
        present = now;
        if (now == null || now.Opening != was?.Opening || now.Mode != was.Mode)
        {
            if (now is { Mode: not "jumble_off" } && was?.Mode == "jumble_off") Orbit = null;
            Empty();
        }
        else if ((now.Epoch, now.Identity, now.State, now.Digest) != (was.Epoch, was.Identity, was.State, was.Digest)) { Chosen = null; cursor = -1; Again(); }
        // The pages that are in cannot go on over any change, and a reading that failed may succeed now.
        else if (due || untold != null) Again();
        Safe.Raise(Changed);
    }

    public void Close() { present = null; Empty(); Safe.Raise(Changed); }

    private void Empty() { (Lines, Left, Chosen, cursor) = (null, null, null, -1); Again(); }
    private void Again() { changes++; (due, untold, part, making) = (true, null, null, new()); }

    // Once a frame, after it was drawn: at most one page, and none while the page is out of sight (seen), a turn moves or a key
    // is on its way (waits). A change under the reading leaves its answer.
    public void Step(bool seen, bool waits)
    {
        if (!seen || waits || !due || Orbit is not { } orbit || present is not { Mode: "jumble_off" } at) return;
        int before = changes;
        SolveAnswer<OrbitPart> answer = host.Read(SolveOrbitRequests.Unfinished(orbit, limit, part), at);
        if (changes != before) return;
        part = (answer as SolveTold<OrbitPart>)?.Value;
        making.AddRange(part?.Lines ?? []);
        if (part?.Next != null) return;
        due = false;
        // A list of another length than the host's own count is none.
        if (part != null && (part.Left ?? making.Count) == making.Count) (Lines, Left, untold) = (making, part.Left, null);
        else (Lines, Left, untold) = (null, null, (answer as SolveUntold<OrbitPart>)?.Reason.Why ?? SessionFeed.Unreadable);
        Safe.Raise(Changed);
    }

    // A press on a line, and a second one takes the choice back. One of a list that is overtaken chooses nothing.
    public void Choose(OrbitLine line)
    {
        if (due || Lines?.Contains(line) != true) { host.Say(SolveStrip.TargetRow, SolveRail.Moved); return; }
        int at = IndexOf(line.Position);
        if (at >= 0) cursor = at;
        Pick(Chosen?.Position == line.Position ? null : new OrbitPlace(line.Position, line.Piece));
    }

    private int IndexOf(int position)
    {
        if (Lines is not { } lines) return -1;
        for (int i = 0; i < lines.Count; i++) if (lines[i].Position == position) return i;
        return -1;
    }

    private int CurrentIndex(IReadOnlyList<OrbitLine> lines) =>
        Chosen is { } place && IndexOf(place.Position) is >= 0 and int found ? found : cursor >= 0 && cursor < lines.Count ? cursor : -1;

    // The keys that the list has while the keyboard is on it, by their names in the key map. Every other key is the window's.
    public static readonly IReadOnlyList<string> Keys = new[] { "Up", "Down", "Left", "Right", "Home", "End", "Enter", "Kp Enter" };

    // One of them. The list has one column, so Left and Right go up and down in it too. The answer is the row to bring into view, or null.
    public int? Key(string key, bool echo)
    {
        switch (key)
        {
            case "Up" or "Left": return StepKey(-1);
            case "Down" or "Right": return StepKey(1);
            case "Home" or "End": return JumpEnd(key == "End");
            case "Enter" or "Kp Enter" when !echo: Enter(); return null;
            default: return null;
        }
    }

    // Moves the mark by so many rows, as a click there would, and stops at either end of the list.
    public int? StepKey(int by)
    {
        if (due) { host.Say(SolveStrip.TargetRow, SolveRail.Moved); return null; }
        if (Lines is not { Count: > 0 } lines) return null;
        int at = CurrentIndex(lines);
        int next = at < 0 ? (by < 0 ? lines.Count - 1 : 0) : Math.Clamp(at + by, 0, lines.Count - 1);
        cursor = next;
        Pick(new OrbitPlace(lines[next].Position, lines[next].Piece));
        return next;
    }

    // Jumps to the start or end of the list (Home / End) and marks it as a click does.
    public int? JumpEnd(bool last)
    {
        if (due) { host.Say(SolveStrip.TargetRow, SolveRail.Moved); return null; }
        if (Lines is not { Count: > 0 } lines) return null;
        int next = last ? lines.Count - 1 : 0;
        cursor = next;
        Pick(new OrbitPlace(lines[next].Position, lines[next].Piece));
        return next;
    }

    // Enter does what a click does on the marked line.
    public void Enter()
    {
        if (due) { host.Say(SolveStrip.TargetRow, SolveRail.Moved); return; }
        if (Lines is not { Count: > 0 } lines) return;
        int at = CurrentIndex(lines);
        Choose(lines[at >= 0 ? at : 0]);
    }

    // The place of the sticker that the solver picked in a view, or null: they picked another one, or none.
    public void Pick(OrbitPlace? place)
    {
        if (Chosen == place || Orbit == null || present is not { Mode: "jumble_off" }) return;
        Chosen = place; Safe.Raise(Changed);
    }

    // The wanted piece is the one whose home the chosen position is, and that has the same number.
    public void Target() => Name(SolveStrip.TargetRow, at => SolveStrip.TargetArgs(at, at));
    public void Buffer(string role) => Name(SolveStrip.BufferRow, at => SolveStrip.BufferArgs(role, at));

    private void Name(string row, Func<int, string> args)
    {
        if (Chosen is { } place) name(row, args(place.Position), () => ReferenceEquals(Chosen, place)); else host.Say(row, SolveRail.Moved);
    }

    // One of the two buffers that the table of the ways keeps: a fact of the orbit, which holds in every state.
    public void Certified(string role)
    {
        if (Orbit is { } orbit && Seeds is [var seed, ..]) name(SolveStrip.BufferRow, SolveStrip.BufferArgs(role, role == "A" ? seed.A : seed.B), () => Orbit == orbit);
    }
}
