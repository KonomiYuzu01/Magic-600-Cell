using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// The window test of 31 December 2026: what stands in a bar at 960x600, whose keys an orbit's page has, and what a refusal leaves in the
// finder. The controls themselves are measured in the Look Lab (app/Live/K2SightUi.cs, K2SmallUi.cs and D03UiA.cs).
internal static partial class Program
{
    private static IEnumerable<(string, Action)> Window3Tests()
    {
        foreach (Action test in new Action[] { Window3TheClockGivesItsWords, Window3TheBarsBreakTheirLine, Window3TheStripStaysBetweenTheViews, Window3AQuestionHasItsWidth, Window3EscapeClosesThePage, Window3TheShellWiresThePage, Window3ARefusalMarksTheText })
            yield return (test.Method.Name, test);
    }

    // The clock's words go only where that saves the one line, or where the second line has no room for them either.
    private static void Window3TheClockGivesItsWords()
    {
        foreach (var (room, left, words, saved, brief) in new (float, float, float, float, bool)[]
        {
            (900, 400, 400, 120, false), (900, 500, 400, 0, false), (900, 400, 500, 120, false), (900, 450, 500, 120, true),
            (900, 780, 500, 120, false), (900, 781, 500, 120, false), (900, 800, 950, 120, true), (900, 800, 950, 0, false),
        })
            Equal(FrameFit.Brief(room, left, words, saved), brief, $"room {room}, layouts {left}, readouts {words}, short by {saved}");
        string cells = WindowUi("SessionCells");
        Check(Regex.IsMatch(cells, @"class TimerCell : PanelContainer, IShortForm\b"), "the clock has no short form");
        K2P4InOrder(WindowUi("ChromeFrame"), "the top bar", "void FitTools() => BarFit.Fit(this, bar, tracks, (clip, row), (right, tools));", "tracks.Resized += FitTools;", "tools.MinimumSizeChanged += FitTools;", "row.MinimumSizeChanged += FitTools;");
    }

    // The editor's bars stand in the narrowest pane of the frame, so each of them breaks its line (BarRow).
    private static void Window3TheBarsBreakTheirLine()
    {
        string find = WindowShell("Editor/EditorLookup"); find = find[find.IndexOf("class EditorFindBar", StringComparison.Ordinal)..];
        K2P4InOrder(find, "the find bar", "var top = new BarRow();", "top.Grows(field);");
        Check(!Regex.IsMatch(find, @"top = new HBoxContainer|HBoxContainer _replaceRow"), "a bar of the find bar is one line again");
        string panel = WindowShell("Editor/EditorPanel");
        foreach (string bar in new[] { "BarRow _line = new();", "var own = _own = new BarRow();", "own.Grows(_keep = ", "_line.Grows(_status);" })
            Check(panel.Contains(bar, StringComparison.Ordinal), "the editor's bar does not break its line: " + bar);
    }

    // The strip between the two views scrolls in its place, side by side as well as stacked: its cells widened the frame past the window.
    private static void Window3TheStripStaysBetweenTheViews()
    {
        string pair = K2P4Body(WindowUi("ChromeFrame"), "private Control PairControl()");
        Equal(Regex.Matches(pair, @"new (ScrollContainer \{ Name = |FitScroll\(seam, )""SeamScroll""").Count, 2, "the strip stands in a scroll in both arrangements");
        Check(!pair.Contains("edge.AddChild(seam)", StringComparison.Ordinal), "the strip gives the frame its own width");
    }

    // Every question that stands in a pane gives its sentence the room first (BarRow.Says); the other ones are sheets or columns.
    private static void Window3AQuestionHasItsWidth()
    {
        Check(Regex.IsMatch(WindowUi("ImportGateBar"), @"class ImportGateBar : BarRow\b[\s\S]*\bSays\(ask\);"), "the question before an import is squeezed beside its answers");
        K2P4InOrder(WindowUi("OrbitRail"), "the rail's question", "question = new BarRow {", "question.Says(words);");
        Check(Regex.IsMatch(WindowUi("DiskChoiceBar"), @"class DiskChoiceBar : VBoxContainer\b"), "the question about a file that changed");
    }

    private static void Window3EscapeClosesThePage()
    {
        EscAct Next(bool popUp = false, bool keyMap = false, bool drawer = false, bool tuning = false, bool preview = false, bool job = false, bool readied = false, bool frame = false, bool page = true) =>
            EscOrder.Next(popUp, keyMap, drawer, tuning, preview, job, readied, frame, page: page);
        Equal(Next(), EscAct.Page, "a page alone"); Equal(Next(page: false), EscAct.Nothing, "no page");
        Equal(Next(job: true), EscAct.Page, "a job behind the page"); Equal(Next(job: true, readied: true), EscAct.Page, "a stop that is ready behind the page");
        Equal(Next(frame: true), EscAct.Page, "focus mode behind the page");
        Equal(Next(preview: true), EscAct.Preview, "a preview goes first"); Equal(Next(tuning: true), EscAct.Tuning, "a change goes first");
        Equal(Next(drawer: true), EscAct.Drawer, "a drawer goes first"); Equal(Next(keyMap: true), EscAct.KeyMap, "the key map goes first"); Equal(Next(popUp: true), EscAct.PopUp, "an overlay goes first");
    }

    private static void Window3TheShellWiresThePage()
    {
        string chrome = WindowShell("ShellChrome");
        K2P4InOrder(chrome[chrome.IndexOf("case \"transient.close\":", StringComparison.Ordinal)..], "one Escape", "open.Close();", "frame.CloseDrawer()", "ShellPreview.CancelRow", "ShellAdapters.Rail.Escape()", "ArmsFirst", "SetFocusMode(false)");
        string rail = WindowShell("ShellAdapters.Rail");
        Check(Regex.IsMatch(rail, @"if \(Shows\(view\)\) view\.TakeKeyboard\(frame\);"), "an opened page leaves the keyboard with nobody");
        K2P4InOrder(K2P4Body(rail, "public bool Escape()"), "the page's Escape", "HasEscape(seat.Frame)", "return false;", "rail.Expand(null);", "return true;");
    }

    // Every refusal of the finder goes one way: it is told, and the text that was refused is marked as a whole.
    private static void Window3ARefusalMarksTheText()
    {
        string palette = WindowUi("CommandPalette");
        K2P4InOrder(palette[palette.IndexOf("private bool Refuse(", StringComparison.Ordinal)..], "a refusal", "Tell(why);", "Query.GrabFocus();", "Query.SelectAll();", "return false;");
        Equal(Regex.Matches(palette, @"Query\.SelectAll\(\)").Count(), 1, "the finder's text is marked in one place");
        // A message that says why, and then no: it goes through Refuse. The row that needs another first has the keys on that row's button.
        string[] own = Regex.Matches(palette, @"(?<!void )\bTell\((?!null\))[^;]*;[^\n]*(?:\n[^\n]*)?\breturn false;").Select(found => found.Value).Where(found => !found.StartsWith("Tell(why)", StringComparison.Ordinal)).ToArray();
        Equal(own.Length, 0, "a refusal leaves the text unmarked: " + string.Join(" / ", own));
    }
}
