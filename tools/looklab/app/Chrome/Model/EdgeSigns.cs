using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// K2 (the owner, 31 December 2026, Q12.1): a marked piece that a view does not show has a sign at the edge of that view's picture: an
// arrow to its side, its cell's name and how many cells away that is. Signs that would touch are one, with their count. The marks are
// those that the window has already, in the window's order: it is no ranking and no advice.

// Something that is marked: a name for it that stays, its words, and the stickers of its piece or place, the lowest first.
public sealed record SignMark(string Id, string Name, IReadOnlyList<int> Slots);

// A mark that a view does not show. Mark: its number in the window's order. Cell: the one that names the piece. Steps: how many cells
// that is from the one in the middle of the view, from face to face. Side: where it lies, or null where the view has no side for it.
public sealed record UnseenMark(int Mark, string Id, string Name, int Slot, int Cell, int Steps, (double X, double Y)? Side);

public sealed record EdgeSign(IReadOnlyList<UnseenMark> Of, PieceBox Box)
{
    public string Text => EdgeSigns.Words(Of);
    public string Tip(string key) => string.Join("\n", Of.Select(one => $"{one.Name}: {CapNaming.Cell(one.Cell)}, {(one.Steps == 0 ? "the cell in the middle" : EdgeSigns.Away(one.Steps) + " away")}"))
        + (Of.Count == 1 ? "\nClick to go there" : "\nClick to go to the next of them") + (key.Length > 0 ? $"; {key} goes to the next mark" : "");
    // Where the arrow points: to the first of its marks. Null: no arrow.
    public (double X, double Y)? Side => Of[0].Side;
}

public static class EdgeSigns
{
    public const string Row = "view.mark.next", Setting = "Signs at a view's edge", NoMark = "no piece is marked";
    public static string AllSeen(string view) => view + " shows every marked piece that stands in a cell";
    public static string Away(int steps) => steps switch { 0 => "this cell", 1 => "1 cell", _ => steps + " cells" };
    public static string Words(IReadOnlyList<UnseenMark> of) => of.Count == 1 ? $"{CapNaming.Cell(of[0].Cell)} · {Away(of[0].Steps)}" : of.Count + " marks";

    // The marks of which the view draws no sticker. Two marks of one piece are one, with both names.
    public static IReadOnlyList<UnseenMark> Of(CorePlaces core, CoreView view, IReadOnlyList<SignMark> marks)
    {
        var away = marks.Select((mark, at) => (Mark: mark, At: at)).Where(one => one.Mark.Slots.Count > 0 && one.Mark.Slots.All(slot => core.Place(slot, view) == null)).GroupBy(one => one.Mark.Slots[0]).ToArray();
        if (away.Length == 0) return [];
        int[] steps = core.Apart(core.Front(view));
        return away.Select(one => new UnseenMark(one.First().At, one.First().Mark.Id, string.Join(", ", one.Select(mark => mark.Mark.Name)), one.Key, PiecePlace.CellOf(one.Key), steps[PiecePlace.CellOf(one.Key)], core.Side(one.Key, view))).ToArray();
    }

    // The mark to go to: the next one out of sight after the one that was gone to last, and after the last one the first again.
    public static UnseenMark? Next(IReadOnlyList<UnseenMark> unseen, IReadOnlyList<SignMark> marks, string? last)
    {
        int at = Enumerable.Range(0, marks.Count).Where(i => marks[i].Id == last).DefaultIfEmpty(-1).First();
        return unseen.FirstOrDefault(one => one.Mark > at) ?? unseen.FirstOrDefault();
    }

    // The signs of a view whose picture is `pane`. room: the size of a sign with these words. taken: what else stands in the picture.
    public static IReadOnlyList<EdgeSign> Put(IReadOnlyList<UnseenMark> unseen, PieceBox pane, double gap, Func<string, (double Width, double Height)> room, IReadOnlyList<PieceBox> taken)
    {
        var groups = unseen.Select(one => new[] { one }).ToList(); var boxes = groups.Select(of => At(of[0].Side, pane, gap, room(Words(of)), taken)).ToList();
        for (int a = 0; a < groups.Count; a++)
            for (int b = a + 1; b < groups.Count; b++)
            {
                if (boxes[a] is not { } one || boxes[b] is not { } two || !new PieceBox(one.X - gap / 2, one.Y - gap / 2, one.Width + gap, one.Height + gap).Meets(two)) continue;
                groups[a] = [.. groups[a].Concat(groups[b]).OrderBy(mark => mark.Mark)]; groups.RemoveAt(b); boxes.RemoveAt(b);
                boxes[a] = At(groups[a][0].Side, pane, gap, room(Words(groups[a])), taken);
                a = -1; break;
            }
        return groups.Zip(boxes).Where(sign => sign.Second != null).Select(sign => new EdgeSign(sign.First, sign.Second!.Value)).ToArray();
    }

    // On the pane's edge, where the line from its middle to that side meets it; one without a side stands below. What is there already
    // is gone round. Null where the pane has no room.
    private static PieceBox? At((double X, double Y)? side, PieceBox pane, double gap, (double Width, double Height) room, IReadOnlyList<PieceBox> taken)
    {
        double x = pane.Width / 2 - gap - room.Width / 2, y = pane.Height / 2 - gap - room.Height / 2;
        if (x < 0 || y < 0) return null;
        (double X, double Y) to = side ?? (0, 1);
        double far = Math.Min(x / Math.Max(Math.Abs(to.X), 1e-9), y / Math.Max(Math.Abs(to.Y), 1e-9));
        var box = new PieceBox(pane.X + pane.Width / 2 + to.X * far - room.Width / 2, pane.Y + pane.Height / 2 + to.Y * far - room.Height / 2, room.Width, room.Height);
        if (!taken.Any(box.Meets)) return box;
        const double hair = 1e-6;
        var inside = new PieceBox(pane.X + gap - hair, pane.Y + gap - hair, pane.Width - 2 * (gap - hair), pane.Height - 2 * (gap - hair));
        return taken.SelectMany(other => new[] { box with { X = other.X - gap - box.Width }, box with { X = other.Right + gap }, box with { Y = other.Y - gap - box.Height }, box with { Y = other.Bottom + gap } })
            .Where(one => inside.Holds(one) && !taken.Any(one.Meets)).OrderBy(one => Math.Abs(one.X - box.X) + Math.Abs(one.Y - box.Y)).Select(one => (PieceBox?)one).FirstOrDefault();
    }
}
