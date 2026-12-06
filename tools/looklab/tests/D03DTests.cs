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
        (nameof(D03DBackslashInputExpandsOneName), D03DBackslashInputExpandsOneName),
        (nameof(D03DStatusPatternsOnScreen), D03DStatusPatternsOnScreen),
    };

    // D2 (D03-E-04): the one expansion the editor, the command bar, the = fields and the palette's typed line share.
    private static void D03DBackslashInputExpandsOneName()
    {
        SymbolEdit? edit = SymbolInput.Expand("x \\alp", 6);
        Check(edit != null, "a name before the caret expands");
        Equal(edit!.Start, 2, "the edit starts at the backslash"); Equal(edit.End, 6, "the edit ends at the caret");
        Equal(edit.Apply("x \\alp"), "x α", "the backslash and the name become the symbol"); Equal(edit.Caret, 3, "the caret after the symbol");
        // The candidates in SixCsService's order: \in offers ∈ first and ⁻¹ (\inv) second.
        Equal(SymbolInput.Expand("\\in", 3)!.Symbol, "∈", "the first candidate");
        Equal(SymbolInput.Expand("\\in", 3, 1)!.Symbol, "⁻¹", "the second candidate");
        Equal(SymbolInput.Expand("\\in", 3, 2), null, "no third candidate");
        Equal(SymbolInput.Expand("\\in", 3, -1), null, "no candidate before the first");
        // Only the name just before the caret: text after it stays, and a caret past the end is clamped.
        Equal(SymbolInput.Expand("a \\to b", 5)!.Apply("a \\to b"), "a → b", "the text after the caret stays");
        Equal(SymbolInput.Expand("\\pi", 99)!.Apply("\\pi"), "π", "a caret past the end");
        Equal(SymbolInput.Expand("\\pi x", 5), null, "a name not before the caret");
        Equal(SymbolInput.Expand("\\zz", 3), null, "a name with no symbol");
        Equal(SymbolInput.Expand("alpha", 5), null, "no backslash");
        Equal(SymbolInput.Expand("", 0), null, "an empty field");
        Equal(SymbolInput.Expand(null!, 0), null, "no text");
        // The editor's candidates are the same list, so its Tab and a field's Tab take the same symbol.
        foreach (string name in SixCsService.Symbols.Keys)
            Equal(SymbolInput.Expand("\\" + name, name.Length + 1)!.Symbol, SixCsService.SymbolCandidates(name)[0].Symbol, "the editor's first candidate for " + name);
    }

    // CS M6 (section 0.3): the status patterns on screen, each with its role, its shape word and its views, read from
    // a dump line's status_patterns object; a pattern fed but not drawn, or nothing sent, lists nothing.
    private static void D03DStatusPatternsOnScreen()
    {
        var line = System.Text.Json.Nodes.JsonNode.Parse("""
            {"sent": true, "statuses": {
              "protected": {"global": 0, "local": 0, "pattern": {"shape": "hatch"}},
              "conflict": {"global": 3, "local": 1, "pattern": {"shape": "cross_hatch"}},
              "preview": {"global": 0, "local": 4, "pattern": {"shape": "dashed_edge"}},
              "stale": {"global": 2, "local": 0}}}
            """);
        var shown = ScreenWords.Statuses(line);
        Sequence(shown.Select(s => s.Role), new[] { "conflict", "preview" }, "the patterns on screen");
        Sequence(shown[0].Views, new[] { "Global", "Local" }, "the conflict pattern's views");
        Sequence(shown[1].Views, new[] { "Local" }, "the preview pattern's views");
        Equal(shown[0].Shape, "cross_hatch", "the shape word");
        line!["sent"] = false;
        Equal(ScreenWords.Statuses(line).Count, 0, "nothing sent");
        Equal(ScreenWords.Statuses(null).Count, 0, "no status object");
        // The roles and shape words are the design file's own.
        var file = System.Text.Json.Nodes.JsonNode.Parse(Read("data/design/status-patterns.json"))!["patterns"]!.AsObject();
        Check(file.All(p => p.Value!["shape"]!.GetValue<string>() is { Length: > 0 }) && file["conflict"]!["shape"]!.GetValue<string>() == "cross_hatch",
            "the status words are not status-patterns.json's");
    }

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
