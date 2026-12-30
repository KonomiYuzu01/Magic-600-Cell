using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// K2 M4: recorder state in the Library dock. Reads capture, stopped recordings and converted recording drafts from the
// session (draft.phases) so nothing is lost across layout changes, panel folds, practice copies or restarts.
public sealed class SolveRecordings
{
    public const string RecPrefix = "rec:";
    public const string RecordLabel = "Record", StopLabel = "Stop", ConvertLabel = "Use as a macro", SaveLabel = "Save", DiscardLabel = "Discard";
    public const string JumbleOn = "off while Jumble is on", EmptyRecording = "nothing was recorded", NotATurn = "a recorded step is not a turn",
        TooLong = "the recorded word is too long", NameInUse = "that recording name is already in use", NoName = "give the recording a name",
        NotRecording = "recording is not running", AlreadyRecording = "a recording is already running", NoDraft = "convert the recording first",
        NoRecording = "no such recording";

    private readonly HashSet<(string Name, long? Steps, string? Digest)> discarded = new();

    // How many recordings have started, since two of one name are not the same, and what the solver did since the last start.
    private long starts, acts;
    // Whether CapturedSteps is older than that: the engine counts the steps, and nothing reads them while the Library is folded.
    private bool behind;
    public string? Capturing { get; private set; }
    public long CapturedSteps { get; private set; }
    public IReadOnlyList<SolveRecording> Items { get; private set; } = Array.Empty<SolveRecording>();
    public string? Focus { get; private set; }
    public string TypedName { get; private set; } = "";

    public string NextName
    {
        get
        {
            for (int n = 1; ; n++)
            {
                string name = "r" + n.ToString(CultureInfo.InvariantCulture);
                if (Capturing != name && Items.All(item => item.Name != name)) return name;
            }
        }
    }

    public string EffectiveName => string.IsNullOrWhiteSpace(TypedName) ? NextName : TypedName.Trim();
    public void SetName(string text) => TypedName = text;

    /// <summary>The start's argument: the name is the one in the field when the button is pressed, not when it was drawn.</summary>
    public const string StartNamed = RecPrefix;
    private string Starts(string name) => name.Length == 0 ? EffectiveName : name.Trim();

    /// <summary>What a close, a new solve or another one would lose, and how far it is: the engine keeps a recording only once it has
    /// stopped.</summary>
    public (string Name, string Of)? Running => Capturing is { } name ? ($"The recording {name} that still runs{(behind ? "" : ", " + SolveHistory.Counted(CapturedSteps, "step"))}", FormattableString.Invariant($"{starts}: {acts}")) : null;

    public SolveRecording? Shown
    {
        get
        {
            if (Capturing != null) return null;
            bool Kept(SolveRecording item) => !discarded.Contains((item.Name, item.Steps, item.Draft?.Digest));
            if (Focus != null && Items.FirstOrDefault(item => item.Name == Focus && Kept(item)) is { } focused) return focused;
            return Items.LastOrDefault(Kept);
        }
    }

    public SolveRecordingDraft? FindDraft(string name) => Items.FirstOrDefault(item => item.Name == name)?.Draft;
    public static string SaveArg(string name) => RecPrefix + Uri.EscapeDataString(name);
    public static string DecodeName(string key) => Uri.UnescapeDataString(key[RecPrefix.Length..]);

    public static bool Handles(string row, string? argument) =>
        argument?.StartsWith(RecPrefix, StringComparison.Ordinal) == true
        && row is RecordingCall.Start or RecordingCall.Stop or RecordingCall.Convert or PreviewWords.BuildRow;

    public static string Summary(SolveRecordingDraft draft)
    {
        string count = SolveHistory.Counted(draft.Turns, "turn");
        if (draft.Letters is not { Count: > 0 } letters) return count + " \u00b7 too long to list";
        string shown = string.Join(", ", letters.Take(SolveDraft.LettersShown).Select(l => l > 0 ? "+" + SolveMacroWords.Number(l) : SolveMacroWords.Number(l)));
        if (letters.Count > SolveDraft.LettersShown) shown += $" \u2026 and {SolveMacroWords.Number(letters.Count - SolveDraft.LettersShown)} more";
        return $"{shown} \u00b7 {count}";
    }

    public void Forget()
    {
        (Capturing, CapturedSteps, Items, Focus, TypedName, acts, behind) = (null, 0, Array.Empty<SolveRecording>(), null, "", 0, false);
        discarded.Clear();
    }

    public void Discard(string name)
    {
        if (Items.FirstOrDefault(item => item.Name == name) is { } item) discarded.Add((item.Name, item.Steps, item.Draft?.Digest));
        if (Focus == name) Focus = null;
    }

    // Follows receipts; returns true when draft.phases should be read again for updated capture/recording state.
    public bool Take(CommandReceipt receipt, SolveMoment? was, SolveMoment? now)
    {
        if (now == null || now.Opening != was?.Opening) { Forget(); return false; }
        if (now.Mode != "jumble_off") { (Capturing, CapturedSteps) = (null, 0); return false; }
        bool ran = receipt.Outcome is CommandOutcome.Committed or CommandOutcome.NoEffect;
        if (ran && receipt.Row == RecordingCall.Start) { starts++; (Capturing, CapturedSteps, acts, behind) = (Arg(receipt.Args, "name") ?? Capturing, 0, 0, false); return true; }
        if (ran && receipt.Row == RecordingCall.Stop)
        {
            string? stopped = Arg(receipt.Args, "recording") ?? Capturing;
            (Capturing, CapturedSteps) = (null, 0);
            if (stopped != null) { Focus = stopped; discarded.RemoveWhere(d => d.Name == stopped); if (TypedName.Trim() == stopped) TypedName = ""; }
            return true;
        }
        if (ran && receipt.Row == RecordingCall.Convert)
        {
            if (Arg(receipt.Args, "recording") is { } conv) { Focus = conv; discarded.RemoveWhere(d => d.Name == conv); }
            return true;
        }
        if (Capturing == null) return ran && receipt.Row == "session.reset";
        if (RecordingCall.Is(receipt.Row ?? "")) return false;
        (acts, behind) = (acts + 1, true);
        return true;
    }

    public void Follow(SolveRecordingState? state, bool jumbleOn)
    {
        if (state == null) return;
        behind = false;
        (Capturing, CapturedSteps, Items) = (jumbleOn ? null : state.Capturing, jumbleOn ? 0 : state.CapturedSteps, state.Items);
        if (Focus != null && Items.All(item => item.Name != Focus)) Focus = null;
    }

    public string? Why(string row, string argument, SolveMoment? present, bool draftStands, string draftUnread)
    {
        if (present == null) return SessionRows.NoSession;
        if (present.Mode != "jumble_off") return JumbleOn;
        string name = argument[RecPrefix.Length..];
        if (row == RecordingCall.Stop) return Capturing == null || name.Length > 0 && name != Capturing ? NotRecording : null;
        if (!draftStands) return draftUnread;
        if (row == RecordingCall.Start)
        {
            if (Capturing != null) return AlreadyRecording;
            string trimmed = Starts(name);
            return trimmed.Length == 0 ? NoName : Items.Any(item => item.Name == trimmed) ? NameInUse : null;
        }
        SolveRecording? item = Items.FirstOrDefault(one => one.Name == name);
        if (row == RecordingCall.Convert) return item == null ? NoRecording : item.Steps == 0 ? EmptyRecording : null;
        return item?.Draft == null ? NoDraft : null;
    }

    public MacroPress Press(string row, string argument)
    {
        string name = argument[RecPrefix.Length..];
        return row switch
        {
            RecordingCall.Start => new(row, JsonSerializer.Serialize(new { name = Starts(name) })),
            RecordingCall.Stop => new(row, JsonSerializer.Serialize(new { recording = Capturing! })),
            RecordingCall.Convert => new(row, JsonSerializer.Serialize(new { recording = name, target = "draft" })),
            _ => new(row, $"{{\"draft\":{{\"record\":{JsonSerializer.Serialize(FindDraft(name)!.Record)}}}}}"),
        };
    }

    public static string? PlainRefusal(CommandReceipt? receipt, string? fallback)
    {
        if (receipt == null) return RowWords.Plain(fallback);
        // A call that ran has no words of refusal, and its receipt an empty message.
        if (receipt.Outcome is CommandOutcome.Committed or CommandOutcome.NoEffect) return null;
        if (receipt.Outcome == CommandOutcome.Unknown) return SessionFeed.OutcomeUnknown;
        string msg = receipt.Message ?? "";
        return receipt.Code switch
        {
            SolveCrossing.NeedsOffCode => JumbleOn,
            "EV4:input.recording_not_convertible" => msg.Contains("empty", StringComparison.OrdinalIgnoreCase) ? EmptyRecording : NotATurn,
            "KN2:input.word_too_long" => TooLong,
            "EV4:input.recording_state" => msg.Contains("being recorded", StringComparison.OrdinalIgnoreCase) ? AlreadyRecording : msg.Contains("no recording", StringComparison.OrdinalIgnoreCase) ? NotRecording : RowWords.Plain(msg),
            _ when msg.Contains("too long", StringComparison.OrdinalIgnoreCase) || msg.Contains("exceeds limit", StringComparison.OrdinalIgnoreCase) => TooLong,
            _ => RowWords.Plain(msg) ?? RowWords.Plain(fallback),
        };
    }

    private static string? Arg(string? args, string field) => args == null ? null
        : CommandReceipt.Tried(() => { using JsonDocument doc = J.Parse(args); return doc.RootElement.TryGetProperty(field, out JsonElement v) && v.ValueKind == JsonValueKind.String ? v.GetString() : null; });
}
