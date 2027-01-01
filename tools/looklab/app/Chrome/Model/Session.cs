using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;

namespace Magic600.Chrome;

// What the chrome shows of a session: the one pending preview and the two histories. The product fills these
// from the session store; the chrome only draws them and asks for commands. Nothing here computes a move.

public enum PreviewStatus { Ready, Impossible, Stale, Refused }

public sealed record OrbitEffect(string Orbit, int Moved, int Total)
{
    public int? Net { get; init; }
}

// One built preview (ADR-D01.8): its staged .6cs statement, where it came from, the witness sequence, the
// effect on every orbit and on protection.
// What the stage of the preview view compares (ADR-D01.10): the committed state, the state after the whole
// sequence, or the two side by side.
public enum PreviewSide { Both, Before, After }

// The range a preview touches: how many orbits and how many pieces of them move over the whole sequence.
public sealed record AffectedRange(int Orbits, int OrbitsTotal, int Moved, int Total);

// An empty list of effects means the effects were not evaluated: only evaluated effects may say an orbit is
// untouched, and a preview that can commit always has them (ADR-D01.8).
public sealed record Preview(int Id, string Statement, string Source, IReadOnlyList<string> Moves, PreviewStatus Status,
    string? Reason, IReadOnlyList<OrbitEffect> Effects, string Protection)
{
    // The head of the move history the preview was built at (ADR-D01.9).
    public int Head { get; init; }
    // What changed since its word was made, or empty: its script's text, or the inputs that the controls show.
    public string Since { get; init; } = "";
    // The preview's release number, from the session's one release sequence that checks and tool jobs also use
    // (R6 J-4, N-1; D03-P-18). A check result is current only for the latest release at the current head.
    public long Release { get; init; }
    // The origins of the word's inputs (R6 J-8; D03-P-16): admission checked them with the word's own origin.
    public IReadOnlyList<Origin> Provenance { get; init; } = Array.Empty<Origin>();
    // The author class of the program or macro that presents the word (ADR-D01.4 item 4, rev4; D03-P-06), or none for
    // a word that no program presents (a typed twist, a draft). The overlay's frame follows it.
    public AuthorClass? Author { get; init; }
    // The origin of what presents the word, as its caller named it (C1, minor 1). Admission may read the word as a
    // research run's output when its chain holds one; the presenter stays as it was, and the frame never reads origin.
    public Origin Presenter { get; init; }
    public string? Frame => Author is { } author ? ScriptMarks.Frame(author) : null;
    // The preview's own check of a prefix, when its source has one: a draft's keeps the draft's protection policy.
    public Func<IReadOnlyList<string>, PreviewCheck>? PrefixCheck { get; init; }
    public bool WholeOnly { get; init; }
    public IReadOnlyList<int> MovedPerStep { get; init; } = Array.Empty<int>();
    public int? MovedTotal { get; init; }
    public bool Evaluated => Effects.Count > 0;
}

// Where a preview's word came from, as the host part that owns its source names it (B3; D03-P-14, D03-P-06): the
// origins of its inputs and the author class of what presents it.
public sealed record PreviewOrigin(IReadOnlyList<Origin> Provenance, AuthorClass? Author);

// What the host's check says of a sequence: its status, the reason when it cannot commit, its effects and
// protection.
public sealed record PreviewCheck(PreviewStatus Status, string? Reason, IReadOnlyList<OrbitEffect> Effects, string Protection);

// A session holds one pending preview (ADR-D01.8 to ADR-D01.12). A new one replaces the shown one under a new
// id; after a replacement the commit is ignored for a short settle interval, so a key-down never commits a
// preview that has not been seen.
public sealed class PreviewModel
{
    public const double Settle = .4;
    // The refusal while the settle interval runs; the commit bar shows it as the status settling (rev4's ADR-D01.11).
    public const string JustChanged = "the preview has just changed";
    public Preview? Pending { get; private set; }
    public int Scrub { get; private set; }
    public bool Replaced { get; private set; }
    public PreviewSide Side { get; private set; }
    public event Action? Changed;
    private int next = 1;
    // K2 P4-05: why the host would not commit the preview that is shown now, or null when it would. With it the host's word
    // stands for the settle interval, and the window's own clock says nothing. Without a host (the sample) the clock does.
    public Func<string?>? Truth { get; set; }
    // The long word that the host still works out. The preview beside it is an older one, and neither can be committed.
    public WordAtWork? Working { get; private set; }
    public void Work(WordAtWork? word) { if (word == Working) return; Working = word; Safe.Raise(Changed); }
    // The pending preview is committed: its picture stays until the new state is drawn, and it is committed no second time.
    public bool Done { get; private set; }
    public void MarkDone() { if (Pending == null || Done) return; Done = true; Safe.Raise(Changed); }
    // Why the last press about the preview did nothing, for the controls of the preview; it goes when the preview changes.
    public string? Refused { get; private set; }
    public event Action? Refusing;
    public void Refuse(string? words) { if (words == Refused) return; Refused = words; Safe.Raise(Refusing); }
    // The head the session is at now. A preview built at another head is stale and never commits (ADR-D01.9).
    public Func<int>? Head { get; set; }
    // The host's check of a prefix as its own preview (ADR-D01.12), for a preview without a prefix check of its
    // own. Without either, a prefix is refused.
    public Func<string, IReadOnlyList<string>, PreviewCheck>? Recheck { get; set; }
    public const string HeadMoved = "the committed state changed after this preview was built; stage it again";
    public const string NoPrefixCheck = "the prefix has no check of its own here, so it cannot be committed";
    private int Now => Head?.Invoke() ?? 0;

    // R6 J-4, N-1 (D03-P-18): the session's one release sequence. Every preview release and every prefix recheck takes
    // its number here, as tool jobs and twist checks do; the host shares one record between them.
    public ReleaseRecord Releases { get; set; } = new();
    // The release of the pending preview, or none.
    public long? Latest => Pending?.Release;

    // ADR-D02.40 (build step B13): whether a word of this origin is admitted at preview; a research run's output is
    // refused in a solving session, with its sentence.
    public static string? Admit(Origin origin, bool solvingSession) => PreviewAdmission.Admit(origin, solvingSession);

    // B3 (D03-P-14, D03-P-06): the host part that owns a preview's source names its chain and author class, asked at
    // each Show that names neither, by the source and the statement. Without it, or for a source it does not know, the
    // preview has no chain beyond its own origin and no author class.
    public Func<string, string, PreviewOrigin?>? SourceOf { get; set; }

    // Whether the session is a solving session, read from the session at each Show (C2-6). Without one the preview
    // takes the stricter reading: a solving session.
    public Func<bool>? SolvingSession { get; set; }

    public void SetSide(PreviewSide side) { if (side == Side) return; Side = side; Safe.Raise(Changed); }
    // ADR-D03.17 (C15): the held flip. While it is held, a stage that shows one end of the comparison shows the other
    // in its place; Side is not changed, and letting go shows it again. A stage that shows both ends has nothing to
    // flip. It raises Flipping and not Changed, so a panel that rebuilds on Changed keeps the control that is held.
    public bool Flipped { get; private set; }
    public event Action? Flipping;
    public const string FlipsNothing = "both states are shown side by side";
    public void Flip(bool held) { if (held == Flipped) return; Flipped = held; Safe.Raise(Flipping); }
    public static PreviewSide Other(PreviewSide side) => side == PreviewSide.Before ? PreviewSide.After : side == PreviewSide.After ? PreviewSide.Before : PreviewSide.Both;
    // What the stage shows now: the side, or the other end while the flip is held.
    public PreviewSide Shown => Flipped ? Other(Side) : Side;
    public void CycleSide() => SetSide((PreviewSide)(((int)Side + 1) % 3));
    public AffectedRange? Range() => Pending is not { Evaluated: true } p ? null
        : new AffectedRange(p.Effects.Count(e => e.Moved > 0), p.Effects.Count, p.Effects.Sum(e => e.Moved), p.Effects.Sum(e => e.Total));
    // How many of a row's cells stand for the moved share of an orbit: none only when nothing moves, all only
    // when everything does.
    public static int Lit(OrbitEffect effect, int cells) => effect.Moved <= 0 || effect.Total <= 0 ? 0 : effect.Moved >= effect.Total ? cells
        : Math.Clamp((int)Math.Round((double)cells * effect.Moved / effect.Total), 1, cells - 1);
    private double shownAt = double.NegativeInfinity;

    public Preview Show(Origin origin, string statement, string source, IReadOnlyList<string> moves, PreviewStatus status, string? reason,
        IReadOnlyList<OrbitEffect> effects, string protection, double now, Func<IReadOnlyList<string>, PreviewCheck>? prefixCheck = null,
        bool wholeOnly = false, IReadOnlyList<int>? movedPerStep = null, int? movedTotal = null, IReadOnlyList<Origin>? provenance = null,
        AuthorClass? author = null)
    {
        if (provenance == null && author == null && SourceOf?.Invoke(source, statement) is { } named)
        {
            provenance = named.Provenance; author = named.Author;
        }
        // ADR-D02.40 (C2-6): the word's origin is admitted first; a refused word shows as a refused preview with its
        // sentence, and nothing of it can commit. R6 J-8 (D03-P-16): the whole provenance chain is checked, so a word
        // with any research input is admitted as a research run's output, whoever presents it.
        Origin[] chain = provenance?.ToArray() ?? Array.Empty<Origin>();
        Origin presenter = origin;
        if (chain.Contains(Origin.Research)) origin = Origin.Research;
        if (Admit(origin, SolvingSession?.Invoke() ?? true) is string refused)
        {
            status = PreviewStatus.Refused; reason = refused; effects = Array.Empty<OrbitEffect>(); prefixCheck = null;
        }
        if (status != PreviewStatus.Ready && string.IsNullOrWhiteSpace(reason)) throw J.Error("preview", "a preview that cannot commit states its reason");
        if (status == PreviewStatus.Ready && (effects.Count == 0 || moves.Count == 0)) throw J.Error("preview", "a preview that can commit has moves and evaluated effects");
        Replaced = Pending != null; if (Replaced || wholeOnly) shownAt = now;
        Pending = new Preview(next++, statement, source, moves.ToArray(), status, status == PreviewStatus.Ready ? null : reason, effects.ToArray(), protection)
        {
            Head = Now, Release = Releases.Next(), Provenance = chain, Author = author, Presenter = presenter, PrefixCheck = prefixCheck, WholeOnly = wholeOnly,
            MovedPerStep = movedPerStep ?? Array.Empty<int>(), MovedTotal = movedTotal,
        };
        Scrub = Pending.Moves.Count; Done = false; Refuse(null);
        Safe.Raise(Changed);
        return Pending;
    }

    // A check result for a release (R6 J-4, N-1; D03-P-18). It fills the pending preview only when it answers the latest
    // release at the current head; a result for an earlier release, for another revision, for a refused or stale
    // preview, or with no preview, changes nothing, whatever order the results arrive in. Returns whether it was taken.
    // A taken result changes the shown preview, so the settle interval runs again.
    // For K2 (C1, minors 3 and 4): nothing calls Finish on sample data, where a preview's check is made at Show; K2 wires
    // it to the host's asynchronous check results. A result that is not current is discarded before it is read, so a
    // late malformed result is dropped silently, while a current malformed one (a ready result without effects, or a
    // refusal without its reason) throws as Show does: a malformed current result is a bug in the host.
    public bool Finish(long release, PreviewCheck check, double now)
    {
        if (Pending is not { } p || p.Release != release || (Head != null && p.Head != Now)) return false;
        if (p.Status is PreviewStatus.Refused or PreviewStatus.Stale) return false;
        if (check.Status != PreviewStatus.Ready && string.IsNullOrWhiteSpace(check.Reason)) throw J.Error("preview", "a preview that cannot commit states its reason");
        if (check.Status == PreviewStatus.Ready && (check.Effects.Count == 0 || p.Moves.Count == 0)) throw J.Error("preview", "a preview that can commit has moves and evaluated effects");
        Pending = p with { Status = check.Status, Reason = check.Status == PreviewStatus.Ready ? null : check.Reason, Effects = check.Effects.ToArray(), Protection = check.Protection };
        shownAt = now;
        Safe.Raise(Changed);
        return true;
    }

    public void SetScrub(int moves)
    {
        if (Pending == null || Done) return;
        int to = Math.Clamp(moves, 0, Pending.Moves.Count);
        if (to != Scrub) { Scrub = to; Safe.Raise(Changed); }
    }

    // What is said of the pending preview beside its source. The preview itself stays the same.
    public void Said(string since)
    {
        if (Pending == null || Pending.Since == since) return;
        Pending = Pending with { Since = since }; Safe.Raise(Changed);
    }

    public void MarkStale(string reason)
    {
        if (Pending == null) return;
        Done = false;
        Pending = Pending with { Status = PreviewStatus.Stale, Reason = reason }; Safe.Raise(Changed);
    }

    // Called when the move history changes: a ready preview built at another head becomes stale, whatever moved
    // the head (a commit, a Direct twist, an undo or a switch of lines).
    public void Follow()
    {
        if (!Done && Pending is { Status: PreviewStatus.Ready } p && Head != null && p.Head != Now) MarkStale(HeadMoved);
    }

    // The settle interval after the shown preview changed (ADR-D01.9) runs: a commit asked now is ignored.
    public bool Settling(double now) => Pending != null && (Truth != null ? Truth() == JustChanged : now - shownAt < Settle);

    // D02-01: a whole-only preview commits its whole word in one transaction, or nothing. The host answers why it cannot
    // now (its command layer has no such commit, or a protection conflict), or null when it can. Without an answer the
    // commit is refused; the preview stays readable either way.
    public Func<string?>? WholeCommit { get; set; }
    public const string NoWholeCommit = "a whole repair commits only as one transaction, and this session has no such commit";

    // Why the pending preview cannot be committed now, or null when it can.
    public string? CommitRefusal(double now)
    {
        if (Working is { } word) return HostPreview.AtWork(word.Letters);
        if (Pending == null) return "there is no preview";
        if (Done) return HostPreview.Committed;
        if (Pending.Status != PreviewStatus.Ready) return Pending.Reason;
        if (Head != null && Pending.Head != Now) return HeadMoved;
        if (Scrub == 0 && !Pending.WholeOnly) return "the scrub is at the start; nothing would be committed";
        if (Truth != null) { if (Truth() is { } host) return host; }
        else if (Settling(now)) return JustChanged;
        if (Pending.WholeOnly && (WholeCommit == null ? NoWholeCommit : WholeCommit()) is string whole) return whole;
        return null;
    }

    public bool Discard()
    {
        if (Pending == null) return false;
        Pending = null; Scrub = 0; Replaced = Done = false; Refuse(null); Safe.Raise(Changed);
        return true;
    }

    // A scrub short of the end commits the prefix: in the same action it is prepared and rechecked as its own
    // preview (ADR-D01.12), and only a passing recheck commits.
    public bool AtPrefix => Pending is { WholeOnly: false } && Scrub < Pending.Moves.Count;

    // Takes the preview for commit, or null. At a prefix the recheck decides: a prefix that fails it stays as the
    // pending preview, under its own id and with its own result, and nothing is taken.
    public Preview? Take(double now)
    {
        if (CommitRefusal(now) != null) return null;
        Preview taken = Pending!;
        if (AtPrefix)
        {
            IReadOnlyList<string> moves = taken.Moves.Take(Scrub).ToArray(); string statement = $"{taken.Statement} |> prefix({Scrub})";
            PreviewCheck check = taken.PrefixCheck?.Invoke(moves) ?? Recheck?.Invoke(statement, moves) ?? new PreviewCheck(PreviewStatus.Refused, NoPrefixCheck, Array.Empty<OrbitEffect>(), "Nothing was checked.");
            if (check.Status == PreviewStatus.Ready && check.Effects.Count == 0) check = check with { Status = PreviewStatus.Refused, Reason = "the recheck of the prefix gave no effects" };
            taken = new Preview(next++, statement, taken.Source, moves, check.Status, check.Status == PreviewStatus.Ready ? null : check.Reason ?? "the prefix failed its recheck",
                check.Effects.ToArray(), check.Protection) { Head = Now, Release = Releases.Next(), Provenance = taken.Provenance, Author = taken.Author, Presenter = taken.Presenter };
            if (taken.Status != PreviewStatus.Ready) { Pending = taken; Scrub = moves.Count; Replaced = true; shownAt = now; Safe.Raise(Changed); return null; }
        }
        Pending = null; Scrub = 0; Replaced = false; Safe.Raise(Changed);
        return taken;
    }
}

public sealed record HistoryEntry(string Id, string Origin, string Name, string Time, string Statement, IReadOnlyList<string> Moves);
public sealed record HistoryBranch(string From, IReadOnlyList<HistoryEntry> Entries);

// ADR-D03 B16 (D03-P-27; ADR-D01.15 to ADR-D01.17): entries of the move history as a word a row names, and as script
// text. The reference is "history:<entry id>", or several ids with commas between them: the dock's tools and a typed
// line spell it the same way. The entries are read in their order in the history, whatever order they are named in.
// Reading an entry changes nothing: a copy is text, a saved macro is a Library record, and a replay is a preview the
// solver commits.
public static class HistoryWord
{
    public const string CopyRow = "history.copy";
    public const string Prefix = "history:";
    public const string NoEntry = "it needs an entry of the move history, such as history:t-0001";
    public static string NoSuch(string id) => $"the move history has no entry {id}";

    public static bool Names(string? argument) => argument != null && argument.TrimStart().StartsWith(Prefix, StringComparison.Ordinal);
    public static string Of(HistoryEntry entry) => Prefix + entry.Id;
    public static string Of(IEnumerable<string> ids) => Prefix + string.Join(",", ids);

    // "history:<ids>" or "history:<ids> <rest>": the entries' ids, each once, and what follows them (a macro's name),
    // or null for none. An argument without the prefix is ids alone. The ids are the run of words with commas
    // between, and a comma may have spaces on either side: "t-0001, t-0003 Name" and "t-0001 ,t-0003 Name" both name
    // two entries. The list ends at the first word that no comma leads to, so a word after a comma is always an id:
    // "t-0001, Name" names the entries t-0001 and Name, and Reason refuses it for the second.
    public static (IReadOnlyList<string> Ids, string? Name) Split(string? argument)
    {
        string text = (argument ?? "").Trim();
        if (text.StartsWith(Prefix, StringComparison.Ordinal)) text = text[Prefix.Length..].TrimStart();
        var ids = new List<string>(); int at = 0;
        while (true)
        {
            int end = at;
            while (end < text.Length && text[end] != ',' && !char.IsWhiteSpace(text[end])) end++;
            if (end > at && !ids.Contains(text[at..end], StringComparer.Ordinal)) ids.Add(text[at..end]);
            at = end;
            while (at < text.Length && char.IsWhiteSpace(text[at])) at++;
            if (at >= text.Length || text[at] != ',') break;
            at++;
            while (at < text.Length && char.IsWhiteSpace(text[at])) at++;
        }
        string rest = text[at..].Trim();
        return (ids, rest.Length == 0 ? null : rest);
    }

    // Why a reference names no entries of the line, or null. An entry on a kept branch is reached through its branch
    // (session.branch.replay), so it is none here.
    public static string? Reason(MoveHistory moves, string? argument)
    {
        IReadOnlyList<string> ids = Split(argument).Ids;
        if (ids.Count == 0) return NoEntry;
        return ids.FirstOrDefault(id => moves.Entries.All(entry => entry.Id != id)) is { } missing ? NoSuch(missing) : null;
    }

    // The entries a reference names, applied or undone, in their order in the history; none where Reason says why.
    public static IReadOnlyList<HistoryEntry> Find(MoveHistory moves, string? argument)
    {
        if (Reason(moves, argument) != null) return Array.Empty<HistoryEntry>();
        IReadOnlyList<string> ids = Split(argument).Ids;
        return moves.Entries.Where(entry => ids.Contains(entry.Id)).ToArray();
    }

    public static IReadOnlyList<string> Word(IEnumerable<HistoryEntry> entries) => entries.SelectMany(entry => entry.Moves).ToArray();
    public static string Said(IEnumerable<HistoryEntry> entries) => string.Join(", ", entries.Select(entry => entry.Id));

    // The entries as script text: for each, a comment that names it, then one statement for each move, in order.
    public static string Script(HistoryEntry entry) =>
        $"# {entry.Id}: {entry.Name} ({entry.Origin}, {entry.Time})\n" + string.Concat(entry.Moves.Select(move => move + ";\n"));
    public static string Script(IEnumerable<HistoryEntry> entries) => string.Concat(entries.Select(Script));
}

// The move history (ADR-D01.14 to ADR-D01.16): committed transactions in order with a rollback cursor. Nothing
// is rewritten: abandoned redo steps stay as a recoverable branch, and every undo, redo, roll and partial undo
// is one recorded action.
public sealed class MoveHistory
{
    public static readonly IReadOnlyList<string> Origins = Array.AsReadOnly(new[] { "hand", "macro", "script" });
    public IReadOnlyList<HistoryEntry> Entries => entries;
    public IReadOnlyList<HistoryBranch> Branches => branches;
    public IReadOnlyList<string> Actions => actions;
    // Entries up to the cursor are applied. Inside the entry just before the cursor, Inner moves are undone.
    public int Cursor { get; private set; }
    public int Inner { get; private set; }
    // The head's identity: it changes with every recorded action, so a preview or a question asked at one head
    // is known to be older than the next.
    public int Revision { get; private set; }
    // The confirm gate of a branch switch (ADR-D01.16): the branch the solver was asked about, or -1. Any recorded
    // action closes the question.
    public int Asking { get; private set; } = -1;
    private int askedAt;
    // A recorded action: the head, the cursor or the line changed, so what reads the state is stale.
    public event Action? Changed;
    // A switch question opened or closed. Nothing was recorded: the head, the cursor and the revision are those
    // of before, so no task that reads the state is cancelled and no result goes stale.
    public event Action? Asked;
    // The kept branch the solver last named in History, by a Replay or by asking to switch to it. A bare Replay
    // (a bound key or the palette) acts on it, never on a default; a branch that is no longer kept is no choice.
    private HistoryBranch? chosen;
    public int Chosen => chosen == null ? -1 : branches.IndexOf(chosen);
    public const string NoChosenBranch = "it needs a kept branch: choose one in History first";
    private readonly List<HistoryEntry> entries = new();
    private readonly List<HistoryBranch> branches = new();
    private readonly List<string> actions = new();
    private int next = 1;

    private void Did(string action) { actions.Add(action); Revision++; Asking = -1; Safe.Raise(Changed); }

    // Why a commit is refused now, or null.
    public string? CommitRefusal => Inner > 0 ? $"{entries[Cursor - 1].Id} is partly undone; redo it or finish the undo first" : null;

    public HistoryEntry? Commit(string origin, string name, string time, string statement, IReadOnlyList<string> moves)
    {
        if (!Origins.Contains(origin)) throw J.Error(origin, "unknown origin");
        if (moves.Count == 0) throw J.Error(name, "a transaction holds at least one move");
        return CommitRefusal != null ? null : Append(origin, name, time, statement, moves);
    }

    // K2 P1: a step the session's receipt reports. It is in the history already, so nothing here can refuse it, and it may
    // hold no move: a protection change is a step of the same history and moves no piece.
    public HistoryEntry Record(string origin, string name, string time, string statement, IReadOnlyList<string> moves)
    {
        if (!Origins.Contains(origin)) throw J.Error(origin, "unknown origin");
        Inner = 0;
        return Append(origin, name, time, statement, moves);
    }

    // K2 P1: another session: its history starts empty. The ids run on, so none names two entries.
    public void Clear()
    {
        if (entries.Count == 0 && branches.Count == 0) return;
        entries.Clear(); branches.Clear(); Cursor = 0; Inner = 0; chosen = null;
        Did("clear");
    }

    private HistoryEntry Append(string origin, string name, string time, string statement, IReadOnlyList<string> moves)
    {
        if (Cursor < entries.Count)
        {
            branches.Add(new HistoryBranch(Cursor == 0 ? "start" : entries[Cursor - 1].Id, entries.Skip(Cursor).ToArray()));
            entries.RemoveRange(Cursor, entries.Count - Cursor);
        }
        var entry = new HistoryEntry($"t-{next++:0000}", origin, name, time, statement, moves.ToArray());
        entries.Add(entry); Cursor = entries.Count;
        Did("commit " + entry.Id);
        return entry;
    }

    public bool Undo()
    {
        if (Cursor == 0) return false;
        string id = entries[Cursor - 1].Id; Cursor--; Inner = 0;
        Did("undo " + id);
        return true;
    }

    public bool Redo()
    {
        if (Inner > 0) { Inner = 0; Did("redo " + entries[Cursor - 1].Id); return true; }
        if (Cursor == entries.Count) return false;
        Cursor++; Did("redo " + entries[Cursor - 1].Id);
        return true;
    }

    // ADR-D03.35 (B9): whether the entry is applied in full now: before the cursor, and not the entry a partial undo
    // has stepped into. An entry on a kept branch is not applied.
    public bool Applied(string id)
    {
        int at = entries.FindIndex(entry => entry.Id == id);
        return at >= 0 && at < Cursor - (Inner > 0 ? 1 : 0);
    }

    // Entry ids are this history's serials in the order the entries were made (t-0001, t-0002, and on): whether
    // entry `a` was made after entry `b`.
    public static bool MadeAfter(string a, string b) => a.Length != b.Length ? a.Length > b.Length : string.CompareOrdinal(a, b) > 0;

    // The last entry that is applied in full, by the same rule: the entry a completion is earned by. Null with none.
    public string? LastApplied
    {
        get { int full = Cursor - (Inner > 0 ? 1 : 0); return full > 0 ? entries[full - 1].Id : null; }
    }

    // One move back inside the last applied entry; the action names the entry and the move (ADR-D01.15).
    public bool StepBack()
    {
        if (Cursor == 0) return false;
        HistoryEntry entry = entries[Cursor - 1];
        int move = entry.Moves.Count - Inner; Inner++;
        if (Inner == entry.Moves.Count) { Inner = 0; Cursor--; }
        Did($"partial undo {entry.Id} move {move}");
        return true;
    }

    private int At(string from) => from == "start" ? 0 : entries.FindIndex(e => e.Id == from) + 1 is var at && at > 0 ? at : -1;

    // Why a branch cannot become the line now, or null (ADR-D01.16).
    public string? SelectRefusal(int branch) =>
        branch < 0 || branch >= branches.Count ? "there is no such branch"
        : Inner > 0 ? $"{entries[Cursor - 1].Id} is partly undone; redo it or finish the undo first"
        : At(branches[branch].From) < 0 ? $"{branches[branch].From} is not on this line" : null;

    // The first request of a switch only asks; -1 closes the question. A branch that cannot be switched to now
    // is not asked about.
    public bool Ask(int branch)
    {
        if (branch >= 0 && SelectRefusal(branch) != null) return false;
        int to = branch < 0 ? -1 : branch;
        if (to >= 0) chosen = branches[to];
        if (to == Asking && askedAt == Revision) return true;
        Asking = to; askedAt = Revision; Safe.Raise(Asked); return true;
    }

    // The branch a Replay acts on: the branch it names, which becomes the chosen one, or without a number the
    // chosen one. A Replay never prepares branch 0 by default.
    public (int Branch, string? Why) ReplayTarget(string? argument)
    {
        if (argument == null) return Chosen >= 0 ? (Chosen, null) : (-1, NoChosenBranch);
        if (!int.TryParse(argument, NumberStyles.None, CultureInfo.InvariantCulture, out int branch)) return (-1, "it needs the number of a kept branch");
        if (branch >= branches.Count) return (-1, "there is no such kept branch");
        chosen = branches[branch]; return (branch, null);
    }

    // Why a confirmation of a switch to this branch is refused now, or null: only an answer to the question that
    // is open, for that branch and at the head it was asked at, switches lines.
    public string? ConfirmRefusal(int branch) =>
        Asking < 0 ? "no switch is waiting for its confirmation; ask first"
        : Asking != branch ? $"the open question is about branch {Asking}, not {branch}"
        : askedAt != Revision ? "the history changed after the question was asked; ask again"
        : SelectRefusal(branch);

    public bool Confirm(int branch) => ConfirmRefusal(branch) == null && SelectBranch(branch);

    // The branch becomes the line and is applied to its end. The later entries of the old line are kept as a
    // branch in its place: nothing is rewritten and nothing is lost.
    public bool SelectBranch(int branch)
    {
        if (SelectRefusal(branch) != null) return false;
        HistoryBranch taken = branches[branch]; int at = At(taken.From);
        HistoryEntry[] tail = entries.Skip(at).ToArray(); entries.RemoveRange(at, entries.Count - at); entries.AddRange(taken.Entries);
        branches.RemoveAt(branch); if (tail.Length > 0) branches.Insert(branch, new HistoryBranch(taken.From, tail));
        Cursor = entries.Count; Inner = 0;
        Did($"switch to the branch after {taken.From} ({taken.Entries.Count} {(taken.Entries.Count == 1 ? "entry" : "entries")})");
        return true;
    }

    // "Roll to here": one action that may take several steps.
    public bool RollTo(int cursor)
    {
        if (cursor < 0 || cursor > entries.Count || (cursor == Cursor && Inner == 0)) return false;
        int steps = Math.Abs(cursor - Cursor) + (Inner > 0 ? 1 : 0);
        Cursor = cursor; Inner = 0;
        Did($"roll to {(cursor == 0 ? "start" : entries[cursor - 1].Id)} ({steps} {(steps == 1 ? "step" : "steps")})");
        return true;
    }
}

// State changes where the solver arranges something by hand while the step stands.
public sealed record LayoutStep(string Name, string State)
{
    // What a roll to this step shows; for the one in force, what stands.
    public string State { get; internal set; } = State;
    // What the step itself did, or null for the first one, where the history begins.
    public LayoutWork? Work { get; internal set; }
    // The number of the action that made the step in an open solve, whose log names it by that; "0" for the log's start.
    public string? Order { get; internal set; }
}

// What one step did to the layout: the arrangement that stood before it, the one that it made, and the parts that it changed. It goes
// back and forth by these alone, and no arrangement is compared with another step's. So its undo brings what stood before it, with
// what the solver arranged since in the same part gone; what they arranged in another part is not the step's and stays.
public sealed record LayoutWork(string Before, string Made, IReadOnlyList<string> Parts)
{
    public static LayoutWork Of(string before, string made)
    {
        Dictionary<string, string> was = Values(before), now = Values(made);
        List<string> parts = was.Keys.Union(now.Keys).Where(key => was.GetValueOrDefault(key) != now.GetValueOrDefault(key)).ToList();
        // The named layout, its panes and the words beside them are one (LayoutTracker.Bared, Own). The maximised pair is a part alone.
        if (parts.Intersect(Panes).Any()) parts = parts.Union(Panes.Append(Pair).Where(now.ContainsKey)).ToList();
        return new(before, made, parts);
    }

    private const string Pair = "pair";
    private static readonly string[] Panes = { "1", "2", "5" };

    // What stands, `stands`, after the undo of the step, and after its redo.
    public string Back(string stands) => Over(stands, Before, Parts);
    public string Forth(string stands) => Over(stands, Made, Parts);

    // `stands` with these parts as `gives` has them.
    public static string Over(string stands, string gives, IEnumerable<string> parts)
    {
        Dictionary<string, string> there = Values(stands), from = Values(gives);
        foreach (string key in parts) if (from.TryGetValue(key, out string? value)) there[key] = value; else there.Remove(key);
        if (there.Remove(Pair, out string? pair)) there["5"] = (pair + " " + there["5"]).Trim();
        return string.Join("\n", there.Where(one => one.Key[0] == '.').Select(one => one.Value))
            + string.Concat(there.Where(one => one.Key[0] != '.').OrderBy(one => int.Parse(one.Key, CultureInfo.InvariantCulture)).Select(one => LayoutTracker.Cut + one.Value));
    }

    // What an arrangement says, one by one: each line of its look by its name, and its other parts by their places.
    private static Dictionary<string, string> Values(string state)
    {
        string[] parts = state.Split(LayoutTracker.Cut); var values = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (string line in parts[0].Split('\n')) values["." + line.Split('=')[0]] = line;
        for (int i = 1; i < parts.Length; i++) values[i.ToString(CultureInfo.InvariantCulture)] = parts[i];
        if (parts.Length > 5) (values[Pair], values["5"]) = (LayoutTracker.Says(parts, LayoutTracker.Maximised) ? LayoutTracker.Maximised : "", string.Join(" ", parts[5].Split(' ').Where(word => word != LayoutTracker.Maximised)));
        return values;
    }
}

// The steps that a script, an applied preview or a change of the customisation file made of the layout, apart from the move
// history and with their own undo (layout.undo, layout.redo). Each holds the whole arrangement as the host stores it. What
// the solver arranges by hand is no step (owner, 31 December 2026, Q2.3).
public sealed class LayoutHistory
{
    public const int Kept = 100;
    public IReadOnlyList<LayoutStep> Steps => steps;
    public int Cursor { get; private set; } = -1;
    public event Action? Changed;
    private readonly List<LayoutStep> steps = new();

    public bool Record(string name, string state)
    {
        if (Cursor >= 0 && steps[Cursor].State == state) return false;
        steps.RemoveRange(Cursor + 1, steps.Count - Cursor - 1);
        steps.Add(new LayoutStep(name, state) { Work = Cursor < 0 ? null : LayoutWork.Of(steps[Cursor].State, state) });
        if (steps.Count > Kept) steps.RemoveAt(0);
        Cursor = steps.Count - 1; Safe.Raise(Changed);
        return true;
    }

    // What stands now while the step in force stays: the solver arranged something by hand, or the window took it up.
    public void Arrange(string state)
    {
        if (steps[Cursor].State == state) return;
        steps[Cursor].State = state; Follow(steps, Cursor);
    }

    // Each step beside the one in force shows what a roll to it would: the steps between, taken back or done again one by one.
    internal static void Follow(IReadOnlyList<LayoutStep> steps, int at)
    {
        for (int i = at; i > 0; i--) if (steps[i].Work is { } work) steps[i - 1].State = work.Back(steps[i].State);
        for (int i = at + 1; i < steps.Count; i++) if (steps[i].Work is { } work) steps[i].State = work.Forth(steps[i - 1].State);
    }

    // Another history in this one's place, as an open solve keeps it; who holds this one keeps it.
    internal void Show(IReadOnlyList<LayoutStep> history, int at)
    {
        steps.Clear(); steps.AddRange(history); Cursor = at;
        Follow(steps, at); Safe.Raise(Changed);
    }

    // The parts of the layout that the last way back or forth changed.
    internal IReadOnlyList<string> Passed { get; private set; } = Array.Empty<string>();

    public LayoutStep? Undo() => Move(-1);
    public LayoutStep? Redo() => Move(1);
    public LayoutStep? RollTo(int index) => index == Cursor ? null : Move(index - Cursor);

    private LayoutStep? Move(int by)
    {
        int to = Cursor + by;
        if (Cursor < 0 || to < 0 || to >= steps.Count) return null;
        Passed = steps.Skip(Math.Min(to, Cursor) + 1).Take(Math.Abs(by)).SelectMany(step => step.Work?.Parts ?? Array.Empty<string>()).Distinct().ToArray();
        // A step that is done again was done over what stood just now: its undo brings that.
        for (int i = Cursor + 1; i <= to; i++) if (steps[i].Work is { } work) steps[i].Work = work with { Before = steps[i - 1].State, Made = steps[i].State };
        Cursor = to; Follow(steps, to); Safe.Raise(Changed);
        return steps[to];
    }
}

// One number of a staged statement that the commit bar offers for editing in place (ADR-D01.11).
public sealed record StatementParameter(string Name, int Value, int Start, int Length, int Min, int Max, bool Signed);

// Inline parameters: the numbers of the staged statement, each named by the word before it; a bare signed
// number is a count of turns. Text inside quotes is never a parameter. The ranges here are sample ranges.
public static class InlineParameters
{
    public const int Shown = 4;
    public const string Turns = "turns";
    private static readonly System.Text.RegularExpressions.Regex Pattern = new(@"(?<![\w.])(?:(?<name>[a-z_]+) (?<value>\d+)|(?<signed>[+-]\d+))(?![\w.])", System.Text.RegularExpressions.RegexOptions.CultureInvariant);

    private static (int Min, int Max) Range(string name) => name switch { "cell" => (0, 599), "axis" => (0, 5), "ring" => (0, 11), Turns => (-2, 2), _ => (0, 999) };

    public static IReadOnlyList<StatementParameter> Find(string statement)
    {
        // Quoted text keeps its place and loses its content, so a file name never reads as a number.
        char[] open = statement.ToCharArray(); bool quoted = false;
        for (int i = 0; i < open.Length; i++) { if (open[i] == '"') { quoted = !quoted; continue; } if (quoted) open[i] = '_'; }
        var found = new List<StatementParameter>();
        foreach (System.Text.RegularExpressions.Match m in Pattern.Matches(new string(open)))
        {
            bool signed = m.Groups["signed"].Success; System.Text.RegularExpressions.Group value = signed ? m.Groups["signed"] : m.Groups["value"];
            if (value.Length > 6) continue;
            string name = signed ? Turns : m.Groups["name"].Value; (int min, int max) = Range(name);
            found.Add(new StatementParameter(name, int.Parse(value.Value, System.Globalization.CultureInfo.InvariantCulture), value.Index, value.Length, min, max, signed));
        }
        return found;
    }

    // The statement with one parameter changed. The value stays inside the range; a count of turns is never zero.
    public static string With(string statement, StatementParameter parameter, int value)
    {
        int to = Math.Clamp(value, parameter.Min, parameter.Max);
        if (parameter.Signed && to == 0) to = parameter.Value > 0 ? -1 : 1;
        string text = parameter.Signed && to > 0 ? "+" + to.ToString(System.Globalization.CultureInfo.InvariantCulture) : to.ToString(System.Globalization.CultureInfo.InvariantCulture);
        return statement.Substring(0, parameter.Start) + text + statement.Substring(parameter.Start + parameter.Length);
    }
}
