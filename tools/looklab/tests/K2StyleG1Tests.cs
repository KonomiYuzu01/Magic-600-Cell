using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using Magic600.Chrome;

// G1 of the styles: `graphite`, one block in which what is read is a well and what is pressed is a key (GRAPHITE.1 to .3 and .25), and the way
// that the window puts a style on (Model/Style/StyleOn.cs). What must never happen: a value of the file that nobody hears is left out, two
// meanings that look alike, words that are not read on their ground, a window that is another one after the way back, a picture baked twice, a
// broken file that takes the window along, and a style in a unit of a solver run. The card's half is app/Live/K2GraphiteUi.cs.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2StyleG1Tests() => new Action[]
    {
        G1TheFileIsTakenWhole, G1EveryNameIsAskedAndNothingIsMissingTwice, G1NoTwoMeaningsLookAlike, G1WordsAreReadOnTheirGround, G1EveryPieceHasItsPicture,
        G1ThereAndBackChangesNothing, G1WhatThePersonHasOnIsFollowed, G1ABrokenFileLeavesPlainWhole, G1AnUnknownStyleIsSaidOnce, G1AUnitStaysPlain,
        G1AWellHoldsItsViewsAndCoversNothing, G1TheStickersTakeTheirColours,
    }.Select(run => (run.Method.Name, run));

    private const string G1 = "graphite", G1Style = "graphite/style.json";
    private static readonly Lazy<string> G1Read = new(() => Read("data/design/styles/" + G1Style));
    private static JsonObject G1File => JsonNode.Parse(G1Read.Value)!.AsObject();
    private static StyleResolver G1Styles(List<string> said, List<string>? noted = null, string? text = null, List<string>? read = null)
    {
        var files = new Dictionary<string, string?> { [G1Style] = text ?? G1Read.Value };
        foreach (string file in Directory.GetFiles(FileAt("data/design/styles/graphite/scenes"), "*.json")) files[G1 + "/scenes/" + Path.GetFileName(file)] = File.ReadAllText(file);
        StyleResolver styles = S1Styles(files, said, noted, false, read);
        styles.Makers["nine"] = (part, form, look) => new G1Nine(ControlRecipe.Read(part, form, look)); return styles;
    }
    // The form of a control without the window: it is right when its recipe can be read.
    private sealed record G1Nine(ControlRecipe Recipe) : IPartForm
    {
        public PartOutline Outline(PartSize size) => PartOutline.Box(size);
        public IReadOnlyList<PaneRect> Room(PartSize size) => new[] { new PaneRect(0, 0, size.Width, size.Height) };
        public PartPoint Point(string name, PartSize size) => new(size.Width / 2f, size.Height / 2f);
    }
    private static TokenSet G1Tokens(string theme = "graphite", bool high = false, double text = 1, string? density = null, bool still = false) =>
        new(Design, Themes().First(one => one.Id == theme), density ?? Design.ShippedDensity, text, null, null, high) { ReducedMotion = still };
    private static IEnumerable<TokenSet> G1Ways() { foreach (string theme in new[] { "graphite", "paper" }) foreach (bool high in new[] { false, true }) foreach (string density in Design.Densities) yield return G1Tokens(theme, high, density == Design.Densities[^1] ? 1.5 : 1, density); }
    private static string G1Hex(Rgb c) => "#" + string.Concat(new[] { c.R, c.G, c.B }.Select(one => ((int)Math.Round(one * 255)).ToString("x2", CultureInfo.InvariantCulture)));

    // Nothing of the file is refused, replaced by plain's or left out in silence, whatever the person has on; with the light theme it stands in its own.
    private static void G1TheFileIsTakenWhole()
    {
        var said = new List<string>(); StyleResolver styles = G1Styles(said); Equal(styles.Why(G1), null);
        foreach (TokenSet on in G1Ways())
        {
            StyleLook look = styles.Look(G1, on); Equal((look.Name, look.Corner, look.Lines, look.Tokens.Theme.Id), (G1, "round", true, "graphite"));
            foreach (var (name, value) in G1File["inks"]!.AsObject())
            {
                JsonNode says = on.HighContrast && G1File["high"]![name] is { } strong ? strong : value!; if (says is not JsonObject own || !own.ContainsKey("L")) continue;
                Equal(G1Hex(look.Ink(name)), G1Hex(new Oklch((double)own["L"]!, (double)own["C"]!, (double)own["h"]!).ToSrgb()), name);
            }
        }
        Equal(string.Join("; ", said), "");
    }

    // Every name of plain has an answer here, and what is asked again says nothing again.
    private static void G1EveryNameIsAskedAndNothingIsMissingTwice()
    {
        var said = new List<string>(); var noted = new List<string>(); StyleResolver styles = G1Styles(said, noted);
        foreach (TokenSet on in new[] { G1Tokens(), G1Tokens(high: true), G1Tokens() })
        {
            StyleLook look = styles.Look(G1, on); S1All(look); foreach (string material in G1File["materials"]!.AsObject().Select(one => one.Key)) Check(look.Material(material) != null, "no material " + material);
            foreach (string part in G1File["forms"]!.AsObject().Select(one => one.Key)) Check(look.Form(part).GetType().Name != "PlainForm" || G1File["forms"]![part]!["kind"]!.GetValue<string>() != "nine", part + " is plain's");
        }
        // Without the window nobody has registered the forms in code.
        Check(said.Concat(noted).GroupBy(one => one).All(one => one.Count() == 1), "said twice: " + string.Join("; ", said.Concat(noted).GroupBy(one => one).Where(one => one.Count() > 1).Select(one => one.Key)));
        Equal(string.Join("; ", said.Where(one => !one.Contains(" make", StringComparison.Ordinal))), "");
    }

    private sealed record G1Row(string Id, string Use, string[] Places, string? Family, string? Same, string? By);
    private static G1Row[] G1Table(out Dictionary<string, string> grounds)
    {
        using JsonDocument table = JsonDocument.Parse(Repo("docs/architecture/1.0/design/colour-meanings.json")); string? text(JsonElement of, string key) => of.TryGetProperty(key, out JsonElement one) && one.ValueKind == JsonValueKind.String ? one.GetString() : null;
        grounds = table.RootElement.GetProperty("places").EnumerateArray().ToDictionary(one => text(one, "id")!, one => text(one, "ground")!);
        return table.RootElement.GetProperty("rows").EnumerateArray().Select(one => new G1Row(text(one, "id")!, text(one, "use")!, one.GetProperty("places").EnumerateArray().Select(at => at.GetString()!).ToArray(), text(one, "family"), text(one, "same_as"),
            one.GetProperty("carrier") is { ValueKind: JsonValueKind.Object } carrier ? text(carrier, "by") + ": " + text(carrier, "is") : null)).Where(one => S1Keys("inks").Contains(one.Id)).ToArray();
    }

    // The bars of the colour table, for the inks that this style draws with: .09 in normal sight and .045 in each simulated one, where nothing else carries the meaning.
    private static void G1NoTwoMeaningsLookAlike()
    {
        G1Row[] rows = G1Table(out _).Where(one => one.Use is not ("ground" or "line")).ToArray(); var found = new List<string>();
        foreach (bool high in new[] { false, true })
        {
            StyleLook look = G1Styles(new()).Look(G1, G1Tokens(high: high));
            for (int i = 0; i < rows.Length; i++) for (int j = i + 1; j < rows.Length; j++)
            {
                G1Row a = rows[i], b = rows[j]; bool family = a.Family != null && a.Family == b.Family; if (!a.Places.Intersect(b.Places).Any() || a.Same == b.Id || b.Same == a.Id || !family && a.By != null && b.By != null && a.By != b.By) continue;
                foreach (string sight in ColourMetric.Visions)
                    if (ColourMetric.Distance(ColourMetric.Simulate(look.Ink(a.Id), sight), ColourMetric.Simulate(look.Ink(b.Id), sight)) is var far && far < (sight == "normal" ? .09 : .045)) found.Add(FormattableString.Invariant($"{a.Id} and {b.Id} {far:0.000} ({sight})"));
            }
        }
        Equal(string.Join("; ", found), "");
    }

    // 4.5 for words and 3 for marks on the ground of every place where the meaning stands, and the words of a control on each of its faces.
    private static void G1WordsAreReadOnTheirGround()
    {
        G1Row[] rows = G1Table(out Dictionary<string, string> grounds); var found = new List<string>();
        foreach (bool high in new[] { false, true })
        {
            StyleLook look = G1Styles(new()).Look(G1, G1Tokens(high: high));
            foreach (G1Row row in rows.Where(one => one.Use is "text" or "mark")) foreach (string place in row.Places)
                if (grounds[place] is var ground && S1Keys("inks").Contains(ground) && Oklch.Contrast(look.Ink(row.Id), look.Ink(ground)) is var ratio && ratio < (row.Use == "text" ? 4.5 : 3)) found.Add(FormattableString.Invariant($"{row.Id} on {ground} {ratio:0.00}"));
            foreach (string element in new[] { "el.button", "el.button.main", "el.button.sign", "el.choice", "el.field", "el.number", "el.text", "el.row", "el.chip", "el.sheet", "el.menu", "el.tip", "el.notice" })
            {
                if (look.Form(element) is not G1Nine { Recipe: var recipe }) { found.Add(element + " has no form"); continue; }
                foreach (PartStates state in ControlRecipe.Each.Where(one => one != PartStates.Disabled).Prepend(PartStates.Rest))
                    if (Oklch.Contrast(recipe.Words(state, look.Ink("ink.primary")) ?? look.Ink("ink.primary"), recipe.Tone(ControlPiece.Body, state)) is var ratio && ratio < 4.5) found.Add(FormattableString.Invariant($"the words of {element}, {state}: {ratio:0.00}"));
            }
        }
        Equal(string.Join("; ", found.Distinct()), "");
    }

    // Every shader that a form names is there, and every number that it gives is one of the shader's own: else the baker says it once and the piece stands flat.
    private static void G1EveryPieceHasItsPicture()
    {
        StyleLook look = G1Styles(new()).Look(G1, G1Tokens()); var found = new List<string>(); var known = new Dictionary<string, string>();
        foreach (string part in G1File["forms"]!.AsObject().Select(one => one.Key)) if (look.Form(part) is G1Nine { Recipe: var recipe })
            foreach (ControlPiece piece in Enum.GetValues<ControlPiece>()) foreach (PartStates state in ControlRecipe.Each.Prepend(PartStates.Rest)) foreach (var layer in recipe.Layers(piece, state))
            {
                BakeWish wish = layer(60, 28).Wish; if (!known.TryGetValue(wish.Shader, out string? text)) known[wish.Shader] = text = Read($"data/design/styles/materials/{wish.Shader}.gdshader");
                foreach (string number in wish.Numbers.Keys) if (!System.Text.RegularExpressions.Regex.IsMatch(text, $@"uniform \w+ {number}\b")) found.Add($"{part}: {wish.Shader} has no {number}");
            }
        Equal(string.Join("; ", found.Distinct()), ""); Check(known.ContainsKey("graphite"), "no form has the style's own material");
    }

    private static Dictionary<string, string> G1Worn() => S1All((StyleLook)PartStyles.Now);
    private static void G1Alone(Action<List<string>> run)
    {
        IPartStyle? chosen = PartStyles.Chosen; var heard = new List<string>(); void told() => heard.Add(PartStyles.Now.Name); PartStyles.Changed += told;
        try { PartStyles.Guard(null); run(heard); } finally { PartStyles.Changed -= told; if (chosen != null) PartStyles.Put(chosen); }
    }

    // Plain, graphite and plain again: each value is what it was, each file was read once, and no picture is baked twice, in one change or for a look that has the same ones.
    private static void G1ThereAndBackChangesNothing() => G1Alone(heard =>
    {
        var said = new List<string>(); var read = new List<string>(); StyleResolver styles = G1Styles(said, null, null, read); var on = new StyleOn(styles, said.Add); TokenSet tokens = G1Tokens();
        Check(on.Put(PlainStyle.Id, tokens), "plain is refused"); Dictionary<string, string> before = G1Worn(); var room = new S2Room(); var holds = new List<BakeHold>(); var keys = new HashSet<string>();
        // As in the window: the new look asks for its pictures, and the old one lets go of its own a moment later.
        void seen() { BakeHold[] old = holds.ToArray(); holds.Clear(); foreach (string part in G1File["forms"]!.AsObject().Select(one => one.Key)) if (PartStyles.Now.Form(part) is G1Nine { Recipe: var recipe }) foreach (var layer in recipe.Layers(ControlPiece.Body, PartStates.Rest)) { keys.Add(layer(60, 28).Wish.Key()); holds.Add(room.Hold(layer(60, 28).Wish)); } room.Rest(); foreach (BakeHold one in old) one.Dispose(); }
        Check(on.Put(G1, tokens), "graphite is refused"); Equal(PartStyles.Now.Name, G1); Dictionary<string, string> worn = G1Worn(); Check(worn["ink ground.body"] != before["ink ground.body"], "graphite looks like plain"); seen(); int made = room.Press.Calls.Count(one => one == "make"); Check(made > 0, "nothing is baked"); Equal(made, keys.Count, "pictures made for the different ones");
        Check(on.Put(G1, tokens), "the same again"); Check(on.Put(PlainStyle.Id, tokens), "the way back"); Equal((on.Id, PartStyles.Now.Name), (PlainStyle.Id, PlainStyle.Id));
        Check(G1Worn().OrderBy(one => one.Key).SequenceEqual(before.OrderBy(one => one.Key)), "plain is another one after graphite"); Check(on.Put(G1, tokens), "and there again"); Check(G1Worn().OrderBy(one => one.Key).SequenceEqual(worn.OrderBy(one => one.Key)), "graphite is another one the second time");
        on.Follow(G1Tokens(still: true)); seen(); Equal(room.Press.Calls.Count(one => one == "make"), made, "pictures made in all"); Equal(string.Join(" ", heard), "plain graphite plain graphite graphite"); Check(read.Count == read.Distinct().Count(), "read twice: " + string.Join(", ", read)); Equal(string.Join("; ", said), ""); foreach (BakeHold one in holds) one.Dispose();
    });

    // Theme, contrast, text size, density and reduced motion: the style that is on is put on again with them, and nothing is done where nothing changed.
    private static void G1WhatThePersonHasOnIsFollowed() => G1Alone(heard =>
    {
        var said = new List<string>(); var on = new StyleOn(G1Styles(said), said.Add); TokenSet first = G1Tokens(); on.Follow(first); Equal(heard.Count, 0); on.Put(G1, first);
        foreach (TokenSet next in new[] { G1Tokens("paper"), G1Tokens(high: true), G1Tokens(text: 1.5), G1Tokens(density: Design.Densities[0]), G1Tokens(still: true) })
        {
            int had = heard.Count; on.Follow(next); var look = (StyleLook)PartStyles.Now; Equal((look.Name, look.Tokens.HighContrast, look.Tokens.DisplayScale, look.Tokens.Density, look.Tokens.ReducedMotion, heard.Count), (G1, next.HighContrast, next.DisplayScale, next.Density, next.ReducedMotion, had + 1));
            on.Follow(next); Equal(heard.Count, had + 1, "changes for the same tokens");
        }
        on.Put(PlainStyle.Id, first); int then = heard.Count; on.Follow(G1Tokens("paper")); Equal(heard.Count, then, "plain follows the frame, and not this"); Equal(string.Join("; ", said), "");
    });

    private static void G1ABrokenFileLeavesPlainWhole() => G1Alone(heard =>
    {
        foreach (string broken in new[] { "{", G1Read.Value.Replace("\"ink.primary\"", "\"ink.first\"", StringComparison.Ordinal), G1Read.Value.Replace("\"version\": 1", "\"version\": 2", StringComparison.Ordinal), "" })
        {
            var said = new List<string>(); StyleResolver styles = G1Styles(said, null, broken); var on = new StyleOn(styles, said.Add); TokenSet tokens = G1Tokens(); on.Put(PlainStyle.Id, tokens); Dictionary<string, string> before = G1Worn();
            Check(!on.Put(G1, tokens), "a broken file is put on"); on.Put(G1, tokens); on.Follow(G1Tokens(high: true)); Equal((on.Id, PartStyles.Now.Name, said.Count), (PlainStyle.Id, PlainStyle.Id, 1), string.Join("; ", said));
            Check(said[0].Contains("graphite", StringComparison.Ordinal) && said[0].Contains("cannot be used", StringComparison.Ordinal), said[0]); Check(G1Worn().OrderBy(one => one.Key).SequenceEqual(before.OrderBy(one => one.Key)), "plain is not whole");
        }
    });

    private static void G1AnUnknownStyleIsSaidOnce() => G1Alone(heard =>
    {
        var said = new List<string>(); var on = new StyleOn(G1Styles(said), said.Add); TokenSet tokens = G1Tokens(); on.Put(PlainStyle.Id, tokens); foreach (string id in new[] { "granite", "granite", "../plain" }) Check(!on.Put(id, tokens), id + " is put on");
        Equal((said.Count, PartStyles.Now.Name, heard.Count), (2, PlainStyle.Id, 1), string.Join("; ", said));
        // A style that is on stays when the next one cannot be used.
        on.Put(G1, tokens); Check(!on.Put("granite", tokens), "granite"); Equal((on.Id, PartStyles.Now.Name), (G1, G1));
    });

    // M600_STYLE: nothing, a style, and a unit of a solver run, which has the window that it is scored in.
    private static void G1AUnitStaysPlain()
    {
        Equal(StyleOn.Asked(null, null), (null, null)); Equal(StyleOn.Asked("", "1"), (null, null)); Equal(StyleOn.Asked(" graphite ", null), ("graphite", null)); Equal(StyleOn.Asked("graphite", ""), ("graphite", null));
        foreach (string unit in new[] { "1", "0", "yes" }) { var (id, why) = StyleOn.Asked("graphite", unit); Equal(id, null); Check(why!.Contains("M600_STYLE", StringComparison.Ordinal) && why.Contains("unit", StringComparison.Ordinal), why); }
    }

    // The two views stand in one well. It lies round their openings, on the ground beside them, and never reaches into another seat's words.
    private static void G1AWellHoldsItsViewsAndCoversNothing()
    {
        StyleLook look = G1Styles(new()).Look(G1, G1Tokens()); PlanSet plain = PlanSet.Load(FileAt("data/design/styles/plain/plans.json")), set = PlanSet.Load(FileAt("data/design/styles/graphite/plans.json"), plain);
        foreach (Room room in Rooms.All) foreach (PlanWindow window in PlanSet.Tried)
        {
            Places places = set.Lay(set.Fit(set.Of(room, false), window), window, look); IReadOnlyList<PaneRect> wells = BlockGround.Wells(places); string at = $"{room} in {window.Width} by {window.Height}";
            foreach (Place view in places.Views) Equal(wells.Count(well => well.X <= view.At.X && well.Y <= view.At.Y && well.Right >= view.At.Right && well.Bottom >= view.At.Bottom), 1, at + ": wells round " + view.Parts.FirstOrDefault());
            foreach (PaneRect well in wells) foreach (Place other in places.All.Where(one => !places.Views.Contains(one) && one.Seat.Id != Magic600.Chrome.Seats.Band && one.Z >= 0)) if (places.Views.All(view => view.On == null && other.On == null)) Check(!well.Overlaps(other.At), $"{at}: a well of {well} reaches into {other.Seat.Id} at {other.At}");
            if (room == Room.Solve && window.Width == 1920) Equal(wells.Count, 1, at);
            // Asked again it is the same, so nothing is drawn anew.
            Check(wells.SequenceEqual(BlockGround.Wells(places)), at);
        }
    }

    // GRAPHITE.25: the palette by its name, and the three steps of what the filter leaves out.
    private static void G1TheStickersTakeTheirColours()
    {
        StylePuzzle puzzle = ((StyleLook)G1Styles(new()).Look(G1, G1Tokens())).Puzzle ?? throw new Exception("the style says nothing of the stickers"); Equal(puzzle.Palette, G1);
        Equal(string.Join(" ", G1File["puzzle"]!["left_out"]!.AsObject().Select(one => one.Key)), "thin outlined gone");
    }
}
