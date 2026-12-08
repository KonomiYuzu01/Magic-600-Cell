using System;

namespace Magic600.Chrome;

// ADR-D01.41's link mark drawn on the frames (the words are in Model/ViewLink.cs). The host passes its link state:
// null while it draws no Local view, true while the rotation is linked, false while it is unlinked. A host calls it
// once per describe, after it cleared its marks, so the mark shows once.
public static partial class ViewLink
{
    // The link's mark on one view's frame.
    public static void Mark(ViewFrame view, Func<bool?> linked)
    {
        if (Of(linked(), view.Presses?.Invoke(Glyph) == true) is { } mark) view.AddMark(mark.Glyph, mark.Text, mark.Colour, mark.Tip);
    }

    // ADR-D03 C24 (ADR-D01.41; D03-C-04): a host that carries the row camera.link asks for the link's mark to take a
    // click, on either frame: the click runs what the host gives, which is the row with no argument. Until a host
    // asks, the mark takes no click and its tooltip names none.
    public static void TakeClicks(ChromeFrame frame, Action run)
    {
        frame.PressMarks.Add(Glyph);
        frame.MarkPressed += (_, mark) => { if (mark.Glyph == Glyph) run(); };
    }

    // The same mark on both main frames: a link is named on each view it joins.
    public static void Mark(ChromeFrame frame, Func<bool?> linked)
    {
        Mark(frame.Global, linked);
        Mark(frame.Local, linked);
    }
}
