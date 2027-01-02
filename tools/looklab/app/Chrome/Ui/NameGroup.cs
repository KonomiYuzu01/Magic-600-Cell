using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// Q3.1: the short name of one control, shown while its key is not known yet. The mark is a part of the control, so it goes where the
// control goes, and it finds the line of buttons that it stands in by itself (NameGroup).
public abstract partial class NameMark : Node
{
    public string Key { get; protected set; } = "";
    public bool Shown { get; private set; }
    internal ButtonNames Names { get; private protected set; } = null!;
    private NameGroup? line;

    // The least size of the control with the name and without it.
    internal abstract Vector2 Room(bool named);
    private protected abstract void Draw(bool named);

    internal void Show(bool named) { if (Shown != named) { Shown = named; Draw(named); } else if (named) Fit(); }
    // The name stands, and its letters or the button's edges may have another size now.
    private protected virtual void Fit() { }
    internal void Join()
    {
        if (line != null || !IsInsideTree() || GetParent() is not Control control || NameGroup.Of(control) is not { } found) return;
        (line = found).Add(this);
    }
    private protected void Again() => line?.Queue();

    // A parent takes no child while its own children enter the tree, so the line is looked for after that.
    public override void _EnterTree() => Callable.From(() => { if (IsInstanceValid(this)) Join(); }).CallDeferred();
    public override void _ExitTree() { line?.Remove(this); line = null; }
}

// The name below a button's icon, or at its right where the style says so (ControlRecipe.NamesBeside). The button draws both itself, in the ink that its state gives a text: off, lit or under the pointer,
// whenever that state comes, and in a colour that its owner set.
public sealed partial class IconMark : NameMark
{
    private SignIcon? sign; private int pad; private string quiet = ""; private Vector2 least, bare;
    public string Word { get; private set; } = "";
    // The ink of the last drawing.
    public Color Drawn { get; private set; }
    private Button Button => GetParent<Button>();

    public static IconMark? Of(Button button)
    {
        for (int i = button.GetChildCount(true) - 1; i >= button.GetChildCount(); i--) if (button.GetChild(i, true) is IconMark mark) return mark;
        return null;
    }

    // The button stands with its icon alone; `word` is the name that it has below it until its key is known.
    internal static void Put(Button button, string key, string word, SignIcon? sign, TokenSet tokens)
    {
        IconMark? mark = Of(button); bool made = mark == null;
        if (mark == null) { mark = new IconMark { Name = "ShortName" }; button.AddChild(mark, false, InternalMode.Back); button.Draw += mark.Paint; button.ThemeChanged += mark.Again; }
        (mark.Key, mark.Word, mark.sign, mark.pad, mark.Names) = (key, word, sign, tokens.Px("space.1"), tokens.ButtonNames);
        if (!made) mark.Again();
    }

    internal static void Drop(Button button)
    {
        if (Of(button) is not { } mark) return;
        mark.Show(false); button.Draw -= mark.Paint; button.ThemeChanged -= mark.Again; button.RemoveChild(mark); mark.QueueFree();
    }

    // The constant of a type of button whose names stand beside the sign, in the letters of the type with this end to its name. A theme that says neither has
    // them below. The engine says of every type that it has letters, so these are not what is asked.
    public const string BesideType = "Name", BesideConstant = "names_beside";
    private string Own => (Button.ThemeTypeVariation.IsEmpty ? "Button" : Button.ThemeTypeVariation.ToString()) + BesideType;
    private bool Beside => sign != null && Button.HasThemeConstant(BesideConstant, Own);
    private float Gap => 1.5f * pad;

    private (Font Font, int Size) Letters() => Beside ? (Button.GetThemeFont("font", Own), Button.GetThemeFontSize("font_size", Own)) : (Button.GetThemeFont("font", "MicroLabel"), Button.GetThemeFontSize("font_size", "MicroLabel"));

    internal override Vector2 Room(bool named)
    {
        if (!named) return Shown ? bare : Button.GetCombinedMinimumSize();
        (Font font, int small) = Letters(); Vector2 rest = Button.GetThemeStylebox("normal").GetMinimumSize();
        float wide = font.GetStringSize(Word, HorizontalAlignment.Left, -1, small).X, high = font.GetHeight(small);
        if (sign == null) return new Vector2(wide + rest.X, high + rest.Y).Ceil();
        if (Beside) return new Vector2(sign.Own + Gap + wide + rest.X, Math.Max(high, sign.Own) + rest.Y).Ceil();
        return new Vector2(Math.Max(wide + 2 * pad, sign.Own + rest.X), high + sign.Own + 2 * pad).Ceil();
    }

    private protected override void Draw(bool named)
    {
        Button button = Button;
        if (named)
        {
            (bare, least, quiet) = (button.GetCombinedMinimumSize(), button.CustomMinimumSize, button.Text);
            (button.Text, button.Icon) = ("", null); Fit();
        }
        else { (button.Text, button.Icon) = (quiet, sign); button.CustomMinimumSize = least; }
        button.QueueRedraw();
    }

    private protected override void Fit() { Vector2 room = Room(true).Max(least); if (Button.CustomMinimumSize != room) Button.CustomMinimumSize = room; }

    private void Paint()
    {
        if (!Shown) return;
        Button button = Button; (Font font, int small) = Letters();
        Drawn = Signs.InkOf(button);
        if (Beside)
        {
            float line = font.GetHeight(small), at = MathF.Round((button.Size.X - sign!.Own - Gap - font.GetStringSize(Word, HorizontalAlignment.Left, -1, small).X) / 2);
            Signs.Draw(button.GetCanvasItem(), button, new Vector2(at, MathF.Round((button.Size.Y - sign.Own) / 2)), sign.Meaning, sign.Own); at += sign.Own + Gap;
            button.DrawString(font, new Vector2(at, MathF.Round((button.Size.Y - line) / 2) + font.GetAscent(small)), NumberKeeper.Words(button, font, small, Word, at), HorizontalAlignment.Left, -1, small, Drawn); return;
        }
        float high = sign?.Own ?? 0, top = (button.Size.Y - high - font.GetHeight(small)) / 2, from = (button.Size.X - font.GetStringSize(Word, HorizontalAlignment.Left, -1, small).X) / 2;
        button.DrawString(font, new Vector2(from, top + high + font.GetAscent(small)), NumberKeeper.Words(button, font, small, Word, from), HorizontalAlignment.Left, -1, small, Drawn);
        if (sign != null) Signs.Draw(button.GetCanvasItem(), button, new Vector2((button.Size.X - sign.Own) / 2, top), sign.Meaning, sign.Own);
    }
}

// A line of words that stands beside what it explains, by the same rule: the words of the orbit rail's bars.
public sealed partial class WordsMark : NameMark
{
    private Label Label => GetParent<Label>();

    internal static WordsMark Put(Label label, string key, ButtonNames names)
    {
        var mark = new WordsMark { Name = "Words", Key = key, Names = names }; label.Visible = false; label.AddChild(mark, false, InternalMode.Back);
        return mark;
    }
    internal void Say(string words, ButtonNames names) { Names = names; if (Label.Text == words) return; Label.Text = words; Again(); }

    internal override Vector2 Room(bool named) => named ? Label.GetCombinedMinimumSize() : Vector2.Zero;
    private protected override void Draw(bool named) => Label.Visible = named;
}

// One line of icon buttons, whose names come and go together (NameGroupState has the rule). A line is the row or the wrapping row that a
// button stands in, with the rows around that one; it needs no word from whoever builds it. Where the room is not the line's own, as in
// the bar at the top, the rails and the buttons beside a piece, the owner makes the group.
public sealed partial class NameGroup : Node
{
    private const string Meta = "name_group";
    private readonly List<NameMark> marks = new(); private readonly NameGroupState state = new(); private readonly HashSet<Node> above = new();
    private Control host = null!; private Control[] lines = null!; private Func<double>? wide; private Func<bool>? fits;
    private bool made, queued, left, cut; private Vector2 had; private ButtonNames? names;
    // What the pointer must have left before something moves, and the column whose lines give way where the window is low.
    private Control place = null!; private FitColumn? column;
    private readonly List<(GodotObject Of, StringName Signal)> heard = new();
    // How often the names were fitted in this frame. A name that takes away the room that it was given for would go on for ever: such a
    // line has its icons alone. `Fitted` counts them all, for the check that a window at rest does none of it.
    private ulong frame; private int tries; private const int Tries = 8;
    public static long Fitted { get; private set; }

    // `lines`: the parts of the host that need its width together. `wide`: the room, where the host has only what it needs. `fits`: the
    // owner's own answer whether the names have room.
    public static NameGroup On(Control host, Func<double>? wide = null, Func<bool>? fits = null, params Control[] lines) =>
        Made(host, new NameGroup { made = true, wide = wide, fits = fits, lines = lines.Length > 0 ? lines : new[] { host } });

    private static NameGroup Made(Control host, NameGroup group)
    {
        (group.host, group.Name) = (host, "Names"); host.SetMeta(Meta, group); host.AddChild(group, false, InternalMode.Back);
        return group;
    }

    internal static NameGroup? Of(Control control)
    {
        for (Node? at = control.GetParent(); at != null; at = at.GetParent())
            if (at.HasMeta(Meta) && at.GetMeta(Meta).As<NameGroup>() is { made: true } own) return own;
        if (control.GetParent() is not Control line) return null;
        while (line is HBoxContainer or HFlowContainer && line.GetParent() is Control up and (HBoxContainer or HFlowContainer)) line = up;
        return line.HasMeta(Meta) ? line.GetMeta(Meta).As<NameGroup>() : Made(line, new NameGroup { lines = new[] { line } });
    }

    internal void Add(NameMark mark) { marks.Add(mark); Watch(mark.Names); Queue(); }
    internal void Remove(NameMark mark) { marks.Remove(mark); Queue(); }

    private void Watch(ButtonNames? now)
    {
        if (ReferenceEquals(names, now)) return;
        if (names != null) names.Changed -= Queue;
        names = now;
        if (names != null) names.Changed += Queue;
    }

    public override void _EnterTree()
    {
        SetProcessInput(false); left = false;
        for (Node? at = host.GetParent(); at != null; at = at.GetParent()) if (at is ScrollContainer scroll) { Hear(scroll, Control.SignalName.Resized); if (ReferenceEquals(place, null) || place == host) place = scroll; }
        place ??= host;
        for (Control at = host; at.GetParent() is Control up; at = up) if (up is FitColumn found) { if (!found.IsMain(at)) { column = found; Hear(found, Container.SignalName.SortChildren); } break; }
        Hear(host, Control.SignalName.Resized); Hear(host, Control.SignalName.MinimumSizeChanged); foreach (Control line in lines) if (line != host) Hear(line, Control.SignalName.MinimumSizeChanged);
        if (marks.Count > 0) Watch(marks[0].Names);
        Queue();
    }

    private void Hear(GodotObject of, StringName signal) { of.Connect(signal, Callable.From(Queue)); heard.Add((of, signal)); }

    public override void _ExitTree()
    {
        // The frame is laid out anew, and the line that takes this one's place shows what this one did.
        if (names != null && On(Mouse) && place.GetGlobalRect() is var box) names.Hold(new HeldNames(box.Position.X, box.Position.Y, box.End.X, box.End.Y, new Dictionary<string, FaceStep>(state.Steps, StringComparer.Ordinal)));
        foreach (var (of, signal) in heard) if (IsInstanceValid(of)) of.Disconnect(signal, Callable.From(Queue));
        heard.Clear(); Watch(null); (place, column) = (null!, null);
    }

    public override void _Notification(int what)
    {
        if (what == NotificationWMMouseExit) { left = true; if (state.Waits) Queue(); }
        else if (what == NotificationWMMouseEnter) left = false;
    }

    // Heard only while a change waits for the pointer to leave.
    public override void _Input(InputEvent @event) { if (@event is InputEventMouseMotion move && !On(move.GlobalPosition)) Queue(); }

    private Vector2 Mouse => host.GetViewport().GetMousePosition();
    private bool On(Vector2 mouse) => !left && host.IsVisibleInTree() && (place.GetGlobalRect().HasPoint(mouse) || Held(mouse) != null);
    private HeldNames? Held(Vector2 mouse) => names?.HeldAt(left ? null : (mouse.X, mouse.Y), marks.Select(mark => mark.Key));

    // Drawn once in a frame, after everything that is laid out by then.
    internal void Queue()
    {
        if (queued || !IsInstanceValid(this) || !IsInsideTree() || tries > Tries && frame == Engine.GetProcessFrames()) return;
        queued = true; Callable.From(() => { if (IsInstanceValid(this)) Dress(); }).CallDeferred();
    }

    // Each control under the host has found its group, also before the line has its place in the window.
    private void Gather(Node of) { foreach (Node child in of.GetChildren(true)) if (child is NameMark mark) mark.Join(); else Gather(child); }

    // The least size of the host with every name.
    public Vector2 Named() { Gather(host); Path(); return Grown(host, _ => FaceStep.Named); }

    public void Now() { Gather(host); Dress(); }

    private void Dress()
    {
        using var lap = Laps.In("names, dress");
        queued = false;
        if (!IsInsideTree() || marks.Count == 0 || names == null) return;
        Fitted++; if (frame != Engine.GetProcessFrames()) (frame, tries) = (Engine.GetProcessFrames(), 0);
        tries++;
        Vector2 room = Available();
        if (room.X <= 0 || column != null && room.Y <= 0) return; // not laid out yet: its size brings it here again
        Vector2 mouse = Mouse; bool on = On(mouse), first = state.Steps.Count == 0;
        if (Held(mouse) is { } held) state.Take(held.Steps);
        Path(); state.Sync(names, marks.Select(mark => mark.Key).Distinct().ToArray(), on && (first || had.IsEqualApprox(room)), step => tries <= Tries && Fits(step, room));
        had = room;
        foreach (NameMark mark in marks.ToArray()) mark.Show(state.Shown(mark.Key) == FaceStep.Named);
        SetProcessInput(state.Waits);
    }

    private bool Fits(Func<string, FaceStep> step, Vector2 room)
    {
        if (fits != null) return fits();
        if (cut || lines.Sum(line => Grown(line, step).X) > room.X + .5f) return false;
        return column == null || column.NaturalHeight() + Grown(host, step).Y - host.GetCombinedMinimumSize().Y <= room.Y + 1;
    }

    // The width that the line can have where it stands, and the height of its column. `cut`: what stands beside the names has not its room
    // already, and the line ends outside of what is seen.
    private Vector2 Available()
    {
        cut = false;
        if (fits != null) return Vector2.One;
        if (wide != null) return new Vector2((float)wide(), 0);
        if (host.Size.X <= 0) return Vector2.Zero;
        // A line that takes only what it needs stands in a parent that may have more.
        Control own = host; while (!own.SizeFlagsHorizontal.HasFlag(Control.SizeFlags.Fill) && own.GetParent() is Container up and not ScrollContainer) own = up;
        // One that no container lays out grows as it needs, where its anchors leave it free.
        float from = host.GlobalPosition.X, to = own.GetParent() is Control on and not Container && own.AnchorLeft == own.AnchorRight ? on.GetGlobalRect().End.X : own.GetGlobalRect().End.X;
        for (Node? at = host.GetParent(); at != null; at = at.GetParent())
        {
            if (at is not ScrollContainer scroll) continue;
            // The room beside the bar, whether it shows or not: else a name would bring the bar, and the bar would take the name away.
            float bar = scroll.VerticalScrollMode is ScrollContainer.ScrollMode.Disabled or ScrollContainer.ScrollMode.ShowNever ? 0 : scroll.GetVScrollBar().GetCombinedMinimumSize().X;
            cut |= scroll.GetGlobalRect() is var seen && host.GlobalPosition.X + scroll.ScrollHorizontal + host.Size.X > seen.End.X - (scroll.GetVScrollBar().Visible ? bar : 0) + .5f;
            from += scroll.ScrollHorizontal; to = Math.Min(to + scroll.ScrollHorizontal, scroll.GetGlobalRect().End.X - bar);
        }
        return new Vector2(Math.Min(to, host.GetViewportRect().Size.X) - from, column?.Size.Y ?? 0);
    }

    private void Path()
    {
        above.Clear();
        foreach (NameMark mark in marks) for (Node? at = mark.GetParent(); at != null && above.Add(at) && at != host; at = at.GetParent()) { }
    }

    // The least size of a control if the marks inside had these steps.
    private Vector2 Grown(Control of, Func<string, FaceStep> step)
    {
        if (!above.Contains(of)) return of.GetCombinedMinimumSize();
        if (marks.FirstOrDefault(mark => mark.GetParent() == of) is { } own) return own.Room(step(own.Key) == FaceStep.Named);
        var parts = of.GetChildren().OfType<Control>().Where(child => !child.IsSetAsTopLevel() && (child.Visible || marks.Any(mark => mark is WordsMark && mark.GetParent() == child)))
            .Select(child => (Now: child.Visible ? child.GetCombinedMinimumSize() : Vector2.Zero, Then: Grown(child, step))).Where(part => part.Then != Vector2.Zero || part.Now != Vector2.Zero).ToArray();
        if (parts.Length == 0) return of.GetCombinedMinimumSize();
        float wide = parts.Max(part => part.Then.X), high = parts.Max(part => part.Then.Y); Vector2 all;
        switch (of)
        {
            case HBoxContainer: all = new Vector2(parts.Sum(part => part.Then.X) + of.GetThemeConstant("separation") * (parts.Length - 1), high); break;
            case VBoxContainer: all = new Vector2(wide, parts.Sum(part => part.Then.Y) + of.GetThemeConstant("separation") * (parts.Length - 1)); break;
            case HFlowContainer:
                float at = 0, tall = 0, down = 0;
                foreach (Vector2 part in parts.Select(part => part.Then))
                {
                    if (at > 0) at += of.GetThemeConstant("h_separation");
                    if (at + part.X > of.Size.X && at > 0 && of.Size.X > 0) { down += tall + of.GetThemeConstant("v_separation"); at = tall = 0; }
                    at += part.X; tall = Math.Max(tall, part.Y);
                }
                all = new Vector2(wide, down + tall); break;
            case PanelContainer: all = new Vector2(wide, high) + of.GetThemeStylebox("panel").GetMinimumSize(); break;
            // Anything else has its contents one above the other, with a margin of its own.
            default: all = new Vector2(wide, high) + of.GetCombinedMinimumSize() - new Vector2(parts.Max(part => part.Now.X), parts.Max(part => part.Now.Y)); break;
        }
        return all.Max(of.CustomMinimumSize);
    }
}
