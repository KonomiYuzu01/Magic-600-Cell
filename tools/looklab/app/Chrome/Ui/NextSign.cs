using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The round of the ADR changes, P5 (ADR-D01.63): Next at the end of the open solve's strip, apart from the relation: the piece that the solver
// keeps for afterwards, and its three acts. Only these fill it, move it or let it go. Of a host that has no Next it shows nothing.
public sealed partial class NextSign : VBoxContainer
{
    private readonly IStripNext next; private readonly Label words; private readonly Button go, clear; private readonly VBoxContainer asks = new() { Name = "NextAsks", Visible = false };
    private PressQuestion? question; private Control? before;

    public NextSign(IStripNext next, TokenSet t)
    {
        this.next = next; Name = "NextSign"; AddChild(new HSeparator());
        var line = new HBoxContainer(); AddChild(line);
        Label sign = ChromeWidgets.Text("", "DimLabel"); ChromeIcons.Apply(sign, "library.state", t.Px("icon.small")); sign.AddThemeColorOverride("font_color", t.C(StripGlyphs.Token("next"))); line.AddChild(sign);
        words = ChromeWidgets.Text("", "MicroLabel"); (words.Name, words.AutowrapMode, words.SizeFlagsHorizontal) = ("NextWords", TextServer.AutowrapMode.WordSmart, SizeFlags.ExpandFill); line.AddChild(words);
        var acts = new HFlowContainer { Name = "NextActs" }; AddChild(acts);
        Button Act(string name, string text, string tip, Action press) { var button = new OwnedButton(name, text, tip); button.Pressed += press; acts.AddChild(button); return button; }
        Act("NextKeep", "Keep", "Keep the chosen piece for afterwards, in place of the one before (Shift+N)", next.KeepNext);
        go = Act("NextGo", "Use", "The kept piece becomes the Target (N)", next.ActivateNext); clear = Act("NextClear", "Let go", "Keep no piece (Alt+N)", next.ClearNext);
        AddChild(asks); Refresh();
    }

    public void Refresh()
    {
        Visible = next.KeepsNext; words.Text = "Next: " + next.NextWords; go.Disabled = clear.Disabled = next.Next == null;
        if (ReferenceEquals(question, next.Question)) return;
        Control? owner = GetViewport()?.GuiGetFocusOwner(); bool held = owner != null && asks.IsAncestorOf(owner), first = question == null;
        question = next.Question; SessionWidgets.Clear(asks); asks.Visible = question != null;
        if (question is not { } ask)
        {
            Control? to = before; before = null;
            if (held) Callable.From(() => { if (to != null && IsInstanceValid(to) && to.IsVisibleInTree()) to.GrabFocus(); }).CallDeferred();
            return;
        }
        if (first) before = owner;
        Label says = ChromeWidgets.Text(ask.Words); (says.AutowrapMode, says.SizeFlagsHorizontal) = (TextServer.AutowrapMode.WordSmart, SizeFlags.ExpandFill); asks.AddChild(says);
        var line = new HFlowContainer(); asks.AddChild(line); var stay = new AnswerButton("NextStay", ask.Leave, () => next.AnswerNext(false), () => next.AnswerNext(false));
        line.AddChild(stay); line.AddChild(new AnswerButton("NextYes", ask.Answers[0], () => next.AnswerNext(true), () => next.AnswerNext(false)));
        Callable.From(() => { if (IsInstanceValid(stay) && stay.IsVisibleInTree()) stay.GrabFocus(); }).CallDeferred();
    }
}
