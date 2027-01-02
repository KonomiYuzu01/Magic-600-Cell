using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace Magic600.Chrome;

// The one place where a style, its theme and what the user has on become values. Its use, in ten lines:
//   var styles = new StyleResolver(designFolder, system, families, motions);            the host makes it once; each file is read once, when a style first asks for it
//   styles.Makers["nine"] = (part, form, look) => new Nine(form, look.Size("edge"));    who draws a form registers it once; the look that it gets has Size, Type, Corner, Lines and Material too
//   PartStyles.Put(styles.Look("paper-bold", appearance.Resolve(), showing));           the host, at each change of style, theme, contrast, text size, motion or scene
//   IPartStyle style = PartStyles.Now;                                                  a part, each time that it draws: it keeps nothing of it over a change
//   Rgb ink = style.Ink(Parts.Steps, "ink.primary");                                    an ink by what it means, which is a row of the colour table, and never by a place
//   TextLook words = style.Of(Parts.Steps).Type[TextRole.Label];                        fonts and sizes, in pixels at the density and the text size that are on
//   Move move = style.Move("mount.open");                                               its time for solving or for showing, and none with reduced motion
//   IPartForm form = style.Form("steps.setup");                                         the style's own, or its kin's, or that of the fallback, or plain's box
//   string? why = styles.Why("paper-bold");                                             why a file is not used, in which case `plain` stands whole
// Write a name as a text in the call. A name exists if it stands in styles/plain/style.json: with any other one K2StyleS1Tests fails on the source, a resolver
// with Strict throws, and the window shows magenta and says it once. What a style leaves out comes value by value from its `fallback`, from that one's, and at last from `plain`.

// Makes the form of a part from what a file says of it. Registered under the form's `make`, or under its kind where it has none.
public delegate IPartForm FormMaker(string part, StyleForm form, StyleLook look);

public sealed class StyleResolver
{
    private readonly string design; private readonly DesignSystem system; private readonly IReadOnlyList<ThemeFamily> themes; private readonly MotionTable? motions;
    // A style with those that it falls back to, itself first and `plain` left out; or why it cannot be used.
    private sealed record Chain(IReadOnlyList<StyleFile> Steps, string? Why) { public Dictionary<(string Theme, bool High), StyleInks> Inks { get; } = new(); }
    // The most styles that stand on each other, without `plain`.
    private const int MostSteps = 8;
    private readonly Dictionary<string, (StyleFile? File, string? Why)> files = new(StringComparer.Ordinal);
    private readonly Dictionary<string, Chain> chains = new(StringComparer.Ordinal);
    private readonly Dictionary<string, string?> scenes = new(StringComparer.Ordinal);
    private readonly Dictionary<string, PlayFile?> plays = new(StringComparer.Ordinal);
    private readonly HashSet<string> said = new(StringComparer.Ordinal), told = new(StringComparer.Ordinal);
    private (string Id, TokenSet Tokens, bool Showing, string Swaps, StyleLook Look)? last;

    // design: the folder that holds styles/<id>/style.json. motions serves only where the file of `plain` cannot be used.
    public StyleResolver(string design, DesignSystem system, IReadOnlyList<ThemeFamily> themes, MotionTable? motions = null) { this.design = design; this.system = system; this.themes = themes; this.motions = motions; }

    // What the window must say: a file that cannot be used, a wrong name, a form that fails. Each sentence once.
    public Action<string> Report { get; init; } = Safe.Report;
    // What only a developer wants to know: which values a style takes from which other one.
    public Action<string> Note { get; init; } = _ => { };
    // For tests and the bench: a wrong name throws.
    public bool Strict { get; init; }
    // The text of a file by its path under styles/, or null where there is none. Each is asked for once in the life of the resolver.
    public Func<string, string?>? Open { get; init; }
    public IDictionary<string, FormMaker> Makers { get; } = new Dictionary<string, FormMaker>(StringComparer.Ordinal);
    // Reads the text of a play, by its path under styles/ and with the names that plain has.
    public Func<string, string, StyleFile, PlayFile> Plays { get; set; } = PlayFile.Read;

    // The styles that there are, `plain` first, whether or not they can be used.
    public IReadOnlyList<string> Ids
    {
        get
        {
            string folder = Path.Combine(design, "styles"); if (!Directory.Exists(folder)) return new[] { PlainStyle.Id };
            return Directory.GetDirectories(folder).Where(one => File.Exists(Path.Combine(one, "style.json"))).Select(one => Path.GetFileName(one)!).Where(id => id != PlainStyle.Id).OrderBy(id => id, StringComparer.Ordinal).Prepend(PlainStyle.Id).ToArray();
        }
    }

    // Why a style cannot be used, as one clause; null for one that can.
    public string? Why(string id) => ChainOf(id).Why;

    // The style as it looks with what the user has on. The same question gets the same look. `tokens` has the theme, density, text size, contrast, knobs, own
    // colours and reduced motion; a style that is not drawn for that theme stands in its own. `showing` is the scene for showing. `swaps`: a part, and the
    // style that it is taken from, with that style's inks, sizes and materials.
    public StyleLook Look(string id, TokenSet tokens, bool showing = false, IReadOnlyDictionary<string, string>? swaps = null)
    {
        // Who asked for all movements has the full forms while solving too (Movements.Full).
        showing |= tokens.FullMotion; string asked = swaps == null ? "" : string.Join("\n", swaps.OrderBy(one => one.Key, StringComparer.Ordinal).Select(one => one.Key + "=" + one.Value));
        if (last is { } had && had.Id == id && ReferenceEquals(had.Tokens, tokens) && had.Showing == showing && had.Swaps == asked) return had.Look;
        StyleFile? plain = FileOf(PlainStyle.Id).File; Chain chain = ChainOf(id);
        if (plain == null) Say($"The style {PlainStyle.Id} cannot be used, and the look that is built in stands in its place: {FileOf(PlainStyle.Id).Why}");
        else if (chain.Why != null) Say($"The style {id} cannot be used, and {PlainStyle.Id} stands in its place: {chain.Why}");
        if (chain.Steps.Count > 0 && told.Add(id)) Borrowed(chain.Steps);
        TokenSet on = tokens; IReadOnlyList<string> families = chain.Steps.Count > 0 ? chain.Steps[0].Families : Array.Empty<string>();
        if (families.Count > 0 && !families.Contains(tokens.Theme.Id))
            on = new TokenSet(system, themes.First(theme => theme.Id == families[0]), tokens.Density, tokens.DisplayScale, null, null, tokens.HighContrast)
                { OtherCharacter = tokens.OtherCharacter, ReducedMotion = tokens.ReducedMotion, FullMotion = tokens.FullMotion, FaceStep = tokens.FaceStep, ButtonNames = tokens.ButtonNames };
        StyleInks? inks = plain == null ? null : InksOf(chain, plain.Words!, on.Theme, on.HighContrast); Judged($"The style {id}", inks);
        var built = new PlainStyle(on, motions); var swapped = new Dictionary<string, StyleLook>(StringComparer.Ordinal);
        foreach (var (part, other) in chain.Steps.Count > 0 && swaps != null ? swaps : new Dictionary<string, string>())
        {
            Chain from = ChainOf(other); bool offered = chain.Steps[0].Swaps.TryGetValue(part, out IReadOnlyList<string>? offers) && offers.Contains(other), fits = from.Steps.Count == 0 || from.Steps[0].Families.Contains(on.Theme.Id);
            string? why = from.Why ?? (!offered ? $"it does not offer that of {other}" : !fits ? $"{other} is not drawn for {on.Theme.Id}" : null); IReadOnlyList<StyleFile> both = other == PlainStyle.Id ? from.Steps : from.Steps.Concat(chain.Steps).ToArray();
            // Two styles that are right in themselves can make a mix of mixes together.
            StyleInks? with = why == null ? StyleInks.Made(both, plain!.Words!, on.Theme, on.HighContrast) : null; if ((why ?? with!.Fault) is { } not) { Say($"The style {id} keeps its own {part}: {not}"); continue; }
            Judged($"The style {id} with the {part} of {other}", with); swapped[part] = new StyleLook(this, plain, with, both, new Dictionary<string, StyleLook>(), on, showing, built);
        }
        var look = new StyleLook(this, plain, inks, chain.Steps, swapped, on, showing, built); last = (id, tokens, showing, asked, look);
        return look;
    }

    private static StyleInks InksOf(Chain chain, StyleWords words, ThemeFamily theme, bool high) => chain.Inks.TryGetValue((theme.Id, high), out StyleInks? had) ? had : chain.Inks[(theme.Id, high)] = StyleInks.Made(chain.Steps, words, theme, high);
    private void Judged(string who, StyleInks? inks) { if (inks == null) return; foreach (string pair in inks.Close) Say($"{who} has {pair}"); foreach (string pair in inks.Near) Tell($"{who} has {pair}"); }

    // ----- files -----

    private (StyleFile? File, string? Why) FileOf(string id)
    {
        if (files.TryGetValue(id, out var had)) return had;
        StyleFile? plain = null; if (id != PlainStyle.Id && (plain = FileOf(PlainStyle.Id).File) == null) return files[id] = (null, PlainStyle.Id + " cannot be used");
        try { return files[id] = Regex.IsMatch(id, @"\A[a-z0-9][a-z0-9-]*\z") && Text(id + "/style.json") is { } text ? (StyleFile.Read(id, text, system, themes, plain), null) : (null, "there is no such style"); }
        catch (Exception error) { return files[id] = (null, Clause(error)); }
    }

    private string? Text(string path)
    {
        // A file of any size is measured before it is read.
        FormatException large() => StyleFile.No($"{path} is larger than {StyleFile.Most / 1024} KB"); string? text;
        if (Open != null) text = Open(path); else { var file = new FileInfo(Path.Combine(design, "styles", path)); if (!file.Exists) return null; if (file.Length > StyleFile.Most) throw large(); text = File.ReadAllText(file.FullName); }
        return text is { Length: > StyleFile.Most } ? throw large() : text;
    }

    // An error as the end of a sentence: one line without its full stop.
    private static string Clause(Exception error) => (error is FormatException ? error.Message : error.GetType().Name + ": " + error.Message).Split('\n')[0].Trim().TrimEnd('.').Replace(". ", "; ", StringComparison.Ordinal);

    private Chain ChainOf(string id)
    {
        if (chains.TryGetValue(id, out Chain? had)) return had;
        var steps = new List<StyleFile>(); string? why = null;
        for (string at = id; at != PlainStyle.Id && why == null; at = steps[^1].Fallback)
        {
            if (steps.Any(step => step.Id == at)) { why = "its fallback goes in a circle: " + string.Join(", ", steps.Select(step => step.Id).Append(at)); break; }
            if (steps.Count == MostSteps) { why = $"it falls back through more than {MostSteps} styles"; break; }
            var (file, wrong) = FileOf(at);
            if (file == null) why = at == id ? wrong : $"its fallback {at} cannot be used: {wrong}";
            else if (steps.Count > 0 && steps[0].Families.FirstOrDefault(family => !file.Families.Contains(family)) is { } lacks) why = $"its fallback {at} is drawn for {string.Join(" and ", file.Families)} and not for {lacks}";
            else steps.Add(file);
            if (why != null) break;
        }
        if (id == PlainStyle.Id) why = FileOf(id).Why;
        // Each step is right in itself before one stands on it.
        if (why == null && steps.Count > 1 && ChainOf(steps[1].Id).Why is { } below) why = $"its fallback {steps[1].Id} cannot be used: {below}";
        var chain = new Chain(steps, null); if (why == null && steps.Count > 0) try { Joined(chain); } catch (Exception error) { why = Clause(error); }
        return chains[id] = why == null ? chain : new Chain(Array.Empty<StyleFile>(), why);
    }

    // What a file can be asked only together with those that it falls back to.
    private void Joined(Chain chain)
    {
        IReadOnlyList<StyleFile> steps = chain.Steps; StyleFile own = steps[0], plain = FileOf(PlainStyle.Id).File!;
        foreach (ThemeFamily theme in themes.Where(theme => own.Families.Contains(theme.Id))) foreach (bool high in new[] { false, true }) if (InksOf(chain, plain.Words!, theme, high).Fault is { } fault) throw StyleFile.No(fault);
        foreach (TextRole role in Enum.GetValues<TextRole>())
        {
            (string face, _, _, int weight) = Font(steps, plain, role);
            if (!system.Type[face].Files.ContainsKey(weight.ToString(System.Globalization.CultureInfo.InvariantCulture))) throw StyleFile.No($"{role.ToString().ToLowerInvariant()} has the weight {weight}, and the face {face} has only {string.Join(" and ", system.Type[face].Files.Keys)}");
        }
        foreach (var (part, form) in own.Forms) if (form.Material is { } material && !steps.Any(step => step.Materials.ContainsKey(material))) throw StyleFile.No($"there is no material {material} for the form of {part}");
        foreach (string path in own.Plays.Values.Select(one => one.Scene).OfType<string>().Distinct()) if ((scenes[own.Id + "/" + path] = Text(own.Id + "/" + path)) == null) throw StyleFile.No($"its play {path} is not there");
    }

    internal static (string Face, double Px, double Factor, int Weight) Font(IReadOnlyList<StyleFile> steps, StyleFile plain, TextRole role)
    {
        StyleText today = plain.Type[role]; StyleText[] says = steps.Where(step => step.Type.ContainsKey(role)).Select(step => step.Type[role]).ToArray(); string at = today.Step!;
        return (says.FirstOrDefault(one => one.Face != null)?.Face ?? at[..at.IndexOf('.')], plain.Words!.Steps[at], says.FirstOrDefault(one => one.Size != null)?.Size ?? 1, says.FirstOrDefault(one => one.Weight != null)?.Weight ?? today.Weight!.Value);
    }

    // The values that a style does not have, for the developer: one line for each step that gives any, and each value named once.
    private void Borrowed(IReadOnlyList<StyleFile> steps)
    {
        StyleFile plain = FileOf(PlainStyle.Id).File!; StyleFile own = steps[0]; var from = new Dictionary<string, List<(string Kind, string Name)>>(StringComparer.Ordinal);
        void Each(string kind, IEnumerable<string> names, Func<StyleFile, string, bool> has)
        {
            foreach (string name in names.Where(name => !has(own, name))) { string giver = steps.FirstOrDefault(step => has(step, name))?.Id ?? PlainStyle.Id; if (!from.TryGetValue(giver, out var list)) from[giver] = list = new(); list.Add((kind, name)); }
        }
        Each("inks", plain.Words!.Stands.Keys, (step, name) => step.Inks.ContainsKey(name)); Each("metrics", plain.Metrics.Keys, (step, name) => step.Metrics.ContainsKey(name));
        Each("edges", new[] { "corner", "lines" }, (step, name) => name == "corner" ? step.Corner != null : step.Lines != null); Each("type", plain.Type.Keys.Select(role => role.ToString().ToLowerInvariant()), (step, name) => step.Type.Keys.Any(role => role.ToString().ToLowerInvariant() == name));
        Each("moves", plain.Moves.Keys, (step, name) => step.Moves.ContainsKey(name)); Each("forms", plain.Words.Kin.Keys, (step, name) => step.Forms.ContainsKey(name));
        foreach (string giver in steps.Skip(1).Select(step => step.Id).Append(PlainStyle.Id)) if (from.TryGetValue(giver, out var list)) Note($"The style {own.Id} takes from {giver}: " + string.Join("; ", list.GroupBy(one => one.Kind).Select(kind => kind.Key + " " + string.Join(", ", kind.Select(one => one.Name)))));
    }

    // ----- what is said -----

    private void Say(string sentence) { if (said.Add(sentence)) Report(sentence); }
    internal void Tell(string line) { if (said.Add(line)) Note(line); }
    internal void Failed(string what, Exception error) => Say($"{what}: {Clause(error)}");
    internal T Wrong<T>(string kind, string name, T shown)
    {
        string sentence = $"No style has the {kind} {name}"; if (Strict) throw new KeyNotFoundException(sentence);
        Say(sentence); return shown;
    }
    // A pane of the program that is no part has no look of its own, and that is no fault; a part whose name is written wrongly is found by the tests.
    internal void Stranger(string part) { string line = $"No style has the part {part}"; if (Strict) throw new KeyNotFoundException(line); Tell(line); }

    // Null for one that cannot be used, which is said once; the play of the style that is fallen back to runs in its place. A missing one of `plain` is such a fault
    // too: that file stands without its plays.
    internal PlayFile? PlayOf(string id, string path)
    {
        string key = id + "/" + path; if (plays.TryGetValue(key, out PlayFile? had)) return had;
        try { return plays[key] = Plays(key, (scenes.TryGetValue(key, out string? text) ? text : Text(key)) ?? throw StyleFile.No("it is not there"), FileOf(PlainStyle.Id).File!); }
        catch (Exception error) { Failed($"The play {key} cannot be used", error); return plays[key] = null; }
    }
}

// One style as it looks now. It never changes: another style, theme, contrast, text size, motion or scene is another look. For the window's own thread.
public sealed class StyleLook : IPartStyle
{
    private static readonly IReadOnlyDictionary<string, IReadOnlyList<string>> NoSwaps = new Dictionary<string, IReadOnlyList<string>>();
    private readonly StyleResolver resolver; private readonly StyleFile? plain; private readonly StyleInks? source; private readonly StyleFile[] steps; private readonly IReadOnlyDictionary<string, StyleLook> swapped;
    private readonly bool showing, owned; private readonly int density; private readonly PlainStyle built;
    // What was asked once. A part asks at each drawing, and the second time costs a look into a table and no memory.
    private readonly Dictionary<string, Rgb> inks = new(StringComparer.Ordinal); private readonly Dictionary<string, double> sizes = new(StringComparer.Ordinal); private readonly Dictionary<string, TextLook> fonts = new(StringComparer.Ordinal); private readonly Dictionary<TextRole, TextLook> roles = new();
    private readonly Dictionary<string, Move> moves = new(StringComparer.Ordinal); private readonly Dictionary<string, IPartForm> forms = new(StringComparer.Ordinal); private readonly Dictionary<string, Metrics> metrics = new(StringComparer.Ordinal); private readonly Dictionary<string, StyleLook> answers = new(StringComparer.Ordinal); private readonly Dictionary<SolveKind, Play> plays = new();

    // plain and source: null where the file of plain cannot be used; then everything is `built`, the look from before the styles.
    internal StyleLook(StyleResolver resolver, StyleFile? plain, StyleInks? source, IReadOnlyList<StyleFile> steps, IReadOnlyDictionary<string, StyleLook> swapped, TokenSet tokens, bool showing, PlainStyle built)
    {
        this.resolver = resolver; this.plain = plain; this.source = source; this.steps = steps.ToArray(); Styles = steps.Select(step => step.Id).ToArray(); this.swapped = swapped; Tokens = tokens; this.showing = showing; this.built = built;
        owned = tokens.Colours.Values.Any(colour => colour.Overridden); density = tokens.System.Densities.ToList().IndexOf(tokens.Density); bool dark = tokens.Theme.Scheme == "dark" != tokens.OtherCharacter;
        Corner = (steps.FirstOrDefault(step => step.Corner != null)?.Corner ?? plain?.Corner)?.Of(dark) ?? (tokens.Lines ? "square" : "round"); Lines = (steps.FirstOrDefault(step => step.Lines != null)?.Lines ?? plain?.Lines)?.Of(dark) ?? tokens.Lines;
        (Below, Above) = steps.FirstOrDefault(step => step.Layers != null)?.Layers ?? (Array.Empty<string>(), Array.Empty<string>()); Sounds = steps.FirstOrDefault(step => step.Sounds != null)?.Sounds; Swaps = steps.Count > 0 ? steps[0].Swaps : NoSwaps; Puzzle = steps.FirstOrDefault(step => step.Puzzle != null)?.Puzzle;
    }

    // The sticker palette by its name, and how the filter leaves out: the style's own, or that of the style which it falls back to.
    public StylePuzzle? Puzzle { get; }

    public string Name => steps.Length > 0 ? steps[0].Id : PlainStyle.Id;
    // Itself and those that it falls back to, `plain` left out.
    public IReadOnlyList<string> Styles { get; }
    // What the user has on, in the theme that the style stands in.
    public TokenSet Tokens { get; }

    // ----- inks -----

    public Rgb Ink(string part, string role) => At(part).Ink(role);
    // For what is no part: the window's own ground, a theme.
    public Rgb Ink(string role)
    {
        if (inks.TryGetValue(role, out Rgb known)) return known;
        return inks[role] = plain == null ? built.Ink(Parts.Bar, role) : plain.Words!.Token(role) is { } token ? Worn(role, token) : resolver.Wrong("ink", role, TokenSet.MissingColour);
    }

    private Rgb Worn(string role, string token)
    {
        Rgb ink = Worn(role);
        // K2 C5: whose a script's drawing is, and that a view shows a preview, stays to be seen on the user's own colours.
        if (owned && TokenSet.Edges.Contains(token) && Worn("surface.panel") is var panel && Oklch.Contrast(ink, panel) < TokenSet.LeastEdge)
            ink = Oklch.Contrast(new Rgb(0, 0, 0), panel) > Oklch.Contrast(new Rgb(1, 1, 1), panel) ? new Rgb(0, 0, 0) : new Rgb(1, 1, 1);
        return ink;
    }
    // The user's own colour wins over the style's.
    private Rgb Worn(string role) => source!.Of(role) is var at && at.Token != null && Tokens.Colours.TryGetValue(at.Token, out ResolvedColour? mine) && mine.Overridden ? mine.Value : StyleInks.Colour(at, Tokens.Theme, Tokens.Knobs);

    // The pairs of ADR-D01.50 that fall below their contrast in this style, as TokenSet.ContrastIssues says them.
    public IReadOnlyList<string> ContrastIssues() => Tokens.System.Contrast.Select(rule => (rule, ratio: Oklch.Contrast(Ink(rule.Text), Ink(rule.Surface)))).Where(one => one.ratio < one.rule.Minimum)
        .Select(one => FormattableString.Invariant($"{one.rule.Text} on {one.rule.Surface}: {one.ratio:0.00} < {one.rule.Minimum}")).ToArray();

    // ----- sizes, fonts, edges -----

    // In pixels, at the density and the text size that are on.
    public double Size(string name) => sizes.TryGetValue(name, out double had) ? had : sizes[name] = Sized(name);
    private double Sized(string name)
    {
        if (plain == null) return Tokens.Size(name switch { "edge" => "border.width", "inset" => "space.2", "gap" => "space.1", _ => name });
        if (!plain.Metrics.ContainsKey(name)) return resolver.Wrong("size", name, Tokens.System.Unit);
        double units = (steps.FirstOrDefault(step => step.Metrics.ContainsKey(name)) ?? plain).Metrics[name][density]; return units == 0 ? 0 : Math.Max(1, Math.Round(units * Tokens.System.Unit * Tokens.DisplayScale));
    }

    // A text role by its name ("title"), or a step of today's ramps ("ui.small"), which no style changes.
    public TextLook Type(string name) => fonts.TryGetValue(name, out TextLook? had) ? had : fonts[name] = Font(name);
    private TextLook Font(string name)
    {
        if (StyleFile.Roles.TryGetValue(name, out TextRole role)) return Type(role);
        int dot = name.IndexOf('.'); if (dot < 0 || !Tokens.System.Type.TryGetValue(name[..dot], out TypeRole? face) || !face.Ramp.ContainsKey(name[(dot + 1)..])) return resolver.Wrong("type", name, Type(TextRole.Body));
        return new TextLook(face.Id, plain == null ? Tokens.TypeSize(face.Id, name[(dot + 1)..]) : Math.Round(plain.Words!.Steps[name] * Tokens.DisplayScale), 400, face.Tabular);
    }
    public TextLook Type(TextRole role) => roles.TryGetValue(role, out TextLook? had) ? had : roles[role] = Font(role);
    private TextLook Font(TextRole role)
    {
        // A face with figures of one width shows them everywhere, as the theme does (ADR-D01.47); a number has them in any face.
        if (plain == null) return built.Of(Parts.Bar).Type[role] is var old ? old with { Tabular = role == TextRole.Number || Tokens.System.Type[old.Face].Tabular } : throw new InvalidOperationException();
        (string face, double px, double factor, int weight) = StyleResolver.Font(steps, plain, role); return new TextLook(face, Math.Round(px * factor * Tokens.DisplayScale), weight, role == TextRole.Number || Tokens.System.Type[face].Tabular);
    }
    // Between the letters, in parts of the size. K0's TextLook has no place for it.
    public double Spacing(TextRole role) { foreach (StyleFile step in steps) if (step.Type.TryGetValue(role, out StyleText? says) && says.Spacing is { } spacing) return spacing; return 0; }

    // "cut", "round" or "square"; and whether plain surfaces have a hairline. The comparison character turns what has both.
    public string Corner { get; }
    public bool Lines { get; }

    public Metrics Of(string part)
    {
        if (At(part) is var at && at != this) return at.Of(part); if (metrics.TryGetValue(part, out Metrics? had)) return had;
        return metrics[part] = built.Of(part) with { Inset = (int)Size("inset"), Gap = (int)Size("gap"), Type = Enum.GetValues<TextRole>().ToDictionary(role => role, Type) };
    }

    // ----- moves and plays -----

    public Move Move(string name) => moves.TryGetValue(name, out Move? had) ? had : moves[name] = Timed(name);
    private Move Timed(string name)
    {
        if (plain == null) return built.Move(name); if (!plain.Moves.ContainsKey(name)) return resolver.Wrong("move", name, new Move(name, 0, Tokens.System.Curves["linear"], ""));
        StyleMove[] says = steps.Append(plain).Where(step => step.Moves.ContainsKey(name)).Select(step => step.Moves[name]).ToArray(); int ms = (showing ? says.First(one => one.Full != null).Full : says.First(one => one.Calm != null).Calm)!.Value;
        return new Move(name, Tokens.ReducedMotion ? 0 : ms, says.First(one => one.Ease != null).Ease!, says.First(one => one.Still != null).Still!);
    }

    // What the event starts: the play or the one move of the first step that has one for it, and at last plain's.
    public Play Play(in SolveEvent of) => plays.TryGetValue(of.Kind, out Play? had) ? had : plays[of.Kind] = Starts(of.Kind);
    private Play Starts(SolveKind kind)
    {
        if (plain == null) return Chrome.Play.None;
        foreach (StyleFile step in steps.Append(plain))
        {
            if (!step.Plays.TryGetValue(kind, out StylePlay? says)) continue; if (says.One is { } one) return new Play(one.Move, new[] { one with { Ms = Move(one.Move).Ms } });
            if (resolver.PlayOf(step.Id, says.Scene!) is { } play) return play.Of(showing, Tokens.ReducedMotion);
        }
        return Chrome.Play.None;
    }

    // ----- forms -----

    // The part's own form, or its kin's, from the first step that has one and a maker for it; at last plain's box, which the theme draws.
    public IPartForm Form(string part)
    {
        if (At(part) is var at && at != this) return at.Form(part); if (forms.TryGetValue(part, out IPartForm? had)) return had;
        foreach (StyleFile step in steps)
            foreach (string name in plain!.Words!.Kind(part))
            {
                if (!step.Forms.TryGetValue(name, out StyleForm? says)) continue;
                if (!resolver.Makers.TryGetValue(says.Maker, out FormMaker? make)) { resolver.Tell($"The style {step.Id} has a form for {name}, and nobody makes {says.Maker}"); break; }
                try { return forms[part] = make(part, says, this); } catch (Exception error) { resolver.Failed($"The form of {part} in the style {step.Id} cannot be made", error); break; }
            }
        return forms[part] = built.Form(part);
    }
    // What a file says of a material, for who bakes and draws it.
    public JsonElement? Material(string name) => steps.FirstOrDefault(step => step.Materials.ContainsKey(name)) is { } step ? step.Materials[name] : resolver.Wrong<JsonElement?>("material", name, null);

    // ----- layers, sounds, swaps -----

    public IReadOnlyList<string> Below { get; }
    public IReadOnlyList<string> Above { get; }
    public string? Sounds { get; }
    // The parts that may be taken from another style, and from which.
    public IReadOnlyDictionary<string, IReadOnlyList<string>> Swaps { get; }

    // Who answers for a part: the look of the style that it is swapped with, which has that style's inks, sizes and materials, or this one. A detail goes with its part.
    private StyleLook At(string part) => answers.TryGetValue(part, out StyleLook? had) ? had : answers[part] = Answers(part);
    private StyleLook Answers(string part)
    {
        if (plain != null && !plain.Words!.Kin.ContainsKey(part) && Parts.OfStored(part) == null) resolver.Stranger(part);
        if (swapped.Count > 0) for (string at = part; ; at = at[..at.LastIndexOf('.')]) { if (swapped.TryGetValue(at, out StyleLook? other)) return other; if (at.LastIndexOf('.') < 0) break; }
        return this;
    }
}
