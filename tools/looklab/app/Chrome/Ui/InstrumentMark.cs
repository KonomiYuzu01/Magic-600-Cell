using System;
using Godot;

namespace Magic600.Chrome;

// ADR-D03 D15 (ADR-D03.23): one placeholder glyph as a control of a row: a set-kind glyph at the head of a Library
// set row and before a kind of the focus-layer editor. It draws the role's sign or its placeholder and nothing else and
// takes no input. Its tooltip is the value's word, and the placeholder's letter where there is no sign. The control and
// its place are the same for both.
public sealed partial class InstrumentMark : Control
{
    public const string MarkName = "InstrumentMark";
    public string Role { get; }
    // What the screen reads here.
    public string Said { get; }
    private readonly Func<TokenSet> tokens;

    public InstrumentMark(string role, string word, Func<TokenSet> tokens)
    {
        if (InstrumentPlaceholders.Resolve(role) is not { Form: PlaceholderForm.Glyph }) throw new ArgumentException("no placeholder glyph has the role " + role);
        Role = role; this.tokens = tokens; Name = MarkName; MouseFilter = MouseFilterEnum.Pass;
        Said = InstrumentRoles.Words(role, word); TooltipText = InstrumentRoles.Sign(role) != null ? word : Said; AccessibilityName = word; SizeFlagsVertical = SizeFlags.ShrinkCenter;
        Fit();
    }

    // The glyph's square and the ticks under it, with one pixel of air at each side.
    public void Fit()
    {
        int radius = GripMarks.Radius(tokens());
        CustomMinimumSize = new Vector2(radius * 2 + 2, radius * 2 + 6); QueueRedraw();
    }

    public override void _Notification(int what) { if (what == NotificationThemeChanged) Fit(); }

    public override void _Draw() => InstrumentGlyphs.Draw(this, new Vector2(Size.X / 2, InstrumentRoles.Sign(Role) != null ? Size.Y / 2 : GripMarks.Radius(tokens()) + 1), Role, tokens());
}
