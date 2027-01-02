using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The stretch of a cap's turns in Local's Twist check section (TwistStretch): the strip of the menu's items, the same stretch in
// numbers, Check and Stop, and the answers. It stays the same control while the sections around it are built again.
public sealed partial class TwistStretchView : VBoxContainer
{
    private readonly TwistStretch model;
    private readonly Func<TokenSet> tokens;
    private readonly Func<string?> check;
    private readonly StretchStrip strip;
    private readonly PlainField field = new() { Name = "StretchField", PlaceholderText = "12-20", TooltipText = "The items to check, as 12-20, then Enter", CustomMinimumSize = new Vector2(72, 0) };
    private readonly OwnedButton stop = new("StretchStop", "Stop", "Stop here and keep what is checked");
    private readonly Label said = ChromeWidgets.Text("", "MicroLabel");
    private readonly VBoxContainer rows = new() { Name = "StretchRows" };
    private readonly ScrollContainer scroll = new() { Name = "StretchScroll", SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private (int Asked, int Answers, bool Running) shown;
    private (int, int) marked = (-1, -1);
    // Why the last press checked nothing. It stands until a person goes on.
    private string? refused;

    public TwistStretchView(TwistStretch model, Func<TokenSet> tokens, Func<string?> check)
    {
        this.model = model; this.tokens = tokens; this.check = check; Name = "TwistStretch";
        strip = new StretchStrip(model, tokens, by => scroll.ScrollVertical += by); AddChild(strip);
        var line = new HFlowContainer(); AddChild(line);
        var ask = new OwnedButton("StretchCheck", "Check", "Check these turns in the menu's order. No turn is made.");
        ask.Pressed += Ask; field.TextSubmitted += _ => Ask(); stop.Pressed += model.Stop;
        // What is typed is the mark as soon as it reads; what does not read stays as it was typed.
        field.TextChanged += text => { Say(null); if (TwistStretch.Read(text) is { } read) { marked = read; model.Mark(read.From, read.To); } };
        line.AddChild(field); line.AddChild(ask); line.AddChild(stop);
        said.Name = "StretchSaid"; said.AutowrapMode = TextServer.AutowrapMode.WordSmart; AddChild(said);
        rows.AddThemeConstantOverride("separation", 0); scroll.AddChild(rows); AddChild(scroll);
        model.Changed += () => { if (IsInstanceValid(this)) Show(false); }; Show(true);
    }

    private void Ask()
    {
        if (TwistStretch.Read(field.Text) is not { } read) { Say(TwistStretch.Unread); return; }
        model.Mark(read.From, read.To); Say(check());
    }

    private void Say(string? why) => said.Text = (refused = why) ?? model.Words;

    // all: the rows are made again, for another check or another theme. Otherwise the new answers go into their rows.
    public void Show(bool all)
    {
        // The numbers follow a drag, and never take the place of what is being typed.
        if (marked != (model.From, model.To)) { marked = (model.From, model.To); field.Text = $"{model.From}-{model.To}"; refused = null; }
        strip.QueueRedraw(); Say(refused); stop.Disabled = !model.Running; scroll.Visible = model.Items.Count > 0;
        (int Asked, int Answers, bool Running) now = (model.Asked, model.Answers.Count, model.Running);
        if (!all && now == shown) return;
        bool anew = all || now.Asked != shown.Asked || now.Answers < shown.Answers;
        if (anew) { SessionWidgets.Clear(rows); rows.AddChild(Row(KeptChecks.Columns.Skip(1).Prepend("item").ToArray(), null, "text.dim")); }
        for (int at = anew ? 0 : shown.Answers; at < (anew || !now.Running ? model.Items.Count : now.Answers); at++)
        {
            Control row = Answer(at);
            if (!anew) { Node old = rows.GetChild(at + 1); rows.RemoveChild(old); old.QueueFree(); }
            rows.AddChild(row); rows.MoveChild(row, at + 1);
        }
        scroll.CustomMinimumSize = new Vector2(0, tokens().Px("control.height") * Math.Min(model.Items.Count + 1, 7));
        shown = now;
    }

    private Control Answer(int at)
    {
        TokenSet t = tokens(); SliceAnswer? answer = at < model.Answers.Count ? model.Answers[at] : null;
        Label? state = answer == null ? null : answer.State == SliceState.Undecided ? ScriptList.StateGlyph(t, "pending", "Undecided: " + CapStraddlers.AtLimit) : answer.State != SliceState.Checked ? ScriptList.StateGlyph(t, "failed", "No answer") : answer.Allowed ? ScriptList.StateGlyph(t, "ok", "OK") : ScriptList.StateGlyph(t, "failed", "Blocked");
        return Row(model.Cells(at), state, answer?.State == SliceState.Checked ? "text" : "text.dim");
    }

    private Control Row(IReadOnlyList<string> cells, Label? state, string colour)
    {
        TokenSet t = tokens(); var row = new HBoxContainer { CustomMinimumSize = new Vector2(0, t.Px("control.height")) };
        Label mark = state ?? ChromeWidgets.Text(""); mark.CustomMinimumSize = new Vector2(t.Px("control.height"), 0); row.AddChild(mark);
        row.AddChild(TwistCheckList.Line(cells, "ReadoutLabel", t.C(colour), "StretchRow")); return row;
    }
}

// The menu's items side by side. A drag marks a stretch; Left and Right move its end, with Shift its start, Home and End go to the
// menu's ends, and Up and Down scroll the answers.
internal sealed partial class StretchStrip : Control, IOwnKeys
{
    private readonly TwistStretch model;
    private readonly Func<TokenSet> tokens;
    private readonly Action<int> scrolls;
    private int? held;

    public StretchStrip(TwistStretch model, Func<TokenSet> tokens, Action<int> scrolls)
    {
        this.model = model; this.tokens = tokens; this.scrolls = scrolls; Name = "StretchStrip"; FocusMode = FocusModeEnum.All; MouseFilter = MouseFilterEnum.Stop;
        CustomMinimumSize = new Vector2(CutSlice.MenuItems * 2, tokens().Px("control.height")); SizeFlagsHorizontal = SizeFlags.ExpandFill;
        TooltipText = "Drag over the items to check"; FocusEntered += QueueRedraw; FocusExited += QueueRedraw;
    }

    private int At(Vector2 place) => Math.Clamp((int)(place.X * CutSlice.MenuItems / Math.Max(1, Size.X)), 0, TwistStretch.Last);

    public override string _GetTooltip(Vector2 at) => $"{TooltipText}\nItem {At(at)}, {(model.Cap is { } cap ? PinnedMenu.Turn(cap, At(at)) : "of the menu")}";

    public override void _GuiInput(InputEvent e)
    {
        switch (e)
        {
            case InputEventMouseButton { ButtonIndex: MouseButton.Left } press:
                held = press.Pressed ? At(press.Position) : null;
                if (held is { } first) { GrabFocus(); model.Mark(first, first); }
                AcceptEvent(); break;
            case InputEventMouseMotion motion when held is { } from: model.Mark(from, At(motion.Position)); AcceptEvent(); break;
            case InputEventKey { Pressed: true, CtrlPressed: false, AltPressed: false } key:
                int by = key.Keycode switch { Key.Left => -1, Key.Right => 1, Key.Home => -TwistStretch.Last, Key.End => TwistStretch.Last, _ => 0 };
                if (by != 0 && key.ShiftPressed) model.Mark(Math.Clamp(model.From + by, 0, model.To), model.To);
                else if (by != 0) model.Mark(model.From, Math.Clamp(model.To + by, model.From, TwistStretch.Last));
                else if (key.Keycode is Key.Up or Key.Down) scrolls((key.Keycode == Key.Up ? -1 : 1) * tokens().Px("control.height"));
                else return;
                AcceptEvent(); break;
        }
    }

    public override void _Draw()
    {
        TokenSet t = tokens(); float wide = Size.X / CutSlice.MenuItems;
        for (int item = 0; item < CutSlice.MenuItems; item++)
        {
            bool marked = item >= model.From && item <= model.To; float high = Size.Y * (item % 10 == 0 ? 0.8f : 0.5f);
            DrawRect(new Rect2(item * wide, Size.Y - high, Math.Max(1, wide - 1), high), t.C(marked ? "accent.base" : "text.dim"));
        }
        if (HasFocus()) DrawStyleBox(GetThemeStylebox("focus", "Button"), new Rect2(Vector2.Zero, Size));
    }
}
