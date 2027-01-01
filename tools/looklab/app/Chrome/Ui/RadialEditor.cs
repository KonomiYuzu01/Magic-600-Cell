using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// ADR-D03.49 (A18; T5-Q6 (2)): the radial drag editor. The radial is drawn open as its ring. An entry is dragged to
// another entry's place or out of the ring; a row is dragged in from the list beside it, which a filter narrows as the
// palette's does. Every drag has a keyboard twin: on a focused entry Left and Right move it and Delete takes it out
// (the three buttons do the same), and a press of a row, or Enter on it, adds it. The editor edits nothing itself: each
// gesture raises one radial.edit argument (RadialEditorModel), which the host runs as one layout-history step, and
// the host then calls Refresh.
public sealed partial class RadialEditor : ChromeOverlay
{
    public const int RowsShown = 8;
    public event Action<string>? Edit;
    public RadialEditorModel? Model { get; private set; }
    public IReadOnlyList<Button> Entries => entries;
    public IReadOnlyList<Button> RowButtons => rowButtons;
    public LineEdit Filter { get; } = new PlainField { PlaceholderText = "Find a row to add", ClearButtonEnabled = true, Name = "RadialEditorFilter" };
    public Button MoveLeft { get; } = new OwnedButton("RadialEditorLeft", "Move left", "Left on an entry");
    public Button MoveRight { get; } = new OwnedButton("RadialEditorRight", "Move right", "Right on an entry");
    public Button TakeOut { get; } = new OwnedButton("RadialEditorOut", "Take out", "Delete on an entry");
    private readonly CommandRegistry registry;
    private readonly PaletteModel rows;
    private readonly Func<Keymap> keys;
    private readonly Control ring = new() { Name = "RadialEditorRing" };
    private readonly VBoxContainer list = new() { Name = "RadialEditorRows" };
    private readonly Label title = ChromeWidgets.Text("", "HeadingLabel");
    private readonly Label hint = ChromeWidgets.Text("", "DimLabel");
    private readonly List<Button> entries = new();
    private readonly List<Button> rowButtons = new();
    private readonly List<(double X, double Y)> directions = new();
    private Vector2 hub;
    private float dead, reach;
    // A drag in hand: an entry of the ring, or a row of the list.
    private int dragEntry = -1;
    private PaletteRow? dragRow;

    public RadialEditor(CommandRegistry registry, PaletteModel rows, Func<Keymap> keys, Func<TokenSet> tokens) : base(tokens, .72f, .1f)
    {
        this.registry = registry; this.rows = rows; this.keys = keys; Name = "RadialEditor";
        var across = new HBoxContainer(); Panel.AddChild(across);
        across.AddChild(ring);
        var side = new VBoxContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill }; across.AddChild(side);
        title.Name = "RadialEditorTitle"; hint.Name = "RadialEditorHint"; hint.AutowrapMode = TextServer.AutowrapMode.WordSmart;
        var twins = new HBoxContainer { Name = "RadialEditorTwins" };
        twins.AddChild(MoveLeft); twins.AddChild(MoveRight); twins.AddChild(TakeOut);
        side.AddChild(title); side.AddChild(twins); side.AddChild(new HSeparator()); side.AddChild(Filter); side.AddChild(list); side.AddChild(hint);
        MoveLeft.Pressed += () => Ask(Model?.Left());
        MoveRight.Pressed += () => Ask(Model?.Right());
        TakeOut.Pressed += () => Ask(Model?.Out());
        Filter.TextChanged += _ => BuildRows();
        Closed += () => { dragEntry = -1; dragRow = null; };
    }

    public void Open(string radial)
    {
        Model = new RadialEditorModel(radial, keys);
        base.Open(); Filter.Text = ""; Build();
    }

    // After the host ran an edit (or an undo): the ring is drawn again from the keymap in force.
    public void Refresh() { if (IsOpen && Model != null) { Model.Select(Model.Selected); Build(); } }

    private void Ask(string? argument)
    {
        if (argument == null || Model == null) return;
        RadialMenu? was = Model.Menu;
        Safe.Raise(Edit, argument);
        // The host ran the edit, or refused it and said why: the selection follows only an edit that was made.
        if (!ReferenceEquals(was, Model.Menu)) Model.After(argument);
        Refresh();
        if (IsOpen && Model.Selected >= 0 && Model.Selected < entries.Count) entries[Model.Selected].GrabFocus();
    }

    private void Build()
    {
        foreach (Node child in ring.GetChildren()) { ring.RemoveChild(child); child.QueueFree(); }
        entries.Clear(); directions.Clear();
        TokenSet tokens = Tokens();
        float row = tokens.Px("row.height");
        var size = new Vector2(row * 5.5f, row * 1.3f);
        // The ring keeps one size, the one a full menu of eight needs, so an edit moves no place.
        float radius = size.X * .5f + size.Y * 3.2f;
        dead = row * 1.5f; reach = radius + size.X * .5f;
        ring.CustomMinimumSize = new Vector2(2 * reach, 2 * (radius * .8f + size.Y));
        hub = ring.CustomMinimumSize / 2;
        RadialMenu? menu = Model?.Menu;
        title.Text = menu == null ? "No radial menu" : "Edit " + menu.Label;
        hint.Text = menu == null ? "" : $"Drag an entry to another place, or out of the ring. Drag a row in, or press it. {menu.Entries.Count} of {RadialEdits.Most} entries.";
        if (menu != null)
            for (int i = 0; i < menu.Entries.Count; i++)
            {
                int index = i;
                (double dx, double dy) = RadialHold.Direction(i, menu.Entries.Count); directions.Add((dx, dy));
                var entry = new OwnedButton("RadialEditorEntry" + (i + 1).ToString(System.Globalization.CultureInfo.InvariantCulture),
                    RadialEdits.LabelOf(registry, menu.Entries[i]), "Drag to another place or out; Left, Right and Delete do the same", true)
                    { CustomMinimumSize = size, ClipText = true, ButtonPressed = i == Model!.Selected };
                ring.AddChild(entry); entry.Size = size;
                entry.Position = hub + new Vector2((float)dx, (float)dy) * radius - size / 2;
                entry.Pressed += () => { Model?.Select(index); Mark(); };
                entry.FocusEntered += () => { Model?.Select(index); Mark(); };
                entry.GuiInput += input => EntryInput(index, input);
                entries.Add(entry);
            }
        Mark(); BuildRows();
    }

    private void Mark()
    {
        for (int i = 0; i < entries.Count; i++) entries[i].SetPressedNoSignal(i == Model?.Selected);
        MoveLeft.Disabled = Model?.Left() == null; MoveRight.Disabled = Model?.Right() == null; TakeOut.Disabled = Model?.Out() == null;
    }

    private void BuildRows()
    {
        // The palette's rule: an alias is found by the solver's own words.
        ((PlainField)Filter).OwnWords = PaletteModel.TakesOwnWords(Filter.Text, false, false);
        foreach (Node child in list.GetChildren()) { list.RemoveChild(child); child.QueueFree(); }
        rowButtons.Clear();
        foreach (PaletteRow row in rows.Rows(Filter.Text).Take(RowsShown))
        {
            PaletteRow adding = row;
            var button = new OwnedButton("RadialEditorRow" + (rowButtons.Count + 1).ToString(System.Globalization.CultureInfo.InvariantCulture), row.Label,
                "Press, or drag into the ring, to add this row") { Alignment = HorizontalAlignment.Left, ClipText = true };
            button.Pressed += () => { if (dragRow == null) Ask(Model?.In(adding.Command, adding.Argument)); };
            button.GuiInput += input =>
            {
                if (input is InputEventMouseMotion { ButtonMask: MouseButtonMask.Left } && dragRow == null && dragEntry < 0) dragRow = adding;
            };
            list.AddChild(button); rowButtons.Add(button);
        }
    }

    // The keyboard twins on a focused entry, before the focus moves on the arrow keys; and the start of a drag.
    private void EntryInput(int index, InputEvent input)
    {
        if (input is InputEventKey { Pressed: true } key && key.Keycode is Godot.Key.Left or Godot.Key.Right or Godot.Key.Delete)
        {
            Model?.Select(index);
            string? twin = key.Keycode == Godot.Key.Left ? Model?.Left() : key.Keycode == Godot.Key.Right ? Model?.Right() : Model?.Out();
            // The key is the entry's, so the focus does not move on it; the edit runs once this entry's input is done,
            // because it draws the ring again.
            ring.AcceptEvent();
            Callable.From(() => Ask(twin)).CallDeferred();
            return;
        }
        if (input is InputEventMouseMotion { ButtonMask: MouseButtonMask.Left } && dragEntry < 0 && dragRow == null) dragEntry = index;
    }

    // The end of a drag, wherever the pointer is released.
    protected override void Heard(InputEvent input)
    {
        if (!IsOpen || (dragEntry < 0 && dragRow == null) || input is not InputEventMouseButton { ButtonIndex: MouseButton.Left, Pressed: false }) return;
        Vector2 at = ring.GetLocalMousePosition() - hub;
        Drop(dragEntry, dragRow, at);
    }

    // K2 P4-09: a drag ends with the window's focus and edits nothing.
    public override void _Notification(int what)
    {
        if (what == NotificationWMWindowFocusOut) { dragEntry = -1; dragRow = null; }
    }

    // What a release at `at` from the hub does with the drag in hand; the drag ends either way.
    public void Drop(int entry, PaletteRow? row, Vector2 at)
    {
        dragEntry = -1; dragRow = null;
        if (Model == null) return;
        Ask(row != null ? Model.DropRow(row.Command, row.Argument, at.X, at.Y, reach) : Model.DropEntry(entry, at.X, at.Y, directions, dead, reach));
    }

    // Where an entry stands from the hub, and how far the ring reaches, for a host or a check that drops by hand.
    public Vector2 PlaceOf(int entry) => entries[entry].Position + entries[entry].Size / 2 - hub;
    public float Reach => reach;
}
