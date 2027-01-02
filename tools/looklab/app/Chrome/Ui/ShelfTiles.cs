using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// Window package P6, P6.3 to P6.6 and P6.9 (ADR-D01.69): the rows of the shelf, drawn as one control of which only what is in sight is drawn. Shelf has the
// rows, their order and the filter. A tile has the macro's picture, its name, its number of turns as a number and as its own length, and which
// orbits it moves. It can be dragged: onto the steps, and onto a view.
public sealed partial class ShelfTiles : Control, IKeepsKeys
{
    private static readonly string[] Keys = { "Up", "Down", "Left", "Right", "Enter", "Kp Enter", "Shift+Enter", "Shift+Kp Enter", "L", "Space", "Slash", "Delete", "F2" };
    private sealed record Item(Rect2 Box, string? Head, string Count, ShelfTile? Tile, ShelfKind? Kind = null, ShelfThing? Thing = null, bool Says = false);
    private readonly Shelf shelf; private readonly SolveMacros macros; private readonly Func<TokenSet> tokens;
    private readonly Dictionary<(string, long, string?), EffectSignature> effects = new();
    private Item[] items = []; private int under = -1, thing = -1; private float laid = -1;
    private (string? Tile, int Thing) brought = (null, -1);

    public ShelfTiles(Shelf shelf, SolveMacros macros, Func<TokenSet> tokens)
    {
        (this.shelf, this.macros, this.tokens) = (shelf, macros, tokens); Name = "ShelfTiles"; FocusMode = FocusModeEnum.All; SizeFlagsHorizontal = SizeFlags.ExpandFill;
        Scroll = new ScrollContainer { Name = "ShelfScroll", HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled, SizeFlagsVertical = SizeFlags.ExpandFill, SizeFlagsHorizontal = SizeFlags.ExpandFill }; Scroll.AddChild(this);
        Scroll.GetVScrollBar().ValueChanged += _ => QueueRedraw(); Scroll.Resized += () => { QueueRedraw(); Callable.From(Into).CallDeferred(); }; Resized += () => { if (Mathf.Abs(Size.X - laid) > .5f) Lay(); };
        FocusEntered += QueueRedraw; FocusExited += QueueRedraw;
        // Nothing moves under the pointer.
        MouseEntered += () => shelf.Rest(true); MouseExited += () => { under = -1; shelf.Rest(false); QueueRedraw(); };
    }

    public ScrollContainer Scroll { get; }
    // The order of the orbits on the rail, for the strip of a tile.
    public IReadOnlyList<int> Order { get => order; set { if (order.SequenceEqual(value)) return; order = value; effects.Clear(); QueueRedraw(); } }
    private IReadOnlyList<int> order = Enumerable.Range(0, OrbitAtlas.Count).ToArray();

    // A tile was pressed once, and once more; the right button on it. By its key.
    public event Action<string>? Chosen;
    public event Action<string>? Twice;
    public event Action<string, Vector2>? Menu;
    public event Action<int, int>? Moves;
    // Up and Down go to the tile that stands there, also where a row goes over more lines than one.
    public event Action<string>? Steps;
    public event Action<string>? Key;
    public event Action<ShelfKind, string>? Opens;

    public bool Keeps(string key) => Keys.Contains(key);

    // Where a tile stands, by its key, for a check.
    public Rect2? Of(string key) => items.Where(item => item.Tile?.Key == key).Select(item => (Rect2?)item.Box).FirstOrDefault();
    public Rect2? Of(ShelfKind kind, string key) => items.Where(item => item.Kind == kind && item.Thing?.Key == key).Select(item => (Rect2?)item.Box).FirstOrDefault();

    public void Refresh() { if (IsInstanceValid(this)) Lay(); }

    private (Font Font, int Size) Face(TextRole role) => PartDress.Face(Parts.Shelf, role, tokens());
    private Color Ink(string role) => PartDress.Ink(Parts.Shelf, role);
    private (int Inset, int Gap) Room { get { Metrics of = PartStyles.Now.Of(Parts.Shelf); return (of.Inset, of.Gap); } }
    private static float High((Font Font, int Size) face) => face.Font.GetHeight(face.Size);
    private const float Strip = 4, Box = 1.5f;

    private void Lay()
    {
        if (!PartStyles.Stands || Size.X <= 0) return;
        laid = Size.X; var (inset, gap) = Room; var made = new List<Item>(); float top = gap, width = Math.Max(40, Size.X - 2 * inset);
        float head = High(Face(TextRole.Label)) + gap, high = High(Face(TextRole.Value)) + High(Face(TextRole.Hint)) + Strip + 3 * gap, least = Math.Min(width, Math.Max(104, width * .42f));
        foreach (ShelfRow row in shelf.Rows)
        {
            made.Add(new(new Rect2(inset, top, width, head), row.Head, SolveMacroWords.Number(row.Tiles.Count), null)); top += head;
            float x = 0;
            foreach (ShelfTile tile in row.Tiles)
            {
                float wide = Mathf.Round(least + (float)tile.Share * (width - least));
                if (x > 0 && x + wide > width + .5f) { x = 0; top += high + gap; }
                made.Add(new(new Rect2(inset + x, top, wide, high), null, "", tile)); x += wide + gap;
            }
            top += high + 2 * gap;
        }
        float line = High(Face(TextRole.Value)) + gap;
        foreach (ShelfPart part in shelf.Parts)
        {
            made.Add(new(new Rect2(inset, top, width, head), part.Head, SolveMacroWords.Number(part.Things.Count), null)); top += head;
            if (part.Why is { } why) { made.Add(new(new Rect2(inset, top, width, line), null, "", null, Thing: new("", why), Says: true)); top += line; }
            foreach (ShelfThing one in part.Things) { made.Add(new(new Rect2(inset, top, width, line), null, "", null, part.Kind, one)); top += line; }
            top += 2 * gap;
        }
        items = made.ToArray(); under = -1; thing = Math.Min(thing, Things.Length - 1);
        if (!Mathf.IsEqualApprox(CustomMinimumSize.Y, top)) CustomMinimumSize = new Vector2(0, top);
        if (brought != (shelf.At?.Key, thing)) { brought = (shelf.At?.Key, thing); Callable.From(Into).CallDeferred(); }
        QueueRedraw();
    }

    private Item[] Things => items.Where(item => item.Kind != null).ToArray();
    private Item? Now => thing >= 0 ? Things.ElementAtOrDefault(thing) : items.FirstOrDefault(item => item.Tile != null && item.Tile.Key == shelf.At?.Key);

    // What is chosen is in sight.
    private void Into()
    {
        if (!IsInstanceValid(this) || Now is not { } now) return;
        float from = Scroll.ScrollVertical, high = Scroll.Size.Y; var (_, gap) = Room;
        float to = Math.Min(Math.Max(from, now.Box.End.Y + gap - high), Math.Max(0, now.Box.Position.Y - High(Face(TextRole.Label)) - 2 * gap));
        if (!Mathf.IsEqualApprox(from, to)) Scroll.ScrollVertical = (int)to;
    }

    public override void _Draw()
    {
        if (!PartStyles.Stands) return;
        float from = Scroll.ScrollVertical, to = from + Scroll.Size.Y; var (_, gap) = Room; Item? now = Now;
        for (int i = 0; i < items.Length; i++)
        {
            Item item = items[i]; if (item.Box.End.Y < from || item.Box.Position.Y > to) continue;
            if (item.Head is { } words) { Head(item, words); continue; }
            bool chosen = ReferenceEquals(item, now), hovers = i == under;
            if (item.Tile is { } tile) { Tile(item.Box, tile, tile.Key == shelf.At?.Key, chosen && HasFocus(), hovers, gap); continue; }
            var face = Face(item.Says ? TextRole.Hint : TextRole.Value);
            if (chosen || hovers && !item.Says) DrawRect(item.Box.Grow(-.5f), Ink(chosen ? "mark.selected" : "mark.hovered"), false, 1);
            Words(face, item.Thing!.Name, item.Box.Position + new Vector2(item.Says ? 0 : gap, gap / 2f), item.Box.Size.X - 2 * gap, Ink(item.Says ? "severity.warning" : "ink.primary"));
        }
        if (HasFocus() && now == null) DrawRect(new Rect2(0, from, Size.X, Math.Max(1, Math.Min(Size.Y, Scroll.Size.Y))), Ink("accent.line"), false, 1);
    }

    private void Words((Font Font, int Size) face, string text, Vector2 at, float room, Color ink) =>
        DrawString(face.Font, at + new Vector2(0, face.Font.GetAscent(face.Size)), NumberKeeper.Words(this, face.Font, face.Size, text, at.X, room), HorizontalAlignment.Left, -1, face.Size, ink);

    private void Head(Item item, string words)
    {
        var face = Face(TextRole.Label); Color dim = Ink("ink.secondary"); float wide = face.Font.GetStringSize(item.Count, HorizontalAlignment.Left, -1, face.Size).X;
        Words(face, words, item.Box.Position, item.Box.Size.X - wide - 8, dim);
        Words(face, item.Count, new Vector2(item.Box.End.X - wide, item.Box.Position.Y), wide + 1, dim);
    }

    private void Tile(Rect2 box, ShelfTile tile, bool chosen, bool keys, bool hovers, int gap)
    {
        TokenSet t = tokens(); var (name, hint) = (Face(TextRole.Value), Face(TextRole.Hint)); SolveMacro macro = tile.Macro;
        DrawRect(box, Ink("ground.control"));
        DrawRect(box.Grow(-Box / 2), Ink(chosen ? "mark.selected" : hovers ? "mark.hovered" : "line.region"), false, chosen ? 2 * Box : Box);
        if (keys) DrawRect(box.Grow(-2 * Box - 1), Ink("accent.line"), false, 1);
        float x = box.Position.X + gap + Box, y = box.Position.Y + gap, picture = High(name), right = box.End.X - gap - Box;
        MacroTile.Paint(this, macro.Tile, new Rect2(x, y, picture, picture), t); x += picture + gap;
        int mark = macros.Marked.ToList().IndexOf(macro.Record);
        if (mark >= 0)
        {
            // The marks have an order, since a combination takes them in it.
            string number = SolveMacroWords.Number(mark + 1); float wide = Math.Max(picture * .8f, hint.Font.GetStringSize(number, HorizontalAlignment.Left, -1, hint.Size).X + 6);
            var at = new Rect2(right - wide, y, wide, picture); DrawRect(at, Ink("accent.fill")); float says = hint.Font.GetStringSize(number, HorizontalAlignment.Left, -1, hint.Size).X; Words(hint, number, at.Position + new Vector2((wide - says) / 2, (picture - High(hint)) / 2), says + 1, Ink("accent.text")); right = at.Position.X - gap;
        }
        Words(name, macro.Name, new Vector2(x, y), right - x, Ink(macro.Refusal == null ? "ink.primary" : "ink.off"));
        y += High(name); x = box.Position.X + gap + Box; right = box.End.X - gap - Box;
        float turns = Math.Min(right - x, hint.Font.GetStringSize(tile.Turns, HorizontalAlignment.Left, -1, hint.Size).X);
        Words(hint, tile.Turns, new Vector2(x, y), right - x, Ink("ink.primary"));
        string others = tile.Others.Length > 0 ? tile.Others : macro.Pending ? "orbits still worked out" : "";
        if (others.Length > 0 && right - x - turns > 3 * hint.Size) Words(hint, others, new Vector2(x + turns + 2 * gap, y), right - x - turns - 2 * gap, Ink(macro.Pending ? "state.pending" : "ink.secondary"));
        Effect(new Rect2(x, box.End.Y - gap - Strip, right - x, Strip), macro);
    }

    // A slot for each orbit in the order of the rail: full where the macro moves pieces of it, low where it does not, and a point where that is not known.
    private void Effect(Rect2 box, SolveMacro macro)
    {
        var key = (macro.Record, macro.Version, macro.Effect);
        if (!effects.TryGetValue(key, out EffectSignature? known)) { if (effects.Count > 2000) effects.Clear(); effects[key] = known = EffectSignature.Told(SolveMacroWords.Moved(macro), order); }
        float step = Math.Min(5, box.Size.X / Math.Max(1, known.Slots.Count)), wide = Math.Max(1, step - 1); Color ink = Ink("ink.primary"), dim = Ink("line.strong");
        for (int i = 0; i < known.Slots.Count; i++)
        {
            float x = box.Position.X + i * step;
            switch (known.Slots[i].Mark)
            {
                case SignatureMark.Moved: DrawRect(new Rect2(x, box.Position.Y, wide, box.Size.Y), ink); break;
                case SignatureMark.Untouched: DrawRect(new Rect2(x, box.End.Y - 1, wide, 1), dim); break;
                default: DrawRect(new Rect2(x + wide / 2, box.Position.Y + 1, 1, 1), dim); break;
            }
        }
    }

    // ----- the pointer -----

    private int At(Vector2 at) => Array.FindIndex(items, item => (item.Tile != null || item.Kind != null) && item.Box.HasPoint(at));
    public override string _GetTooltip(Vector2 atPosition) => At(atPosition) is >= 0 and var i ? items[i].Tile?.Tip ?? (items[i].Thing is { Tip.Length: > 0 } one ? one.Name + "\n" + one.Tip : items[i].Thing!.Name) : "";

    public override Variant _GetDragData(Vector2 atPosition)
    {
        if (At(atPosition) is not (>= 0 and var i) || items[i].Tile is not { } tile) return new Variant();
        var shown = new HBoxContainer { MouseFilter = MouseFilterEnum.Ignore }; shown.AddChild(new MacroTile(tile.Macro.Tile, tokens(), tile.Macro.Name)); shown.AddChild(ChromeWidgets.Text(tile.Macro.Name)); SetDragPreview(shown);
        Lifted = tile.Key;
        return Variant.From(SolveMacros.Of(tile.Macro));
    }
    // The tile that is being dragged, by its key, from the moment it leaves its place until it is let go.
    public string? Lifted { get; private set; }
    public override void _Notification(int what) { if (what == NotificationDragEnd) Callable.From(() => Lifted = null).CallDeferred(); }

    public override void _GuiInput(InputEvent input)
    {
        switch (input)
        {
            case InputEventMouseMotion move:
                int on = At(move.Position); if (on == under) return;
                under = on; MouseDefaultCursorShape = on >= 0 ? CursorShape.PointingHand : CursorShape.Arrow; QueueRedraw(); return;
            case InputEventMouseButton { Pressed: true, ButtonIndex: MouseButton.Left or MouseButton.Right } press:
                GrabFocus(); if (At(press.Position) is not (>= 0 and var i)) return;
                if (items[i].Tile is { } tile)
                {
                    thing = -1;
                    if (press.ButtonIndex == MouseButton.Right) { Safe.Raise(Menu, SolveMacros.Of(tile.Macro), GetGlobalTransform() * press.Position); AcceptEvent(); }
                    // The press itself is not kept, so that a drag can begin with it.
                    else if (press.DoubleClick) Safe.Raise(Twice, tile.Key); else Safe.Raise(Chosen, tile.Key);
                }
                else if (press.ButtonIndex == MouseButton.Left) { thing = Array.IndexOf(Things, items[i]); QueueRedraw(); if (!press.DoubleClick) Opens?.Invoke(items[i].Kind!.Value, items[i].Thing!.Key); }
                return;
            case InputEventKey { Pressed: true, MetaPressed: false } key:
                string name = Keymap.KeyName(key.CtrlPressed, key.AltPressed, key.ShiftPressed, OS.GetKeycodeString(key.Keycode)); if (!Keeps(name)) return;
                AcceptEvent();
                switch (name)
                {
                    case "Left": if (thing < 0) Moves?.Invoke(-1, 0); break;
                    case "Right": if (thing < 0) Moves?.Invoke(1, 0); break;
                    case "Up": if (thing > 0 || thing == 0 && shelf.Rows.Count > 0) Thing(thing - 1); else if (thing < 0) Line(-1); break;
                    case "Down" when thing >= 0: Thing(Math.Min(thing + 1, Things.Length - 1)); break;
                    case "Down": if (!Line(1) && Things.Length > 0) Thing(0); break;
                    default: if (key.Echo) break; if (thing >= 0 && name is "Enter" or "Kp Enter" && Now is { Kind: { } kind } one) Opens?.Invoke(kind, one.Thing!.Key); else if (thing < 0 || name == "Slash") Key?.Invoke(name); break;
                }
                return;
        }
    }

    private bool Line(int way)
    {
        Item[] tiles = items.Where(item => item.Tile != null).ToArray(); Item? at = tiles.FirstOrDefault(item => item.Tile!.Key == shelf.At?.Key);
        if (at == null) { Moves?.Invoke(0, way); return tiles.Length > 0; }
        Item[] on = tiles.Where(item => way > 0 ? item.Box.Position.Y > at.Box.Position.Y : item.Box.Position.Y < at.Box.Position.Y).ToArray(); if (on.Length == 0) return false;
        float line = way > 0 ? on.Min(item => item.Box.Position.Y) : on.Max(item => item.Box.Position.Y);
        Item to = on.Where(item => item.Box.Position.Y == line).Aggregate((a, b) => Mathf.Abs(b.Box.Position.X - at.Box.Position.X) < Mathf.Abs(a.Box.Position.X - at.Box.Position.X) ? b : a);
        Safe.Raise(Steps, to.Tile!.Key); return true;
    }

    private void Thing(int to) { thing = to; brought = (shelf.At?.Key, thing); Into(); QueueRedraw(); }
}
