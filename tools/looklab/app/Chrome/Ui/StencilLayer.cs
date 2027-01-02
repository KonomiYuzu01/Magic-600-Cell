using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using Godot;

namespace Magic600.Chrome;

// A view's picture as the hand sees it. Places: the places of these orbits as they are drawn there, in window points, or of every orbit; it is worked out off
// the window's thread, so it reads nothing that changes.
public sealed record StencilPane(string Name, Rect2 Rect, Func<IReadOnlySet<int>?, IEnumerable<StencilPoint>> Places);

// Window package P6, P6.14 to P6.18 (ADR-D01.68, Q7.4): the macro in hand over the views. It lies on ChromeFrame.OnViews and takes the pointer and the keys by
// its own _Input, and only while something is in hand; Stencil and MacroDesk have every rule. It draws the copy that stands at the hand's place, what it moves
// and which roles it holds, and one line at the foot of the view. It marks no place before the hand is there.
public sealed partial class StencilLayer : Control
{
    // How near to a place the pointer has it.
    private const float Near = 14, Ring = 9, Head = 9;
    private sealed record Drawn(string View, Rect2 Pane, IReadOnlyDictionary<int, Vector2> At);
    private sealed record Made((long Seen, string Orbits) Of, IReadOnlyList<Drawn> Views, IReadOnlyList<StencilField> Fields);

    private readonly MacroDesk desk; private readonly IMacroWindow window; private readonly ShelfTiles tiles; private readonly Func<TokenSet> tokens;
    private readonly PanelContainer sign = new() { Name = "StencilSign", MouseFilter = MouseFilterEnum.Ignore, ThemeTypeVariation = "OverlayBox", Visible = false }; private readonly Label says = new() { Name = "StencilLine", AutowrapMode = TextServer.AutowrapMode.WordSmart, HorizontalAlignment = HorizontalAlignment.Center, MouseFilter = MouseFilterEnum.Ignore };
    private Made? made; private Task<Made>? making; private (long Seen, string Orbits)? now;
    // The pointer over the window, the view of the keys, and a press that began with a macro in hand.
    private Vector2? pointer; private string view = ""; private bool pressed, tried; private readonly HashSet<Key> taken = new(); private readonly HashSet<MouseButton> swallowed = new();
    private (object?, object?, string, string) drew;

    public StencilLayer(MacroDesk desk, IMacroWindow window, ShelfTiles tiles, Func<TokenSet> tokens)
    {
        (this.desk, this.window, this.tiles, this.tokens) = (desk, window, tiles, tokens); Name = "Stencil"; MouseFilter = MouseFilterEnum.Ignore; SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect);
        AddChild(sign); sign.AddChild(says);
    }

    // Whether the places of the views are worked out for what is in hand, as the views stand now.
    public bool Stands => made != null && made.Of == now;
    public string? Says => sign.Visible ? says.Text : null;
    // Where a place stands in a view, in window points, for a check.
    public Vector2? Of(string view, int position) => Stands && made!.Views.FirstOrDefault(one => one.View == view) is { } of && of.At.TryGetValue(position, out Vector2 at) ? at : null;
    public IEnumerable<int> In(string view) => Stands && made!.Views.FirstOrDefault(one => one.View == view) is { } of ? of.At.Keys : [];

    private SolveMacro? Macro => desk.Stencil.Macro ?? desk.Copies.Macro;
    private StencilCopy? Copy => desk.Stencil.Shown ?? desk.Stencil.Held ?? (desk.Stencil.Macro == null ? desk.Copies.Shown : null);

    // Once a frame, after the desk's own step.
    public void Step()
    {
        if (!IsInstanceValid(this)) return;
        if (making is { IsCompleted: true } done)
        {
            making = null;
            if (done.IsCompletedSuccessfully) Take(done.Result); else Safe.Report("the places of the views for a macro in hand: " + done.Exception?.InnerException?.Message);
        }
        if (Macro is not { } macro || window.Views is not { } views) { if (made != null || sign.Visible) Clear(); drew = default; return; }
        IReadOnlySet<int>? orbits = Shelf.Orbits(macro)?.Where(of => of >= 0).ToHashSet(); now = (views.Seen, orbits == null ? "all" : string.Join(" ", orbits.Order()));
        if (!Stands && making == null) { var of = now.Value; StencilPane[] panes = views.Panes.ToArray(); making = Task.Run(() => Make(of, panes, orbits)); }
        string line = desk.Stencil.Macro != null || desk.Copies.Macro != null ? desk.Line : "", why = desk.Stencil.Why ?? "";
        var next = ((object?)Copy, (object?)(Stands ? made : null), line + (desk.Stencil.Place?.ToString() ?? ""), why + view);
        if (next.Equals(drew)) return;
        drew = next; Sign(line, why); QueueRedraw();
    }

    private void Clear()
    {
        if (made != null) foreach (Drawn one in made.Views) desk.Stencil.Drop(one.View);
        (made, now, sign.Visible) = (null, null, false); QueueRedraw();
    }

    private static Made Make((long, string) of, StencilPane[] panes, IReadOnlySet<int>? orbits)
    {
        var views = new List<Drawn>(); var fields = new List<StencilField>();
        // A view can have more than one picture, and a place may stand in each.
        foreach (var one in panes.GroupBy(pane => pane.Name))
        {
            StencilPoint[] points = one.SelectMany(pane => pane.Places(orbits)).ToArray(); var front = new Dictionary<int, StencilPoint>();
            foreach (StencilPoint point in points) if (!front.TryGetValue(point.Position, out StencilPoint before) || point.Depth < before.Depth) front[point.Position] = point;
            views.Add(new(one.Key, one.First().Rect, front.ToDictionary(at => at.Key, at => new Vector2((float)at.Value.X, (float)at.Value.Y)))); fields.Add(new(one.Key, points, Near));
        }
        return new(of, views, fields);
    }

    private void Take(Made next)
    {
        if (Macro == null) return;
        if (made != null) foreach (Drawn gone in made.Views.Where(one => next.Views.All(other => other.View != one.View))) desk.Stencil.Drop(gone.View);
        made = next; foreach (StencilField field in next.Fields) desk.Stencil.Take(field);
        // The pointer may have come before the places were known.
        if (desk.Stencil is { InHand: true, Place: null } && pointer is { } at) Point(at);
        drew = default;
    }

    // ----- the pointer and the keys -----

    private bool InHand => desk.Stencil.InHand;
    private static UserEvent Click => UserEvent.Click("stencil");

    private void Point(Vector2 at)
    {
        pointer = at;
        if (window.ViewAt(at) is not { } over) { desk.Stencil.Leave(); return; }
        view = over; if (Stands) desk.Stencil.Point(over, at.X, at.Y);
    }

    public override void _Input(InputEvent input)
    {
        switch (input)
        {
            case InputEventMouseMotion move: Moved(move.GlobalPosition); return;
            case InputEventMouseButton button: if (Button(button)) GetViewport().SetInputAsHandled(); return;
            case InputEventKey key: if (Typed(key)) GetViewport().SetInputAsHandled(); return;
        }
    }

    private void Moved(Vector2 at)
    {
        pointer = at;
        // A tile that is dragged is in hand as soon as it is over a view.
        if (tiles.Lifted is { } tile && GetViewport().GuiIsDragging()) { if (!tried && window.ViewAt(at) != null) { tried = true; desk.Lay(Click, true, tile); } }
        else tried = false;
        if (InHand) Point(at);
    }

    private bool Button(InputEventMouseButton button)
    {
        if (!button.Pressed && swallowed.Remove(button.ButtonIndex)) return true;
        string? over = InHand || pressed ? window.ViewAt(button.GlobalPosition) : null;
        switch (button.ButtonIndex)
        {
            case MouseButton.Left when button.Pressed:
                if (!InHand || over == null) return false;
                Point(button.GlobalPosition); return pressed = true;
            case MouseButton.Left when pressed:
                // Let go beside the views, it goes back.
                pressed = false; if (over != null) desk.LetGo(Click); else desk.Away(); return true;
            // The end of a drag is the window's own too, which gives the tile to what lies under it.
            case MouseButton.Left when InHand && tiles.Lifted != null: if (over == null) desk.Stencil.Leave(); desk.LetGo(Click); return false;
            case MouseButton.Right when button.Pressed && desk.Stencil.Macro != null: desk.Away(); swallowed.Add(MouseButton.Right); return true;
            case MouseButton.WheelUp or MouseButton.WheelDown when button.Pressed && over != null: desk.Wheel(button.ButtonIndex == MouseButton.WheelUp ? -1 : 1); swallowed.Add(button.ButtonIndex); return true;
            default: return false;
        }
    }

    private bool Typed(InputEventKey key)
    {
        if (!key.Pressed) return taken.Remove(key.PhysicalKeycode);
        bool hand = desk.Stencil.Macro != null; Control? keys = GetViewport().GuiGetFocusOwner();
        if (!hand && desk.Copies.Macro == null || key.CtrlPressed || key.AltPressed || key.MetaPressed || window.Covered || keys is LineEdit or TextEdit) return false;
        HandKey? does = key.Keycode switch
        {
            Key.Left => HandKey.Left, Key.Right => HandKey.Right, Key.Up => HandKey.Up, Key.Down => HandKey.Down, Key.Pagedown => HandKey.Next, Key.Pageup => HandKey.Before, Key.Enter or Key.KpEnter => HandKey.Enter, Key.Escape => HandKey.Esc, Key.Backspace => HandKey.Rub, _ => null,
        };
        // Copies that the sockets show take only what goes through them, and a button that has the keys keeps its Enter.
        if (!hand && (does is not (HandKey.Next or HandKey.Before or HandKey.Enter or HandKey.Esc) || does == HandKey.Enter && keys is BaseButton)) return false;
        string name = OS.GetKeycodeString(key.Keycode); bool took = does is { } one ? desk.Key(one, View, UserEvent.Key(name), key.Echo) : key.Unicode is > 0 and < 128 && desk.Type((char)key.Unicode);
        // A drag that Esc ends is over, and begins no second time under the same press.
        if (took && does == HandKey.Esc && GetViewport().GuiIsDragging()) GetViewport().GuiCancelDrag();
        if (took) taken.Add(key.PhysicalKeycode);
        return took;
    }
    private string View => made?.Views.Any(one => one.View == view) == true ? view : window.KeysView is { } keys && made?.Views.Any(one => one.View == keys) != false ? keys : made?.Views.FirstOrDefault()?.View ?? "";

    public override void _Notification(int what)
    {
        if (what == NotificationWMWindowFocusOut) { pressed = tried = false; taken.Clear(); swallowed.Clear(); if (desk.Stencil.Macro != null) desk.Away(); }
        else if (what == NotificationWMMouseExit) { pointer = null; if (InHand) desk.Stencil.Leave(); }
    }

    // ----- what is drawn -----

    private static Color Ink(string role) => PartDress.Ink(Parts.Stencil, role);
    private static readonly (string Role, string Mark, string Letter)[] Roles = { ("target", "mark.target", "T"), ("buffer_a", "mark.buffer_a", "A"), ("buffer_b", "mark.buffer_b", "B") };

    public override void _Draw()
    {
        if (!PartStyles.Stands || !Stands || Macro == null) return;
        int? place = desk.Stencil.Macro != null ? desk.Stencil.Place : desk.Copies.Place; StencilCopy? copy = Copy; Color lies = Ink("stencil.lies"), ground = Ink("ground.control");
        foreach (Drawn one in made!.Views)
        {
            Vector2? At(int position) => one.At.TryGetValue(position, out Vector2 at) ? at - GlobalPosition : null;
            if (copy != null)
            {
                foreach ((int from, int to) in copy.Moves)
                {
                    if (At(from) is { } begins) { DrawArc(begins, Ring - 3, 0, Mathf.Tau, 20, ground, 4, true); DrawArc(begins, Ring - 3, 0, Mathf.Tau, 20, lies, 2, true); }
                    if (from != to && At(from) is { } a && At(to) is { } b) Arrow(a, b, lies, ground);
                }
                foreach ((string role, string mark, string letter) in Roles) if (copy.Holds.Contains(role) && desk.RoleAt(role) is { } holds && At(holds) is { } at) Held(at, letter, Ink(mark), Ink("stencil.held_role"), ground);
            }
            // Where the hand is. A place that the engine has not told of yet has a broken ring.
            if (place is not { } here || At(here) is not { } hand) continue;
            bool waits = copy == null && desk.Stencil.Waits; Color ink = Ink(waits ? "state.pending" : copy == null ? "severity.warning" : "ink.primary");
            if (waits) for (int i = 0; i < 6; i++) DrawArc(hand, Ring + 4, i * Mathf.Tau / 6, (i + .55f) * Mathf.Tau / 6, 6, ink, 3, true); else DrawArc(hand, Ring + 4, 0, Mathf.Tau, 28, ink, 2, true);
        }
    }

    private void Arrow(Vector2 a, Vector2 b, Color ink, Color ground)
    {
        Vector2 way = b - a; float length = way.Length(); if (length < 2 * Ring) return;
        way /= length; Vector2 from = a + way * Ring, to = b - way * Ring, side = way.Orthogonal(), foot = to - way * Head;
        DrawLine(from, to, ground, 5, true); DrawLine(from, foot, ink, 2, true); DrawColoredPolygon([to, foot + side * (Head * .5f), foot - side * (Head * .5f)], ink);
    }

    // A role that the copy holds: two rings and its letter, so that it is no colour alone.
    private void Held(Vector2 at, string letter, Color ink, Color held, Color ground)
    {
        DrawArc(at, Ring + 1, 0, Mathf.Tau, 24, ground, 7, true); DrawArc(at, Ring - 1, 0, Mathf.Tau, 24, ink, 2, true); DrawArc(at, Ring + 3, 0, Mathf.Tau, 24, held, 2, true);
        var (font, size) = PartDress.Face(Parts.Stencil, TextRole.Hint, tokens()); Vector2 foot = at + new Vector2(Ring + 6, -Ring);
        if (NumberKeeper.Whole(this, font, size, letter, foot.X)) { DrawStringOutline(font, foot, letter, HorizontalAlignment.Left, -1, size, 4, ground); DrawString(font, foot, letter, HorizontalAlignment.Left, -1, size, ink); }
    }

    // One line at the foot of the view that the hand is in.
    private void Sign(string line, string why)
    {
        string words = why.Length > 0 && !line.Contains(why, StringComparison.Ordinal) ? line.Length > 0 ? line + "\n" + why : why : line; Drawn? on = null; Rect2 room = default;
        // A drawer may lie over a part of the view, or over all of it: the line stands where the picture is seen.
        if (words.Length > 0 && PartStyles.Stands && made != null) foreach (Drawn one in made.Views.Where(one => one.View == View).Concat(made.Views.Where(one => one.View != View))) if (Free(one.Pane) is { } seen) { (on, room) = (one, seen); break; }
        if (on == null) { sign.Visible = false; return; }
        var (font, size) = PartDress.Face(Parts.Stencil, TextRole.Value, tokens()); says.AddThemeFontOverride("font", font); says.AddThemeFontSizeOverride("font_size", size); says.AddThemeColorOverride("font_color", Ink(why.Length > 0 && desk.Stencil.Shown == null && !desk.Stencil.Waits ? "severity.warning" : "ink.primary"));
        if (says.Text != words) says.Text = words;
        float most = Math.Max(100, room.Size.X - 40), wide = Math.Min(most, words.Split('\n').Max(part => font.GetStringSize(part, HorizontalAlignment.Left, -1, size).X) + 2);
        says.CustomMinimumSize = new Vector2(wide, 0); sign.Visible = true; sign.ResetSize(); Callable.From(() => Seat(room)).CallDeferred();
    }
    // The widest stretch at the foot of a view that nothing lies over.
    private Rect2? Free(Rect2 pane)
    {
        const int Steps = 24; float step = pane.Size.X / Steps; (int From, int Count) best = (0, 0); int run = 0;
        for (int i = 0; i < Steps; i++) { run = window.ViewAt(new Vector2(pane.Position.X + (i + .5f) * step, pane.End.Y - 30)) != null ? run + 1 : 0; if (run > best.Count) best = (i - run + 1, run); }
        return best.Count * step < 100 ? null : new Rect2(pane.Position.X + best.From * step, pane.Position.Y, best.Count * step, pane.Size.Y);
    }
    private void Seat(Rect2 pane) { if (!IsInstanceValid(sign)) return; sign.ResetSize(); sign.Position = new Vector2(pane.Position.X + (pane.Size.X - sign.Size.X) / 2, pane.End.Y - sign.Size.Y - 14) - GlobalPosition; }
}
