using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// F33 of run 1: every label and button in the window ends where its room ends, with "…" and never inside a number (WholeNumbers). The room is
// the control's own, where it clips its text, and for a number also what the parts around it let through: a dock, a view's foot or a pane that is
// scrolled sideways. It finds the controls by itself as they come into the window, so that no panel has to think of it.
// The engine draws a control's text through its translation, and what is drawn instead is given to it as one: Text, and all that reads it, stays whole.
public sealed partial class NumberKeeper : Node
{
    private const string Known = "number_keeper";
    private static readonly HashSet<Control> Cut = new();
    private static readonly Dictionary<Control, (ulong Frame, (float, float) Seen)> Drawn = new();
    private static readonly Dictionary<Control, (float Was, float Held)> Widths = new();
    private static readonly Dictionary<Control, (ulong Frame, int Times)> Said = new();
    private static readonly Dictionary<Control, ((string, float, (float, float), int) Asked, string? Shown)> Told = new();
    private static readonly StringName FontSize = "font_size";
    private static readonly string[] Inks = { "font_color", "font_uneditable_color" };
    private static bool moved;
    private readonly HashSet<Control> edges = new();

    public override void _EnterTree()
    {
        SceneTree tree = GetTree(); tree.NodeAdded += Met;
        foreach (Node node in tree.Root.FindChildren("*", nameof(Control), true, false)) Met(node);
    }

    public override void _ExitTree() { GetTree().NodeAdded -= Met; edges.Clear(); }

    private void Met(Node node)
    {
        // A tooltip and a choice's list are their control's children, and say the whole text.
        (node as Popup ?? (node as OptionButton)?.GetPopup() ?? (node as MenuButton)?.GetPopup())?.SetTranslationDomain("");
        if (node is not Control control) return;
        if (control is ScrollContainer || control.ClipContents) edges.Add(control);
        if (Clips(control) || Flows(control) || control is LineEdit) Follow(control);
        else if (control is Container container && !control.HasMeta(Known)) { control.SetMeta(Known, true); container.SortChildren += () => moved = true; }
    }

    private static void Follow(Control control)
    {
        if (control.HasMeta(Known)) return;
        control.SetMeta(Known, true);
        if (control is LineEdit field) { field.Draw += () => Field(field); field.FocusEntered += () => Ink(field); return; }
        control.Draw += () => Look(control, true);
        control.TreeExited += () => { Said.Remove(control); Told.Remove(control); if (Cut.Remove(control)) Say(control, null); };
    }

    // What moves under an edge draws nothing anew: after each frame in which something was laid out or scrolled, what an edge crosses is looked at.
    public override void _Process(double delta)
    {
        if (!moved) return;
        moved = false; edges.RemoveWhere(edge => !IsInstanceValid(edge)); Cut.RemoveWhere(control => !IsInstanceValid(control));
        foreach (Control control in Cut) if (TextOf(control).Any(char.IsAsciiDigit)) Look(control);
        foreach ((Control own, var drawn) in Drawn) if (own.IsVisibleInTree() && Window(own) != drawn.Seen) own.QueueRedraw();
        foreach (Control edge in edges)
        {
            if (!edge.IsVisibleInTree() || !Over(edge)) continue;
            float left = edge.GlobalPosition.X; Crossed(edge, left, left + edge.Size.X);
        }
    }

    // The labels and buttons that an edge goes through. What stands whole within a container's edges has nothing beyond them.
    private static void Crossed(Control around, float left, float right)
    {
        for (int i = around.GetChildCount() - 1; i >= 0; i--)
        {
            if (around.GetChild(i) is not Control { Visible: true } part) continue;
            float x = part.GlobalPosition.X, to = x + part.Size.X; bool cut = x < left && left < to || x < right && right < to;
            if (cut && part is Label or Button) { Follow(part); Look(part); }
            else if (cut && (part as LineEdit ?? (part as SpinBox)?.GetLineEdit()) is { } field) field.QueueRedraw();
            if (cut || part is not Container && x < right && left < to) Crossed(part, left, right);
        }
    }

    // Whether a part holds more than its width. Only then can its edge cut something.
    private static bool Over(Control edge)
    {
        float wide = edge.Size.X + .5f;
        for (int i = edge.GetChildCount() - 1; i >= 0; i--)
            if (edge.GetChild(i) is Control { Visible: true } part && part.Position.X is var from && (from < -.5f || from + part.Size.X > wide)) return true;
        return false;
    }

    public static bool Clips(Control control) => control switch
    {
        Label label => label.ClipText || label.TextOverrunBehavior != TextServer.OverrunBehavior.NoTrimming,
        Button button => button.ClipText || button.TextOverrunBehavior != TextServer.OverrunBehavior.NoTrimming,
        _ => false,
    };
    private static bool Flows(Control control) => control is Label { AutowrapMode: not TextServer.AutowrapMode.Off };
    private static string TextOf(Control control) => control switch { Label label => label.Text, Button button => button.Text, _ => "" };

    /// <summary>From where to where a control can be seen, in its own pixels: what clips it around it, and the window.</summary>
    public static (float Left, float Right) Window(Control control)
    {
        Rect2 seen = control.GetViewportRect(); float left = seen.Position.X, right = seen.End.X;
        for (Node? node = control.GetParent(); node is Control around; node = node.GetParent())
            if (around is ScrollContainer || around.ClipContents) { float x = around.GlobalPosition.X; left = Math.Max(left, x); right = Math.Min(right, x + around.Size.X); }
        float at = control.GlobalPosition.X;
        return (left - at, right - at);
    }

    private static double Wide(Font font, int size, string text) => font.GetStringSize(text, HorizontalAlignment.Left, -1, size).X;

    /// <summary>A line that a control draws itself at <paramref name="x"/>, as it can be shown in <paramref name="room"/> and between the edges.</summary>
    public static string Words(Control on, Font font, int size, string text, float x, float room = float.PositiveInfinity)
    {
        if (!on.HasMeta(Known + "_own")) { on.SetMeta(Known + "_own", true); on.TreeExited += () => Drawn.Remove(on); }
        ulong frame = Engine.GetProcessFrames();
        if (!Drawn.TryGetValue(on, out var drawn) || drawn.Frame != frame) Drawn[on] = drawn = (frame, Window(on));
        (float left, float right) = text.Any(char.IsAsciiDigit) ? drawn.Seen : (x, float.PositiveInfinity);
        return WholeNumbers.Line(text, part => Wide(font, size, part), left - x, Math.Min(room, right - x)) ?? text;
    }

    /// <summary>Whether a mark's word at <paramref name="x"/> can be shown: one that an edge cuts is left out when it holds a number.</summary>
    public static bool Whole(CanvasItem on, Font font, int size, string text, float x) => on is not Control own || Words(own, font, size, text, x) == text;

    /// <summary>A text in at most <paramref name="most"/> lines of <paramref name="room"/> pixels, as they can be shown.</summary>
    public static string Flow(Font font, int size, string text, float room, int most) => Lines(font, size, text, 0, room, room, most, HorizontalAlignment.Left) ?? text;

    /// <summary>How many lines a label that wraps needs in <paramref name="room"/> pixels, and how high the first <paramref name="most"/> of them are.</summary>
    public static (int Lines, float High) Fold(Font font, int size, string text, float room, int most, int spacing)
    {
        using TextParagraph flow = Paragraph(font, size, text, room);
        int count = flow.GetLineCount(), shown = Math.Clamp(count, 1, most); float high = spacing * (shown - 1);
        for (int i = 0; i < Math.Min(count, shown); i++) high += Math.Max(flow.GetLineSize(i).Y, font.GetHeight(size));
        return (count, Mathf.Ceil(high));
    }

    private static TextParagraph Paragraph(Font font, int size, string text, float room)
    {
        var flow = new TextParagraph { Width = room, BreakFlags = TextServer.LineBreakFlag.Mandatory | TextServer.LineBreakFlag.WordBound | TextServer.LineBreakFlag.Adaptive };
        flow.AddString(text, font, size);
        return flow;
    }

    private static string? Lines(Font font, int size, string text, float left, float right, float room, int most, HorizontalAlignment side)
    {
        double Of(string part) => Wide(font, size, part);
        string whole = text;
        // A number wider than the lines would be broken into two.
        foreach ((int from, int to) in WholeNumbers.Of(text).Reverse()) if (Of(text[from..to]) > room + FullText.Slack) text = text[..from] + WholeNumbers.More + text[to..];
        using TextParagraph flow = Paragraph(font, size, text, room);
        int count = flow.GetLineCount(); bool over = most > 0 && count > most;
        if (!over && left <= 0 && right >= room) return text == whole ? null : text;
        var lines = new List<string>();
        for (int i = 0; i < (over ? most : count); i++)
        {
            Vector2I part = flow.GetLineRange(i);
            string line = (over && i == most - 1 ? text[part.X..] : text[part.X..part.Y]).Trim().Replace('\n', ' ');
            double from = side switch { HorizontalAlignment.Center => Math.Max(0, room - Of(line)) / 2, HorizontalAlignment.Right => Math.Max(0, room - Of(line)), _ => 0 };
            lines.Add(WholeNumbers.Line(line, Of, left - from, Math.Min(room, right) - from, side != HorizontalAlignment.Left) ?? line);
        }
        return string.Join("\n", lines) is var shown && shown == text ? null : shown;
    }

    // What the control shows of its text now, or null: all of it.
    private static string? Shown(Control control, string text)
    {
        bool clips = Clips(control), digits = text.Any(char.IsAsciiDigit);
        // A single sign is an icon.
        if (text.Length < 2 || !clips && !digits || !control.IsVisibleInTree()) return null;
        Font font = control.GetThemeFont("font"); int size = control.GetThemeFontSize("font_size"); StyleBox style = control.GetThemeStylebox("normal");
        (float left, float right) = digits ? Window(control) : (0, float.PositiveInfinity);
        float before = style.GetMargin(Side.Left), room = control.Size.X - style.GetMinimumSize().X; HorizontalAlignment side;
        if (control is Label label)
        {
            side = label.HorizontalAlignment;
            if (Flows(label)) return Lines(font, size, text, left - before, right - before, room, label.MaxLinesVisible, side);
        }
        else
        {
            var button = (Button)control; side = button.Alignment;
            // Beside the text: the icon before it, and the arrow of a choice or a switch after it.
            float beside = button.GetMinimumSize().X - (clips ? 0 : Widest(font, size, button.Atr(text)));
            if (button.Icon is { } icon) before += (button.GetThemeConstant("icon_max_width") is > 0 and var most ? Math.Min(most, icon.GetWidth()) : icon.GetWidth()) + button.GetThemeConstant("h_separation");
            room = control.Size.X - beside - (button is OptionButton ? button.GetThemeConstant("h_separation") : 0);
        }
        string[] lines = text.Split('\n'); bool less = false;
        for (int i = 0; i < lines.Length; i++)
        {
            double whole = Wide(font, size, lines[i]); float spare = Math.Max(0, room - (float)whole);
            float at = before + side switch { HorizontalAlignment.Center => spare / 2, HorizontalAlignment.Right => spare, _ => 0 };
            float to = Math.Min(clips ? room : float.PositiveInfinity, right - at);
            if (to <= 0 || left - at >= whole || WholeNumbers.Line(lines[i], part => Wide(font, size, part), left - at, to, !clips || side != HorizontalAlignment.Left && right - at < room) is not { } line) continue;
            (lines[i], less) = (line, true);
        }
        return less ? string.Join("\n", lines) : null;
    }

    // The widest line, as a button measures itself.
    private static float Widest(Font font, int size, string text) => Mathf.Ceil((float)text.Split('\n').Max(line => Wide(font, size, line)));

    private static void Look(Control control, bool drawn = false)
    {
        string text = TextOf(control); string? shown;
        var asked = (text, control.Size.X, control.IsVisibleInTree() ? Window(control) : default, control.GetThemeFontSize(FontSize));
        if (!drawn && Told.TryGetValue(control, out var told) && told.Asked == asked) shown = told.Shown;
        else Told[control] = (asked, shown = Shown(control, text));
        if ((shown ?? text) == control.Atr(text) && (shown != null || !Cut.Contains(control))) return;
        // What is said can move what is around it, which draws the control again. More than a few times in a frame waits for the next one.
        ulong frame = Engine.GetProcessFrames(); (ulong Frame, int Times) said = Said.GetValueOrDefault(control);
        if (said.Frame == frame && said.Times >= 4) { moved = true; return; }
        Said[control] = (frame, said.Frame == frame ? said.Times + 1 : 1);
        // Not while it is drawn: the engine would not draw it again. It is still the same frame.
        Callable.From(() => { if (IsInstanceValid(control) && control.IsInsideTree() && TextOf(control) == text) { if (shown == null) Cut.Remove(control); else Cut.Add(control); Say(control, shown); } }).CallDeferred();
    }

    /// <summary>What a field shows where a number does not fit, or null: its text, as the engine draws it, and always while one types in it.</summary>
    public static string? Line(LineEdit field)
    {
        if (field.HasFocus() || field.Secret || !field.Text.Any(char.IsAsciiDigit) || field.Alignment != HorizontalAlignment.Left) return null;
        Font font = field.GetThemeFont("font"); int size = field.GetThemeFontSize("font_size"); StyleBox style = field.GetThemeStylebox("normal");
        (float left, float right) = Window(field); float before = style.GetMargin(Side.Left);
        return WholeNumbers.Line(field.Text, part => Wide(font, size, part), left - before, Math.Min(field.Size.X - style.GetMinimumSize().X, right - before));
    }

    // The engine has drawn the field by now, in the ink that it had. Where that was the wrong one, the field is drawn again within the same frame.
    private static void Field(LineEdit field)
    {
        string? shown = Line(field); bool clear = field.HasMeta(Known + Inks[0]);
        if (clear != (shown != null)) Callable.From(() => Ink(field)).CallDeferred();
        else if (shown != null)
        {
            Font font = field.GetThemeFont("font"); int size = field.GetThemeFontSize("font_size");
            var at = new Vector2(field.GetThemeStylebox("normal").GetMargin(Side.Left), (field.Size.Y - font.GetHeight(size)) / 2 + font.GetAscent(size));
            field.DrawString(font, at, shown, HorizontalAlignment.Left, -1, size, field.GetMeta(Known + Inks[field.Editable ? 0 : 1]).AsColor());
        }
    }

    // A field that shows less than its text has a clear ink. Never called while the field is drawn: the engine would not draw it again.
    private static void Ink(LineEdit field)
    {
        if (!IsInstanceValid(field) || !field.IsInsideTree()) return;
        bool clear = Line(field) != null, was = field.HasMeta(Known + Inks[0]);
        foreach (string name in Inks)
        {
            if (clear && !was) { Color ink = field.GetThemeColor(name); field.SetMeta(Known + name, ink); field.AddThemeColorOverride(name, ink with { A = 0 }); }
            else if (was && !clear) { field.RemoveMeta(Known + name); field.RemoveThemeColorOverride(name); }
        }
        field.QueueRedraw();
    }

    private static void Say(Control control, string? shown)
    {
        string text = TextOf(control), domain = Known + ":" + control.GetInstanceId();
        // A text that gives its control the width keeps it, or what is cut would fit, and be whole and too wide again.
        if (shown != null && !Clips(control) && !Flows(control) && !Widths.ContainsKey(control))
        {
            float was = control.CustomMinimumSize.X, held = Math.Max(was, control.GetMinimumSize().X);
            Widths[control] = (was, held); control.CustomMinimumSize = control.CustomMinimumSize with { X = held };
        }
        if (shown == null)
        {
            if (Widths.Remove(control, out var width) && control.CustomMinimumSize.X == width.Held) control.CustomMinimumSize = control.CustomMinimumSize with { X = width.Was };
            control.SetTranslationDomainInherited(); TranslationServer.RemoveDomain(domain);
            return;
        }
        TranslationDomain words = TranslationServer.GetOrAddDomain(domain); words.Clear();
        var one = new Translation(); one.AddMessage(text, shown); words.AddTranslation(one);
        if (control.GetTranslationDomain() != domain) control.SetTranslationDomain(domain); else control.Notification((int)NotificationTranslationChanged);
    }
}
