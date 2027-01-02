using System;
using Godot;

namespace Magic600.Chrome;

// The blocks of an open copy (MacroBlocks), in the order of its turns: the place, the cell and the turn of each, and a line
// through a muted one. Only those in view are drawn. A click or an arrow key chooses one; a drag, or an arrow key with Ctrl,
// moves it; Space mutes it, Delete takes it out and Ctrl+S saves the rest. A change is a press like any other: the panel gates and raises it.
public sealed partial class MacroBlocksView : ScrollContainer, IOwnKeys
{
    private readonly MacroBlocks blocks;
    private readonly Action<string> press;
    private readonly Action chose;
    private readonly Control sheet = new() { MouseFilter = MouseFilterEnum.Ignore, SizeFlagsHorizontal = SizeFlags.ExpandFill };
    private TokenSet? t;
    private Font? font;
    private Vector2 cell = Vector2.One;
    private int size, gap, shown = -1;

    public MacroBlocksView(MacroBlocks blocks, Action<string> press, Action chose)
    {
        (this.blocks, this.press, this.chose, Name, FocusMode, HorizontalScrollMode, Visible) = (blocks, press, chose, "MacroBlocks", FocusModeEnum.All, ScrollMode.Disabled, false);
        AddChild(sheet); sheet.Draw += Paint; GetVScrollBar().ValueChanged += _ => sheet.QueueRedraw(); FocusEntered += sheet.QueueRedraw; FocusExited += sheet.QueueRedraw;
        Resized += () => { if (t != null) Refresh(t); };
    }

    // Ctrl+S: the turns that count are saved as a macro.
    public Action? Saves { get; init; }

    private int Columns => Math.Max(1, (int)((Size.X - GetVScrollBar().Size.X) / cell.X));
    private int Rows => (blocks.Blocks.Count + Columns - 1) / Columns;
    private int? Under(Vector2 at) => (int)((at.Y + ScrollVertical) / cell.Y) * Columns + (int)(at.X / cell.X) is var i && at.X < Columns * cell.X && i < blocks.Blocks.Count ? i : null;

    public void Refresh(TokenSet tokens)
    {
        (t, font, size, gap) = (tokens, ChromeTheme.Face(tokens, "ui"), (int)tokens.TypeSize("ui", "micro"), tokens.Px("space.1"));
        cell = new Vector2(font.GetStringSize("(00 00 00)", HorizontalAlignment.Left, -1, size).X + 3 * gap, 2 * font.GetHeight(size) + 3 * gap);
        (Visible, CustomMinimumSize, sheet.CustomMinimumSize) = (Rows > 0, new Vector2(0, cell.Y * Math.Min(Rows, 4)), new Vector2(0, cell.Y * Rows));
        int at = blocks.At ?? -1; if (at >= 0 && at != shown) ScrollVertical = (int)VirtualRows.Into(ScrollVertical, at / Columns, cell.Y, Size.Y);
        shown = at; sheet.QueueRedraw();
    }

    private void Paint()
    {
        if (t == null || font == null) return;
        (int first, int count) = VirtualRows.Range(Rows, cell.Y, ScrollVertical, Size.Y);
        for (int i = first * Columns; i < Math.Min(blocks.Blocks.Count, (first + count) * Columns); i++)
        {
            MacroBlock block = blocks.Blocks[i]; bool on = blocks.At == i; var box = new Rect2(i % Columns * cell.X, i / Columns * cell.Y, cell.X - gap, cell.Y - gap);
            sheet.DrawRect(box, t.C(block.Muted ? "surface.sunken" : "surface.raised")); sheet.DrawRect(box, t.C(on ? HasFocus() ? "focus.ring" : "state.selected" : "border.subtle"), false, t.Px(on ? "focus.width" : "border.width"));
            foreach ((string words, int line) in new[] { ($"{i + 1} · {block.Turn.Cell}", 0), (block.Turn.Turn, 1) })
                sheet.DrawString(font, box.Position + new Vector2(gap, gap + font.GetAscent(size) + line * font.GetHeight(size)), NumberKeeper.Words(sheet, font, size, words, box.Position.X + gap, box.Size.X - 2 * gap), HorizontalAlignment.Left, -1, size, t.C(block.Muted ? "text.dim" : "text.primary"));
            if (block.Muted) sheet.DrawLine(box.Position, box.End, t.C("text.dim"), t.Px("border.width"));
        }
    }

    public override string _GetTooltip(Vector2 at) => Under(at) is { } i ? MacroBlocks.Tip(blocks.Blocks[i], i) : "";
    public override Variant _GetDragData(Vector2 at) => Under(at) is { } i ? Variant.From(blocks.Of("move:" + i)) : new Variant();
    public override bool _CanDropData(Vector2 at, Variant data) => Under(at) != null && data.VariantType == Variant.Type.String && data.AsString().StartsWith(blocks.Of("move:"), StringComparison.Ordinal);
    public override void _DropData(Vector2 at, Variant data) { if (Under(at) is { } to) press(data.AsString() + ":" + to); }

    public override void _GuiInput(InputEvent e)
    {
        if (e is InputEventMouseButton { Pressed: true, ButtonIndex: MouseButton.Left } click && Under(click.Position) is { } hit) { GrabFocus(); blocks.Select(hit); chose(); }
        if (e is not InputEventKey { Pressed: true, AltPressed: false, MetaPressed: false } key || !blocks.Shown) return;
        if (key is { CtrlPressed: true, ShiftPressed: false, Keycode: Key.S }) { if (!key.Echo) Saves?.Invoke(); AcceptEvent(); return; }
        int at = blocks.At ?? -1, step = key.Keycode switch { Key.Left => -1, Key.Right => 1, Key.Up => -Columns, Key.Down => Columns, _ => 0 };
        string? what = key.CtrlPressed ? step == 0 ? null : $"move:{at}:{at + step}" : key.Keycode switch { Key.Delete => $"out:{at}", Key.Space => $"mute:{at}", _ => null };
        if (step != 0 && !key.CtrlPressed) { blocks.Select(at < 0 ? 0 : at + step); chose(); }
        else if (what == null) return;
        else if (!key.Echo && at >= 0 && at + step >= 0 && at + step < blocks.Blocks.Count) press(blocks.Of(what));
        AcceptEvent();
    }
}
