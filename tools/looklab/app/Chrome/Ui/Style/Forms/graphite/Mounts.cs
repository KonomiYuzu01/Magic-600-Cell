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
        styles.Makers["graphite.window"] = (_, form, look) => new GraphiteBlock(look, form.Material ?? Layer);
        styles.Makers["graphite.view"] = (part, form, look) => new GraphiteView(ControlRecipe.Read(part, form, look));
        StyleLayers.Makers[Layer] = () => new GraphiteLayer();
    }
}

// `window`: the block in one piece, with the light of the whole window on it.
public sealed class GraphiteBlock : IDrawnForm
{
    private readonly StyleLook look; private readonly string shader;
    public GraphiteBlock(StyleLook look, string material)
    {
        this.look = look; if (look.Material(material) is not { } says) throw new FormatException("there is no material " + material);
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

// The ground below all parts. It asks for a drawing only when the places or the look are others, so at rest it asks for none.
public sealed partial class GraphiteLayer : Control, IDrawnLayer
{
    private Places? places; private IPartStyle? by; private IReadOnlyList<PaneRect> wells = Array.Empty<PaneRect>();
    public GraphiteLayer() { Name = "GraphiteBlock"; MouseFilter = MouseFilterEnum.Ignore; }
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
