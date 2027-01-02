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

/// <summary>Which two views have which mark. Another room, another style or a part that opens makes the views anew, without what stood on
/// them, and at that moment they have no pane, so they are marked with nothing. By the pair's next step nothing of the preview has changed.</summary>
public sealed class MarkedViews
{
    private object? _global, _local;
    private PairMark _mark;

    /// <summary>These two are to be marked now: one of them is not the one that was marked last, or it was marked with something else.</summary>
    public bool Anew(object? global, object? local, PairMark mark) => !ReferenceEquals(global, _global) || !ReferenceEquals(local, _local) || mark != _mark;

    public void Marked(object? global, object? local, PairMark mark) => (_global, _local, _mark) = (global, local, mark);
}

/// <summary>One view of the pair, or the corner picture that stands for it. Hidden: how many moved pieces its filter leaves out. Part: a slice or
/// a cap crops it.</summary>
public readonly record struct PairView(string Name, long Hidden = 0, bool Part = false)
{
    /// <summary>A view by what was sent for it: how it shows what is outside, and which pieces those are, whatever left them out: a layer, the solve's own filter
    /// or a class that is hidden.</summary>
    public static PairView Sent(string name, (InactiveMode Mode, bool[]? Outside) view, byte[]? moved, Func<int, bool>? conflict, bool part)
    {
        long hidden = 0;
        if (view is { Mode: InactiveMode.Hidden, Outside: { } outside } && moved?.Length == outside.Length)
            for (int piece = 0; piece < moved.Length; piece++) if (moved[piece] != 0 && outside[piece] && conflict?.Invoke(piece) != true) hidden++;
        return new(name, hidden, part);
    }
}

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
    /// <summary>A hand leads a grip, and the views are to draw its turn.</summary>
    public bool Led { get; init; }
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
    /// <summary>What both views have now (Shell.PairFlags), whatever was asked for.</summary>
    uint Flags { get; }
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
        PartsOnly = "no view shows the whole puzzle now, so none shows the whole preview; open Global to see it",
        LooseStep = "a loose step stands in the views; keep it or drop it first", RowBeginning = "only the beginning of the row stands in the views; put it away, and the next press shows the whole row", TooLate = "both views did not show the beginning in time, so nothing was committed; press again",
        HandOn = "the slider is between two turns; let it go at a stop first", LetGo = "the commit was let go before it was made; press again to commit what the slider shows";

    // What a press asked for and still waits: the turns it has, of how many in the whole word, and at what. Parent: the preview that it is cut
    // from. Id: it stands. Own: it is of the row of steps, and the row makes it. Name: the words of the button that was pressed. Left: for how many
    // steps of the window it still waits, which is as long as the row waits for a picture of its own.
    private sealed record Beginning(int First, int Length, PairStand At, UserEvent Asked, ulong Parent, string Name, ulong? Id = null, bool Own = false, int Left = StepsModel.Patience);

    /// <summary>For how many steps of the window a preview is read again whose answer does not read, before that is said. The host names a preview
    /// some frames before the whole of its answer is there.</summary>
    public const int Tries = 120;
    public static readonly (string Text, string Colour) Reading = ("Reading the preview", "text.dim"), NotReadable = ("Preview not readable", "severity.error");

    private readonly IPairCalls calls;
    private readonly BoundaryLedger ledger;
    private PairNow now = new(default, null, null, 0, Array.Empty<PairView>());
    // What the shown preview was asked at, and what the last request for one was asked at, with the job that builds it.
    private PairStand of;
    private (PairStand At, ulong? Job, bool OfRow, Beginning? Cut)? request;
    // The beginning that the host built last, by the number in the receipt of its build. What its answer says of the word does not tell it from
    // another one: a word that has no named origin gives a beginning that names none, and two presses can want the same number of turns.
    private (ulong Id, int First, int Length)? built;
    private Beginning? waiting;
    // A beginning that was let go while the host still works it out. It would take the place of the whole, so the host is to end that work
    // as soon as it names it.
    private (Beginning Of, UserEvent Asked)? ending;
    // The preview that stands was built for the row of steps. Another one, as of a macro or a program, is none the older for a change there.
    private bool ofRow;
    // What was told last, so that a change which the window made between two steps is told too.
    private object? told;
    // The commit of the shown preview runs on in the session, and its receipt has not come.
    private bool making;
    // The preview that the host holds and whose answer did not read yet: how often it was asked for.
    private (ulong Id, int Asked)? unread;
    // The first frame that drew the whole preview in every view, since something else was drawn; 0 for none.
    private ulong both;
    private bool committed, old, flipped;
    // Where the hand holds the slider between two stops, in turns; null where it stands at one.
    private double? between;

    public PreviewPair(IPairCalls calls, BoundaryLedger ledger) => (this.calls, this.ledger) = (calls, ledger);

    /// <summary>The preview that stands, or null.</summary>
    public HostWord? Word { get; private set; }
    /// <summary>The slider: how many turns are shown. 0 is "before".</summary>
    public int At { get; private set; }
    /// <summary>Why the last act about the preview did nothing or was let go, for the part that shows it; null after one that did something.</summary>
    public string? Why { get; private set; }
    public event Action? Changed;
    /// <summary>What the window knew at its last step.</summary>
    public PairNow Now => now;
    /// <summary>The host holds a preview, also one that is not read yet or cannot be read. The solver can put it away.</summary>
    public bool Holds => Word != null || unread != null;
    /// <summary>The host holds a preview that cannot be read, so no view shows it and it cannot be committed.</summary>
    public bool Unread => unread is { Asked: >= Tries };
    /// <summary>It is committed, and the views still have the picture of its end.</summary>
    public bool Committed => committed;
    /// <summary>The preview that stands was built for the row of steps, so it grows old when the row changes (<see cref="HeldPiece.Take(string, PairStand, PairStand, ulong, bool)"/>).</summary>
    public bool OfRow => Word != null && (ofRow || Own);
    /// <summary>The flip is held, and the views show the other end.</summary>
    public bool Flipped => flipped;

    private ulong Id => Word?.Facts.Id ?? 0;
    private bool Loose => now.Row is { Loose: true };
    // A loose step is there, drawn or not.
    private bool Step => now.Row is { State: not ShadowState.None };
    // The preview that stands is the row's.
    private bool Own => Word != null && now.Row?.Preview == Id;
    /// <summary>A turn alone, loose or under a hand, is what the views are to draw, and the preview that stands is another word. It stays with the host and
    /// comes back with the turn's end. What a commit has just made keeps its picture.</summary>
    public bool Aside => Word != null && !committed && !Own && now.Row is { Led: true } or { Shadow.Preview: null };
    // A beginning of the row that no press waits for. The row does not know any more that it is one.
    private bool Stray => Own && Word!.Cut != null && waiting is not { Own: true };
    // The frame counts only while both views still have the preview.
    private bool Seen => both != 0 && now.Confirmed >= both && calls.Flags == PairFlags.After;
    private int Steps => Word?.Steps ?? 0;
    // While the flip is held the views show the other end. Between two stops they show the turns that are done and a part of the next.
    private int Shown => flipped ? At == 0 ? Steps : 0 : between is { } place ? (int)Math.Floor(place) : At;

    // ----- what the views draw -----

    // The host draws a preview over the revision that it was built on and over no other, and it leaves out a pane that asks for one which it
    // does not hold. After a commit the picture of the end stays until the views have the new state, so that it does not jump back.
    private bool Drawn => Word != null && now.At.Opening == of.Opening && now.Report?.Adopted == of.Revision
        && (committed || now.Report.Head == of.Revision && now.Host?.Id == Id);

    /// <summary>What both views are to draw (Shell.PairWish). Whether they do is another matter (<see cref="Sight"/>).</summary>
    public uint Wish => !Drawn || Aside ? PairFlags.State : Shown == 0 && Phase == 0 ? PairFlags.Before : PairFlags.After;

    /// <summary>What both views draw and carry now. Where the host refused them the preview they have the committed state, and no mark.</summary>
    public PairSight Sight => new(calls.Flags,
        Drawn && !committed && calls.Flags != PairFlags.State ? old && !Aside ? PairMark.OutOfDate : PairMark.Preview : Loose || Aside ? PairMark.Preview : PairMark.None);

    /// <summary>The turn at which the host is to draw the preview (m6h_preview_scrub), or null where it has nothing to be told: "before" is
    /// drawn by the flags alone, and a scramble has no turn that can be drawn.</summary>
    public (ulong Id, int Step)? Picture => Drawn && !committed && !old && !Word!.TwoEnds && (Shown > 0 || Phase > 0) ? (Id, Shown) : null;

    /// <summary>How much of the turn after that one is done, from 0 to 1 (the phase of m6h_preview_scrub). A turn moves only while the hand holds the
    /// slider between two stops; a key, a press and the wheel go from stop to stop.</summary>
    public float Phase => !flipped && between is { } place ? (float)(place - Math.Floor(place)) : 0;
    /// <summary>Where the grip stands, in turns.</summary>
    public double Place => between ?? At;

    /// <summary>The slider, or null where no preview stands. A loose step has none.</summary>
    public PairSlider? Slider => Word == null || committed || Step ? null : new(At, Steps, !Word.TwoEnds && Steps > 1, Word.Length);

    /// <summary>What a pick in the views names now.</summary>
    public PairPicks Picks => Sight switch { { Flags: PairFlags.Before } => PairPicks.Place, { Flags: PairFlags.After } => PairPicks.Piece, _ => Loose || Aside ? PairPicks.Piece : PairPicks.State };

    /// <summary>What a pick on this piece at this place gives: one of the two while a preview or a loose step stands, never both.</summary>
    public (int? Piece, int? Place) Picked(int? piece, int? place) => Picks switch { PairPicks.Place => (null, place), PairPicks.Piece => (piece, null), _ => (piece, place) };

    /// <summary>What each view says of the moved pieces that it does not show.</summary>
    public IReadOnlyList<(string View, string? Line)> Hidden => now.Views.Select(view => (view.Name, Drawn && !committed && !Aside ? HiddenEffect.Line(view.Hidden, view.Part) : null)).ToArray();

    /// <summary>Whether what just moved may be drawn: never over a preview or the shadow of a loose step (<see cref="JustMoved.Shown"/>).</summary>
    public bool Stands => Drawn || now.Row?.Shadow != null;

    /// <summary>The same for the picture that comes after a commit: what was committed does not stand there.</summary>
    public bool StandsNext => Drawn && !committed || Loose;

    /// <summary>The host's preview as the row of steps is to read it (IStepsSession.Preview). The host counts a preview as shown by one view, and
    /// the row makes what counts as shown; so it counts here only once both views have shown it.</summary>
    public HostPreview? Judged(HostPreview? host) => host is { Presented: true } && (host.Id != Id || !Seen || Stray) ? host with { Presented = false } : host;

    // ----- the words -----

    /// <summary>The words on the button. The number is that of the turns which stand in the views, of the whole word that they were cut from.</summary>
    public string Button => waiting?.Name ?? (Word is { } word && !committed && At > 0 && At < word.Length && (At == word.Steps || word.Whole == null)
        ? FormattableString.Invariant($"Commit {At}/{word.Length}") : "Commit");

    /// <summary>What becomes of the other turns when the button is pressed, which is said before the press; null where it makes all that stands.
    /// Only the row of steps keeps them.</summary>
    public string? Rest
    {
        get
        {
            if (Word is not { Whole: null } || committed || waiting != null || Step || Stray || At == 0 || At >= Steps) return null;
            (string one, string many) = Own ? ("The last step stays in the row", "The other {0:N0} steps stay in the row") : ("The last turn is not kept", "The other {0:N0} turns are not kept");
            return Steps - At == 1 ? one : string.Format(CultureInfo.InvariantCulture, many, Steps - At);
        }
    }

    /// <summary>The press was taken, and the beginning waits for its picture in both views.</summary>
    public bool Waits => waiting != null || making;
    /// <summary>It waits for its picture, and only for some seconds (<see cref="StepsModel.Patience"/>). What is still worked out ends by itself or by Esc, and a
    /// commit that runs in the session with its receipt.</summary>
    public bool LetsGo => waiting != null && now.Host?.Working == null;

    /// <summary>What the part calls the preview now, with its colour.</summary>
    public (string Text, string Colour) Said => this switch
    {
        { waiting: not null } => (Button + " waits for both views", "state.preview"),
        { Word: null, now.Host.Working: { } word } => (HostPreview.WorkingOut(word.Letters), "text.dim"),
        { now.Host.Working: not null } => PreviewWords.Older,
        { Unread: true } => NotReadable,
        { unread: not null } => Reading,
        { Word: null } or { Aside: true } => PreviewWords.None,
        { committed: true } => PreviewWords.Done,
        { old: true } => PreviewWords.Old,
        { Word.Refusal: not null } => PreviewWords.Refused,
        { now.Host.Since.Length: > 0 } => PreviewWords.Changed,
        _ => PreviewWords.Ready,
    };

    /// <summary>Why a press would commit nothing now, or null.</summary>
    public string? Refusal => now.Keys ? HostPreview.KeysFirst : Barred;

    /// <summary>The same, but for a key that is on its way, which is there for some frames only.</summary>
    public string? Barred
    {
        get
        {
            // The row judges its loose step, and makes it with the steps before it: a closed layer can hold all of them back where the step stands.
            // What the row says last can be of another press that waited behind it, so a step that stands is judged by its own word.
            // What no view has alone yet cannot be made, whatever the row says of it.
            if (Aside && calls.Flags != PairFlags.State) return Step ? StepsModel.Early : OneViewOnly;
            if (Step) return now.Row!.State == ShadowState.Stands ? Own ? Word!.Refusal : unread is { } reads && reads.Id == now.Row.Preview ? HostPreview.NotShown : null : now.Row.State == ShadowState.Waits ? StepsModel.Early : now.Row.Refusal ?? HostPreview.NotShown;
            if (now.Host is not { } host) return HostPreview.Unread;
            if (making) return WordCommit.Runs;
            if (committed) return HostPreview.Committed;
            if (host.Working is { } work) return HostPreview.AtWork(work.Letters);
            if (ending is { } end) return HostPreview.AtWork(end.Of.First);
            if (unread != null) return Unread ? HostPreview.Unread : HostPreview.NotShown;
            if (Word == null) return RepairPreview.NoPreview;
            if (old) return HostPreview.OutOfDate;
            if (HostPreview.Refusal(host with { Presented = true, Remaining = 0 }, Id) is { } gone) return gone;
            if (Stray) return RowBeginning;
            // The whole can be held back where its beginning is not, and the host judges the beginning anew. A word from nowhere is refused in both.
            if (Word.Refusal is { } held && (At == Steps || held == HostWord.UnknownSource)) return held;
            // No word ends there, so there is nothing that a press could name.
            if (between != null) return HandOn;
            if (At == 0) return RepairPreview.AtTheStart;
            if (flipped) return new PreviewPlace(true, true, PreviewSide.Before, true, At, Steps).Away;
            if (At < Steps && Word.Whole is { } whole) return whole;
            if (now.Views.Count == 0 || now.Views.All(view => view.Part)) return PartsOnly;
            // The views do not have the preview, so there is no stop in them that could be meant.
            if (At < Steps) return calls.Flags == PairFlags.State ? OneViewOnly : null;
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
            waiting = new Beginning(At, Word!.Length, now.At, asked!, Id, Button, At == Steps ? Id : null, true);
            if (calls.Make(asked!, At == Steps ? null : At) is { } not) { waiting = null; return Say(not); }
            if (At < Steps) request = (now.At, null, true, null);
            return Say(null);
        }
        if (At == Steps) return Make(asked!);
        SentCall? sent = calls.Send(PreviewWords.BuildRow, PreviewWords.PartArgs(Id, At), asked!);
        if (PreviewWords.NotBuilt(sent) is { } error) return Say(error);
        waiting = new Beginning(At, Word!.Length, now.At, asked!, Id, Button);
        request = (now.At, sent!.Job, ofRow, waiting);
        if (sent.Receipt is { } receipt) Built(receipt);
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
        if (!Let(LetGo, asked)) return Say(WordCommit.Runs);
        (At, both, between) = (step, 0, null);
        Say(let ? LetGo : null);
        return null;
    }

    /// <summary>The hand holds the slider at this place, in turns: the next stop is where the slider stands, and the turn between is drawn as far as
    /// it is done. A word with two ends has nothing between them.</summary>
    public string? Drag(double place, UserEvent? asked)
    {
        place = Math.Clamp(place, 0, Steps);
        if (Word is { TwoEnds: true }) place = place * 2 < Steps ? 0 : Steps;
        int stop = (int)Math.Round(place, MidpointRounding.AwayFromZero);
        if ((stop != At || Word == null || committed || making || old || Step) && Move(stop.ToString(CultureInfo.InvariantCulture), asked) is { } no) return no;
        if (place == stop) { Rests(); return null; }
        if (asked == null) return Say(RepairPreview.NeedsSolver);
        if (!Let(LetGo, asked)) return Say(WordCommit.Runs);
        (between, both) = (place, 0);
        Safe.Raise(Changed);
        return null;
    }

    /// <summary>The hand lets the slider go: it stands at the stop that is next to it.</summary>
    public void Rests()
    {
        if (between == null) return;
        (between, both) = (null, 0);
        Safe.Raise(Changed);
    }

    /// <summary>The rows of the sides: they put the slider to its ends.</summary>
    public string? Side(string row, UserEvent? asked) => row switch
    {
        "preview.side.before" => Move("start", asked), "preview.side.after" => Move("end", asked),
        "preview.side.next" => Move(At == 0 ? "end" : "start", asked), _ => Say(ThirdNotThere),
    };

    /// <summary>The other end for as long as the flip is held. The slider stays where it is.</summary>
    public string? Flip(bool held, UserEvent? asked = null)
    {
        if (held && (Word == null || committed || Step)) return Say(PreviewFlips.NoPreview);
        if (held == flipped) return null;
        if (held && !Let(LetGo, asked)) return Say(WordCommit.Runs);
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
        // What is still worked out ends below, by the solver's own act.
        if (!Let(LetGo, asked, false)) return Say(WordCommit.Runs);
        (request, ending) = (null, null);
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

    /// <summary>Why a row about the preview did nothing, where the window or the session said so and not the pair; null where the last one ran.</summary>
    public void Told(string? why) => Say(why);

    // ----- what the host says -----

    /// <summary>The row of steps asked the host for its preview, at this revision and this edition of itself. The next one that the host holds is
    /// that one; if the row has changed by then, it is out of date when it comes.</summary>
    public void Requested(SentCall? sent, PairStand at) => request = PreviewWords.NotBuilt(sent) == null ? (at, sent!.Job, true, null) : null;

    /// <summary>A receipt: the end of a job that built a preview, or of a commit that ran on.</summary>
    public void Take(CommandReceipt receipt)
    {
        var ended = new SentCall(SentState.Ended) { Receipt = receipt };
        if (request is { Job: { } job } && receipt.Job == job)
        {
            if (PreviewWords.NotBuilt(ended) is { } error)
            {
                (request, ending) = (null, null);
                if (waiting is { Id: null }) Let(error, ends: false);
            }
            else Built(receipt);
        }
        if (receipt.Row != Word?.Row || receipt.Preview != Id) return;
        // The row made it. The host may hold already what is left of the row, and then it says no more how this one ended.
        if (waiting is { Own: true } && receipt.Outcome == CommandOutcome.Committed) waiting = null;
        if (making) End(ended);
    }

    /// <summary>One step of the window. result: m6h_preview_result for a number, read by <see cref="HostWord.Read"/>.</summary>
    public void Follow(PairNow seen, Func<ulong, HostWord?> result)
    {
        // Another opening counts its previews from 1 again.
        if (seen.At.Opening != now.At.Opening)
        {
            Leave(); (waiting, ending, built, Why) = (null, null, null, null);
            if (request?.At.Opening != seen.At.Opening) request = null;
        }
        now = seen;
        if (committed && seen.Report is { } report && report.Adopted > of.Revision) Leave();
        if (seen.Host is { } host) Take(host, result);
        // The row takes its preview back where a change of it makes that another word; a change that keeps it is none.
        if (Own && of with { Edition = seen.At.Edition } == seen.At) of = seen.At;
        if (Word != null && !committed && !making && (ofRow ? of : of with { Edition = seen.At.Edition }) != seen.At) old = true;
        if (waiting is { } asked && (old || asked.At != seen.At && !(asked.Own && Own && of == seen.At))) Let(old || asked.At with { Edition = seen.At.Edition } != seen.At ? HostPreview.OutOfDate : LetGo);
        if (ending is { } stop && seen.Host is { } there)
        {
            if (there.Working is { } work && work.Letters == stop.Of.First && work.Id > stop.Of.Parent) { ending = null; calls.Send(SolveMix.CancelRow, PreviewWords.Named(work.Id), stop.Asked); }
            // It has ended already, and another preview has the place or none.
            else if (there.Working == null && there.Id != stop.Of.Parent) ending = null;
        }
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
        // The row ends its own wait, and says why. What the host still works out takes as long as it takes: only Esc ends that.
        if (waiting is { Own: false } longer && seen.Host?.Working == null) { waiting = longer with { Left = longer.Left - 1 }; if (longer.Left <= 1) Let(TooLate); }
        object tells = (Sight, Slider, Button, Refusal, Said, Waits, Rest, string.Join('|', Hidden));
        if (!tells.Equals(told)) { told = tells; Safe.Raise(Changed); }
    }

    private void Take(HostPreview host, Func<ulong, HostWord?> result)
    {
        if (unread is { } was && host.Id != was.Id) unread = null;
        switch (unread is { Asked: < Tries } ? PreviewFollow.Show : host.Of(unread?.Id ?? Id, Word != null && !committed && !old))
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
        // It looks like the beginning that this press asked for, and the receipt that names that one is still on its way.
        int asked = (unread?.Asked ?? 0) + 1; bool early = word != null && waiting is { Id: null, Own: false } like && built == null && request is { Cut: not null } && word.Steps == like.First && id > like.Parent;
        if (word == null || early && asked < Tries)
        {
            // It is in the place of the one before, which the views can show no more. A press that waits for it waits on.
            if (asked == 1) Leave();
            unread = (id, asked);
            if (asked < Tries) return;
            request = null;
            if (waiting != null) Let(HostPreview.Unread, ends: false);
            return;
        }
        // The receipts come first (PairNow), so the number of a beginning that the host has built is known. The row knows that of its own.
        bool mine = waiting is { Id: null } cut && (cut.Own ? now.Row?.Preview == id && id > cut.Parent : built?.Id == id) && word.Steps == cut.First;
        if (word.Cut == null && (mine ? (waiting!.First, waiting.Length) : built is { } one && one.Id == id ? (one.First, one.Length) : ((int, int)?)null) is { } part) word = word with { Cut = part, Length = part.Item2 };
        var (at, row) = request is { } wanted ? (wanted.At, wanted.OfRow) : (now.At, now.Row?.Preview == id);
        Leave();
        (request, ending, Word, At, of, ofRow) = (null, null, word, word.Steps, at, row);
        if (mine) waiting = waiting! with { Id = id };
        // Its work goes on only where the host says so, and only then there is something to end.
        else if (waiting != null) Let(Presses.Replaced, ends: now.Host?.Working != null);
    }

    private void Built(CommandReceipt receipt) { if (request?.Cut is { } cut && receipt.Preview is { } id) built = (id, cut.First, cut.Length); }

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

    // The commit that waits is let go. The beginning stays, where it stands already, as a preview like another; one that is still worked out ends,
    // so that the whole stays in the host's one place. False: the row makes it already.
    private bool Let(string why, UserEvent? asked = null, bool ends = true)
    {
        if (waiting is not { } mine) return true;
        if (mine.Own && !calls.Drop()) return false;
        waiting = null;
        if (ends && mine is { Own: false, Id: null }) ending = (mine, asked ?? mine.Asked);
        Say(why);
        return true;
    }

    private void Leave() => (Word, At, both, committed, old, making, unread, flipped, ofRow, between) = (null, 0, 0, false, false, false, null, false, false, null);

    private string? Say(string? why)
    {
        Why = why;
        Safe.Raise(Changed);
        return why;
    }
}
