using System;
using Godot;

namespace Magic600.Chrome;

// K2 (the owner, 31 December 2026, Q4.2; B-37): the line under a pressed role of the open solve, which names it: the chosen piece or
// place by one press, or a typed name, whose next part stands under the field to press. What was typed stays until the role has it.
internal sealed partial class RoleEntry : VBoxContainer
{
    public const string FieldName = "RoleName", UseName = "RoleUse", NamesName = "RoleNames";
    private readonly IStripRoles roles; private readonly string slot;
    private readonly LineEdit field; private readonly Button use; private readonly string takes; private readonly HFlowContainer names = new() { Name = NamesName };
    // What the role was when the typed name was sent.
    private string? sent; private string value = "";

    public RoleEntry(string slot, string word, IStripRoles roles, TokenSet t)
    {
        (this.slot, this.roles, Name, Visible) = (slot, roles, "RoleEntry_" + slot, false); AddThemeConstantOverride("separation", 1);
        var line = new HBoxContainer(); AddChild(line); AddChild(names);
        field = new PlainField { Name = FieldName, PlaceholderText = slot == "target" ? "O##.C##.abc" : "@O##.C##.abc", TooltipText = $"{word} by its name (Enter)", SizeFlagsHorizontal = SizeFlags.ExpandFill, CustomMinimumSize = new Vector2(t.Px("control.height") * 3, 0) };
        PlainField.Search(field); line.AddChild(field);
        field.TextChanged += _ => { sent = null; Complete(); }; field.FocusEntered += Later;
        field.TextSubmitted += text => { sent = value; roles.TypeName(slot, text); };
        takes = slot == "target" ? "The chosen piece is wanted at its home" : $"{word} is the place of the chosen piece"; use = new OwnedButton(UseName, "Use chosen", takes); use.Pressed += () => roles.Use(slot); line.AddChild(use);
    }

    public string Typed { get => this.field.Text; init => this.field.Text = value; }

    // The swap and the clearing of the roles, under the last of them. Follows: a change of the strip, after which a button that cannot
    // act is off and says why.
    public static (Control Line, Action Follows) Tools(IStripRoles roles)
    {
        var line = new HFlowContainer { Name = "RoleTools" }; const string swaps = "The two buffers change places", clears = "The Target and both buffers go; the working orbit stays. Undo brings them back";
        var swap = new OwnedButton("RoleSwap", "Swap A and B", swaps); swap.Pressed += roles.Swap; line.AddChild(swap);
        var clear = new OwnedButton("RoleClear", "Clear", clears); clear.Pressed += roles.Clear; line.AddChild(clear);
        return (line, () => { Offer(swap, roles.NoRole, swaps); Offer(clear, roles.NoRole, clears); });
    }

    private static void Offer(Button button, string? why, string tip) { button.Disabled = why != null; button.TooltipText = why ?? tip; }

    public void Show(StripCell cell, bool open)
    {
        value = cell.Value; Offer(use, roles.NoRole, takes);
        if (sent != null && sent != value) { sent = null; field.Clear(); Complete(); }
        if (Visible != open) { Visible = open; Complete(); }
    }

    // By the keyboard the line opens for typing.
    public void Edit() { if (Visible) { field.GrabFocus(); field.Edit(); } }

    // Not while a choice is still being pressed, which goes with the list.
    private void Later() => Callable.From(() => { if (IsInstanceValid(this)) Complete(); }).CallDeferred();

    private void Complete()
    {
        foreach (Node child in names.GetChildren()) { names.RemoveChild(child); child.QueueFree(); }
        if (!Visible) return;
        NameChoices next = roles.Names(slot, field.Text);
        foreach (string name in next.Names)
        {
            var choice = new OwnedButton("", NameChoices.Part(name), name);
            choice.Pressed += () => { field.Text = name; field.CaretColumn = name.Length; sent = null; Edit(); Later(); };
            names.AddChild(choice);
        }
        if (next.Left > 0) names.AddChild(ChromeWidgets.Text($"and {next.Left} more", "MicroLabel"));
    }
}
