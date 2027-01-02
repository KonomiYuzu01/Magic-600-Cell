using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;
using Godot;

namespace Magic600.Chrome;

// F33 and A-25 of run 1: every label, button and field in the window ends where its room ends, with "…", after a whole word and never inside a
// number (WholeNumbers, FullText.Words). The room is the control's own, where it clips its text, and what the parts around it let through: a dock,
// a view's foot or a pane that is scrolled sideways. A text that wraps does so in that room. What is left out is in the control's tooltip. It
// finds the controls by itself as they come into the window, so that no panel has to think of it.
// The engine draws a control's text through its translation, and what is drawn instead is given to it as one: Text, and all that reads it, stays whole.
public sealed partial class NumberKeeper : Node
{
    private const string Known = "number_keeper";
    private const string Listens = Known + "_listens", Inking = Known + "_inking", Edged = Known + "_edge";
    // The control under the pointer; its own tooltip, and the one with the whole of its cut text before that.
    private const string Under = Known + "_under", Own = Known + "_tip", Given = Known + "_tip_given";
    private static readonly HashSet<Control> Cut = new();
    private static readonly Dictionary<Control, (ulong Frame, (float Left, float Right) Seen)> Drawn = new();
    private static readonly Dictionary<Control, (float Was, float Held)> Widths = new();
    private static readonly Dictionary<Control, (ulong Frame, int Times)> Said = new();
    // What was asked of each control last and what it shows, with the frame of that look where an edge around it goes through it.
    private static readonly Dictionary<Control, ((string, float, (float, float), int) Asked, string? Shown, ulong? Edge)> Told = new();
    // What clips the controls that are looked at; it is another one only when the control comes into the window again.
    private static readonly Dictionary<Control, Control[]> Around = new();
    private static readonly StringName FontSize = "font_size";
    private static readonly string[] Inks = { "font_color", "font_uneditable_color" };
    // Two edges that lie on each other can differ by this much.
    private const float Hair = .01f;
    private static bool moved;
    private readonly HashSet<Control> edges = new();

    public override void _EnterTree()
    {
        SceneTree tree = GetTree(); tree.NodeAdded += Met;
        // The window's own edge: what is wider than the window goes through it.
        if (GetParent() is Control frame) edges.Add(frame);
        foreach (Node node in tree.Root.FindChildren("*", nameof(Control), true, false)) Met(node);
    }

    public override void _ExitTree() { GetTree().NodeAdded -= Met; edges.Clear(); }

    private void Met(Node node)
    {
        // A tooltip and a choice's list are their control's children, and say the whole text.
        (node as Popup ?? (node as OptionButton)?.GetPopup() ?? (node as MenuButton)?.GetPopup())?.SetTranslationDomain("");
        if (node is not Control control) return;
        // Once for each control: a keeper that comes back starts with no edges, and the same call would be connected again.
        if (control.ClipContents && control is not Container && !control.HasMeta(Edged)) { control.SetMeta(Edged, true); control.Resized += () => moved = true; }
        if (control is ScrollContainer || control.ClipContents) edges.Add(control);
        if (Clips(control) || Flows(control)) Follow(control);
        else if (control is Container container && !control.HasMeta(Known)) { control.SetMeta(Known, true); container.SortChildren += () => moved = true; }
    }

    private static void Follow(Control control)
    {
        if (control.HasMeta(Known)) return;
        control.SetMeta(Known, true);
        if (control is LineEdit field)
        {
            field.Draw += () => Field(field); field.FocusEntered += () => Ink(field);
            // The signal comes before the control has the new theme's colours.
            field.ThemeChanged += () => { if (!field.HasMeta(Inking) && field.HasMeta(Known + Inks[0])) Callable.From(() => Ink(field, true)).CallDeferred(); };
        }
        control.Draw += () => { if (control is Label label) Stand(label); Look(control, true); };
        control.MouseEntered += () => { control.SetMeta(Under, true); Tell(control); }; control.MouseExited += () => Untell(control, true);
        control.TreeExited += () => { Said.Remove(control); Told.Remove(control); Around.Remove(control); Untell(control, true); if (Cut.Remove(control)) Say(control, null); };
    }

    // Godot gives a label that both clips and wraps a height of one pixel. Three panels stood empty by it (U-8, and the solve's record), so one
    // that a container lays out, and that has no height of its own, is not clipped: it takes the height of its lines.
    private static void Stand(Label label)
    {
        if (!label.ClipText || !Flows(label) || label.CustomMinimumSize.Y > 0 || label.GetParent() is not Container) return;
        (label.ClipText, label.TextOverrunBehavior) = (false, TextServer.OverrunBehavior.NoTrimming);
        // What is asked for while a label is drawn is lost.
        Callable.From(() => { if (IsInstanceValid(label)) { label.UpdateMinimumSize(); label.QueueRedraw(); } }).CallDeferred();
    }

    // The whole of a cut text is the first thing that its tooltip says, unless the tooltip has it already.
    private static void Tell(Control control)
    {
        string whole = control is LineEdit { Text.Length: > 0 } field ? Line(field) == null ? "" : field.Text : Cut.Contains(control) ? TextOf(control) : "", said = "";
        // One that only breaks its lines elsewhere shows all of its text.
        if (whole.Length == 0 || control.HasMeta(Own) || whole == TextOf(control) && control.Atr(whole).Replace("\n", "") == whole.Replace("\n", "")) return;
        for (Control? at = control; at != null && said.Length == 0 && (at == control || at.MouseFilter != Control.MouseFilterEnum.Ignore); at = at.MouseFilter == Control.MouseFilterEnum.Stop ? null : at.GetParentControl()) said = at.TooltipText;
        if (FullText.OneLine(said).Contains(FullText.OneLine(whole), StringComparison.Ordinal)) return;
        control.SetMeta(Own, control.TooltipText); control.TooltipText = said.Length == 0 ? whole : whole + "\n" + said; control.SetMeta(Given, control.TooltipText);
    }

    // What is drawn under the pointer is another text now, or cut elsewhere, or whole.
    private static void Again(Control control) { if (control.HasMeta(Under)) { Untell(control); Tell(control); } }

    // A tooltip that its panel changed meanwhile stays the panel's.
    private static void Untell(Control control, bool left = false)
    {
        if (left) control.RemoveMeta(Under);
        if (!control.HasMeta(Own)) return;
        if (control.TooltipText == control.GetMeta(Given).AsString()) control.TooltipText = control.GetMeta(Own).AsString();
        control.RemoveMeta(Own); control.RemoveMeta(Given);
    }

    // What moves under an edge draws nothing anew: after each frame in which something was laid out or scrolled, what an edge crosses is looked at.
    public override void _Process(double delta)
    {
        if (!moved) return; using var lap = Laps.In("numbers, moved");
        moved = false; ulong frame = Engine.GetProcessFrames(); edges.RemoveWhere(edge => !IsInstanceValid(edge)); Cut.RemoveWhere(control => !IsInstanceValid(control));
        foreach ((Control own, var drawn) in Drawn) if (own.IsVisibleInTree() && Window(own) != drawn.Seen) own.QueueRedraw();
        foreach (Control edge in edges)
        {
            if (!edge.IsVisibleInTree() || !Over(edge)) continue;
            float left = edge.GlobalPosition.X; Crossed(edge, left, left + edge.Size.X);
        }
        // An edge that went through these no longer does.
        foreach (Control control in Told.Where(told => told.Value.Edge is { } last && last != frame).Select(told => told.Key).ToArray()) if (IsInstanceValid(control)) Look(control); else Told.Remove(control);
    }

    // The labels and buttons that an edge goes through. What stands whole within a container's edges has nothing beyond them.
    private static void Crossed(Control around, float left, float right)
    {
        for (int i = around.GetChildCount() - 1; i >= 0; i--)
        {
            if (around.GetChild(i) is not Control { Visible: true } part) continue;
            float x = part.GlobalPosition.X, to = x + part.Size.X; bool cut = x < left && left < to || x < right && right < to;
            if (cut && ((part as SpinBox)?.GetLineEdit() ?? part) is var words && words is Label or Button or LineEdit) { Follow(words); Look(words); }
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
        _ => control is LineEdit,
    };
    private static bool Flows(Control control) => control is Label { AutowrapMode: not TextServer.AutowrapMode.Off };
    // An empty field shows what it is for, and that is drawn as a label's text. What one typed is Field's.
    private static string TextOf(Control control) => control switch { Label label => label.Text, Button button => button.Text, LineEdit { Text.Length: 0 } field => field.PlaceholderText, _ => "" };

    /// <summary>From where to where a control can be seen, in its own pixels: what clips it around it, and the window.</summary>
    public static (float Left, float Right) Window(Control control)
    {
        Rect2 seen = control.GetViewportRect(); float left = seen.Position.X, right = seen.End.X;
        if (!Around.TryGetValue(control, out Control[]? clips))
        {
            var found = new List<Control>();
            for (Node? node = control.GetParent(); node is Control around; node = node.GetParent()) if (around is ScrollContainer || around.ClipContents) found.Add(around);
            clips = found.ToArray(); if (Told.ContainsKey(control) || Drawn.ContainsKey(control)) Around[control] = clips;
        }
        foreach (Control around in clips) { float x = around.GlobalPosition.X; left = Math.Max(left, x); right = Math.Min(right, x + around.Size.X); }
        float at = control.GlobalPosition.X;
        return (left - at, right - at);
    }

    // A control of which nothing can be seen keeps all of its text. No edge goes through it, so nobody would look at it again when one scrolls it
    // wholly into view in one step, and a field would stay empty there.
    private static bool Away((float Left, float Right) seen, float wide) => seen.Right <= 0 || seen.Left >= wide;

    // One blank is measured in a row of them, as it is drawn: a width is a whole number of pixels.
    private static double Wide(Font font, int size, string text) => text == "\u00a0" ? Wide(font, size, new string('\u00a0', 32)) / 32 : font.GetStringSize(text, HorizontalAlignment.Left, -1, size).X;

    /// <summary>A line that a control draws itself at <paramref name="x"/>, as it can be shown in <paramref name="room"/> and between the edges.</summary>
    public static string Words(Control on, Font font, int size, string text, float x, float room = float.PositiveInfinity)
    {
        if (!on.HasMeta(Known + "_own")) { on.SetMeta(Known + "_own", true); on.TreeExited += () => { Drawn.Remove(on); Around.Remove(on); }; }
        ulong frame = Engine.GetProcessFrames();
        if (!Drawn.TryGetValue(on, out var drawn) || drawn.Frame != frame) Drawn[on] = drawn = (frame, Window(on));
        return WholeNumbers.Line(text, part => Wide(font, size, part), drawn.Seen.Left - x, Math.Min(room, drawn.Seen.Right - x)) ?? text;
    }

    /// <summary>Whether a mark's word at <paramref name="x"/> can be shown: one that an edge cuts is left out.</summary>
    public static bool Whole(CanvasItem on, Font font, int size, string text, float x) => on is not Control own || Words(own, font, size, text, x) == text;

    /// <summary>A text in at most <paramref name="most"/> lines of <paramref name="room"/> pixels, as they can be shown.</summary>
    public static string Flow(Font font, int size, string text, float room, int most) => Lines(font, size, text, 0, room, room, most, HorizontalAlignment.Left, false) ?? text;

    /// <summary>A chip among others in a row: its words wrap, in a line of their own where fewer than <paramref name="least"/> pixels are left.</summary>
    public static void Wrap(PanelContainer chip, float least)
    {
        Label words = chip.GetChild<Label>(0); words.AutowrapMode = TextServer.AutowrapMode.WordSmart; words.UpdateMinimumSize();
        (chip.CustomMinimumSize, chip.SizeFlagsHorizontal) = (new Vector2(least, 0), Control.SizeFlags.ExpandFill);
    }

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

    // What the engine keeps on one line.
    private static readonly Regex Parts = new(@"[^\s\-/]+[\-/]?");

    private static string? Lines(Font font, int size, string text, float left, float right, float room, int most, HorizontalAlignment side, bool folds = true)
    {
        double Of(string part) => Wide(font, size, part);
        string whole = text; bool ended = left <= 0 && right < room && right > Of(WholeNumbers.More) && side is HorizontalAlignment.Left or HorizontalAlignment.Fill;
        // Lines that an edge ends are as long as it lets them be. One who has scrolled sideways sees them as they are.
        double own = folds ? room : double.PositiveInfinity; if (ended) room = right;
        // A number that is wider than the lines would be broken into two. A name that the label itself is too narrow for goes on in the next line,
        // and a word that only the edge leaves no room for ends there, as each does on a key's cap. No sign is wider than twice its size.
        foreach ((int from, int to) in WholeNumbers.Of(text).Reverse()) if (Of(text[from..to]) > room + FullText.Slack) text = text[..from] + WholeNumbers.More + text[to..];
        if (own > room) foreach (Match part in Parts.Matches(text).Reverse()) if (part.Length * size * 2 > room && Of(part.Value) is var wide && wide > room + FullText.Slack && wide <= own + FullText.Slack) text = text[..part.Index] + WholeNumbers.Line(part.Value, Of, 0, room) + text[(part.Index + part.Length)..];
        if (!ended && left <= 0 && right >= room && (most <= 0 && !text.Any(char.IsAsciiDigit) || !text.Contains('\n') && Of(text) <= room)) return text == whole ? null : text;
        TextParagraph flow = Paragraph(font, size, text, room); var numbers = WholeNumbers.Of(text).ToArray(); var begun = new List<int>();
        // Where a line would end within a number, the number begins the next one.
        for (int i = 0; numbers.Length > 0 && i < flow.GetLineCount(); i++)
        {
            Vector2I row = flow.GetLineRange(i); int at = Array.FindIndex(numbers, number => number.From > row.X && number.From < row.Y && row.Y < number.To);
            if (at < 0) continue;
            begun.Add(numbers[at].From); text = text[..numbers[at].From] + "\n" + text[numbers[at].From..]; numbers = WholeNumbers.Of(text).ToArray();
            flow.Dispose(); flow = Paragraph(font, size, text, room);
        }
        using TextParagraph rows = flow;
        int count = flow.GetLineCount(); bool over = most > 0 && count > most;
        if (!ended && !over && left <= 0 && right >= room) return text == whole ? null : text;
        var lines = new List<string>();
        for (int i = 0; i < (over ? most : count); i++)
        {
            Vector2I part = flow.GetLineRange(i);
            string line = (over && i == most - 1 ? string.Concat(text[part.X..].Where((_, sign) => !begun.Contains(part.X + sign))) : text[part.X..part.Y]).Trim().Replace('\n', ' ');
            double from = side switch { HorizontalAlignment.Center => Math.Max(0, room - Of(line)) / 2, HorizontalAlignment.Right => Math.Max(0, room - Of(line)), _ => 0 };
            lines.Add(WholeNumbers.Line(line, Of, left - from, Math.Min(room, right) - from, side != HorizontalAlignment.Left) ?? line);
        }
        return string.Join("\n", lines) is var shown && shown == whole ? null : shown;
    }

    // What the control shows of its text now, or null: all of it. seen is from where to where it can be seen (Window).
    private static string? Shown(Control control, string text, (float Left, float Right) seen)
    {
        bool clips = Clips(control), flows = Flows(control);
        // A single sign is an icon.
        if (text.Length < 2 || !clips && !flows && seen.Left <= 0 && seen.Right >= control.Size.X || Away(seen, control.Size.X) || !control.IsVisibleInTree()) return null;
        Font font = control.GetThemeFont("font"); int size = control.GetThemeFontSize("font_size"); StyleBox style = control.GetThemeStylebox("normal");
        (float left, float right) = seen;
        float before = style.GetMargin(Side.Left), room = control.Size.X - style.GetMinimumSize().X; HorizontalAlignment side;
        if (control is Label label)
        {
            side = label.HorizontalAlignment;
            if (flows) return Lines(font, size, text, left - before, right - before, room, label.MaxLinesVisible, side);
        }
        else if (control is LineEdit field) side = field.Alignment;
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
        using var lap = Laps.In("numbers");
        string text = TextOf(control); string? shown; (float Left, float Right) seen = control.IsVisibleInTree() ? Window(control) : (0, float.PositiveInfinity);
        float wide = control.Size.X;
        ulong frame = Engine.GetProcessFrames(); ulong? edge = seen.Left > Hair && seen.Left < wide || seen.Right > 0 && seen.Right < wide - Hair ? frame : null;
        var asked = (text, wide, seen, control.GetThemeFontSize(FontSize));
        bool known = Told.TryGetValue(control, out var told) && told.Asked == asked;
        // A field draws what one typed in it itself.
        if (!drawn && !known && control is LineEdit) { control.QueueRedraw(); return; }
        Told[control] = (asked, shown = !drawn && known ? told.Shown : Shown(control, text, seen), edge);
        if ((shown ?? text) == control.Atr(text) && (shown != null || !Cut.Contains(control))) return;
        // What is said can move what is around it, which draws the control again. More than a few times in a frame waits for the next one.
        (ulong Frame, int Times) said = Said.GetValueOrDefault(control);
        if (said.Frame == frame && said.Times >= 4) { moved = true; return; }
        Said[control] = (frame, said.Frame == frame ? said.Times + 1 : 1);
        // Not while it is drawn: the engine would not draw it again. It is still the same frame.
        Callable.From(() => { if (IsInstanceValid(control) && control.IsInsideTree() && TextOf(control) == text) { if (shown == null) Cut.Remove(control); else Cut.Add(control); Say(control, shown); Again(control); } }).CallDeferred();
    }

    /// <summary>What a field shows where its text does not fit, or null: its text, as the engine draws it, and always while one types in it.</summary>
    public static string? Line(LineEdit field)
    {
        if (field.HasFocus() || field.Secret || field.Text.Length == 0 || field.Alignment != HorizontalAlignment.Left) return null;
        Font font = field.GetThemeFont("font"); int size = field.GetThemeFontSize("font_size"); StyleBox style = field.GetThemeStylebox("normal");
        (float left, float right) = Window(field); if (Away((left, right), field.Size.X)) return null;
        float before = style.GetMargin(Side.Left);
        return WholeNumbers.Line(field.Text, part => Wide(font, size, part), left - before, Math.Min(field.Size.X - style.GetMinimumSize().X, right - before));
    }

    // The engine has drawn the field by now, in the ink that it had. Where that was the wrong one, the field is drawn again within the same frame.
    private static void Field(LineEdit field)
    {
        string? shown = Line(field); bool clear = field.HasMeta(Known + Inks[0]);
        if (field.HasMeta(Under)) Callable.From(() => { if (IsInstanceValid(field)) Again(field); }).CallDeferred();
        if (clear != (shown != null)) Callable.From(() => Ink(field)).CallDeferred();
        else if (shown != null)
        {
            Font font = field.GetThemeFont("font"); int size = field.GetThemeFontSize("font_size");
            var at = new Vector2(field.GetThemeStylebox("normal").GetMargin(Side.Left), (field.Size.Y - font.GetHeight(size)) / 2 + font.GetAscent(size));
            field.DrawString(font, at, shown, HorizontalAlignment.Left, -1, size, field.GetMeta(Known + Inks[field.Editable ? 0 : 1]).AsColor());
        }
    }

    // A field that shows less than its text has a clear ink. Never called while the field is drawn: the engine would not draw it again.
    // anew: the theme gave it other colours, or its panel did, which are then the ones to draw with.
    private static void Ink(LineEdit field, bool anew = false)
    {
        if (!IsInstanceValid(field) || !field.IsInsideTree()) return;
        bool clear = Line(field) != null, was = field.HasMeta(Known + Inks[0]); field.SetMeta(Inking, true);
        foreach (string name in Inks)
        {
            string own = Known + "_own_" + name;
            if (was && (anew || !clear))
            {
                Color now = field.GetThemeColor(name);
                if (now.A > 0) field.SetMeta(own, true); else if (field.HasMeta(own)) field.AddThemeColorOverride(name, field.GetMeta(Known + name).AsColor()); else field.RemoveThemeColorOverride(name);
                field.RemoveMeta(Known + name);
            }
            if (clear && (anew || !was))
            {
                if (!was && field.HasThemeColorOverride(name)) field.SetMeta(own, true);
                Color ink = field.GetThemeColor(name); field.SetMeta(Known + name, ink); field.AddThemeColorOverride(name, ink with { A = 0 });
            }
            else if (field.HasMeta(own)) field.RemoveMeta(own);
        }
        field.RemoveMeta(Inking); field.QueueRedraw();
    }

    private static void Say(Control control, string? shown)
    {
        string text = TextOf(control), domain = Known + ":" + control.GetInstanceId(); Font font = control.GetThemeFont("font"); int size = control.GetThemeFontSize(FontSize);
        // A text that gives its control the width keeps it, or what is cut would fit, and be whole and too wide again.
        if (shown != null && !Clips(control) && !Flows(control))
        {
            float now = control.CustomMinimumSize.X, was = Widths.TryGetValue(control, out var kept) && now == kept.Held ? kept.Was : now;
            float held = Math.Max(was, control.GetMinimumSize().X - Widest(font, size, control.Atr(text)) + Widest(font, size, text));
            Widths[control] = (was, held); if (now != held) control.CustomMinimumSize = control.CustomMinimumSize with { X = held };
        }
        else if (Widths.Remove(control, out var width) && control.CustomMinimumSize.X == width.Held) control.CustomMinimumSize = control.CustomMinimumSize with { X = width.Was };
        // A label has a tooltip where the pointer finds it, and takes the pointer only where its panel has it already.
        if (shown != null && control is Label { MouseFilter: Control.MouseFilterEnum.Ignore } && control.GetParent() is Container { MouseFilter: not Control.MouseFilterEnum.Ignore }) { control.MouseFilter = Control.MouseFilterEnum.Pass; control.SetMeta(Listens, true); }
        else if (shown == null && control.HasMeta(Listens)) { control.RemoveMeta(Listens); control.MouseFilter = Control.MouseFilterEnum.Ignore; }
        if (shown == null) { control.SetTranslationDomainInherited(); TranslationServer.RemoveDomain(domain); return; }
        TranslationDomain words = TranslationServer.GetOrAddDomain(domain); words.Clear();
        // An empty translation is none.
        var one = new Translation(); one.AddMessage(text, shown.Length == 0 ? "\u00a0" : shown); words.AddTranslation(one);
        if (control.GetTranslationDomain() != domain) control.SetTranslationDomain(domain); else control.Notification((int)NotificationTranslationChanged);
    }
}
