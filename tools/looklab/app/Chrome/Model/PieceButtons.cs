using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;

namespace Magic600.Chrome;

// K2 (the owner's picks on selecting): the buttons beside the selected piece, "Turn" and the four small ones.
public enum PieceButton { Turn, Target, Follow, Pin, Lock }

// A rectangle of the window in pixels, y down.
public readonly record struct PieceBox(double X, double Y, double Width, double Height)
{
    public double Right => X + Width;
    public double Bottom => Y + Height;
    public bool Meets(PieceBox other) => X < other.Right && other.X < Right && Y < other.Bottom && other.Y < Bottom;
    public bool Holds(PieceBox other) => other.X >= X && other.Y >= Y && other.Right <= Right && other.Bottom <= Bottom;

    // The box round some points, or null of none.
    public static PieceBox? Of(IReadOnlyCollection<(double X, double Y)> points)
    {
        if (points.Count == 0) return null;
        double x = points.Min(at => at.X), y = points.Min(at => at.Y);
        return new PieceBox(x, y, points.Max(at => at.X) - x, points.Max(at => at.Y) - y);
    }

    // The part of the piece that a pane shows: the box around the points that the view draws of it, or null where none is inside.
    public static PieceBox? Around(IEnumerable<SeenPoint> points, PieceBox pane)
    {
        double left = double.MaxValue, top = double.MaxValue, right = double.MinValue, bottom = double.MinValue;
        foreach (SeenPoint point in points)
        {
            left = Math.Min(left, point.X); right = Math.Max(right, point.X); top = Math.Min(top, point.Y); bottom = Math.Max(bottom, point.Y);
        }
        if (left > right || right < 0 || bottom < 0 || left > 1 || top > 1) return null;
        (left, top, right, bottom) = (Math.Max(left, 0), Math.Max(top, 0), Math.Min(right, 1), Math.Min(bottom, 1));
        return new PieceBox(pane.X + left * pane.Width, pane.Y + top * pane.Height, (right - left) * pane.Width, (bottom - top) * pane.Height);
    }
}

// When and where the buttons show, and for which piece a press counts. They stand for the selected piece at the place that the host
// says, never for the piece under the hand. The model holds no control, so the console tests run it.
public sealed class PieceButtons
{
    // The row that switches the buttons off and on, kept with the appearance as the other view settings are.
    public const string SwitchRow = "appearance.piece_buttons.set";
    // The pixels between the piece and the buttons, and the seconds that a view stands still before they come back.
    public const double Gap = 18, Rest = .15;

    // Always in this order. Each runs a row that is there without it, and is shown off with the reason while that row cannot run.
    // Follow keeps the piece's page beside that of the next choice. Lock puts the piece, and not its place, into a layer (LockLayers).
    public static readonly IReadOnlyList<(PieceButton Id, string Row, string Icon, string Words)> All = Array.AsReadOnly(new (PieceButton, string, string, string)[]
    {
        (PieceButton.Turn, TurnRing.Row, "", "Turn the cell under the piece: a ring shows each turn before it is made"),
        (PieceButton.Target, "target.current.set", "ref.pick", "Set Target: with Jumble off the piece's home, with Jumble on its cell"),
        (PieceButton.Follow, "card.track", "follow.goto", "Pin the page of the piece, which follows it"),
        (PieceButton.Pin, "card.pin", "palette.pin", "Pin the card of the piece's cell, with Jumble on"),
        (PieceButton.Lock, LockLayers.SaveRow, "mark.protected", "Lock the piece wherever it goes: a turn that moves it is refused"),
    });

    public static string Row(PieceButton button) => All.First(one => one.Id == button).Row;
    // Follow names its piece. The other rows take the selected one, and Lock is pressed for its piece by the window.
    public static string? Argument(PieceButton button, int piece) => button == PieceButton.Follow ? piece.ToString(CultureInfo.InvariantCulture) : null;

    // The rectangle of the buttons beside the piece whose stickers the pane shows at `stickers`, the picked one first: to the right
    // of the whole piece, else left, below, above. Where no side has the room, beside the picked sticker in the same order. Null
    // where that has none either: they never lie on a sticker of the piece and never leave the pane. `near` are the middles of the
    // stickers round the piece, which a person needs to see: of the places with room, also beside all of them and in the pane's
    // corners, the first that lies on the fewest.
    public static PieceBox? Beside(IReadOnlyList<PieceBox> stickers, double width, double height, PieceBox pane, IReadOnlyList<(double X, double Y)>? near = null)
    {
        if (stickers.Count == 0) return null;
        double left = stickers.Min(one => one.X), top = stickers.Min(one => one.Y);
        var whole = new PieceBox(left, top, stickers.Max(one => one.Right) - left, stickers.Max(one => one.Bottom) - top);
        double Within(double at, double size, double from, double room) => Math.Clamp(at - size / 2, from, Math.Max(from, from + room - size));
        var places = new List<PieceBox>();
        var beside = new List<PieceBox> { whole, stickers[0] };
        if (near is not null && PieceBox.Of(near) is { } round) beside.Add(round);
        foreach (PieceBox by in beside)
        {
            double x = Within(by.X + by.Width / 2, width, pane.X, pane.Width), y = Within(by.Y + by.Height / 2, height, pane.Y, pane.Height);
            var sides = new PieceBox[] { new(by.Right + Gap, y, width, height), new(by.X - Gap - width, y, width, height), new(x, by.Bottom + Gap, width, height), new(x, by.Y - Gap - height, width, height) };
            places.AddRange(sides);
        }
        places.RemoveAll(place => !pane.Holds(place) || stickers.Any(place.Meets));
        if (near is null || places.Count == 0) return places.Count == 0 ? null : places[0];
        foreach (double x in new[] { pane.Right - width, pane.X })
            foreach (double y in new[] { pane.Y, pane.Bottom - height }) if (new PieceBox(x, y, width, height) is var corner && !stickers.Any(corner.Meets)) places.Add(corner);
        return places.MinBy(place => near.Count(at => at.X >= place.X && at.X <= place.Right && at.Y >= place.Y && at.Y <= place.Bottom));
    }

    private (int Piece, ulong Revision)? of, pressed;
    private PieceButton? down;
    private long seen;
    private double moved = double.MinValue;
    private PieceBox? at;
    private bool sought;

    // The piece and the revision that the buttons stand for, or null while they do not show.
    public (int Piece, ulong Revision)? For => Box == null ? null : of;
    // Where the buttons are, or null.
    public PieceBox? Box { get; private set; }

    // One step of a frame. `piece` is the selected piece at the revision that is shown, or null while nothing says where it is;
    // `view` is a number that is another one whenever a view moved; `held` says that a button of the pointer is down that did not go
    // down here, or that a turn runs. `beside` finds the place and is asked only when something moved. True when what shows changed.
    public bool Follow((int Piece, ulong Revision)? piece, long view, bool held, bool on, double now, Func<PieceBox?> beside)
    {
        PieceBox? before = Box; var stood = of;
        if (piece == null || !on) { LetGo(); (of, at, Box) = (null, null, null); return before != null; }
        if (of != piece || seen != view)
        {
            // Another piece is chosen in a view that stands: the buttons come at once. A view that moved has to come to rest.
            if (of != null && seen != view) moved = now;
            (of, seen, sought) = (piece, view, false);
        }
        if (held) moved = now;
        bool rests = !held && now - moved >= Rest;
        // The place is sought once, when the view stands: a view that turns asks for none.
        if (rests && !sought) (at, sought) = (beside(), true);
        Box = rests ? at : null;
        // A press whose button went away is no press any more, also where the button comes back under the pointer.
        if (Box == null) LetGo();
        return before != Box || stood != of;
    }

    // A button goes down. The press is for the piece that the buttons stand for now.
    public void Down(PieceButton button) => (down, pressed) = (button, For);

    // It is let go: the piece that the press is for, once, or null when another one is selected by now, or the same one in another
    // picture, or the buttons went away meanwhile.
    public int? Up(PieceButton button)
    {
        var asked = down == button ? pressed : null;
        (down, pressed) = (null, null);
        return asked is { } one && For == one ? one.Piece : null;
    }

    // A button of this row is down.
    public bool Pressing => down != null;

    // The press ended elsewhere, or another solve is open.
    public void LetGo() => (down, pressed) = (null, null);
    public void Clear() { LetGo(); (of, at, Box, moved, sought) = (null, null, null, double.MinValue, false); }
}
