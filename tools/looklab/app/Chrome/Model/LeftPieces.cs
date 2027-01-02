using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// K2 W3: the pieces that are left when the colours are restored and the labels are not (the host's reading solve.completion). They come
// in the order of their own numbers and in no other: nothing here ranks a piece, begins with one, or names a turn or a macro. This file
// asks for one page a step, says what is marked where, and draws nothing.

/// <summary>One piece that is not at home. A piece has the number of the place where it belongs. Stands is null off the lattice.</summary>
public sealed record LeftPiece(int Piece, int Orbit, int? Stands, string Issue) { public int Belongs => Piece; }

/// <summary>One answer: the facts, which are null where the host does not know them, the action that began the solve, and the pieces of this
/// page. Next is the last of them while more follow, and Reading is the reading that the page after it has to be of.</summary>
public sealed record LeftPage(bool? Complete, bool? Colours, long? Left, long Solve, IReadOnlyList<LeftPiece> Pieces, int? Next, string Reading)
{
    public bool Known => Complete != null && Colours != null && Left != null;
    public bool Ready => Complete == false && Colours == true && Left is > 0;

    /// <summary>The facts and up to <paramref name="limit"/> pieces, behind <paramref name="after"/>. None are listed with 0.</summary>
    public static SolveRequest<LeftPage> Request(int limit, LeftPage? after = null)
    {
        string from = after == null ? "null" : Text(after.Next ?? throw new ArgumentException("that page is the last one", nameof(after)));
        return new($"{{\"read\":\"solve.completion\",\"limit\":{Text(limit)},\"after\":{from},\"at\":{after?.Reading ?? "null"}}}", root =>
        {
            JsonElement value = root.GetProperty("value"), facts = value.GetProperty("facts");
            bool known = facts.ValueKind != JsonValueKind.Null;
            int last = after?.Next ?? -1;
            var pieces = new List<LeftPiece>();
            foreach (JsonElement row in value.GetProperty("pieces").EnumerateArray())
            {
                int piece = row.GetProperty("piece").GetInt32();
                int? stands = row.GetProperty("stands") is { ValueKind: not JsonValueKind.Null } place ? place.GetInt32() : null;
                string issue = row.GetProperty("issue").GetString()!;
                bool away = issue switch
                {
                    "moved" => stands is >= 0 and < CorePlaces.Pieces && stands != piece, "turned" => stands == piece, "off_lattice" => stands == null, _ => false,
                };
                if (!away || piece <= last || piece >= CorePlaces.Pieces) throw J.Error("pieces", "a piece is at home, stands twice or is out of its order");
                pieces.Add(new LeftPiece(last = piece, row.GetProperty("orbit").GetInt32(), stands, issue));
            }
            int? next = value.GetProperty("next") is { ValueKind: not JsonValueKind.Null } more ? more.GetInt32() : null;
            if (next != null && (pieces.Count == 0 || next != last)) throw J.Error("next", "the cursor is not the last piece");
            return new LeftPage(known ? facts.GetProperty("complete").GetBoolean() : null, known ? facts.GetProperty("colours_restored").GetBoolean() : null,
                known ? facts.GetProperty("left").GetInt64() : null, value.GetProperty("solve").GetProperty("entry").GetInt64(), pieces, next, root.GetProperty("reading").GetRawText());
        });
    }

    private static string Text(int number) => number.ToString(CultureInfo.InvariantCulture);
}

public readonly record struct LeftMark(int Piece, double X, double Y, bool Stressed);
public readonly record struct LeftLink(double FromX, double FromY, double ToX, double ToY);

/// <summary>What stands over the views: a mark on each piece in each view that shows it, and for one piece its home with the line to it. Counted
/// is how many pieces are marked, the one that the solver points at or chose aside.</summary>
public sealed record LeftPicture(IReadOnlyList<LeftMark> Pieces, IReadOnlyList<(double X, double Y)> Homes, IReadOnlyList<LeftLink> Links, int Counted)
{
    public static readonly LeftPicture None = new(Array.Empty<LeftMark>(), Array.Empty<(double, double)>(), Array.Empty<LeftLink>(), 0);
}

/// <summary>Where a place is drawn: on the first of its stickers that a view shows. The list of a place's stickers is made once for all of them,
/// since many pieces may be left and each move of a view asks for them again.</summary>
public sealed class LeftSpots
{
    private readonly CorePlaces core;
    private readonly int[] first = new int[CorePlaces.Pieces], next = new int[CorePlaces.Slots];

    public LeftSpots(StripPlaces tables)
    {
        (Tables, core) = (tables, tables.Core);
        Array.Fill(first, -1);
        for (int slot = CorePlaces.Slots - 1; slot >= 0; slot--) if (tables.Position(slot) is { } place) (next[slot], first[place]) = (first[place], slot);
    }

    public StripPlaces Tables { get; }

    public (double X, double Y)? At(int place, CoreView view)
    {
        for (int slot = first[place]; slot >= 0; slot = next[slot]) if (core.Place(slot, view) is { } at) return at;
        return null;
    }
}

public sealed class LeftPieces(int page = LeftPieces.PageSize)
{
    public const int PageSize = 1000, Most = 200;
    public const string Row = "view.left_pieces", Title = "Left pieces", NotRestored = "the colours are not restored", AllHome = "every label is at home";
    public const string Help = "Shows or hides the marks on the pieces that are not at home while the colours are restored. They change nothing else.";
    public static readonly IReadOnlyList<ChromeCommand> Rows = new[] { new ChromeCommand(Row, Title, "view", new[] { "any" }, Help) };

    // Where the solve stands, and where it stood when a receipt last said so.
    private SolveMoment? present, stood;
    // The first engine revision whose picture shows the present state, the one of the newest receipt, and a later one that no receipt tells of.
    private ulong shows, newest, later;
    // What the host said of the present state, or null before it was asked, and the pieces of the pages so far.
    private LeftPage? facts, part;
    private readonly List<LeftPiece> read = new();
    // A reading failed: the host is asked again after the next receipt, and not in each frame.
    private bool stopped;
    // Counts what was taken, so that an answer is dropped when the solve went on while the host was asked.
    private int changes;
    // The moment that showed the marks last, the number of its action, and the action that began the solve which they are of.
    private string? moment;
    private long? since, solve;
    private (int Version, long Views, int? Pointed, int? Chosen) placed;
    private int version;

    /// <summary>Whether the marks are on. They stand only while the colours are restored and the labels are not.</summary>
    public bool Shown { get; private set; }
    /// <summary>Every piece that is left in the present state, or null while they are not all read.</summary>
    public IReadOnlyList<LeftPiece>? Pieces { get; private set; }
    public LeftPicture Picture { get; private set; } = LeftPicture.None;

    /// <summary>Why the row cannot run now, or null. The marks can always be hidden.</summary>
    public string? Unavailable => present == null ? SessionRows.NoSession : Shown ? null : facts == null && !stopped ? SolveRail.NotRead
        : facts is not { Known: true } known ? SolveRail.NotKnown : known.Complete == true ? AllHome : known.Colours == false ? NotRestored : known.Ready ? null : SolveRail.NotKnown;

    /// <summary>What the line of the view says; empty while the marks are on and the numbers of this state are not read, so that the line keeps
    /// its place; null where there is no line.</summary>
    public string? Line => !Shown ? null : facts is not { Ready: true, Left: { } left } ? "" : left > Most && Picture.Counted > 0 ? $"{Count(Picture.Counted)} of {Count(left)} marked" : Count(left) + " left";
    private static string Count(long number) => number.ToString("N0", CultureInfo.InvariantCulture);

    /// <summary>A receipt. What was read of another state goes at once. Another opening ends the marks. A receipt that does not say where the
    /// solve stands is no other solve, and nothing is marked until the next one says it.</summary>
    public void Take(CommandReceipt receipt)
    {
        SolveMoment? was = present, now = receipt.Moment;
        (stopped, newest) = (false, receipt.EngineRevision);
        if (facts is { Known: false }) facts = null;
        if (was != null && was == now) return;
        changes++;
        present = now;
        // Another workspace or another lock moves no piece. Only the pages on their way have to be asked for from the first one again.
        if (was != null && now != null && Opening(was) == Opening(now) && State(was) == State(now)) { stood = now; Again(); return; }
        if (now != null)
        {
            if (stood == null || Opening(stood) != Opening(now)) Shown = false;
            stood = now;
        }
        shows = receipt.EngineRevision;
        Forget();
    }

    private static (string, string, long) Opening(SolveMoment of) => (of.Opening, of.Session, of.Epoch);
    private static (string, string, long, string) State(SolveMoment of) => (of.Identity, of.Mode, of.State, of.Digest);

    public void Close()
    {
        changes++;
        (present, stood, Shown, stopped) = (null, null, false, false);
        Forget();
    }

    private void Forget()
    {
        (facts, Pieces, Picture) = (null, null, LeftPicture.None);
        version++;
        Again();
    }

    private void Again() { part = null; read.Clear(); }

    /// <summary>An event that the picture shows. Only the moment at which the colours were restored shows the marks by itself, once, and in no
    /// practice copy.</summary>
    public bool Show(SolveEvent one, bool stands, bool practice)
    {
        if (!stands || practice || one.Kind != SolveKind.ColoursRestored || one.Of is not { } at || one.Id == moment) return false;
        if (present is not { } now || Opening(at) != Opening(now) || State(at) != State(now)) return false;
        (moment, since, Shown, stopped) = (one.Id, one.Order, true, false);
        if (facts is not { Ready: true }) facts = null;
        solve = facts?.Solve;
        version++;
        return true;
    }

    /// <summary>The solver hides or shows them.</summary>
    public bool Toggle()
    {
        if (Unavailable != null) return false;
        (Shown, since, solve) = (!Shown, null, facts?.Solve);
        changes++;
        version++;
        Again();
        return true;
    }

    /// <summary>At most one reading, and none while the window is <paramref name="busy"/> with a turn or a key, which a reading would end. The
    /// facts are asked for once in each state, for the row's refusals, and the pages only while the marks are on.</summary>
    public void Step(ISolveReader reader, bool busy)
    {
        if (busy || stopped || present is not { } at || facts != null && !(Shown && facts.Ready && Pieces == null)) return;
        int before = changes;
        bool lists = Shown;
        SolveAnswer<LeftPage> answer = reader.Read(LeftPage.Request(lists ? page : 0, lists ? part : null), at);
        if (changes != before) return;
        if (answer is not SolveTold<LeftPage> { Value: { } got }) { Again(); stopped = true; return; }
        facts = got;
        // An import, a reset or a scramble begins another solve in the same opening, and an undo may go back to the one before.
        bool other = solve is { } its ? got.Solve != its : got.Solve > since;
        if (got.Known && !got.Ready || other) Shown = false;
        if (!Shown || !got.Ready) { version++; Again(); return; }
        solve = got.Solve;
        if (!lists) return;
        read.AddRange(got.Pieces);
        part = got;
        if (got.Next != null) return;
        if (read.Count == got.Left) (Pieces, version) = (read.ToArray(), version + 1); else stopped = true;
        Again();
    }

    /// <summary>Whether the picture at <paramref name="adopted"/> is of the state that the marks are of. A later one than the newest receipt's
    /// is, once the receipts have been read again and told of nothing: the core made the same state anew.</summary>
    public bool Drawn(ulong adopted)
    {
        if (adopted < shows) return false;
        if (adopted <= newest || adopted == later) return true;
        later = adopted;
        return false;
    }

    /// <summary>Places the marks in the views, and says whether <see cref="Picture"/> is another one. Nothing is placed again while the pieces, the
    /// views, the pointer's piece and the chosen one are the same. At most <see cref="Most"/> pieces that a view shows are marked.</summary>
    public bool Place(bool drawn, long views, int panes, Func<int, int, (double X, double Y)?> spot, int? pointed, int? chosen)
    {
        if (!drawn || !Shown || Pieces is not { } pieces)
        {
            placed = default;
            if (ReferenceEquals(Picture, LeftPicture.None)) return false;
            Picture = LeftPicture.None;
            return true;
        }
        LeftPiece? under = Of(pieces, pointed), picked = Of(pieces, chosen), one = under ?? picked;
        var now = (version, views, under?.Piece, picked?.Piece);
        if (now == placed) return false;
        placed = now;
        var marks = new List<LeftMark>(); var homes = new List<(double, double)>(); var links = new List<LeftLink>();
        bool Mark(LeftPiece piece)
        {
            if (piece.Stands is not { } stands) return false;
            int had = marks.Count;
            for (int pane = 0; pane < panes; pane++) if (spot(pane, stands) is { } at) marks.Add(new LeftMark(piece.Piece, at.X, at.Y, piece == under || piece == picked));
            return marks.Count > had;
        }
        int counted = 0, reached = -1; bool all = pieces.Count <= Most;
        for (int i = 0; i < pieces.Count && (all || counted < Most); i++) { reached = pieces[i].Piece; if (Mark(pieces[i])) counted++; }
        // What the solver points at or chose has its mark too where the others end before it.
        foreach (LeftPiece? piece in new[] { under, picked == under ? null : picked }) if (piece != null && piece.Piece > reached) Mark(piece);
        if (one != null)
            for (int pane = 0; pane < panes; pane++)
                if (spot(pane, one.Belongs) is { } home)
                {
                    homes.Add(home);
                    if (one.Stands is { } stands && stands != one.Belongs && spot(pane, stands) is { } from) links.Add(new LeftLink(from.X, from.Y, home.X, home.Y));
                }
        Picture = new LeftPicture(marks, homes, links, counted);
        return true;
    }

    private static LeftPiece? Of(IReadOnlyList<LeftPiece> pieces, int? piece)
    {
        int low = 0, high = piece is null ? -1 : pieces.Count - 1;
        while (low <= high)
        {
            int middle = (low + high) / 2;
            if (pieces[middle].Piece == piece) return pieces[middle];
            if (pieces[middle].Piece < piece) low = middle + 1; else high = middle - 1;
        }
        return null;
    }
}
