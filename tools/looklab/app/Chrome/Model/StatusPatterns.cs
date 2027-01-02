using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace Magic600.Chrome;

/// <summary>ADR-D01.65's scene cues, their priority and their byte indices. A mark is independent of the pattern.</summary>
public sealed class StatusPatterns
{
    public sealed record Entry(string Id, byte Code, string Shape, uint ShapeCode, string Colour, float Spacing, float Width, float Angle);
    public sealed record RoleEntry(string Id, byte Code, string Shape, uint ShapeCode, string Colour, float Width);
    public sealed class RoleTable
    {
        public IReadOnlyList<RoleEntry> Entries { get; }
        private RoleTable(IReadOnlyList<RoleEntry> entries) => Entries = entries;
        public static RoleTable Parse(string text, TokenSet tokens)
        {
            using var file = JsonDocument.Parse(text);
            var root = file.RootElement;
            if (root.GetProperty("format").GetString() != "magic600-role-styles/1")
                throw new InvalidDataException("unknown role style format");
            var table = root.GetProperty("roles");
            if (table.EnumerateObject().Count() != RoleIds.Length) throw new InvalidDataException("role table entry count");
            var entries = new RoleEntry[RoleIds.Length];
            for (var i = 0; i < RoleIds.Length; i++)
            {
                var row = table.GetProperty(RoleIds[i]);
                int shape = Array.IndexOf(RoleShapes, row.GetProperty("shape").GetString());
                string colour = row.GetProperty("colour").GetString() ?? "";
                if (shape < 0 || !tokens.Colours.ContainsKey(colour)) throw new InvalidDataException(RoleIds[i] + ": invalid role");
                entries[i] = new RoleEntry(RoleIds[i], (byte)(i + 1), RoleShapes[shape], (uint)(shape + 1), colour, Number(row, "width", RoleWidthMin, RoleWidthMax));
            }
            return new RoleTable(Array.AsReadOnly(entries));
        }
    }
    public sealed record Fixture(string State, int Cap, IReadOnlyList<int[]> Statuses);
    public readonly record struct PreviewFeed(byte[]? Moving, byte[]? Unchecked, byte[]? Stale);

    private static readonly string[] PatternIds = { "protected", "conflict", "unchecked_prefix", "preview", "stale" };
    private static readonly string[] MarkIds = { "orbit", "position", "identity", "block" };
    private static readonly string[] PatternShapes = { "hatch", "cross_hatch", "dots", "dashed_edge", "stripes" };
    private static readonly string[] MarkShapes = { "ring", "dot", "cross", "corner_ticks" };
    private static readonly string[] RoleIds = { "target", "wanted", "in_the_way" };
    private static readonly string[] RoleShapes = { "solid", "double", "broken" };
    // A piece carries one mark. A direct identity or position takes precedence over a block or an orbit.
    private static readonly int[] MarkOrder = { 0, 3, 1, 2 };
    public const string ProtectionRow = "protection.pick.set", SampleRow = "status.sample.show";
    public const byte Protected = 1, Conflict = 2, UncheckedPrefix = 3, Preview = 4, Stale = 5, JustMoved = 6;
    public const byte RoleNone = 0, RoleTarget = 1, RoleWanted = 2, RoleInTheWay = 3;
    public const float RoleWidthMin = 0.01f, RoleWidthMax = 0.25f;

    /// <summary>old: the pair of views says that the preview is out of date, though its picture still stands.</summary>
    public static PreviewFeed RepairFeed(Preview? preview, long revision, byte[]? moving, byte[]? prefix, bool old = false)
    {
        if (preview == null || moving == null) return default;
        if (old || preview.Status == PreviewStatus.Stale || (preview.Status == PreviewStatus.Ready && preview.Head != revision))
            return new(null, null, moving);
        return preview.Status == PreviewStatus.Ready ? new(moving, prefix, null) : default;
    }

    // ADR-D03 C3 (D03-C-13, D03-P-10 part): the sample status map. Sample data, authored and not computed from a solve:
    // for the bound sample state it names, the pieces each move of the sample draft stands for (move i stands for entry
    // i modulo their count) and the pieces a stale preview stands for.
    public const string SampleMapFormat = "magic600-d03-status-sample/1";
    public sealed record SampleMap(string State, IReadOnlyList<int[]> Moves, int[] Stale);

    public static SampleMap ReadSampleMap(string text, int pieceCount)
    {
        using var file = JsonDocument.Parse(text);
        var root = file.RootElement;
        if (!root.TryGetProperty("format", out var format) || format.GetString() != SampleMapFormat)
            throw new InvalidDataException("unknown status sample map format");
        if (!root.TryGetProperty("sample", out var sample) || sample.ValueKind != JsonValueKind.True)
            throw new InvalidDataException("a status sample map must be labelled as sample");
        string state = root.GetProperty("state").GetString() ?? "";
        if (state.Length == 0) throw new InvalidDataException("a status sample map needs a state");
        int[] Pieces(JsonElement list)
        {
            int[] set = list.EnumerateArray().Select(e => e.GetInt32()).ToArray();
            if (set.Length == 0 || set.Distinct().Count() != set.Length || set.Any(p => p < 0 || p >= pieceCount))
                throw new InvalidDataException("a status sample map needs nonempty lists of distinct, valid piece IDs");
            return set;
        }
        var moves = root.GetProperty("moves").EnumerateArray().Select(Pieces).ToArray();
        if (moves.Length == 0) throw new InvalidDataException("a status sample map needs the pieces of at least one move");
        return new SampleMap(state, moves, Pieces(root.GetProperty("stale")));
    }

    // The sample draft's preview as status feed, as RepairFeed gives the repair's: none without a preview; a stale one
    // marks the map's stale pieces; a ready one marks the pieces of its moves as moving and, at a prefix (the scrub
    // short of its last move), the pieces of the prefix's moves as an unchecked prefix. Impossible and refused previews
    // mark nothing. It reads the preview and changes nothing.
    public static PreviewFeed SampleFeed(SampleMap map, Preview? preview, int scrub, int pieceCount)
    {
        if (preview == null || preview.Moves.Count == 0) return default;
        byte[] Mask(int moves)
        {
            var mask = new byte[pieceCount];
            for (int i = 0; i < moves; i++) foreach (int piece in map.Moves[i % map.Moves.Count]) mask[piece] = 1;
            return mask;
        }
        if (preview.Status == PreviewStatus.Stale)
        {
            var stale = new byte[pieceCount];
            foreach (int piece in map.Stale) stale[piece] = 1;
            return new(null, null, stale);
        }
        if (preview.Status != PreviewStatus.Ready) return default;
        bool prefix = !preview.WholeOnly && scrub > 0 && scrub < preview.Moves.Count;
        return new(Mask(preview.Moves.Count), prefix ? Mask(scrub) : null, null);
    }

    // ADR-D03 C3 (D03-C-11; ADR-D01.46 and .65): the pieces a focus layer puts outside its pane, dimmed or hidden: every
    // piece that is not a member of the focused layer, except a protection conflict, which breaks through every focus
    // layer and stays fully visible. A layer never changes mechanical state; this only says what is drawn.
    public static bool[] Outside(int pieces, Func<int, bool> member, Func<int, bool> conflict)
    {
        var outside = new bool[pieces];
        for (int piece = 0; piece < pieces; piece++) outside[piece] = !member(piece) && !conflict(piece);
        return outside;
    }

    public static int[]?[] PreviewStatuses(int pieces, IEnumerable<int> protectedPieces, byte[]? slice, PreviewFeed repair)
    {
        bool Moves(int p) => slice?[p] > 0 || repair.Moving?[p] > 0;
        int[]?[] statuses = new int[PatternIds.Length][];
        statuses[Conflict - 1] = slice == null && repair.Moving == null ? null : protectedPieces.Where(Moves).ToArray();
        statuses[UncheckedPrefix - 1] = Indices(repair.Unchecked);
        var preview = repair.Unchecked == null ? repair.Moving : null;
        statuses[Preview - 1] = slice == null && preview == null ? null
            : Enumerable.Range(0, pieces).Where(p => slice?[p] > 0 || preview?[p] > 0).ToArray();
        statuses[Stale - 1] = Indices(repair.Stale);
        return statuses;

        int[]? Indices(byte[]? mask) => mask == null ? null : Enumerable.Range(0, pieces).Where(p => mask[p] > 0).ToArray();
    }
    // The marks are the rail's ProtectionKinds (Solving.cs): one type names the four kinds for the rail's locks and the
    // stickers. MarkCode gives a kind's code in channel 3's bits 3..5 (and the host's target kind); KindOf reads it back.
    public static byte MarkCode(ProtectionKinds kind) => kind switch
    {
        ProtectionKinds.Orbit => 1, ProtectionKinds.Position => 2, ProtectionKinds.Identity => 3, ProtectionKinds.Block => 4,
        _ => throw new ArgumentOutOfRangeException(nameof(kind), "a mark names exactly one protection kind"),
    };
    public static ProtectionKinds KindOf(byte code) => code switch
    {
        1 => ProtectionKinds.Orbit, 2 => ProtectionKinds.Position, 3 => ProtectionKinds.Identity, 4 => ProtectionKinds.Block,
        _ => ProtectionKinds.None,
    };

    private readonly int[] priority;
    public IReadOnlyList<Entry> Patterns { get; }
    public IReadOnlyList<Entry> Marks { get; }

    private StatusPatterns(Entry[] patterns, Entry[] marks, int[] priority)
    {
        Patterns = Array.AsReadOnly(patterns);
        Marks = Array.AsReadOnly(marks);
        this.priority = priority;
    }

    // These two D02 draft rows use labels on purpose, alongside the shared command icon manifest.
    public static string AddCommandLabels(string text)
    {
        var root = JsonNode.Parse(text)!;
        var labels = root["labelOnly"]!.AsArray();
        labels.Add(ProtectionRow);
        labels.Add(SampleRow);
        return root.ToJsonString();
    }

    public static StatusPatterns Parse(string text, TokenSet tokens)
    {
        using var file = JsonDocument.Parse(text);
        var root = file.RootElement;
        if (root.GetProperty("format").GetString() != "magic600-status-patterns/1")
            throw new InvalidDataException("unknown status pattern format");
        int[] priority = root.GetProperty("priority").EnumerateArray()
            .Select(e => Array.IndexOf(PatternIds, e.GetString())).ToArray();
        if (priority.Length != PatternIds.Length || priority[0] != Conflict - 1
            || priority.Contains(-1) || priority.Distinct().Count() != PatternIds.Length)
            throw new InvalidDataException("status priority needs each pattern once, with conflict first");
        return new StatusPatterns(
            ReadEntries(root.GetProperty("patterns"), PatternIds, PatternShapes, 2, 64, tokens, "just_moved"),
            ReadEntries(root.GetProperty("marks"), MarkIds, MarkShapes, 0.05f, 0.45f, tokens), priority);
    }

    private static Entry[] ReadEntries(JsonElement table, string[] ids, string[] shapes, float min, float max, TokenSet tokens, string? extraId = null)
    {
        int count = table.EnumerateObject().Count();
        bool hasExtra = extraId is not null && table.TryGetProperty(extraId, out _);
        if (count != ids.Length + (hasExtra ? 1 : 0))
            throw new InvalidDataException("the status table needs every entry once");
        var entries = new Entry[count];
        var used = new HashSet<int>();
        for (var i = 0; i < count; i++)
        {
            string id = i < ids.Length ? ids[i] : extraId!;
            var row = table.GetProperty(id);
            string? shape = row.GetProperty("shape").GetString();
            int shapeIndex = Array.IndexOf(shapes, shape);
            if (shapeIndex < 0 || (i < ids.Length && !used.Add(shapeIndex))) throw new InvalidDataException(id + ": unknown or repeated shape");
            string colour = row.GetProperty("colour").GetString() ?? "";
            if (!tokens.Colours.ContainsKey(colour)) throw new InvalidDataException(id + ": unknown colour token " + colour);
            entries[i] = new Entry(id, (byte)(i + 1), shapes[shapeIndex], (uint)(shapeIndex + 1), colour,
                Number(row, "spacing", min, max), Number(row, "width", 0.05f, 0.95f),
                Number(row, "angle", -MathF.PI, MathF.PI));
        }
        return entries;
    }

    private static float Number(JsonElement row, string key, float min, float max)
    {
        float value = row.GetProperty(key).GetSingle();
        if (!float.IsFinite(value) || value < min || value > max)
            throw new InvalidDataException("status geometry out of range: " + key);
        return value;
    }

    public static Fixture ReadFixture(string text, int pieceCount)
    {
        using var file = JsonDocument.Parse(text);
        var root = file.RootElement;
        if (root.GetProperty("format").GetString() != "magic600-status-fixture/1")
            throw new InvalidDataException("unknown status fixture format");
        string state = root.GetProperty("state").GetString() ?? "";
        int cap = root.GetProperty("cap").GetInt32();
        if (state.Length == 0 || cap < 0 || cap >= CorePlaces.Cells)
            throw new InvalidDataException("a status fixture needs a state and cap");
        var statuses = root.GetProperty("statuses");
        var sets = PatternIds.Select(id => statuses.GetProperty(id).EnumerateArray().Select(e => e.GetInt32()).ToArray()).ToArray();
        if (sets.Any(set => set.Length == 0 || set.Distinct().Count() != set.Length || set.Any(p => p < 0 || p >= pieceCount)))
            throw new InvalidDataException("a status fixture needs a nonempty list of distinct, valid piece IDs per pattern");
        return new Fixture(state, cap, sets);
    }

    public static RoleTable ParseRoles(string text, TokenSet tokens) => RoleTable.Parse(text, tokens);

    // Target occupant piece and wanted piece from solve.roles; in_the_way has no source yet.
    public static int[][] RolesOf(StripRoles? roles, int pieceCount) => new[]
    {
        roles?.Target is { Place.Piece: >= 0 and var t } && t < pieceCount ? new[] { t } : Array.Empty<int>(),
        roles?.Target is { Wanted: >= 0 and var w } && w < pieceCount ? new[] { w } : Array.Empty<int>(),
        Array.Empty<int>(),
    };

    // The core's channel 3: paint from lower to higher priority, preserving the non-overlapping bit fields.
    public byte[] Encode(int pieceCount, IReadOnlyList<int[]> patterns, IReadOnlyList<int[]> marks,
        int[]? justMoved = null, IReadOnlyList<int[]>? roles = null)
    {
        var bytes = new byte[pieceCount];
        if (justMoved != null) foreach (int piece in justMoved) bytes[piece] = JustMoved;
        foreach (int i in MarkOrder)
            foreach (int piece in marks[i]) bytes[piece] = (byte)((bytes[piece] & ~0x38) | ((i + 1) << 3));
        foreach (int i in priority.Reverse())
            foreach (int piece in patterns[i]) bytes[piece] = (byte)((bytes[piece] & ~7) | (i + 1));
        if (roles != null)
            for (int i = Math.Min(roles.Count, RoleIds.Length) - 1; i >= 0; i--)
                foreach (int piece in roles[i]) bytes[piece] = (byte)((bytes[piece] & 0x3f) | ((i + 1) << 6));
        return bytes;
    }
}
