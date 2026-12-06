using System;
using System.Collections.Generic;
using System.Linq;
using Magic600.Chrome;

// ADR-D03, track D (dumps, documents and editor inputs): its console tests. Program.cs registers this list once (build step A0); the track
// adds its tests here and never to Program.cs.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> D03DTests() => new (string, Action)[]
    {
        (nameof(D03DScreenWordsReadOnlyWhatIsShown), D03DScreenWordsReadOnlyWhatIsShown),
    };

    // D1 (D03-T-08): the rules by which the screen's text reads tooltips, rows in view and the editor's lines.
    private static void D03DScreenWordsReadOnlyWhatIsShown()
    {
        Equal(ScreenWords.Tip("", " Commit is off: no preview "), "Commit is off: no preview", "a glyph button's tooltip");
        Equal(ScreenWords.Tip("List", "List"), null, "a tooltip that repeats the text");
        Equal(ScreenWords.Tip("List", "  "), null, "a blank tooltip");
        Equal(ScreenWords.Range(3, 9, 200), (3, 9), "rows in view");
        Equal(ScreenWords.Range(-1, -1, 5), (0, 0), "a list whose first row is not found");
        Equal(ScreenWords.Range(4, 2, 5), (4, 4), "a last row above the first");
        Equal(ScreenWords.Range(0, 9, 3), (0, 2), "a view taller than its rows");
        Check(ScreenWords.Range(0, 0, 0).To < ScreenWords.Range(0, 0, 0).From, "an empty list reads no row");
        Check(ScreenWords.InView(-5, 20, 100) && ScreenWords.InView(90, 20, 100), "a row cut by an edge is in view");
        Check(!ScreenWords.InView(-20, 20, 100) && !ScreenWords.InView(100, 20, 100), "a row past an edge is not in view");
        Equal(ScreenWords.Join(new[] { " cap 17 ", "", null, "kept" }), "cap 17  kept", "a row's cells");
        // GetNextVisibleLineOffsetFrom counts from its first line, itself included, to the first line not hidden.
        var hidden = new HashSet<int> { 2, 3 };
        int Offset(int from, int amount) { int n = 0; for (int i = from; i < 10; i++) { n++; if (!hidden.Contains(i)) break; } return n; }
        var shown = new List<int>();
        for (int line = 0; line <= 6; line += ScreenWords.Step(line, 10, Offset)) shown.Add(line);
        Sequence(shown, new[] { 0, 1, 4, 5, 6 }, "folded lines are left out");
        Equal(ScreenWords.Step(9, 10, (_, _) => throw new Exception("not asked past the end")), 1, "the last line");
        Equal(ScreenWords.Text(new[] { "", "  let a = 1;  ", "", "show(a);", " " }), "  let a = 1;\n\nshow(a);", "the editor's lines");
        Equal(ScreenWords.Text(new[] { " ", "" }), "", "an empty editor");
    }
}
