using System;
using System.Collections.Generic;
using System.Linq;

namespace Magic600.Chrome;

// How a part asks for its look (docs/progress/1.0/k2-style-format.md, section 2). It writes no colour, margin, corner, face or time of its
// own. Everything here is without Godot: the form that draws itself is an IDrawnForm (Ui/PartControl.cs).

// A place in a part, in its own pixels.
public readonly record struct PartPoint(float X, float Y);

// A closed line round a part or a view, corner by corner. What lies outside a view's outline is ground, and a press there is none on the view.
public sealed record PartOutline(IReadOnlyList<PartPoint> Corners)
{
    public static PartOutline Box(PartSize size) => new(new PartPoint[] { new(0, 0), new(size.Width, 0), new(size.Width, size.Height), new(0, size.Height) });
    public bool Contains(float x, float y)
    {
        bool inside = false;
        for (int i = 0, j = Corners.Count - 1; i < Corners.Count; j = i++)
        {
            PartPoint a = Corners[i], b = Corners[j];
            if (a.Y > y != b.Y > y && x < (b.X - a.X) * (y - a.Y) / (b.Y - a.Y) + a.X) inside = !inside;
        }
        return inside;
    }

    public bool IsBox(PartSize size) => Corners.Count == 4 && Corners.All(at => (at.X == 0 || at.X == size.Width) && (at.Y == 0 || at.Y == size.Height)) && Corners.Distinct().Count() == 4;

    // The ground beside the outline within its box: every pixel whose middle lies outside, each once, in as few boxes as rows that differ.
    public IReadOnlyList<PaneRect> Outside(PartSize size)
    {
        if (IsBox(size)) return Array.Empty<PaneRect>();
        var ground = new List<PaneRect>(); var above = new List<(int From, int To)>(); int since = 0;
        for (int y = 0; y <= size.Height; y++)
        {
            var row = new List<(int From, int To)>();
            if (y < size.Height)
            {
                float at = y + .5f; var cuts = new List<float>();
                for (int i = 0, j = Corners.Count - 1; i < Corners.Count; j = i++)
                {
                    PartPoint a = Corners[i], b = Corners[j];
                    if (a.Y > at != b.Y > at) cuts.Add((b.X - a.X) * (at - a.Y) / (b.Y - a.Y) + a.X);
                }
                cuts.Sort(); int x = 0;
                for (int i = 0; i + 1 < cuts.Count; i += 2)
                {
                    int from = Math.Clamp((int)Math.Ceiling(cuts[i] - .5f), 0, size.Width), to = Math.Clamp((int)Math.Ceiling(cuts[i + 1] - .5f), 0, size.Width);
                    if (to <= from) continue;
                    if (from > x) row.Add((x, from));
                    x = to;
                }
                if (x < size.Width) row.Add((x, size.Width));
            }
            if (y > 0 && y < size.Height && row.SequenceEqual(above)) continue;
            foreach (var (from, to) in above) ground.Add(new PaneRect(from, since, to - from, y - since));
            (above, since) = (row, y);
        }
        return ground;
    }
}

// Several hold at once. The part says which, the form says how they look, and none shows by colour alone.
[Flags] public enum PartStates { Rest = 0, Hover = 1, Pressed = 2, Chosen = 4, Focus = 8, Disabled = 16, Waiting = 32, Wrong = 64, Locked = 128, Busy = 256 }

// What a form draws: the size, the states, the part's own values from 0 to 1, and the seconds since the last change of a state.
public readonly record struct PartLook(PartSize Size, PartStates States, IReadOnlyList<double> Values, double Since);

public interface IPartForm
{
    PartOutline Outline(PartSize size);
    // The free places inside, for what the part holds.
    IReadOnlyList<PaneRect> Room(PartSize size);
    // A named point (Parts.All has the names of each part), or the middle for a name that the form does not know.
    PartPoint Point(string name, PartSize size);
}

public enum TextRole { Title, Heading, Label, Value, Number, Hint, Body, Code }
// Face is a type role of the design system ("ui", "content", "code"), Size is in pixels at the display's scale.
public sealed record TextLook(string Face, double Size, int Weight, bool Tabular);

public sealed record Metrics(PartSize Least, PartSize Wants, int Inset, int Gap, IReadOnlyDictionary<TextRole, TextLook> Type);

// A move by its name: its time for the scene that is on, its ease as a cubic Bezier, and what stands there without motion.
public sealed record Move(string Name, int Ms, IReadOnlyList<double> Ease, string Still);

// A play: what happens in the layers after an event. Each cue has its time after the event, a part, a named point, a move and a length.
public sealed record PlayCue(int At, string Part, string Point, string Move, int Ms)
{
    // Only with one of these events; with none named, always.
    public IReadOnlyList<SolveKind> For { get; init; } = Array.Empty<SolveKind>();
    // The end of a solve has two steps, the second after the first; At counts from the start of its own.
    public int Step { get; init; } = 1;
    // Where it goes, for what travels from one place to another.
    public PlayPlace? To { get; init; }
    public PlaySpread? Spread { get; init; }
    public PlayRepeat? Repeat { get; init; }
    // Particles and spray.
    public bool Burst { get; init; }
}
public sealed record Play(string Name, IReadOnlyList<PlayCue> Cues)
{
    public static readonly Play None = new("", Array.Empty<PlayCue>());
    // A move whose time passes before it begins.
    public string? After { get; init; }
}

public interface IPartStyle
{
    string Name { get; }
    // A part by its id, or a detail or control by its dotted id: "steps", "steps.setup", "el.button.main".
    IPartForm Form(string part);
    Metrics Of(string part);
    // role: a row of the colour table (docs/architecture/1.0/design/colour-meanings.md), such as "ink.primary" and "mark.target".
    Rgb Ink(string part, string role);
    Move Move(string name);
    Play Play(in SolveEvent of);
}

// One layer below all parts and one above them. It takes no press, hides no value, and leaves the openings of the views free; the upper
// one may cross an opening while a play runs.
public interface IStyleLayer
{
    void Laid(Places places);
    void Happened(in SolveEvent of, Play play);
}

// One opening of the core, as the table of panes has it (the shell's ViewSeats). At is in the window's pixels, Outline in the opening's own;
// Flags and StyleSlot are the core's.
public interface IViewSeat
{
    ulong View { get; }
    PaneRect At { get; }
    PartOutline Outline { get; }
    uint Flags { get; }
    uint StyleSlot { get; }
}

// The style that the window has now, which is the one place where a part asks for its look. A part reads Now when it draws and keeps
// nothing of it over a change. The window sets it, in its own thread, before it shows its first part.
public static class PartStyles
{
    private static IPartStyle? chosen, safe;
    public static IPartStyle Now => safe ?? chosen ?? throw new InvalidOperationException("no style stands yet");
    public static bool Stands => (safe ?? chosen) != null;
    // The style that is chosen, which is not the one that stands in safe mode.
    public static IPartStyle? Chosen => chosen;
    // Another style, theme, scale or scene: every form, ink and size may be another one.
    public static event Action? Changed;
    public static void Put(IPartStyle style) { if (ReferenceEquals(style, chosen)) return; chosen = style; if (safe == null) Safe.Raise(Changed); }
    // Safe mode: every part asks this one, whatever is chosen meanwhile, until it ends with null.
    public static void Guard(IPartStyle? plain) { if (ReferenceEquals(plain, safe)) return; safe = plain; if (Stands) Safe.Raise(Changed); }
    // `plain` in the tokens of the window. The host may set who makes it, before the window's frame stands; whoever does names it PlainStyle.Id.
    public static Func<TokenSet, MotionTable?, IPartStyle> Plain { get; set; } = (tokens, motions) => new PlainStyle(tokens, motions);
    public static bool IsPlain(IPartStyle style) => style.Name == PlainStyle.Id;
}

// The look from before the styles, which every style falls back to: the tokens of the theme that is on. It has no plays and no layers.
public sealed class PlainStyle : IPartStyle
{
    public const string Id = "plain";
    private readonly TokenSet tokens; private readonly MotionTable? motions;
    private readonly IReadOnlyDictionary<TextRole, TextLook> type; private readonly HashSet<string> missing = new(StringComparer.Ordinal);
    public PlainStyle(TokenSet tokens, MotionTable? motions)
    {
        this.tokens = tokens; this.motions = motions;
        TextLook look(string face, string step, int weight = 400, bool tabular = false) => new(face, tokens.TypeSize(face, step), weight, tabular);
        type = new Dictionary<TextRole, TextLook>
        {
            [TextRole.Title] = look("ui", "title", 600), [TextRole.Heading] = look("ui", "heading", 600), [TextRole.Label] = look("ui", "small"), [TextRole.Value] = look("ui", "body"),
            [TextRole.Number] = look("ui", "body", tabular: true), [TextRole.Hint] = look("ui", "micro"), [TextRole.Body] = look("content", "body"), [TextRole.Code] = look("code", "body"),
        };
    }
    public string Name => Id;

    // The rows of the colour table and the token that each has today. `*`: today nothing is drawn with that meaning, and it stands in plain ink.
    private static readonly IReadOnlyDictionary<string, string> Today = new Dictionary<string, string>(StringComparer.Ordinal)
    {
        ["ground.body"] = "surface.window", ["ground.read"] = "surface.panel", ["ground.field"] = "surface.sunken", ["ground.control"] = "surface.control", ["ground.raised"] = "surface.raised", ["ground.icon"] = "surface.control",
        ["ground.exposed"] = "material.exposed_face", ["ground.exposed_tinted"] = "material.exposed_face.tinted", ["ground.cap_blocked"] = "pattern.cap.blocked", ["ground.cap_closed"] = "pattern.cap.closed",
        ["line.region"] = "border.subtle", ["line.strong"] = "border.strong", ["line.grid"] = "grid.line",
        ["ink.primary"] = "text.primary", ["ink.secondary"] = "text.secondary", ["ink.sign"] = "strip.cell.target_frame", ["ink.off"] = "text.disabled",
        ["accent.line"] = "accent.strong", ["accent.fill"] = "accent.base", ["accent.text"] = "accent.text",
        ["mark.selected"] = "state.selected", ["mark.hovered"] = "*", ["mark.target"] = "strip.cell.target", ["mark.wanted"] = "strip.cell.wanted", ["mark.buffer_a"] = "strip.cell.buffer_a", ["mark.buffer_b"] = "strip.cell.buffer_b",
        ["mark.occupant"] = "strip.cell.occupant", ["mark.protected"] = "state.protected", ["mark.filtered_out"] = "*",
        ["state.committed"] = "state.committed", ["state.preview"] = "state.preview", ["state.pending"] = "state.pending", ["state.stale"] = "state.stale", ["state.invalid"] = "state.invalid",
        ["severity.error"] = "severity.error", ["severity.warning"] = "severity.warning", ["severity.info"] = "severity.info", ["severity.ok"] = "severity.ok",
        ["state.lamp"] = "lamp.active", ["state.goal_unmet"] = "commit.goal.unmet", ["state.budget"] = "slot.tool.budget_stopped", ["state.route_draft"] = "mark.route.draft",
        ["state.check_net"] = "chip.check_mode.net", ["state.check_strict"] = "chip.check_mode.strict", ["state.key_twist"] = "keymap.key.twist", ["state.practice"] = "mark.practice",
        ["state.jumble"] = "mark.jumble", ["state.script_frame"] = "script.frame",
        ["orbit.residual"] = "strip.cell.residual", ["orbit.permitted"] = "rail.status.permitted_residual", ["orbit.cap_at_floor"] = "pattern.cap.at_floor", ["orbit.cap_above_floor"] = "pattern.cap.above_floor",
        ["orbit.cut_inside"] = "pattern.cut.inside_only", ["orbit.cut_outside"] = "pattern.cut.outside_only",
        ["class.1"] = "tint.jumble.contact_class.1", ["class.2"] = "tint.jumble.contact_class.2", ["class.3"] = "tint.jumble.contact_class.3", ["class.4"] = "tint.jumble.contact_class.4",
        ["class.5"] = "tint.jumble.contact_class.5", ["class.6"] = "tint.jumble.contact_class.6", ["class.overflow"] = "tint.jumble.contact_class.overflow",
        ["height.2"] = "tint.jumble.height.2", ["height.4"] = "tint.jumble.height.4", ["height.6"] = "tint.jumble.height.6", ["height.above"] = "tint.jumble.height.above", ["jumble.trace"] = "*", ["jumble.off_lattice"] = "*",
        ["kind.history"] = "*", ["kind.library"] = "*", ["kind.script"] = "*", ["kind.look"] = "*", ["kind.preview"] = "*", ["kind.protect"] = "*",
        ["tile.1"] = "tile.1", ["tile.2"] = "tile.2", ["tile.3"] = "tile.3", ["tile.4"] = "tile.4",
        ["word.keyword"] = "syntax.keyword", ["word.object"] = "syntax.reference", ["word.action"] = "*", ["word.type"] = "syntax.type", ["word.value"] = "syntax.number", ["word.name"] = "syntax.identifier",
        ["word.operator"] = "syntax.operator", ["word.comment"] = "syntax.comment",
        ["chart.1"] = "*", ["chart.2"] = "*", ["chart.3"] = "*", ["chart.4"] = "*", ["chart.5"] = "*", ["chart.6"] = "*", ["time.early"] = "*", ["time.late"] = "*", ["compare.before"] = "*", ["compare.after"] = "*",
    };

    // The times that the motion table does not have. Today nothing moves there.
    public static readonly IReadOnlyList<string> NotYet = Array.AsReadOnly(new[]
    {
        "control.hover", "control.press", "control.refuse", "tab.change", "mount.open", "room.change", "part.grow", "light.pass", "stop.turn", "shadow.show", "shadow.keep", "shadow.drop",
        "goal.name", "branch.open", "branch.take", "branch.drop", "layer.touch", "stencil.stop", "timeline.scroll", "play.run",
    });

    public IPartForm Form(string part) => new PlainForm(part.Split('.')[0], Missing);

    public Metrics Of(string part)
    {
        // A detail has no size of its own: it is as large as its words.
        PartKind? kind = Parts.Of(part);
        PartSize scaled(PartSize size) => new((int)Math.Ceiling(size.Width * tokens.DisplayScale), (int)Math.Ceiling(size.Height * tokens.DisplayScale));
        return new Metrics(scaled(kind?.Least ?? default), scaled(kind?.Wants ?? default), (int)tokens.Size("space.2"), (int)tokens.Size("space.1"), type);
    }

    // The colours of the puzzle are in no style: a part that asks for one gets the loud colour of a missing name, and it is reported once.
    public Rgb Ink(string part, string role) => Today.TryGetValue(role, out string? token) ? tokens.Colour(token == "*" ? "text.secondary" : token) : tokens.Colour(role);

    public Move Move(string name)
    {
        if (motions?.Entries.FirstOrDefault(entry => entry.Id == name) is { } entry)
        {
            var (seconds, curve) = motions.Resolve(name, tokens.System, tokens.ReducedMotion);
            return new Move(name, (int)Math.Round(seconds * 1000), curve, entry.Static);
        }
        if (motions != null && !NotYet.Contains(name)) Missing("move " + name);
        return new Move(name, 0, tokens.System.Curves["linear"], "");
    }

    public Play Play(in SolveEvent of) => Chrome.Play.None;

    private void Missing(string what) { if (missing.Add(what)) Safe.Report("the style plain has no " + what); }

    // A box, as the theme draws it. The parts of today place their own controls, so it knows the middle and the edges and nothing between.
    private sealed class PlainForm : IPartForm
    {
        private readonly string part; private readonly Action<string> missing;
        public PlainForm(string part, Action<string> missing) { this.part = part; this.missing = missing; }
        public PartOutline Outline(PartSize size) => PartOutline.Box(size);
        public IReadOnlyList<PaneRect> Room(PartSize size) => new[] { new PaneRect(0, 0, size.Width, size.Height) };
        public PartPoint Point(string name, PartSize size)
        {
            float x = size.Width / 2f, y = size.Height / 2f;
            switch (name)
            {
                case "centre": return new(x, y);
                case "edge.left": return new(0, y);
                case "edge.right": return new(size.Width, y);
                case "edge.top": return new(x, 0);
                case "edge.bottom": return new(x, size.Height);
            }
            if (Parts.Of(part) is not null && !Parts.HasPoint(part, name)) missing($"point {name} of {part}");
            return new(x, y);
        }
    }
}
