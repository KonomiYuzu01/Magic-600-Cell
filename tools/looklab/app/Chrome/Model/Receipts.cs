using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace Magic600.Chrome;

// K2 wiring package P1: what the window shows of a command comes from the host's receipt alone
// (renderer/bridge/host/src/results.rs, version 1), never from the pressed key. This file reads the receipts and keeps
// what follows from them: the move history, which rows can run, the console's echo, the line to say, the state of the
// picture and the session's jobs. It draws nothing and calls no host.

public enum CommandOutcome { Committed, NoEffect, Refused, Cancelled, Unknown }
public enum PictureState { Current, Pending, AwaitingRecovery }
public enum HistoryChange { None, Mechanical, Workspace, Desk }
public enum HistoryWay { Step, Undo, Redo }

// One of the session's three histories after a command: Cursor counts the steps an undo can take back, Length those and
// the ones a redo can repeat. The two before it are null at a session's opening. Undo and Redo are the hints that the next
// undo or redo command names, as JSON text, or null when there is none.
public sealed record HistoryPlace(int? CursorBefore, int? LengthBefore, int Cursor, int Length, string? Undo, string? Redo);

// One command's receipt. Moved: the mechanical state changed; a protection step or a grip map is a step of the same
// history and moves no piece. EngineRevision: the first frame at it or later shows the state after the command. Opens: it
// is a session's opening and no command; what it gives as the place before is the place the retired session ended at.
// Session and Epoch name the opening of the session that the command left: no other opening has both. Command and Request name
// the call, whose answer has the same Command (CommandOf) and whose job's receipt has both again. Result is the type and the
// digest of what a job gave, and Document what the host says of the document that the row was about, as JSON text.
public sealed record CommandReceipt(long Sequence, string Source, ulong? Ticket, string? Row, string? Args, IReadOnlyList<Letter> Letters,
    CommandOutcome Outcome, string? Code, string? Message, string Session, bool Moved, HistoryChange Changed, HistoryWay? Way, int Steps,
    HistoryPlace Moves, HistoryPlace Layout, ulong? Preview, ulong? Job, PictureState Picture, ulong EngineRevision, bool Opens)
{
    public const int Version = 1;
    public string Epoch { get; init; } = "";
    // Whether work.layout.set kept what was sent. A change of the layout is one step of its history. What the solver arranged
    // by hand is kept too and is no step (ADR-D01.14), so the host then says that no history changed.
    public bool KeptLayout(bool hand) => Outcome == CommandOutcome.Committed
        && (hand ? Changed == HistoryChange.None : Changed == HistoryChange.Workspace && Way == HistoryWay.Step);
    // The opening of the session that the command ended in. The host gives none twice, and a call names the one it is for (Expect).
    public string Opening { get; init; } = "";
    public string? Command { get; init; }
    public string? Request { get; init; }
    public (string Type, string Digest)? Result { get; init; }
    public string? Document { get; init; }
    // The tool that a take-over of the plan names (solve.plan.take), as JSON text, or null: none was taken. It changes nothing by itself, so
    // its receipt may say "no effect" and name it all the same.
    public string? Tool { get; init; }
    // Where the solve stood after the command, which a reading of it is checked against (SolveRequest.Read).
    public SolveMoment? Moment { get; init; }
    // The third history (ADR-D01.14): the changes of the row of steps, of macros, roles and records. No undo opens or closes a lock.
    public HistoryPlace Desk { get; init; } = new(null, null, 0, 0, null, null);

    // The command that the answer of a call names (m6h_invoke), or null where it names none or does not read.
    public static string? CommandOf(string answer) => Tried(() =>
    {
        using JsonDocument document = J.Parse(answer);
        return document.RootElement.ValueKind == JsonValueKind.Object ? Given(document.RootElement, "command") : null;
    });

    // What an answer of the host says, or null where it does not read: nothing of it is then taken.
    internal static T? Tried<T>(Func<T?> read) where T : class
    {
        try { return read(); }
        catch (Exception wrong) when (wrong is JsonException or KeyNotFoundException or InvalidOperationException or FormatException) { return null; }
    }

    // The receipts of one answer of m6h_receipts, oldest first. Another version is refused.
    public static IReadOnlyList<CommandReceipt> Read(string answer)
    {
        using JsonDocument document = J.Parse(answer);
        JsonElement root = document.RootElement;
        Checked(root, "receipts");
        return root.GetProperty("receipts").EnumerateArray().Select(One).ToArray();
    }

    internal static void Checked(JsonElement root, string what)
    {
        if (root.ValueKind != JsonValueKind.Object || !root.TryGetProperty("version", out JsonElement version) || version.GetInt32() != Version)
            throw J.Error(what, "only version 1 is supported");
    }

    private static CommandReceipt One(JsonElement r)
    {
        Checked(r, "receipt");
        JsonElement history = r.GetProperty("history"), after = r.GetProperty("after"), before = r.GetProperty("before"), display = r.GetProperty("display");
        string Of(JsonElement revision, string field) => revision.GetProperty(field).GetString()!;
        bool moved = before.ValueKind != JsonValueKind.Object || new[] { "session", "mode", "digest" }.Any(field => Of(before, field) != Of(after, field));
        // An engine epoch never comes back, so the same session opened again has another one.
        bool opens = Of(r, "source") == "session" && (before.ValueKind != JsonValueKind.Object || Of(before, "session") != Of(after, "session")
            || before.GetProperty("epoch").GetRawText() != after.GetProperty("epoch").GetRawText());
        return new CommandReceipt(r.GetProperty("sequence").GetInt64(), Of(r, "source"), Number(r, "ticket"), Words(r, "row"),
            r.GetProperty("args") is { ValueKind: JsonValueKind.Object } args ? args.GetRawText() : null,
            r.GetProperty("letters") is { ValueKind: JsonValueKind.Array } letters
                ? letters.EnumerateArray().Select(l => new Letter(l.GetProperty("cap").GetInt32(), l.GetProperty("item").GetInt32())).ToArray() : Array.Empty<Letter>(),
            Of(r, "outcome") switch
            {
                "committed" => CommandOutcome.Committed, "no_effect" => CommandOutcome.NoEffect, "refused" => CommandOutcome.Refused,
                "cancelled" => CommandOutcome.Cancelled, _ => CommandOutcome.Unknown,
            },
            Words(r, "code"), Words(r, "message"), Of(after, "session"), moved,
            Of(history, "changed") switch { "mechanical" => HistoryChange.Mechanical, "workspace" => HistoryChange.Workspace, "desk" => HistoryChange.Desk, _ => HistoryChange.None },
            Words(history, "how") switch { "step" => HistoryWay.Step, "undo" => HistoryWay.Undo, "redo" => HistoryWay.Redo, _ => null },
            history.GetProperty("steps").GetInt32(), Place(history.GetProperty("mechanical")), Place(history.GetProperty("workspace")),
            Number(r, "preview"), Number(r, "job"), PictureOf(Of(display, "state")), display.GetProperty("engine_revision").GetUInt64(), opens)
        {
            Epoch = after.GetProperty("epoch").GetRawText(), Opening = Given(r, "opening") ?? "", Command = Given(r, "command"), Request = Given(r, "request"),
            Result = r.TryGetProperty("result", out JsonElement made) && made.ValueKind == JsonValueKind.Object && Given(made, "type") is { } type && Given(made, "digest") is { } digest ? (type, digest) : null,
            Tool = r.TryGetProperty("result", out JsonElement taken) && taken.ValueKind == JsonValueKind.Object && taken.TryGetProperty("tool", out JsonElement tool) && tool.ValueKind == JsonValueKind.Object ? tool.GetRawText() : null,
            Document = r.TryGetProperty("document", out JsonElement about) && about.ValueKind == JsonValueKind.Object ? about.GetRawText() : null,
            Moment = Tried(() => SolveMoment.Of(Given(r, "opening")!, after)), Desk = history.TryGetProperty("desk", out JsonElement desk) ? Place(desk) : new(null, null, 0, 0, null, null),
        };
    }

    // A field that an older answer leaves out.
    private static string? Given(JsonElement of, string field) => of.TryGetProperty(field, out JsonElement value) && value.ValueKind == JsonValueKind.String ? value.GetString() : null;

    private static PictureState PictureOf(string state) =>
        state switch { "current" => PictureState.Current, "awaiting_recovery" => PictureState.AwaitingRecovery, _ => PictureState.Pending };

    private static string? Words(JsonElement of, string field) => of.GetProperty(field) is { ValueKind: JsonValueKind.String } text ? text.GetString() : null;
    private static ulong? Number(JsonElement of, string field) => of.GetProperty(field) is { ValueKind: JsonValueKind.Number } number ? number.GetUInt64() : null;

    private static HistoryPlace Place(JsonElement side)
    {
        JsonElement before = side.GetProperty("before"), after = side.GetProperty("after"); bool had = before.ValueKind == JsonValueKind.Object;
        string? Hint(string way) => side.GetProperty(way) is { ValueKind: JsonValueKind.Object } hint ? hint.GetRawText() : null;
        return new HistoryPlace(had ? before.GetProperty("cursor").GetInt32() : null, had ? before.GetProperty("length").GetInt32() : null,
            after.GetProperty("cursor").GetInt32(), after.GetProperty("length").GetInt32(), Hint("undo"), Hint("redo"));
    }
}

// The words of a refusal. An unbuilt row says so in plain words and names no development name (owner, 23 December 2026:
// docs/wiki/decisions/owner-decisions-2026-12-23-k2-candidates.md, k2-candidates-unbuilt-rows). Every row's reason passes
// through Plain, whoever wrote it: a record's name in brackets is left out, and a reason that names one otherwise is the
// plain sentence.
public static class RowWords
{
    public const string NotBuilt = "not in this build yet";
    private const string Name = @"(?:ADR-[A-Z]?\d|CR-[A-Z]?\d|DT-[A-Z]?\d|LP\d|K2\b|PHS\.\d|PV-\d)";
    private static readonly Regex Bracket = new(@"\s*\([^()]*" + Name + @"[^()]*\)", RegexOptions.CultureInvariant);
    private static readonly Regex Named = new(@"\b" + Name + @"|\bdraft row\b|\bcommand table\b", RegexOptions.CultureInvariant);

    public static string? Plain(string? reason)
    {
        if (reason == null) return null;
        string words = Bracket.Replace(reason, "").Trim();
        return words.Length == 0 || Named.IsMatch(words) ? NotBuilt : CapNaming.Said(words);
    }
}

// The automatic recoveries of a picture that failed, or of a device that is gone. Each one uses up an engine revision, so
// a picture that keeps failing gets a few, further and further apart; then the solver asks for one by the row
// (SessionRows.Reconnect). A frame that is drawn starts the count again.
public sealed class RecoveryLimit
{
    public static readonly IReadOnlyList<double> Waits = Array.AsReadOnly(new[] { 0, .5, 1, 2, 4 });
    private double next;
    public int Tried { get; private set; }
    public bool Spent => Tried >= Waits.Count;

    // Whether to try now; true counts as a try. Endless, for a window that has no recovery row, tries on at the longest wait.
    public bool Try(double now, bool endless = false)
    {
        if ((Spent && !endless) || (Tried > 0 && now < next)) return false;
        Tried++;
        next = now + Waits[Math.Min(Tried, Waits.Count - 1)];
        return true;
    }

    public void Drawn() { Tried = 0; next = 0; }
}

// The rows of the session that the shell itself sends: two of the moves, two of the desk (ADR-D01.14), the stop of a job and the
// recovery of the picture.
public static class SessionRows
{
    public const string Undo = "session.undo", Redo = "session.redo", Stop = "job.stop", Reconnect = "app.reconnect";
    public const string DeskUndo = "desk.undo", DeskRedo = "desk.redo", NoDeskUndo = "no change of steps, macros, roles or records to undo", NoDeskRedo = "no change of steps, macros, roles or records to redo";
    public const string NoSession = "no session is open", NothingToUndo = "the move history has nothing to undo", NothingToRedo = "the move history has nothing to redo", NoJob = "no job is running",
        NoRecovery = "the picture needs no recovery";
    // K2 P2: the host's own words (renderer/bridge/host/src/lifecycle.rs) for a row that was asked for in another solve.
    public const string OtherSession = "another session is open";
    public static bool Handles(string command) => command is Undo or Redo or DeskUndo or DeskRedo or Stop or Reconnect;

    // Whether the host's own key map binds this physical chord to this row of the history
    // (rust/c600-command/src/keys/keymap.rs, lines 326 and 327). No other chord of a preset reaches the row there.
    public static bool HostBinds(string command, string? chord) => (command, chord) is (Undo, "Ctrl+KeyZ") or (Redo, "Ctrl+KeyY");

    // Whether the window answers a key that has a row, or the session's own router does. A row the window can run is the
    // window's. With a session open an undo or a redo by the host's own chord is the session's, whose key queue keeps the
    // order of the keys, unless the receipts say there is none to take back; by any other chord it is the window's, which
    // sends the row. A row the window cannot run is the session's, whose receipt gives the refusal. With none open the key
    // is the window's, which says the reason. Sample mode carries out its rows and leaves every other key alone, as before. A row
    // of the documents is always the window's: the session's router has no key for one (K2 P3), nor for the rows of Alone, whose
    // refusal nobody would say. A key that a script bound to a filter is one: its row carries an argument, and the router has none that does.
    private static bool Alone(string command) => command is Found.NextRow or OwnView.AgainRow or SolveFilterRows.Preset or SolveFilterRows.Load or EdgeSigns.Row;
    public static bool ChromeTakes(string command, string? why, bool session, bool sample, string? chord)
    {
        if (sample) return why == null;
        if (session && command is Undo or Redo) return why != null || !HostBinds(command, chord);
        return why == null || !session || DocumentSet.Handles(command) || Alone(command);
    }
}

// Who answers a key, the window (true) or the session, is fixed at its press and holds until its release. A row that can
// run no more, or an overlay that opens, while the key is down moves neither its repeats nor its release to the other.
public sealed class KeyOwners
{
    private readonly Dictionary<long, bool> held = new();

    public bool Window(long key, bool pressed, bool echo, Func<bool> takes)
    {
        if (!pressed) return held.Remove(key, out bool owner) && owner;
        if (echo && held.TryGetValue(key, out bool first)) return first;
        return held[key] = takes();
    }

    // K2 P4-09: the window lost the focus; no key that was down has an owner any more.
    public void LetGo() => held.Clear();
}

/// <summary>
/// What the session's receipts say, for every control of the window: Why (which rows can run), Console (the echo), Said (the
/// line to say), Picture and Jobs. The history is the host's own (SolveHistory); only the sample window has Moves here. The host's owner gives it each answer of m6h_receipts
/// and m6h_jobs; nothing else changes it.
/// </summary>
public sealed class SessionFeed
{
    private readonly CommandRegistry registry;
    private readonly Func<string>? clock;
    // The journal's step that the first entry of Moves follows: a session that was reopened, or whose older receipts are
    // gone, has steps that no receipt describes. They are counted here and never drawn as entries.
    private int origin;
    private string? session;
    // The engine revision of the open session's first receipt: a picture of an older one is of the session before.
    private ulong opened;
    private bool unread;
    public const string Unreadable = "the session's answer does not read";

    /// <summary><paramref name="clock"/> is the sample window's, whose History dock is a list of its own from the receipts.
    /// Without it there is none.</summary>
    public SessionFeed(CommandRegistry registry, Func<string>? clock = null)
    {
        this.registry = registry; this.clock = clock;
        if (clock != null) Moves = new MoveHistory();
        Jobs = new SessionJobs(command => Label(command));
    }

    public MoveHistory? Moves { get; }
    public SessionJobs Jobs { get; }
    /// <summary>The console's lines, for a Console panel. The jobs as tasks are Jobs.Feedback, for a Tasks panel.</summary>
    public FeedbackModel Console { get; } = new();
    /// <summary>The newest receipt's number: what the next read asks the receipts after.</summary>
    public ulong Latest { get; private set; }
    /// <summary>The newest receipt of the open session, or null while none is open.</summary>
    public CommandReceipt? Last { get; private set; }
    /// <summary>The receipts so far of commands that a control, the console or a package sent, and no key or job. A call
    /// that got one is echoed from it.</summary>
    public long Invoked { get; private set; }

    /// <summary>Each receipt, in order, once the history has followed it.</summary>
    public event Action<CommandReceipt>? Received;
    /// <summary>The line a receipt gives the solver, and whether it warns. A command that ran says nothing.</summary>
    public event Action<string, bool>? Said;
    public event Action? PictureChanged;
    /// <summary>The session was retired and none is open.</summary>
    public event Action? Closed;

    private string Label(string? row) => row != null && registry.Commands.TryGetValue(row, out ChromeCommand? command) ? command.Label : row ?? "Session";

    /// <summary>Takes an answer of m6h_receipts. A receipt it has already only says where the picture is now. Of an answer that
    /// does not read nothing is taken, which is said once.</summary>
    public IReadOnlyList<CommandReceipt> Take(string answer)
    {
        var fresh = new List<CommandReceipt>(); CommandReceipt? newest = null;
        IReadOnlyList<CommandReceipt>? told = CommandReceipt.Tried(() => CommandReceipt.Read(answer));
        if (told == null && !unread) Safe.Raise(Said, Unreadable, true);
        unread = told == null;
        foreach (CommandReceipt receipt in told ?? Array.Empty<CommandReceipt>())
        {
            newest = receipt;
            if ((ulong)receipt.Sequence <= Latest) continue;
            // The host keeps a limited number of receipts: a number that is left out is one it dropped.
            bool gap = Latest > 0 && (ulong)receipt.Sequence != Latest + 1;
            Latest = (ulong)receipt.Sequence; Last = receipt; fresh.Add(receipt);
            if (receipt.Source == "invoke") Invoked++;
            wanted = receipt.EngineRevision; Settle();
            Follow(receipt, gap);
            Jobs.Ended(receipt);
            Console.Followed(receipt, Echo(receipt));
            Safe.Raise(Received, receipt);
            if (Line(receipt) is { } said) Safe.Raise(Said, said.Text, said.Warns);
        }
        if (newest is { Picture: PictureState.AwaitingRecovery } && (ulong)newest.Sequence == Latest) Lost();
        return fresh;
    }

    /// <summary>
    /// The session is retired and none is open: nothing of it stays but the console's lines and the last picture. The
    /// receipts' numbers are the handle's and go on, so the next session's opening is not taken for a gap.
    /// </summary>
    public void End()
    {
        Last = null; session = null; Begin(0); Jobs.Reset(); Console.Followed(null);
        Safe.Raise(Closed);
    }

    /// <summary>
    /// Where the newest command's picture is. It is current only once a frame that shows the command's revision was seen
    /// to be presented; what a receipt calls current is only installed. Until then it is pending, and what is on the screen
    /// is the last confirmed picture.
    /// </summary>
    public PictureState Picture { get; private set; } = PictureState.Pending;
    // The frames submitted and not seen to be presented yet, oldest first, each with the revision that its picture shows.
    private readonly Queue<(ulong Sequence, ulong Shows)> frames = new();
    public const int FramesKept = 1024;
    private ulong wanted;
    private ulong? drawn;
    private bool lost;

    /// <summary>A frame was submitted, with the engine revision of its labels and the one of the publication it draws. A held
    /// one names the last frame again, so it says nothing and ends no recovery.</summary>
    public void Submitted(ulong sequence, ulong engineRevision, ulong publicationRevision, bool held)
    {
        if (held) return;
        frames.Enqueue((sequence, Math.Min(engineRevision, publicationRevision)));
        if (frames.Count > FramesKept) frames.Dequeue();
        lost = false; Settle();
    }

    /// <summary>The core confirmed that this frame was presented. An older one not confirmed by now never will be.</summary>
    public void Presented(ulong sequence)
    {
        while (frames.TryPeek(out var frame) && frame.Sequence <= sequence)
        {
            frames.Dequeue();
            if (frame.Sequence == sequence) drawn = frame.Shows;
        }
        Settle();
    }

    /// <summary>No frame can be drawn now: the picture failed, or the device is gone. It stands until a frame is submitted,
    /// and no frame from before it confirms a picture.</summary>
    public void Lost() { frames.Clear(); drawn = null; lost = true; Settle(); }

    /// <summary>What the views' marks say of the picture, or null for nothing. Committed and pending are said of an open session,
    /// whatever frames are still confirmed without one. That a picture awaits recovery is the window's own.</summary>
    public PictureState? Marked => Last != null || Picture == PictureState.AwaitingRecovery ? Picture : null;

    /// <summary>A revision that the core showed last (0 before its first), as a fact about the open session, or null: none is open,
    /// or the revision is of the one before it. Revisions only grow, over openings too.</summary>
    public ulong? Shows(ulong revision) => Last != null && (revision == 0 || revision >= opened) ? revision : null;

    private void Settle() => Show(lost ? PictureState.AwaitingRecovery : drawn is { } shows && shows >= wanted ? PictureState.Current : PictureState.Pending);

    /// <summary>What the solver is told of a picture that awaits recovery: the row that recovers it.</summary>
    public string RecoveryWords => AwaitingWords + ": run " + Label(SessionRows.Reconnect);
    public const string AwaitingWords = "The picture awaits recovery";

    private void Show(PictureState picture) { if (picture == Picture) return; Picture = picture; Safe.Raise(PictureChanged); }

    // The move history follows the numbers of the receipt. A session's opening starts it at the place it gives, without an
    // entry, whatever the session before it left. Where the receipts do not continue what is shown (some were dropped, or
    // the opening was), it starts again before the first of them; equal numbers do not say that the steps are the same.
    private void Follow(CommandReceipt receipt, bool gap)
    {
        HistoryPlace at = receipt.Moves;
        bool other = receipt.Opens || receipt.Session != session; session = receipt.Session;
        if (other) { opened = receipt.EngineRevision; Jobs.Reset(); }
        if (Moves == null) return;
        if (receipt.Opens || at.CursorBefore is not int before || at.LengthBefore is not int length) { Begin(at.Length); return; }
        if (gap || other || length != origin + Moves.Entries.Count || Shown(before) != Moves.Cursor) Begin(length, before);
        if (receipt.Changed != HistoryChange.Mechanical) return;
        switch (receipt.Way)
        {
            case HistoryWay.Step:
                // The newest entry is the journal's step at.Cursor; what lay after the cursor is an abandoned branch.
                int made = Math.Max(1, receipt.Steps);
                if (before < origin) origin = at.Cursor - made;
                for (int i = 0; i < made; i++) Add(receipt);
                break;
            case HistoryWay.Undo when receipt.Steps == 1 && Moves.Cursor == Shown(at.Cursor) + 1: Moves.Undo(); break;
            case HistoryWay.Redo when receipt.Steps == 1 && Moves.Cursor == Shown(at.Cursor) - 1: Moves.Redo(); break;
            default: Moves.RollTo(Shown(at.Cursor)); break;
        }
    }

    private int Shown(int cursor) => Math.Clamp(cursor - origin, 0, Moves!.Entries.Count);
    private void Begin(int length, int? cursor = null)
    {
        if (Moves == null) return;
        origin = length; Moves.Clear(); if (cursor is int at) Moves.RollTo(Shown(at));
    }

    private void Add(CommandReceipt receipt)
    {
        string[] letters = receipt.Letters.Select(letter => letter.ToString()).ToArray(); string word = string.Join(" ", letters);
        string name = letters.Length == 0 ? Label(receipt.Row) : (letters.Length == 1 ? "Twist " : "Repair ") + word;
        string by = receipt.Source is "job" or "playback" || receipt.Row?.StartsWith("tool.", StringComparison.Ordinal) == true ? "script" : "hand";
        Moves!.Record(by, name, clock!(), $"{name} at revision {receipt.EngineRevision.ToString(CultureInfo.InvariantCulture)}",
            !receipt.Moved ? Array.Empty<string>() : letters.Length == 0 ? new[] { name } : letters);
    }

    // The console's line of a command that ran: the call with the arguments the solver gives, as CallLine writes and reads
    // it; a cap reads as its cell, while the receipt keeps its ID. A command that was refused, stopped or whose end is unknown is not echoed as one that ran.
    private string? Echo(CommandReceipt receipt)
    {
        if (receipt.Row is not { } row || receipt.Outcome is not (CommandOutcome.Committed or CommandOutcome.NoEffect)) return null;
        if (receipt.Letters.Count > 0) return CallLine.Echo(row, string.Join(" ", receipt.Letters.Select(letter => letter.Typed())));
        if (receipt.Args == null || !registry.Commands.TryGetValue(row, out ChromeCommand? command)) return CallLine.Echo(row, null);
        using JsonDocument args = J.Parse(receipt.Args);
        // A recording's name and what goes with it stay two arguments.
        if (RecordingCall.Of(row, args.RootElement) is { } call) return call.Line(row);
        // A prepared preview shows its turn or word as the window writes it elsewhere, never raw packed JSON.
        if (row == PreviewWords.BuildRow && args.RootElement.TryGetProperty("draft", out JsonElement draft))
            return CallLine.Echo(row, PreviewDraft(draft));
        var given = new List<string>();
        foreach (CommandArgument argument in command.Arguments)
            if (CallLine.Written(argument) && args.RootElement.TryGetProperty(argument.Name, out JsonElement value) && value.ValueKind != JsonValueKind.Null && !Packed(value))
                given.Add(argument.Kind.TrimEnd('?') == "CapId" && value.TryGetInt32(out int cap) && cap is >= 0 and < CapLayout.Caps ? CapNaming.Cell(cap)
                    : value.ValueKind == JsonValueKind.String ? value.GetString()! : value.ValueKind == JsonValueKind.Array && value.EnumerateArray().All(v => v.ValueKind == JsonValueKind.Number)
                    ? string.Join(",", value.EnumerateArray().Select(v => v.GetRawText())) : value.GetRawText());
        return CallLine.Echo(row, given.Count == 0 ? null : string.Join(CallLine.Join, given));
    }

    // The arrangement of a step of the hand, which the window packs itself (OverlaySession.Pack): nobody gives or reads it.
    private static bool Packed(JsonElement value) => value.ValueKind == JsonValueKind.Object && value.TryGetProperty("hand1", out _);

    // Formats operation.preview's draft operand as the window writes turns and words elsewhere, never raw packed JSON.
    private static string? PreviewDraft(JsonElement draft)
    {
        if (draft.ValueKind != JsonValueKind.Object) return draft.ValueKind == JsonValueKind.String ? draft.GetString() : null;
        // The line has the beginning of a long word.
        const int cap = 16;
        if ((draft.TryGetProperty("letters", out JsonElement list) || draft.TryGetProperty("repair", out list) || draft.TryGetProperty("menu", out list)) && list.ValueKind == JsonValueKind.Array)
        {
            string[] shown = list.EnumerateArray().Take(cap).Select(PreviewLetter).OfType<string>().ToArray(); int more = list.GetArrayLength() - cap;
            return shown.Length == 0 ? null : string.Join(" ", shown) + (more > 0 ? string.Create(CultureInfo.InvariantCulture, $" \u2026 and {more:N0} more") : "");
        }
        if (draft.TryGetProperty("recipe", out JsonElement recipe) && recipe.ValueKind == JsonValueKind.Array)
        {
            var moves = new List<int>();
            bool allWords = true;
            foreach (JsonElement step in recipe.EnumerateArray())
            {
                if (step.ValueKind == JsonValueKind.Object && step.TryGetProperty("kind", out JsonElement kind) && kind.GetString() == "word"
                    && step.TryGetProperty("moves", out JsonElement stepMoves) && stepMoves.ValueKind == JsonValueKind.Array)
                {
                    foreach (JsonElement m in stepMoves.EnumerateArray())
                        if (m.TryGetInt32(out int letter)) moves.Add(letter);
                }
                else allWords = false;
            }
            if (allWords)
            {
                string body = string.Join(", ", moves.Take(cap).Select(m => m.ToString("+0;-0", CultureInfo.InvariantCulture)));
                return moves.Count <= cap ? $"word[{body}]" : $"word[{body}, \u2026] ({SolveHistory.Counted(moves.Count, "turn")})";
            }
            return SolveHistory.Counted(recipe.GetArrayLength(), "step");
        }
        if (draft.TryGetProperty("record", out JsonElement record) && record.ValueKind == JsonValueKind.String)
            return record.GetString() switch
            {
                "solving/draft" => "steps",
                "solving/draft/prepare" => "There",
                "solving/draft/core" => "Act",
                "solving/draft/cleanup" => "Back",
                "jumble/scramble" => "scramble",
                var other => other,
            };
        if (draft.TryGetProperty("macro", out JsonElement macro) && macro.ValueKind == JsonValueKind.Object
            && macro.TryGetProperty("record", out JsonElement macroRecord) && macroRecord.ValueKind == JsonValueKind.String)
        {
            string name = macroRecord.GetString()!;
            return "macro " + (name.StartsWith("macro/", StringComparison.Ordinal) ? name["macro/".Length..] : name);
        }
        if (draft.TryGetProperty("part", out JsonElement part) && part.ValueKind == JsonValueKind.Object
            && part.TryGetProperty("first", out JsonElement first) && first.TryGetInt64(out long turns))
            return "first " + SolveHistory.Counted(turns, "turn");
        return null;
    }

    // A turn as it is typed (C58:17): an entry of letters or repair, or a pair of a word of the menu.
    private static string? PreviewLetter(JsonElement entry)
    {
        if (entry.ValueKind == JsonValueKind.Array)
            return entry.GetArrayLength() == 2 && entry[0].TryGetInt32(out int at) && at is >= 0 and < CapLayout.Caps && entry[1].TryGetInt32(out int of) ? new Letter(at, of).Typed() : null;
        if (entry.ValueKind != JsonValueKind.Object || !entry.TryGetProperty("cap", out JsonElement capEl)
            || !capEl.TryGetInt32(out int cap) || cap < 0 || cap >= CapLayout.Caps) return null;
        if (entry.TryGetProperty("letter", out JsonElement bind))
        {
            if (bind.ValueKind == JsonValueKind.Number && bind.TryGetInt32(out int direct)) return new Letter(cap, direct).Typed();
            if (bind.ValueKind == JsonValueKind.Object)
            {
                if (bind.TryGetProperty("request", out JsonElement req) && req.ValueKind == JsonValueKind.String)
                {
                    string text = req.GetString()!.TrimEnd('\r', '\n');
                    int bar = text.LastIndexOf('|');
                    if (bar >= 0 && int.TryParse(text[(bar + 1)..], NumberStyles.None, CultureInfo.InvariantCulture, out int parsed))
                        return new Letter(cap, parsed).Typed();
                }
                if (bind.TryGetProperty("item", out JsonElement itemEl) && itemEl.TryGetInt32(out int item))
                    return new Letter(cap, item).Typed();
            }
        }
        if (entry.TryGetProperty("item", out JsonElement flatItem) && flatItem.TryGetInt32(out int flat))
            return new Letter(cap, flat).Typed();
        return CapNaming.Cell(cap);
    }

    public const string OutcomeUnknown = "its outcome is unknown";

    private (string Text, bool Warns)? Line(CommandReceipt receipt)
    {
        if (receipt.Row == null) return null;
        // The host names the service a row waits for; to the solver the row is not in this build, and what to do instead (Instead).
        string? why = receipt.Code?.EndsWith("row_not_built", StringComparison.Ordinal) == true ? RowWords.NotBuilt : RowWords.Plain(receipt.Message);
        why = Instead.Told(receipt.Row, why);
        return receipt.Outcome switch
        {
            CommandOutcome.Unknown => ($"{Label(receipt.Row)}: {OutcomeUnknown}", true),
            CommandOutcome.Refused => ($"{Label(receipt.Row)}: {why ?? "refused"}", true),
            CommandOutcome.Cancelled or CommandOutcome.NoEffect when why != null => ($"{Label(receipt.Row)}: {why}", false),
            _ => null,
        };
    }

    /// <summary>
    /// Why a row of the session cannot run now, or null. While a command is on its way (<paramref name="waiting"/>) the last
    /// receipt is older than the state the row would meet, so an undo or a redo is the session's to judge.
    /// </summary>
    public string? Why(string command, string? argument, bool waiting = false)
    {
        switch (command)
        {
            // The picture is the window's and a job may be another owner's: neither needs an open session.
            case SessionRows.Reconnect: return Picture == PictureState.AwaitingRecovery ? null : SessionRows.NoRecovery;
            case SessionRows.Stop: return Jobs.Named(argument) == null ? SessionRows.NoJob : null;
            case SessionRows.Undo or SessionRows.Redo:
                if (Last == null) return SessionRows.NoSession;
                if (argument != null) return "nothing to do for " + argument;
                return waiting ? null : command == SessionRows.Undo ? Last.Moves.Undo == null ? SessionRows.NothingToUndo : null
                    : Last.Moves.Redo == null ? SessionRows.NothingToRedo : null;
            case SessionRows.DeskUndo or SessionRows.DeskRedo:
                if (Last == null) return SessionRows.NoSession;
                if (argument != null) return "nothing to do for " + argument;
                return waiting ? null : command == SessionRows.DeskUndo ? Last.Desk.Undo == null ? SessionRows.NoDeskUndo : null
                    : Last.Desk.Redo == null ? SessionRows.NoDeskRedo : null;
            default: return RowWords.NotBuilt;
        }
    }

    /// <summary>The arguments of the next undo or redo, from the newest receipt; null where there is none to send. They carry
    /// no confirmation: an undo that lets a protected orbit go is refused by the host, whose reason the solver sees.</summary>
    public string? Args(string command)
    {
        string? hint = command switch
        {
            SessionRows.Undo => Last?.Moves.Undo, SessionRows.Redo => Last?.Moves.Redo, SessionRows.DeskUndo => Last?.Desk.Undo, SessionRows.DeskRedo => Last?.Desk.Redo, _ => null,
        };
        return hint == null ? null : "{\"hint\":" + hint + "}";
    }

    /// <summary>Says why one of the session's rows did not do what it was asked.</summary>
    internal void Refused(string row, string? why) => Safe.Raise(Said, $"{Label(row)}: {RowWords.Plain(why) ?? "refused"}", true);
}

// A live job and a finished job's result, as m6h_jobs lists them. Owner is "session", "view" or "research".
public sealed record SessionJob(string Owner, ulong Job, string Command, string Request, string? Row, bool Running);
public sealed record SessionResult(string Owner, ulong Job, string Command, string Request, string? Row, string Type, string Digest, bool Stale, bool Dropped);

/// <summary>
/// The jobs of every owner, for any dock: the live ones, the finished ones' results and the stop. The same jobs are tasks
/// of Feedback, so the existing panels, the busy sign on a tab and its Cancel work on them unchanged. A cancel there asks
/// the host (Stopping), and the task is stopping until the host answers: only the host ends a job (SessionGate).
/// </summary>
public sealed class SessionJobs
{
    // The origin of the session's jobs among the feedback model's tasks (PanelJobs maps an origin to a panel).
    public const string Origin = "tasks";
    public FeedbackModel Feedback { get; } = new();
    public IReadOnlyList<SessionJob> Live { get; private set; } = Array.Empty<SessionJob>();
    public IReadOnlyList<SessionResult> Results { get; private set; } = Array.Empty<SessionResult>();
    public event Action? Changed;
    /// <summary>The solver stops this job: the host's m6h_job_cancel, sent once.</summary>
    public event Action<SessionJob>? Stopping;
    /// <summary>How a view job that is over ended, by the host's record of it (<see cref="OfView"/>); null when it has none.</summary>
    public Func<ulong, TaskState?>? ViewEnd { get; set; }
    /// <summary>The same of a research job, by its session's status: an opening and a file leave no result in the list.</summary>
    public Func<ulong, TaskState?>? ResearchEnd { get; set; }
    private readonly Func<string, string> label;
    private readonly Dictionary<(string Owner, ulong Job), int> tasks = new();
    // What the host said of a job's end before the list left the job out: a session job's receipt, and a stop it confirmed.
    private readonly Dictionary<ulong, CommandOutcome> ends = new();
    private readonly HashSet<(string Owner, ulong Job)> stopped = new();
    // The results of the open session's own jobs, by their receipts. The host lists those of every session that it had, and
    // a result that another one gave of the same state reads as current there (K2 P2).
    private readonly HashSet<(ulong Job, string Command, string Request, string Digest)> given = new();

    public SessionJobs(Func<string, string> label)
    {
        this.label = label;
        Feedback.Asks = task =>
        {
            foreach (SessionJob job in Live.Where(j => tasks.TryGetValue((j.Owner, j.Job), out int id) && id == task.Id).ToArray()) Safe.Raise(Stopping, job);
        };
    }

    /// <summary>The live job an argument names ("7", or "view:7" for another owner's), or the one that started last.</summary>
    public SessionJob? Named(string? argument)
    {
        if (argument == null) return Live.LastOrDefault();
        int cut = argument.IndexOf(':'); string owner = cut < 0 ? "session" : argument[..cut];
        return ulong.TryParse(argument.AsSpan(cut + 1), NumberStyles.None, CultureInfo.InvariantCulture, out ulong id) ? Live.FirstOrDefault(j => j.Owner == owner && j.Job == id) : null;
    }

    /// <summary>Asks for a job's stop, as the Cancel of its task does. A job whose stop is asked is not asked again.</summary>
    public void Stop(SessionJob job) { if (tasks.TryGetValue((job.Owner, job.Job), out int id)) Feedback.Cancel(id); }

    // The host confirmed that the stop ended the job; the next list leaves the job out.
    internal void Confirmed(SessionJob job) => stopped.Add((job.Owner, job.Job));

    // The host did not take the stop. Whether the job goes on: its task runs again.
    internal bool GoesOn(SessionJob job) => Live.Any(j => (j.Owner, j.Job) == (job.Owner, job.Job)) && tasks.TryGetValue((job.Owner, job.Job), out int id) && Feedback.Resume(id);

    // A session job's receipt says how it ended; the next list no longer has the job.
    internal void Ended(CommandReceipt receipt)
    {
        if (receipt.Job is not { } job) return;
        ends[job] = receipt.Outcome;
        if (receipt.Result is { } made) given.Add((job, receipt.Command ?? "", receipt.Request ?? "", made.Digest));
    }

    /// <summary>How a view job ended by its record: the status of m6h_view_result (0 pending, 1 published, 2 refused) and, for a
    /// refused one, its refusal as {"code", "reason"}. A run that was replaced, superseded or stopped has a cancelled code.</summary>
    public static TaskState? OfView(uint status, string? refusal)
    {
        if (status != 2) return status == 1 ? TaskState.Ok : null;
        using JsonDocument document = J.Parse(refusal ?? "{}");
        string code = document.RootElement.TryGetProperty("code", out JsonElement named) ? named.GetString() ?? "" : "";
        return code.Contains(":cancelled.", StringComparison.Ordinal) ? TaskState.Cancelled : code.EndsWith(":unknown_outcome", StringComparison.Ordinal) ? TaskState.Unknown : TaskState.Failed;
    }

    // How a job that the list no longer has ended, by its terminal record. Nothing is guessed: unknown when nothing says.
    private TaskState EndOf((string Owner, ulong Job) key)
    {
        if (key.Owner == "session")
            return !ends.TryGetValue(key.Job, out CommandOutcome told) ? TaskState.Unknown : told switch
            {
                CommandOutcome.Committed or CommandOutcome.NoEffect => TaskState.Ok, CommandOutcome.Refused => TaskState.Failed,
                CommandOutcome.Cancelled => TaskState.Cancelled, _ => TaskState.Unknown,
            };
        if (Results.Any(r => (r.Owner, r.Job) == key)) return TaskState.Ok;
        return (key.Owner == "view" ? ViewEnd?.Invoke(key.Job) : key.Owner == "research" ? ResearchEnd?.Invoke(key.Job) : null) ?? (stopped.Contains(key) ? TaskState.Cancelled : TaskState.Unknown);
    }

    // The session is over: its jobs with it. Another session gives their numbers again, so nothing said of them stays. The
    // view's and the research's jobs have numbers of their own, and the next list says of them.
    internal void Reset()
    {
        foreach (var (key, id) in tasks.Where(t => t.Key.Owner == "session").ToArray()) { tasks.Remove(key); Feedback.End(id, EndOf(key)); }
        ends.Clear(); given.Clear();
        if (Live.All(j => j.Owner != "session") && Results.All(r => r.Owner != "session")) return;
        Live = Live.Where(j => j.Owner != "session").ToArray(); Results = Results.Where(r => r.Owner != "session").ToArray();
        Safe.Raise(Changed);
    }

    // The jobs and the results that an answer of m6h_jobs lists.
    private static Tuple<SessionJob[], SessionResult[]> Read(string answer)
    {
        using JsonDocument document = J.Parse(answer);
        JsonElement root = document.RootElement; CommandReceipt.Checked(root, "jobs");
        string? Row(JsonElement of) => of.GetProperty("row") is { ValueKind: JsonValueKind.String } row ? row.GetString() : null;
        string Text(JsonElement of, string field) => of.GetProperty(field).GetString()!;
        SessionJob[] live = root.GetProperty("jobs").EnumerateArray().Select(j => new SessionJob(Text(j, "owner"), j.GetProperty("job").GetUInt64(), Text(j, "command"),
            Text(j, "request"), Row(j), Text(j, "state") == "running")).ToArray();
        SessionResult[] results = root.GetProperty("results").EnumerateArray().Select(r => new SessionResult(Text(r, "owner"), r.GetProperty("job").GetUInt64(), Text(r, "command"),
            Text(r, "request"), Row(r), Text(r, "type"), Text(r, "digest"), r.GetProperty("stale").GetBoolean(), r.GetProperty("dropped").GetBoolean())).ToArray();
        return Tuple.Create(live, results);
    }

    /// <summary>Takes an answer of m6h_jobs. The receipts up to it must have been taken. One that does not read changes
    /// nothing, and the next is asked for.</summary>
    public void Take(string answer)
    {
        if (CommandReceipt.Tried(() => Read(answer)) is not var (live, told)) return;
        SessionResult[] results = told.Where(r => r.Owner != "session" || given.Contains((r.Job, r.Command, r.Request, r.Digest))).ToArray();
        bool same = live.SequenceEqual(Live) && results.SequenceEqual(Results);
        Live = live; Results = results;
        foreach (var (key, id) in tasks.Where(t => live.All(j => (j.Owner, j.Job) != t.Key)).ToArray()) { tasks.Remove(key); Feedback.End(id, EndOf(key)); }
        foreach (SessionJob job in live.Where(j => !tasks.ContainsKey((j.Owner, j.Job)))) tasks[(job.Owner, job.Job)] = Feedback.Start(job.Row is { } row ? label(row) : $"{job.Owner} job {job.Job}", Origin, true).Id;
        // What was said of a job that is not in the list any more is told now.
        foreach (ulong job in ends.Keys.Where(job => !tasks.ContainsKey(("session", job))).ToArray()) ends.Remove(job);
        stopped.IntersectWith(tasks.Keys);
        if (!same) Safe.Raise(Changed);
    }
}
