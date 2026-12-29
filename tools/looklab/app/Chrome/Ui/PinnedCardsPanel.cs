using System;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

public sealed partial class PinnedCardsPanel : VBoxContainer
{
    public const string PanelId = "cards";
    private const string None = "No pinned cards. ", PinsCap = "Pin card (palette) pins the selection's cap; ", Follows = "Follow piece pins the Tracked piece.";
    private readonly PinnedCards model;
    private readonly Func<ICardReader> current;
    private readonly Func<TokenSet> tokens;
    // ADR-D03.34 (B11): a host asks for the head line: the count against the cap, the cap's two steps and Remove all.
    // The panel is built once in its constructor, before a host can ask, so asking builds it again.
    private bool capControls;
    public bool CapControls { get => capControls; set { if (capControls == value) return; capControls = value; Refresh(); } }

    public PinnedCardsPanel(PinnedCards model, Func<ICardReader> current, Func<TokenSet> tokens)
    {
        this.model = model; this.current = current; this.tokens = tokens; Name = "PinnedCards";
        model.Changed += Refresh;
        Refresh();
    }

    public void Refresh()
    {
        if (!IsInstanceValid(this)) return;
        SessionWidgets.Clear(this);
        if (CapControls) AddChild(Head());
        if (model.Reference is { } name) AddChild(Text("Reference: " + name, "HeadingLabel"));
        if (model.Cards.Count == 0)
        {
            Control empty = ChromeBody.PaneState("empty", None + PinsCap + Follows);
            Label words = empty.GetChild<VBoxContainer>(0).GetChild<HBoxContainer>(1).GetChild<Label>(0);
            words.AutowrapMode = TextServer.AutowrapMode.WordSmart;
            words.CustomMinimumSize = new Vector2(tokens().Px("row.height") * 5, 0);
            AddChild(empty);
            return;
        }

        ICardReader reader = current();
        for (int i = 0; i < model.Cards.Count; i++)
        {
            PinnedCard card = model.Cards[i];
            var body = new VBoxContainer { Name = "PinnedCard" + i };
            AddChild(body);
            var head = new HFlowContainer(); body.AddChild(head);
            head.AddChild(Text(card.Title, "HeadingLabel"));
            Button unpin = ChromeWidgets.Tool("Unpin", "Unpin " + card.Title + " (" + card.Id + ")");
            unpin.Name = "Unpin";
            unpin.Pressed += () => model.Unpin(card.Id);
            head.AddChild(unpin);

            var grid = new GridContainer { Columns = model.Reference == null ? 2 : 3 };
            body.AddChild(grid);
            foreach (CardRow row in model.Rows(card, reader))
            {
                grid.AddChild(Text(row.Label, "DimLabel"));
                grid.AddChild(Text(row.Current));
                if (row.Reference is not { } value) continue;
                Label reference = Text(value);
                if (row.Differs) reference.AddThemeColorOverride("font_color", tokens().C("accent.strong"));
                grid.AddChild(reference);
            }
            body.AddChild(new HSeparator());
        }
    }

    // ADR-D03.34 (B11): how many cards are pinned against the cap, one card fewer or more (1 to 8), and Remove all.
    private Control Head()
    {
        var head = new HFlowContainer { Name = "CardsHead" };
        Label count = Text(model.CountWords, "DimLabel"); count.Name = "CardsCount"; head.AddChild(count);
        Button fewer = ChromeWidgets.Tool("-", FormattableString.Invariant($"Allow one card fewer (down to {PinnedCards.MinCap})")); fewer.Name = "CardsFewer";
        fewer.Disabled = model.Cap <= PinnedCards.MinCap;
        fewer.Pressed += () => model.SetCap(model.Cap - 1); head.AddChild(fewer);
        Button more = ChromeWidgets.Tool("+", FormattableString.Invariant($"Allow one card more (up to {PinnedCards.MaxCap})")); more.Name = "CardsMore";
        more.Disabled = model.Cap >= PinnedCards.MaxCap;
        more.Pressed += () => model.SetCap(model.Cap + 1); head.AddChild(more);
        Button all = ChromeWidgets.Tool("Remove all", "Unpin every card; the reference state stays"); all.Name = "CardsRemoveAll";
        all.Disabled = model.Cards.Count == 0;
        all.Pressed += () => model.UnpinAll(); head.AddChild(all);
        return head;
    }

    private static Label Text(string text, string variation = "MicroLabel")
    {
        Label label = ChromeWidgets.Text(text, variation);
        label.AutowrapMode = TextServer.AutowrapMode.WordSmart;
        label.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        // F15 of run 1: in a narrow dock a word stood one letter to a line. A label has the room of its longest word.
        label.TreeEntered += () => label.CustomMinimumSize = new Vector2(Mathf.Ceil(text.Split(' ', '\n').Max(word =>
            label.GetThemeFont("font").GetStringSize(word, HorizontalAlignment.Left, -1, label.GetThemeFontSize("font_size")).X)), 0);
        return label;
    }
}
