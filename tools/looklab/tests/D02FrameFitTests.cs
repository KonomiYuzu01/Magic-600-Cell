using System;
using System.Linq;
using Magic600.Chrome;

internal static partial class Program
{
    // D02-CU-05 and D02-CU-06 (Astra round 1): a frame column's parts take their natural heights while they fit; under a
    // deficit they give way towards their floors in proportion, so the main part keeps its floor and the column never
    // exceeds the window unless the floors alone do.
    private static void D02FrameFitHeights()
    {
        var parts = new[] { new FrameFit.Part(40, 20), new FrameFit.Part(0, 128), new FrameFit.Part(60, 30) };
        var roomy = FrameFit.Heights(parts, 1, 720);
        Check(roomy.SequenceEqual(new[] { 40, 620, 60 }), "parts that fit take their natural heights: " + string.Join(",", roomy));
        var tight = FrameFit.Heights(parts, 1, 200);
        Equal(tight.Sum(), 200, "a tight column fills the window exactly");
        Equal(tight[1], 128, "the main part keeps its floor");
        Check(tight[0] >= 20 && tight[0] < 40 && tight[2] >= 30 && tight[2] < 60, "the other parts give way, not below their floors: " + string.Join(",", tight));
        var floors = FrameFit.Heights(parts, 1, 100);
        Check(floors.SequenceEqual(new[] { 20, 128, 30 }), "below the floors every part sits on its floor: " + string.Join(",", floors));
        // The pair would like a share of the column: the other parts give way towards their floors to give it.
        var share = FrameFit.Heights(new[] { new FrameFit.Part(40, 20), new FrameFit.Part(300, 128), new FrameFit.Part(60, 30) }, 1, 360);
        Check(share.SequenceEqual(new[] { 24, 300, 36 }), "the main part keeps what it would like: " + string.Join(",", share));
        var short_ = FrameFit.Heights(new[] { new FrameFit.Part(40, 20), new FrameFit.Part(300, 128), new FrameFit.Part(60, 30) }, 1, 200);
        Check(short_.SequenceEqual(new[] { 20, 150, 30 }), "below its wish the main part takes the rest above its floor: " + string.Join(",", short_));
        Check(FrameFit.PairShare > 0 && FrameFit.PairShare < .5, "the pair would like part of the centre, not all of it");
        // F22 of run 1: a part of lines ends below a whole one, and the main part has what is left.
        int[] lines = { 18, 33, 48, 63 }; bool stepped = false;
        for (int height = 128; height <= 260; height++)
        {
            var whole = FrameFit.Heights(new[] { new FrameFit.Part(0, 128), new FrameFit.Part(63, 18, lines) }, 0, height);
            Check(lines.Contains(whole[1]), $"a line is cut at {whole[1]} in {height}"); Check(whole[0] >= 128 && whole.Sum() == Math.Max(height, 146), $"{height}: {string.Join(",", whole)}"); stepped |= whole[1] is 33 or 48;
        }
        Check(stepped, "the part has all its lines or one");
        var noMain = FrameFit.Heights(new[] { new FrameFit.Part(50, 10), new FrameFit.Part(50, 10) }, -1, 60);
        Equal(noMain.Sum(), 60, "a column without a main part fits its parts to the height");
        Equal(FrameFit.BottomDockBody(300, 720), 180, "the bottom dock's body takes at most a quarter of 720");
        Equal(FrameFit.BottomDockBody(100, 720), 100, "a short body keeps its token height");
        Equal(FrameFit.BottomDockBody(300, 0), 300, "before the window is known the body keeps its token height");
        Check(FrameFit.MinSlotHeight >= 128, "a view's least opening is at least the core's 128 px surface");
    }

    // ADR-D03 A4, the owner's pick O-2 (1): a side panel opened by hand over the fold scales with the window like the
    // automatic ones, never below its hand floor; its contents keep their least width and scroll sideways under it.
    private static void D03HandOpenedSideDock()
    {
        Equal(FrameFit.SideDockWidth(184, 1920, 1080, .16, false), 184, "at the reference window a panel keeps its token width");
        Equal(FrameFit.SideDockWidth(184, 1600, 900, .16, false), 128, "an automatic panel rounds up after scaling with the room");
        Check(FrameFit.SideDockFolds(184, 1280, 720, 1440), "at 1280x720 the panel folds");
        Equal(FrameFit.SideDockWidth(184, 1280, 720, .16, true), 82, "a hand-opened panel scales with the room too");
        Equal(FrameFit.SideDockWidth(184, 1500, 1080, .16, true), 144, "below the dock's width a hand-opened panel scales by the room");
        Equal(FrameFit.SideDockWidth(184, 640, 360, .16, true), 46, "a hand-opened panel keeps its hand floor");
        Equal(FrameFit.SideDockWidth(184, 200, 360, .16, true), 32, "and never more than the dock's share of the window");
        Equal(FrameFit.SideDockContentLeast(184), 92, "the contents keep the least width an automatic panel has");
        Check(FrameFit.SideDockWidth(184, 1280, 720, .16, true) < FrameFit.SideDockContentLeast(184), "so at 1280x720 the contents scroll sideways");
        string frame = Read("app/Chrome/Ui/ChromeFrame.cs");
        Check(frame.Contains("if (folds) panelBody.CustomMinimumSize = new Vector2(Math.Max(panelBody.CustomMinimumSize.X, FrameFit.SideDockContentLeast(Tokens.Px(\"dock.width\")))"),
            "the frame gives a hand-opened panel's contents their least width");
        Check(frame.Contains("Name = \"DockScroll\", HorizontalScrollMode = ScrollContainer.ScrollMode.Auto"), "the dock scrolls sideways");
    }

    // D02-CU-03 (Astra round 1): a script's mark over a view lands in that view's drawn opening, in the opening's own
    // normalised coordinates, never on the controls under it; a closed opening draws nothing.
    private static void D02FrameFitAnnotationArea()
    {
        var slot = new PaneRect(900, 60, 380, 400);
        var opening = new PaneRect(900, 60, 380, 260);
        Equal(FrameFit.AnnotationArea(slot, opening), new PaneRect(0, 0, 380, 260), "Local's area is its opening above the controls");
        var area = FrameFit.AnnotationArea(slot, opening)!.Value;
        int markY = slot.Y + area.Y + (int)Math.Round(0.9 * area.Height);
        Check(markY < opening.Bottom, "a mark at y 0.9 lies inside the opening, not over the controls below it");
        Equal(FrameFit.AnnotationArea(slot, null), new PaneRect(0, 0, 380, 400), "a view with no separate opening uses its whole slot");
        Check(FrameFit.AnnotationArea(slot, new PaneRect(10, 10, 100, 100)) is null, "an opening outside the slot draws nothing");
        Check(FrameFit.AnnotationArea(new PaneRect(0, 0, 0, 0), opening) is null, "an empty slot draws nothing");
        Equal(FrameFit.AnnotationArea(slot, new PaneRect(850, 100, 200, 100)), new PaneRect(0, 40, 150, 100), "an opening is clipped to its slot");
        Equal(FrameFit.Clip(new PaneRect(0, 0, 400, 300), new PaneRect(100, 50, 200, 100)), new PaneRect(100, 50, 200, 100));
        Check(FrameFit.Clip(new PaneRect(0, 0, 50, 50), new PaneRect(100, 100, 10, 10)) is null, "a pane scrolled off shows no opening");
    }

    // The frame and the script overlay use the fit: panes, strips and footers scroll inside their parts, each view has a
    // least size, the ground's openings are clipped to what a pane shows, and the overlay sits in the view's opening.
    private static void D02FrameFitWired()
    {
        string frame = Read("app/Chrome/Ui/ChromeFrame.cs"), scripts = Read("app/Live/LabScripts.cs");
        foreach (string part in new[] { "\"TopStripScroll\"", "\"DocumentRowScroll\"", "\"StripScroll\"", "\"FooterScroll\"", "\"PairHeadScroll\"", "\"PaneScroll\"" })
            Check(frame.Contains(part), "the frame must scroll " + part + " inside its part");
        Check(frame.Contains("new FitColumn { Name = \"Centre\"") && frame.Contains("class FitColumn : Container"), "the centre column must fit its window");
        Check(frame.Contains("FrameFit.MinViewWidth") && frame.Contains("FrameFit.MinSlotHeight"), "each view keeps a least size");
        Check(frame.Contains("FrameFit.Clip("), "a free pane's openings are clipped to what it shows");
        Check(scripts.Contains("new AnnotationLayer(frame, view)") && scripts.Contains("FrameFit.AnnotationArea("),
            "a script's overlay must sit in the view's drawn opening");
    }
}
