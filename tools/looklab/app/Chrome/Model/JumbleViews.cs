using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// A mark a view's border carries: its glyph, its words, its colour role and its tooltip (ViewFrame.AddMark draws it).
public sealed record ViewMark(string Glyph, string Words, string Colour, string Tooltip);

// What the views say while Jumble is on and their data waits (build step B27). Global keeps 600-cell-Full's projection
// chain until the render contract's R5 admits a chart, and its border names that chain (ADR-D02.8). Until the
// exposed-face geometry exists, nothing is drawn in a hole, and every view's border and Tier 1 say so with the reason's
// code (ADR-D02.25).
public static class JumbleViews
{
    public static double OpeningZoom(double zoom, double? sheetAspect) =>
        sheetAspect is double aspect ? RingSheetFit(aspect) : zoom;

    // The zoom of the projection chain for a view whose zoom `sent` stands on its opening zoom or on the ring sheet's fit.
    public static double ChainZoom(double sent, double opening, double? sheetAspect) =>
        sent * opening / OpeningZoom(opening, sheetAspect);

    // The core's sheet centres span 30 columns and 20 rows. Bound each projected chart by the
    // 600-cell circumradius in inradius units, scaled by the core's sheet scale, plus a 2% margin.
    public static double RingSheetFit(double aspect)
    {
        const double scale = 0.6, halfWidth = 14.75 * 0.68 * scale, halfHeight = 9.5 * 0.57 * scale;
        double chart = scale * Math.Sqrt((96 - 32 * Math.Sqrt(5)) / (12 + 4 * Math.Sqrt(5)));
        return 0.98 * (5 - chart) * Math.Min(aspect / (halfWidth + chart), 1 / (halfHeight + chart));
    }
    public const string Puzzle = "600-cell-Full";
    public const string ProjectionChain = "projection chain (" + Puzzle + ")";
    public const string ChainGlyph = "mark.link";
    public const string ExposedUnavailable = "exposed faces unavailable";
    public const string ExposedReason = "input.exposed_geometry_unavailable";
    public const string ExposedGlyph = "state.notdrawn";
    public const string ExposedRole = "state.exposed_face.unavailable";
    public const string GlobalView = "Global";

    // This build has no certified exposed-face geometry (ADR-D02.25's [data]); the build that ships it turns this on.
    public static bool ExposedGeometry => false;

    // B22 rest (ADR-D02.9): the chart Global draws, the ring sheet's wrap mark and caption (jumble-words.json: built
    // words global.ring_sheet, global.hopf_rings, global.wrap; sentence ring_sheet.caption), and the palette's rows.
    public const string RingSheet = "ring sheet";
    public const string HopfRings = "Hopf rings";
    public const string Wrap = "columns wrap";
    public const string SheetCaption = "only row neighbours are face neighbours";
    public const string ChartGlyph = "mark.link", WrapGlyph = "view.reset", CaptionGlyph = "view.names";
    public const string SheetRow = "view.preset.global.ring_sheet", RingsRow = "view.preset.global.hopf_rings",
        ChartRow = "view.preset.global.chart", ChainRow = "view.preset.global.chain";
    public static readonly IReadOnlySet<string> ChartRows = new HashSet<string>(StringComparer.Ordinal) { SheetRow, RingsRow, ChartRow, ChainRow };

    // Global's chart marks: the ring sheet names itself, its cyclic columns and its caption; the Hopf rings name themselves.
    public static IReadOnlyList<ViewMark> ChartMarks(string chart) => chart == RingSheet
        ? new[]
        {
            new ViewMark(ChartGlyph, RingSheet, "text.dim", "Global draws the ring sheet: the 20 Hopf rings as 20 rows of 30 cell charts"),
            new ViewMark(WrapGlyph, Wrap, "text.dim", "Each row is one Hopf ring of 30 cells: its last column meets its first"),
            new ViewMark(CaptionGlyph, SheetCaption, "text.dim", "A cell's left and right neighbours on the sheet share a face with it; the cells above and below need not"),
        }
        : new[] { new ViewMark(ChartGlyph, HopfRings, "text.dim", "Global draws the Hopf rings: 20 circles of 30 cells, turning with the camera") };

    public static string? Chain(JumbleState state, string view) => state.Mode && view == GlobalView ? ProjectionChain : null;

    public static string? Exposed(JumbleState state) => state.Mode && !ExposedGeometry ? ExposedUnavailable : null;

    // Global's chain first, then the exposed faces, on each view while Jumble is on.
    public static IReadOnlyList<ViewMark> BorderMarks(JumbleState state, string view, string? chart = null)
    {
        var marks = new List<ViewMark>();
        if (chart != null && state.Mode && view == GlobalView)
            marks.AddRange(ChartMarks(chart));
        else if (Chain(state, view) is { } chain)
            marks.Add(new ViewMark(ChainGlyph, chain, "text.dim", "Global keeps " + Puzzle + "'s projection chain until the render contract admits a chart"));
        if (Exposed(state) is { } exposed)
            marks.Add(new ViewMark(ExposedGlyph, exposed, ExposedRole, "A hole stays empty: its inner faces are not known. Turn the view to see past it (" + ExposedReason + ")"));
        return marks;
    }

    // A Tier 1 line with the unavailable state at its end, while Jumble is on; an empty line stays empty.
    public static string Tier1(string line, JumbleState state) => line.Length > 0 && Exposed(state) is { } words ? line + " · " + words : line;
}

// ADR-D02.17 (build step B20): the cut slice, Local's overlay. Local draws the outside layer filled and the inside
// layer (the cap's inside set) as outlines at a smaller shrink, clipped to a radius shell about the cap's pole; Global
// keeps its chain or chart. A held key splits Local into two linked copies of one view: the left draws the outside
// layer, the right the inside layer, with the same camera, scale and shell; release returns to one pane. A second
// held key previews the cap's twist as a ghost of the inside layer (pattern.preview) and names the twist on release
// only. A blocked cap has no ghost and no cut-cell state, only its straddlers (B16's trace) with their point pairs.
public sealed record SliceShell(double Min, double Max);

// One drawn pane of Local under the slice: its opening and what the core draws there.
public sealed record SlicePane(PaneSpec Pane, SliceLayer Layer, SliceShell Shell, double Shrink);

public enum SliceLayer { Both = 1, Outside = 2, Inside = 3 }

// The twist a released preview names: the cap, the menu item and the certified angle.
public sealed record NamedTwist(int Cap, int Item, double Angle);

// A released slice turn that the host found clear: committable once at the exact cap and revision checked.
public sealed record SliceOffer(int Cap, int Item, ulong Revision, string LayerRevision);

public sealed class CutSlice
{
    // The inside layer's shrink factor (times the view's sticker shrink) and the shell's default and step, in radians
    // about the pole. The cut of a cap lies at about 0.25 rad (121/125); the default shell shows one layer beyond it.
    public const double Shrink = 0.6, ShellStep = 0.05, ShellLimit = Math.PI;
    public static readonly SliceShell DefaultShell = new(0, 0.6);

    // The held keys, placeholders free in the keymap (row requests: CR-14's held split and the turn preview; S is
    // seat 4 and G view.global there).
    public const string SplitKey = "Backslash", PreviewKey = "Down";
    public const string CutCellsUnavailable = "cut-cell states unavailable";
    public const int MenuItems = 60;

    public bool Split { get; private set; }
    public SliceShell Shell { get; private set; } = DefaultShell;
    public int Item { get; private set; } = 1;
    public NamedTwist? Previewing { get; private set; }
    public NamedTwist? Named { get; private set; }
    public string? Refusal { get; private set; }

    // K2 P7: the turn that was let go and has no verdict yet. It stays in the air where it was let go; Local's line says that
    // it is checked once that lasts.
    public const long SaysAfter = 150;
    public const string NoCheck = "Twist check unavailable.", Undecided = "Undecided: " + CapStraddlers.AtLimit + ".";
    // The check says yes, and the session names no state that Enter could hold it against.
    public static string NoState(int cap, int item) => $"{PinnedMenu.Turn(cap, item)} is clear, but the session named no state for it: hold {PreviewKey} again.";
    public LetGo? Checking { get; private set; }
    public NamedTwist? InAir => Previewing ?? Checking?.Twist;
    // K2 P7: the turn asked for at a cap that pieces block, while its key is held. It has no preview; its release asks the host
    // for every piece that crosses the cut.
    public NamedTwist? Barred { get; private set; }
    public SliceOffer? Ready { get; private set; }
    private (long Release, string Revision)? checkLayer;

    // Why the cap that Local draws has no turn preview in a live solve, from what the window knows of the cap. A piece that
    // crosses the cut and a locked piece that would move are two reasons, and a cap that is not known yet has neither.
    // Menu item 0 turns nothing, so its release asks for nothing: the words name the key that picks another item first.
    public string Bar(CapClass known) => known switch
    {
        CapClass.Blocked => "blocked, so no turn preview · press " + (Item == 0 ? "Shift+↑, then " + PreviewKey + "," : PreviewKey) + " to see which pieces cross the cut",
        CapClass.Pending => "no turn preview; whether pieces cross the cut is " + LiveJumble.NotYet,
        _ => "no piece crosses the cut, but a protected piece would move, so no turn preview",
    };
    // The refusal that Local's line tells: the last turn's, while its cap and its state stand.
    private (int Cap, ulong Revision, string Words, IReadOnlyList<int> Crossing)? told;
    public string? Told(int? cap, ulong revision) => told is { } last && last.Cap == cap && last.Revision == revision ? last.Words : null;

    public void HoldSplit() => Split = true;
    public void ReleaseSplit() => Split = false;

    // The shell control: widen or narrow its outer radius, never below its inner one nor past pi.
    public SliceShell Widen(int steps)
    {
        var max = Math.Clamp(Shell.Max + steps * ShellStep, Shell.Min + ShellStep, ShellLimit);
        Shell = Shell with { Max = Math.Round(max, 6) };
        return Shell;
    }

    // `jumble.slice.split` (B32 findings): the palette latches the held split on or off; Backslash's release ends it.
    public bool ToggleSplit() => Split = !Split;

    // `jumble.slice.shell r` (B32 findings): the shell's outer radius in radians about the pole, or `default`.
    public static double? ParseShell(string? argument) =>
        argument?.Trim() == "default" ? DefaultShell.Max
        : double.TryParse(argument, System.Globalization.NumberStyles.Float, System.Globalization.CultureInfo.InvariantCulture, out double r)
          && r >= ShellStep && r <= ShellLimit ? r : null;

    public SliceShell SetShell(double max)
    {
        Shell = Shell with { Max = Math.Round(Math.Clamp(max, Shell.Min + ShellStep, ShellLimit), 6) };
        return Shell;
    }

    // Pressing the preview key at the cap Local draws: a twist row (an admissible cap) starts the ghost; a blocked cap
    // (no row) has none and says why. Nothing is named while the key is held.
    public void StepItem(int step)
    {
        if (Previewing != null) return;
        Item = (Item + step + MenuItems) % MenuItems;
        Ready = null;
    }

    public bool Press(int cap, double? angle, string? unavailable = null, bool asks = false)
    {
        (Refusal, Checking, told, Barred, Ready, checkLayer) = (null, null, null, null, null, null);
        if (angle is not double a)
        {
            Previewing = null;
            if (asks) Barred = new NamedTwist(cap, Item, 0);
            Refusal = unavailable ?? $"Cap {CapNaming.Cell(cap)} is blocked: no turn preview, only its straddlers.";
            return false;
        }
        Previewing = new NamedTwist(cap, Item, a);
        return true;
    }

    // Releasing the preview key names the previewed twist, once; a release with no preview names nothing. No turn is made.
    public NamedTwist? Release()
    {
        var named = Previewing ?? Barred;
        (Previewing, Barred) = (null, null);
        if (named is not null) Named = named;
        return named;
    }

    public void Cancel() => (Previewing, Checking, Barred, Ready, checkLayer) = (null, null, null, null, null);
    public void Refuse(string reason) => Refusal = reason;
    // K2 P7: the solve's locks changed. What was refused under the earlier ones may be free now.
    public void Retire() => (Refusal, told, Ready, checkLayer) = (null, null, null, null);

    // K2 P2: another solve is open, in which no turn has been previewed, named or refused.
    public void Forget() { Cancel(); (Named, Refusal, told) = (null, null, null); }

    // K2 P7: the named turn stays in the air as release `release` until the host has judged it. layerRevision: the session's state,
    // empty where the session named none, and null in a window without a session, whose turns nobody commits.
    public void Check(ulong revision, long release, long now, string? layerRevision = null)
    {
        if (Named is not { } turn) return;
        Checking = new LetGo(turn, revision, release, now);
        checkLayer = layerRevision != null ? (release, layerRevision) : null;
    }

    // Takes the standing clear offer once, only if the cap and revision on screen still match.
    public SliceOffer? TakeReady(int? cap, ulong revision)
    {
        var offer = Ready;
        Ready = null;
        return offer != null && offer.Cap == cap && offer.Revision == revision ? offer : null;
    }

    // The solver has gone on: nothing is in the air, and the kept list is as it was before the release (ADR-D02.36, J-7).
    // After a new press the release stays in the list, whose next release says that it was not checked.
    public void Drop(KeptChecks? kept)
    {
        if (Checking is { } turn) kept?.Cancel(turn.Release);
        Cancel();
    }

    // Once a frame, with the cap whose slice Local draws and the revision on the screen: takes the verdict, once, and only
    // while both are the turn's own and no later release was made. The turn comes down whatever the answer is, unless it is
    // pending. True when it came down.
    public bool Judge(int? cap, ulong revision, KeptChecks? kept, Func<LetGo, SliceAnswer> ask)
    {
        if (told is { } last && (last.Cap != cap || last.Revision != revision)) told = null;
        if (Ready is { } ready && (ready.Cap != cap || ready.Revision != revision)) Ready = null;
        if (Checking is not { } turn) return false;
        SliceAnswer answer = turn.Twist.Cap == cap && turn.Revision == revision && kept?.Pending == turn.Release ? ask(turn) : SliceAnswer.Gone;
        if (answer.State == SliceState.Pending) return false;
        var layerRev = checkLayer is { } cl && cl.Release == turn.Release ? cl.Revision : null;
        (Checking, checkLayer) = (null, null);
        if (answer is { State: SliceState.Checked, Check: { } check } && (check.TwistedCap, check.Item) == (turn.Twist.Cap, turn.Twist.Item))
        {
            kept!.Complete(turn.Release, check);
            if (!answer.Allowed)
            {
                Ready = null;
                Refuse(Blocked(turn.Twist.Cap, turn.Twist.Item, answer.Crossing?.Count ?? 0), turn.Twist.Cap, revision, answer.Crossing);
            }
            else if (turn.Twist.Item > 0 && layerRev != null)
            {
                if (layerRev.Length > 0) Ready = new SliceOffer(turn.Twist.Cap, turn.Twist.Item, revision, layerRev);
                else Refuse(NoState(turn.Twist.Cap, turn.Twist.Item), turn.Twist.Cap, revision);
            }
            return true;
        }
        Ready = null;
        kept?.Cancel(turn.Release);
        if (answer.State != SliceState.Gone) Refuse(answer.State == SliceState.Undecided ? Undecided : NoCheck, turn.Twist.Cap, revision);
        return true;
    }

    // A refusal that Local's line tells while `cap` is drawn at `revision`.
    public void Refuse(string reason, int cap, ulong revision, IReadOnlyList<int>? crossing = null)
    {
        Refuse(reason);
        told = (cap, revision, reason, crossing ?? Array.Empty<int>());
    }

    private static string Blocked(int cap, int item, int crossing) => $"{PinnedMenu.Turn(cap, item)} cannot turn" + crossing switch
    {
        0 => ".",
        1 => ": 1 piece crosses the cut.",
        _ => $": {crossing} pieces cross the cut.",
    };

    // The pieces that the told refusal counts, every one, for the line's tooltip.
    public string? Crossing => told is { Crossing: { Count: > 0 } pieces } ? "Pieces that cross the cut: " + string.Join(" ", pieces.Select(PlaceNames.Listed)) : null;

    // The ghost is drawn only while a preview is held at an admissible cap, or the turn that was let go is checked.
    public bool Ghost => InAir is not null;

    // Local's panes: one slice pane, or the held split's two linked copies of the same view.
    public IReadOnlyList<SlicePane> Panes(PaneSpec local)
    {
        if (!Split) return new[] { new SlicePane(local, SliceLayer.Both, Shell, Shrink) };
        var halves = ViewPanes.Split(local);
        return new[]
        {
            new SlicePane(halves[0], SliceLayer.Outside, Shell, Shrink),
            new SlicePane(halves[1], SliceLayer.Inside, Shell, Shrink),
        };
    }

    // Local's line: the layers, the shell and what the keys do now. The acceptance run of 8 December 2026 (A10): Local
    // drew its default cap before any was named and read "(blocked)"; with no cap named the line says so instead.
    public const string NoCapNamed = "no cap is named";
    // `brief` is the same line for a low view: what the keys do now, and what stands in the way, without the shell and the layers.
    public string Line(int? cap, bool blocked, bool named = true, long now = 0, string? bar = null, bool brief = false)
    {
        var shell = $"shell {Shell.Min:0.00}–{Shell.Max:0.00} rad";
        if (cap is not int c) return "";
        var keys = Split ? "outside | inside (release " + SplitKey + " to join)" : "hold " + SplitKey + " to split";
        string cell = CapNaming.Cell(c);
        if (!named) return $"Cut slice at cap {cell}: {NoCapNamed}, so no turn preview · {CutCellsUnavailable} · {shell} · {keys}";
        if (blocked && bar == null) return $"Cut slice at cap {cell} (blocked): straddlers only, no ghost · {shell} · {CutCellsUnavailable}";
        var twist = !blocked && Ready is { } ready && ready.Cap == c
            ? $" · clear: {PinnedMenu.Turn(ready.Cap, ready.Item)} (Enter)"
            : !blocked && Named is { } n && n.Cap == c ? $" · named: {PinnedMenu.Turn(n.Cap, n.Item)}" : "";
        if (Checking is { } turn && turn.Twist.Cap == c && now - turn.At >= SaysAfter) twist += $" · checking {PinnedMenu.Turn(c, turn.Twist.Item)}";
        if (told is { } last && last.Cap == c) twist += " · " + last.Words;
        if (brief) return blocked ? $"Cap {cell}: {bar} · Item {Item} (Shift+↑/↓){twist}" : $"Cap {cell} · Item {Item} (Shift+↑/↓) · hold {PreviewKey} to preview{twist}";
        // The menu's number, which the keys step through, and the turn that it stands for.
        string item = Item == 0 ? "0" : $"{Item}, {PinnedMenu.Turn(c, Item)}";
        if (blocked) return $"Cut slice at cap {cell}: {bar} · Menu item {item} (Shift+↑/↓) · {shell} · {keys}{twist}";
        return $"Cut slice at cap {cell}: outside filled, inside outlined · {CutCellsUnavailable} · {shell} · {keys}"
            + $" · Menu item {item} (Shift+↑/↓) · hold {PreviewKey} to preview{twist}";
    }
}
