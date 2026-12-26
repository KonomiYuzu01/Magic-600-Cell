using System;
using System.Globalization;
using System.Text.Json;

namespace Magic600.Chrome;

// K2, a new solve that starts mixed. The solver's one press makes the solve and then mixes it: the host draws the scramble into
// the empty draft, previews it, and commits it once a frame has shown the whole of it. This file sends those rows in their order and
// says what is there wherever they end. It knows no window: the lifecycle (renderer/shell/project/SessionLifecycle.cs) begins it
// for a solve that it has just made, and for no other.

/// <summary>What the solver chose for a new solve that starts mixed. Null is what they did not say: the host then takes its usual
/// length and draws a seed, and its answer says both (<see cref="SolveMix.Made"/>). The window draws none.</summary>
public sealed record MixWish(long? Turns = null, long? Seed = null)
{
    /// <summary>The host's two lengths (rust/c600-command/src/layer/scramble.rs), and its words for a number that it does not take.</summary>
    public const long Usual = 1_000, Longest = 10_000;
    public const string BadTurns = "a scramble has 1 to 10,000 turns", BadSeed = "a seed is a whole number from 0 to 9223372036854775807";

    public string Words => Said(Turns ?? Usual, Seed);

    /// <summary>The two fields as they are typed, or null and why: a number that the host would not take whole goes nowhere.</summary>
    public static MixWish? Read(string turns, string seed, out string? why)
    {
        bool whole = Number(turns, out long? length), drawn = Number(seed, out long? from);
        why = !whole || length is < 1 or > Longest ? BadTurns : drawn ? null : BadSeed;
        return why == null ? new MixWish(length, from) : null;
    }

    private static bool Number(string typed, out long? number)
    {
        string digits = typed.Trim();
        number = long.TryParse(digits, NumberStyles.None, CultureInfo.InvariantCulture, out long read) ? read : null;
        // "1,000" is how the field itself shows the usual length: a number in just that form is taken too.
        if (number == null && long.TryParse(digits, NumberStyles.AllowThousands, CultureInfo.InvariantCulture, out read) && read.ToString("N0", CultureInfo.InvariantCulture) == digits) number = read;
        return digits.Length == 0 || number != null;
    }

    internal static string Said(long turns, long? seed) => turns.ToString("N0", CultureInfo.InvariantCulture) + (turns == 1 ? " turn" : " turns")
        + (seed is { } from ? ", seed " + from.ToString(CultureInfo.InvariantCulture) : "");
}

/// <summary>The scramble as the host's record has it.</summary>
public sealed record MixMade(long Turns, long Seed)
{
    public string Words => MixWish.Said(Turns, Seed);
}

/// <summary>Where a mix stands. The first three go on by themselves, one in each frame.</summary>
public enum MixAt { Stage, Preview, Show, Mixed, Stopped, Failed, Unknown }

/// <summary>What a mix asks of the window.</summary>
public interface IMixHost
{
    /// <summary>The opening of the solve that the window shows, or null while none is open.</summary>
    string? Opening { get; }
    /// <summary>A clock, in seconds.</summary>
    double Now { get; }
    /// <summary>Sends a row for the solve of one opening (<see cref="Expect"/>), with the solver's press behind it.</summary>
    SentCall Send(string row, string args, UserEvent asked, string expect);
    /// <summary>The host's preview now, or null while it cannot be asked.</summary>
    HostPreview? Preview();
    /// <summary>Why the window's own preview cannot be committed now, or null.</summary>
    string? Held();
    /// <summary>The solver is to be told something else than before.</summary>
    void Tell();
}

/// <summary>The mix of one new solve. A commit is the last thing that it can still fail to do: until then the solve is solved, and what the
/// mix has put beside the puzzle goes again when it ends. After it, the solve is mixed whatever comes.</summary>
public sealed class SolveMix
{
    public const string PreviewRow = "operation.preview", CancelRow = "operation.preview.cancel", ClearRow = "operation.phase.edit";
    /// <summary>The draft's phase that holds the scramble. A new solve's draft is empty.</summary>
    public const string Phase = "Core";
    /// <summary>The second press of a double click comes within this time and stops nothing.</summary>
    public const double Early = .5;
    /// <summary>After this time without a frame that shows the preview, the solver is told what keeps it away.</summary>
    public const double Patience = 2;
    private const string UnknownOutcome = "unknown_outcome";

    private readonly IMixHost host;
    private readonly string row;
    private readonly string? expect;
    private readonly MixWish wish;
    private UserEvent asked;
    private ulong preview;
    // Whether the scramble stands in the draft.
    private bool staged;
    private double? began, waits;
    // How the newest job that gave nothing ended.
    private (ulong Job, string? Why) refused;

    /// <param name="host">The window.</param>
    /// <param name="row">The row that draws the scramble of this puzzle.</param>
    /// <param name="wish">What the solver chose.</param>
    /// <param name="asked">The press that asked for the mixed solve.</param>
    public SolveMix(IMixHost host, string row, MixWish wish, UserEvent asked)
    {
        this.host = host; this.row = row; this.wish = wish; this.asked = asked;
        expect = host.Opening is { } opening ? Expect.Opening(opening) : null;
    }

    public MixAt At { get; private set; }
    public bool Live => At <= MixAt.Show;
    /// <summary>The scramble as the host recorded it, once it has: the only numbers that are shown for it.</summary>
    public MixMade? Made { get; private set; }
    /// <summary>Why it did not end mixed, or null.</summary>
    public string? Why { get; private set; }
    /// <summary>Why the scramble still stands in the draft after the mix has ended, or null: it does not.</summary>
    public string? Left { get; private set; }
    /// <summary>What keeps the preview from the screen, or null.</summary>
    public string? Held { get; private set; }
    public string Words => Made?.Words ?? wish.Words;

    // What the solver is told.
    private (MixAt?, MixMade?, string?, string?) Told => (Live ? null : At, Made, Held, Left);

    /// <summary>One frame of the window. No step waits: the host works the preview out beside the frames.</summary>
    public void Step()
    {
        if (!Live) return;
        var told = Told;
        began ??= host.Now;
        switch (At)
        {
            case MixAt.Stage: Stage(); break;
            case MixAt.Preview: Ask(); break;
            case MixAt.Show: Show(); break;
        }
        if (Told != told) host.Tell();
    }

    private void Stage()
    {
        // What an earlier try could not take back goes first.
        if (staged && Clear() is { } still) { Fail(still); return; }
        SentCall sent = Send(row, JsonSerializer.Serialize(new { seed = wish.Seed, length = wish.Turns, phase = Phase }));
        // A scramble of which nobody knows whether it came counts as one that did, so that it is cleared.
        staged = Took(sent) || Lost(sent);
        Made = Took(sent) ? Read(sent.Answer) : null;
        if (Made == null) Fail(Reason(sent)); else At = MixAt.Preview;
    }

    private void Ask()
    {
        SentCall sent = Send(PreviewRow, """{"draft":{"record":"solving/draft"}}""");
        if (sent.Job is not { } job) { Fail(Reason(sent)); return; }
        (preview, At) = (job, MixAt.Show);
    }

    // The host alone says whether a frame has shown the whole preview, so that it can be committed.
    private void Show()
    {
        string? held = HostPreview.Refusal(host.Preview(), preview);
        if (held is Presses.Gone or Presses.Replaced or HostPreview.OutOfDate) { Fail(refused.Job == preview && refused.Why is { } why ? why : held); return; }
        if (held == HostPreview.Committed) { Whole(); return; }
        if (held == null) { Commit(); return; }
        if (held == HostPreview.NotShown) waits ??= host.Now;
        Held = waits is { } since && host.Now - since > Patience && host.Held() is { } away && !PreviewWords.Settles(away) ? away : null;
    }

    private void Commit()
    {
        SentCall sent = Send(PreviewWords.CommitRow, PreviewWords.Named(preview));
        Held = null;
        if (sent is { State: SentState.Ended, Receipt: { Outcome: CommandOutcome.Committed, Moved: true } } || Lost(sent) && Landed) Whole();
        else if (Lost(sent)) (At, Why) = (MixAt.Unknown, Reason(sent));
        else Fail(Reason(sent));
    }

    // The host has committed this preview, whoever asked it to.
    private bool Landed => preview != 0 && HostPreview.Refusal(host.Preview(), preview) == HostPreview.Committed;

    // It is mixed from here on, whatever becomes of the draft.
    private void Whole()
    {
        Left = Clear();
        (At, Held) = (MixAt.Mixed, null);
    }

    private void Fail(string why)
    {
        Drop();
        (At, Why) = (MixAt.Failed, why);
    }

    // The puzzle has not changed. The preview goes, and the scramble leaves the draft.
    private void Drop()
    {
        if (preview != 0 && (host.Preview() is not { } now || now.Id == preview || now.Working?.Id == preview)) Send(CancelRow, PreviewWords.Named(preview));
        (preview, Held, waits) = (0, null, null);
        Left = staged ? Clear() : null;
    }

    private string? Clear()
    {
        SentCall sent = Send(ClearRow, JsonSerializer.Serialize(new { phase = Phase, word = new { recipe = Array.Empty<object>() } }));
        staged = !Took(sent);
        return staged ? Reason(sent) : null;
    }

    /// <summary>The solver's stop. False where there is nothing to stop any more, or only a double click was heard.</summary>
    public bool Stop()
    {
        if (!Live || began is not { } since || host.Now - since < Early) return false;
        Leave();
        return true;
    }

    /// <summary>Ends a mix that still runs, whoever wants it: the window closes, or the solver stopped it.</summary>
    public void Leave()
    {
        if (!Live) return;
        if (Landed) Whole();
        else
        {
            Drop();
            At = MixAt.Stopped;
        }
        host.Tell();
    }

    /// <summary>The solver's press on the one button of a mix that has ended: it mixes a solve that is still solved, and clears the
    /// draft of one that is mixed.</summary>
    public void Again(UserEvent pressed)
    {
        if (Live || At == MixAt.Unknown || At == MixAt.Mixed && Left == null) return;
        asked = pressed;
        if (At == MixAt.Mixed) Left = Clear();
        else (At, Made, Why, Left, began) = (MixAt.Stage, null, null, null, null);
        host.Tell();
    }

    /// <summary>Each receipt of the session: a preview that the host refused says why in the receipt of its job.</summary>
    public void Take(CommandReceipt receipt)
    {
        if (receipt.Job is { } job && receipt.Outcome is not (CommandOutcome.Committed or CommandOutcome.NoEffect)) refused = (job, receipt.Message);
    }

    // A row for another solve than this mix's is refused by the host itself.
    private SentCall Send(string row, string args) => expect == null ? new SentCall(SentState.NotSent, Why: SessionRows.NoSession) : host.Send(row, args, asked, expect);

    private static bool Took(SentCall sent) => sent.Receipt?.Outcome is CommandOutcome.Committed or CommandOutcome.NoEffect;

    // Nobody knows how it ended.
    private static bool Lost(SentCall sent) => sent.State == SentState.NotSent ? sent.Why?.Contains(UnknownOutcome, StringComparison.Ordinal) == true
        : sent.Receipt is null or { Outcome: CommandOutcome.Unknown };

    private static string Reason(SentCall sent) => sent.Why ?? sent.Receipt?.Message ?? SessionFeed.OutcomeUnknown;

    // What the host says that it staged (services.rs, "A scramble in an answer").
    private static MixMade? Read(string? answer) => answer == null ? null : CommandReceipt.Tried(() =>
    {
        using JsonDocument document = JsonDocument.Parse(answer);
        JsonElement made = document.RootElement.GetProperty("scramble");
        return new MixMade(made.GetProperty("length").GetInt64(), made.GetProperty("seed").GetInt64());
    });
}
