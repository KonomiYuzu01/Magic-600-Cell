using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// K2 (the owner, 31 December 2026, Q5.1; B-11): the last look before a commit. Every line is the host's answer about the preview
// that it holds (m6h_preview_look); the window counts nothing. It judges no word and holds no commit back.
public sealed record CommitLook(IReadOnlyList<(string Role, string Piece, string Goes)> Pieces, string? PieceNote, string Locks, bool Touched, IReadOnlyList<(string Orbit, bool Locked, string Home)> Orbits, string? OrbitNote)
{
    public const string NotTold = "The counts are not known", NoneNamed = "No Target, buffer or piece is chosen", NoneChanges = "No orbit changes",
        NoneTold = "Where the chosen pieces go is not known", SomeTold = "Where the other chosen pieces go is not known";

    // The look at preview `id`, or null for an answer that is of another one or does not read.
    public static CommitLook? Read(string answer, ulong id) => CommandReceipt.Tried(() =>
    {
        using JsonDocument document = JsonDocument.Parse(answer);
        JsonElement root = document.RootElement;
        if (root.ValueKind != JsonValueKind.Object || root.GetProperty("preview").GetUInt64() != id) return null;
        int[] Named(string field) => root.GetProperty(field).EnumerateArray().Select(orbit => orbit.GetInt32()).ToArray();
        int[] locked = Named("locked"), against = Named("against");
        JsonElement homes = root.GetProperty("homes");
        var moved = homes.ValueKind == JsonValueKind.Null ? null : homes.EnumerateArray().Select(row => (Orbit: row.GetProperty("orbit").GetInt32(), Of: row.GetProperty("pieces").GetInt32(), Before: row.GetProperty("before").GetInt32(), After: row.GetProperty("after").GetInt32())).ToArray();
        int[] touched = locked.Where(orbit => against.Contains(orbit) || moved?.Any(row => row.Orbit == orbit) == true).ToArray();
        string locks = locked.Length == 0 ? "No orbit is locked" : touched.Length == 0 ? "It moves no locked orbit" : "Locked orbits that it moves: "
            + string.Join(", ", touched.Select(orbit => OrbitAtlas.Name(orbit) + (moved != null && moved.All(row => row.Orbit != orbit) ? " (on the way only)" : "")));
        // The host counts what the solver chose, also what it cannot follow: a hidden scramble's pieces, and what a buffer holds with Jumble on.
        var goes = root.GetProperty("goes").EnumerateArray().Select(Goes).ToArray(); int chosen = root.GetProperty("named").GetInt32();
        return new CommitLook(goes, chosen == 0 ? NoneNamed : goes.Length == 0 ? NoneTold : goes.Length < chosen ? SomeTold : null, locks, touched.Length > 0,
            (moved ?? []).OrderBy(row => !locked.Contains(row.Orbit)).ThenBy(row => row.Orbit).Select(row => (OrbitAtlas.Name(row.Orbit), locked.Contains(row.Orbit), string.Format(CultureInfo.InvariantCulture, "{0:N0} \u2192 {1:N0} of {2:N0} home", row.Before, row.After, row.Of))).ToArray(),
            moved == null ? NotTold : moved.Length == 0 ? NoneChanges : null);
    });

    private static (string, string, string) Goes(JsonElement one)
    {
        static string At(JsonElement place) => place.ValueKind == JsonValueKind.Null ? "off the lattice" : PlaceNames.Place(place.GetInt32());
        string role = one.GetProperty("role").GetString() switch { "target" => "Target", "buffer_a" => "Buffer A", "buffer_b" => "Buffer B", _ => "Chosen" }, from = At(one.GetProperty("from")), to = At(one.GetProperty("to"));
        return (role, PlaceNames.Piece(one.GetProperty("piece").GetInt32()), from == to ? "stays at " + from : from + " \u2192 " + to);
    }
}

public enum CheckListOpens { Never, Long, Always }

// When the check list stands open: by itself as the setting says, once for each preview, and as the solver opens or closes it.
public sealed class CheckList
{
    // A word is long when the preview does not list all of its turns at once.
    public const int Long = PreviewWords.Lines;
    public static readonly IReadOnlyList<CheckListOpens> Each = [CheckListOpens.Never, CheckListOpens.Long, CheckListOpens.Always];
    public static string Words(CheckListOpens when) => when switch { CheckListOpens.Never => "Never by itself", CheckListOpens.Long => "For long macros", _ => "Always" };
    public Func<CheckListOpens>? Setting { get; set; }
    private int? seen;
    private object? of;
    public bool Open { get; private set; }

    // What the open list was read for besides its preview: the chosen piece, and where the solve stands. A role that is set, an undo
    // and a redo change that and leave the preview, so the list is read again.
    public void Took(object? now) => of = now;
    public bool Old(object? now) => Open && !Equals(of, now);

    // The preview that waits for its commit now, by its number and its turns, or null.
    public bool Follow(int? preview, int turns)
    {
        if (preview == seen) return Open;
        seen = preview;
        return Open = preview != null && (Setting?.Invoke() ?? CheckListOpens.Long) switch { CheckListOpens.Never => false, CheckListOpens.Long => turns > Long, _ => true };
    }
    public void Toggle() => Open = seen != null && !Open;
}
