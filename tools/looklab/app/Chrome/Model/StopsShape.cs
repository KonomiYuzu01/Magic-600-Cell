using System;
using System.Collections.Generic;
using System.Globalization;

namespace Magic600.Chrome;

// The slider of the preview, from before to after (part `stops`, ADR-D01.10 and .85), as far as it needs no Godot: where its stops lie, which stop
// a press means, and its words. Which turn the views show is PreviewPair's.

/// <summary>The plain shape: an arc that is open below, or a line where the part is twice as wide as it is high, with the same stops. A style's own
/// form is asked for by <see cref="Stops.Form"/>, since its points "stop.0" to "stop.n" lie otherwise for another number.</summary>
public class StopsShape : IPartForm
{
    public const string Hub = "hub", Grip = "grip", Out = "out";
    public static string Stop(int at) => "stop." + at.ToString(CultureInfo.InvariantCulture);

    // The arc as shares of the whole turn and of the smaller side, and the line as shares of the height, so that neither has a size of its own.
    private const double From = 145 / 360d, Sweep = 250 / 360d, Radius = .4, End = .25, Low = .75;
    private readonly int steps;
    /// <summary>steps: how many ways between two stops there are.</summary>
    public StopsShape(int steps) => this.steps = Math.Max(1, steps);

    public static bool IsLine(PartSize size) => size.Width >= 2 * size.Height;

    public PartOutline Outline(PartSize size) => PartOutline.Box(size);
    /// <summary>The place of the number and its word: inside the arc, or above the line.</summary>
    public IReadOnlyList<PaneRect> Room(PartSize size)
    {
        if (IsLine(size)) return new[] { new PaneRect(0, 0, size.Width, size.Height / 2) };
        int side = (int)(Math.Min(size.Width, size.Height) * Radius * 1.3);
        return new[] { new PaneRect((size.Width - side) / 2, (size.Height - side) / 2, side, side) };
    }
    public PartPoint Point(string name, PartSize size) => name switch
    {
        Out => IsLine(size) ? new(size.Width, size.Height * (float)Low) : new(size.Width / 2f, size.Height / 2f + Length(size)),
        Grip => At(0, size),
        _ when name.StartsWith("stop.", StringComparison.Ordinal) && int.TryParse(name.AsSpan(5), NumberStyles.None, CultureInfo.InvariantCulture, out int at) => At(at / (double)steps, size),
        _ => new(size.Width / 2f, size.Height / (IsLine(size) ? 4f : 2f)),
    };

    /// <summary>The place at a share of the way from before to after, where the grip stands while it moves too.</summary>
    public static PartPoint At(double share, PartSize size)
    {
        share = Math.Clamp(share, 0, 1);
        if (IsLine(size)) { double edge = size.Height * End; return new((float)(edge + (size.Width - 2 * edge) * share), size.Height * (float)Low); }
        double turn = (From + Sweep * share) * Math.Tau; float r = Length(size);
        return new(size.Width / 2f + r * (float)Math.Cos(turn), size.Height / 2f + r * (float)Math.Sin(turn));
    }
    /// <summary>The arc up to a share of the way, for who draws it.</summary>
    public static (double From, double To, float Radius) Arc(double share, PartSize size) => (From * Math.Tau, (From + Sweep * Math.Clamp(share, 0, 1)) * Math.Tau, Length(size));
    private static float Length(PartSize size) => (float)(Math.Min(size.Width, size.Height) * Radius);
}

public static class Stops
{
    /// <summary>More stops than this are not looked at one by one.</summary>
    private const int Few = 256;

    /// <summary>How many ways between two stops the form has: one for each turn, or a single one where there are only the two ends.</summary>
    public static int Ways(PairSlider slider) => slider.Stops ? Math.Max(1, slider.Steps) : 1;
    /// <summary>The name of the form: "stops.12" for a word of twelve turns, "stops.1" for a scramble.</summary>
    public static string Form(PairSlider slider) => Parts.Stops + "." + Ways(slider).ToString(CultureInfo.InvariantCulture);
    /// <summary>The name of the point at which the turn `at` lies.</summary>
    public static string Point(PairSlider slider, int at) => StopsShape.Stop(slider.Stops ? at : at == 0 ? 0 : 1);
    /// <summary>The share of the way that is done at the turn `at`.</summary>
    public static double Share(PairSlider slider, int at) => slider.Steps == 0 ? 0 : Math.Clamp(at / (double)slider.Steps, 0, 1);

    /// <summary>The turn that a press or a drag means, for PreviewPair.Move: the nearest stop by the form's points. In the middle a press means
    /// none, and a drag that began on a stop goes on there.</summary>
    public static int? Meant(IPartForm form, PartSize size, PairSlider slider, float x, float y, bool drags)
    {
        double Far(PartPoint point) => (point.X - x) * (double)(point.X - x) + (point.Y - y) * (double)(point.Y - y);
        double Of(int at) => Far(form.Point(Point(slider, at), size));
        int best = Of(slider.Steps) < Of(0) ? slider.Steps : 0;
        if (slider.Stops)
        {
            int apart = slider.Steps / Few + 1;
            for (int stop = 0; stop <= slider.Steps; stop += apart) if (Of(stop) < Of(best)) best = stop;
            for (int stop = Math.Max(0, best - apart), last = Math.Min(slider.Steps, best + apart), to = stop; to <= last; to++) if (Of(to) < Of(best)) best = to;
        }
        return !drags && Far(form.Point(StopsShape.Hub, size)) < Of(best) ? null : best;
    }

    /// <summary>Where the hand is between the stops, in turns, for PreviewPair.Drag: the nearest place on the way from stop to stop.</summary>
    public static double Place(IPartForm form, PartSize size, PairSlider slider, float x, float y)
    {
        int stop = Meant(form, size, slider, x, y, true) ?? slider.At;
        if (!slider.Stops) return stop;
        double place = stop, least = double.MaxValue;
        foreach (int first in new[] { stop - 1, stop })
        {
            if (first < 0 || first >= slider.Steps) continue;
            PartPoint from = form.Point(Point(slider, first), size), to = form.Point(Point(slider, first + 1), size);
            double over = to.X - from.X, down = to.Y - from.Y, length = over * over + down * down; if (length <= 0) continue;
            double part = Math.Clamp(((x - from.X) * over + (y - from.Y) * down) / length, 0, 1), dx = from.X + over * part - x, dy = from.Y + down * part - y;
            if (dx * dx + dy * dy < least) (least, place) = (dx * dx + dy * dy, first + part);
        }
        return place;
    }

    /// <summary>What a stop is, for the pointer over it. whole: why a word is committed whole only (HostWord.Whole), or null.</summary>
    public static string Tip(PairSlider slider, int at, string? whole)
    {
        string end = at <= 0 ? "Before" : "After";
        if (!slider.Stops) return slider.Steps > 1 ? end + ". " + Sentence(PreviewPair.TwoEndsOnly) : end;
        if (at <= 0 || at >= slider.Steps) return end;
        return string.Format(CultureInfo.InvariantCulture, "Turn {0:N0} of {1:N0}", at, slider.Of) + (whole == null ? "" : ". " + Sentence(whole));
    }
    private static string Sentence(string words) => words.Length == 0 ? words : char.ToUpperInvariant(words[0]) + words[1..];

    /// <summary>The wheel over the slider: down goes on, up goes back, as it does in a list of the turns.</summary>
    public static string Wheel(bool down) => down ? "forward" : "back";

    /// <summary>The number in the middle; a word of one turn and a scramble have none.</summary>
    public static string Number(PairSlider slider) => slider.Stops || slider.Of != slider.Steps ? FormattableString.Invariant($"{slider.At}/{slider.Of}") : "";
    /// <summary>What the views show: by what they have, which is the other end while the flip is held and no preview where the host gave them none.</summary>
    public static string Word(PairSlider slider, PairSight sight, bool flipped) => sight switch
    {
        { Flags: PairFlags.State } => "Not shown yet",
        { Mark: PairMark.OutOfDate } => "Out of date",
        { Flags: PairFlags.Before } => "Before",
        _ when flipped || slider.At >= slider.Steps || slider.At == 0 => "After",
        _ => "Turn " + slider.At.ToString("N0", CultureInfo.InvariantCulture),
    };
}
