using System;
using System.Collections.Generic;
using Godot;

namespace Magic600.Chrome;

// Package P10 (P10.21–P10.23, P10.25): six plane rings and four axis labels mounted in ChromeFrame.RoundView
// strictly outside the view opening. No compass, no picture in the view; colours and type come solely from
// PartStyles ("view.rings", roles line.* and ink.secondary). Every control has Tab focus, keys, and an
// AccessibilityName; digits pass through untouched.
public sealed partial class ViewRingsView : Control
{
    public const string StylePart = "view.rings";

    private readonly ViewRings _rings;
    private readonly string _viewName;
    private readonly Func<TokenSet> _tokens;
    private readonly Func<int> _stripWidth;
    private readonly RingStrip[] _strips = new RingStrip[6];
    private readonly AxisButton[] _axes = new AxisButton[4];

    public ViewRingsView(ViewRings rings, string viewName, Func<TokenSet> tokens, Func<int> stripWidth)
    {
        (_rings, _viewName, _tokens, _stripWidth) = (rings, viewName, tokens, stripWidth);
        Name = "ViewRings_" + viewName;
        MouseFilter = MouseFilterEnum.Ignore;
        ClipContents = true;

        for (int i = 0; i < 6; i++)
            _strips[i] = new RingStrip(this, i, ViewRings.CoordinatePlanes[i]);
        for (int a = 0; a < 4; a++)
            _axes[a] = new AxisButton(this, ViewRings.Axes[a]);

        // Add children in clockwise perimeter order for predictable Tab traversal:
        // w -> x–w -> x–z -> x -> y–w -> y–z -> y -> x–y -> z -> z–w.
        AddChild(_axes[3]);
        AddChild(_strips[2]);
        AddChild(_strips[1]);
        AddChild(_axes[0]);
        AddChild(_strips[4]);
        AddChild(_strips[3]);
        AddChild(_axes[1]);
        AddChild(_strips[0]);
        AddChild(_axes[2]);
        AddChild(_strips[5]);

        Resized += Lay;
        PartStyles.Changed += Dress;
        _rings.Changed += RedrawAll;
        Lay();
    }

    public override void _Notification(int what)
    {
        if (what != NotificationPredelete) return;
        PartStyles.Changed -= Dress;
        _rings.Changed -= RedrawAll;
    }

    public void LetGo()
    {
        _rings.EndDrag();
        RedrawAll();
    }

    public void Dress()
    {
        if (!IsInstanceValid(this)) return;
        Lay();
        RedrawAll();
    }

    private void RedrawAll()
    {
        if (!IsInstanceValid(this)) return;
        foreach (RingStrip s in _strips) if (IsInstanceValid(s)) s.QueueRedraw();
        foreach (AxisButton a in _axes) if (IsInstanceValid(a)) a.QueueRedraw();
    }

    private void Lay()
    {
        if (!IsInstanceValid(this)) return;
        int w = (int)MathF.Floor(Size.X), h = (int)MathF.Floor(Size.Y);
        RingPlacement placed = ViewRings.Place(new PaneRect(0, 0, w, h), _stripWidth());
        bool stands = placed.Rings.Count == 6 && placed.Axes.Count == 4;
        for (int i = 0; i < 6; i++)
        {
            _strips[i].Visible = stands;
            if (stands) Put(_strips[i], placed.Rings[i]);
        }
        for (int a = 0; a < 4; a++)
        {
            _axes[a].Visible = stands;
            if (stands) Put(_axes[a], placed.Axes[a]);
        }
    }

    private static void Put(Control control, PaneRect at)
    {
        var pos = new Vector2(at.X, at.Y);
        var size = new Vector2(at.Width, at.Height);
        if (control.Position != pos) control.Position = pos;
        if (control.Size != size) control.Size = size;
    }

    private Vector2 Centre => Size * 0.5f;

    private sealed partial class RingStrip : Control, IKeepsKeys
    {
        private readonly ViewRingsView _owner;
        private readonly int _index;
        private readonly RingPlane _plane;
        private bool _hover, _dragging;

        public RingStrip(ViewRingsView owner, int index, RingPlane plane)
        {
            (_owner, _index, _plane) = (owner, index, plane);
            Name = $"Ring_{owner._viewName}_{plane.A}_{plane.B}";
            FocusMode = FocusModeEnum.All;
            MouseFilter = MouseFilterEnum.Stop;
            MouseDefaultCursorShape = CursorShape.PointingHand;
            AccessibilityName = $"{owner._viewName} {plane.Name} ring";
            TooltipText = $"{owner._viewName} {plane.Name} plane: drag along ring, or focus and press Left/Right (5\u00b0, Shift 15\u00b0)";
            MouseEntered += () => { _hover = true; QueueRedraw(); };
            MouseExited += () => { _hover = false; QueueRedraw(); };
            FocusEntered += () => { _owner._rings.FocusedRing = _index; _owner._rings.HasFocus = true; QueueRedraw(); };
            FocusExited += () =>
            {
                if (_owner._rings.FocusedRing == _index) _owner._rings.HasFocus = false;
                if (_dragging) { _dragging = false; _owner._rings.EndDrag(); }
                QueueRedraw();
            };
        }

        // Only Left/Right (with optional Shift) belong to a focused ring; digits and all other keys pass through.
        public bool Keeps(string key) => key is "Left" or "Right" or "Shift+Left" or "Shift+Right";
        private string? Still => _owner._rings.StillPlane(_index);
        public override string _GetTooltip(Vector2 atPosition) => Still ?? TooltipText;

        public override void _Draw()
        {
            if (!PartStyles.Stands || Size.X < 4 || Size.Y < 4) return;
            bool focused = HasFocus();
            bool active = _dragging || _owner._rings.DraggingPlane == _index;
            var box = new Rect2(Vector2.Zero, Size);
            Color line = PartDress.Ink(StylePart, focused || active ? "accent.line" : _hover ? "line.strong" : "line.region");
            Color text = PartDress.Ink(StylePart, Still != null ? "ink.off" : focused || active || _hover ? "ink.primary" : "ink.secondary");
            int pad = Math.Max(1, _owner._tokens().Px("space.1"));

            if (active || _hover) DrawRect(box, PartDress.Ink(StylePart, "ground.control"));
            DrawRect(box.Grow(-0.5f), line, false, focused || active ? 1.5f : 1f);

            // Track rule and subtle degree ticks along the ring strip (outside the opening).
            bool horizontal = Size.X >= Size.Y;
            if (horizontal)
            {
                float midY = Size.Y * 0.5f;
                DrawLine(new Vector2(pad, midY), new Vector2(Size.X - pad, midY), PartDress.Ink(StylePart, "line.region"), 1f);
            }
            else
            {
                float midX = Size.X * 0.5f;
                DrawLine(new Vector2(midX, pad), new Vector2(midX, Size.Y - pad), PartDress.Ink(StylePart, "line.region"), 1f);
            }

            var (font, fontSize) = PartDress.Face(StylePart, TextRole.Hint, _owner._tokens());
            Vector2 measured = font.GetStringSize(_plane.Name, HorizontalAlignment.Left, -1, fontSize);
            float labelW = measured.X + 2 * pad, labelH = font.GetHeight(fontSize);
            var pill = new Rect2((Size.X - labelW) * 0.5f, (Size.Y - labelH) * 0.5f, labelW, labelH);
            DrawRect(pill, PartDress.Ink(StylePart, active || _hover ? "ground.control" : "ground.body"));
            float tx = Math.Max(1, (Size.X - measured.X) * 0.5f);
            float ty = (Size.Y - labelH) * 0.5f + font.GetAscent(fontSize);
            DrawString(font, new Vector2(tx, ty), NumberKeeper.Words(this, font, fontSize, _plane.Name, tx), HorizontalAlignment.Left, Size.X - 2, fontSize, text);
        }

        public override void _GuiInput(InputEvent @event)
        {
            switch (@event)
            {
                case InputEventMouseButton { ButtonIndex: MouseButton.Left } button:
                    AcceptEvent();
                    if (button.Pressed)
                    {
                        GrabFocus();
                        _dragging = true;
                        Vector2 at = Position + button.Position;
                        Vector2 centre = _owner.Centre;
                        _owner._rings.BeginDrag(_index, at.X, at.Y, centre.X, centre.Y);
                        QueueRedraw();
                    }
                    else if (_dragging)
                    {
                        _dragging = false;
                        _owner._rings.EndDrag();
                        QueueRedraw();
                    }
                    return;

                case InputEventMouseMotion motion when _dragging:
                    AcceptEvent();
                    Vector2 moved = Position + motion.Position;
                    Vector2 c = _owner.Centre;
                    _owner._rings.MoveDrag(moved.X, moved.Y, c.X, c.Y);
                    return;

                case InputEventKey { Pressed: true, MetaPressed: false } key:
                    string name = Keymap.KeyName(key.CtrlPressed, key.AltPressed, key.ShiftPressed, OS.GetKeycodeString(key.Keycode));
                    if (!Keeps(name)) return;
                    AcceptEvent();
                    _owner._rings.FocusedRing = _index;
                    _owner._rings.HasFocus = true;
                    _owner._rings.HandleKey(key.Keycode == Key.Left ? "Left" : "Right", key.ShiftPressed);
                    return;
            }
        }
    }

    private sealed partial class AxisButton : Control, IKeepsKeys
    {
        private readonly ViewRingsView _owner;
        private readonly RingAxis _axis;
        private bool _hover, _pressed;

        public AxisButton(ViewRingsView owner, RingAxis axis)
        {
            (_owner, _axis) = (owner, axis);
            Name = $"Axis_{owner._viewName}_{axis.Name}";
            FocusMode = FocusModeEnum.All;
            MouseFilter = MouseFilterEnum.Stop;
            MouseDefaultCursorShape = CursorShape.PointingHand;
            AccessibilityName = $"{owner._viewName} {axis.Name} axis";
            TooltipText = $"Align {axis.Name} axis to the eye in {owner._viewName} (Enter)";
            MouseEntered += () => { _hover = true; QueueRedraw(); };
            MouseExited += () => { _hover = false; _pressed = false; QueueRedraw(); };
            FocusEntered += QueueRedraw;
            FocusExited += QueueRedraw;
        }

        public bool Keeps(string key) => key is "Enter" or "Kp Enter" or "Space";
        private string? Still => _owner._rings.StillAxis(_axis.Index);
        public override string _GetTooltip(Vector2 atPosition) => Still ?? TooltipText;

        public override void _Draw()
        {
            if (!PartStyles.Stands || Size.X < 4 || Size.Y < 4) return;
            bool focused = HasFocus();
            var box = new Rect2(Vector2.Zero, Size);
            Color line = PartDress.Ink(StylePart, focused || _pressed ? "accent.line" : _hover ? "line.strong" : "line.region");
            Color text = PartDress.Ink(StylePart, Still != null ? "ink.off" : focused || _pressed || _hover ? "ink.primary" : "ink.secondary");
            if (_pressed || _hover) DrawRect(box, PartDress.Ink(StylePart, _pressed ? "ground.raised" : "ground.control"));
            DrawRect(box.Grow(-0.5f), line, false, focused ? 1.5f : 1f);

            var (font, fontSize) = PartDress.Face(StylePart, TextRole.Label, _owner._tokens());
            Vector2 measured = font.GetStringSize(_axis.Name, HorizontalAlignment.Left, -1, fontSize);
            float tx = Math.Max(1, (Size.X - measured.X) * 0.5f);
            float ty = (Size.Y - font.GetHeight(fontSize)) * 0.5f + font.GetAscent(fontSize);
            DrawString(font, new Vector2(tx, ty), NumberKeeper.Words(this, font, fontSize, _axis.Name, tx), HorizontalAlignment.Left, Size.X - 2, fontSize, text);
        }

        public override void _GuiInput(InputEvent @event)
        {
            switch (@event)
            {
                case InputEventMouseButton { ButtonIndex: MouseButton.Left } button:
                    AcceptEvent();
                    if (button.Pressed)
                    {
                        GrabFocus();
                        _pressed = true;
                        QueueRedraw();
                    }
                    else
                    {
                        bool fire = _pressed && new Rect2(Vector2.Zero, Size).HasPoint(button.Position);
                        _pressed = false;
                        QueueRedraw();
                        if (fire) _owner._rings.AlignAxisToEye(_axis.Index);
                    }
                    return;

                case InputEventKey { Pressed: true, Echo: false, MetaPressed: false } key:
                    string name = Keymap.KeyName(key.CtrlPressed, key.AltPressed, key.ShiftPressed, OS.GetKeycodeString(key.Keycode));
                    if (!Keeps(name)) return;
                    AcceptEvent();
                    _owner._rings.AlignAxisToEye(_axis.Index);
                    return;
            }
        }
    }
}
