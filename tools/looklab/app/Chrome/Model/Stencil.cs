using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// ADR-D01.68 (revision 7), Q7.4: the solver lays a macro on the puzzle by hand, with the pointer or with keys. It stops at every
// place where a rigid copy of the macro lies, in the order of the engine (by the number of the rotation), and that order says
// nothing else. No place is left out because of a role or of what the copy does, none is marked, listed or named before the hand
// is there, and nothing is weighed. What is let go becomes a preview and nothing more. The answers are those of
// renderer/bridge/host/src/readings/places.rs. This file draws nothing and has no list of places for the screen.

// One copy through a place. Moves: the pieces of the place's orbit that it moves, from where to where, and More that it moves more
// of them than the engine lists. Holds: the roles whose places it moves. Turns: its length, which can be more than the macro's.
public sealed record StencilCopy(int Rotation, IReadOnlyList<(int From, int To)> Moves, bool More, IReadOnlyList<string> Holds, long Turns);
// Next: the last rotation of the page where more copies follow. While Pending the engine still works it out and there is no copy.
public sealed record StencilPage(bool Pending, IReadOnlyList<StencilCopy> Copies, int? Next);
public sealed record StencilLetters(bool Pending, IReadOnlyList<int> Letters, long? Next);

// What the solver let go, as the row that previews it. By is their own release or key.
public sealed record StencilPreview(string Args, UserEvent By)
{
    public string Row => PreviewWords.BuildRow;
}

public static class StencilRequests
{
    // How many rotations there are, the most copies of a page, the most turns of one answer, and the most of one step of a word.
    public const int Rotations = 7200, PageLimit = 200, PartLimit = 8000, StepLimit = 100_000;
    // The codes with which the engine refuses the macro itself, or laying one at all: then nothing stays in hand.
    internal static bool Ends(string code) => code is SolveRequests.Stale or "KN2:input.named_object_invalid" or "KN5:input.retained_tool_needs_jumble_off";

    // The one refusal that passes: the engine's work broke, and it says for which code that is so ("passes" in readings.rs). The same
    // question is worked out once more, and if that breaks too the engine refuses it for good.
    internal static bool Passes(string code) => code == "KN5:resource_limit.engine_lost";

    // The copies through a place that stand behind the rotation `after`. macro is the reference that the library gives, as JSON text.
    public static SolveRequest<StencilPage> Places(string macro, int position, int? after, int limit = PageLimit) => new(
        $"{{\"read\":\"macro.places\",\"macro\":{macro},\"at\":{{\"position\":{Text(position)}}},\"limit\":{Text(limit)},\"after\":{(after is { } from ? Text(from) : "null")}}}", root =>
    {
        JsonElement value = root.GetProperty("value");
        int? next = Number(value.GetProperty("next")); int last = after ?? -1;
        StencilCopy[] copies = value.GetProperty("places").EnumerateArray().Select(Copy).ToArray();
        if (value.GetProperty("pending").GetBoolean()) return copies.Length == 0 && next == null ? new(true, copies, null) : throw J.Error("pending", "an answer that is still worked out has places");
        foreach (StencilCopy copy in copies)
        {
            if (copy.Rotation <= last || copy.Rotation >= Rotations) throw J.Error("places", "a copy stands twice or out of its order");
            if (!copy.More && copy.Moves.All(pair => pair.From != position)) throw J.Error("moves", "a copy does not move the place that was asked for");
            last = copy.Rotation;
        }
        return next == null || copies.Length > 0 && next == last ? new(false, copies, next) : throw J.Error("next", "the page does not end where it says");
    });

    private static StencilCopy Copy(JsonElement of)
    {
        var moves = of.GetProperty("moves").EnumerateArray().Select(pair => pair.GetArrayLength() == 2 ? (From: Position(pair[0]), To: Position(pair[1])) : throw J.Error("moves", "a pair has two places")).ToArray();
        string[] holds = of.GetProperty("holds").EnumerateArray().Select(role => role.GetString()!).ToArray();
        if (holds.Any(role => !IStripRoles.Is(role)) || holds.Distinct().Count() != holds.Length) throw J.Error("holds", "a role is none, or stands twice");
        long turns = of.GetProperty("turns").GetInt64();
        return turns > 0 ? new(of.GetProperty("rotation").GetInt32(), moves, of.TryGetProperty("more", out JsonElement more) && more.GetBoolean(), holds, turns) : throw J.Error("turns", "a copy has turns");
    }

    // The letters of one copy: all of them, or behind the first `after` ones where the copy is too long for one answer.
    public static SolveRequest<StencilLetters> Placed(string macro, int rotation, long turns, long after) => new(
        $"{{\"read\":\"macro.placed\",\"macro\":{macro},\"rotation\":{Text(rotation)}{(turns > PartLimit ? $",\"limit\":{Text(PartLimit)},\"after\":{Text(after)}" : "")}}}", root =>
    {
        JsonElement value = root.GetProperty("value");
        if (value.GetProperty("pending").GetBoolean()) return new(true, Array.Empty<int>(), null);
        int[] letters = value.GetProperty("letters").EnumerateArray().Select(letter => letter.GetInt32()).ToArray();
        long end = after + letters.Length; long? next = value.GetProperty("next") is { ValueKind: JsonValueKind.Number } number ? number.GetInt64() : null;
        if (value.GetProperty("turns").GetInt64() != turns || end > turns || letters.Length == 0 || next != (end < turns ? end : null)) throw J.Error("letters", "the turns are not those of the copy that was shown");
        return letters.All(letter => Math.Abs((long)letter) is >= 1 and <= 1200) ? new(false, letters, next) : throw J.Error("letters", "a turn that the puzzle does not have");
    });

    // The recipe of exactly these letters, so that the engine still knows whose word it is.
    public static string Recipe(IReadOnlyList<int> letters) =>
        $"{{\"draft\":{{\"recipe\":[{string.Join(",", letters.Chunk(StepLimit).Select(step => $"{{\"kind\":\"word\",\"moves\":[{string.Join(",", step.Select(letter => Text(letter)))}]}}"))}]}}}}";

    private static int Position(JsonElement of) => of.GetInt32() is >= 0 and < CorePlaces.Pieces and var at ? at : throw J.Error("moves", "a place that the puzzle does not have");
    private static int? Number(JsonElement of) => of.ValueKind == JsonValueKind.Null ? null : of.GetInt32();
    private static string Text(long value) => value.ToString(CultureInfo.InvariantCulture);
}

// Which places there are, for the keys: the orbit of each, the places of an orbit in the order of their numbers, and those of a
// cell. So the keys reach every place of an orbit, also one that no view draws.
public sealed class StencilPlaces(Func<int, int?> orbitOf, Func<int, IReadOnlyList<int>> ofOrbit, Func<int, IReadOnlyList<int>> inCell)
{
    private readonly Dictionary<int, int[]> orbits = new();

    public static StencilPlaces Of(StripPlaces places) => new(places.Orbit, orbit => places.Positions(orbit).ToArray(), cell => Enumerable.Range(cell * CorePlaces.StickersPerCell, CorePlaces.StickersPerCell).Select(slot => places.Position(slot)).OfType<int>().ToArray());

    public int? Orbit(int position) => orbitOf(position);
    public IReadOnlyList<int> In(int orbit) => orbits.TryGetValue(orbit, out int[]? known) ? known : orbits[orbit] = ofOrbit(orbit).Distinct().Order().ToArray();
    public IReadOnlyList<int> Cell(int cell) => inCell(cell).Distinct().Order().ToArray();
    // The place that stands behind this one in its orbit, or before it, and after the last one the first again.
    public int Beside(int position, int way) => orbitOf(position) is { } orbit && In(orbit) is { Count: > 0 } all && Array.BinarySearch((int[])all, position) is >= 0 and var at ? all[(at + way + all.Count) % all.Count] : position;
}

// One place as a view draws it, in the view's own points. A place stands there once for each sticker of it that is drawn.
public readonly record struct StencilPoint(int Position, double X, double Y, double Depth);

// The places of one view on the screen, made once for each change of the view and never at a movement of the pointer. What the
// pointer asks looks at the few points around it, however many there are.
public sealed class StencilField
{
    private readonly StencilPoint[] points;
    private readonly int[] starts;
    private readonly int columns, rows;
    private readonly double left, top, size;

    public string View { get; }
    // How far from the pointer a place may be to be under it.
    public double Radius { get; }

    public StencilField(string view, IEnumerable<StencilPoint> drawn, double radius)
    {
        (View, Radius) = (view, radius > 0 ? radius : throw new ArgumentOutOfRangeException(nameof(radius)));
        StencilPoint[] all = drawn.Where(point => double.IsFinite(point.X) && double.IsFinite(point.Y)).ToArray();
        (left, top) = all.Length == 0 ? (0, 0) : (all.Min(point => point.X), all.Min(point => point.Y));
        double width = all.Length == 0 ? 0 : all.Max(point => point.X) - left, height = all.Length == 0 ? 0 : all.Max(point => point.Y) - top;
        size = Math.Max(radius, Math.Max(width, height) / 1024);
        (columns, rows) = ((int)(width / size) + 1, (int)(height / size) + 1);
        starts = new int[columns * rows + 1]; points = new StencilPoint[all.Length];
        foreach (StencilPoint point in all) starts[Box(point) + 1]++;
        for (int box = 1; box < starts.Length; box++) starts[box] += starts[box - 1];
        int[] filled = starts[..^1];
        foreach (StencilPoint point in all) points[filled[Box(point)]++] = point;
    }

    private int Box(StencilPoint point) => (int)((point.Y - top) / size) * columns + (int)((point.X - left) / size);

    // The nearest place under the pointer that the macro can take, and with it those that are drawn at the same point: the one in front first.
    public IReadOnlyList<int> At(double x, double y, Func<int, bool> takes)
    {
        if (!double.IsFinite(x) || !double.IsFinite(y)) return Array.Empty<int>();
        List<StencilPoint> near = Around(x, y).Where(point => Off(point, x, y) <= Radius && takes(point.Position)).ToList();
        if (near.Count == 0) return Array.Empty<int>();
        StencilPoint nearest = near.OrderBy(point => Off(point, x, y)).ThenBy(point => point.Depth).ThenBy(point => point.Position).First();
        return near.Where(point => Off(point, nearest.X, nearest.Y) <= Radius / 16).OrderBy(point => point.Depth).ThenBy(point => point.Position).Select(point => point.Position).Distinct().ToArray();
    }

    // The nearest place in the direction of an arrow key, within half a right angle to each side of it, so that the four keys
    // leave no direction out. Null where there is none, and Drawn is false where the place itself is not drawn here.
    public (bool Drawn, int? Place) Beside(int position, double dx, double dy, Func<int, bool> takes)
    {
        int at = -1; (double Off, int Position)? found = null;
        for (int i = 0; i < points.Length; i++) if (points[i].Position == position && (at < 0 || points[i].Depth < points[at].Depth)) at = i;
        if (at < 0) return (false, null);
        foreach (StencilPoint point in points)
        {
            double x = point.X - points[at].X, y = point.Y - points[at].Y, along = x * dx + y * dy, off = x * x + y * y;
            if (point.Position == position || along <= 0 || Math.Abs(x * dy - y * dx) > along || off <= Radius * Radius / 256) continue;
            if ((found == null || (off, point.Position).CompareTo(found.Value) < 0) && takes(point.Position)) found = (off, point.Position);
        }
        return (true, found?.Position);
    }

    private IEnumerable<StencilPoint> Around(double x, double y)
    {
        double column = Math.Floor((x - left) / size), row = Math.Floor((y - top) / size);
        if (column < -1 || row < -1 || column > columns || row > rows) yield break;
        for (int r = Math.Max(0, (int)row - 1); r <= Math.Min(rows - 1, (int)row + 1); r++)
            for (int c = Math.Max(0, (int)column - 1); c <= Math.Min(columns - 1, (int)column + 1); c++)
                for (int i = starts[r * columns + c]; i < starts[r * columns + c + 1]; i++) yield return points[i];
    }

    private static double Off(StencilPoint point, double x, double y) => Math.Sqrt((point.X - x) * (point.X - x) + (point.Y - y) * (point.Y - y));
}

// The macro in the solver's hand. It is empty, or it has a macro, or it has let one go whose turns are still read (Held), or whose
// copy the engine has not told yet (Due): then the pointer is free already, and the preview comes from Step.
public sealed class Stencil(StencilPlaces places, Func<int?> target, int limit = StencilRequests.PageLimit)
{
    // How long to wait, in milliseconds, before a question is put again that the engine still works on.
    public const long Pace = 40;
    // How long a drag that was released before the engine told of the place waits for it, in milliseconds.
    public const long Patience = 10_000;
    // The engine keeps as many questions too.
    private const int Kept = 8;
    public const string JumbleOn = "A macro is laid on the puzzle with Jumble off.", NoWord = "This macro has no turns to lay.",
        NoStart = "What this macro moves is not known, so the keys have no place to start from. Point at a place or name a cell.",
        NoCopy = "No copy of this macro lies at this place.", NoPlace = "The hand is at no place, so nothing is previewed.", NoPiece = "This macro moves no piece, so there is no place to lay it.",
        NotTold = "How this macro lies here is not known yet, so nothing is previewed.", TooLate = "How this macro lies here was not known in time, so nothing is previewed.", NotKnown = "not known yet", NotAll = "not every copy is read yet";

    // What a look for a copy does once it has passed the last one: nothing, on to the place behind, or round the places at this point.
    private enum Past { Stay, On, Round }
    private sealed record Hand(SolveMacro Macro, int? Orbit, HashSet<int>? Orbits, bool Drag);
    private sealed record Letting(Hand Of, int Position, StencilCopy Copy, UserEvent By) { public readonly List<int> Letters = new(); }

    private readonly Dictionary<string, StencilField> fields = new(StringComparer.Ordinal);
    private readonly List<Told> known = new();
    // The copy that the solver last saw at each place, while this macro is in hand.
    private readonly Dictionary<int, int> chosen = new();
    private SolveMoment? present;
    private Hand? hand;
    private Letting? held;
    // The release that waits for the copy at the hand's place, and until when.
    private (UserEvent By, long? Until)? due;
    private int? place;
    private IReadOnlyList<int> together = Array.Empty<int>();
    private (int From, int Way, Past Past)? aim;
    private (int Position, int? After)? ask;
    private long again;
    // Where the pointer is over the views. After a key it has to move further than a place is wide before it takes over again.
    private (string View, double X, double Y)? pointer, parked;
    private bool keyed;

    public event Action? Changed;

    public bool InHand => hand != null && due == null;
    public string? Name => Macro?.Name;
    // The macro in hand, or the one that was let go until its preview goes out.
    public SolveMacro? Macro => (hand ?? held?.Of)?.Macro;
    // Where the hand is and the copy that is shown there. Null while the hand is nowhere, or while the engine has not answered.
    public int? Place => held?.Position ?? place;
    public StencilCopy? Shown { get; private set; }
    // The copy that was let go, until its preview goes out.
    public StencilCopy? Held => held?.Copy;
    // Whether a macro was released before its copy here was known. The copy is shown as soon as it is, and then goes out.
    public bool Due => due != null;
    // Whether the engine is still to say something about the place where the hand is.
    public bool Waits => aim != null || held != null;
    // Why there is nothing to show or to preview, for the solver.
    public string? Why { get; private set; }
    // What the last Lift took out of the way: a macro that was let go and whose preview had not gone out. Null: nothing.
    public string? Missed { get; private set; }

    // The state of the solve. Another solve, no solve and Jumble on take the macro out of the hand, and nothing goes out. The turns of
    // a copy that was let go depend on the version of the macro alone, so they are read on in the new state.
    public void Take(CommandReceipt receipt) => Take(receipt.Moment);
    public void Take(SolveMoment? now)
    {
        SolveMoment? before = present;
        if (now == before) return;
        present = now; known.Clear(); again = 0;
        bool other = now?.Opening != before?.Opening, said = (Missed ?? Why) != null;
        // What was said of a macro of another solve goes with it.
        if (other) (Missed, Why) = (null, null);
        if (hand == null && held == null) { if (other && said) Safe.Raise(Changed); return; }
        if (other) Empty(null);
        else if (now!.Mode != SolveCrossing.JumbleOff) Empty(JumbleOn);
        else if (place is { } here)
        {
            // The same copy lies there still, and what it holds is asked anew.
            if (aim == null || Shown != null && aim.Value.Past == Past.Stay) aim = Back(here);
            (Shown, Why) = (null, null);
            Look();
        }
        Safe.Raise(Changed);
    }

    // A view as it is drawn now, and one that is gone. The hand stays at its place: only the solver moves it.
    public void Take(StencilField field) => fields[field.View] = field;
    public void Drop(string view) { fields.Remove(view); if (pointer?.View == view) Leave(); }

    // The solver takes a macro in hand, from the row of an orbit. By a key the hand is at a place at once: at the Target where
    // one is set and the macro moves its orbit, otherwise at the first place of the row's orbit. That is where the hand is, not
    // where it should go. By the mouse there is nothing before the pointer is at a place. drag: a release ends it in any case.
    public bool Lift(SolveMacro macro, int? orbit, UserEvent by, bool drag = false)
    {
        string? why = present == null ? SolveMacroWords.NoSolve : present.Mode != SolveCrossing.JumbleOff ? JumbleOn : macro.Refusal?.Why ?? (macro.Word is { Length: > 0 } ? null : NoWord);
        HashSet<int>? moved = Shelf.Orbits(macro)?.Where(of => of >= 0).ToHashSet();
        if (moved?.Count == 0) why ??= NoPiece;
        Missed = Lost();
        Empty(why); pointer = null;
        if (why == null)
        {
            hand = new(macro, orbit, moved, drag);
            if (by.Kind == "key") Start();
        }
        Safe.Raise(Changed);
        return why == null;
    }

    private string? Lost() => (held?.Of ?? (due != null ? hand : null))?.Macro.Name is { } before ? $"{before} was not previewed: a macro was taken in hand before its turns were read." : null;

    // A copy that the solver saw elsewhere and let go there (SocketCopies): its turns are read as those of one in hand are, and then it goes out.
    public bool LetGo(SolveMacro macro, int position, StencilCopy copy, UserEvent by)
    {
        if (present is not { Mode: SolveCrossing.JumbleOff }) return false;
        Missed = Lost(); Hold(new(macro, null, null, false), position, copy, by);
        Safe.Raise(Changed);
        return true;
    }

    // Esc, the right button, and a window that loses the focus: nothing is in hand and nothing goes out. Whether there was something.
    public bool PutBack()
    {
        if (hand == null && held == null) return false;
        Empty(null); Safe.Raise(Changed);
        return true;
    }

    // The pointer over a view. On the same place nothing changes, so the copy that the solver chose stays while the pointer trembles.
    public bool Point(string view, double x, double y)
    {
        pointer = (view, x, y);
        if (!InHand || !fields.TryGetValue(view, out StencilField? field)) return false;
        if (keyed)
        {
            parked ??= pointer;
            if (parked is { } at && at.View == view && Math.Sqrt((x - at.X) * (x - at.X) + (y - at.Y) * (y - at.Y)) <= field.Radius) return false;
            (keyed, parked) = (false, null);
        }
        IReadOnlyList<int> here = field.At(x, y, Takes);
        if (place is { } stands && here.Contains(stands)) { together = here; return false; }
        if (here.Count == 0) return Away();
        Go(here[0]); together = here;
        Safe.Raise(Changed);
        return true;
    }

    // The pointer left the views.
    public void Leave() { pointer = null; if (!keyed && due == null) Away(); }

    // The wheel: the copies through the place under the pointer, then those of another place that is drawn at the same point, and round again.
    public bool Wheel(int way) => Pass(way, Past.Round, false);
    // PgDn and PgUp: the copies of the place, then those of the place behind or before it in the orbit. Back from the first copy
    // of a place it is the last one of the place before.
    public bool Copies(int way) => Pass(way, Past.On, true);

    private bool Pass(int way, Past past, bool key)
    {
        if (!InHand || way == 0) return false;
        way = Math.Sign(way);
        if (place is not { } here) { if (!key) return false; Start(); }
        else
        {
            // The copy that the hand waits for is the one that is asked for.
            if (Shown == null && aim is { } waits && waits.Way == way) return false;
            if (key) Keyed();
            if (Shown is { } copy) aim = (copy.Rotation, way, past);
            else if (key) Enter(places.Beside(here, way), way);
            else return false;
            Look();
        }
        Safe.Raise(Changed);
        return true;
    }

    // An arrow key in a view: the neighbouring place there. A place that the view does not draw has its neighbours in the orbit's order.
    public bool Arrow(string view, int dx, int dy)
    {
        if (!InHand) return false;
        if (place is not { } here) Start();
        else
        {
            (bool drawn, int? to) = fields.TryGetValue(view, out StencilField? field) ? field.Beside(here, dx, dy, Takes) : default;
            if (!drawn) to = places.Beside(here, dx + dy > 0 ? 1 : -1);
            if (to is not { } next || next == here) return false;
            Keyed(); Go(next);
        }
        Safe.Raise(Changed);
        return true;
    }

    // A cell by its number or its name: its first place that the macro can take, and the same cell again its following one.
    public bool Cell(string text)
    {
        if (hand is not { } of || due != null) return false;
        string name = text.Trim();
        (int? cap, string? error) = CapNaming.Parse(name.Length > 0 && char.IsAsciiDigit(name[0]) ? "C" + name : name);
        int[] all = cap is { } cell ? places.Cell(cell).Where(at => of.Orbit is { } row ? places.Orbit(at) == row : Takes(at)).ToArray() : Array.Empty<int>();
        if (all.Length == 0) Why = error ?? $"This macro moves no piece of {CapNaming.Cell(cap!.Value)}.";
        else { int stands = place is { } here ? Array.IndexOf(all, here) : -1; Keyed(); Go(all[(stands + 1) % all.Length]); }
        Safe.Raise(Changed);
        return all.Length > 0;
    }

    // Lets the macro go: the copy that is shown is held till its turns are read, and the pointer is free. A drag that ends at a place
    // that the engine has not told of yet waits for it there, shows the copy and lets it go. One that ends at no place, or where no copy
    // lies, puts the macro back. A key or a press without a copy leaves it in hand and says why. It commits nothing.
    public bool LetGo(UserEvent by)
    {
        if (hand is not { } of || due != null) return false;
        bool ends = of.Drag && by.Kind != "key", beside = ends && pointer == null;
        if (!beside && place is { } here && (Shown != null || ends && aim != null))
        {
            if (Shown is { } copy) Hold(of, here, copy, by); else due = (by, null);
            Safe.Raise(Changed);
            return true;
        }
        string? why = beside ? null : place == null ? NoPlace : aim != null ? NotTold : Why ?? NoCopy;
        if (ends) Empty(why); else Why = why;
        Safe.Raise(Changed);
        return false;
    }

    // One frame of the window: at most one question, and only one that the hand's place or the copy that was let go needs. now is
    // the time in milliseconds. What it gives back is what the solver let go, for the window to send.
    public StencilPreview? Step(ISolveReader reader, long now)
    {
        if (due is { } release && now >= (release.Until ?? now + Patience)) { Empty(TooLate); Safe.Raise(Changed); return null; }
        if (due is { Until: null } fresh) due = (fresh.By, now + Patience);
        if (present is not { } at || now < again) return null;
        if (held is { } letting) return Read(letting, reader, at, now);
        if (hand is not { } of || ask is not { } question) return null;
        SolveAnswer<StencilPage> answer = reader.Read(StencilRequests.Places(of.Macro.Reference, question.Position, question.After, limit), at);
        // What changed under the reading leaves its answer.
        if (present != at || hand != of || ask != question) return null;
        if (answer is SolveTold<StencilPage> { Value: var page })
        {
            if (page.Pending) { again = now + Pace; return null; }
            Of(question.Position).Take(question.After, page); Look();
            if (due is { } waited) { if (Shown is { } copy) Hold(of, place!.Value, copy, waited.By); else if (aim == null) Empty(Why); }
        }
        else if (Refused(((SolveUntold<StencilPage>)answer).Reason, now) is { } why) { if (StencilRequests.Ends(why.Code) || due != null) Empty(why.Why); else (aim, ask, Why) = (null, null, why.Why); }
        else return null;
        Safe.Raise(Changed);
        return null;
    }

    private void Hold(Hand of, int here, StencilCopy copy, UserEvent by) { Empty(null); held = new(of, here, copy, by); }

    private StencilPreview? Read(Letting letting, ISolveReader reader, SolveMoment at, long now)
    {
        SolveAnswer<StencilLetters> answer = reader.Read(StencilRequests.Placed(letting.Of.Macro.Reference, letting.Copy.Rotation, letting.Copy.Turns, letting.Letters.Count), at);
        if (present != at || held != letting) return null;
        if (answer is SolveTold<StencilLetters> { Value: var part })
        {
            if (part.Pending) { again = now + Pace; return null; }
            letting.Letters.AddRange(part.Letters);
            if (part.Next != null) return null;
            Empty(null); Safe.Raise(Changed);
            return new(StencilRequests.Recipe(letting.Letters), letting.By);
        }
        if (Refused(((SolveUntold<StencilLetters>)answer).Reason, now) is { } why) { Empty(why.Why); Safe.Raise(Changed); }
        return null;
    }

    // Why the question has no answer, or null where it goes out again: the host is ahead of the window and the receipt of that change is
    // on its way, or the refusal passes. After any other one nothing is asked until the solver does something. The engine's own refusal
    // of an older version of the macro has the code of the first and its own sentence.
    private SolveRefusal? Refused(SolveRefusal why, long now)
    {
        if (!Passing(why)) return why;
        again = now + Pace;
        return null;
    }
    internal static bool Passing(SolveRefusal why) => why is { Code: SolveRequests.Stale, Why: SolveRequests.Changed } || StencilRequests.Passes(why.Code);

    private bool Takes(int position) => hand?.Orbits is not { } moved || places.Orbit(position) is { } orbit && moved.Contains(orbit);

    private void Start()
    {
        int? from = target() is { } named && Takes(named) ? named : (hand!.Orbit ?? hand.Orbits?.Order().Cast<int?>().FirstOrDefault()) is { } row && places.In(row) is { Count: > 0 } all ? all[0] : null;
        Keyed();
        if (from is { } at) Go(at); else Why = NoStart;
    }

    private void Keyed() => (keyed, parked, together) = (true, pointer, Array.Empty<int>());

    // To a place, at the copy that the solver last saw there, or at the first one.
    private void Go(int position) { Enter(position, 1); aim = Back(position); Look(); }
    private void Enter(int position, int way) => (place, Shown, Why, aim) = (position, null, null, Ends(way));
    private (int, int, Past) Back(int position) => chosen.TryGetValue(position, out int copy) ? (copy - 1, 1, Past.Stay) : Ends(1);
    private static (int, int, Past) Ends(int way) => (way > 0 ? -1 : StencilRequests.Rotations, way, Past.Stay);

    // Goes on to the copy that is looked for, as far as the engine has told. What it has not told is the next question.
    private void Look()
    {
        ask = null;
        while (aim is { } wanted)
        {
            int here = place!.Value; Told told = Of(here);
            if (told.Find(wanted.From, wanted.Way) is { } copy) { (Shown, aim, Why, chosen[here]) = (copy, null, null, copy.Rotation); return; }
            if (told.Unknown(wanted.From, wanted.Way) is { } after) { ask = (here, after < 0 ? null : after); return; }
            if (wanted.Past == Past.Stay) { (Shown, aim, Why) = (null, null, NoCopy); return; }
            int stands = together.Count > 1 ? Array.IndexOf(together.ToArray(), here) : -1;
            if (wanted.Past == Past.On) Enter(places.Beside(here, wanted.Way), wanted.Way);
            else if (stands >= 0) Enter(together[(stands + wanted.Way + together.Count) % together.Count], wanted.Way);
            else aim = Ends(wanted.Way);
        }
    }

    private bool Away()
    {
        if (hand == null || place == null) return false;
        (place, Shown, Why, aim, ask, together) = (null, null, null, null, null, Array.Empty<int>());
        Safe.Raise(Changed);
        return true;
    }

    private void Empty(string? why)
    {
        (hand, held, due, place, Shown, aim, ask, again, Why, together, keyed, parked) = (null, null, null, null, null, null, null, 0, why, Array.Empty<int>(), false, null);
        chosen.Clear(); known.Clear();
    }

    private Told Of(int position)
    {
        int at = known.FindIndex(one => one.Position == position); Told told = at < 0 ? new(position) : known[at];
        if (at >= 0) known.RemoveAt(at); else if (known.Count == Kept) known.RemoveAt(0);
        known.Add(told);
        return told;
    }

    // What the engine has told of one place: the copies in their order, and the stretches of rotations that it has answered for.
    private sealed class Told(int position)
    {
        private readonly List<StencilCopy> copies = new();
        private readonly List<(int From, int To)> answered = new();
        public int Position => position;

        public void Take(int? after, StencilPage page)
        {
            (int From, int To) told = ((after ?? -1) + 1, page.Next ?? StencilRequests.Rotations - 1);
            copies.RemoveAll(copy => copy.Rotation >= told.From && copy.Rotation <= told.To);
            copies.InsertRange(copies.Count(copy => copy.Rotation < told.From), page.Copies);
            // Stretches that touch become one.
            foreach ((int From, int To) one in answered.Where(one => one.From <= told.To + 1 && told.From <= one.To + 1).ToArray()) { answered.Remove(one); told = (Math.Min(one.From, told.From), Math.Max(one.To, told.To)); }
            answered.Add(told);
        }

        // The end, in that direction, of what is answered for from there on. Null: nothing is.
        private int? End(int from, int way)
        {
            foreach ((int first, int last) in answered) if (from + way >= first && from + way <= last) return way > 0 ? last : first;
            return null;
        }

        // The copy that comes first from there on, where every rotation up to it is answered for.
        public StencilCopy? Find(int from, int way) => End(from, way) is not { } end ? null
            : way > 0 ? copies.Find(copy => copy.Rotation > from && copy.Rotation <= end) : copies.FindLast(copy => copy.Rotation < from && copy.Rotation >= end);

        // The rotation behind which the engine has to be asked for that, -1 for the start, or null where it has told all. The
        // first question about a place is for its start: most places have fewer copies than a page.
        public int? Unknown(int from, int way)
        {
            if (answered.Count == 0) return -1;
            int at = (End(from, way) ?? from) + way;
            if (at is < 0 or >= StencilRequests.Rotations) return null;
            if (way > 0) return at - 1;
            int before = answered.Where(one => one.To < at).Select(one => one.To).DefaultIfEmpty(-1).Max();
            return Math.Max(before, at / StencilRequests.PageLimit * StencilRequests.PageLimit - 1);
        }

        // Which of the copies one is, as far as that is known.
        public string Which(int rotation)
        {
            int start = End(-1, 1) ?? -1, number = copies.Count(copy => copy.Rotation <= rotation);
            return start == StencilRequests.Rotations - 1 ? copies.Count == 1 ? "the only copy here" : $"copy {SolveMacroWords.Number(number)} of {SolveMacroWords.Number(copies.Count)} here"
                : rotation <= start ? $"copy {SolveMacroWords.Number(number)} here, {NotAll}" : $"a copy here, {NotAll}";
        }
    }

    private static readonly IReadOnlyDictionary<string, string> Roles = new Dictionary<string, string> { ["target"] = "the Target", ["buffer_a"] = "buffer A", ["buffer_b"] = "buffer B" };

    internal static string Holding(StencilCopy copy) => copy.Holds.Count == 0 ? "holds no role" : "holds " + string.Join(" and ", copy.Holds.Select(role => Roles[role]));

    // What the window says of the hand: the place, which copy, the roles that it holds and its turns. No word weighs one.
    public string Line
    {
        get
        {
            if (held is { } letting) return $"{letting.Of.Macro.Name} at {PlaceNames.Place(letting.Position)}: its turns are read for the preview";
            if (hand is not { } of || place is not { } here) return hand == null ? "" : $"{hand.Macro.Name} is in hand";
            string at = $"{of.Macro.Name} at {PlaceNames.Place(here)}: ";
            if (Shown is not { } copy) return at + (due != null ? NotKnown + ", and its preview waits for it" : aim != null ? NotKnown : "no copy");
            string pieces = copy.More ? $"moves more than the {SolveMacroWords.Number(copy.Moves.Count)} pieces that are drawn" : $"moves {SolveHistory.Counted(copy.Moves.Count, "piece")} of this orbit";
            return at + string.Join(" · ", Of(here).Which(copy.Rotation), Holding(copy), SolveHistory.Counted(copy.Turns, "turn"), pieces);
        }
    }
}
