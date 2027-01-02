using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace Magic600.Chrome;

// K2 V1, the panel of the solver's own views: what a program of the solver drew, as the host gives it
// (renderer/bridge/host/src/own_views.rs), and the panel's rules without Godot: where each mark stands, which one is hit,
// which are marked, and what is said. One function gives a mark's box to the drawing and to the hit, and a hit is asked of
// the picture that was drawn last, so a press never lands on a mark that was not drawn under it.

/// <summary>One mark: its row in the record, its place in parts of the sheet (y upward), its size in units, its ink as an
/// index of <see cref="OwnDrawing.Inks"/> or -1, its status, and for the end mark of an incomplete row the row that it stands
/// on, else -1. In a table a mark is a row of it.</summary>
public readonly record struct OwnMark(int Row, double X, double Y, int Units, int Ink, string? Status, int Anchor, string? Label)
{
    /// <summary>A row that is not established has an outline and no fill.</summary>
    public bool Hollow => Status is not (null or "admissible") || Ink < 0;
}

/// <summary>A drawing of the host, whole: what has a place in it and what has none.</summary>
public sealed record OwnDrawing(ulong Generation, string Name, string Layout, double Width, double Height, double CellWidth, double CellHeight,
    int Rows, IReadOnlyList<OwnMark> Marks, IReadOnlyList<(int From, int To)> Edges, IReadOnlyList<string> Inks)
{
    public string Author { get; init; } = "";
    /// <summary>ADR-D01.4 item 4: whose program drew, as the host recorded it. The frame around the drawing says it.</summary>
    public AuthorClass By => ScriptMarks.Of(false, false, Author is "own" or "forked_built_in");
    public string Module { get; init; } = "";
    /// <summary>The SHA-256 of the text that the run was of.</summary>
    public string Source { get; init; } = "";
    public long? State { get; init; }
    public string? Digest { get; init; }
    public IReadOnlyList<PuzzleMark> PuzzleMarks { get; init; } = Array.Empty<PuzzleMark>();
    public IReadOnlyList<string> Columns { get; init; } = Array.Empty<string>();
    public IReadOnlyList<string?[]> Cells { get; init; } = Array.Empty<string?[]>();
    // By name, what the record has and the drawing has no place for.
    public IReadOnlyList<string> Unplaced { get; init; } = Array.Empty<string>();
    public int LooseEdges { get; init; }
    public int Incomplete { get; init; }
    public string? Stated { get; init; }
    // What each ink means, and what the size, the outline and the wider square of a mark mean, where it has them.
    public IReadOnlyList<(string Ink, string Words)> Legend { get; init; } = Array.Empty<(string, string)>();
    public IReadOnlyList<string> Notes { get; init; } = Array.Empty<string>();
    public bool Puzzle => Layout == "puzzle";
    public bool Table => Layout is "table" or "puzzle";
    public bool ProgramView => Author == OwnView.ProgramAuthor;
    /// <summary>For each column of a table, how long its longest number is, or 0 where one of its cells is a word.</summary>
    public IReadOnlyList<int> Digits() => Enumerable.Range(0, Columns.Count).Select(at =>
    {
        string[] cells = Cells.Select(row => at < row.Length ? row[at] : null).OfType<string>().ToArray();
        return cells.Length > 0 && cells.All(cell => double.TryParse(cell, NumberStyles.Float | NumberStyles.AllowThousands, CultureInfo.InvariantCulture, out _)) ? cells.Max(cell => cell.Length) : 0;
    }).ToArray();

    // The chart inks that are roles of a chart and no tokens of the window (panels/record.rs, chart_token_table).
    private static readonly IReadOnlyDictionary<string, string> Roles = new Dictionary<string, string>
    {
        ["text"] = "text.primary", ["sticker"] = "text.primary", ["highlight"] = "accent.strong", ["dim"] = "text.dim", ["missing"] = "text.disabled",
        ["relation"] = "border.strong",
    };

    /// <summary>The window's token for a chart ink.</summary>
    public static string Token(string ink) => Roles.GetValueOrDefault(ink, ink);

    /// <summary>The answer of m6h_own_view_drawing. The edges name marks here, not rows.</summary>
    public static OwnDrawing Parse(ulong generation, string answer)
    {
        using JsonDocument document = J.Parse(answer);
        JsonElement root = document.RootElement;
        if (root.GetProperty("version").GetInt32() != 1) throw J.Error("own view", "another version");
        static string? Text(JsonElement of) => of.ValueKind == JsonValueKind.String ? of.GetString() : null;
        var inks = new List<string>(); var known = new Dictionary<string, int>(StringComparer.Ordinal);
        int Ink(string? token)
        {
            if (token == null) return -1;
            token = Token(token);
            if (!known.TryGetValue(token, out int at)) { known.Add(token, at = inks.Count); inks.Add(token); }
            return at;
        }
        string layout = Text(root.GetProperty("layout"))!;
        string module = Text(root.GetProperty("module")) ?? "", author = Text(root.GetProperty("author")) ?? "";
        string entry = Text(root.GetProperty("entry")) ?? "";
        string name = author == OwnView.ProgramAuthor ? "Pose tree · " + entry : module + "." + entry;
        JsonElement sheet = root.GetProperty("sheet"), cell = root.GetProperty("cell");
        var cells = root.GetProperty("cells").EnumerateArray().ToArray();
        bool tableLike = layout is "table" or "puzzle";
        OwnMark[] marks = tableLike
            ? cells.Select(row => new OwnMark(row[0].GetInt32(), 0, 0, 0, Ink("text.primary"), Text(row[1]), -1, null)).ToArray()
            : root.GetProperty("marks").EnumerateArray().Select(mark => new OwnMark(mark[0].GetInt32(), mark[1].GetDouble(), mark[2].GetDouble(),
                mark[3].ValueKind == JsonValueKind.Null ? 1 : mark[3].GetInt32(), Ink(Text(mark[4])), Text(mark[5]),
                mark[6].ValueKind == JsonValueKind.Null ? -1 : mark[6].GetInt32(), Text(mark[7]))).ToArray();
        PuzzleMark[] puzzleMarks = layout != "puzzle" ? Array.Empty<PuzzleMark>()
            : root.GetProperty("marks").EnumerateArray().Select(m => new PuzzleMark(m.GetProperty("row").GetInt32(), m.GetProperty("piece").GetInt32(),
                Text(m.GetProperty("mark")) ?? "", m.GetProperty("place").ValueKind == JsonValueKind.Null ? null : m.GetProperty("place").GetInt32(),
                Text(m.GetProperty("status")), Text(m.GetProperty("label")))).ToArray();
        var of = new Dictionary<int, int>(marks.Length);
        for (int i = 0; i < marks.Length; i++) of.Add(marks[i].Row, i);
        (int From, int To)[] edges = root.GetProperty("edges").EnumerateArray().Select(edge => (of[edge[0].GetInt32()], of[edge[1].GetInt32()])).ToArray();
        if (layout == "puzzle" && (puzzleMarks.Length > Magic600.Chrome.PuzzleMarks.MaxMarks || edges.Length > Magic600.Chrome.PuzzleMarks.MaxEdges))
            throw J.Error("puzzle", "puzzle layout allows at most 64 marks and 64 edges");
        JsonElement coverage = root.GetProperty("coverage"), legend = root.GetProperty("legend");
        bool covered = coverage.ValueKind == JsonValueKind.Object;
        string value = Text(legend.GetProperty("value"))!, size = Text(legend.GetProperty("size"))!;
        string[] Texts(string name) => legend.GetProperty(name).EnumerateArray().Select(one => one.GetString()!).ToArray();
        return new OwnDrawing(generation, name, layout, sheet[0].GetDouble(), sheet[1].GetDouble(),
            cell.ValueKind == JsonValueKind.Null ? 0 : cell[0].GetDouble(), cell.ValueKind == JsonValueKind.Null ? 0 : cell[1].GetDouble(),
            root.GetProperty("rows").GetInt32(), marks, edges, inks)
        {
            Author = author,
            Module = module,
            Source = Text(root.GetProperty("source"))!,
            State = layout == "puzzle" && root.TryGetProperty("state", out JsonElement st) && st.ValueKind == JsonValueKind.Number ? st.GetInt64() : null,
            Digest = layout == "puzzle" && root.TryGetProperty("digest", out JsonElement dg) ? Text(dg) : null,
            PuzzleMarks = puzzleMarks,
            Columns = root.GetProperty("columns") is { ValueKind: JsonValueKind.Array } columns ? columns.EnumerateArray().Select(name => name.GetString()!).ToArray() : Array.Empty<string>(),
            Cells = cells.Select(row => row[2].EnumerateArray().Select(Text).ToArray()).ToArray(),
            // The rows of a table all have their place in it.
            Unplaced = tableLike ? Array.Empty<string>() : root.GetProperty("unplaced_rows").EnumerateArray().Select(row =>
                (Text(row[2]) ?? "row " + Count(row[0].GetInt32())) + (Text(row[1]) is { } status ? " (" + status + ")" : "")).ToArray(),
            LooseEdges = root.GetProperty("unplaced_edges").GetArrayLength(),
            Incomplete = covered ? coverage.GetProperty("incomplete").GetInt32() : 0,
            Stated = covered ? Text(coverage.GetProperty("stated")) : null,
            Legend = value.Length == 0 ? Array.Empty<(string, string)>() : Texts("ink").Select(Token).Zip(Steps(value, Texts("cuts"))).ToArray(),
            Notes = new[]
            {
                size.Length == 0 ? null : "size, from small to large: " + string.Join("; ", Steps(size, Texts("radii"))),
                marks.Any(mark => mark.Hollow) ? (tableLike ? "left bar, dimmed: not established" : "outline: not established, or no value") : null,
                marks.Any(mark => mark.Anchor >= 0) ? "wider square: an incomplete row ends here" : null,
            }.OfType<string>().ToArray(),
        };
    }

    // The classes of a scale in words: a threshold belongs to the class above it.
    private static IEnumerable<string> Steps(string name, string[] cuts) => cuts.Length == 0 ? new[] { name } : cuts.Select((cut, i) =>
        i == 0 ? $"{name} below {cut}" : $"{name} {cuts[i - 1]} to below {cut}").Append($"{name} {cuts[^1]} and more");

    internal static string Count(int n) => n.ToString("N0", CultureInfo.InvariantCulture);
}

/// <summary>The newest run of a program, as m6h_own_view_read has it. <paramref name="View"/> is what the host says that it is
/// for the panel: "drawn" when it drew the drawing, "none" when its program draws and there is no drawing of this run, and
/// null when it is another program's and the panel says and does nothing about it.</summary>
public sealed record OwnRun(ulong Job, string Row, string Status, string? View, string? Code, string? Detail)
{
    public OwnStand? Stands { get; init; }

    /// <summary>Whether the solver ended it. One that stood at a limit ends as failed all the same.</summary>
    public bool Stopped { get; init; }
}

/// <summary>Where a run stands still at a limit (the owner's answer of 31 December 2026, Q9.7): the number of the share that a press gives it, and
/// what one run may take, in the host's words.</summary>
public sealed record OwnStand(ulong Share, string Detail);

/// <summary>The script that waits for the solver's click: the number of this wait, its row, the name of the parameter that the
/// click fills, what that is (piece, place, orbit, cell or cap), and the inputs that it has.</summary>
public sealed record OwnAsk(ulong Number, string Row, string Name, string Kind, IReadOnlyList<(string Name, long Value)> Given)
{
    public string Text => $"{OwnView.Name(Row)} wants {(Kind == "orbit" ? "an" : "a")} {Kind}{(Name == Kind ? "" : $" ({Name})")}: click one";
    /// <summary>What it has so far, and the way out.</summary>
    public string More => string.Concat(Given.Select(one => $"{one.Name} is {one.Value.ToString(CultureInfo.InvariantCulture)}. ")) + "A row or a mark in Script panel 1 is one too. Esc: none.";
}

/// <summary>What the solver gave it: a row of the drawing <paramref name="Drawing"/>, or with 0 the piece whose sticker they
/// clicked in the puzzle's picture of <paramref name="Revision"/>; for a cell or a cap that is the sticker's slot.</summary>
public readonly record struct OwnGift(ulong Drawing, uint Id, ulong Revision);

/// <summary>What the panel asks of the host each frame. No call waits.</summary>
public interface IOwnViewHost
{
    /// <summary>The number of the last change; it stays as it is while keys hold the session. False: the host does not answer.</summary>
    bool Status(ref ulong change);
    /// <summary>The newest run and what is shown, or null when the host refuses it; <c>Later</c> while keys hold the session.</summary>
    (string? Answer, bool Later) Read();
    /// <summary>A drawing, or null when it is no longer shown.</summary>
    string? Drawing(ulong generation);
}

/// <summary>What the panel shows, and where. It holds for one session: the host's answer replaces it, and a drawing that the
/// host no longer shows leaves nothing behind.</summary>
public sealed class OwnView
{
    /// <summary>One thing that the panel says: what kind it is (busy, error, stale, cut, empty, info, or count for the numbers that change with a press), in words, and more for its tooltip.</summary>
    public readonly record struct Said(string Kind, string Text, string? More = null);
    private readonly record struct Place(double Zoom, double X, double Y, double Width, double Height);
    private const double Smallest = 1, Largest = 64, Step = 1.25, EndRing = 3;
    /// <summary>The numbers of one mark in the buffer of a coloured two-dimensional multimesh.</summary>
    public const int Stride = 12;
    public const string ProgramAuthor = "program", PoseTreeRow = "jumble.pose_tree", AgainRow = "program.again";

    public static (string? Piece, bool Right, string? Error) ParsePoseTreeArgument(string? argument, uint? selectedPiece)
    {
        string text = (argument ?? "").Trim();
        string? Selected() => selectedPiece is uint p ? p.ToString(CultureInfo.InvariantCulture) : null;
        if (text.Length == 0)
            return Selected() is { } s ? (s, false, null) : (null, false, "select a piece or name one, as in O33.C64.d");
        string[] parts = text.Split(new[] { ' ', '\t', ':' }, StringSplitOptions.RemoveEmptyEntries);
        if (parts.Length == 1)
        {
            if (string.Equals(parts[0], "left", StringComparison.OrdinalIgnoreCase))
                return Selected() is { } s ? (s, false, null) : (null, false, "select a piece or name one, as in O33.C64.d");
            if (string.Equals(parts[0], "right", StringComparison.OrdinalIgnoreCase))
                return Selected() is { } s ? (s, true, null) : (null, false, "select a piece or name one, as in O33.C64.d");
            return (parts[0], false, null);
        }
        if (parts.Length == 2)
        {
            if (string.Equals(parts[1], "left", StringComparison.OrdinalIgnoreCase)) return (parts[0], false, null);
            if (string.Equals(parts[1], "right", StringComparison.OrdinalIgnoreCase)) return (parts[0], true, null);
            return (null, false, $"unknown side '{parts[1]}': use left or right");
        }
        return (null, false, "name a piece and optionally left or right");
    }

    public OwnDrawing? Drawing { get; private set; }
    public OwnRun? Run { get; private set; }
    /// <summary>The row that drew it, why the drawing is out of date or null, and the parameter that takes marked rows or null.</summary>
    public string? Row { get; private set; }
    public string? Stale { get; private set; }
    public string? Takes { get; private set; }
    /// <summary>The script that waits for a click, or null; and the script that one key runs again, or null before the first.</summary>
    public OwnAsk? Asks { get; private set; }
    public string? Last { get; private set; }
    /// <summary>The controls of the active scripts as the host writes them (<c>ScriptControls.Of</c> in the editor), or null.</summary>
    public string? Inputs { get; private set; }
    /// <summary>What the solver gave the script that waits, until the host has it (<see cref="Took"/>).</summary>
    public OwnGift? Gift { get; private set; }
    /// <summary>The mark in focus, as an index of the drawing's marks, or -1.</summary>
    public int Focus { get; private set; } = -1;
    /// <summary>The marked rows, in the order in which they were marked.</summary>
    public IReadOnlyList<int> Marked => marked;
    /// <summary>The marks that the last picture left out because they are outside the panel.</summary>
    public int Outside { get; private set; }
    /// <summary>The box that is being drawn, or null.</summary>
    public (double X, double Y, double ToX, double ToY)? Band { get; private set; }
    /// <summary>A table's row, and its head, in pixels.</summary>
    public double RowHeight { get; set; } = 20;

    private readonly List<int> marked = new();
    // The number of the host's answer that is shown, 0 for none.
    private ulong change;
    private Place now = new(1, 0, 0, 0, 0);
    // What the last picture was made of: the presses are of this one.
    private (ulong Generation, Place Place) seen;
    // The wait that the solver sees, and the clicks in the views up to now.
    private ulong? asked;
    private int clicks;

    /// <summary>Follows the host, once a frame: one number is asked, and only another number is read further. True when there is
    /// something new to show.</summary>
    public bool Follow(IOwnViewHost host)
    {
        ulong number = change;
        if (!host.Status(ref number)) return Lose();
        if (number == change) return false;
        (string? answer, bool later) = host.Read();
        if (later) return false;
        change = number;
        if (answer == null) return Lose();
        Read(answer, host.Drawing);
        return true;
    }

    // K2 P7.41: a drawing of another author whose consent the solver took back. The host leaves it until its row is pressed, and the window does not.
    private ulong? hides;
    public bool Withdraw()
    {
        if (Drawing is not { Author: "imported" } gone) return false;
        hides = gone.Generation; Clear();
        return true;
    }

    // A host that does not answer: nothing of it is shown as the present.
    private bool Lose()
    {
        bool had = Drawing != null || Run != null || Asks != null;
        Forget();
        return had;
    }

    /// <summary>Takes the answer of m6h_own_view_read. <paramref name="drawing"/> gives a drawing's own answer, or null when the
    /// host shows it no longer. A new drawing of the same program keeps the place and none of the marked rows.</summary>
    public void Read(string answer, Func<ulong, string?> drawing)
    {
        using JsonDocument document = J.Parse(answer);
        JsonElement run = document.RootElement.GetProperty("run"), shown = document.RootElement.GetProperty("drawing");
        static string? Text(JsonElement of, string name) => of.GetProperty(name) is { ValueKind: JsonValueKind.String } text ? text.GetString() : null;
        Run = run.ValueKind == JsonValueKind.Null ? null : new OwnRun(run.GetProperty("job").GetUInt64(), Text(run, "row")!, Text(run, "status")!,
            Text(run, "view"), Text(run, "code"), Text(run, "detail"))
        {
            Stands = run.TryGetProperty("stands", out JsonElement stands) && stands.ValueKind == JsonValueKind.Object ? new OwnStand(stands.GetProperty("share").GetUInt64(), Text(stands, "detail")!) : null,
            Stopped = run.TryGetProperty("stopped", out JsonElement stopped) && stopped.ValueKind == JsonValueKind.True,
        };
        JsonElement asks = document.RootElement.GetProperty("asks"), again = document.RootElement.GetProperty("again");
        Asks = asks.ValueKind == JsonValueKind.Null ? null : new OwnAsk(asks.GetProperty("number").GetUInt64(), Text(asks, "row")!, Text(asks, "name")!, Text(asks, "kind")!,
            asks.GetProperty("given").EnumerateArray().Select(one => (one[0].GetString()!, one[1].GetInt64())).ToArray());
        Inputs = document.RootElement.TryGetProperty("inputs", out JsonElement inputs) ? inputs.GetRawText() : null;
        Last = again.ValueKind == JsonValueKind.Null ? null : Text(again, "row");
        if (shown.ValueKind == JsonValueKind.Null) { Clear(); return; }
        ulong generation = shown.GetProperty("generation").GetUInt64(); if (generation == hides) { Clear(); return; }
        string row = Text(shown, "row")!;
        if (Drawing?.Generation != generation)
        {
            (string? before, string? layout) = (Row, Drawing?.Layout);
            Clear();
            if (drawing(generation) is not { } whole) return;
            Drawing = OwnDrawing.Parse(generation, whole);
            if (row != before || Drawing.Layout != layout) Fit();
        }
        (Row, Stale, Takes) = (row, Text(shown, "stale"), Text(shown, "takes"));
    }

    private void Clear()
    {
        (Drawing, Row, Stale, Takes, Focus, Band, Outside) = (null, null, null, null, -1, null, 0);
        marked.Clear();
    }

    /// <summary>The session or the host is gone: nothing of it stays, and its next answer is read whatever its number.</summary>
    public void Forget() { Clear(); (Run, Asks, Last, Gift, Inputs, Share, stood) = (null, null, null, null, null, null, default); seen = default; change = 0; Fit(); }

    // ---- a run that stands still at a limit

    public const string ShareWord = "Run on", ShareTip = "Run on and Stop are in Script panel 1.";
    /// <summary>How long a question stands before a press can be the answer to it, in seconds: the second press of two quick ones was
    /// for the question before.</summary>
    public const double ShareSettle = .4;
    // The question that is shown: its run, its number, since when it is shown, and whether the solver gave this share.
    private (ulong Job, ulong Share, double Since, bool Given) stood;

    /// <summary>The run that stands still, whatever its program is, or null. It stands until the solver gives it a share or stops it.</summary>
    public OwnRun? Standing => Run is { Status: "running", Stands: not null } run ? run : null;

    /// <summary>Which run stands, at what, and what a press does; null while none stands.</summary>
    public string? StandsText => Standing is { Stands: { } stands } run ? $"{Name(run.Row)} stands still: {stands.Detail}. {ShareWord} gives it as many again." : null;

    /// <summary>Whether a press gives a share now. A given share is not given twice, however long the host takes.</summary>
    public bool CanShare => Asked is { } asked && asked == (stood.Job, stood.Share) && !stood.Given;
    private (ulong Job, ulong Share)? Asked => Standing is { Stands: { } stands } run ? (run.Job, stands.Share) : null;

    /// <summary>The share that the solver gave and the host has not had yet: the run and the share's number.</summary>
    public (ulong Job, ulong Share)? Share { get; private set; }

    /// <summary>Once a frame, after <see cref="Follow"/>: a question that was not shown before stands from now on.</summary>
    public void Stood(double now) { if (Asked is { } asked && asked != (stood.Job, stood.Share)) stood = (asked.Job, asked.Share, now, false); }

    /// <summary>The solver pressed the button. Nothing else gives a share.</summary>
    public void GiveShare(double now)
    {
        if (!CanShare || now - stood.Since < ShareSettle) return;
        (Share, stood.Given) = (Asked, true);
    }

    /// <summary>The press went to the host. One that it did not take gave nothing, so the solver may press again.</summary>
    public void TookShare(bool given) { Share = null; stood.Given = given; }

    // ---- what a script waits for

    /// <summary>Once a frame, after <see cref="Follow"/>: how many clicks the views had so far, and the piece that the last one
    /// chose with the revision of its picture, or null. Only a click after the wait was shown is for the script that waits.
    /// slot: that of the sticker under the click, which names a cell.</summary>
    public void Clicked(int count, (uint Piece, ulong Revision)? chosen, uint? slot = null)
    {
        if (Asks?.Number != asked) (asked, Gift) = (Asks?.Number, null);
        else if (count != clicks && Asks != null) Gift = chosen is { } one && (Asks.Kind is "cell" or "cap" ? slot : one.Piece) is { } id ? new OwnGift(0, id, one.Revision) : null;
        clicks = count;
    }

    /// <summary>The answer of m6h_own_view_give and m6h_own_view_again: the row to send directly after it, or null while the script
    /// wants more.</summary>
    public static string? Ready(string answer)
    {
        using JsonDocument document = J.Parse(answer);
        return document.RootElement.GetProperty("ready").GetBoolean() ? document.RootElement.GetProperty("row").GetString() : null;
    }

    /// <summary>The host was told of the gift: it is given once.</summary>
    public void Took() => Gift = null;

    private void Offer() { if (Asks != null && Focus >= 0 && Drawing is not { ProgramView: true }) Gift = new OwnGift(Drawing!.Generation, (uint)Drawing.Marks[Focus].Row, 0); }

    // ---- where things stand

    public void Resize(double width, double height) { now = now with { Width = width, Height = height }; Move(0, 0); }

    public void Fit() => now = now with { Zoom = 1, X = 0, Y = 0 };

    /// <summary>Zooms by steps and leaves the point (x, y) where it is. A table does not zoom.</summary>
    public void Zoom(double steps, double x, double y)
    {
        if (Drawing is not { Table: false }) return;
        double zoom = Math.Clamp(now.Zoom * Math.Pow(Step, steps), Smallest, Largest), by = zoom / now.Zoom;
        double left = x - now.Width / 2, top = y - now.Height / 2;
        now = now with { Zoom = zoom, X = left - (left - now.X) * by, Y = top - (top - now.Y) * by };
        Move(0, 0);
    }

    public void Move(double x, double y)
    {
        if (Drawing is not { } drawing) return;
        if (drawing.Table)
        {
            now = now with { X = 0, Y = Math.Clamp(now.Y + y, Math.Min(0, now.Height - RowHeight * (drawing.Marks.Count + 1)), 0) };
            return;
        }
        double wide = drawing.Width * Scale(drawing, now) / 2, high = drawing.Height * Scale(drawing, now) / 2;
        now = now with { X = Math.Clamp(now.X + x, -wide, wide), Y = Math.Clamp(now.Y + y, -high, high) };
    }

    private static double Scale(OwnDrawing drawing, in Place at) => Math.Min(at.Width / drawing.Width, at.Height / drawing.Height) * at.Zoom;

    // The box of a mark on the panel: of the drawing's square, of the frame around it, and of the hit.
    private (double Left, double Top, double Right, double Bottom) Box(OwnDrawing drawing, int mark, in Place at)
    {
        if (drawing.Table)
        {
            double top = at.Y + RowHeight * (mark + 1);
            return (0, top, at.Width, top + RowHeight);
        }
        OwnMark of = drawing.Marks[mark]; (double x, double y) = Middle(drawing, mark, at);
        double scale = Scale(drawing, at), round = of.Anchor >= 0 ? EndRing : 0, half = 2 * of.Units + 1 + round, tall = half;
        if (drawing.Layout == "caps")
            (half, tall) = (Math.Max(1, drawing.CellWidth * drawing.Width * scale / 2 - .5), Math.Max(1, drawing.CellHeight * drawing.Height * scale / 2 - .5));
        return (x - half, y - tall, x + half, y + tall);
    }

    private static (double X, double Y) Middle(OwnDrawing drawing, int mark, in Place at)
    {
        OwnMark of = drawing.Marks[mark]; double scale = Scale(drawing, at);
        return (at.Width / 2 + at.X + (of.X - .5) * drawing.Width * scale, at.Height / 2 + at.Y + (.5 - of.Y) * drawing.Height * scale);
    }

    private bool Within((double Left, double Top, double Right, double Bottom) box, in Place at) =>
        box.Right > 0 && box.Bottom > (Drawing!.Table ? RowHeight : 0) && box.Left < at.Width && box.Top < at.Height;

    /// <summary>A mark's box as it is now, for the frames around the focus and the marked rows; null outside the panel.</summary>
    public (double Left, double Top, double Right, double Bottom)? BoxOf(int mark)
    {
        if (Drawing is not { } drawing || mark < 0 || mark >= drawing.Marks.Count) return null;
        var box = Box(drawing, mark, now);
        return Within(box, now) ? box : null;
    }

    /// <summary>The first and the last row of a table that the panel shows.</summary>
    public (int First, int Last) TableRows => Drawing is not { Table: true } drawing ? (0, -1) : (Math.Clamp((int)(-now.Y / RowHeight), 0, drawing.Marks.Count),
        Math.Min(drawing.Marks.Count - 1, (int)Math.Ceiling((now.Height - now.Y) / RowHeight) - 2));

    /// <summary>Makes the picture that the panel draws now. It writes one square for each filled mark inside the panel, in the
    /// record's order (<see cref="Stride"/> numbers: two axes and the middle, then the ink), and lists the marks that have an
    /// outline. Presses are of this picture from now on. The answer is the number of squares.</summary>
    public int Picture(float[] squares, IReadOnlyList<(float R, float G, float B)> inks, List<int> outlines)
    {
        outlines.Clear(); Outside = 0;
        if (Drawing is not { } drawing) { seen = default; return 0; }
        seen = (drawing.Generation, now);
        int count = 0;
        for (int i = 0; i < drawing.Marks.Count; i++)
        {
            var box = Box(drawing, i, now);
            if (!Within(box, now)) { Outside++; continue; }
            OwnMark mark = drawing.Marks[i];
            if (mark.Hollow) { outlines.Add(i); continue; }
            if (drawing.Table) continue;
            var to = squares.AsSpan(Stride * count++, Stride); var ink = inks[mark.Ink];
            to[0] = (float)(box.Right - box.Left); to[1] = 0; to[2] = 0; to[3] = (float)((box.Left + box.Right) / 2);
            to[4] = 0; to[5] = (float)(box.Bottom - box.Top); to[6] = 0; to[7] = (float)((box.Top + box.Bottom) / 2);
            to[8] = ink.R; to[9] = ink.G; to[10] = ink.B; to[11] = 1;
        }
        return count;
    }

    /// <summary>The two ends of each edge on the panel, four numbers each, without the edges that lie outside it.</summary>
    public int Lines(float[] ends)
    {
        if (Drawing is not { Table: false } drawing) return 0;
        int count = 0;
        foreach ((int from, int to) in drawing.Edges)
        {
            (double x, double y) = Middle(drawing, from, now); (double tx, double ty) = Middle(drawing, to, now);
            if (Math.Max(x, tx) < 0 || Math.Max(y, ty) < 0 || Math.Min(x, tx) > now.Width || Math.Min(y, ty) > now.Height) continue;
            ends[count++] = (float)x; ends[count++] = (float)y; ends[count++] = (float)tx; ends[count++] = (float)ty;
        }
        return count / 4;
    }

    // ---- which mark

    /// <summary>The marks under a point of the picture that was drawn last, the topmost first; none when that picture is not of
    /// the present drawing.</summary>
    public IReadOnlyList<int> Under(double x, double y)
    {
        var under = new List<int>();
        if (Drawing is not { } drawing || seen.Generation != drawing.Generation || drawing.Table && y < RowHeight) return under;
        for (int i = drawing.Marks.Count - 1; i >= 0; i--)
        {
            var box = Box(drawing, i, seen.Place);
            if (Within(box, seen.Place) && x >= box.Left && x < box.Right && y >= box.Top && y < box.Bottom) under.Add(i);
        }
        return under;
    }

    /// <summary>A press: the topmost mark under it gets the focus, a second press there the one behind it. With
    /// <paramref name="mark"/> the mark in focus there is marked, or no longer. While a script waits, a press gives it the mark in
    /// focus there, or else the topmost. False where there is none.</summary>
    public bool Press(double x, double y, bool mark)
    {
        bool program = Drawing is { ProgramView: true };
        if (program) mark = false;
        IReadOnlyList<int> under = Under(x, y);
        if (under.Count == 0) { if (!mark) Focus = -1; return false; }
        int at = under.ToList().IndexOf(Focus);
        if (at < 0 || !mark && (Asks == null || program)) Focus = under[(at + 1) % under.Count];
        if (mark) Toggle(Focus); else Offer();
        return true;
    }

    private void Toggle(int mark)
    {
        int row = Drawing!.Marks[mark].Row;
        if (!marked.Remove(row)) marked.Add(row);
    }

    public void Unmark() => marked.Clear();

    /// <summary>Draws the box from (x, y); <see cref="EndBand"/> marks every mark whose middle is in it.</summary>
    public void DragBand(double x, double y) { if (Drawing is not { ProgramView: true }) Band = Band is { } band ? band with { ToX = x, ToY = y } : (x, y, x, y); }

    public void EndBand()
    {
        if (Band is not { } band || Drawing is not { ProgramView: false } drawing) { Band = null; return; }
        Band = null;
        if (seen.Generation != drawing.Generation) return;
        (double left, double right) = (Math.Min(band.X, band.ToX), Math.Max(band.X, band.ToX));
        (double top, double bottom) = (Math.Min(band.Y, band.ToY), Math.Max(band.Y, band.ToY));
        var have = marked.ToHashSet();
        for (int i = 0; i < drawing.Marks.Count; i++)
        {
            var box = Box(drawing, i, seen.Place); (double x, double y) = ((box.Left + box.Right) / 2, (box.Top + box.Bottom) / 2);
            // Only what is seen: a middle outside the panel is not in the box, however far the pointer went. A table's rows go
            // by their height alone.
            bool within = Within(box, seen.Place) && y >= Math.Max(top, 0) && y <= Math.Min(bottom, seen.Place.Height)
                && (drawing.Table || x >= Math.Max(left, 0) && x <= Math.Min(right, seen.Place.Width));
            if (within && have.Add(drawing.Marks[i].Row)) marked.Add(drawing.Marks[i].Row);
        }
    }

    /// <summary>A key of the panel, by its name. False: the panel does nothing with it, and it goes on. Left and Up, Right and
    /// Down, Home and End go through the marks in the record's order, with Shift they mark what they pass; with Ctrl they move the
    /// picture. Space marks the mark in focus, Enter gives it to the script that waits. Plus, Minus and 0 zoom around it and fit.
    /// Escape ends one thing at a time.</summary>
    public bool Key(string key, bool shift, bool ctrl)
    {
        if (ctrl && key is not ("Left" or "Up" or "Right" or "Down")) return false;
        if (key == "Escape")
        {
            if (Band != null) Band = null;
            else if (marked.Count > 0) marked.Clear();
            else if (Focus >= 0) Focus = -1;
            else return false;
            return true;
        }
        if (Drawing is not { } drawing || drawing.Marks.Count == 0) return false;
        int last = drawing.Marks.Count - 1, by = key is "Left" or "Up" ? -1 : 1;
        switch (key)
        {
            case "Left" or "Right" when ctrl: Move(-by * now.Width / 8, 0); return true;
            case "Up" or "Down" when ctrl: Move(0, -by * now.Height / 8); return true;
            case "Left" or "Up" or "Right" or "Down" or "Home" or "End":
                int to = key switch { "Home" => 0, "End" => last, _ => Focus < 0 ? (by > 0 ? 0 : last) : Math.Clamp(Focus + by, 0, last) };
                if (shift && !drawing.ProgramView)
                {
                    int from = Focus < 0 ? to : Focus; var have = marked.ToHashSet();
                    for (int i = from; ; i += Math.Sign(to - from)) { if (have.Add(drawing.Marks[i].Row)) marked.Add(drawing.Marks[i].Row); if (i == to) break; }
                }
                Focus = to; Show(drawing);
                return true;
            case "Space" when Focus >= 0 && !drawing.ProgramView: Toggle(Focus); return true;
            case "Enter" or "KpEnter" when Focus >= 0 && Asks != null && !drawing.ProgramView: Offer(); return true;
            case "Plus" or "Minus" when !drawing.Table:
                (double x, double y) = Focus >= 0 ? Middle(drawing, Focus, now) : (now.Width / 2, now.Height / 2);
                Zoom(key == "Plus" ? 1 : -1, x, y); return true;
            case "0": Fit(); return true;
            default: return false;
        }
    }

    // Moves the picture so far that the mark in focus is inside it.
    private void Show(OwnDrawing drawing)
    {
        var box = Box(drawing, Focus, now); double head = drawing.Table ? RowHeight : 0;
        double x = drawing.Table ? 0 : box.Left < 0 ? -box.Left : box.Right > now.Width ? now.Width - box.Right : 0;
        Move(x, box.Top < head ? head - box.Top : box.Bottom > now.Height ? now.Height - box.Bottom : 0);
    }

    // ---- what is said

    /// <summary>Why the marked rows cannot go into a run, or null.</summary>
    public string? NoInput => Drawing == null ? "nothing is drawn"
        : Drawing.ProgramView ? "this is the program's own view, not a script"
        : Takes == null ? "the program takes no marked rows: it needs one parameter of the type List<Nat>"
        : Stale != null ? "the drawing is out of date: run it again first" : marked.Count == 0 ? "no row is marked" : null;

    public bool Busy => Run is { Status: "running", View: not null };

    /// <summary>Whether Stop has a run to stop here: one that draws, or one that stands still.</summary>
    public bool Stops => Busy || Standing != null;

    /// <summary>The job name for <see cref="SessionJobs.Named"/> while it can be stopped: "view:&lt;job&gt;" for a pose tree, else "&lt;job&gt;".</summary>
    public string? BusyJob => !Stops ? null : (Run!.Row == PoseTreeRow ? "view:" : "") + Run.Job.ToString(CultureInfo.InvariantCulture);

    /// <summary>Why <c>program.again</c> in command search is closed, or null.</summary>
    public string? NoAgain => Asks is { } asks ? asks.Text
        : Drawing is { ProgramView: true } ? "this is the program's own view, not a script; ask for Pose tree again"
        : Last == null ? "no script has run in this solve" : null;

    /// <summary>The row that "Run again" runs, the one place that decides it, or null: the program whose drawing is shown, or
    /// with none the newest run's when that was to draw and gave nothing else. Never another program's, and none while one
    /// that draws is at work or a script waits.</summary>
    public string? Again => Busy || Asks != null || Drawing is { ProgramView: true } || Row == PoseTreeRow ? null
        : Row ?? (Run is { Row: not PoseTreeRow, View: "drawn" } or { Row: not PoseTreeRow, View: "none", Status: not "completed" } ? Run.Row : null);

    /// <summary>A row's program in words.</summary>
    public static string Name(string row) => row == PoseTreeRow ? "Pose tree" : row.StartsWith("tool.", StringComparison.Ordinal) ? row[5..] : row;

    /// <summary>What the panel says now, the most urgent first. Nothing that is missing from the picture goes unsaid.</summary>
    public IReadOnlyList<Said> Says()
    {
        var said = new List<Said>();
        if (Asks is { } asks) said.Add(new("asks", asks.Text + ".", asks.More));
        if (StandsText is { } stands) said.Add(new("asks", stands));
        static string S(int n, string one, string many) => OwnDrawing.Count(n) + " " + (n == 1 ? one : many);
        if (Run is { View: not null } run)
        {
            string name = Name(run.Row);
            if (run.Status == "running" && Standing == null) said.Add(new("busy", name + " is running" + (Drawing == null ? "." : "; this is the drawing before it.")));
            else if (run.Status == "failed") said.Add(new("error", $"{name} drew nothing: {run.Detail}", run.Code));
            else if (run.Status == "void") said.Add(new("error", $"{name} drew nothing that holds: {run.Detail}", run.Code));
            else if (run is { Status: "completed", View: "none" }) said.Add(new("info", name + " drew nothing this time."));
            else if (run.Status == "cancelled") said.Add(new("info", name + " was stopped" + (Drawing == null ? "." : "; this is the drawing before it.")));
        }
        if (Drawing is not { } drawing)
        {
            if (said.Count == 0) said.Add(new("empty", "Nothing is drawn. Run a program of your own that publishes a view: it is shown here."));
            return said;
        }
        if (drawing.ProgramView) said.Add(new("info", "Program view (not a script)."));
        if (Stale != null) said.Add(new("stale", "Out of date: " + Stale + "."));
        if (drawing.Rows == 0) said.Add(new("empty", "The program published a view without rows."));
        if (drawing.Incomplete > 0)
            said.Add(new("cut", $"Cut off: {S(drawing.Incomplete, "row is", "rows are")} incomplete, so there is more than is drawn." + (drawing.Stated is { } stated ? " " + stated : "")));
        if (drawing.Unplaced.Count > 0)
            said.Add(new("cut", $"{S(drawing.Unplaced.Count, "row has", "rows have")} no place in the drawing: {string.Join(", ", drawing.Unplaced.Take(3))}"
                + (drawing.Unplaced.Count > 3 ? $" and {OwnDrawing.Count(drawing.Unplaced.Count - 3)} more" : "") + ".", string.Join("\n", drawing.Unplaced.Take(100))));
        if (drawing.LooseEdges > 0)
            said.Add(new("cut", drawing.Table ? $"A table draws no edges: {S(drawing.LooseEdges, "edge is", "edges are")} not shown."
                : $"{S(drawing.LooseEdges, "edge leads", "edges lead")} to a row without a place and {(drawing.LooseEdges == 1 ? "is" : "are")} not drawn."));
        if (Outside > 0) said.Add(new("count", $"{OwnDrawing.Count(Outside)} of {(drawing.Table ? S(drawing.Marks.Count, "row is", "rows are") : S(drawing.Marks.Count, "mark is", "marks are"))} outside the panel."));
        if (marked.Count > 0) said.Add(new("count", S(marked.Count, "row is", "rows are") + " marked."));
        return said;
    }

    /// <summary>ADR-D01.4 item 4, the way from a drawing to its source: which of the open scripts drew it, and the line and the
    /// column there. <paramref name="pick"/> is the host's answer about the mark in focus, whose line it is then; without one it is
    /// the line where the program begins. Null: no open script is the text of the run that drew, whatever its module's name is.</summary>
    public static (int Script, int Line, int Column)? Where(OwnDrawing drawing, string? pick, IReadOnlyList<string> scripts)
    {
        int of = Enumerable.Range(0, scripts.Count).FirstOrDefault(i => Drew(drawing, scripts[i]), -1);
        if (of < 0) return null;
        (int Line, int Column)? drew = null;
        if (pick != null)
        {
            using JsonDocument document = J.Parse(pick); JsonElement source = document.RootElement.GetProperty("source");
            if (source.ValueKind == JsonValueKind.Object) drew = (source.GetProperty("line").GetInt32(), source.GetProperty("column").GetInt32());
        }
        if (drew is { } at) return (of, at.Line, at.Column);
        string entry = drawing.Name[(drawing.Module.Length + 1)..];
        return (of, Math.Max(1, 1 + Array.FindIndex(scripts[of].Split('\n'), line => Regex.IsMatch(line, @"^\s*export\s+\w+\s+" + Regex.Escape(entry) + @"\b"))), 1);
    }

    // Whether the run that drew was of this text. The editor hands a text over with its own line ends.
    private static bool Drew(OwnDrawing drawing, string script) => new[] { script, script.Replace("\r\n", "\n") }.Any(text => Document.Hash(System.Text.Encoding.UTF8.GetBytes(text)) == drawing.Source);

    /// <summary>What is said where <see cref="Where"/> finds no script: the open ones of the module are other versions, or there is
    /// none.</summary>
    public static string NotOpen(OwnDrawing drawing, IReadOnlyList<string> scripts) => scripts.Any(script => OwnModules.NameOf(script) == drawing.Module)
        ? "The open script is not the version that drew this: run it again first" : $"Its script is not open: open the file of the module {drawing.Module} first";

    /// <summary>The answer of m6h_own_view_pick in lines: what the mark is, what the record says of it, and where the program drew
    /// it. An answer about another mark than the one in focus says nothing.</summary>
    public IReadOnlyList<string> Details(string answer)
    {
        using JsonDocument document = J.Parse(answer); JsonElement root = document.RootElement;
        if (Drawing is not { } drawing || Focus < 0 || root.GetProperty("generation").GetUInt64() != drawing.Generation
            || root.GetProperty("row").GetInt32() != drawing.Marks[Focus].Row) return Array.Empty<string>();
        static string? Text(JsonElement of, string name) => of.GetProperty(name) is { ValueKind: JsonValueKind.String } text ? text.GetString() : null;
        JsonElement target = root.GetProperty("target"), source = root.GetProperty("source"); string kind = Text(target, "kind")!;
        var head = new List<string> { kind + " " + target.GetProperty("id").GetRawText() };
        if (root.TryGetProperty("piece_name", out JsonElement pn) && pn.ValueKind == JsonValueKind.String && pn.GetString() is { } pieceName) head.Add(pieceName);
        if (kind != "row") head.Add("row " + root.GetProperty("row").GetRawText());
        if (Text(root, "label") is { } label) head.Add(label);
        if (Text(root, "status") is { } status) head.Add(status);
        var lines = new List<string> { string.Join(", ", head) };
        lines.Add(string.Join("; ", root.GetProperty("fields").EnumerateArray().Select(field => field[0].GetString() + " = " + (field[1].GetString() ?? "none"))));
        if (source.ValueKind == JsonValueKind.Object)
            lines.Add($"{(Text(root, "attribution") == "executed_site" ? "Drawn by" : "Drawn by the program that begins at")} line {source.GetProperty("line").GetRawText()}: {Text(source, "text")}");
        else if (drawing.ProgramView)
            lines.Add("Program view (not a script)");
        return lines;
    }
}
