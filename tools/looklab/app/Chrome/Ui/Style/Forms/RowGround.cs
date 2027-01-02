using System;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// The ground, the states and the height of a row that a part draws itself: a row of PartLines, a role of the strip. They are those of the style's own `el.row`, and
// of its `el.list` and `el.line` for what stands between the groups. In `plain`, and in a style without that form, there is none, and the part draws its own lines.
internal static class RowGround
{
    private static IControlForm? Own(string element) => PartStyles.Stands && !PartStyles.IsPlain(PartStyles.Now) ? PartStyles.Now.Form(element) as IControlForm : null;
    public static IControlForm? Form => Own("el.row");
    public static IControlForm? Sheet => Own("el.sheet");
    // A part's own form, where the style has one that this row can take (steps.target).
    public static IControlForm? Of(string element) => Own(element) is { Beside: not null } form ? form : null;
    // How large the name at the top of a page is, where the style says it of that part.
    public static int? Name(string part) => Own(part)?.Letters;
    // A row is never lower than this, in pixels as they are on screen.
    public static int Least => Form != null && PartStyles.Now is StyleLook look ? (int)Math.Round(look.Size("row.height")) : 0;
    // The size of the words over a group, where the style gives them another one than a heading has.
    public static int? Head => Own("el.list")?.Letters;

    public static void Draw(CanvasItem on, Rect2 at, PartStates states)
    {
        if (Form is not { } form) return;
        PartStates body = states & ~PartStates.Focus; if (body != PartStates.Rest) form.Draw(on.GetCanvasItem(), at, ControlPiece.Body, body, on);
        if ((states & PartStates.Focus) != 0) form.Draw(on.GetCanvasItem(), at, ControlPiece.Ring, PartStates.Focus, on);
    }

    // The letters of a row that were searched for, in the colour of the hand, over the words of its label.
    public static void Found(Label label, string typed)
    {
        typed = typed.Trim(); if (Form == null || typed.Length == 0) return;
        label.Draw += () =>
        {
            int from = label.Text.IndexOf(typed, StringComparison.OrdinalIgnoreCase); if (from < 0 || Form == null) return;
            Font font = label.GetThemeFont("font"); int size = label.GetThemeFontSize("font_size"); Color ink = ChromeBody.Engine(PartStyles.Now.Ink(Parts.Bar, "accent.line"));
            Rect2 first = label.GetCharacterBounds(from), last = label.GetCharacterBounds(from + typed.Length - 1); if (first.Size.X <= 0 || last.End.X > label.Size.X) return;
            label.DrawString(font, new Vector2(first.Position.X, first.Position.Y + font.GetAscent(size)), NumberKeeper.Words(label, font, size, label.Text.Substring(from, typed.Length), first.Position.X, label.Size.X - first.Position.X + 1), HorizontalAlignment.Left, -1, size, ink);
        };
    }

    // A line of the record in such a style: its sign stands at its end, and its keys are as high as keys are, however many lines its words take.
    // Where the place is so narrow that a word would be broken, the time stands over the words.
    public static void Tells(HBoxContainer line, Label sign, Label when, Label words)
    {
        if (Own("console.line") == null) return;
        var both = new BoxContainer { ThemeTypeVariation = "HBoxContainer", SizeFlagsHorizontal = Control.SizeFlags.ExpandFill }; line.AddChild(both); line.MoveChild(both, when.GetIndex()); when.Reparent(both, false); words.Reparent(both, false);
        // A line whose words or letters change is made anew, so its longest word is measured once.
        double word = -1;
        void part()
        {
            if (word < 0) { Font font = words.GetThemeFont("font"); int size = words.GetThemeFontSize("font_size"); word = words.Text.Split(' ').Max(one => font.GetStringSize(one, HorizontalAlignment.Left, -1, size).X); }
            bool over = both.Size.X < when.GetCombinedMinimumSize().X + line.GetThemeConstant("separation") + word; if (both.Vertical == over) return;
            both.Vertical = over; if (over) both.AddThemeConstantOverride("separation", 0); else both.RemoveThemeConstantOverride("separation");
        }
        both.Resized += part;
        line.MoveChild(sign, -1); when.VerticalAlignment = sign.VerticalAlignment = VerticalAlignment.Center;
        // One line of words stands in the middle of its row with all the rest; of several, the rest goes with the first.
        void level()
        {
            Control.SizeFlags flag = words.GetLineCount() > 1 ? Control.SizeFlags.ShrinkBegin : Control.SizeFlags.ShrinkCenter; if (!both.Vertical) when.CustomMinimumSize = new Vector2(0, words.GetLineHeight()); else when.CustomMinimumSize = Vector2.Zero;
            sign.CustomMinimumSize = new Vector2(0, words.GetLineHeight()); foreach (Control one in line.GetChildren().OfType<Control>().Where(one => one != both).Append(when)) one.SizeFlagsVertical = flag;
        }
        words.Resized += level;
    }

    // A line of the console in a style with that form: what was asked has its sign before it, an answer stands under it with nothing before it, and a tick or an octagon at its end.
    public static void Says(HBoxContainer line, Label sign, ConsoleKind kind)
    {
        if (Own("console.line") == null || kind == ConsoleKind.Echo) return;
        if (kind == ConsoleKind.Typed) { sign.AddThemeColorOverride("font_color", ChromeBody.Engine(PartStyles.Now.Ink(Parts.Bar, "accent.line"))); return; }
        int at = sign.GetIndex(); var blank = new Control { CustomMinimumSize = sign.GetCombinedMinimumSize(), MouseFilter = Control.MouseFilterEnum.Ignore }; line.AddChild(blank); line.MoveChild(blank, at);
        if (kind == ConsoleKind.Result) sign.Visible = false; else line.MoveChild(sign, -1);
    }

    // The cut between two groups, in the middle of this height.
    public static void Cut(CanvasItem on, float left, float right, float y)
    {
        if (Own("el.line") is not { } form) return; int thick = form.SizeOf(ControlPiece.Body).Height;
        form.Draw(on.GetCanvasItem(), new Rect2(left, MathF.Round(y - thick / 2f), Math.Max(0, right - left), thick), ControlPiece.Body, PartStates.Rest, on);
    }
}
