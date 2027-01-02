using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Magic600.Chrome;

// S4 of the styles (docs/progress/1.0/k2-style-format.md, section 8): the shared controls by nine-slices. Here stands what the file of a style says
// of a control; that it is drawn is Live/K2ControlsUi.cs. What must never happen: a control without its picture, a state that looks like another, a
// wrong size after text size 1.5, a wrong file that leaves no controls.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2StyleS4Tests() => new Action[]
    {
        S4EveryControlHasItsBoxes, S4EveryBoxOfTheThemeIsOfAnElement, S4NoStateLooksLikeAnother, S4OnlyAMarkTakesAMarkAway, S4AFillIsSeenOnItsGround, S4AMarkIsSeenOnItsControl, S4WhatAStyleSaysOfAStateIsDrawn, S4TheWordsNeverMove, S4LargerTextIsLargerAllOver,
        S4AWrongFormLeavesPlain, S4PlainHasNoForm, S4TheGripStaysInItsPlace,
    }.Select(run => (run.Method.Name, run));

    private static readonly string[] S4Elements = { "el.button", "el.button.main", "el.button.sign", "el.chip", "el.switch", "el.choice", "el.slider", "el.field", "el.number", "el.text", "el.list", "el.row", "el.table", "el.form", "el.scroll", "el.progress",
        "el.empty", "el.line", "el.menu", "el.sheet", "el.question", "el.finder", "el.shortcuts", "el.tip", "el.notice", "el.radial" };
    private const string S4Slab = "\"materials\": {\"slab\": {\"shader\": \"edge\", \"tone\": \"ground.control\", \"width\": 2}}";

    // The recipe of an element, as the resolver has it made for the theme; `more` is what the form says beside its material.
    private static ControlRecipe S4Recipe(string element, string more = "", double text = 1, string materials = S4Slab)
    {
        ControlRecipe? made = null; StyleResolver styles = S1Styles(S1Of(("own", $"{materials}, \"forms\": {{\"{element}\": {{\"kind\": \"nine\", \"material\": \"slab\"{(more.Length > 0 ? ", " + more : "")}}}}}")));
        styles.Makers["nine"] = (part, form, look) => { made = ControlRecipe.Read(part, form, look); return new S4Form(); };
        ThemeFamily family = Themes().First(theme => theme.Id == "graphite"); styles.Look("own", new TokenSet(Design, family, Design.ShippedDensity, text, null, null, false)).Form(element); return made ?? throw new Exception(element + " has no recipe");
    }
    private sealed class S4Form : IPartForm
    {
        public PartOutline Outline(PartSize size) => PartOutline.Box(size);
        public IReadOnlyList<PaneRect> Room(PartSize size) => Array.Empty<PaneRect>();
        public PartPoint Point(string name, PartSize size) => default;
    }

    // All that a control shows in these states, without any colour: which pictures, where, and with which numbers.
    private static string S4Shape(ControlRecipe recipe, PartStates states, PartSize size)
    {
        var all = new StringBuilder(); bool plate = recipe.Element == "el.switch", grip = recipe.Element is "el.slider" or "el.scroll", fill = recipe.Element is "el.slider" or "el.progress"; double value = plate ? (states & (PartStates.Chosen | PartStates.Locked)) != 0 ? 1 : 0 : .4;
        void put(ControlPiece piece, PartStates on)
        {
            PaneRect at = recipe.Place(piece, size, value, on); all.Append(piece).Append(at);
            foreach (Func<double, double, BakeForm> layer in recipe.Layers(piece, on))
            {
                var (wish, grown) = layer(at.Width, at.Height); all.Append(wish.Shader).Append(wish.State).Append(wish.Width).Append('x').Append(wish.Height).Append(wish.Nine).Append(grown);
                foreach (var (name, numbers) in wish.Numbers) all.Append(' ').Append(name).Append('=').Append(name == "tone" || name.EndsWith("ink", StringComparison.Ordinal) ? "ink" : string.Join(",", numbers.Select(one => one.ToString("0.###", CultureInfo.InvariantCulture))));
            }
        }
        put(plate ? ControlPiece.Plate : ControlPiece.Body, states); if (fill) put(ControlPiece.Fill, states); if (grip || plate && (states & PartStates.Waiting) == 0) put(ControlPiece.Grip, states); if ((states & PartStates.Focus) != 0) put(ControlPiece.Ring, PartStates.Focus);
        return all.ToString();
    }

    private static void S4EveryControlHasItsBoxes()
    {
        // Every element of the row is laid under a control of Godot's own, or is a sheet that is told by who holds it.
        foreach (string element in S4Elements) Check(ControlSlots.All.Any(slot => slot.Element == element) || ControlSlots.Sheets.Contains(element), element + " stands on no control");
        Check(ControlSlots.All.Select(slot => (slot.Type, slot.Name, slot.Sign)).Distinct().Count() == ControlSlots.All.Count, "two elements have one box");
        foreach (string element in ControlSlots.All.Select(slot => slot.Element).Concat(ControlSlots.Sheets).Distinct()) Check(S3Parts.Value.All.Any(part => part.Id == element), element + " is no part");
        // Each state that Godot has a box for is there for each kind of button.
        foreach (string type in new[] { "Button", "ToolButton", "OptionButton", "MenuButton", "FieldValue", "RadialButton", ControlSlots.MainButton, ControlSlots.MainTool })
            Equal("disabled focus hover hover_pressed normal pressed", string.Join(' ', ControlSlots.All.Where(slot => slot.Type == type).Select(slot => slot.Name).OrderBy(one => one, StringComparer.Ordinal)));
    }

    // A box that a later row adds to the theme and forgets here would stay flat in every style, without a word.
    private static void S4EveryBoxOfTheThemeIsOfAnElement()
    {
        string theme = Repo("tools/looklab/app/Chrome/Ui/ChromeTheme.cs"); var known = ControlSlots.All.Select(slot => slot.Type).ToHashSet(StringComparer.Ordinal);
        foreach (string type in new[] { "Button", "OptionButton", "MenuButton", "CheckButton", "CheckBox", "ToolButton", "FieldValue", "RadialButton", "LineEdit", "TextEdit", "CodeEdit", "HSlider", "VSlider", "ProgressBar", "HScrollBar", "VScrollBar", "HSeparator", "VSeparator", "PopupMenu", "PopupPanel", "TooltipPanel", "Tree", "ItemList", "Chip", "Row", "RowSelected", "OverlayBox", "EmptyState" })
        {
            Check(theme.Contains('"' + type + '"', StringComparison.Ordinal), type + " is no longer in the theme"); Check(known.Contains(type), type + " has no element");
        }
    }

    private static void S4NoStateLooksLikeAnother()
    {
        int seen = 0;
        foreach (string element in S4Elements) foreach (double text in new[] { 1, 1.5 })
        {
            // A form that says nothing but its material is the least that a style can say.
            ControlRecipe recipe = S4Recipe(element, text: text); BenchPart part = S3Parts.Value.All.First(one => one.Id == element); PartSize size = part.Sizes(text)[1]; var had = new Dictionary<string, PartStates>(StringComparer.Ordinal);
            foreach (PartStates state in part.States) { string shape = S4Shape(recipe, state, size); Check(had.TryAdd(shape, state), $"{element} at {text}: {state} looks like {had.GetValueOrDefault(shape)} without colour"); seen++; }
            if (!part.States.Contains(PartStates.Chosen)) continue;
            // What is on and is also something else looks like neither of the two.
            string on = S4Shape(recipe, PartStates.Chosen, size);
            foreach (PartStates state in part.States.Where(one => one is not (PartStates.Rest or PartStates.Chosen)))
                if (S4Shape(recipe, state | PartStates.Chosen, size) is var both) Check(both != on && both != S4Shape(recipe, state, size), $"{element} at {text}: {state} and chosen look like one of them");
        }
        Check(seen > 200, $"{seen} states only");
    }

    private static void S4OnlyAMarkTakesAMarkAway()
    {
        // The style gives every state another ink, or a number that nobody sees in grey, as the easiest wrong style does. Every state keeps its mark.
        foreach (string element in new[] { "el.button", "el.field", "el.row", "el.chip" })
        {
            BenchPart part = S3Parts.Value.All.First(one => one.Id == element); string all(string value) => "\"states\": {" + string.Join(", ", part.States.Where(one => one != PartStates.Rest).Select(one => $"\"{one.ToString().ToLowerInvariant()}\": {value}")) + "}";
            foreach (string value in new[] { "{\"tone\": \"ground.raised\"}", "{\"tone\": {\"ink\": \"ground.raised\", \"cover\": 0.5}, \"words\": \"ink.secondary\"}", "{\"width\": 3.5}", "{}" })
            {
                ControlRecipe recipe = S4Recipe(element, all(value)); string[] shapes = part.States.Select(state => S4Shape(recipe, state, part.Sizes(1)[1])).ToArray(); Check(shapes.Distinct().Count() == shapes.Length, $"{element}: two states with {value} look alike");
                foreach (PartStates state in part.States.Where(one => one != PartStates.Rest)) Check(!recipe.Mark(state == PartStates.Focus ? ControlPiece.Ring : ControlPiece.Body, state).Empty, $"{element}: {state} with {value} has no mark");
            }
        }
        Check(S4Recipe("el.button", "\"states\": {\"hover\": {\"mark\": false}}").Mark(ControlPiece.Body, PartStates.Hover).Empty, "a mark that the style takes away is there");
    }

    private static void S4AFillIsSeenOnItsGround()
    {
        // The material has a tone. What is full, and the grip, have another one where the form does not say theirs, and the form's where it does.
        foreach (string element in new[] { "el.slider", "el.progress", "el.scroll", "el.switch" })
        {
            ControlRecipe recipe = S4Recipe(element); Rgb ground = recipe.Tone(ControlPiece.Body, PartStates.Rest), fill = recipe.Tone(ControlPiece.Fill, PartStates.Rest), grip = recipe.Tone(ControlPiece.Grip, PartStates.Rest); Equal(recipe.Ink("accent.fill"), fill); Check(ground != fill && ground != grip, element + ": a piece has the tone of its ground");
            Equal(recipe.Ink("ink.primary"), S4Recipe(element, "\"with\": {\"fill\": {\"tone\": \"ink.primary\"}}").Tone(ControlPiece.Fill, PartStates.Rest));
        }
    }

    private static void S4AMarkIsSeenOnItsControl()
    {
        // On whatever tone the style puts a control, the bars, the signs and the line of the focus keep their contrast: also on the accent, and on the very ink of the mark.
        foreach (string tone in new[] { "accent.fill", "accent.line", "state.lamp", "severity.error", "mark.selected", "ink.primary", "ground.body" }) foreach (string element in new[] { "el.button.main", "el.switch", "el.row" })
        {
            ControlRecipe recipe = S4Recipe(element, $"\"with\": {{\"tone\": \"{tone}\", \"fill\": {{\"tone\": \"{tone}\"}}}}"); void seen(string ink, string what) => Check(Oklch.Contrast(recipe.Ink(ink), recipe.Ink(tone)) >= ControlRecipe.Clear, $"{element} on {tone}: {what} is not seen");
            foreach (PartStates state in ControlRecipe.Each) foreach (ControlPiece piece in new[] { ControlPiece.Body, ControlPiece.Plate, ControlPiece.Ring })
            {
                ControlMark mark = recipe.Mark(piece, state); for (int i = 0; i < 4; i++) if (mark.Sides[i] > 0) seen(mark.SideInks[i], "the bar of " + state); if (mark.Signs != 0) seen(mark.SignInk, "the sign of " + state); if (mark.Line > 0 && state is PartStates.Focus or PartStates.Pressed) seen(mark.Ink, "the line of " + state);
            }
        }
    }

    private static void S4WhatAStyleSaysOfAStateIsDrawn()
    {
        ControlRecipe recipe = S4Recipe("el.button", """
            "with": {"shade": {"rise": 3, "strength": 0.5}, "corner": 4}, "states": {"hover": {"width": 4, "shade": {"rise": 5}}, "chosen": {"mark": {"bottom": 3, "bottom_ink": "accent.line"}}, "disabled": {"words": "ink.off", "rise": 0.2}}
            """);
        BakeWish body(PartStates states) => recipe.Layers(ControlPiece.Body, states).Select(layer => layer(100, 30).Wish).First(wish => wish.Shader == "edge"); double[] number(PartStates states, string name) => body(states).Numbers[name];
        Equal(2d, number(PartStates.Rest, "width")[0]); Equal(4d, number(PartStates.Hover, "width")[0]); Equal(4d, number(PartStates.Chosen | PartStates.Hover, "width")[0]); Equal(4d, number(PartStates.Rest, "corner")[0]); Equal(.2, number(PartStates.Disabled, "rise")[0]);
        // The shadow: higher under the pointer, with the strength that it has at rest; none when it is pressed or off.
        int layers(PartStates states) => recipe.Layers(ControlPiece.Body, states).Count(layer => layer(100, 30).Wish.Shader == "shade"); Equal(1, layers(PartStates.Rest)); Equal(0, layers(PartStates.Pressed)); Equal(0, layers(PartStates.Disabled));
        BakeWish shade(PartStates states) => recipe.Layers(ControlPiece.Body, states)[0](100, 30).Wish; Equal(3d, shade(PartStates.Rest).Numbers["height"][0]); Equal(5d, shade(PartStates.Hover).Numbers["height"][0]); Equal(.5, shade(PartStates.Hover).Numbers["shade_strength"][0]);
        ControlMark mark = recipe.Mark(ControlPiece.Body, PartStates.Chosen); Equal(3d, mark.Sides[3]); Equal(0d, mark.Sides[0]); Equal("accent.line", mark.SideInks[3]); Equal("ink.off", recipe.Words(PartStates.Disabled)); Check(recipe.Words(PartStates.Rest) == null, "words at rest");
        // Words that are dark for today's fill are not read on the style's dark ground: they get another ink, and words that are read keep theirs.
        ControlRecipe row = S4Recipe("el.row"); Rgb on = row.Tone(ControlPiece.Body, PartStates.Chosen); Check(row.Words(PartStates.Chosen, on) is { } other && Oklch.Contrast(other, on) >= ControlRecipe.Legible && row.Words(PartStates.Chosen, row.Ink("ink.primary")) == null, "the words of a chosen row");
        // The focus is a line of its own over the body. The body may change too, and the style may take the line away.
        Check(!recipe.FocusInBody && recipe.Layers(ControlPiece.Ring, PartStates.Focus).Count == 1, "the focus has no line"); ControlRecipe inside = S4Recipe("el.button", "\"states\": {\"focus\": {\"line\": 2, \"line_ink\": \"accent.line\", \"mark\": false}}");
        Check(inside.FocusInBody && inside.Layers(ControlPiece.Ring, PartStates.Focus).Count == 0 && inside.Layers(ControlPiece.Body, PartStates.Focus)[^1](60, 30).Wish.Numbers["line"][0] == 2, "the focus in the body");
    }

    private static void S4TheWordsNeverMove()
    {
        ControlRecipe recipe = S4Recipe("el.button", "\"with\": {\"room\": [9, 5, 9, 7]}", 1.5); Equal(new BakeEdges(14, 8, 14, 11), recipe.Room!.Value); Check(S4Recipe("el.button").Room == null, "a form that says no margins has the theme's");
        var said = new List<string>(); StyleResolver styles = S1Styles(S1Of(("own", S4Slab + ", \"forms\": {\"el.button\": {\"kind\": \"nine\", \"material\": \"slab\", \"states\": {\"hover\": {\"room\": 12}}}}")), said); styles.Makers["nine"] = (part, form, look) => { ControlRecipe.Read(part, form, look); return new S4Form(); };
        styles.Look("own", S1Ways().First().Tokens).Form("el.button"); Check(said.Count == 1 && said[0].Contains("would move", StringComparison.Ordinal), "a margin that changes with the pointer is taken: " + string.Join(" | ", said));
    }

    private static void S4LargerTextIsLargerAllOver()
    {
        const string more = "\"with\": {\"room\": 6, \"shade\": 4, \"grip\": {\"wide\": 10, \"high\": 20}}";
        foreach (string element in new[] { "el.button", "el.slider", "el.switch", "el.scroll" })
        {
            ControlRecipe one = S4Recipe(element, more), large = S4Recipe(element, more, 1.5); Equal(1d, one.Scale); Equal(1.5, large.Scale); Equal(new BakeEdges(9, 9, 9, 9), large.Room!.Value); Equal(new PartSize(10, 20), one.SizeOf(ControlPiece.Grip)); Equal(new PartSize(15, 30), large.SizeOf(ControlPiece.Grip));
            foreach (ControlPiece piece in Enum.GetValues<ControlPiece>()) foreach (PartStates state in ControlRecipe.Each.Prepend(PartStates.Rest)) foreach (Func<double, double, BakeForm> layer in large.Layers(piece, state)) Equal(1.5, layer(60, 30).Wish.Scale);
            // No picture of the one size is taken for the other.
            string key(ControlRecipe of) => of.Layers(ControlPiece.Body, PartStates.Rest)[^1](60, 30).Wish.Key(); Check(key(one) != key(large), element + " has one picture for two text sizes");
        }
    }

    private static void S4AWrongFormLeavesPlain()
    {
        // Each is wrong in another way. The element is as in plain then, one line says why, and every other element keeps its form.
        foreach (string wrong in new[] { "\"with\": {\"room\": [1, 2]}", "\"with\": {\"room\": -4}", "\"with\": {\"shade\": {\"height\": 3}}", "\"with\": {\"width\": \"no.such.ink\"}", "\"with\": {\"thickness\": null}", "\"with\": {\"corner\": 1e9}", "\"with\": {\"shader\": 4}", "\"with\": {\"tiled\": 1}",
            "\"with\": {\"fill\": {\"material\": \"other\"}}", "\"states\": {\"hover\": {\"mark\": {\"corner\": 2}}}", "\"states\": {\"hover\": {\"mark\": {\"left\": \"wide\"}}}", "\"states\": {\"hover\": 3}", "\"states\": {\"rest\": {\"width\": 2}}", "\"with\": {\"tone\": {\"ink\": 5}}" })
        {
            var said = new List<string>(); StyleResolver styles = S1Styles(S1Of(("own", S4Slab + $", \"forms\": {{\"el.button\": {{\"kind\": \"nine\", \"material\": \"slab\", {wrong}}}, \"el.field\": {{\"kind\": \"nine\", \"material\": \"slab\"}}}}")), said, strict: false);
            styles.Makers["nine"] = (part, form, look) => { ControlRecipe.Read(part, form, look); return new S4Form(); }; StyleLook look = styles.Look("own", S1Ways().First().Tokens);
            IPartForm button = look.Form("el.button"); Check(said.Count == (wrong.Contains("\"other\"", StringComparison.Ordinal) ? 2 : 1), wrong + " is said in " + said.Count + " lines: " + string.Join(" | ", said)); if (styles.Why("own") == null) Check(look.Form("el.field") is S4Form, wrong + " takes the other forms with it");
            Check(button is not S4Form || wrong.Contains("no.such.ink", StringComparison.Ordinal), wrong + " gives a form");
        }
        // A wrong size is found when the style is read too, and not when the theme lays the form under a control.
        foreach (var (element, with) in new[] { ("el.slider", "\"grip\": {\"wide\": \"10\"}"), ("el.slider", "\"high\": \"thin\""), ("el.line", "\"high\": \"thin\""), ("el.switch", "\"wide\": null") })
        {
            string? why = null; try { S4Recipe(element, "\"with\": {" + with + "}"); } catch (Exception ex) { why = ex.Message; }
            Check(why != null, element + " with " + with + " gives a form");
        }
    }

    private static void S4PlainHasNoForm()
    {
        // `plain` is made of the theme's flat boxes alone: no element of it has a form that the theme would lay under a control.
        StyleLook plain = S1Styles().Look(PlainStyle.Id, S1Ways().First().Tokens); foreach (string element in S4Elements) Check(plain.Form(element) is { } form && form is not S4Form && form.GetType() == plain.Form("el.mount").GetType(), element + " has a form in plain");
    }

    private static void S4TheGripStaysInItsPlace()
    {
        foreach (double text in new[] { 1, 1.5 }) foreach (string element in new[] { "el.slider", "el.scroll", "el.switch", "el.progress", "el.line" })
        {
            ControlRecipe recipe = S4Recipe(element, text: text);
            foreach (PartSize size in new[] { new PartSize(80, 20), new PartSize(240, 24), new PartSize(8, 40), new PartSize(20, 160), new PartSize(5, 3), new PartSize(1, 1) }) foreach (double value in new[] { -1, 0, .3, 1, 2 }) foreach (ControlPiece piece in Enum.GetValues<ControlPiece>()) foreach (PartStates state in new[] { PartStates.Rest, PartStates.Hover, PartStates.Pressed })
            {
                PaneRect at = recipe.Place(piece, size, value, state); if (element == "el.line" && state != PartStates.Rest) { Check(at.Width > recipe.Place(piece, size, value).Width || at.Height > recipe.Place(piece, size, value).Height, "a line under the pointer is as thin as at rest"); continue; }
                Check(at.X >= 0 && at.Y >= 0 && at.Width >= 0 && at.Height >= 0 && at.X + at.Width <= size.Width && at.Y + at.Height <= size.Height, $"{element}: the {piece} of {size} at {value} stands at {at}");
            }
            if (element == "el.slider") { PartSize wide = new(240, 24); Check(recipe.Place(ControlPiece.Grip, wide, 0).X == 0 && recipe.Place(ControlPiece.Grip, wide, 1) is var end && end.X + end.Width == 240, "the grip does not reach its ends"); }
        }
    }
}
