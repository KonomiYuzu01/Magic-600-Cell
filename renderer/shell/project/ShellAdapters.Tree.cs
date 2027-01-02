using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using Godot;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>P3 (ADR-D01.15, .16 and .72, revision 7): the time line and the full list of the open solve in the window. Both draw
/// <see cref="SolveTree"/> and act through <see cref="TreeHand"/>; here stands what they need of the rest of the window.</summary>
internal sealed partial class HistoryAdapter
{
    private TreeHand? _hand;
    private TimeLine? _line;
    private HistoryList? _list;
    // The events of the open solve, and the facts of it that the time line has already.
    private SolveEvents? _events;
    private SolveFacts? _facts;
    // The question for which a part was brought into sight, and how many steps more that is tried.
    private object? _brought;
    private int _brings;
    private const int Brings = 30;
    // What the outline in the views was sent for, and the step that the view of an earlier state was told.
    private bool[]? _outlined;
    private long? _told;
    private SolveRecord? _noted;
    private IReadOnlyList<LockTouch>? _held;

    private static bool Sees(Control? part) => part != null && GodotObject.IsInstanceValid(part) && part.IsVisibleInTree();

    public IPartControl? Line(ChromeFrame frame, CommandRegistry registry)
    {
        if (ShellChrome.SampleOn) return null;
        _history = new SolveHistory();
        Tree = new SolveTree(new TreeHost(this), Label(registry));
        _hand = new TreeHand(Tree, new TreeHost(this))
        {
            Clip = DisplayServer.ClipboardSet, Shelve = (word, letters) => ShellAdapters.Macros.Name(word, letters),
            Refers = (first, last) => ShellAdapters.Macros.Refer(first, last, UserEvent.Click("history")),
            Compares = entry => _seat?.Run(entry is null ? HistoryViews.CloseRow : HistoryViews.OpenRow, entry is { } step ? PastView.Argument(step) : null, UserEvent.Click("history")),
            Compared = () => ShellAdapters.Past.Compared, Places = () => _history.Marks, Runs = (row, argument) => _seat?.Run(row, argument, UserEvent.Click("history")),
            Writes = step => { ShellAdapters.Record.Choose(step); _seat?.Run(SolveRecord.Row, null, UserEvent.Click("history")); },
        };
        D02.ShellPreview.Goal = () => Tree is { Knows: true } tree ? tree.Open is { } open ? new OpenGoal(open.Name, open.Done, null) : null : null;
        _line = new TimeLine(_hand, () => frame.Tokens);
        _line.Lists += () => _seat?.Run(SolveHistory.OpenRow, null, UserEvent.Click("time line"));
        return _line;
    }

    public IPartControl? List(ChromeFrame frame, CommandRegistry registry) => ShellChrome.SampleOn || _hand is not { } hand ? null : _list = new HistoryList(hand, _history, () => frame.Tokens) { MacroOf = record => ShellAdapters.Macros.Macro(record) };

    private void Stand(AdapterSeat seat)
    {
        if (_line is { } line) seat.Frame.OnLook(line.Dress);
        if (_list is { } list) seat.Frame.OnLook(list.Dress);
        ShellAdapters.Lifecycle.Events.Begins(events => { if (_events is { } old) old.Happened -= Happened; (_events, _facts) = (events, null); events.Happened += Happened; });
        D02.ShellStyle.MovedNow = () => _hand?.Moved?.Stands;
    }

    private void Gone()
    {
        if (_seat is { } seat)
        {
            if (_line is { } line) seat.Frame.OffLook(line.Dress);
            if (_list is { } list) seat.Frame.OffLook(list.Dress);
        }
        if (_events is { } events) events.Happened -= Happened;
        Tree?.Close();
        _hand?.Close();
        D02.ShellStyle.MovedNow = null;
        D02.ShellPreview.Goal = null;
        (Tree, _hand, _line, _list, _events, _facts, _brought, _outlined, _told, _noted, _held) = (null, null, null, null, null, null, null, null, null, null, null);
    }

    private void Hear(CommandReceipt receipt)
    {
        if (receipt.Moment?.Opening != _hand?.Tree.Present?.Opening) _line?.Shape.Forget();
        Tree?.Take(receipt);
        _hand?.Take(receipt);
    }

    // Only the host's exact check of every label says that an orbit is finished.
    private void Happened(IReadOnlyList<SolveEvent> events) { foreach (var one in events) if (one is { Kind: SolveKind.OrbitFinished, Orbit: { } orbit, Order: { } entry }) _hand?.Finish(entry, orbit); }

    /// <summary>Once a step after the frame was drawn: at most one reading, and none while a turn moves or a key is on its way.</summary>
    private void StepTree(bool waits)
    {
        if (Tree is not { } tree || _hand is not { } hand || _seat is not { } seat) return;
        bool line = Sees(_line), list = Sees(_list);
        if (_events?.Facts is { } facts && !ReferenceEquals(facts, _facts)) { _facts = facts; foreach (SolveEarned one in facts.Earned) if (one is { Kind: SolveKind.OrbitFinished, Orbit: { } orbit }) hand.Finish(one.Entry, orbit); }
        // The words on the steps, as far as the record of the solve was read.
        if (ShellAdapters.Record.Told is var record && !ReferenceEquals(record, _noted)) { _noted = record; tree.Notes(record); }
        bool reads = tree.Reading;
        tree.Step(line || list, waits, GoalSeen?.Invoke() == true);
        if (!reads) hand.Step(line || list, waits, list, line);
        Asks(seat, tree, hand, line, list);
        _line?.Step();
        _list?.Step();
        // What holds the way to a step lights up as for a refused act.
        if (!ReferenceEquals(tree.Held, _held)) { if (tree.Held.Count > 0 || _held is { Count: > 0 }) ShellAdapters.Piece.Holds(tree.Held); _held = tree.Held; }
        if (!ReferenceEquals(hand.Moved?.Stands, _outlined)) { _outlined = hand.Moved?.Stands; D02.ShellStyle.Invalidate(); }
        // The view of an earlier state follows the choice, where it is open.
        if (TreeHand.StepOf(tree.Chosen) is { } chosen && chosen != _told) { _told = chosen; ShellAdapters.Past.SelectionChanged(chosen); }
    }

    // What asks is in sight: in the part where the solver acted last, or in the other one, or the first one is brought there.
    private void Asks(AdapterSeat seat, SolveTree tree, TreeHand hand, bool line, bool list)
    {
        object? asks = (object?)tree.Question ?? tree.Field;
        if (asks == null) { (_brought, _brings) = (null, 0); return; }
        bool there = hand.At == Parts.Timeline ? line : list;
        if (!ReferenceEquals(asks, _brought) && tree.Question != null || _brought == null) (_brought, _brings) = (asks, Brings);
        if (there || _brings <= 0) return;
        if (line || list) { hand.Comes(line ? Parts.Timeline : Parts.History); return; }
        if (_brings-- == Brings) seat.Frame.ShowPart(hand.At);
    }

    // ----- rows of the table that the two parts carry out -----

    private static bool OfTree(string command) => command is SolveTree.BeginRow or SolveTree.NameRow or SolveTree.EndRow or SolveTree.OpenRow or SolveTree.SelectRow or SolveTree.LineNameRow or SolveTree.TakeRow or SolveTree.DropRow
        or SolveTree.StretchRow or "view.journal.delta" or "history.dock.mode";

    public long? Leaves(long line) => Tree?.LineFor(SolveTree.LineKey(line))?.Leaves?.Step;
    public void GoTo(long step)
    {
        if (_seat is not { } seat || Tree is not { } tree) return;
        if (!Sees(_line) && !Sees(_list)) seat.Frame.ShowPart(Parts.History);
        _hand?.Comes(Sees(_line) && !Sees(_list) ? Parts.Timeline : Parts.History);
        tree.Go(step);
    }

    private void CarryTree(string command, string? argument)
    {
        if (_seat is not { } seat || Tree is not { } tree || _hand is not { } hand) return;
        string? text = string.IsNullOrWhiteSpace(argument) ? null : argument.Trim();
        long? number = long.TryParse(text?.Split('/', ':')[^1], NumberStyles.None, CultureInfo.InvariantCulture, out var given) ? given : null;
        long? line = number ?? tree.LineFor(tree.Chosen)?.Line ?? tree.HereLine;
        // Each says what it needs where nothing is chosen for it.
        void Needs(string what) => Say(seat, command, what);
        switch (command)
        {
            case SolveTree.BeginRow: if (text != null) tree.Begin(text); else tree.NewGoal(); break;
            case SolveTree.EndRow: tree.End(); break;
            case SolveTree.NameRow:
                string? goal = tree.Goals.FirstOrDefault(one => one.Key == tree.Chosen)?.Key ?? tree.Open?.Key;
                if (goal == null) Needs(TreeWords.NoneOpen); else if (text != null) tree.NameGoal(goal, text); else tree.Rename(goal);
                break;
            case SolveTree.OpenRow: if ((number ?? TreeHand.StepOf(tree.Chosen) ?? tree.Here) is { } at) tree.OpenLine(at); else Needs(SolveHistory.NeedsEntry); break;
            case SolveTree.SelectRow: if (number is { } to) GoTo(to); else if (tree.Chosen != null && hand.Deeds().Any(one => one.Id == TreeHand.Go)) hand.Do(TreeHand.Go); else Needs(SolveHistory.NeedsEntry); break;
            case SolveTree.LineNameRow: if (line is { } named) tree.Rename(SolveTree.LineKey(named)); break;
            case SolveTree.TakeRow: if (line is { } taken) tree.TakeLine(taken); break;
            case SolveTree.DropRow: if (line is { } dropped) tree.HideLine(dropped, tree.Lines.FirstOrDefault(one => one.Line == dropped) is not { Dropped: true }); break;
            case SolveTree.StretchRow: if (hand.Range != null) hand.MarkRange(); else Needs("choose its steps in the time line first, with Shift and an arrow or by a drag"); break;
            case "view.journal.delta" or "history.dock.mode":
                if (number is { } shown && tree.Reveal(shown) is { } why) { Needs(why); break; }
                seat.Frame.ShowPart(Parts.History);
                // In the turns of a step, or as the list of the steps alone.
                if (command == "history.dock.mode") { if ((TreeHand.StepOf(tree.Chosen) ?? tree.Here) is { } open and > 0) hand.Open(open, text != "list"); }
                break;
        }
    }
}
