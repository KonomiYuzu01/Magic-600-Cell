using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;

namespace Magic600.Chrome;

// The tile that a solver gives a macro (I5.1 b): four triangles, each lit or not, and one of the table's four colours. Bit i of
// Lit is Cells[i]. Nothing here makes a tile up: a macro without a choice has the plain one, the outline alone, and a triangle
// is lit only in a colour that the solver chose. The note of the macro is kept with its tile, so each press sends it along.
public static class MacroTiles
{
    public const string Row = "macro.metadata.set", Prefix = "tile:", NeedsColour = "choose a colour for the tile first", NoTile = "this is no tile";
    public const int Colours = 4;
    // The drawing's own box, and its triangles in it.
    public const float Box = 24;
    public static readonly IReadOnlyList<(string Name, (float X, float Y)[] Corners)> Cells = new[]
    {
        ("top", new[] { (12f, 3.5f), (16.8f, 11.8f), (7.2f, 11.8f) }), ("middle", new[] { (7.2f, 11.8f), (16.8f, 11.8f), (12f, 20f) }),
        ("right", new[] { (12f, 20f), (16.8f, 11.8f), (21.5f, 20f) }), ("left", new[] { (2.5f, 20f), (7.2f, 11.8f), (12f, 20f) }),
    };
    private static readonly Regex Asked = new(@"\Atile:(?:plain|([0-9]|1[0-5]):([0-3]|-)):(macro:[0-9]{1,18}:.+)\z", RegexOptions.CultureInvariant | RegexOptions.Singleline);

    public static string Token(int colour) => "tile." + SolveMacroWords.Number(colour + 1);
    public static bool Lit(SolveMacroTile? tile, int cell) => tile != null && (tile.Lit >> cell & 1) == 1;
    public static string Words(SolveMacroTile? tile) => tile == null ? "Plain tile"
        : $"Tile: {(tile.Lit == 0 ? "nothing" : string.Join(" and ", Cells.Where((_, i) => Lit(tile, i)).Select(cell => cell.Name)))} lit, colour {SolveMacroWords.Number(tile.Colour + 1)} of {SolveMacroWords.Number(Colours)}";

    // The argument of a press: the whole tile that it asks for. Without a colour it asks for one; without either, for the plain tile.
    public static string Of(SolveMacro macro, int? lit, int? colour) =>
        $"{Prefix}{(lit is { } on ? $"{SolveMacroWords.Number(on)}:{(colour is { } of ? SolveMacroWords.Number(of) : "-")}" : "plain")}:{SolveMacros.Of(macro)}";
    // The macro's row that an argument is for, the tile as the host takes it, and why it is none.
    internal static (string Macro, string Tile, string? Why) Read(string argument) => Asked.Match(argument) is not { Success: true } asked ? ("", "", NoTile)
        : (asked.Groups[3].Value, asked.Groups[1].Success ? $"{{\"lit\":{asked.Groups[1].Value},\"colour\":{asked.Groups[2].Value}}}" : "null", asked.Groups[2].Value == "-" ? NeedsColour : null);
}
