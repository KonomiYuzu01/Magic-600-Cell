using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

public sealed partial class LearnPane : PanelContainer
{
    private readonly LearnModel model;
    private readonly Dictionary<string, Button> terms = new(StringComparer.Ordinal);
    private readonly Label title = new() { Name = "LearnTitle", ThemeTypeVariation = "TitleLabel", AutowrapMode = TextServer.AutowrapMode.WordSmart };
    private readonly Label levelName = new() { ThemeTypeVariation = "MicroLabel", AutowrapMode = TextServer.AutowrapMode.WordSmart };
    private readonly Label definition = new() { ThemeTypeVariation = "ContentLabel", AutowrapMode = TextServer.AutowrapMode.WordSmart };
    private readonly VBoxContainer links = new();
    private readonly ScrollContainer reading;
    private readonly HelpFigurePlate figure;
    // ADR-D01.77: the Learn layout is a surface the art line paints; its ground has a style of its own.
    private readonly HBoxContainer layout = new() { SizeFlagsHorizontal = SizeFlags.ExpandFill, SizeFlagsVertical = SizeFlags.ExpandFill };

    // ADR-D03's Learn ladder (E2; PV-1, PV-2): a third column, one row per level with its card, Try and its two marks,
    // above the open card. A level discloses and never enables (the sequence's rule R1): the column changes no row's
    // availability, and the palette offers every command whatever is open here.
    public const string CardRow = "learn.card.open", TryRow = "learn.level.try", TryLabel = "Try";
    /// <summary>
    /// A row a ladder control asks for (Open card or Try, with the level id), carried out by the host so the row's reason
    /// and echo apply. With no listener the card opens here and Try does nothing: Try needs the host's session.practice.
    /// </summary>
    public event Action<string, string?>? Command;
    private readonly Dictionary<string, (Button Card, Label Marks)> ladderRows = new(StringComparer.Ordinal);
    private readonly Label cardTitle = new() { Name = "LearnCardTitle", ThemeTypeVariation = "HeadingLabel", AutowrapMode = TextServer.AutowrapMode.WordSmart };
    private readonly Label cardText = new() { Name = "LearnCard", ThemeTypeVariation = "ContentLabel", AutowrapMode = TextServer.AutowrapMode.WordSmart };
    private readonly Label cardKeys = new() { Name = "LearnCardKeys", ThemeTypeVariation = "MicroLabel", AutowrapMode = TextServer.AutowrapMode.WordSmart };
    private readonly Label fixtureTask = new() { Name = "LearnFixtureTask", ThemeTypeVariation = "ContentLabel", AutowrapMode = TextServer.AutowrapMode.WordSmart };
    /// <summary>The ladder this pane shows, or null when the build has none.</summary>
    public LearnLadder? Ladder => model.Ladder;

    public LearnPane(LearnModel model, Func<TokenSet> tokens)
    {
        Name = "LearnPane"; this.model = model; ThemeTypeVariation = "LearnGround"; AddChild(layout);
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
        ScrollContainer column = Scroll(1); column.Name = "LearnLadder"; layout.AddChild(column);
        var rows = new VBoxContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill }; column.AddChild(rows);
        rows.AddChild(cardTitle); rows.AddChild(cardText); rows.AddChild(cardKeys); rows.AddChild(fixtureTask);
        foreach (LearnLevel level in ladder.Levels)
        {
            var row = new HBoxContainer { Name = "LearnLevel" + level.Id };
            string id = level.Id;
            // The tooltip repeats the clipped name, never the card: a dump reads a button's tooltip as a line (D1), and
            // the card's words show only once it is asked for.
            string name = level.Id + " " + level.Name;
            Button card = ChromeWidgets.Tool(name, name, true);
            card.Alignment = HorizontalAlignment.Left; card.ClipText = true; card.SizeFlagsHorizontal = SizeFlags.ExpandFill;
            card.Pressed += () => { if (Command != null) Command(CardRow, id); else OpenCard(id); };
            Button tryIt = ChromeWidgets.Tool(TryLabel, TryLabel);
            tryIt.Pressed += () => Command?.Invoke(TryRow, id);
            Label marks = ChromeWidgets.Text("", "MicroLabel");
            row.AddChild(card); row.AddChild(tryIt); row.AddChild(marks);
            rows.AddChild(row);
            ladderRows.Add(id, (card, marks));
        }
        ladder.Changed += RefreshLadder;
        TreeExiting += () => ladder.Changed -= RefreshLadder;
    }

    /// <summary>Opens a level's card in the ladder (learn.card.open); answers false with no ladder or no such level.</summary>
    public bool OpenCard(string id) => model.Ladder is { } ladder && ladder.Select(id);

    private void RefreshLadder()
    {
        if (model.Ladder is not { } ladder) return;
        foreach (var (id, (card, marks)) in ladderRows)
        {
            card.SetPressedNoSignal(id == ladder.Selected?.Id);
            marks.Text = string.Join(" · ", ladder.MarkWords(id));
        }
        LearnLevel? open = ladder.Selected;
        cardTitle.Text = open == null ? "" : open.Id + " " + open.Name;
        cardText.Text = open?.Card ?? "";
        cardKeys.Text = open == null ? "" : string.Join(" · ", open.Keys);
        fixtureTask.Text = open != null && ladder.OpenFixture is { } fixture && fixture.Level == open.Id ? fixture.Task ?? "" : "";
        foreach (Label label in new[] { cardTitle, cardText, cardKeys, fixtureTask }) label.Visible = label.Text.Length > 0;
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
