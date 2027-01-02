using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

/// <summary>A long word that the host works out beside the frames: its number and its letters. The host gives no progress.</summary>
public readonly record struct WordAtWork(ulong Id, int Letters);

/// <summary>How the host's last preview ended: dropped, stale or committed.</summary>
public sealed record PreviewEnd(ulong Id, string State);

/// <summary>What the window does with the preview that it shows, by the host's answer.</summary>
public enum PreviewFollow { Keep, Show, Old, Drop, Done }

/// <summary>
/// K2 P4-05: the host's one pending preview, as m6h_preview_state answers it now. The window reads it anew each time and
/// keeps none: the host alone says which preview is pending, whether a frame that was presented showed the whole of it, how
/// much of the settle interval is left, and which word it still works out.
/// </summary>
public sealed record HostPreview(ulong? Id, bool Presented, double Remaining, PreviewEnd? End, WordAtWork? Working)
{
    /// <summary>How many letters of the word at work are turned, and of how many, or null.</summary>
    public (ulong Done, ulong Total)? Turned { get; init; }
    /// <summary>Whether a script made its word that has another text by now. It still commits: it is the word that is shown.</summary>
    public bool Older { get; init; }
    /// <summary>Of which inputs its word is, where the controls of its script show others by now, in the host's words, or null.</summary>
    public string? Others { get; init; }
    /// <summary>What the commit line says after where the word came from: what changed since.</summary>
    public string Since => string.Join(" \u00b7 ", new[] { Older ? TextChanged : null, Others }.OfType<string>());
    public const string TextChanged = "its script has changed since";
    public const string NotShown = "the whole preview has not been on the screen yet, so nothing was committed; press again once it stands there";
    public const string Unread = "the session does not say which preview it holds, so nothing can be committed";
    public const string KeysFirst = "a key on its way goes first";
    public const string OutOfDate = "the puzzle, the protection or the row of steps changed after this preview was built; stage it again";
    public const string Committed = "this preview is committed already";
    public const string WorkEnded = "the word that you saw being worked out is done or ended already, so nothing was dropped";

    private static string Turns(int turns) => turns.ToString("N0", CultureInfo.InvariantCulture) + (turns == 1 ? " turn" : " turns");
    public static string AtWork(int turns) => "a word of " + Turns(turns) + " is still being worked out, so nothing can be committed";
    public static string WorkingOut(int turns) => "Working out " + Turns(turns);
    public static string Ended(int turns) => "The working out of " + Turns(turns) + " has ended; nothing else was changed";
    public static string EndedToo(int turns) => "The working out of " + Turns(turns) + " has ended with the preview";

    /// <summary>One answer of m6h_preview_state, or null where it does not read.</summary>
    public static HostPreview? Read(string answer) => CommandReceipt.Tried(() =>
    {
        using JsonDocument document = JsonDocument.Parse(answer);
        JsonElement root = document.RootElement, id = root.GetProperty("preview"), end = root.GetProperty("end"), work = root.GetProperty("computing");
        return new HostPreview(id.ValueKind == JsonValueKind.Null ? null : id.GetUInt64(), root.GetProperty("presented").GetBoolean(), root.GetProperty("remaining_ms").GetDouble(),
            end.ValueKind == JsonValueKind.Null ? null : new PreviewEnd(end.GetProperty("preview").GetUInt64(), end.GetProperty("state").GetString()!),
            work.ValueKind == JsonValueKind.Null ? null : new WordAtWork(work.GetProperty("preview").GetUInt64(), work.GetProperty("letters").GetInt32()))
        {
            Older = root.TryGetProperty("older", out JsonElement older) && older.GetBoolean(),
            Others = root.TryGetProperty("others", out JsonElement others) ? others.GetString() : null,
            Turned = work.ValueKind != JsonValueKind.Null && work.TryGetProperty("done", out JsonElement done) ? (done.GetUInt64(), work.GetProperty("letters").GetUInt64()) : null,
        };
    });

    private bool Is(ulong shown, string state) => End is { } end && end.Id == shown && end.State == state;

    /// <summary>Why the host would not commit the preview <paramref name="shown"/> now, or null. <paramref name="away"/> is why the
    /// window cannot show the end of it (<see cref="PreviewPlace.Away"/>).</summary>
    public static string? Refusal(HostPreview? now, ulong shown, string? away = null) => now switch
    {
        null => Unread,
        { Working: { } word } => AtWork(word.Letters),
        { Id: null } => now.Is(shown, "committed") ? Committed : Presses.Gone,
        _ when now.Id != shown => Presses.Replaced,
        _ when now.Is(shown, "stale") => OutOfDate,
        { Presented: false } => away ?? NotShown,
        { Remaining: > 0 } => PreviewModel.JustChanged,
        _ => null,
    };

    /// <summary>What becomes of the preview <paramref name="shown"/> (0 for none), which still stands as a pending one or, not
    /// <paramref name="ready"/>, is marked already.</summary>
    public PreviewFollow Of(ulong shown, bool ready)
    {
        if (Id is { } id && id != shown) return Is(id, "stale") ? PreviewFollow.Keep : PreviewFollow.Show;
        if (shown == 0 || !ready) return PreviewFollow.Keep;
        if (Is(shown, "committed")) return PreviewFollow.Done;
        if (Is(shown, "dropped")) return PreviewFollow.Drop;
        return Id == shown && !Is(shown, "stale") ? PreviewFollow.Keep : PreviewFollow.Old;
    }
}

/// <summary>
/// K2 P4-05: a preview that the host built of a word which the window did not stage, such as a program's draft: what it moves
/// and the call that commits it, all from the host's answer for the preview's number (m6h_preview_result). The window works out nothing of it.
/// </summary>
public sealed record HostWord(RepairPreviewFacts Facts, int Steps, string Source, string Row, string Args, string? Refusal)
{
    /// <summary>The host's digest of the word's turns. The turns themselves are not in its answer.</summary>
    public string? Literal { get; init; }
    /// <summary>Of which beginning it is, where it was cut from another word: the first <c>First</c> of <c>Of</c> turns.</summary>
    public (int First, int Of)? Cut { get; init; }
    /// <summary>How many turns the word had before anything was cut from it. A word that is no beginning has its own number.</summary>
    public int Length { get; init; } = Steps;
    /// <summary>A scramble shows how it begins and how it ends, and none of its turns.</summary>
    public bool TwoEnds { get; init; }
    /// <summary>Why no beginning of it can be committed, or null.</summary>
    public string? Whole { get; init; }
    public const string UnknownSource = "the session names a source of this word that the window does not know, so it cannot be committed here";

    // Where the word came from, by the host's name for it, or null for a name that the window does not know. The host previews
    // no word of a research record; should it ever name one, the word is not committed here.
    private static string? SourceOf(JsonElement origin) => origin.ValueKind == JsonValueKind.Null ? "Unnamed source" : origin.GetProperty("kind").GetString() switch
    {
        "turn" => "Turn",
        "typed" => "Typed word",
        "macro" => "Saved macro",
        "script" => "Program",
        "repair" => RepairPreview.Repairs,
        "import" => "Import", "scramble" => "Scramble",
        "way" when !origin.TryGetProperty("from", out _) => "Way from the table",
        "way" => SourceOf(origin.GetProperty("from")) is { } around ? "Way from the table, " + around : null,
        "part" => SourceOf(origin.GetProperty("from")) is { } whole ? $"First {origin.GetProperty("first").GetInt32()} of {origin.GetProperty("of").GetInt32()}, {whole}" : null,
        _ => null,
    };

    // The word that the origin begins with, and what was cut from it on the way.
    private static (string? Kind, (int, int)? Cut, int Length) Beginning(JsonElement origin, int steps)
    {
        (int, int)? cut = null;
        while (origin.ValueKind == JsonValueKind.Object && origin.TryGetProperty("from", out JsonElement from) && from.ValueKind == JsonValueKind.Object)
        {
            if (origin.GetProperty("kind").GetString() == "part")
            {
                steps = origin.GetProperty("of").GetInt32();
                cut ??= (origin.GetProperty("first").GetInt32(), steps);
            }
            origin = from;
        }
        return (origin.ValueKind == JsonValueKind.Object ? origin.GetProperty("kind").GetString() : null, cut, steps);
    }

    // What holds the word back, or null where its verdict is clear: an orbit that is locked by itself, and a closed layer, for which the host names
    // no orbit among the conflicts.
    private static string? Held(string against, JsonElement value, string answer)
    {
        LockTouch[] layers = LockTouch.OfPreview(answer)?.Where(one => one.Layer != null).ToArray() ?? Array.Empty<LockTouch>();
        string names = string.Join(", ", layers.Where(one => one.Why == null).Select(one => one.Name));
        string[] said = new[]
        {
            against.Length == 0 ? null : "it moves the protected orbit" + (against.Contains(',') ? "s " : " ") + against,
            names.Length == 0 ? null : layers.Count(one => one.Why == null) == 1 ? $"the closed layer {names} holds what it moves" : $"the closed layers {names} hold what it moves",
            layers.FirstOrDefault(one => one.Why != null) is { } blind ? $"the closed layer {blind.Name} cannot be judged; open it first" : null,
        }.OfType<string>().ToArray();
        return said.Length > 0 ? string.Join("; ", said) : value.TryGetProperty("verdict", out JsonElement verdict) && verdict.ValueKind == JsonValueKind.String && verdict.GetString() != "clear" ? "a closed lock holds what it moves" : null;
    }

    /// <summary>The result of preview <paramref name="id"/>, or null where the answer is of another one, is out of date, has gone
    /// or does not give the whole effect.</summary>
    public static HostWord? Read(string answer, ulong id) => CommandReceipt.Tried(() =>
    {
        using JsonDocument document = JsonDocument.Parse(answer);
        JsonElement root = document.RootElement;
        if (root.ValueKind != JsonValueKind.Object || root.GetProperty("stale").GetBoolean()) return null;
        JsonElement value = root.GetProperty("value"), effect = root.GetProperty("effect");
        if (value.GetProperty("id").GetUInt64() != id || effect.GetProperty("preview").GetUInt64() != id) return null;
        // The two puzzles name the end state and the length of the word differently.
        JsonElement Either(string one, string other) => value.TryGetProperty(one, out JsonElement found) ? found : value.GetProperty(other);
        JsonElement end = Either("post", "end"), moved = effect.GetProperty("moved");
        int steps = Either("steps", "primitive_count").GetInt32(), pieces = moved.GetProperty("pieces").GetInt32();
        // The host names the orbits that the word moves, and not how large an orbit is: Total 0 says so.
        OrbitEffect[] effects = moved.GetProperty("orbits").EnumerateArray()
            .Select(orbit => new OrbitEffect("Orbit " + orbit.GetProperty("orbit").GetInt32().ToString(CultureInfo.InvariantCulture), orbit.GetProperty("pieces").GetInt32(), 0)).ToArray();
        if (effects.Length == 0) effects = new[] { new OrbitEffect("All orbits", 0, 0) };
        string Named(string field) => string.Join(", ", effect.GetProperty(field).EnumerateArray().Select(orbit => orbit.GetInt32()));
        string held = Named("protected"), against = Named("conflicts");
        string? source = SourceOf(effect.GetProperty("origin"));
        // A program that read the state had a part in the word, whatever the word is by now.
        if (source != null && effect.GetProperty("source") is { ValueKind: JsonValueKind.Object } made && made.TryGetProperty("read_state", out JsonElement told) && told.GetBoolean()) source += " \u00b7 read the state";
        string? importMark = MacroFiles.ImportLabel(MacroFiles.ReadImport(effect) ?? MacroFiles.ReadImport(value));
        string? refusal = source == null || importMark == MacroFiles.UnknownSource ? UnknownSource : Held(against, value, answer);
        string protection = held.Length == 0 ? "No protected orbits" : (against.Length == 0 ? "Protected and not moved: orbit " : "Protected: orbit ") + held;
        bool menu = value.TryGetProperty("commit_args", out JsonElement call) && call.ValueKind == JsonValueKind.Object;
        var (kind, cut, length) = Beginning(effect.GetProperty("origin"), steps);
        string shownSource = source == null ? MacroFiles.UnknownSource : importMark == null ? source : source + " \u00b7 " + importMark;
        return new HostWord(new RepairPreviewFacts(id, end.ValueKind == JsonValueKind.String ? end.GetString()! : "", Array.Empty<int>(), effects, protection, pieces),
            steps, shownSource, menu ? WordCommit.Row : PreviewWords.CommitRow, menu ? call.GetRawText() : PreviewWords.Named(id), refusal)
        {
            Literal = value.TryGetProperty("literal", out JsonElement of) ? of.GetString() : null, Cut = cut, Length = length,
            TwoEnds = kind == "scramble", Whole = kind == "repair" ? RepairPreview.WholeRepair : null,
        };
    });
}

/// <summary>K2 P4-05: first the views outline what moves, then the pane shows the result: the pane opens once a frame was drawn
/// with the outline.</summary>
public sealed class PreviewOrder
{
    private bool outlined;
    public bool Result { get; private set; }
    public void Begin() => (outlined, Result) = (false, false);
    /// <summary>The views have the host's moved pieces from the next frame on.</summary>
    public void Outline() => outlined = true;
    /// <summary>A frame was drawn.</summary>
    public void Frame() => Result = outlined;
}

/// <summary>K2 P4-05: what a view says of the moved pieces that it does not show.</summary>
public static class HiddenEffect
{
    private const string Part = "this view shows only a part of the puzzle, and moved pieces can lie outside it";
    /// <summary><paramref name="hidden"/> is how many of the host's moved pieces the view's filter leaves out;
    /// <paramref name="part"/> says that a slice or a cap crops the view, for which the host gives no number.</summary>
    public static string? Line(long hidden, bool part)
    {
        string? count = hidden <= 0 ? null : hidden.ToString("N0", CultureInfo.InvariantCulture) + (hidden == 1 ? " moved piece is" : " moved pieces are") + " not in this view";
        return count == null ? part ? "Moved pieces can lie outside this view" : null : part ? count + "; " + Part : count;
    }
}

/// <summary>K2 P4-05: where the preview stands in the window. The host says that no frame showed the whole of it, and the window
/// alone knows why: <paramref name="Shown"/> is the side that its pane shows, <paramref name="At"/> the letter that it stands at.</summary>
public readonly record struct PreviewPlace(bool Visible, bool Fits, PreviewSide Shown, bool Flipped, int At, int Letters)
{
    /// <summary>Why no frame can show the preview's end as it stands now, with what brings it back, or null: then the next frames
    /// show it.</summary>
    public string? Away => this switch
    {
        { Visible: false } => "the preview's pane is not on the screen; open the preview view to see the result",
        { Fits: false } => PreviewWords.NoRoom,
        { Shown: PreviewSide.Before, Flipped: true } => "the flip is held, so the preview shows the state before the word; let go of it to see the result",
        { Shown: PreviewSide.Before } => "the preview shows only the state before the word; switch it to After to see the result",
        _ when At < Letters => FormattableString.Invariant($"the preview stands at turn {At:N0} of {Letters:N0}; move its slider to the end to see the whole result"),
        _ => null,
    };
}

/// <summary>K2 P4-05: the window's words for a preview and the calls that name it by its number.</summary>
public static class PreviewWords
{
    public const string CommitRow = "operation.execute", NoRoom = "the preview does not fit the window here; make room for it to see the result";
    // The lines of a long word's list that the panel makes at once.
    public const int Lines = 40;
    // The host cuts the first letters of its preview into a preview of their own; the argument names how many are shown.
    public const string BuildRow = "operation.preview";
    private const string FirstPrefix = "first:";
    public static string First(int letters) => FirstPrefix + letters.ToString(CultureInfo.InvariantCulture);
    /// <summary>The arguments of <see cref="BuildRow"/> for the first turns of the preview <paramref name="id"/>. The host has one place for a
    /// preview, so the beginning takes the place of the whole.</summary>
    public static string PartArgs(ulong id, int first) => FormattableString.Invariant($"{{\"draft\":{{\"part\":{{\"first\":{first},\"preview\":{id}}}}}}}");
    public static int? FirstOf(string? argument) => argument != null && argument.StartsWith(FirstPrefix, StringComparison.Ordinal)
        && int.TryParse(argument[FirstPrefix.Length..], NumberStyles.None, CultureInfo.InvariantCulture, out int letters) ? letters : null;
    /// <summary>Why the host did not build the part, or null: it is built, or still being built.</summary>
    public static string? NotBuilt(SentCall? sent) => sent switch
    {
        null => WordCommit.NotOpen,
        { State: SentState.Running } or { Receipt.Outcome: CommandOutcome.Committed or CommandOutcome.NoEffect } => null,
        _ => RowWords.Plain(sent.Why ?? sent.Receipt?.Message) ?? "the session did not build a preview of these letters",
    };
    public static string Named(ulong id) => "{\"preview\":" + id.ToString(CultureInfo.InvariantCulture) + "}";

    /// <summary>Whether the refusal ends by itself within some frames.</summary>
    public static bool Settles(string? refusal) => refusal is PreviewModel.JustChanged or HostPreview.NotShown;
    /// <summary>What the Commit button says of itself.</summary>
    public static string CommitTip(string? refusal, string what, string keys) => refusal is null or HostPreview.KeysFirst ? $"Commit whole {what} ({keys})" : "Commit is off: " + refusal;

    public static readonly (string Text, string Colour) Older = ("Older preview", "state.stale"), Done = ("Preview committed", "severity.ok"), Ready = ("Preview ready", "state.preview"),
        Changed = ("Preview ready", "state.stale"), Old = ("Preview out of date", "state.stale"), Refused = ("Preview refused", "severity.error"), None = ("No preview", "text.dim");

    /// <summary>What the bar, the panel and the views call the preview now, with its colour. Only a preview that stands is
    /// called ready, as the preview's own pane says it.</summary>
    public static (string Text, string Colour) Of(PreviewModel model) => model switch
    {
        { Working: { } word, Pending: null } => (HostPreview.WorkingOut(word.Letters), "text.dim"),
        { Working: not null } => Older,
        { Done: true } => Done,
        // It can be committed, and it is not of what the script or its controls are now.
        { Pending: { Status: PreviewStatus.Ready, Since.Length: > 0 } } => Changed,
        { Pending: { Status: PreviewStatus.Ready } } => Ready,
        { Pending: { Status: PreviewStatus.Stale } } => Old,
        { Pending: not null } => Refused,
        _ => None,
    };

    /// <summary>The part of a word's list of letters around the place <paramref name="at"/>.</summary>
    public static (int From, int To) Rows(int count, int at)
    {
        int from = Math.Clamp(at - Lines / 2, 0, Math.Max(0, count - Lines));
        return (from, Math.Min(count, from + Lines));
    }
}
