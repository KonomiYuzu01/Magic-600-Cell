using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// K2 gap 26w: the list of the program's modules, in the form of OwnChangesSheet: one line for each, with what stands in its place, then the solver's
// copies, and what may be pressed. The examples stand before them. It draws ModuleList and decides nothing; Escape closes it.
// K2 A-04: a line and its buttons have one place for as long as the window is there (KeptRows, ModuleRow.Column). A new copy comes after all others.
// Nothing that can be pressed stands under the rows, and no line is exchanged while the pointer is on it or a button is down.
public sealed partial class OwnModulesSheet : ChromeOverlay
{
    public const string SheetName = "OwnModulesSheet", RowsName = "OwnModulesRows", Gone = "removed";
    public event Action<ModulePress>? Pressed;
    /// <summary>The solver wants to read the file of another author's module.</summary>
    public event Action? Package;

    // One line as it is drawn: the row that it shows, its two texts and the places of its buttons.
    private sealed record Drawn(PanelContainer Holder, Label Name, Label Stands, VBoxContainer[] Places) { public ModuleRow? Shows { get; set; } }

    private readonly KeptRows kept = new();
    private readonly Dictionary<string, Drawn> drawn = new(StringComparer.Ordinal);
    private IReadOnlyDictionary<string, ModuleRow> now = new Dictionary<string, ModuleRow>();
    private string examples = "";
    private VBoxContainer? rows, told;
    private ScrollContainer? scroll;
    private Button? all;

    public OwnModulesSheet(Func<TokenSet> tokens) : base(tokens, .5f, .12f) { Name = SheetName; SetProcess(false); }

    public void Show(ModuleList? list, IReadOnlyList<ModuleLine> samples) { Fill(list, samples); Open(); }
    public void Refresh(ModuleList? list, IReadOnlyList<ModuleLine> samples)
    {
        if (!IsOpen) return;
        if (rows == null || list == null) Fill(list, samples); else Follow(list, samples);
    }

    // The sheet as it opens: every node is new, in the theme of now, and the places that got empty close up.
    private void Fill(ModuleList? list, IReadOnlyList<ModuleLine> samples)
    {
        TokenSet t = Tokens(); SessionWidgets.Clear(Panel); drawn.Clear(); (rows, scroll, told, all) = (null, null, null, null); SetProcess(false);
        var column = new VBoxContainer(); Sheet(column);
        var head = new HBoxContainer(); column.AddChild(head);
        head.AddChild(ChromeWidgets.Text(OwnModules.Title, "SheetTitle", true));
        if (list == null) { column.AddChild(ChromeWidgets.Text(OwnModules.Reading, "DimLabel", true)); return; }
        all = ChromeWidgets.Tool(OwnModules.AllBack, OwnModules.BackHelp); all.FocusMode = FocusModeEnum.All; all.Pressed += () => { if (head.IsVisibleInTree() && back is { } press) Safe.Raise(Pressed, press); }; head.AddChild(all);
        Button package = ChromeWidgets.Tool(OwnModules.PackageTitle, OwnModules.PackageHelp); package.FocusMode = FocusModeEnum.All; package.Pressed += () => Safe.Raise(Package); head.AddChild(package);
        // The title's line has the height of this button also while it has none.
        head.CustomMinimumSize = new Vector2(0, all.GetCombinedMinimumSize().Y);
        rows = new VBoxContainer { Name = RowsName, SizeFlagsHorizontal = SizeFlags.ExpandFill };
        scroll = new ScrollContainer { FollowFocus = true, HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled }; scroll.AddChild(rows); column.AddChild(scroll);
        told = new VBoxContainer(); column.AddChild(told);
        // The examples of the other puzzle are others: the list begins anew with them.
        string named = string.Join("\n", samples.Select(line => line.Name)); if (named != examples) kept.Clear();
        examples = named; kept.Follow(ModuleRows.Of(samples, list.Lines).Select(row => row.Key)); kept.Sweep();
        Follow(list, samples);
    }

    private ModulePress? back;

    private void Follow(ModuleList list, IReadOnlyList<ModuleLine> samples)
    {
        IReadOnlyList<ModuleRow> read = ModuleRows.Of(samples, list.Lines); now = read.ToDictionary(row => row.Key, StringComparer.Ordinal); kept.Follow(read.Select(row => row.Key));
        back = list.AllBack; all!.Visible = back != null;
        SessionWidgets.Clear(told!); foreach (string line in list.Told) told!.AddChild(ChromeWidgets.Text(line, "DimLabel", true));
        Lay();
        // As high as its rows are in this theme, as far as the window has room. It never gets lower while it is open.
        scroll!.CustomMinimumSize = new Vector2(0, Math.Max(scroll.CustomMinimumSize.Y, Math.Min(rows!.GetCombinedMinimumSize().Y, GetViewportRect().Size.Y * .7f)));
    }

    // Lines that wait for the pointer to leave them are laid once it has.
    public override void _Process(double delta) { if (IsOpen && rows != null) Lay(); else SetProcess(false); }

    private void Lay()
    {
        TokenSet t = Tokens(); Vector2[]? sizes = null; bool down = Input.GetMouseButtonMask() != 0, waits = false;
        foreach (KeptRow place in kept.Rows)
        {
            ModuleRow? row = now.GetValueOrDefault(place.Key);
            if (!drawn.TryGetValue(place.Key, out Drawn? line)) { drawn[place.Key] = line = Line(t, sizes ??= Sizes()); rows!.AddChild(line.Holder); }
            else if (row == null ? line.Shows == null : line.Shows is { } shows && row.Same(shows)) { Allow(line, row); continue; }
            else if (down || IsVisibleInTree() && line.Holder.GetGlobalRect().HasPoint(line.Holder.GetGlobalMousePosition())) { waits = true; Allow(line, row); continue; }
            Write(line, row);
        }
        SetProcess(waits);
    }

    // While a line waits, a button whose press is no longer in the list stays where it is and does nothing.
    private static void Allow(Drawn line, ModuleRow? row)
    {
        foreach (Button button in line.Places.SelectMany(at => at.GetChildren().OfType<Button>()))
            button.Disabled = row?.Line.Presses.Any(press => press.Word == button.Text && line.Shows!.Line.Presses.Contains(press)) != true;
    }

    // The place of a button in each column: that of its largest word in this theme. A place without a button keeps it, so every line is as high.
    private Vector2[] Sizes() => ModuleRow.Words.Select(words => words.Aggregate(Vector2.Zero, (size, word) =>
    {
        Button probe = ChromeWidgets.Tool(word, ""); Panel.AddChild(probe); size = size.Max(probe.GetCombinedMinimumSize()); Panel.RemoveChild(probe); probe.QueueFree();
        return size;
    })).ToArray();

    private static Drawn Line(TokenSet t, Vector2[] sizes)
    {
        var holder = new PanelContainer { ThemeTypeVariation = "Row", CustomMinimumSize = new Vector2(0, t.Px("control.height")) };
        var row = new HBoxContainer(); holder.AddChild(row);
        Label Cell(string look) { Label cell = ChromeWidgets.Text("", look, true); row.AddChild(cell); return cell; }
        Label name = Cell(""), stands = Cell("DimLabel");
        VBoxContainer[] places = sizes.Select(size => new VBoxContainer { CustomMinimumSize = size, MouseFilter = MouseFilterEnum.Pass }).ToArray();
        foreach (VBoxContainer place in places) row.AddChild(place);
        return new Drawn(holder, name, stands, places);
    }

    // A row that went leaves its name and its place, and nothing to press.
    private void Write(Drawn line, ModuleRow? row)
    {
        if (row != null) line.Name.Text = row.Line.Name;
        line.Stands.Text = row?.Stands ?? Gone; line.Shows = row;
        string? why = row?.Line.Why; line.Holder.TooltipText = why ?? "";
        foreach (Label cell in new[] { line.Name, line.Stands }) cell.TooltipText = why ?? cell.Text;
        foreach (VBoxContainer place in line.Places) SessionWidgets.Clear(place);
        foreach (ModulePress press in row?.Line.Presses ?? Array.Empty<ModulePress>()) line.Places[ModuleRow.Column(press)].AddChild(Button(press));
    }

    private Button Button(ModulePress press) { Button button = ChromeWidgets.Tool(press.Word, press.Help); button.FocusMode = FocusModeEnum.All; button.Pressed += () => { if (button.IsVisibleInTree()) Safe.Raise(Pressed, press); }; return button; }
}
