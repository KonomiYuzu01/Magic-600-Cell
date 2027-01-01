using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The shortcut sheet (ADR-D01.20): every binding of the keymap in force, grouped by the context it acts in.
// It is generated from the keymap, so a rebound key shows here without another edit.
public sealed partial class ShortcutSheet : ChromeOverlay
{
    public static readonly IReadOnlyDictionary<string, string> Titles = new Dictionary<string, string>
    {
        ["global"] = "Everywhere", ["global-view"] = "Pointer over Global", ["local-view"] = "Pointer over Local",
        ["editor"] = "In the editor", ["preview"] = "While a preview is open",
    };
    public int Shown { get; private set; }
    private readonly CommandRegistry registry;
    private Keymap keymap;
    public Keymap Keymap { get => keymap; set => keymap = value; }
    private readonly HBoxContainer columns = new() { Name = "ShortcutColumns" };

    public ShortcutSheet(CommandRegistry registry, Keymap keymap, Func<TokenSet> tokens) : base(tokens, .8f, .08f)
    {
        this.registry = registry; this.keymap = keymap; Name = "ShortcutSheet";
        var column = new VBoxContainer();
        column.AddChild(ChromeWidgets.Text("Keyboard shortcuts", "TitleLabel"));
        column.AddChild(ChromeWidgets.Text("Keys act on the view that you chose: click it.", "DimLabel"));
        column.AddChild(new HSeparator()); column.AddChild(columns);
        Sheet(column);
    }

    public override void Open()
    {
        base.Open();
        foreach (Node child in columns.GetChildren()) { columns.RemoveChild(child); child.QueueFree(); }
        TokenSet tokens = Tokens(); Shown = 0;
        columns.AddThemeConstantOverride("separation", tokens.Px("space.4"));
        foreach (string context in Keymap.Contexts)
        {
            Binding[] bindings = keymap.Bindings.Where(b => b.Context == context).ToArray();
            if (bindings.Length == 0) continue;
            var group = new VBoxContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill }; group.SetMeta("context", context); columns.AddChild(group);
            group.AddChild(ChromeWidgets.Text(Titles[context], "HeadingLabel"));
            foreach (Binding binding in bindings)
            {
                var line = new HBoxContainer(); line.SetMeta("key", binding.Key);
                var chip = new PanelContainer { ThemeTypeVariation = "Chip", CustomMinimumSize = new Vector2(tokens.Px("row.height") * 3, 0) };
                Label key = ChromeWidgets.Text(binding.Key, "CodeLabel"); key.HorizontalAlignment = HorizontalAlignment.Center; chip.AddChild(key);
                line.AddChild(chip);
                Label label = ChromeWidgets.Text(binding.Label ?? registry.Commands[binding.Command].Label, "", true); label.SizeFlagsHorizontal = SizeFlags.ExpandFill;
                label.TooltipText = binding.Command + (binding.Argument == null ? "" : " " + binding.Argument);
                line.AddChild(label); group.AddChild(line); Shown++;
            }
        }
    }
}

// A radial menu (ADR-D01.21): the entries of one radial command in a ring around the pointer. An entry is
// chosen by a click or by its number; an unavailable entry stays in its place, dimmed, and says why. Held on the key
// that opened it (ADR-D01.20), the entry the pointer points at is marked and the hub says what release runs; release
// runs it, release in the hub runs nothing, and a short tap leaves the menu open.
public sealed partial class RadialOverlay : ChromeOverlay
{
    public RadialMenu? Menu { get; private set; }
    public IReadOnlyList<Button> Entries => entries;
    public event Action<RadialEntry>? Chosen;
    // ADR-D01.20: the entry release runs while the opening key is held (-1: the hub), and a release in the hub.
    public int Pointed { get; private set; } = -1;
    public bool Held => heldKey != null;
    public event Action<RadialMenu>? Let;
    private string? heldKey;
    private ulong heldAt;
    private Vector2 centre;
    private float dead;
    private PanelContainer? hub;
    private Label? hint;
    private readonly List<(double X, double Y)> directions = new();
    // ADR-D03.47 (A15): a menu in sectors. Each entry's place from the hub, and the first key of a path of two (0: none yet).
    private readonly List<(double X, double Y)> places = new();
    private bool sectors;
    public int First { get; private set; }
    private readonly CommandRegistry registry;
    private readonly Func<string, string?, string?> unavailable;
    private readonly List<Button> entries = new();
    private readonly Control ring = new() { Name = "RadialRing", MouseFilter = MouseFilterEnum.Ignore };

    public RadialOverlay(CommandRegistry registry, Func<string, string?, string?> unavailable, Func<TokenSet> tokens) : base(tokens, .2f, .5f)
    {
        this.registry = registry; this.unavailable = unavailable; Name = "RadialOverlay";
        Panel.Visible = false; AddChild(ring); ring.SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect);
        Closed += () => { heldKey = null; Pointed = -1; First = 0; shows = null; };
    }

    public string Label(RadialEntry entry) => entry.Label ?? registry.Commands[entry.Command].Label;

    // K2 Q4.1: a ring whose entries show on the puzzle what they do while they are pointed at. It opens in the pane, off what has
    // to be seen, dims nothing and has entries as wide as their words. The arrows go round it and Enter runs the entry; a path of
    // two digits points at its entry only.
    private (PieceBox Pane, PieceBox Keep)? shows;
    public void OpenBeside(RadialMenu menu, PieceBox pane, PieceBox keep, bool byKeyboard, int at = 0)
    {
        shows = (pane, keep);
        Open(menu, Vector2.Zero, byKeyboard);
        if (byKeyboard) Point(at);
    }

    // What the hub says in place of its hint until another entry is pointed at.
    public void Say(string words) { if (hint != null && hub != null) { hint.Text = words; Centre(hub); } }

    public void Open(RadialMenu menu, Vector2 at, bool byKeyboard = false)
    {
        var beside = shows;
        base.Open(byKeyboard); Menu = menu; heldKey = null; Pointed = -1; First = 0; directions.Clear(); places.Clear();
        var ground = GetChild<CanvasItem>(0); ground.SelfModulate = ground.SelfModulate with { A = beside == null ? 1 : 0 };
        foreach (Node child in ring.GetChildren()) { ring.RemoveChild(child); child.QueueFree(); }
        entries.Clear();
        TokenSet tokens = Tokens();
        // ADR-D03.47, .48 (A15, A16): a menu in sectors stacks each sector's entries at the sector's direction, on the
        // smallest ring at which no entry meets another or the hub (RadialHold.Layout); a plain menu is the ring it was.
        sectors = menu.InSectors;
        float row = tokens.Px("row.height"); dead = row * 1.5f;
        var size = new Vector2(row * (sectors ? 6.5f : 7), row * 1.4f);
        if (sectors)
        {
            // A stacked entry is as tall as its theme makes it, which at a small density is more than the nominal
            // height. The layout takes the size an entry really has, so no two entries of a stack meet.
            var probe = new Button { Text = "0", ThemeTypeVariation = "RadialButton", CustomMinimumSize = size, ClipText = true };
            ring.AddChild(probe);
            if (beside != null)
            {
                probe.ClipText = false; probe.Text = menu.Entries.Select(Label).MaxBy(words => words.Length) + "  00"; probe.CustomMinimumSize = new Vector2(0, row * 1.1f);
                size = probe.GetCombinedMinimumSize(); dead = row * 1.2f;
            }
            size = size.Max(probe.GetCombinedMinimumSize()); ring.RemoveChild(probe); probe.QueueFree();
        }
        RadialLayout? layout = sectors ? RadialHold.Layout(menu.Sectors!, size.X, size.Y, dead) : null;
        float radius = size.X * .5f + size.Y * (menu.Entries.Count * .55f);
        var reach = layout == null ? new Vector2(radius + size.X / 2, radius + size.Y) : new Vector2((float)layout.ReachX, (float)layout.ReachY);
        Vector2 area = Size.X > 0 ? Size : GetViewportRect().Size;
        if (beside is { } room) { var (x, y) = TurnRing.Centre(reach.X, reach.Y, room.Pane, room.Keep); at = new Vector2((float)x, (float)y); }
        var centre = new Vector2(Math.Clamp(at.X, reach.X, Math.Max(reach.X, area.X - reach.X)), Math.Clamp(at.Y, reach.Y, Math.Max(reach.Y, area.Y - reach.Y)));
        this.centre = centre;
        hub = new PanelContainer { ThemeTypeVariation = "Chip", Name = "RadialHub" };
        var lines = new VBoxContainer { MouseFilter = MouseFilterEnum.Ignore }; hub.AddChild(lines);
        lines.AddChild(ChromeWidgets.Text(menu.Label, "HeadingLabel"));
        hint = ChromeWidgets.Text("", "DimLabel"); hint.Name = "RadialHint"; hint.Visible = false; lines.AddChild(hint);
        ring.AddChild(hub); Centre(hub);
        for (int i = 0; i < menu.Entries.Count; i++)
        {
            RadialEntry entry = menu.Entries[i]; int index = i;
            Vector2 place;
            if (layout != null) place = new Vector2((float)layout.Places[i].X, (float)layout.Places[i].Y);
            else
            {
                (double dx, double dy) = RadialHold.Direction(i, menu.Entries.Count); directions.Add((dx, dy));
                place = new Vector2((float)dx, (float)dy) * radius;
            }
            places.Add((place.X, place.Y));
            string? why = unavailable(entry.Command, entry.Argument);
            string icon = ChromeBody.Commands?.Of(entry.Command, entry.Argument) ?? "command.bar";
            // A stacked entry gives its width to its words: the path's two digits stand where the number does, and no icon is drawn.
            var button = new Button { Text = (sectors ? "" : "       ") + Label(entry), Alignment = HorizontalAlignment.Left, ThemeTypeVariation = "RadialButton", Name = "RadialEntry" + (i + 1).ToString(System.Globalization.CultureInfo.InvariantCulture), CustomMinimumSize = size, ClipText = true, FocusMode = FocusModeEnum.None };
            button.TooltipText = why == null ? registry.TipOf(entry) : "Unavailable: " + why;
            if (why != null) button.AddThemeColorOverride("font_color", tokens.C("text.off"));
            button.SetMeta("entry", index); button.Pressed += () => Choose(index);
            if (beside != null) { button.MouseEntered += () => Point(index); button.MouseExited += () => { if (Pointed == index) Point(-1); }; }
            ring.AddChild(button); button.Size = size;
            if (!sectors)
            {
                var mark = new Label { MouseFilter = MouseFilterEnum.Ignore }; ChromeIcons.Apply(mark, icon, tokens.Px("icon.medium")); button.AddChild(mark);
                mark.Position = new Vector2(tokens.Px("space.2"), (size.Y - mark.GetCombinedMinimumSize().Y) / 2);
                if (why != null) mark.Modulate = mark.Modulate with { A = .4f };
            }
            Label number = ChromeWidgets.Text(RadialHold.Digits(i, sectors ? menu.Sectors : null), "MicroLabel"); number.Name = "RadialDigits"; number.MouseFilter = MouseFilterEnum.Ignore; button.AddChild(number);
            number.Position = new Vector2(size.X - tokens.Px("space.3") - number.GetCombinedMinimumSize().X, (size.Y - number.GetCombinedMinimumSize().Y) / 2);
            button.Position = centre + place - size / 2;
            entries.Add(button);
        }
        if (beside != null) Point(-1);
    }

    public bool Choose(int index)
    {
        if (Menu == null || index < 0 || index >= Menu.Entries.Count) return false;
        RadialEntry entry = Menu.Entries[index];
        Close(); Safe.Raise(Chosen, entry);
        return true;
    }

    // A plain menu takes one digit (ADR-D01.21). A menu in sectors takes a path of two (ADR-D03.47): the first names the
    // sector and marks it, the second the entry in it. A digit that names nothing is not the menu's, and changes nothing.
    public override bool Key(string key)
    {
        if (shows != null && key is "Enter" or "Kp Enter" or "Left" or "Right" or "Up" or "Down")
        {
            if (key.EndsWith("Enter", StringComparison.Ordinal)) return Choose(Pointed);
            int by = key is "Right" or "Down" ? 1 : -1;
            First = 0; Point(Pointed < 0 ? (by > 0 ? 0 : entries.Count - 1) : (Pointed + by + entries.Count) % entries.Count);
            return true;
        }
        if (key.Length != 1 || key[0] is < '1' or > '8') return false;
        int digit = key[0] - '0';
        if (!sectors || Menu is not { } menu) return Choose(digit - 1);
        if (First == 0)
        {
            if (RadialHold.Entry(digit, 1, menu.Sectors!) < 0) return false;
            First = digit; Point(Pointed);
            return true;
        }
        int named = RadialHold.Entry(First, digit, menu.Sectors!);
        if (shows == null || named < 0) return Choose(named);
        First = 0; Point(named);
        return true;
    }

    // The key that opened the menu is still down (ADR-D01.20): until it comes up the menu follows the pointer. A key
    // with modifiers is held by its last part (Shift+V by V).
    public void Hold(string key)
    {
        if (!IsOpen) return;
        heldKey = key[(key.LastIndexOf('+') + 1)..]; heldAt = Time.GetTicksMsec();
        Point(-1);
    }

    public override void _Input(InputEvent input)
    {
        if (!IsOpen || heldKey == null) return;
        if (input is InputEventMouseMotion motion)
        {
            Vector2 at = ((InputEventMouseMotion)MakeInputLocal(motion)).Position - centre;
            Point(sectors ? RadialHold.Nearest(at.X, at.Y, places, dead) : RadialHold.Pointed(at.X, at.Y, directions, dead));
            return;
        }
        if (input is not InputEventKey { Pressed: false } key || OS.GetKeycodeString(key.Keycode) != heldKey) return;
        GetViewport().SetInputAsHandled();
        RadialRelease release = RadialHold.Release((Time.GetTicksMsec() - heldAt) / 1000.0, Pointed);
        int pointed = Pointed; heldKey = null; Point(-1);
        if (release == RadialRelease.Run) Choose(pointed);
        else if (release == RadialRelease.Nothing && Menu is { } menu) { Close(); Safe.Raise(Let, menu); }
    }

    private void Point(int index)
    {
        Pointed = index;
        for (int i = 0; i < entries.Count; i++)
        {
            // The pointed entry, and after a path's first key the entries of its sector.
            if (i == index || (First > 0 && Menu is { Sectors: { } sizes } && RadialHold.Where(i, sizes).Sector == First - 1)) entries[i].AddThemeStyleboxOverride("normal", entries[i].GetThemeStylebox("hover"));
            else entries[i].RemoveThemeStyleboxOverride("normal");
        }
        if (hint == null || hub == null || Menu == null) return;
        RadialEntry? entry = index < 0 ? null : Menu.Entries[index];
        hint.Visible = heldKey != null || First > 0 || shows != null;
        if (shows != null && First == 0 && heldKey == null) { hint.Text = entry == null ? "Point at a turn" : "Click makes it"; Centre(hub); return; }
        hint.Text = First > 0 && entry == null ? RadialHold.PathHint(First, Menu.Sectors!)
            : RadialHold.Hint(entry == null ? null : Label(entry), entry == null ? null : unavailable(entry.Command, entry.Argument));
        Centre(hub);
    }

    private void Centre(Control box) { box.Size = Vector2.Zero; box.Position = centre - box.GetCombinedMinimumSize() / 2; }
}
