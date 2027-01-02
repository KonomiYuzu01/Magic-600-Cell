using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The round of the ADR changes, P5 (ADR-D01.65, revision 7): the part `locks`. Its rows are LockRows and every act is LockLayers'. What is
// asked, typed or said stands below the list, so no row moves for it.
public sealed partial class LocksPanel : VBoxContainer, IPartControl
{
    private enum Typed { None, Name, Member, Group }
    private static readonly string[] Keys = { "Insert", "F2", "Delete", "Space", "G" };
    private readonly LockLayers locks; private readonly Func<TokenSet> tokens; private readonly Func<LockHolds> chosen; private readonly Func<(bool Places, IReadOnlyList<int> Members)> group;
    private readonly HFlowContainer head = new() { Name = "LocksHead" }; private readonly PartLines list;
    // The half of the part, at most, that stands below the list: the question, the typed line and what there is to say.
    private readonly ScrollContainer lower = new() { Name = "LocksLower", HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled, FollowFocus = true }; private readonly VBoxContainer below = new() { SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private readonly VBoxContainer asks = new() { Name = "LocksAsks", Visible = false }, says = new() { Name = "LocksSays" }; private readonly HBoxContainer line = new() { Name = "LocksLine", Visible = false };
    private readonly PlainField field = new() { Name = "LocksField", SizeFlagsHorizontal = SizeFlags.ExpandFill }; private readonly Button done = new OwnedButton("LocksDone", "", "");
    private (Typed What, string? Key) typed; private (string Text, LockHolds Of)? offered; private PressQuestion? question; private IReadOnlyList<PartCell> said = []; private Control? before;
    // What takes the keyboard as soon as it can be seen: the part may still be on its way to its seat.
    private Control? takes;
    private bool on, due = true, filled;

    // chosen: what the solver chose last, as a layer holds it. group: what a group is saved from.
    public LocksPanel(LockLayers locks, Func<TokenSet> tokens, Func<LockHolds> chosen, Func<(bool Places, IReadOnlyList<int> Members)> group)
    {
        (this.locks, this.tokens, this.chosen, this.group) = (locks, tokens, chosen, group); Name = "LocksPart"; SizeFlagsVertical = SizeFlags.ExpandFill;
        list = new PartLines(Parts.Locks, "Locks", tokens, key => Keys.Contains(key)) { Drags = row => row.Key == LockRows.NewAct || row.Of is LockOf { Layer: true, Member: null } };
        AddChild(head); AddChild(list.Scroll); AddChild(lower); lower.AddChild(below); below.AddChild(asks); below.AddChild(line); below.AddChild(says);
        line.AddChild(field); line.AddChild(done); var close = new OwnedButton("LocksClose", "\u00d7", "Leave it (Esc)"); close.Pressed += () => End(true); line.AddChild(close);
        field.GuiInput += e => { NameFieldKeys.SubmitLater(field, e, _ => Submit()); if (e is InputEventKey { Pressed: true, Keycode: Key.Escape }) { field.AcceptEvent(); End(true); } };
        done.Pressed += Submit;
        list.Pressed += Press; list.Key += Keyed; list.Dropped += (row, at) => Dropped?.Invoke((row.Of as LockOf)?.Key, at);
        below.MinimumSizeChanged += Fit; Resized += Fit;
        locks.Changed += Tell; PartStyles.Changed += Dress;
        Dress();
    }

    public override void _Notification(int what) { if (what == NotificationPredelete) { locks.Changed -= Tell; PartStyles.Changed -= Dress; } }
    private void Fit() { float high = Math.Min(below.GetCombinedMinimumSize().Y, Size.Y / 2); if (!Mathf.IsEqualApprox(lower.CustomMinimumSize.Y, high)) lower.CustomMinimumSize = new Vector2(0, high); }

    // A lock that was dragged out of the list and let go there: the layer's key, or null for a new one.
    public event Action<string?, Vector2>? Dropped;

    public Control Body => this;
    public string Id => Parts.Locks;
    public string Title => locks.Title;
    public bool Filled => locks.Filled || locks.Question != null || typed.What != Typed.None;
    public PartNeed Need { get; } = PartNeed.UntilReached("What is locked stands here");
    public bool MayLeave => false;
    public event Action? Changed;
    public string? Settle() => null;
    public void Leave() { }
    public bool Home() => true;
    public bool On => on;
    public void Shown(bool now) { on = now; if (on && due) Fill(); }

    // Once a step.
    public void Step()
    {
        if (takes is not { } one || !IsInstanceValid(one)) { takes = null; return; }
        if (!one.IsVisibleInTree()) return;
        takes = null; one.GrabFocus();
        if (one == field) { field.Edit(); field.SelectAll(); }
    }

    public void Dress()
    {
        if (!IsInstanceValid(this)) return;
        TokenSet t = tokens(); SessionWidgets.Clear(head);
        void Made(string name, string icon, string word, string tip, Action press)
        {
            var button = new OwnedButton(name, "", tip); ChromeIcons.Named(button, icon, t, t.Px("icon.small"), icon, word);
            button.Pressed += () => { t.ButtonNames.Use(icon); press(); }; head.AddChild(button);
        }
        Made("LocksAdd", "library.set.piece", "Add", "Put a piece, a place, a group or an orbit into the chosen layer (Enter)", Add);
        Made("LocksGroup", "library.set.position", "Save group", "Save the pieces of the open pages as a group, which a layer can hold (G)", Group);
        (question, said, due) = (null, [], true); SessionWidgets.Clear(asks); SessionWidgets.Clear(says); Tell();
    }

    private void Tell()
    {
        if (!IsInstanceValid(this)) return;
        due = true; if (on) Fill();
        if (filled == Filled) return;
        filled = Filled; Safe.Raise(Changed);
    }

    private void Fill()
    {
        due = false;
        // The layer that was being named or filled is gone, or another solve is open.
        if (typed.Key != null && locks.Rows().All(row => row.Key != typed.Key)) End(false);
        list.Show(LockRows.Of(locks)); Ask(); line.Visible = typed.What != Typed.None && question == null;
        IReadOnlyList<PartCell> now = LockRows.Below(locks);
        if (!now.SequenceEqual(said)) { said = now; SessionWidgets.Clear(says); foreach (PartCell cell in now) says.AddChild(PartDress.Says(Parts.Locks, cell, tokens())); }
        if (Chosen is { } layer && list.Row == null) list.Choose(layer);
    }
    private string? Chosen => (list.Row?.Of as LockOf)?.Key;

    // ----- the question -----

    private void Ask()
    {
        if (ReferenceEquals(question, locks.Question)) return;
        bool held = asks.GetViewport()?.GuiGetFocusOwner() is { } owner && asks.IsAncestorOf(owner); bool first = question == null;
        question = locks.Question; SessionWidgets.Clear(asks); asks.Visible = question != null;
        if (question is not { } ask) { if (held) Back(); return; }
        if (first) before = GetViewport()?.GuiGetFocusOwner();
        asks.AddChild(PartDress.Says(Parts.Locks, new(ask.Words, Type: TextRole.Body), tokens()));
        var answers = new HFlowContainer(); asks.AddChild(answers);
        // What leaves all as it is comes first and has the keyboard.
        var leave = new AnswerButton("LocksLeave", ask.Leave, () => Answer(null), () => Answer(null)); answers.AddChild(leave);
        for (int i = 0; i < ask.Answers.Count; i++) { int which = i; answers.AddChild(new AnswerButton("LocksAnswer" + i, ask.Answers[i], () => Answer(which), () => Answer(null))); }
        takes = leave;
    }

    private void Answer(int? which)
    {
        // The name that was typed went with the answer; without one it stands for another try.
        if (which != null && typed.What == Typed.Group) End(false);
        locks.Answer(which);
    }

    // The keyboard goes where it was before the part asked.
    private void Back()
    {
        Control? to = before; before = null;
        Callable.From(() => { if (to != null && IsInstanceValid(to) && to.IsVisibleInTree() && to.FocusMode != FocusModeEnum.None) to.GrabFocus(); else if (IsInstanceValid(list) && list.IsVisibleInTree()) list.GrabFocus(); }).CallDeferred();
    }

    // ----- the typed line -----

    private void Type(Typed what, string? key, string text, string place, string word, string tip)
    {
        typed = (what, key); field.Text = text; field.PlaceholderText = place; field.TooltipText = tip + " (Enter)"; (done.Text, done.TooltipText) = (word, tip); field.OwnWords = what != Typed.Member;
        Tell();
        takes = field;
    }

    // Another solve is open: what was being typed was for a layer, or with a piece, of the one before.
    public void Forget() => End(false);

    private void End(bool back)
    {
        if (typed.What == Typed.None) return;
        bool held = back || field.HasFocus() || done.HasFocus(); (typed, offered) = ((Typed.None, null), null); field.Clear(); line.Visible = false;
        if (held && list.IsVisibleInTree()) list.GrabFocus();
        Tell();
    }

    private void Submit()
    {
        string text = field.Text; var (what, key) = typed;
        bool went = what switch
        {
            Typed.Name => locks.Rename(key!, text),
            // The chosen piece or place goes in as what it is, also while the window reads the names.
            Typed.Member => offered is { } whole && whole.Text == text ? locks.Add(key!, whole.Of) : locks.AddNamed(key!, text),
            Typed.Group => locks.SaveGroup(text, group().Places, group().Members),
            _ => true,
        };
        if (went && typed == (what, key)) End(true);
    }

    // ----- the acts -----

    private void Press(PartLine row, string act)
    {
        if (act == LockRows.NewAct) { locks.New(chosen()); return; }
        if (row.Of is not LockOf of) return;
        switch (act)
        {
            case LockRows.SwitchAct: locks.Switch(of.Key); break;
            case LockRows.MembersAct: locks.Look(of.Key); break;
            case LockRows.OutAct when of.Member is { } member: locks.TakeOut(of.Key, member); break;
            case LockRows.AddAct: Add(); break;
        }
    }

    // A row of the table, on the layer of this name or on the one that is chosen here.
    public void Do(string row, string? name)
    {
        string? key = string.IsNullOrWhiteSpace(name) ? Chosen : locks.Rows().FirstOrDefault(one => one.Name == name.Trim())?.Key;
        if (row == LockLayers.SaveRow) locks.New(chosen(), string.IsNullOrWhiteSpace(name) ? null : name);
        else if (row == LockLayers.GroupRow) { if (string.IsNullOrWhiteSpace(name)) Group(); else locks.SaveGroup(name, group().Places, group().Members); }
        else if (key == null) locks.NoneChosen();
        else if (row == LockLayers.SwitchRow) locks.Switch(key);
        else locks.Remove(key);
    }

    private void Keyed(string key)
    {
        LockOf? of = list.Row?.Of as LockOf;
        switch (key)
        {
            case "Insert": locks.New(chosen()); break;
            case "G": Group(); break;
            case "Space" when of is { Member: null }: locks.Switch(of.Key); break;
            case "Delete" when of is { Member: { } member }: locks.TakeOut(of.Key, member); break;
            case "Delete" when of != null: locks.Remove(of.Key); break;
            // An orbit by itself has no name: the locks say so.
            case "F2" when of is { Layer: false }: locks.Rename(of.Key, ""); break;
            case "F2" when of != null && locks.Rows().FirstOrDefault(one => one.Key == of.Key) is { } row: Type(Typed.Name, of.Key, row.Name, "name", "Name", "The name of the layer"); break;
        }
    }

    private void Add()
    {
        if (list.Row?.Of is not LockOf { Layer: true } of) { locks.NoneChosen(); return; }
        LockHolds holds = chosen(); offered = holds.Count == 0 ? null : (holds.Words, holds);
        Type(Typed.Member, of.Key, offered?.Text ?? "", "O05, @place, piece, group", "Add", "What the layer holds too: an orbit, a place, a piece or a group by its name, with commas between");
    }

    private void Group()
    {
        var (places, members) = group();
        Type(Typed.Group, null, "", $"name for {SolveHistory.Counted(members.Count, places ? "place" : "piece")}", "Save", "The name of the group");
    }
}

// An answer to a question. The second press of a double click, which was meant for what stood there before, is none, and Escape leaves.
internal sealed partial class AnswerButton : Button, IOwnKeys
{
    private readonly Action leave;
    public AnswerButton(string name, string words, Action press, Action leave) { (Name, Text, ThemeTypeVariation, FocusMode, this.leave) = (name, words, ControlSlots.SmallKey, FocusModeEnum.All, leave); Pressed += press; }

    public override void _GuiInput(InputEvent @event)
    {
        if (@event is InputEventMouseButton { DoubleClick: true }) AcceptEvent();
        else if (@event is InputEventKey { Pressed: true, Keycode: Key.Escape }) { AcceptEvent(); leave(); }
    }
}
