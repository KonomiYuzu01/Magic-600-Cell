using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text.Json;

namespace Magic600.Chrome;

// K2 gap package 8: what the relation strip draws and what a press on it comes to. The sample and the open solve each give a
// source; the drawing (RelationStrip) is one. This file draws nothing and calls no host.
public interface IStripSource
{
    event Action? Changed;
    // The sample, or null for an open solve. Only the sample has the six cells of its demo state, and its setup slot.
    SolvingDemo? Sample => null;
    IReadOnlyList<StripCell> Cells();
    IReadOnlyList<TupleProblem> Problems();
    // One line over the cells: from when they are, or why there are none. Again: whether the Target can be named again there.
    string? Note => null;
    bool Again => false;
    void NameAgain() { }
    // The item that the solver pressed, which the views stress, and what an item says on hover.
    string? Pressed => null;
    void Press(string slot) { }
    string Tip(string slot) => "";
    ISetupSource? Setup => null;
    IStripRoles? Roles => null;
    IStripNext? Bookmark => null;
}

// Next at the strip's end: the piece that the solver keeps for afterwards. KeepsNext: whether the host says anything of it.
public interface IStripNext
{
    bool KeepsNext { get; }
    StripNext? Next { get; }
    string NextWords { get; }
    PressQuestion? Question { get; }
    void KeepNext();
    void ActivateNext();
    void AnswerNext(bool yes);
    void ClearNext();
}

// What the solver chose last: a piece and the place where it stands, or a place of the opened orbit's page alone. Stands: whether
// it is still the chosen one.
public sealed record StripChoice(int? Piece, int? Position, Func<bool> Stands);

// K2 (the owner, 31 December 2026, Q4.2): the Target and the two buffers of the open solve are named where they stand
// (RoleEntry). The program chooses none: a name comes from a press on "Use chosen" or from what the solver types.
public interface IStripRoles
{
    static bool Is(string slot) => slot is "target" or "buffer_a" or "buffer_b";
    void Use(string slot);
    void TypeName(string slot, string name);
    NameChoices Names(string slot, string typed);
    void Swap();
    void Clear();
    // Why none can be named now, or null.
    string? NoRole => null;
}

// The demo session behind the strip.
public sealed class SampleStrip(SolvingDemo demo) : IStripSource
{
    public event Action? Changed { add => demo.Changed += value; remove => demo.Changed -= value; }
    public SolvingDemo? Sample => demo;
    public IReadOnlyList<StripCell> Cells() => demo.State.Cells();
    public IReadOnlyList<TupleProblem> Problems() => demo.State.Problems();
}

// The ways under the Target of an open solve (SetupWaysView).
public interface ISetupSource
{
    // Whether the solver pressed for ways in this solve: from then on the list has its room, whatever is in it.
    bool Opened { get; }
    StripWays? Ways { get; }
    // What the list is for, and why there is none.
    string? Head { get; }
    string? Reason { get; }
    // Why no way can be used now, or null, and why none can be looked for.
    string? NoUse { get; }
    string? NoSearch => null;
    void Search(string named);
    void Preview(StripWay way);
    void Use(StripWay way);
}

// A position that the solver named and the piece that sits in it: null where the host does not know it.
public sealed record StripPlace(int Position, int? Piece);
// Current: whether the Target was named for the puzzle as it is now.
public sealed record StripTarget(StripPlace Place, int Wanted, int? WantedAt, bool Current);
// The round of the ADR changes, P5 (ADR-D01.63): Next, the piece that the solver keeps for afterwards, with the place where they
// want it, its orbit and where it is now. Version is the record's, which the rows name.
public sealed record StripNext(int Piece, int Destination, int? Orbit, int? At, long Version)
{
    public string Bookmark => $"{{\"bookmark\":{{\"record\":\"solving/next\",\"version\":{Version.ToString(CultureInfo.InvariantCulture)}}}}}";
}

// Keeps: whether the host says anything of Next. One that does not has no rows for it either.
public sealed record StripRoles(int? Orbit, StripTarget? Target, StripPlace? A, StripPlace? B, StripNext? Next = null, bool Keeps = false);

// A way as the host gave it: its row, which goes back unchanged, and its turns.
public sealed record StripWay(string Row, IReadOnlyList<int> Word)
{
    public string Text => Word.Count == 0 ? "no turns" : string.Join(" ", Word.Select(turn => turn.ToString(CultureInfo.InvariantCulture)));
}

// The host's list, in its order: the position and the buffers that it is for, and what it covers. Why: there is no list.
public sealed record StripWays(int Position, IReadOnlyList<int> Buffers, IReadOnlyList<StripWay> Ways, string Covers, string? Why)
{
    public bool Same(StripWays? other) => other != null && Position == other.Position && Covers == other.Covers && Ways.Select(way => way.Row).SequenceEqual(other.Ways.Select(way => way.Row));
}

public static class SolveStripRequests
{
    public static readonly SolveRequest<StripRoles> Roles = new("""{"read":"solve.roles"}""", root =>
    {
        JsonElement value = root.GetProperty("value"), buffers = value.GetProperty("buffers"), target = value.GetProperty("target");
        static StripPlace? Place(JsonElement of) => of.ValueKind == JsonValueKind.Null ? null : new(of.GetProperty("position").GetInt32(), Known(of, "occupant"));
        static int? Known(JsonElement of, string field) => of.GetProperty(field) is { ValueKind: not JsonValueKind.Null } number ? number.GetInt32() : null;
        return new StripRoles(Known(value, "orbit"), Place(target) is { } place ? new(place, target.GetProperty("wanted").GetInt32(), Known(target, "wanted_at"), target.GetProperty("current").GetBoolean()) : null,
            Place(buffers.GetProperty("a")), Place(buffers.GetProperty("b")), value.TryGetProperty("next", out JsonElement next) && next.ValueKind != JsonValueKind.Null
                ? new(next.GetProperty("piece").GetInt32(), next.GetProperty("destination").GetInt32(), Known(next, "orbit"), Known(next, "at"), next.GetProperty("version").GetInt64()) : null, next.ValueKind != JsonValueKind.Undefined);
    });

    // named: "target" or "wanted", as in the row of the search.
    public static SolveRequest<StripWays> Ways(string named) => new($"{{\"read\":\"setup.rows\",\"for\":\"{named}\"}}", root =>
    {
        JsonElement value = root.GetProperty("value");
        if (value.TryGetProperty("why", out JsonElement why)) return new StripWays(-1, [], [], "", RowWords.Plain(why.GetString()) ?? throw J.Error("why", "a reason is missing"));
        static int[] Numbers(JsonElement of) => of.EnumerateArray().Select(number => number.GetInt32()).ToArray();
        JsonElement table = value.GetProperty("table");
        StripWay[] ways = value.GetProperty("rows").EnumerateArray().Select(row => new StripWay(row.GetProperty("row").GetRawText(), Numbers(row.GetProperty("word")))
            is var way && way.Word.Count == row.GetProperty("letters").GetInt32() ? way : throw J.Error("letters", "a way has another length than its word")).ToArray();
        if (ways.Length != value.GetProperty("count").GetInt32() || ways.DistinctBy(way => way.Row).Count() != ways.Length) throw J.Error("rows", "a way is missing or stands twice");
        return new StripWays(value.GetProperty("position").GetInt32(), Numbers(table.GetProperty("buffers")), ways, table.GetProperty("covers").GetString()!, null);
    });
}

// The orbit of each position and the slots that show it, from the model's own tables, read once.
public sealed class StripPlaces
{
    private readonly int[] pieces, orbits = new int[CorePlaces.Pieces], lowest = new int[CorePlaces.Pieces];
    private readonly Dictionary<int, IReadOnlyList<int>> slots = new();
    // For each slot that is the first of its place the place's orbit, or None; Later for every other slot. The search of a name runs
    // over it at each key (PlaceNames.Beginning), so it is made here, once and off the window's thread.
    public const sbyte None = -1, Later = -2;
    private readonly sbyte[] firsts;
    public ReadOnlySpan<sbyte> Firsts => firsts;
    public CorePlaces Core { get; }

    private StripPlaces(CorePlaces core, int[] pieces)
    {
        (Core, this.pieces) = (core, pieces);
        Array.Fill(orbits, -1); Array.Fill(lowest, -1);
        for (int slot = pieces.Length - 1; slot >= 0; slot--) lowest[pieces[slot]] = slot;
        for (int orbit = 0; orbit < core.Orbits; orbit++) for (int at = 0; at < core.PiecesOf(orbit); at++) orbits[pieces[core.Slot(orbit, at)!.Value]] = orbit;
        firsts = new sbyte[pieces.Length];
        for (int slot = 0; slot < pieces.Length; slot++) firsts[slot] = lowest[pieces[slot]] == slot ? (sbyte)orbits[pieces[slot]] : Later;
    }

    // CorePlaces checks the folder's files against the manifest.
    public static StripPlaces Load(string folder) =>
        new(CorePlaces.Load(folder), MemoryMarshal.Cast<byte, int>(File.ReadAllBytes(Path.Combine(folder, "slot_piece.u32"))).ToArray());

    // The position that a slot is of.
    public int? Position(int slot) => slot >= 0 && slot < pieces.Length ? pieces[slot] : null;
    public int? Orbit(int position) => position >= 0 && position < orbits.Length && orbits[position] is >= 0 and var orbit ? orbit : null;
    public IEnumerable<int> Positions(int orbit) => Enumerable.Range(0, Core.PiecesOf(orbit)).Select(at => pieces[Core.Slot(orbit, at)!.Value]);
    // The first slot that shows it, which gives the place its name (PlaceNames).
    public int? Lowest(int position) => position >= 0 && position < lowest.Length && lowest[position] is >= 0 and var slot ? slot : null;
    public IReadOnlyList<int> Slots(int position) => slots.TryGetValue(position, out var known) ? known
        : slots[position] = Enumerable.Range(0, pieces.Length).Where(slot => pieces[slot] == position).ToArray();
}

// The strip of the open solve: the Target, the wanted piece and the two buffers as the host tells them (solve.roles), and the
// ways of the last search that the solver pressed. After a change the places stand as the earlier state's until the next
// reading. It names what is where and no step that would follow, corrects no role, and asks for nothing without a press.
public sealed class SolveStrip(IRailHost host, Func<int, int?> orbitOf) : IStripSource, ISetupSource, IStripRoles, IStripNext
{
    public const string TargetRow = "target.current.set", BufferRow = "buffer.assign", PreviewRow = "operation.preview", ToTarget = "target", ToWanted = "wanted";
    /// <summary>Where a typed search goes: to the Target without a word or with its own, to the wanted piece's place with
    /// "wanted", and nowhere with any other word.</summary>
    public static string? Way(string? argument) => argument is null or ToTarget ? ToTarget : argument == ToWanted ? ToWanted : null;
    public const string NotNamed = "not named", Before = "Target: named in an earlier state", PressAgain = "Press again for the ways.", Turned = "The puzzle changed. " + PressAgain;
    // K2 task M3: what a typed role takes, and what the keys say that would step to the next place of a list: the window has no
    // such step, because it names no place for the solver.
    public const string OneName = "it takes one name, " + Found.Form, RoleAndPlace = "it takes A or B and a place @O##.C##.abc", PickOne = "pick a piece, or type a name",
        ChooseOne = "open the orbit on the rail and choose a position there, or type A or B and the place's name", StillReads = "the name before it is still being read; press again";
    public const string ChooseFirst = "choose a piece in a view or a place on the orbit's page first", OffLattice = "the chosen piece is off the lattice, so it stands at no place",
        BothFirst = "name both buffers first", NoneNamed = "nothing is named", OrbitFirst = "work in an orbit first: press it on the rail";
    // The role of buffer.assign that exchanges the two (roles.rs).
    public const string SwapRole = "swap";
    // The host's own sentences (setups.rs), said before the press where the draft and the mode show them.
    public const string EmptyCore = "put your macro into the act first", WaysOff = "the ways to a place need Jumble off";
    private const string OnALine = "press Use on one of the ways under the Target";
    public const string KeepRow = "target.next.set", ActivateRow = "target.next.activate", ClearNextRow = "target.next.clear", NoNext = "no Next is kept";

    private readonly SolveOne<StripRoles> roles = new(SolveStripRequests.Roles);
    private readonly SolveOne<SolvePhases> draft = new(SolveRequests.Phases);
    private SolveOne<StripWays>? ways;
    private SolveMoment? present;
    // The place that the last search was for, and why the host refused it or why its list went.
    private string named = ToTarget;
    private string? refused;
    // Whether the shown roles are still the named ones: a turn moves pieces, and no position.
    private bool placed;

    // The role whose name the host still reads (its row, A or B for a buffer, the name), and the tries so far.
    private (string Row, string Role, string Name)? typed;
    private int waited;
    // A-44: alias lines waiting for the receipt of their running role call, cleared on solve switch.
    private readonly List<(ulong? Job, string Row, string Words)> aliases = new();
    // The question before Next takes the solver to another orbit, and the Next that it is about.
    private (PressQuestion Question, StripNext Next)? asked;

    private bool Off => present is { Mode: not "jumble_off" };
    // Whether the rows of the roles are this solve's: with Jumble on the key of the Target names a cap (ShellJumble).
    public bool Ordinary => !Off;
    public bool Reads => typed != null;
    public event Action? Changed;
    public bool Opened { get; private set; }
    public string? Pressed { get; private set; }
    public bool Again => !Off && roles is { Wants: false, Shown.Target.Current: false };
    public string? Note => present == null ? SessionRows.NoSession : Off ? SolveRail.JumbleOff : roles.Shown == null ? roles.Untold?.Why ?? SolveRail.NotRead : roles.Wants ? SolveRail.EarlierState : Again ? Before : null;
    ISetupSource IStripSource.Setup => this;
    IStripRoles IStripSource.Roles => this;
    // What the solver chose last, from the window, or null.
    public Func<StripChoice?>? Choice { get; set; }

    // A receipt says where the solve stands. A turn takes the list away, and nothing asks for another one.
    public void Take(CommandReceipt receipt)
    {
        SolveMoment? was = present, now = receipt.Moment;
        if (now == null || now.Opening != was?.Opening || now.Mode != was.Mode) Forget();
        else if (aliases.FindIndex(one => one.Job is { } job ? receipt.Job == job : receipt.Row == one.Row) is >= 0 and var at)
        {
            var pending = aliases[at]; aliases.RemoveAt(at);
            if (receipt.Outcome is CommandOutcome.Committed or CommandOutcome.NoEffect) host.Tell(pending.Row, pending.Words);
        }
        if (now != null && now == was) return;
        if (now != null && now.Opening == was?.Opening && now.Mode == was.Mode)
        {
            roles.Due(); draft.Due(); ways?.Due();
            if ((now.Epoch, now.Identity, now.State, now.Digest) != (was.Epoch, was.Identity, was.State, was.Digest)) (ways, refused) = (null, Opened ? Turned : null);
            // What was missing may be there now, which only the host can say.
            else if (refused != null) refused = PressAgain;
            placed &= now.Workspace == was.Workspace;
        }
        (present, asked) = (now, null);
        if (now == null) roles.Fail(new SolveRefusal(SolveRequests.Unread, SessionFeed.Unreadable));
        Safe.Raise(Changed);
    }

    public void Close() { Forget(); Safe.Raise(Changed); }
    // The table of the orbits is there, which says whether a role stands in another one.
    public void Placed() => Safe.Raise(Changed);

    private void Forget() { (present, ways, refused, typed, Pressed, placed, Opened, asked) = (null, null, null, null, null, false, false, null); aliases.Clear(); roles.Forget(); draft.Forget(); }

    // Once a frame, after it was drawn: at most one reading, only after a change or a search, and none while the strip is out
    // of sight (seen), a turn moves or a key is on its way (waits). The draft matters only beside a list.
    public void Step(bool seen, bool waits)
    {
        if (waits || Off || present is not { } at) return;
        // A typed name is the solver's own call, so it is read wherever the strip is.
        if (typed != null) { TryName(); return; }
        if (!seen) return;
        if (roles.Wants) { roles.Step(host, at); placed = roles is { Wants: false, Shown: not null }; }
        else if (ways is { Wants: true }) ReadWays(at);
        else if (Ways != null && draft.Wants) draft.Step(host, at);
        else return;
        Safe.Raise(Changed);
    }

    private static string Number(int number) => number.ToString(CultureInfo.InvariantCulture);
    // What the two rows that name a role take, for each part that sends one.
    public static string TargetArgs(int piece, int position) => $"{{\"piece\":{Number(piece)},\"destination\":{Number(position)}}}";
    public static string BufferArgs(string role, int position) => $"{{\"role\":\"{role}\",\"position\":{Number(position)}}}";

    public IReadOnlyList<StripCell> Cells()
    {
        StripRoles? now = Off ? null : roles.Shown; IReadOnlyList<TupleProblem> wrong = Problems();
        StripCell Cell(string slot, string word, int? value, string detail) => new(slot, word, now == null ? SolveRail.NotKnown : value is { } number ? slot == "wanted" ? PlaceNames.Piece(number) : PlaceNames.Place(number) : NotNamed, value == null ? "" : detail,
            wrong.Any(one => one.Slots.Contains(slot)) ? "invalid" : value == null ? "unset" : "set");
        static string Holds(StripPlace? place) => place?.Piece is { } piece ? "holds " + PlaceNames.Piece(piece) : "holds: " + SolveRail.NotKnown;
        return new[]
        {
            Cell("target", "Target", now?.Target?.Place.Position, Holds(now?.Target?.Place)), Cell("wanted", "Wanted", now?.Target?.Wanted, now == null ? "" : Where(now)),
            Cell("buffer_a", "Buffer A", now?.A?.Position, Holds(now?.A)), Cell("buffer_b", "Buffer B", now?.B?.Position, Holds(now?.B)),
        };
    }

    private static string Where(StripRoles now) => now.Target?.WantedAt is not { } at ? "place " + SolveRail.NotKnown
        : at == now.Target.Place.Position ? "in the Target" : at == now.A?.Position ? "in A" : at == now.B?.Position ? "in B" : "at " + PlaceNames.Place(at);

    // The row that names a role checks neither the other two nor the orbit, so the strip says which role is wrong.
    public IReadOnlyList<TupleProblem> Problems()
    {
        if (Off || roles.Shown is not { } now) return [];
        (string Slot, string Word, int? At)[] all = [("buffer_a", "Buffer A", now.A?.Position), ("buffer_b", "Buffer B", now.B?.Position), ("target", "Target", now.Target?.Place.Position)];
        var found = new List<TupleProblem>();
        for (int i = 0; i < all.Length; i++)
        {
            foreach (var before in all[..i].Where(one => one.At != null && one.At == all[i].At)) found.Add(new([all[i].Slot, before.Slot], $"{all[i].Word} stands on {before.Word}"));
            if (all[i].At is { } at && now.Orbit is { } works && orbitOf(at) is { } orbit && orbit != works) found.Add(new([all[i].Slot], $"{all[i].Word} is in {OrbitAtlas.Name(orbit)}, and you work in {OrbitAtlas.Name(works)}"));
        }
        // A piece has the number of its home, and never leaves its orbit. A Target outside the working orbit is named above already.
        if (now.Target is { } goal && orbitOf(goal.Wanted) is { } from && orbitOf(goal.Place.Position) is { } to && from != to && (now.Orbit ?? to) == to) found.Add(new(["wanted"], $"Wanted is of {OrbitAtlas.Name(from)}, and the Target is in {OrbitAtlas.Name(to)}"));
        return found;
    }

    public string Tip(string slot)
    {
        StripCell cell = Cells().Single(one => one.Slot == slot); string line = $"{cell.Word}: {cell.Value}{(cell.Detail.Length > 0 ? ", " + cell.Detail : "")}";
        if (cell.Value is NotNamed or SolveRail.NotKnown) return IStripRoles.Is(slot) ? line + (Pressed == slot ? "\nPress: close its line" : "\nPress: name it here") : line;
        return line + (Pressed == slot ? "\nPress: stress it no more" : IStripRoles.Is(slot) ? "\nPress: show it in both views, and name another here" : "\nPress: show it in both views");
    }

    // Shows the item in the views and opens the line that names it, and takes that back. It names, picks and turns nothing.
    public void Press(string slot)
    {
        Pressed = Pressed == slot || !IStripRoles.Is(slot) && Cells().Single(one => one.Slot == slot).State == "unset" ? null : slot;
        Safe.Raise(Changed);
    }

    // The marks of the views: a frame stays on its position while a turn moves, and the wanted piece's place is known again
    // only from the next reading.
    public IReadOnlyList<(string Slot, int Position)> Marks()
    {
        if (Off || !placed || roles.Shown is not { } now) return [];
        return new (string Slot, int? At)[] { ("target", now.Target?.Place.Position), ("buffer_a", now.A?.Position), ("buffer_b", now.B?.Position), ("wanted", roles.Wants ? null : now.Target?.WantedAt) }
            .Where(one => one.At != null).Select(one => (one.Slot, one.At!.Value)).ToArray();
    }

    // The list of the last search, while the strip shows the place and the buffers that it is for.
    public StripWays? Ways => Off ? null : ways?.Shown is { Why: null } list && roles.Shown is { A: { } a, B: { } b, Target: { } target } && list.Position == (named == ToTarget ? target.Place.Position : target.WantedAt)
        && list.Buffers.SequenceEqual([a.Position, b.Position]) ? list : null;
    public string? Head => Ways is { } list ? $"{SolveHistory.Counted(list.Ways.Count, "way")} to {PlaceNames.Place(list.Position)}, " + (named == ToTarget ? "the Target" : "where the wanted piece is") : null;
    public string? Reason => Ways != null ? null : refused ?? ways?.Shown?.Why ?? ways?.Untold?.Why;
    public string? NoUse => draft.Shown?.Core.Parts is { Count: 0 } ? EmptyCore : null;

    // A press for the ways: the only thing that searches. Why the host refuses is its own sentence, and it stands where the list
    // would.
    public void Search(string named)
    {
        if (Off ? ReadyFor(SetupSearch.Search) != null : Settled(SetupSearch.Search) == null) return;
        string opening = present!.Opening;
        SentCall sent = host.Send(SetupSearch.Search, $"{{\"for\":\"{named}\"}}", false);
        if (present?.Opening != opening) return;
        (Opened, this.named, refused) = (true, named, RowWords.Plain(SolveHistory.NotRun(sent)));
        ways = refused == null ? new(SolveStripRequests.Ways(named)) : null;
        Safe.Raise(Changed);
    }

    public void Preview(StripWay way)
    {
        // A way of no turns moves nothing: there is nothing to preview.
        if (way.Word.Count > 0 && Stands(PreviewRow, way)) Send(PreviewRow, $"{{\"draft\":{{\"recipe\":[{{\"kind\":\"word\",\"moves\":[{string.Join(",", way.Word.Select(Number))}]}}]}}}}");
    }

    public void Use(StripWay way) { if (Stands(SetupSearch.Use, way)) Send(SetupSearch.Use, $"{{\"row\":{way.Row}}}"); }

    // The same piece to the same Target, for the puzzle as it is now: the solver's press, never the strip's.
    public void NameAgain()
    {
        // The second press of a double click finds the Target named, and has nothing more to do or to say.
        if (Settled(TargetRow) is not { } now || now.Target is { Current: true }) return;
        if (now.Target is { } target) Send(TargetRow, TargetArgs(target.Wanted, target.Place.Position));
        else host.Say(TargetRow, SolveRail.Moved);
    }

    // K2 gap package 6: a press on the orbit page that names a role. It goes the way of the strip's own presses: after the keys
    // on their way, and only while what was pressed there still stands. The strip shows what came of it.
    public void Name(string row, string args, Func<bool> stands)
    {
        if (Settled(row) == null) return;
        if (!stands()) { host.Say(row, SolveRail.Moved); return; }
        // A name that is still being read for the same role was asked for before this press.
        if (typed is { } late && late.Row == row && (row == TargetRow || args.Contains($"\"{late.Role}\"", StringComparison.Ordinal))) typed = null;
        Send(row, args);
    }

    // K2 task M3: the piece that the solver selected is wanted at its home, wherever it lies now. A position has the number of the
    // piece whose home it is (roles.rs).
    public void NamePiece(int piece, Func<bool> stands) => Name(TargetRow, TargetArgs(piece, piece), stands);

    private static (string Row, string Role) RoleOf(string slot) => slot == "target" ? (TargetRow, "") : (BufferRow, slot == "buffer_a" ? "A" : "B");

    // The chosen piece is wanted at its home, and a buffer is the place where it stands; a chosen place is either as it is.
    public void Use(string slot)
    {
        var (row, role) = RoleOf(slot);
        if (Choice?.Invoke() is not { } chosen) { if (ReadyFor(row) == null) host.Say(row, ChooseFirst); }
        else if (row == TargetRow && chosen.Piece is { } piece) NamePiece(piece, chosen.Stands);
        else if (chosen.Position is { } at) Name(row, row == TargetRow ? TargetArgs(at, at) : BufferArgs(role, at), chosen.Stands);
        else host.Say(row, OffLattice);
    }

    // In a buffer's own line a name is a place's, with or without its mark.
    public void TypeName(string slot, string name)
    {
        var (row, role) = RoleOf(slot); string text = name.Trim();
        Type(row, row == TargetRow ? text : role + CallLine.Join + (text.Length == 0 || text[0] == '@' ? text : "@" + text));
    }

    // A buffer stands in the working orbit alone (roles.rs).
    public NameChoices Names(string slot, string typed) => NameChoices.Of(typed, roles.Shown?.Orbit, slot != "target");

    public void Swap()
    {
        if (Settled(BufferRow) is not { } now) return;
        if (now is { A: { }, B: { } b }) Send(BufferRow, BufferArgs(SwapRole, b.Position)); else host.Say(BufferRow, BothFirst);
    }

    // The Target and both buffers go and the orbit stays: a switch to the orbit that is worked on (roles.rs). One undo brings them back.
    public void Clear()
    {
        if (Settled(SolveRail.SwitchRow) is not { } now) return;
        if (now is { Target: null, A: null, B: null }) host.Say(SolveRail.SwitchRow, NoneNamed);
        else if (now.Orbit is { } orbit) Send(SolveRail.SwitchRow, $"{{\"orbit\":{Number(orbit)}}}");
        else host.Say(SolveRail.SwitchRow, OrbitFirst);
    }

    // A role by a typed name: "O33.C64.d" or "@O33.C64.d" for the Target, "A:@O33.C7.d" for a buffer. The host reads the name, and
    // nothing is sent before it has: a wrong one is refused in its words. Which orbit a buffer may be in is the host's to say too.
    public void Type(string row, string? argument)
    {
        string[] parts = (argument ?? "").Split(CallLine.Join); string role = row == BufferRow ? parts[0].Trim().ToUpperInvariant() : "", name = parts[^1].Trim();
        bool form = row == BufferRow ? parts.Length == 2 && role is "A" or "B" && name.Length > 0 : parts.Length == 1 && name.Length > 0;
        if ((Steps(argument) ? row == BufferRow ? ChooseOne : PickOne : !form ? row == BufferRow ? RoleAndPlace : OneName : typed != null ? StillReads : null) is { } why) { host.Say(row, why); return; }
        if (Settled(row) == null) return;
        (typed, waited) = ((row, role, name), 0);
        TryName();
    }

    // Next as the host tells it, or null where the solver keeps none. Whether the strip has a place for it: not with Jumble on, and not
    // where the host says nothing of it.
    public IStripNext? Bookmark => this;
    public bool KeepsNext => !Off && roles.Shown?.Keeps == true;
    public StripNext? Next => Off ? null : roles.Shown?.Next;
    public PressQuestion? Question => asked?.Question;
    public string NextWords => !KeepsNext ? SolveRail.NotKnown : Next is not { } next ? "none kept" : PlaceNames.Piece(next.Piece) + (next.Destination == next.Piece ? " home" : " to " + PlaceNames.Place(next.Destination))
        + (roles.Wants ? ", " + SolveRail.EarlierState : next.At is not { } at ? ", place " + SolveRail.NotKnown : at == next.Destination ? ", there now" : ", now at " + PlaceNames.Place(at));

    // Keeps the chosen piece for its home, or what belongs at the chosen place. It takes the place of the one before, and only this
    // press fills it.
    public void KeepNext()
    {
        if (Choice?.Invoke() is not { } chosen) { if (ReadyFor(KeepRow) == null) host.Say(KeepRow, ChooseFirst); return; }
        if (Nexts(KeepRow) == null) return;
        if (!chosen.Stands()) host.Say(KeepRow, SolveRail.Moved);
        else if ((chosen.Piece ?? chosen.Position) is { } piece) Send(KeepRow, TargetArgs(piece, piece));
        else host.Say(KeepRow, ChooseFirst);
    }

    // Next becomes the Target. Where it is of another orbit, the host goes there and lets the roles go, which is asked first.
    public void ActivateNext()
    {
        if (Nexts(ActivateRow) is not { } now) return;
        if (now.Next is not { } next) { host.Say(ActivateRow, NoNext); return; }
        if (now.Orbit is { } works && next.Orbit == works) { Send(ActivateRow, next.Bookmark); return; }
        string to = next.Orbit is { } orbit ? OrbitAtlas.Name(orbit) : "its orbit", goes = new SolveRoles(now.Orbit, now.Target != null, now.A != null, now.B != null, []).LetGo() is { } roles ? " " + roles : "";
        asked = (new($"Go to {to} with {PlaceNames.Piece(next.Piece)} as the Target?{goes}", ["Go"], "Stay"), next);
        Safe.Raise(Changed);
    }

    // The answer is to what was asked: a solve that changed meanwhile took the question away, and then nothing is sent.
    public void AnswerNext(bool yes)
    {
        if (asked is not { } question) return;
        if (!yes) { asked = null; Safe.Raise(Changed); return; }
        if (Nexts(ActivateRow) is { } now)
        {
            if (asked != question || now.Next != question.Next) host.Say(ActivateRow, SolveRail.Moved);
            else { asked = null; Send(ActivateRow, question.Next.Bookmark); }
        }
        asked = null;
        Safe.Raise(Changed);
    }

    public void ClearNext()
    {
        if (Nexts(ClearNextRow) is not { } now) return;
        if (now.Next is { } next) Send(ClearNextRow, next.Bookmark); else host.Say(ClearNextRow, NoNext);
    }

    // The roles as they stand, of a host that has Next.
    private StripRoles? Nexts(string row)
    {
        if (Settled(row) is not { } now) return null;
        if (now.Keeps) return now;
        host.Say(row, RowWords.NotBuilt);
        return null;
    }

    // The argument of a key that steps to the next place of a list in the sample.
    public static bool Steps(string? argument) => argument != null && argument.Split(CallLine.Join)[^1] == SolvingDemo.NextWord;

    // One try to read the name. The first in a solve waits until the host has made its names (Found.Asked).
    private void TryName()
    {
        if (typed is not { } asked || present is not { } at) return;
        SolveAnswer<Tuple<Found?>> answer = host.Read(Found.Asked(asked.Name), at);
        // The answer may have come with another solve, which has none of this one's names.
        if (typed == null) return;
        string? why = null;
        switch (answer)
        {
            case SolveTold<Tuple<Found?>> { Value.Item1: { } found }:
                typed = null;
                if (found.Kind is not ("piece" or "position")) why = $"{found.Name} is neither a piece nor a place";
                else if (asked.Row == BufferRow && found.Kind == "piece") why = $"{found.Name} is a piece, and a buffer is a place: @{found.Name}";
                else if (Settled(asked.Row) != null)
                {
                    string opening = present!.Opening;
                    SentCall sent = Send(asked.Row, asked.Row == BufferRow ? BufferArgs(asked.Role, found.Id) : TargetArgs(found.Id, found.Id));
                    if (found.Also(asked.Name) is { } also && present?.Opening == opening)
                    {
                        if (sent.State == SentState.Running) aliases.Add((sent.Job, asked.Row, also));
                        else if (sent.Receipt is { Outcome: CommandOutcome.Committed or CommandOutcome.NoEffect }) host.Tell(asked.Row, also);
                    }
                }
                break;
            case SolveUntold<Tuple<Found?>> { Reason: { Code: not SolveRequests.Stale } reason }: (typed, why) = (null, reason.Why); break;
            default: if (++waited >= SolveFind.Patience) (typed, why) = (null, SolveFind.NoAnswer); break;
        }
        if (why != null) host.Say(asked.Row, why);
    }

    // A list that the host has no more does not come back by itself, also where its place and its buffers do: only a press searches.
    private void ReadWays(SolveMoment at)
    {
        bool listed = ways!.Shown is { Why: null };
        ways.Step(host, at);
        if (listed && ways?.Shown is { Why: { } why }) (ways, refused) = (null, why);
    }

    // Whether the way is in the list of the solve as it stands now: one of a list that was overtaken does nothing.
    private bool Stands(string row, StripWay way)
    {
        if (Settled(row) == null) return false;
        if (ways is { Wants: true } && present is { } at) { ReadWays(at); Safe.Raise(Changed); }
        if (ways is { Wants: false } && Ways?.Ways.Any(one => one.Row == way.Row) == true) return true;
        host.Say(row, SolveRail.Moved);
        return false;
    }

    public string? NoSearch => present == null ? SessionRows.NoSession : Off ? WaysOff : null;
    public string? NoRole => present == null ? SessionRows.NoSession : Off ? SolveRail.JumbleOff : null;

    // Why one of the strip's rows cannot run now, or null: the window, the palette and the keys ask here.
    public string? Why(string command, string? argument) => command is TargetRow or BufferRow ? NoRole ?? (!Steps(argument) ? null : command == BufferRow ? ChooseOne : PickOne)
        : NoSearch ?? (command == SetupSearch.Use ? NoUse ?? OnALine : Way(argument) == null ? "nothing to do for " + argument : null);

    private string? ReadyFor(string row)
    {
        string? opening = present?.Opening, why = host.Prepare();
        why = present?.Opening != opening ? SessionRows.OtherSession : present == null ? SessionRows.NoSession : why;
        if (why != null) host.Say(row, why);
        return why;
    }

    // As on the rail: the keys on their way come first, and then the roles as they stand. Null: why was said, and nothing is
    // to be sent.
    private StripRoles? Settled(string row)
    {
        string? opening = present?.Opening, why = host.Prepare();
        if (why == null && present?.Opening == opening && !Off && roles.Wants && present is { } at) { roles.Step(host, at); if (roles.Wants) why = SolveRail.Moved; else { placed = roles.Shown != null; Safe.Raise(Changed); } }
        why = present?.Opening != opening ? SessionRows.OtherSession : Off ? SolveRail.JumbleOff : present == null ? SessionRows.NoSession : why ?? (roles.Shown == null ? roles.Untold?.Why ?? SolveRail.NotRead : null);
        if (why == null) return roles.Shown;
        host.Say(row, why);
        return null;
    }

    private SentCall Send(string row, string args)
    {
        SentCall sent = host.Send(row, args, false); string? not = SolveHistory.NotRun(sent);
        // A receipt says its own refusal.
        if (sent.Receipt is null && not != null) host.Say(row, not);
        return sent;
    }
}
