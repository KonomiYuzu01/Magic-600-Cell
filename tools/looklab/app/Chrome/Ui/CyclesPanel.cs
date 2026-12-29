using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// ADR-D03 B13 (ADR-D03.33; ADR-D01.76): the Cycles tool's panel. Under its title it holds the orbits the read covers,
// the read's summary, and three panes side by side, Before, Operation and After, on one layout of fixed positions:
// a slot is at the same place in each. Before and After give the piece each slot holds; only Operation draws the
// operation arrows, as chrome lines over the schematic. The cycles follow as text, then the tool's declaration.
// The panel reads: an orbit's button asks the host to show that orbit, and nothing here changes a state.
public sealed partial class CyclesPanel : VBoxContainer
{
    public const string PanelName = "CyclesPanel", TitleName = "CyclesTitle", OrbitsName = "CyclesOrbits", PanesName = "CyclesPanes";
    public const string LineName = "CyclesLine", DeclarationName = "CyclesDeclaration";
    public static string OrbitName(int orbit) => "CyclesOrbit_" + OrbitAtlas.Name(orbit);
    public static string PaneName(CyclesPane pane) => "CyclesPane_" + pane;
    // The orbit a button asks for.
    public event Action<int>? OrbitChosen;
    public CyclesShown Shown { get; private set; }
    private readonly Func<TokenSet> tokens;

    public CyclesPanel(CyclesShown shown, Func<TokenSet> tokens)
    {
        this.tokens = tokens; Shown = shown; Name = PanelName;
        Show(shown);
    }

    // The panes drawn now, in their order; none where the read is refused.
    public IReadOnlyList<CyclesPaneView> Panes =>
        FindChild(PanesName, true, false) is { } row ? row.GetChildren().Select(child => child.GetChildOrNull<CyclesPaneView>(1)).Where(pane => pane != null).ToArray()! : Array.Empty<CyclesPaneView>();

    public void Show(CyclesShown shown)
    {
        Shown = shown;
        foreach (Node child in GetChildren()) { RemoveChild(child); child.QueueFree(); }
        Label title = ChromeWidgets.Text(shown.Title, "AccentLabel"); title.Name = TitleName; AddChild(title);
        if (shown.Orbits.Count > 0)
        {
            var orbits = new HFlowContainer { Name = OrbitsName };
            foreach ((int orbit, int moved) in shown.Orbits)
            {
                Button pick = ChromeWidgets.Tool(OrbitAtlas.Name(orbit), CyclesTool.OrbitTip(orbit, moved), true); pick.Name = OrbitName(orbit);
                pick.SetPressedNoSignal(orbit == shown.Orbit);
                int asked = orbit;
                pick.Pressed += () => { pick.SetPressedNoSignal(asked == Shown.Orbit); Safe.Raise(OrbitChosen, asked); };
                orbits.AddChild(pick);
            }
            AddChild(orbits);
        }
        IReadOnlyList<string> lines = shown.Lines;
        void Line(string words, string variation)
        {
            Label line = ChromeWidgets.Text(words, variation); line.Name = LineName; line.AutowrapMode = TextServer.AutowrapMode.WordSmart;
            AddChild(line);
        }
        // The first line is the read's summary, or why nothing is drawn; the panes follow it.
        Line(lines[0], shown.Refusal == null ? "" : "DimLabel");
        if (shown.Drawn is { Cycles.Count: > 0 } read)
        {
            IReadOnlyList<CyclePlace> places = CyclesTool.Places(read);
            var row = new HBoxContainer { Name = PanesName };
            foreach ((CyclesPane pane, string word) in CyclesTool.Panes)
            {
                var column = new VBoxContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill };
                column.AddChild(ChromeWidgets.Text(word, "MicroLabel"));
                column.AddChild(new CyclesPaneView(pane, read, places, tokens) { Name = PaneName(pane) });
                row.AddChild(column);
            }
            AddChild(row);
        }
        for (int i = 1; i < lines.Count; i++) Line(lines[i], "MicroLabel");
        Label declaration = ChromeWidgets.Text(shown.Tool.Line(), "MicroLabel"); declaration.Name = DeclarationName;
        declaration.AutowrapMode = TextServer.AutowrapMode.WordSmart;
        AddChild(declaration);
    }
}

// One pane of the Cycles panel: the slots of the shown cycles at the layout's places, each with the piece it holds in
// Before and After, and in Operation the operation arrows between them. It takes no input.
public sealed partial class CyclesPaneView : Control
{
    public CyclesPane Pane { get; }
    public CyclesRead Read { get; }
    // The layout's places, which the three panes share.
    public IReadOnlyList<CyclePlace> Places { get; }
    // The operation arrows this pane draws: none but in Operation.
    public IReadOnlyList<(int From, int To)> Arrows { get; }
    private readonly Func<TokenSet> tokens;

    public CyclesPaneView(CyclesPane pane, CyclesRead read, IReadOnlyList<CyclePlace> places, Func<TokenSet> tokens)
    {
        Pane = pane; Read = read; Places = places; this.tokens = tokens; Arrows = CyclesTool.Arrows(read, pane);
        MouseFilter = MouseFilterEnum.Ignore; SizeFlagsHorizontal = SizeFlags.ExpandFill;
        CustomMinimumSize = new Vector2(0, tokens().Px("dock.width") * .5f);
        Resized += QueueRedraw;
    }

    // What the pane says at a slot's place, as it is drawn.
    public string? TextAt(int slot) => CyclesTool.Text(Read, Pane, slot);

    // A place in the pane's pixels, inside a margin that keeps the marks and their words in the pane.
    public Vector2 At(CyclePlace place)
    {
        float margin = GripMarks.Radius(tokens()) * 2f;
        return new Vector2(margin + (float)place.X * Math.Max(0, Size.X - 2 * margin), margin + (float)place.Y * Math.Max(0, Size.Y - 2 * margin));
    }

    public override void _Draw()
    {
        TokenSet t = tokens();
        DrawRect(new Rect2(Vector2.Zero, Size), t.C("panel.border"), false, 1);
        var at = Places.ToDictionary(place => place.Slot, At);
        foreach ((int from, int to) in Arrows) InstrumentGlyphs.Arrow(this, at[from], at[to], "arrow.operation", t);
        Font font = GetThemeFont("font", "Label"); int size = Math.Max(8, GetThemeFontSize("font_size", "Label") - 3);
        float dot = Math.Max(1.5f, GripMarks.Radius(t) * .4f);
        foreach (CyclePlace place in Places)
        {
            Vector2 point = at[place.Slot];
            DrawCircle(point, dot, t.C("text.dim"));
            if (TextAt(place.Slot) is { } words) DrawString(font, point + new Vector2(dot + 1, -dot), NumberKeeper.Words(this, font, size, words, point.X + dot + 1, Size.X - point.X - dot - 1), HorizontalAlignment.Left, -1, size, t.C("text"));
        }
    }
}
