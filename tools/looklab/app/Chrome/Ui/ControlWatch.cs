using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using Godot;

namespace Magic600.Chrome;

// One thing in a control that draws its rows or cells itself. Box and Has are in the control's own pixels; Has: where in the box a press is its own.
internal sealed record SeenRow(string Own, string Kind, string Words, Rect2 Box, bool Presses, Func<Vector2, bool>? Has = null, bool Enabled = true, bool Focused = false, string? Is = null);
internal interface IRowsSeen { IEnumerable<SeenRow> Seen(); }

// Reads the windows for a scripted walk (Model/SeenControls.cs). It is only there with M600_PLACES, looks at most five times a second, and
// changes nothing: no control knows of it. What is behind another control by a z index is not known to be covered; the engine sends no press by it either.
public sealed partial class ControlWatch : Node
{
    private readonly ControlFile file;
    private ControlWatch(ControlFile file) => (this.file, Name, ProcessMode, ProcessPriority) = (file, "ControlWatch", ProcessModeEnum.Always, int.MaxValue);

    public static void Begin(Node root, Func<string, string?> env)
    {
        var (path, why) = PlacesSwitch.Asked(env);
        if (why != null) GD.Print($"No list of the controls is written: {why}.");
        if (path != null) root.AddChild(new ControlWatch(new ControlFile(path)), false, InternalMode.Back);
    }

    public override void _Process(double delta)
    {
        if (file.Due(Time.GetTicksUsec() / 1e6)) { Laps.Step("the walk's list"); file.Offer(new ControlSight().Look(GetTree().Root)); } Laps.Step("sizes, texts, _Draw");
    }
}

// One look at all windows.
internal sealed class ControlSight
{
    // What is read of a control that is in sight, until the words in it are known.
    private sealed class Found { public required SeenControl Is; public readonly StringBuilder Words = new(); public Control? Presses; public int Box; public Func<double, double, bool>? Also; }
    // Where a control stands: its part, the rows around it, and what the words without a name of their own belong to.
    private sealed class Reader(string part, IReadOnlyList<string> around, string own) { public readonly string Part = part, Own = own; public readonly IReadOnlyList<string> Around = around; public Found? Text; }
    private readonly record struct Spot(string Part, IReadOnlyList<string> Around, Reader Reader, Found? Button, int Box, ScreenBox Cut, Transform2D Stands, bool Seen);

    private readonly List<Found> all = new(); private readonly List<SeenWindow> windows = new(); private readonly Dictionary<Control, string> parts = new();
    private ScreenBoxes boxes = new(); private Control? focus; private int window; private Transform2D canvas; private ScreenBox screen; private readonly Queue<Window> waiting = new();

    public string Look(Window root)
    {
        waiting.Enqueue(root);
        while (waiting.TryDequeue(out Window? one)) In(one);
        return ControlList.Write(all.Select(one => one.Is).ToArray(), windows, System.Environment.ProcessId);
    }

    private void In(Window one)
    {
        if (!one.Visible) return;
        window = windows.Count; boxes = new ScreenBoxes(); focus = one.GuiGetFocusOwner(); canvas = one.GetFinalTransform() * one.CanvasTransform; screen = new ScreenBox(0, 0, one.Size.X, one.Size.Y); int from = all.Count;
        windows.Add(new SeenWindow(DisplayServer.WindowGetNativeHandle(DisplayServer.HandleType.WindowHandle, one.GetWindowId()), one.Size.X, one.Size.Y));
        string part = window == 0 ? "window" : ControlNames.Given(one.Name, one.GetClass()) ?? "popup"; var spot = new Spot(part, [], new Reader(part, [], "words"), null, -1, screen, canvas, true);
        foreach (Node child in one.GetChildren(true)) Walk(child, spot);
        // Whose a press is can only be said when everything that is drawn is known.
        foreach (Found found in all.Skip(from)) found.Is = found.Is with { Words = ControlNames.Words(found.Words.ToString()), Press = found.Presses == null ? null : boxes.Press(found.Box, found.Is.At, found.Also) };
    }

    private void Walk(Node node, Spot at)
    {
        if (node is Window other) { waiting.Enqueue(other); return; }
        if (node is Viewport) return;
        if (node is CanvasLayer layer) { if (!layer.Visible) return; at = at with { Stands = canvas * layer.GetFinalTransform(), Box = -1, Cut = screen }; }
        if (node is CanvasItem item)
        {
            if (!item.Visible) return;
            if (item.TopLevel) at = at with { Stands = canvas, Cut = screen };
            at = at with { Stands = at.Stands * item.GetTransform(), Seen = at.Seen && item.Modulate.A >= .1f };
            // What a style grows from nothing has no extent yet, nor has what is in it.
            if (at.Stands.Determinant() == 0) return;
            if (node is Control control) at = See(control, at);
        }
        if (node is ChromeFrame frame) foreach (var (id, body) in frame.PartsNow()) parts.TryAdd(body, id);
        foreach (Node child in node.GetChildren(true)) Walk(child, node is Control { Name: var name } overlays && overlays.GetParent() is ChromeFrame its && its.Overlays == overlays ? Within(at, ControlNames.Small(ControlNames.Given(child.Name, child.GetClass()) ?? "sheet")) : at);
    }

    private static Spot Within(Spot at, string part) => at with { Part = part, Around = [], Reader = new Reader(part, [], "words"), Button = null };

    private static ScreenBox Of(Transform2D stands, Rect2 box)
    {
        Vector2 a = stands * box.Position, b = stands * new Vector2(box.End.X, box.Position.Y), c = stands * new Vector2(box.Position.X, box.End.Y), d = stands * box.End;
        return new ScreenBox(Math.Min(Math.Min(a.X, b.X), Math.Min(c.X, d.X)), Math.Min(Math.Min(a.Y, b.Y), Math.Min(c.Y, d.Y)), Math.Max(Math.Max(a.X, b.X), Math.Max(c.X, d.X)), Math.Max(Math.Max(a.Y, b.Y), Math.Max(c.Y, d.Y)));
    }

    // Whether a class says itself which points are its own (PointerAt).
    private static readonly ConcurrentDictionary<Type, bool> own = new();
    private static bool Own(Type type) => own.GetOrAdd(type, one => one.GetMethod(nameof(Control._HasPoint), [typeof(Vector2)])?.DeclaringType is { } by && by.Assembly != typeof(Control).Assembly);

    private static string? Mark(Control control)
    {
        foreach (StringName name in control.GetMetaList())
            if (ControlNames.Marks.Contains(name.ToString()) && name != ChromeIcons.RowMeta && Value(control, name) is { } value) return name + "." + value;
        return null;
    }
    private static string? Value(Control control, StringName name) => control.GetMeta(name) is { VariantType: Variant.Type.String or Variant.Type.StringName or Variant.Type.Int } value && value.AsString() is { Length: > 0 } text ? text : null;

    private Spot See(Control control, Spot at)
    {
        ScreenBox box = Of(at.Stands, new Rect2(Vector2.Zero, control.Size)); Control.MouseFilterEnum filter = control.GetMouseFilterWithOverride(); Transform2D back = at.Stands.AffineInverse();
        Vector2 Inside(double x, double y) => back * new Vector2((float)x, (float)y);
        int number = boxes.Add(at.Box, box, at.Cut, filter switch { Control.MouseFilterEnum.Ignore => Takes.Nothing, Control.MouseFilterEnum.Pass => Takes.Tells, _ => Takes.Alone }, control.TopLevel, Own(control.GetType()) ? (x, y) => control._HasPoint(Inside(x, y)) : null);
        ScreenBox sight = at.Cut.And(box);
        if (parts.TryGetValue(control, out string? part)) at = Within(at, part);
        else if (control is SeatBox) at = Within(at, "seat." + (ControlNames.Given(control.Name, "") ?? "").Replace("Seat_", "", StringComparison.Ordinal));
        string? mark = Mark(control), given = ControlNames.Given(control.Name, control.GetClass()), row = control.HasMeta(ChromeIcons.RowMeta) ? Value(control, ChromeIcons.RowMeta) : null;
        // A name that is made of the mark says as much as the mark.
        string? name = mark == null || given != null && given.EndsWith(mark[(mark.IndexOf('.') + 1)..].Replace('.', '_'), StringComparison.Ordinal) ? given : mark;
        bool seen = at.Seen && sight.InSight;

        if (control is IRowsSeen rows)
        {
            if (seen)
                foreach (SeenRow one in rows.Seen())
                {
                    ScreenBox its = at.Cut.And(Of(at.Stands, one.Box)); if (!its.InSight) continue;
                    all.Add(new Found { Is = new SeenControl(at.Part, one.Kind, one.Own, its) { Around = at.Around, Presses = one.Presses, Enabled = one.Enabled, Focused = one.Focused, Is = one.Is, Window = window }, Presses = one.Presses ? control : null, Box = number, Also = one.Has is { } has ? (x, y) => has(Inside(x, y)) : null });
                    all[^1].Words.Append(one.Words);
                }
        }
        else if (Kind(control, filter) is { } kind)
        {
            var (words, enabled, on) = Says(control);
            // What is written in a field is no name for it.
            string its = name ?? row ?? (control.HasMeta("icon") ? Value(control, "icon") : null) ?? (kind == "button" && ControlNames.Words(words) is { Length: > 0 } text ? text : at.Reader.Own == "words" ? kind : at.Reader.Own + "." + kind);
            var found = new Found { Is = new SeenControl(at.Part, kind, its, sight) { Around = at.Around, Row = row, Presses = kind != "text", Enabled = enabled, Focused = control == focus, On = on, Window = window }, Presses = kind != "text" ? control : null, Box = number };
            found.Words.Append(words); if (seen) all.Add(found);
            at = at with { Button = kind is "button" or "area" ? found : null };
        }
        else if (control is Label or RichTextLabel)
        {
            string words = control is Label label ? label.Text : Lines((RichTextLabel)control);
            if (!seen || ControlNames.Words(words).Length == 0) { }
            else if (at.Button is { } button) button.Words.Append(' ').Append(words);
            else
            {
                Reader reader = name != null ? new Reader(at.Part, at.Around, name) : at.Reader;
                if (reader.Text == null) all.Add(reader.Text = new Found { Is = new SeenControl(reader.Part, "text", reader.Own, sight) { Around = reader.Around, Window = window } });
                reader.Text.Is = reader.Text.Is with { At = reader.Text.Is.At.With(sight) }; reader.Text.Words.Append(' ').Append(words);
            }
        }
        if (name != null && control is not (Label or RichTextLabel)) at = at with { Reader = new Reader(at.Part, at.Around, name) };
        if (mark != null) at = at with { Around = at.Around.Append(mark).ToArray() };
        return at with { Box = number, Cut = control.ClipContents ? sight : at.Cut };
    }

    // What can be pressed or written into. Something that no button is and that shows the hand is pressed too.
    private static string? Kind(Control control, Control.MouseFilterEnum filter) => control switch
    {
        BaseButton => "button", LineEdit or TextEdit { Editable: true } => "field", TextEdit => "text", Slider => "slider", ItemList or Tree or TabBar => "list",
        _ => filter != Control.MouseFilterEnum.Ignore && control.MouseDefaultCursorShape == Control.CursorShape.PointingHand ? "area" : null,
    };

    private static (string Words, bool Enabled, bool? On) Says(Control control) => control switch
    {
        // The word below an icon is drawn by the mark (NameGroup).
        Button button => (IconMark.Of(button) is { Shown: true } mark ? button.Text + " " + mark.Word : button.Text, !button.Disabled, button.ToggleMode ? button.ButtonPressed : null),
        BaseButton button => ("", !button.Disabled, button.ToggleMode ? button.ButtonPressed : null),
        LineEdit line => (line.Secret ? "" : line.Text.Length > 0 ? line.Text : line.PlaceholderText, line.Editable, null),
        TextEdit text => (string.Join("\n", Enumerable.Range(text.GetFirstVisibleLine(), Math.Max(0, text.GetLastFullVisibleLine() - text.GetFirstVisibleLine() + 1)).Where(i => i < text.GetLineCount()).Select(text.GetLine)), text.Editable, null),
        Slider slider => (slider.Value.ToString(System.Globalization.CultureInfo.InvariantCulture), slider.Editable, null),
        _ => ("", true, null),
    };

    // Of a text that scrolls only the lines that are in sight.
    private static string Lines(RichTextLabel text)
    {
        string words = text.GetParsedText(); if (!text.ScrollActive || text.GetContentHeight() <= text.Size.Y) return words;
        double from = text.GetVScrollBar().Value, to = from + text.Size.Y; var lines = new StringBuilder();
        for (int i = 0; i < text.GetLineCount(); i++)
            if (text.GetLineOffset(i) >= from && text.GetLineOffset(i) < to && text.GetLineRange(i) is var range && range.X >= 0 && range.X < words.Length) lines.Append(words[range.X..Math.Clamp(range.Y + 1, range.X, words.Length)]).Append(' ');
        return lines.ToString();
    }
}

public sealed partial class ChromeFrame
{
    // Every part that stands now, and its control.
    internal IEnumerable<(string Id, Control Body)> PartsNow() => Standing().Select(one => (one.Id, Body: one.Body())).Where(one => one.Body != null && IsInstanceValid(one.Body)).Select(one => (one.Id, one.Body!));
}

public sealed partial class PartLines : IRowsSeen
{
    IEnumerable<SeenRow> IRowsSeen.Seen()
    {
        if (!PartStyles.Stands) yield break;
        IReadOnlyList<string> names = ControlNames.Rows(shown); float from = Scroll.ScrollVertical, to = from + Scroll.Size.Y;
        for (int i = 0; i < Math.Min(at.Length, shown.Count); i++)
        {
            var (top, high) = at[i]; PartLine row = shown[i]; if (row.Gone || top + high <= from || top >= to) continue;
            SwitchSign sign = row.Cells.Select(one => one.Switch).FirstOrDefault(one => one != SwitchSign.None); bool keys = row.Key == Chosen && HasFocus();
            yield return new SeenRow(names[i], "row", row.Words, new Rect2(0, top, Size.X, high), row.Stop || row.Act != null, inside => CellAt(row, inside.X) == null, Focused: keys && Act < 0, Is: ControlNames.Word(sign));
            int act = 0;
            foreach (var (one, x, wide) in Cells(row, Size.X))
                if (one.Act is { } does) yield return new SeenRow(names[i] + "." + does, one.Switch != SwitchSign.None ? "switch" : "button", one.Text, new Rect2(x, top, wide, high), true, inside => CellAt(row, inside.X) == one, one.Switch != SwitchSign.NotKnown, keys && act++ == Act, ControlNames.Word(one.Switch));
        }
    }
}

public sealed partial class HistoryList
{
    private sealed partial class Rows : IRowsSeen
    {
        // By their order in sight: a row's own key names an entry of one solve, which a walk cannot know.
        IEnumerable<SeenRow> IRowsSeen.Seen()
        {
            float high = High; bool keyed = HasFocus();
            for (int i = 0; i < lines.Count; i++)
            {
                var (row, at) = lines[i]; bool chosen = row != null && at == 0 && row.Key == Tree.Chosen;
                yield return new SeenRow("row." + i, "row", at > 0 ? "turn " + at : row?.Words ?? "", new Rect2(0, i * high, Size.X, high), true, Focused: keyed && chosen, Is: row is { Here: true } ? "here" : chosen ? "chosen" : null);
            }
        }
    }
}

internal sealed partial class RailCells : IRowsSeen
{
    IEnumerable<SeenRow> IRowsSeen.Seen()
    {
        IReadOnlyList<RailCell> cells = rail.Cells(); (int cut, float name, int? working) = Names(cells); float low = FontSize + 2 + 21;
        for (int i = 0; i < cells.Count; i++)
        {
            RailCell cell = cells[i]; int n = i; bool lockable = rail.Source.Locks;
            yield return new SeenRow(cell.Id, "cell", RailTicks.Named(i, working, name, Step) ? cell.Id[cut..] : "", new Rect2(i * Step, 0, Step, lockable ? Math.Min(low, Size.Y) : Size.Y), true, at => AtIndex(at) == n && !LockAt(at), Is: cell.Solved ? "solved" : null);
            if (lockable) yield return new SeenRow(cell.Id + ".lock", "switch", "", new Rect2(i * Step, low, Step, Size.Y - low), true, at => AtIndex(at) == n && LockAt(at), Is: cell.Lock.ToString().ToLowerInvariant());
        }
    }
}

internal sealed partial class OrbitLines : IRowsSeen
{
    IEnumerable<SeenRow> IRowsSeen.Seen()
    {
        int high = tokens().Px("row.height"), from = Math.Max(0, scroll.ScrollVertical / high), to = Math.Min(Rows.Count, (int)((scroll.ScrollVertical + scroll.Size.Y) / high) + 1);
        for (int i = from; i < to; i++) yield return new SeenRow("line." + Rows[i].Text, "row", Rows[i].Text, new Rect2(0, i * high, Size.X, high), true);
    }
}
