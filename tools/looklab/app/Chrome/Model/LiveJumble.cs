using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// K2 P7: what the window knows of the open jumbled solve. Each answer of the host (m6h_observation) becomes one immutable
// record. The totals, the cap map, the tint, the focus layers, the inspector and the cards read that record and nothing
// else, so no two of them show two states. What has no answer yet is not known: no zero, no "none" and no "allowed".
public enum LiveState { Off, Pending, Complete, Incomplete, Failed }

// The host's calls that the record is filled from. Neither waits for the host's worker.
public interface ILiveHost
{
    // The number of the present answer, or null where the host refuses the question. The question names no cap: the answer
    // has every cap's class, so naming, hovering or opening one asks for nothing.
    ulong? Ask(ulong known);
    // That answer, while its number is not `known`.
    string Answer();
    // Each piece's row among the poses of the answer with this number, or null once another one is the present one.
    int[]? Poses(ulong number);
    // The answer to one question about one cap (m6h_jumble_observe), or null where the host refuses it.
    string? Detail(string request);
}

// The numbers of one observed state. Contact is null where the host gave no contact graph.
public sealed record LiveFacts(GlobalTotals Totals, CapMapModel Caps, PoseStyle Style, ContactGraph? Contact, IReadOnlyList<int> Poses, long Undecided)
{
    // Every piece whose pose is off the lattice, in order.
    public IReadOnlyList<int> OffLattice { get; } = Enumerable.Range(0, Poses.Count).Where(piece => !Style.RowOnLattice(Poses[piece])).ToArray();
}

// One answer: whose state it is (the opening, the session, its epoch, the menu and the model), which one (its digest and
// the engine revision that shows it), under which locks, and its numbers where the host has them.
public sealed record LiveJumble(LiveState State, string Opening, string Session, string Epoch, string Menu, string Model, string Digest, ulong Revision,
    ulong? Protection, string? Message, LiveFacts? Facts)
{
    public const string NotYet = "not known yet at this state";
    public static readonly LiveJumble Unknown = new(LiveState.Pending, "", "", "", "", "", "", 0, null, null, null);
    public GlobalTotals? Early { get; private set; }

    // Why there are no numbers, or null where there are.
    public string? Why => Facts != null ? null : State == LiveState.Failed ? "could not be read: " + (Message ?? "the host gives no reason") : NotYet;

    // What Global's border says of the numbers, or null: that they could not be read, or that some caps are undecided.
    public string? Line => State == LiveState.Failed ? "The facts of this state could not be read: " + (Message ?? "the host gives no reason")
        : Facts is { Undecided: > 0 and var open } ? N(open) + (open == 1 ? " cap is" : " caps are") + " undecided: the exact check stopped at its limit." : null;

    // Why a view of a live solve has no numbers: with Jumble off nothing is on its way, else the record's own reason `why`.
    public const string Off = "Jumble is off";
    public static string? NoNumbers(bool jumbled, string? why) => jumbled ? why : Off;
    // The same reason for a row that needs each piece's domain and height.
    public static string OfPieces(string? reason) => reason switch { null => "no state is bound", Off => Off, _ => "each piece's domain and height: " + reason };

    internal static string N(long n) => n.ToString("N0", CultureInfo.InvariantCulture);

    public static LiveJumble Read(string answer, Func<int[]?> poses)
    {
        using JsonDocument document = JsonDocument.Parse(answer);
        JsonElement root = document.RootElement, key = root.GetProperty("key"), seen = root.GetProperty("observation"), locks = root.GetProperty("protection_revision");
        if (root.GetProperty("version").GetInt32() != 1) throw new FormatException("the observation has another version");
        LiveState state = root.GetProperty("state").GetString() switch
        {
            "off" => LiveState.Off, "pending" => LiveState.Pending, "complete" => LiveState.Complete, "incomplete" => LiveState.Incomplete, "failed" => LiveState.Failed,
            var other => throw new FormatException("the observation has the state " + other),
        };
        // The epoch may be more than a double holds, so it stays the host's text.
        string Of(string name) => key.ValueKind != JsonValueKind.Object ? "" : key.GetProperty(name) is var v && v.ValueKind == JsonValueKind.String ? v.GetString()! : v.GetRawText();
        var record = new LiveJumble(state, Of("opening"), Of("session"), Of("epoch"), Of("menu"), "", Of("digest"), root.GetProperty("revision").GetUInt64(),
            locks.ValueKind == JsonValueKind.Number ? locks.GetUInt64() : null, root.GetProperty("message").GetString(), null);
        // What the answer says of its state and of the locks stands also where its numbers do not read.
        try
        {
            if (root.TryGetProperty("early", out JsonElement early) && early.ValueKind != JsonValueKind.Null)
            {
                if (state != LiveState.Pending || seen.ValueKind != JsonValueKind.Null || record.Digest.Length == 0 ||
                    early.GetProperty("state_digest").GetString() != record.Digest)
                    throw new FormatException("the early totals do not match the pending state");
                return record with { Early = GlobalTotals.Early(early, early.GetProperty("domains").GetInt32()) };
            }
            return state is LiveState.Complete or LiveState.Incomplete ? Numbers(record, seen, poses) : record;
        }
        catch (Exception wrong) { return record with { State = LiveState.Failed, Message = wrong.Message }; }
    }

    private static LiveJumble Numbers(LiveJumble record, JsonElement seen, Func<int[]?> poses)
    {
        if (seen.GetProperty("state_digest").GetString() != record.Digest) throw new FormatException("the observation is of another state than its key");
        PoseStyle style = PoseStyle.Observed(seen);
        // The poses went with their answer: another one is on its way.
        if (poses() is not { } rows) return record with { State = LiveState.Pending };
        if (!style.Holds(rows)) throw new FormatException("the pieces' poses are not those of the observation");
        return record with
        {
            Model = seen.GetProperty("identity").GetProperty("model_id").GetString() ?? "",
            Facts = new LiveFacts(GlobalTotals.Observed(seen), CapMapModel.Observed(seen.GetProperty("caps")), style, ContactGraph.Observed(seen), rows,
                seen.GetProperty("uncertain_caps").GetInt64()),
        };
    }
}

// Follows the host's answers, once a frame. The window says which state it shows (Show); only an answer of that state, at
// that revision, is ever the record, and whatever was known of another one goes before the window shows the new one.
public sealed class LiveReads
{
    private (string Digest, ulong Revision)? shown;
    // The number of the answer that was read last for the shown state (0: none), and the newest one that was read at all.
    private ulong known, newest;
    // The question itself failed at the shown state, so it is not asked there again.
    private bool refused;
    public LiveJumble Now { get; private set; } = LiveJumble.Unknown;
    // The number of the solve's locks as the last answer had it, whichever state that was of. What the window reads by itself
    // under one number, such as a turn's row, holds under no other one, also at the same state and revision.
    public ulong? Locks { get; private set; }

    private bool Fits(LiveJumble record) => shown is { } at && (record.Digest, record.Revision) == at;

    // The window shows this state from now on; a null digest is a state without such facts, or none. True when the record went.
    public bool Show(string? digest, ulong revision)
    {
        (string, ulong)? next = digest is { Length: > 0 } ? (digest, revision) : null;
        if (next == shown) return false;
        (shown, known, refused) = (next, 0, false);
        return !Fits(Now) && Take(LiveJumble.Unknown);
    }

    // Another host, or none: its numbers begin again.
    public bool Forget()
    {
        (newest, Locks) = (0, null);
        return Show(null, 0);
    }

    // One question, and one answer where it is another one. True when the record is another one now.
    public bool Follow(ILiveHost host)
    {
        if (shown is not { } at || refused) return false;
        ulong? asked = null;
        LiveJumble next;
        // Whatever goes wrong is one failed state with its reason. Its answer has a number, which is not read again.
        try
        {
            asked = host.Ask(known);
            if (asked is not { } number)
            {
                known = 0;
                return Take(LiveJumble.Unknown);
            }
            if (number == known || number < newest) return false;
            next = LiveJumble.Read(host.Answer(), () => host.Poses(number));
        }
        catch (Exception wrong)
        {
            next = LiveJumble.Unknown with { State = LiveState.Failed, Digest = at.Digest, Revision = at.Revision, Message = wrong.Message };
        }
        if (asked is { } read) (known, newest, Locks) = (read, read, next.Protection ?? Locks);
        else refused = true;
        return Take(Fits(next) ? next : LiveJumble.Unknown);
    }

    private bool Take(LiveJumble next)
    {
        if (next == Now) return false;
        Now = next;
        return true;
    }
}

// An exit that was refused because pieces are off the lattice names those pieces, while the state that refused it is shown.
// They are no crossing pieces: those belong to a turn, and Local's line of the cut names them (CutSlice.Crossing).
public sealed class ExitRefusal
{
    public const string Code = "KN5:input.jumble_off_pieces_off_lattice";
    // A tooltip cannot hold thousands of names; the marks in the views show every piece.
    public const int Listed = 200;
    private ulong? at;

    public bool Received(CommandReceipt receipt)
    {
        if (receipt.Code != Code) return false;
        at = receipt.EngineRevision;
        return true;
    }

    public void Drop() { at = null; }

    public (string Words, string Pieces)? Line(LiveJumble now, ulong revision)
    {
        if (at != revision || now.Facts is not { OffLattice: { Count: > 0 } pieces } || now.Revision != revision) return null;
        string more = pieces.Count > Listed ? "\nand " + LiveJumble.N(pieces.Count - Listed) + " more. The off-lattice tint marks every one in the views." : "";
        return ("Jumble stays on: " + (pieces.Count == 1 ? "1 piece is" : LiveJumble.N(pieces.Count) + " pieces are") + " off the lattice.",
            "Pieces off the lattice: " + string.Join(" ", pieces.Take(Listed).Select(PlaceNames.Listed)) + more);
    }
}

// The ring sheet and the caps that meet each cap are facts of the model and of no state. Their files name the model file that
// they were made from, so they are read only for the model that the host has open: the program's manifest names both.
public static class ModelFiles
{
    public static bool Fits(string file, string manifest, string model)
    {
        using JsonDocument made = JsonDocument.Parse(file), program = JsonDocument.Parse(manifest);
        return model.Length > 0 && program.RootElement.GetProperty("model_id").GetString() == model
            && program.RootElement.GetProperty("files").GetProperty("assets/model.npz").GetString() == made.RootElement.GetProperty("model").GetString();
    }
}
