using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// A row of controls in a place that may be narrower than all of them together: what finds no room stands in a further line, so that
// none is cut or out of sight, in the smallest window and at any text size. A part that takes the rest of its line keeps room for a few
// letters at least, so nothing that it says moves a control beside it. A sentence, as a question's, has the width that it needs up to the
// whole row: its answers stand beside it where there is room, and below it else.
public partial class BarRow : HFlowContainer
{
    public const int Letters = 9;
    private readonly List<Control> wide = new(); private readonly List<Label> sentences = new();

    public BarRow() { Resized += Fit; SortChildren += Fit; }

    public void Says(Label words)
    {
        (words.AutowrapMode, words.SizeFlagsHorizontal) = (TextServer.AutowrapMode.WordSmart, SizeFlags.ExpandFill); sentences.Add(words); AddChild(words); Fit();
    }

    public void Grows(Control part)
    {
        part.SizeFlagsHorizontal = SizeFlags.ExpandFill; wide.Add(part); AddChild(part); Fit();
    }

    public override void _Notification(int what) { if (what == NotificationThemeChanged) Fit(); }

    private static void Least(Control part, float across) { var size = new Vector2(across, part.CustomMinimumSize.Y); if (part.CustomMinimumSize != size) part.CustomMinimumSize = size; }

    private void Fit()
    {
        int letter = GetThemeFontSize("font_size", "Label");
        foreach (Control part in wide) if (IsInstanceValid(part)) Least(part, Letters * letter);
        if (sentences.Count == 0 || Size.X <= 0) return;
        Node? at = GetParent(); while (at is not (null or ScrollContainer)) at = at.GetParent();
        float room = MathF.Floor(BarFit.Room(this, at as Control));
        foreach (Label words in sentences)
            if (IsInstanceValid(words)) Least(words, Math.Min(room, MathF.Ceiling(words.GetThemeFont("font").GetStringSize(words.Text, HorizontalAlignment.Left, -1, words.GetThemeFontSize("font_size")).X) + 1));
    }
}

// A group of controls that stands in a row of this kind (BarRow, or any HFlowContainer): as wide as its controls together, and where the
// row has less room it breaks its own line too. Without this a group is one control to its row, and its end is out of sight.
public partial class BarGroup : HFlowContainer
{
    private Control? row, seen;
    public BarGroup() { SortChildren += Fit; }

    public override void _EnterTree()
    {
        Node? at = GetParent();
        while (at is BarGroup) at = at.GetParent();
        row = at as Control;
        while (at is not (null or ScrollContainer)) at = at.GetParent();
        seen = at as Control;
        if (row != null) row.Resized += Fit;
        if (seen != null) seen.Resized += Fit;
    }

    public override void _ExitTree()
    {
        if (row != null) row.Resized -= Fit;
        if (seen != null) seen.Resized -= Fit;
        row = seen = null;
    }

    private void Fit()
    {
        if (row == null || row.Size.X <= 0) return;
        float[] parts = GetChildren().OfType<Control>().Where(part => part.Visible).Select(part => part.GetCombinedMinimumSize().X).Where(wide => wide > 0).ToArray();
        float all = parts.Sum() + Math.Max(0, parts.Length - 1) * GetThemeConstant("h_separation");
        var size = new Vector2(MathF.Floor(Math.Min(all, BarFit.Room(row, seen))), 0);
        if (CustomMinimumSize != size) CustomMinimumSize = size;
    }
}

// A part of the top bar whose words give way to icons. Saved: how much narrower it is without them.
public interface IShortForm { bool Short { get; set; } float Saved { get; } }

// A part of the top bar that shows signs where `plain` has room for words, if the style's bar says so. What a reader is told stays the words.
public interface ISigns { bool Signs { get; set; } }

// The room of the top bar. First the short names of the icons go (NameGroup), then the words of the parts that have a short form, then
// the bar takes a second line.
public static class BarFit
{
    // The width that a row has where it is seen. What stands in it may hold it, and all around it, wider than the place that shows it:
    // after the window was made narrower the row would else keep the width that it gave its parts before.
    public static float Room(Control row, Control? seen)
    {
        Control? whole = row;
        while (whole != null && seen != null && whole.GetParent() != seen) whole = whole.GetParent() as Control;
        return row.Size.X - (whole == null || seen == null ? 0 : Math.Max(0, whole.Size.X - seen.Size.X));
    }

    public static void Fit(Control frame, Control bar, Control tracks, (Control Seen, Control Row) left, (Control Seen, Control Row) right)
    {
        float room = Room(tracks, frame);
        if (room <= 0) return; using var lap = Laps.In("BarFit");
        IShortForm[] forms = right.Row.FindChildren("*", nameof(Control), true, false).OfType<IShortForm>().ToArray();
        float first = left.Row.GetCombinedMinimumSize().X, now = right.Row.GetCombinedMinimumSize().X, saved = forms.Sum(form => form.Saved);
        float words = now + forms.Where(form => form.Short).Sum(form => form.Saved); bool brief = FrameFit.Brief(room, first, words, saved);
        foreach (IShortForm form in forms) form.Short = brief;
        // Each line has the height that the bar has with one.
        float high = bar.CustomMinimumSize.Y - bar.GetThemeStylebox("panel").GetMinimumSize().Y;
        Seat(left.Seen, Math.Min(first, room)); Seat(right.Seen, Math.Min(brief ? words - saved : words, room));
        void Seat(Control seen, float wide) { var size = new Vector2(MathF.Floor(wide), high); if (seen.CustomMinimumSize != size) seen.CustomMinimumSize = size; }
    }
}
