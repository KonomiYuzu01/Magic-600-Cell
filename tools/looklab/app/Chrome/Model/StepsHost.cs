using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// ADR round, P1 (ADR-D01.13 and .66): the one way to turn, and the row of steps. A key, a grip, the ring, a radial menu and the dial hand
// their turn to IStepsHost. It puts one loose step; the same turn once more says yes. This file draws nothing and calls no host: StepsModel
// has the rules, and IStepsSession is what an adapter does for it.

public interface IStepsHost
{
    StepsRow Row { get; }
    event Action? Changed;
    // A loose step, or yes to the one that stands: null, or why not. Two turns are the same where their Word is.
    string? Put(RowStep turn, UserEvent asked);
    // The same from a drag that was let go: never a yes, however often it is done.
    string? Lead(RowStep turn, UserEvent asked);
    // The same, with how far the hand led the turn, in degrees with their sign: a half turn is drawn that way round.
    string? Lead(RowStep turn, UserEvent asked, double degrees) => Lead(turn, asked);
    // A macro at the end of the row. Its Word is the reference that `macro.add` takes, as JSON text, and Macro its record.
    string? Add(RowStep macro, UserEvent asked);
}

// The turns of a cap by their items of the pinned menu. A step's Word is "cap item" (TurnRing.Argument); 1 to 11 are the turns of the full
// puzzle, 12 to 59 are Jumble's alone.
public static class StepTurns
{
    public const int Full = 11, All = 59;

    // What the engine writes for an item of the full puzzle, for the cap 0: another cap c has 2c more in each letter. The test in
    // rust/c600-command/tests/solving.rs reads this table here, and the one of the items that undo each other.
    private static readonly IReadOnlyList<(int Item, int[] Letters)> Words = Array.AsReadOnly(new (int, int[])[]
    {
        (1, new[] { 1 }), (2, new[] { 2 }), (3, new[] { 1, 2 }), (4, new[] { 2, 1 }), (5, new[] { -2 }), (6, new[] { 1, -2, 1 }), (7, new[] { 1, 2, 1 }), (8, new[] { 1, -2 }),
        (9, new[] { -2, 1 }), (10, new[] { -2, 1, 2 }), (11, new[] { 2, 1, -2 }),
    });
    private static readonly IReadOnlyList<int> Undo = Array.AsReadOnly(new int[]
        { 1, 5, 9, 8, 2, 7, 6, 4, 3, 10, 11, 45, 47, 14, 44, 51, 48, 49, 43, 50, 21, 46, 23, 54, 25, 58, 35, 40, 59, 30, 42, 32, 39, 56, 27, 52, 37, 38, 33, 28, 41, 31, 19, 15, 12, 22, 13, 17, 18, 20, 16, 36, 53, 24, 55, 34, 57, 26, 29 });

    // The cap and the item of a turn's Word, or null for anything else.
    public static (int Cap, int Item)? Read(string? word, bool jumbled) =>
        word?.Split(' ') is [var cell, var item] && int.TryParse(cell, NumberStyles.None, CultureInfo.InvariantCulture, out int cap) && cap < CapLayout.Caps
            && int.TryParse(item, NumberStyles.None, CultureInfo.InvariantCulture, out int turn) && turn >= 1 && turn <= (jumbled ? All : Full) ? (cap, turn) : null;

    // The step of a turn, as every input makes it. Its Id is the row's to give.
    public static RowStep Of(int cap, int item, string? name = null) => new("", RowStepKind.Turn, TurnRing.Argument(cap, item), name ?? Name(cap, item), 1);
    public static string Name(int cap, int item) => CapNaming.Cell(cap) + " " + (TurnRing.Turns.FirstOrDefault(turn => turn.Item == item).Cycle ?? item.ToString(CultureInfo.InvariantCulture));

    // The letters of a turn of the full puzzle, and the turn of letters; null where there is none.
    public static IReadOnlyList<int>? Letters(int cap, int item) => Words.FirstOrDefault(word => word.Item == item).Letters?.Select(letter => letter + Math.Sign(letter) * 2 * cap).ToArray();
    public static (int Cap, int Item)? Turn(IReadOnlyList<int> letters)
    {
        if (letters.Count == 0 || letters.Any(letter => letter == 0 || Math.Abs(letter) > 2 * CapLayout.Caps)) return null;
        int cap = (Math.Abs(letters[0]) - 1) / 2;
        foreach (var (item, _) in Words)
            if (Letters(cap, item)!.SequenceEqual(letters) || Back(Letters(cap, Undoes(item))!).SequenceEqual(letters)) return (cap, item);
        return null;
    }
    public static int Undoes(int item) => Undo[item - 1];
    // A half turn is the one that undoes itself, so it has no short way.
    public static bool Half(int item) => Undoes(item) == item;
    // The one turn that the views draw on its way, and whether the frame that shows it shows the loose step: where the ring points, else the
    // loose step that stands alone. The ring stands again on the turn that it put, so that one is both.
    public static ((int Cap, int Item)? Turn, bool Loose) Drawn((int Cap, int Item)? ring, StepShadow? alone) =>
        alone is { } step && (ring is null || ring == (step.Cap, step.Item)) ? ((step.Cap, step.Item), true) : (ring, false);
    // The letters that undo these, as the engine writes them: the last one first, each the other way.
    public static IEnumerable<int> Back(IEnumerable<int> letters) => letters.Reverse().Select(letter => -letter);
}

// What a key does for the row of steps, as it goes down.
public enum StepAct { None, Turn, Keep, Make }

public static class StepKeys
{
    // turn: the key is a turn of the cap that is held, by the key map or with a seat key (seat). plus: it types a plus, on whichever key the
    // layout has it. Only a chosen view gives its keys to the puzzle, so a text, a list and a menu keep their Enter and their plus; and a
    // key that repeats because it is held (echo) says nothing twice.
    public static StepAct Of(InputPlace place, bool echo, bool turn, bool seat, bool plus, bool enter) =>
        echo || place != InputPlace.View ? StepAct.None : turn ? StepAct.Turn : seat ? StepAct.None : enter ? StepAct.Make : plus ? StepAct.Keep : StepAct.None;
}

// What the row needs of the session. The adapter sends by the one way of a row (SessionGate), hands every receipt to StepsModel.Take and
// calls Step once a frame.
public interface IStepsSession : ISolveReader
{
    // Answers the keys on their way first, so that a row meets the state that it is for: null, or why that failed.
    string? Prepare();
    SentCall Send(string row, string args, UserEvent? asked);
    // One of the session's own rows (SessionRows), with the arguments that the feed has for it: null, or why it did not run.
    string? Run(string row, UserEvent asked);
    // The preview that the session holds or works out, and its answer for one. The row makes what stands here as presented, and the host says
    // that of a preview as soon as one view shows it: the adapter asks the pair of the views (PreviewPair.Judged of P2), which knows of both.
    HostPreview? Preview();
    string? Result(ulong preview);
    // The name of a kept macro or word and how many turns it has, as far as the window has read them.
    (string Name, long? Turns)? Macro(string record);
    // An item of the pinned menu as `jumble.word.commit` and a preview name it, as JSON text.
    string Letter(int item);
    // On the status line: a refusal with its row's name, and what came of a step.
    void Say(string row, string why);
    void Tell(string words);
}

// Whether the picture of the loose step stands. Held: a closed layer of locks refuses the turn alone, so nothing is drawn; it may still be
// kept, for a row is judged as a whole. Refused: there is no such turn here.
public enum ShadowState { None, Waits, Stands, Held, Refused }

// What the views draw of the loose step: its turn alone while no step is kept (Preview is null), else the session's preview of the whole
// row. Edition is the row's, which StepsModel.Drawn gives back. Degrees is how far a hand led it, 0 where none did.
public sealed record StepShadow(ulong Revision, ulong Edition, int Cap, int Item, double Degrees, ulong? Preview);

public sealed class StepsModel : IStepsHost
{
    public const string TurnRow = "twist.apply", KeepRow = "operation.phase.append_twist", EditRow = "operation.phase.edit", MacroRow = "macro.add", LastRow = "operation.reuse";
    public const string Early = "its shadow does not stand yet", Gone = "the puzzle changed, so the loose step is gone", Pressed = "the puzzle changed, so what you pressed meanwhile was not done",
        NoTurn = "it is no turn of this puzzle", NoMacro = "it is no macro", Nothing = "there is no step", NoLoose = "there is no loose step", NoStep = "that step is not in the row any more",
        Follows = "Back follows There; open the bracket to change it", Bracketed = "a bracket stands already; open it first", NoBracket = "there is no bracket", Edge = "it stands at the end already",
        NoBack = "there is no change to take back", NoForward = "there is no change to bring again", NoLast = "no row was just made", RowStands = "steps stand in the row already",
        TooLong = "the row is too long to show one more turn; + keeps it", NotShown = "the row does not stand in the views yet", Other = "the row is not the one that you saw, so nothing was made",
        Stopped = "nothing was made", LooseFirst = "a loose step stands at the end; + keeps it and Esc drops it", Replaced = "another preview stands now, so the loose step is gone", AllOfIt = "the row has no such beginning",
        Unlisted = "the row is too long to change here; make it, or empty it";
    // The turns of one step of a recipe (WORD_CHUNK in layer.rs); how many frames a row waits for its picture before nothing is made.
    private const int Chunk = 100_000;
    public const int Patience = 600;

    private enum Act { Put, Lead, Add, Keep, Make, There, Open, Out, Move, Replace, Last, Back, Forward, Empty }
    private sealed record Press(Act Act, UserEvent Asked, RowStep? Step = null, string? Id = null, int By = 0, double Degrees = 0, int? First = null)
    {
        public string Row => Act switch { Act.Put or Act.Lead => TurnRow, Act.Add => MacroRow, Act.Keep => KeepRow, Act.Make => PreviewWords.CommitRow, _ => EditRow };
    }

    // A row that changes something and has no answer yet. Turn is the turn that it makes; Plan the ids that the row has after it.
    private enum Goes { Turn, Keep, Edit, Said, Make }
    private sealed record Flight(Goes Goes, string Row, string Args, UserEvent Asked)
    {
        public ulong? Job { get; init; }
        public (int Cap, int Item)? Turn { get; init; }
        public IReadOnlyList<RowStep>? Plan { get; init; }
        // Only the first turns of the row are made.
        public bool Part { get; init; }
        // Its receipt, and none of another call: one of the same row can come from elsewhere, or late.
        public bool Is(CommandReceipt receipt) => receipt.Row == Row && (Job == null || receipt.Job == Job)
            && (Turn is not { } turn || receipt.Letters.Count != 1 || (receipt.Letters[0].Cap, receipt.Letters[0].Item) == turn);
    }

    // The session's preview of the row, with the loose step or without it. Stood: a frame showed the whole of it. Part: it is a beginning of
    // the row, and who asked for that; it stands for the row only as long as its yes waits for it (Go).
    private sealed record Picture(bool Loose, UserEvent? Part = null)
    {
        public ulong? Id { get; init; }
        public ulong? Job { get; init; }
        public bool Stood { get; init; }
        public HostWord? Word { get; init; }
    }

    // The preview of a row that is no more, and the ones that are still worked out for it: none of them may stand there to be made.
    private ulong? gone;
    private readonly HashSet<ulong> orphans = new();
    private void Hide()
    {
        if (picture is { Id: { } id }) gone = id;
        else if (picture is { Job: { } job }) orphans.Add(job);
        picture = null;
    }

    // Enter was pressed, and the row is made as soon as its own picture stands. Literal: the turns that the solver saw. First: only these
    // turns of it, and Rest what the row keeps, null where the host does not list its steps. Said: the record says so, which it does before
    // they are made: the engine takes them out of the row with the commit, and a kill between the two leaves nothing to put right.
    private sealed record Making(UserEvent Asked, string? Literal, int Left, int? First = null, IReadOnlyList<RowStep>? Rest = null, bool Said = false);

    private readonly IStepsSession host;
    private readonly SolveOne<SolvePhases> phases = new(SolveRequests.Phases);
    private readonly Queue<Press> waiting = new();
    private readonly Dictionary<string, IReadOnlyList<int>> words = new();
    // Where a step stands in the record: its part, counted through the three phases, which of the part's steps it is and of how many, and
    // the letters of a turn as they are there.
    private readonly Dictionary<string, (int Part, int At, int Of, IReadOnlyList<int>? Letters)> places = new();
    private SolveMoment? present;
    private ulong revision, edition, ids;
    // The steps of the engine's record and, with Jumble on, those that live here, with their own way back.
    private IReadOnlyList<RowStep> kept = Array.Empty<RowStep>(), live = Array.Empty<RowStep>();
    private IReadOnlyList<RowStep>? last;
    private readonly Stack<IReadOnlyList<RowStep>> before = new(), after = new();
    private RowStep? loose;
    private double led;
    private ShadowState shadow;
    private Flight? flight;
    private Picture? picture;
    private Making? making;
    // The picture of the row is due after a change of it.
    private UserEvent? due;
    private (StepShadow Shadow, ulong Revision)? made;
    private string? answered;
    // late: the loose step came out of the queue, so its second press may come before its shadow, and waits for it.
    private bool going, sending, late;

    public StepsModel(IStepsSession host) => this.host = host;

    public StepsRow Row { get; private set; } = StepsRow.Empty;
    public event Action? Changed;
    // Why the last step was not taken, kept or made; it stands at the row until the next press.
    public string? Refusal { get; private set; }
    // The session's preview that was built for the row, or null.
    public ulong? Preview => picture?.Id;
    public ShadowState State => loose == null ? ShadowState.None : shadow;
    // Something of the row is on its way to the session, or waits for it.
    public bool Busy => flight != null || making != null || waiting.Count > 0;
    // The first turns of the row are on their way, and the session takes them out of it: what is said of a part that stays in it is not so.
    public bool MakesPart => flight is { Part: true };
    // Whether an Esc is the row's (EscOrder).
    public bool HasLoose => loose != null && flight == null || waiting.Count > 0 || making != null;
    public bool CanLast => Jumbled ? last != null && live.Count == 0 : phases.Shown?.Committed != null && !phases.Wants;
    public bool CanBackHere => Jumbled && before.Count > 0;
    public bool CanForwardHere => Jumbled && after.Count > 0;
    // The host lists no parts of a phase that is too long, so none of them can be named.
    private bool Long => !Jumbled && phases.Shown is { } draft && new[] { draft.Prepare, draft.Core, draft.Cleanup }.Any(phase => phase.Parts == null);
    private bool Jumbled => present?.Mode == SolveCrossing.JumbleOn;
    private IReadOnlyList<RowStep> Steps => Jumbled ? live : kept;
    private bool Idle => flight == null && making == null && waiting.Count == 0 && !going && !(late && loose != null && shadow == ShadowState.Waits);

    // What the views draw. A turn that was just made stands as it was shown until the picture has it.
    public StepShadow? Shadow => made?.Shadow ?? (loose == null || StepTurns.Read(loose.Word, Jumbled) is not var (cap, item) ? null
        : Steps.Count == 0 ? new(revision, edition, cap, item, led, null) : picture is { Loose: true, Id: { } id } ? new(revision, edition, cap, item, led, id) : null);

    // ----- the presses -----

    public string? Put(RowStep turn, UserEvent asked) => Ask(new(Act.Put, asked, turn));
    public string? Lead(RowStep turn, UserEvent asked) => Lead(turn, asked, 0);
    public string? Lead(RowStep turn, UserEvent asked, double degrees) => Ask(new(Act.Lead, asked, turn, Degrees: degrees));
    public string? Add(RowStep macro, UserEvent asked) => Ask(new(Act.Add, asked, macro));
    // `+`: the loose step stays in the row and is not made.
    public string? Keep(UserEvent asked) => Ask(new(Act.Keep, asked));
    // Enter in a view, and Commit: the whole row with the loose step at its end, or its first turns.
    public string? Make(UserEvent asked, int? first = null) => Ask(new(Act.Make, asked, First: first));
    // The row's picture once more, where an Esc took it down.
    public string? Look(UserEvent asked)
    {
        if (present == null) return SessionRows.NoSession;
        if (Steps.Count == 0) return loose == null ? Nothing : null;
        if (picture != null || Busy || loose != null) return null;
        Refusal = null; due = asked; Go(); Set(true); return Refusal;
    }
    // The steps up to this one become "there"; what follows is "act", and "back" closes it.
    public string? There(string id, UserEvent asked) => Ask(new(Act.There, asked, Id: id));
    public string? Open(UserEvent asked) => Ask(new(Act.Open, asked));
    public string? TakeOut(string id, UserEvent asked) => Ask(new(Act.Out, asked, Id: id));
    public string? Move(string id, int by, UserEvent asked) => Ask(new(Act.Move, asked, Id: id, By: by));
    public string? Replace(string id, RowStep with, UserEvent asked) => Ask(new(Act.Replace, asked, with, id));
    // The row that was made last, once more; and the row without a step.
    public string? Last(UserEvent asked) => Ask(new(Act.Last, asked));
    public string? Empty(UserEvent asked) => Ask(new(Act.Empty, asked));
    // One change of the row back, or again. With Jumble on it is the row's own; else it is the newest one of the second history.
    public string? Back(UserEvent asked) => Ask(new(Act.Back, asked));
    public string? Forward(UserEvent asked) => Ask(new(Act.Forward, asked));

    // Esc, or a press beside the ring: what the row has that is not kept. False where that is nothing, so that the Esc goes on to the next.
    public bool Drop()
    {
        if (making != null) { making = null; host.Tell(Stopped); Go(); Set(true); return true; }
        if (waiting.Count > 0) { waiting.Clear(); Raise(); return true; }
        if (loose == null || flight != null) return false;
        Unput(); Refusal = null;
        if (Steps.Count > 0 && picture is { Loose: true }) Show(false, null);
        Go(); Set(true); return true;
    }

    // Whoever presses while the session still works on the press before waits behind it, in the order of the presses.
    private string? Ask(Press press)
    {
        if (present == null) return SessionRows.NoSession;
        if (!Idle) { waiting.Enqueue(press); Raise(); return null; }
        Refusal = null; going = true; late = false;
        string? why;
        try { why = Do(press); } finally { going = false; }
        Go(); Set(true);
        return why;
    }

    private void Go()
    {
        if (going) return;
        going = true;
        try
        {
            while (present != null && flight == null && making == null)
            {
                // Nobody waits for the beginning any more, so the whole row stands again. A yes would make the beginning and lose what follows it.
                if (picture is { Part: { } whose }) { Hide(); due = whose; }
                if (!waiting.TryPeek(out Press? next))
                {
                    if (due is { } asked) { due = null; if (Fresh() == null && Steps.Count > 0 && loose == null) Show(false, asked); }
                    if (gone is { } old && picture is not { Job: not null }) { gone = null; if (host.Preview()?.Id == old) host.Send(SolveMix.CancelRow, PreviewWords.Named(old), null); }
                    return;
                }
                // It was pressed while the one before it still waited for the session, so it waits for what that one shows, too.
                if (loose != null && shadow == ShadowState.Waits) return;
                waiting.Dequeue(); Refusal = null;
                if (Do(next) is { } why) Not(next.Row, why);
                late = loose != null && shadow == ShadowState.Waits;
            }
        }
        finally { going = false; }
    }

    // For what no caller waits: a press out of the queue, or an answer that came late.
    private void Not(string row, string why) { Refusal = why; host.Say(row, why); }

    private string? Do(Press press)
    {
        if (Fresh() is { } unread) return unread;
        switch (press.Act)
        {
            case Act.Put or Act.Lead: return Turn(press);
            case Act.Keep:
                if (loose == null) return NoLoose;
                return shadow == ShadowState.Waits ? Early : shadow == ShadowState.Refused ? Blocked() : Kept(press.Asked);
            case Act.Make: return Made(press.Asked, press.First);
            case Act.Back or Act.Forward: return Again(press.Act == Act.Back, press.Asked);
        }
        // Every other act changes the kept steps, so the loose one goes: its shadow is of the row before.
        if (host.Prepare() is { } why || (why = Fresh()) != null) return why;
        Unput();
        return press.Act == Act.Add ? Added(press.Step!, press.Asked) : press.Act == Act.Last ? Newest(press.Asked) : Edited(press);
    }

    // ----- a loose step -----

    private string? Turn(Press press)
    {
        if (press.Step is not { Kind: RowStepKind.Turn } turn || StepTurns.Read(turn.Word, Jumbled) is null) return NoTurn;
        if (loose != null && loose.Word == turn.Word)
        {
            // A drag that was let go on the step that stands leaves it there.
            if (press.Act == Act.Lead) return null;
            return shadow switch
            {
                ShadowState.Waits => Early,
                ShadowState.Refused => Blocked(),
                _ when Steps.Count > 0 => Kept(press.Asked),
                ShadowState.Held => Blocked(),
                _ => Applied(press.Asked),
            };
        }
        (loose, led, shadow, made, block) = (turn with { Id = Id() }, press.Degrees, ShadowState.Waits, null, null);
        Refusal = null; Edit();
        if (Steps.Count > 0) Show(true, press.Asked);
        return null;
    }

    // The loose step alone, as it was drawn.
    private string? Applied(UserEvent asked)
    {
        RowStep turn = loose!;
        if (host.Prepare() is { } why) { Unput(); return why; }
        if (!ReferenceEquals(loose, turn)) return Gone;
        var (cap, item) = StepTurns.Read(turn.Word, Jumbled)!.Value;
        return Send(new(Goes.Turn, Jumbled ? JumbleTurnRow.Row : TurnRow, Jumbled ? JumbleTurnRow.Args(cap, item, present!.Revision()) : TurnRing.Args(cap, item, null), asked) { Turn = (cap, item) });
    }

    private string? Kept(UserEvent asked)
    {
        RowStep turn = loose!;
        if (host.Prepare() is { } why || (why = Fresh()) != null) { Unput(); return why; }
        if (!ReferenceEquals(loose, turn)) return Gone;
        if (Jumbled) { Live(Behind(live, turn)); Unput(); due = asked; return null; }
        var (cap, item) = StepTurns.Read(turn.Word, false)!.Value;
        return Send(new(Goes.Keep, KeepRow, TurnRing.Args(cap, item, End), asked) { Turn = (cap, item), Plan = Behind(kept, turn) });
    }

    // The phase of the record that a step at the end goes to: "act", or the last part of a draft that has no bracket.
    private string End => kept is not [{ Kind: RowStepKind.Bracket }] && phases.Shown is { Cleanup.Parts: { Count: > 0 } } ? "Cleanup" : "Core";

    private static IReadOnlyList<RowStep> Behind(IReadOnlyList<RowStep> row, RowStep step) =>
        row is [{ Kind: RowStepKind.Bracket } round] ? new[] { Bracket(round.Id, round.There, round.Act.Append(step).ToArray(), round.Back) } : row.Append(step).ToArray();

    private void Unput()
    {
        if (loose != null) Edit();
        (loose, led, shadow, block) = (null, 0, ShadowState.None, null);
    }

    // Why the loose step cannot be made; it stands at the row again with each press that asks for it.
    private string? block;
    private string Blocked() => Refusal = block ?? NoTurn;

    // The views drew this shadow in a frame that the solver saw. What is drawn of an older row counts for nothing.
    public void Drawn(ulong of)
    {
        if (loose == null || of != edition || shadow != ShadowState.Waits || Steps.Count > 0) return;
        shadow = ShadowState.Stands; Go(); Set(true);
    }

    // What stands at the row where a turn alone has no picture.
    public const string NotHere = "the cap is blocked or locked here";
    public static string LockedBy(IReadOnlyList<string> closed) => closed.Count switch { 0 => "a lock holds what it moves", 1 => closed[0] + " is closed and holds what it moves", _ => "a closed layer holds what it moves: " + string.Join(" or ", closed) };

    // There is no picture of it, and why. held: a closed layer of locks refuses the turn alone.
    public void NotDrawn(ulong of, string why, bool held)
    {
        if (loose == null || of != edition || shadow != ShadowState.Waits || Steps.Count > 0) return;
        shadow = held ? ShadowState.Held : ShadowState.Refused; Refusal = block = why; Go(); Set(true);
    }

    // ----- the picture of the row -----

    // Asks the session for the preview of the row. It changes nothing in the solve.
    private void Show(bool with, UserEvent? asked)
    {
        Hide();
        string? args = Jumbled ? Live(with) : with ? Recipe() : SolveDraft.DraftRecord;
        if (args == null)
        {
            // A step whose macro changed since gives no turns, and the host says why.
            shadow = ShadowState.Held;
            Refusal = block = phases.Shown is { } draft && (draft.Prepare.Refusal ?? draft.Core.Refusal ?? draft.Cleanup.Refusal) is { } not ? RowWords.Plain(not.Why) : TooLong;
            return;
        }
        Ask(args, new(with), asked);
    }

    private void Ask(string args, Picture of, UserEvent? asked)
    {
        Hide(); picture = of; sending = true;
        SentCall sent;
        try { sent = host.Send(PreviewWords.BuildRow, args, asked); } finally { sending = false; }
        // A change of the solve under the call took it back already.
        if (picture == null) return;
        if (sent.State == SentState.Running) picture = picture with { Job = sent.Job };
        else if (sent.Receipt is { } receipt) Built(receipt);
        else Unbuilt(PreviewWords.NotBuilt(sent)!);
    }

    private void Built(CommandReceipt receipt)
    {
        if (receipt.Outcome is CommandOutcome.Committed or CommandOutcome.NoEffect && receipt.Preview is { } id) picture = picture! with { Id = id, Job = null };
        else Unbuilt(RowWords.Plain(receipt.Message) ?? SolveAction.NotNow);
    }

    private void Unbuilt(string why)
    {
        bool with = picture is { Loose: true }; Hide(); making = null;
        if (with && loose != null) (shadow, block) = (ShadowState.Refused, why);
        Refusal = why;
    }

    // The letters of the record with those of the loose step where the row will have it: before "back" of a bracket, else at the end.
    private string? Recipe()
    {
        if (phases.Shown is not { Prepare.Letters: { } there, Core.Letters: { } act, Cleanup.Letters: { } back } || StepTurns.Read(loose!.Word, false) is not var (cap, item) || StepTurns.Letters(cap, item) is not { } turn) return null;
        IEnumerable<int> all = End == "Cleanup" ? there.Concat(act).Concat(back).Concat(turn) : there.Concat(act).Concat(turn).Concat(back);
        return "{\"draft\":{\"recipe\":[" + string.Join(",", all.Chunk(Chunk).Select(part => "{\"kind\":\"word\",\"moves\":[" + Numbers(part) + "]}")) + "]}}";
    }

    private string Live(bool with)
    {
        var turns = Flat(with ? Behind(live, loose!) : live).SelectMany(Items).ToArray();
        return "{\"draft\":{\"letters\":[" + string.Join(",", turns.Select(turn => "{\"cap\":" + Numbers(new[] { turn.Cap }) + ",\"letter\":" + host.Letter(turn.Item) + "}")) + "]}}";
    }

    private static string Numbers(IEnumerable<int> letters) => string.Join(",", letters.Select(letter => letter.ToString(CultureInfo.InvariantCulture)));

    // The frame's look at the session's preview: whether a frame showed the whole of ours, or another one has its place.
    private void Look()
    {
        if (picture is not { Id: { } id } || host.Preview() is not { } now) return;
        if (now.Id != id)
        {
            bool with = picture.Loose && loose != null; picture = null;
            if (making != null) { making = null; Not(PreviewWords.CommitRow, Other); }
            if (with) { Unput(); Edit(); host.Tell(Replaced); }
            return;
        }
        if (picture.Stood || !now.Presented) return;
        HostWord? word = host.Result(id) is { } answer ? HostWord.Read(answer, id) : null;
        picture = picture with { Stood = true, Word = word };
        if (picture.Loose && loose != null) shadow = ShadowState.Stands;
        Refusal = word?.Refusal ?? Refusal;
    }

    // ----- yes to the row -----

    private string? Made(UserEvent asked, int? first)
    {
        if (Steps.Count == 0) return loose == null ? Nothing : first != null ? AllOfIt : Turn(new(Act.Put, asked, loose));
        if (loose != null && shadow != ShadowState.Stands) return shadow == ShadowState.Waits ? Early : Blocked();
        if (loose != null && first != null) return LooseFirst;
        if (picture is not { Stood: true, Word: { } word, Id: { } id })
        {
            // Nothing is made that was not drawn: the row comes into the views, and another Enter makes it.
            if (picture == null || picture.Stood) Show(false, asked);
            return Refusal ?? NotShown;
        }
        if (first >= word.Steps) first = null;
        if (first is { } turns) return Beginning(id, turns, asked);
        if (loose == null && HostPreview.Refusal(host.Preview(), id) is { } early) return early;
        if (loose != null && !Jumbled)
        {
            // The loose step joins the record, whose own preview then has to be the word that was seen.
            string? why = Kept(asked);
            if (why != null) return why;
            (making, due) = (new(asked, word.Literal, Patience), null);
            return null;
        }
        if (loose is { } turn)
        {
            // It is in the picture that stands, so the picture stays.
            before.Push(live); after.Clear(); live = Behind(live, turn); picture = picture with { Loose = false }; Unput(); Edit();
        }
        making = new(asked, word.Literal, Patience);
        return Awaited();
    }

    // The first turns of the row that stands. What the row keeps is worked out before anything is made.
    private string? Beginning(ulong id, int turns, UserEvent asked)
    {
        if (turns < 1) return AllOfIt;
        IReadOnlyList<RowStep>? rest = null;
        if (!Long && Rest(turns, out rest) is { } why) return why;
        making = new(asked, null, Patience, turns, rest);
        Ask(FormattableString.Invariant($"{{\"draft\":{{\"part\":{{\"first\":{turns},\"preview\":{id}}}}}}}"), new(false, asked), asked);
        return making == null ? Refusal ?? Stopped : null;
    }

    // Goes on with a yes to the row, once a frame, until its picture stands. Why it was not made, or null.
    private string? Awaited()
    {
        if (making is null || flight != null) return null;
        if (Fresh() is { } unread) { making = null; return unread; }
        if (making is not { } want) return null;
        // A beginning is made from its own picture alone: the row's would make all of it.
        if (want.First != null && picture is not { Part: not null }) { making = null; return Other; }
        if (picture == null)
        {
            Show(false, want.Asked);
            if (making == null) return Refusal ?? Stopped;
        }
        string? wait = picture is not { Stood: true, Id: { } id } ? HostPreview.NotShown : HostPreview.Refusal(host.Preview(), id);
        // The seconds run from the picture on: what the session still works out takes as long as it takes.
        if (wait != null && PreviewWords.Settles(wait) && want.Left > 0) { if (picture is not { Job: not null }) making = want with { Left = want.Left - 1 }; return null; }
        making = null;
        string? why = wait ?? (picture!.Word is not { } word ? NotShown : want.Literal != null && word.Literal != want.Literal ? Other : word.Refusal);
        if (why == null && want is { First: { } first, Said: false } && !Jumbled)
        {
            making = want with { Said = true };
            string said = FormattableString.Invariant($"{{\"phase\":\"Core\",\"word\":{{\"making\":{{\"take\":{first}}},\"of\":{present!.Workspace}}}}}");
            why = Send(new(Goes.Said, EditRow, said, want.Asked));
            return making == null || flight != null ? why : why ?? Awaited();
        }
        return why ?? Send(new(Goes.Make, picture!.Word!.Row, picture.Word.Args, want.Asked) { Plan = want.Rest, Part = want.First != null });
    }

    // ----- changes of the kept steps -----

    private string? Added(RowStep macro, UserEvent asked)
    {
        if (macro is not { Kind: RowStepKind.Macro, Macro: not null }) return NoMacro;
        RowStep step = macro with { Id = Id() };
        if (!Jumbled) return Send(new(Goes.Edit, MacroRow, $"{{\"macro\":{macro.Word},\"phase\":\"{End}\"}}", asked) { Plan = Behind(kept, step) });
        if (Word(macro.Word) is { } why) return why;
        Live(Behind(live, step)); due = asked;
        return null;
    }

    // The turns of a macro one by one, for a row that names them so. Inverse ends a reference that stands inverted.
    private const string Inverse = " inverse";
    private string? Word(string reference)
    {
        string of = Plain(reference);
        if (words.ContainsKey(of)) return null;
        var letters = new List<int>();
        while (true)
        {
            SolveAnswer<WordPage> answer = host.Read(Page(of, letters.Count), present!);
            if (answer is not SolveTold<WordPage> { Value: var page }) return ((SolveUntold<WordPage>)answer).Reason.Why;
            letters.AddRange(page.Letters);
            if (letters.Count >= page.Length) break;
        }
        words[of] = letters;
        return null;
    }
    // The reading of the library's turns (SolveRequests.Word), with how many the whole word has.
    private sealed record WordPage(int[] Letters, long Length);
    private static SolveRequest<WordPage> Page(string macro, int after) => new(SolveRequests.Word(macro, after).Json, root =>
        root.GetProperty("value") is var page && page.GetProperty("turns").EnumerateArray().Select(turn => turn.GetProperty("letter").GetInt32()).ToArray() is { Length: > 0 } letters
            ? new WordPage(letters, page.GetProperty("length").GetInt64()) : throw J.Error("turns", "the page has none"));
    private static string Plain(string reference) => Inverted(reference) ? reference[..^Inverse.Length] : reference;
    private static bool Inverted(string reference) => reference.EndsWith(Inverse, StringComparison.Ordinal);

    private string? Newest(UserEvent asked)
    {
        if (!Jumbled) return phases.Shown?.Committed == null ? NoLast : Send(new(Goes.Edit, EditRow, """{"phase":"Prepare","word":{"record":"solving/draft"}}""", asked));
        if (last == null) return NoLast;
        if (live.Count > 0) return RowStands;
        Live(last); due = asked;
        return null;
    }

    private string? Edited(Press press)
    {
        var (there, act) = Shape(Steps);
        bool round = there.Count > 0;
        if (press.Act == Act.Empty) return Steps.Count == 0 ? Nothing : Written(Array.Empty<RowStep>(), Array.Empty<RowStep>(), press.Asked);
        if (Long) return Unlisted;
        if (press.Act == Act.Open) return round ? Written(Array.Empty<RowStep>(), Flat(Steps), press.Asked) : NoBracket;
        if (round && Steps[0].Back.Any(step => step.Id == press.Id)) return Follows;
        List<RowStep> list = (there.Any(step => step.Id == press.Id) ? there : act).ToList(); bool first = there.Any(step => step.Id == press.Id);
        int at = list.FindIndex(step => step.Id == press.Id);
        if (at < 0) return NoStep;
        switch (press.Act)
        {
            case Act.There: return round ? Bracketed : Written(list.Take(at + 1).ToArray(), list.Skip(at + 1).ToArray(), press.Asked);
            case Act.Out: list.RemoveAt(at); break;
            case Act.Move:
                int to = Math.Clamp(at + press.By, 0, list.Count - 1);
                if (to == at) return Edge;
                RowStep moved = list[at]; list.RemoveAt(at); list.Insert(to, moved); break;
            case Act.Replace:
                if (press.Step is not { } with || with.Kind == RowStepKind.Bracket || with.Kind == RowStepKind.Macro && with.Macro == null || with.Kind == RowStepKind.Turn && StepTurns.Read(with.Word, Jumbled) == null) return NoTurn;
                if (Jumbled && with.Kind == RowStepKind.Macro && Word(with.Word) is { } why) return why;
                list[at] = with with { Id = Id() }; break;
        }
        return first ? Written(list, act, press.Asked) : Written(there, list, press.Asked);
    }

    // Writes the whole row in one act, "back" with it. With no step in "there" there is no bracket.
    private string? Written(IReadOnlyList<RowStep> there, IReadOnlyList<RowStep> act, UserEvent asked)
    {
        string id = Steps is [{ Kind: RowStepKind.Bracket } round] ? round.Id : Id();
        IReadOnlyList<RowStep> next = there.Count == 0 ? act : new[] { Bracket(id, there, act, there.Reverse().Select(Undoing).ToArray()) };
        if (Jumbled) { Live(next); due = asked; return null; }
        string word = FormattableString.Invariant($"{{\"of\":{present!.Workspace},\"row\":{{\"act\":{List(act)},\"there\":{List(there)}}}}}");
        return Send(new(Goes.Edit, EditRow, $"{{\"phase\":\"Core\",\"word\":{word}}}", asked) { Plan = next });
    }

    // The steps as the engine takes them: a part that stands there whole by its place, so that it stays what it is, and all else by what it
    // is.
    private string List(IReadOnlyList<RowStep> steps)
    {
        var said = new List<string>();
        for (int i = 0; i < steps.Count; i++)
        {
            var stands = places.GetValueOrDefault(steps[i].Id);
            if (stands is { At: 0, Of: > 0 } && steps.Skip(i).Take(stands.Of).Select(step => places.GetValueOrDefault(step.Id)).Where((next, n) => (next.Part, next.At, next.Of) == (stands.Part, n, stands.Of)).Count() == stands.Of)
            {
                said.Add(Numbers(new[] { stands.Part })); i += stands.Of - 1;
            }
            else said.Add(steps[i].Kind == RowStepKind.Macro ? $"{{\"macro\":{steps[i].Word}}}" : "{\"letters\":[" + Numbers(Letters(steps[i])) + "]}");
        }
        return "[" + string.Join(",", said) + "]";
    }

    // What is left of the row behind its first turns: ordinary steps, and the single turns of one that was cut inside.
    private string? Rest(int first, out IReadOnlyList<RowStep>? rest)
    {
        var steps = new List<RowStep>(); int left = first; rest = steps;
        foreach (RowStep step in Flat(Steps))
        {
            if (left == 0) { steps.Add(step); continue; }
            if (step.Kind == RowStepKind.Macro && Word(step.Word) is { } why) return why;
            var turns = Jumbled ? Items(step).ToArray() : Letters(step).Select(Single).ToArray();
            int gone = Math.Min(left, turns.Length); left -= gone;
            steps.AddRange(turns.Skip(gone).Select(turn => StepTurns.Of(turn.Cap, turn.Item) with { Id = Id() }));
        }
        return left > 0 || steps.Count == 0 ? AllOfIt : null;
    }

    // ----- the way back -----

    private string? Again(bool back, UserEvent asked)
    {
        var (from, to) = back ? (before, after) : (after, before);
        if (Jumbled && from.Count > 0)
        {
            Unput(); Hide(); to.Push(live); live = from.Pop(); due = asked; Edit();
            return null;
        }
        Unput(); Hide();
        string? why = host.Run(back ? SessionRows.DeskUndo : SessionRows.DeskRedo, asked);
        if (why == null) { phases.Due(); due = asked; }
        return why;
    }

    private void Live(IReadOnlyList<RowStep> next)
    {
        before.Push(live); after.Clear(); Hide(); live = next; Edit();
    }

    // ----- the session -----

    private string? Send(Flight next)
    {
        flight = next; answered = null;
        SentCall sent = host.Send(next.Row, next.Args, next.Asked);
        // The receipt came with the call.
        if (!ReferenceEquals(flight, next)) return answered;
        if (sent.State == SentState.Running) { flight = next with { Job = sent.Job }; return null; }
        flight = null;
        if (sent.Receipt is { } receipt) return Ended(next, receipt, Shadow);
        // A yes ends the loose step whatever came of it: the next press is a first one again.
        Unput(); Hide(); Edit();
        if (sent.State == SentState.Ended) waiting.Clear();
        return Refusal = RowWords.Plain(SolveHistory.NotRun(sent)) ?? SessionFeed.OutcomeUnknown;
    }

    // drawn: what the views drew of the loose step when the answer came.
    private string? Ended(Flight done, CommandReceipt receipt, StepShadow? drawn)
    {
        bool ran = receipt.Outcome is CommandOutcome.Committed or CommandOutcome.NoEffect;
        // The picture of the beginning stands on: nothing of it changed.
        if (done.Goes == Goes.Said && ran) return null;
        Unput(); Hide();
        if (receipt.Outcome == CommandOutcome.Unknown) { waiting.Clear(); making = null; }
        if (done.Goes != Goes.Turn) phases.Due();
        if (!ran) { making = null; if (done.Goes != Goes.Turn) due = done.Asked; }
        else if (done.Goes == Goes.Turn) made = drawn == null ? null : (drawn, receipt.EngineRevision);
        else if (done.Goes is Goes.Keep or Goes.Edit) { kept = done.Plan ?? kept; due = making == null ? done.Asked : null; }
        // The first turns were made, so they are no steps of the row any more, and no way back brings them again. The engine's record says so
        // by itself; until it is read the row shows what is left.
        else if (done.Plan is { } rest && Jumbled) { (live, due) = (rest, done.Asked); before.Clear(); after.Clear(); }
        else if (!Jumbled && done.Part) (kept, due) = (done.Plan ?? kept, done.Asked);
        else if (Jumbled) { (last, live) = (live, Array.Empty<RowStep>()); before.Clear(); after.Clear(); }
        Edit();
        return Refusal = ran ? null : receipt.Outcome == CommandOutcome.Unknown ? SessionFeed.OutcomeUnknown : RowWords.Plain(receipt.Message) ?? SolveAction.NotNow;
    }

    // Every receipt of the session, in its order. Whatever changes the state of the puzzle, and is not the row's own act, drops the loose
    // step and what was pressed behind it.
    public void Take(CommandReceipt receipt)
    {
        SolveMoment? was = present, now = receipt.Moment;
        if (was == null || now == null || was.Opening != now.Opening) { Leave(); (present, revision) = (now, receipt.EngineRevision); Set(); return; }
        Flight? mine = flight is { } sent && sent.Is(receipt) ? sent : null;
        StepShadow? drawn = Shadow;
        bool moved = Place(was) != Place(now), crossed = was.Mode != now.Mode;
        // The views go to another picture of the puzzle, so the shadow has to stand in that one.
        if (receipt.EngineRevision != revision) { revision = receipt.EngineRevision; Edit(); if (loose != null && Steps.Count == 0 && mine == null) shadow = ShadowState.Waits; }
        present = now;
        if (crossed) { (live, last) = (Array.Empty<RowStep>(), null); before.Clear(); after.Clear(); }
        if (crossed || was.Workspace != now.Workspace || moved && SolveDraft.Fills(receipt)) phases.Due();
        if (mine != null)
        {
            flight = null; answered = Ended(mine, receipt, drawn);
            // The press of a job has its answer long ago.
            if (mine.Job != null && answered != null) host.Say(mine.Row, answered);
        }
        else if (receipt.Row == PreviewWords.BuildRow && !sending && picture is { Job: { } job } && receipt.Job == job) Built(receipt);
        else if (receipt.Row == PreviewWords.BuildRow && receipt.Job is { } late && orphans.Remove(late)) gone = receipt.Preview ?? gone;
        else if (moved)
        {
            bool gone = loose != null || making != null, pressed = waiting.Count > 0;
            waiting.Clear(); Unput(); Hide(); (making, due) = (null, null); Edit();
            if (gone || pressed) host.Tell(gone ? Gone : Pressed);
        }
        Set();
    }

    // Where the puzzle, its locks and their policy stand. A record that is written, a note or a pane, changes none of it.
    private static SolveMoment Place(SolveMoment at) => at with { Workspace = 0 };

    public void Close() { Leave(); present = null; Set(); }

    private void Leave()
    {
        phases.Forget(); waiting.Clear(); words.Clear(); before.Clear(); after.Clear(); places.Clear(); Unput();
        (kept, live, last) = (Array.Empty<RowStep>(), Array.Empty<RowStep>(), null);
        orphans.Clear(); (flight, picture, making, due, made, gone, answered, Refusal) = (null, null, null, null, null, null, null, null);
        Edit();
    }

    // Once a frame. adopted: the revision that the views drew. waits: a turn moves or a key is on its way, so nothing is read.
    public void Step(ulong adopted, bool waits)
    {
        var stood = (made, State, picture?.Stood, Refusal, Busy);
        if (made is { } done && adopted >= done.Revision) made = null;
        if (present != null)
        {
            Look();
            if (making is { Asked: var asked } && Awaited() is { } why) { Not(PreviewWords.CommitRow, why); due = asked; }
            if (!waits && !Jumbled && phases.Wants && flight == null) Fresh();
            Go();
        }
        Set(stood != (made, State, picture?.Stood, Refusal, Busy));
    }

    // ----- the row -----

    // The record as it stands now, read where it is due. Why it cannot be read, or null.
    private string? Fresh()
    {
        if (present == null) return SessionRows.NoSession;
        if (Jumbled) return null;
        if (phases.Wants)
        {
            phases.Step(host, present);
            if (phases.Wants) return SolveDraft.NotRead;
            IReadOnlyList<RowStep> old = kept; Read();
            if (flight == null && !Same(old, kept))
            {
                // The row changed under what was seen of it: the loose step, its picture, and a beginning that waits for its own.
                if (loose != null) host.Tell(Gone);
                Unput(); Hide();
                if (making is { First: not null }) { making = null; Not(PreviewWords.CommitRow, Other); }
            }
        }
        return phases.Shown == null ? phases.Untold?.Why ?? SolveDraft.NotRead : null;
    }

    private void Read()
    {
        List<RowStep> stood = Flat(kept).ToList();
        string round = kept is [{ Kind: RowStepKind.Bracket } old] ? old.Id : Id();
        places.Clear(); kept = Array.Empty<RowStep>(); Edit();
        if (phases.Shown is not { } draft) return;
        int at = 0;
        IReadOnlyList<RowStep>[] read = new[] { draft.Prepare, draft.Core, draft.Cleanup }.Select(phase => (IReadOnlyList<RowStep>)Parts(phase).Select(one =>
        {
            // A step keeps its id, and the name that its input gave it, as long as it stands.
            int same = stood.FindIndex(step => step.Kind == one.Step.Kind && (step.Word == one.Step.Word || step.Macro != null && step.Macro == one.Step.Macro && Inverted(step.Word) == Inverted(one.Step.Word)));
            RowStep step = one.Step with { Id = same < 0 ? Id() : stood[same].Id, Name = same < 0 || one.Place.Of == 0 ? one.Step.Name : stood[same].Name };
            if (same >= 0) stood.RemoveAt(same);
            places[step.Id] = one.Place;
            return step;
        }).ToArray()).ToArray();
        kept = Undone(draft.Prepare, draft.Cleanup) ? new[] { Bracket(round, read[0], read[1], read[2]) } : read.SelectMany(steps => steps).ToArray();

        IEnumerable<(RowStep Step, (int Part, int At, int Of, IReadOnlyList<int>? Letters) Place)> Parts(SolvePhase phase)
        {
            // It is one step that says how long it is.
            if (phase.Parts == null) yield return (new("", RowStepKind.Macro, phase.Record, (phase.Turns ?? 0).ToString("N0", CultureInfo.InvariantCulture) + " turns", (int)Math.Clamp(phase.Turns ?? 1, 1, int.MaxValue)), default);
            foreach (SolvePart part in phase.Parts ?? Array.Empty<SolvePart>())
            {
                int place = at++;
                if (part.Record is { } record)
                {
                    var told = host.Macro(record);
                    // The only one of its phase has the turns that the others leave.
                    long turns = told?.Turns ?? (phase.Turns ?? 1) - phase.Parts!.Sum(one => one.Letters?.Count ?? 0);
                    yield return (new("", RowStepKind.Macro, FormattableString.Invariant($"{{\"record\":{JsonSerializer.Serialize(record)},\"version\":{part.Version}}}") + (part.Inverse ? Inverse : ""),
                        (told?.Name ?? record.Split('/')[^1]) + (part.Inverse ? Inverted_ : ""), (int)Math.Clamp(turns, 1, int.MaxValue)) { Macro = record }, (place, 0, 1, null));
                }
                else if (StepTurns.Turn(part.Letters!) is var (cap, item)) yield return (StepTurns.Of(cap, item), (place, 0, 1, part.Letters));
                // Several turns that were written as one word: each is a step.
                else for (int n = 0; n < part.Letters!.Count; n++) yield return (StepTurns.Of(Single(part.Letters[n]).Cap, Single(part.Letters[n]).Item), (place, n, part.Letters.Count, new[] { part.Letters[n] }));
            }
        }
    }

    // Whether "back" is what undoes "there", part by part from the last to the first, as the engine writes it (cleanup_of in solving.rs).
    private static bool Undone(SolvePhase there, SolvePhase back) => there.Parts is { Count: > 0 } parts && back.Parts is { } others && others.Count == parts.Count
        && parts.Reverse().Zip(others).All(pair => pair.First.Letters is { } letters ? pair.Second.Letters is { } undone && StepTurns.Back(letters).SequenceEqual(undone)
            : (pair.First.Record, pair.First.Version, !pair.First.Inverse) == (pair.Second.Record, pair.Second.Version, pair.Second.Inverse));

    private static RowStep Bracket(string id, IReadOnlyList<RowStep> there, IReadOnlyList<RowStep> act, IReadOnlyList<RowStep> back) =>
        new(id, RowStepKind.Bracket, "", "There, act, back", there.Concat(act).Concat(back).Sum(step => step.Turns)) { There = there, Act = act, Back = back };

    // What undoes a step, as the bracket shows it until the engine's own record is read.
    private const string Inverted_ = " inverted";
    private RowStep Undoing(RowStep step)
    {
        if (step.Kind == RowStepKind.Turn) return StepTurns.Read(step.Word, true) is var (cap, item) ? StepTurns.Of(cap, StepTurns.Undoes(item)) with { Id = Id() } : step;
        return step with { Id = Id(), Word = Inverted(step.Word) ? Plain(step.Word) : step.Word + Inverse, Name = step.Name.EndsWith(Inverted_, StringComparison.Ordinal) ? step.Name[..^Inverted_.Length] : step.Name + Inverted_ };
    }

    private static (IReadOnlyList<RowStep> There, IReadOnlyList<RowStep> Act) Shape(IReadOnlyList<RowStep> row) => row is [{ Kind: RowStepKind.Bracket } round] ? (round.There, round.Act) : (Array.Empty<RowStep>(), row);
    // The steps one by one, in the order in which they are made.
    private static IReadOnlyList<RowStep> Flat(IReadOnlyList<RowStep> row) => row.SelectMany(step => step.Kind == RowStepKind.Bracket ? step.There.Concat(step.Act).Concat(step.Back) : new[] { step }).ToArray();
    private static bool Same(IReadOnlyList<RowStep> one, IReadOnlyList<RowStep> other) => Flat(one).Select(step => step.Id).SequenceEqual(Flat(other).Select(step => step.Id));

    // The turns of a step as letters, as they stand in the record, and as items of the menu. A macro's were read before (Word).
    private IReadOnlyList<int> Letters(RowStep step) => step.Kind == RowStepKind.Macro ? Inverted(step.Word) ? StepTurns.Back(words[Plain(step.Word)]).ToArray() : words[step.Word]
        : places.TryGetValue(step.Id, out var stands) && stands.Letters is { } letters ? letters : StepTurns.Read(step.Word, false) is var (cap, item) ? StepTurns.Letters(cap, item)! : Array.Empty<int>();
    private IEnumerable<(int Cap, int Item)> Items(RowStep step) => step.Kind == RowStepKind.Macro ? Letters(step).Select(Single) : new[] { StepTurns.Read(step.Word, true)!.Value };
    // One letter alone is one turn, of any cap.
    private static (int Cap, int Item) Single(int letter) => StepTurns.Turn(new[] { letter })!.Value;

    private string Id() => "s" + (++ids).ToString(CultureInfo.InvariantCulture);

    // The row changed: a new edition, which a picture or a check that comes late does not have.
    private void Edit() => edition++;

    // Says it once for a press or a frame, when its last act is done. also: something else of it is to be shown.
    private void Set(bool also = false)
    {
        if (going) return;
        bool other = Row.Edition != edition || Row.Revision != revision;
        if (other) Row = new(revision, edition, Steps, loose);
        if (other || also) Raise();
    }

    private void Raise() => Safe.Raise(Changed);
}
