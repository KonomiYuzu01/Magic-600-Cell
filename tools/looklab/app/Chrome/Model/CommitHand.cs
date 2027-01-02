using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

/// <summary>What the part `commit` reads of the host, and the one row that it sends there by itself. No reading changes anything.</summary>
public interface ICommitHost : ISolveReader
{
    /// <summary>m6h_preview_result of this preview, or null where it does not read yet.</summary>
    string? Result(ulong preview);
    /// <summary>The last look at this preview (m6h_preview_look), or null where the host tells none.</summary>
    CommitLook? Look(ulong preview);
    /// <summary>What a look is of besides its preview: the piece that was chosen last, and where the solve stands. Another one, and it is read again.</summary>
    object? LookOf { get; }
    /// <summary>The pieces of this orbit that the preview moves, by the host's mask.</summary>
    IReadOnlyList<int> Moved(ulong preview, int orbit);
    /// <summary>Where the host says that a piece stands and goes (EffectRows.Goes), or null where it tells no way.</summary>
    (int? From, int? To)? Goes(ulong preview, int piece);
    /// <summary>Sends `protection.policy.set` for the solver's yes. The answer is why it did not run, or null.</summary>
    string? Policy(string args, UserEvent asked);
}

/// <summary>The goal that is open, as the solver named it (ADR-D01.66, the Goal). Test: their own words for when it is done, or null. Told: what a
/// reading of that test said, or null where nobody ran one.</summary>
public sealed record OpenGoal(string Name, string? Test = null, GoalResult? Told = null);

// What the part `commit` says and does (ADR-D01.9, .12, .65 and .66). The button, Cancel and the slider are PreviewPair's, the chip is CommitCheck's, and the
// list of what the preview moves, with the last look before a commit over it, is opened and closed here. It chooses and proposes nothing, and it holds no
// commit back. The window follows the pair first and then calls Step; whatever changed, by a press or by the host, is told once at the end of a step.
public sealed class CommitHand
{
    public const string CommitRow = PreviewWords.CommitRow, MenuRow = WordCommit.Row, CancelRow = SolveMix.CancelRow, PolicyRow = SolveDraft.PolicyRow, ScopeRow = "view.effect.scope",
        OldRow = "operation.preview.commit", ModeRow = "view.cycle.mode", SelectRow = "view.cycle.select", PageRow = "view.cycle.page";

    private readonly ICommitHost host;
    // The preview that stands, by the opening it is of, and the one that the list was asked to open for.
    private (string Opening, ulong Id) of; private ulong listed;
    // What the solver did last with the list over previews of the row. Each step makes another one of those, and the list stays as it was left.
    private bool? chose;
    private (bool There, OpenGoal? Open) goal; private bool looked, due; private int asks;

    public CommitHand(PreviewPair pair, ICommitHost host)
    {
        (Pair, this.host) = (pair, host); of = (pair.Now.At.Opening, 0); Face = CommitFace.Of(pair, Keys);
        Check.Changed += () => due = true; Effects.Changed += () => due = true;
    }

    public PreviewPair Pair { get; }
    public CommitCheck Check { get; } = new();
    public EffectRows Effects { get; } = new();
    /// <summary>When the list opens by itself: its Setting is the solver's.</summary>
    public CheckList List { get; } = new();
    /// <summary>The goal that is open, or null for none. Without a source the part says nothing of goals.</summary>
    public Func<OpenGoal?>? Goal { get; set; }
    /// <summary>The keys of the commit, as the key map names them.</summary>
    public string Keys { get; set; } = "Enter";

    public CommitFace Face { get; private set; }
    /// <summary>The last look at the preview that stands, while the list is open; null also where the host tells none, and until it has told one.</summary>
    public CommitLook? Look { get; private set; }
    public bool Opens => List.Open && of.Id != 0;
    public IReadOnlyList<PartLine> Rows => Opens ? CommitRows.Of(Look, Effects, !looked) : [];
    public IReadOnlyList<PartCell> GoalWords => goal.There ? CommitRows.Goal(goal.Open) : [];
    /// <summary>The pieces of the cycle that both views show, or null for all that the preview moves. A closed list shows none.</summary>
    public IReadOnlyList<int>? Marked => Opens ? Effects.Marked : null;
    /// <summary>The part says something else than before.</summary>
    public event Action? Changed;

    /// <summary>One step of the window, after the pair has followed. now: where the solve stands, or null where none is open.</summary>
    public void Step(SolveMoment? now)
    {
        // A turn alone is what the button makes then, so nothing is told of the other word.
        HostWord? word = Pair.Committed || Pair.Aside ? null : Pair.Word; (string Opening, ulong Id) stands = (Pair.Now.At.Opening, word?.Facts.Id ?? 0); bool another = stands != of;
        if (stands.Opening != of.Opening) { List.Follow(null, 0); (listed, chose) = (0, null); }
        of = stands;
        // A reading ends the keys on their way, so it waits for them. What was said of the preview before is not said of this one meanwhile.
        Check.Follow(of.Id); bool reads = !Pair.Now.Keys;
        if (now == null || reads) Check.Step(host, now, of.Id, host.Result);
        if (Pair.Committed || word != null && !Pair.OfRow) chose = null;
        bool open = List.Open;
        // A beginning on its way to its commit takes the place of the whole: the list stays as it is under the hand.
        if (!Pair.Waits)
        {
            List.Follow(of.Id == 0 ? null : unchecked((int)of.Id), word?.Steps ?? 0);
            if (of.Id != 0 && of.Id != listed && chose is { } left && List.Open != left) List.Toggle();
            listed = of.Id;
        }
        Read(another, word, reads);
        if (Effects.Follows && reads) Effects.Step(piece => host.Goes(of.Id, piece));
        Shut();
        (bool, OpenGoal?) named = (Goal != null, Goal?.Invoke()); CommitFace face = CommitFace.Of(Pair, Keys);
        if (another || open != List.Open || named != goal || !face.Same(Face)) due = true;
        goal = named; if (!face.Same(Face)) Face = face;
        if (!due) return;
        due = false;
        Safe.Raise(Changed);
    }

    // The look is asked for once for each preview, and again when it is of another piece or another state; never while nobody sees it. One that does not
    // read is asked for again for as long as a preview is.
    private void Read(bool another, HostWord? word, bool reads)
    {
        CommitLook? was = Look; if (another || !List.Open) (Look, looked, asks) = (null, false, 0);
        if (Opens && reads && host.LookOf is var at && (!looked || List.Old(at)))
        {
            if (List.Old(at)) asks = 0; List.Took(at);
            Look = host.Look(of.Id); bool had = looked; looked = Look != null || ++asks >= PreviewPair.Tries; due |= looked || had;
        }
        if (another || !ReferenceEquals(was, Look)) Effects.Take(of.Opening, of.Id, EffectRows.Of(word, Look));
    }

    // ----- the list -----

    /// <summary>The button of the list.</summary>
    public void Toggle() { List.Toggle(); (chose, due) = (List.Open, true); Shut(); }
    // A closed list leaves no mark in the views that nothing explains.
    private void Shut() { if (!List.Open) while (Effects.Out()) { } }

    /// <summary>Esc while the list has the keyboard: from the cycle to its orbit, from the orbit to the list, and out of it. False where it is closed: then
    /// Esc is the preview's.</summary>
    public bool Out()
    {
        if (!Opens) return false;
        if (!Effects.Out()) Toggle();
        return true;
    }

    /// <summary>A press or Enter on a row of the list. The answer is why nothing was done, or null. It changes what the list and the views show, and no puzzle.</summary>
    public string? Do(PartLine row, string act)
    {
        string? why;
        if (act == CommitRows.OrbitAct && row.Of is int orbit)
        {
            if (Effects.Chosen?.Orbit == orbit) { while (Effects.Out()) { } why = null; }
            else why = Effects.Pick(Effects.Rows.ToList().FindIndex(one => one.Orbit == orbit), of => host.Moved(this.of.Id, of));
        }
        else if (act == CommitRows.CycleAct && row.Of is int cycle) why = Effects.Run(CycleRow.Select, Effects.Cycle == cycle ? "none" : (cycle + 1).ToString(System.Globalization.CultureInfo.InvariantCulture));
        else if (act.StartsWith(CommitRows.ShowAct, StringComparison.Ordinal)) why = Effects.Run(CycleRow.Mode, act[CommitRows.ShowAct.Length..]);
        else why = Effects.Run(CycleRow.Page, act);
        return Said(why);
    }

    // ----- the rows of the command table -----

    public static bool Handles(string row) => row is CommitRow or MenuRow or CancelRow or PolicyRow or ScopeRow or ModeRow or SelectRow or PageRow;

    /// <summary>Whether a button of the part keeps this key while it has the keyboard. One that is off lets it go on to the window, where Enter is the commit's.</summary>
    public static bool Presses(string key, bool on) => on && key is "Space" or "Enter" or "Kp Enter";

    /// <summary>Why the row does nothing now, or null.</summary>
    public string? Reason(string row, string? argument) => row switch
    {
        CommitRow or MenuRow => Pair.Waits ? null : Pair.Refusal,
        CancelRow => Face.Cancel != null ? null : !Pair.Holds ? RepairPreview.NoPreview : Pair.Committed ? HostPreview.Committed : WordCommit.Runs,
        PolicyRow => Check.Reason(argument),
        ScopeRow => argument is not (null or "body" or "complete") ? "nothing to do for " + argument : of.Id == 0 ? RepairPreview.NoPreview : null,
        _ => Effects.Reason(Of(row), argument),
    };
    private static CycleRow Of(string row) => row switch { ModeRow => CycleRow.Mode, SelectRow => CycleRow.Select, _ => CycleRow.Page };

    /// <summary>Runs the row for the solver's press; the answer is why nothing was done, or null. What the last press did not do stands in the part.</summary>
    public string? Run(string row, string? argument, UserEvent? asked)
    {
        if (row is CommitRow or MenuRow) return Pair.Commit(asked);
        if (row == CancelRow) return Pair.Cancel(asked);
        return Said(Reason(row, argument) ?? row switch
        {
            PolicyRow => asked == null ? RepairPreview.NeedsSolver : Check.Press(argument, args => host.Policy(args, asked)),
            ScopeRow => Opened(),
            _ => Effects.Run(Of(row), argument),
        });
    }
    private string? Opened() { if (!List.Open) Toggle(); return null; }
    private string? Said(string? why) { if (why != Pair.Why) Pair.Told(why); return why; }
}

/// <summary>The rows of the list in the part `commit`: the last look, and under it what the preview moves, orbit by orbit with the cycles of the one that is
/// open (EffectRows). Words and roles alone; nothing is ranked.</summary>
public static class CommitRows
{
    public const string OrbitAct = "orbit", CycleAct = "cycle", NextAct = "next", BackAct = "previous", ShowAct = "show:";
    private static readonly (CycleShows Shows, string Act, string Word, string Tip)[] Shows =
    [
        (CycleShows.Current, "current", "Now", "What stands on each place now"), (CycleShows.Operation, "operation", "Moves", "Where each piece goes"), (CycleShows.After, "after", "After", "What stands on each place afterwards"),
    ];

    public const string Reading = "The last look is being read";
    /// <summary>reads: the host has not told the look yet, and is asked again.</summary>
    public static IReadOnlyList<PartLine> Of(CommitLook? look, EffectRows effects, bool reads = false)
    {
        var rows = new List<PartLine>();
        void Note(string key, string? text, int step = 0) { if (text != null) rows.Add(new(key, [new(text, PartCell.Dim, TextRole.Hint)], step, Wraps: true)); }
        if (look == null) Note("look", reads ? Reading : CommitLook.NotTold);
        else
        {
            foreach (var ((role, piece, goes), i) in look.Pieces.Select((row, i) => (row, i))) rows.Add(new("piece/" + i, [new(role, PartCell.Dim, TextRole.Label), new(piece), new(goes, PartCell.Dim)], Wraps: true));
            Note("pieces", look.PieceNote);
            rows.Add(new("locks", [new(look.Locks, look.Touched ? PartCell.Warning : PartCell.Dim)], Wraps: true));
            Note("orbits", look.OrbitNote);
        }
        foreach (EffectRow row in effects.Rows)
        {
            string key = "orbit/" + row.Orbit; bool open = effects.Chosen?.Orbit == row.Orbit;
            rows.Add(new(key, [new(row.Line, row.Locked ? PartCell.Warning : PartCell.Plain)], Stop: true, Wraps: true, Act: OrbitAct, Tip: open ? "Close its cycles (Enter)" : "Show its cycles (Enter)", Of: row.Orbit));
            if (row.Home != null) rows.Add(new(key + "/home", [new(row.Home, PartCell.Dim, TextRole.Hint)], 1, Wraps: true, Act: OrbitAct, Of: row.Orbit));
            if (open) Cycles(rows, key, effects);
        }
        return rows;
    }

    private static void Cycles(List<PartLine> rows, string key, EffectRows effects)
    {
        if (effects.Follows || effects.Why != null) { rows.Add(new(key + "/why", [new(effects.Why ?? "Its pieces are being followed", PartCell.Dim, TextRole.Hint)], 1, Wraps: true)); return; }
        int first = effects.First, last = Math.Min(effects.Cycles.Count, first + EffectRows.Page);
        for (int i = first; i < last; i++)
        {
            bool shown = i == effects.Cycle; var cells = new List<PartCell> { new(effects.Line(i), shown ? PartCell.Press : PartCell.Plain) };
            if (shown) cells.Add(new("in the views", PartCell.Press, TextRole.Hint, End: true));
            rows.Add(new($"{key}/cycle/{i}", cells, 1, true, true, CycleAct, Tip: shown ? "Show the whole preview again (Enter)" : "Show this cycle alone in both views (Enter)", Of: i));
        }
        rows.Add(new(key + "/mode", Shows.Select(one => one.Shows == effects.Shows ? new PartCell(one.Word, Tip: one.Tip) : new PartCell(one.Word, PartCell.Press, Act: ShowAct + one.Act, Tip: one.Tip)).ToArray(), 1, true));
        if (effects.Cycles.Count <= EffectRows.Page) return;
        var more = new List<PartCell> { new(FormattableString.Invariant($"{first + 1} to {last} of {effects.Cycles.Count} cycles"), PartCell.Dim, TextRole.Hint) };
        if (first > 0) more.Add(new("Back", PartCell.Press, Act: BackAct, End: true));
        if (last < effects.Cycles.Count) more.Add(new("More", PartCell.Press, Act: NextAct, End: true));
        rows.Add(new(key + "/more", more, 1, true));
    }

    /// <summary>The goal in words alone (ADR-D01.66, the Goal). A test that nobody ran is unknown, and a goal without one has nothing that could be met.</summary>
    public static IReadOnlyList<PartCell> Goal(OpenGoal? goal)
    {
        if (goal == null) return [new("No goal is open", PartCell.Dim, TextRole.Hint)];
        GoalResult result = goal.Test == null ? GoalResult.Unset : goal.Told is GoalResult.Met or GoalResult.Unmet ? goal.Told.Value : GoalResult.Unknown;
        return [new("Goal: " + goal.Name), new((goal.Test == null ? "no test" : "done when " + goal.Test) + ": " + result.ToString().ToLowerInvariant(), result switch { GoalResult.Met => "severity.ok", GoalResult.Unmet => "state.goal_unmet", _ => PartCell.Dim }, TextRole.Hint)];
    }
}
