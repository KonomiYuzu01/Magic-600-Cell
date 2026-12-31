using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// K2 (Q12.1): the signs at the edges of the views (EdgeSigns has the rules). They take the pointer on themselves and nowhere else, and
// a left press on one goes there at once. The keyboard has the row's key for them.
public sealed partial class EdgeSignsUi : Control
{
    private readonly Func<TokenSet> tokens; private readonly Func<string> key; private readonly Action<string, IReadOnlyList<string>> go;
    private IReadOnlyList<(string View, EdgeSign Sign)> signs = []; private int hovered = -1;

    public EdgeSignsUi(Func<TokenSet> tokens, Func<string> key, Action<string, IReadOnlyList<string>> go)
    {
        (this.tokens, this.key, this.go, Name, MouseFilter, MouseDefaultCursorShape) = (tokens, key, go, "EdgeSigns", MouseFilterEnum.Stop, CursorShape.PointingHand);
        SetAnchorsAndOffsetsPreset(LayoutPreset.FullRect); MouseExited += () => Hover(-1);
    }

    public IReadOnlyList<(string View, EdgeSign Sign)> Signs => signs;
    private Font Face => GetThemeFont("font", "MicroLabel");
    private int FaceSize => GetThemeFontSize("font_size", "MicroLabel");

    // The size of a sign with these words: as high as a button, with a square for its arrow.
    public (double Width, double Height) Room(string words)
    {
        TokenSet t = tokens(); Vector2 text = Face.GetStringSize(words, HorizontalAlignment.Left, -1, FaceSize); float high = Math.Max(t.Px("control.height"), text.Y);
        return (Math.Ceiling(high + text.X + t.Px("space.2")), Math.Ceiling(high));
    }

    public void Show(IReadOnlyList<(string View, EdgeSign Sign)> now) { signs = now; Visible = now.Count > 0; hovered = Visible ? At(GetLocalMousePosition()) : -1; QueueRedraw(); }
    public bool Has(Vector2 at) => IsVisibleInTree() && At(at) >= 0;
    public override bool _HasPoint(Vector2 at) => At(at) >= 0;
    public override string _GetTooltip(Vector2 at) => At(at) is >= 0 and var i ? signs[i].Sign.Tip(key()) : "";

    private static Rect2 Box(EdgeSign sign) => new((float)sign.Box.X, (float)sign.Box.Y, (float)sign.Box.Width, (float)sign.Box.Height);
    private int At(Vector2 at) { for (int i = 0; i < signs.Count; i++) if (Box(signs[i].Sign).HasPoint(at)) return i; return -1; }
    private void Hover(int now) { if (hovered == now) return; hovered = now; QueueRedraw(); }

    public override void _GuiInput(InputEvent input)
    {
        if (input is InputEventMouseMotion motion) Hover(At(motion.Position));
        else if (input is InputEventMouseButton { Pressed: true, ButtonIndex: MouseButton.Left } press && At(press.Position) is >= 0 and var i)
        {
            AcceptEvent(); go(signs[i].View, signs[i].Sign.Of.Select(one => one.Id).ToArray());
        }
    }

    public override void _Draw()
    {
        TokenSet t = tokens(); Font font = Face; int size = FaceSize;
        for (int i = 0; i < signs.Count; i++)
        {
            EdgeSign sign = signs[i].Sign; Rect2 box = Box(sign); float high = box.Size.Y, arrow = high * .28f; Vector2 middle = box.Position + new Vector2(high, high) / 2;
            DrawRect(box, t.C("window.background", .85f)); DrawRect(box, t.C(i == hovered ? "accent.strong" : "panel.border"), false, i == hovered ? 2 : 1);
            if (sign.Side is { } side)
            {
                Vector2 to = new Vector2((float)side.X, (float)side.Y) * arrow, across = new(-to.Y, to.X);
                DrawColoredPolygon([middle + to, middle - to * .7f + across * .8f, middle - to * .7f - across * .8f], t.C("strip.link"));
            }
            else DrawArc(middle, arrow * .7f, 0, Mathf.Tau, 24, t.C("strip.link"), 1.5f, true);
            Vector2 at = box.Position + new Vector2(high, (high + font.GetAscent(size) - font.GetDescent(size)) / 2);
            DrawString(font, at, NumberKeeper.Words(this, font, size, sign.Text, at.X), HorizontalAlignment.Left, -1, size, t.C("text.primary"));
        }
    }
}
