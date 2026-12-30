using System;
using System.Collections.Generic;
using System.Text.RegularExpressions;
using Magic600.Chrome;

// K2 tips (A-38, A-39): pure placement and lifecycle tests for Model/TipPlace.cs.
// Engine-level window placement, wrapping, popup-menu coordinates, passthrough clicks, and Escape
// are exercised live in tools/looklab/app/Live/K2TipUi.cs (mode k2-numbers).
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2TipsTests() => new (string, Action)[]
    {
        (nameof(K2TipsNeverOnControlOrOutsideWindow), K2TipsNeverOnControlOrOutsideWindow),
        (nameof(K2TipsNeverJumpsWhilePointerRests), K2TipsNeverJumpsWhilePointerRests),
        (nameof(K2TipsNeverBlocksNextClick), K2TipsNeverBlocksNextClick),
        (nameof(K2TipsNeverReturnsAfterEscape), K2TipsNeverReturnsAfterEscape),
        (nameof(K2TipsNeverTwoAtOnce), K2TipsNeverTwoAtOnce),
        (nameof(K2TipsNeverForeignOverQuestionOrPalette), K2TipsNeverForeignOverQuestionOrPalette),
        (nameof(K2TipsNeverHasControlExceptionList), K2TipsNeverHasControlExceptionList),
    };

    // Never 1: A tooltip on its own control or partly outside the window.
    private static void K2TipsNeverOnControlOrOutsideWindow()
    {
        var win = new TipRect(0, 0, 1280, 720);
        var cases = new (string Name, TipRect Control, TipSize Tip, TipPoint Pointer, TipSide? ExpectedSide)[]
        {
            ("center button", new TipRect(500, 300, 80, 28), new TipSize(180, 24), new TipPoint(540, 314), TipSide.Below),
            ("Draft near bottom-right (A-38)", new TipRect(1180, 685, 80, 28), new TipSize(260, 24), new TipPoint(1220, 699), TipSide.Above),
            ("selection strip near top-right (A-38)", new TipRect(1150, 8, 120, 44), new TipSize(280, 40), new TipPoint(1200, 30), TipSide.Below),
            ("repair list row 2", new TipRect(900, 224, 340, 24), new TipSize(260, 24), new TipPoint(1020, 236), TipSide.Below),
            ("ways list row", new TipRect(900, 300, 260, 24), new TipSize(180, 24), new TipPoint(950, 312), TipSide.Below),
            ("rail Switch button", new TipRect(520, 96, 64, 28), new TipSize(320, 24), new TipPoint(552, 110), TipSide.Below),
            ("editor line near bottom", new TipRect(300, 668, 700, 36), new TipSize(500, 48), new TipPoint(650, 686), TipSide.Above),
            ("drawing button near top", new TipRect(900, 12, 90, 28), new TipSize(220, 24), new TipPoint(945, 26), TipSide.Below),
            ("drawing legend near bottom", new TipRect(880, 690, 380, 22), new TipSize(300, 24), new TipPoint(1000, 701), TipSide.Above),
            ("tall drawing in right dock", new TipRect(880, 140, 380, 360), new TipSize(320, 80), new TipPoint(1050, 300), TipSide.Left),
            ("full-height left dock", new TipRect(0, 0, 200, 720), new TipSize(220, 30), new TipPoint(100, 300), TipSide.Right),
            ("popup menu in main window", new TipRect(720, 351, 136, 54), new TipSize(240, 24), new TipPoint(788, 367), TipSide.Below),
        };
        foreach (var c in cases)
        {
            TipLayout placed = TipPlace.Place(c.Control, c.Tip, win, c.Pointer);
            Check(placed.Box.Inside(win), $"{c.Name}: tooltip {placed.Box} partly outside window {win}");
            Check(!placed.Box.Overlaps(c.Control), $"{c.Name}: tooltip {placed.Box} overlaps its own control {c.Control}");
            if (c.ExpectedSide is { } side) Equal(placed.Side, side, $"{c.Name}: side");
        }
        // Named row/part inside a tall control: stands beside the part, not on the part.
        var list = new TipRect(40, 40, 300, 500);
        var row2 = new TipRect(40, 88, 300, 24);
        TipLayout besideRow = TipPlace.Place(list, new TipSize(220, 24), win, new TipPoint(150, 100), part: row2);
        Check(besideRow.Box.Inside(win) && !besideRow.Box.Overlaps(row2), $"named part: {besideRow.Box} overlaps {row2}");
        Equal(besideRow.Side, TipSide.Below, "named part prefers below");
        // No free unwrapped side: side with most room wins and tooltip wraps to fit.
        var tightWin = new TipRect(0, 0, 320, 240);
        var btn = new TipRect(10, 50, 100, 28);
        TipLayout wrapped = TipPlace.Place(btn, new TipSize(600, 24), tightWin, new TipPoint(60, 64));
        Check(wrapped.Box.Inside(tightWin), $"wrapped tooltip {wrapped.Box} outside {tightWin}");
        Check(!wrapped.Box.Overlaps(btn), $"wrapped tooltip {wrapped.Box} overlaps {btn}");
        Check(wrapped.WrapWidth > 0 && wrapped.WrapWidth <= tightWin.Width, $"expected wrap width, got {wrapped.WrapWidth}");
        Equal(wrapped.Side, TipSide.Below, "side with most room should win");
        // Low control with tall wrapped size (second-pass real height): stays above and off control.
        var lowBtn = new TipRect(40, 668, 120, 28);
        TipLayout tallAbove = TipPlace.Place(lowBtn, new TipSize(1280, 64), win, new TipPoint(100, 682));
        Check(tallAbove.Box.Inside(win) && !tallAbove.Box.Overlaps(lowBtn), $"low wrapped: {tallAbove.Box} overlaps {lowBtn}");
        Equal(tallAbove.Side, TipSide.Above, "low wrapped must sit above");
        // Non-zero screen-shifted window (unembedded subwindow coordinates).
        var shiftedWin = new TipRect(200, 100, 1280, 720);
        var shiftedMenu = new TipRect(920, 451, 136, 54);
        TipLayout shifted = TipPlace.Place(shiftedMenu, new TipSize(240, 24), shiftedWin, new TipPoint(988, 467));
        Check(shifted.Box.Inside(shiftedWin) && !shifted.Box.Overlaps(shiftedMenu), $"shifted window: {shifted.Box}");
    }

    // Never 2: One that jumps while the pointer rests.
    private static void K2TipsNeverJumpsWhilePointerRests()
    {
        var session = new TipSession();
        var at = new TipPoint(540, 314);
        var ctrl = new TipRect(500, 300, 80, 28);
        var win = new TipRect(0, 0, 1280, 720);
        Equal(session.TryOpen(1, overlayOpen: false, ownOverlay: true).Decision, TipDecision.Allow, "open");
        TipLayout first = TipPlace.Place(ctrl, new TipSize(180, 24), win, at);
        session.Placed(1, "Switch orbit", first.Box);
        for (int frame = 0; frame < 10; frame++)
        {
            Equal(session.Follow(1, "Switch orbit", at), TipFollowAction.Keep, $"jumped on resting frame {frame}");
            Equal(session.ActiveBox, (TipRect?)first.Box, "box changed while resting");
            Equal(TipPlace.Place(ctrl, new TipSize(180, 24), win, at), first, "placement not deterministic");
        }
        Equal(session.Follow(1, "Updated words", at), TipFollowAction.Update, "text change must update");
        Equal(session.Follow(1, "", at), TipFollowAction.Close, "empty text must close");
    }

    // Never 3: One that keeps the pointer's next click from the control.
    private static void K2TipsNeverBlocksNextClick()
    {
        var win = new TipRect(0, 0, 1280, 720);
        var points = new (TipRect Control, TipSize Tip, TipPoint Pointer)[]
        {
            (new TipRect(500, 300, 80, 28), new TipSize(180, 24), new TipPoint(540, 314)),
            (new TipRect(1200, 690, 76, 28), new TipSize(240, 32), new TipPoint(1240, 704)),
            (new TipRect(2, 2, 1276, 716), new TipSize(260, 48), new TipPoint(640, 360)),
            (new TipRect(2, 2, 1276, 716), new TipSize(260, 48), new TipPoint(1275, 715)),
            (new TipRect(100, 100, 80, 28), new TipSize(180, 24), new TipPoint(140, 145)),
        };
        foreach (var (control, tip, pointer) in points)
        {
            TipLayout placed = TipPlace.Place(control, tip, win, pointer);
            Check(placed.Box.Inside(win), $"box {placed.Box} outside {win}");
            Check(!placed.Box.Contains(pointer.X, pointer.Y), $"tooltip {placed.Box} covers pointer {pointer}");
            double dx = pointer.X < placed.Box.Left ? placed.Box.Left - pointer.X : pointer.X > placed.Box.Right ? pointer.X - placed.Box.Right : 0;
            double dy = pointer.Y < placed.Box.Top ? placed.Box.Top - pointer.Y : pointer.Y > placed.Box.Bottom ? pointer.Y - placed.Box.Bottom : 0;
            Check(Math.Max(dx, dy) >= TipPlace.DefaultGap - 1e-6, $"tooltip {placed.Box} too close to pointer {pointer}");
        }
    }

    // Never 4: One that comes back after Escape took it away.
    private static void K2TipsNeverReturnsAfterEscape()
    {
        var session = new TipSession();
        var rest = new TipPoint(400, 300);
        session.Moved(rest);
        Equal(session.TryOpen(1, false, true).Decision, TipDecision.Allow, "initial open");
        session.Cleared(rest);
        Check(session.Suppressed, "Escape clear did not suppress tooltips");
        Equal(session.TryOpen(2, false, true).Decision, TipDecision.Reject, "tooltip came back after Escape while pointer rested");
        Equal(session.Follow(null, "", rest), TipFollowAction.Ignore, "Follow on resting pointer");
        Equal(session.TryOpen(3, false, true).Decision, TipDecision.Reject, "tooltip still came back after resting frame");
        session.Moved(new TipPoint(401, 300));
        Check(!session.Suppressed, "pointer motion did not lift suppression");
        Equal(session.TryOpen(4, false, true).Decision, TipDecision.Allow, "tooltip did not open after pointer moved");
    }

    // Never 5: Two at once.
    private static void K2TipsNeverTwoAtOnce()
    {
        var session = new TipSession();
        TipOpenResult first = session.TryOpen(10, false, true);
        Equal((first.Decision, first.ReplaceId, session.ActiveId), (TipDecision.Allow, 0UL, (ulong?)10));
        TipOpenResult second = session.TryOpen(20, false, true);
        Equal((second.Decision, second.ReplaceId, session.ActiveId), (TipDecision.Allow, 10UL, (ulong?)20), "second tip did not replace the first");
    }

    // Never 6: A tooltip over a question or the palette that is not its own.
    private static void K2TipsNeverForeignOverQuestionOrPalette()
    {
        Check(!TipPlace.Stands(open: true, own: false), "foreign tooltip allowed over open overlay");
        Check(TipPlace.Stands(open: true, own: true), "own tooltip rejected inside open overlay");
        Check(TipPlace.Stands(open: false, own: false), "tooltip rejected with no overlay open");
        var session = new TipSession();
        Equal(session.TryOpen(1, overlayOpen: true, ownOverlay: false).Decision, TipDecision.Reject, "foreign tooltip over palette");
        Equal(session.TryOpen(2, overlayOpen: true, ownOverlay: true).Decision, TipDecision.Allow, "palette own tooltip");
        session.Closed(2);
        Equal(session.TryOpen(3, overlayOpen: false, ownOverlay: true, questionOpen: true, ownQuestion: false).Decision, TipDecision.Reject, "foreign tooltip over question");
        Equal(session.TryOpen(4, overlayOpen: false, ownOverlay: true, questionOpen: true, ownQuestion: true).Decision, TipDecision.Allow, "question own tooltip");
    }

    // Never 7: Source-only invariant — no run can prove the absence of a per-control exception table in code.
    private static void K2TipsNeverHasControlExceptionList()
    {
        string place = Read("app/Chrome/Model/TipPlace.cs");
        string watch = Read("app/Chrome/Ui/TipWatch.cs");
        string[] forbidden = { "RepairList", "SetupWays", "WayLine", "OrbitRail", "OrbitConfirm", "EditorPanel", "RunLine", "ShellOwnView", "OwnView", "DraftLine", "StripCell", "TintLegend", "Jumble", "PresetSwitcher" };
        foreach (string name in forbidden)
        {
            Check(!place.Contains(name, StringComparison.Ordinal), $"TipPlace.cs names control exception {name}");
            Check(!watch.Contains(name, StringComparison.Ordinal), $"TipWatch.cs names control exception {name}");
        }
        // Source-only budget check: holds the 8-word head-hint cap on both list controls.
        string jumble = Read("app/Chrome/Ui/JumbleLists.cs");
        Check(!jumble.Contains("Click a row to focus it; press its preview icon", StringComparison.Ordinal), "RepairListControl still puts its instruction in a tooltip");
        Match repairHint = Regex.Match(jumble, @"HeadHint\s*=\s*""([^""]+)""");
        Check(repairHint.Success && repairHint.Groups[1].Value.Split(' ', StringSplitOptions.RemoveEmptyEntries).Length is > 0 and <= 8, "RepairListControl HeadHint missing or > 8 words");
        string ways = Read("app/Chrome/Ui/SetupSlotView.cs");
        Check(!ways.Contains("TooltipText = \"Preview this way alone\"", StringComparison.Ordinal), "WayLine still puts the list instruction in its row tooltip");
        Match waysHint = Regex.Match(ways, @"WaysHint\s*=\s*""([^""]+)""");
        Check(waysHint.Success && waysHint.Groups[1].Value.Split(' ', StringSplitOptions.RemoveEmptyEntries).Length is > 0 and <= 8, "SetupWaysView WaysHint missing or > 8 words");
    }
}
