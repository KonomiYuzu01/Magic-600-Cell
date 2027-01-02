using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// K2, hook 4 of docs/progress/1.0/k2-wiring-1-plan.md (SM-02): the one stream that says what happened in the open solve. Light,
// marks, motion and sound listen to it and to nothing else. It takes the host's receipts, the ends of jobs, the host's preview
// and the revision that the views draw, and it works out nothing about the puzzle: what the host does not say is not told. It
// draws nothing, sends nothing, and asks the host for one reading only, SolveFacts.
// Each package that raises a kind settles whether it is durable: whether it tells of the solve as the host keeps it, or of this moment only.

public enum SolveKind
{
    Committed, Redone, TurnedBack, Jumped, LockSet, LockReleased, StripChanged, NextActivated, RouteSwitched,
    PiecePlaced, BlockJoined, OrbitFinished, ColoursRestored, Solved, PreviewShown, PreviewDropped, PreviewStale, Refused, JobDone,
    // For the parts and styles of ADR-D01, revision 7: a turn's shadow over the puzzle, a goal, a side line of the solve, a locked layer that a
    // preview would touch. Only the last has a source yet.
    ShadowShown, ShadowKept, GoalNamed, BranchOpened, BranchTaken, BranchDropped, LayerTouched,
}

// One kind of event. Durable: it comes from a commit that the host took, and is told once for its entry; a passing one is of the
// moment and is not told again. From is the host's fact that it is told from, or SolveEvents.NoneYet.
public sealed record SolveSource(SolveKind Kind, string Name, bool Durable, string From);

public sealed record SolveJobEnd(string Owner, ulong Job, string? Row, TaskState End);

// One event. Id is the same whenever the same event is told of. Of is the solve's opening, puzzle, revision and state digest after
// it, or null where a lost receipt had them. Order is the number of the action that it comes from; a passing event has that of
// the newest one. Revision is the first engine revision whose picture shows it.
public sealed record SolveEvent(string Id, SolveKind Kind, SolveMoment? Of, long? Order, ulong Revision)
{
    // The receipt that told it: its row, its letters, its words. Null for a preview, a job of a view and what a reading told.
    public CommandReceipt? Receipt { get; init; }
    // Whether the write was uncertain, and only the solve's next opening said that it landed.
    public bool Settled { get; init; }
    // How many pieces were left after what the host earned a moment for.
    public long? Left { get; init; }
    // Which orbit is finished.
    public int? Orbit { get; init; }
    // Which of the solver's own blocks is together: current or home.
    public string? Block { get; init; }
    // Whether the next turn goes into the draft from now on, or to the puzzle.
    public bool? Draft { get; init; }
    public ulong? Preview { get; init; }
    public SolveJobEnd? Job { get; init; }
}

// A moment as the host gives it: which, the action that earned it, the pieces that were left, and which orbit is finished or which
// block is together.
public sealed record SolveEarned(SolveKind Kind, long Entry, long Left, int? Orbit, string? Block = null)
{
    private static readonly IReadOnlyDictionary<string, SolveKind> Names = new Dictionary<string, SolveKind>
    {
        ["piece_placed"] = SolveKind.PiecePlaced, ["block_joined"] = SolveKind.BlockJoined, ["orbit_finished"] = SolveKind.OrbitFinished, ["colours_restored"] = SolveKind.ColoursRestored, ["complete"] = SolveKind.Solved,
    };

    // A moment that this build has no kind for is left out.
    internal static SolveEarned[] Read(JsonElement moments) => moments.EnumerateArray().Where(m => Names.ContainsKey(m.GetProperty("moment").GetString()!))
        .Select(m => new SolveEarned(Names[m.GetProperty("moment").GetString()!], m.GetProperty("entry").GetInt64(), m.GetProperty("left").GetInt64(), m.TryGetProperty("orbit", out JsonElement orbit) && orbit.ValueKind == JsonValueKind.Number ? orbit.GetInt32() : null,
            m.TryGetProperty("block", out JsonElement block) && block.ValueKind == JsonValueKind.String ? block.GetString() : null)).ToArray();
}

// What the host says of the solve as it stands (renderer/bridge/host/src/readings.rs, solve.completion): the action that began it,
// how it started, and the moments that it has earned. Complete, Colours and Left are null where they are not known.
public sealed record SolveFacts(long Entry, string Start, bool Practice, bool? Complete, bool? Colours, long? Left, IReadOnlyList<SolveEarned> Earned)
{
    public static readonly SolveRequest<SolveFacts> Request = new("{\"read\":\"solve.completion\",\"limit\":0,\"after\":null,\"at\":null}", root =>
    {
        JsonElement value = root.GetProperty("value"), facts = value.GetProperty("facts"), solve = value.GetProperty("solve");
        bool known = facts.ValueKind != JsonValueKind.Null;
        return new SolveFacts(solve.GetProperty("entry").GetInt64(), solve.GetProperty("start").GetString()!, solve.GetProperty("practice").GetBoolean(),
            known ? facts.GetProperty("complete").GetBoolean() : null, known ? facts.GetProperty("colours_restored").GetBoolean() : null, known ? facts.GetProperty("left").GetInt64() : null,
            SolveEarned.Read(value.GetProperty("moments")));
    });
}

// What the stream of the next opening is told of the one before: where that solve stood, and the row whose write was uncertain there.
public sealed record SolveSeen(string Session, long? Order, string? Uncertain);

/// <summary>
/// The events of one opening of one solve. Another opening (<see cref="After"/>) and a reset (<see cref="AfterReset"/>) end them and
/// make others: the listeners, the waiting events and the knowledge go with the earlier ones, and whoever listens is asked to listen
/// to the new ones (SolveEventsLive).
/// </summary>
public sealed class SolveEvents
{
    public const string NoneYet = "none yet";
    // The events that may wait for their picture; and in how many steps the host is asked about one preview, and then in one of how
    // many: its pane may be out of sight for long, and that it was shown at last is told too.
    public const int Kept = 1024, Tries = 120, Rarely = 30;

    public static readonly IReadOnlyList<SolveSource> Sources = new SolveSource[]
    {
        new(SolveKind.Committed, "turn.committed", true, "a receipt: one new step that moved pieces"),
        new(SolveKind.Redone, "turn.redone", true, "a receipt: one step repeated"),
        new(SolveKind.TurnedBack, "turn.back", true, "a receipt: one step taken back"),
        new(SolveKind.Jumped, "history.jumped", true, "a receipt: a row that jumps, or more than one step"),
        new(SolveKind.LockSet, "lock.set", true, "a receipt of a row that sets a lock"),
        new(SolveKind.LockReleased, "lock.released", true, "a receipt of a row that takes a lock away"),
        new(SolveKind.StripChanged, "strip.changed", true, "a receipt of orbit.switch, buffer.assign or target.current.set"),
        new(SolveKind.NextActivated, "next.activated", true, "a receipt of target.next.activate"),
        new(SolveKind.RouteSwitched, "route.switched", false, "the host's route after a receipt: the draft or the puzzle, and not as before"),
        new(SolveKind.PiecePlaced, "piece.placed", true, "a receipt's moment piece_placed"),
        new(SolveKind.BlockJoined, "block.joined", true, "a receipt's moment block_joined"),
        new(SolveKind.OrbitFinished, "orbit.finished", true, "a receipt's moment orbit_finished"),
        new(SolveKind.ColoursRestored, "colours.restored", true, "a receipt's moment colours_restored"),
        new(SolveKind.Solved, "solve.finished", true, "a receipt's moment complete"),
        new(SolveKind.PreviewShown, "preview.shown", false, "the host's preview: a presented frame showed the whole of it"),
        new(SolveKind.PreviewDropped, "preview.dropped", false, "the host's preview: it holds that one no more"),
        new(SolveKind.PreviewStale, "preview.stale", false, "the host's preview: stale"),
        new(SolveKind.Refused, "command.refused", false, "a receipt: refused"),
        new(SolveKind.JobDone, "job.done", false, "a job's receipt, or its end in the list of jobs"),
        new(SolveKind.ShadowShown, "shadow.shown", false, "the loose step: a presented frame showed it"), new(SolveKind.ShadowKept, "shadow.kept", false, "the loose step: it stands in the row, and is loose no more"),
        new(SolveKind.GoalNamed, "goal.named", false, "a receipt of solve.goal.begin or solve.goal.name"),
        new(SolveKind.BranchOpened, "branch.opened", false, "a receipt of session.branch.open"), new(SolveKind.BranchTaken, "branch.taken", true, "a receipt of session.branch.take"), new(SolveKind.BranchDropped, "branch.dropped", false, "a receipt of session.branch.drop that hides a line"),
        new(SolveKind.LayerTouched, "layer.touched", false, "the host's result of the preview that stands: its effect's touched"),
    };

    private const string ResetRow = "session.reset";
    private static readonly IReadOnlyDictionary<string, SolveKind> Rows = new Dictionary<string, SolveKind>
    {
        ["protection.position.protect"] = SolveKind.LockSet, ["protection.orbit.set"] = SolveKind.LockSet,
        ["protection.position.release"] = SolveKind.LockReleased, ["protection.orbit.unlock"] = SolveKind.LockReleased,
        ["orbit.switch"] = SolveKind.StripChanged, ["buffer.assign"] = SolveKind.StripChanged, ["target.current.set"] = SolveKind.StripChanged, ["target.next.activate"] = SolveKind.NextActivated,
        [SolveTree.BeginRow] = SolveKind.GoalNamed, [SolveTree.NameRow] = SolveKind.GoalNamed, [SolveTree.OpenRow] = SolveKind.BranchOpened, [SolveTree.TakeRow] = SolveKind.BranchTaken,
    };
    // A line that is shown again is not hidden, by what was sent.
    private static bool Hides(string? args) { if (args == null) return false; using JsonDocument document = J.Parse(args); return document.RootElement.TryGetProperty("on", out JsonElement on) && on.ValueKind == JsonValueKind.True; }
    private const string LayerRow = "protection.layer.";
    // What a row of a layer did, by what was sent: closed from now on, or something let go, which alone is confirmed. An open layer that is
    // made, named or filled locks nothing and lets nothing go.
    private static SolveKind? OfLayer(string row, string? args)
    {
        if (row == LayerRow + "remove") return SolveKind.LockReleased;
        if (args == null) return null;
        using JsonDocument document = J.Parse(args);
        bool Says(string name, bool what) => document.RootElement.TryGetProperty(name, out JsonElement said) && said.ValueKind == (what ? JsonValueKind.True : JsonValueKind.False);
        return Says("confirm", true) || row == LayerRow + "switch" && Says("on", false) ? SolveKind.LockReleased : Says("on", true) ? SolveKind.LockSet : null;
    }
    // A step back or on in the history that is no turn, and a change of the mode, which moves no sticker.
    private static readonly IReadOnlyList<string> Jumps = Array.AsReadOnly(new[] { ResetRow, "session.rollback", "session.checkpoint.restore", "session.branch.select" }), Modes = Array.AsReadOnly(new[] { "jumble.on", "jumble.off" });

    // The one opening that these events are of, or null for whichever the receipts open next.
    private readonly (string Session, string Epoch)? named;
    private readonly SolveSeen? before;
    private (string Session, string Epoch)? of, left;
    // The number of the reset's receipt that these events begin with, or 0. What came before it is of the solve that it ended.
    private readonly long reset;
    private bool over;
    private long last;
    private readonly HashSet<long> missing = new();
    // The moments of the receipts that are on their way, by the receipts' numbers, and those that are known.
    private readonly Dictionary<long, SolveEarned[]> told = new();
    private readonly HashSet<(SolveKind Kind, long Entry, int? Orbit, string? Block)> earned = new();
    private long? order;
    private ulong revision;
    private string? uncertain;
    // The facts are read once: at the opening, and again after receipts were lost. since is the action up to which nothing that
    // the reading says is new.
    private bool due;
    private long asked;
    private long? since;
    private readonly List<SolveEvent> waiting = new();
    // The engine revisions at which the state changed, from the one on the screen on.
    private readonly List<ulong> moved = new();
    private IReadOnlyList<SessionJob>? list;
    private HashSet<(string Owner, ulong Job)> foreign = new();
    private SessionJob[] jobs = Array.Empty<SessionJob>();
    private ulong preview;
    private bool stands;
    // The preview that the host was told of as one that touches a closed layer.
    private ulong touches;
    // The loose step that the window had last, and whether it was told that its shadow stands.
    private string? loose;
    private bool shaded;
    private (int? Id, PreviewStatus? Status, bool Done) window;
    // The steps since the host is asked about it, or -1 when there is nothing more to ask.
    private int asks = -1;
    // Whether the next turn goes into the draft, as the host last said, or null where it has no route. A receipt that moved nothing
    // may have changed it, so it is asked after each: routes says that it is due. The first answer is where it stands, and no news.
    private bool? draft;
    private bool routes;

    public SolveEvents(string? session = null, string? epoch = null, SolveSeen? before = null, long reset = 0)
    {
        named = session == null ? null : (session, epoch ?? "");
        (this.before, this.reset) = (before, reset);
    }

    /// <summary>What one receipt, one job or one preview brought, all of it together, as soon as the window knows it.</summary>
    public event Action<IReadOnlyList<SolveEvent>>? Happened;
    /// <summary>One event, once a frame draws the solve with it. False: the solve has moved on in that frame, so nothing is drawn of
    /// the event as if it stood now.</summary>
    public event Action<SolveEvent, bool>? Shown;
    /// <summary>The host's facts were read (<see cref="Facts"/>). They are where the solve stood then, and no news.</summary>
    public event Action? Learned;

    /// <summary>Where the solve stands, by its newest receipt.</summary>
    public SolveMoment? Present { get; private set; }
    /// <summary>The facts of the last reading, or null before the first one.</summary>
    public SolveFacts? Facts { get; private set; }

    /// <summary>What a receipt says that happened, but for its moments. A job's end is one whatever its outcome.</summary>
    public static IReadOnlyList<SolveKind> Of(CommandReceipt receipt)
    {
        var kinds = new List<SolveKind>();
        string row = receipt.Row ?? "";
        if (receipt.Job != null) kinds.Add(SolveKind.JobDone);
        if (receipt.Outcome == CommandOutcome.Refused && row.Length > 0) kinds.Add(SolveKind.Refused);
        if (receipt.Outcome != CommandOutcome.Committed) return kinds;
        if (Rows.TryGetValue(row, out SolveKind kind)) kinds.Add(kind);
        else if (row.StartsWith(LayerRow, StringComparison.Ordinal)) { if (OfLayer(row, receipt.Args) is { } locks) kinds.Add(locks); }
        else if (row == SolveTree.DropRow) { if (Hides(receipt.Args)) kinds.Add(SolveKind.BranchDropped); }
        else if (receipt.Moved && !Modes.Contains(row))
        {
            if (Jumps.Contains(row) || receipt.Steps > 1) kinds.Add(SolveKind.Jumped);
            else if (receipt.Way is { } way) kinds.Add(way switch { HistoryWay.Undo => SolveKind.TurnedBack, HistoryWay.Redo => SolveKind.Redone, _ => SolveKind.Committed });
        }
        return kinds;
    }

    // The number of the newest action after a receipt: each hint names it. Null where nothing was done yet.
    private static long? OrderOf(CommandReceipt receipt)
    {
        if ((receipt.Moves.Undo ?? receipt.Moves.Redo ?? receipt.Layout.Undo ?? receipt.Layout.Redo ?? receipt.Desk.Undo ?? receipt.Desk.Redo) is not { } hint) return null;
        using JsonDocument document = J.Parse(hint);
        return document.RootElement.TryGetProperty("order", out JsonElement order) && order.ValueKind == JsonValueKind.Number ? order.GetInt64() : null;
    }

    /// <summary>The answer of m6h_receipts that the feed takes next: the moments that its receipts carry.</summary>
    public void Read(string receipts)
    {
        // Most answers have none, and a turn need not read them twice.
        if (over || !receipts.Contains("\"moment\":", StringComparison.Ordinal)) return;
        CommandReceipt.Tried<object>(() =>
        {
            using JsonDocument document = J.Parse(receipts);
            foreach (JsonElement receipt in document.RootElement.GetProperty("receipts").EnumerateArray())
                if (receipt.GetProperty("sequence").GetInt64() is var number && (number > last || missing.Contains(number)) && receipt.TryGetProperty("moments", out JsonElement moments) && SolveEarned.Read(moments) is { Length: > 0 } one)
                    told[number] = one;
            return null;
        });
    }

    /// <summary>Begins at a receipt that the window has taken already. Nothing of it is told.</summary>
    public void Begin(CommandReceipt newest)
    {
        if (over || !Opens(newest)) return;
        last = Math.Max(last, newest.Sequence);
        Stand(newest, OrderOf(newest));
    }

    /// <summary>One receipt, once the feed has followed it.</summary>
    public void Take(CommandReceipt receipt)
    {
        if (over) return;
        bool late = receipt.Sequence <= last, lost = !late && last > 0 && receipt.Sequence > last + 1;
        // A listener of the feed may read the next receipts before this one comes here: a number that was passed over is still taken.
        if (late && !missing.Remove(receipt.Sequence)) return;
        if (lost)
        {
            missing.RemoveWhere(number => number < receipt.Sequence - Kept);
            for (long number = Math.Max(last + 1, receipt.Sequence - Kept); number < receipt.Sequence; number++) missing.Add(number);
        }
        last = Math.Max(last, receipt.Sequence);
        if (receipt.Sequence < reset) return;
        SolveEarned[] moments = told.Remove(receipt.Sequence, out SolveEarned[]? its) ? its : Array.Empty<SolveEarned>();
        SolveSeen? was = Seen();
        long? at = OrderOf(receipt);
        if ((receipt.Session, receipt.Epoch) == of) { if (lost) Lose(receipt); }
        else if (!Opens(receipt)) return;

        // What no command explains is the solve's opening. Only a write that was uncertain when the window last saw this solve can
        // have landed by it, and it is then that command's.
        bool settled = receipt.Source == "session" && was?.Uncertain != null && was.Session == receipt.Session && at > was.Order;
        IReadOnlyList<SolveKind> kinds = settled ? Of(receipt with { Row = was!.Uncertain }) : receipt.Source == "session" ? Array.Empty<SolveKind>() : Of(receipt);
        List<SolveEvent> events = kinds.Select(kind => Event(kind, receipt.Moment, at, receipt.EngineRevision, "r" + Text(receipt.Sequence)) with
        {
            Receipt = receipt, Settled = settled, Job = kind == SolveKind.JobDone ? new SolveJobEnd("session", receipt.Job!.Value, receipt.Row, EndOf(receipt.Outcome)) : null,
        }).ToList();
        foreach (SolveEarned one in moments.Where(one => earned.Add((one.Kind, one.Entry, one.Orbit, one.Block))))
            events.Add(Event(one.Kind, receipt.Moment, one.Entry, receipt.EngineRevision, "", one.Orbit, one.Block) with { Receipt = receipt, Settled = settled, Left = one.Left });
        // The preview that a commit used went with it.
        if (receipt.Moved && receipt.Preview == preview) stands = false;
        if (late) moved.Add(receipt.EngineRevision); else Stand(receipt, at);
        // Every number that was passed over has come after all, so there is nothing to ask the host.
        if (late && missing.Count == 0 && Facts != null) due = false;
        Tell(events);
    }

    // Whether a receipt of another opening than the one so far begins this stream anew. One of a solve that was left does not.
    private bool Opens(CommandReceipt receipt)
    {
        (string, string) its = (receipt.Session, receipt.Epoch);
        if (named != null ? named != its : its == left) return false;
        (left, of) = (of, its);
        waiting.Clear(); moved.Clear(); earned.Clear();
        (Present, Facts, order, uncertain) = (null, null, null, null);
        (list, jobs, preview, stands, draft, touches, loose, shaded) = (null, Array.Empty<SessionJob>(), 0, false, null, 0, null, false);
        (due, since) = (true, OrderOf(receipt));
        return true;
    }

    // Receipts were lost: what they told is read from the host, and the picture before them says nothing of the one after.
    private void Lose(CommandReceipt receipt)
    {
        if (!due) (due, since) = (true, order);
        moved.Add(receipt.EngineRevision);
    }

    private void Stand(CommandReceipt receipt, long? at)
    {
        if (receipt.Outcome == CommandOutcome.Unknown) uncertain = receipt.Row ?? "";
        else if (at > order) uncertain = null;
        (Present, order, revision, routes) = (receipt.Moment, at ?? order, receipt.EngineRevision, true);
        if (receipt.Moved) moved.Add(receipt.EngineRevision);
    }

    /// <summary>One step of the window after its frame, which drew <paramref name="adopted"/>. The facts are read here, once, and not
    /// while the window is <paramref name="busy"/> with a turn or a key, which a reading would end.</summary>
    public void Step(ulong adopted, ISolveReader reader, bool busy)
    {
        if (over || of == null) return;
        Show(adopted);
        // A reading that failed, or that the solve has outrun, is asked for again after the next receipt and never in each frame.
        if (over || !due || busy || Present is not { } present || asked == last) return;
        asked = last;
        SolveAnswer<SolveFacts> answer = reader.Read(SolveFacts.Request, present);
        if (over || asked != last || answer is not SolveTold<SolveFacts> { Value: { } facts }) return;
        (due, Facts) = (false, facts);
        missing.Clear();
        // Only what is of a later action than the last one that the window knew of is news. Its receipt is lost, and its state with it.
        SolveEvent[] news = facts.Earned.Where(one => earned.Add((one.Kind, one.Entry, one.Orbit, one.Block)) && one.Entry > since).Select(one => Event(one.Kind, null, one.Entry, revision, "", one.Orbit, one.Block) with { Left = one.Left }).ToArray();
        Safe.Raise(Learned);
        Tell(news);
    }

    private void Show(ulong adopted)
    {
        ulong drawn = moved.Where(at => at <= adopted).DefaultIfEmpty().Max();
        moved.RemoveAll(at => at < drawn);
        SolveEvent[] ready = waiting.Where(one => one.Revision <= adopted).ToArray();
        waiting.RemoveAll(one => one.Revision <= adopted);
        foreach (SolveEvent one in ready) { if (over) return; Safe.Raise(Shown, one, one.Of != null && drawn <= one.Revision); }
    }

    private void Tell(IReadOnlyList<SolveEvent> events)
    {
        if (over || events.Count == 0) return;
        if (Shown != null) waiting.AddRange(events);
        Safe.Raise(Happened, events);
        // Where no picture comes for long, the oldest are told without one.
        while (waiting.Count > Kept) { SolveEvent oldest = waiting[0]; waiting.RemoveAt(0); Safe.Raise(Shown, oldest, false); }
    }

    /// <summary>The live jobs of the views and the research, whose ends have no receipt. <paramref name="end"/> says how one that the
    /// list no longer has ended. A job that ran when the solve was opened is not this solve's.</summary>
    public void Jobs(IReadOnlyList<SessionJob> live, Func<SessionJob, TaskState> end)
    {
        if (over || of == null || ReferenceEquals(live, list)) return;
        HashSet<(string Owner, ulong Job)> there = live.Select(job => (job.Owner, job.Job)).ToHashSet();
        if (list == null) foreign = there;
        SessionJob[] gone = jobs.Where(job => !there.Contains((job.Owner, job.Job))).ToArray();
        (list, jobs) = (live, live.Where(job => job.Owner != "session" && !foreign.Contains((job.Owner, job.Job))).ToArray());
        Tell(gone.Select(job => Event(SolveKind.JobDone, Present, order, revision, job.Owner + Text((long)job.Job)) with { Job = new SolveJobEnd(job.Owner, job.Job, job.Row, end(job)) }).ToArray());
    }

    /// <summary>Whether the host is asked about its preview now, by what the window shows of one: after each change there, until a frame
    /// has shown the whole of it, and rarely when that takes long.</summary>
    public bool AsksPreview(int? id, PreviewStatus? status, bool done)
    {
        if (over || of == null) return false;
        if ((id, status, done) != window) (window, asks) = ((id, status, done), 0);
        return asks >= 0 && (asks++ < Tries || (asks - Tries) % Rarely == 0);
    }

    /// <summary>Whether the host is asked now where the next turn goes: once after each receipt.</summary>
    public bool AsksRoute()
    {
        bool asks = !over && of != null && routes;
        routes = false;
        return asks;
    }

    /// <summary>Where the next turn goes, by the host: into the draft, to the puzzle, or null where there is no route.</summary>
    public void Route(bool? into)
    {
        if (over || of == null || into == draft) return;
        bool? was = draft;
        draft = into;
        if (was != null && into != null) Tell(new[] { Event(SolveKind.RouteSwitched, Present, order, revision, "r" + Text(last)) with { Draft = into } });
    }

    /// <summary>The host's preview as it is now. Its number is of the open solve alone.</summary>
    public void Preview(HostPreview now)
    {
        if (over || of == null) return;
        PreviewEnd? end = now.End is { } its && its.Id == preview ? its : null;
        if (stands && (end != null || now.Id != preview))
        {
            stands = false;
            if (end?.State != "committed") Tell(new[] { OfPreview(end?.State == "stale" ? SolveKind.PreviewStale : SolveKind.PreviewDropped) });
        }
        if (now is { Id: { } id, Presented: true, End: null } && id != preview)
        {
            (preview, stands) = (id, true);
            Tell(new[] { OfPreview(SolveKind.PreviewShown) });
        }
        if (now is { Id: null, Working: null } || now.Id == preview) asks = -1;
    }

    /// <summary>The host's result of the preview that stands says that it would move what a closed layer holds.</summary>
    public void Touched(ulong id)
    {
        if (over || !stands || id != preview || id == touches) return;
        touches = id;
        Tell(new[] { OfPreview(SolveKind.LayerTouched) });
    }

    /// <summary>The row of steps as it is now. A loose step that is gone and not in the row was dropped, made or changed for another: of that the
    /// puzzle's own events tell, or nothing does.</summary>
    public void Shadow(StepsRow row, ShadowState state)
    {
        if (over || of == null) return;
        if (loose is { } was && row.Loose?.Id != was)
        {
            (loose, shaded) = (null, false);
            if (row.Steps.SelectMany(step => step.Kind == RowStepKind.Bracket ? step.There.Concat(step.Act) : new[] { step }).Any(step => step.Id == was)) Tell(new[] { Event(SolveKind.ShadowKept, Present, order, revision, was) });
        }
        // A listener may have left the solve.
        if (over || row.Loose is not { } now) return;
        loose = now.Id;
        if (shaded || state != ShadowState.Stands) return;
        shaded = true;
        Tell(new[] { Event(SolveKind.ShadowShown, Present, order, revision, now.Id) });
    }

    private SolveEvent OfPreview(SolveKind kind) => Event(kind, Present, order, revision, "p" + Text((long)preview)) with { Preview = preview };

    /// <summary>The events of the opening that the window goes over to, and these end; or null where they are of that one already. The
    /// epoch names an opening, and the puzzle does not: with Jumble on or off the same solve goes on.</summary>
    public SolveEvents? After(string? session, string? epoch) => !over && named == (session ?? "", epoch ?? "") ? null : new(session ?? "", epoch ?? "", End());

    /// <summary>The events that begin with a reset, and these end; or null where <paramref name="receipts"/> have no new one of this
    /// opening. A reset goes on in the same opening, so its receipt alone says that the solve begins anew.</summary>
    public SolveEvents? AfterReset(string receipts)
    {
        if (over || named is not { } its || !receipts.Contains(ResetRow, StringComparison.Ordinal)) return null;
        CommandReceipt? newest = CommandReceipt.Tried(() => CommandReceipt.Read(receipts).LastOrDefault(one => one is { Row: ResetRow, Outcome: CommandOutcome.Committed } && (one.Session, one.Epoch) == its));
        return newest?.Sequence > Math.Max(last, reset) ? new(its.Session, its.Epoch, End(), newest.Sequence) : null;
    }

    /// <summary>The solve is left. Nothing is told from here on, and nobody who listened is held.</summary>
    public SolveSeen? End()
    {
        SolveSeen? seen = Seen();
        over = true;
        (Happened, Shown, Learned) = (null, null, null);
        waiting.Clear(); told.Clear(); missing.Clear(); moved.Clear();
        (list, jobs) = (null, Array.Empty<SessionJob>());
        return seen;
    }

    private SolveSeen? Seen() => of is { } its ? new SolveSeen(its.Session, order, uncertain) : before;

    // A durable event is named by its action, which has the same number in every opening of the solve; a passing one by its cause in
    // this opening. One action may finish several orbits and bring both blocks together, so the orbit or the block is in the name.
    private SolveEvent Event(SolveKind kind, SolveMoment? at, long? action, ulong from, string cause, int? orbit = null, string? block = null)
    {
        SolveSource source = Sources.First(one => one.Kind == kind);
        string name = source.Durable && action is { } number ? $"{of!.Value.Session}:{Text(number)}:{source.Name}" : $"{of!.Value.Session}:{of.Value.Epoch}:{cause}:{source.Name}";
        return new SolveEvent(orbit is { } its ? $"{name}:{Text(its)}" : block != null ? $"{name}:{block}" : name, kind, at, action, from) { Orbit = orbit, Block = block };
    }

    private static string Text(long number) => number.ToString(CultureInfo.InvariantCulture);
    private static TaskState EndOf(CommandOutcome outcome) => outcome switch
    {
        CommandOutcome.Committed or CommandOutcome.NoEffect => TaskState.Ok, CommandOutcome.Refused => TaskState.Failed, CommandOutcome.Cancelled => TaskState.Cancelled, _ => TaskState.Unknown,
    };
}
