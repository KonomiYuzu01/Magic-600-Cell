using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json.Nodes;
using Magic600.Chrome;
using Magic600.Shell;

// G1c of the styles: the rows, the sheets, what is read or written, and the signs of `graphite` (GRAPHITE.6 to .9). What must never happen: two states of a row
// that look the same or cannot be read, a row too low for a finger, a word that moves when its row is chosen, a sign that loses the colour of its kind or says twice
// that it is on, and a margin whose holes run into each other. The half that needs a window is app/Live/K2GraphiteListsUi.cs.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2StyleG1cTests() => new Action[]
    {
        G1cEachStateOfARowIsSeenAndRead, G1cARowIsHighEnough, G1cARoleStandsInOneLine, G1cASheetHangsOverTheWindow, G1cTheWordsOfARecipeHaveTheirPlace, G1cASignHasItsColourInOnePart, G1cEverySignKeepsTheColourOfItsKind,
        G1cAToolHasOneLamp, G1cTheMarginHasAHoleForEachLine, G1cAPageSaysItsNameLarge, G1cNoAnswerThatLosesIsBright, G1cTheGripOfABarGrowsUnderThePointer,
    }.Select(run => (run.Method.Name, run));

    private static double G1cNumber(string form, string name) => (double)G1File["forms"]![form]!["with"]![name]!;
    // How a row lies on a ground: graphite.gdshader, kind 5.
    private static Rgb G1cRow(StyleLook look, string ground, PartStates state)
    {
        double lift = (double)G1File["materials"]!["row"]!["lift"]!, much = lift * ((state & PartStates.Pressed) != 0 ? 2.1 : (state & PartStates.Chosen) != 0 ? 1.45 : (state & PartStates.Hover) != 0 ? 1 : 0); Rgb low = look.Ink(ground);
        return new Rgb(low.R + (.97 - low.R) * much, low.G + (.98 - low.G) * much, low.B + (1 - low.B) * much);
    }

    private static void G1cEachStateOfARowIsSeenAndRead()
    {
        var found = new List<string>();
        foreach (bool high in new[] { false, true })
        {
            StyleLook look = G1bLook(high); ControlRecipe row = G1bRecipe(look, "el.row"); var had = new Dictionary<string, PartStates>(StringComparer.Ordinal);
            foreach (PartStates state in new[] { PartStates.Rest, PartStates.Hover, PartStates.Chosen, PartStates.Chosen | PartStates.Hover, PartStates.Pressed, PartStates.Focus, PartStates.Chosen | PartStates.Focus }) if (!had.TryAdd(S4Shape(row, state, new PartSize(300, 24)), state)) found.Add($"{state} has the shape of another state");
            foreach (string ground in new[] { "ground.read", "ground.raised" }) foreach (PartStates state in new[] { PartStates.Rest, PartStates.Hover, PartStates.Chosen, PartStates.Pressed }) foreach (string ink in state == PartStates.Chosen ? new[] { "ink.primary" } : new[] { "ink.primary", "ink.secondary" })
                if (Oklch.Contrast(look.Ink(ink), G1cRow(look, ground, state)) is var ratio && ratio < 4.5) found.Add(FormattableString.Invariant($"{ink} on {ground}, {state}: {ratio:0.00}"));
        }
        Equal(string.Join("; ", found.Distinct()), "");
        // The four grounds of the pages, and the lamp of the chosen row at its left.
        StyleLook usual = G1bLook(); foreach (var (ground, state, page) in new[] { ("ground.read", PartStates.Hover, 0x17191d), ("ground.read", PartStates.Chosen, 0x1d2024), ("ground.raised", PartStates.Hover, 0x474a4f), ("ground.raised", PartStates.Chosen, 0x4d5055) })
        {
            Rgb is_ = G1cRow(usual, ground, state); double far = new[] { Math.Abs(is_.R - (page >> 16 & 255) / 255.0), Math.Abs(is_.G - (page >> 8 & 255) / 255.0), Math.Abs(is_.B - (page & 255) / 255.0) }.Max(); Check(far < .035, FormattableString.Invariant($"a row {state} on {ground} is {far:0.000} off the page"));
        }
        Check(G1File["forms"]!["el.row"]!["states"]!["chosen"]!["spot"]!["left"] != null, "a chosen row has no lamp at its left");
    }

    private static void G1cARowIsHighEnough()
    {
        foreach (double text in new[] { 1, 1.25, 1.5 }) foreach (var (density, least) in new[] { (Design.ShippedDensity, 24), (Design.Densities.First(one => one != Design.ShippedDensity), 28) })
        {
            StyleLook look = G1Styles(new()).Look(G1, G1Tokens(text: text, density: density)); double high = look.Size("row.height"); Check(high >= least * text - .5, FormattableString.Invariant($"a row at {text}, {density}, is {high} high"));
            BakeEdges room = G1bRecipe(look, "el.row").Room ?? throw new Exception("a row has no room"); Check(room.Top + room.Bottom + Math.Ceiling(1.3 * 13 * text) <= high + .5, FormattableString.Invariant($"the words of a row at {text}, {density}, make it higher"));
            Check(room.Left >= (G1File["forms"]!["el.row"]!["states"]!["chosen"]!["spot"]!["left"]!.GetValue<double>() + 4) * text, "the lamp of a row lies on its words");
        }
    }

    private static void G1cARoleStandsInOneLine()
    {
        foreach (double text in new[] { 1, 1.5 }) { ControlRecipe role = G1bRecipe(G1bLook(text: text), "steps.target"); Equal(role.Letters, (int)Math.Round(25 * text)); Equal(role.Beside, (int)Math.Round(62 * text)); }
        Equal(S4Recipe("steps.target").Beside, null);
    }

    private static void G1cASheetHangsOverTheWindow()
    {
        foreach (double text in new[] { 1, 1.5 })
        {
            StyleLook look = G1bLook(text: text); ControlRecipe sheet = G1bRecipe(look, "el.sheet"), question = G1bRecipe(look, "el.question"); Equal(sheet.Letters, (int)Math.Round(20 * text)); Equal(question.Letters, (int)Math.Round(20 * text)); Equal(sheet.Falls, (int)Math.Round(12 * text)); Check(sheet.Veil is > .2 and < .6, "what lies under a sheet is as bright as the sheet");
            foreach (string one in ControlSlots.Sheets) { BakeEdges room = G1bRecipe(look, one).Room ?? throw new Exception(one + " has no room"); Check(Math.Min(Math.Min(room.Left, room.Right), Math.Min(room.Top, room.Bottom)) >= 8 * text - .5, one + ": its words touch its edge"); }
        }
        ControlRecipe plain = S4Recipe("el.sheet"); Equal(plain.Veil, null); Equal(plain.Letters, null);
    }

    // A word that fixes where things stand may not change with a state, and each has its element and its bounds.
    private static void G1cTheWordsOfARecipeHaveTheirPlace()
    {
        void refused(string element, string more, string why) { try { S4Recipe(element, more); } catch (Exception error) when (error.Message.Contains(why, StringComparison.Ordinal)) { return; } throw new Exception($"{element} with {more} is taken"); }
        foreach (string moves in new[] { "\"beside\": 60", "\"veil\": 0.3", "\"falls\": 12", "\"tint\": \"part\"" }) refused("el.row", $"\"states\": {{\"chosen\": {{{moves}}}}}", "would move");
        refused("steps.target", "\"with\": {\"beside\": 4}", "from 24 to 240"); refused("el.sheet", "\"with\": {\"veil\": 1}", "0 to 0.8"); refused("el.sheet", "\"with\": {\"falls\": 400}", "0 to 48"); refused("el.button", "\"with\": {\"tint\": \"part\"}", "icon.command"); refused("icon.command", "\"with\": {\"tint\": \"all\"}", "tint");
        refused("el.row", "\"with\": {\"holes\": [16, 2.4]}", "source.margin"); Check(S4Recipe("icon.command", "\"with\": {\"tint\": \"part\"}").TintsPart && !S4Recipe("icon.command").TintsPart, "the tint of the one part is not read");
    }

    private static void G1cASignHasItsColourInOnePart()
    {
        Rgb words = new(.9, .9, .9), kind = new(.2, .4, .9); Rgb ink(string name) => kind; SignTone tone(SignWear wear, SignInk of) => wear.Tones.Single(one => one.Ink == of);
        SignWear worn = SignWear.Of(SignKind.Library, PartStates.Chosen, words, ink, keyed: true, part: true); Equal(tone(worn, SignInk.Ground).Colour, words); Equal(tone(worn, SignInk.Ground).Cover, 1.0); Equal(tone(worn, SignInk.Part).Colour, kind); Equal(worn.Lamp, null); Equal(worn.Cut.Lamp, 0);
        // One without such a part keeps the colour in its outline, and what works still has its lamp.
        SignWear bare = SignWear.Of(SignKind.History, PartStates.Chosen, words, ink, keyed: true); Equal(tone(bare, SignInk.Ground).Colour, kind); Equal(bare.Lamp, null); Equal(SignWear.Of(SignKind.History, PartStates.Busy, words, ink, keyed: true).Lamp, SignLamp.Waits);
        // In a style that says nothing of it, all is as it was.
        SignWear old = SignWear.Of(SignKind.Library, PartStates.Chosen, words, ink); Equal(tone(old, SignInk.Ground).Colour, kind); Equal(tone(old, SignInk.Ground).Cover, SignWear.Ground); Equal(old.Lamp, SignLamp.On);
    }

    private static void G1cEverySignKeepsTheColourOfItsKind()
    {
        StyleLook look = G1bLook(); Check(G1bRecipe(look, "icon.command").TintsPart, "the signs of the style are tinted as those of plain"); var found = new List<string>(); int seen = 0;
        foreach (string meaning in S6Meanings) foreach (int size in new[] { 16, 24 })
        {
            SignDrawing sign = S6Sign(meaning, size, G1); if (sign.Kind is SignKind.None or SignKind.Sign or SignKind.Glyph) continue;
            seen++; bool part = sign.Shapes.Any(one => one.Ink == SignInk.Part); Rgb kind = look.Ink("kind." + sign.Kind.ToString().ToLowerInvariant()); SignWear wear = SignWear.Of(sign.Kind, PartStates.Rest, look.Ink("ink.primary"), look.Ink, keyed: true, part: part);
            if (!wear.Tones.Any(tone => tone.Colour == kind && sign.Shapes.Any(one => one.Ink == tone.Ink))) found.Add($"{meaning} at {size} has no colour"); if (Oklch.Contrast(kind, look.Ink("ground.icon")) is var ratio && ratio < 3) found.Add(FormattableString.Invariant($"kind.{sign.Kind}: {ratio:0.00}"));
        }
        Equal(string.Join("; ", found.Distinct()), ""); Check(seen > 60, seen + " signs only");
    }

    // The place of the lamp is there when it is out: a hole, and the lamp stands in it.
    private static void G1cAToolHasOneLamp()
    {
        JsonNode says = G1File["forms"]!["tools.key"]!, hole = says["with"]!["spot"]!, lamp = says["states"]!["chosen"]!["spot"]!; Equal(hole["material"]!.GetValue<string>(), "hole"); Equal(lamp["material"]!.GetValue<string>(), "lamp");
        foreach (string at in new[] { "size", "right", "top" }) Equal((double)lamp[at]!, (double)hole[at]!, at);
        ControlRecipe key = G1bRecipe(G1bLook(), "tools.key"); var size = new PartSize(38, 38); Check(S4Shape(key, PartStates.Rest, size) != S4Shape(key, PartStates.Chosen, size), "a tool that is open looks like one that is not");
    }

    private static void G1cTheMarginHasAHoleForEachLine()
    {
        foreach (double text in new[] { 1, 1.5 })
        {
            StyleLook look = G1bLook(text: text); var (wide, radius) = G1bRecipe(look, "source.margin").Holes ?? throw new Exception("the margin has no holes"); Check(Math.Abs(radius - 2.4 * text) < .01 && wide >= 6 * radius, FormattableString.Invariant($"a hole of {radius} in a strip of {wide}"));
            // Also the octagon of a wrong line, which is the largest, stands clear of the next one: a line of code is 1.3 of its letters.
            Check(2 * 1.7 * radius < 1.3 * 12.5 * text - 2, "two wrong lines touch"); Check(Oklch.Contrast(look.Ink("severity.error"), look.Ink("ground.control")) >= 2, "a wrong line is not seen on the strip");
        }
    }

    private static void G1cTheGripOfABarGrowsUnderThePointer()
    {
        // 4 px wide at rest and 6 under the pointer, in a bar that is as wide in both.
        ControlRecipe bar = G1bRecipe(G1bLook(), "el.scroll"); double wide(PartStates on) => 10 - 2 * bar.Layers(ControlPiece.Grip, on)[0](10, 60).Wish.Numbers["inset"][0];
        Equal($"{wide(PartStates.Rest)} {wide(PartStates.Hover)} {wide(PartStates.Pressed)}", "4 6 6");
    }

    private static void G1cNoAnswerThatLosesIsBright()
    {
        SolveQuestion of(string row, string? puzzle, params Loss[] drops) => new(SolveAsks.Row, row, "?", new[] { "" }, new[] { "Yes", "Cancel" }) { Puzzle = puzzle, Drops = drops };
        Check(of(SessionLifecycle.New, SessionLifecycle.Standard).Leads, "a new solve that gives nothing up has no bright key"); Check(!of("record.export", null).Leads, "a file that is replaced has the bright key");
        Check(!of(SessionLifecycle.New, SessionLifecycle.Standard, new Loss("3 steps")).Leads, "a new solve that loses the steps has the bright key");
    }

    private static void G1cAPageSaysItsNameLarge()
    {
        foreach (double text in new[] { 1, 1.5 }) Equal(G1bRecipe(G1bLook(text: text), "piece").Letters, (int)Math.Round(25 * text));
        foreach (string one in new[] { "console.line", "el.list" }) G1bRecipe(G1bLook(), one);
        Check(G1cNumber("el.list", "letters") < G1cNumber("el.button", "letters"), "the words over a group are as large as its rows");
    }
}
