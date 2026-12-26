using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// K2: where a piece is at one engine revision, as the host says it (m6h_piece_places; the form is in
// renderer/bridge/host/src/place.rs). Stickers are the piece's stickers by their home slots; Slots has the slot of each now, and
// is null for a piece off the lattice, which has no slot, no cell and no home.
public sealed record PiecePlace(int Piece, ulong Revision, bool Home, IReadOnlyList<int> Stickers, IReadOnlyList<int>? Slots)
{
    public bool Lattice => Slots != null;
    // The slot that holds one of the piece's stickers now, or null.
    public int? SlotOf(int sticker)
    {
        for (int i = 0; Slots != null && i < Stickers.Count; i++) if (Stickers[i] == sticker) return Slots[i];
        return null;
    }
    public static int CellOf(int slot) => slot / CorePlaces.StickersPerCell;
}

// K2: the places of the pieces that the window shows: the selected one and those that its cards follow. A place holds for one
// revision of one solve. A new picture, or another solve, drops them all, and the next step asks once for what is missing: no
// step asks a second time what was answered or refused, and none asks more than once.
public sealed class PiecePlaces
{
    // The most pieces of one question (PLACES_LIMIT).
    public const int Most = 64;

    private readonly Dictionary<int, PiecePlace> known = new();
    private readonly HashSet<int> refused = new();
    private string? opening;
    private int solve;

    // The revision of the picture that the places are of, or 0.
    public ulong Revision { get; private set; }
    // The questions that were asked (for the tests and a run's dump).
    public int Asked { get; private set; }

    // The piece's place in the picture that is shown, or null while nothing says it.
    public PiecePlace? Of(int piece) => known.GetValueOrDefault(piece);

    // Every place that is known now, for a state that is saved: the places themselves go with the next picture.
    public IReadOnlyDictionary<int, PiecePlace> Known => new Dictionary<int, PiecePlace>(known);

    // Whether the host was asked about the piece in this picture and gave no place. Until then an answer is on its way.
    public bool Refused(int piece) => refused.Contains(piece);

    // Another solve is open, or none.
    public void Clear() { known.Clear(); refused.Clear(); opening = null; Revision = 0; solve++; }

    // One step of a frame: `adopted` is the revision that the frame drew, `wanted` the pieces that the window shows. `ask` puts
    // one question to the host and gives its answer, or null for a refusal; it waits for nothing. It is not called while keys
    // are on their way (`busy`), for the picture is about to be another one. True when a place came or went, or was refused.
    public bool Follow(ulong adopted, IEnumerable<int> wanted, bool busy, Func<ulong, int[], string?> ask)
    {
        int[] shown = wanted.Where(piece => piece is >= 0 and < CorePlaces.Pieces).Distinct().Take(Most).ToArray();
        bool changed = false;
        if (adopted != Revision)
        {
            changed = known.Count > 0;
            known.Clear(); refused.Clear(); Revision = adopted;
        }
        foreach (int gone in known.Keys.Except(shown).ToArray()) changed |= known.Remove(gone);
        refused.IntersectWith(shown);
        int[] missing = shown.Where(piece => !known.ContainsKey(piece) && !refused.Contains(piece)).ToArray();
        if (adopted == 0 || busy || missing.Length == 0) return changed;
        int asked = solve; Asked++;
        string? answer = ask(adopted, missing);
        // The question itself may have ended a key that opened another solve.
        if (asked != solve) return true;
        if (answer != null && Pending(answer)) return changed;
        if ((answer == null ? null : Read(answer, adopted, missing)) is not { } read || (opening != null && opening != read.Opening))
        {
            refused.UnionWith(missing);
            return true;
        }
        opening = read.Opening;
        foreach (PiecePlace place in read.Places) known[place.Piece] = place;
        return true;
    }

    private static bool Pending(string answer) => CommandReceipt.Tried(() =>
    {
        using JsonDocument document = J.Parse(answer);
        return document.RootElement.GetProperty("status").GetString() == "pending" ? "pending" : null;
    }) != null;

    // The answer to the question about `pieces` at `revision`, or null: one of another revision, of other pieces or of another
    // form says nothing.
    internal static (string Opening, IReadOnlyList<PiecePlace> Places)? Read(string answer, ulong revision, IReadOnlyList<int> pieces)
    {
        (string, IReadOnlyList<PiecePlace>)? read = null;
        CommandReceipt.Tried(() =>
        {
            using JsonDocument document = J.Parse(answer);
            JsonElement root = document.RootElement;
            if (root.GetProperty("version").GetInt32() != 1 || root.GetProperty("status").GetString() != "ready" || root.GetProperty("revision").GetUInt64() != revision) return null;
            var places = root.GetProperty("pieces").EnumerateArray().Select(at => Place(at, revision)).ToArray();
            if (!places.Select(place => place.Piece).SequenceEqual(pieces)) return null;
            read = (J.Text(root, "opening"), places);
            return places;
        });
        return read;
    }

    private static PiecePlace Place(JsonElement at, ulong revision)
    {
        static int[]? Numbers(JsonElement list) => list.ValueKind == JsonValueKind.Null ? null : list.EnumerateArray().Select(n => n.GetInt32()).ToArray();
        int[] stickers = Numbers(at.GetProperty("stickers")) ?? throw J.Error("stickers", "a piece has stickers");
        int[]? slots = Numbers(at.GetProperty("slots")), cells = Numbers(at.GetProperty("cells"));
        bool home = at.GetProperty("home").GetBoolean();
        // An entry that disagrees with itself is no answer: a place off the lattice has no cell, and it is not home.
        if (at.GetProperty("lattice").GetBoolean() != (slots != null) || (slots == null ? cells != null || home
            : slots.Length != stickers.Length || cells?.SequenceEqual(slots.Select(PiecePlace.CellOf)) != true || home != slots.SequenceEqual(stickers)))
            throw J.Error("pieces", "a place does not agree with itself");
        return new PiecePlace(at.GetProperty("piece").GetInt32(), revision, home, stickers, slots);
    }
}
