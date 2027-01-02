using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;

namespace Magic600.Chrome;

// The controls that the whole window shares, by nine-slices (docs/progress/1.0/k2-style-format.md, row S4), without Godot: which box of the
// theme belongs to which element, and what a style's file says of an element. What draws is Ui/Style/Forms/Controls.cs. In a style's file:
//   "el.button": { "kind": "nine", "material": "slab",
//     "with":   { "room": [8, 5, 8, 5], "shade": {"rise": 2.5, "strength": 0.4}, "tone": "ground.control", "thickness": 3 },
//     "states": { "hover": {"tone": "ground.raised", "thickness": 4}, "chosen": {"mark": {"bottom": 3, "bottom_ink": "accent.line"}}, "disabled": {"words": "ink.off"} } }
//   - A material is its numbers, and the file `shader` of styles/materials (its own name, where it does not say). `with` lies over the material,
//     and the states that hold lie over that, one after the other. Lengths are pixels at text size 1, a text is an ink, {"ink": .., "cover": 0.5} a thin one.
//   - Names with a meaning of their own: shader, seed, tiled, edges (of the nine-slice); out (how far its picture stands out over its place, for a slot or a light); spot (a lamp: material, size, left or right, top); room (the margins of the words, the same in every state);
//     letters and weight (the size of its words and how heavy they are, the same in every state too); names ("beside": the short name of a sign stands at its right and not below it);
//     small (the margins of a small key, for a line of the window or of a list); beside (how wide the name at the left of a row is, which then stands in one line: steps.target); tint (of icon.command and its kin: `part`, the outline of a sign has the ink of the words and only its one part the colour of its kind, and the lamp is that of its key); veil and falls (of el.sheet: how dark it is under an open sheet, and how far the sheet comes down); holes (of el.progress: how far apart they stand and how large they are, which pins fill; of source.margin: how wide the strip is, with one hole for each line);
//     shade (the shadow: a rise, or rise, strength, corner, ink); words (the ink of the words); mark (below); wide, high, fill and grip (the pieces
//     of a slider, a bar or a switch, each with a material and numbers of its own). Every other name is a number of the shader.
//   - Every state is told apart without colour, so each has a mark: hover a thin line, pressed a strong one, chosen a bar at the left, disabled a broken line,
//     wrong a bar at the right, focus a line within, and a sign for waiting, locked and busy. The state's own "mark" takes its place, and "mark": false is for a
//     material that shows the state by itself. Numbers and inks that a state has beside it do not take the mark away: they may not be seen in grey.
//   - A fill and a grip that name no tone have one of their own and not the material's, so that what is full is not lost on what is empty.
public enum ControlPiece
{
    // The body with its marks; the line of the focus over it; the part of a bar that is full; what is dragged; a switch as one sign.
    Body, Ring, Fill, Grip, Plate,
}

// One box of the theme, or one of its signs (a Godot icon), and what it shows.
public sealed record ControlSlot(string Type, string Name, string Element, ControlPiece Piece, PartStates States = PartStates.Rest, bool Sign = false);

public static class ControlSlots
{
    public static IReadOnlyList<ControlSlot> All { get; } = Made().ToArray();

    // The elements that have no box of their own in the theme: they are sheets, and are told by who holds them (ControlStates.Element).
    public static readonly IReadOnlyList<string> Sheets = Array.AsReadOnly(new[] { "el.question", "el.finder", "el.menu", "el.shortcuts", "el.notice" });

    private static IEnumerable<ControlSlot> Made()
    {
        const PartStates Hover = PartStates.Hover, Pressed = PartStates.Pressed, Chosen = PartStates.Chosen, Disabled = PartStates.Disabled, Focus = PartStates.Focus;
        foreach ((string type, string element) in new[] { ("Button", "el.button"), (MainButton, "el.button.main"), ("ToolButton", "el.button.sign"), (SmallKey, "el.button.sign"), ("OptionButton", "el.choice"), ("MenuButton", "el.choice"), (MainTool, "el.button.main"), ("FieldValue", "el.number"), ("RadialButton", "el.radial"), ("TabButton", "bar.rooms"), ("BarFinder", "bar.finder"), ("BarChanges", "bar.changes"), ("ToolKey", "tools.key") })
        {
            foreach ((string name, PartStates states) in new[] { ("normal", PartStates.Rest), ("hover", Hover), ("pressed", Pressed), ("hover_pressed", Pressed | Hover), ("disabled", Disabled) }) yield return new(type, name, element, ControlPiece.Body, states);
            yield return new(type, "focus", element, ControlPiece.Ring, Focus);
        }
        foreach (string type in new[] { "CheckBox", "CheckButton" })
        {
            yield return new(type, "focus", "el.switch", ControlPiece.Ring, Focus);
            foreach (string kind in type == "CheckBox" ? new[] { "", "radio_" } : new[] { "" }) foreach (string side in type == "CheckBox" ? new[] { "" } : new[] { "", "_mirrored" })
                foreach ((string name, PartStates states) in new[] { ("unchecked", PartStates.Rest), ("checked", Chosen), ("unchecked_disabled", Disabled), ("checked_disabled", Chosen | Disabled) }) yield return new(type, kind + name + side, "el.switch", ControlPiece.Plate, states, true);
        }
        foreach ((string type, string element) in new[] { ("LineEdit", "el.field"), ("TextEdit", "el.text"), ("CodeEdit", "el.text") })
        {
            yield return new(type, "normal", element, ControlPiece.Body); yield return new(type, "read_only", element, ControlPiece.Body, Disabled); yield return new(type, "focus", element, ControlPiece.Ring, Focus);
        }
        foreach (string type in new[] { "HSlider", "VSlider" })
        {
            yield return new(type, "slider", "el.slider", ControlPiece.Body); yield return new(type, "grabber_area", "el.slider", ControlPiece.Fill); yield return new(type, "grabber_area_highlight", "el.slider", ControlPiece.Fill, Hover);
            yield return new(type, "grabber", "el.slider", ControlPiece.Grip, PartStates.Rest, true); yield return new(type, "grabber_highlight", "el.slider", ControlPiece.Grip, Hover, true); yield return new(type, "grabber_disabled", "el.slider", ControlPiece.Grip, Disabled, true);
        }
        foreach (string type in new[] { "HScrollBar", "VScrollBar" })
        {
            yield return new(type, "scroll", "el.scroll", ControlPiece.Body); yield return new(type, "grabber", "el.scroll", ControlPiece.Grip); yield return new(type, "grabber_highlight", "el.scroll", ControlPiece.Grip, Hover); yield return new(type, "grabber_pressed", "el.scroll", ControlPiece.Grip, Pressed);
        }
        yield return new("ProgressBar", "background", "el.progress", ControlPiece.Body); yield return new("ProgressBar", "fill", "el.progress", ControlPiece.Fill);
        yield return new("HSeparator", "separator", "el.line", ControlPiece.Body); yield return new("VSeparator", "separator", "el.line", ControlPiece.Body);
        foreach ((string type, string element) in new[] { ("ItemList", "el.list"), ("Tree", "el.table") })
        {
            yield return new(type, "panel", element, ControlPiece.Body); yield return new(type, "focus", element, ControlPiece.Ring, Focus);
            foreach ((string name, PartStates states) in new[] { ("selected", Chosen), ("selected_focus", Chosen | Focus), ("hovered", Hover), ("hovered_selected", Chosen | Hover), ("hovered_selected_focus", Chosen | Hover | Focus) }) yield return new(type, name, "el.row", ControlPiece.Body, states);
        }
        foreach ((string type, string element, PartStates states) in new[] { ("Chip", "el.chip", PartStates.Rest), ("Row", "el.row", PartStates.Rest), ("RowSelected", "el.row", Chosen), ("OverlayBox", "el.sheet", PartStates.Rest), ("EmptyState", "el.empty", PartStates.Rest),
            ("KeyCap", "keys.key", PartStates.Rest), ("BarClock", "bar.clock", PartStates.Rest), ("ViewMark", "window.mark", PartStates.Rest), ("BandGround", "band", PartStates.Rest), ("PopupMenu", "el.menu", PartStates.Rest), ("PopupPanel", "el.menu", PartStates.Rest), ("TooltipPanel", "el.tip", PartStates.Rest), ("ScrollContainer", "el.form", PartStates.Rest), ("SeatDrawer", "window.drawer", PartStates.Rest) })
            yield return new(type, "panel", element, ControlPiece.Body, states);
        yield return new("PopupMenu", "hover", "el.row", ControlPiece.Body, Chosen | Hover);
    }

    // What the one button of a part that starts its work takes as its type: a Button or a ToolButton that looks like any other one in `plain`.
    public const string MainButton = "MainButton", MainTool = "MainTool", SmallKey = "SmallKey";
}

// What lies over a control to show a state without colour, in pixels at text size 1: a line along its edge, `Gap` within it, broken into pieces of `Dash`; a bar
// at each side (left, top, right, bottom); and the signs at its upper right (1 waits, 2 is locked, 4 works).
public sealed record ControlMark(double Line, double Gap, double Dash, string Ink, IReadOnlyList<double> Sides, IReadOnlyList<string> SideInks, int Signs, string SignInk)
{
    public static readonly string[] SideNames = { "left", "top", "right", "bottom" };
    public static readonly ControlMark None = new(0, 0, 0, "ink.primary", new double[4], new[] { "mark.selected", "mark.selected", "severity.error", "mark.selected" }, 0, "state.lamp");
    // How far round the control its line stands, on the ground beside it. 0: in it.
    public double Outside { get; init; }
    public bool Empty => Line <= 0 && Signs == 0 && Sides.All(side => side <= 0);
}

// What one file says of one element, ready to be asked for any piece in any state.
public sealed class ControlRecipe
{
    private const string Shared = "edge", Marks = "state";
    private static readonly string[] Own = { "shader", "seed", "tiled", "edges", "out", "room", "shade", "words", "mark", "wide", "high", "fill", "grip", "spot", "letters", "weight", "names", "small", "holes", "beside", "veil", "falls", "tint" };
    // The order in which the states lie over each other.
    private static readonly PartStates[] Order = { PartStates.Chosen, PartStates.Hover, PartStates.Pressed, PartStates.Waiting, PartStates.Locked, PartStates.Busy, PartStates.Focus, PartStates.Wrong, PartStates.Disabled };
    public static IReadOnlyList<PartStates> Each { get; } = Array.AsReadOnly(Order);

    private readonly StyleLook look; private readonly IReadOnlyDictionary<PartStates, JsonElement> states; private readonly Dictionary<string, JsonElement> body, fill, grip;
    private readonly Dictionary<(ControlPiece, PartStates), Said> said = new();
    private sealed record Said(IReadOnlyDictionary<string, JsonElement> Numbers, ControlMark Mark);

    public string Element { get; }
    public double Scale { get; }
    // The margins of the words in pixels as they are on screen, or null where the style leaves them to the theme.
    public BakeEdges? Room { get; }
    // The same of a small key, for a line of the window (SmallKey).
    public BakeEdges? Small { get; }
    // How far apart the holes of a progress stand and how large they are, where it is a row of holes that pins fill.
    public (double Apart, double Radius)? Holes { get; }
    // So many pins stand in the holes of a row: one as soon as there is anything, and all only when it is done.
    public int Pins(double filled, double whole)
    {
        int all = InRow(whole); return filled <= 0 || all == 0 ? 0 : filled >= whole ? all : Math.Clamp((int)(all * filled / whole), 1, Math.Max(1, all - 1));
    }
    public int InRow(double whole) => Holes is { } row ? (int)((whole + .01) / row.Apart) : 0;
    // The size of its words in pixels as they are on screen, and whether they are heavy, or null where the style leaves them to the theme.
    public int? Letters { get; }
    public bool Heavy { get; }
    // The short name of a sign stands at its right, so that a key with a name is no higher than one without.
    public bool NamesBeside { get; }
    // How wide the name at the left of a row is, in pixels as they are on screen, where the style sets a row in one line with its name first.
    public int? Beside { get; }
    // How much of what lies under a sheet is dark while it is open, and how far it comes down when it opens, in pixels as they are on screen. Null: as in plain.
    public double? Veil { get; }
    public bool TintsPart { get; }
    public int Falls { get; }

    // What is wrong with the form is a FormatException in words.
    public static ControlRecipe Read(string element, StyleForm form, StyleLook look) => new(element, form, look);

    private ControlRecipe(string element, StyleForm form, StyleLook look)
    {
        Element = element; this.look = look; Scale = look.Tokens.DisplayScale; states = form.States; Dictionary<string, JsonElement> with = Map(form.With, "what the form has");
        foreach (var (state, says) in states) if (state == PartStates.Rest) throw No("what holds at rest is said in `with`"); else if (Map(says, Word(state)).Keys.Any(name => name is "room" or "small" or "letters" or "weight" or "names" or "beside" or "veil" or "falls" or "tint")) throw No($"the words of it would move when it is {Word(state)}");
        body = Over(Base(form.Material), with); fill = Piece("fill", form.Material, with); grip = Piece("grip", form.Material, with);
        Room = with.TryGetValue("room", out JsonElement room) ? Edges(room, "room").At(Scale) : null; Small = with.TryGetValue("small", out JsonElement little) ? Edges(little, "small").At(Scale) : Room;
        if (with.TryGetValue("letters", out JsonElement letters)) Letters = Number(letters, "letters") is >= 8 and <= 60 and var px ? (int)Math.Round(px * Scale) : throw No("letters are from 8 to 60 high");
        if (with.TryGetValue("weight", out JsonElement weight)) Heavy = Number(weight, "weight") switch { 400 => false, 600 => true, _ => throw No("a weight is 400 or 600") };
        if (with.TryGetValue("names", out JsonElement names)) NamesBeside = Text(names, "names") switch { "beside" => true, "below" => false, _ => throw No("names stand beside or below") };
        if (with.TryGetValue("beside", out JsonElement first)) Beside = Number(first, "beside") is >= 24 and <= 240 and var px ? (int)Math.Round(px * Scale) : throw No("the name at the left of a row is from 24 to 240 wide");
        if (with.TryGetValue("tint", out JsonElement tint)) TintsPart = element.StartsWith("icon.", StringComparison.Ordinal) && Text(tint, "tint") == "part" ? true : throw No("tint is of the signs (icon.command), and is part");
        if (with.TryGetValue("veil", out JsonElement dark)) Veil = Number(dark, "veil") is >= 0 and <= .8 and var over ? over : throw No("a veil is from 0 to 0.8");
        if (with.TryGetValue("falls", out JsonElement far)) Falls = Number(far, "falls") is >= 0 and <= 48 and var fall ? (int)Math.Round(fall * Scale) : throw No("a sheet falls from 0 to 48");
        if (with.TryGetValue("holes", out JsonElement row))
        {
            double[] pair = row.ValueKind == JsonValueKind.Array ? row.EnumerateArray().Select(one => Number(one, "holes")).ToArray() : Array.Empty<double>();
            if (element is not ("el.progress" or "source.margin") || pair.Length != 2 || pair[1] < .5 || pair[0] < 2 * pair[1]) throw No("holes are those of el.progress and source.margin: how far apart, and how large without a touch");
            Holes = (pair[0] * Scale, pair[1] * Scale);
        }
        // Every piece in every state is worked out once, so that a wrong value is found before anything is drawn.
        foreach (ControlPiece piece in Enum.GetValues<ControlPiece>()) foreach (PartStates state in Order.Prepend(PartStates.Rest)) foreach (Func<double, double, BakeForm> layer in Layers(piece, state)) layer(40, 20);
        foreach (ControlPiece piece in Enum.GetValues<ControlPiece>()) SizeOf(piece);
        foreach (PartStates state in Order) Words(state);
    }

    private static FormatException No(string why) => new(why);
    private static string Word(PartStates state) => state.ToString().ToLowerInvariant();

    // ----- what the file says -----

    private static Dictionary<string, JsonElement> Map(JsonElement? value, string what)
    {
        var map = new Dictionary<string, JsonElement>(StringComparer.Ordinal); if (value is not { } says) return map;
        if (says.ValueKind != JsonValueKind.Object) throw No($"{what} is no list of names and values");
        foreach (JsonProperty one in says.EnumerateObject()) map[one.Name] = one.Value; return map;
    }

    // `over` lies on `low`. What is itself a list (a shadow, a mark, a piece) is laid on name by name.
    private static Dictionary<string, JsonElement> Over(IReadOnlyDictionary<string, JsonElement> low, IReadOnlyDictionary<string, JsonElement> over)
    {
        var all = new Dictionary<string, JsonElement>(low, StringComparer.Ordinal);
        foreach (var (name, value) in over)
            all[name] = name is "shade" or "mark" or "fill" or "grip" && value.ValueKind == JsonValueKind.Object && all.TryGetValue(name, out JsonElement had) && had.ValueKind == JsonValueKind.Object
                ? JsonSerializer.SerializeToElement(Over(Map(had, name), Map(value, name))) : value;
        return all;
    }

    private Dictionary<string, JsonElement> Base(string? material)
    {
        if (material == null) return new Dictionary<string, JsonElement>(StringComparer.Ordinal);
        if (look.Material(material) is not { } says) throw No($"there is no material {material}");
        Dictionary<string, JsonElement> map = Map(says, material); if (!map.ContainsKey("shader")) map["shader"] = JsonSerializer.SerializeToElement(material); return map;
    }

    // A piece has the element's own material, where it names no other, and none of the numbers that the form gives the body.
    private Dictionary<string, JsonElement> Piece(string name, string? material, Dictionary<string, JsonElement> with)
    {
        Dictionary<string, JsonElement> says = with.TryGetValue(name, out JsonElement value) ? Map(value, name) : new(); if (says.Remove("material", out JsonElement other)) material = Text(other, name);
        Dictionary<string, JsonElement> all = Over(Base(material), says); if (!says.ContainsKey("tone")) all.Remove("tone"); return all;
    }

    private static string Text(JsonElement value, string name) => value.ValueKind == JsonValueKind.String && value.GetString() is { Length: > 0 } text ? text : throw No($"{name} is no text");
    private static double Number(JsonElement value, string name) => value.ValueKind == JsonValueKind.Number && value.TryGetDouble(out double number) && Math.Abs(number) <= 4096 ? number : throw No($"{name} is no number up to 4096");
    private static double Number(IReadOnlyDictionary<string, JsonElement> map, string name, double otherwise) => map.TryGetValue(name, out JsonElement value) ? Number(value, name) : otherwise;
    private static bool Yes(IReadOnlyDictionary<string, JsonElement> map, string name) => map.TryGetValue(name, out JsonElement value) && (value.ValueKind is JsonValueKind.True or JsonValueKind.False ? value.GetBoolean() : throw No($"{name} is neither true nor false"));
    private static BakeEdges Edges(JsonElement value, string name)
    {
        double[] four = value.ValueKind == JsonValueKind.Array ? value.EnumerateArray().Select(one => Number(one, name)).ToArray() : Enumerable.Repeat(Number(value, name), 4).ToArray();
        return four.Length == 4 && four.All(one => one is >= 0 and <= 400) ? new BakeEdges(BakeEdges.Up(four[0]), BakeEdges.Up(four[1]), BakeEdges.Up(four[2]), BakeEdges.Up(four[3])) : throw No($"{name} is one number or four, from 0 to 400");
    }

    // ----- a piece in its states -----

    private Dictionary<string, JsonElement> Low(ControlPiece piece) => piece switch { ControlPiece.Fill => fill, ControlPiece.Grip => grip, _ => body };
    private bool Gripped => Element is "el.slider" or "el.scroll";

    // The states whose mark a piece carries: what is under the pointer is the grip of a slider, and the focus has its own line.
    private static bool Carries(ControlPiece piece, PartStates state, bool gripped) => piece switch
    {
        ControlPiece.Ring => state == PartStates.Focus, ControlPiece.Fill => false,
        // The bolt of a switch lies on the side where its plate says that it is wrong.
        ControlPiece.Grip => gripped ? state is PartStates.Hover or PartStates.Pressed : state == PartStates.Wrong, _ => state != PartStates.Focus && !(gripped && state is PartStates.Hover or PartStates.Pressed),
    };

    private Said Of(ControlPiece piece, PartStates on)
    {
        if (said.TryGetValue((piece, on), out Said? had)) return had;
        IReadOnlyDictionary<string, JsonElement> all = Low(piece); ControlMark mark = ControlMark.None; string? part = piece switch { ControlPiece.Fill => "fill", ControlPiece.Grip => "grip", _ => null };
        foreach (PartStates state in Order.Where(state => (on & state) != 0))
        {
            Dictionary<string, JsonElement> says = states.TryGetValue(state, out JsonElement told) ? Map(told, Word(state)) : new(), here = part == null ? says : says.TryGetValue(part, out JsonElement own) ? Map(own, part) : new();
                        if (piece != ControlPiece.Ring) all = Over(all, here.Where(one => one.Key is not ("mark" or "fill" or "grip")).ToDictionary(one => one.Key, one => one.Value, StringComparer.Ordinal));
            if (!Carries(piece, state, Gripped)) continue;
            if (!here.TryGetValue("mark", out JsonElement mine)) mark = Usual(mark, state); else if (mine.ValueKind != JsonValueKind.False) mark = Marked(mark, state, Map(mine, "mark"));
        }
        return said[(piece, on)] = new Said(all, Seen(mark, Full(piece, on) ? Tone(ControlPiece.Fill, on) : Tone(piece, all, on), on));
    }

    private static bool Inky(JsonElement value) => value.ValueKind == JsonValueKind.String || value.ValueKind == JsonValueKind.Object && value.TryGetProperty("ink", out _) && value.EnumerateObject().Count() <= 2 && value.EnumerateObject().All(one => one.Name is "ink" or "cover");

    private ControlMark Usual(ControlMark mark, PartStates state)
    {
        ControlMark bar(int side, double wide, string ink) { double[] sides = mark.Sides.ToArray(); string[] inks = mark.SideInks.ToArray(); sides[side] = wide; inks[side] = ink; return mark with { Sides = sides, SideInks = inks }; }
        switch (state)
        {
            case PartStates.Hover or PartStates.Pressed when Element == "el.line": return mark;
            case PartStates.Hover: return mark with { Line = 1, Ink = "line.strong" };
            case PartStates.Pressed: return mark with { Line = 2, Ink = "accent.line" };
            case PartStates.Disabled: return mark with { Line = 1, Dash = 4, Ink = "ink.off" };
            case PartStates.Focus: return mark with { Line = 1.5, Gap = 2, Ink = "accent.line" };
            // A switch has its bolt on the other side, and is full.
            case PartStates.Chosen: return Element == "el.switch" ? mark : bar(0, 3, "mark.selected");
            case PartStates.Wrong: return bar(2, 4, "severity.error");
            case PartStates.Waiting: return mark with { Signs = mark.Signs | 1 };
            case PartStates.Locked: return Element == "el.switch" ? mark : mark with { Signs = mark.Signs | 2 };
            default: return mark with { Signs = mark.Signs | 4 };
        }
    }

    private static ControlMark Marked(ControlMark mark, PartStates state, Dictionary<string, JsonElement> says)
    {
        double[] sides = mark.Sides.ToArray(); string[] inks = mark.SideInks.ToArray();
        foreach (var (name, value) in says)
        {
            int side = Array.FindIndex(ControlMark.SideNames, one => name == one || name == one + "_ink");
            if (side >= 0) { if (name == ControlMark.SideNames[side]) sides[side] = Math.Max(0, Number(value, name)); else inks[side] = Text(value, name); continue; }
            mark = name switch
            {
                "line" => mark with { Line = Math.Max(0, Number(value, name)) }, "gap" => mark with { Gap = Math.Max(0, Number(value, name)) }, "dash" => mark with { Dash = Math.Max(0, Number(value, name)) }, "ink" => mark with { Ink = Text(value, name) },
                "outside" => mark with { Outside = Math.Clamp(Number(value, name), 0, 16) }, "signs" => mark with { Signs = (int)Number(value, name) & 7 }, "sign_ink" => mark with { SignInk = Text(value, name) }, _ => throw No($"the mark of {Word(state)} has no {name}, but line, gap, outside, dash, ink, {string.Join(", ", ControlMark.SideNames)}, signs and sign_ink"),
            };
        }
        return mark with { Sides = sides, SideInks = inks };
    }

    public ControlMark Mark(ControlPiece piece, PartStates on) => Of(piece, on).Mark;
    // The ink of the words, where the style gives them another one in these states.
    public string? Words(PartStates on) => Of(ControlPiece.Body, on).Numbers.TryGetValue("words", out JsonElement ink) ? Text(ink, "words") : null;
    // The ink of the words where today's cannot stay: the style has another one, or today's is not read on the tone that the style gives the control.
    public Rgb? Words(PartStates on, Rgb today)
    {
        Rgb tone = Tone(ControlPiece.Body, on);
        // Words that are off may be soft, but in high contrast they are read as any others: then the table has its own ink for them.
        if (Words(on) is { } own) return look.Ink((on & PartStates.Disabled) != 0 && look.Tokens.HighContrast && Oklch.Contrast(look.Ink(own), tone) < Legible ? "ink.off" : own);
        if (Oklch.Contrast(today, tone) >= ((on & PartStates.Disabled) != 0 ? Faint : Legible)) return null;
        return look.Ink(Strong.OrderByDescending(one => Oklch.Contrast(look.Ink(one), tone)).First());
    }
    // The style gives the body something else with the focus, beside the line over it.
    public bool FocusInBody => states.TryGetValue(PartStates.Focus, out JsonElement says) && Map(says, "focus").Keys.Any(name => name != "mark");

    // ----- sizes, in pixels as they are on screen -----

    private static readonly IReadOnlyDictionary<string, (double Wide, double High)> Grips = new Dictionary<string, (double, double)>(StringComparer.Ordinal) { ["el.slider"] = (12, 18), ["el.scroll"] = (8, 8), ["el.switch"] = (14, 18) };
    public PartSize SizeOf(ControlPiece piece)
    {
        if (piece == ControlPiece.Body && Element is "el.slider" or "el.line") return new PartSize(Thick, Thick);
        var (wide, high) = piece == ControlPiece.Plate ? (34, 20) : piece == ControlPiece.Grip ? Grips.GetValueOrDefault(Element, (12, 12)) : (0, 0); IReadOnlyDictionary<string, JsonElement> says = Low(piece);
        return new PartSize(BakeEdges.Up(Math.Max(1, Number(says, "wide", wide)) * Scale), BakeEdges.Up(Math.Max(1, Number(says, "high", high)) * Scale));
    }
    // How thick a line or a slider's way is: what the form says, or what the theme has for it.
    public int Thick => body.ContainsKey("high") ? BakeEdges.Up(Number(body, "high", 1) * Scale) : Math.Max(1, (int)(Element == "el.slider" ? look.Size("slider.height") : look.Size("edge")));

    // Where a piece stands in a control of this size, for who draws the whole of it: value is from 0 to 1. The middle of the grip is where the theme has it.
    public PaneRect Place(ControlPiece piece, PartSize size, double value, PartStates on = PartStates.Rest)
    {
        PartSize own = SizeOf(ControlPiece.Grip); int w = size.Width, h = size.Height; bool tall = h > w; value = Math.Clamp(value, 0, 1);
        switch (Element)
        {
            case "el.slider":
                int along = tall ? h : w, across = tall ? w : h, grip = Math.Min(own.Width, along), thick = Math.Min(Thick, across), at = (int)Math.Round((along - grip) * (tall ? 1 - value : value));
                if (piece == ControlPiece.Grip) { int wide = Math.Min(own.Height, across); return tall ? new PaneRect((w - wide) / 2, at, wide, grip) : new PaneRect(at, (h - wide) / 2, grip, wide); }
                int from = (across - thick) / 2; if (piece != ControlPiece.Fill) return tall ? new PaneRect(from, 0, thick, h) : new PaneRect(0, from, w, thick);
                return tall ? new PaneRect(from, at + grip / 2, thick, h - at - grip / 2) : new PaneRect(0, from, at + grip / 2, thick);
            case "el.scroll" when piece == ControlPiece.Grip:
                int length = Math.Max(Math.Min(own.Height, tall ? h : w), (tall ? h : w) * 3 / 10), start = (int)Math.Round(((tall ? h : w) - length) * value); return tall ? new PaneRect(0, start, w, length) : new PaneRect(start, 0, length, h);
            case "el.switch" when piece == ControlPiece.Grip:
                int bolt = Math.Min(own.Width, w / 2), rim = Math.Min(BakeEdges.Up(Scale), h / 4), tip = Low(ControlPiece.Grip).ContainsKey("high") ? Math.Min(own.Height, h - 2 * rim) : h - 2 * rim; // As high as the style says, or as its well.
                int clear = (h - tip) / 2; return new PaneRect(value > .5 ? w - bolt - clear : clear, clear, bolt, tip);
            case "el.progress" when piece == ControlPiece.Fill: return new PaneRect(0, 0, (int)Math.Round(w * value), h);
            // A line has no edge that a mark could follow: it is thicker under the pointer, and thicker still where it is held, also beyond a place that is as thin as itself.
            case "el.line": int line = Math.Min(Thick, tall ? w : h) + BakeEdges.Up(Scale * ((on & PartStates.Pressed) != 0 ? 4 : (on & PartStates.Hover) != 0 ? 2 : 0)); return tall ? new PaneRect((w - line) / 2, 0, line, h) : new PaneRect(0, (h - line) / 2, w, line);
            default: return new PaneRect(0, 0, w, h);
        }
    }

    // ----- the pictures, lowest first -----

    private static readonly string[] Sunk = { "el.field", "el.number", "el.text", "el.list", "el.table", "el.slider", "el.scroll", "el.progress" };
    // A grip that the style gives no tone is seen on what it lies on.
    private string Grip(PartStates on) { Rgb under = Tone(Element == "el.switch" ? ControlPiece.Plate : ControlPiece.Body, on); return new[] { "ground.raised", "line.strong", "ink.secondary" }.FirstOrDefault(ink => Oklch.Contrast(look.Ink(ink), under) >= Faint) ?? "ground.body"; }
    private string Ground(ControlPiece piece) => piece switch
    {
        ControlPiece.Fill => "accent.fill",
        _ => Element switch
        {
            "el.field" or "el.number" or "el.text" or "el.slider" or "el.scroll" or "el.progress" => "ground.field", "el.list" or "el.table" or "el.form" or "el.empty" or "el.row" or "el.mount" or "el.start" => "ground.read", "el.line" => "line.region",
            "el.sheet" or "el.question" or "el.finder" or "el.menu" or "el.tip" or "el.notice" or "el.shortcuts" or "el.radial" => "ground.raised", _ when Element.StartsWith("el.", StringComparison.Ordinal) => "ground.control", _ => "ground.body",
        },
    };

    // A switch that is on is full, as a bar is where it is full.
    private static bool Full(ControlPiece piece, PartStates on) => piece == ControlPiece.Plate && (on & (PartStates.Chosen | PartStates.Locked)) != 0;
    public Rgb Tone(ControlPiece piece, PartStates on) => Full(piece, on) ? Tone(ControlPiece.Fill, on) : Tone(piece, Of(piece, on).Numbers, on);

    // An ink that is not seen on the tone of the control tells nobody the state: another one of the style's takes its place. The thin lines may be faint, the others not.
    private ControlMark Seen(ControlMark mark, Rgb tone, PartStates on)
    {
        string visible(Rgb low, string role, double least) => Oklch.Contrast(look.Ink(role), low) >= least ? role : Strong.OrderByDescending(one => Oklch.Contrast(look.Ink(one), low)).First(); string seen(string role, double least) => visible(tone, role, least);
        return mark.Empty ? mark : mark with { Ink = mark.Line > 0 ? visible(mark.Outside > 0 ? look.Ink("ground.body") : tone, mark.Ink, (on & (PartStates.Pressed | PartStates.Focus)) != 0 ? Clear : Faint) : mark.Ink, SideInks = mark.SideInks.Select((role, i) => mark.Sides[i] > 0 ? seen(role, Clear) : role).ToArray(), SignInk = mark.Signs != 0 ? seen(mark.SignInk, Clear) : mark.SignInk };
    }
    public const double Faint = 1.5, Clear = 3, Legible = 4.5;
    private static readonly string[] Strong = { "ink.primary", "accent.text", "ground.body" };

    private Rgb Tone(ControlPiece piece, IReadOnlyDictionary<string, JsonElement> numbers, PartStates on) => numbers.TryGetValue("tone", out JsonElement tone) && Inky(tone) ? Ink(tone).Ink : look.Ink(piece == ControlPiece.Grip ? Grip(on) : Ground(piece));
    public Rgb Ink(string role) => look.Ink(role);
    private (Rgb Ink, double Cover) Ink(JsonElement says) => says.ValueKind == JsonValueKind.String ? (Ink(says.GetString()!), 1) : (Ink(Text(says.GetProperty("ink"), "ink")), says.TryGetProperty("cover", out JsonElement cover) ? Math.Clamp(Number(cover, "cover"), 0, 1) : 1);

    // Each gives the picture for a place of any size, and how far it stands out over it. A piece that nothing is drawn of has none.
    public IReadOnlyList<Func<double, double, BakeForm>> Layers(ControlPiece piece, PartStates on)
    {
        var (says, mark) = Of(piece, on); var all = new List<Func<double, double, BakeForm>>();
        if (piece != ControlPiece.Ring)
        {
            if (Shade(says, on) is { } shade) all.Add(shade);
            bool full = Full(piece, on); all.Add(Body(full ? ControlPiece.Fill : piece, full ? Of(ControlPiece.Fill, on).Numbers : says, on));
        }
        if (piece == ControlPiece.Body && says.TryGetValue("spot", out JsonElement spot) && spot.ValueKind != JsonValueKind.False) all.Add(Spot(Map(spot, "spot"), on));
        if (mark is { Outside: > 0, Line: > 0 })
        {
            // Its own picture, which is larger than the control on each side.
            int far = BakeEdges.Up(mark.Outside * Scale); var (by, kind) = Corner(says); Func<double, double, BakeForm> round = Marked(ControlMark.None with { Line = mark.Line, Dash = mark.Dash, Ink = mark.Ink }, (by + mark.Outside, kind));
            all.Add((width, height) => round(width + 2 * far, height + 2 * far) with { Out = new BakeEdges(far, far, far, far) }); mark = mark with { Line = 0 };
        }
        if (!mark.Empty) all.Add(Marked(mark, Corner(says)));
        return all;
    }

    // The corner of the style where the piece has none of its own. Twice the metric, as the theme has it (ChromeTheme.Box).
    private (double By, int Kind) Corner(IReadOnlyDictionary<string, JsonElement> says)
    {
        int kind = look.Corner switch { "cut" => 1, "square" => 2, _ => 0 };
        return (Number(says, "corner", kind == 2 ? 0 : look.Size("radius.control") * 2 / Scale), (int)Number(says, "corner_kind", kind));
    }

    // What is pressed down or cannot be pressed lies on the ground, unless the state says what shadow it has.
    private Func<double, double, BakeForm>? Shade(IReadOnlyDictionary<string, JsonElement> says, PartStates on)
    {
        if (!says.TryGetValue("shade", out JsonElement shade)) return null;
        Dictionary<string, JsonElement> map = shade.ValueKind == JsonValueKind.Object ? Map(shade, "shade") : new() { ["rise"] = shade };
        if (map.Keys.FirstOrDefault(name => name is not ("rise" or "strength" or "corner" or "ink")) is { } other) throw No($"the shade has no {other}, but rise, strength, corner and ink");
        bool own = Order.Any(state => state is PartStates.Pressed or PartStates.Disabled && (on & state) != 0 && states.TryGetValue(state, out JsonElement told) && Map(told, Word(state)).ContainsKey("shade"));
        double rise = Math.Max(0, Number(map, "rise", 3)), strength = Math.Clamp(Number(map, "strength", .4), 0, 1), corner = Number(map, "corner", Corner(says).By); Rgb ink = map.TryGetValue("ink", out JsonElement dark) ? Ink(dark).Ink : new Rgb(0, 0, 0);
        return rise <= 0 || strength <= 0 || !own && (on & (PartStates.Pressed | PartStates.Disabled)) != 0 ? null : (width, height) => BakeForms.Shade(width, height, rise, corner, ink, strength, Scale);
    }

    private Func<double, double, BakeForm> Body(ControlPiece piece, IReadOnlyDictionary<string, JsonElement> says, PartStates on)
    {
        string shader = says.TryGetValue("shader", out JsonElement file) ? Text(file, "shader") : Shared; bool shared = shader == Shared; var (corner, kind) = Corner(says); double rim = Number(says, "width", 1.5);
        var numbers = new SortedDictionary<string, double[]>(StringComparer.Ordinal); Rgb tone = Tone(piece, on); double cover = 1;
        foreach (var (name, value) in says.Where(one => !Own.Contains(one.Key)))
        {
            if (Inky(value)) { var (ink, thin) = Ink(value); numbers[name] = new[] { ink.R, ink.G, ink.B, thin }; if (name == "tone") cover = thin; continue; }
            numbers[name] = value.ValueKind switch
            {
                JsonValueKind.Number => new[] { Number(value, name) }, JsonValueKind.True => new double[] { 1 }, JsonValueKind.False => new double[] { 0 },
                JsonValueKind.Array when value.GetArrayLength() is >= 1 and <= 64 => value.EnumerateArray().Select(one => Number(one, name)).ToArray(), _ => throw No($"{name} is no number, no list of numbers and no ink"),
            };
        }
        if (piece is ControlPiece.Fill or ControlPiece.Grip) numbers.TryAdd("tone", new[] { tone.R, tone.G, tone.B, 1 });
        BakeEdges edges = says.TryGetValue("edges", out JsonElement nine) ? Edges(nine, "edges") : new BakeEdges(8, 8, 8, 8);
        if (shared)
        {
            // The material that all styles share: what the form leaves open follows from the element.
            bool sunk = piece == ControlPiece.Body && Sunk.Contains(Element), flat = Element is "el.line" or "el.row" && piece == ControlPiece.Body; numbers.TryAdd("tone", new[] { tone.R, tone.G, tone.B, 1 }); numbers.TryAdd("corner", new[] { corner }); numbers.TryAdd("corner_kind", new double[] { kind });
            numbers.TryAdd("width", new[] { rim }); if (flat) numbers.TryAdd("rise", new double[] { 0 }); else if (sunk) numbers.TryAdd("rise", new[] { -.5 }); if ((on & PartStates.Disabled) != 0 && !(states.TryGetValue(PartStates.Disabled, out JsonElement told) && Map(told, "disabled").ContainsKey("rise"))) numbers["rise"] = new[] { .1 };
            if (!says.ContainsKey("edges")) { int edge = BakeEdges.Up(Math.Max(Math.Max(corner, rim), numbers.TryGetValue("line", out double[]? line) ? line[0] : 0) + 2); edges = new BakeEdges(edge, edge, edge, edge); }
        }
        int seed = (int)Number(says, "seed", 0); bool tiled = Yes(says, "tiled"); PartStates shown = shared ? on & PartStates.Pressed : on & ~PartStates.Focus | (FocusInBody ? on & PartStates.Focus : 0);
        // What stands round the body, as its slot or its light, is in the same picture: that is larger by `out` on each side, and its material leaves the body that much room.
        int far = BakeEdges.Up(Math.Clamp(Number(says, "out", 0), 0, 64) * Scale);
        return (width, height) => new BakeForm(new BakeWish(shader, width + 2 * far, height + 2 * far) { Scale = Scale, State = shown, Seed = seed, Nine = edges, Tiled = tiled, Flat = tone, FlatCover = far > 0 ? 0 : cover, Numbers = numbers }, new BakeEdges(far, far, far, far));
    }

    // Something small of one size at one place of the control, which is never drawn out with it: a lamp. `left` or `right` is where its middle is, and so is `top`, without which it is half way down.
    private Func<double, double, BakeForm> Spot(Dictionary<string, JsonElement> says, PartStates on)
    {
        if (says.Keys.FirstOrDefault(name => name is not ("material" or "size" or "left" or "right" or "top")) is { } other) throw No($"the spot has no {other}, but material, size, left, right and top");
        int size = BakeEdges.Up(Math.Clamp(Number(says, "size", 16), 1, 64) * Scale); bool left = says.ContainsKey("left"), top = says.ContainsKey("top"); double across = Number(says, left ? "left" : "right", 8) * Scale, down = Number(says, "top", 0) * Scale;
        BakeForm one = Body(ControlPiece.Body, Base(says.TryGetValue("material", out JsonElement of) ? Text(of, "spot") : null), on)(size, size); BakeWish wish = one.Wish with { Nine = default, FlatCover = 0 };
        return (width, height) => { int x = (int)Math.Round((left ? across : width - across) - size / 2.0), y = (int)Math.Round((top ? down : height / 2) - size / 2.0); return new BakeForm(wish, new BakeEdges(-x, -y, x + size - (int)width, y + size - (int)height)); };
    }

    private Func<double, double, BakeForm> Marked(ControlMark mark, (double By, int Kind) corner)
    {
        double[] ink(string role) { Rgb one = look.Ink(role); return new[] { one.R, one.G, one.B, 1 }; }
        // The edges hold the corner, the line, the bars and the signs; only what is straight is drawn out.
        double rim = Math.Max(corner.By, mark.Line + mark.Gap) + 2; int[] side = mark.Sides.Select(one => BakeEdges.Up(Math.Max(rim, one + 1))).ToArray(); if (mark.Signs != 0) { side[1] = Math.Max(side[1], 13); side[2] = Math.Max(side[2], 4 + 10 * 3); }
        var numbers = new SortedDictionary<string, double[]>(StringComparer.Ordinal) { ["line"] = new[] { mark.Line }, ["gap"] = new[] { mark.Gap }, ["dash"] = new[] { mark.Dash }, ["line_ink"] = ink(mark.Ink), ["sides"] = mark.Sides.ToArray(), ["signs"] = new double[] { mark.Signs }, ["sign_ink"] = ink(mark.SignInk), ["corner"] = new[] { corner.By }, ["corner_kind"] = new double[] { corner.Kind } };
        for (int i = 0; i < 4; i++) numbers[ControlMark.SideNames[i] + "_ink"] = ink(mark.SideInks[i]);
        var nine = new BakeEdges(side[0], side[1], side[2], side[3]); return (width, height) => new BakeForm(new BakeWish(Marks, width, height) { Scale = Scale, Nine = nine, Tiled = mark.Dash > 0, FlatCover = 0, Numbers = numbers }, default);
    }
}
