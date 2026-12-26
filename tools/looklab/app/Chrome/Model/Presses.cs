using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

/// <summary>K2 P4-02: what the solver had on the screen when they pressed: the solve, by the engine revision that it was
/// opened at, the revision that the views drew, and the preview that a presented frame showed (0 for none).</summary>
public readonly record struct Sight(ulong Opening, ulong Revision, ulong Preview)
{
    /// <summary>K2 P4-05: the word that the window said is being worked out (0 for none).</summary>
    public ulong Working { get; init; }
}

/// <summary>One press of a row, with what the solver saw at it.</summary>
public sealed record RowPress(string Row, string? Argument, Sight Seen);

/// <summary>
/// K2 P4-02: the one place that says what a press does, whoever asks: a key, the pointer, the palette, a menu, the rail or
/// the editor. <see cref="Why"/> is what each control shows of a row beforehand. A press is taken with what the solver saw
/// (<see cref="Take"/>), and when its turn comes it is judged once more, at the state that it meets then (<see cref="Old"/>,
/// then the reason). A press that is about something the solver saw, and that is not so any more, is refused; nothing here
/// sends it again.
/// </summary>
public sealed class Presses
{
    public const string Moved = "the puzzle has changed since you saw this, so nothing was done; look again, then press once more";
    public const string Replaced = "another preview has taken the place of the one that you saw, so nothing was done";
    public const string Gone = "the preview that you saw is not there any more, so nothing was done";
    // Of a click in a view, whose answer comes from the picture some frames later.
    public const string ClickMoved = "the picture has changed since you clicked, so nothing was picked; click again";
    public const string TurnMoved = "the puzzle has changed since you clicked, so nothing was turned; click again";
    public const string GripMoved = "the held cap is not as it was when you clicked, so nothing was turned; click again";

    private readonly Func<string, string?, string?> why;
    private readonly Func<Sight> seen, stands;
    private readonly Func<ulong> opening;

    /// <summary><paramref name="seen"/> is what the screen shows now. <paramref name="stands"/> answers the keys on their way
    /// first, and is then what the session holds: its opening, its head and its pending preview.</summary>
    public Presses(Func<string, string?, string?> why, Func<Sight> seen, Func<Sight> stands, Func<ulong> opening)
    {
        this.why = why; this.seen = seen; this.stands = stands; this.opening = opening;
    }

    /// <summary>The rows that commit the preview on the screen.</summary>
    public static bool Commits(string row) => row is "operation.execute" or "operation.preview.commit" or WordCommit.Row;
    /// <summary>The rows that are about the preview on the screen.</summary>
    public static bool OfPreview(string row) => Commits(row) || row == "operation.preview.cancel";
    /// <summary>The rows that are about what the views draw: a commit, and a row that takes the picked cap. A turn, an undo and
    /// a redo are about the state that they meet: they act in the order of the presses.</summary>
    public static bool OfPicture(string row, string? argument) => Commits(row) || argument == null && row is "target.current.set" or "grip.select";

    public Sight Look() => seen();
    public string? Why(string row, string? argument) => why(row, argument);
    public RowPress Take(string row, string? argument, Sight? saw = null) => new(row, argument, saw ?? seen());

    /// <summary>Why a press is not about what is there any more, or null.</summary>
    public string? Old(RowPress press)
    {
        if (opening() != press.Seen.Opening) return SessionRows.OtherSession;
        bool picture = OfPicture(press.Row, press.Argument), preview = OfPreview(press.Row) && (press.Seen.Preview != 0 || press.Seen.Working != 0);
        if (!picture && !preview) return null;
        Sight now = stands();
        if (now.Opening != press.Seen.Opening) return SessionRows.OtherSession;
        if (picture && now.Revision != press.Seen.Revision) return Moved;
        // K2 P4-05: while a word is worked out a cancel ends that work and nothing else, so it is for the work that was seen.
        if (preview && !Commits(press.Row) && now.Working != press.Seen.Working) return press.Seen.Working != 0 ? HostPreview.WorkEnded : Replaced;
        if (!preview || now.Preview == press.Seen.Preview) return null;
        // What a cancel would take away is gone already, which its own reason says.
        return now.Preview != 0 ? Replaced : Commits(press.Row) ? Gone : null;
    }

    /// <summary>Why a press does nothing at the state that it meets, or null when it runs.</summary>
    public string? Refusal(RowPress press) => Old(press) ?? why(press.Row, press.Argument);
}

/// <summary>What one turn of a cap would do now, by the host: how many pieces it moves and by which angle, or that the cap
/// does not turn so (<see cref="Pieces"/> is null).</summary>
public sealed record CapTurn(string Name, int? Pieces, double Degrees);

/// <summary>K2 P4-03: what the turns of the picked cap would do. The pick chooses the cap and turns nothing; the turn keys act
/// on the held cap, which can be another one.</summary>
public sealed record CapTurns(int Cap, int Held, IReadOnlyList<CapTurn> Turns)
{
    public string Line
    {
        get
        {
            string Said(CapTurn turn) => turn.Pieces is not int pieces ? turn.Name + " does not turn now"
                : FormattableString.Invariant($"{turn.Name} turns {pieces:N0} pieces by {Math.Round(turn.Degrees)}°");
            string turns = string.Join(" · ", Turns.Select(Said));
            return Cap == Held ? "the held cap: " + turns
                : turns + FormattableString.Invariant($" · the turn keys act on the held cap {Held}");
        }
    }
}

/// <summary>K2 P4-02: the command layer calls a word a repair only where its own list of this state has it
/// (jumble.repair.list), so the window asks for the list at the repair's cap before it stages the repair.</summary>
public static class RepairAsk
{
    public const string Row = "jumble.repair.list";
    // The rows of one part of the answer. The window reads none of them here.
    public const int Chunk = 64;

    /// <summary>The revision that a palette answer was read at, as JSON, or null.</summary>
    public static string? Revision(string palette)
    {
        using JsonDocument document = JsonDocument.Parse(palette);
        return document.RootElement.TryGetProperty("revision", out JsonElement revision) && revision.ValueKind == JsonValueKind.Object ? revision.GetRawText() : null;
    }

    public static string Args(string revision, int cap) =>
        "{\"snapshot\":" + revision + ",\"cap\":" + cap.ToString(CultureInfo.InvariantCulture) + ",\"max_chunk\":" + Chunk.ToString(CultureInfo.InvariantCulture) + "}";
}
