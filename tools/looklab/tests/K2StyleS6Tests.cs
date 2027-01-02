using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using Magic600.Chrome;

// S6 of the styles (docs/progress/1.0/k2-round/S6.md): the signs. What must never happen: an empty square or nothing where a sign was; a sign for
// another meaning; a size of the text or of the system at which a sign is gone or cut; a broken icons.json that keeps the window from opening.
internal static partial class Program
{
    private static IEnumerable<(string Name, Action Run)> K2StyleS6Tests() => new Action[]
    {
        S6EveryMeaningIsDrawnAtEverySize, S6NoSignIsCut, S6NoTwoSignsAreAlikeInOneInk, S6AKindIsToldByItsGround, S6ALineIsSharpAtEveryScale, S6ABrokenFileLeavesTheFamily, S6AMeaningHasItsOwnDrawingOrNone,
        S6AStyleSaysOnlyWhatDiffers, S6NoStateLooksLikeAnother, S6ADisabledSignKeepsItsOutline, S6TheFourLampsDiffer, S6TheFourWarningsDifferAt12, S6AMathematicalSignIsTheSameInAllFamilies, S6TheSheetKeepsEverySign,
        S6EveryMeaningHasALabel, S6ASignFollowsItsKey, S6TheWayBackAndForwardIsReadWithoutARound,
    }.Select(run => (run.Method.Name, run));

    private static readonly string[] S6Families = { "plain", "graphite", "paper" };
    // What icon.small, icon.medium and icon.large are at the three densities, from text size 1 and a screen of 100 % to 1.5 on one of 200 %.
    private static readonly int[] S6Sizes = { 10, 12, 13, 14, 15, 16, 18, 20, 21, 24, 25, 28, 30, 36, 48 };
    private static readonly Lazy<SignBook> S6Book = new(() => new SignBook(path => Read("data/design/styles/" + path), why => throw new Exception(why)));
    private static IReadOnlyCollection<string> S6Meanings => IconSet.Parse(Read("data/design/icons.json")).Icons.Keys.ToArray();
    private static string[] S6Chain(string family) => family == "plain" ? Array.Empty<string>() : new[] { family };
    private static SignDrawing S6Sign(string meaning, int size, string family = "plain") => S6Book.Value.Of(meaning, size, S6Chain(family)) ?? throw new Exception($"{family} has no {meaning}");

    // The pixels that a sign covers in one ink, from a quarter of a pixel on, as tools/design/check_signs.py counts them.
    private static HashSet<int> S6Mask(SignPicture sign, Func<int, bool>? inks = null)
    {
        var all = new HashSet<int>();
        for (int at = 0; at < sign.Side * sign.Side; at++) if (Enumerable.Range(0, 4).Where(inks ?? (_ => true)).Sum(ink => sign.Inks[ink]?[at] ?? 0) >= 64) all.Add(at);
        return all;
    }
    private static string S6Way(SignDrawing sign) => string.Join(" ", sign.Shapes.Select(shape => $"{shape.Ink}{shape.Fill}{shape.Closed}{string.Join(",", shape.Way)}"));
    private static double S6Apart(HashSet<int> a, HashSet<int> b) { int both = a.Count(b.Contains), either = a.Count + b.Count - both; return either == 0 ? 0 : (either - both) / (double)either; }

    private static void S6EveryMeaningIsDrawnAtEverySize()
    {
        foreach (string family in S6Families) foreach (string meaning in S6Meanings) foreach (int size in S6Sizes) foreach (SignCut cut in size is 12 or 20 ? new[] { default, new SignCut(true, 0), new SignCut(false, 1), new SignCut(false, 3) } : new SignCut[] { default })
        {
            int seen = S6Mask(SignPress.Press(S6Sign(meaning, size, family), size, cut)).Count;
            Check(seen >= size * (cut == default ? 1 : cut.Outline ? .8 : .45), $"{meaning} of {family} at {size} pixels ({cut}) covers {seen} pixels");
        }
    }

    private static void S6NoSignIsCut()
    {
        foreach (string family in S6Families) foreach (string meaning in S6Meanings) foreach (int size in S6Sizes)
        {
            SignPicture sign = SignPress.Press(S6Sign(meaning, size, family), size); int last = sign.Side - 1;
            for (int i = 0; i <= last; i++) foreach (int at in new[] { i, last * sign.Side + i, i * sign.Side, i * sign.Side + last })
                Check(sign.Inks.All(ink => ink == null || ink[at] == 0), $"{meaning} of {family} at {size} pixels goes over the edge of its picture");
        }
    }

    private static void S6NoTwoSignsAreAlikeInOneInk()
    {
        // The simple drawings are measured by check_signs.py at 12 and 16; here stands what the window makes of them, and the full ones.
        foreach (string family in S6Families) foreach (int size in new[] { 12, 14, 16, 20, 24 }) foreach (bool off in new[] { false, true })
        {
            var all = S6Meanings.Select(meaning => (meaning, S6Mask(SignPress.Press(S6Sign(meaning, size, family), size, new SignCut(off, 0))))).ToArray();
            for (int i = 0; i < all.Length; i++) for (int j = i + 1; j < all.Length; j++)
                Check(S6Apart(all[i].Item2, all[j].Item2) is var apart && apart >= .08, $"{all[i].meaning} and {all[j].meaning} of {family} differ at {size} pixels in {apart:P0} only{(off ? " when they are off" : "")}");
        }
    }

    private static void S6AKindIsToldByItsGround()
    {
        SignKind[] kinds = { SignKind.History, SignKind.Library, SignKind.Script, SignKind.Look, SignKind.Preview, SignKind.Protect };
        foreach (string family in S6Families) foreach (int size in new[] { 12, 24 })
        {
            var grounds = S6Meanings.Select(meaning => S6Sign(meaning, size, family)).Where(sign => kinds.Contains(sign.Kind)).ToLookup(sign => sign.Meaning.StartsWith("layer.", StringComparison.Ordinal) && sign.Meaning != "layer.cycle" ? "layer" : sign.Meaning is "history.undo" or "history.redo" or "history.roll" ? "way" : sign.Kind.ToString(), sign => S6Mask(SignPress.Press(sign with { Shapes = sign.Shapes.Where(shape => shape.Ink == SignInk.Ground).ToArray() }, size)));
            // The five layers of the view stand on a line and not in the eye field: of their kind, and on one ground of their own. So do the three that go
            // back and forward, whose round would be stronger than their arrow.
            foreach (string kind in kinds.Select(one => one.ToString()).Append("layer").Append("way")) Check(grounds[kind].Any() && grounds[kind].All(one => S6Apart(one, grounds[kind].First()) < .02), $"the signs of {kind} in {family} have more than one ground");
            foreach (var a in grounds) foreach (var b in grounds.Where(b => string.CompareOrdinal(b.Key, a.Key) > 0)) Check(S6Apart(a.First(), b.First()) > .3, $"the grounds of {a.Key} and {b.Key} in {family} are alike");
        }
    }

    private static void S6ALineIsSharpAtEveryScale()
    {
        // icon.small in the three densities at 1.0, 1.25, 1.5 and 2.0: an upright line has one row of pixels that it covers whole.
        foreach (int size in new[] { 12, 15, 18, 24, 14, 21, 28, 16, 20, 32 }) foreach (string meaning in new[] { "pane.close", "panel.library", "fold.open", "workspace.reset", "tool.layout", "glyph.target", "kind.view", "search" })
        {
            SignPicture sign = SignPress.Press(S6Sign(meaning, size), size); if (!S6Sign(meaning, size).Shapes.Any(shape => !shape.Fill && shape.Way.Any(seg => seg.Radius == 0 && (seg.From.X == seg.To.X || seg.From.Y == seg.To.Y)))) continue;
            int most = Enumerable.Range(0, sign.Side * sign.Side).Max(at => sign.Inks.Sum(ink => ink?[at] ?? 0)); Check(most >= 230, $"{meaning} at {size} pixels has no pixel that is more than {most / 255.0:P0} covered");
        }
        // And a line of one width is one width: the two sides of a box are covered alike.
        foreach (int size in new[] { 12, 15, 18, 20, 21, 24, 28 })
        {
            double pen = 1.25 * size / 16; SignDrawing box = new("box", SignKind.None, 16, 1.25, SignEnds.Butt, SignCorner.Miter, new[] { S6Box(2, 3, 13, 14) }); SignPicture sign = SignPress.Press(box, size); int row = sign.Pad + size / 2;
            byte[] ink = sign.Inks[0]!; int[] across = Enumerable.Range(0, sign.Side).Select(x => (int)ink[row * sign.Side + x]).ToArray(), sides = { across[..(sign.Side / 2)].Max(), across[(sign.Side / 2)..].Max() };
            Check(Math.Abs(sides[0] - sides[1]) <= 2 && Math.Abs(across.Sum() / 255.0 - 2 * pen) < .1, $"at {size} pixels the sides of a box are {string.Join(" ", across)}");
        }
    }
    private static SignShape S6Box(double x0, double y0, double x1, double y1)
    {
        SignPoint[] at = { new(x0, y0), new(x1, y0), new(x1, y1), new(x0, y1) };
        return new SignShape(SignInk.Ink, false, true, null, at.Select((from, i) => SignSeg.Line(from, at[(i + 1) % 4])).ToArray());
    }

    private static void S6ASignFollowsItsKey()
    {
        // GRAPHITE.4: a key of 24 has a sign of 16, one of 38 a sign of 22; and the same on a screen of 125, 150 and 200 %.
        foreach (var (key, own, size) in new[] { (24, 16, 16), (38, 16, 22), (28, 16, 18), (46, 16, 25), (30, 20, 20), (48, 20, 28), (36, 24, 24), (57, 24, 33), (76, 32, 44) }) Equal(SignBook.InKey(key, own), size);
        // A key that is smaller than its sign asks for, or has no size yet, changes nothing; and a sign leaves room round itself in any key.
        foreach (int own in new[] { 12, 14, 16, 20, 24, 32 }) foreach (double key in new[] { 0, 1, own, own * 1.4, double.NaN }) Equal(SignBook.InKey(key, own), own);
        foreach (int own in new[] { 12, 16, 24 }) for (int key = (int)(own * 1.5); key < own * 6; key++) Check(SignBook.InKey(key, own) is var size && size >= own && size <= key * .7 && size >= SignBook.InKey(key - 1, own), $"a key of {key} has a sign of {size}");
    }

    private static void S6TheWayBackAndForwardIsReadWithoutARound()
    {
        // What the owner saw at 18 pixels was a box in a ring: the arrow in full ink has to be the sign's own outline, from side to side and the most of it.
        foreach (string family in S6Families) foreach (string meaning in new[] { "history.undo", "history.redo" }) foreach (int size in new[] { 14, 16, 18, 20, 25 })
        {
            SignPicture sign = SignPress.Press(S6Sign(meaning, size, family), size); HashSet<int> whole = S6Mask(sign), arrow = S6Mask(sign, ink => ink == (int)SignInk.Ink); int wide = arrow.Max(at => at % sign.Side) - arrow.Min(at => at % sign.Side) + 1;
            Check(arrow.Count >= .75 * whole.Count && wide >= .75 * size, $"{meaning} of {family} at {size} pixels: the arrow is {wide} wide and {arrow.Count} of {whole.Count} pixels");
        }
    }

    // A small file of a style; `more` is laid over it, and a null takes a name away.
    private static string S6Of(string id, string signs, string more = "{}")
    {
        JsonObject file = JsonNode.Parse($"{{\"format\": \"magic600-style-icons\", \"version\": 1, \"id\": \"{id}\", \"signs\": {signs}}}")!.AsObject();
        foreach (var (key, value) in JsonNode.Parse(more)!.AsObject()) if (value == null) file.Remove(key); else file[key] = value.DeepClone();
        return file.ToJsonString();
    }
    private const string S6Stroke = "[{\"op\": \"move\", \"x\": 3, \"y\": 3, \"ink\": \"ink\"}, {\"op\": \"line\", \"x\": 12, \"y\": 12, \"ink\": \"ink\"}]", S6One = "{\"lock\": {\"kind\": null, \"full\": " + S6Stroke + ", \"simple\": " + S6Stroke + "}}";

    private static void S6ABrokenFileLeavesTheFamily()
    {
        string plain = Read("data/design/styles/plain/icons.json"), good = S6Of("own", S6One);
        string stroke(string was, string now) => good.Replace(was, now, StringComparison.Ordinal);
        string?[] broken =
        {
            null, "", "  ", "{", "[]", "null", "7", good[..(good.Length / 2)], S6Of("other", S6One), S6Of("own", S6One, "{\"format\": \"magic600-style\"}"), S6Of("own", S6One, "{\"version\": 2}"), S6Of("own", S6One, "{\"version\": \"1\"}"),
            S6Of("own", S6One, "{\"signs\": []}"), S6Of("own", S6One, "{\"pen\": 0}"), S6Of("own", S6One, "{\"pen\": \"thick\"}"), S6Of("own", S6One, "{\"grid\": 1000000}"), S6Of("own", S6One, "{\"ends\": \"sharp\"}"), S6Of("own", S6One, "{\"corner\": 3}"), S6Of("own", S6One, "{\"colour\": \"#ff0000\"}"),
            S6Of("own", "{\"lock\": {\"kind\": null, \"full\": [], \"simple\": []}}"), S6Of("own", "{\"lock\": {\"kind\": null, \"full\": " + S6Stroke + "}}"), S6Of("own", "{\"lock\": {\"kind\": \"weapon\", \"full\": " + S6Stroke + ", \"simple\": " + S6Stroke + "}}"), S6Of("own", "{\"lock\": null}"),
            stroke("\"line\"", "\"curve\""), stroke("\"move\"", "\"line\""), stroke("12", "1e999"), stroke("12", "400"), stroke("12", "-1"), stroke("12", "\"12\""), stroke("\"ink\":\"ink\"", "\"ink\":\"#ff0000\""), new string(' ', SignFile.Most) + good,
        };
        foreach (string? text in broken)
        {
            var said = new List<string>(); var book = new SignBook(path => path == "plain/icons.json" ? plain : text, said.Add); string what = text == null ? "no file" : text.Length > 200 ? text[..120] : text;
            foreach (int size in new[] { 16, 24, 16 }) Check(book.Of("lock", size, new[] { "own" }) is { } sign && S6Way(sign) == S6Way(S6Sign("lock", size)), $"{what}: the lock is not that of plain");
            // A style without a file of its own takes all from its family, which is no fault.
            Check(said.Count == (text == null ? 0 : 1) && said.All(line => line.Contains("own", StringComparison.Ordinal)), $"{what}: the log has {said.Count} lines: {string.Join(" | ", said)}");
        }
        Check(new SignBook(path => path == "plain/icons.json" ? plain : good, why => throw new Exception(why)).Of("lock", 24, new[] { "own" })!.Shapes.Count == 1, "the file that the others are made from is broken itself");
        // And without plain: no sign and no fault, so that the label stands. Nor does a reader that fails end anything.
        foreach (Func<string, string?> open in new Func<string, string?>[] { _ => null, _ => "{", _ => throw new IOException("held"), _ => throw new UnauthorizedAccessException() })
        {
            var said = new List<string>(); var book = new SignBook(open, said.Add); foreach (string meaning in new[] { "lock", "search", "lock" }) Check(book.Of(meaning, 16, new[] { "own" }) == null && !book.Has(meaning), "a sign stands without a file");
            Check(said.Count is >= 1 and <= 4 && said.Distinct().Count() == said.Count, "a fault is said more than once: " + string.Join(" | ", said));
        }
    }

    private static void S6AMeaningHasItsOwnDrawingOrNone()
    {
        var said = new List<string>(); var book = new SignBook(path => Read("data/design/styles/" + path), said.Add);
        using JsonDocument file = JsonDocument.Parse(Read("data/design/styles/plain/icons.json")); JsonElement signs = file.RootElement.GetProperty("signs");
        foreach (string meaning in S6Meanings) foreach (int size in new[] { 16, 24 })
        {
            SignDrawing sign = book.Of(meaning, size)!; Equal(sign.Meaning, meaning); JsonElement drawn = signs.GetProperty(meaning).GetProperty(size < SignBook.FullFrom ? "simple" : "full");
            // Every dot of the file is in the drawing of its own name, at its own place.
            SignPoint[] dots = drawn.EnumerateArray().Where(one => one.GetProperty("op").GetString() == "dot").Select(one => new SignPoint(one.GetProperty("x").GetDouble(), one.GetProperty("y").GetDouble())).ToArray();
            Check(dots.SequenceEqual(sign.Shapes.Where(shape => shape.Fill && shape.Way.Count == 1).Select(shape => shape.Way[0].Centre)), $"{meaning} has the points of another sign");
        }
        Equal(said.Count, 0);
        foreach (string meaning in new[] { "no.such.sign", "Lock", "lock ", "", "no.such.sign" }) Check(book.Of(meaning, 16) == null && !book.Has(meaning), $"\"{meaning}\" has a sign");
        Check(said.Count(line => line.Contains("no.such.sign", StringComparison.Ordinal)) == 1, "a meaning without a drawing is named " + string.Join(" | ", said));
    }

    private static void S6AStyleSaysOnlyWhatDiffers()
    {
        string own = S6Of("own", S6One, "{\"pen\": 2.25, \"ends\": \"round\", \"simplePen\": 1.5}"), third = S6Of("third", "{}", "{\"grid\": 16, \"pen\": 1, \"corner\": \"round\"}");
        var book = new SignBook(path => path switch { "own/icons.json" => own, "third/icons.json" => third, _ => Read("data/design/styles/" + path) }, why => throw new Exception(why)); string[] chain = { "own", "graphite" };
        SignDrawing mine = book.Of("lock", 24, chain)!, theirs = book.Of("search", 24, chain)!, family = S6Sign("search", 24, "graphite");
        Check(mine.Shapes.Count == 1 && mine is { Grid: 24, Pen: 2.25, Ends: SignEnds.Round, Corner: SignCorner.Bevel }, $"its own sign is {mine}"); Equal(book.Of("lock", 16, chain)!.Pen, 1.5);
        Check(S6Way(theirs) == S6Way(family) && theirs is { Pen: 2.25, Ends: SignEnds.Round, Corner: SignCorner.Bevel }, $"the sign of the family is {theirs}");
        // One that has no sign of its own says only its pen.
        SignDrawing thin = new SignBook(path => path == "thin/icons.json" ? S6Of("thin", "{}", "{\"signs\": null, \"pen\": 1.1}") : Read("data/design/styles/" + path), why => throw new Exception(why)).Of("search", 24, new[] { "thin", "graphite" })!; Check(S6Way(thin) == S6Way(family) && thin.Pen == 1.1, $"a style with a pen alone has {thin}");
        // A pen counts on the grid of the style that says it, and is as thick on that of its family.
        Equal(book.Of("search", 24, new[] { "third", "paper" })!.Pen, 1.5); Equal(book.Of("search", 24, new[] { "third", "paper" })!.Grid, 24.0);
    }

    private static PartStates[] S6States => new[] { PartStates.Rest, PartStates.Hover, PartStates.Pressed, PartStates.Chosen, PartStates.Disabled, PartStates.Busy };
    private static readonly Rgb S6White = new(1, 1, 1);

    // What is seen of a sign in one ink, from 0 to 255 for each pixel, with its lamp.
    private static int[] S6Seen(string meaning, int size, SignWear wear)
    {
        SignPicture sign = SignPress.Press(S6Sign(meaning, size), size, wear.Cut); int side = sign.Side; double[] seen = new double[side * side];
        foreach (SignTone tone in wear.Tones) for (int at = 0; at < seen.Length; at++) if (at + wear.Down * side < seen.Length) seen[at + wear.Down * side] += tone.Cover * (sign.Inks[(int)tone.Ink]?[at] ?? 0);
        if (wear.Lamp is { } lamp)
        {
            int small = SignLamps.Size(size); SignPicture light = SignPress.Press(SignLamps.Of(lamp), small); (int x, int y) = SignLamps.Place(size, wear.Cut.Lamp);
            for (int i = 0; i < light.Side * light.Side; i++) { int at = (y + sign.Pad - light.Pad + i / light.Side) * side + x + sign.Pad - light.Pad + i % light.Side; if (at >= 0 && at < seen.Length) seen[at] += light.Inks[0]![i]; }
        }
        return seen.Select(one => (int)Math.Round(one)).ToArray();
    }

    private static void S6NoStateLooksLikeAnother()
    {
        foreach (bool high in new[] { false, true }) foreach (string meaning in new[] { "history.undo", "panel.library", "view.reset", "preview.commit", "mark.protected", "script.run" }) foreach (int size in new[] { 12, 20 })
        {
            var all = S6States.Select(state => (state, S6Seen(meaning, size, SignWear.Of(S6Sign(meaning, size).Kind, state, S6White, high: high)))).ToArray();
            foreach (var (a, one) in all) foreach (var (b, other) in all.Where(other => other.state > a))
                // In high contrast the ground stands at rest already, and the box of the button says that the pointer is there.
                if (!(high && a == PartStates.Rest && b == PartStates.Hover)) Check(one.Zip(other, (x, y) => Math.Abs(x - y)).Sum() > 255 * size / 12.0, $"{meaning} at {size} pixels looks the same in {a} and {b}{(high ? " in high contrast" : "")}");
        }
        SignWear moving(double since, bool still = false) => SignWear.Of(SignKind.Script, PartStates.Busy, S6White, still: still, since: since);
        Check(Enumerable.Range(0, 8).Select(i => moving(i * .25).Cut.Lamp).Distinct().Count() == 4 && Enumerable.Range(0, 8).Select(i => moving(i * .25, true).Cut.Lamp).Distinct().Count() == 1, "the lamp of work does not move, or moves with reduced motion");
        Equal(SignWear.Of(SignKind.None, PartStates.Pressed, S6White).Down, 1); Equal(SignWear.Of(SignKind.None, PartStates.Pressed | PartStates.Disabled, S6White).Down, 0);
    }

    private static void S6ADisabledSignKeepsItsOutline()
    {
        foreach (string family in S6Families) foreach (string meaning in S6Meanings) foreach (int size in new[] { 12, 24 })
        {
            SignDrawing sign = S6Sign(meaning, size, family); HashSet<int> whole = S6Mask(SignPress.Press(sign, size)), off = S6Mask(SignPress.Press(sign, size, new SignCut(true, 0)));
            Check(off.IsSubsetOf(whole) && off.Count >= .5 * whole.Count, $"{meaning} of {family} at {size} pixels keeps {off.Count} of {whole.Count} pixels when it is off");
        }
        double second(bool small) => SignWear.Of(SignKind.None, PartStates.Rest, S6White, small: small).Tones.Single(tone => tone.Ink == SignInk.Second).Cover;
        Equal(second(false), SignWear.Second); Equal(second(true), 1.0);
        SignWear wear = SignWear.Of(SignKind.Look, PartStates.Disabled, S6White); Check(wear.Cut.Outline && wear.Tones.Count == 1 && Math.Abs(wear.Tones[0].Cover - .45) < 1e-9 && wear.Lamp == null, $"off is {wear}");
    }

    private static void S6TheFourLampsDiffer()
    {
        SignLamp[] lamps = Enum.GetValues<SignLamp>(); Equal(string.Join(" ", lamps.Select(SignLamps.Word)), "off on waits failed");
        foreach (int size in new[] { 5, 6, 8, 10, 15, 20 }) foreach (SignLamp a in lamps) foreach (SignLamp b in lamps.Where(b => b > a))
            Check(SignPress.Press(SignLamps.Of(a), size).Inks[0]!.Zip(SignPress.Press(SignLamps.Of(b), size).Inks[0]!, (x, y) => Math.Abs(x - y)).Sum() >= 255 * size * size * .12, $"the lamps {a} and {b} are alike at {size} pixels");
    }

    private static void S6TheFourWarningsDifferAt12()
    {
        string[] four = { "severity.error", "severity.warning", "severity.info", "task.ok" };
        foreach (string family in S6Families) foreach (string a in four) foreach (string b in four.Where(b => string.CompareOrdinal(a, b) < 0))
            Check(S6Apart(S6Mask(SignPress.Press(S6Sign(a, 12, family), 12)), S6Mask(SignPress.Press(S6Sign(b, 12, family), 12))) >= .2, $"{a} and {b} of {family} have one outline at 12 pixels");
    }

    private static void S6AMathematicalSignIsTheSameInAllFamilies()
    {
        string[] glyphs = S6Meanings.Where(meaning => S6Sign(meaning, 24).Kind == SignKind.Glyph).ToArray();
        foreach (string meaning in new[] { "cap", "turn", "turn.half", "axis", "piece.1", "piece.2", "piece.5", "piece.20", "orbit", "layer", "target", "buffer", "wanted", "protected", "floor", "seam" }) Check(glyphs.Contains("glyph." + meaning), "mathematics has no sign for " + meaning);
        foreach (string meaning in glyphs) foreach (int size in new[] { 16, 24 }) foreach (string family in S6Families) Equal(S6Way(S6Sign(meaning, size, family)), S6Way(S6Sign(meaning, size)));
    }

    private static void S6TheSheetKeepsEverySign()
    {
        var sheet = new SignSheet(); var first = new Dictionary<(string, int), (SignCell Cell, byte[] Ink)>();
        byte[] At(SignCell cell) => Enumerable.Range(0, cell.Side * cell.Side).Select(i => sheet.Pages[cell.Page][(((cell.Y + i / cell.Side) * SignSheet.Page) + cell.X + i % cell.Side) * 2 + 1]).ToArray();
        // Sixty signs of one size are one picture on the card.
        foreach (string meaning in S6Meanings.Take(60)) foreach (SignInk ink in Enum.GetValues<SignInk>()) sheet.Of(S6Sign(meaning, 16), 16, default, ink);
        Equal(sheet.Pages.Count, 1);
        foreach (int size in new[] { 12, 16, 24, 40, 96 }) foreach (string meaning in S6Meanings)
        {
            SignDrawing sign = S6Sign(meaning, size); SignPicture alone = SignPress.Press(sign, size);
            foreach (SignInk ink in Enum.GetValues<SignInk>())
            {
                SignCell? cell = sheet.Of(sign, size, default, ink); Check(cell != null == (alone.Inks[(int)ink] != null), $"{meaning} at {size} has {ink} or has it not");
                if (cell is { } at && ink == SignInk.Ink) first[(meaning, size)] = (at, At(at));
            }
        }
        // The four laid over each other, the ground first, cover each pixel as the sign does.
        foreach (string meaning in new[] { "panel.appearance", "view.names", "mark.protected", "library.state" }) foreach (int size in new[] { 12, 24 })
        {
            SignDrawing sign = S6Sign(meaning, size, "graphite"); SignPicture alone = SignPress.Press(sign, size); double[] seen = new double[alone.Side * alone.Side];
            foreach (SignInk ink in Enum.GetValues<SignInk>().Reverse()) if (sheet.Of(sign, size, default, ink) is { } cell) { byte[] over = At(cell); for (int i = 0; i < seen.Length; i++) seen[i] = over[i] + seen[i] * (255 - over[i]) / 255; }
            for (int i = 0; i < seen.Length; i++) Check(Math.Abs(seen[i] - Math.Min(255, alone.Inks.Sum(ink => ink?[i] ?? 0))) < 4, $"{meaning} at {size} pixels covers {seen[i]:0} where the sign covers {alone.Inks.Sum(ink => ink?[i] ?? 0)}");
        }
        // Whatever came later: each stands where it stood and is not drawn over.
        Check(sheet.Pages.Count > 1, "the test fills no second page"); foreach (var ((meaning, size), (cell, ink)) in first) Check(sheet.Of(S6Sign(meaning, size), size, default, SignInk.Ink) == cell && At(cell).SequenceEqual(ink), $"{meaning} at {size} was moved or drawn over");
        Check(sheet.Of(S6Sign("lock", 4000), 4000, default, SignInk.Ink) is { } large && large.Side <= SignSheet.Page, "a sign that is larger than the sheet has no picture");
    }

    private static void S6EveryMeaningHasALabel()
    {
        IconSet icons = IconSet.Parse(Read("data/design/icons.json")); foreach (var (meaning, entry) in icons.Icons) Check(entry.Label.Trim() == entry.Label && entry.Label.Length is > 1 and <= RowFaces.MaxShort && (char.IsUpper(entry.Label[0]) || char.IsDigit(entry.Label[0])), $"{meaning} is called \"{entry.Label}\"");
        // The twelve tools, and the sound in its three states.
        foreach (string meaning in new[] { "panel.history", "panel.library", "panel.scripts", "tool.filter", "layer.orbit", "tool.turn", "lock", "mark.jumble", "tool.look", "sound", "tool.layout", "tool.help", "sound.low", "cue.mute" }) Check(icons.Icons.ContainsKey(meaning), "no sign is called " + meaning);
    }
}
