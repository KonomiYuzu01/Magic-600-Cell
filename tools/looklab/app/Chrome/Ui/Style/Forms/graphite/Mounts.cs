using System;
using System.Collections.Generic;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// What the parts of `graphite` sit in (GRAPHITE.3). The window is one block, which the layer below all parts draws in one picture; the views stand in a well
// of it, and each part that is read has a well of its own by the form of its name in style.json (PartGround). What is pressed stands on the block
// itself. Everything here is baked once for its size and drawn again only after a layout or a change of the style.
public static class GraphiteMounts
{
    public const string Layer = "block";
    public static void Into(StyleResolver styles)
    {
        styles.Makers["graphite.window"] = (_, form, look) => new GraphiteBlock(look, form);
        styles.Makers["graphite.seam"] = (part, form, look) => new GraphitePins(ControlRecipe.Read(part, form, look), look, true);
        styles.Makers["graphite.layout"] = (part, form, look) => new GraphitePins(ControlRecipe.Read(part, form, look), look, false);
        styles.Makers["graphite.view"] = (part, form, look) => new GraphiteView(ControlRecipe.Read(part, form, look));
        styles.Makers["graphite.bar"] = (part, form, look) => new GraphiteBar(part, form, look);
        StyleLayers.Makers[Layer] = () => new GraphiteLayer();
    }
}

// `window`: the block in one piece, with the light of the whole window on it.
public sealed class GraphiteBlock : IDrawnForm
{
    private readonly StyleLook look; private readonly string shader;
    // How dark the upper edge of a word is that is cut into it, and the same for every label of a theme.
    private readonly double cut;
    public void Engrave(Theme theme)
    {
        if (cut <= 0) return;
        theme.SetColor("font_shadow_color", "Label", new Color(0, 0, 0, (float)cut)); theme.SetConstant("shadow_offset_x", "Label", 0); theme.SetConstant("shadow_offset_y", "Label", -1); theme.SetConstant("shadow_outline_size", "Label", 0);
    }
    public GraphiteBlock(StyleLook look, StyleForm form)
    {
        string material = form.Material ?? GraphiteMounts.Layer; this.look = look; if (form.With is { } with && with.TryGetProperty("cut", out var dark)) cut = Math.Clamp(dark.GetDouble(), 0, 1);
        if (look.Material(material) is not { } says) throw new FormatException("there is no material " + material);
        shader = says.TryGetProperty("shader", out var file) ? file.GetString() ?? material : material;
    }
    public PartOutline Outline(PartSize size) => PartOutline.Box(size);
    public IReadOnlyList<PaneRect> Room(PartSize size) => new[] { new PaneRect(0, 0, size.Width, size.Height) };
    public PartPoint Point(string name, PartSize size) => new(size.Width / 2f, size.Height / 2f);
    public void Draw(CanvasItem on, in PartLook of)
    {
        if (of.Size.Width < 1 || of.Size.Height < 1) return;
        Rgb tone = look.Ink("ground.body"); BakedOn.Of(on, 0).Draw(new BakeWish(shader, of.Size.Width, of.Size.Height) { Scale = look.Tokens.DisplayScale, Flat = tone }.With("kind", 0).With("tone", tone).With("edge_ink", look.Ink("line.strong")));
    }
}

// `global`, `local` and the further view: a well round an opening. Nothing of it is over the opening but its four round corners, which are ground (K0).
public sealed class GraphiteView : IDrawnForm
{
    private const int Steps = 6;
    private readonly ControlRecipe recipe; private readonly BakedBox box; private readonly double corner;
    public GraphiteView(ControlRecipe recipe)
    {
        this.recipe = recipe; box = new BakedBox(recipe.Layers(ControlPiece.Body, PartStates.Rest).ToArray());
        corner = (recipe.Layers(ControlPiece.Body, PartStates.Rest)[^1](1000, 1000).Wish.Numbers.TryGetValue("corner", out double[]? by) ? by[0] : 0) * recipe.Scale;
    }

    public PartOutline Outline(PartSize size)
    {
        float by = (float)Math.Min(corner, Math.Min(size.Width, size.Height) / 2.0); if (by < 1) return PartOutline.Box(size);
        var at = new List<PartPoint>();
        foreach (var (x, y, from) in new[] { (by, by, 180), (size.Width - by, by, 270), (size.Width - by, size.Height - by, 0), (by, size.Height - by, 90) })
            for (int i = 0; i <= Steps; i++) { double turn = (from + 90.0 * i / Steps) * Math.PI / 180; at.Add(new PartPoint((float)(x + by * Math.Cos(turn)), (float)(y + by * Math.Sin(turn)))); }
        return new PartOutline(at);
    }
    public IReadOnlyList<PaneRect> Room(PartSize size) => new[] { new PaneRect(0, 0, size.Width, size.Height) };
    public PartPoint Point(string name, PartSize size) => new(size.Width / 2f, size.Height / 2f);
    public void Draw(CanvasItem on, in PartLook look) => Draw(on, new Rect2(0, 0, look.Size.Width, look.Size.Height));
    public void Draw(CanvasItem on, Rect2 at)
    {
        if (box.Show(on.GetCanvasItem(), at, on)) return;
        Rgb tone = recipe.Tone(ControlPiece.Body, PartStates.Rest); RenderingServer.CanvasItemAddRect(on.GetCanvasItem(), at, new Color((float)tone.R, (float)tone.G, (float)tone.B));
    }
}

// Pins in the block. `window.seam`: the cut between two parts with three of them in its middle; under the pointer they stand up, and both edges of a dragged one
// are lit. `window.layout`: where a part will land, one pin every 12 px; what has moved keeps the four at its corners, and a place that is refused is crossed.
public sealed class GraphitePins : IDrawnForm
{
    private const double Radius = 1.5, Pitch = 12, Near = 6;
    private readonly ControlRecipe recipe; private readonly StyleLook look; private readonly bool seam; private readonly Dictionary<PartStates, BakedBox> pins = new();
    public GraphitePins(ControlRecipe recipe, StyleLook look, bool seam) { this.recipe = recipe; this.look = look; this.seam = seam; }
    public PartOutline Outline(PartSize size) => PartOutline.Box(size);
    public IReadOnlyList<PaneRect> Room(PartSize size) => new[] { new PaneRect(0, 0, size.Width, size.Height) };
    public PartPoint Point(string name, PartSize size) => new(size.Width / 2f, size.Height / 2f);

    // Where the middles of the pins are.
    public IReadOnlyList<PartPoint> At(PartSize size, PartStates states)
    {
        double scale = look.Tokens.DisplayScale; float w = size.Width, h = size.Height;
        if (seam) { float step = (float)(Near * scale); bool tall = h >= w; return new[] { -step, 0, step }.Select(by => tall ? new PartPoint(w / 2, h / 2 + by) : new PartPoint(w / 2 + by, h / 2)).ToArray(); }
        float edge = (float)(2 * Radius * scale), right = Math.Max(edge, w - edge), foot = Math.Max(edge, h - edge); var all = new List<PartPoint> { new(edge, edge), new(right, edge), new(right, foot), new(edge, foot) };
        if ((states & PartStates.Chosen) != 0) return all;
        int across = Math.Max(1, (int)Math.Round((right - edge) / (Pitch * scale))), down = Math.Max(1, (int)Math.Round((foot - edge) / (Pitch * scale)));
        for (int i = 1; i < across; i++) { float x = edge + (right - edge) * i / across; all.Add(new PartPoint(x, edge)); all.Add(new PartPoint(x, foot)); }
        for (int i = 1; i < down; i++) { float y = edge + (foot - edge) * i / down; all.Add(new PartPoint(edge, y)); all.Add(new PartPoint(right, y)); }
        return all;
    }

    public void Draw(CanvasItem on, in PartLook of)
    {
        float scale = (float)look.Tokens.DisplayScale, w = of.Size.Width, h = of.Size.Height, r = (float)(Radius * scale); if (w < 1 || h < 1) return;
        PartStates states = of.States; Rgb tone = recipe.Tone(ControlPiece.Body, states); Color ink = ChromeBody.Engine(tone);
        if (seam)
        {
            bool tall = h >= w, held = (states & PartStates.Pressed) != 0; float middle = (tall ? w : h) / 2;
            void line(float at, float wide, Color with) => on.DrawLine(tall ? new Vector2(at, 0) : new Vector2(0, at), tall ? new Vector2(at, h) : new Vector2(w, at), with, wide);
            line(middle - .5f, 1, new Color(.090f, .094f, .102f, .62f)); line(middle + .5f, 1, new Color(1, 1, 1, .13f)); if (held) { line(1, 1.2f * scale, ink); line((tall ? w : h) - 1, 1.2f * scale, ink); }
        }
        else if ((states & PartStates.Wrong) != 0) { on.DrawLine(Vector2.Zero, new Vector2(w, h), ink with { A = .7f }, 2, true); on.DrawLine(new Vector2(w, 0), new Vector2(0, h), ink with { A = .7f }, 2, true); }
        if (!pins.TryGetValue(states, out BakedBox? box)) pins[states] = box = new BakedBox(recipe.Layers(ControlPiece.Body, states).ToArray());
        foreach (PartPoint at in At(of.Size, states)) { var place = new Rect2(at.X - r, at.Y - r, 2 * r, 2 * r); if (!box.Show(on.GetCanvasItem(), place, on)) on.DrawCircle(new Vector2(at.X, at.Y), r, ink); }
    }
}

// The ground below all parts. It asks for a drawing only when the places or the look are others, so at rest it asks for none.
public sealed partial class GraphiteLayer : Control, IRingedLayer
{
    private Places? places; private IPartStyle? by; private IReadOnlyList<PaneRect> wells = Array.Empty<PaneRect>();
    // The ring of the keyboard, until the pins of G3b light round the view: one line beside the opening, as the recipe of every ring has it. Another view begins as near
    // as the line is wide, so it lies no further out.
    private readonly Control ring = new() { Name = "ViewRing", MouseFilter = MouseFilterEnum.Ignore, Visible = false };
    public GraphiteLayer() { Name = "GraphiteBlock"; MouseFilter = MouseFilterEnum.Ignore; AddChild(ring); ring.Draw += DrawRing; }
    public Rect2? RingAt => ring.Visible ? ring.GetGlobalRect() : null;
    public Color RingInk => PartStyles.Now is StyleLook look ? ChromeBody.Engine(look.Ink("accent.line")) : default;
    private static float RingWide => PartStyles.Now is StyleLook look ? look.Tokens.Px("focus.width") : 2;
    public void Ring(PaneRect? view)
    {
        ring.Visible = view != null; if (view is not { } at) return;
        var place = new Rect2(at.X, at.Y, at.Width, at.Height).Grow(RingWide); if (ring.GetRect() != place) (ring.Position, ring.Size) = (place.Position, place.Size); ring.QueueRedraw();
    }
    private void DrawRing()
    {
        if (!PartStyles.Stands || PartStyles.Now.Form(Parts.Global) is not GraphiteView view) return; float wide = RingWide;
        Vector2[] line = view.Outline(new PartSize((int)(ring.Size.X - wide), (int)(ring.Size.Y - wide))).Corners.Select(point => new Vector2(point.X + wide / 2, point.Y + wide / 2)).ToArray(); ring.DrawPolyline(line.Append(line[0]).ToArray(), RingInk, wide, true);
    }
    public Control Body => this;
    public bool Plays => false;
    // Nothing of it plays yet.
    public event Action? Changed { add { } remove { } }
    public int Drawn { get; private set; }
    public IReadOnlyList<PaneRect> Wells => wells;

    public void Laid(Places now)
    {
        IReadOnlyList<PaneRect> next = BlockGround.Wells(now); bool same = ReferenceEquals(by, PartStyles.Now) && places?.Window == now.Window && wells.SequenceEqual(next);
        places = now; by = PartStyles.Now; wells = next; if (!same) QueueRedraw();
    }
    public void Happened(in SolveEvent of, Play play) { }

    public override void _Draw()
    {
        Drawn++; if (!PartStyles.Stands || PartStyles.Now is not StyleLook look) return;
        (look.Form("window") as IDrawnForm)?.Draw(this, new PartLook(new PartSize((int)Math.Ceiling(Size.X), (int)Math.Ceiling(Size.Y)), PartStates.Rest, Array.Empty<double>(), 0));
        if (look.Form(Parts.Global) is GraphiteView view) foreach (PaneRect well in wells) view.Draw(this, new Rect2(well.X, well.Y, well.Width, well.Height));
    }
}
