using System;
using Godot;

namespace Magic600.Chrome;

// The margin of a script (source.margin) in a style that draws one: a strip with one hole for each line, in which a pin says that the line ran, a red octagon that it is
// wrong, and a light that the caret is on it. The line of the caret lies in the tint of the hand, with a bar at its head. In `plain`, and in a style without that form,
// there is no strip, and the field is as it was. It is a child of the field, so it goes with it.
public sealed partial class ScriptMargin : Node
{
    public const string Part = "source.margin", GutterName = "holes";
    private readonly TextEdit code; private readonly Func<int, PartStates> says; private readonly bool lit;

    // says: what holds of a line, by its index: Wrong, or Locked where it ran. Called for the lines in sight alone.
    public static ScriptMargin On(TextEdit code, Func<int, PartStates> says) { var margin = new ScriptMargin(code, says); code.AddChild(margin); return margin; }

    private ScriptMargin(TextEdit code, Func<int, PartStates> says)
    {
        (this.code, this.says, lit, Name) = (code, says, code.HighlightCurrentLine, "Margin"); code.AddGutter(0); code.SetGutterName(0, GutterName); code.SetGutterType(0, TextEdit.GutterType.Custom); code.SetGutterDraw(0, false);
        code.SetGutterCustomDraw(0, Callable.From<int, int, Rect2>(DrawLine)); PartStyles.Changed += Dress; code.Draw += Follow; Dress();
    }

    public override void _Notification(int what) { if (what == NotificationPredelete) PartStyles.Changed -= Dress; }

    private static IControlForm? Form => PartStyles.Stands && !PartStyles.IsPlain(PartStyles.Now) && PartStyles.Now.Form(Part) is IControlForm { Holes: not null } form ? form : null;
    private int Own { get { for (int i = 0; i < code.GetGutterCount(); i++) if (code.GetGutterName(i) == GutterName) return i; return -1; } }
    // A field that nothing stands in yet, and that nobody can write in, has no lines to speak of: no strip, and no line of the caret.
    private bool Empty => !code.Editable && code.GetLineCount() <= 1;
    // What can be written in says so of itself nowhere but when it is drawn.
    private void Follow() { if (Own is >= 0 and var own && (code.IsGutterDrawn(own) != Wide > 0 || code.HighlightCurrentLine != Tints)) Callable.From(Dress).CallDeferred(); }
    private bool Tints => lit || Wide > 0 && code.Editable;
    // Whether the strip is drawn now, and how wide it is with what stands between it and the numbers.
    public int Wide => !Empty && Form is { Holes: { } row } ? (int)Math.Round(row.Apart * 1.5) : 0;

    private void Dress()
    {
        if (!IsInstanceValid(this) || !IsInstanceValid(code) || Own is not (>= 0 and var own)) return;
        int wide = Wide; if (code.IsGutterDrawn(own) != wide > 0) code.SetGutterDraw(own, wide > 0); if (wide > 0 && code.GetGutterWidth(own) != wide) code.SetGutterWidth(own, wide);
        if (code.HighlightCurrentLine != Tints) code.HighlightCurrentLine = Tints; code.QueueRedraw();
    }

    private void DrawLine(int line, int gutter, Rect2 area)
    {
        if (Form is not { Holes: { } row } form) return;
        Color Ink(string role) => ChromeBody.Engine(PartStyles.Now.Ink(Part, role));
        if (line == code.GetFirstVisibleLine()) form.Draw(code.GetCanvasItem(), new Rect2(area.Position, (float)row.Apart, Math.Max(area.Size.Y, Foot(line, area.Position.Y) - area.Position.Y)), ControlPiece.Body, PartStates.Rest, code);
        PartStates states = says(line); float radius = (float)row.Radius; var middle = new Vector2(MathF.Round(area.Position.X + (float)row.Apart / 2), MathF.Round(area.Position.Y + area.Size.Y / 2)); bool here = code.Editable && line == code.GetCaretLine();
        if (here) code.DrawRect(new Rect2(area.Position.X + (float)row.Apart * 1.2f, area.Position.Y, Math.Max(2, MathF.Round(radius * .84f)), area.Size.Y), Ink("accent.line"));
        if ((states & PartStates.Wrong) != 0) { code.DrawColoredPolygon(Octagon(middle, radius * 1.7f), Ink("severity.error")); return; }
        ControlForm.Hole(code.GetCanvasItem(), middle, radius, Ink("ground.field"));
        if (here) { foreach (float far in new[] { 2.6f, 1.9f }) code.DrawCircle(middle, radius * far, Ink("accent.line") with { A = .16f }, true, -1, true); code.DrawCircle(middle, radius, Ink("accent.line"), true, -1, true); }
        else if ((states & PartStates.Locked) != 0) code.DrawCircle(middle, radius, Ink("ink.secondary"), true, -1, true);
    }

    // Where the strip ends: below the last line, or at the foot of the field where more follow.
    private float Foot(int first, float top) => Math.Min(code.Size.Y - code.GetThemeStylebox("normal").GetMargin(Side.Bottom), top + code.GetVisibleLineCountInRange(first, code.GetLineCount() - 1) * code.GetLineHeight());

    private static Vector2[] Octagon(Vector2 middle, float radius) { var corners = new Vector2[8]; for (int i = 0; i < 8; i++) corners[i] = middle + Vector2.FromAngle((i + .5f) * Mathf.Tau / 8) * radius; return corners; }
}
