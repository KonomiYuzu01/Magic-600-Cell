using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using Magic600.Chrome;

namespace Magic600.Shell;

/// <summary>
/// The program's own settings, in one small file beside the customisations (settings.json): sound, the small marks, high contrast,
/// reduced motion, the buttons beside a piece, how the pieces outside the focus layer show, and the side panels' widths and pins, and the parts that came into the window. ADR-D01.4 keeps them out of the customisations, and no solve carries them. The
/// file is read once, at the start, and written after each change of the appearance, an undo's too. The window's appearance has
/// the values; this class only reads and writes them.
/// The theme, the text size and the fine tuning are the customisations'. What the person has chosen of them in the window, and has
/// not kept there, stands here until it is: no solve brings it back (owner, 28 December 2026), and a start would lose it.
/// </summary>
/// <remarks>
/// What must not happen: a start that a file stops (it is put aside under another name, and the standard values stand); half a file
/// (the new one is whole on the disk before it takes the name); a loss of what this program does not know (only what changed is put
/// into what the file has by then, so a later version's fields, its cues and another window's changes stay).
/// </remarks>
internal sealed class OwnSettings
{
    public const string FileName = "settings.json", Format = "magic600-own-settings", NotRead = FileName + " is not read";
    public const int Version = 1;
    private const string Off = "Your settings of sound, marks and display are not in use: ", Damaged = FileName + " is damaged", Held = FileName + " cannot be read",
        Unwritten = FileName + " cannot be written", Later = "a later version keeps it in another form", Cues = "sound/cues/", Rest = "left_out", Names = "button_names", Uses = "button_uses/", Came = "parts_came", Worn = "look/", Rerun = "write/rerun",
        ReviewSummaryPath = "review/summary", PinnedCapPath = "piece/pinned_cap", SecondPlacePath = "second/place", RerunPausedPath = "write/rerun_paused", ShowAllPartsPath = "show_all_parts", StyleIdPath = "style/id", StyleEffects = "style/effects/", StyleSwaps = "style/swaps/";
    private static readonly string[] Fields = new[] { "sound/on", "sound/level", "marks/all" }.Concat(Occasions.Each.Select(o => "marks/" + o.Id)).Concat(new[] { Came, "high_contrast", "reduced_motion", "piece_buttons", Rest, Names, Rerun, ReviewSummaryPath, PinnedCapPath, SecondPlacePath, RerunPausedPath, ShowAllPartsPath, StyleIdPath }).ToArray();

    private enum Found { None, Good, Damaged, Held }
    private readonly string _path;
    private readonly (string Path, JsonNode? Value)[] _start = Array.Empty<(string, JsonNode?)>();
    // The values that the file has, as far as this window knows. Null until they are laid.
    private Dictionary<string, string>? _kept;
    // B-40: settings changed by a script stay for this run only and are not written to settings.json.
    private readonly Dictionary<string, string> _scripted = new(StringComparer.Ordinal);
    private string? _scripting;
    private string? _said;
    // The write that is on its way to the disk, what it puts there, and whether something changed since it left.
    private Task<Written>? _writes;
    private Asked? _sent;
    private bool _owes;
    private string? _told;

    public OwnSettings(string folder)
    {
        _path = Path.Combine(folder, FileName);
        Found found = Read(out JsonObject root);
        if (found == Found.Good) _start = Entries(root).Where(entry => entry.Fits).Select(entry => (entry.Path, entry.Value)).ToArray();
        if (found == Found.Held) Why = Held;
        if (found == Found.Damaged && PutAside() is var aside) (Why, Line) = (aside == null ? Damaged : null, Damaged + ". " + (aside == null ? $"It could not be renamed and is still {FileName}." : $"It was kept as {aside}."));
        else if (Why != null) Line = Why + ".";
        if (Line != null) Line = Off + Line;
    }

    /// <summary>What the start has to say, once, or null. It names the file and no folder.</summary>
    public string? Line { get; }
    /// <summary>Why the last change is not in the file, or null.</summary>
    public string? Why { get; private set; }
    /// <summary>The look without a choice in this window: the product's with the customisations on it. Null in a window that keeps none.</summary>
    public Func<string>? Given { get; init; }
    /// <summary>The side panels' widths and pins, for each workspace and panel, and the borders of the styles; null where no window has any.</summary>
    public SideSizes? Sides { get; init; }
    /// <summary>The parts that came into the window so far, which are there from the next start on; null where no window has any.</summary>
    public Needs? Parts { get; init; }
    /// <summary>Whether the cells of a notebook run again after an edit (write.rerun); null where no window has notebooks.</summary>
    public RerunSetting? Cells { get; init; }
    /// <summary>P11.4: window-level settings (review.summary, pinned pages cap, second window place, pause all cells, style id).</summary>
    public WindowSettings? Window { get; init; }
    /// <summary>The customisations are out of use, as in safe mode: this start comes up as the program ships it, and the file keeps what it has.</summary>
    public bool Plain { get; init; }
    /// <summary>Carries a write to the disk beside the window. It touches the file and nothing else.</summary>
    public Func<Func<Written>, Task<Written>> Beside { get; init; } = Task.Run;
    /// <summary>Whether the file does not have yet what was asked of it.</summary>
    public bool Owes => _writes != null;
    /// <summary>Whether the next start has this place of the look again, although the customisations do not have it.</summary>
    public bool Brings(string place) => Given != null && Why == null && place.StartsWith("theme.", StringComparison.Ordinal) && IsWorn(place["theme.".Length..]);
    // All of the look but the density, which goes with the arrangement, and what has a place of its own in this file.
    private static bool IsWorn(string name) => name != "density" && !Holds("theme." + name);
    /// <summary>The open window's choice of sound, which its sounds read (<see cref="SoundSettings"/>).</summary>
    public static SoundChoice? Sound { get; internal set; }

    /// <summary>Whether a place in the list of own changes is one of these settings, and not the customisations'.</summary>
    public static bool Holds(string place) => Regex.IsMatch(place, @"\Atheme\.(contrast|motion|rewards|buttons|sound|cue|effect|swap)(\.|\z)");

    /// <summary>Maps a settings id, own-change place, or file path to one of the three script run-only keys, or null.</summary>
    public static string? RunOnlyPath(string place) => place switch
    {
        "high_contrast" or "theme.contrast" or "appearance.contrast" => "high_contrast",
        "reduced_motion" or "theme.motion" or "motion.reduced" or "motion.movements" => "reduced_motion",
        "piece_buttons" or "theme.buttons" or "appearance.buttons" => "piece_buttons",
        _ => null,
    };

    /// <summary>Whether this setting currently holds a script's change for this run only (not persisted to <see cref="FileName"/>).</summary>
    public bool IsRunOnly(string place) => RunOnlyPath(place) is { } p && _scripted.ContainsKey(p);

    /// <summary>Runs <paramref name="edit"/> as a script change to <paramref name="path"/>: a change away from the saved
    /// value stands for this run only and is not written to <see cref="FileName"/>.</summary>
    public void Script(string path, Appearance look, Action edit)
    {
        Arrives();
        string? prior = _scripting;
        _scripting = path;
        try { edit(); }
        finally
        {
            if (_kept != null)
            {
                Dictionary<string, string> now = Values(look, true);
                if (now.TryGetValue(path, out string? value) && value != _kept.GetValueOrDefault(path)) _scripted[path] = value;
                else _scripted.Remove(path);
            }
            _scripting = prior;
        }
    }

    /// <summary>Marks <paramref name="path"/> as set by the person's own hand so the next <see cref="Keep"/> persists it.</summary>
    public void ByHand(string path) => _scripted.Remove(path);

    /// <summary>Puts the file's values into the appearance, at the start.</summary>
    public void Lay(Appearance look)
    {
        var worn = new List<(string Path, JsonNode? Value)>();
        foreach (var (path, value) in _start)
            if (IsSide(path)) { if (path.StartsWith(SideSizes.PinPath, StringComparison.Ordinal)) Sides?.Lay(path, value!.GetValue<bool>()); else Sides?.Lay(path, value!.GetValue<int>()); }
            else if (path == Rerun) { if (Cells != null) Cells.On = value!.GetValue<bool>(); }
            else if (path == RerunPausedPath) { if (Window != null) Window.RerunPaused = value!.GetValue<bool>(); }
            else if (path == ReviewSummaryPath) { if (Window != null) Window.ReviewSummary = value!.GetValue<bool>(); }
            else if (path == PinnedCapPath) { Window?.SetPinnedCap(value!.GetValue<int>()); }
            else if (path == SecondPlacePath) { Window?.SetSecondWindowPlace(value?.GetValue<string>()); }
            else if (path == StyleIdPath) { if (Window != null) Window.StyleId = value!.GetValue<string>(); }
            else if (path == ShowAllPartsPath) { Parts?.ShowAll(value!.GetValue<bool>()); }
            else if (path == Came) Parts?.Restore(value!.GetValue<string>());
            else if (!path.StartsWith(Worn, StringComparison.Ordinal)) Set(look, path, value);
            else if (Given != null && !Plain && Wear(look, path[Worn.Length..], value?.GetValue<string>())) worn.Add((path, value));
        _kept = Values(look, true);
        // One that the customisations have by now is still in the file, and goes with the next change.
        foreach (var (path, value) in worn) _kept.TryAdd(path, value?.ToJsonString() ?? "null");
    }

    /// <summary>What a write of the file is asked: every value as it is now, and the places that changed.</summary>
    internal sealed record Asked(Dictionary<string, string> Now, string[] Changed);
    /// <summary>What came of it: why it is not in the file, the places that the file did not take, and the name of a damaged file put aside.</summary>
    internal sealed record Written(string? Why, IReadOnlyList<string> Left, string? Aside);

    /// <summary>Writes what is another value now. What the window has to say where it could not, once, or null.
    /// <paramref name="rests"/>: no slider is being dragged; until then the look waits, and the settings do not.</summary>
    public string? Keep(Appearance look, bool rests = true)
    {
        Arrives();
        _owes = false;
        return Says(Ask(look, rests) is { } asked ? Took(asked, Put(asked)) : null);
    }

    /// <summary>The same for a window that draws meanwhile: the disk may take longer than a picture, so no press waits for it. One write
    /// is on its way at a time; what changes meanwhile goes with the next one, which <see cref="Told"/> sends.</summary>
    public string? KeepBeside(Appearance look, bool rests = true)
    {
        if (_writes != null) { _owes = true; return null; }
        _owes = false;
        if (Ask(look, rests) is not { } asked) return null;
        if (asked.Changed.Length == 0) return Says(Took(asked, Put(asked)));
        (_sent, _writes) = (asked, Beside(() => Put(asked)));
        return null;
    }

    /// <summary>At each picture: what the window has to say of a write that has come back, or null.</summary>
    public string? Told(Appearance look, bool rests = true)
    {
        if (_writes is { IsCompleted: false }) return null;
        Arrives();
        return Says(_owes ? KeepBeside(look, rests) : null);
    }

    // The write that is on its way has come back, or is waited for.
    private void Arrives()
    {
        if (_writes is not { } writes) return;
        Asked sent = _sent!;
        (_writes, _sent) = (null, null);
        _told = Took(sent, writes.GetAwaiter().GetResult());
    }

    private string? Says(string? line)
    {
        string said = string.Join(" ", new[] { _told, line }.OfType<string>());
        _told = null;
        return said.Length == 0 ? null : said;
    }

    private Asked? Ask(Appearance look, bool rests)
    {
        if (_kept == null) return null;
        Dictionary<string, string> now = Values(look, rests);
        if (_scripting is { } sc && now.TryGetValue(sc, out string? sv))
        {
            if (sv != _kept.GetValueOrDefault(sc)) _scripted[sc] = sv;
            else _scripted.Remove(sc);
        }
        foreach (string path in _scripted.Keys.ToArray())
        {
            if (now.GetValueOrDefault(path) == _scripted[path] && _kept.TryGetValue(path, out string? kept)) now[path] = kept;
            else _scripted.Remove(path);
        }
        return new Asked(now, now.Keys.Union(_kept.Keys).Where(path => now.GetValueOrDefault(path) != _kept.GetValueOrDefault(path)).ToArray());
    }

    private string? Took(Asked asked, Written written)
    {
        Why = written.Why;
        if (Why is null or Later)
        {
            // Only what the file did not take is still as it was: anything else that goes back has to be written again.
            foreach (string path in written.Left) if (_kept!.TryGetValue(path, out string? stays)) asked.Now[path] = stays; else asked.Now.Remove(path);
            _kept = asked.Now;
        }
        // A file that was damaged while the program ran is said once, whether the new one was written or not.
        string? said = string.Join(" ", new[] { written.Aside, Why == null || Why == _said ? null : OwnChanges.NotKept + ": " + Why }.OfType<string>());
        _said = Why;
        return said.Length == 0 ? null : said;
    }

    // ----- the values -----

    private Dictionary<string, string> Values(Appearance look, bool rests)
    {
        static string Json(bool on) => on ? "true" : "false";
        var values = new Dictionary<string, string>(StringComparer.Ordinal)
        {
            ["sound/on"] = Json(!look.Sound.Muted), ["sound/level"] = look.Sound.Level?.ToString(CultureInfo.InvariantCulture) ?? "null", ["marks/all"] = Json(look.Rewards),
            ["high_contrast"] = Json(look.HighContrast), ["reduced_motion"] = Json(look.ReducedMotion), ["piece_buttons"] = Json(look.PieceButtons),
            ["left_out"] = "\"" + FilterRest.Word(look) + "\"",
        };
        foreach (var (occasion, _) in Occasions.Each) values["marks/" + occasion] = Json(look.MarkOn(occasion));
        foreach (var cue in look.Sound.Cues) values[Cues + cue.Key] = Json(cue.Value);
        if (look.ButtonNames.Mode != ButtonNameMode.UntilKnown) values[Names] = "\"" + ButtonNames.Word(look.ButtonNames.Mode) + "\"";
        foreach (var use in look.ButtonNames.Counts) values[Uses + use.Key] = use.Value.ToString(CultureInfo.InvariantCulture);
        if (Sides != null) foreach (var (path, json) in Sides.Kept()) values[path] = json;
        if (Parts?.Store() is { Length: > 0 } came) values[Came] = JsonSerializer.Serialize(came);
        if (Parts is { All: true }) values[ShowAllPartsPath] = "true";
        if (Cells != null) values[Rerun] = Json(Cells.On);
        if (Window != null)
        {
            if (!Window.ReviewSummary) values[ReviewSummaryPath] = "false";
            if (Window.RerunPaused) values[RerunPausedPath] = "true";
            if (Window.PinnedCap != PiecePages.DefaultCap) values[PinnedCapPath] = Window.PinnedCap.ToString(CultureInfo.InvariantCulture);
            if (!string.IsNullOrWhiteSpace(Window.SecondWindowPlace)) values[SecondPlacePath] = JsonSerializer.Serialize(Window.SecondWindowPlace);
            if (!string.IsNullOrWhiteSpace(Window.StyleId) && Window.StyleId != PlainStyle.Id) values[StyleIdPath] = JsonSerializer.Serialize(Window.StyleId);
        }
        foreach (var style in look.AllEffects) foreach (var eff in style.Value) values[StyleEffects + style.Key + "/" + eff.Key] = eff.Value.ToString(CultureInfo.InvariantCulture);
        foreach (var style in look.AllSwaps) foreach (var sw in style.Value) values[StyleSwaps + style.Key + "/" + sw.Key] = JsonSerializer.Serialize(sw.Value);
        if (!rests) foreach (var (path, value) in _kept!.Where(entry => entry.Key.StartsWith(Worn, StringComparison.Ordinal))) values[path] = value;
        else if (Given?.Invoke() is { } given)
        {
            // A line that the person has taken away, such as a knob that was reset, is null.
            Dictionary<string, string> has = Lines(look.Store()), under = Lines(given);
            foreach (string name in has.Keys.Union(under.Keys).Where(name => IsWorn(name) && has.GetValueOrDefault(name) != under.GetValueOrDefault(name))) values[Worn + name] = JsonSerializer.Serialize(has.GetValueOrDefault(name));
        }
        return values;
    }

    private static Dictionary<string, string> Lines(string stored) => stored.Split('\n').Select(line => line.Split('=', 2)).ToDictionary(line => line[0], line => line[1], StringComparer.Ordinal);

    // One line of the look. A value that this program does not know changes nothing and stays in the file.
    private static bool Wear(Appearance look, string name, string? value)
    {
        if (!IsWorn(name)) return false;
        Dictionary<string, string> lines = Lines(look.Store());
        if (value == null) lines.Remove(name); else lines[name] = value;
        try { look.Restore(string.Join("\n", lines.Select(line => line.Key + "=" + line.Value))); return true; }
        catch (FormatException) { return false; }
    }

    private static bool IsSide(string path) => SideSizes.Paths.Any(part => path.StartsWith(part, StringComparison.Ordinal));

    private static void Set(Appearance look, string path, JsonNode? value)
    {
        if (path == "sound/level") { look.Sound.Level = value?.GetValue<int>(); return; }
        if (path == Rest) { FilterRest.Set(look, value!.GetValue<string>()); return; }
        if (path == Names) { look.ButtonNames.SetMode(value!.GetValue<string>()); return; }
        if (path.StartsWith(Uses, StringComparison.Ordinal)) { look.ButtonNames.SetCount(path[Uses.Length..], value!.GetValue<int>()); return; }
        if (path.StartsWith(StyleEffects, StringComparison.Ordinal))
        {
            string[] seg = path[StyleEffects.Length..].Split('/', 2);
            if (seg.Length == 2) look.SetEffect(seg[0], seg[1], value!.GetValue<int>());
            return;
        }
        if (path.StartsWith(StyleSwaps, StringComparison.Ordinal))
        {
            string[] seg = path[StyleSwaps.Length..].Split('/', 2);
            if (seg.Length == 2) look.SetSwap(seg[0], seg[1], value?.GetValue<string>());
            return;
        }
        bool on = value!.GetValue<bool>();
        if (path == "sound/on") look.Sound.Muted = !on;
        else if (path.StartsWith(Cues, StringComparison.Ordinal)) look.Sound.Set(path[Cues.Length..], on);
        else if (path == "marks/all") look.Rewards = on;
        else if (path == "high_contrast") look.HighContrast = on;
        else if (path == "reduced_motion") look.ReducedMotion = on;
        else if (path == "piece_buttons") look.PieceButtons = on;
        else look.SetMark(path["marks/".Length..], on);
    }

    // ----- the file -----

    private static bool Fits(string path, JsonNode? value) => path.StartsWith(SideSizes.WidthPath, StringComparison.Ordinal) || path.StartsWith(SideSizes.SeatPath, StringComparison.Ordinal) ? value is JsonValue wide && wide.GetValueKind() == JsonValueKind.Number && wide.TryGetValue(out int width) && width is >= 1 and <= SideSizes.Widest
        : path.StartsWith(Worn, StringComparison.Ordinal) ? value?.GetValueKind() is null or JsonValueKind.String
        : path == Came || path == StyleIdPath ? value?.GetValueKind() == JsonValueKind.String
        : path == SecondPlacePath || path.StartsWith(StyleSwaps, StringComparison.Ordinal) ? value?.GetValueKind() is null or JsonValueKind.String
        : path == PinnedCapPath ? value is JsonValue cap && cap.GetValueKind() == JsonValueKind.Number && cap.TryGetValue(out int capN) && capN is >= WindowSettings.MinPinnedCap and <= WindowSettings.MaxPinnedCap
        : path.StartsWith(StyleEffects, StringComparison.Ordinal) ? value is JsonValue eff && eff.GetValueKind() == JsonValueKind.Number && eff.TryGetValue(out int pct) && pct is >= Appearance.EffectMin and <= Appearance.EffectMax
        : path == Rest ? value is JsonValue word && word.TryGetValue(out string? way) && FilterRest.Words.Contains(way)
        : path == Names ? value is JsonValue mode && mode.TryGetValue(out string? name) && ButtonNames.IsMode(name)
        : path.StartsWith(Uses, StringComparison.Ordinal) ? value is JsonValue used && used.GetValueKind() == JsonValueKind.Number && used.TryGetValue(out int n) && n is >= 1 and <= ButtonNames.KnownAfter
        : path == "sound/level"
        ? value is null || value is JsonValue number && number.GetValueKind() == JsonValueKind.Number && number.TryGetValue(out int level) && level is >= 0 and <= SoundChoice.Loudest
        : value?.GetValueKind() is JsonValueKind.True or JsonValueKind.False;

    // What the file has of the values above, each with whether it is in this program's form. A name that is not known is not among them.
    private static IEnumerable<(string Path, JsonNode? Value, bool Fits)> Entries(JsonObject root)
    {
        IEnumerable<string> cues = root["sound"] is JsonObject sound && sound["cues"] is JsonObject set ? set.Select(cue => cue.Key).Where(SoundChoice.IsCue) : Array.Empty<string>();
        IEnumerable<string> uses = root["button_uses"] is JsonObject used ? used.Select(u => u.Key).Where(ButtonNames.IsKey).Take(ButtonNames.MaxEntries) : Array.Empty<string>();
        IEnumerable<string> worn = root["look"] is JsonObject look ? look.Select(line => Worn + line.Key) : Array.Empty<string>();
        IEnumerable<string> sides = SideSizes.Paths.SelectMany(part => root[part[..^1]] is JsonObject set ? set.Select(one => part + one.Key) : Array.Empty<string>());
        IEnumerable<string> styleEffects = root["style"] is JsonObject stE && stE["effects"] is JsonObject effs
            ? effs.SelectMany(s => s.Value is JsonObject kinds ? kinds.Where(k => Appearance.EffectIds.Contains(k.Key)).Select(k => StyleEffects + s.Key + "/" + k.Key) : Array.Empty<string>())
            : Array.Empty<string>();
        IEnumerable<string> styleSwaps = root["style"] is JsonObject stS && stS["swaps"] is JsonObject sws
            ? sws.SelectMany(s => s.Value is JsonObject parts ? parts.Select(p => StyleSwaps + s.Key + "/" + p.Key) : Array.Empty<string>())
            : Array.Empty<string>();
        foreach (string path in Fields.Concat(cues.Select(cue => Cues + cue)).Concat(uses.Select(use => Uses + use)).Concat(worn).Concat(sides).Concat(styleEffects).Concat(styleSwaps))
        {
            JsonNode? at = root; bool there = true, fits = true;
            foreach (string name in path.Split('/'))
            {
                if (at is not JsonObject group) { fits = false; break; }
                if (!(there = group.TryGetPropertyValue(name, out at))) break;
            }
            if (there) yield return (path, at, fits && Fits(path, at));
        }
        if (root["sound"] is JsonObject parts && parts.TryGetPropertyValue("cues", out JsonNode? all) && all is not JsonObject) yield return (Cues, all, false);
        if (root.TryGetPropertyValue("button_uses", out JsonNode? counts) && counts is not JsonObject) yield return (Uses, counts, false);
        if (root.TryGetPropertyValue("look", out JsonNode? lines) && lines is not JsonObject) yield return (Worn, lines, false);
        foreach (string part in SideSizes.Paths) if (root.TryGetPropertyValue(part[..^1], out JsonNode? sizes) && sizes is not JsonObject) yield return (part, sizes, false);
    }

    // The file as it is now. This version's own file with a value that is in another form is damaged; a later version's is not.
    private Found Read(out JsonObject root)
    {
        root = new JsonObject { ["format"] = Format, ["version"] = Version, ["sound"] = new JsonObject { ["on"] = true, ["level"] = null, ["cues"] = new JsonObject() }, ["marks"] = new JsonObject() };
        string text;
        try { text = File.ReadAllText(_path); }
        catch (Exception e) when (e is FileNotFoundException or DirectoryNotFoundException) { return Found.None; }
        catch (Exception e) when (Storage(e)) { return Found.Held; }
        try
        {
            if (JsonNode.Parse(text) is JsonObject own && own["format"]?.GetValue<string>() == Format && own["version"] is JsonValue number && number.TryGetValue(out int version) && version >= 1
                && Entries(own).ToArray() is var entries && (version > Version || entries.All(entry => entry.Fits)))
            {
                root = own;
                return Found.Good;
            }
        }
        // A name that stands twice in an object is an ArgumentException.
        catch (Exception e) when (e is JsonException or InvalidOperationException or ArgumentException) { }
        return Found.Damaged;
    }

    private static bool Storage(Exception e) => e is IOException or UnauthorizedAccessException or ArgumentException or NotSupportedException;

    private string? PutAside()
    {
        for (int n = 1; ; n++)
        {
            string name = $"settings.set-aside-{n}.json", to = Path.Combine(Path.GetDirectoryName(_path)!, name);
            if (File.Exists(to)) continue;
            try { File.Move(_path, to); return name; }
            catch (IOException) when (File.Exists(to)) { }
            catch (Exception e) when (Storage(e)) { return null; }
        }
    }

    // The file's part, which may run beside the window: it reads and writes the file, and none of the values above.
    private Written Put(Asked asked)
    {
        var left = new List<string>();
        string? aside = null, why = asked.Changed.Length == 0 ? null : Write(asked.Now, asked.Changed, left, ref aside);
        return new Written(why, left, aside);
    }

    // Why it is not written, or null.
    // left: the places that a later version keeps in another form.
    private string? Write(IReadOnlyDictionary<string, string> now, IReadOnlyList<string> changed, List<string> left, ref string? aside)
    {
        Found found = Read(out JsonObject root);
        if (found == Found.Held) return Held;
        if (found == Found.Damaged)
        {
            if (PutAside() is not { } name) return Damaged;
            aside = $"{Damaged}. It was kept as {name}.";
        }
        bool another = found != Found.Good;
        foreach (string path in another ? now.Keys.ToArray() : changed)
        {
            string[] names = path.Split('/'); JsonObject? group = root;
            foreach (string name in names[..^1])
            {
                if (!group.ContainsKey(name)) group[name] = new JsonObject();
                if ((group = group[name] as JsonObject) == null) break;
            }
            if (group == null || group.TryGetPropertyValue(names[^1], out JsonNode? old) && !Fits(path, old)) { left.Add(path); continue; }
            JsonNode? value = now.TryGetValue(path, out string? text) ? JsonNode.Parse(text) : null;
            if (text == null) another |= group.Remove(names[^1]);
            else if (!group.ContainsKey(names[^1]) || !JsonNode.DeepEquals(group[names[^1]], value)) { group[names[^1]] = value; another = true; }
        }
        if (root["button_uses"] is JsonObject emptyUses && emptyUses.Count == 0) another |= root.Remove("button_uses");
        try
        {
            if (another)
            {
                Directory.CreateDirectory(Path.GetDirectoryName(_path)!);
                WholeFile.Write(_path, root.ToJsonString(new JsonSerializerOptions { WriteIndented = true }) + "\n");
            }
        }
        catch (Exception e) when (Storage(e)) { return Unwritten; }
        return left.Count > 0 ? Later : null;
    }
}

/// <summary>The two rows of the table that set sound and the small marks (sound.set, reward.set): who may, and what their argument
/// says. The window carries them out (D03/RowsSettings.cs).</summary>
internal static class SettingRows
{
    public const string SoundRow = "sound.set", MarksRow = "reward.set", NotGranted = "LG3:capability.not_granted", NoSounds = "there are no sounds in this version";
    // Where the solver's own hand picks a row by its name. A key and a radial menu come from a key map, which may be read from a file, and
    // what is not named here, a program's surface among them, is not the solver's hand.
    private static readonly string[] Hands = { "command palette", "context menu" };

    /// <summary>Why this caller may not change a setting, or null.</summary>
    public static string? Refused(UserEvent? asked) => asked is { Kind: "click" } && Hands.Contains(asked.Input) ? null : $"Only you set sound and marks, in the Appearance panel or the command palette ({NotGranted})";

    /// <summary>The change that an argument names, or why it names none: an occasion or a cue, "all" without one; on, off, or the other
    /// one without either; and for all sound a level from 0 to 10, which stays without one. <paramref name="cues"/> is the table's.</summary>
    public static (Action<Appearance>? Change, string? Why) Read(string row, string? argument, IReadOnlyDictionary<string, bool> cues)
    {
        var words = new Queue<string>((argument ?? "").Split(new[] { ':', ' ' }, StringSplitOptions.RemoveEmptyEntries));
        string what = words.Count > 0 && words.Peek() is not ("on" or "off") ? words.Dequeue() : Occasions.All;
        bool all = what == Occasions.All, sound = row == SoundRow;
        if (!all && !(sound ? cues.ContainsKey(what) : Occasions.Each.Any(o => o.Id == what))) return (null, $"no {(sound ? "sound" : "occasion")} is named {what}");
        bool? on = words.Count > 0 && words.Peek() is "on" or "off" ? words.Dequeue() == "on" : null;
        int? level = null;
        if (words.Count > 0 && sound && all && on != null && words.Peek() is var last && (last == "null" || int.TryParse(last, NumberStyles.None, CultureInfo.InvariantCulture, out int loud) && loud <= SoundChoice.Loudest && (level = loud) != null)) words.Dequeue();
        if (words.Count > 0) return (null, sound && all && on != null ? $"the level is a number from 0 to {SoundChoice.Loudest}" : "nothing to do for " + argument);
        return (look =>
        {
            if (!sound && all) look.Rewards = on ?? !look.Rewards;
            else if (!sound) look.SetMark(what, on ?? !look.MarkOn(what));
            else if (!all) look.Sound.Set(what, on ?? !(look.Sound.Cues.TryGetValue(what, out bool now) ? now : cues[what]));
            else (look.Sound.Muted, look.Sound.Level) = (!(on ?? look.Sound.Muted), level ?? look.Sound.Level);
        }, null);
    }
}
