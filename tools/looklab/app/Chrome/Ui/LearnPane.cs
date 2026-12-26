using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

public sealed partial class LearnPane : PanelContainer
{
    private readonly LearnModel model;
    private readonly Func<TokenSet> tokens;
    private readonly Dictionary<string, Button> terms = new(StringComparer.Ordinal);
    private readonly Label title = new() { Name = "LearnTitle", ThemeTypeVariation = "TitleLabel", AutowrapMode = TextServer.AutowrapMode.WordSmart };
    private readonly Label levelName = new() { ThemeTypeVariation = "MicroLabel", AutowrapMode = TextServer.AutowrapMode.WordSmart };
    private readonly Label definition = new() { ThemeTypeVariation = "ContentLabel", AutowrapMode = TextServer.AutowrapMode.WordSmart };
    private readonly VBoxContainer links = new();
    private readonly ScrollContainer reading;
    private readonly HelpFigurePlate figure;
    // ADR-D01.77: the Learn layout is a surface the art line paints; its ground has a style of its own.
    private readonly HBoxContainer layout = new() { SizeFlagsHorizontal = SizeFlags.ExpandFill, SizeFlagsVertical = SizeFlags.ExpandFill };

    // ADR-D03's Learn ladder (E2; PV-1, PV-2), as a sequence diagram (E7; ADR-D03.45): a third column that holds one
    // node per level, placed by LearnDiagram and joined by the sequence's arrows, above the open card. A node carries
    // its card, Try and its two marks, each mark in a fixed place. A level discloses and never enables (the sequence's
    // rule R1): an arrow is drawn and gates nothing, the column changes no row's availability, and the palette offers
    // every command whatever is open here. A node's two controls take the keyboard focus.
    public const string CardRow = "learn.card.open", TryRow = "learn.level.try", TryLabel = "Try";
    /// <summary>
    /// A row a ladder control asks for (Open card or Try, with the level id), carried out by the host so the row's reason
    /// and echo apply. With no listener the card opens here and Try does nothing: Try needs the host's session.practice.
    /// </summary>
    public event Action<string, string?>? Command;
    private readonly Dictionary<string, (Button Card, Label Passed, Label Transferred)> ladderRows = new(StringComparer.Ordinal);
    private readonly Label cardTitle = new() { Name = "LearnCardTitle", ThemeTypeVariation = "HeadingLabel", AutowrapMode = TextServer.AutowrapMode.WordSmart };
    private readonly Label cardText = new() { Name = "LearnCard", ThemeTypeVariation = "ContentLabel", AutowrapMode = TextServer.AutowrapMode.WordSmart };
    private readonly Label cardKeys = new() { Name = "LearnCardKeys", ThemeTypeVariation = "MicroLabel", AutowrapMode = TextServer.AutowrapMode.WordSmart };
    private readonly Label fixtureTask = new() { Name = "LearnFixtureTask", ThemeTypeVariation = "ContentLabel", AutowrapMode = TextServer.AutowrapMode.WordSmart };
    // ADR-D03.35 (E8; T5-Q3 (1); D03-L-05): what the open level's reward is reads on its card, in place. The surface
    // is a container with no drawing of its own; its meta "slot" names the slot the learning sequence proposes
    // (reward.unlock.first_insertion, reward.unlock.first_block or moment.whole_puzzle), which the art line paints
    // once the slot is accepted. With rewards off the surface keeps its place and hides its words (D03-L-05).
    private readonly MarginContainer reward = new() { Name = "LearnReward" };
    private readonly Label rewardText = new() { Name = "LearnRewardText", ThemeTypeVariation = "DimLabel", AutowrapMode = TextServer.AutowrapMode.WordSmart };
    private bool rewards = true;
    /// <summary>The switch of each occasion's mark, by the host's settings; without a host every one is drawn.</summary>
    public Func<string, bool>? Marks { get; set; }
    /// <summary>The reward switch (reward.set): off hides the reward's words and keeps its place.</summary>
    public bool Rewards
    {
        get => rewards;
        set { rewards = value; RefreshLadder(); }
    }
    /// <summary>The ladder this pane shows, or null when the build has none.</summary>
    public LearnLadder? Ladder => model.Ladder;

    public LearnPane(LearnModel model, Func<TokenSet> tokens)
    {
        Name = "LearnPane"; this.model = model; this.tokens = tokens; ThemeTypeVariation = "LearnGround"; AddChild(layout);
        var directory = Scroll(1); layout.AddChild(directory);
        var list = new VBoxContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill }; directory.AddChild(list);
        foreach (HelpLevel level in model.Levels)
        {
            Label heading = ChromeWidgets.Text(level.Name, "HeadingLabel");
            heading.AutowrapMode = TextServer.AutowrapMode.WordSmart; list.AddChild(heading);
            foreach (HelpTopic term in level.Terms)
            {
                Button button = TermButton(term.Id, term.Title, true);
                list.AddChild(button); terms.Add(term.Id, button);
            }
        }
        layout.AddChild(new VSeparator());
        reading = Scroll(2); layout.AddChild(reading);
        var content = new VBoxContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill }; reading.AddChild(content);
        content.AddChild(title); content.AddChild(levelName); content.AddChild(definition);
        figure = new HelpFigurePlate(tokens); content.AddChild(figure); content.AddChild(links);
        if (model.Ladder is { } ladder) AddLadder(ladder);
        Refresh();
    }

    private void AddLadder(LearnLadder ladder)
    {
        layout.AddChild(new VSeparator());
        ScrollContainer column = Scroll(2); column.Name = "LearnLadder"; column.FollowFocus = true; layout.AddChild(column);
        var rows = new VBoxContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill }; column.AddChild(rows);
        // The diagram is wider than the column, so it scrolls sideways and follows the keyboard focus: a node the
        // keyboard reaches comes into view. It keeps its place above the open card's words.
        var across = new ScrollContainer
        {
            Name = "LearnDiagramScroll", VerticalScrollMode = ScrollContainer.ScrollMode.Disabled, FollowFocus = true,
            SizeFlagsHorizontal = SizeFlags.ExpandFill,
        };
        var diagram = new LearnDiagramLayout(ladder.Diagram, tokens) { Name = "LearnDiagram" };
        across.AddChild(diagram); rows.AddChild(across);
        reward.AddChild(rewardText);
        rows.AddChild(cardTitle); rows.AddChild(cardText); rows.AddChild(cardKeys); rows.AddChild(reward); rows.AddChild(fixtureTask);
        foreach (LearnLevel level in ladder.Levels)
        {
            string id = level.Id;
            // ADR-D01.77: the node's box is a surface the art line paints; here it is a plain box.
            var box = new PanelContainer { Name = "LearnNode" + level.Id, ThemeTypeVariation = "Chip" };
            var lines = new VBoxContainer(); box.AddChild(lines);
            var row = new HBoxContainer { Name = "LearnLevel" + level.Id };
            // The tooltip repeats the clipped name, never the card: a dump reads a button's tooltip as a line (D1), and
            // the card's words show only once it is asked for.
            string name = level.Id + " " + level.Name;
            Button card = new OwnedButton("LearnCard" + level.Id, name, name, true);
            card.Alignment = HorizontalAlignment.Left; card.ClipText = true; card.SizeFlagsHorizontal = SizeFlags.ExpandFill;
            card.Pressed += () => { if (Command != null) Command(CardRow, id); else OpenCard(id); };
            Button tryIt = new OwnedButton("LearnTry" + level.Id, TryLabel, TryLabel);
            tryIt.Pressed += () => Command?.Invoke(TryRow, id);
            row.AddChild(card); row.AddChild(tryIt); lines.AddChild(row);
            // The two marks: each keeps its half of the line, whatever it reads.
            var marks = new HBoxContainer { Name = "LearnMarks" + level.Id };
            Label passed = ChromeWidgets.Text("", "MicroLabel"), transferred = ChromeWidgets.Text("", "MicroLabel");
            passed.SizeFlagsHorizontal = transferred.SizeFlagsHorizontal = SizeFlags.ExpandFill;
            marks.AddChild(passed); marks.AddChild(transferred); lines.AddChild(marks);
            // A step of the language path has no node here: the node of the level that comes after it names it.
            if (ladder.Diagram.Outside(id) is { Count: > 0 } steps)
                lines.AddChild(ChromeWidgets.Text("after " + string.Join(", ", steps) + " (language path)", "MicroLabel"));
            diagram.Add(id, box);
            ladderRows.Add(id, (card, passed, transferred));
        }
        ladder.Changed += RefreshLadder;
        TreeExiting += () => ladder.Changed -= RefreshLadder;
    }

    /// <summary>
    /// Opens a level's card in the ladder (learn.card.open); answers false with no ladder or no such level. The node
    /// then takes the keyboard focus once the pane shows, so the keyboard reaches every node from the palette: Tab and
    /// the arrow keys move between the nodes' controls from there.
    /// </summary>
    public bool OpenCard(string id)
    {
        if (model.Ladder is not { } ladder || !ladder.Select(id)) return false;
        Callable.From(() => { if (IsInstanceValid(this)) FocusNode(id); }).CallDeferred();
        return true;
    }

    /// <summary>Gives a level's node the keyboard focus now; answers false when the node is not shown.</summary>
    public bool FocusNode(string id)
    {
        if (!ladderRows.TryGetValue(id, out var node) || !node.Card.IsVisibleInTree()) return false;
        node.Card.GrabFocus();
        return true;
    }

    private void RefreshLadder()
    {
        if (model.Ladder is not { } ladder) return;
        foreach (var (id, (card, passed, transferred)) in ladderRows)
        {
            card.SetPressedNoSignal(id == ladder.Selected?.Id);
            (passed.Text, transferred.Text) = ladder.FixedMarks(id);
        }
        LearnLevel? open = ladder.Selected;
        cardTitle.Text = open == null ? "" : open.Id + " " + open.Name;
        cardText.Text = open?.Card ?? "";
        cardKeys.Text = open == null ? "" : string.Join(" · ", open.Keys);
        fixtureTask.Text = open != null && ladder.OpenFixture is { } fixture && fixture.Level == open.Id ? fixture.Task ?? "" : "";
        foreach (Label label in new[] { cardTitle, cardText, cardKeys, fixtureTask }) label.Visible = label.Text.Length > 0;
        string? line = open == null ? null : ladder.RewardLine(open.Id);
        reward.Visible = line != null;
        reward.SetMeta("slot", open?.Reward?.Slot ?? "");
        rewardText.Text = line ?? "";
        rewardText.Modulate = rewardText.Modulate with { A = Rewards && (open?.Reward is not { } its || Marks?.Invoke(Occasions.Of(its.Slot)) != false) ? 1 : 0 };
    }

    private static ScrollContainer Scroll(float ratio) => new()
    {
        HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled,
        SizeFlagsHorizontal = SizeFlags.ExpandFill, SizeFlagsStretchRatio = ratio,
    };

    private Button TermButton(string id, string text, bool toggle = false)
    {
        Button button = ChromeWidgets.Tool(text, text, toggle);
        button.Alignment = HorizontalAlignment.Left; button.ClipText = true;
        button.Pressed += () => Select(id);
        return button;
    }

    public bool Select(string id)
    {
        if (!model.Select(id)) return false;
        Refresh(); reading.ScrollVertical = 0;
        return true;
    }

    private void Refresh()
    {
        RefreshLadder();
        HelpReading? current = model.Selected;
        foreach (var (id, button) in terms) button.SetPressedNoSignal(id == current?.Topic.Id);
        title.Text = current?.Topic.Title ?? LearnModel.ChooseTerm;
        levelName.Text = model.LevelName; levelName.Visible = levelName.Text.Length > 0;
        definition.Text = current?.Body ?? ""; definition.Visible = definition.Text.Length > 0;
        HelpFigure? plate = model.Figure;
        figure.Show(plate, plate?.Caption ?? current?.FigureLine ?? "");
        foreach (Node child in links.GetChildren()) { links.RemoveChild(child); child.QueueFree(); }
        if (current != null)
            foreach (string id in current.Topic.LinkedTermIds.Distinct()) links.AddChild(TermButton(id, terms[id].Text));
    }
}

// ADR-D03.45 (E7; T5-Q1 (2); D03-L-03): the ladder's sequence diagram. Each node is a child, placed in its column and
// row (LearnDiagram); every cell has one size, the widest and the tallest node's. The arrows are plain lines with a
// head, drawn under the nodes in the room between two columns. The plates and the drawing are the art line's: the
// node's box and this control's drawing are the hooks.
internal sealed partial class LearnDiagramLayout : Container
{
    private readonly LearnDiagram diagram;
    private readonly Func<TokenSet> tokens;
    private readonly Dictionary<string, Control> nodes = new(StringComparer.Ordinal);

    internal LearnDiagramLayout(LearnDiagram diagram, Func<TokenSet> tokens)
    {
        this.diagram = diagram; this.tokens = tokens; MouseFilter = MouseFilterEnum.Pass;
    }

    internal void Add(string level, Control node) { nodes.Add(level, node); AddChild(node); }

    // A node is at least nine rows wide, so a level's name reads without its card open.
    private Vector2 Cell()
    {
        var cell = new Vector2(9 * tokens().Px("row.height"), 0);
        foreach (Control node in nodes.Values)
        {
            Vector2 min = node.GetCombinedMinimumSize();
            cell = new Vector2(Math.Max(cell.X, min.X), Math.Max(cell.Y, min.Y));
        }
        return cell;
    }

    // The room between two columns, which an arrow crosses, and between two rows.
    private Vector2 Gap() => new(2 * tokens().Px("row.height"), tokens().Px("row.height"));

    private Rect2 Place(LearnNode node, Vector2 cell, Vector2 gap) =>
        new(node.Column * (cell.X + gap.X), node.Row * (cell.Y + gap.Y), cell.X, cell.Y);

    public override Vector2 _GetMinimumSize()
    {
        Vector2 cell = Cell(), gap = Gap();
        return new Vector2(diagram.Columns * cell.X + Math.Max(0, diagram.Columns - 1) * gap.X,
            diagram.Rows * cell.Y + Math.Max(0, diagram.Rows - 1) * gap.Y);
    }

    public override void _Notification(int what)
    {
        if (what == NotificationThemeChanged) { UpdateMinimumSize(); QueueSort(); QueueRedraw(); return; }
        if (what != NotificationSortChildren) return;
        Vector2 cell = Cell(), gap = Gap();
        foreach (LearnNode node in diagram.Nodes)
            if (nodes.TryGetValue(node.Level, out Control? box)) FitChildInRect(box, Place(node, cell, gap));
        UpdateMinimumSize(); QueueRedraw();
    }

    public override void _Draw()
    {
        TokenSet t = tokens();
        Vector2 cell = Cell(), gap = Gap();
        Color ink = t.C("text.dim");
        float line = t.Px("border.width"), head = t.Px("space.2");
        foreach (LearnArrow arrow in diagram.Arrows)
        {
            if (diagram.Node(arrow.From) is not { } from || diagram.Node(arrow.To) is not { } to) continue;
            Rect2 a = Place(from, cell, gap), b = Place(to, cell, gap);
            Vector2 start = new(a.End.X, a.Position.Y + a.Size.Y / 2), end = new(b.Position.X, b.Position.Y + b.Size.Y / 2);
            DrawLine(start, end, ink, line, true);
            Vector2 back = (start - end).Normalized() * head, side = new Vector2(-back.Y, back.X) * .5f;
            DrawLine(end, end + back + side, ink, line, true);
            DrawLine(end, end + back - side, ink, line, true);
        }
    }
}
