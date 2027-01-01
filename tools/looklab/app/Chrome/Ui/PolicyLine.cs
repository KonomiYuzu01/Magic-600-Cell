using System;
using Godot;

namespace Magic600.Chrome;

// How a row of steps is judged, at its end or at every turn on the way (ADR-D01.12), and the question before that is changed. It stands
// below the steps until the part `commit` has it (P2).
public sealed partial class PolicyLine : VBoxContainer
{
    private readonly SolveDraft model; private readonly Func<TokenSet> tokens;
    private readonly Button chip = new() { Name = "StepsPolicy", ThemeTypeVariation = "ToolButton", SizeFlagsHorizontal = SizeFlags.ShrinkBegin }, yes = new() { Name = "StepsPolicyYes", ThemeTypeVariation = "ToolButton" }, no = new() { Name = "StepsPolicyNo", ThemeTypeVariation = "ToolButton" };
    private readonly HFlowContainer asks = new() { Name = "StepsPolicyAsks" }; private readonly Label words = ChromeWidgets.Text("");
    private DraftOffer? offer;
    public event Action<string, string?>? Command;

    public PolicyLine(SolveDraft model, Func<TokenSet> tokens)
    {
        (this.model, this.tokens) = (model, tokens); Name = "StepsPolicyLine"; words.AutowrapMode = TextServer.AutowrapMode.WordSmart;
        AddChild(chip); AddChild(words); AddChild(asks); asks.AddChild(yes); asks.AddChild(no);
        chip.Pressed += () => Safe.Raise(Command, SolveDraft.PolicyRow, null);
        yes.Pressed += () => { if (offer is { } of) Safe.Raise(Command, of.Row, of.Argument); };
        no.Pressed += () => { if (offer is { NoArgument: { } stay } of) Safe.Raise(Command, of.Row, stay); };
        Refresh();
    }

    public void Refresh()
    {
        if (!IsInstanceValid(this)) return;
        TokenSet t = tokens(); DraftView? now = model.View; offer = now?.Offer is { Row: SolveDraft.PolicyRow } asked ? asked : null;
        chip.Visible = now?.Check != null;
        if (now?.Check is { } check)
        {
            (chip.Text, chip.TooltipText) = (CheckChipWords.Text(check), CheckChipWords.Tip(check) + " Press to change the mode.");
            chip.AddThemeColorOverride("font_color", t.C(CheckChipWords.Colour(check)));
        }
        words.Visible = asks.Visible = offer != null; words.Text = offer?.Words ?? ""; yes.Text = offer?.Yes ?? ""; no.Text = offer?.No ?? ""; no.Visible = offer?.No != null;
    }
}
