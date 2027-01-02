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
        (nameof(P6WinADragFillsASocket), P6WinADragFillsASocket),
        (nameof(P6WinTheHandLiesOnTheViews), P6WinTheHandLiesOnTheViews),
    };
    private static readonly string[] P6WinFiles = new[] { "ShelfView", "ShelfTiles", "ShelfPages", "SourceView", "SocketsPage", "StencilLayer", "MakePages", "SayPages", "PageRows", "MacroWindow" }.Select(name => $"tools/looklab/app/Chrome/Ui/{name}.cs").Append("renderer/shell/project/ShellAdapters.Macros.cs").ToArray();

    // P6.1. The line that makes each part, and no second Library beside it.
    private static void P6WinStandsInTheProgram()
    {
        string parts = Repo("renderer/shell/project/ShellParts.cs"), adapter = Repo("renderer/shell/project/ShellAdapters.Macros.cs"), window = Repo("tools/looklab/app/Chrome/Ui/MacroWindow.cs");
        foreach (string part in new[] { "Shelf", "Source" }) Check(Regex.IsMatch(parts, $@"new\(Parts\.{part}, chrome => ShellAdapters\.Macros\.{part}\(chrome\.Frame"), "the program does not make the part " + part);
        Check(adapter.Contains("_window = new MacroWindow(this, desk, () => frame.Tokens);", StringComparison.Ordinal) && window.Contains("new ShelfView(desk, window, tokens)", StringComparison.Ordinal) && window.Contains("new SourceView(desk, window, tokens)", StringComparison.Ordinal), "nothing makes the parts");
        Equal(Regex.Matches(string.Join("\n", Directory.EnumerateFiles(Path.Combine(Root, "renderer/shell/project"), "*.cs", SearchOption.AllDirectories).Select(File.ReadAllText)), @"new MacroDesk\(").Count, 1, "desks of macros in the program");
        // Every kind of further shelf that the adapter can fill is filled, and a press on one opens where it lives.
        foreach (string kind in new[] { "Blocks", "Sets", "States", "Tools", "OwnTools", "LastBuffer" }) Check(adapter.Contains($"desk.Shelf.Put(ShelfKind.{kind},", StringComparison.Ordinal), "nothing fills the shelf " + kind);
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
            // No colour of its own.
            Check(!Regex.IsMatch(text, @"new Color\(|Colors\."), file + " has a look of its own");
        }
        // A press makes each choice, or the solver's own drag of a tile that is over a view.
        foreach (string file in P6WinFiles.Where(file => file.Contains("/Ui/"))) foreach (Match press in Regex.Matches(Repo(file), @"desk\.(Choose|Lay|Alone|Move)\(")) { string text = Repo(file); int line = text.LastIndexOf('\n', press.Index); Check(Regex.IsMatch(text[line..press.Index], @"=>|case ""|tiles\.Lifted is .*GuiIsDragging\(\)"), $"{file}: {text[line..(press.Index + 20)]} is in no press"); }
    }

    // P6.11. What is dragged on a socket: a place by its name or number, or the chosen piece out of a view. A macro is none of them.
    private static void P6WinADragFillsASocket()
    {
        P6DeskHost host = P6DeskOpen(with => with.Sockets["one"] = P6Three); host.Engine.Roles["target"] = 1005; host.Turn(); host.Frames(6); MacroDesk desk = host.Desk; SocketRow Row(string name) => desk.Sockets.Rows.First(row => row.Name == name);
        Equal((desk.Brings("@1010"), desk.Brings("macro:1:two"), desk.Brings("sticker(77)"), desk.Brings("nowhere")), (true, false, false, false)); host.Chosen = 1020; Check(desk.Brings("sticker(77)"), "the chosen piece cannot be dragged there");
        Equal((desk.Drop("target", "@1010"), desk.Sockets.Place(SocketKind.Target)), (null, (int?)1010)); Equal((desk.Drop("buffer_a", "sticker(77)"), desk.Sockets.Place(SocketKind.BufferA)), (null, (int?)1020)); Equal((desk.Drop("buffer_b", "nowhere"), desk.Why, Row("buffer_b").ByRole), (Sockets.NoPlace, Sockets.NoPlace, true)); Equal(desk.Drop("none", "@1010"), Sockets.NotIts);
        Equal((desk.RoleAt("target"), desk.RoleAt("buffer_a"), desk.RoleAt("nobody")), ((int?)1005, null, null), "a role is where the solve has it and not what a socket holds"); Equal(host.Sent.Count, 0, "a drag sends something");
    }

    // P6.14. The layer is mounted over the views as the grips are, takes input only with something in hand, and the places are worked out off the window's thread.
    private static void P6WinTheHandLiesOnTheViews()
    {
        string adapter = Repo("renderer/shell/project/ShellAdapters.Macros.cs"), layer = Repo("tools/looklab/app/Chrome/Ui/StencilLayer.cs"), window = Repo("tools/looklab/app/Chrome/Ui/MacroWindow.cs");
        Check(window.Contains("Hand = new StencilLayer(", StringComparison.Ordinal) && adapter.Contains("seat.Frame.OnViews.AddChild(window.Hand);", StringComparison.Ordinal) && adapter.Contains("window.Hand.QueueFree();", StringComparison.Ordinal), "nothing puts the hand over the views, or nothing takes it away");
        Check(layer.Contains("making = Task.Run(() => Make(of, panes, orbits));", StringComparison.Ordinal) && Regex.Matches(layer, @"\.Places\(").Count == 1, "the places are worked out on the window's thread");
        K2P4InOrder(layer, "input without a hand is the window's", "string? over = InHand || pressed ?", "if (!InHand || over == null) return false;", "if (!hand && desk.Copies.Macro == null ||", "keys is LineEdit or TextEdit) return false;");
        Check(layer.Contains("case MouseButton.Right when button.Pressed && desk.Stencil.Macro != null: desk.Away();", StringComparison.Ordinal) && layer.Contains("if (what == NotificationWMWindowFocusOut)", StringComparison.Ordinal), "the right button or a lost focus leaves the macro in hand");
    }
}
