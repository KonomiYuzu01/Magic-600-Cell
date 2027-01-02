using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The tile of a macro beside its name (MacroTiles): the outline in the ink of the words, and the lit triangles in the tile's
// colour. On hover it says the same in words.
public sealed partial class MacroTile : Control
{
    // As many tiles stand before a line that names several macros; the line names them all.
    private const int Most = 8;
    private readonly SolveMacroTile? tile;
    private readonly TokenSet tokens;

    public MacroTile(SolveMacroTile? tile, TokenSet tokens, string name, string size = "icon.small")
    {
        (this.tile, this.tokens, Name, TooltipText, MouseFilter) = (tile, tokens, "MacroTile", name + "\n" + MacroTiles.Words(tile), MouseFilterEnum.Pass);
        (CustomMinimumSize, SizeFlagsVertical) = (Vector2.One * tokens.Px(size), SizeFlags.ShrinkCenter);
    }

    // The tiles of the macros that a line names, before its words. One that is not read yet has none, for it may have a colour.
    public static void Before(Control line, IEnumerable<string> records, Func<string, SolveMacro?>? of, TokenSet t)
    {
        foreach (string record in records.Take(Most)) if (of?.Invoke(record) is { } macro) line.AddChild(new MacroTile(macro.Tile, t, macro.Name));
    }

    public override void _Draw() => Paint(this, tile, new Rect2(Vector2.Zero, Vector2.One * Math.Min(Size.X, Size.Y)), tokens);

    // The same picture in a control that draws many.
    public static void Paint(CanvasItem on, SolveMacroTile? tile, Rect2 box, TokenSet tokens)
    {
        float scale = box.Size.X / MacroTiles.Box;
        Vector2[][] cells = MacroTiles.Cells.Select(cell => cell.Corners.Select(at => box.Position + new Vector2(at.X, at.Y) * scale).ToArray()).ToArray();
        for (int i = 0; i < cells.Length; i++) if (MacroTiles.Lit(tile, i)) on.DrawColoredPolygon(cells[i], tokens.C(MacroTiles.Token(tile!.Colour)));
        foreach (Vector2[] cell in cells) on.DrawPolyline(cell.Append(cell[0]).ToArray(), tokens.C("text.secondary"), Math.Max(1, 1.8f * scale), true);
    }
}
