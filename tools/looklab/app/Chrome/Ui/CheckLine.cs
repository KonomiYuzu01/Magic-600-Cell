using System;
using Godot;

namespace Magic600.Chrome;

// The chip Net or Strict and the question before that is changed (ADR-D01.66), for the part `commit`. What it says is CommitCheck's; a press goes the way
// of every row. Until that part stands in the window, the steps show it below them.
public sealed partial class CheckLine : VBoxContainer
{
    private readonly CommitCheck check; private readonly Action<string?, UserEvent> press;
    private readonly PartButton chip = new("CommitPolicy", "", ""); private readonly VBoxContainer asks = new() { Name = "CommitPolicyAsks", Visible = false }; private readonly Func<TokenSet> tokens;
    private CheckMode? asked;

    // press: runs the row `protection.policy.set` with this argument.
    public CheckLine(CommitCheck check, Func<TokenSet> tokens, Action<string?, UserEvent> press)
    {
        (this.check, this.tokens, this.press, Name) = (check, tokens, press, "CommitPolicyLine"); chip.SizeFlagsHorizontal = SizeFlags.ShrinkBegin; AddChild(chip); AddChild(asks);
        chip.Pressed += () => Ask(null); check.Changed += Refresh; PartStyles.Changed += Dress; Refresh();
    }

    public override void _Notification(int what) { if (what == NotificationPredelete) { check.Changed -= Refresh; PartStyles.Changed -= Dress; } }
    private void Ask(string? argument) => press(argument, UserEvent.Click("commit"));
    private void Dress() { asked = null; Refresh(); }

    private void Refresh()
    {
        if (!IsInstanceValid(this)) return;
        chip.Visible = check.Chip != null;
        if (check.Chip is { } now)
        {
            (chip.Text, chip.TooltipText) = (CheckChipWords.Text(now), CheckChipWords.Tip(now) + " Press to change the mode (Space).");
            if (PartStyles.Stands) foreach (string state in new[] { "font_color", "font_focus_color" }) chip.AddThemeColorOverride(state, PartDress.Ink(Parts.Commit, CommitFace.Role(CheckChipWords.Colour(now))));
        }
        if (check.Asked == asked && asks.Visible == (asked != null)) return;
        // The keyboard is on the question where the chip had it, and on the chip again after the answer. A press with the mouse moves no keyboard.
        bool held = chip.HasFocus() && chip.ByKey || GetViewport()?.GuiGetFocusOwner() is { } owner && asks.IsAncestorOf(owner);
        asked = check.Asked; SessionWidgets.Clear(asks); asks.Visible = asked != null; Control to = chip;
        if (asked is { } mode)
        {
            asks.AddChild(PartDress.Says(Parts.Commit, new(check.Question!, Type: TextRole.Body), tokens())); var answers = new HFlowContainer(); asks.AddChild(answers);
            // What leaves all as it is comes first.
            void Stay() => Ask(SolveDraft.Stays);
            answers.AddChild(to = new AnswerButton("CommitPolicyStay", "Stay", Stay, Stay)); answers.AddChild(new AnswerButton("CommitPolicyYes", mode.ToString(), () => Ask(SolveDraft.Agrees + CommitCheck.Name(mode)), Stay));
        }
        if (held) Callable.From(() => { if (IsInstanceValid(to) && to.IsVisibleInTree()) to.GrabFocus(); }).CallDeferred();
    }
}

// A button of a part that takes the keys which press it and leaves every other one to the window, so that Esc and the arrows mean there what they mean
// everywhere. A press with the mouse leaves the keyboard with the views.
internal sealed partial class PartButton : Button, IKeepsKeys
{
    private bool mouse;
    public PartButton(string name, string text, string tip, string kind = "ToolButton")
    {
        (Name, Text, TooltipText, ThemeTypeVariation, FocusMode) = (name, text, tip, kind, FocusModeEnum.All);
        Pressed += () => { if (mouse) Callable.From(() => { if (IsInstanceValid(this) && HasFocus()) ReleaseFocus(); }).CallDeferred(); };
    }
    public bool ByKey => !mouse;
    public bool Keeps(string key) => key is "Space" or "Enter" or "Kp Enter";
    public override void _GuiInput(InputEvent input) { if (input is InputEventMouseButton { Pressed: true }) mouse = true; else if (input is InputEventKey { Pressed: true }) mouse = false; }
}
