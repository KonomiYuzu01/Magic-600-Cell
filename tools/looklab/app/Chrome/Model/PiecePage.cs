using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// The round of the ADR changes, P5 (ADR-D01.24, revision 7): the page of a piece. Where it is, where it belongs and how it is
// turned come from the host's answer about the picture that is shown (PiecePlaces); each step that moved it, and what of the
// solver's holds or moves it, from the reading solve.piece (renderer/bridge/host/src/readings/piece.rs). The order of every list
// is the host's: nothing here sorts, counts or marks a macro. This file sends nothing, draws nothing and calls no host.

// One list of the page. Waits: the host still works it out, so it says nothing yet. Items null: it is not given, as the filters
// and the macros with Jumble on. Earlier: the items are of the state before the last change and wait to be read again.
public sealed record PieceList<T>(bool Waits, IReadOnlyList<T>? Items, bool Earlier = false)
{
    // What stands in place of the items or beside them, or null. An empty list is "none" only where the host says so of now.
    public string? Note => Waits ? PiecePage.NotYet : Items == null ? PiecePage.NotGiven : Earlier ? SolveRail.EarlierState : Items.Count == 0 ? PiecePage.None : null;

    // This list after a change. One that had something keeps it with its mark; "none" and "not given" may be untrue by now.
    internal PieceList<T> Older() => Items is { Count: > 0 } ? this with { Earlier = true } : new(true, null);
    // The answer in this one's place. A list that is not ready leaves the older one, with its mark.
    internal PieceList<T> With(PieceList<T> answer) => answer.Waits && Items is { Count: > 0 } ? this with { Earlier = true } : answer;
}

// One step that moved the piece, or turned it in its place, by the number of its action (an entry of History). From and To are
// places, null where the piece stood on none.
public sealed record PieceStep(long Step, int? From, int? To)
{
    public bool InPlace => From != null && From == To;
    public string Words => InPlace ? $"turned at {At(To)}" : $"{At(From)} \u2192 {At(To)}";
    // What shows it: the argument of history.show.
    public string Argument => SolveHistory.Of(Step);
    private static string At(int? place) => place is { } at ? PlaceNames.Place(at) : PinnedCards.OffLattice;
}

// A macro whose word moves the piece where it stands now. The page says no more of it: not how well it fits, for nobody asked.
public sealed record PieceMacro(string Record, long Version) { public string Name => PieceRequests.Bare(Record); }

// One answer of solve.piece. Next is the step that the next page goes on before, or null on the last one.
public sealed record PiecePart(int Piece, PieceList<PieceStep> Steps, long? Next, PieceList<string> Filters, PieceList<string> Groups, PieceList<PieceMacro> Macros)
{
    public bool Waits => Steps.Waits || Filters.Waits || Groups.Waits || Macros.Waits;
}

public static class PieceRequests
{
    public const int PageSize = 50;
    private static readonly string[] Lists = ["steps", "filters", "groups", "macros"];

    // A record's name without what kind it is: "set/ring" is ring.
    public static string Bare(string record) => record[(record.IndexOf('/') + 1)..];

    public static SolveRequest<PiecePart> Page(int piece, long? before, int limit = PageSize)
    {
        static string N(long? number) => number?.ToString(CultureInfo.InvariantCulture) ?? "null";
        return new($"{{\"read\":\"solve.piece\",\"piece\":{N(piece)},\"before\":{N(before)},\"limit\":{N(limit)}}}", root =>
        {
            JsonElement value = root.GetProperty("value");
            string[] pending = value.GetProperty("pending").EnumerateArray().Select(name => name.GetString()!).ToArray();
            if (value.GetProperty("piece").GetInt32() != piece || pending.Except(Lists).Any()) throw J.Error("piece", "the page is of another piece or form");
            PieceList<T> List<T>(string name, Func<JsonElement, T> one)
            {
                JsonElement list = value.GetProperty(name); T[]? items = list.ValueKind == JsonValueKind.Null ? null : list.EnumerateArray().Select(one).ToArray();
                if (!pending.Contains(name)) return new(false, items);
                return items is { Length: 0 } ? new(true, null) : throw J.Error(name, "a list that is not ready has something in it");
            }
            static int? Place(JsonElement of, string field) => of.GetProperty(field) is { ValueKind: not JsonValueKind.Null } place ? place.GetInt32() : null;
            PieceList<PieceStep> steps = List("steps", step => new PieceStep(step.GetProperty("step").GetInt64(), Place(step, "from"), Place(step, "to")));
            long? last = before, next = value.GetProperty("next") is { ValueKind: not JsonValueKind.Null } more ? more.GetInt64() : null;
            foreach (PieceStep step in steps.Items ?? [])
            {
                if (step.Step >= last) throw J.Error("steps", "a step stands twice or out of its order");
                last = step.Step;
            }
            if (next != null && (steps.Items is not { Count: > 0 } || next != last)) throw J.Error("next", "the cursor is not the last step");
            return new PiecePart(piece, steps, next, List("filters", name => name.GetString()!), List("groups", name => name.GetString()!),
                List("macros", macro => new PieceMacro(macro.GetProperty("record").GetString()!, macro.GetProperty("version").GetInt64())));
        });
    }
}

// What the pages take from the window: the place of a piece in the picture that is shown, whether the host refused to say it, and
// the place that a slot is of (StripPlaces.Position), which is null while the model's tables are read.
public sealed record PieceSight(Func<int, PiecePlace?> At, Func<int, bool> Refused, Func<int, int?> PositionOf);

// What an act without a name means: the place, and the piece, that the page of the choice is about. What a layer takes is the place
// only where the page stays with it. PiecePages.Meant alone makes it, so a row, a button and the page never speak of two places.
public readonly record struct PieceMeant(int? Place, int? Piece, bool Stays)
{
    public LockHolds What => Stays ? LockHolds.Place(Place!.Value) : Piece is { } piece ? LockHolds.Piece(piece) : LockHolds.None;
}

// One page. It follows its piece, or stays with a place and shows the piece that stands there. A place and a piece are never taken
// for one another: who stands at a place is asked, and until the host has said it nobody does.
public sealed class PiecePage
{
    public const string NotYet = "not known yet", NotGiven = "not given", None = "none";
    public const string SamePage = "that page is pinned already", ReadsAgain = "the page is being read again";
    // How many steps of the window pass before the host is asked again for what it still works out.
    public const int Rest = 6;

    private readonly PieceSight sight;
    // The place whose piece is asked for: the one that the page stays with, or, once, the one that the solver chose alone.
    private int? seeks;
    // Whether somebody known stands at the place, where the host answered: with Jumble on it knows of nobody.
    private bool nobody;
    // The rows of the present state that are in, and the step that the next page goes on before.
    private readonly List<PieceStep> making = new();
    private long? cursor;
    // steps: a page of them is to be read. rows: how many the solver had, which come back before the older ones go.
    private bool steps = true, rest = true;
    private int rows, waited, tries, changes;
    // The first engine revision whose picture shows the present state: a place of an older picture is of the state before.
    private ulong since;

    internal PiecePage(PieceSight sight, int? piece, int? place) { this.sight = sight; Piece = piece; if (piece == null) seeks = place; }

    // The piece that the page is of, or null while nobody has said who stands at the place.
    public int? Piece { get; private set; }
    // The place that the page stays with, or null where it follows its piece.
    public int? Place { get; private set; }
    public bool Stays => Place != null;
    public PieceList<PieceStep> Steps { get; private set; } = new(true, null);
    public PieceList<string> Filters { get; private set; } = new(true, null);
    public PieceList<string> Groups { get; private set; } = new(true, null);
    public PieceList<PieceMacro> Macros { get; private set; } = new(true, null);
    // Why the host gave no page.
    public SolveRefusal? Untold { get; private set; }
    // Whether older steps follow the ones that are shown.
    public bool Goes => Steps is { Earlier: false, Waits: false } && cursor != null;
    public string? Id => Place is { } place ? "place-" + Text(place) : Piece is { } piece ? "piece-" + Text(piece) : null;

    public string Title => Place is { } place ? PlaceNames.Place(place) : Piece is { } piece ? PlaceNames.Piece(piece) : seeks is { } at ? PlaceNames.Place(at) : NotYet;
    // The first line says which of the two the page does.
    public string Head => Stays ? $"Stays at {Title}" : $"Follows {Title}";

    // Where the piece is in the picture, or null while that is not known. A place of the picture before the last change is none.
    private PiecePlace? Stands => Piece is { } piece && sight.At(piece) is { } at && at.Revision >= since ? at : null;
    internal int? Position => Stands is { Slots: [var slot, ..] } ? sight.PositionOf(slot) : null;
    // A page that stays is about its place, wherever the piece has gone that stood there. One that follows is about the place where its
    // piece is now, and until somebody is known to stand at the place that was chosen alone, about that one. drawn: see PiecePages.Meant.
    internal PieceMeant Meant((int Piece, int Place, ulong Revision)? drawn) =>
        new(Place ?? (Piece is not { } piece ? seeks : Position ?? (drawn is { } seen && seen.Piece == piece && seen.Revision >= since ? seen.Place : null)), Piece, Stays);

    // What stands for a value that nothing has said: the host knows it not, or its answer is on the way.
    private string Unknown => nobody || Piece is { } asked && sight.Refused(asked) ? SolveRail.NotKnown : NotYet;

    // Where it is, where it belongs and how it is turned. A value that is not known says so and is no value.
    public IReadOnlyList<CardField> Fields()
    {
        CardField Field(string label, string? value) => new(label, value ?? Unknown, value != null);
        PiecePlace? at = Stands; int? position = Position;
        return
        [
            Field("Piece", Piece is { } piece ? PlaceNames.Piece(piece) : null),
            Field("Place", at is { Lattice: false } ? PinnedCards.OffLattice : position is { } here ? PlaceNames.Place(here) : null),
            // The place that is a piece's home has the piece's number.
            Field("Home", Piece is { } own ? PlaceNames.Place(own) : null),
            Field("Turned", at == null ? null : !at.Lattice ? PinnedCards.OffLattice : at.Home ? "no" : position == null ? null : (position == Piece ? "in its place: " : "") + Turned(at)),
        ];
    }

    // Each sticker by its cell at home and the cell where it is now.
    private static string Turned(PiecePlace at) => string.Join(" ", at.Stickers.Zip(at.Slots!, (home, now) => $"{CapNaming.Cell(PiecePlace.CellOf(home))}\u2192{CapNaming.Cell(PiecePlace.CellOf(now))}"));

    // Stays with the place where the piece is now, or follows the piece that stands there now. Null, or why not.
    internal string? WhyNot => Stays ? Piece == null ? Unknown : null : Stands is { Lattice: false } ? PinnedCards.OffLattice : Position == null ? Unknown : null;
    internal string Other => Stays ? "piece-" + Text(Piece!.Value) : "place-" + Text(Position!.Value);
    internal void Turn() => Place = Stays ? null : Position;

    // The solver came to the last row.
    internal void More() { if (Goes) steps = true; }

    // A record of the solver changed and the puzzle did not: what holds the piece and what moves it is asked for again. Its steps stand.
    internal void Again()
    {
        if (Untold != null) { Change(false, since); return; }
        (Filters, Groups, Macros, rest, waited) = (Filters.Older(), Groups.Older(), Macros.Older(), true, 0); changes++;
    }

    internal PiecePage Copy() => new(sight, Piece, seeks) { Place = Place, since = since };

    internal static string Text(int number) => number.ToString(CultureInfo.InvariantCulture);

    // The solve changed. What a followed piece had stands with its mark until it is read again. Who stands at a kept place is not
    // known any more, so nothing of the piece that stood there is shown in its place.
    internal void Change(bool moved, ulong revision)
    {
        if (moved) since = revision;
        if (moved && Place is { } place) (Piece, seeks) = (null, place);
        if (seeks != null) (Steps, Filters, Groups, Macros) = (new(true, null), new(true, null), new(true, null), new(true, null));
        else (Steps, Filters, Groups, Macros) = (Steps.Older(), Filters.Older(), Groups.Older(), Macros.Older());
        (rows, tries) = (Steps.Items?.Count ?? 0, 0);
        changes++; making.Clear();
        (cursor, steps, rest, waited, nobody, Untold) = (null, true, true, 0, false, null);
    }

    internal bool Wants => seeks != null && !nobody || Piece != null && Untold == null && (steps || rest);

    // At most one question to the host. Whether there is something else to show.
    internal bool Step(ISolveReader host, SolveMoment at)
    {
        if (!Wants || waited > 0 && --waited > 0) return false;
        if (seeks is { } place) return Seek(host, at, place);
        long? from = cursor; bool wants = steps; int before = changes;
        SolveAnswer<PiecePart> answer = host.Read(wants ? PieceRequests.Page(Piece!.Value, from) : PieceRequests.Page(Piece!.Value, null, 1), at);
        // The question may have ended a key that changed the solve: the answer is of the state before.
        if (changes != before) return true;
        if (answer is not SolveTold<PiecePart> { Value: var part }) return Fail(((SolveUntold<PiecePart>)answer).Reason);
        (tries, rest) = (0, part.Waits);
        if (rest) waited = Rest;
        (Filters, Groups, Macros) = (Filters.With(part.Filters), Groups.With(part.Groups), Macros.With(part.Macros));
        if (wants) Land(part);
        return true;
    }

    private void Land(PiecePart part)
    {
        if (part.Steps.Items is not { } more)
        {
            // The host works them out anew: what is in goes on from where it was. Or it cannot, and then nothing is in.
            if (!part.Steps.Waits) (cursor, steps) = (null, false);
            if (!part.Steps.Waits || making.Count == 0) Steps = Steps.With(part.Steps);
            return;
        }
        making.AddRange(more); cursor = part.Next;
        // The solver had come further down before the change: the older rows stand until as many are in again.
        steps = cursor != null && making.Count < rows;
        if (!steps) (Steps, rows) = (new(false, making.ToArray()), 0);
    }

    private bool Seek(ISolveReader host, SolveMoment at, int place)
    {
        // The places have no names yet: the window still reads the model's tables.
        if (PlaceNames.Known(place) == null) return false;
        int before = changes;
        SolveAnswer<Tuple<Found?>> answer = host.Read(Found.Asked(PlaceNames.Place(place)), at);
        if (changes != before) return true;
        switch (answer)
        {
            case SolveTold<Tuple<Found?>> { Value.Item1: null }: waited = Rest; return false;
            case SolveTold<Tuple<Found?>> { Value.Item1: { Kind: "position" } found } when found.Id == place:
                nobody = found.Holds == null;
                if (found.Holds is { } piece) (Piece, seeks) = (piece, null);
                return true;
            case SolveUntold<Tuple<Found?>> { Reason: var why }: return Fail(why);
            default: return Fail(new SolveRefusal(SolveRequests.Unread, SessionFeed.Unreadable));
        }
    }

    // A reading that the solve has outrun begins again, and is told after a few times.
    private bool Fail(SolveRefusal why)
    {
        int so = tries + 1;
        if (why.Code == SolveRequests.Stale && so < SolveList.Tries) { Change(false, since); tries = so; return true; }
        (Steps, Filters, Groups, Macros) = (new(false, null), new(false, null), new(false, null), new(false, null));
        (Untold, steps, rest) = (why, false, false);
        if (seeks != null) nobody = true;
        return true;
    }
}

// The pages of the open solve: the one of the chosen piece, which is the first tab and changes with the choice, and those that the
// solver pinned, in the order in which they did. One stored state can stand beside the present values. Another solve ends them all;
// how many may be pinned is the solver's setting and stays.
public sealed class PiecePages(ISolveReader host, PieceSight sight)
{
    public const int DefaultCap = PinnedCards.SolveCap, MinCap = PinnedCards.MinCap, MaxCap = PinnedCards.MaxCap;
    public const string ChooseFirst = "choose a piece first";

    private readonly List<PiecePage> pinned = new();
    private SolveMoment? present;
    private ulong revision;
    // The place that the solver chose alone, until the puzzle turns: chosen again it is the same choice.
    private int? alone;
    // The stored state: the values of each page that was there, by its piece and by its place.
    private Dictionary<string, IReadOnlyList<CardField>>? reference;

    public event Action? Changed;
    public int Cap { get; private set; } = DefaultCap;
    public PiecePage? Chosen { get; private set; }
    public IReadOnlyList<PiecePage> Pinned => pinned;
    // The tab in front.
    public PiecePage? Front { get; private set; }
    public IReadOnlyList<PiecePage> Tabs => Chosen is { } chosen ? [chosen, .. pinned] : pinned.ToArray();
    public bool HasReference => reference != null;
    // Which place and which piece a row or a button without a name means: those of the page of the choice, and nobody else says it.
    // drawn: where the frame draws the selected piece, which is known before the host has said where the piece is.
    public PieceMeant Meant((int Piece, int Place, ulong Revision)? drawn = null) => Chosen?.Meant(drawn) ?? default;
    // What a group is saved from: the pieces of all pages, or their places where the one in front stays with a place.
    public (bool Places, IReadOnlyList<int> Members) Group => Front?.Stays == true ? (true, Tabs.Select(page => page.Place).OfType<int>().Distinct().ToArray()) : (false, Tabs.Where(page => !page.Stays).Select(page => page.Piece).OfType<int>().Distinct().ToArray());
    // The pieces whose places the window asks for (PiecePlaces.Follow).
    public IEnumerable<int> Wanted => Tabs.Select(page => page.Piece).OfType<int>().Distinct();

    // What the solver chose: a piece, and where it is known the place; a place alone, whose piece is then asked for; or nothing.
    public void Choose(int? piece, int? place)
    {
        if (piece == null && place == null)
        {
            if (Chosen == null) return;
            if (Front == Chosen) Front = pinned.FirstOrDefault();
            (Chosen, alone) = (null, null);
        }
        // The same choice again leaves the page as the solver has it.
        else if (Chosen != null && (piece != null ? Chosen.Piece == piece : alone == place)) { if (Front == Chosen) return; Front = Chosen; }
        else (Front, alone) = (Chosen = New(piece, place), piece == null ? place : null);
        Safe.Raise(Changed);
    }

    private PiecePage New(int? piece, int? place) { var page = new PiecePage(sight, piece, place); page.Change(true, revision); return page; }

    public void Show(PiecePage page) { if (Front == page || !Tabs.Contains(page)) return; Front = page; Safe.Raise(Changed); }

    // Whether a pinned page is of the same piece or place, and does the same with it.
    public bool IsPinned(PiecePage page) => page.Id is { } id && pinned.Any(one => one.Id == id);

    // Each returns null when done, or why not. A pinned page is one of its own, so the chosen one goes on with the choice.
    public string? Pin(PiecePage? page)
    {
        if (page?.Id == null) return page == null ? ChooseFirst : PiecePage.NotYet;
        if (IsPinned(page)) return PiecePage.SamePage;
        if (pinned.Count >= Cap) return pinned.Count >= MaxCap ? $"{MaxCap} pages are pinned, and more do not fit; let one go first" : $"{SolveHistory.Counted(Cap, "page")} may be pinned; let one go or allow more";
        PiecePage kept = page.Copy(); kept.Change(false, revision);
        pinned.Add(kept); Safe.Raise(Changed);
        return null;
    }

    // The page of a piece that is named, also of one that is not the chosen one.
    public string? Pin(int piece) => Pin(Tabs.FirstOrDefault(page => !page.Stays && page.Piece == piece) ?? New(piece, null));

    // Lets a pinned page go, by itself or by the chosen page of the same piece.
    public bool LetGo(PiecePage page)
    {
        int at = pinned.Contains(page) ? pinned.IndexOf(page) : page.Id is { } id ? pinned.FindIndex(one => one.Id == id) : -1;
        if (at < 0) return false;
        PiecePage gone = pinned[at]; pinned.RemoveAt(at);
        if (Front == gone) Front = at < pinned.Count ? pinned[at] : pinned.LastOrDefault() ?? Chosen;
        Safe.Raise(Changed);
        return true;
    }

    // Fewer than are pinned lets none go: it only stops new ones.
    public string? SetCap(int cap)
    {
        if (cap is < MinCap or > MaxCap) return $"from {MinCap} to {MaxCap} pages can be pinned";
        if (cap != Cap) { Cap = cap; Safe.Raise(Changed); }
        return null;
    }

    // Follow the piece, or stay with the place where it is now.
    public string? Turn(PiecePage page)
    {
        if (page.WhyNot is { } why) return why;
        if (pinned.Contains(page) && pinned.Any(one => one != page && one.Id == page.Other)) return PiecePage.SamePage;
        page.Turn(); Safe.Raise(Changed);
        return null;
    }

    public void More(PiecePage page) => page.More();

    // The row that shows a step of the page in the third pane, or why none does: a step of the state before may be gone.
    public (string Row, string Argument)? Open(PiecePage page, PieceStep step, out string? why)
    {
        why = page.Steps is { Earlier: false } list && list.Items?.Contains(step) == true ? null : PiecePage.ReadsAgain;
        return why == null ? (SolveHistory.ShowRow, step.Argument) : null;
    }

    // The present values of all pages are the stored state from now on, in place of the one before. A page whose values are not
    // known now has none in it.
    public string? SetReference()
    {
        var kept = new Dictionary<string, IReadOnlyList<CardField>>();
        foreach (PiecePage page in Tabs)
        {
            IReadOnlyList<CardField> fields = page.Fields();
            if (fields.Any(field => !field.Known)) continue;
            kept["piece-" + PiecePage.Text(page.Piece!.Value)] = fields;
            if (page.Position is { } place) kept["place-" + PiecePage.Text(place)] = fields;
        }
        if (kept.Count == 0) return Tabs.Count == 0 ? ChooseFirst : PiecePage.NotYet;
        reference = kept; Safe.Raise(Changed);
        return null;
    }

    public void ClearReference() { if (reference == null) return; reference = null; Safe.Raise(Changed); }

    // The values of a page, each beside the stored one. A stored state without the page has "-" there, which differs from nothing.
    public IReadOnlyList<CardRow> Rows(PiecePage page)
    {
        IReadOnlyList<CardField>? was = page.Id is { } id ? reference?.GetValueOrDefault(id) : null;
        return page.Fields().Select((field, at) => new CardRow(field.Label, field.Value, reference == null ? null : was?[at].Value ?? "-", was != null && field.Known && was[at].Value != field.Value)).ToArray();
    }

    // The rows that may change a filter, a group or a macro, which the page names.
    private static bool Records(string? row) => row?.Split('.')[0] is "filter" or "set" or "block" or "macro" or "desk";

    // A receipt says where the solve stands. What changed nothing leaves the pages.
    public void Take(CommandReceipt receipt)
    {
        SolveMoment? was = present, now = receipt.Moment;
        if (now != null && now == was)
        {
            if (receipt.Outcome is not (CommandOutcome.Committed or CommandOutcome.Unknown) || !Records(receipt.Row) || Tabs.Count == 0) return;
            foreach (PiecePage page in Tabs) page.Again();
            Safe.Raise(Changed);
            return;
        }
        present = now;
        if (now == null || now.Opening != was?.Opening) { Empty(); revision = receipt.EngineRevision; }
        else
        {
            bool moved = (now.Epoch, now.Identity, now.Mode, now.State, now.Digest) != (was.Epoch, was.Identity, was.Mode, was.State, was.Digest);
            if (moved) (revision, alone) = (receipt.EngineRevision, null);
            foreach (PiecePage page in Tabs) page.Change(moved, revision);
        }
        Safe.Raise(Changed);
    }

    public void Close() { present = null; Empty(); Safe.Raise(Changed); }
    private void Empty() { pinned.Clear(); (Chosen, Front, reference, alone) = (null, null, null, null); }

    // The picture has other places of the pieces, or the tables are read: what the pages say of them may be another.
    public void Placed() { if (Tabs.Count > 0) Safe.Raise(Changed); }

    // Once a frame, after it was drawn: at most one reading, for the tab in front, and none while the part is out of sight (seen), a
    // turn moves or a key is on its way (waits).
    public void Step(bool seen, bool waits)
    {
        if (!seen || waits || present is not { } at || Front is not { } page) return;
        if (page.Step(host, at)) Safe.Raise(Changed);
    }
}
