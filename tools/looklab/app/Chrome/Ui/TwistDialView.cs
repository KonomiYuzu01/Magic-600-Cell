using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The dial of turns (package P8, part `dial`, seat `hand`): the named cap in the middle and its 60 places round it, which never move.
// A press on a place, a held seat key with a second key, typing 1 to 59 and Enter, or arrows and Enter lays that twist as the loose step
// of the row; the same again is the row's yes. The ring shows each place's number, twist-kind shape and group seat key; the full name by
// cap and axis stands in the middle readout for the hovered or focused place. Pressing a blocked place lists its blocking caps and pieces,
// each with "Look" turning Local to it without moving the blocked twist.
public sealed partial class TwistDialView : JumblePart, IOwnKeys, IKeepsKeys
{
    // The dial's own measures, as parts of its radius: the ring of places, the ring of numbers, the group seat keys and the middle.
    private const float Outer = .98f, Inner = .74f, Numbers = .64f, SeatTrack = .56f, Middle = .50f;
    private readonly TwistStretch stretch;
    private readonly Func<string?> check;
    private readonly Action<string> say;
    private readonly Action<string> run;
    private readonly Action<DialBlocker> look;
    private readonly VBoxContainer words = new() { Name = "DialWords", MouseFilter = MouseFilterEnum.Pass, Alignment = BoxContainer.AlignmentMode.Center };
    private readonly PlainField capField = new() { Name = "DialCapField", PlaceholderText = "C1-C600", Alignment = HorizontalAlignment.Center, TooltipText = "Named cap (C1 to C600); type a cap number and press Enter" };
    private readonly Label twist = new() { Name = "DialTwist" }, says = new() { Name = "DialSays" };
    private readonly PanelContainer blockersPanel = new() { Name = "DialBlockers", Visible = false };
    private readonly Label blockersHead = new() { Name = "DialBlockerHead" };
    private readonly VBoxContainer blockersRows = new() { Name = "DialBlockerRows", SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private Button? checks, stops, twistList, names;
    private TokenSet? dressed;
    private int? over;
    // The blocked place whose blocking caps and pieces are listed below the ring; null while closed.
    private int? blockedPlace;
    // The seat's key that is down, by its normalized keymap name.
    private string? held;

    public TwistDialView(JumbleHost host, JumbleTable table, Func<TokenSet> tokens, TwistStretch stretch,
        Func<string?> check, Action<string> say, Action<string> run, Action<DialBlocker> look)
        : base(Parts.Dial, host, table, tokens)
    {
        (this.stretch, this.check, this.say, this.run, this.look) = (stretch, check, say, run, look);
        AddChild(words);
        capField.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        capField.TextSubmitted += SubmitCap;
        capField.GuiInput += CapFieldInput;
        words.AddChild(capField);
        foreach (Label line in new[] { twist, says })
        {
            (line.HorizontalAlignment, line.AutowrapMode, line.MouseFilter) = (HorizontalAlignment.Center, TextServer.AutowrapMode.WordSmart, MouseFilterEnum.Ignore);
            words.AddChild(line);
        }
        BuildBlockersPanel();
        table.Dial.Changed += OnDialChanged;
        table.RowChanged += Hear;
        table.Facts.Changed += Hear;
        stretch.Changed += Hear;
        TreeExiting += ClearHeld;
        FocusExited += ClearHeld;
    }

    private void ClearHeld()
    {
        if (held == null) return;
        held = null;
        QueueRedraw();
    }

    private void BuildBlockersPanel()
    {
        var box = new VBoxContainer { Name = "DialBlockerBox", SizeFlagsHorizontal = SizeFlags.ExpandFill };
        var headRow = new HBoxContainer { Name = "DialBlockerTop", SizeFlagsHorizontal = SizeFlags.ExpandFill };
        blockersHead.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        blockersHead.AutowrapMode = TextServer.AutowrapMode.WordSmart;
        headRow.AddChild(blockersHead);
        var close = new OwnedButton("DialBlockerClose", "×", "Close this list (Escape)");
        close.Pressed += CloseBlockers;
        headRow.AddChild(close);
        box.AddChild(headRow);
        var scroll = new ScrollContainer { Name = "DialBlockerScroll", SizeFlagsHorizontal = SizeFlags.ExpandFill, SizeFlagsVertical = SizeFlags.ExpandFill, HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled };
        scroll.AddChild(blockersRows);
        box.AddChild(scroll);
        blockersPanel.AddChild(box);
        AddChild(blockersPanel);
    }

    private void OnDialChanged()
    {
        if (blockedPlace is int place && (Table.Dial.Cap == null || Table.Dial.Place(place).State != DialState.Blocked)) blockedPlace = null;
        Hear();
    }

    private void CloseBlockers()
    {
        if (blockedPlace == null) return;
        blockedPlace = null;
        blockersPanel.Visible = false;
        Due();
    }

    // IKeepsKeys: keep arrows, digits (including numpad), Enter, Escape, and seat/retained twist keys while the dial has focus.
    public bool Keeps(string key) => key is "Left" or "Right" or "Up" or "Down" or "Enter" or "Kp Enter" or "Escape"
        || (key.Length == 1 && key[0] is >= '0' and <= '9')
        || (key.Length == 4 && key.StartsWith("Kp ", StringComparison.Ordinal) && key[3] is >= '0' and <= '9')
        || Table.Dial.IsSeat(key)
        || Table.Dial.ItemOf(held, key) != null
        || Table.Dial.ItemOf(null, key) != null;

    private float Radius(Vector2 middle) => Math.Max(1, Math.Min(Math.Min(middle.X, Size.X - middle.X), Math.Min(middle.Y, Size.Y - middle.Y)) - PartStyles.Now.Of(Id).Gap);
    private Vector2 Centre => PartLooks.Point(Id, "cap", Size);

    private void SubmitCap(string text)
    {
        if (string.IsNullOrWhiteSpace(text)) { GrabFocus(); SyncCapField(true); return; }
        var (parsed, error) = CapNaming.Parse(text);
        if (error != null) { say(error); return; }
        if (parsed is int cap)
        {
            Host.Click(cap);
            GrabFocus();
            SyncCapField(true);
        }
    }

    private void CapFieldInput(InputEvent e)
    {
        if (e is InputEventKey { Pressed: true, Keycode: Key.Escape })
        {
            GrabFocus();
            SyncCapField(true);
            capField.AcceptEvent();
        }
    }

    private void SyncCapField(bool force = false)
    {
        if (!force && capField.HasFocus()) return;
        capField.Text = Table.Dial.Cap is int named ? CapNaming.Cell(named) : "";
    }

    protected override void Refresh()
    {
        if (!PartStyles.Stands) return;
        TokenSet t = Look;
        if (!ReferenceEquals(dressed, t)) Dress(t);
        TwistDial dial = Table.Dial; Vector2 middle = Centre; float radius = Radius(middle), wide = radius * Middle * 1.65f;
        var (capFont, capSize) = PartLooks.Type(t, Id, TextRole.Heading);
        capField.AddThemeFontOverride("font", capFont); capField.AddThemeFontSizeOverride("font_size", capSize);
        capField.AddThemeColorOverride("font_color", PartLooks.Ink(Id, "ink.primary"));
        capField.Editable = Table.Why == null;
        SyncCapField();
        PartLooks.Dress(twist, t, Id, TextRole.Value, "ink.primary"); PartLooks.Dress(says, t, Id, TextRole.Hint, "ink.secondary");

        // Integrator decision for P8.10: the middle readout shows the full name by cap and axis for the hovered or focused place.
        DialPlace? shown = over is int hover ? dial.Place(hover) : dial.Choice;
        string? chord = shown != null ? dial.KeyOf(shown) : null;
        if (Table.Why is { } why)
        {
            twist.Text = why;
            says.Text = "";
        }
        else if (dial.Cap == null)
        {
            twist.Text = "";
            says.Text = TwistDial.NoCap;
        }
        else if (shown != null)
        {
            bool typing = over == null && dial.Typed.Length > 0 && shown.Item.ToString() != dial.Typed;
            twist.Text = typing ? dial.Typed : $"{shown.Item} · {dial.Name(shown)}{(chord != null ? " · " + chord : "")}";
            says.Text = TwistDial.Says(shown, Table.Row);
        }
        else
        {
            twist.Text = "";
            says.Text = stretch.Running ? $"Checking {stretch.Answers.Count} of {stretch.Items.Count}" : TwistDial.Speaks(Table.Row) ?? "";
        }
        twist.Visible = twist.Text.Length > 0; says.Visible = says.Text.Length > 0;
        twist.TooltipText = twist.Text; says.TooltipText = says.Text;
        TooltipText = shown != null ? dial.Words(shown, Table.Row) : Title;
        words.Size = new Vector2(Math.Max(1, wide), Math.Max(1, radius * Middle * 1.55f));
        words.Position = middle - words.Size / 2;

        bool ready = Table.Why == null && dial.Cap != null;
        checks!.Visible = !stretch.Running; checks.Disabled = !ready; stops!.Visible = stretch.Running;
        twistList!.Disabled = !ready; names!.Disabled = Table.Why != null;
        Corner(checks, 0, 0); Corner(stops, 0, 0); Corner(names, 1, 0); Corner(twistList, 0, 1);
        RefreshBlockers(t, dial);
    }

    private void RefreshBlockers(TokenSet t, TwistDial dial)
    {
        if (blockedPlace is not int place || Table.Why != null || dial.Cap == null || dial.Place(place) is not { State: DialState.Blocked } one)
        {
            blockersPanel.Visible = false;
            return;
        }
        PartLooks.Dress(blockersHead, t, Id, TextRole.Label, "ink.primary");
        blockersHead.Text = dial.Blocks(one) ?? "";
        blockersHead.TooltipText = blockersHead.Text;
        foreach (Node old in blockersRows.GetChildren()) { blockersRows.RemoveChild(old); old.QueueFree(); }
        IReadOnlyList<DialBlocker> items = dial.Blockers(one);
        foreach (DialBlocker item in items)
        {
            DialBlocker target = item;
            var row = new HBoxContainer { SizeFlagsHorizontal = SizeFlags.ExpandFill };
            Label label = PartLooks.Text(t, Id, TextRole.Hint, "ink.primary", target.Label);
            label.SizeFlagsHorizontal = SizeFlags.ExpandFill; label.ClipText = true; label.TooltipText = target.Label;
            row.AddChild(label);
            var go = new OwnedButton("DialLook_" + target.Kind + "_" + target.Id, "Look", "Turn Local to " + target.Label);
            go.Pressed += () => look(target);
            row.AddChild(go);
            blockersRows.AddChild(row);
        }
        if (one.Pieces.Count == 0 && Table.Facts.Page is { Kind: CapFactKind.Straddlers, State: CapFactState.Waiting })
        {
            Label waiting = PartLooks.Text(t, Id, TextRole.Hint, "ink.secondary", "Pieces across the cut: not known yet");
            blockersRows.AddChild(waiting);
        }
        float maxHigh = Math.Max(t.Px("control.height") * 3, Size.Y * 0.42f);
        blockersPanel.Size = new Vector2(Math.Max(1, Size.X), maxHigh);
        blockersPanel.Position = new Vector2(0, Math.Max(0, Size.Y - maxHigh));
        blockersPanel.Visible = true;
    }

    // The corners of the box lie outside the circle.
    private void Corner(Button button, int right, int down)
    {
        Vector2 size = button.GetCombinedMinimumSize(); button.Size = size; button.Position = new Vector2(right * (Size.X - size.X), down * (Size.Y - size.Y));
    }

    private void Dress(TokenSet t)
    {
        dressed = t;
        foreach (Button? old in new[] { names, checks, stops, twistList }) if (old != null) { RemoveChild(old); old.QueueFree(); }
        names = PartLooks.Tool(t, "DialName", "panel.capmap", "Name cap", "Name another cap", () => run("jumble.cap.name"));
        checks = PartLooks.Tool(t, "DialCheck", "task.running", "Check", "Check every twist of this cap, in the menu's order. No turn is made.", () => { stretch.Mark(1, TwistStretch.Last); Tell(check()); });
        stops = PartLooks.Tool(t, "DialStop", "task.cancel", "Stop", "Stop here and keep what is checked", stretch.Stop);
        twistList = PartLooks.Tool(t, "DialChecks", "panel.inspector", "Twist check", "Open the Twist check list for N_c, floor, ΔN, Δn_h and Δu", OpenTwistChecks);
        foreach (Button one in new[] { names, checks, stops, twistList }) AddChild(one);
        MoveChild(blockersPanel, GetChildCount() - 1);
    }

    private void OpenTwistChecks()
    {
        if (Host.Local.Open != "twist_check") Host.Local.Toggle("twist_check");
    }

    private void Tell(string? why) { if (why != null) say(why); }

    private void PressPlace(int place, UserEvent asked)
    {
        Table.Dial.Choose(place, asked);
        TakePlace(asked);
    }

    private void TakePlace(UserEvent asked)
    {
        DialPlace? choice = Table.Dial.Choice;
        if (Table.Why == null && Table.Dial.Cap != null && choice is { State: DialState.Blocked } && Table.Row.Steps.Count == 0)
        {
            blockedPlace = choice.At;
            if (choice.Pieces.Count == 0) Table.Pieces(Host.Local.Open, Host.Local.Toggle, asked);
            Tell(Table.Take(asked));
            Due();
            return;
        }
        CloseBlockers();
        Tell(Table.Take(asked));
    }

    // The place under a point: on the rings, not in the middle and not in a corner.
    private int? Under(Vector2 at)
    {
        if (blockersPanel.Visible && blockersPanel.GetRect().HasPoint(at)) return null;
        Vector2 from = at - Centre; float far = from.Length(), radius = Radius(Centre);
        return far < radius * Middle || far > radius * Outer + PartStyles.Now.Of(Id).Gap ? null : TwistDial.Under(from.X, from.Y);
    }

    public override string _GetTooltip(Vector2 at)
    {
        if (Under(at) is not int place) return (at - Centre).Length() < Radius(Centre) * Middle ? "1 to 59 and Enter takes a twist; so do the arrows, and a seat key with a second key" : "";
        DialPlace one = Table.Dial.Place(place);
        string? chord = Table.Dial.KeyOf(one);
        return string.Join("\n", new[] { Table.Dial.Words(one, Table.Row), chord != null ? "Key: " + chord : null, one.GroupName, Table.Dial.Blocks(one) }.Where(line => !string.IsNullOrEmpty(line)));
    }

    public override void _Notification(int what)
    {
        if (what == NotificationMouseExit && over != null) { over = null; Due(); }
    }

    public override void _GuiInput(InputEvent e)
    {
        switch (e)
        {
            case InputEventMouseMotion motion:
                if (Under(motion.Position) is var now && now != over)
                {
                    over = now;
                    MouseDefaultCursorShape = now == null ? CursorShape.Arrow : CursorShape.PointingHand;
                    Due();
                }
                break;
            case InputEventMouseButton { ButtonIndex: MouseButton.Left, Pressed: true } press:
                GrabFocus(); AcceptEvent();
                if (Under(press.Position) is int place) PressPlace(place, UserEvent.Click("dial"));
                break;
            case InputEventKey key when Keyed(key): AcceptEvent(); break;
        }
    }

    private static string? PhysicalCode(Key key) => key switch
    {
        >= Key.A and <= Key.Z => "Key" + (char)('A' + (key - Key.A)),
        Key.Semicolon => "Semicolon",
        Key.Apostrophe => "Quote",
        Key.Comma => "Comma",
        Key.Period => "Period",
        Key.Slash => "Slash",
        Key.Bracketleft => "BracketLeft",
        Key.Bracketright => "BracketRight",
        Key.Minus => "Minus",
        Key.Equal => "Equal",
        Key.Quoteleft => "Backquote",
        _ => null,
    };

    private bool Keyed(InputEventKey key)
    {
        Key physical = key.PhysicalKeycode != Key.None ? key.PhysicalKeycode : key.Keycode;
        string name = LiveSeatHold.NormalizeKey(PhysicalCode(physical), OS.GetKeycodeString(key.Keycode)) ?? OS.GetKeycodeString(physical);
        if (!key.Pressed) { if (name != held) return false; held = null; QueueRedraw(); return true; }
        if (key.CtrlPressed || key.AltPressed || key.MetaPressed) return false;
        TwistDial dial = Table.Dial;
        int by = key.Keycode switch { Key.Right => 1, Key.Left => -1, Key.Down => TwistDial.GroupSize, Key.Up => -TwistDial.GroupSize, _ => 0 };
        if (by != 0) { CloseBlockers(); dial.Move(by, UserEvent.Key(key.Keycode.ToString())); return true; }
        // One press is one turn: a key that repeats lays nothing.
        if (key.Echo) return key.Keycode is not (Key.Tab or Key.Backtab);
        if (DigitOf(key) is int digit) { CloseBlockers(); dial.Digit(digit, UserEvent.Key(name)); return true; }
        if (key.Keycode is Key.Enter or Key.KpEnter) { TakePlace(UserEvent.Key("Enter")); return true; }
        if (key.Keycode == Key.Escape) { if (blockedPlace != null) CloseBlockers(); else ReleaseFocus(); return true; }
        if (held == null && dial.IsSeat(name)) { held = name; QueueRedraw(); return true; }
        if (dial.ItemOf(held, name) is not int item) return false;
        PressPlace(dial.PlaceOf(item), UserEvent.Key(held == null ? name : held + "+" + name));
        return true;
    }

    public override void _Draw()
    {
        if (!PartStyles.Stands) return;
        TwistDial dial = Table.Dial; Vector2 middle = Centre; float radius = Radius(middle), arc = radius * (Outer + Inner) / 2 * Mathf.Tau / TwistDial.Count, line = Math.Max(1, Look.Px("border.width"));
        Color ink = PartLooks.Ink(Id, "ink.primary"), dim = PartLooks.Ink(Id, "ink.secondary"), grid = PartLooks.Ink(Id, "line.grid"), strong = PartLooks.Ink(Id, "line.strong");
        DrawArc(middle, radius * Middle, 0, Mathf.Tau, 96, grid, line, true); DrawArc(middle, radius * Outer, 0, Mathf.Tau, 120, grid, line, true);
        bool live = Table.Why == null && dial.Cap != null; int? loose = dial.Loose(Table.Row); var type = PartLooks.Type(Look, Id, TextRole.Hint);
        int every = TwistDial.Every(radius * Numbers, PartLooks.Wide(type, "59") + Look.Px("border.width") * 2);
        foreach (DialPlace place in dial.Places)
        {
            float turned = (float)TwistDial.Turned(place.At) - Mathf.Pi / 2; Vector2 way = Vector2.FromAngle(turned); Vector2 at = middle + way * radius * (Outer + Inner) / 2;
            bool shown = live && place.State != DialState.Unknown; Color mark = shown ? ink : dim;
            if (place.Group >= 0 && place.At % TwistDial.GroupSize == 0)
            {
                Vector2 edge = Vector2.FromAngle(turned - Mathf.Pi / TwistDial.Count);
                DrawLine(middle + edge * radius * Inner, middle + edge * radius * Outer, strong, line, true);
            }
            if (live && place.State == DialState.Blocked) Sector(middle, radius, turned, PartLooks.Ink(Id, "ground.cap_blocked"), true, line);
            if (over == place.At) Sector(middle, radius, turned, PartLooks.Ink(Id, "mark.hovered"), false, line);
            if (loose == place.At) Dashed(middle, radius, turned, PartLooks.Ink(Id, "state.preview"), line * 2);
            if (dial.Chosen == place.At) Sector(middle, radius, turned, PartLooks.Ink(Id, "mark.selected"), false, line * 2);
            Kind(at, way, place, Math.Min(arc, radius * (Outer - Inner)) * .36f, mark, live && place.State == DialState.Possible, line);
            if (live) Sign(middle, way, radius, place.State, mark, line);
            // A number between two that stand would lie on them: the middle and the tip say it then.
            if (place.At % every == 0) Number(type, middle + way * radius * Numbers, place, dial.Chosen == place.At ? ink : dim);
        }
        // P8.10: draw each held-seat group's seat key (Z, X, C, S) at the group midpoint on the inner seat track.
        for (int group = 1; group <= SeatKeys.Seats; group++)
        {
            if (dial.SeatKeyOf(group) is not { } seatKey) continue;
            float midAngle = (float)((group * TwistDial.GroupSize + (TwistDial.GroupSize - 1) * 0.5) * Math.Tau / TwistDial.Count) - Mathf.Pi / 2;
            Vector2 seatAt = middle + Vector2.FromAngle(midAngle) * radius * SeatTrack;
            Color seatInk = held == seatKey ? ink : dim;
            PartLooks.Write(this, type, seatAt - new Vector2(PartLooks.Wide(type, seatKey), PartLooks.High(type)) / 2, seatKey, seatInk);
        }
        FocusRing();
    }

    private void Number((Font Font, int Size) type, Vector2 at, DialPlace place, Color ink)
    {
        string text = place.Item.ToString(); PartLooks.Write(this, type, at - new Vector2(PartLooks.Wide(type, text), PartLooks.High(type)) / 2, text, ink);
    }

    private static Vector2[] Box(Vector2 middle, float radius, float turned)
    {
        float half = Mathf.Pi / TwistDial.Count;
        return new[] { middle + Vector2.FromAngle(turned - half) * radius * Inner, middle + Vector2.FromAngle(turned - half) * radius * Outer, middle + Vector2.FromAngle(turned + half) * radius * Outer, middle + Vector2.FromAngle(turned + half) * radius * Inner };
    }

    private void Sector(Vector2 middle, float radius, float turned, Color ink, bool filled, float line)
    {
        Vector2[] box = Box(middle, radius, turned);
        if (filled) { DrawColoredPolygon(box, ink); DrawLine(box[0], box[2], PartLooks.Ink(Id, "ink.secondary"), line, true); }
        else DrawPolyline(box.Append(box[0]).ToArray(), ink, line, true);
    }

    private void Dashed(Vector2 middle, float radius, float turned, Color ink, float line)
    {
        Vector2[] box = Box(middle, radius, turned);
        for (int i = 0; i < box.Length; i++) DrawDashedLine(box[i], box[(i + 1) % box.Length], ink, line, line * 2);
    }

    // Rest is a ring, a half turn a bar, a third a triangle, a fifth a pentagon, and two fifths one with a point in it. Full where the twist is possible.
    private void Kind(Vector2 at, Vector2 way, DialPlace place, float size, Color ink, bool full, float line)
    {
        if (place.State == DialState.Rest) { DrawArc(at, size, 0, Mathf.Tau, 16, ink, line, true); return; }
        int corners = place.Angle switch { 180 => 4, 120 => 3, _ => 5 };
        var shape = new Vector2[corners];
        for (int i = 0; i < corners; i++)
        {
            Vector2 corner = Vector2.FromAngle(way.Angle() + i * Mathf.Tau / corners) * size;
            shape[i] = at + (corners == 4 && i % 2 == 1 ? corner * .45f : corner);
        }
        if (full) DrawColoredPolygon(shape, ink);
        DrawPolyline(shape.Append(shape[0]).ToArray(), ink, line, true);
        if (place.Angle == 144) DrawCircle(at, Math.Max(1, size * .28f), full ? PartLooks.Ink(Id, "ground.read") : ink);
    }

    // On the outer edge: one point while the check is on its way, two where the exact check stopped at its limit.
    private void Sign(Vector2 middle, Vector2 way, float radius, DialState state, Color ink, float line)
    {
        if (state is not (DialState.Checking or DialState.Undecided)) return;
        Vector2 edge = middle + way * radius * (Outer - .03f), side = way.Orthogonal() * line * 2;
        if (state == DialState.Checking) DrawCircle(edge, line * 1.2f, ink); else { DrawCircle(edge - side, line * 1.2f, ink); DrawCircle(edge + side, line * 1.2f, ink); }
    }
}
