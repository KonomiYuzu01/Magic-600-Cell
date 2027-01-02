using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// Package P10 (P10.2–P10.6, P10.14): the third pane (`further`, seat `third`).
// Shows the head (name, source, state chip with its style role, Close button), any refusal or room/late line
// below, the keyboard-navigable chooser list (Up/Down/Enter/Esc), and the 3D stage opening when not in a drawer.
public sealed partial class ThirdPaneView : VBoxContainer, IPartControl, IDrawnPart
{
    private readonly ThirdPane _pane;
    private readonly Func<TokenSet> _tokens;
    private readonly Action _close;
    private readonly HBoxContainer _head = new() { Name = "ThirdHead" };
    private readonly Label _name;
    private readonly Label _source;
    private readonly PanelContainer _stateChip = new() { Name = "ThirdState", ThemeTypeVariation = "Chip", Visible = false };
    private readonly Label _stateLabel;
    private readonly Button _closeButton;
    private readonly Label _message;
    private readonly ChooserList _list;
    private readonly Control _stage;
    private bool _on, _due = true, _filled;
    private string _title = ThirdPane.Title;

    public ThirdPaneView(ThirdPane pane, Func<TokenSet> tokens, Action close)
    {
        (_pane, _tokens, _close) = (pane, tokens, close);
        Name = "ThirdPane";
        SizeFlagsHorizontal = SizeFlags.ExpandFill;
        SizeFlagsVertical = SizeFlags.ExpandFill;
        AccessibilityName = ThirdPane.Title;

        _name = ChromeWidgets.Text(ThirdPane.Title, "AccentLabel", true);
        _name.Name = "ThirdName";
        _name.SizeFlagsHorizontal = SizeFlags.ExpandFill;
        _head.AddChild(_name);

        _source = ChromeWidgets.Text("", "MicroLabel");
        _source.Name = "ThirdSource";
        _source.Visible = false;
        _head.AddChild(_source);

        _stateLabel = ChromeWidgets.Text("", "MicroLabel");
        _stateLabel.Name = "ThirdStateLabel";
        _stateChip.AddChild(_stateLabel);
        _stateChip.SizeFlagsVertical = SizeFlags.ShrinkCenter;
        _head.AddChild(_stateChip);

        _closeButton = ChromeWidgets.Tool("Close", "Close third view (Esc)");
        _closeButton.Name = "ThirdClose";
        _closeButton.FocusMode = FocusModeEnum.All;
        _closeButton.AccessibilityName = "Close third view";
        _closeButton.Pressed += _close;
        _head.AddChild(_closeButton);
        AddChild(_head);

        _message = ChromeWidgets.Text("", "DimLabel");
        (_message.Name, _message.AutowrapMode, _message.SizeFlagsHorizontal, _message.Visible) =
            ("ThirdMessage", TextServer.AutowrapMode.WordSmart, SizeFlags.ExpandFill, false);
        AddChild(_message);

        _list = new ChooserList(_pane, _tokens, _close);
        AddChild(_list.Scroll);

        _stage = new Control
        {
            Name = "ThirdStage",
            SizeFlagsHorizontal = SizeFlags.ExpandFill,
            SizeFlagsVertical = SizeFlags.ExpandFill,
            MouseFilter = MouseFilterEnum.Ignore,
            Visible = false,
        };
        AddChild(_stage);

        _pane.Changed += Tell;
        PartStyles.Changed += Dress;
        Resized += LayList;
        Dress();
    }

    public override void _Notification(int what)
    {
        if (what != NotificationPredelete) return;
        _pane.Changed -= Tell;
        PartStyles.Changed -= Dress;
    }

    public Control Body => this;
    public string Id => Parts.Further;
    public string Title => _pane.Head is { } h ? h.Name : ThirdPane.Title;
    public bool Filled => _pane.IsOpen;
    public PartNeed Need => PartNeed.FromTheStart;
    public bool MayLeave => false;
    public event Action? Changed;
    public string? Settle() => null;
    public void Leave() { }
    public bool Home() => true;
    public void Shown(bool now) { _on = now; if (_on && _due) Refresh(); }

    // The window lays a part that it opens a step later, so the list is offered the keys until it is seen.
    public void Take() => Take(20);
    private void Take(int again)
    {
        if (!IsInstanceValid(this) || !IsInstanceValid(_list)) return;
        if (_list.IsVisibleInTree()) _list.GrabFocus();
        else if (again > 0 && Engine.GetMainLoop() is SceneTree tree) tree.CreateTimer(.02).Timeout += () => Take(again - 1);
    }

    public PaneRect? StageRect()
    {
        if (!IsInstanceValid(this) || !IsVisibleInTree() || !_pane.IsOpen || !_pane.WantsOpening || !_stage.Visible) return null;
        Rect2 r = _stage.GetGlobalRect();
        int w = (int)MathF.Round(r.Size.X), h = (int)MathF.Round(r.Size.Y);
        return w > 0 && h > 0 ? new PaneRect((int)MathF.Round(r.Position.X), (int)MathF.Round(r.Position.Y), w, h) : null;
    }

    public IEnumerable<Rect2> Openings() =>
        _pane.CanDraw && StageRect() is { } r ? new[] { new Rect2(r.X, r.Y, r.Width, r.Height) } : Array.Empty<Rect2>();

    private void Dress()
    {
        if (!IsInstanceValid(this)) return;
        TokenSet t = _tokens();
        int gap = PartStyles.Stands ? PartStyles.Now.Of(Parts.Further).Gap : t.Px("space.1");
        AddThemeConstantOverride("separation", gap);
        _head.AddThemeConstantOverride("separation", gap);
        ChromeIcons.Named(_closeButton, "pane.close", t, t.Px("icon.small"), ThirdPane.CloseRow, "Close");
        _closeButton.TooltipText = "Close third view (Esc)";
        _list.Dress();
        Tell();
    }

    private void Tell()
    {
        if (!IsInstanceValid(this)) return;
        _due = true;
        if (_on) Refresh();
        string nowTitle = Title;
        if (_filled == Filled && _title == nowTitle) return;
        (_filled, _title) = (Filled, nowTitle);
        Safe.Raise(Changed);
    }

    public void Refresh()
    {
        if (!IsInstanceValid(this)) return;
        _due = false;
        TokenSet t = _tokens();
        if (_pane.Head is { } head)
        {
            _name.Text = _name.TooltipText = head.Name;
            _source.Text = head.Source;
            _source.TooltipText = head.Source;
            _source.Visible = head.Source.Length > 0;
            _stateLabel.Text = head.StateWithPin;
            _stateChip.TooltipText = head.Binding.Tip;
            _stateChip.Visible = true;
            if (PartStyles.Stands)
            {
                Color ink = PartDress.Ink(Parts.Further, head.Role);
                _stateLabel.AddThemeColorOverride("font_color", ink);
                _source.AddThemeColorOverride("font_color", PartDress.Ink(Parts.Further, PartCell.Dim));
            }
            ChromeWidgets.Shorten(_stateChip, t.Px("space.4"));
        }
        else
        {
            _name.Text = _name.TooltipText = ThirdPane.Title;
            _source.Visible = false;
            _stateChip.Visible = false;
        }

        var lines = new List<string>(3);
        bool warns = false;
        if (_pane.Refusal is { Length: > 0 } refusal) { lines.Add(refusal); warns = true; }
        if (_pane.RoomLine is { Length: > 0 } room && !lines.Contains(room)) { lines.Add(room); warns = true; }
        if (_pane.LateLine is { Length: > 0 } late && !lines.Contains(late)) lines.Add(late);
        if (_pane.Head?.Note is { Length: > 0 } note && !lines.Contains(note)) lines.Add(note);
        _message.Text = string.Join("\n", lines);
        _message.TooltipText = _message.Text;
        _message.Visible = lines.Count > 0;
        if (PartStyles.Stands && lines.Count > 0)
            _message.AddThemeColorOverride("font_color", PartDress.Ink(Parts.Further, warns ? "severity.warning" : PartCell.Dim));

        bool showStage = _pane.IsOpen && _pane.WantsOpening;
        _stage.Visible = showStage;
        _list.Scroll.SizeFlagsVertical = showStage ? SizeFlags.Fill : SizeFlags.ExpandFill;
        _list.Refresh();
        LayList();
    }

    private void LayList()
    {
        if (!IsInstanceValid(this)) return;
        if (!_stage.Visible)
        {
            _list.Scroll.CustomMinimumSize = Vector2.Zero;
            return;
        }
        float want = _list.CustomMinimumSize.Y;
        float cap = Size.Y > 0 ? Math.Max(_list.RowHigh, Size.Y * 0.35f) : want;
        _list.Scroll.CustomMinimumSize = new Vector2(0, Math.Min(want, cap));
    }

    public override void _ShortcutInput(InputEvent @event)
    {
        if (!_pane.IsOpen || !IsVisibleInTree() || @event is not InputEventKey { Pressed: true, Echo: false, MetaPressed: false } key) return;
        if (GetViewport().GuiGetFocusOwner() is not { } owner || owner is LineEdit or TextEdit || !IsAncestorOf(owner)) return;
        string name = Keymap.KeyName(key.CtrlPressed, key.AltPressed, key.ShiftPressed, OS.GetKeycodeString(key.Keycode));
        if (name != "Escape") return;
        GetViewport().SetInputAsHandled();
        _close();
    }

    // Keyboard- and pointer-driven chooser list, drawn strictly from style tokens and PartDress.
    private sealed partial class ChooserList : Control, IKeepsKeys
    {
        private static readonly string[] Kept = { "Up", "Down", "Home", "End", "Enter", "Kp Enter", "Escape" };
        private readonly ThirdPane _pane;
        private readonly Func<TokenSet> _tokens;
        private readonly Action _close;
        private int _hover = -1;

        public ScrollContainer Scroll { get; }
        public float RowHigh { get; private set; } = 24;

        public ChooserList(ThirdPane pane, Func<TokenSet> tokens, Action close)
        {
            (_pane, _tokens, _close) = (pane, tokens, close);
            Name = "ThirdList";
            FocusMode = FocusModeEnum.All;
            SizeFlagsHorizontal = SizeFlags.ExpandFill;
            SizeFlagsVertical = SizeFlags.ExpandFill;
            AccessibilityName = "Third view list";
            Scroll = new ScrollContainer
            {
                Name = "ThirdListScroll",
                HorizontalScrollMode = ScrollContainer.ScrollMode.Disabled,
                FollowFocus = true,
                SizeFlagsHorizontal = SizeFlags.ExpandFill,
                SizeFlagsVertical = SizeFlags.ExpandFill,
            };
            Scroll.AddChild(this);
            MouseExited += () => { if (_hover != -1) { _hover = -1; QueueRedraw(); } };
            FocusEntered += QueueRedraw;
            FocusExited += QueueRedraw;
        }

        public bool Keeps(string key) => Kept.Contains(key);

        public void Dress()
        {
            if (!IsInstanceValid(this)) return;
            TokenSet t = _tokens();
            int row = t.Px("row.height");
            if (PartStyles.Stands)
            {
                var face = PartDress.Face(Parts.Further, TextRole.Value, t);
                int pad = PartStyles.Now.Of(Parts.Further).Gap;
                RowHigh = Math.Max(row, Mathf.Ceil(face.Font.GetHeight(face.Size)) + 2 * pad);
            }
            else RowHigh = Math.Max(1, row);
            Refresh();
        }

        public void Refresh()
        {
            if (!IsInstanceValid(this)) return;
            int rows = Math.Max(1, _pane.Entries.Count);
            float high = rows * RowHigh;
            if (!Mathf.IsEqualApprox(CustomMinimumSize.Y, high)) CustomMinimumSize = new Vector2(0, high);
            ScrollToSelected();
            QueueRedraw();
        }

        private void ScrollToSelected()
        {
            int idx = _pane.SelectedIndex;
            if (idx < 0 || Scroll.Size.Y < 1) return;
            float top = idx * RowHigh, bottom = top + RowHigh;
            if (top < Scroll.ScrollVertical) Scroll.ScrollVertical = (int)top;
            else if (bottom > Scroll.ScrollVertical + Scroll.Size.Y) Scroll.ScrollVertical = (int)(bottom - Scroll.Size.Y);
        }

        public override void _Draw()
        {
            if (!PartStyles.Stands || Size.X < 8) return;
            TokenSet t = _tokens();
            int inset = Math.Max(PartStyles.Now.Of(Parts.Further).Inset, t.Px("space.2"));
            int gap = Math.Max(PartStyles.Now.Of(Parts.Further).Gap, t.Px("space.1"));
            var value = PartDress.Face(Parts.Further, TextRole.Value, t);
            var hint = PartDress.Face(Parts.Further, TextRole.Hint, t);

            if (_pane.Entries.Count == 0)
            {
                float y = (RowHigh - value.Font.GetHeight(value.Size)) / 2f + value.Font.GetAscent(value.Size);
                DrawString(value.Font, new Vector2(inset, y), NumberKeeper.Words(this, value.Font, value.Size, "No views available", inset), HorizontalAlignment.Left, Math.Max(1, Size.X - 2 * inset), value.Size, PartDress.Ink(Parts.Further, PartCell.Dim));
                return;
            }

            float from = Scroll.ScrollVertical, to = from + Math.Max(Size.Y, Scroll.Size.Y);
            for (int i = 0; i < _pane.Entries.Count; i++)
            {
                float top = i * RowHigh;
                if (top + RowHigh < from || top > to) continue;
                ThirdView entry = _pane.Entries[i];
                bool chosen = _pane.Chosen != null && string.Equals(_pane.Chosen.Id, entry.Id, StringComparison.Ordinal);
                bool selected = i == _pane.SelectedIndex;
                bool hovered = i == _hover;
                var box = new Rect2(0, top, Size.X, RowHigh);

                if (chosen) DrawRect(box, PartDress.Ink(Parts.Further, "ground.raised"));
                else if (hovered) DrawRect(box, PartDress.Ink(Parts.Further, "ground.control"));
                if (chosen) DrawRect(new Rect2(0, top, Math.Max(2, gap), RowHigh), PartDress.Ink(Parts.Further, "accent.line"));
                if (selected && HasFocus()) DrawRect(box.Grow(-0.5f), PartDress.Ink(Parts.Further, "accent.line"), false, 1);
                else if (hovered) DrawRect(box.Grow(-0.5f), PartDress.Ink(Parts.Further, "line.region"), false, 1);

                string badge = ThirdPane.StateLabel(entry.Binding);
                float badgeW = Mathf.Ceil(hint.Font.GetStringSize(badge, HorizontalAlignment.Left, -1, hint.Size).X);
                float right = Size.X - inset;
                float badgeX = right - badgeW;
                float labelRoom = Math.Max(1, badgeX - inset - 2 * gap);
                string label = NumberKeeper.Flow(value.Font, value.Size, entry.Words, labelRoom, 1);
                float baseY = top + (RowHigh - value.Font.GetHeight(value.Size)) / 2f + value.Font.GetAscent(value.Size);
                DrawString(value.Font, new Vector2(inset, baseY), NumberKeeper.Words(this, value.Font, value.Size, label, inset, labelRoom), HorizontalAlignment.Left, labelRoom, value.Size,
                    PartDress.Ink(Parts.Further, chosen ? "accent.line" : PartCell.Plain));

                if (badgeX > inset + gap)
                {
                    float hintY = top + (RowHigh - hint.Font.GetHeight(hint.Size)) / 2f + hint.Font.GetAscent(hint.Size);
                    DrawString(hint.Font, new Vector2(badgeX, hintY), NumberKeeper.Words(this, hint.Font, hint.Size, badge, badgeX, badgeW + 2), HorizontalAlignment.Left, badgeW + 2, hint.Size,
                        PartDress.Ink(Parts.Further, ThirdPane.StateRole(entry.Binding)));
                }
            }
        }

        public override void _GuiInput(InputEvent @event)
        {
            switch (@event)
            {
                case InputEventMouseMotion move:
                    int at = RowAt(move.Position.Y);
                    if (at != _hover)
                    {
                        _hover = at;
                        MouseDefaultCursorShape = at >= 0 ? CursorShape.PointingHand : CursorShape.Arrow;
                        TooltipText = at >= 0 ? _pane.Entries[at].Words + " \u00b7 " + _pane.Entries[at].Binding.Tip : "";
                        QueueRedraw();
                    }
                    return;
                case InputEventMouseButton { ButtonIndex: MouseButton.Left, Pressed: true } press:
                    AcceptEvent();
                    GrabFocus();
                    int clicked = RowAt(press.Position.Y);
                    if (clicked >= 0)
                    {
                        _pane.Select(clicked);
                        _pane.Choose(_pane.Entries[clicked].Id);
                    }
                    return;
                case InputEventKey { Pressed: true, MetaPressed: false } key:
                    string name = Keymap.KeyName(key.CtrlPressed, key.AltPressed, key.ShiftPressed, OS.GetKeycodeString(key.Keycode));
                    if (!Keeps(name)) return;
                    AcceptEvent();
                    switch (name)
                    {
                        case "Up": _pane.MoveSelection(-1); break;
                        case "Down": _pane.MoveSelection(1); break;
                        case "Home": _pane.Select(0); break;
                        case "End": _pane.Select(_pane.Entries.Count - 1); break;
                        case "Enter" or "Kp Enter": if (!key.Echo) _pane.ChooseSelected(); break;
                        case "Escape": if (!key.Echo) _close(); break;
                    }
                    return;
            }
        }

        private int RowAt(float y)
        {
            if (RowHigh <= 0 || y < 0) return -1;
            int idx = (int)(y / RowHigh);
            return idx >= 0 && idx < _pane.Entries.Count ? idx : -1;
        }
    }
}
