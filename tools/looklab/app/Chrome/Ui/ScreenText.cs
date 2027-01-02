using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The visible text of a frame, pane by pane (ADR-D02 build step B4): each visible label, button, text field and rich
// text in tree order, under the group of its nearest view, dock panel or overlay. A scripted run dumps it after every
// step, so a check reads the screen as the owner sees it, in words. ADR-D03 D1 (D03-T-08) adds the item lists' and
// trees' rows in view, the code editor's lines in view and a button's tooltip, in the same groups. Only what is on
// screen: rows and lines scrolled out of view are not read (ScreenWords holds the rules).
public static class ScreenText
{
    public static IReadOnlyList<(string Group, string Text)> Of(Control root)
    {
        var lines = new List<(string, string)>();
        Walk(root, "frame", lines);
        return lines;
    }

    private static void Walk(Node node, string group, List<(string, string)> lines)
    {
        if (node is CanvasItem { Visible: false }) return;
        // D1: a popup is a Window, not a CanvasItem; a closed one is not on screen.
        if (node is Window { Visible: false }) return;
        if (node is Control control) group = Group(control) ?? group;
        string? text = node switch
        {
            Label label => label.Text,
            Button button => button.Text,
            // D-F3: an empty field shows its placeholder, so the screen reads it.
            LineEdit field => string.IsNullOrEmpty(field.Text) ? field.PlaceholderText : field.Text,
            RichTextLabel rich => rich.GetParsedText(),
            // ADR-D01.70: an effect signature is drawn, not spelled; its words are its tooltip, as a view mark's are.
            SignatureMarks marks => marks.TooltipText,
            // ADR-D01.65: the rail's locks are drawn; their words are the cells' lock lines.
            RailCells cells => cells.LockWords,
            // The acceptance run of 8 December 2026 (A12): each cell's state, in the rail's own group, not the locks'.
            OrbitRail rail => rail.StateWords,
            // ADR-D03 D15: an instrument's glyph is drawn; its words are the value's word and its letter, or that it is a sign.
            InstrumentMark mark => mark.Said,
            // The acceptance run of 8 December 2026 (A10): a readout row's values each with its name, before its labels.
            ReadoutRow readout => readout.Words,
            _ => null,
        };
        if (!string.IsNullOrWhiteSpace(text)) lines.Add((group, text.Trim()));
        // D1: a button's tooltip after its text: a glyph button's words, or why it is off.
        if (node is BaseButton tipped && ScreenWords.Tip(text, tipped.TooltipText) is { } tip) lines.Add((group, tip));
        switch (node)
        {
            case ItemList list: Rows(list, group, lines); break;
            case Tree tree: Rows(tree, group, lines); break;
            case TextEdit edit when Shown(edit) is { Length: > 0 } shown: lines.Add((group, shown)); break;
        }
        foreach (Node child in node.GetChildren()) Walk(child, group, lines);
    }

    // D1: an item list's rows in view, one line each.
    private static void Rows(ItemList list, string group, List<(string, string)> lines)
    {
        if (list.ItemCount == 0) return;
        int first = list.GetItemAtPosition(new Vector2(1, 1), false), last = list.GetItemAtPosition(new Vector2(1, list.Size.Y - 1), false);
        // A grid of several columns: the last row in view ends at its last item.
        if (list.MaxColumns != 1) last = list.GetItemAtPosition(new Vector2(list.Size.X - 1, list.Size.Y - 1), false);
        var (from, to) = ScreenWords.Range(first, last, list.ItemCount);
        for (int i = from; i <= to; i++)
        {
            string row = list.GetItemText(i);
            if (!string.IsNullOrWhiteSpace(row)) lines.Add((group, row.Trim()));
        }
    }

    // D1: a tree's rows in view (collapsed branches are not shown), one line each, its columns' words in order.
    private static void Rows(Tree tree, string group, List<(string, string)> lines)
    {
        if (tree.ColumnTitlesVisible)
        {
            string titles = ScreenWords.Join(Enumerable.Range(0, tree.Columns).Select(tree.GetColumnTitle));
            if (titles.Length > 0) lines.Add((group, titles));
        }
        TreeItem? item = tree.GetRoot();
        if (item == null) return;
        if (tree.HideRoot) item = item.GetNextVisible();
        float top = tree.GetScroll().Y;
        for (; item != null; item = item.GetNextVisible())
        {
            Rect2 at = tree.GetItemAreaRect(item);
            if (!ScreenWords.InView(at.Position.Y - top, at.Size.Y, tree.Size.Y)) continue;
            TreeItem row = item;
            string words = ScreenWords.Join(Enumerable.Range(0, tree.Columns).Select(row.GetText));
            if (words.Length > 0) lines.Add((group, words));
        }
    }

    // D1: the editor's lines in view, folded lines left out, as one text with its line breaks.
    private static string Shown(TextEdit edit)
    {
        // D-F3: an empty editor shows its placeholder.
        if (edit.Text.Length == 0) return edit.PlaceholderText ?? "";
        int count = edit.GetLineCount();
        if (count == 0) return "";
        var (from, to) = ScreenWords.Range(edit.GetFirstVisibleLine(), edit.GetLastFullVisibleLine(), count);
        var shown = new List<string>();
        for (int line = from; line <= to; line += ScreenWords.Step(line, count, edit.GetNextVisibleLineOffsetFrom))
        {
            shown.Add(edit.GetLine(line));
        }
        return ScreenWords.Text(shown);
    }

    private static string? Group(Control control) => control switch
    {
        ViewFrame view => "view:" + view.ViewName,
        PanelStateBox panel => "panel:" + panel.Id,
        ChromeOverlay overlay => "overlay:" + overlay.Name,
        // ADR-D01.74: the key map is no overlay (it takes no key), but its words are its own.
        KeyMapPanel => "keymap",
        RailCells => "rail",
        // ADR-D01.42: a free view's binding chip, apart from the pane's own words.
        BindingChip chip => "binding:" + chip.PaneId,
        _ => null,
    };
}
