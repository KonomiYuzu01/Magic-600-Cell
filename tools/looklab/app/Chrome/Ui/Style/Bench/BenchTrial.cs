using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using Godot;

namespace Magic600.Chrome;

// A style that is in no folder, for the bench alone: plain's inks, and for every part a form from the two materials that all styles share (row S2). What it costs is
// the least that a style of pictures costs, and the bench has something to draw before the first style is there.
public static class BenchTrial
{
    public const string Id = "trial";
    private const string Nine = "bench.nine", Whole = "bench.whole";

    // A resolver that has the trial beside the styles of the folder.
    public static StyleResolver Styles(string design, DesignSystem system, IReadOnlyList<ThemeFamily> themes, MotionTable motions, BenchParts parts)
    {
        string read = Text(themes, parts); var styles = new StyleResolver(design, system, themes, motions) { Open = path => path == Id + "/style.json" ? read : System.IO.Path.Combine(design, "styles", path) is var at && System.IO.File.Exists(at) ? System.IO.File.ReadAllText(at) : null };
        Controls.Into(styles); styles.Makers[Nine] = (_, _, look) => new Form(look, false); styles.Makers[Whole] = (_, _, look) => new Form(look, true); return styles;
    }

    private static string Text(IReadOnlyList<ThemeFamily> themes, BenchParts parts) => JsonSerializer.Serialize(new Dictionary<string, object>
    {
        ["format"] = "magic600-style", ["version"] = 1, ["id"] = Id, ["family"] = themes.Select(theme => theme.Id).ToArray(), ["scheme"] = themes.Select(theme => theme.Scheme).ToArray(),
        // A control is a nine-slice. What stands alone in its seat has a picture of its own size, with a grain.
        ["forms"] = parts.All.Where(part => part.Kind is "part" or "element").ToDictionary(part => part.Id, part => new { kind = "nine", make = part.Kind == "part" || part.Id == "el.mount" ? Whole : Nine }),
        ["moves"] = new Dictionary<string, object> { ["control.hover"] = new { calm = 90, full = 120 }, ["control.press"] = new { calm = 60, full = 80 }, ["mount.open"] = new { calm = 140, full = 420 }, ["part.grow"] = new { calm = 140, full = 420 } },
    });

    private sealed class Form : IDrawnForm
    {
        private readonly StyleLook look; private readonly bool whole;
        public Form(StyleLook look, bool whole) { this.look = look; this.whole = whole; }
        public PartOutline Outline(PartSize size) => PartOutline.Box(size);
        private int Inset(PartSize size) => Math.Min((int)look.Size("inset"), Math.Min(size.Width, size.Height) / 4);
        public IReadOnlyList<PaneRect> Room(PartSize size) => Inset(size) is var by ? new[] { new PaneRect(by, by, size.Width - 2 * by, size.Height - 2 * by) } : Array.Empty<PaneRect>();
        public PartPoint Point(string name, PartSize size) => new(size.Width / 2f, size.Height / 2f);

        public void Draw(CanvasItem on, in PartLook at)
        {
            PartStates states = at.States; bool has(PartStates one) => (states & one) != 0; double scale = look.Tokens.DisplayScale, w = at.Size.Width, h = at.Size.Height; Rgb tone = look.Ink(whole ? "ground.read" : has(PartStates.Hover) ? "ground.raised" : "ground.control"); Rid item = on.GetCanvasItem();
            // A shadow, unless it lies flat or is pressed down.
            if (!has(PartStates.Disabled | PartStates.Pressed)) { var (shade, far) = BakeForms.Shade(w, h, whole ? 6 : 2.5, 3, new Rgb(0, 0, 0), .4, scale); BakedOn.Of(on, 0).Draw(item, shade, new Rect2(-far.Left, -far.Top, shade.Width, shade.Height)); } else BakedOn.Of(on, 0).Ask(null);
            BakeWish body = BakeForms.Edge(w, h, 3, 2, tone, states, scale).Wish.With("rise", has(PartStates.Disabled) ? .1 : .6);
            if (has(PartStates.Chosen | PartStates.Focus | PartStates.Wrong)) body = body.With("line", has(PartStates.Focus) ? 2 : 1).With("line_ink", look.Ink(has(PartStates.Wrong) ? "severity.error" : has(PartStates.Focus) ? "accent.line" : "mark.selected")).With("corner_kind", has(PartStates.Wrong) ? 1 : 0);
            BakedOn.Of(on, 1).Draw(item, whole ? body.With("grain", .5) with { Nine = null } : body, new Rect2(0, 0, body.Width, body.Height));
            // The value as a line at the foot, longer with it, so that something is drawn anew while it moves. A dot for what waits, two for a lock.
            if (at.Values.Count > 0) RenderingServer.CanvasItemAddRect(item, new Rect2(3, (float)h - 4, (float)((w - 6) * at.Values[0]), 2), ChromeBody.Engine(look.Ink("accent.line")));
            for (int i = 0, dots = has(PartStates.Busy) ? 3 : has(PartStates.Locked) ? 2 : has(PartStates.Waiting) ? 1 : 0; i < dots; i++) RenderingServer.CanvasItemAddCircle(item, new Vector2((float)w - 6 - i * 6, 6), 2, ChromeBody.Engine(look.Ink("state.lamp")));
        }
    }
}
