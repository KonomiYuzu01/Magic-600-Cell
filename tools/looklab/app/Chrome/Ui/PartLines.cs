using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// What a part takes from the style that stands, for its own drawing. Nothing of it is kept.
internal static class PartDress
{
    public static Color Ink(string part, string role) => ChromeBody.Engine(PartStyles.Now.Ink(part, role));
    public static (Font Font, int Size) Face(string part, TextRole role, TokenSet tokens) { TextLook look = PartStyles.Now.Of(part).Type[role]; return (ChromeTheme.Face(tokens, look.Face, look.Weight >= 600), (int)Math.Round(look.Size)); }
    // Dresses the label in the part's face for the role. The font and its size measure what it will say.
    public static (Font Font, int Size) Wear(Label label, string part, TextRole role, Color ink, TokenSet tokens)
    {
        var (font, size) = Face(part, role, tokens); label.AddThemeFontOverride("font", font); label.AddThemeFontSizeOverride("font_size", size); label.AddThemeColorOverride("font_color", ink);
        return (font, size);
    }

    // The same for a field that is written in.
    public static void Wear2(TextEdit field, string part, TextRole role, Color ink, TokenSet tokens)
    {
        var (font, size) = Face(part, role, tokens); field.AddThemeFontOverride("font", font); field.AddThemeFontSizeOverride("font_size", size); field.AddThemeColorOverride("font_color", ink);
    }

    // A sentence below a list, in the width that there is.
    public static Label Says(string part, PartCell cell, TokenSet tokens)
    {
        Label label = ChromeWidgets.Text(cell.Text); (label.AutowrapMode, label.SizeFlagsHorizontal) = (TextServer.AutowrapMode.WordSmart, Control.SizeFlags.ExpandFill);
        if (!PartStyles.Stands) return label;
        Wear(label, part, cell.Type, Ink(part, cell.Ink), tokens);
        return label;
    }
}

// The round of the ADR changes, P5: a part's list (PartRows.cs), drawn as one control of which only the rows in sight are drawn. Its look
// is the style's alone: inks, type, gaps, and the form of the switch where the style draws one. The arrows go through the rows, left and
// right through what can be pressed in one, Enter acts, and Tab goes on. Nothing moves under the pointer (HeldLines).
public sealed partial class PartLines : Control, IKeepsKeys
{
    private static readonly string[] Moves = { "Up", "Down", "Left", "Right", "Home", "End", "PageUp", "PageDown", "Enter", "Kp Enter" };
    private const int Jump = 8, DragFrom = 6;
    private readonly string part; private readonly Func<TokenSet> tokens; private readonly Func<string, bool> own;
    private IReadOnlyList<PartLine> wanted = [], shown = [];
    // Where each row stands, and the width that they were laid out for.
    private (float Top, float High)[] at = []; private float laid = -1, labels;
    private string? under; private string? cell; private bool waits;
    private (PartLine Row, Vector2 From, bool Goes)? drag;

    // own: the keys that the part keeps beyond the list's, as they stand now.
    public PartLines(string part, string name, Func<TokenSet> tokens, Func<string, bool> own)
    {
        this.part = part; this.tokens = tokens; this.own = own; Name = name + "Rows"; FocusMode = FocusModeEnum.All; SizeFlagsHorizontal = SizeFlags.ExpandFill;
        Scroll = new ScrollContainer { Name = name + "Scroll", HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled, SizeFlagsVertical = SizeFlags.ExpandFill, SizeFlagsHorizontal = SizeFlags.ExpandFill }; Scroll.AddChild(this);
        MouseExited += () => { (under, cell) = (null, null); if (waits) Take(); QueueRedraw(); }; FocusEntered += () => { Chosen ??= shown.FirstOrDefault(row => row.Stop)?.Key; QueueRedraw(); }; FocusExited += QueueRedraw;
        Scroll.GetVScrollBar().ValueChanged += _ => { QueueRedraw(); Ends(); }; Scroll.Resized += () => { QueueRedraw(); Ends(); }; Resized += () => { if (Mathf.Abs(Size.X - laid) > .5f) Lay(); };
        PartStyles.Changed += Restyled;
    }

    public override void _Notification(int what) { if (what == NotificationPredelete) PartStyles.Changed -= Restyled; }
    private void Restyled() { if (IsInstanceValid(this)) Lay(); }

    public ScrollContainer Scroll { get; }
    // The row that the keys are at, by its key, and which of its presses, or -1 for the row itself.
    public string? Chosen { get; private set; }
    public int Act { get; private set; } = -1;
    public PartLine? Row => shown.FirstOrDefault(row => row.Key == Chosen && !row.Gone);
    // A press or Enter: on which row, and what.
    public event Action<PartLine, string>? Pressed;
    // A key of the part's own (own), for the row that the keys are at.
    public event Action<string>? Key;
    // The last row came into sight. A row was dragged out and let go at this point of the window.
    public event Action? End;
    public event Action<PartLine, Vector2>? Dropped;
    // A row was dragged and let go on another one of this list. The right button on a row, at this point of the screen.
    public event Action<PartLine, PartLine>? Laid;
    public event Action<PartLine, Vector2>? Menu;
    // Which rows can be dragged out.
    public Func<PartLine, bool> Drags { get; set; } = _ => false;

    // fresh: another page or another solve, of which no row stands for an earlier one.
    public void Show(IReadOnlyList<PartLine> rows, bool fresh = false)
    {
        wanted = rows;
        if (fresh) { (shown, Chosen, Act, drag, Scroll.ScrollVertical) = ([], null, -1, null, 0); }
        Take();
    }

    // The row of this key is the one that the keys are at, and is in sight.
    public void Choose(string key)
    {
        if (!shown.Any(row => row.Key == key && row.Stop)) return;
        if (Chosen != key) Act = -1;
        Chosen = key; Into(); QueueRedraw();
    }

    // Where a row stands in the list, for what a style lights there.
    public Rect2? Of(string key) => shown.Select((row, i) => (row, i)).Where(one => one.row.Key == key && one.i < at.Length).Select(one => (Rect2?)new Rect2(0, at[one.i].Top, Size.X, at[one.i].High)).FirstOrDefault();

    private void Take()
    {
        // Out of the window, or with the pointer elsewhere, nothing is held.
        string? held = under != null && IsVisibleInTree() && GetGlobalRect().HasPoint(GetGlobalMousePosition()) ? under : null;
        (shown, waits) = PartStyles.Stands ? HeldLines.Of(shown, wanted, held, row => High(row)) : (wanted, false);
        if (Chosen != null && !shown.Any(row => row.Key == Chosen)) { (Chosen, Act) = (shown.FirstOrDefault(row => row.Stop && Chosen.StartsWith(row.Key + "/", StringComparison.Ordinal))?.Key, -1); if (HasFocus()) Chosen ??= shown.FirstOrDefault(row => row.Stop)?.Key; }
        // The rows that stand on keep their heights too.
        if (!waits) Lay(); else QueueRedraw();
    }

    // ----- the look -----

    private Color Ink(string role) => PartDress.Ink(part, role);
    // The words over a group may be smaller than a heading, where the style's lists say so.
    private (Font Font, int Size) Face(TextRole role) => role == TextRole.Heading && RowGround.Head is { } small ? (PartDress.Face(part, TextRole.Label, tokens()).Font, small) : PartDress.Face(part, role, tokens());
    private (int Inset, int Gap) Room { get { Metrics of = PartStyles.Now.Of(part); return (Math.Max(of.Inset, RowGround.Form?.Margins?.Left ?? 0), of.Gap); } }
    private static bool Heads(PartLine row) => row.Cells.Count > 0 && row.Cells[0].Type == TextRole.Heading;
    private float Wide(PartCell one)
    {
        var (font, size) = Face(one.Type);
        if (one.Switch != SwitchSign.None) return font.GetHeight(size) * 1.8f;
        if (one.Icon != null) return font.GetHeight(size);
        return Mathf.Ceil(font.GetStringSize(one.Text, HorizontalAlignment.Left, -1, size).X);
    }

    // Where the cells of a row stand from left to right: the last text on the left has the rest of the line.
    private List<(PartCell Cell, float X, float Wide)> Cells(PartLine row, float width)
    {
        var (inset, gap) = Room; var placed = new List<(PartCell, float, float)>(); float left = inset + row.Step * 2 * gap, right = width - inset;
        foreach (PartCell one in row.Cells.Where(one => one.End).Reverse()) { float wide = Math.Min(Wide(one), Math.Max(0, right - left)); right -= wide; placed.Add((one, right, wide)); right -= 2 * gap; }
        PartCell[] before = row.Cells.Where(one => !one.End).ToArray();
        for (int i = 0; i < before.Length; i++)
        {
            float wide = before[i].Type == TextRole.Label && i == 0 ? labels : Wide(before[i]);
            if (i == before.Length - 1) wide = right - left; else wide = Math.Min(wide, right - left);
            wide = Math.Max(0, wide); placed.Add((before[i], left, wide)); left += wide + gap;
        }
        return placed;
    }

    // With the room round its words, and never lower than the style has a row. Over a group stands the cut from the one before it.
    private float High(PartLine row) => Math.Max(WordsHigh(row) + 2 * Room.Gap, RowGround.Least) + (RowGround.Form != null && Heads(row) ? Room.Gap : 0);

    private float WordsHigh(PartLine row)
    {
        float high = 0;
        foreach (var (one, _, wide) in Cells(row, Size.X))
        {
            var (font, size) = Face(one.Type);
            high = Math.Max(high, row.Wraps && one.Text.Length > 0 && wide > 1 ? font.GetMultilineStringSize(one.Text, HorizontalAlignment.Left, wide, size).Y : font.GetHeight(size));
        }
        return Mathf.Ceil(high);
    }

    private void Lay()
    {
        if (!PartStyles.Stands) return;
        laid = Size.X; labels = shown.Select(row => row.Cells.FirstOrDefault()).Where(one => one is { Type: TextRole.Label }).Select(one => Wide(one!)).DefaultIfEmpty().Max();
        at = new (float, float)[shown.Count]; float top = 0;
        for (int i = 0; i < at.Length; i++) { at[i] = (top, High(shown[i])); top += at[i].High; }
        if (!Mathf.IsEqualApprox(CustomMinimumSize.Y, top)) CustomMinimumSize = new Vector2(0, top);
        QueueRedraw(); Callable.From(Ends).CallDeferred();
    }

    private void Ends()
    {
        if (!IsInstanceValid(this) || !IsVisibleInTree() || at.Length == 0 || waits) return;
        if (at[^1].Top <= Scroll.ScrollVertical + Scroll.Size.Y) End?.Invoke();
    }

    public override void _Draw()
    {
        if (!PartStyles.Stands) return;
        float from = Scroll.ScrollVertical, to = from + Scroll.Size.Y; var (inset, gap) = Room; bool styled = RowGround.Form != null, ringed = false;
        for (int i = 0; i < Math.Min(at.Length, shown.Count); i++)
        {
            var (top, high) = at[i]; if (top + high < from || top > to) continue;
            PartLine row = shown[i]; bool chosen = row.Key == Chosen, keys = chosen && HasFocus();
            bool hovers = row.Stop && row.Key == under; float words = styled ? WordsHigh(row) : high - 2 * gap, at0 = styled ? top + Mathf.Round((high - words) / 2) : top + gap;
            if (styled)
            {
                if (Heads(row)) { at0 = top + high - gap - words; if (i > 0) RowGround.Cut(this, inset, Size.X - inset, top + gap); }
                bool rings = keys && Act < 0; ringed |= keys; RowGround.Draw(this, new Rect2(0, top, Size.X, high), (chosen ? PartStates.Chosen : 0) | (hovers ? PartStates.Hover : 0) | (rings ? PartStates.Focus : 0));
            }
            else if (chosen || hovers) DrawRect(new Rect2(1, top + 1, Size.X - 2, high - 2), Ink(chosen ? "mark.selected" : "mark.hovered"), false, 1);
            float ascent = styled ? row.Cells.Where(one => one.Text.Length > 0).Select(one => Face(one.Type)).Select(face => face.Font.GetAscent(face.Size)).DefaultIfEmpty().Max() : 0;
            int act = 0;
            foreach (var (one, x, wide) in Cells(row, Size.X).OrderBy(cell => cell.X))
            {
                // The words of one line stand on one line, whatever their sizes.
                float down = styled && one.Text.Length > 0 && Face(one.Type) is var face ? ascent - face.Font.GetAscent(face.Size) : 0;
                DrawCell(row, one, new Rect2(x, at0 + down, wide, words), one.Act != null && !row.Gone && row.Key == under && cell == one.Act);
                if (one.Act != null && keys && act++ == Act) DrawRect(new Rect2(x - 2, top + 2, wide + 4, high - 4), Ink("accent.line"), false, 1);
            }
        }
        // The style has no role for the focus: the accent is the nearest. A row of the style's own form has the ring itself.
        if (HasFocus() && !ringed) DrawRect(new Rect2(0, from, Size.X, Math.Max(1, Math.Min(Size.Y, Scroll.Size.Y))), Ink("accent.line"), false, 1);
    }

    private void DrawCell(PartLine row, PartCell one, Rect2 box, bool hovered)
    {
        Color ink = Ink(one.Ink); var (font, size) = Face(one.Type);
        if (one.Switch != SwitchSign.None) { DrawSwitch(one.Switch, new Rect2(box.Position.X, box.Position.Y + 1, box.Size.X, Math.Min(box.Size.Y, font.GetHeight(size)) - 2), ink, hovered); return; }
        if (one.Icon != null)
        {
            if (hovered) ink = Ink(PartCell.Press);
            if (!Signs.Draw(this, new Vector2(box.Position.X, box.Position.Y + (font.GetHeight(size) - size) / 2), one.Icon, size, ink, hovered ? PartStates.Hover : PartStates.Rest, true))
                DrawString(font, new Vector2(box.Position.X, box.Position.Y + font.GetAscent(size)), ChromeIcons.Fallback(one.Icon), HorizontalAlignment.Left, -1, size, ink);
            return;
        }
        if (one.Text.Length == 0) return;
        if (hovered) ink = Ink(PartCell.Press);
        Vector2 start = new(box.Position.X, box.Position.Y + font.GetAscent(size));
        if (row.Wraps) DrawMultilineString(font, start, one.Text, HorizontalAlignment.Left, Math.Max(1, box.Size.X), size, Math.Max(1, (int)Math.Round(box.Size.Y / font.GetHeight(size))), ink);
        else DrawString(font, start, NumberKeeper.Words(this, font, size, one.Text, box.Position.X, box.Size.X), HorizontalAlignment.Left, -1, size, ink);
    }

    // Closed: full, with its bolt to the right. Open: empty, with its bolt to the left. Not known: a frame and no bolt. One that cannot be
    // judged is closed and has a sign in it. The four differ without their colours.
    private void DrawSwitch(SwitchSign at, Rect2 box, Color ink, bool hovered)
    {
        if (PartStyles.Now.Form("el.switch") is IDrawnForm drawn)
        {
            PartStates states = (at switch { SwitchSign.On => PartStates.Locked, SwitchSign.Wrong => PartStates.Locked | PartStates.Wrong, SwitchSign.NotKnown => PartStates.Waiting, _ => PartStates.Rest }) | (hovered ? PartStates.Hover : PartStates.Rest);
            DrawSetTransform(box.Position); drawn.Draw(this, new PartLook(new PartSize((int)box.Size.X, (int)box.Size.Y), states, [], 0)); DrawSetTransform(Vector2.Zero);
            return;
        }
        float bolt = box.Size.X * .4f, rim = 2; bool on = at is SwitchSign.On or SwitchSign.Wrong; Color ground = Ink("ground.read");
        DrawRect(box, ink, on); if (!on) DrawRect(box, ink, false, hovered ? 2 : 1);
        if (at == SwitchSign.NotKnown) return;
        DrawRect(new Rect2(on ? box.End.X - bolt : box.Position.X + rim, box.Position.Y + rim, bolt - rim, box.Size.Y - 2 * rim), on ? ground : ink);
        if (at != SwitchSign.Wrong) return;
        float x = box.Position.X + (box.Size.X - bolt) / 2; DrawLine(new Vector2(x, box.Position.Y + rim), new Vector2(x, box.End.Y - 3 * rim), ground, 2); DrawRect(new Rect2(x - 1, box.End.Y - 2 * rim, 2, 2), ground);
    }

    // ----- the pointer -----

    private int RowAt(float y) { int i = Array.FindIndex(at, one => y >= one.Top && y < one.Top + one.High); return i < shown.Count ? i : -1; }
    private PartCell? CellAt(PartLine row, float x) => Cells(row, Size.X).Where(one => one.Cell.Act != null && x >= one.X - Room.Gap && x < one.X + one.Wide + Room.Gap).Select(one => one.Cell).FirstOrDefault();

    public override string _GetTooltip(Vector2 atPosition)
    {
        if (RowAt(atPosition.Y) is not (>= 0 and var i)) return "";
        PartLine row = shown[i]; if (row.Gone) return "";
        PartCell? on = Cells(row, Size.X).Where(one => atPosition.X >= one.X && atPosition.X < one.X + one.Wide).Select(one => one.Cell).FirstOrDefault(one => one.Tip != null);
        return on?.Tip ?? (row.Tip is { } tip ? tip == row.Words || row.Words.StartsWith(tip, StringComparison.Ordinal) ? row.Words : row.Words + "\n" + tip : row.Words);
    }

    public override void _GuiInput(InputEvent @event)
    {
        switch (@event)
        {
            case InputEventMouseMotion move:
                if (drag is { } held && (held.Goes || move.Position.DistanceTo(held.From) > DragFrom)) { drag = held with { Goes = true }; MouseDefaultCursorShape = CursorShape.Drag; AcceptEvent(); return; }
                int row = RowAt(move.Position.Y); string? now = row < 0 ? null : shown[row].Key, on = row < 0 ? null : CellAt(shown[row], move.Position.X)?.Act;
                if ((now, on) == (under, cell)) return;
                (under, cell) = (now, on); MouseDefaultCursorShape = on != null || row >= 0 && shown[row].Act != null ? CursorShape.PointingHand : CursorShape.Arrow; QueueRedraw();
                return;
            case InputEventMouseButton { ButtonIndex: MouseButton.Left, Pressed: true } press:
                AcceptEvent(); GrabFocus();
                if (RowAt(press.Position.Y) is not (>= 0 and var pressed) || shown[pressed] is not { Gone: false } line) return;
                under = line.Key;
                // A line that only says more of a row stands for it.
                if ((line.Stop ? line : shown.Take(pressed).LastOrDefault(row => row.Stop && line.Of != null && Equals(row.Of, line.Of))) is { } stop) { if (Chosen != stop.Key) Act = -1; Chosen = stop.Key; QueueRedraw(); }
                // What can be dragged acts when the button comes up, and only where it stayed.
                if (Drags(line)) { drag = (line, press.Position, false); return; }
                Press(line, press.Position);
                return;
            case InputEventMouseButton { ButtonIndex: MouseButton.Right, Pressed: true } right when Menu != null:
                AcceptEvent(); GrabFocus();
                if (RowAt(right.Position.Y) is >= 0 and var asked && shown.Take(asked + 1).LastOrDefault(row => row.Stop && (row.Key == shown[asked].Key || row.Of != null && Equals(row.Of, shown[asked].Of))) is { Gone: false } of) { Choose(of.Key); Menu(of, GetScreenTransform() * right.Position); }
                return;
            case InputEventMouseButton { ButtonIndex: MouseButton.Left, Pressed: false } up when drag is { } ends:
                AcceptEvent(); drag = null; MouseDefaultCursorShape = CursorShape.Arrow;
                if (!ends.Goes) { if (shown.FirstOrDefault(one => one.Key == ends.Row.Key) is { Gone: false } still) Press(still, ends.From); }
                else if (!Scroll.GetGlobalRect().HasPoint(up.GlobalPosition)) Dropped?.Invoke(ends.Row, up.GlobalPosition);
                else if (Laid != null && RowAt(up.Position.Y) is >= 0 and var on0 && shown[on0].Key != ends.Row.Key) Laid(ends.Row, shown[on0]);
                return;
            case InputEventKey { Pressed: true, MetaPressed: false } key:
                string name = Keymap.KeyName(key.CtrlPressed, key.AltPressed, key.ShiftPressed, OS.GetKeycodeString(key.Keycode));
                if (!Keeps(name)) return;
                AcceptEvent();
                if (own(name)) { if (!key.Echo) Key?.Invoke(name); } else Move(name, key.Echo);
                return;
        }
    }

    private void Press(PartLine row, Vector2 where) { if ((CellAt(row, where.X)?.Act ?? row.Act) is { } act) Pressed?.Invoke(row, act); }

    // ----- the keys -----

    public bool Keeps(string key) => Moves.Contains(key) || own(key);

    private void Move(string name, bool echo)
    {
        PartLine[] stops = shown.Where(row => row.Stop && !row.Gone).ToArray(); if (stops.Length == 0) return;
        int now = Array.FindIndex(stops, row => row.Key == Chosen);
        switch (name)
        {
            case "Enter" or "Kp Enter":
                if (!echo && now >= 0 && (Act >= 0 && Act < stops[now].Acts.Count ? stops[now].Acts[Act] : stops[now].Enter ?? stops[now].Act) is { } act) Pressed?.Invoke(stops[now], act);
                return;
            case "Left" or "Right":
                if (now >= 0) Act = Math.Clamp(Act + (name == "Left" ? -1 : 1), -1, stops[now].Acts.Count - 1);
                break;
            default:
                int next = name switch { "Up" => now < 0 ? 0 : now - 1, "Down" => now + 1, "PageUp" => now - Jump, "PageDown" => now + Jump, "Home" => 0, _ => stops.Length - 1 };
                next = Math.Clamp(next, 0, stops.Length - 1); if (next != now) Act = -1;
                Chosen = stops[next].Key; Into(); break;
        }
        QueueRedraw();
    }

    private void Into()
    {
        int i = shown.ToList().FindIndex(row => row.Key == Chosen); if (i < 0 || i >= at.Length) return;
        double top = at[i].Top, low = top + at[i].High;
        // The first row that can be chosen brings what stands above it into sight.
        if (shown.Take(i).All(row => !row.Stop)) top = 0;
        Scroll.ScrollVertical = (int)Math.Min(Math.Max(Scroll.ScrollVertical, low - Scroll.Size.Y), top);
    }
}
