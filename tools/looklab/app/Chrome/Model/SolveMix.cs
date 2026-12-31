using System;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// K2, a new solve that starts mixed. The solver's one press makes the solve and then mixes it: the host draws the scramble
// (into the empty draft for Standard, or as an opaque worker job for Jumbling), previews it, and commits it once a frame has
// shown the whole of it. This file sends those rows in their order and says what is there wherever they end. It knows no window:
// the lifecycle (renderer/shell/project/SessionLifecycle.cs) begins it for a solve that it has just made, and for no other.

/// <summary>How one puzzle mixes a new solve: its rows, whether it uses the draft, and its words.</summary>
public sealed record MixWay(string StageRow, string? Phase, string Draft, string CommitRow, string Field, string Unit, string Units, long? Lattice)
{
    public static readonly MixWay Standard = new("session.scramble", SolveMix.Phase, "solving/draft", PreviewWords.CommitRow, "Turns", "turn", "turns", null);
    public static readonly MixWay Jumbling = new("jumble.scramble", null, "jumble/scramble", WordCommit.Row, "Jumble steps", "jumble step", "jumble steps", 10_000);

    public bool UsesDraft => Phase != null;
    // Where a new solve stands before any turn: jumble.on is a change of its state.
    private long Fresh => UsesDraft ? 0 : 1;
    public string BadLength => "a scramble has 1 to " + MixWish.Longest.ToString("N0", CultureInfo.InvariantCulture) + " " + Units;

    public string Words(long count, long? seed, long? lattice = null)
    {
        string steps = count.ToString("N0", CultureInfo.InvariantCulture) + " " + (count == 1 ? Unit : Units);
        string lead = (lattice ?? Lattice) is { } turns ? turns.ToString("N0", CultureInfo.InvariantCulture) + " turns, then " : "";
        return lead + steps + (seed is { } from ? ", seed " + from.ToString(CultureInfo.InvariantCulture) : "");
    }

    /// <summary>What the newest step of a solve's history says of a mix: the scramble stands staged and nothing was turned
    /// (<see cref="MixAt.Stopped"/>), or it is the last turn (<see cref="MixAt.Mixed"/>). Null for any other step, and while the host
    /// takes no step back: then it does not know how the last one ended.</summary>
    public MixAt? Stands(SolveTold<SolveHistoryPage> head) => head.Value.Undo.Can ? Newest(head) : null;

    /// <summary>Whether that stays open only for now: the newest step is a mix's, and the host takes none back until something else has
    /// ended.</summary>
    public bool Paused(SolveTold<SolveHistoryPage> head) => head.Value.Undo.Refusal is { Code: "KN5:capability.commits_paused" or "KN5:busy.commit_in_flight" } && Newest(head) != null;

    private MixAt? Newest(SolveTold<SolveHistoryPage> head) => head.Value.Entries.FirstOrDefault(one => one.Entry == head.Value.At) is not { } last ? null
        : last.Row == StageRow && head.Of.State <= Fresh ? MixAt.Stopped : last.Row == CommitRow && last.Origin?.Kind == "scramble" ? MixAt.Mixed : null;
}

/// <summary>What the solver chose for a new solve that starts mixed. Null is what they did not say: the host then takes its usual
/// length and draws a seed, and its answer says both (<see cref="SolveMix.Made"/>). The window draws none.</summary>
public sealed record MixWish(long? Turns = null, long? Seed = null)
{
    /// <summary>The host's two lengths (rust/c600-command/src/layer/scramble.rs), and its words for a number that it does not take.</summary>
    public const long Usual = 1_000, Longest = 10_000;
    public const string BadTurns = "a scramble has 1 to 10,000 turns", BadSeed = "a seed is a whole number from 0 to 9223372036854775807";

    public string Words => MixWay.Standard.Words(Turns ?? Usual, Seed);

    /// <summary>The two fields as they are typed, or null and why: a number that the host would not take whole goes nowhere.</summary>
    public static MixWish? Read(string turns, string seed, out string? why, MixWay? way = null)
    {
        bool whole = Number(turns, out long? length), drawn = Number(seed, out long? from);
        why = !whole || length is < 1 or > Longest ? (way ?? MixWay.Standard).BadLength : drawn ? null : BadSeed;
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
}

/// <summary>The scramble as the host's record has it.</summary>
public sealed record MixMade(long Turns, long Seed, long? Lattice = null)
{
    public string Words => (Lattice == null ? MixWay.Standard : MixWay.Jumbling).Words(Turns, Seed, Lattice);
}

/// <summary>Where a mix stands. The first four go on by themselves, one in each frame.</summary>
public enum MixAt { Stage, Draw, Preview, Show, Mixed, Stopped, Failed, Unknown }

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
    /// <summary>Progress of a running scramble job from m6h_jobs, or null where none is reported.</summary>
    (ulong Done, ulong Total)? Progress(ulong job) => null;
    /// <summary>The host's finished job result (m6h_job_result), or null while it cannot be read.</summary>
    string? JobResult(string command, string request, string digest) => null;
    /// <summary>The host's pending preview result (m6h_preview_result), or null while it cannot be read.</summary>
    string? PreviewResult(ulong id) => null;
    /// <summary>The newest step of the open solve's history (<see cref="MixWay.Stands"/>), or null while the host cannot be asked.</summary>
    SolveTold<SolveHistoryPage>? Head() => null;
    /// <summary>The newest step of the desk's history, where a staged scramble stands, or null as above.</summary>
    SolveTold<SolveHistoryPage>? Desk() => null;
}

/// <summary>The mix of one new solve. A commit is the last thing that it can still fail to do: until then the solve is solved, and what the
/// mix has put beside the puzzle goes again when it ends. After it, the solve is mixed whatever comes.</summary>
public sealed class SolveMix
{
    public const string PreviewRow = "operation.preview", CancelRow = "operation.preview.cancel", ClearRow = "operation.phase.edit";
    /// <summary>The draft's phase that holds the standard scramble. A new solve's draft is empty.</summary>
    public const string Phase = "Core";
    /// <summary>The second press of a double click comes within this time and stops nothing.</summary>
    public const double Early = .5;
    /// <summary>After this time without a frame that shows the preview, the solver is told what keeps it away.</summary>
    public const double Patience = 2;
    /// <summary>How often progress is polled from m6h_jobs while drawing.</summary>
    public const double ProgressEvery = .25;
    private const string UnknownOutcome = "unknown_outcome";

    private readonly IMixHost host;
    private readonly MixWay way;
    private readonly string? expect;
    private MixWish wish;
    private UserEvent? asked;
    private ulong draw, preview;
    private string? drawCommand, drawRequest, drawUndo;
    // The row that takes the staged scramble back: the desk's, but the moves' for one that an earlier build staged.
    private string drawBack = SessionRows.DeskUndo;
    private CommandReceipt? drawReceipt;
    private double? began, waits, drawPolled;
    // Whether the scramble stands staged (in the draft or jumble/scramble record).
    private bool staged, previewing;
    // The commit takes long and runs on beside the frame. Nothing stops it, and its receipt says what the solve is then.
    private bool committing;
    // How the newest job that gave nothing ended.
    private (ulong Job, string? Why) refused;
    // The scramble was staged before this window had the solve: only its preview says its numbers.
    private bool found;
    // The row that is being sent right now: the host's receipt of it comes within the call.
    private string? sending;

    /// <param name="host">The window.</param>
    /// <param name="way">The table row for this puzzle.</param>
    /// <param name="wish">What the solver chose.</param>
    /// <param name="asked">The press that asked for the mixed solve.</param>
    public SolveMix(IMixHost host, MixWay way, MixWish wish, UserEvent asked)
    {
        this.host = host; this.way = way; this.wish = wish; this.asked = asked;
        expect = host.Opening is { } opening ? Expect.Opening(opening) : null;
    }

    private SolveMix(IMixHost host, MixWay way, MixAt at, SolveHistoryPage page, MixMade? made) : this(host, way, new MixWish(made?.Turns, made?.Seed), null!) =>
        (At, Made, staged, found, drawUndo, drawBack, Left) = (at, made, true, at == MixAt.Stopped, Hint(page.Undo.Args), page.Undo.Row ?? SessionRows.DeskUndo, way.UsesDraft ? "" : null);

    /// <summary>The mix that another window left in the middle, by the newest step of the solve that is open now, or null. It has ended:
    /// the solve is still solved and the scramble stands staged, or the solve is mixed and the draft still holds the scramble. The
    /// solver's press finishes it (<see cref="Again"/>), and nothing is sent before.</summary>
    public static SolveMix? Found(IMixHost host, SolveTold<SolveHistoryPage> head)
    {
        if (MixWay.Standard.Stands(head) == MixAt.Mixed)
            return head.Value.Entries.First(one => one.Entry == head.Value.At).Origin is { Length: { } turns, Seed: { } seed } ? new SolveMix(host, MixWay.Standard, MixAt.Mixed, head.Value, new MixMade(turns, seed)) : null;
        return new[] { MixWay.Standard, MixWay.Jumbling }.FirstOrDefault(one => one.Stands(head) == MixAt.Stopped) is { } way ? new SolveMix(host, way, MixAt.Stopped, head.Value, null) : null;
    }

    /// <summary>Whether this head says later what another window left (<see cref="MixWay.Paused"/>).</summary>
    public static bool Paused(SolveTold<SolveHistoryPage> head) => MixWay.Standard.Paused(head) || MixWay.Jumbling.Paused(head);

    public MixAt At { get; private set; }
    public bool Live => At <= MixAt.Show;
    public bool UsesDraft => way.UsesDraft;
    /// <summary>The scramble as the host recorded it, once it has: the only numbers that are shown for it.</summary>
    public MixMade? Made { get; private set; }
    /// <summary>How far the host says the running draw or preview is, or null.</summary>
    public (ulong Done, ulong Total)? Progress { get; private set; }
    /// <summary>Why it did not end mixed, or null.</summary>
    public string? Why { get; private set; }
    /// <summary>Why the staged scramble could not be cleared after the mix ended, or null: none stands. Empty where nobody tried.</summary>
    public string? Left { get; private set; }
    /// <summary>Whether another window's scramble stands staged, and nothing was done with it yet.</summary>
    public bool Staged => found && At == MixAt.Stopped;
    /// <summary>What keeps the preview from the screen, or null.</summary>
    public string? Held { get; private set; }
    /// <summary>Whether the host does nothing more for this solve before it is opened again: it does not know how a step ended.</summary>
    public bool Shut { get; private set; }
    /// <summary>The numbers of the scramble, or null while nobody knows them.</summary>
    public string? Words => Made?.Words ?? (found ? null : way.Words(wish.Turns ?? MixWish.Usual, wish.Seed));
    public string? Status => At == MixAt.Draw
        ? Progress is { } p ? FormattableString.Invariant($"Drawing: {p.Done:N0} of {p.Total:N0}") : "Drawing scramble"
        : committing ? "Committing; this ends by itself"
        : !way.UsesDraft && previewing ? Progress is { } made ? FormattableString.Invariant($"Preparing preview: {made.Done:N0} of {made.Total:N0}") : "Preparing preview" : null;

    // What the solver is told.
    private (MixAt?, MixMade?, (ulong, ulong)?, bool, bool, string?, string?, bool) Told => (Live ? null : At, Made, Progress, previewing, committing, Held, Left, Shut);

    /// <summary>One frame of the window. No step waits: the host works the draw and preview out beside the frames.</summary>
    public void Step()
    {
        if (!Live && At != MixAt.Unknown) return;
        var told = Told;
        began ??= host.Now;
        switch (At)
        {
            case MixAt.Stage: Stage(); break;
            case MixAt.Draw: Draw(); break;
            case MixAt.Preview: Ask(); break;
            case MixAt.Show: Show(); break;
            case MixAt.Unknown: Look(); break;
        }
        if (Told != told) host.Tell();
    }

    private void Stage()
    {
        // What an earlier try could not take back goes first.
        if (staged && Clear() is { } still) { Fail(still); return; }
        string args = way.UsesDraft
            ? JsonSerializer.Serialize(new { seed = wish.Seed, length = wish.Turns, phase = way.Phase })
            : JsonSerializer.Serialize(new { seed = wish.Seed, length = wish.Turns });
        SentCall sent = Send(way.StageRow, args);
        if (sent is { State: SentState.Running, Job: { } job })
        {
            (draw, drawCommand, drawRequest, drawReceipt, drawPolled, Progress) = (job, TextOf(sent.Answer, "command"), TextOf(sent.Answer, "request"), null, null, null);
            At = MixAt.Draw;
            return;
        }
        // A scramble of which nobody knows whether it came counts as one that did, so that it is cleared.
        staged = Took(sent) || Lost(sent);
        if (Took(sent) && !way.UsesDraft) (drawUndo, drawBack) = (sent.Receipt?.Desk.Undo, SessionRows.DeskUndo);
        Made = Took(sent) ? Read(sent.Answer, way.Lattice != null) ?? ReadJob(sent.Receipt) : null;
        if (Made == null) Fail(Reason(sent)); else At = MixAt.Preview;
    }

    private void Draw()
    {
        if (drawReceipt is { } ended)
        {
            (draw, Progress) = (0, null);
            if (ended.Outcome == CommandOutcome.Committed)
            {
                Made = ReadJob(ended);
                if (Made == null) Fail(SessionFeed.OutcomeUnknown); else At = MixAt.Preview;
            }
            else Fail(ended.Message ?? SessionFeed.OutcomeUnknown);
            return;
        }
        if (drawPolled is null || host.Now - drawPolled >= ProgressEvery)
        {
            drawPolled = host.Now;
            Progress = host.Progress(draw);
        }
    }

    private void Ask()
    {
        SentCall sent = Send(PreviewRow, JsonSerializer.Serialize(new { draft = new { record = way.Draft } }));
        if (sent.Job is not { } job) { Fail(Reason(sent)); return; }
        (preview, previewing, At) = (job, !way.UsesDraft, MixAt.Show);
    }

    // The host alone says whether a frame has shown the whole preview, so that it can be committed.
    private void Show()
    {
        HostPreview? now = host.Preview();
        if (committing)
        {
            // The receipt comes within some frames once the host can be asked again. Without one nobody knows how the commit ended.
            waits = now == null ? null : waits ?? host.Now;
            if (host.Now - waits > Patience) Ends(new SentCall(SentState.Ended));
            return;
        }
        previewing = !way.UsesDraft && now?.Working != null;
        if (!previewing) Progress = null;
        else if (drawPolled is null || host.Now - drawPolled >= ProgressEvery) (drawPolled, Progress) = (host.Now, now!.Turned);
        string? held = HostPreview.Refusal(now, preview);
        if (held is Presses.Gone or Presses.Replaced or HostPreview.OutOfDate) { Fail(refused.Job == preview && refused.Why is { } why ? why : held); return; }
        if (held == HostPreview.Committed) { Whole(); return; }
        if (held == null) { Commit(); return; }
        if (held == HostPreview.NotShown) waits ??= host.Now;
        Held = waits is { } since && host.Now - since > Patience && host.Held() is { } away && !PreviewWords.Settles(away) ? away : null;
    }

    private void Commit()
    {
        if (found)
        {
            if ((Made = Previewed(host.PreviewResult(preview))) is not { } made) { Fail(HostPreview.Unread); return; }
            (wish, found) = (new MixWish(made.Turns, made.Seed), false);
        }
        string? args = way.UsesDraft ? PreviewWords.Named(preview) : CommitArgs(host.PreviewResult(preview), preview, way.Draft);
        if (args == null) { Fail(HostPreview.Unread); return; }
        SentCall sent = Send(way.CommitRow, args);
        Held = null;
        if (sent.State == SentState.Running) (committing, waits) = (true, null); else Ends(sent);
    }

    private void Ends(SentCall sent)
    {
        committing = false;
        if (sent is { State: SentState.Ended, Receipt: { Outcome: CommandOutcome.Committed, Moved: true } } || Lost(sent) && Landed) Whole();
        else if (Lost(sent)) (At, Why, waits) = (MixAt.Unknown, Reason(sent), null);
        else Fail(Reason(sent));
    }

    // The host has committed this preview, whoever asked it to.
    private bool Landed => preview != 0 && HostPreview.Refusal(host.Preview(), preview) == HostPreview.Committed;

    // Nobody told how the commit ended. The solve's own history does, as soon as the host takes a step again.
    private void Look()
    {
        if (host.Now - waits < Patience) return;
        waits = host.Now;
        // A host that cannot be asked now, or takes no step for now, says nothing of the solve.
        if (host.Head() is not { } head || way.Paused(head)) return;
        // That it is mixed stands with the moves, and that the scramble is only staged on the desk.
        SolveTold<SolveHistoryPage>? desk = host.Desk();
        if (desk != null && way.Paused(desk)) return;
        MixAt? stands = way.Stands(head) ?? (desk == null ? null : way.Stands(desk));
        if (stands == MixAt.Mixed) Whole(); else if (stands == MixAt.Stopped) Fail(null); else Shut = true;
    }

    // It is mixed from here on, whatever becomes of the draft.
    private void Whole()
    {
        Left = way.UsesDraft ? Clear() : null;
        if (!way.UsesDraft) (staged, drawUndo) = (false, null);
        (At, Held, Progress, previewing) = (MixAt.Mixed, null, null, false);
    }

    private void Fail(string? why)
    {
        Drop();
        (At, Why) = (MixAt.Failed, why);
    }

    // The puzzle has not changed. Any running draw or preview goes, and any staged scramble is cleared.
    private void Drop()
    {
        if (draw != 0)
        {
            Send(SessionRows.Stop, JsonSerializer.Serialize(new { job = draw }));
            draw = 0;
        }
        if (preview != 0 && (host.Preview() is not { } now || now.Id == preview || now.Working?.Id == preview)) Send(CancelRow, PreviewWords.Named(preview));
        (preview, Held, waits, Progress, previewing, found) = (0, null, null, null, false, false);
        Left = staged ? Clear() : null;
    }

    private string? Clear()
    {
        if (way.UsesDraft)
        {
            SentCall sent = Send(ClearRow, JsonSerializer.Serialize(new { phase = way.Phase, word = new { recipe = Array.Empty<object>() } }));
            staged = !Took(sent);
            return staged ? Reason(sent) : null;
        }
        if (drawUndo == null) { staged = false; return null; }
        SentCall undone = Send(drawBack, "{\"hint\":" + drawUndo + "}");
        if (!Took(undone)) return Reason(undone);
        (staged, drawUndo) = (false, null);
        return null;
    }

    /// <summary>The solver's stop. False where there is nothing to stop any more, or only a double click was heard.</summary>
    public bool Stop()
    {
        if (!Live || committing || began is not { } since || host.Now - since < Early) return false;
        Leave();
        return true;
    }

    /// <summary>Ends a mix that still runs, whoever wants it: the window closes, or the solver stopped it.</summary>
    public void Leave()
    {
        if (!Live || committing) return;
        if (Landed) Whole();
        else
        {
            Drop();
            At = MixAt.Stopped;
        }
        host.Tell();
    }

    /// <summary>The solver's press on the one button of a mix that has ended: it mixes a solve that is still solved, with the scramble
    /// that stands where another window left one, and clears the draft of one that is mixed.</summary>
    public void Again(UserEvent pressed)
    {
        if (Live || At == MixAt.Unknown || At == MixAt.Mixed && Left == null) return;
        asked = pressed;
        if (At == MixAt.Mixed) Left = Clear();
        else (At, Made, Why, Left, began, draw, drawCommand, drawRequest, drawReceipt, drawPolled, Progress, previewing) =
            (found ? MixAt.Preview : MixAt.Stage, null, null, null, null, 0, null, null, null, null, null, false);
        host.Tell();
    }

    /// <summary>Each receipt of the session: a draw job's end, a refused preview's reason and what became of a long commit arrive
    /// here.</summary>
    public void Take(CommandReceipt receipt)
    {
        if (committing && receipt.Row == way.CommitRow) { Ends(new SentCall(SentState.Ended) { Receipt = receipt }); host.Tell(); return; }
        if (receipt.Job is not { } job) return;
        if (job == draw && draw != 0)
        {
            drawReceipt = receipt;
            if (receipt.Outcome == CommandOutcome.Committed) (staged, drawUndo, drawBack) = (true, receipt.Desk.Undo, SessionRows.DeskUndo);
        }
        if (receipt.Outcome is not (CommandOutcome.Committed or CommandOutcome.NoEffect)) refused = (job, receipt.Message);
    }

    /// <summary>Whether a receipt is of a command that this mix sent, so that it is no act of the solver's (<see cref="SolveTime"/>).
    /// A draw and a long commit have theirs after the call: only a mix stages a scramble, and a commit names its preview.</summary>
    public bool Sent(CommandReceipt receipt) => receipt.Row != null && (receipt.Row == way.StageRow || receipt.Row == way.CommitRow && preview != 0 && receipt.Preview == preview
        || receipt.Source == "invoke" && receipt.Row == sending);

    /// <summary>Reads progress of a running job from m6h_jobs, or null where absent or unreadable.</summary>
    public static (ulong Done, ulong Total)? ReadProgress(string answer, ulong job) => CommandReceipt.Tried(() =>
    {
        using JsonDocument document = JsonDocument.Parse(answer);
        foreach (JsonElement entry in document.RootElement.GetProperty("jobs").EnumerateArray())
        {
            if (entry.GetProperty("job").GetUInt64() == job && entry.TryGetProperty("progress", out JsonElement p) && p.ValueKind == JsonValueKind.Object)
                return Tuple.Create(p.GetProperty("done").GetUInt64(), p.GetProperty("total").GetUInt64());
        }
        return null;
    }) is { } found ? (found.Item1, found.Item2) : null;

    // A row for another solve than this mix's is refused by the host itself.
    private SentCall Send(string row, string args)
    {
        if (expect == null || asked == null) return new SentCall(SentState.NotSent, Why: expect == null ? SessionRows.NoSession : SessionGate.SolverOnly);
        SentCall sent;
        sending = row;
        try { sent = host.Send(row, args, asked, expect); }
        finally { sending = null; }
        Shut = sent.State != SentState.Running && (Lost(sent) || sent.Receipt?.Code?.Contains(UnknownOutcome, StringComparison.Ordinal) == true);
        return sent;
    }

    private static bool Took(SentCall sent) => sent.Receipt?.Outcome is CommandOutcome.Committed or CommandOutcome.NoEffect;

    // Nobody knows how it ended.
    private static bool Lost(SentCall sent) => sent.State == SentState.NotSent ? sent.Why?.Contains(UnknownOutcome, StringComparison.Ordinal) == true
        : sent.Receipt is null or { Outcome: CommandOutcome.Unknown };

    private static string Reason(SentCall sent) => sent.Why ?? sent.Receipt?.Message ?? SessionFeed.OutcomeUnknown;

    private MixMade? ReadJob(CommandReceipt? ended)
    {
        if (ended == null) return null;
        string? answer = host.JobResult(ended.Command ?? drawCommand ?? "", ended.Request ?? drawRequest ?? "", ended.Result?.Digest ?? "");
        return answer == null ? null : CommandReceipt.Tried(() =>
        {
            using JsonDocument document = JsonDocument.Parse(answer);
            JsonElement root = document.RootElement;
            if (root.ValueKind != JsonValueKind.Object || root.GetProperty("stale").GetBoolean() || root.GetProperty("dropped").GetBoolean()) return null;
            return ReadScramble(root.GetProperty("value").GetProperty("scramble"), way.Lattice != null);
        });
    }

    // The scramble that the pending preview is of, or null where the host tells of none.
    private MixMade? Previewed(string? answer) => answer == null ? null : CommandReceipt.Tried(() =>
    {
        using JsonDocument document = JsonDocument.Parse(answer);
        JsonElement root = document.RootElement;
        if (root.ValueKind != JsonValueKind.Object || root.GetProperty("stale").GetBoolean() || root.GetProperty("preview").GetUInt64() != preview) return null;
        JsonElement origin = root.GetProperty("effect").GetProperty("origin");
        return origin.GetProperty("kind").GetString() == "scramble" ? ReadScramble(origin, way.Lattice != null) : null;
    });

    private static string? Hint(string? args) => args == null ? null : CommandReceipt.Tried(() =>
    {
        using JsonDocument document = JsonDocument.Parse(args);
        return document.RootElement.GetProperty("hint").GetRawText();
    });

    // What the host says that it staged (services.rs, "A scramble in an answer").
    private static MixMade? Read(string? answer, bool needsLattice) => answer == null ? null : CommandReceipt.Tried(() =>
    {
        using JsonDocument document = JsonDocument.Parse(answer);
        return ReadScramble(document.RootElement.GetProperty("scramble"), needsLattice);
    });

    private static MixMade? ReadScramble(JsonElement made, bool needsLattice)
    {
        long length = made.GetProperty("length").GetInt64(), seed = made.GetProperty("seed").GetInt64();
        if (length is < 1 or > MixWish.Longest || seed < 0) return null;
        long? lattice = null;
        if (needsLattice)
        {
            long leading = made.GetProperty("lattice_length").GetInt64();
            if (leading is < 1 or > MixWish.Longest) return null;
            lattice = leading;
        }
        return new MixMade(length, seed, lattice);
    }

    // Only opaque scramble commit_args from a fresh preview of this id are taken; explicit letters are refused.
    private static string? CommitArgs(string? answer, ulong id, string draft) => answer == null ? null : CommandReceipt.Tried(() =>
    {
        using JsonDocument document = JsonDocument.Parse(answer);
        JsonElement root = document.RootElement;
        if (root.ValueKind != JsonValueKind.Object || root.GetProperty("stale").GetBoolean()) return null;
        JsonElement value = root.GetProperty("value");
        if (value.GetProperty("id").GetUInt64() != id || !value.TryGetProperty("commit_args", out JsonElement call) || call.ValueKind != JsonValueKind.Object) return null;
        if (call.GetProperty("preview").GetUInt64() != id) return null;
        JsonElement letters = call.GetProperty("letters");
        if (letters.ValueKind != JsonValueKind.Object || !letters.TryGetProperty("scramble", out JsonElement rec) || rec.GetString() != draft) return null;
        return call.GetRawText();
    });

    private static string? TextOf(string? answer, string field) => answer == null ? null : CommandReceipt.Tried(() =>
    {
        using JsonDocument document = JsonDocument.Parse(answer);
        return document.RootElement.TryGetProperty(field, out JsonElement v) && v.ValueKind == JsonValueKind.String ? v.GetString() : null;
    });
}
