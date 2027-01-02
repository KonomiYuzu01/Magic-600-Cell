using System;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The round of the ADR changes, P4 (ADR-D01.78): the part `handover`, the sheet after a finished orbit (HandOver has the rules). Four lines, their
// ticks, and the presses below them. Space ticks and goes on, Enter takes over, L locks the finished orbit, and Escape leaves the sheet.
public sealed partial class HandOverView : VBoxContainer, IPartControl
{
    private static readonly string[] Own = ["Space", "Enter", "Kp Enter", "L", .. PlanFields.Keys];
    private readonly HandOver hand; private readonly Func<TokenSet> tokens; private readonly PartLines lines; private readonly PlanAsk asks; private readonly PlanFields fields;
    private readonly Label head; private readonly HFlowContainer presses = new() { Name = "HandPresses" }; private readonly Button take, holds, map, change; private readonly ScrollContainer room;
    private bool on, due = true, takes;

    public HandOverView(HandOver hand, OrbitPlan plan, IPlanPicks picks, Func<TokenSet> tokens)
    {
        (this.hand, this.tokens, Name, SizeFlagsVertical) = (hand, tokens, "HandOver", SizeFlags.ExpandFill);
        head = ChromeWidgets.Text("", "AccentLabel", true); head.Name = "HandHead"; AddChild(head);
        lines = new PartLines(Parts.Handover, "Hand", tokens, key => Own.Contains(key)); AddChild(lines.Scroll); lines.Scroll.SizeFlagsStretchRatio = 2;
        lines.Pressed += (row, act) => { if (act == HandOver.TickAct) hand.Tick(row.Key); }; lines.Key += Keyed;
        AddChild(asks = new PlanAsk(Parts.Handover, "HandAsk", tokens));
        room = new ScrollContainer { Name = "HandChange", HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled, SizeFlagsVertical = SizeFlags.ExpandFill, Visible = false, FollowFocus = true }; AddChild(room);
        room.AddChild(fields = new PlanFields(plan, picks, Parts.Handover, "Hand", tokens)); fields.Left += Take;
        AddChild(presses);
        Button Made(string name, string words, string tip, Action press, bool toggle = false) { var button = new OwnedButton(name, words, tip, toggle); button.Pressed += press; presses.AddChild(button); return button; }
        take = Made("HandTake", HandOver.TakeOver, "Takes over what is ticked, in one step that Back takes back (Enter)", hand.Take);
        holds = Made("HandLock", HandOver.LockOrbit, "Locks the finished orbit, and nothing else (L)", hand.Lock);
        map = Made("HandMap", PlanWords.MapTitle, "Your own order of the orbits", () => Map?.Invoke());
        change = Made("HandEdit", "Change", "Change what your plan says for this orbit", () => Refresh(), true);
        Made("HandNever", HandOver.NoMore, "No sheet comes after a finished orbit any more. The page of an orbit on the map turns it on again", hand.Never);
        hand.Changed += Tell; PartStyles.Changed += Dress; Dress();
    }

    public override void _Notification(int what) { if (what == NotificationPredelete) { hand.Changed -= Tell; PartStyles.Changed -= Dress; } }

    public event Action? Map;
    public Control Body => this;
    public string Id => Parts.Handover;
    public string Title => "Orbit done";
    public bool Filled => hand.Open;
    public PartNeed Need { get; } = new(SolveKind.OrbitFinished, "What your plan says for the next orbit stands here");
    public bool MayLeave => false;
    public event Action? Changed;
    public string? Settle() => null;
    public void Leave() { }
    public bool Home() => true;
    public bool On => on;
    public void Shown(bool now) { on = now; if (on && due) Refresh(); }

    public void Take() { takes = true; Refresh(); }
    private bool filled;

    private void Dress() { if (!IsInstanceValid(this)) return; AddThemeConstantOverride("separation", PartStyles.Stands ? PartStyles.Now.Of(Parts.Handover).Gap : tokens().Px("space.1")); Tell(); }
    private void Tell()
    {
        if (!IsInstanceValid(this)) return;
        if (!hand.Open) change.SetPressedNoSignal(false);
        due = true; if (on) Refresh();
        if (filled == hand.Open) return;
        filled = hand.Open; Safe.Raise(Changed);
    }

    public void Refresh()
    {
        if (!IsInstanceValid(this)) return;
        due = false; head.Text = head.TooltipText = hand.Title; lines.Show(hand.Rows());
        bool some = hand.Open && !hand.Empty && hand.Next != null, edits = some && change.ButtonPressed;
        (take.Visible, change.Visible, room.Visible) = (some, some, edits); lines.Scroll.SizeFlagsStretchRatio = edits ? .7f : 2; take.Disabled = !hand.Ticked(HandOver.OrbitKey); holds.Disabled = hand.Locked;
        fields.Show(edits ? hand.Next!.Orbit : null);
        asks.Show(hand.Question, hand.Question?.Words ?? "", HandOver.TakeOver, "Stay", hand.Answer, true);
        if (!takes || !lines.IsVisibleInTree()) return;
        takes = false;
        if (some) { lines.GrabFocus(); if (lines.Row == null) lines.Choose(HandOver.OrbitKey); } else map.GrabFocus();
    }

    private void Keyed(string key)
    {
        switch (key)
        {
            case "Space": if (lines.Chosen is { } row && hand.Tick(row) is { } to) lines.Choose(to); break;
            case "Enter" or "Kp Enter": hand.Take(); break;
            case "L": hand.Lock(); break;
            default: if (hand.Next == null) break; change.SetPressedNoSignal(true); Refresh(); fields.Key(key); break;
        }
    }
}
