using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// One thing that stands below another on a page of a part: a sentence, a line of presses, or a control that the page keeps, such as a field.
public abstract record PageRow;
public sealed record PageText(string Words, string Ink = PartCell.Plain, TextRole Type = TextRole.Value, string? Tip = null) : PageRow;
// Off: why it does nothing now. On: what it stands for is chosen.
public sealed record PagePress(string Name, string Word, string Tip, Action<UserEvent> Press, string? Off = null, bool? On = null, string? Ink = null);
public sealed record PagePresses(IReadOnlyList<PagePress> All) : PageRow { public static PagePresses Of(params PagePress?[] some) => new(some.OfType<PagePress>().ToArray()); }
public sealed record PageKeeps(Control Body) : PageRow;

// Window package P6: a page whose rows are made of what stands now, each time anything changed. What is the same stays as it is on the screen, with the
// focus and the pointer on it, and only what it does is taken anew.
public sealed partial class PageRows : VBoxContainer
{
    private readonly string part; private readonly Func<TokenSet> tokens;
    private readonly Dictionary<string, PagePress> acts = new(StringComparer.Ordinal); private string drawn = "";

    public PageRows(string part, string name, Func<TokenSet> tokens) { (this.part, this.tokens, Name, SizeFlagsHorizontal) = (part, tokens, name, SizeFlags.ExpandFill); }

    private static string Key(PageRow row) => row switch
    {
        PageText text => $"t|{text.Ink}|{text.Type}|{text.Words}|{text.Tip}", PageKeeps keeps => "k|" + keeps.Body.GetInstanceId(),
        PagePresses presses => "p|" + string.Join("|", presses.All.Select(one => $"{one.Name}\u0001{one.Word}\u0001{one.Tip}\u0001{one.Off}\u0001{one.On}\u0001{one.Ink}")), _ => "",
    };

    // anew: other tokens or another style.
    public void Show(IReadOnlyList<PageRow> rows, bool anew = false)
    {
        acts.Clear(); foreach (PagePress one in rows.OfType<PagePresses>().SelectMany(row => row.All)) acts[one.Name] = one;
        string now = string.Join("\u0002", rows.Select(Key)); if (now == drawn && !anew) return;
        drawn = now; TokenSet t = tokens(); string? held = (GetViewport()?.GuiGetFocusOwner() as Button) is { } at && IsAncestorOf(at) ? at.Name : null;
        // What the page keeps comes out first, since what is cleared is freed.
        foreach (Control kept in rows.OfType<PageKeeps>().Select(row => row.Body)) if (kept.GetParent() is { } parent && parent != this) parent.RemoveChild(kept);
        HashSet<Control> keep = rows.OfType<PageKeeps>().Select(row => row.Body).ToHashSet();
        foreach (Control old in GetChildren().OfType<Control>()) if (!keep.Contains(old)) { RemoveChild(old); if (old.HasMeta("kept")) continue; old.QueueFree(); }
        int place = 0;
        foreach (PageRow row in rows)
        {
            Control made = row switch { PageText text => Words(text, t), PagePresses presses => Presses(presses, t), PageKeeps keeps => keeps.Body, _ => throw new InvalidOperationException() };
            if (row is PageKeeps) made.SetMeta("kept", true);
            if (made.GetParent() != this) AddChild(made);
            MoveChild(made, place++);
        }
        if (held != null && FindChild(held, true, false) is Button again) again.GrabFocus();
    }

    private Control Words(PageText text, TokenSet t) { Label label = PartDress.Says(part, new PartCell(text.Words, text.Ink, text.Type), t); label.CustomMinimumSize = new Vector2(1, 0); if (text.Tip != null) (label.TooltipText, label.MouseFilter) = (text.Tip, MouseFilterEnum.Pass); return label; }

    private Control Presses(PagePresses presses, TokenSet t)
    {
        var line = new HFlowContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill };
        foreach (PagePress one in presses.All)
        {
            var button = new OwnedButton(one.Name, one.Word, one.Off is { } off ? RowGate.Prefix + off : one.Tip, one.On != null) { Disabled = one.Off != null }; if (one.On is { } on) button.SetPressedNoSignal(on);
            if (one.Ink != null) foreach (string state in new[] { "font_color", "font_hover_color", "font_pressed_color" }) button.AddThemeColorOverride(state, t.C(one.Ink));
            string name = one.Name; button.Pressed += () => Act(name, button); line.AddChild(button);
        }
        return line;
    }

    private void Act(string name, Button button)
    {
        if (!acts.TryGetValue(name, out PagePress? now)) return;
        if (now.On is { } on) button.SetPressedNoSignal(on);
        if (now.Off == null) Safe.Raise(() => now.Press(UserEvent.Click(part)));
    }
}

// A field of a page with what it is for before it. Enter hands over what is typed and Esc lets go of it; both are the field's own.
public sealed partial class PageField : HBoxContainer
{
    private readonly Label says; public PlainField Field { get; }
    public event Action<string>? Entered;
    public event Action? Left;
    public PageField(string name, string label, string place, string tip, int most, bool ownWords = false)
    {
        (Name, SizeFlagsHorizontal) = (name, SizeFlags.ExpandFill);
        says = ChromeWidgets.Text(label, "MicroLabel"); says.Visible = label.Length > 0; AddChild(says);
        Field = new PlainField { Name = name + "Text", PlaceholderText = place, TooltipText = tip, MaxLength = most, OwnWords = ownWords, SizeFlagsHorizontal = SizeFlags.ExpandFill }; AddChild(Field);
        Field.GuiInput += e =>
        {
            NameFieldKeys.SubmitLater(Field, e, text => Entered?.Invoke(text));
            if (e is InputEventKey { Pressed: true, Keycode: Key.Escape }) { Field.AcceptEvent(); Callable.From(() => Left?.Invoke()).CallDeferred(); }
        };
    }
    public string Label { set { says.Text = value; says.Visible = value.Length > 0; } }
    public string Text { get => Field.Text; set { if (Field.Text != value) Field.Text = value; } }
}
