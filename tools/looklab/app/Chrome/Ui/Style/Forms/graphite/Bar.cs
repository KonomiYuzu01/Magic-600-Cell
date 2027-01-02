using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The bar of `graphite` (GRAPHITE.5): everything in it stands on the block itself at one height. The rooms, and the two steps, lie as one set of keys in a tray;
// the finder is a field, the clock a well, and what a person seldom needs waits behind the last key (BarSays). No control is made or taken away: each keeps its
// name and its words for a reader, and those that take the focus keep their order.
public sealed class GraphiteBar : IBarForm
{
    private const double Rim = 2;
    private readonly BarSays says; private readonly BakedBox tray; private readonly Rgb tone;
    public GraphiteBar(string part, StyleForm form, StyleLook look)
    {
        says = BarSays.Read(form.With is { } with && with.TryGetProperty("bar", out var bar) ? bar : null);
        ControlRecipe recipe = ControlRecipe.Read(part, form with { With = null }, look); tray = new BakedBox(recipe.Layers(ControlPiece.Body, PartStates.Rest).ToArray()); tone = recipe.Tone(ControlPiece.Body, PartStates.Rest);
    }
    public PartOutline Outline(PartSize size) => PartOutline.Box(size);
    public IReadOnlyList<PaneRect> Room(PartSize size) => new[] { new PaneRect(0, 0, size.Width, size.Height) };
    public PartPoint Point(string name, PartSize size) => new(size.Width / 2f, size.Height / 2f);
    public IDisposable Lay(BarParts bar) => new Laid(this, bar);

    // One well below keys that stand side by side.
    private void Tray(Control on, IEnumerable<Control> keys, float scale)
    {
        Rect2? all = null; foreach (Control key in keys.Where(key => key.Visible)) all = all?.Merge(key.GetRect()) ?? key.GetRect(); if (all is not { } at || at.Size.X < 1) return;
        at = at.Grow(MathF.Round((float)Rim * scale)); if (!tray.Show(on.GetCanvasItem(), at, on)) on.DrawRect(at, ChromeBody.Engine(tone));
    }

    private sealed class Laid : IDisposable
    {
        private const string Open = "bar_open";
        private readonly GraphiteBar by; private readonly BarParts bar; private readonly TokenSet tokens; private readonly HBoxContainer tools; private readonly float scale, high;
        // What is undone in the controls that outlive this bar, and those that wait behind the last key.
        private readonly Dictionary<Control, Action> back = new(); private readonly HashSet<Control> folded = new(); private readonly Button more; private readonly Label? name; private readonly Control[] rooms;
        private bool queued, works, gone; private StepButtons? stepped;

        public Laid(GraphiteBar by, BarParts bar)
        {
            (this.by, this.bar, tokens, tools) = (by, bar, bar.Frame.Tokens, bar.Frame.BarTools); scale = (float)tokens.DisplayScale; high = MathF.Round((float)by.says.High * scale);
            Control? apart = null;
            try
            {
                var was = (tools.SizeFlagsVertical, tools.CustomMinimumSize); back[tools] = () => { (tools.SizeFlagsVertical, tools.CustomMinimumSize) = was; tools.RemoveThemeConstantOverride("separation"); };
                (tools.SizeFlagsVertical, tools.CustomMinimumSize) = (Control.SizeFlags.ShrinkCenter, new Vector2(0, high)); tools.AddThemeConstantOverride("separation", tokens.Px("space.4")); bar.Tracks.SizeFlagsVertical = Control.SizeFlags.ShrinkCenter; bar.Row.SizeFlagsVertical = bar.Right.SizeFlagsVertical = Control.SizeFlags.ExpandFill;
                rooms = bar.Row.GetChildren().OfType<Button>().Where(tab => tab.HasMeta("workspace")).ToArray<Control>(); name = bar.Row.GetChildren().OfType<Label>().FirstOrDefault(); if (name != null) name.ThemeTypeVariation = "TitleLabel";
                foreach (Control one in bar.Row.GetChildren().OfType<Control>())
                {
                    if (one is VSeparator) one.Visible = false; else one.SizeFlagsVertical = Control.SizeFlags.ShrinkCenter;
                    if (one is Button or LineEdit) one.CustomMinimumSize = new Vector2(one.CustomMinimumSize.X, high);
                }
                foreach (Button room in rooms) { string said = Said(room), words = IconMark.Of(room)?.Word ?? said; ChromeIcons.Bare(room); room.Text = words; if (words != said) room.AccessibilityName = said; }
                bar.Row.Draw += PaintRooms; bar.Row.SortChildren += bar.Row.QueueRedraw;
                more = ChromeWidgets.Tool(BarSays.MoreWord, "", true); more.Name = BarSays.MoreName; more.FocusMode = Control.FocusModeEnum.All; more.SizeFlagsVertical = Control.SizeFlags.ShrinkCenter; more.CustomMinimumSize = new Vector2(0, high);
                more.SetPressedNoSignal(tools.GetMeta(Open, false).AsBool()); more.Toggled += on => { tools.SetMeta(Open, on); Fold(); }; bar.Right.AddChild(more); bar.Right.MoveChild(more, tools.GetIndex() + 1);
                // What is said in the free room of the bar ends before the first tool.
                apart = new Control { CustomMinimumSize = new Vector2(tokens.Px("space.3"), 0), MouseFilter = Control.MouseFilterEnum.Ignore }; bar.Right.AddChild(apart); bar.Right.MoveChild(apart, 0);
                tools.ChildOrderChanged += Queue; bar.Frame.Recoloured += Queue; bar.Frame.Redressed += Queue; bar.Tracks.Resized += Align; bar.Right.MinimumSizeChanged += Align; bar.Row.MinimumSizeChanged += Align;
                Dress(); Queue();
            }
            catch
            {
                // What it did is taken back, as at the end of the bar, and what it added to the bar goes; then the fault goes on to the caller.
                Dispose(); foreach (Control? added in new Control?[] { more, apart }) if (added != null && GodotObject.IsInstanceValid(added)) { added.GetParent()?.RemoveChild(added); added.QueueFree(); }
                throw;
            }
        }

        private static string Said(Button button) => button.AccessibilityName.Length > 0 ? button.AccessibilityName : button.Text;
        private void PaintRooms() { if (!gone) by.Tray(bar.Row, rooms, scale); }

        // The host adds its tools one by one and writes on them again after a rebuild: they are dressed once, when it is done.
        private void Queue() { if (queued || works || gone) return; queued = true; Callable.From(() => { queued = false; if (!gone && GodotObject.IsInstanceValid(bar.Bar)) Safe.Raise(Dress); }).CallDeferred(); }

        private void Dress()
        {
            works = true;
            try
            {
                foreach (Control one in tools.GetChildren().OfType<Control>().ToArray())
                {
                    string called = one.Name.ToString();
                    if (one is ISigns signs && by.says.Signs.Contains(called) && back.TryAdd(one, () => signs.Signs = false)) signs.Signs = true;
                    if (one is StepButtons steps && steps != stepped) Steps(stepped = steps);
                    if (one is Button number && called == "OwnChangesNumber")
                    {
                        if (back.TryAdd(number, () => (number.ThemeTypeVariation, number.Icon) = ("ToolButton", null))) { number.ThemeTypeVariation = "BarChanges"; number.Icon = new SignIcon("panel.tune", tokens.Px("icon.small")); }
                    }
                    if (one is Button find && called == BarSays.FindButton && by.says.Finder > 0)
                    {
                        if (find.GetNodeOrNull<FinderField>(FinderField.Called) is not { } field)
                        {
                            Node? after = find.GetIndex() + 1 < tools.GetChildCount() ? tools.GetChild(find.GetIndex() + 1) : null; field = new FinderField(MathF.Round((float)by.says.Finder * scale), tokens); find.AddChild(field); find.ThemeTypeVariation = "BarFinder";
                            back[find] = () =>
                            {
                                field.Undo(); find.RemoveChild(field); field.QueueFree(); find.ThemeTypeVariation = "ToolButton";
                                if (after != null && GodotObject.IsInstanceValid(after) && after.GetParent() == tools) tools.MoveChild(find, after.GetIndex() - (find.GetIndex() < after.GetIndex() ? 1 : 0));
                            };
                        }
                        field.Take(); if (find.GetIndex() != 0) tools.MoveChild(find, 0);
                    }
                }
                Fold(); Align();
            }
            finally { works = false; }
        }

        // Both steps are one set of keys, as the rooms are.
        private void Steps(StepButtons steps)
        {
            void paint() => by.Tray(steps, steps.GetChildren().OfType<Control>(), scale); void again() => steps.QueueRedraw(); Action? first = back.GetValueOrDefault(steps);
            steps.AddThemeConstantOverride("separation", (int)MathF.Round((float)Rim * scale)); steps.Draw += paint; steps.SortChildren += again; steps.QueueRedraw(); back[steps] = () => { first?.Invoke(); steps.RemoveThemeConstantOverride("separation"); steps.Draw -= paint; steps.SortChildren -= again; steps.QueueRedraw(); };
        }

        private void Fold()
        {
            bool open = more.ButtonPressed; more.TooltipText = open ? BarSays.LessTip : BarSays.MoreTip; Control? at = bar.Frame.IsInsideTree() ? bar.Frame.GetViewport().GuiGetFocusOwner() : null;
            foreach (Control one in by.says.Folds.Select(called => tools.GetNodeOrNull<Control>(called) ?? bar.Row.GetNodeOrNull<Control>(called)).OfType<Control>())
            {
                if (open) { if (folded.Remove(one)) one.Visible = true; continue; }
                // What the host has hidden is the host's.
                if (!one.Visible) continue; if (at != null && (one == at || one.IsAncestorOf(at))) more.GrabFocus(); folded.Add(one); one.Visible = false;
            }
            more.Visible = open || folded.Count > 0;
        }

        // The rooms begin where the views do, as far as the bar has the room for it in one line.
        private void Align()
        {
            if (gone || name == null || rooms.Length == 0 || by.says.Rooms <= 0) return; float room = BarFit.Room(bar.Tracks, bar.Frame); if (room <= 0) return;
            IShortForm[] forms = bar.Right.FindChildren("*", nameof(Control), true, false).OfType<IShortForm>().ToArray(); int between = bar.Row.GetThemeConstant("separation");
            float own = name.GetMinimumSize().X, left = bar.Row.GetCombinedMinimumSize().X - name.GetCombinedMinimumSize().X + own, right = bar.Right.GetCombinedMinimumSize().X + forms.Where(form => form.Short).Sum(form => form.Saved);
            float before = bar.Row.GetChildren().OfType<Control>().TakeWhile(one => one != rooms[0]).Where(one => one.Visible).Sum(one => (one == name ? own : one.GetCombinedMinimumSize().X) + between);
            // Where no view says it, the share of the window that the style has for it.
            float[] views = bar.Frame.Places?.Views.Select(view => (float)view.At.X).Where(x => x > 0 && x < bar.Frame.Size.X / 2).ToArray() ?? Array.Empty<float>(); float start = (views.Length > 0 ? views.Min() : (float)by.says.Rooms * bar.Frame.Size.X) - bar.Bar.GlobalPosition.X;
            var size = new Vector2(MathF.Floor(own + Math.Clamp(start + (float)Rim * scale - before, 0, Math.Max(0, room - left - right))), 0); if (name.CustomMinimumSize != size) name.CustomMinimumSize = size;
        }

        public void Dispose()
        {
            if (gone) return; gone = works = true;
            tools.ChildOrderChanged -= Queue; bar.Frame.Recoloured -= Queue; bar.Frame.Redressed -= Queue;
            foreach (Control one in folded) if (GodotObject.IsInstanceValid(one)) one.Visible = true;
            foreach (var (one, undo) in back) if (GodotObject.IsInstanceValid(one)) Safe.Raise(undo);
        }
    }
}

// The finder's field: the sign, the words and the keys of the button that opens it, out of the tip that the host keeps true. The button draws them itself, so its
// whole face is pressed. Where the bar has no room it is the sign again.
public sealed partial class FinderField : Control, IShortForm
{
    public const string Called = "FinderField";
    private readonly float wide; private readonly TokenSet tokens; private bool brief, hears; private SignIcon? sign; private (string Key, string Word)? named; private Vector2 least;
    public FinderField() : this(0, null!) { }
    public FinderField(float wide, TokenSet tokens) { (this.wide, this.tokens, Name, Visible, MouseFilter) = (wide, tokens, Called, false, MouseFilterEnum.Ignore); }
    private Button Button => GetParent<Button>();
    public bool Short { get => brief; set { if (brief == value) return; brief = value; Stand(); } }
    public float Saved { get; private set; }

    // The button as its host has it now. The host may have put its sign on it again.
    public void Take()
    {
        // The field says the words itself, so the short name of the sign goes until the field does.
        if (IconMark.Of(Button) is { } mark) { named = (mark.Key, mark.Word); IconMark.Drop(Button); }
        if (Button.Icon is SignIcon own) sign = own; if (sign == null) return;
        if (!hears) { hears = true; least = Button.CustomMinimumSize; Button.Draw += Paint; }
        Saved = Math.Max(0, wide - sign.Own - Button.GetThemeStylebox("normal").GetMinimumSize().X); Stand();
    }
    public void Undo() { if (!hears) return; hears = false; Button.Draw -= Paint; (Button.Icon, Button.CustomMinimumSize) = (sign, least); if (named is { } had) IconMark.Put(Button, had.Key, had.Word, sign, tokens); Button.QueueRedraw(); }

    private void Stand() { if (sign == null) return; Button.Text = ""; Button.Icon = brief ? sign : null; var size = new Vector2(brief ? 0 : wide, 0); if (Button.CustomMinimumSize != size) Button.CustomMinimumSize = size; Button.QueueRedraw(); }

    private void Paint()
    {
        if (brief || sign == null) return; Button button = Button; StyleBox box = button.GetThemeStylebox("normal"); (string words, string keys) = BarSays.Field(button.TooltipText); Font font = GetThemeFont("font", "BarFinder"); int px = GetThemeFontSize("font_size", "BarFinder");
        Color ink = Signs.InkOf(button); float left = box.GetMargin(Side.Left), right = button.Size.X - box.GetMargin(Side.Right), line = MathF.Round((button.Size.Y - font.GetHeight(px)) / 2) + font.GetAscent(px), gap = 2 * tokens.Px("space.1");
        Signs.Draw(button.GetCanvasItem(), button, new Vector2(left, MathF.Round((button.Size.Y - sign.Own) / 2)), sign.Meaning, sign.Own); left += sign.Own + gap;
        float ends = font.GetStringSize(keys, HorizontalAlignment.Left, -1, px).X; button.DrawString(font, new Vector2(right - ends, line), NumberKeeper.Words(button, font, px, keys, right - ends), HorizontalAlignment.Left, -1, px, ink);
        button.DrawString(font, new Vector2(left, line), NumberKeeper.Words(button, font, px, words, left, right - ends - gap - left), HorizontalAlignment.Left, right - ends - gap - left, px, ink);
    }
}
