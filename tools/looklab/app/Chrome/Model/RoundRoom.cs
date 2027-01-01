namespace Magic600.Chrome;

// What stands round a main view (the rings of a turn) has a strip of one width on each of the four sides of the view's place, and the opening
// has the rest. So it lies over no sticker and takes no press of the view. The width stays as long as it stands: nothing that it shows moves
// the opening. Where the opening would become smaller than a view may be, the view has its whole place and nothing stands round it.
public static class RoundRoom
{
    public const int LeastWidth = FrameFit.MinViewWidth, LeastHeight = ViewPanes.MainSlotMinHeight;
    public static bool Stands(int width, int height, int strip) => strip > 0 && width - 2 * strip >= LeastWidth && height - 2 * strip >= LeastHeight;
    public static PaneRect Opening(PaneRect place, int strip) => Stands(place.Width, place.Height, strip)
        ? new PaneRect(place.X + strip, place.Y + strip, place.Width - 2 * strip, place.Height - 2 * strip) : place;
}
