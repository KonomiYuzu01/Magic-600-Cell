using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// F33 of run 1: a table showed "15" for 1510, for the engine ends a text wherever its room ends. A number is shown whole or not at all.
// What the window's own controls draw is measured in the engine (app/Live/K2NumbersUi.cs, the lab's mode k2-numbers).
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2NumbersTests() => new (string, Action)[]
    {
        (nameof(K2NumbersALineNeverEndsInANumber), K2NumbersALineNeverEndsInANumber), (nameof(K2NumbersATableKeepsItsNumbers), K2NumbersATableKeepsItsNumbers),
        (nameof(K2NumbersNothingIsDrawnPastTheRule), K2NumbersNothingIsDrawnPastTheRule), (nameof(K2NumbersATooltipFollows), K2NumbersATooltipFollows),
    };

    // Ten pixels a sign; "…" and the blanks too.
    private static double K2NumbersWide(string text) => 10 * text.Length;

    private static void K2NumbersALineNeverEndsInANumber()
    {
        Sequence(WholeNumbers.Of("a 172,440 of -3.5, at 10:52; C151.").Select(at => "a 172,440 of -3.5, at 10:52; C151."[at.From..at.To]).ToArray(), new[] { "172,440", "-3.5", "10:52", "151" }, "the numbers of a line");
        Equal(WholeNumbers.Line("1510", K2NumbersWide, 0, 40), null, "a number that fits is changed"); Equal(WholeNumbers.Line("1510", K2NumbersWide, 0, 30), "…"); Equal(WholeNumbers.Line("moves 1510 pieces", K2NumbersWide, 0, 90), "moves…");
        Equal(WholeNumbers.Line("words alone", K2NumbersWide, 0, 60), "words…");
        // Every cut of a line, from both sides: each number that is left is one of the line's own, and stands where it stood.
        const string line = "Left out 172,440 of 259,800: -12 and 3.25"; string[] own = WholeNumbers.Of(line).Select(at => line[at.From..at.To]).ToArray();
        for (int left = 0; left <= 10 * line.Length; left += 5)
            for (int right = left; right <= 10 * line.Length; right += 5)
            {
                if (WholeNumbers.Line(line, K2NumbersWide, left, right, true) is not { } shown) continue;
                Equal(shown.Length, line.Length, $"{left} to {right}: the line has another width");
                foreach ((int from, int to) in WholeNumbers.Of(shown))
                    Check(own.Contains(shown[from..to]) && line[from..to] == shown[from..to] && (10 * to <= right + 5) && (10 * from >= left - 5 || 10 * to <= left), $"{left} to {right}: \"{shown}\" says {shown[from..to]}");
            }
    }

    private static void K2NumbersATableKeepsItsNumbers()
    {
        // Run 1's table, "Pieces that turn … moves": the number has its room first, and the words end with "…".
        var table = new OwnDrawing(1, "moves", "table", 0, 0, 0, 0, 2, Array.Empty<OwnMark>(), Array.Empty<(int, int)>(), Array.Empty<string>()) { Columns = new[] { "Pieces", "moves" }, Cells = new[] { new string?[] { "that turn", "1510" }, new string?[] { "that stay", "259800" } } };
        Sequence(table.Digits().Select(length => length.ToString()).ToArray(), new[] { "0", "6" }, "which columns hold numbers");
        double[] widths = WholeNumbers.Columns(new double[] { 0, 68 }, 100, 18); Check(widths[1] >= 68 && widths[0] >= 18 && widths.Sum() <= 100.01, string.Join(",", widths));
        Sequence(WholeNumbers.Columns(new double[] { 0, 68, 0 }, 300, 18).Select(width => width.ToString()).ToArray(), new[] { "100", "100", "100" }, "a table with room has columns alike");
        // Too narrow for all: a number that has no room is "…", never a part.
        for (int room = 40; room < 400; room += 7)
        {
            double[] row = WholeNumbers.Columns(new double[] { 48, 0, 68, 98 }, room, 18);
            foreach ((double need, double width) in new double[] { 48, 0, 68, 98 }.Zip(row)) if (need > 0 && width < need) Equal(WholeNumbers.Line(new string('7', (int)(need - 8) / 10), K2NumbersWide, 0, width - 8)?.Any(char.IsAsciiDigit), false, $"{room}: {string.Join(",", row)}");
        }
    }

    // Every text that a control draws itself goes by the rule, and every label and button by the keeper. What is named here draws no number.
    private static void K2NumbersNothingIsDrawnPastTheRule()
    {
        var words = new Dictionary<string, string> { ["InstrumentGlyphs.cs"] = "glyph.Letter", ["NuBand.cs"] = "Numeral.Undefined.Word", ["HistoryList.cs"] = "SolveHistoryWords.NoSolve", ["PreviewCompare.cs"] = "\"BEFORE\"", ["SolvingSurface.cs"] = "\"buffer_a\" ? \"A\" : \"B\"", ["NumberKeeper.cs"] = "shown,", ["NotebookView.cs"] = "Ink(PartCell.Press)", ["PartLines.cs"] = "ChromeIcons.Fallback(one.Icon)" };
        int found = 0; string shell = FileAt("../../renderer/shell/project");
        foreach (string file in Directory.GetFiles(FileAt("app/Chrome"), "*.cs", SearchOption.AllDirectories).Concat(Directory.GetFiles(shell, "*.cs", SearchOption.AllDirectories)).Where(file => !Regex.IsMatch(file, @"[\\/](\.godot|obj|bin)[\\/]")))
        {
            string[] lines = File.ReadAllLines(file);
            for (int i = 0; i < lines.Length; i++)
            {
                if (!Regex.IsMatch(lines[i], @"\bDraw(Multiline)?String(Outline)?\(|new TextLine\b|\.DrawChar\(")) continue;
                found++; string near = string.Join("\n", lines[Math.Max(0, i - 2)..Math.Min(lines.Length, i + 2)]);
                Check(near.Contains("NumberKeeper.", StringComparison.Ordinal) || words.TryGetValue(Path.GetFileName(file), out string? said) && near.Contains(said, StringComparison.Ordinal), $"{Path.GetFileName(file)}:{i + 1} draws a text that may end within a number: {lines[i].Trim()}");
            }
        }
        Check(found > 15, $"{found} texts drawn"); string frame = Read("app/Chrome/Ui/ChromeFrame.cs"), keeper = Read("app/Chrome/Ui/NumberKeeper.cs");
        K2P4InOrder(frame, "the frame has no keeper", "AddChild(new NumberKeeper(), false, InternalMode.Back);"); K2P4InOrder(keeper, "a control that comes later is not kept", "tree.NodeAdded += Met;", "if (control is ScrollContainer || control.ClipContents) edges.Add(control);", "control.Draw += () => { if (control is Label label) Stand(label); Look(control, true); };");
    }

    // F2, F27 and F32: what the engine does with them is held in app/Live/K2TipUi.cs.
    private static void K2NumbersATooltipFollows()
    {
        string frame = Read("app/Chrome/Ui/ChromeFrame.cs");
        K2P4InOrder(frame, "an Escape is spent on a tooltip, or a standing one says the old", "public override void _Input(InputEvent input)", "if (key.Keycode == Key.Escape) TipWatch.Clear(this);", "public override void _Process(double delta)", "TipWatch.Follow(GetViewport().GuiGetHoveredControl(), at);");
        K2P4InOrder(Read("app/Chrome/Ui/OrbitPage.cs"), "a row's tooltip stays the old one", "TooltipText = hovered >= 0", "public void Refresh()", "Retip();");
    }
}
