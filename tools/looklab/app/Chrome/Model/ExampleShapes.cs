using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

/// <summary>A mark of a picture as it is drawn: which one it is, and its box in the picture's own pixels.</summary>
public readonly record struct ExampleShape(int Mark, float X, float Y, float Width, float Height)
{
    public bool Has(float x, float y) => x >= X && x < X + Width && y >= Y && y < Y + Height;
}

// The round of the ADR changes, P9: where the marks of an example stand, and where the six tiles do (Ui/ExamplesView.cs draws them).
public static class ExampleShapes
{
    private const int TurnColumns = 10;

    /// <summary>The boxes of a picture's marks. A cap stands where the ring sheet has it, in every picture of caps, so that one picture
    /// can be read beside another.</summary>
    public static IReadOnlyList<ExampleShape> Of(ExamplePicture picture, CapLayout layout, float width, float height)
    {
        int count = picture.Marks.Count;
        if (count == 0 || width <= 0 || height <= 0) return [];
        switch (picture.Form)
        {
            case ExampleForm.Bars:
            {
                float wide = width / count, most = Math.Max(1, picture.Marks.Max(mark => mark.Value ?? 0));
                // A bar of a number that is not 0 is seen, however small it is beside the others.
                float High(long value) => value <= 0 ? 0 : Math.Max(1, height * value / most);
                return picture.Marks.Select((mark, i) => new ExampleShape(i, i * wide, height - High(mark.Value ?? 0), wide, High(mark.Value ?? 0))).ToArray();
            }
            case ExampleForm.Line:
            {
                long from = picture.Marks[0].Of, to = Math.Max(from + 1, picture.Marks[count - 1].Of); float most = Math.Max(1, picture.Marks.Max(mark => mark.Value ?? 0));
                return picture.Marks.Select((mark, i) => (mark, i)).Where(one => one.mark.Value != null)
                    .Select(one => new ExampleShape(one.i, width * (one.mark.Of - from) / (to - from), height - height * one.mark.Value!.Value / most, 0, 0)).ToArray();
            }
            case ExampleForm.Table:
            {
                int rows = (count + TurnColumns - 1) / TurnColumns;
                return picture.Marks.Select((_, i) => new ExampleShape(i, i % TurnColumns * width / TurnColumns, i / TurnColumns * height / rows, width / TurnColumns, height / rows)).ToArray();
            }
            default:
                return picture.Marks.Select((mark, i) => layout.Of((int)mark.Of) is var (row, column) ? new ExampleShape(i, column * width / CapLayout.Columns, row * height / CapLayout.Rows, width / CapLayout.Columns, height / CapLayout.Rows) : default).ToArray();
        }
    }

    /// <summary>The mark at a place of the picture, or null. A bar is found over its whole height, and of a line the mark whose step is
    /// nearest.</summary>
    public static int? At(ExamplePicture picture, IReadOnlyList<ExampleShape> shapes, float x, float y) => picture.Form switch
    {
        _ when shapes.Count == 0 => null,
        ExampleForm.Bars => shapes.Where(shape => x >= shape.X && x < shape.X + shape.Width).Select(shape => (int?)shape.Mark).FirstOrDefault(),
        ExampleForm.Line => shapes.MinBy(shape => Math.Abs(shape.X - x)).Mark,
        _ => shapes.Where(shape => shape.Has(x, y)).Select(shape => (int?)shape.Mark).FirstOrDefault(),
    };

    /// <summary>What a press on a mark makes of the first number of its example, or null where the mark is no value of it.</summary>
    public static int? Number(string id, ExamplePicture picture, CapLayout layout, int mark) => id switch
    {
        Examples.Trend => mark, Examples.Ring => layout.Of((int)picture.Marks[mark].Of).Row, _ => (int)picture.Marks[mark].Of,
    };

    /// <summary>What kind of drawing it is, as its tooltip says: none of them is the puzzle as it stands.</summary>
    public static string Kind(ExampleForm form) => form == ExampleForm.Caps ? "schematic: the 600 cells by ring and place" : form == ExampleForm.Table ? "table" : "chart";

    // --- the six tiles -------------------------------------------------------------------------------------------------

    /// <summary>The boxes of the tiles in a place of this size, and how high they are together. The form's own points hold where it has one
    /// for each tile, as a round seat does; else they stand in rows, each at least of this size, and the place scrolls.</summary>
    public static (IReadOnlyList<PaneRect> Tiles, int Height) Tiles(PartSize size, PartSize least, int gap, IReadOnlyList<PartPoint> points)
    {
        int count = points.Count;
        // As large as the two that are nearest to each other leave them, and inside the place. Points that lie on each other leave none.
        float near = points.SelectMany((a, i) => points.Skip(i + 1).Select(b => Math.Max(Math.Abs(a.X - b.X), Math.Abs(a.Y - b.Y)))).Min();
        int side = (int)Math.Min(near - gap, Math.Min(size.Width, size.Height));
        if (side >= Math.Min(least.Width, least.Height))
            return (points.Select(at => new PaneRect((int)Math.Clamp(at.X - side / 2f, 0, size.Width - side), (int)Math.Clamp(at.Y - side / 2f, 0, size.Height - side), side, side)).ToArray(), size.Height);
        int columns = Math.Clamp((size.Width + gap) / (least.Width + gap), 1, count), rows = (count + columns - 1) / columns, wide = (size.Width - (columns - 1) * gap) / columns,
            high = Math.Max(least.Height, (size.Height - (rows - 1) * gap) / rows);
        return (Enumerable.Range(0, count).Select(i => new PaneRect(i % columns * (wide + gap), i / columns * (high + gap), wide, high)).ToArray(), rows * high + (rows - 1) * gap);
    }
}
