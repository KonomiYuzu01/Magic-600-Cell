using System;
using Godot;

namespace Magic600.Chrome;

// The notes of CapNotes, drawn after the end of their lines over the editor's text, which they do not change. It draws when the
// text is drawn, and only for the lines in view.
public static class CapNoteLines
{
    public static void Draw(CodeEdit code, Control over)
    {
        Font font = code.GetThemeFont("font"); int size = Math.Max(8, code.GetThemeFontSize("font_size") - 2);
        for (int line = code.GetFirstVisibleLine(), last = Math.Min(code.GetLastFullVisibleLine() + 1, code.GetLineCount() - 1); line <= last; line++)
        {
            string text = code.GetLine(line);
            if (CapNotes.Of(text) is not { } note) continue;
            Rect2I end = code.GetRectAtLineColumn(line, text.Length);
            if (end.Position.X < 0 || end.Position.Y < 0) continue;
            var at = new Vector2(end.End.X + size, end.End.Y - size * .35f);
            over.DrawString(font, at, NumberKeeper.Words(over, font, size, note, at.X, over.Size.X - at.X), HorizontalAlignment.Left, -1, size, code.GetThemeColor("font_placeholder_color"));
        }
    }
}
