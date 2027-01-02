using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// Window package P6, the window itself: what its parts have beside the models, and that the program makes them. What they do on the screen is run in the
// engine (app/Live/P6MacrosUi.cs).
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> AdrP6WindowAll() => new (string, Action)[]
    {
        (nameof(P6WinStandsInTheProgram), P6WinStandsInTheProgram),
        (nameof(P6WinAPlaceIsReadAsItIsWritten), P6WinAPlaceIsReadAsItIsWritten),
        (nameof(P6WinTheFieldFindsNotesAndOrbits), P6WinTheFieldFindsNotesAndOrbits),
        (nameof(P6WinANoteKeepsTheTile), P6WinANoteKeepsTheTile),
        (nameof(P6WinNothingIsChosenForTheSolver), P6WinNothingIsChosenForTheSolver),
    };
    private static readonly string[] P6WinFiles = new[] { "ShelfView", "ShelfTiles", "ShelfPages", "SourceView", "PageRows", "MacroWindow" }.Select(name => $"tools/looklab/app/Chrome/Ui/{name}.cs").Append("renderer/shell/project/ShellAdapters.Macros.cs").ToArray();

    // P6.1. The line that makes each part, and no second Library beside it.
    private static void P6WinStandsInTheProgram()
    {
        string parts = Repo("renderer/shell/project/ShellParts.cs"), adapter = Repo("renderer/shell/project/ShellAdapters.Macros.cs"), window = Repo("tools/looklab/app/Chrome/Ui/MacroWindow.cs");
        foreach (string part in new[] { "Shelf", "Source" }) Check(Regex.IsMatch(parts, $@"new\(Parts\.{part}, chrome => ShellAdapters\.Macros\.{part}\(chrome\.Frame"), "the program does not make the part " + part);
        Check(adapter.Contains("_window = new MacroWindow(this, desk, () => frame.Tokens);", StringComparison.Ordinal) && window.Contains("new ShelfView(desk, window, tokens)", StringComparison.Ordinal) && window.Contains("new SourceView(desk, window, tokens)", StringComparison.Ordinal), "nothing makes the parts");
        Equal(Regex.Matches(string.Join("\n", Directory.EnumerateFiles(Path.Combine(Root, "renderer/shell/project"), "*.cs", SearchOption.AllDirectories).Select(File.ReadAllText)), @"new MacroDesk\(").Count, 1, "desks of macros in the program");
        // Every kind of further shelf that the adapter can fill is filled, and a press on one opens where it lives.
        foreach (string kind in new[] { "Blocks", "Sets", "States", "Tools", "OwnTools" }) Check(adapter.Contains($"desk.Shelf.Put(ShelfKind.{kind},", StringComparison.Ordinal), "nothing fills the shelf " + kind);
        Check(!File.Exists(Path.Combine(Root, "tools/looklab/app/Chrome/Ui/SolveMacrosPanel.cs")), "the old panel stands beside the shelf");
    }

    private static void P6WinAPlaceIsReadAsItIsWritten()
    {
        Equal((PlaceNames.Position("1005"), PlaceNames.Position(" @1005 "), PlaceNames.Position("99999999999"), PlaceNames.Position(CorePlaces.Pieces.ToString()), PlaceNames.Position("")), ((int?)1005, (int?)1005, null, null, null));
        StripPlaces places = StripPlaces.Load(Path.Combine(Root, "assets")); PlaceNames.Take(places);
        try
        {
            foreach (int orbit in new[] { 0, 6, 12, 33, 34 }) foreach (int at in places.Positions(orbit).Where((_, n) => n % 37 == 0)) Equal(PlaceNames.Position(PlaceNames.Place(at)), at, PlaceNames.Place(at));
            string one = PlaceNames.Place(places.Positions(34).First()); Equal(PlaceNames.Position(one.ToUpperInvariant().Replace("@", "")), PlaceNames.Position(one)); foreach (string none in new[] { "O34", "O34.C1", "@", "C601.a", "C0.a", "x", "O34.C1.zzz" }) Equal(PlaceNames.Position(none), null, none);
        }
        finally { PlaceNames.Take(null); }
    }

    // P6.4. The field looks in names and notes, and at the name of an orbit as far as it is typed.
    private static void P6WinTheFieldFindsNotesAndOrbits()
    {
        var shelf = new Shelf(); shelf.Take("o1", P6Page(P6Of("cycle", 5, 6), P6Of("swap", 5, 33) with { Note = "for the last corner" }, P6Of("spin", 5, 34)));
        string[] Seen(string typed) { shelf.Find(typed); return shelf.Rows.SelectMany(row => row.Tiles).Select(tile => tile.Macro.Name).Distinct().Order(StringComparer.Ordinal).ToArray(); }
        Sequence(Seen("corner"), new[] { "swap" }); Sequence(Seen("O3"), new[] { "spin", "swap" }); Sequence(Seen("o34"), new[] { "spin" }); Sequence(Seen("sp"), new[] { "spin" }); Sequence(Seen("o"), new[] { "swap" }); Sequence(Seen("none of them"), Array.Empty<string>()); Equal(Seen("").Length, 3);
    }

    // P6.7. The note goes out with the tile as it stands, and an empty one takes it away.
    private static void P6WinANoteKeepsTheTile()
    {
        P6DeskHost host = P6DeskOpen(); var sent = new List<(string Row, JsonNode Args)>(); host.Engine.Library["one"] = host.Engine.Library["one"];
        string? why = null; try { why = host.Desk.Note("  first line ", P6Press); } catch (Exception e) when (e.Message.StartsWith("another row", StringComparison.Ordinal)) { }
        foreach ((string row, string args, UserEvent _) in host.Sent) sent.Add((row, JsonNode.Parse(args)!));
        Equal((why, sent.Count, sent[0].Row), (null, 1, MacroTiles.Row)); Equal(((string)sent[0].Args["macro"]!["record"]!, (string)sent[0].Args["metadata"]!["note"]!, sent[0].Args["metadata"]!.AsObject().ContainsKey("tile")), ("macro/one", "first line", true));
        host.Engine.Mode = "jumble_on"; host.Tell(); host.Sent.Clear(); Check(host.Desk.Note("x", P6Press) != null && host.Sent.Count == 0, "a note goes out while Jumble is on");
    }

    // The program never chooses, orders or proposes a macro, and a part of the shelf commits nothing.
    private static void P6WinNothingIsChosenForTheSolver()
    {
        foreach (string file in P6WinFiles)
        {
            string text = Repo(file); Check(!Regex.IsMatch(text, @"OrderBy|\.Sort\(|MaxBy|MinBy|\bRank|Recommend|Suggest|operation\.execute"), file + " puts macros in an order, or commits");
            // No colour and no face of its own.
            Check(!Regex.IsMatch(text, @"new Color\(|Colors\.|AddThemeFontOverride\("), file + " has a look of its own");
        }
        foreach (string file in P6WinFiles.Where(file => file.Contains("/Ui/"))) foreach (Match press in Regex.Matches(Repo(file), @"desk\.(Choose|Lay|Alone|Move)\(")) { string text = Repo(file); int line = text.LastIndexOf('\n', press.Index); Check(Regex.IsMatch(text[line..press.Index], @"=>|case """), $"{file}: {text[line..(press.Index + 20)]} is in no press"); }
    }
}
