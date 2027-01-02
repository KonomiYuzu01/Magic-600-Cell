using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The round of the ADR changes, P3: what stands in the time line and in the full list while the tree asks something, and the field in which the
// solver writes a name. Both parts have one; the question stands in the one where the solver acted last (TreeHand.At). A no is always there, and
// Escape is one.
public sealed partial class TreeAsk : VBoxContainer
{
    private readonly TreeHand hand; private readonly string part; private readonly Func<TokenSet> tokens;
    private readonly VBoxContainer asks = new() { Name = "TreeAsks", Visible = false }, fields = new() { Name = "TreeFields", Visible = false };
    private readonly HFlowContainer line = new() { Name = "TreeLine" };
    private readonly PlainField name = new() { Name = "TreeName", SizeFlagsHorizontal = SizeFlags.ExpandFill, CustomMinimumSize = new Vector2(120, 0), OwnWords = true, PlaceholderText = "name" };
    private readonly PlainField done = new() { Name = "TreeDone", SizeFlagsHorizontal = SizeFlags.ExpandFill, CustomMinimumSize = new Vector2(120, 0), OwnWords = true, PlaceholderText = "done when (may stay empty)", TooltipText = "In your own words: when this goal is done (Enter)" };
    private readonly Button enter = new OwnedButton("TreeEnter", "", "");
    private PressQuestion? question; private string? fieldOf; private bool writes; private string? note;
    private Control? takes, before;

    // What the older history asks beside the tree: the return to a marked place and a name that is taken (M/SolveHistory.cs). Null where the part has none.
    public Func<PressQuestion?>? More { get; set; }
    public Action<bool>? MoreAnswered { get; set; }
    // The keyboard goes back to this one.
    public Control? Home { get; set; }
    // Whether anything stands here now, and that this changed.
    public bool Stands => asks.Visible || fields.Visible;
    public event Action? Altered;

    public TreeAsk(TreeHand hand, string part, Func<TokenSet> tokens)
    {
        (this.hand, this.part, this.tokens) = (hand, part, tokens); Name = "TreeAsk"; SizeFlagsHorizontal = SizeFlags.ExpandFill;
        AddChild(asks); AddChild(fields); fields.AddChild(line); line.AddChild(name); line.AddChild(done); line.AddChild(enter);
        var close = new OwnedButton("TreeClose", "\u00d7", "Leave it (Esc)"); close.Pressed += () => Leave(); line.AddChild(close);
        foreach (PlainField field in new[] { name, done })
        {
            field.TextChanged += _ => { hand.Tree.Write(name.Text); hand.Tree.WriteDone(done.Text); };
            field.GuiInput += e => { NameFieldKeys.SubmitLater(field, e, _ => Enter()); if (e is InputEventKey { Pressed: true, Keycode: Key.Escape }) { field.AcceptEvent(); Leave(); } };
        }
        enter.Pressed += Enter;
    }

    private void Enter() { hand.Tree.Write(name.Text); hand.Tree.WriteDone(done.Text); hand.Tree.EnterField(); }

    // Escape, a press on no, or a field that is left: nothing of it goes anywhere.
    public bool Leave()
    {
        if (question != null) { Answer(null); return true; }
        if (!writes) return false;
        hand.Tree.LeaveField();
        return true;
    }

    private void Answer(int? which) { if (hand.Tree.Question != null) hand.Tree.Answer(which); else MoreAnswered?.Invoke(which == 0); }

    // What the tree asks now. It is made anew only for another question or another field.
    public void Tell()
    {
        bool mine = hand.At == part, was = Stands; PressQuestion? now = mine ? hand.Tree.Question ?? More?.Invoke() : null;
        // The older history makes the same question once more for each frame that showed it.
        if (now != question && !(now != null && question != null && now.Words == question.Words && now.Leave == question.Leave && !ReferenceEquals(now, hand.Tree.Question))) Ask(now);
        TreeField? field = mine && question == null ? hand.Tree.Field : null;
        if ((field != null) != writes || field?.Key != fieldOf || field != null && field.Key == null && hand.Tree.FieldNote != note) Write(field);
        if (was != Stands) { Altered?.Invoke(); }
    }

    private void Ask(PressQuestion? now)
    {
        bool held = Held(asks), first = question == null; question = now; SessionWidgets.Clear(asks); asks.Visible = now != null;
        if (now == null) { if (held) Back(); Altered?.Invoke(); return; }
        if (first) before = GetViewport()?.GuiGetFocusOwner();
        asks.AddChild(PartDress.Says(part, new(now.Words, PartCell.Plain, TextRole.Body), tokens()));
        var answers = new HFlowContainer(); asks.AddChild(answers);
        // The solver pressed for this, and a second Enter goes on: the yes has the keyboard. It counts only once its words were on the screen.
        for (int i = 0; i < now.Answers.Count; i++) { int which = i; var yes = new AnswerButton("TreeAnswer" + i, now.Answers[i], () => Answer(which), () => Answer(null)); answers.AddChild(yes); if (i == 0) takes = yes; }
        answers.AddChild(new AnswerButton("TreeLeave", now.Leave, () => Answer(null), () => Answer(null)));
        Altered?.Invoke();
    }

    private void Write(TreeField? field)
    {
        bool held = Held(fields), first = !writes; (writes, fieldOf, note) = (field != null, field?.Key, hand.Tree.FieldNote); fields.Visible = writes;
        foreach (Node old in fields.GetChildren()) if (old != line) { fields.RemoveChild(old); old.QueueFree(); }
        if (field == null) { if (held) Back(); Altered?.Invoke(); return; }
        if (first) before = GetViewport()?.GuiGetFocusOwner();
        bool goal = field.Key == null; done.Visible = goal; (enter.Text, enter.TooltipText) = goal ? ("Begin", "Begins the goal at the next step (Enter)") : ("Name", "Gives this name (Enter)");
        name.TooltipText = goal ? "What you are going to do, in your own words (Enter)" : "The name (Enter). An empty one takes it away from a line or a stretch";
        if (first || !held) { name.Text = field.Text; done.Text = field.Done; }
        if (note is { } says) fields.AddChild(PartDress.Says(part, new(says, PartCell.Dim, TextRole.Hint), tokens()));
        takes = name; Altered?.Invoke();
    }

    private bool Held(Control of) => GetViewport()?.GuiGetFocusOwner() is { } owner && of.IsAncestorOf(owner);

    private void Back()
    {
        Control? to = before is { } was && IsInstanceValid(was) && !IsAncestorOf(was) ? was : Home; before = null;
        Callable.From(() => { if (to != null && IsInstanceValid(to) && to.IsVisibleInTree() && to.FocusMode is FocusModeEnum.All or FocusModeEnum.Click) to.GrabFocus(); }).CallDeferred();
    }

    // Once a step: what takes the keyboard may still be on its way to the screen.
    public void Step()
    {
        if (takes is not { } one || !IsInstanceValid(one)) { takes = null; return; }
        if (!one.IsVisibleInTree()) return;
        takes = null; one.GrabFocus();
        if (one == name) { name.Edit(); name.SelectAll(); }
    }

    public void Dress() { PressQuestion? had = question; question = null; if (had != null) Ask(had); }
}

// The menu of what can be done with the chosen step, goal, line or stretch. One that cannot be done now stands there with its reason.
public sealed partial class TreeMenu : PopupMenu
{
    private readonly TreeHand hand; private readonly List<string> ids = new();
    public TreeMenu(TreeHand hand) { this.hand = hand; Name = "TreeMenu"; IndexPressed += index => { if (index >= 0 && index < ids.Count) hand.Do(ids[(int)index]); }; }

    public IReadOnlyList<string> Ids => ids;
    public bool Fill()
    {
        Clear(); ids.Clear();
        foreach (TreeDeed deed in hand.Deeds())
        {
            AddItem(deed.Key == null ? deed.Word : $"{deed.Word}   {deed.Key}"); ids.Add(deed.Id); int at = ItemCount - 1;
            SetItemTooltip(at, deed.Why is { } why ? RowGate.Prefix + why : deed.Tip); SetItemDisabled(at, deed.Why != null);
        }
        return ids.Count > 0;
    }

    // at: a point of the screen.
    public void Open(Vector2 at) { if (!Fill()) return; Position = new Vector2I((int)at.X, (int)at.Y); Popup(); }
}
