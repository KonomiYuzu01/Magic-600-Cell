using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// The preview in the two views (ADR-D01.10, .12, .4 item 3 and .40, revision 7; ADR-D01.9 for the settle interval). The host holds the one
// pending preview, and this model keeps none of its own: from the host's answers, the slider and the row of steps it says what the panes of
// the pair draw, which mark their border carries, what a pick there names, what the button is called and why it is off. It draws nothing.
//
// The host counts a preview as shown when one visible pane drew the whole of it. The pair asks for more: both views.
//
// "Commit 5/12" is one act of the solver and two of the engine. The host has one place for a preview, and a beginning takes the place of
// the whole. So nothing is asked for while the slider moves: only the press asks for the beginning. It waits until both views have drawn
// it, and it is committed by itself if nothing else has happened since.
//
// A preview of the row of steps is made by the row and never by its number from here: only the row (StepsModel.Make) keeps the steps behind
// a beginning, and without that they would be made twice. The pair still says when: the row reads the host through Judged.

/// <summary>What the core draws in a pane (renderer/core/include/sa2_interop.h, SA2_PANE_PREVIEW and SA2_PANE_PREVIEW_BEFORE).</summary>
public static class PairFlags { public const uint State = 0, After = 2, Before = 2 | 4; }

/// <summary>The mark on the border of both views. OutOfDate: the picture still stands and can be committed no more.</summary>
public enum PairMark { None, Preview, OutOfDate }

/// <summary>What a pick in the views names: as in the committed state, the place, or the piece that is seen there.</summary>
public enum PairPicks { State, Place, Piece }

/// <summary>What a preview was asked for: the opening of the solve, the engine's revision (head_revision of m6h_preview_report) and the
/// number of changes of the row of steps.</summary>
public readonly record struct PairStand(string Opening, ulong Revision, ulong Edition);

/// <summary>One view of the pair, or the corner picture that stands for it. Hidden: how many moved pieces its filter leaves out. Part: a slice or
/// a cap crops it. Filtered: its filter leaves pieces out, moved or not; the host then does not count what it shows.</summary>
public readonly record struct PairView(string Name, long Hidden = 0, bool Part = false, bool Filtered = false);

/// <summary>What one view draws and carries. Both have the same.</summary>
public readonly record struct PairSight(uint Flags, PairMark Mark);

/// <summary>The slider: where it stands, between how many turns, and whether it stops between its ends. Of is the length of the word before
/// anything was cut from it.</summary>
public readonly record struct PairSlider(int At, int Steps, bool Stops, int Of);

/// <summary>The newest frame with panes: which preview it drew, up to which turn, and in how many panes after and before it.</summary>
public sealed record PairDrawn(ulong Sequence, ulong Revision, ulong Preview, int Prefix, int After, int Before);

/// <summary>m6h_preview_report: the revision of the solve, the one that the views have the picture of, and the newest frame.</summary>
public sealed record PairReport(ulong Head, ulong Adopted, PairDrawn? Drawn)
{
    public static PairReport? Read(string answer) => CommandReceipt.Tried(() =>
    {
        using JsonDocument document = JsonDocument.Parse(answer);
        JsonElement root = document.RootElement, drawn = root.GetProperty("drawn");
        PairDrawn? frame = null;
        if (drawn.ValueKind == JsonValueKind.Object)
        {
            string?[] panes = drawn.GetProperty("panes").EnumerateArray().Select(pane => pane.GetProperty("view").GetString()).ToArray();
            frame = new PairDrawn(drawn.GetProperty("sequence").GetUInt64(), drawn.GetProperty("revision").GetUInt64(), drawn.GetProperty("preview_id").GetUInt64(),
                drawn.GetProperty("prefix").GetInt32(), panes.Count(view => view == "Preview after"), panes.Count(view => view == "Preview before"));
        }
        return new PairReport(root.GetProperty("head_revision").GetUInt64(), root.GetProperty("adopted_revision").GetUInt64(), frame);
    });
}

/// <summary>The row of steps as StepsModel has it: the shadow of its loose step and whether that stands, the preview that was built for the row,
/// whether a press is still on its way there, and why its last one did nothing.</summary>
public sealed record PairRow(StepShadow? Shadow, ShadowState State, ulong? Preview, bool Busy, string? Refusal)
{
    /// <summary>The views draw the loose step, or are about to. A turn that was made is drawn on for a moment, and is loose no more.</summary>
    public bool Loose => Shadow != null && State is (ShadowState.Waits or ShadowState.Stands);
}

/// <summary>What the window knows at one step, read together and the receipts first. Confirmed is the newest frame that was on the screen
/// (m6h_read_presented), Views the views of the pair that stand now.</summary>
public sealed record PairNow(PairStand At, HostPreview? Host, PairReport? Report, ulong Confirmed, IReadOnlyList<PairView> Views)
{
    /// <summary>What the row of steps says, or null where there is none.</summary>
    public PairRow? Row { get; init; }
    /// <summary>A key is on its way to the session.</summary>
    public bool Keys { get; init; }
    /// <summary>How many panes the views have. A view in two halves has two.</summary>
    public int Panes { get; init; } = Views.Count;
}

/// <summary>The calls that the pair makes. Putting a preview away makes none about the row of steps, which stays as it is.</summary>
public interface IPairCalls
{
    /// <summary>One row to the session, as every row goes there, with the solver's act behind it; null where no session takes it.</summary>
    SentCall? Send(string row, string args, UserEvent asked);
    /// <summary>m6h_preview_clear; false where the host still holds the preview.</summary>
    bool Clear();
    /// <summary>StepsModel.Make: the row makes itself, with its loose step, or its first turns. Null, or why not.</summary>
    string? Make(UserEvent asked, int? first);
    /// <summary>StepsModel.Drop: the row lets go of what it was to make, or of its loose step. False where it had nothing to let go.</summary>
    bool Drop();
}

public sealed class PreviewPair
{
    public const string ThirdNotThere = "The third view is not there yet", TwoEndsOnly = "a scramble shows how it begins and how it ends, and none of its turns",
        OneViewOnly = "the two views have not both shown the whole preview yet, so nothing was committed; press again once it stands there",
        PartsOnly = "every view leaves pieces out, so none shows the whole preview; let one view show all pieces",
        LooseStep = "a loose step stands in the views; keep it or drop it first", RowBeginning = "only the beginning of the row stands in the views; put it away, and the next press shows the whole row", LetGo = "the commit was let go before it was made; press again to commit what the slider shows";

    // What a press asked for and still waits: the turns it has, of how many in the preview that was shown, and at what. Id: it stands. Own: it
    // is of the row of steps, and the row makes it.
    private sealed record Beginning(int First, int Of, PairStand At, UserEvent Asked, ulong Parent, ulong? Id = null, bool Own = false);

    private readonly IPairCalls calls;
    private readonly BoundaryLedger ledger;
    private PairNow now = new(default, null, null, 0, Array.Empty<PairView>());
    // What the shown preview was asked at, and what the last request for one was asked at, with the job that builds it.
    private PairStand of;
    private (PairStand At, ulong? Job)? request;
    private Beginning? waiting;
    // The commit of the shown preview runs on in the session, and its receipt has not come.
    private bool making;
    // The preview that the host holds and the window cannot read.
    private ulong? unread;
    // The first frame that drew the whole preview in every view, since something else was drawn; 0 for none.
    private ulong both;
    private bool committed, old, flipped;

    public PreviewPair(IPairCalls calls, BoundaryLedger ledger) => (this.calls, this.ledger) = (calls, ledger);

    /// <summary>The preview that stands, or null.</summary>
    public HostWord? Word { get; private set; }
    /// <summary>The slider: how many turns are shown. 0 is "before".</summary>
    public int At { get; private set; }
    /// <summary>Why the last act about the preview did nothing or was let go, for the part that shows it; null after one that did something.</summary>
    public string? Why { get; private set; }
    public event Action? Changed;

    private ulong Id => Word?.Facts.Id ?? 0;
    private bool Loose => now.Row is { Loose: true };
    // A loose step is there, drawn or not.
    private bool Step => now.Row is { State: not ShadowState.None };
    // The preview that stands is the row's.
    private bool Own => Word != null && now.Row?.Preview == Id;
    // A beginning of the row that no press waits for. The row does not know any more that it is one.
    private bool Stray => Own && Word!.Cut != null && waiting is not { Own: true };
    private bool Seen => both != 0 && now.Confirmed >= both;
    private int Steps => Word?.Steps ?? 0;
    // While the flip is held the views show the other end.
    private int Shown => !flipped ? At : At == 0 ? Steps : 0;

    // ----- what the views draw -----

    // The host draws a preview over the revision that it was built on and over no other, and it leaves out a pane that asks for one which it
    // does not hold. After a commit the picture of the end stays until the views have the new state, so that it does not jump back.
    private bool Drawn => Word != null && now.At.Opening == of.Opening && now.Report?.Adopted == of.Revision
        && (committed || now.Report.Head == of.Revision && now.Host?.Id == Id);

    /// <summary>What every view of the pair draws and carries.</summary>
    public PairSight Sight => new(!Drawn ? PairFlags.State : Shown == 0 ? PairFlags.Before : PairFlags.After,
        Drawn && !committed ? old ? PairMark.OutOfDate : PairMark.Preview : Loose ? PairMark.Preview : PairMark.None);

    /// <summary>The turn at which the host is to draw the preview (m6h_preview_scrub), or null where it has nothing to be told: "before" is
    /// drawn by the flags alone, and a scramble has no turn that can be drawn.</summary>
    public (ulong Id, int Step)? Picture => Drawn && !committed && !old && !Word!.TwoEnds && Shown > 0 ? (Id, Shown) : null;

    /// <summary>The slider, or null where no preview stands. A loose step has none.</summary>
    public PairSlider? Slider => Word == null || committed || Step ? null : new(At, Steps, !Word.TwoEnds && Steps > 1, Word.Length);

    /// <summary>What a pick in the views names now.</summary>
    public PairPicks Picks => Sight switch { { Flags: PairFlags.Before } => PairPicks.Place, { Flags: PairFlags.After } => PairPicks.Piece, _ => Loose ? PairPicks.Piece : PairPicks.State };

    /// <summary>What a pick on this piece at this place gives: one of the two while a preview or a loose step stands, never both.</summary>
    public (int? Piece, int? Place) Picked(int? piece, int? place) => Picks switch { PairPicks.Place => (null, place), PairPicks.Piece => (piece, null), _ => (piece, place) };

    /// <summary>What each view says of the moved pieces that it does not show.</summary>
    public IReadOnlyList<(string View, string? Line)> Hidden => now.Views.Select(view => (view.Name, Drawn && !committed ? HiddenEffect.Line(view.Hidden, view.Part) : null)).ToArray();

    /// <summary>Whether what just moved may be drawn: never over a preview or the shadow of a loose step (<see cref="JustMoved.Shown"/>).</summary>
    public bool Stands => Drawn || now.Row?.Shadow != null;

    /// <summary>The host's preview as the row of steps is to read it (IStepsSession.Preview). The host counts a preview as shown by one view, and
    /// the row makes what counts as shown; so it counts here only once both views have shown it.</summary>
    public HostPreview? Judged(HostPreview? host) => host is { Presented: true } && (host.Id != Id || !Seen || Stray) ? host with { Presented = false } : host;

    // ----- the words -----

    /// <summary>The words on the button. The number is that of the turns which stand in the views, of the whole word that they were cut from.</summary>
    public string Button => Word is { } word && !committed && At > 0 && At < word.Length && (At == word.Steps || word.Whole == null)
        ? FormattableString.Invariant($"Commit {At}/{word.Length}") : "Commit";

    /// <summary>The press was taken, and the beginning waits for its picture in both views.</summary>
    public bool Waits => waiting != null || making;

    /// <summary>What the part calls the preview now, with its colour.</summary>
    public (string Text, string Colour) Said => this switch
    {
        { waiting: not null } => (Button + " waits for both views", "state.preview"),
        { Word: null, now.Host.Working: { } word } => (HostPreview.WorkingOut(word.Letters), "text.dim"),
        { now.Host.Working: not null } => PreviewWords.Older,
        { Word: null } => PreviewWords.None,
        { committed: true } => PreviewWords.Done,
        { old: true } => PreviewWords.Old,
        { Word.Refusal: not null } => PreviewWords.Refused,
        { now.Host.Since.Length: > 0 } => PreviewWords.Changed,
        _ => PreviewWords.Ready,
    };

    /// <summary>Why a press would commit nothing now, or null.</summary>
    public string? Refusal
    {
        get
        {
            if (now.Keys) return HostPreview.KeysFirst;
            // The row judges its loose step, and makes it with the steps before it.
            if (Step) return now.Row!.State == ShadowState.Stands ? null : now.Row.State == ShadowState.Waits ? StepsModel.Early : now.Row.Refusal ?? HostPreview.NotShown;
            if (now.Host is not { } host) return HostPreview.Unread;
            if (making) return WordCommit.Runs;
            if (committed) return HostPreview.Committed;
            if (host.Working is { } work) return HostPreview.AtWork(work.Letters);
            if (unread != null) return HostPreview.Unread;
            if (Word == null) return RepairPreview.NoPreview;
            if (old) return HostPreview.OutOfDate;
            if (HostPreview.Refusal(host with { Presented = true, Remaining = 0 }, Id) is { } gone) return gone;
            if (Stray) return RowBeginning;
            // The whole can be held back where its beginning is not, and the host judges the beginning anew. A word from nowhere is refused in both.
            if (Word.Refusal is { } held && (At == Steps || held == HostWord.UnknownSource)) return held;
            if (At == 0) return RepairPreview.AtTheStart;
            if (flipped) return new PreviewPlace(true, true, PreviewSide.Before, true, At, Steps).Away;
            if (At < Steps && Word.Whole is { } whole) return whole;
            if (now.Views.Count == 0 || now.Views.All(view => view.Part || view.Filtered)) return PartsOnly;
            if (At < Steps) return null;
            return HostPreview.Refusal(host, Id) ?? (Seen ? null : OneViewOnly);
        }
    }

    // ----- the solver's acts -----

    /// <summary>The press on the button, Enter in a view or Ctrl+Enter. The answer is why nothing was done, or null: it is committed, or its
    /// beginning waits for its picture. A press while one waits does nothing.</summary>
    public string? Commit(UserEvent? asked)
    {
        if (Waits) return null;
        if (Refusal is { } off) return Say(off);
        if (!ledger.Record("apply", Button, asked)) return Say(RepairPreview.NeedsSolver);
        if (Step) return Say(calls.Make(asked!, null));
        if (Own)
        {
            // From here on the row works, and what it says is followed (Follow).
            waiting = new Beginning(At, Steps, now.At, asked!, Id, At == Steps ? Id : null, true);
            if (calls.Make(asked!, At == Steps ? null : At) is { } not) { waiting = null; return Say(not); }
            if (At < Steps) request = (now.At, null);
            return Say(null);
        }
        if (At == Steps) return Make(asked!);
        SentCall? sent = calls.Send(PreviewWords.BuildRow, PreviewWords.PartArgs(Id, At), asked!);
        if (PreviewWords.NotBuilt(sent) is { } error) return Say(error);
        waiting = new Beginning(At, Steps, now.At, asked!, Id);
        Requested(sent, now.At);
        return Say(null);
    }

    /// <summary>The slider, by `back`, `forward`, `start`, `end` or a number of turns.</summary>
    public string? Move(string argument, UserEvent? asked)
    {
        if (Word == null) return Say(RepairPreview.NoPreview);
        if (committed || making) return Say(committed ? HostPreview.Committed : WordCommit.Runs);
        if (old) return Say(HostPreview.OutOfDate);
        if (Step) return Say(LooseStep);
        int step = argument switch
        {
            "back" => Word.TwoEnds ? 0 : At - 1, "forward" => Word.TwoEnds ? Steps : At + 1, "start" => 0, "end" => Steps,
            _ => int.TryParse(argument, NumberStyles.None, CultureInfo.InvariantCulture, out int turn) ? turn : At,
        };
        step = Math.Clamp(step, 0, Steps);
        if (Word.TwoEnds && step != 0 && step != Steps) return Say(TwoEndsOnly);
        if (step == At) return Say(At == Steps ? RepairPreview.AtTheEnd : At == 0 ? RepairPreview.AtTheStart : RepairPreview.AtThePlace);
        if (!ledger.Record("scrub", "preview", asked)) return Say(RepairPreview.NeedsSolver);
        bool let = waiting != null;
        if (!Let()) return Say(WordCommit.Runs);
        (At, both) = (step, 0);
        Say(let ? LetGo : null);
        return null;
    }

    /// <summary>The rows of the sides: they put the slider to its ends.</summary>
    public string? Side(string row, UserEvent? asked) => row switch
    {
        "preview.side.before" => Move("start", asked), "preview.side.after" => Move("end", asked),
        "preview.side.next" => Move(At == 0 ? "end" : "start", asked), _ => Say(ThirdNotThere),
    };

    /// <summary>The other end for as long as the flip is held. The slider stays where it is.</summary>
    public string? Flip(bool held)
    {
        if (held && (Word == null || committed || Step)) return Say(PreviewFlips.NoPreview);
        if (held == flipped) return null;
        if (held && !Let()) return Say(WordCommit.Runs);
        (flipped, both) = (held, 0);
        Safe.Raise(Changed);
        return null;
    }

    /// <summary>Esc: a loose step goes first, then a word that is still worked out, and what stands stays; otherwise both views show the committed
    /// state again.</summary>
    public string? Cancel(UserEvent? asked)
    {
        if (Step) return Say(calls.Drop() ? null : WordCommit.Runs);
        WordAtWork? work = now.Host?.Working;
        if (work == null && Word == null && unread == null) return Say(RepairPreview.NoPreview);
        if (work == null && (making || committed)) return Say(making ? WordCommit.Runs : HostPreview.Committed);
        if (!ledger.Record("stage", "put the preview away", asked)) return Say(RepairPreview.NeedsSolver);
        if (!Let()) return Say(WordCommit.Runs);
        request = null;
        if (work is { } word)
        {
            SentCall? sent = calls.Send(SolveMix.CancelRow, PreviewWords.Named(word.Id), asked!);
            return Say(sent is null or { State: SentState.NotSent } ? RowWords.Plain(sent?.Why) ?? WordCommit.NotOpen : null);
        }
        if (!calls.Clear()) return Say(HostPreview.Unread);
        now = now with { Host = new HostPreview(null, false, 0, null, null) };
        Leave();
        return Say(null);
    }

    // ----- what the host says -----

    /// <summary>The window asked the host for a preview, at this revision and this edition of the row. The next one that the host holds is that one;
    /// if the row has changed by then, it is out of date when it comes.</summary>
    public void Requested(SentCall? sent, PairStand at) => request = PreviewWords.NotBuilt(sent) == null ? (at, sent!.Job) : null;

    /// <summary>A receipt: the end of a job that built a preview, or of a commit that ran on.</summary>
    public void Take(CommandReceipt receipt)
    {
        var ended = new SentCall(SentState.Ended) { Receipt = receipt };
        if (request is { Job: { } job } && receipt.Job == job && PreviewWords.NotBuilt(ended) is { } error)
        {
            request = null;
            if (waiting != null) Let(error);
        }
        if (receipt.Row != Word?.Row || receipt.Preview != Id) return;
        // The row made it. The host may hold already what is left of the row, and then it says no more how this one ended.
        if (waiting is { Own: true } && receipt.Outcome == CommandOutcome.Committed) waiting = null;
        if (making) End(ended);
    }

    /// <summary>One step of the window. result: m6h_preview_result for a number, read by <see cref="HostWord.Read"/>.</summary>
    public void Follow(PairNow seen, Func<ulong, HostWord?> result)
    {
        var before = (Sight, Slider, Button, Refusal, Said, Waits); IReadOnlyList<PairView> views = now.Views;
        // Another opening counts its previews from 1 again.
        if (seen.At.Opening != now.At.Opening)
        {
            Leave(); waiting = null; Why = null;
            if (request?.At.Opening != seen.At.Opening) request = null;
        }
        now = seen;
        if (committed && seen.Report is { } report && report.Adopted > of.Revision) Leave();
        if (seen.Host is { } host) Take(host, result);
        // The row takes its preview back where a change of it makes that another word; a change that keeps it is none.
        if (Own && of with { Edition = seen.At.Edition } == seen.At) of = seen.At;
        if (Word != null && !committed && !making && of != seen.At) old = true;
        if (waiting is { } asked && (old || asked.At != seen.At && !(asked.Own && Own && of == seen.At))) Let(HostPreview.OutOfDate);
        // The row has come to rest and made nothing.
        if (waiting is { Own: true } && seen is { Host: not null, Row: not { Busy: true } }) { waiting = null; if (!committed) Say(seen.Row?.Refusal ?? LetGo); }
        bool whole = Word != null && seen.Report is { Drawn: { } frame } && frame.Preview == Id && frame.Revision == of.Revision && frame.Prefix == Steps
            && seen.Panes > 0 && frame.After >= seen.Panes;
        both = !whole ? 0 : both == 0 ? seen.Report!.Drawn!.Sequence : both;
        // The beginning stands. What ends by itself within some frames is waited for, and anything else lets the commit go.
        if (waiting is { Id: { } id } mine)
        {
            if (id != Id) Let(Presses.Gone);
            else if (Refusal is not { } why) { if (!mine.Own) Make(mine.Asked); }
            else if (!(PreviewWords.Settles(why) || why is HostPreview.KeysFirst or OneViewOnly || seen.Host == null)) Let(why);
        }
        if (before != (Sight, Slider, Button, Refusal, Said, Waits) || !views.SequenceEqual(seen.Views)) Safe.Raise(Changed);
    }

    private void Take(HostPreview host, Func<ulong, HostWord?> result)
    {
        if (unread != null && host.Id != unread) unread = null;
        switch (host.Of(unread ?? Id, Word != null && !committed && !old))
        {
            case PreviewFollow.Show: Show(host.Id!.Value, result(host.Id.Value)); break;
            case PreviewFollow.Old: old = true; break;
            case PreviewFollow.Drop: Leave(); break;
            case PreviewFollow.Done: (committed, making) = (true, false); break;
        }
        // The preview that a press cut from is gone, and no beginning came.
        if (waiting is { Id: null } && host is { Id: null, Working: null }) Let(Presses.Gone);
    }

    // Another preview stands in the host. It is the beginning that waits, or else the commit that waited for one is let go.
    private void Show(ulong id, HostWord? word)
    {
        bool mine = waiting is { Id: null } asked && word != null && word.Cut == (asked.First, asked.Of) && word.Steps == asked.First && id > asked.Parent;
        PairStand at = request?.At ?? now.At;
        Leave();
        (request, unread, Word, At, of) = (null, word == null ? id : null, word, word?.Steps ?? 0, at);
        if (mine) waiting = waiting! with { Id = id };
        else if (waiting != null) Let(Presses.Replaced);
    }

    // The one call that commits what stands. The press is for the beginning by now, so it names that and not the whole that it was cut from.
    private string? Make(UserEvent asked)
    {
        waiting = null;
        return End(calls.Send(Word!.Row, Word.Args, asked.Saw is { } saw ? asked with { Saw = saw with { Preview = Id } } : asked));
    }

    private string? End(SentCall? sent)
    {
        making = sent is { State: SentState.Running };
        string? error = making ? null : WordCommit.Refused(sent);
        committed = !making && error == null;
        return Say(error);
    }

    // The commit that waits is let go. The beginning stays, where it stands already, as a preview like another. False: the row makes it already.
    private bool Let(string why = LetGo)
    {
        if (waiting is not { } mine) return true;
        if (mine.Own && !calls.Drop()) return false;
        waiting = null;
        Say(why);
        return true;
    }

    private void Leave() => (Word, At, both, committed, old, making, unread) = (null, 0, 0, false, false, false, null);

    private string? Say(string? why)
    {
        Why = why;
        Safe.Raise(Changed);
        return why;
    }
}
