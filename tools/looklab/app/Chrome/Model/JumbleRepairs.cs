using System;
using System.Buffers.Binary;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Security.Cryptography;
using System.Text.Json;
using System.Threading.Tasks;

namespace Magic600.Chrome;

public enum RepairPhase { Idle, Running, Stopping, Parsing, Ready, Stale, Cancelled, Failed }

public readonly record struct RepairProgress(long Done, long Total);

public sealed record RepairAsk(string Row, string Args, int Cap, string Digest, ulong Revision);

public sealed record RepairFetch(string Command, string Request, string Digest, long Generation, int Cap, ulong Revision, string StateDigest);

public sealed record RepairParsed(RepairListModel? List, bool Stale, string? Error);

// K2: live repair list at a cap named by the solver (17 October 2026 exception). Pure C#, no Godot dependency.
// Never asks by itself, never changes host order, never previews from an old list, never conflates cancel/fail with empty.
public sealed class JumbleRepairs
{
    public const string ListRow = "jumble.repair.list";
    public const string CancelRow = SessionRows.Stop;
    public const string BusyLane = "KN7:busy.lane_full";
    public const int DefaultChunk = 8;
    public const string NeutralCaption = "Neutral order: menu order of first turn, then neighbour cap.";
    public const string StaleWords = "Old list: state or cap changed; rows cannot be previewed.";
    public const string ListRunsNotice = "Preview refused: the repair list is running.";

    private SolveMoment? present;
    private bool jumbleOn;
    private int? namedCap;
    private long generation;
    private ulong? hostJob;

    public RepairPhase Phase { get; private set; } = RepairPhase.Idle;
    public int? Cap { get; private set; }
    public string Digest { get; private set; } = "";
    public ulong Revision { get; private set; }
    public string Opening { get; private set; } = "";
    public ulong? Job { get; private set; }
    public string? Command { get; private set; }
    public string? Request { get; private set; }
    public RepairProgress? Progress { get; private set; }
    public RepairListModel? List { get; private set; }
    public string? Error { get; private set; }
    public string? CancelReason { get; private set; }
    public bool Running => Phase is RepairPhase.Running or RepairPhase.Stopping or RepairPhase.Parsing;
    public bool IsStale => Phase == RepairPhase.Stale;
    public event Action? Changed;

    public static bool Handles(string command) => command == ListRow;

    public (int Count, string? Status) SectionHeader(bool jumble, int? named)
    {
        if (!jumble || named == null) return (0, null);
        return Phase switch
        {
            RepairPhase.Idle => (0, "ask"),
            RepairPhase.Running => (0, Progress is { Total: > 0 } p ? $"{p.Done}/{p.Total}" : "running"),
            RepairPhase.Stopping => (0, "stopping"),
            RepairPhase.Parsing => (0, "reading"),
            RepairPhase.Ready when List != null => (List.Rows.Count, List.SectionStatus),
            RepairPhase.Stale => (List?.Rows.Count ?? 0, "old"),
            RepairPhase.Cancelled => (0, "stopped"),
            RepairPhase.Failed => (0, "refused"),
            _ => (0, "ask"),
        };
    }

    public bool ShouldAskOnOpen(bool jumble, int? named) =>
        jumble && named is int cap && present != null && present.Mode == SolveCrossing.JumbleOn
        && !Running && !(Phase == RepairPhase.Ready && Cap == cap && Digest == present.Digest);

    public string? WhyAsk(string? argument, bool waiting)
    {
        if (present == null) return SessionRows.NoSession;
        if (!jumbleOn || present.Mode != SolveCrossing.JumbleOn) return "Jumble is off.";
        int? target = namedCap;
        if (argument != null)
        {
            var (parsed, err) = CapNaming.Parse(argument);
            if (err != null) return err;
            target = parsed;
        }
        if (target is not int cap) return "Name a cap first.";
        if (waiting) return "A key is still on its way.";
        if (Running && Cap == cap && Digest == present.Digest) return "The repair list is already running.";
        return null;
    }

    public RepairAsk? BeginAsk(int? cap, UserEvent? asked, bool waiting = false)
    {
        if (asked == null || cap is not int c || c < 0 || c >= CapLayout.Caps) return null;
        if (present == null || !jumbleOn || present.Mode != SolveCrossing.JumbleOn || waiting) return null;
        if (Running && Cap == c && Digest == present.Digest) return null;
        generation++;
        Phase = RepairPhase.Running;
        Cap = c;
        Digest = present.Digest;
        Opening = present.Opening;
        Revision = (ulong)Math.Max(0, present.State);
        Job = null;
        Command = null;
        Request = null;
        Progress = null;
        List = null;
        Error = null;
        CancelReason = null;
        Safe.Raise(Changed);
        string args = $"{{\"snapshot\":{present.Revision()},\"cap\":{c.ToString(CultureInfo.InvariantCulture)},\"max_chunk\":{DefaultChunk.ToString(CultureInfo.InvariantCulture)}}}";
        return new RepairAsk(ListRow, args, c, Digest, Revision);
    }

    public RepairFetch? Sent(SentCall sent, string? command = null)
    {
        if (Phase != RepairPhase.Running) return null;
        if (sent.State == SentState.NotSent)
        {
            Phase = RepairPhase.Failed;
            Error = ShortRefusal(null, sent.Why);
            (Job, Command, Request, Progress) = (null, null, null, null);
            Safe.Raise(Changed);
            return null;
        }
        if (sent.State == SentState.Running)
        {
            Job = sent.Job;
            hostJob = sent.Job;
            Command = command ?? sent.Receipt?.Command;
            Request = sent.Receipt?.Request;
            Safe.Raise(Changed);
            return null;
        }
        if (sent.Receipt is { } receipt) return FollowReceipt(receipt);
        Phase = RepairPhase.Failed;
        Error = SessionFeed.OutcomeUnknown;
        (Job, Command, Request, Progress) = (null, null, null, null);
        Safe.Raise(Changed);
        return null;
    }

    public RepairFetch? FollowReceipt(CommandReceipt receipt)
    {
        if (receipt.Opens || (present != null && receipt.Moment != null && receipt.Moment.Opening != present.Opening))
        {
            ForgetSolve();
            present = receipt.Moment;
            jumbleOn = present?.Mode == SolveCrossing.JumbleOn;
            Safe.Raise(Changed);
            return null;
        }
        if (receipt.Moment != null) present = receipt.Moment;
        if (receipt.Row == ListRow && hostJob != null && receipt.Job == hostJob && receipt.Outcome != CommandOutcome.Unknown)
            hostJob = null;
        if (receipt.Moved || (present != null && present.Mode != SolveCrossing.JumbleOn))
        {
            jumbleOn = present?.Mode == SolveCrossing.JumbleOn;
            MarkOld();
            return null;
        }
        bool ours = receipt.Row == ListRow && Running && ((Job != null && receipt.Job == Job) || (Command != null && receipt.Command == Command));
        if (!ours) return null;
        if (receipt.Outcome == CommandOutcome.Cancelled)
        {
            generation++;
            Phase = RepairPhase.Cancelled;
            CancelReason = RowWords.Plain(receipt.Message) ?? "Stopped.";
            (Job, Command, Request, Progress, List, Error) = (null, null, null, null, null, null);
            Safe.Raise(Changed);
            return null;
        }
        if (receipt.Outcome is CommandOutcome.Refused or CommandOutcome.Unknown)
        {
            generation++;
            Phase = RepairPhase.Failed;
            Error = receipt.Outcome == CommandOutcome.Unknown ? SessionFeed.OutcomeUnknown : ShortRefusal(receipt.Code, receipt.Message);
            (Job, Command, Request, Progress, List, CancelReason) = (null, null, null, null, null, null);
            Safe.Raise(Changed);
            return null;
        }
        if (receipt.Result is { Type: "repair_list" } made && present != null && present.Digest == Digest && jumbleOn && namedCap == Cap && Cap is int cap)
        {
            Phase = RepairPhase.Parsing;
            Command = receipt.Command ?? Command;
            Request = receipt.Request ?? Request;
            Job = null;
            Progress = null;
            Safe.Raise(Changed);
            return new RepairFetch(Command ?? "", Request ?? "", made.Digest, generation, cap, Revision, Digest);
        }
        MarkOld();
        return null;
    }

    public void FollowContext(bool jumble, int? named, string? digest, ulong revision)
    {
        bool changed = jumbleOn != jumble || namedCap != named;
        jumbleOn = jumble;
        namedCap = named;
        bool invalid = !jumble
            || (Cap != null && named != Cap)
            || (Digest.Length > 0 && !string.IsNullOrEmpty(digest) && digest != Digest);
        if (invalid && (List != null || Running || Phase is RepairPhase.Cancelled or RepairPhase.Failed))
            MarkOld();
        else if (changed)
            Safe.Raise(Changed);
    }

    public bool BeginCancel(UserEvent? asked, out ulong job)
    {
        job = 0;
        if (asked == null || Phase != RepairPhase.Running || Job is not ulong live) return false;
        Phase = RepairPhase.Stopping;
        job = live;
        Safe.Raise(Changed);
        return true;
    }

    public void CancelEnded(bool cancelled, string? why)
    {
        if (Phase != RepairPhase.Stopping) return;
        if (cancelled)
        {
            generation++;
            Phase = RepairPhase.Cancelled;
            CancelReason = "Stopped.";
            (Job, hostJob, Command, Request, Progress, List, Error) = (null, null, null, null, null, null, null);
        }
        else
        {
            Phase = RepairPhase.Running;
            if (!string.IsNullOrWhiteSpace(why)) Error = ShortRefusal(null, why);
        }
        Safe.Raise(Changed);
    }

    public bool TakeProgress(string jobsJson)
    {
        if (Phase != RepairPhase.Running || Job is not ulong id) return false;
        if (SolveMix.ReadProgress(jobsJson, id) is not var (done, total)) return false;
        var next = new RepairProgress((long)done, (long)total);
        if (Progress == next) return false;
        Progress = next;
        Safe.Raise(Changed);
        return true;
    }

    public static RepairParsed ParseResult(string answer, ulong revision, int expectedCap, string expectedDigest)
    {
        try
        {
            using JsonDocument doc = JsonDocument.Parse(answer);
            JsonElement root = doc.RootElement;
            if (root.ValueKind != JsonValueKind.Object)
                return new RepairParsed(null, false, "The repair list did not read.");
            if (root.TryGetProperty("stale", out JsonElement staleEl) && staleEl.ValueKind == JsonValueKind.True)
                return new RepairParsed(null, true, null);
            if (root.TryGetProperty("state_digest", out JsonElement sd) && sd.ValueKind == JsonValueKind.String
                && sd.GetString() is { Length: > 0 } envDigest && envDigest != expectedDigest)
                return new RepairParsed(null, false, "The repair list is for another state.");
            RepairListModel list = RepairListModel.Read(root, (int)revision);
            if (list.Cap != expectedCap)
                return new RepairParsed(null, false, "The repair list is for another cap.");
            if (list.InputDigest.Length > 0 && list.InputDigest != expectedDigest)
                return new RepairParsed(null, false, "The repair list is for another state.");
            return new RepairParsed(list, false, null);
        }
        catch (Exception ex) when (ex is JsonException or KeyNotFoundException or InvalidOperationException or FormatException)
        {
            return new RepairParsed(null, false, ShortRefusal(null, ex.Message));
        }
    }

    public Task<RepairParsed> ParseAsync(RepairFetch fetch, string answer) =>
        Task.Run(() => ParseResult(answer, fetch.Revision, fetch.Cap, fetch.StateDigest));

    public bool ApplyParsed(long gen, RepairParsed parsed)
    {
        if (gen != generation || Phase != RepairPhase.Parsing) return false;
        if (parsed.Stale || present == null || present.Digest != Digest || !jumbleOn || namedCap != Cap)
        {
            Phase = List != null ? RepairPhase.Stale : RepairPhase.Idle;
            Progress = null;
            Safe.Raise(Changed);
            return false;
        }
        if (parsed.Error != null || parsed.List == null)
        {
            Phase = RepairPhase.Failed;
            Error = parsed.Error ?? "The repair list did not read.";
            List = null;
            Progress = null;
            Safe.Raise(Changed);
            return true;
        }
        if (parsed.List.End == JobEnd.Error || parsed.List.Error != null)
        {
            Phase = RepairPhase.Failed;
            Error = ShortRefusal(null, parsed.List.Error ?? parsed.List.Reason);
            List = null;
            Progress = null;
            Safe.Raise(Changed);
            return true;
        }
        if (parsed.List.End == JobEnd.Cancelled)
        {
            Phase = RepairPhase.Cancelled;
            CancelReason = RowWords.Plain(parsed.List.Reason) ?? "Stopped.";
            List = null;
            Progress = null;
            Safe.Raise(Changed);
            return true;
        }
        List = parsed.List;
        Phase = RepairPhase.Ready;
        Error = null;
        CancelReason = null;
        Progress = null;
        Safe.Raise(Changed);
        return true;
    }

    public string? WhyStage() => Phase switch
    {
        RepairPhase.Stale => StaleWords,
        RepairPhase.Running or RepairPhase.Stopping or RepairPhase.Parsing => "Wait for the repair list to finish.",
        RepairPhase.Cancelled => "The repair list was stopped.",
        RepairPhase.Failed => Error ?? "The repair list failed.",
        RepairPhase.Ready when List == null => "No repair list is open.",
        RepairPhase.Ready when List.End != JobEnd.Completed => "Only a completed repair list stages a row.",
        RepairPhase.Ready when List.Error != null => List.Error,
        RepairPhase.Ready when !jumbleOn || namedCap != Cap || present?.Digest != Digest => StaleWords,
        RepairPhase.Ready => null,
        _ => "Ask for the repair list first.",
    };

    public bool CanFocus(int row, UserEvent? asked) =>
        asked != null && Phase == RepairPhase.Ready && List is { Error: null } list
        && jumbleOn && namedCap == Cap && present?.Digest == Digest
        && row >= 1 && row <= list.Rows.Count;

    public bool StageRow(RepairRow row, UserEvent? asked, Action<RepairRow, UserEvent> stage)
    {
        if (asked == null || WhyStage() != null || List == null || !List.Rows.Contains(row)) return false;
        stage(row, asked);
        return true;
    }

    public string? BusyNotice(CommandReceipt receipt) =>
        (Running || hostJob != null) && receipt.Outcome == CommandOutcome.Refused && receipt.Code == BusyLane
        && (receipt.Row == "operation.preview" || receipt.Row?.StartsWith("tool.", StringComparison.Ordinal) == true)
            ? ListRunsNotice : null;

    public void ForgetSolve()
    {
        generation++;
        Phase = RepairPhase.Idle;
        Cap = null;
        Digest = "";
        Revision = 0;
        Opening = "";
        Job = null;
        hostJob = null;
        Command = null;
        Request = null;
        Progress = null;
        List = null;
        Error = null;
        CancelReason = null;
        present = null;
        jumbleOn = false;
        namedCap = null;
        Safe.Raise(Changed);
    }

    public static ulong EvidenceTag(IReadOnlyList<RepairRow> rows, int? focused)
    {
        var data = rows.Select(r => new long[] { r.X, r.D, r.Y, r.Z, r.DeltaN });
        byte[] hash = SHA256.HashData(JsonSerializer.SerializeToUtf8Bytes(data));
        ulong tag = BinaryPrimitives.ReadUInt64BigEndian(hash) >> 4;
        return focused == null ? tag : tag | (1UL << 60);
    }

    public static (uint Kind, ulong Payload) EvidencePick(RepairRow row) =>
        (row.DeltaN is < 0 and > -1048576 ? 11u : 0u,
            ((ulong)-row.DeltaN << 44) | ((ulong)row.Number << 28) | ((ulong)row.X << 22)
            | ((ulong)row.D << 12) | ((ulong)row.Y << 6) | (uint)row.Z);

    private void MarkOld()
    {
        generation++;
        if (List != null)
        {
            List.Unfocus();
            Phase = RepairPhase.Stale;
            (Job, Command, Request, Progress) = (null, null, null, null);
        }
        else if (Phase != RepairPhase.Idle)
        {
            Phase = RepairPhase.Idle;
            (Cap, Digest, Job, Command, Request, Progress, Error, CancelReason) = (null, "", null, null, null, null, null, null);
        }
        Safe.Raise(Changed);
    }

    private static string ShortRefusal(string? code, string? message) => code switch
    {
        BusyLane => "Another job is running; stop it or wait first.",
        SolveCrossing.StaleCode => "The state changed; ask again.",
        SolveCrossing.NeedsOnCode => "Jumble is off.",
        _ => RowWords.Plain(message) is { Length: > 0 } plain ? plain : "The host refused the repair list.",
    };
}
