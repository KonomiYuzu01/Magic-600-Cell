using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace Magic600.Chrome;

// What holds a turn or a word back (ADR-D01.10 and .65, revision 7): the closed layer, the turn of the word at which it happens, and the pieces,
// which both views outline and never dim; or the cap that a turn cannot take and the pieces that cross its cut. All of it is the
// host's answer: the window finds no reason by itself and gives none that the host did not. A view turns to a piece only by Look.

public enum HeldKind { Piece, Cap }

/// <summary>One piece or cap that is outlined, by the host's number.</summary>
public readonly record struct HeldThing(HeldKind Kind, int Id)
{
    public string Name => Kind == HeldKind.Cap ? CapNaming.Cell(Id) : PlaceNames.Piece(Id);
}

/// <summary>One reason. Layer: the closed layer's name. Orbit: an orbit that is locked by itself. Turn: at which turn of the word, 1 for the first,
/// or null where only the end of the word counts. More: how many further pieces the host counted and did not name.</summary>
public sealed record HeldReason(string Line, string? Layer, int? Orbit, int? Turn, IReadOnlyList<HeldThing> Things, long More)
{
    /// <summary>The host cannot say what the layer holds.</summary>
    public bool Unjudged { get; init; }
}

public sealed class HeldPiece
{
    // What the older receipts say of a lock: a code and no orbit. The codes are for the program; the screen has these words.
    private static readonly IReadOnlyDictionary<string, string> Older = new Dictionary<string, string>
    {
        ["KN2:protection.orbit_would_move"] = "It would move a locked orbit", ["KN2:protection.piece_would_move"] = "It would move a piece of a locked orbit",
    };

    // What the host writes of a word that a cap refuses (rust/c600-command/src/layer/preview.rs, blocked): the turn, and the cap by its number.
    private const string Blocked = "KN2:input.word_blocked_prefix";
    private static readonly Regex Cut = new(@"\bat prefix (?<turn>\d+): .*\bcap (?<cap>\d+)'s cut\b", RegexOptions.CultureInvariant);
    private const string Shut = " is closed and ";

    // What one word or one row was held back by, and beside what it was said. OfRow: it is as old as the row of steps when that changes.
    private sealed record Held(PairStand Of, ulong Preview, bool OfRow, IReadOnlyList<HeldReason> Reasons)
    {
        public static readonly Held None = new(default, 0, true, Array.Empty<HeldReason>());
        public bool At(PairStand now, ulong stands) => stands == Preview && (OfRow ? now : now with { Edition = Of.Edition }) == Of;
    }
    // The preview that stands, and the row that was refused last beside it. That one is another word, so neither takes the other's place.
    private Held word = Held.None, row = Held.None;
    private HashSet<int> pieces = new(), caps = new();

    /// <summary>What was refused last comes first, then what holds the preview back.</summary>
    public IReadOnlyList<HeldReason> Reasons { get; private set; } = Array.Empty<HeldReason>();
    public event Action? Changed;
    /// <summary>The solver asked to see this one. Nothing else turns a view to what holds a word back.</summary>
    public event Action<HeldThing>? Looked;

    /// <summary>Whether the views outline this piece. A piece that is outlined is not dimmed.</summary>
    public bool Holds(int piece) => pieces.Contains(piece);
    public IReadOnlyCollection<int> Outlined => pieces;
    /// <summary>Those of them that a closed layer or a locked orbit holds. What only crosses a cut is in no layer.</summary>
    public IReadOnlyCollection<int> Locked { get; private set; } = Array.Empty<int>();
    public bool HoldsCap(int cap) => caps.Contains(cap);
    /// <summary>A closed layer holds pieces back that the host counted or meant and did not name, or cannot be judged. A turn on the way can move
    /// such a piece and bring it home, and what the refused row would move is not what the preview moves: nothing tells which they are
    /// (<see cref="PairDim"/>).</summary>
    public bool Unnamed => word.Reasons.Any(reason => reason.Unjudged || reason.Turn != null && Some(reason)) || row.Reasons.Any(reason => reason.Unjudged || Some(reason));
    private static bool Some(HeldReason reason) => reason.More > 0 || reason.Things.Count == 0;

    /// <summary>
    /// The host's answer to a word: m6h_preview_result, or the receipt of a refused row as JSON. asked: what it was asked at; now: what stands
    /// now; stands: the number of the preview in the views, 0 for none; ofRow: the preview was built for the row of steps (PreviewPair.OfRow),
    /// and one that was not is none the older for a change there. False where the answer is of another state or names nothing that holds the word
    /// back; what stood before is then gone too, because it was of another word.
    /// </summary>
    public bool Take(string answer, PairStand asked, PairStand now, ulong stands, bool ofRow)
    {
        IReadOnlyList<HeldReason> read = (ofRow ? asked : asked with { Edition = now.Edition }) == now ? CommandReceipt.Tried(() => Read(answer)) ?? Array.Empty<HeldReason>() : Array.Empty<HeldReason>();
        Set(new(now, stands, ofRow, read), Held.None);
        return read.Count > 0;
    }

    /// <summary>
    /// The receipt of a row that was refused. It has the sentence of the refusal and no list: the first layer, its first piece and the turn,
    /// or the cap that cannot turn. False where it names nothing that holds a word back, and then what stood before stands on; so do the
    /// reasons of a preview, which are all of them, when its commit is refused for one.
    /// </summary>
    public bool Take(CommandReceipt receipt, PairStand now, ulong stands)
    {
        if (receipt.Outcome != CommandOutcome.Refused || OfRefusal(receipt.Code, receipt.Message) is not { } one) return false;
        bool commits = stands != 0 && receipt.Row is PreviewWords.CommitRow or WordCommit.Row;
        if (commits && word.At(now, stands) && word.Reasons.Any(had => one.Layer != null ? had.Layer == one.Layer : one.Things.Count == 0 || had.Things.Contains(one.Things[0]))) { Set(word, Held.None); return true; }
        Set(word.At(now, stands) ? word : Held.None, new(now, stands, true, new[] { one }));
        return true;
    }

    /// <summary>
    /// The host's answer to a turn of the row that has no picture (m6h_turn_held), or to a refused word of it: every closed layer that holds
    /// something of it, each with its pieces, or the cap whose cut is crossed. turn: what the window calls the one step, which the line names. It stands beside the preview's
    /// reasons, as a refused row's does. False where nothing holds the turn, or the answer does not read; then what stood before stands on.
    /// </summary>
    public bool TakeTurn(string answer, string? turn, PairStand now, ulong stands)
    {
        if (CommandReceipt.Tried(() => Read(answer, turn, true)) is not { Length: > 0 } read) return false;
        Set(word.At(now, stands) ? word : Held.None, new(now, stands, true, read));
        return true;
    }

    /// <summary>The locks are others now, or the solve is: nobody knows what holds the word or the turn back until it is asked for again.</summary>
    public void Forget() => Set(Held.None, Held.None);

    private static HeldReason? OfRefusal(string? code, string? message)
    {
        // A name may hold any words, so the last place is tried first at which the rest of the sentence reads.
        for (int at = message?.Length ?? 0; message != null && at > 0 && message.LastIndexOf(Shut, at - 1, StringComparison.Ordinal) is var found and > 0; at = found)
        {
            const string layer = "The layer ";
            if (!message.StartsWith(layer, StringComparison.Ordinal) || found < layer.Length) break;
            var named = new LockLayer(new LayerRef("", 0), null, message[layer.Length..found], true, 0, 0, Array.Empty<int>(), Array.Empty<LockGroup>(), null, null);
            if (LockTouch.OfRefusal(message, new[] { named }) is not { } touch) continue;
            // A set or a block that could not be changed: no turn and no word.
            if (touch.Group != null) return null;
            return touch.Why != null ? Blind(touch.Name, null, touch.Why) : Reason(touch.Name, null, touch.Step, touch.Pieces.Where(piece => piece < CorePlaces.Pieces).Select(piece => new HeldThing(HeldKind.Piece, piece)).ToArray(), touch.More);
        }
        if (code == Blocked && Cut.Match(message ?? "") is { Success: true } cut && Small(cut.Groups["cap"].Value) is { } cap && cap < CapLayout.Caps)
            return new HeldReason(RowWords.Plain(message)!, null, null, Small(cut.Groups["turn"].Value), new[] { new HeldThing(HeldKind.Cap, cap) }, 0);
        return code != null && Older.TryGetValue(code, out string? words) ? new HeldReason(words, null, null, null, Array.Empty<HeldThing>(), 0) : null;
    }
    private static int? Small(string text) => int.TryParse(text, NumberStyles.None, CultureInfo.InvariantCulture, out int number) ? number : null;

    /// <summary>One step of the window. Another state, another row or another preview has other reasons, or none.</summary>
    public void Follow(PairStand now, ulong stands)
    {
        Held Now(Held one) => one.Reasons.Count == 0 || one.At(now, stands) ? one : Held.None;
        Set(Now(word), Now(row));
    }

    /// <summary>"Look" at one thing of one reason. It asks for the view and changes nothing.</summary>
    public bool Look(int reason, int thing, UserEvent? asked)
    {
        if (asked == null || (uint)reason >= (uint)Reasons.Count || (uint)thing >= (uint)Reasons[reason].Things.Count) return false;
        Safe.Raise(Looked, Reasons[reason].Things[thing]);
        return true;
    }

    private void Set(Held preview, Held refused)
    {
        bool same = ReferenceEquals(preview.Reasons, word.Reasons) && ReferenceEquals(refused.Reasons, row.Reasons) || preview.Reasons.Count + refused.Reasons.Count + Reasons.Count == 0;
        (word, row) = (preview, refused);
        if (same) return;
        HeldReason[] now = refused.Reasons.Concat(preview.Reasons).ToArray(); Reasons = now;
        HashSet<int> Of(HeldKind kind) => now.SelectMany(reason => reason.Things).Where(thing => thing.Kind == kind).Select(thing => thing.Id).ToHashSet();
        (pieces, caps) = (Of(HeldKind.Piece), Of(HeldKind.Cap));
        Locked = now.Where(reason => reason.Layer != null || reason.Orbit != null).SelectMany(reason => reason.Things).Where(thing => thing.Kind == HeldKind.Piece).Select(thing => thing.Id).ToHashSet();
        Safe.Raise(Changed);
    }

    // ----- the host's three forms -----

    private static HeldReason[]? Read(string answer, string? turned = null, bool fresh = false)
    {
        using JsonDocument document = JsonDocument.Parse(answer);
        JsonElement root = document.RootElement;
        if (root.ValueKind != JsonValueKind.Object || fresh && root.TryGetProperty("stale", out JsonElement stale) && stale.ValueKind == JsonValueKind.True) return null;
        // A preview's answer has them in its value or its effect, a receipt in itself or in its error.
        JsonElement[] parts = new[] { "error", "value", "effect" }.Select(name => root.TryGetProperty(name, out JsonElement part) ? part : default)
            .Where(part => part.ValueKind == JsonValueKind.Object).Prepend(root).ToArray();
        JsonElement List(string name) => parts.Select(part => part.TryGetProperty(name, out JsonElement list) ? list : default)
            .FirstOrDefault(list => list.ValueKind == JsonValueKind.Array && list.GetArrayLength() > 0);

        if (List("touched") is { ValueKind: JsonValueKind.Array } touched) return touched.EnumerateArray().Select(one => Touched(one, turned)).ToArray();

        foreach (JsonElement part in parts)
            if (Number(part, "cap") is { } cap)
                return new[] { new HeldReason(RowWords.Plain(part.GetProperty("message").GetString())!, null, null, Number(part, "first_refused_prefix"),
                    Pieces(part, "blocked_by").Prepend(Thing(HeldKind.Cap, cap, CapLayout.Caps)).ToArray(), 0) };

        // Before the layers a preview names the locked orbits that it would move, and no piece.
        if (List("conflicts") is { ValueKind: JsonValueKind.Array } conflicts)
        {
            int? turn = parts.Select(part => Number(part, "first_refused_prefix")).FirstOrDefault(number => number != null);
            return conflicts.EnumerateArray().Select(one => Orbit(one.ValueKind == JsonValueKind.Object ? one.GetProperty("orbit").GetInt32() : one.GetInt32()))
                .Select(orbit => Reason(null, orbit, turn, Array.Empty<HeldThing>(), 0)).ToArray();
        }
        return parts.Select(part => part.TryGetProperty("code", out JsonElement code) && code.ValueKind == JsonValueKind.String ? Older.GetValueOrDefault(code.GetString()!) : null)
            .OfType<string>().Take(1).Select(line => new HeldReason(line, null, null, null, Array.Empty<HeldThing>(), 0)).ToArray();
    }

    private static HeldReason Touched(JsonElement one, string? turned)
    {
        string? layer = one.TryGetProperty("name", out JsonElement name) && name.ValueKind == JsonValueKind.String ? name.GetString() : null;
        // An orbit that is locked by itself has its own name there ("O03") and no record: it is no layer.
        int? orbit = Number(one, "orbit") is { } number ? Orbit(number) : null;
        if (orbit != null) layer = null;
        if (layer == null && orbit == null) throw new FormatException("a lock without a name");
        if (one.TryGetProperty("unjudged", out JsonElement why) && why.ValueKind == JsonValueKind.String)
            return Blind(layer, orbit, why.GetString());
        return Reason(layer, orbit, Number(one, "step"), Pieces(one, "pieces"), Number(one, "more") ?? 0, turned);
    }

    private static HeldReason Reason(string? layer, int? orbit, int? turn, HeldThing[] things, long more, string? turned = null)
    {
        string N(long count) => count.ToString("N0", CultureInfo.InvariantCulture);
        string names = string.Join(", ", things.Select(thing => thing.Name));
        string what = things.Length == 0 ? "pieces of it" : more == 0 ? names : names + " and " + N(more) + (more == 1 ? " more piece" : " more pieces");
        return new HeldReason((layer != null ? "The closed layer " + layer : Lock(layer, orbit))
            + ": " + (turned ?? (turn is { } at ? "turn " + N(at) : "the whole word")) + " would move " + what, layer, orbit, turn, things, more);
    }

    private static HeldReason Blind(string? layer, int? orbit, string? why) =>
        new($"{Lock(layer, orbit)} is closed and cannot be judged: {RowWords.Plain(why)}. Open it first", layer, orbit, null, Array.Empty<HeldThing>(), 0) { Unjudged = true };
    private static string Lock(string? layer, int? orbit) => layer != null ? "The layer " + layer : "The locked orbit " + OrbitAtlas.Name(orbit!.Value);
    private static int? Number(JsonElement of, string name) => of.TryGetProperty(name, out JsonElement value) && value.ValueKind == JsonValueKind.Number ? value.GetInt32() : null;
    private static HeldThing[] Pieces(JsonElement of, string name) => of.TryGetProperty(name, out JsonElement list) && list.ValueKind == JsonValueKind.Array
        ? list.EnumerateArray().Select(piece => Thing(HeldKind.Piece, piece.GetInt32(), CorePlaces.Pieces)).ToArray() : Array.Empty<HeldThing>();
    // A number that the puzzle does not have makes the answer one that does not read.
    private static HeldThing Thing(HeldKind kind, int id, int count) => id >= 0 && id < count ? new(kind, id) : throw new FormatException("no such " + kind);
    private static int Orbit(int orbit) => orbit is >= 0 and < OrbitAtlas.Count ? orbit : throw new FormatException("no such orbit");
}
