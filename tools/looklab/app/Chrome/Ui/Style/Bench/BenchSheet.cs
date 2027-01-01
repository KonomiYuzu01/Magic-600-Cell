using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using Godot;

namespace Magic600.Chrome;

// A part on the bench, in one state and one size, in the style that the window has (PartStyles.Now). A form that draws itself is asked exactly as the
// window asks it: when its size, a state or a value is another one, and never at rest. Every other form is today's control (BenchToday).
public sealed partial class BenchCell : Control
{
    private readonly BenchPart part; private readonly TokenSet tokens; private readonly double[] values = new double[1]; private PartStates states; private double since; private Control? today; private bool dressed;
    public int Drawn { get; private set; }
    public bool DrawsItself { get; private set; }

    public BenchCell(BenchPart part, TokenSet tokens, PartSize size, PartStates states)
    {
        this.part = part; this.tokens = tokens; this.states = states; values[0] = .4; MouseFilter = MouseFilterEnum.Ignore; Name = "Bench" + part.Id.Replace('.', '_') + states; Size = new Vector2(size.Width, size.Height);
        DrawsItself = PartStyles.Now.Form(part.Id) is IDrawnForm; if (DrawsItself) return;
        today = BenchToday.Of(part, tokens); today.MouseFilter = MouseFilterEnum.Ignore; today.FocusMode = FocusModeEnum.None; ClipContents = true; AddChild(today);
    }

    public override void _Ready() { Fit(); Dress(); }
    private void Fit() { if (today == null) return; today.Position = Vector2.Zero; today.Size = Size; }
    private void Dress() { if (today != null) BenchToday.Dress(today, states); dressed = true; }

    // What moves: the part's size, its states, a value of its own and the time since its state changed.
    public void Show(PartSize size, PartStates on, double value, double time)
    {
        var at = new Vector2(size.Width, size.Height); if (at == Size && on == states && value == values[0] && time == since) return;
        if (at != Size) { Size = at; Fit(); }
        bool other = on != states; states = on; values[0] = value; since = time; if (today != null) { if (other && dressed) Dress(); if (today is Slider or ProgressBar) ((Godot.Range)today).Value = value * 100; } else QueueRedraw();
    }

    public override void _Draw()
    {
        Drawn++; IPartStyle style = PartStyles.Now; var size = new PartSize((int)Size.X, (int)Size.Y); if (style.Form(part.Id) is not IDrawnForm form) return;
        form.Draw(this, new PartLook(size, states, values, since)); Metrics metrics = style.Of(part.Id); IReadOnlyList<PaneRect> room = form.Room(size); if (room.Count == 0 || part.Words.Count == 0) return;
        // The words in the place that the form leaves free, one below the other, or in its middle when there is one.
        Rgb ink = style.Ink(part.Id, (states & PartStates.Disabled) != 0 ? "ink.off" : "ink.primary"), dim = style.Ink(part.Id, (states & PartStates.Disabled) != 0 ? "ink.off" : "ink.secondary"); float y = room[0].Y; string say = part.Name.Split(',')[0];
        foreach (TextRole role in part.Words)
        {
            TextLook look = metrics.Type[role]; Font font = ChromeTheme.Face(tokens, look.Face, look.Weight >= 600); int px = (int)look.Size; float line = font.GetHeight(px); if (part.Words.Count == 1) y += Math.Max(0, (room[0].Height - line) / 2); if (y + line > room[0].Y + room[0].Height + 1) break;
            DrawString(font, new Vector2(room[0].X, y + font.GetAscent(px)), NumberKeeper.Words(this, font, px, Say(role, say), room[0].X, room[0].Width), part.Words.Count == 1 ? HorizontalAlignment.Center : HorizontalAlignment.Left, room[0].Width, px, ChromeBody.Engine(role is TextRole.Hint or TextRole.Label && part.Words.Count > 1 ? dim : ink), TextServer.JustificationFlag.None); y += line + metrics.Gap;
        }
    }

    public static string Say(TextRole role, string name) => role switch { TextRole.Title or TextRole.Heading => name, TextRole.Value => "Cell 117, place 4", TextRole.Number => "259,800", TextRole.Hint => "a hint below", TextRole.Body => "Words that are read", TextRole.Code => "let a = turn(3)", _ => "Label" };
}

// A sheet of one part's page: the ground of the window, a head, the states with their words, and the passed drawing at the right.
public sealed partial class BenchBoard : Control
{
    private readonly BenchPart part; private readonly TokenSet tokens; private readonly double scale; private readonly BenchSheet sheet; private readonly Texture2D? drawing; private readonly BenchDrawing? of;
    public IReadOnlyList<BenchCell> Cells { get; }

    public BenchBoard(BenchPart part, TokenSet tokens, double scale, BenchSheet sheet, Texture2D? drawing, BenchDrawing? of)
    {
        this.part = part; this.tokens = tokens; this.scale = scale; this.sheet = sheet; this.drawing = drawing; this.of = of; Size = new Vector2(sheet.Width, sheet.Height); CustomMinimumSize = Size; Theme = ChromeTheme.Build(tokens); MouseFilter = MouseFilterEnum.Ignore;
        IReadOnlyList<PartSize> sizes = part.Sizes(scale); var cells = new List<BenchCell>();
        foreach (BenchPlace place in sheet.Cells) { var cell = new BenchCell(part, tokens, sizes[place.Size], place.State) { Position = new Vector2(place.At.X, place.At.Y) }; AddChild(cell); cells.Add(cell); }
        Cells = cells;
    }

    public override void _Draw()
    {
        IPartStyle style = PartStyles.Now; Font font = ChromeTheme.Face(tokens, "ui"); Color ink = ChromeBody.Engine(style.Ink(Parts.Bar, "ink.primary")), dim = ChromeBody.Engine(style.Ink(Parts.Bar, "ink.secondary"));
        DrawRect(new Rect2(Vector2.Zero, Size), ChromeBody.Engine(style.Ink(Parts.Bar, "ground.body")));
        void Write(float x, float y, string text, int px, Color with) => DrawString(font, new Vector2(x, y), NumberKeeper.Words(this, font, px, text, x), HorizontalAlignment.Left, -1, px, with);
        Write(BenchPage.Gap, 26, FormattableString.Invariant($"{part.Id}   {part.Name}   {style.Name}, {tokens.Theme.Id}, text {scale}"), 18, ink);
        string never = string.Join(", ", part.Never.Select(one => one.ToString().ToLowerInvariant())); bool own = style.Form(part.Id) is IDrawnForm;
        Write(BenchPage.Gap, 48, (own ? "drawn by the style's form" : $"today: {part.Today}") + (never.Length > 0 ? $"; takes no {never}" : ""), 13, dim);
        foreach (BenchPlace place in sheet.Cells) Write(place.At.X, place.At.Y - 5, place.State.ToString().ToLowerInvariant(), 12, dim);
        if (sheet.Drawing is not { } at || drawing == null) return;
        Rect2 from = of?.At is { } place1 ? new Rect2(place1.X, place1.Y, place1.Width, place1.Height) : new Rect2(Vector2.Zero, drawing.GetSize());
        Write(at.X, at.Y - 5, $"the drawing of {of!.Of}, in {of.Sheet}", 12, dim); DrawTextureRectRegion(drawing, new Rect2(at.X, at.Y, at.Width, at.Height), from);
    }
}

// Every box that the theme has, by its type and name: what a change of the theme's boxes changes is seen here, whether or not a part on the bench uses it.
public sealed partial class BenchBoxes : Control
{
    private const int Across = 236, Down = 62; private readonly List<(string Type, string Name)> boxes = new(); private readonly TokenSet tokens; private int columns;
    public int Count => boxes.Count;

    public BenchBoxes(TokenSet tokens)
    {
        this.tokens = tokens; Theme = ChromeTheme.Build(tokens); foreach (string type in Theme.GetStyleboxTypeList().OrderBy(one => one, StringComparer.Ordinal)) foreach (string name in Theme.GetStyleboxList(type).OrderBy(one => one, StringComparer.Ordinal)) boxes.Add((type, name));
        columns = BenchPage.Wide / Across; Size = new Vector2(columns * Across + BenchPage.Gap, 40 + (boxes.Count + columns - 1) / columns * Down);
    }

    public override void _Draw()
    {
        Font font = ChromeTheme.Face(tokens, "ui"); DrawRect(new Rect2(Vector2.Zero, Size), tokens.C("window.background")); string head = string.Create(CultureInfo.InvariantCulture, $"The {boxes.Count} boxes of the theme, {tokens.Theme.Id}, text {tokens.DisplayScale}"); DrawString(font, new Vector2(BenchPage.Gap, 26), NumberKeeper.Words(this, font, 18, head, BenchPage.Gap), HorizontalAlignment.Left, -1, 18, tokens.C("text"));
        for (int i = 0; i < boxes.Count; i++)
        {
            var at = new Vector2(BenchPage.Gap + i % columns * Across, 40 + i / columns * Down); StyleBox box = Theme.GetStylebox(boxes[i].Name, boxes[i].Type);
            DrawString(font, at + new Vector2(0, 12), NumberKeeper.Words(this, font, 11, $"{boxes[i].Type} {boxes[i].Name}", at.X, Across - 8), HorizontalAlignment.Left, Across - 8, 11, tokens.C("text.dim")); DrawStyleBox(box, new Rect2(at + new Vector2(2, 20), new Vector2(150, 32))); DrawStyleBox(box, new Rect2(at + new Vector2(168, 24), new Vector2(24, 24)));
        }
    }
}
