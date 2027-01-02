using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using Magic600.Chrome;

// G1b of the styles: the keys and the lines of `graphite` (GRAPHITE.4 and .5). What must never happen: a state that looks like another one, words that
// are not read in one of them, a word that moves when its key is pressed, a key too small for a finger, a control of the bar that nobody finds any more,
// and a fault in what is said of the bar that takes the window along. The half that needs a window is app/Live/K2GraphiteLinesUi.cs.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2StyleG1bTests() => new Action[]
    {
        G1bEveryControlHasEachOfItsStates, G1bTheWordsAreReadInEveryState, G1bNoWordMovesInAState, G1bEveryKeyIsLargeEnough, G1bAProgressSaysNoMoreThanIsDone, G1bTheBarIsSaidOrPlains, G1bTheFieldSaysTheTipOfItsKey,
    }.Select(run => (run.Method.Name, run));

    private static readonly string[] G1bLines = { "bar.rooms", "bar.clock", "bar.finder", "bar.changes", "keys.key", "tools.key", "band", "window.mark" };
    private static StyleLook G1bLook(bool high = false, double text = 1) => G1Styles(new()).Look(G1, G1Tokens(high: high, text: text));
    private static ControlRecipe G1bRecipe(StyleLook look, string element) => look.Form(element) is G1Nine { Recipe: var recipe } && recipe.Element == element && G1File["forms"]!.AsObject().ContainsKey(element) ? recipe : throw new Exception(element + " has no form of its own");

    private static void G1bEveryControlHasEachOfItsStates()
    {
        var found = new List<string>(); int seen = 0;
        foreach (bool high in new[] { false, true }) foreach (string element in S4Elements.Except(ControlSlots.Sheets).Concat(G1bLines))
        {
            StyleLook look = G1bLook(high); ControlRecipe recipe = G1bRecipe(look, element); BenchPart part = S3Parts.Value.All.First(one => one.Id == element); PartSize size = part.Sizes(1)[1]; var had = new Dictionary<string, PartStates>(StringComparer.Ordinal);
            foreach (PartStates state in part.States) { seen++; string shape = S4Shape(recipe, state, size); if (!had.TryAdd(shape, state)) found.Add($"{element}: {state} looks like {had[shape]} without colour"); }
        }
        Equal(string.Join("; ", found.Distinct()), ""); Check(seen > 200, seen + " states only");
    }

    // On the ground that the words lie on in that state: the face of a key, the block where a key has none, the tray of the rooms.
    private static void G1bTheWordsAreReadInEveryState()
    {
        var found = new List<string>();
        foreach (bool high in new[] { false, true })
        {
            StyleLook look = G1bLook(high);
            foreach (string element in new[] { "el.button", "el.button.main", "el.button.sign", "el.choice", "el.chip", "el.field", "el.number", "el.text", "el.row" }.Concat(G1bLines))
            {
                ControlRecipe recipe = G1bRecipe(look, element); bool bare = G1File["forms"]![element]!["with"]?["bare"] != null, key = G1File["forms"]![element]!["material"]!.GetValue<string>() == "key";
                foreach (PartStates state in ControlRecipe.Each.Prepend(PartStates.Rest))
                {
                    bool off = state == PartStates.Disabled; Rgb ground = bare && state != PartStates.Chosen ? look.Ink("ground.icon") : key && off ? look.Ink("ground.body") : recipe.Tone(ControlPiece.Body, state), words = recipe.Words(state, look.Ink("ink.primary")) ?? look.Ink("ink.primary");
                    if (Oklch.Contrast(words, ground) is var ratio && ratio < (off && !high ? 3 : 4.5)) found.Add(FormattableString.Invariant($"{element}, {state}, {(high ? "high" : "usual")}: {ratio:0.00}"));
                }
            }
        }
        Equal(string.Join("; ", found.Distinct()), "");
    }

    private static void G1bNoWordMovesInAState()
    {
        // The size of the letters is the same in every state, as the room round them is: a style that says another one for a press is refused.
        foreach (string moves in new[] { "\"letters\": 15", "\"weight\": 600", "\"room\": [9, 9, 9, 9]" })
            try { S4Recipe("el.button", $"\"states\": {{\"pressed\": {{{moves}}}}}"); throw new Exception($"a pressed key with {moves} is taken"); } catch (Exception error) when (error.Message.Contains("would move", StringComparison.Ordinal)) { }
        foreach (double text in new[] { 1, 1.5 }) foreach (string element in new[] { "el.button", "el.button.sign", "el.choice", "keys.key", "bar.rooms" })
        {
            ControlRecipe recipe = G1bRecipe(G1bLook(text: text), element); double says = (double)G1File["forms"]![element]!["with"]!["letters"]!; Equal(recipe.Letters, (int)Math.Round(says * text), element); Check(recipe.Heavy, element + " is written thin");
        }
        Equal(S4Recipe("el.button").Letters, null);
    }

    // A progress is a row of holes: a pin as soon as there is anything, and no full row before it is done.
    private static void G1bAProgressSaysNoMoreThanIsDone()
    {
        foreach (double text in new[] { 1, 1.5 })
        {
            ControlRecipe row = G1bRecipe(G1bLook(text: text), "el.progress"); double whole = 120 * text; Equal(row.InRow(whole), 20);
            Equal(string.Join(' ', new[] { 0, .001, .5, .99, 1 }.Select(done => row.Pins(done * whole, whole))), "0 1 10 19 20");
        }
        foreach (string wrong in new[] { "[3, 1.6]", "[6]", "6", "[6, 0]" }) try { S4Recipe("el.progress", $"\"with\": {{\"holes\": {wrong}}}"); throw new Exception($"holes of {wrong} are taken"); } catch (Exception error) when (error.Message.Contains("holes are those of", StringComparison.Ordinal)) { }
        try { S4Recipe("el.button", "\"with\": {\"holes\": [6, 1.6]}"); throw new Exception("a button takes holes"); } catch (Exception error) when (error.Message.Contains("holes are those of", StringComparison.Ordinal)) { }
    }

    // At least 44 by 22 for a key with two letters, 24 for a sign of 16, and the cap of the last line is 18 high (GRAPHITE.4).
    private static void G1bEveryKeyIsLargeEnough()
    {
        foreach (double text in new[] { 1, 1.5 })
        {
            StyleLook look = G1bLook(text: text); BakeEdges room(string element) => G1bRecipe(look, element).Room ?? throw new Exception(element + " has no room"); double line(string element) => Math.Ceiling(1.3 * G1bRecipe(look, element).Letters!.Value); double two(string element) => 1.1 * G1bRecipe(look, element).Letters!.Value;
            void least(string element, double wide, double high, double inside, double tall) { BakeEdges at = room(element); Check(at.Left + at.Right + inside >= wide * text - .5 && at.Top + at.Bottom + tall >= high * text - .5, FormattableString.Invariant($"{element} at {text} is {at.Left + at.Right + inside} by {at.Top + at.Bottom + tall}")); }
            least("el.button", 44, 22, two("el.button"), line("el.button")); least("el.choice", 44, 22, two("el.choice"), line("el.choice")); least("el.button.sign", 24, 24, 16 * text, 16 * text); least("keys.key", 16, 18, .6 * G1bRecipe(look, "keys.key").Letters!.Value, line("keys.key"));
            BakeEdges small = G1bRecipe(look, "el.button.sign").Small ?? throw new Exception("there is no small key"); double tall = small.Top + small.Bottom + line("el.button.sign"); Check(tall >= 22 * text - .5 && tall <= 24 * text + .5, $"a small key at {text} is {tall} high");
            Check(room("keys.key").Top + room("keys.key").Bottom + line("keys.key") <= 20 * text, "a cap of the last line is higher than the line");
        }
    }

    private static void G1bTheBarIsSaidOrPlains()
    {
        BarSays says = BarSays.Read(JsonSerializer.SerializeToElement(G1File["forms"]!["bar"]!["with"]!["bar"])); Check(says.High >= 22 && says.Finder > 0 && says.Folds.Count > 0 && says.Signs.Count > 0, "the bar of graphite says nothing"); Check(!says.Folds.Intersect(says.Signs).Any(), "what is behind the last key needs no sign");
        foreach (string wrong in new[] { "{\"hight\": 30}", "{\"high\": 4}", "{\"rooms\": 2}", "{\"folds\": [\"FindButton\"]}", "{\"folds\": [\"TimerCell\"]}", "{\"folds\": [\"NoCoreChip\"]}", "{\"folds\": [\"a\", \"a\"]}", "{\"signs\": \"all\"}", "[]" })
            using (JsonDocument read = JsonDocument.Parse(wrong)) try { BarSays.Read(read.RootElement); throw new Exception("taken: " + wrong); } catch (FormatException) { }
        try { BarSays.Read(null); throw new Exception("nothing is taken"); } catch (FormatException) { }
    }

    private static void G1bTheFieldSaysTheTipOfItsKey()
    {
        // The bar stays while the host writes its signs again (ChromeFrame.OnLook), so it hears of both looks that the host hears of: else the field has the key's own sign and name over its words.
        string laid = Read("app/Chrome/Ui/Style/Forms/graphite/Bar.cs"); foreach (string hears in new[] { "Recoloured", "Redressed" }) Check(laid.Contains($"bar.Frame.{hears} += Queue;", StringComparison.Ordinal) && laid.Contains($"bar.Frame.{hears} -= Queue;", StringComparison.Ordinal), "the bar does not hear of it: " + hears);
        Equal(BarSays.Field("Find a command (Ctrl+K)"), ("Find a command", "Ctrl K")); Equal(BarSays.Field("Find a command (Space, Ctrl+K)"), ("Find a command", "Ctrl K")); Equal(BarSays.Field("Find a command"), ("Find a command", "")); Equal(BarSays.Field("Find a command ()"), ("Find a command", "")); Equal(BarSays.Field(""), ("", ""));
    }
}
